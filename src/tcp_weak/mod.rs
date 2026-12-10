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

mod catalog;
mod dispatch;
mod pipe_tx;
mod receipt;
mod sculpt;
#[cfg(test)]
mod tests;

use catalog::*;
pub(crate) use catalog::{TcpSeeReq, render_tcp_see_from_snapshot};
pub use dispatch::handle_tcp_request;
use pipe_tx::*;
use receipt::*;
use sculpt::*;
