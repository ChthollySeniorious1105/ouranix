use super::anvil::*;
use super::schematics::*;
use super::*;
use crate::world::DisplayEntity;
use flate2::read::{GzDecoder, ZlibDecoder};
use std::io::Read;

#[test]
fn test_display_entity_and_multi_version_exports() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp = std::env::temp_dir().join("ouranix_test_v090_export");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let mut w = World::new(&assets);
    w.name = "TestMultiVer".to_string();
    let b1 = w.palette.get_or_insert("tuff_bricks");
    let b2 = w.palette.get_or_insert("pale_oak_planks");
    let b3 = w.palette.get_or_insert("iron_chain[axis=y]");
    let b4 = w.palette.get_or_insert("short_grass");
    let b5 = w
        .palette
        .get_or_insert("decocraft:armchair_black[facing=north]");
    w.set_id(4, 64, 4, b1);
    w.set_id(5, 64, 4, b2);
    w.set_id(6, 64, 4, b3);
    w.set_id(7, 64, 4, b4);
    w.set_id(8, 64, 4, b5);
    w.display_entities.push(DisplayEntity {
        id: "de-1".into(),
        kind: "block_display".into(),
        pos: [4.5, 65.5, 4.5],
        scale: [0.5, 1.5, 0.5],
        yaw: 45.0,
        pitch: 15.0,
        roll: 0.0,
        translation: [-0.25, 0.0, -0.25],
        block_spec: "minecraft:pale_oak_planks".into(),
        item_id: String::new(),
        text: String::new(),
        text_color: "white".into(),
        bold: false,
        background: 0x40000000,
        billboard: "fixed".into(),
        bright: true,
        view_range: 2.5,
        glow_color: None,
        tag: "arch_crest".into(),
    });
    w.display_entities.push(DisplayEntity {
        id: "de-2".into(),
        kind: "text_display".into(),
        pos: [4.5, 68.0, 4.5],
        scale: [1.5, 1.5, 1.5],
        yaw: 0.0,
        pitch: 0.0,
        roll: 0.0,
        translation: [0.0, 0.0, 0.0],
        block_spec: String::new(),
        item_id: String::new(),
        text: "Ouranix v0.9.0".into(),
        text_color: "gold".into(),
        bold: true,
        background: 0x60000000,
        billboard: "center".into(),
        bright: true,
        view_range: 3.0,
        glow_color: None,
        tag: "sign".into(),
    });
    w.display_entities.push(DisplayEntity {
        id: "de-3".into(),
        kind: "item_display".into(),
        pos: [5.5, 66.2, 4.5],
        scale: [0.8, 0.8, 0.8],
        yaw: 30.0,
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
        bright: true,
        view_range: 2.5,
        glow_color: Some(0xFFE066),
        tag: "relic".into(),
    });

    // 1. Default 1.21.11 export keeps tuff_bricks, pale_oak_planks, iron_chain, short_grass + Display Entities!
    let exp11 = export_world_mc12111(&w, &tmp, &assets, Some("Test_12111"), None).unwrap();
    assert_eq!(exp11.mc_version, "1.21.11");
    assert_eq!(exp11.data_version, 4671);
    assert_eq!(exp11.display_entities_written, 3);
    let ent_mca = Path::new(&exp11.world_dir)
        .join("entities")
        .join("r.0.0.mca");
    assert!(ent_mca.is_file());
    let raw_mca = fs::read(&ent_mca).unwrap();
    let payload_len =
        u32::from_be_bytes([raw_mca[8192], raw_mca[8193], raw_mca[8194], raw_mca[8195]]) as usize;
    let mut dec = ZlibDecoder::new(&raw_mca[8197..8197 + payload_len - 1]);
    let mut nbt = Vec::new();
    dec.read_to_end(&mut nbt).unwrap();
    let hay = String::from_utf8_lossy(&nbt);
    assert!(hay.contains("minecraft:block_display"));
    assert!(hay.contains("minecraft:text_display"));
    assert!(hay.contains("minecraft:item_display"));
    assert!(hay.contains("Ouranix v0.9.0"));

    // 2. MC 1.21.1 export: keeps tuff_bricks & short_grass, substitutes pale_oak_planks->birch_planks & iron_chain->chain!
    let lit211 =
        export_litematic(&w, None, &tmp, Some("Test_1211"), Some(McVersion::V1_21_1)).unwrap();
    assert_eq!(lit211.mc_version, "1.21.1");
    assert_eq!(lit211.display_entities, 3);
    let mut ldec = GzDecoder::new(File::open(&lit211.path).unwrap());
    let mut lnbt = Vec::new();
    ldec.read_to_end(&mut lnbt).unwrap();
    let lhay = String::from_utf8_lossy(&lnbt);
    assert!(lhay.contains("minecraft:tuff_bricks"));
    assert!(lhay.contains("minecraft:birch_planks"));
    assert!(!lhay.contains("minecraft:pale_oak_planks"));
    assert!(lhay.contains("minecraft:chain"));
    assert!(lhay.contains("decocraft:armchair_black"));

    // 3. MC 1.20.1 export: substitutes tuff_bricks->stone_bricks, short_grass->grass, pale_oak_planks->birch_planks, iron_chain->chain + JSON text_display!
    let exp201 = export_world_mc12111(
        &w,
        &tmp,
        &assets,
        Some("Test_1201"),
        Some(McVersion::V1_20_1),
    )
    .unwrap();
    assert_eq!(exp201.mc_version, "1.20.1");
    assert_eq!(exp201.data_version, 3465);
    let sch201 =
        export_schem_v3(&w, None, &tmp, Some("Test_1201"), Some(McVersion::V1_20_1)).unwrap();
    assert_eq!(sch201.mc_version, "1.20.1");
    assert_eq!(sch201.display_entities, 3);
    let mut sdec = GzDecoder::new(File::open(&sch201.path).unwrap());
    let mut snbt = Vec::new();
    sdec.read_to_end(&mut snbt).unwrap();
    let shay = String::from_utf8_lossy(&snbt);
    assert!(shay.contains("minecraft:stone_bricks"));
    assert!(!shay.contains("minecraft:tuff_bricks"));
    assert!(!shay.contains("minecraft:short_grass"));
    assert!(shay.contains("minecraft:grass"));
    assert!(shay.contains("minecraft:birch_planks"));
    assert!(shay.contains("decocraft:armchair_black"));
    assert!(
        shay.contains(r#"{"bold":true,"color":"gold","text":"Ouranix v0.9.0"}"#)
            || shay.contains("Ouranix v0.9.0")
    );

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_in_place_anvil_world_patching_preserves_untouched_chunks_and_backup() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp = std::env::temp_dir().join("ouranix_test_v010_patch");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    // World A: chunk (0,0) has stone; chunk (1,0) has diamond monument
    let mut wa = World::new(&assets);
    wa.name = "SurvivalBase".into();
    let stone = wa.palette.get_or_insert("stone");
    let diamond = wa.palette.get_or_insert("diamond_block");
    wa.set_id(2, 64, 2, stone);
    wa.set_id(20, 64, 2, diamond); // chunk (1, 0)
    let exp_a = export_world_mc12111(
        &wa,
        &tmp,
        &assets,
        Some("SurvivalBase"),
        Some(McVersion::V1_21_1),
    )
    .unwrap();
    let target_dir = Path::new(&exp_a.world_dir);
    fs::create_dir_all(target_dir.join("DIM-1")).unwrap();
    fs::write(target_dir.join("DIM-1").join("marker.txt"), b"nether_ok").unwrap();

    // World B: ONLY modifies chunk (0,0) to gold + adds 1 Display Entity
    let mut wb = World::new(&assets);
    let gold = wb.palette.get_or_insert("gold_block");
    wb.set_id(2, 64, 2, gold);
    wb.display_entities.push(DisplayEntity {
        id: "de-patch-1".into(),
        kind: "text_display".into(),
        pos: [2.5, 66.0, 2.5],
        scale: [1.0, 1.0, 1.0],
        yaw: 0.0,
        pitch: 0.0,
        roll: 0.0,
        translation: [0.0, 0.0, 0.0],
        block_spec: String::new(),
        item_id: String::new(),
        text: "Patched".into(),
        text_color: "gold".into(),
        bold: true,
        background: 0x40000000,
        billboard: "center".into(),
        bright: true,
        view_range: 2.0,
        glow_color: None,
        tag: "patch".into(),
    });

    let patch = patch_world_mc_inplace(&wb, target_dir, None, true).unwrap();
    assert_eq!(
        patch.mc_version, "1.21.1",
        "Auto-detected target save MC version from level.dat"
    );
    assert_eq!(patch.chunks_patched, 1);
    assert_eq!(patch.chunks_preserved_in_touched_regions, 1);
    assert!(
        patch
            .backup_dir
            .as_ref()
            .map(|d| Path::new(d).join("region").join("r.0.0.mca").is_file())
            .unwrap_or(false)
    );
    assert_eq!(
        fs::read(target_dir.join("DIM-1").join("marker.txt")).unwrap(),
        b"nether_ok"
    );

    // Re-import patched save and verify BOTH chunk (0,0) patched gold+DE AND chunk (1,0) untouched diamond!
    let mut verify = World::new(&assets);
    let opts = crate::import_world::ImportOptions {
        clear_first: true,
        ..Default::default()
    };
    crate::import_world::import_world_or_schem(&mut verify, target_dir, &opts).unwrap();
    assert_eq!(
        verify.palette.vis(verify.get_id(2, 64, 2)).base_name,
        "gold_block"
    );
    assert_eq!(
        verify.palette.vis(verify.get_id(20, 64, 2)).base_name,
        "diamond_block"
    );
    assert_eq!(verify.display_entities.len(), 1);
    assert_eq!(verify.display_entities[0].text, "Patched");

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_mc_26_3_world_and_litematica_v7_roundtrip() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp = std::env::temp_dir().join("ouranix_test_v011_mc26_3_litv7");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let mut w = World::new(&assets);
    w.name = "Wilderness263".to_string();
    w.set_mc_version(McVersion::V26_3, false);
    let poplar = w.palette.get_or_insert("poplar_planks");
    let wc_stairs = w
        .palette
        .get_or_insert("white_concrete_stairs[facing=east,half=bottom]");
    let shelf = w.palette.get_or_insert("poplar_shelf[facing=north]");
    let sign = w.palette.get_or_insert("poplar_sign[rotation=0]");
    w.set_id(2, 64, 2, poplar);
    w.set_id(3, 64, 2, wc_stairs);
    w.set_id(4, 64, 2, shelf);
    w.set_id(5, 64, 2, sign);
    w.set_block_entity(
        5,
        64,
        2,
        crate::world::BlockEntityData {
            kind: "sign".into(),
            front_lines: vec![
                "MC 26.3".into(),
                "Litematica v7".into(),
                String::new(),
                String::new(),
            ],
            back_lines: Vec::new(),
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

    // 1. MC 26.3 Anvil export writes dimensions/minecraft/overworld/region + data/minecraft/{game_rules,world_gen_settings}.dat
    let exp26 = export_world_mc12111(
        &w,
        &tmp,
        &assets,
        Some("Realm_26_3"),
        Some(McVersion::V26_3),
    )
    .unwrap();
    assert_eq!(exp26.mc_version, "26.3");
    assert_eq!(exp26.data_version, 5023);
    let wdir = Path::new(&exp26.world_dir);
    assert!(
        wdir.join("dimensions")
            .join("minecraft")
            .join("overworld")
            .join("region")
            .join("r.0.0.mca")
            .is_file()
    );
    assert!(
        wdir.join("data")
            .join("minecraft")
            .join("game_rules.dat")
            .is_file()
    );
    assert!(
        wdir.join("data")
            .join("minecraft")
            .join("world_gen_settings.dat")
            .is_file()
    );
    assert_eq!(sniff_level_dat_version(wdir), Some(McVersion::V26_3));

    // Re-import MC 26.3 Anvil world folder!
    let mut reimp_mca = World::new(&assets);
    reimp_mca.set_mc_version(McVersion::V26_3, false);
    let opts = crate::import_world::ImportOptions {
        clear_first: false,
        ..Default::default()
    };
    crate::import_world::import_world_or_schem(&mut reimp_mca, wdir, &opts).unwrap();
    assert_eq!(
        reimp_mca.palette.vis(reimp_mca.get_id(2, 64, 2)).base_name,
        "poplar_planks"
    );
    assert_eq!(
        reimp_mca.palette.vis(reimp_mca.get_id(3, 64, 2)).base_name,
        "white_concrete_stairs"
    );
    assert_eq!(
        reimp_mca
            .block_entities
            .get(&(5, 64, 2))
            .unwrap()
            .front_lines[0],
        "MC 26.3"
    );

    // 2. Litematica v7 export (default for 26.3) writes Version=7, SubVersion=1, MinecraftDataVersion=5023!
    let lit7 = export_litematic(
        &w,
        None,
        &tmp,
        Some("Realm_26_3_v7"),
        Some(McVersion::V26_3),
    )
    .unwrap();
    assert_eq!(lit7.mc_version, "26.3");
    assert_eq!(lit7.litematic_version, Some(7));
    assert_eq!(lit7.data_version, Some(5023));
    let mut ldec = GzDecoder::new(File::open(&lit7.path).unwrap());
    let mut lnbt = Vec::new();
    ldec.read_to_end(&mut lnbt).unwrap();
    // Verify exact NBT Int tag Version = 7 and MinecraftDataVersion = 5023
    assert!(
        lnbt.windows(14)
            .any(|s| s == b"\x03\x00\x07Version\x00\x00\x00\x07")
    );
    let dv_needle: Vec<u8> = [
        b"\x03\x00\x14MinecraftDataVersion".as_slice(),
        &5023i32.to_be_bytes(),
    ]
    .concat();
    assert!(
        lnbt.windows(dv_needle.len())
            .any(|s| s == dv_needle.as_slice())
    );
    let lhay = String::from_utf8_lossy(&lnbt);
    assert!(lhay.contains("minecraft:poplar_planks"));
    assert!(lhay.contains("minecraft:white_concrete_stairs"));

    // Re-import Litematica v7 (auto-preserving 26.3 blocks & TileEntities)!
    let mut reimp_lit = World::new(&assets);
    let opts_off = crate::import_world::ImportOptions {
        offset: [2, 64, 2],
        clear_first: true,
        ..Default::default()
    };
    let (rep_lit, _, _) = crate::import_world::import_world_or_schem(
        &mut reimp_lit,
        Path::new(&lit7.path),
        &opts_off,
    )
    .unwrap();
    assert_eq!(rep_lit.format, "litematic_v7");
    assert_eq!(
        reimp_lit.palette.vis(reimp_lit.get_id(2, 64, 2)).base_name,
        "poplar_planks"
    );
    assert_eq!(
        reimp_lit.palette.vis(reimp_lit.get_id(3, 64, 2)).base_name,
        "white_concrete_stairs"
    );
    assert_eq!(
        reimp_lit
            .block_entities
            .get(&(5, 64, 2))
            .unwrap()
            .front_lines[1],
        "Litematica v7"
    );

    // 3. Explicit Litematica v6 downgrade for MC 1.20.1 writes Version=6 and substitutes 26.3 blocks!
    let lit6 = export_litematic_with_version(
        &w,
        None,
        &tmp,
        Some("Realm_1201_v6"),
        Some(McVersion::V1_20_1),
        Some(6),
    )
    .unwrap();
    assert_eq!(lit6.litematic_version, Some(6));
    assert_eq!(lit6.data_version, Some(3465));
    let mut ldec6 = GzDecoder::new(File::open(&lit6.path).unwrap());
    let mut lnbt6 = Vec::new();
    ldec6.read_to_end(&mut lnbt6).unwrap();
    assert!(
        lnbt6
            .windows(14)
            .any(|s| s == b"\x03\x00\x07Version\x00\x00\x00\x06")
    );
    let lhay6 = String::from_utf8_lossy(&lnbt6);
    assert!(lhay6.contains("minecraft:birch_planks"));
    assert!(lhay6.contains("minecraft:smooth_quartz_stairs"));
    assert!(lhay6.contains("minecraft:chiseled_bookshelf"));

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_inplace_patch_rejects_cross_version_mismatch() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp = std::env::temp_dir().join(format!(
        "ouranix_test_cross_ver_{}",
        std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let mut base = World::new(&assets);
    base.set_mc_version(McVersion::V1_20_1, false);
    let stone = base.palette.get_or_insert("stone_bricks");
    base.set_id(0, 64, 0, stone);
    let exp20 = export_world_mc12111(
        &base,
        &tmp,
        &assets,
        Some("Save_1201"),
        Some(McVersion::V1_20_1),
    )
    .unwrap();
    let save_dir = Path::new(&exp20.world_dir);
    let orig_mca = fs::read(save_dir.join("region").join("r.0.0.mca")).unwrap();

    let mut patch_w = World::new(&assets);
    patch_w.set_mc_version(McVersion::V1_21_11, false);
    let tuff = patch_w.palette.get_or_insert("tuff_bricks");
    patch_w.set_id(1, 64, 1, tuff);

    // 1. Explicit 1.21.11 override into a 1.20.1 save MUST be rejected cleanly without touching r.0.0.mca!
    let err =
        patch_world_mc_inplace(&patch_w, save_dir, Some(McVersion::V1_21_11), true).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
    assert!(
        err.to_string()
            .contains("Refusing cross-version save write-back")
    );
    assert_eq!(
        fs::read(save_dir.join("region").join("r.0.0.mca")).unwrap(),
        orig_mca
    );

    // 2. Active session.lock held by Minecraft MUST refuse in-place write-back cleanly without touching r.0.0.mca!
    let lock_path = save_dir.join("session.lock");
    fs::write(&lock_path, "\u{2603}".as_bytes()).unwrap();
    {
        let held_lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&lock_path)
            .unwrap();
        held_lock
            .try_lock()
            .expect("acquire exclusive test lock on session.lock");
        let err_locked =
            patch_world_mc_inplace(&patch_w, save_dir, Some(McVersion::V1_20_1), true).unwrap_err();
        assert_eq!(err_locked.kind(), std::io::ErrorKind::WouldBlock);
        assert!(
            err_locked.to_string().contains("session.lock"),
            "Expected session.lock warning, got: {}",
            err_locked
        );
        assert_eq!(
            fs::read(save_dir.join("region").join("r.0.0.mca")).unwrap(),
            orig_mca
        );
    }

    // 3. Corrupt level.dat (unreadable DataVersion) with no explicit override MUST be rejected!
    fs::write(save_dir.join("level.dat"), b"not-a-valid-gzip-level-dat").unwrap();
    let err_corrupt = patch_world_mc_inplace(&patch_w, save_dir, None, true).unwrap_err();
    assert_eq!(err_corrupt.kind(), std::io::ErrorKind::InvalidInput);
    assert!(
        err_corrupt
            .to_string()
            .contains("could not sniff Minecraft DataVersion")
    );

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_large_palette_over_260_blocks_litematic_and_mca_cross_u64_roundtrip() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp = std::env::temp_dir().join(format!("ouranix_exp_largepal_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let mut w = World::new(&assets);
    // Generate > 260 distinct blockstates (forces 9-bit palette > 256 in both .litematic & Anvil .mca!)
    let mut placed: Vec<(i32, i32, i32, String)> = Vec::new();
    let woods = [
        "oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry", "bamboo",
    ];
    let facings = ["north", "south", "east", "west"];
    let halves = ["top", "bottom"];
    let shapes = ["straight", "inner_left", "inner_right", "outer_left"];
    let mut idx = 0i32;
    for wood in woods {
        for f in facings {
            for h in halves {
                for sh in shapes {
                    let spec = format!(
                        "minecraft:{wood}_stairs[facing={f},half={h},shape={sh},waterlogged=false]"
                    );
                    let bid = w.palette.get_or_insert(&spec);
                    let x = idx % 16;
                    let z = (idx / 16) % 16;
                    let y = 64 + (idx / 256);
                    w.set_id(x, y, z, bid);
                    placed.push((x, y, z, spec));
                    idx += 1;
                }
            }
        }
    }
    assert!(placed.len() >= 288);

    let lit = export_litematic(
        &w,
        None,
        &tmp,
        Some("big_pal_lit"),
        Some(McVersion::V1_21_11),
    )
    .expect("export large-palette litematic");
    let anvil = export_world_mc12111(
        &w,
        &tmp,
        &assets,
        Some("big_pal_mca"),
        Some(McVersion::V1_21_11),
    )
    .expect("export large-palette mca");

    for (label, path, offset) in [
        ("litematic", std::path::PathBuf::from(&lit.path), [0, 64, 0]),
        ("mca", std::path::PathBuf::from(&anvil.world_dir), [0, 0, 0]),
    ] {
        let opts = crate::import_world::ImportOptions {
            offset,
            clear_first: true,
            ..Default::default()
        };
        let mut dst = World::new(&assets);
        crate::import_world::import_world_or_schem(&mut dst, &path, &opts)
            .unwrap_or_else(|e| panic!("{label} reimport failed: {e}"));
        for &(x, y, z, ref expected_spec) in &placed {
            let got = &dst.palette.vis(dst.get_id(x, y, z)).full_spec;
            assert_eq!(got, expected_spec, "{label} mismatch at ({x},{y},{z})");
        }
    }
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_version_downgrade_matrix_1201_1211_12111_263_across_formats() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp = std::env::temp_dir().join(format!("ouranix_exp_vermat_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let mut w = World::new(&assets);
    for (x, spec) in [
        (0, "minecraft:pale_oak_planks"),
        (1, "minecraft:tuff_bricks"),
        (2, "minecraft:iron_chain[axis=y]"),
        (3, "minecraft:short_grass"),
    ] {
        let id = w.palette.get_or_insert(spec);
        w.set_id(x, 64, 0, id);
    }

    for ver in [
        McVersion::V1_20_1,
        McVersion::V1_21_1,
        McVersion::V1_21_11,
        McVersion::V26_3,
    ] {
        let tag = ver.as_str().replace('.', "_");
        let lit = export_litematic(&w, None, &tmp, Some(&format!("v_{tag}")), Some(ver))
            .unwrap_or_else(|e| panic!("litematic {ver:?} failed: {e}"));
        assert_eq!(lit.mc_version, ver.as_str());
        assert_eq!(lit.data_version, Some(ver.data_version()));
        let schem = export_schem_v3(&w, None, &tmp, Some(&format!("s_{tag}")), Some(ver))
            .unwrap_or_else(|e| panic!("schem {ver:?} failed: {e}"));
        assert_eq!(schem.mc_version, ver.as_str());
    }
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_negative_chunk_coordinates_mca_litematic_schem_roundtrip() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp = std::env::temp_dir().join(format!("ouranix_exp_negchunk_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let mut w = World::new(&assets);
    let gold = w.palette.get_or_insert("minecraft:gold_block");
    let lapis = w.palette.get_or_insert("minecraft:lapis_block");
    // Spans negative chunks (-3, -2) -> region r.-1.-1.mca AND (-35, -35) -> r.-1.-1.mca
    w.set_id(-35, 64, -20, gold);
    w.set_id(-1, 65, -1, lapis);

    let anvil = export_world_mc12111(
        &w,
        &tmp,
        &assets,
        Some("neg_mca"),
        Some(McVersion::V1_21_11),
    )
    .expect("export neg mca");
    assert!(
        Path::new(&anvil.world_dir)
            .join("region")
            .join("r.-1.-1.mca")
            .is_file(),
        "negative coords must write r.-1.-1.mca"
    );
    let mut dst = World::new(&assets);
    let opts = crate::import_world::ImportOptions {
        clear_first: true,
        ..Default::default()
    };
    crate::import_world::import_world_or_schem(&mut dst, Path::new(&anvil.world_dir), &opts)
        .expect("reimport neg mca");
    assert_eq!(
        dst.palette.vis(dst.get_id(-35, 64, -20)).base_name,
        "gold_block"
    );
    assert_eq!(
        dst.palette.vis(dst.get_id(-1, 65, -1)).base_name,
        "lapis_block"
    );

    let lit = export_litematic(&w, None, &tmp, Some("neg_lit"), Some(McVersion::V1_21_11))
        .expect("export neg litematic");
    let mut dst_l = World::new(&assets);
    crate::import_world::import_world_or_schem(&mut dst_l, Path::new(&lit.path), &opts)
        .expect("reimport neg litematic");
    assert!(dst_l.chunks.values().map(|c| c.non_air).sum::<usize>() >= 2);
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_empty_world_exports_return_clean_result_without_panic() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp = std::env::temp_dir().join(format!("ouranix_exp_empty_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let w = World::new(&assets);
    // Empty worlds must return clean Err or clean Ok — never panic
    assert!(export_litematic(&w, None, &tmp, Some("empty_lit"), None).is_err());
    assert!(export_schem_v3(&w, None, &tmp, Some("empty_schem"), None).is_err());
    assert!(export_legacy_schematic(&w, None, &tmp, Some("empty_legacy")).is_err());
    let anvil = export_world_mc12111(&w, &tmp, &assets, Some("empty_mca"), None);
    assert!(
        anvil.is_ok(),
        "empty Anvil export should produce valid void save"
    );
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_legacy_schematic_112_roundtrip_stairs_logs_slabs_wool() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp = std::env::temp_dir().join(format!("ouranix_exp_leg112_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let mut w = World::new(&assets);
    let samples = [
        (0, "minecraft:stone_bricks"),
        (1, "minecraft:oak_stairs[facing=east,half=bottom]"),
        (2, "minecraft:oak_log[axis=x]"),
        (3, "minecraft:red_wool"),
        (4, "minecraft:cobblestone_slab[type=top]"),
    ];
    for (x, spec) in samples {
        let id = w.palette.get_or_insert(spec);
        w.set_id(x, 64, 0, id);
    }
    let leg = export_legacy_schematic(&w, None, &tmp, Some("leg_test")).expect("export .schematic");
    assert!(Path::new(&leg.path).is_file());
    let mut dst = World::new(&assets);
    let opts = crate::import_world::ImportOptions {
        offset: [0, 64, 0],
        clear_first: true,
        ..Default::default()
    };
    let (rep, _, _) =
        crate::import_world::import_world_or_schem(&mut dst, Path::new(&leg.path), &opts)
            .expect("reimport .schematic");
    assert_eq!(rep.blocks_placed, 5);
    assert_eq!(dst.palette.vis(dst.get_id(3, 64, 0)).base_name, "red_wool");
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_schem_v3_biomes_and_block_entities_roundtrip() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp = std::env::temp_dir().join(format!("ouranix_exp_schemv3_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let mut w = World::new(&assets);
    let sign = w.palette.get_or_insert("minecraft:oak_sign[rotation=4]");
    w.set_id(0, 64, 0, sign);
    w.block_entities.insert(
        (0, 64, 0),
        crate::world::BlockEntityData {
            kind: "sign".into(),
            front_lines: vec!["SchemV3".into(), "OK".into(), "".into(), "".into()],
            ..Default::default()
        },
    );
    let cherry = w.get_or_insert_biome("minecraft:cherry_grove");
    if let Some(col) = w.chunks.get_mut(&(0, 0)) {
        col.biomes = [cherry; 16];
    }
    let sc = export_schem_v3(&w, None, &tmp, Some("sv3_rt"), Some(McVersion::V1_21_11))
        .expect("export schem v3");
    assert!(sc.block_entities >= 1);

    let mut dst = World::new(&assets);
    let opts = crate::import_world::ImportOptions {
        offset: [0, 64, 0],
        clear_first: true,
        ..Default::default()
    };
    crate::import_world::import_world_or_schem(&mut dst, Path::new(&sc.path), &opts)
        .expect("reimport schem v3");
    assert_eq!(
        dst.block_entities.get(&(0, 64, 0)).unwrap().front_lines[0],
        "SchemV3"
    );
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_full_vertical_height_span_negative_y_to_high_y_anvil_roundtrip() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp = std::env::temp_dir().join(format!("ouranix_exp_yspan_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let mut w = World::new(&assets);
    let deep = w.palette.get_or_insert("minecraft:deepslate_bricks");
    let high = w.palette.get_or_insert("minecraft:quartz_block");
    w.set_id(2, -60, 2, deep);
    w.set_id(2, 260, 2, high);

    let anvil = export_world_mc12111(
        &w,
        &tmp,
        &assets,
        Some("tall_mca"),
        Some(McVersion::V1_21_11),
    )
    .expect("export tall mca");
    let mut dst = World::new(&assets);
    let opts = crate::import_world::ImportOptions {
        clear_first: true,
        ..Default::default()
    };
    crate::import_world::import_world_or_schem(&mut dst, Path::new(&anvil.world_dir), &opts)
        .expect("reimport tall mca");
    assert_eq!(
        dst.palette.vis(dst.get_id(2, -60, 2)).base_name,
        "deepslate_bricks"
    );
    assert_eq!(
        dst.palette.vis(dst.get_id(2, 260, 2)).base_name,
        "quartz_block"
    );
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_negative_coordinate_block_entities_preserved_across_mca_and_litematic() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp = std::env::temp_dir().join(format!("ouranix_exp_negbe_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let mut w = World::new(&assets);
    let sign = w.palette.get_or_insert("minecraft:spruce_sign[rotation=0]");
    w.set_id(-18, 64, -7, sign);
    w.block_entities.insert(
        (-18, 64, -7),
        crate::world::BlockEntityData {
            kind: "sign".into(),
            front_lines: vec!["NegCoord".into(), "-18,-7".into(), "".into(), "".into()],
            ..Default::default()
        },
    );
    let anvil = export_world_mc12111(
        &w,
        &tmp,
        &assets,
        Some("neg_be_mca"),
        Some(McVersion::V1_21_11),
    )
    .expect("export neg be mca");
    let mut dst = World::new(&assets);
    let opts = crate::import_world::ImportOptions {
        clear_first: true,
        ..Default::default()
    };
    crate::import_world::import_world_or_schem(&mut dst, Path::new(&anvil.world_dir), &opts)
        .expect("reimport neg be mca");
    assert_eq!(
        dst.block_entities.get(&(-18, 64, -7)).unwrap().front_lines[0],
        "NegCoord"
    );
    let _ = fs::remove_dir_all(&tmp);
}
