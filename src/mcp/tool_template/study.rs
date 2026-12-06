use super::parse_remap;
use crate::mc_version::McVersion;
use crate::mcp::text_ok;
use crate::projects::WorkflowEntry;
use crate::server::AppState;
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
        _ => unreachable!(),
    }
}
