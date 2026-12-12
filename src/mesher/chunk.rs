use crate::palette::{
    BlockShape, biome_tint_code, block_tint_kind, build_sub_boxes_ex, fluid_corner_heights,
    shape_connects,
};
use crate::world::{World, sec_idx};
use rayon::prelude::*;

/// Compact 16-byte vertex (8 x u16) for BOTH Greedy-Meshed near chunks (OCH2) & Far LOD Super-Chunks (OLOD)!
/// Layout per vertex:
///   [0] x_q: u16   (quantized X relative to chunk/superchunk origin; OCH2: 1/32 blk = 0.5 MC px with +2 blk XZ pad, LOD1: 1/4 blk, LOD2: 1/2 blk)
///   [1] y_q: u16   (quantized Y relative to y_origin; OCH2: 1/32 blk -> 65535 / 32 = 2,047 blocks vertical span!)
///   [2] z_q: u16   (quantized Z relative to chunk/superchunk origin; OCH2: 1/32 blk with +2 blk XZ pad)
///   [3] u_q: u16   (local tiling U in 1/16 tile units -> greedy quads tile crisp 16x16 MC textures!)
///   [4] v_q: u16   (local tiling V in 1/16 tile units)
///   [5] tile: u16  (MC 1.21.11 atlas tile index)
///   [6] meta: u16  (bits 0..8 = light_u8 [200=1.0], bits 8..11 = normal_id 0..5, bit 12 = water, bit 13 = emissive)
///   [7] flags: u16 (0 = greedy fract-tiled UV, 1 = clamped sub-block partial UV)
#[inline]
pub(super) fn pack_meta(light: f32, normal_id: u8, is_water: bool, is_emissive: bool) -> u16 {
    let lu = (light * 200.0).clamp(0.0, 255.0) as u16;
    lu | (((normal_id as u16) & 0x7) << 8)
        | if is_water { 1 << 12 } else { 0 }
        | if is_emissive { 1 << 13 } else { 0 }
}

#[inline]
pub(super) fn push_vert16(
    dst: &mut Vec<u16>,
    pos: [u16; 3],
    uv: [u16; 2],
    tile: u16,
    meta: u16,
    flags: u16,
) {
    dst.push(pos[0]);
    dst.push(pos[1]);
    dst.push(pos[2]);
    dst.push(uv[0]);
    dst.push(uv[1]);
    dst.push(tile);
    dst.push(meta);
    dst.push(flags);
}

#[inline]
fn ao_level(side1: bool, side2: bool, corner: bool) -> u8 {
    if side1 && side2 {
        3
    } else {
        (side1 as u8) + (side2 as u8) + (corner as u8)
    }
}

#[inline]
fn ao_mult(lvl: u8) -> f32 {
    match lvl {
        0 => 1.00,
        1 => 0.86,
        2 => 0.72,
        _ => 0.56,
    }
}

/// Greedy key for merging adjacent FullCube faces with identical material, biome tint & 4-corner AO!
#[derive(Clone, Copy, PartialEq, Eq)]
struct GreedyCell {
    tile: u16,
    flags: u8,   // bit0=trans, bit1=water, bit2=emissive, bits3..6=biome_tint_code (0..6)
    ao_pack: u8, // 2 bits per corner (4 corners = 8 bits!)
}

/// Binary wire format `OCH2` (Greedy-Meshed Near Chunk with Compact 16-byte Vertices!):
///   Header (24 bytes LE):
///     [0..4]   magic = b"OCH2"
///     [4..8]   cx: i32
///     [8..12]  cz: i32
///     [12..16] y_origin: i32  (biased by -2 blocks to allow negative model overhang!)
///     [16..20] opaque_vert_count: u32
///     [20..24] trans_vert_count: u32
///   Payload (1/32 block precision = 0.5 MC pixel; +2 block XZ pad; bit4 of flags = 1/1024 hi-res UV):
///     opaque_verts: [u16; opaque_vert_count * 8]
///     trans_verts:  [u16; trans_vert_count  * 8]
pub fn mesh_chunk_binary(world: &World, cx: i32, cz: i32) -> Vec<u8> {
    const OCH2_PAD: i32 = 2;
    const OCH2_PAD_Q: u16 = (OCH2_PAD as u16) * 32; // 64
    let mut opaque: Vec<u16> = Vec::with_capacity(4096);
    let mut trans: Vec<u16> = Vec::with_capacity(512);
    let mut y_origin: i32 = -OCH2_PAD;

    if let Some(col) = world.chunks.get(&(cx, cz)) {
        if let Some(&first_sy) = col.sections.keys().next() {
            y_origin = first_sy * 16 - OCH2_PAD;
        }
        let bx = cx * 16;
        let bz = cz * 16;

        let col_xn = world.chunks.get(&(cx - 1, cz));
        let col_xp = world.chunks.get(&(cx + 1, cz));
        let col_zn = world.chunks.get(&(cx, cz - 1));
        let col_zp = world.chunks.get(&(cx, cz + 1));

        let get_local = |lx: i32, wy: i32, lz: i32| -> u16 {
            if (0..16).contains(&lx) && (0..16).contains(&lz) {
                col.get(lx as usize, wy, lz as usize)
            } else if lx < 0 && (0..16).contains(&lz) {
                col_xn
                    .map(|c| c.get((lx + 16) as usize, wy, lz as usize))
                    .unwrap_or(0)
            } else if lx >= 16 && (0..16).contains(&lz) {
                col_xp
                    .map(|c| c.get((lx - 16) as usize, wy, lz as usize))
                    .unwrap_or(0)
            } else if lz < 0 && (0..16).contains(&lx) {
                col_zn
                    .map(|c| c.get(lx as usize, wy, (lz + 16) as usize))
                    .unwrap_or(0)
            } else if lz >= 16 && (0..16).contains(&lx) {
                col_zp
                    .map(|c| c.get(lx as usize, wy, (lz - 16) as usize))
                    .unwrap_or(0)
            } else {
                world.get_id(bx + lx, wy, bz + lz)
            }
        };

        let is_occluder = |id: u16| -> bool { id != 0 && world.palette.vis(id).is_full_cube };
        let has_copycats = !world.block_entities.is_empty()
            && world.block_entities.values().any(|be| be.copycat.is_some());

        // ------------------------------------------------------------------
        // PASS 1: TRUE 2D GREEDY MESHING FOR ALL FullCube FACES (6 DIRECTIONS)!
        // Collapses uniform planes by 70%-92% while preserving crisp 16x16 tiling & per-corner AO!
        // ------------------------------------------------------------------
        for (&sy, sec) in &col.sections {
            if sec.non_air == 0 {
                continue;
            }
            let base_y = sy * 16;

            // Face definitions: (normal_id, dir, face_shade, face_slot, u_axis, v_axis, slice_axis)
            // normal_id: 0=+Y, 1=-Y, 2=+X, 3=-X, 4=+Z, 5=-Z
            const DIRS: [(u8, [i32; 3], f32, u8); 6] = [
                (0, [0, 1, 0], 1.00, 0),
                (1, [0, -1, 0], 0.58, 2),
                (2, [1, 0, 0], 0.86, 1),
                (3, [-1, 0, 0], 0.80, 1),
                (4, [0, 0, 1], 0.90, 1),
                (5, [0, 0, -1], 0.74, 1),
            ];

            for &(nrm_id, dir, face_shade, face_slot) in &DIRS {
                // Sweep 16 slices perpendicular to `dir`
                for slice in 0..16usize {
                    let mut mask: [Option<GreedyCell>; 256] = [None; 256];
                    let mut any = false;

                    for v in 0..16usize {
                        for u in 0..16usize {
                            let (lx, ly, lz) = match nrm_id {
                                0 | 1 => (u, slice, v), // Y slice: u=x, v=z
                                2 | 3 => (slice, v, u), // X slice: u=z, v=y
                                _ => (u, v, slice),     // Z slice: u=x, v=y
                            };
                            let id = sec.blocks[sec_idx(lx, ly, lz)];
                            if id == 0 {
                                continue;
                            }
                            let vis = world.palette.vis(id);
                            if vis.shape != BlockShape::FullCube || vis.baked_model.is_some() {
                                continue;
                            }
                            if has_copycats
                                && world
                                    .block_entities
                                    .get(&(bx + lx as i32, base_y + ly as i32, bz + lz as i32))
                                    .and_then(|be| be.copycat.as_ref())
                                    .is_some()
                            {
                                continue;
                            }
                            let wy = base_y + ly as i32;
                            let lxi = lx as i32;
                            let lzi = lz as i32;
                            let nb = get_local(lxi + dir[0], wy + dir[1], lzi + dir[2]);
                            if vis.transparent {
                                if nb == id || is_occluder(nb) {
                                    continue;
                                }
                            } else if is_occluder(nb) {
                                continue;
                            }

                            let tile = match face_slot {
                                0 => vis.top_tile,
                                2 => vis.bottom_tile,
                                _ => vis.side_tile,
                            };

                            // Compute 4-corner AO in consistent (u, v) corner order:
                            // c0=(0,0), c1=(1,0), c2=(1,1), c3=(0,1)
                            let ao_pack = if vis.emissive || vis.transparent {
                                0u8
                            } else {
                                let (ua, va) = match nrm_id {
                                    0 | 1 => ([1, 0, 0], [0, 0, 1]),
                                    2 | 3 => ([0, 0, 1], [0, 1, 0]),
                                    _ => ([1, 0, 0], [0, 1, 0]),
                                };
                                let mut p = 0u8;
                                for (ci, (su, sv)) in
                                    [(-1, -1), (1, -1), (1, 1), (-1, 1)].iter().enumerate()
                                {
                                    let s1 = is_occluder(get_local(
                                        lxi + dir[0] + ua[0] * su,
                                        wy + dir[1] + ua[1] * su,
                                        lzi + dir[2] + ua[2] * su,
                                    ));
                                    let s2 = is_occluder(get_local(
                                        lxi + dir[0] + va[0] * sv,
                                        wy + dir[1] + va[1] * sv,
                                        lzi + dir[2] + va[2] * sv,
                                    ));
                                    let cr = is_occluder(get_local(
                                        lxi + dir[0] + ua[0] * su + va[0] * sv,
                                        wy + dir[1] + ua[1] * su + va[1] * sv,
                                        lzi + dir[2] + ua[2] * su + va[2] * sv,
                                    ));
                                    p |= (ao_level(s1, s2, cr) & 3) << (ci * 2);
                                }
                                p
                            };

                            let tk = block_tint_kind(&vis.base_name, face_slot);
                            let tint_id = if tk != 0 {
                                let bname = world.biome_name(col.get_biome_local(lx, lz));
                                biome_tint_code(bname, tk)
                            } else {
                                0
                            };
                            let flags = (vis.transparent as u8)
                                | ((vis.is_water as u8) << 1)
                                | ((vis.emissive as u8) << 2)
                                | ((tint_id & 7) << 3);
                            mask[v * 16 + u] = Some(GreedyCell {
                                tile,
                                flags,
                                ao_pack,
                            });
                            any = true;
                        }
                    }

                    if !any {
                        continue;
                    }

                    // Greedy rectangle merge over the 16x16 slice mask!
                    for v in 0..16usize {
                        let mut u = 0usize;
                        while u < 16 {
                            let cell = match mask[v * 16 + u] {
                                Some(c) => c,
                                None => {
                                    u += 1;
                                    continue;
                                }
                            };
                            // Expand width along U
                            let mut w = 1usize;
                            while u + w < 16 && mask[v * 16 + u + w] == Some(cell) {
                                w += 1;
                            }
                            // Expand height along V
                            let mut h = 1usize;
                            'grow_h: while v + h < 16 {
                                for du in 0..w {
                                    if mask[(v + h) * 16 + u + du] != Some(cell) {
                                        break 'grow_h;
                                    }
                                }
                                h += 1;
                            }
                            // Clear merged area
                            for dv in 0..h {
                                for du in 0..w {
                                    mask[(v + dv) * 16 + u + du] = None;
                                }
                            }

                            let is_trans = (cell.flags & 1) != 0;
                            let is_water = (cell.flags & 2) != 0;
                            let is_emissive = (cell.flags & 4) != 0;
                            let base_shade = if is_emissive { 1.18 } else { face_shade };
                            let aos = [
                                ao_mult(cell.ao_pack & 3),
                                ao_mult((cell.ao_pack >> 2) & 3),
                                ao_mult((cell.ao_pack >> 4) & 3),
                                ao_mult((cell.ao_pack >> 6) & 3),
                            ];

                            let u0 = (u * 32) as u16;
                            let u1 = ((u + w) * 32) as u16;
                            let v0 = (v * 32) as u16;
                            let v1 = ((v + h) * 32) as u16;
                            let s0 = (slice * 32) as u16;
                            let s1 = ((slice + 1) * 32) as u16;
                            let y_sec_off =
                                (((base_y - y_origin).max(0) as u32) * 32).min(65535 - 512) as u16;

                            let wu = (w * 16) as u16;
                            let hv = (h * 16) as u16;

                            // Build 4 CCW vertices [(x_q, y_q, z_q, tu_q, tv_q, ao_idx)]
                            // Note: X & Z add OCH2_PAD_Q (+2 blocks); Y already has -OCH2_PAD baked into y_origin!
                            let quad: [(u16, u16, u16, u16, u16, usize); 4] = match nrm_id {
                                0 => [
                                    // +Y Top: CCW looking from +Y -> (u0,v1), (u1,v1), (u1,v0), (u0,v0)
                                    (u0 + OCH2_PAD_Q, y_sec_off + s1, v1 + OCH2_PAD_Q, 0, hv, 3),
                                    (u1 + OCH2_PAD_Q, y_sec_off + s1, v1 + OCH2_PAD_Q, wu, hv, 2),
                                    (u1 + OCH2_PAD_Q, y_sec_off + s1, v0 + OCH2_PAD_Q, wu, 0, 1),
                                    (u0 + OCH2_PAD_Q, y_sec_off + s1, v0 + OCH2_PAD_Q, 0, 0, 0),
                                ],
                                1 => [
                                    // -Y Bottom
                                    (u0 + OCH2_PAD_Q, y_sec_off + s0, v0 + OCH2_PAD_Q, 0, 0, 0),
                                    (u1 + OCH2_PAD_Q, y_sec_off + s0, v0 + OCH2_PAD_Q, wu, 0, 1),
                                    (u1 + OCH2_PAD_Q, y_sec_off + s0, v1 + OCH2_PAD_Q, wu, hv, 2),
                                    (u0 + OCH2_PAD_Q, y_sec_off + s0, v1 + OCH2_PAD_Q, 0, hv, 3),
                                ],
                                2 => [
                                    // +X East: u=z, v=y; CCW -> (z1,y0), (z0,y0), (z0,y1), (z1,y1)
                                    (s1 + OCH2_PAD_Q, y_sec_off + v0, u1 + OCH2_PAD_Q, 0, hv, 1),
                                    (s1 + OCH2_PAD_Q, y_sec_off + v0, u0 + OCH2_PAD_Q, wu, hv, 0),
                                    (s1 + OCH2_PAD_Q, y_sec_off + v1, u0 + OCH2_PAD_Q, wu, 0, 3),
                                    (s1 + OCH2_PAD_Q, y_sec_off + v1, u1 + OCH2_PAD_Q, 0, 0, 2),
                                ],
                                3 => [
                                    // -X West: CCW -> (z0,y0), (z1,y0), (z1,y1), (z0,y1)
                                    (s0 + OCH2_PAD_Q, y_sec_off + v0, u0 + OCH2_PAD_Q, 0, hv, 0),
                                    (s0 + OCH2_PAD_Q, y_sec_off + v0, u1 + OCH2_PAD_Q, wu, hv, 1),
                                    (s0 + OCH2_PAD_Q, y_sec_off + v1, u1 + OCH2_PAD_Q, wu, 0, 2),
                                    (s0 + OCH2_PAD_Q, y_sec_off + v1, u0 + OCH2_PAD_Q, 0, 0, 3),
                                ],
                                4 => [
                                    // +Z South: u=x, v=y; CCW -> (x0,y0), (x1,y0), (x1,y1), (x0,y1)
                                    (u0 + OCH2_PAD_Q, y_sec_off + v0, s1 + OCH2_PAD_Q, 0, hv, 0),
                                    (u1 + OCH2_PAD_Q, y_sec_off + v0, s1 + OCH2_PAD_Q, wu, hv, 1),
                                    (u1 + OCH2_PAD_Q, y_sec_off + v1, s1 + OCH2_PAD_Q, wu, 0, 2),
                                    (u0 + OCH2_PAD_Q, y_sec_off + v1, s1 + OCH2_PAD_Q, 0, 0, 3),
                                ],
                                _ => [
                                    // -Z North: CCW -> (x1,y0), (x0,y0), (x0,y1), (x1,y1)
                                    (u1 + OCH2_PAD_Q, y_sec_off + v0, s0 + OCH2_PAD_Q, 0, hv, 1),
                                    (u0 + OCH2_PAD_Q, y_sec_off + v0, s0 + OCH2_PAD_Q, wu, hv, 0),
                                    (u0 + OCH2_PAD_Q, y_sec_off + v1, s0 + OCH2_PAD_Q, wu, 0, 3),
                                    (u1 + OCH2_PAD_Q, y_sec_off + v1, s0 + OCH2_PAD_Q, 0, 0, 2),
                                ],
                            };

                            let dst = if is_trans { &mut trans } else { &mut opaque };
                            let v_flag = (((cell.flags >> 3) & 7) as u16) << 1; // bit0=0 (greedy UV), bits1..3=biome tint
                            let emit = |dst: &mut Vec<u16>, q: (u16, u16, u16, u16, u16, usize)| {
                                let meta =
                                    pack_meta(base_shade * aos[q.5], nrm_id, is_water, is_emissive);
                                push_vert16(
                                    dst,
                                    [q.0, q.1, q.2],
                                    [q.3, q.4],
                                    cell.tile,
                                    meta,
                                    v_flag,
                                );
                            };

                            if aos[quad[0].5] + aos[quad[2].5] > aos[quad[1].5] + aos[quad[3].5] {
                                emit(dst, quad[0]);
                                emit(dst, quad[1]);
                                emit(dst, quad[2]);
                                emit(dst, quad[0]);
                                emit(dst, quad[2]);
                                emit(dst, quad[3]);
                            } else {
                                emit(dst, quad[1]);
                                emit(dst, quad[2]);
                                emit(dst, quad[3]);
                                emit(dst, quad[1]);
                                emit(dst, quad[3]);
                                emit(dst, quad[0]);
                            }

                            u += w;
                        }
                    }
                }
            }

            // ------------------------------------------------------------------
            // PASS 2: CUSTOM 3D MOD MODELS (Multi-Box + Rotated Slopes + 6-Face Hi-Res UV)
            //         & AUTHENTIC VANILLA SUB-BLOCK GEOMETRY (Stairs, Slabs, Walls, Fences, Panes, Lanterns!)
            // ------------------------------------------------------------------
            let mut live_mod_cache: std::collections::HashMap<
                (u16, u16),
                Option<std::sync::Arc<crate::mod_models::BakedBlockModel>>,
            > = std::collections::HashMap::new();
            let mut copycat_cache: std::collections::HashMap<
                (u16, u64),
                Option<std::sync::Arc<crate::mod_models::BakedBlockModel>>,
            > = std::collections::HashMap::new();
            for ly in 0..16usize {
                let wy = base_y + ly as i32;
                let y_blk_off = (wy - y_origin) as f32;
                for lz in 0..16usize {
                    for lx in 0..16usize {
                        let id = sec.blocks[sec_idx(lx, ly, lz)];
                        if id == 0 {
                            continue;
                        }
                        let lxi = lx as i32;
                        let lzi = lz as i32;
                        let wx = bx + lxi;
                        let wz = bz + lzi;
                        let copycat_be = if has_copycats {
                            world
                                .block_entities
                                .get(&(wx, wy, wz))
                                .and_then(|be| be.copycat.as_ref())
                        } else {
                            None
                        };
                        let vis = world.palette.vis(id);
                        let is_pass2_geom = vis.shape != BlockShape::FullCube
                            || vis.baked_model.is_some()
                            || copycat_be.is_some();
                        if !is_pass2_geom && !vis.is_waterlogged {
                            continue;
                        }

                        let id_yp = get_local(lxi, wy + 1, lzi);
                        let id_yn = get_local(lxi, wy - 1, lzi);
                        let id_xp = get_local(lxi + 1, wy, lzi);
                        let id_xn = get_local(lxi - 1, wy, lzi);
                        let id_zp = get_local(lxi, wy, lzi + 1);
                        let id_zn = get_local(lxi, wy, lzi - 1);
                        let occ_yp = is_occluder(id_yp);
                        let occ_yn = is_occluder(id_yn);
                        let occ_xp = is_occluder(id_xp);
                        let occ_xn = is_occluder(id_xn);
                        let occ_zp = is_occluder(id_zp);
                        let occ_zn = is_occluder(id_zn);
                        let nb6 = [id_yp, id_yn, id_xp, id_xn, id_zp, id_zn];
                        let occ6 = [occ_yp, occ_yn, occ_xp, occ_xn, occ_zp, occ_zn];

                        if is_pass2_geom {
                            let dst = if vis.transparent {
                                &mut trans
                            } else {
                                &mut opaque
                            };
                            let live_baked_opt = if let Some(cc) = copycat_be {
                                let ckey = crate::palette::Palette::copycat_cache_key(cc);
                                copycat_cache
                                    .entry((id, ckey))
                                    .or_insert_with(|| world.palette.bake_copycat_model(id, cc))
                                    .as_ref()
                            } else if let Some(kind) = vis.live_mod_conn {
                                let mask = world.palette.live_mod_conn_mask(
                                    id,
                                    kind,
                                    [id_yp, id_yn, id_xp, id_xn, id_zp, id_zn],
                                );
                                live_mod_cache
                                    .entry((id, mask))
                                    .or_insert_with(|| {
                                        world.palette.bake_live_mod_conn(id, kind, mask)
                                    })
                                    .as_ref()
                            } else {
                                vis.baked_model.as_ref()
                            };
                            if let Some(baked) = live_baked_opt {
                                let tk = block_tint_kind(&vis.base_name, 1);
                                let allow_mod_biome_tint =
                                    vis.full_spec.starts_with("minecraft:") || tk != 0 || {
                                        let bn = vis.base_name.as_str();
                                        bn.contains("leaves")
                                            || bn.contains("leaf")
                                            || bn.contains("grass")
                                            || bn.contains("fern")
                                            || bn.contains("bush")
                                            || bn.contains("hedge")
                                            || bn.contains("vine")
                                            || bn.contains("moss")
                                            || bn.contains("foliage")
                                            || bn.contains("plant")
                                            || bn.contains("ivy")
                                            || bn.contains("clover")
                                            || bn.contains("lily")
                                            || bn.contains("lawn")
                                            || bn.contains("turf")
                                            || bn.contains("canopy")
                                    };
                                let biome_tint_id = if allow_mod_biome_tint {
                                    biome_tint_code(
                                        world.biome_name(col.get_biome_local(lx, lz)),
                                        if tk != 0 { tk } else { 2 },
                                    )
                                } else {
                                    0
                                };
                                let is_cross_plant = matches!(vis.shape, BlockShape::CrossPlant);
                                let no_shadow_bit: u16 =
                                    if !baked.casts_shadow { 32u16 } else { 0u16 };
                                for b in &baked.boxes {
                                    for fidx in 0..6usize {
                                        let bf = b.faces[fidx];
                                        if !bf.present {
                                            continue;
                                        }
                                        if bf.cullface < 6 {
                                            let cf = bf.cullface as usize;
                                            if occ6[cf] || (vis.transparent && nb6[cf] == id) {
                                                continue;
                                            }
                                        }
                                        let (raw_pts, sts) = crate::mod_models::box_face_corners(
                                            fidx, b.bmin, b.bmax,
                                        );
                                        let raw_nrm = crate::mod_models::box_face_normal(
                                            fidx, b.bmin, b.bmax,
                                        );
                                        let nrm = if b.has_rot {
                                            crate::mod_models::mat3_vec(b.rot, raw_nrm)
                                        } else {
                                            raw_nrm
                                        };
                                        let (nrm_id, face_shade) = if is_cross_plant {
                                            // Mojang `block/cross.json` uses `"shade": false` -> uniform crisp plant shading!
                                            (0u8, if vis.emissive { 1.18 } else { 0.96 })
                                        } else {
                                            let ax = nrm[0].abs();
                                            let ay = nrm[1].abs();
                                            let az = nrm[2].abs();
                                            let nid: u8 = if ay >= ax && ay >= az {
                                                if nrm[1] >= 0.0 { 0 } else { 1 }
                                            } else if ax >= az {
                                                if nrm[0] >= 0.0 { 2 } else { 3 }
                                            } else if nrm[2] >= 0.0 {
                                                4
                                            } else {
                                                5
                                            };
                                            let sh = if vis.emissive {
                                                1.18
                                            } else {
                                                let sx = if nrm[0] >= 0.0 { 0.86 } else { 0.80 };
                                                let sy = if nrm[1] >= 0.0 { 1.00 } else { 0.58 };
                                                let sz = if nrm[2] >= 0.0 { 0.90 } else { 0.74 };
                                                let w2 = nrm[0] * nrm[0]
                                                    + nrm[1] * nrm[1]
                                                    + nrm[2] * nrm[2];
                                                (sx * nrm[0] * nrm[0]
                                                    + sy * nrm[1] * nrm[1]
                                                    + sz * nrm[2] * nrm[2])
                                                    / w2.max(1e-5)
                                            };
                                            (nid, sh)
                                        };
                                        let meta = pack_meta(
                                            face_shade,
                                            nrm_id,
                                            vis.is_water,
                                            vis.emissive,
                                        );
                                        let tint_id = if bf.tint { biome_tint_id } else { 0 };
                                        // bit0=1 (partial clamp), bits1..3=tint, bit4=1 (1/1024 hi-res UV), bit5=noShadow!
                                        let v_flag = 1u16
                                            | (((tint_id & 7) as u16) << 1)
                                            | 16u16
                                            | no_shadow_bit;

                                        let mut corners_w = [[0.0f32; 3]; 4];
                                        let mut uvs_w = [[0.0f32; 2]; 4];
                                        for ci in 0..4 {
                                            corners_w[ci] = if b.has_rot {
                                                let r =
                                                    crate::mod_models::mat3_vec(b.rot, raw_pts[ci]);
                                                [
                                                    r[0] + b.trans[0],
                                                    r[1] + b.trans[1],
                                                    r[2] + b.trans[2],
                                                ]
                                            } else {
                                                raw_pts[ci]
                                            };
                                            uvs_w[ci] = crate::mod_models::map_face_uv(
                                                bf.uv, bf.uv_rot, sts[ci][0], sts[ci][1],
                                            );
                                        }

                                        let mut push_mv = |ci: usize| {
                                            let c = corners_w[ci];
                                            let uv = uvs_w[ci];
                                            let xq = ((lx as f32 + c[0] + OCH2_PAD as f32) * 32.0)
                                                .round()
                                                .clamp(0.0, 65535.0)
                                                as u16;
                                            let yq = ((y_blk_off + c[1]) * 32.0)
                                                .round()
                                                .clamp(0.0, 65535.0)
                                                as u16;
                                            let zq = ((lz as f32 + c[2] + OCH2_PAD as f32) * 32.0)
                                                .round()
                                                .clamp(0.0, 65535.0)
                                                as u16;
                                            let uq =
                                                (uv[0].clamp(0.0, 1.0) * 1024.0).round() as u16;
                                            let vq =
                                                (uv[1].clamp(0.0, 1.0) * 1024.0).round() as u16;
                                            push_vert16(
                                                dst,
                                                [xq, yq, zq],
                                                [uq, vq],
                                                bf.tile,
                                                meta,
                                                v_flag,
                                            );
                                        };
                                        push_mv(0);
                                        push_mv(1);
                                        push_mv(2);
                                        push_mv(0);
                                        push_mv(2);
                                        push_mv(3);
                                    }
                                }
                                // MC 1.21.9+ / 26.x `*_shelf`: render miniature 3D items sitting inside occupied cubby slots 0..=2!
                                if vis.base_name.ends_with("_shelf")
                                    && let Some(be) = world.block_entities.get(&(wx, wy, wz))
                                    && !be.items.is_empty()
                                {
                                    let facing_code: u8 = if vis.full_spec.contains("facing=east") {
                                        1
                                    } else if vis.full_spec.contains("facing=north") {
                                        2
                                    } else if vis.full_spec.contains("facing=west") {
                                        3
                                    } else {
                                        0 // south (+Z)
                                    };
                                    let (iy0, iy1) = if be.align_items_to_bottom {
                                        (2.2f32 / 16.0, 9.4f32 / 16.0)
                                    } else {
                                        (4.4f32 / 16.0, 11.6f32 / 16.0)
                                    };
                                    for item in &be.items {
                                        if item.slot > 2 || item.id.trim().is_empty() {
                                            continue;
                                        }
                                        let (cx0, cx1) = match item.slot {
                                            0 => (1.8f32 / 16.0, 4.9f32 / 16.0),
                                            1 => (6.4f32 / 16.0, 9.6f32 / 16.0),
                                            _ => (11.1f32 / 16.0, 14.2f32 / 16.0),
                                        };
                                        let (cz0, cz1) = (2.1f32 / 16.0, 4.6f32 / 16.0);
                                        let (x0, x1, z0, z1) = match facing_code {
                                            1 => (cz0, cz1, 1.0 - cx1, 1.0 - cx0),             // east (+X)
                                            2 => (1.0 - cx1, 1.0 - cx0, 1.0 - cz1, 1.0 - cz0), // north (-Z)
                                            3 => (1.0 - cz1, 1.0 - cz0, cx0, cx1), // west (-X)
                                            _ => (cx0, cx1, cz0, cz1),             // south (+Z)
                                        };
                                        let (item_tile, item_emissive) =
                                            world.palette.resolve_item_visual(&item.id);
                                        type ShelfItemFace =
                                            (u8, f32, [[f32; 3]; 4], [[f32; 2]; 4]);
                                        let item_faces: [ShelfItemFace; 6] = [
                                            (
                                                0,
                                                1.00,
                                                [
                                                    [x0, iy1, z1],
                                                    [x1, iy1, z1],
                                                    [x1, iy1, z0],
                                                    [x0, iy1, z0],
                                                ],
                                                [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
                                            ),
                                            (
                                                1,
                                                0.62,
                                                [
                                                    [x0, iy0, z0],
                                                    [x1, iy0, z0],
                                                    [x1, iy0, z1],
                                                    [x0, iy0, z1],
                                                ],
                                                [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                                            ),
                                            (
                                                2,
                                                0.88,
                                                [
                                                    [x1, iy0, z1],
                                                    [x1, iy0, z0],
                                                    [x1, iy1, z0],
                                                    [x1, iy1, z1],
                                                ],
                                                [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
                                            ),
                                            (
                                                3,
                                                0.82,
                                                [
                                                    [x0, iy0, z0],
                                                    [x0, iy0, z1],
                                                    [x0, iy1, z1],
                                                    [x0, iy1, z0],
                                                ],
                                                [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
                                            ),
                                            (
                                                4,
                                                0.92,
                                                [
                                                    [x0, iy0, z1],
                                                    [x1, iy0, z1],
                                                    [x1, iy1, z1],
                                                    [x0, iy1, z1],
                                                ],
                                                [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
                                            ),
                                            (
                                                5,
                                                0.78,
                                                [
                                                    [x1, iy0, z0],
                                                    [x0, iy0, z0],
                                                    [x0, iy1, z0],
                                                    [x1, iy1, z0],
                                                ],
                                                [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
                                            ),
                                        ];
                                        for (nrm_id, shade, corners, uvs) in item_faces {
                                            let meta = pack_meta(
                                                if item_emissive { 1.22 } else { shade },
                                                nrm_id,
                                                false,
                                                item_emissive,
                                            );
                                            let mut push_iv = |ci: usize| {
                                                let c = corners[ci];
                                                let uv = uvs[ci];
                                                let xq = ((lx as f32 + c[0] + OCH2_PAD as f32)
                                                    * 32.0)
                                                    .round()
                                                    .clamp(0.0, 65535.0)
                                                    as u16;
                                                let yq = ((y_blk_off + c[1]) * 32.0)
                                                    .round()
                                                    .clamp(0.0, 65535.0)
                                                    as u16;
                                                let zq = ((lz as f32 + c[2] + OCH2_PAD as f32)
                                                    * 32.0)
                                                    .round()
                                                    .clamp(0.0, 65535.0)
                                                    as u16;
                                                let uq = (uv[0] * 16.0).round() as u16;
                                                let vq = (uv[1] * 16.0).round() as u16;
                                                push_vert16(
                                                    dst,
                                                    [xq, yq, zq],
                                                    [uq, vq],
                                                    item_tile,
                                                    meta,
                                                    1u16,
                                                );
                                            };
                                            push_iv(0);
                                            push_iv(1);
                                            push_iv(2);
                                            push_iv(0);
                                            push_iv(2);
                                            push_iv(3);
                                        }
                                    }
                                }
                            } else if let BlockShape::Fluid { is_lava, .. } = vis.shape {
                                let sample_nb = |dx: i32, dy: i32, dz: i32| -> (bool, bool, u8) {
                                    let nid = get_local(lxi + dx, wy + dy, lzi + dz);
                                    if nid == 0 {
                                        return (false, false, 0);
                                    }
                                    let nv = world.palette.vis(nid);
                                    match nv.shape {
                                        BlockShape::Fluid {
                                            level: nl,
                                            is_lava: nlava,
                                        } if nlava == is_lava => (true, false, nl),
                                        _ if !is_lava && nv.is_waterlogged => (true, false, 0),
                                        _ => (false, nv.is_full_cube, 0),
                                    }
                                };
                                let [h00, h10, h11, h01] = fluid_corner_heights(sample_nb);
                                let is_sloped = (h00 - h10).abs() > 0.01
                                    || (h10 - h11).abs() > 0.01
                                    || (h11 - h01).abs() > 0.01;
                                let top_tile = if is_sloped {
                                    vis.side_tile
                                } else {
                                    vis.top_tile
                                };
                                let same_up = sample_nb(0, 1, 0).0;
                                let same_dn = sample_nb(0, -1, 0).0;
                                let same_xp = sample_nb(1, 0, 0).0;
                                let same_xn = sample_nb(-1, 0, 0).0;
                                let same_zp = sample_nb(0, 0, 1).0;
                                let same_zn = sample_nb(0, 0, -1).0;

                                let tk = block_tint_kind(&vis.base_name, 0);
                                let tint_id = if tk != 0 {
                                    biome_tint_code(
                                        world.biome_name(col.get_biome_local(lx, lz)),
                                        tk,
                                    )
                                } else {
                                    0
                                };
                                let v_flag = 1u16 | (((tint_id & 7) as u16) << 1);

                                let mut push_fv =
                                    |c: [f32; 3],
                                     luv: [f32; 2],
                                     tile: u16,
                                     shade: f32,
                                     nrm_id: u8| {
                                        let xq = ((lx as f32 + c[0] + OCH2_PAD as f32) * 32.0)
                                            .round()
                                            .clamp(0.0, 65535.0)
                                            as u16;
                                        let yq =
                                            ((y_blk_off + c[1]) * 32.0).round().clamp(0.0, 65535.0)
                                                as u16;
                                        let zq = ((lz as f32 + c[2] + OCH2_PAD as f32) * 32.0)
                                            .round()
                                            .clamp(0.0, 65535.0)
                                            as u16;
                                        let uq = (luv[0].clamp(0.0, 1.0) * 16.0).round() as u16;
                                        let vq = (luv[1].clamp(0.0, 1.0) * 16.0).round() as u16;
                                        let meta = pack_meta(
                                            if vis.emissive { 1.18 } else { shade },
                                            nrm_id,
                                            vis.is_water,
                                            vis.emissive,
                                        );
                                        push_vert16(
                                            dst,
                                            [xq, yq, zq],
                                            [uq, vq],
                                            tile,
                                            meta,
                                            v_flag,
                                        );
                                    };

                                // 1. Sloped 4-corner top liquid surface (skipped only when same fluid directly above)
                                if !same_up {
                                    let tc = [
                                        [0.0, h01, 1.0],
                                        [1.0, h11, 1.0],
                                        [1.0, h10, 0.0],
                                        [0.0, h00, 0.0],
                                    ];
                                    let tu = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
                                    if (h01 - h10).abs() <= (h11 - h00).abs() {
                                        for &i in &[0, 1, 2, 0, 2, 3] {
                                            push_fv(tc[i], tu[i], top_tile, 1.00, 0);
                                        }
                                        if vis.transparent {
                                            for &i in &[0, 2, 1, 0, 3, 2] {
                                                push_fv(tc[i], tu[i], top_tile, 0.85, 1);
                                            }
                                        }
                                    } else {
                                        for &i in &[0, 1, 3, 1, 2, 3] {
                                            push_fv(tc[i], tu[i], top_tile, 1.00, 0);
                                        }
                                        if vis.transparent {
                                            for &i in &[0, 3, 1, 1, 3, 2] {
                                                push_fv(tc[i], tu[i], top_tile, 0.85, 1);
                                            }
                                        }
                                    }
                                }

                                // 2. Bottom liquid face
                                if !same_dn && !occ_yn {
                                    let bc = [
                                        [0.0, 0.0, 0.0],
                                        [1.0, 0.0, 0.0],
                                        [1.0, 0.0, 1.0],
                                        [0.0, 0.0, 1.0],
                                    ];
                                    let bu = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
                                    for &i in &[0, 1, 2, 0, 2, 3] {
                                        push_fv(bc[i], bu[i], vis.bottom_tile, 0.58, 1);
                                    }
                                }

                                // 3. Tapered side walls matching exact edge corner heights (h_a, h_b -> 0.0)
                                type FluidSideDef = (bool, u8, f32, [[f32; 3]; 4], [[f32; 2]; 4]);
                                let side_defs: [FluidSideDef; 4] = [
                                    (
                                        same_xp || occ_xp,
                                        2,
                                        0.86,
                                        [
                                            [1.0, 0.0, 1.0],
                                            [1.0, 0.0, 0.0],
                                            [1.0, h10, 0.0],
                                            [1.0, h11, 1.0],
                                        ],
                                        [
                                            [0.0, 1.0],
                                            [1.0, 1.0],
                                            [1.0, 1.0 - h10],
                                            [0.0, 1.0 - h11],
                                        ],
                                    ),
                                    (
                                        same_xn || occ_xn,
                                        3,
                                        0.80,
                                        [
                                            [0.0, 0.0, 0.0],
                                            [0.0, 0.0, 1.0],
                                            [0.0, h01, 1.0],
                                            [0.0, h00, 0.0],
                                        ],
                                        [
                                            [0.0, 1.0],
                                            [1.0, 1.0],
                                            [1.0, 1.0 - h01],
                                            [0.0, 1.0 - h00],
                                        ],
                                    ),
                                    (
                                        same_zp || occ_zp,
                                        4,
                                        0.90,
                                        [
                                            [0.0, 0.0, 1.0],
                                            [1.0, 0.0, 1.0],
                                            [1.0, h11, 1.0],
                                            [0.0, h01, 1.0],
                                        ],
                                        [
                                            [0.0, 1.0],
                                            [1.0, 1.0],
                                            [1.0, 1.0 - h11],
                                            [0.0, 1.0 - h01],
                                        ],
                                    ),
                                    (
                                        same_zn || occ_zn,
                                        5,
                                        0.74,
                                        [
                                            [1.0, 0.0, 0.0],
                                            [0.0, 0.0, 0.0],
                                            [0.0, h00, 0.0],
                                            [1.0, h10, 0.0],
                                        ],
                                        [
                                            [0.0, 1.0],
                                            [1.0, 1.0],
                                            [1.0, 1.0 - h00],
                                            [0.0, 1.0 - h10],
                                        ],
                                    ),
                                ];
                                for (culled, nrm_id, shade, sc, su) in side_defs {
                                    if culled {
                                        continue;
                                    }
                                    for &i in &[0, 1, 2, 0, 2, 3] {
                                        push_fv(sc[i], su[i], vis.side_tile, shade, nrm_id);
                                    }
                                }
                            } else if vis.shape == BlockShape::CrossPlant {
                                // Authentic Mojang ±45° crossed diagonal 2D planes for flowers, grass, ferns, bushes, saplings, crops!
                                // Uses full [0..1, 0..1] UV (never cropped thick boxes), double-sided for 360° visibility, crisp alpha-cutout!
                                let tile = vis.side_tile;
                                let tk = block_tint_kind(&vis.base_name, 1);
                                let tint_id = if tk != 0 {
                                    biome_tint_code(
                                        world.biome_name(col.get_biome_local(lx, lz)),
                                        tk,
                                    )
                                } else {
                                    0
                                };
                                let v_flag = 1u16 | (((tint_id & 7) as u16) << 1) | 32u16;
                                let shade = if vis.emissive { 1.18 } else { 0.94 };
                                let meta = pack_meta(shade, 0, false, vis.emissive);
                                let mut push_cv = |c: [f32; 3], uv: [f32; 2]| {
                                    let xq = ((lx as f32 + c[0] + OCH2_PAD as f32) * 32.0)
                                        .round()
                                        .clamp(0.0, 65535.0)
                                        as u16;
                                    let yq = ((y_blk_off + c[1]) * 32.0).round().clamp(0.0, 65535.0)
                                        as u16;
                                    let zq = ((lz as f32 + c[2] + OCH2_PAD as f32) * 32.0)
                                        .round()
                                        .clamp(0.0, 65535.0)
                                        as u16;
                                    let uq = (uv[0] * 16.0).round() as u16;
                                    let vq = (uv[1] * 16.0).round() as u16;
                                    push_vert16(dst, [xq, yq, zq], [uq, vq], tile, meta, v_flag);
                                };
                                const A: f32 = 0.1464;
                                const B: f32 = 0.8536;
                                let planes: [[[f32; 3]; 4]; 2] = [
                                    [[A, 0.0, A], [B, 0.0, B], [B, 1.0, B], [A, 1.0, A]],
                                    [[A, 0.0, B], [B, 0.0, A], [B, 1.0, A], [A, 1.0, B]],
                                ];
                                let uvs: [[f32; 2]; 4] =
                                    [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
                                for p in &planes {
                                    for &ci in &[0usize, 1, 2, 0, 2, 3] {
                                        push_cv(p[ci], uvs[ci]);
                                    }
                                    for &ci in &[0usize, 2, 1, 0, 3, 2] {
                                        push_cv(p[ci], uvs[ci]);
                                    }
                                }
                            } else if vis.shape == BlockShape::Carpet
                                && matches!(
                                    vis.base_name.as_str(),
                                    "pink_petals" | "wildflowers" | "lily_pad" | "leaf_litter"
                                )
                            {
                                // Flat cutout ground flora (pink_petals, wildflowers, lily_pad, leaf_litter): crisp full-UV horizontal plane!
                                let tile = vis.top_tile;
                                let tk = block_tint_kind(&vis.base_name, 0);
                                let tint_id = if tk != 0 {
                                    biome_tint_code(
                                        world.biome_name(col.get_biome_local(lx, lz)),
                                        tk,
                                    )
                                } else {
                                    0
                                };
                                let v_flag = 1u16 | (((tint_id & 7) as u16) << 1) | 32u16;
                                let meta_top = pack_meta(
                                    if vis.emissive { 1.18 } else { 0.98 },
                                    0,
                                    false,
                                    vis.emissive,
                                );
                                let meta_bot = pack_meta(0.76, 1, false, vis.emissive);
                                let mut push_gv = |c: [f32; 3], uv: [f32; 2], m: u16| {
                                    let xq = ((lx as f32 + c[0] + OCH2_PAD as f32) * 32.0)
                                        .round()
                                        .clamp(0.0, 65535.0)
                                        as u16;
                                    let yq = ((y_blk_off + c[1]) * 32.0).round().clamp(0.0, 65535.0)
                                        as u16;
                                    let zq = ((lz as f32 + c[2] + OCH2_PAD as f32) * 32.0)
                                        .round()
                                        .clamp(0.0, 65535.0)
                                        as u16;
                                    let uq = (uv[0] * 16.0).round() as u16;
                                    let vq = (uv[1] * 16.0).round() as u16;
                                    push_vert16(dst, [xq, yq, zq], [uq, vq], tile, m, v_flag);
                                };
                                let y_plane = 0.0625;
                                let corners = [
                                    [0.0, y_plane, 1.0],
                                    [1.0, y_plane, 1.0],
                                    [1.0, y_plane, 0.0],
                                    [0.0, y_plane, 0.0],
                                ];
                                let uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
                                for &ci in &[0usize, 1, 2, 0, 2, 3] {
                                    push_gv(corners[ci], uvs[ci], meta_top);
                                }
                                for &ci in &[0usize, 2, 1, 0, 3, 2] {
                                    push_gv(corners[ci], uvs[ci], meta_bot);
                                }
                            } else {
                                let (cxn, cxp, czn, czp) = match vis.shape {
                                    BlockShape::WallPost
                                    | BlockShape::FencePost
                                    | BlockShape::PaneThin => (
                                        shape_connects(
                                            vis.shape,
                                            world.palette.vis(get_local(lxi - 1, wy, lzi)),
                                        ),
                                        shape_connects(
                                            vis.shape,
                                            world.palette.vis(get_local(lxi + 1, wy, lzi)),
                                        ),
                                        shape_connects(
                                            vis.shape,
                                            world.palette.vis(get_local(lxi, wy, lzi - 1)),
                                        ),
                                        shape_connects(
                                            vis.shape,
                                            world.palette.vis(get_local(lxi, wy, lzi + 1)),
                                        ),
                                    ),
                                    _ => (false, false, false, false),
                                };
                                let wall_tall = matches!(vis.shape, BlockShape::WallPost) && {
                                    let av = world.palette.vis(get_local(lxi, wy + 1, lzi));
                                    av.is_full_cube || matches!(av.shape, BlockShape::WallPost)
                                };
                                let (sub_boxes, n_boxes) =
                                    build_sub_boxes_ex(vis.shape, cxn, cxp, czn, czp, wall_tall);

                                for b in &sub_boxes[..n_boxes] {
                                    let [x0, y0, z0, x1, y1, z1] = *b;
                                    type MeshSubFace =
                                        (bool, u8, u8, f32, [[f32; 3]; 4], [[f32; 2]; 4]);
                                    let sub_faces: [MeshSubFace; 6] = [
                                        (
                                            y1 >= 0.999 && occ_yp,
                                            0,
                                            0,
                                            1.00,
                                            [
                                                [x0, y1, z1],
                                                [x1, y1, z1],
                                                [x1, y1, z0],
                                                [x0, y1, z0],
                                            ],
                                            [[x0, z1], [x1, z1], [x1, z0], [x0, z0]],
                                        ),
                                        (
                                            y0 <= 0.001 && occ_yn,
                                            1,
                                            2,
                                            0.58,
                                            [
                                                [x0, y0, z0],
                                                [x1, y0, z0],
                                                [x1, y0, z1],
                                                [x0, y0, z1],
                                            ],
                                            [[x0, z0], [x1, z0], [x1, z1], [x0, z1]],
                                        ),
                                        (
                                            x1 >= 0.999 && occ_xp,
                                            2,
                                            1,
                                            0.86,
                                            [
                                                [x1, y0, z1],
                                                [x1, y0, z0],
                                                [x1, y1, z0],
                                                [x1, y1, z1],
                                            ],
                                            [
                                                [1.0 - z1, 1.0 - y0],
                                                [1.0 - z0, 1.0 - y0],
                                                [1.0 - z0, 1.0 - y1],
                                                [1.0 - z1, 1.0 - y1],
                                            ],
                                        ),
                                        (
                                            x0 <= 0.001 && occ_xn,
                                            3,
                                            1,
                                            0.80,
                                            [
                                                [x0, y0, z0],
                                                [x0, y0, z1],
                                                [x0, y1, z1],
                                                [x0, y1, z0],
                                            ],
                                            [
                                                [z0, 1.0 - y0],
                                                [z1, 1.0 - y0],
                                                [z1, 1.0 - y1],
                                                [z0, 1.0 - y1],
                                            ],
                                        ),
                                        (
                                            z1 >= 0.999 && occ_zp,
                                            4,
                                            1,
                                            0.90,
                                            [
                                                [x0, y0, z1],
                                                [x1, y0, z1],
                                                [x1, y1, z1],
                                                [x0, y1, z1],
                                            ],
                                            [
                                                [x0, 1.0 - y0],
                                                [x1, 1.0 - y0],
                                                [x1, 1.0 - y1],
                                                [x0, 1.0 - y1],
                                            ],
                                        ),
                                        (
                                            z0 <= 0.001 && occ_zn,
                                            5,
                                            1,
                                            0.74,
                                            [
                                                [x1, y0, z0],
                                                [x0, y0, z0],
                                                [x0, y1, z0],
                                                [x1, y1, z0],
                                            ],
                                            [
                                                [1.0 - x1, 1.0 - y0],
                                                [1.0 - x0, 1.0 - y0],
                                                [1.0 - x0, 1.0 - y1],
                                                [1.0 - x1, 1.0 - y1],
                                            ],
                                        ),
                                    ];
                                    for (culled, nrm_id, face_slot, face_shade, corners, luvs) in
                                        sub_faces
                                    {
                                        if culled {
                                            continue;
                                        }
                                        let tile = match face_slot {
                                            0 => vis.top_tile,
                                            2 => vis.bottom_tile,
                                            _ => vis.side_tile,
                                        };
                                        let meta = pack_meta(
                                            if vis.emissive { 1.18 } else { face_shade },
                                            nrm_id,
                                            vis.is_water,
                                            vis.emissive,
                                        );
                                        let tk = block_tint_kind(&vis.base_name, face_slot);
                                        let tint_id = if tk != 0 {
                                            biome_tint_code(
                                                world.biome_name(col.get_biome_local(lx, lz)),
                                                tk,
                                            )
                                        } else {
                                            0
                                        };
                                        let v_flag = 1u16 | (((tint_id & 7) as u16) << 1);
                                        let mut push_sv = |ci: usize| {
                                            let c = corners[ci];
                                            let luv = luvs[ci];
                                            let xq = ((lx as f32 + c[0] + OCH2_PAD as f32) * 32.0)
                                                .round()
                                                .clamp(0.0, 65535.0)
                                                as u16;
                                            let yq = ((y_blk_off + c[1]) * 32.0)
                                                .round()
                                                .clamp(0.0, 65535.0)
                                                as u16;
                                            let zq = ((lz as f32 + c[2] + OCH2_PAD as f32) * 32.0)
                                                .round()
                                                .clamp(0.0, 65535.0)
                                                as u16;
                                            let uq = (luv[0].clamp(0.0, 1.0) * 16.0).round() as u16;
                                            let vq = (luv[1].clamp(0.0, 1.0) * 16.0).round() as u16;
                                            push_vert16(
                                                dst,
                                                [xq, yq, zq],
                                                [uq, vq],
                                                tile,
                                                meta,
                                                v_flag,
                                            );
                                        };
                                        push_sv(0);
                                        push_sv(1);
                                        push_sv(2);
                                        push_sv(0);
                                        push_sv(2);
                                        push_sv(3);
                                    }
                                }
                            }
                        }

                        // Pillar 2: translucent static water overlay for ANY `waterlogged=true` block
                        // (stairs, slabs, grates, trapdoors, fences, walls, shelves, lanterns, campfires, etc.)
                        if vis.is_waterlogged {
                            let is_water_nb = |dx: i32, dy: i32, dz: i32| -> bool {
                                let nid = get_local(lxi + dx, wy + dy, lzi + dz);
                                if nid == 0 {
                                    return false;
                                }
                                let nv = world.palette.vis(nid);
                                nv.is_water || nv.is_waterlogged
                            };
                            let w_up = is_water_nb(0, 1, 0);
                            let w_dn = is_water_nb(0, -1, 0);
                            let w_xp = is_water_nb(1, 0, 0);
                            let w_xn = is_water_nb(-1, 0, 0);
                            let w_zp = is_water_nb(0, 0, 1);
                            let w_zn = is_water_nb(0, 0, -1);
                            let wh: f32 = if w_up { 1.0 } else { 8.0 / 9.0 };
                            let w_tile = world.palette.water_tile();
                            let mut push_wv =
                                |c: [f32; 3], luv: [f32; 2], shade: f32, nrm_id: u8| {
                                    let xq = ((lx as f32 + c[0] + OCH2_PAD as f32) * 32.0)
                                        .round()
                                        .clamp(0.0, 65535.0)
                                        as u16;
                                    let yq = ((y_blk_off + c[1]) * 32.0).round().clamp(0.0, 65535.0)
                                        as u16;
                                    let zq = ((lz as f32 + c[2] + OCH2_PAD as f32) * 32.0)
                                        .round()
                                        .clamp(0.0, 65535.0)
                                        as u16;
                                    let uq = (luv[0].clamp(0.0, 1.0) * 16.0).round() as u16;
                                    let vq = (luv[1].clamp(0.0, 1.0) * 16.0).round() as u16;
                                    let meta = pack_meta(shade, nrm_id, true, false);
                                    push_vert16(
                                        &mut trans,
                                        [xq, yq, zq],
                                        [uq, vq],
                                        w_tile,
                                        meta,
                                        1u16,
                                    );
                                };
                            if !w_up {
                                let tc = [
                                    [0.0, wh, 1.0],
                                    [1.0, wh, 1.0],
                                    [1.0, wh, 0.0],
                                    [0.0, wh, 0.0],
                                ];
                                let tu = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
                                for &i in &[0, 1, 2, 0, 2, 3] {
                                    push_wv(tc[i], tu[i], 1.00, 0);
                                }
                                for &i in &[0, 2, 1, 0, 3, 2] {
                                    push_wv(tc[i], tu[i], 0.85, 1);
                                }
                            }
                            if !w_dn && !occ_yn {
                                let bc = [
                                    [0.0, 0.0, 0.0],
                                    [1.0, 0.0, 0.0],
                                    [1.0, 0.0, 1.0],
                                    [0.0, 0.0, 1.0],
                                ];
                                let bu = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
                                for &i in &[0, 1, 2, 0, 2, 3] {
                                    push_wv(bc[i], bu[i], 0.58, 1);
                                }
                            }
                            type WaterSideDef = (bool, u8, f32, [[f32; 3]; 4], [[f32; 2]; 4]);
                            let w_sides: [WaterSideDef; 4] = [
                                (
                                    w_xp || occ_xp,
                                    2,
                                    0.86,
                                    [
                                        [1.0, 0.0, 1.0],
                                        [1.0, 0.0, 0.0],
                                        [1.0, wh, 0.0],
                                        [1.0, wh, 1.0],
                                    ],
                                    [[0.0, 1.0], [1.0, 1.0], [1.0, 1.0 - wh], [0.0, 1.0 - wh]],
                                ),
                                (
                                    w_xn || occ_xn,
                                    3,
                                    0.80,
                                    [
                                        [0.0, 0.0, 0.0],
                                        [0.0, 0.0, 1.0],
                                        [0.0, wh, 1.0],
                                        [0.0, wh, 0.0],
                                    ],
                                    [[0.0, 1.0], [1.0, 1.0], [1.0, 1.0 - wh], [0.0, 1.0 - wh]],
                                ),
                                (
                                    w_zp || occ_zp,
                                    4,
                                    0.90,
                                    [
                                        [0.0, 0.0, 1.0],
                                        [1.0, 0.0, 1.0],
                                        [1.0, wh, 1.0],
                                        [0.0, wh, 1.0],
                                    ],
                                    [[0.0, 1.0], [1.0, 1.0], [1.0, 1.0 - wh], [0.0, 1.0 - wh]],
                                ),
                                (
                                    w_zn || occ_zn,
                                    5,
                                    0.74,
                                    [
                                        [1.0, 0.0, 0.0],
                                        [0.0, 0.0, 0.0],
                                        [0.0, wh, 0.0],
                                        [1.0, wh, 0.0],
                                    ],
                                    [[0.0, 1.0], [1.0, 1.0], [1.0, 1.0 - wh], [0.0, 1.0 - wh]],
                                ),
                            ];
                            for (culled, nrm_id, shade, sc, su) in w_sides {
                                if culled {
                                    continue;
                                }
                                for &i in &[0, 1, 2, 0, 2, 3] {
                                    push_wv(sc[i], su[i], shade, nrm_id);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let op_verts = (opaque.len() / 8) as u32;
    let tr_verts = (trans.len() / 8) as u32;
    let mut buf = Vec::with_capacity(24 + (opaque.len() + trans.len()) * 2);
    buf.extend_from_slice(b"OCH2");
    buf.extend_from_slice(&cx.to_le_bytes());
    buf.extend_from_slice(&cz.to_le_bytes());
    buf.extend_from_slice(&y_origin.to_le_bytes());
    buf.extend_from_slice(&op_verts.to_le_bytes());
    buf.extend_from_slice(&tr_verts.to_le_bytes());
    for &v in &opaque {
        buf.extend_from_slice(&v.to_le_bytes());
    }
    for &v in &trans {
        buf.extend_from_slice(&v.to_le_bytes());
    }
    buf
}

pub fn mesh_chunks_parallel(world: &World, chunks: &[(i32, i32)]) -> Vec<Vec<u8>> {
    chunks
        .par_iter()
        .map(|&(cx, cz)| mesh_chunk_binary(world, cx, cz))
        .collect()
}
