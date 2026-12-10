use super::*;

/// Core single-request handler shared by TCP daemon, `ouranix tcp` CLI, and unit tests!
pub async fn handle_tcp_request(
    state: Arc<AppState>,
    req: Value,
    session_world: &mut Option<String>,
    last_preview_hash: &mut Option<String>,
) -> Value {
    let id = req.get("id").cloned().unwrap_or(json!(1));
    let op_raw = req
        .get("op")
        .or_else(|| req.get("tool"))
        .or_else(|| req.get("method"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    let op_lc = op_raw.to_ascii_lowercase();
    let op_clean = op_lc.strip_prefix("ouranix_").unwrap_or(&op_lc);

    if let Some(w) = req
        .get("world")
        .or_else(|| req.get("world_id"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        *session_world = Some(w.to_string());
    }

    // Build args: explicit `args` object OR flat top-level fields minus protocol meta keys
    let mut args = if let Some(obj) = req.get("args").and_then(|v| v.as_object()) {
        Value::Object(obj.clone())
    } else if let Some(obj) = req.as_object() {
        let mut m = serde_json::Map::new();
        for (k, v) in obj {
            if !matches!(
                k.as_str(),
                "id" | "op"
                    | "tool"
                    | "method"
                    | "world"
                    | "part_id"
                    | "see"
                    | "see_mode"
                    | "see_preset"
                    | "audit"
            ) {
                m.insert(k.clone(), v.clone());
            }
        }
        Value::Object(m)
    } else {
        json!({})
    };

    // Normalize world-switching ops BEFORE injecting `session_world` so stale `session_world`
    // NEVER clobbers `load_world(args={world_id|id|name})` or `new_world(args={name})`!
    if op_clean == "load_world" {
        let explicit_target = args
            .get("world_id")
            .or_else(|| args.get("id"))
            .or_else(|| args.get("name"))
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if let Some(target) = explicit_target {
            if let Some(obj) = args.as_object_mut() {
                obj.insert("world_id".to_string(), json!(target));
            }
        } else if let Some(w) = session_world.as_deref()
            && let Some(obj) = args.as_object_mut()
        {
            obj.entry("world_id".to_string())
                .or_insert_with(|| json!(w));
        }
    } else if op_clean == "new_world" {
        let has_name = args
            .get("name")
            .and_then(|v| v.as_str())
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
        if !has_name
            && let Some(w) = session_world.as_deref()
            && let Some(obj) = args.as_object_mut()
        {
            obj.entry("world_id".to_string())
                .or_insert_with(|| json!(w));
        }
    } else if let Some(w) = session_world.as_deref()
        && let Some(obj) = args.as_object_mut()
    {
        obj.entry("world_id".to_string())
            .or_insert_with(|| json!(w));
    }

    let req_world_opt: Option<String> = args
        .get("world_id")
        .and_then(|v| v.as_str())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .or_else(|| session_world.clone());

    let part_id_req = req
        .get("part_id")
        .or_else(|| args.get("part_id"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let want_see = req
        .get("see")
        .or_else(|| args.get("see"))
        .or_else(|| args.get("include_preview"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let want_audit_on_see = req
        .get("audit")
        .or_else(|| args.get("audit"))
        .or_else(|| args.get("include_audit"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let see_mode = req
        .get("see_mode")
        .or_else(|| args.get("see_mode"))
        .or_else(|| args.get("preview_mode"))
        .and_then(|v| v.as_str())
        .unwrap_or("vanilla")
        .to_string();
    let see_preset = req
        .get("see_preset")
        .or_else(|| args.get("see_preset"))
        .or_else(|| args.get("preview_preset"))
        .and_then(|v| v.as_str())
        .unwrap_or("hero_3q")
        .to_string();

    let is_audit_craft_inspect = op_clean == "inspect_region"
        && args
            .get("mode")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().eq_ignore_ascii_case("audit_craft"))
            .unwrap_or(false);

    // ── 1. TCP Super-Ops (session, catalog, parts, measure_parts, see, audit_see, auto_repair, pipe, txn) ──
    if matches!(
        op_clean,
        "audit" | "audit_craft" | "audit_see" | "audit_and_see" | "verify"
    ) || is_audit_craft_inspect
    {
        let wf = state
            .workflows
            .get_or_create(req_world_opt.as_deref(), None);
        let active_wid = state.workflows.active_id.read().clone();
        // Capture ONE immutable World snapshot so audit + optional preview ALWAYS observe
        // the exact same (world_id, world_uid, world_rev, parts) — zero cross-world drift!
        let (snap, parts, uid, rev, parts_count) = {
            let w = wf.world.read();
            let parts = state.tcp_part_ledger.sync_from_world(&wf.id, &w);
            let pcnt = w.parts.len().max(parts.len());
            (w.clone_for_studio(false), parts, w.uid, w.revision, pcnt)
        };
        let include_see = matches!(op_clean, "audit_see" | "audit_and_see" | "verify") || want_see;
        let width = args.get("width").and_then(|v| v.as_u64()).unwrap_or(560) as u32;
        let height = args.get("height").and_then(|v| v.as_u64()).unwrap_or(315) as u32;
        let force = args.get("force").and_then(|v| v.as_bool()).unwrap_or(false);
        let eff_mode = if matches!(op_clean, "audit_see" | "audit_and_see" | "verify") {
            args.get("mode")
                .and_then(|v| v.as_str())
                .unwrap_or(see_mode.as_str())
        } else {
            see_mode.as_str()
        };
        let eff_preset = args
            .get("preset")
            .and_then(|v| v.as_str())
            .unwrap_or(see_preset.as_str());

        match run_craft_audit(&snap, &args) {
            Err(e) => {
                return pack_receipt_v2(
                    id,
                    op_clean,
                    false,
                    "fail",
                    e.clone(),
                    ReceiptExtras {
                        top_defects: vec![json!({"code": "TOOL_ERROR", "fix_hint": e})],
                        ..Default::default()
                    },
                );
            }
            Ok(mut rep) => {
                rep["world_id"] = json!(wf.id);
                rep["active_world_id"] = json!(active_wid);
                rep["world_rev"] = json!(rev);
                rep["world_uid"] = json!(uid);
                rep["parts_count"] = json!(parts_count);
                rep["snapshot_consistent"] = json!(true);
                rep["snapshot"] = json!({
                    "world_id": wf.id,
                    "active_world_id": active_wid,
                    "world_uid": uid,
                    "world_rev": rev,
                    "parts_count": parts_count,
                    "consistent": true,
                });

                // Keep Weak Mode export-gate ledger synchronized with this atomic audit!
                let fake_mcp_res = json!({
                    "content": [{ "type": "text", "text": serde_json::to_string(&rep).unwrap_or_default() }]
                });
                state.weak_ledger.record_progress(
                    &snap,
                    &wf.id,
                    "ouranix_inspect_region",
                    &json!({ "mode": "audit_craft" }),
                    &fake_mcp_res,
                );

                let preview = if include_see {
                    render_tcp_see_from_snapshot(
                        &state,
                        &wf.id,
                        &snap,
                        &parts,
                        TcpSeeReq {
                            mode: eff_mode,
                            preset: eff_preset,
                            size: [width, height],
                            force,
                        },
                        last_preview_hash,
                    )
                    .ok()
                } else {
                    None
                };

                let v_raw = rep
                    .get("verdict")
                    .and_then(|v| v.as_str())
                    .unwrap_or("FAIL");
                let verdict = match v_raw.to_ascii_uppercase().as_str() {
                    "PASS" => "pass",
                    "FAIL" | "FIXABLE" | "BLOCKED" | "INCOMPLETE_CRAFT" => "fail",
                    _ => "degraded",
                };
                let defects = rep
                    .get("defects")
                    .and_then(|v| v.as_array())
                    .cloned()
                    .unwrap_or_default();
                let budget_txt = rep["defect_budget"]["summary_ascii"]
                    .as_str()
                    .unwrap_or("STRUCT: N/A");
                let summary = format!(
                    "{} world='{}' rev={} parts={} verdict={} ({})",
                    op_clean, wf.id, rev, parts_count, v_raw, budget_txt
                );
                return pack_receipt_v2(
                    id,
                    op_clean,
                    verdict == "pass",
                    verdict,
                    summary,
                    ReceiptExtras {
                        top_defects: defects,
                        preview,
                        data: Some(rep),
                        ..Default::default()
                    },
                );
            }
        }
    }

    match op_clean {
        "ping" => {
            return pack_receipt_v2(
                id,
                "ping",
                true,
                "pass",
                format!(
                    "Ouranix v{} TCP Weak-Mode engine online",
                    env!("CARGO_PKG_VERSION")
                ),
                ReceiptExtras {
                    data: Some(json!({
                        "version": env!("CARGO_PKG_VERSION"),
                        "http_port": state.port,
                        "ouranix_url": format!("http://127.0.0.1:{}/", state.port),
                    })),
                    ..Default::default()
                },
            );
        }
        "status" => {
            let wf = state
                .workflows
                .get_or_create(req_world_opt.as_deref(), None);
            let active_wid = state.workflows.active_id.read().clone();
            let (info, uid, rev, parts) = {
                let w = wf.world.read();
                let p = state.tcp_part_ledger.sync_from_world(&wf.id, &w);
                (w.info(), w.uid, w.revision, p)
            };
            let parts_count = info.parts_count.max(parts.len());
            return pack_receipt_v2(
                id,
                "status",
                true,
                "pass",
                format!(
                    "world='{}' blocks={} chunks={} parts={} rev={}",
                    wf.id, info.non_air_blocks, info.chunk_count, parts_count, rev
                ),
                ReceiptExtras {
                    data: Some(json!({
                        "world_id": wf.id,
                        "active_world_id": active_wid,
                        "world_rev": rev,
                        "world_uid": uid,
                        "mc_version": info.mc_version,
                        "non_air_blocks": info.non_air_blocks,
                        "chunk_count": info.chunk_count,
                        "bounds": info.bounds,
                        "parts_count": parts_count,
                        "ouranix_url": format!("http://127.0.0.1:{}/", state.port),
                    })),
                    ..Default::default()
                },
            );
        }
        "catalog" | "help" => {
            let fam = args.get("family").and_then(|v| v.as_str());
            let cat = build_catalog(fam);
            return pack_receipt_v2(
                id,
                "catalog",
                true,
                "pass",
                if let Some(f) = fam {
                    format!("Catalog family '{}' expanded", f)
                } else {
                    "Lazy catalog of all 51 Ouranix tools + 14 TCP super-ops".to_string()
                },
                ReceiptExtras {
                    data: Some(cat),
                    ..Default::default()
                },
            );
        }
        "parts" => {
            let wf = state
                .workflows
                .get_or_create(req_world_opt.as_deref(), None);
            let (uid, rev, parts) = {
                let w = wf.world.read();
                let p = state.tcp_part_ledger.sync_from_world(&wf.id, &w);
                (w.uid, w.revision, p)
            };
            let rows: Vec<Value> = parts.iter().map(|p| p.to_anchor_json()).collect();
            return pack_receipt_v2(
                id,
                "parts",
                true,
                "pass",
                format!(
                    "{} registered spatial part(s) in world '{}'",
                    rows.len(),
                    wf.id
                ),
                ReceiptExtras {
                    data: Some(json!({
                        "world_id": wf.id,
                        "world_rev": rev,
                        "world_uid": uid,
                        "parts_count": rows.len(),
                        "parts": rows
                    })),
                    ..Default::default()
                },
            );
        }
        "measure_parts" => {
            let wf = state
                .workflows
                .get_or_create(req_world_opt.as_deref(), None);
            let (min_y, parts) = {
                let w = wf.world.read();
                let my = w.info().bounds.map(|b| b.min_y).unwrap_or(64);
                let p = state.tcp_part_ledger.sync_from_world(&wf.id, &w);
                (my, p)
            };
            let report = run_measure_parts(&parts, min_y);
            let verdict = report
                .get("verdict")
                .and_then(|v| v.as_str())
                .unwrap_or("degraded")
                .to_string();
            let summary = format!(
                "Measured {} parts: contacts={} clashes={} isolated={}",
                parts.len(),
                report["counts"]["contact"],
                report["counts"]["clash"],
                report["counts"]["isolated"]
            );
            let mut defects = Vec::new();
            if let Some(iso) = report.get("isolated_parts").and_then(|v| v.as_array()) {
                for it in iso.iter().take(5) {
                    defects.push(json!({
                        "code": "ISOLATED_PART",
                        "part_id": it.get("part_id"),
                        "bounds": it.get("bounds"),
                        "fix_hint": "Connect this part to the ground or an adjacent part using exact anchor coords."
                    }));
                }
            }
            return pack_receipt_v2(
                id,
                "measure_parts",
                verdict == "pass",
                &verdict,
                summary,
                ReceiptExtras {
                    top_defects: defects,
                    data: Some(report),
                    ..Default::default()
                },
            );
        }
        "see" => {
            let wf = state
                .workflows
                .get_or_create(req_world_opt.as_deref(), None);
            let active_wid = state.workflows.active_id.read().clone();
            let mode = args
                .get("mode")
                .and_then(|v| v.as_str())
                .unwrap_or(see_mode.as_str());
            let preset = args
                .get("preset")
                .and_then(|v| v.as_str())
                .unwrap_or(see_preset.as_str());
            let width = args.get("width").and_then(|v| v.as_u64()).unwrap_or(560) as u32;
            let height = args.get("height").and_then(|v| v.as_u64()).unwrap_or(315) as u32;
            let force = args.get("force").and_then(|v| v.as_bool()).unwrap_or(false);
            let (snap, parts, uid, rev, parts_count) = {
                let w = wf.world.read();
                let p = state.tcp_part_ledger.sync_from_world(&wf.id, &w);
                let pcnt = w.parts.len().max(p.len());
                (w.clone_for_studio(false), p, w.uid, w.revision, pcnt)
            };
            return match render_tcp_see_from_snapshot(
                &state,
                &wf.id,
                &snap,
                &parts,
                TcpSeeReq {
                    mode,
                    preset,
                    size: [width, height],
                    force,
                },
                last_preview_hash,
            ) {
                Ok(pv) => {
                    if want_audit_on_see {
                        let mut audit_rep =
                            run_craft_audit(&snap, &args).unwrap_or_else(|e| json!({ "error": e }));
                        audit_rep["world_id"] = json!(wf.id);
                        audit_rep["active_world_id"] = json!(active_wid);
                        audit_rep["world_rev"] = json!(rev);
                        audit_rep["world_uid"] = json!(uid);
                        audit_rep["parts_count"] = json!(parts_count);
                        audit_rep["snapshot_consistent"] = json!(true);
                        let v_raw = audit_rep
                            .get("verdict")
                            .and_then(|v| v.as_str())
                            .unwrap_or("FAIL");
                        let verdict = match v_raw.to_ascii_uppercase().as_str() {
                            "PASS" => "pass",
                            "FAIL" | "FIXABLE" | "BLOCKED" | "INCOMPLETE_CRAFT" => "fail",
                            _ => "degraded",
                        };
                        let defects = audit_rep
                            .get("defects")
                            .and_then(|v| v.as_array())
                            .cloned()
                            .unwrap_or_default();
                        pack_receipt_v2(
                            id,
                            "see",
                            verdict == "pass",
                            verdict,
                            format!(
                                "Atomic see+audit world='{}' rev={} ({} {}x{}) verdict={} ({})",
                                wf.id,
                                rev,
                                pv["mode"].as_str().unwrap_or("vanilla"),
                                width,
                                height,
                                v_raw,
                                audit_rep["defect_budget"]["summary_ascii"]
                                    .as_str()
                                    .unwrap_or("STRUCT: N/A")
                            ),
                            ReceiptExtras {
                                top_defects: defects,
                                preview: Some(pv),
                                data: Some(audit_rep),
                                ..Default::default()
                            },
                        )
                    } else {
                        pack_receipt_v2(
                            id,
                            "see",
                            true,
                            "pass",
                            format!(
                                "Preview rendered world='{}' rev={} ({} {}x{}, deduped={}) -> {}",
                                wf.id,
                                rev,
                                pv["mode"].as_str().unwrap_or("vanilla"),
                                width,
                                height,
                                pv["deduped"],
                                pv["path"].as_str().unwrap_or("")
                            ),
                            ReceiptExtras {
                                preview: Some(pv),
                                data: Some(json!({
                                    "world_id": wf.id,
                                    "active_world_id": active_wid,
                                    "world_rev": rev,
                                    "world_uid": uid,
                                    "parts_count": parts_count,
                                    "snapshot_consistent": true,
                                })),
                                ..Default::default()
                            },
                        )
                    }
                }
                Err(e) => pack_receipt_v2(id, "see", false, "fail", e, ReceiptExtras::default()),
            };
        }
        "txn_mark" => {
            let wf = state
                .workflows
                .get_or_create(req_world_opt.as_deref(), None);
            let label = args
                .get("label")
                .and_then(|v| v.as_str())
                .unwrap_or("checkpoint")
                .to_string();
            let (uid, depth) = {
                let w = wf.world.read();
                (w.uid, w.undo_stack.len())
            };
            state
                .tcp_part_ledger
                .set_mark(&wf.id, uid, label.clone(), depth);
            return pack_receipt_v2(
                id,
                "txn_mark",
                true,
                "pass",
                format!("Saved checkpoint '{}' at undo depth {}", label, depth),
                ReceiptExtras {
                    data: Some(json!({ "label": label, "undo_depth": depth })),
                    ..Default::default()
                },
            );
        }
        "txn_revert" => {
            let wf = state
                .workflows
                .get_or_create(req_world_opt.as_deref(), None);
            let label = args
                .get("label")
                .and_then(|v| v.as_str())
                .unwrap_or("checkpoint");
            let uid = wf.world.read().uid;
            let target_depth = state.tcp_part_ledger.get_mark(&wf.id, uid, label);
            let Some(target) = target_depth else {
                return pack_receipt_v2(
                    id,
                    "txn_revert",
                    false,
                    "fail",
                    format!("Unknown checkpoint label '{}'", label),
                    ReceiptExtras {
                        top_defects: vec![
                            json!({"code": "UNKNOWN_MARK", "fix_hint": "Create a checkpoint first via txn_mark."}),
                        ],
                        ..Default::default()
                    },
                );
            };
            let mut reverted = 0usize;
            let mut all_dirty = std::collections::HashSet::new();
            {
                let mut w = wf.world.write();
                while w.undo_stack.len() > target {
                    if let Some((_lbl, dirty)) = w.undo() {
                        all_dirty.extend(dirty);
                        reverted += 1;
                    } else {
                        break;
                    }
                }
            }
            if !all_dirty.is_empty() {
                broadcast_workflow_dirty(&state, &wf, all_dirty, "tcp:txn_revert");
            }
            return pack_receipt_v2(
                id,
                "txn_revert",
                true,
                "pass",
                format!(
                    "Reverted {} transaction(s) back to checkpoint '{}'",
                    reverted, label
                ),
                ReceiptExtras {
                    data: Some(
                        json!({ "label": label, "reverted_steps": reverted, "undo_depth": target }),
                    ),
                    ..Default::default()
                },
            );
        }
        "auto_repair" => {
            let dry_run = args
                .get("dry_run")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let max_float = args
                .get("max_float_size")
                .and_then(|v| v.as_u64())
                .unwrap_or(4);
            let wf = state
                .workflows
                .get_or_create(req_world_opt.as_deref(), None);
            let before = {
                let w = wf.world.read();
                run_craft_audit(&w, &json!({})).unwrap_or_else(|_| json!({}))
            };
            let b_float = before["metrics"]["floating_clusters"].as_u64().unwrap_or(0);
            let b_pin = before["metrics"]["roof_pinholes"].as_u64().unwrap_or(0);
            let b_seam = before["metrics"]["wall_ceiling_seams"]
                .as_u64()
                .unwrap_or(0);

            if !dry_run {
                let _ = execute_tool_with_profile(
                    state.clone(),
                    "ouranix_resolve_world",
                    &json!({ "world_id": wf.id, "auto_seal_roof": true, "auto_seal_seams": true }),
                    Some(&wf.id),
                    McpProfile::Weak,
                )
                .await;
                if b_float > 0 {
                    let _ = execute_tool_with_profile(
                        state.clone(),
                        "ouranix_inspect_region",
                        &json!({ "world_id": wf.id, "mode": "audit_floating", "auto_remove_max_size": max_float }),
                        Some(&wf.id),
                        McpProfile::Weak,
                    )
                    .await;
                }
            }

            let (snap_after, parts_after, after_uid, after_rev) = {
                let w = wf.world.read();
                let p = state.tcp_part_ledger.sync_from_world(&wf.id, &w);
                (w.clone_for_studio(false), p, w.uid, w.revision)
            };
            let mut after = run_craft_audit(&snap_after, &json!({})).unwrap_or_else(|_| json!({}));
            after["world_id"] = json!(wf.id);
            after["world_rev"] = json!(after_rev);
            after["world_uid"] = json!(after_uid);
            after["parts_count"] = json!(snap_after.parts.len().max(parts_after.len()));
            after["snapshot_consistent"] = json!(true);
            let a_float = after["metrics"]["floating_clusters"].as_u64().unwrap_or(0);
            let a_pin = after["metrics"]["roof_pinholes"].as_u64().unwrap_or(0);
            let a_seam = after["metrics"]["wall_ceiling_seams"].as_u64().unwrap_or(0);
            let fixed = (b_float.saturating_sub(a_float))
                + (b_pin.saturating_sub(a_pin))
                + (b_seam.saturating_sub(a_seam));
            let after_pass = after["verdict"].as_str() == Some("PASS");
            let verdict = if after_pass {
                "pass"
            } else if dry_run {
                "degraded"
            } else {
                "fail"
            };
            let top_defects = after
                .get("defects")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            let pv = if want_see {
                render_tcp_see_from_snapshot(
                    &state,
                    &wf.id,
                    &snap_after,
                    &parts_after,
                    TcpSeeReq {
                        mode: &see_mode,
                        preset: &see_preset,
                        size: [560, 315],
                        force: false,
                    },
                    last_preview_hash,
                )
                .ok()
            } else {
                None
            };
            return pack_receipt_v2(
                id,
                "auto_repair",
                after_pass || fixed > 0 || dry_run,
                verdict,
                format!(
                    "auto_repair (dry_run={}): float {}->{}, pinholes {}->{}, seams {}->{} | craft={}/{}",
                    dry_run,
                    b_float,
                    a_float,
                    b_pin,
                    a_pin,
                    b_seam,
                    a_seam,
                    after["verdict"].as_str().unwrap_or("UNKNOWN"),
                    after["defect_budget"]["summary_ascii"]
                        .as_str()
                        .unwrap_or("STRUCT: N/A")
                ),
                ReceiptExtras {
                    top_defects,
                    preview: pv,
                    data: Some(json!({
                        "dry_run": dry_run,
                        "before": { "floating_clusters": b_float, "roof_pinholes": b_pin, "wall_ceiling_seams": b_seam },
                        "after": { "floating_clusters": a_float, "roof_pinholes": a_pin, "wall_ceiling_seams": a_seam },
                        "fixed_total": fixed,
                        "craft_verdict": after["verdict"],
                        "defect_budget": after["defect_budget"],
                    })),
                    ..Default::default()
                },
            );
        }
        "palette_harmony" => {
            let wf = state
                .workflows
                .get_or_create(req_world_opt.as_deref(), None);
            let res = {
                let w = wf.world.read();
                crate::color_gradient::solve_palette_harmony(&w, &args)
            };
            match res {
                Ok(pal) => {
                    return pack_receipt_v2(
                        id,
                        "palette_harmony",
                        true,
                        "pass",
                        format!(
                            "Solved CIELAB {} palette from '{}': foundation={}, wall={}, trim={}, roof={}, accent={}",
                            pal["harmony"].as_str().unwrap_or("analogous"),
                            pal["anchor"].as_str().unwrap_or("?"),
                            pal["foundation"].as_str().unwrap_or("?"),
                            pal["wall"].as_str().unwrap_or("?"),
                            pal["trim"].as_str().unwrap_or("?"),
                            pal["roof"].as_str().unwrap_or("?"),
                            pal["accent"].as_str().unwrap_or("?")
                        ),
                        ReceiptExtras {
                            data: Some(pal),
                            ..Default::default()
                        },
                    );
                }
                Err(e) => {
                    return pack_receipt_v2(
                        id,
                        "palette_harmony",
                        false,
                        "fail",
                        e,
                        ReceiptExtras {
                            top_defects: vec![
                                json!({"code": "PALETTE_SOLVE_FAILED", "fix_hint": "Pass a valid Hex color (e.g. '#8C5A3C') or real MC block name in `anchor`."}),
                            ],
                            ..Default::default()
                        },
                    );
                }
            }
        }
        "sculpt_stream" => {
            let wf = state
                .workflows
                .get_or_create(req_world_opt.as_deref(), None);
            let res = run_tcp_sculpt_stream(&state, &wf, &args, part_id_req.as_deref());
            match res {
                Ok((part_rec, report)) => {
                    let pv = if want_see {
                        render_tcp_see(
                            &state,
                            &wf.id,
                            TcpSeeReq {
                                mode: &see_mode,
                                preset: &see_preset,
                                size: [560, 315],
                                force: false,
                            },
                            last_preview_hash,
                        )
                        .ok()
                    } else {
                        None
                    };
                    return pack_receipt_v2(
                        id,
                        "sculpt_stream",
                        true,
                        "pass",
                        format!(
                            "Carved organic stream ({} water, {} bank, {} flora voxels) at water_y={}",
                            report["water_voxels"],
                            report["bank_voxels"],
                            report["flora_voxels"],
                            report["water_y"]
                        ),
                        ReceiptExtras {
                            part: part_rec.map(|p| p.to_anchor_json()),
                            preview: pv,
                            data: Some(report),
                            ..Default::default()
                        },
                    );
                }
                Err(e) => {
                    return pack_receipt_v2(
                        id,
                        "sculpt_stream",
                        false,
                        "fail",
                        e,
                        ReceiptExtras {
                            top_defects: vec![
                                json!({"code": "INVALID_STREAM_ARGS", "fix_hint": "Pass `points: [[x0,z0], [x1,z1], ...]` with >=2 control points."}),
                            ],
                            ..Default::default()
                        },
                    );
                }
            }
        }
        "soften_edges" => {
            let wf = state
                .workflows
                .get_or_create(req_world_opt.as_deref(), None);
            let res = run_tcp_soften_edges(&state, &wf, &args, part_id_req.as_deref());
            match res {
                Ok((part_rec, report)) => {
                    let pv = if want_see {
                        render_tcp_see(
                            &state,
                            &wf.id,
                            TcpSeeReq {
                                mode: &see_mode,
                                preset: &see_preset,
                                size: [560, 315],
                                force: false,
                            },
                            last_preview_hash,
                        )
                        .ok()
                    } else {
                        None
                    };
                    return pack_receipt_v2(
                        id,
                        "soften_edges",
                        true,
                        "pass",
                        format!(
                            "Softened {} exterior wall-ground junctions ({} foliage, {} accents, {} vines)",
                            report["junctions_softened"],
                            report["foliage_placed"],
                            report["accents_placed"],
                            report["vines_placed"]
                        ),
                        ReceiptExtras {
                            part: part_rec.map(|p| p.to_anchor_json()),
                            preview: pv,
                            data: Some(report),
                            ..Default::default()
                        },
                    );
                }
                Err(e) => {
                    return pack_receipt_v2(
                        id,
                        "soften_edges",
                        false,
                        "fail",
                        e,
                        ReceiptExtras {
                            top_defects: vec![
                                json!({"code": "SOFTEN_EDGES_FAILED", "fix_hint": "Build terrain & walls first before calling `soften_edges`."}),
                            ],
                            ..Default::default()
                        },
                    );
                }
            }
        }
        "pipe" => {
            return handle_tcp_pipe(
                state,
                PipeDispatchCtx {
                    id,
                    req: &req,
                    args: &args,
                    req_world_opt: &req_world_opt,
                    want_see,
                    see_mode: &see_mode,
                    see_preset: &see_preset,
                },
                session_world,
                last_preview_hash,
            )
            .await;
        }
        _ => {}
    }

    // Resolve standalone `@part.anchor` references against this world's TCP_PART_LEDGER (fail-loud if unresolved!)
    if crate::mcp::contracts::has_unresolved_at_ref(&args) {
        let wf_ref = state.workflows.get_or_create(
            args.get("world_id")
                .and_then(|v| v.as_str())
                .or(session_world.as_deref()),
            None,
        );
        let uid_ref = wf_ref.world.read().uid;
        match state
            .tcp_part_ledger
            .resolve_world_part_refs(&wf_ref.id, uid_ref, &args, None)
        {
            Ok(resolved) => args = resolved,
            Err(e) => {
                return pack_receipt_v2(
                    id,
                    op_clean,
                    false,
                    "fail",
                    e.clone(),
                    ReceiptExtras {
                        top_defects: vec![json!({"code": "UNRESOLVED_ANCHOR_REF", "fix_hint": e})],
                        ..Default::default()
                    },
                );
            }
        }
    }

    // ── 2. Dispatch canonical Ouranix tools & ergonomic vision/refspec TCP shorthands in Weak Profile ──
    let (tool_name, shorthand_handled) = match op_clean {
        "analyze_ref" | "analyze_multiview" | "visual_hull" | "multiview_diff" => {
            if let Some(obj) = args.as_object_mut() {
                obj.entry("preset".to_string())
                    .or_insert_with(|| json!(op_clean));
            }
            ("ouranix_capture_camera".to_string(), true)
        }
        "set_refspec" | "get_refspec" => {
            if let Some(obj) = args.as_object_mut() {
                obj.insert("mode".to_string(), json!(op_clean));
            }
            ("ouranix_inspect_region".to_string(), true)
        }
        _ => match canonicalize_tool_name(&op_raw) {
            Some(name) => (name, false),
            None => {
                let suggestion = suggest_tcp_op(&op_raw);
                let hint = match &suggestion {
                    Some(s) => format!(
                        "Unknown op '{}'. Did you mean '{}'? Call `{{\"op\":\"catalog\"}}` to browse all families.",
                        op_raw, s
                    ),
                    None => format!(
                        "Unknown op '{}'. Call `{{\"op\":\"catalog\"}}` to browse all families.",
                        op_raw
                    ),
                };
                return pack_receipt_v2(
                    id,
                    &op_raw,
                    false,
                    "fail",
                    hint.clone(),
                    ReceiptExtras {
                        top_defects: vec![
                            json!({"code": "UNKNOWN_OP", "did_you_mean": suggestion, "fix_hint": hint}),
                        ],
                        next: vec![
                            json!({"op": "catalog", "why": "List valid TCP & Ouranix tool families"}),
                        ],
                        ..Default::default()
                    },
                );
            }
        },
    };
    let _ = shorthand_handled;

    // Strip TCP-only `part_id` before passing into core tool execution; default camera over TCP to `images='paths'`
    if let Some(obj) = args.as_object_mut() {
        obj.remove("part_id");
        if tool_name == "ouranix_capture_camera" {
            obj.entry("images".to_string())
                .or_insert_with(|| json!("paths"));
        }
    }

    // Enforce Weak Craft Gate on ALL gated export ops over TCP (`export_world`, `export_litematic`, `export_schem`, `export_schematic`)
    if crate::weak_mode::is_gated_export_tool(tool_name.as_str()) {
        let wf = state
            .workflows
            .get_or_create(req_world_opt.as_deref(), None);
        let gate_res = {
            let w = wf.world.read();
            state.weak_ledger.enforce_export_gate(&w, &wf.id, &args)
        };
        if let Err(blocked) = gate_res {
            let parsed = parse_mcp_tool_text(&blocked);
            let defects = parsed
                .get("audit_craft")
                .and_then(|a| a.get("defects"))
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            return pack_receipt_v2(
                id,
                op_clean,
                false,
                "fail",
                parsed
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Export blocked by Craft Gate")
                    .to_string(),
                ReceiptExtras {
                    top_defects: defects,
                    next: vec![
                        json!({"op": "auto_repair", "why": "Run deterministic auto-seal + debris cleanup, then re-audit"}),
                    ],
                    coach: parsed.get("_weak_coach").cloned(),
                    data: Some(parsed),
                    ..Default::default()
                },
            );
        }
    }

    let dispatch_query_world = if matches!(
        tool_name.as_str(),
        "ouranix_new_world" | "ouranix_load_world"
    ) {
        args.get("world_id").and_then(|v| v.as_str())
    } else {
        req_world_opt.as_deref()
    };

    let prev_rev_and_uid = {
        let wf = state.workflows.get_or_create(dispatch_query_world, None);
        let w = wf.world.read();
        (wf.id.clone(), w.uid, w.revision)
    };

    let exec_res = execute_tool_with_profile(
        state.clone(),
        &tool_name,
        &args,
        dispatch_query_world,
        McpProfile::Weak,
    )
    .await;

    match exec_res {
        Err(err_msg) => pack_receipt_v2(
            id,
            op_clean,
            false,
            "fail",
            err_msg.clone(),
            ReceiptExtras {
                top_defects: vec![json!({"code": "TOOL_ERROR", "fix_hint": err_msg})],
                ..Default::default()
            },
        ),
        Ok(mcp_val) => {
            let parsed = parse_mcp_tool_text(&mcp_val);
            let is_err_flag = mcp_val
                .get("isError")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
                || parsed.get("ok").and_then(|v| v.as_bool()) == Some(false)
                || parsed.get("error").is_some();

            let actual_wid = parsed
                .get("world_id")
                .and_then(|v| v.as_str())
                .or_else(|| args.get("world_id").and_then(|v| v.as_str()))
                .or(session_world.as_deref());
            let wf = state.workflows.get_or_create(actual_wid, None);
            let (uid, rev, last_bounds, last_blocks, last_diff_val) = {
                let w = wf.world.read();
                let dv = if w.uid == prev_rev_and_uid.1 {
                    w.diff_summary_for_rev(prev_rev_and_uid.2)
                        .and_then(|d| serde_json::to_value(d).ok())
                } else {
                    None
                };
                (w.uid, w.revision, w.last_tx_bounds, w.last_tx_blocks, dv)
            };

            if !is_err_flag
                && matches!(
                    tool_name.as_str(),
                    "ouranix_new_world" | "ouranix_load_world"
                )
            {
                let should_switch_session = tool_name == "ouranix_load_world"
                    || args
                        .get("activate")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(true);
                if should_switch_session {
                    *session_world = Some(wf.id.clone());
                    *last_preview_hash = None;
                }
                state.capture_dedup.clear_world(&wf.id);
                state.tcp_part_ledger.clear_world_parts(&wf.id, uid);
                if tool_name == "ouranix_load_world" {
                    let w = wf.world.read();
                    state.tcp_part_ledger.sync_from_world(&wf.id, &w);
                }
            }

            // Record spatial component anchor on any write op that modified blocks!
            let part_json = if is_write_tool(&tool_name)
                && (rev != prev_rev_and_uid.2 || uid != prev_rev_and_uid.1)
            {
                if let Some(bounds) = last_bounds {
                    let kind = args.get("kind").and_then(|v| v.as_str()).unwrap_or("");
                    let rec = state.tcp_part_ledger.record_part(
                        &wf.id,
                        uid,
                        PartRecordSpec {
                            explicit_id: part_id_req.as_deref(),
                            op: op_clean,
                            kind,
                            bounds,
                            blocks: last_blocks,
                            revision: rev,
                        },
                    );
                    wf.world
                        .write()
                        .record_part_from_last_tx(&rec.id, op_clean, kind);
                    Some(rec.to_anchor_json())
                } else {
                    None
                }
            } else {
                None
            };

            // Three-state verdict mapping (`pass` | `fail` | `degraded`)
            let verdict = if is_err_flag {
                "fail"
            } else if parsed.get("degraded_to").is_some()
                || parsed.get("hull_status").and_then(|v| v.as_str())
                    == Some("refused_unknown_pose")
            {
                "degraded"
            } else if let Some(v) = parsed.get("verdict").and_then(|v| v.as_str()) {
                match v.to_ascii_uppercase().as_str() {
                    "PASS" => "pass",
                    "FAIL" | "FIXABLE" | "BLOCKED" | "INCOMPLETE_CRAFT" => "fail",
                    _ => "degraded",
                }
            } else {
                "pass"
            };

            let mut defects = parsed
                .get("defects")
                .or_else(|| parsed.get("audit_craft").and_then(|a| a.get("defects")))
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            if let Some(ig) = parsed.get("ignored_args").and_then(|v| v.as_array())
                && !ig.is_empty()
            {
                let hint = parsed
                    .get("warnings")
                    .and_then(|v| v.as_array())
                    .and_then(|a| a.first())
                    .and_then(|v| v.as_str())
                    .unwrap_or("Remove or rename unrecognized build_structure parameter(s).");
                defects.push(json!({
                    "code": "IGNORED_ARGS",
                    "severity": "warning",
                    "blocking": false,
                    "ignored_args": ig,
                    "fix_hint": hint,
                }));
            }

            let coach = parsed.get("_weak_coach").cloned();
            let mut next_actions = Vec::new();
            if let Some(ns) = coach.as_ref().and_then(|c| c.get("next_stage"))
                && let Some(rt) = ns.get("recommended_tool").and_then(|v| v.as_str())
            {
                next_actions.push(json!({
                    "op": rt.strip_prefix("ouranix_").unwrap_or(rt),
                    "why": ns.get("objective").and_then(|v| v.as_str()).unwrap_or(""),
                }));
            }

            let mut summary = if let Some(ref pj) = part_json {
                format!(
                    "{} -> part '{}' bounds={} roof_y={} ({} blocks)",
                    op_clean,
                    pj["id"].as_str().unwrap_or("?"),
                    pj["bounds"],
                    pj["roof_y"],
                    pj["blocks"]
                )
            } else if let Some(msg) = parsed.get("message").and_then(|v| v.as_str()) {
                msg.chars().take(180).collect()
            } else if let Some(v) = parsed.get("verdict").and_then(|v| v.as_str()) {
                let budget_txt = parsed["defect_budget"]["summary_ascii"]
                    .as_str()
                    .unwrap_or("");
                if budget_txt.is_empty() {
                    format!("{} verdict={}", op_clean, v)
                } else {
                    format!("{} verdict={} ({})", op_clean, v, budget_txt)
                }
            } else {
                format!("{} completed (verdict={})", op_clean, verdict)
            };
            if let Some(ig) = parsed.get("ignored_args").and_then(|v| v.as_array())
                && !ig.is_empty()
            {
                let names: Vec<&str> = ig.iter().filter_map(|v| v.as_str()).collect();
                summary.push_str(&format!(" | WARN ignored_args={:?}", names));
            }

            let preview = if want_see {
                render_tcp_see(
                    &state,
                    &wf.id,
                    TcpSeeReq {
                        mode: &see_mode,
                        preset: &see_preset,
                        size: [560, 315],
                        force: false,
                    },
                    last_preview_hash,
                )
                .ok()
            } else {
                None
            };

            // Strip bulky `_weak_coach` duplicate and redundant `world` snapshot on write ops so receipts stay compact!
            let mut clean_data = parsed;
            if let Some(obj) = clean_data.as_object_mut() {
                obj.remove("_weak_coach");
                if is_write_tool(&tool_name) {
                    obj.remove("world");
                }
            }
            let include_coach = if is_write_tool(&tool_name) && verdict == "pass" {
                None
            } else {
                coach
            };

            pack_receipt_v2(
                id,
                op_clean,
                !is_err_flag && verdict != "fail",
                verdict,
                summary,
                ReceiptExtras {
                    part: part_json,
                    diff_summary: if is_write_tool(&tool_name) && rev != prev_rev_and_uid.2 {
                        last_diff_val
                    } else {
                        None
                    },
                    top_defects: defects,
                    next: next_actions,
                    coach: include_coach,
                    preview,
                    data: Some(clean_data),
                },
            )
        }
    }
}
