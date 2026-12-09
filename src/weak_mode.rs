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

static DEFAULT_PROFILE: AtomicU8 = AtomicU8::new(2); // 0 = Full, 1 = Weak, 2 = Progressive (default)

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

#[inline]
fn is_terrain_base(bn: &str) -> bool {
    matches!(
        bn,
        "grass_block"
            | "dirt"
            | "coarse_dirt"
            | "podzol"
            | "sand"
            | "red_sand"
            | "gravel"
            | "bedrock"
            | "water"
            | "lava"
            | "short_grass"
            | "tall_grass"
            | "snow"
            | "clay"
            | "mud"
    )
}

/// Natural geological mountain/cliff strata generated by `sculpt_terrain` / default world terrain.
/// Excluded outside `arch_edit_bounds` (and when capped by natural soil/snow inside a sloped site)
/// so mountain worlds never get audited as "andesite architecture".
#[inline]
fn is_natural_rock_stratum(bn: &str) -> bool {
    matches!(
        bn,
        "stone"
            | "andesite"
            | "diorite"
            | "granite"
            | "deepslate"
            | "tuff"
            | "snow_block"
            | "packed_ice"
            | "ice"
    )
}

#[inline]
fn is_soil_or_snow_cap(bn: &str) -> bool {
    matches!(
        bn,
        "grass_block"
            | "dirt"
            | "coarse_dirt"
            | "podzol"
            | "snow"
            | "snow_block"
            | "sand"
            | "red_sand"
            | "gravel"
    )
}

/// Returns true if `(x, y, z)` is natural mountain/hillside rock buried directly under soil/snow
/// with no air gap above it (distinguishing hillside rock strata from intentional stone walls).
fn is_buried_hillside_rock(world: &World, x: i32, y: i32, z: i32, max_y: i32) -> bool {
    let top_scan = (y + 5).min(max_y);
    for yy in (y + 1)..=top_scan {
        let id = world.get_id(x, yy, z);
        if id == 0 {
            return false;
        }
        let bn = world.palette.vis(id).base_name.as_str();
        if is_soil_or_snow_cap(bn) {
            return true;
        }
        if !is_natural_rock_stratum(bn) {
            return false;
        }
    }
    false
}

#[inline]
fn in_bbox(x: i32, y: i32, z: i32, b: [i32; 6]) -> bool {
    x >= b[0] && x <= b[3] && y >= b[1] && y <= b[4] && z >= b[2] && z <= b[5]
}

#[inline]
fn is_foliage_or_nature(bn: &str) -> bool {
    bn.ends_with("_leaves")
        || matches!(
            bn,
            "moss_block"
                | "moss_carpet"
                | "vine"
                | "azalea"
                | "flowering_azalea"
                | "pink_petals"
                | "fern"
                | "large_fern"
                | "bamboo"
                | "lily_pad"
                | "sugar_cane"
                | "spore_blossom"
                | "hanging_roots"
                | "dandelion"
                | "poppy"
                | "cornflower"
                | "oxeye_daisy"
                | "rose_bush"
                | "peony"
                | "lilac"
                | "sweet_berry_bush"
        )
}

#[inline]
fn is_light_block(bn: &str) -> bool {
    bn.contains("lantern")
        || bn.contains("torch")
        || bn.contains("froglight")
        || bn.contains("campfire")
        || matches!(
            bn,
            "glowstone"
                | "shroomlight"
                | "end_rod"
                | "jack_o_lantern"
                | "beacon"
                | "redstone_lamp"
                | "copper_bulb"
                | "candle"
        )
        || bn.ends_with("_candle")
}

#[inline]
fn material_family_key(bn: &str) -> &str {
    let mut s = bn;
    for prefix in [
        "waxed_",
        "exposed_",
        "weathered_",
        "oxidized_",
        "cracked_",
        "mossy_",
        "chiseled_",
        "polished_",
        "smooth_",
        "cut_",
        "stripped_",
        "infested_",
    ] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest;
        }
    }
    for suffix in [
        "_fence_gate",
        "_pressure_plate",
        "_trapdoor",
        "_stairs",
        "_slab",
        "_wall",
        "_fence",
        "_door",
        "_button",
        "_planks",
        "_bricks",
        "_brick",
        "_tiles",
        "_tile",
        "_log",
        "_wood",
        "_pillar",
        "_block",
    ] {
        if let Some(rest) = s.strip_suffix(suffix)
            && !rest.is_empty()
        {
            s = rest;
            break;
        }
    }
    s
}

/// Evaluate local high-frequency stair/slab fragment spam in 3x3x3 windows and primary/secondary
/// material adjacency continuity across exposed architectural voxels (`y > ground_y`).
/// Returns `(chaotic_subblock_pct, material_continuity_pct, liveliness_spam_penalty)`.
fn analyze_liveliness_coherence(
    world: &World,
    q: [i32; 6],
    ground_y: i32,
    stride: i32,
) -> (f64, f64, i64) {
    let [qx0, qy0, qz0, qx1, qy1, qz1] = q;
    let mut stair_slab_total = 0usize;
    let mut chaotic_subblocks = 0usize;
    let mut arch_checked = 0usize;
    let mut arch_continuous = 0usize;

    let mut z = qz0;
    while z <= qz1 {
        let mut x = qx0;
        while x <= qx1 {
            for y in (ground_y + 1).max(qy0)..=qy1 {
                let id = world.get_id(x, y, z);
                if id == 0 {
                    continue;
                }
                let vis = world.palette.vis(id);
                let bn = vis.base_name.as_str();
                if is_terrain_base(bn) || is_foliage_or_nature(bn) || is_light_block(bn) {
                    continue;
                }
                let exposed = world.get_id(x + 1, y, z) == 0
                    || world.get_id(x - 1, y, z) == 0
                    || world.get_id(x, y + 1, z) == 0
                    || world.get_id(x, y - 1, z) == 0
                    || world.get_id(x, y, z + 1) == 0
                    || world.get_id(x, y, z - 1) == 0;
                if !exposed {
                    continue;
                }

                // 1. Primary/secondary material adjacency continuity (6-connected architectural neighbors)
                let fam = material_family_key(bn);
                arch_checked += 1;
                let mut same_fam_nb = 0usize;
                for &(dx, dy, dz) in &[
                    (1, 0, 0),
                    (-1, 0, 0),
                    (0, 1, 0),
                    (0, -1, 0),
                    (0, 0, 1),
                    (0, 0, -1),
                ] {
                    let nid = world.get_id(x + dx, y + dy, z + dz);
                    if nid == 0 {
                        continue;
                    }
                    let nvis = world.palette.vis(nid);
                    let nbn = nvis.base_name.as_str();
                    if is_terrain_base(nbn) || is_foliage_or_nature(nbn) {
                        continue;
                    }
                    if nbn == bn || material_family_key(nbn) == fam {
                        same_fam_nb += 1;
                        break;
                    }
                }
                if same_fam_nb > 0 {
                    arch_continuous += 1;
                }

                // 2. 3x3 local window check for un-rhythmic isolated stair/slab fragment spam
                let is_stair_or_slab = matches!(
                    vis.shape,
                    BlockShape::Stair { .. } | BlockShape::SlabBottom | BlockShape::SlabTop
                );
                if is_stair_or_slab {
                    stair_slab_total += 1;
                    let mut rhythmic_partner = false;
                    let mut distinct_fams: HashSet<&str> = HashSet::new();
                    let mut distinct_sub_shapes: HashSet<u8> = HashSet::new();
                    distinct_fams.insert(fam);
                    for dy in -1..=1 {
                        for dz in -1..=1 {
                            for dx in -1..=1 {
                                if dx == 0 && dy == 0 && dz == 0 {
                                    continue;
                                }
                                let nid = world.get_id(x + dx, y + dy, z + dz);
                                if nid == 0 {
                                    continue;
                                }
                                let nvis = world.palette.vis(nid);
                                let nbn = nvis.base_name.as_str();
                                if is_terrain_base(nbn) || is_foliage_or_nature(nbn) {
                                    continue;
                                }
                                let nfam = material_family_key(nbn);
                                distinct_fams.insert(nfam);
                                let n_sub_kind: u8 = match nvis.shape {
                                    BlockShape::Stair { .. } => 1,
                                    BlockShape::SlabBottom => 2,
                                    BlockShape::SlabTop => 3,
                                    BlockShape::Trapdoor { .. } => 4,
                                    BlockShape::WallPost | BlockShape::FencePost => 5,
                                    _ => 0,
                                };
                                if n_sub_kind != 0 {
                                    distinct_sub_shapes.insert(n_sub_kind);
                                }
                                // Rhythmic partner: same material family AND coherent horizontal course / roof slope step
                                if nfam == fam
                                    && matches!(
                                        nvis.shape,
                                        BlockShape::Stair { .. }
                                            | BlockShape::SlabBottom
                                            | BlockShape::SlabTop
                                    )
                                    && ((dy == 0 && (dx.abs() + dz.abs() == 1))
                                        || (dy.abs() == 1 && (dx.abs() + dz.abs() == 1))
                                        || (dy == 0
                                            && dx.abs() == 1
                                            && dz.abs() == 1
                                            && nvis.shape == vis.shape))
                                {
                                    rhythmic_partner = true;
                                }
                            }
                        }
                    }
                    let hyper_chaotic_window =
                        distinct_fams.len() >= 4 && distinct_sub_shapes.len() >= 3;
                    if !rhythmic_partner || hyper_chaotic_window {
                        chaotic_subblocks += 1;
                    }
                }
            }
            x += stride;
        }
        z += stride;
    }

    let chaotic_subblock_pct = if stair_slab_total >= 8 {
        (chaotic_subblocks as f64 / stair_slab_total as f64) * 100.0
    } else {
        0.0
    };
    let material_continuity_pct = if arch_checked >= 24 {
        (arch_continuous as f64 / arch_checked as f64) * 100.0
    } else {
        100.0
    };

    let mut penalty = 0.0f64;
    if stair_slab_total >= 12 && chaotic_subblock_pct > 38.0 {
        penalty += ((chaotic_subblock_pct - 38.0) / 34.0 * 32.0).min(36.0);
    }
    if arch_checked >= 48 && material_continuity_pct < 55.0 {
        penalty += ((55.0 - material_continuity_pct) / 35.0 * 28.0).min(30.0);
    }
    (
        (chaotic_subblock_pct * 10.0).round() / 10.0,
        (material_continuity_pct * 10.0).round() / 10.0,
        penalty.round().clamp(0.0, 60.0) as i64,
    )
}

/// Estimate the true surface ground elevation `ground_y` cleanly (immune to chunk-aligned min_y & terrain skirts).
fn estimate_ground_y(world: &World, q: [i32; 6]) -> i32 {
    let [qx0, qy0, qz0, qx1, qy1, qz1] = q;
    let sx = ((qx1 - qx0).max(1) / 16).max(1);
    let sz = ((qz1 - qz0).max(1) / 16).max(1);
    let mut terrain_ys: Vec<i32> = Vec::new();
    let mut all_top_ys: Vec<i32> = Vec::new();
    let mut z = qz0;
    while z <= qz1 {
        let mut x = qx0;
        while x <= qx1 {
            for y in (qy0..=qy1).rev() {
                let id = world.get_id(x, y, z);
                if id != 0 {
                    let bn = world.palette.vis(id).base_name.as_str();
                    if is_foliage_or_nature(bn) {
                        continue;
                    }
                    all_top_ys.push(y);
                    if is_terrain_base(bn) || bn == "snow_block" {
                        terrain_ys.push(y);
                    }
                    break;
                }
            }
            x += sx;
        }
        z += sz;
    }
    if terrain_ys.len() >= 8 {
        terrain_ys.sort_unstable();
        return terrain_ys[(terrain_ys.len() * 60) / 100];
    }
    if all_top_ys.len() >= 16 {
        let min_top = *all_top_ys.iter().min().unwrap_or(&qy0);
        let max_top = *all_top_ys.iter().max().unwrap_or(&qy0);
        let mut freq: HashMap<i32, usize> = HashMap::new();
        for &y in &all_top_ys {
            *freq.entry(y).or_insert(0) += 1;
        }
        if let Some((&mode_y, &cnt)) = freq.iter().max_by_key(|(_, c)| *c)
            && cnt * 100 >= all_top_ys.len() * 35
            && mode_y <= min_top + 3
            && mode_y + 2 < max_top
        {
            return mode_y;
        }
    }
    qy0 - 1
}

/// Estimate local ground elevation around the audited architecture:
/// samples the natural terrain collar immediately outside `focus_bounds` first so mountain/plateau
/// builds (and tight explicit `bounds` around a single building) get their true local plateau `ground_y`
/// instead of global mountain percentiles or `qy0 - 1`.
fn estimate_local_ground_y(world: &World, q: [i32; 6], arch_scope: Option<[i32; 6]>) -> i32 {
    let focus = arch_scope.unwrap_or(q);
    let [fx0, fy0, fz0, fx1, fy1, fz1] = focus;
    let world_bounds = world.occupied_bounds();
    let y_scan_lo = world_bounds
        .map(|b| b[1])
        .unwrap_or(fy0 - 24)
        .min(fy0 - 4)
        .max(world.min_y_limit);
    let y_scan_hi = world_bounds
        .map(|b| b[4])
        .unwrap_or(fy1 + 12)
        .max(fy1 + 4)
        .min(world.max_y_limit);

    // 1. Sample a 2..=6 block terrain collar directly around the building footprint
    let mut collar_ys: Vec<i32> = Vec::new();
    let cx0 = fx0 - 6;
    let cx1 = fx1 + 6;
    let cz0 = fz0 - 6;
    let cz1 = fz1 + 6;
    let step = (((cx1 - cx0).max(cz1 - cz0)) / 24).max(1);
    let mut z = cz0;
    while z <= cz1 {
        let mut x = cx0;
        while x <= cx1 {
            let inside_inner = x >= fx0 - 1 && x <= fx1 + 1 && z >= fz0 - 1 && z <= fz1 + 1;
            if !inside_inner {
                for y in (y_scan_lo..=y_scan_hi).rev() {
                    let id = world.get_id(x, y, z);
                    if id == 0 {
                        continue;
                    }
                    let bn = world.palette.vis(id).base_name.as_str();
                    if is_foliage_or_nature(bn) {
                        continue;
                    }
                    if is_terrain_base(bn) || is_natural_rock_stratum(bn) {
                        collar_ys.push(y);
                    }
                    break;
                }
            }
            x += step;
        }
        z += step;
    }

    if collar_ys.len() >= 8 {
        collar_ys.sort_unstable();
        let med = collar_ys[collar_ys.len() / 2];
        // Only accept collar median when it plausibly touches the building's lower zone (not a cliff far above roof)
        if med <= fy1 - 2 && med >= fy0 - 6 {
            return med;
        }
    }

    // 2. Fallback to interior terrain sampling inside `q`
    let base_est = estimate_ground_y(world, q);
    if base_est >= fy0 - 2 && base_est <= fy1 - 2 {
        return base_est;
    }
    if arch_scope.is_some() {
        return (fy0 - 1).max(world.min_y_limit);
    }
    base_est
}

/// Returns `true` ONLY when offline benchmark regression scoring is explicitly enabled via
/// `OURANIX_BENCHMARK_SCORING=1|true` (never exposed as an MCP tool argument!).
pub fn benchmark_scoring_enabled() -> bool {
    std::env::var("OURANIX_BENCHMARK_SCORING")
        .map(|v| {
            matches!(
                v.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
        .unwrap_or(false)
}

fn format_defect_budget_item(d: &Value) -> Value {
    let code = d.get("code").and_then(|v| v.as_str()).unwrap_or("DEFECT");
    let blocking = d.get("blocking").and_then(|v| v.as_bool()).unwrap_or(true);
    let (label, label_ascii) = match code {
        "LOCAL_MATERIAL_NOISE" => {
            let max_m = d
                .get("max_16x16_materials")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            if max_m > 0 {
                (
                    format!("16×16 材质混杂 {} 种（建议 ≤ 18）", max_m),
                    format!("16x16 MAT MIX {} (LIMIT 18)", max_m),
                )
            } else {
                (
                    "局部 16×16 材质混杂偏高".to_string(),
                    "16x16 MATERIAL MIX HIGH".to_string(),
                )
            }
        }
        "ENCLOSURE_LEAKS" | "ROOF_OPEN_HOLES" => {
            let open_h = d
                .get("roof_open_holes")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            let pin_h = d.get("roof_pinholes").and_then(|v| v.as_u64()).unwrap_or(0);
            let seams = d
                .get("wall_ceiling_seams")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            if open_h > 0 {
                (
                    format!("屋顶局部开口 {} 处", open_h),
                    format!("ROOF OPEN HOLES {}", open_h),
                )
            } else if pin_h > 0 || seams > 0 {
                (
                    format!("屋顶针孔 {} / 墙顶接缝 {} 处", pin_h, seams),
                    format!("ROOF PINHOLES {} SEAMS {}", pin_h, seams),
                )
            } else {
                (
                    "围护结构存在漏风开口".to_string(),
                    "ENCLOSURE LEAKS".to_string(),
                )
            }
        }
        "FLOATING_BLOCKS" => {
            let cl = d
                .get("floating_clusters")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            let vx = d
                .get("floating_voxels")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            if cl > 0 {
                (
                    format!("浮空碎块 {} 簇（{} 格）", cl, vx),
                    format!("FLOATING {} CLUSTERS ({} BLK)", cl, vx),
                )
            } else {
                ("存在浮空碎块".to_string(), "FLOATING BLOCKS".to_string())
            }
        }
        "GRAVITY_VIOLATION" => {
            let cnt = d.get("count").and_then(|v| v.as_u64()).unwrap_or(0);
            (
                format!("悬空重力方块 {} 处", cnt.max(1)),
                format!("GRAVITY VIOLATIONS {}", cnt.max(1)),
            )
        }
        "ATTACHMENT_VIOLATION" => {
            let cnt = d.get("count").and_then(|v| v.as_u64()).unwrap_or(0);
            (
                format!("方块附着违规 {} 处", cnt.max(1)),
                format!("ATTACHMENT VIOLATIONS {}", cnt.max(1)),
            )
        }
        "FLAT_BLANK_WALL_PANEL" => {
            let cnt = d.get("panel_count").and_then(|v| v.as_u64()).unwrap_or(1);
            (
                format!("空白平墙面 {} 处", cnt),
                format!("FLAT BLANK WALLS {}", cnt),
            )
        }
        "ANOMALOUS_STRUCTURAL_BLOCK" => {
            let sample = d
                .get("blocks")
                .and_then(|v| v.as_array())
                .and_then(|a| a.first())
                .and_then(|b| b.get("block"))
                .and_then(|v| v.as_str())
                .unwrap_or("non-arch");
            (
                format!("非建筑/矿石方块（{}）", sample),
                format!("ANOMALOUS BLOCK ({})", sample.to_ascii_uppercase()),
            )
        }
        "SOLID_HOLLOWLESS_SHELL" => (
            "实心无可行走内腔".to_string(),
            "SOLID HOLLOWLESS SHELL".to_string(),
        ),
        "UNREACHABLE_SEALED_INTERIOR" => (
            "室内空间封闭不可达".to_string(),
            "SEALED UNREACHABLE INTERIOR".to_string(),
        ),
        "NO_NAMED_PARTS" => (
            "建筑写入未声明命名部件 part_id".to_string(),
            "NO NAMED PARTS".to_string(),
        ),
        "REFSPEC_INCOMPLETE" => (
            "参考图规格缺少 bays/datum/pitch".to_string(),
            "REFSPEC INCOMPLETE".to_string(),
        ),
        "REFSPEC_BAYS_MISMATCH" => (
            "主立面开间数与参考图规格不符".to_string(),
            "REFSPEC BAYS MISMATCH".to_string(),
        ),
        "REFSPEC_DATUM_MISMATCH" => (
            "建筑标高比例与参考图规格不符".to_string(),
            "REFSPEC DATUM MISMATCH".to_string(),
        ),
        "REFSPEC_PITCH_MISMATCH" => (
            "屋面坡度与参考图规格不符".to_string(),
            "REFSPEC PITCH MISMATCH".to_string(),
        ),
        "REFSPEC_DIFF_SKIPPED" => (
            "尚未运行参考图视觉 Diff 校验".to_string(),
            "REFSPEC DIFF SKIPPED".to_string(),
        ),
        "COMPRESSED_VALUE_RANGE" => (
            "材质明度对比区间偏窄".to_string(),
            "NARROW VALUE CONTRAST".to_string(),
        ),
        "ACCENT_AREA_OVER_BUDGET" => (
            "高亮强调色面积占比偏高".to_string(),
            "ACCENT AREA OVER BUDGET".to_string(),
        ),
        "SINGLE_OUTLIER_CHROMA_CLASH" | "MATERIAL_REGISTER_INTRUSION" => (
            "存在高饱和跳色/材质体系冲突".to_string(),
            "CHROMA / REGISTER CLASH".to_string(),
        ),
        "STIFF_FULLCUBE_GEOMETRY" => (
            "立面/屋顶缺乏台阶半砖细节".to_string(),
            "LOW SUBBLOCK DETAIL".to_string(),
        ),
        other => (
            d.get("message")
                .and_then(|v| v.as_str())
                .map(|m| m.chars().take(48).collect::<String>())
                .unwrap_or_else(|| other.to_string()),
            other.replace('_', " "),
        ),
    };
    json!({
        "code": code,
        "blocking": blocking,
        "label": label,
        "label_ascii": label_ascii,
    })
}

fn build_defect_budget(blocking_defects: &[Value], advisories: &[Value]) -> Value {
    let mut items: Vec<Value> = Vec::with_capacity(blocking_defects.len() + advisories.len());
    for d in blocking_defects.iter().chain(advisories.iter()) {
        items.push(format_defect_budget_item(d));
    }
    let blk = blocking_defects.len();
    let adv = advisories.len();
    json!({
        "blocking_count": blk,
        "advisory_count": adv,
        "summary": format!("结构：{} 项阻断 / {} 项建议", blk, adv),
        "summary_ascii": format!("STRUCT: {} BLOCK / {} ADV", blk, adv),
        "items": items,
    })
}

/// Structural Integrity Linter & Contract Gate (`ouranix_inspect_region(mode="audit_craft")`).
/// Returns objective `PASS | FIXABLE | FAIL`, defect budget, and repairable defect codes by default
/// (heuristic benchmark `structural_score` is omitted unless `OURANIX_BENCHMARK_SCORING=1`).
pub fn run_craft_audit(world: &World, args: &Value) -> Result<Value, String> {
    run_craft_audit_with_options(world, args, benchmark_scoring_enabled())
}

/// Offline benchmark / regression harness entry point that explicitly includes `structural_score`.
/// Never exposed as an MCP tool parameter.
pub fn run_craft_audit_for_bench(world: &World, args: &Value) -> Result<Value, String> {
    run_craft_audit_with_options(world, args, true)
}

pub fn run_craft_audit_with_options(
    world: &World,
    args: &Value,
    include_benchmark_score: bool,
) -> Result<Value, String> {
    let explicit_bounds: Option<[i32; 6]> =
        args.get("bounds").and_then(|v| v.as_array()).and_then(|a| {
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

    // When `bounds` is omitted AND architectural transactions were recorded (`world.arch_edit_bounds`),
    // auto-scope the audit to the built architecture (+10 XZ site collar for nearby trees/paths/lights)
    // so surrounding 2M+ mountain/wilderness terrain is NEVER misclassified as a giant building!
    let arch_scope = world.arch_edit_bounds;
    let q = if let Some(b) = explicit_bounds {
        [
            b[0].min(b[3]),
            b[1].min(b[4]),
            b[2].min(b[5]),
            b[0].max(b[3]),
            b[1].max(b[4]),
            b[2].max(b[5]),
        ]
    } else if let Some(ab) = arch_scope {
        let occ = world.occupied_bounds().unwrap_or(ab);
        [
            (ab[0] - 10).max(occ[0]),
            (ab[1] - 4).max(occ[1]),
            (ab[2] - 10).max(occ[2]),
            (ab[3] + 10).min(occ[3]),
            (ab[4] + 6).min(occ[4]),
            (ab[5] + 10).min(occ[5]),
        ]
    } else {
        crate::text_vision::resolve_query_bounds(world, args)?
    };
    let [qx0, qy0, qz0, qx1, qy1, qz1] = q;

    let info = world.info();
    if info.non_air_blocks == 0 {
        let empty_def = json!({
            "code": "EMPTY_WORLD",
            "severity": "fail",
            "blocking": true,
            "message": "World is empty (0 non-air blocks). Start by sculpting terrain or grounding a site, then build your planned architecture."
        });
        let blocking = vec![empty_def.clone()];
        let mut out = json!({
            "mode": "audit_craft",
            "scoring_model": if include_benchmark_score { "structural_gate_plus_bench_regression" } else { "structural_gate_only" },
            "verdict": "FAIL",
            "export_allowed": false,
            "defect_budget": build_defect_budget(&blocking, &[]),
            "blocking_defects": blocking,
            "advisories": [],
            "defects": [empty_def],
        });
        if include_benchmark_score {
            out["structural_score"] = json!(0.0);
        }
        return Ok(out);
    }

    let span_x = (qx1 - qx0 + 1).max(1);
    let span_z = (qz1 - qz0 + 1).max(1);
    let stride = if span_x.max(span_z) > 160 { 2 } else { 1 };

    let mut arch_counts: HashMap<String, usize> = HashMap::new();
    let mut ground_counts: HashMap<String, usize> = HashMap::new();
    let mut arch_total = 0usize;
    let mut arch_subblock_total = 0usize;
    let mut ground_total = 0usize;
    let mut light_sources = 0usize;
    let mut foliage_blocks = 0usize;
    let mut arch_min = [i32::MAX; 3];
    let mut arch_max = [i32::MIN; 3];
    let mut facade_cells = 0usize;
    let mut sculpted_facade_cells = 0usize;
    let mut arch_col_tops: Vec<(i32, i32, i32)> = Vec::new();
    let mut overhang_cols = 0usize;
    let mut terrain_col_tops: Vec<i32> = Vec::new();

    let ground_y = estimate_local_ground_y(world, q, arch_scope);

    // Precompute per-column highest non-foliage block Y inside `[qx0..=qx1, qy0..=qy1, qz0..=qz1]`
    // via chunk/section iteration so `is_exterior_air` runs in O(1) instead of scanning up to `qy1`
    // for every exposed voxel x 4 directions x 3 steps!
    let mut top_non_foliage: HashMap<(i32, i32), i32> = HashMap::new();
    {
        let min_cx = qx0.div_euclid(16);
        let max_cx = qx1.div_euclid(16);
        let min_cz = qz0.div_euclid(16);
        let max_cz = qz1.div_euclid(16);
        let min_sy = qy0.div_euclid(16);
        let max_sy = qy1.div_euclid(16);
        for (&(cx, cz), col) in &world.chunks {
            if cx < min_cx || cx > max_cx || cz < min_cz || cz > max_cz || col.non_air == 0 {
                continue;
            }
            let bx = cx * 16;
            let bz = cz * 16;
            let lx0 = (qx0 - bx).clamp(0, 15) as usize;
            let lx1 = (qx1 - bx).clamp(0, 15) as usize;
            let lz0 = (qz0 - bz).clamp(0, 15) as usize;
            let lz1 = (qz1 - bz).clamp(0, 15) as usize;
            for (&sy, sec) in col.sections.range(min_sy..=max_sy) {
                if sec.non_air == 0 {
                    continue;
                }
                let by = sy * 16;
                let ly0 = (qy0 - by).clamp(0, 15) as usize;
                let ly1 = (qy1 - by).clamp(0, 15) as usize;
                for ly in ly0..=ly1 {
                    let y = by + ly as i32;
                    for lz in lz0..=lz1 {
                        let wz = bz + lz as i32;
                        for lx in lx0..=lx1 {
                            let bid = sec.get(lx, ly, lz);
                            if bid == 0
                                || is_foliage_or_nature(world.palette.vis(bid).base_name.as_str())
                            {
                                continue;
                            }
                            let wx = bx + lx as i32;
                            let e = top_non_foliage.entry((wx, wz)).or_insert(i32::MIN);
                            if y > *e {
                                *e = y;
                            }
                        }
                    }
                }
            }
        }
    }

    let is_exterior_air = |ax: i32, ay: i32, az: i32, dx: i32, dz: i32| -> bool {
        for step in 0..=2 {
            let sx = ax + dx * step;
            let sz = az + dz * step;
            if sx < qx0 || sx > qx1 || sz < qz0 || sz > qz1 {
                return true;
            }
            if step > 0 && world.get_id(sx, ay, sz) != 0 {
                break;
            }
            let blocked_above = top_non_foliage
                .get(&(sx, sz))
                .copied()
                .is_some_and(|ty| ty > ay);
            if !blocked_above {
                return true;
            }
        }
        false
    };

    let mut z = qz0;
    while z <= qz1 {
        let mut x = qx0;
        while x <= qx1 {
            let mut top_y = i32::MIN;
            let mut top_id = 0u16;
            let mut col_arch_top = i32::MIN;
            let mut col_has_overhang = false;
            for y in qy0..=qy1 {
                let id = world.get_id(x, y, z);
                if id == 0 {
                    continue;
                }
                top_y = y;
                top_id = id;
                if y <= ground_y {
                    continue;
                }
                let vis = world.palette.vis(id);
                let bn = vis.base_name.as_str();
                if is_light_block(bn) {
                    light_sources += 1;
                }
                // `bedrock` at/below `ground_y` is natural world floor, but `bedrock` placed on
                // elevated architecture (`y > ground_y`) must NOT be silently skipped as terrain.
                // Check terrain base BEFORE `is_botanical_tree_voxel` so hillside grass/dirt above `ground_y`
                // is never miscounted as planted foliage!
                if is_terrain_base(bn) && bn != "bedrock" {
                    continue;
                }
                if is_foliage_or_nature(bn)
                    || crate::craft_eval::is_botanical_tree_voxel(world, x, y, z, ground_y)
                {
                    foliage_blocks += 1;
                    continue;
                }
                // Never misclassify surrounding mountain rock strata (`stone`/`andesite`/`snow_block`/etc.)
                // outside `arch_edit_bounds`, OR buried soil/snow-capped hillside rock inside a sloped site, as architecture!
                if is_natural_rock_stratum(bn) {
                    let outside_arch = arch_scope.is_some_and(|ab| !in_bbox(x, y, z, ab));
                    if outside_arch || is_buried_hillside_rock(world, x, y, z, qy1) {
                        continue;
                    }
                }
                if y > col_arch_top {
                    col_arch_top = y;
                }
                if !col_has_overhang && y >= ground_y + 3 && world.get_id(x, y - 1, z) == 0 {
                    for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        if world.get_id(x + dx, y - 1, z + dz) == 0
                            && is_exterior_air(x + dx, y - 1, z + dz, dx, dz)
                        {
                            col_has_overhang = true;
                            break;
                        }
                    }
                }
                let exposed = world.get_id(x + 1, y, z) == 0
                    || world.get_id(x - 1, y, z) == 0
                    || world.get_id(x, y + 1, z) == 0
                    || world.get_id(x, y - 1, z) == 0
                    || world.get_id(x, y, z + 1) == 0
                    || world.get_id(x, y, z - 1) == 0;
                if !exposed {
                    continue;
                }
                arch_total += 1;
                if vis.shape != BlockShape::FullCube {
                    arch_subblock_total += 1;
                }
                *arch_counts.entry(bn.to_string()).or_insert(0) += 1;
                arch_min[0] = arch_min[0].min(x);
                arch_min[1] = arch_min[1].min(y);
                arch_min[2] = arch_min[2].min(z);
                arch_max[0] = arch_max[0].max(x);
                arch_max[1] = arch_max[1].max(y);
                arch_max[2] = arch_max[2].max(z);

                if y >= ground_y + 2 {
                    let mut ext_face = false;
                    let mut depth_variation = vis.shape != BlockShape::FullCube || vis.transparent;
                    for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        if world.get_id(x + dx, y, z + dz) == 0
                            && is_exterior_air(x + dx, y, z + dz, dx, dz)
                        {
                            ext_face = true;
                            let (tx, tz) = (-dz, dx);
                            let out_pos = world.get_id(x + dx + tx, y, z + dz + tz);
                            let out_neg = world.get_id(x + dx - tx, y, z + dz - tz);
                            let out_up = world.get_id(x + dx, y + 1, z + dz);
                            let out_dn = if y - 1 > ground_y + 1 {
                                world.get_id(x + dx, y - 1, z + dz)
                            } else {
                                0
                            };
                            let flush_pos = world.get_id(x + tx, y, z + tz);
                            let flush_neg = world.get_id(x - tx, y, z - tz);
                            if out_pos != 0
                                || out_neg != 0
                                || out_up != 0
                                || out_dn != 0
                                || (flush_pos == 0 && flush_neg == 0)
                            {
                                depth_variation = true;
                            }
                            if flush_pos != 0
                                && flush_pos != id
                                && world.palette.vis(flush_pos).shape != BlockShape::FullCube
                            {
                                depth_variation = true;
                            }
                            if flush_neg != 0
                                && flush_neg != id
                                && world.palette.vis(flush_neg).shape != BlockShape::FullCube
                            {
                                depth_variation = true;
                            }
                        }
                    }
                    if ext_face {
                        facade_cells += 1;
                        if depth_variation {
                            sculpted_facade_cells += 1;
                        }
                    }
                }
            }
            if col_arch_top > i32::MIN {
                arch_col_tops.push((x, z, col_arch_top));
                if col_has_overhang {
                    overhang_cols += 1;
                }
            } else if top_id != 0 {
                let tbn = world.palette.vis(top_id).base_name.as_str();
                if is_terrain_base(tbn) || is_natural_rock_stratum(tbn) {
                    terrain_col_tops.push(top_y);
                }
            }
            if top_id != 0 && top_y >= ground_y - 1 && top_y <= ground_y + 1 {
                let gbn = world.palette.vis(top_id).base_name.as_str();
                ground_total += 1;
                *ground_counts.entry(gbn.to_string()).or_insert(0) += 1;
            }
            x += stride;
        }
        z += stride;
    }

    let eff_bounds = if arch_min[0] <= arch_max[0] {
        [
            arch_min[0],
            arch_min[1],
            arch_min[2],
            arch_max[0],
            arch_max[1],
            arch_max[2],
        ]
    } else {
        q
    };

    // 1. Floating audit
    let mut snap_fl = world.clone_for_studio(false);
    let fl = op_inspect_region(
        &mut snap_fl,
        &json!({ "mode": "audit_floating", "bounds": q, "auto_remove_max_size": 0 }),
    )
    .map(|(v, _)| v)
    .unwrap_or_else(|_| json!({}));
    let floating_clusters = fl
        .get("floating_clusters")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let floating_voxels = fl
        .get("floating_voxels")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let attachment_violation_count = fl
        .get("attachment_violation_count")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let gravity_violations = fl
        .get("gravity_violations")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let max_floating_cluster = fl
        .get("clusters")
        .and_then(|v| v.as_array())
        .and_then(|arr| {
            arr.iter()
                .filter_map(|c| c.get("size").and_then(|s| s.as_u64()))
                .max()
        })
        .unwrap_or(0);
    let sample_float_pos = fl
        .get("clusters")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .and_then(|c| c.get("bbox"))
        .cloned();

    // 2. Enclosure leak audit (botanical-tree safe, zero silent-pass loopholes!)
    let enc_bounds = [
        eff_bounds[0],
        ground_y.max(eff_bounds[1] - 1),
        eff_bounds[2],
        eff_bounds[3],
        eff_bounds[4],
        eff_bounds[5],
    ];
    let enc_res = run_enclosure_audit(world, &json!({ "bounds": enc_bounds }));
    let enc = enc_res.as_ref().ok().cloned().unwrap_or_else(|| json!({}));
    let roof_open_holes = enc
        .get("roof_open_holes")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let roof_pinholes = enc
        .get("roof_pinhole_leaks")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let eave_gaps = enc
        .get("eave_overhang_gaps")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let wall_seams = enc
        .get("wall_ceiling_seams")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let enclosure_score = enc
        .get("enclosure_score")
        .and_then(|v| v.as_i64())
        .unwrap_or(100);
    let total_critical_leaks = roof_open_holes + roof_pinholes + eave_gaps + wall_seams;

    // 2b. Coplanar Flat-Wall Panel Scan & Multi-Building Cluster Regularity / Entropy Audit
    let flat_wall_panels = crate::macro_arch::detect_flat_blank_wall_panels(world, enc_bounds);
    let flat_panel_cnt = flat_wall_panels["panel_count"].as_u64().unwrap_or(0);
    let allow_orthogonal = args
        .get("allow_orthogonal_grid")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let cluster_regularity =
        crate::macro_arch::analyze_cluster_regularity(world, enc_bounds, allow_orthogonal);

    // 3. Relief & Material Diversity
    let relief_ratio = if facade_cells > 0 {
        sculpted_facade_cells as f64 / facade_cells as f64
    } else {
        0.0
    };
    let facade_relief_score = (relief_ratio * 100.0).round().clamp(0.0, 100.0) as i64;

    let (dom_arch_block, dom_arch_count) = arch_counts
        .iter()
        .max_by_key(|(_, c)| *c)
        .map(|(k, c)| (k.clone(), *c))
        .unwrap_or_else(|| ("none".to_string(), 0));
    let dominant_arch_ratio = if arch_total > 0 {
        dom_arch_count as f64 / arch_total as f64
    } else {
        1.0
    };
    let unique_arch_blocks = arch_counts.len();

    let (dom_ground_block, dom_ground_count) = ground_counts
        .iter()
        .max_by_key(|(_, c)| *c)
        .map(|(k, c)| (k.clone(), *c))
        .unwrap_or_else(|| ("none".to_string(), 0));
    let dominant_ground_ratio = if ground_total > 0 {
        dom_ground_count as f64 / ground_total as f64
    } else {
        0.0
    };
    let ground_is_monotone_stone = ground_total >= 120
        && dominant_ground_ratio > 0.78
        && matches!(
            dom_ground_block.as_str(),
            "cobblestone" | "stone" | "stone_bricks" | "gravel" | "andesite"
        );

    let surface_diversity_score = ((1.0 - dominant_arch_ratio).clamp(0.0, 0.75) / 0.55 * 70.0
        + (unique_arch_blocks.min(12) as f64 / 12.0) * 30.0)
        .round()
        .clamp(0.0, 100.0) as i64;

    // 3b. Liveliness / Silhouette Expressiveness & CIELAB Palette Harmony (ZERO hardcoded styles!)
    let arch_span_x = if arch_max[0] >= arch_min[0] {
        (arch_max[0] - arch_min[0] + 1).max(1)
    } else {
        1
    };
    let arch_span_y = if arch_max[1] >= arch_min[1] {
        (arch_max[1] - arch_min[1] + 1).max(1)
    } else {
        1
    };
    let arch_span_z = if arch_max[2] >= arch_min[2] {
        (arch_max[2] - arch_min[2] + 1).max(1)
    } else {
        1
    };
    let arch_span_xz = arch_span_x.max(arch_span_z);
    let arch_xz_cols = arch_col_tops.len();
    let footprint_boxiness = if arch_xz_cols > 0 {
        ((arch_xz_cols as f64 * (stride * stride) as f64)
            / (arch_span_x as f64 * arch_span_z as f64))
            .clamp(0.0, 1.0)
    } else {
        1.0
    };
    let overhang_and_void_pct = if arch_xz_cols > 0 {
        (overhang_cols as f64 / arch_xz_cols as f64) * 100.0
    } else {
        0.0
    };
    let subblock_sculpt_pct = if arch_total > 0 {
        (arch_subblock_total as f64 / arch_total as f64) * 100.0
    } else {
        0.0
    };

    // Cluster distinct roof/upper-mass skyline height tiers separated by >= 3 blocks
    let mut height_bins: HashMap<i32, usize> = HashMap::new();
    for &(_, _, ty) in &arch_col_tops {
        let rel = (ty - ground_y).max(0);
        *height_bins.entry(rel / 2).or_insert(0) += 1;
    }
    let min_bin_cols = (arch_xz_cols / 36).max(3);
    let mut sig_bins: Vec<i32> = height_bins
        .iter()
        .filter(|&(_, &cnt)| cnt >= min_bin_cols)
        .map(|(&b, _)| b * 2)
        .collect();
    sig_bins.sort_unstable();
    let mut tier_centers: Vec<i32> = Vec::new();
    for h_val in sig_bins {
        if tier_centers.last().is_none_or(|&prev| h_val - prev >= 3) {
            tier_centers.push(h_val);
        }
    }
    let silhouette_tiers = tier_centers.len().max(if arch_xz_cols > 0 { 1 } else { 0 });

    let palette_harmony =
        crate::color_gradient::audit_palette_harmony_lab(world, &arch_counts, arch_total);
    let harmony_clash = palette_harmony["harmony_clash"].as_bool().unwrap_or(false);

    // Detect if surrounding natural terrain surrounds and buries the build inside a pit/crater
    // (requires median + p75 elevation above the building base, so a scenic mountain on one side never false-fails!)
    terrain_col_tops.sort_unstable();
    let terrain_rim_p50 = if !terrain_col_tops.is_empty() {
        terrain_col_tops[terrain_col_tops.len() / 2]
    } else {
        ground_y
    };
    let terrain_rim_p75 = if !terrain_col_tops.is_empty() {
        terrain_col_tops[(terrain_col_tops.len() * 75 / 100).min(terrain_col_tops.len() - 1)]
    } else {
        ground_y
    };
    let terrain_rim_p90 = if !terrain_col_tops.is_empty() {
        terrain_col_tops[(terrain_col_tops.len() * 90 / 100).min(terrain_col_tops.len() - 1)]
    } else {
        ground_y
    };
    let terrain_occluding_build = terrain_col_tops.len() >= 40
        && arch_xz_cols >= 32
        && arch_min[1] < i32::MAX
        && terrain_rim_p50 > arch_min[1] + 6
        && terrain_rim_p75 > arch_min[1] + 8
        && terrain_rim_p90 > arch_min[1] + (arch_span_y * 40 / 100);

    // Compact 3-panel ASCII visual sight (Top-Down Footprint + Front X-Y Skyline + Side Z-Y Skyline)
    let silhouette_ascii = build_compact_silhouette_ascii(world, eff_bounds, ground_y);

    // Anti-gaming coherence analysis: penalize chaotic 3x3 isolated stair/slab spam & broken material continuity
    let (chaotic_subblock_pct, material_continuity_pct, liveliness_spam_penalty) =
        analyze_liveliness_coherence(world, eff_bounds, ground_y, stride);
    let subblock_coherence_factor =
        (1.0 - ((chaotic_subblock_pct - 25.0).max(0.0) / 60.0)).clamp(0.15, 1.0);

    let liveliness_score: i64 = (((silhouette_tiers.min(4) as f64 / 4.0) * 28.0)
        + (((1.0 - footprint_boxiness).clamp(0.0, 0.60) / 0.45).min(1.0) * 22.0)
        + ((overhang_and_void_pct / 16.0).min(1.0) * 22.0)
        + (((subblock_sculpt_pct / 24.0).min(1.0) * 18.0) * subblock_coherence_factor)
        + if harmony_clash { 0.0 } else { 10.0 }
        - (liveliness_spam_penalty as f64))
        .round()
        .clamp(0.0, 100.0) as i64;

    // 4. Deterministic Heuristic Defects: Blocking Structural Integrity Gates vs Non-Blocking Stylistic Advisories
    let mut score: i64 = 100;
    let mut defects: Vec<Value> = Vec::new();
    let mut action_hints: Vec<String> = Vec::new();
    let mut hard_fail = false;

    // 4a. Mandatory Named Parts Gate (prevents monolithic raw fill/set_blocks dumps that cannot be
    //     edited, isolated in `see(mode="parts_color")`, or locally repaired). External schematic/Anvil
    //     imports (`.litematic`/`.schem`/`.mca`) carry no Ouranix parts table and are exempted.
    let parts_count = world.parts.len();
    let arch_parts_count = world
        .parts
        .values()
        .filter(|p| {
            p.voxel_count > 0
                && !matches!(
                    p.op.as_str(),
                    "sculpt_terrain"
                        | "erode_terrain"
                        | "terrain_brush"
                        | "scatter_forest"
                        | "set_biome"
                )
        })
        .count();
    let require_named_parts = !world.imported_from_external_schematic
        && arch_total >= 160
        && arch_xz_cols >= 24
        && arch_parts_count == 0;
    if require_named_parts {
        score -= 25;
        hard_fail = true;
        defects.push(json!({
            "code": "NO_NAMED_PARTS",
            "severity": "fail",
            "blocking": true,
            "parts_count": parts_count,
            "arch_parts_count": arch_parts_count,
            "arch_blocks": arch_total,
            "message": format!(
                "Built {} exposed architectural blocks with 0 named architectural parts (`parts_count={}`). Monolithic unnamed builds cannot be locally repaired, isolated in Studio, or inspected via `see(mode='parts_color')`. Pass `part_id` (e.g. 'main_hall', 'north_roof', 'clock_tower') on every architectural write call.",
                arch_total, parts_count
            )
        }));
        action_hints.push(
            "Rebuild or replace architectural volumes with explicit `part_id` on `ouranix_build_structure`, `ouranix_fill_box`, `ouranix_set_blocks`, or `ouranix_eval_sculpt` so every major component is addressable and locally repairable.".to_string(),
        );
    }

    if terrain_occluding_build {
        score -= 30;
        hard_fail = true;
        defects.push(json!({
            "code": "TERRAIN_OCCLUDING_BUILD",
            "severity": "fail",
            "blocking": true,
            "terrain_rim_p90": terrain_rim_p90,
            "arch_base_y": arch_min[1],
            "arch_top_y": arch_max[1],
            "message": format!("Surrounding natural terrain rises to y={} on most sides — burying/occluding your architecture (base y={}, top y={}). Place your architecture on the hilltop plateau or lower surrounding terrain `peak_height` so the silhouette stands cleanly in the open.", terrain_rim_p90, arch_min[1], arch_max[1])
        }));
        action_hints.push("Rebuild terrain with a modest `peak_height` (e.g. `8`) so the plaza sits ON TOP of the hill rather than inside a crater, or elevate your architecture onto the hilltop.".to_string());
    }

    if floating_clusters > 0 {
        score -= (22 + (floating_clusters as i64) * 5).min(40);
        if max_floating_cluster > 16 {
            hard_fail = true;
        }
        let sample_bbox_str = sample_float_pos
            .as_ref()
            .and_then(|v| v.as_array())
            .map(|a| {
                let nums: Vec<String> = a
                    .iter()
                    .filter_map(|x| x.as_i64().map(|n| n.to_string()))
                    .collect();
                format!("[{}]", nums.join(", "))
            })
            .unwrap_or_else(|| "unknown".to_string());
        defects.push(json!({
            "code": "FLOATING_BLOCKS",
            "severity": if max_floating_cluster > 16 { "fail" } else { "fixable" },
            "blocking": true,
            "count": floating_clusters,
            "voxels": floating_voxels,
            "sample_bbox": sample_float_pos,
            "message": format!("Found {} detached floating cluster(s) ({} voxels) near {}. Support them structurally or remove stray debris.", floating_clusters, floating_voxels, sample_bbox_str)
        }));
        if max_floating_cluster <= 16 {
            action_hints.push(format!(
                "Clean small floating debris via `ouranix_inspect_region(mode='audit_floating', bounds={:?}, auto_remove_max_size=16)`.",
                q
            ));
        } else {
            action_hints.push(format!(
                "Connect or remove the detached {}-voxel floating mass at {}.",
                max_floating_cluster, sample_bbox_str
            ));
        }
    }

    if total_critical_leaks > 0 {
        score -= (14 + (total_critical_leaks as i64) / 8).min(28);
        defects.push(json!({
            "code": "ENCLOSURE_LEAKS",
            "severity": "fixable",
            "blocking": true,
            "roof_open_holes": roof_open_holes,
            "roof_pinholes": roof_pinholes,
            "eave_overhang_gaps": eave_gaps,
            "wall_ceiling_seams": wall_seams,
            "message": format!("Found {} roof open hole(s), {} roof/dome pinhole(s), {} eave overhang gap(s), and {} wall-ceiling seam(s).", roof_open_holes, roof_pinholes, eave_gaps, wall_seams)
        }));
        action_hints.push(format!(
            "Seal leaks via `ouranix_resolve_world(bounds={:?}, auto_seal_roof=true, auto_seal_seams=true)` and close any open roof/dome/gable holes.",
            eff_bounds
        ));
    }

    if flat_panel_cnt > 0 {
        let worst = &flat_wall_panels["panels"][0];
        let worst_w = worst["width"].as_i64().unwrap_or(0);
        let worst_h = worst["height"].as_i64().unwrap_or(0);
        let worst_area = worst_w * worst_h;
        let severe_blank_wall = flat_panel_cnt >= 2 || worst_area >= 64;
        if severe_blank_wall {
            score -= 16;
        }
        defects.push(json!({
            "code": "FLAT_BLANK_WALL_PANEL",
            "severity": if severe_blank_wall { "fixable" } else { "advisory" },
            "blocking": severe_blank_wall,
            "count": flat_panel_cnt,
            "worst_panel_area": worst_area,
            "worst_panel": worst,
            "message": format!(
                "Detected {} dead-flat unadorned exterior wall slab(s) (worst: {}x{} '{}' facing {} at {:?}) with zero 3D protrusion — add projecting pilasters, belt courses, recessed framed openings, or focal portals.",
                flat_panel_cnt,
                worst_w,
                worst_h,
                worst["dominant_block"].as_str().unwrap_or("wall"),
                worst["facing"].as_str().unwrap_or("unknown"),
                worst["center"]
            )
        }));
        action_hints.push(if severe_blank_wall {
            "Articulate blank flat wall slabs with protruding pilasters/buttresses, horizontal belt courses, recessed framed windows, or a projecting portal (`ouranix_build_structure` with `part_id` or `cga_facade`).".to_string()
        } else {
            "Consider breaking large blank flat wall panels with protruding pilasters, belt courses, recessed framed windows, or a projecting portal.".to_string()
        });
    }

    if cluster_regularity["rigid_cluster_grid"]
        .as_bool()
        .unwrap_or(false)
    {
        defects.push(json!({
            "code": "RIGID_CLUSTER_GRID",
            "severity": "advisory",
            "blocking": false,
            "building_count": cluster_regularity["building_count"],
            "orientation_entropy": cluster_regularity["orientation_entropy"],
            "oblique_edge_pct": cluster_regularity["oblique_edge_pct"],
            "message": format!(
                "Large building cluster ({} buildings) is aligned on a 0°/90° grid (orientation_entropy={:.2}, oblique_edges={:.1}%, rotated_buildings=0) — consider rotating accent buildings via `ouranix_build_rotated(kind='rotate_bounds'|'pitched_hall', yaw=22.5|30|-25)`.",
                cluster_regularity["building_count"].as_u64().unwrap_or(0),
                cluster_regularity["orientation_entropy"].as_f64().unwrap_or(0.0),
                cluster_regularity["oblique_edge_pct"].as_f64().unwrap_or(0.0)
            )
        }));
        action_hints.push("Consider rotating one or more secondary pavilions via `ouranix_build_rotated(kind='rotate_bounds'|'pitched_hall', yaw=22.5|30|-25)`.".to_string());
    }

    if facade_cells >= 40 && facade_relief_score < 26 {
        score -= 26;
        hard_fail = true;
        defects.push(json!({
            "code": "FLAT_MONOLITHIC_WALL",
            "severity": "fail",
            "blocking": true,
            "facade_relief_score": facade_relief_score,
            "message": format!("Exterior walls are too flat (3D relief = {}% < 26%). Add protruding pilasters/buttresses, horizontal belt courses, recessed framed windows/openings, or sculptural micro-details matching your chosen architectural style.", facade_relief_score)
        }));
        action_hints.push(format!(
            "Increase 3D exterior depth across bounds {:?} using `ouranix_build_structure` (`cga_facade` / `hall_box` with `detail_level='high'`), `ouranix_template(action='place_detail')`, or `ouranix_set_blocks`.",
            eff_bounds
        ));
    }

    if arch_total >= 80 && dominant_arch_ratio > 0.68 {
        score -= 18;
        defects.push(json!({
            "code": "MONOTONE_WALL_NO_WEATHERING",
            "severity": "fixable",
            "blocking": true,
            "dominant_block": dom_arch_block,
            "dominant_ratio_pct": (dominant_arch_ratio * 100.0).round(),
            "message": format!("Single block '{}' covers {:.0}% of exposed architecture (>68%). Compose 3-5 cohesive weathered/tonal blocks fitting your theme and paint natural variation.", dom_arch_block, dominant_arch_ratio * 100.0)
        }));
        action_hints.push(format!(
            "Call `ouranix_replace_blocks(bounds={:?}, from='{}', to_palette=[<choose 3-5 matching blocks>], gradient_mode='baked_ao'|'macro_tripartite', only_exposed=true, exclude_gravity=true)` (or use `gradient_stops` CIELAB solver).",
            eff_bounds, dom_arch_block
        ));
    }

    if ground_is_monotone_stone {
        defects.push(json!({
            "code": "MONOTONE_BARE_GROUND",
            "severity": "advisory",
            "blocking": false,
            "dominant_ground_block": dom_ground_block,
            "dominant_ground_pct": (dominant_ground_ratio * 100.0).round(),
            "message": format!("Ground plane is {:.0}% flat '{}'. Consider breaking up monotony with paths, material variation, elevation steps, or garden beds fitting your setting.", dominant_ground_ratio * 100.0, dom_ground_block)
        }));
        action_hints.push(format!(
            "Optional polish: break up ground monotony at y={} using `ouranix_replace_blocks` (`mask={{surface_filter:'top_only'}}`) and/or `ouranix_build_structure(kind='garden_path', ...)`.",
            ground_y
        ));
    }

    if light_sources < 4 {
        defects.push(json!({
            "code": "INSUFFICIENT_LIGHTING",
            "severity": "advisory",
            "blocking": false,
            "light_sources": light_sources,
            "message": format!("Only {} light source(s) found (<4). Consider adding atmospheric architectural lighting (lanterns, sconces, lamps, or warm interior glow) appropriate to your style.", light_sources)
        }));
        action_hints.push("Optional polish: place >=4 atmospheric light sources along entrances, paths, facades, or interiors via `ouranix_set_blocks`.".to_string());
    }

    let inline_intent: Option<crate::craft_eval::IntentLedger> = args
        .get("intent")
        .filter(|v| v.is_object())
        .and_then(|v| serde_json::from_value(v.clone()).ok());
    let active_intent = inline_intent.as_ref().or(world.intent_ledger.as_ref());

    let pre_dom_reg = if crate::craft_eval::is_thematic_nether_sculk_block(&dom_arch_block) {
        "thematic_nether_sculk"
    } else if crate::craft_eval::is_thematic_end_exotic_block(&dom_arch_block) {
        "thematic_end_exotic"
    } else {
        "natural_mineral"
    };
    let non_botanical_ctx =
        crate::craft_eval::is_non_botanical_context(active_intent, &dom_ground_block, pre_dom_reg);
    let flush_eave_intent = active_intent
        .and_then(|i| i.eave_style.as_deref())
        .map(|s| {
            matches!(
                s.trim().to_ascii_lowercase().as_str(),
                "flush" | "parapet" | "crenellated" | "none"
            )
        })
        .unwrap_or(false)
        || active_intent
            .and_then(|i| i.roof_profile.as_deref())
            .map(|s| {
                matches!(
                    s.trim().to_ascii_lowercase().as_str(),
                    "crenellated" | "dome"
                )
            })
            .unwrap_or(false);

    if foliage_blocks < 16 && !non_botanical_ctx {
        defects.push(json!({
            "code": "NO_BOTANICAL_LANDSCAPE",
            "severity": "advisory",
            "blocking": false,
            "foliage_blocks": foliage_blocks,
            "message": format!("Only {} foliage/nature block(s) found (<16). Advisory: integrate trees/shrubs/planters if fitting your setting (does not block export), or declare `intent.biome_context='arid'|'arctic'|'industrial'|'interior'|'minimal'`.", foliage_blocks)
        }));
        action_hints.push(format!(
            "Optional polish: add landscape around bounds {:?} using `ouranix_build_structure(kind='tree'|'garden_rock'|'waterfall'|'garden_path', ...)`.",
            eff_bounds
        ));
    }

    // 4b. Sculptural Liveliness & Expressive Form Advisories (ZERO dangling tools!)
    if arch_span_xz >= 20 && silhouette_tiers < 2 && arch_span_y < 10 {
        defects.push(json!({
            "code": "FLAT_MONOLITHIC_SKYLINE",
            "severity": "advisory",
            "blocking": false,
            "silhouette_tiers": silhouette_tiers,
            "arch_height_span": arch_span_y,
            "message": format!("Skyline has only {} height tier(s) across {}x{} footprint. Consider pairing your main volume with lower wings/porches or a taller tower/curved roof.", silhouette_tiers, arch_span_x, arch_span_z)
        }));
        action_hints.push("Optional polish: add vertical massing contrast via `ouranix_build_structure` (`porch_side`, `cyl_tower`, `parametric_roof`, or `east_asian_roof`).".to_string());
    }

    if arch_span_xz >= 22 && footprint_boxiness > 0.84 && silhouette_tiers < 3 {
        defects.push(json!({
            "code": "RIGID_RECTANGULAR_FOOTPRINT",
            "severity": "advisory",
            "blocking": false,
            "footprint_boxiness_pct": (footprint_boxiness * 100.0).round(),
            "message": format!("Architectural footprint fills {:.0}% of its axis-aligned bounding box with <3 height tiers. Consider L/T/U wings, an open porch, or an obliquely rotated pavilion via `ouranix_build_rotated`.", footprint_boxiness * 100.0)
        }));
        action_hints.push("Optional polish: articulate the plan with interlocking wings, an open `porch_side` veranda, a rotated pavilion (`ouranix_build_rotated`), or a curved `garden_path` + `garden_bridge`.".to_string());
    }

    if arch_xz_cols >= 64 && overhang_and_void_pct < 6.0 && !flush_eave_intent {
        defects.push(json!({
            "code": "LACKS_BREATHABLE_GREY_SPACE",
            "severity": "advisory",
            "blocking": false,
            "overhang_and_void_pct": (overhang_and_void_pct * 10.0).round() / 10.0,
            "message": format!("Only {:.1}% of architectural footprint has overhanging eaves or shaded grey-space (<6%). Consider generous roof overhangs (`overhang>=2`), open porches (`porch_side`), cantilevered upper stories (`jetty=true`), or balconies (`balcony_side`).", overhang_and_void_pct)
        }));
        action_hints.push("Optional polish: add breathable shadow depth via deep roof overhangs (`overhang>=2`), `porch_side`/`jetty`/`balcony_side`, or `ouranix_build_structure(kind='colonnade')`.".to_string());
    }

    if arch_total >= 120 && subblock_sculpt_pct < 10.0 {
        defects.push(json!({
            "code": "STIFF_FULLCUBE_GEOMETRY",
            "severity": "advisory",
            "blocking": false,
            "subblock_sculpt_pct": (subblock_sculpt_pct * 10.0).round() / 10.0,
            "message": format!("Only {:.1}% of exposed architecture uses sub-block transitions (stairs/slabs/walls/fences/trapdoors <10%). Consider curved parametric roofs, corbels, balustrades, and stair/slab trim.", subblock_sculpt_pct)
        }));
        action_hints.push("Optional polish: use `ouranix_build_structure(kind='parametric_roof'|'east_asian_roof')` and add stair/slab/fence/trapdoor trim via `ouranix_set_blocks` or `ouranix_template(action='place_detail')`.".to_string());
    }

    if gravity_violations > 0 {
        score -= (14 + (gravity_violations as i64) * 3).min(28);
        defects.push(json!({
            "code": "UNSUPPORTED_GRAVITY_BLOCKS",
            "severity": "fixable",
            "blocking": true,
            "gravity_violations": gravity_violations,
            "attachment_violations": fl.get("attachment_violations").cloned().unwrap_or(json!([])),
            "message": format!("Found {} gravity-affected block(s) (sand/gravel/concrete_powder/anvil) without solid support underneath.", gravity_violations)
        }));
        action_hints.push("Replace suspended gravity blocks with non-falling equivalents via `ouranix_replace_blocks` or place solid support underneath them.".to_string());
    }

    if liveliness_spam_penalty >= 12 {
        score -= liveliness_spam_penalty.min(26);
        defects.push(json!({
            "code": "CHAOTIC_FRAGMENT_SPAM",
            "severity": "fixable",
            "blocking": true,
            "chaotic_subblock_pct": chaotic_subblock_pct,
            "material_continuity_pct": material_continuity_pct,
            "liveliness_spam_penalty": liveliness_spam_penalty,
            "message": format!(
                "Detected high-frequency un-rhythmic stair/slab fragment spam or disconnected multi-material noise (chaotic_subblock_pct={:.1}%, material_continuity_pct={:.1}%, penalty=-{}). Arrange stairs/slabs in continuous roof courses/cornices/frames and group primary/secondary materials into coherent architectural zones.",
                chaotic_subblock_pct, material_continuity_pct, liveliness_spam_penalty
            )
        }));
        action_hints.push("Replace scattered isolated stairs/slabs and salt-and-pepper multi-material blocks with continuous roof slopes, aligned cornices, and coherent primary/secondary material bands.".to_string());
    }

    if harmony_clash {
        score -= 12;
        defects.push(json!({
            "code": "PALETTE_CHROMA_CLASH",
            "severity": "fixable",
            "blocking": true,
            "palette_harmony": palette_harmony,
            "message": format!("Perceptual CIELAB audit detected garish competing high-chroma blocks ({:.1}% extreme chroma across {:.0}° hue clash). Solve a cohesive palette via `ouranix_replace_blocks(solve_palette_only=true, anchor=..., harmony='analogous')` so dominant walls/roofs stay cohesive and high chroma stays <=10% accents.", palette_harmony["high_chroma_pct"].as_f64().unwrap_or(0.0), palette_harmony["clashing_hues_deg"].as_f64().unwrap_or(0.0))
        }));
        action_hints.push("Call `ouranix_replace_blocks(solve_palette_only=true, anchor='<your main color or block>', harmony='analogous'|'split_complementary')` and repaint clashing blocks with `ouranix_replace_blocks`.".to_string());
    }

    let gate_score = score.clamp(0, 100);
    // Exclude the binary `-12` harmony_clash flag from `structural_defect_loss` so continuous
    // material loss inside `craft_eval` carries chroma/register/anomalous penalties cleanly without double-counting.
    let structural_defect_loss =
        (100 - gate_score - if harmony_clash { 12 } else { 0 }).max(0) as f64;

    let signed = crate::craft_eval::evaluate_signed_quality(
        world,
        &crate::craft_eval::PositiveQualityInput {
            eff_bounds,
            ground_y,
            arch_counts: &arch_counts,
            arch_total,
            facade_relief_score,
            silhouette_tiers,
            footprint_boxiness,
            subblock_sculpt_pct,
            chaotic_subblock_pct,
            material_continuity_pct,
            liveliness_spam_penalty,
            light_sources,
            foliage_blocks,
            dom_ground_block: &dom_ground_block,
            ground_is_monotone_stone,
            structural_defect_loss,
            intent: active_intent,
        },
    );

    // Append non-duplicate material register / anomalous block / spatial interior / intent commitment defects
    for ed in &signed.extra_defects {
        let code = ed.get("code").and_then(|v| v.as_str()).unwrap_or("");
        if code == "SINGLE_OUTLIER_CHROMA_CLASH" && harmony_clash {
            continue;
        }
        let mut tagged = ed.clone();
        if let Some(obj) = tagged.as_object_mut() {
            obj.entry("blocking".to_string())
                .or_insert_with(|| json!(true));
        }
        defects.push(tagged);
        match code {
            "ANOMALOUS_STRUCTURAL_BLOCK" => {
                action_hints.push("Replace non-architectural blocks (e.g. bedrock, ores, tnt) on elevated structure with structural stone, brick, timber, or metal via `ouranix_replace_blocks`.".to_string());
            }
            "MATERIAL_REGISTER_INTRUSION" | "SINGLE_OUTLIER_CHROMA_CLASH" => {
                action_hints.push("Replace clashing high-chroma synthetic/glazed blocks via `ouranix_replace_blocks` (or declare `intent.material_register='synthetic_modern'`).".to_string());
            }
            "SOLID_HOLLOWLESS_SHELL" => {
                action_hints.push("Carve a hollow, walkable interior room (>=2.5-block headroom) with a floor and open doorway/portal (or declare `intent.require_interior=false` for solid monuments/statues).".to_string());
            }
            "UNREACHABLE_SEALED_INTERIOR" => {
                action_hints.push("Open a walkable entrance doorway (`*_door`, open portal, or veranda steps) connecting exterior ground to the interior room.".to_string());
            }
            "INTENT_COMMITMENT_FAILED" => {
                if let Some(m) = ed.get("message").and_then(|v| v.as_str()) {
                    action_hints.push(m.to_string());
                }
            }
            "COMPRESSED_VALUE_RANGE" => {
                action_hints.push("Optional polish: separate primary wall, structural trim/roof, and focal accents by >= 18 L* via `palette_harmony`.".to_string());
            }
            "ACCENT_AREA_OVER_BUDGET" => {
                action_hints.push("Optional polish: trim vivid accent coverage back toward <= 8-10% so focal details punctuate calmly.".to_string());
            }
            "LOCAL_MATERIAL_NOISE" => {
                action_hints.push("Optional polish: consolidate busy 16x16 patches to 4-9 cohesive architectural materials.".to_string());
            }
            _ => {}
        }
    }

    // Executable RefSpec contract: when a world declares a reference spec (`world.refspec` or inline `args.refspec`),
    // require recorded `bays` / `datum` / `pitch`, compare built geometry against spec, and verify visual diff ran.
    let inline_refspec: Option<crate::refspec::RefSpec> = args
        .get("refspec")
        .filter(|v| v.is_object())
        .and_then(|v| serde_json::from_value(v.clone()).ok());
    let active_refspec = inline_refspec.as_ref().or(world.refspec.as_ref());
    let refspec_report_opt = active_refspec.map(|spec| {
        let rs_out = crate::refspec::evaluate_refspec_contract(
            world,
            eff_bounds,
            ground_y,
            arch_total,
            &signed.roof,
            &signed.rhythm,
            spec,
        );
        for d in rs_out.defects {
            if d.get("blocking").and_then(|v| v.as_bool()).unwrap_or(true) {
                hard_fail = true;
            }
            defects.push(d);
        }
        action_hints.extend(rs_out.action_hints);
        rs_out.report_json
    });

    let structural_score = (signed.quality_score * 100.0).round() / 100.0;
    let signed_json = signed.to_json();

    // Tag every defect with closed-loop auto-fix metadata so Studio & AI agents can repair directly via `ouranix_fix`
    for d in &mut defects {
        if let Some(obj) = d.as_object_mut() {
            let code = obj
                .get("code")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let fixable = crate::craft_eval::is_auto_fixable_code(&code);
            obj.insert("auto_fixable".to_string(), json!(fixable));
            if fixable {
                obj.insert("fix_tool".to_string(), json!("ouranix_fix"));
                obj.insert("fix_args".to_string(), json!({ "defect_code": code }));
            }
        }
    }

    let blocking_defects: Vec<Value> = defects
        .iter()
        .filter(|d| d.get("blocking").and_then(|v| v.as_bool()).unwrap_or(true))
        .cloned()
        .collect();
    let advisories: Vec<Value> = defects
        .iter()
        .filter(|d| !d.get("blocking").and_then(|v| v.as_bool()).unwrap_or(true))
        .cloned()
        .collect();
    let defect_budget = build_defect_budget(&blocking_defects, &advisories);

    let verdict = if hard_fail {
        "FAIL"
    } else if blocking_defects.is_empty() {
        "PASS"
    } else {
        "FIXABLE"
    };

    let mut out = json!({
        "mode": "audit_craft",
        "scoring_model": if include_benchmark_score { "structural_gate_plus_bench_regression" } else { "structural_gate_only" },
        "scoring_note": "Structural integrity and contract linter (PASS/FIXABLE/FAIL + defect budget). Aesthetic judgement belongs to live visual inspection and human choice.",
        "audit_scope": if explicit_bounds.is_some() { "explicit_bounds" } else if arch_scope.is_some() { "arch_edit_bounds" } else { "world_bounds" },
        "verdict": verdict,
        "export_allowed": verdict == "PASS",
        "defect_budget": defect_budget,
        "world_rev": world.revision,
        "world_uid": world.uid,
        "parts_count": parts_count,
        "arch_parts_count": arch_parts_count,
        "bounds": eff_bounds,
        "material_audit": signed_json["material_audit"],
        "geometry_audit": signed_json["geometry_audit"],
        "spatial_audit": signed_json["spatial_audit"],
        "metrics": {
            "non_air_blocks": info.non_air_blocks,
            "parts_count": parts_count,
            "arch_parts_count": arch_parts_count,
            "ground_y": ground_y,
            "floating_clusters": floating_clusters,
            "floating_voxels": floating_voxels,
            "gravity_violations": gravity_violations,
            "attachment_violation_count": attachment_violation_count,
            "enclosure_score": enclosure_score,
            "roof_open_holes": roof_open_holes,
            "roof_pinholes": roof_pinholes,
            "eave_overhang_gaps": eave_gaps,
            "wall_ceiling_seams": wall_seams,
            "flat_wall_panels": flat_wall_panels,
            "cluster_regularity": cluster_regularity,
            "facade_relief_score": facade_relief_score,
            "surface_diversity_score": surface_diversity_score,
            "dominant_arch_block": dom_arch_block,
            "dominant_arch_pct": (dominant_arch_ratio * 100.0).round(),
            "unique_arch_blocks": unique_arch_blocks,
            "dominant_ground_block": dom_ground_block,
            "dominant_ground_pct": (dominant_ground_ratio * 100.0).round(),
            "light_sources": light_sources,
            "foliage_blocks": foliage_blocks,
            "liveliness_score": liveliness_score,
            "chaotic_subblock_pct": chaotic_subblock_pct,
            "material_continuity_pct": material_continuity_pct,
            "liveliness_spam_penalty": liveliness_spam_penalty,
            "silhouette_tiers": silhouette_tiers,
            "footprint_boxiness_pct": (footprint_boxiness * 100.0).round(),
            "overhang_and_void_pct": (overhang_and_void_pct * 10.0).round() / 10.0,
            "subblock_sculpt_pct": (subblock_sculpt_pct * 10.0).round() / 10.0,
            "terrain_rim_p90": terrain_rim_p90,
            "palette_harmony": palette_harmony
        },
        "silhouette_ascii": silhouette_ascii,
        "blocking_defects": blocking_defects,
        "advisories": advisories,
        "defects": defects,
        "action_hints": action_hints
    });
    if include_benchmark_score {
        out["structural_score"] = json!(structural_score);
        out["positive_total"] = signed_json["positive_total"].clone();
        out["negative_loss"] = signed_json["negative_loss"].clone();
        out["positive_axes"] = signed_json["positive_axes"].clone();
    }
    if let Some(ir) = signed_json.get("intent_report") {
        out["intent_report"] = ir.clone();
    }
    if let Some(rs_rep) = refspec_report_opt {
        out["refspec_report"] = rs_rep;
    }
    Ok(out)
}

/// Compact 3-panel ASCII visual sight (Top-Down Footprint + Front X-Y Skyline + Side Z-Y Skyline)
/// so even pure-text / weak-vision models directly SEE their silhouette proportions & rhythm!
fn build_compact_silhouette_ascii(world: &World, b: [i32; 6], ground_y: i32) -> Value {
    let [x0, _y0, z0, x1, y1, z1] = b;
    let px0 = x0 - 2;
    let px1 = x1 + 2;
    let pz0 = z0 - 2;
    let pz1 = z1 + 2;
    let py0 = (ground_y).min(_y0);
    let py1 = y1.max(py0 + 4);

    let sx = (px1 - px0 + 1).max(1);
    let sy = (py1 - py0 + 1).max(1);
    let sz = (pz1 - pz0 + 1).max(1);

    let gw = sx.min(26) as usize;
    let gd = sz.min(14) as usize;
    let gh = sy.min(11) as usize;

    // 1. Top-Down Footprint Map ('.' sky, '~' water, ',' ground, 't' tree, '1..9/#' arch height tier)
    let mut top_rows = Vec::with_capacity(gd);
    for rz in 0..gd {
        let wz0 = pz0 + (rz as i32 * sz) / gd as i32;
        let wz1 = (pz0 + ((rz + 1) as i32 * sz) / gd as i32 - 1).max(wz0);
        let mut line = String::with_capacity(gw);
        for rx in 0..gw {
            let wx0 = px0 + (rx as i32 * sx) / gw as i32;
            let wx1 = (px0 + ((rx + 1) as i32 * sx) / gw as i32 - 1).max(wx0);
            let mut best_arch = i32::MIN;
            let mut has_tree = false;
            let mut has_water = false;
            let mut has_ground = false;
            for wz in wz0..=wz1 {
                for wx in wx0..=wx1 {
                    for wy in (py0..=py1).rev() {
                        let id = world.get_id(wx, wy, wz);
                        if id == 0 {
                            continue;
                        }
                        let vis = world.palette.vis(id);
                        let bn = vis.base_name.as_str();
                        if vis.is_water {
                            has_water = true;
                        } else if is_foliage_or_nature(bn) {
                            has_tree = true;
                        } else if wy > ground_y && !is_terrain_base(bn) {
                            best_arch = best_arch.max(wy - ground_y);
                        } else {
                            has_ground = true;
                        }
                        break;
                    }
                }
            }
            let ch = if best_arch > 0 {
                let tier = ((best_arch as f32 / (sy.max(1) as f32)) * 9.0).ceil() as i32;
                match tier.clamp(1, 10) {
                    1..=9 => char::from_digit(tier as u32, 10).unwrap_or('#'),
                    _ => '#',
                }
            } else if has_tree {
                't'
            } else if has_water {
                '~'
            } else if has_ground {
                ','
            } else {
                '.'
            };
            line.push(ch);
        }
        top_rows.push(line);
    }

    // 2. Front X-Y Skyline (looking North: '#' solid arch, '^' subblock/eave/slope, 't' tree, '~' water, '.' sky)
    let mut front_rows = Vec::with_capacity(gh);
    for ry in (0..gh).rev() {
        let wy0 = py0 + (ry as i32 * sy) / gh as i32;
        let wy1 = (py0 + ((ry + 1) as i32 * sy) / gh as i32 - 1).max(wy0);
        let mut line = String::with_capacity(gw);
        for rx in 0..gw {
            let wx0 = px0 + (rx as i32 * sx) / gw as i32;
            let wx1 = (px0 + ((rx + 1) as i32 * sx) / gw as i32 - 1).max(wx0);
            let mut has_solid = false;
            let mut has_sub = false;
            let mut has_tree = false;
            let mut has_water = false;
            let z_step = (sz / 18).max(1);
            'cell_f: for wy in wy0..=wy1 {
                for wx in wx0..=wx1 {
                    let mut wz = pz0;
                    while wz <= pz1 {
                        let id = world.get_id(wx, wy, wz);
                        if id != 0 {
                            let vis = world.palette.vis(id);
                            let bn = vis.base_name.as_str();
                            if vis.is_water {
                                has_water = true;
                            } else if is_foliage_or_nature(bn) {
                                has_tree = true;
                            } else if wy > ground_y && !is_terrain_base(bn) {
                                if vis.shape == BlockShape::FullCube {
                                    has_solid = true;
                                    break 'cell_f;
                                } else {
                                    has_sub = true;
                                }
                            }
                        }
                        wz += z_step;
                    }
                }
            }
            line.push(if has_solid {
                '#'
            } else if has_sub {
                '^'
            } else if has_tree {
                't'
            } else if has_water {
                '~'
            } else {
                '.'
            });
        }
        front_rows.push(line);
    }

    // 3. Side Z-Y Skyline (looking East)
    let mut side_rows = Vec::with_capacity(gh);
    for ry in (0..gh).rev() {
        let wy0 = py0 + (ry as i32 * sy) / gh as i32;
        let wy1 = (py0 + ((ry + 1) as i32 * sy) / gh as i32 - 1).max(wy0);
        let mut line = String::with_capacity(gd);
        for rz in 0..gd {
            let wz0 = pz0 + (rz as i32 * sz) / gd as i32;
            let wz1 = (pz0 + ((rz + 1) as i32 * sz) / gd as i32 - 1).max(wz0);
            let mut has_solid = false;
            let mut has_sub = false;
            let mut has_tree = false;
            let mut has_water = false;
            let x_step = (sx / 18).max(1);
            'cell_s: for wy in wy0..=wy1 {
                for wz in wz0..=wz1 {
                    let mut wx = px0;
                    while wx <= px1 {
                        let id = world.get_id(wx, wy, wz);
                        if id != 0 {
                            let vis = world.palette.vis(id);
                            let bn = vis.base_name.as_str();
                            if vis.is_water {
                                has_water = true;
                            } else if is_foliage_or_nature(bn) {
                                has_tree = true;
                            } else if wy > ground_y && !is_terrain_base(bn) {
                                if vis.shape == BlockShape::FullCube {
                                    has_solid = true;
                                    break 'cell_s;
                                } else {
                                    has_sub = true;
                                }
                            }
                        }
                        wx += x_step;
                    }
                }
            }
            line.push(if has_solid {
                '#'
            } else if has_sub {
                '^'
            } else if has_tree {
                't'
            } else if has_water {
                '~'
            } else {
                '.'
            });
        }
        side_rows.push(line);
    }

    json!({
        "legend": "top: .=air ~=water ,=ground t=tree 1-9/#=arch height | skyline: #=solid ^=eave/subblock t=tree ~=water .=sky",
        "top_footprint": top_rows,
        "front_skyline": front_rows,
        "side_skyline": side_rows,
    })
}

// ============================================================================
// Zero-Sample 6-Stage Weak-Model Coach (`WeakCraftLedger`)
// ============================================================================

#[derive(Default, Clone)]
struct WeakWorldLedger {
    world_uid: u64,
    stages_triggered: HashSet<&'static str>,
    last_craft_verdict: Option<String>,
    last_craft_revision: u64,
    last_access: u64,
}

const MAX_WEAK_LEDGER_WORLDS: usize = 64;

const ALL_STAGES: [&str; 6] = [
    "S1_site_ground",
    "S2_massing_roof",
    "S3_facade_relief",
    "S4_weathering_ao",
    "S5_landscape_life",
    "S6_craft_gate",
];

/// Per-`AppState` bounded 6-stage weak-mode progress ledger (zero process-global mutable singletons).
#[derive(Default)]
pub struct WeakLedger {
    inner: Mutex<HashMap<String, WeakWorldLedger>>,
    clock: AtomicU64,
}

impl WeakLedger {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(HashMap::new()),
            clock: AtomicU64::new(1),
        }
    }

    fn evict_if_needed(map: &mut HashMap<String, WeakWorldLedger>, keep_id: &str) {
        while map.len() > MAX_WEAK_LEDGER_WORLDS {
            let oldest = map
                .iter()
                .filter(|(k, _)| k.as_str() != keep_id)
                .min_by_key(|(_, v)| v.last_access)
                .map(|(k, _)| k.clone());
            match oldest {
                Some(k) => {
                    map.remove(&k);
                }
                None => break,
            }
        }
    }

    /// Remove a deleted or reset world from this `AppState`'s weak-mode ledger.
    pub fn clear_world(&self, world_id: &str) {
        self.inner.lock().remove(world_id);
    }

    pub fn world_count(&self) -> usize {
        self.inner.lock().len()
    }

    pub fn mark_stage(&self, world: &World, world_id: &str, stage: &'static str) {
        let mut map = self.inner.lock();
        let tick = self.clock.fetch_add(1, Ordering::Relaxed);
        if !map.contains_key(world_id) {
            Self::evict_if_needed(&mut map, world_id);
        }
        let entry = map
            .entry(world_id.to_string())
            .or_insert_with(|| WeakWorldLedger {
                world_uid: world.uid,
                last_access: tick,
                ..Default::default()
            });
        entry.last_access = tick;
        if entry.world_uid != world.uid {
            *entry = WeakWorldLedger {
                world_uid: world.uid,
                last_access: tick,
                ..Default::default()
            };
        }
        entry.stages_triggered.insert(stage);
        Self::evict_if_needed(&mut map, world_id);
    }

    pub fn record_progress(
        &self,
        world: &World,
        world_id: &str,
        tool: &str,
        args: &Value,
        res: &Value,
    ) {
        let mut map = self.inner.lock();
        let tick = self.clock.fetch_add(1, Ordering::Relaxed);
        if !map.contains_key(world_id) {
            Self::evict_if_needed(&mut map, world_id);
        }
        let entry = map
            .entry(world_id.to_string())
            .or_insert_with(|| WeakWorldLedger {
                world_uid: world.uid,
                last_access: tick,
                ..Default::default()
            });
        entry.last_access = tick;
        if entry.world_uid != world.uid || tool == "ouranix_new_world" {
            *entry = WeakWorldLedger {
                world_uid: world.uid,
                last_access: tick,
                ..Default::default()
            };
        }

        match tool {
            "ouranix_sculpt_terrain" | "ouranix_erode_terrain" | "ouranix_terrain_brush" => {
                entry.stages_triggered.insert("S1_site_ground");
            }
            "ouranix_build_structure" => {
                let kind = args
                    .get("kind")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase();
                match kind.as_str() {
                    "garden_path" | "site_grounding" | "plinth" => {
                        entry.stages_triggered.insert("S1_site_ground");
                    }
                    "hall_box" | "cyl_tower" | "courtyard_wall" => {
                        entry.stages_triggered.insert("S2_massing_roof");
                        if !args
                            .get("detail_level")
                            .and_then(|v| v.as_str())
                            .map(|s| s.eq_ignore_ascii_case("plain"))
                            .unwrap_or(false)
                        {
                            entry.stages_triggered.insert("S3_facade_relief");
                        }
                    }
                    "cga_facade" | "morphogen_spec" => {
                        entry.stages_triggered.insert("S2_massing_roof");
                        entry.stages_triggered.insert("S3_facade_relief");
                    }
                    "roof_gable" | "roof_hip" | "roof_spire" | "roof_dome" | "roof_pagoda"
                    | "east_asian_roof" | "cruciform_xieshan" | "parametric_roof"
                    | "multi_wing_roof" | "macro_massing" => {
                        entry.stages_triggered.insert("S2_massing_roof");
                    }
                    "tree" | "custom_tree" | "botanical_tree" | "garden_rock" | "waterfall"
                    | "garden_bridge" | "interior_structure" => {
                        entry.stages_triggered.insert("S5_landscape_life");
                    }
                    _ => {
                        entry.stages_triggered.insert("S2_massing_roof");
                    }
                }
            }
            "ouranix_template" => {
                let act = args.get("action").and_then(|v| v.as_str()).unwrap_or("");
                if matches!(act, "place_detail" | "paste" | "snap" | "scatter") {
                    entry.stages_triggered.insert("S3_facade_relief");
                }
            }
            "ouranix_replace_blocks" => {
                entry.stages_triggered.insert("S4_weathering_ao");
            }
            "ouranix_scatter_forest" => {
                entry.stages_triggered.insert("S5_landscape_life");
            }
            "ouranix_fix" => {
                if let Some(txt) = res
                    .get("content")
                    .and_then(|c| c.as_array())
                    .and_then(|a| a.first())
                    .and_then(|i| i.get("text"))
                    .and_then(|t| t.as_str())
                    && let Ok(j) = serde_json::from_str::<Value>(txt)
                    && let Some(v) = j
                        .get("after")
                        .and_then(|a| a.get("verdict"))
                        .and_then(|x| x.as_str())
                {
                    entry.last_craft_verdict = Some(v.to_string());
                    entry.last_craft_revision = world.revision;
                    if v == "PASS" {
                        entry.stages_triggered.insert("S6_craft_gate");
                    }
                }
            }
            "ouranix_inspect_region" => {
                let mode = args
                    .get("mode")
                    .and_then(|v| v.as_str())
                    .unwrap_or("audit_craft");
                if mode == "audit_craft"
                    && let Some(txt) = res
                        .get("content")
                        .and_then(|c| c.as_array())
                        .and_then(|a| a.first())
                        .and_then(|i| i.get("text"))
                        .and_then(|t| t.as_str())
                    && let Ok(j) = serde_json::from_str::<Value>(txt)
                    && let Some(v) = j.get("verdict").and_then(|x| x.as_str())
                {
                    entry.last_craft_verdict = Some(v.to_string());
                    entry.last_craft_revision = world.revision;
                    if v == "PASS" {
                        entry.stages_triggered.insert("S6_craft_gate");
                    }
                }
            }
            _ => {}
        }
    }

    /// Build strictly zero-sample `_weak_coach` guidance: reports stage checklist, live bounds,
    /// and the open craft objective for the next missing stage so the model invents 100% of the design!
    pub fn build_coach_hint(&self, world: &World, world_id: &str) -> Value {
        let ledger = self.inner.lock().get(world_id).cloned().unwrap_or_default();

        let mut completed: Vec<&'static str> = Vec::new();
        let mut missing: Vec<&'static str> = Vec::new();
        for st in ALL_STAGES {
            let done = if st == "S6_craft_gate" {
                ledger.last_craft_verdict.as_deref() == Some("PASS")
                    && ledger.last_craft_revision == world.revision
            } else {
                ledger.stages_triggered.contains(st)
            };
            if done {
                completed.push(st);
            } else {
                missing.push(st);
            }
        }

        let raw_b = world
            .arch_edit_bounds
            .or_else(|| world.occupied_bounds())
            .unwrap_or([-16, 64, -16, 16, 80, 16]);
        let gy_est = estimate_local_ground_y(world, raw_b, world.arch_edit_bounds);
        let b = [
            raw_b[0],
            (gy_est + 1).max(raw_b[1]),
            raw_b[2],
            raw_b[3],
            raw_b[4].max(gy_est + 2),
            raw_b[5],
        ];

        let (next_stage, rec_tool, objective) = match missing.first().copied() {
            Some("S1_site_ground") => (
                "S1_site_ground",
                "ouranix_sculpt_terrain / ouranix_build_structure(kind='garden_path'|'plinth')",
                "Establish grounded terrain, site elevation, or circulation paths tailored to your theme (avoid a flat monotone floor).",
            ),
            Some("S2_massing_roof") => (
                "S2_massing_roof",
                "ouranix_build_structure",
                "Compose multi-height architectural volumes & matching roofs with your own cohesive wall/trim/pillar/roof palette.",
            ),
            Some("S3_facade_relief") => (
                "S3_facade_relief",
                "ouranix_build_structure / ouranix_template",
                "Ensure real 3D exterior depth (pilasters, framed recessed openings, eaves, or micro-details fitting your style).",
            ),
            Some("S4_weathering_ao") => (
                "S4_weathering_ao",
                "ouranix_replace_blocks",
                "Break up uniform surfaces with your own 3-5 thematically cohesive weathered/tonal blocks (`to_palette` or CIELAB `gradient_stops` + `gradient_mode='baked_ao'|'macro_tripartite'`).",
            ),
            Some("S5_landscape_life") => (
                "S5_landscape_life",
                "ouranix_build_structure(kind='tree'|'garden_rock'|'waterfall'|'interior_structure')",
                "Bring the scene to life with custom botanical trees/garden elements, furnished interiors, and atmospheric lighting matching your setting.",
            ),
            Some("S6_craft_gate") => (
                "S6_craft_gate",
                "ouranix_resolve_world -> ouranix_inspect_region(mode='audit_craft')",
                "Run `ouranix_resolve_world` then `ouranix_inspect_region(mode='audit_craft')` and fix any reported defects until `verdict == 'PASS'`.",
            ),
            _ => (
                "COMPLETE",
                "ouranix_capture_camera / ouranix_export_world",
                "All 6 craft stages verified PASS! Ready to render final check or export.",
            ),
        };

        json!({
            "profile": "weak",
            "status": if missing.is_empty() { "COMPLETE" } else { "INCOMPLETE_DO_NOT_STOP_YET" },
            "progress": format!("{}/6", completed.len()),
            "completed": completed,
            "missing": missing,
            "live_bounds": b,
            "next_stage": {
                "stage": next_stage,
                "recommended_tool": rec_tool,
                "objective": objective
            }
        })
    }

    /// Compact receipt attachment for Weak Mode (`?profile=weak`):
    /// strips redundant full `world` snapshots on write tools and emits a crisp compact `_weak_coach`
    /// so write receipts stay <= 1.5 KB (preserving token budget for Flash/7B models!).
    pub fn attach_coach(&self, world: &World, world_id: &str, tool: &str, res: &mut Value) {
        let full_coach = self.build_coach_hint(world, world_id);
        let is_compact_write = matches!(
            tool,
            "ouranix_build_structure"
                | "ouranix_fill_box"
                | "ouranix_set_blocks"
                | "ouranix_replace_blocks"
                | "ouranix_sculpt_terrain"
                | "ouranix_build_rotated"
                | "ouranix_resolve_world"
                | "ouranix_sky_island"
                | "ouranix_scatter_forest"
                | "ouranix_undo"
        );
        let coach = if is_compact_write {
            json!({
                "progress": full_coach["progress"],
                "next_stage": {
                    "stage": full_coach["next_stage"]["stage"],
                    "recommended_tool": full_coach["next_stage"]["recommended_tool"],
                },
                "live_bounds": full_coach["live_bounds"],
            })
        } else {
            full_coach
        };
        if let Some(arr) = res.get_mut("content").and_then(|v| v.as_array_mut()) {
            for item in arr.iter_mut() {
                if item.get("type").and_then(|t| t.as_str()) == Some("text")
                    && let Some(txt) = item.get("text").and_then(|t| t.as_str())
                    && let Ok(mut parsed) = serde_json::from_str::<Value>(txt)
                    && let Some(obj) = parsed.as_object_mut()
                {
                    if is_compact_write {
                        obj.remove("world");
                    }
                    obj.insert("_weak_coach".to_string(), coach);
                    let serialized = if is_compact_write {
                        serde_json::to_string(&parsed).unwrap_or_default()
                    } else {
                        serde_json::to_string_pretty(&parsed).unwrap_or_default()
                    };
                    item["text"] = Value::String(serialized);
                    return;
                }
            }
            arr.push(json!({
                "type": "text",
                "text": serde_json::to_string(&json!({ "_weak_coach": coach })).unwrap_or_default()
            }));
        }
    }

    pub fn enforce_export_gate(
        &self,
        world: &World,
        world_id: &str,
        _args: &Value,
    ) -> Result<(), Value> {
        // Hard quality gate: AI models in Weak Mode CANNOT bypass `audit_craft` via tool parameters.
        // Human users can always export directly from Ouranix Studio Web UI (`/api/export*`) at any time.
        let audit = run_craft_audit(world, &json!({}))
            .unwrap_or_else(|e| json!({ "verdict": "FAIL", "error": e }));
        let verdict = audit
            .get("verdict")
            .and_then(|v| v.as_str())
            .unwrap_or("FAIL");
        let coach = self.build_coach_hint(world, world_id);
        let missing_stages: Vec<String> = coach
            .get("missing")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(|s| s.to_string()))
                    .filter(|s| s != "S6_craft_gate")
                    .collect()
            })
            .unwrap_or_default();

        // World geometry is the single source of truth: once `audit_craft` verifies the actual 3D voxels
        // and returns `verdict == "PASS"` (`export_allowed == true`), export MUST succeed rather than
        // contradicting `assert_craft_pass()` over a synthetic tool-call checklist.
        if verdict == "PASS" {
            return Ok(());
        }

        let gate_msg = "Export blocked in Weak Mode (`?profile=weak`) until all 6 craft stages & `audit_craft` PASS. Complete the missing stages using your own style & palette, then re-run `ouranix_inspect_region(mode='audit_craft')`.";
        let gate_fix = "Run `ouranix_resolve_world`, fix blocking defects via `ouranix_fix`, and re-check `ouranix_inspect_region(mode='audit_craft')` until `verdict == PASS`.";
        Err(json!({
            "isError": true,
            "error": {
                "code": "CRAFT_GATE_FAILED",
                "message": gate_msg,
                "fix": gate_fix
            },
            "content": [{
                "type": "text",
                "text": serde_json::to_string_pretty(&json!({
                    "ok": false,
                    "code": "CRAFT_GATE_FAILED",
                    "blocked_by": "WEAK_MODE_CRAFT_GATE",
                    "verdict": "INCOMPLETE_CRAFT",
                    "world_id": world_id,
                    "message": gate_msg,
                    "fix": gate_fix,
                    "missing_stages": missing_stages,
                    "craft_audit": audit,
                    "_weak_coach": coach
                })).unwrap_or_default()
            }]
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn test_world() -> World {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        World::new(&assets)
    }

    #[test]
    fn test_v120_weak_manifest_compact_and_audit_craft_catches_prison_box() {
        let wm = weak_tools_manifest();
        let arr = wm.as_array().unwrap();
        assert_eq!(arr.len(), 14);
        let raw_len = serde_json::to_string(&wm).unwrap().len();
        assert!(
            raw_len < 20_000,
            "Weak manifest should stay compact (<20KB) even with full kind enums, got {}",
            raw_len
        );
        // Verify constrained-decoding JSON Schema enums are present on `kind`, `profile`, `mode`, `format`!
        let bs = arr
            .iter()
            .find(|t| t["name"] == "ouranix_build_structure")
            .unwrap();
        let kinds = bs["inputSchema"]["properties"]["kind"]["enum"]
            .as_array()
            .expect("weak ouranix_build_structure.kind MUST declare JSON Schema enum");
        assert!(
            kinds.len() >= 30
                && kinds.iter().any(|k| k == "hall_box")
                && kinds.iter().any(|k| k == "parametric_roof"),
            "Expected >=30 canonical kinds in weak enum, got {}",
            kinds.len()
        );
        let st = arr
            .iter()
            .find(|t| t["name"] == "ouranix_sculpt_terrain")
            .unwrap();
        assert!(st["inputSchema"]["properties"]["profile"]["enum"].is_array());
        let br = arr
            .iter()
            .find(|t| t["name"] == "ouranix_build_rotated")
            .unwrap();
        assert!(br["inputSchema"]["properties"]["kind"]["enum"].is_array());

        // Reproduce flat grey prison box + floating cap + cobble desert
        let mut w = test_world();
        let cobble = w.palette.get_or_insert("cobblestone");
        let sb = w.palette.get_or_insert("stone_bricks");
        let deep = w.palette.get_or_insert("deepslate_bricks");
        for x in -16..=16 {
            for z in -16..=16 {
                w.set_id(x, 63, z, cobble);
            }
        }
        for x in -7..=7 {
            for z in -7..=7 {
                w.set_id(x, 64, z, sb);
                w.set_id(x, 78, z, sb);
                if x.abs() == 7 || z.abs() == 7 {
                    for y in 65..=77 {
                        w.set_id(x, y, z, sb);
                    }
                }
            }
        }
        for x in -1..=1 {
            for z in -1..=1 {
                for y in 79..=82 {
                    w.set_id(x, y, z, sb);
                }
                w.set_id(x, 84, z, deep);
                w.set_id(x, 85, z, deep);
            }
        }

        let rep = run_craft_audit(&w, &json!({})).unwrap();
        assert_eq!(
            rep["verdict"], "FAIL",
            "Flat grey box + floating cap must FAIL craft gate: {}",
            rep
        );
        assert_eq!(rep["export_allowed"], false);
        let codes: Vec<&str> = rep["defects"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|d| d["code"].as_str())
            .collect();
        assert!(
            codes.contains(&"FLOATING_BLOCKS"),
            "Must catch floating chimney cap: {:?}",
            codes
        );
        assert!(
            codes.contains(&"FLAT_MONOLITHIC_WALL"),
            "Must catch flat grey prison wall: {:?}",
            codes
        );
        assert!(
            codes.contains(&"MONOTONE_WALL_NO_WEATHERING"),
            "Must catch monotone stone_bricks: {:?}",
            codes
        );
        assert!(
            codes.contains(&"MONOTONE_BARE_GROUND"),
            "Must catch monotone cobblestone desert: {:?}",
            codes
        );
        assert!(
            codes.contains(&"INSUFFICIENT_LIGHTING"),
            "Must catch 0 lanterns: {:?}",
            codes
        );
        assert!(
            codes.contains(&"NO_BOTANICAL_LANDSCAPE"),
            "Must catch 0 trees/greenery: {:?}",
            codes
        );
    }

    #[test]
    fn test_v120_sculpted_build_and_neutral_courtyard_pass_audit_craft() {
        let mut w = test_world();
        let grass = w.palette.get_or_insert("grass_block");
        for x in -24..=24 {
            for z in -24..=24 {
                w.set_id(x, 63, z, grass);
            }
        }
        crate::ops::op_build_structure(&mut w, &json!({
            "kind": "courtyard_wall", "detail_level": "high",
            "cx": 0, "y": 64, "cz": 0, "w": 36, "d": 34, "h": 5,
            "wall": "white_concrete", "pillar": "stripped_spruce_log", "cap": "deepslate_tiles", "foundation": "deepslate_bricks",
            "crenellated": false
        })).unwrap();
        crate::ops::op_build_structure(&mut w, &json!({
            "kind": "hall_box", "detail_level": "high",
            "cx": 0, "y": 64, "cz": -2, "w": 15, "h": 11, "d": 13,
            "wall": "white_concrete", "trim": "stripped_spruce_log", "foundation": "deepslate_bricks"
        })).unwrap();
        w.record_part_from_last_tx("sculpted_courtyard", "build_structure", "hall_box");
        let _ = crate::enclosure::build_east_asian_roof(
            &mut w,
            &json!({
                "era_profile": "jiangnan_southern", "roof_style": "xieshan",
                "cx": 0, "y": 75, "cz": -2, "rx": 10, "rz": 9, "watertight": true
            }),
        );
        let _ = crate::ops_geom::op_replace_blocks(
            &mut w,
            &json!({
                "from": "white_concrete",
                "to_palette": ["light_gray_concrete", "diorite", "calcite", "white_concrete"],
                "gradient_mode": "baked_ao", "only_exposed": true, "exclude_gravity": true,
                "bounds": [-20, 64, -20, 20, 90, 20]
            }),
        );
        let _ = crate::botanical::build_custom_tree_with_report(
            &mut w,
            &json!({
                "x": -11, "y": 64, "z": 10, "species": "cherry", "h": 10, "seed": 77
            }),
        );
        let _ = crate::resolve::resolve_world_v1010(
            &mut w,
            &crate::resolve::ResolveOpts {
                bounds: None,
                auto_stairs: true,
                auto_waterlog: true,
                auto_leaves: true,
                auto_seal_roof: true,
                auto_seal_seams: true,
                seal_block: "spruce_planks",
            },
        );
        let _ = op_inspect_region(
            &mut w,
            &json!({ "mode": "audit_floating", "auto_remove_max_size": 12 }),
        );

        // Verify courtyard_wall did NOT inject any medieval iron_bars or stone_brick_wall!
        let iron_id = w.palette.get_or_insert("iron_bars");
        let mut leaked_iron = 0usize;
        for x in -20..=20 {
            for z in -20..=20 {
                for y in 64..=75 {
                    if w.get_id(x, y, z) == iron_id {
                        leaked_iron += 1;
                    }
                }
            }
        }
        assert_eq!(
            leaked_iron, 0,
            "Non-crenellated courtyard_wall must never inject hardcoded iron_bars!"
        );

        let rep = run_craft_audit(&w, &json!({})).unwrap();
        assert_eq!(
            rep["verdict"], "PASS",
            "Neutral sculpted build must PASS audit_craft: {}",
            rep
        );
        assert_eq!(rep["export_allowed"], true);

        // Verify v1.2.4 universal hill terrain fix: profile="hill" with center_plaza_y=64 NEVER erupts into a tall crater!
        let mut wh = test_world();
        let _ = crate::ops::op_sculpt_terrain(
            &mut wh,
            &json!({
                "profile": "hill", "cx": 0, "cz": 0, "rx": 36, "rz": 36, "base_y": 64, "center_plaza_r": 18, "center_plaza_y": 64
            }),
        );
        assert_eq!(
            wh.surface_y(0, 0, None),
            64,
            "Center plaza surface must sit cleanly at y=64"
        );
        assert!(
            wh.surface_y(24, 0, None) <= 66,
            "Outer hill slope must slope down from the hilltop plaza, never form a tall volcano rim"
        );
    }

    #[test]
    fn test_weak_export_gate_cannot_be_bypassed_by_model_arg() {
        let manifest_txt = serde_json::to_string(&weak_tools_manifest()).unwrap();
        assert!(
            !manifest_txt.contains("bypass_craft_gate"),
            "Weak tools manifest must NOT expose bypass_craft_gate to AI models!"
        );
        let w = test_world();
        let ledger = WeakLedger::new();
        let res = ledger.enforce_export_gate(
            &w,
            "bypass_attempt_world",
            &json!({ "bypass_craft_gate": true }),
        );
        assert!(
            res.is_err(),
            "Passing bypass_craft_gate=true must NEVER bypass Weak Mode quality gate!"
        );
    }

    #[test]
    fn test_readme_quickstart_and_builtin_primitives_zero_floating() {
        // 1. Every major built-in structure primitive on a flat site MUST produce ZERO floating blocks
        //    WITHOUT calling auto_remove_max_size!
        let cases: &[(&str, Value)] = &[
            (
                "hall_box_porch_jetty",
                json!({
                    "kind": "hall_box", "cx": 0, "y": 64, "cz": 0,
                    "w": 15, "h": 11, "d": 13, "porch_side": "south", "jetty": true
                }),
            ),
            (
                "hall_box_high_balcony",
                json!({
                    "kind": "hall_box", "detail_level": "high", "cx": 0, "y": 64, "cz": 0,
                    "w": 15, "h": 11, "d": 13, "balcony_side": "north"
                }),
            ),
            (
                "cyl_tower",
                json!({
                    "kind": "cyl_tower", "cx": 0, "y": 64, "cz": 0, "r": 5, "h": 14
                }),
            ),
            (
                "courtyard_wall",
                json!({
                    "kind": "courtyard_wall", "cx": 0, "y": 64, "cz": 0, "w": 20, "d": 18, "h": 5
                }),
            ),
        ];
        for (name, args) in cases {
            let mut w = test_world();
            let _ = crate::ops::op_sculpt_terrain(
                &mut w,
                &json!({
                    "cx": 0, "cz": 0, "rx": 24, "rz": 24, "profile": "flat", "base_y": 64
                }),
            );
            crate::ops::op_build_structure(&mut w, args).unwrap();
            let (fl, _) = op_inspect_region(
                &mut w,
                &json!({
                    "mode": "audit_floating",
                    "bounds": [-24, 60, -24, 24, 96, 24],
                    "auto_remove_max_size": 0
                }),
            )
            .unwrap();
            let n_clusters = fl["floating_clusters"].as_u64().unwrap_or(999);
            assert_eq!(
                n_clusters, 0,
                "Built-in primitive '{}' must produce 0 floating clusters without auto_repair, got: {}",
                name, fl
            );
        }

        // 2. Exact README 3-minute quickstart pipeline MUST pass audit_craft cleanly with 0 floating blocks!
        let mut w = test_world();
        let pal = crate::color_gradient::solve_palette_harmony(
            &w,
            &json!({
                "anchor": "#8C5A3C", "harmony": "analogous"
            }),
        )
        .unwrap();
        let wall = pal["wall_ramp"][0].as_str().unwrap_or("terracotta");
        let trim = pal["trim"].as_str().unwrap_or("spruce_planks");
        let roof = pal["roof"].as_str().unwrap_or("deepslate_tiles");

        let _ = crate::ops::op_sculpt_terrain(
            &mut w,
            &json!({
                "cx": 0, "cz": 0, "rx": 24, "rz": 24, "profile": "flat", "base_y": 64
            }),
        );
        crate::ops::op_build_structure(
            &mut w,
            &json!({
                "kind": "hall_box", "cx": 0, "y": 64, "cz": 0,
                "w": 15, "h": 11, "d": 13, "wall": wall, "trim": trim,
                "porch_side": "south", "jetty": true
            }),
        )
        .unwrap();
        w.record_part_from_last_tx("main_hall", "build_structure", "hall_box");
        crate::ops::op_build_structure(
            &mut w,
            &json!({
                "kind": "parametric_roof", "cx": 0, "y": 75, "cz": 0,
                "w": 17, "d": 15, "h": 7, "block": roof, "profile": "concave"
            }),
        )
        .unwrap();
        w.record_part_from_last_tx("main_roof", "build_structure", "parametric_roof");
        crate::ops::op_build_structure(
            &mut w,
            &json!({
                "kind": "tree", "x": 14, "y": 65, "z": 10, "species": "oak", "height": 9, "seed": 11
            }),
        )
        .unwrap();
        crate::ops::op_build_structure(&mut w, &json!({
            "kind": "tree", "x": -14, "y": 65, "z": -8, "species": "birch", "height": 8, "seed": 22
        })).unwrap();

        let enc_dbg = crate::enclosure::run_enclosure_audit(&w, &json!({})).unwrap();
        let rep = run_craft_audit(&w, &json!({})).unwrap();
        assert_eq!(
            rep["metrics"]["floating_clusters"].as_u64().unwrap_or(999),
            0,
            "README quickstart must produce 0 floating clusters: {}",
            rep
        );
        assert_eq!(
            rep["verdict"], "PASS",
            "README quickstart must PASS audit_craft (enc={}): {}",
            enc_dbg, rep
        );
        assert_eq!(rep["export_allowed"], true);
        WeakLedger::new()
            .enforce_export_gate(&w, "readme_quickstart", &json!({}))
            .expect("Weak export gate MUST allow export when audit_craft returns PASS");
    }

    #[test]
    fn test_liveliness_anti_spam_penalizes_chaotic_stair_slab_noise() {
        // Build a chaotic high-entropy pile of isolated mismatched stairs/slabs & random unrelated blocks
        let mut w = test_world();
        let grass = w.palette.get_or_insert("grass_block");
        for x in -12..=12 {
            for z in -12..=12 {
                w.set_id(x, 63, z, grass);
            }
        }
        let spam_palette = [
            "oak_stairs[facing=north]",
            "nether_brick_slab[type=top]",
            "prismarine_stairs[facing=east]",
            "purpur_slab[type=bottom]",
            "red_sandstone_stairs[facing=south]",
            "copper_block",
            "emerald_block",
            "end_stone_brick_slab[type=top]",
            "quartz_stairs[facing=west]",
            "blackstone_slab[type=bottom]",
            "magenta_glazed_terracotta",
        ];
        let ids: Vec<u16> = spam_palette
            .iter()
            .map(|s| w.palette.get_or_insert(s))
            .collect();
        for y in 64i32..=71 {
            for x in -5i32..=5 {
                for z in -5i32..=5 {
                    if x.abs() == 5 || z.abs() == 5 || y == 71 {
                        let idx = ((x * 7 + y * 13 + z * 19).rem_euclid(ids.len() as i32)) as usize;
                        w.set_id(x, y, z, ids[idx]);
                    }
                }
            }
        }
        let rep = run_craft_audit(&w, &json!({})).unwrap();
        let penalty = rep["metrics"]["liveliness_spam_penalty"]
            .as_i64()
            .unwrap_or(0);
        let chaotic_pct = rep["metrics"]["chaotic_subblock_pct"]
            .as_f64()
            .unwrap_or(0.0);
        let cont_pct = rep["metrics"]["material_continuity_pct"]
            .as_f64()
            .unwrap_or(100.0);
        assert!(
            penalty >= 20,
            "Chaotic multi-material isolated stair/slab spam must incur heavy liveliness penalty (got penalty={}, chaotic={}, cont={}): {}",
            penalty,
            chaotic_pct,
            cont_pct,
            rep
        );
        let codes: Vec<&str> = rep["defects"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|d| d["code"].as_str())
            .collect();
        assert!(
            codes.contains(&"CHAOTIC_FRAGMENT_SPAM"),
            "Must emit CHAOTIC_FRAGMENT_SPAM defect: {:?}",
            codes
        );
    }

    #[test]
    fn test_audit_mountain_isolation_and_advisory_non_blocking_gate() {
        // 1. Audit 4.1-A: Mountain world (>300k blocks of alpine_peaks) + 17x11x18 hall on plateau.
        //    `audit_craft` WITHOUT explicit bounds MUST scope to the hall (NEVER the whole mountain!)
        //    and MUST score accurately BOTH with auto-bounds AND explicit tight bounds!
        let mut w = test_world();
        let _ = crate::ops::op_sculpt_terrain(
            &mut w,
            &json!({
                "cx": 0, "cz": 0, "rx": 64, "rz": 64, "profile": "alpine_peaks",
                "base_y": 64, "peak_height": 58, "center_plaza_r": 20, "center_plaza_y": 96
            }),
        );
        assert!(
            w.arch_edit_bounds.is_none(),
            "sculpt_terrain must NOT pollute arch_edit_bounds"
        );
        let sy = w.surface_y(0, 0, None);
        crate::ops::op_build_structure(
            &mut w,
            &json!({
                "kind": "hall_box", "detail_level": "high",
                "cx": 0, "y": sy, "cz": 0, "w": 17, "h": 11, "d": 18,
                "wall": "terracotta", "trim": "spruce_planks", "foundation": "deepslate_bricks",
                "porch_side": "south", "jetty": true
            }),
        )
        .unwrap();
        w.record_part_from_last_tx("hilltop_hall", "build_structure", "hall_box");
        crate::ops::op_build_structure(
            &mut w,
            &json!({
                "kind": "parametric_roof", "cx": 0, "y": sy + 11, "cz": 0,
                "w": 19, "d": 20, "h": 7, "block": "deepslate_tiles", "profile": "concave"
            }),
        )
        .unwrap();
        w.record_part_from_last_tx("hilltop_roof", "build_structure", "parametric_roof");
        let _ = crate::ops_geom::op_replace_blocks(
            &mut w,
            &json!({
                "from": "terracotta",
                "to_palette": ["terracotta", "packed_mud", "brown_terracotta", "bricks"],
                "gradient_mode": "baked_ao", "only_exposed": true, "exclude_gravity": true,
                "bounds": [-20, sy, -20, 20, sy + 24, 20]
            }),
        );
        let _ = crate::resolve::resolve_world_v1010(
            &mut w,
            &crate::resolve::ResolveOpts {
                bounds: None,
                auto_stairs: true,
                auto_waterlog: true,
                auto_leaves: true,
                auto_seal_roof: true,
                auto_seal_seams: true,
                seal_block: "spruce_planks",
            },
        );
        let _ = op_inspect_region(
            &mut w,
            &json!({ "mode": "audit_floating", "auto_remove_max_size": 12 }),
        );

        // Auto-scoped audit (no explicit bounds)
        let rep_auto = run_craft_audit(&w, &json!({})).unwrap();
        let rep_auto_bench = run_craft_audit_for_bench(&w, &json!({})).unwrap();
        assert_eq!(rep_auto["audit_scope"], "arch_edit_bounds");
        let b = rep_auto["bounds"].as_array().unwrap();
        let span_x = b[3].as_i64().unwrap() - b[0].as_i64().unwrap();
        let span_z = b[5].as_i64().unwrap() - b[2].as_i64().unwrap();
        assert!(
            span_x <= 34 && span_z <= 34,
            "Mountain must NEVER be swallowed into building bounds: {:?}",
            b
        );
        assert_ne!(rep_auto["metrics"]["dominant_arch_block"], "andesite");
        assert_ne!(rep_auto["metrics"]["dominant_arch_block"], "stone");
        assert!(
            rep_auto_bench["structural_score"].as_f64().unwrap_or(0.0) >= 60.0,
            "Mountain-sited hall offline structural_score must stay >=60: {}",
            rep_auto_bench
        );

        // Explicit tight bounds audit must keep offline structural_score >= 60!
        let tight = json!([
            b[0].as_i64().unwrap(),
            sy,
            b[2].as_i64().unwrap(),
            b[3].as_i64().unwrap(),
            sy + 19,
            b[5].as_i64().unwrap()
        ]);
        let rep_tight_bench = run_craft_audit_for_bench(&w, &json!({ "bounds": tight })).unwrap();
        assert!(
            rep_tight_bench["structural_score"].as_f64().unwrap_or(0.0) >= 60.0,
            "Narrowing bounds to the hall itself must keep strong structural_score: {}",
            rep_tight_bench
        );

        // 2. Audit 4.1-B: Clean pavilion with 0 trees (`NO_BOTANICAL_LANDSCAPE` advisory only) MUST pass export gate!
        assert_eq!(
            rep_auto["metrics"]["foliage_blocks"].as_u64().unwrap_or(99),
            0
        );
        let adv_codes: Vec<&str> = rep_auto["advisories"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|d| d["code"].as_str())
            .collect();
        assert!(
            adv_codes.contains(&"NO_BOTANICAL_LANDSCAPE"),
            "0-tree build should report advisory: {:?}",
            adv_codes
        );
        assert_eq!(
            rep_auto["blocking_defects"].as_array().unwrap().len(),
            0,
            "Zero blocking defects expected: {}",
            rep_auto
        );
        assert_eq!(
            rep_auto["verdict"], "PASS",
            "Clean A/B build without trees must PASS: {}",
            rep_auto
        );
        assert_eq!(rep_auto["export_allowed"], true);
        let ledger = WeakLedger::new();
        ledger
            .enforce_export_gate(&w, "mountain_no_trees", &json!({}))
            .expect("Weak export gate MUST allow export when only non-blocking advisories exist");

        // 3. Default audit disables numeric scores & letter grades cleanly; offline bench uses structural_score
        assert_eq!(rep_auto["scoring_model"], "structural_gate_only");
        assert_eq!(
            rep_auto_bench["scoring_model"],
            "structural_gate_plus_bench_regression"
        );
        assert!(
            rep_auto["scoring_note"]
                .as_str()
                .unwrap_or("")
                .contains("defect budget")
        );
        assert!(rep_auto.get("craft_score").is_none());
        assert!(rep_auto.get("craft_grade").is_none());
        assert!(rep_auto.get("quality_score").is_none());
        assert!(rep_auto.get("structural_score").is_none());
        assert!(rep_auto_bench.get("craft_grade").is_none());
        assert!(
            !serde_json::to_string(&weak_tools_manifest())
                .unwrap()
                .contains("OBJECTIVE CRAFT GATE")
        );
        assert!(!weak_server_instructions().contains("objective"));

        // 4. Audit 4.5: Bounded WeakLedger LRU eviction cap <= 64 worlds (scoped per AppState!)
        for i in 0..80 {
            ledger.mark_stage(&w, &format!("lru_weak_world_{}", i), "S1_site_ground");
        }
        assert!(
            ledger.world_count() <= MAX_WEAK_LEDGER_WORLDS,
            "WeakLedger must cap worlds at <=64"
        );
        ledger.clear_world("lru_weak_world_79");
    }

    #[test]
    fn test_mandatory_named_parts_blank_wall_and_material_noise_gates() {
        // 1. Unnamed monolithic build (`parts_count == 0`) MUST fail with blocking `NO_NAMED_PARTS`
        let mut w = test_world();
        let _ = crate::ops::op_sculpt_terrain(
            &mut w,
            &json!({ "cx": 0, "cz": 0, "rx": 20, "rz": 20, "profile": "flat", "base_y": 63 }),
        );
        crate::ops::op_build_structure(
            &mut w,
            &json!({
                "kind": "hall_box", "cx": 0, "y": 64, "cz": 0,
                "w": 13, "h": 9, "d": 11, "wall": "stone_bricks", "trim": "deepslate_bricks",
                "door_side": "south", "arch_door": "semicircle", "detail_level": "high"
            }),
        )
        .unwrap();
        let rep_unnamed = run_craft_audit(&w, &json!({})).unwrap();
        assert_eq!(rep_unnamed["verdict"], "FAIL");
        assert_eq!(rep_unnamed["export_allowed"], false);
        assert_eq!(rep_unnamed["parts_count"], json!(0));
        let blk_unnamed: Vec<&str> = rep_unnamed["blocking_defects"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|d| d["code"].as_str())
            .collect();
        assert!(
            blk_unnamed.contains(&"NO_NAMED_PARTS"),
            "Unnamed build must fail with NO_NAMED_PARTS: {:?}",
            blk_unnamed
        );

        // 2. External schematic imports (`.litematic`/`.schem`/`.mca`) are exempted from `NO_NAMED_PARTS`
        w.imported_from_external_schematic = true;
        let rep_ext = run_craft_audit(&w, &json!({})).unwrap();
        let blk_ext: Vec<&str> = rep_ext["blocking_defects"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|d| d["code"].as_str())
            .collect();
        assert!(
            !blk_ext.contains(&"NO_NAMED_PARTS"),
            "External schematic imports must not false-fail NO_NAMED_PARTS: {:?}",
            blk_ext
        );

        // 3. Registering a named architectural part clears `NO_NAMED_PARTS` for native builds
        w.imported_from_external_schematic = false;
        w.record_part_from_last_tx("main_hall", "build_structure", "hall_box");
        let rep_named = run_craft_audit(&w, &json!({})).unwrap();
        let blk_named: Vec<&str> = rep_named["blocking_defects"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|d| d["code"].as_str())
            .collect();
        assert!(
            !blk_named.contains(&"NO_NAMED_PARTS"),
            "Named architectural part must clear NO_NAMED_PARTS: {:?}",
            blk_named
        );
        assert_eq!(rep_named["arch_parts_count"], json!(1));

        // 4. Flat blank wall slab + 24-material random confetti noise MUST block both
        //    `FLAT_BLANK_WALL_PANEL` and `LOCAL_MATERIAL_NOISE`!
        let mut w_noise = test_world();
        let grass = w_noise.palette.get_or_insert("grass_block");
        for x in -14..=14 {
            for z in -14..=14 {
                w_noise.set_id(x, 63, z, grass);
            }
        }
        let confetti_blocks = [
            "stone_bricks",
            "cracked_stone_bricks",
            "mossy_stone_bricks",
            "chiseled_stone_bricks",
            "andesite",
            "polished_andesite",
            "diorite",
            "polished_diorite",
            "granite",
            "polished_granite",
            "cobblestone",
            "mossy_cobblestone",
            "deepslate_bricks",
            "deepslate_tiles",
            "polished_deepslate",
            "cobbled_deepslate",
            "tuff",
            "tuff_bricks",
            "bricks",
            "mud_bricks",
            "sandstone",
            "smooth_sandstone",
            "cut_sandstone",
            "calcite",
        ];
        let ids: Vec<u16> = confetti_blocks
            .iter()
            .map(|b| w_noise.palette.get_or_insert(b))
            .collect();
        w_noise.begin_tx("blank_confetti_box", false);
        for x in 0..=14 {
            for z in 0..=14 {
                for y in 64..=72 {
                    if x == 0 || x == 14 || z == 0 || z == 14 || y == 64 || y == 72 {
                        let idx = ((x * 7 + y * 13 + z * 5) as usize) % ids.len();
                        w_noise.set_id(x, y, z, ids[idx]);
                    }
                }
            }
        }
        w_noise.commit_tx();
        w_noise.record_part_from_last_tx("noisy_box", "fill_box", "box");
        let rep_noise = run_craft_audit(&w_noise, &json!({})).unwrap();
        let blk_noise: Vec<&str> = rep_noise["blocking_defects"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|d| d["code"].as_str())
            .collect();
        assert!(
            blk_noise.contains(&"FLAT_BLANK_WALL_PANEL"),
            "Large blank flat wall panels must be blocking defects: {:?}",
            blk_noise
        );
        assert!(
            blk_noise.contains(&"LOCAL_MATERIAL_NOISE"),
            "24-material random confetti with low continuity must be blocking LOCAL_MATERIAL_NOISE: {:?}",
            blk_noise
        );
    }

    #[test]
    fn test_default_audit_disables_scores_grades_ignores_include_score_and_emits_defect_budget() {
        let mut w = test_world();
        let _ = crate::ops::op_sculpt_terrain(
            &mut w,
            &json!({ "cx": 0, "cz": 0, "rx": 18, "rz": 18, "profile": "flat", "base_y": 63 }),
        );
        crate::ops::op_build_structure(
            &mut w,
            &json!({
                "kind": "hall_box", "cx": 0, "y": 64, "cz": 0,
                "w": 13, "h": 9, "d": 11, "wall": "stone_bricks", "trim": "deepslate_bricks",
                "door_side": "south", "arch_door": "semicircle", "detail_level": "high"
            }),
        )
        .unwrap();
        w.record_part_from_last_tx("main_hall", "build_structure", "hall_box");

        // Patch 1: Even if a caller/agent tries to sneak `include_score: true` into MCP args,
        // `run_craft_audit_with_options(..., false)` MUST ignore it and omit all score/grade fields!
        let rep =
            run_craft_audit_with_options(&w, &json!({ "include_score": true }), false).unwrap();
        for forbidden in [
            "craft_score",
            "craft_grade",
            "quality_score",
            "gate_score",
            "structural_score",
            "positive_axes",
        ] {
            assert!(
                rep.get(forbidden).is_none(),
                "Default MCP audit_craft must NEVER emit '{}': {}",
                forbidden,
                rep
            );
        }
        let all_codes: Vec<&str> = rep["defects"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|d| d["code"].as_str())
            .collect();
        assert!(
            !all_codes.contains(&"LOW_ARCHITECTURAL_QUALITY"),
            "Score-threshold gate LOW_ARCHITECTURAL_QUALITY must be removed: {:?}",
            all_codes
        );
        let summary = rep["defect_budget"]["summary"].as_str().unwrap_or("");
        assert!(
            summary.starts_with("结构：")
                && summary.contains("项阻断")
                && summary.contains("项建议"),
            "Expected Chinese defect_budget summary, got: {}",
            rep["defect_budget"]
        );

        // Patch 1 schema check: MCP tool manifest MUST NOT expose `include_score`, `craft_score`, or `craft_grade`
        let manifest_str = serde_json::to_string(&crate::mcp::tools_manifest()).unwrap();
        assert!(
            !manifest_str.contains("include_score"),
            "MCP manifest must NOT expose include_score"
        );
        assert!(
            !manifest_str.contains("craft_score") && !manifest_str.contains("craft_grade"),
            "MCP manifest must NOT mention craft_score or craft_grade"
        );

        // Patch 2: Offline bench mode emits `structural_score` (and still ZERO letter grade `craft_grade`)
        let bench_rep = run_craft_audit_for_bench(&w, &json!({})).unwrap();
        assert!(bench_rep["structural_score"].is_number());
        assert!(bench_rep.get("craft_score").is_none());
        assert!(bench_rep.get("craft_grade").is_none());
    }
}
