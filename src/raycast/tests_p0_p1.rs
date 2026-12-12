use super::*;
use crate::world::World;
use image::{ImageBuffer, Rgb};
use serde_json::json;
use std::path::Path;

#[test]
fn test_palette_sheet_renders_valid_png_sorting_and_version_filter() {
    let assets = Path::new("assets");
    if !assets.join("atlas_meta.json").is_file() {
        return;
    }
    let mut world = World::new_with_auto_mc_jar(assets, false);
    let (png_all, meta_all) = try_render_palette_sheet_png(
        &world,
        &PaletteSheetOpts {
            family: "all",
            face: "side",
            query: "",
            blocks: &[],
            tile_size: 48,
            cols: 8,
            limit: 64,
            max_roughness: 0.40,
            exclude_gravity: true,
            include_mods: true,
        },
    )
    .expect("palette_sheet all must succeed");
    assert!(png_all.starts_with(b"\x89PNG\r\n\x1a\n"));
    let decoded = image::load_from_memory(&png_all).expect("valid palette_sheet PNG");
    assert!(decoded.width() >= 300 && decoded.height() >= 150);
    assert!(
        meta_all["blocks_count"].as_u64().unwrap_or(0) >= 16,
        "Expected >= 16 palette swatches, got {}",
        meta_all
    );

    // Explicit block list + neutral_stone family filter
    let explicit = vec![
        "deepslate_tiles".to_string(),
        "stone_bricks".to_string(),
        "calcite".to_string(),
    ];
    let (png_exp, meta_exp) = try_render_palette_sheet_png(
        &world,
        &PaletteSheetOpts {
            family: "all",
            face: "side",
            query: "",
            blocks: &explicit,
            tile_size: 48,
            cols: 6,
            limit: 16,
            max_roughness: 0.80,
            exclude_gravity: false,
            include_mods: false,
        },
    )
    .expect("explicit palette_sheet must succeed");
    assert!(png_exp.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert_eq!(meta_exp["blocks_count"].as_u64(), Some(3));
    let entries = meta_exp["entries"].as_array().expect("entries array");
    // Verify monotonic dark -> light sorting inside neutral_stone
    let l_vals: Vec<f64> = entries
        .iter()
        .filter(|e| e["family"] == "neutral_stone")
        .filter_map(|e| e["lab_l"].as_f64())
        .collect();
    for pair in l_vals.windows(2) {
        assert!(
            pair[0] <= pair[1] + 0.2,
            "Swatches inside a family must sort dark->light: {:?}",
            l_vals
        );
    }

    // MC 1.20.1 filtering excludes 1.21+ blocks (tuff_bricks / pale_oak_planks)
    world.palette.target_version = crate::mc_version::McVersion::V1_20_1;
    let (_, meta_120) = try_render_palette_sheet_png(
        &world,
        &PaletteSheetOpts {
            family: "all",
            face: "side",
            query: "tuff_bricks",
            blocks: &[],
            tile_size: 48,
            cols: 6,
            limit: 32,
            max_roughness: 0.80,
            exclude_gravity: false,
            include_mods: false,
        },
    )
    .unwrap_or_else(|_| (Vec::new(), json!({"blocks_count": 0, "entries": []})));
    let has_tuff_bricks = meta_120["entries"]
        .as_array()
        .map(|arr| arr.iter().any(|e| e["id"] == "tuff_bricks"))
        .unwrap_or(false);
    assert!(
        !has_tuff_bricks,
        "MC 1.20.1 palette_sheet must filter out 1.21-only tuff_bricks"
    );
}

#[test]
fn test_ref_compare_landmarks_mirror_detection_and_aspect_ratio_guard() {
    // 1. Aspect ratio resolution & strict mismatch guard
    let auto_sz = resolve_ref_compare_render_size(320, 200, None, None).expect("auto size");
    assert_eq!(
        auto_sz.0 * 200,
        auto_sz.1 * 320,
        "Auto-derived render size must preserve 16:10 reference aspect ratio: {:?}",
        auto_sz
    );
    let bad_aspect = resolve_ref_compare_render_size(320, 200, Some(640), Some(640));
    assert!(
        bad_aspect.is_err(),
        "Mismatched explicit render aspect ratio must fail loudly"
    );

    // 2. Landmark parsing (array-of-objects and object-map)
    let lm_arr = parse_ref_landmarks(&json!([
        {"name": "left_tower", "ref_xy": [80, 50], "render_xy": [84, 48]},
        {"name": "right_tower", "ref_xy": [240, 50], "render_xy": [238, 52]}
    ]))
    .expect("parse array landmarks");
    assert_eq!(lm_arr.len(), 2);

    let lm_swapped = parse_ref_landmarks(&json!({
        "left_tower": {"ref_xy": [80, 50], "render_xy": [240, 50]},
        "right_tower": {"ref_xy": [240, 50], "render_xy": [80, 50]}
    }))
    .expect("parse map landmarks");
    assert_eq!(lm_swapped.len(), 2);

    // 3. Synthetic 320x200 reference & render images
    let mut ref_img: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::new(320, 200);
    let mut ren_img: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::new(320, 200);
    for y in 0..200 {
        for x in 0..320 {
            ref_img.put_pixel(x, y, Rgb([(x % 256) as u8, 120, (y % 256) as u8]));
            ren_img.put_pixel(x, y, Rgb([((x + 10) % 256) as u8, 125, (y % 256) as u8]));
        }
    }
    let mut ren_png = Vec::new();
    image::DynamicImage::ImageRgb8(ren_img)
        .write_to(
            &mut std::io::Cursor::new(&mut ren_png),
            image::ImageFormat::Png,
        )
        .expect("encode render png");

    // Aligned landmarks -> mirror_detected == false
    let ok_cmp = compose_ref_compare(&ref_img, &ren_png, &lm_arr, 0.45).expect("compose aligned");
    let sbs = image::load_from_memory(&ok_cmp.side_by_side_png).expect("decode side_by_side");
    let ov = image::load_from_memory(&ok_cmp.alpha_overlay_png).expect("decode alpha_overlay");
    assert_eq!((sbs.width(), sbs.height()), (640, 200));
    assert_eq!((ov.width(), ov.height()), (320, 200));
    assert_eq!(ok_cmp.meta["mirror_detected"], false);
    assert_eq!(
        ok_cmp.meta["horizontal_order_warnings"]
            .as_array()
            .map(|a| a.len()),
        Some(0)
    );
    let deltas = ok_cmp.meta["landmark_deltas"]
        .as_array()
        .expect("landmark_deltas");
    assert_eq!(deltas.len(), 2);
    assert_eq!(deltas[0]["name"], "left_tower");
    assert_eq!(deltas[0]["dx_px"], 4.0);
    assert_eq!(deltas[0]["dy_px"], -2.0);
    assert!(deltas[0]["dx_norm"].as_f64().unwrap().abs() > 0.01);

    // Inverted left/right landmarks -> mirror_detected == true + horizontal_order_warnings non-empty
    let bad_cmp =
        compose_ref_compare(&ref_img, &ren_png, &lm_swapped, 0.5).expect("compose mirrored");
    assert_eq!(bad_cmp.meta["mirror_detected"], true);
    assert_eq!(
        bad_cmp.meta["horizontal_order_warnings"]
            .as_array()
            .map(|a| a.len()),
        Some(1)
    );
    assert!(bad_cmp.meta["mirror_warning"].as_str().is_some());
}

#[test]
fn test_walkthrough_3pt_and_bay_corner_sample_render_cleanly() {
    let assets = Path::new("assets");
    if !assets.join("atlas_meta.json").is_file() {
        return;
    }
    let mut world = World::new_with_auto_mc_jar(assets, false);
    let grass = world.palette.get_or_insert("grass_block");
    let wall = world.palette.get_or_insert("stone_bricks");
    let roof = world.palette.get_or_insert("deepslate_tiles");
    let floor = world.palette.get_or_insert("oak_planks");
    let glass = world.palette.get_or_insert("glass_pane");

    // Ground pad
    for x in -14..=14 {
        for z in -14..=14 {
            world.set_id(x, 63, z, grass);
        }
    }
    // Simple 11x7x11 house with doorway on +Z front and interior floor
    for x in -5..=5 {
        for z in -5..=5 {
            world.set_id(x, 64, z, floor);
            world.set_id(x, 70, z, roof);
            for y in 65..=69 {
                let is_edge = x == -5 || x == 5 || z == -5 || z == 5;
                let is_door = z == 5 && (-1..=1).contains(&x) && (65..=67).contains(&y);
                let is_win = z == 5 && (x == -3 || x == 3) && (66..=67).contains(&y);
                if is_edge && !is_door {
                    world.set_id(x, y, z, if is_win { glass } else { wall });
                }
            }
        }
    }

    let bounds = [-6, 63, -6, 6, 71, 6];
    let (wt_png, wt_meta) =
        try_render_walkthrough_3pt_png(&world, bounds, "+z", None, 900, 300, "day", "vanilla")
            .expect("walkthrough_3pt must succeed");
    assert!(wt_png.starts_with(b"\x89PNG\r\n\x1a\n"));
    let wt_img = image::load_from_memory(&wt_png).expect("decode walkthrough_3pt");
    assert!(wt_img.width() >= 780 && wt_img.height() >= 240);
    assert_eq!(wt_meta["preset"], "walkthrough_3pt");
    assert_eq!(wt_meta["eye_height_m"], 1.62);
    assert_eq!(wt_meta["shots"].as_array().map(|a| a.len()), Some(3));

    let (bc_png, bc_meta) =
        try_render_bay_corner_sample_png(&world, bounds, "+z", 640, 320, "day", "vanilla")
            .expect("bay_corner_sample must succeed");
    assert!(bc_png.starts_with(b"\x89PNG\r\n\x1a\n"));
    let bc_img = image::load_from_memory(&bc_png).expect("decode bay_corner_sample");
    assert!(bc_img.width() >= 560 && bc_img.height() >= 260);
    assert_eq!(bc_meta["preset"], "bay_corner_sample");
    assert_eq!(bc_meta["shots"].as_array().map(|a| a.len()), Some(2));
}
