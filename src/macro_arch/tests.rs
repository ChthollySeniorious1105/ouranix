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

    #[test]
    fn test_v141_site_connector_stairs_and_arched_water_bridge() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        let stone = w.palette.get_or_insert("stone");
        let grass = w.palette.get_or_insert("grass_block");
        let water = w.palette.get_or_insert("water");
        let sand = w.palette.get_or_insert("sand");
        // Left sloped hill (x = -24..-6, climbing from y=64 up to y=72), canal (x = -5..5, water y=64 over bed y=60), right terrace (x = 6..24, y=66)
        for x in -24..=24 {
            for z in -10..=10 {
                if (-5..=5).contains(&x) {
                    w.set_id(x, 60, z, sand);
                    for y in 61..=64 {
                        w.set_id(x, y, z, water);
                    }
                } else if x < -5 {
                    let top_y = 64 + ((-6 - x) / 2).min(8);
                    for y in 60..top_y {
                        w.set_id(x, y, z, stone);
                    }
                    w.set_id(x, top_y, z, grass);
                } else {
                    for y in 60..66 {
                        w.set_id(x, y, z, stone);
                    }
                    w.set_id(x, 66, z, grass);
                }
            }
        }
        let rep = build_site_connector(&mut w, &json!({
            "waypoints": [[-20, 0], [-6, 0], [6, 0], [20, 0]],
            "width": 3,
            "surface": "stone_bricks",
            "stair": "stone_brick_stairs",
            "bridge_deck": "spruce_planks",
            "support": "deepslate_bricks",
            "railing": "deepslate_brick_wall",
            "light": "lantern",
            "bridge_clearance": 3
        }));
        assert_eq!(rep["ok"], true);
        assert!(rep["bridge_spans"].as_u64().unwrap() >= 1, "Must span the water canal with a bridge: {}", rep);
        assert!(rep["bridge_deck_cells"].as_u64().unwrap() >= 8, "Must lay bridge deck cells over canal: {}", rep);
        assert!(rep["stair_blocks"].as_u64().unwrap() >= 4, "Must auto-orient stairs on sloped approach: {}", rep);
        assert!(rep["pier_and_retaining_blocks"].as_u64().unwrap() >= 1, "Must ground bridge piers to riverbed: {}", rep);
        // Verify bridge deck stays strictly above water at x=0, z=0 and headroom is clear above it
        let mut deck_y = None;
        for y in 65..=76 {
            let name = &w.palette.vis(w.get_id(0, y, 0)).base_name;
            if name.contains("spruce_planks") {
                deck_y = Some(y);
                break;
            }
        }
        let col_dbg: Vec<(i32, String)> = (63..=71)
            .map(|y| (y, w.palette.vis(w.get_id(0, y, 0)).base_name.clone()))
            .collect();
        let dy = deck_y.expect("Bridge deck must be placed above water at canal center");
        assert!(
            dy >= 67,
            "Arched bridge crown should rise above water_y=64, got y={} (rep={}, col={:?})",
            dy,
            rep,
            col_dbg
        );
        assert_eq!(w.get_id(0, dy + 1, 0), 0, "Headroom directly above bridge deck must be clear");
        assert_eq!(w.get_id(0, dy + 2, 0), 0, "Headroom 2 blocks above bridge deck must be clear");
    }

    #[test]
    fn test_v141_terrain_grade_smooth_and_terraced() {
        let mut w_smooth = make_sloped_world(0.32);
        let rep_s = build_terrain_grade(&mut w_smooth, &json!({
            "footprint": [-6, -6, 6, 6],
            "target_y": 72,
            "blend_radius": 8,
            "mode": "smooth_ramp",
            "surface": "grass_block",
            "subsurface": "dirt",
            "rock": "stone"
        }));
        assert_eq!(rep_s["ok"], true);
        assert!(
            rep_s["fill_columns"].as_u64().unwrap() + rep_s["cut_columns"].as_u64().unwrap() > 40,
            "Expected cut/fill grading columns: {}",
            rep_s
        );
        // Footprint pad center must sit exactly at target_y=72 with clear air above
        assert_ne!(w_smooth.get_id(0, 72, 0), 0);
        assert_eq!(w_smooth.get_id(0, 73, 0), 0);

        let mut w_terr = make_sloped_world(0.35);
        let rep_t = build_terrain_grade(&mut w_terr, &json!({
            "footprint": [-5, -5, 5, 5],
            "target_y": 73,
            "blend_radius": 9,
            "mode": "terraced",
            "terrace_step": 2,
            "surface": "grass_block",
            "retaining": "stone_bricks"
        }));
        assert_eq!(rep_t["ok"], true);
        assert_eq!(rep_t["mode"], "terraced");
        assert!(
            rep_t["fill_columns"].as_u64().unwrap() + rep_t["cut_columns"].as_u64().unwrap() > 40,
            "Expected terraced cut/fill columns: {}",
            rep_t
        );
    }

    #[test]
    fn test_v141_seam_blend_waterline_base_scatter_and_overhang() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        let stone = w.palette.get_or_insert("stone");
        let grass = w.palette.get_or_insert("grass_block");
        let water = w.palette.get_or_insert("water");
        let bricks = w.palette.get_or_insert("stone_bricks");
        // Terrain + shoreline + steep cliff drop + small stone structure sitting on grass
        for x in -14..=14 {
            for z in -14..=14 {
                if z > 6 {
                    w.set_id(x, 60, z, stone);
                    for y in 61..=64 {
                        w.set_id(x, y, z, water);
                    }
                } else if x > 7 {
                    // Elevated cliff ledge at y=70 dropping steeply into x=7 (y=64)
                    for y in 60..70 {
                        w.set_id(x, y, z, stone);
                    }
                    w.set_id(x, 70, z, grass);
                } else {
                    for y in 60..64 {
                        w.set_id(x, y, z, stone);
                    }
                    w.set_id(x, 64, z, grass);
                }
            }
        }
        // Small stone_bricks house on the grass plateau
        for x in -4..=2 {
            for z in -4..=2 {
                for y in 65..=69 {
                    if x == -4 || x == 2 || z == -4 || z == 2 {
                        w.set_id(x, y, z, bricks);
                    }
                }
            }
        }
        let rep = build_seam_blend(&mut w, &json!({
            "bounds": [-12, 60, -12, 12, 74, 12],
            "water_y": 64,
            "waterline_blocks": ["mossy_cobblestone", "gravel"],
            "base_transition_blocks": ["mossy_stone_bricks", "cracked_stone_bricks"],
            "ground_scatter_blocks": ["short_grass", "fern"],
            "density": 0.75,
            "ledge_overhang_blocks": ["vine"],
            "overhang_max_len": 4,
            "seed": 141
        }));
        assert_eq!(rep["ok"], true);
        assert!(rep["waterline_blended"].as_u64().unwrap() > 0, "Expected shoreline seam blending: {}", rep);
        assert!(rep["base_seam_blended"].as_u64().unwrap() > 0, "Expected structure base seam weathering: {}", rep);
        assert!(rep["ground_scatter_placed"].as_u64().unwrap() > 0, "Expected grounded flora scatter: {}", rep);
        assert!(rep["ledge_overhang_placed"].as_u64().unwrap() > 0, "Expected steep cliff overhangs: {}", rep);
    }

    #[test]
    fn test_v141_night_lighting_and_composition_audits() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        let stone = w.palette.get_or_insert("stone_bricks");
        let glass = w.palette.get_or_insert("yellow_stained_glass");
        let lantern = w.palette.get_or_insert("lantern");
        let glow = w.palette.get_or_insert("shroomlight");
        let roof = w.palette.get_or_insert("deepslate_tiles");
        let oak = w.palette.get_or_insert("spruce_planks");
        let grass = w.palette.get_or_insert("grass_block");

        // Ground pad
        for x in -24i32..=24 {
            for z in -24i32..=24 {
                w.set_id(x, 63, z, grass);
            }
        }
        // Single dark unlit hero block first -> night audit should flag NO_EMISSIVE_LIGHT_SOURCES and composition flags LONELY_HERO_NO_CONTEXT
        for x in -5i32..=5 {
            for z in -5i32..=5 {
                for y in 64i32..=78 {
                    if x.abs() == 5 || z.abs() == 5 || y == 78 {
                        w.set_id(x, y, z, stone);
                    }
                }
            }
        }
        let dark_rep = run_night_lighting_audit(&w, &json!({ "bounds": [-24, 63, -24, 24, 90, 24] }));
        assert!(
            dark_rep["fixes"].as_array().unwrap().iter().any(|i| i["code"] == "ZERO_NIGHT_LIGHTING"),
            "Unlit scene must flag ZERO_NIGHT_LIGHTING: {}",
            dark_rep
        );
        let lonely_comp = run_composition_audit(&w, &json!({ "bounds": [-24, 63, -24, 24, 90, 24] }));
        assert!(
            lonely_comp["fixes"].as_array().unwrap().iter().any(|i| i["code"] == "MONOCHROME_PALETTE"),
            "Single-material unlit volume must flag MONOCHROME_PALETTE: {}",
            lonely_comp
        );
        assert!(
            lonely_comp["fixes"].as_array().unwrap().iter().any(|i| i["code"] == "WEAK_NIGHT_LIGHTING_HIERARCHY"),
            "Unlit volume must flag WEAK_NIGHT_LIGHTING_HIERARCHY: {}",
            lonely_comp
        );

        // Now add 3-tier lighting (ground lanterns across 4 quadrants, backlit mid windows, crown beacons) + 2 supporting lower clusters + stepped roof height variance
        for &(lx, lz) in &[(-14, -14), (14, -14), (-14, 14), (14, 14), (-6, 6), (6, 6)] {
            w.set_id(lx, 65, lz, lantern);
        }
        // Mid-tier backlit translucent windows on hero facade
        for wy in [68, 72] {
            for wx in [-2, 2] {
                w.set_id(wx, wy, 5, glass);
                w.set_id(wx, wy, 4, glow);
                w.set_id(wx, wy, -5, glass);
                w.set_id(wx, wy, -4, glow);
            }
        }
        // Crown spire + crown accents
        for y in 79i32..=86 {
            let r = (86 - y) / 2;
            for x in -r..=r {
                for z in -r..=r {
                    w.set_id(x, y, z, roof);
                }
            }
        }
        w.set_id(0, 87, 0, lantern);
        w.set_id(0, 83, 2, lantern);
        // Two smaller supporting structures in distinct quadrants
        for &(cx, cz, top_y) in &[(-16, -12, 70), (16, 12, 72)] {
            for x in (cx - 3)..=(cx + 3) {
                for z in (cz - 3)..=(cz + 3) {
                    for y in 64..=top_y {
                        w.set_id(x, y, z, if y == top_y { roof } else { oak });
                    }
                }
            }
        }

        let lit_rep = run_night_lighting_audit(&w, &json!({ "bounds": [-24, 63, -24, 24, 90, 24] }));
        assert!(lit_rep["score"].as_u64().unwrap() >= 80, "3-tier backlit lighting should score >=80: {}", lit_rep);
        assert!(lit_rep["windows"]["backlit_window_voxels"].as_u64().unwrap() >= 4, "Should detect backlit windows: {}", lit_rep);
        assert_eq!(lit_rep["dark_quadrants"].as_array().unwrap().len(), 0);

        let rich_comp = run_composition_audit(&w, &json!({ "bounds": [-24, 63, -24, 24, 90, 24] }));
        assert!(rich_comp["score"].as_u64().unwrap() >= 75, "Multi-cluster varied-skyline lit build should score >=75: {}", rich_comp);
        assert!(rich_comp["scale_hierarchy"]["supporting_clusters"].as_u64().unwrap() >= 2);
    }
