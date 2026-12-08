use crate::export_mca::{
    export_legacy_schematic, export_litematic_with_version, export_schem_v3, export_world_mc12111,
    patch_world_mc_inplace,
};
use crate::import_world::{ImportOptions, apply_ovox_bytes, import_world_or_schem};
use crate::mapart::{MapArtConfig, build_mapart_in_world};
use crate::mc_version::{McVersion, normalize_mod_loader};
use crate::mcp::text_ok;
use crate::ops_geom;
use crate::resolve::resolve_world;
use crate::server::{AppState, WsEvent, broadcast_workflow_dirty};
use serde_json::{Value, json};
use std::sync::Arc;

pub(super) async fn dispatch(
    state: Arc<AppState>,
    tool: &str,
    args: &Value,
    arg_world: Option<&str>,
) -> Result<Value, String> {
    match tool {
        "ouranix_apply_voxel_bin" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let path_s = args
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or("Missing required 'path'")?;
            let resolved = crate::io_guard::resolve_user_path_for_mode(
                state.allow_remote,
                &[&state.exports_dir, &state.workflows.projects_dir],
                path_s,
                false,
                true,
                "ovox voxel binary",
            )?;
            let label = args
                .get("label")
                .and_then(|v| v.as_str())
                .unwrap_or("高精程序化雕刻");
            let bytes = crate::io_guard::read_file_bounded(
                &resolved,
                256 * 1024 * 1024,
                "ovox voxel binary",
            )?;
            let (rep, dirty) = {
                let mut w = wf.world.write();
                apply_ovox_bytes(&mut w, &bytes, label)?
            };
            broadcast_workflow_dirty(&state, &wf, dirty, label);
            let info = wf.world.read().info();
            Ok(text_ok(
                json!({ "ok": true, "world_id": wf.id, "report": rep, "world": info }),
            ))
        }
        "ouranix_import_world" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let path_s = args
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or("Missing required 'path'")?;
            let resolved = crate::io_guard::resolve_user_path_for_mode(
                state.allow_remote,
                &[&state.exports_dir, &state.workflows.projects_dir],
                path_s,
                true,
                true,
                "world/schematic import",
            )?;
            let clear_first = args
                .get("clear_first")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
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
                mirror_x: args
                    .get("mirror_x")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
                mirror_z: args
                    .get("mirror_z")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
                skip_air: args
                    .get("skip_air")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true),
                region: args
                    .get("region")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .filter(|s| !s.trim().is_empty()),
            };
            let (rep, dirty, removed, info, displays) = {
                let mut w = wf.world.write();
                let (r, d, rem) = import_world_or_schem(&mut w, &resolved, &opts)?;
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
            Ok(text_ok(
                json!({ "ok": true, "world_id": wf.id, "report": rep, "world": info }),
            ))
        }
        "ouranix_focus_viewport" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let cam = args.get("cam").cloned().unwrap_or(json!([80, 110, 80]));
            let look_at = args.get("look_at").cloned().unwrap_or(json!([0, 72, 0]));
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({ "type": "focus_camera", "world_id": wf.id, "cam": cam, "look_at": look_at }).to_string(),
            ));
            Ok(text_ok(
                json!({ "ok": true, "world_id": wf.id, "cam": cam, "look_at": look_at }),
            ))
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
            let convert_existing = args
                .get("convert_existing")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let loader_opt = args
                .get("mod_loader")
                .and_then(|v| v.as_str())
                .map(normalize_mod_loader);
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
                    "已切换至 MC {}（自动替换 {} 个不兼容原版方块）",
                    ver.as_str(),
                    converted
                )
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
            let path_s = args
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or("Missing required 'path'")?;
            let lib_dir = state.library.read().library_dir.clone();
            let resolved = crate::io_guard::resolve_user_path_for_mode(
                state.allow_remote,
                &[&state.exports_dir, &state.workflows.projects_dir, &lib_dir],
                path_s,
                false,
                true,
                "mapart source image",
            )?;
            let img_bytes = crate::io_guard::read_file_bounded(
                &resolved,
                64 * 1024 * 1024,
                "mapart source image",
            )?;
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
                maps_x: args
                    .get("maps_x")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(def.maps_x as u64) as u32,
                maps_z: args
                    .get("maps_z")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(def.maps_z as u64) as u32,
                mode: args
                    .get("mode")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&def.mode)
                    .to_string(),
                dither: args
                    .get("dither")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&def.dither)
                    .to_string(),
                preset: args
                    .get("preset")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&def.preset)
                    .to_string(),
                fit: args
                    .get("fit")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&def.fit)
                    .to_string(),
                brightness: args
                    .get("brightness")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(def.brightness as f64) as f32,
                contrast: args
                    .get("contrast")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(def.contrast as f64) as f32,
                saturation: args
                    .get("saturation")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(def.saturation as f64) as f32,
                max_height: args
                    .get("max_height")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(def.max_height as i64) as i32,
                origin,
                align_grid: args
                    .get("align_grid")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(def.align_grid),
                support_block: args
                    .get("support_block")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&def.support_block)
                    .to_string(),
                noobline_block: args
                    .get("noobline_block")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&def.noobline_block)
                    .to_string(),
                clear_first: args
                    .get("clear_first")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(def.clear_first),
            };
            let stem = resolved
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("MapArt");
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
                &format!(
                    "立体地图画 {} ({}×{})",
                    stem, rep.preview.maps_x, rep.preview.maps_z
                ),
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
            let name_ov = args
                .get("name")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let ver_ov = match args.get("mc_version").and_then(|v| v.as_str()) {
                Some(s) if !s.trim().is_empty() => Some(McVersion::parse(s)?),
                _ => None,
            };
            let exclude_pedestal = args
                .get("exclude_pedestal")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let bounds = {
                let raw_b = args.get("bounds").and_then(|v| v.as_array()).and_then(|a| {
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
                if exclude_pedestal {
                    wf.world.read().export_bounds_without_pedestal(raw_b)
                } else {
                    raw_b
                }
            };
            let auto_resolve = args
                .get("auto_resolve")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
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
            Ok(text_ok(serde_json::to_value(res).map_err(|e| {
                format!("Serialize export result failed: {}", e)
            })?))
        }
        "ouranix_export_litematic" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let name_ov = args
                .get("name")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let ver_ov = match args.get("mc_version").and_then(|v| v.as_str()) {
                Some(s) if !s.trim().is_empty() => Some(McVersion::parse(s)?),
                _ => None,
            };
            let exclude_pedestal = args
                .get("exclude_pedestal")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let bounds = {
                let raw_b = args.get("bounds").and_then(|v| v.as_array()).and_then(|a| {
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
                if exclude_pedestal {
                    wf.world.read().export_bounds_without_pedestal(raw_b)
                } else {
                    raw_b
                }
            };
            let auto_resolve = args
                .get("auto_resolve")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            if auto_resolve {
                let (_, dirty) = {
                    let mut w = wf.world.write();
                    resolve_world(&mut w, bounds, true, true, true)
                };
                if !dirty.is_empty() {
                    broadcast_workflow_dirty(&state, &wf, dirty, "自动校正原版与模组方块连接状态");
                }
            }
            let lit_ver_ov = args
                .get("litematic_version")
                .and_then(|v| v.as_i64())
                .map(|v| v as i32);
            let res = {
                let w = wf.world.read();
                export_litematic_with_version(
                    &w,
                    bounds,
                    &state.exports_dir,
                    name_ov.as_deref(),
                    ver_ov,
                    lit_ver_ov,
                )?
            };
            Ok(text_ok(serde_json::to_value(res).map_err(|e| {
                format!("Serialize export result failed: {}", e)
            })?))
        }
        "ouranix_export_schematic" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let name_ov = args
                .get("name")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let exclude_pedestal = args
                .get("exclude_pedestal")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let bounds = {
                let raw_b = args.get("bounds").and_then(|v| v.as_array()).and_then(|a| {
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
                if exclude_pedestal {
                    wf.world.read().export_bounds_without_pedestal(raw_b)
                } else {
                    raw_b
                }
            };
            let res = {
                let w = wf.world.read();
                export_legacy_schematic(&w, bounds, &state.exports_dir, name_ov.as_deref())?
            };
            Ok(text_ok(serde_json::to_value(res).map_err(|e| {
                format!("Serialize export result failed: {}", e)
            })?))
        }
        "ouranix_export_world" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let name_ov = args
                .get("name")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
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
            let exclude_pedestal = args
                .get("exclude_pedestal")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let raw_bounds_opt = args.get("bounds").and_then(|v| v.as_array()).and_then(|a| {
                if a.len() == 6 {
                    Some([
                        a[0].as_i64()? as i32,
                        a[1].as_i64()? as i32,
                        a[2].as_i64()? as i32,
                        a[3].as_i64()? as i32,
                        a[4].as_i64()? as i32,
                        a[5].as_i64()? as i32,
                    ])
                } else {
                    None
                }
            });
            let bounds_opt = if exclude_pedestal {
                wf.world
                    .read()
                    .export_bounds_without_pedestal(raw_bounds_opt)
            } else {
                raw_bounds_opt
            };
            let auto_resolve = args
                .get("auto_resolve")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            if let Some(sp) = args.get("spawn").and_then(|v| v.as_array())
                && sp.len() == 3
            {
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
                let center_origin = args
                    .get("center_origin")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                let atlas_bytes = state.mods.read().atlas_png_bytes.clone();
                let exp_dir = state.exports_dir.clone();
                let (wc, ename) = {
                    let w = wf.world.read();
                    (
                        w.clone_for_studio(false),
                        name_ov.unwrap_or_else(|| w.name.clone()),
                    )
                };
                let res = tokio::task::spawn_blocking(move || {
                    crate::export_glb::export_glb(
                        &wc,
                        &exp_dir,
                        &ename,
                        bounds_opt,
                        center_origin,
                        if atlas_bytes.is_empty() {
                            None
                        } else {
                            Some(&atlas_bytes)
                        },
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
                    (
                        w.clone_for_studio(false),
                        name_ov.unwrap_or_else(|| w.name.clone()),
                    )
                };
                let res = tokio::task::spawn_blocking(move || {
                    crate::export_html::export_showcase_html(
                        &wc,
                        &exp_dir,
                        &ename,
                        bounds_opt,
                        if atlas_bytes.is_empty() {
                            None
                        } else {
                            Some(&atlas_bytes)
                        },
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
                let bpt = args
                    .get("blocks_per_tick")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(128) as usize;
                let order = args
                    .get("order")
                    .and_then(|v| v.as_str())
                    .unwrap_or("auto")
                    .to_string();
                let sound_fx = args
                    .get("sound_fx")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                let exp_dir = state.exports_dir.clone();
                let (wc, tv, ename) = {
                    let w = wf.world.read();
                    let need_hist =
                        order.eq_ignore_ascii_case("auto") || order.eq_ignore_ascii_case("history");
                    (
                        w.clone_for_studio(need_hist),
                        ver_ov.unwrap_or(w.mc_version),
                        name_ov.unwrap_or_else(|| w.name.clone()),
                    )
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
                let (path, filename, rep) = crate::export_glb::export_bom_file(
                    &w,
                    &state.exports_dir,
                    &ename,
                    bom_fmt,
                    bounds_opt,
                )?;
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
                    export_litematic_with_version(
                        &w,
                        bounds_opt,
                        &state.exports_dir,
                        name_ov.as_deref(),
                        ver_ov,
                        lit_ver_ov,
                    )?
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
                    export_schem_v3(
                        &w,
                        bounds_opt,
                        &state.exports_dir,
                        name_ov.as_deref(),
                        ver_ov,
                    )?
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
            if let Some(patch_dir_s) = args
                .get("patch_world_dir")
                .and_then(|v| v.as_str())
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
            {
                let resolved_patch = crate::io_guard::resolve_user_path_for_mode(
                    state.allow_remote,
                    &[&state.exports_dir, &state.workflows.projects_dir],
                    patch_dir_s,
                    true,
                    false,
                    "in-place world patch target",
                )?;
                let create_backup = args.get("backup").and_then(|v| v.as_bool()).unwrap_or(true);
                let res = {
                    let w = wf.world.read();
                    patch_world_mc_inplace(&w, &resolved_patch, ver_ov, create_backup)
                        .map_err(|e| format!("In-place patch failed: {}", e))?
                };
                return Ok(text_ok(
                    serde_json::to_value(res)
                        .map_err(|e| format!("Serialize export result failed: {}", e))?,
                ));
            }
            let res = {
                let w = wf.world.read();
                export_world_mc12111(
                    &w,
                    &state.exports_dir,
                    &state.assets_dir,
                    name_ov.as_deref(),
                    ver_ov,
                )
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
            Ok(text_ok(serde_json::to_value(res).map_err(|e| {
                format!("Serialize export result failed: {}", e)
            })?))
        }
        _ => unreachable!(),
    }
}
