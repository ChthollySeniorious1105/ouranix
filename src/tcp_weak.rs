//! Line-delimited JSON (NDJSON) Pure-TCP server (`127.0.0.1:7861`) for code-first weak/lightweight clients.
//!
//! - **Is / Is not**: Direct TCP transport into the same `AppState` worlds used by HTTP/MCP and Studio;
//!   not an MCP JSON-RPC endpoint and not TLS-encrypted (bind loopback or tunnel over SSH/VPN remotely).
//! - **Must / Must not**:
//!   - MUST authenticate every connection when `--auth-token` is configured.
//!   - MUST enforce bounded line reads (`take(4 MiB + 2)`), `300s` read / `30s` write timeouts,
//!     `Semaphore(64)` connection cap, and per-frame `catch_unwind` returning generic error receipts.
//!   - `pack_receipt_v2` MUST preserve structured `data` keys (`verdict`, `defect_budget`, `blocking_defects`, etc.)
//!     even when compacting oversized (>6000 char) responses — NEVER drop `env["data"]` wholesale.
//!   - MUST attach `diff_summary` ONLY when `world.revision` actually advanced during the current request.
//! - **Boundaries & caveats**: Shares the global `World` lock discipline (`parking_lot`); `part_id` spatial
//!   ledgers and `txn_mark` checkpoints are scoped per world ID in RAM and cleared on server restart.

use crate::mcp::{execute_tool_with_profile, tools_manifest};
use crate::raycast::{camera_for_named_view, render_camera_png_ex};
use crate::server::{AppState, broadcast_workflow_dirty};
use crate::weak_mode::{McpProfile, run_craft_audit};
use futures_util::FutureExt;
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

#[derive(Clone, Debug)]
pub struct PartRecord {
    pub id: String,
    pub op: String,
    pub kind: String,
    pub bounds: [i32; 6], // [x0, y0, z0, x1, y1, z1]
    pub blocks: usize,
    pub revision: u64,
}

impl PartRecord {
    pub fn to_anchor_json(&self) -> Value {
        let [x0, y0, z0, x1, y1, z1] = self.bounds;
        let w = (x1 - x0 + 1).max(0);
        let h = (y1 - y0 + 1).max(0);
        let d = (z1 - z0 + 1).max(0);
        json!({
            "id": self.id,
            "op": self.op,
            "kind": self.kind,
            "bounds": self.bounds,
            "size": [w, h, d],
            "center": [(x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2],
            "base_y": y0,
            "top_y": y1,
            "roof_y": y1 + 1,
            "west_x": x0,
            "east_x": x1,
            "north_z": z0,
            "south_z": z1,
            "blocks": self.blocks,
            "revision": self.revision,
        })
    }
}

#[derive(Default)]
struct WorldTcpState {
    world_uid: u64,
    parts: Vec<PartRecord>,
    auto_seq: u32,
    marks: HashMap<String, usize>,
    last_access: u64,
}

const MAX_TCP_LEDGER_WORLDS: usize = 64;
const MAX_TCP_PARTS_PER_WORLD: usize = 256;
const MAX_TCP_MARKS_PER_WORLD: usize = 64;

/// Per-`AppState` bounded spatial part & checkpoint ledger (zero process-global mutable singletons).
#[derive(Default)]
pub struct TcpPartLedger {
    inner: Mutex<HashMap<String, WorldTcpState>>,
    clock: AtomicU64,
}

impl TcpPartLedger {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(HashMap::new()),
            clock: AtomicU64::new(1),
        }
    }

    fn evict_if_needed(map: &mut HashMap<String, WorldTcpState>, keep_id: &str) {
        while map.len() > MAX_TCP_LEDGER_WORLDS {
            let oldest = map
                .iter()
                .filter(|(k, _)| k.as_str() != keep_id)
                .min_by_key(|(_, v)| v.last_access)
                .map(|(k, _)| k.clone());
            match oldest {
                Some(k) => {
                    map.remove(&k);
                }
                None => break,
            }
        }
    }

    fn ensure_world_state<'a>(
        &self,
        map: &'a mut HashMap<String, WorldTcpState>,
        wf_id: &str,
        world_uid: u64,
    ) -> &'a mut WorldTcpState {
        let tick = self.clock.fetch_add(1, Ordering::Relaxed);
        if !map.contains_key(wf_id) {
            Self::evict_if_needed(map, wf_id);
            map.insert(
                wf_id.to_string(),
                WorldTcpState {
                    world_uid,
                    last_access: tick,
                    ..Default::default()
                },
            );
        }
        let st = map.get_mut(wf_id).expect("world entry inserted");
        st.last_access = tick;
        if st.world_uid != world_uid {
            st.world_uid = world_uid;
            st.parts.clear();
            st.auto_seq = 0;
            st.marks.clear();
        }
        st
    }

    /// Remove a deleted or reset world from this `AppState`'s part ledger.
    pub fn clear_world(&self, wf_id: &str) {
        self.inner.lock().remove(wf_id);
    }

    pub fn world_count(&self) -> usize {
        self.inner.lock().len()
    }

    pub fn clear_world_parts(&self, wf_id: &str, world_uid: u64) {
        let mut g = self.inner.lock();
        let st = self.ensure_world_state(&mut g, wf_id, world_uid);
        st.world_uid = world_uid;
        st.parts.clear();
        st.auto_seq = 0;
        st.marks.clear();
    }

    pub fn record_part(&self, wf_id: &str, world_uid: u64, spec: PartRecordSpec<'_>) -> PartRecord {
        let PartRecordSpec {
            explicit_id,
            op,
            kind,
            bounds,
            blocks,
            revision,
        } = spec;
        let mut g = self.inner.lock();
        let st = self.ensure_world_state(&mut g, wf_id, world_uid);
        let pid = match explicit_id.map(|s| s.trim()).filter(|s| !s.is_empty()) {
            Some(s) => s.to_string(),
            None => {
                st.auto_seq += 1;
                let stem = if !kind.is_empty() { kind } else { op };
                format!("{}_{}", stem, st.auto_seq)
            }
        };
        let rec = PartRecord {
            id: pid.clone(),
            op: op.to_string(),
            kind: kind.to_string(),
            bounds,
            blocks,
            revision,
        };
        if let Some(existing) = st.parts.iter_mut().find(|p| p.id == pid) {
            *existing = rec.clone();
        } else {
            if st.parts.len() >= MAX_TCP_PARTS_PER_WORLD {
                st.parts.remove(0);
            }
            st.parts.push(rec.clone());
        }
        Self::evict_if_needed(&mut g, wf_id);
        rec
    }

    pub fn list_parts(&self, wf_id: &str, world_uid: u64) -> Vec<PartRecord> {
        let mut g = self.inner.lock();
        self.ensure_world_state(&mut g, wf_id, world_uid)
            .parts
            .clone()
    }

    /// Replace the cached TCP part list for `(wf_id, world_uid)` (used by atomic `pipe` rollback).
    pub fn restore_parts(&self, wf_id: &str, world_uid: u64, parts: Vec<PartRecord>) {
        let mut g = self.inner.lock();
        let st = self.ensure_world_state(&mut g, wf_id, world_uid);
        st.parts = parts;
    }

    /// Synchronize TCP spatial part ledger from `world.parts` (rehydrates after `load_world`
    /// or when parts were recorded via MCP/Studio so `status`/`parts`/`see(mode="parts_color")`
    /// never falsely report 0 parts).
    pub fn sync_from_world(&self, wf_id: &str, world: &crate::world::World) -> Vec<PartRecord> {
        let mut g = self.inner.lock();
        let st = self.ensure_world_state(&mut g, wf_id, world.uid);
        if !world.parts.is_empty() {
            let mut merged: Vec<PartRecord> = world
                .parts
                .values()
                .map(|p| PartRecord {
                    id: p.part_id.clone(),
                    op: p.op.clone(),
                    kind: p.kind.clone(),
                    bounds: p.bounds,
                    blocks: p.voxel_count,
                    revision: p.revision,
                })
                .collect();
            merged.sort_by(|a, b| a.revision.cmp(&b.revision).then_with(|| a.id.cmp(&b.id)));
            if merged.len() > MAX_TCP_PARTS_PER_WORLD {
                let drop_n = merged.len() - MAX_TCP_PARTS_PER_WORLD;
                merged.drain(0..drop_n);
            }
            st.parts = merged;
        }
        st.parts.clone()
    }

    pub fn set_mark(&self, wf_id: &str, world_uid: u64, label: String, depth: usize) {
        let mut g = self.inner.lock();
        let st = self.ensure_world_state(&mut g, wf_id, world_uid);
        if st.marks.len() >= MAX_TCP_MARKS_PER_WORLD
            && !st.marks.contains_key(&label)
            && let Some(drop_key) = st.marks.keys().next().cloned()
        {
            st.marks.remove(&drop_key);
        }
        st.marks.insert(label, depth);
    }

    pub fn get_mark(&self, wf_id: &str, world_uid: u64, label: &str) -> Option<usize> {
        let mut g = self.inner.lock();
        self.ensure_world_state(&mut g, wf_id, world_uid)
            .marks
            .get(label)
            .copied()
    }

    /// Resolve `@part.anchor` string references strictly (fail-loud on unknown part or field!)
    /// against both optional `pipe` variables AND this `AppState`'s world part ledger.
    pub fn resolve_world_part_refs(
        &self,
        wf_id: &str,
        world_uid: u64,
        val: &Value,
        extra_ctx: Option<&HashMap<String, Value>>,
    ) -> Result<Value, String> {
        let parts = self.list_parts(wf_id, world_uid);
        let mut ledger_anchors: HashMap<String, Value> = HashMap::with_capacity(parts.len());
        for p in parts {
            ledger_anchors.insert(p.id.clone(), p.to_anchor_json());
        }
        resolve_refs_recursive(val, "", wf_id, &ledger_anchors, extra_ctx)
    }
}

pub struct PartRecordSpec<'a> {
    pub explicit_id: Option<&'a str>,
    pub op: &'a str,
    pub kind: &'a str,
    pub bounds: [i32; 6],
    pub blocks: usize,
    pub revision: u64,
}

const MAX_TCP_LINE_BYTES: usize = 4 * 1024 * 1024;
const MAX_TCP_CONNECTIONS: usize = 64;
const TCP_IDLE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(300);
const TCP_WRITE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

enum BoundedLine {
    Line(String),
    Eof,
    TooLarge,
    TimedOut,
    IoErr,
}

/// Read a single NDJSON line bounded strictly to `max_bytes` payload bytes BEFORE allocating
/// unbounded memory, guarded by an idle/read timeout (`take(max_bytes + 2)` + `timeout`).
async fn read_bounded_line<R: tokio::io::AsyncBufRead + Unpin>(
    reader: &mut R,
    max_bytes: usize,
    timeout: std::time::Duration,
) -> BoundedLine {
    use tokio::io::AsyncReadExt;
    let mut buf: Vec<u8> = Vec::new();
    let limit = (max_bytes + 2) as u64;
    let fut = async {
        let mut limited = reader.take(limit);
        limited.read_until(b'\n', &mut buf).await
    };
    match tokio::time::timeout(timeout, fut).await {
        Err(_) => BoundedLine::TimedOut,
        Ok(Err(_)) => BoundedLine::IoErr,
        Ok(Ok(0)) => BoundedLine::Eof,
        Ok(Ok(_)) => {
            let ends_nl = buf.ends_with(b"\n");
            if ends_nl {
                buf.pop();
                if buf.ends_with(b"\r") {
                    buf.pop();
                }
            }
            if buf.len() > max_bytes {
                BoundedLine::TooLarge
            } else {
                BoundedLine::Line(String::from_utf8_lossy(&buf).into_owned())
            }
        }
    }
}

async fn write_tcp_frame(writer: &mut tokio::net::tcp::OwnedWriteHalf, frame: &Value) -> bool {
    let mut out = serde_json::to_string(frame)
        .unwrap_or_else(|_| "{\"ok\":false,\"verdict\":\"fail\"}".to_string());
    out.push('\n');
    let fut = async {
        writer.write_all(out.as_bytes()).await?;
        writer.flush().await
    };
    matches!(
        tokio::time::timeout(TCP_WRITE_TIMEOUT, fut).await,
        Ok(Ok(()))
    )
}

/// Bind and serve the pure TCP NDJSON Weak-Mode daemon sharing `Arc<AppState>` with Ouranix Studio HTTP `:7860`.
pub async fn serve_tcp_weak(
    state: Arc<AppState>,
    host: String,
    tcp_port: u16,
) -> Result<(), String> {
    let addr = format!("{}:{}", host, tcp_port);
    let listener = TcpListener::bind(&addr)
        .await
        .map_err(|e| format!("Failed to bind TCP Weak-Mode port {}: {}", addr, e))?;
    serve_tcp_weak_listener(state, listener, MAX_TCP_CONNECTIONS, TCP_IDLE_TIMEOUT).await
}

async fn serve_tcp_weak_listener(
    state: Arc<AppState>,
    listener: TcpListener,
    max_connections: usize,
    idle_timeout: std::time::Duration,
) -> Result<(), String> {
    let conn_sem = Arc::new(tokio::sync::Semaphore::new(max_connections.max(1)));
    loop {
        match listener.accept().await {
            Ok((mut stream, peer)) => match conn_sem.clone().try_acquire_owned() {
                Ok(permit) => {
                    let st = state.clone();
                    let peer_s = peer.to_string();
                    tokio::spawn(async move {
                        let _permit = permit;
                        handle_tcp_connection_with_limits(
                            st,
                            stream,
                            peer_s,
                            MAX_TCP_LINE_BYTES,
                            idle_timeout,
                        )
                        .await;
                    });
                }
                Err(_) => {
                    let busy = json!({
                        "contract": "receipt.v2",
                        "ok": false,
                        "verdict": "fail",
                        "summary": format!("Too many concurrent TCP connections (limit = {}).", max_connections),
                        "top_defects": [{"code": "TOO_MANY_CONNECTIONS", "fix_hint": "Close idle TCP sessions or retry shortly."}],
                        "next": []
                    });
                    let mut out = serde_json::to_string(&busy).unwrap_or_default();
                    out.push('\n');
                    let _ = tokio::time::timeout(std::time::Duration::from_secs(2), async {
                        let _ = stream.write_all(out.as_bytes()).await;
                        let _ = stream.flush().await;
                    })
                    .await;
                }
            },
            Err(e) => {
                eprintln!("[Ouranix TCP] accept error: {}", e);
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
        }
    }
}

#[cfg(test)]
async fn handle_tcp_connection(state: Arc<AppState>, stream: TcpStream) {
    let peer_s = stream
        .peer_addr()
        .map(|a| a.to_string())
        .unwrap_or_else(|_| "tcp-test".to_string());
    handle_tcp_connection_with_limits(state, stream, peer_s, MAX_TCP_LINE_BYTES, TCP_IDLE_TIMEOUT)
        .await;
}

async fn handle_tcp_connection_with_limits(
    state: Arc<AppState>,
    stream: TcpStream,
    peer_label: String,
    max_line_bytes: usize,
    idle_timeout: std::time::Duration,
) {
    let _ = stream.set_nodelay(true);
    let (reader, mut writer) = stream.into_split();
    let mut buf_reader = BufReader::new(reader);
    let mut session_world: Option<String> = None;
    let mut last_preview_hash: Option<String> = None;
    let mut session_authed = state
        .auth_token
        .as_ref()
        .map(|t| t.is_empty())
        .unwrap_or(true);

    loop {
        let raw_line = match read_bounded_line(&mut buf_reader, max_line_bytes, idle_timeout).await
        {
            BoundedLine::Line(s) => s,
            BoundedLine::Eof | BoundedLine::IoErr => break,
            BoundedLine::TooLarge => {
                let err = json!({
                    "contract": "receipt.v2",
                    "ok": false,
                    "verdict": "fail",
                    "summary": format!("Request line exceeded {} byte TCP frame limit; closing connection.", max_line_bytes),
                    "top_defects": [{"code": "FRAME_TOO_LARGE", "fix_hint": "Split huge batch into smaller steps or use pipe."}],
                    "next": []
                });
                let _ = write_tcp_frame(&mut writer, &err).await;
                break;
            }
            BoundedLine::TimedOut => {
                let err = json!({
                    "contract": "receipt.v2",
                    "ok": false,
                    "verdict": "fail",
                    "summary": format!("TCP session timed out after {}s of inactivity.", idle_timeout.as_secs()),
                    "top_defects": [{"code": "IDLE_TIMEOUT", "fix_hint": "Reconnect and send a new NDJSON frame."}],
                    "next": []
                });
                let _ = write_tcp_frame(&mut writer, &err).await;
                break;
            }
        };
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let t_req = std::time::Instant::now();
        let resp = match serde_json::from_str::<Value>(trimmed) {
            Ok(req) => {
                let req_op = req
                    .get("op")
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown")
                    .to_string();
                let req_summary = crate::audit_log::summarize_args_redacted(&req);
                // Enforce optional `--auth-token` on Pure-TCP sessions!
                if !session_authed {
                    let expected = state.auth_token.as_deref().unwrap_or("");
                    let supplied = req
                        .get("token")
                        .and_then(|v| v.as_str())
                        .or_else(|| {
                            req.get("args")
                                .and_then(|a| a.get("token"))
                                .and_then(|v| v.as_str())
                        })
                        .unwrap_or("");
                    let ok_tok = !expected.is_empty()
                        && supplied.len() == expected.len()
                        && supplied
                            .bytes()
                            .zip(expected.bytes())
                            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
                            == 0;
                    if ok_tok {
                        session_authed = true;
                        if req.get("op").and_then(|v| v.as_str()) == Some("auth") {
                            state.audit_log.record(crate::audit_log::AuditRecord {
                                ts_unix_ms: crate::audit_log::now_unix_ms(),
                                channel: "tcp",
                                actor: peer_label.clone(),
                                world_id: session_world.clone(),
                                op: "auth".to_string(),
                                profile: Some("weak".to_string()),
                                status: "ok",
                                duration_ms: t_req.elapsed().as_millis() as u64,
                                args_summary: req_summary,
                                error: None,
                                ..Default::default()
                            });
                            let ok_resp = json!({
                                "contract": "receipt.v2",
                                "id": req.get("id").cloned().unwrap_or(Value::Null),
                                "op": "auth",
                                "ok": true,
                                "verdict": "pass",
                                "summary": "TCP session authenticated.",
                                "top_defects": [],
                                "next": []
                            });
                            if !write_tcp_frame(&mut writer, &ok_resp).await {
                                break;
                            }
                            continue;
                        }
                    } else {
                        state.audit_log.record(crate::audit_log::AuditRecord {
                            ts_unix_ms: crate::audit_log::now_unix_ms(),
                            channel: "tcp",
                            actor: peer_label.clone(),
                            world_id: session_world.clone(),
                            op: req_op.clone(),
                            profile: Some("weak".to_string()),
                            status: "unauthorized",
                            duration_ms: t_req.elapsed().as_millis() as u64,
                            args_summary: req_summary,
                            error: Some("Unauthorized TCP frame".to_string()),
                            ..Default::default()
                        });
                        let unauth = json!({
                            "contract": "receipt.v2",
                            "id": req.get("id").cloned().unwrap_or(Value::Null),
                            "op": req_op,
                            "ok": false,
                            "verdict": "fail",
                            "summary": "Unauthorized TCP frame: send `{\"op\":\"auth\",\"token\":\"<OURANIX_AUTH_TOKEN>\"}` or include `\"token\"` in your frame.",
                            "top_defects": [{"code": "UNAUTHORIZED", "fix_hint": "Supply valid --auth-token."}],
                            "next": []
                        });
                        if !write_tcp_frame(&mut writer, &unauth).await {
                            break;
                        }
                        continue;
                    }
                }
                // Panic isolation: catch any unexpected panic inside a TCP op instead of terminating the daemon!
                let req_id = req.get("id").cloned().unwrap_or(Value::Null);
                let recipe_capture = {
                    let op_clean = req_op.trim().to_ascii_lowercase();
                    let op_norm = op_clean.strip_prefix("ouranix_").unwrap_or(&op_clean);
                    if op_norm == "new_world" || crate::recipe::is_recordable_tcp_op(op_norm) {
                        let pid = req
                            .get("part_id")
                            .or_else(|| req.get("args").and_then(|a| a.get("part_id")))
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string());
                        let step_args = if let Some(a) = req.get("args") {
                            a.clone()
                        } else if let Some(obj) = req.as_object() {
                            let mut m = serde_json::Map::new();
                            for (k, v) in obj {
                                if !matches!(
                                    k.as_str(),
                                    "id" | "op"
                                        | "tool"
                                        | "method"
                                        | "world"
                                        | "world_id"
                                        | "part_id"
                                        | "token"
                                        | "see"
                                        | "see_mode"
                                        | "see_preset"
                                ) {
                                    m.insert(k.clone(), v.clone());
                                }
                            }
                            Value::Object(m)
                        } else {
                            json!({})
                        };
                        Some((op_norm.to_string(), pid, step_args))
                    } else {
                        None
                    }
                };
                let fut = handle_tcp_request(
                    state.clone(),
                    req,
                    &mut session_world,
                    &mut last_preview_hash,
                );
                match std::panic::AssertUnwindSafe(fut).catch_unwind().await {
                    Ok(v) => {
                        let ok = v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false);
                        if ok && let Some((op_norm, pid, step_args)) = recipe_capture {
                            let wid = session_world
                                .as_deref()
                                .map(crate::projects::sanitize_world_id)
                                .unwrap_or_else(|| state.workflows.active_id.read().clone());
                            if let Some(wf) = state.workflows.entries.read().get(&wid).cloned() {
                                if op_norm == "new_world" {
                                    wf.clear_recipe_steps();
                                } else {
                                    let refspec_sha256 = wf
                                        .world
                                        .read()
                                        .refspec
                                        .as_ref()
                                        .map(|r| r.refspec_sha256.clone())
                                        .filter(|s| !s.is_empty());
                                    wf.record_recipe_step(crate::recipe::RecipeStep {
                                        op: Some(op_norm),
                                        tool: None,
                                        part_id: pid,
                                        save_as: None,
                                        refspec_sha256,
                                        args: step_args,
                                    });
                                }
                            }
                        }
                        let err_s = if ok {
                            None
                        } else {
                            v.get("summary")
                                .and_then(|s| s.as_str())
                                .map(|s| crate::audit_log::truncate_audit_text(s, 240))
                        };
                        let err_code = if ok {
                            None
                        } else {
                            v.get("top_defects")
                                .and_then(|d| d.as_array())
                                .and_then(|a| a.first())
                                .and_then(|d| d.get("code"))
                                .and_then(|c| c.as_str())
                                .map(|s| s.to_string())
                                .or_else(|| {
                                    err_s.as_deref().map(|s| {
                                        crate::mcp::classify_tool_error(&req_op, s).code.to_string()
                                    })
                                })
                        };
                        let world_revision = {
                            let wid = session_world
                                .as_deref()
                                .map(crate::projects::sanitize_world_id)
                                .unwrap_or_else(|| state.workflows.active_id.read().clone());
                            state
                                .workflows
                                .entries
                                .read()
                                .get(&wid)
                                .map(|wf| wf.world.read().revision)
                        };
                        let ts_unix_ms = crate::audit_log::now_unix_ms();
                        let duration_ms = t_req.elapsed().as_millis() as u64;
                        state
                            .audit_log
                            .record_tool_call(crate::audit_log::ToolCallRingEntry {
                                seq: 0,
                                ts_unix_ms,
                                transport: "tcp".to_string(),
                                tool: req_op.clone(),
                                world_id: session_world.clone(),
                                args_summary: req_summary.clone(),
                                duration_ms,
                                ok,
                                error_code: err_code,
                                error_message: err_s.clone(),
                                world_revision,
                            });
                        state.audit_log.record(crate::audit_log::AuditRecord {
                            ts_unix_ms,
                            channel: "tcp",
                            actor: peer_label.clone(),
                            world_id: session_world.clone(),
                            op: req_op,
                            profile: Some("weak".to_string()),
                            status: if ok { "ok" } else { "error" },
                            duration_ms,
                            args_summary: req_summary,
                            error: err_s,
                            ..Default::default()
                        });
                        v
                    }
                    Err(payload) => {
                        let msg = if let Some(s) = payload.downcast_ref::<&str>() {
                            (*s).to_string()
                        } else if let Some(s) = payload.downcast_ref::<String>() {
                            s.clone()
                        } else {
                            "unknown panic payload".to_string()
                        };
                        let rolled = state.workflows.rollback_dangling_transactions();
                        eprintln!(
                            "[Ouranix TCP PANIC] recovered on op '{}' (rolled_back_tx={}): {}",
                            req_op, rolled, msg
                        );
                        let ts_unix_ms = crate::audit_log::now_unix_ms();
                        let duration_ms = t_req.elapsed().as_millis() as u64;
                        let err_msg = crate::audit_log::truncate_audit_text(&msg, 240);
                        state
                            .audit_log
                            .record_tool_call(crate::audit_log::ToolCallRingEntry {
                                seq: 0,
                                ts_unix_ms,
                                transport: "tcp".to_string(),
                                tool: req_op.clone(),
                                world_id: session_world.clone(),
                                args_summary: req_summary.clone(),
                                duration_ms,
                                ok: false,
                                error_code: Some("INTERNAL_PANIC_RECOVERED".to_string()),
                                error_message: Some(err_msg.clone()),
                                world_revision: None,
                            });
                        state.audit_log.record(crate::audit_log::AuditRecord {
                            ts_unix_ms,
                            channel: "tcp",
                            actor: peer_label.clone(),
                            world_id: session_world.clone(),
                            op: req_op.clone(),
                            profile: Some("weak".to_string()),
                            status: "panic",
                            duration_ms,
                            args_summary: req_summary,
                            error: Some(err_msg),
                            ..Default::default()
                        });
                        json!({
                            "contract": "receipt.v2",
                            "id": req_id,
                            "op": req_op,
                            "ok": false,
                            "verdict": "fail",
                            "summary": "Internal server error (request recovered safely; see server logs for details).",
                            "top_defects": [{"code": "INTERNAL_PANIC_RECOVERED", "fix_hint": "Check arguments and retry."}],
                            "next": []
                        })
                    }
                }
            }
            Err(e) => json!({
                "contract": "receipt.v2",
                "ok": false,
                "verdict": "fail",
                "summary": format!("Invalid JSON frame: {}", e),
                "top_defects": [{"code": "JSON_PARSE_ERROR", "fix_hint": "Send one valid JSON object per newline (NDJSON)."}],
                "next": [{"op": "catalog", "why": "Inspect valid ops and minimal argument skeletons"}]
            }),
        };
        if !write_tcp_frame(&mut writer, &resp).await {
            break;
        }
    }
}

fn fnv1a_64(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}", h)
}

fn build_catalog(family: Option<&str>) -> Value {
    let families = vec![
        (
            "session",
            "TCP connection status, spatial part ledger, marks & pipelines",
            vec![
                ("ping", "{}"),
                ("status", "{}"),
                ("catalog", "{\"family\":\"structure\"}"),
                ("parts", "{}"),
                ("measure_parts", "{}"),
                ("audit_see", "{\"mode\":\"vanilla\",\"preset\":\"hero_3q\"}"),
                (
                    "pipe",
                    "{\"steps\":[{\"op\":\"build_structure\",\"part_id\":\"hall\",\"args\":{...}},{\"op\":\"build_structure\",\"part_id\":\"roof\",\"args\":{\"y\":\"@hall.roof_y\",...}}]}",
                ),
                ("txn_mark", "{\"label\":\"before_roof\"}"),
                ("txn_revert", "{\"label\":\"before_roof\"}"),
            ],
        ),
        (
            "world",
            "Create, switch, save, load, undo/redo or inspect worlds",
            vec![
                (
                    "new_world",
                    "{\"name\":\"my_build\",\"mc_version\":\"1.21.11\"}",
                ),
                ("world_info", "{}"),
                ("list_worlds", "{}"),
                ("save_world", "{}"),
                ("load_world", "{\"world_id\":\"...\"}"),
                ("undo", "{\"steps\":1}"),
                ("redo", "{\"steps\":1}"),
            ],
        ),
        (
            "blocks",
            "Discover real vanilla/mod block IDs & visual affordances (NEVER guess block IDs)",
            vec![
                (
                    "list_mod_blocks",
                    "{\"query\":\"roof tile dark\",\"limit\":24}",
                ),
                ("list_mods", "{}"),
                ("set_mc_version", "{\"mc_version\":\"1.21.11\"}"),
            ],
        ),
        (
            "terrain",
            "Sculpt natural hills/plazas, erode, query surface height, survey terrain",
            vec![
                (
                    "sculpt_terrain",
                    "{\"cx\":0,\"cz\":0,\"rx\":48,\"rz\":48,\"profile\":\"hill\",\"base_y\":64,\"center_plaza_r\":24,\"center_plaza_y\":64}",
                ),
                ("erode_terrain", "{\"iterations\":3}"),
                (
                    "terrain_brush",
                    "{\"mode\":\"smooth\",\"x\":0,\"y\":64,\"z\":0,\"radius\":6}",
                ),
                ("query_surface", "{\"x\":0,\"z\":0}"),
                ("survey_map", "{\"cx\":0,\"cz\":0,\"radius\":64}"),
                (
                    "set_biome",
                    "{\"x0\":-32,\"z0\":-32,\"x1\":32,\"z1\":32,\"biome\":\"minecraft:plains\"}",
                ),
            ],
        ),
        (
            "structure",
            "Primary 3D architectural compiler (Weak Mode enables high relief & material-neutral derivation)",
            vec![
                (
                    "build_structure",
                    "{\"kind\":\"hall_box|cyl_tower|courtyard_wall|plinth|colonnade|arch_bridge|staircase|chimney|cga_facade|macro_massing|urban_parcel_fabric|site_grounding\",\"cx\":0,\"y\":64,\"cz\":0,...}",
                ),
                (
                    "build_rotated",
                    "{\"cx\":0,\"y\":64,\"cz\":0,\"w\":12,\"h\":8,\"d\":10,\"yaw\":30,...}",
                ),
                ("build_blueprint", "{\"ops\":[...]}"),
                (
                    "fill_box",
                    "{\"x0\":0,\"y0\":64,\"z0\":0,\"x1\":4,\"y1\":64,\"z1\":4,\"block\":\"...\"}",
                ),
                (
                    "set_blocks",
                    "{\"blocks\":[{\"x\":0,\"y\":64,\"z\":0,\"block\":\"...\"}]}",
                ),
            ],
        ),
        (
            "roof",
            "Curved roofs, multi-wing valleys, vaults/tracery, spires, gables, hips, domes, trusses",
            vec![(
                "build_structure",
                "{\"kind\":\"parametric_roof|multi_wing_roof|east_asian_roof|parametric_vault|roof_spire|roof_dome|roof_gable|roof_hip|roof_truss\",\"cx\":0,\"y\":\"@hall.roof_y\",\"cz\":0,...}",
            )],
        ),
        (
            "interior",
            "Walkable multi-story interiors, staircases & lived-in furnishing",
            vec![
                (
                    "build_structure",
                    "{\"kind\":\"interior_structure\",\"bounds\":[x0,y0,z0,x1,y1,z1],\"furnish\":true,\"room_type\":\"auto\"}",
                ),
                (
                    "set_block_entity",
                    "{\"x\":0,\"y\":65,\"z\":0,\"kind\":\"sign|banner|chest\",\"lines\":[...]}",
                ),
            ],
        ),
        (
            "landscape",
            "Custom botanical trees, rocks, waterfalls, sinuous streams, winding paths, bridges & edge-softening",
            vec![
                (
                    "sculpt_stream",
                    "{\"points\":[[-18,12],[-4,16],[10,8],[22,14]],\"width\":3.5,\"depth\":2,\"flora_blocks\":[\"sugar_cane\",\"lily_pad\",\"fern\"]}",
                ),
                (
                    "soften_edges",
                    "{\"foliage\":[\"oak_leaves[persistent=true]\",\"moss_carpet\",\"fern\"],\"accents\":[\"lantern\"],\"density\":0.45}",
                ),
                (
                    "build_structure",
                    "{\"kind\":\"tree|garden_rock|waterfall|garden_path|garden_bridge\",\"x\":0,\"y\":64,\"z\":0,...}",
                ),
                (
                    "scatter_forest",
                    "{\"cx\":0,\"cz\":0,\"radius\":40,\"count\":12}",
                ),
                (
                    "sculpt_curve",
                    "{\"points\":[[0,64,0],[12,68,12]],\"radius\":2,\"block\":\"...\"}",
                ),
            ],
        ),
        (
            "weathering",
            "CIELAB palette harmony solver & natural weathering/AO gradients (ZERO hardcoded palettes)",
            vec![
                (
                    "palette_harmony",
                    "{\"anchor\":\"#9C6B4E\",\"harmony\":\"analogous|complementary_muted|split_complementary|earth_tonal\",\"contrast\":\"balanced\",\"roof_tone\":\"darker\"}",
                ),
                (
                    "replace_blocks",
                    "{\"bounds\":[x0,y0,z0,x1,y1,z1],\"from\":\"...\",\"to_palette\":[\"...\",\"...\",\"...\"],\"gradient_mode\":\"baked_ao|macro_tripartite|vertical\",\"only_exposed\":true,\"exclude_gravity\":true}",
                ),
            ],
        ),
        (
            "sculpt",
            "Programmable Rhai voxel expressions & sky islands",
            vec![
                (
                    "eval_sculpt",
                    "{\"bounds\":[-16,64,-16,16,96,16],\"script\":\"...\"}",
                ),
                (
                    "sky_island",
                    "{\"cx\":0,\"y\":90,\"cz\":0,\"rx\":24,\"rz\":24}",
                ),
            ],
        ),
        (
            "detail",
            "Multi-civilization micro-details, invariant study & copy/paste templates",
            vec![(
                "template",
                "{\"action\":\"search_details|place_detail|study_cluster|copy|paste|list\",\"query\":\"...\"}",
            )],
        ),
        (
            "audit",
            "Deterministic craft verification, auto-sealing & safe auto-repair",
            vec![
                ("auto_repair", "{\"dry_run\":false,\"max_float_size\":4}"),
                (
                    "resolve_world",
                    "{\"auto_seal_roof\":true,\"auto_seal_seams\":true}",
                ),
                (
                    "inspect_region",
                    "{\"mode\":\"audit_craft|audit_floating|audit_enclosure|audit_interior|palette_stats|text_audit|blocks\"}",
                ),
                ("measure_parts", "{}"),
            ],
        ),
        (
            "camera",
            "Low-token preview renders (vanilla/cinematic/parts_color) & full camera studio",
            vec![
                (
                    "see",
                    "{\"mode\":\"vanilla|cinematic|parts_color\",\"preset\":\"hero_3q|eye_level|hero_low|turnaround|top_down\",\"width\":560,\"height\":315}",
                ),
                (
                    "capture_camera",
                    "{\"preset\":\"turnaround|hero_3q\",\"quality\":\"vanilla|cinematic\",\"width\":960,\"height\":540}",
                ),
                ("focus_viewport", "{\"x\":0,\"y\":70,\"z\":0}"),
            ],
        ),
        (
            "export",
            "Gated world / Litematica / Schem / GLB / Blueprint / BOM exports (requires audit_craft PASS)",
            vec![
                (
                    "export_world",
                    "{\"name\":\"my_build\",\"format\":\"world|glb|html|blueprint_html|datapack|bom_md\"}",
                ),
                ("export_litematic", "{\"name\":\"my_build\"}"),
                ("export_schem", "{\"name\":\"my_build\"}"),
            ],
        ),
    ];

    if let Some(fam) = family
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
    {
        for (name, desc, ops) in &families {
            if *name == fam || name.contains(&fam) {
                let items: Vec<Value> = ops
                    .iter()
                    .map(|(o, sk)| json!({"op": o, "skeleton": sk}))
                    .collect();
                return json!({
                    "family": name,
                    "description": desc,
                    "ops": items,
                    "tip": "Any of the 49 Ouranix tools also works directly by canonical name with or without `ouranix_` prefix."
                });
            }
        }
    }

    let summary: Vec<Value> = families
        .iter()
        .map(|(name, desc, ops)| {
            let op_names: Vec<&str> = ops.iter().map(|(o, _)| *o).collect();
            json!({ "family": name, "when": desc, "ops": op_names })
        })
        .collect();
    json!({
        "families": summary,
        "total_engine_tools": 49,
        "tcp_super_ops": ["ping", "status", "catalog", "palette_harmony", "sculpt_stream", "soften_edges", "parts", "measure_parts", "pipe", "see", "audit", "audit_see", "auto_repair", "txn_mark", "txn_revert"],
        "tip": "Call `{\"op\":\"catalog\",\"args\":{\"family\":\"structure\"}}` for exact skeletons."
    })
}

fn suggest_tcp_op(raw_op: &str) -> Option<String> {
    let q = raw_op.trim().to_ascii_lowercase();
    let q_clean = q.strip_prefix("ouranix_").unwrap_or(&q);
    let mut candidates: Vec<String> = vec![
        "ping",
        "status",
        "catalog",
        "palette_harmony",
        "sculpt_stream",
        "soften_edges",
        "parts",
        "measure_parts",
        "pipe",
        "see",
        "audit",
        "audit_see",
        "auto_repair",
        "txn_mark",
        "txn_revert",
    ]
    .into_iter()
    .map(|s| s.to_string())
    .collect();
    if let Some(arr) = tools_manifest().as_array() {
        for t in arr {
            if let Some(name) = t.get("name").and_then(|v| v.as_str()) {
                candidates.push(name.strip_prefix("ouranix_").unwrap_or(name).to_string());
            }
        }
    }
    let mut best: Option<(usize, String)> = None;
    for cand in candidates {
        let d = simple_edit_distance(q_clean, &cand);
        if best.as_ref().is_none_or(|(bd, _)| d < *bd) {
            best = Some((d, cand));
        }
    }
    best.filter(|(d, c)| *d <= (c.len() / 2).max(3))
        .map(|(_, c)| c)
}

fn simple_edit_distance(a: &str, b: &str) -> usize {
    let ab: Vec<char> = a.chars().collect();
    let bb: Vec<char> = b.chars().collect();
    let (m, n) = (ab.len(), bb.len());
    let mut prev: Vec<usize> = (0..=n).collect();
    let mut curr = vec![0usize; n + 1];
    for i in 1..=m {
        curr[0] = i;
        for j in 1..=n {
            let cost = if ab[i - 1] == bb[j - 1] { 0 } else { 1 };
            curr[j] = (prev[j] + 1).min(curr[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[n]
}

fn canonicalize_tool_name(raw_op: &str) -> Option<String> {
    let trimmed = raw_op.trim();
    if trimmed.is_empty() {
        return None;
    }
    let with_prefix = if trimmed.starts_with("ouranix_") {
        trimmed.to_string()
    } else {
        format!("ouranix_{}", trimmed)
    };
    if let Some(arr) = tools_manifest().as_array()
        && arr
            .iter()
            .any(|t| t.get("name").and_then(|v| v.as_str()) == Some(with_prefix.as_str()))
    {
        return Some(with_prefix);
    }
    None
}

fn is_write_tool(tool: &str) -> bool {
    matches!(
        tool,
        "ouranix_sculpt_terrain"
            | "ouranix_erode_terrain"
            | "ouranix_terrain_brush"
            | "ouranix_sculpt_curve"
            | "ouranix_build_rotated"
            | "ouranix_template"
            | "ouranix_eval_sculpt"
            | "ouranix_sky_island"
            | "ouranix_fill_box"
            | "ouranix_set_blocks"
            | "ouranix_build_structure"
            | "ouranix_build_blueprint"
            | "ouranix_scatter_forest"
            | "ouranix_replace_blocks"
            | "ouranix_build_mapart"
    )
}

pub(crate) struct TcpSeeReq<'a> {
    pub(crate) mode: &'a str,
    pub(crate) preset: &'a str,
    pub(crate) size: [u32; 2],
    pub(crate) force: bool,
}

/// Render a fast low-token preview PNG (vanilla | cinematic | parts_color) straight to `exports/`
/// from an ALREADY-CAPTURED `World` snapshot so `audit + see` never drift across worlds or revisions!
pub(crate) fn render_tcp_see_from_snapshot(
    state: &Arc<AppState>,
    wf_id: &str,
    world: &crate::world::World,
    parts: &[PartRecord],
    req: TcpSeeReq<'_>,
    last_preview_hash: &mut Option<String>,
) -> Result<Value, String> {
    let TcpSeeReq {
        mode,
        preset,
        size: [width, height],
        force,
    } = req;
    let w_clamped = width.clamp(240, 1280);
    let h_clamped = height.clamp(160, 720);
    let mode_lc = mode.trim().to_ascii_lowercase();
    let is_parts_color = mode_lc == "parts_color";

    let mut legend = Vec::new();
    let png_bytes = if is_parts_color {
        let mut cloned = world.clone_for_studio(false);
        const PALETTE_BLOCKS: [&str; 12] = [
            "red_concrete",
            "blue_concrete",
            "lime_concrete",
            "yellow_concrete",
            "orange_concrete",
            "cyan_concrete",
            "magenta_concrete",
            "purple_concrete",
            "pink_concrete",
            "light_blue_concrete",
            "white_concrete",
            "light_gray_concrete",
        ];
        for (idx, p) in parts.iter().enumerate() {
            let col_name = PALETTE_BLOCKS[idx % PALETTE_BLOCKS.len()];
            let cid = cloned.palette.get_or_insert(col_name);
            let [x0, y0, z0, x1, y1, z1] = p.bounds;
            // Repaint non-air voxels inside this part's bounds (capped at 400k voxels for instant render)
            let vol = ((x1 - x0 + 1).max(0) as i64)
                * ((y1 - y0 + 1).max(0) as i64)
                * ((z1 - z0 + 1).max(0) as i64);
            if vol <= 400_000 {
                for x in x0..=x1 {
                    for y in y0..=y1 {
                        for z in z0..=z1 {
                            if cloned.get_id(x, y, z) != 0 {
                                cloned.set_id(x, y, z, cid);
                            }
                        }
                    }
                }
            }
            legend.push(json!({
                "part_id": p.id,
                "color": col_name,
                "bounds": p.bounds,
            }));
        }
        let preset_lc = preset.trim().to_ascii_lowercase();
        let view_name = match preset_lc.as_str() {
            "isometric" | "iso" | "hero" | "hero_3q" | "" => "front_right",
            other => other,
        };
        let bounds = cloned
            .info()
            .bounds
            .map(|b| [b.min_x, b.min_y, b.min_z, b.max_x, b.max_y, b.max_z])
            .unwrap_or([-16, 60, -16, 16, 80, 16]);
        let aspect = w_clamped as f32 / h_clamped.max(1) as f32;
        let (cam, look_at, fov, max_d) =
            camera_for_named_view(bounds, view_name, "+z", false, 45.0, aspect);
        render_camera_png_ex(
            &cloned,
            &crate::raycast::CameraView::new(
                cam,
                look_at,
                fov,
                [w_clamped, h_clamped],
                max_d,
                "day",
                None,
            ),
            &crate::gpu::RenderSettings::standard(),
            None,
        )
    } else {
        let preset_lc = preset.trim().to_ascii_lowercase();
        let view_name = match preset_lc.as_str() {
            "isometric" | "iso" | "hero" | "hero_3q" | "" => "front_right",
            other => other,
        };
        let settings = if mode_lc == "cinematic" {
            crate::gpu::RenderSettings::cinematic()
        } else if mode_lc == "vanilla" {
            crate::gpu::RenderSettings::vanilla()
        } else {
            crate::gpu::RenderSettings::standard()
        };
        let bounds = world
            .info()
            .bounds
            .map(|b| [b.min_x, b.min_y, b.min_z, b.max_x, b.max_y, b.max_z])
            .unwrap_or([-16, 60, -16, 16, 80, 16]);
        let aspect = w_clamped as f32 / h_clamped.max(1) as f32;
        let (cam, look_at, fov, max_d) =
            camera_for_named_view(bounds, view_name, "+z", false, 45.0, aspect);
        let see_tod = if mode_lc == "cinematic" {
            "sunset"
        } else {
            "day"
        };
        render_camera_png_ex(
            world,
            &crate::raycast::CameraView::new(
                cam,
                look_at,
                fov,
                [w_clamped, h_clamped],
                max_d,
                see_tod,
                None,
            ),
            &settings,
            None,
        )
    };

    let hash = fnv1a_64(&png_bytes);
    let deduped = !force && last_preview_hash.as_deref() == Some(hash.as_str());
    *last_preview_hash = Some(hash.clone());

    let _ = std::fs::create_dir_all(&state.exports_dir);
    let fname = format!("tcp_see_{}_{}_{}.png", wf_id, mode_lc, &hash[..8]);
    let fpath = state.exports_dir.join(&fname);
    if !deduped || !fpath.exists() {
        std::fs::write(&fpath, &png_bytes)
            .map_err(|e| format!("Failed writing preview PNG: {}", e))?;
    }

    let parts_count = world.parts.len().max(parts.len());
    let mut out = json!({
        "world_id": wf_id,
        "world_rev": world.revision,
        "world_uid": world.uid,
        "parts_count": parts_count,
        "snapshot_consistent": true,
        "path": fpath.to_string_lossy(),
        "mode": if is_parts_color { "parts_color" } else if mode_lc == "cinematic" { "cinematic" } else { "vanilla" },
        "preset": preset,
        "resolution": [w_clamped, h_clamped],
        "bytes": png_bytes.len(),
        "hash": &hash[..12],
        "deduped": deduped,
    });
    if is_parts_color {
        out["legend"] = json!(legend);
    }
    Ok(out)
}

/// Render a fast low-token preview PNG (vanilla | cinematic | parts_color) straight to `exports/` with hash dedup!
fn render_tcp_see(
    state: &Arc<AppState>,
    wf_id: &str,
    req: TcpSeeReq<'_>,
    last_preview_hash: &mut Option<String>,
) -> Result<Value, String> {
    let wf = state.workflows.get_or_create(Some(wf_id), None);
    let (snap, parts) = {
        let w = wf.world.read();
        let parts = state.tcp_part_ledger.sync_from_world(&wf.id, &w);
        (w.clone_for_studio(false), parts)
    };
    render_tcp_see_from_snapshot(state, &wf.id, &snap, &parts, req, last_preview_hash)
}

/// Pairwise 3D spatial relationship scan across all registered parts (`contact` | `clash` | `gap` + `isolated_parts`).
fn run_measure_parts(parts: &[PartRecord], world_min_y: i32) -> Value {
    let mut pairs = Vec::new();
    let mut clash_count = 0usize;
    let mut contact_count = 0usize;
    let mut connected: HashMap<String, usize> = parts.iter().map(|p| (p.id.clone(), 0)).collect();

    for i in 0..parts.len() {
        for j in (i + 1)..parts.len() {
            let a = &parts[i];
            let b = &parts[j];
            let [ax0, ay0, az0, ax1, ay1, az1] = a.bounds;
            let [bx0, by0, bz0, bx1, by1, bz1] = b.bounds;

            let ov_x = (ax1.min(bx1) - ax0.max(bx0) + 1).max(0);
            let ov_y = (ay1.min(by1) - ay0.max(by0) + 1).max(0);
            let ov_z = (az1.min(bz1) - az0.max(bz0) + 1).max(0);

            let gap_x = (ax0.max(bx0) - ax1.min(bx1) - 1).max(0);
            let gap_y = (ay0.max(by0) - ay1.min(by1) - 1).max(0);
            let gap_z = (az0.max(bz0) - az1.min(bz1) - 1).max(0);
            let max_gap = gap_x.max(gap_y).max(gap_z);

            let class = if ov_x > 0 && ov_y > 0 && ov_z > 0 {
                // Terrain grounding and shallow 1-2 block architectural seating/eave overlaps are valid contacts;
                // only deep >= 3x3x3 interpenetration between two non-terrain volumes is flagged as a clash.
                let terrain_pair = a.op.contains("terrain") || b.op.contains("terrain");
                let shallow_seat = ov_x <= 2 || ov_y <= 2 || ov_z <= 2;
                if terrain_pair || shallow_seat {
                    contact_count += 1;
                    *connected.entry(a.id.clone()).or_default() += 1;
                    *connected.entry(b.id.clone()).or_default() += 1;
                    "contact"
                } else {
                    clash_count += 1;
                    *connected.entry(a.id.clone()).or_default() += 1;
                    *connected.entry(b.id.clone()).or_default() += 1;
                    "clash"
                }
            } else if max_gap <= 1 {
                contact_count += 1;
                *connected.entry(a.id.clone()).or_default() += 1;
                *connected.entry(b.id.clone()).or_default() += 1;
                "contact"
            } else {
                "gap"
            };

            if class != "gap" || max_gap <= 8 {
                pairs.push(json!({
                    "a": a.id,
                    "b": b.id,
                    "class": class,
                    "overlap": [ov_x, ov_y, ov_z],
                    "gap": [gap_x, gap_y, gap_z],
                    "max_gap": max_gap,
                }));
            }
        }
    }

    let isolated: Vec<Value> = parts
        .iter()
        .filter(|p| {
            p.op != "sculpt_terrain"
                && connected.get(&p.id).copied().unwrap_or(0) == 0
                && p.bounds[1] > world_min_y + 2
        })
        .map(|p| json!({ "part_id": p.id, "bounds": p.bounds, "base_y": p.bounds[1] }))
        .collect();

    let verdict = if parts.is_empty() {
        "degraded"
    } else if !isolated.is_empty() {
        "fail"
    } else {
        "pass"
    };

    json!({
        "verdict": verdict,
        "parts_count": parts.len(),
        "counts": {
            "contact": contact_count,
            "clash": clash_count,
            "isolated": isolated.len(),
        },
        "isolated_parts": isolated,
        "pairs": pairs.into_iter().take(24).collect::<Vec<_>>(),
    })
}

fn is_prose_skip_key(k: &str) -> bool {
    matches!(
        k,
        "thesis"
            | "note"
            | "prompt"
            | "description"
            | "code"
            | "script"
            | "text"
            | "label"
            | "title"
            | "custom_name"
            | "front_lines"
            | "back_lines"
            | "watermark_text"
    )
}

fn resolve_at_expr(
    raw: &str,
    path: &str,
    wf_id: &str,
    ledger_anchors: &HashMap<String, Value>,
    extra_ctx: Option<&HashMap<String, Value>>,
) -> Result<Value, String> {
    let expr = raw.trim().strip_prefix('@').unwrap_or("");
    let mut segs = expr.split('.');
    let root = segs.next().unwrap_or("");
    let base_opt = extra_ctx
        .and_then(|m| m.get(root))
        .or_else(|| ledger_anchors.get(root));
    let Some(mut cur) = base_opt else {
        let mut known: Vec<&str> = ledger_anchors.keys().map(|s| s.as_str()).collect();
        if let Some(ex) = extra_ctx {
            for k in ex.keys() {
                if !known.contains(&k.as_str()) {
                    known.push(k.as_str());
                }
            }
        }
        known.sort_unstable();
        return Err(format!(
            "Unresolved anchor reference '{}' in '{}' (world '{}', known parts: [{}]). Record the referenced part with `part_id` first or pass an explicit numeric value.",
            raw,
            path,
            wf_id,
            known.join(", ")
        ));
    };
    for seg in segs {
        if let Ok(idx) = seg.parse::<usize>()
            && let Some(arr) = cur.as_array().and_then(|a| a.get(idx))
        {
            cur = arr;
            continue;
        }
        if let Some(next) = cur.get(seg) {
            cur = next;
        } else {
            return Err(format!(
                "Unresolved anchor field '{}' in '{}' (part '{}' has no field '{}'; valid anchor fields: base_y, top_y, roof_y, west_x, east_x, north_z, south_z, center, bounds, size).",
                raw, path, root, seg
            ));
        }
    }
    Ok(cur.clone())
}

fn resolve_refs_recursive(
    val: &Value,
    path: &str,
    wf_id: &str,
    ledger_anchors: &HashMap<String, Value>,
    extra_ctx: Option<&HashMap<String, Value>>,
) -> Result<Value, String> {
    match val {
        Value::String(s) => {
            let t = s.trim();
            if t.starts_with('@') && t.len() >= 2 && !t.contains(' ') {
                return resolve_at_expr(t, path, wf_id, ledger_anchors, extra_ctx);
            }
            Ok(val.clone())
        }
        Value::Array(arr) => {
            let mut out = Vec::with_capacity(arr.len());
            for (i, item) in arr.iter().enumerate() {
                out.push(resolve_refs_recursive(
                    item,
                    &format!("{}[{}]", path, i),
                    wf_id,
                    ledger_anchors,
                    extra_ctx,
                )?);
            }
            Ok(Value::Array(out))
        }
        Value::Object(map) => {
            let mut out = serde_json::Map::with_capacity(map.len());
            for (k, v) in map {
                if is_prose_skip_key(k) {
                    out.insert(k.clone(), v.clone());
                } else {
                    let child = if path.is_empty() {
                        k.clone()
                    } else {
                        format!("{}.{}", path, k)
                    };
                    out.insert(
                        k.clone(),
                        resolve_refs_recursive(v, &child, wf_id, ledger_anchors, extra_ctx)?,
                    );
                }
            }
            Ok(Value::Object(out))
        }
        _ => Ok(val.clone()),
    }
}

#[derive(Default)]
struct ReceiptExtras {
    part: Option<Value>,
    diff_summary: Option<Value>,
    top_defects: Vec<Value>,
    next: Vec<Value>,
    coach: Option<Value>,
    preview: Option<Value>,
    data: Option<Value>,
}

/// Extract compact `receipt.v2` envelope from any MCP tool response (`Result<Value, String>`).
fn pack_receipt_v2(
    id: Value,
    op: &str,
    ok: bool,
    verdict: &str,
    summary: String,
    extras: ReceiptExtras,
) -> Value {
    let ReceiptExtras {
        part,
        diff_summary,
        top_defects,
        next,
        coach,
        preview,
        data,
    } = extras;
    let mut env = json!({
        "id": id,
        "contract": "receipt.v2",
        "op": op,
        "ok": ok,
        "verdict": verdict,
        "summary": summary,
        "top_defects": top_defects.into_iter().take(5).collect::<Vec<_>>(),
        "next": next.into_iter().take(2).collect::<Vec<_>>(),
    });
    if let Some(p) = part {
        env["part"] = p;
    }
    if let Some(ds) = diff_summary {
        env["diff_summary"] = ds;
    }
    if let Some(c) = coach {
        env["coach"] = c;
    }
    if let Some(pv) = preview {
        env["preview"] = pv;
    }
    if let Some(d) = data {
        if let Some(ig) = d.get("ignored_args")
            && ig.as_array().map(|a| !a.is_empty()).unwrap_or(false)
        {
            env["ignored_args"] = ig.clone();
        }
        if let Some(al) = d.get("aliased_args")
            && al.as_object().map(|m| !m.is_empty()).unwrap_or(false)
        {
            env["aliased_args"] = al.clone();
        }
        if let Some(w) = d.get("warnings")
            && w.as_array().map(|a| !a.is_empty()).unwrap_or(false)
        {
            env["warnings"] = w.clone();
        }
        let s = serde_json::to_string(&d).unwrap_or_default();
        if s.len() <= 6000 {
            env["data"] = d;
        } else {
            // Preserve structured verdict/metrics/defects instead of dropping `data` altogether
            // (fixes `assert_craft_pass()` reading `data.verdict` on large audit_craft responses!).
            let mut compact = d.clone();
            if let Some(obj) = compact.as_object_mut() {
                // First strip oversized ASCII/array fields while keeping all structured telemetry
                for big_key in [
                    "ascii_skyline",
                    "skyline_ascii",
                    "ascii_front_elevation_xy",
                    "ascii_side_elevation_zy",
                    "ascii_plan_base_xz",
                    "ascii_plan_mid_xz",
                    "ascii_plan_upper_xz",
                    "vanilla_palette_by_cell",
                    "vanilla_palette_by_band",
                    "salient_regions",
                    "blocks",
                    "voxels",
                    "slice_rows",
                    "raw_output",
                ] {
                    if obj.remove(big_key).is_some() {
                        obj.insert("_truncated_ascii".into(), json!(true));
                    }
                }
                if let Some(arr) = obj.get_mut("clusters").and_then(|v| v.as_array_mut())
                    && arr.len() > 12
                {
                    arr.truncate(12);
                }
                if let Some(arr) = obj.get_mut("defects").and_then(|v| v.as_array_mut())
                    && arr.len() > 16
                {
                    arr.truncate(16);
                }
            }
            let cs = serde_json::to_string(&compact).unwrap_or_default();
            if cs.len() <= 8192 {
                env["data"] = compact;
                env["data_truncated_chars"] = json!(s.len());
            } else {
                // Ultimate bounded summary object: ALWAYS preserves verdict/score/grade/blocking_defects/export_allowed/path/ok/refspec!
                let mut essential = serde_json::Map::new();
                if let Some(src) = d.as_object() {
                    for keep in [
                        "ok",
                        "world_id",
                        "active_world_id",
                        "world_rev",
                        "world_uid",
                        "parts_count",
                        "arch_parts_count",
                        "snapshot",
                        "snapshot_consistent",
                        "verdict",
                        "export_allowed",
                        "audit_scope",
                        "defect_budget",
                        "structural_score",
                        "positive_axes",
                        "material_audit",
                        "geometry_audit",
                        "intent_report",
                        "refspec_report",
                        "refspec",
                        "refspec_path",
                        "refspec_sha256",
                        "image_sha256",
                        "refspec_diff_recorded",
                        "preset",
                        "images_mode",
                        "images",
                        "saved_path",
                        "saved_paths",
                        "architectural_structure",
                        "single_view_geometry",
                        "lighting_profile",
                        "depth_layers",
                        "albedo_debiased_palette",
                        "hull_computed",
                        "hull_status",
                        "degraded_to",
                        "refusal_reason",
                        "required_views",
                        "structure_only",
                        "derived_dims_whd",
                        "diff_metrics",
                        "winner",
                        "delta_structural_score",
                        "axes_delta",
                        "liveliness_score",
                        "liveliness_grade",
                        "message",
                        "summary",
                        "mode",
                        "bounds",
                        "path",
                        "filename",
                        "format",
                        "action_hints",
                        "metrics",
                        "ignored_args",
                        "aliased_args",
                        "warnings",
                    ] {
                        if let Some(v) = src.get(keep) {
                            essential.insert(keep.to_string(), v.clone());
                        }
                    }
                    let trim_defect = |item: &Value| -> Value {
                        let mut m = serde_json::Map::new();
                        for fk in [
                            "code",
                            "severity",
                            "blocking",
                            "message",
                            "auto_fixable",
                            "fix_tool",
                        ] {
                            if let Some(v) = item.get(fk) {
                                m.insert(fk.to_string(), v.clone());
                            }
                        }
                        if m.is_empty() {
                            item.clone()
                        } else {
                            Value::Object(m)
                        }
                    };
                    if let Some(bdefs) = src.get("blocking_defects").and_then(|v| v.as_array()) {
                        essential.insert(
                            "blocking_defects".to_string(),
                            Value::Array(bdefs.iter().take(8).map(trim_defect).collect()),
                        );
                    }
                    if let Some(defs) = src.get("defects").and_then(|v| v.as_array()) {
                        essential.insert(
                            "defects".to_string(),
                            Value::Array(defs.iter().take(10).map(trim_defect).collect()),
                        );
                    }
                }
                essential.insert("truncated".to_string(), json!(true));
                essential.insert("original_chars".to_string(), json!(s.len()));
                env["data"] = Value::Object(essential);
                env["data_truncated_chars"] = json!(s.len());
            }
        }
    }
    env
}

/// Extract parsed JSON body from an MCP `tools/call` result (finding the `type=='text'` item
/// regardless of leading `type=='image'` blocks so megabytes of base64 NEVER leak into TCP `data`).
fn parse_mcp_tool_text(mcp_res: &Value) -> Value {
    if let Some(arr) = mcp_res.get("content").and_then(|c| c.as_array()) {
        let mut image_count = 0usize;
        let mut parsed_text: Option<Value> = None;
        for item in arr {
            match item.get("type").and_then(|t| t.as_str()) {
                Some("image") => image_count += 1,
                _ => {
                    if parsed_text.is_none()
                        && let Some(txt) = item.get("text").and_then(|v| v.as_str())
                    {
                        parsed_text = Some(
                            serde_json::from_str::<Value>(txt)
                                .unwrap_or_else(|_| json!({ "text": txt })),
                        );
                    }
                }
            }
        }
        if let Some(mut val) = parsed_text {
            if image_count > 0
                && let Some(obj) = val.as_object_mut()
            {
                obj.entry("inline_images_omitted_on_tcp".to_string())
                    .or_insert_with(|| json!(image_count));
            }
            return val;
        }
        if image_count > 0 {
            return json!({
                "ok": true,
                "inline_images_omitted_on_tcp": image_count,
                "message": "MCP tool returned image blocks only; pass `images='paths'` to receive saved PNG paths."
            });
        }
    }
    mcp_res.clone()
}

/// Core single-request handler shared by TCP daemon, `ouranix tcp` CLI, and unit tests!
pub async fn handle_tcp_request(
    state: Arc<AppState>,
    req: Value,
    session_world: &mut Option<String>,
    last_preview_hash: &mut Option<String>,
) -> Value {
    let id = req.get("id").cloned().unwrap_or(json!(1));
    let op_raw = req
        .get("op")
        .or_else(|| req.get("tool"))
        .or_else(|| req.get("method"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    let op_lc = op_raw.to_ascii_lowercase();
    let op_clean = op_lc.strip_prefix("ouranix_").unwrap_or(&op_lc);

    if let Some(w) = req
        .get("world")
        .or_else(|| req.get("world_id"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        *session_world = Some(w.to_string());
    }

    // Build args: explicit `args` object OR flat top-level fields minus protocol meta keys
    let mut args = if let Some(obj) = req.get("args").and_then(|v| v.as_object()) {
        Value::Object(obj.clone())
    } else if let Some(obj) = req.as_object() {
        let mut m = serde_json::Map::new();
        for (k, v) in obj {
            if !matches!(
                k.as_str(),
                "id" | "op"
                    | "tool"
                    | "method"
                    | "world"
                    | "part_id"
                    | "see"
                    | "see_mode"
                    | "see_preset"
                    | "audit"
            ) {
                m.insert(k.clone(), v.clone());
            }
        }
        Value::Object(m)
    } else {
        json!({})
    };

    // Normalize world-switching ops BEFORE injecting `session_world` so stale `session_world`
    // NEVER clobbers `load_world(args={world_id|id|name})` or `new_world(args={name})`!
    if op_clean == "load_world" {
        let explicit_target = args
            .get("world_id")
            .or_else(|| args.get("id"))
            .or_else(|| args.get("name"))
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if let Some(target) = explicit_target {
            if let Some(obj) = args.as_object_mut() {
                obj.insert("world_id".to_string(), json!(target));
            }
        } else if let Some(w) = session_world.as_deref()
            && let Some(obj) = args.as_object_mut()
        {
            obj.entry("world_id".to_string())
                .or_insert_with(|| json!(w));
        }
    } else if op_clean == "new_world" {
        let has_name = args
            .get("name")
            .and_then(|v| v.as_str())
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
        if !has_name
            && let Some(w) = session_world.as_deref()
            && let Some(obj) = args.as_object_mut()
        {
            obj.entry("world_id".to_string())
                .or_insert_with(|| json!(w));
        }
    } else if let Some(w) = session_world.as_deref()
        && let Some(obj) = args.as_object_mut()
    {
        obj.entry("world_id".to_string())
            .or_insert_with(|| json!(w));
    }

    let req_world_opt: Option<String> = args
        .get("world_id")
        .and_then(|v| v.as_str())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .or_else(|| session_world.clone());

    let part_id_req = req
        .get("part_id")
        .or_else(|| args.get("part_id"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let want_see = req
        .get("see")
        .or_else(|| args.get("see"))
        .or_else(|| args.get("include_preview"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let want_audit_on_see = req
        .get("audit")
        .or_else(|| args.get("audit"))
        .or_else(|| args.get("include_audit"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let see_mode = req
        .get("see_mode")
        .or_else(|| args.get("see_mode"))
        .or_else(|| args.get("preview_mode"))
        .and_then(|v| v.as_str())
        .unwrap_or("vanilla")
        .to_string();
    let see_preset = req
        .get("see_preset")
        .or_else(|| args.get("see_preset"))
        .or_else(|| args.get("preview_preset"))
        .and_then(|v| v.as_str())
        .unwrap_or("hero_3q")
        .to_string();

    let is_audit_craft_inspect = op_clean == "inspect_region"
        && args
            .get("mode")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().eq_ignore_ascii_case("audit_craft"))
            .unwrap_or(false);

    // ── 1. TCP Super-Ops (session, catalog, parts, measure_parts, see, audit_see, auto_repair, pipe, txn) ──
    if matches!(
        op_clean,
        "audit" | "audit_craft" | "audit_see" | "audit_and_see" | "verify"
    ) || is_audit_craft_inspect
    {
        let wf = state
            .workflows
            .get_or_create(req_world_opt.as_deref(), None);
        let active_wid = state.workflows.active_id.read().clone();
        // Capture ONE immutable World snapshot so audit + optional preview ALWAYS observe
        // the exact same (world_id, world_uid, world_rev, parts) — zero cross-world drift!
        let (snap, parts, uid, rev, parts_count) = {
            let w = wf.world.read();
            let parts = state.tcp_part_ledger.sync_from_world(&wf.id, &w);
            let pcnt = w.parts.len().max(parts.len());
            (w.clone_for_studio(false), parts, w.uid, w.revision, pcnt)
        };
        let include_see = matches!(op_clean, "audit_see" | "audit_and_see" | "verify") || want_see;
        let width = args.get("width").and_then(|v| v.as_u64()).unwrap_or(560) as u32;
        let height = args.get("height").and_then(|v| v.as_u64()).unwrap_or(315) as u32;
        let force = args.get("force").and_then(|v| v.as_bool()).unwrap_or(false);
        let eff_mode = if matches!(op_clean, "audit_see" | "audit_and_see" | "verify") {
            args.get("mode")
                .and_then(|v| v.as_str())
                .unwrap_or(see_mode.as_str())
        } else {
            see_mode.as_str()
        };
        let eff_preset = args
            .get("preset")
            .and_then(|v| v.as_str())
            .unwrap_or(see_preset.as_str());

        match run_craft_audit(&snap, &args) {
            Err(e) => {
                return pack_receipt_v2(
                    id,
                    op_clean,
                    false,
                    "fail",
                    e.clone(),
                    ReceiptExtras {
                        top_defects: vec![json!({"code": "TOOL_ERROR", "fix_hint": e})],
                        ..Default::default()
                    },
                );
            }
            Ok(mut rep) => {
                rep["world_id"] = json!(wf.id);
                rep["active_world_id"] = json!(active_wid);
                rep["world_rev"] = json!(rev);
                rep["world_uid"] = json!(uid);
                rep["parts_count"] = json!(parts_count);
                rep["snapshot_consistent"] = json!(true);
                rep["snapshot"] = json!({
                    "world_id": wf.id,
                    "active_world_id": active_wid,
                    "world_uid": uid,
                    "world_rev": rev,
                    "parts_count": parts_count,
                    "consistent": true,
                });

                // Keep Weak Mode export-gate ledger synchronized with this atomic audit!
                let fake_mcp_res = json!({
                    "content": [{ "type": "text", "text": serde_json::to_string(&rep).unwrap_or_default() }]
                });
                state.weak_ledger.record_progress(
                    &snap,
                    &wf.id,
                    "ouranix_inspect_region",
                    &json!({ "mode": "audit_craft" }),
                    &fake_mcp_res,
                );

                let preview = if include_see {
                    render_tcp_see_from_snapshot(
                        &state,
                        &wf.id,
                        &snap,
                        &parts,
                        TcpSeeReq {
                            mode: eff_mode,
                            preset: eff_preset,
                            size: [width, height],
                            force,
                        },
                        last_preview_hash,
                    )
                    .ok()
                } else {
                    None
                };

                let v_raw = rep
                    .get("verdict")
                    .and_then(|v| v.as_str())
                    .unwrap_or("FAIL");
                let verdict = match v_raw.to_ascii_uppercase().as_str() {
                    "PASS" => "pass",
                    "FAIL" | "FIXABLE" | "BLOCKED" | "INCOMPLETE_CRAFT" => "fail",
                    _ => "degraded",
                };
                let defects = rep
                    .get("defects")
                    .and_then(|v| v.as_array())
                    .cloned()
                    .unwrap_or_default();
                let budget_txt = rep["defect_budget"]["summary_ascii"]
                    .as_str()
                    .unwrap_or("STRUCT: N/A");
                let summary = format!(
                    "{} world='{}' rev={} parts={} verdict={} ({})",
                    op_clean, wf.id, rev, parts_count, v_raw, budget_txt
                );
                return pack_receipt_v2(
                    id,
                    op_clean,
                    verdict == "pass",
                    verdict,
                    summary,
                    ReceiptExtras {
                        top_defects: defects,
                        preview,
                        data: Some(rep),
                        ..Default::default()
                    },
                );
            }
        }
    }

    match op_clean {
        "ping" => {
            return pack_receipt_v2(
                id,
                "ping",
                true,
                "pass",
                format!(
                    "Ouranix v{} TCP Weak-Mode engine online",
                    env!("CARGO_PKG_VERSION")
                ),
                ReceiptExtras {
                    data: Some(json!({
                        "version": env!("CARGO_PKG_VERSION"),
                        "http_port": state.port,
                        "ouranix_url": format!("http://127.0.0.1:{}/", state.port),
                    })),
                    ..Default::default()
                },
            );
        }
        "status" => {
            let wf = state
                .workflows
                .get_or_create(req_world_opt.as_deref(), None);
            let active_wid = state.workflows.active_id.read().clone();
            let (info, uid, rev, parts) = {
                let w = wf.world.read();
                let p = state.tcp_part_ledger.sync_from_world(&wf.id, &w);
                (w.info(), w.uid, w.revision, p)
            };
            let parts_count = info.parts_count.max(parts.len());
            return pack_receipt_v2(
                id,
                "status",
                true,
                "pass",
                format!(
                    "world='{}' blocks={} chunks={} parts={} rev={}",
                    wf.id, info.non_air_blocks, info.chunk_count, parts_count, rev
                ),
                ReceiptExtras {
                    data: Some(json!({
                        "world_id": wf.id,
                        "active_world_id": active_wid,
                        "world_rev": rev,
                        "world_uid": uid,
                        "mc_version": info.mc_version,
                        "non_air_blocks": info.non_air_blocks,
                        "chunk_count": info.chunk_count,
                        "bounds": info.bounds,
                        "parts_count": parts_count,
                        "ouranix_url": format!("http://127.0.0.1:{}/", state.port),
                    })),
                    ..Default::default()
                },
            );
        }
        "catalog" | "help" => {
            let fam = args.get("family").and_then(|v| v.as_str());
            let cat = build_catalog(fam);
            return pack_receipt_v2(
                id,
                "catalog",
                true,
                "pass",
                if let Some(f) = fam {
                    format!("Catalog family '{}' expanded", f)
                } else {
                    "Lazy catalog of all 51 Ouranix tools + 14 TCP super-ops".to_string()
                },
                ReceiptExtras {
                    data: Some(cat),
                    ..Default::default()
                },
            );
        }
        "parts" => {
            let wf = state
                .workflows
                .get_or_create(req_world_opt.as_deref(), None);
            let (uid, rev, parts) = {
                let w = wf.world.read();
                let p = state.tcp_part_ledger.sync_from_world(&wf.id, &w);
                (w.uid, w.revision, p)
            };
            let rows: Vec<Value> = parts.iter().map(|p| p.to_anchor_json()).collect();
            return pack_receipt_v2(
                id,
                "parts",
                true,
                "pass",
                format!(
                    "{} registered spatial part(s) in world '{}'",
                    rows.len(),
                    wf.id
                ),
                ReceiptExtras {
                    data: Some(json!({
                        "world_id": wf.id,
                        "world_rev": rev,
                        "world_uid": uid,
                        "parts_count": rows.len(),
                        "parts": rows
                    })),
                    ..Default::default()
                },
            );
        }
        "measure_parts" => {
            let wf = state
                .workflows
                .get_or_create(req_world_opt.as_deref(), None);
            let (min_y, parts) = {
                let w = wf.world.read();
                let my = w.info().bounds.map(|b| b.min_y).unwrap_or(64);
                let p = state.tcp_part_ledger.sync_from_world(&wf.id, &w);
                (my, p)
            };
            let report = run_measure_parts(&parts, min_y);
            let verdict = report
                .get("verdict")
                .and_then(|v| v.as_str())
                .unwrap_or("degraded")
                .to_string();
            let summary = format!(
                "Measured {} parts: contacts={} clashes={} isolated={}",
                parts.len(),
                report["counts"]["contact"],
                report["counts"]["clash"],
                report["counts"]["isolated"]
            );
            let mut defects = Vec::new();
            if let Some(iso) = report.get("isolated_parts").and_then(|v| v.as_array()) {
                for it in iso.iter().take(5) {
                    defects.push(json!({
                        "code": "ISOLATED_PART",
                        "part_id": it.get("part_id"),
                        "bounds": it.get("bounds"),
                        "fix_hint": "Connect this part to the ground or an adjacent part using exact anchor coords."
                    }));
                }
            }
            return pack_receipt_v2(
                id,
                "measure_parts",
                verdict == "pass",
                &verdict,
                summary,
                ReceiptExtras {
                    top_defects: defects,
                    data: Some(report),
                    ..Default::default()
                },
            );
        }
        "see" => {
            let wf = state
                .workflows
                .get_or_create(req_world_opt.as_deref(), None);
            let active_wid = state.workflows.active_id.read().clone();
            let mode = args
                .get("mode")
                .and_then(|v| v.as_str())
                .unwrap_or(see_mode.as_str());
            let preset = args
                .get("preset")
                .and_then(|v| v.as_str())
                .unwrap_or(see_preset.as_str());
            let width = args.get("width").and_then(|v| v.as_u64()).unwrap_or(560) as u32;
            let height = args.get("height").and_then(|v| v.as_u64()).unwrap_or(315) as u32;
            let force = args.get("force").and_then(|v| v.as_bool()).unwrap_or(false);
            let (snap, parts, uid, rev, parts_count) = {
                let w = wf.world.read();
                let p = state.tcp_part_ledger.sync_from_world(&wf.id, &w);
                let pcnt = w.parts.len().max(p.len());
                (w.clone_for_studio(false), p, w.uid, w.revision, pcnt)
            };
            return match render_tcp_see_from_snapshot(
                &state,
                &wf.id,
                &snap,
                &parts,
                TcpSeeReq {
                    mode,
                    preset,
                    size: [width, height],
                    force,
                },
                last_preview_hash,
            ) {
                Ok(pv) => {
                    if want_audit_on_see {
                        let mut audit_rep =
                            run_craft_audit(&snap, &args).unwrap_or_else(|e| json!({ "error": e }));
                        audit_rep["world_id"] = json!(wf.id);
                        audit_rep["active_world_id"] = json!(active_wid);
                        audit_rep["world_rev"] = json!(rev);
                        audit_rep["world_uid"] = json!(uid);
                        audit_rep["parts_count"] = json!(parts_count);
                        audit_rep["snapshot_consistent"] = json!(true);
                        let v_raw = audit_rep
                            .get("verdict")
                            .and_then(|v| v.as_str())
                            .unwrap_or("FAIL");
                        let verdict = match v_raw.to_ascii_uppercase().as_str() {
                            "PASS" => "pass",
                            "FAIL" | "FIXABLE" | "BLOCKED" | "INCOMPLETE_CRAFT" => "fail",
                            _ => "degraded",
                        };
                        let defects = audit_rep
                            .get("defects")
                            .and_then(|v| v.as_array())
                            .cloned()
                            .unwrap_or_default();
                        pack_receipt_v2(
                            id,
                            "see",
                            verdict == "pass",
                            verdict,
                            format!(
                                "Atomic see+audit world='{}' rev={} ({} {}x{}) verdict={} ({})",
                                wf.id,
                                rev,
                                pv["mode"].as_str().unwrap_or("vanilla"),
                                width,
                                height,
                                v_raw,
                                audit_rep["defect_budget"]["summary_ascii"]
                                    .as_str()
                                    .unwrap_or("STRUCT: N/A")
                            ),
                            ReceiptExtras {
                                top_defects: defects,
                                preview: Some(pv),
                                data: Some(audit_rep),
                                ..Default::default()
                            },
                        )
                    } else {
                        pack_receipt_v2(
                            id,
                            "see",
                            true,
                            "pass",
                            format!(
                                "Preview rendered world='{}' rev={} ({} {}x{}, deduped={}) -> {}",
                                wf.id,
                                rev,
                                pv["mode"].as_str().unwrap_or("vanilla"),
                                width,
                                height,
                                pv["deduped"],
                                pv["path"].as_str().unwrap_or("")
                            ),
                            ReceiptExtras {
                                preview: Some(pv),
                                data: Some(json!({
                                    "world_id": wf.id,
                                    "active_world_id": active_wid,
                                    "world_rev": rev,
                                    "world_uid": uid,
                                    "parts_count": parts_count,
                                    "snapshot_consistent": true,
                                })),
                                ..Default::default()
                            },
                        )
                    }
                }
                Err(e) => pack_receipt_v2(id, "see", false, "fail", e, ReceiptExtras::default()),
            };
        }
        "txn_mark" => {
            let wf = state
                .workflows
                .get_or_create(req_world_opt.as_deref(), None);
            let label = args
                .get("label")
                .and_then(|v| v.as_str())
                .unwrap_or("checkpoint")
                .to_string();
            let (uid, depth) = {
                let w = wf.world.read();
                (w.uid, w.undo_stack.len())
            };
            state
                .tcp_part_ledger
                .set_mark(&wf.id, uid, label.clone(), depth);
            return pack_receipt_v2(
                id,
                "txn_mark",
                true,
                "pass",
                format!("Saved checkpoint '{}' at undo depth {}", label, depth),
                ReceiptExtras {
                    data: Some(json!({ "label": label, "undo_depth": depth })),
                    ..Default::default()
                },
            );
        }
        "txn_revert" => {
            let wf = state
                .workflows
                .get_or_create(req_world_opt.as_deref(), None);
            let label = args
                .get("label")
                .and_then(|v| v.as_str())
                .unwrap_or("checkpoint");
            let uid = wf.world.read().uid;
            let target_depth = state.tcp_part_ledger.get_mark(&wf.id, uid, label);
            let Some(target) = target_depth else {
                return pack_receipt_v2(
                    id,
                    "txn_revert",
                    false,
                    "fail",
                    format!("Unknown checkpoint label '{}'", label),
                    ReceiptExtras {
                        top_defects: vec![
                            json!({"code": "UNKNOWN_MARK", "fix_hint": "Create a checkpoint first via txn_mark."}),
                        ],
                        ..Default::default()
                    },
                );
            };
            let mut reverted = 0usize;
            let mut all_dirty = std::collections::HashSet::new();
            {
                let mut w = wf.world.write();
                while w.undo_stack.len() > target {
                    if let Some((_lbl, dirty)) = w.undo() {
                        all_dirty.extend(dirty);
                        reverted += 1;
                    } else {
                        break;
                    }
                }
            }
            if !all_dirty.is_empty() {
                broadcast_workflow_dirty(&state, &wf, all_dirty, "tcp:txn_revert");
            }
            return pack_receipt_v2(
                id,
                "txn_revert",
                true,
                "pass",
                format!(
                    "Reverted {} transaction(s) back to checkpoint '{}'",
                    reverted, label
                ),
                ReceiptExtras {
                    data: Some(
                        json!({ "label": label, "reverted_steps": reverted, "undo_depth": target }),
                    ),
                    ..Default::default()
                },
            );
        }
        "auto_repair" => {
            let dry_run = args
                .get("dry_run")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let max_float = args
                .get("max_float_size")
                .and_then(|v| v.as_u64())
                .unwrap_or(4);
            let wf = state
                .workflows
                .get_or_create(req_world_opt.as_deref(), None);
            let before = {
                let w = wf.world.read();
                run_craft_audit(&w, &json!({})).unwrap_or_else(|_| json!({}))
            };
            let b_float = before["metrics"]["floating_clusters"].as_u64().unwrap_or(0);
            let b_pin = before["metrics"]["roof_pinholes"].as_u64().unwrap_or(0);
            let b_seam = before["metrics"]["wall_ceiling_seams"]
                .as_u64()
                .unwrap_or(0);

            if !dry_run {
                let _ = execute_tool_with_profile(
                    state.clone(),
                    "ouranix_resolve_world",
                    &json!({ "world_id": wf.id, "auto_seal_roof": true, "auto_seal_seams": true }),
                    Some(&wf.id),
                    McpProfile::Weak,
                )
                .await;
                if b_float > 0 {
                    let _ = execute_tool_with_profile(
                        state.clone(),
                        "ouranix_inspect_region",
                        &json!({ "world_id": wf.id, "mode": "audit_floating", "auto_remove_max_size": max_float }),
                        Some(&wf.id),
                        McpProfile::Weak,
                    )
                    .await;
                }
            }

            let (snap_after, parts_after, after_uid, after_rev) = {
                let w = wf.world.read();
                let p = state.tcp_part_ledger.sync_from_world(&wf.id, &w);
                (w.clone_for_studio(false), p, w.uid, w.revision)
            };
            let mut after = run_craft_audit(&snap_after, &json!({})).unwrap_or_else(|_| json!({}));
            after["world_id"] = json!(wf.id);
            after["world_rev"] = json!(after_rev);
            after["world_uid"] = json!(after_uid);
            after["parts_count"] = json!(snap_after.parts.len().max(parts_after.len()));
            after["snapshot_consistent"] = json!(true);
            let a_float = after["metrics"]["floating_clusters"].as_u64().unwrap_or(0);
            let a_pin = after["metrics"]["roof_pinholes"].as_u64().unwrap_or(0);
            let a_seam = after["metrics"]["wall_ceiling_seams"].as_u64().unwrap_or(0);
            let fixed = (b_float.saturating_sub(a_float))
                + (b_pin.saturating_sub(a_pin))
                + (b_seam.saturating_sub(a_seam));
            let after_pass = after["verdict"].as_str() == Some("PASS");
            let verdict = if after_pass {
                "pass"
            } else if dry_run {
                "degraded"
            } else {
                "fail"
            };
            let top_defects = after
                .get("defects")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            let pv = if want_see {
                render_tcp_see_from_snapshot(
                    &state,
                    &wf.id,
                    &snap_after,
                    &parts_after,
                    TcpSeeReq {
                        mode: &see_mode,
                        preset: &see_preset,
                        size: [560, 315],
                        force: false,
                    },
                    last_preview_hash,
                )
                .ok()
            } else {
                None
            };
            return pack_receipt_v2(
                id,
                "auto_repair",
                after_pass || fixed > 0 || dry_run,
                verdict,
                format!(
                    "auto_repair (dry_run={}): float {}->{}, pinholes {}->{}, seams {}->{} | craft={}/{}",
                    dry_run,
                    b_float,
                    a_float,
                    b_pin,
                    a_pin,
                    b_seam,
                    a_seam,
                    after["verdict"].as_str().unwrap_or("UNKNOWN"),
                    after["defect_budget"]["summary_ascii"]
                        .as_str()
                        .unwrap_or("STRUCT: N/A")
                ),
                ReceiptExtras {
                    top_defects,
                    preview: pv,
                    data: Some(json!({
                        "dry_run": dry_run,
                        "before": { "floating_clusters": b_float, "roof_pinholes": b_pin, "wall_ceiling_seams": b_seam },
                        "after": { "floating_clusters": a_float, "roof_pinholes": a_pin, "wall_ceiling_seams": a_seam },
                        "fixed_total": fixed,
                        "craft_verdict": after["verdict"],
                        "defect_budget": after["defect_budget"],
                    })),
                    ..Default::default()
                },
            );
        }
        "palette_harmony" => {
            let wf = state
                .workflows
                .get_or_create(req_world_opt.as_deref(), None);
            let res = {
                let w = wf.world.read();
                crate::color_gradient::solve_palette_harmony(&w, &args)
            };
            match res {
                Ok(pal) => {
                    return pack_receipt_v2(
                        id,
                        "palette_harmony",
                        true,
                        "pass",
                        format!(
                            "Solved CIELAB {} palette from '{}': foundation={}, wall={}, trim={}, roof={}, accent={}",
                            pal["harmony"].as_str().unwrap_or("analogous"),
                            pal["anchor"].as_str().unwrap_or("?"),
                            pal["foundation"].as_str().unwrap_or("?"),
                            pal["wall"].as_str().unwrap_or("?"),
                            pal["trim"].as_str().unwrap_or("?"),
                            pal["roof"].as_str().unwrap_or("?"),
                            pal["accent"].as_str().unwrap_or("?")
                        ),
                        ReceiptExtras {
                            data: Some(pal),
                            ..Default::default()
                        },
                    );
                }
                Err(e) => {
                    return pack_receipt_v2(
                        id,
                        "palette_harmony",
                        false,
                        "fail",
                        e,
                        ReceiptExtras {
                            top_defects: vec![
                                json!({"code": "PALETTE_SOLVE_FAILED", "fix_hint": "Pass a valid Hex color (e.g. '#8C5A3C') or real MC block name in `anchor`."}),
                            ],
                            ..Default::default()
                        },
                    );
                }
            }
        }
        "sculpt_stream" => {
            let wf = state
                .workflows
                .get_or_create(req_world_opt.as_deref(), None);
            let res = run_tcp_sculpt_stream(&state, &wf, &args, part_id_req.as_deref());
            match res {
                Ok((part_rec, report)) => {
                    let pv = if want_see {
                        render_tcp_see(
                            &state,
                            &wf.id,
                            TcpSeeReq {
                                mode: &see_mode,
                                preset: &see_preset,
                                size: [560, 315],
                                force: false,
                            },
                            last_preview_hash,
                        )
                        .ok()
                    } else {
                        None
                    };
                    return pack_receipt_v2(
                        id,
                        "sculpt_stream",
                        true,
                        "pass",
                        format!(
                            "Carved organic stream ({} water, {} bank, {} flora voxels) at water_y={}",
                            report["water_voxels"],
                            report["bank_voxels"],
                            report["flora_voxels"],
                            report["water_y"]
                        ),
                        ReceiptExtras {
                            part: part_rec.map(|p| p.to_anchor_json()),
                            preview: pv,
                            data: Some(report),
                            ..Default::default()
                        },
                    );
                }
                Err(e) => {
                    return pack_receipt_v2(
                        id,
                        "sculpt_stream",
                        false,
                        "fail",
                        e,
                        ReceiptExtras {
                            top_defects: vec![
                                json!({"code": "INVALID_STREAM_ARGS", "fix_hint": "Pass `points: [[x0,z0], [x1,z1], ...]` with >=2 control points."}),
                            ],
                            ..Default::default()
                        },
                    );
                }
            }
        }
        "soften_edges" => {
            let wf = state
                .workflows
                .get_or_create(req_world_opt.as_deref(), None);
            let res = run_tcp_soften_edges(&state, &wf, &args, part_id_req.as_deref());
            match res {
                Ok((part_rec, report)) => {
                    let pv = if want_see {
                        render_tcp_see(
                            &state,
                            &wf.id,
                            TcpSeeReq {
                                mode: &see_mode,
                                preset: &see_preset,
                                size: [560, 315],
                                force: false,
                            },
                            last_preview_hash,
                        )
                        .ok()
                    } else {
                        None
                    };
                    return pack_receipt_v2(
                        id,
                        "soften_edges",
                        true,
                        "pass",
                        format!(
                            "Softened {} exterior wall-ground junctions ({} foliage, {} accents, {} vines)",
                            report["junctions_softened"],
                            report["foliage_placed"],
                            report["accents_placed"],
                            report["vines_placed"]
                        ),
                        ReceiptExtras {
                            part: part_rec.map(|p| p.to_anchor_json()),
                            preview: pv,
                            data: Some(report),
                            ..Default::default()
                        },
                    );
                }
                Err(e) => {
                    return pack_receipt_v2(
                        id,
                        "soften_edges",
                        false,
                        "fail",
                        e,
                        ReceiptExtras {
                            top_defects: vec![
                                json!({"code": "SOFTEN_EDGES_FAILED", "fix_hint": "Build terrain & walls first before calling `soften_edges`."}),
                            ],
                            ..Default::default()
                        },
                    );
                }
            }
        }
        "pipe" => {
            let steps = args
                .get("steps")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            if steps.is_empty() {
                return pack_receipt_v2(
                    id,
                    "pipe",
                    false,
                    "fail",
                    "pipe requires a non-empty `steps` array.".to_string(),
                    ReceiptExtras {
                        top_defects: vec![
                            json!({"code": "EMPTY_PIPE", "fix_hint": "Pass steps: [{op, part_id?, args}]"}),
                        ],
                        ..Default::default()
                    },
                );
            }
            let pipe_atomic = req
                .get("atomic")
                .or_else(|| args.get("atomic"))
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let pre_pipe_session_world = session_world.clone();
            struct PipeRollbackPoint {
                wf: Arc<crate::projects::WorkflowEntry>,
                world_uid: u64,
                undo_depth: usize,
                redo_depth: usize,
                prev_max_undo_depth: usize,
                parts_before: std::collections::BTreeMap<String, crate::world::WorldPartRecord>,
                arch_bounds_before: Option<[i32; 6]>,
                ledger_parts_before: Vec<PartRecord>,
            }
            let mut pipe_rollback: HashMap<String, PipeRollbackPoint> = HashMap::new();
            let rollback_pipe = |snapshots: HashMap<String, PipeRollbackPoint>,
                                 session_slot: &mut Option<String>,
                                 prev_session: Option<String>|
             -> usize {
                let mut reverted_total = 0usize;
                for (_wid, snap) in snapshots {
                    let mut all_dirty = std::collections::HashSet::new();
                    let mut same_uid = false;
                    {
                        let mut w = snap.wf.world.write();
                        if w.uid == snap.world_uid {
                            same_uid = true;
                            while w.undo_stack.len() > snap.undo_depth {
                                if let Some((_lbl, dirty)) = w.undo() {
                                    all_dirty.extend(dirty);
                                    reverted_total += 1;
                                } else {
                                    break;
                                }
                            }
                            w.redo_stack.truncate(snap.redo_depth);
                            w.max_undo_depth = snap.prev_max_undo_depth;
                            w.parts = snap.parts_before;
                            w.arch_edit_bounds = snap.arch_bounds_before;
                        }
                    }
                    if same_uid {
                        state.tcp_part_ledger.restore_parts(
                            &snap.wf.id,
                            snap.world_uid,
                            snap.ledger_parts_before,
                        );
                        if !all_dirty.is_empty() {
                            broadcast_workflow_dirty(
                                &state,
                                &snap.wf,
                                all_dirty,
                                "tcp:pipe_rollback",
                            );
                        }
                    }
                }
                *session_slot = prev_session;
                reverted_total
            };

            let mut vars: HashMap<String, Value> = HashMap::new();
            let mut step_summaries = Vec::new();
            let mut last_part = None;
            let mut last_coach = None;
            for (idx, step) in steps.iter().enumerate() {
                let step_explicit_world = step
                    .get("world")
                    .or_else(|| step.get("world_id"))
                    .or_else(|| step.get("args").and_then(|a| a.get("world_id")))
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                let step_world_opt = step_explicit_world
                    .clone()
                    .or_else(|| req_world_opt.clone())
                    .or_else(|| session_world.clone());
                let (wf_id_now, uid_now) = {
                    let wf = state
                        .workflows
                        .get_or_create(step_world_opt.as_deref(), None);
                    if pipe_atomic && !pipe_rollback.contains_key(&wf.id) {
                        let mut w = wf.world.write();
                        let u = w.uid;
                        let undo_depth = w.undo_stack.len();
                        let redo_depth = w.redo_stack.len();
                        let prev_max_undo_depth = w.max_undo_depth;
                        // Temporarily ensure undo_stack cannot evict earlier steps of this pipe
                        // even when `steps.len() > max_undo_depth` (restored on commit or rollback).
                        let needed_cap = undo_depth.saturating_add(steps.len()).saturating_add(8);
                        if w.max_undo_depth < needed_cap {
                            w.max_undo_depth = needed_cap;
                        }
                        let ledger_parts = state.tcp_part_ledger.list_parts(&wf.id, u);
                        pipe_rollback.insert(
                            wf.id.clone(),
                            PipeRollbackPoint {
                                wf: wf.clone(),
                                world_uid: u,
                                undo_depth,
                                redo_depth,
                                prev_max_undo_depth,
                                parts_before: w.parts.clone(),
                                arch_bounds_before: w.arch_edit_bounds,
                                ledger_parts_before: ledger_parts,
                            },
                        );
                        (wf.id.clone(), u)
                    } else {
                        let u = wf.world.read().uid;
                        (wf.id.clone(), u)
                    }
                };
                let mut resolved_step = match state.tcp_part_ledger.resolve_world_part_refs(
                    &wf_id_now,
                    uid_now,
                    step,
                    Some(&vars),
                ) {
                    Ok(v) => v,
                    Err(e) => {
                        let reverted = if pipe_atomic {
                            rollback_pipe(pipe_rollback, session_world, pre_pipe_session_world)
                        } else {
                            0
                        };
                        return pack_receipt_v2(
                            id,
                            "pipe",
                            false,
                            "fail",
                            format!("pipe stopped at step {}: {}", idx, e),
                            ReceiptExtras {
                                part: last_part,
                                top_defects: vec![
                                    json!({"code": "UNRESOLVED_ANCHOR_REF", "step": idx, "fix_hint": e}),
                                ],
                                coach: last_coach,
                                data: Some(json!({
                                    "steps_completed": idx,
                                    "rolled_back": pipe_atomic,
                                    "reverted_steps": reverted,
                                    "steps": step_summaries
                                })),
                                ..Default::default()
                            },
                        );
                    }
                };
                if step_explicit_world.is_none()
                    && let Some(ref target_w) = req_world_opt
                    && let Some(step_obj) = resolved_step.as_object_mut()
                {
                    if let Some(a_obj) = step_obj.get_mut("args").and_then(|v| v.as_object_mut()) {
                        a_obj
                            .entry("world_id".to_string())
                            .or_insert_with(|| json!(target_w));
                    } else if !step_obj.contains_key("args") {
                        step_obj
                            .entry("world_id".to_string())
                            .or_insert_with(|| json!(target_w));
                    }
                }
                let step_op = resolved_step
                    .get("op")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if step_op.eq_ignore_ascii_case("pipe") {
                    let reverted = if pipe_atomic {
                        rollback_pipe(pipe_rollback, session_world, pre_pipe_session_world)
                    } else {
                        0
                    };
                    return pack_receipt_v2(
                        id,
                        "pipe",
                        false,
                        "fail",
                        format!("Nested pipe at step {} is not allowed.", idx),
                        ReceiptExtras {
                            data: Some(json!({
                                "steps_completed": idx,
                                "rolled_back": pipe_atomic,
                                "reverted_steps": reverted,
                                "steps": step_summaries
                            })),
                            ..Default::default()
                        },
                    );
                }
                let res = Box::pin(handle_tcp_request(
                    state.clone(),
                    resolved_step.clone(),
                    session_world,
                    last_preview_hash,
                ))
                .await;
                let step_ok = res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
                if let Some(out_key) = resolved_step
                    .get("out")
                    .or_else(|| resolved_step.get("part_id"))
                    .and_then(|v| v.as_str())
                {
                    if let Some(part_v) = res.get("part") {
                        vars.insert(out_key.to_string(), part_v.clone());
                    } else if let Some(data_v) = res.get("data") {
                        vars.insert(out_key.to_string(), data_v.clone());
                    } else {
                        vars.insert(out_key.to_string(), res.clone());
                    }
                }
                if res.get("part").is_some() {
                    last_part = res.get("part").cloned();
                }
                if res.get("coach").is_some() {
                    last_coach = res.get("coach").cloned();
                }
                step_summaries.push(json!({
                    "step": idx,
                    "op": step_op,
                    "ok": step_ok,
                    "verdict": res.get("verdict"),
                    "part_id": res.get("part").and_then(|p| p.get("id")),
                    "summary": res.get("summary"),
                }));
                if !step_ok {
                    let reverted = if pipe_atomic {
                        rollback_pipe(pipe_rollback, session_world, pre_pipe_session_world)
                    } else {
                        0
                    };
                    return pack_receipt_v2(
                        id,
                        "pipe",
                        false,
                        "fail",
                        format!(
                            "pipe stopped at step {} ('{}'): {}",
                            idx,
                            step_op,
                            res["summary"].as_str().unwrap_or("")
                        ),
                        ReceiptExtras {
                            part: last_part,
                            diff_summary: None,
                            top_defects: res
                                .get("top_defects")
                                .and_then(|v| v.as_array())
                                .cloned()
                                .unwrap_or_default(),
                            next: res
                                .get("next")
                                .and_then(|v| v.as_array())
                                .cloned()
                                .unwrap_or_default(),
                            coach: last_coach,
                            preview: None,
                            data: Some(json!({
                                "steps_completed": idx,
                                "rolled_back": pipe_atomic,
                                "reverted_steps": reverted,
                                "steps": step_summaries
                            })),
                        },
                    );
                }
            }
            // Pipe succeeded: restore original `max_undo_depth` caps and trim oldest undo history cleanly.
            for (_wid, snap) in pipe_rollback {
                let mut w = snap.wf.world.write();
                if w.uid == snap.world_uid {
                    w.max_undo_depth = snap.prev_max_undo_depth;
                    let cap = w.max_undo_depth.max(1);
                    while w.undo_stack.len() > cap {
                        w.undo_stack.remove(0);
                    }
                }
            }
            let wf = state
                .workflows
                .get_or_create(req_world_opt.as_deref(), None);
            let pv = if want_see {
                render_tcp_see(
                    &state,
                    &wf.id,
                    TcpSeeReq {
                        mode: &see_mode,
                        preset: &see_preset,
                        size: [560, 315],
                        force: false,
                    },
                    last_preview_hash,
                )
                .ok()
            } else {
                None
            };
            return pack_receipt_v2(
                id,
                "pipe",
                true,
                "pass",
                format!(
                    "pipe completed all {} step(s) cleanly.",
                    step_summaries.len()
                ),
                ReceiptExtras {
                    part: last_part,
                    coach: last_coach,
                    preview: pv,
                    data: Some(
                        json!({ "steps_completed": step_summaries.len(), "steps": step_summaries }),
                    ),
                    ..Default::default()
                },
            );
        }
        _ => {}
    }

    // Resolve standalone `@part.anchor` references against this world's TCP_PART_LEDGER (fail-loud if unresolved!)
    if crate::mcp::contracts::has_unresolved_at_ref(&args) {
        let wf_ref = state.workflows.get_or_create(
            args.get("world_id")
                .and_then(|v| v.as_str())
                .or(session_world.as_deref()),
            None,
        );
        let uid_ref = wf_ref.world.read().uid;
        match state
            .tcp_part_ledger
            .resolve_world_part_refs(&wf_ref.id, uid_ref, &args, None)
        {
            Ok(resolved) => args = resolved,
            Err(e) => {
                return pack_receipt_v2(
                    id,
                    op_clean,
                    false,
                    "fail",
                    e.clone(),
                    ReceiptExtras {
                        top_defects: vec![json!({"code": "UNRESOLVED_ANCHOR_REF", "fix_hint": e})],
                        ..Default::default()
                    },
                );
            }
        }
    }

    // ── 2. Dispatch canonical Ouranix tools & ergonomic vision/refspec TCP shorthands in Weak Profile ──
    let (tool_name, shorthand_handled) = match op_clean {
        "analyze_ref" | "analyze_multiview" | "visual_hull" | "multiview_diff" => {
            if let Some(obj) = args.as_object_mut() {
                obj.entry("preset".to_string())
                    .or_insert_with(|| json!(op_clean));
            }
            ("ouranix_capture_camera".to_string(), true)
        }
        "set_refspec" | "get_refspec" => {
            if let Some(obj) = args.as_object_mut() {
                obj.insert("mode".to_string(), json!(op_clean));
            }
            ("ouranix_inspect_region".to_string(), true)
        }
        _ => match canonicalize_tool_name(&op_raw) {
            Some(name) => (name, false),
            None => {
                let suggestion = suggest_tcp_op(&op_raw);
                let hint = match &suggestion {
                    Some(s) => format!(
                        "Unknown op '{}'. Did you mean '{}'? Call `{{\"op\":\"catalog\"}}` to browse all families.",
                        op_raw, s
                    ),
                    None => format!(
                        "Unknown op '{}'. Call `{{\"op\":\"catalog\"}}` to browse all families.",
                        op_raw
                    ),
                };
                return pack_receipt_v2(
                    id,
                    &op_raw,
                    false,
                    "fail",
                    hint.clone(),
                    ReceiptExtras {
                        top_defects: vec![
                            json!({"code": "UNKNOWN_OP", "did_you_mean": suggestion, "fix_hint": hint}),
                        ],
                        next: vec![
                            json!({"op": "catalog", "why": "List valid TCP & Ouranix tool families"}),
                        ],
                        ..Default::default()
                    },
                );
            }
        },
    };
    let _ = shorthand_handled;

    // Strip TCP-only `part_id` before passing into core tool execution; default camera over TCP to `images='paths'`
    if let Some(obj) = args.as_object_mut() {
        obj.remove("part_id");
        if tool_name == "ouranix_capture_camera" {
            obj.entry("images".to_string())
                .or_insert_with(|| json!("paths"));
        }
    }

    // Enforce Weak Craft Gate on ALL gated export ops over TCP (`export_world`, `export_litematic`, `export_schem`, `export_schematic`)
    if crate::weak_mode::is_gated_export_tool(tool_name.as_str()) {
        let wf = state
            .workflows
            .get_or_create(req_world_opt.as_deref(), None);
        let gate_res = {
            let w = wf.world.read();
            state.weak_ledger.enforce_export_gate(&w, &wf.id, &args)
        };
        if let Err(blocked) = gate_res {
            let parsed = parse_mcp_tool_text(&blocked);
            let defects = parsed
                .get("audit_craft")
                .and_then(|a| a.get("defects"))
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            return pack_receipt_v2(
                id,
                op_clean,
                false,
                "fail",
                parsed
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Export blocked by Craft Gate")
                    .to_string(),
                ReceiptExtras {
                    top_defects: defects,
                    next: vec![
                        json!({"op": "auto_repair", "why": "Run deterministic auto-seal + debris cleanup, then re-audit"}),
                    ],
                    coach: parsed.get("_weak_coach").cloned(),
                    data: Some(parsed),
                    ..Default::default()
                },
            );
        }
    }

    let dispatch_query_world = if matches!(
        tool_name.as_str(),
        "ouranix_new_world" | "ouranix_load_world"
    ) {
        args.get("world_id").and_then(|v| v.as_str())
    } else {
        req_world_opt.as_deref()
    };

    let prev_rev_and_uid = {
        let wf = state.workflows.get_or_create(dispatch_query_world, None);
        let w = wf.world.read();
        (wf.id.clone(), w.uid, w.revision)
    };

    let exec_res = execute_tool_with_profile(
        state.clone(),
        &tool_name,
        &args,
        dispatch_query_world,
        McpProfile::Weak,
    )
    .await;

    match exec_res {
        Err(err_msg) => pack_receipt_v2(
            id,
            op_clean,
            false,
            "fail",
            err_msg.clone(),
            ReceiptExtras {
                top_defects: vec![json!({"code": "TOOL_ERROR", "fix_hint": err_msg})],
                ..Default::default()
            },
        ),
        Ok(mcp_val) => {
            let parsed = parse_mcp_tool_text(&mcp_val);
            let is_err_flag = mcp_val
                .get("isError")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
                || parsed.get("ok").and_then(|v| v.as_bool()) == Some(false)
                || parsed.get("error").is_some();

            let actual_wid = parsed
                .get("world_id")
                .and_then(|v| v.as_str())
                .or_else(|| args.get("world_id").and_then(|v| v.as_str()))
                .or(session_world.as_deref());
            let wf = state.workflows.get_or_create(actual_wid, None);
            let (uid, rev, last_bounds, last_blocks, last_diff_val) = {
                let w = wf.world.read();
                let dv = if w.uid == prev_rev_and_uid.1 {
                    w.diff_summary_for_rev(prev_rev_and_uid.2)
                        .and_then(|d| serde_json::to_value(d).ok())
                } else {
                    None
                };
                (w.uid, w.revision, w.last_tx_bounds, w.last_tx_blocks, dv)
            };

            if !is_err_flag
                && matches!(
                    tool_name.as_str(),
                    "ouranix_new_world" | "ouranix_load_world"
                )
            {
                let should_switch_session = tool_name == "ouranix_load_world"
                    || args
                        .get("activate")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(true);
                if should_switch_session {
                    *session_world = Some(wf.id.clone());
                    *last_preview_hash = None;
                }
                state.capture_dedup.clear_world(&wf.id);
                state.tcp_part_ledger.clear_world_parts(&wf.id, uid);
                if tool_name == "ouranix_load_world" {
                    let w = wf.world.read();
                    state.tcp_part_ledger.sync_from_world(&wf.id, &w);
                }
            }

            // Record spatial component anchor on any write op that modified blocks!
            let part_json = if is_write_tool(&tool_name)
                && (rev != prev_rev_and_uid.2 || uid != prev_rev_and_uid.1)
            {
                if let Some(bounds) = last_bounds {
                    let kind = args.get("kind").and_then(|v| v.as_str()).unwrap_or("");
                    let rec = state.tcp_part_ledger.record_part(
                        &wf.id,
                        uid,
                        PartRecordSpec {
                            explicit_id: part_id_req.as_deref(),
                            op: op_clean,
                            kind,
                            bounds,
                            blocks: last_blocks,
                            revision: rev,
                        },
                    );
                    wf.world
                        .write()
                        .record_part_from_last_tx(&rec.id, op_clean, kind);
                    Some(rec.to_anchor_json())
                } else {
                    None
                }
            } else {
                None
            };

            // Three-state verdict mapping (`pass` | `fail` | `degraded`)
            let verdict = if is_err_flag {
                "fail"
            } else if parsed.get("degraded_to").is_some()
                || parsed.get("hull_status").and_then(|v| v.as_str())
                    == Some("refused_unknown_pose")
            {
                "degraded"
            } else if let Some(v) = parsed.get("verdict").and_then(|v| v.as_str()) {
                match v.to_ascii_uppercase().as_str() {
                    "PASS" => "pass",
                    "FAIL" | "FIXABLE" | "BLOCKED" | "INCOMPLETE_CRAFT" => "fail",
                    _ => "degraded",
                }
            } else {
                "pass"
            };

            let mut defects = parsed
                .get("defects")
                .or_else(|| parsed.get("audit_craft").and_then(|a| a.get("defects")))
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            if let Some(ig) = parsed.get("ignored_args").and_then(|v| v.as_array())
                && !ig.is_empty()
            {
                let hint = parsed
                    .get("warnings")
                    .and_then(|v| v.as_array())
                    .and_then(|a| a.first())
                    .and_then(|v| v.as_str())
                    .unwrap_or("Remove or rename unrecognized build_structure parameter(s).");
                defects.push(json!({
                    "code": "IGNORED_ARGS",
                    "severity": "warning",
                    "blocking": false,
                    "ignored_args": ig,
                    "fix_hint": hint,
                }));
            }

            let coach = parsed.get("_weak_coach").cloned();
            let mut next_actions = Vec::new();
            if let Some(ns) = coach.as_ref().and_then(|c| c.get("next_stage"))
                && let Some(rt) = ns.get("recommended_tool").and_then(|v| v.as_str())
            {
                next_actions.push(json!({
                    "op": rt.strip_prefix("ouranix_").unwrap_or(rt),
                    "why": ns.get("objective").and_then(|v| v.as_str()).unwrap_or(""),
                }));
            }

            let mut summary = if let Some(ref pj) = part_json {
                format!(
                    "{} -> part '{}' bounds={} roof_y={} ({} blocks)",
                    op_clean,
                    pj["id"].as_str().unwrap_or("?"),
                    pj["bounds"],
                    pj["roof_y"],
                    pj["blocks"]
                )
            } else if let Some(msg) = parsed.get("message").and_then(|v| v.as_str()) {
                msg.chars().take(180).collect()
            } else if let Some(v) = parsed.get("verdict").and_then(|v| v.as_str()) {
                let budget_txt = parsed["defect_budget"]["summary_ascii"]
                    .as_str()
                    .unwrap_or("");
                if budget_txt.is_empty() {
                    format!("{} verdict={}", op_clean, v)
                } else {
                    format!("{} verdict={} ({})", op_clean, v, budget_txt)
                }
            } else {
                format!("{} completed (verdict={})", op_clean, verdict)
            };
            if let Some(ig) = parsed.get("ignored_args").and_then(|v| v.as_array())
                && !ig.is_empty()
            {
                let names: Vec<&str> = ig.iter().filter_map(|v| v.as_str()).collect();
                summary.push_str(&format!(" | WARN ignored_args={:?}", names));
            }

            let preview = if want_see {
                render_tcp_see(
                    &state,
                    &wf.id,
                    TcpSeeReq {
                        mode: &see_mode,
                        preset: &see_preset,
                        size: [560, 315],
                        force: false,
                    },
                    last_preview_hash,
                )
                .ok()
            } else {
                None
            };

            // Strip bulky `_weak_coach` duplicate and redundant `world` snapshot on write ops so receipts stay compact!
            let mut clean_data = parsed;
            if let Some(obj) = clean_data.as_object_mut() {
                obj.remove("_weak_coach");
                if is_write_tool(&tool_name) {
                    obj.remove("world");
                }
            }
            let include_coach = if is_write_tool(&tool_name) && verdict == "pass" {
                None
            } else {
                coach
            };

            pack_receipt_v2(
                id,
                op_clean,
                !is_err_flag && verdict != "fail",
                verdict,
                summary,
                ReceiptExtras {
                    part: part_json,
                    diff_summary: if is_write_tool(&tool_name) && rev != prev_rev_and_uid.2 {
                        last_diff_val
                    } else {
                        None
                    },
                    top_defects: defects,
                    next: next_actions,
                    coach: include_coach,
                    preview,
                    data: Some(clean_data),
                },
            )
        }
    }
}

fn det_hash_f32(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x.wrapping_mul(374761393) as u32)
        ^ (y.wrapping_mul(668265263) as u32)
        ^ (z.wrapping_mul(2147483647) as u32)
        ^ seed.wrapping_mul(1664525);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h ^= h >> 16;
    (h & 0x00FF_FFFF) as f32 / 16777216.0
}

fn eval_bezier_2d(pts: &[[f32; 2]], t: f32) -> [f32; 2] {
    let mut tmp: Vec<[f32; 2]> = pts.to_vec();
    while tmp.len() > 1 {
        let mut next = Vec::with_capacity(tmp.len() - 1);
        for i in 0..(tmp.len() - 1) {
            next.push([
                tmp[i][0] + (tmp[i + 1][0] - tmp[i][0]) * t,
                tmp[i][1] + (tmp[i + 1][1] - tmp[i][1]) * t,
            ]);
        }
        tmp = next;
    }
    tmp[0]
}

fn is_carvable_terrain_or_nature(bn: &str) -> bool {
    matches!(
        bn,
        "air"
            | "grass_block"
            | "dirt"
            | "coarse_dirt"
            | "rooted_dirt"
            | "podzol"
            | "mycelium"
            | "mud"
            | "muddy_mangrove_roots"
            | "sand"
            | "red_sand"
            | "gravel"
            | "clay"
            | "stone"
            | "andesite"
            | "diorite"
            | "granite"
            | "tuff"
            | "deepslate"
            | "moss_block"
            | "moss_carpet"
            | "snow"
            | "snow_block"
            | "water"
            | "short_grass"
            | "tall_grass"
            | "fern"
            | "large_fern"
            | "dandelion"
            | "poppy"
            | "azure_bluet"
            | "oxeye_daisy"
            | "cornflower"
            | "lily_of_the_valley"
            | "sugar_cane"
            | "lily_pad"
            | "seagrass"
            | "dirt_path"
    )
}

fn is_arch_wall_block(bn: &str) -> bool {
    !is_carvable_terrain_or_nature(bn)
        && !bn.ends_with("_leaves")
        && !bn.ends_with("_sapling")
        && !bn.contains("water")
        && !bn.contains("lava")
        && !bn.ends_with("_door")
        && !bn.ends_with("_gate")
        && !bn.ends_with("_trapdoor")
        && !bn.ends_with("_stairs")
        && !bn.ends_with("_slab")
        && !bn.ends_with("_fence")
        && !bn.contains("lantern")
        && !bn.contains("torch")
        && !bn.contains("vine")
        && !bn.contains("glass")
}

/// Pure-Geometry Bézier Organic Stream / Canal / Pond Carver (ZERO hardcoded architectural styles!).
fn run_tcp_sculpt_stream(
    state: &Arc<AppState>,
    wf: &Arc<crate::projects::WorkflowEntry>,
    args: &Value,
    part_id_req: Option<&str>,
) -> Result<(Option<PartRecord>, Value), String> {
    let raw_pts = args
        .get("points")
        .and_then(|v| v.as_array())
        .ok_or_else(|| {
            "sculpt_stream requires `points: [[x,z], ...]` with >= 2 control points.".to_string()
        })?;
    let mut pts: Vec<[f32; 2]> = Vec::new();
    for p in raw_pts {
        if let Some(arr) = p.as_array() {
            if arr.len() == 2 {
                pts.push([
                    arr[0].as_f64().unwrap_or(0.0) as f32,
                    arr[1].as_f64().unwrap_or(0.0) as f32,
                ]);
            } else if arr.len() >= 3 {
                pts.push([
                    arr[0].as_f64().unwrap_or(0.0) as f32,
                    arr[2].as_f64().unwrap_or(0.0) as f32,
                ]);
            }
        }
    }
    if pts.len() < 2 {
        return Err("sculpt_stream requires at least 2 control points.".to_string());
    }

    let half_w =
        (args.get("width").and_then(|v| v.as_f64()).unwrap_or(3.6) as f32 * 0.5).clamp(1.2, 8.0);
    let depth = (args.get("depth").and_then(|v| v.as_i64()).unwrap_or(2) as i32).clamp(1, 5);
    let seed = args.get("seed").and_then(|v| v.as_u64()).unwrap_or(1337) as u32;
    let stepping_stones = args
        .get("stepping_stones")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let step_block_s = args
        .get("stepping_block")
        .and_then(|v| v.as_str())
        .unwrap_or("cobblestone_slab[type=bottom]");

    let parse_str_list = |key: &str, defs: &[&str]| -> Vec<String> {
        args.get(key)
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(|s| s.to_string()))
                    .collect::<Vec<_>>()
            })
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| defs.iter().map(|s| s.to_string()).collect())
    };
    let bed_names = parse_str_list("bed_blocks", &["gravel", "clay", "mud"]);
    let shallow_bed_names = parse_str_list("shallow_bed_blocks", &["sand", "gravel", "clay"]);
    let bank_names = parse_str_list("bank_blocks", &["sand", "gravel", "mud", "moss_block"]);
    let transition_names = parse_str_list(
        "transition_blocks",
        &["coarse_dirt", "moss_block", "gravel", "sand"],
    );
    let rock_names = parse_str_list(
        "rock_blocks",
        &["mossy_cobblestone", "andesite", "cobblestone"],
    );
    let flora_names = parse_str_list("flora_blocks", &["sugar_cane", "lily_pad", "fern"]);

    let mut total_len = 0.0f32;
    for i in 0..(pts.len() - 1) {
        total_len += (pts[i + 1][0] - pts[i][0]).hypot(pts[i + 1][1] - pts[i][1]);
    }
    let samples = ((total_len * 3.0).ceil() as usize).clamp(24, 360);
    let mut curve_pts: Vec<[f32; 2]> = Vec::with_capacity(samples + 1);
    let (mut min_x, mut max_x) = (f32::MAX, f32::MIN);
    let (mut min_z, mut max_z) = (f32::MAX, f32::MIN);
    for i in 0..=samples {
        let t = i as f32 / samples as f32;
        let p = eval_bezier_2d(&pts, t);
        min_x = min_x.min(p[0]);
        max_x = max_x.max(p[0]);
        min_z = min_z.min(p[1]);
        max_z = max_z.max(p[1]);
        curve_pts.push(p);
    }

    let (
        dirty,
        part_rec,
        water_voxels,
        shallow_shelf_voxels,
        bank_voxels,
        transition_voxels,
        flora_voxels,
        water_y,
    ) = {
        let mut w = wf.world.write();
        // Pick water_y cleanly as min terrain surface along the curve (so water sits naturally IN the terrain, never buried!)
        let mut min_curve_surf = i32::MAX;
        for idx in (0..curve_pts.len()).step_by((curve_pts.len() / 12).max(1)) {
            let p = curve_pts[idx];
            let sy = w.surface_y(p[0].round() as i32, p[1].round() as i32, None);
            if sy > w.min_y_limit + 4 {
                min_curve_surf = min_curve_surf.min(sy);
            }
        }
        let detected_surf = if min_curve_surf < i32::MAX {
            min_curve_surf
        } else {
            let mid = curve_pts[curve_pts.len() / 2];
            w.surface_y(mid[0].round() as i32, mid[1].round() as i32, None)
        };
        let water_y = args
            .get("water_y")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32)
            .unwrap_or(detected_surf - 1);

        let id_water = w.palette.get_or_insert("water");
        let id_step = w.palette.get_or_insert(step_block_s);
        let id_subbed = w.palette.get_or_insert("stone");
        let bed_ids: Vec<u16> = bed_names
            .iter()
            .map(|s| w.palette.get_or_insert(s))
            .collect();
        let shallow_bed_ids: Vec<u16> = shallow_bed_names
            .iter()
            .map(|s| w.palette.get_or_insert(s))
            .collect();
        let bank_ids: Vec<u16> = bank_names
            .iter()
            .map(|s| w.palette.get_or_insert(s))
            .collect();
        let transition_ids: Vec<u16> = transition_names
            .iter()
            .map(|s| w.palette.get_or_insert(s))
            .collect();
        let rock_ids: Vec<u16> = rock_names
            .iter()
            .map(|s| w.palette.get_or_insert(s))
            .collect();

        w.begin_tx("tcp:sculpt_stream", false);
        let pad = (half_w + 4.0).ceil() as i32;
        let x0 = min_x.floor() as i32 - pad;
        let x1 = max_x.ceil() as i32 + pad;
        let z0 = min_z.floor() as i32 - pad;
        let z1 = max_z.ceil() as i32 + pad;

        let mut water_cnt = 0usize;
        let mut shallow_cnt = 0usize;
        let mut bank_cnt = 0usize;
        let mut trans_cnt = 0usize;
        let mut flora_cnt = 0usize;
        let mut water_cols: Vec<(i32, i32)> = Vec::new();
        let mut bank_cols: Vec<(i32, i32)> = Vec::new();

        for x in x0..=x1 {
            for z in z0..=z1 {
                let mut best_d2 = f32::MAX;
                for p in &curve_pts {
                    let dx = x as f32 - p[0];
                    let dz = z as f32 - p[1];
                    let d2 = dx * dx + dz * dz;
                    if d2 < best_d2 {
                        best_d2 = d2;
                    }
                }
                let dist = best_d2.sqrt();
                // Low-frequency shoreline meander wobble (coherent 3-block patches instead of 1-block jagged sawtooth)
                let patch_n = det_hash_f32(x.div_euclid(3), 0, z.div_euclid(3), seed);
                let fine_n = det_hash_f32(x, 0, z, seed ^ 0x1357_9BDF);
                let wobble = (patch_n - 0.5) * 0.95 + (fine_n - 0.5) * 0.35;
                let eff_w = (half_w + wobble).max(1.2);
                if dist > eff_w + 3.0 {
                    continue;
                }
                let local_surf = w.surface_y(x, z, None).max(water_y + 1);
                // Protect non-terrain architecture (bridges, walls, piers) from being carved!
                let mut has_arch = false;
                for yy in (water_y - depth)..=(local_surf + 2) {
                    let id = w.get_id(x, yy, z);
                    if id != 0
                        && !is_carvable_terrain_or_nature(w.palette.vis(id).base_name.as_str())
                    {
                        has_arch = true;
                        break;
                    }
                }
                if has_arch {
                    continue;
                }

                let hval = det_hash_f32(x, water_y, z, seed ^ 0x9E37_79B9);
                let ribbon_n = det_hash_f32(
                    x.div_euclid(3),
                    water_y,
                    z.div_euclid(3),
                    seed ^ 0x4F1B_BCDC,
                );
                if dist <= eff_w {
                    // Two-tier depth: deeper center channel (<= 58% radius) + sunlit 1-block shallow littoral shelf
                    let is_shallow_shelf = depth >= 2 && dist > eff_w * 0.58;
                    let local_depth = if is_shallow_shelf {
                        1
                    } else {
                        (((1.0 - (dist / eff_w).powi(2)).sqrt() * depth as f32).round() as i32)
                            .clamp(1, depth)
                    };
                    let bed_y = water_y - local_depth;
                    let bed_id = if is_shallow_shelf {
                        shallow_cnt += 1;
                        shallow_bed_ids[(ribbon_n * shallow_bed_ids.len() as f32) as usize
                            % shallow_bed_ids.len()]
                    } else {
                        bed_ids[(ribbon_n * bed_ids.len() as f32) as usize % bed_ids.len()]
                    };
                    if w.get_id(x, bed_y - 1, z) == 0 {
                        w.set_id(x, bed_y - 1, z, id_subbed);
                    }
                    w.set_id(x, bed_y, z, bed_id);
                    for yy in (bed_y + 1)..=water_y {
                        w.set_id(x, yy, z, id_water);
                        water_cnt += 1;
                    }
                    // Carve open sky valley all the way through gentle hill slopes above water_y!
                    for yy in (water_y + 1)..=(local_surf + 2) {
                        let cur = w.get_id(x, yy, z);
                        if cur != 0
                            && is_carvable_terrain_or_nature(w.palette.vis(cur).base_name.as_str())
                        {
                            w.set_id(x, yy, z, 0);
                        }
                    }
                    water_cols.push((x, z));
                } else if dist <= eff_w + 1.45 {
                    // Inner wet shoreline band (sand / gravel / mud / moss) in coherent low-frequency patches
                    let bank_top = water_y
                        + if dist > eff_w + 1.05 && local_surf > water_y + 1 {
                            1
                        } else {
                            0
                        };
                    let bank_id =
                        bank_ids[(ribbon_n * bank_ids.len() as f32) as usize % bank_ids.len()];
                    if w.get_id(x, water_y - 2, z) == 0 {
                        w.set_id(x, water_y - 2, z, id_subbed);
                    }
                    for yy in (water_y - 1)..=bank_top {
                        w.set_id(x, yy, z, bank_id);
                    }
                    for yy in (bank_top + 1)..=(local_surf + 2) {
                        let cur = w.get_id(x, yy, z);
                        if cur != 0
                            && is_carvable_terrain_or_nature(w.palette.vis(cur).base_name.as_str())
                        {
                            w.set_id(x, yy, z, 0);
                        }
                    }
                    // Clustered shoreline boulder outcrops (~8% on coarse noise peaks)
                    if ribbon_n > 0.78 && hval > 0.72 && w.get_id(x, bank_top + 1, z) == 0 {
                        let rk = rock_ids[(det_hash_f32(x, 1, z, seed) * rock_ids.len() as f32)
                            as usize
                            % rock_ids.len()];
                        w.set_id(x, bank_top + 1, z, rk);
                    }
                    bank_cnt += 1;
                    if bank_top == water_y {
                        bank_cols.push((x, z));
                    }
                } else if dist <= eff_w + 2.75 {
                    // Outer feathered transition band (coarse_dirt / moss / gravel / sand -> surrounding grass)
                    let frac = ((dist - (eff_w + 1.45)) / 1.30).clamp(0.0, 1.0);
                    let keep_prob = (0.78 - frac * 0.58) * (0.65 + 0.55 * ribbon_n);
                    if hval < keep_prob {
                        let trans_y = w.surface_y(x, z, None).clamp(water_y, local_surf);
                        let cur = w.get_id(x, trans_y, z);
                        if cur != 0
                            && is_carvable_terrain_or_nature(w.palette.vis(cur).base_name.as_str())
                        {
                            let tid = transition_ids[(ribbon_n * transition_ids.len() as f32)
                                as usize
                                % transition_ids.len()];
                            w.set_id(x, trans_y, z, tid);
                            trans_cnt += 1;
                        }
                    }
                }
            }
        }

        // Clustered riparian flora (reeds & lilies grouped in natural clumps with open breathing space!)
        let has_cane = flora_names.iter().any(|s| s.contains("sugar_cane"));
        let has_lily = flora_names.iter().any(|s| s.contains("lily_pad"));
        let id_cane = if has_cane {
            Some(w.palette.get_or_insert("sugar_cane"))
        } else {
            None
        };
        let id_lily = if has_lily {
            Some(w.palette.get_or_insert("lily_pad"))
        } else {
            None
        };
        let bank_flora_ids: Vec<u16> = flora_names
            .iter()
            .filter(|s| !s.contains("sugar_cane") && !s.contains("lily_pad"))
            .map(|s| w.palette.get_or_insert(s))
            .collect();

        for &(x, z) in &bank_cols {
            if w.get_id(x, water_y + 1, z) != 0 {
                continue;
            }
            let clump = det_hash_f32(x.div_euclid(4), 7, z.div_euclid(4), seed ^ 0x517C_C1B7);
            let r = det_hash_f32(x, 7, z, seed ^ 0x517C_C1B7);
            let adj_water = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .any(|&(dx, dz)| w.get_id(x + dx, water_y, z + dz) == id_water);
            if adj_water && clump < 0.28 && r < 0.55 {
                if let Some(cid) = id_cane {
                    let ch = if r < 0.20 { 3 } else { 2 };
                    for dy in 1..=ch {
                        if w.get_id(x, water_y + dy, z) == 0 {
                            w.set_id(x, water_y + dy, z, cid);
                            flora_cnt += 1;
                        }
                    }
                }
            } else if !bank_flora_ids.is_empty() && clump > 0.68 && r < 0.45 {
                let fid = bank_flora_ids[((r * 100.0) as usize) % bank_flora_ids.len()];
                w.set_id(x, water_y + 1, z, fid);
                flora_cnt += 1;
            }
        }

        if let Some(lid) = id_lily {
            for &(x, z) in &water_cols {
                let clump = det_hash_f32(x.div_euclid(4), 11, z.div_euclid(4), seed);
                let r = det_hash_f32(x, 11, z, seed);
                if clump < 0.20 && r < 0.32 && w.get_id(x, water_y + 1, z) == 0 {
                    w.set_id(x, water_y + 1, z, lid);
                    flora_cnt += 1;
                }
            }
        }

        if stepping_stones && curve_pts.len() > 8 {
            let mid_p = curve_pts[curve_pts.len() / 2];
            let next_p = curve_pts[(curve_pts.len() / 2 + 2).min(curve_pts.len() - 1)];
            let tx = next_p[0] - mid_p[0];
            let tz = next_p[1] - mid_p[1];
            let tl = tx.hypot(tz).max(1e-4);
            let (nx, nz) = (-tz / tl, tx / tl);
            let span = (half_w + 1.5).ceil() as i32;
            for step in -span..=span {
                if step % 2 == 0 {
                    let sx = (mid_p[0] + nx * step as f32).round() as i32;
                    let sz = (mid_p[1] + nz * step as f32).round() as i32;
                    if w.get_id(sx, water_y, sz) == id_water {
                        w.set_id(sx, water_y, sz, bed_ids[0]);
                        w.set_id(sx, water_y + 1, sz, id_step);
                    }
                }
            }
        }

        let dirty = w.commit_tx();
        state
            .weak_ledger
            .mark_stage(&w, &wf.id, "S5_landscape_life");
        let rec = w.last_tx_bounds.map(|b| {
            state.tcp_part_ledger.record_part(
                &wf.id,
                w.uid,
                PartRecordSpec {
                    explicit_id: part_id_req,
                    op: "sculpt_stream",
                    kind: "stream",
                    bounds: b,
                    blocks: w.last_tx_blocks,
                    revision: w.revision,
                },
            )
        });
        (
            dirty,
            rec,
            water_cnt,
            shallow_cnt,
            bank_cnt,
            trans_cnt,
            flora_cnt,
            water_y,
        )
    };

    if !dirty.is_empty() {
        broadcast_workflow_dirty(state, wf, dirty, "tcp:sculpt_stream");
    }
    Ok((
        part_rec,
        json!({
            "water_y": water_y,
            "water_voxels": water_voxels,
            "shallow_shelf_voxels": shallow_shelf_voxels,
            "bank_voxels": bank_voxels,
            "transition_voxels": transition_voxels,
            "flora_voxels": flora_voxels,
        }),
    ))
}

/// Pure-Geometry Architectural Edge-Softener (ZERO hardcoded styles/palettes!).
/// Scans exterior concave corners & wall-ground junctions inside `bounds` and organically tucks
/// model-supplied foliage, groundcover, accents, and hanging vines while keeping doorways clear.
fn run_tcp_soften_edges(
    state: &Arc<AppState>,
    wf: &Arc<crate::projects::WorkflowEntry>,
    args: &Value,
    part_id_req: Option<&str>,
) -> Result<(Option<PartRecord>, Value), String> {
    let density =
        (args.get("density").and_then(|v| v.as_f64()).unwrap_or(0.45) as f32).clamp(0.05, 1.0);
    let seed = args.get("seed").and_then(|v| v.as_u64()).unwrap_or(4242) as u32;

    let parse_str_list = |key: &str, defs: &[&str]| -> Vec<String> {
        args.get(key)
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(|s| s.to_string()))
                    .collect::<Vec<_>>()
            })
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| defs.iter().map(|s| s.to_string()).collect())
    };
    let foliage_names = parse_str_list(
        "foliage",
        &["oak_leaves[persistent=true]", "moss_carpet", "fern"],
    );
    let accent_names = parse_str_list("accents", &[]);
    let vine_name_opt = args
        .get("vines")
        .and_then(|v| v.as_str())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty());

    let (
        dirty,
        part_rec,
        junctions,
        foliage_cnt,
        accent_cnt,
        vine_cnt,
        clusters_created,
        whitespace_pct,
    ) = {
        let mut w = wf.world.write();
        let bounds = crate::text_vision::resolve_query_bounds(&w, args)?;
        let [x0, y0, z0, x1, y1, z1] = bounds;

        let shrub_ids: Vec<u16> = foliage_names
            .iter()
            .filter(|s| {
                s.contains("leaves")
                    || s.contains("azalea")
                    || s.contains("moss_block")
                    || s.contains("bush")
            })
            .map(|s| w.palette.get_or_insert(s))
            .collect();
        let ground_ids: Vec<u16> = foliage_names
            .iter()
            .filter(|s| !s.contains("leaves") || s.contains("carpet"))
            .map(|s| w.palette.get_or_insert(s))
            .collect();
        let all_fol_ids: Vec<u16> = foliage_names
            .iter()
            .map(|s| w.palette.get_or_insert(s))
            .collect();
        let accent_ids: Vec<u16> = accent_names
            .iter()
            .map(|s| w.palette.get_or_insert(s))
            .collect();
        let vine_id = vine_name_opt.map(|s| w.palette.get_or_insert(s));

        // Collect candidate exterior ground-to-wall junctions before mutating!
        let mut candidates: Vec<(i32, i32, i32, usize)> = Vec::new();
        for x in x0..=x1 {
            for z in z0..=z1 {
                for y in (y0 + 1)..=y1.min(y0 + 24) {
                    if w.get_id(x, y, z) != 0 {
                        continue;
                    }
                    let below = w.get_id(x, y - 1, z);
                    if below == 0 {
                        continue;
                    }
                    let below_bn = w.palette.vis(below).base_name.as_str();
                    if !matches!(
                        below_bn,
                        "grass_block"
                            | "dirt"
                            | "coarse_dirt"
                            | "podzol"
                            | "moss_block"
                            | "sand"
                            | "red_sand"
                            | "stone"
                            | "cobblestone"
                            | "gravel"
                            | "andesite"
                            | "snow_block"
                            | "mud"
                    ) {
                        continue;
                    }
                    // Require sky visibility above so we never stuff bushes inside rooms!
                    let mut sky_clear = true;
                    for yy in (y + 1)..=(y + 5).min(y1) {
                        let aid = w.get_id(x, yy, z);
                        if aid != 0 && !w.palette.vis(aid).base_name.ends_with("_leaves") {
                            sky_clear = false;
                            break;
                        }
                    }
                    if !sky_clear {
                        continue;
                    }
                    // Count adjacent solid architectural wall blocks (y and y+1) & skip doorways!
                    let mut wall_adj = 0usize;
                    let mut near_opening = false;
                    for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let n0 = w.get_id(x + dx, y, z + dz);
                        let n1 = w.get_id(x + dx, y + 1, z + dz);
                        if n0 != 0 {
                            let bn0 = w.palette.vis(n0).base_name.as_str();
                            if bn0.ends_with("_door")
                                || bn0.ends_with("_stairs")
                                || bn0.ends_with("_gate")
                            {
                                near_opening = true;
                            } else if is_arch_wall_block(bn0)
                                && (n1 != 0
                                    && is_arch_wall_block(w.palette.vis(n1).base_name.as_str()))
                            {
                                wall_adj += 1;
                            }
                        } else if n1 == 0 {
                            // Check if adjacent to an archway/doorway gap flanked by walls
                            let fl = w.get_id(x + dx - dz, y, z + dz + dx);
                            let fr = w.get_id(x + dx + dz, y, z + dz - dx);
                            if fl != 0
                                && fr != 0
                                && is_arch_wall_block(w.palette.vis(fl).base_name.as_str())
                                && is_arch_wall_block(w.palette.vis(fr).base_name.as_str())
                            {
                                near_opening = true;
                            }
                        }
                    }
                    if wall_adj >= 1 && !near_opening {
                        candidates.push((x, y, z, wall_adj));
                    }
                    break;
                }
            }
        }

        w.begin_tx("tcp:soften_edges", false);
        let mut junc_cnt = 0usize;
        let mut fol_cnt = 0usize;
        let mut acc_cnt = 0usize;
        let mut vin_cnt = 0usize;

        // Poisson-spaced organic botanical clusters + deliberate open whitespace (typically 55-75% open breathing room)
        // Prefer concave corners (`wall_adj >= 2`) as cluster anchors, then grow core shrub + skirt groundcover!
        let total_candidates = candidates.len();
        let min_spacing = (6.2 - density * 3.0).clamp(2.8, 6.0);
        let min_spacing_sq = min_spacing * min_spacing;
        let mut anchor_order: Vec<usize> = (0..candidates.len()).collect();
        anchor_order.sort_by(|&a, &b| {
            let ca = candidates[a];
            let cb = candidates[b];
            cb.3.cmp(&ca.3).then_with(|| {
                let ha = det_hash_f32(ca.0, ca.1, ca.2, seed);
                let hb = det_hash_f32(cb.0, cb.1, cb.2, seed);
                ha.total_cmp(&hb)
            })
        });

        let mut anchors: Vec<(i32, i32, i32, usize, f32)> = Vec::new();
        for idx in anchor_order {
            let (ax, ay, az, aw) = candidates[idx];
            let far_enough = anchors.iter().all(|&(px, _, pz, _, _)| {
                let dx = (ax - px) as f32;
                let dz = (az - pz) as f32;
                dx * dx + dz * dz >= min_spacing_sq
            });
            if far_enough {
                let radius =
                    (1.5 + density * 1.4 + det_hash_f32(ax, 17, az, seed) * 0.9).clamp(1.4, 3.0);
                anchors.push((ax, ay, az, aw, radius));
            }
        }
        let cluster_cnt = anchors.len();

        for (x, y, z, wall_adj) in candidates {
            // Find nearest Poisson botanical cluster anchor
            let mut nearest_d = f32::MAX;
            let mut nearest_r = 0.0f32;
            let mut nearest_aw = 0usize;
            for &(ax, ay, az, aw, ar) in &anchors {
                if (y - ay).abs() > 2 {
                    continue;
                }
                let d = ((x - ax) as f32).hypot((z - az) as f32);
                if d < nearest_d {
                    nearest_d = d;
                    nearest_r = ar;
                    nearest_aw = aw;
                }
            }
            if nearest_d > nearest_r {
                continue;
            }
            let r2 = det_hash_f32(x, y + 3, z, seed ^ 0xA5A5_1234);
            // Soft outer skirt falloff so clusters read as organic clumps rather than circles
            if nearest_d > 1.15 && r2 > (0.85 - (nearest_d - 1.15) / nearest_r.max(1.0) * 0.55) {
                continue;
            }

            junc_cnt += 1;
            let is_core = nearest_d <= 1.05;
            if is_core && !accent_ids.is_empty() && (wall_adj >= 2 || nearest_aw >= 2) && r2 < 0.28
            {
                let aid = accent_ids[((r2 * 100.0) as usize) % accent_ids.len()];
                w.set_id(x, y, z, aid);
                acc_cnt += 1;
            } else if is_core && !shrub_ids.is_empty() {
                let sid = shrub_ids[((r2 * 100.0) as usize) % shrub_ids.len()];
                w.set_id(x, y, z, sid);
                fol_cnt += 1;
                if (wall_adj >= 2 || nearest_d < 0.1) && r2 < 0.52 && w.get_id(x, y + 1, z) == 0 {
                    w.set_id(x, y + 1, z, sid);
                    fol_cnt += 1;
                }
            } else if !ground_ids.is_empty() {
                let gid = ground_ids[((r2 * 100.0) as usize) % ground_ids.len()];
                w.set_id(x, y, z, gid);
                fol_cnt += 1;
            } else if !all_fol_ids.is_empty() {
                let fid = all_fol_ids[((r2 * 100.0) as usize) % all_fol_ids.len()];
                w.set_id(x, y, z, fid);
                fol_cnt += 1;
            }
        }
        let ws_pct = if total_candidates > 0 {
            (((total_candidates.saturating_sub(junc_cnt)) as f64 / total_candidates as f64)
                * 1000.0)
                .round()
                / 10.0
        } else {
            100.0
        };

        // Optional hanging vines draping 1-3 blocks beneath overhanging eaves
        if let Some(vid) = vine_id {
            for x in x0..=x1 {
                for z in z0..=z1 {
                    for y in (y0 + 5)..=y1 {
                        let id = w.get_id(x, y, z);
                        if id == 0 || !is_arch_wall_block(w.palette.vis(id).base_name.as_str()) {
                            continue;
                        }
                        if w.get_id(x, y - 1, z) == 0 && w.get_id(x, y - 2, z) == 0 {
                            let rv = det_hash_f32(x, y, z, seed ^ 0xBEEF_0042);
                            if rv < density * 0.14 {
                                let len = 1 + ((rv * 100.0) as i32 % 3);
                                for dy in 1..=len {
                                    if y - dy > y0 + 2 && w.get_id(x, y - dy, z) == 0 {
                                        w.set_id(x, y - dy, z, vid);
                                        vin_cnt += 1;
                                    } else {
                                        break;
                                    }
                                }
                            }
                            break;
                        }
                    }
                }
            }
        }

        let dirty = w.commit_tx();
        state
            .weak_ledger
            .mark_stage(&w, &wf.id, "S5_landscape_life");
        let rec = w.last_tx_bounds.map(|b| {
            state.tcp_part_ledger.record_part(
                &wf.id,
                w.uid,
                PartRecordSpec {
                    explicit_id: part_id_req,
                    op: "soften_edges",
                    kind: "edge_soften",
                    bounds: b,
                    blocks: w.last_tx_blocks,
                    revision: w.revision,
                },
            )
        });
        (
            dirty,
            rec,
            junc_cnt,
            fol_cnt,
            acc_cnt,
            vin_cnt,
            cluster_cnt,
            ws_pct,
        )
    };

    if !dirty.is_empty() {
        broadcast_workflow_dirty(state, wf, dirty, "tcp:soften_edges");
    }
    Ok((
        part_rec,
        json!({
            "junctions_softened": junctions,
            "foliage_placed": foliage_cnt,
            "accents_placed": accent_cnt,
            "vines_placed": vine_cnt,
            "clusters_created": clusters_created,
            "whitespace_pct": whitespace_pct,
        }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::AssetLibrary;
    use crate::mods::ModRegistry;
    use crate::projects::WorkflowManager;
    use crate::server::OuranixUserConfig;
    use parking_lot::RwLock;
    use std::path::PathBuf;

    fn make_test_state() -> Arc<AppState> {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let assets = root.join("assets");
        let tmp = std::env::temp_dir().join(format!("ouranix_tcp_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let _ = std::fs::create_dir_all(&tmp);
        let mods = Arc::new(crate::lock_order::ModsRwLock::new(ModRegistry::init(
            assets.clone(),
            tmp.join("mods"),
        )));
        let library = Arc::new(crate::lock_order::LibraryRwLock::new(AssetLibrary::init(
            tmp.join("library"),
            assets.clone(),
            None,
        )));
        let workflows = WorkflowManager::init(assets.clone(), tmp.join("projects"), mods.clone());
        Arc::new(AppState {
            workflows,
            mods,
            library,
            prompt_perturb: Arc::new(RwLock::new(
                crate::micro_details::PromptPerturbConfig::default(),
            )),
            user_config: Arc::new(RwLock::new(OuranixUserConfig::default())),
            config_path: tmp.join("config.json"),
            sse_sessions: Arc::new(RwLock::new(HashMap::new())),
            studio_jobs: Arc::new(RwLock::new(HashMap::new())),
            assets_dir: assets,
            exports_dir: tmp.join("exports"),
            web_dir: root.join("web"),
            port: 7860,
            tcp_port: 7861,
            allow_remote: false,
            trusted_proxy: false,
            auth_token: None,
            audit_log: Arc::new(crate::audit_log::AuditLogger::noop()),
            http_inflight_sem: Arc::new(tokio::sync::Semaphore::new(
                crate::server::DEFAULT_HTTP_MAX_CONCURRENT,
            )),
            http_rate_limiter: Arc::new(parking_lot::Mutex::new(
                crate::server::HttpRateLimiter::for_mode(false),
            )),
            tcp_part_ledger: Arc::new(TcpPartLedger::new()),
            capture_dedup: Arc::new(crate::mcp::CaptureDedupCache::new()),
            weak_ledger: Arc::new(crate::weak_mode::WeakLedger::new()),
            mutation_ledger: Arc::new(crate::mcp::MutationLedger::new()),
            auth_exchange: Arc::new(parking_lot::Mutex::new(
                crate::server::AuthExchangeStore::new(),
            )),
        })
    }

    #[tokio::test]
    async fn test_v122_tcp_weak_socket_anchors_pipe_measure_parts_color_and_auto_repair() {
        let state = make_test_state();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv_state = state.clone();
        let srv = tokio::spawn(async move {
            if let Ok((stream, _)) = listener.accept().await {
                handle_tcp_connection(srv_state, stream).await;
            }
        });

        let stream = TcpStream::connect(addr).await.unwrap();
        let (r, mut w) = stream.into_split();
        let mut lines = BufReader::new(r).lines();

        async fn send(
            w: &mut tokio::net::tcp::OwnedWriteHalf,
            lines: &mut tokio::io::Lines<BufReader<tokio::net::tcp::OwnedReadHalf>>,
            req: Value,
        ) -> Value {
            let line = format!("{}\n", req);
            w.write_all(line.as_bytes()).await.unwrap();
            w.flush().await.unwrap();
            let resp = lines.next_line().await.unwrap().unwrap();
            serde_json::from_str(&resp).unwrap()
        }

        // 1. Ping + lazy catalog + did_you_mean on typo
        let p = send(&mut w, &mut lines, json!({"id": 1, "op": "ping"})).await;
        assert_eq!(p["contract"], "receipt.v2");
        assert_eq!(p["verdict"], "pass");

        let cat = send(
            &mut w,
            &mut lines,
            json!({"id": 2, "op": "catalog", "args": {"family": "structure"}}),
        )
        .await;
        assert_eq!(cat["verdict"], "pass");
        assert_eq!(cat["data"]["family"], "structure");

        let bad = send(&mut w, &mut lines, json!({"id": 3, "op": "buid_structur"})).await;
        assert_eq!(bad["verdict"], "fail");
        assert_eq!(bad["top_defects"][0]["did_you_mean"], "build_structure");

        // 2. New world + pipe using `@hall.roof_y` exact spatial anchor interpolation!
        let nw = send(
            &mut w,
            &mut lines,
            json!({"id": 4, "world": "tcp_demo", "op": "new_world", "args": {"name": "tcp_demo"}}),
        )
        .await;
        assert_eq!(nw["verdict"], "pass");

        let pipe_res = send(&mut w, &mut lines, json!({
            "id": 5,
            "op": "pipe",
            "steps": [
                {
                    "op": "sculpt_terrain",
                    "part_id": "site",
                    "args": {"cx": 0, "cz": 0, "rx": 24, "rz": 24, "profile": "flat", "base_y": 64, "center_plaza_r": 20, "center_plaza_y": 64}
                },
                {
                    "op": "build_structure",
                    "part_id": "hall",
                    "args": {"kind": "hall_box", "cx": 0, "y": 64, "cz": 0, "w": 12, "h": 7, "d": 10, "wall": "bricks", "trim": "deepslate_bricks", "foundation": "stone_bricks"}
                },
                {
                    "op": "build_structure",
                    "part_id": "roof",
                    "args": {"kind": "roof_gable", "cx": 0, "y": "@hall.roof_y", "cz": 0, "w": 14, "d": 12, "h": 6, "block": "deepslate_tiles"}
                }
            ]
        })).await;
        assert_eq!(pipe_res["verdict"], "pass", "pipe failed: {}", pipe_res);
        assert_eq!(pipe_res["data"]["steps_completed"], 3);
        let roof_part = &pipe_res["part"];
        assert_eq!(roof_part["id"], "roof");
        assert!(roof_part["base_y"].as_i64().unwrap() >= 70);

        // 3. Spatial parts ledger + measure_parts
        let mp = send(&mut w, &mut lines, json!({"id": 6, "op": "measure_parts"})).await;
        assert_eq!(mp["data"]["parts_count"], 3);
        assert!(mp["data"]["counts"]["contact"].as_u64().unwrap() >= 2);

        // 4. `see` with `parts_color` diagnostic mode + frame dedup check!
        let pv1 = send(&mut w, &mut lines, json!({"id": 7, "op": "see", "args": {"mode": "parts_color", "width": 320, "height": 180}})).await;
        assert_eq!(pv1["verdict"], "pass");
        assert_eq!(pv1["preview"]["mode"], "parts_color");
        assert_eq!(pv1["preview"]["deduped"], false);
        assert_eq!(pv1["preview"]["legend"].as_array().unwrap().len(), 3);
        assert!(std::path::Path::new(pv1["preview"]["path"].as_str().unwrap()).exists());

        let pv2 = send(&mut w, &mut lines, json!({"id": 8, "op": "see", "args": {"mode": "parts_color", "width": 320, "height": 180}})).await;
        assert_eq!(pv2["preview"]["deduped"], true);

        // 5. txn_mark + stray floating debris + auto_repair + txn_revert
        let mk = send(
            &mut w,
            &mut lines,
            json!({"id": 9, "op": "txn_mark", "args": {"label": "clean_shell"}}),
        )
        .await;
        assert_eq!(mk["verdict"], "pass");
        let _ = send(&mut w, &mut lines, json!({"id": 10, "op": "set_blocks", "args": {"blocks": [{"x": 0, "y": 95, "z": 0, "block": "stone"}]}})).await;
        let ar = send(
            &mut w,
            &mut lines,
            json!({"id": 11, "op": "auto_repair", "args": {"dry_run": false, "max_float_size": 4}}),
        )
        .await;
        assert!(ar["data"]["before"]["floating_clusters"].as_u64().unwrap() >= 1);
        assert_eq!(
            ar["data"]["after"]["floating_clusters"].as_u64().unwrap(),
            0
        );
        let rv = send(
            &mut w,
            &mut lines,
            json!({"id": 12, "op": "txn_revert", "args": {"label": "clean_shell"}}),
        )
        .await;
        assert_eq!(rv["verdict"], "pass");

        // 6. v1.2.3 Alive Silhouette Super-Ops: palette_harmony + sculpt_stream + soften_edges + audit_craft ASCII skyline!
        let ph = send(&mut w, &mut lines, json!({"id": 13, "op": "palette_harmony", "args": {"anchor": "#8C5A3C", "harmony": "analogous"}})).await;
        assert_eq!(ph["verdict"], "pass", "palette_harmony failed: {}", ph);
        assert_eq!(ph["data"]["wall_ramp"].as_array().unwrap().len(), 3);

        let st = send(&mut w, &mut lines, json!({"id": 14, "op": "sculpt_stream", "part_id": "brook", "args": {"points": [[-16, 12], [-4, 15], [10, 11], [18, 14]], "width": 3.5, "depth": 2}})).await;
        assert_eq!(st["verdict"], "pass", "sculpt_stream failed: {}", st);
        assert!(st["data"]["water_voxels"].as_u64().unwrap() > 20);
        assert!(
            st["data"]["shallow_shelf_voxels"].as_u64().unwrap_or(0) > 0,
            "Expected shallow littoral shelf along stream banks: {}",
            st["data"]
        );
        assert!(
            st["data"]["transition_voxels"].as_u64().unwrap_or(0) > 0,
            "Expected outer bank-to-grass transition collar: {}",
            st["data"]
        );

        let se = send(&mut w, &mut lines, json!({"id": 15, "op": "soften_edges", "part_id": "soft", "args": {"foliage": ["oak_leaves[persistent=true]", "moss_carpet", "fern"], "density": 0.65}})).await;
        assert_eq!(se["verdict"], "pass", "soften_edges failed: {}", se);
        assert!(se["data"]["foliage_placed"].as_u64().unwrap() > 0);
        assert!(
            se["data"]["clusters_created"].as_u64().unwrap_or(0) >= 1,
            "Expected Poisson botanical clusters: {}",
            se["data"]
        );
        assert!(
            se["data"]["whitespace_pct"].as_f64().unwrap_or(0.0) >= 15.0,
            "Expected deliberate breathable whitespace around clusters: {}",
            se["data"]
        );

        let au = send(
            &mut w,
            &mut lines,
            json!({"id": 16, "op": "inspect_region", "args": {"mode": "audit_craft"}}),
        )
        .await;
        assert!(
            au["data"]["silhouette_ascii"]["front_skyline"]
                .as_array()
                .unwrap()
                .len()
                >= 4
        );
        assert!(au["data"]["metrics"]["liveliness_score"].as_i64().unwrap() >= 30);

        drop(w);
        let _ = srv.await;
    }

    #[tokio::test]
    async fn test_tcp_weak_auth_token_enforcement() {
        let tmp =
            std::env::temp_dir().join(format!("ouranix_tcp_auth_{}", crate::projects::now_unix()));
        let base = make_test_state();
        let st = Arc::new(AppState {
            workflows: crate::projects::WorkflowManager::init(
                base.assets_dir.clone(),
                tmp.join("projects"),
                base.mods.clone(),
            ),
            mods: base.mods.clone(),
            library: base.library.clone(),
            prompt_perturb: base.prompt_perturb.clone(),
            user_config: base.user_config.clone(),
            config_path: tmp.join("config.json"),
            sse_sessions: base.sse_sessions.clone(),
            studio_jobs: base.studio_jobs.clone(),
            assets_dir: base.assets_dir.clone(),
            exports_dir: tmp.join("exports"),
            web_dir: base.web_dir.clone(),
            port: 7860,
            tcp_port: 7861,
            allow_remote: true,
            trusted_proxy: false,
            auth_token: Some("tcp-s3cr3t".to_string()),
            audit_log: Arc::new(crate::audit_log::AuditLogger::new(tmp.join("audit.jsonl"))),
            http_inflight_sem: Arc::new(tokio::sync::Semaphore::new(
                crate::server::DEFAULT_HTTP_MAX_CONCURRENT,
            )),
            http_rate_limiter: Arc::new(parking_lot::Mutex::new(
                crate::server::HttpRateLimiter::for_mode(true),
            )),
            tcp_part_ledger: Arc::new(TcpPartLedger::new()),
            capture_dedup: Arc::new(crate::mcp::CaptureDedupCache::new()),
            weak_ledger: Arc::new(crate::weak_mode::WeakLedger::new()),
            mutation_ledger: Arc::new(crate::mcp::MutationLedger::new()),
            auth_exchange: Arc::new(parking_lot::Mutex::new(
                crate::server::AuthExchangeStore::new(),
            )),
        });
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let st_srv = st.clone();
        let srv = tokio::spawn(async move {
            if let Ok((stream, _)) = listener.accept().await {
                handle_tcp_connection(st_srv, stream).await;
            }
        });

        let client = TcpStream::connect(addr).await.unwrap();
        let (r, mut w) = client.into_split();
        let mut lines = BufReader::new(r).lines();

        async fn send(
            w: &mut tokio::net::tcp::OwnedWriteHalf,
            lines: &mut tokio::io::Lines<BufReader<tokio::net::tcp::OwnedReadHalf>>,
            v: Value,
        ) -> Value {
            let mut s = serde_json::to_string(&v).unwrap();
            s.push('\n');
            w.write_all(s.as_bytes()).await.unwrap();
            w.flush().await.unwrap();
            let line = lines.next_line().await.unwrap().unwrap();
            serde_json::from_str(&line).unwrap()
        }

        // 1. Unauthenticated frame -> UNAUTHORIZED
        let r1 = send(&mut w, &mut lines, json!({"id": 1, "op": "status"})).await;
        assert_eq!(r1["ok"], false);
        assert_eq!(r1["top_defects"][0]["code"], "UNAUTHORIZED");

        // 2. Wrong token -> UNAUTHORIZED
        let r2 = send(
            &mut w,
            &mut lines,
            json!({"id": 2, "op": "auth", "token": "wrong"}),
        )
        .await;
        assert_eq!(r2["ok"], false);
        assert_eq!(r2["top_defects"][0]["code"], "UNAUTHORIZED");

        // 3. Correct token -> pass, then subsequent ops succeed cleanly
        let r3 = send(
            &mut w,
            &mut lines,
            json!({"id": 3, "op": "auth", "token": "tcp-s3cr3t"}),
        )
        .await;
        assert_eq!(r3["ok"], true);
        let r4 = send(&mut w, &mut lines, json!({"id": 4, "op": "ping"})).await;
        assert_eq!(r4["ok"], true);

        drop(w);
        let _ = srv.await;

        // Verify structured TCP audit log recorded unauthorized + auth + ping AND redacted the secret token!
        let audit_raw =
            std::fs::read_to_string(tmp.join("audit.jsonl")).expect("TCP audit.jsonl must exist");
        assert!(
            !audit_raw.contains("tcp-s3cr3t"),
            "TCP secret token must be redacted in audit.jsonl"
        );
        let entries: Vec<Value> = audit_raw
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).expect("Valid JSONL audit entry"))
            .collect();
        assert!(
            entries
                .iter()
                .any(|e| e["channel"] == "tcp" && e["status"] == "unauthorized")
        );
        assert!(entries.iter().any(|e| e["channel"] == "tcp"
            && e["op"] == "auth"
            && e["status"] == "ok"
            && e["args_summary"]["token"] == "[REDACTED]"));
        assert!(
            entries
                .iter()
                .any(|e| e["channel"] == "tcp" && e["op"] == "ping" && e["status"] == "ok")
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn test_tcp_weak_bounded_line_timeout_and_connection_semaphore() {
        let st = make_test_state();

        // 1. Oversized frame WITHOUT newline must fail immediately via `take()` cap without buffering unbounded bytes
        {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let st_srv = st.clone();
            let srv = tokio::spawn(async move {
                if let Ok((stream, _)) = listener.accept().await {
                    handle_tcp_connection_with_limits(
                        st_srv,
                        stream,
                        "test-peer".to_string(),
                        256,
                        std::time::Duration::from_secs(5),
                    )
                    .await;
                }
            });
            let client = TcpStream::connect(addr).await.unwrap();
            let (r, mut w) = client.into_split();
            let mut lines = BufReader::new(r).lines();
            // Send 1024 bytes with NO newline!
            let _ = w.write_all(&vec![b'A'; 1024]).await;
            let _ = w.flush().await;
            let resp_line = lines
                .next_line()
                .await
                .unwrap()
                .expect("must receive FRAME_TOO_LARGE");
            let v: Value = serde_json::from_str(&resp_line).unwrap();
            assert_eq!(v["top_defects"][0]["code"], "FRAME_TOO_LARGE");
            drop(w);
            let _ = srv.await;
        }

        // 2. Idle timeout must disconnect stalled clients cleanly
        {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let st_srv = st.clone();
            let srv = tokio::spawn(async move {
                if let Ok((stream, _)) = listener.accept().await {
                    handle_tcp_connection_with_limits(
                        st_srv,
                        stream,
                        "test-peer".to_string(),
                        4096,
                        std::time::Duration::from_millis(80),
                    )
                    .await;
                }
            });
            let client = TcpStream::connect(addr).await.unwrap();
            let (r, _w) = client.into_split();
            let mut lines = BufReader::new(r).lines();
            let resp_line = lines
                .next_line()
                .await
                .unwrap()
                .expect("must receive IDLE_TIMEOUT");
            let v: Value = serde_json::from_str(&resp_line).unwrap();
            assert_eq!(v["top_defects"][0]["code"], "IDLE_TIMEOUT");
            let _ = srv.await;
        }

        // 3. Connection Semaphore must cap concurrent sessions and emit TOO_MANY_CONNECTIONS
        {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let st_srv = st.clone();
            let srv = tokio::spawn(async move {
                let _ =
                    serve_tcp_weak_listener(st_srv, listener, 1, std::time::Duration::from_secs(5))
                        .await;
            });

            // Hold slot #1 open with an active ping
            let c1 = TcpStream::connect(addr).await.unwrap();
            let (r1, mut w1) = c1.into_split();
            let mut l1 = BufReader::new(r1).lines();
            w1.write_all(b"{\"id\":1,\"op\":\"ping\"}\n").await.unwrap();
            w1.flush().await.unwrap();
            let p1: Value = serde_json::from_str(&l1.next_line().await.unwrap().unwrap()).unwrap();
            assert_eq!(p1["ok"], true);

            // Second concurrent connection must be rejected with TOO_MANY_CONNECTIONS
            let c2 = TcpStream::connect(addr).await.unwrap();
            let (r2, _w2) = c2.into_split();
            let mut l2 = BufReader::new(r2).lines();
            let busy_line = l2
                .next_line()
                .await
                .unwrap()
                .expect("must receive TOO_MANY_CONNECTIONS");
            let v2: Value = serde_json::from_str(&busy_line).unwrap();
            assert_eq!(v2["top_defects"][0]["code"], "TOO_MANY_CONNECTIONS");

            drop(w1);
            drop(l1);
            srv.abort();
        }
    }

    #[test]
    fn test_tcp_truncation_preserves_blocking_defects_and_export_allowed() {
        // Construct a >10 KB audit_craft payload that forces the `essential` truncation fallback!
        let big_pad = "X".repeat(9600);
        let huge_audit = json!({
            "mode": "audit_craft",
            "verdict": "FAIL",
            "export_allowed": false,
            "audit_scope": "arch_edit_bounds",
            "defect_budget": {
                "blocking_count": 2,
                "advisory_count": 0,
                "summary": "结构：2 项阻断 / 0 项建议",
                "summary_ascii": "STRUCT: 2 BLOCK / 0 ADV",
                "items": []
            },
            "blocking_defects": [
                {
                    "code": "UNREACHABLE_SEALED_INTERIOR",
                    "severity": "fail",
                    "blocking": true,
                    "message": "Interior cavity cannot be reached from exterior",
                    "auto_fixable": true,
                    "fix_tool": "ouranix_fix",
                    "huge_extra": "A".repeat(1200)
                },
                {
                    "code": "FLOATING_BLOCKS",
                    "severity": "fixable",
                    "blocking": true,
                    "message": "Found 2 floating clusters",
                    "auto_fixable": true,
                    "fix_tool": "ouranix_fix"
                }
            ],
            "defects": [
                {
                    "code": "UNREACHABLE_SEALED_INTERIOR",
                    "severity": "fail",
                    "blocking": true,
                    "message": "Interior cavity cannot be reached from exterior"
                }
            ],
            "extra_huge_blob": big_pad
        });

        let env = pack_receipt_v2(
            json!(99),
            "audit_craft",
            true,
            "fail",
            "audit failed".to_string(),
            ReceiptExtras {
                data: Some(huge_audit),
                ..Default::default()
            },
        );
        let d = &env["data"];
        assert_eq!(d["truncated"], json!(true));
        assert!(d["original_chars"].as_u64().unwrap_or(0) > 8192);
        assert_eq!(d["export_allowed"], json!(false));
        assert_eq!(d["audit_scope"], json!("arch_edit_bounds"));
        let bdefs = d["blocking_defects"]
            .as_array()
            .expect("blocking_defects must survive truncation");
        assert_eq!(bdefs.len(), 2);
        assert_eq!(bdefs[0]["code"], json!("UNREACHABLE_SEALED_INTERIOR"));
        assert_eq!(bdefs[0]["auto_fixable"], json!(true));
        assert!(
            bdefs[0].get("huge_extra").is_none(),
            "Oversized subfields should be trimmed"
        );

        // Also verify `ignored_args`, `aliased_args`, and `warnings` surface at top level AND survive truncation!
        let ignored_payload = json!({
            "ok": true,
            "kind": "east_asian_roof",
            "ignored_args": ["bogus_flag", "overhang"],
            "aliased_args": { "w": "rx=8 (half of w=16)" },
            "warnings": ["Ignored unrecognized argument(s) for build_structure kind 'east_asian_roof': 'bogus_flag', 'overhang'."],
            "huge_blob": big_pad
        });
        let env_ig = pack_receipt_v2(
            json!(100),
            "build_structure",
            true,
            "pass",
            "build ok".to_string(),
            ReceiptExtras {
                data: Some(ignored_payload),
                ..Default::default()
            },
        );
        assert_eq!(env_ig["ignored_args"], json!(["bogus_flag", "overhang"]));
        assert_eq!(
            env_ig["data"]["ignored_args"],
            json!(["bogus_flag", "overhang"])
        );
        assert!(env_ig["warnings"].as_array().is_some_and(|a| !a.is_empty()));
        assert!(env_ig["aliased_args"]["w"].is_string());
    }

    #[tokio::test]
    async fn test_tcp_load_world_syncs_session_rehydrates_parts_and_atomic_audit_see() {
        let (st, tmp) = crate::server::make_test_app_state("tcp_load_sync_atomic");
        let mut sess: Option<String> = None;
        let mut last_hash: Option<String> = None;

        // 1. Create & save world `t1` with 1 named architectural part
        let r_new1 = handle_tcp_request(
            st.clone(),
            json!({ "id": 1, "op": "new_world", "args": { "name": "t1" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(r_new1["ok"], json!(true), "new_world t1: {}", r_new1);
        assert_eq!(sess.as_deref(), Some("t1"));
        let _ = handle_tcp_request(
            st.clone(),
            json!({ "id": 2, "op": "sculpt_terrain", "part_id": "site_t1", "args": { "cx": 0, "cz": 0, "rx": 18, "rz": 18, "profile": "flat", "base_y": 63 } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        let _ = handle_tcp_request(
            st.clone(),
            json!({ "id": 3, "op": "build_structure", "part_id": "hall_t1", "args": { "kind": "hall_box", "cx": 0, "y": 64, "cz": 0, "w": 11, "h": 9, "d": 11, "wall": "stone_bricks", "trim": "deepslate_bricks", "detail_level": "high" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        let r_save1 = handle_tcp_request(
            st.clone(),
            json!({ "id": 4, "op": "save_world" }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(r_save1["ok"], json!(true), "save_world t1: {}", r_save1);

        // 2. Create & save world `t2` with 2 named architectural parts + distinct block count
        let r_new2 = handle_tcp_request(
            st.clone(),
            json!({ "id": 5, "op": "new_world", "args": { "name": "t2" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(r_new2["ok"], json!(true), "new_world t2: {}", r_new2);
        assert_eq!(sess.as_deref(), Some("t2"));
        let _ = handle_tcp_request(
            st.clone(),
            json!({ "id": 6, "op": "sculpt_terrain", "part_id": "site_t2", "args": { "cx": 0, "cz": 0, "rx": 20, "rz": 20, "profile": "flat", "base_y": 63 } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        let _ = handle_tcp_request(
            st.clone(),
            json!({ "id": 7, "op": "build_structure", "part_id": "hall_t2", "args": { "kind": "hall_box", "cx": 0, "y": 64, "cz": 0, "w": 13, "h": 9, "d": 11, "wall": "bricks", "trim": "polished_deepslate", "detail_level": "high" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        let _ = handle_tcp_request(
            st.clone(),
            json!({ "id": 8, "op": "build_structure", "part_id": "roof_t2", "args": { "kind": "roof_gable", "cx": 0, "y": 73, "cz": 0, "w": 13, "d": 11, "roof": "deepslate_tiles", "wall": "bricks" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        let r_save2 = handle_tcp_request(
            st.clone(),
            json!({ "id": 9, "op": "save_world" }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(r_save2["ok"], json!(true), "save_world t2: {}", r_save2);

        // 3. Pin session back to `t1`, clear TCP ledger to simulate fresh server/reconnect,
        //    then call `load_world` with `args: { world_id: "t2" }` (exact race reproduction!).
        sess = Some("t1".to_string());
        st.tcp_part_ledger.clear_world("t2");
        let r_load2 = handle_tcp_request(
            st.clone(),
            json!({ "id": 10, "op": "load_world", "args": { "world_id": "t2" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(r_load2["ok"], json!(true), "load_world t2: {}", r_load2);
        assert_eq!(
            sess.as_deref(),
            Some("t2"),
            "load_world must immediately update session_world to t2"
        );

        // 4. VERY NEXT `status` & `parts` & `audit_see` with ZERO explicit world arg must see `t2` + rehydrated parts!
        let r_st = handle_tcp_request(
            st.clone(),
            json!({ "id": 11, "op": "status" }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(
            r_st["data"]["world_id"],
            json!("t2"),
            "status stuck on old world: {}",
            r_st
        );
        assert_eq!(r_st["data"]["active_world_id"], json!("t2"));
        assert!(
            r_st["data"]["parts_count"].as_u64().unwrap_or(0) >= 3,
            "load_world must rehydrate saved parts into tcp_part_ledger: {}",
            r_st
        );

        let r_parts = handle_tcp_request(
            st.clone(),
            json!({ "id": 12, "op": "parts" }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        let part_ids: Vec<&str> = r_parts["data"]["parts"]
            .as_array()
            .expect("parts array")
            .iter()
            .filter_map(|p| p["id"].as_str())
            .collect();
        assert!(
            part_ids.contains(&"hall_t2"),
            "missing hall_t2: {:?}",
            part_ids
        );
        assert!(
            part_ids.contains(&"roof_t2"),
            "missing roof_t2: {:?}",
            part_ids
        );

        // 5. Atomic `audit_see` binds audit + preview to ONE consistent snapshot of `t2`!
        let r_as = handle_tcp_request(
            st.clone(),
            json!({ "id": 13, "op": "audit_see", "args": { "mode": "parts_color", "width": 320, "height": 180 } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(
            r_as["data"]["world_id"],
            json!("t2"),
            "audit_see wrong world: {}",
            r_as
        );
        assert_eq!(r_as["data"]["snapshot_consistent"], json!(true));
        assert_eq!(r_as["preview"]["world_id"], json!("t2"));
        assert_eq!(
            r_as["preview"]["world_rev"], r_as["data"]["world_rev"],
            "audit and preview must share exact world_rev"
        );
        assert_eq!(
            r_as["preview"]["parts_count"], r_as["data"]["parts_count"],
            "audit and preview must share exact parts_count"
        );
        assert!(
            r_as["preview"]["legend"]
                .as_array()
                .map(|a| a.len() >= 3)
                .unwrap_or(false),
            "parts_color legend must render rehydrated parts: {}",
            r_as["preview"]
        );

        // 6. Alias `load_world(args: { id: "t1" })` switches immediately back to `t1`
        let r_load1 = handle_tcp_request(
            st.clone(),
            json!({ "id": 14, "op": "load_world", "args": { "id": "t1" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(
            r_load1["ok"],
            json!(true),
            "load_world t1 via id alias: {}",
            r_load1
        );
        assert_eq!(sess.as_deref(), Some("t1"));
        let r_st1 = handle_tcp_request(
            st.clone(),
            json!({ "id": 15, "op": "status" }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(r_st1["data"]["world_id"], json!("t1"));
        assert_eq!(r_st1["data"]["parts_count"], json!(2));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn tcp_explicit_world_id_respected_and_pipe_rolls_back_atomically() {
        let (st, tmp) = crate::server::make_test_app_state("tcp_atomic_world_id");
        let mut sess: Option<String> = Some("w_session".to_string());
        let mut last_hash: Option<String> = None;

        // 1. Explicit `args.world_id` on `palette_harmony` and `sculpt_stream` MUST target `w_explicit`, NOT `w_session`!
        let ph = handle_tcp_request(
            st.clone(),
            json!({
                "id": 1,
                "op": "palette_harmony",
                "args": { "world_id": "w_explicit", "anchor": "#8C5A3C", "harmony": "analogous" }
            }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(ph["ok"], json!(true), "palette_harmony failed: {}", ph);
        assert_eq!(
            sess.as_deref(),
            Some("w_session"),
            "args.world_id must not clobber session_world"
        );

        let st_res = handle_tcp_request(
            st.clone(),
            json!({
                "id": 2,
                "op": "sculpt_stream",
                "part_id": "brook_exp",
                "args": {
                    "world_id": "w_explicit",
                    "points": [[-6, 0], [6, 0]],
                    "water_y": 64,
                    "width": 2.0
                }
            }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(
            st_res["ok"],
            json!(true),
            "sculpt_stream failed: {}",
            st_res
        );
        let exp_blocks: usize = st
            .workflows
            .get_or_create(Some("w_explicit"), None)
            .world
            .read()
            .chunks
            .values()
            .map(|c| c.non_air)
            .sum();
        let sess_blocks: usize = st
            .workflows
            .get_or_create(Some("w_session"), None)
            .world
            .read()
            .chunks
            .values()
            .map(|c| c.non_air)
            .sum();
        assert!(
            exp_blocks > 0,
            "sculpt_stream must write to explicit world_id 'w_explicit'"
        );
        assert_eq!(
            sess_blocks, 0,
            "sculpt_stream must NOT leak writes into session_world 'w_session'"
        );

        // 2. Atomic `pipe` rolls back ALL earlier steps (voxels, world.parts, tcp_part_ledger) when step 2 fails!
        let r_pipe_fail = handle_tcp_request(
            st.clone(),
            json!({
                "id": 3,
                "op": "pipe",
                "args": {
                    "world_id": "w_atomic",
                    "steps": [
                        {
                            "op": "fill_box",
                            "part_id": "p_base",
                            "args": { "x0": -2, "y0": 64, "z0": -2, "x1": 2, "y1": 64, "z1": 2, "block": "stone_bricks" }
                        },
                        {
                            "op": "fill_box",
                            "part_id": "p_pillar",
                            "args": { "x0": 0, "y0": 65, "z0": 0, "x1": 0, "y1": 68, "z1": 0, "block": "oak_planks" }
                        },
                        {
                            "op": "sculpt_stream",
                            "part_id": "p_bad",
                            "args": { "points": [] }
                        }
                    ]
                }
            }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(r_pipe_fail["ok"], json!(false), "pipe must fail on step 2");
        assert_eq!(
            r_pipe_fail["data"]["rolled_back"],
            json!(true),
            "pipe must report rolled_back=true: {}",
            r_pipe_fail
        );
        assert!(
            r_pipe_fail["data"]["reverted_steps"].as_u64().unwrap_or(0) >= 2,
            "pipe must revert both earlier steps: {}",
            r_pipe_fail
        );
        let wf_atomic = st.workflows.get_or_create(Some("w_atomic"), None);
        let (atomic_blocks, atomic_uid, atomic_parts_len, atomic_redo_len) = {
            let w = wf_atomic.world.read();
            let nb: usize = w.chunks.values().map(|c| c.non_air).sum();
            (nb, w.uid, w.parts.len(), w.redo_stack.len())
        };
        assert_eq!(
            atomic_blocks, 0,
            "atomic pipe rollback must restore 0 blocks"
        );
        assert_eq!(
            atomic_parts_len, 0,
            "atomic pipe rollback must restore world.parts"
        );
        assert_eq!(
            atomic_redo_len, 0,
            "atomic pipe rollback must not leave aborted steps in redo_stack"
        );
        assert!(
            st.tcp_part_ledger
                .list_parts(&wf_atomic.id, atomic_uid)
                .is_empty(),
            "atomic pipe rollback must restore tcp_part_ledger"
        );

        // 3. Atomic `pipe` MUST still roll back cleanly even when `steps.len() > max_undo_depth`!
        let wf_tiny = st.workflows.get_or_create(Some("w_tiny_cap"), None);
        wf_tiny.world.write().set_max_undo_depth(2);
        let r_pipe_overflow = handle_tcp_request(
            st.clone(),
            json!({
                "id": 4,
                "op": "pipe",
                "args": {
                    "world_id": "w_tiny_cap",
                    "steps": [
                        { "op": "fill_box", "part_id": "s1", "args": { "x0": 0, "y0": 64, "z0": 0, "x1": 1, "y1": 64, "z1": 1, "block": "stone_bricks" } },
                        { "op": "fill_box", "part_id": "s2", "args": { "x0": 2, "y0": 64, "z0": 0, "x1": 3, "y1": 64, "z1": 1, "block": "stone_bricks" } },
                        { "op": "fill_box", "part_id": "s3", "args": { "x0": 4, "y0": 64, "z0": 0, "x1": 5, "y1": 64, "z1": 1, "block": "stone_bricks" } },
                        { "op": "fill_box", "part_id": "s4", "args": { "x0": 6, "y0": 64, "z0": 0, "x1": 7, "y1": 64, "z1": 1, "block": "stone_bricks" } },
                        { "op": "sculpt_stream", "part_id": "s5_fail", "args": { "points": [] } }
                    ]
                }
            }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(r_pipe_overflow["ok"], json!(false));
        assert_eq!(r_pipe_overflow["data"]["rolled_back"], json!(true));
        assert!(
            r_pipe_overflow["data"]["reverted_steps"]
                .as_u64()
                .unwrap_or(0)
                >= 4,
            "all 4 steps must revert despite max_undo_depth=2: {}",
            r_pipe_overflow
        );
        {
            let w = wf_tiny.world.read();
            let nb: usize = w.chunks.values().map(|c| c.non_air).sum();
            assert_eq!(
                nb, 0,
                "all blocks must roll back even past max_undo_depth=2"
            );
            assert_eq!(
                w.max_undo_depth, 2,
                "original max_undo_depth must be restored"
            );
            assert!(w.parts.is_empty());
        }

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn tcp_unknown_op_suggests_closest_and_returns_structured_defect() {
        let (st, tmp) = crate::server::make_test_app_state("tcp_unknown_op");
        let mut sess = None;
        let mut last_hash = None;
        let r = handle_tcp_request(
            st,
            json!({ "id": 1, "op": "fil_box", "args": {} }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(r["ok"], json!(false));
        assert_eq!(r["top_defects"][0]["code"], json!("UNKNOWN_OP"));
        assert!(
            r["top_defects"][0]["did_you_mean"].is_string(),
            "typo 'fil_box' should suggest closest op: {}",
            r
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn tcp_auth_handshake_blocks_unauthenticated_and_unlocks_on_valid_token() {
        let (st_raw, tmp) = crate::server::make_test_app_state("tcp_auth_gate");
        let mut st_owned = Arc::try_unwrap(st_raw).ok().unwrap();
        st_owned.auth_token = Some("tcp-s3cr3t-999".to_string());
        let st = Arc::new(st_owned);

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv_st = st.clone();
        let srv = tokio::spawn(async move {
            if let Ok((stream, _)) = listener.accept().await {
                handle_tcp_connection(srv_st, stream).await;
            }
        });

        let stream = TcpStream::connect(addr).await.unwrap();
        let (r, mut w) = stream.into_split();
        let mut lines = BufReader::new(r).lines();

        // 1. Unauthenticated `status` must be rejected
        w.write_all(b"{\"id\":1,\"op\":\"status\"}\n")
            .await
            .unwrap();
        let r1: Value = serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
        assert_eq!(r1["ok"], json!(false));
        assert_eq!(r1["top_defects"][0]["code"], json!("UNAUTHORIZED"));

        // 2. Wrong auth token must fail
        w.write_all(b"{\"id\":2,\"op\":\"auth\",\"token\":\"wrong\"}\n")
            .await
            .unwrap();
        let r2: Value = serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
        assert_eq!(r2["ok"], json!(false));

        // 3. Correct auth token unlocks session
        w.write_all(b"{\"id\":3,\"op\":\"auth\",\"token\":\"tcp-s3cr3t-999\"}\n")
            .await
            .unwrap();
        let r3: Value = serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
        assert_eq!(r3["ok"], json!(true));

        // 4. Subsequent `status` succeeds
        w.write_all(b"{\"id\":4,\"op\":\"status\"}\n")
            .await
            .unwrap();
        let r4: Value = serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
        assert_eq!(r4["ok"], json!(true));

        drop(w);
        drop(lines);
        srv.abort();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn tcp_malformed_json_line_returns_error_without_dropping_connection() {
        let (st, tmp) = crate::server::make_test_app_state("tcp_malformed_json");
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv_st = st.clone();
        let srv = tokio::spawn(async move {
            if let Ok((stream, _)) = listener.accept().await {
                handle_tcp_connection(srv_st, stream).await;
            }
        });

        let stream = TcpStream::connect(addr).await.unwrap();
        let (r, mut w) = stream.into_split();
        let mut lines = BufReader::new(r).lines();

        w.write_all(b"{not valid json\n").await.unwrap();
        let bad: Value = serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
        assert_eq!(bad["ok"], json!(false));

        // Connection stays alive for the next valid ping
        w.write_all(b"{\"id\":2,\"op\":\"ping\"}\n").await.unwrap();
        let ok: Value = serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
        assert_eq!(ok["ok"], json!(true));

        drop(w);
        drop(lines);
        srv.abort();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn tcp_dispatch_geometry_set_replace_and_inspect_commands() {
        let (st, tmp) = crate::server::make_test_app_state("tcp_geom_dispatch");
        let mut sess = Some("geom_w".to_string());
        let mut last_hash = None;

        let r_fill = handle_tcp_request(
            st.clone(),
            json!({ "id": 1, "op": "fill_box", "part_id": "pad", "args": { "x0": 0, "y0": 64, "z0": 0, "x1": 3, "y1": 64, "z1": 3, "block": "stone_bricks" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(r_fill["ok"], json!(true));

        let r_set = handle_tcp_request(
            st.clone(),
            json!({ "id": 2, "op": "set_blocks", "part_id": "trim", "args": { "blocks": [{"x": 0, "y": 65, "z": 0, "block": "oak_planks"}] } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(r_set["ok"], json!(true));

        let r_rep = handle_tcp_request(
            st.clone(),
            json!({ "id": 3, "op": "replace_blocks", "args": { "x0": 0, "y0": 64, "z0": 0, "x1": 3, "y1": 64, "z1": 3, "from": "stone_bricks", "to": "deepslate_bricks" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(r_rep["ok"], json!(true));

        let r_insp = handle_tcp_request(
            st.clone(),
            json!({ "id": 4, "op": "inspect_region", "args": { "x0": 0, "y0": 64, "z0": 0, "x1": 3, "y1": 65, "z1": 3, "mode": "stats" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(r_insp["ok"], json!(true));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn tcp_dispatch_roof_vault_and_curve_commands() {
        let (st, tmp) = crate::server::make_test_app_state("tcp_arch_dispatch");
        let mut sess = Some("arch_w".to_string());
        let mut last_hash = None;

        let r_hall = handle_tcp_request(
            st.clone(),
            json!({ "id": 1, "op": "build_structure", "part_id": "hall", "args": { "kind": "hall_box", "cx": 0, "y": 64, "cz": 0, "w": 9, "h": 5, "d": 7 } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(r_hall["ok"], json!(true));

        let r_roof = handle_tcp_request(
            st.clone(),
            json!({ "id": 2, "op": "build_structure", "part_id": "roof", "args": { "kind": "parametric_roof", "cx": 0, "y": "@hall.top_y", "cz": 0, "w": 11, "d": 9, "h": 4, "roof_block": "deepslate_tile_stairs", "gable_block": "spruce_planks" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(
            r_roof["ok"],
            json!(true),
            "parametric_roof failed: {}",
            r_roof
        );

        let r_curve = handle_tcp_request(
            st.clone(),
            json!({ "id": 3, "op": "sculpt_curve", "part_id": "arch_rib", "args": { "points": [[-4, 64, 8], [0, 68, 8], [4, 64, 8]], "radius": 0.6, "block": "stone_bricks" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(
            r_curve["ok"],
            json!(true),
            "sculpt_curve failed: {}",
            r_curve
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn tcp_region_lock_blocks_foreign_agent_writes() {
        let (st, tmp) = crate::server::make_test_app_state("tcp_region_lock");
        let mut sess = Some("lock_w".to_string());
        let mut last_hash = None;

        let claim = handle_tcp_request(
            st.clone(),
            json!({ "id": 1, "op": "claim_region", "args": { "agent_id": "agent_a", "x0": -10, "z0": -10, "x1": 10, "z1": 10, "note": "west wing" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(claim["ok"], json!(true), "claim_region failed: {}", claim);

        // Foreign agent_b attempting to write inside [-10..10] MUST be refused
        let blocked = handle_tcp_request(
            st.clone(),
            json!({ "id": 2, "op": "fill_box", "part_id": "intruder", "args": { "agent_id": "agent_b", "x0": 0, "y0": 64, "z0": 0, "x1": 2, "y1": 65, "z1": 2, "block": "stone" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(
            blocked["ok"],
            json!(false),
            "foreign agent must be blocked by region lock: {}",
            blocked
        );

        // Owning agent_a succeeds cleanly
        let allowed = handle_tcp_request(
            st.clone(),
            json!({ "id": 3, "op": "fill_box", "part_id": "owner_pad", "args": { "agent_id": "agent_a", "x0": 0, "y0": 64, "z0": 0, "x1": 2, "y1": 64, "z1": 2, "block": "stone_bricks" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(
            allowed["ok"],
            json!(true),
            "owner must succeed: {}",
            allowed
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn tcp_craft_gate_blocks_all_four_export_formats_on_defects() {
        let (st, tmp) = crate::server::make_test_app_state("tcp_gate_all_exports");
        let mut sess = Some("defective_w".to_string());
        let mut last_hash = None;

        // Build a ground pad plus a glaring floating cluster (blocking FLOATING_BLOCKS defect)
        let _ = handle_tcp_request(
            st.clone(),
            json!({ "id": 1, "op": "fill_box", "part_id": "ground", "args": { "x0": -4, "y0": 63, "z0": -4, "x1": 4, "y1": 63, "z1": 4, "block": "grass_block" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        let _ = handle_tcp_request(
            st.clone(),
            json!({ "id": 2, "op": "fill_box", "part_id": "floater", "args": { "x0": 0, "y0": 80, "z0": 0, "x1": 2, "y1": 81, "z1": 2, "block": "stone_bricks" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;

        for (idx, exp_op) in [
            "export_litematic",
            "export_schem",
            "export_schematic",
            "export_world",
        ]
        .iter()
        .enumerate()
        {
            let r = handle_tcp_request(
                st.clone(),
                json!({ "id": 10 + idx, "op": exp_op, "args": { "name": "blocked_try" } }),
                &mut sess,
                &mut last_hash,
            )
            .await;
            assert_eq!(
                r["ok"],
                json!(false),
                "{exp_op} MUST be blocked by Craft Gate on floating cluster: {}",
                r
            );
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn tcp_anchor_refs_resolve_and_fail_loud_on_missing_part() {
        let (st, tmp) = crate::server::make_test_app_state("tcp_anchors");
        let mut sess = Some("anchor_w".to_string());
        let mut last_hash = None;

        let r1 = handle_tcp_request(
            st.clone(),
            json!({ "id": 1, "op": "fill_box", "part_id": "plinth", "args": { "x0": -3, "y0": 64, "z0": -3, "x1": 3, "y1": 66, "z1": 3, "block": "stone_bricks" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(r1["ok"], json!(true));

        let r2 = handle_tcp_request(
            st.clone(),
            json!({ "id": 2, "op": "fill_box", "part_id": "column", "args": { "x0": "@plinth.west_x", "y0": "@plinth.top_y", "z0": "@plinth.north_z", "x1": "@plinth.west_x", "y1": 70, "z1": "@plinth.north_z", "block": "spruce_log" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(r2["ok"], json!(true), "anchor expression failed: {}", r2);

        // Missing part anchor must fail loud
        let r_bad = handle_tcp_request(
            st.clone(),
            json!({ "id": 3, "op": "fill_box", "part_id": "bad", "args": { "x0": 0, "y0": "@nonexistent.top_y", "z0": 0, "x1": 1, "y1": 70, "z1": 1, "block": "stone" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(
            r_bad["ok"],
            json!(false),
            "unresolved @anchor must fail: {}",
            r_bad
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn tcp_txn_mark_and_txn_revert_restore_voxels_and_reject_unknown_mark() {
        let (st, tmp) = crate::server::make_test_app_state("tcp_txn_mark");
        let mut sess = Some("txn_w".to_string());
        let mut last_hash = None;

        let _ = handle_tcp_request(
            st.clone(),
            json!({ "id": 1, "op": "fill_box", "part_id": "base", "args": { "x0": 0, "y0": 64, "z0": 0, "x1": 1, "y1": 64, "z1": 1, "block": "stone_bricks" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        let mk = handle_tcp_request(
            st.clone(),
            json!({ "id": 2, "op": "txn_mark", "args": { "label": "after_base" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(mk["ok"], json!(true));

        let _ = handle_tcp_request(
            st.clone(),
            json!({ "id": 3, "op": "fill_box", "part_id": "extra", "args": { "x0": 5, "y0": 64, "z0": 5, "x1": 6, "y1": 66, "z1": 6, "block": "gold_block" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        let rev = handle_tcp_request(
            st.clone(),
            json!({ "id": 4, "op": "txn_revert", "args": { "label": "after_base" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(rev["ok"], json!(true));
        let wf = st.workflows.get_or_create(Some("txn_w"), None);
        assert_eq!(wf.world.read().get_id(5, 64, 5), 0);
        assert_ne!(wf.world.read().get_id(0, 64, 0), 0);

        let rev_bad = handle_tcp_request(
            st.clone(),
            json!({ "id": 5, "op": "txn_revert", "args": { "label": "missing_mark" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(rev_bad["ok"], json!(false));
        assert_eq!(rev_bad["top_defects"][0]["code"], json!("UNKNOWN_MARK"));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn tcp_catalog_refspec_and_resolve_world_shorthands_dispatch() {
        let (st, tmp) = crate::server::make_test_app_state("tcp_shorthands");
        let mut sess = Some("short_w".to_string());
        let mut last_hash = None;

        let cat = handle_tcp_request(
            st.clone(),
            json!({ "id": 1, "op": "catalog" }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(cat["ok"], json!(true));
        assert!(cat["data"]["tcp_super_ops"].is_array());

        let rs_set = handle_tcp_request(
            st.clone(),
            json!({ "id": 2, "op": "set_refspec", "args": { "bays": 5, "declared_pose": "front" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(rs_set["ok"], json!(true), "set_refspec failed: {}", rs_set);

        let rs_get = handle_tcp_request(
            st.clone(),
            json!({ "id": 3, "op": "get_refspec" }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(rs_get["ok"], json!(true), "get_refspec failed: {}", rs_get);

        let rw = handle_tcp_request(
            st.clone(),
            json!({ "id": 4, "op": "resolve_world", "args": {} }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(rw["ok"], json!(true), "resolve_world failed: {}", rw);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn tcp_soften_edges_and_measure_parts_dispatch() {
        let (st, tmp) = crate::server::make_test_app_state("tcp_soften_measure");
        let mut sess = Some("sm_w".to_string());
        let mut last_hash = None;

        let _ = handle_tcp_request(
            st.clone(),
            json!({ "id": 1, "op": "fill_box", "part_id": "a", "args": { "x0": 0, "y0": 64, "z0": 0, "x1": 4, "y1": 64, "z1": 4, "block": "grass_block" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        let _ = handle_tcp_request(
            st.clone(),
            json!({ "id": 2, "op": "fill_box", "part_id": "b", "args": { "x0": 6, "y0": 64, "z0": 0, "x1": 8, "y1": 66, "z1": 4, "block": "stone_bricks" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;

        let mp = handle_tcp_request(
            st.clone(),
            json!({ "id": 3, "op": "measure_parts", "args": { "a": "a", "b": "b" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(mp["ok"], json!(true), "measure_parts failed: {}", mp);

        let se = handle_tcp_request(
            st.clone(),
            json!({ "id": 4, "op": "soften_edges", "args": { "x0": 0, "y0": 64, "z0": 0, "x1": 4, "y1": 64, "z1": 4, "block": "moss_block" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(se["ok"], json!(true), "soften_edges failed: {}", se);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
