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
pub mod errors;
mod manifest;
mod protocol;
mod tool_camera;
mod tool_template;

#[cfg(test)]
mod tests;

pub use errors::{StructuredToolError, classify_tool_error};
pub use manifest::{CANONICAL_TOOL_COUNT, tools_manifest, tools_manifest_count};
pub use protocol::{
    CaptureDedupCache, McpDomainFilter, canonical_tool_name, execute_tool,
    execute_tool_with_profile, handle_mcp_jsonrpc_with_options, handle_mcp_jsonrpc_with_profile,
    handle_mcp_payload, handle_mcp_payload_with_options, handle_mcp_payload_with_profile,
    negotiate_protocol_version, progressive_tools_count,
};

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
