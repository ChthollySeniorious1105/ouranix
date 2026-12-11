use super::protocol::check_agent_region_for_args;
use super::text_ok;
use crate::mc_version::{McVersion, normalize_mod_loader};
use crate::ops;
use crate::ops_geom;
use crate::projects::{now_unix, sanitize_world_id};
use crate::server::{AppState, WsEvent, broadcast_workflow_dirty};
use base64::Engine;
use serde_json::{Value, json};
use std::sync::Arc;

pub(super) fn handles(tool: &str) -> bool {
    matches!(
        tool,
        "ouranix_list_worlds"
            | "ouranix_save_world"
            | "ouranix_load_world"
            | "ouranix_delete_world"
            | "ouranix_world_info"
            | "ouranix_new_world"
            | "ouranix_sculpt_terrain"
            | "ouranix_erode_terrain"
            | "ouranix_get_annotations"
            | "ouranix_resolve_annotation"
            | "ouranix_terrain_brush"
            | "ouranix_sculpt_curve"
            | "ouranix_build_rotated"
            | "ouranix_eval_sculpt"
            | "ouranix_set_biome"
            | "ouranix_resolve_world"
            | "ouranix_claim_region"
            | "ouranix_release_region"
            | "ouranix_list_regions"
            | "ouranix_sky_island"
            | "ouranix_fill_box"
            | "ouranix_set_blocks"
            | "ouranix_replace_blocks"
            | "ouranix_inspect_region"
            | "ouranix_set_block_entity"
            | "ouranix_build_structure"
            | "ouranix_build_blueprint"
            | "ouranix_scatter_forest"
            | "ouranix_query_surface"
            | "ouranix_undo"
            | "ouranix_redo"
            | "ouranix_fix"
    )
}

/// Offload heavy synchronous voxel computation and write locks onto Tokio's blocking pool
/// so concurrent requests never starve async network/WebSocket workers.
async fn run_blocking<T, F>(f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| format!("Blocking worker failed: {}", e))?
}

pub(super) async fn dispatch(
    state: Arc<AppState>,
    tool: &str,
    args: &Value,
    arg_world: Option<&str>,
    agent_id: Option<&str>,
) -> Result<Value, String> {
    match tool {
        "ouranix_list_worlds" => {
            let list = state.workflows.list_summaries();
            let active = state.workflows.active_id.read().clone();
            Ok(text_ok(json!({
                "active_id": active,
                "ouranix_url": format!("http://127.0.0.1:{}", state.port),
                "workflows": list
            })))
        }
        "ouranix_save_world" => {
            let meta = state.workflows.save_workflow(arg_world)?;
            Ok(text_ok(json!({ "ok": true, "saved": meta })))
        }
        "ouranix_load_world" => {
            let wid = arg_world
                .or_else(|| args.get("id").and_then(|v| v.as_str()))
                .or_else(|| args.get("name").and_then(|v| v.as_str()))
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .ok_or("Missing required 'world_id'")?;
            let (wf, dirty) = state.workflows.load_workflow(wid)?;
            let _ = state.workflows.set_active(&wf.id);
            state.capture_dedup.clear_world(&wf.id);
            state.weak_ledger.clear_world(&wf.id);
            let (info, rev, uid, parts_count) = {
                let w = wf.world.read();
                state.tcp_part_ledger.clear_world_parts(&wf.id, w.uid);
                let synced = state.tcp_part_ledger.sync_from_world(&wf.id, &w);
                (w.info(), w.revision, w.uid, w.parts.len().max(synced.len()))
            };
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({ "type": "world_reset", "world_id": wf.id, "info": info, "activity": "已加载保存快照" })
                    .to_string(),
            ));
            broadcast_workflow_dirty(&state, &wf, dirty, "已加载保存快照");
            Ok(text_ok(json!({
                "ok": true,
                "world_id": wf.id,
                "active_world_id": wf.id,
                "world_rev": rev,
                "world_uid": uid,
                "parts_count": parts_count,
                "world": info
            })))
        }
        "ouranix_delete_world" => {
            let wid = arg_world.ok_or("Missing required 'world_id'")?;
            state.workflows.delete_workflow(wid)?;
            state.tcp_part_ledger.clear_world(wid);
            state.weak_ledger.clear_world(wid);
            state.capture_dedup.clear_world(wid);
            Ok(text_ok(json!({ "ok": true, "deleted": wid })))
        }
        "ouranix_world_info" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let w = wf.world.read();
            let mut info = serde_json::to_value(w.info()).unwrap_or_else(|_| json!({}));
            info["world_id"] = json!(wf.id);
            info["ouranix_url"] = json!(format!("http://127.0.0.1:{}", state.port));
            info["gpu"] = serde_json::to_value(crate::gpu::gpu_status()).unwrap_or(Value::Null);
            let parts_summary: Vec<Value> = w
                .parts
                .values()
                .map(|p| {
                    json!({
                        "part_id": p.part_id,
                        "op": p.op,
                        "kind": p.kind,
                        "bounds": p.bounds,
                        "voxel_count": p.voxel_count,
                        "revision": p.revision
                    })
                })
                .collect();
            if !parts_summary.is_empty() {
                info["parts"] = Value::Array(parts_summary);
            }
            Ok(text_ok(info))
        }
        "ouranix_new_world" => {
            let name = args
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("Ouranix_Realm")
                .to_string();
            let min_y = args.get("min_y").and_then(|v| v.as_i64()).unwrap_or(-64) as i32;
            let max_y = args.get("max_y").and_then(|v| v.as_i64()).unwrap_or(1023) as i32;
            let activate = args
                .get("activate")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let mc_ver = match args.get("mc_version").and_then(|v| v.as_str()) {
                Some(vs) if !vs.trim().is_empty() => McVersion::parse(vs)?,
                _ => McVersion::V1_21_11,
            };
            let mod_loader = args
                .get("mod_loader")
                .and_then(|v| v.as_str())
                .map(normalize_mod_loader)
                .unwrap_or_else(|| "vanilla".to_string());
            let derived_id = arg_world
                .map(sanitize_world_id)
                .unwrap_or_else(|| sanitize_world_id(&name));

            let wf = state
                .workflows
                .get_or_create(Some(&derived_id), Some(&name));
            *wf.title.write() = name.clone();
            let (removed, info) = {
                let mut w = wf.world.write();
                let rem = w.reset(name.clone(), min_y, max_y);
                w.mc_version = mc_ver;
                w.palette.target_version = mc_ver;
                w.mod_loader = mod_loader;
                (rem, w.info())
            };
            state.tcp_part_ledger.clear_world(&wf.id);
            state.weak_ledger.clear_world(&wf.id);
            state.capture_dedup.clear_world(&wf.id);
            *wf.status.write() = "building".to_string();
            *wf.last_activity.write() = format!("新建 MC {} 世界 {}", mc_ver.as_str(), name);
            *wf.updated_at.write() = now_unix();
            if activate {
                let _ = state.workflows.set_active(&wf.id);
            } else {
                state.workflows.notify_list_changed();
            }
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({ "type": "world_reset", "world_id": wf.id, "removed": removed, "info": info, "activity": format!("新建 MC {} 世界 {}", mc_ver.as_str(), name) }).to_string(),
            ));
            let mut out = serde_json::to_value(info).unwrap_or_else(|_| json!({}));
            out["world_id"] = json!(wf.id);
            Ok(text_ok(out))
        }
        "ouranix_sculpt_terrain" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let wf_b = wf.clone();
            let args_b = args.clone();
            let tool_b = tool.to_string();
            let (dirty, prev_rev) = run_blocking(move || {
                let mut w = wf_b.world.write();
                let pr = w.revision;
                check_agent_region_for_args(&w, &args_b)?;
                super::contracts::validate_world_block_args(&w, &tool_b, &args_b)?;
                Ok((ops::op_sculpt_terrain(&mut w, &args_b), pr))
            })
            .await?;
            let n = dirty.len();
            broadcast_workflow_dirty(&state, &wf, dirty, "雕刻实时地形");
            let (info, diff) = {
                let w = wf.world.read();
                (w.info(), w.diff_summary_for_rev(prev_rev))
            };
            Ok(text_ok(
                json!({ "ok": true, "world_id": wf.id, "dirty_chunks": n, "diff_summary": diff, "world": info }),
            ))
        }
        "ouranix_erode_terrain" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let wf_b = wf.clone();
            let args_b = args.clone();
            let (rep, dirty) = run_blocking(move || {
                let mut w = wf_b.world.write();
                check_agent_region_for_args(&w, &args_b)?;
                ops_geom::op_erode_terrain(&mut w, &args_b)
            })
            .await?;
            if !dirty.is_empty() {
                broadcast_workflow_dirty(&state, &wf, dirty, "GPU 水力侵蚀地貌");
            }
            Ok(text_ok(rep))
        }
        "ouranix_get_annotations" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let inc_res = args
                .get("include_resolved")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let w = wf.world.read();
            let items: Vec<Value> = w
                .annotations
                .iter()
                .filter(|a| inc_res || !a.resolved)
                .map(|a| {
                    let bid = w.get_id(a.x, a.y, a.z);
                    let blk = w.palette.vis(bid).full_spec.clone();
                    let sy = w.surface_y(a.x, a.z, None);
                    let bounds = match (a.x1, a.y1, a.z1) {
                        (Some(x1), Some(y1), Some(z1)) => Some(json!([
                            a.x.min(x1),
                            a.y.min(y1),
                            a.z.min(z1),
                            a.x.max(x1),
                            a.y.max(y1),
                            a.z.max(z1)
                        ])),
                        _ => None,
                    };
                    json!({
                        "id": a.id,
                        "x": a.x, "y": a.y, "z": a.z,
                        "bounds": bounds,
                        "note": a.note,
                        "block_at_pin": blk,
                        "surface_y": sy,
                        "camera_pos": a.camera_pos,
                        "resolved": a.resolved,
                        "created_at": a.created_at
                    })
                })
                .collect();
            Ok(text_ok(
                json!({ "ok": true, "world_id": wf.id, "count": items.len(), "annotations": items }),
            ))
        }
        "ouranix_resolve_annotation" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let target_id = args.get("id").and_then(|v| v.as_str());
            let resolve_all = args
                .get("resolve_all")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let do_delete = args
                .get("delete")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let (changed, all) = {
                let mut w = wf.world.write();
                let mut cnt = 0usize;
                if do_delete {
                    let before = w.annotations.len();
                    if resolve_all {
                        w.annotations.clear();
                    } else if let Some(tid) = target_id {
                        w.annotations.retain(|a| a.id != tid);
                    }
                    cnt = before - w.annotations.len();
                } else {
                    for a in &mut w.annotations {
                        if (resolve_all || target_id == Some(a.id.as_str())) && !a.resolved {
                            a.resolved = true;
                            cnt += 1;
                        }
                    }
                }
                (cnt, w.annotations.clone())
            };
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({ "type": "annotations_updated", "world_id": wf.id, "annotations": all })
                    .to_string(),
            ));
            Ok(text_ok(
                json!({ "ok": true, "updated": changed, "remaining_unresolved": all.iter().filter(|a| !a.resolved).count() }),
            ))
        }
        "ouranix_terrain_brush" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let mode = args
                .get("mode")
                .and_then(|v| v.as_str())
                .unwrap_or("raise")
                .to_string();
            let wf_b = wf.clone();
            let args_b = args.clone();
            let dirty = run_blocking(move || {
                let mut w = wf_b.world.write();
                check_agent_region_for_args(&w, &args_b)?;
                ops_geom::op_terrain_brush(&mut w, &args_b)
            })
            .await?;
            let n = dirty.len();
            broadcast_workflow_dirty(&state, &wf, dirty, &format!("地形笔刷 {}", mode));
            Ok(text_ok(
                json!({ "ok": true, "world_id": wf.id, "mode": mode, "dirty_chunks": n }),
            ))
        }
        "ouranix_sculpt_curve" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let ct = args
                .get("curve_type")
                .and_then(|v| v.as_str())
                .unwrap_or("catmull_rom")
                .to_string();
            let wf_b = wf.clone();
            let args_b = args.clone();
            let tool_b = tool.to_string();
            let dirty = run_blocking(move || {
                let mut w = wf_b.world.write();
                check_agent_region_for_args(&w, &args_b)?;
                super::contracts::validate_world_block_args(&w, &tool_b, &args_b)?;
                ops_geom::op_sculpt_curve(&mut w, &args_b)
            })
            .await?;
            let n = dirty.len();
            broadcast_workflow_dirty(&state, &wf, dirty, &format!("参数曲线雕刻 {}", ct));
            Ok(text_ok(
                json!({ "ok": true, "world_id": wf.id, "curve_type": ct, "dirty_chunks": n }),
            ))
        }
        "ouranix_build_rotated" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let kind = args
                .get("kind")
                .and_then(|v| v.as_str())
                .unwrap_or("hollow_box")
                .to_string();
            let wf_b = wf.clone();
            let args_b = args.clone();
            let tool_b = tool.to_string();
            let kind_b = kind.clone();
            let ledger = state.tcp_part_ledger.clone();
            let dirty = run_blocking(move || {
                let mut w = wf_b.world.write();
                check_agent_region_for_args(&w, &args_b)?;
                super::contracts::validate_world_block_args(&w, &tool_b, &args_b)?;
                let d = ops_geom::op_build_rotated(&mut w, &args_b)?;
                if let Some(pid) = args_b
                    .get("part_id")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty())
                    && let Some(bounds) = w.last_tx_bounds
                {
                    ledger.record_part(
                        &wf_b.id,
                        w.uid,
                        crate::tcp_weak::PartRecordSpec {
                            explicit_id: Some(pid),
                            op: "build_rotated",
                            kind: &kind_b,
                            bounds,
                            blocks: w.last_tx_blocks,
                            revision: w.revision,
                        },
                    );
                }
                Ok(d)
            })
            .await?;
            let n = dirty.len();
            broadcast_workflow_dirty(&state, &wf, dirty, &format!("旋转构筑 {}", kind));
            Ok(text_ok(
                json!({ "ok": true, "world_id": wf.id, "kind": kind, "dirty_chunks": n }),
            ))
        }
        "ouranix_eval_sculpt" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let world_arc = wf.world.clone();
            let args_b = args.clone();
            let agent_owned = agent_id.map(|s| s.to_string());
            let (rep, dirty) = run_blocking(move || {
                ops_geom::op_eval_sculpt(&world_arc, &args_b, agent_owned.as_deref())
            })
            .await?;
            if !dirty.is_empty() {
                broadcast_workflow_dirty(&state, &wf, dirty, &format!("脚本雕刻 · {}", rep.label));
            }
            Ok(text_ok(
                serde_json::to_value(rep).map_err(|e| format!("Serialize report failed: {}", e))?,
            ))
        }
        "ouranix_set_biome" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let (rep, dirty) = {
                let mut w = wf.world.write();
                ops_geom::op_set_biome(&mut w, args)?
            };
            if !dirty.is_empty() {
                broadcast_workflow_dirty(&state, &wf, dirty, "绘制生物群系");
            }
            Ok(text_ok(rep))
        }
        "ouranix_resolve_world" => {
            let wf = state.workflows.get_or_create(arg_world, None);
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
            let auto_stairs = args
                .get("auto_stairs")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let auto_waterlog = args
                .get("auto_waterlog")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let auto_leaves = args
                .get("auto_leaves")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let auto_seal_roof = args
                .get("auto_seal_roof")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let auto_seal_seams = args
                .get("auto_seal_seams")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let seal_block = args
                .get("seal_block")
                .and_then(|v| v.as_str())
                .unwrap_or("dark_oak_planks")
                .to_string();
            let wf_b = wf.clone();
            let args_b = args.clone();
            let tool_b = tool.to_string();
            let (rep, dirty) = run_blocking(move || {
                let mut w = wf_b.world.write();
                super::contracts::validate_world_block_args(&w, &tool_b, &args_b)?;
                Ok(crate::resolve::resolve_world_v1010(
                    &mut w,
                    &crate::resolve::ResolveOpts {
                        bounds,
                        auto_stairs,
                        auto_waterlog,
                        auto_leaves,
                        auto_seal_roof,
                        auto_seal_seams,
                        seal_block: &seal_block,
                    },
                ))
            })
            .await?;
            if !dirty.is_empty() {
                broadcast_workflow_dirty(&state, &wf, dirty, "校正方块连接与含水状态");
            }
            Ok(text_ok(
                serde_json::to_value(rep).map_err(|e| format!("Serialize report failed: {}", e))?,
            ))
        }
        "ouranix_claim_region" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let (lock, all_locks) = {
                let mut w = wf.world.write();
                let l = ops_geom::claim_region(&mut w, args, now_unix())?;
                let all: Vec<_> = w.region_locks.values().cloned().collect();
                (l, all)
            };
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({ "type": "regions_updated", "world_id": wf.id, "regions": all_locks })
                    .to_string(),
            ));
            Ok(text_ok(json!({ "ok": true, "region": lock })))
        }
        "ouranix_release_region" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let rid = args.get("region_id").and_then(|v| v.as_str());
            let (removed, all_locks) = {
                let mut w = wf.world.write();
                let mut cnt = 0usize;
                if let Some(id) = rid {
                    if w.region_locks.remove(id).is_some() {
                        cnt += 1;
                    }
                } else if let Some(ag) = agent_id {
                    let before = w.region_locks.len();
                    w.region_locks.retain(|_, v| v.agent_id != ag);
                    cnt = before - w.region_locks.len();
                }
                let all: Vec<_> = w.region_locks.values().cloned().collect();
                (cnt, all)
            };
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({ "type": "regions_updated", "world_id": wf.id, "regions": all_locks })
                    .to_string(),
            ));
            Ok(text_ok(
                json!({ "ok": true, "released": removed, "remaining": all_locks.len() }),
            ))
        }
        "ouranix_list_regions" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let locks: Vec<_> = wf.world.read().region_locks.values().cloned().collect();
            Ok(text_ok(json!({ "world_id": wf.id, "regions": locks })))
        }
        "ouranix_sky_island" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let wf_b = wf.clone();
            let args_b = args.clone();
            let tool_b = tool.to_string();
            let (dirty, prev_rev) = run_blocking(move || {
                let mut w = wf_b.world.write();
                let pr = w.revision;
                check_agent_region_for_args(&w, &args_b)?;
                super::contracts::validate_world_block_args(&w, &tool_b, &args_b)?;
                Ok((ops::op_sky_island(&mut w, &args_b), pr))
            })
            .await?;
            let n = dirty.len();
            broadcast_workflow_dirty(&state, &wf, dirty, "雕刻浮空悬崖岛");
            let (info, diff) = {
                let w = wf.world.read();
                (w.info(), w.diff_summary_for_rev(prev_rev))
            };
            Ok(text_ok(
                json!({ "ok": true, "world_id": wf.id, "dirty_chunks": n, "diff_summary": diff, "world": info }),
            ))
        }
        "ouranix_fill_box" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let (dirty, prev_rev) = {
                let mut w = wf.world.write();
                let pr = w.revision;
                check_agent_region_for_args(&w, args)?;
                let d = ops::op_fill_box(&mut w, args)?;
                if let Some(pid) = args
                    .get("part_id")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty())
                    && let Some(bounds) = w.last_tx_bounds
                {
                    state.tcp_part_ledger.record_part(
                        &wf.id,
                        w.uid,
                        crate::tcp_weak::PartRecordSpec {
                            explicit_id: Some(pid),
                            op: "fill_box",
                            kind: "",
                            bounds,
                            blocks: w.last_tx_blocks,
                            revision: w.revision,
                        },
                    );
                }
                (d, pr)
            };
            let n = dirty.len();
            let diff = wf.world.read().diff_summary_for_rev(prev_rev);
            broadcast_workflow_dirty(&state, &wf, dirty, "区域体块编辑");
            Ok(text_ok(
                json!({ "ok": true, "world_id": wf.id, "dirty_chunks": n, "diff_summary": diff }),
            ))
        }
        "ouranix_set_blocks" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let ((dirty, sv_stats), prev_rev) = {
                let mut w = wf.world.write();
                let pr = w.revision;
                check_agent_region_for_args(&w, args)?;
                super::contracts::validate_world_block_args(&w, tool, args)?;
                (ops::op_set_blocks_with_stats(&mut w, args), pr)
            };
            let n = dirty.len();
            let diff = wf.world.read().diff_summary_for_rev(prev_rev);
            broadcast_workflow_dirty(
                &state,
                &wf,
                dirty,
                if sv_stats.is_some() {
                    "子体素高精度编译"
                } else {
                    "精雕方块细节"
                },
            );
            let mut out =
                json!({ "ok": true, "world_id": wf.id, "dirty_chunks": n, "diff_summary": diff });
            if let Some(st) = sv_stats {
                out["subvoxel_stats"] = serde_json::to_value(st).unwrap_or(Value::Null);
            }
            Ok(text_ok(out))
        }
        "ouranix_replace_blocks" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let wf_b = wf.clone();
            let args_b = args.clone();
            let ((mut rep, dirty), prev_rev) = run_blocking(move || {
                let mut w = wf_b.world.write();
                let pr = w.revision;
                check_agent_region_for_args(&w, &args_b)?;
                Ok((ops_geom::op_replace_blocks(&mut w, &args_b)?, pr))
            })
            .await?;
            if let Some(obj) = rep.as_object_mut()
                && let Some(diff) = wf.world.read().diff_summary_for_rev(prev_rev)
            {
                obj.insert(
                    "diff_summary".into(),
                    serde_json::to_value(diff).unwrap_or(Value::Null),
                );
            }
            if !dirty.is_empty() {
                broadcast_workflow_dirty(&state, &wf, dirty, "材质替换与做旧");
            }
            Ok(text_ok(rep))
        }
        "ouranix_inspect_region" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let mode_lc = args
                .get("mode")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            if mode_lc == "audit_craft" {
                let include_preview = args
                    .get("include_preview")
                    .or_else(|| args.get("see"))
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let preview_mode = args
                    .get("preview_mode")
                    .or_else(|| args.get("see_mode"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("vanilla")
                    .to_string();
                let preview_preset = args
                    .get("preview_preset")
                    .or_else(|| args.get("see_preset"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("front_right")
                    .to_string();
                let preview_w = args
                    .get("preview_width")
                    .or_else(|| args.get("width"))
                    .and_then(|v| v.as_u64())
                    .unwrap_or(640)
                    .clamp(240, 1280) as u32;
                let preview_h = args
                    .get("preview_height")
                    .or_else(|| args.get("height"))
                    .and_then(|v| v.as_u64())
                    .unwrap_or(360)
                    .clamp(160, 720) as u32;
                let active_wid = state.workflows.active_id.read().clone();
                let wf_b = wf.clone();
                let state_b = state.clone();
                let args_b = args.clone();
                let (mut rep, png_opt) = run_blocking(move || {
                    let (snap, parts, uid, rev, parts_count) = {
                        let w = wf_b.world.read();
                        let p = state_b.tcp_part_ledger.sync_from_world(&wf_b.id, &w);
                        let pcnt = w.parts.len().max(p.len());
                        (w.clone_for_studio(false), p, w.uid, w.revision, pcnt)
                    };
                    let mut audit_rep = crate::weak_mode::run_craft_audit(&snap, &args_b)?;
                    audit_rep["world_id"] = json!(wf_b.id);
                    audit_rep["active_world_id"] = json!(active_wid);
                    audit_rep["world_rev"] = json!(rev);
                    audit_rep["world_uid"] = json!(uid);
                    audit_rep["parts_count"] = json!(parts_count);
                    audit_rep["snapshot_consistent"] = json!(true);
                    if !include_preview {
                        return Ok((audit_rep, None));
                    }
                    let mut dummy_hash = None;
                    let pv_meta = crate::tcp_weak::render_tcp_see_from_snapshot(
                        &state_b,
                        &wf_b.id,
                        &snap,
                        &parts,
                        crate::tcp_weak::TcpSeeReq {
                            mode: &preview_mode,
                            preset: &preview_preset,
                            size: [preview_w, preview_h],
                            force: true,
                        },
                        &mut dummy_hash,
                    )?;
                    let png_bytes = pv_meta
                        .get("path")
                        .and_then(|v| v.as_str())
                        .and_then(|p| std::fs::read(p).ok());
                    audit_rep["preview"] = pv_meta;
                    Ok((audit_rep, png_bytes))
                })
                .await?;
                if let Some(png_bytes) = png_opt {
                    use base64::Engine;
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
                    rep["snapshot_consistent"] = json!(true);
                    return Ok(json!({
                        "content": [
                            { "type": "image", "data": b64, "mimeType": "image/png" },
                            { "type": "text", "text": serde_json::to_string_pretty(&rep).unwrap_or_default() }
                        ]
                    }));
                }
                return Ok(text_ok(rep));
            }
            if mode_lc == "appeal_audit" {
                let action = args
                    .get("action")
                    .and_then(|v| v.as_str())
                    .unwrap_or("request")
                    .trim()
                    .to_ascii_lowercase();
                match action.as_str() {
                    "request" | "submit" => {
                        let rep = crate::decisions::run_request_audit_appeal(
                            state.clone(),
                            arg_world,
                            args,
                        )
                        .await?;
                        return Ok(text_ok(rep));
                    }
                    "await" | "wait" => {
                        let dec_id = args
                            .get("decision_id")
                            .and_then(|v| v.as_str())
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .ok_or("appeal_audit(action='await') requires 'decision_id'")?;
                        let timeout_ms = args
                            .get("timeout_sec")
                            .and_then(|v| v.as_u64())
                            .map(|s| s.saturating_mul(1000))
                            .or_else(|| args.get("timeout_ms").and_then(|v| v.as_u64()))
                            .unwrap_or(60_000)
                            .clamp(200, 120_000);
                        let rec = state
                            .workflows
                            .decisions
                            .await_decision(dec_id, timeout_ms)
                            .await
                            .ok_or_else(|| {
                                format!("Audit appeal decision '{}' not found", dec_id)
                            })?;
                        let approval_token = rec
                            .audit_after
                            .as_ref()
                            .and_then(|a| a.get("approval_token"))
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string());
                        return Ok(text_ok(json!({
                            "ok": true,
                            "mode": "appeal_audit",
                            "action": "await",
                            "decision_id": rec.id,
                            "status": rec.status,
                            "approval_token": approval_token,
                            "decision": rec.compact_json(state.port),
                        })));
                    }
                    "resolve" | "approve" | "reject" => {
                        let resp = crate::decisions::run_resolve_audit_appeal(
                            state.clone(),
                            arg_world,
                            args,
                            action.as_str(),
                        )
                        .await?;
                        return Ok(text_ok(resp));
                    }
                    "status" => {
                        let w = wf.world.read();
                        let active = w
                            .audit_waiver
                            .as_ref()
                            .filter(|aw| aw.world_revision == w.revision)
                            .cloned();
                        let expired = w
                            .audit_waiver
                            .as_ref()
                            .is_some_and(|aw| aw.world_revision != w.revision);
                        let pending_view = w
                            .pending_audit_appeal
                            .as_ref()
                            .filter(|p| !p.token_consumed);
                        return Ok(text_ok(json!({
                            "ok": true,
                            "mode": "appeal_audit",
                            "action": "status",
                            "world_id": wf.id,
                            "world_revision": w.revision,
                            "waiver_active": active.is_some(),
                            "waiver_expired": expired,
                            "audit_waiver": active,
                            "studio_token_issued": pending_view
                                .map(|p| p.approval_token.is_some())
                                .unwrap_or(false),
                            "pending_audit_appeal": pending_view,
                        })));
                    }
                    "clear" => {
                        let mut w = wf.world.write();
                        w.audit_waiver = None;
                        w.pending_audit_appeal = None;
                        return Ok(text_ok(json!({
                            "ok": true,
                            "mode": "appeal_audit",
                            "action": "clear",
                            "world_id": wf.id,
                            "world_revision": w.revision,
                        })));
                    }
                    other => {
                        return Err(format!(
                            "Unknown appeal_audit action '{}'; expected 'request' | 'await' | 'resolve' | 'status' | 'clear'",
                            other
                        ));
                    }
                }
            }
            if mode_lc == "set_intent" {
                let intent_val = args.get("intent").unwrap_or(args);
                let ledger: crate::craft_eval::IntentLedger =
                    serde_json::from_value(intent_val.clone())
                        .map_err(|e| format!("Invalid intent ledger payload: {}", e))?;
                let out = {
                    let mut w = wf.world.write();
                    if ledger.is_empty()
                        && args.get("clear").and_then(|v| v.as_bool()).unwrap_or(false)
                    {
                        w.intent_ledger = None;
                    } else {
                        w.intent_ledger = Some(ledger.clone());
                    }
                    json!({
                        "ok": true,
                        "mode": "set_intent",
                        "intent_ledger": w.intent_ledger,
                    })
                };
                return Ok(text_ok(out));
            }
            if mode_lc == "get_intent" {
                let out = {
                    let w = wf.world.read();
                    json!({
                        "ok": true,
                        "mode": "get_intent",
                        "intent_ledger": w.intent_ledger,
                    })
                };
                return Ok(text_ok(out));
            }
            if mode_lc == "set_refspec" {
                let patch = args.get("refspec").unwrap_or(args);
                let clear = args.get("clear").and_then(|v| v.as_bool()).unwrap_or(false)
                    || patch
                        .get("clear")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                if clear {
                    {
                        let mut w = wf.world.write();
                        w.refspec = None;
                    }
                    let rs_p =
                        crate::refspec::refspec_disk_path(&state.workflows.projects_dir, &wf.id);
                    let _ = std::fs::remove_file(&rs_p);
                    return Ok(text_ok(json!({
                        "ok": true,
                        "mode": "set_refspec",
                        "cleared": true,
                        "world_id": wf.id,
                        "refspec": Value::Null,
                    })));
                }
                let lib_dir = state.library.read().library_dir.clone();
                let resolve_ref = |raw: &str| {
                    crate::io_guard::resolve_user_path_for_mode(
                        state.allow_remote,
                        &[&state.exports_dir, &state.workflows.projects_dir, &lib_dir],
                        raw,
                        false,
                        true,
                        "refspec reference_image",
                    )
                };
                let updated = {
                    let mut w = wf.world.write();
                    let mut spec = w
                        .refspec
                        .clone()
                        .unwrap_or_else(|| crate::refspec::RefSpec {
                            world_id: wf.id.clone(),
                            ..Default::default()
                        });
                    if spec.world_id.is_empty() {
                        spec.world_id = wf.id.clone();
                    }
                    spec.apply_patch(patch, resolve_ref)?;
                    w.refspec = Some(spec.clone());
                    spec
                };
                let rs_path = crate::refspec::save_refspec_to_project(
                    &state.workflows.projects_dir,
                    &wf.id,
                    &updated,
                )?;
                return Ok(text_ok(json!({
                    "ok": true,
                    "mode": "set_refspec",
                    "world_id": wf.id,
                    "refspec_path": rs_path.to_string_lossy(),
                    "refspec_sha256": updated.refspec_sha256,
                    "missing_fields": updated.missing_required_fields(),
                    "refspec": updated,
                })));
            }
            if mode_lc == "get_refspec" {
                let spec_opt = wf.world.read().refspec.clone();
                let rs_path =
                    crate::refspec::refspec_disk_path(&state.workflows.projects_dir, &wf.id);
                return Ok(text_ok(json!({
                    "ok": true,
                    "mode": "get_refspec",
                    "world_id": wf.id,
                    "refspec_path": rs_path.to_string_lossy(),
                    "refspec_exists_on_disk": rs_path.is_file(),
                    "refspec_sha256": spec_opt.as_ref().map(|s| s.refspec_sha256.clone()),
                    "refspec": spec_opt,
                })));
            }
            if mode_lc == "compare_variants" {
                let rep = {
                    let w = wf.world.read();
                    crate::craft_eval::compare_saved_variants(&w, args)?
                };
                return Ok(text_ok(rep));
            }
            if mode_lc == "material_list" {
                let bounds_opt = args.get("bounds").and_then(|v| v.as_array()).and_then(|a| {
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
                let rep = {
                    let w = wf.world.read();
                    crate::export_glb::compute_material_list(&w, bounds_opt)
                };
                return Ok(text_ok(
                    serde_json::to_value(rep)
                        .map_err(|e| format!("Serialize material_list failed: {}", e))?,
                ));
            }
            let wf_b = wf.clone();
            let args_b = args.clone();
            let (rep, dirty) = run_blocking(move || {
                let mut w = wf_b.world.write();
                ops_geom::op_inspect_region(&mut w, &args_b)
            })
            .await?;
            if !dirty.is_empty() {
                broadcast_workflow_dirty(&state, &wf, dirty, "清理浮空碎片");
            }
            Ok(text_ok(rep))
        }
        "ouranix_set_block_entity" => {
            // Action 1: List all saved/registered custom heads (zero hardcoded presets!) + 2-layer craft guide
            if args
                .get("action")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().eq_ignore_ascii_case("list_heads"))
                .unwrap_or(false)
            {
                let saved: Vec<Value> = {
                    let m = state.mods.read();
                    m.custom_heads
                        .values()
                        .map(|rh| {
                            json!({
                                "id": rh.def.id,
                                "name": rh.def.name,
                                "category": rh.def.category,
                                "material": rh.def.material,
                                "emissive": rh.def.emissive,
                                "has_3d_hat": rh.hat_tiles.is_some(),
                                "avg_rgb": rh.def.avg_rgb,
                                "skin_png_path": rh.def.skin_png_path,
                            })
                        })
                        .collect()
                };
                return Ok(text_ok(json!({
                    "ok": true,
                    "strict_opt_in_policy": "NEVER use custom player heads as architectural decor unless the user explicitly permits or requests custom heads!",
                    "registered_custom_heads_count": saved.len(),
                    "registered_custom_heads": saved,
                    "craft_guide": "No hardcoded presets — paint bespoke 2-layer minecraft-heads style pixel art with `head_id`, `material` ('fur'|'wood'|'metal'|'ceramic'|'stone'|'glass'|'fabric'|'emissive'), `shading` ('craft' default), 3-5 hue-shifted tones in `palette`, inner recessed `faces`, AND solid extruded 3D `hat_faces` (for raised ears/frames/rims/bezels/tufts/straps), OR import 64×64 skin PNG / HeadDB `texture_hash` / `texture_value`! Pass `preview: true` to inspect a crisp 320×320 3D render immediately."
                })));
            }

            let is_head_entry = |v: &Value| -> bool {
                let k = v
                    .get("kind")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_lowercase();
                if matches!(
                    k.as_str(),
                    "player_head" | "player_wall_head" | "custom_head" | "skull" | "head"
                ) {
                    return true;
                }
                if let Some(b) = v.get("block").and_then(|x| x.as_str()) {
                    let bl = b.to_lowercase();
                    if bl.contains("player_head") || bl.contains("player_wall_head") {
                        return true;
                    }
                }
                v.get("faces").is_some()
                    || v.get("hat_faces").is_some()
                    || v.get("pixels").is_some()
                    || v.get("preset").is_some()
                    || v.get("head_preset").is_some()
                    || v.get("head_id").is_some()
                    || v.get("skin_png_base64").is_some()
                    || v.get("skin_png_path").is_some()
                    || v.get("texture_hash").is_some()
                    || v.get("texture_value").is_some()
                    || v.get("texture_url").is_some()
                    || v.get("player_name").is_some()
            };

            let has_paint_payload = |v: &Value| -> bool {
                v.get("faces").is_some()
                    || v.get("hat_faces").is_some()
                    || v.get("pixels").is_some()
                    || v.get("preset").is_some()
                    || v.get("head_preset").is_some()
                    || v.get("skin_png_base64").is_some()
                    || v.get("skin_png_path").is_some()
                    || v.get("texture_hash").is_some()
                    || v.get("texture_value").is_some()
                    || v.get("texture_url").is_some()
            };

            let raw_entries: Vec<&Value> = if let Some(arr) =
                args.get("entries").and_then(|v| v.as_array())
            {
                if arr.is_empty() {
                    return Err("ouranix_set_block_entity 'entries' array cannot be empty".into());
                }
                arr.iter().collect()
            } else {
                vec![args]
            };

            let any_head = raw_entries.iter().any(|e| is_head_entry(e));
            let wf = state.workflows.get_or_create(arg_world, None);

            if !any_head {
                let (rep, dirty) = {
                    let mut w = wf.world.write();
                    check_agent_region_for_args(&w, args)?;
                    ops_geom::op_set_block_entity(&mut w, args)?
                };
                if !dirty.is_empty() {
                    broadcast_workflow_dirty(&state, &wf, dirty, "配置告示牌/旗帜/容器实体");
                }
                Ok(text_ok(rep))
            } else {
                // Separate custom-head entries vs any regular sign/banner/container entries
                let mut head_entries: Vec<&Value> = Vec::new();
                let mut other_entries: Vec<Value> = Vec::new();
                for e in raw_entries {
                    if is_head_entry(e) {
                        head_entries.push(e);
                    } else {
                        other_entries.push(e.clone());
                    }
                }

                // 1. Register / resolve all referenced custom heads in `ModRegistry` (persisting 64×64 skin PNG + JSON!)
                struct PendingHeadPlacement {
                    head_id: String,
                    x: i32,
                    y: i32,
                    z: i32,
                    is_wall: bool,
                    rotation: u8,
                    facing: String,
                    custom_name: Option<String>,
                    profile: crate::custom_heads::SkullProfileData,
                }
                let mut placements: Vec<PendingHeadPlacement> = Vec::new();
                let mut registered_summary: Vec<Value> = Vec::new();
                let mut atlas_changed = false;
                let mut last_head_id: Option<String> = None;

                for entry in &head_entries {
                    let explicit_hid = entry
                        .get("head_id")
                        .or_else(|| entry.get("id"))
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim())
                        .filter(|s| !s.is_empty())
                        .map(crate::custom_heads::sanitize_head_id);

                    let reg_head =
                        if let (Some(hid), false) = (&explicit_hid, has_paint_payload(entry)) {
                            let existing = state.mods.read().custom_heads.get(hid).cloned();
                            if let Some(ex) = existing {
                                ex
                            } else {
                                let def = crate::custom_heads::parse_custom_head_from_args(entry)?;
                                let mut mg = state.mods.write();
                                let rh = mg.register_custom_head(def, true)?;
                                atlas_changed = true;
                                rh
                            }
                        } else {
                            let def = crate::custom_heads::parse_custom_head_from_args(entry)?;
                            let mut mg = state.mods.write();
                            let rh = mg.register_custom_head(def, true)?;
                            atlas_changed = true;
                            rh
                        };

                    last_head_id = Some(reg_head.def.id.clone());
                    let mut profile = reg_head.def.to_skull_profile();
                    if let Some(nbs) = entry
                        .get("note_block_sound")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.trim().is_empty())
                    {
                        profile.note_block_sound = Some(nbs.trim().to_string());
                    }
                    let custom_name = entry
                        .get("custom_name")
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .or_else(|| Some(reg_head.def.name.clone()));

                    // Default mount orientation parsed from explicit flags or `block` string
                    let blk_str = entry.get("block").and_then(|v| v.as_str()).unwrap_or("");
                    let def_wall =
                        entry
                            .get("wall")
                            .and_then(|v| v.as_bool())
                            .unwrap_or_else(|| {
                                let k = entry.get("kind").and_then(|v| v.as_str()).unwrap_or("");
                                k.eq_ignore_ascii_case("player_wall_head")
                                    || blk_str.to_lowercase().contains("wall_head")
                            });
                    let def_rot = entry
                        .get("rotation")
                        .and_then(|v| v.as_i64())
                        .map(|r| r.rem_euclid(16) as u8)
                        .unwrap_or_else(|| {
                            blk_str
                                .split("rotation=")
                                .nth(1)
                                .and_then(|s| s.split([',', ']']).next())
                                .and_then(|n| n.trim().parse::<i64>().ok())
                                .map(|r| r.rem_euclid(16) as u8)
                                .unwrap_or(0)
                        });
                    let norm_facing = |raw: &str| -> String {
                        match raw.trim().to_lowercase().as_str() {
                            "south" | "s" => "south".to_string(),
                            "east" | "e" => "east".to_string(),
                            "west" | "w" => "west".to_string(),
                            _ => "north".to_string(),
                        }
                    };
                    let def_facing = entry
                        .get("facing")
                        .and_then(|v| v.as_str())
                        .map(norm_facing)
                        .unwrap_or_else(|| {
                            blk_str
                                .split("facing=")
                                .nth(1)
                                .and_then(|s| s.split([',', ']']).next())
                                .map(norm_facing)
                                .unwrap_or_else(|| "south".to_string())
                        });

                    if let Some(pos_arr) = entry.get("positions").and_then(|v| v.as_array()) {
                        for pv in pos_arr {
                            if let Some(a) = pv.as_array() {
                                if a.len() >= 3 {
                                    let px =
                                        a[0].as_i64().ok_or("Invalid integer x in positions")?
                                            as i32;
                                    let py =
                                        a[1].as_i64().ok_or("Invalid integer y in positions")?
                                            as i32;
                                    let pz =
                                        a[2].as_i64().ok_or("Invalid integer z in positions")?
                                            as i32;
                                    let rot = a
                                        .get(3)
                                        .and_then(|v| v.as_i64())
                                        .map(|r| r.rem_euclid(16) as u8)
                                        .unwrap_or(def_rot);
                                    placements.push(PendingHeadPlacement {
                                        head_id: reg_head.def.id.clone(),
                                        x: px,
                                        y: py,
                                        z: pz,
                                        is_wall: def_wall,
                                        rotation: rot,
                                        facing: def_facing.clone(),
                                        custom_name: custom_name.clone(),
                                        profile: profile.clone(),
                                    });
                                }
                            } else if let Some(po) = pv.as_object() {
                                let px = po
                                    .get("x")
                                    .and_then(|v| v.as_i64())
                                    .ok_or("Missing x in positions object")?
                                    as i32;
                                let py = po
                                    .get("y")
                                    .and_then(|v| v.as_i64())
                                    .ok_or("Missing y in positions object")?
                                    as i32;
                                let pz = po
                                    .get("z")
                                    .and_then(|v| v.as_i64())
                                    .ok_or("Missing z in positions object")?
                                    as i32;
                                let is_w =
                                    po.get("wall").and_then(|v| v.as_bool()).unwrap_or(def_wall);
                                let rot = po
                                    .get("rotation")
                                    .and_then(|v| v.as_i64())
                                    .map(|r| r.rem_euclid(16) as u8)
                                    .unwrap_or(def_rot);
                                let fac = po
                                    .get("facing")
                                    .and_then(|v| v.as_str())
                                    .map(norm_facing)
                                    .unwrap_or_else(|| def_facing.clone());
                                placements.push(PendingHeadPlacement {
                                    head_id: reg_head.def.id.clone(),
                                    x: px,
                                    y: py,
                                    z: pz,
                                    is_wall: is_w,
                                    rotation: rot,
                                    facing: fac,
                                    custom_name: custom_name.clone(),
                                    profile: profile.clone(),
                                });
                            }
                        }
                    } else if let (Some(px), Some(py), Some(pz)) = (
                        entry.get("x").and_then(|v| v.as_i64()),
                        entry.get("y").and_then(|v| v.as_i64()),
                        entry.get("z").and_then(|v| v.as_i64()),
                    ) {
                        placements.push(PendingHeadPlacement {
                            head_id: reg_head.def.id.clone(),
                            x: px as i32,
                            y: py as i32,
                            z: pz as i32,
                            is_wall: def_wall,
                            rotation: def_rot,
                            facing: def_facing,
                            custom_name,
                            profile,
                        });
                    }

                    if registered_summary.len() < 32 {
                        registered_summary.push(json!({
                            "head_id": reg_head.def.id,
                            "name": reg_head.def.name,
                            "category": reg_head.def.category,
                            "emissive": reg_head.def.emissive,
                            "has_hat": reg_head.hat_tiles.is_some(),
                            "avg_rgb": reg_head.def.avg_rgb,
                            "skin_png_path": reg_head.def.skin_png_path,
                            "face_tiles": reg_head.face_tiles,
                        }));
                    }
                }

                // 2. Sync dynamic atlas + custom heads into ALL worlds & Ouranix Studio WebGL2!
                let (grid_cols, atlas_version) = if atlas_changed {
                    state.workflows.sync_all_worlds_with_mods()
                } else {
                    let m = state.mods.read();
                    (m.grid_cols, m.atlas_version)
                };

                // 3. Place head blocks + skull BlockEntityData inside atomic transaction (Undo/Redo supported!)
                let mut total_dirty: std::collections::HashSet<(i32, i32)> =
                    std::collections::HashSet::new();
                let mut placed_summary: Vec<Value> = Vec::new();
                if !placements.is_empty() {
                    // Lock-order safe: acquire `mods.read()` BEFORE `world.write()`, then drop `mods` before mutating.
                    let m = state.mods.read();
                    let mut w = wf.world.write();
                    // Ensure this world's palette has latest custom heads even if atlas wasn't modified this call
                    w.palette.sync_from_mods(&m);
                    for pl in &placements {
                        if let Some(rh) = m.custom_heads.get(&pl.head_id) {
                            w.embedded_custom_heads
                                .insert(pl.head_id.clone(), rh.def.clone());
                        }
                    }
                    drop(m);
                    check_agent_region_for_args(&w, args)?;
                    w.begin_tx("custom_head", false);
                    for pl in &placements {
                        let spec = if pl.is_wall {
                            format!(
                                "minecraft:player_wall_head[facing={},ouranix_head={}]",
                                pl.facing, pl.head_id
                            )
                        } else {
                            format!(
                                "minecraft:player_head[rotation={},ouranix_head={}]",
                                pl.rotation & 15,
                                pl.head_id
                            )
                        };
                        let bid = w.palette.get_or_insert(&spec);
                        w.set_id(pl.x, pl.y, pl.z, bid);
                        let be = crate::world::BlockEntityData {
                            kind: "skull".to_string(),
                            front_lines: Vec::new(),
                            back_lines: Vec::new(),
                            text_color: String::new(),
                            glowing: false,
                            patterns: Vec::new(),
                            items: Vec::new(),
                            custom_name: pl.custom_name.clone(),
                            skull: Some(pl.profile.clone()),
                            align_items_to_bottom: false,
                            copycat: None,
                            ..Default::default()
                        };
                        w.set_block_entity(pl.x, pl.y, pl.z, be);
                        if placed_summary.len() < 32 {
                            placed_summary.push(json!({
                                "x": pl.x,
                                "y": pl.y,
                                "z": pl.z,
                                "head_id": pl.head_id,
                                "wall": pl.is_wall,
                                "rotation": pl.rotation,
                                "facing": pl.facing,
                            }));
                        }
                    }
                    let dirty = w.commit_tx();
                    total_dirty.extend(dirty);
                }

                // Also process any mixed non-head entries if provided in the same batch!
                let mut other_rep: Option<Value> = None;
                if !other_entries.is_empty() {
                    let sub_args = json!({ "entries": other_entries });
                    let (orep, od) = {
                        let mut w = wf.world.write();
                        check_agent_region_for_args(&w, args)?;
                        ops_geom::op_set_block_entity(&mut w, &sub_args)?
                    };
                    total_dirty.extend(od);
                    other_rep = Some(orep);
                }

                if !total_dirty.is_empty() {
                    broadcast_workflow_dirty(&state, &wf, total_dirty, "绘制并摆放自定义装饰头颅");
                }

                let rep = json!({
                    "ok": true,
                    "world_id": wf.id,
                    "heads_registered": registered_summary.len(),
                    "heads_placed": placements.len(),
                    "atlas_grid_cols": grid_cols,
                    "atlas_version": atlas_version,
                    "heads": registered_summary,
                    "placements": placed_summary,
                    "other_block_entities": other_rep,
                    "export_note": "Exports as 100% pure vanilla minecraft:player_head / player_wall_head + authentic MC 1.20.1 SkullOwner or MC 1.21+ profile NBT; official 64×64 Minecraft skin PNG saved under library/custom_heads/<id>.png."
                });

                let want_preview = args
                    .get("preview")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                if want_preview && let Some(ref hid) = last_head_id {
                    let mods_guard = state.mods.read();
                    if let Ok(png_bytes) = crate::custom_heads::render_custom_head_preview_png(
                        hid,
                        &state.assets_dir,
                        &mods_guard,
                    ) {
                        let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
                        return Ok(json!({
                            "content": [
                                { "type": "image", "data": b64, "mimeType": "image/png" },
                                { "type": "text", "text": serde_json::to_string_pretty(&rep).unwrap_or_default() }
                            ]
                        }));
                    }
                }
                Ok(text_ok(rep))
            }
        }
        "ouranix_build_structure" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let kind = args
                .get("kind")
                .and_then(|v| v.as_str())
                .unwrap_or("hall_box")
                .to_string();
            let wf_b = wf.clone();
            let args_b = args.clone();
            let kind_b = kind.clone();
            let ledger = state.tcp_part_ledger.clone();
            let ((dirty, details), prev_rev, part_json) = run_blocking(move || {
                let mut w = wf_b.world.write();
                let pr = w.revision;
                check_agent_region_for_args(&w, &args_b)?;
                let res = ops::op_build_structure_with_report(&mut w, &args_b)?;
                let pj = if let Some(pid) = args_b
                    .get("part_id")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty())
                    && let Some(bounds) = w.last_tx_bounds
                {
                    Some(
                        ledger
                            .record_part(
                                &wf_b.id,
                                w.uid,
                                crate::tcp_weak::PartRecordSpec {
                                    explicit_id: Some(pid),
                                    op: "build_structure",
                                    kind: &kind_b,
                                    bounds,
                                    blocks: w.last_tx_blocks,
                                    revision: w.revision,
                                },
                            )
                            .to_anchor_json(),
                    )
                } else {
                    None
                };
                Ok((res, pr, pj))
            })
            .await?;
            let n = dirty.len();
            broadcast_workflow_dirty(&state, &wf, dirty, &format!("构建 {}", kind));
            let (info, diff) = {
                let w = wf.world.read();
                (w.info(), w.diff_summary_for_rev(prev_rev))
            };
            let mut out = json!({ "ok": true, "world_id": wf.id, "kind": kind, "dirty_chunks": n, "diff_summary": diff, "world": info });
            if let Some(pj) = part_json {
                out["part"] = pj;
            }
            if let Some(rep) = details {
                if let Some(ig) = rep.get("ignored_args") {
                    out["ignored_args"] = ig.clone();
                }
                if let Some(al) = rep.get("aliased_args") {
                    out["aliased_args"] = al.clone();
                }
                if let Some(w) = rep.get("warnings") {
                    out["warnings"] = w.clone();
                }
                out["details"] = rep;
            }
            Ok(text_ok(out))
        }
        "ouranix_build_blueprint" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let title = args
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("蓝图建筑")
                .to_string();
            let wf_b = wf.clone();
            let args_b = args.clone();
            let (dirty, prev_rev) = run_blocking(move || {
                let mut w = wf_b.world.write();
                let pr = w.revision;
                Ok((ops::op_build_blueprint(&mut w, &args_b)?, pr))
            })
            .await?;
            let n = dirty.len();
            broadcast_workflow_dirty(&state, &wf, dirty, &format!("构建 {}", title));
            let (info, diff) = {
                let w = wf.world.read();
                (w.info(), w.diff_summary_for_rev(prev_rev))
            };
            Ok(text_ok(
                json!({ "ok": true, "world_id": wf.id, "title": title, "dirty_chunks": n, "diff_summary": diff, "world": info }),
            ))
        }
        "ouranix_scatter_forest" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let wf_b = wf.clone();
            let args_b = args.clone();
            let (dirty, prev_rev) = run_blocking(move || {
                let mut w = wf_b.world.write();
                let pr = w.revision;
                check_agent_region_for_args(&w, &args_b)?;
                Ok((ops::op_scatter_forest(&mut w, &args_b), pr))
            })
            .await?;
            let n = dirty.len();
            let diff = wf.world.read().diff_summary_for_rev(prev_rev);
            broadcast_workflow_dirty(&state, &wf, dirty, "种植定制生态林");
            Ok(text_ok(
                json!({ "ok": true, "world_id": wf.id, "dirty_chunks": n, "diff_summary": diff }),
            ))
        }
        "ouranix_query_surface" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let cx = args.get("cx").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let cz = args.get("cz").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let radius = args
                .get("radius")
                .and_then(|v| v.as_i64())
                .unwrap_or(40)
                .clamp(4, 256) as i32;
            let step = args
                .get("step")
                .and_then(|v| v.as_i64())
                .unwrap_or(10)
                .clamp(1, 64) as i32;
            let w = wf.world.read();
            let mut samples = Vec::new();
            let mut z = cz - radius;
            while z <= cz + radius {
                let mut x = cx - radius;
                while x <= cx + radius {
                    let sy = w.surface_y(x, z, None);
                    let bid = w.get_id(x, sy, z);
                    samples.push(
                        json!({ "x": x, "z": z, "y": sy, "block": w.palette.vis(bid).base_name }),
                    );
                    x += step;
                }
                z += step;
            }
            Ok(text_ok(
                json!({ "world_id": wf.id, "center_y": w.surface_y(cx, cz, None), "samples": samples }),
            ))
        }
        "ouranix_undo" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let action_lc = args
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            if matches!(action_lc.as_str(), "history" | "list_parts" | "parts") {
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
                            "has_exact_deltas": !p.restore_deltas.is_empty()
                        })
                    })
                    .collect();
                let history = w.history_timeline();
                return Ok(text_ok(json!({
                    "ok": true,
                    "world_id": wf.id,
                    "action": action_lc,
                    "parts": parts,
                    "history": history,
                    "undo_depth": w.undo_stack.len(),
                    "redo_depth": w.redo_stack.len()
                })));
            }

            if let Some(pid) = args
                .get("part_id")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let (rec, reverted, dirty) = {
                    let mut w = wf.world.write();
                    w.reset_named_part(pid)?
                };
                if !dirty.is_empty() {
                    broadcast_workflow_dirty(
                        &state,
                        &wf,
                        dirty,
                        &format!("局部重置部件 {}", rec.part_id),
                    );
                }
                let remaining_parts: Vec<String> = wf.world.read().parts.keys().cloned().collect();
                return Ok(text_ok(json!({
                    "ok": true,
                    "world_id": wf.id,
                    "scope": "part_id",
                    "part_id": rec.part_id,
                    "bounds": rec.bounds,
                    "reverted_voxels": reverted,
                    "remaining_parts": remaining_parts
                })));
            }

            if let Some(target_depth) = args
                .get("history_depth")
                .or_else(|| args.get("rollback_to"))
                .and_then(|v| v.as_u64())
                .map(|v| v as usize)
            {
                let (steps_applied, dirty, undo_depth, redo_depth) = {
                    let mut w = wf.world.write();
                    let (st_n, d) = w.rollback_to_undo_depth(target_depth)?;
                    (st_n, d, w.undo_stack.len(), w.redo_stack.len())
                };
                if !dirty.is_empty() {
                    broadcast_workflow_dirty(
                        &state,
                        &wf,
                        dirty,
                        &format!("历史回滚至节点 #{}", target_depth),
                    );
                }
                return Ok(text_ok(json!({
                    "ok": true,
                    "world_id": wf.id,
                    "scope": "history_depth",
                    "target_depth": target_depth,
                    "steps_applied": steps_applied,
                    "undo_depth": undo_depth,
                    "redo_depth": redo_depth
                })));
            }

            let bbox_opt: Option<[i32; 6]> = args
                .get("bbox")
                .or_else(|| args.get("bounds"))
                .and_then(|v| v.as_array())
                .and_then(|a| {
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
            let label_opt = args
                .get("label")
                .or_else(|| args.get("tag"))
                .and_then(|v| v.as_str())
                .map(|s| s.trim())
                .filter(|s| !s.is_empty());
            let steps = args
                .get("steps")
                .and_then(|v| v.as_u64())
                .unwrap_or(1)
                .clamp(1, 16) as usize;
            let prev_rev = wf.world.read().revision;
            let res = state
                .workflows
                .undo_workflow_scoped(&wf, bbox_opt, label_opt, steps);
            let (all_displays, info, diff) = {
                let w = wf.world.read();
                (
                    w.display_entities.clone(),
                    w.info(),
                    w.diff_summary_for_rev(prev_rev),
                )
            };
            match res {
                Some((label, reverted, dirty)) => {
                    let scope = if bbox_opt.is_some() {
                        "bbox"
                    } else if label_opt.is_some() {
                        "label"
                    } else {
                        "stack"
                    };
                    let reverted_chunks = dirty.len();
                    broadcast_workflow_dirty(&state, &wf, dirty, &format!("已撤销 {}", label));
                    let _ = wf.tx_ws.send(WsEvent::Text(
                        json!({
                            "type": "display_entities_updated",
                            "world_id": wf.id,
                            "display_entities": all_displays,
                            "info": info,
                            "activity": format!("已撤销 {}", label)
                        })
                        .to_string(),
                    ));
                    Ok(text_ok(json!({
                        "ok": true,
                        "world_id": wf.id,
                        "undone": label,
                        "scope": scope,
                        "reverted_voxels": reverted,
                        "reverted_chunks": reverted_chunks,
                        "diff_summary": diff
                    })))
                }
                None => Ok(text_ok(
                    json!({ "ok": false, "message": "Nothing to undo" }),
                )),
            }
        }
        "ouranix_redo" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let (res, all_displays, info) = {
                let mut w = wf.world.write();
                let r = w.redo();
                (r, w.display_entities.clone(), w.info())
            };
            match res {
                Some((label, dirty)) => {
                    broadcast_workflow_dirty(&state, &wf, dirty, &format!("已重做 {}", label));
                    let _ = wf.tx_ws.send(WsEvent::Text(
                        json!({
                            "type": "display_entities_updated",
                            "world_id": wf.id,
                            "display_entities": all_displays,
                            "info": info,
                            "activity": format!("已重做 {}", label)
                        })
                        .to_string(),
                    ));
                    Ok(text_ok(
                        json!({ "ok": true, "world_id": wf.id, "redone": label }),
                    ))
                }
                None => Ok(text_ok(
                    json!({ "ok": false, "message": "Nothing to redo" }),
                )),
            }
        }
        "ouranix_fix" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let req: crate::craft_eval::CraftFixReq =
                serde_json::from_value(args.clone()).unwrap_or_default();
            let wf_b = wf.clone();
            let args_b = args.clone();
            let (dirty, report) = run_blocking(move || {
                let mut w = wf_b.world.write();
                if !req.dry_run {
                    check_agent_region_for_args(&w, &args_b)?;
                }
                crate::craft_eval::run_craft_fix(&mut w, &req)
            })
            .await?;
            if !dirty.is_empty() {
                broadcast_workflow_dirty(
                    &state,
                    &wf,
                    dirty,
                    &format!(
                        "智能修复 {} 项缺陷（阻断 {} -> {}）",
                        report.fixed_count,
                        report.before.blocking_defects,
                        report.after.blocking_defects
                    ),
                );
            }
            let mut out = serde_json::to_value(&report).unwrap_or_else(|_| json!({ "ok": true }));
            out["world_id"] = json!(wf.id);
            Ok(text_ok(out))
        }
        _ => Err(super::protocol::suggest_similar_tools(tool)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::make_test_app_state;
    use serde_json::json;

    #[tokio::test]
    async fn test_dispatch_build_fill_set_undo_redo_roundtrip() {
        let (st, tmp) = make_test_app_state("mcp_dispatch_build");

        let r_fill = dispatch(
            st.clone(),
            "ouranix_fill_box",
            &json!({"x0": 0, "y0": 64, "z0": 0, "x1": 2, "y1": 65, "z1": 2, "block": "stone_bricks"}),
            Some("ut_build"),
            None,
        )
        .await
        .expect("fill_box should succeed");
        let fill_txt = r_fill["content"][0]["text"].as_str().unwrap_or("");
        assert!(
            fill_txt.contains("\"ok\": true"),
            "Unexpected fill_box output: {}",
            fill_txt
        );

        let wf = st.workflows.get_or_create(Some("ut_build"), None);
        assert!(wf.world.read().get_id(1, 64, 1) != 0);

        let r_undo = dispatch(
            st.clone(),
            "ouranix_undo",
            &json!({}),
            Some("ut_build"),
            None,
        )
        .await
        .expect("undo should succeed");
        assert!(
            r_undo["content"][0]["text"]
                .as_str()
                .unwrap_or("")
                .contains("\"ok\": true")
        );
        assert_eq!(
            wf.world.read().get_id(1, 64, 1),
            0,
            "Undo must clear placed stone_bricks"
        );

        let r_redo = dispatch(
            st.clone(),
            "ouranix_redo",
            &json!({}),
            Some("ut_build"),
            None,
        )
        .await
        .expect("redo should succeed");
        assert!(
            r_redo["content"][0]["text"]
                .as_str()
                .unwrap_or("")
                .contains("\"ok\": true")
        );
        assert!(
            wf.world.read().get_id(1, 64, 1) != 0,
            "Redo must restore stone_bricks"
        );

        // Named part_id isolation, targeted local repair (`replace_part`), and incremental history rollback
        let r_p1 = crate::mcp::execute_tool_with_profile(
            st.clone(),
            "ouranix_fill_box",
            &json!({"x0": 10, "y0": 64, "z0": 10, "x1": 12, "y1": 66, "z1": 12, "block": "oak_planks", "part_id": "tower"}),
            Some("ut_build"),
            crate::weak_mode::McpProfile::Full,
        )
        .await
        .expect("build part tower");
        assert!(
            r_p1["content"][0]["text"]
                .as_str()
                .unwrap_or("")
                .contains("\"ok\": true")
        );

        let r_p2 = crate::mcp::execute_tool_with_profile(
            st.clone(),
            "ouranix_fill_box",
            &json!({"x0": 20, "y0": 64, "z0": 10, "x1": 22, "y1": 65, "z1": 12, "block": "bricks", "part_id": "bridge"}),
            Some("ut_build"),
            crate::weak_mode::McpProfile::Full,
        )
        .await
        .expect("build part bridge");
        assert!(
            r_p2["content"][0]["text"]
                .as_str()
                .unwrap_or("")
                .contains("\"ok\": true")
        );

        // Verify .ouranix snapshot preserves named parts metadata
        {
            let w_src = wf.world.read();
            assert!(w_src.parts.contains_key("tower"));
            assert!(w_src.parts.contains_key("bridge"));
            let bytes = crate::projects::encode_world_ovz(&w_src).expect("encode .ouranix");
            let mut dst = crate::world::World::new(&st.assets_dir);
            crate::projects::decode_world_ovz(&mut dst, &bytes).expect("decode .ouranix");
            assert!(dst.parts.contains_key("tower"));
            assert!(dst.parts.contains_key("bridge"));
        }

        // Targeted reset of ONLY `bridge` leaves `tower` 100% intact
        let r_reset = dispatch(
            st.clone(),
            "ouranix_undo",
            &json!({"part_id": "bridge"}),
            Some("ut_build"),
            None,
        )
        .await
        .expect("reset part bridge");
        assert!(
            r_reset["content"][0]["text"]
                .as_str()
                .unwrap_or("")
                .contains("\"scope\": \"part_id\"")
        );
        assert_eq!(
            wf.world.read().get_id(21, 64, 11),
            0,
            "bridge must be reverted"
        );
        assert!(
            wf.world.read().get_id(11, 65, 11) != 0,
            "tower must stay untouched"
        );

        // Targeted in-place repair with `replace_part: true` moves tower cleanly without leaving old voxels
        let _ = crate::mcp::execute_tool_with_profile(
            st.clone(),
            "ouranix_fill_box",
            &json!({"x0": 14, "y0": 64, "z0": 10, "x1": 15, "y1": 65, "z1": 11, "block": "deepslate_bricks", "part_id": "tower", "replace_part": true}),
            Some("ut_build"),
            crate::weak_mode::McpProfile::Full,
        )
        .await
        .expect("replace_part tower");
        assert_eq!(
            wf.world.read().get_id(11, 65, 11),
            0,
            "old tower voxels must be cleaned on replace_part"
        );
        assert!(
            wf.world.read().get_id(14, 64, 10) != 0,
            "new tower voxels must exist"
        );

        // History listing & rollback_to checkpoint
        let r_hist = dispatch(
            st.clone(),
            "ouranix_undo",
            &json!({"action": "history"}),
            Some("ut_build"),
            None,
        )
        .await
        .expect("history listing");
        let hist_val: Value =
            serde_json::from_str(r_hist["content"][0]["text"].as_str().unwrap()).unwrap();
        assert!(hist_val["history"].as_array().unwrap().len() >= 3);

        let r_rb = dispatch(
            st.clone(),
            "ouranix_undo",
            &json!({"history_depth": 1}),
            Some("ut_build"),
            None,
        )
        .await
        .expect("rollback to depth 1");
        assert!(
            r_rb["content"][0]["text"]
                .as_str()
                .unwrap_or("")
                .contains("\"undo_depth\": 1")
        );
        assert_eq!(wf.world.read().undo_stack.len(), 1);

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
