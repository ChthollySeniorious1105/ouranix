use super::*;
use crate::world::{BlockEntityData, DisplayEntity};

#[test]
fn test_asset_library_full_workshop_workflow() {
    let assets_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp = std::env::temp_dir().join("ouranix_test_v010_library");
    let _ = fs::remove_dir_all(&tmp);
    let lib_dir = tmp.join("library");
    let exp_dir = tmp.join("exports");
    fs::create_dir_all(&lib_dir).unwrap();
    fs::create_dir_all(&exp_dir).unwrap();

    let mut lib = AssetLibrary::init(lib_dir.clone(), assets_dir.clone(), None);

    // 1. Build a modular 5x3x3 wall segment with oak stairs, sign BlockEntity & text DisplayEntity!
    let mut w = World::new(&assets_dir);
    let oak = w.palette.get_or_insert("oak_planks");
    let stair = w
        .palette
        .get_or_insert("oak_stairs[facing=north,half=bottom]");
    let sign = w.palette.get_or_insert("oak_sign[rotation=4]");
    for x in 10..=14 {
        w.set_id(x, 64, 10, oak);
        w.set_id(x, 65, 10, oak);
        w.set_id(x, 66, 10, stair);
    }
    w.set_id(12, 65, 11, sign);
    w.set_block_entity(
        12,
        65,
        11,
        BlockEntityData {
            kind: "sign".into(),
            front_lines: vec!["Wall".into(), "Mod".into(), String::new(), String::new()],
            back_lines: vec![String::new(); 4],
            text_color: "black".into(),
            glowing: false,
            patterns: Vec::new(),
            items: Vec::new(),
            custom_name: None,
            skull: None,
            align_items_to_bottom: false,
            copycat: None,
            ..Default::default()
        },
    );
    w.push_display_entity(DisplayEntity {
        id: "de-wall-1".into(),
        kind: "block_display".into(),
        pos: [12.5, 67.0, 10.5],
        scale: [0.5, 0.5, 0.5],
        yaw: 0.0,
        pitch: 0.0,
        roll: 0.0,
        translation: [0.0, 0.0, 0.0],
        block_spec: "minecraft:oak_planks".into(),
        item_id: String::new(),
        text: String::new(),
        text_color: "white".into(),
        bold: false,
        background: 0x40000000,
        billboard: "fixed".into(),
        bright: true,
        view_range: 2.0,
        glow_color: None,
        tag: "mod".into(),
    });

    let saved = lib
        .save_from_world(
            &w,
            [10, 64, 10, 14, 66, 11],
            SaveAssetParams {
                id: Some("wall_seg".into()),
                name: "Oak Wall Segment".into(),
                category: "modular".into(),
                tree_path: Some("modular_kits/medieval_walls".into()),
                tags: vec!["medieval".into(), "wall".into()],
                description: "5-wide modular wall".into(),
                anchor: Some([2, 0, 0]),
                facing: Some("north".into()),
                sockets: vec![
                    AssetSocket {
                        name: "west".into(),
                        pos: [0, 0, 0],
                        dir: "west".into(),
                        kind: "wall".into(),
                    },
                    AssetSocket {
                        name: "east".into(),
                        pos: [4, 0, 0],
                        dir: "east".into(),
                        kind: "wall".into(),
                    },
                ],
                trim_air: true,
            },
            None,
        )
        .unwrap();
    assert_eq!(saved.id, "wall_seg");
    assert_eq!(saved.size, [5, 3, 2]);
    assert_eq!(saved.block_entities_count, 1);
    assert_eq!(saved.display_entities_count, 1);
    assert!(saved.has_thumbnail && lib.thumb_path("wall_seg").is_file());

    // 2. Search + visual Contact Sheet PNG
    let found = lib.search(&AssetSearchQuery {
        category: Some("modular".into()),
        tags: vec!["wall".into()],
        has_sockets: true,
        ..Default::default()
    });
    assert_eq!(found.len(), 1);
    let (sheet_png, legend) = lib.render_contact_sheet(&["wall_seg".into()]).unwrap();
    assert_eq!(&sheet_png[..4], b"\x89PNG");
    assert_eq!(legend.len(), 1);

    // 3. Paste into fresh world with Wood Family Palette Remap (oak -> spruce), mirror_x, foundation & Undo!
    let mut dst = World::new(&assets_dir);
    let grass = dst.palette.get_or_insert("grass_block");
    for z in -10..=20 {
        for x in -10..=30 {
            dst.set_id(x, 60, z, grass);
        }
    }
    let mut remap = HashMap::new();
    remap.insert("wood:oak".into(), "spruce".into());
    let paste_opts = PasteAssetOptions {
        rotate_y: 0,
        mirror_x: true,
        mirror_z: false,
        use_anchor: true,
        auto_ground: false,
        skip_air: true,
        palette_remap: remap.clone(),
        foundation_block: Some("stone_bricks".into()),
        foundation_max_drop: 8,
    };
    let (rep, _) = lib
        .paste_asset_into_world(
            &mut dst,
            "wall_seg",
            &[(2, 64, 0, 0)],
            &paste_opts,
            None,
            None,
        )
        .unwrap();
    assert_eq!(rep.blocks_placed, 16);
    assert_eq!(rep.block_entities_placed, 1);
    assert_eq!(rep.display_entities_placed, 1);
    assert!(
        rep.foundations_placed > 0,
        "Expected hillside foundation down to y=60"
    );
    assert_eq!(
        dst.palette.vis(dst.get_id(0, 64, 0)).base_name,
        "spruce_planks"
    );
    assert_eq!(
        dst.palette.vis(dst.get_id(0, 66, 0)).base_name,
        "spruce_stairs"
    );
    assert_eq!(
        dst.display_entities[0].block_spec,
        "minecraft:spruce_planks"
    );
    // Full-state Undo MUST remove blocks, BE, DE, AND foundations cleanly!
    assert!(dst.undo().is_some());
    assert_eq!(dst.get_id(0, 64, 0), 0);
    assert!(dst.block_entities.is_empty());
    assert!(dst.display_entities.is_empty());

    // 4. Modular Socket Snapping: place segment #1 at (0, 64, 0) unanchored, then snap segment #2 onto its east socket!
    let base_opts = PasteAssetOptions {
        use_anchor: false,
        palette_remap: remap.clone(),
        ..Default::default()
    };
    let (seg1, _) = lib
        .paste_asset_into_world(
            &mut dst,
            "wall_seg",
            &[(0, 64, 0, 0)],
            &base_opts,
            None,
            None,
        )
        .unwrap();
    let east_sock = seg1
        .sockets_world
        .iter()
        .find(|s| s.name == "east")
        .unwrap();
    assert_eq!(east_sock.pos, [4, 64, 0]);
    assert_eq!(east_sock.dir, "east");
    let (seg2, _) = lib
        .snap_asset_to_socket(
            &mut dst,
            "wall_seg",
            SnapSocketTarget {
                pos: east_sock.pos,
                dir_raw: &east_sock.dir,
                socket_name: Some("west"),
                socket_kind: None,
            },
            base_opts,
            None,
        )
        .unwrap();
    assert_eq!(
        seg2.bounds.unwrap()[0],
        5,
        "Snapped module must start flush at x=5"
    );
    assert_eq!(seg2.bounds.unwrap()[3], 9, "Snapped module must end at x=9");

    // 5. Multi-variant Poisson-disk natural scatter!
    let (scat_rep, _) = lib
        .scatter_assets_in_world(
            &mut dst,
            &["wall_seg".into()],
            &ScatterAssetsOpts {
                region: [-8, -8, 25, 18],
                min_spacing: 6,
                max_count: 5,
                random_rotate: true,
                random_mirror: false,
                max_slope: 4,
                exclude_water: true,
                allowed_biomes: &[],
                base_opts: &PasteAssetOptions::default(),
                seed: 42,
            },
            None,
        )
        .unwrap();
    assert!(scat_rep["placed_instances"].as_u64().unwrap() >= 2);

    // 6. Export .zip Asset Pack & re-import into a brand-new empty library!
    let (_fname, zip_path, cnt) = lib
        .export_pack_zip("medieval_kit", Some("modular"), None, &exp_dir)
        .unwrap();
    assert_eq!(cnt, 1);
    let zip_bytes = fs::read(&zip_path).unwrap();
    let lib2_dir = tmp.join("library_reimp");
    let mut lib2 = AssetLibrary::init(lib2_dir, assets_dir, None);
    let reimp = lib2.import_pack_zip(&zip_bytes, None).unwrap();
    assert_eq!(reimp.len(), 1);
    assert_eq!(reimp[0].id, "wall_seg");
    assert_eq!(reimp[0].sockets.len(), 2);
    assert!(reimp[0].has_thumbnail);

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_v111_l3_study_library_cluster_induces_invariants() {
    let tmp = std::env::temp_dir().join(format!("ouranix_v111_study_lib_{}", now_unix()));
    let lib_dir = tmp.join("library");
    let assets_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut lib = AssetLibrary::init(lib_dir, assets_dir, None);
    let seeded = lib.install_starter_seeds(None, true).unwrap();
    assert!(seeded.len() >= 6);

    let (ids, rep) = lib.study_library_cluster(&AssetSearchQuery::default(), 4);
    assert_eq!(ids.len(), 4);
    assert_eq!(rep["paradigm"], "one_to_many_invariant_induction");
    assert!(
        rep["do_not_copy_protocol"]
            .as_str()
            .unwrap_or("")
            .contains("Do NOT clone")
    );
    assert!(
        rep["variation_axes"]["distinct_tree_paths"]
            .as_array()
            .unwrap()
            .len()
            >= 3
    );
    assert_eq!(rep["specimens"].as_array().unwrap().len(), 4);

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_sanitize_asset_id_and_tree_path_adversarial_inputs() {
    // Traversal paths & separators must never escape or contain path separators or ".."
    for raw in [
        "../../etc/passwd",
        "..\\..\\Windows\\System32\\cmd",
        "foo/bar/baz.litematic",
        "  Hello World!!  ",
        "",
        "   ",
        "a\0b",
    ] {
        let id = sanitize_asset_id(raw);
        assert!(
            !id.is_empty(),
            "Sanitized ID must never be empty for {raw:?}"
        );
        assert!(!id.contains('/'), "ID must not contain '/': {id}");
        assert!(!id.contains('\\'), "ID must not contain '\\': {id}");
        assert!(!id.contains(".."), "ID must not contain '..': {id}");
        assert!(!id.contains('\0'), "ID must not contain NUL: {id}");
        assert!(id.len() <= 65, "ID must be length-bounded: {id}");
    }

    // Windows reserved device names must be safely prefixed
    for res in ["CON", "PRN", "AUX", "NUL", "com1", "lpt9"] {
        let id = sanitize_asset_id(res);
        assert!(
            !crate::io_guard::is_windows_reserved_name(&id),
            "Reserved name {res} remained reserved after sanitize: {id}"
        );
    }

    // Extremely long name clamps to <= 64 chars
    let long_id = sanitize_asset_id(&"x".repeat(200));
    assert_eq!(long_id.len(), 64);

    // Tree path normalization strips traversal / caps depth to 5 segments
    let tp = normalize_tree_path("a/b/c/d/e/f/g", "fallback");
    assert_eq!(tp.split('/').count(), 5);
    assert_eq!(normalize_tree_path("///   ", "Prop Kit"), "prop_kit");
}

#[test]
fn test_apply_palette_remap_families_and_copper_oxidation() {
    let mut remap = HashMap::new();
    remap.insert("wood:oak".into(), "dark_oak".into());
    remap.insert("color:white".into(), "cyan".into());
    remap.insert("stone:stone_brick".into(), "deepslate_brick".into());
    remap.insert("copper:copper".into(), "oxidized".into());
    remap.insert("cobblestone".into(), "mossy_cobblestone".into());

    // Wood family preserves stripped prefix & blockstate properties
    assert_eq!(
        apply_palette_remap("minecraft:stripped_oak_log[axis=y]", &remap),
        "minecraft:stripped_dark_oak_log[axis=y]"
    );
    assert_eq!(
        apply_palette_remap("minecraft:oak_stairs[facing=north,half=bottom]", &remap),
        "minecraft:dark_oak_stairs[facing=north,half=bottom]"
    );
    // Color & stone & exact block swaps
    assert_eq!(
        apply_palette_remap("minecraft:white_concrete", &remap),
        "minecraft:cyan_concrete"
    );
    assert_eq!(
        apply_palette_remap("minecraft:stone_brick_wall[north=low]", &remap),
        "minecraft:deepslate_brick_wall[north=low]"
    );
    assert_eq!(
        apply_palette_remap("minecraft:cobblestone", &remap),
        "minecraft:mossy_cobblestone"
    );
    // Copper oxidation family transforms copper blocks & waxed copper but NEVER ores/raw blocks
    assert_eq!(
        apply_palette_remap("minecraft:copper_block", &remap),
        "minecraft:oxidized_copper"
    );
    assert_eq!(
        apply_palette_remap("minecraft:waxed_cut_copper_stairs[facing=east]", &remap),
        "minecraft:waxed_oxidized_cut_copper_stairs[facing=east]"
    );
    assert_eq!(
        apply_palette_remap("minecraft:copper_ore", &remap),
        "minecraft:copper_ore"
    );
    assert_eq!(
        apply_palette_remap("minecraft:raw_copper_block", &remap),
        "minecraft:raw_copper_block"
    );
}

#[test]
fn test_library_rescan_corrupt_files_and_delete_lifecycle() {
    let assets_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp = std::env::temp_dir().join(format!(
        "ouranix_lib_rescan_{}_{}",
        std::process::id(),
        now_unix()
    ));
    let _ = fs::remove_dir_all(&tmp);
    let lib_dir = tmp.join("library");
    fs::create_dir_all(&lib_dir).unwrap();

    let mut lib = AssetLibrary::init(lib_dir.clone(), assets_dir.clone(), None);
    let mut w = World::new_with_auto_mc_jar(&assets_dir, false);
    let sb = w.palette.get_or_insert("stone_bricks");
    w.set_id(0, 64, 0, sb);
    w.set_id(1, 64, 0, sb);
    let saved = lib
        .save_from_world(
            &w,
            [0, 64, 0, 1, 64, 0],
            SaveAssetParams {
                id: Some("valid_pillar".into()),
                name: "Valid Pillar".into(),
                category: "structural".into(),
                trim_air: true,
                ..Default::default()
            },
            None,
        )
        .unwrap();
    assert_eq!(saved.id, "valid_pillar");

    // Inject corrupt meta JSON, orphan meta without .litematic, and corrupt bare .litematic
    fs::write(lib_dir.join("corrupt.meta.json"), b"{not json").unwrap();
    let orphan_meta = serde_json::to_string(&saved)
        .unwrap()
        .replace("valid_pillar", "orphan_asset");
    fs::write(lib_dir.join("orphan_asset.meta.json"), orphan_meta).unwrap();
    fs::write(lib_dir.join("broken_drop.litematic"), b"garbage bytes").unwrap();

    // Fresh init/rescan MUST survive all corrupt entries and index only the valid asset
    let mut lib2 = AssetLibrary::init(lib_dir.clone(), assets_dir, None);
    assert_eq!(lib2.index.len(), 1);
    assert!(lib2.get("valid_pillar").is_some());
    assert!(lib2.get("orphan_asset").is_none());

    // Delete removes all 3 backing files and returns false on repeat / nonexistent
    assert!(lib2.delete("valid_pillar").unwrap());
    assert!(!lib2.delete("valid_pillar").unwrap());
    assert!(!lib2.delete("does_not_exist").unwrap());
    assert!(!lib2.litematic_path("valid_pillar").exists());
    assert!(!lib2.meta_path("valid_pillar").exists());
    assert!(!lib2.thumb_path("valid_pillar").exists());

    let _ = fs::remove_dir_all(&tmp);
}
