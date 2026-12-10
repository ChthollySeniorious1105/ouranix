//! `MutationEnvelope` (`op_id`, `dry_run`, `expected_revision`, `agent_id`) for idempotent,
//! optimistic-concurrency, and rollback-previewable MCP write operations (`src/mcp/mutation.rs`).
//!
//! - **Is / Is not**: Per-`AppState` bounded idempotency ledger + optimistic revision guard +
//!   World-transaction `dry_run` preview engine. NOT a cross-restart persistent WAL: the ledger
//!   is in-memory per daemon session (exposed via `session_epoch_id` in `/api/info`). On server
//!   restart, clients should verify world state via `ouranix_world_info` and guard retries with
//!   `expected_revision` rather than assuming an older `op_id` was applied.
//! - **Must / Must not**:
//!   - Same `(world_id, op_id)` + same canonical `args_hash` MUST replay cached receipt (`replayed: true`)
//!     without executing the write twice.
//!   - Same `(world_id, op_id)` + different `args_hash` MUST fail with `OP_ID_CONFLICT`.
//!   - Concurrent identical `(world_id, op_id)` in-flight MUST fail with `OP_IN_PROGRESS`.
//!   - `expected_revision` mismatch MUST fail with `REVISION_CONFLICT` including `current_revision`.
//!   - Cached receipts MUST strip `"type": "image"` base64 blobs so 256 cached ops never blow up RAM.
//!   - `dry_run: true` MUST NOT consume `op_id`, MUST NOT mutate world blocks/revision/undo/recipes,
//!     MUST check region locks (`agent_id`), and MUST return `DRY_RUN_UNSUPPORTED` on external
//!     side-effect tools (`export_*`, `import_mod`, `save_world`, `delete_world`, etc.).

use crate::base_atlas::sha256_bytes_hex;
use crate::projects::WorkflowEntry;
use crate::server::AppState;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MAX_MUTATION_WORLDS: usize = 64;
const MAX_OPS_PER_WORLD: usize = 256;
const OP_RECEIPT_TTL_SECS: u64 = 3600;

/// Parsed write-envelope controls accepted on any mutating MCP tool.
#[derive(Debug, Clone, Default)]
pub struct MutationEnvelope {
    pub op_id: Option<String>,
    pub dry_run: bool,
    pub expected_revision: Option<u64>,
    pub agent_id: Option<String>,
}

impl MutationEnvelope {
    pub fn parse(args: &Value) -> Result<Self, String> {
        let Some(obj) = args.as_object() else {
            return Ok(Self::default());
        };
        let op_id = match obj.get("op_id") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) => {
                let t = s.trim();
                if t.is_empty() {
                    None
                } else if t.len() > 128 {
                    return Err(
                        "Invalid arguments: 'op_id' exceeds maximum length of 128 characters."
                            .into(),
                    );
                } else {
                    Some(t.to_string())
                }
            }
            Some(_) => {
                return Err("Invalid type for 'op_id': expected string.".into());
            }
        };
        let dry_run = match obj.get("dry_run") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(b)) => *b,
            Some(_) => {
                return Err("Invalid type for 'dry_run': expected bool.".into());
            }
        };
        let expected_revision = match obj.get("expected_revision") {
            None | Some(Value::Null) => None,
            Some(v) => match v.as_u64() {
                Some(n) => Some(n),
                None => {
                    return Err(
                        "Invalid type for 'expected_revision': expected non-negative integer."
                            .into(),
                    );
                }
            },
        };
        let agent_id = obj
            .get("agent_id")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        Ok(Self {
            op_id,
            dry_run,
            expected_revision,
            agent_id,
        })
    }
}

#[derive(Clone)]
enum LedgerSlot {
    InFlight {
        args_hash: String,
    },
    Completed {
        args_hash: String,
        tool: String,
        result: Value,
        revision_before: u64,
        revision_after: u64,
        expires_at: Instant,
        seq: u64,
    },
}

struct WorldOpTable {
    last_access: u64,
    slots: HashMap<String, LedgerSlot>,
}

/// Per-`AppState` bounded idempotency & inflight tracker for `MutationEnvelope`.
pub struct MutationLedger {
    session_epoch_id: String,
    inner: parking_lot::Mutex<HashMap<String, WorldOpTable>>,
    clock: AtomicU64,
}

impl Default for MutationLedger {
    fn default() -> Self {
        Self::new()
    }
}

pub enum BeginOpResult {
    Proceed(OpInFlightGuard),
    Replay {
        result: Value,
        revision_before: u64,
        revision_after: u64,
    },
    Conflict {
        existing_tool: String,
    },
    InProgress,
}

/// RAII guard ensuring an `InFlight` slot is ALWAYS cleaned up if execution fails or panics.
pub struct OpInFlightGuard {
    ledger: Arc<MutationLedger>,
    world_id: String,
    op_id: String,
    args_hash: String,
    committed: bool,
}

impl OpInFlightGuard {
    pub fn commit(mut self, tool: &str, result: &Value, revision_before: u64, revision_after: u64) {
        self.committed = true;
        let stripped = strip_images_for_cache(result);
        let tick = self.ledger.clock.fetch_add(1, Ordering::Relaxed);
        let mut guard = self.ledger.inner.lock();
        if let Some(table) = guard.get_mut(&self.world_id) {
            table.last_access = tick;
            table.slots.insert(
                self.op_id.clone(),
                LedgerSlot::Completed {
                    args_hash: self.args_hash.clone(),
                    tool: tool.to_string(),
                    result: stripped,
                    revision_before,
                    revision_after,
                    expires_at: Instant::now() + Duration::from_secs(OP_RECEIPT_TTL_SECS),
                    seq: tick,
                },
            );
            evict_world_slots(&mut table.slots, &self.op_id);
        }
    }
}

impl Drop for OpInFlightGuard {
    fn drop(&mut self) {
        if !self.committed {
            let mut guard = self.ledger.inner.lock();
            if let Some(table) = guard.get_mut(&self.world_id)
                && matches!(
                    table.slots.get(&self.op_id),
                    Some(LedgerSlot::InFlight { .. })
                )
            {
                table.slots.remove(&self.op_id);
            }
        }
    }
}

fn evict_world_slots(slots: &mut HashMap<String, LedgerSlot>, keep_op_id: &str) {
    let now = Instant::now();
    slots.retain(|k, v| {
        if k == keep_op_id {
            return true;
        }
        match v {
            LedgerSlot::InFlight { .. } => true,
            LedgerSlot::Completed { expires_at, .. } => *expires_at > now,
        }
    });
    while slots.len() > MAX_OPS_PER_WORLD {
        let oldest = slots
            .iter()
            .filter_map(|(k, v)| {
                if k == keep_op_id {
                    return None;
                }
                match v {
                    LedgerSlot::Completed { seq, .. } => Some((k.clone(), *seq)),
                    LedgerSlot::InFlight { .. } => None,
                }
            })
            .min_by_key(|(_, seq)| *seq)
            .map(|(k, _)| k);
        match oldest {
            Some(k) => {
                slots.remove(&k);
            }
            None => break,
        }
    }
}

impl MutationLedger {
    pub fn new() -> Self {
        let ns = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seed = format!("ouranix-epoch-{}-{}", std::process::id(), ns);
        let epoch = sha256_bytes_hex(seed.as_bytes())[..16].to_string();
        Self {
            session_epoch_id: epoch,
            inner: parking_lot::Mutex::new(HashMap::new()),
            clock: AtomicU64::new(1),
        }
    }

    pub fn session_epoch_id(&self) -> &str {
        &self.session_epoch_id
    }

    pub fn clear_world(&self, world_id: &str) {
        self.inner.lock().remove(world_id);
    }

    pub fn begin_op(
        self: &Arc<Self>,
        world_id: &str,
        op_id: &str,
        args_hash: &str,
    ) -> BeginOpResult {
        let tick = self.clock.fetch_add(1, Ordering::Relaxed);
        let now = Instant::now();
        let mut guard = self.inner.lock();

        if !guard.contains_key(world_id) {
            while guard.len() >= MAX_MUTATION_WORLDS {
                let oldest = guard
                    .iter()
                    .min_by_key(|(_, v)| v.last_access)
                    .map(|(k, _)| k.clone());
                match oldest {
                    Some(k) => {
                        guard.remove(&k);
                    }
                    None => break,
                }
            }
        }

        let table = guard
            .entry(world_id.to_string())
            .or_insert_with(|| WorldOpTable {
                last_access: tick,
                slots: HashMap::new(),
            });
        table.last_access = tick;

        if let Some(existing) = table.slots.get(op_id).cloned() {
            match existing {
                LedgerSlot::InFlight {
                    args_hash: inflight_hash,
                } => {
                    if inflight_hash != args_hash {
                        return BeginOpResult::Conflict {
                            existing_tool: "in_flight".to_string(),
                        };
                    }
                    return BeginOpResult::InProgress;
                }
                LedgerSlot::Completed {
                    args_hash: done_hash,
                    tool,
                    result,
                    revision_before,
                    revision_after,
                    expires_at,
                    ..
                } => {
                    if expires_at > now {
                        if done_hash == args_hash {
                            return BeginOpResult::Replay {
                                result,
                                revision_before,
                                revision_after,
                            };
                        } else {
                            return BeginOpResult::Conflict {
                                existing_tool: tool,
                            };
                        }
                    }
                }
            }
        }

        table.slots.insert(
            op_id.to_string(),
            LedgerSlot::InFlight {
                args_hash: args_hash.to_string(),
            },
        );
        BeginOpResult::Proceed(OpInFlightGuard {
            ledger: Arc::clone(self),
            world_id: world_id.to_string(),
            op_id: op_id.to_string(),
            args_hash: args_hash.to_string(),
            committed: false,
        })
    }
}

fn canonicalize_value(v: &Value) -> Value {
    match v {
        Value::Object(map) => {
            let mut sorted = BTreeMap::new();
            for (k, val) in map {
                sorted.insert(k.clone(), canonicalize_value(val));
            }
            let mut out = Map::new();
            for (k, val) in sorted {
                out.insert(k, val);
            }
            Value::Object(out)
        }
        Value::Array(arr) => Value::Array(arr.iter().map(canonicalize_value).collect()),
        _ => v.clone(),
    }
}

/// Deterministic SHA-256 fingerprint of `(tool, canonical_args)` excluding volatile presentation
/// flags (`compact`) so retries with identical semantics hash identically.
pub fn canonical_args_hash(tool: &str, args: &Value) -> String {
    let mut cleaned = args.clone();
    if let Some(obj) = cleaned.as_object_mut() {
        obj.remove("compact");
    }
    let canon = json!({
        "tool": tool,
        "args": canonicalize_value(&cleaned),
    });
    let raw = serde_json::to_string(&canon).unwrap_or_default();
    sha256_bytes_hex(raw.as_bytes())
}

/// Strip base64 image blocks from cached receipts to keep memory strictly bounded across 256 ops.
pub fn strip_images_for_cache(resp: &Value) -> Value {
    let mut cloned = resp.clone();
    if let Some(content) = cloned.get_mut("content").and_then(|v| v.as_array_mut()) {
        let mut stripped_images = 0usize;
        content.retain(|item| {
            let is_img = item.get("type").and_then(|t| t.as_str()) == Some("image");
            if is_img {
                stripped_images += 1;
            }
            !is_img
        });
        if stripped_images > 0 && content.is_empty() {
            content.push(json!({
                "type": "text",
                "text": serde_json::to_string(&json!({
                    "ok": true,
                    "images_omitted_in_replay_cache": stripped_images
                })).unwrap_or_default()
            }));
        }
    }
    cloned
}

/// Annotate an MCP tool response (both text JSON fallback and `structuredContent`) with `op_id`
/// replay metadata.
pub fn attach_op_metadata(
    resp: &mut Value,
    op_id: &str,
    replayed: bool,
    revision_before: u64,
    revision_after: u64,
    session_epoch_id: &str,
) {
    if let Some(content) = resp.get_mut("content").and_then(|v| v.as_array_mut())
        && let Some(text_item) = content
            .iter_mut()
            .rev()
            .find(|it| it.get("type").and_then(|t| t.as_str()) == Some("text"))
        && let Some(raw_txt) = text_item.get("text").and_then(|t| t.as_str())
        && let Ok(mut parsed) = serde_json::from_str::<Value>(raw_txt)
        && let Some(obj) = parsed.as_object_mut()
    {
        obj.insert("op_id".into(), json!(op_id));
        obj.insert("replayed".into(), json!(replayed));
        obj.insert("revision_before".into(), json!(revision_before));
        obj.insert("revision_after".into(), json!(revision_after));
        obj.insert("session_epoch_id".into(), json!(session_epoch_id));
        if let Ok(updated) = serde_json::to_string_pretty(&parsed) {
            text_item["text"] = Value::String(updated);
        }
    }
    if let Some(sc) = resp
        .get_mut("structuredContent")
        .and_then(|v| v.as_object_mut())
    {
        sc.insert("op_id".into(), json!(op_id));
        sc.insert("replayed".into(), json!(replayed));
        sc.insert("revision_before".into(), json!(revision_before));
        sc.insert("revision_after".into(), json!(revision_after));
        sc.insert("session_epoch_id".into(), json!(session_epoch_id));
    }
}

struct DryRunFlagGuard {
    wf: Arc<WorkflowEntry>,
}

impl Drop for DryRunFlagGuard {
    fn drop(&mut self) {
        self.wf.dry_run_active.store(false, Ordering::Release);
    }
}

/// Execute a `WorldTx` tool in full `dry_run` preview mode: checks region locks + executes inside
/// the world's transaction log while suppressing Studio broadcasts, extracts exact `would_write_blocks`,
/// `bounds`, and `materials_delta`, then rolls back ALL voxel/metadata changes so the world stays
/// bit-for-bit unchanged and `op_id` is never consumed.
pub async fn run_world_tx_dry_run(
    state: Arc<AppState>,
    wf: Arc<WorkflowEntry>,
    tool: &str,
    args: &Value,
    query_world: Option<&str>,
) -> Result<Value, String> {
    // Serialize dry-run rollback window on this workflow so concurrent real edits cannot interleave.
    let _dry_mutex = wf.dry_run_lock.lock().await;
    wf.dry_run_active.store(true, Ordering::Release);
    let _flag_guard = DryRunFlagGuard { wf: wf.clone() };

    // 1. Pre-check region locks before executing so agent conflicts are surfaced immediately
    {
        let w = wf.world.read();
        super::protocol::check_agent_region_for_args(&w, args)?;
    }

    // 2. Snapshot lightweight world metadata AND isolate undo/redo stacks before executing so a
    //    large dry-run preview (or an already-full undo_stack at max_undo_depth) can NEVER evict
    //    pre-existing user undo history or skip rollback!
    let (
        rev_before,
        saved_undo_stack,
        redo_before,
        parts_before,
        arch_bounds_before,
        last_tx_bounds_before,
        last_tx_blocks_before,
        last_tx_restore_before,
        last_diff_before,
        last_diff_rev_before,
        intent_before,
        refspec_before,
        non_air_before,
    ) = {
        let mut w = wf.world.write();
        let saved_undo = std::mem::take(&mut w.undo_stack);
        let saved_redo = std::mem::take(&mut w.redo_stack);
        (
            w.revision,
            saved_undo,
            saved_redo,
            w.parts.clone(),
            w.arch_edit_bounds,
            w.last_tx_bounds,
            w.last_tx_blocks,
            w.last_tx_restore_deltas.clone(),
            w.last_diff_summary().cloned(),
            w.revision,
            w.intent_ledger.clone(),
            w.refspec.clone(),
            w.info().non_air_blocks,
        )
    };

    // 3. Execute tool cleanly (strip `dry_run` from forwarded args so inner op executes its normal write path,
    //    EXCEPT `ouranix_fix` which already implements its own non-mutating native `dry_run` preview!)
    if tool == "ouranix_fix" {
        // Restore isolated undo/redo stacks immediately because native `ouranix_fix(dry_run=true)`
        // does not mutate world blocks or push transactions.
        {
            let mut w = wf.world.write();
            w.undo_stack = saved_undo_stack;
            w.redo_stack = redo_before;
        }
        let mut inner_res = super::execute_tool_inner(state, tool, args, query_world).await?;
        if let Some(content) = inner_res.get_mut("content").and_then(|v| v.as_array_mut())
            && let Some(first) = content.first_mut()
            && let Some(raw_txt) = first.get("text").and_then(|v| v.as_str())
            && let Ok(mut parsed) = serde_json::from_str::<Value>(raw_txt)
            && let Some(obj) = parsed.as_object_mut()
        {
            obj.insert("dry_run".into(), json!(true));
            obj.insert("current_revision".into(), json!(rev_before));
            obj.insert("region_lock_checked".into(), json!(true));
            if let Ok(s) = serde_json::to_string_pretty(&parsed) {
                first["text"] = Value::String(s);
            }
        }
        return Ok(inner_res);
    }

    let mut clean_args = args.clone();
    if let Some(obj) = clean_args.as_object_mut() {
        obj.remove("dry_run");
        obj.remove("op_id");
        obj.remove("expected_revision");
    }

    let exec_res = super::execute_tool_inner(state, tool, &clean_args, query_world).await;

    // 4. Compute exact diff metrics AND unconditionally roll back all world state!
    let (would_write_blocks, bounds, materials_delta, net_block_delta) = {
        let mut w = wf.world.write();
        if w.has_active_tx() {
            let _ = w.rollback_active_tx();
        }
        let non_air_after = w.info().non_air_blocks;
        let diff_opt = w.diff_summary_for_rev(rev_before);
        let (written, bbox, mat_deltas) = if let Some(d) = diff_opt {
            (
                d.changed_voxels,
                d.bbox,
                d.material_deltas
                    .into_iter()
                    .map(|(k, v)| json!([k, v]))
                    .collect::<Vec<Value>>(),
            )
        } else {
            (w.last_tx_blocks, w.last_tx_bounds, Vec::new())
        };

        // Roll back ALL transactions committed during this dry-run (even when the pre-existing
        // undo_stack was full or the previewed edit was massive!)
        while w.undo().is_some() {}
        // Restore pre-existing undo/redo stacks & every metadata field bit-for-bit
        w.undo_stack = saved_undo_stack;
        w.revision = rev_before;
        w.redo_stack = redo_before;
        w.parts = parts_before;
        w.arch_edit_bounds = arch_bounds_before;
        w.last_tx_bounds = last_tx_bounds_before;
        w.last_tx_blocks = last_tx_blocks_before;
        w.last_tx_restore_deltas = last_tx_restore_before;
        w.restore_last_diff_summary(last_diff_before, last_diff_rev_before);
        w.intent_ledger = intent_before;
        w.refspec = refspec_before;

        (
            written,
            bbox,
            mat_deltas,
            non_air_after as i64 - non_air_before as i64,
        )
    };

    // Propagate any validation/execution error cleanly (world is already restored!)
    exec_res?;

    let preview = json!({
        "ok": true,
        "dry_run": true,
        "tool": tool,
        "world_id": wf.id,
        "current_revision": rev_before,
        "would_write_blocks": would_write_blocks,
        "net_non_air_delta": net_block_delta,
        "bounds": bounds,
        "materials_delta": materials_delta,
        "region_lock_checked": true,
        "op_id_consumed": false,
        "note": "Dry-run preview only: world state is unchanged, no applied audit/recipe step was recorded, and op_id was not consumed."
    });
    Ok(super::text_ok(preview))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::handle_mcp_payload_with_profile;
    use crate::server::make_test_app_state;
    use crate::weak_mode::McpProfile;

    #[tokio::test]
    async fn test_slice_a2_mutation_envelope_idempotency_conflict_inflight_revision_and_dry_run() {
        let (st, tmp) = make_test_app_state("slice_a2_mutation");

        // 1. Seed world and capture initial revision
        let _ = handle_mcp_payload_with_profile(
            st.clone(),
            json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"ouranix_new_world","arguments":{"world_id":"a2_w","name":"A2Test"}}}),
            None,
            McpProfile::Full,
        )
        .await
        .unwrap();

        let rev0 = st
            .workflows
            .get_or_create(Some("a2_w"), None)
            .world
            .read()
            .revision;

        // 2. Dry-run on fill_box: returns would_write_blocks, bounds, materials_delta;
        //    leaves world blocks/revision/undo/recipe unchanged AND does NOT consume `op_id`!
        let dry_resp = handle_mcp_payload_with_profile(
            st.clone(),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"ouranix_fill_box","arguments":{
                "world_id":"a2_w","op_id":"op-fill-1","dry_run":true,
                "x0":0,"y0":64,"z0":0,"x1":2,"y1":66,"z1":2,"block":"stone_bricks"
            }}}),
            None,
            McpProfile::Full,
        )
        .await
        .unwrap();
        let dry_sc = &dry_resp["result"]["structuredContent"];
        assert_eq!(dry_sc["ok"], json!(true));
        assert_eq!(dry_sc["dry_run"], json!(true));
        assert_eq!(dry_sc["would_write_blocks"], json!(27));
        assert_eq!(dry_sc["bounds"], json!([0, 64, 0, 2, 66, 2]));
        assert_eq!(dry_sc["op_id_consumed"], json!(false));
        assert!(!dry_sc["materials_delta"].as_array().unwrap().is_empty());
        {
            let wf = st.workflows.get_or_create(Some("a2_w"), None);
            let w = wf.world.read();
            assert_eq!(w.info().non_air_blocks, 0, "dry_run must NOT write blocks");
            assert_eq!(w.revision, rev0, "dry_run must NOT advance revision");
            assert!(
                w.undo_stack.is_empty(),
                "dry_run must NOT pollute undo_stack"
            );
            assert!(
                wf.snapshot_recipe_steps().is_empty(),
                "dry_run must NOT record applied recipe step"
            );
        }

        // 3. Dry-run MUST detect region lock conflicts when `agent_id` violates a claimed region!
        let _ = handle_mcp_payload_with_profile(
            st.clone(),
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"ouranix_claim_region","arguments":{
                "world_id":"a2_w","agent_id":"owner_a","min_x":-4,"max_x":4,"min_z":-4,"max_z":4
            }}}),
            None,
            McpProfile::Full,
        )
        .await
        .unwrap();
        let dry_locked = handle_mcp_payload_with_profile(
            st.clone(),
            json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"ouranix_fill_box","arguments":{
                "world_id":"a2_w","dry_run":true,"agent_id":"intruder_b",
                "x0":0,"y0":64,"z0":0,"x1":2,"y1":66,"z1":2,"block":"stone_bricks"
            }}}),
            None,
            McpProfile::Full,
        )
        .await
        .unwrap();
        assert_eq!(dry_locked["result"]["isError"], json!(true));
        assert_eq!(
            dry_locked["result"]["error"]["code"],
            json!("REGION_LOCKED")
        );

        // Release region lock for subsequent tests
        let _ = handle_mcp_payload_with_profile(
            st.clone(),
            json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"ouranix_release_region","arguments":{"world_id":"a2_w","agent_id":"owner_a"}}}),
            None,
            McpProfile::Full,
        )
        .await
        .unwrap();

        // 4. Dry-run on external side-effect tool (`ouranix_export_litematic`) MUST return DRY_RUN_UNSUPPORTED!
        let dry_exp = handle_mcp_payload_with_profile(
            st.clone(),
            json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"ouranix_export_litematic","arguments":{"world_id":"a2_w","name":"x","dry_run":true}}}),
            None,
            McpProfile::Full,
        )
        .await
        .unwrap();
        assert_eq!(dry_exp["result"]["isError"], json!(true));
        assert_eq!(
            dry_exp["result"]["error"]["code"],
            json!("DRY_RUN_UNSUPPORTED")
        );

        // 5. Real write reusing `op_id="op-fill-1"` (NOT consumed by dry_run!) succeeds once,
        //    second identical call replays cleanly (`replayed: true`) without changing revision!
        let cur_rev = st
            .workflows
            .get_or_create(Some("a2_w"), None)
            .world
            .read()
            .revision;
        let real1 = handle_mcp_payload_with_profile(
            st.clone(),
            json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"ouranix_fill_box","arguments":{
                "world_id":"a2_w","op_id":"op-fill-1","expected_revision":cur_rev,
                "x0":0,"y0":64,"z0":0,"x1":2,"y1":66,"z1":2,"block":"stone_bricks"
            }}}),
            None,
            McpProfile::Full,
        )
        .await
        .unwrap();
        assert_eq!(
            real1["result"]["structuredContent"]["replayed"],
            json!(false)
        );
        let rev_after_1 = st
            .workflows
            .get_or_create(Some("a2_w"), None)
            .world
            .read()
            .revision;
        assert!(rev_after_1 > cur_rev);

        let real2 = handle_mcp_payload_with_profile(
            st.clone(),
            json!({"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"ouranix_fill_box","arguments":{
                "world_id":"a2_w","op_id":"op-fill-1","expected_revision":cur_rev,
                "x0":0,"y0":64,"z0":0,"x1":2,"y1":66,"z1":2,"block":"stone_bricks"
            }}}),
            None,
            McpProfile::Full,
        )
        .await
        .unwrap();
        assert_eq!(
            real2["result"]["structuredContent"]["replayed"],
            json!(true)
        );
        assert_eq!(
            st.workflows
                .get_or_create(Some("a2_w"), None)
                .world
                .read()
                .revision,
            rev_after_1,
            "Idempotent replay must NOT execute a second write or advance revision"
        );

        // 6. Same `op_id` with DIFFERENT args MUST fail with OP_ID_CONFLICT!
        let conflict = handle_mcp_payload_with_profile(
            st.clone(),
            json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"ouranix_fill_box","arguments":{
                "world_id":"a2_w","op_id":"op-fill-1",
                "x0":0,"y0":64,"z0":0,"x1":2,"y1":66,"z1":2,"block":"oak_planks"
            }}}),
            None,
            McpProfile::Full,
        )
        .await
        .unwrap();
        assert_eq!(conflict["result"]["isError"], json!(true));
        assert_eq!(conflict["result"]["error"]["code"], json!("OP_ID_CONFLICT"));

        // 7. Stale `expected_revision` MUST fail with REVISION_CONFLICT mentioning current revision!
        let rev_conflict = handle_mcp_payload_with_profile(
            st.clone(),
            json!({"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"ouranix_fill_box","arguments":{
                "world_id":"a2_w","op_id":"op-fill-2","expected_revision":999999,
                "x0":4,"y0":64,"z0":0,"x1":5,"y1":65,"z1":1,"block":"stone_bricks"
            }}}),
            None,
            McpProfile::Full,
        )
        .await
        .unwrap();
        assert_eq!(rev_conflict["result"]["isError"], json!(true));
        assert_eq!(
            rev_conflict["result"]["error"]["code"],
            json!("REVISION_CONFLICT")
        );
        assert!(
            rev_conflict["result"]["error"]["message"]
                .as_str()
                .unwrap_or("")
                .contains(&rev_after_1.to_string())
        );

        // 8. Concurrent in-flight same `op_id` MUST reject with OP_IN_PROGRESS!
        let hash_inflight = canonical_args_hash(
            "ouranix_fill_box",
            &json!({"world_id":"a2_w","op_id":"op-concurrent","x0":10,"y0":64,"z0":10,"x1":10,"y1":64,"z1":10,"block":"stone"}),
        );
        let guard_in = match st
            .mutation_ledger
            .begin_op("a2_w", "op-concurrent", &hash_inflight)
        {
            BeginOpResult::Proceed(g) => g,
            _ => panic!("Expected initial Proceed guard"),
        };
        let concurrent_res = handle_mcp_payload_with_profile(
            st.clone(),
            json!({"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"ouranix_fill_box","arguments":{
                "world_id":"a2_w","op_id":"op-concurrent",
                "x0":10,"y0":64,"z0":10,"x1":10,"y1":64,"z1":10,"block":"stone"
            }}}),
            None,
            McpProfile::Full,
        )
        .await
        .unwrap();
        assert_eq!(concurrent_res["result"]["isError"], json!(true));
        assert_eq!(
            concurrent_res["result"]["error"]["code"],
            json!("OP_IN_PROGRESS")
        );
        drop(guard_in);

        // 9. Image stripping helper MUST remove all base64 image blocks from cached receipts!
        let with_img = json!({
            "content": [
                {"type": "image", "data": "iVBORw0KGgoAAAANSUhEUg==", "mimeType": "image/png"},
                {"type": "text", "text": "{\"ok\":true,\"saved_path\":\"exports/a.png\"}"}
            ],
            "structuredContent": {"ok": true, "saved_path": "exports/a.png"}
        });
        let stripped = strip_images_for_cache(&with_img);
        assert!(
            !serde_json::to_string(&stripped)
                .unwrap()
                .contains("iVBORw0KGgo"),
            "Cached receipt must NEVER retain base64 image blobs"
        );

        // 10. File-backed AuditLogger MUST record dry_run=true without marking it as applied (`status == "dry_run"`)
        let audit_path = tmp.join("a2_real_audit.jsonl");
        let st_file = Arc::new(crate::server::AppState {
            workflows: crate::projects::WorkflowManager::init(
                st.assets_dir.clone(),
                tmp.join("projects_audit"),
                st.mods.clone(),
            ),
            mods: st.mods.clone(),
            library: st.library.clone(),
            prompt_perturb: st.prompt_perturb.clone(),
            user_config: st.user_config.clone(),
            config_path: st.config_path.clone(),
            sse_sessions: st.sse_sessions.clone(),
            studio_jobs: st.studio_jobs.clone(),
            assets_dir: st.assets_dir.clone(),
            exports_dir: st.exports_dir.clone(),
            web_dir: st.web_dir.clone(),
            port: st.port,
            tcp_port: st.tcp_port,
            allow_remote: false,
            trusted_proxy: false,
            auth_token: None,
            audit_log: Arc::new(crate::audit_log::AuditLogger::new(audit_path.clone())),
            http_inflight_sem: st.http_inflight_sem.clone(),
            http_rate_limiter: st.http_rate_limiter.clone(),
            tcp_part_ledger: st.tcp_part_ledger.clone(),
            capture_dedup: st.capture_dedup.clone(),
            weak_ledger: st.weak_ledger.clone(),
            mutation_ledger: Arc::new(MutationLedger::new()),
            auth_exchange: Arc::new(parking_lot::Mutex::new(
                crate::server::AuthExchangeStore::new(),
            )),
        });
        let _ = handle_mcp_payload_with_profile(
            st_file,
            json!({"jsonrpc":"2.0","id":12,"method":"tools/call","params":{"name":"ouranix_fill_box","arguments":{
                "world_id":"a2_audit_w","dry_run":true,
                "x0":0,"y0":64,"z0":0,"x1":1,"y1":65,"z1":1,"block":"stone_bricks"
            }}}),
            None,
            McpProfile::Full,
        )
        .await
        .unwrap();
        let audit_txt = std::fs::read_to_string(&audit_path).unwrap_or_default();
        assert!(
            audit_txt.contains("\"dry_run\":true") && audit_txt.contains("\"status\":\"dry_run\""),
            "Audit log must record dry_run=true status cleanly: {}",
            audit_txt
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn test_concurrent_preview_then_external_write_rejects_commit_and_preserves_full_undo() {
        let (st, tmp) = make_test_app_state("concurrent_preview_guard");
        let wf = st.workflows.get_or_create(Some("preview_race_w"), None);
        {
            let mut w = wf.world.write();
            w.set_max_undo_depth(2);
        }

        // 1. Fill undo_stack completely to max_undo_depth (2) with two baseline writes
        for (i, z) in [(1, 0), (2, 10)] {
            let r = handle_mcp_payload_with_profile(
                st.clone(),
                json!({"jsonrpc":"2.0","id":i,"method":"tools/call","params":{"name":"ouranix_fill_box","arguments":{
                    "world_id":"preview_race_w",
                    "x0":0,"y0":64,"z0":z,"x1":1,"y1":64,"z1":z,"block":"oak_planks",
                    "label": format!("base_{i}")
                }}}),
                None,
                McpProfile::Full,
            )
            .await
            .unwrap();
            assert!(r["result"].get("isError").is_none());
        }
        let rev_after_base = wf.world.read().revision;
        assert_eq!(wf.world.read().undo_stack.len(), 2);

        // 2. Agent A previews a box edit (`dry_run: true`) while undo_stack is FULL (2/2)
        let preview_res = handle_mcp_payload_with_profile(
            st.clone(),
            json!({"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"ouranix_fill_box","arguments":{
                "world_id":"preview_race_w","dry_run":true,
                "x0":20,"y0":64,"z0":20,"x1":22,"y1":66,"z1":22,"block":"deepslate_bricks"
            }}}),
            None,
            McpProfile::Full,
        )
        .await
        .unwrap();
        assert!(preview_res["result"].get("isError").is_none());
        let pv_json: Value = serde_json::from_str(
            preview_res["result"]["content"][0]["text"]
                .as_str()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(pv_json["dry_run"], json!(true));
        assert_eq!(pv_json["current_revision"], json!(rev_after_base));
        assert_eq!(pv_json["would_write_blocks"], json!(27));
        // Preview MUST roll back 100% AND preserve both pre-existing undo records intact!
        {
            let w = wf.world.read();
            assert_eq!(
                w.get_id(20, 64, 20),
                0,
                "Previewed blocks must be rolled back even when undo_stack is full"
            );
            assert_eq!(w.revision, rev_after_base);
            assert_eq!(
                w.undo_stack.len(),
                2,
                "Pre-existing undo history must not be evicted by dry_run"
            );
            assert_eq!(w.undo_stack[0].label(), "base_1");
            assert_eq!(w.undo_stack[1].label(), "base_2");
        }

        // 3. Concurrently, Agent B writes to overlapping coordinates, advancing revision!
        let writer_b = handle_mcp_payload_with_profile(
            st.clone(),
            json!({"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"ouranix_fill_box","arguments":{
                "world_id":"preview_race_w",
                "x0":20,"y0":64,"z0":20,"x1":21,"y1":64,"z1":21,"block":"gold_block",
                "label":"agent_b_commit"
            }}}),
            None,
            McpProfile::Full,
        )
        .await
        .unwrap();
        assert!(writer_b["result"].get("isError").is_none());
        let rev_after_b = wf.world.read().revision;
        assert_eq!(rev_after_b, rev_after_base + 1);

        // 4. Agent A tries to commit its previewed edit using stale `expected_revision = rev_after_base`
        //    -> MUST be REJECTED with REVISION_CONFLICT and zero mutation!
        let stale_commit = handle_mcp_payload_with_profile(
            st.clone(),
            json!({"jsonrpc":"2.0","id":12,"method":"tools/call","params":{"name":"ouranix_fill_box","arguments":{
                "world_id":"preview_race_w",
                "op_id":"agent-a-commit-1",
                "expected_revision":rev_after_base,
                "x0":20,"y0":64,"z0":20,"x1":22,"y1":66,"z1":22,"block":"deepslate_bricks"
            }}}),
            None,
            McpProfile::Full,
        )
        .await
        .unwrap();
        assert_eq!(stale_commit["result"]["isError"], json!(true));
        assert_eq!(
            stale_commit["result"]["error"]["code"],
            json!("REVISION_CONFLICT")
        );
        let msg = stale_commit["result"]["error"]["message"]
            .as_str()
            .unwrap_or("");
        assert!(
            msg.contains(&format!("revision {rev_after_b}")),
            "Conflict message must report latest revision {rev_after_b}: {msg}"
        );
        // Agent B's gold_block MUST remain intact and Agent A's deepslate_bricks MUST NOT be written!
        {
            let w = wf.world.read();
            assert_eq!(w.revision, rev_after_b);
            assert_eq!(w.palette.vis(w.get_id(20, 64, 20)).base_name, "gold_block");
            assert_eq!(w.get_id(22, 66, 22), 0);
        }

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
