use crate::world::World;
use serde_json::Value;

mod blocks;
mod structure_args;
mod structures_core;
mod structures_roofs;
mod structures_site;
mod terrain;
#[cfg(test)]
mod tests;

pub use blocks::{MAX_FILL_BOX_VOLUME, op_fill_box, op_set_blocks, op_set_blocks_with_stats};
pub use structure_args::{
    NormalizedStructureArgs, StructureBuildResult, VALID_BUILD_STRUCTURE_KINDS,
    known_args_for_structure_kind, normalize_build_structure_args, op_build_blueprint,
    op_build_structure, op_build_structure_with_report,
};
pub use terrain::{
    erode_heightmap_gpu_or_cpu, op_scatter_forest, op_sculpt_terrain, op_sky_island,
};

#[inline]
pub(super) fn hash2(x: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x.wrapping_mul(374761393))
        .wrapping_add(z.wrapping_mul(668265263))
        .wrapping_add((seed as i32).wrapping_mul(1274126177)) as u32;
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    ((h ^ (h >> 16)) & 0xFFFF) as f32 / 65535.0
}

#[inline]
pub(super) fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0).max(1e-5)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub(super) fn value_noise2(x: f32, z: f32, scale: f32, seed: u32) -> f32 {
    let sx = x / scale;
    let sz = z / scale;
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

pub(super) fn fbm2(x: f32, z: f32, seed: u32) -> f32 {
    0.55 * value_noise2(x, z, 140.0, seed)
        + 0.28 * value_noise2(x, z, 64.0, seed + 17)
        + 0.12 * value_noise2(x, z, 28.0, seed + 31)
        + 0.05 * value_noise2(x, z, 12.0, seed + 53)
}

pub(super) fn ridged2(x: f32, z: f32, seed: u32) -> f32 {
    let n1 = 1.0 - (2.0 * value_noise2(x, z, 130.0, seed) - 1.0).abs();
    let n2 = 1.0 - (2.0 * value_noise2(x, z, 55.0, seed + 19) - 1.0).abs();
    let n3 = 1.0 - (2.0 * value_noise2(x, z, 24.0, seed + 37) - 1.0).abs();
    (0.55 * n1 * n1 + 0.30 * n2 * n2 + 0.15 * n3 * n3).clamp(0.0, 1.0)
}

pub(super) fn j_i32(v: &Value, k: &str, def: i32) -> i32 {
    v.get(k)
        .and_then(|x| x.as_i64())
        .map(|x| x as i32)
        .unwrap_or(def)
}
pub(super) fn j_f32(v: &Value, k: &str, def: f32) -> f32 {
    v.get(k)
        .and_then(|x| x.as_f64())
        .map(|x| x as f32)
        .unwrap_or(def)
}
pub(super) fn j_bool(v: &Value, k: &str, def: bool) -> bool {
    v.get(k).and_then(|x| x.as_bool()).unwrap_or(def)
}
pub(super) fn j_str<'a>(v: &'a Value, k: &str, def: &'a str) -> &'a str {
    v.get(k).and_then(|x| x.as_str()).unwrap_or(def)
}

/// Resolve `y` field: supports integer OR `"auto_ground"` -> automatically snaps to terrain surface!
pub(super) fn resolve_y(world: &World, v: &Value, key: &str, cx: i32, cz: i32, def: i32) -> i32 {
    if let Some(yv) = v.get(key) {
        if let Some(n) = yv.as_i64() {
            return n as i32;
        }
        if let Some(s) = yv.as_str() {
            let sl = s.trim().to_lowercase();
            if sl == "auto_ground" || sl == "auto" || sl == "ground" || sl == "surface" {
                return world.surface_y(cx, cz, None);
            }
        }
    }
    def
}
