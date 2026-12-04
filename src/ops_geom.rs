use crate::world::{BannerPattern, BlockEntityData, RegionLock, SlotItem, VoxelTemplate, World};
use rhai::{Dynamic, Engine, Scope};
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::f32::consts::TAU;
use std::sync::{Arc, Mutex, RwLock};

#[inline]
fn j_i32(v: &Value, k: &str, def: i32) -> i32 {
    v.get(k).and_then(|x| x.as_i64()).map(|x| x as i32).unwrap_or(def)
}
#[inline]
fn j_f32(v: &Value, k: &str, def: f32) -> f32 {
    v.get(k).and_then(|x| x.as_f64()).map(|x| x as f32).unwrap_or(def)
}
#[inline]
fn j_bool(v: &Value, k: &str, def: bool) -> bool {
    v.get(k).and_then(|x| x.as_bool()).unwrap_or(def)
}
#[inline]
fn j_str<'a>(v: &'a Value, k: &str, def: &'a str) -> &'a str {
    v.get(k).and_then(|x| x.as_str()).unwrap_or(def)
}

#[inline]
pub fn hash2(x: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x.wrapping_mul(374761393))
        .wrapping_add(z.wrapping_mul(668265263))
        .wrapping_add((seed as i32).wrapping_mul(1274126177)) as u32;
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    ((h ^ (h >> 16)) & 0xFFFF) as f32 / 65535.0
}

#[inline]
pub fn value_noise2(x: f32, z: f32, scale: f32, seed: u32) -> f32 {
    let sc = scale.max(0.5);
    let sx = x / sc;
    let sz = z / sc;
    let ix = sx.floor() as i32;
    let iz = sz.floor() as i32;
    let fx = sx - ix as f32;
    let fz = sz - iz as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uz = fz * fz * (3.0 - 2.0 * fz);
    let v00 = hash2(ix, iz, seed);
    let v10 = hash2(ix + 1, iz, seed);
    let v01 = hash2(ix, iz + 1, seed);
    let v11 = hash2(ix + 1, iz + 1, seed);
    let a = v00 + (v10 - v00) * ux;
    let b = v01 + (v11 - v01) * ux;
    a + (b - a) * uz
}

#[inline]
pub fn value_noise3(x: f32, y: f32, z: f32, scale: f32, seed: u32) -> f32 {
    let sc = scale.max(0.5);
    let (sx, sy, sz) = (x / sc, y / sc, z / sc);
    let (ix, iy, iz) = (sx.floor() as i32, sy.floor() as i32, sz.floor() as i32);
    let (fx, fy, fz) = (sx - ix as f32, sy - iy as f32, sz - iz as f32);
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let uz = fz * fz * (3.0 - 2.0 * fz);
    let c000 = hash3(ix, iy, iz, seed);
    let c100 = hash3(ix + 1, iy, iz, seed);
    let c010 = hash3(ix, iy + 1, iz, seed);
    let c110 = hash3(ix + 1, iy + 1, iz, seed);
    let c001 = hash3(ix, iy, iz + 1, seed);
    let c101 = hash3(ix + 1, iy, iz + 1, seed);
    let c011 = hash3(ix, iy + 1, iz + 1, seed);
    let c111 = hash3(ix + 1, iy + 1, iz + 1, seed);
    let x00 = c000 + (c100 - c000) * ux;
    let x10 = c010 + (c110 - c010) * ux;
    let x01 = c001 + (c101 - c001) * ux;
    let x11 = c011 + (c111 - c011) * ux;
    let y0 = x00 + (x10 - x00) * uy;
    let y1 = x01 + (x11 - x01) * uy;
    y0 + (y1 - y0) * uz
}

#[inline]
pub fn fbm3(x: f32, y: f32, z: f32, seed: u32) -> f32 {
    0.55 * value_noise3(x, y, z, 32.0, seed)
        + 0.30 * value_noise3(x, y, z, 14.0, seed.wrapping_add(19))
        + 0.15 * value_noise3(x, y, z, 6.0, seed.wrapping_add(47))
}

#[inline]
pub fn fbm2(x: f32, z: f32, seed: u32) -> f32 {
    0.55 * value_noise2(x, z, 110.0, seed)
        + 0.28 * value_noise2(x, z, 48.0, seed.wrapping_add(17))
        + 0.12 * value_noise2(x, z, 22.0, seed.wrapping_add(31))
        + 0.05 * value_noise2(x, z, 9.0, seed.wrapping_add(53))
}

#[inline]
pub fn ridged2(x: f32, z: f32, seed: u32) -> f32 {
    let n1 = 1.0 - (2.0 * value_noise2(x, z, 100.0, seed) - 1.0).abs();
    let n2 = 1.0 - (2.0 * value_noise2(x, z, 44.0, seed.wrapping_add(19)) - 1.0).abs();
    let n3 = 1.0 - (2.0 * value_noise2(x, z, 18.0, seed.wrapping_add(37)) - 1.0).abs();
    (0.55 * n1 * n1 + 0.30 * n2 * n2 + 0.15 * n3 * n3).clamp(0.0, 1.0)
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0).max(1e-5)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn v3_add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
#[inline]
fn v3_sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
#[inline]
fn v3_mul(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}
#[inline]
fn v3_len(a: [f32; 3]) -> f32 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}
#[inline]
fn v3_norm(a: [f32; 3]) -> [f32; 3] {
    let l = v3_len(a);
    if l < 1e-6 {
        [0.0, 1.0, 0.0]
    } else {
        [a[0] / l, a[1] / l, a[2] / l]
    }
}
#[inline]
fn v3_cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn parse_points(v: &Value, key: &str) -> Vec<[f32; 3]> {
    let mut out = Vec::new();
    if let Some(arr) = v.get(key).and_then(|x| x.as_array()) {
        for item in arr {
            if let Some(a) = item.as_array() {
                if a.len() >= 3 {
                    out.push([
                        a[0].as_f64().unwrap_or(0.0) as f32,
                        a[1].as_f64().unwrap_or(64.0) as f32,
                        a[2].as_f64().unwrap_or(0.0) as f32,
                    ]);
                }
            }
        }
    }
    out
}

fn eval_bezier_de_casteljau(pts: &[[f32; 3]], t: f32) -> [f32; 3] {
    let mut work: Vec<[f32; 3]> = pts.to_vec();
    while work.len() > 1 {
        let mut next = Vec::with_capacity(work.len() - 1);
        for i in 0..work.len() - 1 {
            let a = work[i];
            let b = work[i + 1];
            next.push([
                a[0] + (b[0] - a[0]) * t,
                a[1] + (b[1] - a[1]) * t,
                a[2] + (b[2] - a[2]) * t,
            ]);
        }
        work = next;
    }
    work[0]
}

fn eval_catmull_rom(pts: &[[f32; 3]], t_global: f32) -> [f32; 3] {
    let n = pts.len();
    if n <= 1 {
        return pts.first().copied().unwrap_or([0.0, 64.0, 0.0]);
    }
    if n == 2 {
        return eval_bezier_de_casteljau(pts, t_global);
    }
    let segs = (n - 1) as f32;
    let scaled = (t_global.clamp(0.0, 1.0) * segs).min(segs - 1e-6);
    let idx = scaled.floor() as usize;
    let t = scaled - idx as f32;
    let p0 = pts[idx.saturating_sub(1)];
    let p1 = pts[idx];
    let p2 = pts[(idx + 1).min(n - 1)];
    let p3 = pts[(idx + 2).min(n - 1)];
    let t2 = t * t;
    let t3 = t2 * t;
    let mut out = [0.0f32; 3];
    for c in 0..3 {
        out[c] = 0.5
            * ((2.0 * p1[c])
                + (-p0[c] + p2[c]) * t
                + (2.0 * p0[c] - 5.0 * p1[c] + 4.0 * p2[c] - p3[c]) * t2
                + (-p0[c] + 3.0 * p1[c] - 3.0 * p2[c] + p3[c]) * t3);
    }
    out
}

/// --------------------------------------------------------------------------
/// P1.1: Universal 3D Curve / Spline / Arch / Ribbon / Helix Sculptor!
/// --------------------------------------------------------------------------
pub fn op_sculpt_curve(world: &mut World, args: &Value) -> Result<HashSet<(i32, i32)>, String> {
    // Custom 3D Cross-Section Path Loft / Extrude mode when `loft_bounds: [x0,y0,z0,x1,y1,z1]` is provided!
    if let Some(arr) = args.get("loft_bounds").and_then(|v| v.as_array()) {
        if arr.len() >= 6 {
            let bounds = [
                arr[0].as_i64().unwrap_or(0) as i32,
                arr[1].as_i64().unwrap_or(64) as i32,
                arr[2].as_i64().unwrap_or(0) as i32,
                arr[3].as_i64().unwrap_or(0) as i32,
                arr[4].as_i64().unwrap_or(64) as i32,
                arr[5].as_i64().unwrap_or(0) as i32,
            ];
            let pts = parse_points(args, "points");
            let req = crate::sculpt_tools::PathLoftReq {
                world_id: None,
                bounds,
                points: pts,
                curve_type: j_str(args, "curve_type", "catmull_rom").to_string(),
                slice_axis: j_str(args, "slice_axis", "auto").to_string(),
                repeat_length: args.get("repeat_length").and_then(|v| v.as_f64()).map(|x| x as f32),
                skip_air: j_bool(args, "skip_air", true),
                auto_resolve: j_bool(args, "auto_resolve", true),
            };
            let (_, dirty) = crate::sculpt_tools::apply_path_loft(world, &req)?;
            return Ok(dirty);
        }
    }

    let curve_type = j_str(args, "curve_type", "catmull_rom").to_lowercase();
    let cross_section = j_str(args, "cross_section", "circle").to_lowercase();
    let r_start = j_f32(args, "r_start", j_f32(args, "radius", 2.0)).clamp(0.4, 32.0);
    let r_end = j_f32(args, "r_end", r_start).clamp(0.4, 32.0);
    let hollow = j_bool(args, "hollow", false);
    let wall_thickness = j_f32(args, "wall_thickness", 1.2).clamp(0.5, 8.0);
    let support_every = j_i32(args, "support_pillars_every", 0).max(0);
    let support_blk_s = j_str(args, "support_block", "stone_bricks");
    let sag = j_f32(args, "sag", 6.0);
    let turns = j_f32(args, "turns", 2.0);
    let helix_r = j_f32(args, "helix_radius", 12.0);
    let helix_h = j_f32(args, "helix_height", 36.0);

    // Build material palette along the curve
    let mut pal_ids: Vec<u16> = Vec::new();
    if let Some(arr) = args.get("palette").and_then(|x| x.as_array()) {
        for s in arr {
            if let Some(st) = s.as_str() {
                pal_ids.push(world.palette.get_or_insert(st));
            }
        }
    }
    if pal_ids.is_empty() {
        let single = j_str(args, "block", "smooth_quartz");
        pal_ids.push(world.palette.get_or_insert(single));
    }
    let support_id = world.palette.get_or_insert(support_blk_s);

    let pts = parse_points(args, "points");
    if curve_type != "helix" && pts.len() < 2 {
        return Err("ouranos_sculpt_curve requires at least 2 control points in `points` (or curve_type='helix')".into());
    }

    // Estimate curve arc length for crisp sampling
    let approx_len = if curve_type == "helix" {
        ((TAU * helix_r * turns).powi(2) + helix_h * helix_h).sqrt()
    } else {
        pts.windows(2).map(|w| v3_len(v3_sub(w[1], w[0]))).sum::<f32>().max(8.0)
    };
    let steps = j_i32(args, "steps", (approx_len * 2.2).ceil() as i32).clamp(16, 6000) as usize;

    let origin = pts.first().copied().unwrap_or([
        j_f32(args, "cx", 0.0),
        j_f32(args, "y", 64.0),
        j_f32(args, "cz", 0.0),
    ]);

    let sample_curve = |t: f32| -> [f32; 3] {
        match curve_type.as_str() {
            "bezier" => eval_bezier_de_casteljau(&pts, t),
            "catenary" => {
                let p0 = pts[0];
                let p1 = pts[pts.len() - 1];
                let lin = [
                    p0[0] + (p1[0] - p0[0]) * t,
                    p0[1] + (p1[1] - p0[1]) * t,
                    p0[2] + (p1[2] - p0[2]) * t,
                ];
                let droop = 4.0 * t * (1.0 - t) * sag; // positive sag droops downward (bridge cable), negative arches upward!
                [lin[0], lin[1] - droop, lin[2]]
            }
            "helix" => {
                let ang = t * turns * TAU;
                let cur_r = helix_r * (1.0 - t * j_f32(args, "helix_taper", 0.0)).max(0.5);
                [
                    origin[0] + ang.cos() * cur_r,
                    origin[1] + t * helix_h,
                    origin[2] + ang.sin() * cur_r,
                ]
            }
            _ => eval_catmull_rom(&pts, t),
        }
    };

    let mut samples: Vec<[f32; 3]> = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        samples.push(sample_curve(i as f32 / steps as f32));
    }

    world.begin_tx(&format!("sculpt_curve({})", curve_type), steps * (r_start.max(r_end) as usize + 1) > 4000);
    let mut dist_accum = 0.0f32;
    let mut next_pillar_dist = support_every as f32;

    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let p = samples[i];
        if i > 0 {
            dist_accum += v3_len(v3_sub(p, samples[i - 1]));
        }
        let tangent = if i == 0 {
            v3_norm(v3_sub(samples[1], samples[0]))
        } else if i == steps {
            v3_norm(v3_sub(samples[steps], samples[steps - 1]))
        } else {
            v3_norm(v3_sub(samples[i + 1], samples[i - 1]))
        };

        // Construct stable orthonormal frame (right, up_n) around tangent
        let ref_up = if tangent[1].abs() > 0.92 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let right = v3_norm(v3_cross(tangent, ref_up));
        let up_n = v3_norm(v3_cross(right, tangent));

        let r = r_start + (r_end - r_start) * t;
        let pal_idx = ((t * pal_ids.len() as f32) as usize).min(pal_ids.len() - 1);
        let bid = pal_ids[pal_idx];

        let ri = r.ceil() as i32 + 1;
        let step_uv = 0.5f32;
        let n_uv = (ri as f32 / step_uv) as i32;

        for iu in -n_uv..=n_uv {
            let u = iu as f32 * step_uv;
            for iv in -n_uv..=n_uv {
                let v = iv as f32 * step_uv;
                let inside = match cross_section.as_str() {
                    "square" => u.abs() <= r && v.abs() <= r,
                    "diamond" => (u.abs() + v.abs()) <= r * 1.15,
                    "ribbon" => u.abs() <= r && v.abs() <= (r * 0.28).max(0.6),
                    "arch_rib" => {
                        let d = (u * u + v * v).sqrt();
                        (d <= r) && (v >= -r * 0.45 || u.abs() <= r * 0.65)
                    }
                    _ => (u * u + v * v).sqrt() <= r + 0.15,
                };
                if !inside {
                    continue;
                }
                if hollow {
                    let inner_r = (r - wall_thickness).max(0.0);
                    let in_hole = match cross_section.as_str() {
                        "square" => u.abs() < inner_r && v.abs() < inner_r,
                        "diamond" => (u.abs() + v.abs()) < inner_r * 1.15,
                        _ => (u * u + v * v).sqrt() < inner_r,
                    };
                    if in_hole {
                        continue;
                    }
                }
                let wp = v3_add(p, v3_add(v3_mul(right, u), v3_mul(up_n, v)));
                world.set_id(wp[0].round() as i32, wp[1].round() as i32, wp[2].round() as i32, bid);
            }
        }

        if support_every > 0 && i > 2 && i + 2 < steps && dist_accum >= next_pillar_dist {
            next_pillar_dist += support_every as f32;
            let px = p[0].round() as i32;
            let py = (p[1] - r).round() as i32;
            let pz = p[2].round() as i32;
            for ox in -1i32..=1 {
                for oz in -1i32..=1 {
                    if ox.abs() + oz.abs() <= 1 {
                        world.ground_down(px + ox, py, pz + oz, support_id, 128);
                    }
                }
            }
        }
    }

    Ok(world.commit_tx())
}

/// --------------------------------------------------------------------------
/// P1.2: Arbitrary Euler-Angle (Yaw / Pitch / Roll) Watertight Oblique Structure Builder!
/// Breaks Minecraft's axis-aligned tyranny with 2x2x2 sub-voxel supersampling,
/// 6-connected diagonal pinhole sealing, slope-matched slab/stair anti-aliasing,
/// AND arbitrary-angle `rotate_bounds` for rotating any hand-crafted structure!
/// --------------------------------------------------------------------------
pub fn op_build_rotated(world: &mut World, args: &Value) -> Result<HashSet<(i32, i32)>, String> {
    let kind = j_str(args, "kind", "hollow_box").to_lowercase();
    let cx = j_f32(args, "cx", 0.0);
    let cz = j_f32(args, "cz", 0.0);
    let y0 = if let Some(s) = args.get("y").and_then(|v| v.as_str()) {
        if matches!(s.trim().to_lowercase().as_str(), "auto_ground" | "auto" | "ground" | "surface") {
            world.surface_y(cx.round() as i32, cz.round() as i32, None) as f32
        } else {
            64.0
        }
    } else {
        j_f32(args, "y", 64.0)
    };

    let yaw_deg = j_f32(args, "yaw", 0.0);
    let yaw = yaw_deg.to_radians();
    let pitch = j_f32(args, "pitch", 0.0).to_radians();
    let roll = j_f32(args, "roll", 0.0).to_radians();

    let w = j_f32(args, "w", 16.0).clamp(2.0, 256.0);
    let h = j_f32(args, "h", 12.0).clamp(2.0, 256.0);
    let d = j_f32(args, "d", 14.0).clamp(2.0, 256.0);
    let wall_t = j_f32(args, "thickness", 1.35).clamp(0.85, 8.0);
    let ground_skirt = j_bool(args, "ground_skirt", false);
    let watertight = j_bool(args, "watertight", true);
    let anti_alias = j_bool(args, "anti_alias", true);
    let arches_n = j_f32(args, "arches", 3.0).max(1.0);
    let hollow_c = j_bool(args, "hollow", false);

    let roof_str = j_str(args, "roof", "deepslate_tiles");
    let floor_str = j_str(args, "floor", "spruce_planks");
    let b_wall = world.palette.get_or_insert(j_str(args, "wall", j_str(args, "block", "calcite")));
    let b_trim = world.palette.get_or_insert(j_str(args, "trim", "deepslate_bricks"));
    let b_roof = world.palette.get_or_insert(roof_str);
    let b_floor = world.palette.get_or_insert(floor_str);
    let b_win = world.palette.get_or_insert(j_str(args, "window", "light_blue_stained_glass"));
    let b_roof_slab = crate::arch_geom::derive_subblock_name(roof_str, "slab")
        .map(|s| world.palette.get_or_insert(&format!("{}[type=bottom]", s)));
    let b_floor_slab = crate::arch_geom::derive_subblock_name(floor_str, "slab")
        .map(|s| world.palette.get_or_insert(&format!("{}[type=bottom]", s)));

    // Build 3x3 rotation matrix R = R_y(yaw) * R_x(pitch) * R_z(roll)
    let (cy, sy) = (yaw.cos(), yaw.sin());
    let (cp, sp) = (pitch.cos(), pitch.sin());
    let (cr, sr) = (roll.cos(), roll.sin());

    let rot = |lx: f32, ly: f32, lz: f32| -> [f32; 3] {
        let x1 = lx * cr - ly * sr;
        let y1 = lx * sr + ly * cr;
        let z1 = lz;
        let x2 = x1;
        let y2 = y1 * cp - z1 * sp;
        let z2 = y1 * sp + z1 * cp;
        let x3 = x2 * cy + z2 * sy;
        let y3 = y2;
        let z3 = -x2 * sy + z2 * cy;
        [cx + x3, y0 + y3, cz + z3]
    };

    // Exact inverse rotation R^T = R_z(-roll) * R_x(-pitch) * R_y(-yaw)
    let inv_rot = |wx: f32, wy: f32, wz: f32| -> [f32; 3] {
        let dx = wx - cx;
        let dy = wy - y0;
        let dz = wz - cz;
        let x1 = dx * cy - dz * sy;
        let y1 = dy;
        let z1 = dx * sy + dz * cy;
        let x2 = x1;
        let y2 = y1 * cp + z1 * sp;
        let z2 = -y1 * sp + z1 * cp;
        let x3 = x2 * cr + y2 * sr;
        let y3 = -x2 * sr + y2 * cr;
        let z3 = z2;
        [x3, y3, z3]
    };

    // Optional Mode: Arbitrary-Angle Watertight Rotation of ANY Existing Region (`kind == "rotate_bounds"`)!
    if kind == "rotate_bounds" {
        let Some(arr) = args.get("source_bounds").or_else(|| args.get("bounds")).and_then(|v| v.as_array()) else {
            return Err("kind='rotate_bounds' requires `source_bounds: [x0,y0,z0,x1,y1,z1]`".into());
        };
        if arr.len() < 6 {
            return Err("source_bounds must have 6 integers [x0,y0,z0,x1,y1,z1]".into());
        }
        let sx0 = arr[0].as_i64().unwrap_or(0) as i32;
        let sy0 = arr[1].as_i64().unwrap_or(64) as i32;
        let sz0 = arr[2].as_i64().unwrap_or(0) as i32;
        let sx1 = arr[3].as_i64().unwrap_or(sx0 as i64) as i32;
        let sy1 = arr[4].as_i64().unwrap_or(sy0 as i64) as i32;
        let sz1 = arr[5].as_i64().unwrap_or(sz0 as i64) as i32;
        let (bx0, bx1) = (sx0.min(sx1), sx0.max(sx1));
        let (by0, by1) = (sy0.min(sy1), sy0.max(sy1));
        let (bz0, bz1) = (sz0.min(sz1), sz0.max(sz1));
        let sw = (bx1 - bx0 + 1) as usize;
        let sh = (by1 - by0 + 1) as usize;
        let sd = (bz1 - bz0 + 1) as usize;
        if sw * sh * sd == 0 || sw * sh * sd > 500_000 {
            return Err("source_bounds volume must be between 1 and 500,000 voxels".into());
        }
        let turns_cw = ((yaw_deg / 90.0).round() as i32).rem_euclid(4);
        let mut src_grid = vec![0u16; sw * sh * sd];
        let mut rot_map: HashMap<u16, u16> = HashMap::new();
        for y in by0..=by1 {
            for z in bz0..=bz1 {
                for x in bx0..=bx1 {
                    let id = world.get_id(x, y, z);
                    if id != 0 {
                        let mapped = if turns_cw == 0 {
                            id
                        } else {
                            *rot_map.entry(id).or_insert_with(|| {
                                let spec = world.palette.vis(id).full_spec.clone();
                                let tr = crate::import_world::transform_block_spec(&spec, turns_cw, false, false);
                                world.palette.get_or_insert(&tr)
                            })
                        };
                        let idx = ((y - by0) as usize * sd + (z - bz0) as usize) * sw + (x - bx0) as usize;
                        src_grid[idx] = mapped;
                    }
                }
            }
        }
        let hsw = sw as f32 * 0.5;
        let hsd = sd as f32 * 0.5;
        let fsh = sh as f32;
        let mut min_x = f32::MAX; let mut max_x = f32::MIN;
        let mut min_y = f32::MAX; let mut max_y = f32::MIN;
        let mut min_z = f32::MAX; let mut max_z = f32::MIN;
        for &lx in &[-hsw - 1.5, hsw + 1.5] {
            for &ly in &[-1.5, fsh + 1.5] {
                for &lz in &[-hsd - 1.5, hsd + 1.5] {
                    let p = rot(lx, ly, lz);
                    min_x = min_x.min(p[0]); max_x = max_x.max(p[0]);
                    min_y = min_y.min(p[1]); max_y = max_y.max(p[1]);
                    min_z = min_z.min(p[2]); max_z = max_z.max(p[2]);
                }
            }
        }
        let ix0 = min_x.floor() as i32; let ix1 = max_x.ceil() as i32;
        let iy0 = (min_y.floor() as i32).max(world.min_y_limit);
        let iy1 = (max_y.ceil() as i32).min(world.max_y_limit);
        let iz0 = min_z.floor() as i32; let iz1 = max_z.ceil() as i32;
        let sample_src = |lx: f32, ly: f32, lz: f32| -> u16 {
            let sx = (lx + hsw).floor() as isize;
            let sy = ly.floor() as isize;
            let sz = (lz + hsd).floor() as isize;
            if sx < 0 || sy < 0 || sz < 0 || sx >= sw as isize || sy >= sh as isize || sz >= sd as isize {
                return 0;
            }
            src_grid[(sy as usize * sd + sz as usize) * sw + sx as usize]
        };
        let mut buf: HashMap<(i32, i32, i32), u16> = HashMap::new();
        let offsets: &[[f32; 3]] = if watertight {
            &[[0.0, 0.0, 0.0], [-0.26, 0.0, -0.26], [0.26, 0.0, -0.26], [-0.26, 0.0, 0.26], [0.26, 0.0, 0.26]]
        } else {
            &[[0.0, 0.0, 0.0]]
        };
        for wy in iy0..=iy1 {
            for wz in iz0..=iz1 {
                for wx in ix0..=ix1 {
                    let mut chosen = 0u16;
                    for &[ox, oy, oz] in offsets {
                        let [lx, ly, lz] = inv_rot(wx as f32 + ox, wy as f32 + oy, wz as f32 + oz);
                        let sid = sample_src(lx, ly, lz);
                        if sid != 0 {
                            chosen = sid;
                            break;
                        }
                    }
                    if chosen != 0 {
                        buf.insert((wx, wy, wz), chosen);
                    }
                }
            }
        }
        // Clear source if `move_source: true`
        let move_src = j_bool(args, "move_source", false);
        world.begin_tx("rotate_bounds_watertight", buf.len() > 20_000);
        if move_src {
            for y in by0..=by1 {
                for z in bz0..=bz1 {
                    for x in bx0..=bx1 {
                        if world.get_id(x, y, z) != 0 {
                            world.set_id(x, y, z, 0);
                        }
                    }
                }
            }
        }
        for ((wx, wy, wz), id) in buf {
            world.set_id(wx, wy, wz, id);
        }
        return Ok(world.commit_tx());
    }

    let hw = w * 0.5;
    let hd = d * 0.5;
    let roof_extra_h = if kind == "pitched_hall" { j_f32(args, "roof_h", (w * 0.35).clamp(4.0, 18.0)) } else { 0.0 };
    let total_h = h + roof_extra_h;
    // Compute world-space AABB from 8 local corners
    let mut min_x = f32::MAX;
    let mut max_x = f32::MIN;
    let mut min_y = f32::MAX;
    let mut max_y = f32::MIN;
    let mut min_z = f32::MAX;
    let mut max_z = f32::MIN;
    for &lx in &[-hw - 2.0, hw + 2.0] {
        for &ly in &[-2.0, total_h + 2.0] {
            for &lz in &[-hd - 2.0, hd + 2.0] {
                let p = rot(lx, ly, lz);
                min_x = min_x.min(p[0]);
                max_x = max_x.max(p[0]);
                min_y = min_y.min(p[1]);
                max_y = max_y.max(p[1]);
                min_z = min_z.min(p[2]);
                max_z = max_z.max(p[2]);
            }
        }
    }

    let ix0 = min_x.floor() as i32;
    let ix1 = max_x.ceil() as i32;
    let iy0 = (min_y.floor() as i32).max(world.min_y_limit);
    let iy1 = (max_y.ceil() as i32).min(world.max_y_limit);
    let iz0 = min_z.floor() as i32;
    let iz1 = max_z.ceil() as i32;
    let vol = ((ix1 - ix0 + 1) as i64 * (iy1 - iy0 + 1) as i64 * (iz1 - iz0 + 1) as i64).max(0);
    if vol > 8_000_000 {
        return Err(format!("Rotated bounding volume too large ({} voxels; max 8M)", vol));
    }

    // Pure point-sampling evaluator returning `Option<u16>` (Some(0) = explicit interior carve, Some(id) = solid, None = exterior)
    let eval_local = |lx: f32, ly: f32, lz: f32| -> Option<u16> {
        match kind.as_str() {
            "box" | "solid_box" => {
                if lx.abs() <= hw && ly >= 0.0 && ly <= h && lz.abs() <= hd {
                    Some(b_wall)
                } else {
                    None
                }
            }
            "hollow_box" | "hall" => {
                if lx.abs() <= hw && ly >= 0.0 && ly <= h && lz.abs() <= hd {
                    let on_x = lx.abs() >= hw - wall_t;
                    let on_z = lz.abs() >= hd - wall_t;
                    let on_y0 = ly <= wall_t;
                    let on_y1 = ly >= h - wall_t;
                    if on_x && on_z {
                        Some(b_trim)
                    } else if on_y0 {
                        Some(b_floor)
                    } else if on_y1 {
                        Some(b_trim)
                    } else if on_x || on_z {
                        let span_u = if on_x { lz } else { lx };
                        let bay = ((span_u + 1000.0) % 5.0) - 2.5;
                        if bay.abs() <= 0.85 && ly >= 2.2 && ly <= h - 2.2 {
                            Some(b_win)
                        } else {
                            Some(b_wall)
                        }
                    } else {
                        Some(0)
                    }
                } else {
                    None
                }
            }
            "pitched_hall" => {
                // Complete oblique hall + arched windows + watertight pitched roof!
                if lx.abs() <= hw + 1.5 && lz.abs() <= hd + 1.5 && ly >= 0.0 && ly <= total_h + 1.2 {
                    let roof_y = h + roof_extra_h * (1.0 - (lx.abs() / (hw + 1.4)).clamp(0.0, 1.0));
                    if ly >= h - 0.3 && ly <= roof_y + wall_t * 0.65 && ly >= roof_y - wall_t * 0.85 {
                        let is_eave = lz.abs() >= hd + 0.3 || lx.abs() <= 0.9 || lx.abs() >= hw + 0.5;
                        if is_eave {
                            Some(b_trim)
                        } else if anti_alias && (roof_y - ly) > 0.15 && (roof_y - ly) < 0.62 {
                            Some(b_roof_slab.unwrap_or(b_roof))
                        } else {
                            Some(b_roof)
                        }
                    } else if lx.abs() <= hw && lz.abs() <= hd && ly < roof_y {
                        let on_x = lx.abs() >= hw - wall_t;
                        let on_z = lz.abs() >= hd - wall_t;
                        let on_y0 = ly <= wall_t;
                        if on_y0 {
                            Some(b_floor)
                        } else if on_x && on_z && ly <= h {
                            Some(b_trim)
                        } else if (on_x && ly <= h) || on_z {
                            let span_u = if on_x { lz } else { lx };
                            let bay = ((span_u + 1000.0) % 5.0) - 2.5;
                            if bay.abs() <= 0.85 && ly >= 2.2 && ly <= h - 2.0 {
                                Some(b_win)
                            } else {
                                Some(b_wall)
                            }
                        } else {
                            Some(0)
                        }
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            "gable_roof" => {
                if lx.abs() <= hw + 1.2 && lz.abs() <= hd + 1.2 && ly >= -0.3 && ly <= h + 1.2 {
                    let roof_y = h * (1.0 - (lx.abs() / (hw + 1.1)).clamp(0.0, 1.0));
                    if (ly - roof_y).abs() <= wall_t * 0.92 {
                        if lz.abs() >= hd - 0.15 || lx.abs() <= 0.9 {
                            Some(b_trim)
                        } else if anti_alias && (roof_y - ly) > 0.18 && (roof_y - ly) < 0.62 {
                            Some(b_roof_slab.unwrap_or(b_roof))
                        } else {
                            Some(b_roof)
                        }
                    } else if ly < roof_y && lz.abs() >= hd - wall_t && lx.abs() <= hw {
                        Some(b_wall)
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            "arch_wall" => {
                if lx.abs() <= hw && ly >= 0.0 && ly <= h && lz.abs() <= wall_t * 0.72 {
                    let bay_w = (w / arches_n).max(4.0);
                    let u = ((lx + hw) % bay_w) - bay_w * 0.5;
                    let arch_r = bay_w * 0.34;
                    let arch_cy = (h - arch_r - 1.5).max(2.0);
                    let in_opening = u.abs() < arch_r
                        && (ly < arch_cy || (u * u + (ly - arch_cy).powi(2)).sqrt() < arch_r);
                    if in_opening {
                        Some(0)
                    } else if ly >= h - 1.2 || ly <= 1.0 {
                        Some(b_trim)
                    } else {
                        Some(b_wall)
                    }
                } else {
                    None
                }
            }
            "cylinder" | "pillar" => {
                let rx = hw.max(1.0);
                let rz = hd.max(1.0);
                let r_norm = ((lx / rx).powi(2) + (lz / rz).powi(2)).sqrt();
                if ly >= 0.0 && ly <= h && r_norm <= 1.0 {
                    if hollow_c && r_norm < (1.0 - wall_t / rx.min(rz)).max(0.0) && ly > 1.0 && ly < h - 1.0 {
                        Some(0)
                    } else if ly <= 1.0 || ly >= h - 1.0 {
                        Some(b_trim)
                    } else {
                        Some(b_wall)
                    }
                } else {
                    None
                }
            }
            "octahedron" | "crystal" => {
                let ny = (ly - h * 0.5) / (h * 0.5).max(1.0);
                let d_oct = (lx.abs() / hw.max(1.0)) + (lz.abs() / hd.max(1.0)) + ny.abs();
                if d_oct <= 1.0 {
                    Some(if d_oct >= 0.86 { b_trim } else { b_wall })
                } else {
                    None
                }
            }
            "bridge_span" => {
                if lx.abs() <= hw && lz.abs() <= hd && ly >= -4.0 && ly <= h {
                    let arch = 4.0 * (1.0 - (lx / hw).powi(2)).max(0.0) * (h * 0.45);
                    if ly >= arch - 1.5 && ly <= arch + 0.8 {
                        Some(b_floor)
                    } else if lz.abs() >= hd - 1.0 && ly > arch + 0.8 && ly <= arch + 2.2 {
                        Some(b_trim)
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            "stair_flight" => {
                if lx.abs() <= hw && lz.abs() <= hd && ly >= 0.0 && ly <= h + 2.5 {
                    let t = ((lz + hd) / d.max(1.0)).clamp(0.0, 1.0);
                    let step_y = t * h;
                    if ly <= step_y && ly >= step_y - 2.0 {
                        if anti_alias && (step_y - ly) < 0.52 {
                            Some(b_floor_slab.unwrap_or(b_floor))
                        } else {
                            Some(b_floor)
                        }
                    } else if lx.abs() >= hw - 0.9 && ly > step_y && ly <= step_y + 1.5 {
                        Some(b_trim)
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            _ => {
                if lx.abs() <= hw && ly >= 0.0 && ly <= h && lz.abs() <= hd {
                    Some(b_wall)
                } else {
                    None
                }
            }
        }
    };

    // 2x2x2 watertight supersampling offsets (center first, then 4 horizontal + 4 vertical octants)
    const SUB_OFFSETS: [[f32; 3]; 9] = [
        [0.0, 0.0, 0.0],
        [-0.28, 0.0, -0.28],
        [0.28, 0.0, -0.28],
        [-0.28, 0.0, 0.28],
        [0.28, 0.0, 0.28],
        [0.0, -0.26, 0.0],
        [0.0, 0.26, 0.0],
        [-0.26, 0.24, 0.26],
        [0.26, -0.24, -0.26],
    ];

    // Rasterize into compact 3D local buffer so we can run 6-connected diagonal pinhole sealing cleanly!
    let gw = (ix1 - ix0 + 1) as usize;
    let gh = (iy1 - iy0 + 1) as usize;
    let gd = (iz1 - iz0 + 1) as usize;
    // State encoding: None = untouched exterior, Some(0) = interior air carve, Some(id) = solid voxel
    let mut grid: Vec<Option<u16>> = vec![None; gw * gh * gd];

    for wx in ix0..=ix1 {
        let lx_i = (wx - ix0) as usize;
        for wz in iz0..=iz1 {
            let lz_i = (wz - iz0) as usize;
            for wy in iy0..=iy1 {
                let ly_i = (wy - iy0) as usize;
                let center_p = inv_rot(wx as f32, wy as f32, wz as f32);
                let mut res = eval_local(center_p[0], center_p[1], center_p[2]);

                // If watertight supersampling is active and center landed on air/exterior,
                // probe sub-voxel corners so thin diagonal walls/roofs NEVER crack open!
                if watertight && !matches!(res, Some(id) if id != 0) {
                    let mut solid_hits = 0u8;
                    let mut chosen = 0u16;
                    for &[ox, oy, oz] in &SUB_OFFSETS[1..] {
                        let sp = inv_rot(wx as f32 + ox, wy as f32 + oy, wz as f32 + oz);
                        if let Some(id) = eval_local(sp[0], sp[1], sp[2]) {
                            if id != 0 {
                                solid_hits += 1;
                                // Prefer structural trim/wall/roof over glass on seam overlaps
                                if chosen == 0 || id == b_trim || (chosen == b_win && id != b_win) {
                                    chosen = id;
                                }
                            }
                        }
                    }
                    // 2+ sub-samples hitting solid guarantees continuous 6-connected angled wall/roof!
                    if solid_hits >= 2 {
                        res = Some(chosen);
                    }
                }
                grid[(ly_i * gd + lz_i) * gw + lx_i] = res;
            }
        }
    }

    // 6-Connected Diagonal Pinhole Sealing Pass:
    // Any interior air cell (`Some(0)`) directly 6-adjacent to untouched exterior (`None`) on a hollow
    // angled shell (except intentional arch openings!) is sealed with the adjacent solid material!
    if watertight && matches!(kind.as_str(), "hollow_box" | "hall" | "pitched_hall" | "gable_roof") {
        let mut seals: Vec<(usize, u16)> = Vec::new();
        for ly_i in 1..gh.saturating_sub(1) {
            for lz_i in 1..gd.saturating_sub(1) {
                for lx_i in 1..gw.saturating_sub(1) {
                    let idx = (ly_i * gd + lz_i) * gw + lx_i;
                    if grid[idx] == Some(0) {
                        let nbs = [
                            grid[(ly_i * gd + lz_i) * gw + (lx_i - 1)],
                            grid[(ly_i * gd + lz_i) * gw + (lx_i + 1)],
                            grid[(ly_i * gd + (lz_i - 1)) * gw + lx_i],
                            grid[(ly_i * gd + (lz_i + 1)) * gw + lx_i],
                            grid[((ly_i - 1) * gd + lz_i) * gw + lx_i],
                            grid[((ly_i + 1) * gd + lz_i) * gw + lx_i],
                        ];
                        let touches_ext = nbs.iter().any(|n| n.is_none());
                        if touches_ext {
                            let adj_solid = nbs
                                .iter()
                                .filter_map(|&n| n.filter(|&id| id != 0))
                                .next()
                                .unwrap_or(b_wall);
                            seals.push((idx, adj_solid));
                        }
                    }
                }
            }
        }
        for (idx, id) in seals {
            grid[idx] = Some(id);
        }
    }

    world.begin_tx(&format!("build_rotated({})", kind), vol > 80_000);
    for wx in ix0..=ix1 {
        let lx_i = (wx - ix0) as usize;
        for wz in iz0..=iz1 {
            let lz_i = (wz - iz0) as usize;
            let mut base_placed = false;
            for wy in iy0..=iy1 {
                let ly_i = (wy - iy0) as usize;
                if let Some(id) = grid[(ly_i * gd + lz_i) * gw + lx_i] {
                    world.set_id(wx, wy, wz, id);
                    if ground_skirt && !base_placed && id != 0 {
                        let [_, ly, _] = inv_rot(wx as f32, wy as f32, wz as f32);
                        if ly <= 1.2 {
                            base_placed = true;
                            world.ground_down(wx, wy, wz, b_trim, 32);
                        }
                    }
                }
            }
        }
    }
    Ok(world.commit_tx())
}

/// --------------------------------------------------------------------------
/// P1.3: Non-Destructive Terrain Sculpting & Strata/Biome Painting Brush!
/// Modes: raise, lower, smooth, erode, ridge, flatten, paint_strata, paint_snow
/// --------------------------------------------------------------------------
pub fn op_terrain_brush(world: &mut World, args: &Value) -> Result<HashSet<(i32, i32)>, String> {
    let mode = j_str(args, "mode", "raise").to_lowercase();
    let cx = j_i32(args, "cx", 0);
    let cz = j_i32(args, "cz", 0);
    let radius = j_i32(args, "radius", 32).clamp(2, 512);
    let strength = j_f32(args, "strength", 10.0).clamp(0.5, 256.0);
    let target_y = j_i32(args, "target_y", world.surface_y(cx, cz, None).max(64));
    let water_y = j_i32(args, "water_y", 62);
    let seed = j_i32(args, "seed", 2026) as u32;
    let biome_opt = args.get("biome").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty());

    let id_top = world.palette.get_or_insert(j_str(args, "top", "grass_block"));
    let id_sub = world.palette.get_or_insert(j_str(args, "sub", "dirt"));
    let id_rock = world.palette.get_or_insert(j_str(args, "rock", "stone"));
    let id_cliff = world.palette.get_or_insert(j_str(args, "cliff", "andesite"));
    let id_snow = world.palette.get_or_insert(j_str(args, "snow", "snow_block"));
    let id_water = world.palette.get_or_insert("water");
    let biome_id_opt = biome_opt.map(|b| world.get_or_insert_biome(b));

    let span = (radius * 2 + 1) as usize;
    let x0 = cx - radius;
    let z0 = cz - radius;

    // Sample existing terrain heightmap cleanly
    let mut hm = vec![0i32; span * span];
    let mut exists = vec![false; span * span];
    for dz in 0..span {
        let wz = z0 + dz as i32;
        for dx in 0..span {
            let wx = x0 + dx as i32;
            let sy = world.surface_y(wx, wz, None);
            if sy > 0 || world.get_id(wx, 0, wz) != 0 {
                hm[dz * span + dx] = sy;
                exists[dz * span + dx] = true;
            } else {
                hm[dz * span + dx] = water_y - 2;
            }
        }
    }

    let mut new_hm = hm.clone();
    let rf = radius as f32;

    for dz in 0..span {
        let wz = z0 + dz as i32;
        for dx in 0..span {
            let wx = x0 + dx as i32;
            let dist = (((wx - cx) * (wx - cx) + (wz - cz) * (wz - cz)) as f32).sqrt();
            if dist > rf {
                continue;
            }
            let falloff = 1.0 - smoothstep(0.0, rf, dist);
            let idx = dz * span + dx;
            let cur_h = hm[idx] as f32;

            let updated = match mode.as_str() {
                "raise" => {
                    let n = 0.72 + 0.56 * fbm2(wx as f32, wz as f32, seed);
                    cur_h + strength * falloff * n
                }
                "lower" => {
                    let n = 0.75 + 0.50 * fbm2(wx as f32, wz as f32, seed + 11);
                    cur_h - strength * falloff * n
                }
                "ridge" => {
                    let r = ridged2(wx as f32, wz as f32, seed + 23);
                    cur_h + strength * falloff * (0.25 + 1.15 * r * r)
                }
                "flatten" => cur_h + (target_y as f32 - cur_h) * falloff,
                "smooth" => {
                    let mut acc = 0.0f32;
                    let mut cnt = 0.0f32;
                    let kr = 3i32;
                    for oz in -kr..=kr {
                        let nz = dz as i32 + oz;
                        if nz < 0 || nz >= span as i32 { continue; }
                        for ox in -kr..=kr {
                            let nx = dx as i32 + ox;
                            if nx < 0 || nx >= span as i32 { continue; }
                            acc += hm[nz as usize * span + nx as usize] as f32;
                            cnt += 1.0;
                        }
                    }
                    let avg = if cnt > 0.0 { acc / cnt } else { cur_h };
                    cur_h + (avg - cur_h) * (falloff * (strength / 10.0).clamp(0.15, 1.0))
                }
                "erode" => {
                    // Thermal + hydraulic gully erosion: carves steep ridges into natural gullies & deposits talus below!
                    let hx = hm[dz * span + dx.saturating_sub(1)] as f32;
                    let hz = hm[dz.saturating_sub(1) * span + dx] as f32;
                    let slope = (cur_h - hx).abs().max((cur_h - hz).abs());
                    let gully = (1.0 - (2.0 * value_noise2(wx as f32, wz as f32, 14.0, seed + 41) - 1.0).abs()).powi(2);
                    cur_h - falloff * strength * 0.45 * gully * (0.4 + slope * 0.25)
                }
                _ => cur_h, // paint_strata / paint_snow preserve height
            };
            new_hm[idx] = (updated.round() as i32).clamp(world.min_y_limit + 2, world.max_y_limit - 4);
        }
    }

    world.begin_tx(&format!("terrain_brush({})", mode), span * span > 4000);
    for dz in 0..span {
        let wz = z0 + dz as i32;
        for dx in 0..span {
            let wx = x0 + dx as i32;
            let dist = (((wx - cx) * (wx - cx) + (wz - cz) * (wz - cz)) as f32).sqrt();
            if dist > rf {
                continue;
            }
            let idx = dz * span + dx;
            let old_h = hm[idx];
            let h = new_hm[idx];
            let hx = new_hm[dz * span + dx.saturating_sub(1)];
            let hz = new_hm[dz.saturating_sub(1) * span + dx];
            let slope = (h - hx).abs().max((h - hz).abs());

            if let Some(bid_b) = biome_id_opt {
                world.set_biome(wx, wz, bid_b);
            }

            if mode == "paint_snow" {
                let n = fbm2(wx as f32, wz as f32, seed + 77);
                if exists[idx] && h > water_y && (slope <= 2 || n > 0.52) {
                    world.set_id(wx, h, wz, id_snow);
                }
                continue;
            }
            if mode == "paint_strata" {
                if exists[idx] {
                    // Anti-zebra-stripe warped geological rock painting!
                    let warp = (fbm2(wx as f32, wz as f32, seed + 91) - 0.5) * 18.0;
                    let b_surf = if slope >= 2 {
                        if ((h as f32 + warp) as i32).rem_euclid(11) < 5 { id_cliff } else { id_rock }
                    } else {
                        id_top
                    };
                    world.set_id(wx, h, wz, b_surf);
                    for d_i in 1..=3 {
                        if h - d_i >= world.min_y_limit {
                            let cur = world.get_id(wx, h - d_i, wz);
                            if cur != 0 && cur != id_water {
                                world.set_id(wx, h - d_i, wz, if slope >= 2 { id_rock } else { id_sub });
                            }
                        }
                    }
                }
                continue;
            }

            // Height-modifying brush modes
            if h < old_h {
                for y in (h + 1)..=old_h {
                    world.set_id(wx, y, wz, if y <= water_y { id_water } else { 0 });
                }
            } else if h > old_h {
                let y_bot = if exists[idx] { old_h } else { (h - 14).max(world.min_y_limit + 1) };
                for y in y_bot..=h {
                    let b = if y == h {
                        if slope >= 2 { id_cliff } else { id_top }
                    } else if y >= h - 3 && slope <= 2 {
                        id_sub
                    } else {
                        id_rock
                    };
                    world.set_id(wx, y, wz, b);
                }
            }
        }
    }
    Ok(world.commit_tx())
}

/// --------------------------------------------------------------------------
/// P1.4: In-Session Voxel Template Engine (Copy / Paste / Mirror / Rotate / Ground-Snap!)
/// --------------------------------------------------------------------------
pub fn op_template(world: &mut World, args: &Value) -> Result<(serde_json::Value, HashSet<(i32, i32)>), String> {
    let action = j_str(args, "action", "list").to_lowercase();
    match action.as_str() {
        "list" => {
            let list: Vec<serde_json::Value> = world
                .templates
                .values()
                .map(|t| {
                    serde_json::json!({
                        "name": t.name,
                        "size": [t.w, t.h, t.d],
                        "blocks": t.voxels.len()
                    })
                })
                .collect();
            Ok((serde_json::json!({ "ok": true, "templates": list }), HashSet::new()))
        }
        "delete" => {
            let name = j_str(args, "name", "").trim().to_string();
            let removed = world.templates.remove(&name).is_some();
            Ok((serde_json::json!({ "ok": removed, "deleted": name }), HashSet::new()))
        }
        "copy" => {
            let name = j_str(args, "name", "").trim().to_string();
            if name.is_empty() {
                return Err("template copy requires 'name'".into());
            }
            let x0 = j_i32(args, "x0", 0);
            let y0 = j_i32(args, "y0", 64);
            let z0 = j_i32(args, "z0", 0);
            let x1 = j_i32(args, "x1", x0);
            let y1 = j_i32(args, "y1", y0);
            let z1 = j_i32(args, "z1", z0);
            let (xa, xb) = (x0.min(x1), x0.max(x1));
            let (ya, yb) = (y0.min(y1), y0.max(y1));
            let (za, zb) = (z0.min(z1), z0.max(z1));
            let include_air = j_bool(args, "include_air", false);
            let vol = ((xb - xa + 1) as i64 * (yb - ya + 1) as i64 * (zb - za + 1) as i64).max(0);
            if vol > 2_000_000 {
                return Err(format!("Template copy volume too large ({} voxels; max 2M)", vol));
            }
            let mut voxels = Vec::new();
            for y in ya..=yb {
                for z in za..=zb {
                    for x in xa..=xb {
                        let id = world.get_id(x, y, z);
                        if id != 0 || include_air {
                            voxels.push((x - xa, y - ya, z - za, id));
                        }
                    }
                }
            }
            let tmpl = VoxelTemplate {
                name: name.clone(),
                w: xb - xa + 1,
                h: yb - ya + 1,
                d: zb - za + 1,
                voxels,
            };
            let cnt = tmpl.voxels.len();
            let sz = [tmpl.w, tmpl.h, tmpl.d];
            world.templates.insert(name.clone(), tmpl);
            Ok((
                serde_json::json!({ "ok": true, "copied": name, "size": sz, "blocks": cnt }),
                HashSet::new(),
            ))
        }
        "paste" => {
            let name = j_str(args, "name", "").trim().to_string();
            let tmpl = world
                .templates
                .get(&name)
                .cloned()
                .ok_or_else(|| format!("Template '{}' not found", name))?;
            let rotate_deg = j_i32(args, "rotate_y", 0);
            let turns = (rotate_deg / 90).rem_euclid(4);
            let mirror_x = j_bool(args, "mirror_x", false);
            let mirror_z = j_bool(args, "mirror_z", false);
            let auto_ground = j_bool(args, "auto_ground", false);
            let skip_air = j_bool(args, "skip_air", true);

            // Build placement positions list (supports single {x,y,z} OR batch positions: [[x,y,z], ...])
            let mut targets: Vec<(i32, i32, i32, i32)> = Vec::new();
            if let Some(arr) = args.get("positions").and_then(|v| v.as_array()) {
                for item in arr {
                    if let Some(a) = item.as_array() {
                        if a.len() >= 3 {
                            let rot_i = if a.len() >= 4 {
                                (a[3].as_i64().unwrap_or(rotate_deg as i64) as i32 / 90).rem_euclid(4)
                            } else {
                                turns
                            };
                            targets.push((
                                a[0].as_i64().unwrap_or(0) as i32,
                                a[1].as_i64().unwrap_or(64) as i32,
                                a[2].as_i64().unwrap_or(0) as i32,
                                rot_i,
                            ));
                        }
                    } else if let Some(obj) = item.as_object() {
                        let tx = obj.get("x").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                        let ty = obj.get("y").and_then(|v| v.as_i64()).unwrap_or(64) as i32;
                        let tz = obj.get("z").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                        let tr = (obj.get("rotate_y").and_then(|v| v.as_i64()).unwrap_or(rotate_deg as i64) as i32 / 90)
                            .rem_euclid(4);
                        targets.push((tx, ty, tz, tr));
                    }
                }
            }
            if targets.is_empty() {
                targets.push((j_i32(args, "x", 0), j_i32(args, "y", 64), j_i32(args, "z", 0), turns));
            }

            let total_ops = tmpl.voxels.len() * targets.len();
            world.begin_tx(&format!("template_paste({})", name), total_ops > 60_000);
            let mut placed = 0usize;

            // Pre-build rotated block ID remaps per 90-deg turn!
            let mut rot_maps: [HashMap<u16, u16>; 4] = [
                HashMap::new(),
                HashMap::new(),
                HashMap::new(),
                HashMap::new(),
            ];
            for &(tx, ty_raw, tz, tr) in &targets {
                let ty = if auto_ground {
                    world.surface_y(tx, tz, None)
                } else {
                    ty_raw
                };
                for &(vx0, vy, vz0, old_id) in &tmpl.voxels {
                    if skip_air && old_id == 0 {
                        continue;
                    }
                    let mut rx = if mirror_x { tmpl.w - 1 - vx0 } else { vx0 };
                    let mut rz = if mirror_z { tmpl.d - 1 - vz0 } else { vz0 };
                    let (rw, rd) = (tmpl.w, tmpl.d);
                    let (fx, fz) = match tr {
                        1 => (rd - 1 - rz, rx),
                        2 => (rw - 1 - rx, rd - 1 - rz),
                        3 => (rz, rw - 1 - rx),
                        _ => (rx, rz),
                    };
                    let _ = (&mut rx, &mut rz);
                    let bid = if (tr == 0 && !mirror_x && !mirror_z) || old_id == 0 {
                        old_id
                    } else if let Some(&mapped) = rot_maps[tr as usize].get(&old_id) {
                        mapped
                    } else {
                        let spec = world.palette.vis(old_id).full_spec.clone();
                        let rot_s = crate::import_world::transform_block_spec(&spec, tr, mirror_x, mirror_z);
                        let nid = world.palette.get_or_insert(&rot_s);
                        rot_maps[tr as usize].insert(old_id, nid);
                        nid
                    };
                    world.set_id(tx + fx, ty + vy, tz + fz, bid);
                    placed += 1;
                }
            }
            let dirty = world.commit_tx();
            Ok((
                serde_json::json!({
                    "ok": true,
                    "pasted": name,
                    "instances": targets.len(),
                    "blocks_placed": placed,
                    "dirty_chunks": dirty.len()
                }),
                dirty,
            ))
        }
        _ => Err(format!("Unknown template action '{}'; use copy|paste|list|delete", action)),
    }
}

/// --------------------------------------------------------------------------
/// P2.1: Multi-Biome Painter (`ouranos_set_biome`)
/// --------------------------------------------------------------------------
pub fn op_set_biome(world: &mut World, args: &Value) -> Result<(serde_json::Value, HashSet<(i32, i32)>), String> {
    let biome_s = j_str(args, "biome", "minecraft:plains");
    let bid = world.get_or_insert_biome(biome_s);
    let shape = j_str(args, "shape", "circle").to_lowercase();
    let mut touched_cells = 0usize;

    world.begin_tx(&format!("set_biome({})", biome_s), false);
    if shape == "box" {
        let x0 = j_i32(args, "x0", -32);
        let x1 = j_i32(args, "x1", 32);
        let z0 = j_i32(args, "z0", -32);
        let z1 = j_i32(args, "z1", 32);
        let (xa, xb) = (x0.min(x1), x0.max(x1));
        let (za, zb) = (z0.min(z1), z0.max(z1));
        let mut z = za;
        while z <= zb {
            let mut x = xa;
            while x <= xb {
                world.set_biome(x, z, bid);
                touched_cells += 1;
                x += 4;
            }
            z += 4;
        }
    } else {
        let cx = j_i32(args, "cx", 0);
        let cz = j_i32(args, "cz", 0);
        let r = j_i32(args, "radius", 64).clamp(4, 2048);
        let r2 = (r as i64) * (r as i64);
        let mut z = cz - r;
        while z <= cz + r {
            let mut x = cx - r;
            while x <= cx + r {
                let dx = (x - cx) as i64;
                let dz = (z - cz) as i64;
                if dx * dx + dz * dz <= r2 {
                    world.set_biome(x, z, bid);
                    touched_cells += 1;
                }
                x += 4;
            }
            z += 4;
        }
    }
    let dirty = world.commit_tx();

    Ok((
        serde_json::json!({
            "ok": true,
            "biome": world.biome_name(bid),
            "biome_id": bid,
            "cells_painted": touched_cells,
            "dirty_chunks": dirty.len()
        }),
        dirty,
    ))
}

/// --------------------------------------------------------------------------
/// P1.5: Embedded Sandboxed Rhai Voxel Sculpting Engine (`ouranos_eval_sculpt`)
/// Zero OS/FS/network access, hard op budget, atomic commit & Undo/Redo!
/// --------------------------------------------------------------------------
#[derive(Clone)]
enum ScriptCmd {
    Set(i32, i32, i32, String),
    Fill(i32, i32, i32, i32, i32, i32, String),
    Sphere(f32, f32, f32, f32, String, bool),
    Ellipsoid(f32, f32, f32, f32, f32, f32, String, bool),
    Line(f32, f32, f32, f32, f32, f32, f32, String),
    Cylinder(f32, i32, f32, f32, i32, String, bool),
    Cone(f32, i32, f32, f32, f32, i32, String, bool),
    Arch(f32, f32, f32, f32, f32, f32, f32, f32, String),
    GroundDown(i32, i32, i32, String, i32),
    SetBiome(i32, i32, String),
}

struct ScriptState {
    cmds: Vec<ScriptCmd>,
    overlay: HashMap<(i32, i32, i32), String>,
    est_blocks: usize,
    logs: Vec<String>,
    aborted: Option<String>,
}

const MAX_SCRIPT_EST_BLOCKS: usize = 4_000_000;

#[derive(Debug, Clone, Serialize)]
pub struct EvalSculptReport {
    pub ok: bool,
    pub label: String,
    pub commands_executed: usize,
    pub blocks_written: usize,
    pub dirty_chunks: usize,
    pub logs: Vec<String>,
    pub result_value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subvoxel_stats: Option<crate::subvoxel::SubVoxelCompileStats>,
}

pub fn op_eval_sculpt(
    world_arc: &Arc<RwLock<World>>,
    args: &Value,
    caller_agent: Option<&str>,
) -> Result<(EvalSculptReport, HashSet<(i32, i32)>), String> {
    let code = args
        .get("code")
        .or_else(|| args.get("script"))
        .and_then(|v| v.as_str())
        .ok_or("ouranos_eval_sculpt requires 'code' (Rhai script string)")?;
    let label = j_str(args, "label", "rhai_sculpt").to_string();
    let max_ops = args
        .get("max_operations")
        .and_then(|v| v.as_u64())
        .unwrap_or(5_000_000)
        .clamp(10_000, 15_000_000);
    let subvoxel_scale = args
        .get("subvoxel_scale")
        .and_then(|v| v.as_i64())
        .map(|v| match v {
            4 => 4i32,
            2 => 2i32,
            _ => 1i32,
        })
        .unwrap_or(1);
    let sv_origin: [i32; 3] = args
        .get("origin")
        .and_then(|v| v.as_array())
        .and_then(|a| {
            if a.len() == 3 {
                Some([
                    a[0].as_i64().unwrap_or(0) as i32,
                    a[1].as_i64().unwrap_or(0) as i32,
                    a[2].as_i64().unwrap_or(0) as i32,
                ])
            } else {
                None
            }
        })
        .unwrap_or([0, 0, 0]);

    let state = Arc::new(Mutex::new(ScriptState {
        cmds: Vec::with_capacity(2048),
        overlay: HashMap::new(),
        est_blocks: 0,
        logs: Vec::new(),
        aborted: None,
    }));

    let mut engine = Engine::new();
    engine.set_max_operations(max_ops);
    engine.set_max_expr_depths(64, 32);
    engine.set_max_call_levels(32);
    engine.set_max_string_size(65_536);
    engine.set_max_array_size(65_536);
    engine.set_max_map_size(16_384);

    // Voxel write commands
    {
        let st = state.clone();
        engine.register_fn("set", move |x: i64, y: i64, z: i64, blk: &str| {
            let mut g = st.lock().unwrap();
            if g.est_blocks >= MAX_SCRIPT_EST_BLOCKS {
                g.aborted = Some("Exceeded max 2.5M blocks budget in single eval_sculpt call".into());
                return;
            }
            g.est_blocks += 1;
            let bs = blk.to_string();
            g.overlay.insert((x as i32, y as i32, z as i32), bs.clone());
            g.cmds.push(ScriptCmd::Set(x as i32, y as i32, z as i32, bs));
        });
    }
    {
        let st = state.clone();
        engine.register_fn(
            "fill",
            move |x0: i64, y0: i64, z0: i64, x1: i64, y1: i64, z1: i64, blk: &str| {
                let mut g = st.lock().unwrap();
                let vol = ((x1 - x0).abs() + 1) * ((y1 - y0).abs() + 1) * ((z1 - z0).abs() + 1);
                if g.est_blocks + vol as usize > MAX_SCRIPT_EST_BLOCKS {
                    g.aborted = Some("Exceeded max 4M blocks budget in fill()".into());
                    return;
                }
                g.est_blocks += vol as usize;
                let bs = blk.to_string();
                // Sync modest fills into overlay so `get(x,y,z)` inside the same script sees filled blocks!
                if vol <= 40_000 && g.overlay.len() + (vol as usize) <= 250_000 {
                    let (xa, xb) = ((x0 as i32).min(x1 as i32), (x0 as i32).max(x1 as i32));
                    let (ya, yb) = ((y0 as i32).min(y1 as i32), (y0 as i32).max(y1 as i32));
                    let (za, zb) = ((z0 as i32).min(z1 as i32), (z0 as i32).max(z1 as i32));
                    for x in xa..=xb {
                        for y in ya..=yb {
                            for z in za..=zb {
                                g.overlay.insert((x, y, z), bs.clone());
                            }
                        }
                    }
                }
                g.cmds.push(ScriptCmd::Fill(
                    x0 as i32, y0 as i32, z0 as i32, x1 as i32, y1 as i32, z1 as i32, bs,
                ));
            },
        );
    }
    {
        let st = state.clone();
        engine.register_fn("sphere", move |cx: f64, cy: f64, cz: f64, r: f64, blk: &str| {
            let mut g = st.lock().unwrap();
            let rf = (r as f32).clamp(0.5, 96.0);
            let vol = (4.2 * rf * rf * rf) as usize;
            if g.est_blocks + vol > MAX_SCRIPT_EST_BLOCKS {
                g.aborted = Some("Exceeded max 2.5M blocks budget in sphere()".into());
                return;
            }
            g.est_blocks += vol;
            g.cmds.push(ScriptCmd::Sphere(cx as f32, cy as f32, cz as f32, rf, blk.to_string(), false));
        });
    }
    {
        let st = state.clone();
        engine.register_fn(
            "hollow_sphere",
            move |cx: f64, cy: f64, cz: f64, r: f64, blk: &str| {
                let mut g = st.lock().unwrap();
                let rf = (r as f32).clamp(0.5, 96.0);
                let vol = (14.0 * rf * rf) as usize;
                if g.est_blocks + vol > MAX_SCRIPT_EST_BLOCKS {
                    g.aborted = Some("Exceeded max 2.5M blocks budget in hollow_sphere()".into());
                    return;
                }
                g.est_blocks += vol;
                g.cmds.push(ScriptCmd::Sphere(cx as f32, cy as f32, cz as f32, rf, blk.to_string(), true));
            },
        );
    }
    {
        let st = state.clone();
        engine.register_fn(
            "ellipsoid",
            move |cx: f64, cy: f64, cz: f64, rx: f64, ry: f64, rz: f64, blk: &str| {
                let mut g = st.lock().unwrap();
                let (rxf, ryf, rzf) = ((rx as f32).clamp(0.5, 128.0), (ry as f32).clamp(0.5, 128.0), (rz as f32).clamp(0.5, 128.0));
                let vol = (4.2 * rxf * ryf * rzf) as usize;
                if g.est_blocks + vol > MAX_SCRIPT_EST_BLOCKS {
                    g.aborted = Some("Exceeded max 2.5M blocks budget in ellipsoid()".into());
                    return;
                }
                g.est_blocks += vol;
                g.cmds.push(ScriptCmd::Ellipsoid(
                    cx as f32, cy as f32, cz as f32, rxf, ryf, rzf, blk.to_string(), false,
                ));
            },
        );
    }
    {
        let st = state.clone();
        engine.register_fn(
            "line",
            move |x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64, r: f64, blk: &str| {
                let mut g = st.lock().unwrap();
                let dist = (((x1 - x0).powi(2) + (y1 - y0).powi(2) + (z1 - z0).powi(2)).sqrt() as f32).max(1.0);
                let rf = (r as f32).clamp(0.0, 24.0);
                let vol = (dist * (rf * 2.0 + 1.0).powi(2)) as usize;
                if g.est_blocks + vol > MAX_SCRIPT_EST_BLOCKS {
                    g.aborted = Some("Exceeded max 2.5M blocks budget in line()".into());
                    return;
                }
                g.est_blocks += vol;
                g.cmds.push(ScriptCmd::Line(
                    x0 as f32, y0 as f32, z0 as f32, x1 as f32, y1 as f32, z1 as f32, rf, blk.to_string(),
                ));
            },
        );
    }
    {
        let st = state.clone();
        engine.register_fn("cylinder", move |cx: f64, y0: i64, cz: f64, r: f64, h: i64, blk: &str| {
            let mut g = st.lock().unwrap();
            let rf = (r as f32).clamp(0.5, 96.0);
            let hi = h.clamp(1, 512) as i32;
            let vol = (std::f32::consts::PI * rf * rf * hi as f32) as usize;
            if g.est_blocks + vol > MAX_SCRIPT_EST_BLOCKS {
                g.aborted = Some("Exceeded max 4M blocks budget in cylinder()".into());
                return;
            }
            g.est_blocks += vol;
            g.cmds.push(ScriptCmd::Cylinder(cx as f32, y0 as i32, cz as f32, rf, hi, blk.to_string(), false));
        });
    }
    {
        let st = state.clone();
        engine.register_fn("hollow_cylinder", move |cx: f64, y0: i64, cz: f64, r: f64, h: i64, blk: &str| {
            let mut g = st.lock().unwrap();
            let rf = (r as f32).clamp(1.0, 96.0);
            let hi = h.clamp(1, 512) as i32;
            let vol = (TAU * rf * hi as f32 * 1.5) as usize;
            if g.est_blocks + vol > MAX_SCRIPT_EST_BLOCKS {
                g.aborted = Some("Exceeded max 4M blocks budget in hollow_cylinder()".into());
                return;
            }
            g.est_blocks += vol;
            g.cmds.push(ScriptCmd::Cylinder(cx as f32, y0 as i32, cz as f32, rf, hi, blk.to_string(), true));
        });
    }
    {
        let st = state.clone();
        engine.register_fn("cone", move |cx: f64, y0: i64, cz: f64, r_bot: f64, r_top: f64, h: i64, blk: &str| {
            let mut g = st.lock().unwrap();
            let rb = (r_bot as f32).clamp(0.5, 96.0);
            let rt = (r_top as f32).clamp(0.0, 96.0);
            let hi = h.clamp(1, 512) as i32;
            let vol = (std::f32::consts::PI * rb.max(rt).powi(2) * hi as f32 * 0.5) as usize;
            if g.est_blocks + vol > MAX_SCRIPT_EST_BLOCKS {
                g.aborted = Some("Exceeded max 4M blocks budget in cone()".into());
                return;
            }
            g.est_blocks += vol;
            g.cmds.push(ScriptCmd::Cone(cx as f32, y0 as i32, cz as f32, rb, rt, hi, blk.to_string(), false));
        });
    }
    {
        let st = state.clone();
        engine.register_fn("hollow_cone", move |cx: f64, y0: i64, cz: f64, r_bot: f64, r_top: f64, h: i64, blk: &str| {
            let mut g = st.lock().unwrap();
            let rb = (r_bot as f32).clamp(0.5, 96.0);
            let rt = (r_top as f32).clamp(0.0, 96.0);
            let hi = h.clamp(1, 512) as i32;
            let vol = (TAU * (rb + rt) * 0.5 * hi as f32 * 1.5) as usize;
            if g.est_blocks + vol > MAX_SCRIPT_EST_BLOCKS {
                g.aborted = Some("Exceeded max 4M blocks budget in hollow_cone()".into());
                return;
            }
            g.est_blocks += vol;
            g.cmds.push(ScriptCmd::Cone(cx as f32, y0 as i32, cz as f32, rb, rt, hi, blk.to_string(), true));
        });
    }
    {
        let st = state.clone();
        engine.register_fn(
            "arch",
            move |x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64, peak_h: f64, r: f64, blk: &str| {
                let mut g = st.lock().unwrap();
                let dist = (((x1 - x0).powi(2) + (y1 - y0).powi(2) + (z1 - z0).powi(2)).sqrt() as f32 + (peak_h.abs() as f32) * 1.5).max(1.0);
                let rf = (r as f32).clamp(0.0, 16.0);
                let vol = (dist * (rf * 2.0 + 1.0).powi(2)) as usize;
                if g.est_blocks + vol > MAX_SCRIPT_EST_BLOCKS {
                    g.aborted = Some("Exceeded max 4M blocks budget in arch()".into());
                    return;
                }
                g.est_blocks += vol;
                g.cmds.push(ScriptCmd::Arch(
                    x0 as f32, y0 as f32, z0 as f32, x1 as f32, y1 as f32, z1 as f32, peak_h as f32, rf, blk.to_string(),
                ));
            },
        );
    }
    {
        let st = state.clone();
        engine.register_fn("ground_down", move |x: i64, y: i64, z: i64, blk: &str, max_drop: i64| {
            let mut g = st.lock().unwrap();
            let drop = max_drop.clamp(1, 256) as i32;
            g.est_blocks += drop as usize;
            g.cmds.push(ScriptCmd::GroundDown(x as i32, y as i32, z as i32, blk.to_string(), drop));
        });
    }
    {
        let st = state.clone();
        engine.register_fn("set_biome", move |x: i64, z: i64, biome: &str| {
            let mut g = st.lock().unwrap();
            g.cmds.push(ScriptCmd::SetBiome(x as i32, z as i32, biome.to_string()));
        });
    }
    {
        let st = state.clone();
        engine.register_fn("log", move |msg: &str| {
            let mut g = st.lock().unwrap();
            if g.logs.len() < 64 {
                g.logs.push(msg.to_string());
            }
        });
    }

    // Read-only world queries inside script
    {
        let wa = world_arc.clone();
        let st = state.clone();
        engine.register_fn("get", move |x: i64, y: i64, z: i64| -> String {
            if let Some(s) = st.lock().unwrap().overlay.get(&(x as i32, y as i32, z as i32)) {
                return s.clone();
            }
            let w = wa.read().unwrap();
            let id = w.get_id(x as i32, y as i32, z as i32);
            w.palette.vis(id).base_name.clone()
        });
    }
    {
        let wa = world_arc.clone();
        engine.register_fn("surface_y", move |x: i64, z: i64| -> i64 {
            wa.read().unwrap().surface_y(x as i32, z as i32, None) as i64
        });
    }

    // Fast procedural 2D & 3D noise & math helpers for Rhai (v0.5.0: added atan2, hypot, hypot3, noise3, fbm3!)
    engine.register_fn("noise2", |x: f64, z: f64, scale: f64, seed: i64| -> f64 {
        value_noise2(x as f32, z as f32, scale as f32, seed as u32) as f64
    });
    engine.register_fn("noise3", |x: f64, y: f64, z: f64, scale: f64, seed: i64| -> f64 {
        value_noise3(x as f32, y as f32, z as f32, scale as f32, seed as u32) as f64
    });
    engine.register_fn("fbm2", |x: f64, z: f64, seed: i64| -> f64 {
        fbm2(x as f32, z as f32, seed as u32) as f64
    });
    engine.register_fn("fbm3", |x: f64, y: f64, z: f64, seed: i64| -> f64 {
        fbm3(x as f32, y as f32, z as f32, seed as u32) as f64
    });
    engine.register_fn("ridged2", |x: f64, z: f64, seed: i64| -> f64 {
        ridged2(x as f32, z as f32, seed as u32) as f64
    });
    engine.register_fn("hash2", |x: i64, z: i64, seed: i64| -> f64 {
        hash2(x as i32, z as i32, seed as u32) as f64
    });
    engine.register_fn("atan2", |y: f64, x: f64| -> f64 { y.atan2(x) });
    engine.register_fn("hypot", |x: f64, y: f64| -> f64 { x.hypot(y) });
    engine.register_fn("hypot3", |x: f64, y: f64, z: f64| -> f64 { (x * x + y * y + z * z).sqrt() });
    engine.register_fn("smoothstep", |e0: f64, e1: f64, x: f64| -> f64 {
        smoothstep(e0 as f32, e1 as f32, x as f32) as f64
    });
    engine.register_fn("clamp", |x: f64, lo: f64, hi: f64| -> f64 { x.clamp(lo, hi) });
    engine.register_fn("lerp", |a: f64, b: f64, t: f64| -> f64 { a + (b - a) * t });
    engine.register_fn("to_int", |x: f64| -> i64 { x.round() as i64 });
    engine.register_fn("to_float", |x: i64| -> f64 { x as f64 });

    let mut scope = Scope::new();
    scope.push_constant("PI", std::f64::consts::PI);
    scope.push_constant("TAU", std::f64::consts::TAU);
    scope.push_constant("SUBVOXEL_SCALE", subvoxel_scale as i64);
    scope.push_constant("ORIGIN_X", sv_origin[0] as i64);
    scope.push_constant("ORIGIN_Y", sv_origin[1] as i64);
    scope.push_constant("ORIGIN_Z", sv_origin[2] as i64);
    if let Some(params) = args.get("params").and_then(|v| v.as_object()) {
        for (k, v) in params {
            if let Some(i) = v.as_i64() {
                scope.push(k.clone(), i);
            } else if let Some(f) = v.as_f64() {
                scope.push(k.clone(), f);
            } else if let Some(s) = v.as_str() {
                scope.push(k.clone(), s.to_string());
            } else if let Some(b) = v.as_bool() {
                scope.push(k.clone(), b);
            }
        }
    }

    let eval_res = engine
        .eval_with_scope::<Dynamic>(&mut scope, code)
        .map_err(|e| format!("Rhai sculpt script error: {}", e))?;

    let (cmds, logs, est, aborted) = {
        let mut g = state.lock().unwrap();
        (
            std::mem::take(&mut g.cmds),
            std::mem::take(&mut g.logs),
            g.est_blocks,
            g.aborted.take(),
        )
    };
    if let Some(err) = aborted {
        return Err(err);
    }

    // Check region lock bounds & commit atomically inside ONE Undo transaction!
    let mut w = world_arc.write().unwrap();
    if let Some(agent) = caller_agent {
        if !agent.is_empty() && !w.region_locks.is_empty() {
            // Compute XZ span of script commands
            let mut min_x = i32::MAX;
            let mut max_x = i32::MIN;
            let mut min_z = i32::MAX;
            let mut max_z = i32::MIN;
            for c in &cmds {
                match *c {
                    ScriptCmd::Set(x, _, z, _) | ScriptCmd::GroundDown(x, _, z, _, _) | ScriptCmd::SetBiome(x, z, _) => {
                        min_x = min_x.min(x); max_x = max_x.max(x); min_z = min_z.min(z); max_z = max_z.max(z);
                    }
                    ScriptCmd::Fill(x0, _, z0, x1, _, z1, _) => {
                        min_x = min_x.min(x0.min(x1)); max_x = max_x.max(x0.max(x1));
                        min_z = min_z.min(z0.min(z1)); max_z = max_z.max(z0.max(z1));
                    }
                    ScriptCmd::Sphere(cx, _, cz, r, _, _) => {
                        let ri = r.ceil() as i32;
                        min_x = min_x.min(cx as i32 - ri); max_x = max_x.max(cx as i32 + ri);
                        min_z = min_z.min(cz as i32 - ri); max_z = max_z.max(cz as i32 + ri);
                    }
                    ScriptCmd::Ellipsoid(cx, _, cz, rx, _, rz, _, _) => {
                        min_x = min_x.min(cx as i32 - rx.ceil() as i32); max_x = max_x.max(cx as i32 + rx.ceil() as i32);
                        min_z = min_z.min(cz as i32 - rz.ceil() as i32); max_z = max_z.max(cz as i32 + rz.ceil() as i32);
                    }
                    ScriptCmd::Line(x0, _, z0, x1, _, z1, r, _) | ScriptCmd::Arch(x0, _, z0, x1, _, z1, _, r, _) => {
                        let ri = r.ceil() as i32;
                        min_x = min_x.min(x0.min(x1) as i32 - ri); max_x = max_x.max(x0.max(x1) as i32 + ri);
                        min_z = min_z.min(z0.min(z1) as i32 - ri); max_z = max_z.max(z0.max(z1) as i32 + ri);
                    }
                    ScriptCmd::Cylinder(cx, _, cz, r, _, _, _) => {
                        let ri = r.ceil() as i32;
                        min_x = min_x.min(cx as i32 - ri); max_x = max_x.max(cx as i32 + ri);
                        min_z = min_z.min(cz as i32 - ri); max_z = max_z.max(cz as i32 + ri);
                    }
                    ScriptCmd::Cone(cx, _, cz, rb, rt, _, _, _) => {
                        let ri = rb.max(rt).ceil() as i32;
                        min_x = min_x.min(cx as i32 - ri); max_x = max_x.max(cx as i32 + ri);
                        min_z = min_z.min(cz as i32 - ri); max_z = max_z.max(cz as i32 + ri);
                    }
                }
            }
            if min_x <= max_x {
                let (wmin_x, wmax_x, wmin_z, wmax_z) = if subvoxel_scale > 1 {
                    (
                        sv_origin[0] + min_x.div_euclid(subvoxel_scale),
                        sv_origin[0] + max_x.div_euclid(subvoxel_scale),
                        sv_origin[2] + min_z.div_euclid(subvoxel_scale),
                        sv_origin[2] + max_z.div_euclid(subvoxel_scale),
                    )
                } else {
                    (min_x, max_x, min_z, max_z)
                };
                if let Some(conflict) = w.check_region_conflict(Some(agent), wmin_x, wmax_x, wmin_z, wmax_z) {
                    return Err(conflict);
                }
            }
        }
    }

    let cmd_count = cmds.len();
    if subvoxel_scale > 1 {
        let opts = crate::subvoxel::CompileOptions::from_args(args);
        let mut grid = crate::subvoxel::SubVoxelGrid::new(subvoxel_scale, sv_origin);
        let hyd = if opts.merge_existing { Some(&*w) } else { None };
        for cmd in cmds {
            match cmd {
                ScriptCmd::Set(x, y, z, s) => {
                    grid.set_sub(hyd, x, y, z, &s);
                }
                ScriptCmd::Fill(x0, y0, z0, x1, y1, z1, s) => {
                    for x in x0.min(x1)..=x0.max(x1) {
                        for y in y0.min(y1)..=y0.max(y1) {
                            for z in z0.min(z1)..=z0.max(z1) {
                                grid.set_sub(hyd, x, y, z, &s);
                            }
                        }
                    }
                }
                ScriptCmd::Sphere(cx, cy, cz, r, s, hollow) => {
                    let ri = r.ceil() as i32;
                    let r2 = r * r;
                    let ir2 = (r - 1.25).max(0.0).powi(2);
                    for dx in -ri..=ri {
                        for dy in -ri..=ri {
                            for dz in -ri..=ri {
                                let d2 = (dx * dx + dy * dy + dz * dz) as f32;
                                if d2 <= r2 && (!hollow || d2 >= ir2) {
                                    grid.set_sub(hyd, cx.round() as i32 + dx, cy.round() as i32 + dy, cz.round() as i32 + dz, &s);
                                }
                            }
                        }
                    }
                }
                ScriptCmd::Ellipsoid(cx, cy, cz, rx, ry, rz, s, hollow) => {
                    let (rxi, ryi, rzi) = (rx.ceil() as i32, ry.ceil() as i32, rz.ceil() as i32);
                    for dx in -rxi..=rxi {
                        for dy in -ryi..=ryi {
                            for dz in -rzi..=rzi {
                                let v = (dx as f32 / rx).powi(2) + (dy as f32 / ry).powi(2) + (dz as f32 / rz).powi(2);
                                if v <= 1.0 && (!hollow || v >= 0.72) {
                                    grid.set_sub(hyd, cx.round() as i32 + dx, cy.round() as i32 + dy, cz.round() as i32 + dz, &s);
                                }
                            }
                        }
                    }
                }
                ScriptCmd::Line(x0, y0, z0, x1, y1, z1, r, s) => {
                    let dx = x1 - x0;
                    let dy = y1 - y0;
                    let dz = z1 - z0;
                    let steps = (dx.abs().max(dy.abs()).max(dz.abs()) * 2.0).ceil().max(1.0) as i32;
                    let ri = r.ceil() as i32;
                    let r2 = r * r + 0.15;
                    for i in 0..=steps {
                        let t = i as f32 / steps as f32;
                        let px = (x0 + dx * t).round() as i32;
                        let py = (y0 + dy * t).round() as i32;
                        let pz = (z0 + dz * t).round() as i32;
                        if ri <= 0 {
                            grid.set_sub(hyd, px, py, pz, &s);
                        } else {
                            for ox in -ri..=ri {
                                for oy in -ri..=ri {
                                    for oz in -ri..=ri {
                                        if (ox * ox + oy * oy + oz * oz) as f32 <= r2 {
                                            grid.set_sub(hyd, px + ox, py + oy, pz + oz, &s);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                ScriptCmd::Cylinder(cx, y0, cz, r, h, s, hollow) => {
                    let ri = r.ceil() as i32;
                    let r2 = r * r + 0.2;
                    let ir2 = (r - 1.25).max(0.0).powi(2);
                    for dy in 0..h {
                        let sy = y0 + dy;
                        for dx in -ri..=ri {
                            for dz in -ri..=ri {
                                let d2 = (dx * dx + dz * dz) as f32;
                                if d2 <= r2 && (!hollow || d2 >= ir2) {
                                    grid.set_sub(hyd, cx.round() as i32 + dx, sy, cz.round() as i32 + dz, &s);
                                }
                            }
                        }
                    }
                }
                ScriptCmd::Cone(cx, y0, cz, r_bot, r_top, h, s, hollow) => {
                    let hm = (h - 1).max(1) as f32;
                    for dy in 0..h {
                        let t = dy as f32 / hm;
                        let r = r_bot + (r_top - r_bot) * t;
                        let ri = r.ceil() as i32;
                        let r2 = r * r + 0.25;
                        let ir2 = (r - 1.25).max(0.0).powi(2);
                        let sy = y0 + dy;
                        for dx in -ri..=ri {
                            for dz in -ri..=ri {
                                let d2 = (dx * dx + dz * dz) as f32;
                                if d2 <= r2 && (!hollow || d2 >= ir2 || r <= 1.3) {
                                    grid.set_sub(hyd, cx.round() as i32 + dx, sy, cz.round() as i32 + dz, &s);
                                }
                            }
                        }
                    }
                }
                ScriptCmd::Arch(x0, y0, z0, x1, y1, z1, peak_h, r, s) => {
                    let span = ((x1 - x0).powi(2) + (y1 - y0).powi(2) + (z1 - z0).powi(2)).sqrt();
                    let steps = ((span + peak_h.abs() * 2.0) * 2.5).ceil().max(8.0) as i32;
                    let ri = r.ceil() as i32;
                    let r2 = r * r + 0.15;
                    for i in 0..=steps {
                        let t = i as f32 / steps as f32;
                        let lift = 4.0 * t * (1.0 - t) * peak_h;
                        let px = (x0 + (x1 - x0) * t).round() as i32;
                        let py = (y0 + (y1 - y0) * t + lift).round() as i32;
                        let pz = (z0 + (z1 - z0) * t).round() as i32;
                        if ri <= 0 {
                            grid.set_sub(hyd, px, py, pz, &s);
                        } else {
                            for ox in -ri..=ri {
                                for oy in -ri..=ri {
                                    for oz in -ri..=ri {
                                        if (ox * ox + oy * oy + oz * oz) as f32 <= r2 {
                                            grid.set_sub(hyd, px + ox, py + oy, pz + oz, &s);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                ScriptCmd::GroundDown(x, y, z, s, drop) => {
                    for dy in 1..=drop {
                        grid.set_sub(hyd, x, y - dy, z, &s);
                    }
                }
                ScriptCmd::SetBiome(_, _, _) => {}
            }
        }
        let (stats, dirty) = grid.compile_into_world(&mut w, &format!("eval_sculpt_{}x({})", subvoxel_scale, label), &opts);
        let dirty_chunks = dirty.len();
        let blocks_written = stats.compiled_blocks + stats.cleared_air;
        return Ok((
            EvalSculptReport {
                ok: true,
                label,
                commands_executed: cmd_count,
                blocks_written,
                dirty_chunks,
                logs,
                result_value: eval_res.to_string(),
                subvoxel_stats: Some(stats),
            },
            dirty,
        ));
    }

    let mut blocks_written = 0usize;
    w.begin_tx(&format!("eval_sculpt({})", label), est > 60_000);
    for cmd in cmds {
        match cmd {
            ScriptCmd::Set(x, y, z, s) => {
                let id = w.palette.get_or_insert(&s);
                w.set_id(x, y, z, id);
                blocks_written += 1;
            }
            ScriptCmd::Fill(x0, y0, z0, x1, y1, z1, s) => {
                let id = w.palette.get_or_insert(&s);
                for x in x0.min(x1)..=x0.max(x1) {
                    for y in y0.min(y1)..=y0.max(y1) {
                        for z in z0.min(z1)..=z0.max(z1) {
                            w.set_id(x, y, z, id);
                            blocks_written += 1;
                        }
                    }
                }
            }
            ScriptCmd::Sphere(cx, cy, cz, r, s, hollow) => {
                let id = w.palette.get_or_insert(&s);
                let ri = r.ceil() as i32;
                let r2 = r * r;
                let ir2 = (r - 1.25).max(0.0).powi(2);
                for dx in -ri..=ri {
                    for dy in -ri..=ri {
                        for dz in -ri..=ri {
                            let d2 = (dx * dx + dy * dy + dz * dz) as f32;
                            if d2 <= r2 && (!hollow || d2 >= ir2) {
                                w.set_id(cx.round() as i32 + dx, cy.round() as i32 + dy, cz.round() as i32 + dz, id);
                                blocks_written += 1;
                            }
                        }
                    }
                }
            }
            ScriptCmd::Ellipsoid(cx, cy, cz, rx, ry, rz, s, hollow) => {
                let id = w.palette.get_or_insert(&s);
                let (rxi, ryi, rzi) = (rx.ceil() as i32, ry.ceil() as i32, rz.ceil() as i32);
                for dx in -rxi..=rxi {
                    for dy in -ryi..=ryi {
                        for dz in -rzi..=rzi {
                            let v = (dx as f32 / rx).powi(2) + (dy as f32 / ry).powi(2) + (dz as f32 / rz).powi(2);
                            if v <= 1.0 && (!hollow || v >= 0.72) {
                                w.set_id(cx.round() as i32 + dx, cy.round() as i32 + dy, cz.round() as i32 + dz, id);
                                blocks_written += 1;
                            }
                        }
                    }
                }
            }
            ScriptCmd::Line(x0, y0, z0, x1, y1, z1, r, s) => {
                let id = w.palette.get_or_insert(&s);
                let dx = x1 - x0;
                let dy = y1 - y0;
                let dz = z1 - z0;
                let steps = (dx.abs().max(dy.abs()).max(dz.abs()) * 2.0).ceil().max(1.0) as i32;
                let ri = r.ceil() as i32;
                let r2 = r * r + 0.15;
                for i in 0..=steps {
                    let t = i as f32 / steps as f32;
                    let px = (x0 + dx * t).round() as i32;
                    let py = (y0 + dy * t).round() as i32;
                    let pz = (z0 + dz * t).round() as i32;
                    if ri <= 0 {
                        w.set_id(px, py, pz, id);
                        blocks_written += 1;
                    } else {
                        for ox in -ri..=ri {
                            for oy in -ri..=ri {
                                for oz in -ri..=ri {
                                    if (ox * ox + oy * oy + oz * oz) as f32 <= r2 {
                                        w.set_id(px + ox, py + oy, pz + oz, id);
                                        blocks_written += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            ScriptCmd::Cylinder(cx, y0, cz, r, h, s, hollow) => {
                let id = w.palette.get_or_insert(&s);
                let ri = r.ceil() as i32;
                let r2 = r * r + 0.2;
                let ir2 = (r - 1.25).max(0.0).powi(2);
                for dy in 0..h {
                    let wy = y0 + dy;
                    for dx in -ri..=ri {
                        for dz in -ri..=ri {
                            let d2 = (dx * dx + dz * dz) as f32;
                            if d2 <= r2 && (!hollow || d2 >= ir2) {
                                w.set_id(cx.round() as i32 + dx, wy, cz.round() as i32 + dz, id);
                                blocks_written += 1;
                            }
                        }
                    }
                }
            }
            ScriptCmd::Cone(cx, y0, cz, r_bot, r_top, h, s, hollow) => {
                let id = w.palette.get_or_insert(&s);
                let hm = (h - 1).max(1) as f32;
                for dy in 0..h {
                    let t = dy as f32 / hm;
                    let r = r_bot + (r_top - r_bot) * t;
                    let ri = r.ceil() as i32;
                    let r2 = r * r + 0.25;
                    let ir2 = (r - 1.25).max(0.0).powi(2);
                    let wy = y0 + dy;
                    for dx in -ri..=ri {
                        for dz in -ri..=ri {
                            let d2 = (dx * dx + dz * dz) as f32;
                            if d2 <= r2 && (!hollow || d2 >= ir2 || r <= 1.3) {
                                w.set_id(cx.round() as i32 + dx, wy, cz.round() as i32 + dz, id);
                                blocks_written += 1;
                            }
                        }
                    }
                }
            }
            ScriptCmd::Arch(x0, y0, z0, x1, y1, z1, peak_h, r, s) => {
                let id = w.palette.get_or_insert(&s);
                let span = ((x1 - x0).powi(2) + (y1 - y0).powi(2) + (z1 - z0).powi(2)).sqrt();
                let steps = ((span + peak_h.abs() * 2.0) * 2.5).ceil().max(8.0) as i32;
                let ri = r.ceil() as i32;
                let r2 = r * r + 0.15;
                for i in 0..=steps {
                    let t = i as f32 / steps as f32;
                    // Smooth parabolic/Gothic arch rise: 4 * t * (1 - t) * peak_h
                    let lift = 4.0 * t * (1.0 - t) * peak_h;
                    let px = (x0 + (x1 - x0) * t).round() as i32;
                    let py = (y0 + (y1 - y0) * t + lift).round() as i32;
                    let pz = (z0 + (z1 - z0) * t).round() as i32;
                    if ri <= 0 {
                        w.set_id(px, py, pz, id);
                        blocks_written += 1;
                    } else {
                        for ox in -ri..=ri {
                            for oy in -ri..=ri {
                                for oz in -ri..=ri {
                                    if (ox * ox + oy * oy + oz * oz) as f32 <= r2 {
                                        w.set_id(px + ox, py + oy, pz + oz, id);
                                        blocks_written += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            ScriptCmd::GroundDown(x, y, z, s, drop) => {
                let id = w.palette.get_or_insert(&s);
                w.ground_down(x, y, z, id, drop);
                blocks_written += drop as usize;
            }
            ScriptCmd::SetBiome(x, z, b) => {
                let bid = w.get_or_insert_biome(&b);
                w.set_biome(x, z, bid);
            }
        }
    }
    let dirty = w.commit_tx();
    let dirty_chunks = dirty.len();

    Ok((
        EvalSculptReport {
            ok: true,
            label,
            commands_executed: cmd_count,
            blocks_written,
            dirty_chunks,
            logs,
            result_value: eval_res.to_string(),
            subvoxel_stats: None,
        },
        dirty,
    ))
}

/// --------------------------------------------------------------------------
/// P3.3: Multi-Agent Same-World Region Locking Helpers!
/// --------------------------------------------------------------------------
pub fn claim_region(world: &mut World, args: &Value, now_ts: u64) -> Result<RegionLock, String> {
    let agent_id = j_str(args, "agent_id", "agent-1").trim().to_string();
    if agent_id.is_empty() {
        return Err("agent_id cannot be empty".into());
    }
    let label = j_str(args, "label", &agent_id).to_string();
    let x0 = j_i32(args, "min_x", j_i32(args, "x0", -64));
    let x1 = j_i32(args, "max_x", j_i32(args, "x1", 64));
    let z0 = j_i32(args, "min_z", j_i32(args, "z0", -64));
    let z1 = j_i32(args, "max_z", j_i32(args, "z1", 64));
    let (min_x, max_x) = (x0.min(x1), x0.max(x1));
    let (min_z, max_z) = (z0.min(z1), z0.max(z1));

    if let Some(conflict) = world.check_region_conflict(Some(&agent_id), min_x, max_x, min_z, max_z) {
        return Err(conflict);
    }

    let colors = ["#38bdf8", "#a78bfa", "#34d399", "#fbbf24", "#f472b6", "#fb7185"];
    let color = args
        .get("color")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| colors[world.region_locks.len() % colors.len()].to_string());
    let id = j_str(args, "region_id", "")
        .trim()
        .to_string();
    let id = if id.is_empty() {
        format!("{}-{}", agent_id, world.region_locks.len() + 1)
    } else {
        id
    };

    let lock = RegionLock {
        id: id.clone(),
        agent_id,
        label,
        color,
        min_x,
        max_x,
        min_z,
        max_z,
        created_at: now_ts,
    };
    world.region_locks.insert(id, lock.clone());
    Ok(lock)
}

/// --------------------------------------------------------------------------
/// v0.4.1 Surgical Tools:
///   1) `ouranos_replace_blocks` — Region/sphere/world material swap & weathering
///      with automatic blockstate property preservation (stairs/slabs/logs/walls).
///   2) `ouranos_inspect_region` — 3D reader & auditor (`palette_stats`, `blocks`,
///      `slice_2d` ASCII cross-section, and `audit_floating` 3D BFS debris detector).
///   3) `ouranos_set_block_entity` — MC 1.21.11 signs, heraldry banners, chests,
///      barrels, chiseled bookshelves (auto-syncing slot_N_occupied), shelves & beacons.
/// --------------------------------------------------------------------------

#[inline]
fn hash3(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x.wrapping_mul(374761393))
        .wrapping_add(y.wrapping_mul(1442695041))
        .wrapping_add(z.wrapping_mul(668265263))
        .wrapping_add((seed as i32).wrapping_mul(1274126177)) as u32;
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    ((h ^ (h >> 16)) & 0xFFFF) as f32 / 65535.0
}

fn glob_match(pat: &str, text: &str) -> bool {
    let p: Vec<char> = pat.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_p: Option<usize> = None;
    let mut star_t: usize = 0;
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_p = Some(pi);
            pi += 1;
            star_t = ti;
        } else if let Some(sp) = star_p {
            pi = sp + 1;
            star_t += 1;
            ti = star_t;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

fn state_family(base: &str) -> Option<&'static str> {
    if base.ends_with("_stairs") {
        Some("stairs")
    } else if base.ends_with("_slab") {
        Some("slab")
    } else if base.ends_with("_wall") {
        Some("wall")
    } else if base.ends_with("_fence_gate") {
        Some("fence_gate")
    } else if base.ends_with("_fence") {
        Some("fence")
    } else if base.ends_with("_trapdoor") {
        Some("trapdoor")
    } else if base.ends_with("_door") {
        Some("door")
    } else if base.ends_with("_leaves") {
        Some("leaves")
    } else if base.ends_with("_log")
        || base.ends_with("_wood")
        || base.ends_with("_stem")
        || base.ends_with("_hyphae")
        || base.ends_with("_pillar")
        || matches!(base, "basalt" | "polished_basalt" | "chain" | "bone_block" | "hay_block")
    {
        Some("axis")
    } else if base.ends_with("_pane") || base.ends_with("_bars") {
        Some("pane")
    } else if base.ends_with("_wall_hanging_sign") {
        Some("wall_hanging_sign")
    } else if base.ends_with("_hanging_sign") {
        Some("hanging_sign")
    } else if base.ends_with("_wall_sign") {
        Some("wall_sign")
    } else if base.ends_with("_sign") {
        Some("sign")
    } else if base.ends_with("_wall_banner") {
        Some("wall_banner")
    } else if base.ends_with("_banner") {
        Some("banner")
    } else if base == "lantern" || base == "soul_lantern" || base.ends_with("_lantern") {
        Some("lantern")
    } else if base.ends_with("_button") {
        Some("button")
    } else if base.ends_with("_glazed_terracotta") {
        Some("glazed")
    } else if base.ends_with("_shelf") {
        Some("shelf")
    } else if base == "candle" || base.ends_with("_candle") {
        Some("candle")
    } else if base.ends_with("_bed") {
        Some("bed")
    } else if base.ends_with("_carpet") {
        Some("carpet")
    } else {
        None
    }
}

fn matches_any_pattern(patterns: &[String], full_spec: &str, base_name: &str) -> bool {
    let spec_short = full_spec.strip_prefix("minecraft:").unwrap_or(full_spec);
    for pat in patterns {
        if pat.contains('[') {
            if glob_match(pat, spec_short) {
                return true;
            }
        } else if glob_match(pat, base_name) {
            return true;
        }
    }
    false
}

fn parse_bounds_args(world: &World, args: &Value) -> Result<(i32, i32, i32, i32, i32, i32), String> {
    if let Some(arr) = args.get("bounds").and_then(|v| v.as_array()) {
        if arr.len() == 6 {
            let x0 = arr[0].as_i64().unwrap_or(0) as i32;
            let y0 = arr[1].as_i64().unwrap_or(0) as i32;
            let z0 = arr[2].as_i64().unwrap_or(0) as i32;
            let x1 = arr[3].as_i64().unwrap_or(0) as i32;
            let y1 = arr[4].as_i64().unwrap_or(0) as i32;
            let z1 = arr[5].as_i64().unwrap_or(0) as i32;
            return Ok((x0.min(x1), x0.max(x1), y0.min(y1), y0.max(y1), z0.min(z1), z0.max(z1)));
        }
    }
    if args.get("x0").is_some() || args.get("x1").is_some() {
        let x0 = j_i32(args, "x0", -32);
        let x1 = j_i32(args, "x1", 32);
        let y0 = j_i32(args, "y0", world.min_y_limit);
        let y1 = j_i32(args, "y1", world.max_y_limit);
        let z0 = j_i32(args, "z0", -32);
        let z1 = j_i32(args, "z1", 32);
        return Ok((x0.min(x1), x0.max(x1), y0.min(y1), y0.max(y1), z0.min(z1), z0.max(z1)));
    }
    if let Some(b) = world.info().bounds {
        Ok((b.min_x, b.max_x, b.min_y, b.max_y, b.min_z, b.max_z))
    } else {
        Err("World is empty and no bounds (x0..z1) were provided".into())
    }
}

pub fn op_replace_blocks(
    world: &mut World,
    args: &Value,
) -> Result<(serde_json::Value, HashSet<(i32, i32)>), String> {
    // 0-a. Ouranos v1.2.0 One-Call Weathering & Courtyard Dressing Presets (`preset=...`):
    //      Turns flat monotone stone walls / cobblestone deserts into richly layered architectural textures!
    let preset_raw = args
        .get("preset")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if !preset_raw.is_empty() {
        use serde_json::json;
        let mut expanded = args.clone();
        if let Some(obj) = expanded.as_object_mut() {
            obj.remove("preset");
            match preset_raw.as_str() {
                "stone_weathering" | "medieval_stone_weathering" | "castle_weathering" => {
                    obj.entry("from").or_insert_with(|| {
                        json!(["stone_bricks", "cobblestone", "stone", "andesite"])
                    });
                    obj.entry("gradient_mode").or_insert_with(|| json!("macro_tripartite"));
                    obj.entry("to_palette").or_insert_with(|| {
                        json!([
                            "deepslate_bricks",
                            "mossy_stone_bricks",
                            "cracked_stone_bricks",
                            "stone_bricks",
                            "andesite",
                            "stone"
                        ])
                    });
                    obj.entry("only_exposed").or_insert_with(|| json!(true));
                    obj.entry("exclude_gravity").or_insert_with(|| json!(true));
                    obj.entry("noise_scale").or_insert_with(|| json!(0.13));
                    obj.entry("gradient_jitter").or_insert_with(|| json!(0.24));
                }
                "courtyard_dress" | "ground_dress" | "courtyard_weathering" => {
                    obj.entry("from").or_insert_with(|| {
                        json!(["cobblestone", "stone", "gravel", "grass_block", "stone_bricks"])
                    });
                    obj.entry("to_palette").or_insert_with(|| {
                        json!([
                            { "block": "stone_bricks", "weight": 3.0 },
                            { "block": "andesite", "weight": 2.4 },
                            { "block": "cobblestone", "weight": 2.2 },
                            { "block": "mossy_cobblestone", "weight": 1.6 },
                            { "block": "cracked_stone_bricks", "weight": 1.4 },
                            { "block": "moss_block", "weight": 0.9 },
                            { "block": "coarse_dirt", "weight": 0.8 }
                        ])
                    });
                    obj.entry("noise_scale").or_insert_with(|| json!(0.16));
                    obj.entry("only_exposed").or_insert_with(|| json!(true));
                    obj.entry("mask").or_insert_with(|| json!({ "surface_filter": "top_only" }));
                }
                "plaster_weathering" | "jiangnan_weathering" => {
                    obj.entry("from").or_insert_with(|| json!(["white_concrete", "calcite", "quartz_block"]));
                    obj.entry("gradient_mode").or_insert_with(|| json!("baked_ao"));
                    obj.entry("to_palette").or_insert_with(|| {
                        json!(["light_gray_concrete", "diorite", "calcite", "white_concrete"])
                    });
                    obj.entry("only_exposed").or_insert_with(|| json!(true));
                    obj.entry("exclude_gravity").or_insert_with(|| json!(true));
                    obj.entry("noise_scale").or_insert_with(|| json!(0.12));
                    obj.entry("gradient_jitter").or_insert_with(|| json!(0.22));
                }
                "timber_weathering" | "wood_weathering" => {
                    obj.entry("from").or_insert_with(|| json!(["spruce_planks", "oak_planks"]));
                    obj.entry("gradient_mode").or_insert_with(|| json!("baked_ao"));
                    obj.entry("to_palette").or_insert_with(|| {
                        json!(["dark_oak_planks", "spruce_planks", "stripped_spruce_log", "oak_planks"])
                    });
                    obj.entry("only_exposed").or_insert_with(|| json!(true));
                    obj.entry("noise_scale").or_insert_with(|| json!(0.14));
                }
                other => {
                    return Err(format!(
                        "Unknown ouranos_replace_blocks preset '{}'. Valid presets: stone_weathering, courtyard_dress, plaster_weathering, timber_weathering.",
                        other
                    ));
                }
            }
        }
        return op_replace_blocks(world, &expanded);
    }

    // 0. Ouranos v1.0.0 CIELAB Perceptual Hex Gradient Solver & Painterly AO / Directional Light Painting!
    let solve_only = j_bool(args, "solve_palette_only", false);
    let grad_stops: Vec<String> = args
        .get("gradient_stops")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.trim().to_string())).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    let macro_painting = j_bool(args, "macro_painting", false);
    let grad_mode = {
        let raw = args
            .get("gradient_mode")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_lowercase();
        if raw.is_empty() && macro_painting {
            "macro_tripartite".to_string()
        } else {
            raw
        }
    };

    if solve_only {
        let req = crate::color_gradient::SolveGradientReq {
            world_id: None,
            stops: grad_stops,
            steps: j_i32(args, "gradient_steps", 6).clamp(2, 16) as usize,
            full_cubes_only: j_bool(args, "full_cubes_only", true),
            exclude_gravity: j_bool(args, "exclude_gravity", false),
            exclude_emissive: j_bool(args, "exclude_emissive", true),
            exclude_transparent: j_bool(args, "exclude_transparent", true),
            include_mods: j_bool(args, "include_mods", true),
            allow_duplicates: j_bool(args, "allow_duplicates", false),
            max_roughness: j_f32(args, "max_roughness", 0.26),
            face: j_str(args, "face", "side").to_string(),
        };
        let solved = crate::color_gradient::solve_color_gradient(world, &req)?;
        return Ok((serde_json::to_value(solved).unwrap(), HashSet::new()));
    }

    if !grad_mode.is_empty() || (!grad_stops.is_empty() && args.get("to").is_none() && args.get("to_palette").is_none()) {
        // Parse optional bounds
        let bounds_opt = if args.get("bounds").is_some() || args.get("x0").is_some() {
            let (x0, x1, y0, y1, z0, z1) = parse_bounds_args(world, args)?;
            Some([x0, y0, z0, x1, y1, z1])
        } else {
            None
        };
        // Parse optional `to_palette` strings
        let pal_vec: Vec<String> = args
            .get("to_palette")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|it| {
                        it.as_str()
                            .map(|s| s.trim().to_string())
                            .or_else(|| it.get("block").and_then(|b| b.as_str()).map(|s| s.trim().to_string()))
                    })
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        // Parse optional `mask` or build one from `from`
        let mut mask_opt: Option<crate::sculpt_tools::BrushMask> = args
            .get("mask")
            .and_then(|v| serde_json::from_value(v.clone()).ok());
        let mut from_list: Vec<String> = Vec::new();
        match args.get("from") {
            Some(Value::String(s)) if !s.trim().is_empty() && s.trim() != "*" => from_list.push(s.trim().to_string()),
            Some(Value::Array(arr)) => {
                for it in arr {
                    if let Some(s) = it.as_str() {
                        if !s.trim().is_empty() && s.trim() != "*" {
                            from_list.push(s.trim().to_string());
                        }
                    }
                }
            }
            _ => {}
        }
        if !from_list.is_empty() {
            let m = mask_opt.get_or_insert_with(Default::default);
            if m.include_blocks.is_empty() {
                m.include_blocks = from_list;
            }
        }
        let sun_dir = args.get("sun_dir").and_then(|v| v.as_array()).and_then(|a| {
            if a.len() == 3 {
                Some([a[0].as_f64()? as f32, a[1].as_f64()? as f32, a[2].as_f64()? as f32])
            } else {
                None
            }
        });
        let paint_req = crate::color_gradient::PaintGradientReq {
            world_id: None,
            bounds: bounds_opt,
            palette: pal_vec,
            stops: grad_stops,
            steps: j_i32(args, "gradient_steps", 6).clamp(2, 16) as usize,
            mode: if grad_mode.is_empty() { "vertical".to_string() } else { grad_mode },
            invert: j_bool(args, "gradient_invert", false),
            sun_dir,
            noise_strength: j_f32(args, "gradient_jitter", if macro_painting { 0.26 } else { 0.16 }),
            noise_scale: j_f32(args, "noise_scale", if macro_painting { 0.055 } else { 0.18 }).max(0.03),
            only_exposed: j_bool(args, "only_exposed", true),
            preserve_properties: j_bool(args, "preserve_properties", true),
            exclude_gravity: j_bool(args, "exclude_gravity", false),
            mask: mask_opt,
            seed: j_i32(args, "seed", 2026) as u32,
        };
        let (res, dirty) = crate::color_gradient::paint_gradient_region(world, &paint_req)?;
        return Ok((serde_json::to_value(res).unwrap(), dirty));
    }

    // 1. Parse source `from` pattern(s)
    let mut from_pats: Vec<String> = Vec::new();
    match args.get("from") {
        Some(Value::String(s)) => {
            let p = s.trim().to_lowercase();
            let p = p.strip_prefix("minecraft:").unwrap_or(&p).to_string();
            if !p.is_empty() {
                from_pats.push(p);
            }
        }
        Some(Value::Array(arr)) => {
            for item in arr {
                if let Some(s) = item.as_str() {
                    let p = s.trim().to_lowercase();
                    let p = p.strip_prefix("minecraft:").unwrap_or(&p).to_string();
                    if !p.is_empty() {
                        from_pats.push(p);
                    }
                }
            }
        }
        _ => {}
    }
    if from_pats.is_empty() {
        return Err("ouranos_replace_blocks requires 'from' (block name, wildcard like '*_stairs', or array)".into());
    }

    // 2. Parse target `to` or weighted `to_palette`
    let mut targets: Vec<(String, f32)> = Vec::new();
    let palette_arr = args
        .get("to_palette")
        .and_then(|v| v.as_array())
        .or_else(|| args.get("to").and_then(|v| v.as_array()));
    if let Some(arr) = palette_arr {
        for item in arr {
            if let Some(s) = item.as_str() {
                if !s.trim().is_empty() {
                    targets.push((s.trim().to_string(), 1.0));
                }
            } else if let Some(obj) = item.as_object() {
                if let Some(b) = obj.get("block").and_then(|v| v.as_str()) {
                    let w = obj.get("weight").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
                    if !b.trim().is_empty() && w > 0.0 {
                        targets.push((b.trim().to_string(), w));
                    }
                }
            }
        }
    }
    if targets.is_empty() {
        if let Some(to_s) = args.get("to").and_then(|v| v.as_str()) {
            if !to_s.trim().is_empty() {
                targets.push((to_s.trim().to_string(), 1.0));
            }
        }
    }
    if targets.is_empty() {
        return Err("ouranos_replace_blocks requires 'to' (string) or 'to_palette' (array)".into());
    }
    let total_w: f32 = targets.iter().map(|t| t.1).sum::<f32>().max(1e-6);
    let mut cum_targets: Vec<(String, f32)> = Vec::with_capacity(targets.len());
    let mut acc = 0.0f32;
    for (b, w) in targets {
        acc += w / total_w;
        cum_targets.push((b, acc));
    }
    if let Some(last) = cum_targets.last_mut() {
        last.1 = 1.01;
    }

    let probability = j_f32(args, "probability", 1.0).clamp(0.0, 1.0);
    let noise_scale = j_f32(args, "noise_scale", 0.0).max(0.0);
    let only_exposed = j_bool(args, "only_exposed", false);
    let preserve_props = j_bool(args, "preserve_properties", true);
    let y_gradient = j_bool(args, "y_gradient", false);
    let gradient_invert = j_bool(args, "gradient_invert", false);
    let gradient_jitter = j_f32(args, "gradient_jitter", 0.18).clamp(0.0, 0.5);
    let y_range_opt = args.get("y_range").and_then(|v| v.as_array()).and_then(|a| {
        if a.len() >= 2 {
            let a0 = a[0].as_i64()? as i32;
            let a1 = a[1].as_i64()? as i32;
            Some((a0.min(a1), a0.max(a1)))
        } else {
            None
        }
    });
    let seed = j_i32(args, "seed", 2026) as u32;

    // 3. Determine shape & bounding box
    let shape = if let Some(sh) = args.get("shape").and_then(|v| v.as_str()) {
        sh.trim().to_lowercase()
    } else if args.get("radius").is_some() {
        "sphere".to_string()
    } else if args.get("x0").is_some() || args.get("x1").is_some() || args.get("bounds").is_some() {
        "box".to_string()
    } else {
        "world".to_string()
    };

    let (xa, xb, ya, yb, za, zb, sphere_opt) = if shape == "sphere" {
        let cx = j_i32(args, "cx", 0);
        let cy = j_i32(args, "cy", 72);
        let cz = j_i32(args, "cz", 0);
        let r = j_f32(args, "radius", 16.0).clamp(1.0, 256.0);
        let ri = r.ceil() as i32;
        (cx - ri, cx + ri, cy - ri, cy + ri, cz - ri, cz + ri, Some((cx as f32, cy as f32, cz as f32, r * r)))
    } else if shape == "box" {
        let (x0, x1, y0, y1, z0, z1) = parse_bounds_args(world, args)?;
        (x0, x1, y0, y1, z0, z1, None)
    } else {
        // Whole world
        (i32::MIN / 2, i32::MAX / 2, world.min_y_limit, world.max_y_limit, i32::MIN / 2, i32::MAX / 2, None)
    };

    // Pre-cache matching palette IDs
    let mut match_cache: HashMap<u16, bool> = HashMap::new();
    for id in 1..(world.palette.id_to_vis.len() as u16) {
        let vis = world.palette.vis(id);
        let m = matches_any_pattern(&from_pats, &vis.full_spec, &vis.base_name);
        match_cache.insert(id, m);
    }

    // Collect edits first (clean read pass so `only_exposed` & borrow checking are rock-solid)
    let mut pending: Vec<(i32, i32, i32, u16, usize)> = Vec::new();
    let mut scanned_non_air = 0usize;

    let is_water_or_air = |w: &World, x: i32, y: i32, z: i32| -> bool {
        let nid = w.get_id(x, y, z);
        if nid == 0 {
            return true;
        }
        w.palette.vis(nid).base_name == "water"
    };

    // Fast path: iterate only populated chunks/sections intersecting the bounds
    let chunk_keys: Vec<(i32, i32)> = if shape == "world" {
        world.chunks.keys().copied().collect()
    } else {
        let cx0 = xa.div_euclid(16);
        let cx1 = xb.div_euclid(16);
        let cz0 = za.div_euclid(16);
        let cz1 = zb.div_euclid(16);
        world
            .chunks
            .keys()
            .copied()
            .filter(|&(cx, cz)| cx >= cx0 && cx <= cx1 && cz >= cz0 && cz <= cz1)
            .collect()
    };

    let sy_lo = ya.div_euclid(16);
    let sy_hi = yb.div_euclid(16);
    let (grad_y0, grad_y1) = if let Some((g0, g1)) = y_range_opt {
        (g0, g1)
    } else if shape == "world" {
        if let Some(occ) = world.occupied_bounds() {
            (occ[1], occ[4])
        } else {
            (ya, yb)
        }
    } else {
        (ya, yb)
    };
    let grad_span = ((grad_y1 - grad_y0).max(1)) as f32;

    for (cx, cz) in chunk_keys {
        let Some(col) = world.chunks.get(&(cx, cz)) else { continue };
        let bx0 = cx * 16;
        let bz0 = cz * 16;
        for (&sy, sec) in col.sections.range(sy_lo..=sy_hi) {
            if sec.non_air == 0 {
                continue;
            }
            let by0 = sy * 16;
            for ly in 0..16 {
                let wy = by0 + ly as i32;
                if wy < ya || wy > yb {
                    continue;
                }
                for lz in 0..16 {
                    let wz = bz0 + lz as i32;
                    if wz < za || wz > zb {
                        continue;
                    }
                    for lx in 0..16 {
                        let wx = bx0 + lx as i32;
                        if wx < xa || wx > xb {
                            continue;
                        }
                        let old_id = sec.get(lx, ly, lz);
                        if old_id == 0 {
                            continue;
                        }
                        if let Some((scx, scy, scz, r2)) = sphere_opt {
                            let dx = wx as f32 - scx;
                            let dy = wy as f32 - scy;
                            let dz = wz as f32 - scz;
                            if dx * dx + dy * dy + dz * dz > r2 {
                                continue;
                            }
                        }
                        scanned_non_air += 1;
                        if !match_cache.get(&old_id).copied().unwrap_or(false) {
                            continue;
                        }
                        if only_exposed {
                            let exposed = is_water_or_air(world, wx + 1, wy, wz)
                                || is_water_or_air(world, wx - 1, wy, wz)
                                || is_water_or_air(world, wx, wy + 1, wz)
                                || is_water_or_air(world, wx, wy - 1, wz)
                                || is_water_or_air(world, wx, wy, wz + 1)
                                || is_water_or_air(world, wx, wy, wz - 1);
                            if !exposed {
                                continue;
                            }
                        }
                        if probability < 0.9999 {
                            let roll = if noise_scale > 0.0 {
                                let n = value_noise2(
                                    wx as f32 + wy as f32 * 0.37,
                                    wz as f32 - wy as f32 * 0.29,
                                    noise_scale,
                                    seed,
                                );
                                0.65 * n + 0.35 * hash3(wx, wy, wz, seed.wrapping_add(17))
                            } else {
                                hash3(wx, wy, wz, seed)
                            };
                            if roll > probability {
                                continue;
                            }
                        }
                        // Pick target index from weighted palette (or directional Y-gradient!)
                        let tidx = if cum_targets.len() == 1 {
                            0
                        } else if y_gradient {
                            let mut t = ((wy - grad_y0) as f32 / grad_span).clamp(0.0, 1.0);
                            if gradient_invert {
                                t = 1.0 - t;
                            }
                            let n_jit = if gradient_jitter > 1e-4 {
                                let ns = if noise_scale > 0.0 { noise_scale } else { 3.2 };
                                let n = value_noise2(
                                    wx as f32 + wy as f32 * 0.25,
                                    wz as f32 - wy as f32 * 0.25,
                                    ns,
                                    seed.wrapping_add(97),
                                );
                                let h = hash3(wx, wy, wz, seed.wrapping_add(131));
                                ((0.65 * n + 0.35 * h) - 0.5) * 2.0 * gradient_jitter
                            } else {
                                0.0
                            };
                            let pick_t = (t + n_jit).clamp(0.0, 0.9999);
                            cum_targets
                                .iter()
                                .position(|ct| pick_t <= ct.1)
                                .unwrap_or(cum_targets.len() - 1)
                        } else {
                            let pick_r = if noise_scale > 0.0 {
                                let n = value_noise2(
                                    wx as f32 - wy as f32 * 0.31,
                                    wz as f32 + wy as f32 * 0.43,
                                    noise_scale.max(2.0),
                                    seed.wrapping_add(97),
                                );
                                (0.60 * n + 0.40 * hash3(wx, wy, wz, seed.wrapping_add(131))).clamp(0.0, 0.9999)
                            } else {
                                hash3(wx, wy, wz, seed.wrapping_add(131))
                            };
                            cum_targets
                                .iter()
                                .position(|t| pick_r <= t.1)
                                .unwrap_or(cum_targets.len() - 1)
                        };
                        pending.push((wx, wy, wz, old_id, tidx));
                    }
                }
            }
        }
    }

    // Resolve target IDs with intelligent `preserve_properties` caching
    let mut id_map: HashMap<(u16, usize), u16> = HashMap::new();
    let mut resolved_edits: Vec<(i32, i32, i32, u16)> = Vec::with_capacity(pending.len());
    for (wx, wy, wz, old_id, tidx) in pending {
        let new_id = if let Some(&nid) = id_map.get(&(old_id, tidx)) {
            nid
        } else {
            let target_raw = &cum_targets[tidx].0;
            let t_norm = target_raw.trim().to_lowercase();
            let t_short = t_norm.strip_prefix("minecraft:").unwrap_or(&t_norm);
            let nid = if t_short == "air" || t_short == "cave_air" || t_short == "void_air" {
                0
            } else if preserve_props && !t_short.contains('[') {
                let src_vis = world.palette.vis(old_id);
                let src_base = src_vis.base_name.clone();
                let src_spec = src_vis.full_spec.clone();
                let dst_base = t_short;
                let compat = src_base == dst_base
                    || (state_family(&src_base).is_some()
                        && state_family(&src_base) == state_family(dst_base));
                if compat {
                    if let Some(br) = src_spec.find('[') {
                        let combined = format!("{}{}", target_raw, &src_spec[br..]);
                        world.palette.get_or_insert(&combined)
                    } else {
                        world.palette.get_or_insert(target_raw)
                    }
                } else {
                    world.palette.get_or_insert(target_raw)
                }
            } else {
                world.palette.get_or_insert(target_raw)
            };
            id_map.insert((old_id, tidx), nid);
            nid
        };
        if new_id != old_id {
            resolved_edits.push((wx, wy, wz, new_id));
        }
    }

    let replaced_count = resolved_edits.len();
    let dirty = if replaced_count > 0 {
        world.begin_tx("replace_blocks", replaced_count > 60_000);
        for (wx, wy, wz, nid) in resolved_edits {
            world.set_id(wx, wy, wz, nid);
        }
        world.commit_tx()
    } else {
        HashSet::new()
    };

    Ok((
        serde_json::json!({
            "ok": true,
            "shape": shape,
            "scanned_non_air": scanned_non_air,
            "replaced_blocks": replaced_count,
            "dirty_chunks": dirty.len(),
            "preserve_properties": preserve_props
        }),
        dirty,
    ))
}

pub fn op_inspect_region(
    world: &mut World,
    args: &Value,
) -> Result<(serde_json::Value, HashSet<(i32, i32)>), String> {
    let mode = j_str(args, "mode", "palette_stats").trim().to_lowercase();
    let (xa, xb, ya, yb, za, zb) = parse_bounds_args(world, args)?;
    let box_vol = ((xb - xa + 1).max(0) as u64)
        .saturating_mul((yb - ya + 1).max(0) as u64)
        .saturating_mul((zb - za + 1).max(0) as u64);

    match mode.as_str() {
        "palette_stats" | "stats" => {
            let detailed = j_bool(args, "detailed_states", false);
            let top_n = j_i32(args, "top_n", 30).clamp(1, 100) as usize;
            let mut counts: HashMap<String, usize> = HashMap::new();
            let mut biome_counts: HashMap<String, usize> = HashMap::new();
            let mut non_air = 0usize;
            let (mut ox0, mut ox1) = (i32::MAX, i32::MIN);
            let (mut oy0, mut oy1) = (i32::MAX, i32::MIN);
            let (mut oz0, mut oz1) = (i32::MAX, i32::MIN);

            let cx0 = xa.div_euclid(16);
            let cx1 = xb.div_euclid(16);
            let cz0 = za.div_euclid(16);
            let cz1 = zb.div_euclid(16);
            let sy0 = ya.div_euclid(16);
            let sy1 = yb.div_euclid(16);

            for (&(cx, cz), col) in &world.chunks {
                if cx < cx0 || cx > cx1 || cz < cz0 || cz > cz1 {
                    continue;
                }
                let bx0 = cx * 16;
                let bz0 = cz * 16;
                // Sample 4x4 biome cells inside box
                for bz_cell in 0..4 {
                    let wz = bz0 + bz_cell * 4;
                    if wz + 3 < za || wz > zb {
                        continue;
                    }
                    for bx_cell in 0..4 {
                        let wx = bx0 + bx_cell * 4;
                        if wx + 3 < xa || wx > xb {
                            continue;
                        }
                        let bid = col.biomes[(bz_cell as usize) * 4 + (bx_cell as usize)];
                        let bname = world.biome_name(bid).to_string();
                        *biome_counts.entry(bname).or_insert(0) += 1;
                    }
                }
                for (&sy, sec) in col.sections.range(sy0..=sy1) {
                    if sec.non_air == 0 {
                        continue;
                    }
                    let by0 = sy * 16;
                    for ly in 0..16 {
                        let wy = by0 + ly as i32;
                        if wy < ya || wy > yb {
                            continue;
                        }
                        for lz in 0..16 {
                            let wz = bz0 + lz as i32;
                            if wz < za || wz > zb {
                                continue;
                            }
                            for lx in 0..16 {
                                let wx = bx0 + lx as i32;
                                if wx < xa || wx > xb {
                                    continue;
                                }
                                let gid = sec.get(lx, ly, lz);
                                if gid == 0 {
                                    continue;
                                }
                                non_air += 1;
                                ox0 = ox0.min(wx); ox1 = ox1.max(wx);
                                oy0 = oy0.min(wy); oy1 = oy1.max(wy);
                                oz0 = oz0.min(wz); oz1 = oz1.max(wz);
                                let vis = world.palette.vis(gid);
                                let key = if detailed {
                                    vis.full_spec.strip_prefix("minecraft:").unwrap_or(&vis.full_spec).to_string()
                                } else {
                                    vis.base_name.clone()
                                };
                                *counts.entry(key).or_insert(0) += 1;
                            }
                        }
                    }
                }
            }

            let mut sorted: Vec<(String, usize)> = counts.into_iter().collect();
            sorted.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            let top_blocks: Vec<Value> = sorted
                .iter()
                .take(top_n)
                .map(|(k, c)| {
                    let pct = if non_air > 0 { (*c as f64 * 1000.0 / non_air as f64).round() / 10.0 } else { 0.0 };
                    serde_json::json!({ "block": k, "count": c, "pct": pct })
                })
                .collect();

            let mut bes: Vec<Value> = Vec::new();
            for (&(bx, by, bz), be) in &world.block_entities {
                if bx >= xa && bx <= xb && by >= ya && by <= yb && bz >= za && bz <= zb {
                    bes.push(serde_json::json!({
                        "x": bx, "y": by, "z": bz, "kind": be.kind,
                        "front_lines": be.front_lines,
                        "patterns": be.patterns.len(),
                        "items": be.items.len()
                    }));
                }
            }
            let occupied = if non_air > 0 {
                Some(serde_json::json!({
                    "min_x": ox0, "max_x": ox1, "min_y": oy0, "max_y": oy1, "min_z": oz0, "max_z": oz1
                }))
            } else {
                None
            };

            Ok((
                serde_json::json!({
                    "ok": true,
                    "mode": "palette_stats",
                    "query_bounds": [xa, ya, za, xb, yb, zb],
                    "box_volume": box_vol,
                    "non_air_blocks": non_air,
                    "air_blocks": box_vol.saturating_sub(non_air as u64),
                    "unique_materials": sorted.len(),
                    "occupied_bounds": occupied,
                    "top_blocks": top_blocks,
                    "biomes": biome_counts,
                    "custom_block_entities": bes
                }),
                HashSet::new(),
            ))
        }
        "blocks" => {
            let max_blocks = j_i32(args, "max_blocks", 500).clamp(1, 4000) as usize;
            let include_air = j_bool(args, "include_air", false);
            let filter_raw = j_str(args, "filter", "").trim().to_lowercase();
            let filter = filter_raw.strip_prefix("minecraft:").unwrap_or(&filter_raw);
            let mut out: Vec<Value> = Vec::new();
            let mut total_matched = 0usize;

            if include_air {
                if box_vol > 250_000 {
                    return Err(format!("include_air=true box volume {} exceeds 250k safety limit; pass tighter bounds", box_vol));
                }
                for wy in ya..=yb {
                    for wz in za..=zb {
                        for wx in xa..=xb {
                            let gid = world.get_id(wx, wy, wz);
                            let vis = world.palette.vis(gid);
                            let short = vis.full_spec.strip_prefix("minecraft:").unwrap_or(&vis.full_spec);
                            if !filter.is_empty() && !short.contains(filter) && !glob_match(filter, &vis.base_name) {
                                continue;
                            }
                            total_matched += 1;
                            if out.len() < max_blocks {
                                out.push(serde_json::json!({ "x": wx, "y": wy, "z": wz, "block": short }));
                            }
                        }
                    }
                }
            } else {
                let cx0 = xa.div_euclid(16);
                let cx1 = xb.div_euclid(16);
                let cz0 = za.div_euclid(16);
                let cz1 = zb.div_euclid(16);
                let sy0 = ya.div_euclid(16);
                let sy1 = yb.div_euclid(16);
                let mut keys: Vec<(i32, i32)> = world
                    .chunks
                    .keys()
                    .copied()
                    .filter(|&(cx, cz)| cx >= cx0 && cx <= cx1 && cz >= cz0 && cz <= cz1)
                    .collect();
                keys.sort();
                for (cx, cz) in keys {
                    let col = &world.chunks[&(cx, cz)];
                    let bx0 = cx * 16;
                    let bz0 = cz * 16;
                    for (&sy, sec) in col.sections.range(sy0..=sy1) {
                        if sec.non_air == 0 { continue; }
                        let by0 = sy * 16;
                        for ly in 0..16 {
                            let wy = by0 + ly as i32;
                            if wy < ya || wy > yb { continue; }
                            for lz in 0..16 {
                                let wz = bz0 + lz as i32;
                                if wz < za || wz > zb { continue; }
                                for lx in 0..16 {
                                    let wx = bx0 + lx as i32;
                                    if wx < xa || wx > xb { continue; }
                                    let gid = sec.get(lx, ly, lz);
                                    if gid == 0 { continue; }
                                    let vis = world.palette.vis(gid);
                                    let short = vis.full_spec.strip_prefix("minecraft:").unwrap_or(&vis.full_spec);
                                    if !filter.is_empty() && !short.contains(filter) && !glob_match(filter, &vis.base_name) {
                                        continue;
                                    }
                                    total_matched += 1;
                                    if out.len() < max_blocks {
                                        out.push(serde_json::json!({ "x": wx, "y": wy, "z": wz, "block": short }));
                                    }
                                }
                            }
                        }
                    }
                }
            }

            Ok((
                serde_json::json!({
                    "ok": true,
                    "mode": "blocks",
                    "query_bounds": [xa, ya, za, xb, yb, zb],
                    "returned": out.len(),
                    "total_matched": total_matched,
                    "truncated": total_matched > out.len(),
                    "blocks": out
                }),
                HashSet::new(),
            ))
        }
        "slice_2d" | "slice" => {
            let y = j_i32(args, "y", (ya + yb) / 2);
            let max_span = 64;
            let (sx0, sx1) = if xb - xa + 1 > max_span {
                let mid = (xa + xb) / 2;
                (mid - max_span / 2, mid - max_span / 2 + max_span - 1)
            } else {
                (xa, xb)
            };
            let (sz0, sz1) = if zb - za + 1 > max_span {
                let mid = (za + zb) / 2;
                (mid - max_span / 2, mid - max_span / 2 + max_span - 1)
            } else {
                (za, zb)
            };

            let mut freq: HashMap<String, usize> = HashMap::new();
            for wz in sz0..=sz1 {
                for wx in sx0..=sx1 {
                    let gid = world.get_id(wx, y, wz);
                    if gid != 0 {
                        let bn = world.palette.vis(gid).base_name.clone();
                        if bn != "water" {
                            *freq.entry(bn).or_insert(0) += 1;
                        }
                    }
                }
            }
            let mut top: Vec<(String, usize)> = freq.into_iter().collect();
            top.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

            const SYMS: &[u8] = b"#ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789@$%&+=*";
            let mut blk_to_ch: HashMap<String, char> = HashMap::new();
            let mut legend = serde_json::Map::new();
            legend.insert(".".into(), Value::String("air".into()));
            for (idx, (bn, _)) in top.iter().enumerate() {
                let ch = if idx < SYMS.len() { SYMS[idx] as char } else { '?' };
                blk_to_ch.insert(bn.clone(), ch);
                if idx < SYMS.len() {
                    legend.insert(ch.to_string(), Value::String(bn.clone()));
                }
            }

            let mut rows: Vec<String> = Vec::with_capacity((sz1 - sz0 + 1) as usize);
            let mut saw_water = false;
            for wz in sz0..=sz1 {
                let mut row = String::with_capacity((sx1 - sx0 + 1) as usize);
                for wx in sx0..=sx1 {
                    let gid = world.get_id(wx, y, wz);
                    if gid == 0 {
                        row.push('.');
                    } else {
                        let bn = &world.palette.vis(gid).base_name;
                        if bn == "water" {
                            saw_water = true;
                            row.push('~');
                        } else {
                            row.push(*blk_to_ch.get(bn).unwrap_or(&'?'));
                        }
                    }
                }
                rows.push(row);
            }
            if saw_water {
                legend.insert("~".into(), Value::String("water".into()));
            }

            Ok((
                serde_json::json!({
                    "ok": true,
                    "mode": "slice_2d",
                    "y": y,
                    "x_range": [sx0, sx1],
                    "z_range": [sz0, sz1],
                    "legend": Value::Object(legend),
                    "rows": rows
                }),
                HashSet::new(),
            ))
        }
        "audit_floating" => {
            let auto_remove_max = j_i32(args, "auto_remove_max_size", 0).max(0) as usize;
            let largest_is_grounded = j_bool(args, "largest_is_grounded", true);
            let cx0 = xa.div_euclid(16);
            let cx1 = xb.div_euclid(16);
            let cz0 = za.div_euclid(16);
            let cz1 = zb.div_euclid(16);
            let sy0 = ya.div_euclid(16);
            let sy1 = yb.div_euclid(16);

            let mut solids: HashSet<(i32, i32, i32)> = HashSet::new();
            const MAX_AUDIT_VOXELS: usize = 5_000_000;

            for (&(cx, cz), col) in &world.chunks {
                if cx < cx0 || cx > cx1 || cz < cz0 || cz > cz1 {
                    continue;
                }
                let bx0 = cx * 16;
                let bz0 = cz * 16;
                for (&sy, sec) in col.sections.range(sy0..=sy1) {
                    if sec.non_air == 0 { continue; }
                    let by0 = sy * 16;
                    for ly in 0..16 {
                        let wy = by0 + ly as i32;
                        if wy < ya || wy > yb { continue; }
                        for lz in 0..16 {
                            let wz = bz0 + lz as i32;
                            if wz < za || wz > zb { continue; }
                            for lx in 0..16 {
                                let wx = bx0 + lx as i32;
                                if wx < xa || wx > xb { continue; }
                                let gid = sec.get(lx, ly, lz);
                                if gid == 0 { continue; }
                                let bn = &world.palette.vis(gid).base_name;
                                if bn == "water" || bn == "lava" { continue; }
                                if solids.len() >= MAX_AUDIT_VOXELS {
                                    return Err(format!(
                                        "audit_floating region exceeds {} solid voxels; inspect a tighter sub-box",
                                        MAX_AUDIT_VOXELS
                                    ));
                                }
                                solids.insert((wx, wy, wz));
                            }
                        }
                    }
                }
            }

            let is_solid_outside = |w: &World, x: i32, y: i32, z: i32| -> bool {
                let id = w.get_id(x, y, z);
                if id == 0 { return false; }
                let bn = &w.palette.vis(id).base_name;
                bn != "water" && bn != "lava"
            };

            let mut visited: HashSet<(i32, i32, i32)> = HashSet::with_capacity(solids.len());
            let mut comps: Vec<(bool, Vec<(i32, i32, i32)>)> = Vec::new();
            let dirs = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)];

            for &start in &solids {
                if visited.contains(&start) {
                    continue;
                }
                let mut q = VecDeque::new();
                let mut members = Vec::new();
                let mut grounded = false;
                visited.insert(start);
                q.push_back(start);

                while let Some((x, y, z)) = q.pop_front() {
                    if y == ya || y <= world.min_y_limit {
                        grounded = true;
                    }
                    members.push((x, y, z));
                    for (dx, dy, dz) in dirs {
                        let nx = x + dx;
                        let ny = y + dy;
                        let nz = z + dz;
                        if nx < xa || nx > xb || ny < ya || ny > yb || nz < za || nz > zb {
                            if !grounded && is_solid_outside(world, nx, ny, nz) {
                                grounded = true;
                            }
                            continue;
                        }
                        if solids.contains(&(nx, ny, nz)) && visited.insert((nx, ny, nz)) {
                            q.push_back((nx, ny, nz));
                        }
                    }
                }
                comps.push((grounded, members));
            }

            // Treat the single largest connected component as grounded anchor (works even for sky islands!)
            if largest_is_grounded && !comps.is_empty() {
                if let Some((best_i, _)) = comps.iter().enumerate().max_by_key(|(_, c)| c.1.len()) {
                    comps[best_i].0 = true;
                }
            }

            let mut floating_clusters: Vec<Value> = Vec::new();
            let mut floating_voxels = 0usize;
            let mut to_remove: Vec<(i32, i32, i32)> = Vec::new();
            let mut removed_clusters = 0usize;

            // Sort smallest/most notable first
            comps.sort_by_key(|(_, m)| m.len());
            for (grounded, members) in comps {
                if grounded {
                    continue;
                }
                floating_voxels += members.len();
                let (mut fx0, mut fx1) = (i32::MAX, i32::MIN);
                let (mut fy0, mut fy1) = (i32::MAX, i32::MIN);
                let (mut fz0, mut fz1) = (i32::MAX, i32::MIN);
                for &(x, y, z) in &members {
                    fx0 = fx0.min(x); fx1 = fx1.max(x);
                    fy0 = fy0.min(y); fy1 = fy1.max(y);
                    fz0 = fz0.min(z); fz1 = fz1.max(z);
                }
                let sample_blk = world.palette.vis(world.get_id(members[0].0, members[0].1, members[0].2)).base_name.clone();
                let will_remove = auto_remove_max > 0 && members.len() <= auto_remove_max;
                if will_remove {
                    removed_clusters += 1;
                    to_remove.extend_from_slice(&members);
                }
                if floating_clusters.len() < 40 {
                    floating_clusters.push(serde_json::json!({
                        "size": members.len(),
                        "sample_block": sample_blk,
                        "bbox": [fx0, fy0, fz0, fx1, fy1, fz1],
                        "removed": will_remove
                    }));
                }
            }

            let removed_voxels = to_remove.len();
            let dirty = if !to_remove.is_empty() {
                world.begin_tx("audit_floating_clean", removed_voxels > 60_000);
                for (x, y, z) in to_remove {
                    world.set_id(x, y, z, 0);
                }
                world.commit_tx()
            } else {
                HashSet::new()
            };

            Ok((
                serde_json::json!({
                    "ok": true,
                    "mode": "audit_floating",
                    "query_bounds": [xa, ya, za, xb, yb, zb],
                    "solid_voxels_checked": solids.len(),
                    "floating_clusters": floating_clusters.len(),
                    "floating_voxels": floating_voxels,
                    "removed_clusters": removed_clusters,
                    "removed_voxels": removed_voxels,
                    "dirty_chunks": dirty.len(),
                    "clusters": floating_clusters
                }),
                dirty,
            ))
        }
        "audit_micro" => {
            // Vanilla-first Micro-Architecture Structural & Sub-Voxel Quality Auditor!
            // Detects incomplete doors/beds, unsupported torches/pots/lanterns/carpets/wall-mounted decor,
            // floating reversed open trapdoors, unjoined stair corners, and blocked doorways.
            fn prop_val<'a>(spec: &'a str, key: &str) -> Option<&'a str> {
                let start = spec.find('[')?;
                let inner = spec[start + 1..].trim_end_matches(']');
                for kv in inner.split(',') {
                    if let Some(eq) = kv.find('=') {
                        if kv[..eq].trim() == key {
                            return Some(kv[eq + 1..].trim());
                        }
                    }
                }
                None
            }
            fn back_dir(facing: &str) -> (i32, i32) {
                match facing {
                    "north" => (0, 1),
                    "south" => (0, -1),
                    "west" => (1, 0),
                    "east" => (-1, 0),
                    _ => (0, 1),
                }
            }
            fn is_air_or_water(w: &World, x: i32, y: i32, z: i32) -> bool {
                let id = w.get_id(x, y, z);
                id == 0 || w.palette.vis(id).is_water
            }

            let cx0 = xa.div_euclid(16);
            let cx1 = xb.div_euclid(16);
            let cz0 = za.div_euclid(16);
            let cz1 = zb.div_euclid(16);
            let sy0 = ya.div_euclid(16);
            let sy1 = yb.div_euclid(16);

            let mut total_solid = 0usize;
            let mut sub_voxel_blocks = 0usize;
            let mut distinct_mats: HashSet<String> = HashSet::new();
            let (mut bx_min, mut bx_max) = (i32::MAX, i32::MIN);
            let (mut by_min, mut by_max) = (i32::MAX, i32::MIN);
            let (mut bz_min, mut bz_max) = (i32::MAX, i32::MIN);

            let mut incomplete_doors: Vec<Value> = Vec::new();
            let mut incomplete_beds: Vec<Value> = Vec::new();
            let mut unsupported_decor: Vec<Value> = Vec::new();
            let mut floating_open_trapdoors: Vec<Value> = Vec::new();
            let mut unjoined_stair_corners: Vec<Value> = Vec::new();
            let mut blocked_doorways: Vec<Value> = Vec::new();
            const MAX_PER_CAT: usize = 30;
            const MAX_MICRO_VOXELS: usize = 500_000;

            for (&(cx, cz), col) in &world.chunks {
                if cx < cx0 || cx > cx1 || cz < cz0 || cz > cz1 {
                    continue;
                }
                let bx0 = cx * 16;
                let bz0 = cz * 16;
                for (&sy, sec) in col.sections.range(sy0..=sy1) {
                    if sec.non_air == 0 {
                        continue;
                    }
                    let by0 = sy * 16;
                    for ly in 0..16 {
                        let wy = by0 + ly as i32;
                        if wy < ya || wy > yb {
                            continue;
                        }
                        for lz in 0..16 {
                            let wz = bz0 + lz as i32;
                            if wz < za || wz > zb {
                                continue;
                            }
                            for lx in 0..16 {
                                let wx = bx0 + lx as i32;
                                if wx < xa || wx > xb {
                                    continue;
                                }
                                let gid = sec.get(lx, ly, lz);
                                if gid == 0 {
                                    continue;
                                }
                                let vis = world.palette.vis(gid);
                                if vis.is_water || vis.base_name == "lava" {
                                    continue;
                                }
                                total_solid += 1;
                                if total_solid > MAX_MICRO_VOXELS {
                                    return Err(format!(
                                        "audit_micro region exceeds {} solid voxels; pass a tighter bounding box around the building",
                                        MAX_MICRO_VOXELS
                                    ));
                                }
                                if vis.shape != crate::palette::BlockShape::FullCube {
                                    sub_voxel_blocks += 1;
                                }
                                distinct_mats.insert(vis.base_name.clone());
                                bx_min = bx_min.min(wx); bx_max = bx_max.max(wx);
                                by_min = by_min.min(wy); by_max = by_max.max(wy);
                                bz_min = bz_min.min(wz); bz_max = bz_max.max(wz);

                                let base = vis.base_name.as_str();
                                let spec = vis.full_spec.as_str();

                                // 1. Incomplete 2-block doors + blocked doorway check
                                if base.ends_with("_door") {
                                    let half = prop_val(spec, "half").unwrap_or("lower");
                                    if half == "lower" {
                                        let abv = world.palette.vis(world.get_id(wx, wy + 1, wz));
                                        if !abv.base_name.ends_with("_door")
                                            || prop_val(&abv.full_spec, "half") != Some("upper")
                                        {
                                            if incomplete_doors.len() < MAX_PER_CAT {
                                                incomplete_doors.push(serde_json::json!({
                                                    "pos": [wx, wy, wz],
                                                    "block": spec,
                                                    "reason": "lower door missing matching half=upper above"
                                                }));
                                            }
                                        }
                                        let facing = prop_val(spec, "facing").unwrap_or("north");
                                        let (bdx, bdz) = back_dir(facing);
                                        let front_blocked = world.palette.vis(world.get_id(wx - bdx, wy, wz - bdz)).is_full_cube
                                            || world.palette.vis(world.get_id(wx - bdx, wy + 1, wz - bdz)).is_full_cube;
                                        let back_blocked = world.palette.vis(world.get_id(wx + bdx, wy, wz + bdz)).is_full_cube
                                            || world.palette.vis(world.get_id(wx + bdx, wy + 1, wz + bdz)).is_full_cube;
                                        if front_blocked && back_blocked && blocked_doorways.len() < MAX_PER_CAT {
                                            blocked_doorways.push(serde_json::json!({
                                                "pos": [wx, wy, wz],
                                                "block": spec,
                                                "reason": "doorway blocked on both front and back sides"
                                            }));
                                        }
                                    } else if half == "upper" {
                                        let blw = world.palette.vis(world.get_id(wx, wy - 1, wz));
                                        if !blw.base_name.ends_with("_door") {
                                            if incomplete_doors.len() < MAX_PER_CAT {
                                                incomplete_doors.push(serde_json::json!({
                                                    "pos": [wx, wy, wz],
                                                    "block": spec,
                                                    "reason": "upper door missing half=lower below"
                                                }));
                                            }
                                        }
                                    }
                                }

                                // 2. Incomplete 2-block beds
                                if base.ends_with("_bed") {
                                    let has_pair = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dz)| {
                                        world.palette.vis(world.get_id(wx + dx, wy, wz + dz)).base_name == base
                                    });
                                    if !has_pair && incomplete_beds.len() < MAX_PER_CAT {
                                        incomplete_beds.push(serde_json::json!({
                                            "pos": [wx, wy, wz],
                                            "block": spec,
                                            "reason": "single bed block missing matching head/foot neighbor"
                                        }));
                                    }
                                }

                                // 3. Unsupported floor/ceiling/wall micro-decor
                                let is_unlit_pergola_campfire = (base == "campfire" || base == "soul_campfire")
                                    && prop_val(spec, "lit") == Some("false")
                                    && (!is_air_or_water(world, wx + 1, wy, wz)
                                        || !is_air_or_water(world, wx - 1, wy, wz)
                                        || !is_air_or_water(world, wx, wy, wz + 1)
                                        || !is_air_or_water(world, wx, wy, wz - 1));
                                let is_floor_decor = !is_unlit_pergola_campfire
                                    && (matches!(
                                        base,
                                        "torch" | "soul_torch" | "redstone_torch" | "flower_pot" | "cake"
                                            | "lectern" | "campfire" | "soul_campfire" | "brewing_stand"
                                            | "rail" | "powered_rail" | "detector_rail" | "activator_rail"
                                    ) || base.starts_with("potted_")
                                        || base.ends_with("_carpet")
                                        || base.ends_with("_pressure_plate")
                                        || base.ends_with("_candle"));
                                if is_floor_decor && is_air_or_water(world, wx, wy - 1, wz) {
                                    if unsupported_decor.len() < MAX_PER_CAT {
                                        unsupported_decor.push(serde_json::json!({
                                            "pos": [wx, wy, wz],
                                            "block": spec,
                                            "reason": "floor decor resting on air/water"
                                        }));
                                    }
                                } else if base == "lantern" || base == "soul_lantern" || base == "copper_lantern" || base.ends_with("_lantern") {
                                    let hanging = prop_val(spec, "hanging") == Some("true");
                                    if hanging && is_air_or_water(world, wx, wy + 1, wz) {
                                        if unsupported_decor.len() < MAX_PER_CAT {
                                            unsupported_decor.push(serde_json::json!({
                                                "pos": [wx, wy, wz],
                                                "block": spec,
                                                "reason": "hanging=true lantern has air above"
                                            }));
                                        }
                                    } else if !hanging && is_air_or_water(world, wx, wy - 1, wz) {
                                        if unsupported_decor.len() < MAX_PER_CAT {
                                            unsupported_decor.push(serde_json::json!({
                                                "pos": [wx, wy, wz],
                                                "block": spec,
                                                "reason": "standing lantern has air below (set hanging=true or place support)"
                                            }));
                                        }
                                    }
                                } else if base.ends_with("_hanging_sign") && !base.ends_with("_wall_hanging_sign") {
                                    if is_air_or_water(world, wx, wy + 1, wz) && unsupported_decor.len() < MAX_PER_CAT {
                                        unsupported_decor.push(serde_json::json!({
                                            "pos": [wx, wy, wz],
                                            "block": spec,
                                            "reason": "ceiling hanging_sign has air above"
                                        }));
                                    }
                                } else if base == "wall_torch"
                                    || base == "soul_wall_torch"
                                    || base == "redstone_wall_torch"
                                    || base.ends_with("_wall_sign")
                                    || base.ends_with("_wall_banner")
                                    || base == "ladder"
                                    || base == "tripwire_hook"
                                    || (base.ends_with("_button") && prop_val(spec, "face") == Some("wall"))
                                {
                                    let facing = prop_val(spec, "facing").unwrap_or("north");
                                    let (bdx, bdz) = back_dir(facing);
                                    if is_air_or_water(world, wx + bdx, wy, wz + bdz) && unsupported_decor.len() < MAX_PER_CAT {
                                        unsupported_decor.push(serde_json::json!({
                                            "pos": [wx, wy, wz],
                                            "block": spec,
                                            "reason": format!("wall-mounted block facing={} has air behind at ({},{},{})", facing, wx + bdx, wy, wz + bdz)
                                        }));
                                    }
                                }

                                // 4. Floating or reversed open trapdoors (classic AI micro-build error!)
                                if base.ends_with("_trapdoor") && prop_val(spec, "open") == Some("true") {
                                    let facing = prop_val(spec, "facing").unwrap_or("north");
                                    let (bdx, bdz) = back_dir(facing);
                                    let back_empty = is_air_or_water(world, wx + bdx, wy, wz + bdz);
                                    if back_empty {
                                        let any_anchor = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)]
                                            .iter()
                                            .any(|&(dx, dy, dz)| !is_air_or_water(world, wx + dx, wy + dy, wz + dz));
                                        let front_solid = !is_air_or_water(world, wx - bdx, wy, wz - bdz);
                                        if (!any_anchor || front_solid) && floating_open_trapdoors.len() < MAX_PER_CAT {
                                            floating_open_trapdoors.push(serde_json::json!({
                                                "pos": [wx, wy, wz],
                                                "block": spec,
                                                "reason": if !any_anchor {
                                                    "open trapdoor completely floating in air"
                                                } else {
                                                    "open trapdoor facing may be reversed (solid block is in front, air behind hinge face)"
                                                }
                                            }));
                                        }
                                    }
                                }

                                // 5. Unjoined perpendicular stair corners (hint to run ouranos_resolve_world)
                                if let crate::palette::BlockShape::Stair { facing, top, shape_kind } = vis.shape {
                                    if shape_kind == 0 && unjoined_stair_corners.len() < MAX_PER_CAT {
                                        let (fdx, fdz) = match facing {
                                            0 => (0, -1),
                                            1 => (0, 1),
                                            2 => (-1, 0),
                                            _ => (1, 0),
                                        };
                                        let opp = match facing { 0 => 1, 1 => 0, 2 => 3, _ => 2 };
                                        let check_perp = |nx: i32, nz: i32| -> bool {
                                            matches!(
                                                world.palette.vis(world.get_id(nx, wy, nz)).shape,
                                                crate::palette::BlockShape::Stair { facing: nf, top: nt, .. }
                                                if nt == top && nf != facing && nf != opp
                                            )
                                        };
                                        if check_perp(wx + fdx, wz + fdz) || check_perp(wx - fdx, wz - fdz) {
                                            unjoined_stair_corners.push(serde_json::json!({
                                                "pos": [wx, wy, wz],
                                                "block": spec,
                                                "reason": "perpendicular stair neighbor still shape=straight (run ouranos_resolve_world)"
                                            }));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            let sub_pct = if total_solid > 0 {
                ((sub_voxel_blocks as f64 / total_solid as f64) * 1000.0).round() / 10.0
            } else {
                0.0
            };
            let issue_count = incomplete_doors.len()
                + incomplete_beds.len()
                + unsupported_decor.len()
                + floating_open_trapdoors.len()
                + unjoined_stair_corners.len()
                + blocked_doorways.len();
            let bbox_size = if bx_max >= bx_min {
                [bx_max - bx_min + 1, by_max - by_min + 1, bz_max - bz_min + 1]
            } else {
                [0, 0, 0]
            };

            Ok((
                serde_json::json!({
                    "ok": true,
                    "mode": "audit_micro",
                    "query_bounds": [xa, ya, za, xb, yb, zb],
                    "bbox_size": bbox_size,
                    "total_solid_blocks": total_solid,
                    "sub_voxel_blocks": sub_voxel_blocks,
                    "sub_voxel_ratio_pct": sub_pct,
                    "distinct_materials": distinct_mats.len(),
                    "issue_count": issue_count,
                    "incomplete_doors": incomplete_doors,
                    "incomplete_beds": incomplete_beds,
                    "unsupported_decor": unsupported_decor,
                    "floating_open_trapdoors": floating_open_trapdoors,
                    "unjoined_stair_corners": unjoined_stair_corners,
                    "blocked_doorways": blocked_doorways
                }),
                HashSet::new(),
            ))
        }
        "audit_interior" => {
            let walk_start = args
                .get("walk_start")
                .and_then(|v| v.as_array())
                .and_then(|a| {
                    if a.len() == 3 {
                        Some([
                            a[0].as_i64()? as i32,
                            a[1].as_i64()? as i32,
                            a[2].as_i64()? as i32,
                        ])
                    } else {
                        None
                    }
                });
            let max_rooms = j_i32(args, "max_rooms", 16).clamp(1, 24) as usize;
            let rep = crate::interior::analyze_interior(world, [xa, ya, za, xb, yb, zb], walk_start, max_rooms)?;
            Ok((rep.to_json(), HashSet::new()))
        }
        "text_audit" | "audit_all" => {
            let rep = crate::text_vision::run_text_audit(world, args)?;
            Ok((rep, HashSet::new()))
        }
        "audit_macro" | "macro_audit" => {
            let rep = crate::macro_arch::run_macro_audit(world, args)?;
            Ok((rep, HashSet::new()))
        }
        "audit_enclosure" | "audit_leaks" | "enclosure_audit" => {
            let rep = crate::enclosure::run_enclosure_audit(world, args)?;
            Ok((rep, HashSet::new()))
        }
        "audit_chinese" | "chinese_audit" | "audit_east_asian" => {
            let rep = crate::enclosure::run_chinese_audit(world, args)?;
            Ok((rep, HashSet::new()))
        }
        "audit_perception" | "perception_audit" | "audit_gestalt" => {
            let rep = crate::morphogen::run_perception_audit(world, args)?;
            Ok((rep, HashSet::new()))
        }
        _ => Err(format!("Unknown inspect mode '{}'; use palette_stats|blocks|slice_2d|audit_floating|audit_micro|audit_interior|text_audit|audit_macro|audit_enclosure|audit_chinese|audit_perception|material_list", mode)),
    }
}

fn infer_be_kind(explicit: &str, base: &str) -> String {
    let e = explicit.trim().to_lowercase();
    if !e.is_empty() {
        return e;
    }
    if base.ends_with("_hanging_sign") {
        "hanging_sign".into()
    } else if base.ends_with("_sign") {
        "sign".into()
    } else if base.ends_with("_banner") {
        "banner".into()
    } else if base == "chiseled_bookshelf" {
        "chiseled_bookshelf".into()
    } else if base.ends_with("_shelf") {
        "shelf".into()
    } else if base == "chest" || base == "trapped_chest" {
        "chest".into()
    } else if base == "barrel" {
        "barrel".into()
    } else if base == "beacon" {
        "beacon".into()
    } else {
        base.to_string()
    }
}

fn default_block_for_be_kind(kind: &str) -> Option<&'static str> {
    match kind {
        "sign" => Some("oak_sign"),
        "hanging_sign" => Some("oak_hanging_sign"),
        "banner" => Some("white_banner"),
        "chest" => Some("chest"),
        "barrel" => Some("barrel"),
        "chiseled_bookshelf" => Some("chiseled_bookshelf[facing=north]"),
        "shelf" => Some("oak_shelf[facing=north]"),
        "beacon" => Some("beacon"),
        _ => None,
    }
}

fn extract_facing(full_spec: &str) -> String {
    if let Some(br) = full_spec.find('[') {
        let inner = full_spec[br + 1..].trim_end_matches(']');
        for kv in inner.split(',') {
            if let Some(rest) = kv.trim().strip_prefix("facing=") {
                if matches!(rest, "north" | "south" | "east" | "west") {
                    return rest.to_string();
                }
            }
        }
    }
    "north".to_string()
}

pub fn op_set_block_entity(
    world: &mut World,
    args: &Value,
) -> Result<(serde_json::Value, HashSet<(i32, i32)>), String> {
    let entries: Vec<&Value> = if let Some(arr) = args.get("entries").and_then(|v| v.as_array()) {
        if arr.is_empty() {
            return Err("ouranos_set_block_entity 'entries' array cannot be empty".into());
        }
        arr.iter().collect()
    } else {
        vec![args]
    };

    world.begin_tx("set_block_entity", false);
    let mut configured = 0usize;
    let mut placed_blocks = 0usize;
    let mut summary: Vec<Value> = Vec::new();

    for entry in entries {
        let x = entry.get("x").and_then(|v| v.as_i64()).ok_or("Missing integer 'x'")? as i32;
        let y = entry.get("y").and_then(|v| v.as_i64()).ok_or("Missing integer 'y'")? as i32;
        let z = entry.get("z").and_then(|v| v.as_i64()).ok_or("Missing integer 'z'")? as i32;

        let explicit_kind = j_str(entry, "kind", "");
        if let Some(blk) = entry.get("block").and_then(|v| v.as_str()) {
            if !blk.trim().is_empty() {
                let bid = world.palette.get_or_insert(blk.trim());
                world.set_id(x, y, z, bid);
                placed_blocks += 1;
            }
        } else if world.get_id(x, y, z) == 0 {
            if let Some(def_blk) = default_block_for_be_kind(&explicit_kind.trim().to_lowercase()) {
                let bid = world.palette.get_or_insert(def_blk);
                world.set_id(x, y, z, bid);
                placed_blocks += 1;
            } else {
                let _ = world.commit_tx();
                return Err(format!(
                    "No block exists at ({},{},{}); specify 'block' (e.g. 'oak_sign[rotation=8]', 'blue_wall_banner[facing=south]', 'chiseled_bookshelf[facing=north]')",
                    x, y, z
                ));
            }
        }

        let cur_id = world.get_id(x, y, z);
        let cur_base = world.palette.vis(cur_id).base_name.clone();
        let cur_spec = world.palette.vis(cur_id).full_spec.clone();
        let kind = infer_be_kind(explicit_kind, &cur_base);

        // Parse sign lines
        let parse_lines = |k: &str| -> Vec<String> {
            entry
                .get(k)
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .take(4)
                        .map(|s| s.as_str().unwrap_or("").to_string())
                        .collect()
                })
                .unwrap_or_default()
        };
        let mut front_lines = parse_lines("front_lines");
        if front_lines.is_empty() {
            front_lines = parse_lines("lines");
        }
        let back_lines = parse_lines("back_lines");
        let text_color = j_str(entry, "text_color", "black").trim().to_lowercase();
        let glowing = j_bool(entry, "glowing", false);

        // Parse heraldry banner patterns: [["cross","yellow"], ...] OR [{"pattern":"cross","color":"yellow"}]
        let mut patterns: Vec<BannerPattern> = Vec::new();
        if let Some(arr) = entry.get("patterns").and_then(|v| v.as_array()) {
            for p in arr {
                if let Some(pair) = p.as_array() {
                    if pair.len() >= 2 {
                        let pat = pair[0].as_str().unwrap_or("").trim().to_lowercase();
                        let col = pair[1].as_str().unwrap_or("white").trim().to_lowercase();
                        if !pat.is_empty() {
                            patterns.push(BannerPattern { pattern: pat, color: col });
                        }
                    }
                } else if let Some(obj) = p.as_object() {
                    let pat = obj.get("pattern").and_then(|v| v.as_str()).unwrap_or("").trim().to_lowercase();
                    let col = obj.get("color").and_then(|v| v.as_str()).unwrap_or("white").trim().to_lowercase();
                    if !pat.is_empty() {
                        patterns.push(BannerPattern { pattern: pat, color: col });
                    }
                }
            }
        }

        // Parse container/bookshelf/shelf items
        let mut items: Vec<SlotItem> = Vec::new();
        if let Some(arr) = entry.get("items").and_then(|v| v.as_array()) {
            for (idx, it) in arr.iter().enumerate() {
                if let Some(s) = it.as_str() {
                    if !s.trim().is_empty() {
                        items.push(SlotItem {
                            slot: idx as i8,
                            id: s.trim().to_lowercase(),
                            count: 1,
                        });
                    }
                } else if let Some(obj) = it.as_object() {
                    let slot = obj.get("slot").and_then(|v| v.as_i64()).unwrap_or(idx as i64) as i8;
                    let id = obj.get("id").and_then(|v| v.as_str()).unwrap_or("").trim().to_lowercase();
                    let count = obj.get("count").and_then(|v| v.as_i64()).unwrap_or(1).clamp(1, 64) as i32;
                    if !id.is_empty() {
                        items.push(SlotItem { slot, id, count });
                    }
                }
            }
        }

        let custom_name = entry
            .get("custom_name")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty());

        // Auto-sync visual `slot_N_occupied=true` blockstate on `chiseled_bookshelf` so books show in-game!
        if cur_base == "chiseled_bookshelf" && !items.is_empty() {
            let facing = extract_facing(&cur_spec);
            let mut occ = [false; 6];
            for it in &items {
                if it.slot >= 0 && (it.slot as usize) < 6 {
                    occ[it.slot as usize] = true;
                }
            }
            let updated_spec = format!(
                "chiseled_bookshelf[facing={},slot_0_occupied={},slot_1_occupied={},slot_2_occupied={},slot_3_occupied={},slot_4_occupied={},slot_5_occupied={}]",
                facing, occ[0], occ[1], occ[2], occ[3], occ[4], occ[5]
            );
            let nid = world.palette.get_or_insert(&updated_spec);
            world.set_id(x, y, z, nid);
            placed_blocks += 1;
        }

        let data = BlockEntityData {
            kind: kind.clone(),
            front_lines,
            back_lines,
            text_color,
            glowing,
            patterns,
            items,
            custom_name,
            skull: None,
        };
        world.set_block_entity(x, y, z, data);
        configured += 1;
        if summary.len() < 32 {
            summary.push(serde_json::json!({ "x": x, "y": y, "z": z, "kind": kind }));
        }
    }

    let dirty = world.commit_tx();
    if dirty.is_empty() && configured > 0 {
        world.revision = world.revision.wrapping_add(1);
    }

    Ok((
        serde_json::json!({
            "ok": true,
            "configured": configured,
            "placed_or_updated_blocks": placed_blocks,
            "total_custom_block_entities": world.block_entities.len(),
            "dirty_chunks": dirty.len(),
            "entries": summary
        }),
        dirty,
    ))
}

/// --------------------------------------------------------------------------
/// v0.5.0: GPU/CPU Physical Hydraulic Erosion over Existing Terrain (`ouranos_erode_terrain`)
/// --------------------------------------------------------------------------
pub fn op_erode_terrain(
    world: &mut World,
    args: &Value,
) -> Result<(serde_json::Value, HashSet<(i32, i32)>), String> {
    let cx = j_i32(args, "cx", 0);
    let cz = j_i32(args, "cz", 0);
    let rx = j_i32(args, "rx", j_i32(args, "radius", 96)).clamp(8, 512);
    let rz = j_i32(args, "rz", rx).clamp(8, 512);
    let w_span = (rx * 2 + 1) as usize;
    let d_span = (rz * 2 + 1) as usize;
    let x0 = cx - rx;
    let z0 = cz - rz;

    let droplets = args
        .get("droplets")
        .or_else(|| args.get("iterations"))
        .and_then(|v| v.as_u64())
        .map(|v| (v as u32).clamp(200, 500_000))
        .unwrap_or(((w_span * d_span) as u32).clamp(16_000, 200_000));
    let strength = j_f32(args, "strength", 1.0).clamp(0.15, 3.0);
    let water_y = j_i32(args, "water_y", 62);
    let snow_y = j_i32(args, "snow_y", 180);
    let repaint_strata = j_bool(args, "repaint_strata", true);
    let seed = j_i32(args, "seed", 2026) as u32;

    // Sample existing solid terrain height (skipping leaves, logs, water, flowers so structures/trees aren't misread as cliffs!)
    let mut orig_h = vec![0i32; w_span * d_span];
    let mut has_col = vec![false; w_span * d_span];
    let mut sum_h = 0i64;
    let mut cnt_h = 0i64;

    for dz in 0..d_span {
        let wz = z0 + dz as i32;
        for dx in 0..w_span {
            let wx = x0 + dx as i32;
            let top = world.surface_y(wx, wz, None);
            if top > world.min_y_limit {
                let mut ty = top;
                while ty > world.min_y_limit {
                    let id = world.get_id(wx, ty, wz);
                    if id == 0 {
                        ty -= 1;
                        continue;
                    }
                    let bn = &world.palette.vis(id).base_name;
                    if bn == "water" || bn.ends_with("_leaves") || bn.ends_with("_log") || bn == "short_grass" || bn == "fern" {
                        ty -= 1;
                        continue;
                    }
                    break;
                }
                orig_h[dz * w_span + dx] = ty;
                has_col[dz * w_span + dx] = true;
                sum_h += ty as i64;
                cnt_h += 1;
            }
        }
    }
    if cnt_h == 0 {
        return Err("No terrain found inside erosion bounds; sculpt terrain first or adjust cx/cz/rx/rz".into());
    }
    let avg_h = (sum_h / cnt_h) as f32;
    let heights_in: Vec<f32> = (0..w_span * d_span)
        .map(|i| if has_col[i] { orig_h[i] as f32 } else { avg_h })
        .collect();

    let (eroded_h, wear, used_gpu) =
        crate::ops::erode_heightmap_gpu_or_cpu(&heights_in, w_span, d_span, droplets, strength, seed);

    let id_rock = world.palette.get_or_insert(j_str(args, "rock", "stone"));
    let id_cliff = world.palette.get_or_insert(j_str(args, "cliff", "andesite"));
    let id_tuff = world.palette.get_or_insert("tuff");
    let id_gravel = world.palette.get_or_insert(j_str(args, "scree", "gravel"));
    let id_cobble = world.palette.get_or_insert("cobblestone");
    let id_snow = world.palette.get_or_insert("snow_block");
    let id_water = world.palette.get_or_insert("water");

    let lo_clamp = world.min_y_limit + 2;
    let hi_clamp = world.max_y_limit - 4;
    let mut carved_cols = 0usize;
    let mut deposited_cols = 0usize;

    world.begin_tx("erode_terrain", w_span * d_span > 8_000);
    for dz in 0..d_span {
        let wz = z0 + dz as i32;
        for dx in 0..w_span {
            let idx = dz * w_span + dx;
            if !has_col[idx] {
                continue;
            }
            let wx = x0 + dx as i32;
            let oh = orig_h[idx];
            let nh = (eroded_h[idx].round() as i32).clamp(lo_clamp, hi_clamp);
            let wv = wear[idx];
            if nh < oh {
                carved_cols += 1;
                for y in (nh + 1)..=oh {
                    world.set_id(wx, y, wz, if y <= water_y { id_water } else { 0 });
                }
            } else if nh > oh {
                deposited_cols += 1;
                for y in (oh + 1)..=nh {
                    let dep_blk = if y == nh {
                        if nh >= snow_y { id_snow } else if (wx + wz).rem_euclid(3) == 0 { id_cobble } else { id_gravel }
                    } else {
                        id_rock
                    };
                    world.set_id(wx, y, wz, dep_blk);
                }
            }
            if repaint_strata && nh >= water_y {
                if wv < -0.55 {
                    let gully_blk = if (nh + (wx ^ wz)).rem_euclid(4) == 0 { id_tuff } else if wv < -1.4 { id_cliff } else { id_rock };
                    world.set_id(wx, nh, wz, gully_blk);
                } else if wv > 0.35 && nh < snow_y {
                    let scree_blk = if (wx + wz).rem_euclid(3) == 0 { id_cobble } else { id_gravel };
                    world.set_id(wx, nh, wz, scree_blk);
                }
            }
        }
    }
    let dirty = world.commit_tx();

    Ok((
        serde_json::json!({
            "ok": true,
            "used_gpu": used_gpu,
            "droplets": droplets,
            "strength": strength,
            "span": [w_span, d_span],
            "carved_columns": carved_cols,
            "deposited_columns": deposited_cols,
            "dirty_chunks": dirty.len()
        }),
        dirty,
    ))
}

/// --------------------------------------------------------------------------
/// v0.6.0: Global Semantic Radar & Elevation Survey (`ouranos_survey_map`)
/// Gives AI & creators an instant 10ms birds-eye semantic map, elevation heatmap,
/// landmark peaks, and ranked open/bare buildable zones across any world!
/// --------------------------------------------------------------------------
fn classify_surface_char(base: &str) -> char {
    if base == "air" {
        return '.';
    }
    if base == "water"
        || base == "ice"
        || base == "blue_ice"
        || base == "lapis_block"
        || base.contains("stained_glass")
    {
        return 'W';
    }
    if base == "sand" || base == "red_sand" || base.contains("sandstone") {
        return 'S';
    }
    if base.contains("quartz") || base == "packed_ice" || base == "snow_block" || base == "snow" || base == "calcite" || base == "white_concrete" {
        return 'Q';
    }
    if base.contains("red_") || base.contains("crimson") || base == "bricks" || base == "nether_bricks" || base == "terracotta" {
        return 'R';
    }
    if base.contains("black") || base == "coal_block" || base == "obsidian" || base.contains("deepslate") {
        return 'B';
    }
    if base.contains("leaves") || base.contains("log") || base.contains("wood") {
        return 'T';
    }
    if base == "dirt"
        || base == "coarse_dirt"
        || base == "podzol"
        || base == "soul_sand"
        || base == "brown_terracotta"
        || base == "gravel"
        || base == "mud"
    {
        return 'D';
    }
    if base.contains("grass")
        || base.contains("green_")
        || base.contains("lime_")
        || base == "moss_block"
    {
        return 'G';
    }
    if base == "stone" || base == "andesite" || base == "cobblestone" || base == "mossy_cobblestone" || base == "tuff" || base == "diorite" || base == "granite" {
        return 'M';
    }
    'A'
}

pub fn op_survey_map(world: &World, args: &Value) -> Result<Value, String> {
    let t0 = std::time::Instant::now();
    let occ = world
        .occupied_bounds()
        .ok_or_else(|| "World is empty; nothing to survey".to_string())?;

    let (x0, z0, x1, z1) = if let Some(arr) = args.get("bounds").and_then(|v| v.as_array()) {
        if arr.len() == 4 {
            let a0 = arr[0].as_i64().unwrap_or(occ[0] as i64) as i32;
            let a1 = arr[1].as_i64().unwrap_or(occ[2] as i64) as i32;
            let a2 = arr[2].as_i64().unwrap_or(occ[3] as i64) as i32;
            let a3 = arr[3].as_i64().unwrap_or(occ[5] as i64) as i32;
            (a0.min(a2), a1.min(a3), a0.max(a2), a1.max(a3))
        } else if arr.len() == 6 {
            let a0 = arr[0].as_i64().unwrap_or(occ[0] as i64) as i32;
            let a2 = arr[2].as_i64().unwrap_or(occ[2] as i64) as i32;
            let a3 = arr[3].as_i64().unwrap_or(occ[3] as i64) as i32;
            let a5 = arr[5].as_i64().unwrap_or(occ[5] as i64) as i32;
            (a0.min(a3), a2.min(a5), a0.max(a3), a2.max(a5))
        } else {
            (occ[0], occ[2], occ[3], occ[5])
        }
    } else {
        (occ[0], occ[2], occ[3], occ[5])
    };

    let grid = j_i32(args, "grid", 32).clamp(8, 64) as usize;
    let span_x = (x1 - x0 + 1).max(1) as f64;
    let span_z = (z1 - z0 + 1).max(1) as f64;
    let cell_x = span_x / grid as f64;
    let cell_z = span_z / grid as f64;

    let mut cells_ch = vec!['.'; grid * grid];
    let mut cells_y = vec![i32::MIN; grid * grid];
    let mut cells_blk = vec![String::from("air"); grid * grid];
    let mut cat_counts: HashMap<char, usize> = HashMap::new();
    let mut valid_cells = 0usize;
    let mut min_surf_y = i32::MAX;
    let mut max_surf_y = i32::MIN;

    for gz in 0..grid {
        let wz = x0 * 0 + z0 + ((gz as f64 + 0.5) * cell_z).floor() as i32;
        let wz = wz.clamp(z0, z1);
        for gx in 0..grid {
            let wx = x0 + ((gx as f64 + 0.5) * cell_x).floor() as i32;
            let wx = wx.clamp(x0, x1);
            let sy = world.surface_y(wx, wz, None);
            let idx = gz * grid + gx;
            if sy <= world.min_y_limit {
                cells_ch[idx] = '.';
                continue;
            }
            let bid = world.get_id(wx, sy, wz);
            if bid == 0 {
                cells_ch[idx] = '.';
                continue;
            }
            let bn = world.palette.vis(bid).base_name.clone();
            let ch = classify_surface_char(&bn);
            cells_ch[idx] = ch;
            cells_y[idx] = sy;
            cells_blk[idx] = bn;
            *cat_counts.entry(ch).or_insert(0) += 1;
            valid_cells += 1;
            min_surf_y = min_surf_y.min(sy);
            max_surf_y = max_surf_y.max(sy);
        }
    }

    let y_range = (max_surf_y - min_surf_y).max(1) as f64;
    let mut radar_rows: Vec<String> = Vec::with_capacity(grid);
    let mut elev_rows: Vec<String> = Vec::with_capacity(grid);
    for gz in 0..grid {
        let wz = z0 + ((gz as f64 + 0.5) * cell_z).floor() as i32;
        let mut r_s = String::with_capacity(grid);
        let mut e_s = String::with_capacity(grid);
        for gx in 0..grid {
            let idx = gz * grid + gx;
            r_s.push(cells_ch[idx]);
            if cells_y[idx] == i32::MIN {
                e_s.push('.');
            } else {
                let d = (((cells_y[idx] - min_surf_y) as f64 / y_range) * 9.0).round().clamp(0.0, 9.0) as u8;
                e_s.push((b'0' + d) as char);
            }
        }
        radar_rows.push(format!("z={:5} | {}", wz, r_s));
        elev_rows.push(format!("z={:5} | {}", wz, e_s));
    }

    // Detect connected open/buildable zones (D=bare wasteland, G=open grass, W=water bay, M=bare stone slope)
    let mut visited = vec![false; grid * grid];
    let mut zones: Vec<Value> = Vec::new();
    for gz in 0..grid {
        for gx in 0..grid {
            let start = gz * grid + gx;
            let ch = cells_ch[start];
            if visited[start] || !matches!(ch, 'D' | 'G' | 'W' | 'M' | 'S') {
                continue;
            }
            let mut q = std::collections::VecDeque::new();
            q.push_back((gx, gz));
            visited[start] = true;
            let mut members = Vec::new();
            while let Some((cx, cz)) = q.pop_front() {
                members.push((cx, cz));
                for (dx, dz) in [(1isize, 0isize), (-1, 0), (0, 1), (0, -1)] {
                    let nx = cx as isize + dx;
                    let nz = cz as isize + dz;
                    if nx >= 0 && nx < grid as isize && nz >= 0 && nz < grid as isize {
                        let ni = nz as usize * grid + nx as usize;
                        if !visited[ni] && cells_ch[ni] == ch {
                            visited[ni] = true;
                            q.push_back((nx as usize, nz as usize));
                        }
                    }
                }
            }
            if members.len() < 4 {
                continue;
            }
            let mut sx = 0.0f64;
            let mut sz = 0.0f64;
            let mut sy_sum = 0.0f64;
            let mut bmin_x = i32::MAX;
            let mut bmax_x = i32::MIN;
            let mut bmin_z = i32::MAX;
            let mut bmax_z = i32::MIN;
            let mut y_lo = i32::MAX;
            let mut y_hi = i32::MIN;
            for &(mx, mz) in &members {
                let wx = x0 + ((mx as f64 + 0.5) * cell_x).floor() as i32;
                let wz = z0 + ((mz as f64 + 0.5) * cell_z).floor() as i32;
                let wy = cells_y[mz * grid + mx];
                sx += wx as f64;
                sz += wz as f64;
                sy_sum += wy as f64;
                bmin_x = bmin_x.min(wx);
                bmax_x = bmax_x.max(wx);
                bmin_z = bmin_z.min(wz);
                bmax_z = bmax_z.max(wz);
                y_lo = y_lo.min(wy);
                y_hi = y_hi.max(wy);
            }
            let cnt = members.len() as f64;
            let avg_x = (sx / cnt).round() as i32;
            let avg_z = (sz / cnt).round() as i32;
            let avg_y = (sy_sum / cnt).round() as i32;
            let approx_area = (cnt * cell_x * cell_z).round() as usize;
            let label = match ch {
                'D' => "bare_wasteland_or_dirt",
                'G' => "open_grass_valley",
                'W' => "open_water_bay",
                'M' => "exposed_stone_cliff_or_ridge",
                'S' => "sandy_beach_or_desert",
                _ => "zone",
            };
            zones.push(serde_json::json!({
                "kind": label,
                "code": ch.to_string(),
                "cells": members.len(),
                "approx_area_blocks": approx_area,
                "center": [avg_x, avg_y, avg_z],
                "xz_bounds": [bmin_x, bmin_z, bmax_x, bmax_z],
                "elevation_range": [y_lo, y_hi]
            }));
        }
    }
    zones.sort_by(|a, b| {
        b["approx_area_blocks"]
            .as_u64()
            .unwrap_or(0)
            .cmp(&a["approx_area_blocks"].as_u64().unwrap_or(0))
    });
    zones.truncate(10);

    // Top 6 highest landmark peaks (spaced at least 2 grid cells apart)
    let mut cand_peaks: Vec<(i32, usize, usize)> = Vec::new();
    for gz in 0..grid {
        for gx in 0..grid {
            let y = cells_y[gz * grid + gx];
            if y > i32::MIN {
                cand_peaks.push((y, gx, gz));
            }
        }
    }
    cand_peaks.sort_by(|a, b| b.0.cmp(&a.0));
    let mut peaks: Vec<Value> = Vec::new();
    let mut chosen_p: Vec<(usize, usize)> = Vec::new();
    for (py, gx, gz) in cand_peaks {
        if chosen_p.iter().any(|&(px, pz)| px.abs_diff(gx) <= 2 && pz.abs_diff(gz) <= 2) {
            continue;
        }
        let wx = x0 + ((gx as f64 + 0.5) * cell_x).floor() as i32;
        let wz = z0 + ((gz as f64 + 0.5) * cell_z).floor() as i32;
        peaks.push(serde_json::json!({
            "pos": [wx, py, wz],
            "block": cells_blk[gz * grid + gx],
            "code": cells_ch[gz * grid + gx].to_string()
        }));
        chosen_p.push((gx, gz));
        if peaks.len() >= 6 {
            break;
        }
    }

    let mut summary = serde_json::Map::new();
    if valid_cells > 0 {
        for (ch, name) in [
            ('G', "grass_valley_pct"),
            ('D', "bare_dirt_pct"),
            ('W', "water_glass_pct"),
            ('T', "trees_leaves_pct"),
            ('M', "stone_cliffs_pct"),
            ('Q', "quartz_ice_palace_pct"),
            ('R', "red_crimson_builds_pct"),
            ('B', "dark_obsidian_pct"),
            ('S', "sand_beach_pct"),
            ('A', "other_builds_pct"),
        ] {
            let c = *cat_counts.get(&ch).unwrap_or(&0);
            if c > 0 {
                let pct = ((c as f64 / valid_cells as f64) * 1000.0).round() / 10.0;
                summary.insert(name.to_string(), serde_json::json!(pct));
            }
        }
    }

    let include_constraints = j_bool(args, "include_constraints", true);
    let site_constraints = if include_constraints {
        Some(crate::macro_arch::analyze_site_constraints(world, x0, z0, x1, z1))
    } else {
        None
    };
    let include_lynch = j_bool(args, "include_lynch", true);
    let lynch_five_elements = if include_lynch {
        Some(crate::morphogen::analyze_lynch_five_elements(world, x0, z0, x1, z1))
    } else {
        None
    };

    Ok(serde_json::json!({
        "ok": true,
        "occupied_bounds": occ,
        "survey_xz": [x0, z0, x1, z1],
        "grid": grid,
        "cell_size_xz": [(cell_x * 10.0).round() / 10.0, (cell_z * 10.0).round() / 10.0],
        "surface_y_range": [min_surf_y, max_surf_y],
        "legend": {
            "W": "water/ocean/glass_bay",
            "S": "sand/beach",
            "G": "grass/lush_valley",
            "D": "bare_dirt/wasteland",
            "T": "trees/leaves",
            "M": "stone/cliffs",
            "Q": "quartz/ice/white_builds",
            "R": "red/crimson/brick_builds",
            "B": "dark/obsidian/chess/signs",
            "A": "other_structures",
            ".": "empty_void"
        },
        "realm_summary": Value::Object(summary),
        "dominant_open_zones": zones,
        "highest_peaks": peaks,
        "site_constraints": site_constraints,
        "lynch_five_elements": lynch_five_elements,
        "radar_rows": radar_rows,
        "elevation_rows": elev_rows,
        "elapsed_ms": t0.elapsed().as_millis() as u64
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::{build_sub_boxes, BlockShape};
    use crate::raycast::render_camera_png;
    use std::path::Path;

    #[test]
    fn test_micro_architecture_audit_and_cutaway_camera() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);

        // 1. Verify all new vanilla sub-voxel micro-shapes + unlit campfire non-emissive!
        let checks = [
            ("iron_chain[axis=x]", BlockShape::ChainRod { axis: 1 }),
            ("iron_chain[axis=z]", BlockShape::ChainRod { axis: 2 }),
            ("end_rod[facing=east]", BlockShape::EndRod { axis: 1 }),
            ("campfire[lit=false]", BlockShape::Campfire),
            ("flower_pot", BlockShape::FlowerPot { potted: false }),
            ("potted_poppy", BlockShape::FlowerPot { potted: true }),
            ("anvil[facing=north]", BlockShape::Anvil { facing: 0 }),
            ("grindstone[facing=east]", BlockShape::Grindstone { facing: 3 }),
            ("hopper", BlockShape::Hopper),
            ("chest", BlockShape::ChestLike),
            ("lectern[facing=south]", BlockShape::Lectern { facing: 1 }),
            ("cauldron", BlockShape::Cauldron),
            ("bell", BlockShape::Bell),
            ("wall_torch[facing=north]", BlockShape::WallTorch { facing: 0 }),
            ("oak_hanging_sign[facing=west]", BlockShape::HangingSign { facing: 2 }),
        ];
        for (spec, expected) in checks {
            let id = w.palette.get_or_insert(spec);
            let vis = w.palette.vis(id);
            assert_eq!(vis.shape, expected, "Shape mismatch for {}", spec);
            let (_, nb) = build_sub_boxes(vis.shape, false, false, false, false);
            assert!(nb >= 1, "Empty sub-boxes for {}", spec);
            if spec == "campfire[lit=false]" {
                assert!(!vis.emissive, "Extinguished campfire must not glow!");
            }
        }

        // 2. Build a small test room (gold floor at y=64, red_wool roof at y=68) + intentional micro-defects!
        let gold = w.palette.get_or_insert("gold_block");
        let roof = w.palette.get_or_insert("red_wool");
        let stone = w.palette.get_or_insert("stone_bricks");
        for x in 0..=8 {
            for z in 0..=8 {
                w.set_id(x, 64, z, gold);
                w.set_id(x, 68, z, roof);
            }
        }
        // Intentional defects for audit_micro:
        // (a) Incomplete lower door missing half=upper + blocked on front & back!
        let d_lo = w.palette.get_or_insert("oak_door[facing=north,half=lower]");
        w.set_id(2, 65, 2, d_lo);
        w.set_id(2, 65, 1, stone);
        w.set_id(2, 65, 3, stone);
        // (b) Single incomplete bed block
        let bed = w.palette.get_or_insert("red_bed[facing=north,part=foot]");
        w.set_id(5, 65, 5, bed);
        // (c) Floating standing lantern & floating flower_pot & unsupported wall_sign
        let lan = w.palette.get_or_insert("lantern[hanging=false]");
        let pot = w.palette.get_or_insert("potted_poppy");
        let wsign = w.palette.get_or_insert("oak_wall_sign[facing=north]");
        w.set_id(4, 66, 4, lan);
        w.set_id(6, 66, 4, pot);
        w.set_id(6, 66, 6, wsign);
        // (d) Reversed/floating open trapdoor (solid block in front, air behind)
        let td = w.palette.get_or_insert("spruce_trapdoor[facing=north,open=true]");
        w.set_id(3, 66, 6, td);
        w.set_id(3, 66, 5, stone); // in front (-Z), while behind (+Z) is air!
        // (e) Unjoined perpendicular stair corner
        let st_n = w.palette.get_or_insert("oak_stairs[facing=north,half=bottom]");
        let st_e = w.palette.get_or_insert("oak_stairs[facing=east,half=bottom]");
        w.set_id(7, 65, 2, st_n);
        w.set_id(7, 65, 1, st_e);

        let args = serde_json::json!({
            "mode": "audit_micro",
            "bounds": [0, 64, 0, 8, 68, 8]
        });
        let (rep, _) = op_inspect_region(&mut w, &args).unwrap();
        assert_eq!(rep["mode"], "audit_micro");
        assert!(rep["incomplete_doors"].as_array().unwrap().len() >= 1, "Expected incomplete_doors: {}", rep);
        assert!(rep["blocked_doorways"].as_array().unwrap().len() >= 1, "Expected blocked_doorways: {}", rep);
        assert!(rep["incomplete_beds"].as_array().unwrap().len() >= 1, "Expected incomplete_beds: {}", rep);
        assert!(rep["unsupported_decor"].as_array().unwrap().len() >= 3, "Expected >=3 unsupported_decor: {}", rep);
        assert!(rep["floating_open_trapdoors"].as_array().unwrap().len() >= 1, "Expected floating_open_trapdoors: {}", rep);
        assert!(rep["unjoined_stair_corners"].as_array().unwrap().len() >= 1, "Expected unjoined_stair_corners: {}", rep);
        assert!(rep["sub_voxel_ratio_pct"].as_f64().unwrap() > 0.0);

        // 3. Verify GPU WGSL shader compiles cleanly + clip_y cutaway visibly exposes gold floor under red roof!
        let _ = crate::gpu::init_gpu(&assets, true);
        let png_full = render_camera_png(&w, [4.5, 76.0, 4.6], [4.5, 64.5, 4.5], 50.0, 160, 120, 128.0, "day", None);
        let png_cut = render_camera_png(&w, [4.5, 76.0, 4.6], [4.5, 64.5, 4.5], 50.0, 160, 120, 128.0, "day", Some(66));
        assert!(png_full.starts_with(b"\x89PNG") && png_cut.starts_with(b"\x89PNG"));
        assert_ne!(png_full, png_cut, "Cutaway clip_y should visibly remove the roof at y=68!");
        let img_full = image::load_from_memory(&png_full).unwrap().to_rgba8();
        let img_cut = image::load_from_memory(&png_cut).unwrap().to_rgba8();
        let pf = img_full.get_pixel(80, 60);
        let pc = img_cut.get_pixel(80, 60);
        // Full view sees red_wool roof (R >> G); cutaway view sees gold_block floor (both R & G high!)
        assert!(pf[0] > pf[1] + 25, "Expected red roof in full view, got {:?}", pf);
        assert!(pc[1] > pf[1] + 25, "Expected bright gold interior floor in clip_y cutaway, got {:?} vs {:?}", pc, pf);
    }

    #[test]
    fn test_micro_upgrades_12345() {
        use crate::ops::op_set_blocks;
        use crate::palette::camera_tint_code;
        use crate::raycast::{render_camera_png, render_turnaround_png};

        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        let _ = crate::gpu::init_gpu(&assets, true);

        // --- #1: 2D Layered ASCII Blueprint Matrix in op_set_blocks ---
        let keep_id = w.palette.get_or_insert("diamond_block");
        w.set_id(10, 65, 21, keep_id); // Must be untouched by '.' skip!
        let set_args = serde_json::json!({
            "origin": [10, 64, 20],
            "legend": {
                "S": "stone_bricks",
                "G": "grass_block",
                "L": "lantern[hanging=false]",
                "W": "oak_planks"
            },
            "layers": [
                ["S S S", "S G S", "S S S"],
                {"dy": 1, "rows": ["S . S", ". L .", "S _ S"]},
                {"y": 67, "rows": ["W W W"]}
            ],
            "blocks": [
                {"x": 10, "y": 64, "z": 20, "block": "gold_block"}
            ]
        });
        let dirty = op_set_blocks(&mut w, &set_args);
        assert!(!dirty.is_empty());
        assert_eq!(w.palette.vis(w.get_id(10, 64, 20)).base_name, "gold_block");
        assert_eq!(w.palette.vis(w.get_id(11, 64, 21)).base_name, "grass_block");
        assert_eq!(w.palette.vis(w.get_id(11, 65, 21)).base_name, "lantern");
        assert_eq!(w.get_id(11, 65, 22), 0, "'_' must explicitly carve minecraft:air");
        assert_eq!(w.palette.vis(w.get_id(10, 65, 21)).base_name, "diamond_block", "'.' must skip existing blocks");
        assert_eq!(w.palette.vis(w.get_id(12, 67, 20)).base_name, "oak_planks");

        // --- #4: Directional Y-Gradient in op_replace_blocks ---
        let stone = w.palette.get_or_insert("stone");
        for y in 64..=69 {
            for x in 30..=32 {
                w.set_id(x, y, 30, stone);
            }
            w.set_id(34, y, 30, stone);
        }
        let grad_args = serde_json::json!({
            "bounds": [30, 64, 30, 32, 69, 30],
            "from": ["stone"],
            "to_palette": ["mossy_cobblestone", "cobblestone", "stone_bricks"],
            "y_gradient": true,
            "gradient_jitter": 0.0
        });
        let (grad_rep, _) = op_replace_blocks(&mut w, &grad_args).unwrap();
        assert_eq!(grad_rep["replaced_blocks"].as_u64().unwrap(), 18);
        assert_eq!(w.palette.vis(w.get_id(31, 64, 30)).base_name, "mossy_cobblestone");
        assert_eq!(w.palette.vis(w.get_id(31, 66, 30)).base_name, "cobblestone");
        assert_eq!(w.palette.vis(w.get_id(31, 69, 30)).base_name, "stone_bricks");

        let inv_args = serde_json::json!({
            "bounds": [34, 64, 30, 34, 69, 30],
            "from": ["stone"],
            "to_palette": ["mossy_cobblestone", "cobblestone", "stone_bricks"],
            "y_gradient": true,
            "gradient_invert": true,
            "gradient_jitter": 0.0
        });
        op_replace_blocks(&mut w, &inv_args).unwrap();
        assert_eq!(w.palette.vis(w.get_id(34, 64, 30)).base_name, "stone_bricks");
        assert_eq!(w.palette.vis(w.get_id(34, 69, 30)).base_name, "mossy_cobblestone");

        // --- #3a: Biome Grass Tinting in Camera ---
        assert_eq!(camera_tint_code("grass_block"), 1);
        assert_eq!(camera_tint_code("short_grass"), 2);
        assert_eq!(camera_tint_code("oak_leaves"), 3);
        assert_eq!(camera_tint_code("spruce_leaves"), 4);
        assert_eq!(camera_tint_code("birch_leaves"), 5);
        let grass = w.palette.get_or_insert("grass_block");
        for x in 50..=52 {
            for z in 50..=52 {
                w.set_id(x, 64, z, grass);
            }
        }
        let png_grass = render_camera_png(&w, [51.5, 69.0, 51.6], [51.5, 64.5, 51.5], 45.0, 160, 120, 128.0, "day", None);
        let img_grass = image::load_from_memory(&png_grass).unwrap().to_rgba8();
        let pg = img_grass.get_pixel(img_grass.width() / 2, img_grass.height() / 2);
        assert!(
            pg[1] > pg[0] + 15 && pg[1] > pg[2] + 15,
            "Expected biome-tinted green grass_block top, got {:?}",
            pg
        );

        // --- #3b: Smooth Voxel Corner AO (walls on -X/-Z so sunlight from +X,+Y,+Z casts zero shadow!) ---
        let white = w.palette.get_or_insert("white_concrete");
        for x in 70..=78 {
            for z in 70..=78 {
                w.set_id(x, 64, z, white);
            }
        }
        for y in 65..=68 {
            for k in 70..=78 {
                w.set_id(70, y, k, white);
                w.set_id(k, y, 70, white);
            }
        }
        let png_ao_corner = render_camera_png(&w, [71.12, 68.5, 71.15], [71.12, 65.0, 71.12], 25.0, 160, 120, 128.0, "day", None);
        let png_ao_open = render_camera_png(&w, [75.5, 68.5, 75.53], [75.5, 65.0, 75.5], 25.0, 160, 120, 128.0, "day", None);
        let img_ao_c = image::load_from_memory(&png_ao_corner).unwrap().to_rgba8();
        let img_ao_o = image::load_from_memory(&png_ao_open).unwrap().to_rgba8();
        let p_corner = img_ao_c.get_pixel(img_ao_c.width() / 2, img_ao_c.height() / 2).0;
        let p_open = img_ao_o.get_pixel(img_ao_o.width() / 2, img_ao_o.height() / 2).0;
        let lum_corner = p_corner[0] as i32 + p_corner[1] as i32 + p_corner[2] as i32;
        let lum_open = p_open[0] as i32 + p_open[1] as i32 + p_open[2] as i32;
        assert!(
            lum_open > lum_corner + 30,
            "Expected Voxel Corner AO to darken concave corner ({:?}, lum={}) vs open floor ({:?}, lum={})",
            p_corner, lum_corner, p_open, lum_open
        );

        // --- #3c: Local Warm Point-Light Illumination at Night ---
        let sbrick = w.palette.get_or_insert("stone_bricks");
        for x in 90..=94 {
            for z in 90..=94 {
                w.set_id(x, 64, z, sbrick);
            }
        }
        let png_dark = render_camera_png(&w, [92.5, 69.0, 92.6], [92.5, 65.0, 92.5], 35.0, 160, 120, 128.0, "night", None);
        let img_dark = image::load_from_memory(&png_dark).unwrap().to_rgba8();
        let p_dark = img_dark.get_pixel(img_dark.width() / 2, img_dark.height() / 2).0;

        let lantern = w.palette.get_or_insert("lantern[hanging=false]");
        w.set_id(92, 65, 91, lantern);
        let png_lit = render_camera_png(&w, [92.5, 69.0, 92.6], [92.5, 65.0, 92.5], 35.0, 160, 120, 128.0, "night", None);
        let img_lit = image::load_from_memory(&png_lit).unwrap().to_rgba8();
        let p_lit = img_lit.get_pixel(img_lit.width() / 2, img_lit.height() / 2).0;
        assert!(
            p_lit[0] > p_dark[0] + 15 && p_lit[0] > p_lit[2] + 8,
            "Expected warm lantern glow at night to brighten/warm stone floor: dark={:?}, lit={:?}",
            p_dark, p_lit
        );

        // --- #2: One-Shot 2x2 Turnaround Contact Sheet ---
        let (sheet_png, sheet_meta) =
            render_turnaround_png(&w, [10, 64, 20, 12, 67, 22], 46.0, 480, 320, "sunset", None);
        assert!(sheet_png.starts_with(b"\x89PNG"));
        let sheet_img = image::load_from_memory(&sheet_png).unwrap().to_rgba8();
        assert_eq!(sheet_img.width(), 480);
        assert_eq!(sheet_img.height(), 320);
        assert_eq!(sheet_meta["preset"], "turnaround");
        assert_eq!(sheet_meta["quadrants"].as_object().unwrap().len(), 4);
        assert!(sheet_meta["clip_y"].as_i64().is_some());
    }
}
