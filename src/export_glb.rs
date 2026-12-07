use crate::palette::{
    BlockShape, biome_tint_code, block_tint_kind, build_sub_boxes, shape_connects,
};
use crate::world::{World, sec_idx};
use image::{ImageBuffer, Rgba};
use serde::Serialize;
use serde_json::json;
use std::collections::HashMap;
use std::fs;
use std::io::Cursor;
use std::path::Path;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

// ============================================================================
// PART 1: NATIVE SINGLE-FILE glTF 2.0 BINARY (.glb) 3D MESH EXPORTER
// Zero external glTF dependencies · Embedded crisp pixel-art atlas PNG ·
// Opaque / Translucent / Emissive PBR materials · Instant Blender / UE5 / C4D!
// ============================================================================

#[derive(Debug, Clone, Serialize)]
pub struct GlbExportResult {
    pub path: String,
    pub filename: String,
    pub vertices: usize,
    pub triangles: usize,
    pub blocks: usize,
    pub materials: usize,
    pub file_size_bytes: u64,
    pub elapsed_ms: u64,
    pub center_offset: [f32; 3],
}

#[derive(Default)]
struct PrimBuilder {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colors: Vec<[u8; 4]>,
    indices: Vec<u32>,
}

impl PrimBuilder {
    fn push_quad(
        &mut self,
        corners: [[f32; 3]; 4],
        normal: [f32; 3],
        uvs: [[f32; 2]; 4],
        colors: [[u8; 4]; 4],
        flip_diag: bool,
    ) {
        let base = self.positions.len() as u32;
        for i in 0..4 {
            self.positions.push(corners[i]);
            self.normals.push(normal);
            self.uvs.push(uvs[i]);
            self.colors.push(colors[i]);
        }
        if flip_diag {
            self.indices.extend_from_slice(&[
                base + 1,
                base + 2,
                base + 3,
                base + 1,
                base + 3,
                base,
            ]);
        } else {
            self.indices
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }
}

#[inline]
fn biome_tint_rgb(tint_id: u8) -> [f32; 3] {
    match tint_id {
        1 => [0.56, 0.84, 0.41], // plains/forest lush green
        2 => [0.46, 0.86, 0.38], // jungle/cherry vivid emerald
        3 => [0.44, 0.72, 0.56], // alpine/taiga pine teal
        4 => [0.76, 0.74, 0.38], // desert/savanna dry olive
        5 => [0.44, 0.54, 0.34], // swamp marsh moss
        6 => [0.56, 0.64, 0.56], // pale/stony ash-green
        _ => [1.0, 1.0, 1.0],
    }
}

#[inline]
fn ao_factor(side1: bool, side2: bool, corner: bool) -> f32 {
    let lvl = if side1 && side2 {
        3
    } else {
        (side1 as u8) + (side2 as u8) + (corner as u8)
    };
    match lvl {
        0 => 1.00,
        1 => 0.87,
        2 => 0.74,
        _ => 0.60,
    }
}

#[inline]
fn tile_uv_rect(tile: u16, grid_cols: f32, atlas_px: f32) -> (f32, f32, f32, f32) {
    let cols = grid_cols.max(1.0);
    let tx = (tile as u32 % cols as u32) as f32;
    let ty = (tile as u32 / cols as u32) as f32;
    let cell = 1.0 / cols;
    // Slight 0.25-texel inset avoids adjacent tile bleed in Blender/UE5 texture sampling!
    let eps = (0.25 / atlas_px.max(64.0)).min(cell * 0.04);
    let u0 = tx * cell + eps;
    let v0 = ty * cell + eps;
    let u1 = (tx + 1.0) * cell - eps;
    let v1 = (ty + 1.0) * cell - eps;
    (u0, v0, u1, v1)
}

#[inline]
fn map_tile_uv(tile: u16, grid_cols: f32, atlas_px: f32, lu: f32, lv: f32) -> [f32; 2] {
    let (u0, v0, u1, v1) = tile_uv_rect(tile, grid_cols, atlas_px);
    [
        u0 + (u1 - u0) * lu.clamp(0.0, 1.0),
        v0 + (v1 - v0) * lv.clamp(0.0, 1.0),
    ]
}

fn sanitize_stem(raw: &str) -> String {
    let s: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if s.is_empty() {
        "Ouranix_Model".to_string()
    } else {
        s
    }
}

fn encode_palette_atlas_png(world: &World) -> Result<Vec<u8>, String> {
    let px = world.palette.atlas_px;
    let raw = (*world.palette.atlas_rgba).clone();
    let img = ImageBuffer::<Rgba<u8>, Vec<u8>>::from_raw(px, px, raw)
        .ok_or_else(|| "Atlas RGBA 尺寸与缓冲区不匹配".to_string())?;
    let mut cur = Cursor::new(Vec::new());
    img.write_to(&mut cur, image::ImageFormat::Png)
        .map_err(|e| format!("编码纹理图集 PNG 失败: {}", e))?;
    Ok(cur.into_inner())
}

/// Build a single self-contained glTF 2.0 binary (`.glb`) in memory alongside mesh telemetry.
pub fn build_glb_bytes(
    world: &World,
    name: &str,
    bounds: Option<[i32; 6]>,
    center_origin: bool,
    atlas_png_override: Option<&[u8]>,
) -> Result<(Vec<u8>, GlbExportResult), String> {
    let t0 = Instant::now();

    let info = world.info();
    let wb = info
        .bounds
        .ok_or_else(|| "当前世界为空，无法导出 .glb 3D 模型！".to_string())?;

    let (min_x, min_y, min_z, max_x, max_y, max_z) = if let Some(b) = bounds {
        (
            b[0].min(b[3]),
            b[1].min(b[4]),
            b[2].min(b[5]),
            b[0].max(b[3]),
            b[1].max(b[4]),
            b[2].max(b[5]),
        )
    } else {
        (wb.min_x, wb.min_y, wb.min_z, wb.max_x, wb.max_y, wb.max_z)
    };

    let origin = if center_origin {
        [
            (min_x + max_x + 1) as f32 * 0.5,
            min_y as f32,
            (min_z + max_z + 1) as f32 * 0.5,
        ]
    } else {
        [0.0, 0.0, 0.0]
    };

    let grid_cols = world.palette.grid_cols.max(1) as f32;
    let atlas_px = world.palette.atlas_px.max(64) as f32;

    let mut prim_opaque = PrimBuilder::default();
    let mut prim_trans = PrimBuilder::default();
    let mut prim_emissive = PrimBuilder::default();
    let mut blocks_exported = 0usize;

    let in_bounds = |x: i32, y: i32, z: i32| -> bool {
        x >= min_x && x <= max_x && y >= min_y && y <= max_y && z >= min_z && z <= max_z
    };
    let is_occ = |x: i32, y: i32, z: i32| -> bool {
        if !in_bounds(x, y, z) {
            return false;
        }
        let id = world.get_id(x, y, z);
        id != 0 && world.palette.vis(id).is_full_cube
    };

    // Full-cube 6 faces: (dir, normal, face_slot, corners, local_uvs, ua, va)
    // CCW winding looking from outside each face (matches glTF 2.0 standard!).
    type GlbCubeFace = (
        [i32; 3],
        [f32; 3],
        u8,
        [[f32; 3]; 4],
        [[f32; 2]; 4],
        [i32; 3],
        [i32; 3],
    );
    const CUBE_FACES: [GlbCubeFace; 6] = [
        // +Y Top
        (
            [0, 1, 0],
            [0.0, 1.0, 0.0],
            0,
            [
                [0.0, 1.0, 1.0],
                [1.0, 1.0, 1.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
            [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
            [1, 0, 0],
            [0, 0, 1],
        ),
        // -Y Bottom
        (
            [0, -1, 0],
            [0.0, -1.0, 0.0],
            2,
            [
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 1.0],
                [0.0, 0.0, 1.0],
            ],
            [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            [1, 0, 0],
            [0, 0, 1],
        ),
        // +X East
        (
            [1, 0, 0],
            [1.0, 0.0, 0.0],
            1,
            [
                [1.0, 0.0, 1.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [1.0, 1.0, 1.0],
            ],
            [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
            [0, 0, 1],
            [0, 1, 0],
        ),
        // -X West
        (
            [-1, 0, 0],
            [-1.0, 0.0, 0.0],
            1,
            [
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
                [0.0, 1.0, 1.0],
                [0.0, 1.0, 0.0],
            ],
            [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
            [0, 0, 1],
            [0, 1, 0],
        ),
        // +Z South
        (
            [0, 0, 1],
            [0.0, 0.0, 1.0],
            1,
            [
                [0.0, 0.0, 1.0],
                [1.0, 0.0, 1.0],
                [1.0, 1.0, 1.0],
                [0.0, 1.0, 1.0],
            ],
            [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
            [1, 0, 0],
            [0, 1, 0],
        ),
        // -Z North
        (
            [0, 0, -1],
            [0.0, 0.0, -1.0],
            1,
            [
                [1.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [1.0, 1.0, 0.0],
            ],
            [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
            [1, 0, 0],
            [0, 1, 0],
        ),
    ];

    // Sort chunk keys deterministically for repeatable GLB output
    let mut ckeys: Vec<(i32, i32)> = world.chunks.keys().copied().collect();
    ckeys.sort();

    for (cx, cz) in ckeys {
        let bx0 = cx * 16;
        let bz0 = cz * 16;
        if bx0 + 15 < min_x || bx0 > max_x || bz0 + 15 < min_z || bz0 > max_z {
            continue;
        }
        let Some(col) = world.chunks.get(&(cx, cz)) else {
            continue;
        };
        if col.non_air == 0 {
            continue;
        }
        for (&sy, sec) in &col.sections {
            if sec.non_air == 0 {
                continue;
            }
            let by0 = sy * 16;
            if by0 + 15 < min_y || by0 > max_y {
                continue;
            }
            for ly in 0..16usize {
                let wy = by0 + ly as i32;
                if wy < min_y || wy > max_y {
                    continue;
                }
                for lz in 0..16usize {
                    let wz = bz0 + lz as i32;
                    if wz < min_z || wz > max_z {
                        continue;
                    }
                    for lx in 0..16usize {
                        let wx = bx0 + lx as i32;
                        if wx < min_x || wx > max_x {
                            continue;
                        }
                        let id = sec.blocks[sec_idx(lx, ly, lz)];
                        if id == 0 {
                            continue;
                        }
                        blocks_exported += 1;
                        let vis = world.palette.vis(id);
                        let px = wx as f32 - origin[0];
                        let py = wy as f32 - origin[1];
                        let pz = wz as f32 - origin[2];

                        let target = if vis.emissive {
                            &mut prim_emissive
                        } else if vis.transparent {
                            &mut prim_trans
                        } else {
                            &mut prim_opaque
                        };

                        // 1) Custom 3D Baked Mod Model!
                        if let Some(ref baked) = vis.baked_model {
                            let occ6 = [
                                is_occ(wx, wy + 1, wz),
                                is_occ(wx, wy - 1, wz),
                                is_occ(wx + 1, wy, wz),
                                is_occ(wx - 1, wy, wz),
                                is_occ(wx, wy, wz + 1),
                                is_occ(wx, wy, wz - 1),
                            ];
                            let bt_id =
                                biome_tint_code(world.biome_name(col.get_biome_local(lx, lz)), 2);
                            for b in &baked.boxes {
                                for fidx in 0..6usize {
                                    let bf = b.faces[fidx];
                                    if !bf.present {
                                        continue;
                                    }
                                    if bf.cullface < 6 && occ6[bf.cullface as usize] {
                                        continue;
                                    }
                                    let (raw_pts, sts) =
                                        crate::mod_models::box_face_corners(fidx, b.bmin, b.bmax);
                                    let nrm = if b.has_rot {
                                        crate::mod_models::mat3_vec(
                                            b.rot,
                                            crate::mod_models::face_normal(fidx),
                                        )
                                    } else {
                                        crate::mod_models::face_normal(fidx)
                                    };
                                    let mut corners = [[0.0f32; 3]; 4];
                                    let mut uvs = [[0.0f32; 2]; 4];
                                    for ci in 0..4 {
                                        let cw = if b.has_rot {
                                            let r = crate::mod_models::mat3_vec(b.rot, raw_pts[ci]);
                                            [
                                                r[0] + b.trans[0],
                                                r[1] + b.trans[1],
                                                r[2] + b.trans[2],
                                            ]
                                        } else {
                                            raw_pts[ci]
                                        };
                                        corners[ci] = [px + cw[0], py + cw[1], pz + cw[2]];
                                        let muv = crate::mod_models::map_face_uv(
                                            bf.uv, bf.uv_rot, sts[ci][0], sts[ci][1],
                                        );
                                        uvs[ci] = map_tile_uv(
                                            bf.tile, grid_cols, atlas_px, muv[0], muv[1],
                                        );
                                    }
                                    let trgb = if bf.tint {
                                        biome_tint_rgb(bt_id)
                                    } else {
                                        [1.0, 1.0, 1.0]
                                    };
                                    let col_u8 = [
                                        (trgb[0] * 255.0) as u8,
                                        (trgb[1] * 255.0) as u8,
                                        (trgb[2] * 255.0) as u8,
                                        255,
                                    ];
                                    target.push_quad(corners, nrm, uvs, [col_u8; 4], false);
                                }
                            }
                            continue;
                        }

                        // 2) Full Cube (with neighbor culling + per-corner baked AO + biome tint!)
                        if vis.shape == BlockShape::FullCube {
                            for (fi, &(dir, nrm, face_slot, c_off, luvs, ua, va)) in
                                CUBE_FACES.iter().enumerate()
                            {
                                let nx = wx + dir[0];
                                let ny = wy + dir[1];
                                let nz = wz + dir[2];
                                let nb = if in_bounds(nx, ny, nz) {
                                    world.get_id(nx, ny, nz)
                                } else {
                                    0
                                };
                                if vis.transparent {
                                    if nb == id || (nb != 0 && world.palette.vis(nb).is_full_cube) {
                                        continue;
                                    }
                                } else if nb != 0 && world.palette.vis(nb).is_full_cube {
                                    continue;
                                }
                                let tile = match face_slot {
                                    0 => vis.top_tile,
                                    2 => vis.bottom_tile,
                                    _ => vis.side_tile,
                                };
                                let tk = block_tint_kind(&vis.base_name, face_slot);
                                let trgb = if vis.is_water {
                                    [0.24, 0.56, 0.88]
                                } else if tk != 0 {
                                    let tid = biome_tint_code(
                                        world.biome_name(col.get_biome_local(lx, lz)),
                                        tk,
                                    );
                                    biome_tint_rgb(tid)
                                } else {
                                    [1.0, 1.0, 1.0]
                                };
                                let alpha_u8: u8 = if vis.is_water { 196 } else { 255 };

                                let mut corners = [[0.0f32; 3]; 4];
                                let mut uvs = [[0.0f32; 2]; 4];
                                let mut cols = [[255u8; 4]; 4];
                                let mut aos = [1.0f32; 4];

                                for ci in 0..4 {
                                    let c = c_off[ci];
                                    corners[ci] = [px + c[0], py + c[1], pz + c[2]];
                                    uvs[ci] = map_tile_uv(
                                        tile,
                                        grid_cols,
                                        atlas_px,
                                        luvs[ci][0],
                                        luvs[ci][1],
                                    );
                                    if !vis.emissive && !vis.transparent {
                                        // Derive corner signs along (ua, va) from corner local coordinates
                                        let su = match fi {
                                            0 | 1 | 4 | 5 => {
                                                if c[0] > 0.5 {
                                                    1
                                                } else {
                                                    -1
                                                }
                                            }
                                            _ => {
                                                if c[2] > 0.5 {
                                                    1
                                                } else {
                                                    -1
                                                }
                                            }
                                        };
                                        let sv = match fi {
                                            0 | 1 => {
                                                if c[2] > 0.5 {
                                                    1
                                                } else {
                                                    -1
                                                }
                                            }
                                            _ => {
                                                if c[1] > 0.5 {
                                                    1
                                                } else {
                                                    -1
                                                }
                                            }
                                        };
                                        let s1 = is_occ(
                                            nx + ua[0] * su,
                                            ny + ua[1] * su,
                                            nz + ua[2] * su,
                                        );
                                        let s2 = is_occ(
                                            nx + va[0] * sv,
                                            ny + va[1] * sv,
                                            nz + va[2] * sv,
                                        );
                                        let cr = is_occ(
                                            nx + ua[0] * su + va[0] * sv,
                                            ny + ua[1] * su + va[1] * sv,
                                            nz + ua[2] * su + va[2] * sv,
                                        );
                                        aos[ci] = ao_factor(s1, s2, cr);
                                    }
                                    cols[ci] = [
                                        (trgb[0] * aos[ci] * 255.0).clamp(0.0, 255.0) as u8,
                                        (trgb[1] * aos[ci] * 255.0).clamp(0.0, 255.0) as u8,
                                        (trgb[2] * aos[ci] * 255.0).clamp(0.0, 255.0) as u8,
                                        alpha_u8,
                                    ];
                                }
                                let flip = (aos[0] + aos[2]) < (aos[1] + aos[3]);
                                target.push_quad(corners, nrm, uvs, cols, flip);
                            }
                            continue;
                        }

                        // 3) Vanilla Sub-Block Geometry (Stairs, Slabs, Fences, Walls, Panes, Lanterns, Chains, Doors!)
                        let occ_yp = is_occ(wx, wy + 1, wz);
                        let occ_yn = is_occ(wx, wy - 1, wz);
                        let occ_xp = is_occ(wx + 1, wy, wz);
                        let occ_xn = is_occ(wx - 1, wy, wz);
                        let occ_zp = is_occ(wx, wy, wz + 1);
                        let occ_zn = is_occ(wx, wy, wz - 1);
                        let (cxn, cxp, czn, czp) = match vis.shape {
                            BlockShape::WallPost | BlockShape::FencePost | BlockShape::PaneThin => {
                                (
                                    shape_connects(
                                        vis.shape,
                                        world.palette.vis(world.get_id(wx - 1, wy, wz)),
                                    ),
                                    shape_connects(
                                        vis.shape,
                                        world.palette.vis(world.get_id(wx + 1, wy, wz)),
                                    ),
                                    shape_connects(
                                        vis.shape,
                                        world.palette.vis(world.get_id(wx, wy, wz - 1)),
                                    ),
                                    shape_connects(
                                        vis.shape,
                                        world.palette.vis(world.get_id(wx, wy, wz + 1)),
                                    ),
                                )
                            }
                            _ => (false, false, false, false),
                        };
                        let (sub_boxes, n_boxes) = build_sub_boxes(vis.shape, cxn, cxp, czn, czp);
                        for b in &sub_boxes[..n_boxes] {
                            let [x0, y0, z0, x1, y1, z1] = *b;
                            type GlbSubFace = (bool, [f32; 3], u8, [[f32; 3]; 4], [[f32; 2]; 4]);
                            let sub_faces: [GlbSubFace; 6] = [
                                (
                                    y1 >= 0.999 && occ_yp,
                                    [0.0, 1.0, 0.0],
                                    0,
                                    [[x0, y1, z1], [x1, y1, z1], [x1, y1, z0], [x0, y1, z0]],
                                    [[x0, z1], [x1, z1], [x1, z0], [x0, z0]],
                                ),
                                (
                                    y0 <= 0.001 && occ_yn,
                                    [0.0, -1.0, 0.0],
                                    2,
                                    [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
                                    [[x0, z0], [x1, z0], [x1, z1], [x0, z1]],
                                ),
                                (
                                    x1 >= 0.999 && occ_xp,
                                    [1.0, 0.0, 0.0],
                                    1,
                                    [[x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1]],
                                    [
                                        [1.0 - z1, 1.0 - y0],
                                        [1.0 - z0, 1.0 - y0],
                                        [1.0 - z0, 1.0 - y1],
                                        [1.0 - z1, 1.0 - y1],
                                    ],
                                ),
                                (
                                    x0 <= 0.001 && occ_xn,
                                    [-1.0, 0.0, 0.0],
                                    1,
                                    [[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]],
                                    [
                                        [z0, 1.0 - y0],
                                        [z1, 1.0 - y0],
                                        [z1, 1.0 - y1],
                                        [z0, 1.0 - y1],
                                    ],
                                ),
                                (
                                    z1 >= 0.999 && occ_zp,
                                    [0.0, 0.0, 1.0],
                                    1,
                                    [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
                                    [
                                        [x0, 1.0 - y0],
                                        [x1, 1.0 - y0],
                                        [x1, 1.0 - y1],
                                        [x0, 1.0 - y1],
                                    ],
                                ),
                                (
                                    z0 <= 0.001 && occ_zn,
                                    [0.0, 0.0, -1.0],
                                    1,
                                    [[x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0]],
                                    [
                                        [1.0 - x1, 1.0 - y0],
                                        [1.0 - x0, 1.0 - y0],
                                        [1.0 - x0, 1.0 - y1],
                                        [1.0 - x1, 1.0 - y1],
                                    ],
                                ),
                            ];
                            for (culled, nrm, face_slot, cc, luvs) in sub_faces {
                                if culled {
                                    continue;
                                }
                                let tile = match face_slot {
                                    0 => vis.top_tile,
                                    2 => vis.bottom_tile,
                                    _ => vis.side_tile,
                                };
                                let tk = block_tint_kind(&vis.base_name, face_slot);
                                let trgb = if tk != 0 {
                                    let tid = biome_tint_code(
                                        world.biome_name(col.get_biome_local(lx, lz)),
                                        tk,
                                    );
                                    biome_tint_rgb(tid)
                                } else {
                                    [1.0, 1.0, 1.0]
                                };
                                let c8 = [
                                    (trgb[0] * 255.0) as u8,
                                    (trgb[1] * 255.0) as u8,
                                    (trgb[2] * 255.0) as u8,
                                    255,
                                ];
                                let mut corners = [[0.0f32; 3]; 4];
                                let mut uvs = [[0.0f32; 2]; 4];
                                for ci in 0..4 {
                                    corners[ci] = [px + cc[ci][0], py + cc[ci][1], pz + cc[ci][2]];
                                    uvs[ci] = map_tile_uv(
                                        tile,
                                        grid_cols,
                                        atlas_px,
                                        luvs[ci][0],
                                        luvs[ci][1],
                                    );
                                }
                                target.push_quad(corners, nrm, uvs, [c8; 4], false);
                            }
                        }
                    }
                }
            }
        }
    }

    let total_verts =
        prim_opaque.positions.len() + prim_trans.positions.len() + prim_emissive.positions.len();
    let total_tris =
        (prim_opaque.indices.len() + prim_trans.indices.len() + prim_emissive.indices.len()) / 3;
    if total_tris == 0 {
        return Err("选定区域内没有可导出的可见方块几何体！".to_string());
    }

    // Prepare embedded PNG atlas bytes (uses live modded composite atlas when available!)
    let atlas_png: Vec<u8> = match atlas_png_override {
        Some(b) if !b.is_empty() => b.to_vec(),
        _ => encode_palette_atlas_png(world)?,
    };

    // Assemble glTF 2.0 BIN buffer + JSON descriptors
    let mut bin: Vec<u8> = Vec::with_capacity(atlas_png.len() + total_verts * 36 + total_tris * 12);
    let mut buffer_views: Vec<serde_json::Value> = Vec::new();
    let mut accessors: Vec<serde_json::Value> = Vec::new();
    let mut materials: Vec<serde_json::Value> = Vec::new();
    let mut primitives: Vec<serde_json::Value> = Vec::new();

    let align4 = |b: &mut Vec<u8>| {
        while !b.len().is_multiple_of(4) {
            b.push(0);
        }
    };

    // BufferView 0: Embedded PNG Atlas
    let img_offset = bin.len();
    bin.extend_from_slice(&atlas_png);
    let img_len = atlas_png.len();
    align4(&mut bin);
    buffer_views.push(json!({
        "buffer": 0,
        "byteOffset": img_offset,
        "byteLength": img_len
    }));

    let mut append_prim = |pb: &PrimBuilder, mat_json: serde_json::Value| {
        if pb.is_empty() {
            return;
        }
        let mat_idx = materials.len();
        materials.push(mat_json);

        // POSITION (VEC3 f32, target=34962 ARRAY_BUFFER)
        let mut pmin = [f32::INFINITY; 3];
        let mut pmax = [f32::NEG_INFINITY; 3];
        align4(&mut bin);
        let pos_off = bin.len();
        for p in &pb.positions {
            for k in 0..3 {
                pmin[k] = pmin[k].min(p[k]);
                pmax[k] = pmax[k].max(p[k]);
                bin.extend_from_slice(&p[k].to_le_bytes());
            }
        }
        let pos_bv = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": pos_off,
            "byteLength": pb.positions.len() * 12,
            "target": 34962
        }));
        let pos_acc = accessors.len();
        accessors.push(json!({
            "bufferView": pos_bv,
            "componentType": 5126,
            "count": pb.positions.len(),
            "type": "VEC3",
            "min": [pmin[0], pmin[1], pmin[2]],
            "max": [pmax[0], pmax[1], pmax[2]]
        }));

        // NORMAL (VEC3 f32)
        align4(&mut bin);
        let nrm_off = bin.len();
        for n in &pb.normals {
            for &comp in n {
                bin.extend_from_slice(&comp.to_le_bytes());
            }
        }
        let nrm_bv = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": nrm_off,
            "byteLength": pb.normals.len() * 12,
            "target": 34962
        }));
        let nrm_acc = accessors.len();
        accessors.push(json!({
            "bufferView": nrm_bv,
            "componentType": 5126,
            "count": pb.normals.len(),
            "type": "VEC3"
        }));

        // TEXCOORD_0 (VEC2 f32)
        align4(&mut bin);
        let uv_off = bin.len();
        for uv in &pb.uvs {
            bin.extend_from_slice(&uv[0].to_le_bytes());
            bin.extend_from_slice(&uv[1].to_le_bytes());
        }
        let uv_bv = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": uv_off,
            "byteLength": pb.uvs.len() * 8,
            "target": 34962
        }));
        let uv_acc = accessors.len();
        accessors.push(json!({
            "bufferView": uv_bv,
            "componentType": 5126,
            "count": pb.uvs.len(),
            "type": "VEC2"
        }));

        // COLOR_0 (VEC4 UNSIGNED_BYTE normalized)
        align4(&mut bin);
        let col_off = bin.len();
        for c in &pb.colors {
            bin.extend_from_slice(c);
        }
        let col_bv = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": col_off,
            "byteLength": pb.colors.len() * 4,
            "target": 34962
        }));
        let col_acc = accessors.len();
        accessors.push(json!({
            "bufferView": col_bv,
            "componentType": 5121,
            "normalized": true,
            "count": pb.colors.len(),
            "type": "VEC4"
        }));

        // INDICES (SCALAR UNSIGNED_INT, target=34963 ELEMENT_ARRAY_BUFFER)
        align4(&mut bin);
        let idx_off = bin.len();
        for &i in &pb.indices {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        let idx_bv = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": idx_off,
            "byteLength": pb.indices.len() * 4,
            "target": 34963
        }));
        let idx_acc = accessors.len();
        accessors.push(json!({
            "bufferView": idx_bv,
            "componentType": 5125,
            "count": pb.indices.len(),
            "type": "SCALAR"
        }));

        primitives.push(json!({
            "attributes": {
                "POSITION": pos_acc,
                "NORMAL": nrm_acc,
                "TEXCOORD_0": uv_acc,
                "COLOR_0": col_acc
            },
            "indices": idx_acc,
            "material": mat_idx
        }));
    };

    append_prim(
        &prim_opaque,
        json!({
            "name": "Ouranix_Voxel_Opaque",
            "pbrMetallicRoughness": {
                "baseColorTexture": { "index": 0 },
                "metallicFactor": 0.0,
                "roughnessFactor": 0.90
            },
            "alphaMode": "MASK",
            "alphaCutoff": 0.5,
            "doubleSided": false
        }),
    );
    append_prim(
        &prim_trans,
        json!({
            "name": "Ouranix_Voxel_Translucent",
            "pbrMetallicRoughness": {
                "baseColorTexture": { "index": 0 },
                "metallicFactor": 0.04,
                "roughnessFactor": 0.14
            },
            "alphaMode": "BLEND",
            "doubleSided": true
        }),
    );
    append_prim(
        &prim_emissive,
        json!({
            "name": "Ouranix_Voxel_Emissive",
            "pbrMetallicRoughness": {
                "baseColorTexture": { "index": 0 },
                "metallicFactor": 0.0,
                "roughnessFactor": 0.65
            },
            "emissiveTexture": { "index": 0 },
            "emissiveFactor": [1.0, 0.92, 0.78],
            "alphaMode": "MASK",
            "alphaCutoff": 0.5,
            "doubleSided": true
        }),
    );

    align4(&mut bin);
    let stem = sanitize_stem(name);
    let gltf_json = json!({
        "asset": {
            "version": "2.0",
            "generator": concat!("Ouranix Pro v", env!("CARGO_PKG_VERSION"), " Native glTF 2.0 Exporter")
        },
        "scene": 0,
        "scenes": [{
            "name": stem,
            "nodes": [0]
        }],
        "nodes": [{
            "name": stem,
            "mesh": 0
        }],
        "meshes": [{
            "name": stem,
            "primitives": primitives
        }],
        "materials": materials,
        "textures": [{
            "sampler": 0,
            "source": 0
        }],
        "samplers": [{
            "magFilter": 9728,
            "minFilter": 9728,
            "wrapS": 33071,
            "wrapT": 33071
        }],
        "images": [{
            "bufferView": 0,
            "mimeType": "image/png",
            "name": "ouranix_atlas"
        }],
        "buffers": [{
            "byteLength": bin.len()
        }],
        "bufferViews": buffer_views,
        "accessors": accessors
    });

    let mut json_bytes =
        serde_json::to_vec(&gltf_json).map_err(|e| format!("序列化 glTF JSON 失败: {}", e))?;
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(0x20); // glTF 2.0 spec requires 0x20 (space) padding for JSON chunk!
    }

    let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut glb: Vec<u8> = Vec::with_capacity(total_len);
    // 12-byte GLB header: magic "glTF", version 2, total byte length
    glb.extend_from_slice(&0x46546C67u32.to_le_bytes());
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total_len as u32).to_le_bytes());
    // Chunk 0: JSON
    glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x4E4F534Au32.to_le_bytes());
    glb.extend_from_slice(&json_bytes);
    // Chunk 1: BIN
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x004E4942u32.to_le_bytes());
    glb.extend_from_slice(&bin);

    let meta = GlbExportResult {
        path: String::new(),
        filename: format!("{}.glb", stem),
        vertices: total_verts,
        triangles: total_tris,
        blocks: blocks_exported,
        materials: materials.len(),
        file_size_bytes: glb.len() as u64,
        elapsed_ms: t0.elapsed().as_millis() as u64,
        center_offset: origin,
    };
    Ok((glb, meta))
}

/// Export the active Ouranix world (or cropped `bounds`) as a single self-contained glTF 2.0 binary (`.glb`)
/// ready to drag-and-drop directly into Blender, Cinema 4D, Unreal Engine 5, Unity, or Sketchfab!
pub fn export_glb(
    world: &World,
    exports_dir: &Path,
    name: &str,
    bounds: Option<[i32; 6]>,
    center_origin: bool,
    atlas_png_override: Option<&[u8]>,
) -> Result<GlbExportResult, String> {
    fs::create_dir_all(exports_dir).map_err(|e| format!("创建导出目录失败: {}", e))?;
    let (glb, mut meta) = build_glb_bytes(world, name, bounds, center_origin, atlas_png_override)?;
    let stem = sanitize_stem(name);
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let filename = format!("{}_{}.glb", stem, ts);
    let out_path = exports_dir.join(&filename);
    fs::write(&out_path, &glb).map_err(|e| format!("写入 .glb 文件失败: {}", e))?;
    meta.path = out_path.to_string_lossy().to_string();
    meta.filename = filename;
    Ok(meta)
}

// ============================================================================
// PART 2: SURVIVAL MATERIAL LIST / BOM & SHULKER BOX CALCULATOR
// Exact block-to-item normalization (double slabs = 2x, doors/beds = 1x, wall variants merged!)
// ============================================================================

#[derive(Debug, Clone, Serialize)]
pub struct BomItem {
    pub item_id: String,
    pub display_name: String,
    pub is_modded: bool,
    pub count: u64,
    pub shulker_boxes: u64,
    pub stacks: u64,
    pub remainder: u64,
    pub total_stacks: u64,
    pub shulker_exact: f64,
    pub tile_index: u16,
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct MaterialListReport {
    pub world_name: String,
    pub mc_version: String,
    pub total_blocks: u64,
    pub total_items: u64,
    pub unique_materials: usize,
    pub modded_materials: usize,
    pub total_stacks: u64,
    pub total_shulker_boxes: u64,
    pub items: Vec<BomItem>,
}

fn extract_state_prop<'a>(spec: &'a str, key: &str) -> Option<&'a str> {
    let lb = spec.find('[')?;
    let inner = spec[lb + 1..].trim_end_matches(']');
    for kv in inner.split(',') {
        if let Some(eq) = kv.find('=')
            && kv[..eq].trim() == key
        {
            return Some(kv[eq + 1..].trim());
        }
    }
    None
}

fn prettify_item_name(item_id: &str) -> String {
    let (ns, name) = item_id.split_once(':').unwrap_or(("minecraft", item_id));
    let pretty: String = name
        .split('_')
        .filter(|s| !s.is_empty())
        .map(|w| {
            let mut cs = w.chars();
            match cs.next() {
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), cs.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    if ns == "minecraft" {
        pretty
    } else {
        format!("[{}] {}", ns, pretty)
    }
}

/// Normalize a placed blockstate into survival crafting/gathering item(s) + exact quantity.
/// Returns `Vec<(item_id, qty)>` (empty for upper half of doors / head of beds / upper tall plants).
fn normalize_survival_items(full_spec: &str) -> Vec<(String, u64)> {
    let base_full = full_spec.split('[').next().unwrap_or(full_spec).trim();
    let (ns, raw_name) = base_full
        .split_once(':')
        .unwrap_or(("minecraft", base_full));
    if raw_name == "air" || raw_name == "cave_air" || raw_name == "void_air" {
        return Vec::new();
    }

    // Skip secondary halves of 2-block survival items so counts match real inventory items 1:1!
    if raw_name.ends_with("_door") && extract_state_prop(full_spec, "half") == Some("upper") {
        return Vec::new();
    }
    if raw_name.ends_with("_bed") && extract_state_prop(full_spec, "part") == Some("head") {
        return Vec::new();
    }
    if matches!(
        raw_name,
        "tall_grass"
            | "large_fern"
            | "rose_bush"
            | "lilac"
            | "peony"
            | "sunflower"
            | "pitcher_plant"
    ) && extract_state_prop(full_spec, "half") == Some("upper")
    {
        return Vec::new();
    }

    // Double slabs require 2 slab items in survival!
    if raw_name.ends_with("_slab") && extract_state_prop(full_spec, "type") == Some("double") {
        return vec![(format!("{}:{}", ns, raw_name), 2)];
    }

    // Potted plants decompose into Flower Pot + the planted flower/sapling!
    if ns == "minecraft"
        && let Some(plant) = raw_name.strip_prefix("potted_")
    {
        return vec![
            ("minecraft:flower_pot".to_string(), 1),
            (format!("minecraft:{}", plant), 1),
        ];
    }

    // Merge wall-mounted blockstates back into their inventory item ID
    let item_name = match raw_name {
        "wall_torch" => "torch".to_string(),
        "soul_wall_torch" => "soul_torch".to_string(),
        "redstone_wall_torch" => "redstone_torch".to_string(),
        "redstone_wire" => "redstone".to_string(),
        "tripwire" => "string".to_string(),
        "wheat" => "wheat_seeds".to_string(),
        "carrots" => "carrot".to_string(),
        "potatoes" => "potato".to_string(),
        "beetroots" => "beetroot_seeds".to_string(),
        other if other.contains("_wall_hanging_sign") => {
            other.replace("_wall_hanging_sign", "_hanging_sign")
        }
        other if other.contains("_wall_sign") => other.replace("_wall_sign", "_sign"),
        other if other.contains("_wall_banner") => other.replace("_wall_banner", "_banner"),
        other if other.contains("_wall_head") => other.replace("_wall_head", "_head"),
        other if other.contains("_wall_skull") => other.replace("_wall_skull", "_skull"),
        other if other.contains("_wall_fan") => other.replace("_wall_fan", "_fan"),
        other => other.to_string(),
    };

    vec![(format!("{}:{}", ns, item_name), 1)]
}

/// Compute a complete Survival Material List (BOM) with exact Stacks (64) and Shulker Boxes (1,728).
pub fn compute_material_list(world: &World, bounds: Option<[i32; 6]>) -> MaterialListReport {
    let mut id_counts: HashMap<u16, u64> = HashMap::new();
    let mut total_blocks = 0u64;

    let clip = bounds.map(|b| {
        (
            b[0].min(b[3]),
            b[1].min(b[4]),
            b[2].min(b[5]),
            b[0].max(b[3]),
            b[1].max(b[4]),
            b[2].max(b[5]),
        )
    });

    for (&(cx, cz), col) in &world.chunks {
        if col.non_air == 0 {
            continue;
        }
        let bx0 = cx * 16;
        let bz0 = cz * 16;
        if let Some((x0, _, z0, x1, _, z1)) = clip
            && (bx0 + 15 < x0 || bx0 > x1 || bz0 + 15 < z0 || bz0 > z1)
        {
            continue;
        }
        for (&sy, sec) in &col.sections {
            if sec.non_air == 0 {
                continue;
            }
            let by0 = sy * 16;
            if let Some((_, y0, _, _, y1, _)) = clip
                && (by0 + 15 < y0 || by0 > y1)
            {
                continue;
            }
            for ly in 0..16usize {
                let wy = by0 + ly as i32;
                if let Some((_, y0, _, _, y1, _)) = clip
                    && (wy < y0 || wy > y1)
                {
                    continue;
                }
                for lz in 0..16usize {
                    let wz = bz0 + lz as i32;
                    if let Some((_, _, z0, _, _, z1)) = clip
                        && (wz < z0 || wz > z1)
                    {
                        continue;
                    }
                    for lx in 0..16usize {
                        let wx = bx0 + lx as i32;
                        if let Some((x0, _, _, x1, _, _)) = clip
                            && (wx < x0 || wx > x1)
                        {
                            continue;
                        }
                        let id = sec.blocks[sec_idx(lx, ly, lz)];
                        if id != 0 {
                            *id_counts.entry(id).or_insert(0) += 1;
                            total_blocks += 1;
                        }
                    }
                }
            }
        }
    }

    // Aggregate normalized survival items while retaining representative atlas tile icon
    let mut item_totals: HashMap<String, (u64, u16)> = HashMap::new();
    for (bid, cnt) in id_counts {
        let vis = world.palette.vis(bid);
        let tile = vis.side_tile.max(vis.top_tile);
        for (item_id, mult) in normalize_survival_items(&vis.full_spec) {
            let entry = item_totals.entry(item_id).or_insert((0, tile));
            entry.0 += cnt * mult;
        }
    }

    let mut items: Vec<BomItem> = item_totals
        .into_iter()
        .map(|(item_id, (count, tile_index))| {
            let is_modded = !item_id.starts_with("minecraft:");
            let shulker_boxes = count / 1728;
            let rem_after_sh = count % 1728;
            let stacks = rem_after_sh / 64;
            let remainder = rem_after_sh % 64;
            let total_stacks = count.div_ceil(64);
            let shulker_exact = ((count as f64 / 1728.0) * 100.0).round() / 100.0;
            let note = if item_id == "minecraft:water" || item_id == "minecraft:lava" {
                "流体源方块 (桶装)".to_string()
            } else if is_modded {
                "模组方块".to_string()
            } else {
                String::new()
            };
            BomItem {
                display_name: prettify_item_name(&item_id),
                item_id,
                is_modded,
                count,
                shulker_boxes,
                stacks,
                remainder,
                total_stacks,
                shulker_exact,
                tile_index,
                note,
            }
        })
        .collect();

    items.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| a.item_id.cmp(&b.item_id))
    });

    let total_items: u64 = items.iter().map(|i| i.count).sum();
    let total_stacks: u64 = items.iter().map(|i| i.total_stacks).sum();
    let total_shulker_boxes: u64 = total_stacks.div_ceil(27); // 27 stacks per Shulker Box!
    let modded_materials = items.iter().filter(|i| i.is_modded).count();

    MaterialListReport {
        world_name: world.name.clone(),
        mc_version: world.mc_version.as_str().to_string(),
        total_blocks,
        total_items,
        unique_materials: items.len(),
        modded_materials,
        total_stacks,
        total_shulker_boxes,
        items,
    }
}

pub fn format_bom_markdown(rep: &MaterialListReport) -> String {
    let mut s = String::with_capacity(rep.items.len() * 88 + 512);
    s.push_str(&format!("# {} — 生存材料总账 (BOM)\n\n", rep.world_name));
    s.push_str(&format!(
        "- **目标版本**: Minecraft Java `{}`\n- **建筑总方块数**: `{}`\n- **生存所需物品总数**: `{}` ({} 组 · 约需 **{} 个潜影盒**)\n- **材料种类**: `{}` 种 (含 `{}` 种模组材料)\n\n",
        rep.mc_version, rep.total_blocks, rep.total_items, rep.total_stacks, rep.total_shulker_boxes, rep.unique_materials, rep.modded_materials
    ));
    s.push_str("| # | 材料名称 | 方块 ID | 总数量 | 潜影盒 + 组 + 零头 | 合计组数 | 备注 |\n");
    s.push_str("|---:|---|---|---:|---|---:|---|\n");
    for (idx, it) in rep.items.iter().enumerate() {
        let mut parts = Vec::new();
        if it.shulker_boxes > 0 {
            parts.push(format!("{}盒", it.shulker_boxes));
        }
        if it.stacks > 0 {
            parts.push(format!("{}组", it.stacks));
        }
        if it.remainder > 0 || parts.is_empty() {
            parts.push(format!("{}个", it.remainder));
        }
        s.push_str(&format!(
            "| {} | {} | `{}` | {} | {} | {} | {} |\n",
            idx + 1,
            it.display_name,
            it.item_id,
            it.count,
            parts.join(" "),
            it.total_stacks,
            it.note
        ));
    }
    s
}

pub fn format_bom_csv(rep: &MaterialListReport) -> String {
    let mut s = String::with_capacity(rep.items.len() * 72 + 128);
    // UTF-8 BOM so Microsoft Excel on Windows displays Chinese headers cleanly!
    s.push('\u{FEFF}');
    s.push_str(
        "序号,材料名称,方块ID,是否模组,总数量,潜影盒(1728),组(64),零头,合计组数,等效潜影盒,备注\n",
    );
    for (idx, it) in rep.items.iter().enumerate() {
        s.push_str(&format!(
            "{},\"{}\",\"{}\",{},{},{},{},{},{},{:.2},\"{}\"\n",
            idx + 1,
            it.display_name.replace('"', "\"\""),
            it.item_id.replace('"', "\"\""),
            if it.is_modded { "是" } else { "否" },
            it.count,
            it.shulker_boxes,
            it.stacks,
            it.remainder,
            it.total_stacks,
            it.shulker_exact,
            it.note.replace('"', "\"\""),
        ));
    }
    s
}

pub fn export_bom_file(
    world: &World,
    exports_dir: &Path,
    name: &str,
    format: &str,
    bounds: Option<[i32; 6]>,
) -> Result<(String, String, MaterialListReport), String> {
    fs::create_dir_all(exports_dir).map_err(|e| format!("创建导出目录失败: {}", e))?;
    let rep = compute_material_list(world, bounds);
    let stem = sanitize_stem(name);
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let is_csv = format.trim().eq_ignore_ascii_case("csv");
    let ext = if is_csv { "csv" } else { "md" };
    let filename = format!("{}_BOM_{}.{}", stem, ts, ext);
    let out_path = exports_dir.join(&filename);
    let content = if is_csv {
        format_bom_csv(&rep)
    } else {
        format_bom_markdown(&rep)
    };
    fs::write(&out_path, content.as_bytes()).map_err(|e| format!("写入材料清单失败: {}", e))?;
    Ok((out_path.to_string_lossy().to_string(), filename, rep))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_glb_export_and_survival_bom() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp = std::env::temp_dir().join("ouranix_test_v011_glb_bom");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let mut w = World::new(&assets);
        w.name = "TestVilla".to_string();
        // Build stone floor, double oak slab, oak stairs, door (lower+upper), water & lantern
        let stone = w.palette.get_or_insert("stone_bricks");
        let dslab = w.palette.get_or_insert("oak_slab[type=double]");
        let stair_n = w
            .palette
            .get_or_insert("oak_stairs[facing=north,half=bottom]");
        let stair_s = w.palette.get_or_insert("oak_stairs[facing=south,half=top]");
        let door_lo = w.palette.get_or_insert("oak_door[facing=north,half=lower]");
        let door_hi = w.palette.get_or_insert("oak_door[facing=north,half=upper]");
        let water = w.palette.get_or_insert("water");
        let lantern = w.palette.get_or_insert("lantern");

        for x in 0..8 {
            for z in 0..8 {
                w.set_id(x, 0, z, stone); // 64 stone_bricks
            }
        }
        w.set_id(1, 1, 1, dslab); // 1 double slab -> 2 oak_slab items!
        w.set_id(2, 1, 1, stair_n);
        w.set_id(3, 1, 1, stair_s); // merged -> 2 oak_stairs!
        w.set_id(4, 1, 1, door_lo);
        w.set_id(4, 2, 1, door_hi); // 2 blocks -> 1 oak_door item!
        w.set_id(5, 1, 1, water);
        w.set_id(6, 1, 1, lantern);

        // 1) Verify GLB binary export (valid glTF 2.0 header + JSON + BIN + 3 materials!)
        let res = export_glb(&w, &tmp, "TestVilla", None, true, None).unwrap();
        assert!(res.vertices > 0 && res.triangles > 0);
        assert_eq!(
            res.materials, 3,
            "Expected Opaque + Translucent + Emissive materials"
        );
        let bytes = fs::read(&res.path).unwrap();
        assert_eq!(&bytes[0..4], b"glTF");
        let ver = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
        let tot = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
        assert_eq!(ver, 2);
        assert_eq!(tot, bytes.len());
        let json_len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        assert_eq!(&bytes[16..20], b"JSON");
        let gltf_val: serde_json::Value =
            serde_json::from_slice(&bytes[20..20 + json_len]).unwrap();
        assert_eq!(gltf_val["asset"]["version"], "2.0");
        assert_eq!(gltf_val["materials"].as_array().unwrap().len(), 3);
        assert_eq!(gltf_val["images"][0]["mimeType"], "image/png");

        // 2) Verify Survival BOM math (double slabs=2, stairs merged=2, door=1, stone=1 stack exact!)
        let bom = compute_material_list(&w, None);
        assert_eq!(bom.total_blocks, 71);
        let find = |id: &str| bom.items.iter().find(|i| i.item_id == id).unwrap();
        assert_eq!(find("minecraft:stone_bricks").count, 64);
        assert_eq!(find("minecraft:stone_bricks").stacks, 1);
        assert_eq!(find("minecraft:stone_bricks").remainder, 0);
        assert_eq!(find("minecraft:oak_slab").count, 2);
        assert_eq!(find("minecraft:oak_stairs").count, 2);
        assert_eq!(find("minecraft:oak_door").count, 1);

        let md = format_bom_markdown(&bom);
        let csv = format_bom_csv(&bom);
        assert!(md.contains("minecraft:stone_bricks"));
        assert!(csv.starts_with('\u{FEFF}'));

        let _ = fs::remove_dir_all(&tmp);
    }
}
