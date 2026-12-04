//! Ouranos v1.2.0 — Universal Weak-Model Compatibility Mode (`?profile=weak` / `?profile=flash` / `?profile=lite`),
//! Deterministic Craft Quality Gate (`audit_craft`), and Server-Side 6-Stage Architectural Coach.
//!
//! Zero impact on Flagship models connecting to default `/mcp` (all 49 tools, zero coach noise, zero export gates).
//! When weak/fast models (DeepSeek-Flash, Qwen-Flash, Gemini Flash-Lite, GLM, Llama, etc.) connect via
//! `?profile=weak` (or server `--profile weak`):
//!   1. Curated 12-tool compact manifest (~90% smaller schema than 49-tool manifest) using canonical `ouranos_*` names.
//!   2. Smart high-detail defaults on `hall_box`, `cyl_tower`, `courtyard_wall`, `roof_spire`, `interior_structure`.
//!   3. Stateful 6-stage `WeakCraftLedger` (S1 Site -> S2 Massing/Roof -> S3 3D Facade Relief ->
//!      S4 Weathering/AO -> S5 Botanical/Lighting/Interior -> S6 Zero-Defect Craft Gate) piggybacking
//!      one exact copy-pasteable `next_required_call` pre-filled with the live world's real `bounds`.
//!   4. Hard delivery gate on `ouranos_export_world` until all 6 stages & numerical craft thresholds pass
//!      (prevents flat grey prison boxes, detached floating caps, and barren cobblestone deserts!).

use crate::enclosure::run_enclosure_audit;
use crate::ops_geom::op_inspect_region;
use crate::palette::BlockShape;
use crate::world::World;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpProfile {
    Full,
    Weak,
}

static DEFAULT_PROFILE: AtomicU8 = AtomicU8::new(0); // 0 = Full, 1 = Weak

pub fn set_default_profile(p: McpProfile) {
    DEFAULT_PROFILE.store(if p == McpProfile::Weak { 1 } else { 0 }, Ordering::Relaxed);
}

pub fn default_profile() -> McpProfile {
    if DEFAULT_PROFILE.load(Ordering::Relaxed) == 1 {
        McpProfile::Weak
    } else {
        McpProfile::Full
    }
}

impl McpProfile {
    pub fn parse(raw: Option<&str>) -> Option<Self> {
        let s = raw?.trim().to_ascii_lowercase();
        match s.as_str() {
            "" => None,
            "weak" | "flash" | "lite" | "guided" | "coach" | "weak_ver" => Some(Self::Weak),
            "full" | "pro" | "flagship" | "default" => Some(Self::Full),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Weak => "weak",
        }
    }
}

pub fn weak_server_instructions() -> &'static str {
    concat!(
        "Ouranos v",
        env!("CARGO_PKG_VERSION"),
        " Weak-Model Guided Mode (`?profile=weak`): 12 curated high-craft Minecraft Java tools with a mandatory 6-Stage Craft Pipeline enforced by the server. ",
        "RULES: (1) NEVER build main walls/keeps/towers out of plain `ouranos_fill_box` — ALWAYS use `ouranos_build_structure` (`hall_box`, `cyl_tower`, `courtyard_wall`, `cga_facade`, `east_asian_roof`, `parametric_roof`, `roof_spire`, `roof_hip`, `interior_structure`, `tree`, `garden_path`, `garden_rock`, `waterfall`, `garden_bridge`), which automatically compiles 3D buttresses, recessed framed windows, machicolations, and warm lighting in Weak Mode! ",
        "(2) Follow `_weak_coach.next_required_call` appended to every response until all 6 stages pass: S1 Site/Ground -> S2 Massing/Roof -> S3 3D Facade Relief -> S4 Material Weathering (`ouranos_replace_blocks(preset='stone_weathering'|'courtyard_dress'|'plaster_weathering')`) -> S5 Trees/Lighting/Interior -> S6 `ouranos_resolve_world` + `ouranos_inspect_region(mode='audit_craft')` == PASS. ",
        "(3) `ouranos_export_world` is gated until `audit_craft` reaches `PASS` (0 floating blocks, 0 roof leaks, real 3D relief & weathering)."
    )
}

/// Curated 12-tool ultra-compact Weak-Model manifest (~9 KB vs 88 KB = ~90% smaller!)
/// Uses exact canonical `ouranos_*` tool names so every call dispatches cleanly through Ouranos core.
pub fn weak_tools_manifest() -> Value {
    json!([
        {
            "name": "ouranos_new_world",
            "description": "Create or reset a world (MC 1.21.11 default). Call first to start clean.",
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
            "name": "ouranos_sculpt_terrain",
            "description": "Stage S1: Sculpt terrain, hills, flat courtyard plaza, or water base (profiles: hill | flat | alpine_peaks | archipelago | canyon_mesa). Pass center_plaza_r & center_plaza_y to flatten a build pad.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "cx": { "type": "integer", "default": 0 },
                    "cz": { "type": "integer", "default": 0 },
                    "rx": { "type": "integer", "default": 48 },
                    "rz": { "type": "integer", "default": 48 },
                    "profile": { "type": "string", "default": "hill" },
                    "base_y": { "type": "integer", "default": 64 },
                    "water_y": { "type": "integer", "default": 60 },
                    "peak_height": { "type": "integer", "default": 24 },
                    "center_plaza_r": { "type": "number", "default": 24 },
                    "center_plaza_y": { "type": "integer", "default": 64 }
                }
            }
        },
        {
            "name": "ouranos_build_structure",
            "description": "Stage S2/S3/S5 PRIMARY BUILDER (Weak Mode auto-enables 3D sculpted relief, buttresses, framed recessed windows, machicolations & interior furnishing!). Kinds: hall_box (w,h,d,floors,style='medieval'|'classic',wall,trim,foundation,crenellated), cyl_tower (r,h,wall,trim,ribs), courtyard_wall (w,d,h,gate_side,crenellated), roof_spire (r,h,roof), roof_hip (w,d,roof), roof_gable (w,d,roof), east_asian_roof (rx,rz,roof_style='xieshan'|'cuanjian',era_profile), parametric_roof, cga_facade, interior_structure (bounds,furnish=true,room_type='main_hall'|'teahouse'|'library'|'bedroom'|'tavern'), tree (x,y,z,species='bonsai_pine'|'willow'|'cherry'|'maple'|'ginkgo'|'alpine_spruce'|'oak'|'cypress',h), garden_rock (x,y,z,style='taihu'|'mossy_boulder'), waterfall, garden_path (points:[[x,z],...],width,style='flagstone'|'stepping_stones'), garden_bridge, plinth, arch_bridge.",
            "inputSchema": {
                "type": "object",
                "required": ["kind"],
                "properties": {
                    "world_id": { "type": "string" },
                    "kind": { "type": "string" },
                    "cx": { "type": "integer" },
                    "y": {},
                    "cz": { "type": "integer" },
                    "x": { "type": "integer" },
                    "z": { "type": "integer" },
                    "w": { "type": "integer" },
                    "h": { "type": "integer" },
                    "d": { "type": "integer" },
                    "r": { "type": "number" },
                    "style": { "type": "string" },
                    "species": { "type": "string" },
                    "wall": { "type": "string" },
                    "trim": { "type": "string" },
                    "roof": { "type": "string" },
                    "foundation": { "type": "string" },
                    "bounds": { "type": "array", "items": { "type": "integer" } },
                    "points": { "type": "array" }
                },
                "additionalProperties": true
            }
        },
        {
            "name": "ouranos_replace_blocks",
            "description": "Stage S4 MATERIAL WEATHERING & COURTYARD DRESSING (mandatory to eliminate flat monotone walls/grounds!). One-call presets: preset='stone_weathering' (clumped mossy/cracked/deepslate + baked AO), preset='courtyard_dress' (breaks up flat cobble/stone ground into flagstone+moss+gravel), preset='plaster_weathering', preset='timber_weathering'. Or custom from + to_palette + gradient_mode='baked_ao'|'macro_tripartite'.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "preset": { "type": "string", "enum": ["stone_weathering", "courtyard_dress", "plaster_weathering", "timber_weathering"] },
                    "bounds": { "type": "array", "items": { "type": "integer" }, "description": "[x0,y0,z0,x1,y1,z1]" },
                    "from": {},
                    "to": { "type": "string" },
                    "to_palette": { "type": "array" },
                    "gradient_mode": { "type": "string" },
                    "only_exposed": { "type": "boolean", "default": true }
                }
            }
        },
        {
            "name": "ouranos_fill_box",
            "description": "Fill or carve (block='air') a box using integer corners x0,y0,z0,x1,y1,z1 + block. Use for foundations/carving ONLY — NEVER build main building exteriors as plain boxes (use ouranos_build_structure instead!).",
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
            "name": "ouranos_set_blocks",
            "description": "Place exact detail blocks [{x,y,z,block}] (lanterns, banners, doors, stairs, iron_bars, flower_pots) or ASCII layers.",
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
                    "layers": { "type": "array" }
                }
            }
        },
        {
            "name": "ouranos_template",
            "description": "Search & place 357+ curated architectural micro-details (banners, windows, streetlamps, battlements, fountains, furniture) or copy/paste sub-structures. Actions: search_details (query,style), place_detail (id,x,y,z,rotate_y), copy, paste.",
            "inputSchema": {
                "type": "object",
                "required": ["action"],
                "properties": {
                    "world_id": { "type": "string" },
                    "action": { "type": "string", "enum": ["search_details", "place_detail", "copy", "paste", "list"] },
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
            "name": "ouranos_resolve_world",
            "description": "Stage S6 AUTO-FIX: Auto-connects all stairs/walls/fences/panes, persists leaves, seals roof pinholes & wall-ceiling seams, and removes small floating debris.",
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
            "name": "ouranos_inspect_region",
            "description": "Stage S6 DETERMINISTIC CRAFT GATE: Call mode='audit_craft' (default in Weak Mode) to score 0..100 across floating blocks, enclosure leaks, 3D facade relief, material weathering, ground monotony, lighting & greenery, with exact next_tool_calls to fix every defect! Also supports audit_floating (auto_remove_max_size=12), audit_enclosure, audit_interior, palette_stats.",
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
            "name": "ouranos_capture_camera",
            "description": "Inspect rendered PNGs (auto-deduplicated when world unchanged!). Presets: turnaround (2x2 overview), auto (hero 3/4), closeups (2x2 facade details), top. Quality: standard | vanilla | cinematic.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "preset": { "type": "string", "default": "turnaround" },
                    "quality": { "type": "string", "enum": ["standard", "vanilla", "cinematic"], "default": "standard" },
                    "time_of_day": { "type": "string", "default": "day" },
                    "bounds": { "type": "array", "items": { "type": "integer" } },
                    "width": { "type": "integer", "default": 960 },
                    "height": { "type": "integer", "default": 540 },
                    "force_render": { "type": "boolean", "default": false }
                }
            }
        },
        {
            "name": "ouranos_export_world",
            "description": "Export finished build (formats: litematic | mca | schem | glb | html | blueprint_html). In Weak Mode, blocked until all 6 craft stages & audit_craft PASS!",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "format": { "type": "string", "enum": ["litematic", "world", "mca", "schem", "glb", "html", "blueprint_html"], "default": "litematic" },
                    "name": { "type": "string" },
                    "mc_version": { "type": "string", "default": "1.21.11" },
                    "bypass_craft_gate": { "type": "boolean", "default": false }
                }
            }
        },
        {
            "name": "ouranos_undo",
            "description": "Undo the last build transaction cleanly.",
            "inputSchema": {
                "type": "object",
                "properties": { "world_id": { "type": "string" } }
            }
        }
    ])
}

/// Apply smart high-craft defaults ONLY when running in Weak Mode (`McpProfile::Weak`),
/// upgrading bare primitives (`hall_box`, `cyl_tower`, `courtyard_wall`, `roof_spire`, `interior_structure`)
/// automatically into 3D-sculpted, furnished, watertight architectural assemblies!
pub fn augment_weak_args(tool: &str, args: &Value) -> Value {
    let mut out = args.clone();
    let Some(obj) = out.as_object_mut() else {
        return out;
    };
    match tool {
        "ouranos_build_structure" => {
            let kind = obj
                .get("kind")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            if matches!(kind.as_str(), "hall_box" | "cyl_tower" | "courtyard_wall" | "roof_spire") {
                obj.entry("detail_level").or_insert_with(|| json!("high"));
            }
            if kind == "interior_structure" {
                obj.entry("furnish").or_insert_with(|| json!(true));
            }
            if kind == "east_asian_roof" || kind == "cruciform_xieshan" {
                obj.entry("watertight").or_insert_with(|| json!(true));
            }
        }
        "ouranos_inspect_region" => {
            obj.entry("mode").or_insert_with(|| json!("audit_craft"));
        }
        "ouranos_resolve_world" => {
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
            "glowstone" | "shroomlight" | "end_rod" | "jack_o_lantern" | "beacon" | "redstone_lamp" | "copper_bulb" | "candle"
        )
        || bn.ends_with("_candle")
}

/// Estimate the true surface ground elevation `ground_y` by sampling a 16x16 grid across the world
/// for natural terrain surfaces (`grass_block`, `sand`, `dirt`, `snow_block`, etc.) OR a flat
/// courtyard floor plane (`cobblestone`, `stone`), cleanly ignoring tapered underground terrain skirts!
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
    // Check for a flat man-made ground slab (e.g. cobblestone desert covering >=35% at the lowest surface Y)
    if all_top_ys.len() >= 16 {
        let min_top = *all_top_ys.iter().min().unwrap_or(&qy0);
        let max_top = *all_top_ys.iter().max().unwrap_or(&qy0);
        let mut freq: HashMap<i32, usize> = HashMap::new();
        for &y in &all_top_ys {
            *freq.entry(y).or_insert(0) += 1;
        }
        if let Some((&mode_y, &cnt)) = freq.iter().max_by_key(|(_, c)| *c) {
            if cnt * 100 >= all_top_ys.len() * 35 && mode_y <= min_top + 3 && mode_y + 2 < max_top {
                return mode_y;
            }
        }
    }
    qy0 - 1
}

/// Deterministic Architectural Craft Quality Gate (`ouranos_inspect_region(mode="audit_craft")`).
/// Catches flat grey prison boxes, detached floating caps, unweathered monotone stone,
/// barren cobblestone deserts, roof leaks, missing lighting, and missing greenery!
pub fn run_craft_audit(world: &World, args: &Value) -> Result<Value, String> {
    let q = crate::text_vision::resolve_query_bounds(world, args)?;
    let [qx0, qy0, qz0, qx1, qy1, qz1] = q;

    let info = world.info();
    if info.non_air_blocks == 0 {
        return Ok(json!({
            "mode": "audit_craft",
            "verdict": "FAIL",
            "craft_score": 0,
            "craft_grade": "D",
            "export_allowed": false,
            "defects": [{
                "code": "EMPTY_WORLD",
                "severity": "fail",
                "message": "World is empty (0 non-air blocks)."
            }],
            "next_tool_calls": [{
                "tool": "ouranos_sculpt_terrain",
                "args": { "cx": 0, "cz": 0, "rx": 44, "rz": 44, "profile": "hill", "base_y": 64, "center_plaza_r": 22, "center_plaza_y": 64 }
            }]
        }));
    }

    let span_x = (qx1 - qx0 + 1).max(1);
    let span_z = (qz1 - qz0 + 1).max(1);
    let stride = if span_x.max(span_z) > 160 { 2 } else { 1 };

    let mut arch_counts: HashMap<String, usize> = HashMap::new();
    let mut ground_counts: HashMap<String, usize> = HashMap::new();
    let mut arch_total = 0usize;
    let mut ground_total = 0usize;
    let mut light_sources = 0usize;
    let mut foliage_blocks = 0usize;
    let mut arch_min = [i32::MAX; 3];
    let mut arch_max = [i32::MIN; 3];

    // Relief metrics on exposed exterior wall faces (y >= ground_y + 2)
    let mut facade_cells = 0usize;
    let mut sculpted_facade_cells = 0usize;

    // 0. Estimate true surface ground Y (ignores underground terrain strata & tapered cliff skirts!)
    let ground_y = estimate_ground_y(world, q);

    // Helper: verify air cell (ax, ay, az) is EXTERIOR (not inside a hollow room!)
    let is_exterior_air = |ax: i32, ay: i32, az: i32, dx: i32, dz: i32| -> bool {
        // Check open sky within 1..3 steps outward along normal (dx, dz)
        for step in 0..=2 {
            let sx = ax + dx * step;
            let sz = az + dz * step;
            if sx < qx0 || sx > qx1 || sz < qz0 || sz > qz1 {
                return true;
            }
            if step > 0 && world.get_id(sx, ay, sz) != 0 {
                break;
            }
            let mut blocked_above = false;
            for yy in (ay + 1)..=qy1 {
                let bid = world.get_id(sx, yy, sz);
                if bid != 0 && !is_foliage_or_nature(world.palette.vis(bid).base_name.as_str()) {
                    blocked_above = true;
                    break;
                }
            }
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
            for y in qy0..=qy1 {
                let id = world.get_id(x, y, z);
                if id == 0 {
                    continue;
                }
                top_y = y;
                top_id = id;
                // Ignore underground terrain strata & ground plane (y <= ground_y) for architectural counts!
                if y <= ground_y {
                    continue;
                }
                let vis = world.palette.vis(id);
                let bn = vis.base_name.as_str();
                if is_light_block(bn) {
                    light_sources += 1;
                }
                if is_foliage_or_nature(bn) {
                    foliage_blocks += 1;
                    continue;
                }
                if is_terrain_base(bn) {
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
                arch_total += 1;
                *arch_counts.entry(bn.to_string()).or_insert(0) += 1;
                arch_min[0] = arch_min[0].min(x);
                arch_min[1] = arch_min[1].min(y);
                arch_min[2] = arch_min[2].min(z);
                arch_max[0] = arch_max[0].max(x);
                arch_max[1] = arch_max[1].max(y);
                arch_max[2] = arch_max[2].max(z);

                // Vertical EXTERIOR facade relief check (above base plinth y >= ground_y + 2)
                if y >= ground_y + 2 {
                    let mut ext_face = false;
                    let mut depth_variation = vis.shape != BlockShape::FullCube || vis.transparent;
                    for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        if world.get_id(x + dx, y, z + dz) == 0 && is_exterior_air(x + dx, y, z + dz, dx, dz) {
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
                            if flush_pos != 0 && flush_pos != id && world.palette.vis(flush_pos).shape != BlockShape::FullCube {
                                depth_variation = true;
                            }
                            if flush_neg != 0 && flush_neg != id && world.palette.vis(flush_neg).shape != BlockShape::FullCube {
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
        [arch_min[0], arch_min[1], arch_min[2], arch_max[0], arch_max[1], arch_max[2]]
    } else {
        q
    };
    let building_h = (eff_bounds[4] - eff_bounds[1] + 1).max(0);

    // 1. Floating audit (catches detached chimney caps / stray blocks!)
    let mut snap_fl = world.clone_for_studio(false);
    let fl = op_inspect_region(
        &mut snap_fl,
        &json!({ "mode": "audit_floating", "bounds": q, "auto_remove_max_size": 0 }),
    )
    .map(|(v, _)| v)
    .unwrap_or_else(|_| json!({}));
    let floating_clusters = fl.get("floating_clusters").and_then(|v| v.as_u64()).unwrap_or(0);
    let floating_voxels = fl.get("floating_voxels").and_then(|v| v.as_u64()).unwrap_or(0);
    let max_floating_cluster = fl
        .get("clusters")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.iter().filter_map(|c| c.get("size").and_then(|s| s.as_u64())).max())
        .unwrap_or(0);
    let sample_float_pos = fl
        .get("clusters")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .and_then(|c| c.get("bbox"))
        .cloned();

    // 2. Enclosure leak audit (already botanical-tree safe, scoped to above-ground architecture!)
    let enc_bounds = [eff_bounds[0], ground_y.max(eff_bounds[1] - 1), eff_bounds[2], eff_bounds[3], eff_bounds[4], eff_bounds[5]];
    let enc = run_enclosure_audit(world, &json!({ "bounds": enc_bounds })).unwrap_or_else(|_| json!({}));
    let roof_pinholes = enc.get("roof_pinhole_leaks").and_then(|v| v.as_u64()).unwrap_or(0);
    let wall_seams = enc.get("wall_ceiling_seams").and_then(|v| v.as_u64()).unwrap_or(0);
    let enclosure_score = enc.get("enclosure_score").and_then(|v| v.as_i64()).unwrap_or(100);

    // 3. Relief & Material Diversity Metrics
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
        && matches!(dom_ground_block.as_str(), "cobblestone" | "stone" | "stone_bricks" | "gravel" | "andesite");

    let surface_diversity_score = ((1.0 - dominant_arch_ratio).clamp(0.0, 0.75) / 0.55 * 70.0
        + (unique_arch_blocks.min(12) as f64 / 12.0) * 30.0)
        .round()
        .clamp(0.0, 100.0) as i64;

    // 4. Score, Defects & Copy-Pasteable `next_tool_calls`
    let mut score: i64 = 100;
    let mut defects: Vec<Value> = Vec::new();
    let mut next_calls: Vec<Value> = Vec::new();
    let mut hard_fail = false;

    if floating_clusters > 0 {
        score -= (22 + (floating_clusters as i64) * 5).min(40);
        if max_floating_cluster > 16 {
            hard_fail = true;
        }
        defects.push(json!({
            "code": "FLOATING_BLOCKS",
            "severity": if max_floating_cluster > 16 { "fail" } else { "fixable" },
            "count": floating_clusters,
            "voxels": floating_voxels,
            "sample_bbox": sample_float_pos,
            "message": format!("Found {} detached floating cluster(s) ({} voxels) — e.g. disconnected chimney/tower cap or stray blocks!", floating_clusters, floating_voxels)
        }));
        if max_floating_cluster <= 16 {
            next_calls.push(json!({
                "tool": "ouranos_inspect_region",
                "args": { "mode": "audit_floating", "bounds": q, "auto_remove_max_size": 16 }
            }));
        } else {
            next_calls.push(json!({
                "tool": "ouranos_fill_box",
                "args": {
                    "note": "Connect or remove the large floating mass at sample_bbox before export",
                    "sample_bbox": sample_float_pos
                }
            }));
        }
    }

    // Ignore tiny decorative overhang/crenellation notches (<=4 pinholes & <=2 seams) when enclosure_score >= 82!
    if (roof_pinholes > 0 || wall_seams > 0) && !(enclosure_score >= 82 && roof_pinholes <= 4 && wall_seams <= 2) {
        score -= 14;
        defects.push(json!({
            "code": "ENCLOSURE_LEAKS",
            "severity": "fixable",
            "roof_pinholes": roof_pinholes,
            "wall_ceiling_seams": wall_seams,
            "message": format!("Found {} roof pinhole(s) and {} wall-ceiling seam(s).", roof_pinholes, wall_seams)
        }));
        next_calls.push(json!({
            "tool": "ouranos_resolve_world",
            "args": { "bounds": eff_bounds, "auto_seal_roof": true, "auto_seal_seams": true }
        }));
    }

    if facade_cells >= 40 && facade_relief_score < 26 {
        score -= 26;
        hard_fail = true;
        let cx = (eff_bounds[0] + eff_bounds[3]) / 2;
        let cz = (eff_bounds[2] + eff_bounds[5]) / 2;
        defects.push(json!({
            "code": "FLAT_MONOLITHIC_WALL",
            "severity": "fail",
            "facade_relief_score": facade_relief_score,
            "message": format!("Exterior walls are too flat (3D relief = {}% < 26%). Add projecting buttresses, recessed framed windows, belt courses, or rebuild main keeps via ouranos_build_structure(kind='hall_box', detail_level='high') / cga_facade.", facade_relief_score)
        }));
        next_calls.push(json!({
            "tool": "ouranos_build_structure",
            "args": {
                "kind": "hall_box",
                "detail_level": "high",
                "style": "medieval",
                "cx": cx,
                "y": eff_bounds[1],
                "cz": cz,
                "w": (eff_bounds[3] - eff_bounds[0] + 1).clamp(11, 23),
                "h": building_h.clamp(10, 20),
                "d": (eff_bounds[5] - eff_bounds[2] + 1).clamp(11, 21),
                "wall": "stone_bricks",
                "trim": "polished_andesite",
                "foundation": "deepslate_bricks",
                "crenellated": true
            }
        }));
    }

    if arch_total >= 80 && dominant_arch_ratio > 0.68 {
        score -= 18;
        let preset_guess = if dom_arch_block.contains("white") || dom_arch_block.contains("calcite") || dom_arch_block.contains("quartz") {
            "plaster_weathering"
        } else if dom_arch_block.contains("planks") || dom_arch_block.contains("log") {
            "timber_weathering"
        } else {
            "stone_weathering"
        };
        defects.push(json!({
            "code": "MONOTONE_WALL_NO_WEATHERING",
            "severity": "fixable",
            "dominant_block": dom_arch_block,
            "dominant_ratio_pct": (dominant_arch_ratio * 100.0).round(),
            "message": format!("Single block '{}' dominates {:.0}% of exposed architecture (>68%). Run weathering + baked-AO gradient pass!", dom_arch_block, dominant_arch_ratio * 100.0)
        }));
        next_calls.push(json!({
            "tool": "ouranos_replace_blocks",
            "args": { "preset": preset_guess, "bounds": eff_bounds }
        }));
    }

    if ground_is_monotone_stone {
        score -= 12;
        defects.push(json!({
            "code": "MONOTONE_BARE_GROUND",
            "severity": "fixable",
            "dominant_ground_block": dom_ground_block,
            "dominant_ground_pct": (dominant_ground_ratio * 100.0).round(),
            "message": format!("Courtyard/ground is {:.0}% flat '{}' desert. Break it up with courtyard_dress + garden_path!", dominant_ground_ratio * 100.0, dom_ground_block)
        }));
        next_calls.push(json!({
            "tool": "ouranos_replace_blocks",
            "args": { "preset": "courtyard_dress", "bounds": [q[0], ground_y, q[2], q[3], ground_y + 2, q[5]] }
        }));
    }

    if light_sources < 4 {
        score -= 10;
        let cx = (eff_bounds[0] + eff_bounds[3]) / 2;
        let cz = eff_bounds[5] + 2;
        defects.push(json!({
            "code": "INSUFFICIENT_LIGHTING",
            "severity": "fixable",
            "light_sources": light_sources,
            "message": format!("Only {} light source(s) found (<4). Add warm lanterns at entrances, battlements & courtyard lamps.", light_sources)
        }));
        next_calls.push(json!({
            "tool": "ouranos_set_blocks",
            "args": {
                "blocks": [
                    { "x": cx - 3, "y": eff_bounds[1] + 2, "z": cz, "block": "lantern" },
                    { "x": cx + 3, "y": eff_bounds[1] + 2, "z": cz, "block": "lantern" },
                    { "x": cx - 3, "y": eff_bounds[1] + 2, "z": eff_bounds[2] - 2, "block": "lantern" },
                    { "x": cx + 3, "y": eff_bounds[1] + 2, "z": eff_bounds[2] - 2, "block": "lantern" }
                ]
            }
        }));
    }

    if foliage_blocks < 16 {
        score -= 10;
        let tx = eff_bounds[3] + 5;
        let tz = eff_bounds[5] + 3;
        defects.push(json!({
            "code": "NO_BOTANICAL_LANDSCAPE",
            "severity": "fixable",
            "foliage_blocks": foliage_blocks,
            "message": format!("Only {} foliage/greenery block(s) found (<16). Plant at least 1-2 custom botanical trees & moss/garden paths around the structure.", foliage_blocks)
        }));
        next_calls.push(json!({
            "tool": "ouranos_build_structure",
            "args": { "kind": "tree", "species": "oak", "x": tx, "y": ground_y + 1, "z": tz, "h": 11 }
        }));
    }

    score = score.clamp(0, 100);
    let grade = match score {
        90..=100 => "S",
        78..=89 => "A",
        65..=77 => "B",
        50..=64 => "C",
        _ => "D",
    };
    let verdict = if hard_fail {
        "FAIL"
    } else if defects.is_empty() {
        "PASS"
    } else {
        "FIXABLE"
    };

    Ok(json!({
        "mode": "audit_craft",
        "verdict": verdict,
        "export_allowed": verdict == "PASS",
        "craft_score": score,
        "craft_grade": grade,
        "bounds": eff_bounds,
        "metrics": {
            "non_air_blocks": info.non_air_blocks,
            "floating_clusters": floating_clusters,
            "floating_voxels": floating_voxels,
            "enclosure_score": enclosure_score,
            "roof_pinholes": roof_pinholes,
            "wall_ceiling_seams": wall_seams,
            "facade_relief_score": facade_relief_score,
            "surface_diversity_score": surface_diversity_score,
            "dominant_arch_block": dom_arch_block,
            "dominant_arch_pct": (dominant_arch_ratio * 100.0).round(),
            "unique_arch_blocks": unique_arch_blocks,
            "dominant_ground_block": dom_ground_block,
            "dominant_ground_pct": (dominant_ground_ratio * 100.0).round(),
            "light_sources": light_sources,
            "foliage_blocks": foliage_blocks
        },
        "defects": defects,
        "next_tool_calls": next_calls
    }))
}

// ============================================================================
// Server-Side 6-Stage Weak-Model Coach (`WeakCraftLedger`)
// ============================================================================

#[derive(Default, Clone)]
struct WeakWorldLedger {
    world_uid: u64,
    stages_triggered: HashSet<&'static str>,
    structure_calls: usize,
    last_craft_verdict: Option<String>,
    last_craft_revision: u64,
}

static WEAK_LEDGER: OnceLock<Mutex<HashMap<String, WeakWorldLedger>>> = OnceLock::new();

const ALL_STAGES: [&str; 6] = [
    "S1_site_ground",
    "S2_massing_roof",
    "S3_facade_relief",
    "S4_weathering_ao",
    "S5_landscape_life",
    "S6_craft_gate",
];

/// Record completed craft stages from each tool call in Weak Mode (`McpProfile::Weak`).
pub fn record_weak_progress(world: &World, world_id: &str, tool: &str, args: &Value, res: &Value) {
    let lock = WEAK_LEDGER.get_or_init(|| Mutex::new(HashMap::new()));
    let Ok(mut map) = lock.lock() else {
        return;
    };
    let entry = map.entry(world_id.to_string()).or_insert_with(|| WeakWorldLedger {
        world_uid: world.uid,
        ..Default::default()
    });
    if entry.world_uid != world.uid || tool == "ouranos_new_world" {
        *entry = WeakWorldLedger {
            world_uid: world.uid,
            ..Default::default()
        };
    }

    match tool {
        "ouranos_sculpt_terrain" | "ouranos_erode_terrain" | "ouranos_terrain_brush" => {
            entry.stages_triggered.insert("S1_site_ground");
        }
        "ouranos_build_structure" => {
            let kind = args
                .get("kind")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            entry.structure_calls += 1;
            match kind.as_str() {
                "garden_path" | "site_grounding" | "plinth" => {
                    entry.stages_triggered.insert("S1_site_ground");
                }
                "hall_box" | "cyl_tower" | "courtyard_wall" => {
                    entry.stages_triggered.insert("S2_massing_roof");
                    // In Weak Mode, augment_weak_args auto-sets detail_level="high" -> real 3D relief!
                    if !args.get("detail_level").and_then(|v| v.as_str()).map(|s| s.eq_ignore_ascii_case("plain")).unwrap_or(false) {
                        entry.stages_triggered.insert("S3_facade_relief");
                    }
                }
                "cga_facade" | "morphogen_spec" => {
                    entry.stages_triggered.insert("S2_massing_roof");
                    entry.stages_triggered.insert("S3_facade_relief");
                }
                "roof_gable" | "roof_hip" | "roof_spire" | "roof_dome" | "roof_pagoda"
                | "east_asian_roof" | "cruciform_xieshan" | "parametric_roof" | "multi_wing_roof"
                | "macro_massing" => {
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
        "ouranos_template" => {
            let act = args.get("action").and_then(|v| v.as_str()).unwrap_or("");
            if matches!(act, "place_detail" | "paste" | "snap" | "scatter") {
                entry.stages_triggered.insert("S3_facade_relief");
            }
        }
        "ouranos_replace_blocks" => {
            let preset = args.get("preset").and_then(|v| v.as_str()).unwrap_or("");
            if preset.contains("courtyard") || preset.contains("ground") {
                entry.stages_triggered.insert("S1_site_ground");
            }
            entry.stages_triggered.insert("S4_weathering_ao");
        }
        "ouranos_scatter_forest" => {
            entry.stages_triggered.insert("S5_landscape_life");
        }
        "ouranos_inspect_region" => {
            let mode = args.get("mode").and_then(|v| v.as_str()).unwrap_or("audit_craft");
            if mode == "audit_craft" {
                if let Some(txt) = res
                    .get("content")
                    .and_then(|c| c.as_array())
                    .and_then(|a| a.first())
                    .and_then(|i| i.get("text"))
                    .and_then(|t| t.as_str())
                {
                    if let Ok(j) = serde_json::from_str::<Value>(txt) {
                        if let Some(v) = j.get("verdict").and_then(|x| x.as_str()) {
                            entry.last_craft_verdict = Some(v.to_string());
                            entry.last_craft_revision = world.revision;
                            if v == "PASS" {
                                entry.stages_triggered.insert("S6_craft_gate");
                            }
                        }
                    }
                }
            }
        }
        _ => {}
    }
}

/// Build the compact `_weak_coach` guidance payload showing 6-stage progress and the exact
/// next required tool call pre-filled with the live world's actual bounding box!
pub fn build_weak_coach_hint(world: &World, world_id: &str) -> Value {
    let lock = WEAK_LEDGER.get_or_init(|| Mutex::new(HashMap::new()));
    let ledger = lock
        .lock()
        .ok()
        .and_then(|m| m.get(world_id).cloned())
        .unwrap_or_default();

    let mut completed: Vec<&'static str> = Vec::new();
    let mut missing: Vec<&'static str> = Vec::new();
    for st in ALL_STAGES {
        let done = if st == "S6_craft_gate" {
            ledger.last_craft_verdict.as_deref() == Some("PASS") && ledger.last_craft_revision == world.revision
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
        .occupied_bounds()
        .unwrap_or([-16, 64, -16, 16, 80, 16]);
    let gy_est = estimate_ground_y(world, raw_b);
    let b = [raw_b[0], (gy_est + 1).max(raw_b[1]), raw_b[2], raw_b[3], raw_b[4].max(gy_est + 2), raw_b[5]];
    let cx = (b[0] + b[3]) / 2;
    let cz = (b[2] + b[5]) / 2;
    let gy = b[1];

    let next_call = match missing.first().copied() {
        Some("S1_site_ground") => json!({
            "stage": "S1_site_ground",
            "why": "Establish site terrain or dress courtyard ground (no flat monotone desert!).",
            "tool": "ouranos_sculpt_terrain",
            "args": { "world_id": world_id, "cx": cx, "cz": cz, "rx": 48, "rz": 48, "profile": "hill", "base_y": 64, "center_plaza_r": 24, "center_plaza_y": 64 }
        }),
        Some("S2_massing_roof") => json!({
            "stage": "S2_massing_roof",
            "why": "Build multi-height main architecture + roof via ouranos_build_structure (auto 3D sculpted in Weak Mode!).",
            "tool": "ouranos_build_structure",
            "args": { "world_id": world_id, "kind": "hall_box", "style": "medieval", "cx": cx, "y": gy, "cz": cz, "w": 17, "h": 14, "d": 15, "wall": "stone_bricks", "trim": "polished_andesite", "foundation": "deepslate_bricks", "crenellated": true }
        }),
        Some("S3_facade_relief") => json!({
            "stage": "S3_facade_relief",
            "why": "Add real 3D facade relief (buttresses, recessed framed windows, turrets, or micro-details).",
            "tool": "ouranos_build_structure",
            "args": { "world_id": world_id, "kind": "cyl_tower", "cx": b[3] + 2, "y": gy, "cz": b[5] + 2, "r": 4.5, "h": 18, "wall": "stone_bricks", "trim": "polished_andesite" }
        }),
        Some("S4_weathering_ao") => json!({
            "stage": "S4_weathering_ao",
            "why": "Break up uniform walls with organic clumped weathering & baked-AO shading.",
            "tool": "ouranos_replace_blocks",
            "args": { "world_id": world_id, "preset": "stone_weathering", "bounds": b }
        }),
        Some("S5_landscape_life") => json!({
            "stage": "S5_landscape_life",
            "why": "Add custom botanical trees, garden path & warm lighting/interior life around the build.",
            "tool": "ouranos_build_structure",
            "args": { "world_id": world_id, "kind": "tree", "species": "oak", "x": b[3] + 5, "y": gy, "z": b[5] + 4, "h": 11 }
        }),
        Some("S6_craft_gate") => json!({
            "stage": "S6_craft_gate",
            "why": "Run resolve_world + audit_craft to verify 0 floating blocks, 0 leaks, relief & weathering before export.",
            "tool": "ouranos_inspect_region",
            "args": { "world_id": world_id, "mode": "audit_craft", "bounds": b }
        }),
        _ => json!({
            "stage": "COMPLETE",
            "why": "All 6 architectural craft stages verified PASS! Ready to capture cinematic showcase or export.",
            "tool": "ouranos_capture_camera",
            "args": { "world_id": world_id, "preset": "turnaround", "quality": "cinematic" }
        }),
    };

    json!({
        "profile": "weak",
        "progress": format!("{}/6", completed.len()),
        "completed": completed,
        "missing": missing,
        "live_bounds": b,
        "next_required_call": next_call
    })
}

/// Piggyback `_weak_coach` cleanly onto a JSON text tool response (ONLY called under `McpProfile::Weak`!).
pub fn attach_weak_coach(world: &World, world_id: &str, res: &mut Value) {
    let coach = build_weak_coach_hint(world, world_id);
    if let Some(arr) = res.get_mut("content").and_then(|v| v.as_array_mut()) {
        for item in arr.iter_mut() {
            if item.get("type").and_then(|t| t.as_str()) == Some("text") {
                if let Some(txt) = item.get("text").and_then(|t| t.as_str()) {
                    if let Ok(mut parsed) = serde_json::from_str::<Value>(txt) {
                        if let Some(obj) = parsed.as_object_mut() {
                            obj.insert("_weak_coach".to_string(), coach);
                            item["text"] = Value::String(serde_json::to_string_pretty(&parsed).unwrap_or_default());
                            return;
                        }
                    }
                }
            }
        }
        arr.push(json!({
            "type": "text",
            "text": serde_json::to_string_pretty(&json!({ "_weak_coach": coach })).unwrap_or_default()
        }));
    }
}

/// Hard delivery gate on `ouranos_export_world` when running under `McpProfile::Weak`.
/// Returns `Ok(())` when all 6 stages & numerical craft metrics pass (or `bypass_craft_gate: true`),
/// otherwise returns a crisp actionable `INCOMPLETE_CRAFT` payload telling the weak model exactly what to fix!
pub fn enforce_weak_export_gate(world: &World, world_id: &str, args: &Value) -> Result<(), Value> {
    if args.get("bypass_craft_gate").and_then(|v| v.as_bool()).unwrap_or(false) {
        return Ok(());
    }
    let audit = run_craft_audit(world, &json!({})).unwrap_or_else(|e| json!({ "verdict": "FAIL", "error": e }));
    let verdict = audit.get("verdict").and_then(|v| v.as_str()).unwrap_or("FAIL");
    let coach = build_weak_coach_hint(world, world_id);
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

    if verdict == "PASS" && missing_stages.is_empty() {
        return Ok(());
    }

    Err(json!({
        "content": [{
            "type": "text",
            "text": serde_json::to_string_pretty(&json!({
                "ok": false,
                "blocked_by": "WEAK_MODE_CRAFT_GATE",
                "verdict": "INCOMPLETE_CRAFT",
                "world_id": world_id,
                "message": "Export blocked in Weak Mode (`?profile=weak`) until all architectural craft stages & numerical checks pass (0 floating blocks, real 3D relief, material weathering, lighting & landscape). Execute the calls below, then re-run `ouranos_inspect_region(mode='audit_craft')`.",
                "missing_stages": missing_stages,
                "craft_audit": audit,
                "_weak_coach": coach
            })).unwrap_or_default()
        }]
    }))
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
        // 1. Weak manifest is 12 tools & ~90% smaller than full 49-tool manifest
        let wm = weak_tools_manifest();
        let arr = wm.as_array().unwrap();
        assert_eq!(arr.len(), 12);
        let raw_len = serde_json::to_string(&wm).unwrap().len();
        assert!(raw_len < 12_000, "Weak manifest should stay ultra-compact (<12KB), got {}", raw_len);

        // 2. Reproduce the exact DeepSeek-flash "flat grey prison box + floating cap + cobble desert"!
        let mut w = test_world();
        let cobble = w.palette.get_or_insert("cobblestone");
        let sb = w.palette.get_or_insert("stone_bricks");
        let deep = w.palette.get_or_insert("deepslate_bricks");
        for x in -16..=16 {
            for z in -16..=16 {
                w.set_id(x, 63, z, cobble);
            }
        }
        // Flat 1-block hollow cube keep with 1x2 holes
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
        // Detached floating chimney hat (1-block air gap at y=83!)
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
        assert_eq!(rep["verdict"], "FAIL", "Flat grey box + floating cap must FAIL craft gate: {}", rep);
        assert_eq!(rep["export_allowed"], false);
        let codes: Vec<&str> = rep["defects"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|d| d["code"].as_str())
            .collect();
        assert!(codes.contains(&"FLOATING_BLOCKS"), "Must catch floating chimney cap: {:?}", codes);
        assert!(codes.contains(&"FLAT_MONOLITHIC_WALL"), "Must catch flat grey prison wall: {:?}", codes);
        assert!(codes.contains(&"MONOTONE_WALL_NO_WEATHERING"), "Must catch monotone stone_bricks: {:?}", codes);
        assert!(codes.contains(&"MONOTONE_BARE_GROUND"), "Must catch monotone cobblestone desert: {:?}", codes);
        assert!(codes.contains(&"INSUFFICIENT_LIGHTING"), "Must catch 0 lanterns: {:?}", codes);
        assert!(codes.contains(&"NO_BOTANICAL_LANDSCAPE"), "Must catch 0 trees/greenery: {:?}", codes);
    }

    #[test]
    fn test_v120_sculpted_medieval_castle_passes_audit_craft() {
        let mut w = test_world();
        let grass = w.palette.get_or_insert("grass_block");
        for x in -24..=24 {
            for z in -24..=24 {
                w.set_id(x, 63, z, grass);
            }
        }
        // Build sculpted keep + corner tower + spire + weathering + courtyard dress + oak tree!
        let _ = crate::ops::op_build_structure(&mut w, &json!({
            "kind": "hall_box", "detail_level": "high", "style": "medieval",
            "cx": 0, "y": 64, "cz": 0, "w": 15, "h": 13, "d": 13,
            "wall": "stone_bricks", "trim": "polished_andesite", "foundation": "deepslate_bricks",
            "crenellated": true
        }));
        let _ = crate::ops::op_build_structure(&mut w, &json!({
            "kind": "cyl_tower", "detail_level": "high",
            "cx": 10, "y": 64, "cz": -8, "r": 4.2, "h": 16,
            "wall": "stone_bricks", "trim": "polished_andesite"
        }));
        let _ = crate::ops::op_build_structure(&mut w, &json!({
            "kind": "roof_spire", "detail_level": "high",
            "cx": 10, "y": 80, "cz": -8, "r": 5.0, "h": 10, "roof": "deepslate_tiles"
        }));
        let _ = crate::ops_geom::op_replace_blocks(&mut w, &json!({
            "preset": "stone_weathering", "bounds": [-14, 64, -15, 16, 92, 14]
        }));
        let _ = crate::botanical::build_custom_tree_with_report(&mut w, &json!({
            "x": -15, "y": 64, "z": 12, "species": "oak", "h": 11, "seed": 77
        }));
        let _ = crate::resolve::resolve_world_v1010(&mut w, None, true, true, true, true, true, "spruce_planks");
        let _ = op_inspect_region(&mut w, &json!({ "mode": "audit_floating", "auto_remove_max_size": 12 }));

        let rep = run_craft_audit(&w, &json!({})).unwrap();
        assert_eq!(rep["verdict"], "PASS", "Sculpted weathered castle + tree must PASS audit_craft: {}", rep);
        assert_eq!(rep["export_allowed"], true);
        assert!(rep["craft_score"].as_i64().unwrap() >= 90);
    }
}
