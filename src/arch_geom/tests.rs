use super::*;
use crate::interior::analyze_interior;
use std::path::Path;

#[test]
fn test_parametric_roof_curved_hip_and_polygon_subblocks() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new(&assets);
    w.begin_tx("test_roof", false);
    // 1) Concave hip-and-gable roof with upturned corners & automatic sub-blocks
    build_parametric_roof(
        &mut w,
        &json!({
            "cx": 0, "y": 72, "cz": 0,
            "w": 18, "d": 14, "h": 9,
            "footprint": "rect",
            "roof_type": "hip_and_gable",
            "profile": "concave",
            "curvature": 0.75,
            "corner_lift": 2.4,
            "roof": "deepslate_tiles",
            "trim": "polished_deepslate",
            "ridge": "gold_block"
        }),
    );
    // 2) Octagonal dome/ogee pavilion roof
    build_parametric_roof(
        &mut w,
        &json!({
            "cx": 30, "y": 72, "cz": 0,
            "w": 16, "d": 16, "h": 11,
            "footprint": "polygon",
            "sides": 8,
            "profile": "ogee",
            "curvature": 0.6,
            "corner_lift": 1.6,
            "roof": "oxidized_cut_copper",
            "trim": "polished_deepslate"
        }),
    );
    w.commit_tx();

    // Verify both roofs generated blocks, sub-blocks (stairs/slabs), AND stayed hollow underneath!
    let mut total = 0usize;
    let mut subblocks = 0usize;
    for y in 70..90 {
        for z in -12..=12 {
            for x in -12..=42 {
                let id = w.get_id(x, y, z);
                if id != 0 {
                    total += 1;
                    let bn = &w.palette.vis(id).base_name;
                    if bn.ends_with("_stairs") || bn.ends_with("_slab") {
                        subblocks += 1;
                    }
                }
            }
        }
    }
    assert!(
        total > 600,
        "Expected rich roof shell blocks, got {}",
        total
    );
    assert!(
        subblocks > 80,
        "Expected slope-matched stairs/slabs anti-aliasing, got {}",
        subblocks
    );
    // Hollow interior right under center of roof 1
    assert_eq!(w.get_id(0, 73, 0), 0, "Roof interior should stay hollow!");
}

#[test]
fn test_parametric_ribbed_vault_and_rose_tracery() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new(&assets);
    w.begin_tx("test_vault", false);
    build_parametric_vault(
        &mut w,
        &json!({
            "cx": 0, "y": 64, "cz": 0,
            "vault_type": "ribbed",
            "arch_profile": "pointed",
            "w": 14, "d": 14, "h": 9, "spring_h": 4,
            "web": "calcite", "rib": "deepslate_bricks", "trim": "chiseled_deepslate"
        }),
    );
    build_parametric_vault(
        &mut w,
        &json!({
            "cx": 24, "y": 64, "cz": 0,
            "vault_type": "rose_tracery",
            "radius": 6.5, "spokes": 12, "rings": 2,
            "rib": "deepslate_bricks", "trim": "stone_bricks", "glass": "cyan_stained_glass"
        }),
    );
    w.commit_tx();

    // Vault center underneath springing must be cleanly open air!
    assert_eq!(w.get_id(0, 66, 0), 0, "Vault underside must be hollow air");
    // Vault crown near y=64+4+9=77 must be solid stone/trim!
    let crown_solid = (76..=79).any(|y| w.get_id(0, y, 0) != 0);
    assert!(crown_solid, "Ribbed vault crown should close overhead");
    // Rose tracery center hub + glass should be placed
    assert_ne!(w.get_id(24, 71, 0), 0, "Rose tracery hub should exist");
}

#[test]
fn test_interior_structural_solver_walkable_spiral_and_trusses() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new(&assets);
    w.begin_tx("test_shell_and_interior", false);

    // Construct a hollow 17x17 shell with a 3-block-tall open doorway + pitched gable roof!
    let stone = w.palette.get_or_insert("stone_bricks");
    for y in 64i32..=75 {
        for z in -8i32..=8 {
            for x in -8i32..=8 {
                let on_wall = x.abs() == 8 || z.abs() == 8;
                if y == 64 || on_wall {
                    w.set_id(x, y, z, stone);
                }
            }
        }
    }
    // Carve 3-wide, 3-tall front entrance on z=8 AND lay exterior entry threshold pad at z=9..10!
    for x in -1..=1 {
        for y in 65..=67 {
            w.set_id(x, y, 8, 0);
        }
        w.set_id(x, 64, 9, stone);
        w.set_id(x, 64, 10, stone);
    }
    // Cap with parametric gable roof (y=75..83)
    build_parametric_roof(
        &mut w,
        &json!({
            "cx": 0, "y": 75, "cz": 0,
            "w": 17, "d": 17, "h": 8,
            "roof_type": "gable", "profile": "linear",
            "roof": "deepslate_tiles", "trim": "polished_deepslate"
        }),
    );

    // Now run the General Interior Structural Solver!
    build_interior_structure(
        &mut w,
        &json!({
            "bounds": [-8, 64, -8, 8, 84, 8],
            "floor_height": 5,
            "bay_size": 5,
            "stair_type": "spiral",
            "truss_style": "king_post",
            "floor": "spruce_planks",
            "beam": "stripped_spruce_log",
            "column": "stone_brick_wall"
        }),
    );
    w.commit_tx();

    // Verify upper story floor slab at y=69 exists INSIDE walls (and NOT outside at x=10!)
    assert_ne!(
        w.get_id(4, 69, 4),
        0,
        "Upper interior floor slab at y=69 should be generated!"
    );
    assert_eq!(
        w.get_id(10, 69, 0),
        0,
        "Interior floor slab must NEVER poke outside shell walls!"
    );

    // Verify exposed roof trusses generated inside attic (y=75..81)
    let mut truss_blocks = 0usize;
    for y in 75..82 {
        for z in -6..=6 {
            for x in -6..=6 {
                let bn = &w.palette.vis(w.get_id(x, y, z)).base_name;
                if bn.contains("spruce") {
                    truss_blocks += 1;
                }
            }
        }
    }
    assert!(
        truss_blocks >= 15,
        "Expected exposed roof trusses inside attic, got {}",
        truss_blocks
    );

    // Verify real Minecraft 0.6x1.8 player walkability audit reaches BOTH ground & upper stories via the spiral staircase!
    let report = analyze_interior(&w, [-9, 64, -9, 9, 84, 10], Some([0, 65, 9]), 12).unwrap();
    assert!(
        !report.rooms.is_empty(),
        "Interior audit should discover rooms"
    );
    let reachable = report
        .rooms
        .iter()
        .filter(|r| r.reachable_by_player)
        .count();
    assert!(
        reachable >= 2,
        "Player (0.6x1.8) should walk from exterior up spiral staircase to upper floor! rooms={:?}",
        report
            .rooms
            .iter()
            .map(|r| (r.floor_y, r.reachable_by_player, r.min_headroom))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_oblique_watertight_and_vanilla_renderer() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new(&assets);
    // 1) Build a 30-degree watertight pitched hall via upgraded op_build_rotated
    crate::ops_geom::op_build_rotated(
        &mut w,
        &json!({
            "kind": "pitched_hall",
            "cx": 0, "y": 64, "cz": 0,
            "yaw": 30.0, "w": 14, "h": 8, "d": 12,
            "roof_h": 6, "watertight": true, "anti_alias": true,
            "wall": "calcite", "trim": "deepslate_bricks", "roof": "deepslate_tiles"
        }),
    )
    .unwrap();
    // Verify interior center (0, 67, 0) is cleanly hollow AND enclosed on all horizontal rays!
    assert_eq!(
        w.get_id(0, 67, 0),
        0,
        "Oblique pitched_hall interior should be hollow"
    );
    // Verify 3D flood-fill from interior (0, 67, 0) CANNOT leak out through diagonal wall pinholes!
    let mut vis: HashSet<(i32, i32, i32)> = HashSet::new();
    let mut q: VecDeque<(i32, i32, i32)> = VecDeque::new();
    vis.insert((0, 67, 0));
    q.push_back((0, 67, 0));
    let mut escaped = false;
    while let Some((x, y, z)) = q.pop_front() {
        if x.abs() > 12 || z.abs() > 12 || !(62..=82).contains(&y) {
            escaped = true;
            break;
        }
        for (dx, dy, dz) in [
            (1, 0, 0),
            (-1, 0, 0),
            (0, 1, 0),
            (0, -1, 0),
            (0, 0, 1),
            (0, 0, -1),
        ] {
            let np = (x + dx, y + dy, z + dz);
            if w.get_id(np.0, np.1, np.2) == 0 && vis.insert(np) {
                q.push_back(np);
            }
        }
    }
    assert!(
        !escaped,
        "30-degree watertight pitched_hall must have ZERO diagonal wall/roof leaks!"
    );

    // 2) Render using Authentic Minecraft Vanilla Shader mode (GPU or CPU fallback) and check non-empty PNG!
    let vcfg = crate::gpu::RenderSettings::vanilla();
    let png = crate::raycast::render_camera_png_ex(
        &w,
        &crate::raycast::CameraView::new(
            [22.0, 82.0, 22.0],
            [0.0, 70.0, 0.0],
            50.0,
            [320, 200],
            180.0,
            "day",
            None,
        ),
        &vcfg,
        None,
    );
    assert!(
        png.len() > 2000 && &png[0..4] == b"\x89PNG",
        "Vanilla renderer should output valid PNG"
    );
}

#[test]
fn test_v113_semantic_interior_furnishing_walkable_and_lived_in() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new(&assets);
    w.begin_tx("test_furnished_teahouse", false);
    let wall = w.palette.get_or_insert("white_concrete");
    let roof = w.palette.get_or_insert("deepslate_tiles");
    let floor = w.palette.get_or_insert("spruce_planks");
    // Build a 17x17 2-story shell (x=-8..8, z=-8..8, y=64..76) with South entrance door at (0, 65..66, 8)
    for x in -8..=8 {
        for z in -8..=8 {
            w.set_id(x, 64, z, floor);
            w.set_id(x, 76, z, roof);
            if x.abs() == 8 || z.abs() == 8 {
                for y in 65..=75 {
                    w.set_id(x, y, z, wall);
                }
            }
        }
    }
    // Carve 2-wide walkable entrance doorway at South wall z=8
    for dx in -1..=0 {
        w.set_id(dx, 65, 8, 0);
        w.set_id(dx, 66, 8, 0);
        w.set_id(dx, 64, 9, floor);
    }

    let rep = build_interior_structure_with_report(
        &mut w,
        &json!({
            "bounds": [-8, 64, -8, 8, 76, 8],
            "floor_height": 5,
            "bay_size": 6,
            "stair_type": "spiral",
            "furnish": true,
            "story_rooms": ["teahouse", "bedroom"],
            "wood": "dark_oak"
        }),
    );
    w.commit_tx();

    assert_eq!(rep["furnished"], true);
    assert_eq!(rep["stories_built"], 2);
    assert!(
        rep["total_furnish_blocks"].as_u64().unwrap_or(0) >= 35,
        "Expected rich lived-in furnishings across 2 stories, got {}",
        rep
    );
    let sf = rep["story_furnishing"].as_array().unwrap();
    assert_eq!(sf[0]["room_type"], "teahouse");
    assert_eq!(sf[1]["room_type"], "bedroom");

    // Verify real 0.6x1.8 player walkability + zero bare/dark/blocked-doorway issues!
    let audit = analyze_interior(&w, [-9, 64, -9, 9, 77, 10], Some([0, 65, 9]), 12).unwrap();
    let reachable = audit.rooms.iter().filter(|r| r.reachable_by_player).count();
    assert!(
        reachable >= 2,
        "Both furnished stories must remain 100% reachable! rooms={:?}",
        audit.rooms
    );
    assert!(
        audit.doorway_clearance_issues.is_empty(),
        "Furnishing must NEVER block entrance doorway! issues={:?}",
        audit.doorway_clearance_issues
    );
    for r in &audit.rooms {
        assert!(
            !r.flags.iter().any(|f| f == "bare_shell"),
            "Furnished story y={} should not be flagged bare_shell! furniture={}",
            r.floor_y,
            r.furniture_blocks
        );
        assert!(
            !r.flags.iter().any(|f| f == "dark"),
            "Furnished story y={} bounds={:?} area={} should have warm lighting! lights={}",
            r.floor_y,
            r.bounds,
            r.floor_area,
            r.light_sources
        );
    }
}
