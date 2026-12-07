use crate::mc_version::McVersion;
use crate::mcp::text_ok;
use crate::server::AppState;
use base64::Engine;
use serde_json::{Value, json};
use std::sync::Arc;

pub(super) async fn dispatch(
    state: Arc<AppState>,
    tool: &str,
    args: &Value,
    arg_world: Option<&str>,
) -> Result<Value, String> {
    let _ = arg_world;
    match tool {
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

                    let want_preview = args
                        .get("preview")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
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
                            crate::raycast::compose_block_states_contact_sheet(
                                &items, 45.0, 32.0, true,
                            )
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
            let non_full_only = args
                .get("non_full_only")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let exclude_gravity = args
                .get("exclude_gravity")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let emissive_only = args
                .get("emissive_only")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let transparent_only = args
                .get("transparent_only")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let sem_q = args
                .get("semantic_query")
                .and_then(|v| v.as_str())
                .map(|s| s.trim())
                .filter(|s| !s.is_empty());
            let use_emb = args
                .get("use_embedding")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);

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
                || matches!(
                    ns.map(|s| s.trim().to_lowercase()).as_deref(),
                    Some("minecraft") | Some("all")
                );

            let m = state.mods.read();
            if use_tree_engine {
                let eff_mc_ver: Option<McVersion> =
                    match args.get("mc_version").and_then(|v| v.as_str()) {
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
                        if matches!(
                            ns.map(|s| s.trim().to_lowercase()).as_deref(),
                            Some("minecraft")
                        ) {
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
                            res["family_cluster_summary"] =
                                crate::affordance::build_family_cluster_summary(&sample_refs);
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
                    && let Some(q_str) = q.map(|s| s.trim()).filter(|s| !s.is_empty())
                {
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
        _ => unreachable!(),
    }
}
