//! Procedural tree skeleton and landscape feature builders (trees, rockeries, waterfalls, paths, bridges).
//!
//! - **Is / Is not**: Deterministic voxel generators mutating an existing `&mut World` transaction;
//!   not a biome terrain generator (see `src/plan_terrain.rs`) and not an erosion pass.
//! - **Must / Must not**: Every generated leaf block MUST carry `[persistent=true]` so foliage never
//!   decays in-game; MUST NOT mutate outside the caller's region bounds or bypass `World` transactions.
//! - **Boundaries & caveats**: Tree heights and canopy radii are clamped to prevent unbounded fills;
//!   trunk/branch coordinates assume the caller verified or flattened the base footprint (`y`).

use crate::world::World;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::f32::consts::PI;

pub(super) fn j_i32(v: &Value, k: &str, def: i32) -> i32 {
    v.get(k)
        .and_then(|x| x.as_i64().or_else(|| x.as_f64().map(|f| f.round() as i64)))
        .map(|n| n as i32)
        .unwrap_or(def)
}

pub(super) fn j_f32(v: &Value, k: &str, def: f32) -> f32 {
    v.get(k)
        .and_then(|x| x.as_f64().or_else(|| x.as_i64().map(|i| i as f64)))
        .map(|f| f as f32)
        .unwrap_or(def)
}

pub(super) fn j_bool(v: &Value, k: &str, def: bool) -> bool {
    v.get(k).and_then(|x| x.as_bool()).unwrap_or(def)
}

pub(super) fn j_str<'a>(v: &'a Value, k: &str, def: &'a str) -> &'a str {
    v.get(k).and_then(|x| x.as_str()).unwrap_or(def)
}

#[inline]
pub(super) fn hash3(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    let mut n = (x.wrapping_mul(374761393))
        .wrapping_add(y.wrapping_mul(668265263))
        .wrapping_add(z.wrapping_mul(2147483647u32 as i32))
        .wrapping_add((seed as i32).wrapping_mul(1274126177)) as u32;
    n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    n ^= n >> 16;
    (n & 0x00ff_ffff) as f32 / 16777215.0
}

#[inline]
pub(super) fn hash2(x: i32, z: i32, seed: u32) -> f32 {
    hash3(x, 17, z, seed)
}

#[inline]
pub(super) fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
pub(super) fn smoothstep(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

pub(super) fn noise3(x: f32, y: f32, z: f32, seed: u32) -> f32 {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let zi = z.floor() as i32;
    let xf = smoothstep(x - xi as f32);
    let yf = smoothstep(y - yi as f32);
    let zf = smoothstep(z - zi as f32);

    let c000 = hash3(xi, yi, zi, seed);
    let c100 = hash3(xi + 1, yi, zi, seed);
    let c010 = hash3(xi, yi + 1, zi, seed);
    let c110 = hash3(xi + 1, yi + 1, zi, seed);
    let c001 = hash3(xi, yi, zi + 1, seed);
    let c101 = hash3(xi + 1, yi, zi + 1, seed);
    let c011 = hash3(xi, yi + 1, zi + 1, seed);
    let c111 = hash3(xi + 1, yi + 1, zi + 1, seed);

    let x00 = lerp(c000, c100, xf);
    let x10 = lerp(c010, c110, xf);
    let x01 = lerp(c001, c101, xf);
    let x11 = lerp(c011, c111, xf);
    let y0 = lerp(x00, x10, yf);
    let y1 = lerp(x01, x11, yf);
    lerp(y0, y1, zf)
}

pub(super) fn fbm3(x: f32, y: f32, z: f32, seed: u32) -> f32 {
    let n1 = noise3(x, y, z, seed);
    let n2 = noise3(
        x * 2.03 + 13.1,
        y * 2.03 - 7.4,
        z * 2.03 + 5.7,
        seed.wrapping_add(101),
    );
    let n3 = noise3(
        x * 4.11 - 3.3,
        y * 4.11 + 9.2,
        z * 4.11 - 11.5,
        seed.wrapping_add(307),
    );
    n1 * 0.56 + n2 * 0.30 + n3 * 0.14
}

pub(super) fn ensure_persistent_leaf(spec: &str) -> String {
    let s = spec.trim();
    let base = s
        .split('[')
        .next()
        .unwrap_or(s)
        .trim_start_matches("minecraft:");
    if base.ends_with("_leaves") && !s.contains("persistent=") {
        if let Some(idx) = s.find(']') {
            let mut out = String::with_capacity(s.len() + 16);
            out.push_str(&s[..idx]);
            out.push_str(",persistent=true]");
            return out;
        } else {
            return format!("{}[persistent=true]", s);
        }
    }
    s.to_string()
}

pub(super) fn resolve_y(
    world: &World,
    args: &Value,
    key: &str,
    x: i32,
    z: i32,
    fallback: i32,
) -> i32 {
    if let Some(v) = args.get(key) {
        if let Some(n) = v.as_i64() {
            return n as i32;
        }
        if let Some(f) = v.as_f64() {
            return f.round() as i32;
        }
    }
    let sy = world.surface_y(x, z, None);
    if sy > world.min_y_limit {
        sy + 1
    } else {
        fallback
    }
}

#[derive(Clone, Copy)]
pub(super) struct Vec3 {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) z: f32,
}

impl Vec3 {
    pub(super) fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
    pub(super) fn quad_bezier(p0: Vec3, pc: Vec3, p1: Vec3, t: f32) -> Vec3 {
        let u = 1.0 - t;
        Vec3::new(
            u * u * p0.x + 2.0 * u * t * pc.x + t * t * p1.x,
            u * u * p0.y + 2.0 * u * t * pc.y + t * t * p1.y,
            u * u * p0.z + 2.0 * u * t * pc.z + t * t * p1.z,
        )
    }
    pub(super) fn dist(self, o: Vec3) -> f32 {
        ((self.x - o.x).powi(2) + (self.y - o.y).powi(2) + (self.z - o.z).powi(2)).sqrt()
    }
}

/// Normalize bilingual EN/ZH tree species aliases to canonical botanical archetypes.
pub fn normalize_tree_species(raw: &str) -> &'static str {
    let s = raw.trim().to_lowercase();
    if s.contains("bonsai")
        || s.contains("迎客松")
        || s.contains("古松")
        || s.contains("松")
        || s == "pine"
    {
        "bonsai_pine"
    } else if s.contains("willow") || s.contains("柳") {
        "willow"
    } else if s.contains("cherry") || s.contains("sakura") || s.contains("樱") {
        "cherry"
    } else if s.contains("maple") || s.contains("autumn") || s.contains("红枫") || s.contains("枫")
    {
        "maple"
    } else if s.contains("ginkgo") || s.contains("银杏") {
        "ginkgo"
    } else if s.contains("bamboo") || s.contains("竹") {
        "bamboo_grove"
    } else if s.contains("spruce")
        || s.contains("alpine")
        || s.contains("fir")
        || s.contains("云杉")
        || s.contains("冷杉")
    {
        "alpine_spruce"
    } else if s.contains("birch") || s.contains("桦") {
        "birch"
    } else if s.contains("dark_oak") || s.contains("黑橡") {
        "dark_oak"
    } else if s.contains("acacia") || s.contains("金合欢") || s.contains("合欢") {
        "acacia"
    } else if s.contains("jungle") || s.contains("丛林") || s.contains("雨林") {
        "jungle"
    } else if s.contains("mangrove") || s.contains("红树") {
        "mangrove"
    } else if s.contains("pale") || s.contains("苍白") {
        "pale_oak"
    } else if s.contains("palm") || s.contains("棕榈") || s.contains("椰") {
        "palm"
    } else if s.contains("cypress") || s.contains("柏") {
        "cypress"
    } else if s.contains("dead") || s.contains("wither") || s.contains("枯") {
        "dead_tree"
    } else if s.contains("fantasy") || s.contains("magic") || s.contains("奇幻") || s.contains("仙")
    {
        "fantasy"
    } else {
        "oak"
    }
}

pub(super) struct TreePalette {
    pub(super) wood: u16,
    pub(super) twig: u16,
    pub(super) leaf_main: u16,
    pub(super) leaf_alt: u16,
    pub(super) leaf_hi: u16,
    pub(super) litter_a: u16,
    pub(super) litter_b: u16,
    pub(super) moss_block: u16,
    pub(super) moss_carpet: u16,
    pub(super) hanging_a: u16,
    pub(super) hanging_b: u16,
    pub(super) snow: u16,
}

mod landscape;
#[cfg(test)]
mod tests;
mod tree_builder;
mod trees;

pub use landscape::{
    build_garden_bridge_with_report, build_garden_path_with_report, build_garden_rock_with_report,
    build_waterfall_with_report,
};
pub use tree_builder::build_custom_tree_with_report;
