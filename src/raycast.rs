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
    let dx = (bmax[0] - bmin[0]).max(1e-4);
    let dy = (bmax[1] - bmin[1]).max(1e-4);
    let dz = (bmax[2] - bmin[2]).max(1e-4);
    let (s, t) = match face_idx {
        0 => ((hp[0] - bmin[0]) / dx, (hp[2] - bmin[2]) / dz),
        1 => ((hp[0] - bmin[0]) / dx, (bmax[2] - hp[2]) / dz),
        2 => ((bmax[2] - hp[2]) / dz, (bmax[1] - hp[1]) / dy),
        3 => ((hp[2] - bmin[2]) / dz, (bmax[1] - hp[1]) / dy),
        4 => ((hp[0] - bmin[0]) / dx, (bmax[1] - hp[1]) / dy),
        _ => ((bmax[0] - hp[0]) / dx, (bmax[1] - hp[1]) / dy),
    };
    (s.clamp(0.0, 1.0), t.clamp(0.0, 1.0))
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

        let mut pmin = b.bmin;
        let mut pmax = b.bmax;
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
        let min_en = (t_min_bound - 0.5).max(0.0);
        let candidates = [
            (t_en, en_ax, en_sg, false, min_en),
            (t_ex, ex_ax, ex_sg, true, (t_min_bound - 1e-3).max(0.0)),
        ];
        for (tc, ax, sg, is_back, min_t_ok) in candidates {
            if tc < min_t_ok || tc >= best_t {
                continue;
            }
            let fidx = face_from_axis_sign(ax, sg);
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
            let mut n_l = crate::mod_models::face_normal(fidx);
            if is_back {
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

/// Pure CPU Rayon camera raycaster (used for `--no-gpu` fallback and dual-renderer pixel parity tests).
pub fn render_camera_rgba_cpu_only(
    world: &World,
    eff_view: &CameraView<'_>,
    settings: &crate::gpu::RenderSettings,
) -> Vec<u8> {
    let CameraView {
        cam,
        look_at,
        fov_deg,
        width: w,
        height: h,
        max_dist,
        time_of_day,
        clip_y,
    } = *eff_view;
    let time_mode: u8 = match time_of_day.to_lowercase().as_str() {
        "sunset" | "dusk" | "golden" | "golden_hour" => 1,
        "twilight" | "evening" => 2,
        "night" => 3,
        _ => 0,
    };
    let ambient_scale: f32 = match time_mode {
        1 => 0.88,
        2 => 0.62,
        3 => 0.42,
        _ => 1.00,
    };

    let fx = look_at[0] - cam[0];
    let fy = look_at[1] - cam[1];
    let fz = look_at[2] - cam[2];
    let fl = (fx * fx + fy * fy + fz * fz).sqrt().max(1e-5);
    let fwd = [fx / fl, fy / fl, fz / fl];

    let up_ref = if fwd[1].abs() > 0.98 {
        [0.0, 0.0, -1.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let rx = fwd[1] * up_ref[2] - fwd[2] * up_ref[1];
    let ry = fwd[2] * up_ref[0] - fwd[0] * up_ref[2];
    let rz = fwd[0] * up_ref[1] - fwd[1] * up_ref[0];
    let rl = (rx * rx + ry * ry + rz * rz).sqrt().max(1e-5);
    let right = [rx / rl, ry / rl, rz / rl];
    let up = [
        right[1] * fwd[2] - right[2] * fwd[1],
        right[2] * fwd[0] - right[0] * fwd[2],
        right[0] * fwd[1] - right[1] * fwd[0],
    ];

    let sun_raw = settings
        .sun_dir_override
        .unwrap_or_else(|| match time_mode {
            // Low raking golden-hour side-light that carves reliefs, eaves, and plinth contact shadows
            1 => [0.84f32, 0.24, 0.48],
            2 | 3 => [-0.45f32, 0.58, -0.68],
            _ => [0.64f32, 0.58, 0.50],
        });
    let sl = (sun_raw[0] * sun_raw[0] + sun_raw[1] * sun_raw[1] + sun_raw[2] * sun_raw[2])
        .sqrt()
        .max(1e-5);
    let sun = [sun_raw[0] / sl, sun_raw[1] / sl, sun_raw[2] / sl];

    let aspect = w as f32 / h as f32;
    let is_ortho = fov_deg < 0.0;
    let (half_h, half_w) = if is_ortho {
        let oh = (-fov_deg).clamp(0.5, 2000.0);
        (oh, oh * aspect)
    } else {
        let hh = (fov_deg.clamp(10.0, 130.0).to_radians() * 0.5).tan();
        (hh, hh * aspect)
    };
    let is_vanilla = settings.vanilla;
    let is_transparent_bg = settings.transparent_bg;
    let bounds = world.info().bounds;
    let fog_start = if !is_vanilla && settings.fog_density > 0.0 {
        max_dist * 0.58
    } else {
        max_dist * 0.72
    };
    let point_lights = collect_emissive_lights(world, look_at, clip_y, 64);

    let rows: Vec<Vec<[u8; 4]>> = (0..h)
        .into_par_iter()
        .map(|py| {
            let ndc_y = 1.0 - 2.0 * ((py as f32 + 0.5) / h as f32);
            let mut row = Vec::with_capacity(w as usize);
            for px in 0..w {
                let ndc_x = 2.0 * ((px as f32 + 0.5) / w as f32) - 1.0;
                let (ray_o, rd) = if is_ortho {
                    let ro = [
                        cam[0] + right[0] * (ndc_x * half_w) + up[0] * (ndc_y * half_h),
                        cam[1] + right[1] * (ndc_x * half_w) + up[1] * (ndc_y * half_h),
                        cam[2] + right[2] * (ndc_x * half_w) + up[2] * (ndc_y * half_h),
                    ];
                    (ro, fwd)
                } else {
                    let dx = fwd[0] + right[0] * (ndc_x * half_w) + up[0] * (ndc_y * half_h);
                    let dy = fwd[1] + right[1] * (ndc_x * half_w) + up[1] * (ndc_y * half_h);
                    let dz = fwd[2] + right[2] * (ndc_x * half_w) + up[2] * (ndc_y * half_h);
                    let dl = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-6);
                    (cam, [dx / dl, dy / dl, dz / dl])
                };

                let sun_dot = rd[0] * sun[0] + rd[1] * sun[1] + rd[2] * sun[2];
                let bg_sky = sky_color(rd[1], sun_dot, time_mode);

                let mut t_enter = 0.0f32;
                let mut t_exit = max_dist;
                if let Some(ref b) = bounds {
                    let bmin = [b.min_x as f32 - 1.0, b.min_y as f32 - 1.0, b.min_z as f32 - 1.0];
                    let bmax_y = match clip_y {
                        Some(cy) => (b.max_y as f32 + 2.0).min((cy + 1) as f32 + 0.05),
                        None => b.max_y as f32 + 2.0,
                    };
                    let bmax = [b.max_x as f32 + 2.0, bmax_y, b.max_z as f32 + 2.0];
                    let mut hit_box = true;
                    for a in 0..3 {
                        if rd[a].abs() < 1e-7 {
                            if ray_o[a] < bmin[a] || ray_o[a] > bmax[a] {
                                hit_box = false;
                                break;
                            }
                        } else {
                            let inv = 1.0 / rd[a];
                            let mut t0 = (bmin[a] - ray_o[a]) * inv;
                            let mut t1 = (bmax[a] - ray_o[a]) * inv;
                            if t0 > t1 {
                                std::mem::swap(&mut t0, &mut t1);
                            }
                            t_enter = t_enter.max(t0);
                            t_exit = t_exit.min(t1);
                            if t_enter > t_exit {
                                hit_box = false;
                                break;
                            }
                        }
                    }
                    if !hit_box {
                        if is_transparent_bg {
                            row.push([0, 0, 0, 0]);
                        } else {
                            row.push([(bg_sky[0] * 255.0) as u8, (bg_sky[1] * 255.0) as u8, (bg_sky[2] * 255.0) as u8, 255]);
                        }
                        continue;
                    }
                } else {
                    if is_transparent_bg {
                        row.push([0, 0, 0, 0]);
                    } else {
                        row.push([(bg_sky[0] * 255.0) as u8, (bg_sky[1] * 255.0) as u8, (bg_sky[2] * 255.0) as u8, 255]);
                    }
                    continue;
                }

                let start_t = (t_enter - 0.02).max(0.0);
                let ox = ray_o[0] + rd[0] * start_t;
                let oy = ray_o[1] + rd[1] * start_t;
                let oz = ray_o[2] + rd[2] * start_t;

                let step_x = if rd[0] >= 0.0 { 1 } else { -1 };
                let step_y = if rd[1] >= 0.0 { 1 } else { -1 };
                let step_z = if rd[2] >= 0.0 { 1 } else { -1 };
                let tdx = if rd[0].abs() > 1e-7 { (1.0 / rd[0]).abs() } else { 1e9 };
                let tdy = if rd[1].abs() > 1e-7 { (1.0 / rd[1]).abs() } else { 1e9 };
                let tdz = if rd[2].abs() > 1e-7 { (1.0 / rd[2]).abs() } else { 1e9 };

                let mut ix = ox.floor() as i32;
                let mut iy = oy.floor() as i32;
                let mut iz = oz.floor() as i32;
                let mut tmx = if rd[0] > 0.0 { ((ix + 1) as f32 - ox) * tdx } else { (ox - ix as f32) * tdx };
                let mut tmy = if rd[1] > 0.0 { ((iy + 1) as f32 - oy) * tdy } else { (oy - iy as f32) * tdy };
                let mut tmz = if rd[2] > 0.0 { ((iz + 1) as f32 - oz) * tdz } else { (oz - iz as f32) * tdz };

                let mut acc_rgb = [0.0f32; 3];
                let mut acc_alpha = 0.0f32;
                let mut last_axis = 1u8;
                let mut cur_t = 0.0f32;
                let limit_t = t_exit - start_t;
                let mut prev_id = 0u16;

                let mut cached_ck = (i32::MIN, i32::MIN);
                let mut cached_col: Option<&crate::world::ChunkCol> = None;

                // Empty-Chunk & Empty-Section Skipping DDA Loop!
                for _ in 0..16384 {
                    if cur_t > limit_t || acc_alpha >= 0.97 {
                        break;
                    }
                    let cx = ix.div_euclid(16);
                    let cz = iz.div_euclid(16);
                    if (cx, cz) != cached_ck {
                        cached_ck = (cx, cz);
                        cached_col = world.chunks.get(&(cx, cz));
                    }

                    // FAST SKIP #1: Entire 16x16 chunk column is empty -> jump straight across it!
                    let col = match cached_col {
                        Some(c) if c.non_air > 0 => c,
                        _ => {
                            let tx16 = next_cell16_t(ox, rd[0], cx);
                            let tz16 = next_cell16_t(oz, rd[2], cz);
                            let jump_t = tx16.min(tz16);
                            if jump_t <= cur_t + 1e-4 {
                                cur_t += 0.01;
                            } else {
                                last_axis = if tx16 < tz16 { 0 } else { 2 };
                                cur_t = jump_t + 1e-4;
                            }
                            let nx = ox + rd[0] * cur_t;
                            let ny = oy + rd[1] * cur_t;
                            let nz = oz + rd[2] * cur_t;
                            ix = nx.floor() as i32;
                            iy = ny.floor() as i32;
                            iz = nz.floor() as i32;
                            tmx = if rd[0] > 0.0 { ((ix + 1) as f32 - ox) * tdx } else { (ox - ix as f32) * tdx };
                            tmy = if rd[1] > 0.0 { ((iy + 1) as f32 - oy) * tdy } else { (oy - iy as f32) * tdy };
                            tmz = if rd[2] > 0.0 { ((iz + 1) as f32 - oz) * tdz } else { (oz - iz as f32) * tdz };
                            prev_id = 0;
                            continue;
                        }
                    };

                    // FAST SKIP #2: Entire 16x16x16 vertical section is air -> jump straight to next 16^3 cell!
                    let sy = iy.div_euclid(16);
                    let sec = match col.sections.get(&sy) {
                        Some(s) if s.non_air > 0 => s,
                        _ => {
                            let tx16 = next_cell16_t(ox, rd[0], cx);
                            let ty16 = next_cell16_t(oy, rd[1], sy);
                            let tz16 = next_cell16_t(oz, rd[2], cz);
                            let jump_t = tx16.min(ty16).min(tz16);
                            if jump_t <= cur_t + 1e-4 {
                                cur_t += 0.01;
                            } else {
                                last_axis = if tx16 <= ty16 && tx16 <= tz16 {
                                    0
                                } else if ty16 <= tz16 {
                                    1
                                } else {
                                    2
                                };
                                cur_t = jump_t + 1e-4;
                            }
                            let nx = ox + rd[0] * cur_t;
                            let ny = oy + rd[1] * cur_t;
                            let nz = oz + rd[2] * cur_t;
                            ix = nx.floor() as i32;
                            iy = ny.floor() as i32;
                            iz = nz.floor() as i32;
                            tmx = if rd[0] > 0.0 { ((ix + 1) as f32 - ox) * tdx } else { (ox - ix as f32) * tdx };
                            tmy = if rd[1] > 0.0 { ((iy + 1) as f32 - oy) * tdy } else { (oy - iy as f32) * tdy };
                            tmz = if rd[2] > 0.0 { ((iz + 1) as f32 - oz) * tdz } else { (oz - iz as f32) * tdz };
                            prev_id = 0;
                            continue;
                        }
                    };

                    let next_t = tmx.min(tmy).min(tmz);
                    let id = if clip_y.is_some_and(|cy| iy > cy) {
                        0
                    } else {
                        sec.get(ix.rem_euclid(16) as usize, iy.rem_euclid(16) as usize, iz.rem_euclid(16) as usize)
                    };
                    if id != 0 && !(id == prev_id && world.palette.vis(id).transparent) {
                        let vis = world.palette.vis(id);

                        type ResolvedRayHit = (f32, u8, i8, [u8; 4], f32, [f32; 3], bool);
                        let live_baked_holder = if let Some(cc) = world
                            .block_entities
                            .get(&(ix, iy, iz))
                            .and_then(|be| be.copycat.as_ref())
                        {
                            world.palette.bake_copycat_model(id, cc)
                        } else if let Some(kind) = vis.live_mod_conn {
                            let nb = [
                                world.get_id(ix, iy + 1, iz),
                                world.get_id(ix, iy - 1, iz),
                                world.get_id(ix + 1, iy, iz),
                                world.get_id(ix - 1, iy, iz),
                                world.get_id(ix, iy, iz + 1),
                                world.get_id(ix, iy, iz - 1),
                            ];
                            let mask = world.palette.live_mod_conn_mask(id, kind, nb);
                            world.palette.bake_live_mod_conn(id, kind, mask)
                        } else {
                            None
                        };
                        let active_baked = live_baked_holder.as_ref().or(vis.baked_model.as_ref());
                        let resolved_hit: Option<ResolvedRayHit> = if let Some(baked) = active_baked {
                            let local_o = [ox - ix as f32, oy - iy as f32, oz - iz as f32];
                            intersect_custom_model_cpu(world, baked, local_o, rd, cur_t.max(0.0), next_t + 1e-4).map(|ch| {
                                (ch.t, ch.axis, ch.sgn, ch.tex, shade_from_normal_cpu(ch.nrm), ch.nrm, ch.tint)
                            })
                        } else if let BlockShape::Fluid { is_lava, .. } = vis.shape {
                            let sample_nb = |dx: i32, dy: i32, dz: i32| -> (bool, bool, u8) {
                                let ny = iy + dy;
                                if clip_y.is_some_and(|cy| ny > cy) {
                                    return (false, false, 0);
                                }
                                let nid = world.get_id(ix + dx, ny, iz + dz);
                                if nid == 0 {
                                    return (false, false, 0);
                                }
                                let nv = world.palette.vis(nid);
                                match nv.shape {
                                    BlockShape::Fluid { level: nl, is_lava: nlava } if nlava == is_lava => (true, false, nl),
                                    _ if !is_lava && nv.is_waterlogged => (true, false, 0),
                                    _ => (false, nv.is_full_cube, 0),
                                }
                            };
                            let corners = fluid_corner_heights(sample_nb);
                            let entry_sgn = match last_axis {
                                0 => -step_x as i8,
                                1 => -step_y as i8,
                                _ => -step_z as i8,
                            };
                            let prev_same_fluid = prev_id != 0 && {
                                let pv = world.palette.vis(prev_id);
                                matches!(pv.shape, BlockShape::Fluid { is_lava: pl, .. } if pl == is_lava)
                                    || (!is_lava && pv.is_waterlogged)
                            };
                            let local_o = [ox - ix as f32, oy - iy as f32, oz - iz as f32];
                            intersect_fluid_sloped_cpu(
                                local_o,
                                rd,
                                (cur_t.max(0.0), next_t),
                                (last_axis, entry_sgn, prev_same_fluid),
                                corners,
                            )
                            .map(|(hit_t, hit_axis, hit_sign, nrm)| {
                                let hx = ox + rd[0] * hit_t;
                                let hy = oy + rd[1] * hit_t;
                                let hz = oz + rd[2] * hit_t;
                                let fx_u = (hx - ix as f32).clamp(0.0, 0.9999);
                                let fy_u = (hy - iy as f32).clamp(0.0, 0.9999);
                                let fz_u = (hz - iz as f32).clamp(0.0, 0.9999);
                                let is_sloped = (corners[0] - corners[1]).abs() > 0.01
                                    || (corners[1] - corners[2]).abs() > 0.01
                                    || (corners[2] - corners[3]).abs() > 0.01;
                                let (tile, u, v, face_shade) = match hit_axis {
                                    1 => {
                                        if hit_sign < 0 {
                                            (vis.bottom_tile, fx_u, fz_u, 0.58)
                                        } else {
                                            (if is_sloped { vis.side_tile } else { vis.top_tile }, fx_u, fz_u, shade_from_normal_cpu(nrm))
                                        }
                                    }
                                    0 => (vis.side_tile, fz_u, 1.0 - fy_u, if hit_sign < 0 { 0.78 } else { 0.86 }),
                                    _ => (vis.side_tile, fx_u, 1.0 - fy_u, if hit_sign < 0 { 0.72 } else { 0.90 }),
                                };
                                let tex = world.palette.sample_tile(tile, u, v);
                                (hit_t, hit_axis, hit_sign, tex, face_shade, nrm, false)
                            })
                        } else {
                            let hit_info: Option<(f32, u8, i8)> = if vis.shape == BlockShape::FullCube {
                                let sgn = match last_axis {
                                    0 => -step_x as i8,
                                    1 => -step_y as i8,
                                    _ => -step_z as i8,
                                };
                                Some((cur_t, last_axis, sgn))
                            } else {
                                let (cxn, cxp, czn, czp) = match vis.shape {
                                    BlockShape::WallPost | BlockShape::FencePost | BlockShape::PaneThin => (
                                        shape_connects(vis.shape, world.palette.vis(world.get_id(ix - 1, iy, iz))),
                                        shape_connects(vis.shape, world.palette.vis(world.get_id(ix + 1, iy, iz))),
                                        shape_connects(vis.shape, world.palette.vis(world.get_id(ix, iy, iz - 1))),
                                        shape_connects(vis.shape, world.palette.vis(world.get_id(ix, iy, iz + 1))),
                                    ),
                                    _ => (false, false, false, false),
                                };
                                let wall_tall = matches!(vis.shape, BlockShape::WallPost) && {
                                    let av = world.palette.vis(world.get_id(ix, iy + 1, iz));
                                    av.is_full_cube || matches!(av.shape, BlockShape::WallPost)
                                };
                                let (boxes, n_boxes) = crate::palette::build_sub_boxes_ex(vis.shape, cxn, cxp, czn, czp, wall_tall);
                                let local_o = [ox - ix as f32, oy - iy as f32, oz - iz as f32];
                                let mut best: Option<(f32, u8, i8)> = None;
                                for b in &boxes[..n_boxes] {
                                    if let Some((th, ax, sg)) = intersect_sub_box(local_o, rd, *b, cur_t.max(0.0), next_t + 1e-4)
                                        && best.is_none_or(|(bt, _, _)| th < bt) {
                                            best = Some((th, ax, sg));
                                        }
                                }
                                best
                            };
                            hit_info.map(|(hit_t, hit_axis, hit_sign)| {
                                let hx = ox + rd[0] * hit_t;
                                let hy = oy + rd[1] * hit_t;
                                let hz = oz + rd[2] * hit_t;
                                let fx_u = (hx - ix as f32).clamp(0.0, 0.9999);
                                let fy_u = (hy - iy as f32).clamp(0.0, 0.9999);
                                let fz_u = (hz - iz as f32).clamp(0.0, 0.9999);
                                let (tile, u, v, face_shade, nrm) = match hit_axis {
                                    1 => {
                                        if hit_sign < 0 {
                                            (vis.bottom_tile, fx_u, fz_u, 0.58, [0.0, -1.0, 0.0])
                                        } else {
                                            (vis.top_tile, fx_u, fz_u, 1.00, [0.0, 1.0, 0.0])
                                        }
                                    }
                                    0 => (
                                        vis.side_tile,
                                        fz_u,
                                        1.0 - fy_u,
                                        if hit_sign < 0 { 0.78 } else { 0.86 },
                                        [hit_sign as f32, 0.0, 0.0],
                                    ),
                                    _ => (
                                        vis.side_tile,
                                        fx_u,
                                        1.0 - fy_u,
                                        if hit_sign < 0 { 0.72 } else { 0.90 },
                                        [0.0, 0.0, hit_sign as f32],
                                    ),
                                };
                                let tex = world.palette.sample_tile(tile, u, v);
                                (hit_t, hit_axis, hit_sign, tex, face_shade, nrm, false)
                            })
                        };

                        // Pillar 2: translucent static water volume inside `waterlogged=true` blocks (CPU fallback 1:1 with GPU)!
                        if vis.is_waterlogged {
                            let above_is_w = if clip_y.is_some_and(|cy| iy + 1 > cy) {
                                false
                            } else {
                                let aid = world.get_id(ix, iy + 1, iz);
                                aid != 0 && {
                                    let av = world.palette.vis(aid);
                                    av.is_water || av.is_waterlogged
                                }
                            };
                            let prev_is_w = prev_id != 0 && {
                                let pv = world.palette.vis(prev_id);
                                pv.is_water || pv.is_waterlogged
                            };
                            let wh: f32 = if above_is_w { 1.0 } else { 8.0 / 9.0 };
                            let local_o = [ox - ix as f32, oy - iy as f32, oz - iz as f32];
                            let entry_y = local_o[1] + rd[1] * cur_t.max(0.0);
                            if (!prev_is_w || entry_y > wh + 1e-4)
                                && let Some((wt, wax, wsgn)) = intersect_sub_box(
                                    local_o,
                                    rd,
                                    [0.0, 0.0, 0.0, 1.0, wh, 1.0],
                                    cur_t.max(0.0),
                                    next_t + 1e-4,
                                )
                            {
                                    let solid_ahead = resolved_hit.is_some_and(|(st, _, _, stex, _, _, _)| {
                                        let s_empty = !vis.transparent && (stex[3] as f32 / 255.0) < 0.08;
                                        !s_empty && st <= wt + 1e-4
                                    });
                                    if !solid_ahead {
                                        let hx_w = ox + rd[0] * wt;
                                        let hy_w = oy + rd[1] * wt;
                                        let hz_w = oz + rd[2] * wt;
                                        let fx_w = (hx_w - ix as f32).clamp(0.0, 0.9999);
                                        let fy_w = (hy_w - iy as f32).clamp(0.0, 0.9999);
                                        let fz_w = (hz_w - iz as f32).clamp(0.0, 0.9999);
                                        let (wu, wv, wfsh, wnrm) = match wax {
                                            1 => (
                                                fx_w,
                                                fz_w,
                                                if wsgn < 0 { 0.58 } else { 1.00 },
                                                [0.0, wsgn as f32, 0.0],
                                            ),
                                            0 => (
                                                fz_w,
                                                1.0 - fy_w,
                                                if wsgn < 0 { 0.78 } else { 0.86 },
                                                [wsgn as f32, 0.0, 0.0],
                                            ),
                                            _ => (
                                                fx_w,
                                                1.0 - fy_w,
                                                if wsgn < 0 { 0.72 } else { 0.90 },
                                                [0.0, 0.0, wsgn as f32],
                                            ),
                                        };
                                        let wtex = world.palette.sample_tile(world.palette.water_tile(), wu, wv);
                                        let wbase = [
                                            wtex[0] as f32 / 255.0,
                                            wtex[1] as f32 / 255.0,
                                            wtex[2] as f32 / 255.0,
                                        ];
                                        let mut wcol = if is_vanilla {
                                            let vf = match wax {
                                                1 => if wsgn < 0 { 0.50 } else { 1.00 },
                                                0 => 0.60,
                                                _ => 0.80,
                                            };
                                            [wbase[0] * vf, wbase[1] * vf, wbase[2] * vf]
                                        } else {
                                            let sun_v = if wnrm[0] * sun[0] + wnrm[1] * sun[1] + wnrm[2] * sun[2] > 0.05 {
                                                trace_shadow(
                                                    world,
                                                    hx_w + wnrm[0] * 0.06,
                                                    hy_w + wnrm[1] * 0.06,
                                                    hz_w + wnrm[2] * 0.06,
                                                    sun,
                                                    110.0,
                                                    clip_y,
                                                )
                                            } else {
                                                0.55
                                            };
                                            let sh = wfsh * (0.36 + 0.64 * sun_v) * ambient_scale;
                                            [wbase[0] * sh, wbase[1] * sh, wbase[2] * sh]
                                        };
                                        let total_dw = start_t + wt;
                                        if !is_transparent_bg && total_dw > fog_start {
                                            let ft = ((total_dw - fog_start) / (max_dist - fog_start).max(1.0)).clamp(0.0, 0.88);
                                            wcol = lerp3(wcol, bg_sky, ft * ft);
                                        }
                                        let walpha = 0.58;
                                        let rem_w = 1.0 - acc_alpha;
                                        acc_rgb[0] += wcol[0] * walpha * rem_w;
                                        acc_rgb[1] += wcol[1] * walpha * rem_w;
                                        acc_rgb[2] += wcol[2] * walpha * rem_w;
                                        acc_alpha += walpha * rem_w;
                                    }
                            }
                        }

                        if let Some((hit_t, hit_axis, hit_sign, tex, face_shade, nrm, custom_tint)) = resolved_hit {
                            let hx = ox + rd[0] * hit_t;
                            let hy = oy + rd[1] * hit_t;
                            let hz = oz + rd[2] * hit_t;
                            let fx_u = (hx - ix as f32).clamp(0.0, 0.9999);
                            let fy_u = (hy - iy as f32).clamp(0.0, 0.9999);
                            let fz_u = (hz - iz as f32).clamp(0.0, 0.9999);

                            let mut alpha = (tex[3] as f32) / 255.0;
                            if !vis.transparent {
                                alpha = if alpha < 0.08 { 0.0 } else { 1.0 };
                            } else if vis.is_water {
                                alpha = 0.58;
                            } else if alpha < 0.08 {
                                alpha = 0.0;
                            }

                            if alpha > 0.01 {
                                let tint_c = if custom_tint { 2 } else { camera_tint_code(&vis.base_name) };
                                let base_rgb = apply_camera_tint_cpu(
                                    [tex[0] as f32 / 255.0, tex[1] as f32 / 255.0, tex[2] as f32 / 255.0],
                                    tint_c,
                                    hit_axis,
                                    hit_sign,
                                );
                                let mut col_rgb = if vis.emissive {
                                    let em = if is_vanilla { 1.04 } else { 1.22 };
                                    [base_rgb[0] * em, base_rgb[1] * em, base_rgb[2] * em]
                                } else {
                                    let ao = compute_voxel_ao_cpu(
                                        world,
                                        [ix, iy, iz],
                                        hit_axis,
                                        hit_sign,
                                        [fx_u, fy_u, fz_u],
                                        clip_y,
                                    );
                                    if is_vanilla {
                                        let v_face = match hit_axis {
                                            1 => if hit_sign < 0 { 0.50 } else { 1.00 },
                                            0 => 0.60,
                                            _ => 0.80,
                                        };
                                        let v_ao = 0.56 + 0.44 * ao;
                                        let sky_tint: [f32; 3] = match time_mode {
                                            1 => [0.96, 0.82, 0.72],
                                            2 => [0.58, 0.62, 0.76],
                                            3 => [0.34, 0.39, 0.54],
                                            _ => [1.00, 1.00, 1.00],
                                        };
                                        let pt = gather_point_lights_cpu(
                                            world,
                                            &point_lights,
                                            [hx, hy, hz],
                                            nrm,
                                            time_mode,
                                            clip_y,
                                        );
                                        let l0 = sky_tint[0].max(pt[0] * 0.935);
                                        let l1 = sky_tint[1].max(pt[1] * 0.816);
                                        let l2 = sky_tint[2].max(pt[2] * 0.663);
                                        [
                                            base_rgb[0] * l0 * v_face * v_ao,
                                            base_rgb[1] * l1 * v_face * v_ao,
                                            base_rgb[2] * l2 * v_face * v_ao,
                                        ]
                                    } else {
                                        let ndotl = (nrm[0] * sun[0] + nrm[1] * sun[1] + nrm[2] * sun[2])
                                            .max(0.0);
                                        let sun_vis = if ndotl > 0.05 {
                                            trace_shadow(
                                                world,
                                                hx + nrm[0] * 0.06,
                                                hy + nrm[1] * 0.06,
                                                hz + nrm[2] * 0.06,
                                                sun,
                                                110.0,
                                                clip_y,
                                            )
                                        } else if settings.cinematic || time_mode == 1 {
                                            0.0
                                        } else {
                                            0.55
                                        };
                                        let pt = gather_point_lights_cpu(
                                            world,
                                            &point_lights,
                                            [hx, hy, hz],
                                            nrm,
                                            time_mode,
                                            clip_y,
                                        );
                                        if settings.cinematic || time_mode == 1 {
                                            // Warm directional key sun + cool sky-dome shadow fill + deepened contact AO
                                            let contact_ao = ao.powf(1.22);
                                            let (key_rgb, fill_rgb): ([f32; 3], [f32; 3]) = match time_mode {
                                                1 => ([1.18, 0.94, 0.72], [0.46, 0.54, 0.74]), // golden-hour warm/cool split
                                                2 => ([0.62, 0.66, 0.88], [0.34, 0.40, 0.58]),
                                                3 => ([0.36, 0.44, 0.66], [0.22, 0.27, 0.42]),
                                                _ => ([1.06, 1.02, 0.94], [0.64, 0.72, 0.86]), // crisp cinematic daylight
                                            };
                                            let key_w = (0.28 + 0.72 * ndotl) * sun_vis * face_shade * ambient_scale;
                                            let fill_w = (0.34 + 0.14 * nrm[1].max(0.0)) * face_shade * ambient_scale * contact_ao;
                                            [
                                                base_rgb[0] * (fill_rgb[0] * fill_w + key_rgb[0] * key_w * (0.45 + 0.55 * contact_ao) + pt[0]),
                                                base_rgb[1] * (fill_rgb[1] * fill_w + key_rgb[1] * key_w * (0.45 + 0.55 * contact_ao) + pt[1]),
                                                base_rgb[2] * (fill_rgb[2] * fill_w + key_rgb[2] * key_w * (0.45 + 0.55 * contact_ao) + pt[2]),
                                            ]
                                        } else {
                                            let sh = face_shade * (0.36 + 0.64 * sun_vis) * ambient_scale * ao;
                                            [
                                                base_rgb[0] * (sh + pt[0]),
                                                base_rgb[1] * (sh + pt[1]),
                                                base_rgb[2] * (sh + pt[2]),
                                            ]
                                        }
                                    }
                                };
                                let total_d = start_t + hit_t;
                                if !is_transparent_bg && total_d > fog_start {
                                    let ft = ((total_d - fog_start) / (max_dist - fog_start).max(1.0)).clamp(0.0, 0.88);
                                    col_rgb = lerp3(col_rgb, bg_sky, ft * ft);
                                }
                                let rem = 1.0 - acc_alpha;
                                acc_rgb[0] += col_rgb[0] * alpha * rem;
                                acc_rgb[1] += col_rgb[1] * alpha * rem;
                                acc_rgb[2] += col_rgb[2] * alpha * rem;
                                acc_alpha += alpha * rem;
                            }
                        }
                    }
                    prev_id = id;

                    if tmx < tmy && tmx < tmz {
                        cur_t = tmx;
                        ix += step_x;
                        tmx += tdx;
                        last_axis = 0;
                    } else if tmy < tmz {
                        cur_t = tmy;
                        iy += step_y;
                        tmy += tdy;
                        last_axis = 1;
                    } else {
                        cur_t = tmz;
                        iz += step_z;
                        tmz += tdz;
                        last_axis = 2;
                    }
                }

                if is_transparent_bg {
                    if acc_alpha <= 0.0005 {
                        row.push([0, 0, 0, 0]);
                    } else {
                        let inv_a = 1.0 / acc_alpha.clamp(0.0005, 1.0);
                        row.push([
                            ((acc_rgb[0] * inv_a).clamp(0.0, 1.0) * 255.0) as u8,
                            ((acc_rgb[1] * inv_a).clamp(0.0, 1.0) * 255.0) as u8,
                            ((acc_rgb[2] * inv_a).clamp(0.0, 1.0) * 255.0) as u8,
                            (acc_alpha.clamp(0.0, 1.0) * 255.0) as u8,
                        ]);
                    }
                } else {
                    let rem = (1.0 - acc_alpha).max(0.0);
                    let final_c = [
                        (acc_rgb[0] + bg_sky[0] * rem).clamp(0.0, 1.0),
                        (acc_rgb[1] + bg_sky[1] * rem).clamp(0.0, 1.0),
                        (acc_rgb[2] + bg_sky[2] * rem).clamp(0.0, 1.0),
                    ];
                    row.push([
                        (final_c[0] * 255.0) as u8,
                        (final_c[1] * 255.0) as u8,
                        (final_c[2] * 255.0) as u8,
                        255,
                    ]);
                }
            }
            row
        })
        .collect();

    let mut rgba_out = Vec::with_capacity((w as usize) * (h as usize) * 4);
    for row in rows {
        for px in row {
            rgba_out.extend_from_slice(&px);
        }
    }
    rgba_out
}

/// One-shot 2x2 Micro-Architecture Turnaround Contact Sheet:
/// Q1 (Top-Left)     = Front 3/4 (day)
/// Q2 (Top-Right)    = Back 3/4 (day)
/// Q3 (Bottom-Left)  = Side Warm-Glow 3/4 (sunset or custom time_of_day)
/// Q4 (Bottom-Right) = Interior Cutaway Top-Down (clip_y)
pub fn try_render_turnaround_png(
    world: &World,
    bounds: [i32; 6],
    fov_deg: f32,
    width: u32,
    height: u32,
    time_of_day: &str,
    clip_y_opt: Option<i32>,
) -> Result<(Vec<u8>, serde_json::Value), String> {
    let [x0, y0, z0, x1, y1, z1] = [
        bounds[0].min(bounds[3]),
        bounds[1].min(bounds[4]),
        bounds[2].min(bounds[5]),
        bounds[0].max(bounds[3]),
        bounds[1].max(bounds[4]),
        bounds[2].max(bounds[5]),
    ];
    let pw = (width / 2).clamp(240, 960);
    let ph = (height / 2).clamp(160, 540);
    let cx = (x0 + x1) as f32 * 0.5 + 0.5;
    let cy = (y0 + y1) as f32 * 0.48 + 0.5;
    let cz = (z0 + z1) as f32 * 0.5 + 0.5;
    let span = ((x1 - x0 + 1).max(z1 - z0 + 1).max(y1 - y0 + 1) as f32).max(8.0);
    let dist = span * 1.18;
    let max_d = (dist * 3.5 + 128.0).clamp(256.0, 16000.0);
    let cut_y = clip_y_opt.unwrap_or_else(|| {
        let h_span = (y1 - y0).max(1);
        (y0 + ((h_span * 45) / 100).max(2))
            .min(y1.saturating_sub(1))
            .max(y0 + 1)
    });
    let warm_tod = if time_of_day.eq_ignore_ascii_case("day") || time_of_day.is_empty() {
        "sunset"
    } else {
        time_of_day
    };

    let c1 = [cx + dist * 0.86, cy + dist * 0.50, cz + dist * 0.86];
    let c2 = [cx - dist * 0.86, cy + dist * 0.50, cz - dist * 0.86];
    let c3 = [cx - dist * 0.86, cy + dist * 0.42, cz + dist * 0.86];
    let c4 = [cx + 0.4, cut_y as f32 + span * 1.15, cz + 0.9];
    let l_mid = [cx, cy, cz];
    let l_cut = [cx, (y0 as f32 + 1.5).min(cut_y as f32), cz];

    let p1 = render_camera_png(
        world,
        &CameraView::new(c1, l_mid, fov_deg, [pw, ph], max_d, "day", None),
    );
    let p2 = render_camera_png(
        world,
        &CameraView::new(c2, l_mid, fov_deg, [pw, ph], max_d, "day", None),
    );
    let p3 = render_camera_png(
        world,
        &CameraView::new(c3, l_mid, fov_deg, [pw, ph], max_d, warm_tod, None),
    );
    let p4 = render_camera_png(
        world,
        &CameraView::new(c4, l_cut, fov_deg, [pw, ph], max_d, "day", Some(cut_y)),
    );

    let full_w = pw * 2;
    let full_h = ph * 2;
    let mut canvas: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(full_w, full_h);
    let warm_tag = format!("3 SIDE {}", warm_tod.to_ascii_uppercase());
    let cut_tag = format!("4 CUTAWAY Y<={}", cut_y);
    let panels: [(&Vec<u8>, u32, u32, &str); 4] = [
        (&p1, 0u32, 0u32, "1 FRONT 3/4"),
        (&p2, pw, 0u32, "2 BACK 3/4"),
        (&p3, 0u32, ph, warm_tag.as_str()),
        (&p4, pw, ph, cut_tag.as_str()),
    ];
    for (bytes, ox, oy, tag) in panels {
        if let Ok(im) = crate::io_guard::decode_image_standard(bytes) {
            let mut rgba = im.to_rgba8();
            crate::vision::draw_text_badge(
                &mut rgba,
                [8, 8],
                tag,
                1,
                [254, 240, 138],
                [10, 16, 28],
                0.80,
            );
            for y in 0..ph.min(rgba.height()) {
                for x in 0..pw.min(rgba.width()) {
                    canvas.put_pixel(ox + x, oy + y, *rgba.get_pixel(x, y));
                }
            }
        }
    }
    // Crisp 2px slate divider crosshair between the 4 panels
    let border = Rgba([22u8, 30, 44, 255]);
    for y in 0..full_h {
        canvas.put_pixel(pw.saturating_sub(1), y, border);
        canvas.put_pixel(pw.min(full_w - 1), y, border);
    }
    for x in 0..full_w {
        canvas.put_pixel(x, ph.saturating_sub(1), border);
        canvas.put_pixel(x, ph.min(full_h - 1), border);
    }

    let png = encode_rgba_image_png(&canvas, "render_turnaround_png")?;
    let meta = serde_json::json!({
        "preset": "turnaround",
        "bounds": [x0, y0, z0, x1, y1, z1],
        "clip_y": cut_y,
        "resolution": [full_w, full_h],
        "quadrants": {
            "top_left": "Front 3/4 (day)",
            "top_right": "Back 3/4 (day)",
            "bottom_left": format!("Side 3/4 ({})", warm_tod),
            "bottom_right": format!("Interior Cutaway Top-Down (Y <= {})", cut_y)
        }
    });
    Ok((png, meta))
}

pub fn render_turnaround_png(
    world: &World,
    bounds: [i32; 6],
    fov_deg: f32,
    width: u32,
    height: u32,
    time_of_day: &str,
    clip_y_opt: Option<i32>,
) -> (Vec<u8>, serde_json::Value) {
    match try_render_turnaround_png(
        world,
        bounds,
        fov_deg,
        width,
        height,
        time_of_day,
        clip_y_opt,
    ) {
        Ok(res) => res,
        Err(err) => {
            eprintln!("[Ouranix] {err}");
            (
                Vec::new(),
                serde_json::json!({ "preset": "turnaround", "error": err }),
            )
        }
    }
}

/// One-shot 2x2 Multi-Scale Large-Building Verification Board (`preset="multiscale"`, v1.0.9!):
/// Eliminates the far-silhouette-hides-flat-wall blind spot by rendering 4 synchronized scales:
///   TL = [1] MACRO SILHOUETTE (far 3/4 skyline & figure-ground)
///   TR = [2] FIFTH FACADE TOP (steep aerial roof valleys, courtyards & urban fabric)
///   BL = [3] MESO ELEVATION   (mid-distance Base-Shaft-Crown rhythm & 4..8 block relief)
///   BR = [4] MICRO EYE 1.62M  (street-level human scale anchor & slope grounding close-up)
pub fn try_render_multiscale_png(
    world: &World,
    bounds: [i32; 6],
    fov_deg: f32,
    width: u32,
    height: u32,
    time_of_day: &str,
    quality: &str,
) -> Result<(Vec<u8>, serde_json::Value), String> {
    let [x0, y0, z0, x1, y1, z1] = [
        bounds[0].min(bounds[3]),
        bounds[1].min(bounds[4]),
        bounds[2].min(bounds[5]),
        bounds[0].max(bounds[3]),
        bounds[1].max(bounds[4]),
        bounds[2].max(bounds[5]),
    ];
    let pw = (width / 2).clamp(240, 960);
    let ph = (height / 2).clamp(160, 540);
    let w_span = (x1 - x0 + 1).max(8) as f32;
    let h_span = (y1 - y0 + 1).max(6) as f32;
    let d_span = (z1 - z0 + 1).max(8) as f32;
    let span = w_span.max(d_span).max(h_span);

    let cx = (x0 + x1) as f32 * 0.5 + 0.5;
    let cy = y0 as f32 + h_span * 0.44;
    let cz = (z0 + z1) as f32 * 0.5 + 0.5;

    let macro_dist = (span * 1.38).clamp(36.0, 520.0);
    let meso_dist = (span * 0.68).clamp(20.0, 180.0);
    let micro_dist = (d_span * 0.5 + 14.0).clamp(14.0, 48.0);
    let max_d = (macro_dist * 3.5 + 160.0).clamp(320.0, 16000.0);

    // Panel 1: Macro 3/4 Silhouette (warm golden light or requested time_of_day)
    let c_macro = [
        cx + macro_dist * 0.84,
        cy + macro_dist * 0.44,
        cz + macro_dist * 0.88,
    ];
    let l_macro = [cx, cy, cz];

    // Panel 2: Fifth Facade High Bird's-Eye (daylight clarity)
    let c_top = [cx + span * 0.24, y1 as f32 + span * 1.12, cz + span * 0.48];
    let l_top = [cx, y0 as f32 + h_span * 0.35, cz];

    // Panel 3: Meso Elevation (mid-distance South-East 3/4 to read Base-Shaft-Crown & relief shadows)
    let c_meso = [
        cx + meso_dist * 0.42,
        y0 as f32 + h_span * 0.46,
        cz + meso_dist * 0.96,
    ];
    let l_meso = [cx, y0 as f32 + h_span * 0.48, cz];

    // Panel 4: Micro Street-Level 1.62m Eye-Height facing front portal / slope grounding!
    let micro_cam_x = cx + (w_span * 0.12).min(8.0);
    let micro_cam_z = z1 as f32 + (micro_dist - d_span * 0.5).clamp(10.0, 22.0);
    let ground_front = world.surface_y(
        micro_cam_x.round() as i32,
        micro_cam_z.round() as i32,
        Some(y1),
    );
    let eye_y = if ground_front > world.min_y_limit {
        (ground_front as f32 + 2.62).max(y0 as f32 + 2.62)
    } else {
        y0 as f32 + 2.62
    };
    let c_micro = [micro_cam_x, eye_y, micro_cam_z];
    let l_micro = [cx, (eye_y + (h_span * 0.20).min(10.0)), z1 as f32 - 2.0];

    let settings = if quality.eq_ignore_ascii_case("vanilla") {
        crate::gpu::RenderSettings::vanilla()
    } else if quality.eq_ignore_ascii_case("cinematic") {
        crate::gpu::RenderSettings::cinematic()
    } else {
        crate::gpu::RenderSettings::default()
    };
    let hero_tod = if time_of_day.is_empty() || time_of_day.eq_ignore_ascii_case("day") {
        "sunset"
    } else {
        time_of_day
    };

    let p1 = render_camera_png_ex(
        world,
        &CameraView::new(c_macro, l_macro, fov_deg, [pw, ph], max_d, hero_tod, None),
        &settings,
        None,
    );
    let p2 = render_camera_png_ex(
        world,
        &CameraView::new(c_top, l_top, 46.0, [pw, ph], max_d, "day", None),
        &settings,
        None,
    );
    let p3 = render_camera_png_ex(
        world,
        &CameraView::new(c_meso, l_meso, 44.0, [pw, ph], max_d, "day", None),
        &settings,
        None,
    );
    let p4 = render_camera_png_ex(
        world,
        &CameraView::new(c_micro, l_micro, 52.0, [pw, ph], max_d, hero_tod, None),
        &settings,
        None,
    );

    let full_w = pw * 2;
    let full_h = ph * 2;
    let mut canvas: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(full_w, full_h);
    let t1 = format!("1 MACRO SILHOUETTE ({}B)", macro_dist.round() as i32);
    let t2 = "2 FIFTH FACADE TOP".to_string();
    let t3 = format!("3 MESO ELEVATION ({}B)", meso_dist.round() as i32);
    let t4 = "4 MICRO EYE 1.62M".to_string();
    let panels: [(&Vec<u8>, u32, u32, &str); 4] = [
        (&p1, 0u32, 0u32, t1.as_str()),
        (&p2, pw, 0u32, t2.as_str()),
        (&p3, 0u32, ph, t3.as_str()),
        (&p4, pw, ph, t4.as_str()),
    ];
    for (bytes, ox, oy, tag) in panels {
        if let Ok(im) = crate::io_guard::decode_image_standard(bytes) {
            let mut rgba = im.to_rgba8();
            crate::vision::draw_text_badge(
                &mut rgba,
                [8, 8],
                tag,
                1,
                [167, 243, 208],
                [10, 16, 28],
                0.82,
            );
            for y in 0..ph.min(rgba.height()) {
                for x in 0..pw.min(rgba.width()) {
                    canvas.put_pixel(ox + x, oy + y, *rgba.get_pixel(x, y));
                }
            }
        }
    }
    let border = Rgba([22u8, 30, 44, 255]);
    for y in 0..full_h {
        canvas.put_pixel(pw.saturating_sub(1), y, border);
        canvas.put_pixel(pw.min(full_w - 1), y, border);
    }
    for x in 0..full_w {
        canvas.put_pixel(x, ph.saturating_sub(1), border);
        canvas.put_pixel(x, ph.min(full_h - 1), border);
    }

    let png = encode_rgba_image_png(&canvas, "render_multiscale_png")?;
    let meta = serde_json::json!({
        "preset": "multiscale",
        "quality": quality,
        "bounds": [x0, y0, z0, x1, y1, z1],
        "resolution": [full_w, full_h],
        "scales": {
            "top_left": { "label": "Macro Silhouette", "cam": c_macro, "look_at": l_macro, "dist": macro_dist.round() },
            "top_right": { "label": "Fifth Facade Top", "cam": c_top, "look_at": l_top },
            "bottom_left": { "label": "Meso Elevation", "cam": c_meso, "look_at": l_meso, "dist": meso_dist.round() },
            "bottom_right": { "label": "Micro Eye 1.62m", "cam": c_micro, "look_at": l_micro }
        }
    });
    Ok((png, meta))
}

pub fn render_multiscale_png(
    world: &World,
    bounds: [i32; 6],
    fov_deg: f32,
    width: u32,
    height: u32,
    time_of_day: &str,
    quality: &str,
) -> (Vec<u8>, serde_json::Value) {
    match try_render_multiscale_png(world, bounds, fov_deg, width, height, time_of_day, quality) {
        Ok(res) => res,
        Err(err) => {
            eprintln!("[Ouranix] {err}");
            (
                Vec::new(),
                serde_json::json!({ "preset": "multiscale", "error": err }),
            )
        }
    }
}

/// One-shot 2x2 High-Detail Close-Up Inspection Sheet (tight FOV 38 deg) targeting 4 micro-architecture zones:
///   TL = Front Entrance & Base | TR = Roofline, Eaves & Gable
///   BL = Corner Relief & Side Trim | BR = Back Facade & Yard Transition
pub fn try_render_closeups_png(
    world: &World,
    bounds: [i32; 6],
    width: u32,
    height: u32,
    time_of_day: &str,
    overlay_axes: bool,
    overlay_grid: bool,
) -> Result<(Vec<u8>, serde_json::Value), String> {
    let pw = (width / 2).clamp(240, 960);
    let ph = (height / 2).clamp(160, 540);
    let [x0, y0, z0, x1, y1, z1] = [
        bounds[0].min(bounds[3]),
        bounds[1].min(bounds[4]),
        bounds[2].min(bounds[5]),
        bounds[0].max(bounds[3]),
        bounds[1].max(bounds[4]),
        bounds[2].max(bounds[5]),
    ];
    let cx = (x0 + x1) as f32 * 0.5 + 0.5;
    let cz = (z0 + z1) as f32 * 0.5 + 0.5;
    let sx = (x1 - x0 + 1).max(4) as f32;
    let sy = (y1 - y0 + 1).max(4) as f32;
    let sz = (z1 - z0 + 1).max(4) as f32;
    let h_span = sx.max(sz);
    let d_close = (h_span * 0.72 + sy * 0.25).max(7.0);
    let max_d = (d_close * 4.0 + 96.0).clamp(256.0, 16000.0);
    let tight_fov = 38.0f32;

    let y_low = y0 as f32 + (sy * 0.24).max(1.2);
    let y_mid = y0 as f32 + sy * 0.50;
    let y_hi = y0 as f32 + (sy * 0.78).min(sy - 0.5);

    // 4 tight micro-detail cameras around the structure
    let shots: [([f32; 3], [f32; 3], &str, &str); 4] = [
        // 1. Front Entrance & Foundation Base (+Z front looking slightly down at doorway & steps)
        (
            [
                cx + sx * 0.16,
                y_low + d_close * 0.22,
                z1 as f32 + d_close * 0.85,
            ],
            [cx, y_low, cz + sz * 0.25],
            "1 ENTRANCE & BASE",
            "Front Entrance & Foundation Close-Up",
        ),
        // 2. Roofline, Eaves, Gable & Chimney (+X/+Z upper oblique)
        (
            [
                x1 as f32 + d_close * 0.62,
                y_hi + d_close * 0.30,
                z1 as f32 + d_close * 0.62,
            ],
            [cx, y_hi, cz],
            "2 ROOFLINE & EAVES",
            "Roofline, Overhang & Chimney Close-Up",
        ),
        // 3. Corner Relief, Shutters & Side Facade (-X/+Z grazing angle)
        (
            [
                x0 as f32 - d_close * 0.70,
                y_mid + d_close * 0.16,
                z1 as f32 + d_close * 0.52,
            ],
            [cx - sx * 0.15, y_mid, cz],
            "3 CORNER RELIEF",
            "Corner Wall Relief & Side Trim Close-Up",
        ),
        // 4. Back Facade & Yard Edge (-X/-Z rear)
        (
            [
                x0 as f32 - d_close * 0.55,
                y_mid + d_close * 0.28,
                z0 as f32 - d_close * 0.78,
            ],
            [cx, y_mid, cz - sz * 0.15],
            "4 BACK & YARD",
            "Back Facade & Perimeter Yard Close-Up",
        ),
    ];

    let full_w = pw * 2;
    let full_h = ph * 2;
    let mut canvas: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(full_w, full_h);
    let offsets = [(0u32, 0u32), (pw, 0u32), (0u32, ph), (pw, ph)];

    for (idx, ((cam, look, tag, _), &(ox, oy))) in shots.iter().zip(offsets.iter()).enumerate() {
        let png = render_camera_png(
            world,
            &CameraView::new(*cam, *look, tight_fov, [pw, ph], max_d, time_of_day, None),
        );
        if let Ok(im) = crate::io_guard::decode_image_standard(&png) {
            let mut rgba = im.to_rgba8();
            if overlay_grid {
                crate::vision::overlay_a1_c3_grid(&mut rgba, false);
            }
            if overlay_axes {
                let b_arg = if idx == 0 {
                    Some([x0, y0, z0, x1, y1, z1])
                } else {
                    None
                };
                crate::vision::overlay_camera_axes_hud(&mut rgba, *cam, *look, b_arg, None);
            }
            crate::vision::draw_text_badge(
                &mut rgba,
                [8, 8],
                tag,
                1,
                [254, 240, 138],
                [10, 16, 28],
                0.82,
            );
            for y in 0..ph.min(rgba.height()) {
                for x in 0..pw.min(rgba.width()) {
                    canvas.put_pixel(ox + x, oy + y, *rgba.get_pixel(x, y));
                }
            }
        }
    }

    let border = Rgba([22u8, 30, 44, 255]);
    for y in 0..full_h {
        canvas.put_pixel(pw.saturating_sub(1), y, border);
        canvas.put_pixel(pw.min(full_w - 1), y, border);
    }
    for x in 0..full_w {
        canvas.put_pixel(x, ph.saturating_sub(1), border);
        canvas.put_pixel(x, ph.min(full_h - 1), border);
    }

    let png = encode_rgba_image_png(&canvas, "render_closeups_png")?;
    let meta = serde_json::json!({
        "preset": "closeups",
        "bounds": [x0, y0, z0, x1, y1, z1],
        "resolution": [full_w, full_h],
        "quadrants": {
            "top_left": shots[0].3,
            "top_right": shots[1].3,
            "bottom_left": shots[2].3,
            "bottom_right": shots[3].3
        }
    });
    Ok((png, meta))
}

pub fn render_closeups_png(
    world: &World,
    bounds: [i32; 6],
    width: u32,
    height: u32,
    time_of_day: &str,
    overlay_axes: bool,
    overlay_grid: bool,
) -> (Vec<u8>, serde_json::Value) {
    match try_render_closeups_png(
        world,
        bounds,
        width,
        height,
        time_of_day,
        overlay_axes,
        overlay_grid,
    ) {
        Ok(res) => res,
        Err(err) => {
            eprintln!("[Ouranix] {err}");
            (
                Vec::new(),
                serde_json::json!({ "preset": "closeups", "error": err }),
            )
        }
    }
}

/// Compute exact `(cam, look_at, fov_or_neg_ortho_half_h, max_dist)` for a named architectural view
/// (`front`, `back`, `left`, `right`, `front_left`, `front_right`, `back_left`, `back_right`, `top`)
/// oriented cleanly relative to `front_axis` (`"+z"`, `"+x"`, `"-z"`, `"-x"`).
pub fn camera_for_named_view(
    bounds: [i32; 6],
    view: &str,
    front_axis: &str,
    is_ortho: bool,
    fov_deg: f32,
    aspect: f32,
) -> ([f32; 3], [f32; 3], f32, f32) {
    let [x0, y0, z0, x1, y1, z1] = [
        bounds[0].min(bounds[3]),
        bounds[1].min(bounds[4]),
        bounds[2].min(bounds[5]),
        bounds[0].max(bounds[3]),
        bounds[1].max(bounds[4]),
        bounds[2].max(bounds[5]),
    ];
    let cx = (x0 + x1) as f32 * 0.5 + 0.5;
    let cy = (y0 + y1) as f32 * 0.5 + 0.5;
    let cz = (z0 + z1) as f32 * 0.5 + 0.5;
    let sx = (x1 - x0 + 1).max(4) as f32;
    let sy = (y1 - y0 + 1).max(4) as f32;
    let sz = (z1 - z0 + 1).max(4) as f32;

    // Outward horizontal unit vectors (front_out, right_out) when standing in front looking at the building
    let (fx, fz, rx, rz) = match front_axis.trim().to_ascii_lowercase().as_str() {
        "+x" | "x" | "east" => (1.0f32, 0.0f32, 0.0f32, -1.0f32),
        "-z" | "north" => (0.0, -1.0, -1.0, 0.0),
        "-x" | "west" => (-1.0, 0.0, 0.0, 1.0),
        _ => (0.0, 1.0, 1.0, 0.0), // "+z" / South default
    };

    let v = view.trim().to_ascii_lowercase();
    // Ground-anchored human eye-level hero perspectives (natural street/garden camera looking slightly upward)
    if !is_ortho
        && matches!(
            v.as_str(),
            "eye_level"
                | "street_level"
                | "pedestrian"
                | "hero_low"
                | "eye_level_left"
                | "hero_low_left"
        )
    {
        let side_sign = if v.ends_with("_left") {
            -1.0f32
        } else {
            1.0f32
        };
        let hx = fx * 0.84 + rx * (0.54 * side_sign);
        let hz = fz * 0.84 + rz * (0.54 * side_sign);
        let hl = hx.hypot(hz).max(1e-5);
        let (ux, uz) = (hx / hl, hz / hl);
        let horiz_span = sx.max(sz);
        let half_rad = (fov_deg.clamp(24.0, 90.0).to_radians() * 0.5)
            .tan()
            .max(0.18);
        let dist = ((horiz_span.max(sy * 0.95) * 0.64) / half_rad).max(horiz_span * 0.95 + 6.0);
        let cam_y = y0 as f32 + (sy * 0.14).clamp(1.8, 4.5);
        let look_y = y0 as f32 + (sy * 0.44).max(3.5);
        let cam = [cx + ux * dist, cam_y, cz + uz * dist];
        let look = [cx, look_y, cz];
        let max_d = (dist + sx.max(sy).max(sz) * 2.5 + 96.0).clamp(256.0, 16000.0);
        return (cam, look, fov_deg.clamp(24.0, 90.0), max_d);
    }

    let (dx, dy, dz) = match v.as_str() {
        "back" => (-fx, 0.0, -fz),
        "right" | "side" => (rx, 0.0, rz),
        "left" => (-rx, 0.0, -rz),
        "front_right" | "3/4" | "front_34" => (fx * 0.78 + rx * 0.62, 0.30, fz * 0.78 + rz * 0.62),
        "front_left" => (fx * 0.78 - rx * 0.62, 0.30, fz * 0.78 - rz * 0.62),
        "back_right" => (-fx * 0.78 + rx * 0.62, 0.30, -fz * 0.78 + rz * 0.62),
        "back_left" => (-fx * 0.78 - rx * 0.62, 0.30, -fz * 0.78 - rz * 0.62),
        "top" | "plan" => (0.01, 1.0, 0.02),
        _ => (fx, 0.0, fz), // "front"
    };
    let dl = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-5);
    let (ux, uy, uz) = (dx / dl, dy / dl, dz / dl);

    // Project bounding box extents onto camera right/up to frame tightly (~82% fill!)
    let span_max = sx.max(sy).max(sz);
    let dist = if is_ortho {
        span_max * 2.2 + 24.0
    } else {
        let half_rad = (fov_deg.clamp(18.0, 90.0).to_radians() * 0.5)
            .tan()
            .max(0.15);
        ((span_max * 0.68) / half_rad).max(span_max * 1.15)
    };
    let cam = [cx + ux * dist, cy + uy * dist, cz + uz * dist];
    let look = [cx, cy, cz];
    let max_d = (dist + span_max * 2.5 + 96.0).clamp(256.0, 16000.0);

    let fov_param = if is_ortho {
        let horiz_span =
            (sx * rx.abs().max(fx.abs()) + sz * rz.abs().max(fz.abs())).min(sx.hypot(sz));
        let eff_w = if v == "front" || v == "back" {
            if fx.abs() > 0.5 { sz } else { sx }
        } else if v == "left" || v == "right" || v == "side" {
            if fx.abs() > 0.5 { sx } else { sz }
        } else if v == "top" || v == "plan" {
            sx.max(sz)
        } else {
            horiz_span * 0.92
        };
        let eff_h = if v == "top" || v == "plan" {
            sx.max(sz)
        } else {
            sy * 1.05 + (uy.abs() * span_max * 0.45)
        };
        let oh = (eff_h * 0.62)
            .max((eff_w * 0.62) / aspect.max(0.5))
            .max(3.0);
        -oh
    } else {
        fov_deg
    };
    (cam, look, fov_param, max_d)
}

pub struct OrthoElevationOpts<'a> {
    pub front_axis: &'a str,
    pub width: u32,
    pub height: u32,
    pub time_of_day: &'a str,
    pub overlay_grid: bool,
    pub overlay_axes: bool,
}

/// One-shot 2x2 True Orthographic Architectural Elevations Sheet (ZERO perspective distortion!):
///   TL = Front Ortho | TR = Right Ortho
///   BL = Back Ortho  | BR = Left Ortho (or Top Plan when `include_top=true`)
pub fn try_render_ortho_elevations_png(
    world: &World,
    bounds: [i32; 6],
    opts: &OrthoElevationOpts<'_>,
) -> Result<(Vec<u8>, serde_json::Value), String> {
    let OrthoElevationOpts {
        front_axis,
        width,
        height,
        time_of_day,
        overlay_grid,
        overlay_axes,
    } = *opts;
    let pw = (width / 2).clamp(240, 960);
    let ph = (height / 2).clamp(160, 540);
    let aspect = pw as f32 / ph as f32;
    let [x0, y0, z0, x1, y1, z1] = [
        bounds[0].min(bounds[3]),
        bounds[1].min(bounds[4]),
        bounds[2].min(bounds[5]),
        bounds[0].max(bounds[3]),
        bounds[1].max(bounds[4]),
        bounds[2].max(bounds[5]),
    ];
    let norm_b = [x0, y0, z0, x1, y1, z1];
    let specs: [(&str, &str, u32, u32); 4] = [
        ("front", "1 FRONT ORTHO", 0, 0),
        ("right", "2 RIGHT ORTHO", pw, 0),
        ("back", "3 BACK ORTHO", 0, ph),
        ("left", "4 LEFT ORTHO", pw, ph),
    ];

    let full_w = pw * 2;
    let full_h = ph * 2;
    let mut canvas: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(full_w, full_h);
    for (idx, &(vname, tag, ox, oy)) in specs.iter().enumerate() {
        let (cam, look, neg_oh, max_d) =
            camera_for_named_view(norm_b, vname, front_axis, true, 45.0, aspect);
        let png = render_camera_png(
            world,
            &CameraView::new(cam, look, neg_oh, [pw, ph], max_d, time_of_day, None),
        );
        if let Ok(im) = crate::io_guard::decode_image_standard(&png) {
            let mut rgba = im.to_rgba8();
            if overlay_grid {
                crate::vision::overlay_a1_c3_grid(&mut rgba, true);
            }
            if overlay_axes {
                let b_arg = if idx == 0 { Some(norm_b) } else { None };
                crate::vision::overlay_camera_axes_hud(&mut rgba, cam, look, b_arg, None);
            }
            crate::vision::draw_text_badge(
                &mut rgba,
                [8, 8],
                tag,
                1,
                [125, 245, 255],
                [10, 16, 28],
                0.84,
            );
            for y in 0..ph.min(rgba.height()) {
                for x in 0..pw.min(rgba.width()) {
                    canvas.put_pixel(ox + x, oy + y, *rgba.get_pixel(x, y));
                }
            }
        }
    }

    let border = Rgba([22u8, 30, 44, 255]);
    for y in 0..full_h {
        canvas.put_pixel(pw.saturating_sub(1), y, border);
        canvas.put_pixel(pw.min(full_w - 1), y, border);
    }
    for x in 0..full_w {
        canvas.put_pixel(x, ph.saturating_sub(1), border);
        canvas.put_pixel(x, ph.min(full_h - 1), border);
    }

    let png = encode_rgba_image_png(&canvas, "render_ortho_elevations_png")?;
    let meta = serde_json::json!({
        "preset": "ortho_elevations",
        "projection": "ortho",
        "front_axis": front_axis,
        "bounds": norm_b,
        "dimensions_whd": [x1 - x0 + 1, y1 - y0 + 1, z1 - z0 + 1],
        "resolution": [full_w, full_h],
        "quadrants": {
            "top_left": "Front Elevation (True Ortho)",
            "top_right": "Right Elevation (True Ortho)",
            "bottom_left": "Back Elevation (True Ortho)",
            "bottom_right": "Left Elevation (True Ortho)"
        }
    });
    Ok((png, meta))
}

pub fn render_ortho_elevations_png(
    world: &World,
    bounds: [i32; 6],
    opts: &OrthoElevationOpts<'_>,
) -> (Vec<u8>, serde_json::Value) {
    match try_render_ortho_elevations_png(world, bounds, opts) {
        Ok(res) => res,
        Err(err) => {
            eprintln!("[Ouranix] {err}");
            (
                Vec::new(),
                serde_json::json!({ "preset": "ortho_elevations", "error": err }),
            )
        }
    }
}

#[inline]
fn rotate_vec3_quat(v: [f32; 3], q: [f32; 4]) -> [f32; 3] {
    let [qx, qy, qz, qw] = q;
    let tx = 2.0 * (qy * v[2] - qz * v[1]);
    let ty = 2.0 * (qz * v[0] - qx * v[2]);
    let tz = 2.0 * (qx * v[1] - qy * v[0]);
    [
        v[0] + qw * tx + (qy * tz - qz * ty),
        v[1] + qw * ty + (qz * tx - qx * tz),
        v[2] + qw * tz + (qx * ty - qy * tx),
    ]
}

fn parse_mc_color_rgb(name: &str) -> [u8; 3] {
    let s = name.trim().to_lowercase();
    if let Some(hex) = s.strip_prefix('#')
        && hex.len() == 6
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&hex[0..2], 16),
            u8::from_str_radix(&hex[2..4], 16),
            u8::from_str_radix(&hex[4..6], 16),
        )
    {
        return [r, g, b];
    }
    match s.as_str() {
        "gold" => [255, 198, 66],
        "yellow" => [255, 255, 92],
        "aqua" | "cyan" => [72, 232, 245],
        "dark_aqua" => [24, 175, 185],
        "green" => [88, 242, 118],
        "dark_green" => [30, 170, 56],
        "red" => [255, 92, 92],
        "dark_red" => [186, 36, 36],
        "light_purple" | "pink" => [244, 114, 244],
        "dark_purple" | "purple" => [176, 86, 235],
        "blue" => [96, 156, 255],
        "gray" => [180, 188, 200],
        "dark_gray" => [110, 118, 130],
        "black" => [28, 32, 40],
        _ => [246, 249, 255],
    }
}

#[inline]
fn blend_px(img: &mut ImageBuffer<Rgba<u8>, Vec<u8>>, x: i32, y: i32, rgb: [u8; 3], a: f32) {
    if x < 0 || y < 0 || x >= img.width() as i32 || y >= img.height() as i32 {
        return;
    }
    let p = img.get_pixel_mut(x as u32, y as u32);
    let inv = 1.0 - a;
    p[0] = ((rgb[0] as f32) * a + (p[0] as f32) * inv).clamp(0.0, 255.0) as u8;
    p[1] = ((rgb[1] as f32) * a + (p[1] as f32) * inv).clamp(0.0, 255.0) as u8;
    p[2] = ((rgb[2] as f32) * a + (p[2] as f32) * inv).clamp(0.0, 255.0) as u8;
    p[3] = 255;
}

fn raster_tri(
    img: &mut ImageBuffer<Rgba<u8>, Vec<u8>>,
    p0: [f32; 2],
    p1: [f32; 2],
    p2: [f32; 2],
    rgb: [u8; 3],
    alpha: f32,
) {
    let min_x = p0[0].min(p1[0]).min(p2[0]).floor().max(0.0) as i32;
    let max_x = p0[0]
        .max(p1[0])
        .max(p2[0])
        .ceil()
        .min(img.width() as f32 - 1.0) as i32;
    let min_y = p0[1].min(p1[1]).min(p2[1]).floor().max(0.0) as i32;
    let max_y = p0[1]
        .max(p1[1])
        .max(p2[1])
        .ceil()
        .min(img.height() as f32 - 1.0) as i32;
    let area = (p1[0] - p0[0]) * (p2[1] - p0[1]) - (p2[0] - p0[0]) * (p1[1] - p0[1]);
    if area.abs() < 0.25 {
        return;
    }
    let inv_area = 1.0 / area;
    for y in min_y..=max_y {
        let py = y as f32 + 0.5;
        for x in min_x..=max_x {
            let px = x as f32 + 0.5;
            let w0 = ((p1[0] - px) * (p2[1] - py) - (p2[0] - px) * (p1[1] - py)) * inv_area;
            let w1 = ((p2[0] - px) * (p0[1] - py) - (p0[0] - px) * (p2[1] - py)) * inv_area;
            let w2 = 1.0 - w0 - w1;
            if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                blend_px(img, x, y, rgb, alpha);
            }
        }
    }
}

/// Minimal crisp 5x7 pixel bitmap glyphs for legible ASCII `text_display` rendering in offline GPU/CPU captures!
fn glyph_5x7(c: char) -> [u8; 7] {
    match c.to_ascii_uppercase() {
        'A' => [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'B' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
        ],
        'C' => [
            0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
        ],
        'D' => [
            0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100,
        ],
        'E' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
        ],
        'F' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'G' => [
            0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110,
        ],
        'H' => [
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'I' => [
            0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        'J' => [
            0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100,
        ],
        'K' => [
            0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
        ],
        'L' => [
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
        ],
        'M' => [
            0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001,
        ],
        'N' => [
            0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
        ],
        'O' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'P' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'Q' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101,
        ],
        'R' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
        'S' => [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        'T' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'U' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'V' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
        ],
        'W' => [
            0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001,
        ],
        'X' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
        ],
        'Y' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'Z' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
        ],
        '0' => [
            0b01110, 0b10011, 0b10101, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        '1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        '2' => [
            0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111,
        ],
        '3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        '4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        '5' => [
            0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
        ],
        '6' => [
            0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        '7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        '8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        '9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110,
        ],
        '-' => [
            0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000,
        ],
        '_' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111,
        ],
        '=' => [
            0b00000, 0b00000, 0b11111, 0b00000, 0b11111, 0b00000, 0b00000,
        ],
        '+' => [
            0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000,
        ],
        '.' | '·' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100,
        ],
        ',' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100, 0b01000,
        ],
        ':' => [
            0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000,
        ],
        '/' => [
            0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000,
        ],
        '|' => [
            0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        '(' => [
            0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010,
        ],
        ')' => [
            0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000,
        ],
        '[' => [
            0b01110, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b01110,
        ],
        ']' => [
            0b01110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00010, 0b01110,
        ],
        '#' => [
            0b01010, 0b11111, 0b01010, 0b01010, 0b11111, 0b01010, 0b00000,
        ],
        '!' => [
            0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100,
        ],
        '?' => [
            0b01110, 0b10001, 0b00010, 0b00100, 0b00100, 0b00000, 0b00100,
        ],
        ' ' => [0; 7],
        _ => [
            0b01110, 0b10101, 0b11111, 0b00100, 0b11111, 0b00100, 0b01110,
        ],
    }
}

/// Fast opaque voxel line-of-sight check so Display Entities behind solid buildings stay naturally occluded!
fn is_occluded_by_world(world: &World, cam: [f32; 3], target: [f32; 3]) -> bool {
    let dx = target[0] - cam[0];
    let dy = target[1] - cam[1];
    let dz = target[2] - cam[2];
    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
    if dist < 1.2 {
        return false;
    }
    let steps = (dist * 1.4).ceil().min(280.0) as i32;
    let inv = 1.0 / (steps.max(1) as f32);
    let max_t = (1.0 - 0.85 / dist).clamp(0.0, 0.98);
    for i in 1..steps {
        let t = i as f32 * inv;
        if t >= max_t {
            break;
        }
        let px = (cam[0] + dx * t).floor() as i32;
        let py = (cam[1] + dy * t).floor() as i32;
        let pz = (cam[2] + dz * t).floor() as i32;
        let id = world.get_id(px, py, pz);
        if id != 0 {
            let vis = world.palette.vis(id);
            if !vis.transparent && vis.is_full_cube {
                return true;
            }
        }
    }
    false
}

/// Composite 3D-projected MC 1.21.11 Display Entities (`block_display`, `text_display`, `item_display`)
/// over either GPU or CPU raycast PNG captures with true block RGB lookup, voxel occlusion & crisp 5x7 glyphs!
fn composite_display_entities_overlay(
    png_bytes: Vec<u8>,
    world: &World,
    view: &CameraView<'_>,
) -> Vec<u8> {
    let CameraView {
        cam,
        look_at,
        fov_deg,
        width: w,
        height: h,
        max_dist,
        ..
    } = *view;
    let mut img = match crate::io_guard::decode_image_standard(&png_bytes) {
        Ok(im) => im.to_rgba8(),
        Err(_) => return png_bytes,
    };

    let fx = look_at[0] - cam[0];
    let fy = look_at[1] - cam[1];
    let fz = look_at[2] - cam[2];
    let fl = (fx * fx + fy * fy + fz * fz).sqrt().max(1e-5);
    let fwd = [fx / fl, fy / fl, fz / fl];
    let up_ref = if fwd[1].abs() > 0.98 {
        [0.0, 0.0, -1.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let rx = fwd[1] * up_ref[2] - fwd[2] * up_ref[1];
    let ry = fwd[2] * up_ref[0] - fwd[0] * up_ref[2];
    let rz = fwd[0] * up_ref[1] - fwd[1] * up_ref[0];
    let rl = (rx * rx + ry * ry + rz * rz).sqrt().max(1e-5);
    let right = [rx / rl, ry / rl, rz / rl];
    let up = [
        right[1] * fwd[2] - right[2] * fwd[1],
        right[2] * fwd[0] - right[0] * fwd[2],
        right[0] * fwd[1] - right[1] * fwd[0],
    ];

    let wf = w as f32;
    let hf = h as f32;
    let half_h = (fov_deg.to_radians() * 0.5).tan();
    let half_w = half_h * (wf / hf);

    let project = |p: [f32; 3]| -> Option<([f32; 2], f32)> {
        let vx = p[0] - cam[0];
        let vy = p[1] - cam[1];
        let vz = p[2] - cam[2];
        let depth = vx * fwd[0] + vy * fwd[1] + vz * fwd[2];
        if depth <= 0.15 || depth > max_dist {
            return None;
        }
        let cx = vx * right[0] + vy * right[1] + vz * right[2];
        let cy = vx * up[0] + vy * up[1] + vz * up[2];
        let ndc_x = cx / (depth * half_w);
        let ndc_y = cy / (depth * half_h);
        let sx = (ndc_x * 0.5 + 0.5) * wf;
        let sy = (0.5 - ndc_y * 0.5) * hf;
        Some(([sx, sy], depth))
    };

    // Sort back-to-front by camera depth
    let mut order: Vec<(usize, f32)> = world
        .display_entities
        .iter()
        .enumerate()
        .filter_map(|(idx, de)| {
            let cx = de.pos[0] as f32 + de.translation[0];
            let cy = de.pos[1] as f32 + de.translation[1];
            let cz = de.pos[2] as f32 + de.translation[2];
            let d = (cx - cam[0]) * fwd[0] + (cy - cam[1]) * fwd[1] + (cz - cam[2]) * fwd[2];
            if d > 0.15 && d < max_dist {
                Some((idx, d))
            } else {
                None
            }
        })
        .collect();
    order.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    // Unit cube vertices [0..1]^3 and 6 CCW faces + shading factors
    const VERTS: [[f32; 3]; 8] = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 1.0],
        [1.0, 1.0, 1.0],
        [0.0, 1.0, 1.0],
    ];
    const FACES: [([usize; 4], [f32; 3], f32); 6] = [
        ([3, 2, 6, 7], [0.0, 1.0, 0.0], 1.00),  // +Y
        ([0, 4, 5, 1], [0.0, -1.0, 0.0], 0.58), // -Y
        ([1, 5, 6, 2], [1.0, 0.0, 0.0], 0.86),  // +X
        ([4, 0, 3, 7], [-1.0, 0.0, 0.0], 0.78), // -X
        ([4, 7, 6, 5], [0.0, 0.0, 1.0], 0.90),  // +Z
        ([0, 1, 2, 3], [0.0, 0.0, -1.0], 0.72), // -Z
    ];

    for (idx, depth) in order {
        let de = &world.display_entities[idx];
        let ent_center = [
            de.pos[0] as f32 + de.translation[0],
            de.pos[1] as f32 + de.translation[1],
            de.pos[2] as f32 + de.translation[2],
        ];
        if is_occluded_by_world(world, cam, ent_center) {
            continue;
        }
        match de.kind.as_str() {
            "block_display" => {
                let q = crate::world::euler_to_quat_mc(de.yaw, de.pitch, de.roll);
                let (base_rgb, is_trans) = world.palette.lookup_rgb_trans(&de.block_spec);
                let alpha = if is_trans { 0.62f32 } else { 0.96f32 };
                let mut wv = [[0.0f32; 3]; 8];
                let mut pv = [None; 8];
                for i in 0..8 {
                    let sv = [
                        VERTS[i][0] * de.scale[0],
                        VERTS[i][1] * de.scale[1],
                        VERTS[i][2] * de.scale[2],
                    ];
                    let rv = rotate_vec3_quat(sv, q);
                    wv[i] = [
                        de.pos[0] as f32 + de.translation[0] + rv[0],
                        de.pos[1] as f32 + de.translation[1] + rv[1],
                        de.pos[2] as f32 + de.translation[2] + rv[2],
                    ];
                    pv[i] = project(wv[i]);
                }
                for (fi, lnrm, shade) in FACES {
                    let rn = rotate_vec3_quat(lnrm, q);
                    let fc = [
                        (wv[fi[0]][0] + wv[fi[2]][0]) * 0.5,
                        (wv[fi[0]][1] + wv[fi[2]][1]) * 0.5,
                        (wv[fi[0]][2] + wv[fi[2]][2]) * 0.5,
                    ];
                    let to_cam = [cam[0] - fc[0], cam[1] - fc[1], cam[2] - fc[2]];
                    if rn[0] * to_cam[0] + rn[1] * to_cam[1] + rn[2] * to_cam[2] <= 0.0 {
                        continue;
                    }
                    if let (Some((p0, _)), Some((p1, _)), Some((p2, _)), Some((p3, _))) =
                        (pv[fi[0]], pv[fi[1]], pv[fi[2]], pv[fi[3]])
                    {
                        let s = if de.bright {
                            (shade * 1.10).min(1.15)
                        } else {
                            shade
                        };
                        let col = [
                            ((base_rgb[0] as f32) * s).clamp(0.0, 255.0) as u8,
                            ((base_rgb[1] as f32) * s).clamp(0.0, 255.0) as u8,
                            ((base_rgb[2] as f32) * s).clamp(0.0, 255.0) as u8,
                        ];
                        raster_tri(&mut img, p0, p1, p2, col, alpha);
                        raster_tri(&mut img, p0, p2, p3, col, alpha);
                    }
                }
            }
            "text_display" => {
                if let Some(([sx, sy], _)) = project(ent_center) {
                    let px_per_block = hf / (2.0 * depth * half_h).max(0.01);
                    let txt: Vec<char> = de.text.trim().chars().take(24).collect();
                    if txt.is_empty() {
                        continue;
                    }
                    let pix =
                        ((0.065 * de.scale[1].max(0.5) * px_per_block).round() as i32).clamp(1, 5);
                    let char_w = 6 * pix;
                    let text_w = (txt.len() as i32) * char_w - pix;
                    let text_h = 7 * pix;
                    let pad_x = (pix * 3).max(4);
                    let pad_y = (pix * 2).max(3);
                    let rw = text_w + pad_x * 2;
                    let rh = text_h + pad_y * 2;
                    let x0 = sx as i32 - rw / 2;
                    let y0 = sy as i32 - rh / 2;
                    let tc = parse_mc_color_rgb(&de.text_color);
                    let bg_a = (((de.background as u32) >> 24) & 0xFF) as f32 / 255.0;
                    if bg_a > 0.02 {
                        let bg_col = [
                            (((de.background as u32) >> 16) & 0xFF) as u8,
                            (((de.background as u32) >> 8) & 0xFF) as u8,
                            ((de.background as u32) & 0xFF) as u8,
                        ];
                        let use_col = if bg_col == [0, 0, 0] {
                            [14, 18, 28]
                        } else {
                            bg_col
                        };
                        for y in y0..=(y0 + rh) {
                            for x in x0..=(x0 + rw) {
                                let border = x == x0 || x == x0 + rw || y == y0 || y == y0 + rh;
                                if border {
                                    blend_px(&mut img, x, y, tc, (bg_a * 1.4).min(0.75));
                                } else {
                                    blend_px(&mut img, x, y, use_col, bg_a.min(0.78));
                                }
                            }
                        }
                    }
                    // Render crisp 5x7 pixel bitmap glyphs!
                    for (ci, &ch) in txt.iter().enumerate() {
                        let rows = glyph_5x7(ch);
                        let gx = x0 + pad_x + (ci as i32) * char_w;
                        let gy = y0 + pad_y;
                        for (ry, &bits) in rows.iter().enumerate() {
                            for rx in 0..5 {
                                if (bits & (1 << (4 - rx))) != 0 {
                                    for py_off in 0..pix {
                                        for px_off in 0..pix {
                                            blend_px(
                                                &mut img,
                                                gx + rx * pix + px_off,
                                                gy + (ry as i32) * pix + py_off,
                                                tc,
                                                0.96,
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            _ => {
                // item_display glowing diamond marker
                let p = [
                    de.pos[0] as f32 + de.translation[0],
                    de.pos[1] as f32 + de.translation[1],
                    de.pos[2] as f32 + de.translation[2],
                ];
                if let Some(([sx, sy], _)) = project(p) {
                    let px_per_block = hf / (2.0 * depth * half_h).max(0.01);
                    let r = (0.42 * de.scale[0].max(de.scale[1]) * px_per_block).clamp(5.0, 42.0)
                        as i32;
                    let col = if let Some(gc) = de.glow_color {
                        [
                            ((gc >> 16) & 255) as u8,
                            ((gc >> 8) & 255) as u8,
                            (gc & 255) as u8,
                        ]
                    } else {
                        [255, 224, 102]
                    };
                    for dy in -r..=r {
                        for dx in -r..=r {
                            let md = dx.abs() + dy.abs();
                            if md <= r {
                                let a = if md <= r / 2 { 0.95 } else { 0.65 };
                                blend_px(&mut img, sx as i32 + dx, sy as i32 + dy, col, a);
                            }
                        }
                    }
                }
            }
        }
    }

    match encode_rgba_image_png(&img, "composite_display_entities_overlay") {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("[Ouranix] {err}; returning base PNG without display overlay");
            png_bytes
        }
    }
}

/// Fast 2-level empty-skipping Rayon DDA primary-hit Z-buffer sampler (works identically for Perspective & True Ortho!).
/// Returns `grid_w * grid_h` cells of `Option<([ix, iy, iz], block_state_id)>` in ~2ms for 3D visual-diff unprojection!
pub fn sample_camera_depth_grid(
    world: &World,
    view: &CameraView<'_>,
) -> Vec<Option<([i32; 3], u16)>> {
    let CameraView {
        cam,
        look_at,
        fov_deg,
        width: grid_w,
        height: grid_h,
        max_dist,
        clip_y,
        ..
    } = *view;
    let w = grid_w.clamp(16, 256);
    let h = grid_h.clamp(12, 192);
    let max_dist = max_dist.clamp(64.0, 16000.0);

    let fx = look_at[0] - cam[0];
    let fy = look_at[1] - cam[1];
    let fz = look_at[2] - cam[2];
    let fl = (fx * fx + fy * fy + fz * fz).sqrt().max(1e-5);
    let fwd = [fx / fl, fy / fl, fz / fl];
    let up_ref = if fwd[1].abs() > 0.98 {
        [0.0, 0.0, -1.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let rx = fwd[1] * up_ref[2] - fwd[2] * up_ref[1];
    let ry = fwd[2] * up_ref[0] - fwd[0] * up_ref[2];
    let rz = fwd[0] * up_ref[1] - fwd[1] * up_ref[0];
    let rl = (rx * rx + ry * ry + rz * rz).sqrt().max(1e-5);
    let right = [rx / rl, ry / rl, rz / rl];
    let up = [
        right[1] * fwd[2] - right[2] * fwd[1],
        right[2] * fwd[0] - right[0] * fwd[2],
        right[0] * fwd[1] - right[1] * fwd[0],
    ];

    let aspect = w as f32 / h as f32;
    let is_ortho = fov_deg < 0.0;
    let (half_h, half_w) = if is_ortho {
        let oh = (-fov_deg).clamp(1.0, 2000.0);
        (oh, oh * aspect)
    } else {
        let hh = (fov_deg.clamp(10.0, 130.0).to_radians() * 0.5).tan();
        (hh, hh * aspect)
    };
    let bounds = match world.info().bounds {
        Some(b) => b,
        None => return vec![None; (w * h) as usize],
    };
    let bmin = [
        bounds.min_x as f32 - 1.0,
        bounds.min_y as f32 - 1.0,
        bounds.min_z as f32 - 1.0,
    ];
    let bmax_y = match clip_y {
        Some(cy) => (bounds.max_y as f32 + 2.0).min((cy + 1) as f32 + 0.05),
        None => bounds.max_y as f32 + 2.0,
    };
    let bmax = [bounds.max_x as f32 + 2.0, bmax_y, bounds.max_z as f32 + 2.0];

    let rows: Vec<Vec<_>> = (0..h)
        .into_par_iter()
        .map(|py| {
            let ndc_y = 1.0 - 2.0 * ((py as f32 + 0.5) / h as f32);
            let mut row = Vec::with_capacity(w as usize);
            for px in 0..w {
                let ndc_x = 2.0 * ((px as f32 + 0.5) / w as f32) - 1.0;
                let (ray_o, rd) = if is_ortho {
                    let ro = [
                        cam[0] + right[0] * (ndc_x * half_w) + up[0] * (ndc_y * half_h),
                        cam[1] + right[1] * (ndc_x * half_w) + up[1] * (ndc_y * half_h),
                        cam[2] + right[2] * (ndc_x * half_w) + up[2] * (ndc_y * half_h),
                    ];
                    (ro, fwd)
                } else {
                    let dx = fwd[0] + right[0] * (ndc_x * half_w) + up[0] * (ndc_y * half_h);
                    let dy = fwd[1] + right[1] * (ndc_x * half_w) + up[1] * (ndc_y * half_h);
                    let dz = fwd[2] + right[2] * (ndc_x * half_w) + up[2] * (ndc_y * half_h);
                    let dl = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-6);
                    (cam, [dx / dl, dy / dl, dz / dl])
                };

                let mut t_enter = 0.0f32;
                let mut t_exit = max_dist;
                let mut hit_box = true;
                for a in 0..3 {
                    if rd[a].abs() < 1e-7 {
                        if ray_o[a] < bmin[a] || ray_o[a] > bmax[a] {
                            hit_box = false;
                            break;
                        }
                    } else {
                        let inv = 1.0 / rd[a];
                        let mut t0 = (bmin[a] - ray_o[a]) * inv;
                        let mut t1 = (bmax[a] - ray_o[a]) * inv;
                        if t0 > t1 {
                            std::mem::swap(&mut t0, &mut t1);
                        }
                        t_enter = t_enter.max(t0);
                        t_exit = t_exit.min(t1);
                        if t_enter > t_exit {
                            hit_box = false;
                            break;
                        }
                    }
                }
                if !hit_box {
                    row.push(None);
                    continue;
                }

                let start_t = (t_enter - 0.02).max(0.0);
                let ox = ray_o[0] + rd[0] * start_t;
                let oy = ray_o[1] + rd[1] * start_t;
                let oz = ray_o[2] + rd[2] * start_t;
                let step_x = if rd[0] >= 0.0 { 1 } else { -1 };
                let step_y = if rd[1] >= 0.0 { 1 } else { -1 };
                let step_z = if rd[2] >= 0.0 { 1 } else { -1 };
                let tdx = if rd[0].abs() > 1e-7 {
                    (1.0 / rd[0]).abs()
                } else {
                    1e9
                };
                let tdy = if rd[1].abs() > 1e-7 {
                    (1.0 / rd[1]).abs()
                } else {
                    1e9
                };
                let tdz = if rd[2].abs() > 1e-7 {
                    (1.0 / rd[2]).abs()
                } else {
                    1e9
                };

                let mut ix = ox.floor() as i32;
                let mut iy = oy.floor() as i32;
                let mut iz = oz.floor() as i32;
                let mut tmx = if rd[0] > 0.0 {
                    ((ix + 1) as f32 - ox) * tdx
                } else {
                    (ox - ix as f32) * tdx
                };
                let mut tmy = if rd[1] > 0.0 {
                    ((iy + 1) as f32 - oy) * tdy
                } else {
                    (oy - iy as f32) * tdy
                };
                let mut tmz = if rd[2] > 0.0 {
                    ((iz + 1) as f32 - oz) * tdz
                } else {
                    (oz - iz as f32) * tdz
                };
                let mut cur_t = 0.0f32;
                let limit_t = t_exit - start_t;
                let mut hit: Option<([i32; 3], u16)> = None;

                for _ in 0..8192 {
                    if cur_t > limit_t {
                        break;
                    }
                    let cx = ix.div_euclid(16);
                    let cz = iz.div_euclid(16);
                    let col = match world.chunks.get(&(cx, cz)) {
                        Some(c) if c.non_air > 0 => c,
                        _ => {
                            let jump =
                                next_cell16_t(ox, rd[0], cx).min(next_cell16_t(oz, rd[2], cz));
                            cur_t = if jump <= cur_t + 1e-4 {
                                cur_t + 0.02
                            } else {
                                jump + 1e-4
                            };
                            ix = (ox + rd[0] * cur_t).floor() as i32;
                            iy = (oy + rd[1] * cur_t).floor() as i32;
                            iz = (oz + rd[2] * cur_t).floor() as i32;
                            tmx = if rd[0] > 0.0 {
                                ((ix + 1) as f32 - ox) * tdx
                            } else {
                                (ox - ix as f32) * tdx
                            };
                            tmy = if rd[1] > 0.0 {
                                ((iy + 1) as f32 - oy) * tdy
                            } else {
                                (oy - iy as f32) * tdy
                            };
                            tmz = if rd[2] > 0.0 {
                                ((iz + 1) as f32 - oz) * tdz
                            } else {
                                (oz - iz as f32) * tdz
                            };
                            continue;
                        }
                    };
                    let sy = iy.div_euclid(16);
                    let sec = match col.sections.get(&sy) {
                        Some(s) if s.non_air > 0 => s,
                        _ => {
                            let jump = next_cell16_t(ox, rd[0], cx)
                                .min(next_cell16_t(oy, rd[1], sy))
                                .min(next_cell16_t(oz, rd[2], cz));
                            cur_t = if jump <= cur_t + 1e-4 {
                                cur_t + 0.02
                            } else {
                                jump + 1e-4
                            };
                            ix = (ox + rd[0] * cur_t).floor() as i32;
                            iy = (oy + rd[1] * cur_t).floor() as i32;
                            iz = (oz + rd[2] * cur_t).floor() as i32;
                            tmx = if rd[0] > 0.0 {
                                ((ix + 1) as f32 - ox) * tdx
                            } else {
                                (ox - ix as f32) * tdx
                            };
                            tmy = if rd[1] > 0.0 {
                                ((iy + 1) as f32 - oy) * tdy
                            } else {
                                (oy - iy as f32) * tdy
                            };
                            tmz = if rd[2] > 0.0 {
                                ((iz + 1) as f32 - oz) * tdz
                            } else {
                                (oz - iz as f32) * tdz
                            };
                            continue;
                        }
                    };
                    let id = if clip_y.is_some_and(|cy| iy > cy) {
                        0
                    } else {
                        sec.get(
                            ix.rem_euclid(16) as usize,
                            iy.rem_euclid(16) as usize,
                            iz.rem_euclid(16) as usize,
                        )
                    };
                    if id != 0 {
                        hit = Some(([ix, iy, iz], id));
                        break;
                    }
                    if tmx < tmy && tmx < tmz {
                        cur_t = tmx;
                        ix += step_x;
                        tmx += tdx;
                    } else if tmy < tmz {
                        cur_t = tmy;
                        iy += step_y;
                        tmy += tdy;
                    } else {
                        cur_t = tmz;
                        iz += step_z;
                        tmz += tdz;
                    }
                }
                row.push(hit);
            }
            row
        })
        .collect();

    let mut out = Vec::with_capacity((w * h) as usize);
    for r in rows {
        out.extend(r);
    }
    out
}

// ============================================================================
// PRO v1.0.2: BLOCK STATE VISUAL PREVIEW (`render_block_states`) & CONTACT SHEET
// ============================================================================

#[derive(Debug, Clone)]
pub struct BlockStatePreviewItem {
    pub index: usize,
    pub input_label: String,
    pub canonical_spec: String,
    pub base_name: String,
    pub is_air: bool,
    pub is_modded: bool,
    pub is_known: bool,
    pub has_custom_model: bool,
    pub box_count: usize,
    pub shape_name: String,
    pub rgb: [u8; 3],
    pub transparent: bool,
    pub emissive: bool,
    pub properties: Option<std::collections::BTreeMap<String, Vec<String>>>,
    pub tile_size: u32,
    pub rgba: Vec<u8>,
    pub png: Vec<u8>,
}

fn block_shape_label(shape: BlockShape) -> &'static str {
    match shape {
        BlockShape::FullCube => "full_cube",
        BlockShape::SlabBottom => "slab_bottom",
        BlockShape::SlabTop => "slab_top",
        BlockShape::Stair { .. } => "stairs",
        BlockShape::WallPost => "wall",
        BlockShape::FencePost => "fence",
        BlockShape::FenceGate { .. } => "fence_gate",
        BlockShape::PaneThin => "pane",
        BlockShape::Door { .. } => "door",
        BlockShape::Trapdoor { .. } => "trapdoor",
        BlockShape::Lantern { .. } => "lantern",
        BlockShape::ChainRod { .. } => "chain",
        BlockShape::EndRod { .. } => "end_rod",
        BlockShape::Torch => "torch",
        BlockShape::WallTorch { .. } => "wall_torch",
        BlockShape::CrossPlant => "cross_plant",
        BlockShape::Carpet => "carpet",
        BlockShape::Sign { .. } => "sign",
        BlockShape::Bed => "bed",
        BlockShape::WallFlat { .. } => "wall_flat",
        BlockShape::PressurePlate => "pressure_plate",
        BlockShape::Banner { .. } => "banner",
        BlockShape::Campfire => "campfire",
        BlockShape::FlowerPot { .. } => "flower_pot",
        BlockShape::Anvil { .. } => "anvil",
        BlockShape::Grindstone { .. } => "grindstone",
        BlockShape::Hopper => "hopper",
        BlockShape::ChestLike => "chest",
        BlockShape::Lectern { .. } => "lectern",
        BlockShape::Cauldron => "cauldron",
        BlockShape::Bell => "bell",
        BlockShape::HangingSign { .. } => "hanging_sign",
        BlockShape::Fluid { is_lava, .. } => {
            if is_lava {
                "lava_fluid"
            } else {
                "water_fluid"
            }
        }
    }
}

#[inline]
fn preview_face_shade(n: [f32; 3], emissive: bool) -> f32 {
    if emissive {
        return 1.04;
    }
    // Crisp Minecraft-authentic directional shading: +Y=1.00, ±Z=0.80, ±X=0.64, -Y=0.50
    let w2 = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).max(1e-5);
    let sy = if n[1] >= 0.0 { 1.00 } else { 0.50 };
    let sz = if n[2] >= 0.0 { 0.82 } else { 0.76 };
    let sx = if n[0] >= 0.0 { 0.66 } else { 0.60 };
    ((sx * n[0] * n[0] + sy * n[1] * n[1] + sz * n[2] * n[2]) / w2).clamp(0.46, 1.0)
}

#[inline]
fn intersect_aabb_both(
    ro: [f32; 3],
    rd: [f32; 3],
    bmin: [f32; 3],
    bmax: [f32; 3],
) -> Option<(f32, u8, i8, f32, u8, i8)> {
    let mut t_en = -1e30f32;
    let mut t_ex = 1e30f32;
    let mut en_ax = 1u8;
    let mut en_sg = 1i8;
    let mut ex_ax = 1u8;
    let mut ex_sg = -1i8;
    for a in 0..3 {
        let mut mn = bmin[a];
        let mut mx = bmax[a];
        if mx - mn < 0.004 {
            mn -= 0.002;
            mx += 0.002;
        }
        if rd[a].abs() < 1e-7 {
            if ro[a] < mn || ro[a] > mx {
                return None;
            }
        } else {
            let inv = 1.0 / rd[a];
            let mut t0 = (mn - ro[a]) * inv;
            let mut t1 = (mx - ro[a]) * inv;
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
                return None;
            }
        }
    }
    if t_ex < 0.0 {
        return None;
    }
    Some((t_en, en_ax, en_sg, t_ex, ex_ax, ex_sg))
}

fn compute_preview_framing_aabb(vis: &crate::palette::BlockVisual) -> ([f32; 3], [f32; 3]) {
    // Keep canonical [0,1]^3 reference cube so top/bottom slabs, hanging/floor lanterns, and thin plates
    // remain visually distinguishable by height; expand seamlessly when overhanging mod models exceed [0,1]^3!
    let mut mn = [0.0f32; 3];
    let mut mx = [1.0f32; 3];
    if let Some(ref baked) = vis.baked_model {
        for b in &baked.boxes {
            for ix in 0..2 {
                for iy in 0..2 {
                    for iz in 0..2 {
                        let p = [
                            if ix == 0 { b.bmin[0] } else { b.bmax[0] },
                            if iy == 0 { b.bmin[1] } else { b.bmax[1] },
                            if iz == 0 { b.bmin[2] } else { b.bmax[2] },
                        ];
                        let w = if b.has_rot {
                            let r = crate::mod_models::mat3_vec(b.rot, p);
                            [r[0] + b.trans[0], r[1] + b.trans[1], r[2] + b.trans[2]]
                        } else {
                            p
                        };
                        for a in 0..3 {
                            mn[a] = mn[a].min(w[a].clamp(-1.5, 2.5));
                            mx[a] = mx[a].max(w[a].clamp(-1.5, 2.5));
                        }
                    }
                }
            }
        }
    }
    (mn, mx)
}

fn eval_single_block_ray(
    palette: &crate::palette::Palette,
    vis_opt: Option<&crate::palette::BlockVisual>,
    is_air: bool,
    is_missing: bool,
    ro: [f32; 3],
    rd: [f32; 3],
) -> [f32; 4] {
    if is_air {
        return [0.0, 0.0, 0.0, 0.0];
    }
    if is_missing || vis_opt.is_none() {
        // Classic unmistakable purple-black 4x4 missing-texture checkerboard cube
        if let Some((t_en, ax, sg, _, _, _)) =
            intersect_aabb_both(ro, rd, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0])
            && t_en >= 0.0
        {
            let hp = [
                ro[0] + rd[0] * t_en,
                ro[1] + rd[1] * t_en,
                ro[2] + rd[2] * t_en,
            ];
            let (u, v) = match ax {
                1 => (hp[0], hp[2]),
                0 => (hp[2], 1.0 - hp[1]),
                _ => (hp[0], 1.0 - hp[1]),
            };
            let cx = (u.clamp(0.0, 0.9999) * 4.0).floor() as i32;
            let cy = (v.clamp(0.0, 0.9999) * 4.0).floor() as i32;
            let base = if ((cx + cy) & 1) == 0 {
                [0.97f32, 0.04, 0.95]
            } else {
                [0.09f32, 0.09, 0.11]
            };
            let n = match ax {
                0 => [sg as f32, 0.0, 0.0],
                1 => [0.0, sg as f32, 0.0],
                _ => [0.0, 0.0, sg as f32],
            };
            let sh = preview_face_shade(n, false);
            return [base[0] * sh, base[1] * sh, base[2] * sh, 1.0];
        }
        return [0.0, 0.0, 0.0, 0.0];
    }

    let Some(vis) = vis_opt else {
        return [0.0, 0.0, 0.0, 0.0];
    };
    let mut hits: Vec<(f32, [f32; 3], f32)> = Vec::with_capacity(8);

    if let Some(ref baked) = vis.baked_model {
        for b in &baked.boxes {
            let (ro_l, rd_l) = if b.has_rot {
                let dl = [ro[0] - b.trans[0], ro[1] - b.trans[1], ro[2] - b.trans[2]];
                (
                    crate::mod_models::mat3_transpose_vec(b.rot, dl),
                    crate::mod_models::mat3_transpose_vec(b.rot, rd),
                )
            } else {
                (ro, rd)
            };
            let Some((t_en, en_ax, en_sg, t_ex, ex_ax, ex_sg)) =
                intersect_aabb_both(ro_l, rd_l, b.bmin, b.bmax)
            else {
                continue;
            };
            for (tc, ax, sg, is_back) in [(t_en, en_ax, en_sg, false), (t_ex, ex_ax, ex_sg, true)] {
                if tc < 0.0 {
                    continue;
                }
                let fidx = face_from_axis_sign(ax, sg);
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
                let tex = palette.sample_tile(bf.tile, uv[0], uv[1]);
                let mut alpha = tex[3] as f32 / 255.0;
                if !vis.transparent {
                    if alpha < 0.08 {
                        continue;
                    }
                    alpha = 1.0;
                } else if vis.is_water {
                    alpha = if is_back { 0.25 } else { 0.60 };
                } else {
                    if alpha < 0.08 {
                        continue;
                    }
                    if is_back {
                        alpha *= 0.35;
                    }
                }
                let mut n_l = crate::mod_models::face_normal(fidx);
                if is_back {
                    n_l = [-n_l[0], -n_l[1], -n_l[2]];
                }
                let n_w = if b.has_rot {
                    crate::mod_models::mat3_vec(b.rot, n_l)
                } else {
                    n_l
                };
                let (dom_ax, dom_sg) = dominant_axis_sign(n_w);
                let tint_c = if bf.tint {
                    2
                } else {
                    camera_tint_code(&vis.base_name)
                };
                let base_rgb = apply_camera_tint_cpu(
                    [
                        tex[0] as f32 / 255.0,
                        tex[1] as f32 / 255.0,
                        tex[2] as f32 / 255.0,
                    ],
                    tint_c,
                    dom_ax,
                    dom_sg,
                );
                let sh = preview_face_shade(n_w, vis.emissive);
                hits.push((
                    tc,
                    [base_rgb[0] * sh, base_rgb[1] * sh, base_rgb[2] * sh],
                    alpha,
                ));
            }
        }
    } else if vis.shape == BlockShape::CrossPlant {
        // Authentic 3D crossed diagonal X-planes (x = z and x + z = 1) for flowers, grass, saplings, ferns!
        let planes = [(1.0f32, -1.0f32, 0.0f32), (1.0f32, 1.0f32, 1.0f32)];
        for (a, b_coef, rhs) in planes {
            let denom = a * rd[0] + b_coef * rd[2];
            if denom.abs() < 1e-6 {
                continue;
            }
            let tc = (rhs - (a * ro[0] + b_coef * ro[2])) / denom;
            if tc < 0.0 {
                continue;
            }
            let hx = ro[0] + rd[0] * tc;
            let hy = ro[1] + rd[1] * tc;
            let hz = ro[2] + rd[2] * tc;
            if hx < 0.08 || hx > 0.92 || hz < 0.08 || hz > 0.92 || hy < 0.0 || hy > 1.0 {
                continue;
            }
            let u = ((hx - 0.08) / 0.84).clamp(0.0, 0.9999);
            let v = (1.0 - hy).clamp(0.0, 0.9999);
            let tex = palette.sample_tile(vis.side_tile, u, v);
            if tex[3] < 24 {
                continue;
            }
            let tint_c = camera_tint_code(&vis.base_name);
            let base_rgb = apply_camera_tint_cpu(
                [
                    tex[0] as f32 / 255.0,
                    tex[1] as f32 / 255.0,
                    tex[2] as f32 / 255.0,
                ],
                tint_c,
                2,
                1,
            );
            let sh = if vis.emissive { 1.04 } else { 0.92 };
            hits.push((
                tc,
                [base_rgb[0] * sh, base_rgb[1] * sh, base_rgb[2] * sh],
                1.0,
            ));
        }
    } else {
        let mut box_list: Vec<[f32; 6]> = Vec::new();
        if vis.shape == BlockShape::FullCube {
            box_list.push([0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
        } else {
            let (boxes, n_boxes) = build_sub_boxes(vis.shape, false, false, false, false);
            box_list.extend_from_slice(&boxes[..n_boxes]);
        }
        for b in &box_list {
            let bmin = [b[0], b[1], b[2]];
            let bmax = [b[3], b[4], b[5]];
            let Some((t_en, en_ax, en_sg, t_ex, ex_ax, ex_sg)) =
                intersect_aabb_both(ro, rd, bmin, bmax)
            else {
                continue;
            };
            for (tc, ax, sg, is_back) in [(t_en, en_ax, en_sg, false), (t_ex, ex_ax, ex_sg, true)] {
                if tc < 0.0 {
                    continue;
                }
                let hx = (ro[0] + rd[0] * tc).clamp(0.0, 0.9999);
                let hy = (ro[1] + rd[1] * tc).clamp(0.0, 0.9999);
                let hz = (ro[2] + rd[2] * tc).clamp(0.0, 0.9999);
                let (tile, u, v, n) = match ax {
                    1 => {
                        if sg < 0 {
                            (vis.bottom_tile, hx, hz, [0.0, -1.0, 0.0])
                        } else {
                            (vis.top_tile, hx, hz, [0.0, 1.0, 0.0])
                        }
                    }
                    0 => (vis.side_tile, hz, 1.0 - hy, [sg as f32, 0.0, 0.0]),
                    _ => (vis.side_tile, hx, 1.0 - hy, [0.0, 0.0, sg as f32]),
                };
                let tex = palette.sample_tile(tile, u, v);
                let mut alpha = tex[3] as f32 / 255.0;
                if !vis.transparent {
                    if alpha < 0.08 {
                        continue;
                    }
                    alpha = 1.0;
                } else if vis.is_water {
                    alpha = if is_back { 0.22 } else { 0.60 };
                } else {
                    if alpha < 0.08 {
                        continue;
                    }
                    if is_back {
                        alpha *= 0.32;
                    }
                }
                let eff_n = if is_back { [-n[0], -n[1], -n[2]] } else { n };
                let tint_c = camera_tint_code(&vis.base_name);
                let base_rgb = apply_camera_tint_cpu(
                    [
                        tex[0] as f32 / 255.0,
                        tex[1] as f32 / 255.0,
                        tex[2] as f32 / 255.0,
                    ],
                    tint_c,
                    ax,
                    sg,
                );
                let sh = preview_face_shade(eff_n, vis.emissive);
                hits.push((
                    tc,
                    [base_rgb[0] * sh, base_rgb[1] * sh, base_rgb[2] * sh],
                    alpha,
                ));
            }
        }
    }

    if hits.is_empty() {
        return [0.0, 0.0, 0.0, 0.0];
    }
    hits.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut acc_rgb = [0.0f32; 3];
    let mut acc_a = 0.0f32;
    for (_, col, a) in hits {
        let rem = 1.0 - acc_a;
        acc_rgb[0] += col[0] * a * rem;
        acc_rgb[1] += col[1] * a * rem;
        acc_rgb[2] += col[2] * a * rem;
        acc_a += a * rem;
        if acc_a >= 0.995 {
            break;
        }
    }
    [acc_rgb[0], acc_rgb[1], acc_rgb[2], acc_a.clamp(0.0, 1.0)]
}

fn render_single_block_tile_rgba(
    palette: &crate::palette::Palette,
    vis_opt: Option<&crate::palette::BlockVisual>,
    state_flags: (bool, bool),
    tile_size: u32,
    view_from_dir: [f32; 3],
    ortho: bool,
    ssaa: u32,
) -> Vec<u8> {
    let (is_air, is_missing) = state_flags;
    let sz = tile_size.clamp(64, 512);
    if is_air {
        return vec![0u8; (sz * sz * 4) as usize];
    }
    let (bmin, bmax) = match vis_opt {
        Some(v) if !is_missing => compute_preview_framing_aabb(v),
        _ => ([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]),
    };
    let center = [
        (bmin[0] + bmax[0]) * 0.5,
        (bmin[1] + bmax[1]) * 0.5,
        (bmin[2] + bmax[2]) * 0.5,
    ];
    let vl = (view_from_dir[0] * view_from_dir[0]
        + view_from_dir[1] * view_from_dir[1]
        + view_from_dir[2] * view_from_dir[2])
        .sqrt()
        .max(1e-5);
    let vdir = [
        view_from_dir[0] / vl,
        view_from_dir[1] / vl,
        view_from_dir[2] / vl,
    ];
    let fwd = [-vdir[0], -vdir[1], -vdir[2]];
    let up_ref = if fwd[1].abs() > 0.98 {
        [0.0, 0.0, -1.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let rx = fwd[1] * up_ref[2] - fwd[2] * up_ref[1];
    let ry = fwd[2] * up_ref[0] - fwd[0] * up_ref[2];
    let rz = fwd[0] * up_ref[1] - fwd[1] * up_ref[0];
    let rl = (rx * rx + ry * ry + rz * rz).sqrt().max(1e-5);
    let right = [rx / rl, ry / rl, rz / rl];
    let up = [
        right[1] * fwd[2] - right[2] * fwd[1],
        right[2] * fwd[0] - right[0] * fwd[2],
        right[0] * fwd[1] - right[1] * fwd[0],
    ];

    let mut max_proj = 0.75f32;
    let mut radius = 0.866f32;
    for ix in 0..2 {
        for iy in 0..2 {
            for iz in 0..2 {
                let d = [
                    (if ix == 0 { bmin[0] } else { bmax[0] }) - center[0],
                    (if iy == 0 { bmin[1] } else { bmax[1] }) - center[1],
                    (if iz == 0 { bmin[2] } else { bmax[2] }) - center[2],
                ];
                let px = (d[0] * right[0] + d[1] * right[1] + d[2] * right[2]).abs();
                let py = (d[0] * up[0] + d[1] * up[1] + d[2] * up[2]).abs();
                max_proj = max_proj.max(px).max(py);
                radius = radius.max((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt());
            }
        }
    }
    let half_ext = max_proj * 1.12;
    let cam_dist = if ortho {
        radius * 4.0 + 3.0
    } else {
        let half_fov_rad = (32.0f32.to_radians()) * 0.5;
        (radius / half_fov_rad.sin()) * 1.15
    };
    let persp_half = (32.0f32.to_radians() * 0.5).tan();
    let cam = [
        center[0] + vdir[0] * cam_dist,
        center[1] + vdir[1] * cam_dist,
        center[2] + vdir[2] * cam_dist,
    ];

    const RGSS_2X: &[(f32, f32)] = &[
        (-0.25, -0.375),
        (0.375, -0.25),
        (-0.375, 0.25),
        (0.25, 0.375),
    ];
    const SINGLE_1X: &[(f32, f32)] = &[(0.0, 0.0)];
    let taps = if ssaa >= 2 { RGSS_2X } else { SINGLE_1X };
    let inv_taps = 1.0 / taps.len() as f32;

    let rows: Vec<Vec<[u8; 4]>> = (0..sz)
        .into_par_iter()
        .map(|py| {
            let mut row = Vec::with_capacity(sz as usize);
            for px in 0..sz {
                let mut sum = [0.0f32; 4];
                for &(ox, oy) in taps {
                    let ndc_x = 2.0 * ((px as f32 + 0.5 + ox) / sz as f32) - 1.0;
                    let ndc_y = 1.0 - 2.0 * ((py as f32 + 0.5 + oy) / sz as f32);
                    let (ro, rd) = if ortho {
                        let o = [
                            cam[0] + right[0] * (ndc_x * half_ext) + up[0] * (ndc_y * half_ext),
                            cam[1] + right[1] * (ndc_x * half_ext) + up[1] * (ndc_y * half_ext),
                            cam[2] + right[2] * (ndc_x * half_ext) + up[2] * (ndc_y * half_ext),
                        ];
                        (o, fwd)
                    } else {
                        let dx =
                            fwd[0] + right[0] * (ndc_x * persp_half) + up[0] * (ndc_y * persp_half);
                        let dy =
                            fwd[1] + right[1] * (ndc_x * persp_half) + up[1] * (ndc_y * persp_half);
                        let dz =
                            fwd[2] + right[2] * (ndc_x * persp_half) + up[2] * (ndc_y * persp_half);
                        let dl = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-6);
                        (cam, [dx / dl, dy / dl, dz / dl])
                    };
                    let s = eval_single_block_ray(palette, vis_opt, is_air, is_missing, ro, rd);
                    sum[0] += s[0];
                    sum[1] += s[1];
                    sum[2] += s[2];
                    sum[3] += s[3];
                }
                let a = (sum[3] * inv_taps).clamp(0.0, 1.0);
                if a <= 0.001 {
                    row.push([0, 0, 0, 0]);
                } else {
                    let inv_a = 1.0 / a;
                    let r = ((sum[0] * inv_taps * inv_a).clamp(0.0, 1.0) * 255.0).round() as u8;
                    let g = ((sum[1] * inv_taps * inv_a).clamp(0.0, 1.0) * 255.0).round() as u8;
                    let b = ((sum[2] * inv_taps * inv_a).clamp(0.0, 1.0) * 255.0).round() as u8;
                    let a8 = (a * 255.0).round() as u8;
                    row.push([r, g, b, a8]);
                }
            }
            row
        })
        .collect();

    let mut out = Vec::with_capacity((sz * sz * 4) as usize);
    for row in rows {
        for px in row {
            out.extend_from_slice(&px);
        }
    }
    out
}

/// Render 1..=32 vanilla or modded block states into razor-sharp transparent-background PNGs using
/// the world's active Palette (all loaded Mod JARs, 3D `BakedBlockModel` JSON geometry, and HD Resource Packs).
pub fn render_block_states_preview(
    world: &World,
    specs: &[(String, String)], // (display_input_label, block_spec_string)
    tile_size: u32,
    yaw_deg: f32,
    pitch_deg: f32,
    cam_dir_override: Option<[f32; 3]>,
    ortho: bool,
) -> Vec<BlockStatePreviewItem> {
    let sz = tile_size.clamp(64, 512);
    let view_from_dir = cam_dir_override.unwrap_or_else(|| {
        let yr = yaw_deg.to_radians();
        let pr = pitch_deg.clamp(-80.0, 80.0).to_radians();
        let cp = pr.cos();
        [cp * yr.sin(), pr.sin(), cp * yr.cos()]
    });

    // Resolve all block specs once on a lightweight cloned Palette (O(1) Arc atlas/models, never mutates live world!)
    let mut scratch = world.empty_with_palette();
    let mut resolved = Vec::with_capacity(specs.len().min(32));
    for (idx, (input_label, raw_spec)) in specs.iter().take(32).enumerate() {
        let (canonical, base, is_air, is_modded, is_known, mod_props) =
            scratch.palette.inspect_block_spec(raw_spec);
        let vis_opt = if is_air || !is_known {
            None
        } else {
            let id = scratch.palette.get_or_insert(&canonical);
            Some(scratch.palette.vis(id).clone())
        };
        resolved.push((
            idx + 1,
            input_label.clone(),
            canonical,
            base,
            is_air,
            is_modded,
            is_known,
            mod_props,
            vis_opt,
        ));
    }

    let palette_ref = &scratch.palette;
    resolved
        .into_par_iter()
        .map(
            |(
                index,
                input_label,
                canonical_spec,
                base_name,
                is_air,
                is_modded,
                is_known,
                properties,
                vis_opt,
            )| {
                let is_missing = !is_air && !is_known;
                let rgba = render_single_block_tile_rgba(
                    palette_ref,
                    vis_opt.as_ref(),
                    (is_air, is_missing),
                    sz,
                    view_from_dir,
                    ortho,
                    2,
                );
                let mut png = Vec::new();
                if let Some(img) = ImageBuffer::<Rgba<u8>, Vec<u8>>::from_raw(sz, sz, rgba.clone())
                {
                    let _ = img.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png);
                }
                let (has_custom_model, box_count, shape_name, rgb, transparent, emissive) =
                    match vis_opt {
                        Some(ref v) => {
                            let (hc, bc) = match &v.baked_model {
                                Some(bm) => (true, bm.boxes.len()),
                                None => (
                                    false,
                                    if v.shape == BlockShape::FullCube {
                                        1
                                    } else {
                                        build_sub_boxes(v.shape, false, false, false, false).1
                                    },
                                ),
                            };
                            (
                                hc,
                                bc,
                                block_shape_label(v.shape).to_string(),
                                v.rgb,
                                v.transparent,
                                v.emissive,
                            )
                        }
                        None => (
                            false,
                            0,
                            if is_air {
                                "air".to_string()
                            } else {
                                "missing".to_string()
                            },
                            if is_air { [0, 0, 0] } else { [248, 0, 245] },
                            is_air,
                            false,
                        ),
                    };
                BlockStatePreviewItem {
                    index,
                    input_label,
                    canonical_spec,
                    base_name,
                    is_air,
                    is_modded,
                    is_known,
                    has_custom_model,
                    box_count,
                    shape_name,
                    rgb,
                    transparent,
                    emissive,
                    properties,
                    tile_size: sz,
                    rgba,
                    png,
                }
            },
        )
        .collect()
}

fn draw_ascii_5x7(
    buf: &mut ImageBuffer<Rgba<u8>, Vec<u8>>,
    x0: i32,
    y0: i32,
    text: &str,
    scale: i32,
    color: [u8; 3],
) {
    let bw = buf.width() as i32;
    let bh = buf.height() as i32;
    let mut cx = x0;
    for ch in text.chars() {
        let rows = glyph_5x7(ch);
        for (ry, bits) in rows.iter().enumerate() {
            for rx in 0..5 {
                if (bits & (1 << (4 - rx))) != 0 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let px = cx + rx * scale + sx;
                            let py = y0 + (ry as i32) * scale + sy;
                            if px >= 0 && py >= 0 && px < bw && py < bh {
                                buf.put_pixel(
                                    px as u32,
                                    py as u32,
                                    Rgba([color[0], color[1], color[2], 255]),
                                );
                            }
                        }
                    }
                }
            }
        }
        cx += 6 * scale;
    }
}

fn truncate_ascii(s: &str, max_chars: usize) -> String {
    let clean: String = s
        .chars()
        .map(|c| if c.is_ascii() { c } else { '?' })
        .collect();
    if clean.len() <= max_chars {
        clean
    } else if max_chars > 2 {
        format!("{}..", &clean[..max_chars - 2])
    } else {
        clean[..max_chars].to_string()
    }
}

/// Compose 1..=32 transparent block-state preview tiles into a crisp labeled Contact Sheet PNG
/// for ultra-token-efficient AI multimodal visual selection before building!
pub fn compose_block_states_contact_sheet(
    items: &[BlockStatePreviewItem],
    yaw_deg: f32,
    pitch_deg: f32,
    ortho: bool,
) -> Vec<u8> {
    if items.is_empty() {
        return Vec::new();
    }
    let tile_sz = items[0].tile_size;
    let cols = items.len().min(4) as u32;
    let rows = (items.len() as u32).div_ceil(cols);
    let pad = 8u32;
    let header_h = 34u32;
    let caption_h = 34u32;
    let cell_w = tile_sz;
    let cell_h = tile_sz + caption_h;
    let out_w = pad + cols * (cell_w + pad);
    let out_h = header_h + pad + rows * (cell_h + pad);

    let mut img = ImageBuffer::from_pixel(out_w, out_h, Rgba([11, 15, 23, 255]));

    // Header bar
    for y in 0..header_h {
        for x in 0..out_w {
            img.put_pixel(x, y, Rgba([17, 24, 39, 255]));
        }
    }
    for x in 0..out_w {
        img.put_pixel(x, header_h - 1, Rgba([38, 52, 74, 255]));
    }
    let header_txt = format!(
        "OURANIX BLOCK PREVIEW ({} STATES) | {} YAW:{:.0} PITCH:{:.0}",
        items.len(),
        if ortho { "ISO-ORTHO" } else { "PERSP" },
        yaw_deg,
        pitch_deg
    );
    draw_ascii_5x7(
        &mut img,
        12,
        11,
        &header_txt,
        2.min(((out_w / 320).max(1)) as i32),
        [226, 232, 240],
    );

    for (i, item) in items.iter().enumerate() {
        let col = (i as u32) % cols;
        let row = (i as u32) / cols;
        let x0 = pad + col * (cell_w + pad);
        let y0 = header_h + pad + row * (cell_h + pad);

        // Subtle dark checkerboard behind transparent block tile so white/glass/cutout edges stand out cleanly
        for ty in 0..tile_sz {
            for tx in 0..tile_sz {
                let chk = (((tx / 16) + (ty / 16)) & 1) == 0;
                let bg = if chk { [25u8, 30, 41] } else { [33u8, 39, 53] };
                let src_idx = ((ty * tile_sz + tx) * 4) as usize;
                let (sr, sg, sb, sa) = if src_idx + 3 < item.rgba.len() {
                    (
                        item.rgba[src_idx],
                        item.rgba[src_idx + 1],
                        item.rgba[src_idx + 2],
                        item.rgba[src_idx + 3],
                    )
                } else {
                    (0, 0, 0, 0)
                };
                let a = sa as f32 / 255.0;
                let r = (sr as f32 * a + bg[0] as f32 * (1.0 - a))
                    .round()
                    .clamp(0.0, 255.0) as u8;
                let g = (sg as f32 * a + bg[1] as f32 * (1.0 - a))
                    .round()
                    .clamp(0.0, 255.0) as u8;
                let b = (sb as f32 * a + bg[2] as f32 * (1.0 - a))
                    .round()
                    .clamp(0.0, 255.0) as u8;
                img.put_pixel(x0 + tx, y0 + ty, Rgba([r, g, b, 255]));
            }
        }

        // Caption bar below tile
        for cy in 0..caption_h {
            for cx in 0..cell_w {
                img.put_pixel(x0 + cx, y0 + tile_sz + cy, Rgba([15, 20, 31, 255]));
            }
        }

        // 1px border around cell
        let border_col = if !item.is_known {
            Rgba([239, 68, 68, 255])
        } else if item.is_modded {
            Rgba([217, 159, 36, 255])
        } else {
            Rgba([45, 58, 82, 255])
        };
        for cx in 0..cell_w {
            img.put_pixel(x0 + cx, y0, border_col);
            img.put_pixel(x0 + cx, y0 + cell_h - 1, border_col);
        }
        for cy in 0..cell_h {
            img.put_pixel(x0, y0 + cy, border_col);
            img.put_pixel(x0 + cell_w - 1, y0 + cy, border_col);
        }

        // Top-left index badge (#1..#32)
        let idx_tag = format!("#{}", item.index);
        let idx_fg = if !item.is_known {
            [252, 165, 165]
        } else if item.is_air {
            [148, 163, 184]
        } else if item.is_modded {
            [253, 224, 71]
        } else {
            [125, 211, 252]
        };
        crate::vision::draw_text_badge(
            &mut img,
            [(x0 + 6) as i32, (y0 + 6) as i32],
            &idx_tag,
            1,
            idx_fg,
            [10, 14, 24],
            0.86,
        );

        // Top-right trait badge (MISSING / AIR / MOD 3D / MOD)
        let trait_tag = if !item.is_known {
            Some(("MISSING", [254, 202, 202], [127, 29, 29]))
        } else if item.is_air {
            Some(("AIR", [203, 213, 225], [30, 41, 59]))
        } else if item.is_modded && item.has_custom_model {
            Some(("MOD 3D", [254, 240, 138], [92, 60, 12]))
        } else if item.is_modded {
            Some(("MOD", [254, 240, 138], [72, 48, 12]))
        } else {
            None
        };
        if let Some((tt, tfg, tbg)) = trait_tag {
            let tw = (tt.len() as u32) * 6 + 10;
            if cell_w > tw + 8 {
                crate::vision::draw_text_badge(
                    &mut img,
                    [(x0 + cell_w - tw - 6) as i32, (y0 + 6) as i32],
                    tt,
                    1,
                    tfg,
                    tbg,
                    0.88,
                );
            }
        }

        // 2-line bottom caption: line 1 = block ID (strip minecraft: for readability), line 2 = properties or shape
        let (id_part, props_part) = match item.canonical_spec.find('[') {
            Some(pos) => (
                &item.canonical_spec[..pos],
                item.canonical_spec[pos + 1..].trim_end_matches(']'),
            ),
            None => (item.canonical_spec.as_str(), ""),
        };
        let short_id = id_part.strip_prefix("minecraft:").unwrap_or(id_part);
        let max_ch = ((cell_w.saturating_sub(12)) / 6).max(8) as usize;
        let line1 = truncate_ascii(short_id, max_ch);
        let line2_raw = if !item.is_known {
            "NOT LOADED / UNKNOWN".to_string()
        } else if !props_part.is_empty() {
            props_part.to_string()
        } else if item.has_custom_model {
            format!("{} ({} boxes)", item.shape_name, item.box_count)
        } else {
            item.shape_name.clone()
        };
        let line2 = truncate_ascii(&line2_raw, max_ch);
        draw_ascii_5x7(
            &mut img,
            (x0 + 6) as i32,
            (y0 + tile_sz + 6) as i32,
            &line1,
            1,
            [241, 245, 249],
        );
        let l2_col = if !item.is_known {
            [248, 113, 113]
        } else {
            [148, 163, 184]
        };
        draw_ascii_5x7(
            &mut img,
            (x0 + 6) as i32,
            (y0 + tile_sz + 19) as i32,
            &line2,
            1,
            l2_col,
        );
    }

    let mut out = Vec::new();
    let _ = img.write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png);
    out
}

#[cfg(test)]
mod preview_tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn test_transparent_cutout_and_block_state_preview() {
        let assets = Path::new("assets");
        if !assets.join("atlas_meta.json").is_file() {
            return;
        }
        let mut world = World::new(assets);
        let sb_id = world.palette.get_or_insert("minecraft:stone_bricks");
        world.set_id(0, 64, 0, sb_id);

        // 1. Verify transparent_bg cutout PNG on a world
        let mut cfg = crate::gpu::RenderSettings::vanilla();
        cfg.transparent_bg = true;
        let rgba = render_camera_rgba_ex(
            &world,
            &CameraView::new(
                [3.5, 66.5, 3.5],
                [0.5, 64.5, 0.5],
                -1.4,
                [160, 160],
                64.0,
                "day",
                None,
            ),
            &cfg,
            None,
        );
        assert_eq!(rgba.len(), 160 * 160 * 4);
        assert_eq!(
            rgba[3], 0,
            "Top-left sky corner must be fully transparent (alpha=0)"
        );
        let center_idx = (80 * 160 + 80) * 4;
        assert_eq!(
            rgba[center_idx + 3],
            255,
            "Center stone_bricks pixel must be opaque"
        );

        // 2. Verify render_block_states_preview (vanilla directional, stained glass, cross plant, air, missing)
        let specs = vec![
            (
                "oak_stairs_n_top".into(),
                "minecraft:oak_stairs[facing=north,half=top]".into(),
            ),
            ("red_glass".into(), "minecraft:red_stained_glass".into()),
            ("poppy".into(), "minecraft:poppy".into()),
            ("lantern".into(), "minecraft:lantern[hanging=true]".into()),
            ("air".into(), "minecraft:air".into()),
            ("missing_mod".into(), "fakemod:nonexistent_gear".into()),
        ];
        let items = render_block_states_preview(&world, &specs, 128, 45.0, 32.0, None, true);
        assert_eq!(items.len(), 6);
        assert!(items[0].is_known && !items[0].is_air && items[0].png.len() > 200);
        // Corner of stairs tile must be transparent; center opaque
        assert_eq!(items[0].rgba[3], 0);
        let c = (64 * 128 + 64) * 4;
        assert!(items[0].rgba[c + 3] > 200);
        // Red stained glass must have semi-transparent alpha and red channel dominance
        let glass_a = items[1].rgba[c + 3];
        assert!(
            glass_a > 20 && glass_a < 250,
            "Expected translucent glass alpha, got {}",
            glass_a
        );
        assert!(items[1].rgba[c] > items[1].rgba[c + 1]);
        // Poppy cross plant must have non-empty pixels
        let poppy_nonempty = items[2]
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] > 20)
            .count();
        assert!(
            poppy_nonempty > 300,
            "Poppy cross-plant rendered too few pixels: {}",
            poppy_nonempty
        );
        // Air must be 100% transparent
        assert!(items[4].is_air && items[4].rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 0));
        // Unknown modded block must flag is_known=false and draw purple-black missing cube
        assert!(!items[5].is_known && items[5].is_modded);
        assert!(items[5].rgba[c + 3] == 255);

        // 3. Verify Contact Sheet PNG composition
        let sheet_png = compose_block_states_contact_sheet(&items, 45.0, 32.0, true);
        let decoded = image::load_from_memory(&sheet_png).expect("Valid contact sheet PNG");
        assert!(decoded.width() >= 128 * 4);
        assert!(decoded.height() >= 128 * 2);
    }

    #[test]
    fn test_tiled_stitch_parity_and_cpu_fallback_receipt_tag() {
        // 1. Verify 2D tile stitching into a full frame matches exact expected pixels across arbitrary tile bounds!
        let (fw, fh) = (10usize, 8usize);
        let mut expected = vec![0u8; fw * fh * 4];
        for y in 0..fh {
            for x in 0..fw {
                let i = (y * fw + x) * 4;
                expected[i] = (x * 20) as u8;
                expected[i + 1] = (y * 30) as u8;
                expected[i + 2] = ((x + y) * 10) as u8;
                expected[i + 3] = 255;
            }
        }
        let mut stitched = vec![0u8; fw * fh * 4];
        for &(tx0, ty0, tw, th) in &[
            (0usize, 0usize, 4usize, 3usize),
            (4, 0, 6, 3),
            (0, 3, 4, 5),
            (4, 3, 6, 5),
        ] {
            let mut tile = vec![0u8; tw * th * 4];
            for ly in 0..th {
                for lx in 0..tw {
                    let src = ((ty0 + ly) * fw + (tx0 + lx)) * 4;
                    let dst = (ly * tw + lx) * 4;
                    tile[dst..dst + 4].copy_from_slice(&expected[src..src + 4]);
                }
            }
            crate::gpu::stitch_rgba_tile(&mut stitched, fw, &tile, tx0, ty0, tw, th);
        }
        assert_eq!(stitched, expected, "2D tiled stitching must be bit-exact!");

        // 2. Without GPU init, render_camera_png_with_meta smoothly falls back to CPU and reports "cpu_fallback"
        let assets = Path::new("assets");
        if !assets.join("atlas_meta.json").is_file() {
            return;
        }
        let mut w = World::new(assets);
        let sb = w.palette.get_or_insert("stone_bricks");
        w.set_id(0, 64, 0, sb);
        let out = render_camera_png_with_meta(
            &w,
            &CameraView::new(
                [4.0, 67.0, 4.0],
                [0.5, 64.5, 0.5],
                50.0,
                [160, 120],
                64.0,
                "day",
                None,
            ),
            &crate::gpu::RenderSettings::standard(),
            None,
        );
        assert!(
            out.bytes.starts_with(&[137, 80, 78, 71]),
            "Expected valid PNG output"
        );
        assert!(
            out.renderer == "cpu_fallback" || out.renderer == "gpu_wgpu",
            "Unexpected renderer tag: {}",
            out.renderer
        );
        if !crate::gpu::gpu_status().enabled {
            assert_eq!(out.renderer, "cpu_fallback");
        }
    }

    #[test]
    fn test_pixel_level_shadow_contrast_and_dual_renderer_parity() {
        let assets = Path::new("assets");
        if !assets.join("atlas_meta.json").is_file() {
            return;
        }
        // Build a courtyard floor + cantilevered overhang roof so cast shadows contrast crisply with sunlit faces
        let mut w = World::new(assets);
        let floor = w.palette.get_or_insert("smooth_stone");
        let roof = w.palette.get_or_insert("deepslate_tiles");
        let post = w.palette.get_or_insert("spruce_log[axis=y]");
        for x in -10..=10 {
            for z in -10..=10 {
                w.set_id(x, 63, z, floor);
            }
        }
        for y in 64..=69 {
            for &(px, pz) in &[(-4, -4), (4, -4), (-4, 4), (4, 4)] {
                w.set_id(px, y, pz, post);
            }
        }
        for x in -6..=6 {
            for z in -6..=6 {
                w.set_id(x, 70, z, roof);
            }
        }

        let view = CameraView::new(
            [14.0, 74.0, 14.0],
            [0.0, 65.0, 0.0],
            48.0,
            [160, 120],
            96.0,
            "day",
            None,
        );
        let cfg = crate::gpu::RenderSettings::standard();
        let cpu_rgba = render_camera_rgba_cpu_only(&w, &view, &cfg);
        assert_eq!(cpu_rgba.len(), 160 * 120 * 4);

        let mut lumas: Vec<u8> = cpu_rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| ((p[0] as u32 * 299 + p[1] as u32 * 587 + p[2] as u32 * 114) / 1000) as u8)
            .collect();
        lumas.sort_unstable();
        let p10 = lumas[lumas.len() / 10];
        let p90 = lumas[(lumas.len() * 9) / 10];
        assert!(
            p90.saturating_sub(p10) >= 40,
            "Standard render must exhibit crisp sunlit-vs-shadow luminance contrast (p10={}, p90={})",
            p10,
            p90
        );

        // If GPU renderer is active, assert pixel-level RGB parity between GPU and CPU standard outputs!
        let auto_out = render_camera_rgba_with_meta(&w, &view, &cfg, None);
        if auto_out.renderer == "gpu_wgpu" {
            assert_eq!(auto_out.bytes.len(), cpu_rgba.len());
            let mut abs_diff_sum = 0u64;
            let n = (160 * 120) as u64;
            for (cp, gp) in cpu_rgba
                .as_chunks::<4>()
                .0
                .iter()
                .zip(auto_out.bytes.as_chunks::<4>().0.iter())
            {
                abs_diff_sum += (cp[0] as i32 - gp[0] as i32).unsigned_abs() as u64
                    + (cp[1] as i32 - gp[1] as i32).unsigned_abs() as u64
                    + (cp[2] as i32 - gp[2] as i32).unsigned_abs() as u64;
            }
            let mean_chan_diff = abs_diff_sum as f64 / (n * 3) as f64;
            assert!(
                mean_chan_diff < 18.0,
                "GPU and CPU standard renderers diverged beyond parity tolerance (mean RGB diff = {:.2})",
                mean_chan_diff
            );
        }
    }

    #[test]
    fn test_eye_level_camera_preset_and_golden_hour_render() {
        let bounds = [-10, 64, -10, 10, 84, 10];
        let (cam, look, fov, max_d) =
            camera_for_named_view(bounds, "eye_level", "+z", false, 45.0, 16.0 / 9.0);
        assert!(
            cam[1] >= 65.5 && cam[1] <= 69.0,
            "eye_level camera must stay near human eye height above ground (y0=64), got {:?}",
            cam
        );
        assert!(
            look[1] > cam[1],
            "eye_level camera should look gently upward at the facade (cam_y={}, look_y={})",
            cam[1],
            look[1]
        );
        let (cam_l, _, _, _) =
            camera_for_named_view(bounds, "eye_level_left", "+z", false, 45.0, 16.0 / 9.0);
        assert!(cam[0] > 0.0 && cam_l[0] < 0.0);

        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new_with_auto_mc_jar(&assets, false);
        let sb = w.palette.get_or_insert("stone_bricks");
        for x in -4..=4 {
            for z in -4..=4 {
                for y in 64..=72 {
                    w.set_id(x, y, z, sb);
                }
            }
        }
        let view = CameraView::new(cam, look, fov, [120, 80], max_d, "golden_hour", None);
        let rgba = render_camera_rgba_cpu_only(&w, &view, &crate::gpu::RenderSettings::cinematic());
        assert_eq!(rgba.len(), 120 * 80 * 4);
    }

    #[test]
    fn test_try_render_all_sheet_modes_return_valid_png_without_panicking() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new_with_auto_mc_jar(&assets, false);
        let floor = w.palette.get_or_insert("stone_bricks");
        let wall = w.palette.get_or_insert("white_concrete");
        let roof = w
            .palette
            .get_or_insert("deepslate_tile_stairs[facing=north,half=bottom]");
        for x in -4..=4 {
            for z in -4..=4 {
                w.set_id(x, 64, z, floor);
                if x.abs() == 4 || z.abs() == 4 {
                    for y in 65..=68 {
                        w.set_id(x, y, z, wall);
                    }
                }
                w.set_id(x, 69, z, roof);
            }
        }
        let bounds = [-4, 64, -4, 4, 69, 4];

        let (turn_png, turn_meta) =
            try_render_turnaround_png(&w, bounds, 45.0, 320, 240, "day", None)
                .expect("turnaround must succeed");
        assert!(turn_png.starts_with(b"\x89PNG"));
        assert!(image::load_from_memory(&turn_png).is_ok());
        assert!(turn_meta.is_object());

        let (ms_png, ms_meta) =
            try_render_multiscale_png(&w, bounds, 45.0, 320, 240, "day", "vanilla")
                .expect("multiscale must succeed");
        assert!(ms_png.starts_with(b"\x89PNG"));
        assert!(image::load_from_memory(&ms_png).is_ok());
        assert!(ms_meta.is_object());

        let (cu_png, cu_meta) = try_render_closeups_png(&w, bounds, 320, 240, "day", true, true)
            .expect("closeups must succeed");
        assert!(cu_png.starts_with(b"\x89PNG"));
        assert!(image::load_from_memory(&cu_png).is_ok());
        assert!(cu_meta.is_object());

        let ortho_opts = OrthoElevationOpts {
            front_axis: "+z",
            width: 320,
            height: 240,
            time_of_day: "day",
            overlay_grid: true,
            overlay_axes: true,
        };
        let (ortho_png, ortho_meta) = try_render_ortho_elevations_png(&w, bounds, &ortho_opts)
            .expect("ortho elevations must succeed");
        assert!(ortho_png.starts_with(b"\x89PNG"));
        assert!(image::load_from_memory(&ortho_png).is_ok());
        assert!(ortho_meta.is_object());
    }

    #[test]
    fn test_try_render_empty_world_and_degenerate_bounds_clamps_safely() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let empty = World::new_with_auto_mc_jar(&assets, false);

        // Extreme tiny viewport [1, 1] and tiny max_dist must clamp gracefully to >=160x120 without panicking
        let view = CameraView::new(
            [8.0, 70.0, 8.0],
            [0.0, 64.0, 0.0],
            50.0,
            [1, 1],
            1.0,
            "night",
            None,
        );
        let out = try_render_camera_png_with_meta(
            &empty,
            &view,
            &crate::gpu::RenderSettings::vanilla(),
            None,
        )
        .expect("empty world render must succeed");
        let decoded = image::load_from_memory(&out.bytes).expect("valid empty-world PNG");
        assert_eq!(decoded.width(), 160);
        assert_eq!(decoded.height(), 120);

        // Inverted bounds and zero-span point bounds must normalize cleanly without divide-by-zero or panic
        let (inv_png, _) = try_render_turnaround_png(
            &empty,
            [10, 72, 10, -5, 64, -5],
            45.0,
            200,
            160,
            "day",
            None,
        )
        .expect("inverted bounds turnaround must succeed");
        assert!(inv_png.starts_with(b"\x89PNG"));

        let ortho_opts = OrthoElevationOpts {
            front_axis: "-x",
            width: 200,
            height: 160,
            time_of_day: "sunset",
            overlay_grid: false,
            overlay_axes: false,
        };
        let (pt_png, _) =
            try_render_ortho_elevations_png(&empty, [0, 64, 0, 0, 64, 0], &ortho_opts)
                .expect("zero-span ortho elevations must succeed");
        assert!(pt_png.starts_with(b"\x89PNG"));
    }

    #[test]
    fn test_encode_rgba_image_png_and_depth_grid_hit_accuracy() {
        let img = ImageBuffer::from_pixel(4, 3, Rgba([12, 34, 56, 255]));
        let png = encode_rgba_image_png(&img, "unit_test").expect("PNG encode must succeed");
        let decoded = image::load_from_memory(&png)
            .expect("PNG must decode")
            .to_rgba8();
        assert_eq!(decoded.dimensions(), (4, 3));
        assert_eq!(decoded.get_pixel(2, 1).0, [12, 34, 56, 255]);

        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new_with_auto_mc_jar(&assets, false);
        let gold_id = w.palette.get_or_insert("minecraft:gold_block");
        w.set_id(0, 64, 0, gold_id);

        let view = CameraView::new(
            [0.5, 64.5, 5.5],
            [0.5, 64.5, 0.5],
            50.0,
            [17, 17],
            32.0,
            "day",
            None,
        );
        let grid = sample_camera_depth_grid(&w, &view);
        assert_eq!(grid.len(), 17 * 17);
        assert_eq!(grid[0], None, "Top-left sky corner ray must miss");
        let center_hit = grid[8 * 17 + 8].expect("Center ray must hit the target block");
        assert_eq!(center_hit.0, [0, 64, 0]);
        assert_eq!(center_hit.1, gold_id);
    }

    #[test]
    fn test_try_render_camera_with_display_entity_overlay() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new_with_auto_mc_jar(&assets, false);
        let stone = w.palette.get_or_insert("stone_bricks");
        for x in -3..=3 {
            for y in 63..=68 {
                w.set_id(x, y, -2, stone);
            }
        }
        let view = CameraView::new(
            [0.5, 65.5, 5.5],
            [0.5, 65.5, 0.0],
            50.0,
            [160, 120],
            48.0,
            "day",
            None,
        );
        let base = try_render_camera_png_with_meta(
            &w,
            &view,
            &crate::gpu::RenderSettings::vanilla(),
            None,
        )
        .expect("base render must succeed");

        w.push_display_entity(crate::world::DisplayEntity {
            id: "de-box".into(),
            kind: "block_display".into(),
            pos: [0.5, 65.5, 1.0],
            scale: [1.0, 1.0, 1.0],
            yaw: 20.0,
            pitch: 0.0,
            roll: 0.0,
            translation: [-0.5, -0.5, -0.5],
            block_spec: "minecraft:gold_block".into(),
            item_id: String::new(),
            text: String::new(),
            text_color: "white".into(),
            bold: false,
            background: 0x40000000,
            billboard: "fixed".into(),
            bright: true,
            view_range: 2.0,
            glow_color: None,
            tag: "test".into(),
        });
        w.push_display_entity(crate::world::DisplayEntity {
            id: "de-txt".into(),
            kind: "text_display".into(),
            pos: [0.5, 67.0, 1.0],
            scale: [1.0, 1.0, 1.0],
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
            translation: [0.0, 0.0, 0.0],
            block_spec: String::new(),
            item_id: String::new(),
            text: "TEST".into(),
            text_color: "yellow".into(),
            bold: true,
            background: 0x40000000,
            billboard: "center".into(),
            bright: true,
            view_range: 2.0,
            glow_color: None,
            tag: "test".into(),
        });

        let with_de = try_render_camera_png_with_meta(
            &w,
            &view,
            &crate::gpu::RenderSettings::vanilla(),
            None,
        )
        .expect("display entity overlay render must succeed");
        assert!(with_de.bytes.starts_with(b"\x89PNG"));
        assert!(image::load_from_memory(&with_de.bytes).is_ok());
        assert_ne!(
            base.bytes, with_de.bytes,
            "Visible display entities must alter the rendered frame"
        );
    }
}
