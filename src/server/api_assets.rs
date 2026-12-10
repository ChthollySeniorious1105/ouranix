use super::{AppState, WsEvent, broadcast_workflow_dirty};
use crate::mc_version::{McVersion, normalize_mod_loader};
use crate::mcp::execute_tool;
use crate::mesher::render_minimap_png;
use crate::projects::now_unix;
use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::{Value, json};
use std::fs;
use std::sync::Arc;

#[derive(Deserialize, Default)]
pub(super) struct WorldQuery {
    pub(super) world: Option<String>,
    pub(super) label: Option<String>,
    pub(super) size: Option<u32>,
    pub(super) profile: Option<String>,
    pub(super) domains: Option<String>,
    pub(super) exclude: Option<String>,
    #[serde(rename = "sessionId")]
    pub(super) session_id: Option<String>,
}

pub(super) async fn serve_index(State(st): State<Arc<AppState>>) -> Response {
    super::web_assets::serve(&st.web_dir, "index.html", "text/html; charset=utf-8").await
}

pub(super) async fn serve_manual(State(st): State<Arc<AppState>>) -> Response {
    super::web_assets::serve(&st.web_dir, "manual.html", "text/html; charset=utf-8").await
}

pub(super) async fn serve_vendor(
    State(st): State<Arc<AppState>>,
    AxumPath(filename): AxumPath<String>,
) -> Response {
    if !filename.ends_with(".js") || crate::io_guard::validate_single_filename(&filename).is_err() {
        return (StatusCode::BAD_REQUEST, "Invalid vendor path").into_response();
    }
    super::web_assets::serve(
        &st.web_dir,
        &format!("vendor/{filename}"),
        "application/javascript; charset=utf-8",
    )
    .await
}

/// Establish an `HttpOnly; SameSite=Lax` browser session cookie via JSON body (`{"token":"..."}`
/// or a single-use exchange code `{"code":"..."}` minted by `POST /api/auth/exchange`) so
/// long-lived auth tokens never appear in URL query strings, browser history, or Referer headers.
pub(super) async fn api_auth_session(
    State(st): State<Arc<AppState>>,
    Json(body): Json<Value>,
) -> Response {
    let Some(expected) = st.auth_token.as_deref().filter(|t| !t.is_empty()) else {
        return (
            StatusCode::OK,
            Json(json!({ "ok": true, "auth_required": false })),
        )
            .into_response();
    };
    let code_opt = body
        .get("code")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let authorized = if let Some(code) = code_opt {
        st.auth_exchange.lock().consume(code)
    } else {
        let supplied = body
            .get("token")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        super::security::constant_time_eq(supplied, expected)
    };
    if !authorized {
        let (code_label, msg) = if code_opt.is_some() {
            (
                "INVALID_OR_EXPIRED_EXCHANGE_CODE",
                "One-time auth exchange code is invalid, expired, or already used.",
            )
        } else {
            ("INVALID_AUTH_TOKEN", "Invalid auth token.")
        };
        let mut resp = (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "ok": false, "code": code_label, "error": msg })),
        )
            .into_response();
        resp.headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        return resp;
    }
    let cookie_val = format!("ouranix_token={}; Path=/; HttpOnly; SameSite=Lax", expected);
    let mut resp = (
        StatusCode::OK,
        Json(json!({ "ok": true, "auth_required": true })),
    )
        .into_response();
    if let Ok(hv) = HeaderValue::from_str(&cookie_val) {
        resp.headers_mut().append(header::SET_COOKIE, hv);
    }
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    resp
}

/// Mint a short-TTL, single-use browser login exchange code (`POST /api/auth/exchange`).
/// Protected by header/cookie auth middleware so only an already-authenticated caller
/// (`Authorization: Bearer <TOKEN>` / `X-Ouranix-Token`) can generate a temporary one-time
/// browser handoff link (`/?code=<one_time_nonce>`).
pub(super) async fn api_auth_exchange(
    State(st): State<Arc<AppState>>,
    body_opt: Option<Json<Value>>,
) -> Response {
    if st.auth_token.as_deref().filter(|t| !t.is_empty()).is_none() {
        let mut resp = (
            StatusCode::OK,
            Json(json!({ "ok": true, "auth_required": false })),
        )
            .into_response();
        resp.headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        return resp;
    }
    let requested_ttl = body_opt
        .and_then(|Json(v)| v.get("ttl_secs").and_then(|x| x.as_u64()))
        .unwrap_or(super::security::DEFAULT_EXCHANGE_CODE_TTL_SECS);
    let (code, expires_in_secs) = st.auth_exchange.lock().mint(requested_ttl);
    let mut resp = (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "auth_required": true,
            "code": code,
            "expires_in_secs": expires_in_secs,
            "login_path": format!("/?code={}", code),
            "manual_login_path": format!("/manual?code={}", code),
        })),
    )
        .into_response();
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    resp
}

pub(super) async fn serve_studio_css(State(st): State<Arc<AppState>>) -> Response {
    super::web_assets::serve(&st.web_dir, "studio.css", "text/css; charset=utf-8").await
}

pub(super) async fn serve_js_module(
    State(st): State<Arc<AppState>>,
    AxumPath(filename): AxumPath<String>,
) -> Response {
    if !filename.ends_with(".js") || crate::io_guard::validate_single_filename(&filename).is_err() {
        return (StatusCode::BAD_REQUEST, "Invalid JS path").into_response();
    }
    super::web_assets::serve(
        &st.web_dir,
        &format!("js/{filename}"),
        "application/javascript; charset=utf-8",
    )
    .await
}

pub(super) async fn serve_atlas_png(State(st): State<Arc<AppState>>) -> Response {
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
    let fallback = crate::base_atlas::load_or_synthesize_base_atlas(&st.assets_dir).atlas_png_bytes;
    if !fallback.is_empty() {
        return (
            [
                (header::CONTENT_TYPE, "image/png"),
                (header::CACHE_CONTROL, "no-store, no-cache, must-revalidate"),
                (header::PRAGMA, "no-cache"),
            ],
            fallback,
        )
            .into_response();
    }
    StatusCode::NOT_FOUND.into_response()
}

pub(super) async fn serve_atlas_meta(State(st): State<Arc<AppState>>) -> Response {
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

pub(super) async fn api_atlas_animations() -> Response {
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

pub(super) async fn serve_atlas_anim_strip() -> Response {
    if let Some(pack) = crate::anim_tex::get_active_anim_pack()
        && !pack.strip_png.is_empty()
    {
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
    StatusCode::NOT_FOUND.into_response()
}

pub(super) async fn api_info(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
) -> Json<Value> {
    let wf = st.workflows.get_or_create(q.world.as_deref(), None);
    let (info, display_entities) = {
        let w = wf.world.read();
        (w.info(), w.display_entities.clone())
    };
    let (
        mod_count,
        mod_blocks,
        atlas_version,
        atlas_grid_cols,
        atlas_is_fallback,
        atlas_mode,
        atlas_diagnostics,
        atlas_source,
        client_jars_dir,
        active_rp_name,
        atlas_loading,
    ) = {
        let m = st.mods.read();
        (
            m.mods.len(),
            m.blocks.len(),
            m.atlas_version,
            m.grid_cols,
            m.atlas_is_fallback,
            m.atlas_mode(),
            m.atlas_diagnostics(),
            m.atlas_source.clone(),
            m.client_jars_dir.to_string_lossy().to_string(),
            m.active_resource_pack
                .as_ref()
                .map(|rp| rp.info.name.clone()),
            m.atlas_loading.load(std::sync::atomic::Ordering::Acquire),
        )
    };
    let is_fallback_effective = atlas_mode == "procedural_fallback";
    let mut v = serde_json::to_value(info).unwrap_or_else(|_| json!({}));
    v["world_id"] = json!(wf.id);
    v["contract_version"] = json!(crate::mcp::CONTRACT_VERSION);
    v["session_epoch_id"] = json!(st.mutation_ledger.session_epoch_id());
    v["op_id_cache_ephemeral"] = json!(true);
    v["display_entities"] = serde_json::to_value(display_entities).unwrap_or_else(|_| json!([]));
    v["mods"] = json!({
        "mod_count": mod_count,
        "mod_blocks": mod_blocks,
        "atlas_version": atlas_version,
        "atlas_grid_cols": atlas_grid_cols,
    });
    v["atlas_mode"] = json!(atlas_mode);
    v["atlas_diagnostics"] = serde_json::to_value(&atlas_diagnostics).unwrap_or(Value::Null);
    v["atlas"] = json!({
        "atlas_mode": atlas_mode,
        "is_fallback": is_fallback_effective,
        "base_is_fallback": atlas_is_fallback,
        "loading": atlas_loading,
        "loading_message": if atlas_loading {
            "正在提取本地 MC 贴图（首次约 5 秒），完成后自动刷新画面..."
        } else {
            ""
        },
        "source": atlas_source,
        "client_jars_dir": client_jars_dir,
        "active_resource_pack": active_rp_name,
        "diagnostics": atlas_diagnostics,
    });
    v["gpu"] = serde_json::to_value(crate::gpu::gpu_status()).unwrap_or(Value::Null);
    v["tcp_weak_port"] = json!(st.tcp_port);
    v["audit"] = json!({
        "path": st.audit_log.path().map(|p| p.to_string_lossy().to_string()),
        "write_failures": st.audit_log.write_failures(),
    });
    v["safe_mode"] = json!(st.workflows.is_safe_mode());
    v["corrupted_worlds"] =
        serde_json::to_value(st.workflows.corrupted_worlds()).unwrap_or_else(|_| json!([]));
    Json(v)
}

pub(super) async fn api_doctor(State(st): State<Arc<AppState>>) -> Json<Value> {
    let data_dir = st
        .assets_dir
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| st.assets_dir.clone());
    let report = crate::doctor::run_doctor(&crate::doctor::DoctorOptions {
        data_dir,
        host: "127.0.0.1".to_string(),
        port: st.port,
        tcp_port: st.tcp_port,
        no_gpu: !crate::gpu::gpu_status().enabled,
        live_server: true,
        safe_mode: st.workflows.is_safe_mode(),
    });
    Json(serde_json::to_value(report).unwrap_or_else(|_| json!({ "ok": false })))
}

pub(super) async fn api_diag(State(st): State<Arc<AppState>>) -> Json<Value> {
    let data_dir = st
        .assets_dir
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| st.assets_dir.clone());
    let doctor = crate::doctor::run_doctor(&crate::doctor::DoctorOptions {
        data_dir,
        host: "127.0.0.1".to_string(),
        port: st.port,
        tcp_port: st.tcp_port,
        no_gpu: !crate::gpu::gpu_status().enabled,
        live_server: true,
        safe_mode: st.workflows.is_safe_mode(),
    });
    let calls = st.audit_log.recent_tool_calls();
    let workflows = st.workflows.list_summaries();
    let corrupted = st.workflows.corrupted_worlds();
    Json(json!({
        "ok": true,
        "version": env!("CARGO_PKG_VERSION"),
        "safe_mode": st.workflows.is_safe_mode(),
        "doctor": doctor,
        "ring_capacity": crate::audit_log::TOOL_CALL_RING_CAPACITY,
        "recent_tool_calls": calls,
        "workflows": workflows,
        "corrupted_worlds": corrupted
    }))
}

pub(super) async fn api_diag_bundle(State(st): State<Arc<AppState>>) -> Response {
    let data_dir = st
        .assets_dir
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| st.assets_dir.clone());
    let doctor = crate::doctor::run_doctor(&crate::doctor::DoctorOptions {
        data_dir: data_dir.clone(),
        host: "127.0.0.1".to_string(),
        port: st.port,
        tcp_port: st.tcp_port,
        no_gpu: !crate::gpu::gpu_status().enabled,
        live_server: true,
        safe_mode: st.workflows.is_safe_mode(),
    });
    let workflows: Vec<Value> = st
        .workflows
        .list_summaries()
        .into_iter()
        .filter_map(|s| serde_json::to_value(s).ok())
        .collect();
    let input = crate::diag::DiagBundleInput {
        data_dir,
        doctor,
        recent_tool_calls: st.audit_log.recent_tool_calls(),
        live_server_reached: true,
        workflows,
        corrupted_worlds: st.workflows.corrupted_worlds(),
    };
    match crate::diag::build_diag_zip_bytes(&input) {
        Ok(bytes) => {
            let fname = format!(
                "ouranix-diag-v{}-{}.zip",
                env!("CARGO_PKG_VERSION"),
                crate::projects::now_unix()
            );
            let mut resp = (StatusCode::OK, bytes).into_response();
            resp.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/zip"),
            );
            if let Ok(cd) = HeaderValue::from_str(&format!("attachment; filename=\"{}\"", fname)) {
                resp.headers_mut().insert(header::CONTENT_DISPOSITION, cd);
            }
            resp
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub(super) struct RecipeQuery {
    pub world: Option<String>,
    pub name: Option<String>,
    pub author: Option<String>,
    pub prompt: Option<String>,
    pub seed: Option<u64>,
    pub download: Option<bool>,
}

pub(super) async fn api_recipe(
    State(st): State<Arc<AppState>>,
    Query(q): Query<RecipeQuery>,
) -> Response {
    let wf = st.workflows.get_or_create(q.world.as_deref(), None);
    let (w_name, mc_ver, non_air, active_refspec) = {
        let w = wf.world.read();
        let info = w.info();
        (
            w.name.clone(),
            w.mc_version.as_str().to_string(),
            info.non_air_blocks,
            w.refspec.clone(),
        )
    };
    let steps = wf.snapshot_recipe_steps();
    let name = q
        .name
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| w_name.clone());
    let recipe = crate::recipe::RecipeFile {
        schema: crate::recipe::RECIPE_SCHEMA_V1.to_string(),
        name: name.clone(),
        description: Some(format!(
            "Exported from Ouranix world '{}' ({} recorded steps)",
            wf.id,
            steps.len()
        )),
        author: q.author.filter(|s| !s.trim().is_empty()),
        prompt: q.prompt.filter(|s| !s.trim().is_empty()),
        ouranix_version: Some(env!("CARGO_PKG_VERSION").to_string()),
        mc_version: mc_ver,
        seed: q.seed.unwrap_or(2026),
        refspec_sha256: active_refspec
            .as_ref()
            .map(|r| r.refspec_sha256.clone())
            .filter(|s| !s.is_empty()),
        reference_images: active_refspec
            .as_ref()
            .map(|r| r.sources.clone())
            .unwrap_or_default(),
        refspec: active_refspec,
        vars: std::collections::BTreeMap::new(),
        steps,
        expected_metrics: Some(crate::recipe::RecipeExpectedMetrics {
            non_air_blocks: Some(non_air),
            audit_verdict: None,
            min_structural_score: None,
        }),
    };
    let body = serde_json::to_string_pretty(&recipe).unwrap_or_else(|_| "{}".to_string());
    let mut resp = (StatusCode::OK, body).into_response();
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json; charset=utf-8"),
    );
    if q.download.unwrap_or(false) {
        let stem = crate::projects::sanitize_world_id(&name);
        if let Ok(cd) =
            HeaderValue::from_str(&format!("attachment; filename=\"{}.recipe.json\"", stem))
        {
            resp.headers_mut().insert(header::CONTENT_DISPOSITION, cd);
        }
    }
    resp
}

pub(super) async fn api_gpu() -> Json<Value> {
    Json(
        serde_json::to_value(crate::gpu::gpu_status())
            .unwrap_or_else(|_| json!({ "enabled": false })),
    )
}

pub(super) async fn api_minimap_png(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
) -> Response {
    let wf = st.workflows.get_or_create(q.world.as_deref(), None);
    let size = q.size.unwrap_or(240).clamp(96, 512);
    let (png, bounds) = {
        let w = wf.world.read();
        render_minimap_png(&w, size)
    };
    let mut h = HeaderMap::new();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("image/png"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let Ok(hv) = HeaderValue::from_str(&format!(
        "{},{},{},{}",
        bounds[0], bounds[1], bounds[2], bounds[3]
    )) {
        h.insert("X-Minimap-Bounds", hv);
    }
    (StatusCode::OK, h, png).into_response()
}

pub(super) async fn api_regions(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
) -> Response {
    let wf = st.workflows.get_or_create(q.world.as_deref(), None);
    let locks: Vec<_> = wf.world.read().region_locks.values().cloned().collect();
    Json(json!({ "world_id": wf.id, "regions": locks })).into_response()
}

pub(super) async fn api_get_annotations(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
) -> Response {
    let wf = st.workflows.get_or_create(q.world.as_deref(), None);
    let anns = wf.world.read().annotations.clone();
    Json(json!({ "world_id": wf.id, "annotations": anns })).into_response()
}

pub(super) async fn api_add_annotation(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(body): Json<Value>,
) -> Response {
    let wid = body
        .get("world_id")
        .and_then(|v| v.as_str())
        .or(q.world.as_deref());
    let wf = st.workflows.get_or_create(wid, None);
    let x = body.get("x").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
    let y = body.get("y").and_then(|v| v.as_i64()).unwrap_or(64) as i32;
    let z = body.get("z").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
    let x1 = body.get("x1").and_then(|v| v.as_i64()).map(|v| v as i32);
    let y1 = body.get("y1").and_then(|v| v.as_i64()).map(|v| v as i32);
    let z1 = body.get("z1").and_then(|v| v.as_i64()).map(|v| v as i32);
    let note = body
        .get("note")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let cam = body
        .get("camera_pos")
        .and_then(|v| v.as_array())
        .and_then(|a| {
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
    Json(json!({ "ok": true, "world_id": wf.id, "annotation": ann, "annotations": all }))
        .into_response()
}

pub(super) async fn api_delete_annotation(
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

pub(super) async fn api_clear_annotations(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
) -> Response {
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
pub(super) struct ModImportQuery {
    filename: Option<String>,
    local_path: Option<String>,
}

#[derive(Deserialize, Default)]
pub(super) struct ModBlocksQuery {
    namespace: Option<String>,
    query: Option<String>,
    shape: Option<String>,
    color: Option<String>,
    limit: Option<usize>,
    offset: Option<usize>,
}

pub(super) async fn api_list_mods(State(st): State<Arc<AppState>>) -> Response {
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

pub(super) async fn api_list_custom_heads(State(st): State<Arc<AppState>>) -> Response {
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

pub(super) async fn api_import_mod(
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
        Ok(Err(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": format!("模组解析任务异常: {}", e) })),
        )
            .into_response(),
    }
}

pub(super) async fn api_search_mod_blocks(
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

pub(super) async fn api_delete_mod(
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
        Ok(Err(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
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
pub(super) async fn api_list_display_entities(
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

pub(super) async fn api_spawn_display_entities(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(body): Json<Value>,
) -> Response {
    match execute_tool(
        st,
        "ouranix_spawn_display_entities",
        &body,
        q.world.as_deref(),
    )
    .await
    {
        Ok(v) => Json(v).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
    }
}

pub(super) async fn api_clear_display_entities(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    body: Option<Json<Value>>,
) -> Response {
    let args = body.map(|b| b.0).unwrap_or_else(|| json!({ "all": true }));
    match execute_tool(
        st,
        "ouranix_clear_display_entities",
        &args,
        q.world.as_deref(),
    )
    .await
    {
        Ok(v) => Json(v).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
    }
}

// ---------------------------------------------------------------------------
// v1.0.0 Interactive Display Entity Micro-Sculpt Studio Endpoints
// ---------------------------------------------------------------------------
pub(super) async fn api_update_display_entity(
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
            Json(json!({ "ok": true, "entity": ent, "display_entities": displays, "info": info }))
                .into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
    }
}

pub(super) async fn api_delete_display_entity(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(body): Json<Value>,
) -> Response {
    let wid = body
        .get("world_id")
        .and_then(|v| v.as_str())
        .or(q.world.as_deref());
    let id = body
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if id.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "缺少展示实体 id" })),
        )
            .into_response();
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
    Json(json!({ "ok": true, "removed": removed, "display_entities": displays, "info": info }))
        .into_response()
}

pub(super) async fn api_mirror_display_entities(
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
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
    }
}

pub(super) async fn api_display_entities_mcfunction(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(req): Json<crate::variants::DisplayMcFunctionReq>,
) -> Response {
    let wid = req.world_id.as_deref().or(q.world.as_deref());
    let wf = st.workflows.get_or_create(wid, None);
    let (commands, mc_ver) = {
        let w = wf.world.read();
        (
            crate::variants::generate_creative_mcfunction(&w, &req),
            w.mc_version.as_str().to_string(),
        )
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
pub(super) async fn api_color_solve_gradient(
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
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
    }
}

pub(super) async fn api_color_paint_region(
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
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
    }
}

// ---------------------------------------------------------------------------
// v1.0.0 Region Design Variants (Branch Snapshots & Lossless Switching!)
// ---------------------------------------------------------------------------
pub(super) async fn api_variants_list(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
) -> Response {
    let wf = st.workflows.get_or_create(q.world.as_deref(), None);
    let (list, active_id) = {
        let w = wf.world.read();
        (
            crate::variants::list_variants(&w),
            w.active_variant_id.clone(),
        )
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

pub(super) async fn api_variants_save(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(mut req): Json<crate::variants::SaveVariantReq>,
) -> Response {
    let wid = req.world_id.as_deref().or(q.world.as_deref());
    let wf = st.workflows.get_or_create(wid, None);
    // If no browser viewport thumbnail was supplied, render one server-side so cards are never blank!
    if req.thumbnail.trim().is_empty() {
        let snap_opt = {
            let w = wf.world.read();
            let b = req.bounds.or_else(|| w.occupied_bounds());
            b.map(|bb| (w.clone_for_studio(false), bb))
        };
        if let Some((w_snap, bb)) = snap_opt
            && let Ok(thumb) = tokio::task::spawn_blocking(move || {
                crate::variants::render_variant_thumbnail_data_url(&w_snap, bb)
            })
            .await
        {
            req.thumbnail = thumb;
        }
    }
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
                json!({ "type": "variants_updated", "world_id": wf.id, "variants": list })
                    .to_string(),
            ));
            Json(json!({ "ok": true, "variant": summary, "variants": list })).into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
    }
}

pub(super) async fn api_variants_draft(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(req): Json<crate::variants::DraftVariantsReq>,
) -> Response {
    match crate::decisions::run_draft_variants(st, req, q.world.as_deref()).await {
        Ok((payload, _)) => Json(payload).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
    }
}

pub(super) async fn api_variants_apply(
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
                broadcast_workflow_dirty(
                    &st,
                    &wf,
                    dirty,
                    &format!("切换设计方案: {}", summary.name),
                );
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
                json!({ "type": "variants_updated", "world_id": wf.id, "variants": list })
                    .to_string(),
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
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
    }
}

pub(super) async fn api_variants_rename(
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
        Ok((summary, list)) => {
            Json(json!({ "ok": true, "variant": summary, "variants": list })).into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
    }
}

pub(super) async fn api_variants_delete(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(body): Json<Value>,
) -> Response {
    let wid = body
        .get("world_id")
        .and_then(|v| v.as_str())
        .or(q.world.as_deref());
    let id = body
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let wf = st.workflows.get_or_create(wid, None);
    let res = {
        let mut w = wf.world.write();
        match crate::variants::delete_variant(&mut w, &id) {
            Ok(rem) => Ok((rem, crate::variants::list_variants(&w))),
            Err(e) => Err(e),
        }
    };
    match res {
        Ok((remaining, list)) => {
            Json(json!({ "ok": true, "remaining": remaining, "variants": list })).into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
    }
}

pub(super) async fn api_variants_commit(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(req): Json<crate::variants::CommitVariantReq>,
) -> Response {
    let wid = req.world_id.as_deref().or(q.world.as_deref());
    let wf = st.workflows.get_or_create(wid, None);
    let wf_b = wf.clone();
    let req_b = req.clone();
    let res = tokio::task::spawn_blocking(move || {
        let mut w = wf_b.world.write();
        match crate::variants::commit_variant(&mut w, &req_b) {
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
    })
    .await
    .unwrap_or_else(|e| Err(format!("Commit worker error: {}", e)));
    match res {
        Ok((summary, dirty, pruned, info, displays, list)) => {
            if !dirty.is_empty() {
                broadcast_workflow_dirty(
                    &st,
                    &wf,
                    dirty,
                    &format!("敲定设计方案: {}", summary.name),
                );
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
                json!({ "type": "variants_updated", "world_id": wf.id, "variants": list })
                    .to_string(),
            ));
            let wf_audit = wf.clone();
            let audit_after = tokio::task::spawn_blocking(move || {
                let w = wf_audit.world.read();
                crate::weak_mode::run_craft_audit(&w, &json!({}))
                    .unwrap_or_else(|e| json!({ "verdict": "UNKNOWN", "error": e }))
            })
            .await
            .unwrap_or_else(|e| json!({ "verdict": "UNKNOWN", "error": e.to_string() }));
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({
                    "type": "variant_committed",
                    "world_id": wf.id,
                    "id": summary.id,
                    "name": summary.name,
                    "by": "human",
                    "audit_after": audit_after,
                })
                .to_string(),
            ));
            Json(json!({
                "ok": true,
                "variant": summary,
                "pruned": pruned,
                "audit_after": audit_after,
                "variants": list,
                "info": info
            }))
            .into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
    }
}

pub(super) async fn api_decisions_create(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(body): Json<Value>,
) -> Response {
    match crate::decisions::run_ask_decision(&st, &body, q.world.as_deref()) {
        Ok((rec, resp)) => {
            let mut full = resp;
            if let Some(obj) = full.as_object_mut() {
                obj.insert(
                    "decision_full".into(),
                    serde_json::to_value(rec).unwrap_or(Value::Null),
                );
            }
            Json(full).into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
    }
}

pub(super) async fn api_decisions_pending(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
) -> Response {
    let list = st.workflows.decisions.list_pending(q.world.as_deref());
    Json(json!({
        "ok": true,
        "count": list.len(),
        "decisions": list,
    }))
    .into_response()
}

#[derive(Deserialize)]
pub(super) struct ChoicesQuery {
    pub task_id: Option<String>,
    pub agent_id: Option<String>,
    pub limit: Option<usize>,
    pub format: Option<String>,
}

pub(super) async fn api_decisions_choices(
    State(st): State<Arc<AppState>>,
    Query(q): Query<ChoicesQuery>,
) -> Response {
    let limit = q.limit.unwrap_or(200);
    let (summary, entries) = st.workflows.decisions.read_choice_telemetry(
        q.task_id.as_deref().filter(|s| !s.trim().is_empty()),
        q.agent_id.as_deref().filter(|s| !s.trim().is_empty()),
        limit,
    );
    if q.format.as_deref() == Some("jsonl") {
        let mut body = String::new();
        for e in &entries {
            if let Ok(line) = serde_json::to_string(e) {
                body.push_str(&line);
                body.push('\n');
            }
        }
        return (
            [(
                axum::http::header::CONTENT_TYPE,
                "application/x-ndjson; charset=utf-8",
            )],
            body,
        )
            .into_response();
    }
    Json(json!({
        "ok": true,
        "summary": summary,
        "entries": entries,
    }))
    .into_response()
}

pub(super) async fn api_decisions_get(
    State(st): State<Arc<AppState>>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Response {
    match st.workflows.decisions.get(&id) {
        Some(rec) => Json(json!({ "ok": true, "decision": rec })).into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "code": "DECISION_NOT_FOUND", "error": format!("Decision '{}' not found", id) })),
        )
            .into_response(),
    }
}

pub(super) async fn api_decisions_answer(
    State(st): State<Arc<AppState>>,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let choice_index = body
        .get("choice")
        .or_else(|| body.get("index"))
        .and_then(|v| v.as_u64())
        .map(|n| n as usize);
    let variant_id = body
        .get("variant_id")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let by = body
        .get("by")
        .and_then(|v| v.as_str())
        .unwrap_or("human_studio")
        .to_string();
    let reason = body
        .get("reason")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let prune_others = body
        .get("prune_others")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);

    match crate::decisions::run_answer_decision(
        st,
        &id,
        choice_index,
        variant_id.as_deref(),
        &by,
        reason,
        prune_others,
        true,
    )
    .await
    {
        Ok((_rec, resp)) => Json(resp).into_response(),
        Err(e) => {
            let status = match e {
                crate::decisions::DecisionError::NotFound(_) => StatusCode::NOT_FOUND,
                crate::decisions::DecisionError::AlreadyAnswered { .. }
                | crate::decisions::DecisionError::Cancelled(_) => StatusCode::CONFLICT,
                crate::decisions::DecisionError::InvalidOption(_) => StatusCode::BAD_REQUEST,
            };
            (
                status,
                Json(json!({ "ok": false, "code": e.code(), "error": e.message() })),
            )
                .into_response()
        }
    }
}

pub(super) async fn api_decisions_cancel(
    State(st): State<Arc<AppState>>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Response {
    match crate::decisions::run_cancel_decision(&st, &id) {
        Ok((_rec, resp)) => Json(resp).into_response(),
        Err(e) => {
            let status = match e {
                crate::decisions::DecisionError::NotFound(_) => StatusCode::NOT_FOUND,
                _ => StatusCode::CONFLICT,
            };
            (
                status,
                Json(json!({ "ok": false, "code": e.code(), "error": e.message() })),
            )
                .into_response()
        }
    }
}

// ============================================================================
// v0.10.0 Persistent 3D Structure Asset Library REST Endpoints (<root>/library/)
// ============================================================================
#[derive(Deserialize, Default)]
pub(super) struct LibraryQuery {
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

pub(super) async fn api_list_library(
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

pub(super) async fn api_library_thumb(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    let clean = crate::library::sanitize_asset_id(&id);
    let lib_dir = st.library.read().library_dir.clone();
    let thumb_name = format!("{}.png", clean);
    let Ok(path) = crate::io_guard::resolve_confined_existing_file(&lib_dir, &thumb_name) else {
        return (StatusCode::NOT_FOUND, "Thumbnail not found").into_response();
    };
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

pub(super) async fn api_library_save(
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
            if let Some(txt) = v
                .get("content")
                .and_then(|c| c.get(0))
                .and_then(|x| x.get("text"))
                .and_then(|t| t.as_str())
                && let Ok(parsed) = serde_json::from_str::<Value>(txt)
            {
                return Json(parsed).into_response();
            }
            Json(json!({ "ok": true, "result": v })).into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub(super) struct LibImportQuery {
    filename: Option<String>,
    name: Option<String>,
    category: Option<String>,
    tree_path: Option<String>,
    tags: Option<String>,
}

pub(super) async fn api_library_import(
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
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "ok": false, "error": "Invalid JSON body" })),
            )
                .into_response();
        };
        let mut args = jv;
        if let Some(obj) = args.as_object_mut() {
            obj.insert("action".into(), json!("import_file"));
        }
        return match execute_tool(st, "ouranix_template", &args, None).await {
            Ok(v) => {
                if let Some(txt) = v
                    .get("content")
                    .and_then(|c| c.get(0))
                    .and_then(|x| x.get("text"))
                    .and_then(|t| t.as_str())
                    && let Ok(parsed) = serde_json::from_str::<Value>(txt)
                {
                    return Json(parsed).into_response();
                }
                Json(json!({ "ok": true, "result": v })).into_response()
            }
            Err(e) => (
                StatusCode::BAD_REQUEST,
                Json(json!({ "ok": false, "error": e })),
            )
                .into_response(),
        };
    }

    let fname = q
        .filename
        .unwrap_or_else(|| "uploaded.litematic".to_string());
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
        Ok(Err(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub(super) async fn api_library_paste(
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
            if let Some(txt) = v
                .get("content")
                .and_then(|c| c.get(0))
                .and_then(|x| x.get("text"))
                .and_then(|t| t.as_str())
                && let Ok(parsed) = serde_json::from_str::<Value>(txt)
            {
                return Json(parsed).into_response();
            }
            Json(json!({ "ok": true, "result": v })).into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
    }
}

pub(super) async fn api_library_export_pack(
    State(st): State<Arc<AppState>>,
    Json(mut body): Json<Value>,
) -> Response {
    if let Some(obj) = body.as_object_mut() {
        obj.insert("action".into(), json!("export_pack"));
    }
    match execute_tool(st, "ouranix_template", &body, None).await {
        Ok(v) => {
            if let Some(txt) = v
                .get("content")
                .and_then(|c| c.get(0))
                .and_then(|x| x.get("text"))
                .and_then(|t| t.as_str())
                && let Ok(parsed) = serde_json::from_str::<Value>(txt)
            {
                return Json(parsed).into_response();
            }
            Json(json!({ "ok": true, "result": v })).into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
    }
}

pub(super) async fn api_library_delete(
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
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
    }
}

pub(super) async fn api_set_mc_version(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(body): Json<Value>,
) -> Response {
    let wid = body
        .get("world_id")
        .and_then(|v| v.as_str())
        .or(q.world.as_deref());
    let ver_raw = body
        .get("mc_version")
        .and_then(|v| v.as_str())
        .unwrap_or("1.21.11");
    let ver = match McVersion::parse(ver_raw) {
        Ok(v) => v,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "ok": false, "error": e })),
            )
                .into_response();
        }
    };
    let convert_existing = body
        .get("convert_existing")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let loader_opt = body
        .get("mod_loader")
        .and_then(|v| v.as_str())
        .map(normalize_mod_loader);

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
        format!(
            "已切换至 MC {}（自动替换 {} 个不兼容方块）",
            ver.as_str(),
            converted
        )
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

#[cfg(test)]
mod tests {
    use crate::server::{build_router, make_test_app_state, send_test_http};

    #[tokio::test]
    async fn test_api_assets_info_js_manual_and_path_traversal_rejection() {
        let (st, tmp) = make_test_app_state("api_assets");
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

        let info_resp = send_test_http(
            addr,
            &format!(
                "GET /api/info HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
                addr
            ),
        )
        .await;
        assert!(
            info_resp.starts_with("HTTP/1.1 200"),
            "GET /api/info failed: {}",
            info_resp
        );
        assert!(
            info_resp.contains("\"audit\""),
            "GET /api/info must expose audit stats"
        );
        assert!(
            info_resp.contains("\"atlas\""),
            "GET /api/info must expose atlas stats"
        );
        assert!(
            info_resp.contains("\"atlas_mode\":\"vanilla_jar\"")
                || info_resp.contains("\"atlas_mode\":\"procedural_fallback\""),
            "GET /api/info must expose explicit atlas_mode: {}",
            info_resp
        );
        assert!(
            info_resp.contains("\"atlas_diagnostics\""),
            "GET /api/info must expose structured atlas_diagnostics"
        );

        let index_resp = send_test_http(
            addr,
            &format!(
                "GET / HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
                addr
            ),
        )
        .await;
        assert!(index_resp.starts_with("HTTP/1.1 200"), "GET / failed");
        assert!(index_resp.contains("fallbackAtlasFooterBar"));
        assert!(index_resp.contains("未安装版本 jar，贴图存在问题"));
        assert!(index_resp.contains("data-action=\"importClientJar\""));
        assert!(index_resp.contains("data-action=\"rescanClientJar\""));
        assert!(index_resp.contains("studioFallbackNotice"));
        assert!(
            !index_resp.to_ascii_lowercase().contains("onclick="),
            "index.html must contain zero inline onclick"
        );

        let js_ok = send_test_http(
            addr,
            &format!(
                "GET /js/ui_bindings.js HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
                addr
            ),
        )
        .await;
        assert!(
            js_ok.starts_with("HTTP/1.1 200"),
            "GET /js/ui_bindings.js failed: {}",
            js_ok
        );
        assert!(js_ok.contains("bindDeclarativeEvents"));
        assert!(js_ok.contains("data-action"));

        let js_bad = send_test_http(
            addr,
            &format!(
                "GET /js/..%2FCargo.toml HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
                addr
            ),
        )
        .await;
        assert!(
            js_bad.starts_with("HTTP/1.1 400") || js_bad.starts_with("HTTP/1.1 404"),
            "Path traversal in /js/ must be rejected: {}",
            js_bad
        );

        let manual = send_test_http(
            addr,
            &format!(
                "GET /manual HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
                addr
            ),
        )
        .await;
        assert!(
            manual.starts_with("HTTP/1.1 200"),
            "GET /manual failed: {}",
            manual
        );
        assert!(
            manual.contains("js/manual.js"),
            "Manual must load external js/manual.js"
        );

        let bad_jar = send_test_http(
            addr,
            &format!(
                "POST /api/client_jar/upload?name=evil.exe HTTP/1.1\r\nHost: {}\r\nContent-Type: application/octet-stream\r\nContent-Length: 4\r\nConnection: close\r\n\r\nABCD",
                addr
            ),
        )
        .await;
        assert!(
            bad_jar.starts_with("HTTP/1.1 400"),
            "Non-.jar upload must be 400: {}",
            bad_jar
        );

        srv.abort();
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
