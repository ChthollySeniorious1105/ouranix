use super::*;
use std::path::PathBuf;

#[test]
fn test_level1_faceted_tree_and_per_face_affordances() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let assets = root.join("assets");
    let tmp_mods = std::env::temp_dir().join("ouranix_test_aff_mods");
    let tmp_lib = std::env::temp_dir().join("ouranix_test_aff_lib");
    let _ = fs::create_dir_all(&tmp_mods);
    let _ = fs::create_dir_all(&tmp_lib);
    let mods = ModRegistry::init(assets.clone(), tmp_mods.clone());
    let idx = get_or_build_index(&mods, &assets, &tmp_lib);

    assert!(
        idx.entries.len() >= 800,
        "Expected >=800 vanilla blocks indexed, got {}",
        idx.entries.len()
    );

    // 1. Root tree TOC returns all 5 top-level orthogonal dimensions!
    let root_res = query_affordance_tree(
        &idx,
        &AffordanceQuery {
            scope: "vanilla".into(),
            tree_path: Some("".into()),
            depth: 2,
            ..Default::default()
        },
    );
    let top_paths: Vec<&str> = root_res["tree"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|n| n["path"].as_str())
        .collect();
    assert!(top_paths.contains(&"by_role"));
    assert!(top_paths.contains(&"by_shape"));
    assert!(top_paths.contains(&"by_face"));
    assert!(top_paths.contains(&"by_color"));
    assert!(top_paths.contains(&"by_scale"));

    // 2. Drill down into single-face hidden texture goldmine: empty_shelf -> loom & chiseled_bookshelf!
    let shelf_res = query_affordance_tree(
        &idx,
        &AffordanceQuery {
            scope: "vanilla".into(),
            tree_path: Some("by_role/surface_face/empty_shelf".into()),
            ..Default::default()
        },
    );
    let shelf_ids: Vec<&str> = shelf_res["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|b| b["id"].as_str())
        .collect();
    assert!(
        shelf_ids.contains(&"minecraft:loom"),
        "Expected loom in empty_shelf, got {:?}",
        shelf_ids
    );
    assert!(shelf_ids.contains(&"minecraft:chiseled_bookshelf"));

    // 3. Scale-tagged corbel bracket lookup finds grindstone at micro|standard!
    let corbel_res = query_affordance_tree(
        &idx,
        &AffordanceQuery {
            scope: "vanilla".into(),
            tree_path: Some("by_role/structural/corbel_bracket".into()),
            scale: Some("micro".into()),
            ..Default::default()
        },
    );
    let corbel_ids: Vec<&str> = corbel_res["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|b| b["id"].as_str())
        .collect();
    assert!(
        corbel_ids.contains(&"minecraft:grindstone"),
        "Expected grindstone in micro corbel_bracket"
    );

    // 4. Single-face bottom exposure finds barrel & smoker & smithing_table!
    let bot_res = query_affordance_tree(
        &idx,
        &AffordanceQuery {
            scope: "vanilla".into(),
            exposed_face: Some("bottom".into()),
            ..Default::default()
        },
    );
    let bot_ids: Vec<&str> = bot_res["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|b| b["id"].as_str())
        .collect();
    assert!(bot_ids.contains(&"minecraft:barrel"));
    assert!(bot_ids.contains(&"minecraft:smoker"));

    let _ = fs::remove_dir_all(&tmp_mods);
    let _ = fs::remove_dir_all(&tmp_lib);
}

#[test]
fn test_v107_affordance_fallbacks_all_pillars() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let assets = root.join("assets");
    let tmp_mods = std::env::temp_dir().join("ouranix_test_v107_aff_mods");
    let tmp_lib = std::env::temp_dir().join("ouranix_test_v107_aff_lib");
    let _ = fs::remove_dir_all(&tmp_mods);
    let _ = fs::remove_dir_all(&tmp_lib);
    let _ = fs::create_dir_all(&tmp_mods);
    let _ = fs::create_dir_all(&tmp_lib);

    // Item 8: Per-entry tolerant external JSON (1 valid + 2 malformed entries!)
    let custom_json = json!({
        "entries": [
            {
                "id": "minecraft:emerald_block",
                "name_zh": "翡翠装饰主石",
                "metaphors": [
                    {
                        "role": "carved_relief",
                        "label_zh": "翡翠镶嵌徽章砖",
                        "label_en": "jade_inlay_medallion",
                        "scale": "standard",
                        "fits_span": "1x1"
                    }
                ],
                "tree_paths": ["by_role/surface_face/carved_relief"],
                "tags": ["jade_inlay_custom_test"]
            },
            { "id": 12345, "name_zh": "broken_type" },
            "not_even_an_object"
        ]
    });
    fs::write(
        tmp_lib.join("custom_affordances.json"),
        serde_json::to_string_pretty(&custom_json).unwrap(),
    )
    .unwrap();

    let mods = ModRegistry::init(assets.clone(), tmp_mods.clone());
    let idx = get_or_build_index(&mods, &assets, &tmp_lib);

    // Verify Item 8: valid emerald_block patch loaded despite malformed sibling entries!
    let em_idx = *idx
        .by_id
        .get("minecraft:emerald_block")
        .expect("emerald_block indexed");
    assert!(
        idx.entries[em_idx]
            .tags
            .iter()
            .any(|t| t == "jade_inlay_custom_test"),
        "Expected valid custom_affordances entry to survive malformed siblings"
    );

    // Item 1a: Fuzzy tree_path resolution (tail shorthand & typo!)
    let fuzzy1 = query_affordance_tree(
        &idx,
        &AffordanceQuery {
            scope: "vanilla".into(),
            tree_path: Some("corbel_bracket".into()),
            ..Default::default()
        },
    );
    assert_eq!(fuzzy1["resolved_path"], "by_role/structural/corbel_bracket");
    assert!(fuzzy1["total_matched"].as_u64().unwrap_or(0) > 0);

    let fuzzy2 = query_affordance_tree(
        &idx,
        &AffordanceQuery {
            scope: "vanilla".into(),
            tree_path: Some("by_role/structural/corbel_braket".into()),
            ..Default::default()
        },
    );
    assert_eq!(fuzzy2["resolved_path"], "by_role/structural/corbel_bracket");

    // Item 1b: Progressive constraint relaxation (never empty dead-end!)
    let relaxed = query_affordance_tree(
        &idx,
        &AffordanceQuery {
            scope: "vanilla".into(),
            tree_path: Some("by_role/surface_face/empty_shelf".into()),
            scale: Some("grand".into()),
            color: Some("purple".into()),
            exposed_face: Some("bottom".into()),
            ..Default::default()
        },
    );
    assert!(
        relaxed["total_matched"].as_u64().unwrap_or(0) > 0,
        "Expected progressive relaxation to recover non-empty results"
    );
    assert!(
        relaxed["relaxed_filters"]
            .as_array()
            .is_some_and(|a| !a.is_empty()),
        "Expected relaxed_filters to report relaxed constraints, got {:?}",
        relaxed
    );

    // Item 2: Bilingual synonym bridge + AND -> OR fallback
    let syn_res = query_affordance_tree(
        &idx,
        &AffordanceQuery {
            scope: "vanilla".into(),
            query: Some("水龙头".into()),
            ..Default::default()
        },
    );
    let syn_ids: Vec<&str> = syn_res["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|b| b["id"].as_str())
        .collect();
    assert!(
        syn_ids.contains(&"minecraft:lever") || syn_ids.contains(&"minecraft:tripwire_hook"),
        "Expected faucet synonym to recall lever/tripwire_hook, got {:?}",
        syn_ids
    );

    let or_res = query_affordance_tree(
        &idx,
        &AffordanceQuery {
            scope: "vanilla".into(),
            query: Some("牛腿 绝对不存在的占位词xyz".into()),
            ..Default::default()
        },
    );
    assert_eq!(or_res["query_match_mode"], "or_fallback");
    assert!(or_res["total_matched"].as_u64().unwrap_or(0) > 0);

    // Item 3: Material family auto-inheritance (waxed copper, glazed terracotta, stained glass, 12 woods)
    for id in [
        "minecraft:waxed_weathered_copper_grate",
        "minecraft:blue_glazed_terracotta",
        "minecraft:magenta_stained_glass_pane",
        "minecraft:cherry_trapdoor",
        "minecraft:stripped_mangrove_log",
        "minecraft:bamboo_hanging_sign",
    ] {
        if let Some(&ei) = idx.by_id.get(id) {
            let e = &idx.entries[ei];
            assert!(
                !e.metaphors.is_empty(),
                "Expected material family inheritance to populate metaphors for {}",
                id
            );
        }
    }
    if let Some(&ei) = idx.by_id.get("minecraft:blue_glazed_terracotta") {
        assert!(
            !idx.entries[ei].exposed_face_tips.is_empty(),
            "Expected glazed_terracotta to have 4-tile rotational floor face tip"
        );
    }

    // Item 4: MC 1.20.1 compatibility filter blocks post-1.20.1 blocks & reports version_fallbacks!
    let v120 = query_affordance_tree(
        &idx,
        &AffordanceQuery {
            scope: "vanilla".into(),
            query: Some("grate".into()),
            mc_version: Some(McVersion::V1_20_1),
            ..Default::default()
        },
    );
    let v120_ids: Vec<&str> = v120
        .get("blocks")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|b| b["id"].as_str()).collect())
        .unwrap_or_default();
    assert!(
        !v120_ids.contains(&"minecraft:copper_grate"),
        "MC 1.20.1 query must not recommend copper_grate!"
    );
    assert!(
        v120["version_fallbacks"]
            .as_array()
            .is_some_and(|a| !a.is_empty()),
        "Expected version_fallbacks when post-1.20.1 blocks were filtered"
    );

    // Item 5: Gravity flag accuracy
    assert!(block_has_gravity("minecraft:anvil"));
    assert!(block_has_gravity("chipped_anvil"));
    assert!(block_has_gravity("pointed_dripstone"));
    assert!(block_has_gravity("red_concrete_powder"));
    assert!(block_has_gravity("gravel"));
    assert!(!block_has_gravity("minecraft:grindstone"));
    assert!(!block_has_gravity("minecraft:stone_bricks"));
    if let Some(&ai) = idx.by_id.get("minecraft:anvil") {
        assert!(idx.entries[ai].has_gravity);
    }

    let _ = fs::remove_dir_all(&tmp_mods);
    let _ = fs::remove_dir_all(&tmp_lib);
}

#[test]
fn test_v108_level1_envelope_colors_filters_and_dedup() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let assets = root.join("assets");
    let tmp_mods = std::env::temp_dir().join("ouranix_test_v108_aff_mods");
    let tmp_lib = std::env::temp_dir().join("ouranix_test_v108_aff_lib");
    let _ = fs::remove_dir_all(&tmp_mods);
    let _ = fs::remove_dir_all(&tmp_lib);
    let _ = fs::create_dir_all(&tmp_mods);
    let _ = fs::create_dir_all(&tmp_lib);

    let mods = ModRegistry::init(assets.clone(), tmp_mods.clone());
    let idx = get_or_build_index(&mods, &assets, &tmp_lib);

    // 1. Unconditional envelope roles include hero & stained-glass blocks
    for role_path in [
        "by_role/wall_cladding",
        "by_role/roof_tile",
        "by_role/floor_paving",
        "by_role/window_glazing",
    ] {
        let cnt = idx.tree_index.get(role_path).map(|v| v.len()).unwrap_or(0);
        assert!(
            cnt >= 20,
            "Expected >=20 blocks in {}, got {}",
            role_path,
            cnt
        );
    }
    assert!(
        idx.tree_index["by_role/window_glazing"]
            .iter()
            .any(|&i| idx.entries[i].id == "minecraft:blue_stained_glass_pane")
    );
    assert!(
        idx.tree_index["by_role/wall_cladding"]
            .iter()
            .any(|&i| idx.entries[i].id == "minecraft:stone_bricks")
    );
    assert!(
        !idx.tree_index["by_role/wall_cladding"]
            .iter()
            .any(|&i| idx.entries[i].id == "minecraft:glowstone")
    );

    // 2. Non-buildable technical/infested blocks are excluded
    for bad in [
        "minecraft:command_block",
        "minecraft:infested_stone",
        "minecraft:nether_portal",
        "minecraft:jigsaw",
    ] {
        assert!(
            !idx.by_id.contains_key(bad),
            "Technical block '{}' should be excluded",
            bad
        );
    }

    // 3. Leaves/saplings are NOT misclassified into warm_wood, and cherry_leaves is red_pink!
    let oak_leaves = &idx.entries[idx.by_id["minecraft:oak_leaves"]];
    assert!(
        oak_leaves
            .tree_paths
            .iter()
            .any(|p| p == "by_color/foliage_green"),
        "oak_leaves color: {:?}",
        oak_leaves.tree_paths
    );
    assert!(
        !oak_leaves
            .tree_paths
            .iter()
            .any(|p| p.starts_with("by_color/warm_wood"))
    );
    let cherry_leaves = &idx.entries[idx.by_id["minecraft:cherry_leaves"]];
    assert!(
        cherry_leaves
            .tree_paths
            .iter()
            .any(|p| p == "by_color/accent_vivid/red_pink"),
        "cherry_leaves color: {:?}",
        cherry_leaves.tree_paths
    );

    // 4. MC 1.21.11 copper_lantern & oak_shelf classification + MC 26.3 filtered out in 1.21.11!
    let cop_lan = &idx.entries[idx.by_id["minecraft:copper_lantern"]];
    assert_eq!(cop_lan.shape_archetype, "hanging_body");
    let oak_shelf = &idx.entries[idx.by_id["minecraft:oak_shelf"]];
    assert_eq!(oak_shelf.shape_archetype, "thin_panel");
    assert!(
        oak_shelf
            .tree_paths
            .iter()
            .any(|p| p == "by_role/surface_face/empty_shelf")
    );

    let q_263_in_12111 = query_affordance_tree(
        &idx,
        &AffordanceQuery {
            scope: "vanilla".into(),
            query: Some("chiseled_cinnabar".into()),
            mc_version: Some(McVersion::V1_21_11),
            limit: 100,
            ..Default::default()
        },
    );
    let leaked_263 = q_263_in_12111["blocks"]
        .as_array()
        .map(|a| {
            a.iter()
                .any(|b| b["id"].as_str() == Some("minecraft:chiseled_cinnabar"))
        })
        .unwrap_or(false);
    assert!(
        !leaked_263,
        "MC 26.3 block 'minecraft:chiseled_cinnabar' leaked into 1.21.11!"
    );
    let q_poplar_12111 = query_affordance_tree(
        &idx,
        &AffordanceQuery {
            scope: "vanilla".into(),
            query: Some("poplar_planks".into()),
            mc_version: Some(McVersion::V1_21_11),
            limit: 100,
            ..Default::default()
        },
    );
    let leaked_poplar = q_poplar_12111["blocks"]
        .as_array()
        .map(|a| {
            a.iter()
                .any(|b| b["id"].as_str() == Some("minecraft:poplar_planks"))
        })
        .unwrap_or(false);
    assert!(!leaked_poplar, "MC 26.3 poplar_planks leaked into 1.21.11!");
    let q_poplar_263 = query_affordance_tree(
        &idx,
        &AffordanceQuery {
            scope: "vanilla".into(),
            query: Some("poplar_planks".into()),
            mc_version: Some(McVersion::V26_3),
            limit: 20,
            ..Default::default()
        },
    );
    let found_poplar_263 = q_poplar_263["blocks"]
        .as_array()
        .map(|a| {
            a.iter()
                .any(|b| b["id"].as_str() == Some("minecraft:poplar_planks"))
        })
        .unwrap_or(false);
    assert!(
        found_poplar_263,
        "MC 26.3 poplar_planks should be discoverable when mc_version=26.3!"
    );

    // 5. No duplicate exposed_face_tips after external block_affordances.json merge
    let loom = &idx.entries[idx.by_id["minecraft:loom"]];
    let side_tips = loom
        .exposed_face_tips
        .iter()
        .filter(|t| t.face == "side")
        .count();
    assert_eq!(
        side_tips, 1,
        "Expected deduplicated loom side tip, got {}",
        side_tips
    );

    // 6. exclude_gravity + emissive_only + transparent_only filters on root tree_path=""
    let q_em = query_affordance_tree(
        &idx,
        &AffordanceQuery {
            scope: "vanilla".into(),
            tree_path: Some("".into()),
            emissive_only: true,
            exclude_gravity: true,
            limit: 50,
            ..Default::default()
        },
    );
    assert!(q_em["returned"].as_u64().unwrap_or(0) >= 10);
    for b in q_em["blocks"].as_array().unwrap() {
        assert!(!b["has_gravity"].as_bool().unwrap_or(true));
    }

    // 7. English short stopword guard in expand_token_synonyms ("in" must NOT match railing/window!)
    assert!(expand_token_synonyms("in").is_empty());
    assert!(!expand_token_synonyms("window").is_empty());

    let _ = fs::remove_dir_all(&tmp_mods);
    let _ = fs::remove_dir_all(&tmp_lib);
}

#[test]
fn test_v111_l1_family_cluster_summary_returned_on_multi_block_query() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let assets = root.join("assets");
    let tmp_mods = std::env::temp_dir().join("ouranix_test_v111_aff_mods");
    let tmp_lib = std::env::temp_dir().join("ouranix_test_v111_aff_lib");
    let _ = fs::create_dir_all(&tmp_mods);
    let _ = fs::create_dir_all(&tmp_lib);
    let mods = ModRegistry::init(assets.clone(), tmp_mods.clone());
    let idx = get_or_build_index(&mods, &assets, &tmp_lib);

    let q = query_affordance_tree(
        &idx,
        &AffordanceQuery {
            scope: "vanilla".into(),
            tree_path: Some("by_role/roof_tile".into()),
            limit: 12,
            ..Default::default()
        },
    );
    assert!(q["returned"].as_u64().unwrap_or(0) >= 3);
    let fcs = &q["family_cluster_summary"];
    assert_eq!(fcs["paradigm"], "one_to_many_material_family");
    assert!(fcs["sample_count"].as_u64().unwrap_or(0) >= 3);
    assert!(
        fcs["shared_visual_invariants"]["luma_range"]
            .as_array()
            .unwrap()
            .len()
            == 2
    );
    assert!(
        !fcs["variation_axes"]["distinct_hex_tones"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    let _ = fs::remove_dir_all(&tmp_mods);
    let _ = fs::remove_dir_all(&tmp_lib);
}

#[test]
fn test_affordance_bilingual_zh_and_en_query_fallback() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let assets = root.join("assets");
    let tmp = std::env::temp_dir().join(format!("ouranix_aff_bi_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let mods = ModRegistry::init(assets.clone(), tmp.join("mods"));
    let idx = get_or_build_index(&mods, &assets, &tmp.join("lib"));

    for query in ["瓦", "屋顶", "灯笼", "stone brick", "lantern", "wood plank"] {
        let res = query_affordance_tree(
            &idx,
            &AffordanceQuery {
                scope: "vanilla".into(),
                query: Some(query.into()),
                limit: 8,
                ..Default::default()
            },
        );
        assert!(
            res["returned"].as_u64().unwrap_or(0) >= 1,
            "bilingual query '{query}' should return >= 1 block: {}",
            res
        );
    }
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_affordance_unknown_query_graceful_empty_without_panic() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let assets = root.join("assets");
    let tmp = std::env::temp_dir().join(format!("ouranix_aff_unk_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let mods = ModRegistry::init(assets.clone(), tmp.join("mods"));
    let idx = get_or_build_index(&mods, &assets, &tmp.join("lib"));

    let res = query_affordance_tree(
        &idx,
        &AffordanceQuery {
            scope: "vanilla".into(),
            query: Some("zxqv_nonexistent_gibberish_99999".into()),
            limit: 10,
            ..Default::default()
        },
    );
    assert!(
        res.is_object(),
        "unknown query must return JSON object: {}",
        res
    );
    assert_eq!(res["returned"].as_u64().unwrap_or(0), 0);
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_affordance_block_has_gravity_and_version_compat() {
    assert!(block_has_gravity("minecraft:sand"));
    assert!(block_has_gravity("gravel"));
    assert!(block_has_gravity("red_concrete_powder"));
    assert!(!block_has_gravity("minecraft:stone_bricks"));
    assert!(!block_has_gravity("red_concrete"));

    let (ok20, sub20) = check_version_compat("minecraft:pale_oak_planks", McVersion::V1_20_1);
    assert!(!ok20);
    assert!(sub20.is_some());
    let (ok21, _) = check_version_compat("minecraft:stone_bricks", McVersion::V1_21_11);
    assert!(ok21);
}

#[test]
fn test_affordance_taxonomy_labels_and_resolve_tree_path() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let assets = root.join("assets");
    let tmp = std::env::temp_dir().join(format!("ouranix_aff_tree_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let mods = ModRegistry::init(assets.clone(), tmp.join("mods"));
    let idx = get_or_build_index(&mods, &assets, &tmp.join("lib"));

    let (zh, en) = taxonomy_label("by_role/roof_tile");
    assert!(!zh.is_empty() && !en.is_empty());

    let (exact_path, corrected) = resolve_tree_path(&idx, "by_role/roof_tile");
    assert_eq!(exact_path, "by_role/roof_tile");
    assert!(!corrected);
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_affordance_shape_full_cube_filter_excludes_non_cubes() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let assets = root.join("assets");
    let tmp = std::env::temp_dir().join(format!("ouranix_aff_cube_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let mods = ModRegistry::init(assets.clone(), tmp.join("mods"));
    let idx = get_or_build_index(&mods, &assets, &tmp.join("lib"));

    let res = query_affordance_tree(
        &idx,
        &AffordanceQuery {
            scope: "vanilla".into(),
            shape: Some("full_cube".into()),
            exclude_gravity: true,
            limit: 20,
            ..Default::default()
        },
    );
    let arr = res["blocks"].as_array().expect("blocks array");
    assert!(!arr.is_empty());
    for b in arr {
        let id = b["id"].as_str().unwrap_or("");
        assert!(!id.ends_with("_stairs") && !id.ends_with("_slab") && !id.ends_with("_fence"));
        assert!(!b["has_gravity"].as_bool().unwrap_or(true));
    }
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_affordance_deterministic_query_ordering_and_limit_clamp() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let assets = root.join("assets");
    let tmp = std::env::temp_dir().join(format!("ouranix_aff_det_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let mods = ModRegistry::init(assets.clone(), tmp.join("mods"));
    let idx = get_or_build_index(&mods, &assets, &tmp.join("lib"));

    let q = AffordanceQuery {
        scope: "vanilla".into(),
        tree_path: Some("by_role/wall_body".into()),
        limit: 5,
        ..Default::default()
    };
    let r1 = query_affordance_tree(&idx, &q);
    let r2 = query_affordance_tree(&idx, &q);
    assert_eq!(r1["blocks"], r2["blocks"]);
    assert!(r1["blocks"].as_array().unwrap().len() <= 5);
    let _ = fs::remove_dir_all(&tmp);
}
