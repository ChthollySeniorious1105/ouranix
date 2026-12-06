use super::{loaded_mod_ns, parse_paste_opts, parse_remap};
use crate::mc_version::McVersion;
use crate::mcp::protocol::check_agent_region_for_args;
use crate::mcp::text_ok;
use crate::ops_geom;
use crate::projects::WorkflowEntry;
use crate::server::{broadcast_workflow_dirty, notify_library_updated, AppState, WsEvent};
use base64::Engine;
use serde_json::{json, Value};
use std::sync::Arc;

pub(super) fn handle(
    state: &Arc<AppState>,
    wf: &Arc<WorkflowEntry>,
    act: &str,
    args: &Value,
) -> Result<Value, String> {
    match act {
                "search_details" => {
                    let max_size = args
                        .get("max_size")
                        .and_then(|v| v.as_array())
                        .filter(|a| a.len() == 3)
                        .map(|a| [
                            a[0].as_i64().unwrap_or(99) as i32,
                            a[1].as_i64().unwrap_or(99) as i32,
                            a[2].as_i64().unwrap_or(99) as i32,
                        ]);
                    let lib_dir = state.library.read().library_dir.clone();
                    let all_recipes = crate::micro_details::all_detail_recipes_with_assets(
                        Some(&state.assets_dir),
                        &lib_dir,
                    );
                    let sem_q = args.get("semantic_query").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
                    let use_emb = args.get("use_embedding").and_then(|v| v.as_bool()).unwrap_or(false);
                    let raw_q = args.get("query").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
                    let want_preview = args.get("preview").and_then(|v| v.as_bool()).unwrap_or(false);
                    let lim = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(24) as usize;
                    let off = args.get("offset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                    let tp = args.get("tree_path").and_then(|v| v.as_str());
                    let sc = args.get("scale").and_then(|v| v.as_str());
                    let st = args.get("style").and_then(|v| v.as_str());
                    let mt = args.get("mount").and_then(|v| v.as_str());
                    let eff_mc_ver = match args.get("mc_version").and_then(|v| v.as_str()) {
                        Some(raw) => McVersion::parse(raw).ok(),
                        None => Some(wf.world.read().mc_version),
                    };

                    if let Some(emb_q) = sem_q.or(if use_emb { raw_q } else { None }) {
                        let (top_recs, mut rep) = crate::vector_search::semantic_search_details(
                            &all_recipes,
                            &crate::vector_search::SemanticDetailQuery {
                                query_text: emb_q,
                                tree_path: tp,
                                scale: sc,
                                style: st,
                                mount: mt,
                                max_size,
                                mc_version: eff_mc_ver,
                                limit: lim,
                            },
                            Some(&state.assets_dir),
                            Some(&lib_dir),
                        );
                        if args.get("induce_invariants").and_then(|v| v.as_bool()).unwrap_or(false) && top_recs.len() >= 2 {
                            let (_, study_rep) = crate::micro_details::study_detail_cluster(&top_recs, 5, emb_q);
                            rep["cluster_study"] = study_rep;
                        }
                        if want_preview && !top_recs.is_empty() {
                            let remap = parse_remap(args);
                            let mods_g = state.mods.read();
                            let (png_bytes, legend) = crate::micro_details::render_details_contact_sheet(
                                &top_recs,
                                &state.assets_dir,
                                Some(&*mods_g),
                                &remap,
                            )?;
                            let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
                            return Ok(json!({
                                "content": [
                                    { "type": "image", "data": b64, "mimeType": "image/png" },
                                    { "type": "text", "text": serde_json::to_string_pretty(&json!({ "legend": legend, "search": rep })).unwrap_or_default() }
                                ]
                            }));
                        }
                        return Ok(text_ok(rep));
                    }

                    let params = crate::micro_details::DetailSearchParams {
                        tree_path: tp.map(|s| s.to_string()),
                        depth: args.get("depth").and_then(|v| v.as_u64()).unwrap_or(2) as usize,
                        scale: sc.map(|s| s.to_string()),
                        style: st.map(|s| s.to_string()),
                        mount: mt.map(|s| s.to_string()),
                        query: raw_q.map(|s| s.to_string()),
                        max_size,
                        mc_version: eff_mc_ver,
                        limit: lim,
                        offset: off,
                    };
                    let mut res = crate::micro_details::search_detail_tree_over(&all_recipes, &params);
                    // Automatic zero-hit semantic vector rescue (built-in progressive relaxation avoids strict-filter deadlock!)
                    if res["total_matched"].as_u64().unwrap_or(0) == 0
                        && let Some(q_str) = raw_q {
                            let (_, vrep) = crate::vector_search::semantic_search_details(
                                &all_recipes,
                                &crate::vector_search::SemanticDetailQuery {
                                    query_text: q_str,
                                    tree_path: tp,
                                    scale: sc,
                                    style: st,
                                    mount: mt,
                                    max_size,
                                    mc_version: eff_mc_ver,
                                    limit: lim,
                                },
                                Some(&state.assets_dir),
                                Some(&lib_dir),
                            );
                            if vrep["total_matched"].as_u64().unwrap_or(0) > 0 {
                                res = vrep;
                            }
                        }
                    let want_induce = args.get("induce_invariants").and_then(|v| v.as_bool()).unwrap_or(false);
                    if want_induce {
                        let matched_ids: Vec<String> = res["details"]
                            .as_array()
                            .map(|a| a.iter().filter_map(|d| d["id"].as_str().map(|s| s.to_string())).collect())
                            .unwrap_or_default();
                        let pool_recs: Vec<crate::micro_details::MicroDetailRecipe> = matched_ids
                            .into_iter()
                            .filter_map(|rid| all_recipes.iter().find(|r| r.id == rid).cloned())
                            .collect();
                        if pool_recs.len() >= 2 {
                            let ctx = raw_q.or(tp).or(st).unwrap_or("search_details");
                            let (_, study_rep) = crate::micro_details::study_detail_cluster(&pool_recs, 5, ctx);
                            res["cluster_study"] = study_rep;
                        }
                    }
                    if want_preview {
                        let matched_ids: Vec<String> = res["details"]
                            .as_array()
                            .map(|a| a.iter().filter_map(|d| d["id"].as_str().map(|s| s.to_string())).collect())
                            .unwrap_or_default();
                        let top_recs: Vec<crate::micro_details::MicroDetailRecipe> = matched_ids
                            .into_iter()
                            .filter_map(|rid| all_recipes.iter().find(|r| r.id == rid).cloned())
                            .take(9)
                            .collect();
                        if !top_recs.is_empty() {
                            let remap = parse_remap(args);
                            let mods_g = state.mods.read();
                            let (png_bytes, legend) = crate::micro_details::render_details_contact_sheet(
                                &top_recs,
                                &state.assets_dir,
                                Some(&*mods_g),
                                &remap,
                            )?;
                            let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
                            return Ok(json!({
                                "content": [
                                    { "type": "image", "data": b64, "mimeType": "image/png" },
                                    { "type": "text", "text": serde_json::to_string_pretty(&json!({ "legend": legend, "search": res })).unwrap_or_default() }
                                ]
                            }));
                        }
                    }
                    Ok(text_ok(res))
                }
                "preview_details" => {
                    let lib_dir = state.library.read().library_dir.clone();
                    let all = crate::micro_details::all_detail_recipes_with_assets(
                        Some(&state.assets_dir),
                        &lib_dir,
                    );
                    let remap = parse_remap(args);
                    let sem_q = args.get("semantic_query").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
                    let mt = args.get("mount").and_then(|v| v.as_str());
                    let eff_mc_ver = match args.get("mc_version").and_then(|v| v.as_str()) {
                        Some(raw) => McVersion::parse(raw).ok(),
                        None => Some(wf.world.read().mc_version),
                    };
                    let chosen: Vec<crate::micro_details::MicroDetailRecipe> = if let Some(arr) = args.get("ids").and_then(|v| v.as_array()) {
                        let req_ids: Vec<String> = arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect();
                        req_ids
                            .into_iter()
                            .filter_map(|rid| all.iter().find(|r| r.id == rid).cloned())
                            .take(9)
                            .collect()
                    } else if let Some(single) = args.get("id").or_else(|| args.get("name")).and_then(|v| v.as_str()) {
                        all.into_iter().filter(|r| r.id == single).take(1).collect()
                    } else if let Some(sq) = sem_q {
                        crate::vector_search::semantic_search_details(
                            &all,
                            &crate::vector_search::SemanticDetailQuery {
                                query_text: sq,
                                tree_path: args.get("tree_path").and_then(|v| v.as_str()),
                                scale: args.get("scale").and_then(|v| v.as_str()),
                                style: args.get("style").and_then(|v| v.as_str()),
                                mount: mt,
                                max_size: None,
                                mc_version: eff_mc_ver,
                                limit: args.get("limit").and_then(|v| v.as_u64()).unwrap_or(9).min(9) as usize,
                            },
                            Some(&state.assets_dir),
                            Some(&lib_dir),
                        )
                        .0
                    } else {
                        let params = crate::micro_details::DetailSearchParams {
                            tree_path: args.get("tree_path").and_then(|v| v.as_str()).map(|s| s.to_string()),
                            depth: 2,
                            scale: args.get("scale").and_then(|v| v.as_str()).map(|s| s.to_string()),
                            style: args.get("style").and_then(|v| v.as_str()).map(|s| s.to_string()),
                            mount: mt.map(|s| s.to_string()),
                            query: args.get("query").and_then(|v| v.as_str()).map(|s| s.to_string()),
                            max_size: None,
                            mc_version: eff_mc_ver,
                            limit: args.get("limit").and_then(|v| v.as_u64()).unwrap_or(9).min(9) as usize,
                            offset: 0,
                        };
                        let res = crate::micro_details::search_detail_tree_over(&all, &params);
                        let matched_ids: Vec<String> = res["details"]
                            .as_array()
                            .map(|a| a.iter().filter_map(|d| d["id"].as_str().map(|s| s.to_string())).collect())
                            .unwrap_or_default();
                        if matched_ids.is_empty() {
                            all.into_iter().take(9).collect()
                        } else {
                            matched_ids
                                .into_iter()
                                .filter_map(|rid| all.iter().find(|r| r.id == rid).cloned())
                                .take(9)
                                .collect()
                        }
                    };
                    let mods_g = state.mods.read();
                    let (png_bytes, legend) = crate::micro_details::render_details_contact_sheet(
                        &chosen,
                        &state.assets_dir,
                        Some(&*mods_g),
                        &remap,
                    )?;
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
                    Ok(json!({
                        "content": [
                            { "type": "image", "data": b64, "mimeType": "image/png" },
                            {
                                "type": "text",
                                "text": serde_json::to_string_pretty(&json!({
                                    "ok": true,
                                    "preview_count": legend.len(),
                                    "palette_remap": remap,
                                    "legend": legend,
                                })).unwrap_or_default()
                            }
                        ]
                    }))
                }
                "place_detail" => {
                    let mut targets: Vec<(i32, i32, i32, i32)> = Vec::new();
                    if let Some(arr) = args.get("positions").and_then(|v| v.as_array()) {
                        for it in arr {
                            if let Some(a) = it.as_array()
                                && a.len() >= 3 {
                                    let ex_r = a.get(3).and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                                    targets.push((
                                        a[0].as_i64().unwrap_or(0) as i32,
                                        a[1].as_i64().unwrap_or(64) as i32,
                                        a[2].as_i64().unwrap_or(0) as i32,
                                        ex_r,
                                    ));
                                }
                        }
                    }
                    if targets.is_empty() {
                        targets.push((
                            args.get("x").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                            args.get("y").and_then(|v| v.as_i64()).unwrap_or(64) as i32,
                            args.get("z").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                            0,
                        ));
                    }

                    let (det_id, det_name, det_mount, voxels, size, anchor) = if let Some(varr) = args.get("voxels").and_then(|v| v.as_array()) {
                        let mut vx = Vec::new();
                        let (mut mx, mut my, mut mz) = (0i32, 0i32, 0i32);
                        for it in varr {
                            let x = it.get("x").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                            let y = it.get("y").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                            let z = it.get("z").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                            let b = it.get("block").and_then(|v| v.as_str()).unwrap_or("stone").to_string();
                            mx = mx.max(x);
                            my = my.max(y);
                            mz = mz.max(z);
                            vx.push(crate::micro_details::DetailVoxel { x, y, z, block: b });
                        }
                        let sz = [mx + 1, my + 1, mz + 1];
                        let id = args.get("id").and_then(|v| v.as_str()).unwrap_or("custom_detail").to_string();
                        let nm = args.get("name").and_then(|v| v.as_str()).unwrap_or(&id).to_string();
                        let mt = args.get("mount").and_then(|v| v.as_str()).unwrap_or("floor").to_string();
                        (id, nm, mt, vx, sz, [sz[0] / 2, 0, sz[2] / 2])
                    } else {
                        let key = args
                            .get("id")
                            .or_else(|| args.get("name"))
                            .and_then(|v| v.as_str())
                            .ok_or("place_detail requires 'id' (from search_details) or custom 'voxels'")?;
                        let lib_dir = state.library.read().library_dir.clone();
                        let rec = crate::micro_details::all_detail_recipes_with_assets(
                            Some(&state.assets_dir),
                            &lib_dir,
                        )
                            .into_iter()
                            .find(|r| r.id == key)
                            .ok_or_else(|| format!("Micro-detail '{}' not found (run action='search_details' to browse tree)", key))?;
                        let mt = args
                            .get("mount")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string())
                            .unwrap_or(rec.mount);
                        (rec.id, rec.name_zh, mt, rec.voxels, rec.size, rec.anchor)
                    };

                    let opts = crate::micro_details::PlaceDetailOptions {
                        rotate_y: args.get("rotate_y").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                        mirror_x: args.get("mirror_x").and_then(|v| v.as_bool()).unwrap_or(false),
                        mirror_z: args.get("mirror_z").and_then(|v| v.as_bool()).unwrap_or(false),
                        auto_ground: args.get("auto_ground").and_then(|v| v.as_bool()).unwrap_or(false),
                        mount: det_mount,
                        palette_remap: parse_remap(args),
                        auto_resolve: args.get("auto_resolve").and_then(|v| v.as_bool()).unwrap_or(false),
                    };

                    let (rep, dirty) = {
                        let mut w = wf.world.write();
                        check_agent_region_for_args(&w, args)?;
                        crate::micro_details::place_detail_voxels(
                            &mut w,
                            &crate::micro_details::DetailBlueprint {
                                id: &det_id,
                                name: &det_name,
                                voxels: &voxels,
                                size,
                                anchor,
                            },
                            &targets,
                            &opts,
                        )?
                    };
                    if !dirty.is_empty() {
                        broadcast_workflow_dirty(state, wf, dirty, &format!("放置微结构: {}", det_name));
                    }
                    Ok(text_ok(json!(rep)))
                }
                "assemble_detail" => {
                    let query = args.get("query").or_else(|| args.get("description")).and_then(|v| v.as_str()).unwrap_or("");
                    let scale = args.get("scale").and_then(|v| v.as_str()).unwrap_or("micro");
                    let color = args.get("color").and_then(|v| v.as_str());
                    let slots: Vec<String> = args
                        .get("slots")
                        .and_then(|v| v.as_array())
                        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                        .unwrap_or_default();
                    let count = args.get("count").and_then(|v| v.as_u64()).unwrap_or(4) as usize;
                    let seed = args.get("seed").and_then(|v| v.as_u64()).unwrap_or(42);
                    let want_preview = args.get("preview").and_then(|v| v.as_bool()).unwrap_or(false);
                    let remap = parse_remap(args);
                    let max_size = args
                        .get("max_size")
                        .and_then(|v| v.as_array())
                        .filter(|a| a.len() == 3)
                        .map(|a| [
                            a[0].as_i64().unwrap_or(99) as i32,
                            a[1].as_i64().unwrap_or(99) as i32,
                            a[2].as_i64().unwrap_or(99) as i32,
                        ]);
                    let wf_mc_ver = match args.get("mc_version").and_then(|v| v.as_str()) {
                        Some(raw) => McVersion::parse(raw).ok(),
                        None => Some(wf.world.read().mc_version),
                    };

                    let (lib_dir, user_lib_hits) = {
                        let lib_g = state.library.read();
                        let dir = lib_g.library_dir.clone();
                        let mut lib_recs: Vec<Value> = Vec::new();
                        if !query.trim().is_empty() {
                            let all_assets: Vec<&crate::library::AssetMeta> = lib_g.index.values().collect();
                            let sem_hits = crate::vector_search::semantic_search_library_assets(
                                &all_assets,
                                query,
                                3,
                                Some(&state.assets_dir),
                                Some(&dir),
                            );
                            for (sim, val) in sem_hits {
                                if sim >= 0.28 {
                                    lib_recs.push(val);
                                }
                            }
                        }
                        (dir, lib_recs)
                    };

                    // Item 6: Pre-synthesis recall over built-in recipes + user persistent library!
                    let mut builtin_recs: Vec<Value> = Vec::new();
                    if !query.trim().is_empty() {
                        let all_builtin = crate::micro_details::all_detail_recipes_with_assets(
                            Some(&state.assets_dir),
                            &lib_dir,
                        );
                        let (_top, rep) = crate::vector_search::semantic_search_details(
                            &all_builtin,
                            &crate::vector_search::SemanticDetailQuery {
                                query_text: query,
                                tree_path: None,
                                scale: None,
                                style: None,
                                mount: None,
                                max_size,
                                mc_version: wf_mc_ver,
                                limit: 3,
                            },
                            Some(&state.assets_dir),
                            Some(&lib_dir),
                        );
                        if let Some(arr) = rep.get("details").and_then(|v| v.as_array()) {
                            for item in arr {
                                if item.get("similarity").and_then(|v| v.as_f64()).unwrap_or(0.0) >= 0.28 {
                                    builtin_recs.push(item.clone());
                                }
                            }
                        }
                    }

                    let mods_g = state.mods.read();
                    let aff = crate::affordance::get_or_build_index(&mods_g, &state.assets_dir, &lib_dir);
                    let (candidates, mut meta) = crate::micro_details::assemble_detail_candidates(
                        &aff,
                        &crate::micro_details::AssembleDetailOpts {
                            query,
                            scale,
                            color_hint: color,
                            explicit_slots: &slots,
                            count,
                            seed,
                            mc_version: wf_mc_ver,
                            max_size,
                        },
                    );
                    if !builtin_recs.is_empty() || !user_lib_hits.is_empty() {
                        meta["recommended_existing"] = json!({
                            "builtin_recipes": builtin_recs,
                            "user_library_assets": user_lib_hits,
                            "hint": "Prefer stamping proven existing recipes/assets directly via `place_detail`/`paste` when they already fit your design!"
                        });
                    }
                    if want_preview && !candidates.is_empty() {
                        let (png_bytes, legend) = crate::micro_details::render_details_contact_sheet(
                            &candidates,
                            &state.assets_dir,
                            Some(&*mods_g),
                            &remap,
                        )?;
                        let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
                        Ok(json!({
                            "content": [
                                { "type": "image", "data": b64, "mimeType": "image/png" },
                                {
                                    "type": "text",
                                    "text": serde_json::to_string_pretty(&json!({
                                        "ok": true,
                                        "mode": "level2_reverse_slot_assembly",
                                        "legend": legend,
                                        "result": meta,
                                    })).unwrap_or_default()
                                }
                            ]
                        }))
                    } else {
                        Ok(text_ok(json!({
                            "ok": true,
                            "mode": "level2_reverse_slot_assembly",
                            "result": meta,
                            "tip": "Pass `preview=true` for a numbered GPU Contact Sheet PNG, or place any candidate via `action='place_detail'` with its `voxels` array!"
                        })))
                    }
                }
                "discover_combos" => {
                    let mode = args.get("mode").and_then(|v| v.as_str()).unwrap_or("vertical_stack");
                    let color = args.get("color").and_then(|v| v.as_str());
                    let count = args.get("count").and_then(|v| v.as_u64()).unwrap_or(6) as usize;
                    let seed = args.get("seed").and_then(|v| v.as_u64()).unwrap_or(42);
                    let want_preview = args.get("preview").and_then(|v| v.as_bool()).unwrap_or(false);
                    let remap = parse_remap(args);
                    let wf_mc_ver = match args.get("mc_version").and_then(|v| v.as_str()) {
                        Some(raw) => McVersion::parse(raw).ok(),
                        None => Some(wf.world.read().mc_version),
                    };

                    let lib_dir = state.library.read().library_dir.clone();
                    let mods_g = state.mods.read();
                    let aff = crate::affordance::get_or_build_index(&mods_g, &state.assets_dir, &lib_dir);
                    let combos = crate::micro_details::discover_constrained_combos(&aff, mode, color, count, seed, wf_mc_ver);
                    if want_preview && !combos.is_empty() {
                        let (png_bytes, legend) = crate::micro_details::render_details_contact_sheet(
                            &combos,
                            &state.assets_dir,
                            Some(&*mods_g),
                            &remap,
                        )?;
                        let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
                        Ok(json!({
                            "content": [
                                { "type": "image", "data": b64, "mimeType": "image/png" },
                                {
                                    "type": "text",
                                    "text": serde_json::to_string_pretty(&json!({
                                        "ok": true,
                                        "mode": "level2_constrained_discovery",
                                        "discovery_mode": mode,
                                        "legend": legend,
                                        "combos": combos,
                                    })).unwrap_or_default()
                                }
                            ]
                        }))
                    } else {
                        Ok(text_ok(json!({
                            "ok": true,
                            "mode": "level2_constrained_discovery",
                            "discovery_mode": mode,
                            "combos": combos,
                            "tip": "Pass `preview=true` to visually inspect all discovered sculpted non-full combos on a numbered Contact Sheet PNG, then place favorites via `action='place_detail'` or `action='save'` into `<root>/library/`!"
                        })))
                    }
                }
                "paste" => {
                    let force_lib = args.get("library").and_then(|v| v.as_bool()).unwrap_or(false)
                        || args.get("id").is_some();
                    let key = args
                        .get("id")
                        .or_else(|| args.get("name"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim();
                    let in_session_exists = if force_lib {
                        false
                    } else {
                        wf.world.read().templates.contains_key(key)
                    };
                    let in_lib_exists = !key.is_empty() && state.library.read().get(key).is_some();

                    if !in_session_exists && in_lib_exists {
                        let rot_deg = args.get("rotate_y").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                        let mut targets: Vec<(i32, i32, i32, i32)> = Vec::new();
                        if let Some(arr) = args.get("positions").and_then(|v| v.as_array()) {
                            for item in arr {
                                if let Some(a) = item.as_array() {
                                    if a.len() >= 3 {
                                        let r = if a.len() >= 4 {
                                            a[3].as_i64().unwrap_or(rot_deg as i64) as i32
                                        } else {
                                            rot_deg
                                        };
                                        targets.push((
                                            a[0].as_i64().unwrap_or(0) as i32,
                                            a[1].as_i64().unwrap_or(64) as i32,
                                            a[2].as_i64().unwrap_or(0) as i32,
                                            r,
                                        ));
                                    }
                                } else if let Some(obj) = item.as_object() {
                                    targets.push((
                                        obj.get("x").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                                        obj.get("y").and_then(|v| v.as_i64()).unwrap_or(64) as i32,
                                        obj.get("z").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                                        obj.get("rotate_y").and_then(|v| v.as_i64()).unwrap_or(rot_deg as i64) as i32,
                                    ));
                                }
                            }
                        }
                        if targets.is_empty() {
                            targets.push((
                                args.get("x").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                                args.get("y").and_then(|v| v.as_i64()).unwrap_or(64) as i32,
                                args.get("z").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                                rot_deg,
                            ));
                        }
                        let opts = parse_paste_opts(args);
                        let avail_ns = loaded_mod_ns(state);
                        let (rep, dirty, all_de, info) = {
                            let lib = state.library.read();
                            let mut w = wf.world.write();
                            check_agent_region_for_args(&w, args)?;
                            let (r, d) = lib.paste_asset_into_world(&mut w, key, &targets, &opts, Some(&avail_ns), None)?;
                            (r, d, w.display_entities.clone(), w.info())
                        };
                        if !dirty.is_empty() {
                            broadcast_workflow_dirty(state, wf, dirty, &format!("放置资产 {}", rep.asset_name));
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
                    } else {
                        let (rep, dirty) = {
                            let mut w = wf.world.write();
                            check_agent_region_for_args(&w, args)?;
                            ops_geom::op_template(&mut w, args)?
                        };
                        if !dirty.is_empty() {
                            broadcast_workflow_dirty(state, wf, dirty, "批量粘贴建筑模板");
                        }
                        Ok(text_ok(rep))
                    }
                }
                "delete" if args.get("library").and_then(|v| v.as_bool()).unwrap_or(false) => {
                    let key = args
                        .get("id")
                        .or_else(|| args.get("name"))
                        .and_then(|v| v.as_str())
                        .ok_or("delete requires 'id' or 'name'")?;
                    let ok = state.library.write().delete(key)?;
                    if ok {
                        notify_library_updated(state);
                    }
                    Ok(text_ok(json!({ "ok": ok, "deleted": key })))
                }
                "list" => {
                    let (mut rep, _) = {
                        let mut w = wf.world.write();
                        ops_geom::op_template(&mut w, args)?
                    };
                    let lib = state.library.read();
                    let lib_items = lib.list_all();
                    if let Some(obj) = rep.as_object_mut() {
                        obj.insert("library_count".into(), json!(lib_items.len()));
                        obj.insert("library_categories".into(), json!(lib.categories()));
                        obj.insert("library_assets".into(), json!(lib_items.into_iter().take(40).collect::<Vec<_>>()));
                    }
                    Ok(text_ok(rep))
                }
                _ => {
                    let (rep, dirty) = {
                        let mut w = wf.world.write();
                        ops_geom::op_template(&mut w, args)?
                    };
                    if !dirty.is_empty() {
                        broadcast_workflow_dirty(state, wf, dirty, "批量粘贴建筑模板");
                    }
                    Ok(text_ok(rep))
                }
    }
}
