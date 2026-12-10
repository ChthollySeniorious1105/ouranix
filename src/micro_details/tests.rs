use super::*;
use crate::affordance::get_or_build_index;
use std::path::PathBuf;

#[test]
fn test_level2_micro_detail_tree_remap_assembly_and_discovery() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let assets = root.join("assets");
    let tmp_mods = std::env::temp_dir().join("ouranix_test_md_mods");
    let tmp_lib = std::env::temp_dir().join("ouranix_test_md_lib");
    let _ = std::fs::create_dir_all(&tmp_mods);
    let _ = std::fs::create_dir_all(&tmp_lib);

    // 1. Tree TOC covers all 5 core + 10 expanded v1.0.8 top branches (15 total)
    let toc = search_detail_tree(&DetailSearchParams {
        tree_path: Some("".into()),
        depth: 2,
        ..Default::default()
    });
    let branches: Vec<&str> = toc["tree"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|n| n["path"].as_str())
        .collect();
    assert!(
        branches.len() >= 14,
        "Expected >=14 top branches, got {:?}",
        branches
    );
    assert!(branches.contains(&"lighting"));
    assert!(branches.contains(&"facade_arch"));
    assert!(branches.contains(&"interior"));
    assert!(branches.contains(&"street_industry"));
    assert!(branches.contains(&"garden_nature"));
    assert!(branches.contains(&"east_asian_arch"));
    assert!(branches.contains(&"roof_spires"));
    assert!(branches.contains(&"cyber_scifi"));
    assert!(branches.contains(&"modern_civic"));
    assert!(branches.contains(&"transport_vehicles"));

    // 2. Scale filtering returns different recipes for micro vs grand streetlamps!
    let micro_lamps = search_detail_tree(&DetailSearchParams {
        tree_path: Some("lighting/streetlamp".into()),
        scale: Some("micro".into()),
        ..Default::default()
    });
    let grand_lamps = search_detail_tree(&DetailSearchParams {
        tree_path: Some("lighting/streetlamp".into()),
        scale: Some("grand".into()),
        ..Default::default()
    });
    assert_eq!(
        micro_lamps["details"][0]["id"],
        "victorian_streetlamp_micro"
    );
    assert_eq!(grand_lamps["details"][0]["id"], "grand_plaza_lamppost");

    // 3. Place with wood:spruce -> dark_oak palette_remap + rotate_y=90 + Undo!
    let mut world = World::new(&assets);
    let rec = builtin_detail_recipes()
        .into_iter()
        .find(|r| r.id == "classic_iron_streetlamp")
        .unwrap();
    let mut remap = HashMap::new();
    remap.insert("wood:spruce".to_string(), "dark_oak".to_string());
    let opts = PlaceDetailOptions {
        rotate_y: 90,
        palette_remap: remap,
        ..Default::default()
    };
    let (rep, _) = place_detail_voxels(
        &mut world,
        &DetailBlueprint {
            id: &rec.id,
            name: &rec.name_zh,
            voxels: &rec.voxels,
            size: rec.size,
            anchor: rec.anchor,
        },
        &[(10, 64, 10, 0)],
        &opts,
    )
    .unwrap();
    assert_eq!(rep.blocks_placed, rec.voxels.len());
    // Verify remapped dark_oak_fence_gate was placed!
    let has_dark_oak = (8..=12).any(|x| {
        (64..=70).any(|y| {
            (8..=12).any(|z| {
                world.palette.vis(world.get_id(x, y, z)).base_name == "dark_oak_fence_gate"
            })
        })
    });
    assert!(
        has_dark_oak,
        "Expected wood:spruce -> dark_oak remap to produce dark_oak_fence_gate"
    );

    // 4. Reverse slot-assembly & constrained discovery using Level-1 tree
    let mods = ModRegistry::init(assets.clone(), tmp_mods.clone());
    let aff = get_or_build_index(&mods, &assets, &tmp_lib);
    let (assembled, _) = assemble_detail_candidates(
        &aff,
        &AssembleDetailOpts {
            query: "victorian copper streetlamp",
            scale: "standard",
            color_hint: None,
            explicit_slots: &[],
            count: 4,
            seed: 42,
            mc_version: None,
            max_size: None,
        },
    );
    assert!(
        assembled.len() >= 3,
        "Expected >=3 assembled streetlamp candidates, got {}",
        assembled.len()
    );

    let discovered = discover_constrained_combos(&aff, "vertical_stack", Some("stone"), 4, 7, None);
    assert!(
        discovered.len() >= 3,
        "Expected >=3 constrained combos, got {}",
        discovered.len()
    );

    // 5. Contact sheet PNG renders cleanly
    let (png, legend) = render_details_contact_sheet(
        &assembled[..4.min(assembled.len())],
        &assets,
        Some(&mods),
        &HashMap::new(),
    )
    .unwrap();
    assert!(png.len() > 2000 && &png[0..4] == b"\x89PNG");
    assert_eq!(legend.len(), assembled.len().min(4));

    let _ = std::fs::remove_dir_all(&tmp_mods);
    let _ = std::fs::remove_dir_all(&tmp_lib);
}

#[test]
fn test_v107_micro_details_gravity_topologies_mounts_and_fallbacks() {
    use crate::affordance::{block_has_gravity, get_or_build_index};
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let assets = root.join("assets");
    let tmp_mods = std::env::temp_dir().join("ouranix_test_v107_md_mods");
    let tmp_lib = std::env::temp_dir().join("ouranix_test_v107_md_lib");
    let _ = std::fs::create_dir_all(&tmp_mods);
    let _ = std::fs::create_dir_all(&tmp_lib);
    let mods = ModRegistry::init(assets.clone(), tmp_mods.clone());
    let aff = get_or_build_index(&mods, &assets, &tmp_lib);

    // Item 5: Survival gravity anti-collapse in hanging_pendant & wall_bracket & assemble_detail!
    for mode in ["hanging_pendant", "wall_bracket"] {
        let combos = discover_constrained_combos(&aff, mode, None, 9, 13, None);
        assert!(!combos.is_empty());
        for rec in &combos {
            for v in &rec.voxels {
                assert!(
                    !block_has_gravity(&v.block),
                    "Gravity block '{}' must be forbidden in discover_combos mode '{}'",
                    v.block,
                    mode
                );
            }
        }
    }
    let (hang_assembled, _) = assemble_detail_candidates(
        &aff,
        &AssembleDetailOpts {
            query: "hanging chandelier",
            scale: "micro",
            color_hint: None,
            explicit_slots: &[],
            count: 6,
            seed: 99,
            mc_version: None,
            max_size: None,
        },
    );
    for rec in &hang_assembled {
        for v in &rec.voxels {
            assert!(
                !block_has_gravity(&v.block),
                "Gravity block '{}' forbidden in hanging chandelier",
                v.block
            );
        }
    }

    // Item 4: MC 1.20.1 compatibility in assemble_detail & discover_combos!
    let (v120_assembled, _) = assemble_detail_candidates(
        &aff,
        &AssembleDetailOpts {
            query: "industrial balustrade",
            scale: "standard",
            color_hint: None,
            explicit_slots: &[],
            count: 6,
            seed: 7,
            mc_version: Some(McVersion::V1_20_1),
            max_size: None,
        },
    );
    for rec in &v120_assembled {
        for v in &rec.voxels {
            assert!(
                check_version_compat(&v.block, McVersion::V1_20_1).0,
                "Post-1.20.1 block '{}' leaked into 1.20.1 assembly",
                v.block
            );
        }
    }

    // Item 6: 8 new horizontal & wall-mounted topologies + grand subvoxel handoff!
    let topo_cases = [
        ("木椅", "chair_sofa_bench"),
        ("dining table", "table_desk_counter"),
        ("library bookshelf", "bookshelf_wall_alcove"),
        ("shuttered window", "window_frame_shutter"),
        ("stone fireplace", "fireplace_hearth_mantel"),
        ("tavern shop sign", "wall_shop_sign"),
        ("stone balustrade", "balustrade_railing"),
        ("wheeled handcart", "wheeled_cart_chassis"),
    ];
    for (q, expected_arch) in topo_cases {
        let (cands, meta) = assemble_detail_candidates(
            &aff,
            &AssembleDetailOpts {
                query: q,
                scale: "micro",
                color_hint: None,
                explicit_slots: &[],
                count: 2,
                seed: 11,
                mc_version: None,
                max_size: None,
            },
        );
        assert_eq!(
            meta["archetype"], expected_arch,
            "Query '{}' mapped to wrong archetype",
            q
        );
        assert!(!cands.is_empty());
    }
    let (_, grand_meta) = assemble_detail_candidates(
        &aff,
        &AssembleDetailOpts {
            query: "cathedral gothic arch",
            scale: "grand",
            color_hint: None,
            explicit_slots: &[],
            count: 2,
            seed: 5,
            mc_version: None,
            max_size: Some([7, 9, 3]),
        },
    );
    assert!(
        grand_meta.get("subvoxel_handoff").is_some(),
        "Expected executable subvoxel_handoff for grand/>4-block assembly"
    );
    assert_eq!(
        grand_meta["subvoxel_handoff"]["recommended_eval_sculpt"]["arguments"]["subvoxel_scale"],
        2
    );

    // Item 7: Mount-aware auto_ground (ceiling + wall) & remapped_fallbacks report!
    let mut world = World::new(&assets);
    let stone_id = world.palette.get_or_insert("stone_bricks");
    // Solid ceiling at y=68 and solid North wall at z=10
    for x in 0..=10 {
        for z in 10..=16 {
            world.set_id(x, 60, z, stone_id);
            world.set_id(x, 68, z, stone_id);
        }
        for y in 61..=67 {
            world.set_id(x, y, 10, stone_id);
        }
    }

    // Ceiling mount: chandelier snaps cleanly up under y=68 (max y == 67!)
    let pendant = builtin_detail_recipes()
        .into_iter()
        .find(|r| r.id == "iron_chain_pendant")
        .unwrap();
    assert_eq!(pendant.mount, "ceiling");
    let (ceil_rep, _) = place_detail_voxels(
        &mut world,
        &DetailBlueprint {
            id: &pendant.id,
            name: &pendant.name_zh,
            voxels: &pendant.voxels,
            size: pendant.size,
            anchor: pendant.anchor,
        },
        &[(5, 63, 13, 0)],
        &PlaceDetailOptions {
            auto_ground: true,
            mount: pendant.mount.clone(),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(ceil_rep.auto_mount_snapped);
    assert_eq!(ceil_rep.mount_used, "ceiling");
    assert_eq!(
        ceil_rep.bounds.unwrap()[4],
        67,
        "Expected ceiling pendant top to snap flush below y=68"
    );

    // Wall mount: sconce detects North wall at z=10 and snaps flush at z=11!
    let sconce = builtin_detail_recipes()
        .into_iter()
        .find(|r| r.id == "wall_grindstone_sconce")
        .unwrap();
    assert_eq!(sconce.mount, "wall");
    let (wall_rep, _) = place_detail_voxels(
        &mut world,
        &DetailBlueprint {
            id: &sconce.id,
            name: &sconce.name_zh,
            voxels: &sconce.voxels,
            size: sconce.size,
            anchor: sconce.anchor,
        },
        &[(5, 64, 12, 0)],
        &PlaceDetailOptions {
            auto_ground: true,
            mount: sconce.mount.clone(),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(wall_rep.auto_mount_snapped);
    assert_eq!(wall_rep.mount_used, "wall");
    assert_eq!(
        wall_rep.bounds.unwrap()[2],
        11,
        "Expected wall sconce to snap flush to North wall z=10 at z=11"
    );

    // Remap fallback report: remapping spruce -> quartz triggers canonical fallback on missing quartz_fence_gate!
    let lamp = builtin_detail_recipes()
        .into_iter()
        .find(|r| r.id == "classic_iron_streetlamp")
        .unwrap();
    let mut bad_remap = HashMap::new();
    bad_remap.insert("wood:spruce".to_string(), "quartz".to_string());
    let (fb_rep, _) = place_detail_voxels(
        &mut world,
        &DetailBlueprint {
            id: &lamp.id,
            name: &lamp.name_zh,
            voxels: &lamp.voxels,
            size: lamp.size,
            anchor: lamp.anchor,
        },
        &[(2, 61, 14, 0)],
        &PlaceDetailOptions {
            palette_remap: bad_remap,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        !fb_rep.remapped_fallbacks.is_empty(),
        "Expected remapped_fallbacks to report normalized missing family blocks"
    );

    let _ = std::fs::remove_dir_all(&tmp_mods);
    let _ = std::fs::remove_dir_all(&tmp_lib);
}

#[test]
fn test_v108_mega_details_300_integrity_aliases_and_camera() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let assets = root.join("assets");
    let tmp_lib = std::env::temp_dir().join("ouranix_test_v108_md_lib");
    let _ = std::fs::remove_dir_all(&tmp_lib);
    let _ = std::fs::create_dir_all(&tmp_lib);

    let all = all_detail_recipes_with_assets(Some(&assets), &tmp_lib);
    assert!(
        all.len() >= 295,
        "Expected >=295 total recipes, got {}",
        all.len()
    );

    // 1. Zero duplicate IDs, zero thin (<3) leaves, zero gravity blocks, all leaves persistent=true, zero unlabelled paths!
    let mut ids = HashSet::new();
    let mut leaf_counts: HashMap<String, usize> = HashMap::new();
    let mut grand_count = 0usize;
    let mut ceiling_count = 0usize;
    let mut wall_count = 0usize;
    for r in &all {
        assert!(ids.insert(r.id.clone()), "Duplicate recipe id '{}'", r.id);
        *leaf_counts.entry(r.tree_path.clone()).or_insert(0) += 1;
        if r.scale == "grand" {
            grand_count += 1;
        }
        if r.mount == "ceiling" {
            ceiling_count += 1;
        }
        if r.mount == "wall" {
            wall_count += 1;
        }
        assert_ne!(
            detail_taxonomy_label(&r.tree_path).0,
            "微结构分类",
            "Unlabelled detail tree_path '{}'",
            r.tree_path
        );
        for v in &r.voxels {
            let base = v
                .block
                .split('[')
                .next()
                .unwrap_or(&v.block)
                .strip_prefix("minecraft:")
                .unwrap_or(&v.block);
            assert!(
                !matches!(base, "sand" | "red_sand" | "gravel" | "pointed_dripstone"),
                "Gravity block '{}' in '{}'",
                base,
                r.id
            );
            if base.ends_with("_leaves") {
                assert!(
                    v.block.contains("persistent=true"),
                    "Leaf without persistent=true in '{}': {}",
                    r.id,
                    v.block
                );
            }
        }
    }
    for (leaf, cnt) in &leaf_counts {
        assert!(*cnt >= 3, "Thin leaf '{}' has only {} recipes!", leaf, cnt);
    }
    assert!(
        grand_count >= 60,
        "Expected >=60 grand recipes, got {}",
        grand_count
    );
    assert!(
        ceiling_count >= 12,
        "Expected >=12 ceiling recipes, got {}",
        ceiling_count
    );
    assert!(
        wall_count >= 50,
        "Expected >=50 wall recipes, got {}",
        wall_count
    );

    // 2. Legacy alias redirection + 3-level TOC + offset pagination + copper oxidation remap safety!
    let aliased = search_detail_tree_over(
        &all,
        &DetailSearchParams {
            tree_path: Some("facade_arch/eave_dougong".into()),
            ..Default::default()
        },
    );
    assert_eq!(aliased["resolved_path"], "east_asian_arch/chinese/dougong");
    assert!(aliased["total_matched"].as_u64().unwrap_or(0) >= 6);

    let p1 = search_detail_tree_over(
        &all,
        &DetailSearchParams {
            limit: 5,
            offset: 0,
            ..Default::default()
        },
    );
    let p2 = search_detail_tree_over(
        &all,
        &DetailSearchParams {
            limit: 5,
            offset: 5,
            ..Default::default()
        },
    );
    assert_ne!(p1["details"][0]["id"], p2["details"][0]["id"]);

    let mut cop_remap = HashMap::new();
    cop_remap.insert("copper:copper".to_string(), "oxidized".to_string());
    assert_eq!(
        apply_palette_remap("cut_copper_slab[type=bottom]", &cop_remap),
        "minecraft:oxidized_cut_copper_slab[type=bottom]"
    );
    assert_eq!(apply_palette_remap("copper_ore", &cop_remap), "copper_ore");
    assert_eq!(
        apply_palette_remap("copper_torch", &cop_remap),
        "copper_torch"
    );

    // 3. Mount-aware contact sheet renders wall + ceiling + floor recipes cleanly
    let sample: Vec<MicroDetailRecipe> = [
        "imperial_grand_dougong_cluster",
        "cn_imperial_tassel_palace_lantern_ceiling",
        "grand_classic_steam_locomotive",
    ]
    .iter()
    .filter_map(|id| all.iter().find(|r| r.id == *id).cloned())
    .collect();
    assert_eq!(sample.len(), 3);
    let (png, legend) =
        render_details_contact_sheet(&sample, &assets, None, &HashMap::new()).unwrap();
    assert!(png.len() > 2000 && &png[0..4] == b"\x89PNG");
    assert_eq!(legend.len(), 3);

    let _ = std::fs::remove_dir_all(&tmp_lib);
}

#[test]
fn test_v111_l2_study_cluster_one_to_many_omits_voxels_and_induces_invariants() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let assets = root.join("assets");
    let tmp_lib = std::env::temp_dir().join("ouranix_test_study_cluster_lib");
    let _ = std::fs::create_dir_all(&tmp_lib);
    let all = all_detail_recipes_with_assets(Some(&assets), &tmp_lib);
    let ea_pool: Vec<MicroDetailRecipe> = all
        .iter()
        .filter(|r| r.tree_path.starts_with("east_asian_arch/"))
        .cloned()
        .collect();
    assert!(
        ea_pool.len() >= 10,
        "Need rich East Asian pool for 1-to-many cluster study"
    );

    let (chosen, rep) = study_detail_cluster(&ea_pool, 5, "east_asian_arch");
    assert_eq!(chosen.len(), 5);
    assert_eq!(rep["paradigm"], "one_to_many_invariant_induction");
    assert_eq!(rep["raw_voxels_omitted"], true);
    assert!(rep["cluster_diversity_score"].as_f64().unwrap_or(0.0) > 0.20);
    assert!(
        rep["do_not_copy_protocol"]
            .as_str()
            .unwrap_or("")
            .contains("DO NOT")
    );
    assert!(
        rep["shared_invariants"]["common_branch_prefix"]
            .as_str()
            .unwrap_or("")
            .starts_with("east_asian_arch")
    );
    assert!(
        !rep["variation_axes"]["distinct_sub_branches"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    let specs = rep["specimens"].as_array().unwrap();
    assert_eq!(specs.len(), 5);
    for s in specs {
        assert!(
            s.get("voxels").is_none(),
            "study_cluster must NOT leak raw voxels for copy-paste!"
        );
        assert!(s.get("material_roles").is_some());
    }
    let _ = std::fs::remove_dir_all(&tmp_lib);
}

#[test]
fn test_v112_zero_word_pool_prompt_chunk_perturbation_and_seeded_cluster() {
    // 1. Default config is ON at balanced 45%
    let def = PromptPerturbConfig::default();
    assert!(def.enabled);
    assert!((def.intensity - 0.45).abs() < 0.01);
    assert_eq!(def.effective_max_slots(), 2);
    assert_eq!(def.effective_coord_count(), 3);
    assert!(def.effective_leave_blank_prob() > 0.50 && def.effective_leave_blank_prob() < 0.62);

    // 2. ZH lossless chunking + deterministic seed reproducibility + zero hardcoded words + locked physical axis guard
    let zh_prompt = "江南水乡，临水二层茶楼与青石小拱桥";
    let r1 = perturb_prompt_chunks(zh_prompt, &def, Some(777), None, None);
    let r2 = perturb_prompt_chunks(zh_prompt, &def, Some(777), None, None);
    assert_eq!(
        r1, r2,
        "Identical seed must produce deterministic slot template + orthogonal coords"
    );
    assert_eq!(
        r1["mode"],
        "open_llm_self_expansion_with_orthogonal_physical_coords"
    );
    assert_eq!(r1["perturbation_applied"], true);
    let tpl = r1["slot_template"].as_str().unwrap();
    // Original chunks preserved 100% verbatim!
    assert!(tpl.contains("江南水乡") && tpl.contains("临水二层茶楼") && tpl.contains("青石小拱桥"));
    // Only open slot markers added, never hardcoded style words!
    let stripped = tpl
        .replace("【+自拟前修饰】", "")
        .replace("【+自拟后修饰】", "");
    assert_eq!(
        stripped, zh_prompt,
        "Removing open slot markers must reconstruct original prompt 100% losslessly!"
    );
    // Waterfront detailed prompt must lock `relief_profile` and NEVER roll `vertical_tower` for a 2-story teahouse!
    let locked_zh: Vec<&str> = r1["locked_physical_axes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    assert!(
        locked_zh.contains(&"relief_profile"),
        "Waterfront prompt must lock relief_profile, got {:?}",
        locked_zh
    );
    for s in 1..=30u64 {
        let rr = perturb_prompt_chunks(
            zh_prompt,
            &PromptPerturbConfig {
                enabled: true,
                intensity: 0.90,
            },
            Some(s),
            None,
            None,
        );
        for c in rr["orthogonal_coords"].as_array().unwrap() {
            assert_ne!(
                c["axis"], "relief_profile",
                "Must never override user-locked waterfront relief!"
            );
            assert_ne!(
                c["code"], "vertical_tower",
                "Must never roll vertical_tower for explicit 2-story teahouse!"
            );
        }
    }

    // 2b. Open Chinese prompt unlocks ALL 4 physical axes (meta-word '地形' must NOT lock relief_profile!)
    let open_prompt =
        "建造一座 96×96 的中式传统建筑及其周边环境，风格、朝代、地形、布局与色彩完全由你决定。";
    let mut reliefs = HashSet::new();
    let mut orients = HashSet::new();
    let mut seasons = HashSet::new();
    for s in 1..=25u64 {
        let ro = perturb_prompt_chunks(open_prompt, &def, Some(s), None, None);
        assert!(
            ro["locked_physical_axes"].as_array().unwrap().is_empty(),
            "Open prompt must have 0 locked physical axes!"
        );
        assert_eq!(
            ro["orthogonal_coords"].as_array().unwrap().len(),
            3,
            "Balanced 45% must roll 3 physical coords on open prompt!"
        );
        for c in ro["orthogonal_coords"].as_array().unwrap() {
            let code = c["code"].as_str().unwrap().to_string();
            match c["axis"].as_str().unwrap() {
                "relief_profile" => {
                    reliefs.insert(code);
                }
                "orientation_axis" => {
                    orients.insert(code);
                }
                "season_light" => {
                    seasons.insert(code);
                }
                _ => {}
            }
        }
    }
    assert!(
        reliefs.len() >= 4,
        "Open prompt must diversify terrain reliefs across seeds (breaking cliff+waterfall collapse!), got {:?}",
        reliefs
    );
    assert!(
        orients.len() >= 4,
        "Open prompt must diversify compass orientations, got {:?}",
        orients
    );
    assert!(
        seasons.len() >= 4,
        "Open prompt must diversify seasons/lighting, got {:?}",
        seasons
    );

    // 3. Multi-seed divergence across 20 runs
    let mut unique_tpls = HashSet::new();
    for s in 1..=20u64 {
        let r = perturb_prompt_chunks(zh_prompt, &def, Some(s), None, None);
        unique_tpls.insert(r["slot_template"].as_str().unwrap().to_string());
    }
    assert!(
        unique_tpls.len() >= 4,
        "Expected diverse slot masks across seeds, got {:?}",
        unique_tpls
    );

    // 4. EN lossless chunking & open markers
    let en_prompt = "Gothic stone library, arched bell tower and mossy cloister";
    let ren = perturb_prompt_chunks(
        en_prompt,
        &PromptPerturbConfig {
            enabled: true,
            intensity: 0.75,
        },
        Some(42),
        Some(0.0),
        Some(3),
    );
    assert_eq!(ren["active_slot_count"], 3);
    let en_stripped = ren["slot_template"]
        .as_str()
        .unwrap()
        .replace("[+expand before] ", "")
        .replace(" [+expand after]", "");
    assert_eq!(en_stripped, en_prompt);

    // 5. Disabled / 0% intensity / leave_blank=1.0 preserve literal prompt verbatim & roll 0 physical coords
    let off = perturb_prompt_chunks(
        zh_prompt,
        &PromptPerturbConfig {
            enabled: false,
            intensity: 0.45,
        },
        Some(123),
        None,
        None,
    );
    assert_eq!(off["perturbation_applied"], false);
    assert_eq!(off["slot_template"], zh_prompt);
    assert!(off["orthogonal_coords"].as_array().unwrap().is_empty());
    let zero = perturb_prompt_chunks(
        zh_prompt,
        &PromptPerturbConfig {
            enabled: true,
            intensity: 0.0,
        },
        Some(123),
        None,
        None,
    );
    assert_eq!(zero["perturbation_applied"], false);
    assert_eq!(zero["slot_template"], zh_prompt);
    assert!(zero["orthogonal_coords"].as_array().unwrap().is_empty());
    let all_blank = perturb_prompt_chunks(zh_prompt, &def, Some(123), Some(1.0), None);
    assert_eq!(all_blank["perturbation_applied"], false);
    assert_eq!(all_blank["slot_template"], zh_prompt);
    assert!(
        all_blank["orthogonal_coords"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    // 6. Seeded study_detail_cluster rotates starting anchor across seeds
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let assets = root.join("assets");
    let tmp_lib = std::env::temp_dir().join("ouranix_test_v112_seeded_cluster");
    let _ = std::fs::create_dir_all(&tmp_lib);
    let all = all_detail_recipes_with_assets(Some(&assets), &tmp_lib);
    let ea_pool: Vec<MicroDetailRecipe> = all
        .iter()
        .filter(|r| r.tree_path.starts_with("east_asian_arch/"))
        .cloned()
        .collect();
    let (c_a, rep_a) = study_detail_cluster_with_seed(&ea_pool, 5, "east_asian", Some(0));
    let (c_b, rep_b) = study_detail_cluster_with_seed(&ea_pool, 5, "east_asian", Some(5));
    assert_eq!(rep_a["used_seed"], 0);
    assert_eq!(rep_b["used_seed"], 5);
    assert_ne!(
        c_a[0].id, c_b[0].id,
        "Different seeds must rotate MMR starting specimen!"
    );
    let _ = std::fs::remove_dir_all(&tmp_lib);
}

#[test]
fn test_micro_details_bilingual_search_and_style_filter() {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp = std::env::temp_dir().join(format!("ouranix_md_search_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&tmp);
    let all = all_detail_recipes_with_assets(Some(&assets), &tmp);
    assert!(!all.is_empty());

    for q in ["灯", "窗", "lantern", "window"] {
        let res = search_detail_tree_over(
            &all,
            &DetailSearchParams {
                query: Some(q.into()),
                limit: 10,
                ..Default::default()
            },
        );
        assert!(
            res["returned"].as_u64().unwrap_or(0) >= 1,
            "bilingual micro-detail query '{q}' should match >= 1 recipe: {}",
            res
        );
    }
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn test_micro_details_place_clamps_to_world_y_limits() {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new(&assets);
    w.reset("y_clamp_test".into(), 0, 15);
    let voxels = vec![
        DetailVoxel {
            x: 0,
            y: 0,
            z: 0,
            block: "minecraft:stone_bricks".into(),
        },
        DetailVoxel {
            x: 0,
            y: 1,
            z: 0,
            block: "minecraft:oak_planks".into(),
        },
        DetailVoxel {
            x: 0,
            y: 2,
            z: 0,
            block: "minecraft:lantern".into(),
        },
    ];
    let bp = DetailBlueprint {
        id: "tall_lamp",
        name: "Tall Lamp",
        voxels: &voxels,
        size: [1, 3, 1],
        anchor: [0, 0, 0],
    };
    let opts = PlaceDetailOptions {
        auto_ground: false,
        ..Default::default()
    };
    // Place near top Y boundary (y = 14); y=16 exceeds max_y_limit=15 and must not crash or leak above limit
    let (rep, _) =
        place_detail_voxels(&mut w, &bp, &[(0, 14, 0, 0)], &opts).expect("place near top");
    assert!(rep.blocks_placed >= 1);
    for col in w.chunks.values() {
        for &sy in col.sections.keys() {
            assert!(
                sy * 16 <= w.max_y_limit,
                "section y={} escaped max_y_limit={}",
                sy * 16,
                w.max_y_limit
            );
        }
    }
}

#[test]
fn test_micro_details_grounded_placement_zero_floating_blocks() {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new(&assets);
    let floor = w.palette.get_or_insert("minecraft:stone_bricks");
    for x in -4..=4 {
        for z in -4..=4 {
            w.set_id(x, 63, z, floor);
        }
    }
    let voxels = vec![
        DetailVoxel {
            x: 0,
            y: 0,
            z: 0,
            block: "minecraft:stone_brick_wall".into(),
        },
        DetailVoxel {
            x: 0,
            y: 1,
            z: 0,
            block: "minecraft:oak_fence".into(),
        },
        DetailVoxel {
            x: 0,
            y: 2,
            z: 0,
            block: "minecraft:lantern".into(),
        },
    ];
    let bp = DetailBlueprint {
        id: "grounded_post",
        name: "Grounded Post",
        voxels: &voxels,
        size: [1, 3, 1],
        anchor: [0, 0, 0],
    };
    let opts = PlaceDetailOptions {
        mount: "floor".into(),
        auto_ground: true,
        ..Default::default()
    };
    // Intentionally pass floating target y = 68; auto_ground must snap cleanly onto y = 64!
    let (rep, _) =
        place_detail_voxels(&mut w, &bp, &[(0, 68, 0, 0)], &opts).expect("grounded place");
    assert_eq!(rep.blocks_placed, 3);
    assert_ne!(w.get_id(0, 64, 0), 0, "base of post must touch ground y=64");
    assert_eq!(
        w.get_id(0, 68, 0),
        0,
        "must not leave floating blocks at y=68"
    );
}

#[test]
fn test_micro_details_rotation_90_180_270_conserves_voxel_count() {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let voxels = vec![
        DetailVoxel {
            x: 0,
            y: 0,
            z: 0,
            block: "minecraft:oak_stairs[facing=north,half=bottom]".into(),
        },
        DetailVoxel {
            x: 1,
            y: 0,
            z: 0,
            block: "minecraft:oak_planks".into(),
        },
        DetailVoxel {
            x: 1,
            y: 1,
            z: 0,
            block: "minecraft:oak_fence".into(),
        },
    ];
    let bp = DetailBlueprint {
        id: "bench_rot",
        name: "Bench",
        voxels: &voxels,
        size: [2, 2, 1],
        anchor: [0, 0, 0],
    };
    for rot in [0, 90, 180, 270] {
        let mut w = World::new(&assets);
        let opts = PlaceDetailOptions {
            rotate_y: rot,
            auto_ground: false,
            ..Default::default()
        };
        let (rep, _) =
            place_detail_voxels(&mut w, &bp, &[(0, 64, 0, 0)], &opts).expect("rot place");
        assert_eq!(
            rep.blocks_placed, 3,
            "rotation {rot} must conserve all 3 voxels"
        );
        let total: usize = w.chunks.values().map(|c| c.non_air).sum();
        assert_eq!(total, 3);
    }
}

#[test]
fn test_micro_details_empty_inputs_return_clean_errors() {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new(&assets);
    let empty_bp = DetailBlueprint {
        id: "empty",
        name: "Empty",
        voxels: &[],
        size: [0, 0, 0],
        anchor: [0, 0, 0],
    };
    assert!(
        place_detail_voxels(
            &mut w,
            &empty_bp,
            &[(0, 64, 0, 0)],
            &PlaceDetailOptions::default()
        )
        .is_err()
    );

    let one = [DetailVoxel {
        x: 0,
        y: 0,
        z: 0,
        block: "minecraft:stone".into(),
    }];
    let ok_bp = DetailBlueprint {
        id: "one",
        name: "One",
        voxels: &one,
        size: [1, 1, 1],
        anchor: [0, 0, 0],
    };
    assert!(place_detail_voxels(&mut w, &ok_bp, &[], &PlaceDetailOptions::default()).is_err());
}

#[test]
fn test_micro_details_perturb_prompt_empty_and_punctuation_safe() {
    let cfg = PromptPerturbConfig::default();
    for s in ["", "   ", ",,,。。。!!!"] {
        let out = perturb_prompt_chunks(s, &cfg, Some(7), None, None);
        assert!(out["slot_template"].is_string());
    }
    // Determinism: identical seed produces identical slot_template and coords
    let r1 = perturb_prompt_chunks(
        "Song dynasty stone bridge over misty canal",
        &cfg,
        Some(99),
        None,
        None,
    );
    let r2 = perturb_prompt_chunks(
        "Song dynasty stone bridge over misty canal",
        &cfg,
        Some(99),
        None,
        None,
    );
    assert_eq!(r1["slot_template"], r2["slot_template"]);
    assert_eq!(r1["orthogonal_coords"], r2["orthogonal_coords"]);
}
