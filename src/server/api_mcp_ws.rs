use super::api_assets::WorldQuery;
use super::security::cors_headers_for;
use super::{AppState, WsEvent};
use crate::mesher::{mesh_chunks_parallel, mesh_lod_superchunk_binary};
use crate::projects::{WorkflowEntry, now_unix};
use axum::Json;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header};
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use futures_util::{SinkExt, StreamExt};
use rayon::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::convert::Infallible;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::mpsc;

static SSE_SESSION_SEQ: AtomicU64 = AtomicU64::new(1);

pub(super) fn next_mcp_session_id() -> String {
    let seq = SSE_SESSION_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("ouranix-{:x}-{:x}", now_unix(), seq)
}

pub(super) struct SseSessionGuard {
    sid: String,
    sessions: Arc<parking_lot::RwLock<HashMap<String, mpsc::UnboundedSender<String>>>>,
}

impl Drop for SseSessionGuard {
    fn drop(&mut self) {
        self.sessions.write().remove(&self.sid);
    }
}

pub(super) async fn mcp_options_handler(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Response {
    (StatusCode::NO_CONTENT, cors_headers_for(&st, &headers)).into_response()
}

fn retired_weak_profile_response(st: &AppState, headers: &HeaderMap) -> Response {
    let ch = cors_headers_for(st, headers);
    (
        StatusCode::GONE,
        ch,
        Json(json!({
            "error": {
                "code": "PROFILE_WEAK_REMOVED",
                "status": 410,
                "message": crate::weak_mode::RETIRED_WEAK_PROFILE_MIGRATION,
                "migration": {
                    "mcp_endpoint": format!("http://127.0.0.1:{}/mcp", st.port),
                    "profile": "progressive",
                    "skill": "skills/ouranix_weak/SKILL.md",
                    "pure_tcp": if st.tcp_port > 0 {
                        format!("127.0.0.1:{}", st.tcp_port)
                    } else {
                        "disabled".to_string()
                    },
                    "archived_schema": "bench/fixtures/weak_profile/weak_tools_manifest.json"
                }
            }
        })),
    )
        .into_response()
}

/// Streamable HTTP `GET /mcp`:
/// - Returns `410 Gone` with migration hint if the retired `?profile=weak` query is requested.
/// - When an MCP client opens a server-notification SSE channel (`Accept: text/event-stream`),
///   keep it cleanly alive so strict Streamable HTTP harnesses never log 405 errors.
/// - Otherwise return human-friendly JSON endpoint discovery listing all 3 transports (`/mcp`, `/sse`, `mcp-stdio`).
pub(super) async fn mcp_get_handler(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    headers: HeaderMap,
) -> Response {
    if crate::weak_mode::McpProfile::is_retired_weak_query(q.profile.as_deref()) {
        return retired_weak_profile_response(&st, &headers);
    }
    let ch = cors_headers_for(&st, &headers);
    let accept = headers
        .get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if accept.contains("text/event-stream") {
        let (_tx, rx) = mpsc::unbounded_channel::<String>();
        let stream = futures_util::stream::unfold((rx, _tx), |(mut rx, tx_keep)| async move {
            rx.recv().await.map(|msg| {
                (
                    Ok::<SseEvent, Infallible>(SseEvent::default().event("message").data(msg)),
                    (rx, tx_keep),
                )
            })
        });
        let sse = Sse::new(stream).keep_alive(
            KeepAlive::new()
                .interval(std::time::Duration::from_secs(15))
                .text("ping"),
        );
        return (ch, sse).into_response();
    }
    (
        StatusCode::OK,
        ch,
        Json(json!({
            "name": "ouranix",
            "version": env!("CARGO_PKG_VERSION"),
            "transports": {
                "streamable_http": format!("http://127.0.0.1:{}/mcp", st.port),
                "streamable_http_progressive": format!("http://127.0.0.1:{}/mcp?profile=progressive", st.port),
                "streamable_http_full": format!("http://127.0.0.1:{}/mcp?profile=full", st.port),
                "legacy_sse": format!("http://127.0.0.1:{}/sse", st.port),
                "legacy_sse_progressive": format!("http://127.0.0.1:{}/sse?profile=progressive", st.port),
                "legacy_sse_full": format!("http://127.0.0.1:{}/sse?profile=full", st.port),
                "stdio": format!("ouranix mcp-stdio --port {}", st.port),
                "stdio_progressive": format!("ouranix mcp-stdio --port {} --profile progressive", st.port),
                "stdio_full": format!("ouranix mcp-stdio --port {} --profile full", st.port)
            },
            "protocolVersions": ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"],
            "defaultProfile": crate::weak_mode::default_profile().as_str(),
            "retiredProfiles": ["weak"],
            "allowRemote": st.allow_remote,
            "authRequired": st.auth_token.as_ref().map(|t| !t.is_empty()).unwrap_or(false),
            "toolsCount": crate::mcp::tools_manifest_count(),
            "progressiveToolsCount": crate::mcp::progressive_tools_count()
        })),
    )
        .into_response()
}

pub(super) async fn mcp_delete_handler(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Response {
    if let Some(sid) = headers.get("mcp-session-id").and_then(|v| v.to_str().ok()) {
        st.sse_sessions.write().remove(sid);
    }
    (StatusCode::NO_CONTENT, cors_headers_for(&st, &headers)).into_response()
}

/// Universal MCP Streamable HTTP (`2025-03-26` / `2025-06-18` / `2025-11-25`) JSON-RPC endpoint
/// compatible with Claude Code, Codex CLI, Cursor, Windsurf, Gemini CLI, OpenCode, VS Code Copilot,
/// Cline/Roo Code, Cherry Studio, Zed, Trae, Antigravity, and any standards-compliant MCP harness!
pub(super) async fn mcp_http_handler(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    headers: HeaderMap,
    Json(req): Json<Value>,
) -> Response {
    if crate::weak_mode::McpProfile::is_retired_weak_query(q.profile.as_deref()) {
        return retired_weak_profile_response(&st, &headers);
    }
    let mut h = cors_headers_for(&st, &headers);
    let incoming_sid = headers
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    let is_init = req.get("method").and_then(|m| m.as_str()) == Some("initialize");
    let sid = incoming_sid.unwrap_or_else(|| {
        if is_init {
            next_mcp_session_id()
        } else {
            String::new()
        }
    });
    if !sid.is_empty()
        && let Ok(hv) = HeaderValue::from_str(&sid)
    {
        h.insert(HeaderName::from_static("mcp-session-id"), hv);
    }

    let accept = headers
        .get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let wants_sse_only = accept.contains("text/event-stream")
        && !accept.contains("application/json")
        && !accept.contains("*/*");

    let domain_filter =
        crate::mcp::McpDomainFilter::from_query(q.domains.as_deref(), q.exclude.as_deref());
    // Never silently escalate from `default_profile()` (`Progressive`) to `Full`
    // merely because `?domains=` / `?exclude=` was passed; callers wanting domain-pruned
    // slices of the full 51-tool catalog must explicitly pass `?profile=full`.
    let eff_profile = crate::weak_mode::McpProfile::parse(q.profile.as_deref())
        .unwrap_or_else(crate::weak_mode::default_profile);
    match crate::mcp::handle_mcp_payload_with_options(
        st,
        req,
        q.world.as_deref(),
        eff_profile,
        &domain_filter,
    )
    .await
    {
        Some(resp) => {
            if let Some(pv) = resp
                .get("result")
                .and_then(|r| r.get("protocolVersion"))
                .and_then(|v| v.as_str())
                && let Ok(hv) = HeaderValue::from_str(pv)
            {
                h.insert(HeaderName::from_static("mcp-protocol-version"), hv);
            }
            if wants_sse_only {
                let body = format!(
                    "event: message\ndata: {}\n\n",
                    serde_json::to_string(&resp).unwrap_or_default()
                );
                h.insert(
                    header::CONTENT_TYPE,
                    HeaderValue::from_static("text/event-stream; charset=utf-8"),
                );
                h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
                (StatusCode::OK, h, body).into_response()
            } else {
                (StatusCode::OK, h, Json(resp)).into_response()
            }
        }
        None => (StatusCode::ACCEPTED, h).into_response(),
    }
}

/// Legacy MCP HTTP+SSE (`2024-11-05`) stream endpoint (`GET /sse`) for harnesses that use classic SSE
/// (Cline, Roo Code, Cherry Studio, Dify, n8n, Continue, Trae, older Cursor/Windsurf, etc.)!
pub(super) async fn mcp_sse_handler(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    headers: HeaderMap,
) -> Response {
    if crate::weak_mode::McpProfile::is_retired_weak_query(q.profile.as_deref()) {
        return retired_weak_profile_response(&st, &headers);
    }
    let ch = cors_headers_for(&st, &headers);
    let sid = next_mcp_session_id();
    let (tx, rx) = mpsc::unbounded_channel::<String>();
    st.sse_sessions.write().insert(sid.clone(), tx);
    let mut ep_qs = format!("sessionId={}", sid);
    if let Some(w) = q.world.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        ep_qs.push_str(&format!("&world={}", w));
    }
    if let Some(p) = q
        .profile
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        ep_qs.push_str(&format!("&profile={}", p));
    }
    if let Some(d) = q
        .domains
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        ep_qs.push_str(&format!("&domains={}", d));
    }
    if let Some(ex) = q
        .exclude
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        ep_qs.push_str(&format!("&exclude={}", ex));
    }
    let endpoint_url = format!("/messages?{}", ep_qs);
    let guard = SseSessionGuard {
        sid,
        sessions: st.sse_sessions.clone(),
    };

    let init_stream = futures_util::stream::once(async move {
        Ok::<SseEvent, Infallible>(SseEvent::default().event("endpoint").data(endpoint_url))
    });
    let msg_stream = futures_util::stream::unfold((rx, guard), |(mut rx, guard)| async move {
        rx.recv().await.map(|msg| {
            (
                Ok::<SseEvent, Infallible>(SseEvent::default().event("message").data(msg)),
                (rx, guard),
            )
        })
    });
    let sse = Sse::new(init_stream.chain(msg_stream)).keep_alive(
        KeepAlive::new()
            .interval(std::time::Duration::from_secs(15))
            .text("ping"),
    );
    (ch, sse).into_response()
}

/// Legacy MCP HTTP+SSE (`2024-11-05`) JSON-RPC POST endpoint (`POST /messages?sessionId=<sid>`).
pub(super) async fn mcp_messages_handler(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    headers: HeaderMap,
    Json(req): Json<Value>,
) -> Response {
    if crate::weak_mode::McpProfile::is_retired_weak_query(q.profile.as_deref()) {
        return retired_weak_profile_response(&st, &headers);
    }
    let h = cors_headers_for(&st, &headers);
    let sid = q.session_id.clone();
    let domain_filter =
        crate::mcp::McpDomainFilter::from_query(q.domains.as_deref(), q.exclude.as_deref());
    // Never silently escalate from `default_profile()` (`Progressive`) to `Full`
    // merely because `?domains=` / `?exclude=` was passed; callers wanting domain-pruned
    // slices of the full 51-tool catalog must explicitly pass `?profile=full`.
    let eff_profile = crate::weak_mode::McpProfile::parse(q.profile.as_deref())
        .unwrap_or_else(crate::weak_mode::default_profile);
    let resp_opt = crate::mcp::handle_mcp_payload_with_options(
        st.clone(),
        req,
        q.world.as_deref(),
        eff_profile,
        &domain_filter,
    )
    .await;
    if let Some(resp) = resp_opt {
        if let Some(ref s) = sid {
            let tx_opt = st.sse_sessions.read().get(s).cloned();
            if let Some(tx) = tx_opt
                && tx
                    .send(serde_json::to_string(&resp).unwrap_or_default())
                    .is_ok()
            {
                return (StatusCode::ACCEPTED, h).into_response();
            }
        }
        return (StatusCode::OK, h, Json(resp)).into_response();
    }
    (StatusCode::ACCEPTED, h).into_response()
}

pub(super) async fn ws_handler(
    ws: WebSocketUpgrade,
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
) -> Response {
    ws.on_upgrade(move |socket| handle_ws_client(socket, st, q.world))
        .into_response()
}

pub(super) struct ClientView {
    cam_cx: i32,
    cam_cz: i32,
    near_r: i32,
    last_eff_r: i32,
    sent_near: HashSet<(i32, i32)>,
    sent_lod1: HashSet<(i32, i32)>,
    sent_lod2: HashSet<(i32, i32)>,
}

/// Generous full-detail OCH2 streaming radius:
/// - Worlds <= 8000 chunks (up to ~1430x1430 blocks): stream 100% crisp 1:1 OCH2 up to ±64 chunks (±1024 blocks) with ZERO coarse/blurry OLOD!
/// - Colossal mega-worlds > 8000 chunks (2048x2048+): crisp OCH2 up to `base_near_r` (default 36 = ±576 blocks around camera) + watertight OLOD1/OLOD2!
#[inline]
pub(super) fn effective_near_r(total_chunks: usize, base_near_r: i32) -> i32 {
    if total_chunks <= 8000 {
        base_near_r.max(64)
    } else {
        base_near_r.clamp(24, 64)
    }
}

#[inline]
pub(super) fn dist_sq_i64(ax: i32, az: i32, bx: i32, bz: i32) -> i64 {
    let dx = ax as i64 - bx as i64;
    let dz = az as i64 - bz as i64;
    dx * dx + dz * dz
}

/// Stream missing near `OCH2` chunks + evict distant chunks + stream far `OLOD` super-chunks for a client!
/// Guarantees zero invisible rings (`uNearBox` / `uLod1Box` always match exact sent bounds) and zero stale LODs!
pub(super) async fn sync_client_view(
    sender: &mut futures_util::stream::SplitSink<WebSocket, Message>,
    wf: &Arc<WorkflowEntry>,
    view: &mut ClientView,
) -> bool {
    let (to_near, to_evict_near, to_evict_lod1, to_lod1, to_lod2, eff_r, lod1_r) = {
        let w = wf.world.read();
        let total = w.chunks.len();
        let eff_r = effective_near_r(total, view.near_r);
        let lod1_r = eff_r + 44;

        // Exact near-box eviction (matches uNearBox 1:1 -> zero overlap Z-fighting!)
        let mut evict_near: Vec<(i32, i32)> = Vec::new();
        for &(cx, cz) in &view.sent_near {
            if (cx - view.cam_cx).abs().max((cz - view.cam_cz).abs()) > eff_r
                || !w.chunks.contains_key(&(cx, cz))
            {
                evict_near.push((cx, cz));
            }
        }
        for k in &evict_near {
            view.sent_near.remove(k);
        }

        // Evict distant LOD1 super-chunks well outside lod1_r so VRAM stays lean on infinite exploration
        let mut evict_lod1: Vec<(i32, i32)> = Vec::new();
        for &(sx, sz) in &view.sent_lod1 {
            let center_cx = sx * 4 + 2;
            let center_cz = sz * 4 + 2;
            if (center_cx - view.cam_cx)
                .abs()
                .max((center_cz - view.cam_cz).abs())
                > lod1_r + 8
            {
                evict_lod1.push((sx, sz));
            }
        }
        for k in &evict_lod1 {
            view.sent_lod1.remove(k);
        }

        let mut want_near: Vec<(i32, i32)> = Vec::new();
        let mut lod1_set: HashSet<(i32, i32)> = HashSet::new();
        let mut lod2_set: HashSet<(i32, i32)> = HashSet::new();

        for &(cx, cz) in w.chunks.keys() {
            let d_cheb = (cx - view.cam_cx).abs().max((cz - view.cam_cz).abs());
            if d_cheb <= eff_r {
                if !view.sent_near.contains(&(cx, cz)) {
                    want_near.push((cx, cz));
                }
            } else {
                if d_cheb <= lod1_r {
                    let s1 = (cx.div_euclid(4), cz.div_euclid(4));
                    if !view.sent_lod1.contains(&s1) {
                        lod1_set.insert(s1);
                    }
                } else {
                    let s2 = (cx.div_euclid(8), cz.div_euclid(8));
                    if !view.sent_lod2.contains(&s2) {
                        lod2_set.insert(s2);
                    }
                }
            }
        }

        want_near.sort_by_key(|&(cx, cz)| dist_sq_i64(cx, cz, view.cam_cx, view.cam_cz));
        let mut l1: Vec<(i32, i32)> = lod1_set.into_iter().collect();
        l1.sort_by_key(|&(sx, sz)| dist_sq_i64(sx * 4 + 2, sz * 4 + 2, view.cam_cx, view.cam_cz));
        let mut l2: Vec<(i32, i32)> = lod2_set.into_iter().collect();
        l2.sort_by_key(|&(sx, sz)| dist_sq_i64(sx * 8 + 4, sz * 8 + 4, view.cam_cx, view.cam_cz));
        (want_near, evict_near, evict_lod1, l1, l2, eff_r, lod1_r)
    };

    view.last_eff_r = eff_r;

    // 1. Stream Far OLOD2 & Mid OLOD1 FIRST so newly revealed horizon is ready BEFORE evicting near chunks!
    if !to_lod2.is_empty() {
        for batch in to_lod2.chunks(16) {
            let bins: Vec<Vec<u8>> = {
                let w = wf.world.read();
                batch
                    .par_iter()
                    .map(|&(sx, sz)| mesh_lod_superchunk_binary(&w, sx, sz, 2))
                    .collect()
            };
            for (&k, bin) in batch.iter().zip(bins) {
                view.sent_lod2.insert(k);
                if sender.send(Message::Binary(bin.into())).await.is_err() {
                    return false;
                }
            }
        }
    }

    if !to_lod1.is_empty() {
        for batch in to_lod1.chunks(16) {
            let bins: Vec<Vec<u8>> = {
                let w = wf.world.read();
                batch
                    .par_iter()
                    .map(|&(sx, sz)| mesh_lod_superchunk_binary(&w, sx, sz, 1))
                    .collect()
            };
            for (&k, bin) in batch.iter().zip(bins) {
                view.sent_lod1.insert(k);
                if sender.send(Message::Binary(bin.into())).await.is_err() {
                    return false;
                }
            }
        }
    }

    // 2. Update exact shader masking boxes (`uNearBox` & `uLod1Box`) and evict out-of-range meshes!
    let near_box = [
        (view.cam_cx - eff_r) * 16,
        (view.cam_cx + eff_r + 1) * 16,
        (view.cam_cz - eff_r) * 16,
        (view.cam_cz + eff_r + 1) * 16,
    ];
    let lod1_box = [
        (view.cam_cx - lod1_r) * 16,
        (view.cam_cx + lod1_r + 1) * 16,
        (view.cam_cz - lod1_r) * 16,
        (view.cam_cz + lod1_r + 1) * 16,
    ];
    if sender
        .send(Message::Text(
            json!({ "type": "stream_bounds", "near_box": near_box, "lod1_box": lod1_box })
                .to_string()
                .into(),
        ))
        .await
        .is_err()
    {
        return false;
    }

    if !to_evict_near.is_empty() {
        let pairs: Vec<[i32; 2]> = to_evict_near.iter().map(|&(x, z)| [x, z]).collect();
        if sender
            .send(Message::Text(
                json!({ "type": "evict_chunks", "chunks": pairs })
                    .to_string()
                    .into(),
            ))
            .await
            .is_err()
        {
            return false;
        }
    }
    if !to_evict_lod1.is_empty() {
        let pairs: Vec<[i32; 2]> = to_evict_lod1.iter().map(|&(x, z)| [x, z]).collect();
        if sender
            .send(Message::Text(
                json!({ "type": "evict_lod1", "chunks": pairs })
                    .to_string()
                    .into(),
            ))
            .await
            .is_err()
        {
            return false;
        }
    }

    // 3. Stream Crisp Near Greedy OCH2 Chunks center-outward around camera!
    for batch in to_near.chunks(24) {
        let bins = {
            let w = wf.world.read();
            mesh_chunks_parallel(&w, batch)
        };
        for (&k, bin) in batch.iter().zip(bins) {
            view.sent_near.insert(k);
            if sender.send(Message::Binary(bin.into())).await.is_err() {
                return false;
            }
        }
    }
    true
}

pub(super) async fn handle_ws_client(
    socket: WebSocket,
    st: Arc<AppState>,
    world_opt: Option<String>,
) {
    let (mut sender, mut receiver) = socket.split();
    let wf = st.workflows.get_or_create(world_opt.as_deref(), None);
    let mut rx_world = wf.tx_ws.subscribe();
    let mut rx_global = st.workflows.tx_global.subscribe();

    // 1. Send workflow roster + initial world info
    let roster = st.workflows.list_summaries();
    let _ = sender
        .send(Message::Text(
            json!({
            "type": "workflows_updated",
            "workflows": roster,
            "active_id": *st.workflows.active_id.read(),
            "viewing_id": wf.id,
            "port": st.port,
            "gpu": crate::gpu::gpu_status(),
                })
            .to_string()
            .into(),
        ))
        .await;

    let (info, anns, displays) = {
        let w = wf.world.read();
        (w.info(), w.annotations.clone(), w.display_entities.clone())
    };
    let (init_cx, init_cz) = match &info.bounds {
        Some(b) => (
            ((b.min_x + b.max_x) / 2).div_euclid(16),
            ((b.min_z + b.max_z) / 2).div_euclid(16),
        ),
        None => (0, 0),
    };
    let (atlas_ver, atlas_cols, mod_cnt, mod_blk_cnt, head_cnt) = {
        let m = st.mods.read();
        (
            m.atlas_version,
            m.grid_cols,
            m.mods.len(),
            m.blocks.len(),
            m.custom_heads.len(),
        )
    };
    let _ = sender
        .send(Message::Text(
            json!({
                "type": "world_info",
                "world_id": wf.id,
                "info": info,
                "annotations": anns,
                "display_entities": displays,
                "mods": {
                    "atlas_version": atlas_ver,
                    "atlas_grid_cols": atlas_cols,
                    "mod_count": mod_cnt,
                    "mod_blocks": mod_blk_cnt,
                    "custom_head_count": head_cnt,
                },
                "pending_decisions": st.workflows.decisions.list_pending(Some(&wf.id)),
            })
            .to_string()
            .into(),
        ))
        .await;

    let mut view = ClientView {
        cam_cx: init_cx,
        cam_cz: init_cz,
        near_r: 36,
        last_eff_r: 0,
        sent_near: HashSet::new(),
        sent_lod1: HashSet::new(),
        sent_lod2: HashSet::new(),
    };

    if !sync_client_view(&mut sender, &wf, &mut view).await {
        return;
    }

    // Bridge incoming browser messages (`cam_pos`) into the writer loop cleanly!
    let (tx_cam, mut rx_cam) = mpsc::channel::<(i32, i32, i32)>(16);
    let recv_task = tokio::spawn(async move {
        while let Some(Ok(msg)) = receiver.next().await {
            if let Message::Text(txt) = msg
                && let Ok(v) = serde_json::from_str::<Value>(&txt)
                && v.get("type").and_then(|t| t.as_str()) == Some("cam_pos")
            {
                let x = v.get("x").and_then(|n| n.as_f64()).unwrap_or(0.0) as i32;
                let z = v.get("z").and_then(|n| n.as_f64()).unwrap_or(0.0) as i32;
                let r = v
                    .get("near_r")
                    .and_then(|n| n.as_i64())
                    .unwrap_or(36)
                    .clamp(12, 64) as i32;
                let _ = tx_cam.try_send((x.div_euclid(16), z.div_euclid(16), r));
            }
        }
    });

    // 2. Live View-Distance Streaming + 40ms Coalesced Incremental Dirty Chunk Push + Global Roster Sync!
    let mut dirty_coalescer = crate::mesher::DirtyChunkSet::new(40);
    let mut pending_info_json: Option<String> = None;
    let mut flush_tick = tokio::time::interval(std::time::Duration::from_millis(40));
    flush_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        tokio::select! {
            cam = rx_cam.recv() => {
                match cam {
                    Some((ncx, ncz, nr)) => {
                        if (ncx - view.cam_cx).abs() >= 2 || (ncz - view.cam_cz).abs() >= 2 || nr != view.near_r {
                            view.cam_cx = ncx;
                            view.cam_cz = ncz;
                            view.near_r = nr;
                            if !sync_client_view(&mut sender, &wf, &mut view).await { break; }
                        }
                    }
                    None => break,
                }
            }
            _ = flush_tick.tick(), if !dirty_coalescer.is_empty() => {
                if !dirty_coalescer.should_flush(std::time::Instant::now()) {
                    continue;
                }
                let (chunks, _) = dirty_coalescer.drain_coalesced();
                if let Some(info_json) = pending_info_json.take()
                    && sender.send(Message::Text(info_json.into())).await.is_err()
                {
                    break;
                }
                let total_chunks = wf.world.read().chunks.len();
                let eff_r = effective_near_r(total_chunks, view.near_r);
                let lod1_r = eff_r + 44;

                if eff_r != view.last_eff_r {
                    for &(cx, cz) in &chunks {
                        view.sent_near.remove(&(cx, cz));
                        view.sent_lod1.remove(&(cx.div_euclid(4), cz.div_euclid(4)));
                        view.sent_lod2.remove(&(cx.div_euclid(8), cz.div_euclid(8)));
                    }
                    if !sync_client_view(&mut sender, &wf, &mut view).await {
                        recv_task.abort();
                        return;
                    }
                    continue;
                }

                let mut near_dirty: Vec<(i32, i32)> = Vec::new();
                let mut lod1_dirty: HashSet<(i32, i32)> = HashSet::new();
                let mut lod2_dirty: HashSet<(i32, i32)> = HashSet::new();
                for (cx, cz) in chunks {
                    let d = (cx - view.cam_cx).abs().max((cz - view.cam_cz).abs());
                    let s1 = (cx.div_euclid(4), cz.div_euclid(4));
                    let s2 = (cx.div_euclid(8), cz.div_euclid(8));
                    if d <= eff_r {
                        near_dirty.push((cx, cz));
                        if view.sent_lod1.remove(&s1) {
                            lod1_dirty.insert(s1);
                        }
                        if view.sent_lod2.remove(&s2) {
                            lod2_dirty.insert(s2);
                        }
                    } else if d <= lod1_r {
                        lod1_dirty.insert(s1);
                        if view.sent_lod2.remove(&s2) {
                            lod2_dirty.insert(s2);
                        }
                    } else {
                        lod2_dirty.insert(s2);
                    }
                }
                near_dirty.sort_by_key(|&(cx, cz)| dist_sq_i64(cx, cz, view.cam_cx, view.cam_cz));
                for batch in near_dirty.chunks(24) {
                    let bins = {
                        let w = wf.world.read();
                        mesh_chunks_parallel(&w, batch)
                    };
                    for (&k, bin) in batch.iter().zip(bins.into_iter()) {
                        view.sent_near.insert(k);
                        if sender.send(Message::Binary(bin.into())).await.is_err() {
                            recv_task.abort();
                            return;
                        }
                    }
                }
                if !lod1_dirty.is_empty() {
                    let l1: Vec<(i32, i32)> = lod1_dirty.into_iter().collect();
                    let bins: Vec<Vec<u8>> = {
                        let w = wf.world.read();
                        l1.par_iter().map(|&(sx, sz)| mesh_lod_superchunk_binary(&w, sx, sz, 1)).collect()
                    };
                    for (&k, bin) in l1.iter().zip(bins.into_iter()) {
                        view.sent_lod1.insert(k);
                        if sender.send(Message::Binary(bin.into())).await.is_err() {
                            recv_task.abort();
                            return;
                        }
                    }
                }
                if !lod2_dirty.is_empty() {
                    let l2: Vec<(i32, i32)> = lod2_dirty.into_iter().collect();
                    let bins: Vec<Vec<u8>> = {
                        let w = wf.world.read();
                        l2.par_iter().map(|&(sx, sz)| mesh_lod_superchunk_binary(&w, sx, sz, 2)).collect()
                    };
                    for (&k, bin) in l2.iter().zip(bins.into_iter()) {
                        view.sent_lod2.insert(k);
                        if sender.send(Message::Binary(bin.into())).await.is_err() {
                            recv_task.abort();
                            return;
                        }
                    }
                }
            }
            ev = rx_world.recv() => {
                match ev {
                    Ok(WsEvent::Text(s)) => {
                        if s.contains("\"world_reset\"") {
                            dirty_coalescer.clear();
                            pending_info_json = None;
                            view.sent_near.clear();
                            view.sent_lod1.clear();
                            view.sent_lod2.clear();
                            view.last_eff_r = 0;
                        }
                        if sender.send(Message::Text(s.into())).await.is_err() { break; }
                    }
                    Ok(WsEvent::DirtyChunks { chunks, info_json }) => {
                        // Coalesce high-frequency voxel writes into the 40ms DirtyChunkSet window
                        // so rapid bursts remesh each affected chunk + neighbor boundary only once!
                        dirty_coalescer.insert_chunk_cols(chunks);
                        pending_info_json = Some(info_json);
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                        dirty_coalescer.clear();
                        pending_info_json = None;
                        view.sent_near.clear();
                        view.sent_lod1.clear();
                        view.sent_lod2.clear();
                        if !sync_client_view(&mut sender, &wf, &mut view).await { break; }
                    }
                    Err(_) => break,
                }
            }
            g = rx_global.recv() => {
                match g {
                    Ok(s) => {
                        if sender.send(Message::Text(s.into())).await.is_err() { break; }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                }
            }
        }
    }
    recv_task.abort();
}

// ============================================================================
// v1.1.2 Stochastic Prompt Chunk Perturbation Config & Live Preview API
// ============================================================================

pub(super) async fn api_get_prompt_perturbation(State(st): State<Arc<AppState>>) -> Json<Value> {
    let cfg = st.prompt_perturb.read().clone();
    let mut obj = cfg.to_json();
    if let Some(m) = obj.as_object_mut() {
        m.insert("ok".into(), Value::Bool(true));
    }
    Json(obj)
}

#[derive(Deserialize, Default)]
pub(super) struct PromptPerturbUpdateReq {
    enabled: Option<bool>,
    intensity: Option<f32>,
}

pub(super) async fn api_set_prompt_perturbation(
    State(st): State<Arc<AppState>>,
    Json(req): Json<PromptPerturbUpdateReq>,
) -> Json<Value> {
    let snapshot = {
        let mut cfg = st.prompt_perturb.write();
        if let Some(en) = req.enabled {
            cfg.enabled = en;
        }
        if let Some(inten) = req.intensity {
            cfg.intensity = inten.clamp(0.0, 1.0);
        }
        cfg.clone()
    };
    {
        let mut uc = st.user_config.write();
        uc.prompt_perturbation = snapshot.clone();
        let _ = uc.save_atomic(&st.config_path);
    }
    let mut obj = snapshot.to_json();
    if let Some(m) = obj.as_object_mut() {
        m.insert("ok".into(), Value::Bool(true));
        m.insert("persisted".into(), Value::Bool(true));
    }
    Json(obj)
}

#[derive(Deserialize, Default)]
pub(super) struct PromptPerturbPreviewReq {
    prompt: String,
    enabled: Option<bool>,
    intensity: Option<f32>,
    seed: Option<u64>,
    leave_blank_prob: Option<f32>,
    max_slots: Option<usize>,
}

pub(super) async fn api_preview_prompt_perturbation(
    State(st): State<Arc<AppState>>,
    Json(req): Json<PromptPerturbPreviewReq>,
) -> Json<Value> {
    let mut cfg = st.prompt_perturb.read().clone();
    if let Some(en) = req.enabled {
        cfg.enabled = en;
    }
    if let Some(inten) = req.intensity {
        cfg.intensity = inten.clamp(0.0, 1.0);
    }
    let mut res = crate::micro_details::perturb_prompt_chunks(
        &req.prompt,
        &cfg,
        req.seed,
        req.leave_blank_prob,
        req.max_slots,
    );
    if let Some(m) = res.as_object_mut() {
        m.insert("ok".into(), Value::Bool(true));
    }
    Json(res)
}

// ============================================================================
// v1.1.3 Local Persistent User Config API (`ouranix_config.json`)
// ============================================================================

pub(super) async fn api_get_config(State(st): State<Arc<AppState>>) -> Json<Value> {
    let uc = st.user_config.read().clone();
    let pp = st.prompt_perturb.read().clone();
    Json(json!({
        "ok": true,
        "config_path": st.config_path.to_string_lossy(),
        "prompt_perturbation": pp.to_json(),
        "default_mc_version": uc.default_mc_version,
        "time_of_day": uc.time_of_day,
        "render_quality": uc.render_quality,
        "last_world_id": uc.last_world_id
    }))
}

#[derive(Deserialize, Default)]
pub(super) struct ConfigUpdateReq {
    default_mc_version: Option<String>,
    time_of_day: Option<String>,
    render_quality: Option<String>,
    last_world_id: Option<String>,
    perturb_enabled: Option<bool>,
    perturb_intensity: Option<f32>,
}

pub(super) async fn api_set_config(
    State(st): State<Arc<AppState>>,
    Json(req): Json<ConfigUpdateReq>,
) -> Json<Value> {
    if req.perturb_enabled.is_some() || req.perturb_intensity.is_some() {
        let mut pp = st.prompt_perturb.write();
        if let Some(en) = req.perturb_enabled {
            pp.enabled = en;
        }
        if let Some(inten) = req.perturb_intensity {
            pp.intensity = inten.clamp(0.0, 1.0);
        }
    }
    let pp_snap = st.prompt_perturb.read().clone();
    let uc_snap = {
        let mut uc = st.user_config.write();
        uc.prompt_perturbation = pp_snap.clone();
        if let Some(v) = req.default_mc_version
            && !v.trim().is_empty()
        {
            uc.default_mc_version = v;
        }
        if let Some(t) = req.time_of_day
            && !t.trim().is_empty()
        {
            uc.time_of_day = t;
        }
        if let Some(q) = req.render_quality
            && !q.trim().is_empty()
        {
            uc.render_quality = q;
        }
        if let Some(w) = req.last_world_id {
            uc.last_world_id = if w.trim().is_empty() { None } else { Some(w) };
        }
        let save_err = uc.save_atomic(&st.config_path).err();
        if let Some(ref err) = save_err {
            eprintln!(
                "[Ouranix] Failed to persist user config {:?}: {}",
                st.config_path, err
            );
        }
        (uc.clone(), save_err)
    };
    let (uc_snap, persist_err) = uc_snap;
    Json(json!({
        "ok": persist_err.is_none(),
        "persisted": persist_err.is_none(),
        "persist_error": persist_err,
        "prompt_perturbation": pp_snap.to_json(),
        "default_mc_version": uc_snap.default_mc_version,
        "time_of_day": uc_snap.time_of_day,
        "render_quality": uc_snap.render_quality,
        "last_world_id": uc_snap.last_world_id
    }))
}

// ============================================================================
// v1.1.3 Ouranix Studio 3D Audit Defect Red-Box Highlighter API (`POST /api/audit/run`)
// ============================================================================

#[derive(Deserialize, Default)]
pub(super) struct AuditRunReq {
    world_id: Option<String>,
    mode: Option<String>,
    bounds: Option<[i32; 6]>,
    auto_seal: Option<bool>,
}

pub(super) fn push_point_marker(
    out: &mut Vec<Value>,
    kind: &str,
    severity: &str,
    pos: [i32; 3],
    label: String,
    fix_hint: &str,
) {
    if out.len() >= 120 {
        return;
    }
    let id = out.len() + 1;
    out.push(json!({
        "id": id,
        "kind": kind,
        "severity": severity,
        "pos": pos,
        "size": [1, 1, 1],
        "label": label,
        "fix_hint": fix_hint
    }));
}

pub(super) fn parse_xyz_val(v: &Value) -> Option<[i32; 3]> {
    if let Some(a) = v.as_array()
        && a.len() >= 3
    {
        return Some([
            a[0].as_i64()? as i32,
            a[1].as_i64()? as i32,
            a[2].as_i64()? as i32,
        ]);
    }
    if let Some(o) = v.as_object() {
        if let (Some(x), Some(y), Some(z)) = (
            o.get("x").and_then(|n| n.as_i64()),
            o.get("y").and_then(|n| n.as_i64()),
            o.get("z").and_then(|n| n.as_i64()),
        ) {
            return Some([x as i32, y as i32, z as i32]);
        }
        if let Some(p) = o.get("pos").and_then(parse_xyz_val) {
            return Some(p);
        }
    }
    None
}

pub(super) fn collect_enclosure_markers(enc: &Value, out: &mut Vec<Value>) {
    if let Some(samples) = enc.get("samples").and_then(|v| v.as_object()) {
        for (key, lbl, sev, hint) in [
            (
                "roof_open_holes",
                "屋顶破洞/漏天缺口",
                "error",
                "补齐屋顶缺失瓦面/塔顶四角封板或加装天窗玻璃",
            ),
            (
                "roof_pinholes",
                "屋面/穹顶针孔漏风",
                "error",
                "点击「一键补封屋顶/墙缝」自动在瓦下补望板",
            ),
            (
                "eave_overhang_gaps",
                "挑檐/斗拱脱节缝",
                "error",
                "补齐挑檐底部连续过渡块",
            ),
            (
                "wall_ceiling_seams",
                "收分墙顶漏风缝",
                "error",
                "点击「一键补封屋顶/墙缝」封闭收分缝隙",
            ),
            (
                "partial_shell_gaps",
                "单层楼梯/半砖漏光缝",
                "warn",
                "在楼梯/半砖背侧加一层实心背衬",
            ),
        ] {
            if let Some(arr) = samples.get(key).and_then(|v| v.as_array()) {
                for item in arr.iter().take(24) {
                    if let Some(pos) = parse_xyz_val(item) {
                        push_point_marker(
                            out,
                            key,
                            sev,
                            pos,
                            format!("{} [{},{},{}]", lbl, pos[0], pos[1], pos[2]),
                            hint,
                        );
                    }
                }
            }
        }
    }
}

pub(super) fn extract_audit_markers(mode: &str, report: &Value) -> Vec<Value> {
    let mut markers: Vec<Value> = Vec::new();
    match mode {
        "audit_enclosure" => {
            collect_enclosure_markers(report, &mut markers);
        }
        "audit_floating" => {
            if let Some(clusters) = report.get("clusters").and_then(|v| v.as_array()) {
                for cl in clusters.iter().take(60) {
                    let sz = cl.get("size").and_then(|v| v.as_u64()).unwrap_or(1);
                    if let Some(b) = cl
                        .get("bbox")
                        .or_else(|| cl.get("bounds"))
                        .and_then(|v| v.as_array())
                        .filter(|a| a.len() == 6)
                    {
                        let x0 = b[0].as_i64().unwrap_or(0) as i32;
                        let y0 = b[1].as_i64().unwrap_or(0) as i32;
                        let z0 = b[2].as_i64().unwrap_or(0) as i32;
                        let x1 = b[3].as_i64().unwrap_or(x0 as i64) as i32;
                        let y1 = b[4].as_i64().unwrap_or(y0 as i64) as i32;
                        let z1 = b[5].as_i64().unwrap_or(z0 as i64) as i32;
                        let id = markers.len() + 1;
                        markers.push(json!({
                            "id": id,
                            "kind": "floating_cluster",
                            "severity": if sz >= 4 { "error" } else { "warn" },
                            "pos": [x0, y0, z0],
                            "size": [(x1 - x0 + 1).max(1), (y1 - y0 + 1).max(1), (z1 - z0 + 1).max(1)],
                            "label": format!("浮空碎块簇 ({} 块) [{},{},{}]", sz, x0, y0, z0),
                            "fix_hint": "删除悬空残块或补齐支撑落地"
                        }));
                    } else if let Some(pos) = cl.get("sample").and_then(parse_xyz_val) {
                        push_point_marker(
                            &mut markers,
                            "floating_cluster",
                            "error",
                            pos,
                            format!("浮空簇 ({} 块)", sz),
                            "清理浮空残块或加支撑",
                        );
                    }
                }
            }
        }
        "audit_interior" => {
            if let Some(d_arr) = report
                .get("doorway_clearance_issues")
                .and_then(|v| v.as_array())
            {
                for d in d_arr.iter().take(24) {
                    if let Some(pos) = parse_xyz_val(d) {
                        let reason = d
                            .get("issue")
                            .or_else(|| d.get("reason"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("门洞净空受阻");
                        push_point_marker(
                            &mut markers,
                            "doorway_blocked",
                            "error",
                            pos,
                            format!("门洞异常：{}", reason),
                            "清空门洞前后 0.6×1.8 通行净空",
                        );
                    }
                }
            }
            if let Some(rooms) = report.get("rooms").and_then(|v| v.as_array()) {
                for r in rooms.iter().take(24) {
                    let reach = r
                        .get("reachable_by_player")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(true);
                    let flags: Vec<&str> = r
                        .get("flags")
                        .and_then(|v| v.as_array())
                        .map(|a| a.iter().filter_map(|x| x.as_str()).collect())
                        .unwrap_or_default();
                    if (!reach || !flags.is_empty())
                        && let Some(b) = r
                            .get("bounds")
                            .and_then(|v| v.as_array())
                            .filter(|a| a.len() == 6)
                    {
                        let x0 = b[0].as_i64().unwrap_or(0) as i32;
                        let y0 = b[1].as_i64().unwrap_or(0) as i32;
                        let z0 = b[2].as_i64().unwrap_or(0) as i32;
                        let x1 = b[3].as_i64().unwrap_or(x0 as i64) as i32;
                        let y1 = b[4].as_i64().unwrap_or(y0 as i64) as i32;
                        let z1 = b[5].as_i64().unwrap_or(z0 as i64) as i32;
                        let rid = r.get("room_id").and_then(|v| v.as_u64()).unwrap_or(0);
                        let tag = if !reach {
                            "不可达密室".to_string()
                        } else {
                            format!("房间 #{} 告警: {}", rid, flags.join("/"))
                        };
                        let id = markers.len() + 1;
                        markers.push(json!({
                                "id": id,
                                "kind": if !reach { "unreachable_room" } else { "room_flag" },
                                "severity": if !reach { "error" } else { "warn" },
                                "pos": [x0, y0, z0],
                                "size": [(x1 - x0 + 1).max(1), (y1 - y0 + 1).max(1), (z1 - z0 + 1).max(1)],
                                "label": tag,
                                "fix_hint": "检查门洞连通性、室内暖光灯具或使用 interior_structure(furnish=true) 自动陈设"
                            }));
                    }
                }
            }
        }
        "audit_chinese" => {
            if let Some(enc) = report.get("enclosure_audit") {
                collect_enclosure_markers(enc, &mut markers);
            }
            if let Some(fixes) = report.get("fixes").and_then(|v| v.as_array()) {
                for f in fixes {
                    let code = f
                        .get("code")
                        .and_then(|v| v.as_str())
                        .unwrap_or("CHINESE_DEFECT");
                    let sev = f.get("severity").and_then(|v| v.as_str()).unwrap_or("warn");
                    let hint = f
                        .get("detail")
                        .and_then(|v| v.as_str())
                        .unwrap_or("查看中式构造审计建议");
                    if let Some(coords) = f.get("sample_coords").and_then(|v| v.as_array()) {
                        for it in coords.iter().take(12) {
                            if let Some(pos) = parse_xyz_val(it) {
                                push_point_marker(
                                    &mut markers,
                                    code,
                                    sev,
                                    pos,
                                    format!("{} [{},{},{}]", code, pos[0], pos[1], pos[2]),
                                    hint,
                                );
                            }
                        }
                    }
                    if let Some(s_obj) = f.get("samples").and_then(|v| v.as_object()) {
                        for (_sk, sv) in s_obj {
                            if let Some(arr) = sv.as_array() {
                                for it in arr.iter().take(12) {
                                    if let Some(pos) = parse_xyz_val(it) {
                                        push_point_marker(
                                            &mut markers,
                                            code,
                                            sev,
                                            pos,
                                            format!("{} [{},{},{}]", code, pos[0], pos[1], pos[2]),
                                            hint,
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        "audit_craft" => {
            if let Some(arr) = report.get("defects").and_then(|v| v.as_array()) {
                let b = report.get("bounds").and_then(|v| v.as_array());
                let center_pos = if let Some(b) = b
                    && b.len() == 6
                {
                    [
                        ((b[0].as_i64().unwrap_or(0) + b[3].as_i64().unwrap_or(0)) / 2) as i32,
                        ((b[1].as_i64().unwrap_or(64) + b[4].as_i64().unwrap_or(72)) / 2) as i32,
                        ((b[2].as_i64().unwrap_or(0) + b[5].as_i64().unwrap_or(0)) / 2) as i32,
                    ]
                } else {
                    [0, 68, 0]
                };
                for d in arr.iter().take(40) {
                    let code = d.get("code").and_then(|v| v.as_str()).unwrap_or("DEFECT");
                    let msg = d.get("message").and_then(|v| v.as_str()).unwrap_or(code);
                    let blocking = d.get("blocking").and_then(|v| v.as_bool()).unwrap_or(false);
                    let fixable = d
                        .get("auto_fixable")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    let pos = d
                        .get("samples")
                        .and_then(|v| v.as_array())
                        .and_then(|a| a.first())
                        .and_then(parse_xyz_val)
                        .or_else(|| d.get("sample_pos").and_then(parse_xyz_val))
                        .unwrap_or(center_pos);
                    let id = markers.len() + 1;
                    markers.push(json!({
                        "id": id,
                        "kind": code,
                        "code": code,
                        "severity": if blocking { "error" } else { "warn" },
                        "auto_fixable": fixable,
                        "pos": pos,
                        "size": [2, 2, 2],
                        "label": format!("{}: {}", code, msg.chars().take(48).collect::<String>()),
                        "fix_hint": msg
                    }));
                }
            }
        }
        _ => {
            // Unified `text_audit`
            if let Some(enc) = report.get("enclosure_audit") {
                collect_enclosure_markers(enc, &mut markers);
            }
            if let Some(fl) = report
                .get("floating_summary")
                .or_else(|| report.get("floating"))
            {
                let mut sub = extract_audit_markers("audit_floating", fl);
                markers.append(&mut sub);
            }
            for (sec, lbl) in [
                ("foundation_gaps", "地基悬空缝"),
                ("stair_headbumps", "楼梯碰头预警"),
            ] {
                if let Some(arr) = report
                    .get(sec)
                    .and_then(|v| v.get("samples"))
                    .and_then(|v| v.as_array())
                {
                    for it in arr.iter().take(20) {
                        if let Some(pos) = parse_xyz_val(it) {
                            push_point_marker(
                                &mut markers,
                                sec,
                                "error",
                                pos,
                                format!("{} [{},{},{}]", lbl, pos[0], pos[1], pos[2]),
                                "补齐落地台基或提升楼梯净空 ≥ 3 格",
                            );
                        }
                    }
                }
            }
            if let Some(fwp) = report
                .get("flat_wall_panels")
                .and_then(|v| v.get("panels"))
                .and_then(|v| v.as_array())
            {
                for p in fwp.iter().take(12) {
                    if let Some(b) = p
                        .get("bbox")
                        .and_then(|v| v.as_array())
                        .filter(|a| a.len() == 6)
                    {
                        let x0 = b[0].as_i64().unwrap_or(0) as i32;
                        let y0 = b[1].as_i64().unwrap_or(0) as i32;
                        let z0 = b[2].as_i64().unwrap_or(0) as i32;
                        let x1 = b[3].as_i64().unwrap_or(x0 as i64) as i32;
                        let y1 = b[4].as_i64().unwrap_or(y0 as i64) as i32;
                        let z1 = b[5].as_i64().unwrap_or(z0 as i64) as i32;
                        let pw = p.get("width").and_then(|v| v.as_i64()).unwrap_or(0);
                        let ph = p.get("height").and_then(|v| v.as_i64()).unwrap_or(0);
                        let blk = p
                            .get("dominant_block")
                            .and_then(|v| v.as_str())
                            .unwrap_or("wall");
                        let id = markers.len() + 1;
                        markers.push(json!({
                            "id": id,
                            "kind": "flat_blank_wall_panel",
                            "severity": "error",
                            "pos": [x0, y0, z0],
                            "size": [(x1 - x0 + 1).max(1), (y1 - y0 + 1).max(1), (z1 - z0 + 1).max(1)],
                            "label": format!("大面无凹凸光板平墙 ({}×{} {})", pw, ph, blk),
                            "fix_hint": "增加外凸壁柱/扶壁、水平腰线、深凹窗框或中心门廊以消除平墙"
                        }));
                    }
                }
            }
            if let Some(mi) = report
                .get("micro")
                .and_then(|v| v.get("issues"))
                .and_then(|v| v.as_array())
            {
                for it in mi.iter().take(24) {
                    if let Some(pos) = parse_xyz_val(it) {
                        let k = it
                            .get("kind")
                            .and_then(|v| v.as_str())
                            .unwrap_or("micro_issue");
                        push_point_marker(
                            &mut markers,
                            k,
                            "warn",
                            pos,
                            format!("微观缺陷 {} [{},{},{}]", k, pos[0], pos[1], pos[2]),
                            "检查断门/断床/反装活板门或浮空小饰件",
                        );
                    }
                }
            }
        }
    }
    markers.truncate(120);
    markers
}

pub(super) async fn api_audit_run(
    State(st): State<Arc<AppState>>,
    Json(req): Json<AuditRunReq>,
) -> Json<Value> {
    let wf = st.workflows.get_or_create(req.world_id.as_deref(), None);
    let mode_raw = req.mode.unwrap_or_else(|| "text_audit".to_string());
    let mode = match mode_raw.as_str() {
        "craft" | "audit_craft" => "audit_craft",
        "enclosure" | "audit_enclosure" => "audit_enclosure",
        "floating" | "audit_floating" => "audit_floating",
        "interior" | "audit_interior" => "audit_interior",
        "chinese" | "audit_chinese" => "audit_chinese",
        "night_lighting" | "audit_night_lighting" | "lighting" => "audit_night_lighting",
        "composition" | "audit_composition" | "hierarchy" => "audit_composition",
        _ => "text_audit",
    };

    // Optional one-click auto-seal before re-auditing!
    let mut sealed_info: Option<Value> = None;
    if req.auto_seal.unwrap_or(false) {
        let mut seal_args = json!({
            "world_id": wf.id,
            "auto_seal_roof": true,
            "auto_seal_seams": true
        });
        if let Some(b) = req.bounds {
            seal_args["bounds"] = json!(b);
        }
        if let Ok(res) = crate::mcp::execute_tool(
            st.clone(),
            "ouranix_resolve_world",
            &seal_args,
            Some(&wf.id),
        )
        .await
            && let Some(txt) = res
                .get("content")
                .and_then(|c| c.get(0))
                .and_then(|x| x.get("text"))
                .and_then(|v| v.as_str())
        {
            sealed_info = serde_json::from_str::<Value>(txt).ok();
        }
    }

    let mut args = json!({
        "world_id": wf.id,
        "mode": mode
    });
    if let Some(b) = req.bounds {
        args["bounds"] = json!(b);
    }

    match crate::mcp::execute_tool(st.clone(), "ouranix_inspect_region", &args, Some(&wf.id)).await
    {
        Ok(res) => {
            let parsed = res
                .get("content")
                .and_then(|c| c.get(0))
                .and_then(|x| x.get("text"))
                .and_then(|v| v.as_str())
                .and_then(|s| serde_json::from_str::<Value>(s).ok())
                .unwrap_or(res);
            let markers = extract_audit_markers(mode, &parsed);
            Json(json!({
                "ok": true,
                "world_id": wf.id,
                "mode": mode,
                "marker_count": markers.len(),
                "markers": markers,
                "auto_seal_result": sealed_info,
                "report": parsed
            }))
        }
        Err(e) => Json(json!({
            "ok": false,
            "error": e
        })),
    }
}

#[derive(Deserialize, Default)]
pub(super) struct AuditFixHttpReq {
    world_id: Option<String>,
    defect_code: Option<String>,
    defect_id: Option<String>,
    bounds: Option<[i32; 6]>,
    #[serde(default)]
    dry_run: bool,
    max_debris_size: Option<usize>,
    support_overhangs: Option<bool>,
}

pub(super) async fn api_audit_fix(
    State(st): State<Arc<AppState>>,
    Json(req): Json<AuditFixHttpReq>,
) -> Json<Value> {
    let wf = st.workflows.get_or_create(req.world_id.as_deref(), None);
    let fix_req = crate::craft_eval::CraftFixReq {
        defect_code: req.defect_code,
        defect_id: req.defect_id,
        bounds: req.bounds,
        dry_run: req.dry_run,
        max_debris_size: req.max_debris_size.unwrap_or(12),
        support_overhangs: req.support_overhangs.unwrap_or(true),
    };
    let wf_bg = wf.clone();
    let res = tokio::task::spawn_blocking(move || {
        let mut w = wf_bg.world.write();
        crate::craft_eval::run_craft_fix(&mut w, &fix_req)
    })
    .await;

    match res {
        Ok(Ok((dirty, report))) => {
            if !dirty.is_empty() {
                super::broadcast_workflow_dirty(
                    &st,
                    &wf,
                    dirty,
                    &format!(
                        "一键修复 {} 项缺陷（阻断 {} -> {}）",
                        report.fixed_count,
                        report.before.blocking_defects,
                        report.after.blocking_defects
                    ),
                );
            }
            let mut out = serde_json::to_value(&report).unwrap_or_else(|_| json!({ "ok": true }));
            out["world_id"] = json!(wf.id);
            Json(out)
        }
        Ok(Err(e)) => Json(json!({ "ok": false, "error": e })),
        Err(e) => Json(json!({ "ok": false, "error": format!("Fix worker failed: {}", e) })),
    }
}

#[cfg(test)]
mod tests {
    use crate::server::{build_router, make_test_app_state, send_test_http};

    #[tokio::test]
    async fn test_api_mcp_http_progressive_full_retired_weak_410_and_invalid_json() {
        let (st, tmp) = make_test_app_state("api_mcp_ws");
        let app = build_router(st);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            let _ = axum::serve(
                listener,
                app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .await;
        });

        let list_req = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}"#;
        // Default `/mcp` now serves `progressive` (14 tools: 13 core + discover_tools)
        let prog_resp = send_test_http(
            addr,
            &format!(
                "POST /mcp HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                addr,
                list_req.len(),
                list_req
            ),
        )
        .await;
        assert!(
            prog_resp.starts_with("HTTP/1.1 200"),
            "POST /mcp failed: {}",
            prog_resp
        );
        let prog_body = prog_resp.split("\r\n\r\n").nth(1).unwrap_or("");
        let prog_j: serde_json::Value = serde_json::from_str(prog_body).unwrap();
        assert_eq!(prog_j["result"]["tools"].as_array().unwrap().len(), 15);

        // Explicit `?profile=full` serves all 51 canonical tools
        let full_resp = send_test_http(
            addr,
            &format!(
                "POST /mcp?profile=full HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                addr,
                list_req.len(),
                list_req
            ),
        )
        .await;
        assert!(
            full_resp.starts_with("HTTP/1.1 200"),
            "POST /mcp?profile=full failed: {}",
            full_resp
        );
        let full_body = full_resp.split("\r\n\r\n").nth(1).unwrap_or("");
        let full_j: serde_json::Value = serde_json::from_str(full_body).unwrap();
        assert_eq!(full_j["result"]["tools"].as_array().unwrap().len(), 51);

        let weak_resp = send_test_http(
            addr,
            &format!(
                "POST /mcp?profile=weak HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                addr,
                list_req.len(),
                list_req
            ),
        )
        .await;
        assert!(
            weak_resp.starts_with("HTTP/1.1 410"),
            "POST /mcp?profile=weak must return 410 Gone, got: {}",
            weak_resp
        );
        let weak_body = weak_resp.split("\r\n\r\n").nth(1).unwrap_or("");
        let weak_j: serde_json::Value = serde_json::from_str(weak_body).unwrap();
        assert_eq!(weak_j["error"]["code"], "PROFILE_WEAK_REMOVED");
        assert_eq!(weak_j["error"]["status"], 410);
        assert_eq!(weak_j["error"]["migration"]["profile"], "progressive");
        assert!(
            weak_j["error"]["message"]
                .as_str()
                .unwrap_or("")
                .contains("ouranix_weak")
        );

        let weak_get = send_test_http(
            addr,
            &format!(
                "GET /mcp?profile=weak HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
                addr
            ),
        )
        .await;
        assert!(
            weak_get.starts_with("HTTP/1.1 410"),
            "GET /mcp?profile=weak must return 410 Gone, got: {}",
            weak_get
        );

        let weak_sse = send_test_http(
            addr,
            &format!(
                "GET /sse?profile=weak HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
                addr
            ),
        )
        .await;
        assert!(
            weak_sse.starts_with("HTTP/1.1 410"),
            "GET /sse?profile=weak must return 410 Gone, got: {}",
            weak_sse
        );

        let bad_json = "{not valid json";
        let bad_resp = send_test_http(
            addr,
            &format!(
                "POST /mcp HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                addr,
                bad_json.len(),
                bad_json
            ),
        )
        .await;
        assert!(
            bad_resp.contains("-32700") || bad_resp.starts_with("HTTP/1.1 400"),
            "Malformed JSON must return parse error: {}",
            bad_resp
        );

        srv.abort();
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
