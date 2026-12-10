use flate2::Compression;
use flate2::write::ZlibEncoder;
use ouranix::custom_heads::parse_custom_head_from_args;
use ouranix::mc_version::McVersion;
use ouranix::projects::{
    OVZ_FORMAT_VERSION_V5, OVZ_TLV_ANNOTATIONS, OVZ_TLV_BLOCK_ENTITIES, OVZ_TLV_DISPLAY_ENTITIES,
    OVZ_TLV_EMBEDDED_HEADS, OVZ_TLV_VERSION_META, decode_world_ovz, encode_world_ovz,
    encode_world_ovz_v5, encode_world_ovz_v5_with_extra_tlvs, inspect_ovz_format_version,
    validate_ovz_bytes_integrity,
};
use ouranix::refspec::RefSpec;
use ouranix::variants::DesignVariant;
use ouranix::world::{
    BlockEntityData, DisplayEntity, RawNbtValue, SpatialAnnotation, VanillaEntity, World,
    WorldPartRecord,
};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

fn assets_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("assets")
}

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("ouranix_compat")
}

fn encode_legacy_core(world: &World, include_biomes: bool) -> Vec<u8> {
    let mut raw = Vec::new();
    let nb = world.name.as_bytes();
    raw.extend_from_slice(&(nb.len() as u16).to_le_bytes());
    raw.extend_from_slice(nb);
    raw.extend_from_slice(&world.min_y_limit.to_le_bytes());
    raw.extend_from_slice(&world.max_y_limit.to_le_bytes());
    for s in world.spawn {
        raw.extend_from_slice(&s.to_le_bytes());
    }
    raw.extend_from_slice(&(world.palette.id_to_vis.len() as u32).to_le_bytes());
    for vis in &world.palette.id_to_vis {
        let sb = vis.full_spec.as_bytes();
        raw.extend_from_slice(&(sb.len() as u16).to_le_bytes());
        raw.extend_from_slice(sb);
    }
    let mut secs = Vec::new();
    for (&(cx, cz), col) in &world.chunks {
        for (&sy, sec) in &col.sections {
            if sec.non_air > 0 {
                secs.push((cx, cz, sy, sec));
            }
        }
    }
    secs.sort_by_key(|&(cx, cz, sy, _)| (cx, cz, sy));
    raw.extend_from_slice(&(secs.len() as u32).to_le_bytes());
    for (cx, cz, sy, sec) in secs {
        raw.extend_from_slice(&cx.to_le_bytes());
        raw.extend_from_slice(&cz.to_le_bytes());
        raw.extend_from_slice(&sy.to_le_bytes());
        for &id in sec.blocks.iter() {
            raw.extend_from_slice(&id.to_le_bytes());
        }
    }
    if include_biomes {
        raw.extend_from_slice(&(world.biome_palette.len() as u16).to_le_bytes());
        for b in &world.biome_palette {
            let bb = b.as_bytes();
            raw.extend_from_slice(&(bb.len() as u16).to_le_bytes());
            raw.extend_from_slice(bb);
        }
        let mut chunks: Vec<((i32, i32), [u8; 16])> =
            world.chunks.iter().map(|(&k, c)| (k, c.biomes)).collect();
        chunks.sort_by_key(|&(k, _)| k);
        raw.extend_from_slice(&(chunks.len() as u32).to_le_bytes());
        for ((cx, cz), biomes) in chunks {
            raw.extend_from_slice(&cx.to_le_bytes());
            raw.extend_from_slice(&cz.to_le_bytes());
            raw.extend_from_slice(&biomes);
        }
    }
    raw
}

fn wrap_zlib(magic: &[u8; 4], raw: &[u8]) -> Vec<u8> {
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
    enc.write_all(raw).unwrap();
    let comp = enc.finish().unwrap();
    let mut out = Vec::with_capacity(4 + comp.len());
    out.extend_from_slice(magic);
    out.extend_from_slice(&comp);
    out
}

fn build_fixture_world_v1() -> World {
    let mut w = World::new(&assets_dir());
    w.reset("compat_v1_our2".to_string(), -64, 319);
    w.spawn = [2, 65, 2];
    let stone = w.palette.get_or_insert("minecraft:stone_bricks");
    let oak = w
        .palette
        .get_or_insert("minecraft:oak_stairs[facing=north,half=bottom]");
    w.set_id(0, 64, 0, stone);
    w.set_id(1, 64, 0, oak);
    w
}

fn build_fixture_world_v2() -> World {
    let mut w = build_fixture_world_v1();
    w.name = "compat_v2_our3_minimal".to_string();
    let cherry = w.get_or_insert_biome("minecraft:cherry_grove");
    if let Some(col) = w.chunks.get_mut(&(0, 0)) {
        col.biomes = [cherry; 16];
    }
    w
}

fn build_fixture_world_v3() -> World {
    let mut w = World::new(&assets_dir());
    w.reset("compat_v3_entities_heads".to_string(), -64, 319);
    w.spawn = [0, 65, 0];
    w.set_mc_version(McVersion::V1_20_1, false);
    w.mod_loader = "forge".to_string();

    let grass = w.palette.get_or_insert("short_grass");
    let chain = w.palette.get_or_insert("iron_chain[axis=y]");
    let sign = w.palette.get_or_insert("minecraft:oak_sign[rotation=0]");
    w.set_id(0, 64, 0, grass);
    w.set_id(1, 64, 0, chain);
    w.set_id(2, 64, 0, sign);
    let meadow = w.get_or_insert_biome("minecraft:meadow");
    if let Some(col) = w.chunks.get_mut(&(0, 0)) {
        col.biomes = [meadow; 16];
    }

    w.block_entities.insert(
        (2, 64, 0),
        BlockEntityData {
            kind: "sign".to_string(),
            front_lines: vec!["Compat v3".into(), "Line 2".into(), "".into(), "".into()],
            ..Default::default()
        },
    );
    w.annotations.push(SpatialAnnotation {
        id: "pin-v3".to_string(),
        x: 2,
        y: 65,
        z: 0,
        x1: None,
        y1: None,
        z1: None,
        note: "Check roof ridge".to_string(),
        camera_pos: Some([6.0, 68.0, 6.0]),
        created_at: 1_700_000_000,
        resolved: false,
    });
    w.display_entities.push(DisplayEntity {
        id: "disp-v3".to_string(),
        kind: "text_display".to_string(),
        pos: [1.5, 66.0, 0.5],
        scale: [1.0, 1.0, 1.0],
        yaw: 0.0,
        pitch: 0.0,
        roll: 0.0,
        translation: [0.0, 0.0, 0.0],
        block_spec: String::new(),
        item_id: String::new(),
        text: "Compat Banner".to_string(),
        text_color: "gold".to_string(),
        bold: true,
        background: 0x40000000,
        billboard: "center".to_string(),
        bright: true,
        view_range: 2.5,
        glow_color: None,
        tag: "compat".to_string(),
    });
    let head = parse_custom_head_from_args(&json!({
        "head_id": "compat_lantern",
        "custom_name": "Compat Lantern",
        "material": "emissive",
        "emissive": true,
        "palette": { "G": "#f0c243", "W": "#fff7d6" },
        "faces": { "all": [
            "GGGGGGGG", "GWWWWWWG", "GWWWWWWG", "GWWWWWWG",
            "GWWWWWWG", "GWWWWWWG", "GWWWWWWG", "GGGGGGGG"
        ]}
    }))
    .expect("valid custom head");
    w.embedded_custom_heads.insert(head.id.clone(), head);
    w
}

fn build_fixture_world_v4() -> World {
    let mut w = build_fixture_world_v3();
    w.name = "compat_v4_full_our3".to_string();
    // Add unknown/modded raw NBT passthrough BlockEntity as well
    let mut raw_fields = BTreeMap::new();
    raw_fields.insert("Speed".to_string(), RawNbtValue::Float(32.0));
    raw_fields.insert(
        "CustomLabel".to_string(),
        RawNbtValue::String("gearbox".to_string()),
    );
    w.block_entities.insert(
        (3, 64, 0),
        BlockEntityData {
            kind: "raw".to_string(),
            raw_id: Some("create:gearbox".to_string()),
            raw_nbt: Some(raw_fields),
            ..Default::default()
        },
    );
    w.vanilla_entities.push(VanillaEntity {
        id: "frame-v4".to_string(),
        kind: "glow_item_frame".to_string(),
        pos: [2.5, 65.5, 0.06],
        block_pos: Some([2, 65, 0]),
        facing: 2,
        rotation: [0.0, 0.0],
        item_id: Some("minecraft:compass".to_string()),
        item_rotation: 2,
        map_id: None,
        variant: None,
        invisible: false,
        fixed: true,
        small: false,
        show_arms: false,
        no_base_plate: false,
        equipment: BTreeMap::new(),
        tag: "compat".to_string(),
    });
    w.parts.insert(
        "main_hall".to_string(),
        WorldPartRecord {
            part_id: "main_hall".to_string(),
            op: "fill_box".to_string(),
            kind: "hall".to_string(),
            bounds: [0, 64, 0, 3, 66, 0],
            voxel_count: 3,
            revision: 1,
            updated_at: 1_700_000_001,
            restore_deltas: Vec::new(),
            refspec_sha256: Some("abc123compat".to_string()),
        },
    );
    w.active_variant_id = Some("var_a".to_string());
    w.variants.push(DesignVariant {
        id: "var_a".to_string(),
        name: "Steep Roof".to_string(),
        group: "roof".to_string(),
        bounds: [0, 64, 0, 3, 66, 0],
        palette: vec!["minecraft:stone_bricks".to_string()],
        voxels: vec![(0, 0, 0, 0)],
        block_entities: Vec::new(),
        display_entities: Vec::new(),
        thumbnail: String::new(),
        axis: "roof_profile".to_string(),
        axis_value: "concave".to_string(),
        note: "Compat fixture variant".to_string(),
        source: "engine".to_string(),
        parent_rev: 1,
        audit: None,
        created_at: 1_700_000_002,
    });
    let mut rs = RefSpec {
        world_id: "compat_v4_full_our3".to_string(),
        updated_at: 1_700_000_003,
        bays: Some(5),
        symmetry_score_pct: Some(92.5),
        recommended_dims_whd: Some([21, 14, 15]),
        declared_pose: Some("front".to_string()),
        ..Default::default()
    };
    rs.refspec_sha256 = rs.compute_hash();
    w.refspec = Some(rs);
    w
}

/// Run once with `-- --ignored` to regenerate the frozen binary compatibility fixtures.
#[test]
#[ignore]
fn generate_frozen_ouranix_compat_fixtures() {
    let dir = fixtures_dir();
    fs::create_dir_all(&dir).unwrap();

    // v1: pure OUR2 legacy (no biomes, no tails)
    let w1 = build_fixture_world_v1();
    let v1_bytes = wrap_zlib(b"OUR2", &encode_legacy_core(&w1, false));
    fs::write(dir.join("v1_our2_legacy.ouranix"), &v1_bytes).unwrap();

    // v2: OUR3 minimal (biomes, 0 optional JSON tails)
    let w2 = build_fixture_world_v2();
    let v2_bytes = wrap_zlib(b"OUR3", &encode_legacy_core(&w2, true));
    fs::write(dir.join("v2_our3_minimal.ouranix"), &v2_bytes).unwrap();

    // v3: OUR3 truncated at v1.0.10 (first 5 sequential JSON tails: BE, annotations, displays, version_meta, custom_heads)
    let w3 = build_fixture_world_v3();
    let mut raw3 = encode_legacy_core(&w3, true);
    let be_list: Vec<([i32; 3], &BlockEntityData)> = w3
        .block_entities
        .iter()
        .map(|(&(x, y, z), d)| ([x, y, z], d))
        .collect();
    let tails: [Vec<u8>; 5] = [
        serde_json::to_vec(&be_list).unwrap(),
        serde_json::to_vec(&w3.annotations).unwrap(),
        serde_json::to_vec(&w3.display_entities).unwrap(),
        serde_json::to_vec(&json!({
            "mc_version": w3.mc_version.as_str(),
            "mod_loader": w3.mod_loader,
        }))
        .unwrap(),
        serde_json::to_vec(&w3.embedded_custom_heads.values().collect::<Vec<&_>>()).unwrap(),
    ];
    for t in &tails {
        raw3.extend_from_slice(&(t.len() as u32).to_le_bytes());
        raw3.extend_from_slice(t);
    }
    let v3_bytes = wrap_zlib(b"OUR3", &raw3);
    fs::write(dir.join("v3_our3_entities_heads.ouranix"), &v3_bytes).unwrap();

    // v4: Full v1.6.x 9-tail OUR3
    let w4 = build_fixture_world_v4();
    let v4_bytes = encode_world_ovz(&w4).unwrap();
    fs::write(
        dir.join("v4_our3_parts_variants_refspec.ouranix"),
        &v4_bytes,
    )
    .unwrap();

    // v5: OUR4 formatVersion=5 Tagged TLV container (with an extra future unknown tag 0xFF42)
    let mut w5 = build_fixture_world_v4();
    w5.name = "compat_v5_tlv_versioned".to_string();
    let v5_bytes = encode_world_ovz_v5_with_extra_tlvs(
        &w5,
        None,
        &[(0xFF42, b"{\"future_v6_hint\":\"skip_me_safely\"}")],
    )
    .unwrap();
    fs::write(dir.join("v5_tlv_versioned.ouranix"), &v5_bytes).unwrap();
}

#[test]
fn test_ouranix_format_migration_matrix_v1_through_v5() {
    let dir = fixtures_dir();
    let assets = assets_dir();

    // --- v1: OUR2 legacy ---
    let b1 = fs::read(dir.join("v1_our2_legacy.ouranix")).expect("read v1 fixture");
    assert_eq!(inspect_ovz_format_version(&b1).unwrap(), 1);
    validate_ovz_bytes_integrity(&b1).expect("v1 integrity");
    let mut w1 = World::new(&assets);
    assert_eq!(decode_world_ovz(&mut w1, &b1).expect("decode v1"), 2);
    assert_eq!(w1.name, "compat_v1_our2");
    assert_eq!(w1.spawn, [2, 65, 2]);
    assert_eq!(
        w1.palette.vis(w1.get_id(0, 64, 0)).base_name,
        "stone_bricks"
    );
    assert_eq!(
        w1.palette.vis(w1.get_id(1, 64, 0)).full_spec,
        "minecraft:oak_stairs[facing=north,half=bottom]"
    );

    // --- v2: OUR3 minimal (biomes, 0 optional tails) ---
    let b2 = fs::read(dir.join("v2_our3_minimal.ouranix")).expect("read v2 fixture");
    assert_eq!(inspect_ovz_format_version(&b2).unwrap(), 3);
    validate_ovz_bytes_integrity(&b2).expect("v2 integrity");
    let mut w2 = World::new(&assets);
    assert_eq!(decode_world_ovz(&mut w2, &b2).expect("decode v2"), 2);
    assert_eq!(w2.name, "compat_v2_our3_minimal");
    assert!(
        w2.biome_palette
            .iter()
            .any(|b| b == "minecraft:cherry_grove")
    );
    assert!(w2.block_entities.is_empty());

    // --- v3: OUR3 entities + 1.20.1 version + custom heads (v1.0.10 era, 5 tails) ---
    let b3 = fs::read(dir.join("v3_our3_entities_heads.ouranix")).expect("read v3 fixture");
    assert_eq!(inspect_ovz_format_version(&b3).unwrap(), 3);
    validate_ovz_bytes_integrity(&b3).expect("v3 integrity");
    let mut w3 = World::new(&assets);
    assert_eq!(decode_world_ovz(&mut w3, &b3).expect("decode v3"), 3);
    assert_eq!(w3.mc_version, McVersion::V1_20_1);
    assert_eq!(w3.mod_loader, "forge");
    assert_eq!(
        w3.palette.vis(w3.get_id(0, 64, 0)).full_spec,
        "minecraft:grass"
    );
    assert_eq!(
        w3.palette.vis(w3.get_id(1, 64, 0)).full_spec,
        "minecraft:chain[axis=y]"
    );
    assert_eq!(
        w3.block_entities.get(&(2, 64, 0)).unwrap().front_lines[0],
        "Compat v3"
    );
    assert_eq!(w3.annotations.len(), 1);
    assert_eq!(w3.annotations[0].id, "pin-v3");
    assert_eq!(w3.display_entities.len(), 1);
    assert_eq!(w3.display_entities[0].text, "Compat Banner");
    assert!(w3.embedded_custom_heads.contains_key("compat_lantern"));

    // --- v4: OUR3 full 9 tails (v1.6.x) ---
    let b4 = fs::read(dir.join("v4_our3_parts_variants_refspec.ouranix")).expect("read v4 fixture");
    assert_eq!(inspect_ovz_format_version(&b4).unwrap(), 3);
    validate_ovz_bytes_integrity(&b4).expect("v4 integrity");
    let mut w4 = World::new(&assets);
    assert_eq!(decode_world_ovz(&mut w4, &b4).expect("decode v4"), 3);
    assert_eq!(w4.mc_version, McVersion::V1_20_1);
    assert_eq!(w4.mod_loader, "forge");
    assert_eq!(
        w4.block_entities
            .get(&(3, 64, 0))
            .unwrap()
            .raw_id
            .as_deref(),
        Some("create:gearbox")
    );
    assert_eq!(w4.vanilla_entities.len(), 1);
    assert_eq!(w4.vanilla_entities[0].id, "frame-v4");
    assert!(w4.parts.contains_key("main_hall"));
    assert_eq!(w4.active_variant_id.as_deref(), Some("var_a"));
    assert_eq!(w4.variants.len(), 1);
    let rs4 = w4.refspec.as_ref().expect("v4 refspec");
    assert_eq!(rs4.bays, Some(5));
    assert!(!rs4.refspec_sha256.is_empty());

    // --- v5: OUR4 explicit formatVersion=5 + Tagged TLV + forward unknown tag skip ---
    let b5 = fs::read(dir.join("v5_tlv_versioned.ouranix")).expect("read v5 fixture");
    assert_eq!(&b5[0..4], b"OUR4");
    assert_eq!(
        inspect_ovz_format_version(&b5).unwrap(),
        OVZ_FORMAT_VERSION_V5
    );
    validate_ovz_bytes_integrity(&b5).expect("v5 integrity");
    let mut w5 = World::new(&assets);
    assert_eq!(decode_world_ovz(&mut w5, &b5).expect("decode v5"), 3);
    assert_eq!(w5.name, "compat_v5_tlv_versioned");
    assert_eq!(w5.mc_version, McVersion::V1_20_1);
    assert_eq!(w5.mod_loader, "forge");
    assert_eq!(
        w5.palette.vis(w5.get_id(0, 64, 0)).full_spec,
        "minecraft:grass"
    );
    assert_eq!(w5.block_entities.len(), 2);
    assert_eq!(w5.annotations.len(), 1);
    assert_eq!(w5.display_entities.len(), 1);
    assert!(w5.embedded_custom_heads.contains_key("compat_lantern"));
    assert_eq!(w5.vanilla_entities.len(), 1);
    assert!(w5.parts.contains_key("main_hall"));
    assert_eq!(w5.variants.len(), 1);
    assert_eq!(w5.refspec.as_ref().unwrap().bays, Some(5));

    // --- Lossless re-save & reload roundtrip across BOTH OUR3 and OUR4 v5 for all 5 decoded worlds ---
    for (label, src) in [
        ("v1", &w1),
        ("v2", &w2),
        ("v3", &w3),
        ("v4", &w4),
        ("v5", &w5),
    ] {
        for (enc_label, encoded) in [
            ("OUR3", encode_world_ovz(src).expect("re-encode OUR3")),
            (
                "OUR4_v5",
                encode_world_ovz_v5(src, None).expect("re-encode OUR4 v5"),
            ),
        ] {
            validate_ovz_bytes_integrity(&encoded)
                .unwrap_or_else(|e| panic!("{label}->{enc_label} integrity failed: {e}"));
            let mut dst = World::new(&assets);
            decode_world_ovz(&mut dst, &encoded)
                .unwrap_or_else(|e| panic!("{label}->{enc_label} reload failed: {e}"));
            assert_eq!(dst.name, src.name, "{label}->{enc_label} name");
            assert_eq!(dst.spawn, src.spawn, "{label}->{enc_label} spawn");
            assert_eq!(
                dst.mc_version, src.mc_version,
                "{label}->{enc_label} mc_version"
            );
            assert_eq!(
                dst.mod_loader, src.mod_loader,
                "{label}->{enc_label} mod_loader"
            );
            assert_eq!(
                dst.block_entities.len(),
                src.block_entities.len(),
                "{label}->{enc_label} block_entities"
            );
            assert_eq!(
                dst.annotations.len(),
                src.annotations.len(),
                "{label}->{enc_label} annotations"
            );
            assert_eq!(
                dst.display_entities.len(),
                src.display_entities.len(),
                "{label}->{enc_label} display_entities"
            );
            assert_eq!(
                dst.embedded_custom_heads.len(),
                src.embedded_custom_heads.len(),
                "{label}->{enc_label} embedded_custom_heads"
            );
            assert_eq!(
                dst.vanilla_entities.len(),
                src.vanilla_entities.len(),
                "{label}->{enc_label} vanilla_entities"
            );
            assert_eq!(
                dst.parts.len(),
                src.parts.len(),
                "{label}->{enc_label} parts"
            );
            assert_eq!(
                dst.variants.len(),
                src.variants.len(),
                "{label}->{enc_label} variants"
            );
            assert_eq!(dst.refspec, src.refspec, "{label}->{enc_label} refspec");
        }
    }
}

#[test]
fn test_ouranix_corrupt_truncated_and_unknown_future_versions_return_clean_errors() {
    let assets = assets_dir();
    let mut w = World::new(&assets);

    // 1. Too small
    let err_small = decode_world_ovz(&mut w, b"OUR3").unwrap_err();
    assert!(
        err_small.contains("too small") || err_small.contains("small"),
        "{err_small}"
    );

    // 2. Unknown future magic `OUR9`
    let err_magic = decode_world_ovz(&mut w, b"OUR9\x00\x00\x00\x00\x78\x9c\x03\x00").unwrap_err();
    assert!(
        err_magic.contains("Unsupported .ouranix snapshot magic"),
        "{err_magic}"
    );

    // 3. Future `OUR4` formatVersion = 99
    let mut future_v99 = Vec::new();
    future_v99.extend_from_slice(b"OUR4");
    future_v99.extend_from_slice(&99u16.to_le_bytes());
    future_v99.extend_from_slice(&0u16.to_le_bytes());
    future_v99.extend_from_slice(&[0x78, 0x9c, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01]);
    let err_ver = decode_world_ovz(&mut w, &future_v99).unwrap_err();
    assert!(
        err_ver.contains("Unsupported .ouranix OUR4 formatVersion 99"),
        "{err_ver}"
    );
    assert!(validate_ovz_bytes_integrity(&future_v99).is_err());

    // 4. Truncated zlib stream in OUR4 v5
    let src = build_fixture_world_v4();
    let valid_v5 = encode_world_ovz_v5(&src, None).unwrap();
    let truncated = &valid_v5[..valid_v5.len() / 2];
    assert!(decode_world_ovz(&mut w, truncated).is_err());
    assert!(validate_ovz_bytes_integrity(truncated).is_err());

    // 5. Truncated TLV payload inside valid zlib stream
    let mut raw_bad_tlv = encode_legacy_core(&src, true);
    raw_bad_tlv.extend_from_slice(&1u32.to_le_bytes()); // 1 TLV
    raw_bad_tlv.extend_from_slice(&OVZ_TLV_BLOCK_ENTITIES.to_le_bytes());
    raw_bad_tlv.extend_from_slice(&9999u32.to_le_bytes()); // claims 9999 bytes
    raw_bad_tlv.extend_from_slice(b"short");
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::fast());
    enc.write_all(&raw_bad_tlv).unwrap();
    let comp = enc.finish().unwrap();
    let mut bad_v5 = Vec::new();
    bad_v5.extend_from_slice(b"OUR4");
    bad_v5.extend_from_slice(&OVZ_FORMAT_VERSION_V5.to_le_bytes());
    bad_v5.extend_from_slice(&0u16.to_le_bytes());
    bad_v5.extend_from_slice(&comp);
    let err_tlv = decode_world_ovz(&mut w, &bad_v5).unwrap_err();
    assert!(err_tlv.contains("Truncated OUR4 v5 TLV"), "{err_tlv}");

    // Unused tag constants compile-check
    let _ = (
        OVZ_TLV_ANNOTATIONS,
        OVZ_TLV_DISPLAY_ENTITIES,
        OVZ_TLV_VERSION_META,
        OVZ_TLV_EMBEDDED_HEADS,
    );
}
