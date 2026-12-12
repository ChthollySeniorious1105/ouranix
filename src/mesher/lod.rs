use super::chunk::{pack_meta, push_vert16};
use crate::palette::{BlockShape, biome_tint_code, block_tint_kind};
use crate::world::World;
use image::{ImageBuffer, Rgba};
use rayon::prelude::*;
use std::io::Cursor;

/// Far-Field LOD Super-Chunk Mesher (`OLOD` wire format — 4x4 or 8x8 chunks per single Draw Call!).
/// Enables smooth 60-120 FPS preview of colossal 2048x2048+ worlds in Ouranix Studio (<250 total Draw Calls!).
/// level=1: 4x4 chunks (64x64 blocks, step=4 blocks -> 16x16 surface grid, x/z quantized at 1/4 block)
/// level=2: 8x8 chunks (128x128 blocks, step=8 blocks -> 16x16 surface grid, x/z quantized at 1/2 block)
pub fn mesh_lod_superchunk_binary(world: &World, sx: i32, sz: i32, level: u8) -> Vec<u8> {
    let chunks_per_side: i32 = if level <= 1 { 4 } else { 8 };
    let step: i32 = chunks_per_side; // 4 blocks for LOD1, 8 blocks for LOD2 -> always 16x16 sample grid!
    let base_x = sx * chunks_per_side * 16;
    let base_z = sz * chunks_per_side * 16;

    // Sample highest visible block in each (step x step) cell!
    let mut heights = [i32::MIN; 256];
    let mut ids = [0u16; 256];
    let mut wall_ids = [0u16; 256];
    let mut min_y = i32::MAX;
    let mut any = false;

    let sample_stride: i32 = if level <= 1 { 1 } else { 2 }; // LOD1 scans ALL 4x4 columns; LOD2 scans dense 4x4 grid!
    for gz in 0..16usize {
        for gx in 0..16usize {
            let wx0 = base_x + gx as i32 * step;
            let wz0 = base_z + gz as i32 * step;
            // Sample highest SOLID surface block in each (step x step) cell (skip cutout flowers/grass/torches so OLOD never punches sky holes!)
            let mut best_y = i32::MIN;
            let mut best_id = 0u16;
            let mut best_wall_id = 0u16;
            let mut oz = 0;
            while oz < step {
                let wz = wz0 + oz;
                let cz = wz.div_euclid(16);
                let lz = wz.rem_euclid(16) as usize;
                let mut ox = 0;
                while ox < step {
                    let wx = wx0 + ox;
                    let cx = wx.div_euclid(16);
                    if let Some(col) = world.chunks.get(&(cx, cz)) {
                        let lx = wx.rem_euclid(16) as usize;
                        if let Some(mut ty) = col.top_solid_y(lx, lz, world.max_y_limit) {
                            // Walk down past non-solid cutout clutter (flowers, grass, carpets, torches, bars) to find true ground/roof surface!
                            let mut picked_id = 0u16;
                            for _ in 0..8 {
                                let cand = col.get(lx, ty, lz);
                                if cand != 0 {
                                    let cv = world.palette.vis(cand);
                                    if cv.is_full_cube
                                        || cv.is_water
                                        || (cv.shape == BlockShape::FullCube
                                            && !cv.transparent
                                            && cv.baked_model.is_none()
                                            && cv.base_name.ends_with("_leaves"))
                                        || matches!(
                                            cv.shape,
                                            BlockShape::SlabBottom
                                                | BlockShape::SlabTop
                                                | BlockShape::Stair { .. }
                                                | BlockShape::Fluid { .. }
                                        )
                                    {
                                        picked_id = cand;
                                        break;
                                    }
                                }
                                ty -= 1;
                                if ty < world.min_y_limit {
                                    break;
                                }
                            }
                            if picked_id != 0 && ty > best_y {
                                best_y = ty;
                                best_id = picked_id;
                                // Sample a wall block 6 blocks down if solid, preventing dark roofs from smearing black down pale facades!
                                let wall_y = (ty - 6).max(world.min_y_limit);
                                let wid = col.get(lx, wall_y, lz);
                                best_wall_id = if wid != 0 && world.palette.vis(wid).is_full_cube {
                                    wid
                                } else {
                                    picked_id
                                };
                            }
                        }
                    }
                    ox += sample_stride;
                }
                oz += sample_stride;
            }
            if best_id != 0 {
                heights[gz * 16 + gx] = best_y;
                ids[gz * 16 + gx] = best_id;
                wall_ids[gz * 16 + gx] = best_wall_id;
                min_y = min_y.min(best_y - 16);
                any = true;
            }
        }
    }

    let mut opaque: Vec<u16> = Vec::new();
    let mut trans: Vec<u16> = Vec::new();
    let y_origin = if any { (min_y.div_euclid(16)) * 16 } else { 0 };

    if any {
        let xz_mul: u16 = if level <= 1 { 4 } else { 2 }; // x_q = local_block * xz_mul -> fits 0..256 in u16!
        let st_q = (step as u16) * xz_mul;
        let uv_st = (step as u16) * 16;

        for gz in 0..16usize {
            for gx in 0..16usize {
                let id = ids[gz * 16 + gx];
                if id == 0 {
                    continue;
                }
                let ty = heights[gz * 16 + gx];
                let vis = world.palette.vis(id);
                let dst = if vis.transparent {
                    &mut trans
                } else {
                    &mut opaque
                };

                let x0 = (gx as u16) * st_q;
                let x1 = x0 + st_q;
                let z0 = (gz as u16) * st_q;
                let z1 = z0 + st_q;
                let y1 = ((ty + 1 - y_origin).max(0) * 16).min(65535) as u16;

                // Top face (+Y) with biome grass/foliage tint!
                let lod_wx = base_x + gx as i32 * step + step / 2;
                let lod_wz = base_z + gz as i32 * step + step / 2;
                let tk_top = block_tint_kind(&vis.base_name, 0);
                let lod_tint = if tk_top != 0 {
                    world
                        .chunks
                        .get(&(lod_wx.div_euclid(16), lod_wz.div_euclid(16)))
                        .map(|c| {
                            biome_tint_code(
                                world.biome_name(c.get_biome_local(
                                    lod_wx.rem_euclid(16) as usize,
                                    lod_wz.rem_euclid(16) as usize,
                                )),
                                tk_top,
                            )
                        })
                        .unwrap_or(1)
                } else {
                    0
                };
                let v_flag_top = ((lod_tint & 7) as u16) << 1;
                let meta_top = pack_meta(
                    if vis.emissive { 1.18 } else { 1.00 },
                    0,
                    vis.is_water,
                    vis.emissive,
                );
                push_vert16(
                    dst,
                    [x0, y1, z1],
                    [0, uv_st],
                    vis.top_tile,
                    meta_top,
                    v_flag_top,
                );
                push_vert16(
                    dst,
                    [x1, y1, z1],
                    [uv_st, uv_st],
                    vis.top_tile,
                    meta_top,
                    v_flag_top,
                );
                push_vert16(
                    dst,
                    [x1, y1, z0],
                    [uv_st, 0],
                    vis.top_tile,
                    meta_top,
                    v_flag_top,
                );
                push_vert16(
                    dst,
                    [x0, y1, z1],
                    [0, uv_st],
                    vis.top_tile,
                    meta_top,
                    v_flag_top,
                );
                push_vert16(
                    dst,
                    [x1, y1, z0],
                    [uv_st, 0],
                    vis.top_tile,
                    meta_top,
                    v_flag_top,
                );
                push_vert16(
                    dst,
                    [x0, y1, z0],
                    [0, 0],
                    vis.top_tile,
                    meta_top,
                    v_flag_top,
                );

                // Vertical cliff skirts to neighboring lower cells (prevents any visual cracks on slopes!)
                let nbs: [(Option<i32>, u8, f32); 4] = [
                    (
                        if gx + 1 < 16 {
                            Some(heights[gz * 16 + gx + 1])
                        } else {
                            None
                        },
                        2,
                        0.86,
                    ),
                    (
                        if gx > 0 {
                            Some(heights[gz * 16 + gx - 1])
                        } else {
                            None
                        },
                        3,
                        0.80,
                    ),
                    (
                        if gz + 1 < 16 {
                            Some(heights[(gz + 1) * 16 + gx])
                        } else {
                            None
                        },
                        4,
                        0.90,
                    ),
                    (
                        if gz > 0 {
                            Some(heights[(gz - 1) * 16 + gx])
                        } else {
                            None
                        },
                        5,
                        0.74,
                    ),
                ];
                for (nb_opt, nrm_id, shade) in nbs {
                    let nb_h = match nb_opt {
                        Some(h) if h != i32::MIN => h,
                        _ => ty - step,
                    };
                    if nb_h >= ty {
                        continue;
                    }
                    let drop = (ty - nb_h).min(512);
                    let y0 = ((ty + 1 - drop - y_origin).max(0) * 16).min(65535) as u16;
                    let vh = (drop as u16).min(128) * 16;
                    let meta_s = pack_meta(
                        if vis.emissive { 1.18 } else { shade },
                        nrm_id,
                        vis.is_water,
                        vis.emissive,
                    );
                    let q: [(u16, u16, u16, u16, u16); 4] = match nrm_id {
                        2 => [
                            (x1, y0, z1, 0, vh),
                            (x1, y0, z0, uv_st, vh),
                            (x1, y1, z0, uv_st, 0),
                            (x1, y1, z1, 0, 0),
                        ],
                        3 => [
                            (x0, y0, z0, 0, vh),
                            (x0, y0, z1, uv_st, vh),
                            (x0, y1, z1, uv_st, 0),
                            (x0, y1, z0, 0, 0),
                        ],
                        4 => [
                            (x0, y0, z1, 0, vh),
                            (x1, y0, z1, uv_st, vh),
                            (x1, y1, z1, uv_st, 0),
                            (x0, y1, z1, 0, 0),
                        ],
                        _ => [
                            (x1, y0, z0, 0, vh),
                            (x0, y0, z0, uv_st, vh),
                            (x0, y1, z0, uv_st, 0),
                            (x1, y1, z0, 0, 0),
                        ],
                    };
                    let skirt_vis = if drop >= 4 && wall_ids[gz * 16 + gx] != 0 {
                        world.palette.vis(wall_ids[gz * 16 + gx])
                    } else {
                        vis
                    };
                    let skirt_tile = skirt_vis.side_tile;
                    push_vert16(
                        dst,
                        [q[0].0, q[0].1, q[0].2],
                        [q[0].3, q[0].4],
                        skirt_tile,
                        meta_s,
                        0,
                    );
                    push_vert16(
                        dst,
                        [q[1].0, q[1].1, q[1].2],
                        [q[1].3, q[1].4],
                        skirt_tile,
                        meta_s,
                        0,
                    );
                    push_vert16(
                        dst,
                        [q[2].0, q[2].1, q[2].2],
                        [q[2].3, q[2].4],
                        skirt_tile,
                        meta_s,
                        0,
                    );
                    push_vert16(
                        dst,
                        [q[0].0, q[0].1, q[0].2],
                        [q[0].3, q[0].4],
                        skirt_tile,
                        meta_s,
                        0,
                    );
                    push_vert16(
                        dst,
                        [q[2].0, q[2].1, q[2].2],
                        [q[2].3, q[2].4],
                        skirt_tile,
                        meta_s,
                        0,
                    );
                    push_vert16(
                        dst,
                        [q[3].0, q[3].1, q[3].2],
                        [q[3].3, q[3].4],
                        skirt_tile,
                        meta_s,
                        0,
                    );
                }
            }
        }
    }

    let op_verts = (opaque.len() / 8) as u32;
    let tr_verts = (trans.len() / 8) as u32;
    let mut buf = Vec::with_capacity(28 + (opaque.len() + trans.len()) * 2);
    buf.extend_from_slice(b"OLOD");
    buf.extend_from_slice(&sx.to_le_bytes());
    buf.extend_from_slice(&sz.to_le_bytes());
    buf.extend_from_slice(&(level as u32).to_le_bytes());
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

/// Fast top-down Satellite Minimap PNG (offloaded to Hardware GPU when available, CPU Rayon fallback otherwise!)
pub fn render_minimap_png(world: &World, size: u32) -> (Vec<u8>, [i32; 4]) {
    if let Some(gpu_mm) = crate::gpu::gpu_render_minimap_png(world, size) {
        return gpu_mm;
    }
    let sz = size.clamp(64, 512);
    let info = world.info();
    let (min_x, max_x, min_z, max_z) = match info.bounds {
        Some(b) => {
            let span_x = (b.max_x - b.min_x + 1).max(64);
            let span_z = (b.max_z - b.min_z + 1).max(64);
            let span = span_x.max(span_z);
            let cx = (b.min_x + b.max_x) / 2;
            let cz = (b.min_z + b.max_z) / 2;
            (cx - span / 2, cx + span / 2, cz - span / 2, cz + span / 2)
        }
        None => (-128, 128, -128, 128),
    };
    let span_f = (max_x - min_x).max(1) as f32;

    let rows: Vec<Vec<[u8; 4]>> = (0..sz)
        .into_par_iter()
        .map(|py| {
            let wz = min_z + ((py as f32 + 0.5) / sz as f32 * span_f) as i32;
            let mut row = Vec::with_capacity(sz as usize);
            for px in 0..sz {
                let wx = min_x + ((px as f32 + 0.5) / sz as f32 * span_f) as i32;
                let cx = wx.div_euclid(16);
                let cz = wz.div_euclid(16);
                if let Some(col) = world.chunks.get(&(cx, cz)) {
                    let lx = wx.rem_euclid(16) as usize;
                    let lz = wz.rem_euclid(16) as usize;
                    if let Some(ty) = col.top_solid_y(lx, lz, world.max_y_limit) {
                        let id = col.get(lx, ty, lz);
                        let vis = world.palette.vis(id);
                        // Subtle NW hillshade for unmistakable topography!
                        let h_nw = world.surface_y(wx - 2, wz - 2, None);
                        let slope_shade = (1.0 + ((ty - h_nw) as f32 * 0.055).clamp(-0.28, 0.28))
                            .clamp(0.65, 1.25);
                        let r = ((vis.rgb[0] as f32 * slope_shade).clamp(0.0, 255.0)) as u8;
                        let g = ((vis.rgb[1] as f32 * slope_shade).clamp(0.0, 255.0)) as u8;
                        let b = ((vis.rgb[2] as f32 * slope_shade).clamp(0.0, 255.0)) as u8;
                        row.push([r, g, b, 255]);
                        continue;
                    }
                }
                row.push([14, 18, 25, 255]);
            }
            row
        })
        .collect();

    let mut img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(sz, sz);
    for (y, row) in rows.into_iter().enumerate() {
        for (x, px) in row.into_iter().enumerate() {
            img.put_pixel(x as u32, y as u32, Rgba(px));
        }
    }
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png)
        .expect("Minimap PNG failed");
    (out.into_inner(), [min_x, max_x, min_z, max_z])
}
