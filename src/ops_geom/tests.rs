use super::*;
use crate::palette::{BlockShape, build_sub_boxes};
use crate::raycast::render_camera_png;
use crate::world::World;
use std::path::Path;

#[test]
fn test_micro_architecture_audit_and_cutaway_camera() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new(&assets);

    // 1. Verify all new vanilla sub-voxel micro-shapes + unlit campfire non-emissive!
    let checks = [
        ("iron_chain[axis=x]", BlockShape::ChainRod { axis: 1 }),
        ("iron_chain[axis=z]", BlockShape::ChainRod { axis: 2 }),
        ("end_rod[facing=east]", BlockShape::EndRod { axis: 1 }),
        ("campfire[lit=false]", BlockShape::Campfire),
        ("flower_pot", BlockShape::FlowerPot { potted: false }),
        ("potted_poppy", BlockShape::FlowerPot { potted: true }),
        ("anvil[facing=north]", BlockShape::Anvil { facing: 0 }),
        (
            "grindstone[facing=east]",
            BlockShape::Grindstone { facing: 3, face: 0 },
        ),
        ("hopper", BlockShape::Hopper),
        ("chest", BlockShape::ChestLike),
        ("lectern[facing=south]", BlockShape::Lectern { facing: 1 }),
        ("cauldron", BlockShape::Cauldron),
        ("bell", BlockShape::Bell),
        (
            "wall_torch[facing=north]",
            BlockShape::WallTorch { facing: 0 },
        ),
        (
            "oak_hanging_sign[facing=west]",
            BlockShape::HangingSign { facing: 2 },
        ),
    ];
    for (spec, expected) in checks {
        let id = w.palette.get_or_insert(spec);
        let vis = w.palette.vis(id);
        assert_eq!(vis.shape, expected, "Shape mismatch for {}", spec);
        let (_, nb) = build_sub_boxes(vis.shape, false, false, false, false);
        assert!(nb >= 1, "Empty sub-boxes for {}", spec);
        if spec == "campfire[lit=false]" {
            assert!(!vis.emissive, "Extinguished campfire must not glow!");
        }
    }

    // 2. Build a small test room (gold floor at y=64, red_wool roof at y=68) + intentional micro-defects!
    let gold = w.palette.get_or_insert("gold_block");
    let roof = w.palette.get_or_insert("red_wool");
    let stone = w.palette.get_or_insert("stone_bricks");
    for x in 0..=8 {
        for z in 0..=8 {
            w.set_id(x, 64, z, gold);
            w.set_id(x, 68, z, roof);
        }
    }
    // Intentional defects for audit_micro:
    // (a) Incomplete lower door missing half=upper + blocked on front & back!
    let d_lo = w.palette.get_or_insert("oak_door[facing=north,half=lower]");
    w.set_id(2, 65, 2, d_lo);
    w.set_id(2, 65, 1, stone);
    w.set_id(2, 65, 3, stone);
    // (b) Single incomplete bed block
    let bed = w.palette.get_or_insert("red_bed[facing=north,part=foot]");
    w.set_id(5, 65, 5, bed);
    // (c) Floating standing lantern & floating flower_pot & unsupported wall_sign
    let lan = w.palette.get_or_insert("lantern[hanging=false]");
    let pot = w.palette.get_or_insert("potted_poppy");
    let wsign = w.palette.get_or_insert("oak_wall_sign[facing=north]");
    w.set_id(4, 66, 4, lan);
    w.set_id(6, 66, 4, pot);
    w.set_id(6, 66, 6, wsign);
    // (d) Reversed/floating open trapdoor (solid block in front, air behind)
    let td = w
        .palette
        .get_or_insert("spruce_trapdoor[facing=north,open=true]");
    w.set_id(3, 66, 6, td);
    w.set_id(3, 66, 5, stone); // in front (-Z), while behind (+Z) is air!
    // (e) Unjoined perpendicular stair corner
    let st_n = w
        .palette
        .get_or_insert("oak_stairs[facing=north,half=bottom]");
    let st_e = w
        .palette
        .get_or_insert("oak_stairs[facing=east,half=bottom]");
    w.set_id(7, 65, 2, st_n);
    w.set_id(7, 65, 1, st_e);

    let args = serde_json::json!({
        "mode": "audit_micro",
        "bounds": [0, 64, 0, 8, 68, 8]
    });
    let (rep, _) = op_inspect_region(&mut w, &args).unwrap();
    assert_eq!(rep["mode"], "audit_micro");
    assert!(
        !rep["incomplete_doors"].as_array().unwrap().is_empty(),
        "Expected incomplete_doors: {}",
        rep
    );
    assert!(
        !rep["blocked_doorways"].as_array().unwrap().is_empty(),
        "Expected blocked_doorways: {}",
        rep
    );
    assert!(
        !rep["incomplete_beds"].as_array().unwrap().is_empty(),
        "Expected incomplete_beds: {}",
        rep
    );
    assert!(
        rep["unsupported_decor"].as_array().unwrap().len() >= 3,
        "Expected >=3 unsupported_decor: {}",
        rep
    );
    assert!(
        !rep["floating_open_trapdoors"]
            .as_array()
            .unwrap()
            .is_empty(),
        "Expected floating_open_trapdoors: {}",
        rep
    );
    assert!(
        !rep["unjoined_stair_corners"].as_array().unwrap().is_empty(),
        "Expected unjoined_stair_corners: {}",
        rep
    );
    assert!(rep["sub_voxel_ratio_pct"].as_f64().unwrap() > 0.0);

    // 3. Verify GPU WGSL shader compiles cleanly + clip_y cutaway visibly exposes gold floor under red roof!
    let _ = crate::gpu::init_gpu(&assets, true);
    let png_full = render_camera_png(
        &w,
        &crate::raycast::CameraView::new(
            [4.5, 76.0, 4.6],
            [4.5, 64.5, 4.5],
            50.0,
            [160, 120],
            128.0,
            "day",
            None,
        ),
    );
    let png_cut = render_camera_png(
        &w,
        &crate::raycast::CameraView::new(
            [4.5, 76.0, 4.6],
            [4.5, 64.5, 4.5],
            50.0,
            [160, 120],
            128.0,
            "day",
            Some(66),
        ),
    );
    assert!(png_full.starts_with(b"\x89PNG") && png_cut.starts_with(b"\x89PNG"));
    assert_ne!(
        png_full, png_cut,
        "Cutaway clip_y should visibly remove the roof at y=68!"
    );
    let img_full = image::load_from_memory(&png_full).unwrap().to_rgba8();
    let img_cut = image::load_from_memory(&png_cut).unwrap().to_rgba8();
    let pf = img_full.get_pixel(80, 60);
    let pc = img_cut.get_pixel(80, 60);
    // Full view sees red_wool roof (R >> G); cutaway view sees gold_block floor (both R & G high!)
    assert!(
        pf[0] > pf[1] + 25,
        "Expected red roof in full view, got {:?}",
        pf
    );
    assert!(
        pc[1] > pf[1] + 25,
        "Expected bright gold interior floor in clip_y cutaway, got {:?} vs {:?}",
        pc,
        pf
    );
}

#[test]
fn test_micro_upgrades_12345() {
    use crate::ops::op_set_blocks;
    use crate::palette::camera_tint_code;
    use crate::raycast::{render_camera_png, render_turnaround_png};

    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new(&assets);
    let _ = crate::gpu::init_gpu(&assets, true);

    // --- #1: 2D Layered ASCII Blueprint Matrix in op_set_blocks ---
    let keep_id = w.palette.get_or_insert("diamond_block");
    w.set_id(10, 65, 21, keep_id); // Must be untouched by '.' skip!
    let set_args = serde_json::json!({
        "origin": [10, 64, 20],
        "legend": {
            "S": "stone_bricks",
            "G": "grass_block",
            "L": "lantern[hanging=false]",
            "W": "oak_planks"
        },
        "layers": [
            ["S S S", "S G S", "S S S"],
            {"dy": 1, "rows": ["S . S", ". L .", "S _ S"]},
            {"y": 67, "rows": ["W W W"]}
        ],
        "blocks": [
            {"x": 10, "y": 64, "z": 20, "block": "gold_block"}
        ]
    });
    let dirty = op_set_blocks(&mut w, &set_args);
    assert!(!dirty.is_empty());
    assert_eq!(w.palette.vis(w.get_id(10, 64, 20)).base_name, "gold_block");
    assert_eq!(w.palette.vis(w.get_id(11, 64, 21)).base_name, "grass_block");
    assert_eq!(w.palette.vis(w.get_id(11, 65, 21)).base_name, "lantern");
    assert_eq!(
        w.get_id(11, 65, 22),
        0,
        "'_' must explicitly carve minecraft:air"
    );
    assert_eq!(
        w.palette.vis(w.get_id(10, 65, 21)).base_name,
        "diamond_block",
        "'.' must skip existing blocks"
    );
    assert_eq!(w.palette.vis(w.get_id(12, 67, 20)).base_name, "oak_planks");

    // --- #4: Directional Y-Gradient in op_replace_blocks ---
    let stone = w.palette.get_or_insert("stone");
    for y in 64..=69 {
        for x in 30..=32 {
            w.set_id(x, y, 30, stone);
        }
        w.set_id(34, y, 30, stone);
    }
    let grad_args = serde_json::json!({
        "bounds": [30, 64, 30, 32, 69, 30],
        "from": ["stone"],
        "to_palette": ["mossy_cobblestone", "cobblestone", "stone_bricks"],
        "y_gradient": true,
        "gradient_jitter": 0.0
    });
    let (grad_rep, _) = op_replace_blocks(&mut w, &grad_args).unwrap();
    assert_eq!(grad_rep["replaced_blocks"].as_u64().unwrap(), 18);
    assert_eq!(
        w.palette.vis(w.get_id(31, 64, 30)).base_name,
        "mossy_cobblestone"
    );
    assert_eq!(w.palette.vis(w.get_id(31, 66, 30)).base_name, "cobblestone");
    assert_eq!(
        w.palette.vis(w.get_id(31, 69, 30)).base_name,
        "stone_bricks"
    );

    let inv_args = serde_json::json!({
        "bounds": [34, 64, 30, 34, 69, 30],
        "from": ["stone"],
        "to_palette": ["mossy_cobblestone", "cobblestone", "stone_bricks"],
        "y_gradient": true,
        "gradient_invert": true,
        "gradient_jitter": 0.0
    });
    op_replace_blocks(&mut w, &inv_args).unwrap();
    assert_eq!(
        w.palette.vis(w.get_id(34, 64, 30)).base_name,
        "stone_bricks"
    );
    assert_eq!(
        w.palette.vis(w.get_id(34, 69, 30)).base_name,
        "mossy_cobblestone"
    );

    // --- #3a: Biome Grass Tinting in Camera ---
    assert_eq!(camera_tint_code("grass_block"), 1);
    assert_eq!(camera_tint_code("short_grass"), 2);
    assert_eq!(camera_tint_code("oak_leaves"), 3);
    assert_eq!(camera_tint_code("spruce_leaves"), 4);
    assert_eq!(camera_tint_code("birch_leaves"), 5);
    let grass = w.palette.get_or_insert("grass_block");
    for x in 50..=52 {
        for z in 50..=52 {
            w.set_id(x, 64, z, grass);
        }
    }
    let png_grass = render_camera_png(
        &w,
        &crate::raycast::CameraView::new(
            [51.5, 69.0, 51.6],
            [51.5, 64.5, 51.5],
            45.0,
            [160, 120],
            128.0,
            "day",
            None,
        ),
    );
    let img_grass = image::load_from_memory(&png_grass).unwrap().to_rgba8();
    let pg = img_grass.get_pixel(img_grass.width() / 2, img_grass.height() / 2);
    assert!(
        pg[1] > pg[0] + 15 && pg[1] > pg[2] + 15,
        "Expected biome-tinted green grass_block top, got {:?}",
        pg
    );

    // --- #3b: Smooth Voxel Corner AO (walls on -X/-Z so sunlight from +X,+Y,+Z casts zero shadow!) ---
    let white = w.palette.get_or_insert("white_concrete");
    for x in 70..=78 {
        for z in 70..=78 {
            w.set_id(x, 64, z, white);
        }
    }
    for y in 65..=68 {
        for k in 70..=78 {
            w.set_id(70, y, k, white);
            w.set_id(k, y, 70, white);
        }
    }
    let png_ao_corner = render_camera_png(
        &w,
        &crate::raycast::CameraView::new(
            [71.12, 68.5, 71.15],
            [71.12, 65.0, 71.12],
            25.0,
            [160, 120],
            128.0,
            "day",
            None,
        ),
    );
    let png_ao_open = render_camera_png(
        &w,
        &crate::raycast::CameraView::new(
            [75.5, 68.5, 75.53],
            [75.5, 65.0, 75.5],
            25.0,
            [160, 120],
            128.0,
            "day",
            None,
        ),
    );
    let img_ao_c = image::load_from_memory(&png_ao_corner).unwrap().to_rgba8();
    let img_ao_o = image::load_from_memory(&png_ao_open).unwrap().to_rgba8();
    let p_corner = img_ao_c
        .get_pixel(img_ao_c.width() / 2, img_ao_c.height() / 2)
        .0;
    let p_open = img_ao_o
        .get_pixel(img_ao_o.width() / 2, img_ao_o.height() / 2)
        .0;
    let lum_corner = p_corner[0] as i32 + p_corner[1] as i32 + p_corner[2] as i32;
    let lum_open = p_open[0] as i32 + p_open[1] as i32 + p_open[2] as i32;
    assert!(
        lum_open > lum_corner + 30,
        "Expected Voxel Corner AO to darken concave corner ({:?}, lum={}) vs open floor ({:?}, lum={})",
        p_corner,
        lum_corner,
        p_open,
        lum_open
    );

    // --- #3c: Local Warm Point-Light Illumination at Night ---
    let sbrick = w.palette.get_or_insert("stone_bricks");
    for x in 90..=94 {
        for z in 90..=94 {
            w.set_id(x, 64, z, sbrick);
        }
    }
    let png_dark = render_camera_png(
        &w,
        &crate::raycast::CameraView::new(
            [92.5, 69.0, 92.6],
            [92.5, 65.0, 92.5],
            35.0,
            [160, 120],
            128.0,
            "night",
            None,
        ),
    );
    let img_dark = image::load_from_memory(&png_dark).unwrap().to_rgba8();
    let p_dark = img_dark
        .get_pixel(img_dark.width() / 2, img_dark.height() / 2)
        .0;

    let lantern = w.palette.get_or_insert("lantern[hanging=false]");
    w.set_id(92, 65, 91, lantern);
    let png_lit = render_camera_png(
        &w,
        &crate::raycast::CameraView::new(
            [92.5, 69.0, 92.6],
            [92.5, 65.0, 92.5],
            35.0,
            [160, 120],
            128.0,
            "night",
            None,
        ),
    );
    let img_lit = image::load_from_memory(&png_lit).unwrap().to_rgba8();
    let p_lit = img_lit
        .get_pixel(img_lit.width() / 2, img_lit.height() / 2)
        .0;
    assert!(
        p_lit[0] > p_dark[0] + 15 && p_lit[0] > p_lit[2] + 8,
        "Expected warm lantern glow at night to brighten/warm stone floor: dark={:?}, lit={:?}",
        p_dark,
        p_lit
    );

    // --- #2: One-Shot 2x2 Turnaround Contact Sheet ---
    let (sheet_png, sheet_meta) =
        render_turnaround_png(&w, [10, 64, 20, 12, 67, 22], 46.0, 480, 320, "sunset", None);
    assert!(sheet_png.starts_with(b"\x89PNG"));
    let sheet_img = image::load_from_memory(&sheet_png).unwrap().to_rgba8();
    assert_eq!(sheet_img.width(), 480);
    assert_eq!(sheet_img.height(), 320);
    assert_eq!(sheet_meta["preset"], "turnaround");
    assert_eq!(sheet_meta["quadrants"].as_object().unwrap().len(), 4);
    assert!(sheet_meta["clip_y"].as_i64().is_some());
}
