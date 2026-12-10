use super::*;

pub(super) struct PipeDispatchCtx<'a> {
    pub id: Value,
    pub req: &'a Value,
    pub args: &'a Value,
    pub req_world_opt: &'a Option<String>,
    pub want_see: bool,
    pub see_mode: &'a str,
    pub see_preset: &'a str,
}

pub(super) async fn handle_tcp_pipe(
    state: Arc<AppState>,
    ctx: PipeDispatchCtx<'_>,
    session_world: &mut Option<String>,
    last_preview_hash: &mut Option<String>,
) -> Value {
    let PipeDispatchCtx {
        id,
        req,
        args,
        req_world_opt,
        want_see,
        see_mode,
        see_preset,
    } = ctx;
    let steps = args
        .get("steps")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    if steps.is_empty() {
        return pack_receipt_v2(
            id,
            "pipe",
            false,
            "fail",
            "pipe requires a non-empty `steps` array.".to_string(),
            ReceiptExtras {
                top_defects: vec![
                    json!({"code": "EMPTY_PIPE", "fix_hint": "Pass steps: [{op, part_id?, args}]"}),
                ],
                ..Default::default()
            },
        );
    }
    let pipe_atomic = req
        .get("atomic")
        .or_else(|| args.get("atomic"))
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let pre_pipe_session_world = session_world.clone();
    struct PipeRollbackPoint {
        wf: Arc<crate::projects::WorkflowEntry>,
        world_uid: u64,
        undo_depth: usize,
        redo_depth: usize,
        prev_max_undo_depth: usize,
        parts_before: std::collections::BTreeMap<String, crate::world::WorldPartRecord>,
        arch_bounds_before: Option<[i32; 6]>,
        ledger_parts_before: Vec<PartRecord>,
    }
    let mut pipe_rollback: HashMap<String, PipeRollbackPoint> = HashMap::new();
    let rollback_pipe = |snapshots: HashMap<String, PipeRollbackPoint>,
                         session_slot: &mut Option<String>,
                         prev_session: Option<String>|
     -> usize {
        let mut reverted_total = 0usize;
        for (_wid, snap) in snapshots {
            let mut all_dirty = std::collections::HashSet::new();
            let mut same_uid = false;
            {
                let mut w = snap.wf.world.write();
                if w.uid == snap.world_uid {
                    same_uid = true;
                    while w.undo_stack.len() > snap.undo_depth {
                        if let Some((_lbl, dirty)) = w.undo() {
                            all_dirty.extend(dirty);
                            reverted_total += 1;
                        } else {
                            break;
                        }
                    }
                    w.redo_stack.truncate(snap.redo_depth);
                    w.max_undo_depth = snap.prev_max_undo_depth;
                    w.parts = snap.parts_before;
                    w.arch_edit_bounds = snap.arch_bounds_before;
                }
            }
            if same_uid {
                state.tcp_part_ledger.restore_parts(
                    &snap.wf.id,
                    snap.world_uid,
                    snap.ledger_parts_before,
                );
                if !all_dirty.is_empty() {
                    broadcast_workflow_dirty(&state, &snap.wf, all_dirty, "tcp:pipe_rollback");
                }
            }
        }
        *session_slot = prev_session;
        reverted_total
    };

    let mut vars: HashMap<String, Value> = HashMap::new();
    let mut step_summaries = Vec::new();
    let mut last_part = None;
    let mut last_coach = None;
    for (idx, step) in steps.iter().enumerate() {
        let step_explicit_world = step
            .get("world")
            .or_else(|| step.get("world_id"))
            .or_else(|| step.get("args").and_then(|a| a.get("world_id")))
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let step_world_opt = step_explicit_world
            .clone()
            .or_else(|| req_world_opt.clone())
            .or_else(|| session_world.clone());
        let (wf_id_now, uid_now) = {
            let wf = state
                .workflows
                .get_or_create(step_world_opt.as_deref(), None);
            if pipe_atomic && !pipe_rollback.contains_key(&wf.id) {
                let mut w = wf.world.write();
                let u = w.uid;
                let undo_depth = w.undo_stack.len();
                let redo_depth = w.redo_stack.len();
                let prev_max_undo_depth = w.max_undo_depth;
                // Temporarily ensure undo_stack cannot evict earlier steps of this pipe
                // even when `steps.len() > max_undo_depth` (restored on commit or rollback).
                let needed_cap = undo_depth.saturating_add(steps.len()).saturating_add(8);
                if w.max_undo_depth < needed_cap {
                    w.max_undo_depth = needed_cap;
                }
                let ledger_parts = state.tcp_part_ledger.list_parts(&wf.id, u);
                pipe_rollback.insert(
                    wf.id.clone(),
                    PipeRollbackPoint {
                        wf: wf.clone(),
                        world_uid: u,
                        undo_depth,
                        redo_depth,
                        prev_max_undo_depth,
                        parts_before: w.parts.clone(),
                        arch_bounds_before: w.arch_edit_bounds,
                        ledger_parts_before: ledger_parts,
                    },
                );
                (wf.id.clone(), u)
            } else {
                let u = wf.world.read().uid;
                (wf.id.clone(), u)
            }
        };
        let mut resolved_step = match state.tcp_part_ledger.resolve_world_part_refs(
            &wf_id_now,
            uid_now,
            step,
            Some(&vars),
        ) {
            Ok(v) => v,
            Err(e) => {
                let reverted = if pipe_atomic {
                    rollback_pipe(pipe_rollback, session_world, pre_pipe_session_world)
                } else {
                    0
                };
                return pack_receipt_v2(
                    id,
                    "pipe",
                    false,
                    "fail",
                    format!("pipe stopped at step {}: {}", idx, e),
                    ReceiptExtras {
                        part: last_part,
                        top_defects: vec![
                            json!({"code": "UNRESOLVED_ANCHOR_REF", "step": idx, "fix_hint": e}),
                        ],
                        coach: last_coach,
                        data: Some(json!({
                            "steps_completed": idx,
                            "rolled_back": pipe_atomic,
                            "reverted_steps": reverted,
                            "steps": step_summaries
                        })),
                        ..Default::default()
                    },
                );
            }
        };
        if step_explicit_world.is_none()
            && let Some(target_w) = req_world_opt
            && let Some(step_obj) = resolved_step.as_object_mut()
        {
            if let Some(a_obj) = step_obj.get_mut("args").and_then(|v| v.as_object_mut()) {
                a_obj
                    .entry("world_id".to_string())
                    .or_insert_with(|| json!(target_w));
            } else if !step_obj.contains_key("args") {
                step_obj
                    .entry("world_id".to_string())
                    .or_insert_with(|| json!(target_w));
            }
        }
        let step_op = resolved_step
            .get("op")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if step_op.eq_ignore_ascii_case("pipe") {
            let reverted = if pipe_atomic {
                rollback_pipe(pipe_rollback, session_world, pre_pipe_session_world)
            } else {
                0
            };
            return pack_receipt_v2(
                id,
                "pipe",
                false,
                "fail",
                format!("Nested pipe at step {} is not allowed.", idx),
                ReceiptExtras {
                    data: Some(json!({
                        "steps_completed": idx,
                        "rolled_back": pipe_atomic,
                        "reverted_steps": reverted,
                        "steps": step_summaries
                    })),
                    ..Default::default()
                },
            );
        }
        let res = Box::pin(handle_tcp_request(
            state.clone(),
            resolved_step.clone(),
            session_world,
            last_preview_hash,
        ))
        .await;
        let step_ok = res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
        if let Some(out_key) = resolved_step
            .get("out")
            .or_else(|| resolved_step.get("part_id"))
            .and_then(|v| v.as_str())
        {
            if let Some(part_v) = res.get("part") {
                vars.insert(out_key.to_string(), part_v.clone());
            } else if let Some(data_v) = res.get("data") {
                vars.insert(out_key.to_string(), data_v.clone());
            } else {
                vars.insert(out_key.to_string(), res.clone());
            }
        }
        if res.get("part").is_some() {
            last_part = res.get("part").cloned();
        }
        if res.get("coach").is_some() {
            last_coach = res.get("coach").cloned();
        }
        step_summaries.push(json!({
            "step": idx,
            "op": step_op,
            "ok": step_ok,
            "verdict": res.get("verdict"),
            "part_id": res.get("part").and_then(|p| p.get("id")),
            "summary": res.get("summary"),
        }));
        if !step_ok {
            let reverted = if pipe_atomic {
                rollback_pipe(pipe_rollback, session_world, pre_pipe_session_world)
            } else {
                0
            };
            return pack_receipt_v2(
                id,
                "pipe",
                false,
                "fail",
                format!(
                    "pipe stopped at step {} ('{}'): {}",
                    idx,
                    step_op,
                    res["summary"].as_str().unwrap_or("")
                ),
                ReceiptExtras {
                    part: last_part,
                    diff_summary: None,
                    top_defects: res
                        .get("top_defects")
                        .and_then(|v| v.as_array())
                        .cloned()
                        .unwrap_or_default(),
                    next: res
                        .get("next")
                        .and_then(|v| v.as_array())
                        .cloned()
                        .unwrap_or_default(),
                    coach: last_coach,
                    preview: None,
                    data: Some(json!({
                        "steps_completed": idx,
                        "rolled_back": pipe_atomic,
                        "reverted_steps": reverted,
                        "steps": step_summaries
                    })),
                },
            );
        }
    }
    // Pipe succeeded: restore original `max_undo_depth` caps and trim oldest undo history cleanly.
    for (_wid, snap) in pipe_rollback {
        let mut w = snap.wf.world.write();
        if w.uid == snap.world_uid {
            w.max_undo_depth = snap.prev_max_undo_depth;
            let cap = w.max_undo_depth.max(1);
            while w.undo_stack.len() > cap {
                w.undo_stack.remove(0);
            }
        }
    }
    let wf = state
        .workflows
        .get_or_create(req_world_opt.as_deref(), None);
    let pv = if want_see {
        render_tcp_see(
            &state,
            &wf.id,
            TcpSeeReq {
                mode: see_mode,
                preset: see_preset,
                size: [560, 315],
                force: false,
            },
            last_preview_hash,
        )
        .ok()
    } else {
        None
    };
    pack_receipt_v2(
        id,
        "pipe",
        true,
        "pass",
        format!(
            "pipe completed all {} step(s) cleanly.",
            step_summaries.len()
        ),
        ReceiptExtras {
            part: last_part,
            coach: last_coach,
            preview: pv,
            data: Some(json!({ "steps_completed": step_summaries.len(), "steps": step_summaries })),
            ..Default::default()
        },
    )
}
