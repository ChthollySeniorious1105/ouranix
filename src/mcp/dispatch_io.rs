use crate::export_mca::{
    export_legacy_schematic, export_litematic_with_version, export_schem_v3, export_world_mc12111,
    patch_world_mc_inplace,
};
use crate::import_world::{apply_ovox_bytes, import_world_or_schem, ImportOptions};
use crate::mapart::{build_mapart_in_world, MapArtConfig};
use crate::mc_version::{normalize_mod_loader, McVersion};
use crate::ops_geom;
use crate::projects::now_unix;
use crate::resolve::resolve_world;
use crate::server::{broadcast_workflow_dirty, AppState, WsEvent};
use base64::Engine;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use super::text_ok;

pub(super) fn handles(tool: &str) -> bool {
    matches!(
        tool,
        "ouranix_apply_voxel_bin"
            | "ouranix_import_world"
            | "ouranix_focus_viewport"
            | "ouranix_survey_map"
            | "ouranix_set_mc_version"
            | "ouranix_build_mapart"
            | "ouranix_export_schem"
            | "ouranix_export_litematic"
            | "ouranix_export_schematic"
            | "ouranix_export_world"
            | "ouranix_import_mod"
            | "ouranix_list_mods"
            | "ouranix_list_mod_blocks"
            | "ouranix_spawn_display_entities"
            | "ouranix_list_display_entities"
            | "ouranix_clear_display_entities"
    )
}

pub(super) async fn dispatch(
    state: Arc<AppState>,
    tool: &str,
    args: &Value,
    arg_world: Option<&str>,
    agent_id: Option<&str>,
) -> Result<Value, String> {
    let _ = agent_id;
    match tool {
        "ouranix_apply_voxel_bin" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let path_s = args.get("path").and_then(|v| v.as_str()).ok_or("Missing required 'path'")?;
            let label = args.get("label").and_then(|v| v.as_str()).unwrap_or("高精程序化雕刻");
            let bytes = fs::read(path_s).map_err(|e| format!("Failed to read {}: {}", path_s, e))?;
            let (rep, dirty) = {
                let mut w = wf.world.write();
                apply_ovox_bytes(&mut w, &bytes, label)?
            };
            broadcast_workflow_dirty(&state, &wf, dirty, label);
            let info = wf.world.read().info();
            Ok(text_ok(json!({ "ok": true, "world_id": wf.id, "report": rep, "world": info })))
        }
        "ouranix_import_world" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let path_s = args.get("path").and_then(|v| v.as_str()).ok_or("Missing required 'path'")?;
            let clear_first = args.get("clear_first").and_then(|v| v.as_bool()).unwrap_or(true);
            let offset = if let Some(arr) = args.get("offset").and_then(|v| v.as_array()) {
                if arr.len() == 3 {
                    [
                        arr[0].as_i64().unwrap_or(0) as i32,
                        arr[1].as_i64().unwrap_or(0) as i32,
                        arr[2].as_i64().unwrap_or(0) as i32,
                    ]
                } else {
                    [0, 0, 0]
                }
            } else {
                [0, 0, 0]
            };
            let crop = args.get("crop").and_then(|v| v.as_array()).and_then(|arr| {
                if arr.len() == 4 {
                    Some([
                        arr[0].as_i64().unwrap_or(0) as i32,
                        arr[1].as_i64().unwrap_or(0) as i32,
                        arr[2].as_i64().unwrap_or(0) as i32,
                        arr[3].as_i64().unwrap_or(0) as i32,
                    ])
                } else {
                    None
                }
            });
            let opts = ImportOptions {
                offset,
                crop,
                clear_first,
                rotate_y: args.get("rotate_y").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                mirror_x: args.get("mirror_x").and_then(|v| v.as_bool()).unwrap_or(false),
                mirror_z: args.get("mirror_z").and_then(|v| v.as_bool()).unwrap_or(false),
                skip_air: args.get("skip_air").and_then(|v| v.as_bool()).unwrap_or(true),
                region: args.get("region").and_then(|v| v.as_str()).map(|s| s.to_string()).filter(|s| !s.trim().is_empty()),
            };
            let (rep, dirty, removed, info, displays) = {
                let mut w = wf.world.write();
                let (r, d, rem) = import_world_or_schem(&mut w, Path::new(path_s), &opts)?;
                (r, d, rem, w.info(), w.display_entities.clone())
            };
            if clear_first {
                *wf.title.write() = info.name.clone();
                let _ = wf.tx_ws.send(WsEvent::Text(
                    json!({ "type": "world_reset", "world_id": wf.id, "removed": removed, "info": info, "activity": format!("已导入 {}", rep.format) }).to_string(),
                ));
            }
            if !displays.is_empty() || clear_first {
                let _ = wf.tx_ws.send(WsEvent::Text(
                    json!({ "type": "display_entities_updated", "world_id": wf.id, "display_entities": displays, "info": info }).to_string(),
                ));
            }
            broadcast_workflow_dirty(&state, &wf, dirty, &format!("导入 {}", rep.format));
            Ok(text_ok(json!({ "ok": true, "world_id": wf.id, "report": rep, "world": info })))
        }
        "ouranix_focus_viewport" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let cam = args.get("cam").cloned().unwrap_or(json!([80, 110, 80]));
            let look_at = args.get("look_at").cloned().unwrap_or(json!([0, 72, 0]));
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({ "type": "focus_camera", "world_id": wf.id, "cam": cam, "look_at": look_at }).to_string(),
            ));
            Ok(text_ok(json!({ "ok": true, "world_id": wf.id, "cam": cam, "look_at": look_at })))
        }
        "ouranix_survey_map" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let rep = {
                let w = wf.world.read();
                ops_geom::op_survey_map(&w, args)?
            };
            Ok(text_ok(rep))
        }
        "ouranix_set_mc_version" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let ver_s = args
                .get("mc_version")
                .and_then(|v| v.as_str())
                .ok_or("Missing required 'mc_version' (1.20.1 | 1.21.1 | 1.21.11)")?;
            let ver = McVersion::parse(ver_s)?;
            let convert_existing = args.get("convert_existing").and_then(|v| v.as_bool()).unwrap_or(true);
            let loader_opt = args.get("mod_loader").and_then(|v| v.as_str()).map(normalize_mod_loader);
            let (converted, subs, dirty, info, displays) = {
                let mut w = wf.world.write();
                if let Some(ref ld) = loader_opt {
                    w.mod_loader = ld.clone();
                }
                let (c, s, d) = w.set_mc_version(ver, convert_existing);
                (c, s, d, w.info(), w.display_entities.clone())
            };
            let act = if converted > 0 {
                format!("已切换至 MC {}（自动替换 {} 个不兼容原版方块）", ver.as_str(), converted)
            } else {
                format!("已切换目标版本为 MC {}", ver.as_str())
            };
            broadcast_workflow_dirty(&state, &wf, dirty, &act);
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({
                    "type": "display_entities_updated",
                    "world_id": wf.id,
                    "display_entities": displays,
                    "info": info,
                })
                .to_string(),
            ));
            Ok(text_ok(json!({
                "ok": true,
                "world_id": wf.id,
                "mc_version": ver.as_str(),
                "data_version": ver.data_version(),
                "mod_loader": info.mod_loader,
                "converted_blocks": converted,
                "substitutions": subs,
                "world": info
            })))
        }
        "ouranix_build_mapart" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let path_s = args.get("path").and_then(|v| v.as_str()).ok_or("Missing required 'path'")?;
            let img_bytes = fs::read(path_s).map_err(|e| format!("Failed to read image {}: {}", path_s, e))?;
            let def = MapArtConfig::default();
            let origin = if let Some(arr) = args.get("origin").and_then(|v| v.as_array()) {
                if arr.len() == 3 {
                    [
                        arr[0].as_i64().unwrap_or(-64) as i32,
                        arr[1].as_i64().unwrap_or(64) as i32,
                        arr[2].as_i64().unwrap_or(-64) as i32,
                    ]
                } else {
                    def.origin
                }
            } else {
                def.origin
            };
            let cfg = MapArtConfig {
                maps_x: args.get("maps_x").and_then(|v| v.as_u64()).unwrap_or(def.maps_x as u64) as u32,
                maps_z: args.get("maps_z").and_then(|v| v.as_u64()).unwrap_or(def.maps_z as u64) as u32,
                mode: args.get("mode").and_then(|v| v.as_str()).unwrap_or(&def.mode).to_string(),
                dither: args.get("dither").and_then(|v| v.as_str()).unwrap_or(&def.dither).to_string(),
                preset: args.get("preset").and_then(|v| v.as_str()).unwrap_or(&def.preset).to_string(),
                fit: args.get("fit").and_then(|v| v.as_str()).unwrap_or(&def.fit).to_string(),
                brightness: args.get("brightness").and_then(|v| v.as_f64()).unwrap_or(def.brightness as f64) as f32,
                contrast: args.get("contrast").and_then(|v| v.as_f64()).unwrap_or(def.contrast as f64) as f32,
                saturation: args.get("saturation").and_then(|v| v.as_f64()).unwrap_or(def.saturation as f64) as f32,
                max_height: args.get("max_height").and_then(|v| v.as_i64()).unwrap_or(def.max_height as i64) as i32,
                origin,
                align_grid: args.get("align_grid").and_then(|v| v.as_bool()).unwrap_or(def.align_grid),
                support_block: args.get("support_block").and_then(|v| v.as_str()).unwrap_or(&def.support_block).to_string(),
                noobline_block: args.get("noobline_block").and_then(|v| v.as_str()).unwrap_or(&def.noobline_block).to_string(),
                clear_first: args.get("clear_first").and_then(|v| v.as_bool()).unwrap_or(def.clear_first),
            };
            let stem = Path::new(path_s).file_stem().and_then(|s| s.to_str()).unwrap_or("MapArt");
            let (rep, dirty, removed, info) = {
                let mut w = wf.world.write();
                let (r, d, rem) = build_mapart_in_world(&mut w, &img_bytes, &cfg, stem)?;
                (r, d, rem, w.info())
            };
            if cfg.clear_first {
                *wf.title.write() = info.name.clone();
                let _ = wf.tx_ws.send(WsEvent::Text(
                    json!({ "type": "world_reset", "world_id": wf.id, "removed": removed, "info": info, "activity": format!("已生成立体地图画 {}", stem) }).to_string(),
                ));
            }
            broadcast_workflow_dirty(
                &state,
                &wf,
                dirty,
                &format!("立体地图画 {} ({}×{})", stem, rep.preview.maps_x, rep.preview.maps_z),
            );
            let b64 = rep.preview.preview_png_b64.clone();
            let summary = json!({
                "ok": true,
                "world_id": wf.id,
                "maps": [rep.preview.maps_x, rep.preview.maps_z],
                "size_blocks": [rep.preview.width_blocks, rep.preview.height_span, rep.preview.depth_blocks],
                "bounds": rep.bounds,
                "mode": rep.preview.mode,
                "dither": rep.preview.dither,
                "preset": rep.preview.preset,
                "palette_colors": rep.preview.palette_colors,
                "total_blocks": rep.preview.total_blocks,
                "support_blocks": rep.preview.support_blocks,
                "noobline_blocks": rep.preview.noobline_blocks,
                "dirty_chunks": rep.dirty_chunks,
                "top_materials": rep.preview.materials.iter().take(16).collect::<Vec<_>>(),
                "elapsed_ms": rep.elapsed_ms
            });
            Ok(json!({
                "content": [
                    { "type": "image", "data": b64, "mimeType": "image/png" },
                    { "type": "text", "text": serde_json::to_string_pretty(&summary).unwrap_or_default() }
                ]
            }))
        }
        "ouranix_export_schem" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let name_ov = args.get("name").and_then(|v| v.as_str()).map(|s| s.to_string());
            let ver_ov = match args.get("mc_version").and_then(|v| v.as_str()) {
                Some(s) if !s.trim().is_empty() => Some(McVersion::parse(s)?),
                _ => None,
            };
            let bounds = args.get("bounds").and_then(|v| v.as_array()).and_then(|a| {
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
            });
            let auto_resolve = args.get("auto_resolve").and_then(|v| v.as_bool()).unwrap_or(true);
            if auto_resolve {
                let (_, dirty) = {
                    let mut w = wf.world.write();
                    resolve_world(&mut w, bounds, true, true, true)
                };
                if !dirty.is_empty() {
                    broadcast_workflow_dirty(&state, &wf, dirty, "自动校正原版与模组方块连接状态");
                }
            }
            let res = {
                let w = wf.world.read();
                export_schem_v3(&w, bounds, &state.exports_dir, name_ov.as_deref(), ver_ov)?
            };
            Ok(text_ok(serde_json::to_value(res).unwrap()))
        }
        "ouranix_export_litematic" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let name_ov = args.get("name").and_then(|v| v.as_str()).map(|s| s.to_string());
            let ver_ov = match args.get("mc_version").and_then(|v| v.as_str()) {
                Some(s) if !s.trim().is_empty() => Some(McVersion::parse(s)?),
                _ => None,
            };
            let bounds = args.get("bounds").and_then(|v| v.as_array()).and_then(|a| {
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
            });
            let auto_resolve = args.get("auto_resolve").and_then(|v| v.as_bool()).unwrap_or(true);
            if auto_resolve {
                let (_, dirty) = {
                    let mut w = wf.world.write();
                    resolve_world(&mut w, bounds, true, true, true)
                };
                if !dirty.is_empty() {
                    broadcast_workflow_dirty(&state, &wf, dirty, "自动校正原版与模组方块连接状态");
                }
            }
            let lit_ver_ov = args.get("litematic_version").and_then(|v| v.as_i64()).map(|v| v as i32);
            let res = {
                let w = wf.world.read();
                export_litematic_with_version(&w, bounds, &state.exports_dir, name_ov.as_deref(), ver_ov, lit_ver_ov)?
            };
            Ok(text_ok(serde_json::to_value(res).unwrap()))
        }
        "ouranix_export_schematic" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let name_ov = args.get("name").and_then(|v| v.as_str()).map(|s| s.to_string());
            let bounds = args.get("bounds").and_then(|v| v.as_array()).and_then(|a| {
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
            });
            let res = {
                let w = wf.world.read();
                export_legacy_schematic(&w, bounds, &state.exports_dir, name_ov.as_deref())?
            };
            Ok(text_ok(serde_json::to_value(res).unwrap()))
        }
        "ouranix_export_world" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let name_ov = args.get("name").and_then(|v| v.as_str()).map(|s| s.to_string());
            let ver_ov = match args.get("mc_version").and_then(|v| v.as_str()) {
                Some(s) if !s.trim().is_empty() => Some(McVersion::parse(s)?),
                _ => None,
            };
            let fmt = args
                .get("format")
                .and_then(|v| v.as_str())
                .unwrap_or("world")
                .trim()
                .to_lowercase();
            let bounds_opt = args.get("bounds").and_then(|v| v.as_array()).and_then(|a| {
                if a.len() == 6 {
                    Some([
                        a[0].as_i64()? as i32, a[1].as_i64()? as i32, a[2].as_i64()? as i32,
                        a[3].as_i64()? as i32, a[4].as_i64()? as i32, a[5].as_i64()? as i32,
                    ])
                } else { None }
            });
            let auto_resolve = args.get("auto_resolve").and_then(|v| v.as_bool()).unwrap_or(true);
            if let Some(sp) = args.get("spawn").and_then(|v| v.as_array())
                && sp.len() == 3 {
                    let mut w = wf.world.write();
                    w.spawn = [
                        sp[0].as_i64().unwrap_or(0) as i32,
                        sp[1].as_i64().unwrap_or(72) as i32,
                        sp[2].as_i64().unwrap_or(0) as i32,
                    ];
                }
            if auto_resolve {
                let (_, dirty) = {
                    let mut w = wf.world.write();
                    resolve_world(&mut w, bounds_opt, true, true, true)
                };
                if !dirty.is_empty() {
                    broadcast_workflow_dirty(&state, &wf, dirty, "自动校正方块状态");
                }
            }
            if fmt == "glb" {
                let center_origin = args.get("center_origin").and_then(|v| v.as_bool()).unwrap_or(true);
                let atlas_bytes = state.mods.read().atlas_png_bytes.clone();
                let exp_dir = state.exports_dir.clone();
                let (wc, ename) = {
                    let w = wf.world.read();
                    (w.clone_for_studio(false), name_ov.unwrap_or_else(|| w.name.clone()))
                };
                let res = tokio::task::spawn_blocking(move || {
                    crate::export_glb::export_glb(
                        &wc,
                        &exp_dir,
                        &ename,
                        bounds_opt,
                        center_origin,
                        if atlas_bytes.is_empty() { None } else { Some(&atlas_bytes) },
                    )
                })
                .await
                .map_err(|e| format!("GLB export worker error: {}", e))??;
                return Ok(text_ok(json!({
                    "ok": true,
                    "format": "glb",
                    "download_url": format!("/api/download/{}", res.filename),
                    "result": res
                })));
            }
            if fmt == "html" {
                let atlas_bytes = state.mods.read().atlas_png_bytes.clone();
                let exp_dir = state.exports_dir.clone();
                let (wc, ename) = {
                    let w = wf.world.read();
                    (w.clone_for_studio(false), name_ov.unwrap_or_else(|| w.name.clone()))
                };
                let res = tokio::task::spawn_blocking(move || {
                    crate::export_html::export_showcase_html(
                        &wc,
                        &exp_dir,
                        &ename,
                        bounds_opt,
                        if atlas_bytes.is_empty() { None } else { Some(&atlas_bytes) },
                    )
                })
                .await
                .map_err(|e| format!("HTML showcase export error: {}", e))??;
                return Ok(text_ok(json!({
                    "ok": true,
                    "format": "html",
                    "download_url": format!("/api/download/{}", res.filename),
                    "result": res
                })));
            }
            if fmt == "blueprint_html" {
                let exp_dir = state.exports_dir.clone();
                let (wc, ename) = {
                    let w = wf.world.read();
                    (w.clone_for_studio(false), name_ov.clone())
                };
                let res = tokio::task::spawn_blocking(move || {
                    crate::export_blueprint_html::export_blueprint_html(
                        &wc,
                        &exp_dir,
                        ename.as_deref(),
                        bounds_opt,
                    )
                })
                .await
                .map_err(|e| format!("Blueprint HTML export error: {}", e))??;
                return Ok(text_ok(json!({
                    "ok": true,
                    "format": "blueprint_html",
                    "download_url": format!("/api/download/{}", res.filename),
                    "result": res
                })));
            }
            if fmt == "datapack" {
                let bpt = args.get("blocks_per_tick").and_then(|v| v.as_u64()).unwrap_or(128) as usize;
                let order = args.get("order").and_then(|v| v.as_str()).unwrap_or("auto").to_string();
                let sound_fx = args.get("sound_fx").and_then(|v| v.as_bool()).unwrap_or(true);
                let exp_dir = state.exports_dir.clone();
                let (wc, tv, ename) = {
                    let w = wf.world.read();
                    let need_hist = order.eq_ignore_ascii_case("auto") || order.eq_ignore_ascii_case("history");
                    (w.clone_for_studio(need_hist), ver_ov.unwrap_or(w.mc_version), name_ov.unwrap_or_else(|| w.name.clone()))
                };
                let res = tokio::task::spawn_blocking(move || {
                    crate::export_datapack::export_build_datapack(
                        &wc,
                        &exp_dir,
                        &ename,
                        &crate::export_datapack::DatapackExportOpts {
                            mc_version: tv,
                            blocks_per_tick: bpt,
                            order: &order,
                            sound_fx,
                            bounds: bounds_opt,
                        },
                    )
                })
                .await
                .map_err(|e| format!("Datapack export worker error: {}", e))??;
                return Ok(text_ok(json!({
                    "ok": true,
                    "format": "datapack",
                    "download_url": format!("/api/download/{}", res.filename),
                    "result": res
                })));
            }
            if fmt == "bom_md" || fmt == "bom_csv" {
                let bom_fmt = if fmt == "bom_csv" { "csv" } else { "md" };
                let w = wf.world.read();
                let ename = name_ov.unwrap_or_else(|| w.name.clone());
                let (path, filename, rep) = crate::export_glb::export_bom_file(&w, &state.exports_dir, &ename, bom_fmt, bounds_opt)?;
                return Ok(text_ok(json!({
                    "ok": true,
                    "format": fmt,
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
                })));
            }
            if fmt == "litematic" {
                let lit_ver_ov = args
                    .get("litematic_version")
                    .and_then(|v| v.as_i64())
                    .map(|n| n as i32);
                let res = {
                    let w = wf.world.read();
                    export_litematic_with_version(&w, bounds_opt, &state.exports_dir, name_ov.as_deref(), ver_ov, lit_ver_ov)?
                };
                return Ok(text_ok(json!({
                    "ok": true,
                    "format": "litematic",
                    "download_url": format!("/api/download/{}", res.filename),
                    "result": res
                })));
            }
            if fmt == "schem" {
                let res = {
                    let w = wf.world.read();
                    export_schem_v3(&w, bounds_opt, &state.exports_dir, name_ov.as_deref(), ver_ov)?
                };
                return Ok(text_ok(json!({
                    "ok": true,
                    "format": "schem",
                    "download_url": format!("/api/download/{}", res.filename),
                    "result": res
                })));
            }
            if fmt == "schematic" {
                let res = {
                    let w = wf.world.read();
                    export_legacy_schematic(&w, bounds_opt, &state.exports_dir, name_ov.as_deref())?
                };
                return Ok(text_ok(json!({
                    "ok": true,
                    "format": "schematic",
                    "download_url": format!("/api/download/{}", res.filename),
                    "result": res
                })));
            }
            if let Some(patch_dir_s) = args.get("patch_world_dir").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty()) {
                let create_backup = args.get("backup").and_then(|v| v.as_bool()).unwrap_or(true);
                let res = {
                    let w = wf.world.read();
                    patch_world_mc_inplace(&w, Path::new(patch_dir_s), ver_ov, create_backup)
                        .map_err(|e| format!("In-place patch failed: {}", e))?
                };
                return Ok(text_ok(serde_json::to_value(res).unwrap()));
            }
            let res = {
                let w = wf.world.read();
                export_world_mc12111(&w, &state.exports_dir, &state.assets_dir, name_ov.as_deref(), ver_ov)
                    .map_err(|e| format!("Export failed: {}", e))?
            };
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({
                    "type": "export_ready",
                    "world_id": wf.id,
                    "export": res,
                    "download_url": format!("/api/download/{}", res.zip_filename)
                })
                .to_string(),
            ));
            Ok(text_ok(serde_json::to_value(res).unwrap()))
        }
        "ouranix_import_mod" => {
            let action = args
                .get("action")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_lowercase())
                .unwrap_or_else(|| {
                    if args.get("blocks").is_some()
                        || args.get("textures").is_some()
                        || args.get("block").is_some()
                        || args.get("texture_stem").is_some()
                    {
                        "paint_resource_pack".to_string()
                    } else {
                        "import_mod".to_string()
                    }
                });

            match action.as_str() {
                "list_resource_packs" => {
                    let list_v = state.mods.read().list_resource_packs();
                    return Ok(text_ok(json!({
                        "ok": true,
                        "action": "list_resource_packs",
                        "strict_opt_in_policy": "NEVER paint custom resource pack textures unless the user explicitly permits or asks for AI-painted resource pack blocks!",
                        "data": list_v,
                    })));
                }
                "activate_resource_pack" => {
                    let fname = args
                        .get("filename")
                        .or_else(|| args.get("pack_name"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let mods_arc = state.mods.clone();
                    let info_opt = tokio::task::spawn_blocking(move || {
                        let mut reg = mods_arc.write();
                        reg.activate_saved_resource_pack(&fname)
                    })
                    .await
                    .map_err(|e| format!("Resource pack worker error: {}", e))??;
                    let (grid_cols, atlas_version) = state.workflows.sync_all_worlds_with_mods();
                    let list_v = state.mods.read().list_resource_packs();
                    return Ok(text_ok(json!({
                        "ok": true,
                        "action": "activate_resource_pack",
                        "resource_pack": info_opt,
                        "atlas_grid_cols": grid_cols,
                        "atlas_version": atlas_version,
                        "data": list_v,
                    })));
                }
                "delete_resource_pack" => {
                    let fname = args
                        .get("filename")
                        .or_else(|| args.get("pack_name"))
                        .and_then(|v| v.as_str())
                        .ok_or("delete_resource_pack requires `filename`")?
                        .to_string();
                    let mods_arc = state.mods.clone();
                    let removed = tokio::task::spawn_blocking(move || {
                        let mut reg = mods_arc.write();
                        reg.delete_saved_resource_pack(&fname)
                    })
                    .await
                    .map_err(|e| format!("Resource pack worker error: {}", e))??;
                    let (grid_cols, atlas_version) = state.workflows.sync_all_worlds_with_mods();
                    let list_v = state.mods.read().list_resource_packs();
                    return Ok(text_ok(json!({
                        "ok": true,
                        "action": "delete_resource_pack",
                        "removed": removed,
                        "atlas_grid_cols": grid_cols,
                        "atlas_version": atlas_version,
                        "data": list_v,
                    })));
                }
                "paint_resource_pack" => {
                    let wf = state.workflows.get_or_create(arg_world, None);
                    let mc_ver = args
                        .get("mc_version")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| wf.world.read().mc_version.as_str().to_string());
                    let mods_arc = state.mods.clone();
                    let args_cloned = args.clone();
                    let (info, report, saved_path) = tokio::task::spawn_blocking(move || {
                        let mut reg = mods_arc.write();
                        reg.paint_ai_resource_pack(&args_cloned, &mc_ver)
                    })
                    .await
                    .map_err(|e| format!("AI resource pack paint worker error: {}", e))??;
                    let (grid_cols, atlas_version) = state.workflows.sync_all_worlds_with_mods();

                    let rep = json!({
                        "ok": true,
                        "action": "paint_resource_pack",
                        "strict_opt_in_policy": "ONLY use AI-painted resource pack textures when explicitly permitted/requested by the user!",
                        "resource_pack": info,
                        "paint_report": report,
                        "saved_path": saved_path,
                        "download_url": format!("/api/resource_pack/download/{}", report.pack_filename),
                        "atlas_grid_cols": grid_cols,
                        "atlas_version": atlas_version,
                        "tip": "Hot-reloaded live across Ouranix Studio WebGL2, GPU Render Studio, and GLB/HTML! Drop the saved `.zip` into `.minecraft/resourcepacks/` to see the exact same AI-painted textures in Minecraft Java Edition. Call `ouranix_import_mod(action='activate_resource_pack', filename='')` anytime to restore pure vanilla 16×."
                    });

                    let want_preview = args.get("preview").and_then(|v| v.as_bool()).unwrap_or(false);
                    if want_preview && !report.painted_blocks.is_empty() {
                        let preview_specs: Vec<(String, String)> = report
                            .painted_blocks
                            .iter()
                            .take(16)
                            .map(|pb| {
                                let clean = pb.block.trim().to_string();
                                (clean.clone(), clean)
                            })
                            .collect();
                        let sheet_png = {
                            let w = wf.world.read();
                            let items = crate::raycast::render_block_states_preview(
                                &w,
                                &preview_specs,
                                192,
                                45.0,
                                32.0,
                                None,
                                true,
                            );
                            crate::raycast::compose_block_states_contact_sheet(&items, 45.0, 32.0, true)
                        };
                        let b64 = base64::engine::general_purpose::STANDARD.encode(&sheet_png);
                        return Ok(json!({
                            "content": [
                                { "type": "image", "data": b64, "mimeType": "image/png" },
                                { "type": "text", "text": serde_json::to_string_pretty(&rep).unwrap_or_default() }
                            ]
                        }));
                    }
                    return Ok(text_ok(rep));
                }
                _ => {}
            }

            let path_s = args
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or("Missing required 'path' (or pass action='paint_resource_pack'|'list_resource_packs'|'activate_resource_pack'|'delete_resource_pack')")?
                .to_string();
            let mods_arc = state.mods.clone();
            let reports = tokio::task::spawn_blocking(move || {
                let mut reg = mods_arc.write();
                reg.import_from_local_path(&path_s)
            })
            .await
            .map_err(|e| format!("Mod import worker error: {}", e))??;
            let (grid_cols, atlas_version) = state.workflows.sync_all_worlds_with_mods();
            let (total_mods, total_mod_blocks) = {
                let m = state.mods.read();
                (m.mods.len(), m.blocks.len())
            };
            Ok(text_ok(json!({
                "ok": true,
                "imported": reports,
                "total_mods": total_mods,
                "total_mod_blocks": total_mod_blocks,
                "atlas_grid_cols": grid_cols,
                "atlas_version": atlas_version,
                "tip": "Use `ouranix_list_mod_blocks` to search exact modded block IDs & valid blockstate properties, then visually inspect 1..32 candidate blocks BEFORE placing them via `ouranix_capture_camera(preset='render_block_states', states=[...])`!"
            })))
        }
        "ouranix_list_mods" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let cur_ver = wf.world.read().mc_version.as_str().to_string();
            let m = state.mods.read();
            let mods_view: Vec<Value> = m
                .mods
                .iter()
                .map(|md| {
                    let compat = md.compatible_mc_versions.is_empty()
                        || md.compatible_mc_versions.iter().any(|v| v == &cur_ver);
                    json!({
                        "mod_id": md.mod_id,
                        "name": md.name,
                        "version": md.version,
                        "loader": md.loader,
                        "loaders": md.loaders,
                        "mc_version_range": md.mc_version_range,
                        "compatible_mc_versions": md.compatible_mc_versions,
                        "matches_world_version": compat,
                        "namespaces": md.namespaces,
                        "block_count": md.block_count,
                        "texture_count": md.texture_count,
                        "filename": md.filename,
                    })
                })
                .collect();
            Ok(text_ok(json!({
                "ok": true,
                "world_mc_version": cur_ver,
                "supported_mc_versions": ["1.20.1", "1.21.1", "1.21.11", "26.3"],
                "supported_loaders": ["neoforge", "fabric", "forge"],
                "total_mods": m.mods.len(),
                "total_mod_blocks": m.blocks.len(),
                "atlas_grid_cols": m.grid_cols,
                "atlas_px": m.atlas_px,
                "atlas_version": m.atlas_version,
                "mods_dir": m.mods_dir.to_string_lossy(),
                "mods": mods_view,
            })))
        }
        "ouranix_list_mod_blocks" => {
            let ns = args.get("namespace").and_then(|v| v.as_str());
            let q = args.get("query").and_then(|v| v.as_str());
            let sh = args.get("shape").and_then(|v| v.as_str());
            let col = args.get("color").and_then(|v| v.as_str());
            let lim = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(40) as usize;
            let off = args.get("offset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;

            let scope_arg = args.get("scope").and_then(|v| v.as_str());
            let tree_path = args.get("tree_path").and_then(|v| v.as_str());
            let role = args.get("role").and_then(|v| v.as_str());
            let scale = args.get("scale").and_then(|v| v.as_str());
            let exposed_face = args.get("exposed_face").and_then(|v| v.as_str());
            let non_full_only = args.get("non_full_only").and_then(|v| v.as_bool()).unwrap_or(false);
            let exclude_gravity = args.get("exclude_gravity").and_then(|v| v.as_bool()).unwrap_or(false);
            let emissive_only = args.get("emissive_only").and_then(|v| v.as_bool()).unwrap_or(false);
            let transparent_only = args.get("transparent_only").and_then(|v| v.as_bool()).unwrap_or(false);
            let sem_q = args.get("semantic_query").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
            let use_emb = args.get("use_embedding").and_then(|v| v.as_bool()).unwrap_or(false);

            let use_tree_engine = scope_arg.is_some()
                || tree_path.is_some()
                || role.is_some()
                || scale.is_some()
                || exposed_face.is_some()
                || non_full_only
                || exclude_gravity
                || emissive_only
                || transparent_only
                || sem_q.is_some()
                || use_emb
                || matches!(ns.map(|s| s.trim().to_lowercase()).as_deref(), Some("minecraft") | Some("all"));

            let m = state.mods.read();
            if use_tree_engine {
                let eff_mc_ver: Option<McVersion> = match args.get("mc_version").and_then(|v| v.as_str()) {
                    Some(raw) => McVersion::parse(raw).ok(),
                    None => {
                        let wf = state.workflows.get_or_create(arg_world, None);
                        Some(wf.world.read().mc_version)
                    }
                };
                let lib_dir = state.library.read().library_dir.clone();
                let aff = crate::affordance::get_or_build_index(&m, &state.assets_dir, &lib_dir);
                let eff_scope = scope_arg
                    .map(|s| s.trim().to_lowercase())
                    .unwrap_or_else(|| {
                        if matches!(ns.map(|s| s.trim().to_lowercase()).as_deref(), Some("minecraft")) {
                            "vanilla".to_string()
                        } else {
                            "all".to_string()
                        }
                    });
                if let Some(emb_q) = sem_q.or(if use_emb { q } else { None }) {
                    let mut res = crate::vector_search::semantic_search_affordances(
                        &aff,
                        &crate::vector_search::SemanticAffordanceQuery {
                            query_text: emb_q,
                            scope: &eff_scope,
                            tree_path,
                            scale,
                            exposed_face,
                            non_full_only,
                            exclude_gravity,
                            emissive_only,
                            transparent_only,
                            limit: lim,
                            mc_version: eff_mc_ver,
                        },
                        &state.assets_dir,
                        &lib_dir,
                    );
                    if let Some(arr) = res["blocks"].as_array() {
                        let sample_refs: Vec<&crate::affordance::AffordanceEntry> = arr
                            .iter()
                            .filter_map(|b| b["id"].as_str())
                            .filter_map(|bid| aff.entries.iter().find(|e| e.id == bid))
                            .collect();
                        if sample_refs.len() >= 2 {
                            res["family_cluster_summary"] = crate::affordance::build_family_cluster_summary(&sample_refs);
                        }
                    }
                    return Ok(text_ok(res));
                }
                let aq = crate::affordance::AffordanceQuery {
                    scope: eff_scope.clone(),
                    namespace: ns.map(|s| s.to_string()),
                    tree_path: tree_path.map(|s| s.to_string()),
                    depth: args.get("depth").and_then(|v| v.as_u64()).unwrap_or(2) as usize,
                    query: q.map(|s| s.to_string()),
                    role: role.map(|s| s.to_string()),
                    shape: sh.map(|s| s.to_string()),
                    color: col.map(|s| s.to_string()),
                    scale: scale.map(|s| s.to_string()),
                    exposed_face: exposed_face.map(|s| s.to_string()),
                    non_full_only,
                    exclude_gravity,
                    emissive_only,
                    transparent_only,
                    mc_version: eff_mc_ver,
                    limit: args.get("limit").and_then(|v| v.as_u64()).unwrap_or(0) as usize,
                    offset: off,
                };
                let mut res = crate::affordance::query_affordance_tree(&aff, &aq);
                if res["total_matched"].as_u64().unwrap_or(0) == 0
                    && let Some(q_str) = q.map(|s| s.trim()).filter(|s| !s.is_empty()) {
                        let mut vres = crate::vector_search::semantic_search_affordances(
                            &aff,
                            &crate::vector_search::SemanticAffordanceQuery {
                                query_text: q_str,
                                scope: &eff_scope,
                                tree_path,
                                scale,
                                exposed_face,
                                non_full_only,
                                exclude_gravity,
                                emissive_only,
                                transparent_only,
                                limit: lim,
                                mc_version: eff_mc_ver,
                            },
                            &state.assets_dir,
                            &lib_dir,
                        );
                        if vres["total_matched"].as_u64().unwrap_or(0) == 0 {
                            vres = crate::vector_search::semantic_search_affordances(
                                &aff,
                                &crate::vector_search::SemanticAffordanceQuery {
                                    query_text: q_str,
                                    scope: &eff_scope,
                                    tree_path: None,
                                    scale: None,
                                    exposed_face: None,
                                    non_full_only,
                                    exclude_gravity,
                                    emissive_only,
                                    transparent_only,
                                    limit: lim,
                                    mc_version: eff_mc_ver,
                                },
                                &state.assets_dir,
                                &lib_dir,
                            );
                        }
                        if vres["total_matched"].as_u64().unwrap_or(0) > 0 {
                            res = vres;
                        }
                    }
                Ok(text_ok(res))
            } else {
                let res = m.search_blocks(ns, q, sh, col, lim, off);
                Ok(text_ok(res))
            }
        }
        "ouranix_spawn_display_entities" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let raw_list: Vec<&Value> = if let Some(arr) = args.get("entries").and_then(|v| v.as_array()) {
                arr.iter().take(500).collect()
            } else {
                vec![args]
            };
            if raw_list.is_empty() {
                return Err("entries must contain at least one Display Entity spec".into());
            }
            let (spawned, all_displays, info) = {
                let mut w = wf.world.write();
                let mut added: Vec<crate::world::DisplayEntity> = Vec::with_capacity(raw_list.len());
                let base_ts = now_unix() % 100000;
                for (i, item) in raw_list.iter().enumerate() {
                    let kind_raw = item
                        .get("kind")
                        .and_then(|v| v.as_str())
                        .unwrap_or("block_display")
                        .trim()
                        .to_lowercase();
                    let kind = match kind_raw.as_str() {
                        "text_display" | "text" => "text_display".to_string(),
                        "item_display" | "item" => "item_display".to_string(),
                        _ => "block_display".to_string(),
                    };
                    let pos = if let Some(pa) = item.get("pos").and_then(|v| v.as_array()) {
                        if pa.len() >= 3 {
                            [
                                pa[0].as_f64().unwrap_or(0.0),
                                pa[1].as_f64().unwrap_or(65.0),
                                pa[2].as_f64().unwrap_or(0.0),
                            ]
                        } else {
                            return Err(format!("Entry #{}: pos must be [x, y, z]", i));
                        }
                    } else if item.get("x").is_some() && item.get("z").is_some() {
                        [
                            item["x"].as_f64().unwrap_or(0.0),
                            item.get("y").and_then(|v| v.as_f64()).unwrap_or(65.0),
                            item["z"].as_f64().unwrap_or(0.0),
                        ]
                    } else {
                        return Err(format!("Entry #{}: missing required `pos: [x,y,z]`", i));
                    };
                    let parse_vec3 = |k: &str, def: [f32; 3]| -> [f32; 3] {
                        item.get(k)
                            .and_then(|v| v.as_array())
                            .filter(|a| a.len() >= 3)
                            .map(|a| [
                                a[0].as_f64().unwrap_or(def[0] as f64) as f32,
                                a[1].as_f64().unwrap_or(def[1] as f64) as f32,
                                a[2].as_f64().unwrap_or(def[2] as f64) as f32,
                            ])
                            .unwrap_or(def)
                    };
                    let scale = parse_vec3("scale", [1.0, 1.0, 1.0]);
                    let scale = [
                        scale[0].clamp(0.02, 64.0),
                        scale[1].clamp(0.02, 64.0),
                        scale[2].clamp(0.02, 64.0),
                    ];
                    let translation = parse_vec3("translation", [0.0, 0.0, 0.0]);
                    let yaw = item.get("yaw").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                    let pitch = item.get("pitch").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                    let roll = item.get("roll").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;

                    let block_spec = if kind == "block_display" {
                        let raw_b = item
                            .get("block")
                            .or_else(|| item.get("block_spec"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("minecraft:gold_block");
                        let (norm, _) = w.palette.normalize_spec(raw_b);
                        // Ensure block is registered in world palette so raycast & Ouranix Studio can look up its exact tile!
                        let _ = w.palette.get_or_insert(&norm);
                        norm
                    } else {
                        String::new()
                    };
                    let item_id = if kind == "item_display" {
                        let raw_i = item
                            .get("item")
                            .or_else(|| item.get("item_id"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("minecraft:nether_star")
                            .trim();
                        if raw_i.contains(':') {
                            raw_i.to_string()
                        } else {
                            format!("minecraft:{}", raw_i)
                        }
                    } else {
                        String::new()
                    };
                    let text = item
                        .get("text")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let text_color = item
                        .get("text_color")
                        .and_then(|v| v.as_str())
                        .unwrap_or("white")
                        .to_string();
                    let bold = item.get("bold").and_then(|v| v.as_bool()).unwrap_or(false);
                    let background = item
                        .get("background")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(0x40000000) as i32;
                    let billboard = match item
                        .get("billboard")
                        .and_then(|v| v.as_str())
                        .unwrap_or(if kind == "text_display" { "center" } else { "fixed" })
                        .to_lowercase()
                        .as_str()
                    {
                        "vertical" => "vertical",
                        "horizontal" => "horizontal",
                        "center" => "center",
                        _ => "fixed",
                    }
                    .to_string();
                    let bright = item.get("bright").and_then(|v| v.as_bool()).unwrap_or(true);
                    let view_range = item
                        .get("view_range")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(2.5)
                        .clamp(0.1, 64.0) as f32;
                    let glow_color = item.get("glow_color").and_then(|v| v.as_i64()).map(|n| n as i32);
                    let tag = item
                        .get("tag")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    let id = item
                        .get("id")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.trim().is_empty())
                        .map(|s| s.trim().to_string())
                        .unwrap_or_else(|| format!("de-{}-{}", base_ts, w.display_entities.len() + 1));

                    let de = crate::world::DisplayEntity {
                        id,
                        kind,
                        pos,
                        scale,
                        yaw,
                        pitch,
                        roll,
                        translation,
                        block_spec,
                        item_id,
                        text,
                        text_color,
                        bold,
                        background,
                        billboard,
                        bright,
                        view_range,
                        glow_color,
                        tag,
                    };
                    if added.is_empty() {
                        w.begin_tx("spawn_display_entities", false);
                    }
                    w.push_display_entity(de.clone());
                    added.push(de);
                }
                if !added.is_empty() {
                    w.commit_tx();
                }
                (added, w.display_entities.clone(), w.info())
            };
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({
                    "type": "display_entities_updated",
                    "world_id": wf.id,
                    "display_entities": all_displays,
                    "info": info,
                    "activity": format!("放置 {} 个展示实体 (Display Entities)", spawned.len())
                })
                .to_string(),
            ));
            Ok(text_ok(json!({
                "ok": true,
                "world_id": wf.id,
                "spawned_count": spawned.len(),
                "total_display_entities": all_displays.len(),
                "spawned_ids": spawned.iter().map(|d| d.id.clone()).collect::<Vec<_>>(),
            })))
        }
        "ouranix_list_display_entities" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let tag_f = args.get("tag").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
            let w = wf.world.read();
            let list: Vec<&crate::world::DisplayEntity> = w
                .display_entities
                .iter()
                .filter(|d| tag_f.is_none_or(|t| d.tag == t))
                .collect();
            Ok(text_ok(json!({
                "ok": true,
                "world_id": wf.id,
                "count": list.len(),
                "total": w.display_entities.len(),
                "display_entities": list,
            })))
        }
        "ouranix_clear_display_entities" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let id_f = args.get("id").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
            let tag_f = args.get("tag").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
            let all_flag = args.get("all").and_then(|v| v.as_bool()).unwrap_or(false);
            let bounds_f = args.get("bounds").and_then(|v| v.as_array()).and_then(|a| {
                if a.len() == 6 {
                    let x0 = a[0].as_f64().unwrap_or(0.0);
                    let y0 = a[1].as_f64().unwrap_or(0.0);
                    let z0 = a[2].as_f64().unwrap_or(0.0);
                    let x1 = a[3].as_f64().unwrap_or(0.0);
                    let y1 = a[4].as_f64().unwrap_or(0.0);
                    let z1 = a[5].as_f64().unwrap_or(0.0);
                    Some([x0.min(x1), y0.min(y1), z0.min(z1), x0.max(x1), y0.max(y1), z0.max(z1)])
                } else {
                    None
                }
            });
            let (removed, remaining, info) = {
                let mut w = wf.world.write();
                w.begin_tx("clear_display_entities", false);
                let rem = if all_flag {
                    w.clear_display_entities()
                } else {
                    w.retain_display_entities(|d| {
                        if let Some(tid) = id_f
                            && d.id == tid { return false; }
                        if let Some(tg) = tag_f
                            && d.tag == tg { return false; }
                        if let Some(b) = bounds_f
                            && d.pos[0] >= b[0] && d.pos[0] <= b[3]
                                && d.pos[1] >= b[1] && d.pos[1] <= b[4]
                                && d.pos[2] >= b[2] && d.pos[2] <= b[5]
                            {
                                return false;
                            }
                        true
                    })
                };
                w.commit_tx();
                (rem, w.display_entities.clone(), w.info())
            };
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({
                    "type": "display_entities_updated",
                    "world_id": wf.id,
                    "display_entities": remaining,
                    "info": info,
                    "activity": format!("清除 {} 个展示实体", removed)
                })
                .to_string(),
            ));
            Ok(text_ok(json!({
                "ok": true,
                "world_id": wf.id,
                "removed": removed,
                "remaining": remaining.len(),
            })))
        }
        _ => Err(super::protocol::suggest_similar_tools(tool)),
    }
}
