use super::*;
use crate::export_mca::{export_litematic, export_schem_v3, export_world_mc12111};
use crate::world::{BannerPattern, BlockEntityData, DisplayEntity, SlotItem};

#[test]
fn test_lossless_roundtrip_biomes_be_and_display_entities_and_malformed_nbt() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp = std::env::temp_dir().join("ouranix_test_v092_roundtrip");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let mut src = World::new(&assets);
    src.name = "RoundtripTest".to_string();
    let sign_id = src.palette.get_or_insert("oak_sign[rotation=4]");
    let banner_id = src.palette.get_or_insert("red_banner[rotation=0]");
    let shelf_id = src
        .palette
        .get_or_insert("chiseled_bookshelf[facing=north]");
    src.set_id(2, 64, 2, sign_id);
    src.set_id(3, 64, 2, banner_id);
    src.set_id(4, 64, 2, shelf_id);

    // Paint custom biome across chunk (0, 0)
    let cherry = src.get_or_insert_biome("minecraft:cherry_grove");
    for bz in 0..16 {
        for bx in 0..16 {
            src.set_biome(bx, bz, cherry);
        }
    }

    // Attach BlockEntityData to sign, banner, and chiseled bookshelf
    src.set_block_entity(
        2,
        64,
        2,
        BlockEntityData {
            kind: "sign".into(),
            front_lines: vec![
                "Ouranix".into(),
                "v0.9.2".into(),
                String::new(),
                String::new(),
            ],
            back_lines: vec!["Back".into(), String::new(), String::new(), String::new()],
            text_color: "gold".into(),
            glowing: true,
            patterns: Vec::new(),
            items: Vec::new(),
            custom_name: None,
            skull: None,
            align_items_to_bottom: false,
            copycat: None,
            ..Default::default()
        },
    );
    src.set_block_entity(
        3,
        64,
        2,
        BlockEntityData {
            kind: "banner".into(),
            front_lines: Vec::new(),
            back_lines: Vec::new(),
            text_color: "black".into(),
            glowing: false,
            patterns: vec![BannerPattern {
                pattern: "minecraft:flower".into(),
                color: "yellow".into(),
            }],
            items: Vec::new(),
            custom_name: None,
            skull: None,
            align_items_to_bottom: false,
            copycat: None,
            ..Default::default()
        },
    );
    src.set_block_entity(
        4,
        64,
        2,
        BlockEntityData {
            kind: "chiseled_bookshelf".into(),
            front_lines: Vec::new(),
            back_lines: Vec::new(),
            text_color: "black".into(),
            glowing: false,
            patterns: Vec::new(),
            items: vec![SlotItem {
                slot: 0,
                id: "minecraft:book".into(),
                count: 1,
            }],
            custom_name: Some("Archive".into()),
            skull: None,
            align_items_to_bottom: false,
            copycat: None,
            ..Default::default()
        },
    );

    // Attach all 3 Display Entity kinds
    src.display_entities.push(DisplayEntity {
        id: "de-b".into(),
        kind: "block_display".into(),
        pos: [2.5, 65.5, 2.5],
        scale: [0.5, 1.25, 0.5],
        yaw: 45.0,
        pitch: 10.0,
        roll: 0.0,
        translation: [-0.25, 0.0, -0.25],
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
        tag: "rt".into(),
    });
    src.display_entities.push(DisplayEntity {
        id: "de-t".into(),
        kind: "text_display".into(),
        pos: [3.5, 66.0, 2.5],
        scale: [1.0, 1.0, 1.0],
        yaw: 0.0,
        pitch: 0.0,
        roll: 0.0,
        translation: [0.0, 0.0, 0.0],
        block_spec: String::new(),
        item_id: String::new(),
        text: "Hello v0.9.2".into(),
        text_color: "aqua".into(),
        bold: true,
        background: 0x40000000,
        billboard: "center".into(),
        bright: true,
        view_range: 3.0,
        glow_color: None,
        tag: "rt".into(),
    });
    src.display_entities.push(DisplayEntity {
        id: "de-i".into(),
        kind: "item_display".into(),
        pos: [4.5, 65.5, 2.5],
        scale: [0.75, 0.75, 0.75],
        yaw: 0.0,
        pitch: 0.0,
        roll: 0.0,
        translation: [0.0, 0.0, 0.0],
        block_spec: String::new(),
        item_id: "minecraft:nether_star".into(),
        text: String::new(),
        text_color: "white".into(),
        bold: false,
        background: 0x40000000,
        billboard: "vertical".into(),
        bright: false,
        view_range: 2.0,
        glow_color: Some(0xFFE066),
        tag: "rt".into(),
    });

    // 1. Anvil .mca roundtrip (biomes + block_entities + entities/r.*.mca DisplayEntities)
    let exp_mca = export_world_mc12111(&src, &tmp, &assets, Some("rt_mca"), None).unwrap();
    let mut dst_mca = World::new(&assets);
    let opts_clear = ImportOptions {
        clear_first: true,
        ..ImportOptions::default()
    };
    import_world_or_schem(&mut dst_mca, Path::new(&exp_mca.world_dir), &opts_clear).unwrap();
    let col0 = dst_mca.chunks.get(&(0, 0)).expect("chunk (0,0)");
    assert_eq!(
        dst_mca.biome_name(col0.get_biome_local(2, 2)),
        "minecraft:cherry_grove"
    );
    assert_eq!(
        dst_mca.block_entities.get(&(2, 64, 2)).unwrap().front_lines[0],
        "Ouranix"
    );
    assert!(dst_mca.block_entities.get(&(2, 64, 2)).unwrap().glowing);
    assert_eq!(
        dst_mca.block_entities.get(&(3, 64, 2)).unwrap().patterns[0].color,
        "yellow"
    );
    assert_eq!(
        dst_mca.block_entities.get(&(4, 64, 2)).unwrap().items[0].id,
        "minecraft:book"
    );
    assert_eq!(dst_mca.display_entities.len(), 3);
    assert!(
        dst_mca
            .display_entities
            .iter()
            .any(|d| d.kind == "text_display" && d.text == "Hello v0.9.2" && d.bold)
    );
    assert!(
        dst_mca
            .display_entities
            .iter()
            .any(|d| d.kind == "item_display" && d.item_id == "minecraft:nether_star")
    );

    // 2. Litematica .litematic roundtrip (TileEntities + Display Entities)
    let exp_lit = export_litematic(&src, None, &tmp, Some("rt_lit"), None).unwrap();
    let mut dst_lit = World::new(&assets);
    let opts_off = ImportOptions {
        offset: [2, 64, 2],
        clear_first: true,
        ..ImportOptions::default()
    };
    import_world_or_schem(&mut dst_lit, Path::new(&exp_lit.path), &opts_off).unwrap();
    assert_eq!(
        dst_lit.block_entities.get(&(2, 64, 2)).unwrap().front_lines[0],
        "Ouranix"
    );
    assert_eq!(
        dst_lit
            .block_entities
            .get(&(3, 64, 2))
            .unwrap()
            .patterns
            .len(),
        1
    );
    assert_eq!(
        dst_lit.block_entities.get(&(4, 64, 2)).unwrap().items.len(),
        1
    );
    assert_eq!(dst_lit.display_entities.len(), 3);

    // 3. Sponge .schem v3 roundtrip (BlockEntities + Display Entities)
    let exp_sch = export_schem_v3(&src, None, &tmp, Some("rt_sch"), None).unwrap();
    let mut dst_sch = World::new(&assets);
    import_world_or_schem(&mut dst_sch, Path::new(&exp_sch.path), &opts_off).unwrap();
    assert_eq!(
        dst_sch.block_entities.get(&(2, 64, 2)).unwrap().front_lines[0],
        "Ouranix"
    );
    assert_eq!(
        dst_sch
            .block_entities
            .get(&(3, 64, 2))
            .unwrap()
            .patterns
            .len(),
        1
    );
    assert_eq!(
        dst_sch.block_entities.get(&(4, 64, 2)).unwrap().items.len(),
        1
    );
    assert_eq!(dst_sch.display_entities.len(), 3);

    // 4. Corrupt / deeply nested (including 10,000-level adversarial nesting) / bogus-length NBT MUST return Err without panicking!
    let mut deep_nbt = vec![10u8, 0, 0];
    for _ in 0..10_000 {
        deep_nbt.extend_from_slice(&[10, 0, 1, b'a']);
    }
    assert!(NbtCur::new(&deep_nbt).parse_root().is_err());

    let huge_int_arr = vec![10, 0, 0, 11, 0, 1, b'x', 0x7F, 0xFF, 0xFF, 0xFF];
    assert!(NbtCur::new(&huge_int_arr).parse_root().is_err());

    // 4b. Adversarial NBT width bombs (huge list len, negative len, TAG_End list, empty-compound heap bomb)
    let mut wide_list = vec![10, 0, 0, 9, 0, 1, b'l', 10]; // TAG_List of TAG_Compound
    wide_list.extend_from_slice(&10_000_000i32.to_be_bytes());
    assert!(
        NbtCur::new(&wide_list).parse_root().is_err(),
        "10M-element NBT List width bomb must be rejected!"
    );

    let mut neg_list = vec![10, 0, 0, 9, 0, 1, b'l', 3];
    neg_list.extend_from_slice(&(-5i32).to_be_bytes());
    assert!(
        NbtCur::new(&neg_list).parse_root().is_err(),
        "Negative NBT List length must be rejected!"
    );

    let mut end_list = vec![10, 0, 0, 9, 0, 1, b'l', 0];
    end_list.extend_from_slice(&100i32.to_be_bytes());
    assert!(
        NbtCur::new(&end_list).parse_root().is_err(),
        "Non-empty TAG_End List must be rejected!"
    );

    // Heap-expansion bomb: 600,000 empty compounds (600 KB raw -> would exceed MAX_NBT_LIST_LEN)
    let mut empty_comp_bomb = vec![10, 0, 0, 9, 0, 1, b'c', 10];
    empty_comp_bomb.extend_from_slice(&600_000i32.to_be_bytes());
    empty_comp_bomb.extend(std::iter::repeat_n(0u8, 600_000));
    empty_comp_bomb.push(0);
    assert!(
        NbtCur::new(&empty_comp_bomb).parse_root().is_err(),
        "600k empty-compound heap bomb must be rejected!"
    );

    // 5. Adversarial gzip bomb (> MAX_DECOMPRESSED_NBT_BYTES) must be rejected cleanly by decompress_nbt_auto
    {
        use flate2::Compression;
        use flate2::write::GzEncoder;
        use std::io::Write;
        let mut enc = GzEncoder::new(Vec::new(), Compression::fast());
        let zeros = vec![0u8; 1024 * 1024];
        for _ in 0..130 {
            // 130 MiB of zeros > 128 MiB MAX_DECOMPRESSED_NBT_BYTES, compresses to ~130 KiB!
            enc.write_all(&zeros).unwrap();
        }
        let bomb = enc.finish().unwrap();
        assert!(
            decompress_nbt_auto(&bomb).is_err(),
            "130 MiB zero-byte gzip bomb MUST be rejected!"
        );
    }

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_schematic_rotation_mirror_and_header_inspection() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp = std::env::temp_dir().join(format!("ouranix_test_import_rot_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    // Asymmetric 3x1x2 footprint: stair at (0,0,0) facing north, log along X at (2,0,0), gold marker at (0,0,1)
    let mut src = World::new_with_auto_mc_jar(&assets, false);
    let stair_n = src
        .palette
        .get_or_insert("minecraft:oak_stairs[facing=north,half=bottom]");
    let log_x = src.palette.get_or_insert("minecraft:oak_log[axis=x]");
    let gold = src.palette.get_or_insert("minecraft:gold_block");
    src.set_id(0, 64, 0, stair_n);
    src.set_id(2, 64, 0, log_x);
    src.set_id(0, 64, 1, gold);

    let exp_lit = export_litematic(&src, None, &tmp, Some("rot_lit"), None).unwrap();
    let lit_bytes = fs::read(&exp_lit.path).unwrap();
    let hdr = inspect_schematic_header(&lit_bytes, "rot_lit.litematic").unwrap();
    assert_eq!(hdr.size, [3, 1, 2]);
    assert!(hdr.format.starts_with("litematic"));

    // Rotate 90° CW: width/depth swap to [2, 1, 3]; north stair -> east; axis=x log -> axis=z
    let mut dst90 = World::new_with_auto_mc_jar(&assets, false);
    let (rep90, _, _) = import_schematic_bytes(
        &mut dst90,
        &lit_bytes,
        "rot_lit.litematic",
        &ImportOptions {
            offset: [0, 64, 0],
            rotate_y: 90,
            skip_air: true,
            ..ImportOptions::default()
        },
    )
    .unwrap();
    assert_eq!(rep90.size, [2, 1, 3]);
    assert_eq!(rep90.blocks_placed, 3);
    // Find rotated stair & log in dst90
    let mut found_east_stair = false;
    let mut found_z_log = false;
    for x in 0..2 {
        for z in 0..3 {
            let id = dst90.get_id(x, 64, z);
            if id != 0 {
                let spec = &dst90.palette.vis(id).full_spec;
                if spec.contains("oak_stairs") && spec.contains("facing=east") {
                    found_east_stair = true;
                }
                if spec.contains("oak_log") && spec.contains("axis=z") {
                    found_z_log = true;
                }
            }
        }
    }
    assert!(
        found_east_stair,
        "90° CW rotation must turn north stair to east"
    );
    assert!(
        found_z_log,
        "90° CW rotation must turn axis=x log to axis=z"
    );

    // Sponge .schem v3 with mirror_x + 180° rotation: north stair -> south
    let exp_sch = export_schem_v3(&src, None, &tmp, Some("rot_sch"), None).unwrap();
    let sch_bytes = fs::read(&exp_sch.path).unwrap();
    let mut dst180 = World::new_with_auto_mc_jar(&assets, false);
    let (rep180, _, _) = import_schematic_bytes(
        &mut dst180,
        &sch_bytes,
        "rot_sch.schem",
        &ImportOptions {
            offset: [10, 64, 10],
            rotate_y: 180,
            mirror_x: true,
            skip_air: true,
            ..ImportOptions::default()
        },
    )
    .unwrap();
    assert_eq!(rep180.blocks_placed, 3);
    let mut found_south_stair = false;
    for x in 10..13 {
        for z in 10..12 {
            let id = dst180.get_id(x, 64, z);
            if id != 0 && dst180.palette.vis(id).full_spec.contains("facing=south") {
                found_south_stair = true;
            }
        }
    }
    assert!(
        found_south_stair,
        "180° rotation must turn north stair to south"
    );

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_legacy_schematic_flattening_and_skip_air_overlay() {
    use flate2::Compression;
    use flate2::write::GzEncoder;
    use std::io::Write;

    // Build a minimal 2x1x2 MCEdit legacy `.schematic` NBT:
    // (0,0,0)=stone (1:0), (1,0,0)=red_wool (35:14), (0,0,1)=oak_stairs (53:2), (1,0,1)=air (0:0)
    let mut nbt = Vec::new();
    let push_str = |buf: &mut Vec<u8>, s: &str| {
        buf.extend_from_slice(&(s.len() as u16).to_be_bytes());
        buf.extend_from_slice(s.as_bytes());
    };
    nbt.push(10); // TAG_Compound root
    push_str(&mut nbt, "Schematic");
    for (name, val) in [("Width", 2i16), ("Height", 1i16), ("Length", 2i16)] {
        nbt.push(2); // TAG_Short
        push_str(&mut nbt, name);
        nbt.extend_from_slice(&val.to_be_bytes());
    }
    nbt.push(7); // TAG_Byte_Array Blocks
    push_str(&mut nbt, "Blocks");
    nbt.extend_from_slice(&4i32.to_be_bytes());
    nbt.extend_from_slice(&[1u8, 35u8, 53u8, 0u8]);
    nbt.push(7); // TAG_Byte_Array Data
    push_str(&mut nbt, "Data");
    nbt.extend_from_slice(&4i32.to_be_bytes());
    nbt.extend_from_slice(&[0u8, 14u8, 2u8, 0u8]);
    nbt.push(0); // TAG_End

    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    gz.write_all(&nbt).unwrap();
    let schem_bytes = gz.finish().unwrap();

    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new_with_auto_mc_jar(&assets, false);
    let gold = w.palette.get_or_insert("minecraft:gold_block");
    w.set_id(1, 64, 1, gold);

    // 1. skip_air = true MUST preserve the existing gold_block at (1, 64, 1)
    let (rep_keep, _, _) = import_schematic_bytes(
        &mut w,
        &schem_bytes,
        "legacy.schematic",
        &ImportOptions {
            offset: [0, 64, 0],
            skip_air: true,
            ..ImportOptions::default()
        },
    )
    .unwrap();
    assert_eq!(rep_keep.format, "legacy_schematic");
    assert_eq!(rep_keep.blocks_placed, 3);
    assert_eq!(w.palette.vis(w.get_id(0, 64, 0)).base_name, "stone");
    assert_eq!(w.palette.vis(w.get_id(1, 64, 0)).base_name, "red_wool");
    assert_eq!(w.palette.vis(w.get_id(0, 64, 1)).base_name, "oak_stairs");
    assert_eq!(
        w.palette.vis(w.get_id(1, 64, 1)).base_name,
        "gold_block",
        "skip_air=true must preserve existing non-air block under schematic air cell"
    );

    // 2. skip_air = false MUST overwrite (1, 64, 1) with air
    let (rep_clear, _, _) = import_schematic_bytes(
        &mut w,
        &schem_bytes,
        "legacy.schematic",
        &ImportOptions {
            offset: [0, 64, 0],
            skip_air: false,
            ..ImportOptions::default()
        },
    )
    .unwrap();
    assert_eq!(rep_clear.blocks_placed, 4);
    assert_eq!(w.get_id(1, 64, 1), 0, "skip_air=false must clear air cell");
}

#[test]
fn test_crop_window_and_negative_offset_bounds() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp = std::env::temp_dir().join(format!("ouranix_test_import_crop_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let mut src = World::new_with_auto_mc_jar(&assets, false);
    let stone = src.palette.get_or_insert("minecraft:stone_bricks");
    for x in 0..5 {
        for y in 0..2 {
            for z in 0..5 {
                src.set_id(x, 64 + y, z, stone);
            }
        }
    }
    let exp = export_litematic(&src, None, &tmp, Some("crop_lit"), None).unwrap();
    let bytes = fs::read(&exp.path).unwrap();

    let mut dst = World::new_with_auto_mc_jar(&assets, false);
    let (rep, _, _) = import_schematic_bytes(
        &mut dst,
        &bytes,
        "crop_lit.litematic",
        &ImportOptions {
            offset: [-20, 40, -18],
            crop: Some([-19, -17, -17, -16]), // 3x2 XZ window * 2 height = 12 blocks
            skip_air: true,
            ..ImportOptions::default()
        },
    )
    .unwrap();
    assert_eq!(rep.blocks_placed, 12);
    assert_eq!(rep.bounds, Some([-19, 40, -17, -17, 41, -16]));
    assert_eq!(
        dst.get_id(-20, 40, -18),
        0,
        "Outside crop min must remain air"
    );
    assert_eq!(
        dst.get_id(-16, 40, -14),
        0,
        "Outside crop max must remain air"
    );
    assert_ne!(
        dst.get_id(-18, 41, -16),
        0,
        "Inside crop window must be populated"
    );

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_import_rejects_corrupt_truncated_and_unknown_schematics_cleanly() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new_with_auto_mc_jar(&assets, false);
    let opts = ImportOptions::default();

    // Empty bytes & random non-NBT garbage
    assert!(import_schematic_bytes(&mut w, &[], "empty.litematic", &opts).is_err());
    assert!(inspect_schematic_header(&[], "empty.litematic").is_err());
    assert!(import_schematic_bytes(&mut w, b"NOT_A_SCHEMATIC_AT_ALL", "bad.schem", &opts).is_err());

    // Truncated gzip header
    assert!(
        import_schematic_bytes(
            &mut w,
            &[0x1f, 0x8b, 0x08, 0x00, 0x00],
            "trunc.litematic",
            &opts
        )
        .is_err()
    );

    // Valid empty NBT compound (neither litematic, schem, legacy schematic, nor vanilla .nbt)
    let empty_compound = [10u8, 0, 0, 0];
    let err = import_schematic_bytes(&mut w, &empty_compound, "unknown.nbt", &opts).unwrap_err();
    assert!(
        err.contains("Unrecognized schematic NBT") || err.contains("Unsupported schematic NBT"),
        "Unexpected error message: {err}"
    );

    // Nonexistent disk path
    let missing = std::env::temp_dir().join("ouranix_definitely_missing_999999.litematic");
    assert!(import_world_or_schem(&mut w, &missing, &opts).is_err());
}

#[test]
fn test_unknown_modded_block_entities_preserved_losslessly_and_malformed_reported() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp = std::env::temp_dir().join(format!("ouranix_test_unknown_be_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    // Build a world with (a) an unknown modded BE (`create:mechanical_mixer`) carrying nested
    // compound + list + float + int_array + byte + string, and (b) an unstructured vanilla BE
    // (`minecraft:beacon` with `Levels` + `primary_effect`).
    let mut src = World::new_with_auto_mc_jar(&assets, false);
    let mixer_bid = src.palette.get_or_insert("create:mechanical_mixer");
    let beacon_bid = src.palette.get_or_insert("minecraft:beacon");
    src.set_id(0, 64, 0, mixer_bid);
    src.set_id(1, 64, 0, beacon_bid);

    let mut nested = BTreeMap::new();
    nested.insert("Running".to_string(), RawNbtValue::Byte(1));
    nested.insert("Speed".to_string(), RawNbtValue::Float(64.5));
    let mut mixer_raw = BTreeMap::new();
    mixer_raw.insert("Kinetic".to_string(), RawNbtValue::Compound(nested));
    mixer_raw.insert(
        "Tags".to_string(),
        RawNbtValue::List(
            8,
            vec![
                RawNbtValue::String("brass".into()),
                RawNbtValue::String("auto".into()),
            ],
        ),
    );
    mixer_raw.insert("Slots".to_string(), RawNbtValue::IntArray(vec![1, 2, 3]));
    src.set_block_entity(
        0,
        64,
        0,
        BlockEntityData {
            kind: "create:mechanical_mixer".into(),
            raw_id: Some("create:mechanical_mixer".into()),
            raw_nbt: Some(mixer_raw.clone()),
            ..Default::default()
        },
    );

    let mut beacon_raw = BTreeMap::new();
    beacon_raw.insert("Levels".to_string(), RawNbtValue::Int(4));
    beacon_raw.insert(
        "primary_effect".to_string(),
        RawNbtValue::String("minecraft:speed".into()),
    );
    src.set_block_entity(
        1,
        64,
        0,
        BlockEntityData {
            kind: "beacon".into(),
            raw_id: Some("minecraft:beacon".into()),
            raw_nbt: Some(beacon_raw.clone()),
            ..Default::default()
        },
    );

    // 1. Roundtrip via `.ouranix` OUR3 binary snapshot
    let ovz = crate::projects::encode_world_ovz(&src).unwrap();
    let mut dst_ovz = World::new_with_auto_mc_jar(&assets, false);
    crate::projects::decode_world_ovz(&mut dst_ovz, &ovz).unwrap();
    assert_eq!(
        dst_ovz
            .block_entities
            .get(&(0, 64, 0))
            .unwrap()
            .raw_id
            .as_deref(),
        Some("create:mechanical_mixer")
    );
    assert_eq!(
        dst_ovz
            .block_entities
            .get(&(0, 64, 0))
            .unwrap()
            .raw_nbt
            .as_ref(),
        Some(&mixer_raw)
    );
    assert_eq!(
        dst_ovz
            .block_entities
            .get(&(1, 64, 0))
            .unwrap()
            .raw_nbt
            .as_ref(),
        Some(&beacon_raw)
    );

    // 2. Roundtrip via Litematica `.litematic`, Sponge `.schem` v3, AND Anvil `.mca`!
    let exp_lit = export_litematic(&src, None, &tmp, Some("unk_lit"), None).unwrap();
    let exp_sch = export_schem_v3(&src, None, &tmp, Some("unk_sch"), None).unwrap();
    let exp_mca = export_world_mc12111(&src, &tmp, &assets, Some("unk_mca"), None).unwrap();

    for (label, path, offset) in [
        ("litematic", PathBuf::from(&exp_lit.path), [0, 64, 0]),
        ("schem_v3", PathBuf::from(&exp_sch.path), [0, 64, 0]),
        ("anvil_mca", PathBuf::from(&exp_mca.world_dir), [0, 0, 0]),
    ] {
        let mut dst = World::new_with_auto_mc_jar(&assets, false);
        let (rep, _, _) = import_world_or_schem(
            &mut dst,
            &path,
            &ImportOptions {
                offset,
                clear_first: true,
                ..ImportOptions::default()
            },
        )
        .unwrap();
        assert_eq!(
            rep.block_entities_loaded, 2,
            "{label}: expected 2 BEs loaded, got {rep:?}"
        );
        assert_eq!(
            rep.unknown_block_entities_preserved, 2,
            "{label}: expected 2 unknown/unstructured BEs preserved via raw NBT"
        );
        assert!(
            rep.dropped_block_entities.is_empty(),
            "{label}: expected 0 dropped BEs"
        );
        let got_mixer = dst
            .block_entities
            .get(&(0, 64, 0))
            .unwrap_or_else(|| panic!("{label}: create:mechanical_mixer BE was dropped!"));
        assert_eq!(got_mixer.raw_id.as_deref(), Some("create:mechanical_mixer"));
        assert_eq!(
            got_mixer.raw_nbt.as_ref(),
            Some(&mixer_raw),
            "{label}: mechanical_mixer raw NBT mutated"
        );
        let got_beacon = dst
            .block_entities
            .get(&(1, 64, 0))
            .unwrap_or_else(|| panic!("{label}: minecraft:beacon BE was dropped!"));
        assert_eq!(got_beacon.raw_nbt.as_ref(), Some(&beacon_raw));
    }

    // 3. Sponge `.schem` with a malformed BE missing `Id` MUST be reported in `dropped_block_entities`!
    let mut bad_schem_nbt = Vec::new();
    let push_s = |buf: &mut Vec<u8>, s: &str| {
        buf.extend_from_slice(&(s.len() as u16).to_be_bytes());
        buf.extend_from_slice(s.as_bytes());
    };
    bad_schem_nbt.push(10);
    push_s(&mut bad_schem_nbt, "Schematic");
    bad_schem_nbt.push(3);
    push_s(&mut bad_schem_nbt, "Version");
    bad_schem_nbt.extend_from_slice(&2i32.to_be_bytes());
    for (k, v) in [("Width", 1i16), ("Height", 1i16), ("Length", 1i16)] {
        bad_schem_nbt.push(2);
        push_s(&mut bad_schem_nbt, k);
        bad_schem_nbt.extend_from_slice(&v.to_be_bytes());
    }
    bad_schem_nbt.push(10);
    push_s(&mut bad_schem_nbt, "Palette");
    bad_schem_nbt.push(3);
    push_s(&mut bad_schem_nbt, "minecraft:stone");
    bad_schem_nbt.extend_from_slice(&0i32.to_be_bytes());
    bad_schem_nbt.push(0); // end Palette
    bad_schem_nbt.push(7);
    push_s(&mut bad_schem_nbt, "BlockData");
    bad_schem_nbt.extend_from_slice(&1i32.to_be_bytes());
    bad_schem_nbt.push(0);
    // BlockEntities: 1 compound with Pos=[0,0,0] but NO Id/id!
    bad_schem_nbt.push(9);
    push_s(&mut bad_schem_nbt, "BlockEntities");
    bad_schem_nbt.push(10); // list of Compound
    bad_schem_nbt.extend_from_slice(&1i32.to_be_bytes());
    bad_schem_nbt.push(11);
    push_s(&mut bad_schem_nbt, "Pos");
    bad_schem_nbt.extend_from_slice(&3i32.to_be_bytes());
    for c in [0i32, 0, 0] {
        bad_schem_nbt.extend_from_slice(&c.to_be_bytes());
    }
    bad_schem_nbt.push(0); // end compound #0
    bad_schem_nbt.push(0); // end Schematic

    let mut dst_bad = World::new_with_auto_mc_jar(&assets, false);
    let (bad_rep, _, _) = import_schematic_bytes(
        &mut dst_bad,
        &bad_schem_nbt,
        "missing_be_id.schem",
        &ImportOptions::default(),
    )
    .unwrap();
    assert_eq!(
        bad_rep.dropped_block_entities.len(),
        1,
        "Malformed BE missing Id must be surfaced in dropped_block_entities: {bad_rep:?}"
    );
    assert!(bad_rep.dropped_block_entities[0].contains("missing_id"));

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_subvoxel_copycat_mirror_flip_multiversion_1201_to_12111_matrix() {
    use crate::export_mca::export_litematic_with_version;
    use crate::mc_version::McVersion;

    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp = std::env::temp_dir().join(format!(
        "ouranix_test_copycat_mirror_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    // Fixture 1: MC 1.20.1 `create:copycat_step[facing=east]` wrapping directional
    // `minecraft:oak_stairs[facing=east,half=bottom,shape=outer_left]` -> mirror_x -> export MC 1.21.11!
    let mut src1 = World::new_with_auto_mc_jar(&assets, false);
    src1.mc_version = McVersion::V1_20_1;
    let cc_step = src1
        .palette
        .get_or_insert("create:copycat_step[facing=east,half=bottom]");
    src1.set_id(0, 64, 0, cc_step);
    src1.set_block_entity(
        0,
        64,
        0,
        BlockEntityData {
            kind: "create:copycat".into(),
            copycat: Some(crate::world::CopycatData {
                be_id: "create:copycat".into(),
                material: Some(
                    "minecraft:oak_stairs[facing=east,half=bottom,shape=outer_left]".into(),
                ),
                consumed_item: Some("minecraft:oak_stairs".into()),
                material_data: BTreeMap::new(),
            }),
            ..Default::default()
        },
    );
    let f1_120 = export_litematic_with_version(
        &src1,
        None,
        &tmp,
        Some("f1_1201"),
        Some(McVersion::V1_20_1),
        None,
    )
    .unwrap();
    let mut mid1 = World::new_with_auto_mc_jar(&assets, false);
    import_world_or_schem(
        &mut mid1,
        Path::new(&f1_120.path),
        &ImportOptions {
            offset: [0, 64, 0],
            mirror_x: true,
            clear_first: true,
            ..ImportOptions::default()
        },
    )
    .unwrap();
    let f1_121 = export_litematic_with_version(
        &mid1,
        None,
        &tmp,
        Some("f1_12111"),
        Some(McVersion::V1_21_11),
        None,
    )
    .unwrap();
    let mut out1 = World::new_with_auto_mc_jar(&assets, false);
    import_world_or_schem(
        &mut out1,
        Path::new(&f1_121.path),
        &ImportOptions {
            offset: [0, 64, 0],
            clear_first: true,
            ..ImportOptions::default()
        },
    )
    .unwrap();
    let out1_spec = &out1.palette.vis(out1.get_id(0, 64, 0)).full_spec;
    assert!(
        out1_spec.contains("facing=west"),
        "Fixture 1 outer copycat_step facing must mirror east->west: {out1_spec}"
    );
    let out1_mat = out1
        .block_entities
        .get(&(0, 64, 0))
        .and_then(|b| b.copycat.as_ref())
        .and_then(|c| c.material.as_deref())
        .expect("Fixture 1 copycat Material must survive 1.20.1 -> mirror_x -> 1.21.11");
    assert!(
        out1_mat.contains("facing=west") && out1_mat.contains("shape=outer_right"),
        "Fixture 1 inner copycat Material must also mirror facing east->west & shape outer_left->outer_right, got: {out1_mat}"
    );

    // Fixture 2: MC 1.20.1 `copycats:copycat_byte` (`copycats:multistate_copycat`) with directional
    // octant sub-part keys (`top_north_east`, `bottom_south_west`) -> mirror_x -> export MC 1.21.11!
    let mut src2 = World::new_with_auto_mc_jar(&assets, false);
    src2.mc_version = McVersion::V1_20_1;
    let cc_byte = src2.palette.get_or_insert("copycats:copycat_byte");
    src2.set_id(0, 64, 0, cc_byte);
    let mut md = BTreeMap::new();
    md.insert(
        "top_north_east".to_string(),
        crate::world::CopycatSubMaterial {
            material: "minecraft:spruce_planks".into(),
            consumed_item: Some("minecraft:spruce_planks".into()),
        },
    );
    md.insert(
        "bottom_south_west".to_string(),
        crate::world::CopycatSubMaterial {
            material: "minecraft:oak_stairs[facing=east,half=bottom]".into(),
            consumed_item: Some("minecraft:oak_stairs".into()),
        },
    );
    src2.set_block_entity(
        0,
        64,
        0,
        BlockEntityData {
            kind: "copycats:multistate_copycat".into(),
            copycat: Some(crate::world::CopycatData {
                be_id: "copycats:multistate_copycat".into(),
                material: None,
                consumed_item: None,
                material_data: md,
            }),
            ..Default::default()
        },
    );
    let f2_120 = export_litematic_with_version(
        &src2,
        None,
        &tmp,
        Some("f2_1201"),
        Some(McVersion::V1_20_1),
        None,
    )
    .unwrap();
    let mut mid2 = World::new_with_auto_mc_jar(&assets, false);
    import_world_or_schem(
        &mut mid2,
        Path::new(&f2_120.path),
        &ImportOptions {
            offset: [0, 64, 0],
            mirror_x: true,
            clear_first: true,
            ..ImportOptions::default()
        },
    )
    .unwrap();
    let f2_121 = export_litematic_with_version(
        &mid2,
        None,
        &tmp,
        Some("f2_12111"),
        Some(McVersion::V1_21_11),
        None,
    )
    .unwrap();
    let mut out2 = World::new_with_auto_mc_jar(&assets, false);
    import_world_or_schem(
        &mut out2,
        Path::new(&f2_121.path),
        &ImportOptions {
            offset: [0, 64, 0],
            clear_first: true,
            ..ImportOptions::default()
        },
    )
    .unwrap();
    let out2_md = &out2
        .block_entities
        .get(&(0, 64, 0))
        .unwrap()
        .copycat
        .as_ref()
        .unwrap()
        .material_data;
    assert!(
        out2_md.contains_key("top_north_west"),
        "Fixture 2 copycat_byte octant key top_north_east must mirror to top_north_west: {out2_md:?}"
    );
    assert!(
        out2_md
            .get("bottom_south_east")
            .is_some_and(|s| s.material.contains("facing=west")),
        "Fixture 2 bottom_south_west must mirror to bottom_south_east with facing=west: {out2_md:?}"
    );

    // Fixture 3: Vanilla directional sub-voxels (`stairs`, `door`, `trapdoor`, `rail`, `sign`)
    // exported from MC 1.20.1 -> mirror_x -> exported to MC 1.21.11 AND MC 26.3!
    let mut src3 = World::new_with_auto_mc_jar(&assets, false);
    let b_stair = src3
        .palette
        .get_or_insert("minecraft:oak_stairs[facing=east,half=bottom,shape=inner_left]");
    let b_door = src3
        .palette
        .get_or_insert("minecraft:oak_door[facing=east,half=lower,hinge=left,open=false]");
    let b_trap = src3
        .palette
        .get_or_insert("minecraft:oak_trapdoor[facing=east,half=top,open=true]");
    let b_rail = src3
        .palette
        .get_or_insert("minecraft:rail[shape=ascending_east]");
    let b_curve_rail = src3
        .palette
        .get_or_insert("minecraft:rail[shape=north_east]");
    src3.set_id(0, 64, 0, b_stair);
    src3.set_id(1, 64, 0, b_door);
    src3.set_id(2, 64, 0, b_trap);
    src3.set_id(3, 64, 0, b_rail);
    src3.set_id(4, 64, 0, b_curve_rail);
    let f3_120 = export_litematic_with_version(
        &src3,
        None,
        &tmp,
        Some("f3_1201"),
        Some(McVersion::V1_20_1),
        None,
    )
    .unwrap();
    let mut mid3 = World::new_with_auto_mc_jar(&assets, false);
    import_world_or_schem(
        &mut mid3,
        Path::new(&f3_120.path),
        &ImportOptions {
            offset: [0, 64, 0],
            mirror_x: true,
            clear_first: true,
            ..ImportOptions::default()
        },
    )
    .unwrap();
    for target_ver in [McVersion::V1_21_11, McVersion::V26_3] {
        let f3_exp = export_litematic_with_version(
            &mid3,
            None,
            &tmp,
            Some(&format!("f3_{}", target_ver.as_str().replace('.', "_"))),
            Some(target_ver),
            None,
        )
        .unwrap();
        let mut out3 = World::new_with_auto_mc_jar(&assets, false);
        import_world_or_schem(
            &mut out3,
            Path::new(&f3_exp.path),
            &ImportOptions {
                offset: [0, 64, 0],
                clear_first: true,
                ..ImportOptions::default()
            },
        )
        .unwrap();
        // After mirror_x on width 5: x=0->4 (stair), x=1->3 (door), x=2->2 (trap), x=3->1 (rail), x=4->0 (curve_rail)
        let s_stair = &out3.palette.vis(out3.get_id(4, 64, 0)).full_spec;
        let s_door = &out3.palette.vis(out3.get_id(3, 64, 0)).full_spec;
        let s_trap = &out3.palette.vis(out3.get_id(2, 64, 0)).full_spec;
        let s_rail = &out3.palette.vis(out3.get_id(1, 64, 0)).full_spec;
        let s_curve = &out3.palette.vis(out3.get_id(0, 64, 0)).full_spec;
        assert!(
            s_stair.contains("facing=west") && s_stair.contains("shape=inner_right"),
            "{target_ver:?} stair mirror failed: {s_stair}"
        );
        assert!(
            s_door.contains("facing=west") && s_door.contains("hinge=right"),
            "{target_ver:?} door mirror failed: {s_door}"
        );
        assert!(
            s_trap.contains("facing=west"),
            "{target_ver:?} trapdoor mirror failed: {s_trap}"
        );
        assert!(
            s_rail.contains("shape=ascending_west"),
            "{target_ver:?} ascending rail mirror failed: {s_rail}"
        );
        assert!(
            s_curve.contains("shape=north_west"),
            "{target_ver:?} curved rail mirror failed: {s_curve}"
        );
    }

    let _ = fs::remove_dir_all(&tmp);
}
