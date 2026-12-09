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
