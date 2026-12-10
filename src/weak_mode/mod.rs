//! Weak-mode MCP profile (`?profile=weak`, 14 tools), deterministic heuristic craft auditor (`audit_craft`), and 6-stage ledger.
//!
//! - **Is / Is not**: An opt-in guardrail layer for lightweight/fast models restricting tool surface to 14
//!   canonical `ouranix_*` tools and gating exports behind structural integrity checks in `audit_craft`;
//!   NOT an objective aesthetic truth oracle and MUST NOT alter behavior on the default full `/mcp` (51-tool) profile.
//! - **Must / Must not**: MUST NOT hardcode architectural styles, presets, or block palettes into defaults.
//!   MUST isolate built architecture from surrounding mountain/wilderness terrain via `world.arch_edit_bounds`
//!   and separate blocking structural defects from non-blocking stylistic advisories.
//!   `liveliness_score` MUST penalize isolated high-entropy stair/slab spam (3x3 micro-fragment penalty)
//!   and reward material continuity so weak models cannot game the score with noisy block piles.
//! - **Boundaries & caveats**: Export gating applies ONLY under `McpProfile::Weak` (or Pure-TCP
//!   `export(..., check=True)`). Heuristic weights catch structural failures, flat boxes, and glaring
//!   defects deterministically, but visual inspection via `capture_camera` remains authoritative.

use crate::enclosure::run_enclosure_audit;
use crate::ops_geom::op_inspect_region;
use crate::palette::BlockShape;
use crate::world::World;
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};

/// Canonical set of export tools gated by Weak-Mode (`?profile=weak`) and Pure-TCP Craft Gate.
pub fn is_gated_export_tool(tool: &str) -> bool {
    matches!(
        tool,
        "ouranix_export_world"
            | "ouranix_export_litematic"
            | "ouranix_export_schem"
            | "ouranix_export_schematic"
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpProfile {
    Full,
    Weak,
    Progressive,
}

pub(super) static DEFAULT_PROFILE: AtomicU8 = AtomicU8::new(2); // 0 = Full, 1 = Weak, 2 = Progressive (default)

pub fn set_default_profile(p: McpProfile) {
    let code = match p {
        McpProfile::Full => 0,
        McpProfile::Weak => 1,
        McpProfile::Progressive => 2,
    };
    DEFAULT_PROFILE.store(code, Ordering::Relaxed);
}

pub fn default_profile() -> McpProfile {
    match DEFAULT_PROFILE.load(Ordering::Relaxed) {
        0 => McpProfile::Full,
        1 => McpProfile::Weak,
        _ => McpProfile::Progressive,
    }
}

impl McpProfile {
    pub fn parse(raw: Option<&str>) -> Option<Self> {
        let s = raw?.trim().to_ascii_lowercase();
        match s.as_str() {
            "" => None,
            "weak" | "flash" | "lite" | "guided" | "coach" | "weak_ver" => Some(Self::Weak),
            "progressive" | "prog" | "discover" | "compact" | "default" => Some(Self::Progressive),
            "full" | "pro" | "flagship" => Some(Self::Full),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Weak => "weak",
            Self::Progressive => "progressive",
        }
    }
}

pub fn progressive_server_instructions() -> &'static str {
    concat!(
        "Ouranix v",
        env!("CARGO_PKG_VERSION"),
        " Progressive Discovery Mode (default `/mcp`, ~16 KB vs ~100 KB full): exposes 14 core tools + `ouranix_discover_tools(domain|query)` to keep initial schema context lean. ",
        "Default collaborative workflow (unless the user asks for autonomous one-shot completion): at key architectural trade-offs (roof silhouette, massing, facade palette), call `ouranix_design_choice(action='draft')` -> `ask` -> `await` (degrade to chat options + `answer` if `ws_clients == 0`); number of rounds follows user preference. ",
        "Call `ouranix_discover_tools(domain='mods'|'terrain'|'paint'|'audit'|'camera'|'export'|'template'|'display'|'collab'|'world'|'build')` on demand to expand full inputSchemas; all 51 tools are directly callable at any time (or connect to `/mcp?profile=full` for the complete upfront manifest). ",
        "Pass `compact: true` to any write/query/audit tool to receive minimal compact JSON receipts."
    )
}

pub fn weak_server_instructions() -> &'static str {
    concat!(
        "Ouranix v",
        env!("CARGO_PKG_VERSION"),
        " Weak Mode (`?profile=weak`, 14 tools). ",
        "Workflow: S1 site (`ouranix_sculpt_terrain`/plinth) -> S2 volumes & roofs (`ouranix_build_structure`, avoid plain `ouranix_fill_box` for exteriors) -> ",
        "S3 3D relief (`cga_facade`/`ouranix_template`) -> S4 palette/weathering (`ouranix_replace_blocks`, supports `solve_palette_only=true, anchor=...` CIELAB solver) -> ",
        "S5 landscape/interior (`tree`/`interior_structure`/lights) -> S6 verify (`ouranix_resolve_world` -> `ouranix_inspect_region(mode='audit_craft')` -> `ouranix_capture_camera` -> `ouranix_export_world`). ",
        "Follow `_weak_coach` next step; export requires zero blocking defects in `audit_craft`."
    )
}

/// Curated 14-tool ultra-compact Weak-Model manifest (~10.5 KB vs 88 KB = ~88% smaller!)
/// Zero hardcoded style/palette samples; uses exact canonical `ouranix_*` tool names.
pub fn weak_tools_manifest() -> Value {
    let mut tools = json!([
        {
            "name": "ouranix_new_world",
            "description": "Create or reset a world (MC 1.21.11 default). Call first for a clean canvas.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "name": { "type": "string" },
                    "mc_version": { "type": "string", "enum": ["1.20.1", "1.21.1", "1.21.11", "26.3"], "default": "1.21.11" }
                }
            }
        },
        {
            "name": "ouranix_list_mod_blocks",
            "description": "Discover real MC blocks & visual affordances by color, role, shape, or keyword so you can compose your own harmonious palette without guessing block IDs.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "query": { "type": "string" },
                    "color": { "type": "string" },
                    "tree_path": { "type": "string" },
                    "limit": { "type": "integer", "default": 24 }
                }
            }
        },
        {
            "name": "ouranix_sculpt_terrain",
            "description": "Stage S1: Sculpt natural terrain relief, hills, water, or a flattened build plaza (`center_plaza_r`, `center_plaza_y`).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string", "description": "Target world ID" },
                    "cx": { "type": "integer", "default": 0, "description": "Center X coordinate" },
                    "cz": { "type": "integer", "default": 0, "description": "Center Z coordinate" },
                    "rx": { "type": "integer", "default": 48, "description": "X half-radius in blocks" },
                    "rz": { "type": "integer", "default": 48, "description": "Z half-radius in blocks" },
                    "profile": {
                        "type": "string",
                        "enum": ["hill", "flat", "alpine_peaks", "archipelago", "canyon_mesa"],
                        "default": "hill",
                        "description": "Terrain heightfield archetype"
                    },
                    "base_y": { "type": "integer", "default": 64, "description": "Ground surface Y elevation" },
                    "depth": { "type": "integer", "default": 4, "description": "Soil/stone pad depth below base_y for flat profile" },
                    "water_y": { "type": "integer", "default": 60, "description": "Water surface Y elevation" },
                    "peak_height": { "type": "integer", "default": 24, "description": "Max relief height above base_y" },
                    "center_plaza_r": { "type": "number", "default": 24, "description": "Flat hilltop/plaza radius for building" },
                    "center_plaza_y": { "type": "integer", "default": 64, "description": "Target Y elevation of flattened plaza" }
                }
            }
        },
        {
            "name": "ouranix_build_structure",
            "description": "Stage S2/S3/S5 PRIMARY ARCHITECTURAL COMPILER (Weak Mode defaults `detail_level='high'`, `furnish=true`, `watertight=true`, deriving all trim/coping neutrally from your own chosen blocks!).",
            "inputSchema": {
                "type": "object",
                "required": ["kind"],
                "properties": {
                    "world_id": { "type": "string", "description": "Target world ID" },
                    "part_id": { "type": "string", "description": "Named part ID for `@part.anchor` chaining and local repair" },
                    "kind": {
                        "type": "string",
                        "enum": [
                            "hall_box", "cyl_tower", "courtyard_wall", "plinth", "colonnade",
                            "arch_bridge", "staircase", "roof_gable", "roof_hip", "roof_pagoda",
                            "roof_dome", "roof_spire", "parametric_roof", "parametric_vault",
                            "east_asian_roof", "chinese_column_grid", "multi_wing_roof",
                            "cga_facade", "macro_massing", "site_grounding", "site_connector",
                            "terrain_grade", "seam_blend", "urban_parcel_fabric", "morphogen_spec",
                            "interior_structure", "interior_staircase", "roof_truss",
                            "tree", "garden_rock", "waterfall", "garden_path", "garden_bridge"
                        ],
                        "description": "Architectural primitive kind: volumes (hall_box, cyl_tower, courtyard_wall, plinth, colonnade), roofs (parametric_roof, east_asian_roof, roof_gable, roof_hip, roof_spire, roof_dome, parametric_vault, multi_wing_roof), detail/interior (cga_facade, interior_structure, interior_staircase, roof_truss), site/landscape (tree, garden_rock, waterfall, garden_path, garden_bridge, arch_bridge, staircase)."
                    },
                    "cx": { "type": "integer", "description": "Center X coordinate" },
                    "y": { "description": "Base Y integer or `@part.roof_y` / `@part.top_y` anchor string" },
                    "cz": { "type": "integer", "description": "Center Z coordinate" },
                    "x": { "type": "integer", "description": "Origin X (for tree/garden_rock/waterfall)" },
                    "z": { "type": "integer", "description": "Origin Z (for tree/garden_rock/waterfall)" },
                    "w": { "type": "integer", "description": "Width along X (blocks)" },
                    "h": { "type": "integer", "description": "Height along Y (blocks)" },
                    "d": { "type": "integer", "description": "Depth along Z (blocks)" },
                    "r": { "type": "number", "description": "Radius in blocks (cyl_tower, roof_spire, roof_dome)" },
                    "wall": { "type": "string", "description": "Primary wall block ID" },
                    "trim": { "type": "string", "description": "Trim/cornice/eave block ID" },
                    "pillar": { "type": "string", "description": "Corner/bay column block ID" },
                    "cap": { "type": "string", "description": "Parapet/wall coping block ID" },
                    "roof": { "type": "string", "description": "Roof surface block ID" },
                    "foundation": { "type": "string", "description": "Plinth/foundation block ID" },
                    "porch_side": { "type": "string", "enum": ["north", "south", "east", "west", "none"], "description": "Recessed entrance porch side for hall_box" },
                    "jetty": { "type": "boolean", "description": "Enable cantilevered upper story overhang on hall_box" },
                    "crenellated": { "type": "boolean", "description": "Add crenellated battlements on top rim" },
                    "profile": { "type": "string", "enum": ["concave", "convex", "gambrel", "mansard", "gable", "hip", "bell", "onion"], "description": "Curvature profile for parametric_roof" },
                    "species": { "type": "string", "enum": ["oak", "birch", "spruce", "dark_oak", "cherry", "pine", "willow", "weeping_willow", "bamboo", "maple", "palm"], "description": "Tree species for kind='tree'" },
                    "bounds": { "type": "array", "items": { "type": "integer" }, "description": "[x0,y0,z0,x1,y1,z1] bounding box (wrap outer walls for interior_structure)" },
                    "points": { "type": "array", "description": "Polyline control points [[x,z], ...] for garden_path" }
                },
                "additionalProperties": true
            }
        },
        {
            "name": "ouranix_build_rotated",
            "description": "Stage S2/S3 OBLIQUE ROTATION & ENTROPY: Build watertight yaw/pitch/roll rotated structures OR rotate an existing region (`kind='rotate_bounds'`) to break rigid 0°/90° grids.",
            "inputSchema": {
                "type": "object",
                "required": ["kind", "cx", "cz"],
                "properties": {
                    "world_id": { "type": "string", "description": "Target world ID" },
                    "kind": {
                        "type": "string",
                        "enum": ["pitched_hall", "hollow_box", "bridge_span", "arch_wall", "gable_roof", "cylinder", "rotate_bounds"],
                        "description": "Rotated geometry kind or 'rotate_bounds' to rotate existing voxels"
                    },
                    "cx": { "type": "number", "description": "Pivot center X" },
                    "y": { "description": "Base Y integer or `@part.anchor`" },
                    "cz": { "type": "number", "description": "Pivot center Z" },
                    "yaw": { "type": "number", "default": 0, "description": "Horizontal yaw angle in degrees (e.g. 15..45)" },
                    "pitch": { "type": "number", "default": 0, "description": "Pitch tilt angle in degrees" },
                    "roll": { "type": "number", "default": 0, "description": "Roll bank angle in degrees" },
                    "w": { "type": "number", "description": "Width (blocks)" },
                    "h": { "type": "number", "description": "Height (blocks)" },
                    "d": { "type": "number", "description": "Depth (blocks)" },
                    "wall": { "type": "string", "description": "Wall block ID" },
                    "trim": { "type": "string", "description": "Trim block ID" },
                    "roof": { "type": "string", "description": "Roof block ID" },
                    "source_bounds": { "type": "array", "items": { "type": "integer" }, "description": "[x0,y0,z0,x1,y1,z1] region for kind='rotate_bounds'" },
                    "move_source": { "type": "boolean", "default": false, "description": "Clear original source region after rotating" },
                    "watertight": { "type": "boolean", "default": true, "description": "Close diagonal shell pinholes" }
                },
                "additionalProperties": true
            }
        },
        {
            "name": "ouranix_replace_blocks",
            "description": "Stage S4 WEATHERING, GRADIENT & CIELAB PALETTE SOLVER: Replace `from` with `to_palette` or CIELAB `gradient_stops` (`gradient_mode='baked_ao'|'macro_tripartite'|'vertical'|'directional_light'`), OR pass `solve_palette_only=true, anchor='<hex or block>', harmony='analogous'|'split_complementary'` to solve a cohesive architectural palette without mutating blocks.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "bounds": { "type": "array", "items": { "type": "integer" }, "description": "[x0,y0,z0,x1,y1,z1]" },
                    "from": {},
                    "to": { "type": "string" },
                    "to_palette": { "type": "array" },
                    "solve_palette_only": { "type": "boolean", "default": false },
                    "anchor": { "type": "string", "description": "Hex color (e.g. '#8C5A3C') or MC block ID for CIELAB palette harmony solver" },
                    "harmony": { "type": "string", "enum": ["analogous", "complementary", "split_complementary", "triadic", "monochromatic"], "default": "analogous" },
                    "gradient_stops": { "type": "array", "items": { "type": "string" } },
                    "gradient_steps": { "type": "integer", "default": 5 },
                    "gradient_mode": { "type": "string", "enum": ["baked_ao", "macro_tripartite", "vertical", "radial", "directional_light"] },
                    "noise_scale": { "type": "number", "default": 0.14 },
                    "only_exposed": { "type": "boolean", "default": true },
                    "exclude_gravity": { "type": "boolean", "default": true },
                    "mask": { "type": "object" }
                }
            }
        },
        {
            "name": "ouranix_fill_box",
            "description": "Fill or carve (`block='air'`) an axis-aligned box via integer corners x0,y0,z0,x1,y1,z1 + block. Use for slabs/carving ONLY — build exterior architecture via `ouranix_build_structure` to ensure real 3D relief.",
            "inputSchema": {
                "type": "object",
                "required": ["x0", "y0", "z0", "x1", "y1", "z1", "block"],
                "properties": {
                    "world_id": { "type": "string" },
                    "x0": { "type": "integer" }, "y0": { "type": "integer" }, "z0": { "type": "integer" },
                    "x1": { "type": "integer" }, "y1": { "type": "integer" }, "z1": { "type": "integer" },
                    "block": { "type": "string" },
                    "hollow": { "type": "boolean", "default": false }
                }
            }
        },
        {
            "name": "ouranix_set_blocks",
            "description": "Place exact detail blocks `[{x,y,z,block}]` or layered ASCII blueprints (`origin`, `legend`, `layers`, optional `subvoxel_scale=2`).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "blocks": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["x", "y", "z", "block"],
                            "properties": {
                                "x": { "type": "integer" }, "y": { "type": "integer" },
                                "z": { "type": "integer" }, "block": { "type": "string" }
                            }
                        }
                    },
                    "origin": { "type": "array", "items": { "type": "integer" } },
                    "legend": { "type": "object" },
                    "layers": { "type": "array" },
                    "subvoxel_scale": { "type": "integer", "enum": [1, 2, 4], "default": 1 }
                }
            }
        },
        {
            "name": "ouranix_template",
            "description": "Search & place multi-civilization micro-details (`search_details`, `place_detail`), study family invariants (`study_cluster`), or copy/paste sub-assemblies (`copy`, `paste`).",
            "inputSchema": {
                "type": "object",
                "required": ["action"],
                "properties": {
                    "world_id": { "type": "string" },
                    "action": { "type": "string", "enum": ["search_details", "place_detail", "study_cluster", "copy", "paste", "list"] },
                    "query": { "type": "string" },
                    "style": { "type": "string" },
                    "id": { "type": "string" },
                    "x": { "type": "integer" }, "y": { "type": "integer" }, "z": { "type": "integer" },
                    "rotate_y": { "type": "integer", "default": 0 },
                    "name": { "type": "string" },
                    "bounds": { "type": "array", "items": { "type": "integer" } }
                }
            }
        },
        {
            "name": "ouranix_resolve_world",
            "description": "Stage S6 AUTO-FIX: Auto-connect stairs/walls/fences/panes, persist leaves, and seal roof pinholes & wall-ceiling seams.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "bounds": { "type": "array", "items": { "type": "integer" } },
                    "auto_seal_roof": { "type": "boolean", "default": true },
                    "auto_seal_seams": { "type": "boolean", "default": true }
                }
            }
        },
        {
            "name": "ouranix_inspect_region",
            "description": "Stage S6 HEURISTIC CRAFT AUDITOR: Call `mode='audit_craft'` (default in Weak Mode) to check blocking structural defects (floating blocks, enclosure leaks, gravity, flat monotone shells) and non-blocking style advisories (lighting, foliage, silhouette). Also supports `audit_floating`, `audit_enclosure`, `audit_interior`, `palette_stats`, `text_audit`.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "mode": { "type": "string", "enum": ["audit_craft", "audit_floating", "audit_enclosure", "audit_interior", "palette_stats", "text_audit"], "default": "audit_craft" },
                    "bounds": { "type": "array", "items": { "type": "integer" } },
                    "auto_remove_max_size": { "type": "integer", "default": 0 }
                }
            }
        },
        {
            "name": "ouranix_capture_camera",
            "description": "Render visual inspection PNGs (auto-deduplicated when unchanged!). Presets: turnaround, auto, closeups, top. Quality: standard | vanilla | cinematic.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string", "description": "Target world ID" },
                    "preset": { "type": "string", "enum": ["turnaround", "auto", "closeups", "top", "front", "back", "left", "right"], "default": "turnaround", "description": "Camera framing preset" },
                    "quality": { "type": "string", "enum": ["standard", "vanilla", "cinematic"], "default": "standard", "description": "Shading mode" },
                    "time_of_day": { "type": "string", "enum": ["day", "sunset", "night", "noon", "sunrise"], "default": "day", "description": "Sun/sky lighting preset" },
                    "bounds": { "type": "array", "items": { "type": "integer" }, "description": "Optional [x0,y0,z0,x1,y1,z1] focus bounds" },
                    "clip_y": { "type": "integer", "description": "Optional horizontal Y cutaway plane height" },
                    "width": { "type": "integer", "default": 960 },
                    "height": { "type": "integer", "default": 540 },
                    "force_render": { "type": "boolean", "default": false }
                }
            }
        },
        {
            "name": "ouranix_export_world",
            "description": "Export finished build (`litematic` | `world` | `mca` | `schem` | `glb` | `html` | `blueprint_html`). In Weak Mode, gated until all 6 craft stages & `audit_craft` PASS.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "format": { "type": "string", "enum": ["litematic", "world", "mca", "schem", "glb", "html", "blueprint_html"], "default": "litematic" },
                    "name": { "type": "string" },
                    "mc_version": { "type": "string", "default": "1.21.11" }
                }
            }
        },
        {
            "name": "ouranix_undo",
            "description": "Undo the last build transaction cleanly.",
            "inputSchema": {
                "type": "object",
                "properties": { "world_id": { "type": "string" } }
            }
        }
    ]);
    if let Some(arr) = tools.as_array_mut() {
        for item in arr.iter_mut() {
            if let Some(obj) = item.as_object_mut()
                && let Some(name) = obj.get("name").and_then(|v| v.as_str()).map(str::to_string)
            {
                if let Some(meta) = crate::mcp::registry::lookup_tool_contract(&name) {
                    obj.insert("annotations".into(), meta.annotations.to_json());
                }
                if !crate::mcp::registry::lookup_tool_contract(&name)
                    .map(|m| m.returns_image_primary)
                    .unwrap_or(false)
                {
                    obj.insert(
                        "outputSchema".into(),
                        json!({ "type": "object", "additionalProperties": true }),
                    );
                }
            }
        }
    }
    tools
}

/// Apply strictly style-neutral geometric quality defaults ONLY in Weak Mode (`McpProfile::Weak`).
/// NEVER injects hardcoded styles, block names, or battlements — respects 100% of the model's creative choices!
pub fn augment_weak_args(tool: &str, args: &Value) -> Value {
    let mut out = args.clone();
    let Some(obj) = out.as_object_mut() else {
        return out;
    };
    match tool {
        "ouranix_build_structure" => {
            let kind = obj
                .get("kind")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            if matches!(
                kind.as_str(),
                "hall_box" | "cyl_tower" | "courtyard_wall" | "roof_spire"
            ) {
                obj.entry("detail_level").or_insert_with(|| json!("high"));
            }
            if kind == "interior_structure" {
                obj.entry("furnish").or_insert_with(|| json!(true));
            }
            if kind == "east_asian_roof" || kind == "cruciform_xieshan" {
                obj.entry("watertight").or_insert_with(|| json!(true));
            }
        }
        "ouranix_inspect_region" => {
            obj.entry("mode").or_insert_with(|| json!("audit_craft"));
        }
        "ouranix_resolve_world" => {
            obj.entry("auto_seal_roof").or_insert_with(|| json!(true));
            obj.entry("auto_seal_seams").or_insert_with(|| json!(true));
            obj.entry("persist_leaves").or_insert_with(|| json!(true));
        }
        _ => {}
    }
    out
}

mod audit;
mod heuristics;
mod ledger;
#[cfg(test)]
mod tests;

pub use audit::{run_craft_audit, run_craft_audit_for_bench, run_craft_audit_with_options};
pub use heuristics::benchmark_scoring_enabled;
pub use ledger::WeakLedger;
