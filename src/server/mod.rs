use crate::projects::{WorkflowEntry, WorkflowManager, now_unix};
use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::middleware;
use axum::routing::{delete, get, post};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::mpsc;

mod api_assets;
mod api_mcp_ws;
mod api_world;
mod security;
#[cfg(test)]
mod tests;
mod web_assets;

pub use api_assets::notify_library_updated;
use api_assets::*;
use api_mcp_ws::*;
use api_world::*;
pub use security::{AuthExchangeStore, DEFAULT_HTTP_MAX_CONCURRENT, HttpRateLimiter};
use security::{catch_panic_middleware, security_and_cors_middleware};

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

fn default_cfg_mc_ver() -> String {
    "1.21.11".to_string()
}
fn default_cfg_time_of_day() -> String {
    "day".to_string()
}
fn default_cfg_render_quality() -> String {
    "cinematic".to_string()
}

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
        if let Ok(raw) = fs::read_to_string(path)
            && let Ok(mut cfg) = serde_json::from_str::<OuranixUserConfig>(&raw)
        {
            cfg.prompt_perturbation.intensity = cfg.prompt_perturbation.intensity.clamp(0.0, 1.0);
            return cfg;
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
        if fs::rename(&tmp, path).is_err() {
            // Fallback copy+remove on Windows when target exists
            fs::copy(&tmp, path).map_err(|e| e.to_string())?;
            let _ = fs::remove_file(&tmp);
        }
        Ok(())
    }
}

pub struct AppState {
    pub workflows: WorkflowManager,
    pub mods: Arc<crate::lock_order::ModsRwLock<crate::mods::ModRegistry>>,
    pub library: Arc<crate::lock_order::LibraryRwLock<crate::library::AssetLibrary>>,
    pub prompt_perturb: Arc<parking_lot::RwLock<crate::micro_details::PromptPerturbConfig>>,
    pub user_config: Arc<parking_lot::RwLock<OuranixUserConfig>>,
    pub config_path: PathBuf,
    pub sse_sessions: Arc<parking_lot::RwLock<HashMap<String, mpsc::UnboundedSender<String>>>>,
    pub studio_jobs:
        Arc<parking_lot::RwLock<HashMap<String, crate::studio_render::StudioJobStatus>>>,
    pub assets_dir: PathBuf,
    pub exports_dir: PathBuf,
    /// Empty selects embedded assets; a non-empty path explicitly enables disk overrides.
    pub web_dir: PathBuf,
    pub port: u16,
    pub tcp_port: u16,
    /// Explicit opt-in switch (`--allow-remote`) for non-local LAN/WAN access.
    /// Default `false`: strictly rejects non-local `Host` (DNS rebinding) & cross-site browser `Origin` headers.
    pub allow_remote: bool,
    /// Explicit opt-in switch (`--trusted-proxy`) allowing rate-limiting & audit attribution to honor
    /// the rightmost proxy-appended `X-Forwarded-For` IP ONLY when the direct TCP peer is loopback/private.
    /// Default `false`: ignores `X-Forwarded-For` completely and keys strictly on socket peer IP.
    pub trusted_proxy: bool,
    /// Optional shared secret (`--auth-token` / `OURANIX_AUTH_TOKEN`) required for HTTP/MCP/WS/TCP when set.
    pub auth_token: Option<String>,
    /// Persistent structured JSONL audit log for MCP / TCP / mutating HTTP calls.
    pub audit_log: Arc<crate::audit_log::AuditLogger>,
    /// Bounded in-flight concurrency limiter for HTTP `/api/*`, `/mcp`, `/sse`, `/messages`.
    pub http_inflight_sem: Arc<tokio::sync::Semaphore>,
    /// Token-bucket HTTP rate limiter keyed by client identity.
    pub http_rate_limiter: Arc<parking_lot::Mutex<HttpRateLimiter>>,
    /// Per-instance spatial part & checkpoint ledger (shared between Pure-TCP and MCP `@part.anchor`).
    pub tcp_part_ledger: Arc<crate::tcp_weak::TcpPartLedger>,
    /// Per-instance camera-capture deduplication cache.
    pub capture_dedup: Arc<crate::mcp::CaptureDedupCache>,
    /// Per-instance weak-mode 6-stage progress ledger.
    pub weak_ledger: Arc<crate::weak_mode::WeakLedger>,
    /// Per-instance MCP `MutationEnvelope` idempotency & in-flight guard ledger.
    pub mutation_ledger: Arc<crate::mcp::MutationLedger>,
    /// Bounded short-TTL single-use nonce store for `POST /api/auth/exchange` -> `/?code=<nonce>`.
    pub auth_exchange: Arc<parking_lot::Mutex<AuthExchangeStore>>,
}

pub fn broadcast_workflow_dirty(
    state: &Arc<AppState>,
    wf: &Arc<WorkflowEntry>,
    dirty: HashSet<(i32, i32)>,
    activity: &str,
) {
    if wf.dry_run_active.load(std::sync::atomic::Ordering::Acquire) {
        return;
    }
    *wf.status.write() = "building".to_string();
    *wf.last_activity.write() = activity.to_string();
    *wf.updated_at.write() = now_unix();

    let info = wf.world.read().info();
    let (atlas_ver, atlas_cols, mod_cnt, mod_blk_cnt, head_cnt) = {
        let m = state.mods.read();
        (
            m.atlas_version,
            m.grid_cols,
            m.mods.len(),
            m.blocks.len(),
            m.custom_heads.len(),
        )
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
        .route("/studio.css", get(serve_studio_css))
        .route("/js/{filename}", get(serve_js_module))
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
        .route(
            "/messages",
            post(mcp_messages_handler).options(mcp_options_handler),
        )
        .route("/api/auth/session", post(api_auth_session))
        .route("/api/auth/exchange", post(api_auth_exchange))
        .route("/api/info", get(api_info))
        .route("/api/doctor", get(api_doctor))
        .route("/api/diag", get(api_diag))
        .route("/api/diag/bundle", get(api_diag_bundle))
        .route("/api/recipe", get(api_recipe))
        .route("/api/gpu", get(api_gpu))
        .route("/api/minimap.png", get(api_minimap_png))
        .route("/api/regions", get(api_regions))
        .route(
            "/api/annotations",
            get(api_get_annotations).post(api_add_annotation),
        )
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
        .route(
            "/api/display_entities",
            get(api_list_display_entities).post(api_spawn_display_entities),
        )
        .route(
            "/api/display_entities/clear",
            post(api_clear_display_entities),
        )
        .route(
            "/api/display_entities/update",
            post(api_update_display_entity),
        )
        .route(
            "/api/display_entities/delete",
            post(api_delete_display_entity),
        )
        .route(
            "/api/display_entities/mirror",
            post(api_mirror_display_entities),
        )
        .route(
            "/api/display_entities/mcfunction",
            post(api_display_entities_mcfunction),
        )
        .route("/api/color/solve_gradient", post(api_color_solve_gradient))
        .route("/api/color/paint_region", post(api_color_paint_region))
        .route("/api/variants/list", get(api_variants_list))
        .route("/api/variants/save", post(api_variants_save))
        .route("/api/variants/draft", post(api_variants_draft))
        .route("/api/variants/apply", post(api_variants_apply))
        .route("/api/variants/rename", post(api_variants_rename))
        .route("/api/variants/delete", post(api_variants_delete))
        .route("/api/variants/commit", post(api_variants_commit))
        .route("/api/decisions/create", post(api_decisions_create))
        .route("/api/decisions/pending", get(api_decisions_pending))
        .route("/api/decisions/choices", get(api_decisions_choices))
        .route("/api/decisions/{id}", get(api_decisions_get))
        .route("/api/decisions/{id}/answer", post(api_decisions_answer))
        .route("/api/decisions/{id}/cancel", post(api_decisions_cancel))
        .route("/api/mc_version", post(api_set_mc_version))
        .route(
            "/api/workflows",
            get(api_list_workflows).post(api_create_workflow),
        )
        .route("/api/workflows/{id}/select", post(api_select_workflow))
        .route("/api/workflows/{id}/save", post(api_save_workflow))
        .route("/api/workflows/{id}/load", post(api_load_workflow))
        .route("/api/workflows/{id}", delete(api_delete_workflow))
        .route("/api/undo", post(api_undo))
        .route("/api/redo", post(api_redo))
        .route("/api/export/preview", post(api_export_preview))
        .route("/api/export", post(api_export))
        .route("/api/export_schem", post(api_export_schem))
        .route("/api/export_litematic", post(api_export_litematic))
        .route("/api/export_schematic", post(api_export_schematic))
        .route("/api/export_glb", post(api_export_glb))
        .route("/api/export_html", post(api_export_html))
        .route(
            "/api/export_blueprint_html",
            post(api_export_blueprint_html),
        )
        .route("/api/export_datapack", post(api_export_datapack))
        .route("/api/resource_packs", get(api_list_resource_packs))
        .route(
            "/api/resource_pack/upload",
            post(api_upload_resource_pack).layer(DefaultBodyLimit::max(512 * 1024 * 1024)),
        )
        .route(
            "/api/resource_pack/activate",
            post(api_activate_resource_pack),
        )
        .route("/api/resource_pack/paint", post(api_paint_resource_pack))
        .route(
            "/api/resource_pack/download/{filename}",
            get(api_download_resource_pack),
        )
        .route(
            "/api/resource_pack/{filename}",
            delete(api_delete_resource_pack),
        )
        .route(
            "/api/client_jar/upload",
            post(api_upload_client_jar).layer(DefaultBodyLimit::max(128 * 1024 * 1024)),
        )
        .route("/api/client_jar/rescan", post(api_rescan_client_jar))
        .route(
            "/api/client_jar/auto-download",
            post(api_auto_download_client_jar),
        )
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
        .route("/api/parts", get(api_list_parts_and_history))
        .route("/api/parts/reset", post(api_reset_named_part))
        .route("/api/history/rollback", post(api_rollback_history))
        .route(
            "/api/snapshots",
            get(api_list_snapshots).post(api_create_snapshot),
        )
        .route("/api/snapshots/restore", post(api_restore_snapshot))
        .route("/api/recovery", get(api_get_crash_recovery))
        .route("/api/recovery/restore", post(api_apply_crash_recovery))
        .route("/api/recovery/dismiss", post(api_dismiss_crash_recovery))
        .route("/api/wizard/generate", post(api_wizard_generate))
        .route("/api/wizard/tutorial", post(api_wizard_tutorial))
        .route("/api/wizard/tutorial_step", post(api_wizard_tutorial_step))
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
        .route("/api/render/card", post(api_render_showcase_card))
        .route("/api/render/cutaway", post(api_render_cutaway_plan))
        .route("/api/studio/job/{id}", get(api_studio_job))
        .route(
            "/api/studio/export_camera_path",
            post(api_studio_export_camera_path),
        )
        .route(
            "/api/prompt_perturbation",
            get(api_get_prompt_perturbation).post(api_set_prompt_perturbation),
        )
        .route(
            "/api/prompt_perturbation/preview",
            post(api_preview_prompt_perturbation),
        )
        .route("/api/config", get(api_get_config).post(api_set_config))
        .route("/api/audit/run", post(api_audit_run))
        .route("/api/audit/fix", post(api_audit_fix))
        .route("/api/download/{filename}", get(api_download))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            security_and_cors_middleware,
        ))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            catch_panic_middleware,
        ))
        .with_state(state)
}

#[cfg(test)]
pub(crate) fn make_test_app_state(tag: &str) -> (Arc<AppState>, PathBuf) {
    make_test_app_state_with_remote(tag, false)
}

#[cfg(test)]
pub(crate) fn make_test_app_state_with_remote(
    tag: &str,
    allow_remote: bool,
) -> (Arc<AppState>, PathBuf) {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let assets = manifest.join("assets");
    let web = manifest.join("web");
    let tmp = std::env::temp_dir().join(format!(
        "ouranix_ut_{}_{}_{}",
        tag,
        std::process::id(),
        now_unix()
    ));
    let _ = fs::remove_dir_all(&tmp);
    let _ = fs::create_dir_all(&tmp);
    let _ = fs::create_dir_all(tmp.join("exports"));
    let _ = fs::create_dir_all(tmp.join("mods"));
    let _ = fs::create_dir_all(tmp.join("library"));
    let _ = fs::create_dir_all(tmp.join("projects"));
    let mods = Arc::new(crate::lock_order::ModsRwLock::new(
        crate::mods::ModRegistry::init(assets.clone(), tmp.join("mods")),
    ));
    let lib = Arc::new(crate::lock_order::LibraryRwLock::new(
        crate::library::AssetLibrary::init(tmp.join("library"), assets.clone(), None),
    ));
    let wf = WorkflowManager::init(assets.clone(), tmp.join("projects"), mods.clone());
    let st = Arc::new(AppState {
        workflows: wf,
        mods,
        library: lib,
        prompt_perturb: Arc::new(parking_lot::RwLock::new(
            crate::micro_details::PromptPerturbConfig::default(),
        )),
        user_config: Arc::new(parking_lot::RwLock::new(OuranixUserConfig::default())),
        config_path: tmp.join("ouranix_config.json"),
        sse_sessions: Arc::new(parking_lot::RwLock::new(HashMap::new())),
        studio_jobs: Arc::new(parking_lot::RwLock::new(HashMap::new())),
        assets_dir: assets,
        exports_dir: tmp.join("exports"),
        web_dir: web,
        port: 7860,
        tcp_port: 0,
        allow_remote,
        trusted_proxy: false,
        auth_token: None,
        audit_log: Arc::new(crate::audit_log::AuditLogger::noop()),
        http_inflight_sem: Arc::new(tokio::sync::Semaphore::new(DEFAULT_HTTP_MAX_CONCURRENT)),
        http_rate_limiter: Arc::new(parking_lot::Mutex::new(HttpRateLimiter::for_mode(
            allow_remote,
        ))),
        tcp_part_ledger: Arc::new(crate::tcp_weak::TcpPartLedger::new()),
        capture_dedup: Arc::new(crate::mcp::CaptureDedupCache::new()),
        weak_ledger: Arc::new(crate::weak_mode::WeakLedger::new()),
        mutation_ledger: Arc::new(crate::mcp::MutationLedger::new()),
        auth_exchange: Arc::new(parking_lot::Mutex::new(AuthExchangeStore::new())),
    });
    (st, tmp)
}

#[cfg(test)]
pub(crate) async fn send_test_http(addr: std::net::SocketAddr, raw: &str) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    stream.write_all(raw.as_bytes()).await.unwrap();
    let mut buf = Vec::new();
    let _ = stream.read_to_end(&mut buf).await;
    String::from_utf8_lossy(&buf).to_string()
}
