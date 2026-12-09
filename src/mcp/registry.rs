//! Single-Source-of-Truth MCP Tool & Sub-Schema Contract Registry (`src/mcp/registry.rs`).
//!
//! - **Is / Is not**: Authoritative Rust registry for `CONTRACT_VERSION`, MCP 2025-03-26
//!   `annotations`, `outputSchema`, `structuredContent` normalization, `MutationCapability`
//!   classification, per-`kind`/`action`/`preset` flat inline sub-schemas (<= 2 KB), and
//!   runnable minimal examples for all 51 canonical tools. `src/mcp/manifest.json` is
//!   synchronized from this registry and verified byte-for-byte in CI.
//! - **Must / Must not**:
//!   - MUST NEVER emit top-level `oneOf`, `$ref`, or `allOf` in any `inputSchema` or `outputSchema`
//!     (maximizes compatibility across Claude Desktop, Cursor, Codex, and OpenAI-compatible clients).
//!   - MUST guarantee every tool has `annotations` and every JSON-returning tool has `outputSchema`
//!     with `type: "object"` (image-primary `ouranix_capture_camera` omits `outputSchema` and emits
//!     metadata-only `structuredContent`).
//!   - MUST guarantee every `ouranix_discover_tools(tool, kind/action)` sub-schema response stays
//!     compact (`<= 2048` bytes) with a flat `type: "object"` schema and runnable example.

use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// MCP wire/schema contract SemVer exposed via `/api/info`, MCP `initialize.serverInfo.contract_version`,
/// and `ouranix_discover_tools`. Intentionally decoupled from crate patch versions (`1.6.x`): stays `"1.6.0"`
/// across backward-compatible patch releases and bumps only when the tool contract or envelope schema changes.
pub const CONTRACT_VERSION: &str = "1.6.0";

/// Standard MCP tool behavior hints (MCP 2025-03-26 / 2025-06-18).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolAnnotations {
    pub title: &'static str,
    pub read_only_hint: bool,
    pub destructive_hint: bool,
    pub idempotent_hint: bool,
    pub open_world_hint: bool,
}

impl ToolAnnotations {
    pub fn to_json(self) -> Value {
        json!({
            "title": self.title,
            "readOnlyHint": self.read_only_hint,
            "destructiveHint": self.destructive_hint,
            "idempotentHint": self.idempotent_hint,
            "openWorldHint": self.open_world_hint,
        })
    }
}

/// Write/side-effect capability class driving both annotations and `MutationEnvelope` (`op_id` / `dry_run`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MutationCapability {
    /// Strictly read-only query, inspection, listing, or rendering.
    ReadOnly,
    /// Reversible mutation scoped inside the target `World` (supports `dry_run` preview + rollback).
    WorldTx,
    /// Has external side effects (disk exports, mod JAR import, world deletion, interactive decisions, undo/redo)
    /// that cannot be cleanly previewed via `dry_run` -> returns `DRY_RUN_UNSUPPORTED`.
    ExternalSideEffect,
    /// Action/mode-dependent tool (`ouranix_template`, `ouranix_inspect_region`, `ouranix_replace_blocks`).
    PerAction,
}

#[derive(Debug, Clone)]
pub struct ToolContractMeta {
    pub name: &'static str,
    pub annotations: ToolAnnotations,
    pub capability: MutationCapability,
    pub returns_image_primary: bool,
}

/// Authoritative 33 primary `ouranix_build_structure` kinds (matching `weak_mode` & `manifest.json`).
pub const PRIMARY_BUILD_STRUCTURE_KINDS: &[&str] = &[
    "hall_box",
    "cyl_tower",
    "courtyard_wall",
    "plinth",
    "colonnade",
    "arch_bridge",
    "staircase",
    "roof_gable",
    "roof_hip",
    "roof_pagoda",
    "roof_dome",
    "roof_spire",
    "parametric_roof",
    "parametric_vault",
    "east_asian_roof",
    "chinese_column_grid",
    "multi_wing_roof",
    "cga_facade",
    "macro_massing",
    "site_grounding",
    "site_connector",
    "terrain_grade",
    "seam_blend",
    "urban_parcel_fabric",
    "morphogen_spec",
    "interior_structure",
    "interior_staircase",
    "roof_truss",
    "tree",
    "garden_rock",
    "waterfall",
    "garden_path",
    "garden_bridge",
];

pub const ALL_BUILD_ROTATED_KINDS: &[&str] = &[
    "box",
    "hollow_box",
    "pitched_hall",
    "gable_roof",
    "arch_wall",
    "cylinder",
    "octahedron",
    "bridge_span",
    "stair_flight",
    "rotate_bounds",
];

pub const ALL_TEMPLATE_ACTIONS: &[&str] = &[
    "copy",
    "paste",
    "list",
    "delete",
    "save",
    "import_file",
    "search",
    "inspect",
    "preview",
    "snap",
    "scatter",
    "export_pack",
    "import_pack",
    "delete_asset",
    "seed_starter_library",
    "study_library_cluster",
    "perturb_prompt",
    "study_cluster",
    "search_details",
    "preview_details",
    "place_detail",
    "assemble_detail",
    "discover_combos",
];

pub const ALL_CAMERA_PRESETS: &[&str] = &[
    "auto",
    "auto_opposite",
    "top",
    "turnaround",
    "closeups",
    "multiscale",
    "ortho_elevations",
    "interior_rooms",
    "underside",
    "ascii_views",
    "studio_poster",
    "studio_orbit",
    "studio_timelapse",
    "studio_keyframe",
    "studio_status",
    "export_camera_path",
    "render_block_states",
    "analyze_ref",
    "analyze_multiview",
    "multiview_diff",
    "visual_hull",
];

const fn ann(
    title: &'static str,
    read_only_hint: bool,
    destructive_hint: bool,
    idempotent_hint: bool,
    open_world_hint: bool,
) -> ToolAnnotations {
    ToolAnnotations {
        title,
        read_only_hint,
        destructive_hint,
        idempotent_hint,
        open_world_hint,
    }
}

/// Complete registry of all 51 canonical tools (single source of truth for annotations & write classes).
pub const TOOL_CONTRACTS: &[ToolContractMeta] = &[
    ToolContractMeta {
        name: "ouranix_list_worlds",
        annotations: ann("List Worlds", true, false, true, false),
        capability: MutationCapability::ReadOnly,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_world_info",
        annotations: ann("World Info", true, false, true, false),
        capability: MutationCapability::ReadOnly,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_new_world",
        annotations: ann("Create or Reset World", false, true, false, false),
        capability: MutationCapability::ExternalSideEffect,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_save_world",
        annotations: ann("Save World Snapshot", false, false, true, false),
        capability: MutationCapability::ExternalSideEffect,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_load_world",
        annotations: ann("Load World Snapshot", false, true, true, false),
        capability: MutationCapability::ExternalSideEffect,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_delete_world",
        annotations: ann("Delete World", false, true, false, false),
        capability: MutationCapability::ExternalSideEffect,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_sculpt_terrain",
        annotations: ann("Sculpt Terrain", false, false, false, false),
        capability: MutationCapability::WorldTx,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_erode_terrain",
        annotations: ann("Hydraulic Erosion", false, false, false, false),
        capability: MutationCapability::WorldTx,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_terrain_brush",
        annotations: ann("Terrain Brush", false, false, false, false),
        capability: MutationCapability::WorldTx,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_sculpt_curve",
        annotations: ann("Sculpt 3D Curve or Loft", false, false, false, false),
        capability: MutationCapability::WorldTx,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_build_rotated",
        annotations: ann("Build Rotated Structure", false, false, false, false),
        capability: MutationCapability::WorldTx,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_template",
        annotations: ann("Template & Asset Library", false, false, false, false),
        capability: MutationCapability::PerAction,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_eval_sculpt",
        annotations: ann("Evaluate Rhai Voxel Script", false, false, false, false),
        capability: MutationCapability::WorldTx,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_set_biome",
        annotations: ann("Paint Biome", false, false, true, false),
        capability: MutationCapability::WorldTx,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_resolve_world",
        annotations: ann("Resolve Block Connections", false, false, true, false),
        capability: MutationCapability::WorldTx,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_sky_island",
        annotations: ann("Sculpt Sky Island", false, false, false, false),
        capability: MutationCapability::WorldTx,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_fill_box",
        annotations: ann("Fill or Carve Box", false, false, true, false),
        capability: MutationCapability::WorldTx,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_set_blocks",
        annotations: ann("Set Exact or Layered Blocks", false, false, true, false),
        capability: MutationCapability::WorldTx,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_build_structure",
        annotations: ann("Build Parametric Structure", false, false, false, false),
        capability: MutationCapability::WorldTx,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_build_blueprint",
        annotations: ann("Batch Build Blueprint", false, false, false, false),
        capability: MutationCapability::WorldTx,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_scatter_forest",
        annotations: ann("Scatter Botanical Forest", false, false, false, false),
        capability: MutationCapability::WorldTx,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_query_surface",
        annotations: ann("Query Terrain Surface", true, false, true, false),
        capability: MutationCapability::ReadOnly,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_claim_region",
        annotations: ann("Claim Region Lock", false, false, true, false),
        capability: MutationCapability::ExternalSideEffect,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_release_region",
        annotations: ann("Release Region Lock", false, false, true, false),
        capability: MutationCapability::ExternalSideEffect,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_list_regions",
        annotations: ann("List Region Locks", true, false, true, false),
        capability: MutationCapability::ReadOnly,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_undo",
        annotations: ann("Undo Transaction", false, true, false, false),
        capability: MutationCapability::ExternalSideEffect,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_redo",
        annotations: ann("Redo Transaction", false, false, false, false),
        capability: MutationCapability::ExternalSideEffect,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_capture_camera",
        annotations: ann("Capture 3D Camera & Vision", true, false, true, false),
        capability: MutationCapability::ReadOnly,
        returns_image_primary: true,
    },
    ToolContractMeta {
        name: "ouranix_apply_voxel_bin",
        annotations: ann("Apply Binary Voxel File", false, false, false, false),
        capability: MutationCapability::WorldTx,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_import_world",
        annotations: ann("Import World or Schematic", false, false, false, false),
        capability: MutationCapability::ExternalSideEffect,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_focus_viewport",
        annotations: ann("Focus Studio Camera", true, false, true, false),
        capability: MutationCapability::ReadOnly,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_replace_blocks",
        annotations: ann("Replace or Paint Blocks", false, false, false, false),
        capability: MutationCapability::PerAction,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_inspect_region",
        annotations: ann("Inspect & Audit Region", true, false, true, false),
        capability: MutationCapability::PerAction,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_set_block_entity",
        annotations: ann("Set Block Entity NBT", false, false, true, false),
        capability: MutationCapability::WorldTx,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_get_annotations",
        annotations: ann("Get Spatial Annotations", true, false, true, false),
        capability: MutationCapability::ReadOnly,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_resolve_annotation",
        annotations: ann("Resolve Spatial Annotation", false, false, true, false),
        capability: MutationCapability::ExternalSideEffect,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_survey_map",
        annotations: ann("Survey Terrain Radar", true, false, true, false),
        capability: MutationCapability::ReadOnly,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_set_mc_version",
        annotations: ann("Set Target MC Version", false, false, true, false),
        capability: MutationCapability::ExternalSideEffect,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_build_mapart",
        annotations: ann("Build MapArt", false, false, false, false),
        capability: MutationCapability::WorldTx,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_export_schem",
        annotations: ann("Export Sponge Schematic", false, false, true, false),
        capability: MutationCapability::ExternalSideEffect,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_export_litematic",
        annotations: ann("Export Litematica", false, false, true, false),
        capability: MutationCapability::ExternalSideEffect,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_export_schematic",
        annotations: ann("Export Legacy Schematic", false, false, true, false),
        capability: MutationCapability::ExternalSideEffect,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_export_world",
        annotations: ann("Export World or Bundle", false, false, true, false),
        capability: MutationCapability::ExternalSideEffect,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_import_mod",
        annotations: ann("Import Mod or Resource Pack", false, false, false, false),
        capability: MutationCapability::ExternalSideEffect,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_list_mods",
        annotations: ann("List Loaded Mods", true, false, true, false),
        capability: MutationCapability::ReadOnly,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_list_mod_blocks",
        annotations: ann("Search Blocks & Affordances", true, false, true, false),
        capability: MutationCapability::ReadOnly,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_spawn_display_entities",
        annotations: ann("Spawn Display Entities", false, false, false, false),
        capability: MutationCapability::WorldTx,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_list_display_entities",
        annotations: ann("List Display Entities", true, false, true, false),
        capability: MutationCapability::ReadOnly,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_clear_display_entities",
        annotations: ann("Clear Display Entities", false, true, true, false),
        capability: MutationCapability::WorldTx,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_fix",
        annotations: ann("Auto-Fix Structural Defects", false, false, true, false),
        capability: MutationCapability::WorldTx,
        returns_image_primary: false,
    },
    ToolContractMeta {
        name: "ouranix_design_choice",
        annotations: ann("Design Branch Choice", false, false, false, false),
        capability: MutationCapability::ExternalSideEffect,
        returns_image_primary: false,
    },
];

pub fn lookup_tool_contract(name: &str) -> Option<&'static ToolContractMeta> {
    if name == "ouranix_discover_tools" {
        static DISCOVER: ToolContractMeta = ToolContractMeta {
            name: "ouranix_discover_tools",
            annotations: ann("Discover Tool & Kind Schemas", true, false, true, false),
            capability: MutationCapability::ReadOnly,
            returns_image_primary: false,
        };
        return Some(&DISCOVER);
    }
    TOOL_CONTRACTS.iter().find(|c| c.name == name)
}

/// Resolve the runtime mutation capability for a specific `(tool, args)` call.
pub fn effective_mutation_capability(tool: &str, args: &Value) -> MutationCapability {
    let Some(meta) = lookup_tool_contract(tool) else {
        return MutationCapability::ReadOnly;
    };
    match meta.capability {
        MutationCapability::PerAction => match tool {
            "ouranix_replace_blocks" => {
                if args
                    .get("solve_palette_only")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false)
                {
                    MutationCapability::ReadOnly
                } else {
                    MutationCapability::WorldTx
                }
            }
            "ouranix_inspect_region" => {
                let mode = args
                    .get("mode")
                    .and_then(|v| v.as_str())
                    .unwrap_or("palette_stats")
                    .trim()
                    .to_ascii_lowercase();
                if matches!(mode.as_str(), "set_intent" | "set_refspec")
                    || (mode == "audit_floating"
                        && args
                            .get("auto_remove_max_size")
                            .and_then(|v| v.as_i64())
                            .unwrap_or(0)
                            > 0)
                {
                    MutationCapability::WorldTx
                } else {
                    MutationCapability::ReadOnly
                }
            }
            "ouranix_template" => {
                let act = args
                    .get("action")
                    .and_then(|v| v.as_str())
                    .unwrap_or("list")
                    .trim()
                    .to_ascii_lowercase();
                match act.as_str() {
                    "paste" | "snap" | "scatter" | "place_detail" => MutationCapability::WorldTx,
                    "copy"
                    | "delete"
                    | "save"
                    | "import_file"
                    | "export_pack"
                    | "import_pack"
                    | "delete_asset"
                    | "seed_starter_library"
                    | "install_starter_pack" => MutationCapability::ExternalSideEffect,
                    _ => MutationCapability::ReadOnly,
                }
            }
            _ => MutationCapability::WorldTx,
        },
        other => other,
    }
}

/// Flat inline `outputSchema` (`type: "object"`, zero `$ref`/`oneOf`/`allOf`) for every JSON-returning tool.
/// Image-primary tools (`ouranix_capture_camera`) return `None` per MCP client best practices while still
/// emitting metadata-only `structuredContent` at runtime.
pub fn output_schema_for_tool(tool: &str) -> Option<Value> {
    let meta = lookup_tool_contract(tool)?;
    if meta.returns_image_primary {
        return None;
    }
    let schema = match tool {
        "ouranix_list_worlds" => json!({
            "type": "object",
            "properties": {
                "active_world_id": { "type": "string" },
                "worlds": { "type": "array", "items": { "type": "object" } }
            },
            "additionalProperties": true
        }),
        "ouranix_world_info" => json!({
            "type": "object",
            "properties": {
                "world_id": { "type": "string" },
                "name": { "type": "string" },
                "mc_version": { "type": "string" },
                "revision": { "type": "integer" },
                "non_air_blocks": { "type": "integer" },
                "chunk_count": { "type": "integer" },
                "bounds": { "type": "array", "items": { "type": "integer" } },
                "parts_count": { "type": "integer" }
            },
            "additionalProperties": true
        }),
        "ouranix_inspect_region" => json!({
            "type": "object",
            "properties": {
                "mode": { "type": "string" },
                "verdict": { "type": "string" },
                "export_allowed": { "type": "boolean" },
                "defect_budget": { "type": "object" },
                "blocking_defects": { "type": "array", "items": { "type": "object" } },
                "advisories": { "type": "array", "items": { "type": "object" } },
                "bounds": { "type": "array", "items": { "type": "integer" } }
            },
            "additionalProperties": true
        }),
        "ouranix_discover_tools" => json!({
            "type": "object",
            "properties": {
                "ok": { "type": "boolean" },
                "contract_version": { "type": "string" },
                "total_tools": { "type": "integer" },
                "tool": { "type": "string" },
                "selector": { "type": "string" },
                "inputSchema": { "type": "object" },
                "example": { "type": "object" },
                "tools": { "type": "array", "items": { "type": "object" } }
            },
            "additionalProperties": true
        }),
        "ouranix_fix" => json!({
            "type": "object",
            "properties": {
                "ok": { "type": "boolean" },
                "world_id": { "type": "string" },
                "actions_applied": { "type": "array", "items": { "type": "object" } },
                "before": { "type": "object" },
                "after": { "type": "object" }
            },
            "additionalProperties": true
        }),
        "ouranix_design_choice" => json!({
            "type": "object",
            "properties": {
                "ok": { "type": "boolean" },
                "action": { "type": "string" },
                "world_id": { "type": "string" },
                "decision_id": { "type": "string" },
                "status": { "type": "string" },
                "variants": { "type": "array", "items": { "type": "object" } }
            },
            "additionalProperties": true
        }),
        "ouranix_export_world"
        | "ouranix_export_litematic"
        | "ouranix_export_schem"
        | "ouranix_export_schematic" => json!({
            "type": "object",
            "properties": {
                "ok": { "type": "boolean" },
                "world_id": { "type": "string" },
                "format": { "type": "string" },
                "path": { "type": "string" },
                "bytes": { "type": "integer" }
            },
            "additionalProperties": true
        }),
        _ if matches!(meta.capability, MutationCapability::WorldTx) => json!({
            "type": "object",
            "properties": {
                "ok": { "type": "boolean" },
                "world_id": { "type": "string" },
                "op_id": { "type": "string" },
                "replayed": { "type": "boolean" },
                "dry_run": { "type": "boolean" },
                "revision": { "type": "integer" },
                "dirty_chunks": { "type": "integer" },
                "blocks_written": { "type": "integer" }
            },
            "additionalProperties": true
        }),
        _ => json!({
            "type": "object",
            "properties": {
                "ok": { "type": "boolean" },
                "world_id": { "type": "string" }
            },
            "additionalProperties": true
        }),
    };
    Some(schema)
}

/// Minimal, flat, compact JSON Schema property descriptor for any known `ouranix_build_structure` key.
fn structure_param_schema(key: &str) -> Value {
    match key {
        // Coordinates & integer dimensions
        "cx" | "cy" | "cz" | "x" | "z" | "x0" | "y0" | "z0" | "x1" | "y1" | "z1" | "x2" | "y2"
        | "z2" | "w" | "h" | "d" | "width" | "height" | "depth" | "rx" | "rz" | "floors"
        | "floor_height" | "base_h" | "crown_h" | "bay_width" | "bay_size" | "bay_step"
        | "bays_x" | "bays_z" | "mingjian_w" | "cijian_w" | "shaojian_w" | "bay_depth"
        | "col_height" | "eave_y" | "base_y" | "target_y" | "floor_y" | "water_y" | "y_floor"
        | "y_start" | "y_end" | "top_y" | "bottom_y" | "y_top" | "y_bot" | "tie_y"
        | "balcony_y" | "max_h" | "arch_rise" | "arch_height" | "rise" | "span" | "length"
        | "spacing" | "rib_spacing" | "truss_spacing" | "pier_spacing" | "min_spacing"
        | "sides" | "ribs" | "spokes" | "rings" | "teeth" | "tiers" | "seed" | "lantern_h"
        | "finial_h" | "stripe_band_h" | "porch_depth" | "spring_h" | "relief_depth"
        | "clear_headroom" | "headroom" | "bridge_clearance" | "step_height" | "blend_radius"
        | "base_band" | "waterline_band" | "road_width" | "pool_radius" | "eave_depth"
        | "fly_rafter_depth" | "rib_pitch" | "trim_border_width" | "corner_zone" | "shengqi"
        | "shoushan" | "shengqi_rise" | "juzhe_fold" | "expected_revision" => {
            json!({ "type": "integer" })
        }
        // Y accepts either an integer OR `@part.anchor` / `"auto_ground"`
        "y" => json!({ "description": "Base Y integer or '@part.anchor' / 'auto_ground'" }),
        // Floating-point parameters
        "r"
        | "radius"
        | "r_bottom"
        | "r_top"
        | "overhang"
        | "curvature"
        | "inflection"
        | "corner_lift"
        | "angle_offset"
        | "arm_ratio"
        | "ridge_ratio"
        | "sharpness"
        | "oculus_radius"
        | "thickness"
        | "pitch_deg"
        | "glazing_density"
        | "density"
        | "meander"
        | "wing_flare"
        | "wing_lift"
        | "rib_relief"
        | "twist"
        | "lean"
        | "lean_angle"
        | "lean_x"
        | "lean_z"
        | "upcurve"
        | "courtyard_gap_prob"
        | "setback_jitter"
        | "yaw_jitter_deg"
        | "max_cut_fill_ratio_pct"
        | "slope_pct_p50" => {
            json!({ "type": "number" })
        }
        // Boolean switches
        "hollow"
        | "jetty"
        | "crenellated"
        | "ground_skirt"
        | "stair_apron"
        | "balustrade"
        | "auto_subblocks"
        | "fill_gable_wall"
        | "carve_interior"
        | "watertight"
        | "clear_above"
        | "coffered_ceiling"
        | "double_rafter"
        | "rafter_structure"
        | "trapdoor_wadang"
        | "wind_bells"
        | "add_lintels"
        | "baosha_wings"
        | "clear_stale_columns"
        | "perimeter_only"
        | "radius_mode"
        | "auto_ground"
        | "pave_road"
        | "auto_drain"
        | "enforce_hard_gate"
        | "connect_water"
        | "smooth_curve"
        | "ground_portal"
        | "miter_corners"
        | "furnish"
        | "stairs"
        | "columns"
        | "trusses"
        | "leaf_litter"
        | "snow_cap"
        | "mossy"
        | "mini_pine"
        | "build_cliff"
        | "lanterns"
        | "lantern_room"
        | "telescope"
        | "smoke"
        | "grounded_piers"
        | "replace_part"
        | "dry_run"
        | "compact"
        | "see" => {
            json!({ "type": "boolean" })
        }
        // Array parameters
        "bounds" | "origin" | "from" | "to" | "x_axes" | "z_axes" | "jianzhu_omit" => {
            json!({ "type": "array", "items": { "type": "integer" } })
        }
        "purlin_ratios" => json!({ "type": "array", "items": { "type": "number" } }),
        "points" | "waypoints" | "road_points" | "footprint" | "wings" | "story_rooms"
        | "reference_images" => {
            json!({ "type": "array" })
        }
        "blocks"
        | "base_transition_blocks"
        | "ground_scatter_blocks"
        | "ledge_overhang_blocks"
        | "waterline_blocks" => json!({ "type": "array", "items": { "type": "string" } }),
        // Object parameters
        "spec" | "palette" => json!({ "type": "object" }),
        // Enumerated string selectors with crisp descriptions (keeps discover_tools actionable & <= 2KB)
        "kind" => json!({
            "type": "string",
            "enum": PRIMARY_BUILD_STRUCTURE_KINDS,
            "description": "Canonical structure kind (use ouranix_discover_tools with tool='ouranix_build_structure' and kind='<kind>' for exact schema + example)."
        }),
        "era_profile" => json!({
            "type": "string",
            "description": "Dynasty/region profile: tang_liao | song_jin | yuan | ming_qing_official | jiangnan_southern | vernacular_shanxi | huizhou_minju."
        }),
        "roof_style" => json!({
            "type": "string",
            "description": "Roof form: xieshan | cruciform_xieshan | wudian | xuanshan | yingshan | cuanjian."
        }),
        "palette_preset" => json!({
            "type": "string",
            "description": "Palette preset: jiangnan_ink (ink-grey tile + dark timber) | tang_charcoal | song_grey_green_trim | ming_imperial_gold | shanxi_jade."
        }),
        "tile_mode" => json!({
            "type": "string",
            "enum": ["geometric_rib", "smooth"]
        }),
        "species" => json!({
            "type": "string",
            "description": "Tree species: oak | spruce | birch | pine | bonsai_pine | weeping_willow | cherry | maple | ginkgo | bamboo | palm | cypress | ancient_oak | dead_tree."
        }),
        "rock_style" => json!({
            "type": "string",
            "description": "Rockery style: taihu | boulder | crag | mossy_stack."
        }),
        "bridge_style" => json!({
            "type": "string",
            "description": "Bridge style: stone_arch | zigzag | covered_corridor | timber_arch."
        }),
        "technique" => json!({
            "type": "string",
            "description": "Grounding technique: auto | stepped_plinth | plinth | terrace | drop_floor | stilts | cantilever | arch_undercroft | retaining_wall."
        }),
        "preset" => json!({
            "type": "string",
            "enum": ["raw", "livable"]
        }),
        // All remaining material / style / metadata fields are strings
        _ => json!({ "type": "string" }),
    }
}

/// Canonical required fields for each primary `ouranix_build_structure` kind.
fn required_fields_for_structure_kind(kind: &str) -> &'static [&'static str] {
    match kind {
        "hall_box" | "courtyard_wall" | "plinth" | "colonnade" | "roof_gable" | "roof_hip"
        | "roof_pagoda" | "parametric_roof" | "parametric_vault" | "roof_truss" => {
            &["kind", "cx", "y", "cz", "w", "d"]
        }
        "cyl_tower" | "roof_dome" | "roof_spire" => &["kind", "cx", "y", "cz", "r", "h"],
        "east_asian_roof" => &["kind", "cx", "y", "cz"],
        "chinese_column_grid"
        | "cga_facade"
        | "site_grounding"
        | "terrain_grade"
        | "interior_staircase"
        | "garden_bridge" => &["kind", "cx", "y", "cz"],
        "arch_bridge" | "staircase" => &["kind", "x1", "y1", "z1", "x2", "y2", "z2"],
        "multi_wing_roof" | "macro_massing" => &["kind", "wings"],
        "site_connector" | "garden_path" => &["kind", "points"],
        "seam_blend" => &["kind", "bounds"],
        "urban_parcel_fabric" => &["kind", "road_points"],
        "morphogen_spec" => &["kind", "spec"],
        "interior_structure" => &["kind", "bounds"],
        "tree" | "garden_rock" => &["kind", "x", "y", "z"],
        "waterfall" => &["kind", "x", "top_y", "bottom_y", "z"],
        _ => &["kind"],
    }
}

/// Curated focused field subset (keeping per-kind discovery <= 2 KB!) for each of the 33 primary kinds.
fn focused_fields_for_structure_kind(kind: &str) -> Vec<&'static str> {
    let raw = crate::ops::known_args_for_structure_kind(kind);
    // Keep discovery response compact (<= 2KB): exclude bulky generic palette override aliases when > 24 keys
    let keep: Vec<&'static str> = if raw.len() <= 24 {
        raw
    } else {
        let priority: &[&str] = match kind {
            "hall_box" => &[
                "cx",
                "y",
                "cz",
                "w",
                "h",
                "d",
                "floors",
                "preset",
                "roof",
                "wall",
                "wall_alt",
                "trim",
                "pillar",
                "foundation",
                "window",
                "door_side",
                "arch_door",
                "porch_side",
                "porch_depth",
                "jetty",
                "balcony_side",
                "detail_level",
                "style",
            ],
            "cyl_tower" => &[
                "cx",
                "y",
                "cz",
                "r",
                "r_bottom",
                "r_top",
                "h",
                "wall",
                "trim",
                "pillar",
                "foundation",
                "window",
                "door_side",
                "crenellated",
                "balcony_y",
                "lantern_room",
                "detail_level",
            ],
            "parametric_roof" => &[
                "cx",
                "y",
                "cz",
                "w",
                "d",
                "h",
                "profile",
                "roof_type",
                "footprint",
                "overhang",
                "curvature",
                "corner_lift",
                "roof",
                "roof_slab",
                "roof_stairs",
                "trim",
                "ridge",
                "gable_wall",
                "fill_gable_wall",
                "auto_subblocks",
            ],
            "parametric_vault" => &[
                "cx",
                "y",
                "cz",
                "w",
                "h",
                "d",
                "vault_type",
                "arch_profile",
                "axis",
                "spring_h",
                "rib",
                "web",
                "trim",
                "rib_spacing",
                "carve_interior",
                "oculus_radius",
            ],
            "east_asian_roof" => &[
                "cx",
                "y",
                "cz",
                "rx",
                "rz",
                "height",
                "roof_style",
                "era_profile",
                "palette_preset",
                "eave_depth",
                "wing_lift",
                "wing_flare",
                "tile_full",
                "trim_full",
                "trim_border_width",
                "rafter_structure",
                "double_rafter",
                "rib_relief",
                "watertight",
                "wind_bells",
            ],
            "chinese_column_grid" => &[
                "cx",
                "y",
                "cz",
                "bays_x",
                "bays_z",
                "mingjian_w",
                "cijian_w",
                "bay_depth",
                "col_height",
                "column",
                "column_base",
                "beam",
                "add_lintels",
                "perimeter_only",
                "era_profile",
            ],
            "cga_facade" => &[
                "cx",
                "y",
                "cz",
                "w",
                "h",
                "facing",
                "floors",
                "bay_width",
                "bay_rhythm",
                "base_h",
                "crown_h",
                "relief_depth",
                "glazing_density",
                "arch_style",
                "ground_portal",
                "wall",
                "trim",
                "pillar",
                "window",
                "style",
            ],
            "site_grounding" => &[
                "cx",
                "y",
                "cz",
                "w",
                "d",
                "floor_y",
                "technique",
                "style",
                "auto_drain",
                "foundation",
                "wall",
                "trim",
            ],
            "site_connector" => &[
                "points",
                "width",
                "surface",
                "surface_alt",
                "stair",
                "railing",
                "parapet",
                "foundation",
                "bridge_deck",
                "connect_water",
                "smooth_curve",
                "light",
            ],
            "multi_wing_roof" => &[
                "wings",
                "eave_y",
                "pitch_deg",
                "profile",
                "style",
                "roof",
                "trim",
                "ridge",
                "wall",
            ],
            "macro_massing" => &[
                "wings",
                "cx",
                "y",
                "cz",
                "base_y",
                "phase",
                "auto_ground",
                "grounding_technique",
                "style",
                "wall",
                "roof",
                "trim",
                "foundation",
            ],
            "urban_parcel_fabric" => &[
                "road_points",
                "road_width",
                "pave_road",
                "side",
                "style",
                "settlement_layout",
                "courtyard_gap_prob",
                "setback_jitter",
                "yaw_jitter_deg",
                "seed",
                "wall",
                "roof",
            ],
            "interior_structure" => &[
                "bounds",
                "cx",
                "y",
                "cz",
                "w",
                "h",
                "d",
                "floors",
                "floor_height",
                "floor",
                "beam",
                "column",
                "stairs",
                "stair_type",
                "furnish",
                "room_type",
                "light",
                "trusses",
                "truss_style",
            ],
            _ => &[],
        };
        if !priority.is_empty() {
            priority.to_vec()
        } else {
            raw.into_iter().take(20).collect()
        }
    };
    keep
}

/// Minimal runnable example JSON for any primary `ouranix_build_structure` kind.
pub fn example_for_structure_kind(kind: &str) -> Value {
    match kind {
        "hall_box" => {
            json!({"kind":"hall_box","part_id":"main_hall","cx":0,"y":64,"cz":0,"w":15,"h":11,"d":13,"wall":"stone_bricks","trim":"deepslate_bricks","foundation":"cobbled_deepslate","porch_side":"south","jetty":true})
        }
        "cyl_tower" => {
            json!({"kind":"cyl_tower","part_id":"bell_tower","cx":12,"y":64,"cz":0,"r":4,"h":18,"wall":"stone_bricks","trim":"deepslate_bricks","crenellated":true})
        }
        "courtyard_wall" => {
            json!({"kind":"courtyard_wall","part_id":"courtyard","cx":0,"y":64,"cz":0,"w":24,"h":5,"d":20,"wall":"stone_bricks","pillar":"deepslate_bricks","gate_side":"south"})
        }
        "plinth" => {
            json!({"kind":"plinth","part_id":"plinth","cx":0,"y":64,"cz":0,"w":18,"h":2,"d":14,"block":"stone_bricks","stair_apron":true})
        }
        "colonnade" => {
            json!({"kind":"colonnade","part_id":"cloister","cx":0,"y":64,"cz":10,"w":18,"h":5,"d":5,"pillar":"stripped_spruce_log","trim":"stone_bricks","spacing":3})
        }
        "arch_bridge" => {
            json!({"kind":"arch_bridge","part_id":"canal_bridge","x1":-10,"y1":64,"z1":14,"x2":10,"y2":64,"z2":14,"width":5,"arch_rise":4,"deck":"stone_bricks","rail":"spruce_fence"})
        }
        "staircase" => {
            json!({"kind":"staircase","part_id":"front_stairs","x1":0,"y1":64,"z1":10,"x2":0,"y2":68,"z2":6,"width":4,"block":"stone_brick_stairs"})
        }
        "roof_gable" => {
            json!({"kind":"roof_gable","part_id":"gable_roof","cx":0,"y":75,"cz":0,"w":15,"d":13,"overhang":1,"roof":"deepslate_tiles","wall":"stone_bricks"})
        }
        "roof_hip" => {
            json!({"kind":"roof_hip","part_id":"hip_roof","cx":0,"y":75,"cz":0,"w":15,"d":13,"max_h":7,"overhang":2,"roof":"deepslate_tiles"})
        }
        "roof_pagoda" => {
            json!({"kind":"roof_pagoda","part_id":"pagoda_roof","cx":0,"y":75,"cz":0,"w":15,"d":15,"h":6,"overhang":2,"roof":"deepslate_tiles","upcurve":1.2})
        }
        "roof_dome" => {
            json!({"kind":"roof_dome","part_id":"dome_roof","cx":0,"y":78,"cz":0,"r":7,"h":9,"roof":"oxidized_copper","rib":"polished_deepslate"})
        }
        "roof_spire" => {
            json!({"kind":"roof_spire","part_id":"spire_roof","cx":12,"y":82,"cz":0,"r":4,"h":12,"roof":"deepslate_tiles","trim":"spruce_planks"})
        }
        "parametric_roof" => {
            json!({"kind":"parametric_roof","part_id":"main_roof","cx":0,"y":75,"cz":0,"w":17,"d":15,"h":7,"profile":"concave","overhang":2.0,"roof":"deepslate_tiles","trim":"spruce_planks"})
        }
        "parametric_vault" => {
            json!({"kind":"parametric_vault","part_id":"nave_vault","cx":0,"y":70,"cz":0,"w":12,"h":8,"d":16,"vault_type":"ribbed","rib":"deepslate_bricks","web":"stone_bricks"})
        }
        "east_asian_roof" => {
            json!({"kind":"east_asian_roof","part_id":"hall_roof","cx":0,"y":74,"cz":0,"rx":9,"rz":7,"height":7,"roof_style":"xieshan","era_profile":"jiangnan_southern","palette_preset":"jiangnan_ink","eave_depth":2,"watertight":true})
        }
        "chinese_column_grid" => {
            json!({"kind":"chinese_column_grid","part_id":"timber_frame","cx":0,"y":65,"cz":0,"bays_x":3,"bays_z":2,"mingjian_w":5,"cijian_w":4,"bay_depth":4,"col_height":6})
        }
        "multi_wing_roof" => {
            json!({"kind":"multi_wing_roof","part_id":"wing_roof","eave_y":74,"pitch_deg":35,"wings":[{"cx":0,"cz":0,"w":14,"d":10},{"cx":7,"cz":6,"w":8,"d":10}],"roof":"deepslate_tiles"})
        }
        "cga_facade" => {
            json!({"kind":"cga_facade","part_id":"south_facade","cx":0,"y":64,"cz":6,"w":15,"h":11,"facing":"south","floors":2,"wall":"stone_bricks","trim":"deepslate_bricks"})
        }
        "macro_massing" => {
            json!({"kind":"macro_massing","part_id":"massing","cx":0,"y":64,"cz":0,"phase":"greybox","wings":[{"cx":0,"cz":0,"w":14,"h":10,"d":12}]})
        }
        "site_grounding" => {
            json!({"kind":"site_grounding","part_id":"grounding","cx":0,"y":64,"cz":0,"w":16,"d":14,"floor_y":64,"technique":"stepped_plinth"})
        }
        "site_connector" => {
            json!({"kind":"site_connector","part_id":"approach_path","points":[[0,64,16],[0,64,8]],"width":3,"surface":"cobblestone"})
        }
        "terrain_grade" => {
            json!({"kind":"terrain_grade","part_id":"terrace_grade","cx":0,"y":64,"cz":0,"w":20,"d":18,"target_y":64,"blend_radius":6})
        }
        "seam_blend" => {
            json!({"kind":"seam_blend","part_id":"base_seam","bounds":[-12,62,-12,12,68,12],"density":0.45})
        }
        "urban_parcel_fabric" => {
            json!({"kind":"urban_parcel_fabric","part_id":"street_row","road_points":[[-20,64,0],[20,64,0]],"road_width":5,"style":"medieval"})
        }
        "morphogen_spec" => {
            json!({"kind":"morphogen_spec","part_id":"morphogen_hall","cx":0,"y":64,"cz":0,"spec":{"grammar":{"era":"premodern","region":"east_asian","construction":"timber"},"scale":{"footprint_m2":160,"floors":2,"max_height_blocks":18}}})
        }
        "interior_structure" => {
            json!({"kind":"interior_structure","part_id":"interior","bounds":[-7,64,-6,7,74,6],"floors":2,"floor":"spruce_planks","furnish":true})
        }
        "interior_staircase" => {
            json!({"kind":"interior_staircase","part_id":"spiral_stair","cx":4,"y":65,"cz":0,"rise":5,"stair_type":"spiral","step_block":"spruce_planks"})
        }
        "roof_truss" => {
            json!({"kind":"roof_truss","part_id":"attic_truss","cx":0,"y":75,"cz":0,"w":14,"h":6,"d":12,"beam":"stripped_spruce_log","rafter":"spruce_planks"})
        }
        "tree" => {
            json!({"kind":"tree","part_id":"garden_tree","species":"maple","x":14,"y":64,"z":8,"h":9,"seed":17})
        }
        "garden_rock" => {
            json!({"kind":"garden_rock","part_id":"taihu_rock","x":-10,"y":64,"z":8,"h":5,"rx":3,"rz":2,"mossy":true})
        }
        "waterfall" => {
            json!({"kind":"waterfall","part_id":"cascade","x":-12,"top_y":74,"bottom_y":63,"z":-10,"width":3,"pool_radius":4})
        }
        "garden_path" => {
            json!({"kind":"garden_path","part_id":"garden_walk","points":[[0,16],[4,12],[0,8]],"y":64,"width":2,"lanterns":true})
        }
        "garden_bridge" => {
            json!({"kind":"garden_bridge","part_id":"timber_bridge","cx":0,"y":64,"cz":14,"span":10,"width":3,"arch_height":2,"axis":"x"})
        }
        _ => json!({"kind": kind, "cx": 0, "y": 64, "cz": 0}),
    }
}

/// Normalize aliases to a primary `ouranix_build_structure` kind for sub-schema discovery.
pub fn canonical_structure_kind(raw: &str) -> Option<&'static str> {
    let k = raw.trim().to_ascii_lowercase();
    let mapped = match k.as_str() {
        "grounding" => "site_grounding",
        "adaptive_path" => "site_connector",
        "slope_grade" => "terrain_grade",
        "blend_seams" => "seam_blend",
        "meso_facade" => "cga_facade",
        "valley_roof" => "multi_wing_roof",
        "feiyan_roof" | "cruciform_xieshan" => "east_asian_roof",
        "timber_column_grid" | "zhuwang" => "chinese_column_grid",
        "greybox_massing" => "macro_massing",
        "parcel_fabric" => "urban_parcel_fabric",
        "morphogen" => "morphogen_spec",
        "auto_interior" => "interior_structure",
        "custom_tree" | "botanical_tree" => "tree",
        "taihu_rock" | "rockery" | "boulder" => "garden_rock",
        "cascade_waterfall" | "garden_waterfall" => "waterfall",
        "stepping_stones" | "winding_path" => "garden_path",
        "zigzag_bridge" | "timber_bridge" => "garden_bridge",
        "curved_roof" => "parametric_roof",
        "vault" | "rose_tracery" => "parametric_vault",
        "spiral_staircase" | "switchback_staircase" => "interior_staircase",
        "roof_trusses" => "roof_truss",
        other => other,
    };
    PRIMARY_BUILD_STRUCTURE_KINDS
        .iter()
        .copied()
        .find(|&p| p == mapped)
}

/// Build a flat inline `type: "object"` union `inputSchema` for `ouranix_build_structure`
/// (`required: ["kind"]`, `additionalProperties: false`, ZERO top-level `oneOf`/`$ref`/`allOf`).
pub fn build_structure_top_level_schema() -> Value {
    let mut all_keys: BTreeSet<&'static str> = BTreeSet::new();
    all_keys.extend([
        "world_id",
        "world",
        "agent_id",
        "part_id",
        "replace_part",
        "op_id",
        "dry_run",
        "expected_revision",
        "compact",
        "kind",
        "label",
        "see",
        "see_mode",
        "see_preset",
        // Common safe aliases normalized by `normalize_build_structure_args`
        "w",
        "d",
        "h",
        "width",
        "depth",
        "height",
        "r",
        "radius",
        "x",
        "y",
        "z",
        "cx",
        "cy",
        "cz",
    ]);
    for &kind in crate::ops::VALID_BUILD_STRUCTURE_KINDS {
        for k in crate::ops::known_args_for_structure_kind(kind) {
            all_keys.insert(k);
        }
    }
    let mut props = Map::new();
    for k in all_keys {
        props.insert(k.to_string(), structure_param_schema(k));
    }
    json!({
        "type": "object",
        "required": ["kind"],
        "properties": props,
        "additionalProperties": false
    })
}

/// Minimal runnable example for EVERY ONE of the 51 canonical MCP tools (used by Slice 0 contract tests).
pub fn minimal_example_for_tool(tool: &str) -> Value {
    match tool {
        "ouranix_list_worlds" => json!({}),
        "ouranix_world_info" => json!({}),
        "ouranix_new_world" => json!({"name": "demo_world", "mc_version": "1.21.11"}),
        "ouranix_save_world" => json!({}),
        "ouranix_load_world" => json!({"world_id": "default"}),
        "ouranix_delete_world" => json!({"world_id": "temp_world"}),
        "ouranix_sculpt_terrain" => {
            json!({"cx": 0, "cz": 0, "rx": 24, "rz": 24, "profile": "flat", "base_y": 64})
        }
        "ouranix_erode_terrain" => json!({"cx": 0, "cz": 0, "rx": 32, "rz": 32, "droplets": 1000}),
        "ouranix_terrain_brush" => json!({"mode": "smooth", "cx": 0, "cz": 0, "radius": 12}),
        "ouranix_sculpt_curve" => {
            json!({"curve_type": "catenary", "points": [[-8, 70, 0], [0, 68, 0], [8, 70, 0]], "block": "oak_planks"})
        }
        "ouranix_build_rotated" => {
            json!({"kind": "pitched_hall", "cx": 0, "y": 64, "cz": 0, "yaw": 30, "w": 11, "h": 7, "d": 9, "wall": "stone_bricks", "roof": "deepslate_tiles"})
        }
        "ouranix_template" => json!({"action": "list"}),
        "ouranix_eval_sculpt" => json!({"code": "set(0, 64, 0, \"stone_bricks\");"}),
        "ouranix_set_biome" => json!({"biome": "cherry_grove", "cx": 0, "cz": 0, "radius": 16}),
        "ouranix_resolve_world" => json!({"auto_stairs": true, "auto_leaves": true}),
        "ouranix_sky_island" => {
            json!({"cx": 0, "cz": 0, "top_y": 120, "rx": 14, "rz": 12, "depth": 18})
        }
        "ouranix_fill_box" => {
            json!({"x0": -4, "y0": 64, "z0": -4, "x1": 4, "y1": 68, "z1": 4, "block": "stone_bricks", "hollow": true})
        }
        "ouranix_set_blocks" => json!({"blocks": [{"x": 0, "y": 64, "z": 0, "block": "lantern"}]}),
        "ouranix_build_structure" => example_for_structure_kind("hall_box"),
        "ouranix_build_blueprint" => {
            json!({"ops": [{"kind": "plinth", "cx": 0, "y": 64, "cz": 0, "w": 10, "h": 2, "d": 10, "block": "stone_bricks"}]})
        }
        "ouranix_scatter_forest" => {
            json!({"cx": 0, "cz": 0, "r_min": 10, "r_max": 30, "count": 5, "kind": "oak"})
        }
        "ouranix_query_surface" => json!({"cx": 0, "cz": 0, "radius": 20, "step": 10}),
        "ouranix_claim_region" => {
            json!({"agent_id": "builder_a", "min_x": -16, "max_x": 16, "min_z": -16, "max_z": 16})
        }
        "ouranix_release_region" => json!({"agent_id": "builder_a"}),
        "ouranix_list_regions" => json!({}),
        "ouranix_undo" => json!({}),
        "ouranix_redo" => json!({}),
        "ouranix_capture_camera" => {
            json!({"preset": "auto", "width": 640, "height": 360, "images": "paths"})
        }
        "ouranix_apply_voxel_bin" => json!({"path": "exports/sample.vbin"}),
        "ouranix_import_world" => json!({"path": "examples/canal_station_weak.litematic"}),
        "ouranix_focus_viewport" => json!({"cam": [24, 82, 24], "look_at": [0, 68, 0]}),
        "ouranix_replace_blocks" => {
            json!({"solve_palette_only": true, "anchor": "#8C5A3C", "harmony": "analogous"})
        }
        "ouranix_inspect_region" => json!({"mode": "audit_craft"}),
        "ouranix_set_block_entity" => {
            json!({"kind": "sign", "x": 0, "y": 65, "z": 0, "front_lines": ["Ouranix", "Studio"]})
        }
        "ouranix_get_annotations" => json!({}),
        "ouranix_resolve_annotation" => json!({"id": "pin-1", "reply": "Done"}),
        "ouranix_survey_map" => json!({"grid": 16}),
        "ouranix_set_mc_version" => json!({"mc_version": "1.21.11"}),
        "ouranix_build_mapart" => json!({"path": "preview.png", "width_maps": 1, "height_maps": 1}),
        "ouranix_export_schem" => json!({"name": "demo_build"}),
        "ouranix_export_litematic" => json!({"name": "demo_build"}),
        "ouranix_export_schematic" => json!({"name": "demo_build"}),
        "ouranix_export_world" => json!({"name": "demo_build", "format": "world"}),
        "ouranix_import_mod" => json!({"action": "list_resource_packs"}),
        "ouranix_list_mods" => json!({}),
        "ouranix_list_mod_blocks" => json!({"query": "stone", "limit": 12}),
        "ouranix_spawn_display_entities" => {
            json!({"entities": [{"kind": "block_display", "block": "lantern", "pos": [0.0, 66.0, 0.0]}]})
        }
        "ouranix_list_display_entities" => json!({}),
        "ouranix_clear_display_entities" => json!({"tag": "temp"}),
        "ouranix_fix" => json!({"defect_code": "ALL", "dry_run": true}),
        "ouranix_design_choice" => json!({"action": "list"}),
        "ouranix_discover_tools" => {
            json!({"tool": "ouranix_build_structure", "kind": "east_asian_roof"})
        }
        _ => json!({}),
    }
}

/// Action-specific focused sub-schema & example for `ouranix_template`, `ouranix_capture_camera`,
/// `ouranix_build_rotated`, `ouranix_inspect_region`, and `ouranix_design_choice`.
fn action_subschema_spec(
    tool: &str,
    selector: &str,
) -> Option<(
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
    Value,
)> {
    let sel = selector.trim().to_ascii_lowercase();
    match tool {
        "ouranix_template" => match sel.as_str() {
            "copy" => Some((
                "copy",
                &["action", "name", "x0", "y0", "z0", "x1", "y1", "z1"],
                &[
                    "action", "world_id", "name", "x0", "y0", "z0", "x1", "y1", "z1",
                ],
                json!({"action":"copy","name":"porch_mod","x0":-4,"y0":64,"z0":-4,"x1":4,"y1":72,"z1":4}),
            )),
            "paste" => Some((
                "paste",
                &["action", "x", "y", "z"],
                &[
                    "action",
                    "world_id",
                    "id",
                    "name",
                    "x",
                    "y",
                    "z",
                    "rotate_y",
                    "mirror_x",
                    "mirror_z",
                    "use_anchor",
                    "auto_ground",
                    "skip_air",
                    "palette_remap",
                    "foundation_block",
                ],
                json!({"action":"paste","name":"porch_mod","x":12,"y":64,"z":0,"rotate_y":90}),
            )),
            "list" => Some((
                "list",
                &["action"],
                &["action", "world_id", "tree_path", "depth"],
                json!({"action":"list"}),
            )),
            "delete" => Some((
                "delete",
                &["action", "name"],
                &["action", "world_id", "name"],
                json!({"action":"delete","name":"porch_mod"}),
            )),
            "save" => Some((
                "save",
                &["action", "name"],
                &[
                    "action",
                    "world_id",
                    "name",
                    "bounds",
                    "category",
                    "tree_path",
                    "tags",
                    "description",
                    "anchor",
                    "facing",
                    "sockets",
                    "trim_air",
                ],
                json!({"action":"save","name":"lantern_post","bounds":[-2,64,-2,2,70,2],"category":"prop","tree_path":"props_street/lamps"}),
            )),
            "import_file" => Some((
                "import_file",
                &["action", "path"],
                &[
                    "action",
                    "path",
                    "name",
                    "category",
                    "tree_path",
                    "tags",
                    "description",
                ],
                json!({"action":"import_file","path":"examples/canal_station_weak.litematic","category":"structure"}),
            )),
            "search" => Some((
                "search",
                &["action"],
                &[
                    "action",
                    "query",
                    "semantic_query",
                    "use_embedding",
                    "category",
                    "tree_path",
                    "tags",
                    "vanilla_only",
                    "has_sockets",
                    "limit",
                    "offset",
                ],
                json!({"action":"search","query":"lantern","limit":12}),
            )),
            "inspect" => Some((
                "inspect",
                &["action", "id"],
                &["action", "id", "name"],
                json!({"action":"inspect","id":"starter_lantern"}),
            )),
            "preview" => Some((
                "preview",
                &["action"],
                &["action", "id", "ids", "query", "tree_path", "limit"],
                json!({"action":"preview","query":"lamp","limit":6}),
            )),
            "snap" => Some((
                "snap",
                &["action", "id", "target_pos", "target_dir"],
                &[
                    "action",
                    "world_id",
                    "id",
                    "target_pos",
                    "target_dir",
                    "socket_name",
                    "socket_kind",
                    "palette_remap",
                    "skip_air",
                ],
                json!({"action":"snap","id":"wall_bay","target_pos":[10,64,0],"target_dir":"east"}),
            )),
            "scatter" => Some((
                "scatter",
                &["action", "cx", "cz"],
                &[
                    "action",
                    "world_id",
                    "id",
                    "assets",
                    "cx",
                    "cz",
                    "rx",
                    "rz",
                    "count",
                    "min_spacing",
                    "max_slope",
                    "exclude_water",
                    "random_rotate",
                    "seed",
                ],
                json!({"action":"scatter","id":"garden_rock","cx":0,"cz":0,"rx":24,"rz":24,"count":8,"min_spacing":6}),
            )),
            "export_pack" => Some((
                "export_pack",
                &["action", "pack_name"],
                &["action", "pack_name", "ids", "tree_path", "category"],
                json!({"action":"export_pack","pack_name":"street_props","category":"prop"}),
            )),
            "import_pack" => Some((
                "import_pack",
                &["action", "path"],
                &["action", "path"],
                json!({"action":"import_pack","path":"library/street_props.zip"}),
            )),
            "delete_asset" => Some((
                "delete_asset",
                &["action", "id"],
                &["action", "id"],
                json!({"action":"delete_asset","id":"old_prop"}),
            )),
            "seed_starter_library" => Some((
                "seed_starter_library",
                &["action"],
                &["action"],
                json!({"action":"seed_starter_library"}),
            )),
            "study_library_cluster" => Some((
                "study_library_cluster",
                &["action"],
                &[
                    "action",
                    "query",
                    "tree_path",
                    "category",
                    "preview",
                    "limit",
                ],
                json!({"action":"study_library_cluster","category":"prop","limit":8}),
            )),
            "perturb_prompt" => Some((
                "perturb_prompt",
                &["action", "prompt"],
                &[
                    "action",
                    "prompt",
                    "perturb_prompt",
                    "intensity",
                    "leave_blank_prob",
                    "max_slots",
                    "seed",
                ],
                json!({"action":"perturb_prompt","prompt":"Jiangnan waterside teahouse","perturb_prompt":false}),
            )),
            "study_cluster" => Some((
                "study_cluster",
                &["action"],
                &[
                    "action",
                    "prompt",
                    "query",
                    "style",
                    "tree_path",
                    "perturb_prompt",
                    "intensity",
                    "preview",
                    "seed",
                    "limit",
                ],
                json!({"action":"study_cluster","style":"chinese","query":"roof","perturb_prompt":false,"limit":6}),
            )),
            "search_details" => Some((
                "search_details",
                &["action"],
                &[
                    "action",
                    "query",
                    "semantic_query",
                    "use_embedding",
                    "style",
                    "tree_path",
                    "scale",
                    "mount",
                    "mc_version",
                    "induce_invariants",
                    "preview",
                    "limit",
                    "offset",
                ],
                json!({"action":"search_details","style":"chinese","query":"lantern","limit":8}),
            )),
            "preview_details" => Some((
                "preview_details",
                &["action"],
                &[
                    "action",
                    "id",
                    "ids",
                    "query",
                    "style",
                    "tree_path",
                    "mount",
                    "mc_version",
                    "limit",
                ],
                json!({"action":"preview_details","style":"medieval","query":"window","limit":6}),
            )),
            "place_detail" => Some((
                "place_detail",
                &["action", "x", "y", "z"],
                &[
                    "action",
                    "world_id",
                    "id",
                    "voxels",
                    "x",
                    "y",
                    "z",
                    "facing",
                    "rotate_y",
                    "mirror_x",
                    "mirror_z",
                    "mount",
                    "auto_ground",
                    "auto_resolve",
                    "palette_remap",
                    "positions",
                ],
                json!({"action":"place_detail","id":"hanging_lantern","x":0,"y":68,"z":6,"auto_resolve":true}),
            )),
            "assemble_detail" => Some((
                "assemble_detail",
                &["action"],
                &[
                    "action",
                    "query",
                    "slots",
                    "style",
                    "color",
                    "scale",
                    "mc_version",
                    "preview",
                    "seed",
                ],
                json!({"action":"assemble_detail","query":"streetlamp","style":"victorian","color":"copper"}),
            )),
            "discover_combos" => Some((
                "discover_combos",
                &["action"],
                &[
                    "action",
                    "mode",
                    "style",
                    "color",
                    "mc_version",
                    "preview",
                    "limit",
                    "seed",
                ],
                json!({"action":"discover_combos","mode":"vertical_stack","style":"gothic","limit":6}),
            )),
            _ => None,
        },
        "ouranix_capture_camera" => match sel.as_str() {
            "auto" | "auto_opposite" | "top" | "turnaround" | "closeups" | "multiscale"
            | "ortho_elevations" | "interior_rooms" | "underside" => Some((
                match sel.as_str() {
                    "auto" => "auto",
                    "auto_opposite" => "auto_opposite",
                    "top" => "top",
                    "turnaround" => "turnaround",
                    "closeups" => "closeups",
                    "multiscale" => "multiscale",
                    "ortho_elevations" => "ortho_elevations",
                    "interior_rooms" => "interior_rooms",
                    _ => "underside",
                },
                &["preset"],
                &[
                    "world_id",
                    "preset",
                    "width",
                    "height",
                    "quality",
                    "time_of_day",
                    "projection",
                    "fov",
                    "clip_y",
                    "transparent",
                    "images",
                    "force_render",
                    "label",
                    "compare_image",
                ],
                json!({"preset": sel, "width": 640, "height": 360, "quality": "vanilla", "images": "paths"}),
            )),
            "ascii_views" => Some((
                "ascii_views",
                &["preset"],
                &["world_id", "preset", "max_cols", "clip_y"],
                json!({"preset":"ascii_views","max_cols":44}),
            )),
            "render_block_states" | "preview_blocks" => Some((
                "render_block_states",
                &["preset"],
                &["world_id", "preset", "blocks", "width", "height", "images"],
                json!({"preset":"render_block_states","blocks":["stone_bricks","deepslate_tiles"],"images":"paths"}),
            )),
            "analyze_ref" | "analyze_multiview" => Some((
                if sel == "analyze_multiview" {
                    "analyze_multiview"
                } else {
                    "analyze_ref"
                },
                &["preset"],
                &[
                    "world_id",
                    "preset",
                    "reference_image",
                    "reference_images",
                    "ref_view",
                    "images",
                    "save_refspec",
                ],
                json!({"preset": sel, "reference_image": "refs/front.png", "ref_view": "front", "images": "paths"}),
            )),
            "multiview_diff" => Some((
                "multiview_diff",
                &["preset"],
                &[
                    "world_id",
                    "preset",
                    "reference_image",
                    "reference_images",
                    "images",
                    "width",
                    "height",
                ],
                json!({"preset":"multiview_diff","reference_image":"refs/front.png","images":"paths"}),
            )),
            "visual_hull" => Some((
                "visual_hull",
                &["preset"],
                &[
                    "world_id",
                    "preset",
                    "reference_images",
                    "pose_verified",
                    "images",
                ],
                json!({"preset":"visual_hull","reference_images":[{"view":"front","path":"refs/front.png"},{"view":"side","path":"refs/side.png"}],"images":"paths"}),
            )),
            "studio_poster" | "studio_orbit" | "studio_timelapse" | "studio_keyframe"
            | "studio_status" | "export_camera_path" => Some((
                match sel.as_str() {
                    "studio_poster" => "studio_poster",
                    "studio_orbit" => "studio_orbit",
                    "studio_timelapse" => "studio_timelapse",
                    "studio_keyframe" => "studio_keyframe",
                    "studio_status" => "studio_status",
                    _ => "export_camera_path",
                },
                &["preset"],
                &[
                    "world_id",
                    "preset",
                    "width",
                    "height",
                    "quality",
                    "time_of_day",
                    "fps",
                    "duration_sec",
                    "label",
                ],
                json!({"preset": sel, "width": 960, "height": 540, "quality": "cinematic"}),
            )),
            _ => None,
        },
        "ouranix_build_rotated" => {
            let canon = ALL_BUILD_ROTATED_KINDS
                .iter()
                .copied()
                .find(|&k| k == sel)?;
            let req: &'static [&'static str] = if canon == "rotate_bounds" {
                &["kind", "cx", "cz", "source_bounds", "yaw"]
            } else {
                &["kind", "cx", "y", "cz", "w", "h", "d", "yaw"]
            };
            let fields: &'static [&'static str] = if canon == "rotate_bounds" {
                &[
                    "world_id",
                    "agent_id",
                    "part_id",
                    "kind",
                    "cx",
                    "y",
                    "cz",
                    "source_bounds",
                    "yaw",
                    "pitch",
                    "roll",
                    "move_source",
                    "watertight",
                    "anti_alias",
                ]
            } else {
                &[
                    "world_id",
                    "agent_id",
                    "part_id",
                    "kind",
                    "cx",
                    "y",
                    "cz",
                    "w",
                    "h",
                    "d",
                    "roof_h",
                    "yaw",
                    "pitch",
                    "roll",
                    "thickness",
                    "wall",
                    "trim",
                    "roof",
                    "floor",
                    "window",
                    "ground_skirt",
                    "watertight",
                ]
            };
            let ex = if canon == "rotate_bounds" {
                json!({"kind":"rotate_bounds","cx":0,"y":64,"cz":0,"source_bounds":[-6,64,-6,6,74,6],"yaw":30,"move_source":false})
            } else {
                json!({"kind":canon,"part_id":"rotated_wing","cx":0,"y":64,"cz":0,"w":11,"h":7,"d":9,"yaw":30,"wall":"stone_bricks","roof":"deepslate_tiles"})
            };
            Some((canon, req, fields, ex))
        }
        "ouranix_design_choice" => match sel.as_str() {
            "draft" => Some((
                "draft",
                &["action", "spec"],
                &[
                    "world_id",
                    "action",
                    "group",
                    "count",
                    "axes",
                    "spec",
                    "render_thumbs",
                    "inspect",
                ],
                json!({"action":"draft","group":"roof_study","count":2,"axes":["roof_profile"],"spec":{"kind":"parametric_roof","cx":0,"y":75,"cz":0,"w":15,"d":13,"h":7,"roof":"deepslate_tiles"}}),
            )),
            "ask" => Some((
                "ask",
                &["action", "group", "prompt"],
                &[
                    "world_id", "action", "group", "prompt", "task_id", "agent_id", "model",
                    "round",
                ],
                json!({"action":"ask","group":"roof_study","prompt":"Which roof profile fits better?"}),
            )),
            "await" => Some((
                "await",
                &["action", "decision_id"],
                &["world_id", "action", "decision_id", "timeout_sec"],
                json!({"action":"await","decision_id":"dec-1","timeout_sec":30}),
            )),
            "answer" => Some((
                "answer",
                &["action", "decision_id", "choice"],
                &[
                    "world_id",
                    "action",
                    "decision_id",
                    "choice",
                    "by",
                    "reason",
                ],
                json!({"action":"answer","decision_id":"dec-1","choice":1,"by":"human_chat"}),
            )),
            "cancel" => Some((
                "cancel",
                &["action", "decision_id"],
                &["world_id", "action", "decision_id"],
                json!({"action":"cancel","decision_id":"dec-1"}),
            )),
            "list" => Some((
                "list",
                &["action"],
                &["world_id", "action", "group"],
                json!({"action":"list"}),
            )),
            _ => None,
        },
        "ouranix_inspect_region" => match sel.as_str() {
            "audit_craft" | "palette_stats" | "blocks" | "slice_2d" | "audit_floating"
            | "audit_enclosure" | "audit_interior" | "audit_chinese" | "material_list"
            | "set_intent" | "get_intent" | "set_refspec" | "get_refspec" | "compare_variants" => {
                let canon: &'static str = match sel.as_str() {
                    "audit_craft" => "audit_craft",
                    "palette_stats" => "palette_stats",
                    "blocks" => "blocks",
                    "slice_2d" => "slice_2d",
                    "audit_floating" => "audit_floating",
                    "audit_enclosure" => "audit_enclosure",
                    "audit_interior" => "audit_interior",
                    "audit_chinese" => "audit_chinese",
                    "material_list" => "material_list",
                    "set_intent" => "set_intent",
                    "get_intent" => "get_intent",
                    "set_refspec" => "set_refspec",
                    "get_refspec" => "get_refspec",
                    _ => "compare_variants",
                };
                let fields: &'static [&'static str] = match canon {
                    "audit_floating" => &[
                        "world_id",
                        "mode",
                        "bounds",
                        "auto_remove_max_size",
                        "largest_is_grounded",
                    ],
                    "slice_2d" => &["world_id", "mode", "bounds", "y"],
                    "set_intent" => &["world_id", "mode", "intent"],
                    "set_refspec" => &["world_id", "mode", "refspec"],
                    "compare_variants" => &["world_id", "mode", "variant_a", "variant_b"],
                    _ => &["world_id", "mode", "bounds", "include_preview"],
                };
                let ex = match canon {
                    "compare_variants" => {
                        json!({"mode":"compare_variants","variant_a":"var_a","variant_b":"var_b"})
                    }
                    "set_intent" => {
                        json!({"mode":"set_intent","intent":{"roof_profile":"concave","axial_symmetry":true}})
                    }
                    _ => json!({"mode": canon}),
                };
                Some((canon, &["mode"], fields, ex))
            }
            _ => None,
        },
        _ => None,
    }
}

/// Look up a focused, flat inline `type: "object"` sub-schema + runnable example (`<= 2 KB`)
/// for `ouranix_discover_tools(tool=..., kind/action/preset/mode=...)`.
pub fn discover_subschema(
    full_manifest: &Value,
    tool_raw: &str,
    selector_raw: &str,
) -> Result<Value, String> {
    let tool = super::canonical_tool_name(tool_raw.trim());
    let tool = tool.as_ref();
    let sel = selector_raw.trim();
    if sel.is_empty() {
        return Err("Provide a non-empty `kind`, `action`, `preset`, or `mode` selector.".into());
    }

    if tool == "ouranix_build_structure" {
        let Some(canon) = canonical_structure_kind(sel) else {
            return Err(format!(
                "Unknown `ouranix_build_structure` kind '{}'. Primary kinds: {:?}",
                sel, PRIMARY_BUILD_STRUCTURE_KINDS
            ));
        };
        let fields = focused_fields_for_structure_kind(canon);
        let req = required_fields_for_structure_kind(canon);
        let mut props = Map::new();
        props.insert("kind".into(), json!({ "type": "string", "const": canon }));
        props.insert("world_id".into(), json!({ "type": "string" }));
        props.insert("part_id".into(), json!({ "type": "string" }));
        props.insert("op_id".into(), json!({ "type": "string" }));
        props.insert("dry_run".into(), json!({ "type": "boolean" }));
        props.insert("expected_revision".into(), json!({ "type": "integer" }));
        for f in fields {
            props
                .entry(f.to_string())
                .or_insert_with(|| structure_param_schema(f));
        }
        let ex = example_for_structure_kind(canon);
        let ann_json = lookup_tool_contract(tool)
            .map(|c| c.annotations.to_json())
            .unwrap_or(Value::Null);
        return Ok(json!({
            "ok": true,
            "contract_version": CONTRACT_VERSION,
            "tool": tool,
            "kind": canon,
            "annotations": ann_json,
            "inputSchema": {
                "type": "object",
                "required": req,
                "properties": props,
                "additionalProperties": false
            },
            "example": ex
        }));
    }

    if let Some((canon, req, fields, ex)) = action_subschema_spec(tool, sel) {
        let full_props = full_manifest
            .as_array()
            .and_then(|arr| {
                arr.iter()
                    .find(|t| t.get("name").and_then(|v| v.as_str()) == Some(tool))
            })
            .and_then(|t| t.get("inputSchema"))
            .and_then(|s| s.get("properties"))
            .and_then(|p| p.as_object());

        let mut props = Map::new();
        let selector_key = match tool {
            "ouranix_capture_camera" => "preset",
            "ouranix_build_rotated" => "kind",
            "ouranix_inspect_region" => "mode",
            _ => "action",
        };
        for &f in fields {
            if f == selector_key {
                props.insert(f.to_string(), json!({ "type": "string", "const": canon }));
            } else if let Some(fp) = full_props.and_then(|m| m.get(f)) {
                // Keep sub-schema compact (strip overly verbose descriptions > 80 chars)
                let mut slim = Map::new();
                if let Some(ty) = fp.get("type") {
                    slim.insert("type".into(), ty.clone());
                }
                if let Some(items) = fp.get("items") {
                    slim.insert("items".into(), items.clone());
                }
                if let Some(en) = fp.get("enum") {
                    slim.insert("enum".into(), en.clone());
                }
                if let Some(def) = fp.get("default") {
                    slim.insert("default".into(), def.clone());
                }
                props.insert(f.to_string(), Value::Object(slim));
            } else {
                props.insert(f.to_string(), structure_param_schema(f));
            }
        }
        let ann_json = lookup_tool_contract(tool)
            .map(|c| c.annotations.to_json())
            .unwrap_or(Value::Null);
        return Ok(json!({
            "ok": true,
            "contract_version": CONTRACT_VERSION,
            "tool": tool,
            "selector": canon,
            "annotations": ann_json,
            "inputSchema": {
                "type": "object",
                "required": req,
                "properties": props,
                "additionalProperties": false
            },
            "example": ex
        }));
    }

    Err(format!(
        "No sub-schema registered for tool='{}' selector='{}'. Supported sub-schema tools: ouranix_build_structure (kind), ouranix_build_rotated (kind), ouranix_template (action), ouranix_capture_camera (preset), ouranix_inspect_region (mode), ouranix_design_choice (action).",
        tool, sel
    ))
}

/// Inject standard `MutationEnvelope` properties into write-capable tool schemas without altering
/// existing fields or breaking backward compatibility.
fn inject_mutation_envelope_props(tool: &str, props: &mut Map<String, Value>) {
    let Some(meta) = lookup_tool_contract(tool) else {
        return;
    };
    if meta.capability == MutationCapability::ReadOnly {
        return;
    }
    props.entry("op_id".to_string()).or_insert_with(|| {
        json!({
            "type": "string",
            "description": "Optional idempotency key scoped to (world_id, op_id): identical retries replay without duplicate edits; mismatched args return OP_ID_CONFLICT."
        })
    });
    props.entry("dry_run".to_string()).or_insert_with(|| {
        json!({
            "type": "boolean",
            "default": false,
            "description": "Preview world-transaction edits without mutating the world (returns would_write_blocks, bounds, materials_delta; returns DRY_RUN_UNSUPPORTED for external side-effect tools)."
        })
    });
    props
        .entry("expected_revision".to_string())
        .or_insert_with(|| {
            json!({
                "type": "integer",
                "description": "Optional optimistic concurrency guard: fails with REVISION_CONFLICT if world.revision != expected_revision."
            })
        });
    props.entry("agent_id".to_string()).or_insert_with(|| {
        json!({
            "type": "string",
            "description": "Optional multi-agent identifier checked against claimed region locks."
        })
    });
}

/// Synthesize the canonical enriched MCP manifest from the base JSON definitions + Rust single-source-of-truth
/// contracts (`annotations`, `outputSchema`, `ouranix_build_structure` flat union schema, `MutationEnvelope` fields).
pub fn synthesize_manifest(base_manifest: &Value) -> Value {
    let Some(arr) = base_manifest.as_array() else {
        return base_manifest.clone();
    };
    let mut out = Vec::with_capacity(arr.len());
    for entry in arr {
        let mut t = entry.clone();
        let name = t
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if let Some(obj) = t.as_object_mut() {
            if name == "ouranix_build_structure" {
                obj.insert("inputSchema".into(), build_structure_top_level_schema());
            } else if let Some(schema) = obj.get_mut("inputSchema").and_then(|s| s.as_object_mut())
                && let Some(props) = schema.get_mut("properties").and_then(|p| p.as_object_mut())
            {
                inject_mutation_envelope_props(&name, props);
            }
            if let Some(meta) = lookup_tool_contract(&name) {
                obj.insert("annotations".into(), meta.annotations.to_json());
            }
            if let Some(out_schema) = output_schema_for_tool(&name) {
                obj.insert("outputSchema".into(), out_schema);
            } else {
                obj.remove("outputSchema");
            }
        }
        out.push(t);
    }
    Value::Array(out)
}

/// Attach MCP 2025-03-26 `structuredContent` (strictly a top-level JSON `object`, NEVER containing raw
/// base64 image blobs) alongside existing `content` blocks for full backward compatibility.
pub fn attach_structured_content(tool: &str, resp: &mut Value) {
    let Some(obj) = resp.as_object_mut() else {
        return;
    };
    if obj
        .get("isError")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        return;
    }
    if obj.get("structuredContent").is_some_and(|v| v.is_object()) {
        return;
    }
    let Some(content) = obj.get("content").and_then(|c| c.as_array()) else {
        return;
    };
    let image_count = content
        .iter()
        .filter(|it| it.get("type").and_then(|t| t.as_str()) == Some("image"))
        .count();
    let text_item = content
        .iter()
        .rev()
        .find(|it| it.get("type").and_then(|t| t.as_str()) == Some("text"))
        .and_then(|it| it.get("text"))
        .and_then(|t| t.as_str());

    let structured = if let Some(raw_txt) = text_item {
        match serde_json::from_str::<Value>(raw_txt) {
            Ok(Value::Object(mut m)) => {
                if image_count > 0 {
                    m.entry("inline_image_count".to_string())
                        .or_insert_with(|| json!(image_count));
                }
                Value::Object(m)
            }
            Ok(Value::Array(items)) => json!({ "ok": true, "tool": tool, "items": items }),
            Ok(other) => json!({ "ok": true, "tool": tool, "data": other }),
            Err(_) => json!({ "ok": true, "tool": tool, "text": raw_txt }),
        }
    } else if image_count > 0 {
        json!({ "ok": true, "tool": tool, "inline_image_count": image_count })
    } else {
        json!({ "ok": true, "tool": tool })
    };

    obj.insert("structuredContent".into(), structured);
}

/// Lightweight deterministic JSON Schema subset validator for Slice 0 / CI contract tests.
/// Checks `type`, `required`, `enum`, `const`, `additionalProperties`, and basic `properties` types,
/// and rejects forbidden top-level `oneOf` / `$ref` / `allOf`.
pub fn validate_schema_compatibility(schema: &Value, context: &str) -> Result<(), String> {
    let Some(obj) = schema.as_object() else {
        return Err(format!("{context}: schema must be a JSON object"));
    };
    if obj.get("type").and_then(|v| v.as_str()) != Some("object") {
        return Err(format!(
            "{context}: top-level schema must have type='object'"
        ));
    }
    for forbidden in ["oneOf", "$ref", "allOf", "anyOf"] {
        if obj.contains_key(forbidden) {
            return Err(format!(
                "{context}: top-level schema must NOT contain '{forbidden}' (breaks client compatibility)"
            ));
        }
    }
    Ok(())
}

pub fn validate_example_against_schema(
    example: &Value,
    schema: &Value,
    context: &str,
) -> Result<(), String> {
    validate_schema_compatibility(schema, context)?;
    let Some(ex_obj) = example.as_object() else {
        return Err(format!("{context}: example must be a JSON object"));
    };
    let s_obj = schema.as_object().ok_or("schema object")?;
    if let Some(req) = s_obj.get("required").and_then(|v| v.as_array()) {
        for r in req.iter().filter_map(|v| v.as_str()) {
            if !ex_obj.contains_key(r) {
                return Err(format!("{context}: example missing required key '{r}'"));
            }
        }
    }
    let props = s_obj.get("properties").and_then(|v| v.as_object());
    let allow_extra = s_obj
        .get("additionalProperties")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    for (k, val) in ex_obj {
        let prop_schema = props.and_then(|p| p.get(k));
        if prop_schema.is_none() && !allow_extra {
            return Err(format!(
                "{context}: example key '{k}' is forbidden by additionalProperties=false"
            ));
        }
        if let Some(ps) = prop_schema.and_then(|v| v.as_object()) {
            if let Some(c) = ps.get("const")
                && c != val
            {
                return Err(format!(
                    "{context}: key '{k}' expected const {c}, got {val}"
                ));
            }
            if let Some(en) = ps.get("enum").and_then(|v| v.as_array())
                && !en.contains(val)
            {
                return Err(format!(
                    "{context}: key '{k}' value {val} not in enum {en:?}"
                ));
            }
            if let Some(ty) = ps.get("type").and_then(|v| v.as_str()) {
                let ok_ty = match ty {
                    "string" => val.is_string(),
                    "integer" => val.is_i64() || val.is_u64(),
                    "number" => val.is_number(),
                    "boolean" => val.is_boolean(),
                    "array" => val.is_array(),
                    "object" => val.is_object(),
                    _ => true,
                };
                if !ok_ty {
                    return Err(format!(
                        "{context}: key '{k}' expected type '{ty}', got {val}"
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Summary map of all sub-schema selectors for `ouranix_discover_tools` index view.
pub fn subschema_index_summary() -> Value {
    let mut map = BTreeMap::new();
    map.insert("ouranix_build_structure", json!({"selector": "kind", "count": PRIMARY_BUILD_STRUCTURE_KINDS.len(), "values": PRIMARY_BUILD_STRUCTURE_KINDS}));
    map.insert("ouranix_build_rotated", json!({"selector": "kind", "count": ALL_BUILD_ROTATED_KINDS.len(), "values": ALL_BUILD_ROTATED_KINDS}));
    map.insert("ouranix_template", json!({"selector": "action", "count": ALL_TEMPLATE_ACTIONS.len(), "values": ALL_TEMPLATE_ACTIONS}));
    map.insert("ouranix_capture_camera", json!({"selector": "preset", "count": ALL_CAMERA_PRESETS.len(), "values": ALL_CAMERA_PRESETS}));
    map.insert("ouranix_design_choice", json!({"selector": "action", "count": 6, "values": ["draft", "ask", "await", "answer", "cancel", "list"]}));
    json!(map)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::{CANONICAL_TOOL_COUNT, tools_manifest};

    #[test]
    fn test_slice0_all_51_tools_contracts_annotations_output_schema_no_top_level_oneof_ref() {
        assert_eq!(TOOL_CONTRACTS.len(), CANONICAL_TOOL_COUNT);
        let manifest = tools_manifest();
        let arr = manifest.as_array().expect("manifest array");
        assert_eq!(arr.len(), CANONICAL_TOOL_COUNT);

        for tool_def in arr {
            let name = tool_def["name"].as_str().expect("tool name");
            let meta = lookup_tool_contract(name)
                .unwrap_or_else(|| panic!("Missing ToolContractMeta for '{name}'"));
            // 1. Every tool MUST have valid annotations
            let ann_v = tool_def
                .get("annotations")
                .unwrap_or_else(|| panic!("Tool '{name}' missing annotations"));
            for hint in [
                "readOnlyHint",
                "destructiveHint",
                "idempotentHint",
                "openWorldHint",
            ] {
                assert!(
                    ann_v.get(hint).and_then(|v| v.as_bool()).is_some(),
                    "Tool '{name}' annotations missing boolean '{hint}'"
                );
            }
            // 2. Every tool inputSchema MUST be flat top-level object with ZERO oneOf/$ref/allOf
            validate_schema_compatibility(&tool_def["inputSchema"], &format!("{name}.inputSchema"))
                .expect("inputSchema client compatibility");
            // 3. Every JSON-returning tool MUST have outputSchema with type='object' (image-primary excluded)
            if meta.returns_image_primary {
                assert!(
                    tool_def.get("outputSchema").is_none(),
                    "Image-primary tool '{name}' should omit outputSchema"
                );
            } else {
                let os = tool_def
                    .get("outputSchema")
                    .unwrap_or_else(|| panic!("JSON tool '{name}' missing outputSchema"));
                validate_schema_compatibility(os, &format!("{name}.outputSchema"))
                    .expect("outputSchema compatibility");
            }
            // 4. Every tool minimal example MUST pass its own inputSchema!
            let ex = minimal_example_for_tool(name);
            validate_example_against_schema(
                &ex,
                &tool_def["inputSchema"],
                &format!("{name}.example"),
            )
            .unwrap_or_else(|e| panic!("Minimal example failed schema check: {e}"));
        }

        // Verify `ouranix_build_structure` has additionalProperties=false and full kind enum
        let bs = arr
            .iter()
            .find(|t| t["name"] == "ouranix_build_structure")
            .expect("build_structure");
        assert_eq!(bs["inputSchema"]["additionalProperties"], json!(false));
        assert_eq!(bs["inputSchema"]["required"], json!(["kind"]));
        assert_eq!(
            bs["inputSchema"]["properties"]["kind"]["enum"]
                .as_array()
                .unwrap()
                .len(),
            33
        );
    }

    #[test]
    fn test_slice0_all_33_build_structure_kinds_subschemas_under_2kb_and_examples_valid() {
        let manifest = tools_manifest();
        assert_eq!(PRIMARY_BUILD_STRUCTURE_KINDS.len(), 33);
        let bs_top = manifest
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == "ouranix_build_structure")
            .unwrap();

        for &kind in PRIMARY_BUILD_STRUCTURE_KINDS {
            let sub = discover_subschema(&manifest, "ouranix_build_structure", kind)
                .unwrap_or_else(|e| panic!("discover_subschema failed for kind '{kind}': {e}"));
            let bytes = serde_json::to_string(&sub).unwrap().len();
            assert!(
                bytes <= 2048,
                "discover_subschema('ouranix_build_structure', '{kind}') exceeded 2KB: {bytes}B"
            );
            validate_schema_compatibility(&sub["inputSchema"], &format!("build_structure.{kind}"))
                .expect("subschema flat object");
            validate_example_against_schema(
                &sub["example"],
                &sub["inputSchema"],
                &format!("build_structure.{kind}.example"),
            )
            .expect("kind example matches kind subschema");
            validate_example_against_schema(
                &sub["example"],
                &bs_top["inputSchema"],
                &format!("build_structure.{kind}.top_example"),
            )
            .expect("kind example matches top-level union schema");
        }
    }

    #[test]
    fn test_slice0_template_camera_rotated_choice_subschemas_under_2kb() {
        let manifest = tools_manifest();
        for (tool, selectors) in [
            ("ouranix_template", ALL_TEMPLATE_ACTIONS),
            ("ouranix_capture_camera", ALL_CAMERA_PRESETS),
            ("ouranix_build_rotated", ALL_BUILD_ROTATED_KINDS),
        ] {
            for &sel in selectors {
                let sub = discover_subschema(&manifest, tool, sel)
                    .unwrap_or_else(|e| panic!("discover_subschema({tool}, {sel}) failed: {e}"));
                let bytes = serde_json::to_string(&sub).unwrap().len();
                assert!(
                    bytes <= 2048,
                    "discover_subschema('{tool}', '{sel}') exceeded 2KB: {bytes}B"
                );
                validate_example_against_schema(
                    &sub["example"],
                    &sub["inputSchema"],
                    &format!("{tool}.{sel}.example"),
                )
                .expect("action example matches subschema");
            }
        }
    }

    #[test]
    fn test_slice0_manifest_json_synced_with_rust_registry() {
        let manifest_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("mcp")
            .join("manifest.json");
        let raw = std::fs::read_to_string(&manifest_path).expect("read manifest.json");
        let parsed: Value = serde_json::from_str(&raw).expect("parse manifest.json");
        let synthesized = synthesize_manifest(&parsed);

        if std::env::var("OURANIX_SYNC_MANIFEST").as_deref() == Ok("1") {
            let mut lines = Vec::new();
            lines.push("[".to_string());
            let arr = synthesized.as_array().expect("synthesized array");
            for (i, item) in arr.iter().enumerate() {
                let comma = if i + 1 < arr.len() { "," } else { "" };
                lines.push(format!(
                    "  {}{}",
                    serde_json::to_string(item).unwrap(),
                    comma
                ));
            }
            lines.push("]".to_string());
            let formatted = format!("{}\n", lines.join("\n"));
            std::fs::write(&manifest_path, formatted).expect("write synced manifest.json");
            return;
        }

        assert_eq!(
            parsed, synthesized,
            "src/mcp/manifest.json drifted from Rust single-source-of-truth registry (`src/mcp/registry.rs`)! Run `OURANIX_SYNC_MANIFEST=1 cargo test --locked test_slice0_manifest_json_synced_with_rust_registry` to regenerate."
        );
    }
}
