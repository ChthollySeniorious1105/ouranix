use super::*;

pub(super) fn is_prose_skip_key(k: &str) -> bool {
    matches!(
        k,
        "thesis"
            | "note"
            | "prompt"
            | "description"
            | "code"
            | "script"
            | "text"
            | "label"
            | "title"
            | "custom_name"
            | "front_lines"
            | "back_lines"
            | "watermark_text"
    )
}

pub(super) fn resolve_at_expr(
    raw: &str,
    path: &str,
    wf_id: &str,
    ledger_anchors: &HashMap<String, Value>,
    extra_ctx: Option<&HashMap<String, Value>>,
) -> Result<Value, String> {
    let expr = raw.trim().strip_prefix('@').unwrap_or("");
    let mut segs = expr.split('.');
    let root = segs.next().unwrap_or("");
    let base_opt = extra_ctx
        .and_then(|m| m.get(root))
        .or_else(|| ledger_anchors.get(root));
    let Some(mut cur) = base_opt else {
        let mut known: Vec<&str> = ledger_anchors.keys().map(|s| s.as_str()).collect();
        if let Some(ex) = extra_ctx {
            for k in ex.keys() {
                if !known.contains(&k.as_str()) {
                    known.push(k.as_str());
                }
            }
        }
        known.sort_unstable();
        return Err(format!(
            "Unresolved anchor reference '{}' in '{}' (world '{}', known parts: [{}]). Record the referenced part with `part_id` first or pass an explicit numeric value.",
            raw,
            path,
            wf_id,
            known.join(", ")
        ));
    };
    for seg in segs {
        if let Ok(idx) = seg.parse::<usize>()
            && let Some(arr) = cur.as_array().and_then(|a| a.get(idx))
        {
            cur = arr;
            continue;
        }
        if let Some(next) = cur.get(seg) {
            cur = next;
        } else {
            return Err(format!(
                "Unresolved anchor field '{}' in '{}' (part '{}' has no field '{}'; valid anchor fields: base_y, top_y, roof_y, west_x, east_x, north_z, south_z, center, bounds, size).",
                raw, path, root, seg
            ));
        }
    }
    Ok(cur.clone())
}

pub(super) fn resolve_refs_recursive(
    val: &Value,
    path: &str,
    wf_id: &str,
    ledger_anchors: &HashMap<String, Value>,
    extra_ctx: Option<&HashMap<String, Value>>,
) -> Result<Value, String> {
    match val {
        Value::String(s) => {
            let t = s.trim();
            if t.starts_with('@') && t.len() >= 2 && !t.contains(' ') {
                return resolve_at_expr(t, path, wf_id, ledger_anchors, extra_ctx);
            }
            Ok(val.clone())
        }
        Value::Array(arr) => {
            let mut out = Vec::with_capacity(arr.len());
            for (i, item) in arr.iter().enumerate() {
                out.push(resolve_refs_recursive(
                    item,
                    &format!("{}[{}]", path, i),
                    wf_id,
                    ledger_anchors,
                    extra_ctx,
                )?);
            }
            Ok(Value::Array(out))
        }
        Value::Object(map) => {
            let mut out = serde_json::Map::with_capacity(map.len());
            for (k, v) in map {
                if is_prose_skip_key(k) {
                    out.insert(k.clone(), v.clone());
                } else {
                    let child = if path.is_empty() {
                        k.clone()
                    } else {
                        format!("{}.{}", path, k)
                    };
                    out.insert(
                        k.clone(),
                        resolve_refs_recursive(v, &child, wf_id, ledger_anchors, extra_ctx)?,
                    );
                }
            }
            Ok(Value::Object(out))
        }
        _ => Ok(val.clone()),
    }
}

#[derive(Default)]
pub(super) struct ReceiptExtras {
    pub(super) part: Option<Value>,
    pub(super) diff_summary: Option<Value>,
    pub(super) top_defects: Vec<Value>,
    pub(super) next: Vec<Value>,
    pub(super) coach: Option<Value>,
    pub(super) preview: Option<Value>,
    pub(super) data: Option<Value>,
}

/// Extract compact `receipt.v2` envelope from any MCP tool response (`Result<Value, String>`).
pub(super) fn pack_receipt_v2(
    id: Value,
    op: &str,
    ok: bool,
    verdict: &str,
    summary: String,
    extras: ReceiptExtras,
) -> Value {
    let ReceiptExtras {
        part,
        diff_summary,
        top_defects,
        next,
        coach,
        preview,
        data,
    } = extras;
    let mut env = json!({
        "id": id,
        "contract": "receipt.v2",
        "op": op,
        "ok": ok,
        "verdict": verdict,
        "summary": summary,
        "top_defects": top_defects.into_iter().take(5).collect::<Vec<_>>(),
        "next": next.into_iter().take(2).collect::<Vec<_>>(),
    });
    if let Some(p) = part {
        env["part"] = p;
    }
    if let Some(ds) = diff_summary {
        env["diff_summary"] = ds;
    }
    if let Some(c) = coach {
        env["coach"] = c;
    }
    if let Some(pv) = preview {
        env["preview"] = pv;
    }
    if let Some(d) = data {
        if let Some(ig) = d.get("ignored_args")
            && ig.as_array().map(|a| !a.is_empty()).unwrap_or(false)
        {
            env["ignored_args"] = ig.clone();
        }
        if let Some(al) = d.get("aliased_args")
            && al.as_object().map(|m| !m.is_empty()).unwrap_or(false)
        {
            env["aliased_args"] = al.clone();
        }
        if let Some(w) = d.get("warnings")
            && w.as_array().map(|a| !a.is_empty()).unwrap_or(false)
        {
            env["warnings"] = w.clone();
        }
        let s = serde_json::to_string(&d).unwrap_or_default();
        if s.len() <= 6000 {
            env["data"] = d;
        } else {
            // Preserve structured verdict/metrics/defects instead of dropping `data` altogether
            // (fixes `assert_craft_pass()` reading `data.verdict` on large audit_craft responses!).
            let mut compact = d.clone();
            if let Some(obj) = compact.as_object_mut() {
                // First strip oversized ASCII/array fields while keeping all structured telemetry
                for big_key in [
                    "ascii_skyline",
                    "skyline_ascii",
                    "ascii_front_elevation_xy",
                    "ascii_side_elevation_zy",
                    "ascii_plan_base_xz",
                    "ascii_plan_mid_xz",
                    "ascii_plan_upper_xz",
                    "vanilla_palette_by_cell",
                    "vanilla_palette_by_band",
                    "salient_regions",
                    "blocks",
                    "voxels",
                    "slice_rows",
                    "raw_output",
                ] {
                    if obj.remove(big_key).is_some() {
                        obj.insert("_truncated_ascii".into(), json!(true));
                    }
                }
                if let Some(arr) = obj.get_mut("clusters").and_then(|v| v.as_array_mut())
                    && arr.len() > 12
                {
                    arr.truncate(12);
                }
                if let Some(arr) = obj.get_mut("defects").and_then(|v| v.as_array_mut())
                    && arr.len() > 16
                {
                    arr.truncate(16);
                }
            }
            let cs = serde_json::to_string(&compact).unwrap_or_default();
            if cs.len() <= 8192 {
                env["data"] = compact;
                env["data_truncated_chars"] = json!(s.len());
            } else {
                // Ultimate bounded summary object: ALWAYS preserves verdict/score/grade/blocking_defects/export_allowed/path/ok/refspec!
                let mut essential = serde_json::Map::new();
                if let Some(src) = d.as_object() {
                    for keep in [
                        "ok",
                        "world_id",
                        "active_world_id",
                        "world_rev",
                        "world_uid",
                        "parts_count",
                        "arch_parts_count",
                        "snapshot",
                        "snapshot_consistent",
                        "verdict",
                        "export_allowed",
                        "audit_scope",
                        "defect_budget",
                        "structural_score",
                        "positive_axes",
                        "material_audit",
                        "geometry_audit",
                        "intent_report",
                        "refspec_report",
                        "refspec",
                        "refspec_path",
                        "refspec_sha256",
                        "image_sha256",
                        "refspec_diff_recorded",
                        "preset",
                        "images_mode",
                        "images",
                        "saved_path",
                        "saved_paths",
                        "architectural_structure",
                        "single_view_geometry",
                        "lighting_profile",
                        "depth_layers",
                        "albedo_debiased_palette",
                        "hull_computed",
                        "hull_status",
                        "degraded_to",
                        "refusal_reason",
                        "required_views",
                        "structure_only",
                        "derived_dims_whd",
                        "diff_metrics",
                        "winner",
                        "delta_structural_score",
                        "axes_delta",
                        "liveliness_score",
                        "liveliness_grade",
                        "message",
                        "summary",
                        "mode",
                        "bounds",
                        "path",
                        "filename",
                        "format",
                        "action_hints",
                        "metrics",
                        "ignored_args",
                        "aliased_args",
                        "warnings",
                    ] {
                        if let Some(v) = src.get(keep) {
                            essential.insert(keep.to_string(), v.clone());
                        }
                    }
                    let trim_defect = |item: &Value| -> Value {
                        let mut m = serde_json::Map::new();
                        for fk in [
                            "code",
                            "severity",
                            "blocking",
                            "message",
                            "auto_fixable",
                            "fix_tool",
                        ] {
                            if let Some(v) = item.get(fk) {
                                m.insert(fk.to_string(), v.clone());
                            }
                        }
                        if m.is_empty() {
                            item.clone()
                        } else {
                            Value::Object(m)
                        }
                    };
                    if let Some(bdefs) = src.get("blocking_defects").and_then(|v| v.as_array()) {
                        essential.insert(
                            "blocking_defects".to_string(),
                            Value::Array(bdefs.iter().take(8).map(trim_defect).collect()),
                        );
                    }
                    if let Some(defs) = src.get("defects").and_then(|v| v.as_array()) {
                        essential.insert(
                            "defects".to_string(),
                            Value::Array(defs.iter().take(10).map(trim_defect).collect()),
                        );
                    }
                }
                essential.insert("truncated".to_string(), json!(true));
                essential.insert("original_chars".to_string(), json!(s.len()));
                env["data"] = Value::Object(essential);
                env["data_truncated_chars"] = json!(s.len());
            }
        }
    }
    env
}

/// Extract parsed JSON body from an MCP `tools/call` result (finding the `type=='text'` item
/// regardless of leading `type=='image'` blocks so megabytes of base64 NEVER leak into TCP `data`).
pub(super) fn parse_mcp_tool_text(mcp_res: &Value) -> Value {
    if let Some(arr) = mcp_res.get("content").and_then(|c| c.as_array()) {
        let mut image_count = 0usize;
        let mut parsed_text: Option<Value> = None;
        for item in arr {
            match item.get("type").and_then(|t| t.as_str()) {
                Some("image") => image_count += 1,
                _ => {
                    if parsed_text.is_none()
                        && let Some(txt) = item.get("text").and_then(|v| v.as_str())
                    {
                        parsed_text = Some(
                            serde_json::from_str::<Value>(txt)
                                .unwrap_or_else(|_| json!({ "text": txt })),
                        );
                    }
                }
            }
        }
        if let Some(mut val) = parsed_text {
            if image_count > 0
                && let Some(obj) = val.as_object_mut()
            {
                obj.entry("inline_images_omitted_on_tcp".to_string())
                    .or_insert_with(|| json!(image_count));
            }
            return val;
        }
        if image_count > 0 {
            return json!({
                "ok": true,
                "inline_images_omitted_on_tcp": image_count,
                "message": "MCP tool returned image blocks only; pass `images='paths'` to receive saved PNG paths."
            });
        }
    }
    mcp_res.clone()
}
