use super::ledger::*;
use super::*;
use std::path::Path;

fn test_world() -> World {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    World::new(&assets)
}

#[test]
fn test_v120_retired_weak_query_detection_and_audit_craft_catches_prison_box() {
    // Public `?profile=weak` aliases are retired and never parsed into a live HTTP profile
    for alias in [
        "weak", "WEAK", "flash", "lite", "guided", "coach", "weak_ver",
    ] {
        assert!(
            McpProfile::is_retired_weak_query(Some(alias)),
            "Expected retired weak alias detection for '{alias}'"
        );
        assert_eq!(
            McpProfile::parse(Some(alias)),
            None,
            "Retired weak alias '{alias}' must never parse into an active public MCP profile"
        );
    }
    assert_eq!(
        McpProfile::parse(Some("progressive")),
        Some(McpProfile::Progressive)
    );
    assert_eq!(McpProfile::parse(Some("full")), Some(McpProfile::Full));
    assert!(!McpProfile::is_retired_weak_query(Some("progressive")));
    assert!(!McpProfile::is_retired_weak_query(Some("full")));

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
    let w = test_world();
    let ledger = WeakLedger::new();
    let res = ledger.enforce_export_gate(
        &w,
        "bypass_attempt_world",
        &json!({ "bypass_craft_gate": true }),
    );
    assert!(
        res.is_err(),
        "Passing bypass_craft_gate=true must NEVER bypass Pure-TCP craft gate!"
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
    crate::ops::op_build_structure(
        &mut w,
        &json!({
            "kind": "tree", "x": -14, "y": 65, "z": -8, "species": "birch", "height": 8, "seed": 22
        }),
    )
    .unwrap();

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
    assert!(!progressive_server_instructions().contains("objective"));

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
    let rep = run_craft_audit_with_options(&w, &json!({ "include_score": true }), false).unwrap();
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
        summary.starts_with("结构：") && summary.contains("项阻断") && summary.contains("项建议"),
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

#[test]
fn test_audit_craft_physical_only_suppresses_aesthetic_advisories_keeps_physical_gates() {
    let mut w = test_world();
    let _ = crate::ops::op_sculpt_terrain(
        &mut w,
        &json!({ "cx": 0, "cz": 0, "rx": 18, "rz": 18, "profile": "flat", "base_y": 63 }),
    );
    crate::ops::op_build_structure(
        &mut w,
        &json!({
            "kind": "hall_box", "cx": 0, "y": 64, "cz": 0,
            "w": 13, "h": 9, "d": 11, "preset": "livable",
            "wall": "stone_bricks", "trim": "deepslate_bricks",
            "door_side": "south", "arch_door": "semicircle", "detail_level": "high"
        }),
    )
    .unwrap();
    w.record_part_from_last_tx("minimal_hall", "build_structure", "hall_box");

    // Default audit emits optional aesthetic/style advisories (e.g. foliage/overhang/weathering)
    let rep_default = run_craft_audit(&w, &json!({})).unwrap();
    let default_adv_len = rep_default["advisories"]
        .as_array()
        .map(|a| a.len())
        .unwrap_or(0);
    assert!(
        default_adv_len >= 1,
        "Expected at least 1 optional advisory on bare hall: {}",
        rep_default
    );

    // `physical_only: true` suppresses all non-blocking aesthetic proxy advisories
    let rep_phys = run_craft_audit(&w, &json!({ "physical_only": true })).unwrap();
    assert_eq!(rep_phys["physical_only"], json!(true));
    assert_eq!(rep_phys["scoring_model"], json!("physical_gates_only"));
    assert_eq!(rep_phys["advisories"].as_array().unwrap().len(), 0);
    assert_eq!(
        rep_phys["advisories_suppressed"].as_u64().unwrap(),
        default_adv_len as u64
    );

    // Physical blocking defects (floating masonry) MUST still be caught in `physical_only: true`!
    w.begin_tx("inject_float", false);
    let sb = w.palette.get_or_insert("stone_bricks");
    w.set_id(0, 82, 0, sb);
    w.set_id(1, 82, 0, sb);
    let _ = w.commit_tx();

    let rep_float = run_craft_audit(&w, &json!({ "physical_only": true })).unwrap();
    assert_eq!(rep_float["physical_gates_passed"], json!(false));
    assert_eq!(rep_float["advisories"].as_array().unwrap().len(), 0);
    let codes: Vec<&str> = rep_float["blocking_defects"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d["code"].as_str())
        .collect();
    assert!(
        codes.contains(&"FLOATING_BLOCKS"),
        "physical_only must still enforce FLOATING_BLOCKS: {:?}",
        codes
    );

    // Human-approved revision-pinned waiver clears appealed false-positive gate ONLY at exact revision!
    let rev_at_approval = w.revision;
    w.audit_waiver = Some(crate::world::AuditWaiver {
        decision_id: "dec-appeal-1".into(),
        world_revision: rev_at_approval,
        waived_codes: vec!["FLOATING_BLOCKS".into()],
        evidence_views: vec!["front.png".into(), "back.png".into()],
        model_rationale: "Verified intentional floating lantern arch across front & back views"
            .into(),
        reviewer_note: "Human confirmed multiview renders look intentional".into(),
        approved_by: "human_studio".into(),
        approved_at: 1_700_000_000,
    });
    let rep_waived = run_craft_audit(&w, &json!({ "physical_only": true })).unwrap();
    assert_eq!(rep_waived["verdict"], json!("PASS"));
    assert_eq!(rep_waived["export_allowed"], json!(true));
    assert_eq!(rep_waived["waiver_active"], json!(true));
    assert_eq!(rep_waived["waiver_expired"], json!(false));
    assert_eq!(rep_waived["waived_defects"].as_array().unwrap().len(), 1);
    assert!(rep_waived.get("audit_waiver").is_some());

    // Editing ANY single voxel after human approval increments `revision` and MUST expire the waiver immediately!
    w.begin_tx("sneak_edit", false);
    w.set_id(2, 64, 0, sb);
    let _ = w.commit_tx();
    assert_ne!(w.revision, rev_at_approval);

    let rep_expired = run_craft_audit(&w, &json!({ "physical_only": true })).unwrap();
    assert_eq!(rep_expired["waiver_active"], json!(false));
    assert_eq!(rep_expired["waiver_expired"], json!(true));
    assert_eq!(rep_expired["export_allowed"], json!(false));
    assert_eq!(rep_expired["physical_gates_passed"], json!(false));
}
