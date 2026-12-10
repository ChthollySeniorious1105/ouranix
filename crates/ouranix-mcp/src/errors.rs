// Copyright (c) 2026 Ouranix Contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Structured, machine-readable MCP tool error codes (`{ code, message, fix }`).
//!
//! Weak/fast LLM models struggle with prose error walls, but reliably parse a short uppercase
//! `code` + single actionable `fix`. Every failure across all 51 MCP tools is normalized into a
//! `StructuredToolError` while preserving the full diagnostic `message`.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const ERROR_DOCS_URL: &str = "http://127.0.0.1:7860/manual#errors";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StructuredToolError {
    pub code: &'static str,
    pub message: String,
    pub fix: String,
    pub location: String,
    pub doc_url: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
}

impl StructuredToolError {
    pub fn to_error_object(&self) -> Value {
        json!({
            "code": self.code,
            "message": self.message,
            "fix": self.fix,
            "where": self.location,
            "doc_url": self.doc_url,
        })
    }

    pub fn to_mcp_text_json(&self) -> String {
        let mut obj = serde_json::Map::new();
        obj.insert("ok".into(), json!(false));
        obj.insert("code".into(), json!(self.code));
        obj.insert("message".into(), json!(self.message));
        obj.insert("fix".into(), json!(self.fix));
        obj.insert("where".into(), json!(self.location));
        obj.insert("doc_url".into(), json!(self.doc_url));
        if let Some(ref t) = self.tool
            && !t.is_empty()
        {
            obj.insert("tool".into(), json!(t));
        }
        serde_json::to_string(&Value::Object(obj)).unwrap_or_else(|_| self.message.clone())
    }
}

/// Extract an embedded `Fix Hint:` / `Example:` / `Did you mean` snippet if the raw error already provides one.
fn extract_inline_fix(raw: &str) -> Option<String> {
    for marker in ["Fix Hint:", "Fix Hint for", "Did you mean", "Example:"] {
        if let Some(idx) = raw.find(marker) {
            let tail = raw[idx..].trim();
            if !tail.is_empty() {
                return Some(tail.to_string());
            }
        }
    }
    None
}

/// Classify any MCP tool error string into a stable `{ code, message, fix }` triplet.
pub fn classify_tool_error(tool: &str, raw_err: &str) -> StructuredToolError {
    let msg = raw_err.trim().to_string();
    let lc = msg.to_ascii_lowercase();
    let inline_fix = extract_inline_fix(&msg);

    let (code, default_fix): (&'static str, String) = if msg.starts_with("Unknown Ouranix tool ") {
        (
            "UNKNOWN_TOOL",
            inline_fix.clone().unwrap_or_else(|| {
                "Call `ouranix_discover_tools` or `tools/list` to inspect valid `ouranix_*` tool names."
                    .to_string()
            }),
        )
    } else if lc.contains("op_id_conflict") {
        (
            "OP_ID_CONFLICT",
            "Reuse the original identical arguments to replay this `op_id`, or generate a fresh `op_id` for a different mutation."
                .to_string(),
        )
    } else if lc.contains("op_in_progress") {
        (
            "OP_IN_PROGRESS",
            "Wait for the concurrent in-flight call with this `op_id` to finish, then retry with the same `op_id`."
                .to_string(),
        )
    } else if lc.contains("revision_conflict") {
        (
            "REVISION_CONFLICT",
            "Call `ouranix_world_info` to read the latest `revision`, reconcile changes, and retry with the updated `expected_revision`."
                .to_string(),
        )
    } else if lc.contains("dry_run_unsupported") {
        (
            "DRY_RUN_UNSUPPORTED",
            "Remove `dry_run: true` for external side-effect tools (exports/imports/lifecycle); `dry_run` is supported on reversible world-voxel transaction tools."
                .to_string(),
        )
    } else if lc.contains("already answered") && lc.contains("decision") {
        (
            "DECISION_ALREADY_ANSWERED",
            "This decision was already resolved by the other endpoint (Studio UI or chat). Call `ouranix_design_choice(action=\"list\")` to inspect the committed variant."
                .to_string(),
        )
    } else if lc.contains("already cancelled") && lc.contains("decision") {
        (
            "DECISION_CANCELLED",
            "This decision was cancelled. Create a new choice with `ouranix_design_choice(action=\"ask\")` if still needed."
                .to_string(),
        )
    } else if lc.contains("decision '") && lc.contains("not found") {
        (
            "DECISION_NOT_FOUND",
            "Call `ouranix_design_choice(action=\"list\")` to inspect active decision IDs, or create a new one with `action=\"ask\"`."
                .to_string(),
        )
    } else if lc.contains("region conflict")
        || lc.contains("region lock")
        || lc.contains("claimed by")
        || lc.contains("locked by agent")
    {
        (
            "REGION_LOCKED",
            "Call `ouranix_list_regions` to inspect active locks, pass the owning `agent_id`, or release the region via `ouranix_release_region`."
                .to_string(),
        )
    } else if lc.contains("unresolved anchor reference")
        || lc.contains("unknown anchor")
        || (lc.contains("@") && (lc.contains("part") || lc.contains("anchor")))
    {
        (
            "AT_REF_UNRESOLVED",
            "Record the referenced part with `part_id` before referencing `@<part_id>.top_y` / `@<part_id>.roof_y`, or pass an explicit numeric coordinate."
                .to_string(),
        )
    } else if lc.contains("unknown block")
        || lc.contains("invalid block")
        || lc.contains("unrecognized block")
        || lc.contains("unknown blockstate")
        || lc.contains("invalid blockstate")
        || lc.contains("invalid material")
    {
        (
            "BLOCK_UNKNOWN",
            "Use a valid Minecraft Java block ID (e.g. `stone_bricks`, `oak_planks`, `deepslate_tiles`), or query available vanilla/mod blocks via `ouranix_list_mod_blocks`."
                .to_string(),
        )
    } else if lc.contains("exceeds max")
        || lc.contains("too large")
        || lc.contains("max_fill_box_volume")
        || lc.contains("max_bounds_scan_volume")
        || lc.contains("volume limit")
        || lc.contains("exceeds limit")
        || lc.contains("payload too large")
        || lc.contains("exceeds 256")
        || lc.contains("too many blocks")
    {
        (
            "SIZE_TOO_LARGE",
            "Shrink the bounding box / dimensions / radius or split the build into smaller tiled regions."
                .to_string(),
        )
    } else if lc.contains("non-positive dimension")
        || lc.contains("dimensions must be > 0")
        || lc.contains("out of range")
        || lc.contains("out of world")
        || lc.contains("outside world height")
        || lc.contains("invalid bounds")
        || lc.contains("expected 6")
        || lc.contains("min_y") && lc.contains("max_y")
    {
        (
            "COORDINATES_OUT_OF_RANGE",
            "Ensure all size dimensions (`w`, `h`, `d`, `r`, `rx`, `rz`) are positive numbers, `bounds` has 6 ints `[x0,y0,z0,x1,y1,z1]`, and Y stays within world height limits."
                .to_string(),
        )
    } else if lc.contains("unknown structure kind")
        || lc.contains("unknown kind")
        || lc.contains("unsupported kind")
        || (tool == "ouranix_build_structure" && lc.contains("kind") && lc.contains("did you mean"))
    {
        (
            "UNKNOWN_KIND",
            inline_fix.clone().unwrap_or_else(|| {
                "Pass a supported `kind` (e.g. `hall_box`, `parametric_roof`, `east_asian_roof`, `plinth`, `cyl_tower`, `tree`, `interior_structure`, `cga_facade`)."
                    .to_string()
            }),
        )
    } else if lc.contains("unknown action")
        || lc.contains("unsupported action")
        || lc.contains("unknown mode")
        || lc.contains("unsupported mode")
        || lc.contains("invalid mode")
        || lc.contains("invalid action")
    {
        (
            "UNKNOWN_ACTION",
            inline_fix.clone().unwrap_or_else(|| {
                format!(
                    "Check allowed `action`/`mode` values for `{}` via `ouranix_discover_tools`.",
                    tool
                )
            }),
        )
    } else if lc.contains("missing required")
        || lc.contains("provide either")
        || lc.contains("is required")
        || lc.contains("must specify")
    {
        (
            "MISSING_REQUIRED_PARAM",
            inline_fix.clone().unwrap_or_else(|| {
                format!(
                    "Supply all required parameters for `{}`; call `ouranix_discover_tools` to inspect its schema.",
                    tool
                )
            }),
        )
    } else if lc.contains("expected a json object") || lc.contains("invalid json") {
        (
            "INVALID_JSON_ARGS",
            "Pass tool `arguments` as a valid JSON object `{ ... }`.".to_string(),
        )
    } else if lc.contains("path traversal")
        || lc.contains("outside workspace")
        || lc.contains("control char")
        || lc.contains("option injection")
        || lc.contains("reserved name")
        || lc.contains("confined")
        || lc.contains("forbidden path")
        || (lc.contains("not allowed") && lc.contains("remote"))
    {
        (
            "PATH_FORBIDDEN",
            "Use a clean relative path inside the Ouranix data/workspace directory without `..`, control characters, or leading `-`."
                .to_string(),
        )
    } else if lc.contains("ffmpeg") {
        (
            "FFMPEG_MISSING",
            "Install FFmpeg (Windows: `winget install Gyan.FFmpeg`, macOS: `brew install ffmpeg`, Linux: `sudo apt install ffmpeg`) and verify with `ouranix doctor`."
                .to_string(),
        )
    } else if lc.contains("craft gate")
        || lc.contains("export gate")
        || lc.contains("weak_mode_craft_gate")
    {
        (
            "CRAFT_GATE_FAILED",
            "Run `ouranix_resolve_world`, inspect with `ouranix_inspect_region(mode='audit_craft')`, fix blocking defects with `ouranix_fix`, then retry export."
                .to_string(),
        )
    } else if lc.contains("part '") && lc.contains("not found")
        || lc.contains("unknown part_id")
        || lc.contains("no part named")
    {
        (
            "PART_NOT_FOUND",
            "List existing named parts first (`ouranix_world_info` or TCP `parts`) and pass a recorded `part_id`."
                .to_string(),
        )
    } else if lc.contains("workflow '") && lc.contains("not found")
        || lc.contains("world '") && lc.contains("not found")
        || lc.contains("no saved snapshot")
    {
        (
            "WORLD_NOT_FOUND",
            "Call `ouranix_list_worlds` to view existing world IDs or create one via `ouranix_new_world`."
                .to_string(),
        )
    } else if lc.contains("world is empty")
        || lc.contains("0 non-air blocks")
        || lc.contains("empty world")
        || lc.contains("nothing to render")
        || lc.contains("nothing to export")
    {
        (
            "WORLD_EMPTY",
            "Place blocks first (`ouranix_sculpt_terrain`, `ouranix_build_structure`, or `ouranix_fill_box`) before rendering, auditing, or exporting."
                .to_string(),
        )
    } else if lc.contains("does not exist")
        || lc.contains("no such file")
        || lc.contains("not found on disk")
        || lc.contains("cannot find the file")
        || lc.contains("cannot find the path")
    {
        (
            "FILE_NOT_FOUND",
            "Verify the file/directory path exists on disk and run `ouranix doctor` to check the active `data_dir`."
                .to_string(),
        )
    } else if lc.contains("strictly opt-in")
        || lc.contains("opt-in")
        || lc.contains("explicitly enabled")
    {
        (
            "OPT_IN_DISABLED",
            "This capability is opt-in by design; only invoke it when explicitly requested by the user."
                .to_string(),
        )
    } else if tool == "ouranix_eval_sculpt"
        || lc.contains("rhai")
        || lc.contains("script error")
        || lc.contains("operations limit")
    {
        (
            "RHAI_SCRIPT_ERROR",
            "Fix the Rhai script syntax/runtime error or reduce loop iteration count; use `set(x,y,z,block)` / `fill(...)` helpers."
                .to_string(),
        )
    } else if tool == "ouranix_import_mod"
        || lc.contains("mod jar")
        || lc.contains("resource pack")
        || lc.contains("resourcepack")
    {
        (
            "MOD_LOAD_FAILED",
            "Verify the `.jar` / resource pack `.zip` is valid and readable inside `mods/` or `resourcepacks/`."
                .to_string(),
        )
    } else if lc.contains("session.lock")
        || lc.contains("cross-version")
        || tool.starts_with("ouranix_export_")
    {
        (
            "EXPORT_FAILED",
            "Verify target world is non-empty, destination directory is writable, MC version matches, and Minecraft is not holding `session.lock`."
                .to_string(),
        )
    } else if lc.contains("invalid arguments for")
        || lc.contains("invalid type")
        || lc.contains("expected integer")
        || lc.contains("expected number")
        || lc.contains("expected array")
        || lc.contains("expected string")
        || lc.contains("expected bool")
        || lc.contains("invalid args for")
    {
        (
            "INVALID_PARAM_TYPE",
            inline_fix.clone().unwrap_or_else(|| {
                format!(
                    "Check parameter names and JSON value types for `{}` via `ouranix_discover_tools`.",
                    tool
                )
            }),
        )
    } else if lc.contains("permission denied")
        || lc.contains("create dir failed")
        || lc.contains("write ") && lc.contains("failed")
        || lc.contains("read ") && lc.contains("failed")
    {
        (
            "IO_ERROR",
            "Check file permissions and available disk space; run `ouranix doctor` to verify `data_dir` writability."
                .to_string(),
        )
    } else if lc.contains("invalid ") || lc.contains("use '") {
        (
            "INVALID_PARAMS",
            inline_fix.clone().unwrap_or_else(|| {
                format!(
                    "Inspect the required and optional parameters of `{}` via `ouranix_discover_tools`.",
                    tool
                )
            }),
        )
    } else {
        (
            "INTERNAL_ERROR",
            inline_fix.clone().unwrap_or_else(|| {
                "Inspect the error message, verify world state with `ouranix_world_info`, or run `ouranix diag` to capture a diagnostic bundle."
                    .to_string()
            }),
        )
    };

    let location = if tool.is_empty() {
        format!("mcp:{}", code.to_ascii_lowercase())
    } else {
        format!("mcp:{}:{}", tool, code.to_ascii_lowercase())
    };
    StructuredToolError {
        code,
        message: msg,
        fix: inline_fix.unwrap_or(default_fix),
        location,
        doc_url: ERROR_DOCS_URL,
        tool: if tool.is_empty() {
            None
        } else {
            Some(tool.to_string())
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_classify_tool_error_covers_key_codes() {
        assert_eq!(
            classify_tool_error("ouranix_bogus", "Unknown Ouranix tool 'ouranix_bogus'.").code,
            "UNKNOWN_TOOL"
        );
        assert_eq!(
            classify_tool_error(
                "ouranix_fill_box",
                "Fill volume 99999999 exceeds MAX_FILL_BOX_VOLUME limit"
            )
            .code,
            "SIZE_TOO_LARGE"
        );
        assert_eq!(
            classify_tool_error("ouranix_fill_box", "Unknown block 'not_a_real_block'").code,
            "BLOCK_UNKNOWN"
        );
        assert_eq!(
            classify_tool_error(
                "ouranix_fill_box",
                "Region conflict: area is claimed by agent 'builder_a'"
            )
            .code,
            "REGION_LOCKED"
        );
        assert_eq!(
            classify_tool_error(
                "ouranix_build_structure",
                "Unresolved anchor reference '@hall.roof_y' in parameter 'y'"
            )
            .code,
            "AT_REF_UNRESOLVED"
        );
        assert_eq!(
            classify_tool_error(
                "ouranix_capture_camera",
                "ffmpeg executable not found on PATH"
            )
            .code,
            "FFMPEG_MISSING"
        );
        let e = classify_tool_error(
            "ouranix_fill_box",
            "Invalid args for 'ouranix_fill_box': missing required corner keys [\"x0\"]. Example: {\"x0\":0}",
        );
        assert_eq!(e.code, "MISSING_REQUIRED_PARAM");
        assert!(e.fix.contains("Example:"));
        let txt = e.to_mcp_text_json();
        let parsed: Value = serde_json::from_str(&txt).unwrap();
        assert_eq!(parsed["code"], "MISSING_REQUIRED_PARAM");
        assert_eq!(parsed["ok"], false);
        assert!(parsed["fix"].as_str().unwrap().contains("Example:"));
        assert_eq!(
            parsed["where"],
            "mcp:ouranix_fill_box:missing_required_param"
        );
        assert_eq!(parsed["doc_url"], ERROR_DOCS_URL);

        for (raw, expected) in [
            ("op_id_conflict: already committed", "OP_ID_CONFLICT"),
            ("op_in_progress: concurrent write", "OP_IN_PROGRESS"),
            ("revision_conflict: world at 5", "REVISION_CONFLICT"),
            (
                "dry_run_unsupported: export side effects",
                "DRY_RUN_UNSUPPORTED",
            ),
        ] {
            let se = classify_tool_error("ouranix_fill_box", raw);
            assert_eq!(se.code, expected);
            assert!(!se.location.is_empty());
            assert_eq!(se.doc_url, ERROR_DOCS_URL);
        }
    }
}
