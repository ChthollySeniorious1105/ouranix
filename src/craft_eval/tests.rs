use super::*;
use crate::weak_mode::{run_craft_audit, run_craft_audit_for_bench};
use std::path::Path;

/// Build a clean, grounded Jiangnan waterside pavilion (石台基 + 临水荷池 + 8 木柱 +
/// `packed_mud` 夯土墙 + 2 格出檐凹曲举折深板岩瓦顶 + 檐枋 + 暖灯 + 真骨架园林树)
/// used as the canonical reference fixture for CI perturbation sensitivity tests.
fn build_reference_waterside_pavilion() -> World {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new(&assets);
    w.begin_tx("ref_pavilion", false);

    let grass = w.palette.get_or_insert("grass_block");
    let water = w.palette.get_or_insert("water");
    let moss = w.palette.get_or_insert("moss_block");
    let gravel = w.palette.get_or_insert("coarse_dirt");
    let plinth = w.palette.get_or_insert("stone_bricks");
    let plinth_alt = w.palette.get_or_insert("mossy_stone_bricks");
    let plinth_slab = w.palette.get_or_insert("stone_brick_slab[type=bottom]");
    let pillar = w.palette.get_or_insert("stripped_spruce_log[axis=y]");
    let beam_x = w.palette.get_or_insert("stripped_spruce_log[axis=x]");
    let beam_z = w.palette.get_or_insert("stripped_spruce_log[axis=z]");
    let mud_wall = w.palette.get_or_insert("packed_mud");
    let mud_alt = w.palette.get_or_insert("mud_bricks");
    let fence = w.palette.get_or_insert("spruce_fence");
    let window = w
        .palette
        .get_or_insert("spruce_trapdoor[facing=south,half=top,open=true]");
    let roof_block = w.palette.get_or_insert("deepslate_tiles");
    let roof_slab = w.palette.get_or_insert("deepslate_tile_slab[type=bottom]");
    let roof_slab_top = w.palette.get_or_insert("deepslate_tile_slab[type=top]");
    let roof_ridge = w.palette.get_or_insert("polished_deepslate");
    let lantern = w.palette.get_or_insert("lantern[hanging=true]");
    let lily = w.palette.get_or_insert("lily_pad");

    // 1. Ground + waterside pond surrounding south/east edge (`y=63`)
    for x in -22..=22 {
        for z in -22..=22 {
            let in_pond = z >= 3 && (-14..=14).contains(&x) && (x * x + (z - 10) * (z - 10)) <= 169;
            if in_pond {
                w.set_id(x, 61, z, plinth);
                w.set_id(x, 62, z, water);
                w.set_id(x, 63, z, water);
            } else {
                let g = if (x + z).rem_euclid(7) == 0 {
                    moss
                } else if (x * 3 + z).rem_euclid(11) == 0 {
                    gravel
                } else {
                    grass
                };
                w.set_id(x, 63, z, g);
            }
        }
    }
    for &(lx, lz) in &[(-8, 12), (-5, 14), (6, 13), (9, 11)] {
        w.set_id(lx, 64, lz, lily);
    }

    // 2. Stepped stone plinth (`x in -6..=6, z in -5..=5, y=64`) stepping lightly over pond edge
    for x in -6i32..=6 {
        for z in -5i32..=5 {
            let b = if (x + z).rem_euclid(4) == 0 {
                plinth_alt
            } else {
                plinth
            };
            w.set_id(x, 64, z, b);
            // Grounded pier legs into pond bottom where z >= 3
            if z >= 3 && (x.abs() == 6 || x == 0) && (z == 5 || z == 3) {
                w.set_id(x, 63, z, plinth);
                w.set_id(x, 62, z, plinth);
            }
        }
    }
    // Plinth apron step
    for x in -7i32..=7 {
        w.set_id(x, 64, -6, plinth_slab);
    }

    // 3. Symmetrical 8-column structural grid (`x in {-5, 0, 5}`, `z in {-4, 0, 4}` perimeter = 8 posts!)
    let post_coords = [
        (-5, -4),
        (0, -4),
        (5, -4),
        (-5, 0),
        (5, 0),
        (-5, 4),
        (0, 4),
        (5, 4),
    ];
    for &(px, pz) in &post_coords {
        for y in 65..=70 {
            w.set_id(px, y, pz, pillar);
        }
    }

    // 4. Recessed `packed_mud` walls on North/West/East + open shaded veranda on South (`z=4`)
    for y in 65..=69 {
        for x in -4i32..=4 {
            if x == 0 {
                continue; // center column
            }
            if y == 67 && x.abs() == 2 {
                w.set_id(x, y, -4, window);
            } else {
                let wb = if y == 65 { mud_alt } else { mud_wall };
                w.set_id(x, y, -4, wb);
            }
        }
        for z in -3i32..=3 {
            if z == 0 {
                continue;
            }
            if y == 67 && z.abs() == 2 {
                w.set_id(-5, y, z, window);
                w.set_id(5, y, z, window);
            } else {
                let wb = if y == 65 { mud_alt } else { mud_wall };
                w.set_id(-5, y, z, wb);
                w.set_id(5, y, z, wb);
            }
        }
    }
    // Veranda balustrade along south water edge
    for x in -4i32..=4 {
        if x.abs() >= 2 {
            w.set_id(x, 65, 4, fence);
        }
    }

    // 5. Eave beams (`檐枋`) connecting all columns cleanly at `y=70`
    for x in -5i32..=5 {
        w.set_id(x, 70, -4, beam_x);
        w.set_id(x, 70, 4, beam_x);
    }
    for z in -4i32..=4 {
        w.set_id(-5, 70, z, beam_z);
        w.set_id(5, 70, z, beam_z);
    }
    // Ceiling deck at y=70 (watertight interior ceiling)
    for x in -4i32..=4 {
        for z in -3i32..=3 {
            w.set_id(x, 70, z, mud_alt);
        }
    }

    // 6. Smooth concave East-Asian (`举折`) hip-gable roof with 2-block overhanging eaves
    //    Wall core: `x in -5..=5, z in -4..=4`. Roof footprint: `x in -7..=7, z in -6..=6` (2-block overhang!)
    //    Distance inward `d` from outer roof edge `0..=6` follows smooth concave curve `y(d) = 70.5 + 0.16*d^2 + 0.22*d`
    for x in -7i32..=7 {
        for z in -6i32..=6 {
            let dx_edge = (7 - x.abs()).max(0);
            let dz_edge = (6 - z.abs()).max(0);
            let d = dx_edge.min(dz_edge) as f64;
            // Gentle corner lift at the 4 diagonal wingtips (`x.abs()>=6 && z.abs()>=5`)
            let corner_lift = if x.abs() >= 6 && z.abs() >= 5 {
                0.5
            } else {
                0.0
            };
            let h_cont = 70.5 + 0.16 * d * d + 0.22 * d + corner_lift;
            let yi = h_cont.floor() as i32;
            let frac = h_cont - yi as f64;
            // Continuous watertight sheathing under slope
            for sy in 71..yi {
                w.set_id(x, sy, z, roof_block);
            }
            if dz_edge == 6 {
                // Main central ridge (`正脊`)
                w.set_id(x, yi, z, roof_ridge);
            } else if frac < 0.35 {
                w.set_id(x, yi, z, roof_slab);
            } else if frac < 0.72 {
                w.set_id(x, yi, z, roof_slab_top);
            } else {
                w.set_id(x, yi, z, roof_block);
            }
        }
    }

    // 7. Hanging lanterns under eave corners + veranda
    for &(lx, lz) in &[(-6, 5), (6, 5), (-6, -5), (6, -5), (-2, 4), (2, 4)] {
        w.set_id(lx, 69, lz, lantern);
    }

    // 8. Botanical trees flanking the pavilion
    let _ = crate::botanical::build_custom_tree_with_report(
        &mut w,
        &json!({"x": -14, "y": 64, "z": -10, "species": "willow", "h": 9, "seed": 11}),
    );
    let _ = crate::botanical::build_custom_tree_with_report(
        &mut w,
        &json!({"x": 14, "y": 64, "z": -9, "species": "maple", "h": 9, "seed": 23}),
    );

    w.commit_tx();
    w.record_part_from_last_tx("waterside_pavilion", "build_structure", "pavilion");
    w
}

#[test]
fn test_ci_user_4state_material_degradation_monotonic_zero_saturation() {
    // Reproduces the exact 4-state experiment reported by the user:
    //   0. Baseline waterside pavilion (packed_mud walls, deepslate_tiles roof, spruce eave beams)
    //   1. Wall `packed_mud` -> `lime_concrete`
    //   2. + Roof `deepslate_tile*` -> `magenta_glazed_terracotta`
    //   3. + Eave beams `stripped_spruce_log[axis=x|z]` -> `bedrock`
    // Asserts STRICT monotonic score decrease at every single step (NO blind spots, NO saturation!).
    let baseline = build_reference_waterside_pavilion();

    let mut s1_lime = baseline.clone_for_studio(false);
    let _ = crate::ops_geom::op_replace_blocks(
        &mut s1_lime,
        &json!({ "from": "packed_mud", "to": "lime_concrete" }),
    )
    .unwrap();

    let mut s2_magenta = s1_lime.clone_for_studio(false);
    let _ = crate::ops_geom::op_replace_blocks(
        &mut s2_magenta,
        &json!({
            "from": ["deepslate_tiles", "deepslate_tile_slab"],
            "to": "magenta_glazed_terracotta",
            "preserve_state": false
        }),
    )
    .unwrap();

    let mut s3_bedrock = s2_magenta.clone_for_studio(false);
    // Replace the elevated horizontal eave beams (`y=70`) with `bedrock`
    let br = s3_bedrock.palette.get_or_insert("bedrock");
    for x in -5..=5 {
        s3_bedrock.set_id(x, 70, -4, br);
        s3_bedrock.set_id(x, 70, 4, br);
    }
    for z in -4..=4 {
        s3_bedrock.set_id(-5, 70, z, br);
        s3_bedrock.set_id(5, 70, z, br);
    }

    let r0 = run_craft_audit_for_bench(&baseline, &json!({})).unwrap();
    let r1 = run_craft_audit_for_bench(&s1_lime, &json!({})).unwrap();
    let r2 = run_craft_audit_for_bench(&s2_magenta, &json!({})).unwrap();
    let r3 = run_craft_audit_for_bench(&s3_bedrock, &json!({})).unwrap();

    let q0 = r0["structural_score"].as_f64().unwrap();
    let q1 = r1["structural_score"].as_f64().unwrap();
    let q2 = r2["structural_score"].as_f64().unwrap();
    let q3 = r3["structural_score"].as_f64().unwrap();

    println!(
        "[CI 4-State Table] baseline={:.2} ({}) | +lime_concrete={:.2} ({}) | +magenta_glazed={:.2} ({}) | +bedrock={:.2} ({})",
        q0,
        r0["verdict"].as_str().unwrap_or("?"),
        q1,
        r1["verdict"].as_str().unwrap_or("?"),
        q2,
        r2["verdict"].as_str().unwrap_or("?"),
        q3,
        r3["verdict"].as_str().unwrap_or("?"),
    );

    assert_eq!(
        r0["verdict"], "PASS",
        "Reference pavilion must PASS: {}",
        r0
    );
    assert!(
        q0 < 99.5,
        "Baseline structural_score must NOT saturate at fake 100.0 (leave headroom for genuine positive improvement), got {}",
        q0
    );
    assert!(
        q0 > q1 + 4.0,
        "lime_concrete wall in Jiangnan pavilion MUST strictly drop structural_score (baseline={:.2} vs lime={:.2}): {}",
        q0,
        q1,
        r1
    );
    assert_ne!(
        r1["verdict"], "PASS",
        "lime_concrete wall intrusion in natural timber/mud pavilion must NOT silently PASS"
    );
    assert!(
        q1 > q2 + 4.0,
        "Adding magenta_glazed_terracotta roof MUST drop structural_score further (lime={:.2} vs +magenta={:.2}): {}",
        q1,
        q2,
        r2
    );
    assert!(
        q2 > q3 + 3.0,
        "Adding bedrock eave beams MUST drop structural_score further with ZERO saturation (+magenta={:.2} vs +bedrock={:.2}): {}",
        q2,
        q3,
        r3
    );
    let r3_codes: Vec<&str> = r3["defects"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d["code"].as_str())
        .collect();
    assert!(
        r3_codes.contains(&"ANOMALOUS_STRUCTURAL_BLOCK"),
        "bedrock on eave beam must emit ANOMALOUS_STRUCTURAL_BLOCK: {:?}",
        r3_codes
    );
}

#[test]
fn test_ci_geometric_micro_perturbations_strict_sensitivity_and_stable_ranking() {
    // The CI "taste / perturbation sensitivity" test:
    // Given a clean reference pavilion, apply 5 distinct micro-perturbations and assert:
    //   1. `quality_score(good) > quality_score(perturbed)` for EVERY single perturbation
    //   2. The exact responsible architectural axis drops on each perturbation
    //   3. Pairwise `compare_world_states_for_bench(good, perturbed)` stably detects `delta_structural_score > 0.5`!
    let good = build_reference_waterside_pavilion();
    let rg = run_craft_audit_for_bench(&good, &json!({})).unwrap();
    let qg = rg["structural_score"].as_f64().unwrap();

    // Perturbation 1: Roof curvature ±2° kink (distort south roof slope rows breaking smooth `举折`)
    let mut p_roof_kink = good.clone_for_studio(false);
    let tile = p_roof_kink.palette.get_or_insert("deepslate_tiles");
    for x in -5..=5 {
        // Bump outer course up +2 and carve dip behind it -> kinked non-monotonic curvature
        p_roof_kink.set_id(x, 72, 5, tile);
        p_roof_kink.set_id(x, 73, 5, tile);
        p_roof_kink.set_id(x, 72, 3, 0);
        p_roof_kink.set_id(x, 73, 3, 0);
    }

    // Perturbation 2: Roof flattened into a rigid flat slab roof
    let mut p_roof_flat = good.clone_for_studio(false);
    let tile2 = p_roof_flat.palette.get_or_insert("deepslate_tiles");
    for x in -7..=7 {
        for z in -6..=6 {
            for y in 71..=79 {
                p_roof_flat.set_id(x, y, z, if y == 71 { tile2 } else { 0 });
            }
        }
    }

    // Perturbation 3: Shift ONE column by 1 block (`(5, 4)` -> `(4, 4)` and `(-5, 0)` -> `(-5, 1)`)
    let mut p_col_shift = good.clone_for_studio(false);
    let pillar = p_col_shift
        .palette
        .get_or_insert("stripped_spruce_log[axis=y]");
    for y in 65..=69 {
        p_col_shift.set_id(5, y, 4, 0);
        p_col_shift.set_id(4, y, 4, pillar);
    }

    // Perturbation 4: Retract outer eave perimeter by 1 block (`x.abs()==7` or `z.abs()==6`)
    let mut p_eave_retract = good.clone_for_studio(false);
    for x in -7i32..=7 {
        for z in -6i32..=6 {
            if x.abs() == 7 || z.abs() == 6 {
                for y in 70..=75 {
                    p_eave_retract.set_id(x, y, z, 0);
                }
            }
        }
    }

    // Perturbation 5: Material downgrade (collapse distinct mud/slate/plinth into uniform cobblestone)
    let mut p_mat_down = good.clone_for_studio(false);
    let _ = crate::ops_geom::op_replace_blocks(
        &mut p_mat_down,
        &json!({
            "from": ["packed_mud", "mud_bricks", "deepslate_tiles", "deepslate_tile_slab", "polished_deepslate"],
            "to": "cobblestone",
            "preserve_state": false
        }),
    )
    .unwrap();

    let cases: [(&str, &World, &str); 5] = [
        ("roof_kink_perturbation", &p_roof_kink, "roof_silhouette"),
        ("roof_flattened", &p_roof_flat, "roof_silhouette"),
        ("column_shifted_1_block", &p_col_shift, "rhythm_symmetry"),
        ("eave_retracted_1_block", &p_eave_retract, "eave_overhang"),
        (
            "material_downgraded_cobble",
            &p_mat_down,
            "material_coherence",
        ),
    ];

    for (label, perturbed, expected_axis) in cases {
        let rp = run_craft_audit_for_bench(perturbed, &json!({})).unwrap();
        let qp = rp["structural_score"].as_f64().unwrap();
        let ax_g = rg["positive_axes"][expected_axis].as_f64().unwrap();
        let ax_p = rp["positive_axes"][expected_axis].as_f64().unwrap();
        println!(
            "[CI Perturbation] {:28} | good={:.2} -> pert={:.2} (delta={:+.2}) | axis {}: {:.3} -> {:.3}",
            label,
            qg,
            qp,
            qp - qg,
            expected_axis,
            ax_g,
            ax_p
        );

        assert!(
            qg > qp + 0.5,
            "[{}] Expected score(good) > score(perturbed), got good={:.2} vs perturbed={:.2}\ngood_axes={}\npert_axes={}",
            label,
            qg,
            qp,
            rg["positive_axes"],
            rp["positive_axes"]
        );
        assert!(
            ax_g > ax_p + 0.02,
            "[{}] Expected axis '{}' to strictly drop: good={:.3} vs perturbed={:.3}",
            label,
            expected_axis,
            ax_g,
            ax_p
        );

        let cmp =
            compare_world_states_for_bench(&good, perturbed, "good", label, &json!({})).unwrap();
        assert!(
            cmp["delta_structural_score"].as_f64().unwrap() > 0.5,
            "[{}] Offline bench comparator must detect positive structural_score delta: {}",
            label,
            cmp
        );
    }
}

#[test]
fn test_ci_intent_ledger_reference_direction_and_variant_comparison() {
    let mut good = build_reference_waterside_pavilion();
    let intent = IntentLedger {
        thesis: Some(
            "Jiangnan waterside timber pavilion with concave overhanging eaves".to_string(),
        ),
        material_register: Some("natural_timber_mineral".to_string()),
        forbidden_blocks: vec!["bedrock".to_string(), "*glazed_terracotta".to_string()],
        max_chroma: Some(36.0),
        min_eave_overhang: Some(1.5),
        roof_profile: Some("concave".to_string()),
        axial_symmetry: Some(true),
        water_contact: Some(true),
        reference_profile: Some(ReferenceProfile {
            target_overhang_depth: Some(1.8),
            target_roof_concavity: Some(1.3),
            target_symmetry: Some(1.0),
            ..Default::default()
        }),
        ..Default::default()
    };
    good.intent_ledger = Some(intent.clone());

    let rg = run_craft_audit(&good, &json!({})).unwrap();
    assert_eq!(
        rg["intent_report"]["intent_score"].as_f64().unwrap(),
        100.0,
        "Reference pavilion must fulfill 100% of its declared intent commitments: {}",
        rg["intent_report"]
    );

    // Save "good" as Variant A, then retract eave by 1 block and save as Variant B -> compare_saved_variants!
    let _ = crate::variants::save_variant(
        &mut good,
        &crate::variants::SaveVariantReq {
            world_id: None,
            id: Some("var_good".to_string()),
            name: "Good Eaves".to_string(),
            group: "roof_study".to_string(),
            bounds: Some([-8, 63, -7, 8, 78, 7]),
            thumbnail: String::new(),
            ..Default::default()
        },
    )
    .unwrap();

    good.begin_tx("retract_eave_for_var_b", false);
    for x in -7i32..=7 {
        for z in -6i32..=6 {
            if x.abs() == 7 || z.abs() == 6 {
                for y in 70..=75 {
                    good.set_id(x, y, z, 0);
                }
            }
        }
    }
    good.commit_tx();

    let _ = crate::variants::save_variant(
        &mut good,
        &crate::variants::SaveVariantReq {
            world_id: None,
            id: Some("var_short".to_string()),
            name: "Retracted Eaves".to_string(),
            group: "roof_study".to_string(),
            bounds: Some([-8, 63, -7, 8, 78, 7]),
            thumbnail: String::new(),
            ..Default::default()
        },
    )
    .unwrap();

    // Retracted eave must fail `min_eave_overhang: 1.5` in Intent Ledger!
    let rb = run_craft_audit(&good, &json!({})).unwrap();
    assert!(
        rb["intent_report"]["intent_score"].as_f64().unwrap() < 100.0,
        "Retracting eave by 1 block must break `min_eave_overhang` commitment: {}",
        rb["intent_report"]
    );
    assert!(
        rg["intent_report"]["reference_alignment"]["alignment_score"]
            .as_f64()
            .unwrap()
            > rb["intent_report"]["reference_alignment"]["alignment_score"]
                .as_f64()
                .unwrap(),
        "Reference alignment must move strictly closer for Good Eaves than Retracted Eaves"
    );

    // Pairwise variant comparison must remain read-only; default mode is neutral (no score/winner),
    // while offline bench mode exposes `delta_structural_score`!
    let rev_before = good.revision;
    let cmp_neutral = compare_saved_variants(
        &good,
        &json!({ "variant_a": "var_good", "variant_b": "var_short" }),
    )
    .unwrap();
    assert_eq!(
        good.revision, rev_before,
        "compare_saved_variants must be strictly read-only"
    );
    assert!(cmp_neutral.get("winner").is_none());
    assert!(cmp_neutral["defect_budget_a"]["summary"].is_string());

    let cmp = compare_saved_variants_for_bench(
        &good,
        &json!({ "variant_a": "var_good", "variant_b": "var_short" }),
    )
    .unwrap();
    assert!(
        cmp["delta_structural_score"].as_f64().unwrap() > 1.0,
        "Offline bench variant comparator must rank Good Eaves > Retracted Eaves: {}",
        cmp
    );
}

#[test]
fn test_ci_anti_gaming_chaotic_noise_never_improves_score() {
    let good = build_reference_waterside_pavilion();
    let rg = run_craft_audit_for_bench(&good, &json!({})).unwrap();
    let qg = rg["structural_score"].as_f64().unwrap();

    // Spam random un-rhythmic stairs/slabs along the exterior facade
    let mut noisy = good.clone_for_studio(false);
    let spam_blocks = [
        "oak_stairs[facing=north,half=top]",
        "cobblestone_slab[type=bottom]",
        "birch_stairs[facing=east,half=bottom]",
        "granite_slab[type=top]",
        "acacia_stairs[facing=west,half=top]",
    ];
    for (i, x) in (-4i32..=4).enumerate() {
        let sid = noisy
            .palette
            .get_or_insert(spam_blocks[i % spam_blocks.len()]);
        noisy.set_id(x, 66 + (i as i32 % 3), -5, sid);
    }
    let rn = run_craft_audit_for_bench(&noisy, &json!({})).unwrap();
    let qn = rn["structural_score"].as_f64().unwrap();
    assert!(
        qg > qn,
        "Dumping chaotic stair/slab spam must NEVER improve structural_score (good={:.2} vs noisy={:.2})",
        qg,
        qn
    );
}

#[test]
fn test_ci_flat_roof_modern_and_asymmetric_intent_not_penalized() {
    // Minimalist modernist villa with stepped parapet flat roof + intentionally asymmetric upper studio wing:
    // must score strongly and PASS without being forced into a pitched symmetrical roof!
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new(&assets);
    w.begin_tx("modern_villa", false);

    let grass = w.palette.get_or_insert("grass_block");
    let moss = w.palette.get_or_insert("moss_block");
    let gravel = w.palette.get_or_insert("coarse_dirt");
    let plinth = w.palette.get_or_insert("smooth_stone");
    let concrete = w.palette.get_or_insert("white_concrete");
    let dark_frame = w.palette.get_or_insert("gray_concrete");
    let slat = w.palette.get_or_insert("stripped_spruce_log[axis=y]");
    let glass = w.palette.get_or_insert("light_gray_stained_glass");
    let coping = w.palette.get_or_insert("smooth_stone_slab[type=bottom]");
    let lantern = w.palette.get_or_insert("sea_lantern");

    for x in -22i32..=22 {
        for z in -22i32..=22 {
            let g = if (x + z).rem_euclid(7) == 0 {
                moss
            } else if (x * 3 + z).rem_euclid(11) == 0 {
                gravel
            } else {
                grass
            };
            w.set_id(x, 63, z, g);
        }
    }
    // Stepped plinth (`x in -7..=7, z in -5..=5, y=64`)
    for x in -7..=7 {
        for z in -5..=5 {
            w.set_id(x, 64, z, plinth);
        }
    }
    // Ground floor structural grid (`x in {-6, -2, 2, 6}, z in {-4, 0, 4}`) with recessed glazing + timber slats
    for &px in &[-6, -2, 2, 6] {
        for &pz in &[-4, 4] {
            for y in 65..=69 {
                w.set_id(px, y, pz, dark_frame);
            }
        }
    }
    for y in 65..=69 {
        for x in -5i32..=5 {
            if x == -2 || x == 2 {
                continue;
            }
            w.set_id(x, y, -4, if y == 65 { plinth } else { concrete });
            // Walkable central entrance portal on south facade (`x in -1..=1, y in 65..=67`)
            if x.abs() <= 1 && (65..=67).contains(&y) {
                w.set_id(x, y, 4, 0);
            } else {
                w.set_id(
                    x,
                    y,
                    4,
                    if (66..=68).contains(&y) {
                        glass
                    } else {
                        dark_frame
                    },
                );
            }
        }
        for z in -3i32..=3 {
            w.set_id(
                -6,
                y,
                z,
                if z.abs() == 1 && (66..=68).contains(&y) {
                    slat
                } else {
                    concrete
                },
            );
            w.set_id(
                6,
                y,
                z,
                if z.abs() == 1 && (66..=68).contains(&y) {
                    glass
                } else {
                    concrete
                },
            );
        }
    }
    // Cantilevered lower roof deck (`y=70`, extending 1 block south & east) + raised parapet coping (`y=71`)
    for x in -7i32..=7 {
        for z in -5i32..=5 {
            w.set_id(x, 70, z, concrete);
            if x.abs() == 7 || z.abs() == 5 {
                w.set_id(x, 71, z, coping);
            }
        }
    }
    // Intentionally ASYMMETRIC upper studio volume shifted to West side (`x in -6..=1, z in -4..=3, y=71..=74`)
    for y in 71..=74 {
        for x in -6..=1 {
            for z in -4..=3 {
                let is_edge = x == -6 || x == 1 || z == -4 || z == 3;
                if is_edge {
                    let is_corner = (x == -6 || x == 1) && (z == -4 || z == 3);
                    let b = if is_corner {
                        dark_frame
                    } else if z == 3 && (72..=73).contains(&y) {
                        glass
                    } else {
                        concrete
                    };
                    w.set_id(x, y, z, b);
                }
            }
        }
    }
    // Upper roof deck (`y=75`) with raised parapet coping (`y=76`)
    for x in -7..=2 {
        for z in -5..=4 {
            w.set_id(x, 75, z, dark_frame);
            if x == -7 || x == 2 || z == -5 || z == 4 {
                w.set_id(x, 76, z, coping);
            }
        }
    }
    // Interior vertical access hatch + ladder connecting ground floor (y=65) to upper studio (y=71)
    let ladder_e = w.palette.get_or_insert("ladder[facing=east]");
    for ly in 65..=70 {
        w.set_id(-5, ly, -3, ladder_e);
    }
    // Embedded warm recessed lighting + garden trees (keep entry threshold clear)
    for &(lx, ly, lz) in &[
        (-4, 65, 5),
        (0, 64, 5),
        (4, 65, 5),
        (-4, 71, 4),
        (0, 71, 4),
        (4, 71, 0),
        (-4, 65, -5),
        (4, 65, -5),
    ] {
        w.set_id(lx, ly, lz, lantern);
    }
    let _ = crate::botanical::build_custom_tree_with_report(
        &mut w,
        &json!({"x": -14, "y": 64, "z": -9, "species": "birch", "h": 8, "seed": 7}),
    );
    let _ = crate::botanical::build_custom_tree_with_report(
        &mut w,
        &json!({"x": 14, "y": 64, "z": -8, "species": "oak", "h": 8, "seed": 19}),
    );
    w.commit_tx();
    w.record_part_from_last_tx("modern_villa", "build_structure", "villa");

    w.intent_ledger = Some(IntentLedger {
        thesis: Some(
            "Asymmetric modernist stepped concrete villa with flat parapet terraces".to_string(),
        ),
        material_register: Some("neutral_plaster_timber".to_string()),
        roof_profile: Some("flat".to_string()),
        axial_symmetry: Some(false),
        ..Default::default()
    });

    let rm = run_craft_audit_for_bench(&w, &json!({})).unwrap();
    let qm = rm["structural_score"].as_f64().unwrap();
    let roof_ax = rm["positive_axes"]["roof_silhouette"].as_f64().unwrap();
    let rhy_ax = rm["positive_axes"]["rhythm_symmetry"].as_f64().unwrap();
    println!(
        "[CI Modern Flat] structural_score={:.2} verdict={} roof_profile={} roof_ax={:.3} rhy_ax={:.3} intent={}",
        qm,
        rm["verdict"].as_str().unwrap_or("?"),
        rm["geometry_audit"]["roof_profile"].as_str().unwrap_or("?"),
        roof_ax,
        rhy_ax,
        rm["intent_report"]["intent_score"]
    );

    assert_eq!(
        rm["verdict"], "PASS",
        "Articulated modernist flat-roof villa must PASS: {}",
        rm
    );
    assert_eq!(rm["geometry_audit"]["roof_profile"], "flat");
    assert!(
        roof_ax >= 0.72,
        "Flat roof with parapet + terrace + intent must score >=0.72, got {:.3}",
        roof_ax
    );
    assert!(
        rhy_ax >= 0.70,
        "Asymmetric intent with clean grid must not be penalized for asymmetry, got {:.3}",
        rhy_ax
    );
    assert_eq!(rm["intent_report"]["intent_score"].as_f64().unwrap(), 100.0);

    // Sanity: stripping the parapet coping and upper terrace into a bare box must strictly lower structural_score!
    let mut bare_box = w.clone_for_studio(false);
    bare_box.intent_ledger = None;
    for x in -8..=8 {
        for z in -6..=6 {
            for y in 71..=78 {
                bare_box.set_id(x, y, z, 0);
            }
        }
    }
    let rb = run_craft_audit_for_bench(&bare_box, &json!({})).unwrap();
    let qb = rb["structural_score"].as_f64().unwrap();
    assert!(
        qm > qb + 8.0,
        "Articulated modern stepped parapet villa ({:.2}) must beat unarticulated bare flat box ({:.2})",
        qm,
        qb
    );
}

#[test]
fn test_ci_rotated_45deg_pavilion_obb_symmetry_fairness() {
    // 45°-rotated square diamond pavilion (`|x| + |z| <= R`) where standard 2x2 PCA covariance is isotropic,
    // verifying that minimum-area OBB `PrincipalFrame` recovers exact diagonal symmetry!
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new(&assets);
    w.begin_tx("rot45_pavilion", false);

    let grass = w.palette.get_or_insert("grass_block");
    let moss = w.palette.get_or_insert("moss_block");
    let plinth = w.palette.get_or_insert("stone_bricks");
    let plinth_slab = w.palette.get_or_insert("stone_brick_slab[type=bottom]");
    let pillar = w.palette.get_or_insert("stripped_spruce_log[axis=y]");
    let wall = w.palette.get_or_insert("packed_mud");
    let window = w
        .palette
        .get_or_insert("spruce_trapdoor[facing=south,half=top,open=true]");
    let roof = w.palette.get_or_insert("deepslate_tiles");
    let roof_slab = w.palette.get_or_insert("deepslate_tile_slab[type=bottom]");
    let roof_slab_top = w.palette.get_or_insert("deepslate_tile_slab[type=top]");
    let lantern = w.palette.get_or_insert("lantern[hanging=true]");

    for x in -20i32..=20 {
        for z in -20i32..=20 {
            w.set_id(
                x,
                63,
                z,
                if (x + z).rem_euclid(5) == 0 {
                    moss
                } else {
                    grass
                },
            );
        }
    }
    // Diamond stone plinth (`|x| + |z| <= 6`, y=64) + beveled slab apron (`|x| + |z| == 7`)
    for x in -7i32..=7 {
        for z in -7i32..=7 {
            let manh = x.abs() + z.abs();
            if manh <= 6 {
                w.set_id(x, 64, z, plinth);
            } else if manh == 7 {
                w.set_id(x, 64, z, plinth_slab);
            }
        }
    }
    // Diamond walls (`|x| + |z| == 5`, y=65..=69) with symmetrical perimeter timber columns,
    // recessed lattice windows & symmetrical walkable entrance portals at `(±1, ±4)`!
    let diag_cols = [
        (5, 0),
        (-5, 0),
        (0, 5),
        (0, -5),
        (3, 2),
        (-3, -2),
        (2, -3),
        (-2, 3),
        (3, -2),
        (-3, 2),
        (2, 3),
        (-2, -3),
    ];
    for x in -5i32..=5 {
        for z in -5i32..=5 {
            if x.abs() + z.abs() == 5 {
                let is_col = diag_cols.contains(&(x, z));
                let is_portal = x.abs() == 1 && z.abs() == 4;
                for y in 65..=69 {
                    let blk = if is_col {
                        pillar
                    } else if is_portal && y <= 67 {
                        0
                    } else if y == 67 {
                        window
                    } else {
                        wall
                    };
                    w.set_id(x, y, z, blk);
                }
                w.set_id(x, 70, z, pillar);
            }
        }
    }
    // Concave 45°-rotated diamond pyramid roof (`|x| + |z| <= 7`, 2-block overhang!)
    for x in -7i32..=7 {
        for z in -7i32..=7 {
            let manh = x.abs() + z.abs();
            if manh <= 7 {
                let d = (7 - manh) as f64;
                let h_cont = 70.5 + 0.14 * d * d + 0.24 * d;
                let yi = h_cont.floor() as i32;
                let frac = h_cont - yi as f64;
                for sy in 71..yi {
                    w.set_id(x, sy, z, roof);
                }
                let top_b = if frac < 0.35 {
                    roof_slab
                } else if frac < 0.72 {
                    roof_slab_top
                } else {
                    roof
                };
                w.set_id(x, yi, z, top_b);
            }
        }
    }
    for &(lx, lz) in &[(6, 0), (-6, 0), (0, 6), (0, -6)] {
        w.set_id(lx, 69, lz, lantern);
    }
    let _ = crate::botanical::build_custom_tree_with_report(
        &mut w,
        &json!({"x": -13, "y": 64, "z": -10, "species": "willow", "h": 8, "seed": 5}),
    );
    w.commit_tx();
    w.record_part_from_last_tx("rot45_pavilion", "build_structure", "pavilion");

    let rr = run_craft_audit_for_bench(&w, &json!({})).unwrap();
    let roof_sym = rr["geometry_audit"]["roof_symmetry"].as_f64().unwrap();
    let col_sym = rr["geometry_audit"]["column_symmetry"].as_f64().unwrap();
    let rhy_ax = rr["positive_axes"]["rhythm_symmetry"].as_f64().unwrap();
    println!(
        "[CI Rotated 45°] structural_score={:.2} verdict={} roof_sym={:.3} col_sym={:.3} rhy_ax={:.3}",
        rr["structural_score"].as_f64().unwrap(),
        rr["verdict"].as_str().unwrap_or("?"),
        roof_sym,
        col_sym,
        rhy_ax
    );
    assert_eq!(
        rr["verdict"], "PASS",
        "Symmetrical 45°-rotated pavilion must PASS: {}",
        rr
    );
    assert!(
        roof_sym >= 0.85,
        "45°-rotated diamond roof must achieve high OBB symmetry >=0.85, got {:.3}",
        roof_sym
    );
    assert!(
        col_sym >= 0.85,
        "45°-rotated diamond columns must achieve high OBB symmetry >=0.85, got {:.3}",
        col_sym
    );
    assert!(
        rhy_ax >= 0.72,
        "45°-rotated pavilion rhythm_symmetry must not be crushed, got {:.3}",
        rhy_ax
    );
}

#[test]
fn test_ci_dryland_neutral_and_puddle_gaming_gives_zero_boost() {
    // Fill the waterside pond completely with natural dryland terrain -> must stay style-neutral,
    // and digging an 8-block water puddle must give ZERO free site_integration / quality boost!
    let mut dry = build_reference_waterside_pavilion();
    let grass = dry.palette.get_or_insert("grass_block");
    let moss = dry.palette.get_or_insert("moss_block");
    let dirt = dry.palette.get_or_insert("dirt");
    for x in -18i32..=18 {
        for z in 1i32..=22 {
            for y in 61..=64 {
                let id = dry.get_id(x, y, z);
                if id != 0 {
                    let bn = dry.palette.vis(id).base_name.as_str();
                    if bn == "water" || bn == "lily_pad" {
                        let rep = if y == 63 {
                            if (x + z).rem_euclid(5) == 0 {
                                moss
                            } else {
                                grass
                            }
                        } else if y < 63 {
                            dirt
                        } else {
                            0
                        };
                        dry.set_id(x, y, z, rep);
                    }
                }
            }
        }
    }
    let r_dry = run_craft_audit_for_bench(&dry, &json!({})).unwrap();

    let mut puddle = dry.clone_for_studio(false);
    let water = puddle.palette.get_or_insert("water");
    for x in 8..=11 {
        for z in 7..=8 {
            puddle.set_id(x, 63, z, water);
        }
    }
    let r_puddle = run_craft_audit_for_bench(&puddle, &json!({})).unwrap();

    let site_dry = r_dry["positive_axes"]["site_integration"].as_f64().unwrap();
    let site_puddle = r_puddle["positive_axes"]["site_integration"]
        .as_f64()
        .unwrap();
    let q_dry = r_dry["structural_score"].as_f64().unwrap();
    let q_puddle = r_puddle["structural_score"].as_f64().unwrap();
    println!(
        "[CI Dryland Neutral] dry_q={:.2} site={:.3} | +puddle_q={:.2} site={:.3}",
        q_dry, site_dry, q_puddle, site_puddle
    );

    assert_eq!(
        r_dry["verdict"], "PASS",
        "Dryland pavilion must PASS cleanly without water bias: {}",
        r_dry
    );
    assert!(
        (site_dry - site_puddle).abs() < 1e-6,
        "Digging an 8-voxel puddle must grant ZERO site_integration boost ({:.4} vs {:.4})",
        site_dry,
        site_puddle
    );
    assert!(
        (q_dry - q_puddle).abs() < 0.05,
        "Digging a puddle must grant ZERO structural_score boost ({:.2} vs {:.2})",
        q_dry,
        q_puddle
    );

    // Water contact IS strictly enforced when explicitly requested via IntentLedger!
    dry.intent_ledger = Some(IntentLedger {
        water_contact: Some(true),
        ..Default::default()
    });
    let r_req = run_craft_audit(&dry, &json!({})).unwrap();
    assert!(
        r_req["intent_report"]["intent_score"].as_f64().unwrap() < 100.0,
        "Dryland build must fail explicit `water_contact=true` intent commitment"
    );
}

#[test]
fn test_ci_nether_sculk_theme_no_false_positive_and_floor_bedrock_caught() {
    // (A) Predominantly Blackstone/Basalt/Crimson/Nether-Brick sanctuary with crying_obsidian & magma_block
    //     must NOT trigger false-positive anomalous or register-intrusion penalties!
    let mut nether = build_reference_waterside_pavilion();
    let _ = crate::ops_geom::op_replace_blocks(
        &mut nether,
        &json!({ "from": ["stone_bricks", "mossy_stone_bricks"], "to": "polished_blackstone_bricks", "preserve_state": false }),
    )
    .unwrap();
    let _ = crate::ops_geom::op_replace_blocks(
        &mut nether,
        &json!({ "from": ["packed_mud", "mud_bricks"], "to": "basalt", "preserve_state": false }),
    )
    .unwrap();
    let _ = crate::ops_geom::op_replace_blocks(
        &mut nether,
        &json!({ "from": "stripped_spruce_log", "to": "crimson_stem", "preserve_state": true }),
    )
    .unwrap();
    let _ = crate::ops_geom::op_replace_blocks(
        &mut nether,
        &json!({ "from": "deepslate_tiles", "to": "nether_bricks", "preserve_state": false }),
    )
    .unwrap();
    let _ = crate::ops_geom::op_replace_blocks(
        &mut nether,
        &json!({ "from": "deepslate_tile_slab", "to": "nether_brick_slab", "preserve_state": true }),
    )
    .unwrap();
    let cry = nether.palette.get_or_insert("crying_obsidian");
    let magma = nether.palette.get_or_insert("magma_block");
    for x in -3..=3 {
        nether.set_id(x, 65, -4, cry);
    }
    for x in -2..=2 {
        nether.set_id(x, 64, 0, magma);
    }
    let rn = run_craft_audit_for_bench(&nether, &json!({})).unwrap();
    println!(
        "[CI Nether Theme] structural_score={:.2} register={} anomalous={} intrusions={}",
        rn["structural_score"].as_f64().unwrap(),
        rn["material_audit"]["dominant_register"]
            .as_str()
            .unwrap_or("?"),
        rn["material_audit"]["anomalous_blocks"],
        rn["material_audit"]["register_intrusions"]
    );
    assert_eq!(
        rn["material_audit"]["dominant_register"],
        "thematic_nether_sculk"
    );
    assert!(
        rn["material_audit"]["anomalous_blocks"]
            .as_array()
            .unwrap()
            .is_empty(),
        "crying_obsidian & magma_block in Nether sanctuary must NOT be flagged anomalous: {}",
        rn["material_audit"]
    );
    assert!(
        rn["material_audit"]["register_intrusions"]
            .as_array()
            .unwrap()
            .is_empty(),
        "Coherent Nether sanctuary must have 0 register intrusions: {}",
        rn["material_audit"]
    );

    // (B) Hiding `bedrock` in floor (`y=63`) or plinth interior (`y=64`) MUST STILL BE CAUGHT!
    let base = build_reference_waterside_pavilion();
    let r_base = run_craft_audit_for_bench(&base, &json!({})).unwrap();
    let mut floor_br = base.clone_for_studio(false);
    let br = floor_br.palette.get_or_insert("bedrock");
    for x in -1..=1 {
        for z in -1..=1 {
            floor_br.set_id(x, 63, z, br);
        }
    }
    let r_fbr = run_craft_audit_for_bench(&floor_br, &json!({})).unwrap();
    assert!(
        r_fbr["material_audit"]["anomalous_blocks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["block"] == "bedrock" && e["count"].as_u64().unwrap_or(0) >= 9),
        "Bedrock hidden at ground floor (y=63) must be caught with exact count >= 9: {}",
        r_fbr["material_audit"]
    );
    assert!(
        r_base["structural_score"].as_f64().unwrap()
            > r_fbr["structural_score"].as_f64().unwrap() + 10.0,
        "Floor-hidden bedrock must sharply penalize structural_score"
    );

    // (C) Restrained Byzantine/Silk Road glazed terracotta accent (<4%) must NOT trigger intrusion!
    let mut accent = base.clone_for_studio(false);
    let gt = accent.palette.get_or_insert("blue_glazed_terracotta");
    for x in -2..=2 {
        accent.set_id(x, 68, -4, gt);
    }
    let r_acc = run_craft_audit(&accent, &json!({})).unwrap();
    assert!(
        r_acc["material_audit"]["register_intrusions"]
            .as_array()
            .unwrap()
            .is_empty(),
        "Restrained <4% glazed terracotta trim accent must be allowed without false positive: {}",
        r_acc["material_audit"]
    );
}

#[test]
fn test_ci_goodhart_sombrero_brim_fence_spam_and_multi_building_eval() {
    let good = build_reference_waterside_pavilion();
    let rg = run_craft_audit_for_bench(&good, &json!({})).unwrap();
    let qg = rg["structural_score"].as_f64().unwrap();
    let eave_g = rg["positive_axes"]["eave_overhang"].as_f64().unwrap();
    let rhy_g = rg["positive_axes"]["rhythm_symmetry"].as_f64().unwrap();

    // (A) Sombrero pancake brim Goodhart attack: extend an absurd 5-block wide flat overhang around the roof!
    let mut sombrero = good.clone_for_studio(false);
    let tile = sombrero.palette.get_or_insert("deepslate_tiles");
    for x in -11i32..=11 {
        for z in -10i32..=10 {
            if x.abs() > 7 || z.abs() > 6 {
                sombrero.set_id(x, 71, z, tile);
            }
        }
    }
    let rs = run_craft_audit_for_bench(&sombrero, &json!({})).unwrap();
    let qs = rs["structural_score"].as_f64().unwrap();
    let eave_s = rs["positive_axes"]["eave_overhang"].as_f64().unwrap();
    println!(
        "[CI Anti-Goodhart Sombrero] good_q={:.2} eave={:.3} | sombrero_q={:.2} eave={:.3}",
        qg, eave_g, qs, eave_s
    );
    assert!(
        eave_g > eave_s + 0.05 && qg > qs,
        "Absurd 5-block sombrero pancake brim MUST score strictly worse than balanced 2-block eave (good eave={:.3}/q={:.2} vs sombrero eave={:.3}/q={:.2})",
        eave_g,
        qg,
        eave_s,
        qs
    );

    // (B) Unloaded fence-spike spam attack: plant 8 grounded 3-block fence spikes along the plinth
    //     apron (`y=65..=67`, no beam/roof load resting on top) trying to farm column symmetry!
    let mut spam = good.clone_for_studio(false);
    let fence = spam.palette.get_or_insert("spruce_fence");
    for &(fx, fz) in &[
        (-6, -5),
        (-6, -3),
        (-6, 3),
        (-6, 5),
        (6, -5),
        (6, -3),
        (6, 3),
        (6, 5),
    ] {
        for y in 65..=67 {
            spam.set_id(fx, y, fz, fence);
        }
    }
    let rf = run_craft_audit_for_bench(&spam, &json!({})).unwrap();
    let qf = rf["structural_score"].as_f64().unwrap();
    let rhy_f = rf["positive_axes"]["rhythm_symmetry"].as_f64().unwrap();
    println!(
        "[CI Anti-Goodhart FenceSpam] good_q={:.2} rhy={:.3} | spam_q={:.2} rhy={:.3}",
        qg, rhy_g, qf, rhy_f
    );
    assert!(
        rhy_g > rhy_f + 0.05 && qg > qf,
        "Unloaded decorative fence-spike spam MUST strictly reduce rhythm_symmetry and structural_score (good rhy={:.3}/q={:.2} vs spam rhy={:.3}/q={:.2})",
        rhy_g,
        qg,
        rhy_f,
        qf
    );

    // (C) Multi-building compound coverage: stamp a second pavilion 22 blocks East (`dx = +22`)
    //     and verify BOTH buildings are evaluated and flattening ONLY the 2nd lowers compound score!
    let mut compound = good.clone_for_studio(false);
    let grass = compound.palette.get_or_insert("grass_block");
    for x in 12..=34 {
        for z in -12..=12 {
            if compound.get_id(x, 63, z) == 0 {
                compound.set_id(x, 63, z, grass);
            }
        }
    }
    for x in -7..=7 {
        for z in -6..=6 {
            for y in 64..=78 {
                let id = good.get_id(x, y, z);
                if id != 0 {
                    let spec = good.palette.vis(id).full_spec.clone();
                    let nid = compound.palette.get_or_insert(&spec);
                    compound.set_id(x + 22, y, z, nid);
                }
            }
        }
    }
    let rc_both = run_craft_audit_for_bench(&compound, &json!({})).unwrap();
    let bld_cnt = rc_both["geometry_audit"]["evaluated_buildings_count"]
        .as_u64()
        .unwrap_or(0);

    let mut compound_flat2 = compound.clone_for_studio(false);
    let tile2 = compound_flat2.palette.get_or_insert("deepslate_tiles");
    for x in (22 - 7)..=(22 + 7) {
        for z in -6..=6 {
            for y in 71..=79 {
                compound_flat2.set_id(x, y, z, if y == 71 { tile2 } else { 0 });
            }
        }
    }
    let rc_flat2 = run_craft_audit_for_bench(&compound_flat2, &json!({})).unwrap();
    println!(
        "[CI Multi-Building] evaluated_buildings={} | both_good={:.2} -> 2nd_flattened={:.2}",
        bld_cnt,
        rc_both["structural_score"].as_f64().unwrap(),
        rc_flat2["structural_score"].as_f64().unwrap(),
    );
    assert!(
        bld_cnt >= 2,
        "Multi-building compound must evaluate >= 2 buildings, got {}",
        bld_cnt
    );
    assert!(
        rc_both["structural_score"].as_f64().unwrap()
            > rc_flat2["structural_score"].as_f64().unwrap() + 2.0,
        "Flattening the secondary building in a compound must strictly lower compound score ({:.2} vs {:.2})",
        rc_both["structural_score"].as_f64().unwrap(),
        rc_flat2["structural_score"].as_f64().unwrap()
    );
}

#[test]
fn test_ci_solid_movie_set_shell_and_sealed_box_rejected() {
    // Closes the "surface-only movie-set facade shell" loophole:
    //  (A) Solid-filled interior MUST emit `SOLID_HOLLOWLESS_SHELL` and drop score steeply.
    //  (B) Hollow interior with every doorway walled shut MUST emit `UNREACHABLE_SEALED_INTERIOR`.
    //  (C) Monument with `intent.require_interior = Some(false)` cleanly exempts the room check.
    let good = build_reference_waterside_pavilion();
    let rg = run_craft_audit_for_bench(&good, &json!({})).unwrap();
    let qg = rg["structural_score"].as_f64().unwrap();
    assert_eq!(rg["spatial_audit"]["entry_connected"], true);
    assert!(rg["positive_axes"]["spatial_interior"].as_f64().unwrap() >= 0.85);

    // (A) Solid movie-set facade shell (fill interior `x in -4..=4, z in -3..=3, y in 65..=69`)
    let mut solid = good.clone_for_studio(false);
    let fill = solid.palette.get_or_insert("packed_mud");
    for x in -4..=4 {
        for z in -3..=3 {
            for y in 65..=69 {
                solid.set_id(x, y, z, fill);
            }
        }
    }
    let rs = run_craft_audit_for_bench(&solid, &json!({})).unwrap();
    let qs = rs["structural_score"].as_f64().unwrap();
    let rs_codes: Vec<&str> = rs["defects"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d["code"].as_str())
        .collect();
    println!(
        "[CI Solid Shell] good={:.2} sp={:.3} | solid={:.2} sp={:.3} codes={:?}",
        qg,
        rg["positive_axes"]["spatial_interior"].as_f64().unwrap(),
        qs,
        rs["positive_axes"]["spatial_interior"].as_f64().unwrap(),
        rs_codes
    );
    assert!(
        rs_codes.contains(&"SOLID_HOLLOWLESS_SHELL"),
        "Solid facade shell must emit SOLID_HOLLOWLESS_SHELL: {:?}",
        rs_codes
    );
    assert_ne!(rs["verdict"], "PASS");
    assert!(
        qg > qs + 15.0,
        "Solid movie-set shell must score much lower ({:.2} vs {:.2})",
        qg,
        qs
    );

    // (B) Hermetically sealed hollow box (wall shut the south veranda `z = 4`)
    let mut sealed = good.clone_for_studio(false);
    let mud = sealed.palette.get_or_insert("packed_mud");
    for x in -4..=4 {
        if x == 0 {
            continue;
        }
        for y in 65..=69 {
            sealed.set_id(x, y, 4, mud);
        }
    }
    let rseal = run_craft_audit_for_bench(&sealed, &json!({})).unwrap();
    let qseal = rseal["structural_score"].as_f64().unwrap();
    let seal_codes: Vec<&str> = rseal["defects"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d["code"].as_str())
        .collect();
    println!(
        "[CI Sealed Box] good={:.2} | sealed={:.2} sp={:.3} codes={:?}",
        qg,
        qseal,
        rseal["positive_axes"]["spatial_interior"].as_f64().unwrap(),
        seal_codes
    );
    assert!(
        seal_codes.contains(&"UNREACHABLE_SEALED_INTERIOR"),
        "Sealed hollow box must emit UNREACHABLE_SEALED_INTERIOR: {:?}",
        seal_codes
    );
    assert_ne!(rseal["verdict"], "PASS");
    assert!(
        qg > qseal + 10.0,
        "Sealed box must score strictly lower ({:.2} vs {:.2})",
        qg,
        qseal
    );

    // (C) Explicit `require_interior = Some(false)` exempts solid monuments cleanly
    solid.intent_ledger = Some(IntentLedger {
        require_interior: Some(false),
        ..Default::default()
    });
    let rmon = run_craft_audit(&solid, &json!({})).unwrap();
    let mon_codes: Vec<&str> = rmon["defects"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d["code"].as_str())
        .collect();
    assert!(
        !mon_codes.contains(&"SOLID_HOLLOWLESS_SHELL"),
        "require_interior=false must exempt solid monument: {:?}",
        mon_codes
    );
}

#[test]
fn test_ci_arid_desert_temple_zero_trees_and_crenellated_keep_no_eave_bias() {
    // (A) Arid desert sandstone temple with ZERO foliage blocks sitting on sand/sandstone:
    //     must PASS cleanly without being forced to plant fake trees!
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut desert = World::new(&assets);
    desert.begin_tx("desert_temple", false);
    let sand = desert.palette.get_or_insert("sand");
    let sandstone = desert.palette.get_or_insert("sandstone");
    let smooth_sand = desert.palette.get_or_insert("smooth_sandstone");
    let cut_sand = desert.palette.get_or_insert("cut_sandstone");
    let terracotta = desert.palette.get_or_insert("orange_terracotta");
    let slab = desert
        .palette
        .get_or_insert("smooth_sandstone_slab[type=bottom]");
    let stairs = desert
        .palette
        .get_or_insert("sandstone_stairs[facing=south,half=bottom]");
    let wall_post = desert.palette.get_or_insert("sandstone_wall");
    let lantern = desert.palette.get_or_insert("lantern");

    for x in -20i32..=20 {
        for z in -20i32..=20 {
            // Solid sandstone bedrock under desert sand so gravity checks pass cleanly!
            desert.set_id(x, 62, z, sandstone);
            let g = if (x + z).rem_euclid(6) == 0 {
                sandstone
            } else {
                sand
            };
            desert.set_id(x, 63, z, g);
        }
    }
    // Stepped sandstone plinth (`x in -6..=6, z in -5..=5, y=64`)
    for x in -6i32..=6 {
        for z in -5i32..=5 {
            desert.set_id(x, 64, z, smooth_sand);
        }
    }
    // Crenellated / stepped fortress walls (`x in -5..=5, z in -4..=4, y=65..=70`) with contrasting piers,
    // recessed terracotta frieze, open south archway, and ZERO overhanging eaves!
    let piers = [(-5, -4), (0, -4), (5, -4), (-5, 0), (5, 0), (-5, 4), (5, 4)];
    for y in 65..=70 {
        for x in -5i32..=5 {
            for z in -4i32..=4 {
                if x.abs() == 5 || z.abs() == 4 {
                    // South entrance portal (`x in -1..=1, z == 4, y in 65..=68`)
                    if z == 4 && x.abs() <= 1 && y <= 68 {
                        continue;
                    }
                    let b = if piers.contains(&(x, z)) {
                        cut_sand
                    } else if y == 68 {
                        terracotta
                    } else if y == 67 && (x.abs() == 2 || z.abs() == 2) {
                        wall_post
                    } else {
                        sandstone
                    };
                    desert.set_id(x, y, z, b);
                }
            }
        }
    }
    // Protruding buttress pilasters on ALL 4 facades (breaking flat wall panels) + entry steps (`stairs`)
    for &(bx, bz) in &[
        (-6, -4),
        (6, -4),
        (-6, 0),
        (6, 0),
        (-6, 4),
        (6, 4),
        (-5, -5),
        (0, -5),
        (5, -5),
        (-5, 5),
        (5, 5),
    ] {
        for y in 65..=70 {
            desert.set_id(bx, y, bz, smooth_sand);
        }
        desert.set_id(bx, 71, bz, slab);
    }
    for x in -2..=2 {
        desert.set_id(x, 64, 6, stairs);
    }
    // Flat wallwalk roof deck (`y=71`) with alternating medieval/desert merlon battlements (`y=72`)!
    for x in -5i32..=5 {
        for z in -4i32..=4 {
            desert.set_id(x, 71, z, smooth_sand);
            if x.abs() == 5 || z.abs() == 4 {
                if (x + z).rem_euclid(2) == 0 {
                    desert.set_id(x, 72, z, cut_sand);
                    desert.set_id(x, 73, z, slab);
                } else {
                    desert.set_id(x, 72, z, slab);
                }
            }
        }
    }
    // Lighting braziers/lanterns (ZERO trees or leaves!)
    for &(lx, ly, lz) in &[
        (-3, 65, 5),
        (3, 65, 5),
        (-3, 65, -5),
        (3, 65, -5),
        (-3, 72, 0),
        (3, 72, 0),
        (0, 72, -2),
        (0, 72, 2),
    ] {
        desert.set_id(lx, ly, lz, lantern);
    }
    desert.commit_tx();
    desert.record_part_from_last_tx("desert_keep", "build_structure", "fortress");

    desert.intent_ledger = Some(IntentLedger {
        thesis: Some(
            "Arid crenellated sandstone fortress temple with zero trees and flush battlements"
                .to_string(),
        ),
        biome_context: Some("arid".to_string()),
        eave_style: Some("crenellated".to_string()),
        roof_profile: Some("crenellated".to_string()),
        ..Default::default()
    });

    let rd = run_craft_audit_for_bench(&desert, &json!({})).unwrap();
    let d_codes: Vec<&str> = rd["defects"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d["code"].as_str())
        .collect();
    println!(
        "[CI Arid Crenellated Keep] structural_score={:.2} verdict={} roof_profile={} no_eave={} non_botanical={} defects={:?}",
        rd["structural_score"].as_f64().unwrap(),
        rd["verdict"].as_str().unwrap_or("?"),
        rd["geometry_audit"]["roof_profile"].as_str().unwrap_or("?"),
        rd["geometry_audit"]["no_eave_style"],
        rd["geometry_audit"]["non_botanical_context"],
        d_codes
    );
    assert_eq!(
        rd["verdict"], "PASS",
        "Arid crenellated temple with 0 trees and 0 eaves must PASS: {}",
        rd
    );
    assert_eq!(rd["geometry_audit"]["non_botanical_context"], true);
    assert_eq!(rd["geometry_audit"]["no_eave_style"], true);
    assert_eq!(rd["geometry_audit"]["roof_profile"], "crenellated");
    assert!(!d_codes.contains(&"NO_BOTANICAL_LANDSCAPE"));
    assert!(!d_codes.contains(&"LACKS_BREATHABLE_GREY_SPACE"));
    assert!(rd["structural_score"].as_f64().unwrap() >= 76.0);
}

#[test]
fn test_ci_tectonic_inversion_end_exotic_intrusion_and_minimalist_palette() {
    let good = build_reference_waterside_pavilion();
    let rg = run_craft_audit_for_bench(&good, &json!({})).unwrap();
    let qg = rg["structural_score"].as_f64().unwrap();
    let vh_g = rg["material_audit"]["vertical_hierarchy"].as_f64().unwrap();

    // (A) Tectonic upside-down inversion: swap grounded stone_bricks plinth (`y=64`) to light `oak_planks`,
    //     and swap upper walls to heavy `stone_bricks` -> heavy stone resting on wood planks!
    let mut inverted = good.clone_for_studio(false);
    let planks = inverted.palette.get_or_insert("oak_planks");
    let stone = inverted.palette.get_or_insert("stone_bricks");
    for x in -6..=6 {
        for z in -5..=5 {
            inverted.set_id(x, 64, z, planks);
        }
    }
    for x in -5..=5 {
        for z in -4..=4 {
            for y in 65..=69 {
                let id = inverted.get_id(x, y, z);
                if id != 0 && inverted.palette.vis(id).base_name == "packed_mud" {
                    inverted.set_id(x, y, z, stone);
                }
            }
        }
    }
    let rinv = run_craft_audit_for_bench(&inverted, &json!({})).unwrap();
    let vh_inv = rinv["material_audit"]["vertical_hierarchy"]
        .as_f64()
        .unwrap();
    println!(
        "[CI Tectonic Inversion] good_vh={:.2} q={:.2} | inverted_vh={:.2} q={:.2}",
        vh_g,
        qg,
        vh_inv,
        rinv["structural_score"].as_f64().unwrap()
    );
    assert!(
        vh_g > vh_inv + 0.25 && qg > rinv["structural_score"].as_f64().unwrap() + 2.0,
        "Planks foundation supporting heavy stone walls must strictly penalize vertical_hierarchy ({:.2} vs {:.2})",
        vh_g,
        vh_inv
    );

    // (B) End-dimension exotic intrusion (`purpur_block` dropped into natural Jiangnan pavilion)
    let mut purp = good.clone_for_studio(false);
    let _ = crate::ops_geom::op_replace_blocks(
        &mut purp,
        &json!({ "from": "packed_mud", "to": "purpur_block", "preserve_state": false }),
    )
    .unwrap();
    let rpurp = run_craft_audit_for_bench(&purp, &json!({})).unwrap();
    let p_codes: Vec<&str> = rpurp["defects"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d["code"].as_str())
        .collect();
    println!(
        "[CI End Exotic Intrusion] good={:.2} | +purpur={:.2} codes={:?}",
        qg,
        rpurp["structural_score"].as_f64().unwrap(),
        p_codes
    );
    assert!(
        p_codes.contains(&"MATERIAL_REGISTER_INTRUSION"),
        "purpur_block intruding into natural timber/stone pavilion must trigger MATERIAL_REGISTER_INTRUSION: {:?}",
        p_codes
    );
    assert_ne!(
        rpurp["verdict"], "PASS",
        "End-exotic purpur_block intrusion must block PASS"
    );
    assert!(
        qg > rpurp["structural_score"].as_f64().unwrap() + 6.0,
        "End-exotic purpur_block intrusion must strictly drop structural_score ({:.2} vs {:.2})",
        qg,
        rpurp["structural_score"].as_f64().unwrap()
    );
}

#[test]
fn test_ci_fake_outer_fence_cage_with_top_rail_blocked() {
    // Adversarial bypass attempt: plant grounded 3-block fence posts along the outer plinth AND
    // connect their tops with a 1-block-wide wooden plank rail (`y=68`) to trick `top_supported`!
    let good = build_reference_waterside_pavilion();
    let rg = run_craft_audit_for_bench(&good, &json!({})).unwrap();
    let qg = rg["structural_score"].as_f64().unwrap();
    let rhy_g = rg["positive_axes"]["rhythm_symmetry"].as_f64().unwrap();

    let mut cage = good.clone_for_studio(false);
    let fence = cage.palette.get_or_insert("spruce_fence");
    let rail = cage.palette.get_or_insert("spruce_planks");
    for &fx in &[-6i32, 6] {
        for &fz in &[-5i32, -3, -1, 1, 3, 5] {
            for y in 65..=67 {
                cage.set_id(fx, y, fz, fence);
            }
        }
        // Thin 1-block-wide floating top rail linking the fake outer fence cage
        for fz in -5i32..=5 {
            cage.set_id(fx, 68, fz, rail);
        }
    }
    let rc = run_craft_audit_for_bench(&cage, &json!({})).unwrap();
    let qc = rc["structural_score"].as_f64().unwrap();
    let rhy_c = rc["positive_axes"]["rhythm_symmetry"].as_f64().unwrap();
    println!(
        "[CI Fake Fence Cage] good_q={:.2} rhy={:.3} | cage_q={:.2} rhy={:.3}",
        qg, rhy_g, qc, rhy_c
    );
    assert!(
        rhy_g > rhy_c + 0.05 && qg > qc,
        "Fake outer fence-cage with 1D top rail MUST still be penalized (good rhy={:.3}/q={:.2} vs cage rhy={:.3}/q={:.2})",
        rhy_g,
        qg,
        rhy_c,
        qc
    );
}

#[test]
fn test_intent_cluster_and_rotation_relieve_global_asymmetry_without_mutating_defaults() {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new_with_auto_mc_jar(&assets, false);
    // Build an intentionally asymmetric 2-building complex (main hall + offset east clocktower)
    let _ = crate::ops::op_sculpt_terrain(
        &mut w,
        &json!({ "cx": 0, "cz": 0, "rx": 28, "rz": 28, "profile": "flat", "base_y": 63 }),
    );
    crate::ops::op_build_structure(
        &mut w,
        &json!({
            "kind": "hall_box",
            "cx": -4, "y": 64, "cz": 0,
            "w": 13, "h": 9, "d": 11,
            "wall": "stone_bricks",
            "trim": "deepslate_bricks",
            "pillar": "stripped_spruce_log",
            "porch_side": "south"
        }),
    )
    .unwrap();
    crate::ops::op_build_structure(
        &mut w,
        &json!({
            "kind": "cyl_tower",
            "cx": 9, "y": 64, "cz": -2,
            "r": 4.0, "h": 16,
            "wall": "stone_bricks",
            "trim": "deepslate_bricks"
        }),
    )
    .unwrap();

    let default_rep = run_craft_audit_for_bench(&w, &json!({})).unwrap();
    let cluster_rep =
        run_craft_audit_for_bench(&w, &json!({ "intent": { "cluster": true } })).unwrap();
    let rot_rep =
        run_craft_audit_for_bench(&w, &json!({ "intent": { "rotation": true } })).unwrap();

    let rhy_def = default_rep["positive_axes"]["rhythm_symmetry"]
        .as_f64()
        .unwrap();
    let rhy_cls = cluster_rep["positive_axes"]["rhythm_symmetry"]
        .as_f64()
        .unwrap();
    let rhy_rot = rot_rep["positive_axes"]["rhythm_symmetry"]
        .as_f64()
        .unwrap();
    assert!(
        default_rep["geometry_audit"]["dominant_facade_symmetry"].is_number(),
        "geometry_audit must expose dominant_facade_symmetry"
    );
    assert!(
        rhy_cls >= rhy_def && rhy_rot >= rhy_def,
        "intent.cluster ({rhy_cls:.3}) & intent.rotation ({rhy_rot:.3}) must not score below global-bbox default ({rhy_def:.3})"
    );
}

#[test]
fn test_aesthetic_advisories_value_histogram_accent_budget_and_16x16_noise() {
    // 1. Mid-gray flat monotone box -> must report `value_histogram` + non-blocking `COMPRESSED_VALUE_RANGE` advisory
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w_flat = World::new_with_auto_mc_jar(&assets, false);
    for x in -14..=14 {
        for z in -14..=14 {
            let g = w_flat.palette.get_or_insert("grass_block");
            w_flat.set_id(x, 63, z, g);
        }
    }
    let stone = w_flat.palette.get_or_insert("stone");
    let andesite = w_flat.palette.get_or_insert("andesite");
    for x in -5..=5 {
        for z in -5..=5 {
            for y in 64..=71 {
                if x == -5 || x == 5 || z == -5 || z == 5 || y == 64 || y == 71 {
                    w_flat.set_id(
                        x,
                        y,
                        z,
                        if (x + y + z) % 2 == 0 {
                            stone
                        } else {
                            andesite
                        },
                    );
                }
            }
        }
    }
    // Open doorway so interior isn't sealed
    w_flat.set_id(0, 65, 5, 0);
    w_flat.set_id(0, 66, 5, 0);
    w_flat.set_id(1, 65, 5, 0);
    w_flat.set_id(1, 66, 5, 0);

    let rep_flat = run_craft_audit(&w_flat, &json!({})).unwrap();
    let vh = &rep_flat["material_audit"]["value_histogram"];
    assert!(
        vh["mid_pct"].as_f64().unwrap_or(0.0) >= 86.0,
        "Expected compressed mid-tone: {}",
        vh
    );
    let adv_codes_flat: Vec<&str> = rep_flat["advisories"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d["code"].as_str())
        .collect();
    assert!(
        adv_codes_flat.contains(&"COMPRESSED_VALUE_RANGE"),
        "Expected non-blocking COMPRESSED_VALUE_RANGE advisory, got advisories={:?}",
        adv_codes_flat
    );
    let blk_codes_flat: Vec<&str> = rep_flat["blocking_defects"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d["code"].as_str())
        .collect();
    assert!(
        !blk_codes_flat.contains(&"COMPRESSED_VALUE_RANGE"),
        "Aesthetic advisories must NEVER become blocking defects!"
    );

    // 2. Patchwork 16x16 box mixing 20 different blocks -> must report `LOCAL_MATERIAL_NOISE` advisory
    let mut w_noisy = World::new_with_auto_mc_jar(&assets, false);
    let grass = w_noisy.palette.get_or_insert("grass_block");
    for x in -12..=12 {
        for z in -12..=12 {
            w_noisy.set_id(x, 63, z, grass);
        }
    }
    let twenty_blocks = [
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
        "bricks",
        "mud_bricks",
        "sandstone",
    ];
    let ids: Vec<u16> = twenty_blocks
        .iter()
        .map(|b| w_noisy.palette.get_or_insert(b))
        .collect();
    for x in 0..=10 {
        for z in 0..=10 {
            for y in 64..=71 {
                if x == 0 || x == 10 || z == 0 || z == 10 || y == 64 || y == 71 {
                    let idx = ((x * 7 + y * 13 + z * 3) as usize) % ids.len();
                    w_noisy.set_id(x, y, z, ids[idx]);
                }
            }
        }
    }
    let rep_noisy = run_craft_audit(&w_noisy, &json!({})).unwrap();
    let max_local = rep_noisy["material_audit"]["local_16x16_materials"]["max"]
        .as_u64()
        .unwrap_or(0);
    assert!(
        max_local >= 19,
        "Expected >=19 materials in local 16x16 cell, got {}",
        rep_noisy["material_audit"]
    );
    let adv_codes_noisy: Vec<&str> = rep_noisy["advisories"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d["code"].as_str())
        .collect();
    assert!(
        adv_codes_noisy.contains(&"LOCAL_MATERIAL_NOISE"),
        "Expected non-blocking LOCAL_MATERIAL_NOISE advisory, got {:?}",
        adv_codes_noisy
    );
}

#[test]
fn test_empty_and_single_block_world_audits_never_panic_or_emit_nan() {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    // 1. Completely empty world (0 blocks)
    let w_empty = World::new_with_auto_mc_jar(&assets, false);
    let _ = run_craft_audit(&w_empty, &json!({}));
    let _ = crate::enclosure::run_enclosure_audit(&w_empty, &json!({}));

    // 2. Single-block world (1 stone_bricks block) + empty selection bounds
    let mut w_one = World::new_with_auto_mc_jar(&assets, false);
    let stone = w_one.palette.get_or_insert("stone_bricks");
    w_one.set_id(0, 64, 0, stone);
    let rep_one = run_craft_audit(&w_one, &json!({})).expect("1-block audit should not fail");
    let serialized = serde_json::to_string(&rep_one).expect("1-block audit must serialize cleanly");
    assert!(
        !serialized.contains("NaN") && !serialized.contains("Infinity"),
        "Audit output must never emit non-finite floats: {}",
        serialized
    );
    let _ = run_craft_audit(&w_one, &json!({ "bounds": [50, 64, 50, 60, 70, 60] }));
    let enc_one = crate::enclosure::run_enclosure_audit(&w_one, &json!({}));
    if let Ok(v) = enc_one {
        let s = serde_json::to_string(&v).expect("enclosure audit must serialize");
        assert!(!s.contains("NaN") && !s.contains("Infinity"));
    }
}

#[test]
fn test_v1510_palette_raw_block_exclusion_cliffside_room_and_diagonal_leaves() {
    // 1. Palette gradient/harmony filter MUST reject `raw_*`, ores, and strictly anomalous blocks
    for bad in [
        "raw_gold_block",
        "raw_iron_block",
        "raw_copper_block",
        "gold_ore",
        "deepslate_diamond_ore",
        "sponge",
        "wet_sponge",
        "slime_block",
        "honey_block",
    ] {
        assert!(
            !crate::color_gradient::is_architectural_gradient_block(bad, true),
            "Architectural gradient/palette pool must reject '{}'",
            bad
        );
    }

    // 2. Cliffside / high-plinth building (14-block solid cliff base y=54..67 + real hollow room
    //    y=68..75 with open doorway) MUST NOT falsely emit SOLID_HOLLOWLESS_SHELL!
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new_with_auto_mc_jar(&assets, false);
    w.begin_tx("cliffside_sanctum", false);
    let cliff = w.palette.get_or_insert("cobbled_deepslate");
    let floor = w.palette.get_or_insert("polished_deepslate");
    let wall = w.palette.get_or_insert("deepslate_bricks");
    let roof = w.palette.get_or_insert("deepslate_tiles");
    let oak_log = w.palette.get_or_insert("oak_log");
    let leaves = w.palette.get_or_insert("cherry_leaves[persistent=true]");
    let stone_debris = w.palette.get_or_insert("stone_bricks");

    // Solid cliff terrace y=54..67 spanning 26x26
    for x in -13..=12 {
        for z in -13..=12 {
            for y in 54..=67 {
                w.set_id(x, y, z, cliff);
            }
        }
    }
    // Hollow walled hall sitting on top of the cliff at y=68..76 (`[-6..=6, -5..=5]`)
    for x in -6..=6 {
        for z in -5..=5 {
            w.set_id(x, 67, z, floor);
            let is_wall = x == -6 || x == 6 || z == -5 || z == 5;
            if is_wall {
                for y in 68..=74 {
                    // Open 3-wide south doorway at z=5, x=-1..=1, y=68..=71
                    if z == 5 && (-1..=1).contains(&x) && y <= 71 {
                        continue;
                    }
                    w.set_id(x, y, z, wall);
                }
            }
            w.set_id(x, 75, z, roof);
        }
    }
    // Small tree on terrace with a diagonal corner leaf touching diagonally (26-connected)
    for y in 68..=71 {
        w.set_id(9, y, 8, oak_log);
    }
    w.set_id(9, 72, 8, leaves);
    w.set_id(10, 73, 9, leaves); // Diagonal canopy corner leaf (1, 1, 1) -> MUST be exempted!
    // Truly detached stone block floating 5 blocks away in mid-air -> MUST still be caught!
    w.set_id(-10, 82, -10, stone_debris);
    w.commit_tx();

    let rep = run_craft_audit(&w, &json!({})).expect("cliffside audit");
    let codes: Vec<&str> = rep["defects"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d["code"].as_str())
        .collect();
    assert!(
        !codes.contains(&"SOLID_HOLLOWLESS_SHELL"),
        "Cliffside building with real elevated room must NOT falsely emit SOLID_HOLLOWLESS_SHELL: {:?} | spatial={}",
        codes,
        rep["spatial_audit"]
    );
    assert_eq!(
        rep["spatial_audit"]["entry_connected"], true,
        "Elevated cliffside hall with open doorway must be entry_connected: {}",
        rep["spatial_audit"]
    );

    let (fl, _) = crate::ops_geom::op_inspect_region(
        &mut w,
        &json!({ "mode": "audit_floating", "auto_remove_max_size": 0 }),
    )
    .expect("floating audit");
    assert_eq!(
        fl["floating_clusters"].as_u64().unwrap(),
        1,
        "Only the truly detached mid-air stone block (not diagonal cherry_leaves) should be flagged: {}",
        fl
    );
    assert_eq!(fl["clusters"][0]["sample_block"], "stone_bricks");

    // 3. Multi-level terraced cliffside complex (`ground_y = 54` water/shore + 14-block solid
    //    stone cliff rising `y = 55..67` + hollow hall sitting at `y = 68..76`) -> `span_y > 16`,
    //    exercises the elevated walled-story discovery & lower-terrace exclusion!
    let mut w2 = World::new_with_auto_mc_jar(&assets, false);
    w2.begin_tx("terraced_seacliff_hall", false);
    let grass = w2.palette.get_or_insert("grass_block");
    let cliff2 = w2.palette.get_or_insert("cobbled_deepslate");
    let wall2 = w2.palette.get_or_insert("deepslate_bricks");
    let roof2 = w2.palette.get_or_insert("deepslate_tiles");
    for x in -22..=22 {
        for z in -22..=22 {
            w2.set_id(x, 54, z, grass);
        }
    }
    for x in -10..=10 {
        for z in -10..=10 {
            for y in 55..=67 {
                w2.set_id(x, y, z, cliff2);
            }
        }
    }
    for x in -6..=6 {
        for z in -5..=5 {
            let is_wall = x == -6 || x == 6 || z == -5 || z == 5;
            if is_wall {
                for y in 68..=74 {
                    if z == 5 && (-1..=1).contains(&x) && y <= 71 {
                        continue;
                    }
                    w2.set_id(x, y, z, wall2);
                }
            }
            w2.set_id(x, 75, z, roof2);
        }
    }
    w2.commit_tx();
    let rep2 = run_craft_audit(&w2, &json!({})).expect("terraced seacliff audit");
    let codes2: Vec<&str> = rep2["defects"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d["code"].as_str())
        .collect();
    assert!(
        !codes2.contains(&"SOLID_HOLLOWLESS_SHELL"),
        "Terraced seacliff building with elevated hollow room must NOT emit SOLID_HOLLOWLESS_SHELL: {:?} | spatial={}",
        codes2,
        rep2["spatial_audit"]
    );
    assert_eq!(
        rep2["spatial_audit"]["entry_connected"], true,
        "Terraced seacliff hall must be entry_connected: {}",
        rep2["spatial_audit"]
    );
}

#[test]
fn test_v167_p0_hanging_lantern_floating_prop_ledge_and_family_material_noise() {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");

    // 1. Two-stage normalize_material_family matches Python verify.py
    for (a, b) in [
        ("stone_bricks", "stone_brick_stairs"),
        ("bricks", "brick_stairs"),
        ("deepslate_bricks", "deepslate_brick_stairs"),
        ("deepslate_tiles", "deepslate_tile_slab"),
        ("waxed_oxidized_cut_copper_stairs", "copper_block"),
    ] {
        assert_eq!(
            material::normalize_material_family(a),
            material::normalize_material_family(b),
            "{a} vs {b} must share one family"
        );
    }

    // 2. Floating top-slab + hanging copper_lantern diagonally above a bookshelf MUST be caught!
    let mut w_fl = World::new_with_auto_mc_jar(&assets, false);
    w_fl.begin_tx("hanging_lantern_float", false);
    let grass = w_fl.palette.get_or_insert("grass_block");
    let shelf = w_fl
        .palette
        .get_or_insert("chiseled_bookshelf[facing=south]");
    let lantern = w_fl.palette.get_or_insert("copper_lantern[hanging=true]");
    let slab = w_fl.palette.get_or_insert("dark_oak_slab[type=top]");
    for x in 0..=8 {
        for z in 0..=8 {
            w_fl.set_id(x, 63, z, grass);
        }
    }
    w_fl.set_id(4, 64, 3, shelf);
    w_fl.set_id(4, 65, 3, shelf);
    w_fl.set_id(4, 66, 4, lantern);
    w_fl.set_id(4, 67, 4, slab);
    w_fl.commit_tx();
    let (fl, _) = crate::ops_geom::op_inspect_region(
        &mut w_fl,
        &json!({ "mode": "audit_floating", "auto_remove_max_size": 0 }),
    )
    .expect("floating audit");
    assert_eq!(
        fl["floating_clusters"].as_u64().unwrap(),
        1,
        "Mid-air slab + hanging copper_lantern diagonally touching bookshelf must be caught: {}",
        fl
    );

    // 3. Cohesive well-furnished hall with >18 distinct raw block IDs (stairs/slabs/walls + interior props)
    //    but high spatial continuity & <=18 structural families must NOT falsely emit LOCAL_MATERIAL_NOISE!
    let mut w_cohesive = World::new_with_auto_mc_jar(&assets, false);
    w_cohesive.begin_tx("cohesive_furnished_hall", false);
    let g = w_cohesive.palette.get_or_insert("grass_block");
    let sb = w_cohesive.palette.get_or_insert("stone_bricks");
    let sbs = w_cohesive
        .palette
        .get_or_insert("stone_brick_stairs[facing=north,half=bottom]");
    let sbsl = w_cohesive
        .palette
        .get_or_insert("stone_brick_slab[type=bottom]");
    let sbw = w_cohesive.palette.get_or_insert("stone_brick_wall");
    let msb = w_cohesive.palette.get_or_insert("mossy_stone_bricks");
    let csb = w_cohesive.palette.get_or_insert("cracked_stone_bricks");
    let oak = w_cohesive.palette.get_or_insert("oak_planks");
    let oaks = w_cohesive
        .palette
        .get_or_insert("oak_stairs[facing=north,half=bottom]");
    let oaksl = w_cohesive.palette.get_or_insert("oak_slab[type=top]");
    let log = w_cohesive.palette.get_or_insert("stripped_oak_log");
    let sp = w_cohesive.palette.get_or_insert("spruce_planks");
    let sps = w_cohesive
        .palette
        .get_or_insert("spruce_stairs[facing=south,half=bottom]");
    let props = [
        "bookshelf",
        "chiseled_bookshelf",
        "barrel",
        "chest",
        "crafting_table",
        "lectern",
        "furnace",
        "lantern",
        "copper_lantern",
        "flower_pot",
        "red_carpet",
        "cauldron",
    ]
    .map(|b| w_cohesive.palette.get_or_insert(b));
    for x in -4..=14 {
        for z in -4..=14 {
            w_cohesive.set_id(x, 63, z, g);
        }
    }
    for x in 0..=10 {
        for z in 0..=10 {
            w_cohesive.set_id(x, 64, z, oak);
            let wall = x == 0 || x == 10 || z == 0 || z == 10;
            if wall {
                let corner = (x == 0 || x == 10) && (z == 0 || z == 10);
                for y in 65..=70 {
                    if z == 10 && (4..=6).contains(&x) && y <= 67 {
                        continue;
                    }
                    let id = if corner {
                        log
                    } else if y == 65 {
                        sb
                    } else if y == 66 {
                        if x % 4 == 0 {
                            msb
                        } else if x % 4 == 1 {
                            csb
                        } else {
                            sb
                        }
                    } else {
                        sp
                    };
                    w_cohesive.set_id(x, y, z, id);
                }
            }
            w_cohesive.set_id(x, 71, z, if x == 0 || x == 10 { sps } else { sp });
        }
    }
    // Add matching trim variants & interior furnishings (>22 raw block IDs in one 16x16 chunk, only 3 structural families!)
    w_cohesive.set_id(1, 65, 1, sbs);
    w_cohesive.set_id(2, 65, 1, sbsl);
    w_cohesive.set_id(3, 65, 1, sbw);
    w_cohesive.set_id(4, 65, 1, oaks);
    w_cohesive.set_id(5, 65, 1, oaksl);
    for (idx, &pid) in props.iter().enumerate() {
        w_cohesive.set_id(2 + (idx as i32 % 6), 65, 3 + (idx as i32 / 6), pid);
    }
    // Also place a 3-block-tall 4x3 solid boiler/altar prop inside the reachable hall (`y=65..67` -> top standable at `y=68 = y0+3`)
    // to verify an interior machinery top is NEVER misflagged as `UNREACHABLE_SEALED_INTERIOR`!
    let copper = w_cohesive.palette.get_or_insert("cut_copper");
    for x in 2..=5 {
        for z in 5..=8 {
            for y in 65..=67 {
                w_cohesive.set_id(x, y, z, copper);
            }
        }
    }
    w_cohesive.commit_tx();
    let rep_c = run_craft_audit(&w_cohesive, &json!({})).expect("cohesive audit");
    let all_codes: Vec<&str> = rep_c["defects"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d["code"].as_str())
        .collect();
    assert!(
        !all_codes.contains(&"LOCAL_MATERIAL_NOISE"),
        "Cohesive furnished hall with <=4 structural families must NOT falsely emit LOCAL_MATERIAL_NOISE: {:?} | mat={}",
        all_codes,
        rep_c["material_audit"]
    );
    assert!(
        !all_codes.contains(&"UNREACHABLE_SEALED_INTERIOR"),
        "Elevated interior boiler/prop top inside reachable hall must NOT trigger UNREACHABLE_SEALED_INTERIOR: {:?} | spatial={}",
        all_codes,
        rep_c["spatial_audit"]
    );
}
