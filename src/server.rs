use crate::export_mca::{
    export_legacy_schematic, export_litematic_with_version, export_schem_v3, export_world_mc12111,
    patch_world_mc_inplace,
};
use crate::import_world::{
    apply_parsed_ovox, apply_parsed_schematic, inspect_schematic_header, parse_ovox_bytes,
    parse_schematic_bytes_offlock, ImportOptions,
};
use crate::mapart::{build_mapart_in_world, preview_mapart, MapArtConfig};
use crate::mc_version::{normalize_mod_loader, McVersion};
use crate::mcp::{execute_tool, handle_mcp_payload_with_profile};
use crate::mesher::{mesh_chunks_parallel, mesh_lod_superchunk_binary, render_minimap_png};
use crate::projects::{now_unix, sanitize_world_id, WorkflowEntry, WorkflowManager};
use crate::resolve::resolve_world;
use axum::body::Bytes;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{DefaultBodyLimit, Path as AxumPath, Query, Request, State};
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use futures_util::{FutureExt, SinkExt, StreamExt};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::convert::Infallible;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio::sync::mpsc;

/// Zero-Backpressure WebSocket event channel!
/// Instead of broadcasting 16,384 raw mesh blobs into RAM, we broadcast compact dirty chunk coordinates
/// and each connected Ouranix Studio viewport streams ONLY its view-distance near `OCH2` + far `OLOD`!
#[derive(Clone)]
pub enum WsEvent {
    Text(String),
    DirtyChunks {
        chunks: Vec<(i32, i32)>,
        info_json: String,
    },
}

fn default_cfg_mc_ver() -> String { "1.21.11".to_string() }
fn default_cfg_time_of_day() -> String { "day".to_string() }
fn default_cfg_render_quality() -> String { "cinematic".to_string() }

/// Local persistent user configuration stored atomically at `<root>/ouranix_config.json` (v1.1.3).
/// Survives restarts so Ouranix Studio slider intensity, MC version, viewport preferences, and last workflow stick!
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OuranixUserConfig {
    #[serde(default)]
    pub prompt_perturbation: crate::micro_details::PromptPerturbConfig,
    #[serde(default = "default_cfg_mc_ver")]
    pub default_mc_version: String,
    #[serde(default = "default_cfg_time_of_day")]
    pub time_of_day: String,
    #[serde(default = "default_cfg_render_quality")]
    pub render_quality: String,
    #[serde(default)]
    pub last_world_id: Option<String>,
}

impl Default for OuranixUserConfig {
    fn default() -> Self {
        Self {
            prompt_perturbation: crate::micro_details::PromptPerturbConfig::default(),
            default_mc_version: default_cfg_mc_ver(),
            time_of_day: default_cfg_time_of_day(),
            render_quality: default_cfg_render_quality(),
            last_world_id: None,
        }
    }
}

impl OuranixUserConfig {
    pub fn load(path: &std::path::Path) -> Self {
        if let Ok(raw) = fs::read_to_string(path) {
            if let Ok(mut cfg) = serde_json::from_str::<OuranixUserConfig>(&raw) {
                cfg.prompt_perturbation.intensity = cfg.prompt_perturbation.intensity.clamp(0.0, 1.0);
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save_atomic(&self, path: &std::path::Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let tmp = path.with_extension("json.tmp");
        let body = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(&tmp, body).map_err(|e| e.to_string())?;
        if let Err(_) = fs::rename(&tmp, path) {
            // Fallback copy+remove on Windows when target exists
            fs::copy(&tmp, path).map_err(|e| e.to_string())?;
            let _ = fs::remove_file(&tmp);
        }
        Ok(())
    }
}

pub struct AppState {
    pub workflows: WorkflowManager,
    pub mods: Arc<parking_lot::RwLock<crate::mods::ModRegistry>>,
    pub library: Arc<parking_lot::RwLock<crate::library::AssetLibrary>>,
    pub prompt_perturb: Arc<parking_lot::RwLock<crate::micro_details::PromptPerturbConfig>>,
    pub user_config: Arc<parking_lot::RwLock<OuranixUserConfig>>,
    pub config_path: PathBuf,
    pub sse_sessions: Arc<parking_lot::RwLock<HashMap<String, mpsc::UnboundedSender<String>>>>,
    pub studio_jobs: Arc<parking_lot::RwLock<HashMap<String, crate::studio_render::StudioJobStatus>>>,
    pub assets_dir: PathBuf,
    pub exports_dir: PathBuf,
    pub web_dir: PathBuf,
    pub port: u16,
    pub tcp_port: u16,
    /// Explicit opt-in switch (`--allow-remote`) for non-local LAN/WAN access.
    /// Default `false`: strictly rejects non-local `Host` (DNS rebinding) & cross-site browser `Origin` headers.
    pub allow_remote: bool,
    /// Optional shared secret (`--auth-token` / `OURANIX_AUTH_TOKEN`) required for HTTP/MCP/WS/TCP when set.
    pub auth_token: Option<String>,
}

pub fn broadcast_workflow_dirty(
    state: &Arc<AppState>,
    wf: &Arc<WorkflowEntry>,
    dirty: HashSet<(i32, i32)>,
    activity: &str,
) {
    *wf.status.write() = "building".to_string();
    *wf.last_activity.write() = activity.to_string();
    *wf.updated_at.write() = now_unix();

    let info = wf.world.read().info();
    let (atlas_ver, atlas_cols, mod_cnt, mod_blk_cnt, head_cnt) = {
        let m = state.mods.read();
        (m.atlas_version, m.grid_cols, m.mods.len(), m.blocks.len(), m.custom_heads.len())
    };
    let info_json = json!({
        "type": "world_info",
        "world_id": wf.id,
        "info": info,
        "activity": activity,
        "mods": {
            "atlas_version": atlas_ver,
            "atlas_grid_cols": atlas_cols,
            "mod_count": mod_cnt,
            "mod_blocks": mod_blk_cnt,
            "custom_head_count": head_cnt,
        }
    })
    .to_string();

    if !dirty.is_empty() {
        let mut chunk_list: Vec<(i32, i32)> = dirty.into_iter().collect();
        chunk_list.sort_by_key(|&(cx, cz)| (cx as i64) * (cx as i64) + (cz as i64) * (cz as i64));
        let _ = wf.tx_ws.send(WsEvent::DirtyChunks {
            chunks: chunk_list,
            info_json,
        });
    } else {
        let _ = wf.tx_ws.send(WsEvent::Text(info_json));
    }
    state.workflows.notify_list_changed();
}

pub fn build_router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/", get(serve_index))
        .route("/manual", get(serve_manual))
        .route("/vendor/{filename}", get(serve_vendor))
        .route("/assets/atlas.png", get(serve_atlas_png))
        .route("/assets/atlas_meta.json", get(serve_atlas_meta))
        .route("/assets/atlas_anim_strip.png", get(serve_atlas_anim_strip))
        .route("/api/atlas/animations", get(api_atlas_animations))
        .route("/ws", get(ws_handler))
        .route(
            "/mcp",
            post(mcp_http_handler)
                .get(mcp_get_handler)
                .delete(mcp_delete_handler)
                .options(mcp_options_handler),
        )
        .route("/sse", get(mcp_sse_handler).options(mcp_options_handler))
        .route("/messages", post(mcp_messages_handler).options(mcp_options_handler))
        .route("/api/info", get(api_info))
        .route("/api/gpu", get(api_gpu))
        .route("/api/minimap.png", get(api_minimap_png))
        .route("/api/regions", get(api_regions))
        .route("/api/annotations", get(api_get_annotations).post(api_add_annotation))
        .route("/api/annotations/clear", post(api_clear_annotations))
        .route("/api/annotations/{id}", delete(api_delete_annotation))
        .route("/api/mods", get(api_list_mods))
        .route("/api/custom_heads", get(api_list_custom_heads))
        .route(
            "/api/mods/import",
            post(api_import_mod).layer(DefaultBodyLimit::max(256 * 1024 * 1024)),
        )
        .route("/api/mods/blocks", get(api_search_mod_blocks))
        .route("/api/mods/{id}", delete(api_delete_mod))
        .route("/api/library", get(api_list_library))
        .route("/api/library/thumb/{id}", get(api_library_thumb))
        .route("/api/library/save", post(api_library_save))
        .route(
            "/api/library/import",
            post(api_library_import).layer(DefaultBodyLimit::max(512 * 1024 * 1024)),
        )
        .route("/api/library/paste", post(api_library_paste))
        .route("/api/library/export_pack", post(api_library_export_pack))
        .route("/api/library/{id}", delete(api_library_delete))
        .route("/api/display_entities", get(api_list_display_entities).post(api_spawn_display_entities))
        .route("/api/display_entities/clear", post(api_clear_display_entities))
        .route("/api/display_entities/update", post(api_update_display_entity))
        .route("/api/display_entities/delete", post(api_delete_display_entity))
        .route("/api/display_entities/mirror", post(api_mirror_display_entities))
        .route("/api/display_entities/mcfunction", post(api_display_entities_mcfunction))
        .route("/api/color/solve_gradient", post(api_color_solve_gradient))
        .route("/api/color/paint_region", post(api_color_paint_region))
        .route("/api/variants/list", get(api_variants_list))
        .route("/api/variants/save", post(api_variants_save))
        .route("/api/variants/apply", post(api_variants_apply))
        .route("/api/variants/rename", post(api_variants_rename))
        .route("/api/variants/delete", post(api_variants_delete))
        .route("/api/variants/commit", post(api_variants_commit))
        .route("/api/mc_version", post(api_set_mc_version))
        .route("/api/workflows", get(api_list_workflows).post(api_create_workflow))
        .route("/api/workflows/{id}/select", post(api_select_workflow))
        .route("/api/workflows/{id}/save", post(api_save_workflow))
        .route("/api/workflows/{id}/load", post(api_load_workflow))
        .route("/api/workflows/{id}", delete(api_delete_workflow))
        .route("/api/undo", post(api_undo))
        .route("/api/redo", post(api_redo))
        .route("/api/export", post(api_export))
        .route("/api/export_schem", post(api_export_schem))
        .route("/api/export_litematic", post(api_export_litematic))
        .route("/api/export_schematic", post(api_export_schematic))
        .route("/api/export_glb", post(api_export_glb))
        .route("/api/export_html", post(api_export_html))
        .route("/api/export_blueprint_html", post(api_export_blueprint_html))
        .route("/api/export_datapack", post(api_export_datapack))
        .route("/api/resource_packs", get(api_list_resource_packs))
        .route(
            "/api/resource_pack/upload",
            post(api_upload_resource_pack).layer(DefaultBodyLimit::max(512 * 1024 * 1024)),
        )
        .route("/api/resource_pack/activate", post(api_activate_resource_pack))
        .route("/api/resource_pack/paint", post(api_paint_resource_pack))
        .route("/api/resource_pack/download/{filename}", get(api_download_resource_pack))
        .route("/api/resource_pack/{filename}", delete(api_delete_resource_pack))
        .route("/api/material_list", get(api_material_list))
        .route("/api/export_bom", post(api_export_bom))
        .route("/api/block_at", get(api_block_at))
        .route("/api/blocks/search", get(api_blocks_search))
        .route("/api/brush/apply", post(api_brush_apply))
        .route("/api/selection/transform", post(api_selection_transform))
        .route("/api/debug_stick/inspect", get(api_debug_stick_inspect))
        .route("/api/debug_stick/cycle", post(api_debug_stick_cycle))
        .route("/api/sculpt/loft", post(api_sculpt_loft))
        .route("/api/arch/build", post(api_arch_build))
        .route("/api/plan/apply", post(api_plan_apply))
        .route(
            "/api/terrain/heightmap",
            post(api_terrain_heightmap).layer(DefaultBodyLimit::max(64 * 1024 * 1024)),
        )
        .route(
            "/api/studio/upload_bgm",
            post(api_studio_upload_bgm).layer(DefaultBodyLimit::max(64 * 1024 * 1024)),
        )
        .route(
            "/api/voxel_bin",
            post(api_voxel_bin).layer(DefaultBodyLimit::max(256 * 1024 * 1024)),
        )
        .route(
            "/api/import_schematic",
            post(api_import_schematic).layer(DefaultBodyLimit::max(256 * 1024 * 1024)),
        )
        .route(
            "/api/inspect_schematic_header",
            post(api_inspect_schematic_header).layer(DefaultBodyLimit::max(256 * 1024 * 1024)),
        )
        .route("/api/survey", get(api_survey))
        .route(
            "/api/mapart/preview",
            post(api_mapart_preview).layer(DefaultBodyLimit::max(64 * 1024 * 1024)),
        )
        .route(
            "/api/mapart/build",
            post(api_mapart_build).layer(DefaultBodyLimit::max(64 * 1024 * 1024)),
        )
        .route("/api/tool/{name}", post(api_tool_direct))
        .route("/api/studio/capabilities", get(api_studio_capabilities))
        .route("/api/studio/render", post(api_studio_render))
        .route("/api/studio/job/{id}", get(api_studio_job))
        .route(
            "/api/prompt_perturbation",
            get(api_get_prompt_perturbation).post(api_set_prompt_perturbation),
        )
        .route("/api/prompt_perturbation/preview", post(api_preview_prompt_perturbation))
        .route("/api/config", get(api_get_config).post(api_set_config))
        .route("/api/audit/run", post(api_audit_run))
        .route("/api/download/{filename}", get(api_download))
        .layer(middleware::from_fn_with_state(state.clone(), security_and_cors_middleware))
        .layer(middleware::from_fn(catch_panic_middleware))
        .with_state(state)
}

/// Extract bare hostname from a `Host` header value (handles `127.0.0.1:7860`, `localhost`, `[::1]:7860`).
pub(crate) fn extract_host_name(raw_host: &str) -> String {
    let trimmed = raw_host.trim();
    if let Some(rest) = trimmed.strip_prefix('[') {
        if let Some(end) = rest.find(']') {
            return rest[..end].to_ascii_lowercase();
        }
    }
    trimmed
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// Extract bare hostname from an HTTP `Origin` header value (`http://localhost:7860` -> `localhost`).
pub(crate) fn extract_origin_host(raw_origin: &str) -> Option<String> {
    let trimmed = raw_origin.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("null") {
        return None;
    }
    let after_scheme = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))?;
    let authority = after_scheme.split('/').next().unwrap_or("");
    let host = extract_host_name(authority);
    if host.is_empty() {
        None
    } else {
        Some(host)
    }
}

pub(crate) fn is_local_hostname(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "::1")
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn extract_query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key && !v.is_empty() {
                return Some(v.to_string());
            }
        }
    }
    None
}

fn extract_cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    for part in raw.split(';') {
        if let Some((k, v)) = part.trim().split_once('=') {
            if k.trim() == name && !v.trim().is_empty() {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

fn request_has_valid_token(headers: &HeaderMap, query: Option<&str>, expected: &str) -> bool {
    if let Some(auth) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        if let Some(tok) = auth.trim().strip_prefix("Bearer ").or_else(|| auth.trim().strip_prefix("bearer ")) {
            if constant_time_eq(tok.trim(), expected) {
                return true;
            }
        }
    }
    if let Some(tok) = headers
        .get("x-ouranix-token")
        .or_else(|| headers.get("x-ouranos-token"))
        .and_then(|v| v.to_str().ok())
    {
        if constant_time_eq(tok.trim(), expected) {
            return true;
        }
    }
    if let Some(q) = query {
        if let Some(tok) = extract_query_param(q, "token") {
            if constant_time_eq(&tok, expected) {
                return true;
            }
        }
    }
    if let Some(tok) = extract_cookie_value(headers, "ouranix_token")
        .or_else(|| extract_cookie_value(headers, "ouranos_token"))
    {
        if constant_time_eq(&tok, expected) {
            return true;
        }
    }
    false
}

/// Global panic-isolation middleware: converts any unexpected handler panic into HTTP 500 JSON
/// instead of terminating the entire Ouranix server process.
async fn catch_panic_middleware(req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    match std::panic::AssertUnwindSafe(next.run(req)).catch_unwind().await {
        Ok(resp) => resp,
        Err(payload) => {
            let msg = if let Some(s) = payload.downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = payload.downcast_ref::<String>() {
                s.clone()
            } else {
                "unknown panic payload".to_string()
            };
            eprintln!("[Ouranix HTTP PANIC] recovered on {}: {}", path, msg);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({
                    "ok": false,
                    "error": format!("Internal server error (recovered from panic): {}", msg)
                })),
            )
                .into_response()
        }
    }
}

async fn drain_small_body(req: Request) {
    // Drain small request bodies (up to 4 KiB) before returning an early 401/403 so Hyper closes
    // cleanly with TCP FIN instead of TCP RST on Windows (which can drop the error payload).
    let _ = axum::body::to_bytes(req.into_body(), 4096).await;
}

/// Local-only security guard (Host anti-DNS-rebinding + Origin anti-CSRF + dynamic non-wildcard CORS
/// + optional `--auth-token` gate). Remote access is ONLY permitted when `--allow-remote` is enabled.
async fn security_and_cors_middleware(
    State(st): State<Arc<AppState>>,
    req: Request,
    next: Next,
) -> Response {
    let method = req.method().clone();
    let path = req.uri().path().to_string();
    let query = req.uri().query().map(|s| s.to_string());
    let headers = req.headers().clone();

    // 1. Host header check (prevents DNS rebinding attacks against local 127.0.0.1 engine)
    if !st.allow_remote {
        if let Some(raw_host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) {
            let host = extract_host_name(raw_host);
            if !host.is_empty() && !is_local_hostname(&host) {
                drain_small_body(req).await;
                return (
                    StatusCode::FORBIDDEN,
                    Json(json!({
                        "ok": false,
                        "error": format!(
                            "Blocked non-local Host '{}'. Ouranix defaults to local-only mode; restart with `--allow-remote` to permit remote access.",
                            raw_host
                        )
                    })),
                )
                    .into_response();
            }
        }
    }

    // 2. Origin header check (blocks arbitrary external websites from calling local /mcp or /api/*)
    let incoming_origin = headers
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string());
    if let Some(ref orig) = incoming_origin {
        if !st.allow_remote {
            let ok_local = extract_origin_host(orig)
                .map(|h| is_local_hostname(&h))
                .unwrap_or(false);
            if !ok_local {
                drain_small_body(req).await;
                return (
                    StatusCode::FORBIDDEN,
                    Json(json!({
                        "ok": false,
                        "error": format!(
                            "Blocked cross-origin browser request from '{}'. Restart with `--allow-remote` to allow non-local origins.",
                            orig
                        )
                    })),
                )
                    .into_response();
            }
        }
    }

    // 3. Optional `--auth-token` enforcement on protected routes (preflight OPTIONS passes cleanly)
    let mut set_auth_cookie: Option<String> = None;
    if let Some(ref expected_token) = st.auth_token {
        if !expected_token.is_empty() && method != Method::OPTIONS {
            let is_public_static = path == "/"
                || path == "/manual"
                || path.starts_with("/vendor/")
                || path.starts_with("/assets/");
            if is_public_static {
                if let Some(ref q) = query {
                    if let Some(tok) = extract_query_param(q, "token") {
                        if constant_time_eq(&tok, expected_token) {
                            set_auth_cookie = Some(tok);
                        }
                    }
                }
            } else if !request_has_valid_token(&headers, query.as_deref(), expected_token) {
                drain_small_body(req).await;
                return (
                    StatusCode::UNAUTHORIZED,
                    Json(json!({
                        "ok": false,
                        "error": "Unauthorized: missing or invalid Ouranix auth token (supply `Authorization: Bearer <token>`, `X-Ouranix-Token`, or `?token=<token>`)."
                    })),
                )
                    .into_response();
            }
        }
    }

    let mut resp = next.run(req).await;
    if let Some(tok) = set_auth_cookie {
        let cookie_val = format!("ouranix_token={}; Path=/; HttpOnly; SameSite=Lax", tok);
        if let Ok(hv) = HeaderValue::from_str(&cookie_val) {
            resp.headers_mut().append(header::SET_COOKIE, hv);
        }
    }
    resp
}

#[derive(Deserialize, Default)]
struct WorldQuery {
    world: Option<String>,
    label: Option<String>,
    size: Option<u32>,
    profile: Option<String>,
    #[serde(rename = "sessionId")]
    session_id: Option<String>,
}

async fn serve_index(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let p = st.web_dir.join("index.html");
    match fs::read_to_string(&p) {
        Ok(html) => Html(html).into_response(),
        Err(e) => (StatusCode::NOT_FOUND, format!("Missing Ouranix Studio index.html: {}", e)).into_response(),
    }
}

async fn serve_manual(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let p = st.web_dir.join("manual.html");
    match fs::read_to_string(&p) {
        Ok(html) => Html(html).into_response(),
        Err(e) => (StatusCode::NOT_FOUND, format!("Missing built-in Ore UI manual.html: {}", e)).into_response(),
    }
}

async fn serve_vendor(State(st): State<Arc<AppState>>, AxumPath(filename): AxumPath<String>) -> Response {
    let clean = filename.replace("..", "").replace('/', "").replace('\\', "");
    let p = st.web_dir.join("vendor").join(&clean);
    match fs::read(&p) {
        Ok(bytes) => ([(header::CONTENT_TYPE, "application/javascript; charset=utf-8")], bytes).into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn serve_atlas_png(State(st): State<Arc<AppState>>) -> Response {
    let bytes = st.mods.read().atlas_png_bytes.clone();
    if !bytes.is_empty() {
        return (
            [
                (header::CONTENT_TYPE, "image/png"),
                (header::CACHE_CONTROL, "no-store, no-cache, must-revalidate"),
                (header::PRAGMA, "no-cache"),
            ],
            bytes,
        )
            .into_response();
    }
    match fs::read(st.assets_dir.join("atlas.png")) {
        Ok(bytes) => (
            [
                (header::CONTENT_TYPE, "image/png"),
                (header::CACHE_CONTROL, "no-store, no-cache, must-revalidate"),
                (header::PRAGMA, "no-cache"),
            ],
            bytes,
        )
            .into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn serve_atlas_meta(State(st): State<Arc<AppState>>) -> Response {
    let bytes = st.mods.read().atlas_meta_bytes.clone();
    if !bytes.is_empty() {
        return (
            [
                (header::CONTENT_TYPE, "application/json"),
                (header::CACHE_CONTROL, "no-store, no-cache, must-revalidate"),
                (header::PRAGMA, "no-cache"),
            ],
            bytes,
        )
            .into_response();
    }
    match fs::read(st.assets_dir.join("atlas_meta.json")) {
        Ok(bytes) => (
            [
                (header::CONTENT_TYPE, "application/json"),
                (header::CACHE_CONTROL, "no-store, no-cache, must-revalidate"),
                (header::PRAGMA, "no-cache"),
            ],
            bytes,
        )
            .into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn api_atlas_animations() -> Response {
    if let Some(pack) = crate::anim_tex::get_active_anim_pack() {
        return (
            [
                (header::CONTENT_TYPE, "application/json"),
                (header::CACHE_CONTROL, "no-store, no-cache, must-revalidate"),
                (header::PRAGMA, "no-cache"),
            ],
            pack.manifest_json.clone(),
        )
            .into_response();
    }
    Json(json!({ "atlas_version": 0, "count": 0, "tiles": [] })).into_response()
}

async fn serve_atlas_anim_strip() -> Response {
    if let Some(pack) = crate::anim_tex::get_active_anim_pack() {
        if !pack.strip_png.is_empty() {
            return (
                [
                    (header::CONTENT_TYPE, "image/png"),
                    (header::CACHE_CONTROL, "no-store, no-cache, must-revalidate"),
                    (header::PRAGMA, "no-cache"),
                ],
                pack.strip_png.clone(),
            )
                .into_response();
        }
    }
    StatusCode::NOT_FOUND.into_response()
}

async fn api_info(State(st): State<Arc<AppState>>, Query(q): Query<WorldQuery>) -> Json<Value> {
    let wf = st.workflows.get_or_create(q.world.as_deref(), None);
    let (info, display_entities) = {
        let w = wf.world.read();
        (w.info(), w.display_entities.clone())
    };
    let (mod_count, mod_blocks, atlas_version, atlas_grid_cols) = {
        let m = st.mods.read();
        (m.mods.len(), m.blocks.len(), m.atlas_version, m.grid_cols)
    };
    let mut v = serde_json::to_value(info).unwrap();
    v["world_id"] = json!(wf.id);
    v["display_entities"] = serde_json::to_value(display_entities).unwrap();
    v["mods"] = json!({
        "mod_count": mod_count,
        "mod_blocks": mod_blocks,
        "atlas_version": atlas_version,
        "atlas_grid_cols": atlas_grid_cols,
    });
    v["gpu"] = serde_json::to_value(crate::gpu::gpu_status()).unwrap();
    v["tcp_weak_port"] = json!(st.tcp_port);
    Json(v)
}

async fn api_gpu() -> Json<Value> {
    Json(serde_json::to_value(crate::gpu::gpu_status()).unwrap())
}

async fn api_minimap_png(State(st): State<Arc<AppState>>, Query(q): Query<WorldQuery>) -> Response {
    let wf = st.workflows.get_or_create(q.world.as_deref(), None);
    let size = q.size.unwrap_or(240).clamp(96, 512);
    let (png, bounds) = {
        let w = wf.world.read();
        render_minimap_png(&w, size)
    };
    let mut h = HeaderMap::new();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("image/png"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let Ok(hv) = HeaderValue::from_str(&format!("{},{},{},{}", bounds[0], bounds[1], bounds[2], bounds[3])) {
        h.insert("X-Minimap-Bounds", hv);
    }
    (StatusCode::OK, h, png).into_response()
}

async fn api_regions(State(st): State<Arc<AppState>>, Query(q): Query<WorldQuery>) -> Response {
    let wf = st.workflows.get_or_create(q.world.as_deref(), None);
    let locks: Vec<_> = wf.world.read().region_locks.values().cloned().collect();
    Json(json!({ "world_id": wf.id, "regions": locks })).into_response()
}

async fn api_get_annotations(State(st): State<Arc<AppState>>, Query(q): Query<WorldQuery>) -> Response {
    let wf = st.workflows.get_or_create(q.world.as_deref(), None);
    let anns = wf.world.read().annotations.clone();
    Json(json!({ "world_id": wf.id, "annotations": anns })).into_response()
}

async fn api_add_annotation(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(body): Json<Value>,
) -> Response {
    let wid = body.get("world_id").and_then(|v| v.as_str()).or(q.world.as_deref());
    let wf = st.workflows.get_or_create(wid, None);
    let x = body.get("x").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
    let y = body.get("y").and_then(|v| v.as_i64()).unwrap_or(64) as i32;
    let z = body.get("z").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
    let x1 = body.get("x1").and_then(|v| v.as_i64()).map(|v| v as i32);
    let y1 = body.get("y1").and_then(|v| v.as_i64()).map(|v| v as i32);
    let z1 = body.get("z1").and_then(|v| v.as_i64()).map(|v| v as i32);
    let note = body.get("note").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let cam = body.get("camera_pos").and_then(|v| v.as_array()).and_then(|a| {
        if a.len() == 3 {
            Some([
                a[0].as_f64().unwrap_or(0.0) as f32,
                a[1].as_f64().unwrap_or(100.0) as f32,
                a[2].as_f64().unwrap_or(0.0) as f32,
            ])
        } else {
            None
        }
    });

    let (ann, all) = {
        let mut w = wf.world.write();
        let id = format!("pin-{}-{}", now_unix() % 100000, w.annotations.len() + 1);
        let a = crate::world::SpatialAnnotation {
            id,
            x,
            y,
            z,
            x1,
            y1,
            z1,
            note,
            camera_pos: cam,
            created_at: now_unix(),
            resolved: false,
        };
        w.annotations.push(a.clone());
        w.revision = w.revision.wrapping_add(1);
        (a, w.annotations.clone())
    };
    let _ = wf.tx_ws.send(WsEvent::Text(
        json!({ "type": "annotations_updated", "world_id": wf.id, "annotations": all }).to_string(),
    ));
    Json(json!({ "ok": true, "world_id": wf.id, "annotation": ann, "annotations": all })).into_response()
}

async fn api_delete_annotation(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Query(q): Query<WorldQuery>,
) -> Response {
    let wf = st.workflows.get_or_create(q.world.as_deref(), None);
    let all = {
        let mut w = wf.world.write();
        w.annotations.retain(|a| a.id != id);
        w.annotations.clone()
    };
    let _ = wf.tx_ws.send(WsEvent::Text(
        json!({ "type": "annotations_updated", "world_id": wf.id, "annotations": all }).to_string(),
    ));
    Json(json!({ "ok": true, "annotations": all })).into_response()
}

async fn api_clear_annotations(State(st): State<Arc<AppState>>, Query(q): Query<WorldQuery>) -> Response {
    let wf = st.workflows.get_or_create(q.world.as_deref(), None);
    {
        let mut w = wf.world.write();
        w.annotations.clear();
    }
    let _ = wf.tx_ws.send(WsEvent::Text(
        json!({ "type": "annotations_updated", "world_id": wf.id, "annotations": [] }).to_string(),
    ));
    Json(json!({ "ok": true })).into_response()
}

// ---------------------------------------------------------------------------
// v0.8.0 Mod .jar Management & Mixed Vanilla+Mod Block Catalog Endpoints
// ---------------------------------------------------------------------------
#[derive(Deserialize, Default)]
struct ModImportQuery {
    filename: Option<String>,
    local_path: Option<String>,
}

#[derive(Deserialize, Default)]
struct ModBlocksQuery {
    namespace: Option<String>,
    query: Option<String>,
    shape: Option<String>,
    color: Option<String>,
    limit: Option<usize>,
    offset: Option<usize>,
}

async fn api_list_mods(State(st): State<Arc<AppState>>) -> Response {
    let m = st.mods.read();
    Json(json!({
        "ok": true,
        "mods": m.mods,
        "total_mods": m.mods.len(),
        "total_mod_blocks": m.blocks.len(),
        "custom_head_count": m.custom_heads.len(),
        "atlas_grid_cols": m.grid_cols,
        "atlas_px": m.atlas_px,
        "atlas_version": m.atlas_version,
        "mods_dir": m.mods_dir.to_string_lossy(),
    }))
    .into_response()
}

async fn api_list_custom_heads(State(st): State<Arc<AppState>>) -> Response {
    let m = st.mods.read();
    let heads: Vec<Value> = m
        .custom_heads
        .values()
        .map(|rh| {
            json!({
                "id": rh.def.id,
                "name": rh.def.name,
                "category": rh.def.category,
                "material": rh.def.material,
                "emissive": rh.def.emissive,
                "has_hat": rh.hat_tiles.is_some(),
                "avg_rgb": rh.def.avg_rgb,
                "face_tiles": rh.face_tiles,
                "hat_tiles": rh.hat_tiles,
            })
        })
        .collect();
    Json(json!({
        "ok": true,
        "count": heads.len(),
        "atlas_version": m.atlas_version,
        "atlas_grid_cols": m.grid_cols,
        "atlas_px": m.atlas_px,
        "heads": heads,
    }))
    .into_response()
}

async fn api_import_mod(
    State(st): State<Arc<AppState>>,
    Query(q): Query<ModImportQuery>,
    body: Bytes,
) -> Response {
    let mods_arc = st.mods.clone();
    let local_path = q.local_path.clone().filter(|s| !s.trim().is_empty());
    let fname = q.filename.clone().unwrap_or_else(|| "mod.jar".to_string());

    let res = tokio::task::spawn_blocking(move || {
        let mut reg = mods_arc.write();
        if let Some(lp) = local_path {
            reg.import_from_local_path(&lp)
        } else if !body.is_empty() {
            reg.import_jar_bytes(&body, &fname).map(|r| vec![r])
        } else {
            Err("未收到 .jar 模组数据（请拖入 .jar 文件或提供 local_path）".to_string())
        }
    })
    .await;

    match res {
        Ok(Ok(reports)) => {
            let (grid_cols, version) = st.workflows.sync_all_worlds_with_mods();
            let (total_mods, total_blocks) = {
                let m = st.mods.read();
                (m.mods.len(), m.blocks.len())
            };
            Json(json!({
                "ok": true,
                "imported": reports,
                "total_mods": total_mods,
                "total_mod_blocks": total_blocks,
                "atlas_grid_cols": grid_cols,
                "atlas_version": version,
            }))
            .into_response()
        }
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": format!("模组解析任务异常: {}", e) })),
        )
            .into_response(),
    }
}

async fn api_search_mod_blocks(
    State(st): State<Arc<AppState>>,
    Query(q): Query<ModBlocksQuery>,
) -> Response {
    let m = st.mods.read();
    let res = m.search_blocks(
        q.namespace.as_deref(),
        q.query.as_deref(),
        q.shape.as_deref(),
        q.color.as_deref(),
        q.limit.unwrap_or(60),
        q.offset.unwrap_or(0),
    );
    Json(res).into_response()
}

async fn api_delete_mod(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    let mods_arc = st.mods.clone();
    let target = id.clone();
    let res = tokio::task::spawn_blocking(move || {
        let mut reg = mods_arc.write();
        reg.remove_mod(&target)
    })
    .await;

    match res {
        Ok(Ok(true)) => {
            let (grid_cols, version) = st.workflows.sync_all_worlds_with_mods();
            let m = st.mods.read();
            Json(json!({
                "ok": true,
                "removed": id,
                "mods": m.mods,
                "total_mod_blocks": m.blocks.len(),
                "atlas_grid_cols": grid_cols,
                "atlas_version": version,
            }))
            .into_response()
        }
        Ok(Ok(false)) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": format!("未找到模组 '{}'", id) })),
        )
            .into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": format!("移除模组异常: {}", e) })),
        )
            .into_response(),
    }
}

// ---------------------------------------------------------------------------
// v0.8.0 Display Entities REST Endpoints (MC 1.21.11 Opt-In Special Effects!)
// ---------------------------------------------------------------------------
async fn api_list_display_entities(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
) -> Response {
    let wf = st.workflows.get_or_create(q.world.as_deref(), None);
    let list = wf.world.read().display_entities.clone();
    Json(json!({
        "ok": true,
        "world_id": wf.id,
        "count": list.len(),
        "display_entities": list,
    }))
    .into_response()
}

async fn api_spawn_display_entities(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(body): Json<Value>,
) -> Response {
    match execute_tool(st, "ouranix_spawn_display_entities", &body, q.world.as_deref()).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
    }
}

async fn api_clear_display_entities(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    body: Option<Json<Value>>,
) -> Response {
    let args = body.map(|b| b.0).unwrap_or_else(|| json!({ "all": true }));
    match execute_tool(st, "ouranix_clear_display_entities", &args, q.world.as_deref()).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
    }
}

// ---------------------------------------------------------------------------
// v1.0.0 Interactive Display Entity Micro-Sculpt Studio Endpoints
// ---------------------------------------------------------------------------
async fn api_update_display_entity(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(req): Json<crate::variants::DisplayUpdateReq>,
) -> Response {
    let wid = req.world_id.as_deref().or(q.world.as_deref());
    let wf = st.workflows.get_or_create(wid, None);
    let res = {
        let mut w = wf.world.write();
        match crate::variants::update_display_entity(&mut w, &req) {
            Ok(ent) => Ok((ent, w.info(), w.display_entities.clone())),
            Err(e) => Err(e),
        }
    };
    match res {
        Ok((ent, info, displays)) => {
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({
                    "type": "display_entities_updated",
                    "world_id": wf.id,
                    "display_entities": displays,
                    "info": info,
                })
                .to_string(),
            ));
            Json(json!({ "ok": true, "entity": ent, "display_entities": displays, "info": info })).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
    }
}

async fn api_delete_display_entity(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(body): Json<Value>,
) -> Response {
    let wid = body.get("world_id").and_then(|v| v.as_str()).or(q.world.as_deref());
    let id = body.get("id").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    if id.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": "缺少展示实体 id" }))).into_response();
    }
    let wf = st.workflows.get_or_create(wid, None);
    let (removed, info, displays) = {
        let mut w = wf.world.write();
        w.begin_tx("删除展示实体", false);
        let rm = w.retain_display_entities(|d| d.id != id);
        w.commit_tx();
        (rm, w.info(), w.display_entities.clone())
    };
    let _ = wf.tx_ws.send(WsEvent::Text(
        json!({
            "type": "display_entities_updated",
            "world_id": wf.id,
            "display_entities": displays,
            "info": info,
        })
        .to_string(),
    ));
    Json(json!({ "ok": true, "removed": removed, "display_entities": displays, "info": info })).into_response()
}

async fn api_mirror_display_entities(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(req): Json<crate::variants::DisplayMirrorReq>,
) -> Response {
    let wid = req.world_id.as_deref().or(q.world.as_deref());
    let wf = st.workflows.get_or_create(wid, None);
    let res = {
        let mut w = wf.world.write();
        match crate::variants::mirror_or_duplicate_display_entities(&mut w, &req) {
            Ok(created) => Ok((created, w.info(), w.display_entities.clone())),
            Err(e) => Err(e),
        }
    };
    match res {
        Ok((created, info, displays)) => {
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({
                    "type": "display_entities_updated",
                    "world_id": wf.id,
                    "display_entities": displays,
                    "info": info,
                })
                .to_string(),
            ));
            Json(json!({
                "ok": true,
                "created_count": created.len(),
                "created": created,
                "display_entities": displays,
                "info": info
            }))
            .into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
    }
}

async fn api_display_entities_mcfunction(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(req): Json<crate::variants::DisplayMcFunctionReq>,
) -> Response {
    let wid = req.world_id.as_deref().or(q.world.as_deref());
    let wf = st.workflows.get_or_create(wid, None);
    let (commands, mc_ver) = {
        let w = wf.world.read();
        (crate::variants::generate_creative_mcfunction(&w, &req), w.mc_version.as_str().to_string())
    };
    Json(json!({
        "ok": true,
        "mc_version": mc_ver,
        "commands": commands,
        "line_count": commands.lines().count(),
    }))
    .into_response()
}

// ---------------------------------------------------------------------------
// v1.0.0 Perceptual CIELAB Hex Color Gradient Engine & Painterly Region Paint
// ---------------------------------------------------------------------------
async fn api_color_solve_gradient(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(req): Json<crate::color_gradient::SolveGradientReq>,
) -> Response {
    let wid = req.world_id.as_deref().or(q.world.as_deref());
    let wf = st.workflows.get_or_create(wid, None);
    let res = {
        let w = wf.world.read();
        crate::color_gradient::solve_color_gradient(&w, &req)
    };
    match res {
        Ok(solved) => Json(json!({ "ok": true, "result": solved })).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
    }
}

async fn api_color_paint_region(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(req): Json<crate::color_gradient::PaintGradientReq>,
) -> Response {
    let wid = req.world_id.as_deref().or(q.world.as_deref());
    let wf = st.workflows.get_or_create(wid, None);
    let res = {
        let mut w = wf.world.write();
        match crate::color_gradient::paint_gradient_region(&mut w, &req) {
            Ok((rep, dirty)) => Ok((rep, dirty, w.info())),
            Err(e) => Err(e),
        }
    };
    match res {
        Ok((rep, dirty, info)) => {
            if !dirty.is_empty() {
                broadcast_workflow_dirty(&st, &wf, dirty, "CIELAB 色号渐变涂装");
            }
            Json(json!({ "ok": true, "result": rep, "info": info })).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
    }
}

// ---------------------------------------------------------------------------
// v1.0.0 Region Design Variants (Branch Snapshots & Lossless Switching!)
// ---------------------------------------------------------------------------
async fn api_variants_list(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
) -> Response {
    let wf = st.workflows.get_or_create(q.world.as_deref(), None);
    let (list, active_id) = {
        let w = wf.world.read();
        (crate::variants::list_variants(&w), w.active_variant_id.clone())
    };
    Json(json!({
        "ok": true,
        "world_id": wf.id,
        "active_id": active_id,
        "count": list.len(),
        "variants": list,
    }))
    .into_response()
}

async fn api_variants_save(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(req): Json<crate::variants::SaveVariantReq>,
) -> Response {
    let wid = req.world_id.as_deref().or(q.world.as_deref());
    let wf = st.workflows.get_or_create(wid, None);
    let res = {
        let mut w = wf.world.write();
        match crate::variants::save_variant(&mut w, &req) {
            Ok(summary) => Ok((summary, crate::variants::list_variants(&w))),
            Err(e) => Err(e),
        }
    };
    match res {
        Ok((summary, list)) => {
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({ "type": "variants_updated", "world_id": wf.id, "variants": list }).to_string(),
            ));
            Json(json!({ "ok": true, "variant": summary, "variants": list })).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
    }
}

async fn api_variants_apply(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(req): Json<crate::variants::ApplyVariantReq>,
) -> Response {
    let wid = req.world_id.as_deref().or(q.world.as_deref());
    let wf = st.workflows.get_or_create(wid, None);
    let res = {
        let mut w = wf.world.write();
        match crate::variants::apply_variant(&mut w, &req.id) {
            Ok((summary, dirty)) => Ok((
                summary,
                dirty,
                w.info(),
                w.display_entities.clone(),
                crate::variants::list_variants(&w),
            )),
            Err(e) => Err(e),
        }
    };
    match res {
        Ok((summary, dirty, info, displays, list)) => {
            if !dirty.is_empty() {
                broadcast_workflow_dirty(&st, &wf, dirty, &format!("切换设计方案: {}", summary.name));
            }
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({
                    "type": "display_entities_updated",
                    "world_id": wf.id,
                    "display_entities": displays,
                    "info": info,
                })
                .to_string(),
            ));
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({ "type": "variants_updated", "world_id": wf.id, "variants": list }).to_string(),
            ));
            Json(json!({
                "ok": true,
                "variant": summary,
                "variants": list,
                "display_entities": displays,
                "info": info
            }))
            .into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
    }
}

async fn api_variants_rename(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(req): Json<crate::variants::RenameVariantReq>,
) -> Response {
    let wid = req.world_id.as_deref().or(q.world.as_deref());
    let wf = st.workflows.get_or_create(wid, None);
    let res = {
        let mut w = wf.world.write();
        match crate::variants::rename_variant(&mut w, &req.id, &req.name) {
            Ok(summary) => Ok((summary, crate::variants::list_variants(&w))),
            Err(e) => Err(e),
        }
    };
    match res {
        Ok((summary, list)) => Json(json!({ "ok": true, "variant": summary, "variants": list })).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
    }
}

async fn api_variants_delete(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(body): Json<Value>,
) -> Response {
    let wid = body.get("world_id").and_then(|v| v.as_str()).or(q.world.as_deref());
    let id = body.get("id").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let wf = st.workflows.get_or_create(wid, None);
    let res = {
        let mut w = wf.world.write();
        match crate::variants::delete_variant(&mut w, &id) {
            Ok(rem) => Ok((rem, crate::variants::list_variants(&w))),
            Err(e) => Err(e),
        }
    };
    match res {
        Ok((remaining, list)) => Json(json!({ "ok": true, "remaining": remaining, "variants": list })).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
    }
}

async fn api_variants_commit(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(req): Json<crate::variants::CommitVariantReq>,
) -> Response {
    let wid = req.world_id.as_deref().or(q.world.as_deref());
    let wf = st.workflows.get_or_create(wid, None);
    let res = {
        let mut w = wf.world.write();
        match crate::variants::commit_variant(&mut w, &req) {
            Ok((summary, dirty, pruned)) => Ok((
                summary,
                dirty,
                pruned,
                w.info(),
                w.display_entities.clone(),
                crate::variants::list_variants(&w),
            )),
            Err(e) => Err(e),
        }
    };
    match res {
        Ok((summary, dirty, pruned, info, displays, list)) => {
            if !dirty.is_empty() {
                broadcast_workflow_dirty(&st, &wf, dirty, &format!("敲定设计方案: {}", summary.name));
            }
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({
                    "type": "display_entities_updated",
                    "world_id": wf.id,
                    "display_entities": displays,
                    "info": info,
                })
                .to_string(),
            ));
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({ "type": "variants_updated", "world_id": wf.id, "variants": list }).to_string(),
            ));
            Json(json!({
                "ok": true,
                "variant": summary,
                "pruned": pruned,
                "variants": list,
                "info": info
            }))
            .into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
    }
}

// ============================================================================
// v0.10.0 Persistent 3D Structure Asset Library REST Endpoints (<root>/library/)
// ============================================================================
#[derive(Deserialize, Default)]
struct LibraryQuery {
    q: Option<String>,
    category: Option<String>,
    tree_path: Option<String>,
    depth: Option<usize>,
    tags: Option<String>,
    vanilla_only: Option<bool>,
    has_sockets: Option<bool>,
    limit: Option<usize>,
}

pub fn notify_library_updated(st: &AppState) {
    let cnt = st.library.read().index.len();
    if let Ok(msg) = serde_json::to_string(&json!({
        "type": "library_updated",
        "count": cnt,
    })) {
        let _ = st.workflows.tx_global.send(msg);
    }
}

async fn api_list_library(
    State(st): State<Arc<AppState>>,
    Query(q): Query<LibraryQuery>,
) -> Response {
    let lib = st.library.read();
    let tags: Vec<String> = q
        .tags
        .as_deref()
        .unwrap_or("")
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let tp_prefix = q.tree_path.as_deref().unwrap_or("").to_string();
    let sq = crate::library::AssetSearchQuery {
        query: q.q,
        category: q.category,
        tree_path: q.tree_path,
        tags,
        vanilla_only: q.vanilla_only.unwrap_or(false),
        has_sockets: q.has_sockets.unwrap_or(false),
        limit: q.limit.unwrap_or(100),
        ..Default::default()
    };
    let items = lib.search(&sq);
    let categories = lib.categories();
    let tree = lib.build_asset_tree(&tp_prefix, q.depth.unwrap_or(3));
    Json(json!({
        "ok": true,
        "total": lib.index.len(),
        "matched": items.len(),
        "categories": categories,
        "tree": tree,
        "library_dir": lib.library_dir.to_string_lossy(),
        "assets": items,
    }))
    .into_response()
}

async fn api_library_thumb(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    let clean = crate::library::sanitize_asset_id(&id);
    let path = st.library.read().thumb_path(&clean);
    match fs::read(&path) {
        Ok(bytes) => (
            [
                (header::CONTENT_TYPE, "image/png"),
                (header::CACHE_CONTROL, "no-cache"),
            ],
            bytes,
        )
            .into_response(),
        Err(_) => (StatusCode::NOT_FOUND, "Thumbnail not found").into_response(),
    }
}

async fn api_library_save(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(body): Json<Value>,
) -> Response {
    let mut args = body.clone();
    if let Some(obj) = args.as_object_mut() {
        obj.insert("action".into(), json!("save"));
    }
    match execute_tool(st, "ouranix_template", &args, q.world.as_deref()).await {
        Ok(v) => {
            if let Some(txt) = v.get("content").and_then(|c| c.get(0)).and_then(|x| x.get("text")).and_then(|t| t.as_str()) {
                if let Ok(parsed) = serde_json::from_str::<Value>(txt) {
                    return Json(parsed).into_response();
                }
            }
            Json(json!({ "ok": true, "result": v })).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
    }
}

#[derive(Deserialize, Default)]
struct LibImportQuery {
    filename: Option<String>,
    name: Option<String>,
    category: Option<String>,
    tree_path: Option<String>,
    tags: Option<String>,
}

async fn api_library_import(
    State(st): State<Arc<AppState>>,
    Query(q): Query<LibImportQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let ct = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_lowercase();

    if ct.contains("application/json") {
        let Ok(jv) = serde_json::from_slice::<Value>(&body) else {
            return (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": "Invalid JSON body" }))).into_response();
        };
        let mut args = jv;
        if let Some(obj) = args.as_object_mut() {
            obj.insert("action".into(), json!("import_file"));
        }
        return match execute_tool(st, "ouranix_template", &args, None).await {
            Ok(v) => {
                if let Some(txt) = v.get("content").and_then(|c| c.get(0)).and_then(|x| x.get("text")).and_then(|t| t.as_str()) {
                    if let Ok(parsed) = serde_json::from_str::<Value>(txt) {
                        return Json(parsed).into_response();
                    }
                }
                Json(json!({ "ok": true, "result": v })).into_response()
            }
            Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
        };
    }

    let fname = q.filename.unwrap_or_else(|| "uploaded.litematic".to_string());
    let is_zip = fname.to_lowercase().ends_with(".zip");
    let raw = body.to_vec();
    let lib_arc = st.library.clone();
    let mods_arc = st.mods.clone();
    let params = crate::library::SaveAssetParams {
        id: None,
        name: q.name.unwrap_or_default(),
        category: q.category.unwrap_or_else(|| "imported".to_string()),
        tree_path: q.tree_path,
        tags: q
            .tags
            .unwrap_or_default()
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        description: format!("Imported via Ouranix Studio ({})", fname),
        anchor: None,
        facing: Some("north".to_string()),
        sockets: Vec::new(),
        trim_air: true,
    };
    let res = tokio::task::spawn_blocking(move || {
        let mreg = mods_arc.read();
        let mut lib = lib_arc.write();
        if is_zip {
            lib.import_pack_zip(&raw, Some(&mreg))
        } else {
            lib.import_schematic_bytes_as_asset(&raw, &fname, params, Some(&mreg))
                .map(|m| vec![m])
        }
    })
    .await;

    match res {
        Ok(Ok(imported)) => {
            notify_library_updated(&st);
            Json(json!({
                "ok": true,
                "imported_count": imported.len(),
                "assets": imported,
            }))
            .into_response()
        }
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "ok": false, "error": e.to_string() }))).into_response(),
    }
}

async fn api_library_paste(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(mut body): Json<Value>,
) -> Response {
    if let Some(obj) = body.as_object_mut() {
        if !obj.contains_key("action") {
            obj.insert("action".into(), json!("paste"));
        }
        obj.insert("library".into(), json!(true));
    }
    match execute_tool(st, "ouranix_template", &body, q.world.as_deref()).await {
        Ok(v) => {
            if let Some(txt) = v.get("content").and_then(|c| c.get(0)).and_then(|x| x.get("text")).and_then(|t| t.as_str()) {
                if let Ok(parsed) = serde_json::from_str::<Value>(txt) {
                    return Json(parsed).into_response();
                }
            }
            Json(json!({ "ok": true, "result": v })).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
    }
}

async fn api_library_export_pack(
    State(st): State<Arc<AppState>>,
    Json(mut body): Json<Value>,
) -> Response {
    if let Some(obj) = body.as_object_mut() {
        obj.insert("action".into(), json!("export_pack"));
    }
    match execute_tool(st, "ouranix_template", &body, None).await {
        Ok(v) => {
            if let Some(txt) = v.get("content").and_then(|c| c.get(0)).and_then(|x| x.get("text")).and_then(|t| t.as_str()) {
                if let Ok(parsed) = serde_json::from_str::<Value>(txt) {
                    return Json(parsed).into_response();
                }
            }
            Json(json!({ "ok": true, "result": v })).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
    }
}

async fn api_library_delete(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    let deleted = {
        let mut lib = st.library.write();
        lib.delete(&id)
    };
    match deleted {
        Ok(ok) => {
            if ok {
                notify_library_updated(&st);
            }
            Json(json!({ "ok": ok, "deleted": id })).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
    }
}

async fn api_set_mc_version(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(body): Json<Value>,
) -> Response {
    let wid = body.get("world_id").and_then(|v| v.as_str()).or(q.world.as_deref());
    let ver_raw = body.get("mc_version").and_then(|v| v.as_str()).unwrap_or("1.21.11");
    let ver = match McVersion::parse(ver_raw) {
        Ok(v) => v,
        Err(e) => return (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
    };
    let convert_existing = body.get("convert_existing").and_then(|v| v.as_bool()).unwrap_or(true);
    let loader_opt = body.get("mod_loader").and_then(|v| v.as_str()).map(normalize_mod_loader);

    let wf = st.workflows.get_or_create(wid, None);
    let (converted, subs, dirty, info, displays) = {
        let mut w = wf.world.write();
        if let Some(ref ld) = loader_opt {
            w.mod_loader = ld.clone();
        }
        let (c, s, d) = w.set_mc_version(ver, convert_existing);
        (c, s, d, w.info(), w.display_entities.clone())
    };
    let act = if converted > 0 {
        format!("已切换至 MC {}（自动替换 {} 个不兼容方块）", ver.as_str(), converted)
    } else {
        format!("已切换目标版本为 MC {}", ver.as_str())
    };
    broadcast_workflow_dirty(&st, &wf, dirty, &act);
    let _ = wf.tx_ws.send(WsEvent::Text(
        json!({
            "type": "display_entities_updated",
            "world_id": wf.id,
            "display_entities": displays,
            "info": info,
        })
        .to_string(),
    ));
    {
        let mut uc = st.user_config.write();
        uc.default_mc_version = ver.as_str().to_string();
        let _ = uc.save_atomic(&st.config_path);
    }
    Json(json!({
        "ok": true,
        "world_id": wf.id,
        "mc_version": ver.as_str(),
        "data_version": ver.data_version(),
        "mod_loader": info.mod_loader,
        "converted_blocks": converted,
        "substitutions": subs,
        "world": info,
    }))
    .into_response()
}

async fn api_list_workflows(State(st): State<Arc<AppState>>) -> Json<Value> {
    Json(json!({
        "active_id": *st.workflows.active_id.read(),
        "port": st.port,
        "workflows": st.workflows.list_summaries(),
    }))
}

async fn api_create_workflow(State(st): State<Arc<AppState>>, Json(body): Json<Value>) -> Response {
    let title = body
        .get("title")
        .or_else(|| body.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("New_Workflow")
        .trim()
        .to_string();
    let raw_id = body
        .get("id")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| sanitize_world_id(s))
        .unwrap_or_else(|| {
            let base = sanitize_world_id(&title);
            if base == "default" {
                format!("wf-{}", now_unix() % 100000)
            } else {
                base
            }
        });
    let wf = st.workflows.get_or_create(Some(&raw_id), Some(&title));
    *wf.title.write() = title.clone();
    wf.world.write().name = title;
    let _ = st.workflows.set_active(&wf.id);
    Json(json!({
        "ok": true,
        "world_id": wf.id,
        "mcp_url": format!("http://127.0.0.1:{}/mcp?world={}", st.port, wf.id),
        "workflows": st.workflows.list_summaries(),
    }))
    .into_response()
}

async fn api_select_workflow(State(st): State<Arc<AppState>>, AxumPath(id): AxumPath<String>) -> Response {
    match st.workflows.set_active(&id) {
        Ok(wf) => {
            {
                let mut uc = st.user_config.write();
                uc.last_world_id = Some(wf.id.clone());
                let _ = uc.save_atomic(&st.config_path);
            }
            Json(json!({
                "ok": true,
                "active_id": wf.id,
                "workflows": st.workflows.list_summaries(),
            }))
            .into_response()
        }
        Err(e) => (StatusCode::NOT_FOUND, Json(json!({ "error": e }))).into_response(),
    }
}

async fn api_save_workflow(State(st): State<Arc<AppState>>, AxumPath(id): AxumPath<String>) -> Response {
    match st.workflows.save_workflow(Some(&id)) {
        Ok(meta) => Json(json!({
            "ok": true,
            "saved": meta,
            "workflows": st.workflows.list_summaries(),
        }))
        .into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e }))).into_response(),
    }
}

async fn api_load_workflow(State(st): State<Arc<AppState>>, AxumPath(id): AxumPath<String>) -> Response {
    match st.workflows.load_workflow(&id) {
        Ok((wf, dirty)) => {
            let _ = st.workflows.set_active(&wf.id);
            let info = wf.world.read().info();
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({ "type": "world_reset", "world_id": wf.id, "info": info, "activity": "已重新加载保存进度" })
                    .to_string(),
            ));
            broadcast_workflow_dirty(&st, &wf, dirty, "已从保存快照加载");
            Json(json!({
                "ok": true,
                "world_id": wf.id,
                "workflows": st.workflows.list_summaries(),
            }))
            .into_response()
        }
        Err(e) => (StatusCode::NOT_FOUND, Json(json!({ "error": e }))).into_response(),
    }
}

async fn api_delete_workflow(State(st): State<Arc<AppState>>, AxumPath(id): AxumPath<String>) -> Response {
    match st.workflows.delete_workflow(&id) {
        Ok(()) => Json(json!({
            "ok": true,
            "active_id": *st.workflows.active_id.read(),
            "workflows": st.workflows.list_summaries(),
        }))
        .into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

async fn api_undo(State(st): State<Arc<AppState>>, Query(q): Query<WorldQuery>) -> Response {
    match execute_tool(st, "ouranix_undo", &json!({}), q.world.as_deref()).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => Json(json!({ "error": e })).into_response(),
    }
}

async fn api_redo(State(st): State<Arc<AppState>>, Query(q): Query<WorldQuery>) -> Response {
    match execute_tool(st, "ouranix_redo", &json!({}), q.world.as_deref()).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => Json(json!({ "error": e })).into_response(),
    }
}

async fn api_export(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    body: Option<Json<Value>>,
) -> Response {
    let wid = body
        .as_ref()
        .and_then(|b| b.get("world_id"))
        .and_then(|v| v.as_str())
        .or(q.world.as_deref());
    let name_ov = body
        .as_ref()
        .and_then(|b| b.get("name"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let auto_resolve = body
        .as_ref()
        .and_then(|b| b.get("auto_resolve"))
        .and_then(|v| v.as_bool())
        .unwrap_or(true);

    let ver_ov = match body.as_ref().and_then(|b| b.get("mc_version")).and_then(|v| v.as_str()) {
        Some(s) if !s.trim().is_empty() => match McVersion::parse(s) {
            Ok(v) => Some(v),
            Err(e) => return (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
        },
        _ => None,
    };

    let wf = st.workflows.get_or_create(wid, None);
    if auto_resolve {
        let (_, dirty) = {
            let mut w = wf.world.write();
            resolve_world(&mut w, None, true, true, true)
        };
        if !dirty.is_empty() {
            broadcast_workflow_dirty(&st, &wf, dirty, "自动校正楼梯/含水/树叶状态");
        }
    }
    if let Some(patch_dir) = body
        .as_ref()
        .and_then(|b| b.get("patch_world_dir"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        let backup = body
            .as_ref()
            .and_then(|b| b.get("backup"))
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        let res = {
            let w = wf.world.read();
            patch_world_mc_inplace(&w, std::path::Path::new(patch_dir), ver_ov, backup)
        };
        return match res {
            Ok(p) => Json(json!({ "ok": true, "world_id": wf.id, "patch": p })).into_response(),
            Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
        };
    }
    let res = {
        let w = wf.world.read();
        export_world_mc12111(&w, &st.exports_dir, &st.assets_dir, name_ov.as_deref(), ver_ov)
    };
    match res {
        Ok(exp) => Json(json!({
            "ok": true,
            "world_id": wf.id,
            "export": exp,
            "download_url": format!("/api/download/{}", exp.zip_filename)
        }))
        .into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn api_export_schem(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    body: Option<Json<Value>>,
) -> Response {
    let body_v = body.map(|b| b.0).unwrap_or_else(|| json!({}));
    let wid = body_v.get("world_id").and_then(|v| v.as_str()).or(q.world.as_deref());
    let name_ov = body_v.get("name").and_then(|v| v.as_str()).map(|s| s.to_string());
    let ver_ov = match body_v.get("mc_version").and_then(|v| v.as_str()) {
        Some(s) if !s.trim().is_empty() => match McVersion::parse(s) {
            Ok(v) => Some(v),
            Err(e) => return (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
        },
        _ => None,
    };
    let bounds = parse_bounds_opt(&body_v);
    let auto_resolve = body_v.get("auto_resolve").and_then(|v| v.as_bool()).unwrap_or(true);
    let wf = st.workflows.get_or_create(wid, None);
    if auto_resolve {
        let (_, dirty) = {
            let mut w = wf.world.write();
            resolve_world(&mut w, bounds, true, true, true)
        };
        if !dirty.is_empty() {
            broadcast_workflow_dirty(&st, &wf, dirty, "自动校正原版与模组方块连接状态");
        }
    }
    let res = {
        let w = wf.world.read();
        export_schem_v3(&w, bounds, &st.exports_dir, name_ov.as_deref(), ver_ov)
    };
    match res {
        Ok(sc) => Json(json!({
            "ok": true,
            "world_id": wf.id,
            "schem": sc,
            "download_url": format!("/api/download/{}", sc.filename)
        }))
        .into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

fn parse_bounds_opt(v: &Value) -> Option<[i32; 6]> {
    v.get("bounds").and_then(|b| b.as_array()).and_then(|a| {
        if a.len() == 6 {
            Some([
                a[0].as_i64().unwrap_or(0) as i32,
                a[1].as_i64().unwrap_or(0) as i32,
                a[2].as_i64().unwrap_or(0) as i32,
                a[3].as_i64().unwrap_or(0) as i32,
                a[4].as_i64().unwrap_or(0) as i32,
                a[5].as_i64().unwrap_or(0) as i32,
            ])
        } else {
            None
        }
    })
}

async fn api_export_litematic(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    body: Option<Json<Value>>,
) -> Response {
    let body_v = body.map(|b| b.0).unwrap_or_else(|| json!({}));
    let wid = body_v.get("world_id").and_then(|v| v.as_str()).or(q.world.as_deref());
    let name_ov = body_v.get("name").and_then(|v| v.as_str()).map(|s| s.to_string());
    let ver_ov = match body_v.get("mc_version").and_then(|v| v.as_str()) {
        Some(s) if !s.trim().is_empty() => match McVersion::parse(s) {
            Ok(v) => Some(v),
            Err(e) => return (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
        },
        _ => None,
    };
    let lit_ver_ov = body_v
        .get("litematic_version")
        .and_then(|v| v.as_i64())
        .map(|v| v as i32);
    let bounds = parse_bounds_opt(&body_v);
    let auto_resolve = body_v.get("auto_resolve").and_then(|v| v.as_bool()).unwrap_or(true);
    let wf = st.workflows.get_or_create(wid, None);
    if auto_resolve {
        let (_, dirty) = {
            let mut w = wf.world.write();
            resolve_world(&mut w, bounds, true, true, true)
        };
        if !dirty.is_empty() {
            broadcast_workflow_dirty(&st, &wf, dirty, "自动校正原版与模组方块连接状态");
        }
    }
    let res = {
        let w = wf.world.read();
        export_litematic_with_version(&w, bounds, &st.exports_dir, name_ov.as_deref(), ver_ov, lit_ver_ov)
    };
    match res {
        Ok(sc) => Json(json!({
            "ok": true,
            "world_id": wf.id,
            "litematic": sc,
            "download_url": format!("/api/download/{}", sc.filename)
        }))
        .into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

async fn api_export_schematic(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    body: Option<Json<Value>>,
) -> Response {
    let body_v = body.map(|b| b.0).unwrap_or_else(|| json!({}));
    let wid = body_v.get("world_id").and_then(|v| v.as_str()).or(q.world.as_deref());
    let name_ov = body_v.get("name").and_then(|v| v.as_str()).map(|s| s.to_string());
    let bounds = parse_bounds_opt(&body_v);
    let wf = st.workflows.get_or_create(wid, None);
    let res = {
        let w = wf.world.read();
        export_legacy_schematic(&w, bounds, &st.exports_dir, name_ov.as_deref())
    };
    match res {
        Ok(sc) => Json(json!({
            "ok": true,
            "world_id": wf.id,
            "schematic": sc,
            "download_url": format!("/api/download/{}", sc.filename)
        }))
        .into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

#[derive(Deserialize, Default)]
struct MapArtQuery {
    world: Option<String>,
    filename: Option<String>,
    maps_x: Option<u32>,
    maps_z: Option<u32>,
    mode: Option<String>,
    dither: Option<String>,
    preset: Option<String>,
    fit: Option<String>,
    brightness: Option<f32>,
    contrast: Option<f32>,
    saturation: Option<f32>,
    max_height: Option<i32>,
    ox: Option<i32>,
    oy: Option<i32>,
    oz: Option<i32>,
    align_grid: Option<bool>,
    clear_first: Option<bool>,
    support_block: Option<String>,
    noobline_block: Option<String>,
}

impl MapArtQuery {
    fn to_config(&self) -> MapArtConfig {
        let def = MapArtConfig::default();
        MapArtConfig {
            maps_x: self.maps_x.unwrap_or(def.maps_x),
            maps_z: self.maps_z.unwrap_or(def.maps_z),
            mode: self.mode.clone().unwrap_or(def.mode),
            dither: self.dither.clone().unwrap_or(def.dither),
            preset: self.preset.clone().unwrap_or(def.preset),
            fit: self.fit.clone().unwrap_or(def.fit),
            brightness: self.brightness.unwrap_or(def.brightness),
            contrast: self.contrast.unwrap_or(def.contrast),
            saturation: self.saturation.unwrap_or(def.saturation),
            max_height: self.max_height.unwrap_or(def.max_height),
            origin: [
                self.ox.unwrap_or(def.origin[0]),
                self.oy.unwrap_or(def.origin[1]),
                self.oz.unwrap_or(def.origin[2]),
            ],
            align_grid: self.align_grid.unwrap_or(def.align_grid),
            support_block: self.support_block.clone().unwrap_or(def.support_block),
            noobline_block: self.noobline_block.clone().unwrap_or(def.noobline_block),
            clear_first: self.clear_first.unwrap_or(def.clear_first),
        }
    }
}

async fn api_mapart_preview(
    State(_st): State<Arc<AppState>>,
    Query(q): Query<MapArtQuery>,
    body: Bytes,
) -> Response {
    if body.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Empty image payload" }))).into_response();
    }
    let cfg = q.to_config();
    match preview_mapart(&body, &cfg) {
        Ok(rep) => Json(json!({ "ok": true, "preview": rep })).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

async fn api_mapart_build(
    State(st): State<Arc<AppState>>,
    Query(q): Query<MapArtQuery>,
    body: Bytes,
) -> Response {
    if body.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Empty image payload" }))).into_response();
    }
    let cfg = q.to_config();
    let label = q
        .filename
        .as_deref()
        .and_then(|f| std::path::Path::new(f).file_stem().and_then(|s| s.to_str()))
        .unwrap_or("MapArt")
        .to_string();
    let wf = st.workflows.get_or_create(q.world.as_deref(), None);
    let res = {
        let mut w = wf.world.write();
        match build_mapart_in_world(&mut w, &body, &cfg, &label) {
            Ok((rep, dirty, removed)) => Ok((rep, dirty, removed, w.info())),
            Err(e) => Err(e),
        }
    };
    match res {
        Ok((rep, dirty, removed, info)) => {
            if cfg.clear_first {
                *wf.title.write() = info.name.clone();
                let _ = wf.tx_ws.send(WsEvent::Text(
                    json!({
                        "type": "world_reset",
                        "world_id": wf.id,
                        "removed": removed,
                        "info": info,
                        "activity": format!("已生成立体地图画 {} ({}x{})", label, rep.preview.maps_x, rep.preview.maps_z)
                    })
                    .to_string(),
                ));
            }
            broadcast_workflow_dirty(
                &st,
                &wf,
                dirty,
                &format!("立体地图画 {} ({}×{} · {}色)", label, rep.preview.maps_x, rep.preview.maps_z, rep.preview.palette_colors),
            );
            Json(json!({
                "ok": true,
                "world_id": wf.id,
                "report": rep,
                "world": info
            }))
            .into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

async fn api_voxel_bin(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    body: Bytes,
) -> Response {
    let label = q.label.unwrap_or_else(|| "程序化高精雕刻流".to_string());
    let wf = st.workflows.get_or_create(q.world.as_deref(), None);
    let wf_bg = wf.clone();
    let label_bg = label.clone();
    // Parse & validate OVOX payload completely off-lock on a blocking worker before touching `world.write()`!
    let res = tokio::task::spawn_blocking(move || -> Result<_, String> {
        let parsed = parse_ovox_bytes(&body)?;
        let mut w = wf_bg.world.write();
        let (rep, dirty) = apply_parsed_ovox(&mut w, &parsed, &label_bg);
        let info = w.info();
        Ok((rep, dirty, info))
    })
    .await;
    match res {
        Ok(Ok((rep, dirty, info))) => {
            broadcast_workflow_dirty(&st, &wf, dirty, &format!("Ouranix AI · {}", label));
            Json(json!({ "ok": true, "world_id": wf.id, "report": rep, "world": info })).into_response()
        }
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": format!("OVOX task failed: {}", e) }))).into_response(),
    }
}

#[derive(Deserialize, Default)]
struct ImportSchematicQuery {
    world: Option<String>,
    filename: Option<String>,
    ox: Option<i32>,
    oy: Option<i32>,
    oz: Option<i32>,
    rotate_y: Option<i32>,
    mirror_x: Option<bool>,
    mirror_z: Option<bool>,
    clear_first: Option<bool>,
    skip_air: Option<bool>,
    region: Option<String>,
}

async fn api_import_schematic(
    State(st): State<Arc<AppState>>,
    Query(q): Query<ImportSchematicQuery>,
    body: Bytes,
) -> Response {
    if body.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Empty schematic file" }))).into_response();
    }
    let fname = q
        .filename
        .as_deref()
        .unwrap_or("upload.litematic")
        .replace(['/', '\\'], "_");
    let opts = ImportOptions {
        offset: [q.ox.unwrap_or(0), q.oy.unwrap_or(64), q.oz.unwrap_or(0)],
        crop: None,
        clear_first: q.clear_first.unwrap_or(false),
        rotate_y: q.rotate_y.unwrap_or(0),
        mirror_x: q.mirror_x.unwrap_or(false),
        mirror_z: q.mirror_z.unwrap_or(false),
        skip_air: q.skip_air.unwrap_or(true),
        region: q.region.clone().filter(|s| !s.trim().is_empty()),
    };
    let wf = st.workflows.get_or_create(q.world.as_deref(), None);
    let wf_bg = wf.clone();
    let fname_bg = fname.clone();
    let opts_bg = opts.clone();
    // Decompress gzip/zlib & parse full NBT off-lock on a blocking worker before taking `world.write()`!
    let res = tokio::task::spawn_blocking(move || -> Result<_, String> {
        let parsed = parse_schematic_bytes_offlock(&body, &fname_bg)?;
        let mut w = wf_bg.world.write();
        let (rep, dirty, removed) = apply_parsed_schematic(&mut w, parsed, &opts_bg)?;
        Ok((rep, dirty, removed, w.info(), w.display_entities.clone()))
    })
    .await;
    match res {
        Ok(Ok((rep, dirty, removed, info, displays))) => {
            if opts.clear_first {
                *wf.title.write() = info.name.clone();
                let _ = wf.tx_ws.send(WsEvent::Text(
                    json!({
                        "type": "world_reset",
                        "world_id": wf.id,
                        "removed": removed,
                        "info": info,
                        "activity": format!("已导入 {} ({})", fname, rep.format)
                    })
                    .to_string(),
                ));
            }
            if !displays.is_empty() || opts.clear_first {
                let _ = wf.tx_ws.send(WsEvent::Text(
                    json!({
                        "type": "display_entities_updated",
                        "world_id": wf.id,
                        "display_entities": displays,
                        "info": info
                    })
                    .to_string(),
                ));
            }
            broadcast_workflow_dirty(&st, &wf, dirty, &format!("导入 {} ({})", fname, rep.format));
            Json(json!({
                "ok": true,
                "world_id": wf.id,
                "report": rep,
                "world": info
            }))
            .into_response()
        }
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": format!("Schematic import task failed: {}", e) }))).into_response(),
    }
}

async fn api_inspect_schematic_header(
    State(_st): State<Arc<AppState>>,
    Query(q): Query<ImportSchematicQuery>,
    body: Bytes,
) -> Response {
    if body.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Empty schematic file" }))).into_response();
    }
    let fname = q.filename.unwrap_or_else(|| "schematic.litematic".to_string());
    let res = tokio::task::spawn_blocking(move || inspect_schematic_header(&body, &fname)).await;
    match res {
        Ok(Ok(hdr)) => Json(json!({ "ok": true, "header": hdr })).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": format!("Header inspect task failed: {}", e) }))).into_response(),
    }
}

#[derive(Deserialize, Default)]
struct SurveyQuery {
    world: Option<String>,
    grid: Option<i32>,
}

async fn api_survey(State(st): State<Arc<AppState>>, Query(q): Query<SurveyQuery>) -> Response {
    let wf = st.workflows.get_or_create(q.world.as_deref(), None);
    let args = json!({ "grid": q.grid.unwrap_or(32) });
    let res = {
        let w = wf.world.read();
        crate::ops_geom::op_survey_map(&w, &args)
    };
    match res {
        Ok(v) => Json(v).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

async fn api_tool_direct(
    State(st): State<Arc<AppState>>,
    AxumPath(name): AxumPath<String>,
    Query(q): Query<WorldQuery>,
    Json(args): Json<Value>,
) -> Response {
    match execute_tool(st, &name, &args, q.world.as_deref()).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

#[derive(Deserialize, Default)]
struct DownloadQuery {
    inline: Option<u8>,
}

async fn api_studio_capabilities(State(_st): State<Arc<AppState>>) -> Response {
    let caps = crate::studio_render::studio_capabilities();
    Json(json!({ "ok": true, "capabilities": caps })).into_response()
}

static STUDIO_JOB_SEQ: AtomicU64 = AtomicU64::new(1);

async fn api_studio_render(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(body): Json<Value>,
) -> Response {
    let wid = body.get("world_id").and_then(|v| v.as_str()).or(q.world.as_deref());
    let req: crate::studio_render::StudioRenderRequest = match serde_json::from_value(body.clone()) {
        Ok(r) => r,
        Err(e) => return (StatusCode::BAD_REQUEST, Json(json!({ "error": format!("渲染参数错误: {}", e) }))).into_response(),
    };
    let wf = st.workflows.get_or_create(wid, None);
    let include_hist = req.mode.trim().eq_ignore_ascii_case("timelapse")
        || req.mode.trim().eq_ignore_ascii_case("growth");

    let (scratch, hist_steps, is_empty) = {
        let w = wf.world.read();
        let empty = w.chunks.values().all(|c| c.non_air == 0);
        (w.clone_for_studio(include_hist), w.undo_stack.len(), empty)
    };
    if is_empty {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "当前工作区没有任何方块，请先建造或导入建筑后再渲染！" })),
        )
            .into_response();
    }

    let seq = STUDIO_JOB_SEQ.fetch_add(1, Ordering::Relaxed);
    let job_id = format!("studio-{}-{}", now_unix(), seq);
    let init_status = crate::studio_render::StudioJobStatus {
        job_id: job_id.clone(),
        mode: req.mode.clone(),
        quality: req.quality.clone(),
        status: "running".to_string(),
        progress: 0.01,
        frame_cur: 0,
        frame_total: 1,
        stage: "正在初始化电影级 GPU 渲染工坊...".to_string(),
        encoder: "initializing".to_string(),
        filename: String::new(),
        path: String::new(),
        download_url: String::new(),
        width: req.width.unwrap_or(1920),
        height: req.height.unwrap_or(1080),
        fps: req.fps.unwrap_or(60),
        duration_sec: req.duration_sec.unwrap_or(8.0),
        size_mb: 0.0,
        elapsed_sec: 0.0,
        history_steps: hist_steps,
        timelapse_strategy: req.timelapse_strategy.clone(),
        gpu_renderer: crate::gpu::gpu_status().adapter_name,
        error: None,
    };

    {
        let mut map = st.studio_jobs.write();
        // Keep last 24 jobs in memory
        if map.len() > 24 {
            if let Some(oldest) = map.keys().next().cloned() {
                map.remove(&oldest);
            }
        }
        map.insert(job_id.clone(), init_status.clone());
    }

    let jobs_arc = st.studio_jobs.clone();
    let exports_dir = st.exports_dir.clone();
    let jid_bg = job_id.clone();
    tokio::task::spawn_blocking(move || {
        if let Err(err) = crate::studio_render::execute_studio_render(
            scratch,
            &exports_dir,
            &req,
            &jid_bg,
            Some(jobs_arc.clone()),
        ) {
            let mut map = jobs_arc.write();
            if let Some(s) = map.get_mut(&jid_bg) {
                s.status = "error".to_string();
                s.stage = "渲染失败".to_string();
                s.error = Some(err);
            }
        }
    });

    Json(json!({ "ok": true, "job_id": job_id, "job": init_status })).into_response()
}

async fn api_studio_job(
    State(st): State<Arc<AppState>>,
    AxumPath(job_id): AxumPath<String>,
) -> Response {
    let found = st.studio_jobs.read().get(&job_id).cloned();
    match found {
        Some(job) => Json(json!({ "ok": true, "job": job })).into_response(),
        None => (StatusCode::NOT_FOUND, Json(json!({ "error": "Render job not found" }))).into_response(),
    }
}

// ============================================================================
// PRO v0.11.0: GLB 3D MESH EXPORT + SURVIVAL BOM + AUTO-BUILD DATAPACK + 3D SCULPT BRUSH
// ============================================================================

async fn api_export_glb(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    body: Option<Json<Value>>,
) -> Response {
    let body_v = body.map(|b| b.0).unwrap_or_else(|| json!({}));
    let wid = body_v.get("world_id").and_then(|v| v.as_str()).or(q.world.as_deref());
    let name_ov = body_v.get("name").and_then(|v| v.as_str()).map(|s| s.to_string());
    let center_origin = body_v.get("center_origin").and_then(|v| v.as_bool()).unwrap_or(true);
    let bounds = parse_bounds_opt(&body_v);
    let wf = st.workflows.get_or_create(wid, None);
    let atlas_bytes = st.mods.read().atlas_png_bytes.clone();
    let exports_dir = st.exports_dir.clone();

    let world_clone = {
        let w = wf.world.read();
        w.clone_for_studio(false)
    };
    let export_name = name_ov.unwrap_or_else(|| world_clone.name.clone());
    let res = tokio::task::spawn_blocking(move || {
        crate::export_glb::export_glb(
            &world_clone,
            &exports_dir,
            &export_name,
            bounds,
            center_origin,
            if atlas_bytes.is_empty() { None } else { Some(&atlas_bytes) },
        )
    })
    .await;

    match res {
        Ok(Ok(info)) => Json(json!({
            "ok": true,
            "filename": info.filename,
            "download_url": format!("/api/download/{}", info.filename),
            "result": info
        }))
        .into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": format!("导出线程错误: {}", e) }))).into_response(),
    }
}

async fn api_material_list(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
) -> Response {
    let wf = st.workflows.get_or_create(q.world.as_deref(), None);
    let rep = {
        let w = wf.world.read();
        crate::export_glb::compute_material_list(&w, None)
    };
    Json(json!({ "ok": true, "report": rep })).into_response()
}

async fn api_export_bom(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    body: Option<Json<Value>>,
) -> Response {
    let body_v = body.map(|b| b.0).unwrap_or_else(|| json!({}));
    let wid = body_v.get("world_id").and_then(|v| v.as_str()).or(q.world.as_deref());
    let format = body_v.get("format").and_then(|v| v.as_str()).unwrap_or("md");
    let bounds = parse_bounds_opt(&body_v);
    let wf = st.workflows.get_or_create(wid, None);
    let w = wf.world.read();
    let name = body_v
        .get("name")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| w.name.clone());
    match crate::export_glb::export_bom_file(&w, &st.exports_dir, &name, format, bounds) {
        Ok((path, filename, rep)) => Json(json!({
            "ok": true,
            "path": path,
            "filename": filename,
            "download_url": format!("/api/download/{}", filename),
            "summary": {
                "total_blocks": rep.total_blocks,
                "total_items": rep.total_items,
                "unique_materials": rep.unique_materials,
                "total_stacks": rep.total_stacks,
                "total_shulker_boxes": rep.total_shulker_boxes
            }
        }))
        .into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

async fn api_export_datapack(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    body: Option<Json<Value>>,
) -> Response {
    let body_v = body.map(|b| b.0).unwrap_or_else(|| json!({}));
    let wid = body_v.get("world_id").and_then(|v| v.as_str()).or(q.world.as_deref());
    let name_ov = body_v.get("name").and_then(|v| v.as_str()).map(|s| s.to_string());
    let ver_ov = match body_v.get("mc_version").and_then(|v| v.as_str()) {
        Some(s) if !s.trim().is_empty() => match McVersion::parse(s) {
            Ok(v) => Some(v),
            Err(e) => return (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
        },
        _ => None,
    };
    let blocks_per_tick = body_v
        .get("blocks_per_tick")
        .and_then(|v| v.as_u64())
        .unwrap_or(128) as usize;
    let order = body_v
        .get("order")
        .and_then(|v| v.as_str())
        .unwrap_or("auto")
        .to_string();
    let sound_fx = body_v.get("sound_fx").and_then(|v| v.as_bool()).unwrap_or(true);
    let bounds = parse_bounds_opt(&body_v);

    let wf = st.workflows.get_or_create(wid, None);
    let exports_dir = st.exports_dir.clone();
    let (world_clone, target_ver, export_name) = {
        let w = wf.world.read();
        let tv = ver_ov.unwrap_or(w.mc_version);
        let nm = name_ov.unwrap_or_else(|| w.name.clone());
        let need_hist = order.eq_ignore_ascii_case("auto") || order.eq_ignore_ascii_case("history");
        (w.clone_for_studio(need_hist), tv, nm)
    };

    let res = tokio::task::spawn_blocking(move || {
        crate::export_datapack::export_build_datapack(
            &world_clone,
            &exports_dir,
            &export_name,
            target_ver,
            blocks_per_tick,
            &order,
            sound_fx,
            bounds,
        )
    })
    .await;

    match res {
        Ok(Ok(info)) => Json(json!({
            "ok": true,
            "filename": info.filename,
            "download_url": format!("/api/download/{}", info.filename),
            "result": info
        }))
        .into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": format!("导出数据包线程错误: {}", e) }))).into_response(),
    }
}

#[derive(Deserialize, Default)]
struct BlockAtQuery {
    world: Option<String>,
    x: i32,
    y: i32,
    z: i32,
}

async fn api_block_at(
    State(st): State<Arc<AppState>>,
    Query(q): Query<BlockAtQuery>,
) -> Response {
    let wf = st.workflows.get_or_create(q.world.as_deref(), None);
    let w = wf.world.read();
    let id = w.get_id(q.x, q.y, q.z);
    let vis = w.palette.vis(id);
    Json(json!({
        "ok": true,
        "pos": [q.x, q.y, q.z],
        "is_air": id == 0,
        "block": vis.full_spec,
        "base_name": vis.base_name,
        "tile": vis.side_tile.max(vis.top_tile)
    }))
    .into_response()
}

#[derive(Deserialize, Default)]
struct BlockSearchQuery {
    world: Option<String>,
    q: Option<String>,
    limit: Option<usize>,
}

async fn api_blocks_search(
    State(st): State<Arc<AppState>>,
    Query(q): Query<BlockSearchQuery>,
) -> Response {
    let wf = st.workflows.get_or_create(q.world.as_deref(), None);
    let w = wf.world.read();
    let rows = w.palette.search_blocks(q.q.as_deref().unwrap_or(""), q.limit.unwrap_or(48));
    let items: Vec<Value> = rows
        .into_iter()
        .map(|(id, tile, is_modded)| json!({ "id": id, "tile": tile, "is_modded": is_modded }))
        .collect();
    Json(json!({ "ok": true, "items": items })).into_response()
}

async fn api_brush_apply(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(req): Json<crate::sculpt_tools::BrushApplyReq>,
) -> Response {
    let wid = req.world_id.as_deref().or(q.world.as_deref());
    let wf = st.workflows.get_or_create(wid, None);
    let result = {
        let mut w = wf.world.write();
        crate::sculpt_tools::apply_voxel_brush_ex(&mut w, &req)
            .map(|(changed, dirty, resolved)| (changed, dirty, resolved, w.undo_stack.len()))
    };

    match result {
        Ok((changed, dirty, resolved, undo_depth)) => {
            if !dirty.is_empty() {
                let act = format!("手修笔刷 {} ({} 块)", req.tool, changed);
                broadcast_workflow_dirty(&st, &wf, dirty, &act);
            }
            Json(json!({
                "ok": true,
                "changed": changed,
                "tool": req.tool,
                "block": resolved,
                "pos": req.pos,
                "undo_depth": undo_depth
            }))
            .into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

async fn api_selection_transform(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(req): Json<crate::sculpt_tools::SelectionTransformReq>,
) -> Response {
    let wid = req.world_id.as_deref().or(q.world.as_deref());
    let wf = st.workflows.get_or_create(wid, None);
    let res = {
        let mut w = wf.world.write();
        crate::sculpt_tools::apply_selection_transform(&mut w, &req)
    };
    match res {
        Ok((info, dirty)) => {
            if !dirty.is_empty() {
                broadcast_workflow_dirty(&st, &wf, dirty, &format!("选区变换 {}", info.action));
            }
            Json(json!({ "ok": true, "result": info })).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

#[derive(Deserialize)]
struct PosWorldQuery {
    x: i32,
    y: i32,
    z: i32,
    world: Option<String>,
}

async fn api_debug_stick_inspect(
    State(st): State<Arc<AppState>>,
    Query(q): Query<PosWorldQuery>,
) -> Response {
    let wf = st.workflows.get_or_create(q.world.as_deref(), None);
    let w = wf.world.read();
    match crate::sculpt_tools::inspect_debug_stick(&w, [q.x, q.y, q.z]) {
        Ok(info) => Json(json!({ "ok": true, "info": info })).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

async fn api_debug_stick_cycle(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(req): Json<crate::sculpt_tools::DebugStickReq>,
) -> Response {
    let wid = req.world_id.as_deref().or(q.world.as_deref());
    let wf = st.workflows.get_or_create(wid, None);
    let res = {
        let mut w = wf.world.write();
        crate::sculpt_tools::apply_debug_stick(&mut w, &req)
    };
    match res {
        Ok((info, dirty)) => {
            if !dirty.is_empty() {
                broadcast_workflow_dirty(&st, &wf, dirty, &format!("调试棒 {}", info.full_spec));
            }
            Json(json!({ "ok": true, "info": info })).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

async fn api_sculpt_loft(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(req): Json<crate::sculpt_tools::PathLoftReq>,
) -> Response {
    let wid = req.world_id.as_deref().or(q.world.as_deref());
    let wf = st.workflows.get_or_create(wid, None);
    let res = {
        let mut w = wf.world.write();
        crate::sculpt_tools::apply_path_loft(&mut w, &req)
    };
    match res {
        Ok((info, dirty)) => {
            if !dirty.is_empty() {
                broadcast_workflow_dirty(&st, &wf, dirty, &format!("截面沿曲线放样 ({} 块)", info.blocks_placed));
            }
            Json(json!({ "ok": true, "result": info })).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

async fn api_arch_build(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(body): Json<Value>,
) -> Response {
    let wid = body.get("world_id").and_then(|v| v.as_str()).or(q.world.as_deref());
    let wf = st.workflows.get_or_create(wid, None);
    let mode = body.get("mode").and_then(|v| v.as_str()).unwrap_or("parametric_roof").trim().to_lowercase();
    let res: Result<(String, HashSet<(i32, i32)>, usize), String> = {
        let mut w = wf.world.write();
        if mode == "rotated" || mode == "build_rotated" {
            crate::ops_geom::op_build_rotated(&mut w, &body).map(|d| ("斜向无破洞构筑".to_string(), d, w.undo_stack.len()))
        } else {
            let mut args = body.clone();
            if args.get("kind").is_none() {
                args["kind"] = json!(mode);
            }
            crate::ops::op_build_structure(&mut w, &args)
                .map(|dirty| (format!("建筑几何求解 {}", mode), dirty, w.undo_stack.len()))
        }
    };
    match res {
        Ok((label, dirty, undo_depth)) => {
            let n = dirty.len();
            if !dirty.is_empty() {
                broadcast_workflow_dirty(&st, &wf, dirty, &label);
            }
            let info = wf.world.read().info();
            Json(json!({ "ok": true, "label": label, "dirty_chunks": n, "undo_depth": undo_depth, "world": info })).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

async fn api_export_html(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    body: Option<Json<Value>>,
) -> Response {
    let body_v = body.map(|b| b.0).unwrap_or_else(|| json!({}));
    let wid = body_v.get("world_id").and_then(|v| v.as_str()).or(q.world.as_deref());
    let name_ov = body_v.get("name").and_then(|v| v.as_str()).map(|s| s.to_string());
    let bounds = parse_bounds_opt(&body_v);
    let wf = st.workflows.get_or_create(wid, None);
    let atlas_bytes = st.mods.read().atlas_png_bytes.clone();
    let exports_dir = st.exports_dir.clone();
    let world_clone = {
        let w = wf.world.read();
        w.clone_for_studio(false)
    };
    let export_name = name_ov.unwrap_or_else(|| world_clone.name.clone());
    let res = tokio::task::spawn_blocking(move || {
        crate::export_html::export_showcase_html(
            &world_clone,
            &exports_dir,
            &export_name,
            bounds,
            if atlas_bytes.is_empty() { None } else { Some(&atlas_bytes) },
        )
    })
    .await;

    match res {
        Ok(Ok(info)) => Json(json!({
            "ok": true,
            "filename": info.filename,
            "download_url": format!("/api/download/{}", info.filename),
            "result": info
        }))
        .into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": format!("导出展厅线程错误: {}", e) }))).into_response(),
    }
}

async fn api_export_blueprint_html(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    body: Option<Json<Value>>,
) -> Response {
    let body_v = body.map(|Json(v)| v).unwrap_or(Value::Null);
    let wid = body_v.get("world_id").and_then(|v| v.as_str()).or(q.world.as_deref());
    let name_ov = body_v.get("name").and_then(|v| v.as_str()).map(|s| s.to_string());
    let bounds = parse_bounds_opt(&body_v);
    let wf = st.workflows.get_or_create(wid, None);
    let exports_dir = st.exports_dir.clone();
    let world_clone = {
        let w = wf.world.read();
        w.clone_for_studio(false)
    };
    let res = tokio::task::spawn_blocking(move || {
        crate::export_blueprint_html::export_blueprint_html(
            &world_clone,
            &exports_dir,
            name_ov.as_deref(),
            bounds,
        )
    })
    .await;

    match res {
        Ok(Ok(info)) => Json(json!({
            "ok": true,
            "filename": info.filename,
            "download_url": format!("/api/download/{}", info.filename),
            "result": info
        }))
        .into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": format!("导出逐层说明书线程错误: {}", e) }))).into_response(),
    }
}

#[derive(Deserialize, Default)]
struct ResourcePackUploadQuery {
    filename: Option<String>,
    local_path: Option<String>,
}

async fn api_list_resource_packs(State(st): State<Arc<AppState>>) -> Response {
    let v = st.mods.read().list_resource_packs();
    Json(json!({ "ok": true, "data": v })).into_response()
}

async fn api_upload_resource_pack(
    State(st): State<Arc<AppState>>,
    Query(q): Query<ResourcePackUploadQuery>,
    body: Bytes,
) -> Response {
    let mods_arc = st.mods.clone();
    let local_path = q.local_path.clone().filter(|s| !s.trim().is_empty());
    let fname = q.filename.clone().unwrap_or_else(|| "resourcepack.zip".to_string());
    let res = tokio::task::spawn_blocking(move || {
        let mut reg = mods_arc.write();
        if let Some(lp) = local_path {
            let clean = lp.trim().trim_matches('"').trim_matches('\'');
            let p = std::path::Path::new(clean);
            let bytes = fs::read(p).map_err(|e| format!("无法读取资源包 {}: {}", p.display(), e))?;
            let fn_use = p.file_name().and_then(|s| s.to_str()).unwrap_or(&fname);
            reg.apply_resource_pack_bytes(&bytes, fn_use)
        } else if !body.is_empty() {
            reg.apply_resource_pack_bytes(&body, &fname)
        } else {
            Err("未收到 .zip 资源包数据".to_string())
        }
    })
    .await;

    match res {
        Ok(Ok(info)) => {
            let (grid_cols, version) = st.workflows.sync_all_worlds_with_mods();
            let list_v = st.mods.read().list_resource_packs();
            Json(json!({
                "ok": true,
                "resource_pack": info,
                "atlas_grid_cols": grid_cols,
                "atlas_version": version,
                "data": list_v,
            }))
            .into_response()
        }
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "ok": false, "error": format!("资源包解析异常: {}", e) }))).into_response(),
    }
}

async fn api_activate_resource_pack(
    State(st): State<Arc<AppState>>,
    Json(body): Json<Value>,
) -> Response {
    let fname = body
        .get("filename")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let mods_arc = st.mods.clone();
    let res = tokio::task::spawn_blocking(move || {
        let mut reg = mods_arc.write();
        reg.activate_saved_resource_pack(&fname)
    })
    .await;

    match res {
        Ok(Ok(info_opt)) => {
            let (grid_cols, version) = st.workflows.sync_all_worlds_with_mods();
            let list_v = st.mods.read().list_resource_packs();
            Json(json!({
                "ok": true,
                "resource_pack": info_opt,
                "atlas_grid_cols": grid_cols,
                "atlas_version": version,
                "data": list_v,
            }))
            .into_response()
        }
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "ok": false, "error": format!("切换资源包异常: {}", e) }))).into_response(),
    }
}

async fn api_delete_resource_pack(
    State(st): State<Arc<AppState>>,
    AxumPath(filename): AxumPath<String>,
) -> Response {
    let mods_arc = st.mods.clone();
    let res = tokio::task::spawn_blocking(move || {
        let mut reg = mods_arc.write();
        reg.delete_saved_resource_pack(&filename)
    })
    .await;

    match res {
        Ok(Ok(removed)) => {
            let (grid_cols, version) = st.workflows.sync_all_worlds_with_mods();
            let list_v = st.mods.read().list_resource_packs();
            Json(json!({
                "ok": true,
                "removed": removed,
                "atlas_grid_cols": grid_cols,
                "atlas_version": version,
                "data": list_v,
            }))
            .into_response()
        }
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "ok": false, "error": format!("删除资源包异常: {}", e) }))).into_response(),
    }
}

async fn api_paint_resource_pack(
    State(st): State<Arc<AppState>>,
    Json(body): Json<Value>,
) -> Response {
    let mc_ver = body
        .get("mc_version")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| {
            let wf = st.workflows.get_or_create(body.get("world_id").and_then(|v| v.as_str()), None);
            let ver = wf.world.read().mc_version.as_str().to_string();
            ver
        });
    let mods_arc = st.mods.clone();
    let res = tokio::task::spawn_blocking(move || {
        let mut reg = mods_arc.write();
        reg.paint_ai_resource_pack(&body, &mc_ver)
    })
    .await;

    match res {
        Ok(Ok((info, report, saved_path))) => {
            let (grid_cols, version) = st.workflows.sync_all_worlds_with_mods();
            let list_v = st.mods.read().list_resource_packs();
            Json(json!({
                "ok": true,
                "resource_pack": info,
                "paint_report": report,
                "saved_path": saved_path,
                "download_url": format!("/api/resource_pack/download/{}", report.pack_filename),
                "atlas_grid_cols": grid_cols,
                "atlas_version": version,
                "data": list_v,
            }))
            .into_response()
        }
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "ok": false, "error": format!("自绘材质包异常: {}", e) }))).into_response(),
    }
}

async fn api_download_resource_pack(
    State(st): State<Arc<AppState>>,
    AxumPath(filename): AxumPath<String>,
) -> Response {
    let safe_fn = crate::resource_pack::sanitize_rp_filename(&filename);
    let path = st.mods.read().resourcepacks_dir.join(&safe_fn);
    match fs::read(&path) {
        Ok(bytes) => {
            let mut h = HeaderMap::new();
            h.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/zip"));
            h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            if let Ok(cd) = HeaderValue::from_str(&format!("attachment; filename=\"{}\"", safe_fn)) {
                h.insert(header::CONTENT_DISPOSITION, cd);
            }
            (StatusCode::OK, h, bytes).into_response()
        }
        Err(_) => (StatusCode::NOT_FOUND, format!("未找到资源包 {}", safe_fn)).into_response(),
    }
}

async fn api_plan_apply(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(req): Json<crate::plan_terrain::PlanSketchRequest>,
) -> Response {
    let wid = req.world_id.as_deref().or(q.world.as_deref());
    let wf = st.workflows.get_or_create(wid, None);
    let res = {
        let mut w = wf.world.write();
        crate::plan_terrain::apply_plan_sketch_to_world(&mut w, &req)
            .map(|(info, dirty)| (info, dirty, w.annotations.clone()))
    };
    match res {
        Ok((info, dirty, anns)) => {
            if !dirty.is_empty() {
                broadcast_workflow_dirty(&st, &wf, dirty, "2D平面草图白模生成");
            }
            if info.pins_created > 0 {
                let _ = wf.tx_ws.send(WsEvent::Text(
                    json!({ "type": "annotations_updated", "world_id": wf.id, "annotations": anns }).to_string(),
                ));
            }
            Json(json!({ "ok": true, "result": info, "annotations": anns })).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

#[derive(Deserialize, Default)]
struct HeightmapQuery {
    world: Option<String>,
    width_blocks: Option<usize>,
    depth_blocks: Option<usize>,
    base_y: Option<i32>,
    peak_height: Option<i32>,
    water_y: Option<i32>,
    gamma: Option<f32>,
    erosion_drops: Option<u32>,
    theme: Option<String>,
    scatter_trees: Option<bool>,
    clear_first: Option<bool>,
}

async fn api_terrain_heightmap(
    State(st): State<Arc<AppState>>,
    Query(q): Query<HeightmapQuery>,
    body: Bytes,
) -> Response {
    if body.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "请上传 PNG/JPG 灰度高度图文件！" }))).into_response();
    }
    let cfg = crate::plan_terrain::HeightmapImportConfig {
        width_blocks: q.width_blocks.unwrap_or(192),
        depth_blocks: q.depth_blocks.unwrap_or(192),
        origin_x: None,
        origin_z: None,
        base_y: q.base_y.unwrap_or(56),
        peak_height: q.peak_height.unwrap_or(76),
        water_y: q.water_y.unwrap_or(64),
        gamma: q.gamma.unwrap_or(1.0),
        erosion_drops: q.erosion_drops.unwrap_or(24_000),
        theme: q.theme.unwrap_or_else(|| "temperate".to_string()),
        scatter_trees: q.scatter_trees.unwrap_or(true),
        clear_first: q.clear_first.unwrap_or(true),
    };
    let wf = st.workflows.get_or_create(q.world.as_deref(), None);
    let raw = body.to_vec();
    let res = {
        let mut w = wf.world.write();
        crate::plan_terrain::import_heightmap_png_to_world(&mut w, &raw, &cfg)
    };
    match res {
        Ok((info, dirty)) => {
            if !dirty.is_empty() {
                broadcast_workflow_dirty(&st, &wf, dirty, "高度图地形与水力侵蚀导入");
            }
            Json(json!({ "ok": true, "result": info })).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

#[derive(Deserialize, Default)]
struct BgmUploadQuery {
    name: Option<String>,
}

async fn api_studio_upload_bgm(
    State(st): State<Arc<AppState>>,
    Query(q): Query<BgmUploadQuery>,
    body: Bytes,
) -> Response {
    if body.len() < 128 {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "音频文件为空或损坏" }))).into_response();
    }
    let bgm_dir = st.exports_dir.join("_bgm");
    let _ = fs::create_dir_all(&bgm_dir);
    let raw_name = q.name.as_deref().unwrap_or("bgm.mp3");
    let ext = PathBuf::from(raw_name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .filter(|e| matches!(e.as_str(), "mp3" | "wav" | "m4a" | "ogg" | "flac" | "aac"))
        .unwrap_or_else(|| "mp3".to_string());
    let fname = format!("bgm_{}.{}", now_unix(), ext);
    let full = bgm_dir.join(&fname);
    if let Err(e) = fs::write(&full, &body) {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": format!("保存 BGM 失败: {}", e) }))).into_response();
    }
    Json(json!({
        "ok": true,
        "filename": fname,
        "bgm_path": full.to_string_lossy().to_string(),
        "size_kb": (body.len() as f64 / 1024.0).round()
    }))
    .into_response()
}

async fn api_download(
    State(st): State<Arc<AppState>>,
    AxumPath(filename): AxumPath<String>,
    Query(dq): Query<DownloadQuery>,
) -> Response {
    let clean = filename.replace("..", "").replace('/', "").replace('\\', "");
    let p = st.exports_dir.join(&clean);
    match fs::read(&p) {
        Ok(bytes) => {
            let low = clean.to_lowercase();
            let ct = if low.ends_with(".mp4") {
                "video/mp4"
            } else if low.ends_with(".png") {
                "image/png"
            } else if low.ends_with(".zip") {
                "application/zip"
            } else if low.ends_with(".glb") {
                "model/gltf-binary"
            } else if low.ends_with(".html") {
                "text/html; charset=utf-8"
            } else if low.ends_with(".md") {
                "text/markdown; charset=utf-8"
            } else if low.ends_with(".csv") {
                "text/csv; charset=utf-8"
            } else {
                "application/octet-stream"
            };
            let disp = if dq.inline == Some(1) {
                format!("inline; filename=\"{}\"", clean)
            } else {
                format!("attachment; filename=\"{}\"", clean)
            };
            (
                [
                    (header::CONTENT_TYPE, ct.to_string()),
                    (header::CONTENT_DISPOSITION, disp),
                ],
                bytes,
            )
                .into_response()
        }
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

static SSE_SESSION_SEQ: AtomicU64 = AtomicU64::new(1);

fn next_mcp_session_id() -> String {
    let seq = SSE_SESSION_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("ouranix-{:x}-{:x}", now_unix(), seq)
}

fn cors_headers_for(st: &AppState, req_headers: &HeaderMap) -> HeaderMap {
    let mut h = HeaderMap::new();
    let incoming_origin = req_headers
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if let Some(orig) = incoming_origin {
        let allowed = st.allow_remote
            || extract_origin_host(orig)
                .map(|host| is_local_hostname(&host))
                .unwrap_or(false);
        if allowed {
            if let Ok(hv) = HeaderValue::from_str(orig) {
                h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, hv);
                h.insert(header::VARY, HeaderValue::from_static("Origin"));
            }
        }
    }
    h.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, DELETE, OPTIONS"),
    );
    h.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("Content-Type, Accept, Mcp-Session-Id, MCP-Protocol-Version, Last-Event-ID, Authorization, X-Ouranix-Token, X-Ouranos-Token"),
    );
    h.insert(
        header::ACCESS_CONTROL_EXPOSE_HEADERS,
        HeaderValue::from_static("Mcp-Session-Id, MCP-Protocol-Version"),
    );
    h
}

struct SseSessionGuard {
    sid: String,
    sessions: Arc<parking_lot::RwLock<HashMap<String, mpsc::UnboundedSender<String>>>>,
}

impl Drop for SseSessionGuard {
    fn drop(&mut self) {
        self.sessions.write().remove(&self.sid);
    }
}

async fn mcp_options_handler(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    (StatusCode::NO_CONTENT, cors_headers_for(&st, &headers)).into_response()
}

/// Streamable HTTP `GET /mcp`:
/// - When an MCP client opens a server-notification SSE channel (`Accept: text/event-stream`),
///   keep it cleanly alive so strict Streamable HTTP harnesses never log 405 errors.
/// - Otherwise return human-friendly JSON endpoint discovery listing all 3 transports (`/mcp`, `/sse`, `mcp-stdio`).
async fn mcp_get_handler(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let ch = cors_headers_for(&st, &headers);
    let accept = headers
        .get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if accept.contains("text/event-stream") {
        let (_tx, rx) = mpsc::unbounded_channel::<String>();
        let stream = futures_util::stream::unfold(
            (rx, _tx),
            |(mut rx, tx_keep)| async move {
                rx.recv()
                    .await
                    .map(|msg| (Ok::<SseEvent, Infallible>(SseEvent::default().event("message").data(msg)), (rx, tx_keep)))
            },
        );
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
                "streamable_http_weak": format!("http://127.0.0.1:{}/mcp?profile=weak", st.port),
                "legacy_sse": format!("http://127.0.0.1:{}/sse", st.port),
                "legacy_sse_weak": format!("http://127.0.0.1:{}/sse?profile=weak", st.port),
                "stdio": format!("ouranix mcp-stdio --port {}", st.port),
                "stdio_weak": format!("ouranix mcp-stdio --port {} --profile weak", st.port)
            },
            "protocolVersions": ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"],
            "defaultProfile": crate::weak_mode::default_profile().as_str(),
            "allowRemote": st.allow_remote,
            "authRequired": st.auth_token.as_ref().map(|t| !t.is_empty()).unwrap_or(false),
            "toolsCount": 49,
            "weakToolsCount": 13
        })),
    )
        .into_response()
}

async fn mcp_delete_handler(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    if let Some(sid) = headers
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
    {
        st.sse_sessions.write().remove(sid);
    }
    (StatusCode::NO_CONTENT, cors_headers_for(&st, &headers)).into_response()
}

/// Universal MCP Streamable HTTP (`2025-03-26` / `2025-06-18` / `2025-11-25`) JSON-RPC endpoint
/// compatible with Claude Code, Codex CLI, Cursor, Windsurf, Gemini CLI, OpenCode, VS Code Copilot,
/// Cline/Roo Code, Cherry Studio, Zed, Trae, Antigravity, and any standards-compliant MCP harness!
async fn mcp_http_handler(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    headers: HeaderMap,
    Json(req): Json<Value>,
) -> Response {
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
    if !sid.is_empty() {
        if let Ok(hv) = HeaderValue::from_str(&sid) {
            h.insert(HeaderName::from_static("mcp-session-id"), hv);
        }
    }

    let accept = headers
        .get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let wants_sse_only = accept.contains("text/event-stream")
        && !accept.contains("application/json")
        && !accept.contains("*/*");

    let eff_profile = crate::weak_mode::McpProfile::parse(q.profile.as_deref())
        .unwrap_or_else(crate::weak_mode::default_profile);
    match handle_mcp_payload_with_profile(st, req, q.world.as_deref(), eff_profile).await {
        Some(resp) => {
            if let Some(pv) = resp
                .get("result")
                .and_then(|r| r.get("protocolVersion"))
                .and_then(|v| v.as_str())
            {
                if let Ok(hv) = HeaderValue::from_str(pv) {
                    h.insert(HeaderName::from_static("mcp-protocol-version"), hv);
                }
            }
            if wants_sse_only {
                let body = format!(
                    "event: message\ndata: {}\n\n",
                    serde_json::to_string(&resp).unwrap_or_default()
                );
                h.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/event-stream; charset=utf-8"));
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
async fn mcp_sse_handler(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    headers: HeaderMap,
) -> Response {
    let ch = cors_headers_for(&st, &headers);
    let sid = next_mcp_session_id();
    let (tx, rx) = mpsc::unbounded_channel::<String>();
    st.sse_sessions.write().insert(sid.clone(), tx);
    let mut ep_qs = format!("sessionId={}", sid);
    if let Some(w) = q.world.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        ep_qs.push_str(&format!("&world={}", w));
    }
    if let Some(p) = q.profile.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        ep_qs.push_str(&format!("&profile={}", p));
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
async fn mcp_messages_handler(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    headers: HeaderMap,
    Json(req): Json<Value>,
) -> Response {
    let h = cors_headers_for(&st, &headers);
    let sid = q.session_id.clone();
    let eff_profile = crate::weak_mode::McpProfile::parse(q.profile.as_deref())
        .unwrap_or_else(crate::weak_mode::default_profile);
    let resp_opt = handle_mcp_payload_with_profile(st.clone(), req, q.world.as_deref(), eff_profile).await;
    if let Some(resp) = resp_opt {
        if let Some(ref s) = sid {
            let tx_opt = st.sse_sessions.read().get(s).cloned();
            if let Some(tx) = tx_opt {
                if tx.send(serde_json::to_string(&resp).unwrap_or_default()).is_ok() {
                    return (StatusCode::ACCEPTED, h).into_response();
                }
            }
        }
        return (StatusCode::OK, h, Json(resp)).into_response();
    }
    (StatusCode::ACCEPTED, h).into_response()
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
) -> Response {
    ws.on_upgrade(move |socket| handle_ws_client(socket, st, q.world)).into_response()
}

struct ClientView {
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
fn effective_near_r(total_chunks: usize, base_near_r: i32) -> i32 {
    if total_chunks <= 8000 {
        base_near_r.max(64)
    } else {
        base_near_r.clamp(24, 64)
    }
}

#[inline]
fn dist_sq_i64(ax: i32, az: i32, bx: i32, bz: i32) -> i64 {
    let dx = ax as i64 - bx as i64;
    let dz = az as i64 - bz as i64;
    dx * dx + dz * dz
}

/// Stream missing near `OCH2` chunks + evict distant chunks + stream far `OLOD` super-chunks for a client!
/// Guarantees zero invisible rings (`uNearBox` / `uLod1Box` always match exact sent bounds) and zero stale LODs!
async fn sync_client_view(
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
            if (cx - view.cam_cx).abs().max((cz - view.cam_cz).abs()) > eff_r || !w.chunks.contains_key(&(cx, cz)) {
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
            if (center_cx - view.cam_cx).abs().max((center_cz - view.cam_cz).abs()) > lod1_r + 8 {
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
            for (&k, bin) in batch.iter().zip(bins.into_iter()) {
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
            for (&k, bin) in batch.iter().zip(bins.into_iter()) {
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
                json!({ "type": "evict_chunks", "chunks": pairs }).to_string().into(),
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
                json!({ "type": "evict_lod1", "chunks": pairs }).to_string().into(),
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
        for (&k, bin) in batch.iter().zip(bins.into_iter()) {
            view.sent_near.insert(k);
            if sender.send(Message::Binary(bin.into())).await.is_err() {
                return false;
            }
        }
    }
    true
}

async fn handle_ws_client(socket: WebSocket, st: Arc<AppState>, world_opt: Option<String>) {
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
        Some(b) => (((b.min_x + b.max_x) / 2).div_euclid(16), ((b.min_z + b.max_z) / 2).div_euclid(16)),
        None => (0, 0),
    };
    let (atlas_ver, atlas_cols, mod_cnt, mod_blk_cnt, head_cnt) = {
        let m = st.mods.read();
        (m.atlas_version, m.grid_cols, m.mods.len(), m.blocks.len(), m.custom_heads.len())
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
                }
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
            if let Message::Text(txt) = msg {
                if let Ok(v) = serde_json::from_str::<Value>(&txt) {
                    if v.get("type").and_then(|t| t.as_str()) == Some("cam_pos") {
                        let x = v.get("x").and_then(|n| n.as_f64()).unwrap_or(0.0) as i32;
                        let z = v.get("z").and_then(|n| n.as_f64()).unwrap_or(0.0) as i32;
                        let r = v.get("near_r").and_then(|n| n.as_i64()).unwrap_or(36).clamp(12, 64) as i32;
                        let _ = tx_cam.try_send((x.div_euclid(16), z.div_euclid(16), r));
                    }
                }
            }
        }
    });

    // 2. Live View-Distance Streaming + Dirty Chunk Updates + Global Roster Sync!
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
            ev = rx_world.recv() => {
                match ev {
                    Ok(WsEvent::Text(s)) => {
                        if s.contains("\"world_reset\"") {
                            view.sent_near.clear();
                            view.sent_lod1.clear();
                            view.sent_lod2.clear();
                            view.last_eff_r = 0;
                        }
                        if sender.send(Message::Text(s.into())).await.is_err() { break; }
                    }
                    Ok(WsEvent::DirtyChunks { chunks, info_json }) => {
                        if sender.send(Message::Text(info_json.into())).await.is_err() { break; }
                        let total_chunks = wf.world.read().chunks.len();
                        let eff_r = effective_near_r(total_chunks, view.near_r);
                        let lod1_r = eff_r + 44;

                        // CRITICAL FIX: If effective near radius changed (e.g. world grew past 2500 chunks),
                        // immediately re-sync stream_bounds + OLOD + evictions so NO invisible ring can ever appear!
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
                                // CRITICAL FIX: Refresh/invalidate any cached LOD super-chunk covering this edit
                                // so newly built landmarks NEVER disappear when the camera later flies away!
                                if view.sent_lod1.remove(&s1) {
                                    lod1_dirty.insert(s1);
                                }
                                if view.sent_lod2.remove(&s2) {
                                    lod2_dirty.insert(s2);
                                }
                            } else {
                                if d <= lod1_r {
                                    lod1_dirty.insert(s1);
                                    if view.sent_lod2.remove(&s2) {
                                        lod2_dirty.insert(s2);
                                    }
                                } else {
                                    lod2_dirty.insert(s2);
                                }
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
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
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

async fn api_get_prompt_perturbation(State(st): State<Arc<AppState>>) -> Json<Value> {
    let cfg = st.prompt_perturb.read().clone();
    let mut obj = cfg.to_json();
    if let Some(m) = obj.as_object_mut() {
        m.insert("ok".into(), Value::Bool(true));
    }
    Json(obj)
}

#[derive(Deserialize, Default)]
struct PromptPerturbUpdateReq {
    enabled: Option<bool>,
    intensity: Option<f32>,
}

async fn api_set_prompt_perturbation(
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
struct PromptPerturbPreviewReq {
    prompt: String,
    enabled: Option<bool>,
    intensity: Option<f32>,
    seed: Option<u64>,
    leave_blank_prob: Option<f32>,
    max_slots: Option<usize>,
}

async fn api_preview_prompt_perturbation(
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

async fn api_get_config(State(st): State<Arc<AppState>>) -> Json<Value> {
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
struct ConfigUpdateReq {
    default_mc_version: Option<String>,
    time_of_day: Option<String>,
    render_quality: Option<String>,
    last_world_id: Option<String>,
    perturb_enabled: Option<bool>,
    perturb_intensity: Option<f32>,
}

async fn api_set_config(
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
        if let Some(v) = req.default_mc_version {
            if !v.trim().is_empty() {
                uc.default_mc_version = v;
            }
        }
        if let Some(t) = req.time_of_day {
            if !t.trim().is_empty() {
                uc.time_of_day = t;
            }
        }
        if let Some(q) = req.render_quality {
            if !q.trim().is_empty() {
                uc.render_quality = q;
            }
        }
        if let Some(w) = req.last_world_id {
            uc.last_world_id = if w.trim().is_empty() { None } else { Some(w) };
        }
        let _ = uc.save_atomic(&st.config_path);
        uc.clone()
    };
    Json(json!({
        "ok": true,
        "persisted": true,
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
struct AuditRunReq {
    world_id: Option<String>,
    mode: Option<String>,
    bounds: Option<[i32; 6]>,
    auto_seal: Option<bool>,
}

fn push_point_marker(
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

fn parse_xyz_val(v: &Value) -> Option<[i32; 3]> {
    if let Some(a) = v.as_array() {
        if a.len() >= 3 {
            return Some([
                a[0].as_i64()? as i32,
                a[1].as_i64()? as i32,
                a[2].as_i64()? as i32,
            ]);
        }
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

fn collect_enclosure_markers(enc: &Value, out: &mut Vec<Value>) {
    if let Some(samples) = enc.get("samples").and_then(|v| v.as_object()) {
        for (key, lbl, sev, hint) in [
            ("roof_pinholes", "屋面对角针孔漏风", "error", "点击「一键补封屋顶/墙缝」自动在瓦下补望板"),
            ("eave_overhang_gaps", "挑檐/斗拱脱节缝", "error", "补齐挑檐底部连续过渡块"),
            ("wall_ceiling_seams", "收分墙顶漏风缝", "error", "点击「一键补封屋顶/墙缝」封闭收分缝隙"),
            ("partial_shell_gaps", "单层楼梯/半砖漏光缝", "warn", "在楼梯/半砖背侧加一层实心背衬"),
        ] {
            if let Some(arr) = samples.get(key).and_then(|v| v.as_array()) {
                for item in arr.iter().take(24) {
                    if let Some(pos) = parse_xyz_val(item) {
                        push_point_marker(out, key, sev, pos, format!("{} [{},{},{}]", lbl, pos[0], pos[1], pos[2]), hint);
                    }
                }
            }
        }
    }
}

fn extract_audit_markers(mode: &str, report: &Value) -> Vec<Value> {
    let mut markers: Vec<Value> = Vec::new();
    match mode {
        "audit_enclosure" => {
            collect_enclosure_markers(report, &mut markers);
        }
        "audit_floating" => {
            if let Some(clusters) = report.get("clusters").and_then(|v| v.as_array()) {
                for cl in clusters.iter().take(60) {
                    let sz = cl.get("size").and_then(|v| v.as_u64()).unwrap_or(1);
                    if let Some(b) = cl.get("bbox").or_else(|| cl.get("bounds")).and_then(|v| v.as_array()).filter(|a| a.len() == 6) {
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
                        push_point_marker(&mut markers, "floating_cluster", "error", pos, format!("浮空簇 ({} 块)", sz), "清理浮空残块或加支撑");
                    }
                }
            }
        }
        "audit_interior" => {
            if let Some(d_arr) = report.get("doorway_clearance_issues").and_then(|v| v.as_array()) {
                for d in d_arr.iter().take(24) {
                    if let Some(pos) = parse_xyz_val(d) {
                        let reason = d.get("issue").or_else(|| d.get("reason")).and_then(|v| v.as_str()).unwrap_or("门洞净空受阻");
                        push_point_marker(&mut markers, "doorway_blocked", "error", pos, format!("门洞异常：{}", reason), "清空门洞前后 0.6×1.8 通行净空");
                    }
                }
            }
            if let Some(rooms) = report.get("rooms").and_then(|v| v.as_array()) {
                for r in rooms.iter().take(24) {
                    let reach = r.get("reachable_by_player").and_then(|v| v.as_bool()).unwrap_or(true);
                    let flags: Vec<&str> = r.get("flags").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str()).collect()).unwrap_or_default();
                    if !reach || !flags.is_empty() {
                        if let Some(b) = r.get("bounds").and_then(|v| v.as_array()).filter(|a| a.len() == 6) {
                            let x0 = b[0].as_i64().unwrap_or(0) as i32;
                            let y0 = b[1].as_i64().unwrap_or(0) as i32;
                            let z0 = b[2].as_i64().unwrap_or(0) as i32;
                            let x1 = b[3].as_i64().unwrap_or(x0 as i64) as i32;
                            let y1 = b[4].as_i64().unwrap_or(y0 as i64) as i32;
                            let z1 = b[5].as_i64().unwrap_or(z0 as i64) as i32;
                            let rid = r.get("room_id").and_then(|v| v.as_u64()).unwrap_or(0);
                            let tag = if !reach { "不可达密室".to_string() } else { format!("房间 #{} 告警: {}", rid, flags.join("/")) };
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
        }
        "audit_chinese" => {
            if let Some(enc) = report.get("enclosure_audit") {
                collect_enclosure_markers(enc, &mut markers);
            }
            if let Some(fixes) = report.get("fixes").and_then(|v| v.as_array()) {
                for f in fixes {
                    let code = f.get("code").and_then(|v| v.as_str()).unwrap_or("CHINESE_DEFECT");
                    let sev = f.get("severity").and_then(|v| v.as_str()).unwrap_or("warn");
                    let hint = f.get("detail").and_then(|v| v.as_str()).unwrap_or("查看中式构造审计建议");
                    if let Some(coords) = f.get("sample_coords").and_then(|v| v.as_array()) {
                        for it in coords.iter().take(12) {
                            if let Some(pos) = parse_xyz_val(it) {
                                push_point_marker(&mut markers, code, sev, pos, format!("{} [{},{},{}]", code, pos[0], pos[1], pos[2]), hint);
                            }
                        }
                    }
                    if let Some(s_obj) = f.get("samples").and_then(|v| v.as_object()) {
                        for (_sk, sv) in s_obj {
                            if let Some(arr) = sv.as_array() {
                                for it in arr.iter().take(12) {
                                    if let Some(pos) = parse_xyz_val(it) {
                                        push_point_marker(&mut markers, code, sev, pos, format!("{} [{},{},{}]", code, pos[0], pos[1], pos[2]), hint);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        _ => {
            // Unified `text_audit`
            if let Some(enc) = report.get("enclosure_audit") {
                collect_enclosure_markers(enc, &mut markers);
            }
            if let Some(fl) = report.get("floating_summary").or_else(|| report.get("floating")) {
                let mut sub = extract_audit_markers("audit_floating", fl);
                markers.append(&mut sub);
            }
            for (sec, lbl) in [("foundation_gaps", "地基悬空缝"), ("stair_headbumps", "楼梯碰头预警")] {
                if let Some(arr) = report.get(sec).and_then(|v| v.get("samples")).and_then(|v| v.as_array()) {
                    for it in arr.iter().take(20) {
                        if let Some(pos) = parse_xyz_val(it) {
                            push_point_marker(&mut markers, sec, "error", pos, format!("{} [{},{},{}]", lbl, pos[0], pos[1], pos[2]), "补齐落地台基或提升楼梯净空 ≥ 3 格");
                        }
                    }
                }
            }
            if let Some(mi) = report.get("micro").and_then(|v| v.get("issues")).and_then(|v| v.as_array()) {
                for it in mi.iter().take(24) {
                    if let Some(pos) = parse_xyz_val(it) {
                        let k = it.get("kind").and_then(|v| v.as_str()).unwrap_or("micro_issue");
                        push_point_marker(&mut markers, k, "warn", pos, format!("微观缺陷 {} [{},{},{}]", k, pos[0], pos[1], pos[2]), "检查断门/断床/反装活板门或浮空小饰件");
                    }
                }
            }
        }
    }
    markers.truncate(120);
    markers
}

async fn api_audit_run(
    State(st): State<Arc<AppState>>,
    Json(req): Json<AuditRunReq>,
) -> Json<Value> {
    let wf = st.workflows.get_or_create(req.world_id.as_deref(), None);
    let mode_raw = req.mode.unwrap_or_else(|| "text_audit".to_string());
    let mode = match mode_raw.as_str() {
        "enclosure" | "audit_enclosure" => "audit_enclosure",
        "floating" | "audit_floating" => "audit_floating",
        "interior" | "audit_interior" => "audit_interior",
        "chinese" | "audit_chinese" => "audit_chinese",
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
        if let Ok(res) = crate::mcp::execute_tool(st.clone(), "ouranix_resolve_world", &seal_args, Some(&wf.id)).await {
            if let Some(txt) = res.get("content").and_then(|c| c.get(0)).and_then(|x| x.get("text")).and_then(|v| v.as_str()) {
                sealed_info = serde_json::from_str::<Value>(txt).ok();
            }
        }
    }

    let mut args = json!({
        "world_id": wf.id,
        "mode": mode
    });
    if let Some(b) = req.bounds {
        args["bounds"] = json!(b);
    }

    match crate::mcp::execute_tool(st.clone(), "ouranix_inspect_region", &args, Some(&wf.id)).await {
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

#[cfg(test)]
mod config_tests {
    use super::*;
    #[test]
    fn test_v113_user_config_atomic_persistence() {
        let tmp = std::env::temp_dir().join("ouranix_test_v113_cfg.json");
        let _ = std::fs::remove_file(&tmp);
        let mut cfg = OuranixUserConfig::default();
        assert!(cfg.prompt_perturbation.enabled);
        cfg.prompt_perturbation.enabled = false;
        cfg.prompt_perturbation.intensity = 0.72;
        cfg.default_mc_version = "1.20.1".into();
        cfg.time_of_day = "sunset".into();
        cfg.last_world_id = Some("demo_city".into());
        cfg.save_atomic(&tmp).unwrap();

        let reloaded = OuranixUserConfig::load(&tmp);
        assert!(!reloaded.prompt_perturbation.enabled);
        assert!((reloaded.prompt_perturbation.intensity - 0.72).abs() < 0.001);
        assert_eq!(reloaded.default_mc_version, "1.20.1");
        assert_eq!(reloaded.time_of_day, "sunset");
        assert_eq!(reloaded.last_world_id.as_deref(), Some("demo_city"));
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn test_v113_extract_audit_markers_all_modes() {
        let fl = json!({ "clusters": [{ "bbox": [18, 82, 18, 20, 83, 20], "size": 18 }] });
        let m_fl = extract_audit_markers("audit_floating", &fl);
        assert_eq!(m_fl.len(), 1);
        assert_eq!(m_fl[0]["pos"], json!([18, 82, 18]));
        assert_eq!(m_fl[0]["size"], json!([3, 2, 3]));

        let cn = json!({ "fixes": [{ "code": "ROOF_COLOR_NOISE_ZEBRA", "severity": "error", "detail": "fix", "sample_coords": [[1, 70, 2]] }] });
        let m_cn = extract_audit_markers("audit_chinese", &cn);
        assert_eq!(m_cn.len(), 1);
        assert_eq!(m_cn[0]["pos"], json!([1, 70, 2]));

        let ta = json!({ "floating_summary": fl });
        let m_ta = extract_audit_markers("text_audit", &ta);
        assert_eq!(m_ta.len(), 1);
    }
}

#[cfg(test)]
mod brush_tests {
    use super::*;
    #[test]
    fn test_voxel_brush_atomic_undo_and_connected_replace() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = crate::world::World::new(&assets);
        let mk = |tool: &str, pos: [i32; 3], block: &str, radius: i32, mode: &str| crate::sculpt_tools::BrushApplyReq {
            world_id: None,
            tool: tool.into(),
            pos,
            block: block.into(),
            radius,
            mode: mode.into(),
            max_blocks: 500,
            symmetry: "none".into(),
            sym_origin: None,
            palette: Vec::new(),
            noise_scale: 0.35,
            overgrowth_style: "moss_flora".into(),
            mask: None,
            smooth_iterations: 1,
            preserve_sharp_edges: true,
            gradient_mode: String::new(),
        };

        // 1) Place single block
        let (c1, d1, _) = crate::sculpt_tools::apply_voxel_brush_ex(&mut w, &mk("place", [0, 10, 0], "oak_stairs[facing=north,half=bottom]", 1, "all")).unwrap();
        assert_eq!(c1, 1);
        assert!(!d1.is_empty());
        let _ = crate::sculpt_tools::apply_voxel_brush_ex(&mut w, &mk("place", [1, 10, 0], "oak_stairs[facing=east,half=top]", 1, "all")).unwrap();
        let _ = crate::sculpt_tools::apply_voxel_brush_ex(&mut w, &mk("place", [2, 10, 0], "stone_bricks", 1, "all")).unwrap();

        // 2) Connected-surface replace MUST swap BOTH oak_stairs while preserving each stair's facing/half AND leave stone_bricks untouched!
        let (cr, _, _) = crate::sculpt_tools::apply_voxel_brush_ex(&mut w, &mk("replace_connected", [0, 10, 0], "deepslate_tile_stairs", 1, "all")).unwrap();
        assert_eq!(cr, 2);
        assert_eq!(w.palette.vis(w.get_id(0, 10, 0)).full_spec, "minecraft:deepslate_tile_stairs[facing=north,half=bottom]");
        assert_eq!(w.palette.vis(w.get_id(1, 10, 0)).full_spec, "minecraft:deepslate_tile_stairs[facing=east,half=top]");
        assert_eq!(w.palette.vis(w.get_id(2, 10, 0)).base_name, "stone_bricks");

        // 3) Sphere sculpt brush
        let (cs, _, _) = crate::sculpt_tools::apply_voxel_brush_ex(&mut w, &mk("sphere", [10, 10, 10], "calcite", 2, "air_only")).unwrap();
        assert!(cs >= 27);
        assert_eq!(w.palette.vis(w.get_id(10, 10, 10)).base_name, "calcite");

        // 4) Undo reverts sphere cleanly; Undo again reverts connected replace cleanly back to oak_stairs!
        assert!(w.undo().is_some());
        assert_eq!(w.get_id(10, 10, 10), 0);
        assert!(w.undo().is_some());
        assert_eq!(w.palette.vis(w.get_id(0, 10, 0)).full_spec, "minecraft:oak_stairs[facing=north,half=bottom]");
        assert!(w.redo().is_some());
        assert_eq!(w.palette.vis(w.get_id(0, 10, 0)).full_spec, "minecraft:deepslate_tile_stairs[facing=north,half=bottom]");
    }

    async fn send_raw_http(addr: std::net::SocketAddr, req: &str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
        s.write_all(req.as_bytes()).await.unwrap();
        s.flush().await.unwrap();
        let mut buf = Vec::new();
        // On Windows, Hyper may send TCP RST after writing an early 403 response to a POST without draining body.
        let _ = s.read_to_end(&mut buf).await;
        String::from_utf8_lossy(&buf).into_owned()
    }

    fn make_security_state(allow_remote: bool, auth_token: Option<String>, tmp: &std::path::Path) -> Arc<AppState> {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let assets = root.join("assets");
        let mods = Arc::new(parking_lot::RwLock::new(crate::mods::ModRegistry::init(assets.clone(), tmp.join("mods"))));
        let lib = Arc::new(parking_lot::RwLock::new(crate::library::AssetLibrary::init(tmp.join("library"), assets.clone(), None)));
        let wf = WorkflowManager::init(assets.clone(), tmp.join("projects"), mods.clone());
        Arc::new(AppState {
            workflows: wf,
            mods,
            library: lib,
            prompt_perturb: Arc::new(parking_lot::RwLock::new(crate::micro_details::PromptPerturbConfig::default())),
            user_config: Arc::new(parking_lot::RwLock::new(OuranixUserConfig::default())),
            config_path: tmp.join("ouranix_config.json"),
            sse_sessions: Arc::new(parking_lot::RwLock::new(HashMap::new())),
            studio_jobs: Arc::new(parking_lot::RwLock::new(HashMap::new())),
            assets_dir: assets,
            exports_dir: tmp.join("exports"),
            web_dir: root.join("web"),
            port: 7860,
            tcp_port: 0,
            allow_remote,
            auth_token,
        })
    }

    #[tokio::test]
    async fn test_security_local_only_blocks_cross_origin_and_dns_rebinding_and_no_wildcard_cors() {
        let tmp = std::env::temp_dir().join(format!("ouranix_sec_local_{}", now_unix()));
        let st = make_security_state(false, None, &tmp);
        let app = build_router(st);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        // 1. DNS Rebinding Host header -> 403 Forbidden
        let r_host = send_raw_http(addr, "GET /mcp HTTP/1.1\r\nHost: evil.attacker.example:7860\r\nConnection: close\r\n\r\n").await;
        assert!(r_host.starts_with("HTTP/1.1 403"), "Non-local Host must be 403: {}", r_host);

        // 2. Cross-site browser Origin header -> 403 Forbidden
        let r_orig = send_raw_http(addr, &format!("POST /mcp HTTP/1.1\r\nHost: {}\r\nOrigin: https://evil.example\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}", addr)).await;
        assert!(r_orig.starts_with("HTTP/1.1 403"), "Cross-site Origin must be 403: {}", r_orig);

        // 3. Legitimate local non-browser MCP client (no Origin) -> 200 OK and NO wildcard `*` CORS!
        let r_ok = send_raw_http(addr, &format!("GET /mcp HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n", addr)).await;
        assert!(r_ok.starts_with("HTTP/1.1 200"), "Local GET /mcp must succeed: {}", r_ok);
        assert!(!r_ok.to_lowercase().contains("access-control-allow-origin: *"), "Must NEVER return wildcard CORS *: {}", r_ok);

        // 4. Local browser Origin preflight -> 204 No Content reflecting exact localhost origin
        let r_opt = send_raw_http(addr, &format!("OPTIONS /mcp HTTP/1.1\r\nHost: {}\r\nOrigin: http://localhost:7860\r\nConnection: close\r\n\r\n", addr)).await;
        assert!(r_opt.starts_with("HTTP/1.1 204"), "Local OPTIONS must succeed: {}", r_opt);
        assert!(r_opt.to_lowercase().contains("access-control-allow-origin: http://localhost:7860"), "Must reflect exact local origin: {}", r_opt);

        srv.abort();
        let _ = fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn test_security_allow_remote_and_auth_token_switch() {
        let tmp = std::env::temp_dir().join(format!("ouranix_sec_remote_{}", now_unix()));
        let st = make_security_state(true, Some("s3cr3t-tok".to_string()), &tmp);
        let app = build_router(st);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        // 1. Remote Host + Origin WITHOUT token -> 401 Unauthorized
        let r_unauth = send_raw_http(addr, "GET /mcp HTTP/1.1\r\nHost: lan-box.internal:7860\r\nOrigin: https://studio.internal\r\nConnection: close\r\n\r\n").await;
        assert!(r_unauth.starts_with("HTTP/1.1 401"), "Remote without token must be 401: {}", r_unauth);

        // 2. Remote Host + Origin WITH Bearer token -> 200 OK + reflected Origin
        let r_auth = send_raw_http(addr, "GET /mcp HTTP/1.1\r\nHost: lan-box.internal:7860\r\nOrigin: https://studio.internal\r\nAuthorization: Bearer s3cr3t-tok\r\nConnection: close\r\n\r\n").await;
        assert!(r_auth.starts_with("HTTP/1.1 200"), "Remote with valid Bearer token must succeed: {}", r_auth);
        assert!(r_auth.to_lowercase().contains("access-control-allow-origin: https://studio.internal"), "Must reflect allowed remote origin: {}", r_auth);

        // 3. Static `/` with `?token=` sets HttpOnly cookie for seamless browser UI auth
        let r_ui = send_raw_http(addr, "GET /?token=s3cr3t-tok HTTP/1.1\r\nHost: lan-box.internal:7860\r\nConnection: close\r\n\r\n").await;
        assert!(r_ui.starts_with("HTTP/1.1 200"), "Static / with token must succeed: {}", r_ui);
        assert!(r_ui.to_lowercase().contains("set-cookie: ouranix_token=s3cr3t-tok"), "Must set auth cookie: {}", r_ui);

        srv.abort();
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_parking_lot_locks_never_poison_after_panic_unwind() {
        let tmp = std::env::temp_dir().join(format!("ouranix_nopoison_{}", now_unix()));
        let st = make_security_state(false, None, &tmp);
        let wf = st.workflows.get_or_create(Some("poison_test"), None);
        let world_arc = wf.world.clone();

        // Simulate a request panicking while holding `world.write()`!
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            let mut w = world_arc.write();
            let sid = w.palette.get_or_insert("stone");
            w.set_id(0, 64, 0, sid);
            panic!("simulated handler panic while holding write lock");
        }));
        assert!(panicked.is_err(), "Simulated panic must unwind cleanly");

        // Subsequent reads & writes on the SAME world lock MUST succeed (no PoisonError cascade!)
        {
            let w = wf.world.read();
            assert_ne!(w.get_id(0, 64, 0), 0);
        }
        {
            let mut w = wf.world.write();
            let bid = w.palette.get_or_insert("bricks");
            w.set_id(1, 64, 0, bid);
            assert_eq!(w.get_id(1, 64, 0), bid);
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn test_ouranix_legacy_ouranos_backward_compatibility() {
        let tmp = std::env::temp_dir().join(format!("ouranix_compat_{}", now_unix()));
        let st = make_security_state(true, Some("compat-tok".to_string()), &tmp);

        // 1. Legacy MCP tool prefix `ouranos_world_info` silently dispatches to `ouranix_world_info`
        let res = crate::mcp::execute_tool(st.clone(), "ouranos_world_info", &json!({}), None).await;
        assert!(res.is_ok(), "Legacy ouranos_* tool alias must succeed: {:?}", res);

        // 2. Legacy header `X-Ouranos-Token` and cookie `ouranos_token` authenticate cleanly
        let mut h_hdr = HeaderMap::new();
        h_hdr.insert("x-ouranos-token", HeaderValue::from_static("compat-tok"));
        assert!(request_has_valid_token(&h_hdr, None, "compat-tok"));
        let mut h_ck = HeaderMap::new();
        h_ck.insert(header::COOKIE, HeaderValue::from_static("ouranos_token=compat-tok"));
        assert!(request_has_valid_token(&h_ck, None, "compat-tok"));

        // 3. Legacy `.ouranos` world snapshot loads seamlessly after saving and renaming to `.ouranos`
        let wf = st.workflows.get_or_create(Some("legacy_proj"), Some("LegacyCastle"));
        {
            let mut w = wf.world.write();
            let sid = w.palette.get_or_insert("gold_block");
            w.set_id(3, 65, 3, sid);
        }
        st.workflows.save_workflow(Some("legacy_proj")).unwrap();
        let new_file = tmp.join("projects").join("legacy_proj.ouranix");
        let old_file = tmp.join("projects").join("legacy_proj.ouranos");
        assert!(new_file.is_file());
        fs::rename(&new_file, &old_file).unwrap();
        // Reload from fresh WorkflowManager pointing at same projects dir (only `.ouranos` exists!)
        let wf_mgr2 = WorkflowManager::init(st.assets_dir.clone(), tmp.join("projects"), st.mods.clone());
        let loaded = wf_mgr2.get_or_create(Some("legacy_proj"), None);
        assert_ne!(loaded.world.read().get_id(3, 65, 3), 0, "Legacy .ouranos file must load cleanly!");

        let _ = fs::remove_dir_all(&tmp);
    }
}
