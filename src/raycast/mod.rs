use crate::palette::{
    BlockShape, build_sub_boxes, camera_tint_code, fluid_corner_heights, shape_connects,
};
use crate::world::World;
use image::{ImageBuffer, Rgba};
use rayon::prelude::*;
use std::io::Cursor;

/// Collect up to `max_lights` nearest emissive blocks around `focus` (respecting optional `clip_y`)
/// for realistic warm lantern / torch / campfire / cool soul-light illumination in BOTH GPU & CPU raycasters!
pub fn collect_emissive_lights(
    world: &World,
    focus: [f32; 3],
    clip_y: Option<i32>,
    max_lights: usize,
) -> Vec<([f32; 4], [f32; 4])> {
    if max_lights == 0 {
        return Vec::new();
    }
    let fcx = (focus[0].floor() as i32).div_euclid(16);
    let fcz = (focus[2].floor() as i32).div_euclid(16);
    let scan_all = world.chunks.len() <= 64;
    let mut found: Vec<(f32, [f32; 4], [f32; 4])> = Vec::new();

    for (&(cx, cz), col) in &world.chunks {
        if col.non_air == 0 {
            continue;
        }
        if !scan_all && ((cx - fcx).abs() > 4 || (cz - fcz).abs() > 4) {
            continue;
        }
        let bx0 = cx * 16;
        let bz0 = cz * 16;
        for (&sy, sec) in &col.sections {
            if sec.non_air == 0 {
                continue;
            }
            let by0 = sy * 16;
            if let Some(cy) = clip_y
                && by0 > cy
            {
                continue;
            }
            for ly in 0..16 {
                let wy = by0 + ly as i32;
                if let Some(cy) = clip_y
                    && wy > cy
                {
                    continue;
                }
                for lz in 0..16 {
                    let wz = bz0 + lz as i32;
                    for lx in 0..16 {
                        let id = sec.get(lx, ly, lz);
                        if id == 0 {
                            continue;
                        }
                        let vis = world.palette.vis(id);
                        if !vis.emissive {
                            continue;
                        }
                        let wx = bx0 + lx as i32;
                        let px = wx as f32 + 0.5;
                        let py = wy as f32 + 0.5;
                        let pz = wz as f32 + 0.5;
                        let d2 = (px - focus[0]).powi(2)
                            + (py - focus[1]).powi(2)
                            + (pz - focus[2]).powi(2);
                        if d2 > 96.0 * 96.0 {
                            continue;
                        }
                        let bn = vis.base_name.as_str();
                        let (rgb, rad, inten) = if bn.contains("soul_") {
                            ([0.35, 0.85, 1.00], 7.5, 1.15)
                        } else if bn == "sea_lantern"
                            || bn == "beacon"
                            || bn == "end_rod"
                            || bn.contains("pearlescent")
                        {
                            ([0.80, 0.94, 1.00], 8.5, 1.15)
                        } else if bn.contains("redstone") {
                            ([1.00, 0.35, 0.25], 5.5, 0.85)
                        } else if bn.contains("verdant") {
                            ([0.65, 1.00, 0.72], 7.5, 1.05)
                        } else {
                            ([1.00, 0.76, 0.40], 8.0, 1.25)
                        };
                        found.push((d2, [px, py, pz, rad], [rgb[0], rgb[1], rgb[2], inten]));
                    }
                }
            }
        }
    }
    found.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    found.truncate(max_lights);
    found.into_iter().map(|(_, p, c)| (p, c)).collect()
}

#[inline]
fn apply_camera_tint_cpu(rgb: [f32; 3], tint_c: u8, hit_axis: u8, hit_sign: i8) -> [f32; 3] {
    if tint_c == 0 {
        return rgb;
    }
    // Grayscale-aware tinting: avoid double-darkening already pre-tinted green atlas tiles!
    let chroma = (rgb[0] - rgb[1])
        .abs()
        .max((rgb[1] - rgb[2]).abs())
        .max((rgb[0] - rgb[2]).abs());
    if chroma > 0.06 {
        return rgb;
    }
    match tint_c {
        1 if hit_axis == 1 && hit_sign > 0 => [rgb[0] * 0.55, rgb[1] * 0.84, rgb[2] * 0.41],
        2 => [rgb[0] * 0.55, rgb[1] * 0.84, rgb[2] * 0.41],
        3 => [rgb[0] * 0.48, rgb[1] * 0.78, rgb[2] * 0.34],
        4 => [rgb[0] * 0.38, rgb[1] * 0.60, rgb[2] * 0.38],
        5 => [rgb[0] * 0.50, rgb[1] * 0.66, rgb[2] * 0.33],
        _ => rgb,
    }
}

#[inline]
fn is_ao_occ_cpu(world: &World, x: i32, y: i32, z: i32, clip_y: Option<i32>) -> bool {
    if clip_y.is_some_and(|cy| y > cy) {
        return false;
    }
    let id = world.get_id(x, y, z);
    id != 0 && world.palette.vis(id).is_full_cube
}

#[inline]
fn compute_voxel_ao_cpu(
    world: &World,
    pos: [i32; 3],
    axis: u8,
    sgn: i8,
    fu: [f32; 3],
    clip_y: Option<i32>,
) -> f32 {
    let [ix, iy, iz] = pos;
    let si = if sgn > 0 { 1 } else { -1 };
    let (ox, oy, oz, u, v, t1, t2) = match axis {
        1 => (ix, iy + si, iz, fu[0], fu[2], [1, 0, 0], [0, 0, 1]),
        0 => (ix + si, iy, iz, fu[1], fu[2], [0, 1, 0], [0, 0, 1]),
        _ => (ix, iy, iz + si, fu[0], fu[1], [1, 0, 0], [0, 1, 0]),
    };
    let s1 = if u < 0.5 { -1 } else { 1 };
    let s2 = if v < 0.5 { -1 } else { 1 };
    let w1 = (u - 0.5).abs() * 2.0;
    let w2 = (v - 0.5).abs() * 2.0;
    let o1 = is_ao_occ_cpu(
        world,
        ox + t1[0] * s1,
        oy + t1[1] * s1,
        oz + t1[2] * s1,
        clip_y,
    );
    let o2 = is_ao_occ_cpu(
        world,
        ox + t2[0] * s2,
        oy + t2[1] * s2,
        oz + t2[2] * s2,
        clip_y,
    );
    let oc = is_ao_occ_cpu(
        world,
        ox + t1[0] * s1 + t2[0] * s2,
        oy + t1[1] * s1 + t2[1] * s2,
        oz + t1[2] * s1 + t2[2] * s2,
        clip_y,
    );
    let mut dark = 0.0f32;
    if o1 {
        dark += w1 * 0.25;
    }
    if o2 {
        dark += w2 * 0.25;
    }
    if oc || (o1 && o2) {
        dark += w1 * w2 * 0.16;
    }
    (1.0 - dark).clamp(0.46, 1.0)
}

#[inline]
fn gather_point_lights_cpu(
    world: &World,
    lights: &[([f32; 4], [f32; 4])],
    hp: [f32; 3],
    nrm: [f32; 3],
    time_mode: u8,
    clip_y: Option<i32>,
) -> [f32; 3] {
    if lights.is_empty() {
        return [0.0, 0.0, 0.0];
    }
    let boost = match time_mode {
        1 => 0.95,
        2 => 1.32,
        3 => 1.55,
        _ => 0.55,
    };
    let sp = [
        hp[0] + nrm[0] * 0.18,
        hp[1] + nrm[1] * 0.18,
        hp[2] + nrm[2] * 0.18,
    ];
    let mut acc = [0.0f32; 3];
    for &(lp, lc) in lights {
        let rad = lp[3];
        let lx = lp[0] - sp[0];
        let ly = lp[1] - sp[1];
        let lz = lp[2] - sp[2];
        let d2 = lx * lx + ly * ly + lz * lz;
        if d2 >= rad * rad {
            continue;
        }
        let d = d2.sqrt().max(0.18);
        let ndotl = ((nrm[0] * lx + nrm[1] * ly + nrm[2] * lz) / d).max(0.18);
        let mut occ = 1.0f32;
        if d > 1.7 {
            let mx = (sp[0] + lx * 0.5).floor() as i32;
            let my = (sp[1] + ly * 0.5).floor() as i32;
            let mz = (sp[2] + lz * 0.5).floor() as i32;
            if is_ao_occ_cpu(world, mx, my, mz, clip_y) {
                occ = 0.15;
            }
        }
        let u_att = 1.0 - d / rad;
        let att = (u_att * u_att) / (1.0 + 0.12 * d2);
        let w = lc[3] * att * ndotl * occ * boost;
        acc[0] += lc[0] * w;
        acc[1] += lc[1] * w;
        acc[2] += lc[2] * w;
    }
    [acc[0].min(1.35), acc[1].min(1.35), acc[2].min(1.35)]
}

#[inline]
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let s = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * s,
        a[1] + (b[1] - a[1]) * s,
        a[2] + (b[2] - a[2]) * s,
    ]
}

#[inline]
fn sky_color(dy: f32, sun_dot: f32, time_mode: u8) -> [f32; 3] {
    let (zenith, horizon, sun_col) = match time_mode {
        1 => ([0.20, 0.27, 0.56], [0.95, 0.62, 0.44], [1.0, 0.88, 0.58]), // golden-hour sunset
        2 => ([0.06, 0.09, 0.22], [0.22, 0.20, 0.42], [0.85, 0.88, 1.0]), // twilight
        3 => ([0.03, 0.05, 0.12], [0.08, 0.11, 0.22], [0.82, 0.86, 1.0]), // night
        _ => ([0.26, 0.55, 0.92], [0.78, 0.88, 0.98], [1.0, 0.97, 0.86]), // crisp daylight
    };
    let t = (dy.max(0.0)).powf(0.55);
    let mut c = lerp3(horizon, zenith, t);
    // Soft atmospheric solar scatter near horizon for golden-hour & daylight depth
    if time_mode <= 1 && sun_dot > 0.2 {
        let horizon_band = (1.0 - dy.abs() * 1.4).clamp(0.0, 1.0);
        let scatter = sun_dot.powi(5) * horizon_band * if time_mode == 1 { 0.42 } else { 0.16 };
        c = lerp3(c, sun_col, scatter);
    }
    if sun_dot > 0.96 {
        let g = ((sun_dot - 0.96) / 0.04).powi(2);
        c = lerp3(c, sun_col, g);
    }
    c
}

/// Fast DDA shadow ray test with empty-section skipping!
fn trace_shadow(
    world: &World,
    ox: f32,
    oy: f32,
    oz: f32,
    sun: [f32; 3],
    max_dist: f32,
    clip_y: Option<i32>,
) -> f32 {
    let mut x = ox.floor() as i32;
    let mut y = oy.floor() as i32;
    let mut z = oz.floor() as i32;

    let step_x = if sun[0] >= 0.0 { 1 } else { -1 };
    let step_y = if sun[1] >= 0.0 { 1 } else { -1 };
    let step_z = if sun[2] >= 0.0 { 1 } else { -1 };

    let tdx = if sun[0].abs() > 1e-6 {
        (1.0 / sun[0]).abs()
    } else {
        1e9
    };
    let tdy = if sun[1].abs() > 1e-6 {
        (1.0 / sun[1]).abs()
    } else {
        1e9
    };
    let tdz = if sun[2].abs() > 1e-6 {
        (1.0 / sun[2]).abs()
    } else {
        1e9
    };

    let mut tmx = if sun[0] > 0.0 {
        ((x + 1) as f32 - ox) * tdx
    } else {
        (ox - x as f32) * tdx
    };
    let mut tmy = if sun[1] > 0.0 {
        ((y + 1) as f32 - oy) * tdy
    } else {
        (oy - y as f32) * tdy
    };
    let mut tmz = if sun[2] > 0.0 {
        ((z + 1) as f32 - oz) * tdz
    } else {
        (oz - z as f32) * tdz
    };

    let max_y_eff = clip_y.map_or(world.max_y_limit, |cy| world.max_y_limit.min(cy));
    let mut dist = 0.0f32;
    for _ in 0..128 {
        if dist > max_dist || y > max_y_eff || y < world.min_y_limit {
            break;
        }
        if tmx < tmy && tmx < tmz {
            dist = tmx;
            x += step_x;
            tmx += tdx;
        } else if tmy < tmz {
            dist = tmy;
            y += step_y;
            tmy += tdy;
        } else {
            dist = tmz;
            z += step_z;
            tmz += tdz;
        }
        let id = world.get_id(x, y, z);
        if id != 0 {
            let v = world.palette.vis(id);
            if v.is_full_cube
                || matches!(
                    v.shape,
                    BlockShape::SlabBottom | BlockShape::SlabTop | BlockShape::Stair { .. }
                )
                || v.baked_model.as_ref().is_some_and(|b| b.casts_shadow)
            {
                return 0.58;
            }
            if v.shape == BlockShape::FullCube && !v.transparent && !v.is_water {
                return 0.72;
            }
        }
    }
    1.0
}

#[inline]
fn intersect_sub_box(
    local_o: [f32; 3],
    rd: [f32; 3],
    b: [f32; 6],
    t_min_bound: f32,
    t_max_bound: f32,
) -> Option<(f32, u8, i8)> {
    let mut box_enter = f32::NEG_INFINITY;
    let mut box_exit = f32::INFINITY;
    let mut hit_axis = 1u8;
    let mut hit_sign = 1i8;

    for a in 0..3 {
        let min_v = b[a];
        let max_v = b[a + 3];
        if rd[a].abs() < 1e-7 {
            if local_o[a] < min_v || local_o[a] > max_v {
                return None;
            }
        } else {
            let inv = 1.0 / rd[a];
            let mut t0 = (min_v - local_o[a]) * inv;
            let mut t1 = (max_v - local_o[a]) * inv;
            let mut sgn: i8 = -1;
            if t0 > t1 {
                std::mem::swap(&mut t0, &mut t1);
                sgn = 1;
            }
            if t0 > box_enter {
                box_enter = t0;
                hit_axis = a as u8;
                hit_sign = sgn;
            }
            box_exit = box_exit.min(t1);
            if box_enter > box_exit {
                return None;
            }
        }
    }
    if box_exit < t_min_bound || box_enter > t_max_bound {
        return None;
    }
    Some((box_enter.max(t_min_bound), hit_axis, hit_sign))
}

struct CustomRayHit {
    t: f32,
    nrm: [f32; 3],
    axis: u8,
    sgn: i8,
    tex: [u8; 4],
    tint: bool,
}

#[inline]
fn face_from_axis_sign(axis: u8, sgn: i8) -> usize {
    match axis {
        1 => {
            if sgn > 0 {
                0
            } else {
                1
            }
        }
        0 => {
            if sgn > 0 {
                2
            } else {
                3
            }
        }
        _ => {
            if sgn > 0 {
                4
            } else {
                5
            }
        }
    }
}

#[inline]
fn local_box_st(face_idx: usize, hp: [f32; 3], bmin: [f32; 3], bmax: [f32; 3]) -> (f32, f32) {
    let frac = |num: f32, den: f32| -> f32 {
        if den.abs() < 1e-4 {
            0.5
        } else {
            (num / den).clamp(0.0, 1.0)
        }
    };
    let dx = bmax[0] - bmin[0];
    let dy = bmax[1] - bmin[1];
    let dz = bmax[2] - bmin[2];
    match face_idx {
        0 => (frac(hp[0] - bmin[0], dx), frac(hp[2] - bmin[2], dz)),
        1 => (frac(hp[0] - bmin[0], dx), frac(bmax[2] - hp[2], dz)),
        2 => (frac(bmax[2] - hp[2], dz), frac(bmax[1] - hp[1], dy)),
        3 => (frac(hp[2] - bmin[2], dz), frac(bmax[1] - hp[1], dy)),
        4 => (frac(hp[0] - bmin[0], dx), frac(bmax[1] - hp[1], dy)),
        _ => (frac(bmax[0] - hp[0], dx), frac(bmax[1] - hp[1], dy)),
    }
}

#[inline]
fn dominant_axis_sign(n: [f32; 3]) -> (u8, i8) {
    let ax = n[0].abs();
    let ay = n[1].abs();
    let az = n[2].abs();
    if ay >= ax && ay >= az {
        (1, if n[1] >= 0.0 { 1 } else { -1 })
    } else if ax >= az {
        (0, if n[0] >= 0.0 { 1 } else { -1 })
    } else {
        (2, if n[2] >= 0.0 { 1 } else { -1 })
    }
}

#[inline]
fn shade_from_normal_cpu(n: [f32; 3]) -> f32 {
    let sx = if n[0] >= 0.0 { 0.86 } else { 0.78 };
    let sy = if n[1] >= 0.0 { 1.00 } else { 0.58 };
    let sz = if n[2] >= 0.0 { 0.90 } else { 0.72 };
    let w2 = n[0] * n[0] + n[1] * n[1] + n[2] * n[2];
    (sx * n[0] * n[0] + sy * n[1] * n[1] + sz * n[2] * n[2]) / w2.max(1e-5)
}

/// Closed-form quadratic intersection between ray `(local_o + t*rd)` inside `[t_min, t_max]` and a
/// 4-corner bilinear sloped fluid volume (`y <= h(x, z)` where corners are `[h00, h10, h11, h01]`).
/// Returns `(hit_t, hit_axis, hit_sign, analytical_normal)`.
fn intersect_fluid_sloped_cpu(
    local_o: [f32; 3],
    rd: [f32; 3],
    t_range: (f32, f32),
    entry: (u8, i8, bool),
    h: [f32; 4], // [h00, h10, h11, h01]
) -> Option<(f32, u8, i8, [f32; 3])> {
    let (t_min, t_max) = t_range;
    let (entry_axis, entry_sgn, skip_entry_side) = entry;
    let [h00, h10, h11, h01] = h;
    let c0 = h00;
    let cx = h10 - h00;
    let cz = h01 - h00;
    let cxz = h00 - h10 - h01 + h11;

    let eval_h = |x: f32, z: f32| -> f32 { c0 + cx * x + cz * z + cxz * x * z };
    let eval_n = |x: f32, z: f32| -> [f32; 3] {
        let dhdx = cx + cxz * z;
        let dhdz = cz + cxz * x;
        let l = (dhdx * dhdx + 1.0 + dhdz * dhdz).sqrt().max(1e-5);
        [-dhdx / l, 1.0 / l, -dhdz / l]
    };

    // 1. Entry point check: if ray enters side/bottom/top face already inside the liquid column
    let ep = [
        local_o[0] + rd[0] * t_min,
        local_o[1] + rd[1] * t_min,
        local_o[2] + rd[2] * t_min,
    ];
    let ex = ep[0].clamp(0.0, 1.0);
    let ez = ep[2].clamp(0.0, 1.0);
    let surf_at_entry = eval_h(ex, ez);
    if ep[1] <= surf_at_entry + 1e-4 {
        if skip_entry_side {
            return None;
        }
        let nrm = if entry_axis == 1 && entry_sgn > 0 {
            eval_n(ex, ez)
        } else if entry_axis == 1 {
            [0.0, -1.0, 0.0]
        } else if entry_axis == 0 {
            [entry_sgn as f32, 0.0, 0.0]
        } else {
            [0.0, 0.0, entry_sgn as f32]
        };
        return Some((t_min, entry_axis, entry_sgn, nrm));
    }

    // 2. Ray entered the air wedge ABOVE the sloped fluid -> solve exact bilinear top surface `ro.y + t*rd.y = h(ro.x + t*rd.x, ro.z + t*rd.z)`
    let a = cxz * rd[0] * rd[2];
    let b = cx * rd[0] + cz * rd[2] + cxz * (local_o[0] * rd[2] + local_o[2] * rd[0]) - rd[1];
    let c = c0 + cx * local_o[0] + cz * local_o[2] + cxz * local_o[0] * local_o[2] - local_o[1];

    let mut roots = [f32::INFINITY; 2];
    let mut n_roots = 0usize;
    if a.abs() < 1e-6 {
        if b.abs() > 1e-7 {
            roots[0] = -c / b;
            n_roots = 1;
        }
    } else {
        let disc = b * b - 4.0 * a * c;
        if disc >= 0.0 {
            let sd = disc.sqrt();
            let inv2a = 0.5 / a;
            let r0 = (-b - sd) * inv2a;
            let r1 = (-b + sd) * inv2a;
            if r0 <= r1 {
                roots[0] = r0;
                roots[1] = r1;
            } else {
                roots[0] = r1;
                roots[1] = r0;
            }
            n_roots = 2;
        }
    }

    for &tc in &roots[..n_roots] {
        if tc >= t_min - 1e-4 && tc <= t_max + 1e-4 {
            let hx = local_o[0] + rd[0] * tc;
            let hz = local_o[2] + rd[2] * tc;
            if (-1e-3..=1.001).contains(&hx) && (-1e-3..=1.001).contains(&hz) {
                let n = eval_n(hx.clamp(0.0, 1.0), hz.clamp(0.0, 1.0));
                return Some((tc.max(t_min), 1, 1, n));
            }
        }
    }
    None
}

/// Alpha-aware exact rotated OBB ray intersection for custom 3D mod models (handles cutout pass-through & inside faces!).
fn intersect_custom_model_cpu(
    world: &World,
    baked: &crate::mod_models::BakedBlockModel,
    local_o: [f32; 3],
    rd: [f32; 3],
    t_min_bound: f32,
    t_max_bound: f32,
) -> Option<CustomRayHit> {
    let mut best: Option<CustomRayHit> = None;
    let mut best_t = t_max_bound;

    for b in &baked.boxes {
        let (ro_l, rd_l) = if b.has_rot {
            let dl = [
                local_o[0] - b.trans[0],
                local_o[1] - b.trans[1],
                local_o[2] - b.trans[2],
            ];
            (
                crate::mod_models::mat3_transpose_vec(b.rot, dl),
                crate::mod_models::mat3_transpose_vec(b.rot, rd),
            )
        } else {
            (local_o, rd)
        };

        let mut pmin = [
            b.bmin[0].min(b.bmax[0]),
            b.bmin[1].min(b.bmax[1]),
            b.bmin[2].min(b.bmax[2]),
        ];
        let mut pmax = [
            b.bmin[0].max(b.bmax[0]),
            b.bmin[1].max(b.bmax[1]),
            b.bmin[2].max(b.bmax[2]),
        ];
        let axis_flip = [
            if b.bmin[0] > b.bmax[0] { -1i8 } else { 1i8 },
            if b.bmin[1] > b.bmax[1] { -1i8 } else { 1i8 },
            if b.bmin[2] > b.bmax[2] { -1i8 } else { 1i8 },
        ];
        let inverted = crate::mod_models::is_box_inverted(b.bmin, b.bmax);
        for a in 0..3 {
            if pmax[a] - pmin[a] < 0.004 {
                pmin[a] -= 0.002;
                pmax[a] += 0.002;
            }
        }

        let mut t_en = -1e30f32;
        let mut t_ex = 1e30f32;
        let mut en_ax = 1u8;
        let mut en_sg = 1i8;
        let mut ex_ax = 1u8;
        let mut ex_sg = -1i8;
        let mut hit = true;
        for a in 0..3 {
            if rd_l[a].abs() < 1e-7 {
                if ro_l[a] < pmin[a] || ro_l[a] > pmax[a] {
                    hit = false;
                    break;
                }
            } else {
                let inv = 1.0 / rd_l[a];
                let mut t0 = (pmin[a] - ro_l[a]) * inv;
                let mut t1 = (pmax[a] - ro_l[a]) * inv;
                let mut sg0 = -1i8;
                let mut sg1 = 1i8;
                if t0 > t1 {
                    std::mem::swap(&mut t0, &mut t1);
                    std::mem::swap(&mut sg0, &mut sg1);
                }
                if t0 > t_en {
                    t_en = t0;
                    en_ax = a as u8;
                    en_sg = sg0;
                }
                if t1 < t_ex {
                    t_ex = t1;
                    ex_ax = a as u8;
                    ex_sg = sg1;
                }
                if t_en > t_ex {
                    hit = false;
                    break;
                }
            }
        }
        if !hit || t_ex < t_min_bound - 1e-3 || t_en >= best_t {
            continue;
        }

        // Test entry face first (allowing slight negative tolerance for flush rotated bounds & overhanging eaves);
        // if absent or cutout-transparent, test exit (interior) face so hollow/filigree props render cleanly!
        // For inverted inside-out boxes (`from[a] > to[a]` parity), only the inward-facing exit face is front-facing!
        let min_en = (t_min_bound - 0.5).max(0.0);
        let candidates = [
            (t_en, en_ax, en_sg, false, min_en),
            (t_ex, ex_ax, ex_sg, true, (t_min_bound - 1e-3).max(0.0)),
        ];
        for (tc, ax, sg, is_back, min_t_ok) in candidates {
            if inverted && !is_back {
                continue;
            }
            if tc < min_t_ok || tc >= best_t {
                continue;
            }
            let fidx = face_from_axis_sign(ax, sg * axis_flip[ax as usize]);
            let bf = b.faces[fidx];
            if !bf.present {
                continue;
            }
            let hp_l = [
                ro_l[0] + rd_l[0] * tc,
                ro_l[1] + rd_l[1] * tc,
                ro_l[2] + rd_l[2] * tc,
            ];
            let (s, t) = local_box_st(fidx, hp_l, b.bmin, b.bmax);
            let uv = crate::mod_models::map_face_uv(bf.uv, bf.uv_rot, s, t);
            let tex = world.palette.sample_tile(bf.tile, uv[0], uv[1]);
            if tex[3] < 20 {
                continue; // Cutout hole -> let ray pass through to back face or other boxes!
            }
            let mut n_l = crate::mod_models::box_face_normal(fidx, b.bmin, b.bmax);
            if is_back && !inverted {
                n_l = [-n_l[0], -n_l[1], -n_l[2]];
            }
            let n_w = if b.has_rot {
                crate::mod_models::mat3_vec(b.rot, n_l)
            } else {
                n_l
            };
            let (dom_ax, dom_sg) = dominant_axis_sign(n_w);
            best_t = tc;
            best = Some(CustomRayHit {
                t: tc,
                nrm: n_w,
                axis: dom_ax,
                sgn: dom_sg,
                tex,
                tint: bf.tint,
            });
            break;
        }
    }
    best
}

/// Compute exact ray exit t from a 16-block grid cell (for empty-chunk & empty-section skipping!)
#[inline]
fn next_cell16_t(o: f32, d: f32, cell: i32) -> f32 {
    if d.abs() < 1e-7 {
        1e9
    } else if d > 0.0 {
        (((cell + 1) * 16) as f32 - o) / d
    } else {
        ((cell * 16) as f32 - o) / d
    }
}

pub use crate::gpu::CameraView;

/// Render output paired with the exact backend used (`"gpu_wgpu"` or `"cpu_fallback"`).
pub struct RenderOutput {
    pub bytes: Vec<u8>,
    pub renderer: &'static str,
}

/// Multi-threaded 3D DDA Renderer: automatically offloads to Hardware GPU (`wgpu` DX12/Vulkan/Metal) when detected,
/// transparently falling back to 2-Level Empty-Skipping CPU Rayon DDA on headless/CPU-only systems!
pub fn render_camera_png(world: &World, view: &CameraView<'_>) -> Vec<u8> {
    render_camera_png_ex(world, view, &crate::gpu::RenderSettings::standard(), None)
}

/// Extended camera renderer returning PNG bytes AND explicit renderer tag (`"gpu_wgpu"` | `"cpu_fallback"`).
/// Encode an RGBA8 image buffer as PNG without panicking on encoder errors.
pub fn encode_rgba_image_png(
    img: &ImageBuffer<Rgba<u8>, Vec<u8>>,
    context: &str,
) -> Result<Vec<u8>, String> {
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| format!("{context}: PNG encode failed: {e}"))?;
    Ok(out.into_inner())
}

/// Fallible camera renderer returning PNG bytes + active backend telemetry (zero-panic).
pub fn try_render_camera_png_with_meta(
    world: &World,
    view: &CameraView<'_>,
    settings: &crate::gpu::RenderSettings,
    on_progress: Option<&mut dyn FnMut(f32)>,
) -> Result<RenderOutput, String> {
    let w = view.width.clamp(160, 3840);
    let h = view.height.clamp(120, 2160);
    let max_dist = view.max_dist.clamp(64.0, 16000.0);
    let eff_view = CameraView {
        width: w,
        height: h,
        max_dist,
        ..*view
    };
    let rgba_out = render_camera_rgba_with_meta(world, &eff_view, settings, on_progress);
    let expected_bytes = (w as usize).saturating_mul(h as usize).saturating_mul(4);
    let got_bytes = rgba_out.bytes.len();
    let img: ImageBuffer<Rgba<u8>, Vec<u8>> =
        ImageBuffer::from_raw(w, h, rgba_out.bytes).ok_or_else(|| {
            format!(
                "Camera RGBA buffer size mismatch for {w}x{h}: expected {expected_bytes} bytes, got {got_bytes}"
            )
        })?;
    let png = encode_rgba_image_png(&img, "render_camera_png_with_meta")?;
    let bytes = if world.display_entities.is_empty() {
        png
    } else {
        composite_display_entities_overlay(png, world, &eff_view)
    };
    Ok(RenderOutput {
        bytes,
        renderer: rgba_out.renderer,
    })
}

pub fn render_camera_png_with_meta(
    world: &World,
    view: &CameraView<'_>,
    settings: &crate::gpu::RenderSettings,
    on_progress: Option<&mut dyn FnMut(f32)>,
) -> RenderOutput {
    match try_render_camera_png_with_meta(world, view, settings, on_progress) {
        Ok(out) => out,
        Err(err) => {
            eprintln!("[Ouranix] {err}");
            RenderOutput {
                bytes: Vec::new(),
                renderer: "error",
            }
        }
    }
}

/// Extended camera renderer returning PNG bytes (supports up to 4K `3840x2160` + Pro Cinematic Studio effects!).
pub fn render_camera_png_ex(
    world: &World,
    view: &CameraView<'_>,
    settings: &crate::gpu::RenderSettings,
    on_progress: Option<&mut dyn FnMut(f32)>,
) -> Vec<u8> {
    render_camera_png_with_meta(world, view, settings, on_progress).bytes
}

/// Extended camera renderer returning tightly-packed RGBA8 bytes (zero PNG roundtrip overhead for 60fps MP4 piping!).
pub fn render_camera_rgba_ex(
    world: &World,
    view: &CameraView<'_>,
    settings: &crate::gpu::RenderSettings,
    on_progress: Option<&mut dyn FnMut(f32)>,
) -> Vec<u8> {
    render_camera_rgba_with_meta(world, view, settings, on_progress).bytes
}

/// Extended camera renderer returning tightly-packed RGBA8 bytes AND exact renderer backend (`"gpu_wgpu"` | `"cpu_fallback"`).
pub fn render_camera_rgba_with_meta(
    world: &World,
    view: &CameraView<'_>,
    settings: &crate::gpu::RenderSettings,
    on_progress: Option<&mut dyn FnMut(f32)>,
) -> RenderOutput {
    let w = view.width.clamp(160, 3840);
    let h = view.height.clamp(120, 2160);
    let max_dist = view.max_dist.clamp(64.0, 16000.0);
    let eff_view = CameraView {
        width: w,
        height: h,
        max_dist,
        ..*view
    };
    if let Some(gpu_rgba) =
        crate::gpu::gpu_render_camera_rgba_ex(world, &eff_view, settings, on_progress)
    {
        return RenderOutput {
            bytes: gpu_rgba,
            renderer: "gpu_wgpu",
        };
    }
    RenderOutput {
        bytes: render_camera_rgba_cpu_only(world, &eff_view, settings),
        renderer: "cpu_fallback",
    }
}

mod block_preview;
mod dda;
mod overlay;
mod palette_sheet;
#[cfg(test)]
#[path = "tests.rs"]
mod preview_tests;
mod ref_compare;
mod sheets;
#[cfg(test)]
mod tests_p0_p1;
mod walkthrough;

pub use block_preview::{
    BlockStatePreviewItem, compose_block_states_contact_sheet, render_block_states_preview,
};
pub use dda::render_camera_rgba_cpu_only;
pub use overlay::sample_camera_depth_grid;
use overlay::*;
pub use palette_sheet::{PaletteSheetOpts, try_render_palette_sheet_png};
pub use ref_compare::{
    RefCompareOutput, RefLandmark, compose_ref_compare, measure_ref_landmarks, parse_ref_landmarks,
    read_reference_image_exif, resolve_ref_compare_render_size,
};
pub use sheets::{
    OrthoElevationOpts, camera_for_named_view, render_closeups_png, render_multiscale_png,
    render_ortho_elevations_png, render_turnaround_png, try_render_closeups_png,
    try_render_multiscale_png, try_render_ortho_elevations_png, try_render_turnaround_png,
};
pub use walkthrough::{try_render_bay_corner_sample_png, try_render_walkthrough_3pt_png};
