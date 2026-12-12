use super::bake::*;
use super::resolve::*;
use super::*;
use crate::mesher::mesh_chunk_binary;
use crate::mods::ModRegistry;
use crate::raycast::render_camera_png;
use crate::world::World;
use image::codecs::png::PngEncoder;
use image::{ColorType, ImageEncoder};
use std::io::{Cursor, Write};
use std::path::PathBuf;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

pub(super) fn make_solid_png(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    for px in buf.as_chunks_mut::<4>().0 {
        px.copy_from_slice(&rgba);
    }
    let mut out = Vec::new();
    PngEncoder::new(&mut out)
        .write_image(&buf, w, h, ColorType::Rgba8.into())
        .unwrap();
    out
}

/// 64x64 4-quadrant high-res UV sprite sheet:
/// TL (u 0..8, v 0..8) = RED, TR (8..16, 0..8) = GREEN, BL (0..8, 8..16) = BLUE, BR (8..16, 8..16) = YELLOW
pub(super) fn make_64x64_quadrant_sheet() -> Vec<u8> {
    let mut buf = vec![0u8; 64 * 64 * 4];
    for y in 0..64usize {
        for x in 0..64usize {
            let c = match (x >= 32, y >= 32) {
                (false, false) => [230, 40, 40, 255], // TL: red
                (true, false) => [40, 220, 40, 255],  // TR: green
                (false, true) => [40, 80, 240, 255],  // BL: blue
                (true, true) => [240, 220, 40, 255],  // BR: yellow
            };
            let off = (y * 64 + x) * 4;
            buf[off..off + 4].copy_from_slice(&c);
        }
    }
    let mut out = Vec::new();
    PngEncoder::new(&mut out)
        .write_image(&buf, 64, 64, ColorType::Rgba8.into())
        .unwrap();
    out
}

/// 16x16 cutout frame: 2px gold border (a=255), hollow transparent center (a=0)!
pub(super) fn make_cutout_frame_png() -> Vec<u8> {
    let mut buf = vec![0u8; 16 * 16 * 4];
    for y in 0..16usize {
        for x in 0..16usize {
            let border = !(2..14).contains(&x) || !(2..14).contains(&y);
            let c = if border {
                [235, 195, 50, 255]
            } else {
                [0, 0, 0, 0]
            };
            let off = (y * 16 + x) * 4;
            buf[off..off + 4].copy_from_slice(&c);
        }
    }
    let mut out = Vec::new();
    PngEncoder::new(&mut out)
        .write_image(&buf, 16, 16, ColorType::Rgba8.into())
        .unwrap();
    out
}

#[test]
fn test_tier2_mod_3d_models_mesher_gpu_and_cpu_raycast() {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp_mods = std::env::temp_dir().join("ouranix_test_tier2_mod_models");
    let _ = std::fs::remove_dir_all(&tmp_mods);

    let mut reg = ModRegistry::init(assets.clone(), tmp_mods.clone());

    // Build a comprehensive Tier-2 synthetic mod JAR exercising EVERY feature:
    // 1. Multi-box chair using 64x64 UV sprite sheet + sub-UV cropping + facing rotation
    // 2. Sloped 22.5° + 45° pitched roof with overhanging eave (from.x = -6, to.x = 22) + rescale
    // 3. Multipart ornate railing with unconditional post + pipe values + OR/AND clauses
    // 4. Cutout lantern cage (outer cutout box + solid bright-red inner core!)
    // 5. Vanilla parent `minecraft:block/orientable` directional brass furnace!
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zw = ZipWriter::new(&mut cursor);
        let opt = SimpleFileOptions::default();

        zw.start_file("META-INF/neoforge.mods.toml", opt).unwrap();
        zw.write_all(
            b"[[mods]]\nmodId=\"archcraft\"\ndisplayName=\"ArchCraft 3D\"\nversion=\"2.0.0\"\n",
        )
        .unwrap();

        // Textures (including custom subfolder `textures/furniture/sheet.png`!)
        zw.start_file("assets/archcraft/textures/furniture/sheet.png", opt)
            .unwrap();
        zw.write_all(&make_64x64_quadrant_sheet()).unwrap();
        zw.start_file("assets/archcraft/textures/block/cutout_cage.png", opt)
            .unwrap();
        zw.write_all(&make_cutout_frame_png()).unwrap();
        zw.start_file("assets/archcraft/textures/block/ruby_core.png", opt)
            .unwrap();
        zw.write_all(&make_solid_png(16, 16, [235, 30, 30, 255]))
            .unwrap();
        zw.start_file("assets/archcraft/textures/block/furnace_front.png", opt)
            .unwrap();
        zw.write_all(&make_solid_png(16, 16, [30, 110, 245, 255]))
            .unwrap();
        zw.start_file("assets/archcraft/textures/block/furnace_side.png", opt)
            .unwrap();
        zw.write_all(&make_solid_png(16, 16, [150, 150, 150, 255]))
            .unwrap();
        zw.start_file("assets/archcraft/textures/block/roof_tile.png", opt)
            .unwrap();
        zw.write_all(&make_solid_png(16, 16, [175, 72, 48, 255]))
            .unwrap();

        // 1. Multi-box chair with 64x64 UV sheet sub-rects
        zw.start_file("assets/archcraft/blockstates/royal_chair.json", opt)
            .unwrap();
        zw.write_all(
            br#"{
            "variants": {
                "facing=north": {"model": "archcraft:block/royal_chair"},
                "facing=east":  {"model": "archcraft:block/royal_chair", "y": 90},
                "facing=south": {"model": "archcraft:block/royal_chair", "y": 180},
                "facing=west":  {"model": "archcraft:block/royal_chair", "y": 270}
            }
        }"#,
        )
        .unwrap();
        zw.start_file("assets/archcraft/models/block/royal_chair.json", opt)
            .unwrap();
        zw.write_all(br##"{
            "textures": {"atlas": "archcraft:furniture/sheet"},
            "elements": [
                {
                    "from": [2, 6, 2], "to": [14, 9, 14],
                    "faces": {
                        "up":    {"texture": "#atlas", "uv": [0, 0, 8, 8]},
                        "down":  {"texture": "#atlas", "uv": [8, 8, 16, 16]},
                        "north": {"texture": "#atlas", "uv": [8, 0, 16, 8]},
                        "south": {"texture": "#atlas", "uv": [0, 8, 8, 16]},
                        "east":  {"texture": "#atlas", "uv": [8, 0, 16, 8], "rotation": 90},
                        "west":  {"texture": "#atlas", "uv": [8, 0, 16, 8], "rotation": 270}
                    }
                },
                {
                    "from": [2, 9, 12], "to": [14, 16, 14],
                    "rotation": {"origin": [8, 9, 13], "axis": "x", "angle": -22.5, "rescale": false},
                    "faces": {
                        "north": {"texture": "#atlas", "uv": [0, 0, 8, 8]},
                        "south": {"texture": "#atlas", "uv": [8, 8, 16, 16]},
                        "up":    {"texture": "#atlas", "uv": [0, 0, 8, 8]},
                        "east":  {"texture": "#atlas", "uv": [8, 0, 16, 8]},
                        "west":  {"texture": "#atlas", "uv": [8, 0, 16, 8]}
                    }
                }
            ]
        }"##).unwrap();

        // 2. Sloped pitched roof with overhang (-6..22) and 45° rescaled ridge
        zw.start_file("assets/archcraft/blockstates/pitched_roof.json", opt)
            .unwrap();
        zw.write_all(
            br##"{
            "variants": {
                "facing=north": {"model": "archcraft:block/pitched_roof"},
                "facing=east":  {"model": "archcraft:block/pitched_roof", "y": 90}
            }
        }"##,
        )
        .unwrap();
        zw.start_file("assets/archcraft/models/block/pitched_roof.json", opt)
            .unwrap();
        zw.write_all(
            br##"{
            "textures": {"tile": "archcraft:block/roof_tile"},
            "elements": [
                {
                    "from": [-6, 8, 0], "to": [22, 12, 16],
                    "rotation": {"origin": [8, 8, 8], "axis": "x", "angle": 45, "rescale": true},
                    "faces": {
                        "up": {"texture": "#tile"}, "down": {"texture": "#tile"},
                        "north": {"texture": "#tile"}, "south": {"texture": "#tile"},
                        "east": {"texture": "#tile"}, "west": {"texture": "#tile"}
                    }
                }
            ]
        }"##,
        )
        .unwrap();

        // 3. Multipart ornate railing
        zw.start_file("assets/archcraft/blockstates/ornate_rail.json", opt)
            .unwrap();
        zw.write_all(br##"{
            "multipart": [
                {"apply": {"model": "archcraft:block/rail_post"}},
                {"when": {"north": "true"}, "apply": {"model": "archcraft:block/rail_arm"}},
                {"when": {"OR": [{"east": "low|tall"}, {"south": "true"}]}, "apply": {"model": "archcraft:block/rail_arm", "y": 90}}
            ]
        }"##).unwrap();
        zw.start_file("assets/archcraft/models/block/rail_post.json", opt)
            .unwrap();
        zw.write_all(br##"{
            "textures": {"t": "archcraft:block/furnace_side"},
            "elements": [{"from": [6, 0, 6], "to": [10, 16, 10], "faces": {"up":{"texture":"#t"},"down":{"texture":"#t"},"north":{"texture":"#t"},"south":{"texture":"#t"},"east":{"texture":"#t"},"west":{"texture":"#t"}}}]
        }"##).unwrap();
        zw.start_file("assets/archcraft/models/block/rail_arm.json", opt)
            .unwrap();
        zw.write_all(br##"{
            "textures": {"t": "archcraft:block/roof_tile"},
            "elements": [{"from": [7, 10, 0], "to": [9, 13, 8], "faces": {"up":{"texture":"#t"},"down":{"texture":"#t"},"north":{"texture":"#t"},"south":{"texture":"#t"},"east":{"texture":"#t"},"west":{"texture":"#t"}}}]
        }"##).unwrap();

        // 4. Cutout lantern cage wrapping a solid bright-red core!
        zw.start_file("assets/archcraft/blockstates/ruby_cage.json", opt)
            .unwrap();
        zw.write_all(br##"{"variants": {"": {"model": "archcraft:block/ruby_cage"}}}"##)
            .unwrap();
        zw.start_file("assets/archcraft/models/block/ruby_cage.json", opt)
            .unwrap();
        zw.write_all(
            br##"{
            "textures": {
                "cage": "archcraft:block/cutout_cage",
                "core": "archcraft:block/ruby_core"
            },
            "elements": [
                {
                    "from": [0, 0, 0], "to": [16, 16, 16],
                    "faces": {
                        "up":{"texture":"#cage"},"down":{"texture":"#cage"},
                        "north":{"texture":"#cage"},"south":{"texture":"#cage"},
                        "east":{"texture":"#cage"},"west":{"texture":"#cage"}
                    }
                },
                {
                    "from": [4, 4, 4], "to": [12, 12, 12],
                    "faces": {
                        "up":{"texture":"#core"},"down":{"texture":"#core"},
                        "north":{"texture":"#core"},"south":{"texture":"#core"},
                        "east":{"texture":"#core"},"west":{"texture":"#core"}
                    }
                }
            ]
        }"##,
        )
        .unwrap();

        // 5. Vanilla `minecraft:block/orientable` directional brass furnace!
        zw.start_file("assets/archcraft/blockstates/brass_furnace.json", opt)
            .unwrap();
        zw.write_all(
            br#"{
            "variants": {
                "facing=north": {"model": "archcraft:block/brass_furnace"},
                "facing=east":  {"model": "archcraft:block/brass_furnace", "y": 90},
                "facing=south": {"model": "archcraft:block/brass_furnace", "y": 180},
                "facing=west":  {"model": "archcraft:block/brass_furnace", "y": 270}
            }
        }"#,
        )
        .unwrap();
        zw.start_file("assets/archcraft/models/block/brass_furnace.json", opt)
            .unwrap();
        zw.write_all(
            br#"{
            "parent": "minecraft:block/orientable",
            "textures": {
                "front": "archcraft:block/furnace_front",
                "side":  "archcraft:block/furnace_side",
                "top":   "archcraft:block/furnace_side"
            }
        }"#,
        )
        .unwrap();

        zw.finish().unwrap();
    }

    let rep = reg
        .import_jar_bytes(&cursor.into_inner(), "archcraft-2.0.0.jar")
        .unwrap();
    assert_eq!(rep.blocks_added, 5);
    assert_eq!(
        rep.custom_3d_models, 5,
        "All 5 custom/orientable blocks should compile 3D models!"
    );
    // 6 base PNGs + 4 cropped quadrants from 64x64 UV sheet = >= 10 tiles added!
    assert!(
        rep.textures_added >= 10,
        "Expected >=10 tiles (6 base + 4 hi-res cropped quadrants), got {}",
        rep.textures_added
    );

    let mut world = World::new(&assets);
    world.palette.sync_from_mods(&reg);

    // Verify multipart box counts for default vs connected states
    let rail_solo_id = world
        .palette
        .get_or_insert("archcraft:ornate_rail[north=false,east=none,south=false]");
    let rail_conn_id = world
        .palette
        .get_or_insert("archcraft:ornate_rail[north=true,east=tall,south=false]");
    assert_eq!(
        world
            .palette
            .vis(rail_solo_id)
            .baked_model
            .as_ref()
            .unwrap()
            .boxes
            .len(),
        1
    );
    assert_eq!(
        world
            .palette
            .vis(rail_conn_id)
            .baked_model
            .as_ref()
            .unwrap()
            .boxes
            .len(),
        3
    );

    // Verify cutout cage is NOT marked semi-transparent (renders crisp cutout opaque!) and has 2 boxes
    let cage_id = world.palette.get_or_insert("archcraft:ruby_cage");
    assert!(!world.palette.vis(cage_id).transparent);
    assert_eq!(
        world
            .palette
            .vis(cage_id)
            .baked_model
            .as_ref()
            .unwrap()
            .boxes
            .len(),
        2
    );

    // Verify overhanging pitched roof at lx=0 meshes cleanly into OCH2 with valid coordinates (< 64 for x < 0!)
    let roof_id = world
        .palette
        .get_or_insert("archcraft:pitched_roof[facing=north]");
    let chair_id = world
        .palette
        .get_or_insert("archcraft:royal_chair[facing=east]");
    let furn_id = world
        .palette
        .get_or_insert("archcraft:brass_furnace[facing=east]");
    world.set_id(0, 64, 0, roof_id);
    world.set_id(4, 64, 0, chair_id);
    world.set_id(8, 64, 0, cage_id);
    world.set_id(12, 64, 0, furn_id);
    let mesh = mesh_chunk_binary(&world, 0, 0);
    assert_eq!(&mesh[0..4], b"OCH2");
    let op_verts = u32::from_le_bytes([mesh[16], mesh[17], mesh[18], mesh[19]]);
    assert!(
        op_verts >= 100,
        "Expected rich custom 3D mesh vertices, got {}",
        op_verts
    );
    // Verify overhanging vertex has x_q < 64 (i.e. x < 0.0 relative to chunk origin!)
    let mut found_overhang = false;
    let mut found_hi_uv = false;
    for vi in 0..op_verts as usize {
        let off = 24 + vi * 16;
        let xq = u16::from_le_bytes([mesh[off], mesh[off + 1]]);
        let flags = u16::from_le_bytes([mesh[off + 14], mesh[off + 15]]);
        if xq < 64 {
            found_overhang = true;
        }
        if (flags & 16) != 0 {
            found_hi_uv = true;
        }
    }
    assert!(
        found_overhang,
        "Expected overhanging roof vertex with x_q < 64 in OCH2!"
    );
    assert!(
        found_hi_uv,
        "Expected hi-res UV flag (bit 4) on custom mod model vertices!"
    );

    // Verify cutout pass-through on ruby_cage: camera looking straight at center of (8.5, 64.5, 0.5)
    // MUST see the bright-red inner core through the cutout center hole!
    let _ = crate::gpu::init_gpu(&assets, true);
    crate::gpu::reload_gpu_atlas(&reg.atlas_rgba, reg.grid_cols, reg.tile_px, reg.atlas_px);

    let png_cage = render_camera_png(
        &world,
        &crate::raycast::CameraView::new(
            [8.5, 64.5, -2.5],
            [8.5, 64.5, 0.5],
            50.0,
            [160, 120],
            64.0,
            "day",
            None,
        ),
    );
    let img_cage = image::load_from_memory(&png_cage).unwrap().to_rgba8();
    let cp = img_cage.get_pixel(80, 60);
    assert!(
        cp[0] > cp[1] + 50 && cp[0] > cp[2] + 50,
        "Center of ruby_cage should see RED inner core through cutout hole, got {:?}",
        cp
    );

    // Verify brass_furnace[facing=east]: viewing from +X (East) sees BLUE front, viewing from -Z (North) sees GRAY side!
    let png_east = render_camera_png(
        &world,
        &crate::raycast::CameraView::new(
            [15.0, 64.5, 0.5],
            [12.5, 64.5, 0.5],
            45.0,
            [160, 120],
            64.0,
            "day",
            None,
        ),
    );
    let img_east = image::load_from_memory(&png_east).unwrap().to_rgba8();
    let pe = img_east.get_pixel(80, 60);
    assert!(
        pe[2] > pe[0] + 50,
        "brass_furnace[facing=east] viewed from East MUST show BLUE front, got {:?}",
        pe
    );

    let png_north = render_camera_png(
        &world,
        &crate::raycast::CameraView::new(
            [12.5, 64.5, -2.5],
            [12.5, 64.5, 0.5],
            45.0,
            [160, 120],
            64.0,
            "day",
            None,
        ),
    );
    let img_north = image::load_from_memory(&png_north).unwrap().to_rgba8();
    let pn = img_north.get_pixel(80, 60);
    assert!(
        (pn[0] as i32 - pn[2] as i32).abs() < 30,
        "brass_furnace[facing=east] viewed from North MUST show neutral GRAY side, got {:?}",
        pn
    );

    // Optional visual inspection showcase (ONLY writes when OURANIX_WRITE_MOD3D_PREVIEW is explicitly set!)
    if let Ok(out_path) = std::env::var("OURANIX_WRITE_MOD3D_PREVIEW") {
        let floor_id = world.palette.get_or_insert("minecraft:polished_deepslate");
        for x in -2..=15 {
            for z in -3..=3 {
                world.set_id(x, 63, z, floor_id);
            }
        }
        world.set_id(2, 64, 0, rail_conn_id);
        world.set_id(6, 64, 0, chair_id);
        let png_show = render_camera_png(
            &world,
            &crate::raycast::CameraView::new(
                [14.5, 68.5, -9.5],
                [6.0, 64.4, 0.2],
                42.0,
                [640, 360],
                64.0,
                "day",
                None,
            ),
        );
        let _ = std::fs::write(&out_path, &png_show);
    }

    // Verify clean mod removal clears baked_model!
    assert!(reg.remove_mod("archcraft").unwrap());
    world.palette.sync_from_mods(&reg);
    assert!(world.palette.vis(cage_id).baked_model.is_none());

    let _ = std::fs::remove_dir_all(&tmp_mods);
}

#[test]
fn test_resolve_raw_model_parent_cycle_guard_terminates_cleanly() {
    let mut files = HashMap::new();
    files.insert(
        "testmod:block/cycle_a".to_string(),
        serde_json::json!({
            "parent": "testmod:block/cycle_b",
            "textures": { "all": "testmod:block/stone_a" }
        }),
    );
    files.insert(
        "testmod:block/cycle_b".to_string(),
        serde_json::json!({
            "parent": "testmod:block/cycle_a",
            "textures": { "side": "#all" },
            "elements": [
                {
                    "from": [0, 0, 0],
                    "to": [16, 16, 16],
                    "faces": {
                        "up": { "texture": "#side" }
                    }
                }
            ]
        }),
    );
    // Must terminate cleanly without infinite recursion or stack overflow
    let resolved = resolve_raw_model("testmod", "block/cycle_a", &files);
    assert!(resolved.is_some());
    let rm = resolved.unwrap();
    assert_eq!(rm.elements.len(), 1);
}

#[test]
fn test_resolve_raw_model_rejects_opaque_custom_loader_without_elements() {
    let mut files = HashMap::new();
    files.insert(
        "testmod:block/custom_bin".to_string(),
        serde_json::json!({
            "loader": "some_mod:bbmodel_loader"
        }),
    );
    assert!(resolve_raw_model("testmod", "block/custom_bin", &files).is_none());
}

#[test]
fn test_map_face_uv_all_four_rotations_and_face_normals() {
    let uv = [0.0f32, 0.0, 1.0, 1.0];
    let p0 = map_face_uv(uv, 0, 0.0, 0.0);
    let p1 = map_face_uv(uv, 1, 0.0, 0.0);
    let p2 = map_face_uv(uv, 2, 0.0, 0.0);
    let p3 = map_face_uv(uv, 3, 0.0, 0.0);
    // Distinct corners across 0/90/180/270 rotations
    assert_ne!(p0, p1);
    assert_ne!(p1, p2);
    assert_ne!(p2, p3);
    assert_eq!(face_name_to_idx("up"), Some(FACE_UP));
    assert_eq!(face_name_to_idx("down"), Some(FACE_DOWN));
    assert_eq!(face_name_to_idx("invalid"), None);
    assert_eq!(face_normal(FACE_UP), [0.0, 1.0, 0.0]);
    assert_eq!(face_normal(FACE_DOWN), [0.0, -1.0, 0.0]);
}

#[test]
fn test_parse_and_eval_multipart_when_and_or_pipe_conditions() {
    let bs = serde_json::json!({
        "multipart": [
            { "apply": { "model": "testmod:block/post" } },
            { "when": { "north": "low|tall" }, "apply": { "model": "testmod:block/arm", "y": 0, "uvlock": true } },
            { "when": { "OR": [ { "east": "true" }, { "west": "true" } ] }, "apply": { "model": "testmod:block/bar", "y": 90 } },
            { "when": { "AND": [ { "waterlogged": "true" }, { "up": "true" } ] }, "apply": { "model": "testmod:block/cap" } }
        ]
    });
    let plan = parse_blockstate_plan(&bs, "testmod").expect("multipart plan");
    let BlockstateRule::Multipart(clauses) = &plan.rule else {
        panic!("expected multipart rule");
    };
    assert_eq!(clauses.len(), 4);

    let mut declared = BTreeMap::new();
    declared.insert(
        "north".to_string(),
        vec!["none".into(), "low".into(), "tall".into()],
    );
    declared.insert("east".to_string(), vec!["false".into(), "true".into()]);
    declared.insert("west".to_string(), vec!["false".into(), "true".into()]);
    declared.insert("up".to_string(), vec!["false".into(), "true".into()]);
    declared.insert(
        "waterlogged".to_string(),
        vec!["false".into(), "true".into()],
    );

    let props1 = parse_spec_props("testmod:fence[north=tall,west=true,waterlogged=true,up=true]");
    assert!(eval_when(&clauses[0].0, &props1, &declared));
    assert!(eval_when(&clauses[1].0, &props1, &declared));
    assert!(eval_when(&clauses[2].0, &props1, &declared));
    assert!(eval_when(&clauses[3].0, &props1, &declared));

    let props2 =
        parse_spec_props("testmod:fence[north=none,east=false,west=false,waterlogged=false]");
    assert!(eval_when(&clauses[0].0, &props2, &declared));
    assert!(!eval_when(&clauses[1].0, &props2, &declared));
    assert!(!eval_when(&clauses[2].0, &props2, &declared));
    assert!(!eval_when(&clauses[3].0, &props2, &declared));
}

#[test]
fn test_parse_blockstate_plan_weighted_variants_and_negative_rotation_norm() {
    let bs = serde_json::json!({
        "variants": {
            "facing=north": [
                { "model": "testmod:block/lantern", "y": -90, "x": 180, "uvlock": true },
                { "model": "testmod:block/lantern_alt", "y": 90 }
            ],
            "facing=south": { "model": "testmod:block/lantern", "y": 180 }
        }
    });
    let plan = parse_blockstate_plan(&bs, "testmod").expect("variants plan");
    let BlockstateRule::Variants(rules) = &plan.rule else {
        panic!("expected variants rule");
    };
    assert_eq!(rules.len(), 2);
    let north = rules
        .iter()
        .find(|(pairs, _)| pairs.iter().any(|(k, v)| k == "facing" && v == "north"))
        .unwrap();
    assert_eq!(north.1.rot_y, 270, "-90 deg must normalize to 270");
    assert_eq!(north.1.rot_x, 180);
    assert!(north.1.uvlock);
}

#[test]
fn test_parse_spec_props_handles_malformed_and_mixed_case() {
    let empty = parse_spec_props("minecraft:stone");
    assert!(empty.is_empty());
    let p = parse_spec_props("MyMod:Carved_Pillar[Facing=EAST, Half = TOP , broken, =val, key=]");
    assert_eq!(p.get("facing").map(String::as_str), Some("east"));
    assert_eq!(p.get("half").map(String::as_str), Some("top"));
    assert_eq!(p.len(), 2);
}

#[test]
fn test_bake_for_spec_uvlock_and_element_rotation_bounds() {
    let mut faces: [Option<CompiledFace>; 6] = [None; 6];
    faces.fill(Some(CompiledFace {
        tile: 42,
        uv: [0.0, 0.0, 1.0, 1.0],
        uv_rot: 0,
        tint: false,
        cullface: 255,
    }));
    let el = CompiledElement {
        from: [0.25, 0.0, 0.25],
        to: [0.75, 0.5, 0.75],
        rot: None,
        faces,
    };
    let cm = CompiledModel {
        elements: vec![el],
        is_uniform_full_cube: false,
    };
    let def = ModBlockModelDef {
        models: vec![cm],
        rule: BlockstateRule::Variants(vec![(
            vec![("facing".to_string(), "east".to_string())],
            ModelRefTransform {
                model_idx: 0,
                rot_x: 0,
                rot_y: 90,
                uvlock: true,
            },
        )]),
        default_box_count: 1,
    };
    let declared = BTreeMap::new();
    let baked = def
        .bake_for_spec("testmod:cap[facing=east]", &declared, false, false, false)
        .expect("must bake non-cube model");
    assert_eq!(baked.boxes.len(), 1);
    assert!(baked.boxes[0].has_rot);
    // uvlock on rot_y=90 counter-rotates UP and DOWN faces differently
    assert_eq!(baked.boxes[0].faces[FACE_UP].uv_rot, 3);
    assert_eq!(baked.boxes[0].faces[FACE_DOWN].uv_rot, 1);
}

#[test]
fn test_check_uniform_full_cube_and_default_uv_ranges() {
    let mut faces: [Option<CompiledFace>; 6] = [None; 6];
    for (f, slot) in faces.iter_mut().enumerate() {
        let uv = default_face_uv(f, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
        for c in uv {
            assert!(
                (0.0..=1.0).contains(&c),
                "default_face_uv out of [0,1]: {:?}",
                uv
            );
        }
        *slot = Some(CompiledFace {
            tile: 7,
            uv,
            uv_rot: 0,
            tint: false,
            cullface: f as u8,
        });
    }
    let full = CompiledElement {
        from: [0.0, 0.0, 0.0],
        to: [1.0, 1.0, 1.0],
        rot: None,
        faces,
    };
    assert!(check_uniform_full_cube(&[full]));
    let half = CompiledElement {
        from: [0.0, 0.0, 0.0],
        to: [1.0, 0.5, 1.0],
        rot: None,
        faces,
    };
    assert!(!check_uniform_full_cube(&[half]));
}

#[test]
fn test_inverted_lampshade_framework_open_model_and_nonsquare_hires_table_uv() {
    use crate::mesher::mesh_chunk_binary;
    use crate::mods::ModRegistry;
    use crate::world::World;
    use image::{ColorType, ImageEncoder, codecs::png::PngEncoder};
    use std::io::Write;
    use std::path::PathBuf;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    // Synthesize a clean-room mod JAR combining all three mod-model edge cases:
    // 1. Hollow lampshade with inverted `from.x > to.x` inner shell (`from: [13,5,3], to: [3,14,13]`)
    // 2. `framework:open_model` using `"components"` + arbitrary 11.31° angle + inverted Z screen recess
    // 3. `128x64` non-square sprite sheet table with thin leg UV `du = 0.0156 < 0.05` & tabletop UV `[0,0,2.25,4.5]`
    let make_png = |w: u32, h: u32, paint: &dyn Fn(u32, u32) -> [u8; 4]| -> Vec<u8> {
        let mut raw = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let c = paint(x, y);
                let o = ((y * w + x) * 4) as usize;
                raw[o..o + 4].copy_from_slice(&c);
            }
        }
        let mut buf = Vec::new();
        let enc = PngEncoder::new(&mut buf);
        enc.write_image(&raw, w, h, ColorType::Rgba8.into())
            .unwrap();
        buf
    };

    // 128x64 table sheet: tabletop [0..18, 0..18] = bright GREEN; thin leg [102..104, 0..14] = bright BLUE; rest = RED
    let table_sheet = make_png(128, 64, &|x, y| {
        if x < 18 && y < 18 {
            [30, 220, 40, 255]
        } else if (102..104).contains(&x) && y < 14 {
            [40, 60, 235, 255]
        } else {
            [220, 30, 30, 255]
        }
    });
    let solid_lamp = make_png(32, 32, &|_, _| [32, 36, 42, 255]);
    let solid_pc = make_png(32, 32, &|_, _| [180, 185, 192, 255]);

    let mut jar_buf = std::io::Cursor::new(Vec::new());
    {
        let mut zw = ZipWriter::new(&mut jar_buf);
        let opts = SimpleFileOptions::default();
        let write_str = |zw: &mut ZipWriter<&mut std::io::Cursor<Vec<u8>>>, p: &str, s: &str| {
            zw.start_file(p, opts).unwrap();
            zw.write_all(s.as_bytes()).unwrap();
        };
        write_str(
            &mut zw,
            "fabric.mod.json",
            r#"{"id":"furni","version":"1.0.0","name":"FurniTest"}"#,
        );
        // 1) Lamp with inverted inner shade
        write_str(
            &mut zw,
            "assets/furni/blockstates/shade_lamp.json",
            r#"{"variants":{"":{"model":"furni:block/shade_lamp"}}}"#,
        );
        write_str(
            &mut zw,
            "assets/furni/models/block/shade_lamp.json",
            r##"{
              "textures": {"texture": "furni:block/shade_lamp"},
              "elements": [
                {"from":[3,5,3],"to":[13,14,13],"faces":{
                  "north":{"uv":[0,0,5,4.5],"texture":"#texture"},
                  "south":{"uv":[5,0,10,4.5],"texture":"#texture"},
                  "east":{"uv":[0,4.5,5,9],"texture":"#texture"},
                  "west":{"uv":[5,4.5,10,9],"texture":"#texture"}
                }},
                {"from":[13,5,3],"to":[3,14,13],"faces":{
                  "north":{"uv":[0,0,5,4.5],"texture":"#texture"},
                  "south":{"uv":[5,0,10,4.5],"texture":"#texture"},
                  "east":{"uv":[5,4.5,10,9],"texture":"#texture"},
                  "west":{"uv":[0,4.5,5,9],"texture":"#texture"}
                }}
              ]
            }"##,
        );
        // 2) framework:open_model using components
        write_str(
            &mut zw,
            "assets/furni/blockstates/retro_pc.json",
            r#"{"variants":{"facing=north":{"model":"furni:block/retro_pc"}}}"#,
        );
        write_str(
            &mut zw,
            "assets/furni/models/block/retro_pc.json",
            r##"{
              "loader": "framework:open_model",
              "textures": {"texture": "furni:block/retro_pc"},
              "components": [
                {"from":[1,0,4],"to":[15,12,10],"faces":{
                  "east":{"uv":[10,9.5,13,15.5],"texture":"#texture"},
                  "west":{"uv":[7,9.5,10,15.5],"texture":"#texture"},
                  "up":{"uv":[14,3,7,0],"texture":"#texture"}
                }},
                {"from":[1,1,10],"to":[15,2,15],"rotation":{"angle":11.31,"axis":"x","origin":[1,2,15]},"faces":{
                  "up":{"uv":[7,7.5,0,4.5],"texture":"#texture"}
                }},
                {"from":[2,3,10],"to":[14,11,9],"faces":{
                  "south":{"uv":[0.5,0.5,6.5,4.5],"texture":"#texture"}
                }}
              ]
            }"##,
        );
        // 3) 128x64 table with thin leg UV
        write_str(
            &mut zw,
            "assets/furni/blockstates/oak_desk.json",
            r#"{"variants":{"":{"model":"furni:block/oak_desk"}}}"#,
        );
        write_str(
            &mut zw,
            "assets/furni/models/block/oak_desk.json",
            r##"{
              "textures": {"texture": "furni:block/oak_desk"},
              "elements": [
                {"from":[0,0,0],"to":[2,14,2],"faces":{
                  "north":{"uv":[12.75,0,13,3.5],"texture":"#texture"}
                }},
                {"from":[-1,14,-1],"to":[17,16,17],"faces":{
                  "up":{"uv":[0,0,2.25,4.5],"texture":"#texture"}
                }}
              ]
            }"##,
        );
        zw.start_file("assets/furni/textures/block/shade_lamp.png", opts)
            .unwrap();
        zw.write_all(&solid_lamp).unwrap();
        zw.start_file("assets/furni/textures/block/retro_pc.png", opts)
            .unwrap();
        zw.write_all(&solid_pc).unwrap();
        zw.start_file("assets/furni/textures/block/oak_desk.png", opts)
            .unwrap();
        zw.write_all(&table_sheet).unwrap();
        zw.finish().unwrap();
    }

    let tmp_mods = std::env::temp_dir().join(format!(
        "ouranix_furni_test_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut reg = ModRegistry::init(assets.clone(), tmp_mods.clone());
    reg.import_jar_bytes(&jar_buf.into_inner(), "furni-1.0.jar")
        .expect("install synthetic furni jar");
    let diag = reg.atlas_diagnostics();
    assert_eq!(
        diag.unsupported_model_count, 0,
        "framework:open_model must be supported without unsupported_model warnings: {:?}",
        diag.unsupported_model_syntax
    );

    let mut world = World::new(&assets);
    world.palette.sync_from_mods(&reg);

    // Verify 1) Inverted lampshade preserves bmin.x > bmax.x and computes inward normal
    let lamp_id = world.palette.get_or_insert("furni:shade_lamp");
    let lamp_bm = world
        .palette
        .vis(lamp_id)
        .baked_model
        .as_ref()
        .expect("shade_lamp must have baked_model");
    assert_eq!(lamp_bm.boxes.len(), 2);
    assert!(!is_box_inverted(
        lamp_bm.boxes[0].bmin,
        lamp_bm.boxes[0].bmax
    ));
    assert!(
        is_box_inverted(lamp_bm.boxes[1].bmin, lamp_bm.boxes[1].bmax),
        "inner lampshade must preserve inverted from.x > to.x!"
    );
    // Outer north normal = -Z; inner north normal = +Z (pointing INTO lampshade!)
    assert_eq!(
        box_face_normal(FACE_NORTH, lamp_bm.boxes[0].bmin, lamp_bm.boxes[0].bmax),
        [0.0, 0.0, -1.0]
    );
    assert_eq!(
        box_face_normal(FACE_NORTH, lamp_bm.boxes[1].bmin, lamp_bm.boxes[1].bmax),
        [0.0, 0.0, 1.0]
    );
    // Verify mesher emits non-degenerate vertices for BOTH outer & inner shells
    world.set_id(2, 64, 2, lamp_id);
    let m = mesh_chunk_binary(&world, 0, 0);
    let op_v = u32::from_le_bytes([m[16], m[17], m[18], m[19]]);
    assert_eq!(op_v, 48, "4 outer + 4 inner faces = 8 faces x 6 verts = 48");

    // Verify 2) framework:open_model computer parses all 3 components (NOT a fallback full cube!)
    let pc_id = world.palette.get_or_insert("furni:retro_pc[facing=north]");
    let pc_bm = world
        .palette
        .vis(pc_id)
        .baked_model
        .as_ref()
        .expect("framework:open_model must produce 3D baked_model");
    assert_eq!(pc_bm.boxes.len(), 3);
    assert!(is_box_inverted(pc_bm.boxes[2].bmin, pc_bm.boxes[2].bmax));
    assert_eq!(
        box_face_normal(FACE_SOUTH, pc_bm.boxes[2].bmin, pc_bm.boxes[2].bmax),
        [0.0, 0.0, 1.0],
        "inverted-Z CRT recessed screen south face must still point outward (+Z) toward viewer"
    );

    // Verify 3) 128x64 table crops BOTH tabletop (GREEN) AND thin leg du=0.0156 (BLUE)!
    let desk_id = world.palette.get_or_insert("furni:oak_desk");
    let desk_bm = world
        .palette
        .vis(desk_id)
        .baked_model
        .as_ref()
        .expect("oak_desk must have baked_model");
    let leg_face = desk_bm.boxes[0].faces[FACE_NORTH];
    let top_face = desk_bm.boxes[1].faces[FACE_UP];
    let leg_px = world.palette.sample_tile(leg_face.tile, 0.5, 0.5);
    let top_px = world.palette.sample_tile(top_face.tile, 0.5, 0.5);
    assert!(
        leg_px[2] > 200 && leg_px[0] < 80,
        "thin 2x14px leg on 128x64 sheet must crop exact BLUE strip, got {:?}",
        leg_px
    );
    assert!(
        top_px[1] > 180 && top_px[0] < 80,
        "18x18px tabletop on 128x64 sheet must crop exact GREEN patch, got {:?}",
        top_px
    );

    let _ = std::fs::remove_dir_all(&tmp_mods);
}
