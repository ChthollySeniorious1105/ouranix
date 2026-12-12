use super::{mesh_chunk_binary, mesh_lod_superchunk_binary};
use crate::world::World;
use std::path::PathBuf;

/// Decoded single-quad summary from an `OCH2` opaque vertex buffer (6 verts = 2 tris = 1 quad).
#[derive(Debug, Clone, Copy)]
struct DecodedQuad {
    normal_id: u8,
    tile: u16,
    min_x: f32,
    max_x: f32,
    min_y: f32,
    max_y: f32,
    min_z: f32,
    max_z: f32,
}

fn decode_och2_opaque_quads(bin: &[u8]) -> Vec<DecodedQuad> {
    assert!(bin.len() >= 24, "OCH2 buffer too short");
    assert_eq!(&bin[0..4], b"OCH2", "unexpected OCH2 magic");
    let cx = i32::from_le_bytes([bin[4], bin[5], bin[6], bin[7]]);
    let cz = i32::from_le_bytes([bin[8], bin[9], bin[10], bin[11]]);
    let y_origin = i32::from_le_bytes([bin[12], bin[13], bin[14], bin[15]]);
    let opaque_verts = u32::from_le_bytes([bin[16], bin[17], bin[18], bin[19]]) as usize;
    assert_eq!(
        opaque_verts % 6,
        0,
        "opaque vertex count must be a multiple of 6"
    );

    let mut quads = Vec::with_capacity(opaque_verts / 6);
    let base_x = (cx * 16) as f32;
    let base_z = (cz * 16) as f32;
    let payload = &bin[24..24 + opaque_verts * 16];

    for q in 0..(opaque_verts / 6) {
        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        let mut min_z = f32::INFINITY;
        let mut max_z = f32::NEG_INFINITY;
        let mut normal_id = 0u8;
        let mut tile = 0u16;

        for vi in 0..6 {
            let off = (q * 6 + vi) * 16;
            let x_q = u16::from_le_bytes([payload[off], payload[off + 1]]);
            let y_q = u16::from_le_bytes([payload[off + 2], payload[off + 3]]);
            let z_q = u16::from_le_bytes([payload[off + 4], payload[off + 5]]);
            let t = u16::from_le_bytes([payload[off + 10], payload[off + 11]]);
            let meta = u16::from_le_bytes([payload[off + 12], payload[off + 13]]);
            let wx = base_x + (x_q as f32 - 64.0) / 32.0;
            let wy = y_origin as f32 + y_q as f32 / 32.0;
            let wz = base_z + (z_q as f32 - 64.0) / 32.0;
            min_x = min_x.min(wx);
            max_x = max_x.max(wx);
            min_y = min_y.min(wy);
            max_y = max_y.max(wy);
            min_z = min_z.min(wz);
            max_z = max_z.max(wz);
            if vi == 0 {
                tile = t;
                normal_id = ((meta >> 8) & 0x7) as u8;
            }
        }
        quads.push(DecodedQuad {
            normal_id,
            tile,
            min_x,
            max_x,
            min_y,
            max_y,
            min_z,
            max_z,
        });
    }
    quads
}

fn has_quad_covering(quads: &[DecodedQuad], normal_id: u8, tile: u16, bounds: [f32; 6]) -> bool {
    const EPS: f32 = 1e-3;
    let [x0, x1, y0, y1, z0, z1] = bounds;
    quads.iter().any(|q| {
        q.normal_id == normal_id
            && q.tile == tile
            && q.min_x <= x0 + EPS
            && q.max_x >= x1 - EPS
            && q.min_y <= y0 + EPS
            && q.max_y >= y1 - EPS
            && q.min_z <= z0 + EPS
            && q.max_z >= z1 - EPS
            // Ensure plane axis matches exactly (e.g. a +Y quad sits at y0==y1)
            && (x0 < x1 - EPS || (q.min_x - x0).abs() <= EPS && (q.max_x - x0).abs() <= EPS)
            && (y0 < y1 - EPS || (q.min_y - y0).abs() <= EPS && (q.max_y - y0).abs() <= EPS)
            && (z0 < z1 - EPS || (q.min_z - z0).abs() <= EPS && (q.max_z - z0).abs() <= EPS)
    })
}

#[test]
fn leaves_do_not_cull_adjacent_solids_or_neighboring_leaves() {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut world = World::new(&assets);

    let moss = world.palette.get_or_insert("moss_block");
    let leaves = world.palette.get_or_insert("oak_leaves[persistent=true]");
    let stone = world.palette.get_or_insert("stone_bricks");

    let moss_top = world.palette.vis(moss).top_tile;
    let leaves_side = world.palette.vis(leaves).side_tile;
    let leaves_bottom = world.palette.vis(leaves).bottom_tile;
    let stone_side = world.palette.vis(stone).side_tile;

    // Planter layout matching the reported Studio bug:
    // - moss_block floor at (4, 64, 4) and (5, 64, 4)
    // - two adjacent oak_leaves directly above at (4, 65, 4) and (5, 65, 4)
    // - opaque stone_bricks curb directly beside left leaf at (3, 65, 4)
    // - separate opaque-to-opaque pair at (10, 64, 10) and (11, 64, 10) to prove normal culling stays active
    world.set_id(4, 64, 4, moss);
    world.set_id(5, 64, 4, moss);
    world.set_id(4, 65, 4, leaves);
    world.set_id(5, 65, 4, leaves);
    world.set_id(3, 65, 4, stone);
    world.set_id(10, 64, 10, stone);
    world.set_id(11, 64, 10, stone);

    let bin = mesh_chunk_binary(&world, 0, 0);
    let quads = decode_och2_opaque_quads(&bin);

    // 1. Moss +Y top face under leaves MUST be emitted (not culled by oak_leaves above)
    assert!(
        has_quad_covering(&quads, 0, moss_top, [4.0, 5.0, 65.0, 65.0, 4.0, 5.0]),
        "moss_block +Y face at (4,64,4) must NOT be culled by oak_leaves above"
    );
    assert!(
        has_quad_covering(&quads, 0, moss_top, [5.0, 6.0, 65.0, 65.0, 4.0, 5.0]),
        "moss_block +Y face at (5,64,4) must NOT be culled by oak_leaves above"
    );

    // 2. Stone +X face beside leaves MUST be emitted (not culled by oak_leaves at x=4)
    assert!(
        has_quad_covering(&quads, 2, stone_side, [4.0, 4.0, 65.0, 66.0, 4.0, 5.0]),
        "stone_bricks +X face at (3,65,4) must NOT be culled by adjacent oak_leaves"
    );

    // 3. Fancy Graphics interior faces between adjacent oak_leaves MUST BOTH be emitted
    assert!(
        has_quad_covering(&quads, 2, leaves_side, [5.0, 5.0, 65.0, 66.0, 4.0, 5.0]),
        "oak_leaves (4,65,4) +X interior face must be emitted next to oak_leaves (5,65,4)"
    );
    assert!(
        has_quad_covering(&quads, 3, leaves_side, [5.0, 5.0, 65.0, 66.0, 4.0, 5.0]),
        "oak_leaves (5,65,4) -X interior face must be emitted next to oak_leaves (4,65,4)"
    );

    // 4. Bottom -Y face of oak_leaves flush against opaque moss_block IS still culled
    assert!(
        !has_quad_covering(&quads, 1, leaves_bottom, [4.0, 5.0, 65.0, 65.0, 4.0, 5.0]),
        "oak_leaves -Y face flush on opaque moss_block should stay culled"
    );

    // 5. Opaque-to-opaque shared faces between stone_bricks (10,64,10) & (11,64,10) ARE still culled
    assert!(
        !has_quad_covering(&quads, 2, stone_side, [11.0, 11.0, 64.0, 65.0, 10.0, 11.0]),
        "opaque stone_bricks +X face into opaque stone_bricks must stay culled"
    );
    assert!(
        !has_quad_covering(&quads, 3, stone_side, [11.0, 11.0, 64.0, 65.0, 10.0, 11.0]),
        "opaque stone_bricks -X face into opaque stone_bricks must stay culled"
    );
}

#[test]
fn lod_superchunk_retains_leaf_canopies() {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut world = World::new(&assets);
    let leaves = world.palette.get_or_insert("oak_leaves[persistent=true]");
    for x in 0..8 {
        for z in 0..8 {
            world.set_id(x, 72, z, leaves);
        }
    }
    let lod1 = mesh_lod_superchunk_binary(&world, 0, 0, 1);
    assert!(lod1.len() >= 24, "OLOD buffer too short");
    assert_eq!(&lod1[0..4], b"OLOD");
    let opaque_verts = u32::from_le_bytes([lod1[16], lod1[17], lod1[18], lod1[19]]);
    assert!(
        opaque_verts > 0,
        "LOD1 superchunk must still render leaf canopies after marking leaves non-occluding"
    );
}
