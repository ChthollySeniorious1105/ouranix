use super::*;
use std::path::Path;

#[test]
fn test_ouranix_fix_closes_gravity_floating_and_monotone_defects() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new_with_auto_mc_jar(&assets, false);
    let stone = w.palette.get_or_insert("stone");
    let sb = w.palette.get_or_insert("stone_bricks");
    let sand = w.palette.get_or_insert("sand");
    // Ground pad
    for x in -12..=12 {
        for z in -12..=12 {
            w.set_id(x, 63, z, stone);
        }
    }
    // Monotone box + doorway
    for x in -5..=5 {
        for z in -5..=5 {
            for y in 64..=71 {
                let edge = x == -5 || x == 5 || z == -5 || z == 5 || y == 64 || y == 71;
                if edge {
                    w.set_id(x, y, z, sb);
                }
            }
        }
    }
    // Doorway + window opening with unsupported sand lintel above it + floating debris!
    w.set_id(0, 65, 5, 0);
    w.set_id(0, 66, 5, 0);
    w.set_id(5, 66, 0, 0);
    w.set_id(5, 67, 0, sand);
    w.set_id(0, 76, 0, sb);

    let (dirty, rep) = run_craft_fix(&mut w, &CraftFixReq::default()).unwrap();
    assert!(!dirty.is_empty());
    assert!(
        rep.fixed_count >= 2,
        "Expected >=2 repair actions, got {:?}",
        rep
    );
    assert!(
        rep.after.blocking_defects < rep.before.blocking_defects || rep.total_voxels_changed > 0,
        "Fixer should strictly reduce blocking defects or repair structural issues: before={:?}, after={:?}",
        rep.before,
        rep.after
    );
    // Floating debris at (0,76,0) cleared & sand lintel at (5,67,0) converted to smooth_sandstone
    assert_eq!(w.get_id(0, 76, 0), 0);
    assert_eq!(
        w.palette.vis(w.get_id(5, 67, 0)).base_name,
        "smooth_sandstone"
    );
}

#[test]
fn test_ouranix_fix_sealed_interior_with_terrain_and_no_terrain_at_y65() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");

    // Case A: flat terrain at y=63 + sealed hall_box at y=65 (arch_door="none")
    {
        let mut w = World::new_with_auto_mc_jar(&assets, false);
        crate::ops::op_sculpt_terrain(
            &mut w,
            &json!({ "cx": 0, "cz": 0, "rx": 24, "rz": 24, "profile": "flat", "base_y": 63 }),
        );
        crate::ops::op_build_structure(
            &mut w,
            &json!({
                "kind": "hall_box",
                "cx": 0, "y": 65, "cz": 0,
                "w": 13, "h": 9, "d": 11,
                "wall": "stone_bricks",
                "trim": "deepslate_bricks",
                "arch_door": "none"
            }),
        )
        .unwrap();
        let pre = run_craft_audit(&w, &json!({})).unwrap();
        assert!(
            has_blocking_code(&pre, "UNREACHABLE_SEALED_INTERIOR"),
            "Precondition: sealed hall_box on terrain@y=65 must report UNREACHABLE_SEALED_INTERIOR: {}",
            pre["blocking_defects"]
        );

        let (dirty, rep) = run_craft_fix(
            &mut w,
            &CraftFixReq {
                defect_code: Some("UNREACHABLE_SEALED_INTERIOR".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(rep.ok, "Expected closed-loop sealed fix ok=true: {:?}", rep);
        assert!(!dirty.is_empty());
        assert!(rep.total_voxels_changed > 0);
        let post = run_craft_audit(&w, &json!({})).unwrap();
        assert!(
            !has_blocking_code(&post, "UNREACHABLE_SEALED_INTERIOR"),
            "Post-fix audit MUST NOT contain UNREACHABLE_SEALED_INTERIOR (Case A terrain@y=65): {}",
            post["blocking_defects"]
        );
    }

    // Case B: NO terrain at all + sealed hall_box at y=65 (arch_door="none")
    {
        let mut w = World::new_with_auto_mc_jar(&assets, false);
        crate::ops::op_build_structure(
            &mut w,
            &json!({
                "kind": "hall_box",
                "cx": 0, "y": 65, "cz": 0,
                "w": 13, "h": 9, "d": 11,
                "wall": "stone_bricks",
                "trim": "deepslate_bricks",
                "arch_door": "none",
                "ground_skirt": false
            }),
        )
        .unwrap();
        let pre = run_craft_audit(&w, &json!({})).unwrap();
        assert!(
            has_blocking_code(&pre, "UNREACHABLE_SEALED_INTERIOR"),
            "Precondition: no-terrain sealed hall_box@y=65 must report UNREACHABLE_SEALED_INTERIOR: {}",
            pre["blocking_defects"]
        );

        // Verify dry_run returns real wall coordinates near y=66 (not y=49!)
        let (_, dry_rep) = run_craft_fix(
            &mut w,
            &CraftFixReq {
                defect_code: Some("UNREACHABLE_SEALED_INTERIOR".to_string()),
                dry_run: true,
                ..Default::default()
            },
        )
        .unwrap();
        let sp = dry_rep.actions_applied[0]
            .sample_pos
            .expect("dry_run sample_pos");
        assert!(
            (65..=67).contains(&sp[1]),
            "dry_run door Y must match interior floor (~66), got {:?}",
            sp
        );

        let (dirty, rep) = run_craft_fix(
            &mut w,
            &CraftFixReq {
                defect_code: Some("UNREACHABLE_SEALED_INTERIOR".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(
            rep.ok,
            "Expected closed-loop sealed fix ok=true (Case B): {:?}",
            rep
        );
        assert!(!dirty.is_empty());
        assert!(rep.total_voxels_changed > 0);
        let post = run_craft_audit(&w, &json!({})).unwrap();
        assert!(
            !has_blocking_code(&post, "UNREACHABLE_SEALED_INTERIOR"),
            "Post-fix audit MUST NOT contain UNREACHABLE_SEALED_INTERIOR (Case B no-terrain@y=65): {}",
            post["blocking_defects"]
        );
    }
}

#[test]
fn test_ouranix_fix_is_idempotent_on_passing_build() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new_with_auto_mc_jar(&assets, false);
    crate::ops::op_sculpt_terrain(
        &mut w,
        &json!({ "cx": 0, "cz": 0, "rx": 24, "rz": 24, "profile": "flat", "base_y": 63 }),
    );
    crate::ops::op_build_structure(
        &mut w,
        &json!({
            "kind": "hall_box",
            "cx": 0, "y": 64, "cz": 0,
            "w": 13, "h": 9, "d": 11,
            "wall": "stone_bricks",
            "trim": "deepslate_bricks",
            "door_side": "south",
            "arch_door": "semicircle",
            "detail_level": "high"
        }),
    )
    .unwrap();
    w.record_part_from_last_tx("main_hall", "build_structure", "hall_box");
    crate::ops::op_build_structure(
        &mut w,
        &json!({
            "kind": "roof_gable",
            "cx": 0, "y": 73, "cz": 0,
            "w": 13, "d": 11,
            "roof": "deepslate_tiles",
            "wall": "stone_bricks"
        }),
    )
    .unwrap();
    w.record_part_from_last_tx("main_roof", "build_structure", "roof_gable");
    let pre = run_craft_audit(&w, &json!({})).unwrap();
    assert_eq!(
        pre["verdict"].as_str(),
        Some("PASS"),
        "Precondition: complete open-door hall+roof must PASS: {}",
        pre["blocking_defects"]
    );

    let rev_before = w.revision;
    let blocks_before = w.info().non_air_blocks;

    // Explicitly targeting an absent defect code MUST be a strict no-op (ok=true, actions=[], 0 voxels changed)
    let (dirty, rep) = run_craft_fix(
        &mut w,
        &CraftFixReq {
            defect_code: Some("UNREACHABLE_SEALED_INTERIOR".to_string()),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(rep.ok);
    assert!(dirty.is_empty(), "No-op fix must not dirty any chunks");
    assert!(
        rep.actions_applied.is_empty(),
        "Must NOT carve a door on a PASS build: {:?}",
        rep
    );
    assert_eq!(rep.fixed_count, 0);
    assert_eq!(rep.total_voxels_changed, 0);
    assert_eq!(w.revision, rev_before);
    assert_eq!(w.info().non_air_blocks, blocks_before);

    // Even `ALL` run twice must reach a strict fixed point with zero further mutations
    let _ = run_craft_fix(&mut w, &CraftFixReq::default()).unwrap();
    let rev_after_first_all = w.revision;
    let blocks_after_first_all = w.info().non_air_blocks;
    let (dirty2, rep2) = run_craft_fix(&mut w, &CraftFixReq::default()).unwrap();
    assert!(rep2.ok);
    assert!(
        dirty2.is_empty(),
        "Second ALL fix must be idempotent (0 dirty), got dirty={} rep2={:?}",
        dirty2.len(),
        rep2
    );
    assert_eq!(rep2.total_voxels_changed, 0);
    assert!(rep2.actions_applied.is_empty());
    assert_eq!(w.revision, rev_after_first_all);
    assert_eq!(w.info().non_air_blocks, blocks_after_first_all);
}

#[test]
fn test_ouranix_fix_rejects_giant_roof_attic_cavity_below_30pct_overlap() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new_with_auto_mc_jar(&assets, false);
    crate::ops::op_sculpt_terrain(
        &mut w,
        &json!({ "cx": 0, "cz": 0, "rx": 32, "rz": 32, "profile": "flat", "base_y": 63 }),
    );
    // Small sealed 13x11 hall_box at y=65..74 topped by a monstrous 52x40 east_asian_roof at y=74
    // (with coffered ceiling attic at y=75 spanning x/z = ±24/±18)
    crate::ops::op_build_structure(
        &mut w,
        &json!({
            "kind": "hall_box",
            "cx": 0, "y": 65, "cz": 0,
            "w": 13, "h": 9, "d": 11,
            "wall": "stone_bricks",
            "trim": "deepslate_bricks",
            "arch_door": "none"
        }),
    )
    .unwrap();
    crate::ops::op_build_structure(
        &mut w,
        &json!({
            "kind": "east_asian_roof",
            "cx": 0, "y": 74, "cz": 0,
            "rx": 24, "rz": 18
        }),
    )
    .unwrap();

    let pre = run_craft_audit(&w, &json!({})).unwrap();
    assert!(
        has_blocking_code(&pre, "UNREACHABLE_SEALED_INTERIOR"),
        "Precondition: sealed hall under giant roof should emit UNREACHABLE_SEALED_INTERIOR: {}",
        pre["blocking_defects"]
    );

    let rev_before = w.revision;
    let (dirty, rep) = run_craft_fix(
        &mut w,
        &CraftFixReq {
            defect_code: Some("UNREACHABLE_SEALED_INTERIOR".to_string()),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        !rep.ok,
        "Oversized roof canopy (<30% footprint overlap) should abort cleanly with manual_door_required: {:?}",
        rep
    );
    assert_eq!(rep.reason.as_deref(), Some("manual_door_required"));
    assert!(dirty.is_empty());
    assert_eq!(rep.total_voxels_changed, 0);
    assert_eq!(w.revision, rev_before);
    // Must NEVER output roof-attic candidates at y=75 / ±24!
    assert!(
        rep.candidate_positions
            .iter()
            .all(|p| p[1] < 74 && p[0].abs() < 20 && p[2].abs() < 16),
        "Fixer must never target roof attic cavity coordinates: {:?}",
        rep.candidate_positions
    );
}

#[test]
fn test_512x512_scale_reachability_and_enclosure_auto_fix_zero_defects() {
    // Real 512x512 scale world (x, z in -256..=255, >262k XZ footprint!) containing:
    // - Building A at (-180, 64, -180): walkable open-door hall + watertight roof (must NOT false-fail!)
    // - Building B at (180, 64, 180): sealed hall (no door) + 2x2 punched open roof hole (must be caught & auto-fixed to 0!)
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new_with_auto_mc_jar(&assets, false);
    let grass = w.palette.get_or_insert("grass_block");
    // Build continuous ground strips spanning ±255 so total world span is 512x512 with zero floating grass!
    for t in -255..=255 {
        w.set_id(t, 63, -180, grass);
        w.set_id(t, 63, 180, grass);
        w.set_id(-180, 63, t, grass);
        w.set_id(180, 63, t, grass);
    }
    w.set_id(-255, 63, -255, grass);
    w.set_id(255, 63, 255, grass);
    for t in -255..=-180 {
        w.set_id(-255, 63, t, grass);
    }
    for t in 180..=255 {
        w.set_id(255, 63, t, grass);
    }
    for &(bx, bz) in &[(-180, -180), (180, 180)] {
        for dx in -16..=16 {
            for dz in -16..=16 {
                w.set_id(bx + dx, 63, bz + dz, grass);
            }
        }
    }

    // Building A: walkable open-door hall + gable roof at (-180, 64, -180)
    crate::ops::op_build_structure(
        &mut w,
        &json!({
            "kind": "hall_box",
            "cx": -180, "y": 64, "cz": -180,
            "w": 13, "h": 9, "d": 11,
            "wall": "stone_bricks", "trim": "deepslate_bricks",
            "door_side": "south", "arch_door": "semicircle", "detail_level": "high"
        }),
    )
    .unwrap();
    w.record_part_from_last_tx("west_hall", "build_structure", "hall_box");
    crate::ops::op_build_structure(
        &mut w,
        &json!({
            "kind": "roof_gable",
            "cx": -180, "y": 73, "cz": -180,
            "w": 13, "d": 11, "roof": "deepslate_tiles", "wall": "stone_bricks"
        }),
    )
    .unwrap();
    w.record_part_from_last_tx("west_roof", "build_structure", "roof_gable");

    // Building B: genuinely sealed hall (`door_side="none", arch_door="none"`) + roof with 2x2 sky-open hole at (180, 64, 180)
    crate::ops::op_build_structure(
        &mut w,
        &json!({
            "kind": "hall_box",
            "cx": 180, "y": 64, "cz": 180,
            "w": 13, "h": 9, "d": 11,
            "wall": "stone_bricks", "trim": "deepslate_bricks",
            "door_side": "none", "arch_door": "none", "detail_level": "high"
        }),
    )
    .unwrap();
    // Brick up all ground-level perimeter openings on Building B so its interior is 100% sealed
    let sb_seal = w.palette.get_or_insert("stone_bricks");
    for z in 175..=185 {
        for x in 174..=186 {
            if x == 174 || x == 186 || z == 175 || z == 185 {
                for y in 65..=68 {
                    w.set_id(x, y, z, sb_seal);
                }
            }
        }
    }
    w.record_part_from_last_tx("east_sealed_hall", "build_structure", "hall_box");
    crate::ops::op_build_structure(
        &mut w,
        &json!({
            "kind": "roof_gable",
            "cx": 180, "y": 73, "cz": 180,
            "w": 13, "d": 11, "roof": "deepslate_tiles", "wall": "stone_bricks"
        }),
    )
    .unwrap();
    w.record_part_from_last_tx("east_leaky_roof", "build_structure", "roof_gable");
    // Punch a genuine 2x2 vertical open roof hole right through Building B's roof ridge!
    w.begin_tx("punch_512_roof_hole", false);
    for hx in 179..=180 {
        for hz in 179..=180 {
            for hy in 70..=84 {
                w.set_id(hx, hy, hz, 0);
            }
        }
    }
    w.commit_tx();

    // 1. Pre-fix audit on full 512x512 bounds MUST catch BOTH the sealed Building B (and NOT false-flag A!)
    //    AND the 2x2 open roof hole without bailing out at w*d > 120,000!
    let full_512_bounds = json!({ "bounds": [-255, 60, -255, 255, 90, 255] });
    let pre = run_craft_audit(&w, &full_512_bounds).unwrap();
    assert!(
        has_blocking_code(&pre, "UNREACHABLE_SEALED_INTERIOR"),
        "512x512 audit must detect sealed Building B: spatial={} geom={} defects={}",
        pre["spatial_audit"],
        pre["geometry_audit"],
        pre["blocking_defects"]
    );
    assert_eq!(
        pre["spatial_audit"]["sealed_rooms_count"].as_u64(),
        Some(1),
        "512x512 audit must detect ONLY Building B as sealed (NOT walkable Building A): {}",
        pre["spatial_audit"]
    );
    assert!(
        pre["spatial_audit"]["reachable_cells"]
            .as_u64()
            .unwrap_or(0)
            > 0,
        "Walkable Building A must have reachable_cells > 0 at 512x512 scale: {}",
        pre["spatial_audit"]
    );
    assert!(
        has_blocking_code(&pre, "ENCLOSURE_LEAKS"),
        "512x512 audit must detect Building B's roof open hole without 120k bailout: {}",
        pre["blocking_defects"]
    );
    assert!(
        pre["metrics"]["roof_open_holes"].as_u64().unwrap_or(0) >= 4,
        "Expected >=4 roof_open_holes on 512x512 world: {}",
        pre["metrics"]
    );

    // 2. Closed-loop `run_craft_fix` at full 512x512 scale MUST drive BOTH `ENCLOSURE_LEAKS`
    //    and `UNREACHABLE_SEALED_INTERIOR` down to ZERO!
    let (dirty, fix_rep) = run_craft_fix(
        &mut w,
        &CraftFixReq {
            bounds: Some([-255, 60, -255, 255, 90, 255]),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(fix_rep.ok, "512x512 auto-fix must succeed: {:?}", fix_rep);
    assert!(!dirty.is_empty());

    let post = run_craft_audit(&w, &full_512_bounds).unwrap();
    assert!(
        !has_blocking_code(&post, "ENCLOSURE_LEAKS"),
        "512x512 post-fix must have 0 ENCLOSURE_LEAKS: {}",
        post["blocking_defects"]
    );
    assert!(
        !has_blocking_code(&post, "UNREACHABLE_SEALED_INTERIOR"),
        "512x512 post-fix must have 0 UNREACHABLE_SEALED_INTERIOR: {}",
        post["blocking_defects"]
    );
    assert_eq!(post["spatial_audit"]["entry_connected"], json!(true));
    assert_eq!(post["spatial_audit"]["sealed_rooms_count"], json!(0));
    assert_eq!(post["metrics"]["roof_open_holes"], json!(0));
    assert_eq!(post["metrics"]["roof_pinholes"], json!(0));
    assert_eq!(post["metrics"]["eave_overhang_gaps"], json!(0));
    assert_eq!(post["metrics"]["wall_ceiling_seams"], json!(0));
}

#[test]
fn test_unreachable_upper_floor_blocks_pass_and_ouranix_fix_installs_access() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new_with_auto_mc_jar(&assets, false);
    crate::ops::op_sculpt_terrain(
        &mut w,
        &json!({ "cx": 0, "cz": 0, "rx": 18, "rz": 18, "profile": "flat", "base_y": 63 }),
    );
    w.record_part_from_last_tx("site_ground", "sculpt_terrain", "flat");
    // Explicitly disable stairs (`stairs: false`) on a 2-story hall_box to simulate a broken upper floor
    crate::ops::op_build_structure(
        &mut w,
        &json!({
            "kind": "hall_box",
            "preset": "livable",
            "floors": 2,
            "stairs": false,
            "cx": 0, "y": 64, "cz": 0
        }),
    )
    .unwrap();
    w.record_part_from_last_tx("two_story_no_stairs", "build_structure", "hall_box");
    let _ = crate::resolve::resolve_world(&mut w, None, true, true, true);

    let pre = run_craft_audit(&w, &json!({})).unwrap();
    assert_ne!(
        pre["verdict"], "PASS",
        "2-story building without stairs MUST NOT PASS audit_craft: {}",
        pre
    );
    assert!(
        has_blocking_code(&pre, "UNREACHABLE_UPPER_FLOOR"),
        "Expected blocking UNREACHABLE_UPPER_FLOOR defect: {}",
        pre["blocking_defects"]
    );

    let (dirty, rep) = run_craft_fix(
        &mut w,
        &CraftFixReq {
            defect_code: Some("UNREACHABLE_UPPER_FLOOR".to_string()),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        rep.ok && rep.fixed_count >= 1 && rep.total_voxels_changed > 0 && !dirty.is_empty(),
        "ouranix_fix(UNREACHABLE_UPPER_FLOOR) must succeed and install vertical access: {:?}",
        rep
    );

    let post = run_craft_audit(&w, &json!({})).unwrap();
    assert!(
        !has_blocking_code(&post, "UNREACHABLE_UPPER_FLOOR"),
        "Post-fix audit MUST clear UNREACHABLE_UPPER_FLOOR: {}",
        post["blocking_defects"]
    );
    let pre_att = pre["metrics"]["attachment_violation_count"]
        .as_u64()
        .unwrap_or(0);
    let post_att = post["metrics"]["attachment_violation_count"]
        .as_u64()
        .unwrap_or(99);
    assert!(
        post_att <= pre_att,
        "Installed ladder must have valid solid wall backing (added 0 attachment violations): pre={} post={}",
        pre_att,
        post_att
    );
}
