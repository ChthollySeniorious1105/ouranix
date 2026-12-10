use super::*;
use serde_json::json;
use std::path::Path;

fn test_world() -> World {
    World::new(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .as_path(),
    )
}

#[test]
fn test_fill_box_valid_solid_and_hollow() {
    let mut w = test_world();
    let dirty = op_fill_box(
        &mut w,
        &json!({ "x0": 0, "y0": 64, "z0": 0, "x1": 4, "y1": 68, "z1": 4, "block": "stone_bricks", "hollow": true }),
    )
    .unwrap();
    assert!(!dirty.is_empty());
    assert_eq!(w.palette.vis(w.get_id(0, 64, 0)).base_name, "stone_bricks");
    assert_eq!(w.get_id(2, 66, 2), 0, "Hollow box interior must remain air");
}

#[test]
fn test_fill_box_rejects_excessive_volume_and_overflow() {
    let mut w = test_world();
    let err_big = op_fill_box(
        &mut w,
        &json!({ "x0": 0, "y0": 64, "z0": 0, "x1": 10000, "y1": 100, "z1": 10000, "block": "stone" }),
    )
    .unwrap_err();
    assert!(
        err_big.contains("exceeds safety cap"),
        "Unexpected error: {}",
        err_big
    );

    let err_ovf = op_fill_box(
        &mut w,
        &json!({ "x0": i32::MIN, "y0": 64, "z0": 0, "x1": i32::MAX, "y1": 70, "z1": 10, "block": "stone" }),
    )
    .unwrap_err();
    assert!(
        err_ovf.contains("exceeds safety cap"),
        "Unexpected overflow error: {}",
        err_ovf
    );

    let err_y = op_fill_box(
        &mut w,
        &json!({ "x0": 0, "y0": 64, "z0": 0, "x1": 2, "y1": 5000, "z1": 2, "block": "stone" }),
    )
    .unwrap_err();
    assert!(
        err_y.contains("vertical limits"),
        "Unexpected vertical error: {}",
        err_y
    );
    assert_eq!(
        w.info().non_air_blocks,
        0,
        "Rejected fill_box must not mutate world"
    );
}

#[test]
fn test_build_structure_unknown_kind_returns_error_with_suggestion() {
    let mut w = test_world();
    let err = op_build_structure(
        &mut w,
        &json!({ "kind": "hal_box", "cx": 0, "y": 64, "cz": 0 }),
    )
    .unwrap_err();
    assert!(
        err.contains("Unknown build_structure kind 'hal_box'"),
        "Err: {}",
        err
    );
    assert!(
        err.contains("Did you mean 'hall_box'"),
        "Expected typo suggestion in: {}",
        err
    );
    assert_eq!(
        w.undo_stack.len(),
        0,
        "Unknown kind must fail before opening an Undo tx"
    );

    // build_structure(kind="fill_box") must also enforce the volume cap!
    let err_box = op_build_structure(
        &mut w,
        &json!({ "kind": "fill_box", "x0": 0, "y0": 64, "z0": 0, "x1": 5000, "y1": 100, "z1": 5000 }),
    )
    .unwrap_err();
    assert!(err_box.contains("exceeds safety cap"), "Err: {}", err_box);
}

#[test]
fn test_build_blueprint_rejects_unknown_kind_atomically() {
    let mut w = test_world();
    let err = op_build_blueprint(
        &mut w,
        &json!({
            "title": "bad_bp",
            "ops": [
                { "kind": "plinth", "cx": 0, "y": 64, "cz": 0, "w": 8, "d": 8, "h": 2 },
                { "kind": "nonexistent_cathedral_xyz", "cx": 0, "y": 66, "cz": 0 }
            ]
        }),
    )
    .unwrap_err();
    assert!(err.contains("Unknown build_structure kind"), "Err: {}", err);
    assert_eq!(
        w.info().non_air_blocks,
        0,
        "Pre-validation must prevent partial blueprint writes"
    );
}

#[test]
fn test_core_ops_structures_build_geometry() {
    let mut w = test_world();
    for spec in [
        json!({ "kind": "plinth", "cx": 0, "y": 60, "cz": 0, "w": 14, "d": 14, "h": 4 }),
        json!({ "kind": "hall_box", "cx": 0, "y": 64, "cz": 0, "w": 12, "h": 8, "d": 10 }),
        json!({ "kind": "roof_hip", "cx": 0, "y": 72, "cz": 0, "w": 12, "d": 10, "h": 5 }),
        json!({ "kind": "cyl_tower", "cx": 14, "y": 64, "cz": 0, "r": 4, "h": 12 }),
        json!({ "kind": "arch_bridge", "cx": 0, "y": 64, "cz": 14, "len": 14, "w": 5, "arch_h": 4 }),
        json!({ "kind": "courtyard_wall", "cx": 0, "y": 64, "cz": 0, "w": 24, "d": 24, "h": 4 }),
    ] {
        let dirty = op_build_structure(&mut w, &spec).unwrap();
        assert!(
            !dirty.is_empty(),
            "Expected non-empty dirty chunks for {}",
            spec
        );
    }
    assert!(w.info().non_air_blocks > 500);
}

#[test]
fn test_hall_box_arch_door_never_sealed_by_jetty_porch_or_elevation() {
    for door_side in ["north", "south", "east", "west"] {
        for jetty in [false, true] {
            for porch_side in ["none", "south"] {
                for base_y in [64i32, 65i32] {
                    let mut w = test_world();
                    op_sculpt_terrain(
                        &mut w,
                        &json!({
                            "cx": 0, "cz": 0, "rx": 24, "rz": 24,
                            "profile": "flat", "base_y": 63
                        }),
                    );
                    op_build_structure(
                        &mut w,
                        &json!({
                            "kind": "hall_box",
                            "cx": 0, "y": base_y, "cz": 0,
                            "w": 13, "h": 10, "d": 11,
                            "wall": "stone_bricks",
                            "trim": "deepslate_bricks",
                            "door_side": door_side,
                            "arch_door": "semicircle",
                            "jetty": jetty,
                            "porch_side": porch_side,
                            "detail_level": "high"
                        }),
                    )
                    .expect("hall_box build");

                    let audit = crate::weak_mode::run_craft_audit(&w, &json!({})).unwrap();
                    let has_sealed = audit["blocking_defects"]
                        .as_array()
                        .map(|arr| {
                            arr.iter()
                                .any(|d| d["code"].as_str() == Some("UNREACHABLE_SEALED_INTERIOR"))
                        })
                        .unwrap_or(false);
                    assert!(
                        !has_sealed,
                        "hall_box(y={base_y}, door_side={door_side}, jetty={jetty}, porch_side={porch_side}) must NEVER produce UNREACHABLE_SEALED_INTERIOR: {}",
                        audit["blocking_defects"]
                    );
                }
            }
        }
    }
}

#[test]
fn test_known_args_covers_every_valid_build_structure_kind() {
    for &kind in VALID_BUILD_STRUCTURE_KINDS {
        let known = known_args_for_structure_kind(kind);
        assert!(
            !known.is_empty(),
            "VALID_BUILD_STRUCTURE_KINDS entry '{}' MUST have explicit known_args_for_structure_kind coverage",
            kind
        );
    }
}

#[test]
fn test_build_structure_east_asian_roof_wd_aliases_and_ignored_args() {
    // 1. Passing `w`/`d`/`h` to `east_asian_roof` MUST map cleanly to `rx=w/2`, `rz=d/2`, `height=h`
    //    instead of silently falling back to a monstrous 52x40 (`rx=24, rz=18`) roof!
    let mut w = test_world();
    let (dirty, report) = op_build_structure_with_report(
        &mut w,
        &json!({
            "kind": "east_asian_roof",
            "cx": 0, "y": 74, "cz": 0,
            "w": 14, "d": 12, "h": 6
        }),
    )
    .expect("east_asian_roof with w/d/h aliases");
    assert!(!dirty.is_empty());
    let rep = report.expect("east_asian_roof returns report");
    assert!(
        rep.get("ignored_args").is_none(),
        "Valid w/d/h aliases should NOT be flagged as ignored_args: {}",
        rep
    );
    let aliases = rep["aliased_args"]
        .as_object()
        .expect("aliased_args should record w/d/h -> rx/rz/height");
    assert!(aliases.contains_key("w"));
    assert!(aliases.contains_key("d"));
    assert!(aliases.contains_key("h"));
    let bounds = w.occupied_bounds().expect("roof bounds");
    let span_x = bounds[3] - bounds[0] + 1;
    let span_z = bounds[5] - bounds[2] + 1;
    assert!(
        span_x <= 24 && span_z <= 22,
        "Aliased w=14, d=12 roof must stay compact (<=24x22), NOT default 52x40! Got {}x{} ({:?})",
        span_x,
        span_z,
        bounds
    );

    // 2. Truly unknown/misspelled args MUST be surfaced in `ignored_args` + `warnings`
    let mut w2 = test_world();
    let (_, rep2) = op_build_structure_with_report(
        &mut w2,
        &json!({
            "kind": "east_asian_roof",
            "cx": 0, "y": 74, "cz": 0,
            "rx": 8, "rz": 7,
            "w": 20,
            "eave_overhang": 3,
            "bogus_param": true
        }),
    )
    .expect("east_asian_roof with unknown args");
    let rep2 = rep2.expect("report with ignored_args");
    assert_eq!(
        rep2["ignored_args"],
        json!(["bogus_param", "eave_overhang", "w"]),
        "Unknown args and redundant overridden alias `w` must appear in ignored_args: {}",
        rep2
    );
    let warn_str = rep2["warnings"][0].as_str().unwrap_or("");
    assert!(warn_str.contains("bogus_param") && warn_str.contains("eave_overhang"));

    // 3. Typo suggestion on `hall_box` (`widht` -> did you mean 'w'?)
    let mut w3 = test_world();
    let (_, rep3) = op_build_structure_with_report(
        &mut w3,
        &json!({
            "kind": "hall_box",
            "cx": 0, "y": 64, "cz": 0,
            "w": 11, "h": 7, "d": 9,
            "widht": 15,
            "radius": 6
        }),
    )
    .expect("hall_box with typo args");
    let rep3 = rep3.expect("report with ignored_args");
    assert_eq!(rep3["ignored_args"], json!(["radius", "widht"]));
    let w3_warn = rep3["warnings"][0].as_str().unwrap_or("");
    assert!(
        w3_warn.contains("widht") && w3_warn.contains("did you mean"),
        "Expected typo suggestion in warning: {}",
        w3_warn
    );
}

#[test]
fn test_slice_b_hall_box_livable_preset_deterministic_and_zero_blocking_defects() {
    // 1. Raw `hall_box` (no preset) keeps pure box primitive semantics & omits `defaults_applied`
    let mut w_raw = test_world();
    let (_, rep_raw) = op_build_structure_with_report(
        &mut w_raw,
        &json!({
            "kind": "hall_box",
            "cx": 0, "y": 64, "cz": 0,
            "w": 11, "h": 6, "d": 9
        }),
    )
    .expect("raw hall_box");
    assert!(
        rep_raw
            .as_ref()
            .and_then(|r| r.get("defaults_applied"))
            .is_none(),
        "Raw hall_box must remain untouched and NOT emit defaults_applied: {:?}",
        rep_raw
    );
    let raw_bounds = w_raw.occupied_bounds().expect("raw bounds");
    assert_eq!(
        raw_bounds[4], 69,
        "Raw hall_box must NOT silently add a roof above y0+h-1"
    );

    // 2. Naive `hall_box(preset="livable")` builds a grounded, roofed, walkable starter house
    //    with `defaults_applied`, 0 blocking craft defects, and 100% deterministic output!
    let build_livable = || {
        let mut w = test_world();
        let _ = op_sculpt_terrain(
            &mut w,
            &json!({"cx": 0, "cz": 0, "rx": 18, "rz": 18, "profile": "flat", "base_y": 63, "depth": 3}),
        );
        w.record_part_from_last_tx("site_ground", "sculpt_terrain", "flat");
        let (_, rep) = op_build_structure_with_report(
            &mut w,
            &json!({
                "kind": "hall_box",
                "preset": "livable",
                "cx": 0, "y": 64, "cz": 0
            }),
        )
        .expect("livable hall_box");
        w.record_part_from_last_tx("starter_house", "build_structure", "hall_box");
        let _ = crate::resolve::resolve_world(&mut w, None, true, true, true);
        let _ = crate::ops_geom::op_inspect_region(
            &mut w,
            &json!({ "mode": "audit_floating", "auto_remove_max_size": 4 }),
        );
        (
            w,
            rep.expect("livable preset returns defaults_applied report"),
        )
    };

    let (w1, rep1) = build_livable();
    let (w2, rep2) = build_livable();
    assert_eq!(rep1["preset"], json!("livable"));
    let defaults = rep1["defaults_applied"]
        .as_array()
        .expect("defaults_applied array");
    assert!(
        defaults.iter().any(|v| v == "roof") && defaults.iter().any(|v| v == "wall"),
        "defaults_applied must report auto-filled parameters: {}",
        rep1
    );
    assert_eq!(rep1, rep2, "livable preset report must be deterministic");
    assert_eq!(
        w1.info().non_air_blocks,
        w2.info().non_air_blocks,
        "Two consecutive livable hall_box builds must produce identical block counts"
    );
    assert_eq!(
        w1.occupied_bounds(),
        w2.occupied_bounds(),
        "Two consecutive livable hall_box builds must produce identical bounds"
    );

    let audit = crate::weak_mode::run_craft_audit(&w1, &json!({})).expect("audit_craft");
    let blocking = audit["blocking_defects"]
        .as_array()
        .map(|a| a.len())
        .unwrap_or(99);
    assert_eq!(
        blocking, 0,
        "Naive hall_box(preset='livable') must pass with 0 blocking defects, got: {}",
        audit["blocking_defects"]
    );
}

#[test]
fn test_livable_two_story_has_stairs_zero_unreachable_and_accepts_compact() {
    let mut w = test_world();
    let _ = op_sculpt_terrain(
        &mut w,
        &json!({"cx": 0, "cz": 0, "rx": 18, "rz": 18, "profile": "flat", "base_y": 63, "depth": 3}),
    );
    w.record_part_from_last_tx("site_ground", "sculpt_terrain", "flat");
    let (_, rep) = op_build_structure_with_report(
        &mut w,
        &json!({
            "kind": "hall_box",
            "preset": "livable",
            "floors": 2,
            "compact": true,
            "cx": 0, "y": 64, "cz": 0
        }),
    )
    .expect("livable 2-story hall_box");
    w.record_part_from_last_tx("house_2f", "build_structure", "hall_box");
    let rep = rep.expect("livable report");
    assert_eq!(rep["floors"], json!(2));
    assert_eq!(rep["stairs_built"], json!(true));
    assert!(
        rep.get("ignored_args").is_none()
            || rep["ignored_args"].as_array().is_some_and(|a| a.is_empty()),
        "compact=true must NOT appear in ignored_args: {}",
        rep
    );
    let _ = crate::resolve::resolve_world(&mut w, None, true, true, true);

    let audit = crate::weak_mode::run_craft_audit(&w, &json!({})).expect("audit_craft");
    assert_eq!(
        audit["verdict"], "PASS",
        "2-story livable hall_box must PASS audit_craft: {}",
        audit["blocking_defects"]
    );
    assert_eq!(
        audit["spatial_audit"]["unreachable_upper_floors_count"],
        json!(0)
    );

    let b = w.occupied_bounds().expect("occupied bounds");
    let int_rep = crate::interior::analyze_interior(
        &w,
        [b[0] - 2, b[1], b[2] - 2, b[3] + 2, b[4] + 2, b[5] + 2],
        None,
        64,
    )
    .expect("analyze_interior");
    assert!(
        int_rep.total_rooms_found >= 1,
        "Expected interior rooms discovered: {:?}",
        int_rep
    );
    assert_eq!(
        int_rep.total_unreachable_rooms, 0,
        "2-story livable hall_box must have 0 unreachable rooms in audit_interior: {:?}",
        int_rep.all_unreachable_rooms
    );
}

#[test]
fn test_livable_medieval_style_builds_half_timbered_gable_not_east_asian() {
    let mut w = test_world();
    let _ = op_sculpt_terrain(
        &mut w,
        &json!({"cx": 0, "cz": 0, "rx": 18, "rz": 18, "profile": "flat", "base_y": 63, "depth": 3}),
    );
    w.record_part_from_last_tx("site_ground", "sculpt_terrain", "flat");
    let (_, rep) = op_build_structure_with_report(
        &mut w,
        &json!({
            "kind": "hall_box",
            "preset": "livable",
            "style": "medieval",
            "floors": 2,
            "cx": 0, "y": 64, "cz": 0,
            "w": 13, "d": 11
        }),
    )
    .expect("medieval livable hall_box");
    w.record_part_from_last_tx("medieval_house", "build_structure", "hall_box");
    let rep = rep.expect("medieval report");
    assert_eq!(rep["style"], json!("medieval"));
    assert_eq!(rep["stairs_built"], json!(true));
    let _ = crate::resolve::resolve_world(&mut w, None, true, true, true);

    // Count medieval half-timbered signature materials
    let mut has_dark_oak_log = false;
    let mut has_calcite = false;
    let mut has_dark_oak_planks = false;
    let b = w.occupied_bounds().expect("bounds");
    for x in b[0]..=b[3] {
        for y in 64..=b[4] {
            for z in b[2]..=b[5] {
                let id = w.get_id(x, y, z);
                if id == 0 {
                    continue;
                }
                match w.palette.vis(id).base_name.as_str() {
                    "dark_oak_log" => has_dark_oak_log = true,
                    "calcite" | "white_terracotta" => has_calcite = true,
                    "dark_oak_planks" => has_dark_oak_planks = true,
                    _ => {}
                }
            }
        }
    }
    assert!(
        has_dark_oak_log && has_calcite && has_dark_oak_planks,
        "Medieval livable hall_box must use half-timbered dark_oak_log + calcite + dark_oak_planks"
    );

    let audit = crate::weak_mode::run_craft_audit(&w, &json!({})).expect("audit_craft");
    assert_eq!(
        audit["verdict"], "PASS",
        "Medieval 2-story livable hall_box must PASS audit_craft: {}",
        audit["blocking_defects"]
    );
}

#[test]
fn test_hill_terrain_default_has_zero_snow_and_organic_non_concentric_contours() {
    let mut w = test_world();
    let _ = op_sculpt_terrain(
        &mut w,
        &json!({
            "profile": "hill",
            "cx": 0, "cz": 0,
            "rx": 32, "rz": 32,
            "base_y": 57,
            "peak_height": 9,
            "seed": 2026
        }),
    );

    // 1. A 9-block-tall hill (crest ~y=66) must have ZERO snow blocks by default
    let mut snow_count = 0usize;
    let mut max_surface = i32::MIN;
    for z in -32..=32 {
        for x in -32..=32 {
            let sy = w.surface_y(x, z, None);
            max_surface = max_surface.max(sy);
            let id = w.get_id(x, sy, z);
            if id != 0 && w.palette.vis(id).base_name.contains("snow") {
                snow_count += 1;
            }
        }
    }
    assert_eq!(
        snow_count, 0,
        "9-block hill at y≈{} must NOT place snow by default",
        max_surface
    );
    assert!(
        (63..=68).contains(&max_surface),
        "Hill crest should sit naturally around base_y+peak_height (~66), got {}",
        max_surface
    );

    // 2. Sample surface height around fixed ring r=16: organic hills must NOT form flat concentric rings
    let mut min_ring = i32::MAX;
    let mut max_ring = i32::MIN;
    for k in 0..16 {
        let ang = (k as f32) * std::f32::consts::TAU / 16.0;
        let x = (ang.cos() * 16.0).round() as i32;
        let z = (ang.sin() * 16.0).round() as i32;
        let sy = w.surface_y(x, z, None);
        min_ring = min_ring.min(sy);
        max_ring = max_ring.max(sy);
    }
    assert!(
        max_ring - min_ring >= 2,
        "Organic hill contours around r=16 should vary naturally (not wedding-cake concentric rings), got min={} max={}",
        min_ring,
        max_ring
    );

    // 3. Explicit `snow_y` must still work when caller explicitly requests snow
    let mut w_snow = test_world();
    let _ = op_sculpt_terrain(
        &mut w_snow,
        &json!({
            "profile": "hill",
            "cx": 0, "cz": 0,
            "rx": 24, "rz": 24,
            "base_y": 57,
            "peak_height": 9,
            "snow_y": 62
        }),
    );
    let mut explicit_snow = 0usize;
    for z in -24..=24 {
        for x in -24..=24 {
            let sy = w_snow.surface_y(x, z, None);
            let id = w_snow.get_id(x, sy, z);
            if id != 0 && w_snow.palette.vis(id).base_name.contains("snow") {
                explicit_snow += 1;
            }
        }
    }
    assert!(
        explicit_snow > 0,
        "Explicit snow_y=62 must still generate snow when requested"
    );
}

#[test]
fn test_interior_staircase_reports_carved_blocks_and_protects_glazing_and_lights() {
    let mut w = test_world();
    let calcite = w.palette.get_or_insert("calcite");
    let pane = w.palette.get_or_insert("glass_pane");
    let lantern = w.palette.get_or_insert("lantern");
    let planks = w.palette.get_or_insert("spruce_planks");
    // Floor at y=64, interior calcite partition wall across x=0, plus glass pane and lantern inside the spiral sweep
    for x in -6..=6 {
        for z in -6..=6 {
            w.set_id(x, 64, z, planks);
        }
    }
    for y in 65..=70 {
        for z in -2..=2 {
            w.set_id(1, y, z, calcite);
        }
    }
    w.set_id(2, 66, 0, pane);
    w.set_id(2, 67, 0, pane);
    w.set_id(-2, 68, 0, lantern);

    let (_, rep) = op_build_structure_with_report(
        &mut w,
        &json!({
            "kind": "interior_staircase",
            "stair_type": "spiral",
            "cx": 0, "cz": 0,
            "y_start": 64, "y_end": 70,
            "radius": 3
        }),
    )
    .expect("interior_staircase");
    let rep = rep.expect("staircase report");
    assert!(
        rep["carved_block_count"].as_u64().unwrap_or(0) > 0,
        "Must report carved_block_count when overwriting interior partition: {}",
        rep
    );
    assert!(
        rep["carved_blocks"]["calcite"].as_u64().unwrap_or(0) > 0,
        "Must itemize carved calcite blocks: {}",
        rep
    );
    assert!(
        rep["protected_blocks_skipped"].as_u64().unwrap_or(0) >= 3,
        "Default protect_exterior=true must protect glass panes and lanterns: {}",
        rep
    );
    assert_eq!(w.get_id(2, 66, 0), pane, "glass_pane must stay protected");
    assert_eq!(w.get_id(-2, 68, 0), lantern, "lantern must stay protected");
    assert!(
        !rep["warnings"]
            .as_array()
            .map(|a| a.is_empty())
            .unwrap_or(true),
        "Must emit human-readable carve/protection warnings: {}",
        rep
    );
}

#[test]
fn test_undo_with_count_reports_exact_voxels_not_chunk_count() {
    let mut w = test_world();
    let stone = w.palette.get_or_insert("stone_bricks");

    // 1. BlockDeltas transaction: 100 voxels across 4 chunks -> reverted_voxels == 100 (NOT 4!)
    w.begin_tx("small_box", false);
    for x in -2..=2 {
        for z in -2..=2 {
            for y in 64..=67 {
                w.set_id(x, y, z, stone);
            }
        }
    }
    let _ = w.commit_tx();
    let (lbl1, rev1, dirty1) = w.undo_with_count().expect("undo small_box");
    assert_eq!(lbl1, "small_box");
    assert_eq!(
        rev1,
        100,
        "BlockDeltas undo must return exact 100 reverted voxels, not dirty chunk count {}",
        dirty1.len()
    );
    assert_ne!(rev1, dirty1.len());

    // 2. CompressedSnapshots transaction: 6400 voxels -> reverted_voxels == 6400 (NOT chunk count!)
    w.begin_tx("massive_pad", true);
    for x in 0..40 {
        for z in 0..40 {
            for y in 64..=67 {
                w.set_id(x, y, z, stone);
            }
        }
    }
    let _ = w.commit_tx();
    let (lbl2, rev2, dirty2) = w.undo_with_count().expect("undo massive_pad");
    assert_eq!(lbl2, "massive_pad");
    assert_eq!(
        rev2,
        6400,
        "CompressedSnapshots undo must return exact 6400 reverted voxels, not chunk count {}",
        dirty2.len()
    );
    assert!(dirty2.len() < 100);
}

#[test]
fn test_hill_terrain_with_heavy_erosion_preserves_hill_silhouette_and_grass() {
    let mut w = test_world();
    let _ = op_sculpt_terrain(
        &mut w,
        &json!({
            "profile": "hill",
            "cx": 0, "cz": 0,
            "rx": 32, "rz": 32,
            "base_y": 57,
            "peak_height": 10,
            "erosion_droplets": 60000,
            "erosion_strength": 1.2,
            "seed": 2026
        }),
    );

    let mut max_surface = i32::MIN;
    let mut elevated_cols = 0usize;
    let mut grass_cols = 0usize;
    let mut total_cols = 0usize;
    for z in -28..=28 {
        for x in -28..=28 {
            if x * x + z * z > 28 * 28 {
                continue;
            }
            let sy = w.surface_y(x, z, None);
            max_surface = max_surface.max(sy);
            total_cols += 1;
            if sy >= 61 {
                elevated_cols += 1;
            }
            let id = w.get_id(x, sy, z);
            if id != 0 && w.palette.vis(id).base_name == "grass_block" {
                grass_cols += 1;
            }
        }
    }
    assert!(
        max_surface >= 63,
        "Eroded hill crest must NOT be wiped flat (expected >=63, got {})",
        max_surface
    );
    assert!(
        elevated_cols >= 400,
        "Eroded hill must keep a broad landform silhouette, not a single stone spire (elevated_cols={})",
        elevated_cols
    );
    let grass_pct = grass_cols as f64 / total_cols.max(1) as f64;
    assert!(
        grass_pct >= 0.55,
        "Eroded gentle hill must retain grassy turf instead of stripping to bare rock (grass_pct={:.2})",
        grass_pct
    );
}

#[test]
fn test_terrain_brush_flatten_lower_restore_grass_and_erode_modifies_at_0_6() {
    let mut w = test_world();
    let _ = op_sculpt_terrain(
        &mut w,
        &json!({
            "profile": "hill",
            "cx": 0, "cz": 0,
            "rx": 40, "rz": 40,
            "base_y": 58,
            "peak_height": 10,
            "seed": 42
        }),
    );

    // 1. flatten cuts down the crest to y=60 and MUST restore grass_block on top (not bare dirt!)
    let d_flat = crate::ops_geom::op_terrain_brush(
        &mut w,
        &json!({
            "mode": "flatten",
            "cx": 0, "cz": 0,
            "radius": 10,
            "target_y": 60,
            "water_y": 54
        }),
    )
    .expect("flatten brush");
    assert!(!d_flat.is_empty());
    let flat_y = w.surface_y(0, 0, None);
    assert_eq!(flat_y, 60);
    assert_eq!(
        w.palette.vis(w.get_id(0, flat_y, 0)).base_name,
        "grass_block",
        "flatten must restore grass_block on dry cut surface, not leave bare dirt"
    );

    // 2. lower cuts down a hillside patch and MUST restore grass_block on gentle cut surface
    let d_low = crate::ops_geom::op_terrain_brush(
        &mut w,
        &json!({
            "mode": "lower",
            "cx": 16, "cz": 0,
            "radius": 8,
            "strength": 3.0,
            "water_y": 54
        }),
    )
    .expect("lower brush");
    assert!(!d_low.is_empty());
    let low_y = w.surface_y(16, 0, None);
    assert_eq!(
        w.palette.vis(w.get_id(16, low_y, 0)).base_name,
        "grass_block",
        "lower must restore grass_block on dry cut surface, not leave bare dirt"
    );

    // 3. erode at radius=36, strength=0.6 MUST actually modify terrain (dirty_chunks > 0!)
    let mut before_sum = 0i64;
    for z in -32..=32 {
        for x in -32..=32 {
            before_sum += w.surface_y(x, z, None) as i64;
        }
    }
    let d_erode = crate::ops_geom::op_terrain_brush(
        &mut w,
        &json!({
            "mode": "erode",
            "cx": -8, "cz": 0,
            "radius": 36,
            "strength": 0.6,
            "water_y": 54
        }),
    )
    .expect("erode brush");
    assert!(
        !d_erode.is_empty(),
        "terrain_brush(mode='erode', radius=36, strength=0.6) must NOT return 0 dirty_chunks"
    );
    let mut after_sum = 0i64;
    for z in -32..=32 {
        for x in -32..=32 {
            after_sum += w.surface_y(x, z, None) as i64;
        }
    }
    assert_ne!(
        before_sum, after_sum,
        "erode brush must visibly sculpt terrain heights"
    );
}

#[test]
fn test_eval_sculpt_noise2_overloads_and_fbm2_full_dynamic_range() {
    let w_arc = std::sync::Arc::new(crate::lock_order::WorldRwLock::new(test_world()));
    // Test ALL 3 user-reported noise2 signatures: (f64,f64), (f64,f64,int), (int,int) + 4-arg,
    // AND verify fbm2(x, z, 4) across 200x200 spans a rich dynamic range (NOT flat 0.57..0.66)!
    let script = r#"
        let a = noise2(1.25, 2.5);
        let b = noise2(1.25, 2.5, 42);
        let c = noise2(12, 24);
        let d = noise2(12, 24, 16, 7);
        let e = noise2(12.0, 24.0, 16.0, 7);
        if a < 0.0 || a > 1.0 || b < 0.0 || b > 1.0 || c < 0.0 || c > 1.0 || d < 0.0 || d > 1.0 || e < 0.0 || e > 1.0 {
            throw "noise2 out of [0,1]";
        }
        let mn = 10.0;
        let mx = -10.0;
        let z = -100;
        while z <= 100 {
            let x = -100;
            while x <= 100 {
                let v = fbm2(x * 1.0, z * 1.0, 4);
                if v < mn { mn = v; }
                if v > mx { mx = v; }
                x += 8;
            }
            z += 8;
        }
        if (mx - mn) < 0.45 {
            throw `fbm2 dynamic range too flat: mn=${mn} mx=${mx}`;
        }
        // Also verify integer-coord fbm2(int, int, seed) and 5-arg fbm2(x, z, scale, octaves, seed)
        let f_int = fbm2(10, 20, 4);
        let f_5 = fbm2(10.0, 20.0, 24.0, 4, 7);
        if f_int < 0.0 || f_int > 1.0 || f_5 < 0.0 || f_5 > 1.0 {
            throw "fbm2 out of [0,1]";
        }
        set(0, 64, 0, "stone_bricks");
    "#;
    let (rep, dirty) = crate::ops_geom::op_eval_sculpt(
        &w_arc,
        &json!({ "code": script, "auto_resolve": false }),
        None,
    )
    .expect("eval_sculpt noise2/fbm2 script must succeed");
    assert_eq!(rep.blocks_written, 1);
    assert!(!dirty.is_empty());
}
