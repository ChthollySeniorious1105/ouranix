use super::*;
use std::path::Path;

#[test]
fn test_transparent_cutout_and_block_state_preview() {
    let assets = Path::new("assets");
    if !assets.join("atlas_meta.json").is_file() {
        return;
    }
    let mut world = World::new(assets);
    let sb_id = world.palette.get_or_insert("minecraft:stone_bricks");
    world.set_id(0, 64, 0, sb_id);

    // 1. Verify transparent_bg cutout PNG on a world
    let mut cfg = crate::gpu::RenderSettings::vanilla();
    cfg.transparent_bg = true;
    let rgba = render_camera_rgba_ex(
        &world,
        &CameraView::new(
            [3.5, 66.5, 3.5],
            [0.5, 64.5, 0.5],
            -1.4,
            [160, 160],
            64.0,
            "day",
            None,
        ),
        &cfg,
        None,
    );
    assert_eq!(rgba.len(), 160 * 160 * 4);
    assert_eq!(
        rgba[3], 0,
        "Top-left sky corner must be fully transparent (alpha=0)"
    );
    let center_idx = (80 * 160 + 80) * 4;
    assert_eq!(
        rgba[center_idx + 3],
        255,
        "Center stone_bricks pixel must be opaque"
    );

    // 2. Verify render_block_states_preview (vanilla directional, stained glass, cross plant, air, missing)
    let specs = vec![
        (
            "oak_stairs_n_top".into(),
            "minecraft:oak_stairs[facing=north,half=top]".into(),
        ),
        ("red_glass".into(), "minecraft:red_stained_glass".into()),
        ("poppy".into(), "minecraft:poppy".into()),
        ("lantern".into(), "minecraft:lantern[hanging=true]".into()),
        ("air".into(), "minecraft:air".into()),
        ("missing_mod".into(), "fakemod:nonexistent_gear".into()),
    ];
    let items = render_block_states_preview(&world, &specs, 128, 45.0, 32.0, None, true);
    assert_eq!(items.len(), 6);
    assert!(items[0].is_known && !items[0].is_air && items[0].png.len() > 200);
    // Corner of stairs tile must be transparent; center opaque
    assert_eq!(items[0].rgba[3], 0);
    let c = (64 * 128 + 64) * 4;
    assert!(items[0].rgba[c + 3] > 200);
    // Red stained glass must have semi-transparent alpha and red channel dominance
    let glass_a = items[1].rgba[c + 3];
    assert!(
        glass_a > 20 && glass_a < 250,
        "Expected translucent glass alpha, got {}",
        glass_a
    );
    assert!(items[1].rgba[c] > items[1].rgba[c + 1]);
    // Poppy cross plant must have non-empty pixels
    let poppy_nonempty = items[2]
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] > 20)
        .count();
    assert!(
        poppy_nonempty > 300,
        "Poppy cross-plant rendered too few pixels: {}",
        poppy_nonempty
    );
    // Air must be 100% transparent
    assert!(items[4].is_air && items[4].rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 0));
    // Unknown modded block must flag is_known=false and draw purple-black missing cube
    assert!(!items[5].is_known && items[5].is_modded);
    assert!(items[5].rgba[c + 3] == 255);

    // 3. Verify Contact Sheet PNG composition
    let sheet_png = compose_block_states_contact_sheet(&items, 45.0, 32.0, true);
    let decoded = image::load_from_memory(&sheet_png).expect("Valid contact sheet PNG");
    assert!(decoded.width() >= 128 * 4);
    assert!(decoded.height() >= 128 * 2);
}

#[test]
fn test_tiled_stitch_parity_and_cpu_fallback_receipt_tag() {
    // 1. Verify 2D tile stitching into a full frame matches exact expected pixels across arbitrary tile bounds!
    let (fw, fh) = (10usize, 8usize);
    let mut expected = vec![0u8; fw * fh * 4];
    for y in 0..fh {
        for x in 0..fw {
            let i = (y * fw + x) * 4;
            expected[i] = (x * 20) as u8;
            expected[i + 1] = (y * 30) as u8;
            expected[i + 2] = ((x + y) * 10) as u8;
            expected[i + 3] = 255;
        }
    }
    let mut stitched = vec![0u8; fw * fh * 4];
    for &(tx0, ty0, tw, th) in &[
        (0usize, 0usize, 4usize, 3usize),
        (4, 0, 6, 3),
        (0, 3, 4, 5),
        (4, 3, 6, 5),
    ] {
        let mut tile = vec![0u8; tw * th * 4];
        for ly in 0..th {
            for lx in 0..tw {
                let src = ((ty0 + ly) * fw + (tx0 + lx)) * 4;
                let dst = (ly * tw + lx) * 4;
                tile[dst..dst + 4].copy_from_slice(&expected[src..src + 4]);
            }
        }
        crate::gpu::stitch_rgba_tile(&mut stitched, fw, &tile, tx0, ty0, tw, th);
    }
    assert_eq!(stitched, expected, "2D tiled stitching must be bit-exact!");

    // 2. Without GPU init, render_camera_png_with_meta smoothly falls back to CPU and reports "cpu_fallback"
    let assets = Path::new("assets");
    if !assets.join("atlas_meta.json").is_file() {
        return;
    }
    let mut w = World::new(assets);
    let sb = w.palette.get_or_insert("stone_bricks");
    w.set_id(0, 64, 0, sb);
    let out = render_camera_png_with_meta(
        &w,
        &CameraView::new(
            [4.0, 67.0, 4.0],
            [0.5, 64.5, 0.5],
            50.0,
            [160, 120],
            64.0,
            "day",
            None,
        ),
        &crate::gpu::RenderSettings::standard(),
        None,
    );
    assert!(
        out.bytes.starts_with(&[137, 80, 78, 71]),
        "Expected valid PNG output"
    );
    assert!(
        out.renderer == "cpu_fallback" || out.renderer == "gpu_wgpu",
        "Unexpected renderer tag: {}",
        out.renderer
    );
    if !crate::gpu::gpu_status().enabled {
        assert_eq!(out.renderer, "cpu_fallback");
    }
}

#[test]
fn test_pixel_level_shadow_contrast_and_dual_renderer_parity() {
    let assets = Path::new("assets");
    if !assets.join("atlas_meta.json").is_file() {
        return;
    }
    // Build a courtyard floor + cantilevered overhang roof so cast shadows contrast crisply with sunlit faces
    let mut w = World::new(assets);
    let floor = w.palette.get_or_insert("smooth_stone");
    let roof = w.palette.get_or_insert("deepslate_tiles");
    let post = w.palette.get_or_insert("spruce_log[axis=y]");
    for x in -10..=10 {
        for z in -10..=10 {
            w.set_id(x, 63, z, floor);
        }
    }
    for y in 64..=69 {
        for &(px, pz) in &[(-4, -4), (4, -4), (-4, 4), (4, 4)] {
            w.set_id(px, y, pz, post);
        }
    }
    for x in -6..=6 {
        for z in -6..=6 {
            w.set_id(x, 70, z, roof);
        }
    }

    let view = CameraView::new(
        [14.0, 74.0, 14.0],
        [0.0, 65.0, 0.0],
        48.0,
        [160, 120],
        96.0,
        "day",
        None,
    );
    let cfg = crate::gpu::RenderSettings::standard();
    let cpu_rgba = render_camera_rgba_cpu_only(&w, &view, &cfg);
    assert_eq!(cpu_rgba.len(), 160 * 120 * 4);

    let mut lumas: Vec<u8> = cpu_rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| ((p[0] as u32 * 299 + p[1] as u32 * 587 + p[2] as u32 * 114) / 1000) as u8)
        .collect();
    lumas.sort_unstable();
    let p10 = lumas[lumas.len() / 10];
    let p90 = lumas[(lumas.len() * 9) / 10];
    assert!(
        p90.saturating_sub(p10) >= 40,
        "Standard render must exhibit crisp sunlit-vs-shadow luminance contrast (p10={}, p90={})",
        p10,
        p90
    );

    // If GPU renderer is active, assert pixel-level RGB parity between GPU and CPU standard outputs!
    let auto_out = render_camera_rgba_with_meta(&w, &view, &cfg, None);
    if auto_out.renderer == "gpu_wgpu" {
        assert_eq!(auto_out.bytes.len(), cpu_rgba.len());
        let mut abs_diff_sum = 0u64;
        let n = (160 * 120) as u64;
        for (cp, gp) in cpu_rgba
            .as_chunks::<4>()
            .0
            .iter()
            .zip(auto_out.bytes.as_chunks::<4>().0.iter())
        {
            abs_diff_sum += (cp[0] as i32 - gp[0] as i32).unsigned_abs() as u64
                + (cp[1] as i32 - gp[1] as i32).unsigned_abs() as u64
                + (cp[2] as i32 - gp[2] as i32).unsigned_abs() as u64;
        }
        let mean_chan_diff = abs_diff_sum as f64 / (n * 3) as f64;
        assert!(
            mean_chan_diff < 18.0,
            "GPU and CPU standard renderers diverged beyond parity tolerance (mean RGB diff = {:.2})",
            mean_chan_diff
        );
    }
}

#[test]
fn test_eye_level_camera_preset_and_golden_hour_render() {
    let bounds = [-10, 64, -10, 10, 84, 10];
    let (cam, look, fov, max_d) =
        camera_for_named_view(bounds, "eye_level", "+z", false, 45.0, 16.0 / 9.0);
    assert!(
        cam[1] >= 65.5 && cam[1] <= 69.0,
        "eye_level camera must stay near human eye height above ground (y0=64), got {:?}",
        cam
    );
    assert!(
        look[1] > cam[1],
        "eye_level camera should look gently upward at the facade (cam_y={}, look_y={})",
        cam[1],
        look[1]
    );
    let (cam_l, _, _, _) =
        camera_for_named_view(bounds, "eye_level_left", "+z", false, 45.0, 16.0 / 9.0);
    assert!(cam[0] > 0.0 && cam_l[0] < 0.0);

    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new_with_auto_mc_jar(&assets, false);
    let sb = w.palette.get_or_insert("stone_bricks");
    for x in -4..=4 {
        for z in -4..=4 {
            for y in 64..=72 {
                w.set_id(x, y, z, sb);
            }
        }
    }
    let view = CameraView::new(cam, look, fov, [120, 80], max_d, "golden_hour", None);
    let rgba = render_camera_rgba_cpu_only(&w, &view, &crate::gpu::RenderSettings::cinematic());
    assert_eq!(rgba.len(), 120 * 80 * 4);
}

#[test]
fn test_try_render_all_sheet_modes_return_valid_png_without_panicking() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new_with_auto_mc_jar(&assets, false);
    let floor = w.palette.get_or_insert("stone_bricks");
    let wall = w.palette.get_or_insert("white_concrete");
    let roof = w
        .palette
        .get_or_insert("deepslate_tile_stairs[facing=north,half=bottom]");
    for x in -4..=4 {
        for z in -4..=4 {
            w.set_id(x, 64, z, floor);
            if x.abs() == 4 || z.abs() == 4 {
                for y in 65..=68 {
                    w.set_id(x, y, z, wall);
                }
            }
            w.set_id(x, 69, z, roof);
        }
    }
    let bounds = [-4, 64, -4, 4, 69, 4];

    let (turn_png, turn_meta) = try_render_turnaround_png(&w, bounds, 45.0, 320, 240, "day", None)
        .expect("turnaround must succeed");
    assert!(turn_png.starts_with(b"\x89PNG"));
    assert!(image::load_from_memory(&turn_png).is_ok());
    assert!(turn_meta.is_object());

    let (ms_png, ms_meta) = try_render_multiscale_png(&w, bounds, 45.0, 320, 240, "day", "vanilla")
        .expect("multiscale must succeed");
    assert!(ms_png.starts_with(b"\x89PNG"));
    assert!(image::load_from_memory(&ms_png).is_ok());
    assert!(ms_meta.is_object());

    let (cu_png, cu_meta) = try_render_closeups_png(&w, bounds, 320, 240, "day", true, true)
        .expect("closeups must succeed");
    assert!(cu_png.starts_with(b"\x89PNG"));
    assert!(image::load_from_memory(&cu_png).is_ok());
    assert!(cu_meta.is_object());

    let ortho_opts = OrthoElevationOpts {
        front_axis: "+z",
        width: 320,
        height: 240,
        time_of_day: "day",
        overlay_grid: true,
        overlay_axes: true,
    };
    let (ortho_png, ortho_meta) = try_render_ortho_elevations_png(&w, bounds, &ortho_opts)
        .expect("ortho elevations must succeed");
    assert!(ortho_png.starts_with(b"\x89PNG"));
    assert!(image::load_from_memory(&ortho_png).is_ok());
    assert!(ortho_meta.is_object());
}

#[test]
fn test_try_render_empty_world_and_degenerate_bounds_clamps_safely() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let empty = World::new_with_auto_mc_jar(&assets, false);

    // Extreme tiny viewport [1, 1] and tiny max_dist must clamp gracefully to >=160x120 without panicking
    let view = CameraView::new(
        [8.0, 70.0, 8.0],
        [0.0, 64.0, 0.0],
        50.0,
        [1, 1],
        1.0,
        "night",
        None,
    );
    let out = try_render_camera_png_with_meta(
        &empty,
        &view,
        &crate::gpu::RenderSettings::vanilla(),
        None,
    )
    .expect("empty world render must succeed");
    let decoded = image::load_from_memory(&out.bytes).expect("valid empty-world PNG");
    assert_eq!(decoded.width(), 160);
    assert_eq!(decoded.height(), 120);

    // Inverted bounds and zero-span point bounds must normalize cleanly without divide-by-zero or panic
    let (inv_png, _) = try_render_turnaround_png(
        &empty,
        [10, 72, 10, -5, 64, -5],
        45.0,
        200,
        160,
        "day",
        None,
    )
    .expect("inverted bounds turnaround must succeed");
    assert!(inv_png.starts_with(b"\x89PNG"));

    let ortho_opts = OrthoElevationOpts {
        front_axis: "-x",
        width: 200,
        height: 160,
        time_of_day: "sunset",
        overlay_grid: false,
        overlay_axes: false,
    };
    let (pt_png, _) = try_render_ortho_elevations_png(&empty, [0, 64, 0, 0, 64, 0], &ortho_opts)
        .expect("zero-span ortho elevations must succeed");
    assert!(pt_png.starts_with(b"\x89PNG"));
}

#[test]
fn test_encode_rgba_image_png_and_depth_grid_hit_accuracy() {
    let img = ImageBuffer::from_pixel(4, 3, Rgba([12, 34, 56, 255]));
    let png = encode_rgba_image_png(&img, "unit_test").expect("PNG encode must succeed");
    let decoded = image::load_from_memory(&png)
        .expect("PNG must decode")
        .to_rgba8();
    assert_eq!(decoded.dimensions(), (4, 3));
    assert_eq!(decoded.get_pixel(2, 1).0, [12, 34, 56, 255]);

    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new_with_auto_mc_jar(&assets, false);
    let gold_id = w.palette.get_or_insert("minecraft:gold_block");
    w.set_id(0, 64, 0, gold_id);

    let view = CameraView::new(
        [0.5, 64.5, 5.5],
        [0.5, 64.5, 0.5],
        50.0,
        [17, 17],
        32.0,
        "day",
        None,
    );
    let grid = sample_camera_depth_grid(&w, &view);
    assert_eq!(grid.len(), 17 * 17);
    assert_eq!(grid[0], None, "Top-left sky corner ray must miss");
    let center_hit = grid[8 * 17 + 8].expect("Center ray must hit the target block");
    assert_eq!(center_hit.0, [0, 64, 0]);
    assert_eq!(center_hit.1, gold_id);
}

#[test]
fn test_try_render_camera_with_display_entity_overlay() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new_with_auto_mc_jar(&assets, false);
    let stone = w.palette.get_or_insert("stone_bricks");
    for x in -3..=3 {
        for y in 63..=68 {
            w.set_id(x, y, -2, stone);
        }
    }
    let view = CameraView::new(
        [0.5, 65.5, 5.5],
        [0.5, 65.5, 0.0],
        50.0,
        [160, 120],
        48.0,
        "day",
        None,
    );
    let base =
        try_render_camera_png_with_meta(&w, &view, &crate::gpu::RenderSettings::vanilla(), None)
            .expect("base render must succeed");

    w.push_display_entity(crate::world::DisplayEntity {
        id: "de-box".into(),
        kind: "block_display".into(),
        pos: [0.5, 65.5, 1.0],
        scale: [1.0, 1.0, 1.0],
        yaw: 20.0,
        pitch: 0.0,
        roll: 0.0,
        translation: [-0.5, -0.5, -0.5],
        block_spec: "minecraft:gold_block".into(),
        item_id: String::new(),
        text: String::new(),
        text_color: "white".into(),
        bold: false,
        background: 0x40000000,
        billboard: "fixed".into(),
        bright: true,
        view_range: 2.0,
        glow_color: None,
        tag: "test".into(),
    });
    w.push_display_entity(crate::world::DisplayEntity {
        id: "de-txt".into(),
        kind: "text_display".into(),
        pos: [0.5, 67.0, 1.0],
        scale: [1.0, 1.0, 1.0],
        yaw: 0.0,
        pitch: 0.0,
        roll: 0.0,
        translation: [0.0, 0.0, 0.0],
        block_spec: String::new(),
        item_id: String::new(),
        text: "TEST".into(),
        text_color: "yellow".into(),
        bold: true,
        background: 0x40000000,
        billboard: "center".into(),
        bright: true,
        view_range: 2.0,
        glow_color: None,
        tag: "test".into(),
    });

    let with_de =
        try_render_camera_png_with_meta(&w, &view, &crate::gpu::RenderSettings::vanilla(), None)
            .expect("display entity overlay render must succeed");
    assert!(with_de.bytes.starts_with(b"\x89PNG"));
    assert!(image::load_from_memory(&with_de.bytes).is_ok());
    assert_ne!(
        base.bytes, with_de.bytes,
        "Visible display entities must alter the rendered frame"
    );
}
