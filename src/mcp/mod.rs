//! Ouranix MCP Server & Tool Dispatch Engine
//!
//! Modularized into cohesive sub-modules:
//! - `manifest`: canonical JSON Schema definitions (`src/mcp/manifest.json`)
//! - `protocol`: JSON-RPC 2.0 single/batch transport, version negotiation, capture dedup & pitfall guards
//! - `dispatch_build`: world lifecycle, terrain, structures, block entities, annotations & undo/redo
//! - `tool_template`: 3-tier asset/detail library, invariant clustering & prompt perturbation
//! - `tool_camera`: camera views, Render Studio, multi-view vision & block-state previews
//! - `dispatch_io`: OVOX/world/schematic import-export, MapArt, mods & display entities

pub mod contracts;
mod dispatch_build;
mod dispatch_io;
pub use ouranix_mcp::errors;
pub use ouranix_mcp::manifest;
pub mod mutation;
mod protocol;
pub use ouranix_mcp::registry;
mod tool_camera;
mod tool_template;

#[cfg(test)]
mod tests;

pub use errors::{StructuredToolError, classify_tool_error};
pub use manifest::{CANONICAL_TOOL_COUNT, tools_manifest, tools_manifest_count};
pub use mutation::MutationLedger;
pub use protocol::{
    CaptureDedupCache, McpDomainFilter, canonical_tool_name, execute_tool,
    execute_tool_with_profile, handle_mcp_jsonrpc_with_options, handle_mcp_jsonrpc_with_profile,
    handle_mcp_payload, handle_mcp_payload_with_options, handle_mcp_payload_with_profile,
    negotiate_protocol_version, progressive_tools_count,
};
pub use registry::CONTRACT_VERSION;

use crate::server::AppState;
use serde_json::{Value, json};
use std::sync::Arc;

pub(super) fn text_ok(v: Value) -> Value {
    json!({
        "content": [{ "type": "text", "text": serde_json::to_string_pretty(&v).unwrap_or_default() }]
    })
}

pub(super) async fn execute_tool_inner(
    state: Arc<AppState>,
    tool: &str,
    args: &Value,
    query_world: Option<&str>,
) -> Result<Value, String> {
    let arg_world = args
        .get("world_id")
        .and_then(|v| v.as_str())
        .or(query_world);
    let resolved_owned;
    let eff_args: &Value = if contracts::has_unresolved_at_ref(args) {
        let wf = state.workflows.get_or_create(arg_world, None);
        let uid = wf.world.read().uid;
        resolved_owned = state
            .tcp_part_ledger
            .resolve_world_part_refs(&wf.id, uid, args, None)?;
        &resolved_owned
    } else {
        args
    };
    contracts::validate_tool_args(tool, eff_args)?;
    let arg_world = eff_args
        .get("world_id")
        .and_then(|v| v.as_str())
        .or(query_world);
    let agent_id = eff_args.get("agent_id").and_then(|v| v.as_str());

    match tool {
        "ouranix_design_choice" => handle_design_choice(state, eff_args, arg_world).await,
        "ouranix_template" => {
            tool_template::handle_template(state, eff_args, arg_world, agent_id).await
        }
        "ouranix_capture_camera" => {
            tool_camera::handle_capture_camera(state, eff_args, arg_world).await
        }
        _ if dispatch_build::handles(tool) => {
            dispatch_build::dispatch(state, tool, eff_args, arg_world, agent_id).await
        }
        _ if dispatch_io::handles(tool) => {
            dispatch_io::dispatch(state, tool, eff_args, arg_world, agent_id).await
        }
        _ => Err(protocol::suggest_similar_tools(tool)),
    }
}

async fn handle_design_choice(
    state: Arc<AppState>,
    args: &Value,
    arg_world: Option<&str>,
) -> Result<Value, String> {
    let action = args
        .get("action")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    match action.as_str() {
        "draft" => {
            let mut req: crate::variants::DraftVariantsReq =
                serde_json::from_value(args.clone())
                    .map_err(|e| format!("Invalid draft parameters: {}", e))?;
            if req.world_id.is_none() {
                req.world_id = arg_world.map(|s| s.to_string());
            }
            let inspect = args
                .get("inspect")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let (payload, thumbs) =
                crate::decisions::run_draft_variants(state, req, arg_world).await?;
            if !inspect || thumbs.is_empty() {
                return Ok(text_ok(payload));
            }
            let mut content = vec![json!({
                "type": "text",
                "text": serde_json::to_string_pretty(&payload).unwrap_or_default()
            })];
            for (name, data_url) in thumbs {
                if let Some(b64) = data_url.strip_prefix("data:image/jpeg;base64,") {
                    content
                        .push(json!({ "type": "text", "text": format!("[Thumbnail] {}", name) }));
                    content.push(json!({ "type": "image", "data": b64, "mimeType": "image/jpeg" }));
                }
            }
            Ok(json!({ "content": content }))
        }
        "ask" => {
            let (_rec, resp) = crate::decisions::run_ask_decision(&state, args, arg_world)?;
            Ok(text_ok(resp))
        }
        "await" => {
            let id = args
                .get("decision_id")
                .or_else(|| args.get("id"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            if id.is_empty() {
                return Err("Missing required parameter `decision_id` for action='await'.".into());
            }
            let timeout_ms = args
                .get("timeout_ms")
                .and_then(|v| v.as_u64())
                .unwrap_or(30_000);
            let Some(rec) = state
                .workflows
                .decisions
                .await_decision(id, timeout_ms)
                .await
            else {
                return Err(format!("Decision '{}' not found", id));
            };
            let compact = rec.compact_json(state.port);
            let timed_out = rec.status == "pending";
            let hint = if timed_out {
                format!(
                    "Decision '{}' is still pending after {}ms. Call `ouranix_design_choice(action=\"await\", decision_id=\"{}\")` again or ask the user directly in chat with {}.",
                    rec.id,
                    timeout_ms.clamp(200, 120_000),
                    rec.id,
                    compact["studio_url"].as_str().unwrap_or("")
                )
            } else {
                "Decision resolved; inspect chosen_variant_id and audit_after to continue refining."
                    .to_string()
            };
            Ok(text_ok(json!({
                "ok": true,
                "action": "await",
                "decision_id": rec.id,
                "status": rec.status,
                "timed_out": timed_out,
                "studio_url": compact["studio_url"],
                "chosen_index": rec.chosen_index,
                "chosen_variant_id": rec.chosen_variant_id,
                "chosen_by": rec.chosen_by,
                "reason": rec.reason,
                "diverged_from_audit": rec.diverged_from_audit,
                "audit_after": rec.audit_after,
                "hint": hint,
                "decision": compact,
            })))
        }
        "answer" => {
            let id = args
                .get("decision_id")
                .or_else(|| args.get("id"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            if id.is_empty() {
                return Err("Missing required parameter `decision_id` for action='answer'.".into());
            }
            let choice = args
                .get("choice")
                .or_else(|| args.get("index"))
                .and_then(|v| v.as_u64())
                .map(|n| n as usize);
            let variant_id = args
                .get("variant_id")
                .and_then(|v| v.as_str())
                .map(|s| s.trim())
                .filter(|s| !s.is_empty());
            let by = args
                .get("by")
                .and_then(|v| v.as_str())
                .unwrap_or("human_chat");
            let reason = args
                .get("reason")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let prune_others = args
                .get("prune_others")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let (_rec, resp) = crate::decisions::run_answer_decision(
                state,
                id,
                choice,
                variant_id,
                by,
                reason,
                prune_others,
                false,
            )
            .await
            .map_err(|e| e.message())?;
            Ok(text_ok(resp))
        }
        "cancel" => {
            let id = args
                .get("decision_id")
                .or_else(|| args.get("id"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            if id.is_empty() {
                return Err("Missing required parameter `decision_id` for action='cancel'.".into());
            }
            let (_rec, resp) =
                crate::decisions::run_cancel_decision(&state, id).map_err(|e| e.message())?;
            Ok(text_ok(resp))
        }
        "list" => {
            let wid = args.get("world_id").and_then(|v| v.as_str()).or(arg_world);
            let wf = state.workflows.get_or_create(wid, None);
            let (variants, active_id) = {
                let w = wf.world.read();
                let act = w.active_variant_id.clone();
                let list: Vec<Value> = w
                    .variants
                    .iter()
                    .map(|v| v.compact_json(act.as_deref()))
                    .collect();
                (list, act)
            };
            let decisions: Vec<Value> = state
                .workflows
                .decisions
                .list_all(Some(&wf.id))
                .into_iter()
                .take(16)
                .map(|d| d.compact_json(state.port))
                .collect();
            Ok(text_ok(json!({
                "ok": true,
                "action": "list",
                "world_id": wf.id,
                "active_variant_id": active_id,
                "variant_count": variants.len(),
                "variants": variants,
                "decisions": decisions,
            })))
        }
        other => Err(format!(
            "Unknown action '{}' for ouranix_design_choice; expected draft | ask | await | answer | cancel | list.",
            other
        )),
    }
}
