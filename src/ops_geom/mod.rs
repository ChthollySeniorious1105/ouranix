use replace_and_be::hash3;
use serde_json::Value;

mod geometry;
mod inspect;
mod replace_and_be;
mod rhai_arch_fns;
mod rhai_sculpt;
#[cfg(test)]
mod tests;

pub use geometry::{
    op_build_rotated, op_sculpt_curve, op_set_biome, op_template, op_terrain_brush,
};
pub use inspect::{op_erode_terrain, op_inspect_region, op_survey_map};
pub use replace_and_be::{op_replace_blocks, op_set_block_entity};
pub use rhai_sculpt::{EvalSculptReport, claim_region, op_eval_sculpt};

#[inline]
pub(super) fn j_i32(v: &Value, k: &str, def: i32) -> i32 {
    v.get(k)
        .and_then(|x| x.as_i64())
        .map(|x| x as i32)
        .unwrap_or(def)
}
#[inline]
pub(super) fn j_f32(v: &Value, k: &str, def: f32) -> f32 {
    v.get(k)
        .and_then(|x| x.as_f64())
        .map(|x| x as f32)
        .unwrap_or(def)
}
#[inline]
pub(super) fn j_bool(v: &Value, k: &str, def: bool) -> bool {
    v.get(k).and_then(|x| x.as_bool()).unwrap_or(def)
}
#[inline]
pub(super) fn j_str<'a>(v: &'a Value, k: &str, def: &'a str) -> &'a str {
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
pub(super) fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0).max(1e-5)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
pub(super) fn v3_add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
#[inline]
pub(super) fn v3_sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
#[inline]
pub(super) fn v3_mul(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}
#[inline]
pub(super) fn v3_len(a: [f32; 3]) -> f32 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}
#[inline]
pub(super) fn v3_norm(a: [f32; 3]) -> [f32; 3] {
    let l = v3_len(a);
    if l < 1e-6 {
        [0.0, 1.0, 0.0]
    } else {
        [a[0] / l, a[1] / l, a[2] / l]
    }
}
#[inline]
pub(super) fn v3_cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub(super) fn parse_points(v: &Value, key: &str) -> Vec<[f32; 3]> {
    let mut out = Vec::new();
    if let Some(arr) = v.get(key).and_then(|x| x.as_array()) {
        for item in arr {
            if let Some(a) = item.as_array()
                && a.len() >= 3
            {
                out.push([
                    a[0].as_f64().unwrap_or(0.0) as f32,
                    a[1].as_f64().unwrap_or(64.0) as f32,
                    a[2].as_f64().unwrap_or(0.0) as f32,
                ]);
            }
        }
    }
    out
}

pub(super) fn eval_bezier_de_casteljau(pts: &[[f32; 3]], t: f32) -> [f32; 3] {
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

pub(super) fn eval_catmull_rom(pts: &[[f32; 3]], t_global: f32) -> [f32; 3] {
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
