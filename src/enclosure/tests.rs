use super::airtight::*;
use super::chinese_timber::*;
use super::east_asian_roof::*;
use super::*;
use crate::palette::BlockShape;
use crate::world::World;
use serde_json::json;

fn test_world() -> World {
    let assets = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new(&assets);
    w.reset("test_enclosure".into(), 0, 255);
    w
}

#[test]
fn test_v1010_enclosure_audit_catches_roof_pinhole_and_auto_seal_fixes_it() {
    let mut w = test_world();
    let stone = w.palette.get_or_insert("stone_bricks");
    let stair = w
        .palette
        .get_or_insert("deepslate_tile_stairs[facing=north,half=bottom]");
    // Build a 13x10x13 enclosed stone hall with a steep unbacked single-layer stair roof!
    for x in -6i32..=6i32 {
        for z in -6i32..=6i32 {
            w.set_id(x, 10, z, stone);
            if x.abs() == 6 || z.abs() == 6 {
                for y in 11..=16 {
                    w.set_id(x, y, z, stone);
                }
            }
        }
    }
    // Steep unbacked roof (stairs only, no sheathing underneath -> guaranteed pinholes!)
    for x in -6i32..=6i32 {
        for z in -6i32..=6i32 {
            let d = x.abs().max(z.abs());
            let ry = 17 + (6 - d) * 2; // steep 2:1 slope!
            w.set_id(x, ry, z, stair);
        }
    }

    let rep_before = run_enclosure_audit(&w, &json!({ "bounds": [-7, 10, -7, 7, 32, 7] })).unwrap();
    assert!(
        rep_before["roof_pinhole_leaks"].as_u64().unwrap() > 0,
        "Expected unbacked steep stair roof to trigger ROOF_PINHOLE_LEAK, got: {}",
        rep_before
    );
    assert!(!rep_before["passed"].as_bool().unwrap());

    // Now run v1.0.10 auto_seal_roof -> should seal every pinhole!
    let (r_sealed, _s_sealed, _) = seal_world_enclosure(
        &mut w,
        Some([-7, 10, -7, 7, 32, 7]),
        true,
        true,
        "dark_oak_planks",
    );
    assert!(
        r_sealed > 20,
        "Expected auto_seal_roof to place sheathing, placed {}",
        r_sealed
    );

    let rep_after = run_enclosure_audit(&w, &json!({ "bounds": [-7, 10, -7, 7, 32, 7] })).unwrap();
    assert_eq!(
        rep_after["roof_pinhole_leaks"].as_u64().unwrap(),
        0,
        "Expected 0 roof pinholes after auto_seal_roof, got: {}",
        rep_after
    );
}

#[test]
fn test_v1010_watertight_cruciform_east_asian_roof_has_zero_leaks() {
    let mut w = test_world();
    let wall = w.palette.get_or_insert("red_terracotta");
    // Enclosed hall walls (Y=10..24)
    for x in -12..=12 {
        for z in -12..=12 {
            w.set_id(x, 10, z, wall);
            if x.abs() == 12 || z.abs() == 12 {
                for y in 11..=23 {
                    w.set_id(x, y, z, wall);
                }
            }
        }
    }
    // Build native v1.0.10 watertight cruciform Xieshan roof + 5-layer timber carpentry + 3D geometric tile ribs!
    let res = build_east_asian_roof(
        &mut w,
        &json!({
            "cx": 0, "y": 24, "cz": 0,
            "rx": 16, "rz": 16, "height": 14,
            "era_profile": "song_jin",
            "roof_style": "cruciform_xieshan",
            "palette_preset": "song_grey_green_trim",
            "tile_mode": "geometric_rib",
            "rafter_structure": true,
            "double_rafter": true,
            "watertight": true,
            "trapdoor_wadang": true,
            "coffered_ceiling": true
        }),
    );
    assert_eq!(res["ok"].as_bool(), Some(true));
    assert!(res["wangban_sheathing_voxels"].as_u64().unwrap() > 400);
    assert!(res["rafter_voxels"].as_u64().unwrap() > 100);
    assert!(res["fly_rafter_voxels"].as_u64().unwrap() > 40);
    assert!(res["purlin_voxels"].as_u64().unwrap() > 50);
    assert!(res["corner_beam_voxels"].as_u64().unwrap() > 10);
    assert!(res["ceiling_voxels"].as_u64().unwrap() > 200);

    let audit = run_enclosure_audit(&w, &json!({ "bounds": [-24, 10, -24, 24, 50, 24] })).unwrap();
    assert_eq!(
        audit["roof_pinhole_leaks"].as_u64().unwrap(),
        0,
        "Watertight east_asian_roof must produce 0 roof pinholes! Got: {}",
        audit
    );
}

#[test]
fn test_v1010_chinese_specialization_dynasties_column_grid_and_audit() {
    // 1) Cross-dynasty purlin spline & rise ratios generalize authentically across eras!
    let tang = ChineseEraProfile::from_name("tang_liao");
    let song = ChineseEraProfile::from_name("song_jin");
    let qing = ChineseEraProfile::from_name("ming_qing_official");
    let jiangnan = ChineseEraProfile::from_name("jiangnan_southern");
    assert!(tang.height_to_span < song.height_to_span && song.height_to_span < qing.height_to_span);
    assert!(
        jiangnan.wing_lift_frac > song.wing_lift_frac && song.wing_lift_frac > tang.wing_lift_frac
    );
    // Song 《营造法式》 spline must be strictly concave at midpoint (`h(0.5) < 0.44`)
    let mid_song = eval_purlin_spline(&song.purlin_pts, 0.5);
    assert!(
        mid_song < 0.44 && mid_song > 0.30,
        "Song Juzhe midpoint should be authentically concave, got {}",
        mid_song
    );

    // 2) Build a complete clean Song hall using canonical `chinese_column_grid` + `east_asian_roof`!
    let mut w = test_world();
    let floor = w.palette.get_or_insert("stone_bricks");
    for x in -22..=22 {
        for z in -16..=16 {
            w.set_id(x, 10, z, floor);
        }
    }
    // Plant an intentional stale leftover column off-axis at (5, 11..20, 4) -> `clear_stale_columns=true` MUST erase it!
    let stale_col = w.palette.get_or_insert("stripped_mangrove_wood");
    for y in 11..=20 {
        w.set_id(5, y, 4, stale_col);
    }

    let col_rep = build_chinese_column_grid(
        &mut w,
        &json!({
            "cx": 0, "cz": 0, "y_floor": 10, "col_height": 10,
            "era_profile": "song_jin",
            "bays_x": 5, "mingjian_w": 8, "cijian_w": 6, "shaojian_w": 6,
            "bays_z": 3, "bay_depth": 6,
            "radius_mode": 1, "clear_stale_columns": true
        }),
    );
    assert_eq!(col_rep["odd_bay_verified"].as_bool(), Some(true));
    assert_eq!(col_rep["center_axis_clear"].as_bool(), Some(true));
    assert!(
        col_rep["stale_blocks_cleared"].as_u64().unwrap() >= 10,
        "Stale column must be wiped!"
    );
    assert_eq!(
        w.get_id(5, 15, 4),
        0,
        "Stale off-axis column residue should be completely deleted!"
    );

    let roof_rep = build_east_asian_roof(
        &mut w,
        &json!({
            "cx": 0, "y": 22, "cz": 0,
            "rx": 22, "rz": 14,
            "era_profile": "song_jin",
            "roof_style": "xieshan",
            "palette_preset": "song_grey_green_trim",
            "tile_mode": "geometric_rib",
            "rafter_structure": true,
            "double_rafter": true,
            "coffered_ceiling": false
        }),
    );
    assert_eq!(roof_rep["ok"].as_bool(), Some(true));

    let ch_audit = run_chinese_audit(&w, &json!({ "bounds": [-28, 10, -22, 28, 46, 22] })).unwrap();
    assert!(
        ch_audit["roof_tiling"]["flat_zebra_ratio_pct"]
            .as_f64()
            .unwrap()
            < 2.0,
        "Unified 3D geometric tile ribs must have <2% flat zebra color noise! Got: {}",
        ch_audit
    );
    assert!(
        ch_audit["roof_tiling"]["geometric_rib_pairs"]
            .as_u64()
            .unwrap()
            > 200,
        "Unified 3D geometric tile ribs must have rich 3D height-relief pairs! Got: {}",
        ch_audit
    );
    assert!(
        ch_audit["roof_carpentry"]["wangban_coverage_pct"]
            .as_f64()
            .unwrap()
            >= 95.0,
        "Wangban sheathing coverage must be >=95%! Got: {}",
        ch_audit
    );
    assert_eq!(
        ch_audit["roof_carpentry"]["rafter_rhythm_ok"].as_bool(),
        Some(true),
        "Rafter rhythm under eave must pass! Got: {}",
        ch_audit
    );
    assert_eq!(
        ch_audit["column_grid"]["clean"].as_bool(),
        Some(true),
        "Canonical column grid must pass clean! Got: {}",
        ch_audit
    );
    assert!(
        ch_audit["chinese_score"].as_i64().unwrap() >= 85,
        "Clean specialized Song hall should score >=85! Got: {}",
        ch_audit
    );

    // 3) Negative test: inject fake dark/light zebra roof painting AND an uncleaned crowded stray column!
    let mut w_bad = test_world();
    let bad_floor = w_bad.palette.get_or_insert("stone_bricks");
    let dark_tile = w_bad.palette.get_or_insert("black_concrete");
    let light_tile = w_bad.palette.get_or_insert("white_concrete");
    let bad_col = w_bad.palette.get_or_insert("stripped_mangrove_wood");
    for x in -14..=14 {
        for z in -10..=10 {
            w_bad.set_id(x, 10, z, bad_floor);
            // Flat zebra alternating black/white roof with NO wangban underneath!
            let id = if (x + z).rem_euclid(2) == 0 {
                dark_tile
            } else {
                light_tile
            };
            w_bad.set_id(x, 22, z, id);
        }
    }
    // Two awkwardly crowded columns only 2 blocks apart!
    for y in 11..=20 {
        w_bad.set_id(-6, y, -6, bad_col);
        w_bad.set_id(-4, y, -6, bad_col);
        w_bad.set_id(6, y, -6, bad_col);
        w_bad.set_id(-6, y, 6, bad_col);
        w_bad.set_id(6, y, 6, bad_col);
    }
    let bad_rep =
        run_chinese_audit(&w_bad, &json!({ "bounds": [-16, 10, -12, 16, 26, 12] })).unwrap();
    let codes: Vec<&str> = bad_rep["fixes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|f| f["code"].as_str())
        .collect();
    assert!(
        codes.contains(&"ROOF_COLOR_NOISE_ZEBRA"),
        "Must catch flat zebra color noise! Got: {:?}",
        codes
    );
    assert!(
        codes.contains(&"MISSING_WANGBAN_SHEATHING"),
        "Must catch missing wangban! Got: {:?}",
        codes
    );
    assert!(
        codes.contains(&"MESSY_COLUMN_GRID"),
        "Must catch crowded duplicate columns! Got: {:?}",
        codes
    );
}

#[test]
fn test_v111_scale_proportional_chinese_roof_defaults_and_thin_eave_audit() {
    // 1. Small pavilion (rx=7, rz=7 => min_span=14 <= 16) defaults to sleek thin eaves!
    let mut w_small = test_world();
    let res_small = build_east_asian_roof(
        &mut w_small,
        &json!({
            "era_profile": "jiangnan_southern",
            "roof_style": "cuanjian",
            "cx": 0, "y": 14, "cz": 0, "rx": 7, "rz": 7
        }),
    );
    assert_eq!(res_small["scale_tier"], "small_thin_eave");
    assert_eq!(res_small["double_rafter"], false);
    assert_eq!(res_small["rafter_structure"], false);
    assert!(res_small["trim_border_width"].as_f64().unwrap_or(9.0) <= 1.0);

    let audit_small =
        run_chinese_audit(&w_small, &json!({ "bounds": [-12, 8, -12, 12, 28, 12] })).unwrap();
    assert_eq!(
        audit_small["roof_carpentry"]["scale_tier"],
        "small_thin_eave"
    );
    let small_codes: Vec<&str> = audit_small["fixes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|f| f["code"].as_str())
        .collect();
    assert!(
        !small_codes.contains(&"MISSING_EAVE_RAFTERS"),
        "Small thin-eave pavilion must NOT be penalized for omitting heavy hall rafters! Got: {:?}",
        small_codes
    );

    // 2. Large monumental hall (rx=18, rz=16 => min_span=32 >= 29) engages full 5-layer double rafters!
    let mut w_big = test_world();
    let res_big = build_east_asian_roof(
        &mut w_big,
        &json!({
            "era_profile": "song_jin",
            "roof_style": "xieshan",
            "cx": 0, "y": 18, "cz": 0, "rx": 18, "rz": 16
        }),
    );
    assert_eq!(res_big["scale_tier"], "large_five_layer");
    assert_eq!(res_big["double_rafter"], true);
    assert_eq!(res_big["rafter_structure"], true);

    // 3. Passing custom `tile_full` + `trim_full` MUST auto-derive trim_slab/stair/ridge (zero green dark_prismarine bleed!)
    //    AND small pavilions MUST build a sleek ridge (max_y <= ridge_y + 2, zero 4-block chimney chiwen!).
    let mut w_custom = test_world();
    let res_custom = build_east_asian_roof(
        &mut w_custom,
        &json!({
            "era_profile": "song",
            "roof_style": "xieshan",
            "cx": 0, "y": 70, "cz": 0, "rx": 5, "rz": 5, "height": 5,
            "tile_full": "deepslate_tiles",
            "trim_full": "polished_deepslate"
        }),
    );
    let ridge_y = res_custom["ridge_y"].as_i64().unwrap() as i32;
    let b = w_custom.occupied_bounds().expect("custom roof bounds");
    assert!(
        b[4] <= ridge_y + 2,
        "Small pavilion ridge/chiwen must stay sleek (<= ridge_y+2={}), got max_y={}",
        ridge_y + 2,
        b[4]
    );
    for name in w_custom.palette.spec_to_id.keys() {
        assert!(
            !name.contains("dark_prismarine") && !name.contains("oxidized_cut_copper"),
            "Custom trim_full='polished_deepslate' must NOT bleed green preset block '{}'",
            name
        );
    }

    // 4. `jiangnan_southern` defaults to pure `jiangnan_ink` (zero green prismarine, zero red mangrove!)
    let mut w_jn = test_world();
    let _ = build_east_asian_roof(
        &mut w_jn,
        &json!({
            "era_profile": "jiangnan_southern",
            "roof_style": "xieshan",
            "cx": 0, "y": 70, "cz": 0, "rx": 8, "rz": 6
        }),
    );
    for name in w_jn.palette.spec_to_id.keys() {
        assert!(
            !name.contains("dark_prismarine") && !name.contains("mangrove"),
            "jiangnan_southern default palette must be pure ink-and-dark-wood, found '{}'",
            name
        );
    }
}

#[test]
fn test_v114_botanical_trees_never_trigger_false_enclosure_leaks_or_sealing() {
    let mut w = test_world();
    let grass = w.palette.get_or_insert("grass_block");
    let wall = w.palette.get_or_insert("white_concrete");
    for x in -28..=28 {
        for z in -28..=28 {
            w.set_id(x, 63, z, grass);
        }
    }
    // Build a compact watertight pavilion + curved East-Asian roof
    for x in -6..=6 {
        for z in -5..=5 {
            w.set_id(x, 64, z, wall);
            if x.abs() == 6 || z.abs() == 5 {
                for y in 65..=70 {
                    w.set_id(x, y, z, wall);
                }
            }
        }
    }
    let _ = build_east_asian_roof(
        &mut w,
        &json!({
            "era_profile": "jiangnan_southern",
            "roof_style": "xieshan",
            "cx": 0, "y": 71, "cz": 0, "rx": 8, "rz": 7, "watertight": true
        }),
    );
    // Plant willow, cherry, and autumn maple trees right next to the pavilion!
    let _ = crate::botanical::build_custom_tree_with_report(
        &mut w,
        &json!({ "x": 14, "y": 64, "z": 0, "species": "willow", "height": 11, "seed": 101 }),
    );
    let _ = crate::botanical::build_custom_tree_with_report(
        &mut w,
        &json!({ "x": -13, "y": 64, "z": -8, "species": "cherry", "height": 10, "seed": 303 }),
    );
    let _ = crate::botanical::build_custom_tree_with_report(
        &mut w,
        &json!({ "x": -13, "y": 64, "z": 9, "species": "maple", "height": 10, "seed": 404 }),
    );

    let (_, _, _) = seal_world_enclosure(
        &mut w,
        Some([-26, 63, -26, 26, 92, 26]),
        true,
        true,
        "spruce_planks",
    );
    let rep = run_enclosure_audit(&w, &json!({ "bounds": [-26, 63, -26, 26, 92, 26] })).unwrap();
    assert_eq!(
        rep["roof_pinhole_leaks"], 0,
        "Botanical trees must not trigger roof pinholes: {}",
        rep
    );
    assert_eq!(
        rep["wall_ceiling_seams"], 0,
        "Botanical trees must not trigger wall-ceiling seams: {}",
        rep
    );

    // Verify auto_seal placed ZERO spruce_planks anywhere inside the willow, cherry, or maple trees!
    let seal_id = w.palette.get_or_insert("spruce_planks");
    let mut tree_vandalized = 0usize;
    for x in -26i32..=26 {
        for z in -26i32..=26 {
            if x.abs() <= 9 && z.abs() <= 8 {
                continue; // pavilion footprint (real roof/corner sealing allowed here)
            }
            for y in 64..=92 {
                if w.get_id(x, y, z) == seal_id {
                    tree_vandalized += 1;
                }
            }
        }
    }
    assert_eq!(
        tree_vandalized, 0,
        "auto_seal must place 0 spruce_planks inside botanical tree crowns!"
    );
}

#[test]
fn test_east_asian_roof_tapered_concave_wingtips_no_boxy_corner_ears() {
    let mut w = test_world();
    let res = build_east_asian_roof(
        &mut w,
        &json!({
            "cx": 0, "y": 64, "cz": 0,
            "rx": 18, "rz": 11,
            "era_profile": "jiangnan_southern",
            "roof_style": "xieshan",
            "wing_flare": 3.5,
            "palette_preset": "song_grey_green_trim",
            "wind_bells": true
        }),
    );
    assert_eq!(res["ok"], true);
    let mut max_x = 0i32;
    let mut max_z = 0i32;
    for x in 18..=26 {
        for z in 11..=19 {
            for y in 63..=80 {
                if w.get_id(x, y, z) != 0 {
                    max_x = max_x.max(x);
                    max_z = max_z.max(z);
                }
            }
        }
    }
    assert!(
        max_x >= 20 && max_z >= 13,
        "Corner horn should sweep outward: max=({},{})",
        max_x,
        max_z
    );
    // Far off-diagonal square-ear cell `(max_x, rz)` MUST be empty (no giant square crab-claw box!)
    let mut off_diag_blocks = 0usize;
    for y in 62..=78 {
        if w.get_id(max_x, y, 11) != 0 {
            off_diag_blocks += 1;
        }
    }
    assert_eq!(
        off_diag_blocks, 0,
        "Far off-diagonal square-ear position ({}, y, 11) must be empty — no boxy crab-claw corner ears!",
        max_x
    );
    // Straight eave rim must stay smooth without sawtooth battlements
    let mut heights: Vec<i32> = Vec::new();
    for x in -8..=8 {
        let mut top_y = 0;
        for y in 63..=74 {
            if w.get_id(x, y, 11) != 0 {
                top_y = y;
            }
        }
        heights.push(top_y);
    }
    for pair in heights.windows(2) {
        assert!(
            (pair[0] - pair[1]).abs() <= 1,
            "Straight eave rim must stay smooth without sawtooth battlements: {:?}",
            heights
        );
    }
}

#[test]
fn test_enclosure_wide_hall_open_holes_safe_sealing_terracotta_and_watertight_dome() {
    // 1. Wide 42x12x42 yellow_terracotta hall (>32 span + terracotta, previously skipped by 16-block ray cap & autumn-tree bug!)
    let mut w = test_world();
    let terra = w.palette.get_or_insert("yellow_terracotta");
    let stone = w.palette.get_or_insert("stone_bricks");
    for x in -21..=21 {
        for z in -21..=21 {
            w.set_id(x, 64, z, stone);
            if x.abs() == 21 || z.abs() == 21 {
                for y in 65..=75 {
                    w.set_id(x, y, z, terra);
                }
            }
            // Roof at y=76 with a 3x3 open sky puncture right in the center!
            if x.abs() > 1 || z.abs() > 1 {
                w.set_id(x, 76, z, terra);
            }
        }
    }
    // Leave an intentional 1-block open window at (0, 68, 21) to ensure safe auto_seal_seams NEVER bricks it shut!
    w.set_id(0, 68, 21, 0);

    let before = run_enclosure_audit(&w, &json!({ "bounds": [-23, 64, -23, 23, 80, 23] })).unwrap();
    assert_eq!(
        before["roof_open_holes"].as_u64().unwrap(),
        9,
        "Wide 42x42 yellow_terracotta hall center 3x3 roof hole must be caught (not skipped as autumn tree or >32 span!): {}",
        before
    );
    assert_eq!(before["passed"], false);

    // Run surgical auto-seal: must seal ONLY the 9 open holes, NOT thicken the flat opaque roof (~1700 blocks)
    // and NOT brick shut the intentional 1-block window at (0, 68, 21)!
    let (r_sealed, s_sealed, _) = seal_world_enclosure(
        &mut w,
        Some([-23, 64, -23, 23, 80, 23]),
        true,
        true,
        "dark_oak_planks",
    );
    assert_eq!(
        r_sealed, 9,
        "Surgical auto_seal_roof must seal ONLY the 9 open holes, not thicken the flat roof (placed {})",
        r_sealed
    );
    assert_eq!(
        s_sealed, 0,
        "Surgical auto_seal_seams must NOT brick shut an intentional 1-block wall window (placed {})",
        s_sealed
    );
    assert_eq!(
        w.get_id(0, 68, 21),
        0,
        "Intentional 1-block window must remain open!"
    );
    assert_eq!(
        w.get_id(10, 75, 10),
        0,
        "Flat opaque roof underside must NOT be thickened!"
    );

    let after = run_enclosure_audit(&w, &json!({ "bounds": [-23, 64, -23, 23, 80, 23] })).unwrap();
    assert_eq!(after["roof_open_holes"].as_u64().unwrap(), 0);
    assert_eq!(
        after["passed"], true,
        "After sealing 9 holes, hall must pass cleanly: {}",
        after
    );

    // 2. Watertight `parametric_vault(vault_type="dome")` on an enclosed hall must have 0 dome springing leaks!
    let mut wd = test_world();
    let brick = wd.palette.get_or_insert("stone_bricks");
    for x in -10..=10 {
        for z in -10..=10 {
            wd.set_id(x, 64, z, brick);
            if x.abs() == 10 || z.abs() == 10 {
                for y in 65..=72 {
                    wd.set_id(x, y, z, brick);
                }
            }
            // Roof deck outside the circular dome drum (r=8)
            let dist = ((x * x + z * z) as f32).sqrt();
            if dist >= 7.5 {
                wd.set_id(x, 73, z, brick);
            }
        }
    }
    crate::arch_geom::build_parametric_vault(
        &mut wd,
        &json!({
            "vault_type": "dome", "cx": 0, "y": 73, "cz": 0,
            "w": 16, "d": 16, "h": 11, "spring_h": 0,
            "web": "oxidized_copper", "rib": "weathered_copper", "trim": "gold_block"
        }),
    );
    let d_rep = run_enclosure_audit(&wd, &json!({ "bounds": [-12, 64, -12, 12, 90, 12] })).unwrap();
    assert_eq!(
        d_rep["roof_open_holes"].as_u64().unwrap(),
        0,
        "Watertight dome must have 0 open holes: {}",
        d_rep
    );
    assert_eq!(
        d_rep["roof_pinhole_leaks"].as_u64().unwrap(),
        0,
        "Watertight dome springing must have 0 drum gaps: {}",
        d_rep
    );
    assert_eq!(
        d_rep["passed"], true,
        "Watertight dome hall must pass enclosure audit: {}",
        d_rep
    );

    // 3. Slab typo canonicalization (`half=top` -> `type=top`) + `audit_micro` floating-on-bottom-slab catch!
    let mut ws = test_world();
    let (canon_slab, _) = ws.palette.normalize_spec("mangrove_slab[half=top]");
    assert_eq!(canon_slab, "minecraft:mangrove_slab[type=top]");
    let top_slab = ws.palette.get_or_insert(&canon_slab);
    assert_eq!(ws.palette.vis(top_slab).shape, BlockShape::SlabTop);
    let bot_slab = ws.palette.get_or_insert("mangrove_slab[type=bottom]");
    let candle = ws.palette.get_or_insert("white_candle[candles=3]");
    ws.set_id(0, 64, 0, bot_slab);
    ws.set_id(0, 65, 0, candle);
    let (micro_bad, _) = crate::ops_geom::op_inspect_region(
        &mut ws,
        &json!({
            "mode": "audit_micro", "bounds": [-2, 63, -2, 2, 67, 2]
        }),
    )
    .unwrap();
    assert_eq!(
        micro_bad["unsupported_decor"].as_array().unwrap().len(),
        1,
        "Candle on bottom slab must be flagged: {}",
        micro_bad
    );
    ws.set_id(0, 64, 0, top_slab);
    let (micro_ok, _) = crate::ops_geom::op_inspect_region(
        &mut ws,
        &json!({
            "mode": "audit_micro", "bounds": [-2, 63, -2, 2, 67, 2]
        }),
    )
    .unwrap();
    assert_eq!(
        micro_ok["unsupported_decor"].as_array().unwrap().len(),
        0,
        "Candle on top slab must pass: {}",
        micro_ok
    );
}

#[test]
fn test_attachment_gravity_rules_and_eave_ornament_exemption() {
    let mut w = test_world();
    let stone = w.palette.get_or_insert("stone_bricks");
    for x in -6..=6 {
        for z in -6..=6 {
            w.set_id(x, 64, z, stone);
        }
    }
    // 1. Unsupported gravity block (floating sand) -> MUST be caught as GravitySupportBelow
    let sand = w.palette.get_or_insert("sand");
    w.set_id(0, 68, 0, sand);
    // Connect it horizontally to a pillar so 6-BFS alone wouldn't see it as detached!
    for y in 65..=68 {
        w.set_id(1, y, 0, stone);
    }
    // 2. Wall torch facing east requires solid block to its WEST (x-1); leave west empty!
    let wtorch = w.palette.get_or_insert("wall_torch[facing=east]");
    w.set_id(2, 67, 0, wtorch); // block is at x=1 (west!), so THIS one IS supported!
    w.set_id(-2, 67, 0, wtorch); // west (-3,67,0) is air -> UNSUPPORTED!
    // 3. Hanging lantern with air above -> UNSUPPORTED; hanging lantern beneath stone -> OK
    let hlantern = w.palette.get_or_insert("lantern[hanging=true]");
    w.set_id(0, 70, 2, hlantern); // air above -> UNSUPPORTED
    w.set_id(1, 69, 0, stone);
    w.set_id(1, 68, 1, stone);
    w.set_id(1, 67, 1, hlantern); // stone at (1,68,1) above -> SUPPORTED
    // 4. Vertical chain with air both above and below -> UNSUPPORTED
    let vchain = w.palette.get_or_insert("chain[axis=y]");
    w.set_id(-3, 68, 2, vchain);
    // 5. Wall banner facing north requires solid block to its SOUTH (z+1) -> air at z+1 -> UNSUPPORTED
    let wbanner = w.palette.get_or_insert("white_wall_banner[facing=north]");
    w.set_id(3, 67, 3, wbanner);

    let report = audit_block_attachments(&w, [-6, 64, -6, 6, 72, 6]);
    assert!(
        report.gravity_violations >= 1,
        "Must catch hanging sand attached only sideways: {:?}",
        report.violations
    );
    let rules: Vec<&str> = report.violations.iter().map(|v| v.rule.as_str()).collect();
    assert!(
        rules.contains(&"gravity_support_below"),
        "Missing gravity violation: {:?}",
        rules
    );
    assert!(
        rules.contains(&"wall_mounted_facing"),
        "Missing wall_torch/wall_banner violation: {:?}",
        rules
    );
    assert!(
        rules.contains(&"hanging_ceiling_support"),
        "Missing hanging lantern violation: {:?}",
        rules
    );
    assert!(
        rules.contains(&"chain_attachment"),
        "Missing floating chain violation: {:?}",
        rules
    );
    // Supported wall torch at (2,67,0) and supported hanging lantern at (1,67,1) MUST NOT be flagged
    assert!(
        !report.violations.iter().any(|v| v.pos == [2, 67, 0]),
        "Supported wall_torch falsely flagged"
    );
    assert!(
        !report.violations.iter().any(|v| v.pos == [1, 67, 1]),
        "Supported hanging lantern falsely flagged"
    );

    // 6. Diagonal cantilevered eave ornament (upturned slab tip diagonally off a roof corner) -> EXEMPTED!
    let mut we = test_world();
    let roof_st = we
        .palette
        .get_or_insert("deepslate_tile_stairs[facing=north]");
    let roof_sl = we.palette.get_or_insert("deepslate_tile_slab[type=bottom]");
    let plank = we.palette.get_or_insert("spruce_planks");
    for y in 64..=68 {
        we.set_id(0, y, 0, plank);
    }
    we.set_id(1, 68, 1, roof_st); // eave corner connected to pillar? Connect (1,68,0) too
    we.set_id(1, 68, 0, roof_st);
    // Place diagonal upturned corner tip at (2, 69, 2) touching (1, 68, 1) diagonally (not 6-connected!)
    we.set_id(2, 69, 2, roof_sl);
    let (fl, _) = crate::ops_geom::op_inspect_region(
        &mut we,
        &json!({
            "mode": "audit_floating", "bounds": [-2, 64, -2, 4, 72, 4], "auto_remove_max_size": 0
        }),
    )
    .unwrap();
    assert_eq!(
        fl["floating_clusters"].as_u64().unwrap(),
        0,
        "Diagonal eave corner slab tip should be exempted: {}",
        fl
    );
    assert!(
        fl["exempted_eave_ornaments"].as_u64().unwrap() >= 1,
        "Must record exempted diagonal eave ornament: {}",
        fl
    );
}
