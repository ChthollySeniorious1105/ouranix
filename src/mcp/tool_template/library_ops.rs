use super::{loaded_mod_ns, parse_paste_opts, parse_sockets, parse_tags};
use crate::mcp::protocol::check_agent_region_for_args;
use crate::mcp::text_ok;
use crate::projects::WorkflowEntry;
use crate::server::{broadcast_workflow_dirty, notify_library_updated, AppState, WsEvent};
use base64::Engine;
use serde_json::{json, Value};
use std::sync::Arc;

pub(super) async fn handle(
    state: &Arc<AppState>,
    wf: &Arc<WorkflowEntry>,
    act: &str,
    args: &Value,
) -> Result<Value, String> {
    match act {
                "save" => {
                    let bounds = if let Some(ba) = args.get("bounds").and_then(|v| v.as_array()) {
                        if ba.len() == 6 {
                            [
                                ba[0].as_i64().unwrap_or(0) as i32,
                                ba[1].as_i64().unwrap_or(0) as i32,
                                ba[2].as_i64().unwrap_or(0) as i32,
                                ba[3].as_i64().unwrap_or(0) as i32,
                                ba[4].as_i64().unwrap_or(0) as i32,
                                ba[5].as_i64().unwrap_or(0) as i32,
                            ]
                        } else {
                            return Err("bounds must be [x0,y0,z0,x1,y1,z1]".into());
                        }
                    } else if args.get("x0").is_some() && args.get("x1").is_some() {
                        [
                            args["x0"].as_i64().unwrap_or(0) as i32,
                            args.get("y0").and_then(|v| v.as_i64()).unwrap_or(64) as i32,
                            args.get("z0").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                            args["x1"].as_i64().unwrap_or(0) as i32,
                            args.get("y1").and_then(|v| v.as_i64()).unwrap_or(64) as i32,
                            args.get("z1").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                        ]
                    } else {
                        let w = wf.world.read();
                        w.occupied_bounds().ok_or("World is empty and no bounds were specified")?
                    };
                    let anchor = args.get("anchor").and_then(|v| v.as_array()).and_then(|a| {
                        if a.len() == 3 {
                            Some([
                                a[0].as_i64().unwrap_or(0) as i32,
                                a[1].as_i64().unwrap_or(0) as i32,
                                a[2].as_i64().unwrap_or(0) as i32,
                            ])
                        } else {
                            None
                        }
                    });
                    let params = crate::library::SaveAssetParams {
                        id: args.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()),
                        name: args
                            .get("name")
                            .or_else(|| args.get("id"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("unnamed_asset")
                            .to_string(),
                        category: args
                            .get("category")
                            .and_then(|v| v.as_str())
                            .unwrap_or("structure")
                            .to_string(),
                        tree_path: args.get("tree_path").and_then(|v| v.as_str()).map(|s| s.to_string()),
                        tags: parse_tags(args),
                        description: args.get("description").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        anchor,
                        facing: args.get("facing").and_then(|v| v.as_str()).map(|s| s.to_string()),
                        sockets: parse_sockets(args),
                        trim_air: args.get("trim_air").and_then(|v| v.as_bool()).unwrap_or(true),
                    };
                    // Lock-order safe (no ABBA deadlock with library->world paths) & disk I/O off world lock!
                    let (staging, staged_params) = {
                        let w = wf.world.read();
                        let mreg = state.mods.read();
                        crate::library::AssetLibrary::extract_staged_from_world(
                            &state.assets_dir,
                            &w,
                            bounds,
                            params,
                            Some(&mreg),
                        )?
                    };
                    let meta = {
                        let mut lib = state.library.write();
                        lib.persist_staged_world(&staging, staged_params)?
                    };
                    notify_library_updated(state);
                    Ok(text_ok(json!({
                        "ok": true,
                        "saved": meta.id,
                        "thumb_url": format!("/api/library/thumb/{}", meta.id),
                        "asset": meta,
                    })))
                }
                "import_file" | "import_pack" => {
                    let path_s = args
                        .get("path")
                        .and_then(|v| v.as_str())
                        .ok_or("Missing required 'path' for import_file/import_pack")?
                        .trim()
                        .to_string();
                    let lib_dir = state.library.read().library_dir.clone();
                    let resolved_path = crate::io_guard::resolve_user_path_for_mode(
                        state.allow_remote,
                        &[&lib_dir, &state.exports_dir, &state.workflows.projects_dir],
                        &path_s,
                        false,
                        true,
                        "library import",
                    )?;
                    let params = crate::library::SaveAssetParams {
                        id: args.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()),
                        name: args.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        category: args.get("category").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        tree_path: args.get("tree_path").and_then(|v| v.as_str()).map(|s| s.to_string()),
                        tags: parse_tags(args),
                        description: args.get("description").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        anchor: None,
                        facing: args.get("facing").and_then(|v| v.as_str()).map(|s| s.to_string()),
                        sockets: parse_sockets(args),
                        trim_air: args.get("trim_air").and_then(|v| v.as_bool()).unwrap_or(true),
                    };
                    let lib_arc = state.library.clone();
                    let mods_arc = state.mods.clone();
                    let imported = tokio::task::spawn_blocking(move || {
                        let mreg = mods_arc.read();
                        let mut lib = lib_arc.write();
                        lib.import_from_path(&resolved_path, params, Some(&mreg))
                    })
                    .await
                    .map_err(|e| format!("Library import worker failed: {}", e))??;
                    notify_library_updated(state);
                    Ok(text_ok(json!({
                        "ok": true,
                        "imported_count": imported.len(),
                        "assets": imported,
                    })))
                }
                "search" => {
                    let parse_i3 = |k: &str| -> Option<[i32; 3]> {
                        args.get(k).and_then(|v| v.as_array()).and_then(|a| {
                            if a.len() == 3 {
                                Some([
                                    a[0].as_i64().unwrap_or(0) as i32,
                                    a[1].as_i64().unwrap_or(0) as i32,
                                    a[2].as_i64().unwrap_or(0) as i32,
                                ])
                            } else {
                                None
                            }
                        })
                    };
                    let sem_q = args.get("semantic_query").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
                    let use_emb = args.get("use_embedding").and_then(|v| v.as_bool()).unwrap_or(false);
                    let raw_q = args.get("query").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
                    let lib = state.library.read();
                    let tp_arg = args.get("tree_path").and_then(|v| v.as_str());
                    let (resolved_tp, tp_corrected) = match tp_arg {
                        Some(raw) if !raw.trim().is_empty() => {
                            let (r, c) = lib.resolve_asset_tree_path(raw);
                            (Some(r), c)
                        }
                        Some(_) => (Some(String::new()), false),
                        None => (None, false),
                    };
                    let depth = args.get("depth").and_then(|v| v.as_u64()).unwrap_or(3) as usize;
                    let tree_toc = lib.build_asset_tree(resolved_tp.as_deref().unwrap_or(""), depth);
                    if let Some(emb_q) = sem_q.or(if use_emb { raw_q } else { None }) {
                        let all_meta: Vec<&crate::library::AssetMeta> = lib.index.values().collect();
                        let lim = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(20) as usize;
                        let hits = crate::vector_search::semantic_search_library_assets(
                            &all_meta,
                            emb_q,
                            lim,
                            Some(&state.assets_dir),
                            Some(&lib.library_dir),
                        );
                        let ranked: Vec<Value> = hits.into_iter().map(|(_, v)| v).collect();
                        return Ok(text_ok(json!({
                            "ok": true,
                            "mode": "library_hybrid_vector_search",
                            "query": emb_q,
                            "total_library": lib.index.len(),
                            "matched": ranked.len(),
                            "categories": lib.categories(),
                            "tree": tree_toc,
                            "results": ranked,
                        })));
                    }
                    let sq = crate::library::AssetSearchQuery {
                        query: raw_q.map(|s| s.to_string()),
                        category: args.get("category").and_then(|v| v.as_str()).map(|s| s.to_string()),
                        tree_path: resolved_tp.clone(),
                        tags: parse_tags(args),
                        max_size: parse_i3("max_size"),
                        min_size: parse_i3("min_size"),
                        vanilla_only: args.get("vanilla_only").and_then(|v| v.as_bool()).unwrap_or(false),
                        has_sockets: args.get("has_sockets").and_then(|v| v.as_bool()).unwrap_or(false),
                        socket_kind: args.get("socket_kind").and_then(|v| v.as_str()).map(|s| s.to_string()),
                        limit: args.get("limit").and_then(|v| v.as_u64()).unwrap_or(40) as usize,
                        offset: args.get("offset").and_then(|v| v.as_u64()).unwrap_or(0) as usize,
                    };
                    let items = lib.search(&sq);
                    if items.is_empty()
                        && let Some(q_str) = raw_q {
                            let all_meta: Vec<&crate::library::AssetMeta> = lib.index.values().collect();
                            let hits = crate::vector_search::semantic_search_library_assets(
                                &all_meta,
                                q_str,
                                sq.limit.min(20),
                                Some(&state.assets_dir),
                                Some(&lib.library_dir),
                            );
                            if !hits.is_empty() {
                                let ranked: Vec<Value> = hits.into_iter().map(|(_, v)| v).collect();
                                return Ok(text_ok(json!({
                                    "ok": true,
                                    "mode": "library_hybrid_vector_rescue",
                                    "query": q_str,
                                    "total_library": lib.index.len(),
                                    "matched": ranked.len(),
                                    "categories": lib.categories(),
                                    "tree": tree_toc,
                                    "results": ranked,
                                })));
                            }
                        }
                    let mut out_json = json!({
                        "ok": true,
                        "total_library": lib.index.len(),
                        "matched": items.len(),
                        "categories": lib.categories(),
                        "tree": tree_toc,
                        "assets": items,
                    });
                    if tp_corrected
                        && let Some(ref rtp) = resolved_tp {
                            out_json["resolved_path"] = json!(rtp);
                        }
                    Ok(text_ok(out_json))
                }
                "inspect" => {
                    let key = args
                        .get("id")
                        .or_else(|| args.get("name"))
                        .and_then(|v| v.as_str())
                        .ok_or("inspect requires 'id' or 'name'")?;
                    let lib = state.library.read();
                    let meta = lib
                        .get(key)
                        .cloned()
                        .ok_or_else(|| format!("Asset '{}' not found in library", key))?;
                    Ok(text_ok(json!({
                        "ok": true,
                        "thumb_url": format!("/api/library/thumb/{}", meta.id),
                        "asset": meta,
                    })))
                }
                "preview" => {
                    let lib = state.library.read();
                    let ids: Vec<String> = if let Some(arr) = args.get("ids").and_then(|v| v.as_array()) {
                        arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect()
                    } else if let Some(single) = args.get("id").or_else(|| args.get("name")).and_then(|v| v.as_str()) {
                        vec![single.to_string()]
                    } else {
                        let sq = crate::library::AssetSearchQuery {
                            query: args.get("query").and_then(|v| v.as_str()).map(|s| s.to_string()),
                            category: args.get("category").and_then(|v| v.as_str()).map(|s| s.to_string()),
                            tree_path: args.get("tree_path").and_then(|v| v.as_str()).map(|s| s.to_string()),
                            tags: parse_tags(args),
                            vanilla_only: args.get("vanilla_only").and_then(|v| v.as_bool()).unwrap_or(false),
                            has_sockets: args.get("has_sockets").and_then(|v| v.as_bool()).unwrap_or(false),
                            limit: args.get("limit").and_then(|v| v.as_u64()).unwrap_or(9).min(9) as usize,
                            ..Default::default()
                        };
                        lib.search(&sq).into_iter().map(|m| m.id).collect()
                    };
                    let (png_bytes, legend) = lib.render_contact_sheet(&ids)?;
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
                    Ok(json!({
                        "content": [
                            { "type": "image", "data": b64, "mimeType": "image/png" },
                            {
                                "type": "text",
                                "text": serde_json::to_string_pretty(&json!({
                                    "ok": true,
                                    "preview_count": legend.len(),
                                    "legend": legend,
                                })).unwrap_or_default()
                            }
                        ]
                    }))
                }
                "snap" => {
                    let key = args
                        .get("id")
                        .or_else(|| args.get("name"))
                        .and_then(|v| v.as_str())
                        .ok_or("snap requires 'id' or 'name'")?;
                    let tpos_a = args
                        .get("target_pos")
                        .and_then(|v| v.as_array())
                        .filter(|a| a.len() == 3)
                        .ok_or("snap requires target_pos: [x, y, z]")?;
                    let target_pos = [
                        tpos_a[0].as_i64().unwrap_or(0) as i32,
                        tpos_a[1].as_i64().unwrap_or(64) as i32,
                        tpos_a[2].as_i64().unwrap_or(0) as i32,
                    ];
                    let target_dir = args
                        .get("target_dir")
                        .and_then(|v| v.as_str())
                        .ok_or("snap requires target_dir ('north'|'south'|'east'|'west'|'up'|'down')")?;
                    let sock_name = args.get("socket_name").and_then(|v| v.as_str());
                    let sock_kind = args.get("socket_kind").and_then(|v| v.as_str());
                    let opts = parse_paste_opts(args);
                    let avail_ns = loaded_mod_ns(state);
                    let (rep, dirty, all_de, info) = {
                        let lib = state.library.read();
                        let mut w = wf.world.write();
                        check_agent_region_for_args(&w, args)?;
                        let (r, d) = lib.snap_asset_to_socket(
                            &mut w,
                            key,
                            crate::library::SnapSocketTarget {
                                pos: target_pos,
                                dir_raw: target_dir,
                                socket_name: sock_name,
                                socket_kind: sock_kind,
                            },
                            opts,
                            Some(&avail_ns),
                        )?;
                        (r, d, w.display_entities.clone(), w.info())
                    };
                    if !dirty.is_empty() {
                        broadcast_workflow_dirty(state, wf, dirty, &format!("接口拼接资产 {}", rep.asset_name));
                    }
                    if rep.display_entities_placed > 0 {
                        let _ = wf.tx_ws.send(WsEvent::Text(
                            json!({
                                "type": "display_entities_updated",
                                "world_id": wf.id,
                                "display_entities": all_de,
                                "info": info,
                            })
                            .to_string(),
                        ));
                    }
                    Ok(text_ok(serde_json::to_value(rep).unwrap()))
                }
                "scatter" => {
                    let asset_ids: Vec<String> = if let Some(arr) = args.get("assets").or_else(|| args.get("ids")).and_then(|v| v.as_array()) {
                        arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect()
                    } else if args.get("category").is_some() || args.get("tree_path").is_some() {
                        let lib = state.library.read();
                        lib.search(&crate::library::AssetSearchQuery {
                            category: args.get("category").and_then(|v| v.as_str()).map(|s| s.to_string()),
                            tree_path: args.get("tree_path").and_then(|v| v.as_str()).map(|s| s.to_string()),
                            tags: parse_tags(args),
                            limit: 32,
                            ..Default::default()
                        })
                        .into_iter()
                        .map(|m| m.id)
                        .collect()
                    } else if let Some(single) = args.get("id").or_else(|| args.get("name")).and_then(|v| v.as_str()) {
                        vec![single.to_string()]
                    } else {
                        Vec::new()
                    };
                    if asset_ids.is_empty() {
                        return Err("scatter requires 'assets' array (or 'category'/'id')".into());
                    }
                    let region = if args.get("x0").is_some() && args.get("x1").is_some() {
                        [
                            args["x0"].as_i64().unwrap_or(-32) as i32,
                            args.get("z0").and_then(|v| v.as_i64()).unwrap_or(-32) as i32,
                            args["x1"].as_i64().unwrap_or(32) as i32,
                            args.get("z1").and_then(|v| v.as_i64()).unwrap_or(32) as i32,
                        ]
                    } else {
                        let cx = args.get("cx").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                        let cz = args.get("cz").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                        let rx = args.get("rx").and_then(|v| v.as_i64()).unwrap_or(48) as i32;
                        let rz = args.get("rz").and_then(|v| v.as_i64()).unwrap_or(rx as i64) as i32;
                        [cx - rx, cz - rz, cx + rx, cz + rz]
                    };
                    let min_spacing = args.get("min_spacing").and_then(|v| v.as_i64()).unwrap_or(8) as i32;
                    let count = args.get("count").and_then(|v| v.as_u64()).unwrap_or(24) as usize;
                    let random_rotate = args.get("random_rotate").and_then(|v| v.as_bool()).unwrap_or(true);
                    let random_mirror = args.get("random_mirror").and_then(|v| v.as_bool()).unwrap_or(false);
                    let max_slope = args.get("max_slope").and_then(|v| v.as_i64()).unwrap_or(4) as i32;
                    let exclude_water = args.get("exclude_water").and_then(|v| v.as_bool()).unwrap_or(true);
                    let allowed_biomes: Vec<String> = args
                        .get("allowed_biomes")
                        .and_then(|v| v.as_array())
                        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                        .unwrap_or_default();
                    let seed = args.get("seed").and_then(|v| v.as_u64()).unwrap_or(42);
                    let opts = parse_paste_opts(args);
                    let avail_ns = loaded_mod_ns(state);

                    let (rep, dirty, all_de, info) = {
                        let lib = state.library.read();
                        let mut w = wf.world.write();
                        check_agent_region_for_args(&w, args)?;
                        let (r, d) = lib.scatter_assets_in_world(
                            &mut w,
                            &asset_ids,
                            &crate::library::ScatterAssetsOpts {
                                region,
                                min_spacing,
                                max_count: count,
                                random_rotate,
                                random_mirror,
                                max_slope,
                                exclude_water,
                                allowed_biomes: &allowed_biomes,
                                base_opts: &opts,
                                seed,
                            },
                            Some(&avail_ns),
                        )?;
                        (r, d, w.display_entities.clone(), w.info())
                    };
                    if !dirty.is_empty() {
                        broadcast_workflow_dirty(state, wf, dirty, "批量自然散布资产变体");
                    }
                    if rep.get("display_entities_placed").and_then(|v| v.as_u64()).unwrap_or(0) > 0 {
                        let _ = wf.tx_ws.send(WsEvent::Text(
                            json!({
                                "type": "display_entities_updated",
                                "world_id": wf.id,
                                "display_entities": all_de,
                                "info": info,
                            })
                            .to_string(),
                        ));
                    }
                    Ok(text_ok(rep))
                }
                "export_pack" => {
                    let pack_name = args
                        .get("pack_name")
                        .or_else(|| args.get("name"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("ouranix_assets");
                    let cat = args
                        .get("tree_path")
                        .or_else(|| args.get("category"))
                        .and_then(|v| v.as_str());
                    let ids_opt: Option<Vec<String>> = args
                        .get("ids")
                        .and_then(|v| v.as_array())
                        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect());
                    let (filename, path, cnt) = {
                        let lib = state.library.read();
                        lib.export_pack_zip(pack_name, cat, ids_opt.as_deref(), &state.exports_dir)?
                    };
                    Ok(text_ok(json!({
                        "ok": true,
                        "filename": filename,
                        "path": path.to_string_lossy(),
                        "download_url": format!("/api/download/{}", filename),
                        "asset_count": cnt,
                    })))
                }
                "delete_asset" => {
                    let key = args
                        .get("id")
                        .or_else(|| args.get("name"))
                        .and_then(|v| v.as_str())
                        .ok_or("delete_asset requires 'id' or 'name'")?;
                    let ok = state.library.write().delete(key)?;
                    if ok {
                        notify_library_updated(state);
                    }
                    Ok(text_ok(json!({ "ok": ok, "deleted": key })))
                }
        _ => unreachable!(),
    }
}
