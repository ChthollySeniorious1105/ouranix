use super::*;
use std::path::Path;

fn test_world() -> World {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new(&assets);
    w.begin_tx("init_ground", false);
    let grass = w.palette.get_or_insert("grass_block");
    let dirt = w.palette.get_or_insert("dirt");
    for x in -32..=32 {
        for z in -32..=32 {
            w.set_id(x, 63, z, dirt);
            w.set_id(x, 64, z, grass);
        }
    }
    w.commit_tx();
    w
}

#[test]
fn test_v114_botanical_trees_persistent_skeletons_and_species_variety() {
    let mut w = test_world();
    w.begin_tx("trees", false);
    let r_pine = build_custom_tree_with_report(
        &mut w,
        &json!({ "x": -12, "y": 65, "z": -8, "species": "迎客松", "h": 11, "seed": 101 }),
    );
    let r_willow = build_custom_tree_with_report(
        &mut w,
        &json!({ "x": 12, "y": 65, "z": -8, "species": "垂柳", "h": 11, "seed": 202 }),
    );
    let r_cherry = build_custom_tree_with_report(
        &mut w,
        &json!({ "x": -12, "y": 65, "z": 12, "species": "cherry", "h": 10, "seed": 303 }),
    );
    let r_maple = build_custom_tree_with_report(
        &mut w,
        &json!({ "x": 12, "y": 65, "z": 12, "species": "红枫", "h": 10, "seed": 404 }),
    );
    let r_bamboo = build_custom_tree_with_report(
        &mut w,
        &json!({ "x": 0, "y": 65, "z": 0, "species": "bamboo_grove", "h": 9, "seed": 505 }),
    );
    w.commit_tx();

    assert_eq!(r_pine["species"], "bonsai_pine");
    assert_eq!(r_willow["species"], "willow");
    assert_eq!(r_cherry["species"], "cherry");
    assert_eq!(r_maple["species"], "maple");
    assert_eq!(r_bamboo["species"], "bamboo_grove");

    for (lbl, rep) in [
        ("pine", &r_pine),
        ("willow", &r_willow),
        ("cherry", &r_cherry),
        ("maple", &r_maple),
    ] {
        assert!(
            rep["wood_blocks"].as_u64().unwrap() >= 15,
            "{} should have real wood skeleton: {}",
            lbl,
            rep
        );
        assert!(
            rep["leaf_blocks"].as_u64().unwrap() >= 60,
            "{} should have sculpted foliage: {}",
            lbl,
            rep
        );
    }
    assert!(r_bamboo["culms"].as_u64().unwrap() >= 6);

    // Verify EVERY placed *_leaves block carries `persistent=true` so leaves NEVER decay in survival MC!
    let mut leaf_total = 0usize;
    for x in -28..=28 {
        for z in -28..=28 {
            for y in 65..=92 {
                let id = w.get_id(x, y, z);
                if id != 0 {
                    let vis = w.palette.vis(id);
                    if vis.base_name.ends_with("_leaves") {
                        leaf_total += 1;
                        assert!(
                            vis.full_spec.contains("persistent=true"),
                            "Leaf at [{},{},{}] missing persistent=true: {}",
                            x,
                            y,
                            z,
                            vis.full_spec
                        );
                    }
                }
            }
        }
    }
    assert!(
        leaf_total >= 400,
        "Expected >=400 persistent leaf blocks across 4 trees, got {}",
        leaf_total
    );
}

#[test]
fn test_v114_garden_rock_waterfall_path_and_bridge_solvers() {
    let mut w = test_world();
    w.begin_tx("landscape", false);
    let r_rock = build_garden_rock_with_report(
        &mut w,
        &json!({ "x": -14, "y": 65, "z": -14, "style": "taihu", "h": 9, "mini_pine": true, "seed": 77 }),
    );
    let r_wf = build_waterfall_with_report(
        &mut w,
        &json!({ "x": 14, "z": -14, "y_top": 76, "y_bot": 64, "width": 4, "facing": "south", "tiers": 2, "seed": 88 }),
    );
    let r_path = build_garden_path_with_report(
        &mut w,
        &json!({ "x0": -16, "z0": 8, "x1": 16, "z1": 8, "width": 3, "style": "flagstone", "lanterns": true }),
    );
    let r_br = build_garden_bridge_with_report(
        &mut w,
        &json!({ "cx": 0, "y": 64, "cz": 18, "length": 15, "width": 4, "style": "stone_arch" }),
    );
    let r_zz = build_garden_bridge_with_report(
        &mut w,
        &json!({ "cx": 0, "y": 64, "cz": -2, "length": 13, "width": 3, "style": "zigzag_bridge" }),
    );
    w.commit_tx();

    assert!(r_rock["blocks_placed"].as_u64().unwrap() >= 60);
    assert!(
        r_rock["taihu_cavities_carved"].as_u64().unwrap() >= 1,
        "Taihu rock should carve real erosion holes: {}",
        r_rock
    );
    assert!(r_wf["blocks_placed"].as_u64().unwrap() >= 120);
    assert!(r_path["cells_paved"].as_u64().unwrap() >= 50);
    assert!(r_br["blocks_placed"].as_u64().unwrap() >= 60);
    assert!(r_zz["blocks_placed"].as_u64().unwrap() >= 40);
}

#[test]
fn test_botanical_seeded_determinism_and_seed_variation() {
    let build_scene = |seed_base: u64| -> String {
        let mut w = test_world();
        w.begin_tx("botanical_det", false);
        build_custom_tree_with_report(
            &mut w,
            &json!({ "x": -10, "y": 65, "z": -6, "species": "bonsai_pine", "h": 10, "seed": seed_base }),
        );
        build_custom_tree_with_report(
            &mut w,
            &json!({ "x": 10, "y": 65, "z": -6, "species": "willow", "h": 10, "seed": seed_base + 1 }),
        );
        build_custom_tree_with_report(
            &mut w,
            &json!({ "x": 0, "y": 65, "z": 10, "species": "cherry", "h": 9, "seed": seed_base + 2 }),
        );
        build_garden_rock_with_report(
            &mut w,
            &json!({ "x": -6, "y": 65, "z": 8, "style": "taihu", "h": 7, "seed": seed_base + 3 }),
        );
        w.commit_tx();
        crate::recipe::compute_world_voxel_sha256(&w)
    };

    let h1 = build_scene(4242);
    let h2 = build_scene(4242);
    let h3 = build_scene(9876);
    assert_eq!(
        h1, h2,
        "Identical botanical seeds must yield bit-identical world SHA-256"
    );
    assert_ne!(
        h1, h3,
        "Distinct botanical seeds must produce genuinely distinct silhouettes"
    );
}

#[test]
fn test_bridge_styles_axes_and_path_variants() {
    let mut w = test_world();
    w.begin_tx("bridges_and_paths", false);
    let r_timber_z = build_garden_bridge_with_report(
        &mut w,
        &json!({ "cx": -14, "y": 64, "cz": 0, "length": 13, "width": 3, "axis": "z", "style": "timber_arch" }),
    );
    let r_stone_x = build_garden_bridge_with_report(
        &mut w,
        &json!({ "cx": 12, "y": 64, "cz": 0, "length": 11, "width": 4, "axis": "x", "style": "stone_arch" }),
    );
    let r_boardwalk = build_garden_path_with_report(
        &mut w,
        &json!({ "x0": -18, "z0": -16, "x1": 18, "z1": -16, "width": 3, "style": "wooden_boardwalk", "lanterns": true }),
    );
    let r_cobble = build_garden_path_with_report(
        &mut w,
        &json!({ "x0": -18, "z0": 16, "x1": 18, "z1": 16, "width": 3, "style": "cobble", "lanterns": true }),
    );
    w.commit_tx();

    assert_eq!(r_timber_z["style"], "timber_arch");
    assert_eq!(r_timber_z["axis"], "z");
    assert!(r_timber_z["blocks_placed"].as_u64().unwrap() >= 45);
    assert_eq!(r_stone_x["style"], "stone_arch");
    assert_eq!(r_stone_x["axis"], "x");
    assert!(r_stone_x["blocks_placed"].as_u64().unwrap() >= 50);
    assert_eq!(r_boardwalk["style"], "wooden_boardwalk");
    assert!(r_boardwalk["cells_paved"].as_u64().unwrap() >= 50);
    assert!(r_boardwalk["lanterns_placed"].as_u64().unwrap() >= 1);
    assert_eq!(r_cobble["style"], "cobble");
    assert!(r_cobble["cells_paved"].as_u64().unwrap() >= 50);
}

#[test]
fn test_waterfall_places_water_and_stays_bounded() {
    let mut w = test_world();
    w.begin_tx("wf_check", false);
    let rep = build_waterfall_with_report(
        &mut w,
        &json!({ "x": 0, "z": 0, "y_top": 74, "y_bot": 64, "width": 4, "facing": "south", "tiers": 2, "seed": 19 }),
    );
    w.commit_tx();
    assert!(rep["blocks_placed"].as_u64().unwrap() >= 100);

    let mut water_in_bounds = 0usize;
    let mut rock_blocks = 0usize;
    for x in -14..=14 {
        for z in -14..=14 {
            for y in 63..=78 {
                let id = w.get_id(x, y, z);
                if id == 0 {
                    continue;
                }
                let bn = w.palette.vis(id).base_name.as_str();
                if bn == "water" {
                    water_in_bounds += 1;
                } else if bn.contains("stone")
                    || bn.contains("andesite")
                    || bn.contains("cobblestone")
                {
                    rock_blocks += 1;
                }
            }
        }
    }
    assert!(
        water_in_bounds >= 20,
        "Waterfall must emit continuous water blocks, got {water_in_bounds}"
    );
    assert!(
        rock_blocks >= 40,
        "Waterfall must build stone cliff backdrop & basin, got {rock_blocks}"
    );
    // Far perimeter must remain uncontaminated by water
    for x in [-28, 28] {
        for z in -28..=28 {
            let id = w.get_id(x, 65, z);
            assert_ne!(
                if id == 0 {
                    ""
                } else {
                    w.palette.vis(id).base_name.as_str()
                },
                "water",
                "Waterfall water must not leak to perimeter ({x}, 65, {z})"
            );
        }
    }
}
