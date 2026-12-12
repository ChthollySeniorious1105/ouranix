use super::*;
use crate::server::make_test_app_state;
use serde_json::json;

#[tokio::test]
async fn test_tool_camera_ascii_views_on_populated_world() {
    let (st, tmp) = make_test_app_state("mcp_tool_camera");
    {
        let wf = st.workflows.get_or_create(Some("ut_cam"), None);
        let mut w = wf.world.write();
        let stone = w.palette.get_or_insert("stone_bricks");
        for x in -3..=3 {
            for y in 64..=68 {
                for z in -3..=3 {
                    w.set_id(x, y, z, stone);
                }
            }
        }
    }

    let res = handle_capture_camera(
        st.clone(),
        &json!({"preset": "ascii_views", "max_cols": 24, "max_rows": 14}),
        Some("ut_cam"),
    )
    .await
    .expect("ascii_views preset should succeed on populated world");
    let txt = res["content"][0]["text"].as_str().unwrap_or("");
    assert!(
        !txt.is_empty(),
        "ascii_views must return non-empty text output"
    );

    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn test_remote_mode_confines_camera_reference_and_bgm_paths() {
    let (st, tmp) = crate::server::make_test_app_state_with_remote("mcp_cam_remote", true);
    let outside_dir =
        std::env::temp_dir().join(format!("ouranix_cam_out_{}", crate::projects::now_unix()));
    let _ = std::fs::create_dir_all(&outside_dir);
    let outside_img = outside_dir.join("ref.png");
    std::fs::write(&outside_img, b"PNG").unwrap();

    let err_ref = handle_capture_camera(
        st.clone(),
        &json!({"preset": "analyze_ref", "reference_image": outside_img.to_string_lossy().to_string()}),
        Some("ut_cam_rem"),
    )
    .await
    .expect_err("Remote mode must reject outside reference_image");
    assert!(err_ref.contains("Remote mode"), "{}", err_ref);

    let err_dir = handle_capture_camera(
        st.clone(),
        &json!({"preset": "analyze_multiview", "image_dir": outside_dir.to_string_lossy().to_string()}),
        Some("ut_cam_rem"),
    )
    .await
    .expect_err("Remote mode must reject outside image_dir");
    assert!(err_dir.contains("Remote mode"), "{}", err_dir);

    let err_bgm_flag = handle_capture_camera(
        st.clone(),
        &json!({"preset": "studio_poster", "bgm_path": "-f lavfi"}),
        Some("ut_cam_rem"),
    )
    .await
    .expect_err("Leading '-' in bgm_path must be rejected");
    assert!(err_bgm_flag.contains("Leading '-'"), "{}", err_bgm_flag);

    let _ = std::fs::remove_dir_all(&outside_dir);
    let _ = std::fs::remove_dir_all(&tmp);
}

fn write_synthetic_facade_png(path: &std::path::Path, w: u32, h: u32) {
    let mut img: image::RgbaImage =
        image::ImageBuffer::from_pixel(w, h, image::Rgba([140, 185, 235, 255]));
    // Draw pitched roof triangle + 5-bay columned facade
    let x0 = w / 6;
    let x1 = w - w / 6;
    let y_roof_top = h / 6;
    let y_eave = h / 2;
    let y_base = h - h / 8;
    let cx = (x0 + x1) / 2;
    for y in y_roof_top..=y_eave {
        let t = (y - y_roof_top) as f32 / (y_eave - y_roof_top).max(1) as f32;
        let half = ((x1 - x0) as f32 * 0.5 * t) as u32;
        for x in cx.saturating_sub(half)..=(cx + half).min(w - 1) {
            img.put_pixel(x, y, image::Rgba([62, 68, 82, 255]));
        }
    }
    for y in y_eave..=y_base {
        for x in x0..=x1 {
            img.put_pixel(x, y, image::Rgba([225, 218, 205, 255]));
        }
    }
    // 6 dark vertical columns -> 5 bays
    let span = x1 - x0;
    for i in 0..=5 {
        let px = x0 + (span * i) / 5;
        for dx in 0..4 {
            for y in y_eave..=y_base {
                img.put_pixel((px + dx).min(x1), y, image::Rgba([92, 54, 36, 255]));
            }
        }
    }
    let mut buf = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
        .unwrap();
    std::fs::write(path, &buf).unwrap();
}

#[tokio::test]
async fn test_analyze_ref_images_modes_refspec_persistence_contract_and_visual_hull_pose_gate() {
    let (st, tmp) = make_test_app_state("refspec_contract_e2e");
    let ref_path = st.exports_dir.join("test_5bay_hall.png");
    write_synthetic_facade_png(&ref_path, 640, 420);

    // 1. Default `analyze_ref(ref_view="all")` MUST default to `images="paths"` (ZERO inline base64!)
    //    and MUST persist `projects/<world_id>/refspec.json` with SHA-256!
    let r_paths = handle_capture_camera(
        st.clone(),
        &json!({
            "preset": "analyze_ref",
            "reference_image": ref_path.to_string_lossy(),
            "ref_view": "all",
            "width": 640,
            "height": 420
        }),
        Some("ref_w1"),
    )
    .await
    .expect("analyze_ref paths mode should succeed");
    let c_paths = r_paths["content"].as_array().unwrap();
    assert_eq!(
        c_paths.len(),
        1,
        "Default images='paths' must return ONLY 1 text content block (no inline base64)"
    );
    assert_eq!(c_paths[0]["type"], "text");
    let j_paths: Value = serde_json::from_str(c_paths[0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(j_paths["images_mode"], "paths");
    let imgs_arr = j_paths["images"].as_array().unwrap();
    assert_eq!(imgs_arr.len(), 4, "ref_view='all' writes 4 PNGs to disk");
    for item in imgs_arr {
        let p = item["path"].as_str().unwrap();
        assert!(
            std::path::Path::new(p).is_file(),
            "Saved analysis image must exist on disk: {}",
            p
        );
    }
    let rs_path = j_paths["refspec_path"].as_str().unwrap();
    assert!(
        std::path::Path::new(rs_path).is_file(),
        "refspec.json must be written inside project dir: {}",
        rs_path
    );
    let rs_sha = j_paths["refspec_sha256"].as_str().unwrap().to_string();
    assert_eq!(rs_sha.len(), 64, "refspec_sha256 must be full SHA-256 hex");
    assert_eq!(
        j_paths["image_sha256"].as_str().unwrap().len(),
        64,
        "image_sha256 must be full SHA-256 hex"
    );

    // 2. `images="none"` returns 0 saved images while still returning full structural JSON
    let r_none = handle_capture_camera(
        st.clone(),
        &json!({
            "preset": "analyze_ref",
            "reference_image": ref_path.to_string_lossy(),
            "ref_view": "all",
            "images": "none"
        }),
        Some("ref_w1"),
    )
    .await
    .unwrap();
    assert_eq!(r_none["content"].as_array().unwrap().len(), 1);
    let j_none: Value =
        serde_json::from_str(r_none["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(j_none["images_mode"], "none");
    assert!(j_none["images"].as_array().unwrap().is_empty());
    assert!(j_none["architectural_structure"]["roof_pitch_deg"].is_number());

    // 3. `images="inline"` explicitly opts into MCP inline image blocks
    let r_inline = handle_capture_camera(
        st.clone(),
        &json!({
            "preset": "analyze_ref",
            "reference_image": ref_path.to_string_lossy(),
            "ref_view": "grid",
            "images": "inline"
        }),
        Some("ref_w1"),
    )
    .await
    .unwrap();
    let c_in = r_inline["content"].as_array().unwrap();
    assert_eq!(c_in.len(), 2);
    assert_eq!(c_in[0]["type"], "image");
    assert_eq!(c_in[1]["type"], "text");

    // 4. Pure-TCP `analyze_ref(ref_view="all")` MUST NEVER blow up into 7MB truncated blob!
    let mut sess = Some("ref_tcp".to_string());
    let mut last_pv: Option<String> = None;
    let tcp_res = crate::tcp_weak::handle_tcp_request(
        st.clone(),
        json!({
            "id": 10,
            "op": "analyze_ref",
            "world": "ref_tcp",
            "args": {
                "reference_image": ref_path.to_string_lossy(),
                "ref_view": "all",
                "width": 1280,
                "height": 840
            }
        }),
        &mut sess,
        &mut last_pv,
    )
    .await;
    assert_eq!(tcp_res["ok"], true, "TCP analyze_ref failed: {}", tcp_res);
    let tcp_json_len = serde_json::to_string(&tcp_res).unwrap().len();
    assert!(
        tcp_json_len < 16_384,
        "TCP analyze_ref receipt must be compact (<16KB), got {} chars",
        tcp_json_len
    );
    assert_eq!(tcp_res["data"]["images_mode"], "paths");
    assert_eq!(tcp_res["data"]["images"].as_array().unwrap().len(), 4);
    assert!(tcp_res["data"]["architectural_structure"]["detected_horizontal_bays"].is_number());
    assert!(tcp_res["data"]["refspec_sha256"].as_str().unwrap().len() == 64);

    // 5. Visual Hull MUST refuse unknown/omitted/3-4/perspective/single-axis poses & degrade to structure-only!
    let r_hull_bad = handle_capture_camera(
        st.clone(),
        &json!({
            "preset": "visual_hull",
            "place_guide": true,
            "views": [
                { "ref": ref_path.to_string_lossy(), "view": "front_right" },
                { "ref": ref_path.to_string_lossy() }
            ]
        }),
        Some("ref_w1"),
    )
    .await
    .expect("visual_hull should degrade cleanly rather than crash");
    let j_hb: Value =
        serde_json::from_str(r_hull_bad["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(j_hb["hull_computed"], false);
    assert_eq!(j_hb["hull_status"], "refused_unknown_pose");
    assert_eq!(j_hb["degraded_to"], "structure_only");
    assert_eq!(j_hb["guide_blocks_placed"], 0);
    assert!(
        j_hb["message"].as_str().unwrap().contains("正/侧/背/顶"),
        "Refusal message must explicitly explain required ortho views: {}",
        j_hb["message"]
    );
    assert_eq!(j_hb["structure_only"]["view_count"], 2);

    // Single-axis `[front, back]` also refused!
    let r_hull_1axis = handle_capture_camera(
        st.clone(),
        &json!({
            "preset": "visual_hull",
            "views": [
                { "ref": ref_path.to_string_lossy(), "view": "front" },
                { "ref": ref_path.to_string_lossy(), "view": "back" }
            ]
        }),
        Some("ref_w1"),
    )
    .await
    .unwrap();
    let j_h1: Value =
        serde_json::from_str(r_hull_1axis["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(j_h1["hull_computed"], false);
    assert_eq!(j_h1["degraded_to"], "structure_only");

    // Calibrated orthographic `[front, right]` succeeds with `images_mode="paths"`!
    let r_hull_ok = handle_capture_camera(
        st.clone(),
        &json!({
            "preset": "visual_hull",
            "target_width": 14,
            "views": [
                { "ref": ref_path.to_string_lossy(), "view": "front" },
                { "ref": ref_path.to_string_lossy(), "view": "right" }
            ]
        }),
        Some("ref_w1"),
    )
    .await
    .unwrap();
    let j_hok: Value =
        serde_json::from_str(r_hull_ok["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(j_hok["hull_computed"], true);
    assert_eq!(j_hok["hull_status"], "computed_ortho");
    assert_eq!(j_hok["images_mode"], "paths");

    // 6. Executable RefSpec contract in `audit_craft` + Part/Recipe hash binding!
    let wf = st.workflows.get_or_create(Some("ref_contract_w"), None);
    // Build a matching 5-bay (6 timber columns across X=-10..=10) pitched-roof hall first
    {
        let mut w = wf.world.write();
        let grass = w.palette.get_or_insert("grass_block");
        let stone = w.palette.get_or_insert("stone_bricks");
        let plaster = w.palette.get_or_insert("calcite");
        let log = w.palette.get_or_insert("stripped_spruce_log[axis=y]");
        let roof = w
            .palette
            .get_or_insert("deepslate_tile_stairs[facing=north,half=bottom]");
        w.begin_tx("ground", false);
        for x in -16..=16 {
            for z in -12..=12 {
                w.set_id(x, 64, z, grass);
            }
        }
        w.commit_tx();

        w.begin_tx("build_hall", false);
        // Floor + walls X=-10..=10 (width 21), Z=-6..=6 (depth 13), wall height 65..=70
        for x in -10..=10 {
            for z in -6..=6 {
                w.set_id(x, 64, z, stone);
                if x == -10 || x == 10 || z == -6 || z == 6 {
                    for y in 65..=70 {
                        w.set_id(x, y, z, plaster);
                    }
                }
            }
        }
        // 6 timber columns on front (z=6) & back (z=-6) at x = -10, -6, -2, 2, 6, 10 -> 5 bays!
        for &cx in &[-10, -6, -2, 2, 6, 10] {
            for y in 65..=70 {
                w.set_id(cx, y, 6, log);
                w.set_id(cx, y, -6, log);
            }
        }
        // 1:1 45-degree gable roof rising 6 blocks from z=-6..=6 (y=70..=76)
        for layer in 0..=6 {
            let rz0 = -6 + layer;
            let rz1 = 6 - layer;
            for x in -10..=10 {
                for z in rz0..=rz1 {
                    if z == rz0 || z == rz1 || layer == 6 {
                        w.set_id(x, 70 + layer, z, roof);
                    }
                }
            }
        }
        w.commit_tx();
    }
    // 6a. Incomplete refspec (missing datum & pitch) -> RED `REFSPEC_INCOMPLETE`
    let _ = crate::mcp::execute_tool(
        st.clone(),
        "ouranix_inspect_region",
        &json!({
            "world_id": "ref_contract_w",
            "mode": "set_refspec",
            "refspec": {
                "reference_image": ref_path.to_string_lossy(),
                "bays": 5
            }
        }),
        Some("ref_contract_w"),
    )
    .await
    .unwrap();
    let aud_inc = crate::weak_mode::run_craft_audit(&wf.world.read(), &json!({})).unwrap();
    let inc_codes: Vec<&str> = aud_inc["blocking_defects"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d["code"].as_str())
        .collect();
    assert!(
        inc_codes.contains(&"REFSPEC_INCOMPLETE"),
        "Incomplete refspec must fail audit: {:?}",
        inc_codes
    );
    assert_eq!(aud_inc["verdict"], "FAIL");

    // 6b. Lock complete 5-bay pitched refspec (ground=64, eave=70, ridge=76, pitch=45 deg)
    let set_ok = crate::mcp::execute_tool(
        st.clone(),
        "ouranix_inspect_region",
        &json!({
            "world_id": "ref_contract_w",
            "mode": "set_refspec",
            "refspec": {
                "bays": 5,
                "datum": { "y_ground": 64, "y_eave": 70, "y_ridge": 76 },
                "pitch": { "roof_pitch_deg": 45.0, "step_recipe": "classic_full_stairs (1:1)" }
            }
        }),
        Some("ref_contract_w"),
    )
    .await
    .unwrap();
    let set_j: Value =
        serde_json::from_str(set_ok["content"][0]["text"].as_str().unwrap()).unwrap();
    let locked_hash = set_j["refspec_sha256"].as_str().unwrap().to_string();
    {
        let mut w = wf.world.write();
        let part = w
            .record_part_from_last_tx("main_hall", "build_structure", "hall")
            .unwrap();
        assert_eq!(
            part.refspec_sha256.as_deref(),
            Some(locked_hash.as_str()),
            "Built part must record active refspec_sha256"
        );
    }

    // Before running visual diff -> bays/datum/pitch match, ONLY `REFSPEC_DIFF_SKIPPED` fails RED!
    let aud_nodiff = crate::weak_mode::run_craft_audit(&wf.world.read(), &json!({})).unwrap();
    assert_eq!(aud_nodiff["refspec_report"]["measured"]["bays"], 5);
    assert_eq!(aud_nodiff["refspec_report"]["checks"]["bays_match"], true);
    assert_eq!(aud_nodiff["refspec_report"]["checks"]["datum_match"], true);
    assert_eq!(aud_nodiff["refspec_report"]["checks"]["pitch_match"], true);
    assert_eq!(
        aud_nodiff["refspec_report"]["checks"]["diff_checked"],
        false
    );
    assert!(
        aud_nodiff["blocking_defects"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == "REFSPEC_DIFF_SKIPPED"),
        "Skipping visual diff must trigger REFSPEC_DIFF_SKIPPED: {}",
        aud_nodiff["blocking_defects"]
    );

    // Run visual diff (`compare_image`) -> records diff check in refspec + refspec_report.passed == true!
    let diff_res = handle_capture_camera(
        st.clone(),
        &json!({
            "compare_image": ref_path.to_string_lossy(),
            "images": "paths",
            "width": 320,
            "height": 200
        }),
        Some("ref_contract_w"),
    )
    .await
    .unwrap();
    let diff_j: Value =
        serde_json::from_str(diff_res["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(diff_j["refspec_diff_recorded"], true);

    let aud_after = crate::weak_mode::run_craft_audit(&wf.world.read(), &json!({})).unwrap();
    assert_eq!(
        aud_after["refspec_report"]["passed"], true,
        "After diff, matching 5-bay pitched hall must pass refspec contract: {}",
        aud_after["refspec_report"]
    );

    // 6c. Change spec to 9 bays -> MUST turn RED with `REFSPEC_BAYS_MISMATCH`!
    let _ = crate::mcp::execute_tool(
        st.clone(),
        "ouranix_inspect_region",
        &json!({
            "world_id": "ref_contract_w",
            "mode": "set_refspec",
            "refspec": { "bays": 9 }
        }),
        Some("ref_contract_w"),
    )
    .await
    .unwrap();
    let aud_bad_bays = crate::weak_mode::run_craft_audit(&wf.world.read(), &json!({})).unwrap();
    assert_eq!(
        aud_bad_bays["refspec_report"]["checks"]["bays_match"],
        false
    );
    assert!(
        aud_bad_bays["blocking_defects"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == "REFSPEC_BAYS_MISMATCH"),
        "Mismatched bay count must fail RED: {}",
        aud_bad_bays["blocking_defects"]
    );

    // 6d. `.ouranix` OVZ roundtrip preserves `world.refspec` and `part.refspec_sha256`!
    let ovz = crate::projects::encode_world_ovz(&wf.world.read()).unwrap();
    let mut reloaded = crate::world::World::new_with_auto_mc_jar(&st.assets_dir, false);
    crate::projects::decode_world_ovz(&mut reloaded, &ovz).unwrap();
    assert_eq!(
        reloaded.refspec.as_ref().and_then(|r| r.bays),
        Some(9),
        ".ouranix OVZ roundtrip must preserve RefSpec"
    );
    assert_eq!(
        reloaded.parts["main_hall"].refspec_sha256.as_deref(),
        Some(locked_hash.as_str())
    );

    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn test_capture_camera_honors_yaw_only_orbital_position() {
    let (st, tmp) = make_test_app_state("mcp_cam_yaw");
    {
        let wf = st.workflows.get_or_create(Some("ut_yaw_cam"), None);
        let mut w = wf.world.write();
        let sb = w.palette.get_or_insert("stone_bricks");
        for x in -6..=6 {
            for y in 64..=72 {
                for z in -6..=6 {
                    if x == -6 || x == 6 || z == -6 || z == 6 || y == 64 || y == 72 {
                        w.set_id(x, y, z, sb);
                    }
                }
            }
        }
    }

    let r30 = handle_capture_camera(
        st.clone(),
        &json!({"yaw": 30, "width": 160, "height": 120, "images": "none"}),
        Some("ut_yaw_cam"),
    )
    .await
    .expect("capture yaw=30");
    let r60 = handle_capture_camera(
        st.clone(),
        &json!({"yaw": 60, "width": 160, "height": 120, "images": "none"}),
        Some("ut_yaw_cam"),
    )
    .await
    .expect("capture yaw=60");

    let j30: Value = serde_json::from_str(r30["content"][0]["text"].as_str().unwrap()).unwrap();
    let j60: Value = serde_json::from_str(r60["content"][0]["text"].as_str().unwrap()).unwrap();
    let c30 = j30["cam"].as_array().expect("cam30");
    let c60 = j60["cam"].as_array().expect("cam60");
    let l30 = j30["look_at"].as_array().expect("look30");

    let dx = c60[0].as_f64().unwrap() - c30[0].as_f64().unwrap();
    let dz = c60[2].as_f64().unwrap() - c30[2].as_f64().unwrap();
    let sep = (dx * dx + dz * dz).sqrt();
    assert!(
        sep > 5.0,
        "yaw=30 ({:?}) and yaw=60 ({:?}) MUST produce distinct camera positions (sep={:.2})",
        c30,
        c60,
        sep
    );

    let a30 = (c30[0].as_f64().unwrap() - l30[0].as_f64().unwrap())
        .atan2(c30[2].as_f64().unwrap() - l30[2].as_f64().unwrap())
        .to_degrees();
    let a60 = (c60[0].as_f64().unwrap() - l30[0].as_f64().unwrap())
        .atan2(c60[2].as_f64().unwrap() - l30[2].as_f64().unwrap())
        .to_degrees();
    assert!(
        (a30 - 30.0).abs() < 1.5 && (a60 - 60.0).abs() < 1.5,
        "Expected orbital yaw ~30° and ~60°, got {:.1}° and {:.1}°",
        a30,
        a60
    );

    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn test_mcp_p0_p1_inspect_presets_and_physical_weathering_e2e() {
    let (st, tmp) = make_test_app_state("mcp_p0_p1_e2e");
    let wid = "ut_p0_p1";
    {
        let wf = st.workflows.get_or_create(Some(wid), None);
        let mut w = wf.world.write();
        let grass = w.palette.get_or_insert("grass_block");
        let sb = w.palette.get_or_insert("stone_bricks");
        let glass = w.palette.get_or_insert("glass_pane");
        let roof = w.palette.get_or_insert("deepslate_tiles");
        for x in -10..=10 {
            for z in -10..=10 {
                w.set_id(x, 63, z, grass);
            }
        }
        for x in -5..=5 {
            for z in -5..=5 {
                w.set_id(x, 71, z, roof);
                for y in 64..=70 {
                    let edge = x == -5 || x == 5 || z == -5 || z == 5;
                    let door = z == 5 && (-1..=1).contains(&x) && (64..=66).contains(&y);
                    let win = z == 5 && (x == -3 || x == 3) && (67..=68).contains(&y);
                    if edge && !door {
                        w.set_id(x, y, z, if win { glass } else { sb });
                    }
                }
            }
        }
        // Overhanging front eave
        for x in -6..=6 {
            w.set_id(x, 71, 6, roof);
        }
    }

    // 1. P0-1: palette_sheet via MCP
    let pal_res = handle_capture_camera(
        st.clone(),
        &json!({"preset": "palette_sheet", "family": "neutral_stone", "limit": 24, "images": "paths"}),
        Some(wid),
    )
    .await
    .expect("MCP palette_sheet");
    let pal_j: Value =
        serde_json::from_str(pal_res["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(pal_j["preset"], "palette_sheet");
    assert!(pal_j["blocks_count"].as_u64().unwrap_or(0) >= 6);
    assert!(
        pal_j["saved_paths"]
            .as_array()
            .map(|a| a.len())
            .unwrap_or(0)
            >= 1
    );
    assert!(std::path::Path::new(pal_j["saved_path"].as_str().unwrap()).is_file());

    // 2. P0-2: ref_compare via MCP (using a local reference PNG inside exports/captures)
    let ref_dir = st.exports_dir.join("captures");
    let _ = std::fs::create_dir_all(&ref_dir);
    let ref_file = ref_dir.join("ref_test_320x200.png");
    let mut ref_img: image::RgbImage = image::ImageBuffer::new(320, 200);
    for (x, y, px) in ref_img.enumerate_pixels_mut() {
        *px = image::Rgb([(x % 255) as u8, 140, (y % 255) as u8]);
    }
    ref_img.save(&ref_file).expect("save ref png");

    let cmp_res = handle_capture_camera(
        st.clone(),
        &json!({
            "preset": "ref_compare",
            "reference_path": ref_file.to_string_lossy(),
            "overlay_alpha": 0.45,
            "images": "paths",
            "landmarks": [
                {"name": "left_eave", "ref_xy": [60, 40], "render_xy": [260, 42]},
                {"name": "right_eave", "ref_xy": [260, 40], "render_xy": [60, 42]}
            ]
        }),
        Some(wid),
    )
    .await
    .expect("MCP ref_compare");
    let cmp_j: Value =
        serde_json::from_str(cmp_res["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(cmp_j["preset"], "ref_compare");
    assert_eq!(cmp_j["mirror_detected"], true);
    assert_eq!(
        cmp_j["landmark_deltas"].as_array().map(|a| a.len()),
        Some(2)
    );
    assert_eq!(
        cmp_j["horizontal_order_warnings"]
            .as_array()
            .map(|a| a.len()),
        Some(1)
    );
    assert!(std::path::Path::new(cmp_j["side_by_side_path"].as_str().unwrap()).is_file());
    assert!(std::path::Path::new(cmp_j["alpha_overlay_path"].as_str().unwrap()).is_file());

    // 3. P1-2: walkthrough_3pt & bay_corner_sample via MCP
    let wt_res = handle_capture_camera(
        st.clone(),
        &json!({"preset": "walkthrough_3pt", "width": 780, "height": 260, "quality": "vanilla", "images": "paths"}),
        Some(wid),
    )
    .await
    .expect("MCP walkthrough_3pt");
    let wt_j: Value = serde_json::from_str(wt_res["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(wt_j["preset"], "walkthrough_3pt");
    assert_eq!(wt_j["shots"].as_array().map(|a| a.len()), Some(3));

    let bc_res = handle_capture_camera(
        st.clone(),
        &json!({"preset": "bay_corner_sample", "width": 600, "height": 300, "quality": "vanilla", "images": "paths"}),
        Some(wid),
    )
    .await
    .expect("MCP bay_corner_sample");
    let bc_j: Value = serde_json::from_str(bc_res["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(bc_j["preset"], "bay_corner_sample");
    assert_eq!(bc_j["shots"].as_array().map(|a| a.len()), Some(2));

    // 4. P1-1: ouranix_replace_blocks with masonry_coursing + weathering_causes via MCP
    let rep_res = crate::mcp::execute_tool(
        st.clone(),
        "ouranix_replace_blocks",
        &json!({
            "world_id": wid,
            "from": "stone_bricks",
            "masonry_coursing": true,
            "weathering_causes": ["all"],
            "max_cluster_run": 10,
            "base_field_ratio": 0.25,
            "bounds": [-5, 64, -5, 5, 70, 5]
        }),
        Some(wid),
    )
    .await
    .expect("MCP replace_blocks physical weathering");
    let rep_j: Value =
        serde_json::from_str(rep_res["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(rep_j["masonry_coursing"], true);
    assert!(rep_j["blocks_painted"].as_u64().unwrap_or(0) > 10);
    assert!(
        rep_j["before_max_cluster_run"].as_u64().unwrap_or(0)
            > rep_j["after_max_cluster_run"].as_u64().unwrap_or(999)
    );
    assert!(rep_j["cause_hits"]["damp_base"].as_u64().unwrap_or(0) > 0);
    assert!(rep_j["cause_hits"]["window_drip"].as_u64().unwrap_or(0) > 0);

    let _ = std::fs::remove_dir_all(&tmp);
}
