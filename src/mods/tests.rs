use super::*;
use std::io::Write;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

fn make_solid_png(r: u8, g: u8, b: u8, a: u8) -> Vec<u8> {
    let mut rgba = vec![0u8; 16 * 16 * 4];
    for px in rgba.as_chunks_mut::<4>().0 {
        px[0] = r;
        px[1] = g;
        px[2] = b;
        px[3] = a;
    }
    let mut out = Vec::new();
    PngEncoder::new(&mut out)
        .write_image(&rgba, 16, 16, ColorType::Rgba8.into())
        .unwrap();
    out
}

#[test]
fn test_mod_jar_parser_synthetic_and_decocraft() {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp_mods = std::env::temp_dir().join(format!("ouranix_mod_test_{}", now_unix()));
    let _ = fs::remove_dir_all(&tmp_mods);

    let mut reg = ModRegistry::init(assets, tmp_mods.clone());
    let base_n = reg.tiles.len();

    // 1. Build a synthetic NeoForge architectural mod JAR in memory
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zw = ZipWriter::new(&mut cursor);
        let opt = SimpleFileOptions::default();
        zw.start_file("META-INF/neoforge.mods.toml", opt).unwrap();
        zw.write_all(b"[[mods]]\nmodId=\"aetherarch\"\ndisplayName=\"Aether Architecture\"\nversion=\"1.2.0\"\n[[dependencies.aetherarch]]\nmodId=\"minecraft\"\nversionRange=\"[1.21.1,1.22)\"\n").unwrap();
        zw.start_file("assets/aetherarch/lang/zh_cn.json", opt)
            .unwrap();
        zw.write_all(r#"{"block.aetherarch.gilded_pillar":"鎏金柱","block.aetherarch.azure_lantern":"苍蓝宫灯"}"#.as_bytes()).unwrap();
        zw.start_file("assets/aetherarch/blockstates/gilded_pillar.json", opt)
            .unwrap();
        zw.write_all(br#"{"variants":{"axis=y":{"model":"aetherarch:block/gilded_pillar"},"axis=x":{"model":"aetherarch:block/gilded_pillar","x":90}}}"#).unwrap();
        zw.start_file("assets/aetherarch/blockstates/azure_lantern.json", opt)
            .unwrap();
        zw.write_all(br#"{"variants":{"hanging=false":{"model":"aetherarch:block/azure_lantern"},"hanging=true":{"model":"aetherarch:block/azure_lantern"}}}"#).unwrap();
        zw.start_file("assets/aetherarch/models/block/gilded_pillar.json", opt)
            .unwrap();
        zw.write_all(br#"{"parent":"minecraft:block/cube_column","textures":{"end":"aetherarch:block/gilded_top","side":"aetherarch:block/gilded_side"}}"#).unwrap();
        zw.start_file("assets/aetherarch/models/block/azure_lantern.json", opt)
            .unwrap();
        zw.write_all(br#"{"parent":"minecraft:block/template_lantern","textures":{"lantern":"aetherarch:block/azure_lantern"}}"#).unwrap();
        zw.start_file("assets/aetherarch/textures/block/gilded_top.png", opt)
            .unwrap();
        zw.write_all(&make_solid_png(235, 195, 70, 255)).unwrap();
        zw.start_file("assets/aetherarch/textures/block/gilded_side.png", opt)
            .unwrap();
        zw.write_all(&make_solid_png(210, 170, 50, 255)).unwrap();
        zw.start_file("assets/aetherarch/textures/block/azure_lantern.png", opt)
            .unwrap();
        zw.write_all(&make_solid_png(60, 200, 245, 255)).unwrap();
        zw.finish().unwrap();
    }
    let rep = reg
        .import_jar_bytes(&cursor.into_inner(), "aetherarch-1.2.0.jar")
        .unwrap();
    assert_eq!(rep.mod_info.mod_id, "aetherarch");
    assert_eq!(rep.mod_info.loader, "neoforge");
    assert!(
        rep.mod_info
            .compatible_mc_versions
            .contains(&"1.21.1".to_string())
    );
    assert_eq!(rep.blocks_added, 2);

    // 1b. Build a synthetic MC 1.20.1 Forge composite-model mod JAR!
    let mut cursor_f = Cursor::new(Vec::new());
    {
        let mut zw = ZipWriter::new(&mut cursor_f);
        let opt = SimpleFileOptions::default();
        zw.start_file("META-INF/mods.toml", opt).unwrap();
        zw.write_all(b"[[mods]]\nmodId=\"oldforge\"\ndisplayName=\"Old Forge Decor\"\nversion=\"1.0.0\"\n[[dependencies.oldforge]]\nmodId=\"forge\"\nversionRange=\"[47,)\"\n[[dependencies.oldforge]]\nmodId=\"minecraft\"\nversionRange=\"[1.20.1,1.21)\"\n").unwrap();
        zw.start_file("data/oldforge/tags/blocks/mineable/pickaxe.json", opt)
            .unwrap();
        zw.write_all(br#"{"values":["oldforge:bronze_arch"]}"#)
            .unwrap();
        zw.start_file("assets/oldforge/blockstates/bronze_arch.json", opt)
            .unwrap();
        zw.write_all(br#"{"variants":{"facing=north":{"model":"oldforge:block/bronze_arch"}}}"#)
            .unwrap();
        zw.start_file("assets/oldforge/models/block/bronze_arch.json", opt)
            .unwrap();
        zw.write_all(br#"{"loader":"forge:composite","children":{"base":{"textures":{"all":"oldforge:block/bronze_arch"}}}}"#).unwrap();
        zw.start_file("assets/oldforge/textures/block/bronze_arch.png", opt)
            .unwrap();
        zw.write_all(&make_solid_png(170, 122, 66, 255)).unwrap();
        zw.finish().unwrap();
    }
    let frep = reg
        .import_jar_bytes(&cursor_f.into_inner(), "oldforge-1.20.1-forge.jar")
        .unwrap();
    assert_eq!(frep.mod_info.loader, "forge");
    assert_eq!(
        frep.mod_info.compatible_mc_versions,
        vec!["1.20.1".to_string()]
    );
    assert!(reg.blocks.contains_key("oldforge:bronze_arch"));
    let ba = reg.blocks.get("oldforge:bronze_arch").unwrap();
    assert_eq!(ba.rgb, [170, 122, 66]);
    assert!(ba.categories.contains(&"pickaxe".to_string()));
    assert_eq!(rep.textures_added, 3);
    assert_eq!(frep.textures_added, 1);
    assert_eq!(reg.tiles.len(), base_n + 4);

    let gp = reg.blocks.get("aetherarch:gilded_pillar").unwrap();
    assert_eq!(gp.display_name_zh, "鎏金柱");
    assert_ne!(gp.top_tile, gp.side_tile);
    assert!(gp.properties.contains_key("axis"));

    let al = reg.blocks.get("aetherarch:azure_lantern").unwrap();
    assert!(al.emissive);
    assert_eq!(al.shape_hint, "lantern");

    let sr = reg.search_blocks(Some("aetherarch"), Some("鎏金"), None, Some("gold"), 20, 0);
    assert_eq!(sr["total_matched"].as_u64().unwrap(), 1);
    let gp_res = &sr["blocks"][0];
    assert!(gp_res["hex"].as_str().unwrap().starts_with('#'));
    assert!(gp_res["luma"].as_u64().unwrap() > 50);
    assert_eq!(gp_res["roughness"].as_str().unwrap(), "smooth");
    assert_eq!(gp_res["hollow_pct"].as_u64().unwrap(), 0);
    assert!(gp_res["visual"].as_str().unwrap().contains("hollow:0%"));

    let sr_lantern = reg.search_blocks(Some("aetherarch"), Some("lantern"), None, None, 10, 0);
    let al_res = &sr_lantern["blocks"][0];
    assert!(al_res["hollow_pct"].as_u64().unwrap() >= 50);
    assert!(al_res["visual"].as_str().unwrap().contains("emissive"));

    // 2. If user's real decocraft-3.0.9-1.21.11-fabric.jar is present on disk, stress-test it!
    let deco_path =
        Path::new(r"D:\Server\Others\Minecraft\Reference\decocraft-3.0.9-1.21.11-fabric.jar");
    if deco_path.is_file() {
        let deco_bytes = fs::read(deco_path).unwrap();
        let drep = reg
            .import_jar_bytes(&deco_bytes, "decocraft-3.0.9-1.21.11-fabric.jar")
            .unwrap();
        assert_eq!(drep.mod_info.mod_id, "decocraft");
        assert_eq!(drep.mod_info.loader, "fabric");
        assert!(
            drep.blocks_added > 3000,
            "Expected >3000 Decocraft blocks, got {}",
            drep.blocks_added
        );
        assert!(
            drep.textures_added > 2000,
            "Expected >2000 Decocraft textures, got {}",
            drep.textures_added
        );
        assert!(
            drep.atlas_grid_cols >= 64,
            "Atlas should dynamically expand for Decocraft!"
        );
        let ch = reg.blocks.get("decocraft:chandelier_medieval").unwrap();
        assert!(
            ch.emissive,
            "Decocraft medieval chandelier should be detected as emissive!"
        );
        assert!(ch.properties.contains_key("facing"));
        println!(
            "REAL DECOCRAFT TEST PASS: {} blocks, {} textures, atlas={}x{} ({}px) in {}ms!",
            drep.blocks_added,
            drep.textures_added,
            drep.atlas_grid_cols,
            drep.atlas_grid_cols,
            drep.atlas_px,
            drep.elapsed_ms
        );
    }

    let _ = fs::remove_dir_all(&tmp_mods);
}

#[test]
fn test_local_path_import_strictly_confined_with_io_guard() {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp_root = std::env::temp_dir().join(format!(
        "ouranix_mod_confinement_{}_{}",
        std::process::id(),
        now_unix()
    ));
    let _ = fs::remove_dir_all(&tmp_root);
    let mods_dir = tmp_root.join("mods");
    let outside_dir = tmp_root.join("outside");
    fs::create_dir_all(&outside_dir).unwrap();

    let mut reg = ModRegistry::init_with_auto_mc_jar(assets, mods_dir.clone(), false);

    // Build a minimal valid synthetic mod JAR
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zw = ZipWriter::new(&mut cursor);
        let opt = SimpleFileOptions::default();
        zw.start_file("META-INF/neoforge.mods.toml", opt).unwrap();
        zw.write_all(
            b"[[mods]]\nmodId=\"confinedmod\"\ndisplayName=\"Confined Mod\"\nversion=\"1.0.0\"\n",
        )
        .unwrap();
        zw.start_file("assets/confinedmod/blockstates/jade_tile.json", opt)
            .unwrap();
        zw.write_all(br#"{"variants":{"":{"model":"confinedmod:block/jade_tile"}}}"#)
            .unwrap();
        zw.start_file("assets/confinedmod/models/block/jade_tile.json", opt)
            .unwrap();
        zw.write_all(br#"{"parent":"minecraft:block/cube_all","textures":{"all":"confinedmod:block/jade_tile"}}"#)
            .unwrap();
        zw.start_file("assets/confinedmod/textures/block/jade_tile.png", opt)
            .unwrap();
        zw.write_all(&make_solid_png(70, 185, 130, 255)).unwrap();
        zw.finish().unwrap();
    }
    let jar_bytes = cursor.into_inner();

    // 1. Place identical JAR outside mods_dir -> MUST be rejected by absolute path & traversal
    let outside_jar = outside_dir.join("escape.jar");
    fs::write(&outside_jar, &jar_bytes).unwrap();
    assert!(
        reg.import_from_local_path(&outside_jar.to_string_lossy())
            .is_err(),
        "Absolute path outside mods/ must be rejected"
    );
    assert!(
        reg.import_from_local_path("../outside/escape.jar").is_err(),
        "Relative traversal ../ must be rejected"
    );
    assert!(
        reg.import_from_local_path("..\\outside\\escape.jar")
            .is_err(),
        "Windows backslash traversal must be rejected"
    );
    assert!(
        reg.import_from_local_path("CON.jar").is_err(),
        "Windows reserved device name must be rejected"
    );

    // 2. Non-archive file inside mods/ must be rejected
    fs::write(mods_dir.join("secret.txt"), b"not a jar").unwrap();
    assert!(
        reg.import_from_local_path("secret.txt").is_err(),
        "Non-.jar/.zip file inside mods/ must be rejected"
    );

    // 3. Valid single filename inside mods/ succeeds
    fs::write(mods_dir.join("confinedmod.jar"), &jar_bytes).unwrap();
    let reps = reg.import_from_local_path("confinedmod.jar").unwrap();
    assert_eq!(reps.len(), 1);
    assert_eq!(reps[0].mod_info.mod_id, "confinedmod");
    assert!(reg.blocks.contains_key("confinedmod:jade_tile"));

    // 4. "." rescans confined mods/ directory safely
    let reps_all = reg.import_from_local_path(".").unwrap();
    assert_eq!(reps_all.len(), 1);

    // 5. Resource pack local_path confinement
    let mut rp_cur = Cursor::new(Vec::new());
    {
        let mut zw = ZipWriter::new(&mut rp_cur);
        let opt = SimpleFileOptions::default();
        zw.start_file("pack.mcmeta", opt).unwrap();
        zw.write_all(br#"{"pack":{"pack_format":34,"description":"Confined RP"}}"#)
            .unwrap();
        zw.start_file("assets/minecraft/textures/block/stone.png", opt)
            .unwrap();
        zw.write_all(&make_solid_png(120, 125, 130, 255)).unwrap();
        zw.finish().unwrap();
    }
    let rp_bytes = rp_cur.into_inner();
    let outside_rp = outside_dir.join("escape_rp.zip");
    fs::write(&outside_rp, &rp_bytes).unwrap();
    assert!(
        reg.import_resource_pack_from_local_path(&outside_rp.to_string_lossy())
            .is_err(),
        "Absolute path outside resourcepacks/ must be rejected"
    );
    assert!(
        reg.import_resource_pack_from_local_path("../outside/escape_rp.zip")
            .is_err(),
        "Traversal outside resourcepacks/ must be rejected"
    );
    fs::write(reg.resourcepacks_dir.join("notes.txt"), b"nope").unwrap();
    assert!(
        reg.import_resource_pack_from_local_path("notes.txt")
            .is_err(),
        "Non-.zip/.jar file inside resourcepacks/ must be rejected"
    );
    fs::write(reg.resourcepacks_dir.join("confined_rp.zip"), &rp_bytes).unwrap();
    let rp_info = reg
        .import_resource_pack_from_local_path("confined_rp.zip")
        .unwrap();
    assert_eq!(rp_info.filename, "confined_rp.zip");

    let _ = fs::remove_dir_all(&tmp_root);
}

#[test]
fn test_mod_jar_disk_cache_sha256_invalidation_and_diagnostics() {
    let src_meta = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("assets")
        .join("atlas_meta.json");
    let tmp_root = std::env::temp_dir().join(format!(
        "ouranix_mod_cache_diag_{}_{}",
        std::process::id(),
        now_unix()
    ));
    let _ = fs::remove_dir_all(&tmp_root);
    let assets_dir = tmp_root.join("assets");
    let mods_dir = tmp_root.join("mods");
    fs::create_dir_all(&assets_dir).unwrap();
    fs::create_dir_all(&mods_dir).unwrap();
    fs::copy(&src_meta, assets_dir.join("atlas_meta.json")).unwrap();

    let write_diag_jar = |path: &Path, tex_rgb: [u8; 3]| {
        let f = fs::File::create(path).unwrap();
        let mut zw = ZipWriter::new(f);
        let opt = SimpleFileOptions::default();
        zw.start_file("META-INF/neoforge.mods.toml", opt).unwrap();
        zw.write_all(b"[[mods]]\nmodId=\"diagmod\"\ndisplayName=\"Diag Mod\"\nversion=\"1.0.0\"\n")
            .unwrap();
        // Block 1: healthy textured block
        zw.start_file("assets/diagmod/blockstates/ok_tile.json", opt)
            .unwrap();
        zw.write_all(br#"{"variants":{"":{"model":"diagmod:block/ok_tile"}}}"#)
            .unwrap();
        zw.start_file("assets/diagmod/models/block/ok_tile.json", opt)
            .unwrap();
        zw.write_all(
            br#"{"parent":"minecraft:block/cube_all","textures":{"all":"diagmod:block/ok_tile"}}"#,
        )
        .unwrap();
        zw.start_file("assets/diagmod/textures/block/ok_tile.png", opt)
            .unwrap();
        zw.write_all(&make_solid_png(tex_rgb[0], tex_rgb[1], tex_rgb[2], 255))
            .unwrap();
        // Block 2: missing texture + unsupported custom OBJ loader
        zw.start_file("assets/diagmod/blockstates/broken_obj.json", opt)
            .unwrap();
        zw.write_all(br#"{"variants":{"":{"model":"diagmod:block/broken_obj"}}}"#)
            .unwrap();
        zw.start_file("assets/diagmod/models/block/broken_obj.json", opt)
            .unwrap();
        zw.write_all(
            br#"{"loader":"neoforge:obj","textures":{"all":"diagmod:block/nonexistent_tex"}}"#,
        )
        .unwrap();
        zw.finish().unwrap();
    };

    let jar_path = mods_dir.join("diagmod.jar");
    write_diag_jar(&jar_path, [40, 180, 110]);

    // Cold load: parses JAR, writes disk cache, reports structured diagnostics
    let reg1 = ModRegistry::init_with_auto_mc_jar(assets_dir.clone(), mods_dir.clone(), false);
    assert!(!reg1.mod_cache_hit, "first cold load must be a cache miss");
    assert_eq!(reg1.atlas_mode(), "procedural_fallback");
    let d1 = reg1.atlas_diagnostics();
    assert_eq!(d1.atlas_mode, "procedural_fallback");
    assert!(!d1.mod_cache_hit);
    assert!(
        d1.unsupported_model_syntax
            .iter()
            .any(|s| s.contains("neoforge:obj")),
        "diagnostics must flag unsupported custom model loader: {:?}",
        d1.unsupported_model_syntax
    );
    assert!(
        d1.missing_textures
            .iter()
            .any(|s| s.contains("diagmod:block/nonexistent_tex"))
            || d1.missing_texture_count > d1.total_vanilla_blocks,
        "diagnostics must record missing mod texture"
    );
    assert!(
        d1.fallback_blocks.iter().any(|s| s == "diagmod:broken_obj")
            || d1.fallback_block_count > d1.total_vanilla_blocks,
        "diagnostics must record mod fallback block"
    );
    assert_eq!(
        reg1.blocks.get("diagmod:ok_tile").unwrap().rgb,
        [40, 180, 110]
    );
    assert!(mods_dir.join(MOD_CACHE_INDEX_FILE).is_file());
    assert!(mods_dir.join(MOD_CACHE_TILES_FILE).is_file());

    // Second cold start with unchanged JAR: MUST hit mod disk cache!
    let reg2 = ModRegistry::init_with_auto_mc_jar(assets_dir.clone(), mods_dir.clone(), false);
    assert!(reg2.mod_cache_hit, "unchanged mod JAR must hit disk cache");
    let d2 = reg2.atlas_diagnostics();
    assert!(d2.mod_cache_hit);
    assert_eq!(d2.unsupported_model_count, d1.unsupported_model_count);
    assert_eq!(
        reg2.blocks.get("diagmod:ok_tile").unwrap().rgb,
        [40, 180, 110]
    );

    // Mutate JAR contents (new color, same filename/approximate size/same second) -> SHA-256 invalidates cache!
    write_diag_jar(&jar_path, [220, 75, 45]);
    let reg3 = ModRegistry::init_with_auto_mc_jar(assets_dir, mods_dir, false);
    assert!(
        !reg3.mod_cache_hit,
        "modified mod JAR must invalidate cache via SHA-256"
    );
    assert_eq!(
        reg3.blocks.get("diagmod:ok_tile").unwrap().rgb,
        [220, 75, 45]
    );

    let _ = fs::remove_dir_all(&tmp_root);
}

#[test]
fn test_corrupt_jar_and_malformed_json_resilience() {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp_root = std::env::temp_dir().join(format!(
        "ouranix_mod_corrupt_{}_{}",
        std::process::id(),
        now_unix()
    ));
    let _ = fs::remove_dir_all(&tmp_root);
    let mods_dir = tmp_root.join("mods");
    fs::create_dir_all(&mods_dir).unwrap();

    let mut reg = ModRegistry::init_with_auto_mc_jar(assets, mods_dir, false);

    // 1. Empty / non-ZIP / truncated ZIP bytes must cleanly return Err without panicking
    assert!(reg.import_jar_bytes(&[], "empty.jar").is_err());
    assert!(
        reg.import_jar_bytes(b"definitely not a zip", "bad.jar")
            .is_err()
    );
    assert!(
        reg.import_jar_bytes(&[0x50, 0x4b, 0x03, 0x04, 0x14], "trunc.jar")
            .is_err()
    );

    // 2. Valid ZIP containing corrupt fabric.mod.json + corrupt blockstate/model JSON + one healthy block
    let mut cur = Cursor::new(Vec::new());
    {
        let mut zw = ZipWriter::new(&mut cur);
        let opt = SimpleFileOptions::default();
        zw.start_file("fabric.mod.json", opt).unwrap();
        zw.write_all(b"{invalid_json!!!").unwrap();
        zw.start_file("assets/brokencraft/blockstates/corrupt_bs.json", opt)
            .unwrap();
        zw.write_all(b"{{not valid json").unwrap();
        zw.start_file("assets/brokencraft/blockstates/good_tile.json", opt)
            .unwrap();
        zw.write_all(br#"{"variants":{"":{"model":"brokencraft:block/good_tile"}}}"#)
            .unwrap();
        zw.start_file("assets/brokencraft/models/block/good_tile.json", opt)
            .unwrap();
        zw.write_all(
            br#"{"parent":"minecraft:block/cube_all","textures":{"all":"brokencraft:block/good_tile"}}"#,
        )
        .unwrap();
        zw.start_file("assets/brokencraft/textures/block/good_tile.png", opt)
            .unwrap();
        zw.write_all(&make_solid_png(95, 145, 200, 255)).unwrap();
        zw.finish().unwrap();
    }
    let rep = reg
        .import_jar_bytes(&cur.into_inner(), "brokencraft-0.1.jar")
        .expect("valid ZIP with partial malformed JSON must still import healthy blocks");
    assert!(reg.blocks.contains_key("brokencraft:good_tile"));
    assert_eq!(reg.blocks["brokencraft:good_tile"].rgb, [95, 145, 200]);
    assert!(rep.blocks_added >= 1);

    let _ = fs::remove_dir_all(&tmp_root);
}

#[test]
fn test_fabric_multipart_blockstate_and_search_pagination() {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp_root = std::env::temp_dir().join(format!(
        "ouranix_mod_fabric_mp_{}_{}",
        std::process::id(),
        now_unix()
    ));
    let _ = fs::remove_dir_all(&tmp_root);
    let mods_dir = tmp_root.join("mods");
    fs::create_dir_all(&mods_dir).unwrap();

    let mut reg = ModRegistry::init_with_auto_mc_jar(assets, mods_dir, false);

    let mut cur = Cursor::new(Vec::new());
    {
        let mut zw = ZipWriter::new(&mut cur);
        let opt = SimpleFileOptions::default();
        zw.start_file("fabric.mod.json", opt).unwrap();
        zw.write_all(
            br#"{"schemaVersion":1,"id":"fabdecor","version":"2.3.4","name":"Fabric Decor","depends":{"minecraft":"~1.21.11"}}"#,
        )
        .unwrap();
        // Block 1: multipart fence/lattice blockstate
        zw.start_file("assets/fabdecor/blockstates/iron_lattice.json", opt)
            .unwrap();
        zw.write_all(
            br#"{"multipart":[{"apply":{"model":"fabdecor:block/iron_lattice_post"}},{"when":{"north":"true"},"apply":{"model":"fabdecor:block/iron_lattice_post"}}]}"#,
        )
        .unwrap();
        zw.start_file("assets/fabdecor/models/block/iron_lattice_post.json", opt)
            .unwrap();
        zw.write_all(
            br#"{"parent":"minecraft:block/cube_all","textures":{"all":"fabdecor:block/iron_lattice"}}"#,
        )
        .unwrap();
        zw.start_file("assets/fabdecor/textures/block/iron_lattice.png", opt)
            .unwrap();
        zw.write_all(&make_solid_png(75, 82, 92, 255)).unwrap();

        // Block 2: translucent cyan glass
        zw.start_file("assets/fabdecor/blockstates/teal_glass.json", opt)
            .unwrap();
        zw.write_all(br#"{"variants":{"":{"model":"fabdecor:block/teal_glass"}}}"#)
            .unwrap();
        zw.start_file("assets/fabdecor/models/block/teal_glass.json", opt)
            .unwrap();
        zw.write_all(
            br#"{"parent":"minecraft:block/cube_all","textures":{"all":"fabdecor:block/teal_glass"}}"#,
        )
        .unwrap();
        zw.start_file("assets/fabdecor/textures/block/teal_glass.png", opt)
            .unwrap();
        zw.write_all(&make_solid_png(40, 200, 190, 128)).unwrap();

        // Block 3: solid warm brick
        zw.start_file("assets/fabdecor/blockstates/terracotta_masonry.json", opt)
            .unwrap();
        zw.write_all(br#"{"variants":{"":{"model":"fabdecor:block/terracotta_masonry"}}}"#)
            .unwrap();
        zw.start_file("assets/fabdecor/models/block/terracotta_masonry.json", opt)
            .unwrap();
        zw.write_all(
            br#"{"parent":"minecraft:block/cube_all","textures":{"all":"fabdecor:block/terracotta_masonry"}}"#,
        )
        .unwrap();
        zw.start_file("assets/fabdecor/textures/block/terracotta_masonry.png", opt)
            .unwrap();
        zw.write_all(&make_solid_png(185, 92, 64, 255)).unwrap();
        zw.finish().unwrap();
    }

    let rep = reg
        .import_jar_bytes(&cur.into_inner(), "fabdecor-2.3.4.jar")
        .unwrap();
    assert_eq!(rep.mod_info.mod_id, "fabdecor");
    assert_eq!(rep.mod_info.loader, "fabric");
    assert_eq!(rep.blocks_added, 3);
    assert!(reg.blocks.contains_key("fabdecor:iron_lattice"));
    assert!(reg.blocks["fabdecor:teal_glass"].transparent);
    assert!(!reg.blocks["fabdecor:terracotta_masonry"].transparent);

    // Verify search pagination (limit=2, offset=0 then offset=2) covers all 3 without duplicates
    let p0 = reg.search_blocks(Some("fabdecor"), None, None, None, 2, 0);
    let p1 = reg.search_blocks(Some("fabdecor"), None, None, None, 2, 2);
    assert_eq!(p0["total_matched"].as_u64().unwrap(), 3);
    let b0 = p0["blocks"].as_array().unwrap();
    let b1 = p1["blocks"].as_array().unwrap();
    assert_eq!(b0.len(), 2);
    assert_eq!(b1.len(), 1);
    let ids: std::collections::HashSet<&str> = b0
        .iter()
        .chain(b1.iter())
        .filter_map(|v| v["id"].as_str())
        .collect();
    assert_eq!(ids.len(), 3);

    let _ = fs::remove_dir_all(&tmp_root);
}

#[test]
fn test_corrupt_resource_pack_rejected_cleanly() {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp_root = std::env::temp_dir().join(format!(
        "ouranix_rp_corrupt_{}_{}",
        std::process::id(),
        now_unix()
    ));
    let _ = fs::remove_dir_all(&tmp_root);
    let mods_dir = tmp_root.join("mods");
    fs::create_dir_all(&mods_dir).unwrap();

    let mut reg = ModRegistry::init_with_auto_mc_jar(assets, mods_dir, false);
    fs::write(
        reg.resourcepacks_dir.join("broken_pack.zip"),
        b"not a zip archive",
    )
    .unwrap();
    assert!(
        reg.import_resource_pack_from_local_path("broken_pack.zip")
            .is_err(),
        "Corrupt resource pack ZIP must return Err without panicking"
    );

    let _ = fs::remove_dir_all(&tmp_root);
}
