use super::*;
use crate::palette::{BlockShape, fluid_corner_heights};
use std::path::Path;

#[test]
fn test_sloped_fluid_levels_mesh_and_corner_heights() {
    let assets = Path::new("assets");
    if !assets.join("atlas_meta.json").is_file() {
        return;
    }
    // 1. Verify corner height continuity & slope across level=0..7 inside stone banks
    let mut world = World::new(assets);
    let stone = world.palette.get_or_insert("minecraft:stone_bricks");
    for x in 0..=8 {
        world.set_id(x, 63, 1, stone);
        world.set_id(x, 64, 0, stone);
        world.set_id(x, 64, 2, stone);
    }
    world.set_id(0, 64, 1, stone);
    for lvl in 0..=7u8 {
        let wid = world
            .palette
            .get_or_insert(&format!("minecraft:water[level={}]", lvl));
        world.set_id(1 + lvl as i32, 64, 1, wid);
    }
    // Check corner heights monotonically descend from level=0 to level=7!
    let mut prev_h = 1.0f32;
    for lvl in 0..=7i32 {
        let bx = 1 + lvl;
        let corners = fluid_corner_heights(|dx, dy, dz| {
            let nid = world.get_id(bx + dx, 64 + dy, 1 + dz);
            if nid == 0 {
                return (false, false, 0);
            }
            let nv = world.palette.vis(nid);
            match nv.shape {
                BlockShape::Fluid {
                    level: nl,
                    is_lava: false,
                } => (true, false, nl),
                _ => (false, nv.is_full_cube, 0),
            }
        });
        // West edge (h00==h01) must be >= East edge (h10==h11), and East edge must strictly descend!
        assert!((corners[0] - corners[3]).abs() < 1e-4);
        assert!((corners[1] - corners[2]).abs() < 1e-4);
        assert!(
            corners[0] >= corners[1],
            "Level {} should slope down: {:?}",
            lvl,
            corners
        );
        assert!(
            corners[1] < prev_h,
            "Level {} east edge did not descend below prev {}",
            lvl,
            prev_h
        );
        prev_h = corners[1];
    }

    // 2. Verify OCH2 mesher emits valid transparent vertices with sloped sub-block Y coords!
    let och2 = mesh_chunk_binary(&world, 0, 0);
    assert_eq!(&och2[0..4], b"OCH2");
    let tr_verts = u32::from_le_bytes([och2[20], och2[21], och2[22], och2[23]]);
    assert!(
        tr_verts >= 8 * 6,
        "Expected sloped fluid mesh triangles, got {} verts",
        tr_verts
    );

    // 3. Verify waterfall (water directly above) locks all 4 corners to 1.0!
    let w0 = world.palette.get_or_insert("minecraft:water[level=0]");
    world.set_id(1, 65, 1, w0);
    let wf_corners = fluid_corner_heights(|dx, dy, dz| {
        let nid = world.get_id(1 + dx, 64 + dy, 1 + dz);
        if nid == 0 {
            return (false, false, 0);
        }
        let nv = world.palette.vis(nid);
        match nv.shape {
            BlockShape::Fluid {
                level: nl,
                is_lava: false,
            } => (true, false, nl),
            _ => (false, nv.is_full_cube, 0),
        }
    });
    assert_eq!(wf_corners, [1.0, 1.0, 1.0, 1.0]);
}

#[test]
fn test_dirty_chunk_set_16x16x16_boundary_expansion_and_coalescing() {
    let mut ds = DirtyChunkSet::new(40);
    assert!(ds.is_empty());

    // 1. Interior voxel (8, 72, 8) touches ONLY section (0, 4, 0) & column (0, 0)
    ds.mark_voxel(8, 72, 8);
    assert_eq!(ds.len_sections(), 1);
    assert_eq!(ds.len_columns(), 1);
    assert!(ds.sections.contains(&(0, 4, 0)));

    // 2. Boundary voxel (0, 64, 15) touches section (0, 4, 0) AND exact touching neighbors (-1,4,0), (0,3,0), (0,4,1)
    ds.mark_voxel(0, 64, 15);
    assert!(ds.sections.contains(&(0, 4, 0)));
    assert!(ds.sections.contains(&(-1, 4, 0)));
    assert!(ds.sections.contains(&(0, 3, 0)));
    assert!(ds.sections.contains(&(0, 4, 1)));
    assert_eq!(ds.len_sections(), 4);
    assert_eq!(ds.len_columns(), 3);

    // 3. Repeated high-frequency writes to same chunk coalesce cleanly without duplicating entries
    for lx in 1..15 {
        ds.mark_voxel(lx, 70, 5);
    }
    assert_eq!(ds.len_columns(), 3);

    // 4. Coalesce throttle window holds flush until >= 40ms elapsed
    assert!(!ds.should_flush(Instant::now()));
    assert!(ds.should_flush(Instant::now() + Duration::from_millis(45)));

    let (cols, secs) = ds.drain_coalesced();
    assert_eq!(cols.len(), 3);
    assert_eq!(secs.len(), 4);
    assert!(ds.is_empty());
}
