use crate::export_mca::{
    export_legacy_schematic, export_litematic_with_version, export_schem_v3, export_world_mc12111,
    patch_world_mc_inplace,
};
use crate::import_world::{apply_ovox_bytes, import_world_or_schem, ImportOptions};
use crate::mapart::{build_mapart_in_world, MapArtConfig};
use crate::mc_version::{normalize_mod_loader, McVersion};
use crate::ops;
use crate::ops_geom;
use crate::projects::{now_unix, sanitize_world_id};
use crate::raycast::render_camera_png;
use crate::resolve::resolve_world;
use crate::server::{broadcast_workflow_dirty, notify_library_updated, AppState, WsEvent};
use crate::world::World;
use base64::Engine;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn tools_manifest() -> Value {
    json!([
        {
            "name": "ouranos_list_worlds",
            "description": "List all active parallel workflow worlds & saved snapshots on disk (multiple MCP clients, CLIs, harnesses or subagents can collaborate simultaneously).",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "ouranos_world_info",
            "description": "Inspect live Ouranos unlimited-size MC 1.20.1 / 1.21.1 / 1.21.11 world stats (bounds, chunk count, non-air blocks, unique biomes, custom block entities, display entities, user 3D spatial annotations count, undo RAM MB, active region locks, GPU status, Artismix URL).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string", "description": "Optional parallel workflow ID (defaults to active workflow)" }
                }
            }
        },
        {
            "name": "ouranos_new_world",
            "description": "Create or reset a workflow world with custom vertical height limits and target Minecraft version (`1.20.1` | `1.21.1` | `1.21.11`, defaults to `1.21.11` when omitted!) + optional `mod_loader` (`vanilla` | `fabric` | `neoforge` | `forge`). Automatically adapts vanilla block compatibility to the selected MC version!",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "name": { "type": "string" },
                    "mc_version": { "type": "string", "enum": ["1.20.1", "1.21.1", "1.21.11", "26.3"], "default": "1.21.11", "description": "Target Minecraft Java version (default 1.21.11 when player does not specify; 26.3 uses DataVersion 5023 + Litematica v7 + 26.x layout)" },
                    "mod_loader": { "type": "string", "enum": ["vanilla", "fabric", "neoforge", "forge"], "default": "vanilla" },
                    "min_y": { "type": "integer", "default": -64 },
                    "max_y": { "type": "integer", "default": 1023 },
                    "activate": { "type": "boolean", "default": true }
                }
            }
        },
        {
            "name": "ouranos_save_world",
            "description": "Persist the current workflow world losslessly to disk (`projects/<world_id>.ouranos`, OUR3 format with multi-biomes) so builds can be reopened later for iterative refinement.",
            "inputSchema": {
                "type": "object",
                "properties": { "world_id": { "type": "string" } }
            }
        },
        {
            "name": "ouranos_load_world",
            "description": "Reload a previously saved workflow snapshot (OUR2 or OUR3) from disk into live RAM & Artismix.",
            "inputSchema": {
                "type": "object",
                "required": ["world_id"],
                "properties": { "world_id": { "type": "string" } }
            }
        },
        {
            "name": "ouranos_delete_world",
            "description": "Delete a workflow world and its saved snapshot.",
            "inputSchema": {
                "type": "object",
                "required": ["world_id"],
                "properties": { "world_id": { "type": "string" } }
            }
        },
        {
            "name": "ouranos_sculpt_terrain",
            "description": "Real-time GPU/CPU terrain sculpting up to 4096x4096 (rx/rz up to 2048) with automatic multi-biomes, optional physical GPU hydraulic droplet erosion (`erosion_droplets` or profile `eroded_mountains`), customizable rock/soil/snow/sand/scree palettes & 360-degree seamless borders. Neutral profiles: eroded_mountains, alpine_peaks, archipelago, floating_realm, canyon_mesa, hill, flat.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "agent_id": { "type": "string" },
                    "cx": { "type": "integer", "default": 0 },
                    "cz": { "type": "integer", "default": 0 },
                    "rx": { "type": "integer", "default": 160 },
                    "rz": { "type": "integer", "default": 160 },
                    "profile": { "type": "string", "default": "alpine_peaks", "description": "eroded_mountains | alpine_peaks | archipelago | floating_realm | canyon_mesa | hill | flat" },
                    "base_y": { "type": "integer", "default": 64 },
                    "water_y": { "type": "integer", "default": 62 },
                    "peak_height": { "type": "integer", "default": 110 },
                    "snow_y": { "type": "integer" },
                    "center_plaza_r": { "type": "number", "default": 0 },
                    "center_plaza_y": { "type": "integer", "default": 68 },
                    "erosion_droplets": { "type": "integer", "description": "Optional GPU hydraulic erosion droplet count (e.g. 40000..250000; auto-enabled for eroded_mountains)" },
                    "erosion_strength": { "type": "number", "default": 1.0 },
                    "top": { "type": "string", "description": "Surface block (default grass_block)" },
                    "sub": { "type": "string", "description": "Sub-surface block (default dirt)" },
                    "rock": { "type": "string", "description": "Deep rock block (default stone)" },
                    "cliff": { "type": "string", "description": "Steep cliff block (default andesite)" },
                    "scree": { "type": "string", "description": "Alluvial scree block (default gravel)" },
                    "snow": { "type": "string", "description": "High-altitude cap block (default snow_block)" },
                    "sand": { "type": "string", "description": "Shore/seabed block (default sand)" },
                    "seed": { "type": "integer", "default": 2026 }
                }
            }
        },
        {
            "name": "ouranos_erode_terrain",
            "description": "Run physical particle GPU/CPU hydraulic droplet erosion over ANY existing terrain region to carve realistic mountain gullies, valleys, ridges, and alluvial scree fans while repainting exposed rock strata & gravel deposits.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "agent_id": { "type": "string" },
                    "cx": { "type": "integer", "default": 0 },
                    "cz": { "type": "integer", "default": 0 },
                    "rx": { "type": "integer", "default": 96 },
                    "rz": { "type": "integer" },
                    "droplets": { "type": "integer", "description": "Number of simulated water droplets (200..500000)" },
                    "strength": { "type": "number", "default": 1.0 },
                    "water_y": { "type": "integer", "default": 62 },
                    "snow_y": { "type": "integer", "default": 180 },
                    "repaint_strata": { "type": "boolean", "default": true },
                    "rock": { "type": "string", "default": "stone" },
                    "cliff": { "type": "string", "default": "andesite" },
                    "scree": { "type": "string", "default": "gravel" },
                    "seed": { "type": "integer", "default": 2026 }
                }
            }
        },
        {
            "name": "ouranos_terrain_brush",
            "description": "Non-destructive terrain sculpting & strata/biome painting brush over any circular area: raise, lower, smooth, erode (hydraulic gullies), ridge, flatten, paint_strata (anti-zebra-stripe rock strata), paint_snow + optional `biome` painting.",
            "inputSchema": {
                "type": "object",
                "required": ["mode", "cx", "cz"],
                "properties": {
                    "world_id": { "type": "string" },
                    "agent_id": { "type": "string" },
                    "mode": { "type": "string", "description": "raise | lower | smooth | erode | ridge | flatten | paint_strata | paint_snow" },
                    "cx": { "type": "integer" },
                    "cz": { "type": "integer" },
                    "radius": { "type": "integer", "default": 32 },
                    "strength": { "type": "number", "default": 10.0 },
                    "target_y": { "type": "integer" },
                    "water_y": { "type": "integer", "default": 62 },
                    "top": { "type": "string" },
                    "sub": { "type": "string" },
                    "rock": { "type": "string" },
                    "cliff": { "type": "string" },
                    "snow": { "type": "string" },
                    "biome": { "type": "string", "description": "Optional MC 1.21.11 biome to paint simultaneously" },
                    "seed": { "type": "integer", "default": 2026 }
                }
            }
        },
        {
            "name": "ouranos_sculpt_curve",
            "description": "Universal 3D parametric spline/arch/ribbon/helix sculptor AND Custom Cross-Section Path Loft / Extrude (`loft_bounds: [x0,y0,z0,x1,y1,z1]` sweeps & tangentially rotates ANY hand-sculpted architectural cross-section along `points` watertight with automatic blockstate orientation!).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "agent_id": { "type": "string" },
                    "curve_type": { "type": "string", "default": "catmull_rom", "description": "bezier | catmull_rom | catenary | helix | polyline" },
                    "points": { "type": "array", "items": { "type": "array", "items": { "type": "number" } }, "description": "Control points [[x,y,z], ...]" },
                    "loft_bounds": { "type": "array", "items": { "type": "integer" }, "description": "Optional [x0,y0,z0,x1,y1,z1] cross-section box to sweep & rotate tangentially along `points` (Path Loft / Extrude)" },
                    "slice_axis": { "type": "string", "default": "auto", "description": "For loft_bounds: auto | x | z" },
                    "repeat_length": { "type": "number", "description": "Optional tiling stride length along curve for loft_bounds" },
                    "auto_resolve": { "type": "boolean", "default": true, "description": "Auto-join stairs/walls/fences along lofted curve" },
                    "cross_section": { "type": "string", "default": "circle", "description": "circle | square | diamond | arch_rib | ribbon" },
                    "r_start": { "type": "number", "default": 2.0 },
                    "r_end": { "type": "number" },
                    "block": { "type": "string" },
                    "palette": { "type": "array", "items": { "type": "string" } },
                    "hollow": { "type": "boolean", "default": false },
                    "wall_thickness": { "type": "number", "default": 1.2 },
                    "sag": { "type": "number", "default": 6.0 },
                    "turns": { "type": "number", "default": 2.0 },
                    "helix_radius": { "type": "number", "default": 12.0 },
                    "helix_height": { "type": "number", "default": 36.0 },
                    "support_pillars_every": { "type": "integer", "default": 0 },
                    "support_block": { "type": "string", "default": "stone_bricks" },
                    "steps": { "type": "integer" }
                }
            }
        },
        {
            "name": "ouranos_build_rotated",
            "description": "Build arbitrary Euler-rotated (`yaw`, `pitch`, `roll` in degrees) watertight oblique architectural structures (22.5°/30°/45°/any angle) with 2x2x2 sub-voxel supersampling, 6-connected diagonal pinhole sealing, and slope slab anti-aliasing! Kinds: box, hollow_box, pitched_hall, gable_roof, arch_wall, cylinder, octahedron, bridge_span, stair_flight, rotate_bounds (rotates any existing `source_bounds` box to any angle!).",
            "inputSchema": {
                "type": "object",
                "required": ["kind", "cx", "cz"],
                "properties": {
                    "world_id": { "type": "string" },
                    "agent_id": { "type": "string" },
                    "kind": { "type": "string", "description": "box | hollow_box | pitched_hall | gable_roof | arch_wall | cylinder | octahedron | bridge_span | stair_flight | rotate_bounds" },
                    "source_bounds": { "type": "array", "items": { "type": "integer" }, "description": "For kind='rotate_bounds': [x0,y0,z0,x1,y1,z1] source structure to rotate watertight" },
                    "move_source": { "type": "boolean", "default": false },
                    "watertight": { "type": "boolean", "default": true, "description": "Enable 2x2x2 supersampling + 6-connected diagonal pinhole sealing" },
                    "anti_alias": { "type": "boolean", "default": true, "description": "Enable slope-matched slab anti-aliasing on angled roofs & stairs" },
                    "cx": { "type": "number" },
                    "y": {},
                    "cz": { "type": "number" },
                    "yaw": { "type": "number", "default": 0 },
                    "pitch": { "type": "number", "default": 0 },
                    "roll": { "type": "number", "default": 0 },
                    "w": { "type": "number", "default": 16 },
                    "h": { "type": "number", "default": 12 },
                    "d": { "type": "number", "default": 14 },
                    "roof_h": { "type": "number", "description": "For pitched_hall: gable roof rise height" },
                    "thickness": { "type": "number", "default": 1.35 },
                    "wall": { "type": "string" },
                    "trim": { "type": "string" },
                    "roof": { "type": "string" },
                    "floor": { "type": "string" },
                    "window": { "type": "string" },
                    "ground_skirt": { "type": "boolean", "default": false }
                }
            }
        },
        {
            "name": "ouranos_template",
            "description": "In-session Voxel Template Studio, Persistent 3D Structure Asset Library (`<root>/library/` with multi-level `tree_path` TOC, `seed_starter_library` 6-style modular seed pack, & `study_library_cluster` One-to-Many Invariant Study), Level-2 Scale-Aware Micro-Detail Tree (357+ curated multi-civilization recipes across 18 branches + seeded `study_cluster` One-to-Many Invariant Induction omitting raw voxels), AND v1.1.2 Zero-Word-Pool Stochastic Prompt Chunk Perturbation + Orthogonal Physical Coordinate Dice (`perturb_prompt` + default-ON inside `study_cluster`, controlled by Artismix intensity slider `0%..100%` or per-call `perturb_prompt=false` for strict literal execution — splits prompt into lossless chunks with probabilistic open before/after slots for the LLM itself to expand AND rolls pure unlocked physical coordinates across terrain relief, compass orientation, 3D massing silhouette, and season/light with ZERO hardcoded style/era vocabulary!). Library actions: `copy` | `paste` | `list` | `delete` | `save` | `import_file` | `search` | `inspect` | `preview` | `snap` | `scatter` | `export_pack` | `import_pack` | `delete_asset` | `seed_starter_library` | `study_library_cluster`. Level-2 & Prompt actions: `perturb_prompt` | `study_cluster` | `search_details` | `preview_details` | `place_detail` | `assemble_detail` | `discover_combos`.",
            "inputSchema": {
                "type": "object",
                "required": ["action"],
                "properties": {
                    "world_id": { "type": "string" },
                    "agent_id": { "type": "string" },
                    "action": { "type": "string", "description": "copy | paste | list | delete | save | import_file | search | inspect | preview | snap | scatter | export_pack | import_pack | delete_asset | seed_starter_library | study_library_cluster | perturb_prompt | study_cluster | search_details | preview_details | place_detail | assemble_detail | discover_combos" },
                    "prompt": { "type": "string", "description": "Original user build prompt for `perturb_prompt` or `study_cluster` (v1.1.2 default-ON zero-word-pool chunk slot perturbation; splits into lossless chunks and opens probabilistic before/after slots for the LLM itself to self-expand while leaving untouched chunks blank)" },
                    "perturb_prompt": { "type": "boolean", "description": "Override server default prompt chunk perturbation (default follows Artismix slider, which starts ON at 45% balanced; pass `false` whenever the user requests strict literal prompt adherence with zero expansion)" },
                    "intensity": { "type": "number", "description": "Optional per-call perturbation intensity override in `0.0..=1.0` (0.0=off, ~0.25=subtle, ~0.45=balanced default, ~0.75=bold, 1.0=wild)" },
                    "leave_blank_prob": { "type": "number", "description": "Optional explicit per-slot leave-blank probability override in `0.0..=1.0`" },
                    "max_slots": { "type": "integer", "description": "Optional max open before/after expansion slots (0..6)" },
                    "id": { "type": "string", "description": "Persistent library asset ID or built-in micro-detail ID" },
                    "name": { "type": "string", "description": "Template or asset display name" },
                    "library": { "type": "boolean", "description": "Force lookup/delete in persistent library" },
                    "category": { "type": "string", "description": "Asset category (e.g. modular, tree, prop, interior, vehicle, structure)" },
                    "tree_path": { "type": "string", "description": "Hierarchical 1..4 level tree path! For search_details/preview_details: '' for root TOC, or e.g. 'east_asian_arch/chinese/dougong', 'east_asian_arch/japanese/torii_shrine', 'roof_spires/dormers_gables', 'desert_byzantine/arches_mashrabiya', 'modern_civic/street_municipal', 'cyber_scifi/neon_signage', 'fantasy_magic/arcane_runes', 'agriculture_craft/mills_windmills', 'terrain_transitions/cliff_supports', 'transport_vehicles/modern_rail_road', 'monuments_ruins/classical_ruins', 'lighting/streetlamp', 'interior/royal_sacred'. For library save/import_file/search/export_pack: multi-level asset tree path (e.g. 'buildings/east_asian/pagodas', 'props_street/lamps')." },
                    "depth": { "type": "integer", "default": 2, "description": "Tree TOC expansion depth (1..4)" },
                    "offset": { "type": "integer", "default": 0, "description": "Pagination offset for search / search_details" },
                    "scale": { "type": "string", "description": "Architectural scale tier: 'micro' (1:1, 1-2 blocks) | 'standard' (1.5:1, 2-4 blocks) | 'grand' (3:1+, 4+ blocks)" },
                    "style": { "type": "string", "description": "Style filter for search_details (bilingual EN/ZH supported: e.g. medieval, victorian, gothic, baroque, neoclassical, chinese, japanese, east_asian, desert, byzantine, steampunk, modern, cyberpunk, scifi, fantasy, viking, cottage, nautical)" },
                    "color": { "type": "string", "description": "Optional color/material hint for assemble_detail or discover_combos (e.g. copper, stone, dark_oak, quartz, gold)" },
                    "slots": { "type": "array", "items": { "type": "string" }, "description": "Optional explicit vertical slots for assemble_detail, e.g. ['base:by_role/structural/column_base', 'shaft:by_shape/slender_linear/thin_rod', 'top:by_role/lighting_heat/hanging_lamp']" },
                    "mode": { "type": "string", "description": "For discover_combos: 'vertical_stack' | 'wall_bracket' | 'hanging_pendant'" },
                    "preview": { "type": "boolean", "default": false, "description": "For study_cluster / study_library_cluster / search_details / assemble_detail / discover_combos: render numbered Contact Sheet PNG alongside JSON analysis" },
                    "induce_invariants": { "type": "boolean", "default": false, "description": "For search_details: attach One-to-Many `cluster_study` (`shared_invariants` + `variation_axes`) across matched specimens" },
                    "voxels": { "type": "array", "description": "For place_detail: optional custom voxel array [{x,y,z,block}] from assemble_detail or discover_combos" },
                    "auto_resolve": { "type": "boolean", "default": false, "description": "For place_detail: auto-resolve wall/fence/pane connections after placing" },
                    "semantic_query": { "type": "string", "description": "Natural-language bilingual (ZH/EN) semantic vector embedding search query (e.g. '哥特尖拱彩绘大窗', '中式重檐斗拱', '赛博霓虹广告塔') — runs 368-dim (96 bilingual concept axes) hybrid architectural vector similarity over 306+ micro-details OR persistent library assets!" },
                    "use_embedding": { "type": "boolean", "default": false, "description": "Force 368-dim bilingual hybrid vector embedding ranking on `query` (also auto-triggers on 0 exact hits!)" },
                    "tags": { "type": "array", "items": { "type": "string" } },
                    "description": { "type": "string" },
                    "query": { "type": "string", "description": "Search keyword for library search/preview, search_details, or target object for assemble_detail" },
                    "ids": { "type": "array", "items": { "type": "string" }, "description": "Asset IDs list for preview/export_pack" },
                    "assets": { "type": "array", "items": { "type": "string" }, "description": "Variant asset IDs for multi-variant scatter" },
                    "path": { "type": "string", "description": "Local file/folder/.zip path for import_file or import_pack" },
                    "pack_name": { "type": "string", "description": "Output name for export_pack .zip" },
                    "bounds": { "type": "array", "items": { "type": "integer" }, "description": "Optional [x0,y0,z0,x1,y1,z1] for save" },
                    "x0": { "type": "integer" }, "y0": { "type": "integer" }, "z0": { "type": "integer" },
                    "x1": { "type": "integer" }, "y1": { "type": "integer" }, "z1": { "type": "integer" },
                    "cx": { "type": "integer" }, "cz": { "type": "integer" }, "rx": { "type": "integer" }, "rz": { "type": "integer" },
                    "x": { "type": "integer" }, "y": { "type": "integer" }, "z": { "type": "integer" },
                    "positions": { "type": "array" },
                    "anchor": { "type": "array", "items": { "type": "integer" }, "description": "Local [ax,ay,az] placement pivot for save" },
                    "facing": { "type": "string", "description": "Asset default facing: north|south|east|west" },
                    "sockets": { "type": "array", "description": "Modular connection sockets [{name, pos:[x,y,z], dir:'north|south|east|west|up|down', kind:'wall'}]" },
                    "target_pos": { "type": "array", "items": { "type": "integer" }, "description": "Target socket world [x,y,z] for snap" },
                    "target_dir": { "type": "string", "description": "Target socket outgoing dir for snap (north|south|east|west|up|down)" },
                    "socket_name": { "type": "string", "description": "Specific socket name on incoming asset for snap" },
                    "socket_kind": { "type": "string", "description": "Socket kind filter for search or snap" },
                    "use_anchor": { "type": "boolean", "default": true },
                    "trim_air": { "type": "boolean", "default": true },
                    "rotate_y": { "type": "integer", "default": 0 },
                    "mirror_x": { "type": "boolean", "default": false },
                    "mirror_z": { "type": "boolean", "default": false },
                    "auto_ground": { "type": "boolean", "default": false, "description": "Mount-aware auto-grounding: snaps floor details to terrain, ceiling details up to solid ceiling, and wall details flush against adjacent solid backing walls!" },
                    "mount": { "type": "string", "enum": ["floor", "ceiling", "wall"], "description": "Mount surface filter for search_details/preview_details OR mount override for place_detail (auto-inferred from recipe when omitted)" },
                    "mc_version": { "type": "string", "enum": ["1.20.1", "1.21.1", "1.21.11", "26.3"], "description": "Optional target MC version override for search_details / preview_details / assemble_detail / discover_combos compatibility reporting & filtering" },
                    "skip_air": { "type": "boolean", "default": true },
                    "palette_remap": { "type": "object", "description": "Material reskin map e.g. {'oak_planks':'spruce_planks','wood:oak':'dark_oak','stone:stone_brick':'deepslate_brick','color:red':'cyan','copper:copper':'oxidized'}" },
                    "foundation_block": { "type": "string", "description": "Optional slope foundation block extended down to terrain under footprint" },
                    "foundation_max_drop": { "type": "integer", "default": 16 },
                    "min_spacing": { "type": "integer", "default": 8 },
                    "count": { "type": "integer", "default": 24 },
                    "random_rotate": { "type": "boolean", "default": true },
                    "random_mirror": { "type": "boolean", "default": false },
                    "max_slope": { "type": "integer", "default": 4 },
                    "exclude_water": { "type": "boolean", "default": true },
                    "allowed_biomes": { "type": "array", "items": { "type": "string" } },
                    "max_size": { "type": "array", "items": { "type": "integer" } },
                    "min_size": { "type": "array", "items": { "type": "integer" } },
                    "vanilla_only": { "type": "boolean", "default": false },
                    "has_sockets": { "type": "boolean", "default": false },
                    "limit": { "type": "integer", "default": 40 },
                    "seed": { "type": "integer", "default": 42 }
                }
            }
        },
        {
            "name": "ouranos_eval_sculpt",
            "description": "Execute a fast sandboxed embedded Rhai voxel sculpting script natively inside Ouranos (up to 4M blocks, atomic Undo/Redo!) — PLUS optional Sub-Voxel Compiler (`subvoxel_scale: 2` for 2×2×2 0.5-block octants or `subvoxel_scale: 4` for 4×4×4 0.25-block micro-grid) that automatically compiles pure high-resolution geometry (arches, cornices, window moldings, capitals, statues, carvings) into legal Minecraft stairs (all 40 facing/half/shape states!), slabs, walls, fences, trapdoors, glass panes, iron/copper chains, and carpets with ZERO manual stair-facing calculations! Built-in API: set(x,y,z,blk), get(x,y,z), fill(x0,y0,z0,x1,y1,z1,blk), sphere(cx,cy,cz,r,blk), hollow_sphere(...), ellipsoid(cx,cy,cz,rx,ry,rz,blk), cylinder(cx,y0,cz,r,h,blk), hollow_cylinder(...), cone(cx,y0,cz,r_bot,r_top,h,blk), hollow_cone(...), line(x0,y0,z0,x1,y1,z1,r,blk), arch(x0,y0,z0,x1,y1,z1,peak_h,r,blk), ground_down(x,y,z,blk,max_drop), surface_y(x,z), set_biome(x,z,biome), noise2/3, fbm2/3, ridged2, hash2, atan2, hypot, hypot3, smoothstep, clamp, lerp, to_int, to_float, log(msg), PI, TAU, SUBVOXEL_SCALE.",
            "inputSchema": {
                "type": "object",
                "required": ["code"],
                "properties": {
                    "world_id": { "type": "string" },
                    "agent_id": { "type": "string" },
                    "label": { "type": "string", "default": "rhai_sculpt" },
                    "code": { "type": "string", "description": "Rhai script source code" },
                    "params": { "type": "object", "description": "Optional variables injected into Rhai scope" },
                    "subvoxel_scale": { "type": "integer", "enum": [1, 2, 4], "default": 1, "description": "1 = standard 1x1x1 blocks; 2 = 2x2x2 octant Sub-Voxel Compiler (0.5-block precision -> auto stairs/slabs/walls/trapdoors!); 4 = 4x4x4 micro-grid Sub-Voxel Compiler (0.25-block precision -> adds thin panes/chains/fences/trapdoors!)" },
                    "origin": { "type": "array", "items": { "type": "integer" }, "description": "For subvoxel_scale=2|4: optional [ox, oy, oz] world block anchor where local sub-voxel (0,0,0) maps (defaults to [0,0,0])" },
                    "merge_existing": { "type": "boolean", "default": true, "description": "For subvoxel_scale=2|4: hydrate existing world blocks before writing/carving so setting 'air' sub-voxels chisels bevels/arches directly into existing walls!" },
                    "allow_stairs": { "type": "boolean", "default": true },
                    "allow_slabs": { "type": "boolean", "default": true },
                    "allow_trapdoors": { "type": "boolean", "default": true },
                    "allow_walls": { "type": "boolean", "default": true },
                    "allow_fences": { "type": "boolean", "default": true },
                    "allow_panes": { "type": "boolean", "default": true },
                    "allow_chains": { "type": "boolean", "default": true },
                    "allow_carpets": { "type": "boolean", "default": true },
                    "auto_resolve": { "type": "boolean", "default": true },
                    "max_operations": { "type": "integer", "default": 5000000 }
                }
            }
        },
        {
            "name": "ouranos_set_biome",
            "description": "Paint real MC 1.21.11 biomes (e.g. cherry_grove, snowy_peaks, basalt_deltas, warm_ocean, taiga, desert, badlands, meadow, river) in a circle or box — exported natively into .mca 4x4x4 biome palettes!",
            "inputSchema": {
                "type": "object",
                "required": ["biome"],
                "properties": {
                    "world_id": { "type": "string" },
                    "biome": { "type": "string" },
                    "shape": { "type": "string", "default": "circle", "description": "circle | box" },
                    "cx": { "type": "integer", "default": 0 },
                    "cz": { "type": "integer", "default": 0 },
                    "radius": { "type": "integer", "default": 64 },
                    "x0": { "type": "integer" }, "x1": { "type": "integer" },
                    "z0": { "type": "integer" }, "z1": { "type": "integer" }
                }
            }
        },
        {
            "name": "ouranos_resolve_world",
            "description": "Run universal Vanilla + Modded Auto-Resolve post-processor + v1.0.10 Watertight Enclosure Sealer: auto-joins stair & modded roof/gutter/carpet corners (inner/outer), connects walls (`none`/`low`/`tall`+`up`), fences, panes, hedges, balconies, railings, pipes, Quark posts, Macaw's bridges/roofs/windows/furniture, Ultramarine railings/tables, 2-block-tall doors, underwater `waterlogged=true`, forces tree leaves `persistent=true`, AND optionally seals steep curved-roof diagonal pinholes (`auto_seal_roof=true`) & thin horizontal wall-ceiling setback slits (`auto_seal_seams=true`)!",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "bounds": { "type": "array", "items": { "type": "integer" }, "description": "Optional [x0,y0,z0,x1,y1,z1]" },
                    "auto_stairs": { "type": "boolean", "default": true },
                    "auto_waterlog": { "type": "boolean", "default": true },
                    "auto_leaves": { "type": "boolean", "default": true },
                    "auto_seal_roof": { "type": "boolean", "default": false, "description": "v1.0.10: Auto-back steep roof stairs/slabs with continuous vertical opaque sheathing (`min_neighbor_y-1..y-1`) to eliminate 100% of ROOF_PINHOLE_LEAK sky pinholes without altering exterior tiles" },
                    "auto_seal_seams": { "type": "boolean", "default": false, "description": "v1.0.10: Auto-seal thin 1-block horizontal wall-to-ceiling setback slits (WALL_CEILING_SEAM)" },
                    "seal_block": { "type": "string", "default": "dark_oak_planks", "description": "Opaque backing block used when auto_seal_roof or auto_seal_seams is true" }
                }
            }
        },
        {
            "name": "ouranos_sky_island",
            "description": "Sculpt an organic multi-lobed fractured floating rock island with customizable surface/rock/cliff blocks, optional waterfall, and optional underside crystals (no automatic buildings stamped on top — design your own architecture on the plateau!).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "agent_id": { "type": "string" },
                    "cx": { "type": "integer", "default": 0 },
                    "cz": { "type": "integer", "default": 0 },
                    "top_y": { "type": "integer", "default": 134 },
                    "rx": { "type": "number", "default": 26 },
                    "rz": { "type": "number", "default": 22 },
                    "depth": { "type": "integer", "default": 42 },
                    "top": { "type": "string", "default": "grass_block" },
                    "top_alt": { "type": "string", "default": "moss_block" },
                    "sub": { "type": "string", "default": "dirt" },
                    "rock": { "type": "string", "default": "stone" },
                    "cliff": { "type": "string", "default": "andesite" },
                    "deep": { "type": "string", "default": "deepslate" },
                    "crystals": { "type": "boolean", "default": false, "description": "Optional glowing crystal underside veins" },
                    "crystal": { "type": "string", "description": "Custom crystal block when crystals=true" },
                    "glow": { "type": "string", "description": "Custom accent light block when crystals=true" },
                    "water_y": { "type": "integer", "default": 62 },
                    "waterfall_dir": { "type": "array", "items": { "type": "integer" } },
                    "seed": { "type": "integer", "default": 701 }
                }
            }
        },
        {
            "name": "ouranos_fill_box",
            "description": "Fill or carve (block='air') an axis-aligned 3D box with any MC 1.21.11 blockstate.",
            "inputSchema": {
                "type": "object",
                "required": ["x0", "y0", "z0", "x1", "y1", "z1", "block"],
                "properties": {
                    "world_id": { "type": "string" },
                    "agent_id": { "type": "string" },
                    "x0": { "type": "integer" }, "y0": { "type": "integer" }, "z0": { "type": "integer" },
                    "x1": { "type": "integer" }, "y1": { "type": "integer" }, "z1": { "type": "integer" },
                    "block": { "type": "string" },
                    "hollow": { "type": "boolean", "default": false },
                    "alt_block": { "type": "string" },
                    "alt_prob": { "type": "number", "default": 0.0 }
                }
            }
        },
        {
            "name": "ouranos_set_blocks",
            "description": "Batch-place exact individual blocks `blocks: [{x, y, z, block}]` AND/OR 2D Layered ASCII Blueprint Matrices (`origin` + `legend` + `layers`) supporting BOTH horizontal floorplans (`plane='xz'`, default) AND vertical elevation facades (`plane='xy'` front/back or `plane='zy'` left/right, rows drawn naturally TOP-to-BOTTOM, layered by depth `dz`/`dx`)! In `layers`, whitespace is ignored for visual alignment, `.` skips existing blocks, and `_` carves `minecraft:air`. NEW: Pass `subvoxel_scale: 2` (0.5-block octants) or `4` (0.25-block micro-grid) to draw high-resolution ASCII facades/arches/moldings and let Ouranos automatically compile every block into exact Minecraft stairs, slabs, walls, trapdoors, fences, panes & chains!",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "agent_id": { "type": "string" },
                    "subvoxel_scale": { "type": "integer", "enum": [1, 2, 4], "default": 1, "description": "1 = standard 1x1x1 blocks; 2 = 2x2x2 octant Sub-Voxel Compiler (each ASCII char = 0.5 blocks -> auto stairs/slabs/walls/trapdoors!); 4 = 4x4x4 0.25-block micro-grid" },
                    "merge_existing": { "type": "boolean", "default": true, "description": "For subvoxel_scale=2|4: hydrate existing blocks before applying/carving `_` sub-voxels" },
                    "allow_stairs": { "type": "boolean", "default": true },
                    "allow_slabs": { "type": "boolean", "default": true },
                    "allow_trapdoors": { "type": "boolean", "default": true },
                    "allow_walls": { "type": "boolean", "default": true },
                    "allow_fences": { "type": "boolean", "default": true },
                    "allow_panes": { "type": "boolean", "default": true },
                    "allow_chains": { "type": "boolean", "default": true },
                    "allow_carpets": { "type": "boolean", "default": true },
                    "origin": { "type": "array", "items": { "type": "integer" }, "description": "[ox, oy, oz] world origin for ASCII `layers` mode (and sub-voxel anchor when subvoxel_scale=2|4)" },
                    "plane": { "type": "string", "default": "xz", "description": "'xz' (horizontal floorplan slices along Y) | 'xy' (vertical front/back elevation slices along Z, top-to-bottom rows!) | 'zy' (vertical left/right elevation slices along X, top-to-bottom rows!)" },
                    "flip_h": { "type": "boolean", "default": false, "description": "Optional horizontal mirror of ASCII columns (useful for opposite elevations)" },
                    "bottom_up": { "type": "boolean", "default": false, "description": "For plane='xy'|'zy': set true if rows[0] is bottom (default false = natural top-to-bottom drawing order)" },
                    "legend": { "type": "object", "description": "1-char map for ASCII `layers` mode, e.g. {\"L\":\"spruce_log\",\"W\":\"calcite\",\"T\":\"spruce_trapdoor[facing=north,open=true]\"}. Built-in: '.'=skip, '_'=air." },
                    "layers": { "type": "array", "description": "Array of slices: for plane='xz' use {y|dy, rows}; for plane='xy' use {z|dz|d, rows}; for plane='zy' use {x|dx|d, rows} (or plain string arrays auto-stepping from origin)" },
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
                    }
                }
            }
        },
        {
            "name": "ouranos_build_structure",
            "description": "General-purpose architectural geometry, Morphogen Declarative Spec Compiler (`morphogen_spec`), Full 18-Technique Hillside Grounding Solver (`site_grounding`), Scale-Proportional Cross-Dynasty Chinese Timber & Watertight Curved Roof Compilers (`east_asian_roof`, `chinese_column_grid`), Macro/Meso Compilers (`cga_facade`, `multi_wing_roof`, `macro_massing`, `urban_parcel_fabric`), `parametric_roof`, `parametric_vault`, Lived-In Semantic Interior Furnishing Compiler (`interior_structure` with `furnish=true`, `room_type`/`story_rooms`: `main_hall`|`teahouse`|`library`|`bedroom`|`tavern`|`workshop`|`auto`), **Custom Botanical Trees & Organic Landscape Solvers (v1.1.4)** (`tree`/`custom_tree` with true anatomical roots/curved full-bark trunks/airy persistent canopies for `bonsai_pine`/`迎客松`, `willow`/`垂柳`, `cherry`, `maple`/`红枫`, `ginkgo`/`银杏`, `alpine_spruce`, `oak`, `birch`, `palm`, `cypress`, `bamboo_grove`/`竹林`, `dead_tree`, `mangrove`, `pale_oak`, `fantasy`; `garden_rock` for `taihu` 太湖石/`layered_cliff`/`mossy_boulder`/`zen_rock`; `waterfall` multi-tier cliff cascade + plunge pool + shoreline reeds/lilies; `garden_path` weathered flagstone/stepping_stones/boardwalk; `garden_bridge` stone_arch/timber_arch/zigzag_bridge 九曲桥), `interior_staircase`, `roof_truss`, plus basic blocks.",
            "inputSchema": {
                "type": "object",
                "required": ["kind"],
                "properties": {
                    "world_id": { "type": "string" },
                    "agent_id": { "type": "string" },
                    "kind": { "type": "string", "description": "morphogen_spec | east_asian_roof | chinese_column_grid | site_grounding | cga_facade | multi_wing_roof | macro_massing | urban_parcel_fabric | parametric_roof | parametric_vault | interior_structure | interior_staircase | roof_truss | tree | custom_tree | garden_rock | waterfall | garden_path | garden_bridge | plinth | hall_box | cyl_tower | roof_gable | roof_hip | roof_pagoda | roof_dome | roof_spire | arch_bridge | colonnade | staircase | courtyard_wall" },
                    "cx": { "type": "integer" }, "y": {}, "cz": { "type": "integer" }
                },
                "additionalProperties": true
            }
        },
        {
            "name": "ouranos_build_blueprint",
            "description": "Batch-execute multiple neutral geometry primitive ops `ops: [{kind: '...', ...}, ...]` in one atomic Undo transaction. For bespoke architectural craftsmanship, prefer `ouranos_eval_sculpt` + `ouranos_set_blocks` + `ouranos_replace_blocks`.",
            "inputSchema": {
                "type": "object",
                "required": ["ops"],
                "properties": {
                    "world_id": { "type": "string" },
                    "agent_id": { "type": "string" },
                    "title": { "type": "string" },
                    "ops": { "type": "array", "items": { "type": "object" } }
                }
            }
        },
        {
            "name": "ouranos_scatter_forest",
            "description": "Scatter true-skeleton botanical trees (curved full-bark trunks, flared roots, airy persistent canopies & optional mossy boulder undergrowth) strictly on valid soil. Supports single species (`bonsai_pine`, `willow`, `cherry`, `maple`, `ginkgo`, `alpine_spruce`, `oak`, `birch`, `dark_oak`, `acacia`, `jungle`, `mangrove`, `pale_oak`, `palm`, `cypress`, `bamboo_grove`, `dead_tree`) AND mixed biome ecosystems (`jiangnan`, `autumn`, `alpine`, `tropical`, `mediterranean`).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "agent_id": { "type": "string" },
                    "cx": { "type": "integer", "default": 0 },
                    "cz": { "type": "integer", "default": 0 },
                    "r_min": { "type": "number", "default": 16 },
                    "r_max": { "type": "number", "default": 140 },
                    "count": { "type": "integer", "default": 60 },
                    "kind": { "type": "string", "default": "oak", "description": "oak | bonsai_pine | willow | cherry | maple | ginkgo | alpine_spruce | birch | dark_oak | acacia | jungle | mangrove | pale_oak | palm | cypress | bamboo_grove | dead_tree | jiangnan | autumn | alpine | tropical | mediterranean" },
                    "undergrowth": { "type": "boolean", "default": true, "description": "Scatter mossy boulders & ferns between trees" },
                    "snow_cap": { "type": "boolean", "default": false, "description": "Add light snow dust on upper foliage boughs" },
                    "leaf_litter": { "type": "boolean", "default": true, "description": "Scatter fallen petals/autumn leaves/moss under canopy drip lines" },
                    "log": { "type": "string", "description": "Optional custom trunk block override" },
                    "leaves": { "type": "string", "description": "Optional custom canopy block override" },
                    "min_y": { "type": "integer", "default": 65 },
                    "max_y": { "type": "integer", "default": 125 },
                    "min_sep": { "type": "number", "default": 11.0 },
                    "seed": { "type": "integer", "default": 2026 }
                }
            }
        },
        {
            "name": "ouranos_query_surface",
            "description": "Query exact terrain surface Y and top block around (cx, cz) so structures align tightly with terrain.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "cx": { "type": "integer", "default": 0 },
                    "cz": { "type": "integer", "default": 0 },
                    "radius": { "type": "integer", "default": 40 },
                    "step": { "type": "integer", "default": 10 }
                }
            }
        },
        {
            "name": "ouranos_claim_region",
            "description": "Claim an exclusive XZ build zone for an agent (`agent_id`) in a shared world so multiple AI agents/CLIs/harnesses can build districts simultaneously without overwriting each other! Highlighted live as a glowing 3D box in Artismix.",
            "inputSchema": {
                "type": "object",
                "required": ["agent_id", "min_x", "max_x", "min_z", "max_z"],
                "properties": {
                    "world_id": { "type": "string" },
                    "region_id": { "type": "string" },
                    "agent_id": { "type": "string" },
                    "label": { "type": "string" },
                    "color": { "type": "string" },
                    "min_x": { "type": "integer" }, "max_x": { "type": "integer" },
                    "min_z": { "type": "integer" }, "max_z": { "type": "integer" }
                }
            }
        },
        {
            "name": "ouranos_release_region",
            "description": "Release a previously claimed multi-agent region lock by `region_id` (or all locks owned by `agent_id`).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "region_id": { "type": "string" },
                    "agent_id": { "type": "string" }
                }
            }
        },
        {
            "name": "ouranos_list_regions",
            "description": "List all active multi-agent region locks in a workflow world.",
            "inputSchema": {
                "type": "object",
                "properties": { "world_id": { "type": "string" } }
            }
        },
        {
            "name": "ouranos_undo",
            "description": "Undo the last AI edit transaction on a workflow world.",
            "inputSchema": { "type": "object", "properties": { "world_id": { "type": "string" } } }
        },
        {
            "name": "ouranos_redo",
            "description": "Redo a previously undone transaction on a workflow world.",
            "inputSchema": { "type": "object", "properties": { "world_id": { "type": "string" } } }
        },
        {
            "name": "ouranos_capture_camera",
            "description": "Fly a GPU/CPU 2-level empty-skipping sub-block 3D raycast camera (Perspective OR True Orthographic `projection='ortho'`, optional `transparent=true` alpha cutout PNG) with grass/foliage tinting, voxel corner AO, and 64 warm/cool point lights — PLUS Pro Cinematic Render Studio (`quality='cinematic'` up to 4K `3840x2160`!) and 1-click MP4 video export (`preset='studio_poster'` | `'studio_orbit'` 60fps 360° turntable | `'studio_timelapse'` 60fps build-growth MP4 | `'studio_keyframe'` Catmull-Rom fly-through, with `async_job=true` + `preset='studio_status'` background job polling to prevent timeouts!) — PLUS `preset='render_block_states'` (or `'preview_blocks'`) to render 1..32 candidate vanilla/modded block states onto 256×256 transparent PNGs and a crisp labeled Contact Sheet BEFORE placing them — PLUS opt-in pure-text `preset='ascii_views'` (4-facade ASCII elevations + relief depth maps + top heightmap + floorplan slices, zero image tokens, specifically for non-vision LLMs)! Full visual craft suite: `clip_y` cutaway, `preset='turnaround'`, `'closeups'`, `'ortho_elevations'`, `'interior_rooms'`, `'underside'`, `'analyze_ref'`, `'analyze_multiview'`, `'visual_hull'`, `'multiview_diff'`, and `compare_image`.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "cam": { "type": "array", "items": { "type": "number" } },
                    "look_at": { "type": "array", "items": { "type": "number" } },
                    "preset": { "type": "string", "description": "auto | auto_opposite | top | turnaround | closeups | multiscale (v1.0.9 2x2 Macro+FifthFacade+Meso+Micro 1.62m sheet!) | ortho_elevations | interior_rooms | underside | ascii_views | studio_poster | studio_orbit | studio_timelapse | studio_keyframe | studio_status | render_block_states | preview_blocks | analyze_ref | analyze_multiview | multiview_diff | visual_hull" },
                    "max_cols": { "type": "integer", "default": 44, "description": "For preset='ascii_views': max ASCII columns per facade/footprint (16..80)" },
                    "max_rows": { "type": "integer", "default": 26, "description": "For preset='ascii_views': max ASCII rows per facade/footprint (10..48)" },
                    "include_depth": { "type": "boolean", "default": true, "description": "For preset='ascii_views': include 0..9 facade relief depth maps alongside material silhouettes" },
                    "include_audit": { "type": "boolean", "default": false, "description": "For preset='ascii_views': optionally attach compact text_audit QA metrics inline" },
                    "slice_ys": { "type": "array", "items": { "type": "integer" }, "description": "For preset='ascii_views': optional explicit Y levels for horizontal XZ floorplan slices (up to 4)" },
                    "transparent": { "type": "boolean", "default": false, "description": "When true on single-angle captures, output a clean alpha-transparent cutout PNG (zero sky background, straight un-premultiplied RGBA)" },
                    "anim_time": { "type": "number", "description": "Optional animation timestamp in seconds (20 MC ticks/sec) to sample animated `.png.mcmeta` textures (flowing water/lava, sea_lantern, prismarine, mod strips) in this capture" },
                    "async_job": { "type": "boolean", "default": false, "description": "For studio_poster | studio_orbit | studio_timelapse | studio_keyframe: submit render to background Render Studio queue and immediately return job_id (prevents MCP timeouts on 1080p/4K 60fps MP4 videos!). Poll with preset='studio_status' & job_id." },
                    "job_id": { "type": "string", "description": "For preset='studio_status': Render Studio job_id returned by async_job=true (omit to list recent Render Studio jobs + capabilities)" },
                    "states": {
                        "type": "array",
                        "description": "For preset='render_block_states' (1..32 entries): candidate vanilla or modded block states to visually inspect BEFORE building! Each item may be a string (e.g. 'create:brass_casing' or 'minecraft:oak_stairs[facing=north,half=top]') or an object {name, properties?: {k: v}}.",
                        "items": {}
                    },
                    "tile_size": { "type": "integer", "default": 256, "description": "For preset='render_block_states': per-block transparent PNG size in px (64..512, default 256)" },
                    "return_mode": { "type": "string", "enum": ["auto", "contact_sheet", "individual", "both"], "default": "auto", "description": "For preset='render_block_states': 'auto' (1 block -> single 256x256 transparent PNG; >=2 blocks -> 1 labeled Contact Sheet PNG + saves every individual transparent PNG to disk) | 'contact_sheet' | 'individual' (returns 1..32 separate transparent PNG image blocks in input order) | 'both'" },
                    "follow_camera": { "type": "boolean", "default": false, "description": "For preset='render_block_states': when true and cam+look_at are provided, match that viewing direction instead of default isometric 45°/32° angle" },
                    "yaw": { "type": "number", "default": 45.0, "description": "For preset='render_block_states': horizontal orbit angle in degrees (45 = classic ISO +X/+Z front-right; -135 = back-left)" },
                    "pitch": { "type": "number", "default": 32.0, "description": "For preset='render_block_states': elevation pitch angle in degrees (-80..80, default 32)" },
                    "quality": { "type": "string", "enum": ["standard", "vanilla", "cinematic"], "default": "standard", "description": "'standard' (fast preview) | 'vanilla' (Authentic Minecraft Java Vanilla Renderer: +Y=1.0, ±Z=0.8, ±X=0.6, -Y=0.5, smooth AO, classic MC sky & clouds, ZERO shader shadows/bloom!) | 'cinematic' (Pro GPU Studio: volumetric god rays, soft shadows, water reflections, warm GI, Bokeh DOF, true HDR Bloom, 2x SSAA, ACES up to 4K)" },
                    "ssaa": { "type": "integer", "enum": [1, 2], "default": 2, "description": "Super-sampling anti-aliasing factor in cinematic mode (2 = 2x2 RGSS)" },
                    "fog_density": { "type": "number", "default": 1.0, "description": "Volumetric fog & Tyndall sunbeam density in cinematic mode (0.0..2.5)" },
                    "gi_strength": { "type": "number", "default": 1.0, "description": "Warm interior Global Illumination bounce strength in cinematic mode (0.0..2.0)" },
                    "exposure": { "type": "number", "default": 1.08, "description": "ACES filmic exposure multiplier in cinematic mode (0.5..2.0)" },
                    "soft_shadows": { "type": "boolean", "default": true, "description": "Enable 4-sample Vogel soft sun penumbra shadows in cinematic mode" },
                    "water_reflections": { "type": "boolean", "default": true, "description": "Enable animated water ripples & raytraced reflections in cinematic mode" },
                    "dof_aperture": { "type": "number", "default": 0.0, "description": "Physical thin-lens Bokeh DOF aperture in blocks (0.0 = off, 0.12..0.60 = cinema / miniature tilt-shift)" },
                    "dof_focus_dist": { "type": "number", "description": "Optional DOF focal distance in blocks (defaults to |look_at - cam|)" },
                    "bloom_strength": { "type": "number", "default": 0.42, "description": "True pre-ACES linear HDR multi-scale Bloom intensity (0.0..1.5)" },
                    "weather": { "type": "string", "enum": ["clear", "rain", "snow", "fireflies"], "default": "clear", "description": "Dynamic weather & material response in cinematic mode: clear | rain (wet puddle reflections + rain streaks) | snow (frost dusting + bokeh flakes) | fireflies (glowing HDR summer fireflies)" },
                    "weather_intensity": { "type": "number", "default": 1.0, "description": "Weather intensity multiplier (0.0..1.5)" },
                    "phase_subtitles": { "type": "boolean", "default": false, "description": "For studio_timelapse: burn crisp Chinese/English phase subtitles from TxRecord build steps onto MP4" },
                    "bgm_path": { "type": "string", "description": "Optional local .mp3/.wav/.m4a audio path to mux as BGM with automatic fade-in/fade-out" },
                    "bgm_volume": { "type": "number", "default": 0.72, "description": "BGM volume scale (0.1..2.0)" },
                    "watermark": { "type": "boolean", "default": false, "description": "Stamp Cinema Corner Watermark / Telemetry Pill onto studio renders" },
                    "watermark_text": { "type": "string", "description": "Optional custom ASCII watermark caption" },
                    "keyframes": { "type": "array", "description": "For preset='studio_keyframe': list of >=2 keyframes [{cam:[x,y,z], look_at:[x,y,z], fov_deg?:48}] for Catmull-Rom fly-through MP4" },
                    "fps": { "type": "integer", "default": 60, "description": "For studio_orbit / studio_timelapse / studio_keyframe: target MP4 framerate (15..60)" },
                    "duration_sec": { "type": "number", "default": 8.0, "description": "For studio_orbit / studio_timelapse / studio_keyframe: video length in seconds (2..30)" },
                    "orbit_degrees": { "type": "number", "description": "For studio_orbit / studio_timelapse: total camera sweep angle in degrees (default 360 for orbit, 150 for timelapse)" },
                    "elevation_deg": { "type": "number", "default": 26.0, "description": "For studio_* presets: camera pitch angle above horizon (5..72)" },
                    "distance_scale": { "type": "number", "default": 1.0, "description": "For studio_* presets: auto-framing zoom multiplier (0.45..2.5)" },
                    "timelapse_strategy": { "type": "string", "enum": ["auto", "history", "layer_rise", "radial_bloom"], "default": "auto", "description": "For studio_timelapse: 'auto' replays TxRecord undo history step-by-step when available, else architectural layer_rise" },
                    "room_index": { "type": "integer", "description": "For preset='interior_rooms': 1-based room_id to render a 2x2 wide-angle 360° N/E/S/W panorama from that room's unobstructed eye point (omit for multi-room contact board)" },
                    "max_rooms": { "type": "integer", "default": 4, "description": "For preset='interior_rooms': max rooms on the multi-room contact board (1..6)" },
                    "walk_start": { "type": "array", "items": { "type": "integer" }, "description": "Optional [x,y,z] player walkability origin for preset='interior_rooms' reachability badges" },
                    "strip_bottom_layers": { "type": "integer", "default": 1, "description": "For preset='underside': number of bottom Y layers to peel off (default 1 skips ground floor/terrain; 0 keeps foundation bottom for sky islands/bridges)" },
                    "projection": { "type": "string", "default": "perspective", "description": "'perspective' (default) | 'ortho' (true orthographic parallel-ray elevation/plan with zero distortion!)" },
                    "ortho_scale": { "type": "number", "description": "Optional half-height in world blocks when projection='ortho' (auto-computed from bounds if omitted)" },
                    "front_axis": { "type": "string", "default": "+z", "description": "Building front outward axis for ortho_elevations & multiview_diff: '+z' (default) | '+x' | '-z' | '-x'" },
                    "bounds": { "type": "array", "items": { "type": "integer" }, "description": "Optional [x0,y0,z0,x1,y1,z1] framing box for turnaround / closeups / ortho_elevations / multiview_diff" },
                    "fov": { "type": "number", "default": 54 },
                    "width": { "type": "integer", "default": 960 },
                    "height": { "type": "integer", "default": 540 },
                    "max_dist": { "type": "number", "description": "Optional view range (64..16000); auto-computed from world bounds when omitted" },
                    "time_of_day": { "type": "string", "default": "day" },
                    "clip_y": { "type": "integer", "description": "Optional horizontal cutaway ceiling Y: hides all blocks strictly above Y=clip_y during rendering to inspect interiors & floorplans cleanly!" },
                    "overlay_axes": { "type": "boolean", "default": false, "description": "Overlay yaw-aligned N/E/S/W compass rose + camera/target/box coordinate HUD" },
                    "overlay_grid": { "type": "boolean", "default": false, "description": "Overlay crisp 3x3 A1..C3 spatial alignment grid on the render (and both halves in compare_image / multiview_diff)" },
                    "diff_mode": { "type": "string", "default": "side_by_side", "description": "For compare_image & multiview_diff: 'side_by_side' | 'edge_overlay' (Sobel ref outline) | 'semantic' (Cyan=Missing, Magenta=Excess, Amber=Color Drift) | 'semantic_edges' (BOTH semantic heatmap + Sobel edges!)" },
                    "auto_match_camera": { "type": "boolean", "default": false, "description": "For compare_image & multiview_diff: auto-refine camera yaw/pitch/distance/FOV against the reference silhouette + edges before rendering the diff!" },
                    "compare_image": { "type": "string", "description": "Optional local reference image path: returns 1:1 Side-by-Side Diff (with edge_overlay/semantic overlay) + quantitative diff_metrics (aligned IoU, worst_cells Oklab drift + Z-buffer 3D fix_boxes_world!)" },
                    "reference_image": { "type": "string", "description": "For preset='analyze_ref': local path to user reference image" },
                    "ref_view": { "type": "string", "default": "both", "description": "For preset='analyze_ref': 'both' | 'grid' | 'crops' | 'edges' (Sobel blueprint) | 'salient_crops' (auto-detected Top-4 high-detail architectural regions!) | 'all' (grid+crops+edges+salient_crops)" },
                    "tile": { "type": "string", "description": "For preset='analyze_ref': zoom full-resolution into one A1..C3 grid cell (e.g. 'B2')" },
                    "crop": { "type": "array", "items": { "type": "number" }, "description": "For preset='analyze_ref': normalized [x0, y0, x1, y1] in 0.0..1.0 for full-resolution detail zoom" },
                    "image_dir": { "type": "string", "description": "For preset='analyze_multiview': optional local folder of 2..240+ screenshots/video frames to auto-filter blur, deduplicate (dHash), classify viewpoints, and curate the Top max_views complementary shots!" },
                    "auto_curate": { "type": "boolean", "default": false, "description": "For preset='analyze_multiview': auto-curate sharp, diverse, non-duplicate viewpoints from views/image_dir" },
                    "max_views": { "type": "integer", "default": 6, "description": "For preset='analyze_multiview': max views on the curated datum board (2..12)" },
                    "views": {
                        "type": "array",
                        "description": "For preset='analyze_multiview' | 'multiview_diff' | 'visual_hull': objects {ref: '<path>', view: 'front|back|left|right|front_left|front_right|back_left|back_right|top|auto', label?, cam?, look_at?, fov?, projection?, time_of_day?}",
                        "items": {
                            "type": "object",
                            "properties": {
                                "ref": { "type": "string" },
                                "view": { "type": "string" },
                                "label": { "type": "string" },
                                "cam": { "type": "array", "items": { "type": "number" } },
                                "look_at": { "type": "array", "items": { "type": "number" } },
                                "fov": { "type": "number" },
                                "projection": { "type": "string" },
                                "time_of_day": { "type": "string" }
                            }
                        }
                    },
                    "target_width": { "type": "integer", "default": 24, "description": "For preset='visual_hull': desired building width in blocks (10..64)" },
                    "colorize_hull": { "type": "boolean", "default": false, "description": "For preset='visual_hull': back-project Albedo-normalized reference colors onto the 3D hull surface as pure-Vanilla blocks!" },
                    "place_guide": { "type": "boolean", "default": false, "description": "For preset='visual_hull': optionally place an undoable translucent glass (or colorized Vanilla when colorize_hull=true) massing hull at `origin`" },
                    "origin": { "type": "array", "items": { "type": "integer" }, "description": "Optional [ox, oy, oz] when place_guide=true in preset='visual_hull'" },
                    "label": { "type": "string", "default": "capture" },
                    "force_render": { "type": "boolean", "default": false, "description": "Bypass automatic identical-capture deduplication when the world has not changed since the last identical view" }
                }
            }
        },
        {
            "name": "ouranos_apply_voxel_bin",
            "description": "Apply a compact OVOX binary voxel stream file into a workflow world.",
            "inputSchema": {
                "type": "object",
                "required": ["path"],
                "properties": {
                    "world_id": { "type": "string" },
                    "path": { "type": "string" },
                    "label": { "type": "string", "default": "高精程序化雕刻" }
                }
            }
        },
        {
            "name": "ouranos_import_world",
            "description": "Import Litematica `.litematic` (multi-region & negative sizes supported), Sponge v2/v3 `.schem`, Legacy MCEdit `.schematic` (auto-flattened to MC 1.21.11), Vanilla Structure `.nbt`, OR Minecraft Java Anvil Save / `.mca` files directly into a live workflow world for editing! Supports 0/90/180/270 rotation & X/Z mirroring with automatic blockstate direction updates, overlay pasting (`clear_first: false`, `skip_air: true`), and full Undo.",
            "inputSchema": {
                "type": "object",
                "required": ["path"],
                "properties": {
                    "world_id": { "type": "string" },
                    "path": { "type": "string", "description": "Local file path to .litematic, .schem, .schematic, .nbt, .mca, or MC save folder" },
                    "offset": { "type": "array", "items": { "type": "integer" }, "description": "[x, y, z] world origin where the schematic/world will be placed (default [0,0,0])" },
                    "crop": { "type": "array", "items": { "type": "integer" }, "description": "Optional [min_x, max_x, min_z, max_z] world-space XZ crop" },
                    "clear_first": { "type": "boolean", "default": true, "description": "true = reset world before import; false = overlay onto existing terrain/builds" },
                    "rotate_y": { "type": "integer", "enum": [0, 90, 180, 270], "default": 0, "description": "Clockwise Y rotation in degrees (auto-rotates stairs/doors/logs/signs/walls)" },
                    "mirror_x": { "type": "boolean", "default": false, "description": "Mirror East-West before rotating" },
                    "mirror_z": { "type": "boolean", "default": false, "description": "Mirror North-South before rotating" },
                    "skip_air": { "type": "boolean", "default": true, "description": "Skip air blocks when pasting (prevents carving holes into existing builds)" },
                    "region": { "type": "string", "description": "Optional named region filter for multi-region .litematic files" }
                }
            }
        },
        {
            "name": "ouranos_focus_viewport",
            "description": "Move the Artismix 3D browser camera viewing this workflow to frame a landmark or build area.",
            "inputSchema": {
                "type": "object",
                "required": ["cam", "look_at"],
                "properties": {
                    "world_id": { "type": "string" },
                    "cam": { "type": "array", "items": { "type": "number" } },
                    "look_at": { "type": "array", "items": { "type": "number" } }
                }
            }
        },
        {
            "name": "ouranos_replace_blocks",
            "description": "High-speed region/sphere/whole-world material swap, organic weathering, AND Ouranos v1.0.0 Perceptual CIELAB Hex Gradient Solver & Painterly Baked-AO/Light Painting! Supports wildcards (`*_stairs`), weighted `to_palette`, 3D noise clumping (`noise_scale`), `only_exposed`, `preserve_properties`, CIELAB Hex/Block gradient solving (`solve_palette_only: true`, `gradient_stops: ['#2E294E','#F4D6A0']`, `gradient_steps: 6`), painterly region gradient modes (`gradient_mode: 'vertical'|'radial'|'directional_light'|'baked_ao'`), and Axiom-grade `mask` filtering (`surface_filter`, `include_blocks`, `exclude_blocks`, `min_y`, `max_y`, `min_slope_deg`, `max_slope_deg`).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "agent_id": { "type": "string" },
                    "shape": { "type": "string", "enum": ["box", "sphere", "world"] },
                    "bounds": { "type": "array", "items": { "type": "integer" }, "description": "Optional [x0,y0,z0,x1,y1,z1]" },
                    "x0": { "type": "integer" }, "y0": { "type": "integer" }, "z0": { "type": "integer" },
                    "x1": { "type": "integer" }, "y1": { "type": "integer" }, "z1": { "type": "integer" },
                    "cx": { "type": "integer" }, "cy": { "type": "integer" }, "cz": { "type": "integer" }, "radius": { "type": "number" },
                    "from": { "description": "Block name, wildcard (e.g. '*_stairs', '*'), or array of patterns (optional when using solve_palette_only or gradient_mode)" },
                    "to": { "type": "string", "description": "Single replacement block (or 'air')" },
                    "to_palette": { "type": "array", "description": "Weighted replacement list or ordered gradient ramp: ['deepslate_bricks', ...]" },
                    "solve_palette_only": { "type": "boolean", "default": false, "description": "If true, solve & return the perceptually smoothest CIELAB N-block ramp from `gradient_stops` (reflecting active Resource Pack & Mods!) without modifying blocks" },
                    "gradient_stops": { "type": "array", "items": { "type": "string" }, "description": "2..6 Hex colors ('#2E294E', '#F4D6A0') or block IDs ('deepslate_bricks', 'calcite') for automatic CIELAB gradient solving" },
                    "gradient_steps": { "type": "integer", "default": 6, "description": "Number of blocks in solved CIELAB ramp (2..16)" },
                    "gradient_mode": { "type": "string", "enum": ["vertical", "radial", "directional_light", "baked_ao", "macro_tripartite"], "description": "Painterly 3D gradient mapping mode (baked_ao darkens under-eaves/corners; macro_tripartite blends vertical+AO+sunlight with broad 18-block brushstrokes for massive walls/roofs!)" },
                    "macro_painting": { "type": "boolean", "default": false, "description": "v1.0.9 macro brushstroke preset: auto-selects macro_tripartite + broad low-frequency noise_scale=0.055 + jitter=0.26 so huge walls/roofs read like oil paintings instead of noisy speckles" },
                    "sun_dir": { "type": "array", "items": { "type": "number" }, "description": "Optional [dx,dy,dz] light direction for directional_light mode" },
                    "exclude_gravity": { "type": "boolean", "default": false, "description": "Exclude sand/gravel/concrete_powder from solved CIELAB ramps" },
                    "max_roughness": { "type": "number", "default": 0.26, "description": "Max texture luminance roughness for solved CIELAB blocks (0.06..0.80)" },
                    "face": { "type": "string", "enum": ["side", "top"], "default": "side", "description": "Atlas texture face to match in CIELAB solver" },
                    "mask": { "type": "object", "description": "Optional BrushMask: {only_exposed, surface_filter: 'any'|'top_only'|'bottom_only'|'sides_only', include_blocks, exclude_blocks, min_y, max_y, min_slope_deg, max_slope_deg}" },
                    "probability": { "type": "number", "default": 1.0 },
                    "noise_scale": { "type": "number", "default": 0.0, "description": ">0 creates organic clumped weathering patches instead of uniform salt-and-pepper" },
                    "only_exposed": { "type": "boolean", "default": false, "description": "Only replace blocks touching air or water" },
                    "preserve_properties": { "type": "boolean", "default": true, "description": "Keep compatible [facing=...,half=...,axis=...] states on stairs/slabs/walls/logs/doors/fences" },
                    "y_gradient": { "type": "boolean", "default": false, "description": "Map `to_palette` smoothly from bottom to top along Y (rising damp/mossy stone base or under-eave shading!)" },
                    "gradient_invert": { "type": "boolean", "default": false, "description": "Invert gradient direction (top-down darkening under eaves/chimneys)" },
                    "gradient_jitter": { "type": "number", "default": 0.18, "description": "Organic 3D noise feathering jitter for gradient bands (0.0..0.5)" },
                    "y_range": { "type": "array", "items": { "type": "integer" }, "description": "Optional [y_min, y_max] elevation range for `y_gradient`" },
                    "seed": { "type": "integer", "default": 2026 }
                }
            }
        },
        {
            "name": "ouranos_inspect_region",
            "description": "3D spatial reader & structural/perceptual integrity auditor for surgical edits and QA. Modes: `palette_stats`, `blocks`, `slice_2d`, `audit_floating` (up to 5M solid voxels), `audit_micro`, `audit_interior`, `audit_enclosure` (Airtightness & Leak Auditor), `audit_chinese` (Chinese Architecture Tectonic Auditor), `audit_macro` (Podium-Aware Macro/Meso QA + embedded `enclosure_audit`), `audit_perception` (v1.1.0 Morphogen Gestalt & Perception Auditor: strictly separates `closure_ratio` 15%–25% vs foreground/canopy `occlusion_ratio` 20%–50% with open sightline check, Scale Anchor Integrity, Prototype Silhouette IoU ≥0.60, CIELAB Figure-Ground ΔE, G0/G1/G2/G3 Arbitration, and optional `auto_fix=true`!), and `text_audit` (1-call unified QA compiler embedding `enclosure_audit`, `macro_audit` & `perception_summary`).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "mode": { "type": "string", "enum": ["palette_stats", "blocks", "slice_2d", "audit_floating", "audit_micro", "audit_interior", "audit_enclosure", "audit_chinese", "audit_perception", "text_audit", "audit_macro", "audit_craft", "material_list"], "default": "palette_stats" },
                    "bounds": { "type": "array", "items": { "type": "integer" }, "description": "Optional [x0,y0,z0,x1,y1,z1]" },
                    "x0": { "type": "integer" }, "y0": { "type": "integer" }, "z0": { "type": "integer" },
                    "x1": { "type": "integer" }, "y1": { "type": "integer" }, "z1": { "type": "integer" },
                    "y": { "type": "integer", "description": "Elevation for slice_2d mode" },
                    "filter": { "type": "string", "description": "Substring or wildcard filter for blocks mode" },
                    "include_air": { "type": "boolean", "default": false },
                    "max_blocks": { "type": "integer", "default": 500 },
                    "detailed_states": { "type": "boolean", "default": false },
                    "top_n": { "type": "integer", "default": 30 },
                    "auto_remove_max_size": { "type": "integer", "default": 0, "description": "For audit_floating: auto-delete detached debris clusters with <= N blocks" },
                    "largest_is_grounded": { "type": "boolean", "default": true },
                    "walk_start": { "type": "array", "items": { "type": "integer" }, "description": "For audit_interior: optional [x,y,z] player walkability origin (defaults to exterior perimeter ground)" },
                    "max_rooms": { "type": "integer", "default": 16, "description": "For audit_interior: max discovered rooms to return (1..24)" }
                }
            }
        },
        {
            "name": "ouranos_set_block_entity",
            "description": "Write authentic MC 1.20.1/1.21.1/1.21.11/26.3 custom Block Entity NBT (persisted in OUR3 snapshots and exported to .mca, .litematic v6/v7, and Sponge v3 .schem): signs & hanging signs, heraldry banners, chests/barrels/chiseled bookshelves/shelves, beacons, AND STRICTLY OPT-IN AI-Paintable 3D-Layered Custom Decorative Player Heads (`player_head` / `player_wall_head` — NO hardcoded presets: paint bespoke two-layer pixel art with `palette` + 8×8 `faces` + solid extruded 3D `hat_faces` + hue-shifted `material` & `shading`, or import 64×64 Minecraft skin PNGs / HeadDB `texture_hash` / Mojang `texture_value`, with exact 0..15 floor rotations & 4 wall facings, live GPU/WebGL2 rendering, 64×64 skin PNG export, and pure vanilla MC 1.20.1 `SkullOwner` / 1.21+ `profile` NBT). IMPORTANT RULE: NEVER place or paint custom player heads as architectural decor unless the user EXPLICITLY permits or requests head decorations! Supports `action='list_heads'`, single placement, `positions` array, or batch `entries`.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "agent_id": { "type": "string" },
                    "action": { "type": "string", "description": "Optional action: 'list_heads' lists all user/AI saved custom heads in library/custom_heads/ + minecraft-heads 2-layer depth craft guide" },
                    "entries": { "type": "array", "items": { "type": "object" }, "description": "Optional batch list of block entity or custom head specs" },
                    "x": { "type": "integer" }, "y": { "type": "integer" }, "z": { "type": "integer" },
                    "block": { "type": "string", "description": "Optional block to place first (e.g. 'oak_sign[rotation=8]', 'blue_wall_banner[facing=south]', 'player_head[rotation=4]', 'player_wall_head[facing=north]')" },
                    "kind": { "type": "string", "description": "Auto-inferred if omitted: sign|hanging_sign|banner|chest|barrel|chiseled_bookshelf|shelf|beacon|player_head|player_wall_head|custom_head|skull" },
                    "front_lines": { "type": "array", "items": { "type": "string" }, "description": "Up to 4 lines for sign front_text" },
                    "back_lines": { "type": "array", "items": { "type": "string" }, "description": "Up to 4 lines for sign back_text" },
                    "text_color": { "type": "string", "default": "black" },
                    "glowing": { "type": "boolean", "default": false },
                    "patterns": { "type": "array", "description": "Banner patterns: [['cross','yellow'],['border','white']] or [{'pattern':'cross','color':'yellow'}]" },
                    "items": { "type": "array", "description": "Container/bookshelf items: [{'slot':0,'id':'written_book','count':1}]" },
                    "custom_name": { "type": "string" },
                    "head_id": { "type": "string", "description": "Custom head slug ID (persisted to <root>/library/custom_heads/<id>.png & .json; pass existing ID alone to reuse!)" },
                    "material": { "type": "string", "default": "auto", "description": "Material micro-texture & specular craft profile for AI-painted heads: auto|fur|wood|metal|ceramic|stone|glass|fabric|emissive|none" },
                    "shading": { "type": "string", "default": "craft", "description": "Depth & layering shading pass: 'craft' (default — hue-shifted top-lit volume, hat-to-base recessed drop shadows, sculpted 3D hat edge bevels, flat-run micro-grain), 'subtle', 'strong', or 'raw' (untouched literal pixels)" },
                    "palette": { "type": "object", "description": "ASCII char -> hex color map for AI pixel-art head painting (use 3-5 hue-shifted tones per material for rich depth!)" },
                    "faces": { "type": "object", "description": "Inner core 8×8 face pixel art: keys `top`,`bottom`,`front`,`back`,`left`,`right`,`side`,`all` — each is 8 strings of 8 palette chars, an 8×8 hex matrix, or a solid `#RRGGBB` hex string" },
                    "hat_faces": { "type": "object", "description": "Outer 3D extruded solid relief layer (0.5625³ with real beveled side walls & cast shadows onto `faces`!): use `.` for transparent recesses and opaque chars for raised ears, rims, straps, bezels, petals, frames, fur tufts!" },
                    "skin_png_base64": { "type": "string", "description": "Optional raw 64×64 or 64×32 Minecraft skin PNG (base64, defaults to shading='raw')" },
                    "skin_png_path": { "type": "string", "description": "Optional local path to a 64×64 Minecraft skin PNG (defaults to shading='raw')" },
                    "texture_hash": { "type": "string", "description": "Optional HeadDB / Mojang texture hash (auto-expands to https://textures.minecraft.net/texture/<hash>)" },
                    "texture_value": { "type": "string", "description": "Optional authentic Mojang base64 skull textures property value for direct in-game vanilla rendering" },
                    "texture_url": { "type": "string", "description": "Optional Mojang textures.minecraft.net skin URL" },
                    "player_name": { "type": "string", "description": "Optional Minecraft player name stored in skull profile" },
                    "note_block_sound": { "type": "string", "description": "Optional note_block_sound resource ID when placed on a note block" },
                    "rotation": { "type": "integer", "description": "Floor player_head rotation 0..15 (22.5° steps: 0=south, 4=west, 8=north, 12=east)" },
                    "wall": { "type": "boolean", "default": false, "description": "True to place as wall-mounted `player_wall_head[facing=...]`" },
                    "facing": { "type": "string", "description": "Wall mount outward facing: north|south|east|west" },
                    "positions": { "type": "array", "description": "Optional batch placement coordinates for this head: [[x,y,z], [x,y,z,rot], {'x':..,'y':..,'z':..,'rotation':..,'wall':..,'facing':..}]" },
                    "emissive": { "type": "boolean", "default": false, "description": "True for glowing lantern/orb/screen decorative heads" },
                    "preview": { "type": "boolean", "default": false, "description": "Return a crisp 320×320 3D GPU preview PNG of the painted head alongside JSON metadata" }
                }
            }
        },
        {
            "name": "ouranos_get_annotations",
            "description": "Read all 3D spatial pins & box selection notes placed interactively by the user inside the Artismix 3D viewport! Returns exact (x,y,z), optional box bounds [x0,y0,z0,x1,y1,z1], user instruction `note`, clicked block, `surface_y`, and `camera_pos` so AI can edit the exact spot the user pointed to.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "include_resolved": { "type": "boolean", "default": false }
                }
            }
        },
        {
            "name": "ouranos_resolve_annotation",
            "description": "Mark one or all user 3D spatial annotations as resolved (or delete them) after completing the requested edit, syncing live to Artismix.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "id": { "type": "string", "description": "Specific annotation ID to resolve/delete, or omit with resolve_all=true" },
                    "resolve_all": { "type": "boolean", "default": false },
                    "delete": { "type": "boolean", "default": false }
                }
            }
        },
        {
            "name": "ouranos_survey_map",
            "description": "Global Semantic Radar, Elevation Survey & v1.0.9 L0.5 Terrain Constraint Analyzer across an entire world (or optional XZ bounds) in milliseconds! Returns ASCII top-down semantic land-use radar, elevation heatmap, highest peaks, ranked open buildable zones, AND `site_constraints` (5-tier slope zones <3%/3-10%/10-25%/25-50%/50-100%, concave/convex curvature, contour angle, drainage vector, usable terraced benches & recommended mountain grounding techniques before architecture generation).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "grid": { "type": "integer", "default": 32, "description": "Radar resolution NxN (8..64, default 32)" },
                    "bounds": { "type": "array", "items": { "type": "integer" }, "description": "Optional [x0,z0,x1,z1] or [x0,y0,z0,x1,y1,z1] sub-region" },
                    "include_constraints": { "type": "boolean", "default": true, "description": "Include v1.0.9 L0.5 site_constraints (slope zones, curvature, usable terraces & grounding recommendations)" }
                }
            }
        },
        {
            "name": "ouranos_set_mc_version",
            "description": "Switch the target Minecraft Java version of the current workflow world (`1.20.1` | `1.21.1` | `1.21.11` | `26.3`; default `1.21.11` when player does not specify) and optional `mod_loader` (`vanilla` | `fabric` | `neoforge` | `forge`). When `convert_existing=true`, automatically substitutes any existing vanilla blocks/biomes that do not exist in the target version (including MC 26.3 poplar/wool-stairs/concrete-stairs, 1.21.4+ pale_oak/resin, 1.21.9+ iron_chain/shelves, 1.21 tuff/copper) and returns the exact substitution map!",
            "inputSchema": {
                "type": "object",
                "required": ["mc_version"],
                "properties": {
                    "world_id": { "type": "string" },
                    "mc_version": { "type": "string", "enum": ["1.20.1", "1.21.1", "1.21.11", "26.3"], "description": "Target Minecraft Java version" },
                    "mod_loader": { "type": "string", "enum": ["vanilla", "fabric", "neoforge", "forge"] },
                    "convert_existing": { "type": "boolean", "default": true }
                }
            }
        },
        {
            "name": "ouranos_build_mapart",
            "description": "Generate an authentic MC 1.21.11 3D Staircased / Valley-Compressed / Flat Map Art directly from any local image (PNG/JPG/WebP/BMP)! Uses official 60x3=180 MapColor shades, Oklab perceptual matching, Floyd-Steinberg/Atkinson/Bayer dithering, exact minimum-height Valley solver, automatic north Noobline + carpet support blocks, and vanilla 128x128 map grid alignment. Returns an exact in-game filled_map preview image + survival material shopping list.",
            "inputSchema": {
                "type": "object",
                "required": ["path"],
                "properties": {
                    "world_id": { "type": "string" },
                    "path": { "type": "string", "description": "Local path to source PNG/JPG/WebP/BMP image" },
                    "maps_x": { "type": "integer", "default": 1, "description": "Width in 128x128 maps (1..8)" },
                    "maps_z": { "type": "integer", "default": 1, "description": "Height/Depth in 128x128 maps (1..8)" },
                    "mode": { "type": "string", "enum": ["valley", "classic", "flat"], "default": "valley", "description": "valley = exact 3D staircased with minimum height compression (recommended); classic = continuous staircase; flat = 2D flat" },
                    "dither": { "type": "string", "enum": ["floyd_steinberg", "atkinson", "bayer", "none"], "default": "floyd_steinberg" },
                    "preset": { "type": "string", "enum": ["full", "survival_carpet", "concrete_terracotta", "wool_only"], "default": "full" },
                    "fit": { "type": "string", "enum": ["cover", "contain", "stretch"], "default": "cover" },
                    "brightness": { "type": "number", "default": 0.0 },
                    "contrast": { "type": "number", "default": 1.0 },
                    "saturation": { "type": "number", "default": 1.0 },
                    "max_height": { "type": "integer", "default": 0, "description": "Optional height ceiling cap (0 = exact unlimited)" },
                    "origin": { "type": "array", "items": { "type": "integer" }, "description": "[x0, base_y, z0] placement origin (default [-64, 64, -64])" },
                    "align_grid": { "type": "boolean", "default": true, "description": "Snap XZ origin to vanilla 128x128 filled_map grid (128*n - 64)" },
                    "support_block": { "type": "string", "default": "cobblestone" },
                    "noobline_block": { "type": "string", "default": "cobblestone" },
                    "clear_first": { "type": "boolean", "default": false }
                }
            }
        },
        {
            "name": "ouranos_export_schem",
            "description": "Export the entire build or a specific bounding box `[x0,y0,z0,x1,y1,z1]` into a standard Sponge v3 `.schem` file adapted to the target MC version (`1.20.1` / `1.21.1` / `1.21.11` / `26.3`, default world version).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "name": { "type": "string" },
                    "mc_version": { "type": "string", "enum": ["1.20.1", "1.21.1", "1.21.11", "26.3"] },
                    "bounds": { "type": "array", "items": { "type": "integer" }, "description": "Optional [x0,y0,z0,x1,y1,z1]" },
                    "auto_resolve": { "type": "boolean", "default": true }
                }
            }
        },
        {
            "name": "ouranos_export_litematic",
            "description": "Export the entire build or a cropped bounding box `[x0,y0,z0,x1,y1,z1]` into a native Litematica `.litematic` file (Format v7 default for MC 1.21.1/1.21.11/26.3 with DataVersion 3955/4671/5023, Format v6 for MC 1.20.1 DataVersion 3465; optional explicit `litematic_version: 6 | 7`, with TileEntities & Entities) ready for `.minecraft/schematics/`!",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "name": { "type": "string" },
                    "mc_version": { "type": "string", "enum": ["1.20.1", "1.21.1", "1.21.11", "26.3"] },
                    "litematic_version": { "type": "integer", "enum": [6, 7], "description": "Optional explicit Litematica format version override (default: v7 for 1.21+/26.3, v6 for 1.20.1)" },
                    "bounds": { "type": "array", "items": { "type": "integer" }, "description": "Optional [x0,y0,z0,x1,y1,z1]" },
                    "auto_resolve": { "type": "boolean", "default": true }
                }
            }
        },
        {
            "name": "ouranos_export_schematic",
            "description": "Export the entire build or a cropped bounding box `[x0,y0,z0,x1,y1,z1]` into a classic MCEdit / legacy WorldEdit `.schematic` file (Alpha format with auto-mapped numeric block IDs & metadata).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "name": { "type": "string" },
                    "bounds": { "type": "array", "items": { "type": "integer" }, "description": "Optional [x0,y0,z0,x1,y1,z1]" }
                }
            }
        },
        {
            "name": "ouranos_export_world",
            "description": "1-click export into: (1) ready-to-play MC Java Anvil (.mca) Save (`format='world'`, default) for `1.20.1` / `1.21.1` / `1.21.11` / `26.3`, OR `patch_world_dir` for Non-Destructive In-Place Anvil Patching; (2) Single-file glTF 2.0 3D Mesh (`format='glb'`) with embedded pixel-art atlas + Opaque/Translucent/Emissive PBR materials for Blender/UE5/C4D; (3) Pure-Vanilla In-Game Auto-Build Animation Datapack (`format='datapack'`, `.zip` with `/function ouranos:build_start` compatible with 1.20.1..26.3); (4) Survival Material List BOM (`format='bom_md'` or `'bom_csv'`) with exact Stacks & Shulker Box totals.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "name": { "type": "string" },
                    "format": { "type": "string", "enum": ["world", "glb", "html", "blueprint_html", "datapack", "bom_md", "bom_csv"], "default": "world", "description": "Export target: 'world' (MC Anvil .zip, default) | 'glb' (single-file glTF 2.0 3D mesh for Blender/UE5) | 'html' (single-file offline interactive 3D showcase webpage!) | 'blueprint_html' (Lego-style interactive layer-by-layer offline build manual .html!) | 'datapack' (in-game auto-build animation .zip) | 'bom_md' / 'bom_csv' (survival material list)" },
                    "mc_version": { "type": "string", "enum": ["1.20.1", "1.21.1", "1.21.11", "26.3"], "description": "Optional export MC version override (defaults to world's mc_version, or auto-detected from level.dat when patching)" },
                    "bounds": { "type": "array", "items": { "type": "integer" }, "description": "Optional [x0,y0,z0,x1,y1,z1] region box for glb / datapack / bom export" },
                    "center_origin": { "type": "boolean", "default": true, "description": "For format='glb': center XZ at 0 and rest floor at Y=0" },
                    "blocks_per_tick": { "type": "integer", "default": 128, "description": "For format='datapack': animated placement speed in blocks per game tick (8..2048)" },
                    "order": { "type": "string", "enum": ["auto", "history", "layer_rise", "radial_bloom"], "default": "auto", "description": "For format='datapack': build animation ordering" },
                    "sound_fx": { "type": "boolean", "default": true, "description": "For format='datapack': play subtle block placement sounds during growth" },
                    "spawn": { "type": "array", "items": { "type": "integer" } },
                    "auto_resolve": { "type": "boolean", "default": true },
                    "patch_world_dir": { "type": "string", "description": "Optional existing Minecraft Java save directory (containing level.dat & region/) for non-destructive in-place chunk patching instead of creating a new void save!" },
                    "backup": { "type": "boolean", "default": true, "description": "When patch_world_dir is set, automatically back up touched r.*.mca files into .ouranos_backup_<ts>/ before writing" }
                }
            }
        },
        {
            "name": "ouranos_import_mod",
            "description": "Import a Minecraft mod `.jar` file (Fabric / Quilt / NeoForge / Forge) OR an entire local `mods/` folder into Ouranos — PLUS Resource Pack Studio (`action='list_resource_packs'|'activate_resource_pack'|'delete_resource_pack'`) — PLUS **[STRICTLY OPT-IN ONLY] AI-Paintable Resource Pack Block Texture Studio (`action='paint_resource_pack'`)**! IMPORTANT POLICY FOR `paint_resource_pack`: DO NOT paint custom resource pack block textures by default! ONLY invoke `action='paint_resource_pack'` when the user EXPLICITLY permits or asks for AI-painted resource pack block textures (e.g. '可以自绘材质包', '自绘材质包方块', '重绘方块贴图'). When explicitly authorized, AI can paint 1..64 bespoke 16×16 / 32×32 / 64×64 seamless block textures (`blocks` array or single `block`/`texture_stem` + `palette` + `pixels`/`faces`/`png_base64`/`png_path`/`frames` + `.png.mcmeta`), incrementally merging into a real exportable Minecraft Java Edition `.zip` resource pack under `<root>/resourcepacks/<pack_name>.zip` and hot-swapping live across Artismix WebGL2 + GPU Render Studio + GLB/HTML (`preview=true` returns an instant 3D isometric contact-sheet preview!).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["import_mod", "paint_resource_pack", "list_resource_packs", "activate_resource_pack", "delete_resource_pack"], "default": "import_mod", "description": "'import_mod' (default, requires `path`) | 'paint_resource_pack' ([STRICTLY OPT-IN ONLY] AI-paint bespoke block textures into a real exportable MC Java .zip resource pack & hot-swap live!) | 'list_resource_packs' | 'activate_resource_pack' (`filename=''` restores pure vanilla 16×) | 'delete_resource_pack'" },
                    "path": { "type": "string", "description": "For action='import_mod': local file path to a mod `.jar` file OR a directory containing `.jar` mod files (e.g. `.minecraft/mods`)" },
                    "world_id": { "type": "string", "description": "Optional world_id used to detect target mc_version for pack_format and 3D preview" },
                    "pack_name": { "type": "string", "description": "For action='paint_resource_pack': resource pack name / filename (e.g. 'ai_tang_song_pack.zip'; repeated calls with the same pack_name incrementally merge textures unless replace_pack=true)" },
                    "filename": { "type": "string", "description": "For action='activate_resource_pack'|'delete_resource_pack'|'paint_resource_pack': resource pack `.zip` filename (pass '' or 'vanilla' on activate to restore default 16× vanilla)" },
                    "description": { "type": "string", "description": "For action='paint_resource_pack': pack.mcmeta description shown in Minecraft & Artismix" },
                    "resolution": { "type": "integer", "enum": [16, 32, 64], "default": 16, "description": "For action='paint_resource_pack': square tile resolution in px (16, 32 HD, or 64 Ultra-HD)" },
                    "replace_pack": { "type": "boolean", "default": false, "description": "For action='paint_resource_pack': false (default) merges newly painted blocks into existing pack .zip; true starts a clean new pack" },
                    "palette": { "type": "object", "description": "Optional shared ASCII char -> #RRGGBB / #RRGGBBAA / 'transparent' color map for pixel-art block grids" },
                    "block": { "type": "string", "description": "Single-block paint mode: vanilla MC block ID (e.g. 'stone_bricks', 'oak_log', 'red_terracotta'; derived stairs/slabs/walls automatically map to their canonical vanilla texture PNG!)" },
                    "texture_stem": { "type": "string", "description": "Single-block paint mode: explicit Minecraft texture PNG stem under assets/minecraft/textures/block/ (e.g. 'grass_block_top', 'oak_log_top', 'water_still')" },
                    "pixels": { "description": "Single-block paint mode: 16×16/32×32 ASCII string rows, 2D hex array, or solid '#RRGGBB'" },
                    "faces": { "type": "object", "description": "Single-block multi-face paint mode: { all?, top?, side?, bottom?, front? } (each accepts ASCII rows, 2D hex array, '#RRGGBB', or {png_base64|png_path})" },
                    "png_base64": { "type": "string", "description": "Single-block paint mode: raw base64 PNG image (e.g. procedural PIL/NumPy texture)" },
                    "png_path": { "type": "string", "description": "Single-block paint mode: local PNG file path" },
                    "frames": { "type": "array", "description": "Single-block animated texture mode: array of >=2 frames compiled into vertical strip PNG + .png.mcmeta" },
                    "frametime": { "type": "integer", "default": 4, "description": "Ticks per animation frame in .png.mcmeta (20 ticks = 1 sec)" },
                    "interpolate": { "type": "boolean", "default": false, "description": "Smooth frame interpolation in .png.mcmeta" },
                    "material": { "type": "string", "enum": ["auto", "stone", "wood", "metal", "ceramic", "fabric", "foliage", "glass", "emissive", "none"], "default": "auto", "description": "Seamless tileable micro-grain shading material preset for ASCII pixel-art grids" },
                    "shading": { "type": "string", "enum": ["craft", "subtle", "strong", "raw"], "description": "Tileable micro-shading intensity (default 'craft' for ASCII grids, 'raw' for imported PNGs)" },
                    "blocks": {
                        "type": "array",
                        "description": "Batch paint mode (1..64 entries): array of { block | texture_stem, palette?, pixels | faces | png_base64 | png_path | frames | color, material?, shading?, frametime?, interpolate? }",
                        "items": { "type": "object" }
                    },
                    "preview": { "type": "boolean", "default": false, "description": "For action='paint_resource_pack': when true, immediately return an inline 3D isometric Contact Sheet PNG rendering of the newly painted blocks!" }
                }
            }
        },
        {
            "name": "ouranos_list_mods",
            "description": "List all currently loaded Minecraft mods (mod_id, name, version, loader, namespaces, block_count, texture_count) and composite atlas stats so AI knows which modded namespaces are available to mix with vanilla blocks.",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        },
        {
            "name": "ouranos_list_mod_blocks",
            "description": "Unified Block Catalog & Level-1 Multi-Dimensional Tree Visual Affordance Search (covers BOTH all ~860+ Minecraft Vanilla blocks AND all imported Mod blocks!). Supports progressive 2-3 level tree drill-down via `tree_path=''` (returns compact ~300-token TOC across `by_role/`, `by_shape/`, `by_face/`, `by_color/`, `by_scale/`), single-face hidden-texture lookup (`exposed_face='top'|'bottom'|'side'|'back'|'front'|'any_distinct'`, e.g. loom side=empty bookshelf, barrel bottom=dark wood panel, blast_furnace side=riveted steel vent), scale-tagged architectural role lookup (`scale='micro'|'standard'|'grand'`, `role='corbel_bracket'|'wheel_pulley'|'column_base'|...`), AND legacy mod filtering (`namespace`, `query`, `shape`, `color`). Each entry includes scale-invariant geometry + per-face hex/pattern (`top`/`side`/`bottom`), `luma`, `roughness`, 3D `bbox`, `hollow_pct`, `exposed_face_tips`, and scale-tagged `metaphors`. Hot-loads optional VLM enrichments from `custom_affordances.json`.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "scope": { "type": "string", "description": "Catalog scope: 'all' (vanilla + mods) | 'vanilla' | 'mod' (default 'mod' for legacy calls without tree/role/scale/face params, or 'all' when browsing the affordance tree)" },
                    "namespace": { "type": "string", "description": "Optional namespace/mod_id filter (e.g. 'minecraft', 'decocraft', 'create')" },
                    "tree_path": { "type": "string", "description": "Hierarchical multi-tree path: '' for root TOC, or drill down e.g. 'by_role/wall_cladding', 'by_role/roof_tile', 'by_role/floor_paving', 'by_role/window_glazing', 'by_role/structural/corbel_bracket', 'by_role/surface_face/empty_shelf', 'by_shape/sculpted_object/wheel_bracket', 'by_face/wood_panel', 'by_color/copper_metal/oxidized_teal', 'by_color/accent_vivid/blue_indigo', 'by_scale/micro'" },
                    "depth": { "type": "integer", "default": 2, "description": "Tree TOC expansion depth (1..3)" },
                    "role": { "type": "string", "description": "Optional architectural metaphor/role filter (e.g. 'wall_cladding', 'roof_tile', 'floor_paving', 'window_glazing', 'corbel_bracket', 'empty_shelf', 'column_base', 'wheel_pulley', 'hanging_lamp')" },
                    "scale": { "type": "string", "description": "Optional building scale tier: 'micro' (1:1, 1-2 blocks) | 'standard' (1.5:1, 2-4 blocks) | 'grand' (3:1+, monumental)" },
                    "exposed_face": { "type": "string", "description": "Filter blocks with special single-face exposed texture tips: 'top' | 'bottom' | 'side' | 'back' | 'front' | 'any_distinct'" },
                    "non_full_only": { "type": "boolean", "default": false, "description": "Return only non-full sculpted/slender detail blocks (~100 hero detail blocks)" },
                    "exclude_gravity": { "type": "boolean", "default": false, "description": "Exclude falling gravity blocks (sand/gravel/concrete_powder/anvil/pointed_dripstone) for 100% survival overhang safety" },
                    "emissive_only": { "type": "boolean", "default": false, "description": "Return only light-emitting / glowing blocks" },
                    "transparent_only": { "type": "boolean", "default": false, "description": "Return only transparent / glass / grate / foliage / non-occluding blocks" },
                    "semantic_query": { "type": "string", "description": "Natural-language bilingual (ZH/EN) 368-dim (96 concept axes) hybrid vector embedding search (e.g. '能当空书架或工业通风口的暗面方块', '屋檐牛腿或手推车轮小石块'); blends optional precomputed neural embeddings in `custom_embeddings.json`!" },
                    "use_embedding": { "type": "boolean", "default": false, "description": "Force 368-dim hybrid vector embedding ranking on `query` (also auto-rescues 0-hit exact queries!)" },
                    "query": { "type": "string", "description": "Space-separated keywords matching block ID, EN/ZH name, metaphors, face tips, or tags" },
                    "shape": { "type": "string", "description": "Optional shape/archetype filter: full_cube | stairs | slab | wall | fence | door | trapdoor | lantern | rod | grate_pane | wheel_bracket | waisted_pedestal | hollow_basin | emissive | transparent | decor" },
                    "color": { "type": "string", "description": "Optional color bucket filter: red | orange | yellow | gold | green | cyan | blue | purple | pink | brown | white | gray | black" },
                    "world_id": { "type": "string", "description": "Optional workflow world_id used to read target mc_version for automatic compatibility filtering" },
                    "mc_version": { "type": "string", "enum": ["1.20.1", "1.21.1", "1.21.11", "26.3"], "description": "Optional explicit target MC version override for version-compat filtering + version_fallbacks (defaults to active workflow's mc_version)" },
                    "limit": { "type": "integer", "default": 40, "description": "Max blocks returned per page (1..200)" },
                    "offset": { "type": "integer", "default": 0, "description": "Pagination offset" }
                }
            }
        },
        {
            "name": "ouranos_spawn_display_entities",
            "description": "[STRICTLY OPT-IN ONLY] Spawn authentic MC 1.21.11 Display Entities (`block_display`, `text_display`, `item_display`) with arbitrary floating-point coordinates, non-uniform 3D `scale`, Euler `yaw`/`pitch`/`roll` rotation, `billboard`, full-bright glow, and grouping `tag`. Exported natively to MC 1.21.11 `entities/r.*.mca`, `.litematic`, and Sponge v3 `.schem`! IMPORTANT POLICY: DO NOT call this tool by default! ONLY invoke it when the user EXPLICITLY authorizes Display Entities (e.g. '必要情况下可以使用展示实体' or explicitly asks for display-entity effects), and use them sparingly as high-impact special accents (angled micro-carvings, floating holographic signs, levitating artifacts, curved halos) rather than replacing normal block architecture.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "entries": {
                        "type": "array",
                        "description": "Batch array of up to 500 Display Entity specs (if omitted, top-level fields spawn a single entity)",
                        "items": {
                            "type": "object",
                            "properties": {
                                "kind": { "type": "string", "enum": ["block_display", "text_display", "item_display"], "default": "block_display" },
                                "pos": { "type": "array", "items": { "type": "number" }, "description": "[x, y, z] floating-point world coordinates" },
                                "scale": { "type": "array", "items": { "type": "number" }, "default": [1.0, 1.0, 1.0] },
                                "yaw": { "type": "number", "default": 0.0 },
                                "pitch": { "type": "number", "default": 0.0 },
                                "roll": { "type": "number", "default": 0.0 },
                                "translation": { "type": "array", "items": { "type": "number" }, "default": [0.0, 0.0, 0.0] },
                                "block": { "type": "string", "description": "For block_display: any vanilla or loaded mod blockstate (e.g. 'minecraft:gold_block', 'decocraft:chandelier')" },
                                "item": { "type": "string", "description": "For item_display: any vanilla or modded item ID (e.g. 'minecraft:nether_star')" },
                                "text": { "type": "string", "description": "For text_display: holographic / sign text string" },
                                "text_color": { "type": "string", "default": "white", "description": "Named MC color ('gold','aqua','white',...) or hex ('#38bdf8')" },
                                "bold": { "type": "boolean", "default": false },
                                "background": { "type": "integer", "default": 1073741824, "description": "ARGB int (0x40000000 semi-transparent black, 0 = fully transparent)" },
                                "billboard": { "type": "string", "enum": ["fixed", "vertical", "horizontal", "center"], "default": "fixed" },
                                "bright": { "type": "boolean", "default": true },
                                "view_range": { "type": "number", "default": 2.5 },
                                "glow_color": { "type": "integer", "description": "Optional RGB outline glow color (e.g. 16766720 for gold)" },
                                "tag": { "type": "string", "description": "Grouping tag for easy cleanup via ouranos_clear_display_entities" }
                            }
                        }
                    },
                    "kind": { "type": "string", "enum": ["block_display", "text_display", "item_display"], "default": "block_display" },
                    "pos": { "type": "array", "items": { "type": "number" } },
                    "scale": { "type": "array", "items": { "type": "number" } },
                    "yaw": { "type": "number" },
                    "pitch": { "type": "number" },
                    "roll": { "type": "number" },
                    "translation": { "type": "array", "items": { "type": "number" } },
                    "block": { "type": "string" },
                    "item": { "type": "string" },
                    "text": { "type": "string" },
                    "text_color": { "type": "string" },
                    "bold": { "type": "boolean" },
                    "background": { "type": "integer" },
                    "billboard": { "type": "string" },
                    "bright": { "type": "boolean" },
                    "view_range": { "type": "number" },
                    "glow_color": { "type": "integer" },
                    "tag": { "type": "string" }
                }
            }
        },
        {
            "name": "ouranos_list_display_entities",
            "description": "List all Display Entities currently placed in the workflow world (optionally filtered by `tag`).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "tag": { "type": "string", "description": "Optional tag filter" }
                }
            }
        },
        {
            "name": "ouranos_clear_display_entities",
            "description": "Remove Display Entities from the workflow world by specific `id`, grouping `tag`, 3D `bounds` `[x0,y0,z0,x1,y1,z1]`, or `all: true`.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "id": { "type": "string" },
                    "tag": { "type": "string" },
                    "bounds": { "type": "array", "items": { "type": "number" }, "description": "Optional [x0,y0,z0,x1,y1,z1]" },
                    "all": { "type": "boolean", "default": false }
                }
            }
        }
    ])
}

/// Optional multi-agent spatial region lock verification for any edit tool carrying `agent_id`.
fn check_agent_region_for_args(w: &World, args: &Value) -> Result<(), String> {
    let agent = match args.get("agent_id").and_then(|v| v.as_str()) {
        Some(a) if !a.trim().is_empty() => a.trim(),
        _ => return Ok(()),
    };
    if w.region_locks.is_empty() {
        return Ok(());
    }
    // Extract approximate XZ edit bounding box from common arguments
    let bounds_opt: Option<(i32, i32, i32, i32)> = if let Some(b) = args.get("bounds").and_then(|v| v.as_array()) {
        if b.len() == 6 {
            Some((
                b[0].as_i64().unwrap_or(0) as i32,
                b[3].as_i64().unwrap_or(0) as i32,
                b[2].as_i64().unwrap_or(0) as i32,
                b[5].as_i64().unwrap_or(0) as i32,
            ))
        } else {
            None
        }
    } else if args.get("x0").is_some() && args.get("x1").is_some() {
        let x0 = args["x0"].as_i64().unwrap_or(0) as i32;
        let x1 = args["x1"].as_i64().unwrap_or(x0 as i64) as i32;
        let z0 = args["z0"].as_i64().unwrap_or(0) as i32;
        let z1 = args["z1"].as_i64().unwrap_or(z0 as i64) as i32;
        Some((x0, x1, z0, z1))
    } else if args.get("cx").is_some() && args.get("cz").is_some() {
        let cx = args["cx"].as_f64().unwrap_or(0.0) as i32;
        let cz = args["cz"].as_f64().unwrap_or(0.0) as i32;
        let rx = args
            .get("rx")
            .or_else(|| args.get("radius"))
            .or_else(|| args.get("w"))
            .and_then(|v| v.as_f64())
            .unwrap_or(16.0) as i32;
        let rz = args
            .get("rz")
            .or_else(|| args.get("radius"))
            .or_else(|| args.get("d"))
            .and_then(|v| v.as_f64())
            .unwrap_or(rx as f64) as i32;
        Some((cx - rx, cx + rx, cz - rz, cz + rz))
    } else if let Some(pts) = args.get("points").and_then(|v| v.as_array()) {
        let mut x0 = i32::MAX;
        let mut x1 = i32::MIN;
        let mut z0 = i32::MAX;
        let mut z1 = i32::MIN;
        for p in pts {
            if let Some(a) = p.as_array() {
                if a.len() >= 3 {
                    let x = a[0].as_f64().unwrap_or(0.0) as i32;
                    let z = a[2].as_f64().unwrap_or(0.0) as i32;
                    x0 = x0.min(x);
                    x1 = x1.max(x);
                    z0 = z0.min(z);
                    z1 = z1.max(z);
                }
            }
        }
        if x0 <= x1 { Some((x0, x1, z0, z1)) } else { None }
    } else if let Some(blks) = args.get("blocks").and_then(|v| v.as_array()) {
        let mut x0 = i32::MAX;
        let mut x1 = i32::MIN;
        let mut z0 = i32::MAX;
        let mut z1 = i32::MIN;
        for b in blks {
            let x = b.get("x").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let z = b.get("z").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            x0 = x0.min(x);
            x1 = x1.max(x);
            z0 = z0.min(z);
            z1 = z1.max(z);
        }
        if x0 <= x1 { Some((x0, x1, z0, z1)) } else { None }
    } else if let Some(layers) = args.get("layers").and_then(|v| v.as_array()) {
        let (ox, oz) = if let Some(arr) = args.get("origin").and_then(|v| v.as_array()) {
            (
                arr.first().and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                arr.get(2).and_then(|v| v.as_i64()).unwrap_or(0) as i32,
            )
        } else {
            (
                args.get("ox").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                args.get("oz").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
            )
        };
        let plane = args.get("plane").and_then(|v| v.as_str()).unwrap_or("xz").trim().to_ascii_lowercase();
        let mut x0 = ox;
        let mut x1 = ox;
        let mut z0 = oz;
        let mut z1 = oz;
        for (li, layer) in layers.iter().enumerate() {
            let rows_opt = layer
                .as_array()
                .or_else(|| layer.get("rows").and_then(|v| v.as_array()));
            let mut max_cols = 0i32;
            let mut n_rows = 0i32;
            if let Some(rows) = rows_opt {
                n_rows = (rows.len() as i32 - 1).max(0);
                for r in rows {
                    if let Some(s) = r.as_str() {
                        let w_chars = s.chars().filter(|c| !c.is_whitespace()).count() as i32;
                        max_cols = max_cols.max((w_chars - 1).max(0));
                    }
                }
            }
            match plane.as_str() {
                "xy" => {
                    let wz = layer
                        .get("z")
                        .and_then(|v| v.as_i64())
                        .map(|v| v as i32)
                        .or_else(|| layer.get("dz").or_else(|| layer.get("d")).and_then(|v| v.as_i64()).map(|v| oz + v as i32))
                        .unwrap_or(oz + li as i32);
                    x1 = x1.max(ox + max_cols);
                    z0 = z0.min(wz);
                    z1 = z1.max(wz);
                }
                "zy" | "yz" => {
                    let wx = layer
                        .get("x")
                        .and_then(|v| v.as_i64())
                        .map(|v| v as i32)
                        .or_else(|| layer.get("dx").or_else(|| layer.get("d")).and_then(|v| v.as_i64()).map(|v| ox + v as i32))
                        .unwrap_or(ox + li as i32);
                    x0 = x0.min(wx);
                    x1 = x1.max(wx);
                    z1 = z1.max(oz + max_cols);
                }
                _ => {
                    x1 = x1.max(ox + max_cols);
                    z1 = z1.max(oz + n_rows);
                }
            }
        }
        Some((x0, x1, z0, z1))
    } else if let Some(ents) = args.get("entries").and_then(|v| v.as_array()) {
        let mut x0 = i32::MAX;
        let mut x1 = i32::MIN;
        let mut z0 = i32::MAX;
        let mut z1 = i32::MIN;
        for e in ents {
            if let (Some(x), Some(z)) = (e.get("x").and_then(|v| v.as_i64()), e.get("z").and_then(|v| v.as_i64())) {
                x0 = x0.min(x as i32);
                x1 = x1.max(x as i32);
                z0 = z0.min(z as i32);
                z1 = z1.max(z as i32);
            }
        }
        if x0 <= x1 { Some((x0, x1, z0, z1)) } else { None }
    } else if let (Some(x), Some(z)) = (args.get("x").and_then(|v| v.as_i64()), args.get("z").and_then(|v| v.as_i64())) {
        Some((x as i32, x as i32, z as i32, z as i32))
    } else {
        None
    };

    if let Some((x0, x1, z0, z1)) = bounds_opt {
        if let Some(err) = w.check_region_conflict(Some(agent), x0, x1, z0, z1) {
            return Err(err);
        }
    }
    Ok(())
}

/// Negotiate the MCP protocol version cleanly across 2024-11-05 (legacy SSE / Claude Desktop / Cline / Cherry Studio),
/// 2025-03-26 (Streamable HTTP), 2025-06-18, and 2025-11-25 clients!
pub fn negotiate_protocol_version(requested: Option<&str>) -> &'static str {
    match requested.unwrap_or("").trim() {
        "2024-11-05" => "2024-11-05",
        "2025-03-26" => "2025-03-26",
        "2025-06-18" => "2025-06-18",
        "2025-11-25" => "2025-11-25",
        _ => "2025-03-26",
    }
}

/// Handle either a single JSON-RPC 2.0 request/notification OR a JSON-RPC 2.0 batch array `[req1, req2, ...]`.
#[allow(dead_code)]
pub async fn handle_mcp_payload(
    state: Arc<AppState>,
    payload: Value,
    query_world: Option<&str>,
) -> Option<Value> {
    handle_mcp_payload_with_profile(state, payload, query_world, crate::weak_mode::McpProfile::Full).await
}

pub async fn handle_mcp_payload_with_profile(
    state: Arc<AppState>,
    payload: Value,
    query_world: Option<&str>,
    profile: crate::weak_mode::McpProfile,
) -> Option<Value> {
    if let Value::Array(items) = payload {
        if items.is_empty() {
            return Some(json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": { "code": -32600, "message": "Invalid Request: empty JSON-RPC batch" }
            }));
        }
        let mut responses = Vec::new();
        for item in items {
            if let Some(r) = handle_mcp_jsonrpc_with_profile(state.clone(), item, query_world, profile).await {
                responses.push(r);
            }
        }
        if responses.is_empty() {
            None
        } else {
            Some(Value::Array(responses))
        }
    } else {
        handle_mcp_jsonrpc_with_profile(state, payload, query_world, profile).await
    }
}

pub async fn handle_mcp_jsonrpc_with_profile(
    state: Arc<AppState>,
    req: Value,
    query_world: Option<&str>,
    profile: crate::weak_mode::McpProfile,
) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");

    // JSON-RPC 2.0 notifications (no id, or notifications/* / $/cancelRequest) never receive a response body!
    if id.is_none() || method.starts_with("notifications/") || method == "$/cancelRequest" {
        return None;
    }

    let is_weak = profile == crate::weak_mode::McpProfile::Weak;
    let result = match method {
        "initialize" => {
            let req_ver = req
                .get("params")
                .and_then(|p| p.get("protocolVersion"))
                .and_then(|v| v.as_str());
            let negotiated = negotiate_protocol_version(req_ver);
            let instr: &str = if is_weak {
                crate::weak_mode::weak_server_instructions()
            } else {
                concat!("Ouranos v", env!("CARGO_PKG_VERSION"), " Creator Edition (Windows & macOS) is a Hardware GPU-Offloaded unlimited-scale real-time Rust Minecraft Java map editor synced live to Artismix (http://127.0.0.1:7860) with 49 MCP tools: (1) Pro Cinematic GPU Render Studio (`ouranos_capture_camera` with `quality='cinematic'` for volumetric fog/Tyndall god rays, soft penumbra shadows, animated water ripples & raytraced reflections, warm interior GI, 2x SSAA & ACES up to 4K `3840x2160`, plus `preset='studio_poster'|'studio_orbit'|'studio_timelapse'` for 1-click 4K posters and 60fps orbit/build-growth timelapse MP4s); (2) Unified Level-1/2/3 Tree + 368-dim Bilingual Hybrid Vector Retrieval (`ouranos_list_mod_blocks` & `ouranos_template` covering 1,100+ blocks, 306+ multi-civilization micro-details, and persistent 3D `<root>/library/` asset trees) + NeoForge/Fabric/Forge Mod `.jar` Mixed Building (`ouranos_import_mod`, `ouranos_list_mods`, `ouranos_resolve_world`); (3) Full Multi-Version MC 1.20.1 / 1.21.1 / 1.21.11 / 26.3 (`DataVersion 5023`, `dimensions/minecraft/overworld/`) & Litematica v6/v7 support alongside Non-Destructive In-Place Anvil World Patching (`ouranos_export_world` with `patch_world_dir`), Pure Void Superflat `.mca` export, and full-state atomic Undo/Redo + crash-safe atomic auto-save; (4) STRICTLY OPT-IN Display Entities (`ouranos_spawn_display_entities`), STRICTLY OPT-IN AI-Paintable 3D-Layered Custom Decorative Player Heads (`ouranos_set_block_entity` with `faces`/`hat_faces`/`head_id`/`texture_hash`/`skin_png_path`, ZERO hardcoded presets), AND STRICTLY OPT-IN AI-Paintable Resource Pack Block Textures (`ouranos_import_mod` with `action='paint_resource_pack'`, compiling a real exportable Minecraft Java `.zip` resource pack with live hot-reload) — NEVER use Display Entities, Custom Player Heads, OR AI-Painted Resource Pack Textures unless explicitly permitted/requested by the user.")
            };
            Ok(json!({
                "protocolVersion": negotiated,
                "capabilities": {
                    "tools": { "listChanged": false },
                    "resources": { "subscribe": false, "listChanged": false },
                    "prompts": { "listChanged": false },
                    "logging": {}
                },
                "serverInfo": {
                    "name": "ouranos",
                    "version": env!("CARGO_PKG_VERSION"),
                    "profile": profile.as_str()
                },
                "instructions": instr
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => {
            if is_weak {
                Ok(json!({ "tools": crate::weak_mode::weak_tools_manifest() }))
            } else {
                Ok(json!({ "tools": tools_manifest() }))
            }
        }
        "resources/list" => Ok(json!({ "resources": [] })),
        "resources/templates/list" => Ok(json!({ "resourceTemplates": [] })),
        "prompts/list" => Ok(json!({ "prompts": [] })),
        "logging/setLevel" => Ok(json!({})),
        "completion/complete" => Ok(json!({ "completion": { "values": [], "hasMore": false } })),
        "tools/call" => {
            let params = req.get("params").cloned().unwrap_or(json!({}));
            let tool = params.get("name").and_then(|s| s.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            execute_tool_with_profile(state, tool, &args, query_world, profile).await
        }
        _ => Err(format!("Unknown MCP method: {}", method)),
    };

    let resp = match result {
        Ok(res) => json!({ "jsonrpc": "2.0", "id": id.unwrap_or(Value::Null), "result": res }),
        Err(msg) => {
            json!({
                "jsonrpc": "2.0",
                "id": id.unwrap_or(Value::Null),
                "error": { "code": -32601, "message": msg }
            })
        }
    };
    Some(resp)
}

#[derive(Clone)]
struct CaptureDedupState {
    world_uid: u64,
    revision: u64,
    atlas_ptr: usize,
    atlas_px: u32,
    entries: Vec<(String, Option<String>)>,
}

static CAPTURE_DEDUP_CACHE: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, CaptureDedupState>>> =
    std::sync::OnceLock::new();

fn is_dedup_eligible_preset(preset: &str) -> bool {
    matches!(
        preset.trim().to_ascii_lowercase().as_str(),
        "" | "auto"
            | "auto_opposite"
            | "top"
            | "turnaround"
            | "closeups"
            | "ortho_elevations"
            | "multiscale"
            | "interior_rooms"
            | "underside"
            | "multiview_diff"
    )
}

fn canonicalize_json(v: &Value) -> Value {
    match v {
        Value::Object(map) => {
            let mut sorted = std::collections::BTreeMap::new();
            for (k, val) in map {
                sorted.insert(k.clone(), canonicalize_json(val));
            }
            let mut out = serde_json::Map::new();
            for (k, val) in sorted {
                out.insert(k, val);
            }
            Value::Object(out)
        }
        Value::Array(arr) => Value::Array(arr.iter().map(canonicalize_json).collect()),
        _ => v.clone(),
    }
}

fn capture_args_signature(args: &Value) -> String {
    let mut cleaned = match args {
        Value::Object(m) => {
            let mut m2 = m.clone();
            m2.remove("label");
            m2.remove("force_render");
            Value::Object(m2)
        }
        _ => args.clone(),
    };
    if let Some(cmp) = args.get("compare_image").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
        if let Ok(md) = fs::metadata(cmp) {
            if let Ok(mt) = md.modified() {
                if let Ok(dur) = mt.duration_since(UNIX_EPOCH) {
                    if let Some(obj) = cleaned.as_object_mut() {
                        obj.insert("__compare_mtime_ns".to_string(), json!(dur.as_nanos().to_string()));
                    }
                }
            }
        }
    }
    serde_json::to_string(&canonicalize_json(&cleaned)).unwrap_or_default()
}

fn check_capture_dedup(
    state: &AppState,
    arg_world: Option<&str>,
    args: &Value,
) -> Option<(String, u64, Option<String>)> {
    if args.get("force_render").and_then(|v| v.as_bool()).unwrap_or(false) {
        return None;
    }
    let preset = args.get("preset").and_then(|v| v.as_str()).unwrap_or("");
    if !is_dedup_eligible_preset(preset) {
        return None;
    }
    let wf = state.workflows.get_or_create(arg_world, None);
    let (uid, rev, atlas_ptr, atlas_px) = {
        let w = wf.world.read().unwrap();
        (w.uid, w.revision, Arc::as_ptr(&w.palette.atlas_rgba) as usize, w.palette.atlas_px)
    };
    let sig = capture_args_signature(args);
    let cache = CAPTURE_DEDUP_CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let guard = cache.lock().ok()?;
    let st = guard.get(&wf.id)?;
    if st.world_uid == uid && st.revision == rev && st.atlas_ptr == atlas_ptr && st.atlas_px == atlas_px {
        if let Some((_, saved)) = st.entries.iter().find(|(k, _)| k == &sig) {
            return Some((wf.id.clone(), rev, saved.clone()));
        }
    }
    None
}

fn record_capture_dedup(state: &AppState, arg_world: Option<&str>, args: &Value, res: &Value) {
    let preset = args.get("preset").and_then(|v| v.as_str()).unwrap_or("");
    if !is_dedup_eligible_preset(preset) {
        return;
    }
    let has_image = res
        .get("content")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().any(|item| item.get("type").and_then(|t| t.as_str()) == Some("image")))
        .unwrap_or(false);
    if !has_image {
        return;
    }
    let saved_path = res
        .get("content")
        .and_then(|v| v.as_array())
        .and_then(|arr| {
            arr.iter().find_map(|item| {
                if item.get("type").and_then(|t| t.as_str()) == Some("text") {
                    item.get("text")
                        .and_then(|t| t.as_str())
                        .and_then(|txt| serde_json::from_str::<Value>(txt).ok())
                        .and_then(|j| j.get("saved_path").and_then(|p| p.as_str()).map(|s| s.to_string()))
                } else {
                    None
                }
            })
        });
    let wf = state.workflows.get_or_create(arg_world, None);
    let (uid, rev, atlas_ptr, atlas_px) = {
        let w = wf.world.read().unwrap();
        (w.uid, w.revision, Arc::as_ptr(&w.palette.atlas_rgba) as usize, w.palette.atlas_px)
    };
    let sig = capture_args_signature(args);
    let cache = CAPTURE_DEDUP_CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    if let Ok(mut guard) = cache.lock() {
        let entry = guard.entry(wf.id.clone()).or_insert_with(|| CaptureDedupState {
            world_uid: uid,
            revision: rev,
            atlas_ptr,
            atlas_px,
            entries: Vec::new(),
        });
        if entry.world_uid != uid
            || entry.revision != rev
            || entry.atlas_ptr != atlas_ptr
            || entry.atlas_px != atlas_px
        {
            entry.world_uid = uid;
            entry.revision = rev;
            entry.atlas_ptr = atlas_ptr;
            entry.atlas_px = atlas_px;
            entry.entries.clear();
        }
        entry.entries.retain(|(k, _)| k != &sig);
        if entry.entries.len() >= 8 {
            entry.entries.remove(0);
        }
        entry.entries.push((sig, saved_path));
    }
}

fn edit_distance(a: &str, b: &str) -> usize {
    let ab: Vec<char> = a.chars().collect();
    let bb: Vec<char> = b.chars().collect();
    let (m, n) = (ab.len(), bb.len());
    let mut prev: Vec<usize> = (0..=n).collect();
    let mut curr = vec![0usize; n + 1];
    for i in 1..=m {
        curr[0] = i;
        for j in 1..=n {
            let cost = if ab[i - 1] == bb[j - 1] { 0 } else { 1 };
            curr[j] = (prev[j] + 1).min(curr[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[n]
}

fn suggest_similar_tools(raw_tool: &str) -> String {
    let q = raw_tool.trim().to_ascii_lowercase();
    let alias_hint: Option<&str> = match q.as_str() {
        "fill_box" | "box" | "edit_box" | "ouranos_edit_box" => Some("`ouranos_fill_box`"),
        "set_blocks" | "place_blocks" | "set_block" => Some("`ouranos_set_blocks`"),
        "replace_blocks" | "replace" | "weather" => Some("`ouranos_replace_blocks`"),
        "build_tree" | "tree" | "custom_tree" | "ouranos_build_tree" | "ouranos_tree" => {
            Some("`ouranos_build_structure` with `kind='tree'` (and `species='bonsai_pine'|'willow'|'cherry'|'maple'|'ginkgo'|...`)")
        }
        "waterfall" | "garden_rock" | "garden_path" | "garden_bridge" | "interior_structure" | "east_asian_roof" => {
            Some("`ouranos_build_structure` (pass that name in `kind`)")
        }
        "capture_camera" | "render" | "render_view" | "screenshot" | "camera" | "ouranos_render_view" => {
            Some("`ouranos_capture_camera`")
        }
        "audit" | "audit_enclosure" | "audit_floating" | "audit_interior" | "inspect" | "inspect_region" => {
            Some("`ouranos_inspect_region`")
        }
        "export" | "export_world" | "export_litematic" | "litematic" => Some("`ouranos_export_world`"),
        "undo" => Some("`ouranos_undo`"),
        "redo" => Some("`ouranos_redo`"),
        "terrain" | "sculpt_terrain" => Some("`ouranos_sculpt_terrain`"),
        "resolve" | "resolve_world" | "auto_seal" => Some("`ouranos_resolve_world`"),
        _ => None,
    };
    if let Some(h) = alias_hint {
        return format!("Unknown Ouranos tool '{}'. Did you mean {}? Call `tools/list` for all 49 tools.", raw_tool, h);
    }
    let manifest = tools_manifest();
    let mut scored: Vec<(f64, String)> = manifest
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|t| t.get("name").and_then(|v| v.as_str()))
                .map(|name| {
                    let nl = name.to_ascii_lowercase();
                    let stripped = nl.strip_prefix("ouranos_").unwrap_or(&nl);
                    let q_stripped = q.strip_prefix("ouranos_").unwrap_or(&q);
                    let d = edit_distance(q_stripped, stripped).min(edit_distance(&q, &nl)) as f64;
                    let max_len = q_stripped.len().max(stripped.len()).max(1) as f64;
                    let mut score = 1.0 - (d / max_len);
                    if stripped.contains(q_stripped) || q_stripped.contains(stripped) {
                        score += 0.35;
                    }
                    (score, name.to_string())
                })
                .collect()
        })
        .unwrap_or_default();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let top: Vec<String> = scored.into_iter().take(3).filter(|(s, _)| *s > 0.25).map(|(_, n)| format!("`{}`", n)).collect();
    if top.is_empty() {
        format!("Unknown Ouranos tool '{}'. Call `tools/list` to inspect all 49 valid tool names.", raw_tool)
    } else {
        format!(
            "Unknown Ouranos tool '{}'. Did you mean: {}? Call `tools/list` for all 49 tools.",
            raw_tool,
            top.join(", ")
        )
    }
}

/// Catch unambiguous silent parameter hallucinations BEFORE mutating or no-op'ing,
/// returning crisp, copy-pasteable `Example: {...}` self-healing hints!
fn validate_common_arg_pitfalls(tool: &str, args: &Value) -> Result<(), String> {
    let Some(obj) = args.as_object() else {
        return Err(format!(
            "Invalid arguments for '{}': expected a JSON object. Fix Hint: pass a JSON object matching the tool schema.",
            tool
        ));
    };
    match tool {
        "ouranos_fill_box" => {
            let missing_corners: Vec<&str> = ["x0", "y0", "z0", "x1", "y1", "z1"]
                .into_iter()
                .filter(|k| !obj.contains_key(*k))
                .collect();
            if !missing_corners.is_empty() {
                let bad_keys: Vec<&str> = ["min", "max", "from", "to", "start", "end", "pos1", "pos2", "bounds"]
                    .into_iter()
                    .filter(|k| obj.contains_key(*k))
                    .collect();
                let extra = if bad_keys.is_empty() {
                    String::new()
                } else {
                    format!(" (unsupported coordinate keys: {:?})", bad_keys)
                };
                return Err(format!(
                    "Invalid args for 'ouranos_fill_box': missing required corner keys {:?}{}. Example: {{\"x0\": -6, \"y0\": 64, \"z0\": -6, \"x1\": 6, \"y1\": 70, \"z1\": 6, \"block\": \"stone_bricks\"}}",
                    missing_corners, extra
                ));
            }
            if !obj.contains_key("block") {
                let bad_blk: Vec<&str> = ["material", "block_id", "block_type", "id", "name"]
                    .into_iter()
                    .filter(|k| obj.contains_key(*k))
                    .collect();
                let extra = if bad_blk.is_empty() {
                    String::new()
                } else {
                    format!(" (use 'block' instead of {:?})", bad_blk)
                };
                return Err(format!(
                    "Invalid args for 'ouranos_fill_box': missing required 'block'{}. Example: {{\"x0\": 0, \"y0\": 64, \"z0\": 0, \"x1\": 4, \"y1\": 68, \"z1\": 4, \"block\": \"oak_planks\"}}",
                    extra
                ));
            }
        }
        "ouranos_set_blocks" => {
            if !obj.contains_key("blocks") && !obj.contains_key("layers") {
                let bad: Vec<&str> = ["voxels", "placements", "edits", "cells", "block"]
                    .into_iter()
                    .filter(|k| obj.contains_key(*k))
                    .collect();
                let extra = if bad.is_empty() {
                    String::new()
                } else {
                    format!(" (found unsupported keys {:?})", bad)
                };
                return Err(format!(
                    "Invalid args for 'ouranos_set_blocks': provide either 'blocks' or ASCII 'layers'{}. Example: {{\"blocks\": [{{\"x\": 0, \"y\": 64, \"z\": 0, \"block\": \"lantern\"}}]}}",
                    extra
                ));
            }
        }
        "ouranos_build_structure" => {
            if obj.get("kind").and_then(|v| v.as_str()).map(|s| s.trim().is_empty()).unwrap_or(true) {
                let bad: Vec<&str> = ["type", "structure", "structure_type", "preset", "mode"]
                    .into_iter()
                    .filter(|k| obj.contains_key(*k))
                    .collect();
                let extra = if bad.is_empty() {
                    String::new()
                } else {
                    format!(" (use 'kind' instead of {:?})", bad)
                };
                return Err(format!(
                    "Invalid args for 'ouranos_build_structure': missing required 'kind'{}. Popular kinds: east_asian_roof, parametric_roof, interior_structure, tree, garden_rock, waterfall, garden_path, garden_bridge, morphogen_spec, site_grounding, cga_facade. Example: {{\"kind\": \"tree\", \"species\": \"bonsai_pine\", \"x\": 0, \"y\": 64, \"z\": 0}}",
                    extra
                ));
            }
        }
        "ouranos_build_blueprint" => {
            if !obj.contains_key("ops") {
                return Err(
                    "Invalid args for 'ouranos_build_blueprint': missing required 'ops' array. Example: {\"ops\": [{\"kind\": \"plinth\", \"cx\": 0, \"y\": 64, \"cz\": 0, \"rx\": 8, \"rz\": 8, \"h\": 2}]}"
                        .to_string(),
                );
            }
        }
        "ouranos_replace_blocks" => {
            let solve_only = obj.get("solve_palette_only").and_then(|v| v.as_bool()).unwrap_or(false);
            let has_grad_mode = obj.contains_key("gradient_mode") || obj.contains_key("gradient_stops");
            let has_to = obj.contains_key("to") || obj.contains_key("to_palette");
            let has_bad = ["old", "new", "source", "target", "find", "replace"]
                .into_iter()
                .any(|k| obj.contains_key(k));
            if !solve_only && !has_grad_mode && !has_to && has_bad {
                return Err(
                    "Invalid args for 'ouranos_replace_blocks': use 'from' and 'to' (or 'to_palette') instead of old/new/source/target. Example: {\"bounds\": [-10, 64, -10, 10, 80, 10], \"from\": \"stone_bricks\", \"to_palette\": [\"stone_bricks\", \"mossy_stone_bricks\", \"cracked_stone_bricks\"]}"
                        .to_string(),
                );
            }
        }
        "ouranos_inspect_region" => {
            if !obj.contains_key("mode") {
                let bad: Vec<&str> = ["action", "type", "audit", "kind"]
                    .into_iter()
                    .filter(|k| obj.contains_key(*k))
                    .collect();
                if !bad.is_empty() {
                    return Err(format!(
                        "Invalid args for 'ouranos_inspect_region': use 'mode' instead of {:?}. Valid modes: palette_stats, blocks, slice_2d, audit_floating, audit_micro, audit_interior, audit_enclosure, audit_chinese, audit_macro, audit_perception, text_audit, material_list. Example: {{\"mode\": \"audit_enclosure\"}}",
                        bad
                    ));
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn enrich_tool_error(tool: &str, err: String) -> String {
    if err.contains("Example:") || err.contains("Fix Hint:") || err.contains("Did you mean") {
        return err;
    }
    let manifest = tools_manifest();
    if let Some(arr) = manifest.as_array() {
        if let Some(tdef) = arr.iter().find(|t| t.get("name").and_then(|v| v.as_str()) == Some(tool)) {
            let schema = tdef.get("inputSchema");
            let req: Vec<&str> = schema
                .and_then(|s| s.get("required"))
                .and_then(|r| r.as_array())
                .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
                .unwrap_or_default();
            let props: Vec<&str> = schema
                .and_then(|s| s.get("properties"))
                .and_then(|p| p.as_object())
                .map(|m| m.keys().take(10).map(|s| s.as_str()).collect())
                .unwrap_or_default();
            if !req.is_empty() || !props.is_empty() {
                return format!(
                    "{} | Fix Hint for '{}': required={:?}, key_params={:?}",
                    err, tool, req, props
                );
            }
        }
    }
    err
}

pub async fn execute_tool_with_profile(
    state: Arc<AppState>,
    tool: &str,
    args: &Value,
    query_world: Option<&str>,
    profile: crate::weak_mode::McpProfile,
) -> Result<Value, String> {
    if profile == crate::weak_mode::McpProfile::Full {
        return execute_tool(state, tool, args, query_world).await;
    }

    // Weak-Model Guided Mode (`?profile=weak`):
    // 1. Auto-upgrade basic structure primitives (`hall_box`, `cyl_tower`, `courtyard_wall`, `roof_spire`)
    //    to `detail_level='high'`, default `inspect_region` to `audit_craft`, and enable resolve auto-sealing.
    let eff_args = crate::weak_mode::augment_weak_args(tool, args);
    let arg_world = eff_args.get("world_id").and_then(|v| v.as_str()).or(query_world);

    // 2. Hard craft gate BEFORE `ouranos_export_world` (blocks flat grey boxes & floating caps!)
    if tool == "ouranos_export_world" {
        let wf = state.workflows.get_or_create(arg_world, None);
        let gate_res = {
            let w = wf.world.read().unwrap();
            crate::weak_mode::enforce_weak_export_gate(&w, &wf.id, &eff_args)
        };
        if let Err(blocked_resp) = gate_res {
            return Ok(blocked_resp);
        }
    }

    // 3. Execute standard tool cleanly through Ouranos core
    let mut res = execute_tool(state.clone(), tool, &eff_args, query_world).await?;

    // 4. Record 6-stage craft progress & piggyback compact `_weak_coach` with live `bounds` + next call!
    let wf = state.workflows.get_or_create(arg_world, None);
    {
        let w = wf.world.read().unwrap();
        crate::weak_mode::record_weak_progress(&w, &wf.id, tool, &eff_args, &res);
        if tool != "ouranos_list_worlds" && tool != "ouranos_delete_world" {
            crate::weak_mode::attach_weak_coach(&w, &wf.id, &mut res);
        }
    }
    Ok(res)
}

pub async fn execute_tool(
    state: Arc<AppState>,
    tool: &str,
    args: &Value,
    query_world: Option<&str>,
) -> Result<Value, String> {
    if let Err(pitfall_err) = validate_common_arg_pitfalls(tool, args) {
        return Err(pitfall_err);
    }

    let arg_world = args.get("world_id").and_then(|v| v.as_str()).or(query_world);
    if tool == "ouranos_capture_camera" {
        if let Some((wid, rev, saved_path)) = check_capture_dedup(&state, arg_world, args) {
            return Ok(json!({
                "content": [{
                    "type": "text",
                    "text": serde_json::to_string_pretty(&json!({
                        "ok": true,
                        "world_id": wid,
                        "deduplicated": true,
                        "world_revision": rev,
                        "saved_path": saved_path,
                        "message": format!(
                            "World unchanged (revision {}) since an identical capture was already returned. Skipping redundant PNG to save vision tokens — edit the world first, change camera/preset, or pass `force_render: true` to force a fresh image.",
                            rev
                        )
                    })).unwrap_or_default()
                }]
            }));
        }
    }

    match execute_tool_inner(state.clone(), tool, args, query_world).await {
        Ok(res) => {
            if tool == "ouranos_capture_camera" {
                record_capture_dedup(&state, arg_world, args, &res);
            }
            Ok(res)
        }
        Err(err) => Err(enrich_tool_error(tool, err)),
    }
}

async fn execute_tool_inner(
    state: Arc<AppState>,
    tool: &str,
    args: &Value,
    query_world: Option<&str>,
) -> Result<Value, String> {
    let text_ok = |v: Value| -> Value {
        json!({
            "content": [{ "type": "text", "text": serde_json::to_string_pretty(&v).unwrap_or_default() }]
        })
    };

    let arg_world = args.get("world_id").and_then(|v| v.as_str()).or(query_world);
    let agent_id = args.get("agent_id").and_then(|v| v.as_str());

    match tool {
        "ouranos_list_worlds" => {
            let list = state.workflows.list_summaries();
            let active = state.workflows.active_id.read().unwrap().clone();
            Ok(text_ok(json!({
                "active_id": active,
                "artismix_url": format!("http://127.0.0.1:{}", state.port),
                "workflows": list
            })))
        }
        "ouranos_save_world" => {
            let meta = state.workflows.save_workflow(arg_world)?;
            Ok(text_ok(json!({ "ok": true, "saved": meta })))
        }
        "ouranos_load_world" => {
            let wid = arg_world.ok_or("Missing required 'world_id'")?;
            let (wf, dirty) = state.workflows.load_workflow(wid)?;
            let _ = state.workflows.set_active(&wf.id);
            let info = wf.world.read().unwrap().info();
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({ "type": "world_reset", "world_id": wf.id, "info": info, "activity": "已加载保存快照" })
                    .to_string(),
            ));
            broadcast_workflow_dirty(&state, &wf, dirty, "已加载保存快照");
            Ok(text_ok(json!({ "ok": true, "world_id": wf.id, "world": info })))
        }
        "ouranos_delete_world" => {
            let wid = arg_world.ok_or("Missing required 'world_id'")?;
            state.workflows.delete_workflow(wid)?;
            Ok(text_ok(json!({ "ok": true, "deleted": wid })))
        }
        "ouranos_world_info" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let w = wf.world.read().unwrap();
            let mut info = serde_json::to_value(w.info()).unwrap();
            info["world_id"] = json!(wf.id);
            info["artismix_url"] = json!(format!("http://127.0.0.1:{}", state.port));
            info["gpu"] = serde_json::to_value(crate::gpu::gpu_status()).unwrap();
            Ok(text_ok(info))
        }
        "ouranos_new_world" => {
            let name = args.get("name").and_then(|v| v.as_str()).unwrap_or("Ouranos_Realm").to_string();
            let min_y = args.get("min_y").and_then(|v| v.as_i64()).unwrap_or(-64) as i32;
            let max_y = args.get("max_y").and_then(|v| v.as_i64()).unwrap_or(1023) as i32;
            let activate = args.get("activate").and_then(|v| v.as_bool()).unwrap_or(true);
            let mc_ver = match args.get("mc_version").and_then(|v| v.as_str()) {
                Some(vs) if !vs.trim().is_empty() => McVersion::parse(vs)?,
                _ => McVersion::V1_21_11,
            };
            let mod_loader = args
                .get("mod_loader")
                .and_then(|v| v.as_str())
                .map(normalize_mod_loader)
                .unwrap_or_else(|| "vanilla".to_string());
            let derived_id = arg_world
                .map(sanitize_world_id)
                .unwrap_or_else(|| sanitize_world_id(&name));

            let wf = state.workflows.get_or_create(Some(&derived_id), Some(&name));
            *wf.title.write().unwrap() = name.clone();
            let (removed, info) = {
                let mut w = wf.world.write().unwrap();
                let rem = w.reset(name.clone(), min_y, max_y);
                w.mc_version = mc_ver;
                w.palette.target_version = mc_ver;
                w.mod_loader = mod_loader;
                (rem, w.info())
            };
            *wf.status.write().unwrap() = "building".to_string();
            *wf.last_activity.write().unwrap() = format!("新建 MC {} 世界 {}", mc_ver.as_str(), name);
            *wf.updated_at.write().unwrap() = now_unix();
            if activate {
                let _ = state.workflows.set_active(&wf.id);
            } else {
                state.workflows.notify_list_changed();
            }
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({ "type": "world_reset", "world_id": wf.id, "removed": removed, "info": info, "activity": format!("新建 MC {} 世界 {}", mc_ver.as_str(), name) }).to_string(),
            ));
            let mut out = serde_json::to_value(info).unwrap();
            out["world_id"] = json!(wf.id);
            Ok(text_ok(out))
        }
        "ouranos_sculpt_terrain" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let dirty = {
                let mut w = wf.world.write().unwrap();
                check_agent_region_for_args(&w, args)?;
                ops::op_sculpt_terrain(&mut w, args)
            };
            let n = dirty.len();
            broadcast_workflow_dirty(&state, &wf, dirty, "雕刻实时地形");
            let info = wf.world.read().unwrap().info();
            Ok(text_ok(json!({ "ok": true, "world_id": wf.id, "dirty_chunks": n, "world": info })))
        }
        "ouranos_erode_terrain" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let (rep, dirty) = {
                let mut w = wf.world.write().unwrap();
                check_agent_region_for_args(&w, args)?;
                ops_geom::op_erode_terrain(&mut w, args)?
            };
            if !dirty.is_empty() {
                broadcast_workflow_dirty(&state, &wf, dirty, "GPU 水力侵蚀地貌");
            }
            Ok(text_ok(rep))
        }
        "ouranos_get_annotations" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let inc_res = args.get("include_resolved").and_then(|v| v.as_bool()).unwrap_or(false);
            let w = wf.world.read().unwrap();
            let items: Vec<Value> = w
                .annotations
                .iter()
                .filter(|a| inc_res || !a.resolved)
                .map(|a| {
                    let bid = w.get_id(a.x, a.y, a.z);
                    let blk = w.palette.vis(bid).full_spec.clone();
                    let sy = w.surface_y(a.x, a.z, None);
                    let bounds = match (a.x1, a.y1, a.z1) {
                        (Some(x1), Some(y1), Some(z1)) => Some(json!([
                            a.x.min(x1), a.y.min(y1), a.z.min(z1),
                            a.x.max(x1), a.y.max(y1), a.z.max(z1)
                        ])),
                        _ => None,
                    };
                    json!({
                        "id": a.id,
                        "x": a.x, "y": a.y, "z": a.z,
                        "bounds": bounds,
                        "note": a.note,
                        "block_at_pin": blk,
                        "surface_y": sy,
                        "camera_pos": a.camera_pos,
                        "resolved": a.resolved,
                        "created_at": a.created_at
                    })
                })
                .collect();
            Ok(text_ok(json!({ "ok": true, "world_id": wf.id, "count": items.len(), "annotations": items })))
        }
        "ouranos_resolve_annotation" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let target_id = args.get("id").and_then(|v| v.as_str());
            let resolve_all = args.get("resolve_all").and_then(|v| v.as_bool()).unwrap_or(false);
            let do_delete = args.get("delete").and_then(|v| v.as_bool()).unwrap_or(false);
            let (changed, all) = {
                let mut w = wf.world.write().unwrap();
                let mut cnt = 0usize;
                if do_delete {
                    let before = w.annotations.len();
                    if resolve_all {
                        w.annotations.clear();
                    } else if let Some(tid) = target_id {
                        w.annotations.retain(|a| a.id != tid);
                    }
                    cnt = before - w.annotations.len();
                } else {
                    for a in &mut w.annotations {
                        if resolve_all || target_id == Some(a.id.as_str()) {
                            if !a.resolved {
                                a.resolved = true;
                                cnt += 1;
                            }
                        }
                    }
                }
                (cnt, w.annotations.clone())
            };
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({ "type": "annotations_updated", "world_id": wf.id, "annotations": all }).to_string(),
            ));
            Ok(text_ok(json!({ "ok": true, "updated": changed, "remaining_unresolved": all.iter().filter(|a| !a.resolved).count() })))
        }
        "ouranos_terrain_brush" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let mode = args.get("mode").and_then(|v| v.as_str()).unwrap_or("raise");
            let dirty = {
                let mut w = wf.world.write().unwrap();
                check_agent_region_for_args(&w, args)?;
                ops_geom::op_terrain_brush(&mut w, args)?
            };
            let n = dirty.len();
            broadcast_workflow_dirty(&state, &wf, dirty, &format!("地形笔刷 {}", mode));
            Ok(text_ok(json!({ "ok": true, "world_id": wf.id, "mode": mode, "dirty_chunks": n })))
        }
        "ouranos_sculpt_curve" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let ct = args.get("curve_type").and_then(|v| v.as_str()).unwrap_or("catmull_rom");
            let dirty = {
                let mut w = wf.world.write().unwrap();
                check_agent_region_for_args(&w, args)?;
                ops_geom::op_sculpt_curve(&mut w, args)?
            };
            let n = dirty.len();
            broadcast_workflow_dirty(&state, &wf, dirty, &format!("参数曲线雕刻 {}", ct));
            Ok(text_ok(json!({ "ok": true, "world_id": wf.id, "curve_type": ct, "dirty_chunks": n })))
        }
        "ouranos_build_rotated" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let kind = args.get("kind").and_then(|v| v.as_str()).unwrap_or("hollow_box");
            let dirty = {
                let mut w = wf.world.write().unwrap();
                check_agent_region_for_args(&w, args)?;
                ops_geom::op_build_rotated(&mut w, args)?
            };
            let n = dirty.len();
            broadcast_workflow_dirty(&state, &wf, dirty, &format!("旋转构筑 {}", kind));
            Ok(text_ok(json!({ "ok": true, "world_id": wf.id, "kind": kind, "dirty_chunks": n })))
        }
        "ouranos_template" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let act = args
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("list")
                .trim()
                .to_lowercase();

            // Helper parsers for persistent 3D Asset Library options
            let parse_remap = |a: &Value| -> std::collections::HashMap<String, String> {
                let mut m = std::collections::HashMap::new();
                if let Some(obj) = a.get("palette_remap").and_then(|v| v.as_object()) {
                    for (k, v) in obj {
                        if let Some(vs) = v.as_str() {
                            m.insert(k.clone(), vs.to_string());
                        }
                    }
                }
                m
            };
            let parse_paste_opts = |a: &Value| -> crate::library::PasteAssetOptions {
                crate::library::PasteAssetOptions {
                    rotate_y: a.get("rotate_y").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                    mirror_x: a.get("mirror_x").and_then(|v| v.as_bool()).unwrap_or(false),
                    mirror_z: a.get("mirror_z").and_then(|v| v.as_bool()).unwrap_or(false),
                    use_anchor: a.get("use_anchor").and_then(|v| v.as_bool()).unwrap_or(true),
                    auto_ground: a.get("auto_ground").and_then(|v| v.as_bool()).unwrap_or(false),
                    skip_air: a.get("skip_air").and_then(|v| v.as_bool()).unwrap_or(true),
                    palette_remap: parse_remap(a),
                    foundation_block: a
                        .get("foundation_block")
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty()),
                    foundation_max_drop: a.get("foundation_max_drop").and_then(|v| v.as_i64()).unwrap_or(16) as i32,
                }
            };
            let loaded_mod_ns = || -> std::collections::HashSet<String> {
                let m = state.mods.read().unwrap();
                m.mods.iter().flat_map(|md| md.namespaces.iter().cloned()).collect()
            };
            let parse_tags = |a: &Value| -> Vec<String> {
                if let Some(arr) = a.get("tags").and_then(|v| v.as_array()) {
                    arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect()
                } else if let Some(s) = a.get("tags").and_then(|v| v.as_str()) {
                    s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()
                } else {
                    Vec::new()
                }
            };
            let parse_sockets = |a: &Value| -> Vec<crate::library::AssetSocket> {
                a.get("sockets")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|it| {
                                let pos_a = it.get("pos")?.as_array()?;
                                if pos_a.len() < 3 {
                                    return None;
                                }
                                Some(crate::library::AssetSocket {
                                    name: it.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                                    pos: [
                                        pos_a[0].as_i64().unwrap_or(0) as i32,
                                        pos_a[1].as_i64().unwrap_or(0) as i32,
                                        pos_a[2].as_i64().unwrap_or(0) as i32,
                                    ],
                                    dir: it.get("dir").and_then(|v| v.as_str()).unwrap_or("north").to_string(),
                                    kind: it.get("kind").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            };

            match act.as_str() {
                "seed_starter_library" | "install_starter_pack" => {
                    let overwrite = args.get("overwrite").and_then(|v| v.as_bool()).unwrap_or(false);
                    let installed = {
                        let m = state.mods.read().unwrap();
                        let mut lib = state.library.write().unwrap();
                        lib.install_starter_seeds(Some(&m), overwrite)?
                    };
                    let ids: Vec<String> = installed.iter().map(|a| a.id.clone()).collect();
                    let paths: Vec<String> = installed.iter().map(|a| a.tree_path.clone()).collect();
                    Ok(text_ok(json!({
                        "ok": true,
                        "action": "seed_starter_library",
                        "installed_count": installed.len(),
                        "installed_ids": ids,
                        "tree_paths": paths
                    })))
                }
                "study_library_cluster" => {
                    let target_k = args
                        .get("count")
                        .or_else(|| args.get("limit"))
                        .and_then(|v| v.as_u64())
                        .unwrap_or(5) as usize;
                    let want_preview = args.get("preview").and_then(|v| v.as_bool()).unwrap_or(false);
                    let sq = crate::library::AssetSearchQuery {
                        query: args.get("query").or_else(|| args.get("semantic_query")).and_then(|v| v.as_str()).map(|s| s.to_string()),
                        category: args.get("category").and_then(|v| v.as_str()).map(|s| s.to_string()),
                        tree_path: args.get("tree_path").and_then(|v| v.as_str()).map(|s| s.to_string()),
                        tags: args
                            .get("tags")
                            .and_then(|v| v.as_array())
                            .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                            .unwrap_or_default(),
                        max_size: None,
                        min_size: None,
                        vanilla_only: args.get("vanilla_only").and_then(|v| v.as_bool()).unwrap_or(false),
                        has_sockets: args.get("has_sockets").and_then(|v| v.as_bool()).unwrap_or(false),
                        socket_kind: args.get("socket_kind").and_then(|v| v.as_str()).map(|s| s.to_string()),
                        limit: 64,
                        offset: 0,
                    };
                    let (ids, rep) = {
                        let lib = state.library.read().unwrap();
                        lib.study_library_cluster(&sq, target_k)
                    };
                    if want_preview && !ids.is_empty() {
                        let lib = state.library.read().unwrap();
                        let (png_bytes, legend) = lib.render_contact_sheet(&ids)?;
                        let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
                        return Ok(json!({
                            "content": [
                                { "type": "image", "data": b64, "mimeType": "image/png" },
                                { "type": "text", "text": serde_json::to_string_pretty(&json!({ "legend": legend, "study": rep })).unwrap_or_default() }
                            ]
                        }));
                    }
                    Ok(text_ok(rep))
                }
                "perturb_prompt" => {
                    let raw_prompt = args
                        .get("prompt")
                        .or_else(|| args.get("query"))
                        .or_else(|| args.get("semantic_query"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let mut cfg = state.prompt_perturb.read().unwrap().clone();
                    if let Some(en) = args.get("perturb_prompt").and_then(|v| v.as_bool()) {
                        cfg.enabled = en;
                    }
                    if let Some(inten) = args.get("intensity").and_then(|v| v.as_f64()) {
                        cfg.intensity = (inten as f32).clamp(0.0, 1.0);
                    }
                    let seed_opt = args.get("seed").and_then(|v| v.as_u64());
                    let blank_opt = args.get("leave_blank_prob").and_then(|v| v.as_f64()).map(|v| v as f32);
                    let max_opt = args.get("max_slots").and_then(|v| v.as_u64()).map(|v| v as usize);
                    let res = crate::micro_details::perturb_prompt_chunks(
                        raw_prompt,
                        &cfg,
                        seed_opt,
                        blank_opt,
                        max_opt,
                    );
                    Ok(text_ok(res))
                }
                "study_cluster" | "induce_invariants" => {
                    let lib_dir = state.library.read().unwrap().library_dir.clone();
                    let all_recipes = crate::micro_details::all_detail_recipes_with_assets(
                        Some(&state.assets_dir),
                        &lib_dir,
                    );
                    let target_k = args
                        .get("count")
                        .or_else(|| args.get("limit"))
                        .and_then(|v| v.as_u64())
                        .unwrap_or(5) as usize;
                    let want_preview = args.get("preview").and_then(|v| v.as_bool()).unwrap_or(false);
                    let prompt_opt = args.get("prompt").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
                    let sem_q = args.get("semantic_query").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
                    let raw_q = args.get("query").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
                    let tp = args.get("tree_path").and_then(|v| v.as_str());
                    let sc = args.get("scale").and_then(|v| v.as_str());
                    let st = args.get("style").and_then(|v| v.as_str());
                    let mt = args.get("mount").and_then(|v| v.as_str());
                    let used_seed = args
                        .get("seed")
                        .and_then(|v| v.as_u64())
                        .unwrap_or_else(crate::micro_details::next_entropy_seed);
                    let eff_mc_ver = match args.get("mc_version").and_then(|v| v.as_str()) {
                        Some(raw) => McVersion::parse(raw).ok(),
                        None => Some(wf.world.read().unwrap().mc_version),
                    };

                    let mut pool: Vec<crate::micro_details::MicroDetailRecipe> = if let Some(q_str) = sem_q.or(prompt_opt) {
                        crate::vector_search::semantic_search_details(
                            &all_recipes,
                            q_str,
                            tp,
                            sc,
                            st,
                            mt,
                            None,
                            eff_mc_ver,
                            48,
                            Some(&state.assets_dir),
                            Some(&lib_dir),
                        )
                        .0
                    } else {
                        let params = crate::micro_details::DetailSearchParams {
                            tree_path: tp.map(|s| s.to_string()),
                            depth: 3,
                            scale: sc.map(|s| s.to_string()),
                            style: st.map(|s| s.to_string()),
                            mount: mt.map(|s| s.to_string()),
                            query: raw_q.map(|s| s.to_string()),
                            max_size: None,
                            mc_version: eff_mc_ver,
                            limit: 48,
                            offset: 0,
                        };
                        let res = crate::micro_details::search_detail_tree_over(&all_recipes, &params);
                        let matched_ids: Vec<String> = res["details"]
                            .as_array()
                            .map(|a| a.iter().filter_map(|d| d["id"].as_str().map(|s| s.to_string())).collect())
                            .unwrap_or_default();
                        let mut recs: Vec<crate::micro_details::MicroDetailRecipe> = matched_ids
                            .into_iter()
                            .filter_map(|rid| all_recipes.iter().find(|r| r.id == rid).cloned())
                            .collect();
                        if recs.len() < 2 {
                            if let Some(q_str) = raw_q.or(st).or(tp).filter(|s| !s.is_empty()) {
                                recs = crate::vector_search::semantic_search_details(
                                    &all_recipes,
                                    q_str,
                                    None,
                                    sc,
                                    None,
                                    mt,
                                    None,
                                    eff_mc_ver,
                                    48,
                                    Some(&state.assets_dir),
                                    Some(&lib_dir),
                                )
                                .0;
                            }
                        }
                        recs
                    };
                    if pool.is_empty() {
                        pool = all_recipes.iter().take(48).cloned().collect();
                    }

                    let ctx_label = prompt_opt
                        .or(sem_q)
                        .or(raw_q)
                        .or(tp)
                        .or(st)
                        .unwrap_or("general_architecture");
                    let (chosen_recs, mut study_rep) = crate::micro_details::study_detail_cluster_with_seed(
                        &pool,
                        target_k,
                        ctx_label,
                        Some(used_seed),
                    );

                    // v1.1.2 Default-ON zero-word-pool prompt chunk slot perturbation (override via `perturb_prompt=false` or Artismix slider)
                    let mut p_cfg = state.prompt_perturb.read().unwrap().clone();
                    if let Some(en) = args.get("perturb_prompt").and_then(|v| v.as_bool()) {
                        p_cfg.enabled = en;
                    }
                    if let Some(inten) = args.get("intensity").and_then(|v| v.as_f64()) {
                        p_cfg.intensity = (inten as f32).clamp(0.0, 1.0);
                    }
                    let blank_opt = args.get("leave_blank_prob").and_then(|v| v.as_f64()).map(|v| v as f32);
                    let max_opt = args.get("max_slots").and_then(|v| v.as_u64()).map(|v| v as usize);
                    if let Some(p_str) = prompt_opt.or(sem_q).or(raw_q) {
                        let p_rep = crate::micro_details::perturb_prompt_chunks(
                            p_str,
                            &p_cfg,
                            Some(used_seed),
                            blank_opt,
                            max_opt,
                        );
                        if let Some(obj) = study_rep.as_object_mut() {
                            obj.insert("prompt_perturbation".into(), p_rep);
                        }
                    } else if let Some(obj) = study_rep.as_object_mut() {
                        obj.insert("prompt_perturbation_config".into(), p_cfg.to_json());
                    }

                    if want_preview && !chosen_recs.is_empty() {
                        let remap = parse_remap(args);
                        let mods_g = state.mods.read().unwrap();
                        let (png_bytes, legend) = crate::micro_details::render_details_contact_sheet(
                            &chosen_recs,
                            &state.assets_dir,
                            Some(&*mods_g),
                            &remap,
                        )?;
                        let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
                        return Ok(json!({
                            "content": [
                                { "type": "image", "data": b64, "mimeType": "image/png" },
                                { "type": "text", "text": serde_json::to_string_pretty(&json!({ "legend": legend, "study": study_rep })).unwrap_or_default() }
                            ]
                        }));
                    }
                    Ok(text_ok(study_rep))
                }
                "save" => {
                    let bounds = if let Some(ba) = args.get("bounds").and_then(|v| v.as_array()) {
                        if ba.len() == 6 {
                            [
                                ba[0].as_i64().unwrap_or(0) as i32,
                                ba[1].as_i64().unwrap_or(0) as i32,
                                ba[2].as_i64().unwrap_or(0) as i32,
                                ba[3].as_i64().unwrap_or(0) as i32,
                                ba[4].as_i64().unwrap_or(0) as i32,
                                ba[5].as_i64().unwrap_or(0) as i32,
                            ]
                        } else {
                            return Err("bounds must be [x0,y0,z0,x1,y1,z1]".into());
                        }
                    } else if args.get("x0").is_some() && args.get("x1").is_some() {
                        [
                            args["x0"].as_i64().unwrap_or(0) as i32,
                            args.get("y0").and_then(|v| v.as_i64()).unwrap_or(64) as i32,
                            args.get("z0").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                            args["x1"].as_i64().unwrap_or(0) as i32,
                            args.get("y1").and_then(|v| v.as_i64()).unwrap_or(64) as i32,
                            args.get("z1").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                        ]
                    } else {
                        let w = wf.world.read().unwrap();
                        w.occupied_bounds().ok_or("World is empty and no bounds were specified")?
                    };
                    let anchor = args.get("anchor").and_then(|v| v.as_array()).and_then(|a| {
                        if a.len() == 3 {
                            Some([
                                a[0].as_i64().unwrap_or(0) as i32,
                                a[1].as_i64().unwrap_or(0) as i32,
                                a[2].as_i64().unwrap_or(0) as i32,
                            ])
                        } else {
                            None
                        }
                    });
                    let params = crate::library::SaveAssetParams {
                        id: args.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()),
                        name: args
                            .get("name")
                            .or_else(|| args.get("id"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("unnamed_asset")
                            .to_string(),
                        category: args
                            .get("category")
                            .and_then(|v| v.as_str())
                            .unwrap_or("structure")
                            .to_string(),
                        tree_path: args.get("tree_path").and_then(|v| v.as_str()).map(|s| s.to_string()),
                        tags: parse_tags(args),
                        description: args.get("description").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        anchor,
                        facing: args.get("facing").and_then(|v| v.as_str()).map(|s| s.to_string()),
                        sockets: parse_sockets(args),
                        trim_air: args.get("trim_air").and_then(|v| v.as_bool()).unwrap_or(true),
                    };
                    // Lock-order safe (no ABBA deadlock with library->world paths) & disk I/O off world lock!
                    let (staging, staged_params) = {
                        let w = wf.world.read().unwrap();
                        let mreg = state.mods.read().unwrap();
                        crate::library::AssetLibrary::extract_staged_from_world(
                            &state.assets_dir,
                            &w,
                            bounds,
                            params,
                            Some(&mreg),
                        )?
                    };
                    let meta = {
                        let mut lib = state.library.write().unwrap();
                        lib.persist_staged_world(&staging, staged_params)?
                    };
                    notify_library_updated(&state);
                    Ok(text_ok(json!({
                        "ok": true,
                        "saved": meta.id,
                        "thumb_url": format!("/api/library/thumb/{}", meta.id),
                        "asset": meta,
                    })))
                }
                "import_file" | "import_pack" => {
                    let path_s = args
                        .get("path")
                        .and_then(|v| v.as_str())
                        .ok_or("Missing required 'path' for import_file/import_pack")?
                        .trim()
                        .to_string();
                    let params = crate::library::SaveAssetParams {
                        id: args.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()),
                        name: args.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        category: args.get("category").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        tree_path: args.get("tree_path").and_then(|v| v.as_str()).map(|s| s.to_string()),
                        tags: parse_tags(args),
                        description: args.get("description").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        anchor: None,
                        facing: args.get("facing").and_then(|v| v.as_str()).map(|s| s.to_string()),
                        sockets: parse_sockets(args),
                        trim_air: args.get("trim_air").and_then(|v| v.as_bool()).unwrap_or(true),
                    };
                    let lib_arc = state.library.clone();
                    let mods_arc = state.mods.clone();
                    let imported = tokio::task::spawn_blocking(move || {
                        let mreg = mods_arc.read().unwrap();
                        let mut lib = lib_arc.write().unwrap();
                        lib.import_from_path(Path::new(&path_s), params, Some(&mreg))
                    })
                    .await
                    .map_err(|e| format!("Library import worker failed: {}", e))??;
                    notify_library_updated(&state);
                    Ok(text_ok(json!({
                        "ok": true,
                        "imported_count": imported.len(),
                        "assets": imported,
                    })))
                }
                "search" => {
                    let parse_i3 = |k: &str| -> Option<[i32; 3]> {
                        args.get(k).and_then(|v| v.as_array()).and_then(|a| {
                            if a.len() == 3 {
                                Some([
                                    a[0].as_i64().unwrap_or(0) as i32,
                                    a[1].as_i64().unwrap_or(0) as i32,
                                    a[2].as_i64().unwrap_or(0) as i32,
                                ])
                            } else {
                                None
                            }
                        })
                    };
                    let sem_q = args.get("semantic_query").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
                    let use_emb = args.get("use_embedding").and_then(|v| v.as_bool()).unwrap_or(false);
                    let raw_q = args.get("query").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
                    let lib = state.library.read().unwrap();
                    let tp_arg = args.get("tree_path").and_then(|v| v.as_str());
                    let (resolved_tp, tp_corrected) = match tp_arg {
                        Some(raw) if !raw.trim().is_empty() => {
                            let (r, c) = lib.resolve_asset_tree_path(raw);
                            (Some(r), c)
                        }
                        Some(_) => (Some(String::new()), false),
                        None => (None, false),
                    };
                    let depth = args.get("depth").and_then(|v| v.as_u64()).unwrap_or(3) as usize;
                    let tree_toc = lib.build_asset_tree(resolved_tp.as_deref().unwrap_or(""), depth);
                    if let Some(emb_q) = sem_q.or_else(|| if use_emb { raw_q } else { None }) {
                        let all_meta: Vec<&crate::library::AssetMeta> = lib.index.values().collect();
                        let lim = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(20) as usize;
                        let hits = crate::vector_search::semantic_search_library_assets(
                            &all_meta,
                            emb_q,
                            lim,
                            Some(&state.assets_dir),
                            Some(&lib.library_dir),
                        );
                        let ranked: Vec<Value> = hits.into_iter().map(|(_, v)| v).collect();
                        return Ok(text_ok(json!({
                            "ok": true,
                            "mode": "library_hybrid_vector_search",
                            "query": emb_q,
                            "total_library": lib.index.len(),
                            "matched": ranked.len(),
                            "categories": lib.categories(),
                            "tree": tree_toc,
                            "results": ranked,
                        })));
                    }
                    let sq = crate::library::AssetSearchQuery {
                        query: raw_q.map(|s| s.to_string()),
                        category: args.get("category").and_then(|v| v.as_str()).map(|s| s.to_string()),
                        tree_path: resolved_tp.clone(),
                        tags: parse_tags(args),
                        max_size: parse_i3("max_size"),
                        min_size: parse_i3("min_size"),
                        vanilla_only: args.get("vanilla_only").and_then(|v| v.as_bool()).unwrap_or(false),
                        has_sockets: args.get("has_sockets").and_then(|v| v.as_bool()).unwrap_or(false),
                        socket_kind: args.get("socket_kind").and_then(|v| v.as_str()).map(|s| s.to_string()),
                        limit: args.get("limit").and_then(|v| v.as_u64()).unwrap_or(40) as usize,
                        offset: args.get("offset").and_then(|v| v.as_u64()).unwrap_or(0) as usize,
                    };
                    let items = lib.search(&sq);
                    if items.is_empty() {
                        if let Some(q_str) = raw_q {
                            let all_meta: Vec<&crate::library::AssetMeta> = lib.index.values().collect();
                            let hits = crate::vector_search::semantic_search_library_assets(
                                &all_meta,
                                q_str,
                                sq.limit.min(20),
                                Some(&state.assets_dir),
                                Some(&lib.library_dir),
                            );
                            if !hits.is_empty() {
                                let ranked: Vec<Value> = hits.into_iter().map(|(_, v)| v).collect();
                                return Ok(text_ok(json!({
                                    "ok": true,
                                    "mode": "library_hybrid_vector_rescue",
                                    "query": q_str,
                                    "total_library": lib.index.len(),
                                    "matched": ranked.len(),
                                    "categories": lib.categories(),
                                    "tree": tree_toc,
                                    "results": ranked,
                                })));
                            }
                        }
                    }
                    let mut out_json = json!({
                        "ok": true,
                        "total_library": lib.index.len(),
                        "matched": items.len(),
                        "categories": lib.categories(),
                        "tree": tree_toc,
                        "assets": items,
                    });
                    if tp_corrected {
                        if let Some(ref rtp) = resolved_tp {
                            out_json["resolved_path"] = json!(rtp);
                        }
                    }
                    Ok(text_ok(out_json))
                }
                "inspect" => {
                    let key = args
                        .get("id")
                        .or_else(|| args.get("name"))
                        .and_then(|v| v.as_str())
                        .ok_or("inspect requires 'id' or 'name'")?;
                    let lib = state.library.read().unwrap();
                    let meta = lib
                        .get(key)
                        .cloned()
                        .ok_or_else(|| format!("Asset '{}' not found in library", key))?;
                    Ok(text_ok(json!({
                        "ok": true,
                        "thumb_url": format!("/api/library/thumb/{}", meta.id),
                        "asset": meta,
                    })))
                }
                "preview" => {
                    let lib = state.library.read().unwrap();
                    let ids: Vec<String> = if let Some(arr) = args.get("ids").and_then(|v| v.as_array()) {
                        arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect()
                    } else if let Some(single) = args.get("id").or_else(|| args.get("name")).and_then(|v| v.as_str()) {
                        vec![single.to_string()]
                    } else {
                        let sq = crate::library::AssetSearchQuery {
                            query: args.get("query").and_then(|v| v.as_str()).map(|s| s.to_string()),
                            category: args.get("category").and_then(|v| v.as_str()).map(|s| s.to_string()),
                            tree_path: args.get("tree_path").and_then(|v| v.as_str()).map(|s| s.to_string()),
                            tags: parse_tags(args),
                            vanilla_only: args.get("vanilla_only").and_then(|v| v.as_bool()).unwrap_or(false),
                            has_sockets: args.get("has_sockets").and_then(|v| v.as_bool()).unwrap_or(false),
                            limit: args.get("limit").and_then(|v| v.as_u64()).unwrap_or(9).min(9) as usize,
                            ..Default::default()
                        };
                        lib.search(&sq).into_iter().map(|m| m.id).collect()
                    };
                    let (png_bytes, legend) = lib.render_contact_sheet(&ids)?;
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
                    Ok(json!({
                        "content": [
                            { "type": "image", "data": b64, "mimeType": "image/png" },
                            {
                                "type": "text",
                                "text": serde_json::to_string_pretty(&json!({
                                    "ok": true,
                                    "preview_count": legend.len(),
                                    "legend": legend,
                                })).unwrap_or_default()
                            }
                        ]
                    }))
                }
                "snap" => {
                    let key = args
                        .get("id")
                        .or_else(|| args.get("name"))
                        .and_then(|v| v.as_str())
                        .ok_or("snap requires 'id' or 'name'")?;
                    let tpos_a = args
                        .get("target_pos")
                        .and_then(|v| v.as_array())
                        .filter(|a| a.len() == 3)
                        .ok_or("snap requires target_pos: [x, y, z]")?;
                    let target_pos = [
                        tpos_a[0].as_i64().unwrap_or(0) as i32,
                        tpos_a[1].as_i64().unwrap_or(64) as i32,
                        tpos_a[2].as_i64().unwrap_or(0) as i32,
                    ];
                    let target_dir = args
                        .get("target_dir")
                        .and_then(|v| v.as_str())
                        .ok_or("snap requires target_dir ('north'|'south'|'east'|'west'|'up'|'down')")?;
                    let sock_name = args.get("socket_name").and_then(|v| v.as_str());
                    let sock_kind = args.get("socket_kind").and_then(|v| v.as_str());
                    let opts = parse_paste_opts(args);
                    let avail_ns = loaded_mod_ns();
                    let (rep, dirty, all_de, info) = {
                        let lib = state.library.read().unwrap();
                        let mut w = wf.world.write().unwrap();
                        check_agent_region_for_args(&w, args)?;
                        let (r, d) = lib.snap_asset_to_socket(
                            &mut w,
                            key,
                            target_pos,
                            target_dir,
                            sock_name,
                            sock_kind,
                            opts,
                            Some(&avail_ns),
                        )?;
                        (r, d, w.display_entities.clone(), w.info())
                    };
                    if !dirty.is_empty() {
                        broadcast_workflow_dirty(&state, &wf, dirty, &format!("接口拼接资产 {}", rep.asset_name));
                    }
                    if rep.display_entities_placed > 0 {
                        let _ = wf.tx_ws.send(WsEvent::Text(
                            json!({
                                "type": "display_entities_updated",
                                "world_id": wf.id,
                                "display_entities": all_de,
                                "info": info,
                            })
                            .to_string(),
                        ));
                    }
                    Ok(text_ok(serde_json::to_value(rep).unwrap()))
                }
                "scatter" => {
                    let asset_ids: Vec<String> = if let Some(arr) = args.get("assets").or_else(|| args.get("ids")).and_then(|v| v.as_array()) {
                        arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect()
                    } else if args.get("category").is_some() || args.get("tree_path").is_some() {
                        let lib = state.library.read().unwrap();
                        lib.search(&crate::library::AssetSearchQuery {
                            category: args.get("category").and_then(|v| v.as_str()).map(|s| s.to_string()),
                            tree_path: args.get("tree_path").and_then(|v| v.as_str()).map(|s| s.to_string()),
                            tags: parse_tags(args),
                            limit: 32,
                            ..Default::default()
                        })
                        .into_iter()
                        .map(|m| m.id)
                        .collect()
                    } else if let Some(single) = args.get("id").or_else(|| args.get("name")).and_then(|v| v.as_str()) {
                        vec![single.to_string()]
                    } else {
                        Vec::new()
                    };
                    if asset_ids.is_empty() {
                        return Err("scatter requires 'assets' array (or 'category'/'id')".into());
                    }
                    let region = if args.get("x0").is_some() && args.get("x1").is_some() {
                        [
                            args["x0"].as_i64().unwrap_or(-32) as i32,
                            args.get("z0").and_then(|v| v.as_i64()).unwrap_or(-32) as i32,
                            args["x1"].as_i64().unwrap_or(32) as i32,
                            args.get("z1").and_then(|v| v.as_i64()).unwrap_or(32) as i32,
                        ]
                    } else {
                        let cx = args.get("cx").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                        let cz = args.get("cz").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                        let rx = args.get("rx").and_then(|v| v.as_i64()).unwrap_or(48) as i32;
                        let rz = args.get("rz").and_then(|v| v.as_i64()).unwrap_or(rx as i64) as i32;
                        [cx - rx, cz - rz, cx + rx, cz + rz]
                    };
                    let min_spacing = args.get("min_spacing").and_then(|v| v.as_i64()).unwrap_or(8) as i32;
                    let count = args.get("count").and_then(|v| v.as_u64()).unwrap_or(24) as usize;
                    let random_rotate = args.get("random_rotate").and_then(|v| v.as_bool()).unwrap_or(true);
                    let random_mirror = args.get("random_mirror").and_then(|v| v.as_bool()).unwrap_or(false);
                    let max_slope = args.get("max_slope").and_then(|v| v.as_i64()).unwrap_or(4) as i32;
                    let exclude_water = args.get("exclude_water").and_then(|v| v.as_bool()).unwrap_or(true);
                    let allowed_biomes: Vec<String> = args
                        .get("allowed_biomes")
                        .and_then(|v| v.as_array())
                        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                        .unwrap_or_default();
                    let seed = args.get("seed").and_then(|v| v.as_u64()).unwrap_or(42);
                    let opts = parse_paste_opts(args);
                    let avail_ns = loaded_mod_ns();

                    let (rep, dirty, all_de, info) = {
                        let lib = state.library.read().unwrap();
                        let mut w = wf.world.write().unwrap();
                        check_agent_region_for_args(&w, args)?;
                        let (r, d) = lib.scatter_assets_in_world(
                            &mut w,
                            &asset_ids,
                            region,
                            min_spacing,
                            count,
                            random_rotate,
                            random_mirror,
                            max_slope,
                            exclude_water,
                            &allowed_biomes,
                            &opts,
                            seed,
                            Some(&avail_ns),
                        )?;
                        (r, d, w.display_entities.clone(), w.info())
                    };
                    if !dirty.is_empty() {
                        broadcast_workflow_dirty(&state, &wf, dirty, "批量自然散布资产变体");
                    }
                    if rep.get("display_entities_placed").and_then(|v| v.as_u64()).unwrap_or(0) > 0 {
                        let _ = wf.tx_ws.send(WsEvent::Text(
                            json!({
                                "type": "display_entities_updated",
                                "world_id": wf.id,
                                "display_entities": all_de,
                                "info": info,
                            })
                            .to_string(),
                        ));
                    }
                    Ok(text_ok(rep))
                }
                "export_pack" => {
                    let pack_name = args
                        .get("pack_name")
                        .or_else(|| args.get("name"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("ouranos_assets");
                    let cat = args
                        .get("tree_path")
                        .or_else(|| args.get("category"))
                        .and_then(|v| v.as_str());
                    let ids_opt: Option<Vec<String>> = args
                        .get("ids")
                        .and_then(|v| v.as_array())
                        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect());
                    let (filename, path, cnt) = {
                        let lib = state.library.read().unwrap();
                        lib.export_pack_zip(pack_name, cat, ids_opt.as_deref(), &state.exports_dir)?
                    };
                    Ok(text_ok(json!({
                        "ok": true,
                        "filename": filename,
                        "path": path.to_string_lossy(),
                        "download_url": format!("/api/download/{}", filename),
                        "asset_count": cnt,
                    })))
                }
                "delete_asset" => {
                    let key = args
                        .get("id")
                        .or_else(|| args.get("name"))
                        .and_then(|v| v.as_str())
                        .ok_or("delete_asset requires 'id' or 'name'")?;
                    let ok = state.library.write().unwrap().delete(key)?;
                    if ok {
                        notify_library_updated(&state);
                    }
                    Ok(text_ok(json!({ "ok": ok, "deleted": key })))
                }
                "search_details" => {
                    let max_size = args
                        .get("max_size")
                        .and_then(|v| v.as_array())
                        .filter(|a| a.len() == 3)
                        .map(|a| [
                            a[0].as_i64().unwrap_or(99) as i32,
                            a[1].as_i64().unwrap_or(99) as i32,
                            a[2].as_i64().unwrap_or(99) as i32,
                        ]);
                    let lib_dir = state.library.read().unwrap().library_dir.clone();
                    let all_recipes = crate::micro_details::all_detail_recipes_with_assets(
                        Some(&state.assets_dir),
                        &lib_dir,
                    );
                    let sem_q = args.get("semantic_query").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
                    let use_emb = args.get("use_embedding").and_then(|v| v.as_bool()).unwrap_or(false);
                    let raw_q = args.get("query").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
                    let want_preview = args.get("preview").and_then(|v| v.as_bool()).unwrap_or(false);
                    let lim = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(24) as usize;
                    let off = args.get("offset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                    let tp = args.get("tree_path").and_then(|v| v.as_str());
                    let sc = args.get("scale").and_then(|v| v.as_str());
                    let st = args.get("style").and_then(|v| v.as_str());
                    let mt = args.get("mount").and_then(|v| v.as_str());
                    let eff_mc_ver = match args.get("mc_version").and_then(|v| v.as_str()) {
                        Some(raw) => McVersion::parse(raw).ok(),
                        None => Some(wf.world.read().unwrap().mc_version),
                    };

                    if let Some(emb_q) = sem_q.or_else(|| if use_emb { raw_q } else { None }) {
                        let (top_recs, mut rep) = crate::vector_search::semantic_search_details(
                            &all_recipes,
                            emb_q,
                            tp,
                            sc,
                            st,
                            mt,
                            max_size,
                            eff_mc_ver,
                            lim,
                            Some(&state.assets_dir),
                            Some(&lib_dir),
                        );
                        if args.get("induce_invariants").and_then(|v| v.as_bool()).unwrap_or(false) && top_recs.len() >= 2 {
                            let (_, study_rep) = crate::micro_details::study_detail_cluster(&top_recs, 5, emb_q);
                            rep["cluster_study"] = study_rep;
                        }
                        if want_preview && !top_recs.is_empty() {
                            let remap = parse_remap(args);
                            let mods_g = state.mods.read().unwrap();
                            let (png_bytes, legend) = crate::micro_details::render_details_contact_sheet(
                                &top_recs,
                                &state.assets_dir,
                                Some(&*mods_g),
                                &remap,
                            )?;
                            let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
                            return Ok(json!({
                                "content": [
                                    { "type": "image", "data": b64, "mimeType": "image/png" },
                                    { "type": "text", "text": serde_json::to_string_pretty(&json!({ "legend": legend, "search": rep })).unwrap_or_default() }
                                ]
                            }));
                        }
                        return Ok(text_ok(rep));
                    }

                    let params = crate::micro_details::DetailSearchParams {
                        tree_path: tp.map(|s| s.to_string()),
                        depth: args.get("depth").and_then(|v| v.as_u64()).unwrap_or(2) as usize,
                        scale: sc.map(|s| s.to_string()),
                        style: st.map(|s| s.to_string()),
                        mount: mt.map(|s| s.to_string()),
                        query: raw_q.map(|s| s.to_string()),
                        max_size,
                        mc_version: eff_mc_ver,
                        limit: lim,
                        offset: off,
                    };
                    let mut res = crate::micro_details::search_detail_tree_over(&all_recipes, &params);
                    // Automatic zero-hit semantic vector rescue (built-in progressive relaxation avoids strict-filter deadlock!)
                    if res["total_matched"].as_u64().unwrap_or(0) == 0 {
                        if let Some(q_str) = raw_q {
                            let (_, vrep) = crate::vector_search::semantic_search_details(
                                &all_recipes,
                                q_str,
                                tp,
                                sc,
                                st,
                                mt,
                                max_size,
                                eff_mc_ver,
                                lim,
                                Some(&state.assets_dir),
                                Some(&lib_dir),
                            );
                            if vrep["total_matched"].as_u64().unwrap_or(0) > 0 {
                                res = vrep;
                            }
                        }
                    }
                    let want_induce = args.get("induce_invariants").and_then(|v| v.as_bool()).unwrap_or(false);
                    if want_induce {
                        let matched_ids: Vec<String> = res["details"]
                            .as_array()
                            .map(|a| a.iter().filter_map(|d| d["id"].as_str().map(|s| s.to_string())).collect())
                            .unwrap_or_default();
                        let pool_recs: Vec<crate::micro_details::MicroDetailRecipe> = matched_ids
                            .into_iter()
                            .filter_map(|rid| all_recipes.iter().find(|r| r.id == rid).cloned())
                            .collect();
                        if pool_recs.len() >= 2 {
                            let ctx = raw_q.or(tp).or(st).unwrap_or("search_details");
                            let (_, study_rep) = crate::micro_details::study_detail_cluster(&pool_recs, 5, ctx);
                            res["cluster_study"] = study_rep;
                        }
                    }
                    if want_preview {
                        let matched_ids: Vec<String> = res["details"]
                            .as_array()
                            .map(|a| a.iter().filter_map(|d| d["id"].as_str().map(|s| s.to_string())).collect())
                            .unwrap_or_default();
                        let top_recs: Vec<crate::micro_details::MicroDetailRecipe> = matched_ids
                            .into_iter()
                            .filter_map(|rid| all_recipes.iter().find(|r| r.id == rid).cloned())
                            .take(9)
                            .collect();
                        if !top_recs.is_empty() {
                            let remap = parse_remap(args);
                            let mods_g = state.mods.read().unwrap();
                            let (png_bytes, legend) = crate::micro_details::render_details_contact_sheet(
                                &top_recs,
                                &state.assets_dir,
                                Some(&*mods_g),
                                &remap,
                            )?;
                            let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
                            return Ok(json!({
                                "content": [
                                    { "type": "image", "data": b64, "mimeType": "image/png" },
                                    { "type": "text", "text": serde_json::to_string_pretty(&json!({ "legend": legend, "search": res })).unwrap_or_default() }
                                ]
                            }));
                        }
                    }
                    Ok(text_ok(res))
                }
                "preview_details" => {
                    let lib_dir = state.library.read().unwrap().library_dir.clone();
                    let all = crate::micro_details::all_detail_recipes_with_assets(
                        Some(&state.assets_dir),
                        &lib_dir,
                    );
                    let remap = parse_remap(args);
                    let sem_q = args.get("semantic_query").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
                    let mt = args.get("mount").and_then(|v| v.as_str());
                    let eff_mc_ver = match args.get("mc_version").and_then(|v| v.as_str()) {
                        Some(raw) => McVersion::parse(raw).ok(),
                        None => Some(wf.world.read().unwrap().mc_version),
                    };
                    let chosen: Vec<crate::micro_details::MicroDetailRecipe> = if let Some(arr) = args.get("ids").and_then(|v| v.as_array()) {
                        let req_ids: Vec<String> = arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect();
                        req_ids
                            .into_iter()
                            .filter_map(|rid| all.iter().find(|r| r.id == rid).cloned())
                            .take(9)
                            .collect()
                    } else if let Some(single) = args.get("id").or_else(|| args.get("name")).and_then(|v| v.as_str()) {
                        all.into_iter().filter(|r| r.id == single).take(1).collect()
                    } else if let Some(sq) = sem_q {
                        crate::vector_search::semantic_search_details(
                            &all,
                            sq,
                            args.get("tree_path").and_then(|v| v.as_str()),
                            args.get("scale").and_then(|v| v.as_str()),
                            args.get("style").and_then(|v| v.as_str()),
                            mt,
                            None,
                            eff_mc_ver,
                            args.get("limit").and_then(|v| v.as_u64()).unwrap_or(9).min(9) as usize,
                            Some(&state.assets_dir),
                            Some(&lib_dir),
                        )
                        .0
                    } else {
                        let params = crate::micro_details::DetailSearchParams {
                            tree_path: args.get("tree_path").and_then(|v| v.as_str()).map(|s| s.to_string()),
                            depth: 2,
                            scale: args.get("scale").and_then(|v| v.as_str()).map(|s| s.to_string()),
                            style: args.get("style").and_then(|v| v.as_str()).map(|s| s.to_string()),
                            mount: mt.map(|s| s.to_string()),
                            query: args.get("query").and_then(|v| v.as_str()).map(|s| s.to_string()),
                            max_size: None,
                            mc_version: eff_mc_ver,
                            limit: args.get("limit").and_then(|v| v.as_u64()).unwrap_or(9).min(9) as usize,
                            offset: 0,
                        };
                        let res = crate::micro_details::search_detail_tree_over(&all, &params);
                        let matched_ids: Vec<String> = res["details"]
                            .as_array()
                            .map(|a| a.iter().filter_map(|d| d["id"].as_str().map(|s| s.to_string())).collect())
                            .unwrap_or_default();
                        if matched_ids.is_empty() {
                            all.into_iter().take(9).collect()
                        } else {
                            matched_ids
                                .into_iter()
                                .filter_map(|rid| all.iter().find(|r| r.id == rid).cloned())
                                .take(9)
                                .collect()
                        }
                    };
                    let mods_g = state.mods.read().unwrap();
                    let (png_bytes, legend) = crate::micro_details::render_details_contact_sheet(
                        &chosen,
                        &state.assets_dir,
                        Some(&*mods_g),
                        &remap,
                    )?;
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
                    Ok(json!({
                        "content": [
                            { "type": "image", "data": b64, "mimeType": "image/png" },
                            {
                                "type": "text",
                                "text": serde_json::to_string_pretty(&json!({
                                    "ok": true,
                                    "preview_count": legend.len(),
                                    "palette_remap": remap,
                                    "legend": legend,
                                })).unwrap_or_default()
                            }
                        ]
                    }))
                }
                "place_detail" => {
                    let mut targets: Vec<(i32, i32, i32, i32)> = Vec::new();
                    if let Some(arr) = args.get("positions").and_then(|v| v.as_array()) {
                        for it in arr {
                            if let Some(a) = it.as_array() {
                                if a.len() >= 3 {
                                    let ex_r = a.get(3).and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                                    targets.push((
                                        a[0].as_i64().unwrap_or(0) as i32,
                                        a[1].as_i64().unwrap_or(64) as i32,
                                        a[2].as_i64().unwrap_or(0) as i32,
                                        ex_r,
                                    ));
                                }
                            }
                        }
                    }
                    if targets.is_empty() {
                        targets.push((
                            args.get("x").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                            args.get("y").and_then(|v| v.as_i64()).unwrap_or(64) as i32,
                            args.get("z").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                            0,
                        ));
                    }

                    let (det_id, det_name, det_mount, voxels, size, anchor) = if let Some(varr) = args.get("voxels").and_then(|v| v.as_array()) {
                        let mut vx = Vec::new();
                        let (mut mx, mut my, mut mz) = (0i32, 0i32, 0i32);
                        for it in varr {
                            let x = it.get("x").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                            let y = it.get("y").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                            let z = it.get("z").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                            let b = it.get("block").and_then(|v| v.as_str()).unwrap_or("stone").to_string();
                            mx = mx.max(x);
                            my = my.max(y);
                            mz = mz.max(z);
                            vx.push(crate::micro_details::DetailVoxel { x, y, z, block: b });
                        }
                        let sz = [mx + 1, my + 1, mz + 1];
                        let id = args.get("id").and_then(|v| v.as_str()).unwrap_or("custom_detail").to_string();
                        let nm = args.get("name").and_then(|v| v.as_str()).unwrap_or(&id).to_string();
                        let mt = args.get("mount").and_then(|v| v.as_str()).unwrap_or("floor").to_string();
                        (id, nm, mt, vx, sz, [sz[0] / 2, 0, sz[2] / 2])
                    } else {
                        let key = args
                            .get("id")
                            .or_else(|| args.get("name"))
                            .and_then(|v| v.as_str())
                            .ok_or("place_detail requires 'id' (from search_details) or custom 'voxels'")?;
                        let lib_dir = state.library.read().unwrap().library_dir.clone();
                        let rec = crate::micro_details::all_detail_recipes_with_assets(
                            Some(&state.assets_dir),
                            &lib_dir,
                        )
                            .into_iter()
                            .find(|r| r.id == key)
                            .ok_or_else(|| format!("Micro-detail '{}' not found (run action='search_details' to browse tree)", key))?;
                        let mt = args
                            .get("mount")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string())
                            .unwrap_or(rec.mount);
                        (rec.id, rec.name_zh, mt, rec.voxels, rec.size, rec.anchor)
                    };

                    let opts = crate::micro_details::PlaceDetailOptions {
                        rotate_y: args.get("rotate_y").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                        mirror_x: args.get("mirror_x").and_then(|v| v.as_bool()).unwrap_or(false),
                        mirror_z: args.get("mirror_z").and_then(|v| v.as_bool()).unwrap_or(false),
                        auto_ground: args.get("auto_ground").and_then(|v| v.as_bool()).unwrap_or(false),
                        mount: det_mount,
                        palette_remap: parse_remap(args),
                        auto_resolve: args.get("auto_resolve").and_then(|v| v.as_bool()).unwrap_or(false),
                    };

                    let (rep, dirty) = {
                        let mut w = wf.world.write().unwrap();
                        check_agent_region_for_args(&w, args)?;
                        crate::micro_details::place_detail_voxels(
                            &mut w,
                            &det_id,
                            &det_name,
                            &voxels,
                            size,
                            anchor,
                            &targets,
                            &opts,
                        )?
                    };
                    if !dirty.is_empty() {
                        broadcast_workflow_dirty(&state, &wf, dirty, &format!("放置微结构: {}", det_name));
                    }
                    Ok(text_ok(json!(rep)))
                }
                "assemble_detail" => {
                    let query = args.get("query").or_else(|| args.get("description")).and_then(|v| v.as_str()).unwrap_or("");
                    let scale = args.get("scale").and_then(|v| v.as_str()).unwrap_or("micro");
                    let color = args.get("color").and_then(|v| v.as_str());
                    let slots: Vec<String> = args
                        .get("slots")
                        .and_then(|v| v.as_array())
                        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                        .unwrap_or_default();
                    let count = args.get("count").and_then(|v| v.as_u64()).unwrap_or(4) as usize;
                    let seed = args.get("seed").and_then(|v| v.as_u64()).unwrap_or(42);
                    let want_preview = args.get("preview").and_then(|v| v.as_bool()).unwrap_or(false);
                    let remap = parse_remap(args);
                    let max_size = args
                        .get("max_size")
                        .and_then(|v| v.as_array())
                        .filter(|a| a.len() == 3)
                        .map(|a| [
                            a[0].as_i64().unwrap_or(99) as i32,
                            a[1].as_i64().unwrap_or(99) as i32,
                            a[2].as_i64().unwrap_or(99) as i32,
                        ]);
                    let wf_mc_ver = match args.get("mc_version").and_then(|v| v.as_str()) {
                        Some(raw) => McVersion::parse(raw).ok(),
                        None => Some(wf.world.read().unwrap().mc_version),
                    };

                    let (lib_dir, user_lib_hits) = {
                        let lib_g = state.library.read().unwrap();
                        let dir = lib_g.library_dir.clone();
                        let mut lib_recs: Vec<Value> = Vec::new();
                        if !query.trim().is_empty() {
                            let all_assets: Vec<&crate::library::AssetMeta> = lib_g.index.values().collect();
                            let sem_hits = crate::vector_search::semantic_search_library_assets(
                                &all_assets,
                                query,
                                3,
                                Some(&state.assets_dir),
                                Some(&dir),
                            );
                            for (sim, val) in sem_hits {
                                if sim >= 0.28 {
                                    lib_recs.push(val);
                                }
                            }
                        }
                        (dir, lib_recs)
                    };

                    // Item 6: Pre-synthesis recall over built-in recipes + user persistent library!
                    let mut builtin_recs: Vec<Value> = Vec::new();
                    if !query.trim().is_empty() {
                        let all_builtin = crate::micro_details::all_detail_recipes_with_assets(
                            Some(&state.assets_dir),
                            &lib_dir,
                        );
                        let (_top, rep) = crate::vector_search::semantic_search_details(
                            &all_builtin,
                            query,
                            None,
                            None,
                            None,
                            None,
                            max_size,
                            wf_mc_ver,
                            3,
                            Some(&state.assets_dir),
                            Some(&lib_dir),
                        );
                        if let Some(arr) = rep.get("details").and_then(|v| v.as_array()) {
                            for item in arr {
                                if item.get("similarity").and_then(|v| v.as_f64()).unwrap_or(0.0) >= 0.28 {
                                    builtin_recs.push(item.clone());
                                }
                            }
                        }
                    }

                    let mods_g = state.mods.read().unwrap();
                    let aff = crate::affordance::get_or_build_index(&*mods_g, &state.assets_dir, &lib_dir);
                    let (candidates, mut meta) = crate::micro_details::assemble_detail_candidates(
                        &aff,
                        query,
                        scale,
                        color,
                        &slots,
                        count,
                        seed,
                        wf_mc_ver,
                        max_size,
                    );
                    if !builtin_recs.is_empty() || !user_lib_hits.is_empty() {
                        meta["recommended_existing"] = json!({
                            "builtin_recipes": builtin_recs,
                            "user_library_assets": user_lib_hits,
                            "hint": "Prefer stamping proven existing recipes/assets directly via `place_detail`/`paste` when they already fit your design!"
                        });
                    }
                    if want_preview && !candidates.is_empty() {
                        let (png_bytes, legend) = crate::micro_details::render_details_contact_sheet(
                            &candidates,
                            &state.assets_dir,
                            Some(&*mods_g),
                            &remap,
                        )?;
                        let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
                        Ok(json!({
                            "content": [
                                { "type": "image", "data": b64, "mimeType": "image/png" },
                                {
                                    "type": "text",
                                    "text": serde_json::to_string_pretty(&json!({
                                        "ok": true,
                                        "mode": "level2_reverse_slot_assembly",
                                        "legend": legend,
                                        "result": meta,
                                    })).unwrap_or_default()
                                }
                            ]
                        }))
                    } else {
                        Ok(text_ok(json!({
                            "ok": true,
                            "mode": "level2_reverse_slot_assembly",
                            "result": meta,
                            "tip": "Pass `preview=true` for a numbered GPU Contact Sheet PNG, or place any candidate via `action='place_detail'` with its `voxels` array!"
                        })))
                    }
                }
                "discover_combos" => {
                    let mode = args.get("mode").and_then(|v| v.as_str()).unwrap_or("vertical_stack");
                    let color = args.get("color").and_then(|v| v.as_str());
                    let count = args.get("count").and_then(|v| v.as_u64()).unwrap_or(6) as usize;
                    let seed = args.get("seed").and_then(|v| v.as_u64()).unwrap_or(42);
                    let want_preview = args.get("preview").and_then(|v| v.as_bool()).unwrap_or(false);
                    let remap = parse_remap(args);
                    let wf_mc_ver = match args.get("mc_version").and_then(|v| v.as_str()) {
                        Some(raw) => McVersion::parse(raw).ok(),
                        None => Some(wf.world.read().unwrap().mc_version),
                    };

                    let lib_dir = state.library.read().unwrap().library_dir.clone();
                    let mods_g = state.mods.read().unwrap();
                    let aff = crate::affordance::get_or_build_index(&*mods_g, &state.assets_dir, &lib_dir);
                    let combos = crate::micro_details::discover_constrained_combos(&aff, mode, color, count, seed, wf_mc_ver);
                    if want_preview && !combos.is_empty() {
                        let (png_bytes, legend) = crate::micro_details::render_details_contact_sheet(
                            &combos,
                            &state.assets_dir,
                            Some(&*mods_g),
                            &remap,
                        )?;
                        let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
                        Ok(json!({
                            "content": [
                                { "type": "image", "data": b64, "mimeType": "image/png" },
                                {
                                    "type": "text",
                                    "text": serde_json::to_string_pretty(&json!({
                                        "ok": true,
                                        "mode": "level2_constrained_discovery",
                                        "discovery_mode": mode,
                                        "legend": legend,
                                        "combos": combos,
                                    })).unwrap_or_default()
                                }
                            ]
                        }))
                    } else {
                        Ok(text_ok(json!({
                            "ok": true,
                            "mode": "level2_constrained_discovery",
                            "discovery_mode": mode,
                            "combos": combos,
                            "tip": "Pass `preview=true` to visually inspect all discovered sculpted non-full combos on a numbered Contact Sheet PNG, then place favorites via `action='place_detail'` or `action='save'` into `<root>/library/`!"
                        })))
                    }
                }
                "paste" => {
                    let force_lib = args.get("library").and_then(|v| v.as_bool()).unwrap_or(false)
                        || args.get("id").is_some();
                    let key = args
                        .get("id")
                        .or_else(|| args.get("name"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim();
                    let in_session_exists = if force_lib {
                        false
                    } else {
                        wf.world.read().unwrap().templates.contains_key(key)
                    };
                    let in_lib_exists = !key.is_empty() && state.library.read().unwrap().get(key).is_some();

                    if !in_session_exists && in_lib_exists {
                        let rot_deg = args.get("rotate_y").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                        let mut targets: Vec<(i32, i32, i32, i32)> = Vec::new();
                        if let Some(arr) = args.get("positions").and_then(|v| v.as_array()) {
                            for item in arr {
                                if let Some(a) = item.as_array() {
                                    if a.len() >= 3 {
                                        let r = if a.len() >= 4 {
                                            a[3].as_i64().unwrap_or(rot_deg as i64) as i32
                                        } else {
                                            rot_deg
                                        };
                                        targets.push((
                                            a[0].as_i64().unwrap_or(0) as i32,
                                            a[1].as_i64().unwrap_or(64) as i32,
                                            a[2].as_i64().unwrap_or(0) as i32,
                                            r,
                                        ));
                                    }
                                } else if let Some(obj) = item.as_object() {
                                    targets.push((
                                        obj.get("x").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                                        obj.get("y").and_then(|v| v.as_i64()).unwrap_or(64) as i32,
                                        obj.get("z").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                                        obj.get("rotate_y").and_then(|v| v.as_i64()).unwrap_or(rot_deg as i64) as i32,
                                    ));
                                }
                            }
                        }
                        if targets.is_empty() {
                            targets.push((
                                args.get("x").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                                args.get("y").and_then(|v| v.as_i64()).unwrap_or(64) as i32,
                                args.get("z").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                                rot_deg,
                            ));
                        }
                        let opts = parse_paste_opts(args);
                        let avail_ns = loaded_mod_ns();
                        let (rep, dirty, all_de, info) = {
                            let lib = state.library.read().unwrap();
                            let mut w = wf.world.write().unwrap();
                            check_agent_region_for_args(&w, args)?;
                            let (r, d) = lib.paste_asset_into_world(&mut w, key, &targets, &opts, Some(&avail_ns), None)?;
                            (r, d, w.display_entities.clone(), w.info())
                        };
                        if !dirty.is_empty() {
                            broadcast_workflow_dirty(&state, &wf, dirty, &format!("放置资产 {}", rep.asset_name));
                        }
                        if rep.display_entities_placed > 0 {
                            let _ = wf.tx_ws.send(WsEvent::Text(
                                json!({
                                    "type": "display_entities_updated",
                                    "world_id": wf.id,
                                    "display_entities": all_de,
                                    "info": info,
                                })
                                .to_string(),
                            ));
                        }
                        Ok(text_ok(serde_json::to_value(rep).unwrap()))
                    } else {
                        let (rep, dirty) = {
                            let mut w = wf.world.write().unwrap();
                            check_agent_region_for_args(&w, args)?;
                            ops_geom::op_template(&mut w, args)?
                        };
                        if !dirty.is_empty() {
                            broadcast_workflow_dirty(&state, &wf, dirty, "批量粘贴建筑模板");
                        }
                        Ok(text_ok(rep))
                    }
                }
                "delete" if args.get("library").and_then(|v| v.as_bool()).unwrap_or(false) => {
                    let key = args
                        .get("id")
                        .or_else(|| args.get("name"))
                        .and_then(|v| v.as_str())
                        .ok_or("delete requires 'id' or 'name'")?;
                    let ok = state.library.write().unwrap().delete(key)?;
                    if ok {
                        notify_library_updated(&state);
                    }
                    Ok(text_ok(json!({ "ok": ok, "deleted": key })))
                }
                "list" => {
                    let (mut rep, _) = {
                        let mut w = wf.world.write().unwrap();
                        ops_geom::op_template(&mut w, args)?
                    };
                    let lib = state.library.read().unwrap();
                    let lib_items = lib.list_all();
                    if let Some(obj) = rep.as_object_mut() {
                        obj.insert("library_count".into(), json!(lib_items.len()));
                        obj.insert("library_categories".into(), json!(lib.categories()));
                        obj.insert("library_assets".into(), json!(lib_items.into_iter().take(40).collect::<Vec<_>>()));
                    }
                    Ok(text_ok(rep))
                }
                _ => {
                    let (rep, dirty) = {
                        let mut w = wf.world.write().unwrap();
                        ops_geom::op_template(&mut w, args)?
                    };
                    if !dirty.is_empty() {
                        broadcast_workflow_dirty(&state, &wf, dirty, "批量粘贴建筑模板");
                    }
                    Ok(text_ok(rep))
                }
            }
        }
        "ouranos_eval_sculpt" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let (rep, dirty) = ops_geom::op_eval_sculpt(&wf.world, args, agent_id)?;
            if !dirty.is_empty() {
                broadcast_workflow_dirty(&state, &wf, dirty, &format!("脚本雕刻 · {}", rep.label));
            }
            Ok(text_ok(serde_json::to_value(rep).unwrap()))
        }
        "ouranos_set_biome" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let (rep, dirty) = {
                let mut w = wf.world.write().unwrap();
                ops_geom::op_set_biome(&mut w, args)?
            };
            if !dirty.is_empty() {
                broadcast_workflow_dirty(&state, &wf, dirty, "绘制生物群系");
            }
            Ok(text_ok(rep))
        }
        "ouranos_resolve_world" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let bounds = args.get("bounds").and_then(|v| v.as_array()).and_then(|a| {
                if a.len() == 6 {
                    Some([
                        a[0].as_i64().unwrap_or(0) as i32,
                        a[1].as_i64().unwrap_or(0) as i32,
                        a[2].as_i64().unwrap_or(0) as i32,
                        a[3].as_i64().unwrap_or(0) as i32,
                        a[4].as_i64().unwrap_or(0) as i32,
                        a[5].as_i64().unwrap_or(0) as i32,
                    ])
                } else {
                    None
                }
            });
            let auto_stairs = args.get("auto_stairs").and_then(|v| v.as_bool()).unwrap_or(true);
            let auto_waterlog = args.get("auto_waterlog").and_then(|v| v.as_bool()).unwrap_or(true);
            let auto_leaves = args.get("auto_leaves").and_then(|v| v.as_bool()).unwrap_or(true);
            let auto_seal_roof = args.get("auto_seal_roof").and_then(|v| v.as_bool()).unwrap_or(false);
            let auto_seal_seams = args.get("auto_seal_seams").and_then(|v| v.as_bool()).unwrap_or(false);
            let seal_block = args.get("seal_block").and_then(|v| v.as_str()).unwrap_or("dark_oak_planks");
            let (rep, dirty) = {
                let mut w = wf.world.write().unwrap();
                crate::resolve::resolve_world_v1010(
                    &mut w,
                    bounds,
                    auto_stairs,
                    auto_waterlog,
                    auto_leaves,
                    auto_seal_roof,
                    auto_seal_seams,
                    seal_block,
                )
            };
            if !dirty.is_empty() {
                broadcast_workflow_dirty(&state, &wf, dirty, "校正方块连接与含水状态");
            }
            Ok(text_ok(serde_json::to_value(rep).unwrap()))
        }
        "ouranos_claim_region" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let (lock, all_locks) = {
                let mut w = wf.world.write().unwrap();
                let l = ops_geom::claim_region(&mut w, args, now_unix())?;
                let all: Vec<_> = w.region_locks.values().cloned().collect();
                (l, all)
            };
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({ "type": "regions_updated", "world_id": wf.id, "regions": all_locks }).to_string(),
            ));
            Ok(text_ok(json!({ "ok": true, "region": lock })))
        }
        "ouranos_release_region" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let rid = args.get("region_id").and_then(|v| v.as_str());
            let (removed, all_locks) = {
                let mut w = wf.world.write().unwrap();
                let mut cnt = 0usize;
                if let Some(id) = rid {
                    if w.region_locks.remove(id).is_some() {
                        cnt += 1;
                    }
                } else if let Some(ag) = agent_id {
                    let before = w.region_locks.len();
                    w.region_locks.retain(|_, v| v.agent_id != ag);
                    cnt = before - w.region_locks.len();
                }
                let all: Vec<_> = w.region_locks.values().cloned().collect();
                (cnt, all)
            };
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({ "type": "regions_updated", "world_id": wf.id, "regions": all_locks }).to_string(),
            ));
            Ok(text_ok(json!({ "ok": true, "released": removed, "remaining": all_locks.len() })))
        }
        "ouranos_list_regions" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let locks: Vec<_> = wf.world.read().unwrap().region_locks.values().cloned().collect();
            Ok(text_ok(json!({ "world_id": wf.id, "regions": locks })))
        }
        "ouranos_sky_island" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let dirty = {
                let mut w = wf.world.write().unwrap();
                check_agent_region_for_args(&w, args)?;
                ops::op_sky_island(&mut w, args)
            };
            let n = dirty.len();
            broadcast_workflow_dirty(&state, &wf, dirty, "雕刻浮空悬崖岛");
            let info = wf.world.read().unwrap().info();
            Ok(text_ok(json!({ "ok": true, "world_id": wf.id, "dirty_chunks": n, "world": info })))
        }
        "ouranos_fill_box" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let dirty = {
                let mut w = wf.world.write().unwrap();
                check_agent_region_for_args(&w, args)?;
                ops::op_fill_box(&mut w, args)?
            };
            let n = dirty.len();
            broadcast_workflow_dirty(&state, &wf, dirty, "区域体块编辑");
            Ok(text_ok(json!({ "ok": true, "world_id": wf.id, "dirty_chunks": n })))
        }
        "ouranos_set_blocks" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let (dirty, sv_stats) = {
                let mut w = wf.world.write().unwrap();
                check_agent_region_for_args(&w, args)?;
                ops::op_set_blocks_with_stats(&mut w, args)
            };
            let n = dirty.len();
            broadcast_workflow_dirty(&state, &wf, dirty, if sv_stats.is_some() { "子体素高精度编译" } else { "精雕方块细节" });
            let mut out = json!({ "ok": true, "world_id": wf.id, "dirty_chunks": n });
            if let Some(st) = sv_stats {
                out["subvoxel_stats"] = serde_json::to_value(st).unwrap();
            }
            Ok(text_ok(out))
        }
        "ouranos_replace_blocks" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let (rep, dirty) = {
                let mut w = wf.world.write().unwrap();
                check_agent_region_for_args(&w, args)?;
                ops_geom::op_replace_blocks(&mut w, args)?
            };
            if !dirty.is_empty() {
                broadcast_workflow_dirty(&state, &wf, dirty, "材质替换与做旧");
            }
            Ok(text_ok(rep))
        }
        "ouranos_inspect_region" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            if args.get("mode").and_then(|v| v.as_str()).map(|s| s.eq_ignore_ascii_case("audit_craft")).unwrap_or(false) {
                let rep = {
                    let w = wf.world.read().unwrap();
                    crate::weak_mode::run_craft_audit(&w, args)?
                };
                return Ok(text_ok(rep));
            }
            if args.get("mode").and_then(|v| v.as_str()).map(|s| s.eq_ignore_ascii_case("material_list")).unwrap_or(false) {
                let bounds_opt = args.get("bounds").and_then(|v| v.as_array()).and_then(|a| {
                    if a.len() == 6 {
                        Some([
                            a[0].as_i64()? as i32, a[1].as_i64()? as i32, a[2].as_i64()? as i32,
                            a[3].as_i64()? as i32, a[4].as_i64()? as i32, a[5].as_i64()? as i32,
                        ])
                    } else { None }
                });
                let rep = {
                    let w = wf.world.read().unwrap();
                    crate::export_glb::compute_material_list(&w, bounds_opt)
                };
                return Ok(text_ok(serde_json::to_value(rep).unwrap()));
            }
            let (rep, dirty) = {
                let mut w = wf.world.write().unwrap();
                ops_geom::op_inspect_region(&mut w, args)?
            };
            if !dirty.is_empty() {
                broadcast_workflow_dirty(&state, &wf, dirty, "清理浮空碎片");
            }
            Ok(text_ok(rep))
        }
        "ouranos_set_block_entity" => {
            // Action 1: List all saved/registered custom heads (zero hardcoded presets!) + 2-layer craft guide
            if args.get("action").and_then(|v| v.as_str()).map(|s| s.trim().eq_ignore_ascii_case("list_heads")).unwrap_or(false) {
                let saved: Vec<Value> = {
                    let m = state.mods.read().unwrap();
                    m.custom_heads
                        .values()
                        .map(|rh| {
                            json!({
                                "id": rh.def.id,
                                "name": rh.def.name,
                                "category": rh.def.category,
                                "material": rh.def.material,
                                "emissive": rh.def.emissive,
                                "has_3d_hat": rh.hat_tiles.is_some(),
                                "avg_rgb": rh.def.avg_rgb,
                                "skin_png_path": rh.def.skin_png_path,
                            })
                        })
                        .collect()
                };
                return Ok(text_ok(json!({
                    "ok": true,
                    "strict_opt_in_policy": "NEVER use custom player heads as architectural decor unless the user explicitly permits or requests custom heads!",
                    "registered_custom_heads_count": saved.len(),
                    "registered_custom_heads": saved,
                    "craft_guide": "No hardcoded presets — paint bespoke 2-layer minecraft-heads style pixel art with `head_id`, `material` ('fur'|'wood'|'metal'|'ceramic'|'stone'|'glass'|'fabric'|'emissive'), `shading` ('craft' default), 3-5 hue-shifted tones in `palette`, inner recessed `faces`, AND solid extruded 3D `hat_faces` (for raised ears/frames/rims/bezels/tufts/straps), OR import 64×64 skin PNG / HeadDB `texture_hash` / `texture_value`! Pass `preview: true` to inspect a crisp 320×320 3D render immediately."
                })));
            }

            let is_head_entry = |v: &Value| -> bool {
                let k = v.get("kind").and_then(|x| x.as_str()).unwrap_or("").trim().to_lowercase();
                if matches!(k.as_str(), "player_head" | "player_wall_head" | "custom_head" | "skull" | "head") {
                    return true;
                }
                if let Some(b) = v.get("block").and_then(|x| x.as_str()) {
                    let bl = b.to_lowercase();
                    if bl.contains("player_head") || bl.contains("player_wall_head") {
                        return true;
                    }
                }
                v.get("faces").is_some()
                    || v.get("hat_faces").is_some()
                    || v.get("pixels").is_some()
                    || v.get("preset").is_some()
                    || v.get("head_preset").is_some()
                    || v.get("head_id").is_some()
                    || v.get("skin_png_base64").is_some()
                    || v.get("skin_png_path").is_some()
                    || v.get("texture_hash").is_some()
                    || v.get("texture_value").is_some()
                    || v.get("texture_url").is_some()
                    || v.get("player_name").is_some()
            };

            let has_paint_payload = |v: &Value| -> bool {
                v.get("faces").is_some()
                    || v.get("hat_faces").is_some()
                    || v.get("pixels").is_some()
                    || v.get("preset").is_some()
                    || v.get("head_preset").is_some()
                    || v.get("skin_png_base64").is_some()
                    || v.get("skin_png_path").is_some()
                    || v.get("texture_hash").is_some()
                    || v.get("texture_value").is_some()
                    || v.get("texture_url").is_some()
            };

            let raw_entries: Vec<&Value> = if let Some(arr) = args.get("entries").and_then(|v| v.as_array()) {
                if arr.is_empty() {
                    return Err("ouranos_set_block_entity 'entries' array cannot be empty".into());
                }
                arr.iter().collect()
            } else {
                vec![args]
            };

            let any_head = raw_entries.iter().any(|e| is_head_entry(e));
            let wf = state.workflows.get_or_create(arg_world, None);

            if !any_head {
                let (rep, dirty) = {
                    let mut w = wf.world.write().unwrap();
                    check_agent_region_for_args(&w, args)?;
                    ops_geom::op_set_block_entity(&mut w, args)?
                };
                if !dirty.is_empty() {
                    broadcast_workflow_dirty(&state, &wf, dirty, "配置告示牌/旗帜/容器实体");
                }
                Ok(text_ok(rep))
            } else {
                // Separate custom-head entries vs any regular sign/banner/container entries
                let mut head_entries: Vec<&Value> = Vec::new();
                let mut other_entries: Vec<Value> = Vec::new();
                for e in raw_entries {
                    if is_head_entry(e) {
                        head_entries.push(e);
                    } else {
                        other_entries.push(e.clone());
                    }
                }

                // 1. Register / resolve all referenced custom heads in `ModRegistry` (persisting 64×64 skin PNG + JSON!)
                struct PendingHeadPlacement {
                    head_id: String,
                    x: i32,
                    y: i32,
                    z: i32,
                    is_wall: bool,
                    rotation: u8,
                    facing: String,
                    custom_name: Option<String>,
                    profile: crate::custom_heads::SkullProfileData,
                }
                let mut placements: Vec<PendingHeadPlacement> = Vec::new();
                let mut registered_summary: Vec<Value> = Vec::new();
                let mut atlas_changed = false;
                let mut last_head_id: Option<String> = None;

                for entry in &head_entries {
                    let explicit_hid = entry
                        .get("head_id")
                        .or_else(|| entry.get("id"))
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim())
                        .filter(|s| !s.is_empty())
                        .map(crate::custom_heads::sanitize_head_id);

                    let reg_head = if let (Some(hid), false) = (&explicit_hid, has_paint_payload(entry)) {
                        let existing = state.mods.read().unwrap().custom_heads.get(hid).cloned();
                        if let Some(ex) = existing {
                            ex
                        } else {
                            let def = crate::custom_heads::parse_custom_head_from_args(entry)?;
                            let mut mg = state.mods.write().unwrap();
                            let rh = mg.register_custom_head(def, true)?;
                            atlas_changed = true;
                            rh
                        }
                    } else {
                        let def = crate::custom_heads::parse_custom_head_from_args(entry)?;
                        let mut mg = state.mods.write().unwrap();
                        let rh = mg.register_custom_head(def, true)?;
                        atlas_changed = true;
                        rh
                    };

                    last_head_id = Some(reg_head.def.id.clone());
                    let mut profile = reg_head.def.to_skull_profile();
                    if let Some(nbs) = entry.get("note_block_sound").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
                        profile.note_block_sound = Some(nbs.trim().to_string());
                    }
                    let custom_name = entry
                        .get("custom_name")
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .or_else(|| Some(reg_head.def.name.clone()));

                    // Default mount orientation parsed from explicit flags or `block` string
                    let blk_str = entry.get("block").and_then(|v| v.as_str()).unwrap_or("");
                    let def_wall = entry
                        .get("wall")
                        .and_then(|v| v.as_bool())
                        .unwrap_or_else(|| {
                            let k = entry.get("kind").and_then(|v| v.as_str()).unwrap_or("");
                            k.eq_ignore_ascii_case("player_wall_head") || blk_str.to_lowercase().contains("wall_head")
                        });
                    let def_rot = entry
                        .get("rotation")
                        .and_then(|v| v.as_i64())
                        .map(|r| r.rem_euclid(16) as u8)
                        .unwrap_or_else(|| {
                            blk_str
                                .split("rotation=")
                                .nth(1)
                                .and_then(|s| s.split(|c| c == ',' || c == ']').next())
                                .and_then(|n| n.trim().parse::<i64>().ok())
                                .map(|r| r.rem_euclid(16) as u8)
                                .unwrap_or(0)
                        });
                    let norm_facing = |raw: &str| -> String {
                        match raw.trim().to_lowercase().as_str() {
                            "south" | "s" => "south".to_string(),
                            "east" | "e" => "east".to_string(),
                            "west" | "w" => "west".to_string(),
                            _ => "north".to_string(),
                        }
                    };
                    let def_facing = entry
                        .get("facing")
                        .and_then(|v| v.as_str())
                        .map(&norm_facing)
                        .unwrap_or_else(|| {
                            blk_str
                                .split("facing=")
                                .nth(1)
                                .and_then(|s| s.split(|c| c == ',' || c == ']').next())
                                .map(&norm_facing)
                                .unwrap_or_else(|| "south".to_string())
                        });

                    if let Some(pos_arr) = entry.get("positions").and_then(|v| v.as_array()) {
                        for pv in pos_arr {
                            if let Some(a) = pv.as_array() {
                                if a.len() >= 3 {
                                    let px = a[0].as_i64().ok_or("Invalid integer x in positions")? as i32;
                                    let py = a[1].as_i64().ok_or("Invalid integer y in positions")? as i32;
                                    let pz = a[2].as_i64().ok_or("Invalid integer z in positions")? as i32;
                                    let rot = a.get(3).and_then(|v| v.as_i64()).map(|r| r.rem_euclid(16) as u8).unwrap_or(def_rot);
                                    placements.push(PendingHeadPlacement {
                                        head_id: reg_head.def.id.clone(),
                                        x: px,
                                        y: py,
                                        z: pz,
                                        is_wall: def_wall,
                                        rotation: rot,
                                        facing: def_facing.clone(),
                                        custom_name: custom_name.clone(),
                                        profile: profile.clone(),
                                    });
                                }
                            } else if let Some(po) = pv.as_object() {
                                let px = po.get("x").and_then(|v| v.as_i64()).ok_or("Missing x in positions object")? as i32;
                                let py = po.get("y").and_then(|v| v.as_i64()).ok_or("Missing y in positions object")? as i32;
                                let pz = po.get("z").and_then(|v| v.as_i64()).ok_or("Missing z in positions object")? as i32;
                                let is_w = po.get("wall").and_then(|v| v.as_bool()).unwrap_or(def_wall);
                                let rot = po.get("rotation").and_then(|v| v.as_i64()).map(|r| r.rem_euclid(16) as u8).unwrap_or(def_rot);
                                let fac = po.get("facing").and_then(|v| v.as_str()).map(&norm_facing).unwrap_or_else(|| def_facing.clone());
                                placements.push(PendingHeadPlacement {
                                    head_id: reg_head.def.id.clone(),
                                    x: px,
                                    y: py,
                                    z: pz,
                                    is_wall: is_w,
                                    rotation: rot,
                                    facing: fac,
                                    custom_name: custom_name.clone(),
                                    profile: profile.clone(),
                                });
                            }
                        }
                    } else if let (Some(px), Some(py), Some(pz)) = (
                        entry.get("x").and_then(|v| v.as_i64()),
                        entry.get("y").and_then(|v| v.as_i64()),
                        entry.get("z").and_then(|v| v.as_i64()),
                    ) {
                        placements.push(PendingHeadPlacement {
                            head_id: reg_head.def.id.clone(),
                            x: px as i32,
                            y: py as i32,
                            z: pz as i32,
                            is_wall: def_wall,
                            rotation: def_rot,
                            facing: def_facing,
                            custom_name,
                            profile,
                        });
                    }

                    if registered_summary.len() < 32 {
                        registered_summary.push(json!({
                            "head_id": reg_head.def.id,
                            "name": reg_head.def.name,
                            "category": reg_head.def.category,
                            "emissive": reg_head.def.emissive,
                            "has_hat": reg_head.hat_tiles.is_some(),
                            "avg_rgb": reg_head.def.avg_rgb,
                            "skin_png_path": reg_head.def.skin_png_path,
                            "face_tiles": reg_head.face_tiles,
                        }));
                    }
                }

                // 2. Sync dynamic atlas + custom heads into ALL worlds & Artismix WebGL2!
                let (grid_cols, atlas_version) = if atlas_changed {
                    state.workflows.sync_all_worlds_with_mods()
                } else {
                    let m = state.mods.read().unwrap();
                    (m.grid_cols, m.atlas_version)
                };

                // 3. Place head blocks + skull BlockEntityData inside atomic transaction (Undo/Redo supported!)
                let mut total_dirty: std::collections::HashSet<(i32, i32)> = std::collections::HashSet::new();
                let mut placed_summary: Vec<Value> = Vec::new();
                if !placements.is_empty() {
                    let mut w = wf.world.write().unwrap();
                    // Ensure this world's palette has latest custom heads even if atlas wasn't modified this call
                    {
                        let m = state.mods.read().unwrap();
                        w.palette.sync_from_mods(&m);
                        for pl in &placements {
                            if let Some(rh) = m.custom_heads.get(&pl.head_id) {
                                w.embedded_custom_heads.insert(pl.head_id.clone(), rh.def.clone());
                            }
                        }
                    }
                    check_agent_region_for_args(&w, args)?;
                    w.begin_tx("custom_head", false);
                    for pl in &placements {
                        let spec = if pl.is_wall {
                            format!("minecraft:player_wall_head[facing={},ouranos_head={}]", pl.facing, pl.head_id)
                        } else {
                            format!("minecraft:player_head[rotation={},ouranos_head={}]", pl.rotation & 15, pl.head_id)
                        };
                        let bid = w.palette.get_or_insert(&spec);
                        w.set_id(pl.x, pl.y, pl.z, bid);
                        let be = crate::world::BlockEntityData {
                            kind: "skull".to_string(),
                            front_lines: Vec::new(),
                            back_lines: Vec::new(),
                            text_color: String::new(),
                            glowing: false,
                            patterns: Vec::new(),
                            items: Vec::new(),
                            custom_name: pl.custom_name.clone(),
                            skull: Some(pl.profile.clone()),
                        };
                        w.set_block_entity(pl.x, pl.y, pl.z, be);
                        if placed_summary.len() < 32 {
                            placed_summary.push(json!({
                                "x": pl.x,
                                "y": pl.y,
                                "z": pl.z,
                                "head_id": pl.head_id,
                                "wall": pl.is_wall,
                                "rotation": pl.rotation,
                                "facing": pl.facing,
                            }));
                        }
                    }
                    let dirty = w.commit_tx();
                    total_dirty.extend(dirty);
                }

                // Also process any mixed non-head entries if provided in the same batch!
                let mut other_rep: Option<Value> = None;
                if !other_entries.is_empty() {
                    let sub_args = json!({ "entries": other_entries });
                    let (orep, od) = {
                        let mut w = wf.world.write().unwrap();
                        check_agent_region_for_args(&w, args)?;
                        ops_geom::op_set_block_entity(&mut w, &sub_args)?
                    };
                    total_dirty.extend(od);
                    other_rep = Some(orep);
                }

                if !total_dirty.is_empty() {
                    broadcast_workflow_dirty(&state, &wf, total_dirty, "绘制并摆放自定义装饰头颅");
                }

                let rep = json!({
                    "ok": true,
                    "world_id": wf.id,
                    "heads_registered": registered_summary.len(),
                    "heads_placed": placements.len(),
                    "atlas_grid_cols": grid_cols,
                    "atlas_version": atlas_version,
                    "heads": registered_summary,
                    "placements": placed_summary,
                    "other_block_entities": other_rep,
                    "export_note": "Exports as 100% pure vanilla minecraft:player_head / player_wall_head + authentic MC 1.20.1 SkullOwner or MC 1.21+ profile NBT; official 64×64 Minecraft skin PNG saved under library/custom_heads/<id>.png."
                });

                let want_preview = args.get("preview").and_then(|v| v.as_bool()).unwrap_or(false);
                if want_preview {
                    if let Some(ref hid) = last_head_id {
                        let mods_guard = state.mods.read().unwrap();
                        if let Ok(png_bytes) = crate::custom_heads::render_custom_head_preview_png(hid, &state.assets_dir, &mods_guard) {
                            let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
                            return Ok(json!({
                                "content": [
                                    { "type": "image", "data": b64, "mimeType": "image/png" },
                                    { "type": "text", "text": serde_json::to_string_pretty(&rep).unwrap_or_default() }
                                ]
                            }));
                        }
                    }
                }
                Ok(text_ok(rep))
            }
        }
        "ouranos_build_structure" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let kind = args.get("kind").and_then(|v| v.as_str()).unwrap_or("hall_box").to_string();
            let (dirty, details) = {
                let mut w = wf.world.write().unwrap();
                check_agent_region_for_args(&w, args)?;
                ops::op_build_structure_with_report(&mut w, args)?
            };
            let n = dirty.len();
            broadcast_workflow_dirty(&state, &wf, dirty, &format!("构建 {}", kind));
            let info = wf.world.read().unwrap().info();
            let mut out = json!({ "ok": true, "world_id": wf.id, "kind": kind, "dirty_chunks": n, "world": info });
            if let Some(rep) = details {
                out["details"] = rep;
            }
            Ok(text_ok(out))
        }
        "ouranos_build_blueprint" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let title = args.get("title").and_then(|v| v.as_str()).unwrap_or("蓝图建筑").to_string();
            let dirty = {
                let mut w = wf.world.write().unwrap();
                ops::op_build_blueprint(&mut w, args)?
            };
            let n = dirty.len();
            broadcast_workflow_dirty(&state, &wf, dirty, &format!("构建 {}", title));
            let info = wf.world.read().unwrap().info();
            Ok(text_ok(json!({ "ok": true, "world_id": wf.id, "title": title, "dirty_chunks": n, "world": info })))
        }
        "ouranos_scatter_forest" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let dirty = {
                let mut w = wf.world.write().unwrap();
                check_agent_region_for_args(&w, args)?;
                ops::op_scatter_forest(&mut w, args)
            };
            let n = dirty.len();
            broadcast_workflow_dirty(&state, &wf, dirty, "种植定制生态林");
            Ok(text_ok(json!({ "ok": true, "world_id": wf.id, "dirty_chunks": n })))
        }
        "ouranos_query_surface" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let cx = args.get("cx").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let cz = args.get("cz").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let radius = args.get("radius").and_then(|v| v.as_i64()).unwrap_or(40).clamp(4, 256) as i32;
            let step = args.get("step").and_then(|v| v.as_i64()).unwrap_or(10).clamp(1, 64) as i32;
            let w = wf.world.read().unwrap();
            let mut samples = Vec::new();
            let mut z = cz - radius;
            while z <= cz + radius {
                let mut x = cx - radius;
                while x <= cx + radius {
                    let sy = w.surface_y(x, z, None);
                    let bid = w.get_id(x, sy, z);
                    samples.push(json!({ "x": x, "z": z, "y": sy, "block": w.palette.vis(bid).base_name }));
                    x += step;
                }
                z += step;
            }
            Ok(text_ok(json!({ "world_id": wf.id, "center_y": w.surface_y(cx, cz, None), "samples": samples })))
        }
        "ouranos_undo" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let (res, all_displays, info) = {
                let mut w = wf.world.write().unwrap();
                let r = w.undo();
                (r, w.display_entities.clone(), w.info())
            };
            match res {
                Some((label, dirty)) => {
                    broadcast_workflow_dirty(&state, &wf, dirty, &format!("已撤销 {}", label));
                    let _ = wf.tx_ws.send(WsEvent::Text(
                        json!({
                            "type": "display_entities_updated",
                            "world_id": wf.id,
                            "display_entities": all_displays,
                            "info": info,
                            "activity": format!("已撤销 {}", label)
                        })
                        .to_string(),
                    ));
                    Ok(text_ok(json!({ "ok": true, "world_id": wf.id, "undone": label })))
                }
                None => Ok(text_ok(json!({ "ok": false, "message": "Nothing to undo" }))),
            }
        }
        "ouranos_redo" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let (res, all_displays, info) = {
                let mut w = wf.world.write().unwrap();
                let r = w.redo();
                (r, w.display_entities.clone(), w.info())
            };
            match res {
                Some((label, dirty)) => {
                    broadcast_workflow_dirty(&state, &wf, dirty, &format!("已重做 {}", label));
                    let _ = wf.tx_ws.send(WsEvent::Text(
                        json!({
                            "type": "display_entities_updated",
                            "world_id": wf.id,
                            "display_entities": all_displays,
                            "info": info,
                            "activity": format!("已重做 {}", label)
                        })
                        .to_string(),
                    ));
                    Ok(text_ok(json!({ "ok": true, "world_id": wf.id, "redone": label })))
                }
                None => Ok(text_ok(json!({ "ok": false, "message": "Nothing to redo" }))),
            }
        }
        "ouranos_capture_camera" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let fov = args.get("fov").and_then(|v| v.as_f64()).unwrap_or(54.0) as f32;
            let width = args.get("width").and_then(|v| v.as_u64()).unwrap_or(960) as u32;
            let height = args.get("height").and_then(|v| v.as_u64()).unwrap_or(540) as u32;
            let user_max_dist = args.get("max_dist").and_then(|v| v.as_f64()).map(|v| v as f32);
            let time_of_day = args.get("time_of_day").and_then(|v| v.as_str()).unwrap_or("day");
            let clip_y = args.get("clip_y").and_then(|v| v.as_i64()).map(|v| v as i32);
            let label = args.get("label").and_then(|v| v.as_str()).unwrap_or("capture");
            let preset = args.get("preset").and_then(|v| v.as_str()).unwrap_or("");
            let projection = args.get("projection").and_then(|v| v.as_str()).unwrap_or("perspective");
            let is_ortho_req = projection.eq_ignore_ascii_case("ortho") || projection.eq_ignore_ascii_case("orthographic");
            let ortho_scale_opt = args.get("ortho_scale").and_then(|v| v.as_f64()).map(|v| v as f32);
            let front_axis = args.get("front_axis").and_then(|v| v.as_str()).unwrap_or("+z");
            let diff_mode = args.get("diff_mode").and_then(|v| v.as_str()).unwrap_or("side_by_side");
            let dm_lo = diff_mode.to_ascii_lowercase();
            let edge_overlay = dm_lo == "edge_overlay" || dm_lo == "edges" || dm_lo == "semantic_edges" || dm_lo == "all";
            let semantic_overlay = dm_lo == "semantic" || dm_lo == "heatmap" || dm_lo == "semantic_edges" || dm_lo == "all";
            let auto_match_camera = args.get("auto_match_camera").and_then(|v| v.as_bool()).unwrap_or(false);
            let overlay_axes = args.get("overlay_axes").and_then(|v| v.as_bool()).unwrap_or(false);
            let overlay_grid = args.get("overlay_grid").and_then(|v| v.as_bool()).unwrap_or(false);
            let compare_image = args
                .get("compare_image")
                .and_then(|v| v.as_str())
                .map(|s| s.trim())
                .filter(|s| !s.is_empty());

            let parse_views_list = || -> Vec<crate::vision::MultiViewInput> {
                args.get("views")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .enumerate()
                            .filter_map(|(i, item)| {
                                let p = item
                                    .get("ref")
                                    .or_else(|| item.get("path"))
                                    .or_else(|| item.get("reference_image"))
                                    .and_then(|v| v.as_str())
                                    .map(|s| s.trim())
                                    .filter(|s| !s.is_empty())?;
                                let vn = item
                                    .get("view")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("front")
                                    .trim()
                                    .to_string();
                                let lbl = item
                                    .get("label")
                                    .and_then(|v| v.as_str())
                                    .map(|s| s.trim().to_string())
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or_else(|| format!("V{}", i + 1));
                                Some(crate::vision::MultiViewInput {
                                    view: vn,
                                    path: p.to_string(),
                                    label: lbl,
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            };

            let parse_user_bounds = || {
                args.get("bounds").and_then(|v| v.as_array()).and_then(|a| {
                    if a.len() == 6 {
                        Some([
                            a[0].as_i64().unwrap_or(0) as i32,
                            a[1].as_i64().unwrap_or(64) as i32,
                            a[2].as_i64().unwrap_or(0) as i32,
                            a[3].as_i64().unwrap_or(16) as i32,
                            a[4].as_i64().unwrap_or(80) as i32,
                            a[5].as_i64().unwrap_or(16) as i32,
                        ])
                    } else {
                        None
                    }
                })
            };

            // 0. Opt-in Pure-Text ASCII 3D Views (`preset="ascii_views"` | `"text_views"` | `"ascii_blueprint"`):
            //    4 orthographic facades + relief depth maps + top heightmap + key XZ floor slices (zero image tokens!).
            if preset.eq_ignore_ascii_case("ascii_views")
                || preset.eq_ignore_ascii_case("text_views")
                || preset.eq_ignore_ascii_case("ascii_blueprint")
            {
                let mut rep = {
                    let mut w = wf.world.write().unwrap();
                    crate::text_vision::render_ascii_views(&mut w, args)?
                };
                rep["world_id"] = json!(wf.id);
                let rendered_text = rep
                    .get("rendered_text")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let mut content = vec![json!({ "type": "text", "text": rendered_text })];
                if let Some(audit) = rep.get("text_audit").filter(|v| !v.is_null()) {
                    content.push(json!({
                        "type": "text",
                        "text": serde_json::to_string_pretty(audit).unwrap_or_default()
                    }));
                }
                return Ok(json!({ "content": content }));
            }

            // 1A. Multi-View Reference Intake Board + Auto-Curation (`image_dir` / `auto_curate`) + Fused Albedo Palette
            if preset.eq_ignore_ascii_case("analyze_multiview") {
                let mut views_in = parse_views_list();
                let img_dir_opt = args
                    .get("image_dir")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty());
                if let Some(dir_s) = img_dir_opt {
                    let mut dir_imgs = crate::vision_v2::list_images_in_dir(Path::new(dir_s))?;
                    views_in.append(&mut dir_imgs);
                }
                let max_views = args.get("max_views").and_then(|v| v.as_u64()).unwrap_or(6).clamp(2, 12) as usize;
                let auto_curate = args.get("auto_curate").and_then(|v| v.as_bool()).unwrap_or(false)
                    || img_dir_opt.is_some()
                    || views_in.len() > max_views;
                let (selected_views, curation_meta) = if auto_curate && views_in.len() >= 2 {
                    let (sv, cm) = crate::vision_v2::curate_multiview_candidates(&views_in, max_views)?;
                    (sv, Some(cm))
                } else {
                    (views_in, None)
                };
                let (png_bytes, mut meta) = {
                    let w = wf.world.read().unwrap();
                    crate::vision::analyze_multiview_references(&w.palette, &selected_views, width.max(1280), height.max(760))?
                };
                if let Some(cm) = curation_meta {
                    meta["curated_selection"] = cm;
                }
                let cap_dir = state.exports_dir.join("captures");
                let _ = fs::create_dir_all(&cap_dir);
                let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                let safe_lbl = label.replace(|c: char| !c.is_alphanumeric() && c != '_', "_");
                let fpath = cap_dir.join(format!("{}_multiview_ref_{}.png", safe_lbl, ts));
                let _ = fs::write(&fpath, &png_bytes);
                let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
                meta["world_id"] = json!(wf.id);
                meta["saved_path"] = json!(fpath.to_string_lossy());
                return Ok(json!({
                    "content": [
                        { "type": "image", "data": b64, "mimeType": "image/png" },
                        { "type": "text", "text": serde_json::to_string_pretty(&meta).unwrap_or_default() }
                    ]
                }));
            }

            // 1B. Multi-View Silhouette Visual Hull 3D Envelope (`visual_hull` + optional `colorize_hull`)
            if preset.eq_ignore_ascii_case("visual_hull") {
                let views_in = parse_views_list();
                let target_w = args.get("target_width").and_then(|v| v.as_i64()).unwrap_or(24) as i32;
                let place_guide = args.get("place_guide").and_then(|v| v.as_bool()).unwrap_or(false);
                let colorize_hull = args.get("colorize_hull").and_then(|v| v.as_bool()).unwrap_or(false);
                let (png_bytes, mut meta, voxels) = crate::vision::compute_visual_hull(&views_in, target_w)?;
                let dims = [
                    meta["derived_dims_whd"][0].as_u64().unwrap_or(16) as usize,
                    meta["derived_dims_whd"][1].as_u64().unwrap_or(16) as usize,
                    meta["derived_dims_whd"][2].as_u64().unwrap_or(16) as usize,
                ];
                let colorized_opt = if colorize_hull && !voxels.is_empty() {
                    let w = wf.world.read().unwrap();
                    let (cvox, cpng, cmeta) = crate::vision_v2::colorize_visual_hull(&w.palette, &views_in, &voxels, dims)?;
                    meta["colorized_hull"] = cmeta;
                    Some((cvox, cpng))
                } else {
                    None
                };

                if place_guide && !voxels.is_empty() {
                    let (ox, oy, oz) = if let Some(oa) = args.get("origin").and_then(|v| v.as_array()) {
                        (
                            oa.first().and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                            oa.get(1).and_then(|v| v.as_i64()).unwrap_or(64) as i32,
                            oa.get(2).and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                        )
                    } else {
                        (0, 64, 0)
                    };
                    let (dirty, placed_cnt) = if let Some((ref cvox, _)) = colorized_opt {
                        let d = {
                            let mut w = wf.world.write().unwrap();
                            w.begin_tx("visual_hull_colorized_guide", cvox.len() > 60_000);
                            for ([vx, vy, vz], bname) in cvox {
                                let bid = w.palette.get_or_insert(bname);
                                w.set_id(ox + vx, oy + vy, oz + vz, bid);
                            }
                            w.commit_tx()
                        };
                        (d, cvox.len())
                    } else {
                        let d = {
                            let mut w = wf.world.write().unwrap();
                            let gid = w.palette.get_or_insert("light_gray_stained_glass");
                            w.begin_tx("visual_hull_guide", voxels.len() > 60_000);
                            for [vx, vy, vz] in &voxels {
                                w.set_id(ox + vx, oy + vy, oz + vz, gid);
                            }
                            w.commit_tx()
                        };
                        (d, voxels.len())
                    };
                    broadcast_workflow_dirty(&state, &wf, dirty, if colorize_hull { "Visual Hull 彩色原版体素参考壳" } else { "Visual Hull 3D 轮廓参考笼" });
                    meta["guide_placed_origin"] = json!([ox, oy, oz]);
                    meta["guide_blocks_placed"] = json!(placed_cnt);
                }
                let cap_dir = state.exports_dir.join("captures");
                let _ = fs::create_dir_all(&cap_dir);
                let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                let safe_lbl = label.replace(|c: char| !c.is_alphanumeric() && c != '_', "_");
                let fpath = cap_dir.join(format!("{}_visual_hull_{}.png", safe_lbl, ts));
                let _ = fs::write(&fpath, &png_bytes);
                let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
                meta["world_id"] = json!(wf.id);
                meta["saved_path"] = json!(fpath.to_string_lossy());
                let mut content = vec![json!({ "type": "image", "data": b64, "mimeType": "image/png" })];
                if let Some((_, cpng)) = colorized_opt {
                    let cpath = cap_dir.join(format!("{}_visual_hull_color_{}.png", safe_lbl, ts));
                    let _ = fs::write(&cpath, &cpng);
                    meta["colorized_saved_path"] = json!(cpath.to_string_lossy());
                    let cb64 = base64::engine::general_purpose::STANDARD.encode(&cpng);
                    content.push(json!({ "type": "image", "data": cb64, "mimeType": "image/png" }));
                }
                content.push(json!({ "type": "text", "text": serde_json::to_string_pretty(&meta).unwrap_or_default() }));
                return Ok(json!({ "content": content }));
            }

            // 1C. Multi-View Sync Visual Diff Matrix (`multiview_diff` + auto_match_camera + semantic diff + Z-buffer 3D fix boxes!)
            if preset.eq_ignore_ascii_case("multiview_diff") {
                let raw_views = args
                    .get("views")
                    .and_then(|v| v.as_array())
                    .ok_or("preset='multiview_diff' requires 'views' array of {ref, view, ...}")?;
                if raw_views.is_empty() {
                    return Err("preset='multiview_diff' requires at least 1 entry in 'views'".into());
                }
                let user_bounds = parse_user_bounds();
                let pw = (width / 2).clamp(320, 640);
                let ph = ((pw as f32 * 0.625).round() as u32).clamp(200, 420);
                let aspect = pw as f32 / ph as f32;

                let (final_png, mut meta) = {
                    let w = wf.world.read().unwrap();
                    let b = user_bounds
                        .or_else(|| w.occupied_bounds())
                        .unwrap_or([-12, 64, -12, 12, 80, 12]);
                    let mut rendered: Vec<(String, String, Vec<u8>, ([f32; 3], [f32; 3], f32, f32, Option<i32>), Option<Value>)> =
                        Vec::with_capacity(raw_views.len().min(6));
                    for item in raw_views.iter().take(6) {
                        let ref_p = item
                            .get("ref")
                            .or_else(|| item.get("reference_image"))
                            .or_else(|| item.get("path"))
                            .and_then(|v| v.as_str())
                            .map(|s| s.trim())
                            .filter(|s| !s.is_empty())
                            .ok_or("Each entry in multiview_diff 'views' requires 'ref' (or 'reference_image') path")?;
                        let vname = item
                            .get("view")
                            .or_else(|| item.get("label"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("front")
                            .trim();
                        let v_tod_raw = item.get("time_of_day").and_then(|v| v.as_str()).unwrap_or(time_of_day);
                        let v_tod_owned = if v_tod_raw.eq_ignore_ascii_case("auto") {
                            std::fs::read(ref_p)
                                .ok()
                                .and_then(|bytes| image::load_from_memory(&bytes).ok())
                                .map(|im| {
                                    let rgba = im.to_rgba8();
                                    let m = crate::vision::extract_foreground_mask(&rgba, 96, 72);
                                    crate::vision_v2::estimate_lighting_and_wb(&rgba, &m).inferred_time_of_day
                                })
                                .unwrap_or_else(|| "day".to_string())
                        } else {
                            v_tod_raw.to_string()
                        };
                        let v_fov = item.get("fov").and_then(|v| v.as_f64()).map(|v| v as f32).unwrap_or(fov);
                        let v_ortho = item
                            .get("projection")
                            .and_then(|v| v.as_str())
                            .map(|s| s.eq_ignore_ascii_case("ortho") || s.eq_ignore_ascii_case("orthographic"))
                            .unwrap_or(is_ortho_req);

                        let (mut vc, vl, mut vf, vmax) = if let (Some(ca), Some(la)) = (
                            item.get("cam").and_then(|v| v.as_array()),
                            item.get("look_at").and_then(|v| v.as_array()),
                        ) {
                            let c = [
                                ca[0].as_f64().unwrap_or(0.0) as f32,
                                ca[1].as_f64().unwrap_or(80.0) as f32,
                                ca[2].as_f64().unwrap_or(20.0) as f32,
                            ];
                            let l = [
                                la[0].as_f64().unwrap_or(0.0) as f32,
                                la[1].as_f64().unwrap_or(68.0) as f32,
                                la[2].as_f64().unwrap_or(0.0) as f32,
                            ];
                            let eff_f = if v_ortho {
                                -ortho_scale_opt.unwrap_or(((b[4] - b[1]).max(b[3] - b[0]).max(b[5] - b[2]) as f32 * 0.65).max(4.0))
                            } else {
                                v_fov
                            };
                            (c, l, eff_f, 1600.0)
                        } else {
                            crate::raycast::camera_for_named_view(b, vname, front_axis, v_ortho, v_fov, aspect)
                        };
                        let matched_pose = if auto_match_camera {
                            match crate::vision_v2::auto_match_camera_pose(&w, Path::new(ref_p), vc, vl, vf, vmax, &v_tod_owned, clip_y) {
                                Ok((mc, mf, rep)) => {
                                    vc = mc;
                                    vf = mf;
                                    Some(rep)
                                }
                                Err(_) => None,
                            }
                        } else {
                            None
                        };
                        let png = render_camera_png(&w, vc, vl, vf, pw, ph, vmax, &v_tod_owned, clip_y);
                        let png_hud = crate::vision::apply_camera_overlays_png(&png, vc, vl, Some(b), clip_y, overlay_axes, false);
                        rendered.push((vname.to_string(), ref_p.to_string(), png_hud, (vc, vl, vf, vmax, clip_y), matched_pose));
                    }
                    let items_ex: Vec<crate::vision::MultiViewDiffItem<'_>> = rendered
                        .iter()
                        .map(|(vn, rp, bytes, cam_t, mp)| crate::vision::MultiViewDiffItem {
                            view: vn.as_str(),
                            ref_path: Path::new(rp.as_str()),
                            render_png: bytes.as_slice(),
                            cam: Some(*cam_t),
                            matched_pose: mp.clone(),
                        })
                        .collect();
                    crate::vision::compose_multiview_diff_ex(Some(&w), &w.palette, &items_ex, overlay_grid, edge_overlay, semantic_overlay)?
                };

                let cap_dir = state.exports_dir.join("captures");
                let _ = fs::create_dir_all(&cap_dir);
                let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                let safe_lbl = label.replace(|c: char| !c.is_alphanumeric() && c != '_', "_");
                let fpath = cap_dir.join(format!("{}_multiview_diff_{}.png", safe_lbl, ts));
                let _ = fs::write(&fpath, &final_png);
                let b64 = base64::engine::general_purpose::STANDARD.encode(&final_png);
                meta["world_id"] = json!(wf.id);
                meta["front_axis"] = json!(front_axis);
                meta["saved_path"] = json!(fpath.to_string_lossy());
                return Ok(json!({
                    "content": [
                        { "type": "image", "data": b64, "mimeType": "image/png" },
                        { "type": "text", "text": serde_json::to_string_pretty(&meta).unwrap_or_default() }
                    ]
                }));
            }

            // 1D. Single-Image Reference Active Vision Analyzer (A1-C3 Grid + FG-Focused 2x2 Crops + Sobel Edges + Geometry + Oklab!)
            if preset.eq_ignore_ascii_case("analyze_ref")
                || (preset.is_empty() && args.get("reference_image").and_then(|v| v.as_str()).map(|s| !s.trim().is_empty()).unwrap_or(false))
            {
                let ref_s = args
                    .get("reference_image")
                    .or_else(|| args.get("compare_image"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .ok_or("preset='analyze_ref' requires 'reference_image' (local path to PNG/JPG/WebP/BMP)")?;
                let ref_view = args.get("ref_view").and_then(|v| v.as_str()).unwrap_or("both");
                let tile_opt = args.get("tile").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
                let crop_opt = args.get("crop").and_then(|v| v.as_array()).and_then(|a| {
                    if a.len() == 4 {
                        Some([
                            a[0].as_f64()? as f32,
                            a[1].as_f64()? as f32,
                            a[2].as_f64()? as f32,
                            a[3].as_f64()? as f32,
                        ])
                    } else {
                        None
                    }
                });
                let (imgs, mut meta) = {
                    let w = wf.world.read().unwrap();
                    crate::vision::analyze_reference_image(
                        &w.palette,
                        Path::new(ref_s),
                        ref_view,
                        crop_opt,
                        tile_opt,
                        width,
                        height,
                    )?
                };
                let cap_dir = state.exports_dir.join("captures");
                let _ = fs::create_dir_all(&cap_dir);
                let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                let safe_lbl = label.replace(|c: char| !c.is_alphanumeric() && c != '_', "_");
                let mut content: Vec<Value> = Vec::with_capacity(imgs.len() + 1);
                let mut saved_paths: Vec<String> = Vec::new();
                for (tag, png_bytes) in imgs {
                    let fpath = cap_dir.join(format!("{}_ref_{}_{}.png", safe_lbl, tag, ts));
                    let _ = fs::write(&fpath, &png_bytes);
                    saved_paths.push(fpath.to_string_lossy().to_string());
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
                    content.push(json!({ "type": "image", "data": b64, "mimeType": "image/png" }));
                }
                meta["world_id"] = json!(wf.id);
                meta["saved_paths"] = json!(saved_paths);
                content.push(json!({ "type": "text", "text": serde_json::to_string_pretty(&meta).unwrap_or_default() }));
                return Ok(json!({ "content": content }));
            }

            // 1E. Automatic Interior Room Photography (Multi-room board or single-room 360° N/E/S/W) & Terrain-Stripped Underside View
            if preset.eq_ignore_ascii_case("interior_rooms") || preset.eq_ignore_ascii_case("underside") {
                let user_bounds = parse_user_bounds();
                let is_underside = preset.eq_ignore_ascii_case("underside");
                let room_index = args
                    .get("room_index")
                    .and_then(|v| v.as_u64())
                    .map(|v| v as usize);
                let max_rooms = args
                    .get("max_rooms")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(4) as usize;
                let strip_bottom_layers = args
                    .get("strip_bottom_layers")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(1) as i32;
                let walk_start = args
                    .get("walk_start")
                    .and_then(|v| v.as_array())
                    .and_then(|a| {
                        if a.len() == 3 {
                            Some([
                                a[0].as_i64()? as i32,
                                a[1].as_i64()? as i32,
                                a[2].as_i64()? as i32,
                            ])
                        } else {
                            None
                        }
                    });
                let explicit_tod = args.get("time_of_day").and_then(|v| v.as_str()).unwrap_or("");
                let (final_png, mut meta) = {
                    let w = wf.world.read().unwrap();
                    let b = user_bounds
                        .or_else(|| w.occupied_bounds())
                        .unwrap_or([-12, 64, -12, 12, 80, 12]);
                    if is_underside {
                        crate::interior::render_underside_png(
                            &w,
                            b,
                            strip_bottom_layers,
                            width,
                            height,
                            time_of_day,
                            overlay_grid,
                        )?
                    } else {
                        crate::interior::render_interior_rooms_png(
                            &w,
                            b,
                            room_index,
                            max_rooms,
                            width,
                            height,
                            explicit_tod,
                            walk_start,
                        )?
                    }
                };
                let cap_dir = state.exports_dir.join("captures");
                let _ = fs::create_dir_all(&cap_dir);
                let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                let kind_tag = if is_underside { "underside" } else { "interior_rooms" };
                let fname = format!("{}_{}_{}.png", label.replace(|c: char| !c.is_alphanumeric() && c != '_', "_"), kind_tag, ts);
                let fpath = cap_dir.join(&fname);
                let _ = fs::write(&fpath, &final_png);
                let b64 = base64::engine::general_purpose::STANDARD.encode(&final_png);
                meta["world_id"] = json!(wf.id);
                meta["saved_path"] = json!(fpath.to_string_lossy());
                return Ok(json!({
                    "content": [
                        { "type": "image", "data": b64, "mimeType": "image/png" },
                        { "type": "text", "text": serde_json::to_string_pretty(&meta).unwrap_or_default() }
                    ]
                }));
            }

            // 2. 2x2 Turnaround, 2x2 Tight Closeups, 2x2 Multi-Scale (Macro+Top+Meso+Micro), or 2x2 True Orthographic Elevations Contact Sheets
            if preset.eq_ignore_ascii_case("turnaround")
                || preset.eq_ignore_ascii_case("closeups")
                || preset.eq_ignore_ascii_case("ortho_elevations")
                || preset.eq_ignore_ascii_case("multiscale")
            {
                let user_bounds = parse_user_bounds();
                let is_closeups = preset.eq_ignore_ascii_case("closeups");
                let is_ortho_sheet = preset.eq_ignore_ascii_case("ortho_elevations");
                let is_multiscale = preset.eq_ignore_ascii_case("multiscale");
                let req_quality = args.get("quality").and_then(|v| v.as_str()).unwrap_or("standard");
                let (final_png, mut meta) = {
                    let w = wf.world.read().unwrap();
                    let b = user_bounds
                        .or_else(|| w.occupied_bounds())
                        .unwrap_or([-8, 64, -8, 8, 76, 8]);
                    let (png_bytes, mut m) = if is_multiscale {
                        crate::raycast::render_multiscale_png(&w, b, fov, width, height, time_of_day, req_quality)
                    } else if is_ortho_sheet {
                        crate::raycast::render_ortho_elevations_png(&w, b, front_axis, width, height, time_of_day, overlay_grid, overlay_axes)
                    } else if is_closeups {
                        crate::raycast::render_closeups_png(&w, b, width, height, time_of_day, overlay_axes, overlay_grid)
                    } else {
                        crate::raycast::render_turnaround_png(&w, b, fov, width, height, time_of_day, clip_y)
                    };
                    if let Some(cmp_s) = compare_image {
                        let (dp, dm) = crate::vision::compose_side_by_side_diff_with_metrics_ex(
                            None, &w.palette, Path::new(cmp_s), &png_bytes, overlay_grid, edge_overlay, semantic_overlay,
                        )?;
                        m["side_by_side_diff"] = json!(true);
                        m["edge_overlay"] = json!(edge_overlay);
                        m["semantic_overlay"] = json!(semantic_overlay);
                        m["diff_metrics"] = dm;
                        (dp, m)
                    } else {
                        (png_bytes, m)
                    }
                };
                let cap_dir = state.exports_dir.join("captures");
                let _ = fs::create_dir_all(&cap_dir);
                let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                let kind_tag = if is_multiscale { "multiscale" } else if is_ortho_sheet { "ortho" } else if is_closeups { "closeups" } else { "turnaround" };
                let fname = format!("{}_{}_{}.png", label.replace(|c: char| !c.is_alphanumeric() && c != '_', "_"), kind_tag, ts);
                let fpath = cap_dir.join(&fname);
                let _ = fs::write(&fpath, &final_png);
                let b64 = base64::engine::general_purpose::STANDARD.encode(&final_png);
                meta["world_id"] = json!(wf.id);
                meta["saved_path"] = json!(fpath.to_string_lossy());
                return Ok(json!({
                    "content": [
                        { "type": "image", "data": b64, "mimeType": "image/png" },
                        { "type": "text", "text": serde_json::to_string_pretty(&meta).unwrap_or_default() }
                    ]
                }));
            }

            // 1E-b. Render Studio Async Job Status Poll (`preset='studio_status'`)
            if preset.eq_ignore_ascii_case("studio_status") {
                let job_id_opt = args
                    .get("job_id")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty());
                if let Some(jid) = job_id_opt {
                    let found = state.studio_jobs.read().ok().and_then(|m| m.get(jid).cloned());
                    return match found {
                        Some(job) => Ok(text_ok(json!({
                            "ok": true,
                            "job_id": jid,
                            "job": job
                        }))),
                        None => Ok(text_ok(json!({
                            "ok": false,
                            "job_id": jid,
                            "error": "Render Studio job not found"
                        }))),
                    };
                } else {
                    let mut jobs: Vec<crate::studio_render::StudioJobStatus> = state
                        .studio_jobs
                        .read()
                        .map(|m| m.values().cloned().collect())
                        .unwrap_or_default();
                    jobs.sort_by(|a, b| b.job_id.cmp(&a.job_id));
                    let caps = crate::studio_render::studio_capabilities();
                    return Ok(text_ok(json!({
                        "ok": true,
                        "capabilities": caps,
                        "jobs": jobs
                    })));
                }
            }

            // 1E-c. AI Modded & Vanilla Block State Visual Pre-Inspection (`preset='render_block_states' | 'preview_blocks'`)
            if matches!(
                preset.to_ascii_lowercase().as_str(),
                "render_block_states" | "preview_blocks" | "block_states"
            ) {
                let raw_states = args
                    .get("states")
                    .and_then(|v| v.as_array())
                    .ok_or("preset='render_block_states' requires non-empty `states` array (1..32 block states)")?;
                if raw_states.is_empty() {
                    return Err("`states` must contain 1..32 block states".into());
                }
                let mut parsed_specs: Vec<(String, String)> = Vec::with_capacity(raw_states.len().min(32));
                for item in raw_states.iter().take(32) {
                    if let Some(s) = item.as_str() {
                        parsed_specs.push((s.to_string(), s.to_string()));
                    } else if let Some(obj) = item.as_object() {
                        let name = obj
                            .get("name")
                            .or_else(|| obj.get("id"))
                            .or_else(|| obj.get("block"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("minecraft:air")
                            .trim();
                        if let Some(props) = obj.get("properties").and_then(|v| v.as_object()) {
                            if props.is_empty() {
                                parsed_specs.push((name.to_string(), name.to_string()));
                            } else {
                                let mut kv: Vec<String> = props
                                    .iter()
                                    .map(|(k, v)| {
                                        let vs = match v {
                                            Value::String(sv) => sv.clone(),
                                            Value::Bool(b) => b.to_string(),
                                            Value::Number(n) => n.to_string(),
                                            other => other.to_string(),
                                        };
                                        format!("{}={}", k.trim(), vs.trim())
                                    })
                                    .collect();
                                kv.sort();
                                let full = format!("{}[{}]", name, kv.join(","));
                                parsed_specs.push((full.clone(), full));
                            }
                        } else {
                            parsed_specs.push((name.to_string(), name.to_string()));
                        }
                    } else {
                        parsed_specs.push(("minecraft:air".to_string(), "minecraft:air".to_string()));
                    }
                }

                let tile_size = args.get("tile_size").and_then(|v| v.as_u64()).unwrap_or(256).clamp(64, 512) as u32;
                let yaw_deg = args.get("yaw").and_then(|v| v.as_f64()).unwrap_or(45.0) as f32;
                let pitch_deg = args.get("pitch").and_then(|v| v.as_f64()).unwrap_or(32.0) as f32;
                let follow_cam = args.get("follow_camera").and_then(|v| v.as_bool()).unwrap_or(false);
                let ortho_preview = !args
                    .get("projection")
                    .and_then(|v| v.as_str())
                    .map(|s| s.eq_ignore_ascii_case("perspective") || s.eq_ignore_ascii_case("persp"))
                    .unwrap_or(false);
                let cam_dir_override = if follow_cam {
                    match (
                        args.get("cam").and_then(|v| v.as_array()),
                        args.get("look_at").and_then(|v| v.as_array()),
                    ) {
                        (Some(ca), Some(la)) if ca.len() >= 3 && la.len() >= 3 => Some([
                            (ca[0].as_f64().unwrap_or(1.0) - la[0].as_f64().unwrap_or(0.0)) as f32,
                            (ca[1].as_f64().unwrap_or(1.0) - la[1].as_f64().unwrap_or(0.0)) as f32,
                            (ca[2].as_f64().unwrap_or(1.0) - la[2].as_f64().unwrap_or(0.0)) as f32,
                        ]),
                        _ => None,
                    }
                } else {
                    None
                };
                let return_mode = args
                    .get("return_mode")
                    .and_then(|v| v.as_str())
                    .unwrap_or("auto")
                    .trim()
                    .to_lowercase();

                let items = {
                    let w = wf.world.read().unwrap();
                    crate::raycast::render_block_states_preview(
                        &w,
                        &parsed_specs,
                        tile_size,
                        yaw_deg,
                        pitch_deg,
                        cam_dir_override,
                        ortho_preview,
                    )
                };
                let sheet_png = crate::raycast::compose_block_states_contact_sheet(
                    &items,
                    yaw_deg,
                    pitch_deg,
                    ortho_preview,
                );

                let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                let safe_lbl = label.replace(|c: char| !c.is_alphanumeric() && c != '_', "_");
                let out_dir = state.exports_dir.join("captures").join(format!("{}_blocks_{}", safe_lbl, ts));
                let _ = fs::create_dir_all(&out_dir);
                let sheet_path = out_dir.join("contact_sheet.png");
                let _ = fs::write(&sheet_path, &sheet_png);

                let mut blocks_meta: Vec<Value> = Vec::with_capacity(items.len());
                for it in &items {
                    let safe_name: String = it
                        .base_name
                        .chars()
                        .map(|c| if c.is_alphanumeric() || c == '_' { c } else { '_' })
                        .take(40)
                        .collect();
                    let tile_path = out_dir.join(format!("{:02}_{}.png", it.index, safe_name));
                    let _ = fs::write(&tile_path, &it.png);
                    blocks_meta.push(json!({
                        "index": it.index,
                        "input": it.input_label,
                        "canonical": it.canonical_spec,
                        "base_name": it.base_name,
                        "is_air": it.is_air,
                        "is_modded": it.is_modded,
                        "is_known": it.is_known,
                        "missing": !it.is_air && !it.is_known,
                        "has_custom_model": it.has_custom_model,
                        "box_count": it.box_count,
                        "shape": it.shape_name,
                        "rgb": it.rgb,
                        "transparent": it.transparent,
                        "emissive": it.emissive,
                        "properties": it.properties,
                        "tile_size": it.tile_size,
                        "saved_path": tile_path.to_string_lossy(),
                    }));
                }

                let mut content: Vec<Value> = Vec::new();
                let eff_mode = match return_mode.as_str() {
                    "individual" | "tiles" => "individual",
                    "contact_sheet" | "sheet" => "contact_sheet",
                    "both" => "both",
                    _ => {
                        if items.len() == 1 {
                            "individual"
                        } else {
                            "contact_sheet"
                        }
                    }
                };
                if eff_mode == "contact_sheet" || eff_mode == "both" {
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&sheet_png);
                    content.push(json!({ "type": "image", "data": b64, "mimeType": "image/png" }));
                }
                if eff_mode == "individual" || eff_mode == "both" {
                    for it in &items {
                        let b64 = base64::engine::general_purpose::STANDARD.encode(&it.png);
                        content.push(json!({ "type": "image", "data": b64, "mimeType": "image/png" }));
                    }
                }
                let missing_count = items.iter().filter(|it| !it.is_air && !it.is_known).count();
                content.push(json!({
                    "type": "text",
                    "text": serde_json::to_string_pretty(&json!({
                        "ok": true,
                        "world_id": wf.id,
                        "preset": "render_block_states",
                        "return_mode": eff_mode,
                        "count": items.len(),
                        "missing_count": missing_count,
                        "tile_size": tile_size,
                        "projection": if ortho_preview { "ortho" } else { "perspective" },
                        "yaw": yaw_deg,
                        "pitch": pitch_deg,
                        "contact_sheet_path": sheet_path.to_string_lossy(),
                        "output_dir": out_dir.to_string_lossy(),
                        "blocks": blocks_meta
                    })).unwrap_or_default()
                }));
                return Ok(json!({ "content": content }));
            }

            // 1F. Pro Cinematic Render Studio (`studio_poster` 4K PNG | `studio_orbit` 60fps MP4 | `studio_timelapse` 60fps Build-Growth MP4 | `studio_keyframe` Catmull-Rom Spline MP4!)
            if matches!(
                preset.to_ascii_lowercase().as_str(),
                "studio_poster" | "studio_orbit" | "studio_timelapse" | "studio_keyframe"
            ) {
                let s_mode = match preset.to_ascii_lowercase().as_str() {
                    "studio_orbit" => "orbit",
                    "studio_timelapse" => "timelapse",
                    "studio_keyframe" => "keyframe",
                    _ => "poster",
                };
                let async_job = args.get("async_job").and_then(|v| v.as_bool()).unwrap_or(false);
                let kfs: Vec<crate::studio_render::StudioKeyframe> = args
                    .get("keyframes")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .unwrap_or_default();
                let s_req = crate::studio_render::StudioRenderRequest {
                    mode: s_mode.to_string(),
                    quality: args.get("quality").and_then(|v| v.as_str()).unwrap_or("cinematic").to_string(),
                    width: args.get("width").and_then(|v| v.as_u64()).map(|v| v as u32),
                    height: args.get("height").and_then(|v| v.as_u64()).map(|v| v as u32),
                    fps: args.get("fps").and_then(|v| v.as_u64()).map(|v| v as u32),
                    duration_sec: args.get("duration_sec").and_then(|v| v.as_f64()).map(|v| v as f32),
                    ssaa: args.get("ssaa").and_then(|v| v.as_u64()).map(|v| v as u32),
                    time_of_day: args.get("time_of_day").and_then(|v| v.as_str()).unwrap_or("sunset").to_string(),
                    fov_deg: args.get("fov").and_then(|v| v.as_f64()).unwrap_or(48.0) as f32,
                    cam: args.get("cam").and_then(|v| v.as_array()).and_then(|a| {
                        if a.len() == 3 {
                            Some([a[0].as_f64()? as f32, a[1].as_f64()? as f32, a[2].as_f64()? as f32])
                        } else {
                            None
                        }
                    }),
                    look_at: args.get("look_at").and_then(|v| v.as_array()).and_then(|a| {
                        if a.len() == 3 {
                            Some([a[0].as_f64()? as f32, a[1].as_f64()? as f32, a[2].as_f64()? as f32])
                        } else {
                            None
                        }
                    }),
                    orbit_degrees: args.get("orbit_degrees").and_then(|v| v.as_f64()).map(|v| v as f32),
                    elevation_deg: args.get("elevation_deg").and_then(|v| v.as_f64()).unwrap_or(26.0) as f32,
                    distance_scale: args.get("distance_scale").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                    fog_density: args.get("fog_density").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                    gi_strength: args.get("gi_strength").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                    exposure: args.get("exposure").and_then(|v| v.as_f64()).unwrap_or(1.08) as f32,
                    soft_shadows: args.get("soft_shadows").and_then(|v| v.as_bool()).unwrap_or(true),
                    water_reflections: args.get("water_reflections").and_then(|v| v.as_bool()).unwrap_or(true),
                    dof_aperture: args.get("dof_aperture").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                    dof_focus_dist: args.get("dof_focus_dist").and_then(|v| v.as_f64()).map(|v| v as f32),
                    bloom_strength: args.get("bloom_strength").and_then(|v| v.as_f64()).unwrap_or(0.42) as f32,
                    weather: args.get("weather").and_then(|v| v.as_str()).unwrap_or("clear").to_string(),
                    weather_intensity: args.get("weather_intensity").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                    phase_subtitles: args.get("phase_subtitles").and_then(|v| v.as_bool()).unwrap_or(false),
                    bgm_path: args.get("bgm_path").and_then(|v| v.as_str()).map(|s| s.to_string()),
                    bgm_volume: args.get("bgm_volume").and_then(|v| v.as_f64()).unwrap_or(0.72) as f32,
                    watermark: args.get("watermark").and_then(|v| v.as_bool()).unwrap_or(false),
                    watermark_text: args.get("watermark_text").and_then(|v| v.as_str()).map(|s| s.to_string()),
                    keyframes: kfs,
                    timelapse_strategy: args
                        .get("timelapse_strategy")
                        .and_then(|v| v.as_str())
                        .unwrap_or("auto")
                        .to_string(),
                    name: args.get("label").and_then(|v| v.as_str()).map(|s| s.to_string()),
                };
                let (scratch, hist_steps) = {
                    let w = wf.world.read().unwrap();
                    (w.clone_for_studio(s_mode == "timelapse"), w.undo_stack.len())
                };
                let exp_dir = state.exports_dir.clone();
                let ts_ms = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_millis())
                    .unwrap_or(0);
                let jid = format!("mcp-studio-{}", ts_ms);
                let init_status = crate::studio_render::StudioJobStatus {
                    job_id: jid.clone(),
                    mode: s_req.mode.clone(),
                    quality: s_req.quality.clone(),
                    status: "running".to_string(),
                    progress: 0.01,
                    frame_cur: 0,
                    frame_total: 1,
                    stage: "正在初始化电影级 GPU 渲染工坊...".to_string(),
                    encoder: "initializing".to_string(),
                    filename: String::new(),
                    path: String::new(),
                    download_url: String::new(),
                    width: s_req.width.unwrap_or(1920),
                    height: s_req.height.unwrap_or(1080),
                    fps: s_req.fps.unwrap_or(60),
                    duration_sec: s_req.duration_sec.unwrap_or(8.0),
                    size_mb: 0.0,
                    elapsed_sec: 0.0,
                    history_steps: hist_steps,
                    timelapse_strategy: s_req.timelapse_strategy.clone(),
                    gpu_renderer: crate::gpu::gpu_status().adapter_name,
                    error: None,
                };
                if let Ok(mut map) = state.studio_jobs.write() {
                    if map.len() > 24 {
                        if let Some(oldest) = map.keys().next().cloned() {
                            map.remove(&oldest);
                        }
                    }
                    map.insert(jid.clone(), init_status.clone());
                }
                let jobs_arc = state.studio_jobs.clone();

                if async_job {
                    let jid_bg = jid.clone();
                    tokio::task::spawn_blocking(move || {
                        if let Err(err) = crate::studio_render::execute_studio_render(
                            scratch,
                            &exp_dir,
                            &s_req,
                            &jid_bg,
                            Some(jobs_arc.clone()),
                        ) {
                            if let Ok(mut map) = jobs_arc.write() {
                                if let Some(s) = map.get_mut(&jid_bg) {
                                    s.status = "error".to_string();
                                    s.stage = "渲染失败".to_string();
                                    s.error = Some(err);
                                }
                            }
                        }
                    });
                    return Ok(text_ok(json!({
                        "ok": true,
                        "async": true,
                        "world_id": wf.id,
                        "job_id": jid,
                        "job": init_status,
                        "next_step": "Poll ouranos_capture_camera(preset='studio_status', job_id=...) until job.status == 'done' (or 'error')."
                    })));
                }

                let jid_sync = jid.clone();
                let job_res = tokio::task::spawn_blocking(move || {
                    match crate::studio_render::execute_studio_render(
                        scratch,
                        &exp_dir,
                        &s_req,
                        &jid_sync,
                        Some(jobs_arc.clone()),
                    ) {
                        Ok(res) => Ok(res),
                        Err(err) => {
                            if let Ok(mut map) = jobs_arc.write() {
                                if let Some(s) = map.get_mut(&jid_sync) {
                                    s.status = "error".to_string();
                                    s.stage = "渲染失败".to_string();
                                    s.error = Some(err.clone());
                                }
                            }
                            Err(err)
                        }
                    }
                })
                .await
                .map_err(|e| format!("Studio render worker error: {}", e))??;

                let mut content: Vec<Value> = Vec::new();
                // For PNG poster <= 6 MB, also attach a compact visual preview for the AI!
                if s_mode == "poster" {
                    if let Ok(raw_png) = fs::read(&job_res.path) {
                        if let Ok(im) = image::load_from_memory(&raw_png) {
                            let thumb = im.thumbnail(1280, 720);
                            let mut tbuf = std::io::Cursor::new(Vec::new());
                            if thumb.write_to(&mut tbuf, image::ImageFormat::Png).is_ok() {
                                let b64 = base64::engine::general_purpose::STANDARD.encode(tbuf.into_inner());
                                content.push(json!({ "type": "image", "data": b64, "mimeType": "image/png" }));
                            }
                        }
                    }
                }
                content.push(json!({
                    "type": "text",
                    "text": serde_json::to_string_pretty(&json!({
                        "ok": true,
                        "world_id": wf.id,
                        "job_id": jid,
                        "studio": job_res
                    })).unwrap_or_default()
                }));
                return Ok(json!({ "content": content }));
            }

            // 3. Standard, Authentic Minecraft Vanilla, OR Cinematic Single-Angle Raycast Camera!
            let quality_s = args
                .get("quality")
                .and_then(|v| v.as_str())
                .unwrap_or("standard")
                .trim()
                .to_lowercase();
            let is_vanilla_req = matches!(quality_s.as_str(), "vanilla" | "mc_vanilla" | "classic");
            let is_cinematic_req = quality_s == "cinematic";
            let is_transparent_req = args.get("transparent").and_then(|v| v.as_bool()).unwrap_or(false);
            let anim_time_opt = args.get("anim_time").and_then(|v| v.as_f64()).map(|v| v as f32);
            let mut render_cfg = if is_vanilla_req {
                crate::gpu::RenderSettings::vanilla()
            } else if is_cinematic_req {
                let mut c = crate::gpu::RenderSettings::cinematic();
                if let Some(s) = args.get("ssaa").and_then(|v| v.as_u64()) { c.ssaa = (s as u32).clamp(1, 2); }
                if let Some(f) = args.get("fog_density").and_then(|v| v.as_f64()) { c.fog_density = (f as f32).clamp(0.0, 2.5); }
                if let Some(g) = args.get("gi_strength").and_then(|v| v.as_f64()) { c.gi_strength = (g as f32).clamp(0.0, 2.0); }
                if let Some(e) = args.get("exposure").and_then(|v| v.as_f64()) { c.exposure = (e as f32).clamp(0.5, 2.0); }
                if let Some(ss) = args.get("soft_shadows").and_then(|v| v.as_bool()) { c.sun_softness = if ss { 0.044 } else { 0.0 }; }
                if let Some(wr) = args.get("water_reflections").and_then(|v| v.as_bool()) { c.water_reflections = wr; }
                if let Some(da) = args.get("dof_aperture").and_then(|v| v.as_f64()) { c.dof_aperture = (da as f32).clamp(0.0, 1.2); }
                if let Some(df) = args.get("dof_focus_dist").and_then(|v| v.as_f64()) { c.dof_focus_dist = (df as f32).max(0.0); }
                if let Some(bs) = args.get("bloom_strength").and_then(|v| v.as_f64()) { c.bloom_strength = (bs as f32).clamp(0.0, 2.0); }
                if let Some(wt) = args.get("weather").and_then(|v| v.as_str()) { c.weather = wt.to_string(); }
                if let Some(wi) = args.get("weather_intensity").and_then(|v| v.as_f64()) { c.weather_intensity = (wi as f32).clamp(0.0, 1.8); }
                c
            } else {
                crate::gpu::RenderSettings::standard()
            };
            render_cfg.transparent_bg = is_transparent_req;
            let (cam, look_at, used_max_dist, occ_bounds, final_png, diff_metrics_opt) = {
                let w = wf.world.read().unwrap();
                let bounds_opt = w.info().bounds;
                let occ_b = parse_user_bounds().or_else(|| w.occupied_bounds());
                let max_w = if is_cinematic_req || is_vanilla_req { 3840 } else { 1920 };
                let max_h = if is_cinematic_req || is_vanilla_req { 2160 } else { 1080 };
                let aspect = width.clamp(160, max_w) as f32 / height.clamp(120, max_h) as f32;

                let (mut c, l, mut eff_fov, auto_md) = if let (Some(ca), Some(la)) = (
                    args.get("cam").and_then(|v| v.as_array()),
                    args.get("look_at").and_then(|v| v.as_array()),
                ) {
                    let c0 = [ca[0].as_f64().unwrap_or(0.0) as f32, ca[1].as_f64().unwrap_or(100.0) as f32, ca[2].as_f64().unwrap_or(80.0) as f32];
                    let l0 = [la[0].as_f64().unwrap_or(0.0) as f32, la[1].as_f64().unwrap_or(70.0) as f32, la[2].as_f64().unwrap_or(0.0) as f32];
                    let f0 = if is_ortho_req {
                        let span_est = occ_b
                            .map(|bb| ((bb[3] - bb[0]).max(bb[4] - bb[1]).max(bb[5] - bb[2]) as f32).max(8.0))
                            .unwrap_or(24.0);
                        -ortho_scale_opt.unwrap_or(span_est * 0.65)
                    } else {
                        fov
                    };
                    (c0, l0, f0, 0.0f32)
                } else if matches!(
                    preset.to_ascii_lowercase().as_str(),
                    "front" | "back" | "left" | "right" | "front_left" | "front_right" | "back_left" | "back_right"
                ) {
                    let bb = occ_b.unwrap_or([-12, 64, -12, 12, 80, 12]);
                    let (c0, l0, mut f0, md0) = crate::raycast::camera_for_named_view(bb, preset, front_axis, is_ortho_req, fov, aspect);
                    if is_ortho_req {
                        if let Some(os) = ortho_scale_opt {
                            f0 = -os.abs();
                        }
                    }
                    (c0, l0, f0, md0)
                } else if let Some(ref b) = bounds_opt {
                    let cx = (b.min_x + b.max_x) as f32 * 0.5;
                    let top_y = clip_y.map_or(b.max_y, |cy| b.max_y.min(cy));
                    let cy = (b.min_y + top_y) as f32 * 0.45;
                    let cz = (b.min_z + b.max_z) as f32 * 0.5;
                    let span = ((b.max_x - b.min_x).max(b.max_z - b.min_z).max(top_y - b.min_y) as f32).max(24.0);
                    let (c0, l0) = match preset {
                        "top" => ([cx + 0.5, top_y as f32 + span * 1.15, cz + 0.5], [cx, cy, cz]),
                        "auto_opposite" => ([cx - span * 0.85, cy + span * 0.55, cz - span * 0.85], [cx, cy, cz]),
                        _ => ([cx + span * 0.85, cy + span * 0.55, cz + span * 0.85], [cx, cy, cz]),
                    };
                    let f0 = if is_ortho_req {
                        -ortho_scale_opt.unwrap_or(span * 0.65)
                    } else {
                        fov
                    };
                    (c0, l0, f0, 0.0f32)
                } else {
                    ([60.0, 95.0, 60.0], [0.0, 64.0, 0.0], if is_ortho_req { -ortho_scale_opt.unwrap_or(20.0) } else { fov }, 0.0f32)
                };

                let max_dist = if let Some(md) = user_max_dist {
                    md.clamp(64.0, 16000.0)
                } else if auto_md > 0.0 {
                    auto_md
                } else if let Some(ref b) = bounds_opt {
                    let dx = (c[0] - b.min_x as f32).abs().max((c[0] - b.max_x as f32).abs());
                    let dy = (c[1] - b.min_y as f32).abs().max((c[1] - b.max_y as f32).abs());
                    let dz = (c[2] - b.min_z as f32).abs().max((c[2] - b.max_z as f32).abs());
                    ((dx * dx + dy * dy + dz * dz).sqrt() + 128.0).clamp(1200.0, 16000.0)
                } else {
                    1200.0
                };
                let eff_tod_owned = if time_of_day.eq_ignore_ascii_case("auto") {
                    compare_image
                        .and_then(|p| fs::read(p).ok())
                        .and_then(|bytes| image::load_from_memory(&bytes).ok())
                        .map(|im| {
                            let rgba = im.to_rgba8();
                            let m = crate::vision::extract_foreground_mask(&rgba, 96, 72);
                            crate::vision_v2::estimate_lighting_and_wb(&rgba, &m).inferred_time_of_day
                        })
                        .unwrap_or_else(|| "day".to_string())
                } else {
                    time_of_day.to_string()
                };
                let matched_pose_opt = if auto_match_camera {
                    if let Some(cmp_s) = compare_image {
                        match crate::vision_v2::auto_match_camera_pose(&w, Path::new(cmp_s), c, l, eff_fov, max_dist, &eff_tod_owned, clip_y) {
                            Ok((mc, mf, rep)) => {
                                c = mc;
                                eff_fov = mf;
                                Some(rep)
                            }
                            Err(_) => None,
                        }
                    } else {
                        None
                    }
                } else {
                    None
                };
                let png = if let Some(at_sec) = anim_time_opt {
                    let mut snap = w.clone_for_studio(false);
                    let mut pkeys = std::collections::HashMap::new();
                    crate::anim_tex::apply_anim_frame_for_render(&mut snap.palette, at_sec, &mut pkeys);
                    let out = if is_cinematic_req || is_vanilla_req || is_transparent_req {
                        crate::raycast::render_camera_png_ex(
                            &snap, c, l, eff_fov, width, height, max_dist, &eff_tod_owned, clip_y, &render_cfg, None,
                        )
                    } else {
                        render_camera_png(&snap, c, l, eff_fov, width, height, max_dist, &eff_tod_owned, clip_y)
                    };
                    if !pkeys.is_empty() {
                        crate::anim_tex::restore_gpu_atlas_base_frames();
                    }
                    out
                } else if is_cinematic_req || is_vanilla_req || is_transparent_req {
                    crate::raycast::render_camera_png_ex(
                        &w, c, l, eff_fov, width, height, max_dist, &eff_tod_owned, clip_y, &render_cfg, None,
                    )
                } else {
                    render_camera_png(&w, c, l, eff_fov, width, height, max_dist, &eff_tod_owned, clip_y)
                };
                let (out_png, dm_opt) = if let Some(cmp_s) = compare_image {
                    let hud_png = crate::vision::apply_camera_overlays_png(
                        &png, c, l, occ_b, clip_y, overlay_axes, false,
                    );
                    let (dp, mut dm) = crate::vision::compose_side_by_side_diff_with_metrics_ex(
                        Some((&w, c, l, eff_fov, max_dist, clip_y)),
                        &w.palette,
                        Path::new(cmp_s),
                        &hud_png,
                        overlay_grid,
                        edge_overlay,
                        semantic_overlay,
                    )?;
                    if let Some(mp) = matched_pose_opt {
                        dm["auto_matched_camera"] = mp;
                    }
                    (dp, Some(dm))
                } else if overlay_axes || overlay_grid {
                    (
                        crate::vision::apply_camera_overlays_png(
                            &png, c, l, occ_b, clip_y, overlay_axes, overlay_grid,
                        ),
                        None,
                    )
                } else {
                    (png, None)
                };
                (c, l, max_dist, occ_b, out_png, dm_opt)
            };

            let cap_dir = state.exports_dir.join("captures");
            let _ = fs::create_dir_all(&cap_dir);
            let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let fname = format!("{}_{}.png", label.replace(|c: char| !c.is_alphanumeric() && c != '_', "_"), ts);
            let fpath = cap_dir.join(&fname);
            let _ = fs::write(&fpath, &final_png);
            let b64 = base64::engine::general_purpose::STANDARD.encode(&final_png);

            let mut resp_meta = json!({
                "world_id": wf.id,
                "saved_path": fpath.to_string_lossy(),
                "cam": cam,
                "look_at": look_at,
                "projection": if is_ortho_req { "ortho" } else { "perspective" },
                "clip_y": clip_y,
                "overlay_axes": overlay_axes,
                "overlay_grid": overlay_grid,
                "side_by_side_diff": compare_image.is_some(),
                "edge_overlay": edge_overlay,
                "semantic_overlay": semantic_overlay,
                "bounds": occ_bounds,
                "max_dist": used_max_dist.round(),
                "quality": if is_vanilla_req { "vanilla" } else if is_cinematic_req { "cinematic" } else { "standard" },
                "transparent": is_transparent_req,
                "resolution": [width, height]
            });
            if let Some(dm) = diff_metrics_opt {
                resp_meta["diff_metrics"] = dm;
            }
            Ok(json!({
                "content": [
                    { "type": "image", "data": b64, "mimeType": "image/png" },
                    { "type": "text", "text": serde_json::to_string_pretty(&resp_meta).unwrap_or_default() }
                ]
            }))
        }
        "ouranos_apply_voxel_bin" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let path_s = args.get("path").and_then(|v| v.as_str()).ok_or("Missing required 'path'")?;
            let label = args.get("label").and_then(|v| v.as_str()).unwrap_or("高精程序化雕刻");
            let bytes = fs::read(path_s).map_err(|e| format!("Failed to read {}: {}", path_s, e))?;
            let (rep, dirty) = {
                let mut w = wf.world.write().unwrap();
                apply_ovox_bytes(&mut w, &bytes, label)?
            };
            broadcast_workflow_dirty(&state, &wf, dirty, label);
            let info = wf.world.read().unwrap().info();
            Ok(text_ok(json!({ "ok": true, "world_id": wf.id, "report": rep, "world": info })))
        }
        "ouranos_import_world" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let path_s = args.get("path").and_then(|v| v.as_str()).ok_or("Missing required 'path'")?;
            let clear_first = args.get("clear_first").and_then(|v| v.as_bool()).unwrap_or(true);
            let offset = if let Some(arr) = args.get("offset").and_then(|v| v.as_array()) {
                if arr.len() == 3 {
                    [
                        arr[0].as_i64().unwrap_or(0) as i32,
                        arr[1].as_i64().unwrap_or(0) as i32,
                        arr[2].as_i64().unwrap_or(0) as i32,
                    ]
                } else {
                    [0, 0, 0]
                }
            } else {
                [0, 0, 0]
            };
            let crop = args.get("crop").and_then(|v| v.as_array()).and_then(|arr| {
                if arr.len() == 4 {
                    Some([
                        arr[0].as_i64().unwrap_or(0) as i32,
                        arr[1].as_i64().unwrap_or(0) as i32,
                        arr[2].as_i64().unwrap_or(0) as i32,
                        arr[3].as_i64().unwrap_or(0) as i32,
                    ])
                } else {
                    None
                }
            });
            let opts = ImportOptions {
                offset,
                crop,
                clear_first,
                rotate_y: args.get("rotate_y").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                mirror_x: args.get("mirror_x").and_then(|v| v.as_bool()).unwrap_or(false),
                mirror_z: args.get("mirror_z").and_then(|v| v.as_bool()).unwrap_or(false),
                skip_air: args.get("skip_air").and_then(|v| v.as_bool()).unwrap_or(true),
                region: args.get("region").and_then(|v| v.as_str()).map(|s| s.to_string()).filter(|s| !s.trim().is_empty()),
            };
            let (rep, dirty, removed, info, displays) = {
                let mut w = wf.world.write().unwrap();
                let (r, d, rem) = import_world_or_schem(&mut w, Path::new(path_s), &opts)?;
                (r, d, rem, w.info(), w.display_entities.clone())
            };
            if clear_first {
                *wf.title.write().unwrap() = info.name.clone();
                let _ = wf.tx_ws.send(WsEvent::Text(
                    json!({ "type": "world_reset", "world_id": wf.id, "removed": removed, "info": info, "activity": format!("已导入 {}", rep.format) }).to_string(),
                ));
            }
            if !displays.is_empty() || clear_first {
                let _ = wf.tx_ws.send(WsEvent::Text(
                    json!({ "type": "display_entities_updated", "world_id": wf.id, "display_entities": displays, "info": info }).to_string(),
                ));
            }
            broadcast_workflow_dirty(&state, &wf, dirty, &format!("导入 {}", rep.format));
            Ok(text_ok(json!({ "ok": true, "world_id": wf.id, "report": rep, "world": info })))
        }
        "ouranos_focus_viewport" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let cam = args.get("cam").cloned().unwrap_or(json!([80, 110, 80]));
            let look_at = args.get("look_at").cloned().unwrap_or(json!([0, 72, 0]));
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({ "type": "focus_camera", "world_id": wf.id, "cam": cam, "look_at": look_at }).to_string(),
            ));
            Ok(text_ok(json!({ "ok": true, "world_id": wf.id, "cam": cam, "look_at": look_at })))
        }
        "ouranos_survey_map" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let rep = {
                let w = wf.world.read().unwrap();
                ops_geom::op_survey_map(&w, args)?
            };
            Ok(text_ok(rep))
        }
        "ouranos_set_mc_version" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let ver_s = args
                .get("mc_version")
                .and_then(|v| v.as_str())
                .ok_or("Missing required 'mc_version' (1.20.1 | 1.21.1 | 1.21.11)")?;
            let ver = McVersion::parse(ver_s)?;
            let convert_existing = args.get("convert_existing").and_then(|v| v.as_bool()).unwrap_or(true);
            let loader_opt = args.get("mod_loader").and_then(|v| v.as_str()).map(normalize_mod_loader);
            let (converted, subs, dirty, info, displays) = {
                let mut w = wf.world.write().unwrap();
                if let Some(ref ld) = loader_opt {
                    w.mod_loader = ld.clone();
                }
                let (c, s, d) = w.set_mc_version(ver, convert_existing);
                (c, s, d, w.info(), w.display_entities.clone())
            };
            let act = if converted > 0 {
                format!("已切换至 MC {}（自动替换 {} 个不兼容原版方块）", ver.as_str(), converted)
            } else {
                format!("已切换目标版本为 MC {}", ver.as_str())
            };
            broadcast_workflow_dirty(&state, &wf, dirty, &act);
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({
                    "type": "display_entities_updated",
                    "world_id": wf.id,
                    "display_entities": displays,
                    "info": info,
                })
                .to_string(),
            ));
            Ok(text_ok(json!({
                "ok": true,
                "world_id": wf.id,
                "mc_version": ver.as_str(),
                "data_version": ver.data_version(),
                "mod_loader": info.mod_loader,
                "converted_blocks": converted,
                "substitutions": subs,
                "world": info
            })))
        }
        "ouranos_build_mapart" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let path_s = args.get("path").and_then(|v| v.as_str()).ok_or("Missing required 'path'")?;
            let img_bytes = fs::read(path_s).map_err(|e| format!("Failed to read image {}: {}", path_s, e))?;
            let def = MapArtConfig::default();
            let origin = if let Some(arr) = args.get("origin").and_then(|v| v.as_array()) {
                if arr.len() == 3 {
                    [
                        arr[0].as_i64().unwrap_or(-64) as i32,
                        arr[1].as_i64().unwrap_or(64) as i32,
                        arr[2].as_i64().unwrap_or(-64) as i32,
                    ]
                } else {
                    def.origin
                }
            } else {
                def.origin
            };
            let cfg = MapArtConfig {
                maps_x: args.get("maps_x").and_then(|v| v.as_u64()).unwrap_or(def.maps_x as u64) as u32,
                maps_z: args.get("maps_z").and_then(|v| v.as_u64()).unwrap_or(def.maps_z as u64) as u32,
                mode: args.get("mode").and_then(|v| v.as_str()).unwrap_or(&def.mode).to_string(),
                dither: args.get("dither").and_then(|v| v.as_str()).unwrap_or(&def.dither).to_string(),
                preset: args.get("preset").and_then(|v| v.as_str()).unwrap_or(&def.preset).to_string(),
                fit: args.get("fit").and_then(|v| v.as_str()).unwrap_or(&def.fit).to_string(),
                brightness: args.get("brightness").and_then(|v| v.as_f64()).unwrap_or(def.brightness as f64) as f32,
                contrast: args.get("contrast").and_then(|v| v.as_f64()).unwrap_or(def.contrast as f64) as f32,
                saturation: args.get("saturation").and_then(|v| v.as_f64()).unwrap_or(def.saturation as f64) as f32,
                max_height: args.get("max_height").and_then(|v| v.as_i64()).unwrap_or(def.max_height as i64) as i32,
                origin,
                align_grid: args.get("align_grid").and_then(|v| v.as_bool()).unwrap_or(def.align_grid),
                support_block: args.get("support_block").and_then(|v| v.as_str()).unwrap_or(&def.support_block).to_string(),
                noobline_block: args.get("noobline_block").and_then(|v| v.as_str()).unwrap_or(&def.noobline_block).to_string(),
                clear_first: args.get("clear_first").and_then(|v| v.as_bool()).unwrap_or(def.clear_first),
            };
            let stem = Path::new(path_s).file_stem().and_then(|s| s.to_str()).unwrap_or("MapArt");
            let (rep, dirty, removed, info) = {
                let mut w = wf.world.write().unwrap();
                let (r, d, rem) = build_mapart_in_world(&mut w, &img_bytes, &cfg, stem)?;
                (r, d, rem, w.info())
            };
            if cfg.clear_first {
                *wf.title.write().unwrap() = info.name.clone();
                let _ = wf.tx_ws.send(WsEvent::Text(
                    json!({ "type": "world_reset", "world_id": wf.id, "removed": removed, "info": info, "activity": format!("已生成立体地图画 {}", stem) }).to_string(),
                ));
            }
            broadcast_workflow_dirty(
                &state,
                &wf,
                dirty,
                &format!("立体地图画 {} ({}×{})", stem, rep.preview.maps_x, rep.preview.maps_z),
            );
            let b64 = rep.preview.preview_png_b64.clone();
            let summary = json!({
                "ok": true,
                "world_id": wf.id,
                "maps": [rep.preview.maps_x, rep.preview.maps_z],
                "size_blocks": [rep.preview.width_blocks, rep.preview.height_span, rep.preview.depth_blocks],
                "bounds": rep.bounds,
                "mode": rep.preview.mode,
                "dither": rep.preview.dither,
                "preset": rep.preview.preset,
                "palette_colors": rep.preview.palette_colors,
                "total_blocks": rep.preview.total_blocks,
                "support_blocks": rep.preview.support_blocks,
                "noobline_blocks": rep.preview.noobline_blocks,
                "dirty_chunks": rep.dirty_chunks,
                "top_materials": rep.preview.materials.iter().take(16).collect::<Vec<_>>(),
                "elapsed_ms": rep.elapsed_ms
            });
            Ok(json!({
                "content": [
                    { "type": "image", "data": b64, "mimeType": "image/png" },
                    { "type": "text", "text": serde_json::to_string_pretty(&summary).unwrap_or_default() }
                ]
            }))
        }
        "ouranos_export_schem" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let name_ov = args.get("name").and_then(|v| v.as_str()).map(|s| s.to_string());
            let ver_ov = match args.get("mc_version").and_then(|v| v.as_str()) {
                Some(s) if !s.trim().is_empty() => Some(McVersion::parse(s)?),
                _ => None,
            };
            let bounds = args.get("bounds").and_then(|v| v.as_array()).and_then(|a| {
                if a.len() == 6 {
                    Some([
                        a[0].as_i64().unwrap_or(0) as i32,
                        a[1].as_i64().unwrap_or(0) as i32,
                        a[2].as_i64().unwrap_or(0) as i32,
                        a[3].as_i64().unwrap_or(0) as i32,
                        a[4].as_i64().unwrap_or(0) as i32,
                        a[5].as_i64().unwrap_or(0) as i32,
                    ])
                } else {
                    None
                }
            });
            let auto_resolve = args.get("auto_resolve").and_then(|v| v.as_bool()).unwrap_or(true);
            if auto_resolve {
                let (_, dirty) = {
                    let mut w = wf.world.write().unwrap();
                    resolve_world(&mut w, bounds, true, true, true)
                };
                if !dirty.is_empty() {
                    broadcast_workflow_dirty(&state, &wf, dirty, "自动校正原版与模组方块连接状态");
                }
            }
            let res = {
                let w = wf.world.read().unwrap();
                export_schem_v3(&w, bounds, &state.exports_dir, name_ov.as_deref(), ver_ov)?
            };
            Ok(text_ok(serde_json::to_value(res).unwrap()))
        }
        "ouranos_export_litematic" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let name_ov = args.get("name").and_then(|v| v.as_str()).map(|s| s.to_string());
            let ver_ov = match args.get("mc_version").and_then(|v| v.as_str()) {
                Some(s) if !s.trim().is_empty() => Some(McVersion::parse(s)?),
                _ => None,
            };
            let bounds = args.get("bounds").and_then(|v| v.as_array()).and_then(|a| {
                if a.len() == 6 {
                    Some([
                        a[0].as_i64().unwrap_or(0) as i32,
                        a[1].as_i64().unwrap_or(0) as i32,
                        a[2].as_i64().unwrap_or(0) as i32,
                        a[3].as_i64().unwrap_or(0) as i32,
                        a[4].as_i64().unwrap_or(0) as i32,
                        a[5].as_i64().unwrap_or(0) as i32,
                    ])
                } else {
                    None
                }
            });
            let auto_resolve = args.get("auto_resolve").and_then(|v| v.as_bool()).unwrap_or(true);
            if auto_resolve {
                let (_, dirty) = {
                    let mut w = wf.world.write().unwrap();
                    resolve_world(&mut w, bounds, true, true, true)
                };
                if !dirty.is_empty() {
                    broadcast_workflow_dirty(&state, &wf, dirty, "自动校正原版与模组方块连接状态");
                }
            }
            let lit_ver_ov = args.get("litematic_version").and_then(|v| v.as_i64()).map(|v| v as i32);
            let res = {
                let w = wf.world.read().unwrap();
                export_litematic_with_version(&w, bounds, &state.exports_dir, name_ov.as_deref(), ver_ov, lit_ver_ov)?
            };
            Ok(text_ok(serde_json::to_value(res).unwrap()))
        }
        "ouranos_export_schematic" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let name_ov = args.get("name").and_then(|v| v.as_str()).map(|s| s.to_string());
            let bounds = args.get("bounds").and_then(|v| v.as_array()).and_then(|a| {
                if a.len() == 6 {
                    Some([
                        a[0].as_i64().unwrap_or(0) as i32,
                        a[1].as_i64().unwrap_or(0) as i32,
                        a[2].as_i64().unwrap_or(0) as i32,
                        a[3].as_i64().unwrap_or(0) as i32,
                        a[4].as_i64().unwrap_or(0) as i32,
                        a[5].as_i64().unwrap_or(0) as i32,
                    ])
                } else {
                    None
                }
            });
            let res = {
                let w = wf.world.read().unwrap();
                export_legacy_schematic(&w, bounds, &state.exports_dir, name_ov.as_deref())?
            };
            Ok(text_ok(serde_json::to_value(res).unwrap()))
        }
        "ouranos_export_world" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let name_ov = args.get("name").and_then(|v| v.as_str()).map(|s| s.to_string());
            let ver_ov = match args.get("mc_version").and_then(|v| v.as_str()) {
                Some(s) if !s.trim().is_empty() => Some(McVersion::parse(s)?),
                _ => None,
            };
            let fmt = args
                .get("format")
                .and_then(|v| v.as_str())
                .unwrap_or("world")
                .trim()
                .to_lowercase();
            let bounds_opt = args.get("bounds").and_then(|v| v.as_array()).and_then(|a| {
                if a.len() == 6 {
                    Some([
                        a[0].as_i64()? as i32, a[1].as_i64()? as i32, a[2].as_i64()? as i32,
                        a[3].as_i64()? as i32, a[4].as_i64()? as i32, a[5].as_i64()? as i32,
                    ])
                } else { None }
            });
            let auto_resolve = args.get("auto_resolve").and_then(|v| v.as_bool()).unwrap_or(true);
            if let Some(sp) = args.get("spawn").and_then(|v| v.as_array()) {
                if sp.len() == 3 {
                    let mut w = wf.world.write().unwrap();
                    w.spawn = [
                        sp[0].as_i64().unwrap_or(0) as i32,
                        sp[1].as_i64().unwrap_or(72) as i32,
                        sp[2].as_i64().unwrap_or(0) as i32,
                    ];
                }
            }
            if auto_resolve {
                let (_, dirty) = {
                    let mut w = wf.world.write().unwrap();
                    resolve_world(&mut w, bounds_opt, true, true, true)
                };
                if !dirty.is_empty() {
                    broadcast_workflow_dirty(&state, &wf, dirty, "自动校正方块状态");
                }
            }
            if fmt == "glb" {
                let center_origin = args.get("center_origin").and_then(|v| v.as_bool()).unwrap_or(true);
                let atlas_bytes = state.mods.read().unwrap().atlas_png_bytes.clone();
                let exp_dir = state.exports_dir.clone();
                let (wc, ename) = {
                    let w = wf.world.read().unwrap();
                    (w.clone_for_studio(false), name_ov.unwrap_or_else(|| w.name.clone()))
                };
                let res = tokio::task::spawn_blocking(move || {
                    crate::export_glb::export_glb(
                        &wc,
                        &exp_dir,
                        &ename,
                        bounds_opt,
                        center_origin,
                        if atlas_bytes.is_empty() { None } else { Some(&atlas_bytes) },
                    )
                })
                .await
                .map_err(|e| format!("GLB export worker error: {}", e))??;
                return Ok(text_ok(json!({
                    "ok": true,
                    "format": "glb",
                    "download_url": format!("/api/download/{}", res.filename),
                    "result": res
                })));
            }
            if fmt == "html" {
                let atlas_bytes = state.mods.read().unwrap().atlas_png_bytes.clone();
                let exp_dir = state.exports_dir.clone();
                let (wc, ename) = {
                    let w = wf.world.read().unwrap();
                    (w.clone_for_studio(false), name_ov.unwrap_or_else(|| w.name.clone()))
                };
                let res = tokio::task::spawn_blocking(move || {
                    crate::export_html::export_showcase_html(
                        &wc,
                        &exp_dir,
                        &ename,
                        bounds_opt,
                        if atlas_bytes.is_empty() { None } else { Some(&atlas_bytes) },
                    )
                })
                .await
                .map_err(|e| format!("HTML showcase export error: {}", e))??;
                return Ok(text_ok(json!({
                    "ok": true,
                    "format": "html",
                    "download_url": format!("/api/download/{}", res.filename),
                    "result": res
                })));
            }
            if fmt == "blueprint_html" {
                let exp_dir = state.exports_dir.clone();
                let (wc, ename) = {
                    let w = wf.world.read().unwrap();
                    (w.clone_for_studio(false), name_ov.clone())
                };
                let res = tokio::task::spawn_blocking(move || {
                    crate::export_blueprint_html::export_blueprint_html(
                        &wc,
                        &exp_dir,
                        ename.as_deref(),
                        bounds_opt,
                    )
                })
                .await
                .map_err(|e| format!("Blueprint HTML export error: {}", e))??;
                return Ok(text_ok(json!({
                    "ok": true,
                    "format": "blueprint_html",
                    "download_url": format!("/api/download/{}", res.filename),
                    "result": res
                })));
            }
            if fmt == "datapack" {
                let bpt = args.get("blocks_per_tick").and_then(|v| v.as_u64()).unwrap_or(128) as usize;
                let order = args.get("order").and_then(|v| v.as_str()).unwrap_or("auto").to_string();
                let sound_fx = args.get("sound_fx").and_then(|v| v.as_bool()).unwrap_or(true);
                let exp_dir = state.exports_dir.clone();
                let (wc, tv, ename) = {
                    let w = wf.world.read().unwrap();
                    let need_hist = order.eq_ignore_ascii_case("auto") || order.eq_ignore_ascii_case("history");
                    (w.clone_for_studio(need_hist), ver_ov.unwrap_or(w.mc_version), name_ov.unwrap_or_else(|| w.name.clone()))
                };
                let res = tokio::task::spawn_blocking(move || {
                    crate::export_datapack::export_build_datapack(&wc, &exp_dir, &ename, tv, bpt, &order, sound_fx, bounds_opt)
                })
                .await
                .map_err(|e| format!("Datapack export worker error: {}", e))??;
                return Ok(text_ok(json!({
                    "ok": true,
                    "format": "datapack",
                    "download_url": format!("/api/download/{}", res.filename),
                    "result": res
                })));
            }
            if fmt == "bom_md" || fmt == "bom_csv" {
                let bom_fmt = if fmt == "bom_csv" { "csv" } else { "md" };
                let w = wf.world.read().unwrap();
                let ename = name_ov.unwrap_or_else(|| w.name.clone());
                let (path, filename, rep) = crate::export_glb::export_bom_file(&w, &state.exports_dir, &ename, bom_fmt, bounds_opt)?;
                return Ok(text_ok(json!({
                    "ok": true,
                    "format": fmt,
                    "path": path,
                    "filename": filename,
                    "download_url": format!("/api/download/{}", filename),
                    "summary": {
                        "total_blocks": rep.total_blocks,
                        "total_items": rep.total_items,
                        "unique_materials": rep.unique_materials,
                        "total_stacks": rep.total_stacks,
                        "total_shulker_boxes": rep.total_shulker_boxes
                    }
                })));
            }
            if let Some(patch_dir_s) = args.get("patch_world_dir").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty()) {
                let create_backup = args.get("backup").and_then(|v| v.as_bool()).unwrap_or(true);
                let res = {
                    let w = wf.world.read().unwrap();
                    patch_world_mc_inplace(&w, Path::new(patch_dir_s), ver_ov, create_backup)
                        .map_err(|e| format!("In-place patch failed: {}", e))?
                };
                return Ok(text_ok(serde_json::to_value(res).unwrap()));
            }
            let res = {
                let w = wf.world.read().unwrap();
                export_world_mc12111(&w, &state.exports_dir, &state.assets_dir, name_ov.as_deref(), ver_ov)
                    .map_err(|e| format!("Export failed: {}", e))?
            };
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({
                    "type": "export_ready",
                    "world_id": wf.id,
                    "export": res,
                    "download_url": format!("/api/download/{}", res.zip_filename)
                })
                .to_string(),
            ));
            Ok(text_ok(serde_json::to_value(res).unwrap()))
        }
        "ouranos_import_mod" => {
            let action = args
                .get("action")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_lowercase())
                .unwrap_or_else(|| {
                    if args.get("blocks").is_some()
                        || args.get("textures").is_some()
                        || args.get("block").is_some()
                        || args.get("texture_stem").is_some()
                    {
                        "paint_resource_pack".to_string()
                    } else {
                        "import_mod".to_string()
                    }
                });

            match action.as_str() {
                "list_resource_packs" => {
                    let list_v = state.mods.read().unwrap().list_resource_packs();
                    return Ok(text_ok(json!({
                        "ok": true,
                        "action": "list_resource_packs",
                        "strict_opt_in_policy": "NEVER paint custom resource pack textures unless the user explicitly permits or asks for AI-painted resource pack blocks!",
                        "data": list_v,
                    })));
                }
                "activate_resource_pack" => {
                    let fname = args
                        .get("filename")
                        .or_else(|| args.get("pack_name"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let mods_arc = state.mods.clone();
                    let info_opt = tokio::task::spawn_blocking(move || {
                        let mut reg = mods_arc.write().unwrap();
                        reg.activate_saved_resource_pack(&fname)
                    })
                    .await
                    .map_err(|e| format!("Resource pack worker error: {}", e))??;
                    let (grid_cols, atlas_version) = state.workflows.sync_all_worlds_with_mods();
                    let list_v = state.mods.read().unwrap().list_resource_packs();
                    return Ok(text_ok(json!({
                        "ok": true,
                        "action": "activate_resource_pack",
                        "resource_pack": info_opt,
                        "atlas_grid_cols": grid_cols,
                        "atlas_version": atlas_version,
                        "data": list_v,
                    })));
                }
                "delete_resource_pack" => {
                    let fname = args
                        .get("filename")
                        .or_else(|| args.get("pack_name"))
                        .and_then(|v| v.as_str())
                        .ok_or("delete_resource_pack requires `filename`")?
                        .to_string();
                    let mods_arc = state.mods.clone();
                    let removed = tokio::task::spawn_blocking(move || {
                        let mut reg = mods_arc.write().unwrap();
                        reg.delete_saved_resource_pack(&fname)
                    })
                    .await
                    .map_err(|e| format!("Resource pack worker error: {}", e))??;
                    let (grid_cols, atlas_version) = state.workflows.sync_all_worlds_with_mods();
                    let list_v = state.mods.read().unwrap().list_resource_packs();
                    return Ok(text_ok(json!({
                        "ok": true,
                        "action": "delete_resource_pack",
                        "removed": removed,
                        "atlas_grid_cols": grid_cols,
                        "atlas_version": atlas_version,
                        "data": list_v,
                    })));
                }
                "paint_resource_pack" => {
                    let wf = state.workflows.get_or_create(arg_world, None);
                    let mc_ver = args
                        .get("mc_version")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| wf.world.read().unwrap().mc_version.as_str().to_string());
                    let mods_arc = state.mods.clone();
                    let args_cloned = args.clone();
                    let (info, report, saved_path) = tokio::task::spawn_blocking(move || {
                        let mut reg = mods_arc.write().unwrap();
                        reg.paint_ai_resource_pack(&args_cloned, &mc_ver)
                    })
                    .await
                    .map_err(|e| format!("AI resource pack paint worker error: {}", e))??;
                    let (grid_cols, atlas_version) = state.workflows.sync_all_worlds_with_mods();

                    let rep = json!({
                        "ok": true,
                        "action": "paint_resource_pack",
                        "strict_opt_in_policy": "ONLY use AI-painted resource pack textures when explicitly permitted/requested by the user!",
                        "resource_pack": info,
                        "paint_report": report,
                        "saved_path": saved_path,
                        "download_url": format!("/api/resource_pack/download/{}", report.pack_filename),
                        "atlas_grid_cols": grid_cols,
                        "atlas_version": atlas_version,
                        "tip": "Hot-reloaded live across Artismix WebGL2, GPU Render Studio, and GLB/HTML! Drop the saved `.zip` into `.minecraft/resourcepacks/` to see the exact same AI-painted textures in Minecraft Java Edition. Call `ouranos_import_mod(action='activate_resource_pack', filename='')` anytime to restore pure vanilla 16×."
                    });

                    let want_preview = args.get("preview").and_then(|v| v.as_bool()).unwrap_or(false);
                    if want_preview && !report.painted_blocks.is_empty() {
                        let preview_specs: Vec<(String, String)> = report
                            .painted_blocks
                            .iter()
                            .take(16)
                            .map(|pb| {
                                let clean = pb.block.trim().to_string();
                                (clean.clone(), clean)
                            })
                            .collect();
                        let sheet_png = {
                            let w = wf.world.read().unwrap();
                            let items = crate::raycast::render_block_states_preview(
                                &w,
                                &preview_specs,
                                192,
                                45.0,
                                32.0,
                                None,
                                true,
                            );
                            crate::raycast::compose_block_states_contact_sheet(&items, 45.0, 32.0, true)
                        };
                        let b64 = base64::engine::general_purpose::STANDARD.encode(&sheet_png);
                        return Ok(json!({
                            "content": [
                                { "type": "image", "data": b64, "mimeType": "image/png" },
                                { "type": "text", "text": serde_json::to_string_pretty(&rep).unwrap_or_default() }
                            ]
                        }));
                    }
                    return Ok(text_ok(rep));
                }
                _ => {}
            }

            let path_s = args
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or("Missing required 'path' (or pass action='paint_resource_pack'|'list_resource_packs'|'activate_resource_pack'|'delete_resource_pack')")?
                .to_string();
            let mods_arc = state.mods.clone();
            let reports = tokio::task::spawn_blocking(move || {
                let mut reg = mods_arc.write().unwrap();
                reg.import_from_local_path(&path_s)
            })
            .await
            .map_err(|e| format!("Mod import worker error: {}", e))??;
            let (grid_cols, atlas_version) = state.workflows.sync_all_worlds_with_mods();
            let (total_mods, total_mod_blocks) = {
                let m = state.mods.read().unwrap();
                (m.mods.len(), m.blocks.len())
            };
            Ok(text_ok(json!({
                "ok": true,
                "imported": reports,
                "total_mods": total_mods,
                "total_mod_blocks": total_mod_blocks,
                "atlas_grid_cols": grid_cols,
                "atlas_version": atlas_version,
                "tip": "Use `ouranos_list_mod_blocks` to search exact modded block IDs & valid blockstate properties, then visually inspect 1..32 candidate blocks BEFORE placing them via `ouranos_capture_camera(preset='render_block_states', states=[...])`!"
            })))
        }
        "ouranos_list_mods" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let cur_ver = wf.world.read().unwrap().mc_version.as_str().to_string();
            let m = state.mods.read().unwrap();
            let mods_view: Vec<Value> = m
                .mods
                .iter()
                .map(|md| {
                    let compat = md.compatible_mc_versions.is_empty()
                        || md.compatible_mc_versions.iter().any(|v| v == &cur_ver);
                    json!({
                        "mod_id": md.mod_id,
                        "name": md.name,
                        "version": md.version,
                        "loader": md.loader,
                        "loaders": md.loaders,
                        "mc_version_range": md.mc_version_range,
                        "compatible_mc_versions": md.compatible_mc_versions,
                        "matches_world_version": compat,
                        "namespaces": md.namespaces,
                        "block_count": md.block_count,
                        "texture_count": md.texture_count,
                        "filename": md.filename,
                    })
                })
                .collect();
            Ok(text_ok(json!({
                "ok": true,
                "world_mc_version": cur_ver,
                "supported_mc_versions": ["1.20.1", "1.21.1", "1.21.11", "26.3"],
                "supported_loaders": ["neoforge", "fabric", "forge"],
                "total_mods": m.mods.len(),
                "total_mod_blocks": m.blocks.len(),
                "atlas_grid_cols": m.grid_cols,
                "atlas_px": m.atlas_px,
                "atlas_version": m.atlas_version,
                "mods_dir": m.mods_dir.to_string_lossy(),
                "mods": mods_view,
            })))
        }
        "ouranos_list_mod_blocks" => {
            let ns = args.get("namespace").and_then(|v| v.as_str());
            let q = args.get("query").and_then(|v| v.as_str());
            let sh = args.get("shape").and_then(|v| v.as_str());
            let col = args.get("color").and_then(|v| v.as_str());
            let lim = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(40) as usize;
            let off = args.get("offset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;

            let scope_arg = args.get("scope").and_then(|v| v.as_str());
            let tree_path = args.get("tree_path").and_then(|v| v.as_str());
            let role = args.get("role").and_then(|v| v.as_str());
            let scale = args.get("scale").and_then(|v| v.as_str());
            let exposed_face = args.get("exposed_face").and_then(|v| v.as_str());
            let non_full_only = args.get("non_full_only").and_then(|v| v.as_bool()).unwrap_or(false);
            let exclude_gravity = args.get("exclude_gravity").and_then(|v| v.as_bool()).unwrap_or(false);
            let emissive_only = args.get("emissive_only").and_then(|v| v.as_bool()).unwrap_or(false);
            let transparent_only = args.get("transparent_only").and_then(|v| v.as_bool()).unwrap_or(false);
            let sem_q = args.get("semantic_query").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
            let use_emb = args.get("use_embedding").and_then(|v| v.as_bool()).unwrap_or(false);

            let use_tree_engine = scope_arg.is_some()
                || tree_path.is_some()
                || role.is_some()
                || scale.is_some()
                || exposed_face.is_some()
                || non_full_only
                || exclude_gravity
                || emissive_only
                || transparent_only
                || sem_q.is_some()
                || use_emb
                || matches!(ns.map(|s| s.trim().to_lowercase()).as_deref(), Some("minecraft") | Some("all"));

            let m = state.mods.read().unwrap();
            if use_tree_engine {
                let eff_mc_ver: Option<McVersion> = match args.get("mc_version").and_then(|v| v.as_str()) {
                    Some(raw) => McVersion::parse(raw).ok(),
                    None => {
                        let wf = state.workflows.get_or_create(arg_world, None);
                        Some(wf.world.read().unwrap().mc_version)
                    }
                };
                let lib_dir = state.library.read().unwrap().library_dir.clone();
                let aff = crate::affordance::get_or_build_index(&*m, &state.assets_dir, &lib_dir);
                let eff_scope = scope_arg
                    .map(|s| s.trim().to_lowercase())
                    .unwrap_or_else(|| {
                        if matches!(ns.map(|s| s.trim().to_lowercase()).as_deref(), Some("minecraft")) {
                            "vanilla".to_string()
                        } else {
                            "all".to_string()
                        }
                    });
                if let Some(emb_q) = sem_q.or_else(|| if use_emb { q } else { None }) {
                    let mut res = crate::vector_search::semantic_search_affordances(
                        &aff,
                        emb_q,
                        &eff_scope,
                        tree_path,
                        scale,
                        exposed_face,
                        non_full_only,
                        exclude_gravity,
                        emissive_only,
                        transparent_only,
                        lim,
                        &state.assets_dir,
                        &lib_dir,
                        eff_mc_ver,
                    );
                    if let Some(arr) = res["blocks"].as_array() {
                        let sample_refs: Vec<&crate::affordance::AffordanceEntry> = arr
                            .iter()
                            .filter_map(|b| b["id"].as_str())
                            .filter_map(|bid| aff.entries.iter().find(|e| e.id == bid))
                            .collect();
                        if sample_refs.len() >= 2 {
                            res["family_cluster_summary"] = crate::affordance::build_family_cluster_summary(&sample_refs);
                        }
                    }
                    return Ok(text_ok(res));
                }
                let aq = crate::affordance::AffordanceQuery {
                    scope: eff_scope.clone(),
                    namespace: ns.map(|s| s.to_string()),
                    tree_path: tree_path.map(|s| s.to_string()),
                    depth: args.get("depth").and_then(|v| v.as_u64()).unwrap_or(2) as usize,
                    query: q.map(|s| s.to_string()),
                    role: role.map(|s| s.to_string()),
                    shape: sh.map(|s| s.to_string()),
                    color: col.map(|s| s.to_string()),
                    scale: scale.map(|s| s.to_string()),
                    exposed_face: exposed_face.map(|s| s.to_string()),
                    non_full_only,
                    exclude_gravity,
                    emissive_only,
                    transparent_only,
                    mc_version: eff_mc_ver,
                    limit: args.get("limit").and_then(|v| v.as_u64()).unwrap_or(0) as usize,
                    offset: off,
                };
                let mut res = crate::affordance::query_affordance_tree(&aff, &aq);
                if res["total_matched"].as_u64().unwrap_or(0) == 0 {
                    if let Some(q_str) = q.map(|s| s.trim()).filter(|s| !s.is_empty()) {
                        let mut vres = crate::vector_search::semantic_search_affordances(
                            &aff,
                            q_str,
                            &eff_scope,
                            tree_path,
                            scale,
                            exposed_face,
                            non_full_only,
                            exclude_gravity,
                            emissive_only,
                            transparent_only,
                            lim,
                            &state.assets_dir,
                            &lib_dir,
                            eff_mc_ver,
                        );
                        if vres["total_matched"].as_u64().unwrap_or(0) == 0 {
                            vres = crate::vector_search::semantic_search_affordances(
                                &aff,
                                q_str,
                                &eff_scope,
                                None,
                                None,
                                None,
                                non_full_only,
                                exclude_gravity,
                                emissive_only,
                                transparent_only,
                                lim,
                                &state.assets_dir,
                                &lib_dir,
                                eff_mc_ver,
                            );
                        }
                        if vres["total_matched"].as_u64().unwrap_or(0) > 0 {
                            res = vres;
                        }
                    }
                }
                Ok(text_ok(res))
            } else {
                let res = m.search_blocks(ns, q, sh, col, lim, off);
                Ok(text_ok(res))
            }
        }
        "ouranos_spawn_display_entities" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let raw_list: Vec<&Value> = if let Some(arr) = args.get("entries").and_then(|v| v.as_array()) {
                arr.iter().take(500).collect()
            } else {
                vec![args]
            };
            if raw_list.is_empty() {
                return Err("entries must contain at least one Display Entity spec".into());
            }
            let (spawned, all_displays, info) = {
                let mut w = wf.world.write().unwrap();
                let mut added: Vec<crate::world::DisplayEntity> = Vec::with_capacity(raw_list.len());
                let base_ts = now_unix() % 100000;
                for (i, item) in raw_list.iter().enumerate() {
                    let kind_raw = item
                        .get("kind")
                        .and_then(|v| v.as_str())
                        .unwrap_or("block_display")
                        .trim()
                        .to_lowercase();
                    let kind = match kind_raw.as_str() {
                        "text_display" | "text" => "text_display".to_string(),
                        "item_display" | "item" => "item_display".to_string(),
                        _ => "block_display".to_string(),
                    };
                    let pos = if let Some(pa) = item.get("pos").and_then(|v| v.as_array()) {
                        if pa.len() >= 3 {
                            [
                                pa[0].as_f64().unwrap_or(0.0),
                                pa[1].as_f64().unwrap_or(65.0),
                                pa[2].as_f64().unwrap_or(0.0),
                            ]
                        } else {
                            return Err(format!("Entry #{}: pos must be [x, y, z]", i));
                        }
                    } else if item.get("x").is_some() && item.get("z").is_some() {
                        [
                            item["x"].as_f64().unwrap_or(0.0),
                            item.get("y").and_then(|v| v.as_f64()).unwrap_or(65.0),
                            item["z"].as_f64().unwrap_or(0.0),
                        ]
                    } else {
                        return Err(format!("Entry #{}: missing required `pos: [x,y,z]`", i));
                    };
                    let parse_vec3 = |k: &str, def: [f32; 3]| -> [f32; 3] {
                        item.get(k)
                            .and_then(|v| v.as_array())
                            .filter(|a| a.len() >= 3)
                            .map(|a| [
                                a[0].as_f64().unwrap_or(def[0] as f64) as f32,
                                a[1].as_f64().unwrap_or(def[1] as f64) as f32,
                                a[2].as_f64().unwrap_or(def[2] as f64) as f32,
                            ])
                            .unwrap_or(def)
                    };
                    let scale = parse_vec3("scale", [1.0, 1.0, 1.0]);
                    let scale = [
                        scale[0].clamp(0.02, 64.0),
                        scale[1].clamp(0.02, 64.0),
                        scale[2].clamp(0.02, 64.0),
                    ];
                    let translation = parse_vec3("translation", [0.0, 0.0, 0.0]);
                    let yaw = item.get("yaw").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                    let pitch = item.get("pitch").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                    let roll = item.get("roll").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;

                    let block_spec = if kind == "block_display" {
                        let raw_b = item
                            .get("block")
                            .or_else(|| item.get("block_spec"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("minecraft:gold_block");
                        let (norm, _) = w.palette.normalize_spec(raw_b);
                        // Ensure block is registered in world palette so raycast & Artismix can look up its exact tile!
                        let _ = w.palette.get_or_insert(&norm);
                        norm
                    } else {
                        String::new()
                    };
                    let item_id = if kind == "item_display" {
                        let raw_i = item
                            .get("item")
                            .or_else(|| item.get("item_id"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("minecraft:nether_star")
                            .trim();
                        if raw_i.contains(':') {
                            raw_i.to_string()
                        } else {
                            format!("minecraft:{}", raw_i)
                        }
                    } else {
                        String::new()
                    };
                    let text = item
                        .get("text")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let text_color = item
                        .get("text_color")
                        .and_then(|v| v.as_str())
                        .unwrap_or("white")
                        .to_string();
                    let bold = item.get("bold").and_then(|v| v.as_bool()).unwrap_or(false);
                    let background = item
                        .get("background")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(0x40000000) as i32;
                    let billboard = match item
                        .get("billboard")
                        .and_then(|v| v.as_str())
                        .unwrap_or(if kind == "text_display" { "center" } else { "fixed" })
                        .to_lowercase()
                        .as_str()
                    {
                        "vertical" => "vertical",
                        "horizontal" => "horizontal",
                        "center" => "center",
                        _ => "fixed",
                    }
                    .to_string();
                    let bright = item.get("bright").and_then(|v| v.as_bool()).unwrap_or(true);
                    let view_range = item
                        .get("view_range")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(2.5)
                        .clamp(0.1, 64.0) as f32;
                    let glow_color = item.get("glow_color").and_then(|v| v.as_i64()).map(|n| n as i32);
                    let tag = item
                        .get("tag")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    let id = item
                        .get("id")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.trim().is_empty())
                        .map(|s| s.trim().to_string())
                        .unwrap_or_else(|| format!("de-{}-{}", base_ts, w.display_entities.len() + 1));

                    let de = crate::world::DisplayEntity {
                        id,
                        kind,
                        pos,
                        scale,
                        yaw,
                        pitch,
                        roll,
                        translation,
                        block_spec,
                        item_id,
                        text,
                        text_color,
                        bold,
                        background,
                        billboard,
                        bright,
                        view_range,
                        glow_color,
                        tag,
                    };
                    if added.is_empty() {
                        w.begin_tx("spawn_display_entities", false);
                    }
                    w.push_display_entity(de.clone());
                    added.push(de);
                }
                if !added.is_empty() {
                    w.commit_tx();
                }
                (added, w.display_entities.clone(), w.info())
            };
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({
                    "type": "display_entities_updated",
                    "world_id": wf.id,
                    "display_entities": all_displays,
                    "info": info,
                    "activity": format!("放置 {} 个展示实体 (Display Entities)", spawned.len())
                })
                .to_string(),
            ));
            Ok(text_ok(json!({
                "ok": true,
                "world_id": wf.id,
                "spawned_count": spawned.len(),
                "total_display_entities": all_displays.len(),
                "spawned_ids": spawned.iter().map(|d| d.id.clone()).collect::<Vec<_>>(),
            })))
        }
        "ouranos_list_display_entities" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let tag_f = args.get("tag").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
            let w = wf.world.read().unwrap();
            let list: Vec<&crate::world::DisplayEntity> = w
                .display_entities
                .iter()
                .filter(|d| tag_f.map_or(true, |t| d.tag == t))
                .collect();
            Ok(text_ok(json!({
                "ok": true,
                "world_id": wf.id,
                "count": list.len(),
                "total": w.display_entities.len(),
                "display_entities": list,
            })))
        }
        "ouranos_clear_display_entities" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let id_f = args.get("id").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
            let tag_f = args.get("tag").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
            let all_flag = args.get("all").and_then(|v| v.as_bool()).unwrap_or(false);
            let bounds_f = args.get("bounds").and_then(|v| v.as_array()).and_then(|a| {
                if a.len() == 6 {
                    let x0 = a[0].as_f64().unwrap_or(0.0);
                    let y0 = a[1].as_f64().unwrap_or(0.0);
                    let z0 = a[2].as_f64().unwrap_or(0.0);
                    let x1 = a[3].as_f64().unwrap_or(0.0);
                    let y1 = a[4].as_f64().unwrap_or(0.0);
                    let z1 = a[5].as_f64().unwrap_or(0.0);
                    Some([x0.min(x1), y0.min(y1), z0.min(z1), x0.max(x1), y0.max(y1), z0.max(z1)])
                } else {
                    None
                }
            });
            let (removed, remaining, info) = {
                let mut w = wf.world.write().unwrap();
                w.begin_tx("clear_display_entities", false);
                let rem = if all_flag {
                    w.clear_display_entities()
                } else {
                    w.retain_display_entities(|d| {
                        if let Some(tid) = id_f {
                            if d.id == tid { return false; }
                        }
                        if let Some(tg) = tag_f {
                            if d.tag == tg { return false; }
                        }
                        if let Some(b) = bounds_f {
                            if d.pos[0] >= b[0] && d.pos[0] <= b[3]
                                && d.pos[1] >= b[1] && d.pos[1] <= b[4]
                                && d.pos[2] >= b[2] && d.pos[2] <= b[5]
                            {
                                return false;
                            }
                        }
                        true
                    })
                };
                w.commit_tx();
                (rem, w.display_entities.clone(), w.info())
            };
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({
                    "type": "display_entities_updated",
                    "world_id": wf.id,
                    "display_entities": remaining,
                    "info": info,
                    "activity": format!("清除 {} 个展示实体", removed)
                })
                .to_string(),
            ));
            Ok(text_ok(json!({
                "ok": true,
                "world_id": wf.id,
                "removed": removed,
                "remaining": remaining.len(),
            })))
        }
        _ => Err(suggest_similar_tools(tool)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mcp_protocol_negotiation_and_manifest_neutrality() {
        assert_eq!(negotiate_protocol_version(Some("2024-11-05")), "2024-11-05");
        assert_eq!(negotiate_protocol_version(Some("2025-03-26")), "2025-03-26");
        assert_eq!(negotiate_protocol_version(Some("2025-06-18")), "2025-06-18");
        assert_eq!(negotiate_protocol_version(Some("2025-11-25")), "2025-11-25");
        assert_eq!(negotiate_protocol_version(Some("9999-01-01")), "2025-03-26");
        assert_eq!(negotiate_protocol_version(None), "2025-03-26");

        let tools = tools_manifest();
        let arr = tools.as_array().unwrap();
        assert_eq!(arr.len(), 49, "Exact 49 MCP tools invariant must hold");
        let serialized = tools.to_string().to_lowercase();
        assert!(!serialized.contains("antigravity"), "Tool manifest should stay client-neutral");
    }

    #[test]
    fn test_mcp_batch_and_standard_probe_methods() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let assets = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
            let tmp = std::env::temp_dir().join("ouranos_test_mcp_universal");
            let _ = std::fs::remove_dir_all(&tmp);
            let mods = Arc::new(std::sync::RwLock::new(crate::mods::ModRegistry::init(
                assets.clone(),
                tmp.join("mods"),
            )));
            let lib = Arc::new(std::sync::RwLock::new(crate::library::AssetLibrary::init(
                tmp.join("library"),
                assets.clone(),
                None,
            )));
            let wf = crate::projects::WorkflowManager::init(assets.clone(), tmp.join("projects"), mods.clone());
            let st = Arc::new(AppState {
                workflows: wf,
                mods,
                library: lib,
                prompt_perturb: Arc::new(std::sync::RwLock::new(crate::micro_details::PromptPerturbConfig::default())),
                user_config: Arc::new(std::sync::RwLock::new(crate::server::OuranosUserConfig::default())),
                config_path: tmp.join("ouranos_config.json"),
                sse_sessions: Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())),
                studio_jobs: Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())),
                assets_dir: assets,
                exports_dir: tmp.join("exports"),
                web_dir: tmp.join("web"),
                port: 7860,
                tcp_port: 0,
                allow_remote: false,
                auth_token: None,
            });

            // 1. Batch JSON-RPC containing notification + initialize (2024-11-05) + resources/list + prompts/list + ping
            let batch = json!([
                { "jsonrpc": "2.0", "method": "notifications/initialized" },
                { "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } },
                { "jsonrpc": "2.0", "id": 2, "method": "resources/list" },
                { "jsonrpc": "2.0", "id": 3, "method": "prompts/list" },
                { "jsonrpc": "2.0", "id": 4, "method": "resources/templates/list" },
                { "jsonrpc": "2.0", "id": 5, "method": "logging/setLevel", "params": { "level": "info" } },
                { "jsonrpc": "2.0", "id": 6, "method": "ping" }
            ]);
            let resp = handle_mcp_payload(st.clone(), batch, None).await.unwrap();
            let arr = resp.as_array().unwrap();
            assert_eq!(arr.len(), 6, "Notification must produce no response; 6 requests produce 6 responses");
            assert_eq!(arr[0]["result"]["protocolVersion"], "2024-11-05");
            assert_eq!(arr[1]["result"]["resources"], json!([]));
            assert_eq!(arr[2]["result"]["prompts"], json!([]));
            assert_eq!(arr[3]["result"]["resourceTemplates"], json!([]));
            assert!(arr[4].get("error").is_none());
            assert_eq!(arr[5]["result"], json!({}));

            // 2. Notification-only batch returns None (HTTP 202 Accepted)
            let notif_only = json!([
                { "jsonrpc": "2.0", "method": "notifications/initialized" },
                { "jsonrpc": "2.0", "method": "notifications/cancelled" }
            ]);
            assert!(handle_mcp_payload(st.clone(), notif_only, None).await.is_none());

            // 3. Live HTTP Streamable (/mcp) + Legacy SSE (/sse + /messages) transport roundtrip on ephemeral port 0!
            let app = crate::server::build_router(st.clone());
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let srv = tokio::spawn(async move {
                let _ = axum::serve(listener, app).await;
            });

            use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
            // 3a. GET /mcp discovery JSON
            {
                let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
                s.write_all(format!("GET /mcp HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n", port).as_bytes()).await.unwrap();
                let mut raw = Vec::new();
                s.read_to_end(&mut raw).await.unwrap();
                let txt = String::from_utf8_lossy(&raw);
                assert!(txt.contains("200 OK"), "GET /mcp discovery should return 200 OK, got: {}", txt);
                assert!(txt.contains("legacy_sse") && txt.contains("streamable_http"));
            }
            // 3b. POST /mcp initialize emits Mcp-Session-Id & MCP-Protocol-Version headers!
            {
                let body = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#;
                let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
                let req = format!(
                    "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nAccept: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    port, body.len(), body
                );
                s.write_all(req.as_bytes()).await.unwrap();
                let mut raw = Vec::new();
                s.read_to_end(&mut raw).await.unwrap();
                let txt = String::from_utf8_lossy(&raw);
                assert!(txt.contains("200 OK"));
                assert!(txt.to_lowercase().contains("mcp-session-id: ouranos-"), "Missing Mcp-Session-Id header: {}", txt);
                assert!(txt.to_lowercase().contains("mcp-protocol-version: 2025-06-18"), "Missing negotiated protocol header: {}", txt);
            }
            // 3c. Legacy SSE GET /sse -> receives `endpoint` -> POST /messages?sessionId=... -> receives `message` on SSE!
            {
                let sse_stream = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
                let (r_half, mut w_half) = sse_stream.into_split();
                w_half.write_all(format!("GET /sse HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAccept: text/event-stream\r\n\r\n", port).as_bytes()).await.unwrap();
                let mut br = BufReader::new(r_half);
                let mut endpoint_path = String::new();
                for _ in 0..30 {
                    let mut ln = String::new();
                    tokio::time::timeout(std::time::Duration::from_secs(3), br.read_line(&mut ln)).await.unwrap().unwrap();
                    if let Some(d) = ln.trim().strip_prefix("data:") {
                        let ep = d.trim();
                        if ep.starts_with("/messages?sessionId=") {
                            endpoint_path = ep.to_string();
                            break;
                        }
                    }
                }
                assert!(!endpoint_path.is_empty(), "GET /sse must emit endpoint event!");

                // POST ping to legacy /messages?sessionId=...
                let body = r#"{"jsonrpc":"2.0","id":77,"method":"ping"}"#;
                let mut post_s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
                let req = format!(
                    "POST {} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    endpoint_path, port, body.len(), body
                );
                post_s.write_all(req.as_bytes()).await.unwrap();
                let mut post_resp = Vec::new();
                post_s.read_to_end(&mut post_resp).await.unwrap();
                let post_txt = String::from_utf8_lossy(&post_resp);
                assert!(post_txt.contains("202 Accepted"), "POST /messages should return 202 Accepted, got: {}", post_txt);

                // Verify JSON-RPC response arrives on the SSE stream!
                let mut got_ping = false;
                for _ in 0..20 {
                    let mut ln = String::new();
                    tokio::time::timeout(std::time::Duration::from_secs(3), br.read_line(&mut ln)).await.unwrap().unwrap();
                    if ln.contains("\"id\":77") {
                        got_ping = true;
                        break;
                    }
                }
                assert!(got_ping, "Legacy SSE stream did not receive JSON-RPC response for id=77!");
            }

            srv.abort();
            let _ = std::fs::remove_dir_all(&tmp);
        });
    }

    #[test]
    fn test_v114_self_healing_error_hints_and_capture_dedup() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let assets = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
            let tmp = std::env::temp_dir().join("ouranos_test_v114_dx_upgrades");
            let _ = std::fs::remove_dir_all(&tmp);
            let mods = Arc::new(std::sync::RwLock::new(crate::mods::ModRegistry::init(
                assets.clone(),
                tmp.join("mods"),
            )));
            let lib = Arc::new(std::sync::RwLock::new(crate::library::AssetLibrary::init(
                tmp.join("library"),
                assets.clone(),
                None,
            )));
            let wf = crate::projects::WorkflowManager::init(assets.clone(), tmp.join("projects"), mods.clone());
            let st = Arc::new(AppState {
                workflows: wf,
                mods,
                library: lib,
                prompt_perturb: Arc::new(std::sync::RwLock::new(crate::micro_details::PromptPerturbConfig::default())),
                user_config: Arc::new(std::sync::RwLock::new(crate::server::OuranosUserConfig::default())),
                config_path: tmp.join("ouranos_config.json"),
                sse_sessions: Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())),
                studio_jobs: Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())),
                assets_dir: assets,
                exports_dir: tmp.join("exports"),
                web_dir: tmp.join("web"),
                port: 7860,
                tcp_port: 0,
                allow_remote: false,
                auth_token: None,
            });

            // 1. Unknown tool -> actionable suggestion
            let e_unk = execute_tool(st.clone(), "fill_box", &json!({}), None).await.unwrap_err();
            assert!(e_unk.contains("ouranos_fill_box"), "Should suggest ouranos_fill_box: {}", e_unk);
            let e_tree = execute_tool(st.clone(), "build_tree", &json!({}), None).await.unwrap_err();
            assert!(e_tree.contains("ouranos_build_structure") && e_tree.contains("tree"), "Got: {}", e_tree);

            // 2. Hallucinated fill_box min/max -> caught with copy-pasteable Example (instead of silent 1x1 at origin!)
            let e_box = execute_tool(
                st.clone(),
                "ouranos_fill_box",
                &json!({ "world_id": "dx_test", "min": [0, 64, 0], "max": [4, 68, 4], "material": "oak_planks" }),
                None,
            )
            .await
            .unwrap_err();
            assert!(e_box.contains("x0") && e_box.contains("Example:"), "Got: {}", e_box);

            // 3. Valid fill_box succeeds normally
            let ok_box = execute_tool(
                st.clone(),
                "ouranos_fill_box",
                &json!({ "world_id": "dx_test", "x0": -3, "y0": 64, "z0": -3, "x1": 3, "y1": 68, "z1": 3, "block": "stone_bricks" }),
                None,
            )
            .await
            .unwrap();
            assert!(ok_box["content"][0]["text"].as_str().unwrap().contains("\"ok\": true"));

            // 4. First capture returns real PNG; immediate identical repeat returns deduplicated JSON!
            let c1 = execute_tool(
                st.clone(),
                "ouranos_capture_camera",
                &json!({ "world_id": "dx_test", "preset": "auto", "width": 160, "height": 120 }),
                None,
            )
            .await
            .unwrap();
            assert_eq!(c1["content"][0]["type"], "image", "First capture must render real PNG");

            let c2 = execute_tool(
                st.clone(),
                "ouranos_capture_camera",
                &json!({ "world_id": "dx_test", "width": 120 + 40, "height": 120, "preset": "auto", "label": "second_try" }),
                None,
            )
            .await
            .unwrap();
            assert_eq!(c2["content"][0]["type"], "text", "Unchanged identical capture must deduplicate");
            assert!(c2["content"][0]["text"].as_str().unwrap().contains("\"deduplicated\": true"));

            // 5. force_render=true bypasses deduplication
            let c3 = execute_tool(
                st.clone(),
                "ouranos_capture_camera",
                &json!({ "world_id": "dx_test", "preset": "auto", "width": 160, "height": 120, "force_render": true }),
                None,
            )
            .await
            .unwrap();
            assert_eq!(c3["content"][0]["type"], "image", "force_render=true must return fresh PNG");

            // 6. Editing 1 block bumps world.revision -> automatically invalidates dedup cache!
            let _ = execute_tool(
                st.clone(),
                "ouranos_set_blocks",
                &json!({ "world_id": "dx_test", "blocks": [{ "x": 0, "y": 69, "z": 0, "block": "lantern" }] }),
                None,
            )
            .await
            .unwrap();
            let c4 = execute_tool(
                st.clone(),
                "ouranos_capture_camera",
                &json!({ "world_id": "dx_test", "preset": "auto", "width": 160, "height": 120 }),
                None,
            )
            .await
            .unwrap();
            assert_eq!(c4["content"][0]["type"], "image", "World edit must auto-invalidate render dedup cache");

            let _ = std::fs::remove_dir_all(&tmp);
        });
    }

    #[test]
    fn test_v120_weak_profile_isolated_from_full_and_gates_export() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let assets = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
            let tmp = std::env::temp_dir().join("ouranos_test_v120_weak_profile");
            let _ = std::fs::remove_dir_all(&tmp);
            let mods = Arc::new(std::sync::RwLock::new(crate::mods::ModRegistry::init(
                assets.clone(),
                tmp.join("mods"),
            )));
            let lib = Arc::new(std::sync::RwLock::new(crate::library::AssetLibrary::init(
                tmp.join("library"),
                assets.clone(),
                None,
            )));
            let wf = crate::projects::WorkflowManager::init(assets.clone(), tmp.join("projects"), mods.clone());
            let st = Arc::new(AppState {
                workflows: wf,
                mods,
                library: lib,
                prompt_perturb: Arc::new(std::sync::RwLock::new(crate::micro_details::PromptPerturbConfig::default())),
                user_config: Arc::new(std::sync::RwLock::new(crate::server::OuranosUserConfig::default())),
                config_path: tmp.join("ouranos_config.json"),
                sse_sessions: Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())),
                studio_jobs: Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())),
                assets_dir: assets,
                exports_dir: tmp.join("exports"),
                web_dir: tmp.join("web"),
                port: 7860,
                tcp_port: 0,
                allow_remote: false,
                auth_token: None,
            });

            // 1. Flagship Full profile still returns exact 49 tools & zero _weak_coach!
            let full_list = handle_mcp_payload_with_profile(
                st.clone(),
                json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} }),
                None,
                crate::weak_mode::McpProfile::Full,
            )
            .await
            .unwrap();
            assert_eq!(full_list["result"]["tools"].as_array().unwrap().len(), 49);

            // 2. Weak profile returns 13 ultra-compact tools (<12.5 KB)
            let weak_list = handle_mcp_payload_with_profile(
                st.clone(),
                json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} }),
                None,
                crate::weak_mode::McpProfile::Weak,
            )
            .await
            .unwrap();
            assert_eq!(weak_list["result"]["tools"].as_array().unwrap().len(), 13);
            assert!(serde_json::to_string(&weak_list).unwrap().len() < 12_500);

            // 3. In Weak profile, building only a flat box gets `_weak_coach` AND blocks export!
            let r_box = execute_tool_with_profile(
                st.clone(),
                "ouranos_fill_box",
                &json!({ "world_id": "wk1", "x0": -6, "y0": 64, "z0": -6, "x1": 6, "y1": 74, "z1": 6, "block": "stone_bricks", "hollow": true }),
                None,
                crate::weak_mode::McpProfile::Weak,
            )
            .await
            .unwrap();
            assert!(r_box["content"][0]["text"].as_str().unwrap().contains("_weak_coach"));

            let r_exp_blocked = execute_tool_with_profile(
                st.clone(),
                "ouranos_export_world",
                &json!({ "world_id": "wk1", "format": "litematic", "name": "blocked_box" }),
                None,
                crate::weak_mode::McpProfile::Weak,
            )
            .await
            .unwrap();
            assert!(
                r_exp_blocked["content"][0]["text"].as_str().unwrap().contains("INCOMPLETE_CRAFT"),
                "Weak Mode must block flat-box export: {}",
                r_exp_blocked
            );

            // 4. Full profile export on same world is NEVER blocked (zero interference with flagship!)
            let r_exp_full = execute_tool_with_profile(
                st.clone(),
                "ouranos_export_world",
                &json!({ "world_id": "wk1", "format": "litematic", "name": "flagship_ok" }),
                None,
                crate::weak_mode::McpProfile::Full,
            )
            .await
            .unwrap();
            assert!(
                !r_exp_full["content"][0]["text"].as_str().unwrap().contains("INCOMPLETE_CRAFT"),
                "Flagship Full profile must never be blocked by Weak Mode gate!"
            );

            // 5. Completing all 6 Weak Mode stages -> audit_craft PASS -> export ALLOWED!
            let _ = execute_tool_with_profile(
                st.clone(),
                "ouranos_new_world",
                &json!({ "world_id": "wk2", "name": "WeakCastle" }),
                None,
                crate::weak_mode::McpProfile::Weak,
            )
            .await
            .unwrap();
            let _ = execute_tool_with_profile(
                st.clone(),
                "ouranos_sculpt_terrain",
                &json!({ "world_id": "wk2", "cx": 0, "cz": 0, "rx": 24, "rz": 24, "profile": "flat", "base_y": 63 }),
                None,
                crate::weak_mode::McpProfile::Weak,
            )
            .await
            .unwrap();
            let _ = execute_tool_with_profile(
                st.clone(),
                "ouranos_build_structure",
                &json!({ "world_id": "wk2", "kind": "hall_box", "style": "medieval", "cx": 0, "y": 64, "cz": 0, "w": 15, "h": 13, "d": 13, "wall": "stone_bricks", "trim": "polished_andesite", "foundation": "deepslate_bricks" }),
                None,
                crate::weak_mode::McpProfile::Weak,
            )
            .await
            .unwrap();
            let _ = execute_tool_with_profile(
                st.clone(),
                "ouranos_replace_blocks",
                &json!({ "world_id": "wk2", "from": "stone_bricks", "to_palette": ["deepslate_bricks", "mossy_stone_bricks", "cracked_stone_bricks", "stone_bricks", "andesite"], "gradient_mode": "macro_tripartite", "only_exposed": true, "exclude_gravity": true, "bounds": [-12, 64, -12, 12, 82, 12] }),
                None,
                crate::weak_mode::McpProfile::Weak,
            )
            .await
            .unwrap();
            let _ = execute_tool_with_profile(
                st.clone(),
                "ouranos_build_structure",
                &json!({ "world_id": "wk2", "kind": "tree", "species": "oak", "x": -14, "y": 64, "z": 12, "h": 10 }),
                None,
                crate::weak_mode::McpProfile::Weak,
            )
            .await
            .unwrap();
            let _ = execute_tool_with_profile(
                st.clone(),
                "ouranos_resolve_world",
                &json!({ "world_id": "wk2" }),
                None,
                crate::weak_mode::McpProfile::Weak,
            )
            .await
            .unwrap();
            let _ = execute_tool_with_profile(
                st.clone(),
                "ouranos_inspect_region",
                &json!({ "world_id": "wk2", "mode": "audit_floating", "auto_remove_max_size": 12 }),
                None,
                crate::weak_mode::McpProfile::Weak,
            )
            .await
            .unwrap();
            let r_audit = execute_tool_with_profile(
                st.clone(),
                "ouranos_inspect_region",
                &json!({ "world_id": "wk2" }),
                None,
                crate::weak_mode::McpProfile::Weak,
            )
            .await
            .unwrap();
            assert!(
                r_audit["content"][0]["text"].as_str().unwrap().contains("\"verdict\": \"PASS\""),
                "6-stage weak build must PASS audit_craft: {}",
                r_audit
            );
            let r_exp_ok = execute_tool_with_profile(
                st.clone(),
                "ouranos_export_world",
                &json!({ "world_id": "wk2", "format": "litematic", "name": "weak_castle_ok" }),
                None,
                crate::weak_mode::McpProfile::Weak,
            )
            .await
            .unwrap();
            assert!(
                !r_exp_ok["content"][0]["text"].as_str().unwrap().contains("INCOMPLETE_CRAFT"),
                "Export must succeed once all 6 stages & audit_craft PASS: {}",
                r_exp_ok
            );

            let _ = std::fs::remove_dir_all(&tmp);
        });
    }

    #[test]
    fn test_no_abba_deadlock_concurrent_library_save_and_paste_scatter() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let tmp = std::env::temp_dir().join(format!(
                "ouranos_abba_test_{}",
                crate::projects::now_unix()
            ));
            let assets = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
            let mods = Arc::new(std::sync::RwLock::new(crate::mods::ModRegistry::init(
                assets.clone(),
                tmp.join("mods"),
            )));
            let lib = Arc::new(std::sync::RwLock::new(crate::library::AssetLibrary::init(
                tmp.join("library"),
                assets.clone(),
                None,
            )));
            let wf = crate::projects::WorkflowManager::init(assets.clone(), tmp.join("projects"), mods.clone());
            let st = Arc::new(AppState {
                workflows: wf,
                mods,
                library: lib,
                prompt_perturb: Arc::new(std::sync::RwLock::new(crate::micro_details::PromptPerturbConfig::default())),
                user_config: Arc::new(std::sync::RwLock::new(crate::server::OuranosUserConfig::default())),
                config_path: tmp.join("ouranos_config.json"),
                sse_sessions: Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())),
                studio_jobs: Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())),
                assets_dir: assets,
                exports_dir: tmp.join("exports"),
                web_dir: tmp.join("web"),
                port: 7860,
                tcp_port: 0,
                allow_remote: false,
                auth_token: None,
            });

            // Seed world with a small solid block and save initial asset so paste/scatter has a real target
            execute_tool(
                st.clone(),
                "ouranos_fill_box",
                &json!({ "world_id": "abba_w", "x0": 0, "y0": 64, "z0": 0, "x1": 3, "y1": 67, "z1": 3, "block": "stone_bricks" }),
                None,
            )
            .await
            .unwrap();
            execute_tool(
                st.clone(),
                "ouranos_template",
                &json!({ "world_id": "abba_w", "action": "save", "id": "abba_cube", "bounds": [0, 64, 0, 3, 67, 3] }),
                None,
            )
            .await
            .unwrap();

            // Hammer save (world.read -> drop -> library.write) AND paste (library.read -> world.write) concurrently!
            let res = tokio::time::timeout(std::time::Duration::from_secs(15), async {
                let mut handles = Vec::new();
                for i in 0..8 {
                    let s1 = st.clone();
                    handles.push(tokio::spawn(async move {
                        let _ = execute_tool(
                            s1,
                            "ouranos_template",
                            &json!({ "world_id": "abba_w", "action": "save", "id": format!("abba_s_{}", i), "bounds": [0, 64, 0, 3, 67, 3] }),
                            None,
                        )
                        .await;
                    }));
                    let s2 = st.clone();
                    handles.push(tokio::spawn(async move {
                        let _ = execute_tool(
                            s2,
                            "ouranos_template",
                            &json!({ "world_id": "abba_w", "action": "paste", "id": "abba_cube", "x": 10 + i * 5, "y": 64, "z": 0 }),
                            None,
                        )
                        .await;
                    }));
                }
                for h in handles {
                    h.await.unwrap();
                }
            })
            .await;
            assert!(res.is_ok(), "Concurrent save + paste timed out (ABBA deadlock regression!)");
            let _ = std::fs::remove_dir_all(&tmp);
        });
    }
}
