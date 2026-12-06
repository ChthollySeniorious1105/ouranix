    use super::*;
    use serde_json::json;

    fn make_sloped_world(slope_per_block: f32) -> World {
        let assets = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        w.reset("test_macro".into(), -16, 255);
        let stone = w.palette.get_or_insert("stone");
        let grass = w.palette.get_or_insert("grass_block");
        for z in -32..=32 {
            for x in -32..=32 {
                let sy = (64.0 + z as f32 * slope_per_block).round() as i32;
                for y in 40..sy {
                    w.set_id(x, y, z, stone);
                }
                w.set_id(x, sy, z, grass);
            }
        }
        w
    }

    #[test]
    fn test_v109_site_constraints_slope_zones_and_grounding() {
        // 1. Flat site (<3%) -> flat_lt3 + on_grade + plinth
        let mut w_flat = make_sloped_world(0.0);
        let c_flat = analyze_site_constraints(&w_flat, -24, -24, 24, 24);
        assert_eq!(c_flat["constraint_set"]["slope_zone"], "flat_lt3");
        assert_eq!(c_flat["constraint_set"]["grounding"], "on_grade");
        let g_flat = build_site_grounding(&mut w_flat, &json!({"x0":-10,"z0":-8,"x1":10,"z1":8,"technique":"auto"}));
        assert_eq!(g_flat["technique"], "plinth");

        // 2. Steep site (~35%) -> steep_25_50 + elevated + drop_floor vaulted undercroft
        let mut w_steep = make_sloped_world(0.35);
        let c_steep = analyze_site_constraints(&w_steep, -24, -24, 24, 24);
        assert_eq!(c_steep["constraint_set"]["slope_zone"], "steep_25_50");
        assert_eq!(c_steep["constraint_set"]["drain_direction"], "N");
        let g_steep = build_site_grounding(&mut w_steep, &json!({"x0":-10,"z0":-8,"x1":10,"z1":8,"technique":"auto","style":"gothic"}));
        assert_eq!(g_steep["technique"], "drop_floor");
        assert!(g_steep["earthwork"]["fill_blocks"].as_u64().unwrap() > 100);

        // 3. Cliff site (~65%) -> cliff_50_100 + stilts
        let mut w_cliff = make_sloped_world(0.65);
        let c_cliff = analyze_site_constraints(&w_cliff, -20, -20, 20, 20);
        assert_eq!(c_cliff["constraint_set"]["slope_zone"], "cliff_50_100");
        let g_cliff = build_site_grounding(&mut w_cliff, &json!({"x0":-8,"z0":-8,"x1":8,"z1":8,"technique":"auto"}));
        assert_eq!(g_cliff["technique"], "stilts");
    }

    #[test]
    fn test_v109_macro_massing_multi_wing_roof_and_macro_audit() {
        let mut w = make_sloped_world(0.0);

        // Build a flat monotonous box first -> macro audit MUST catch SHALLOW_MACRO_RELIEF + FLAT_FIFTH_FACADE + MONOTONOUS_WALL_GRID!
        let brick = w.palette.get_or_insert("stone_bricks");
        let glass = w.palette.get_or_insert("glass");
        for y in 65..=90 {
            for z in -18..=18 {
                for x in -22..=22 {
                    let on_shell = x == -22 || x == 22 || z == -18 || z == 18 || y == 90;
                    if on_shell {
                        let is_win = y < 90 && (y % 4 == 2) && ((x + 100) % 3 == 0);
                        w.set_id(x, y, z, if is_win { glass } else { brick });
                    }
                }
            }
        }
        let bad_audit = run_macro_audit(&w, &json!({"bounds": [-24, 65, -20, 24, 92, 20]})).unwrap();
        let bad_score = bad_audit["macro_score"].as_i64().unwrap();
        let bad_codes: Vec<&str> = bad_audit["fixes"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|f| f["code"].as_str())
            .collect();
        assert!(bad_codes.contains(&"SHALLOW_MACRO_RELIEF"), "Expected SHALLOW_MACRO_RELIEF, got {:?}", bad_codes);
        assert!(bad_codes.contains(&"FLAT_FIFTH_FACADE"), "Expected FLAT_FIFTH_FACADE, got {:?}", bad_codes);
        assert!(bad_score <= 70, "Flat box should score <=70, got {}", bad_score);

        // Now build a true Multi-Wing Meso Macro Complex (Greybox -> Detailed) and verify valley roof + high macro_score!
        let mut w2 = make_sloped_world(0.0);
        let gb = build_macro_massing(&mut w2, &json!({
            "phase": "greybox",
            "style": "gothic",
            "base_y": 65,
            "wings": [
                {"id":"nave","cx":0,"cz":0,"w":42,"d":20,"floors":3,"role":"main","ridge_axis":"x"},
                {"id":"transept","cx":0,"cz":4,"w":18,"d":38,"floors":3,"role":"wing","ridge_axis":"z"},
                {"id":"spire","cx":-20,"cz":-8,"w":12,"d":12,"floors":5,"role":"tower"}
            ]
        }));
        assert_eq!(gb["phase"], "greybox");
        assert_eq!(gb["wings_built"], 3);

        let mut w3 = make_sloped_world(0.0);
        let det = build_macro_massing(&mut w3, &json!({
            "phase": "detailed",
            "style": "gothic",
            "base_y": 65,
            "wings": [
                {"id":"nave","cx":0,"cz":0,"w":42,"d":20,"floors":3,"role":"main","ridge_axis":"x","relief_depth":5},
                {"id":"transept","cx":0,"cz":4,"w":18,"d":38,"floors":3,"role":"wing","ridge_axis":"z","relief_depth":5},
                {"id":"spire","cx":-20,"cz":-8,"w":12,"d":12,"floors":5,"role":"tower"}
            ]
        }));
        assert!(det["unified_roof"]["valley_gutter_cells"].as_u64().unwrap() > 10, "Multi-wing cross roof must compute true valley gutter cells!");

        let good_audit = run_macro_audit(&w3, &json!({"bounds": [-30, 65, -24, 30, 128, 30]})).unwrap();
        let good_score = good_audit["macro_score"].as_i64().unwrap();
        assert_eq!(
            good_audit["enclosure_passed"], true,
            "Macro massing tower + multi-wing roof must pass airtightness cleanly with 0 tower corner holes! Got: {}",
            good_audit["enclosure_audit"]
        );
        assert!(good_score >= 85, "Meso/Detailed multi-wing complex should score >=85, got {} (audit={})", good_score, good_audit);
    }

    #[test]
    fn test_flat_blank_wall_panel_and_cluster_regularity_entropy_audit() {
        // 1. Reproduce rigid 2x2 axis-aligned city cluster with an interior 14x10 blank flat sandstone wall!
        let mut w = make_sloped_world(0.0);
        let sand = w.palette.get_or_insert("smooth_sandstone");
        let roof = w.palette.get_or_insert("deepslate_tiles");
        for &(cx, cz) in &[(-24, -20), (24, -20), (-24, 20), (24, 20)] {
            for y in 65..=76 {
                for z in (cz - 7)..=(cz + 7) {
                    for x in (cx - 8)..=(cx + 8) {
                        let on_shell = x == cx - 8 || x == cx + 8 || z == cz - 7 || z == cz + 7 || y == 76;
                        if on_shell {
                            w.set_id(x, y, z, if y == 76 { roof } else { sand });
                        }
                    }
                }
            }
        }
        let fwp = detect_flat_blank_wall_panels(&w, [-40, 64, -36, 40, 80, 36]);
        assert!(
            fwp["panel_count"].as_u64().unwrap() >= 4,
            "Must catch blank flat exterior wall panels across all buildings inside cluster: {}",
            fwp
        );
        let reg_bad = analyze_cluster_regularity(&w, [-40, 64, -36, 40, 80, 36], false);
        assert_eq!(reg_bad["building_count"].as_u64().unwrap(), 4);
        assert_eq!(reg_bad["rigid_cluster_grid"], true, "100% 0/90° 2x2 box cluster must trigger RIGID_CLUSTER_GRID: {}", reg_bad);
        assert_eq!(reg_bad["cloned_cluster_masses"], true, "4 identical boxes must trigger CLONED_CLUSTER_MASSES: {}", reg_bad);

        // 2. Now rotate 2 buildings obliquely via `macro_massing(yaw=...)` + vary heights -> cluster entropy passes!
        let mut w_rot = make_sloped_world(0.0);
        let res = build_macro_massing(&mut w_rot, &json!({
            "phase": "detailed",
            "style": "gothic",
            "base_y": 65,
            "wings": [
                {"id":"main","cx":-22,"cz":-16,"w":22,"d":14,"floors":3,"role":"main","yaw":0},
                {"id":"east_pav","cx":20,"cz":-12,"w":18,"d":12,"floors":2,"role":"wing","yaw":28},
                {"id":"south_hall","cx":-16,"cz":22,"w":20,"d":12,"floors":2,"role":"wing","yaw":-24},
                {"id":"watch","cx":22,"cz":20,"w":12,"d":12,"floors":5,"role":"tower","yaw":35}
            ]
        }));
        assert_eq!(res["rotated_wings"].as_u64().unwrap(), 3);
        let reg_good = analyze_cluster_regularity(&w_rot, [-44, 64, -40, 44, 120, 44], false);
        assert!(
            reg_good["rotated_buildings_count"].as_u64().unwrap() >= 2,
            "Rotated wings must be recognized as non-orthogonal buildings: {}",
            reg_good
        );
        assert_eq!(
            reg_good["rigid_cluster_grid"], false,
            "Oblique rotated multi-building cluster must pass RIGID_CLUSTER_GRID: {}",
            reg_good
        );
    }

    #[test]
    fn test_v109_urban_parcel_fabric_curved_road_and_determinism() {
        let mut w1 = make_sloped_world(0.08);
        let mut w2 = make_sloped_world(0.08);
        let req = json!({
            "style": "medieval_timber",
            "road_points": [[-26, -6], [-8, 0], [10, 8], [26, 4]],
            "road_width": 6,
            "side": "both",
            "seed": 424242
        });
        let r1 = build_urban_parcel_fabric(&mut w1, &req);
        let r2 = build_urban_parcel_fabric(&mut w2, &req);
        assert!(r1["parcels_built"].as_u64().unwrap() >= 6);
        assert_eq!(r1["parcels_built"], r2["parcels_built"]);
        assert_eq!(w1.occupied_bounds(), w2.occupied_bounds());
    }

    #[test]
    fn test_v109_multiscale_camera_and_macro_painting() {
        let mut w = make_sloped_world(0.15);
        build_macro_massing(&mut w, &json!({
            "phase": "detailed",
            "style": "chinese",
            "base_y": 68,
            "wings": [
                {"id": "hall", "cx": 0, "cz": 0, "w": 36, "d": 18, "floors": 2, "role": "main", "ridge_axis": "x"}
            ]
        }));
        // Verify macro_painting low-frequency brush stroke pass
        let (rep, dirty) = crate::ops_geom::op_replace_blocks(&mut w, &json!({
            "bounds": [-24, 64, -14, 24, 96, 14],
            "from": "red_terracotta",
            "to_palette": ["red_nether_bricks", "red_terracotta", "terracotta"],
            "macro_painting": true,
            "only_exposed": true,
            "exclude_gravity": true
        })).unwrap();
        assert!(!dirty.is_empty() || rep.get("blocks_painted").and_then(|v| v.as_u64()).unwrap_or(0) > 0);

        // Verify 4-Scale Multiscale Camera Contact Sheet PNG
        let (png, meta) = crate::raycast::render_multiscale_png(&w, [-24, 62, -16, 24, 98, 16], 50.0, 640, 360, "sunset", "vanilla");
        assert!(png.starts_with(b"\x89PNG"));
        assert_eq!(meta["preset"], "multiscale");
        assert_eq!(meta["scales"].as_object().unwrap().len(), 4);
    }
