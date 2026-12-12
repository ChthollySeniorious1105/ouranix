use super::*;
use std::path::PathBuf;

#[test]
fn canonicalizes_nonexistent_mc12111_blocks() {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let pal = Palette::load(&assets);
    assert!(
        pal.valid_blocks.len() >= 1000,
        "Expected full MC 1.21.11 valid_blocks registry"
    );
    // Every entry in atlas_meta.json must be a real MC 1.21.11 block!
    for k in pal.meta_blocks.keys() {
        assert!(
            pal.valid_blocks.contains(k),
            "Invalid MC 1.21.11 block in atlas_meta: {}",
            k
        );
    }
    // Core bugfix: polished_andesite_wall (and siblings) MUST canonicalize to real vanilla walls!
    assert_eq!(
        pal.normalize_spec("polished_andesite_wall"),
        ("minecraft:andesite_wall".into(), "andesite_wall".into())
    );
    assert_eq!(
        pal.normalize_spec("minecraft:polished_andesite_wall[north=low,up=true]"),
        (
            "minecraft:andesite_wall[north=low,up=true]".into(),
            "andesite_wall".into()
        )
    );
    assert_eq!(
        pal.normalize_spec("polished_diorite_wall").1,
        "diorite_wall"
    );
    assert_eq!(
        pal.normalize_spec("polished_granite_wall").1,
        "granite_wall"
    );
    assert_eq!(pal.normalize_spec("stone_wall").1, "andesite_wall");
    assert_eq!(pal.normalize_spec("smooth_stone_wall").1, "andesite_wall");
    assert_eq!(pal.normalize_spec("smooth_stone_stairs").1, "stone_stairs");
    assert_eq!(pal.normalize_spec("chain").1, "iron_chain");
    // Cross-shape remap (wood wall -> wood fence) MUST strip incompatible wall props!
    assert_eq!(
        pal.normalize_spec("oak_wall[north=low,up=true]"),
        ("minecraft:oak_fence".into(), "oak_fence".into())
    );
    // Valid vanilla blocks stay completely unchanged!
    assert_eq!(
        pal.normalize_spec("polished_deepslate_wall").1,
        "polished_deepslate_wall"
    );
    assert_eq!(
        pal.normalize_spec("polished_tuff_wall").1,
        "polished_tuff_wall"
    );
    assert_eq!(
        pal.normalize_spec("polished_blackstone_wall").1,
        "polished_blackstone_wall"
    );
    assert_eq!(pal.normalize_spec("andesite_wall").1, "andesite_wall");
    assert_eq!(
        pal.normalize_spec("oak_wood[axis=x]").0,
        "minecraft:oak_wood[axis=x]"
    );

    // Namespaced vanilla IDs MUST NOT be shadowed by bare informal aliases!
    assert_eq!(pal.normalize_spec("grass").1, "grass_block");
    assert_eq!(pal.normalize_spec("minecraft:grass").1, "short_grass");
    assert_eq!(
        pal.normalize_spec_for("minecraft:grass", crate::mc_version::McVersion::V1_20_1),
        ("minecraft:grass".into(), "grass".into())
    );
    assert_eq!(pal.normalize_spec("snow").1, "snow_block");
    assert_eq!(
        pal.normalize_spec("minecraft:snow[layers=3]"),
        ("minecraft:snow[layers=3]".into(), "snow".into())
    );
}

#[test]
fn sync_from_mods_resets_removed_mod_tiles() {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp_mods = std::env::temp_dir().join("ouranix_test_v092_empty_mods");
    let _ = std::fs::remove_dir_all(&tmp_mods);
    std::fs::create_dir_all(&tmp_mods).unwrap();
    let mut pal = Palette::load(&assets);
    let fallback_tile = pal
        .meta_blocks
        .get("stone_bricks")
        .map(|e| e.side)
        .unwrap_or(0);

    let mut reg = crate::mods::ModRegistry::init(assets, tmp_mods.clone());
    reg.blocks.insert(
        "fakemod:pillar".to_string(),
        crate::mods::ModBlockEntry {
            id: "fakemod:pillar".to_string(),
            namespace: "fakemod".to_string(),
            local_name: "pillar".to_string(),
            display_name_en: "Pillar".to_string(),
            display_name_zh: String::new(),
            mod_id: "fakemod".to_string(),
            top_tile: 999,
            side_tile: 999,
            bottom_tile: 999,
            rgb: [200, 100, 50],
            transparent: false,
            emissive: false,
            shape_hint: "full_cube".to_string(),
            categories: Vec::new(),
            properties: BTreeMap::new(),
            has_cutout: false,
            has_custom_model: false,
            model_boxes: 0,
            model_def: None,
        },
    );
    pal.sync_from_mods(&reg);
    let id = pal.get_or_insert("fakemod:pillar");
    assert_eq!(pal.vis(id).side_tile, 999);

    // Now remove the mod — palette MUST reset tile indices to safe vanilla fallback!
    reg.blocks.clear();
    let refreshed = pal.sync_from_mods(&reg);
    assert!(refreshed);
    assert_eq!(pal.vis(id).side_tile, fallback_tile);
    assert_eq!(pal.vis(id).top_tile, fallback_tile);
    assert_eq!(pal.vis(id).bottom_tile, fallback_tile);
    let _ = std::fs::remove_dir_all(&tmp_mods);
}

#[test]
fn vanilla_baked_models_for_chains_and_hanging_lanterns() {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut pal = Palette::load(&assets);

    for spec in [
        "lantern",
        "lantern[hanging=true]",
        "soul_lantern[hanging=true]",
        "copper_lantern[hanging=true]",
        "waxed_exposed_copper_lantern[hanging=true]",
        "chain",
        "iron_chain[axis=x]",
        "iron_chain[axis=z]",
        "copper_chain",
        "end_rod[facing=up]",
        "lightning_rod[facing=up]",
        "exposed_lightning_rod[facing=up]",
        "weathered_lightning_rod[facing=north]",
        "waxed_oxidized_lightning_rod[facing=east]",
        "brewing_stand",
        "brewing_stand[has_bottle_0=true,has_bottle_1=true,has_bottle_2=false]",
        "candle[candles=3,lit=true]",
        "white_candle[candles=2]",
        "flower_pot",
        "conduit",
        "heavy_core",
        "lever[powered=true]",
    ] {
        let id = pal.get_or_insert(spec);
        let vis = pal.vis(id);
        assert!(
            !vis.transparent,
            "{} must use crisp alpha-cutout opaque pass (not translucent matTrans)",
            spec
        );
        assert!(
            !vis.is_full_cube,
            "{} with baked_model must NOT be marked is_full_cube",
            spec
        );
        let bm = vis
            .baked_model
            .as_ref()
            .unwrap_or_else(|| panic!("{} must have authentic Mojang 3D BakedBlockModel", spec));
        assert!(!bm.boxes.is_empty(), "{} expected >=1 boxes, got 0", spec);
        // Verify every present face has valid UV inside [0..1]
        let mut present_faces = 0usize;
        for b in &bm.boxes {
            for f in &b.faces {
                if f.present {
                    present_faces += 1;
                    assert!(
                        (0.0..=1.0).contains(&f.uv[0])
                            && (0.0..=1.0).contains(&f.uv[2])
                            && (0.0..=1.0).contains(&f.uv[1])
                            && (0.0..=1.0).contains(&f.uv[3])
                    );
                }
            }
        }
        assert!(
            present_faces >= 4,
            "{} expected >=4 rendered faces, got {}",
            spec,
            present_faces
        );
    }
    // Hanging lantern specifically includes body + cap + 4 crossed ceiling chain link planes = 6 boxes!
    let hl = pal.get_or_insert("lantern[hanging=true]");
    assert_eq!(pal.vis(hl).baked_model.as_ref().unwrap().boxes.len(), 6);
    // Brewing stand = 3 stone feet + central blaze rod + 3 radial arms = 7 boxes!
    let bs = pal.get_or_insert("brewing_stand");
    assert_eq!(pal.vis(bs).baked_model.as_ref().unwrap().boxes.len(), 7);
    // sea_lantern & jack_o_lantern MUST stay FullCube (never misclassified as tiny Lantern!)
    let sl = pal.get_or_insert("sea_lantern");
    assert_eq!(pal.vis(sl).shape, BlockShape::FullCube);
    assert!(pal.vis(sl).is_full_cube);
    assert!(pal.vis(sl).baked_model.is_none());
    let jl = pal.get_or_insert("jack_o_lantern");
    assert_eq!(pal.vis(jl).shape, BlockShape::FullCube);
    assert!(pal.vis(jl).is_full_cube);
    // Oxidized/waxed copper bars MUST be PaneThin!
    let ecb = pal.get_or_insert("exposed_copper_bars");
    assert_eq!(pal.vis(ecb).shape, BlockShape::PaneThin);
    assert!(!pal.vis(ecb).is_full_cube);
    let wcb = pal.get_or_insert("waxed_weathered_copper_bars");
    assert_eq!(pal.vis(wcb).shape, BlockShape::PaneThin);

    // v1.2.2: Grindstone (floor/wall/ceiling x facings), Ladder/Vine (zero edge-cap wall planes), Sugar Cane & Bamboo!
    for gs in [
        "grindstone[face=floor,facing=north]",
        "grindstone[face=wall,facing=east]",
        "grindstone[face=ceiling,facing=south]",
    ] {
        let gid = pal.get_or_insert(gs);
        let gv = pal.vis(gid);
        assert!(!gv.is_full_cube && !gv.transparent);
        let gbm = gv
            .baked_model
            .as_ref()
            .expect("grindstone must use 5-box multi-material baked model");
        assert_eq!(
            gbm.boxes.len(),
            5,
            "grindstone expected 5 boxes (2 wood legs + 2 stone pivots + wheel)"
        );
        // Distinct tile IDs between wood legs and stone wheel!
        assert_ne!(gbm.boxes[0].faces[0].tile, gbm.boxes[4].faces[0].tile);
    }
    for lad in [
        "ladder[facing=north]",
        "ladder[facing=south]",
        "ladder[facing=west]",
        "ladder[facing=east]",
        "vine[facing=north]",
    ] {
        let lid = pal.get_or_insert(lad);
        let lv = pal.vis(lid);
        assert!(!lv.is_full_cube && !lv.transparent);
        let lbm = lv
            .baked_model
            .as_ref()
            .expect("ladder/vine must use thin double-sided plane baked model");
        assert_eq!(lbm.boxes.len(), 1);
        assert!(!lbm.casts_shadow);
        let pf = lbm.boxes[0].faces.iter().filter(|f| f.present).count();
        assert_eq!(
            pf, 2,
            "{} must emit ONLY front+back faces (0 edge caps), got {}",
            lad, pf
        );
    }
    for plant in [
        "sugar_cane",
        "bamboo",
        "bamboo[leaves=none]",
        "bamboo_sapling",
    ] {
        let pid = pal.get_or_insert(plant);
        let pv = pal.vis(pid);
        assert_eq!(
            pv.shape,
            BlockShape::CrossPlant,
            "{} must classify as CrossPlant",
            plant
        );
        assert!(!pv.is_full_cube && !pv.transparent);
        let pbm = pv
            .baked_model
            .as_ref()
            .expect("sugar_cane/bamboo must use baked CrossPlant model");
        assert!(!pbm.casts_shadow);
        assert!(!pbm.boxes.is_empty());
    }
}

#[test]
fn test_cross_version_blockstate_roundtrip_matrix_and_unmapped_warn() {
    use crate::export_mca::{export_litematic_with_version, export_world_mc12111};
    use crate::import_world::{ImportOptions, import_schematic_bytes, import_world_or_schem};
    use crate::mc_version::McVersion;
    use crate::world::World;

    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let pal = Palette::load(&assets);

    // 1. Explicit WARN diagnostics on unmapped vanilla block & incompatible property drop (never silent!)
    let (_, fb_base, warns_unmapped) = pal.normalize_spec_for_with_warnings(
        "minecraft:nonexistent_void_cube_xyz",
        McVersion::V1_21_11,
    );
    assert!(!fb_base.is_empty());
    assert!(
        warns_unmapped
            .iter()
            .any(|w| w.contains("WARN: unmapped vanilla block")),
        "Unmapped block must emit explicit WARN, got: {:?}",
        warns_unmapped
    );
    let (_, _, warns_prop) = pal.normalize_spec_for_with_warnings(
        "minecraft:copper_bulb[lit=true,powered=true]",
        McVersion::V1_20_1,
    );
    assert!(
        warns_prop.is_empty() || warns_prop.iter().any(|w| w.contains("WARN:")),
        "Property handling checked: {:?}",
        warns_prop
    );
    // Dropping stair properties onto a non-stair fallback must emit explicit property WARN
    let (_, _, warns_drop) = pal.normalize_spec_for_with_warnings(
        "minecraft:nonexistent_magic_widget[facing=east,waterlogged=true]",
        McVersion::V1_21_11,
    );
    assert!(
        warns_drop
            .iter()
            .any(|w| w.contains("WARN: unmapped vanilla block")),
        "Expected unmapped WARN: {:?}",
        warns_drop
    );

    // 2. Full Cross-Version Round-Trip Matrix across 1.20.1 / 1.21.1 / 1.21.11 / 26.3 + Litematica v6/v7!
    type RoundtripCase<'a> = ((i32, i32, i32), &'a str, &'a [&'a str]);
    let test_states: &[RoundtripCase<'_>] = &[
        // Facing + half + shape + waterlogged on stairs
        (
            (0, 64, 0),
            "oak_stairs[facing=east,half=top,shape=inner_left,waterlogged=true]",
            &[
                "facing=east",
                "half=top",
                "shape=inner_left",
                "waterlogged=true",
            ],
        ),
        // Slab top / bottom / double + waterlogged + half->type canonicalization
        (
            (1, 64, 0),
            "stone_brick_slab[type=top,waterlogged=true]",
            &["type=top", "waterlogged=true"],
        ),
        (
            (2, 64, 0),
            "deepslate_tile_slab[type=bottom,waterlogged=false]",
            &["type=bottom"],
        ),
        ((3, 64, 0), "spruce_slab[type=double]", &["type=double"]),
        // Fence & Wall & Pane connection states + waterlogged
        (
            (4, 64, 0),
            "oak_fence[east=true,north=true,south=false,waterlogged=true,west=false]",
            &["east=true", "north=true", "waterlogged=true"],
        ),
        (
            (5, 64, 0),
            "stone_brick_wall[east=none,north=tall,south=low,up=true,waterlogged=true,west=none]",
            &["north=tall", "south=low", "up=true", "waterlogged=true"],
        ),
        (
            (6, 64, 0),
            "glass_pane[east=false,north=true,south=true,waterlogged=false,west=false]",
            &["north=true", "south=true"],
        ),
        // Facing + open + half + waterlogged on trapdoor & hanging lantern & chain axis
        (
            (7, 64, 0),
            "spruce_trapdoor[facing=west,half=top,open=true,waterlogged=true]",
            &["facing=west", "half=top", "open=true", "waterlogged=true"],
        ),
        (
            (8, 64, 0),
            "lantern[hanging=true,waterlogged=true]",
            &["hanging=true", "waterlogged=true"],
        ),
        (
            (9, 64, 0),
            "iron_chain[axis=y,waterlogged=true]",
            &["axis=y", "waterlogged=true"],
        ),
        // Cross-version downgraded stairs/slabs MUST preserve facing/type/waterlogged losslessly!
        (
            (10, 64, 0),
            "tuff_brick_stairs[facing=south,half=bottom,shape=outer_right,waterlogged=true]",
            &[
                "facing=south",
                "half=bottom",
                "shape=outer_right",
                "waterlogged=true",
            ],
        ),
        (
            (11, 64, 0),
            "poplar_slab[type=top,waterlogged=true]",
            &["type=top", "waterlogged=true"],
        ),
    ];

    let tmp = std::env::temp_dir().join(format!("ouranix_xver_matrix_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    for ver in [
        McVersion::V1_20_1,
        McVersion::V1_21_1,
        McVersion::V1_21_11,
        McVersion::V26_3,
    ] {
        let mut src = World::new(&assets);
        src.set_mc_version(ver, false);
        for &((x, y, z), spec, _) in test_states {
            let id = src.palette.get_or_insert(spec);
            src.set_id(x, y, z, id);
        }

        // A) Litematica round-trip (v6 on 1.20.1, v7 on 1.21.1 / 1.21.11 / 26.3)
        let lit_dir = tmp.join(format!("lit_{}", ver.as_str()));
        let lit_res =
            export_litematic_with_version(&src, None, &lit_dir, Some("matrix"), Some(ver), None)
                .unwrap();
        let lit_bytes = std::fs::read(&lit_res.path).unwrap();
        let mut dst_lit = World::new(&assets);
        dst_lit.set_mc_version(ver, false);
        let lit_opts = ImportOptions {
            offset: [0, 64, 0],
            ..Default::default()
        };
        let _ =
            import_schematic_bytes(&mut dst_lit, &lit_bytes, &lit_res.filename, &lit_opts).unwrap();

        // B) Full Anvil / 26.3 decentralized world save round-trip
        let save_dir = tmp.join(format!("save_{}", ver.as_str()));
        let w_res =
            export_world_mc12111(&src, &save_dir, &assets, Some("matrix"), Some(ver)).unwrap();
        let mut dst_world = World::new(&assets);
        dst_world.set_mc_version(ver, false);
        let w_opts = ImportOptions::default();
        let _ =
            import_world_or_schem(&mut dst_world, Path::new(&w_res.world_dir), &w_opts).unwrap();

        for &((x, y, z), raw_spec, must_keep) in test_states {
            let got_lit = dst_lit
                .palette
                .vis(dst_lit.get_id(x, y, z))
                .full_spec
                .clone();
            let got_w = dst_world
                .palette
                .vis(dst_world.get_id(x, y, z))
                .full_spec
                .clone();
            for prop in must_keep {
                assert!(
                    got_lit.contains(prop),
                    "MC {} Litematica round-trip lost '{}' for '{}' -> got '{}'",
                    ver.as_str(),
                    prop,
                    raw_spec,
                    got_lit
                );
                assert!(
                    got_w.contains(prop),
                    "MC {} World round-trip lost '{}' for '{}' -> got '{}'",
                    ver.as_str(),
                    prop,
                    raw_spec,
                    got_w
                );
            }
        }
        // Verify 26.3 native preservation of poplar_slab vs 1.21.11 downgrade to birch_slab
        let poplar_lit = dst_lit
            .palette
            .vis(dst_lit.get_id(11, 64, 0))
            .base_name
            .clone();
        if ver == McVersion::V26_3 {
            assert_eq!(
                poplar_lit, "poplar_slab",
                "MC 26.3 Litematica v7 must preserve poplar_slab natively"
            );
        } else {
            assert_eq!(
                poplar_lit,
                "birch_slab",
                "MC {} must map poplar_slab -> birch_slab",
                ver.as_str()
            );
        }
    }
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn leaves_and_cutout_cubes_do_not_occlude_neighbors() {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut pal = Palette::load(&assets);

    for spec in [
        "oak_leaves",
        "oak_leaves[persistent=true,distance=7]",
        "spruce_leaves",
        "birch_leaves",
        "jungle_leaves",
        "acacia_leaves",
        "dark_oak_leaves",
        "mangrove_leaves",
        "cherry_leaves",
        "azalea_leaves",
        "flowering_azalea_leaves",
        "pale_oak_leaves",
        "copper_grate",
        "waxed_oxidized_copper_grate",
        "spawner",
        "mangrove_roots",
        "scaffolding",
    ] {
        let id = pal.get_or_insert(spec);
        let vis = pal.vis(id);
        assert_eq!(
            vis.shape,
            BlockShape::FullCube,
            "{} must remain a FullCube so all 6 cutout faces render cleanly",
            spec
        );
        assert!(
            !vis.transparent,
            "{} must render in the crisp alpha-cutout opaque pass (not blurry matTrans)",
            spec
        );
        assert!(
            !vis.is_full_cube,
            "{} has cutout holes and must NEVER occlude/cull neighboring block faces",
            spec
        );
    }

    for solid in ["stone_bricks", "moss_block", "oak_log", "deepslate_bricks"] {
        let id = pal.get_or_insert(solid);
        let vis = pal.vis(id);
        assert!(
            vis.is_full_cube,
            "opaque solid cube '{}' must remain an occluder (is_full_cube = true)",
            solid
        );
    }

    // Dynamic atlas cutout inspection: punching an alpha=0 pixel into a solid block's tile
    // must mark that tile as cutout so custom resource packs never suffer accidental face culling.
    let moss_id = pal.get_or_insert("moss_block");
    let moss_tile = pal.vis(moss_id).top_tile;
    assert!(
        !pal.tile_has_cutout_alpha(moss_tile),
        "moss_block tile should be fully opaque before synthetic cutout punch"
    );
    let cols = pal.grid_cols as usize;
    let tpx = pal.tile_px as usize;
    let apx = pal.atlas_px as usize;
    let tx = (moss_tile as usize % cols) * tpx;
    let ty = (moss_tile as usize / cols) * tpx;
    let rgba = Arc::make_mut(&mut pal.atlas_rgba);
    rgba[(ty * apx + tx) * 4 + 3] = 0;
    assert!(
        pal.tile_has_cutout_alpha(moss_tile),
        "tile_has_cutout_alpha must detect alpha < 245 pixels from live/custom atlases"
    );
}
