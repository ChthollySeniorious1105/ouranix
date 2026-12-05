use serde_json::{json, Value};

pub fn tools_manifest() -> Value {
    json!([
        {
            "name": "ouranix_list_worlds",
            "description": "List all active parallel workflow worlds & saved snapshots on disk (multiple MCP clients, CLIs, harnesses or subagents can collaborate simultaneously).",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "ouranix_world_info",
            "description": "Inspect live Ouranix unlimited-size MC 1.20.1 / 1.21.1 / 1.21.11 world stats (bounds, chunk count, non-air blocks, unique biomes, custom block entities, display entities, user 3D spatial annotations count, undo RAM MB, active region locks, GPU status, Ouranix Studio URL).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string", "description": "Optional parallel workflow ID (defaults to active workflow)" }
                }
            }
        },
        {
            "name": "ouranix_new_world",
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
            "name": "ouranix_save_world",
            "description": "Persist the current workflow world losslessly to disk (`projects/<world_id>.ouranix`, OUR3 format with multi-biomes) so builds can be reopened later for iterative refinement.",
            "inputSchema": {
                "type": "object",
                "properties": { "world_id": { "type": "string" } }
            }
        },
        {
            "name": "ouranix_load_world",
            "description": "Reload a previously saved workflow snapshot (OUR2 or OUR3) from disk into live RAM & Ouranix Studio.",
            "inputSchema": {
                "type": "object",
                "required": ["world_id"],
                "properties": { "world_id": { "type": "string" } }
            }
        },
        {
            "name": "ouranix_delete_world",
            "description": "Delete a workflow world and its saved snapshot.",
            "inputSchema": {
                "type": "object",
                "required": ["world_id"],
                "properties": { "world_id": { "type": "string" } }
            }
        },
        {
            "name": "ouranix_sculpt_terrain",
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
            "name": "ouranix_erode_terrain",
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
            "name": "ouranix_terrain_brush",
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
            "name": "ouranix_sculpt_curve",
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
            "name": "ouranix_build_rotated",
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
            "name": "ouranix_template",
            "description": "In-session Voxel Template Studio, Persistent 3D Structure Asset Library (`<root>/library/` with multi-level `tree_path` TOC, `seed_starter_library` 6-style modular seed pack, & `study_library_cluster` One-to-Many Invariant Study), Level-2 Scale-Aware Micro-Detail Tree (357+ curated multi-civilization recipes across 18 branches + seeded `study_cluster` One-to-Many Invariant Induction omitting raw voxels), AND v1.1.2 Zero-Word-Pool Stochastic Prompt Chunk Perturbation + Orthogonal Physical Coordinate Dice (`perturb_prompt` + default-ON inside `study_cluster`, controlled by Ouranix Studio intensity slider `0%..100%` or per-call `perturb_prompt=false` for strict literal execution — splits prompt into lossless chunks with probabilistic open before/after slots for the LLM itself to expand AND rolls pure unlocked physical coordinates across terrain relief, compass orientation, 3D massing silhouette, and season/light with ZERO hardcoded style/era vocabulary!). Library actions: `copy` | `paste` | `list` | `delete` | `save` | `import_file` | `search` | `inspect` | `preview` | `snap` | `scatter` | `export_pack` | `import_pack` | `delete_asset` | `seed_starter_library` | `study_library_cluster`. Level-2 & Prompt actions: `perturb_prompt` | `study_cluster` | `search_details` | `preview_details` | `place_detail` | `assemble_detail` | `discover_combos`.",
            "inputSchema": {
                "type": "object",
                "required": ["action"],
                "properties": {
                    "world_id": { "type": "string" },
                    "agent_id": { "type": "string" },
                    "action": { "type": "string", "description": "copy | paste | list | delete | save | import_file | search | inspect | preview | snap | scatter | export_pack | import_pack | delete_asset | seed_starter_library | study_library_cluster | perturb_prompt | study_cluster | search_details | preview_details | place_detail | assemble_detail | discover_combos" },
                    "prompt": { "type": "string", "description": "Original user build prompt for `perturb_prompt` or `study_cluster` (v1.1.2 default-ON zero-word-pool chunk slot perturbation; splits into lossless chunks and opens probabilistic before/after slots for the LLM itself to self-expand while leaving untouched chunks blank)" },
                    "perturb_prompt": { "type": "boolean", "description": "Override server default prompt chunk perturbation (default follows Ouranix Studio slider, which starts ON at 45% balanced; pass `false` whenever the user requests strict literal prompt adherence with zero expansion)" },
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
            "name": "ouranix_eval_sculpt",
            "description": "Execute a fast sandboxed embedded Rhai voxel sculpting script natively inside Ouranix (up to 4M blocks, atomic Undo/Redo!) — PLUS optional Sub-Voxel Compiler (`subvoxel_scale: 2` for 2×2×2 0.5-block octants or `subvoxel_scale: 4` for 4×4×4 0.25-block micro-grid) that automatically compiles pure high-resolution geometry (arches, cornices, window moldings, capitals, statues, carvings) into legal Minecraft stairs (all 40 facing/half/shape states!), slabs, walls, fences, trapdoors, glass panes, iron/copper chains, and carpets with ZERO manual stair-facing calculations! Built-in API: set(x,y,z,blk), get(x,y,z), fill(x0,y0,z0,x1,y1,z1,blk), sphere(cx,cy,cz,r,blk), hollow_sphere(...), ellipsoid(cx,cy,cz,rx,ry,rz,blk), cylinder(cx,y0,cz,r,h,blk), hollow_cylinder(...), cone(cx,y0,cz,r_bot,r_top,h,blk), hollow_cone(...), line(x0,y0,z0,x1,y1,z1,r,blk), arch(x0,y0,z0,x1,y1,z1,peak_h,r,blk), ground_down(x,y,z,blk,max_drop), surface_y(x,z), set_biome(x,z,biome), noise2/3, fbm2/3, ridged2, hash2, atan2, hypot, hypot3, smoothstep, clamp, lerp, to_int, to_float, log(msg), PI, TAU, SUBVOXEL_SCALE.",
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
            "name": "ouranix_set_biome",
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
            "name": "ouranix_resolve_world",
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
            "name": "ouranix_sky_island",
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
            "name": "ouranix_fill_box",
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
            "name": "ouranix_set_blocks",
            "description": "Batch-place exact individual blocks `blocks: [{x, y, z, block}]` AND/OR 2D Layered ASCII Blueprint Matrices (`origin` + `legend` + `layers`) supporting BOTH horizontal floorplans (`plane='xz'`, default) AND vertical elevation facades (`plane='xy'` front/back or `plane='zy'` left/right, rows drawn naturally TOP-to-BOTTOM, layered by depth `dz`/`dx`)! In `layers`, whitespace is ignored for visual alignment, `.` skips existing blocks, and `_` carves `minecraft:air`. NEW: Pass `subvoxel_scale: 2` (0.5-block octants) or `4` (0.25-block micro-grid) to draw high-resolution ASCII facades/arches/moldings and let Ouranix automatically compile every block into exact Minecraft stairs, slabs, walls, trapdoors, fences, panes & chains!",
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
            "name": "ouranix_build_structure",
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
            "name": "ouranix_build_blueprint",
            "description": "Batch-execute multiple neutral geometry primitive ops `ops: [{kind: '...', ...}, ...]` in one atomic Undo transaction. For bespoke architectural craftsmanship, prefer `ouranix_eval_sculpt` + `ouranix_set_blocks` + `ouranix_replace_blocks`.",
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
            "name": "ouranix_scatter_forest",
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
            "name": "ouranix_query_surface",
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
            "name": "ouranix_claim_region",
            "description": "Claim an exclusive XZ build zone for an agent (`agent_id`) in a shared world so multiple AI agents/CLIs/harnesses can build districts simultaneously without overwriting each other! Highlighted live as a glowing 3D box in Ouranix Studio.",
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
            "name": "ouranix_release_region",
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
            "name": "ouranix_list_regions",
            "description": "List all active multi-agent region locks in a workflow world.",
            "inputSchema": {
                "type": "object",
                "properties": { "world_id": { "type": "string" } }
            }
        },
        {
            "name": "ouranix_undo",
            "description": "Undo the last AI edit transaction on a workflow world.",
            "inputSchema": { "type": "object", "properties": { "world_id": { "type": "string" } } }
        },
        {
            "name": "ouranix_redo",
            "description": "Redo a previously undone transaction on a workflow world.",
            "inputSchema": { "type": "object", "properties": { "world_id": { "type": "string" } } }
        },
        {
            "name": "ouranix_capture_camera",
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
            "name": "ouranix_apply_voxel_bin",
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
            "name": "ouranix_import_world",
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
            "name": "ouranix_focus_viewport",
            "description": "Move the Ouranix Studio 3D browser camera viewing this workflow to frame a landmark or build area.",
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
            "name": "ouranix_replace_blocks",
            "description": "High-speed region/sphere/whole-world material swap, organic weathering, AND Ouranix v1.0.0 Perceptual CIELAB Hex Gradient Solver & Painterly Baked-AO/Light Painting! Supports wildcards (`*_stairs`), weighted `to_palette`, 3D noise clumping (`noise_scale`), `only_exposed`, `preserve_properties`, CIELAB Hex/Block gradient solving (`solve_palette_only: true`, `gradient_stops: ['#2E294E','#F4D6A0']`, `gradient_steps: 6`), painterly region gradient modes (`gradient_mode: 'vertical'|'radial'|'directional_light'|'baked_ao'`), and Axiom-grade `mask` filtering (`surface_filter`, `include_blocks`, `exclude_blocks`, `min_y`, `max_y`, `min_slope_deg`, `max_slope_deg`).",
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
            "name": "ouranix_inspect_region",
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
            "name": "ouranix_set_block_entity",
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
            "name": "ouranix_get_annotations",
            "description": "Read all 3D spatial pins & box selection notes placed interactively by the user inside the Ouranix Studio 3D viewport! Returns exact (x,y,z), optional box bounds [x0,y0,z0,x1,y1,z1], user instruction `note`, clicked block, `surface_y`, and `camera_pos` so AI can edit the exact spot the user pointed to.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "world_id": { "type": "string" },
                    "include_resolved": { "type": "boolean", "default": false }
                }
            }
        },
        {
            "name": "ouranix_resolve_annotation",
            "description": "Mark one or all user 3D spatial annotations as resolved (or delete them) after completing the requested edit, syncing live to Ouranix Studio.",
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
            "name": "ouranix_survey_map",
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
            "name": "ouranix_set_mc_version",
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
            "name": "ouranix_build_mapart",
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
            "name": "ouranix_export_schem",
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
            "name": "ouranix_export_litematic",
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
            "name": "ouranix_export_schematic",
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
            "name": "ouranix_export_world",
            "description": "1-click export into: (1) ready-to-play MC Java Anvil (.mca) Save (`format='world'`, default) for `1.20.1` / `1.21.1` / `1.21.11` / `26.3`, OR `patch_world_dir` for Non-Destructive In-Place Anvil Patching; (2) Single-file glTF 2.0 3D Mesh (`format='glb'`) with embedded pixel-art atlas + Opaque/Translucent/Emissive PBR materials for Blender/UE5/C4D; (3) Pure-Vanilla In-Game Auto-Build Animation Datapack (`format='datapack'`, `.zip` with `/function ouranix:build_start` compatible with 1.20.1..26.3); (4) Survival Material List BOM (`format='bom_md'` or `'bom_csv'`) with exact Stacks & Shulker Box totals.",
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
                    "backup": { "type": "boolean", "default": true, "description": "When patch_world_dir is set, automatically back up touched r.*.mca files into .ouranix_backup_<ts>/ before writing" }
                }
            }
        },
        {
            "name": "ouranix_import_mod",
            "description": "Import a Minecraft mod `.jar` file (Fabric / Quilt / NeoForge / Forge) OR an entire local `mods/` folder into Ouranix — PLUS Resource Pack Studio (`action='list_resource_packs'|'activate_resource_pack'|'delete_resource_pack'`) — PLUS **[STRICTLY OPT-IN ONLY] AI-Paintable Resource Pack Block Texture Studio (`action='paint_resource_pack'`)**! IMPORTANT POLICY FOR `paint_resource_pack`: DO NOT paint custom resource pack block textures by default! ONLY invoke `action='paint_resource_pack'` when the user EXPLICITLY permits or asks for AI-painted resource pack block textures (e.g. '可以自绘材质包', '自绘材质包方块', '重绘方块贴图'). When explicitly authorized, AI can paint 1..64 bespoke 16×16 / 32×32 / 64×64 seamless block textures (`blocks` array or single `block`/`texture_stem` + `palette` + `pixels`/`faces`/`png_base64`/`png_path`/`frames` + `.png.mcmeta`), incrementally merging into a real exportable Minecraft Java Edition `.zip` resource pack under `<root>/resourcepacks/<pack_name>.zip` and hot-swapping live across Ouranix Studio WebGL2 + GPU Render Studio + GLB/HTML (`preview=true` returns an instant 3D isometric contact-sheet preview!).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["import_mod", "paint_resource_pack", "list_resource_packs", "activate_resource_pack", "delete_resource_pack"], "default": "import_mod", "description": "'import_mod' (default, requires `path`) | 'paint_resource_pack' ([STRICTLY OPT-IN ONLY] AI-paint bespoke block textures into a real exportable MC Java .zip resource pack & hot-swap live!) | 'list_resource_packs' | 'activate_resource_pack' (`filename=''` restores pure vanilla 16×) | 'delete_resource_pack'" },
                    "path": { "type": "string", "description": "For action='import_mod': local file path to a mod `.jar` file OR a directory containing `.jar` mod files (e.g. `.minecraft/mods`)" },
                    "world_id": { "type": "string", "description": "Optional world_id used to detect target mc_version for pack_format and 3D preview" },
                    "pack_name": { "type": "string", "description": "For action='paint_resource_pack': resource pack name / filename (e.g. 'ai_tang_song_pack.zip'; repeated calls with the same pack_name incrementally merge textures unless replace_pack=true)" },
                    "filename": { "type": "string", "description": "For action='activate_resource_pack'|'delete_resource_pack'|'paint_resource_pack': resource pack `.zip` filename (pass '' or 'vanilla' on activate to restore default 16× vanilla)" },
                    "description": { "type": "string", "description": "For action='paint_resource_pack': pack.mcmeta description shown in Minecraft & Ouranix Studio" },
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
            "name": "ouranix_list_mods",
            "description": "List all currently loaded Minecraft mods (mod_id, name, version, loader, namespaces, block_count, texture_count) and composite atlas stats so AI knows which modded namespaces are available to mix with vanilla blocks.",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        },
        {
            "name": "ouranix_list_mod_blocks",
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
            "name": "ouranix_spawn_display_entities",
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
                                "tag": { "type": "string", "description": "Grouping tag for easy cleanup via ouranix_clear_display_entities" }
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
            "name": "ouranix_list_display_entities",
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
            "name": "ouranix_clear_display_entities",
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

