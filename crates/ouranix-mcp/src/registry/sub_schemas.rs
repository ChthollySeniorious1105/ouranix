use super::*;

/// Minimal, flat, compact JSON Schema property descriptor for any known `ouranix_build_structure` key.
pub(super) fn structure_param_schema(key: &str) -> Value {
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
        | "protect_exterior"
        | "force_carve"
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
pub(super) fn required_fields_for_structure_kind(kind: &str) -> &'static [&'static str] {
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
pub(super) fn focused_fields_for_structure_kind(kind: &str) -> Vec<&'static str> {
    let raw = crate::structure_kinds::known_args_for_structure_kind(kind);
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

/// Action-specific focused sub-schema & example for `ouranix_template`, `ouranix_capture_camera`,
/// `ouranix_build_rotated`, `ouranix_inspect_region`, and `ouranix_design_choice`.
pub(super) fn action_subschema_spec(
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
            | "walkthrough_3pt" | "bay_corner_sample" | "ortho_elevations" | "interior_rooms"
            | "underside" => Some((
                match sel.as_str() {
                    "auto" => "auto",
                    "auto_opposite" => "auto_opposite",
                    "top" => "top",
                    "turnaround" => "turnaround",
                    "closeups" => "closeups",
                    "multiscale" => "multiscale",
                    "walkthrough_3pt" => "walkthrough_3pt",
                    "bay_corner_sample" => "bay_corner_sample",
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
                    "yaw",
                    "pitch",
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
            "palette_sheet" => Some((
                "palette_sheet",
                &["preset"],
                &[
                    "world_id",
                    "preset",
                    "family",
                    "face",
                    "query",
                    "blocks",
                    "limit",
                    "max_roughness",
                    "exclude_gravity",
                    "include_mods",
                    "images",
                ],
                json!({"preset":"palette_sheet","family":"neutral_stone","limit":48,"images":"paths"}),
            )),
            "ref_compare" => Some((
                "ref_compare",
                &["preset", "reference_path"],
                &[
                    "world_id",
                    "preset",
                    "reference_path",
                    "landmarks",
                    "overlay_alpha",
                    "ref_view",
                    "cam",
                    "look_at",
                    "width",
                    "height",
                    "quality",
                    "images",
                ],
                json!({"preset":"ref_compare","reference_path":"refs/front.png","overlay_alpha":0.45,"images":"paths"}),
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
            "audit_craft" | "appeal_audit" | "palette_stats" | "blocks" | "slice_2d"
            | "audit_floating" | "audit_enclosure" | "audit_interior" | "audit_chinese"
            | "material_list" | "set_intent" | "get_intent" | "set_refspec" | "get_refspec"
            | "compare_variants" => {
                let canon: &'static str = match sel.as_str() {
                    "audit_craft" => "audit_craft",
                    "appeal_audit" => "appeal_audit",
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
                    "audit_craft" => &[
                        "world_id",
                        "mode",
                        "bounds",
                        "physical_only",
                        "include_preview",
                    ],
                    "appeal_audit" => &[
                        "world_id",
                        "mode",
                        "action",
                        "decision_id",
                        "decision",
                        "approval_token",
                        "defect_codes",
                        "evidence_views",
                        "rationale",
                        "reviewer_note",
                        "timeout_sec",
                    ],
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
