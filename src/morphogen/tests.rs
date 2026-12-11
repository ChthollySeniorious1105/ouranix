use super::*;
use crate::macro_arch::build_site_grounding;
use crate::world::World;
use std::path::PathBuf;

fn sample_valid_spec() -> Value {
    json!({
        "spec_version": "1.0",
        "seed": 20261203,
        "project_name": "taiga_onsen_inn",
        "function": ["dwelling", "bathhouse"],
        "style_vec": {
            "era": "premodern",
            "region": "east_asian",
            "construction": "timber",
            "ornament_density": 0.45,
            "color_temperature": "cool",
            "roughness": "weathered",
            "mass_ratio": { "h_w": 0.55, "w_d": 1.8 },
            "eave_depth_ratio": 0.32,
            "roof_pitch_deg": 32,
            "opening_density": 0.22
        },
        "scale": { "footprint_m2": 220, "floors": 2, "max_height_blocks": 22, "modules": 5 },
        "site": {
            "biome": "taiga",
            "slope_pct": 18,
            "slope_shape": "concave",
            "water_distance_blocks": 40,
            "prevailing_wind": "NW",
            "terrain_overrides": { "keep_volume": true, "max_cut_blocks": 4, "drain_target": "water" }
        },
        "perception_targets": {
            "recognition_equivalence": 0.8,
            "aesthetic_transcendence": 0.8,
            "habitability": 0.7,
            "closure_ratio_target": 0.2,
            "occlusion_ratio_target": 0.3
        },
        "constraints": {
            "vanilla_materials_only": true,
            "no_redstone": true,
            "max_blocks": 200000,
            "max_generation_ms": 30000
        },
        "optional_modules": {
            "optical_refinement": false,
            "settlement_layout": true,
            "interior": true,
            "ruin_mode": false
        }
    })
}

fn make_world(slope: f32) -> World {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new(&assets);
    w.reset("test_morphogen".into(), -16, 255);
    let stone = w.palette.get_or_insert("stone");
    let grass = w.palette.get_or_insert("grass_block");
    for z in -36..=44 {
        for x in -36..=36 {
            let sy = (64.0 + z as f32 * slope).round() as i32;
            for y in 44..sy {
                w.set_id(x, y, z, stone);
            }
            w.set_id(x, sy, z, grass);
        }
    }
    w
}

#[test]
fn test_v110_schema_validation_exact_error_paths() {
    // 1. Canonical §10.4 example passes with 0 errors and optical_refinement=false
    let ok = validate_building_spec(&sample_valid_spec())
        .expect("Canonical example must validate cleanly");
    assert!(!ok.optical_refinement);
    assert_eq!(ok.seed, 20261203);

    // 2. Exact §10.5 rejection tests: invalid function, slope_pct > 100, missing roof_pitch_deg!
    let mut bad = sample_valid_spec();
    bad["function"][0] = json!("castle");
    bad["site"]["slope_pct"] = json!(130);
    bad["style_vec"]
        .as_object_mut()
        .unwrap()
        .remove("roof_pitch_deg");
    let errs = validate_building_spec(&bad).unwrap_err();
    let paths: Vec<&str> = errs.iter().map(|e| e.path.as_str()).collect();
    assert!(
        paths.contains(&"/function/0"),
        "Expected /function/0 error, got {:?}",
        paths
    );
    assert!(
        paths.contains(&"/site/slope_pct"),
        "Expected /site/slope_pct error, got {:?}",
        paths
    );
    assert!(
        paths.contains(&"/style_vec"),
        "Expected /style_vec missing roof_pitch_deg, got {:?}",
        paths
    );
}

#[test]
fn test_v110_morphogen_e2e_determinism_perception_and_lynch() {
    let spec = sample_valid_spec();
    let mut w1 = make_world(0.12);
    let mut w2 = make_world(0.12);
    let req = json!({ "mode": "build", "spec": spec, "target": { "origin": [0, 66, 0] } });
    let r1 = run_morphogen_spec(&mut w1, &req);
    let r2 = run_morphogen_spec(&mut w2, &req);
    assert_eq!(r1["ok"], true, "r1 failed: {}", r1);
    assert_eq!(
        r1["deterministic_hash"], r2["deterministic_hash"],
        "Same seed must produce identical region hash!"
    );
    assert!(r1["stats"]["block_count"].as_u64().unwrap() > 400);
    assert!(
        r1["lynch_five_elements"]["legibility_score"]
            .as_i64()
            .unwrap()
            >= 60
    );
    assert_eq!(r1["report"]["optical_refinement_applied"], false);

    // Verify all 18 hillside grounding techniques execute cleanly on fresh sloped terrain!
    for tech in [
        "tai",
        "tiao",
        "diao",
        "po",
        "tuo",
        "suo",
        "kao",
        "kua",
        "jia",
        "cuo",
        "fen",
        "lian",
        "zhuan",
        "zuan",
        "tui",
        "rang",
        "diao_layer",
        "pa",
    ] {
        let mut wg = make_world(0.28);
        let gr = build_site_grounding(
            &mut wg,
            &json!({
                "x0": -6, "z0": -6, "x1": 6, "z1": 6, "floor_y": 68, "technique": tech, "style": "jiangnan"
            }),
        );
        assert_eq!(gr["kind"], "site_grounding", "Technique {} failed", tech);
        assert!(
            gr["earthwork"]["fill_blocks"].as_u64().unwrap() > 10,
            "Technique {} placed too few blocks",
            tech
        );
    }
}

#[test]
fn test_v110_three_tier_tree_upgrade_and_optical_toggle() {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp_mods = std::env::temp_dir().join("ouranix_test_v110_mods");
    let tmp_lib = std::env::temp_dir().join("ouranix_test_v110_lib");
    let _ = std::fs::remove_dir_all(&tmp_lib);
    let _ = std::fs::create_dir_all(&tmp_mods);
    let _ = std::fs::create_dir_all(&tmp_lib);

    // 1. Level-1 7 orthogonal dimensions (`by_terrain` + `by_culture` + `morph_family`)
    let mods = crate::mods::ModRegistry::init(assets.clone(), tmp_mods);
    let idx = crate::affordance::get_or_build_index(&mods, &assets, &tmp_lib);
    let root_toc = crate::affordance::query_affordance_tree(
        &idx,
        &crate::affordance::AffordanceQuery {
            scope: "vanilla".into(),
            tree_path: Some("".into()),
            depth: 2,
            ..Default::default()
        },
    );
    let dims: Vec<&str> = root_toc["tree"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|n| n["path"].as_str())
        .collect();
    assert!(
        dims.contains(&"by_terrain"),
        "Missing L1 by_terrain dim: {:?}",
        dims
    );
    assert!(
        dims.contains(&"by_culture"),
        "Missing L1 by_culture dim: {:?}",
        dims
    );
    assert!(
        idx.entries
            .iter()
            .all(|e| !e.morph_family.is_empty() && !e.terrain_tags.is_empty())
    );

    // 2. Level-2 350+ recipes, 18 branches (Jiangnan, Mediterranean, Nordic, Classical, Pragmatic Cues) + Atom rc/joints
    let all_l2 = crate::micro_details::all_detail_recipes_with_assets(Some(&assets), &tmp_lib);
    assert!(
        all_l2.len() >= 350,
        "Expected >=350 L2 recipes, got {}",
        all_l2.len()
    );
    assert!(all_l2.iter().all(|r| r.rc > 0.0
        && !r.joints.is_empty()
        && !r.support_need.is_empty()
        && !r.gestalt_strategy.is_empty()));
    assert!(
        all_l2
            .iter()
            .any(|r| r.tree_path.starts_with("east_asian_arch/jiangnan/"))
    );
    assert!(
        all_l2
            .iter()
            .any(|r| r.tree_path.starts_with("mediterranean_arch/"))
    );
    assert!(
        all_l2
            .iter()
            .any(|r| r.tree_path.starts_with("nordic_alpine/"))
    );
    assert!(
        all_l2
            .iter()
            .any(|r| r.tree_path.starts_with("pragmatic_cues/"))
    );

    // 3. Level-3 Starter Seeds install cleanly with 3-level tree_paths & sockets
    let mut lib = crate::library::AssetLibrary::init(tmp_lib.clone(), assets.clone(), Some(&mods));
    let seeded = lib.install_starter_seeds(Some(&mods), true).unwrap();
    assert_eq!(seeded.len(), 6);
    assert!(
        seeded
            .iter()
            .any(|a| a.tree_path == "buildings/jiangnan/waterfront_pavilion")
    );
    assert!(
        seeded
            .iter()
            .any(|a| a.tree_path == "landscape/pragmatic/framed_prospect_gate")
    );

    // 4. Optional `optical_refinement` toggles camber cleanly when opted-in
    let mut spec_opt = sample_valid_spec();
    spec_opt["optional_modules"]["optical_refinement"] = json!(true);
    let mut w_opt = make_world(0.05);
    let r_opt = run_morphogen_spec(
        &mut w_opt,
        &json!({ "mode": "build", "spec": spec_opt, "target": { "origin": [0, 66, 0] } }),
    );
    assert_eq!(r_opt["report"]["optical_refinement_applied"], true);

    let _ = std::fs::remove_dir_all(&tmp_lib);
}
