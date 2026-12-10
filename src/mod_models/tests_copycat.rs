use super::tests::make_solid_png;
use crate::mods::ModRegistry;
use crate::raycast::render_camera_png;
use crate::world::World;
use std::io::{Cursor, Write};
use std::path::PathBuf;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

#[test]
fn test_dynamic_pipe_girder_live_connect_shape_refinement_and_gradient_guard() {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp_mods = std::env::temp_dir().join("ouranix_test_mod_fixes_v2");
    let _ = std::fs::remove_dir_all(&tmp_mods);

    let mut reg = ModRegistry::init_with_auto_mc_jar(assets.clone(), tmp_mods.clone(), false);

    // Synthetic clean-room mod exercising EVERY real-world Create + Yuushya regression:
    // 1. 6-way fluid_pipe whose blockstate only lists core face masks (like Create's PipeModel) + sibling connection/<dir> + core_{x,y,z}
    // 2. metal_girder with (x, z, top, bottom) multipart
    // 3. brass_bars with 4-way multipart
    // 4. Non-cube chair & column + true full-cube red_bricks + unprefixed vanilla texture `"block/red_concrete"`
    // 5. Wall with `up=[false,true], north=[low,none,tall]` (must default up=true -> default_box_count >= 1)
    // 6. Yuushya-style `pos=left/middle/right/none` fence + 72-clause (>64!) multipart block
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zw = ZipWriter::new(&mut cursor);
        let opt = SimpleFileOptions::default();

        zw.start_file("META-INF/mods.toml", opt).unwrap();
        zw.write_all(
            b"[[mods]]\nmodId=\"steamyuu\"\ndisplayName=\"SteamYuu\"\nversion=\"1.0.0\"\n",
        )
        .unwrap();

        zw.start_file("assets/steamyuu/textures/block/copper_pipe.png", opt)
            .unwrap();
        zw.write_all(&make_solid_png(16, 16, [195, 110, 75, 255]))
            .unwrap();
        zw.start_file("assets/steamyuu/textures/block/girder_iron.png", opt)
            .unwrap();
        zw.write_all(&make_solid_png(16, 16, [75, 76, 80, 255]))
            .unwrap();
        zw.start_file("assets/steamyuu/textures/block/brass_rail.png", opt)
            .unwrap();
        zw.write_all(&make_solid_png(16, 16, [225, 185, 95, 255]))
            .unwrap();
        zw.start_file("assets/steamyuu/textures/block/red_bricks.png", opt)
            .unwrap();
        zw.write_all(&make_solid_png(16, 16, [155, 65, 58, 255]))
            .unwrap();

        // 1. Create-style fluid_pipe (blockstate ONLY has core masks, arms live in sibling `connection/<dir>`)
        zw.start_file("assets/steamyuu/blockstates/fluid_pipe.json", opt)
            .unwrap();
        zw.write_all(br#"{
            "multipart": [
                {"when": {"down": "false", "north": "true", "south": "true", "up": "false"}, "apply": {"model": "steamyuu:block/fluid_pipe/core_x"}},
                {"when": {"down": "false", "east": "true", "up": "false", "west": "true"}, "apply": {"model": "steamyuu:block/fluid_pipe/core_z"}}
            ]
        }"#).unwrap();
        for axis in ["core_x", "core_y", "core_z"] {
            zw.start_file(
                format!("assets/steamyuu/models/block/fluid_pipe/{}.json", axis),
                opt,
            )
            .unwrap();
            zw.write_all(br##"{"textures":{"0":"steamyuu:block/copper_pipe"},"elements":[{"from":[4,4,4],"to":[12,12,12],"faces":{"up":{"texture":"#0"},"down":{"texture":"#0"},"north":{"texture":"#0"},"south":{"texture":"#0"},"east":{"texture":"#0"},"west":{"texture":"#0"}}}]}"##).unwrap();
        }
        for (dir, f, t) in [
            ("north", "[4,4,0]", "[12,12,4]"),
            ("south", "[4,4,12]", "[12,12,16]"),
            ("east", "[12,4,4]", "[16,12,12]"),
            ("west", "[0,4,4]", "[4,12,12]"),
            ("up", "[4,12,4]", "[12,16,12]"),
            ("down", "[4,0,4]", "[12,4,12]"),
        ] {
            zw.start_file(
                format!(
                    "assets/steamyuu/models/block/fluid_pipe/connection/{}.json",
                    dir
                ),
                opt,
            )
            .unwrap();
            zw.write_all(format!(r##"{{"textures":{{"0":"steamyuu:block/copper_pipe"}},"elements":[{{"from":{},"to":{},"faces":{{"up":{{"texture":"#0"}},"down":{{"texture":"#0"}},"north":{{"texture":"#0"}},"south":{{"texture":"#0"}},"east":{{"texture":"#0"}},"west":{{"texture":"#0"}}}}}}]}}"##, f, t).as_bytes()).unwrap();
        }

        // 2. Create-style metal_girder
        zw.start_file("assets/steamyuu/blockstates/metal_girder.json", opt)
            .unwrap();
        zw.write_all(br#"{
            "multipart": [
                {"when": {"x": "false", "z": "false"}, "apply": {"model": "steamyuu:block/girder_pole"}},
                {"when": {"x": "true"}, "apply": {"model": "steamyuu:block/girder_x"}},
                {"when": {"z": "true"}, "apply": {"model": "steamyuu:block/girder_z"}},
                {"when": {"top": "true", "x": "true", "z": "false"}, "apply": {"model": "steamyuu:block/girder_top"}},
                {"when": {"bottom": "true", "x": "true", "z": "false"}, "apply": {"model": "steamyuu:block/girder_bot"}}
            ]
        }"#).unwrap();
        zw.start_file("assets/steamyuu/models/block/girder_pole.json", opt)
            .unwrap();
        zw.write_all(br##"{"textures":{"0":"steamyuu:block/girder_iron"},"elements":[{"from":[4,0,4],"to":[12,16,12],"faces":{"up":{"texture":"#0"},"down":{"texture":"#0"},"north":{"texture":"#0"},"south":{"texture":"#0"},"east":{"texture":"#0"},"west":{"texture":"#0"}}}]}"##).unwrap();
        zw.start_file("assets/steamyuu/models/block/girder_x.json", opt)
            .unwrap();
        zw.write_all(br##"{"textures":{"0":"steamyuu:block/girder_iron"},"elements":[{"from":[0,4,6],"to":[16,12,10],"faces":{"up":{"texture":"#0"},"down":{"texture":"#0"},"north":{"texture":"#0"},"south":{"texture":"#0"},"east":{"texture":"#0"},"west":{"texture":"#0"}}}]}"##).unwrap();
        zw.start_file("assets/steamyuu/models/block/girder_z.json", opt)
            .unwrap();
        zw.write_all(br##"{"textures":{"0":"steamyuu:block/girder_iron"},"elements":[{"from":[6,4,0],"to":[10,12,16],"faces":{"up":{"texture":"#0"},"down":{"texture":"#0"},"north":{"texture":"#0"},"south":{"texture":"#0"},"east":{"texture":"#0"},"west":{"texture":"#0"}}}]}"##).unwrap();
        zw.start_file("assets/steamyuu/models/block/girder_top.json", opt)
            .unwrap();
        zw.write_all(br##"{"textures":{"0":"steamyuu:block/girder_iron"},"elements":[{"from":[3,11,3],"to":[13,16,13],"faces":{"up":{"texture":"#0"},"down":{"texture":"#0"},"north":{"texture":"#0"},"south":{"texture":"#0"},"east":{"texture":"#0"},"west":{"texture":"#0"}}}]}"##).unwrap();
        zw.start_file("assets/steamyuu/models/block/girder_bot.json", opt)
            .unwrap();
        zw.write_all(br##"{"textures":{"0":"steamyuu:block/girder_iron"},"elements":[{"from":[3,0,3],"to":[13,5,13],"faces":{"up":{"texture":"#0"},"down":{"texture":"#0"},"north":{"texture":"#0"},"south":{"texture":"#0"},"east":{"texture":"#0"},"west":{"texture":"#0"}}}]}"##).unwrap();

        // 3. Create-style brass_bars
        zw.start_file("assets/steamyuu/blockstates/brass_bars.json", opt)
            .unwrap();
        zw.write_all(br#"{
            "multipart": [
                {"when": {"east": "false", "north": "false", "south": "false", "west": "false"}, "apply": {"model": "steamyuu:block/brass_post"}},
                {"when": {"north": "true"}, "apply": {"model": "steamyuu:block/brass_side"}},
                {"when": {"east": "true"}, "apply": {"model": "steamyuu:block/brass_side", "y": 90}},
                {"when": {"south": "true"}, "apply": {"model": "steamyuu:block/brass_side", "y": 180}},
                {"when": {"west": "true"}, "apply": {"model": "steamyuu:block/brass_side", "y": 270}}
            ]
        }"#).unwrap();
        zw.start_file("assets/steamyuu/models/block/brass_post.json", opt)
            .unwrap();
        zw.write_all(br##"{"textures":{"0":"steamyuu:block/brass_rail"},"elements":[{"from":[7,0,7],"to":[9,16,9],"faces":{"north":{"texture":"#0"},"south":{"texture":"#0"},"east":{"texture":"#0"},"west":{"texture":"#0"}}}]}"##).unwrap();
        zw.start_file("assets/steamyuu/models/block/brass_side.json", opt)
            .unwrap();
        zw.write_all(br##"{"textures":{"0":"steamyuu:block/brass_rail"},"elements":[{"from":[7,0,0],"to":[9,16,8],"faces":{"north":{"texture":"#0"},"south":{"texture":"#0"},"east":{"texture":"#0"},"west":{"texture":"#0"},"up":{"texture":"#0"}}}]}"##).unwrap();

        // 4. Non-cube chair, thin column, audio speaker, and true full-cube red_bricks (+ unprefixed vanilla texture!)
        zw.start_file(
            "assets/steamyuu/blockstates/audio_large_red_bricks.json",
            opt,
        )
        .unwrap();
        zw.write_all(br#"{"variants":{"facing=north":{"model":"steamyuu:block/small_chair"}}}"#)
            .unwrap();
        zw.start_file("assets/steamyuu/blockstates/chair_red_bricks.json", opt)
            .unwrap();
        zw.write_all(br#"{"variants":{"facing=north":{"model":"steamyuu:block/small_chair"}}}"#)
            .unwrap();
        zw.start_file("assets/steamyuu/blockstates/column_red_bricks.json", opt)
            .unwrap();
        zw.write_all(br#"{"variants":{"facing=north":{"model":"steamyuu:block/thin_col"}}}"#)
            .unwrap();
        zw.start_file("assets/steamyuu/blockstates/red_bricks.json", opt)
            .unwrap();
        zw.write_all(br#"{"variants":{"":{"model":"steamyuu:block/red_bricks"}}}"#)
            .unwrap();
        zw.start_file("assets/steamyuu/blockstates/vanilla_ref_brick.json", opt)
            .unwrap();
        zw.write_all(br#"{"variants":{"":{"model":"steamyuu:block/vanilla_ref_brick"}}}"#)
            .unwrap();
        zw.start_file("assets/steamyuu/models/block/small_chair.json", opt)
            .unwrap();
        zw.write_all(br##"{"textures":{"0":"steamyuu:block/red_bricks"},"elements":[{"from":[2,8,2],"to":[14,10,14],"faces":{"up":{"texture":"#0"},"down":{"texture":"#0"},"north":{"texture":"#0"},"south":{"texture":"#0"},"east":{"texture":"#0"},"west":{"texture":"#0"}}}]}"##).unwrap();
        zw.start_file("assets/steamyuu/models/block/thin_col.json", opt)
            .unwrap();
        zw.write_all(br##"{"textures":{"0":"steamyuu:block/red_bricks"},"elements":[{"from":[4,0,4],"to":[12,16,12],"faces":{"up":{"texture":"#0"},"down":{"texture":"#0"},"north":{"texture":"#0"},"south":{"texture":"#0"},"east":{"texture":"#0"},"west":{"texture":"#0"}}}]}"##).unwrap();
        zw.start_file("assets/steamyuu/models/block/red_bricks.json", opt)
            .unwrap();
        zw.write_all(
            br#"{"parent":"block/cube_all","textures":{"all":"steamyuu:block/red_bricks"}}"#,
        )
        .unwrap();
        // Unprefixed vanilla texture `"block/red_concrete"` + unprefixed parent `"block/cube_all"`
        zw.start_file("assets/steamyuu/models/block/vanilla_ref_brick.json", opt)
            .unwrap();
        zw.write_all(br#"{"parent":"block/cube_all","textures":{"all":"block/red_concrete"}}"#)
            .unwrap();

        // 5. Wall with `up` default true
        zw.start_file("assets/steamyuu/blockstates/cut_brick_wall.json", opt)
            .unwrap();
        zw.write_all(
            br#"{
            "multipart": [
                {"when": {"up": "true"}, "apply": {"model": "steamyuu:block/wall_post"}},
                {"when": {"north": "low"}, "apply": {"model": "steamyuu:block/wall_side"}},
                {"when": {"north": "tall"}, "apply": {"model": "steamyuu:block/wall_side"}}
            ]
        }"#,
        )
        .unwrap();
        zw.start_file("assets/steamyuu/models/block/wall_post.json", opt)
            .unwrap();
        zw.write_all(br#"{"parent":"minecraft:block/template_wall_post","textures":{"wall":"steamyuu:block/red_bricks"}}"#).unwrap();
        zw.start_file("assets/steamyuu/models/block/wall_side.json", opt)
            .unwrap();
        zw.write_all(br#"{"parent":"minecraft:block/template_wall_side","textures":{"wall":"steamyuu:block/red_bricks"}}"#).unwrap();

        // 6. Yuushya-style `facing` + `pos=left/middle/right/none` iron fence
        zw.start_file("assets/steamyuu/blockstates/iron_fence.json", opt)
            .unwrap();
        zw.write_all(
            br#"{
            "variants": {
                "facing=north,pos=left": {"model": "steamyuu:block/brass_side"},
                "facing=north,pos=middle": {"model": "steamyuu:block/brass_side"},
                "facing=north,pos=right": {"model": "steamyuu:block/brass_side"},
                "facing=north,pos=none": {"model": "steamyuu:block/brass_post"}
            }
        }"#,
        )
        .unwrap();

        // 7. 72-clause multipart block (must NOT truncate at 64!)
        let mut mp_parts = Vec::new();
        for i in 0..72 {
            mp_parts.push(format!(
                r#"{{"when":{{"idx":"{}"}},"apply":{{"model":"steamyuu:block/brass_post"}}}}"#,
                i
            ));
        }
        zw.start_file("assets/steamyuu/blockstates/huge_multipart.json", opt)
            .unwrap();
        zw.write_all(format!(r#"{{"multipart":[{}]}}"#, mp_parts.join(",")).as_bytes())
            .unwrap();

        zw.finish().unwrap();
    }

    let base_missing = reg.atlas_diagnostics().missing_texture_count;
    let rep = reg
        .import_jar_bytes(&cursor.into_inner(), "steamyuu-1.0.0.jar")
        .unwrap();
    assert_eq!(rep.blocks_added, 11);

    // Unprefixed vanilla texture `"block/red_concrete"` MUST resolve cleanly (0 NEW missing textures added over clean-room base!)
    let diag = reg.atlas_diagnostics();
    assert_eq!(
        diag.missing_texture_count, base_missing,
        "Mod import should add 0 missing textures over base_missing={}: {:?}",
        base_missing, diag
    );
    assert!(
        !diag
            .missing_textures
            .iter()
            .any(|t| t.contains("steamyuu") || t.contains("red_concrete")),
        "Unexpected mod or unprefixed vanilla missing texture: {:?}",
        diag.missing_textures
    );

    // Shape refinement MUST classify chairs/columns/pipes/girders away from full_cube!
    assert_eq!(reg.blocks["steamyuu:fluid_pipe"].shape_hint, "pipe");
    assert_eq!(
        reg.blocks["steamyuu:fluid_pipe"].model_boxes, 3,
        "Isolated fluid_pipe should bake 3 core boxes"
    );
    assert_eq!(reg.blocks["steamyuu:metal_girder"].shape_hint, "beam");
    assert_eq!(
        reg.blocks["steamyuu:chair_red_bricks"].shape_hint,
        "furniture"
    );
    assert_eq!(reg.blocks["steamyuu:column_red_bricks"].shape_hint, "beam");
    assert_eq!(
        reg.blocks["steamyuu:audio_large_red_bricks"].shape_hint,
        "decor"
    );
    assert_eq!(reg.blocks["steamyuu:red_bricks"].shape_hint, "full_cube");
    assert_eq!(
        reg.blocks["steamyuu:vanilla_ref_brick"].shape_hint,
        "full_cube"
    );

    // Wall MUST default `up=true` (model_boxes >= 1 instead of 0!)
    assert!(reg.blocks["steamyuu:cut_brick_wall"].model_boxes >= 1);

    // 72-clause multipart MUST NOT truncate at 64!
    let hm_def = reg.blocks["steamyuu:huge_multipart"]
        .model_def
        .as_ref()
        .unwrap();
    assert!(
        hm_def
            .bake_for_spec(
                "steamyuu:huge_multipart[idx=71]",
                &reg.blocks["steamyuu:huge_multipart"].properties,
                false,
                false,
                false
            )
            .is_some()
    );

    // Relevance-ranked search_blocks("red brick", shape="full_cube") MUST return ONLY true full cubes, with `red_bricks` #1!
    let sr = reg.search_blocks(
        Some("steamyuu"),
        Some("red brick"),
        Some("full_cube"),
        None,
        10,
        0,
    );
    let blks = sr["blocks"].as_array().unwrap();
    assert_eq!(
        blks.len(),
        1,
        "Only true full-cube red_bricks should match full_cube: {}",
        sr
    );
    assert_eq!(blks[0]["id"], "steamyuu:red_bricks");

    // Build world and verify LIVE connection + `resolve_world` + CIELAB gradient guard!
    let mut world = World::new(&assets);
    world.palette.sync_from_mods(&reg);

    // Gradient solver MUST NEVER select chair/column/audio/pipe/girder when full_cubes_only=true!
    let grad = crate::color_gradient::solve_color_gradient(
        &world,
        &crate::color_gradient::SolveGradientReq {
            world_id: None,
            stops: vec!["#9B413A".into(), "#7B2F2A".into()],
            steps: 4,
            full_cubes_only: true,
            exclude_gravity: true,
            exclude_emissive: true,
            exclude_transparent: true,
            include_mods: true,
            allow_duplicates: false,
            max_roughness: 0.40,
            face: "side".into(),
        },
    )
    .unwrap();
    for b in &grad.palette {
        assert!(
            !b.contains("chair")
                && !b.contains("column")
                && !b.contains("audio")
                && !b.contains("pipe")
                && !b.contains("girder"),
            "Gradient solver must never pick non-cube mod prop: {}",
            b
        );
    }

    // Place BARE pipe row, BARE girder row + BARE brass_bars row, and Yuushya iron_fence row
    let pipe_id = world.palette.get_or_insert("steamyuu:fluid_pipe");
    let girder_id = world.palette.get_or_insert("steamyuu:metal_girder");
    let bars_id = world.palette.get_or_insert("steamyuu:brass_bars");
    let fence_id = world
        .palette
        .get_or_insert("steamyuu:iron_fence[facing=north]");
    for x in 0..3 {
        world.set_id(x, 66, 0, pipe_id);
        world.set_id(x, 64, 4, girder_id);
        world.set_id(x, 65, 4, bars_id);
        world.set_id(x, 64, 8, fence_id);
    }

    // Verify LIVE bare neighbor baking BEFORE `resolve_world`!
    let pipe_kind = world
        .palette
        .vis(pipe_id)
        .live_mod_conn
        .expect("pipe live_mod_conn");
    let pipe_mask =
        world
            .palette
            .live_mod_conn_mask(pipe_id, pipe_kind, [0, 0, pipe_id, pipe_id, 0, 0]);
    let pipe_live = world
        .palette
        .bake_live_mod_conn(pipe_id, pipe_kind, pipe_mask)
        .unwrap();
    // Straight X pipe MUST span full x=0.0..1.0 (core + east arm + west arm, 0 gaps!)
    let min_x = pipe_live
        .boxes
        .iter()
        .map(|b| b.bmin[0])
        .fold(f32::INFINITY, f32::min);
    let max_x = pipe_live
        .boxes
        .iter()
        .map(|b| b.bmax[0])
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(
        min_x <= 0.01 && max_x >= 0.99,
        "Connected pipe must span 0..1 with zero gaps, got {}..{}",
        min_x,
        max_x
    );

    let girder_kind = world
        .palette
        .vis(girder_id)
        .live_mod_conn
        .expect("girder live_mod_conn");
    let girder_mask = world.palette.live_mod_conn_mask(
        girder_id,
        girder_kind,
        [bars_id, 0, girder_id, girder_id, 0, 0],
    );
    let girder_live = world
        .palette
        .bake_live_mod_conn(girder_id, girder_kind, girder_mask)
        .unwrap();
    let g_min_x = girder_live
        .boxes
        .iter()
        .map(|b| b.bmin[0])
        .fold(f32::INFINITY, f32::min);
    let g_max_x = girder_live
        .boxes
        .iter()
        .map(|b| b.bmax[0])
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(
        g_min_x <= 0.01 && g_max_x >= 0.99,
        "Connected girder must span 0..1 horizontally, got {}..{}",
        g_min_x,
        g_max_x
    );

    // Verify `resolve_world` resolves pipe, girder, bars, AND Yuushya `pos=left/middle/right` (with invert_lr!)
    let (rrep, _) = crate::resolve::resolve_world(&mut world, None, true, true, true);
    assert!(
        rrep.mod_blocks_connected >= 12,
        "Expected >=12 connected mod blocks, got {:?}",
        rrep
    );
    assert!(
        world
            .palette
            .vis(world.get_id(1, 66, 0))
            .full_spec
            .contains("east=true")
    );
    assert!(
        world
            .palette
            .vis(world.get_id(1, 66, 0))
            .full_spec
            .contains("west=true")
    );
    assert!(
        world
            .palette
            .vis(world.get_id(1, 64, 4))
            .full_spec
            .contains("x=true")
    );
    assert!(
        world
            .palette
            .vis(world.get_id(1, 64, 4))
            .full_spec
            .contains("top=true")
    );
    assert!(
        world
            .palette
            .vis(world.get_id(1, 65, 4))
            .full_spec
            .contains("east=true")
    );
    assert!(
        world
            .palette
            .vis(world.get_id(1, 65, 4))
            .full_spec
            .contains("west=true")
    );
    // For facing=north, x=0 is West (dir_ccw), so open on East (+X = dir_cw) -> Yuushya `pos=left`!
    assert!(
        world
            .palette
            .vis(world.get_id(0, 64, 8))
            .full_spec
            .contains("pos=left"),
        "got {}",
        world.palette.vis(world.get_id(0, 64, 8)).full_spec
    );
    assert!(
        world
            .palette
            .vis(world.get_id(1, 64, 8))
            .full_spec
            .contains("pos=middle"),
        "got {}",
        world.palette.vis(world.get_id(1, 64, 8)).full_spec
    );
    assert!(
        world
            .palette
            .vis(world.get_id(2, 64, 8))
            .full_spec
            .contains("pos=right"),
        "got {}",
        world.palette.vis(world.get_id(2, 64, 8)).full_spec
    );

    // Optional real-JAR repro verification (ONLY runs when user explicitly sets OURANIX_VERIFY_REPRO_MODS_DIR)
    if let Ok(repro_dir) = std::env::var("OURANIX_VERIFY_REPRO_MODS_DIR") {
        let rpath = PathBuf::from(&repro_dir);
        let repro_tmp = std::env::temp_dir().join("ouranix_verify_real_repro");
        let _ = std::fs::remove_dir_all(&repro_tmp);
        let mut rreg = ModRegistry::init_with_auto_mc_jar(assets.clone(), repro_tmp.clone(), false);
        for jar in [
            "create-1.20.1-6.0.8.jar",
            "yuushya-1.20.1-forge-2.3.0.jar",
            "yuushya_modelling-1.20.1-2.4.1.jar",
        ] {
            let jp = rpath.join(jar);
            if jp.is_file() {
                let bytes = std::fs::read(&jp).unwrap();
                rreg.import_jar_bytes(&bytes, jar).unwrap();
            }
        }
        let rdiag = rreg.atlas_diagnostics();
        eprintln!("[REAL REPRO] diagnostics = {:?}", rdiag);
        let full_cnt = rreg
            .blocks
            .values()
            .filter(|b| b.shape_hint == "full_cube")
            .count();
        eprintln!(
            "[REAL REPRO] total_blocks={}, full_cube_count={}",
            rreg.blocks.len(),
            full_cnt
        );
        assert!(
            full_cnt < 1500,
            "Misclassified full_cube count should drop drastically from 5132, got {}",
            full_cnt
        );
        assert_eq!(rreg.blocks["create:fluid_pipe"].shape_hint, "pipe");
        assert_eq!(rreg.blocks["create:fluid_pipe"].model_boxes, 3);
        assert_eq!(rreg.blocks["create:metal_girder"].shape_hint, "beam");
        assert_eq!(
            rreg.blocks["yuushya:chair_red_concrete"].shape_hint,
            "furniture"
        );
        assert_eq!(rreg.blocks["yuushya:column_red_bricks"].shape_hint, "beam");
        assert!(rreg.blocks["create:cut_limestone_brick_wall"].model_boxes >= 1);

        let top_red = rreg.search_blocks(None, Some("red brick"), Some("full_cube"), None, 5, 0);
        eprintln!(
            "[REAL REPRO] top 'red brick' full_cube = {}",
            top_red["blocks"][0]["id"]
        );
        assert_eq!(top_red["blocks"][0]["id"], "yuushya:red_bricks");

        // Render a real verification showcase of:
        // - Left: Create fluid_pipe horizontal + 90° elbow + vertical drop (BARE, no resolve!)
        // - Center: Bridge parapet with Create metal_girder + Create brass_bars + deepslate lantern pillars (BARE!)
        // - Right: Yuushya red_bricks wall + Yuushya black_iron_fence (resolved)
        let mut rw = World::new(&assets);
        rw.palette.sync_from_mods(&rreg);
        let _ = crate::gpu::init_gpu(&assets, true);
        crate::gpu::reload_gpu_atlas(
            &rreg.atlas_rgba,
            rreg.grid_cols,
            rreg.tile_px,
            rreg.atlas_px,
        );

        let floor = rw.palette.get_or_insert("minecraft:polished_deepslate");
        let pillar = rw.palette.get_or_insert("minecraft:deepslate_bricks");
        let lant = rw.palette.get_or_insert("minecraft:lantern");
        let fpipe = rw.palette.get_or_insert("create:fluid_pipe");
        let mgirder = rw.palette.get_or_insert("create:metal_girder");
        let bbars = rw.palette.get_or_insert("create:brass_bars");
        let rbrick = rw.palette.get_or_insert("yuushya:red_bricks");
        let bfence = rw
            .palette
            .get_or_insert("yuushya:black_iron_fence[facing=north]");

        for x in -2..=18 {
            for z in -4..=6 {
                rw.set_id(x, 63, z, floor);
            }
        }
        // Seamless Create fluid_pipe run (horizontal x=0..6 at y=68 + vertical drop x=6, y=64..68)
        for x in 0..=6 {
            rw.set_id(x, 68, 2, fpipe);
        }
        for y in 64..68 {
            rw.set_id(6, y, 2, fpipe);
        }
        // Bridge parapet with Create metal_girder + Create brass_bars + lantern pillars (BARE placement!)
        rw.set_id(0, 64, -1, pillar);
        rw.set_id(0, 65, -1, pillar);
        rw.set_id(0, 66, -1, lant);
        for x in 1..=6 {
            rw.set_id(x, 64, -1, mgirder);
            rw.set_id(x, 65, -1, bbars);
        }
        rw.set_id(7, 64, -1, pillar);
        rw.set_id(7, 65, -1, pillar);
        rw.set_id(7, 66, -1, lant);

        // Solid Yuushya red_bricks wall + resolved black_iron_fence
        for x in 10..=15 {
            for y in 64..=67 {
                rw.set_id(x, y, 3, rbrick);
            }
            rw.set_id(x, 64, 0, bfence);
        }
        // Resolve ONLY the Yuushya fence half so pipe & bridge test LIVE bare rendering!
        let _ =
            crate::resolve::resolve_world(&mut rw, Some([9, 63, -2, 16, 70, 5]), true, true, true);

        if let Ok(out_png) = std::env::var("OURANIX_VERIFY_REPRO_PNG") {
            let png = render_camera_png(
                &rw,
                &crate::raycast::CameraView::new(
                    [7.5, 69.5, -10.5],
                    [7.5, 65.8, 1.0],
                    44.0,
                    [960, 540],
                    64.0,
                    "day",
                    None,
                ),
            );
            let _ = std::fs::write(&out_png, &png);
        }
        let _ = std::fs::remove_dir_all(&repro_tmp);
    }

    let _ = std::fs::remove_dir_all(&tmp_mods);
}

#[test]
fn test_create_and_copycats_subvoxel_be_render_and_multiformat_roundtrip() {
    let assets = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp = std::env::temp_dir().join(format!("ouranix_copycat_rt_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    let mut w = crate::world::World::new(&assets);

    // Configure Create copycat_panel, copycat_step, and Copycats+ multistate copycat_byte via op_set_block_entity
    let (res, _) = crate::ops_geom::op_set_block_entity(
        &mut w,
        &serde_json::json!({
            "entries": [
                {
                    "x": 0, "y": 64, "z": 0,
                    "block": "create:copycat_panel[facing=up]",
                    "kind": "copycat",
                    "material": "minecraft:gold_block",
                    "consumed_item": "minecraft:gold_block"
                },
                {
                    "x": 2, "y": 64, "z": 0,
                    "block": "create:copycat_step[facing=north,half=bottom]",
                    "kind": "copycat",
                    "material": "minecraft:deepslate_bricks"
                },
                {
                    "x": 4, "y": 64, "z": 0,
                    "block": "copycats:copycat_byte",
                    "kind": "multistate_copycat",
                    "material_data": {
                        "bottom_north_west": { "material": "minecraft:oak_planks", "consumed_item": "minecraft:oak_planks" },
                        "top_south_east": { "material": "minecraft:emerald_block", "consumed_item": "minecraft:emerald_block" }
                    }
                }
            ]
        }),
    )
    .expect("set copycat block entities");
    assert_eq!(res["configured"], serde_json::json!(3));

    // 1. Dynamic material baking must remap tile indices to target materials and build 2 sub-voxel octants for copycat_byte
    let gold_tiles = w
        .palette
        .resolve_copycat_material_tiles("minecraft:gold_block")
        .expect("gold tiles");
    let oak_tiles = w
        .palette
        .resolve_copycat_material_tiles("minecraft:oak_planks")
        .expect("oak tiles");
    let em_tiles = w
        .palette
        .resolve_copycat_material_tiles("minecraft:emerald_block")
        .expect("emerald tiles");

    let panel_be = w
        .block_entities
        .get(&(0, 64, 0))
        .unwrap()
        .copycat
        .as_ref()
        .unwrap();
    let panel_baked = w
        .palette
        .bake_copycat_model(w.get_id(0, 64, 0), panel_be)
        .expect("panel baked");
    assert_eq!(panel_baked.boxes.len(), 1);
    assert_eq!(panel_baked.boxes[0].faces[0].tile, gold_tiles.0);

    let byte_be = w
        .block_entities
        .get(&(4, 64, 0))
        .unwrap()
        .copycat
        .as_ref()
        .unwrap();
    let byte_baked = w
        .palette
        .bake_copycat_model(w.get_id(4, 64, 0), byte_be)
        .expect("byte baked");
    assert_eq!(byte_baked.boxes.len(), 2);
    let byte_top_tiles: Vec<u16> = byte_baked.boxes.iter().map(|b| b.faces[0].tile).collect();
    assert!(byte_top_tiles.contains(&oak_tiles.0));
    assert!(byte_top_tiles.contains(&em_tiles.0));

    // 2. Mesher must emit non-empty geometry for Copycat blocks
    let meshes = crate::mesher::mesh_chunks_parallel(&w, &[(0, 0)]);
    assert!(!meshes.is_empty() && !meshes[0].is_empty());

    // 3. Multi-format lossless NBT roundtrip: Sponge .schem v3 + Litematica v7 + Anvil .mca
    let exp_dir = tmp.join("exports");
    let schem = crate::export_mca::export_schem_v3(&w, None, &exp_dir, Some("cc_schem"), None)
        .expect("export schem");
    assert!(schem.block_entities >= 3);

    let lit = crate::export_mca::export_litematic_with_version(
        &w,
        None,
        &exp_dir,
        Some("cc_lit"),
        Some(crate::mc_version::McVersion::V1_21_11),
        Some(7),
    )
    .expect("export litematic");
    assert!(lit.block_entities >= 3);

    let anvil = crate::export_mca::export_world_mc12111(
        &w,
        &exp_dir,
        &assets,
        Some("cc_anvil"),
        Some(crate::mc_version::McVersion::V1_20_1),
    )
    .expect("export anvil");

    let opts = crate::import_world::ImportOptions {
        offset: [0, 0, 0],
        crop: None,
        clear_first: true,
        rotate_y: 0,
        mirror_x: false,
        mirror_z: false,
        skip_air: true,
        region: None,
    };
    for (label, path) in [
        ("schem", std::path::PathBuf::from(&schem.path)),
        ("litematic", std::path::PathBuf::from(&lit.path)),
        ("anvil", std::path::PathBuf::from(&anvil.world_dir)),
    ] {
        let mut dst = crate::world::World::new(&assets);
        crate::import_world::import_world_or_schem(&mut dst, &path, &opts)
            .unwrap_or_else(|e| panic!("import {label} failed: {e}"));
        let copycats_found: Vec<&crate::world::CopycatData> = dst
            .block_entities
            .values()
            .filter_map(|be| be.copycat.as_ref())
            .collect();
        assert_eq!(
            copycats_found.len(),
            3,
            "{label}: expected 3 Copycat BlockEntities after roundtrip, got {:?}",
            copycats_found
        );
        assert!(
            copycats_found
                .iter()
                .any(|c| c.material.as_deref() == Some("minecraft:gold_block")),
            "{label}: missing gold_block copycat_panel material"
        );
        assert!(
            copycats_found.iter().any(|c| c
                .material_data
                .get("bottom_north_west")
                .map(|m| m.material.as_str())
                == Some("minecraft:oak_planks")
                && c.material_data
                    .get("top_south_east")
                    .map(|m| m.material.as_str())
                    == Some("minecraft:emerald_block")),
            "{label}: missing multistate copycat_byte octants"
        );
    }

    let _ = std::fs::remove_dir_all(&tmp);
}
