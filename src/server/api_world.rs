use super::api_assets::WorldQuery;
use super::{AppState, WsEvent, broadcast_workflow_dirty};
use crate::export_mca::{
    export_legacy_schematic, export_litematic_with_version, export_schem_v3, export_world_mc12111,
    patch_world_mc_inplace,
};
use crate::import_world::{
    ImportOptions, apply_parsed_ovox, apply_parsed_schematic, inspect_schematic_header,
    parse_ovox_bytes, parse_schematic_bytes_offlock,
};
use crate::mapart::{MapArtConfig, build_mapart_in_world, preview_mapart};
use crate::mc_version::McVersion;
use crate::mcp::execute_tool;
use crate::projects::{now_unix, sanitize_world_id};
use crate::resolve::resolve_world;
use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

pub(super) async fn api_list_workflows(State(st): State<Arc<AppState>>) -> Json<Value> {
    Json(json!({
        "active_id": *st.workflows.active_id.read(),
        "port": st.port,
        "workflows": st.workflows.list_summaries(),
    }))
}

pub(super) async fn api_create_workflow(
    State(st): State<Arc<AppState>>,
    Json(body): Json<Value>,
) -> Response {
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
        .map(sanitize_world_id)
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

pub(super) async fn api_select_workflow(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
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

pub(super) async fn api_save_workflow(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    match st.workflows.save_workflow(Some(&id)) {
        Ok(meta) => Json(json!({
            "ok": true,
            "saved": meta,
            "workflows": st.workflows.list_summaries(),
        }))
        .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e })),
        )
            .into_response(),
    }
}

pub(super) async fn api_load_workflow(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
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

pub(super) async fn api_delete_workflow(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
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

pub(super) async fn api_undo(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
) -> Response {
    match execute_tool(st, "ouranix_undo", &json!({}), q.world.as_deref()).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => Json(json!({ "error": e })).into_response(),
    }
}

pub(super) async fn api_redo(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
) -> Response {
    match execute_tool(st, "ouranix_redo", &json!({}), q.world.as_deref()).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => Json(json!({ "error": e })).into_response(),
    }
}

pub(super) async fn api_export(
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

    let ver_ov = match body
        .as_ref()
        .and_then(|b| b.get("mc_version"))
        .and_then(|v| v.as_str())
    {
        Some(s) if !s.trim().is_empty() => match McVersion::parse(s) {
            Ok(v) => Some(v),
            Err(e) => {
                return (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response();
            }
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
        let resolved_patch = match crate::io_guard::resolve_user_path_for_mode(
            st.allow_remote,
            &[&st.exports_dir, &st.workflows.projects_dir],
            patch_dir,
            true,
            false,
            "in-place world patch target",
        ) {
            Ok(p) => p,
            Err(e) => {
                return (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response();
            }
        };
        let backup = body
            .as_ref()
            .and_then(|b| b.get("backup"))
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        let res = {
            let w = wf.world.read();
            patch_world_mc_inplace(&w, &resolved_patch, ver_ov, backup)
        };
        return match res {
            Ok(p) => Json(json!({ "ok": true, "world_id": wf.id, "patch": p })).into_response(),
            Err(e) => (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": e.to_string() })),
            )
                .into_response(),
        };
    }
    let res = {
        let w = wf.world.read();
        export_world_mc12111(
            &w,
            &st.exports_dir,
            &st.assets_dir,
            name_ov.as_deref(),
            ver_ov,
        )
    };
    match res {
        Ok(exp) => Json(json!({
            "ok": true,
            "world_id": wf.id,
            "export": exp,
            "download_url": format!("/api/download/{}", exp.zip_filename)
        }))
        .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub(super) async fn api_export_schem(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    body: Option<Json<Value>>,
) -> Response {
    let body_v = body.map(|b| b.0).unwrap_or_else(|| json!({}));
    let wid = body_v
        .get("world_id")
        .and_then(|v| v.as_str())
        .or(q.world.as_deref());
    let name_ov = body_v
        .get("name")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let ver_ov = match body_v.get("mc_version").and_then(|v| v.as_str()) {
        Some(s) if !s.trim().is_empty() => match McVersion::parse(s) {
            Ok(v) => Some(v),
            Err(e) => {
                return (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response();
            }
        },
        _ => None,
    };
    let bounds = parse_bounds_opt(&body_v);
    let auto_resolve = body_v
        .get("auto_resolve")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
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

pub(super) fn parse_bounds_opt(v: &Value) -> Option<[i32; 6]> {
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

pub(super) async fn api_export_litematic(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    body: Option<Json<Value>>,
) -> Response {
    let body_v = body.map(|b| b.0).unwrap_or_else(|| json!({}));
    let wid = body_v
        .get("world_id")
        .and_then(|v| v.as_str())
        .or(q.world.as_deref());
    let name_ov = body_v
        .get("name")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let ver_ov = match body_v.get("mc_version").and_then(|v| v.as_str()) {
        Some(s) if !s.trim().is_empty() => match McVersion::parse(s) {
            Ok(v) => Some(v),
            Err(e) => {
                return (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response();
            }
        },
        _ => None,
    };
    let lit_ver_ov = body_v
        .get("litematic_version")
        .and_then(|v| v.as_i64())
        .map(|v| v as i32);
    let bounds = parse_bounds_opt(&body_v);
    let auto_resolve = body_v
        .get("auto_resolve")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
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
        export_litematic_with_version(
            &w,
            bounds,
            &st.exports_dir,
            name_ov.as_deref(),
            ver_ov,
            lit_ver_ov,
        )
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

pub(super) async fn api_export_schematic(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    body: Option<Json<Value>>,
) -> Response {
    let body_v = body.map(|b| b.0).unwrap_or_else(|| json!({}));
    let wid = body_v
        .get("world_id")
        .and_then(|v| v.as_str())
        .or(q.world.as_deref());
    let name_ov = body_v
        .get("name")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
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
pub(super) struct MapArtQuery {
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

pub(super) async fn api_mapart_preview(
    State(_st): State<Arc<AppState>>,
    Query(q): Query<MapArtQuery>,
    body: Bytes,
) -> Response {
    if body.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Empty image payload" })),
        )
            .into_response();
    }
    let cfg = q.to_config();
    match preview_mapart(&body, &cfg) {
        Ok(rep) => Json(json!({ "ok": true, "preview": rep })).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

pub(super) async fn api_mapart_build(
    State(st): State<Arc<AppState>>,
    Query(q): Query<MapArtQuery>,
    body: Bytes,
) -> Response {
    if body.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Empty image payload" })),
        )
            .into_response();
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
                &format!(
                    "立体地图画 {} ({}×{} · {}色)",
                    label, rep.preview.maps_x, rep.preview.maps_z, rep.preview.palette_colors
                ),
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

pub(super) async fn api_voxel_bin(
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
            Json(json!({ "ok": true, "world_id": wf.id, "report": rep, "world": info }))
                .into_response()
        }
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("OVOX task failed: {}", e) })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub(super) struct ImportSchematicQuery {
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

pub(super) async fn api_import_schematic(
    State(st): State<Arc<AppState>>,
    Query(q): Query<ImportSchematicQuery>,
    body: Bytes,
) -> Response {
    if body.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Empty schematic file" })),
        )
            .into_response();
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
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("Schematic import task failed: {}", e) })),
        )
            .into_response(),
    }
}

pub(super) async fn api_inspect_schematic_header(
    State(_st): State<Arc<AppState>>,
    Query(q): Query<ImportSchematicQuery>,
    body: Bytes,
) -> Response {
    if body.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Empty schematic file" })),
        )
            .into_response();
    }
    let fname = q
        .filename
        .unwrap_or_else(|| "schematic.litematic".to_string());
    let res = tokio::task::spawn_blocking(move || inspect_schematic_header(&body, &fname)).await;
    match res {
        Ok(Ok(hdr)) => Json(json!({ "ok": true, "header": hdr })).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("Header inspect task failed: {}", e) })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub(super) struct SurveyQuery {
    world: Option<String>,
    grid: Option<i32>,
}

pub(super) async fn api_survey(
    State(st): State<Arc<AppState>>,
    Query(q): Query<SurveyQuery>,
) -> Response {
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

pub(super) async fn api_tool_direct(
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
pub(super) struct DownloadQuery {
    inline: Option<u8>,
}

pub(super) async fn api_studio_capabilities(State(st): State<Arc<AppState>>) -> Response {
    let caps = crate::studio_render::studio_capabilities();
    let (atlas_mode, atlas_diagnostics) = {
        let m = st.mods.read();
        (m.atlas_mode(), m.atlas_diagnostics())
    };
    Json(json!({
        "ok": true,
        "capabilities": caps,
        "atlas_mode": atlas_mode,
        "atlas_diagnostics": atlas_diagnostics,
    }))
    .into_response()
}

static STUDIO_JOB_SEQ: AtomicU64 = AtomicU64::new(1);

pub(super) async fn api_studio_render(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(body): Json<Value>,
) -> Response {
    let wid = body
        .get("world_id")
        .and_then(|v| v.as_str())
        .or(q.world.as_deref());
    let mut req: crate::studio_render::StudioRenderRequest =
        match serde_json::from_value(body.clone()) {
            Ok(r) => r,
            Err(e) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": format!("渲染参数错误: {}", e) })),
                )
                    .into_response();
            }
        };
    if let Some(raw_bgm) = req
        .bgm_path
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        let bgm_dir = st.exports_dir.join("_bgm");
        match crate::io_guard::resolve_user_path_for_mode(
            st.allow_remote,
            &[&bgm_dir],
            raw_bgm,
            false,
            true,
            "studio bgm_path",
        ) {
            Ok(resolved) => req.bgm_path = Some(resolved.to_string_lossy().to_string()),
            Err(e) => {
                return (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response();
            }
        }
    } else {
        req.bgm_path = None;
    }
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
        if map.len() > 24
            && let Some(oldest) = map.keys().next().cloned()
        {
            map.remove(&oldest);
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

pub(super) async fn api_studio_job(
    State(st): State<Arc<AppState>>,
    AxumPath(job_id): AxumPath<String>,
) -> Response {
    let found = st.studio_jobs.read().get(&job_id).cloned();
    match found {
        Some(job) => Json(json!({ "ok": true, "job": job })).into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Render job not found" })),
        )
            .into_response(),
    }
}

pub(super) async fn api_studio_export_camera_path(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(body): Json<Value>,
) -> Response {
    let wid: Option<String> = body
        .get("world_id")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .or_else(|| q.world.clone());
    let req: crate::studio_render::CameraPathExportRequest = match serde_json::from_value(body) {
        Ok(r) => r,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "ok": false, "error": format!("轨道导出参数错误: {}", e) })),
            )
                .into_response();
        }
    };
    let wf = st.workflows.get_or_create(wid.as_deref(), None);
    let res = {
        let w = wf.world.read();
        crate::studio_render::export_camera_path(&req, Some(&w), &st.exports_dir)
    };
    match res {
        Ok(exp) => Json(json!({ "ok": true, "world_id": wf.id, "export": exp })).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
    }
}

// ============================================================================
// PRO v0.11.0: GLB 3D MESH EXPORT + SURVIVAL BOM + AUTO-BUILD DATAPACK + 3D SCULPT BRUSH
// ============================================================================

pub(super) async fn api_export_glb(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    body: Option<Json<Value>>,
) -> Response {
    let body_v = body.map(|b| b.0).unwrap_or_else(|| json!({}));
    let wid = body_v
        .get("world_id")
        .and_then(|v| v.as_str())
        .or(q.world.as_deref());
    let name_ov = body_v
        .get("name")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let center_origin = body_v
        .get("center_origin")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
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
            if atlas_bytes.is_empty() {
                None
            } else {
                Some(&atlas_bytes)
            },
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
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("导出线程错误: {}", e) })),
        )
            .into_response(),
    }
}

pub(super) async fn api_material_list(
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

pub(super) async fn api_export_bom(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    body: Option<Json<Value>>,
) -> Response {
    let body_v = body.map(|b| b.0).unwrap_or_else(|| json!({}));
    let wid = body_v
        .get("world_id")
        .and_then(|v| v.as_str())
        .or(q.world.as_deref());
    let format = body_v
        .get("format")
        .and_then(|v| v.as_str())
        .unwrap_or("md");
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

pub(super) async fn api_export_datapack(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    body: Option<Json<Value>>,
) -> Response {
    let body_v = body.map(|b| b.0).unwrap_or_else(|| json!({}));
    let wid = body_v
        .get("world_id")
        .and_then(|v| v.as_str())
        .or(q.world.as_deref());
    let name_ov = body_v
        .get("name")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let ver_ov = match body_v.get("mc_version").and_then(|v| v.as_str()) {
        Some(s) if !s.trim().is_empty() => match McVersion::parse(s) {
            Ok(v) => Some(v),
            Err(e) => {
                return (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response();
            }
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
    let sound_fx = body_v
        .get("sound_fx")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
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
            &crate::export_datapack::DatapackExportOpts {
                mc_version: target_ver,
                blocks_per_tick,
                order: &order,
                sound_fx,
                bounds,
            },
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
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("导出数据包线程错误: {}", e) })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub(super) struct BlockAtQuery {
    world: Option<String>,
    x: i32,
    y: i32,
    z: i32,
}

pub(super) async fn api_block_at(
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
pub(super) struct BlockSearchQuery {
    world: Option<String>,
    q: Option<String>,
    limit: Option<usize>,
}

pub(super) async fn api_blocks_search(
    State(st): State<Arc<AppState>>,
    Query(q): Query<BlockSearchQuery>,
) -> Response {
    let wf = st.workflows.get_or_create(q.world.as_deref(), None);
    let w = wf.world.read();
    let rows = w
        .palette
        .search_blocks(q.q.as_deref().unwrap_or(""), q.limit.unwrap_or(48));
    let items: Vec<Value> = rows
        .into_iter()
        .map(|(id, tile, is_modded)| json!({ "id": id, "tile": tile, "is_modded": is_modded }))
        .collect();
    Json(json!({ "ok": true, "items": items })).into_response()
}

pub(super) async fn api_brush_apply(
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

pub(super) async fn api_selection_transform(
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
pub(super) struct PosWorldQuery {
    x: i32,
    y: i32,
    z: i32,
    world: Option<String>,
}

pub(super) async fn api_debug_stick_inspect(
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

pub(super) async fn api_debug_stick_cycle(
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

pub(super) async fn api_sculpt_loft(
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
                broadcast_workflow_dirty(
                    &st,
                    &wf,
                    dirty,
                    &format!("截面沿曲线放样 ({} 块)", info.blocks_placed),
                );
            }
            Json(json!({ "ok": true, "result": info })).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

pub(super) async fn api_arch_build(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(body): Json<Value>,
) -> Response {
    let wid = body
        .get("world_id")
        .and_then(|v| v.as_str())
        .or(q.world.as_deref());
    let wf = st.workflows.get_or_create(wid, None);
    type ArchOpOutcome = (String, HashSet<(i32, i32)>, usize);
    let mode = body
        .get("mode")
        .and_then(|v| v.as_str())
        .unwrap_or("parametric_roof")
        .trim()
        .to_lowercase();
    let res: Result<ArchOpOutcome, String> = {
        let mut w = wf.world.write();
        if mode == "rotated" || mode == "build_rotated" {
            crate::ops_geom::op_build_rotated(&mut w, &body)
                .map(|d| ("斜向无破洞构筑".to_string(), d, w.undo_stack.len()))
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

pub(super) async fn api_export_html(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    body: Option<Json<Value>>,
) -> Response {
    let body_v = body.map(|b| b.0).unwrap_or_else(|| json!({}));
    let wid = body_v
        .get("world_id")
        .and_then(|v| v.as_str())
        .or(q.world.as_deref());
    let name_ov = body_v
        .get("name")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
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
            if atlas_bytes.is_empty() {
                None
            } else {
                Some(&atlas_bytes)
            },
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
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("导出展厅线程错误: {}", e) })),
        )
            .into_response(),
    }
}

pub(super) async fn api_export_blueprint_html(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    body: Option<Json<Value>>,
) -> Response {
    let body_v = body.map(|Json(v)| v).unwrap_or(Value::Null);
    let wid = body_v
        .get("world_id")
        .and_then(|v| v.as_str())
        .or(q.world.as_deref());
    let name_ov = body_v
        .get("name")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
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
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("导出逐层说明书线程错误: {}", e) })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub(super) struct ResourcePackUploadQuery {
    filename: Option<String>,
    local_path: Option<String>,
}

pub(super) async fn api_list_resource_packs(State(st): State<Arc<AppState>>) -> Response {
    let v = st.mods.read().list_resource_packs();
    Json(json!({ "ok": true, "data": v })).into_response()
}

pub(super) async fn api_upload_resource_pack(
    State(st): State<Arc<AppState>>,
    Query(q): Query<ResourcePackUploadQuery>,
    body: Bytes,
) -> Response {
    let mods_arc = st.mods.clone();
    let local_path = q.local_path.clone().filter(|s| !s.trim().is_empty());
    let fname = q
        .filename
        .clone()
        .unwrap_or_else(|| "resourcepack.zip".to_string());
    let res = tokio::task::spawn_blocking(move || {
        let mut reg = mods_arc.write();
        if let Some(lp) = local_path {
            reg.import_resource_pack_from_local_path(&lp)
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
        Ok(Err(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": format!("资源包解析异常: {}", e) })),
        )
            .into_response(),
    }
}

pub(super) async fn api_activate_resource_pack(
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
        Ok(Err(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": format!("切换资源包异常: {}", e) })),
        )
            .into_response(),
    }
}

pub(super) async fn api_delete_resource_pack(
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
        Ok(Err(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": format!("删除资源包异常: {}", e) })),
        )
            .into_response(),
    }
}

pub(super) async fn api_paint_resource_pack(
    State(st): State<Arc<AppState>>,
    Json(body): Json<Value>,
) -> Response {
    let mc_ver = body
        .get("mc_version")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| {
            let wf = st
                .workflows
                .get_or_create(body.get("world_id").and_then(|v| v.as_str()), None);

            wf.world.read().mc_version.as_str().to_string()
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
        Ok(Err(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": format!("自绘材质包异常: {}", e) })),
        )
            .into_response(),
    }
}

pub(super) async fn api_download_resource_pack(
    State(st): State<Arc<AppState>>,
    AxumPath(filename): AxumPath<String>,
) -> Response {
    let safe_fn = crate::resource_pack::sanitize_rp_filename(&filename);
    let rp_dir = st.mods.read().resourcepacks_dir.clone();
    let Ok(path) = crate::io_guard::resolve_confined_existing_file(&rp_dir, &safe_fn) else {
        return (StatusCode::NOT_FOUND, format!("未找到资源包 {}", safe_fn)).into_response();
    };
    match fs::read(&path) {
        Ok(bytes) => {
            let mut h = HeaderMap::new();
            h.insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/zip"),
            );
            h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            let hdr_name = crate::io_guard::sanitize_header_filename(&safe_fn);
            if let Ok(cd) = HeaderValue::from_str(&format!("attachment; filename=\"{}\"", hdr_name))
            {
                h.insert(header::CONTENT_DISPOSITION, cd);
            }
            (StatusCode::OK, h, bytes).into_response()
        }
        Err(_) => (StatusCode::NOT_FOUND, format!("未找到资源包 {}", safe_fn)).into_response(),
    }
}

#[derive(Deserialize, Default)]
pub(super) struct ClientJarUploadQuery {
    name: Option<String>,
}

pub(super) async fn api_upload_client_jar(
    State(st): State<Arc<AppState>>,
    Query(q): Query<ClientJarUploadQuery>,
    body: Bytes,
) -> Response {
    if body.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "请上传 Minecraft 客户端 .jar 文件！" })),
        )
            .into_response();
    }
    let filename = q.name.unwrap_or_else(|| "minecraft-client.jar".to_string());
    let raw = body.to_vec();
    let mods_arc = st.mods.clone();
    let res = tokio::task::spawn_blocking(move || {
        let mut reg = mods_arc.write();
        reg.import_client_jar_bytes(&raw, &filename)
    })
    .await;

    match res {
        Ok(Ok((saved_fn, source, is_fallback, grid_cols, version))) => {
            let _ = st.workflows.sync_all_worlds_with_mods();
            let (cj_dir, atlas_mode, atlas_diagnostics) = {
                let m = st.mods.read();
                (
                    m.client_jars_dir.to_string_lossy().to_string(),
                    m.atlas_mode(),
                    m.atlas_diagnostics(),
                )
            };
            Json(json!({
                "ok": true,
                "filename": saved_fn,
                "source": source,
                "atlas_mode": atlas_mode,
                "is_fallback": is_fallback,
                "atlas_diagnostics": atlas_diagnostics,
                "client_jars_dir": cj_dir,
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
            Json(json!({ "ok": false, "error": format!("客户端 .jar 导入异常: {}", e) })),
        )
            .into_response(),
    }
}

pub(super) async fn api_rescan_client_jar(State(st): State<Arc<AppState>>) -> Response {
    let mods_arc = st.mods.clone();
    let res = tokio::task::spawn_blocking(move || {
        let mut reg = mods_arc.write();
        reg.reload_base_atlas_from_client_jars()
    })
    .await;

    match res {
        Ok(Ok((is_fallback, source, grid_cols, version))) => {
            let _ = st.workflows.sync_all_worlds_with_mods();
            let (cj_dir, atlas_mode, atlas_diagnostics) = {
                let m = st.mods.read();
                (
                    m.client_jars_dir.to_string_lossy().to_string(),
                    m.atlas_mode(),
                    m.atlas_diagnostics(),
                )
            };
            Json(json!({
                "ok": true,
                "atlas_mode": atlas_mode,
                "is_fallback": is_fallback,
                "atlas_diagnostics": atlas_diagnostics,
                "source": source,
                "client_jars_dir": cj_dir,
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
            Json(json!({ "ok": false, "error": format!("重新扫描客户端目录异常: {}", e) })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub(super) struct ClientJarAutoDownloadRequest {
    #[serde(default)]
    eula_accepted: bool,
    mc_version: Option<String>,
}

pub(super) async fn api_auto_download_client_jar(
    State(st): State<Arc<AppState>>,
    Json(req): Json<ClientJarAutoDownloadRequest>,
) -> Response {
    if !req.eula_accepted {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "ok": false,
                "error": format!(
                    "必须先查看并同意 Minecraft EULA ({}) 才能开始自动下载官方客户端 .jar。",
                    crate::client_jar_download::MINECRAFT_EULA_URL
                ),
                "eula_url": crate::client_jar_download::MINECRAFT_EULA_URL,
            })),
        )
            .into_response();
    }

    let requested_ver = req.mc_version.clone();
    let mods_arc = st.mods.clone();
    let res = tokio::task::spawn_blocking(move || {
        let dl = crate::client_jar_download::download_official_client_jar(
            true,
            requested_ver.as_deref(),
        )?;
        let mut reg = mods_arc.write();
        let imported = reg.import_client_jar_bytes(&dl.bytes, &dl.filename)?;
        Ok::<_, String>((dl.version_id, dl.sha1, imported))
    })
    .await;

    match res {
        Ok(Ok((ver_id, sha1, (saved_fn, source, is_fallback, grid_cols, version)))) => {
            let _ = st.workflows.sync_all_worlds_with_mods();
            let (cj_dir, atlas_mode, atlas_diagnostics) = {
                let m = st.mods.read();
                (
                    m.client_jars_dir.to_string_lossy().to_string(),
                    m.atlas_mode(),
                    m.atlas_diagnostics(),
                )
            };
            Json(json!({
                "ok": true,
                "mc_version": ver_id,
                "sha1": sha1,
                "filename": saved_fn,
                "source": source,
                "atlas_mode": atlas_mode,
                "is_fallback": is_fallback,
                "atlas_diagnostics": atlas_diagnostics,
                "client_jars_dir": cj_dir,
                "atlas_grid_cols": grid_cols,
                "atlas_version": version,
            }))
            .into_response()
        }
        Ok(Err(e)) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": format!("自动下载客户端 .jar 异常: {}", e) })),
        )
            .into_response(),
    }
}

pub(super) async fn api_list_parts_and_history(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
) -> Response {
    let wf = st.workflows.get_or_create(q.world.as_deref(), None);
    let w = wf.world.read();
    let parts: Vec<Value> = w
        .parts
        .values()
        .map(|p| {
            json!({
                "part_id": p.part_id,
                "op": p.op,
                "kind": p.kind,
                "bounds": p.bounds,
                "voxel_count": p.voxel_count,
                "revision": p.revision,
                "updated_at": p.updated_at,
                "has_exact_deltas": !p.restore_deltas.is_empty(),
            })
        })
        .collect();
    let history = w.history_timeline();
    Json(json!({
        "ok": true,
        "world_id": wf.id,
        "parts": parts,
        "history": history,
        "undo_depth": w.undo_stack.len(),
        "redo_depth": w.redo_stack.len(),
    }))
    .into_response()
}

#[derive(Deserialize)]
pub(super) struct ResetPartReq {
    part_id: String,
    world_id: Option<String>,
}

pub(super) async fn api_reset_named_part(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(req): Json<ResetPartReq>,
) -> Response {
    let wid = req.world_id.as_deref().or(q.world.as_deref());
    let wf = st.workflows.get_or_create(wid, None);
    let pid = req.part_id.trim().to_string();
    if pid.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "Missing part_id" })),
        )
            .into_response();
    }
    let res = {
        let mut w = wf.world.write();
        w.reset_named_part(&pid)
    };
    match res {
        Ok((rec, reverted, dirty)) => {
            if !dirty.is_empty() {
                let info_json = serde_json::to_string(&wf.world.read().info()).unwrap_or_default();
                let _ = wf.tx_ws.send(WsEvent::DirtyChunks {
                    chunks: dirty.into_iter().collect(),
                    info_json,
                });
            }
            let w = wf.world.read();
            Json(json!({
                "ok": true,
                "world_id": wf.id,
                "part_id": rec.part_id,
                "bounds": rec.bounds,
                "reverted_voxels": reverted,
                "undo_depth": w.undo_stack.len(),
                "redo_depth": w.redo_stack.len(),
            }))
            .into_response()
        }
        Err(e) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub(super) struct RollbackHistoryReq {
    target_depth: usize,
    world_id: Option<String>,
}

pub(super) async fn api_rollback_history(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(req): Json<RollbackHistoryReq>,
) -> Response {
    let wid = req.world_id.as_deref().or(q.world.as_deref());
    let wf = st.workflows.get_or_create(wid, None);
    let res = {
        let mut w = wf.world.write();
        w.rollback_to_undo_depth(req.target_depth)
    };
    match res {
        Ok((steps_applied, dirty)) => {
            if !dirty.is_empty() {
                let info_json = serde_json::to_string(&wf.world.read().info()).unwrap_or_default();
                let _ = wf.tx_ws.send(WsEvent::DirtyChunks {
                    chunks: dirty.into_iter().collect(),
                    info_json,
                });
            }
            let w = wf.world.read();
            Json(json!({
                "ok": true,
                "world_id": wf.id,
                "target_depth": req.target_depth,
                "steps_applied": steps_applied,
                "undo_depth": w.undo_stack.len(),
                "redo_depth": w.redo_stack.len(),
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

#[derive(Deserialize)]
pub(super) struct CreateSnapshotReq {
    pub world_id: Option<String>,
    pub label: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct RestoreSnapshotReq {
    pub world_id: Option<String>,
    pub snapshot_id: String,
}

pub(super) async fn api_list_snapshots(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
) -> Response {
    let wf = st.workflows.get_or_create(q.world.as_deref(), None);
    let snaps = st.workflows.list_snapshots(Some(&wf.id));
    Json(json!({
        "ok": true,
        "world_id": wf.id,
        "snapshots": snaps,
    }))
    .into_response()
}

pub(super) async fn api_create_snapshot(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(req): Json<CreateSnapshotReq>,
) -> Response {
    let wid = req
        .world_id
        .as_deref()
        .or(q.world.as_deref())
        .map(String::from);
    let label = req.label.unwrap_or_else(|| "手动里程碑快照".to_string());
    let st_bg = st.clone();
    match tokio::task::spawn_blocking(move || {
        st_bg
            .workflows
            .create_snapshot(wid.as_deref(), &label, "manual")
    })
    .await
    {
        Ok(Ok(meta)) => Json(json!({ "ok": true, "snapshot": meta })).into_response(),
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

pub(super) async fn api_restore_snapshot(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(req): Json<RestoreSnapshotReq>,
) -> Response {
    let wid = req
        .world_id
        .as_deref()
        .or(q.world.as_deref())
        .map(String::from);
    let snap_id = req.snapshot_id.clone();
    let st_bg = st.clone();
    match tokio::task::spawn_blocking(move || {
        st_bg.workflows.restore_snapshot(wid.as_deref(), &snap_id)
    })
    .await
    {
        Ok(Ok((wf, meta, dirty))) => {
            let info = wf.world.read().info();
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({
                    "type": "world_reset",
                    "world_id": wf.id,
                    "info": info,
                    "activity": format!("已恢复版本快照：{}", meta.label),
                })
                .to_string(),
            ));
            broadcast_workflow_dirty(&st, &wf, dirty, &format!("恢复版本快照: {}", meta.label));
            Json(json!({ "ok": true, "world_id": wf.id, "snapshot": meta })).into_response()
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

pub(super) async fn api_get_crash_recovery(State(st): State<Arc<AppState>>) -> Response {
    Json(json!({
        "ok": true,
        "pending": st.workflows.get_crash_recovery(),
    }))
    .into_response()
}

pub(super) async fn api_apply_crash_recovery(State(st): State<Arc<AppState>>) -> Response {
    let st_bg = st.clone();
    match tokio::task::spawn_blocking(move || st_bg.workflows.apply_crash_recovery()).await {
        Ok(Ok((wf, dirty))) => {
            let info = wf.world.read().info();
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({
                    "type": "world_reset",
                    "world_id": wf.id,
                    "info": info,
                    "activity": "已从崩溃恢复点还原上次会话",
                })
                .to_string(),
            ));
            broadcast_workflow_dirty(&st, &wf, dirty, "崩溃恢复还原会话");
            Json(json!({ "ok": true, "world_id": wf.id, "title": wf.title.read().clone() }))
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

pub(super) async fn api_dismiss_crash_recovery(State(st): State<Arc<AppState>>) -> Response {
    st.workflows.dismiss_crash_recovery();
    Json(json!({ "ok": true })).into_response()
}

pub(super) async fn api_wizard_generate(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(req): Json<crate::wizard_gen::WizardGenerateReq>,
) -> Response {
    let style_label = match req.style.trim().to_ascii_lowercase().as_str() {
        "chinese_pavilion" | "chinese" => "东方园林雅阁",
        "gothic_tower" | "gothic" => "哥特尖顶塔楼",
        "timber_manor" | "manor" | "medieval" => "欧式半木庄园",
        _ => "临水钟楼驿站",
    };
    let wf = if req.create_new_world {
        let wid = format!(
            "wizard_{}_{}",
            req.style.trim().to_ascii_lowercase().replace(' ', "_"),
            now_unix() % 100_000
        );
        let title = format!("{}（本地生成）", style_label);
        let entry = st.workflows.get_or_create(Some(&wid), Some(&title));
        *entry.title.write() = title;
        let _ = st.workflows.set_active(&entry.id);
        entry
    } else {
        let wid = req.world_id.as_deref().or(q.world.as_deref());
        st.workflows.get_or_create(wid, None)
    };

    let wf_bg = wf.clone();
    let req_bg = req.clone();
    let gen_res = tokio::task::spawn_blocking(move || {
        let mut w = wf_bg.world.write();
        crate::wizard_gen::generate_wizard_building(&mut w, &req_bg)
    })
    .await;

    match gen_res {
        Ok(Ok((dirty, report))) => {
            broadcast_workflow_dirty(&st, &wf, dirty, &format!("本地向导生成: {}", style_label));
            let _ = st.workflows.save_workflow(Some(&wf.id));
            Json(json!({
                "ok": true,
                "world_id": wf.id,
                "title": wf.title.read().clone(),
                "report": report,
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
            Json(json!({ "ok": false, "error": format!("Generator worker failed: {}", e) })),
        )
            .into_response(),
    }
}

pub(super) async fn api_wizard_tutorial(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    body: Option<Json<crate::wizard_gen::TutorialInitReq>>,
) -> Response {
    let req = body
        .map(|b| b.0)
        .unwrap_or(crate::wizard_gen::TutorialInitReq {
            world_id: None,
            create_new_world: true,
        });
    let wf = if req.create_new_world {
        let wid = format!("tutorial_teahouse_{}", now_unix() % 100_000);
        let title = "5 分钟茶坊教程工程".to_string();
        let entry = st.workflows.get_or_create(Some(&wid), Some(&title));
        *entry.title.write() = title;
        let _ = st.workflows.set_active(&entry.id);
        entry
    } else {
        let wid = req.world_id.as_deref().or(q.world.as_deref());
        st.workflows.get_or_create(wid, None)
    };

    let wf_bg = wf.clone();
    let gen_res = tokio::task::spawn_blocking(move || {
        let mut w = wf_bg.world.write();
        crate::wizard_gen::generate_tutorial_teahouse(&mut w)
    })
    .await;

    match gen_res {
        Ok(Ok((dirty, report))) => {
            broadcast_workflow_dirty(&st, &wf, dirty, "载入 5 分钟茶坊教程工程");
            let _ = st.workflows.save_workflow(Some(&wf.id));
            Json(json!({
                "ok": true,
                "world_id": wf.id,
                "title": wf.title.read().clone(),
                "report": report,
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
            Json(json!({ "ok": false, "error": format!("Tutorial worker failed: {}", e) })),
        )
            .into_response(),
    }
}

pub(super) async fn api_wizard_tutorial_step(
    State(st): State<Arc<AppState>>,
    Query(q): Query<WorldQuery>,
    Json(req): Json<crate::wizard_gen::TutorialStepReq>,
) -> Response {
    let wid = req.world_id.as_deref().or(q.world.as_deref());
    let wf = st.workflows.get_or_create(wid, None);
    let wf_bg = wf.clone();
    let step_name = req.step.clone();
    let res = tokio::task::spawn_blocking(move || {
        let mut w = wf_bg.world.write();
        crate::wizard_gen::apply_tutorial_step(&mut w, &step_name)
    })
    .await;

    match res {
        Ok(Ok((dirty, report))) => {
            broadcast_workflow_dirty(&st, &wf, dirty, &format!("教程任务: {}", report.step));
            let _ = st.workflows.save_workflow(Some(&wf.id));
            Json(json!({
                "ok": true,
                "world_id": wf.id,
                "title": wf.title.read().clone(),
                "report": report,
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
            Json(json!({ "ok": false, "error": format!("Tutorial step worker failed: {}", e) })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub(super) struct ExportPreviewReq {
    world_id: Option<String>,
    format: Option<String>,
    bounds: Option<[i32; 6]>,
    patch_world_dir: Option<String>,
}

pub(super) async fn api_export_preview(
    State(st): State<Arc<AppState>>,
    Json(req): Json<ExportPreviewReq>,
) -> Response {
    let wf = st.workflows.get_or_create(req.world_id.as_deref(), None);
    let fmt = req
        .format
        .as_deref()
        .unwrap_or("zip")
        .trim()
        .to_ascii_lowercase();
    let (info, bounds_opt, parts_names, mc_ver, undo_depth, chunks_count) = {
        let w = wf.world.read();
        let mut pnames: Vec<String> = w.parts.keys().cloned().collect();
        pnames.sort();
        (
            w.info(),
            req.bounds.or_else(|| w.occupied_bounds()),
            pnames,
            w.mc_version.as_str().to_string(),
            w.undo_stack.len(),
            w.chunks.len(),
        )
    };
    let dims = bounds_opt
        .map(|b| {
            [
                (b[3] - b[0] + 1).max(1),
                (b[4] - b[1] + 1).max(1),
                (b[5] - b[2] + 1).max(1),
            ]
        })
        .unwrap_or([0, 0, 0]);
    let ext = match fmt.as_str() {
        "litematic" => "litematic",
        "schem" => "schem",
        "schematic" => "schematic",
        "glb" => "glb",
        "html" | "showcase_html" => "html",
        "blueprint_html" => "blueprint.html",
        "card" | "png" => "card.png",
        "cutaway" => "cutaway.png",
        _ => "zip",
    };
    let safe_base = crate::projects::sanitize_world_id(&info.name);
    let target_filename = format!("{}.{}", safe_base, ext);
    let target_exists = st.exports_dir.join(&target_filename).is_file();

    let (is_inplace_patch, session_lock_detected, backup_note) = if let Some(ref pdir) =
        req.patch_world_dir
        && !pdir.trim().is_empty()
    {
        let p = PathBuf::from(pdir);
        let has_lock = p.join("session.lock").is_file();
        (
            true,
            has_lock,
            format!(
                "原地写回模式：所有受影响的 .mca 区块文件将先原子备份至 {}/ouranix_backups/ 再校验写回",
                pdir
            ),
        )
    } else {
        (
            false,
            false,
            "独立原子导出：先写入临时文件校验完整性再替换目标，绝不破坏你的原游戏存档".to_string(),
        )
    };

    let snaps = st.workflows.list_snapshots(Some(&wf.id));
    Json(json!({
        "ok": true,
        "world_id": wf.id,
        "world_name": info.name,
        "format": fmt,
        "mc_version": mc_ver,
        "non_air_blocks": info.non_air_blocks,
        "unique_states": info.unique_states,
        "chunks_count": chunks_count,
        "bounds": bounds_opt,
        "dimensions_whd": dims,
        "parts_count": parts_names.len(),
        "parts_sample": parts_names.into_iter().take(8).collect::<Vec<_>>(),
        "undo_depth": undo_depth,
        "snapshot_count": snaps.len(),
        "target_filename": target_filename,
        "target_exists": target_exists,
        "is_inplace_patch": is_inplace_patch,
        "session_lock_detected": session_lock_detected,
        "backup_note": backup_note
    }))
    .into_response()
}

#[derive(Deserialize, Default)]
pub(super) struct RenderCardHttpReq {
    world_id: Option<String>,
    title: Option<String>,
    author: Option<String>,
    time_of_day: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    quality: Option<String>,
}

pub(super) async fn api_render_showcase_card(
    State(st): State<Arc<AppState>>,
    Json(req): Json<RenderCardHttpReq>,
) -> Response {
    let wf = st.workflows.get_or_create(req.world_id.as_deref(), None);
    let opts = crate::showcase_card::ShowcaseCardOpts {
        title: req.title,
        author: req.author,
        time_of_day: req.time_of_day,
        width: req.width,
        height: req.height,
        quality: req.quality,
    };
    let wf_bg = wf.clone();
    let exports_dir = st.exports_dir.clone();
    let wid = wf.id.clone();
    let res = tokio::task::spawn_blocking(move || -> Result<_, String> {
        let mut w = wf_bg.world.write();
        let card = crate::showcase_card::render_showcase_card_png(&mut w, &opts)?;
        let _ = fs::create_dir_all(&exports_dir);
        let fname = format!("{}_card.png", crate::projects::sanitize_world_id(&wid));
        let out_path = exports_dir.join(&fname);
        let tmp_path = out_path.with_extension("png.tmp");
        fs::write(&tmp_path, &card.png_bytes).map_err(|e| e.to_string())?;
        if fs::rename(&tmp_path, &out_path).is_err() {
            fs::copy(&tmp_path, &out_path).map_err(|e| e.to_string())?;
            let _ = fs::remove_file(&tmp_path);
        }
        Ok((fname, card))
    })
    .await;

    match res {
        Ok(Ok((fname, card))) => Json(json!({
            "ok": true,
            "world_id": wf.id,
            "filename": fname,
            "download_url": format!("/api/download/{}", fname),
            "preview_url": format!("/api/download/{}?inline=1&t={}", fname, now_unix()),
            "card": card
        }))
        .into_response(),
        Ok(Err(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": format!("Render card worker failed: {}", e) })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub(super) struct RenderCutawayHttpReq {
    world_id: Option<String>,
    title: Option<String>,
    clip_y: Option<i32>,
    view: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
}

pub(super) async fn api_render_cutaway_plan(
    State(st): State<Arc<AppState>>,
    Json(req): Json<RenderCutawayHttpReq>,
) -> Response {
    let wf = st.workflows.get_or_create(req.world_id.as_deref(), None);
    let opts = crate::showcase_card::CutawayPlanOpts {
        title: req.title,
        clip_y: req.clip_y,
        view: req.view,
        width: req.width,
        height: req.height,
    };
    let wf_bg = wf.clone();
    let exports_dir = st.exports_dir.clone();
    let wid = wf.id.clone();
    let res = tokio::task::spawn_blocking(move || -> Result<_, String> {
        let w = wf_bg.world.read();
        let cut = crate::showcase_card::render_dimensioned_cutaway_png(&w, &opts)?;
        let _ = fs::create_dir_all(&exports_dir);
        let fname = format!(
            "{}_cutaway_y{}.png",
            crate::projects::sanitize_world_id(&wid),
            cut.clip_y
        );
        let out_path = exports_dir.join(&fname);
        let tmp_path = out_path.with_extension("png.tmp");
        fs::write(&tmp_path, &cut.png_bytes).map_err(|e| e.to_string())?;
        if fs::rename(&tmp_path, &out_path).is_err() {
            fs::copy(&tmp_path, &out_path).map_err(|e| e.to_string())?;
            let _ = fs::remove_file(&tmp_path);
        }
        Ok((fname, cut))
    })
    .await;

    match res {
        Ok(Ok((fname, cut))) => Json(json!({
            "ok": true,
            "world_id": wf.id,
            "filename": fname,
            "download_url": format!("/api/download/{}", fname),
            "preview_url": format!("/api/download/{}?inline=1&t={}", fname, now_unix()),
            "cutaway": cut
        }))
        .into_response(),
        Ok(Err(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": format!("Cutaway render worker failed: {}", e) })),
        )
            .into_response(),
    }
}

pub(super) async fn api_plan_apply(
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
pub(super) struct HeightmapQuery {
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

pub(super) async fn api_terrain_heightmap(
    State(st): State<Arc<AppState>>,
    Query(q): Query<HeightmapQuery>,
    body: Bytes,
) -> Response {
    if body.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "请上传 PNG/JPG 灰度高度图文件！" })),
        )
            .into_response();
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
pub(super) struct BgmUploadQuery {
    name: Option<String>,
}

pub(super) async fn api_studio_upload_bgm(
    State(st): State<Arc<AppState>>,
    Query(q): Query<BgmUploadQuery>,
    body: Bytes,
) -> Response {
    if body.len() < 128 {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "音频文件为空或损坏" })),
        )
            .into_response();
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
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("保存 BGM 失败: {}", e) })),
        )
            .into_response();
    }
    Json(json!({
        "ok": true,
        "filename": fname,
        "bgm_path": full.to_string_lossy().to_string(),
        "size_kb": (body.len() as f64 / 1024.0).round()
    }))
    .into_response()
}

pub(super) async fn api_download(
    State(st): State<Arc<AppState>>,
    AxumPath(filename): AxumPath<String>,
    Query(dq): Query<DownloadQuery>,
) -> Response {
    if crate::io_guard::validate_single_filename(&filename).is_err() {
        return (StatusCode::BAD_REQUEST, "Invalid download filename").into_response();
    }
    let Ok(p) = crate::io_guard::resolve_confined_existing_file(&st.exports_dir, &filename) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let clean = crate::io_guard::sanitize_header_filename(&filename);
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
            } else if low.ends_with(".json") {
                "application/json; charset=utf-8"
            } else if low.ends_with(".mcfunction") {
                "text/plain; charset=utf-8"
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

#[cfg(test)]
mod tests {
    use crate::server::{
        build_router, make_test_app_state, make_test_app_state_with_remote, send_test_http,
    };

    #[tokio::test]
    async fn test_api_world_download_and_resource_pack_boundary_guards() {
        let (st, tmp) = make_test_app_state("api_world");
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

        let wfs = send_test_http(
            addr,
            &format!(
                "GET /api/workflows HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
                addr
            ),
        )
        .await;
        assert!(
            wfs.starts_with("HTTP/1.1 200"),
            "GET /api/workflows failed: {}",
            wfs
        );

        for bad in [
            "/api/download/..%2FCargo.toml",
            "/api/download/CON",
            "/api/download/a:b.txt",
        ] {
            let resp = send_test_http(
                addr,
                &format!(
                    "GET {} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
                    bad, addr
                ),
            )
            .await;
            assert!(
                resp.starts_with("HTTP/1.1 400") || resp.starts_with("HTTP/1.1 404"),
                "Adversarial download path {} must be rejected: {}",
                bad,
                resp
            );
        }

        let bad_rp_body = r#"{"local_path":"../../../etc/passwd"}"#;
        let bad_rp = send_test_http(
            addr,
            &format!(
                "POST /api/resource_pack/upload HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                addr,
                bad_rp_body.len(),
                bad_rp_body
            ),
        )
        .await;
        assert!(
            bad_rp.starts_with("HTTP/1.1 400"),
            "Out-of-sandbox resource pack local_path must be 400: {}",
            bad_rp
        );

        srv.abort();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn test_api_world_remote_mode_confines_inplace_patch_and_bgm_path() {
        let (st, tmp) = make_test_app_state_with_remote("api_world_rem", true);
        let outside_dir =
            std::env::temp_dir().join(format!("ouranix_http_out_{}", super::now_unix()));
        let _ = std::fs::create_dir_all(&outside_dir);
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

        let patch_body = serde_json::json!({
            "patch_world_dir": outside_dir.to_string_lossy().to_string()
        })
        .to_string();
        let patch_resp = send_test_http(
            addr,
            &format!(
                "POST /api/export HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                addr,
                patch_body.len(),
                patch_body
            ),
        )
        .await;
        assert!(
            patch_resp.starts_with("HTTP/1.1 400") && patch_resp.contains("Remote mode"),
            "Remote mode must reject outside patch_world_dir: {}",
            patch_resp
        );

        let bgm_body = r#"{"bgm_path":"-f lavfi"}"#;
        let bgm_resp = send_test_http(
            addr,
            &format!(
                "POST /api/studio/render HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                addr,
                bgm_body.len(),
                bgm_body
            ),
        )
        .await;
        assert!(
            bgm_resp.starts_with("HTTP/1.1 400") && bgm_resp.contains("Leading '-'"),
            "Studio render must reject leading '-' bgm_path: {}",
            bgm_resp
        );

        srv.abort();
        let _ = std::fs::remove_dir_all(&outside_dir);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
