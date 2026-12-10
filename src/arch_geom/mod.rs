//! General-Purpose Parametric Architectural Geometry & Interior Structural Solver for Ouranix.
//!
//! Designed strictly as style-agnostic, mathematically composable architectural primitives:
//!   1. `build_parametric_roof`: Continuous-curvature multi-slope roof & shell solver supporting
//!      rect / N-gon polygon (3..=16) / ellipse / cross footprints, gable / hip / hip_and_gable /
//!      pyramid / barrel / mansard topologies, concave (sagging/catenary/curved eave), convex,
//!      ogee (S-curve), onion, and linear profiles, corner upturn flare, and automatic slope-matched
//!      sub-block placement (full / bottom-slab / top-slab / downhill-stairs) with ridge & soffit.
//!   2. `build_parametric_vault`: Continuous 3D arch, vault, dome, and radial tracery solver supporting
//!      semicircular / pointed / elliptical / parabolic / horseshoe / ogee arch profiles across
//!      barrel / groin / ribbed / fan vaults, smooth or polygonal ribbed domes (with optional oculus),
//!      and parametric radial/rose window tracery — always hollow underneath with user palettes.
//!   3. `build_interior_structure`, `build_interior_staircase`, `build_roof_truss`:
//!      Enclosure-aware auto floor slabs & structural column grids, headroom-verified (`>= 3` air
//!      above every tread, `0.5`-block step-up compatible) spiral / switchback / straight staircases,
//!      and automatic underside-hugging exposed roof trusses (king_post / hammerbeam / arched / rafter).

use crate::world::World;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::f32::consts::{PI, TAU};

/// Lightweight in-transaction stair corner auto-joiner (keeps the entire roof inside ONE atomic Undo tx!).
pub(super) fn auto_join_stairs_in_tx(world: &mut World, bounds: [i32; 6]) {
    let [x0, y0, z0, x1, y1, z1] = bounds;
    let mut updates: Vec<(i32, i32, i32, u16)> = Vec::new();
    let dir_vec = |f: &str| -> (i32, i32) {
        match f {
            "north" => (0, -1),
            "south" => (0, 1),
            "east" => (1, 0),
            "west" => (-1, 0),
            _ => (0, -1),
        }
    };
    let left_of = |f: &str| -> &'static str {
        match f {
            "north" => "west",
            "west" => "south",
            "south" => "east",
            _ => "north",
        }
    };
    let right_of = |f: &str| -> &'static str {
        match f {
            "north" => "east",
            "east" => "south",
            "south" => "west",
            _ => "north",
        }
    };
    let get_stair_fh = |w: &World, x: i32, y: i32, z: i32| -> Option<(String, String)> {
        let id = w.get_id(x, y, z);
        if id == 0 {
            return None;
        }
        let vis = w.palette.vis(id);
        if !vis.base_name.ends_with("_stairs") {
            return None;
        }
        let lb = vis.full_spec.find('[')?;
        let inner = vis.full_spec[lb + 1..].trim_end_matches(']');
        let mut f = "north";
        let mut h = "bottom";
        for kv in inner.split(',') {
            if let Some((k, v)) = kv.split_once('=') {
                if k.trim() == "facing" {
                    f = v.trim();
                }
                if k.trim() == "half" {
                    h = v.trim();
                }
            }
        }
        Some((f.to_string(), h.to_string()))
    };
    for y in y0..=y1 {
        for z in z0..=z1 {
            for x in x0..=x1 {
                let Some((facing, half)) = get_stair_fh(world, x, y, z) else {
                    continue;
                };
                let (fx, fz) = dir_vec(&facing);
                let mut shape = "straight";
                if let Some((bf, bh)) = get_stair_fh(world, x + fx, y, z + fz)
                    && bh == half
                {
                    if bf == left_of(&facing) {
                        shape = "outer_left";
                    } else if bf == right_of(&facing) {
                        shape = "outer_right";
                    }
                }
                if shape == "straight"
                    && let Some((ff, fh)) = get_stair_fh(world, x - fx, y, z - fz)
                    && fh == half
                {
                    if ff == left_of(&facing) {
                        shape = "inner_left";
                    } else if ff == right_of(&facing) {
                        shape = "inner_right";
                    }
                }
                if shape != "straight" {
                    let base = world.palette.vis(world.get_id(x, y, z)).base_name.clone();
                    let spec = format!("{}[facing={},half={},shape={}]", base, facing, half, shape);
                    let nid = world.palette.get_or_insert(&spec);
                    updates.push((x, y, z, nid));
                }
            }
        }
    }
    for (x, y, z, nid) in updates {
        world.set_id(x, y, z, nid);
    }
}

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
pub(super) fn j_str<'a>(v: &'a Value, k: &'a str, def: &'a str) -> &'a str {
    v.get(k).and_then(|x| x.as_str()).unwrap_or(def)
}

pub(super) fn resolve_y(world: &World, v: &Value, key: &str, cx: i32, cz: i32, def: i32) -> i32 {
    if let Some(yv) = v.get(key) {
        if let Some(n) = yv.as_i64() {
            return n as i32;
        }
        if let Some(s) = yv.as_str()
            && matches!(
                s.trim().to_lowercase().as_str(),
                "auto_ground" | "auto" | "ground" | "surface"
            )
        {
            return world.surface_y(cx, cz, None);
        }
    }
    def
}

/// Derive a clean companion slab or stairs block name from any base block if user didn't pass one explicitly.
pub fn derive_subblock_name(base: &str, suffix: &str) -> Option<String> {
    let clean = base.trim().split('[').next().unwrap_or(base).trim();
    let (ns, short) = match clean.split_once(':') {
        Some((n, s)) => (n, s),
        None => ("minecraft", clean),
    };
    if short.ends_with("_stairs") || short.ends_with("_slab") {
        let stem = short.trim_end_matches("_stairs").trim_end_matches("_slab");
        return Some(format!("{}:{}_{}", ns, stem, suffix));
    }
    // Common vanilla architectural material stems
    let stem_opt = if short.ends_with("_planks") {
        Some(short.trim_end_matches("_planks").to_string())
    } else if short.ends_with("_bricks") || short.ends_with("_tiles") {
        Some(short.trim_end_matches('s').to_string()) // stone_bricks -> stone_brick, deepslate_tiles -> deepslate_tile
    } else if short.ends_with("_block") && short.starts_with("quartz") {
        Some("quartz".to_string())
    } else if matches!(
        short,
        "stone"
            | "cobblestone"
            | "mossy_cobblestone"
            | "granite"
            | "polished_granite"
            | "diorite"
            | "polished_diorite"
            | "andesite"
            | "polished_andesite"
            | "cobbled_deepslate"
            | "polished_deepslate"
            | "tuff"
            | "polished_tuff"
            | "sandstone"
            | "smooth_sandstone"
            | "red_sandstone"
            | "smooth_red_sandstone"
            | "prismarine"
            | "dark_prismarine"
            | "blackstone"
            | "polished_blackstone"
            | "smooth_quartz"
            | "cut_copper"
            | "exposed_cut_copper"
            | "weathered_cut_copper"
            | "oxidized_cut_copper"
            | "waxed_cut_copper"
            | "waxed_exposed_cut_copper"
            | "waxed_weathered_cut_copper"
            | "waxed_oxidized_cut_copper"
            | "purpur_block"
            | "mud_bricks"
    ) {
        Some(short.trim_end_matches("_block").to_string())
    } else if short == "bricks" {
        Some("brick".to_string())
    } else if short == "prismarine_bricks" {
        Some("prismarine_brick".to_string())
    } else {
        None
    };
    stem_opt.map(|st| format!("{}:{}_{}", ns, st, suffix))
}

mod interior;
mod roof_vault;
mod stairs_truss;
#[cfg(test)]
mod tests;

pub use interior::{build_interior_structure, build_interior_structure_with_report};
pub use roof_vault::{build_parametric_roof, build_parametric_vault};
pub use stairs_truss::{
    build_interior_staircase, build_interior_staircase_with_report, build_roof_truss,
};
