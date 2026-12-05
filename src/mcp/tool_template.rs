use crate::mc_version::McVersion;
use crate::ops_geom;
use crate::server::{broadcast_workflow_dirty, notify_library_updated, AppState, WsEvent};
use base64::Engine;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;
use super::protocol::check_agent_region_for_args;
use super::text_ok;

pub(super) async fn handle_template(
    state: Arc<AppState>,
    args: &Value,
    arg_world: Option<&str>,
    agent_id: Option<&str>,
) -> Result<Value, String> {
    let _ = agent_id;
            let wf = state.workflows.get_or_create(arg_world, None);
            let act = args
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("list")
                .trim()
                .to_lowercase();

            // Helper parsers for persistent 3D Asset Library options
            let parse_remap = |a: &Value| -> std::collections::HashMap<String, String> {
                let mut m = std::collections::HashMap::new();
                if let Some(obj) = a.get("palette_remap").and_then(|v| v.as_object()) {
                    for (k, v) in obj {
                        if let Some(vs) = v.as_str() {
                            m.insert(k.clone(), vs.to_string());
                        }
                    }
                }
                m
            };
            let parse_paste_opts = |a: &Value| -> crate::library::PasteAssetOptions {
                crate::library::PasteAssetOptions {
                    rotate_y: a.get("rotate_y").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                    mirror_x: a.get("mirror_x").and_then(|v| v.as_bool()).unwrap_or(false),
                    mirror_z: a.get("mirror_z").and_then(|v| v.as_bool()).unwrap_or(false),
                    use_anchor: a.get("use_anchor").and_then(|v| v.as_bool()).unwrap_or(true),
                    auto_ground: a.get("auto_ground").and_then(|v| v.as_bool()).unwrap_or(false),
                    skip_air: a.get("skip_air").and_then(|v| v.as_bool()).unwrap_or(true),
                    palette_remap: parse_remap(a),
                    foundation_block: a
                        .get("foundation_block")
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty()),
                    foundation_max_drop: a.get("foundation_max_drop").and_then(|v| v.as_i64()).unwrap_or(16) as i32,
                }
            };
            let loaded_mod_ns = || -> std::collections::HashSet<String> {
                let m = state.mods.read();
                m.mods.iter().flat_map(|md| md.namespaces.iter().cloned()).collect()
            };
            let parse_tags = |a: &Value| -> Vec<String> {
                if let Some(arr) = a.get("tags").and_then(|v| v.as_array()) {
                    arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect()
                } else if let Some(s) = a.get("tags").and_then(|v| v.as_str()) {
                    s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()
                } else {
                    Vec::new()
                }
            };
            let parse_sockets = |a: &Value| -> Vec<crate::library::AssetSocket> {
                a.get("sockets")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|it| {
                                let pos_a = it.get("pos")?.as_array()?;
                                if pos_a.len() < 3 {
                                    return None;
                                }
                                Some(crate::library::AssetSocket {
                                    name: it.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                                    pos: [
                                        pos_a[0].as_i64().unwrap_or(0) as i32,
                                        pos_a[1].as_i64().unwrap_or(0) as i32,
                                        pos_a[2].as_i64().unwrap_or(0) as i32,
                                    ],
                                    dir: it.get("dir").and_then(|v| v.as_str()).unwrap_or("north").to_string(),
                                    kind: it.get("kind").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            };

            match act.as_str() {
                "seed_starter_library" | "install_starter_pack" => {
                    let overwrite = args.get("overwrite").and_then(|v| v.as_bool()).unwrap_or(false);
                    let installed = {
                        let m = state.mods.read();
                        let mut lib = state.library.write();
                        lib.install_starter_seeds(Some(&m), overwrite)?
                    };
                    let ids: Vec<String> = installed.iter().map(|a| a.id.clone()).collect();
                    let paths: Vec<String> = installed.iter().map(|a| a.tree_path.clone()).collect();
                    Ok(text_ok(json!({
                        "ok": true,
                        "action": "seed_starter_library",
                        "installed_count": installed.len(),
                        "installed_ids": ids,
                        "tree_paths": paths
                    })))
                }
                "study_library_cluster" => {
                    let target_k = args
                        .get("count")
                        .or_else(|| args.get("limit"))
                        .and_then(|v| v.as_u64())
                        .unwrap_or(5) as usize;
                    let want_preview = args.get("preview").and_then(|v| v.as_bool()).unwrap_or(false);
                    let sq = crate::library::AssetSearchQuery {
                        query: args.get("query").or_else(|| args.get("semantic_query")).and_then(|v| v.as_str()).map(|s| s.to_string()),
                        category: args.get("category").and_then(|v| v.as_str()).map(|s| s.to_string()),
                        tree_path: args.get("tree_path").and_then(|v| v.as_str()).map(|s| s.to_string()),
                        tags: args
                            .get("tags")
                            .and_then(|v| v.as_array())
                            .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                            .unwrap_or_default(),
                        max_size: None,
                        min_size: None,
                        vanilla_only: args.get("vanilla_only").and_then(|v| v.as_bool()).unwrap_or(false),
                        has_sockets: args.get("has_sockets").and_then(|v| v.as_bool()).unwrap_or(false),
                        socket_kind: args.get("socket_kind").and_then(|v| v.as_str()).map(|s| s.to_string()),
                        limit: 64,
                        offset: 0,
                    };
                    let (ids, rep) = {
                        let lib = state.library.read();
                        lib.study_library_cluster(&sq, target_k)
                    };
                    if want_preview && !ids.is_empty() {
                        let lib = state.library.read();
                        let (png_bytes, legend) = lib.render_contact_sheet(&ids)?;
                        let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
                        return Ok(json!({
                            "content": [
                                { "type": "image", "data": b64, "mimeType": "image/png" },
                                { "type": "text", "text": serde_json::to_string_pretty(&json!({ "legend": legend, "study": rep })).unwrap_or_default() }
                            ]
                        }));
                    }
                    Ok(text_ok(rep))
                }
                "perturb_prompt" => {
                    let raw_prompt = args
                        .get("prompt")
                        .or_else(|| args.get("query"))
                        .or_else(|| args.get("semantic_query"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let mut cfg = state.prompt_perturb.read().clone();
                    if let Some(en) = args.get("perturb_prompt").and_then(|v| v.as_bool()) {
                        cfg.enabled = en;
                    }
                    if let Some(inten) = args.get("intensity").and_then(|v| v.as_f64()) {
                        cfg.intensity = (inten as f32).clamp(0.0, 1.0);
                    }
                    let seed_opt = args.get("seed").and_then(|v| v.as_u64());
                    let blank_opt = args.get("leave_blank_prob").and_then(|v| v.as_f64()).map(|v| v as f32);
                    let max_opt = args.get("max_slots").and_then(|v| v.as_u64()).map(|v| v as usize);
                    let res = crate::micro_details::perturb_prompt_chunks(
                        raw_prompt,
                        &cfg,
                        seed_opt,
                        blank_opt,
                        max_opt,
                    );
                    Ok(text_ok(res))
                }
                "study_cluster" | "induce_invariants" => {
                    let lib_dir = state.library.read().library_dir.clone();
                    let all_recipes = crate::micro_details::all_detail_recipes_with_assets(
                        Some(&state.assets_dir),
                        &lib_dir,
                    );
                    let target_k = args
                        .get("count")
                        .or_else(|| args.get("limit"))
                        .and_then(|v| v.as_u64())
                        .unwrap_or(5) as usize;
                    let want_preview = args.get("preview").and_then(|v| v.as_bool()).unwrap_or(false);
                    let prompt_opt = args.get("prompt").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
                    let sem_q = args.get("semantic_query").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
                    let raw_q = args.get("query").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
                    let tp = args.get("tree_path").and_then(|v| v.as_str());
                    let sc = args.get("scale").and_then(|v| v.as_str());
                    let st = args.get("style").and_then(|v| v.as_str());
                    let mt = args.get("mount").and_then(|v| v.as_str());
                    let used_seed = args
                        .get("seed")
                        .and_then(|v| v.as_u64())
                        .unwrap_or_else(crate::micro_details::next_entropy_seed);
                    let eff_mc_ver = match args.get("mc_version").and_then(|v| v.as_str()) {
                        Some(raw) => McVersion::parse(raw).ok(),
                        None => Some(wf.world.read().mc_version),
                    };

                    let mut pool: Vec<crate::micro_details::MicroDetailRecipe> = if let Some(q_str) = sem_q.or(prompt_opt) {
                        crate::vector_search::semantic_search_details(
                            &all_recipes,
                            &crate::vector_search::SemanticDetailQuery {
                                query_text: q_str,
                                tree_path: tp,
                                scale: sc,
                                style: st,
                                mount: mt,
                                max_size: None,
                                mc_version: eff_mc_ver,
                                limit: 48,
                            },
                            Some(&state.assets_dir),
                            Some(&lib_dir),
                        )
                        .0
                    } else {
                        let params = crate::micro_details::DetailSearchParams {
                            tree_path: tp.map(|s| s.to_string()),
                            depth: 3,
                            scale: sc.map(|s| s.to_string()),
                            style: st.map(|s| s.to_string()),
                            mount: mt.map(|s| s.to_string()),
                            query: raw_q.map(|s| s.to_string()),
                            max_size: None,
                            mc_version: eff_mc_ver,
                            limit: 48,
                            offset: 0,
                        };
                        let res = crate::micro_details::search_detail_tree_over(&all_recipes, &params);
                        let matched_ids: Vec<String> = res["details"]
                            .as_array()
                            .map(|a| a.iter().filter_map(|d| d["id"].as_str().map(|s| s.to_string())).collect())
                            .unwrap_or_default();
                        let mut recs: Vec<crate::micro_details::MicroDetailRecipe> = matched_ids
                            .into_iter()
                            .filter_map(|rid| all_recipes.iter().find(|r| r.id == rid).cloned())
                            .collect();
                        if recs.len() < 2
                            && let Some(q_str) = raw_q.or(st).or(tp).filter(|s| !s.is_empty()) {
                                recs = crate::vector_search::semantic_search_details(
                                    &all_recipes,
                                    &crate::vector_search::SemanticDetailQuery {
                                        query_text: q_str,
                                        tree_path: None,
                                        scale: sc,
                                        style: None,
                                        mount: mt,
                                        max_size: None,
                                        mc_version: eff_mc_ver,
                                        limit: 48,
                                    },
                                    Some(&state.assets_dir),
                                    Some(&lib_dir),
                                )
                                .0;
                            }
                        recs
                    };
                    if pool.is_empty() {
                        pool = all_recipes.iter().take(48).cloned().collect();
                    }

                    let ctx_label = prompt_opt
                        .or(sem_q)
                        .or(raw_q)
                        .or(tp)
                        .or(st)
                        .unwrap_or("general_architecture");
                    let (chosen_recs, mut study_rep) = crate::micro_details::study_detail_cluster_with_seed(
                        &pool,
                        target_k,
                        ctx_label,
                        Some(used_seed),
                    );

                    // v1.1.2 Default-ON zero-word-pool prompt chunk slot perturbation (override via `perturb_prompt=false` or Ouranix Studio slider)
                    let mut p_cfg = state.prompt_perturb.read().clone();
                    if let Some(en) = args.get("perturb_prompt").and_then(|v| v.as_bool()) {
                        p_cfg.enabled = en;
                    }
                    if let Some(inten) = args.get("intensity").and_then(|v| v.as_f64()) {
                        p_cfg.intensity = (inten as f32).clamp(0.0, 1.0);
                    }
                    let blank_opt = args.get("leave_blank_prob").and_then(|v| v.as_f64()).map(|v| v as f32);
                    let max_opt = args.get("max_slots").and_then(|v| v.as_u64()).map(|v| v as usize);
                    if let Some(p_str) = prompt_opt.or(sem_q).or(raw_q) {
                        let p_rep = crate::micro_details::perturb_prompt_chunks(
                            p_str,
                            &p_cfg,
                            Some(used_seed),
                            blank_opt,
                            max_opt,
                        );
                        if let Some(obj) = study_rep.as_object_mut() {
                            obj.insert("prompt_perturbation".into(), p_rep);
                        }
                    } else if let Some(obj) = study_rep.as_object_mut() {
                        obj.insert("prompt_perturbation_config".into(), p_cfg.to_json());
                    }

                    if want_preview && !chosen_recs.is_empty() {
                        let remap = parse_remap(args);
                        let mods_g = state.mods.read();
                        let (png_bytes, legend) = crate::micro_details::render_details_contact_sheet(
                            &chosen_recs,
                            &state.assets_dir,
                            Some(&*mods_g),
                            &remap,
                        )?;
                        let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
                        return Ok(json!({
                            "content": [
                                { "type": "image", "data": b64, "mimeType": "image/png" },
                                { "type": "text", "text": serde_json::to_string_pretty(&json!({ "legend": legend, "study": study_rep })).unwrap_or_default() }
                            ]
                        }));
                    }
                    Ok(text_ok(study_rep))
                }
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
                    notify_library_updated(&state);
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
                        lib.import_from_path(Path::new(&path_s), params, Some(&mreg))
                    })
                    .await
                    .map_err(|e| format!("Library import worker failed: {}", e))??;
                    notify_library_updated(&state);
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
                    let avail_ns = loaded_mod_ns();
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
                        broadcast_workflow_dirty(&state, &wf, dirty, &format!("接口拼接资产 {}", rep.asset_name));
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
                    let avail_ns = loaded_mod_ns();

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
                        broadcast_workflow_dirty(&state, &wf, dirty, "批量自然散布资产变体");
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
                        notify_library_updated(&state);
                    }
                    Ok(text_ok(json!({ "ok": ok, "deleted": key })))
                }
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
                        broadcast_workflow_dirty(&state, &wf, dirty, &format!("放置微结构: {}", det_name));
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
                        let avail_ns = loaded_mod_ns();
                        let (rep, dirty, all_de, info) = {
                            let lib = state.library.read();
                            let mut w = wf.world.write();
                            check_agent_region_for_args(&w, args)?;
                            let (r, d) = lib.paste_asset_into_world(&mut w, key, &targets, &opts, Some(&avail_ns), None)?;
                            (r, d, w.display_entities.clone(), w.info())
                        };
                        if !dirty.is_empty() {
                            broadcast_workflow_dirty(&state, &wf, dirty, &format!("放置资产 {}", rep.asset_name));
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
                            broadcast_workflow_dirty(&state, &wf, dirty, "批量粘贴建筑模板");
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
                        notify_library_updated(&state);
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
                        broadcast_workflow_dirty(&state, &wf, dirty, "批量粘贴建筑模板");
                    }
                    Ok(text_ok(rep))
                }
            }
}
