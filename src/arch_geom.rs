//! General-Purpose Parametric Architectural Geometry & Interior Structural Solver for Ouranos.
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
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::f32::consts::{PI, TAU};

/// Lightweight in-transaction stair corner auto-joiner (keeps the entire roof inside ONE atomic Undo tx!).
fn auto_join_stairs_in_tx(world: &mut World, bounds: [i32; 6]) {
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
        if id == 0 { return None; }
        let vis = w.palette.vis(id);
        if !vis.base_name.ends_with("_stairs") { return None; }
        let lb = vis.full_spec.find('[')?;
        let inner = vis.full_spec[lb + 1..].trim_end_matches(']');
        let mut f = "north";
        let mut h = "bottom";
        for kv in inner.split(',') {
            if let Some((k, v)) = kv.split_once('=') {
                if k.trim() == "facing" { f = v.trim(); }
                if k.trim() == "half" { h = v.trim(); }
            }
        }
        Some((f.to_string(), h.to_string()))
    };
    for y in y0..=y1 {
        for z in z0..=z1 {
            for x in x0..=x1 {
                let Some((facing, half)) = get_stair_fh(world, x, y, z) else { continue; };
                let (fx, fz) = dir_vec(&facing);
                let mut shape = "straight";
                if let Some((bf, bh)) = get_stair_fh(world, x + fx, y, z + fz) {
                    if bh == half {
                        if bf == left_of(&facing) { shape = "outer_left"; }
                        else if bf == right_of(&facing) { shape = "outer_right"; }
                    }
                }
                if shape == "straight" {
                    if let Some((ff, fh)) = get_stair_fh(world, x - fx, y, z - fz) {
                        if fh == half {
                            if ff == left_of(&facing) { shape = "inner_left"; }
                            else if ff == right_of(&facing) { shape = "inner_right"; }
                        }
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
fn j_str<'a>(v: &'a Value, k: &'a str, def: &'a str) -> &'a str {
    v.get(k).and_then(|x| x.as_str()).unwrap_or(def)
}

fn resolve_y(world: &World, v: &Value, key: &str, cx: i32, cz: i32, def: i32) -> i32 {
    if let Some(yv) = v.get(key) {
        if let Some(n) = yv.as_i64() {
            return n as i32;
        }
        if let Some(s) = yv.as_str() {
            if matches!(s.trim().to_lowercase().as_str(), "auto_ground" | "auto" | "ground" | "surface") {
                return world.surface_y(cx, cz, None);
            }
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
    } else if short.ends_with("_bricks") {
        Some(short.trim_end_matches('s').to_string()) // stone_bricks -> stone_brick
    } else if short.ends_with("_tiles") {
        Some(short.trim_end_matches('s').to_string()) // deepslate_tiles -> deepslate_tile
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

#[inline]
fn downhill_facing(gx: f32, gz: f32) -> &'static str {
    // Stairs ascend in the direction `facing` points!
    // If height increases along +gx, the uphill side is +X (`east`) and downhill side is -X (`west`).
    if gx.abs() >= gz.abs() {
        if gx >= 0.0 { "east" } else { "west" }
    } else if gz >= 0.0 {
        "south"
    } else {
        "north"
    }
}

// ============================================================================
// 1. GENERAL-PURPOSE PARAMETRIC CURVED & MULTI-SLOPE ROOF / SHELL SOLVER
// ============================================================================

/// Evaluate normalized elevation `e(u) in [0..1]` for `u in [0..1]` (`0 = eave`, `1 = apex/ridge`).
fn eval_roof_profile(u_in: f32, profile: &str, curvature: f32, inflection: f32) -> f32 {
    let u = u_in.clamp(0.0, 1.0);
    match profile {
        "linear" | "straight" => u,
        "convex" | "dome" | "arched" => {
            let p = (1.0 + curvature.clamp(0.05, 3.0)).max(1.05);
            1.0 - (1.0 - u).powf(p)
        }
        "ogee" | "bell" | "s_curve" => {
            // Smooth S-curve: concave lower skirt transitioning cleanly into convex upper crown!
            let k = inflection.clamp(0.2, 0.8);
            let p = (1.4 + curvature.clamp(0.0, 2.5)).max(1.2);
            if u < k {
                let t = u / k;
                k * t.powf(p)
            } else {
                let t = (u - k) / (1.0 - k).max(1e-4);
                k + (1.0 - k) * (1.0 - (1.0 - t).powf(p))
            }
        }
        "mansard" => {
            // Steep lower skirt breaking smoothly into shallow upper deck
            let brk = inflection.clamp(0.18, 0.55);
            let skirt_h = (0.72 + curvature.clamp(-0.2, 0.2)).clamp(0.45, 0.90);
            if u < brk {
                (u / brk) * skirt_h
            } else {
                skirt_h + ((u - brk) / (1.0 - brk).max(1e-4)) * (1.0 - skirt_h)
            }
        }
        // Default: "concave" (graceful sagging/catenary/upturned curve; curvature=0 -> straight)
        _ => {
            let p = (1.0 + curvature.clamp(-0.65, 3.0)).max(0.35);
            u.powf(p)
        }
    }
}

/// Evaluate footprint distance ratio `d_edge in [0..∞)` (`0 = center/ridge`, `1 = outer eave perimeter`)
/// and a smooth corner proximity factor `corner_w in [0..1]` for optional upturned corner flare.
fn eval_roof_footprint(
    dx: f32,
    dz: f32,
    footprint: &str,
    roof_type: &str,
    hw: f32,
    hd: f32,
    sides: i32,
    ridge_axis_x: bool,
    ridge_ratio: f32,
    angle_offset: f32,
    arm_ratio: f32,
) -> (f32, f32, bool) {
    // Returns `(d_norm, corner_w, is_gable_end_clip)` where `d_norm <= 1.0` is inside footprint.
    match footprint {
        "ellipse" | "circle" => {
            let r = ((dx / hw.max(1.0)).powi(2) + (dz / hd.max(1.0)).powi(2)).sqrt();
            (r, 0.0, false)
        }
        "polygon" => {
            let n = sides.clamp(3, 16) as f32;
            let nx = dx / hw.max(1.0);
            let nz = dz / hd.max(1.0);
            let r = (nx * nx + nz * nz).sqrt();
            if r < 1e-5 {
                return (0.0, 0.0, false);
            }
            let ang = nz.atan2(nx) - angle_offset;
            let sector = TAU / n;
            let local = (ang.rem_euclid(sector)) - sector * 0.5;
            // Distance to regular N-gon apothem (circumradius = 1 at vertices)
            let cos_half = (sector * 0.5).cos().max(0.25);
            let d_poly = r * local.cos() / cos_half;
            // Corner weight peaks sharply near polygon vertices (|local| -> sector/2)
            let ang_frac = (local.abs() / (sector * 0.5)).clamp(0.0, 1.0);
            let corner_w = ang_frac.powf(3.0) * d_poly.clamp(0.0, 1.0).powf(2.0);
            (d_poly, corner_w, false)
        }
        "cross" => {
            let nx = (dx / hw.max(1.0)).abs();
            let nz = (dz / hd.max(1.0)).abs();
            let arm = arm_ratio.clamp(0.25, 0.72);
            let in_x_arm = nx <= 1.0 && nz <= arm;
            let in_z_arm = nz <= 1.0 && nx <= arm;
            if !in_x_arm && !in_z_arm {
                return (2.0, 0.0, false);
            }
            // Distance from the nearest arm's centerline ridge
            let d_x = if in_x_arm { (nz / arm).max((nx - (1.0 - arm)).max(0.0) / arm) } else { 2.0 };
            let d_z = if in_z_arm { (nx / arm).max((nz - (1.0 - arm)).max(0.0) / arm) } else { 2.0 };
            let d_norm = d_x.min(d_z);
            let cw = (nx * nz).clamp(0.0, 1.0) * d_norm.clamp(0.0, 1.0);
            (d_norm, cw, false)
        }
        // Default: "rect"
        _ => {
            let nx = (dx / hw.max(1.0)).abs();
            let nz = (dz / hd.max(1.0)).abs();
            if nx > 1.0001 || nz > 1.0001 {
                return (nx.max(nz), 0.0, false);
            }
            let (u_along, u_across) = if ridge_axis_x { (nx, nz) } else { (nz, nx) };
            let corner_w = (nx.min(nz) / nx.max(nz).max(1e-4)).powf(2.4) * nx.max(nz).powf(2.2);
            match roof_type {
                "gable" | "barrel" => {
                    // Constant ridge along entire `u_along`, height depends purely on `u_across`!
                    (u_across, corner_w * 0.45, false)
                }
                "pyramid" => (nx.max(nz), corner_w, false),
                "hip_and_gable" => {
                    // Upper section is gable (clipped vertically at `gable_len`), lower skirt wraps around all 4 sides!
                    let g_cut = ridge_ratio.clamp(0.25, 0.80);
                    let d_end = ((u_along - g_cut) / (1.0 - g_cut).max(0.05)).clamp(0.0, 1.0);
                    // Lower skirt wraps horizontally, upper core forms clean gable ridge!
                    let d_hip = u_across.max(d_end);
                    let in_gable_core = u_along <= g_cut && u_across <= 0.65;
                    (d_hip, corner_w, in_gable_core)
                }
                // "hip" / "mansard"
                _ => {
                    let r_len = ridge_ratio.clamp(0.0, 0.92);
                    let d_end = if r_len >= 0.99 {
                        0.0
                    } else {
                        ((u_along - r_len) / (1.0 - r_len).max(0.05)).clamp(0.0, 1.0)
                    };
                    (u_across.max(d_end), corner_w, false)
                }
            }
        }
    }
}

/// Build a continuous-curvature parametric roof or bulbous onion/dome shell with automatic
/// slope-matched sub-block anti-aliasing (full / bottom-slab / top-slab / downhill-stairs).
pub fn build_parametric_roof(world: &mut World, args: &Value) {
    let cx = j_i32(args, "cx", 0);
    let cz = j_i32(args, "cz", 0);
    let y0 = resolve_y(world, args, "y", cx, cz, 72);
    let w = j_f32(args, "w", 18.0).clamp(4.0, 140.0);
    let d = j_f32(args, "d", 14.0).clamp(4.0, 140.0);
    let h = j_f32(args, "h", 9.0).clamp(2.0, 72.0);
    let overhang = j_f32(args, "overhang", 1.5).clamp(0.0, 6.0);
    let footprint = j_str(args, "footprint", "rect").to_lowercase();
    let roof_type = j_str(args, "roof_type", "hip").to_lowercase();
    let profile = j_str(args, "profile", "concave").to_lowercase();
    let curvature = j_f32(args, "curvature", 0.55).clamp(-0.65, 3.0);
    let inflection = j_f32(args, "inflection", 0.45).clamp(0.18, 0.82);
    let corner_lift = j_f32(args, "corner_lift", 0.0).clamp(0.0, 8.0);
    let ridge_ratio = j_f32(args, "ridge_ratio", if roof_type == "hip_and_gable" { 0.56 } else { 0.42 }).clamp(0.0, 0.95);
    let ridge_axis_x = j_str(args, "ridge_axis", if w >= d { "x" } else { "z" }).eq_ignore_ascii_case("x");
    let sides = j_i32(args, "sides", 8).clamp(3, 16);
    let angle_offset = j_f32(args, "angle_offset", 0.0).to_radians();
    let arm_ratio = j_f32(args, "arm_ratio", 0.46).clamp(0.25, 0.72);
    let auto_subblocks = j_bool(args, "auto_subblocks", true);
    let fill_gable_wall = j_bool(args, "fill_gable_wall", true);
    let shell_thickness = j_i32(args, "thickness", 1).clamp(1, 3);

    let roof_str = j_str(args, "roof", j_str(args, "block", "deepslate_tile_stairs"))
        .trim_end_matches("_stairs")
        .trim_end_matches("_slab");
    // Normalize base solid roof block cleanly if user passed "deepslate_tiles" or "spruce_planks"
    let roof_solid_name = {
        let raw = j_str(args, "roof", j_str(args, "block", "deepslate_tiles"));
        if raw.ends_with("_stairs") || raw.ends_with("_slab") {
            let st = raw.trim_end_matches("_stairs").trim_end_matches("_slab");
            if matches!(st, "stone_brick" | "deepslate_brick" | "deepslate_tile" | "mud_brick" | "nether_brick" | "red_nether_brick" | "end_stone_brick" | "polished_blackstone_brick" | "prismarine_brick" | "tuff_brick" | "brick") {
                format!("{}s", st)
            } else if matches!(st, "oak" | "spruce" | "birch" | "jungle" | "acacia" | "dark_oak" | "mangrove" | "cherry" | "bamboo" | "crimson" | "warped" | "pale_oak") {
                format!("{}_planks", st)
            } else {
                st.to_string()
            }
        } else {
            raw.to_string()
        }
    };
    let _ = roof_str;
    let trim_name = j_str(args, "trim", "polished_deepslate");
    let ridge_name = j_str(args, "ridge", trim_name);
    let gable_wall_name = j_str(args, "gable_wall", j_str(args, "wall", "calcite"));
    let soffit_name_opt = args.get("soffit").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty());

    let explicit_stairs = args.get("roof_stairs").and_then(|v| v.as_str()).map(|s| s.to_string())
        .or_else(|| derive_subblock_name(&roof_solid_name, "stairs"));
    let explicit_slab = args.get("roof_slab").and_then(|v| v.as_str()).map(|s| s.to_string())
        .or_else(|| derive_subblock_name(&roof_solid_name, "slab"));
    let trim_slab = args.get("trim_slab").and_then(|v| v.as_str()).map(|s| s.to_string())
        .or_else(|| derive_subblock_name(trim_name, "slab"));

    let b_roof = world.palette.get_or_insert(&roof_solid_name);
    let b_trim = world.palette.get_or_insert(trim_name);
    let b_ridge = world.palette.get_or_insert(ridge_name);
    let b_gable = world.palette.get_or_insert(gable_wall_name);
    let b_soffit = soffit_name_opt.map(|s| world.palette.get_or_insert(s));

    // Special 3D bulbous revolution branch for `"onion"` profile!
    if profile == "onion" {
        let rx = (w * 0.5).max(2.5);
        let rz = (d * 0.5).max(2.5);
        let bulge = (1.15 + curvature.clamp(0.0, 1.5) * 0.25).clamp(1.0, 1.55);
        let hi = h.ceil() as i32;
        let ri_x = (rx * bulge + 2.0).ceil() as i32;
        let ri_z = (rz * bulge + 2.0).ceil() as i32;
        let poly = footprint == "polygon";
        let n_f = sides.clamp(3, 16) as f32;
        for dy in 0..=hi {
            let t = dy as f32 / hi.max(1) as f32;
            // Bulbous radial envelope: starts at 0.72 base, swells to `bulge` at t=0.28, tapers smoothly to fine spire!
            let r_env = if t < 0.30 {
                let s = t / 0.30;
                0.72 + (bulge - 0.72) * (s * PI * 0.5).sin()
            } else {
                let s = (t - 0.30) / 0.70;
                bulge * (1.0 - s).powf(1.45) * (1.0 + 0.18 * (s * PI).sin())
            };
            let wy = y0 + dy;
            if wy < world.min_y_limit || wy > world.max_y_limit { continue; }
            for dz in -ri_z..=ri_z {
                for dx in -ri_x..=ri_x {
                    let nx = dx as f32 / rx;
                    let nz = dz as f32 / rz;
                    let mut dist = (nx * nx + nz * nz).sqrt();
                    let mut on_rib = false;
                    if poly && dist > 1e-4 {
                        let ang = nz.atan2(nx) - angle_offset;
                        let sec = TAU / n_f;
                        let loc = ang.rem_euclid(sec) - sec * 0.5;
                        dist = dist * loc.cos() / (sec * 0.5).cos().max(0.25);
                        on_rib = (loc.abs() / (sec * 0.5)) > 0.82;
                    }
                    let thick = (shell_thickness as f32 + 0.45) / rx.min(rz);
                    if dist <= r_env + 0.04 && dist >= (r_env - thick).max(0.0) {
                        world.set_id(cx + dx, wy, cz + dz, if on_rib || t > 0.88 { b_trim } else { b_roof });
                    }
                }
            }
        }
        // Finial tip
        for fdy in 1..=3 {
            let fy = y0 + hi + fdy;
            if fy <= world.max_y_limit {
                world.set_id(cx, fy, cz, b_ridge);
            }
        }
        return;
    }

    let hw = w * 0.5 + overhang;
    let hd = d * 0.5 + overhang;
    let core_hw = (w * 0.5).max(1.5);
    let core_hd = (d * 0.5).max(1.5);
    let ix_span = hw.ceil() as i32 + 1;
    let iz_span = hd.ceil() as i32 + 1;

    // Helper evaluating continuous roof height at floating `(dx, dz)`
    let sample_h = |fx: f32, fz: f32| -> Option<(f32, f32, f32)> {
        let (d_norm, corner_w, _in_gable) = eval_roof_footprint(
            fx, fz, &footprint, &roof_type, hw, hd, sides, ridge_axis_x, ridge_ratio, angle_offset, arm_ratio,
        );
        if d_norm > 1.0001 {
            return None;
        }
        let u = (1.0 - d_norm).clamp(0.0, 1.0);
        let base_e = if roof_type == "barrel" {
            // Semicircular/arched barrel shell
            (1.0 - d_norm * d_norm).max(0.0).sqrt()
        } else {
            eval_roof_profile(u, &profile, curvature, inflection)
        };
        let lift = corner_lift * corner_w;
        Some((y0 as f32 + base_e * h + lift, d_norm, corner_w))
    };

    // Precompute height grid so we have exact finite-difference slopes and zero vertical gaps!
    let gw = (ix_span * 2 + 1) as usize;
    let gd = (iz_span * 2 + 1) as usize;
    let mut h_grid: Vec<Option<(f32, f32, f32)>> = vec![None; gw * gd];
    for dz in -iz_span..=iz_span {
        for dx in -ix_span..=ix_span {
            let idx = (dz + iz_span) as usize * gw + (dx + ix_span) as usize;
            h_grid[idx] = sample_h(dx as f32, dz as f32);
        }
    }

    let get_h = |dx: i32, dz: i32| -> Option<f32> {
        if dx < -ix_span || dx > ix_span || dz < -iz_span || dz > iz_span {
            return None;
        }
        h_grid[(dz + iz_span) as usize * gw + (dx + ix_span) as usize].map(|v| v.0)
    };

    let mut min_wy = world.max_y_limit;
    let mut max_wy = world.min_y_limit;

    for dz in -iz_span..=iz_span {
        for dx in -ix_span..=ix_span {
            let Some((yf, d_norm, corner_w)) = h_grid[(dz + iz_span) as usize * gw + (dx + ix_span) as usize] else {
                continue;
            };
            let wx = cx + dx;
            let wz = cz + dz;

            // Compute exact downhill gradient from neighbors
            let hx_p = get_h(dx + 1, dz).unwrap_or(yf);
            let hx_m = get_h(dx - 1, dz).unwrap_or(yf);
            let hz_p = get_h(dx, dz + 1).unwrap_or(yf);
            let hz_m = get_h(dx, dz - 1).unwrap_or(yf);
            let gx = (hx_p - hx_m) * 0.5;
            let gz = (hz_p - hz_m) * 0.5;
            let slope = (gx * gx + gz * gz).sqrt();

            // Lowest neighbor height guarantees continuous watertight shell on steep slopes!
            let mut min_nb_y = yf;
            for (nx, nz) in [(dx + 1, dz), (dx - 1, dz), (dx, dz + 1), (dx, dz - 1)] {
                if let Some(nh) = get_h(nx, nz) {
                    min_nb_y = min_nb_y.min(nh);
                }
            }

            let y_floor = yf.floor() as i32;
            let frac = yf - y_floor as f32;
            let y_base = (min_nb_y.floor() as i32).min(y_floor).max(y0 - 1);

            let is_ridge = d_norm <= (1.15 / hw.min(hd).max(2.0));
            let is_eave = d_norm >= (1.0 - 1.15 / hw.min(hd).max(2.0));
            let is_hip_rib = corner_w >= 0.55 && d_norm >= 0.12 && matches!(roof_type.as_str(), "hip" | "hip_and_gable" | "pyramid");

            // Fill vertical backing column on steep jumps so there are NEVER diagonal sky holes!
            let fill_bottom = (y_base - (shell_thickness - 1)).max(world.min_y_limit);
            let fill_top = (y_floor - 1).min(world.max_y_limit);
            if fill_bottom <= fill_top {
                for wy in fill_bottom..=fill_top {
                    world.set_id(wx, wy, wz, if is_eave || is_hip_rib { b_trim } else { b_roof });
                    min_wy = min_wy.min(wy);
                    max_wy = max_wy.max(wy);
                }
            }

            // Optional soffit block directly below roof shell
            if let Some(sof) = b_soffit {
                let sy = fill_bottom - 1;
                if sy >= y0 - 1 && sy >= world.min_y_limit && sy <= world.max_y_limit {
                    world.set_id(wx, sy, wz, sof);
                }
            }

            // Surface cap voxel at `y_floor`: slope-matched sub-block anti-aliasing!
            if y_floor >= world.min_y_limit && y_floor <= world.max_y_limit {
                let cap_id = if is_ridge {
                    if auto_subblocks && frac < 0.55 {
                        if let Some(ref ts) = trim_slab {
                            world.palette.get_or_insert(&format!("{}[type=bottom]", ts))
                        } else {
                            b_ridge
                        }
                    } else {
                        b_ridge
                    }
                } else if is_eave || is_hip_rib {
                    if auto_subblocks && frac < 0.45 {
                        if let Some(ref ts) = trim_slab {
                            world.palette.get_or_insert(&format!("{}[type=bottom]", ts))
                        } else {
                            b_trim
                        }
                    } else {
                        b_trim
                    }
                } else if auto_subblocks {
                    if slope < 0.62 {
                        // Low-pitch roof: smooth half-slab progression eliminates stair-stepping!
                        if frac < 0.48 {
                            if let Some(ref sl) = explicit_slab {
                                world.palette.get_or_insert(&format!("{}[type=bottom]", sl))
                            } else {
                                b_roof
                            }
                        } else {
                            b_roof
                        }
                    } else if slope <= 1.65 {
                        // Medium/classical pitch: directional downhill stairs + slab transitions!
                        if frac < 0.25 {
                            if let Some(ref sl) = explicit_slab {
                                world.palette.get_or_insert(&format!("{}[type=bottom]", sl))
                            } else {
                                b_roof
                            }
                        } else if frac < 0.80 {
                            if let Some(ref st) = explicit_stairs {
                                let facing = downhill_facing(gx, gz);
                                world.palette.get_or_insert(&format!("{}[facing={},half=bottom]", st, facing))
                            } else {
                                b_roof
                            }
                        } else {
                            b_roof
                        }
                    } else {
                        // Steep spire/mansard skirt: solid full blocks for clean silhouette
                        b_roof
                    }
                } else {
                    b_roof
                };

                world.set_id(wx, y_floor, wz, cap_id);
                min_wy = min_wy.min(y_floor);
                max_wy = max_wy.max(y_floor);
            }

            // Fill gable end triangular walls cleanly for `gable` / `hip_and_gable` / `barrel`!
            if fill_gable_wall && footprint == "rect" {
                let on_gable_face = match roof_type.as_str() {
                    "gable" | "barrel" => {
                        if ridge_axis_x {
                            (dx.abs() as f32 - core_hw).abs() <= 0.65 && (dz.abs() as f32) <= core_hd + 0.2
                        } else {
                            (dz.abs() as f32 - core_hd).abs() <= 0.65 && (dx.abs() as f32) <= core_hw + 0.2
                        }
                    }
                    "hip_and_gable" => {
                        let g_pos = ridge_ratio * if ridge_axis_x { hw } else { hd };
                        if ridge_axis_x {
                            (dx.abs() as f32 - g_pos).abs() <= 0.65 && (dz.abs() as f32) <= core_hd * 0.72
                        } else {
                            (dz.abs() as f32 - g_pos).abs() <= 0.65 && (dx.abs() as f32) <= core_hw * 0.72
                        }
                    }
                    _ => false,
                };
                if on_gable_face && y_floor > y0 {
                    let wall_bot = if roof_type == "hip_and_gable" {
                        y0 + (h * 0.35).floor() as i32
                    } else {
                        y0
                    };
                    for wy in wall_bot.max(world.min_y_limit)..y_floor.min(world.max_y_limit) {
                        if world.get_id(wx, wy, wz) == 0 {
                            world.set_id(wx, wy, wz, b_gable);
                        }
                    }
                }
            }
        }
    }

    // Auto-resolve stair corners cleanly inside the same atomic transaction!
    if auto_subblocks && min_wy <= max_wy {
        auto_join_stairs_in_tx(world, [cx - ix_span, min_wy, cz - iz_span, cx + ix_span, max_wy, cz + iz_span]);
    }
}

// ============================================================================
// 2. GENERAL-PURPOSE PARAMETRIC ARCH / VAULT / DOME / RADIAL TRACERY SOLVER
// ============================================================================

/// Evaluate normalized arch profile height in `[0..1]` for normalized half-span `s in [0..1]`.
/// Returns `None` if outside the open arch curve.
fn eval_arch_curve(s_in: f32, arch_profile: &str, sharpness: f32) -> f32 {
    let s = s_in.clamp(0.0, 1.0);
    match arch_profile {
        "pointed" | "gothic" | "lancet" => {
            // Authentic two-centered pointed arch: center offset `e >= 0` produces clean cusp at s=0!
            let e = sharpness.clamp(0.15, 1.6);
            let r = 1.0 + e;
            let h_max = (r * r - e * e).max(1e-4).sqrt();
            let y = (r * r - (s + e) * (s + e)).max(0.0).sqrt();
            (y / h_max).clamp(0.0, 1.0)
        }
        "parabolic" | "catenary" => (1.0 - s * s).clamp(0.0, 1.0),
        "elliptical" | "three_center" => (1.0 - s.powf(2.4)).max(0.0).powf(0.45),
        "horseshoe" => {
            // Extends cleanly with a subtle pinch near s=1
            let theta = s * (PI * 0.62);
            (theta.cos() + 0.35).clamp(0.0, 1.35) / 1.35
        }
        "ogee" => {
            // Smooth reverse-inflection arch peaking to an acute spire tip
            if s < 0.5 {
                let t = s * 2.0;
                1.0 - 0.5 * t * t
            } else {
                let t = (1.0 - s) * 2.0;
                0.5 * t * t
            }
        }
        // Default: "semicircular"
        _ => (1.0 - s * s).max(0.0).sqrt(),
    }
}

/// Build hollow parametric architectural vaults (barrel, groin, ribbed, fan), smooth/polygonal domes,
/// or radial/rose window tracery with customizable palettes.
pub fn build_parametric_vault(world: &mut World, args: &Value) {
    let cx = j_i32(args, "cx", 0);
    let cz = j_i32(args, "cz", 0);
    let y0 = resolve_y(world, args, "y", cx, cz, 68);
    let vault_type = j_str(args, "vault_type", "ribbed").to_lowercase();
    let arch_profile = j_str(args, "arch_profile", "pointed").to_lowercase();
    let sharpness = j_f32(args, "sharpness", 0.55).clamp(0.1, 1.8);
    let w = j_f32(args, "w", 14.0).clamp(5.0, 96.0);
    let d = j_f32(args, "d", 14.0).clamp(5.0, 96.0);
    let h = j_f32(args, "h", 9.0).clamp(3.0, 64.0);
    let spring_h = j_i32(args, "spring_h", 0).clamp(0, 32);
    let shell_t = j_f32(args, "thickness", 1.25).clamp(0.85, 3.0);
    let rib_spacing = j_i32(args, "rib_spacing", 5).clamp(3, 16);
    let sides = j_i32(args, "sides", 0).clamp(0, 16); // 0 = circular dome, >= 3 = polygonal ribbed dome
    let oculus_r = j_f32(args, "oculus_radius", 0.0).clamp(0.0, 12.0);
    let axis_x = j_str(args, "axis", "z").eq_ignore_ascii_case("x");
    let carve_interior = j_bool(args, "carve_interior", true);

    let b_web = world.palette.get_or_insert(j_str(args, "web", j_str(args, "block", "stone_bricks")));
    let b_rib = world.palette.get_or_insert(j_str(args, "rib", "polished_deepslate"));
    let b_trim = world.palette.get_or_insert(j_str(args, "trim", "chiseled_stone_bricks"));
    let b_glass = world.palette.get_or_insert(j_str(args, "glass", "light_blue_stained_glass"));
    let b_glass_alt = world.palette.get_or_insert(j_str(args, "glass_alt", "amber_stained_glass"));
    let b_glass_alt = if world.palette.vis(b_glass_alt).base_name == "amber_stained_glass" {
        world.palette.get_or_insert("orange_stained_glass")
    } else {
        b_glass_alt
    };

    // Special branch: Parametric Radial / Rose Window Tracery on an XZ-vertical wall plane!
    if vault_type == "rose_tracery" || vault_type == "tracery" {
        let radius = j_f32(args, "radius", (w.min(h) * 0.5).max(4.0)).clamp(3.0, 32.0);
        let spokes = j_i32(args, "spokes", 12).clamp(4, 24) as f32;
        let rings = j_i32(args, "rings", 2).clamp(1, 4);
        let depth = j_i32(args, "depth", 2).clamp(1, 4);
        let ri = radius.ceil() as i32 + 1;
        let cy = y0 + ri;
        let sec = TAU / spokes;
        for dv in -ri..=ri {
            for du in -ri..=ri {
                let r = ((du * du + dv * dv) as f32).sqrt();
                if r > radius + 0.65 { continue; }
                let rn = r / radius.max(1.0);
                let ang = (dv as f32).atan2(du as f32);
                let loc = (ang.rem_euclid(sec) - sec * 0.5).abs();
                let arc_dist = r * loc; // tangential distance to nearest radial mullion
                let on_outer_frame = r >= radius - 0.85;
                let on_hub = rn <= 0.18;
                let on_spoke = rn > 0.16 && arc_dist <= 0.48 && (rn < 0.72 || ((ang / sec).floor() as i32) % 2 == 0);
                let mut on_ring = false;
                for rk in 1..=rings {
                    let ring_r = rk as f32 / (rings as f32 + 0.55);
                    // Subtle petal scalloping on outer ring!
                    let petal = if rk == rings { 0.045 * (ang * spokes).cos() } else { 0.0 };
                    if (rn - (ring_r + petal)).abs() <= (0.65 / radius.max(3.0)) {
                        on_ring = true;
                    }
                }
                let wy = cy + dv;
                if wy < world.min_y_limit || wy > world.max_y_limit { continue; }
                for dd in 0..depth {
                    let (wx, wz) = if axis_x { (cx + dd, cz + du) } else { (cx + du, cz + dd) };
                    if on_outer_frame {
                        world.set_id(wx, wy, wz, b_rib);
                    } else if on_hub || on_spoke || on_ring {
                        // Recessed stone tracery centered inside wall depth
                        if dd == 0 || dd == depth - 1 || depth <= 2 {
                            world.set_id(wx, wy, wz, b_trim);
                        } else {
                            world.set_id(wx, wy, wz, b_web);
                        }
                    } else if dd == depth / 2 {
                        let sector_idx = (ang.rem_euclid(TAU) / sec).floor() as i32;
                        let g_id = if (sector_idx + (rn * 3.0) as i32) % 2 == 0 { b_glass } else { b_glass_alt };
                        world.set_id(wx, wy, wz, g_id);
                    } else {
                        world.set_id(wx, wy, wz, 0);
                    }
                }
            }
        }
        return;
    }

    let hw = (w * 0.5).max(2.0);
    let hd = (d * 0.5).max(2.0);
    let ix_span = hw.ceil() as i32;
    let iz_span = hd.ceil() as i32;
    let y_spring = y0 + spring_h;
    let hi = h.ceil() as i32 + 2;

    // Optional springing piers / walls from y0..y_spring
    if spring_h > 0 {
        for dy in 0..spring_h {
            let wy = y0 + dy;
            if wy < world.min_y_limit || wy > world.max_y_limit { continue; }
            for dz in -iz_span..=iz_span {
                for dx in -ix_span..=ix_span {
                    let on_x = dx.abs() >= ix_span - 1;
                    let on_z = dz.abs() >= iz_span - 1;
                    let place_pier = match vault_type.as_str() {
                        "barrel" => if axis_x { on_z } else { on_x },
                        "dome" => {
                            let rn = ((dx as f32 / hw).powi(2) + (dz as f32 / hd).powi(2)).sqrt();
                            rn >= 0.86 && rn <= 1.04
                        }
                        _ => on_x && on_z, // 4 corner piers for groin / ribbed / fan vaults!
                    };
                    if place_pier {
                        world.set_id(cx + dx, wy, cz + dz, if dy == 0 || dy == spring_h - 1 { b_trim } else { b_rib });
                    }
                }
            }
        }
    }

    // Evaluate continuous vault ceiling surface + ribs!
    for dz in -iz_span..=iz_span {
        for dx in -ix_span..=ix_span {
            let nx = (dx as f32 / hw).abs();
            let nz = (dz as f32 / hd).abs();
            let (surf_norm, is_rib, is_boss, inside_fp) = match vault_type.as_str() {
                "barrel" => {
                    let s = if axis_x { nz } else { nx };
                    let along = if axis_x { dx } else { dz };
                    let c = eval_arch_curve(s, &arch_profile, sharpness);
                    let rib = along.rem_euclid(rib_spacing) == 0 || along.abs() >= (if axis_x { ix_span } else { iz_span }) - 1;
                    (c, rib, false, nx <= 1.02 && nz <= 1.02)
                }
                "groin" | "ribbed" => {
                    let cx_v = eval_arch_curve(nx, &arch_profile, sharpness);
                    let cz_v = eval_arch_curve(nz, &arch_profile, sharpness);
                    // Groin/ribbed vault ceiling = max of the two perpendicular intersecting vaults!
                    let c = cx_v.max(cz_v);
                    let diag_dist = (nx - nz).abs();
                    let on_diag_rib = vault_type == "ribbed" && diag_dist <= (1.15 / hw.min(hd).max(2.0));
                    let on_edge_rib = vault_type == "ribbed" && (nx >= 0.90 || nz >= 0.90);
                    let on_ridge_rib = vault_type == "ribbed" && (nx <= 0.08 || nz <= 0.08);
                    let boss = nx <= 0.14 && nz <= 0.14;
                    (c, on_diag_rib || on_edge_rib || on_ridge_rib, boss, nx <= 1.02 && nz <= 1.02)
                }
                "fan" => {
                    // Inverted conoids springing cleanly from the 4 corners `(±1, ±1)`!
                    let d_corner = ((1.0 - nx).powi(2) + (1.0 - nz).powi(2)).sqrt().clamp(0.0, 1.42);
                    let s = (1.0 - d_corner.min(1.0)).clamp(0.0, 1.0);
                    let c = if d_corner <= 1.0 {
                        eval_arch_curve(s, &arch_profile, sharpness)
                    } else {
                        1.0 // Flat decorated central spandrel!
                    };
                    // Radiating fan ribs from each corner + concentric rib rings
                    let ang = (1.0 - nz).atan2(1.0 - nx);
                    let spoke_phase = (ang * 8.0 / (PI * 0.5)).fract();
                    let on_fan_rib = d_corner <= 1.02
                        && (spoke_phase < 0.14 || spoke_phase > 0.86 || (d_corner - 0.52).abs() < 0.08 || (d_corner - 0.96).abs() < 0.08);
                    let boss = nx <= 0.16 && nz <= 0.16;
                    (c, on_fan_rib, boss, nx <= 1.02 && nz <= 1.02)
                }
                // "dome" (circular OR polygonal N-gon drum dome with ribs + optional oculus!)
                _ => {
                    let mut r_norm = (nx * nx + nz * nz).sqrt();
                    let mut on_rib = false;
                    if sides >= 3 && r_norm > 1e-4 {
                        let n_f = sides as f32;
                        let sec = TAU / n_f;
                        let ang = (dz as f32).atan2(dx as f32);
                        let loc = ang.rem_euclid(sec) - sec * 0.5;
                        r_norm = r_norm * loc.cos() / (sec * 0.5).cos().max(0.25);
                        on_rib = (loc.abs() / (sec * 0.5)) > 0.84;
                    } else if r_norm > 1e-4 {
                        let ang = (dz as f32).atan2(dx as f32);
                        let sec = TAU / 8.0;
                        let loc = (ang.rem_euclid(sec) - sec * 0.5).abs();
                        on_rib = (r_norm * loc) <= 0.10;
                    }
                    let dist_blocks = ((dx * dx + dz * dz) as f32).sqrt();
                    let in_oculus = oculus_r > 0.5 && dist_blocks < oculus_r;
                    let on_oculus_ring = oculus_r > 0.5 && (dist_blocks - oculus_r).abs() <= 0.9;
                    let c = eval_arch_curve(r_norm, &arch_profile, sharpness);
                    (c, on_rib || on_oculus_ring, !in_oculus && r_norm <= 0.12, r_norm <= 1.02 && !in_oculus)
                }
            };

            if !inside_fp {
                continue;
            }
            let y_ceil = y_spring as f32 + surf_norm * h;
            let yc_i = y_ceil.round() as i32;

            // Compute neighbor minimum ceiling height so steep vault springings stay 100% solid!
            let wx = cx + dx;
            let wz = cz + dz;
            let y_top = (y_ceil + shell_t).ceil() as i32;
            let y_bot = if is_rib { (yc_i - 1).max(y_spring) } else { yc_i.max(y_spring) };

            if carve_interior {
                for wy in y_spring.max(world.min_y_limit)..y_bot.min(world.max_y_limit) {
                    world.set_id(wx, wy, wz, 0);
                }
            }
            for wy in y_bot.max(world.min_y_limit)..=y_top.min(y_spring + hi).min(world.max_y_limit) {
                let id = if is_boss && wy == y_bot {
                    b_trim
                } else if is_rib && wy <= yc_i + 1 {
                    b_rib
                } else {
                    b_web
                };
                world.set_id(wx, wy, wz, id);
            }
        }
    }
}

// ============================================================================
// 3. GENERAL-PURPOSE INTERIOR STRUCTURAL SOLVER (FLOORS / COLUMNS / STAIRS / TRUSSES)
// ============================================================================

/// Detect 2D interior footprint cells strictly enclosed by existing solid walls at height band `[y_lo..=y_hi]`.
/// Falls back to inner inset of bounds if no enclosure walls exist yet!
fn detect_interior_footprint(
    world: &World,
    x0: i32,
    z0: i32,
    x1: i32,
    z1: i32,
    y_lo: i32,
    y_hi: i32,
) -> HashSet<(i32, i32)> {
    let w = (x1 - x0 + 1) as usize;
    let d = (z1 - z0 + 1) as usize;
    if w < 3 || d < 3 {
        return HashSet::new();
    }
    // A column `(x, z)` counts as a wall barrier if at least 1 solid non-air block exists in `[y_lo..=y_hi]`
    let mut blocked = vec![false; w * d];
    let mut wall_count = 0usize;
    for lz in 0..d {
        for lx in 0..w {
            let wx = x0 + lx as i32;
            let wz = z0 + lz as i32;
            let mut is_wall = false;
            for wy in y_lo..=y_hi {
                let id = world.get_id(wx, wy, wz);
                if id != 0 && !world.palette.vis(id).is_water {
                    is_wall = true;
                    break;
                }
            }
            if is_wall {
                blocked[lz * w + lx] = true;
                wall_count += 1;
            }
        }
    }

    // Flood-fill exterior from the outer perimeter of the query box
    let mut exterior = vec![false; w * d];
    let mut q: VecDeque<(usize, usize)> = VecDeque::new();
    for lx in 0..w {
        for lz in [0, d - 1] {
            if !blocked[lz * w + lx] && !exterior[lz * w + lx] {
                exterior[lz * w + lx] = true;
                q.push_back((lx, lz));
            }
        }
    }
    for lz in 0..d {
        for lx in [0, w - 1] {
            if !blocked[lz * w + lx] && !exterior[lz * w + lx] {
                exterior[lz * w + lx] = true;
                q.push_back((lx, lz));
            }
        }
    }
    while let Some((lx, lz)) = q.pop_front() {
        for (dx, dz) in [(1isize, 0), (-1, 0), (0, 1), (0, -1)] {
            let nx = lx as isize + dx;
            let nz = lz as isize + dz;
            if nx >= 0 && nx < w as isize && nz >= 0 && nz < d as isize {
                let ux = nx as usize;
                let uz = nz as usize;
                let idx = uz * w + ux;
                if !blocked[idx] && !exterior[idx] {
                    exterior[idx] = true;
                    q.push_back((ux, uz));
                }
            }
        }
    }

    let mut interior = HashSet::new();
    for lz in 0..d {
        for lx in 0..w {
            let idx = lz * w + lx;
            if !blocked[idx] && !exterior[idx] {
                interior.insert((x0 + lx as i32, z0 + lz as i32));
            }
        }
    }

    // If user called on an open box or unenclosed shell (interior empty or open doorways leaked flood-fill),
    // compute wall bounding box inside `[x0..=x1, z0..=z1]` and return its safe inset!
    if interior.len() < 9 && wall_count < (w + d) {
        for wz in (z0 + 1)..=(z1 - 1) {
            for wx in (x0 + 1)..=(x1 - 1) {
                interior.insert((wx, wz));
            }
        }
    } else if interior.len() < 9 {
        // Enclosure likely had wide open doorways: seal 1..3-block doorway gaps along wall perimeter cleanly via scanline interior test!
        for lz in 1..(d - 1) {
            let mut min_w = None;
            let mut max_w = None;
            for lx in 0..w {
                if blocked[lz * w + lx] {
                    if min_w.is_none() { min_w = Some(lx); }
                    max_w = Some(lx);
                }
            }
            if let (Some(a), Some(b)) = (min_w, max_w) {
                for lx in (a + 1)..b {
                    if !blocked[lz * w + lx] {
                        interior.insert((x0 + lx as i32, z0 + lz as i32));
                    }
                }
            }
        }
    }
    interior
}

/// Build a headroom-verified (`>= 3` air above every tread, `<= 0.5`-block smooth step-up)
/// Spiral, Switchback (Double-Run), or Straight Grand Staircase connecting `y_start -> y_end`!
pub fn build_interior_staircase(world: &mut World, args: &Value) {
    let cx = j_i32(args, "cx", 0);
    let cz = j_i32(args, "cz", 0);
    let y_start = j_i32(args, "y_start", resolve_y(world, args, "y", cx, cz, 64));
    let y_end = j_i32(args, "y_end", y_start + j_i32(args, "rise", 6)).max(y_start + 1);
    let stair_type = j_str(args, "stair_type", "spiral").to_lowercase();
    let width = j_i32(args, "width", 2).clamp(1, 5);
    let radius = j_i32(args, "radius", 3).clamp(2, 6);
    let headroom = j_i32(args, "headroom", 3).clamp(3, 6);
    let facing = j_str(args, "facing", "north").to_lowercase();

    let step_base = j_str(args, "step_block", j_str(args, "block", "oak_planks"));
    let slab_name = args.get("step_slab").and_then(|v| v.as_str()).map(|s| s.to_string())
        .or_else(|| derive_subblock_name(step_base, "slab"))
        .unwrap_or_else(|| "oak_slab".to_string());
    let stairs_name = args.get("step_stairs").and_then(|v| v.as_str()).map(|s| s.to_string())
        .or_else(|| derive_subblock_name(step_base, "stairs"))
        .unwrap_or_else(|| "oak_stairs".to_string());
    let pillar_id = world.palette.get_or_insert(j_str(args, "pillar", "stripped_spruce_log"));
    let rail_id = world.palette.get_or_insert(j_str(args, "railing", "spruce_fence"));
    let solid_id = world.palette.get_or_insert(step_base);
    let slab_bot_id = world.palette.get_or_insert(&format!("{}[type=bottom]", slab_name));
    let slab_top_id = world.palette.get_or_insert(&format!("{}[type=top]", slab_name));

    let clear_head = |w: &mut World, x: i32, tread_y: i32, z: i32| {
        for dy in 1..=headroom {
            let wy = tread_y + dy;
            if wy >= w.min_y_limit && wy <= w.max_y_limit {
                w.set_id(x, wy, z, 0);
            }
        }
    };

    match stair_type.as_str() {
        "switchback" | "double_run" | "u_turn" => {
            // Double-run switchback staircase with mid-landing & central newel divider!
            // Guaranteed zero head-bonk: every tread carves `headroom >= 3` clear air above it!
            let total_rise = y_end - y_start;
            let first_rise = total_rise / 2;
            let second_rise = total_rise - first_rise;
            let (fx, fz, rx, rz, dir_up, dir_ret) = match facing.as_str() {
                "south" => (0, 1, -1, 0, "south", "north"),
                "east" => (1, 0, 0, 1, "east", "west"),
                "west" => (-1, 0, 0, -1, "west", "east"),
                _ => (0, -1, 1, 0, "north", "south"),
            };
            let st_up = world.palette.get_or_insert(&format!("{}[facing={},half=bottom]", stairs_name, dir_up));
            let st_ret = world.palette.get_or_insert(&format!("{}[facing={},half=bottom]", stairs_name, dir_ret));
            let st_up_inv = world.palette.get_or_insert(&format!("{}[facing={},half=top]", stairs_name, dir_ret));
            let st_ret_inv = world.palette.get_or_insert(&format!("{}[facing={},half=top]", stairs_name, dir_up));

            // Flight 1: ascending from step 0..first_rise along `(fx, fz)` at lateral offset `0..width`
            for s in 0..first_rise {
                let sy = y_start + s + 1;
                for u in 0..width {
                    let wx = cx + fx * s + rx * u;
                    let wz = cz + fz * s + rz * u;
                    clear_head(world, wx, sy, wz);
                    world.set_id(wx, sy, wz, st_up);
                    if s > 0 {
                        world.set_id(wx, sy - 1, wz, st_up_inv);
                    }
                }
                // Outer side handrail
                let ox = cx + fx * s - rx;
                let oz = cz + fz * s - rz;
                world.set_id(ox, sy, oz, solid_id);
                world.set_id(ox, sy + 1, oz, rail_id);
            }

            // Mid-landing spanning BOTH flights + central divider width!
            let land_y = y_start + first_rise;
            let total_w = width * 2 + 1;
            for d_step in first_rise..(first_rise + 2) {
                for u in 0..total_w {
                    let wx = cx + fx * d_step + rx * u;
                    let wz = cz + fz * d_step + rz * u;
                    clear_head(world, wx, land_y, wz);
                    world.set_id(wx, land_y, wz, solid_id);
                    if d_step == first_rise + 1 {
                        let bx = wx + fx;
                        let bz = wz + fz;
                        world.set_id(bx, land_y + 1, bz, rail_id);
                    }
                }
            }

            // Central newel / divider stringer at lateral offset `width`
            for s in 0..first_rise.max(second_rise) {
                let wx = cx + fx * s + rx * width;
                let wz = cz + fz * s + rz * width;
                let top_y = (y_start + s + 2).min(y_end + 1);
                for wy in y_start..=top_y {
                    world.set_id(wx, wy, wz, if s == 0 { pillar_id } else { solid_id });
                }
                world.set_id(wx, top_y + 1, wz, rail_id);
            }

            // Flight 2: returning from mid-landing back along `(-fx, -fz)` at lateral offset `(width+1)..(width*2+1)`
            for s in 0..second_rise {
                let sy = land_y + s + 1;
                let back_d = first_rise - 1 - s;
                for u in (width + 1)..total_w {
                    let wx = cx + fx * back_d + rx * u;
                    let wz = cz + fz * back_d + rz * u;
                    clear_head(world, wx, sy, wz);
                    world.set_id(wx, sy, wz, st_ret);
                    if s > 0 {
                        world.set_id(wx, sy - 1, wz, st_ret_inv);
                    }
                }
                // Outer handrail on return side
                let ox = cx + fx * back_d + rx * total_w;
                let oz = cz + fz * back_d + rz * total_w;
                world.set_id(ox, sy, oz, solid_id);
                world.set_id(ox, sy + 1, oz, rail_id);
            }
            // Top exit landing clearance (2 blocks past top stair)
            let top_exit_d = first_rise - 1 - second_rise;
            for step_out in 0..2 {
                for u in (width + 1)..total_w {
                    let wx = cx + fx * (top_exit_d - step_out) + rx * u;
                    let wz = cz + fz * (top_exit_d - step_out) + rz * u;
                    clear_head(world, wx, y_end, wz);
                    if world.get_id(wx, y_end, wz) == 0 {
                        world.set_id(wx, y_end, wz, solid_id);
                    }
                }
            }
        }
        "straight" | "grand" => {
            let total_rise = y_end - y_start;
            let (fx, fz, rx, rz, dir_up, dir_inv) = match facing.as_str() {
                "south" => (0, 1, -1, 0, "south", "north"),
                "east" => (1, 0, 0, 1, "east", "west"),
                "west" => (-1, 0, 0, -1, "west", "east"),
                _ => (0, -1, 1, 0, "north", "south"),
            };
            let st_up = world.palette.get_or_insert(&format!("{}[facing={},half=bottom]", stairs_name, dir_up));
            let st_inv = world.palette.get_or_insert(&format!("{}[facing={},half=top]", stairs_name, dir_inv));
            for s in 0..total_rise {
                let sy = y_start + s + 1;
                for u in 0..width {
                    let wx = cx + fx * s + rx * u;
                    let wz = cz + fz * s + rz * u;
                    clear_head(world, wx, sy, wz);
                    world.set_id(wx, sy, wz, st_up);
                    if s > 0 {
                        world.set_id(wx, sy - 1, wz, st_inv);
                    }
                }
                // Left & right stringers + balustrades
                for side_u in [-1, width] {
                    let sx = cx + fx * s + rx * side_u;
                    let sz = cz + fz * s + rz * side_u;
                    world.set_id(sx, sy, sz, solid_id);
                    world.set_id(sx, sy + 1, sz, rail_id);
                }
            }
            // Clear top entry landing
            for u in 0..width {
                let wx = cx + fx * total_rise + rx * u;
                let wz = cz + fz * total_rise + rz * u;
                clear_head(world, wx, y_end, wz);
                if world.get_id(wx, y_end, wz) == 0 {
                    world.set_id(wx, y_end, wz, solid_id);
                }
            }
        }
        // Default: Headroom-Verified "spiral" Staircase!
        // Uses 12 half-block steps per full 360° revolution (= 6 full blocks rise per full turn!),
        // guaranteeing >= 5 blocks clear vertical distance between overlapping treads (ZERO head-bonks!).
        _ => {
            let total_rise = y_end - y_start;
            let total_half_steps = total_rise * 2;
            let steps_per_turn = 12usize; // 12 half-steps = 6.0 blocks vertical rise per full turn!

            // 1) Carve clean cylindrical stairwell opening through any intermediate floors first!
            for wy in (y_start + 1)..=(y_end + headroom) {
                if wy < world.min_y_limit || wy > world.max_y_limit { continue; }
                for dz in -radius..=radius {
                    for dx in -radius..=radius {
                        let dist = ((dx * dx + dz * dz) as f32).sqrt();
                        if dist <= radius as f32 + 0.25 {
                            world.set_id(cx + dx, wy, cz + dz, 0);
                        }
                    }
                }
            }

            // 2) Central load-bearing newel column
            for wy in y_start..=(y_end + 2).min(world.max_y_limit) {
                if wy >= world.min_y_limit {
                    world.set_id(cx, wy, cz, pillar_id);
                }
            }

            // 3) Smooth 0.5-block-rise radial treads around the central newel!
            // Start cleanly at `step = 1` (+0.5 above y_start floor) up to `total_half_steps` (flush with y_end)!
            let mut step_cells: Vec<(i32, i32, i32, u16)> = Vec::new();
            for step in 1..=total_half_steps {
                let cur_h = y_start as f32 + step as f32 * 0.5;
                let y_blk = cur_h.floor() as i32;
                let is_half = (cur_h - y_blk as f32) >= 0.25;
                let ang0 = ((step - 1) as f32 / steps_per_turn as f32) * TAU;
                let ang1 = (step as f32 / steps_per_turn as f32) * TAU;
                // Sample across the angular wedge & radial tread width `[1..=radius]`
                for sub_a in 0..=4 {
                    let ang = ang0 + (ang1 - ang0) * (sub_a as f32 / 4.0);
                    for sub_r in 1..=(radius * 2) {
                        let rr = 0.85 + (sub_r as f32 / (radius * 2) as f32) * (radius as f32 - 0.85);
                        let dx = (ang.cos() * rr).round() as i32;
                        let dz = (ang.sin() * rr).round() as i32;
                        if dx == 0 && dz == 0 { continue; }
                        // Keep a full solid block at y_start under the bottom entry step so Steve steps smoothly from floor!
                        let blk = if is_half { slab_top_id } else { slab_bot_id };
                        step_cells.push((cx + dx, y_blk, cz + dz, blk));
                    }
                }
            }
            for (wx, wy, wz, blk) in step_cells {
                if wy >= world.min_y_limit && wy <= world.max_y_limit {
                    let cur = world.get_id(wx, wy, wz);
                    if cur == 0 || (cur == slab_bot_id && blk == slab_top_id) {
                        world.set_id(wx, wy, wz, if cur == slab_bot_id && blk == slab_top_id { solid_id } else { blk });
                    }
                    clear_head(world, wx, wy, wz);
                }
            }
            // Re-affirm central column
            for wy in y_start..=(y_end + 1).min(world.max_y_limit) {
                if wy >= world.min_y_limit {
                    world.set_id(cx, wy, cz, pillar_id);
                }
            }
            // Connect top landing cleanly out along the exit angle AND ensure ground approach is clear!
            let exit_ang = (total_half_steps as f32 / steps_per_turn as f32) * TAU;
            let ex = (exit_ang.cos() * (radius as f32 + 1.0)).round() as i32;
            let ez = (exit_ang.sin() * (radius as f32 + 1.0)).round() as i32;
            for ddx in -1..=1 {
                for ddz in -1..=1 {
                    let lx = cx + ex + ddx;
                    let lz = cz + ez + ddz;
                    if (lx - cx).abs() + (lz - cz).abs() > 1 {
                        if world.get_id(lx, y_end, lz) == 0 {
                            world.set_id(lx, y_end, lz, solid_id);
                        }
                        clear_head(world, lx, y_end, lz);
                    }
                }
            }
        }
    }
}

/// Automatically detect the underside of ANY existing pitched/curved/vaulted roof inside `bounds`
/// and fit clean exposed architectural Roof Trusses (king_post | hammerbeam | arched | rafter) + purlins!
pub fn build_roof_truss(world: &mut World, args: &Value) {
    let bounds = parse_bounds_from_args(args);
    let [x0, y0, z0, x1, y1, z1] = bounds;
    let spacing = j_i32(args, "truss_spacing", 4).clamp(2, 12);
    let style = j_str(args, "truss_style", "king_post").to_lowercase();
    let span_axis = j_str(args, "span_axis", "auto").to_lowercase();

    let b_beam = world.palette.get_or_insert(j_str(args, "beam", "stripped_spruce_log"));
    let b_strut = world.palette.get_or_insert(j_str(args, "strut", "spruce_fence"));
    let b_rafter = world.palette.get_or_insert(j_str(args, "rafter", "spruce_planks"));
    let b_bracket_n = world.palette.get_or_insert(j_str(args, "bracket", "spruce_stairs[facing=north,half=top]"));
    let _ = b_bracket_n;
    let stair_stem = derive_subblock_name(j_str(args, "rafter", "spruce_planks"), "stairs")
        .unwrap_or_else(|| "spruce_stairs".to_string());

    let beam_x_id = if world.palette.vis(b_beam).base_name.ends_with("_log") || world.palette.vis(b_beam).base_name.ends_with("_wood") {
        world.palette.get_or_insert(&format!("{}[axis=x]", world.palette.vis(b_beam).base_name))
    } else {
        b_beam
    };
    let beam_z_id = if world.palette.vis(b_beam).base_name.ends_with("_log") || world.palette.vis(b_beam).base_name.ends_with("_wood") {
        world.palette.get_or_insert(&format!("{}[axis=z]", world.palette.vis(b_beam).base_name))
    } else {
        b_beam
    };

    // Scan roof underside height for every `(x, z)` inside `[x0..=x1, z0..=z1]`
    let mut ceil_map: HashMap<(i32, i32), i32> = HashMap::new();
    let mut min_ceil = y1;
    let mut max_ceil = y0;
    for wz in z0..=z1 {
        for wx in x0..=x1 {
            // Scan from top downward to find lowest contiguous roof block above open interior air
            let mut found_roof = false;
            let mut underside_y = None;
            for wy in (y0..=y1).rev() {
                let id = world.get_id(wx, wy, wz);
                if id != 0 && !world.palette.vis(id).is_water {
                    found_roof = true;
                } else if found_roof {
                    underside_y = Some(wy);
                    break;
                }
            }
            if let Some(uy) = underside_y {
                if uy > y0 + 1 {
                    ceil_map.insert((wx, wz), uy);
                    min_ceil = min_ceil.min(uy);
                    max_ceil = max_ceil.max(uy);
                }
            }
        }
    }
    if ceil_map.is_empty() || max_ceil <= min_ceil {
        return;
    }

    // Decide which axis the trusses span across (shorter dimension = truss span, longer = ridge!)
    let w_span = x1 - x0;
    let d_span = z1 - z0;
    let truss_spans_x = match span_axis.as_str() {
        "x" => true,
        "z" => false,
        _ => w_span <= d_span,
    };

    let tie_y = j_i32(args, "tie_y", min_ceil.max(y0 + 3));
    let (along0, along1, across0, across1) = if truss_spans_x {
        (z0 + 1, z1 - 1, x0, x1)
    } else {
        (x0 + 1, x1 - 1, z0, z1)
    };
    let tie_beam_id = if truss_spans_x { beam_x_id } else { beam_z_id };
    let purlin_id = if truss_spans_x { beam_z_id } else { beam_x_id };

    // Place longitudinal ridge purlin cleanly under the highest ceiling line!
    let mut ridge_pts: Vec<(i32, i32, i32)> = Vec::new();
    for a in along0..=along1 {
        let mut best_y = -10000;
        let mut best_c = (across0 + across1) / 2;
        for c in across0..=across1 {
            let (wx, wz) = if truss_spans_x { (c, a) } else { (a, c) };
            if let Some(&uy) = ceil_map.get(&(wx, wz)) {
                if uy > best_y {
                    best_y = uy;
                    best_c = c;
                }
            }
        }
        if best_y > tie_y + 1 {
            let (wx, wz) = if truss_spans_x { (best_c, a) } else { (a, best_c) };
            world.set_id(wx, best_y, wz, purlin_id);
            ridge_pts.push((wx, best_y, wz));
        }
    }

    // Place rhythmic structural trusses along the ridge axis!
    let mut a = along0 + 1;
    while a <= along1 - 1 {
        // Find actual roofed span `[c_min..=c_max]` and apex at this slice `a`
        let mut c_min = i32::MAX;
        let mut c_max = i32::MIN;
        let mut apex_y = tie_y;
        let mut apex_c = (across0 + across1) / 2;
        for c in across0..=across1 {
            let (wx, wz) = if truss_spans_x { (c, a) } else { (a, c) };
            if let Some(&uy) = ceil_map.get(&(wx, wz)) {
                if uy >= tie_y {
                    c_min = c_min.min(c);
                    c_max = c_max.max(c);
                    if uy > apex_y {
                        apex_y = uy;
                        apex_c = c;
                    }
                }
            }
        }
        if c_min < c_max && apex_y >= tie_y + 2 {
            let half_s = ((c_max - c_min) as f32 * 0.5).max(1.0);
            let mid_c = (c_min + c_max) / 2;
            let (dir_neg, dir_pos) = if truss_spans_x { ("west", "east") } else { ("north", "south") };
            let brk_neg = world.palette.get_or_insert(&format!("{}[facing={},half=top]", stair_stem, dir_neg));
            let brk_pos = world.palette.get_or_insert(&format!("{}[facing={},half=top]", stair_stem, dir_pos));

            for c in c_min..=c_max {
                let (wx, wz) = if truss_spans_x { (c, a) } else { (a, c) };
                let Some(&uy) = ceil_map.get(&(wx, wz)) else { continue; };
                // Principal rafter directly under roof slope
                if uy > tie_y {
                    world.set_id(wx, uy, wz, b_rafter);
                }

                let dist_mid = (c - mid_c).abs();
                match style.as_str() {
                    "hammerbeam" => {
                        // Cantilevered lower hammerbeams at edges + raised collar beam near upper third!
                        let collar_y = tie_y + ((apex_y - tie_y) * 2 / 3).max(2);
                        let edge_d = (c - c_min).min(c_max - c);
                        if edge_d <= (half_s * 0.35).ceil() as i32 && uy > tie_y {
                            world.set_id(wx, tie_y, wz, tie_beam_id);
                            if edge_d == (half_s * 0.35).ceil() as i32 && uy > tie_y + 1 {
                                // Vertical hammer post rising to rafter!
                                for wy in (tie_y + 1)..uy {
                                    world.set_id(wx, wy, wz, b_beam);
                                }
                            }
                            if edge_d <= 1 && tie_y - 1 > y0 {
                                world.set_id(wx, tie_y - 1, wz, if c < mid_c { brk_neg } else { brk_pos });
                            }
                        }
                        if uy >= collar_y {
                            world.set_id(wx, collar_y, wz, tie_beam_id);
                        }
                    }
                    "arched" => {
                        // Graceful arched tie-beam bowing upward toward center for tall vaulted halls!
                        let s = (dist_mid as f32 / half_s).clamp(0.0, 1.0);
                        let arch_y = tie_y + ((1.0 - s * s) * ((apex_y - tie_y) as f32 * 0.45)).round() as i32;
                        if arch_y <= uy {
                            world.set_id(wx, arch_y, wz, tie_beam_id);
                        }
                        if dist_mid == 0 {
                            for wy in (arch_y + 1)..uy {
                                world.set_id(wx, wy, wz, b_beam);
                            }
                        }
                    }
                    "rafter" => {
                        // Clean exposed rafters + high collar beam only (keeps maximum vault height!)
                        let collar_y = tie_y + ((apex_y - tie_y) / 2).max(1);
                        if uy >= collar_y && (dist_mid as f32) <= half_s * 0.55 {
                            world.set_id(wx, collar_y, wz, tie_beam_id);
                        }
                    }
                    // Default: "king_post" (horizontal tie-beam + central vertical king-post + diagonal struts!)
                    _ => {
                        world.set_id(wx, tie_y, wz, tie_beam_id);
                        // Edge corbel brackets beneath tie-beam
                        if (c == c_min || c == c_max) && tie_y - 1 > y0 {
                            world.set_id(wx, tie_y - 1, wz, if c == c_min { brk_neg } else { brk_pos });
                        }
                        // Central vertical king-post
                        if c == apex_c {
                            for wy in (tie_y + 1)..uy {
                                world.set_id(wx, wy, wz, b_beam);
                            }
                        } else if dist_mid >= 1 && dist_mid <= ((apex_y - tie_y) / 2).max(2) {
                            // 45° diagonal struts bracing the rafters from king-post base!
                            let strut_y = tie_y + dist_mid;
                            if strut_y < uy && strut_y > tie_y {
                                world.set_id(wx, strut_y, wz, b_strut);
                            }
                        }
                    }
                }
            }
        }
        a += spacing;
    }
    let _ = ridge_pts;
}

fn parse_bounds_from_args(args: &Value) -> [i32; 6] {
    if let Some(arr) = args.get("bounds").and_then(|v| v.as_array()) {
        if arr.len() >= 6 {
            let x0 = arr[0].as_i64().unwrap_or(0) as i32;
            let y0 = arr[1].as_i64().unwrap_or(64) as i32;
            let z0 = arr[2].as_i64().unwrap_or(0) as i32;
            let x1 = arr[3].as_i64().unwrap_or(x0 as i64 + 14) as i32;
            let y1 = arr[4].as_i64().unwrap_or(y0 as i64 + 12) as i32;
            let z1 = arr[5].as_i64().unwrap_or(z0 as i64 + 14) as i32;
            return [x0.min(x1), y0.min(y1), z0.min(z1), x0.max(x1), y0.max(y1), z0.max(z1)];
        }
    }
    let cx = j_i32(args, "cx", 0);
    let cz = j_i32(args, "cz", 0);
    let y0 = j_i32(args, "y", 64);
    let w = j_i32(args, "w", 16).max(4);
    let h = j_i32(args, "h", 14).max(4);
    let d = j_i32(args, "d", 14).max(4);
    [cx - w / 2, y0, cz - d / 2, cx + (w - 1) / 2, y0 + h, cz + (d - 1) / 2]
}

/// General-purpose Interior Structural Engine:
/// Automatically fits enclosure-respecting floor slabs, rhythmic load-bearing columns,
/// a headroom-verified spiral/switchback/straight staircase, and exposed roof trusses
/// inside ANY enclosed architectural shell!
pub fn build_interior_structure(world: &mut World, args: &Value) {
    let [x0, y0, z0, x1, y1, z1] = parse_bounds_from_args(args);
    let floor_h = j_i32(args, "floor_height", 5).clamp(4, 12);
    let bay_size = j_i32(args, "bay_size", 5).clamp(3, 12);
    let add_floors = j_bool(args, "floors", true);
    let add_columns = j_bool(args, "columns", true);
    let add_stairs = j_bool(args, "stairs", true);
    let add_trusses = j_bool(args, "trusses", true);
    let stair_type = j_str(args, "stair_type", "spiral").to_lowercase();

    let b_floor = world.palette.get_or_insert(j_str(args, "floor", "spruce_planks"));
    let b_beam = world.palette.get_or_insert(j_str(args, "beam", "stripped_spruce_log"));
    let b_col = world.palette.get_or_insert(j_str(args, "column", "stone_brick_wall"));
    let b_col_base = world.palette.get_or_insert(j_str(args, "column_base", "chiseled_stone_bricks"));
    let b_light = world.palette.get_or_insert(j_str(args, "light", "lantern[hanging=true]"));

    // Detect true enclosed interior XZ footprint at ground story!
    let footprint = detect_interior_footprint(world, x0, z0, x1, z1, y0 + 1, (y0 + floor_h - 1).min(y1));
    if footprint.is_empty() {
        return;
    }

    let mut min_ix = i32::MAX;
    let mut max_ix = i32::MIN;
    let mut min_iz = i32::MAX;
    let mut max_iz = i32::MIN;
    for &(wx, wz) in &footprint {
        min_ix = min_ix.min(wx);
        max_ix = max_ix.max(wx);
        min_iz = min_iz.min(wz);
        max_iz = max_iz.max(wz);
    }

    // Detect lowest roof underside over interior to know where upper stories stop & attic trusses begin!
    let mut attic_y = y1;
    let mut ceiling_samples = Vec::new();
    for &(wx, wz) in &footprint {
        let mut hit_roof = false;
        for wy in (y0 + 3..=y1).rev() {
            let id = world.get_id(wx, wy, wz);
            if id != 0 && !world.palette.vis(id).is_water {
                hit_roof = true;
            } else if hit_roof {
                ceiling_samples.push(wy);
                break;
            }
        }
    }
    if !ceiling_samples.is_empty() {
        ceiling_samples.sort_unstable();
        // Use 25th percentile ceiling height so pitched eaves naturally define the attic line!
        attic_y = ceiling_samples[ceiling_samples.len() / 4].max(y0 + floor_h);
    }

    // Compute story elevations strictly below attic line (each story gets `floor_h - 1 >= 3` blocks headroom!)
    let mut story_ys: Vec<i32> = vec![y0];
    let mut next_y = y0 + floor_h;
    while next_y + 3 <= attic_y {
        story_ys.push(next_y);
        next_y += floor_h;
    }

    // Choose optimal staircase anchor tucked off-center (leaving central nave/hall sightline open!)
    let span_x = max_ix - min_ix + 1;
    let span_z = max_iz - min_iz + 1;
    let stair_r = if span_x.min(span_z) >= 9 { 3 } else { 2 };
    let stair_cx = j_i32(args, "stair_cx", (min_ix + stair_r + 1).min((min_ix + max_ix) / 2));
    let stair_cz = j_i32(args, "stair_cz", (min_iz + stair_r + 1).min((min_iz + max_iz) / 2));

    // 1) Place interior floor slabs (skipping existing walls automatically because `footprint` is strictly interior!)
    if add_floors {
        for (si, &fy) in story_ys.iter().enumerate() {
            if fy < world.min_y_limit || fy > world.max_y_limit { continue; }
            let layer_fp = if si == 0 {
                footprint.clone()
            } else {
                let fp_s = detect_interior_footprint(world, x0, z0, x1, z1, fy + 1, (fy + floor_h - 1).min(y1));
                if fp_s.len() >= 9 { fp_s } else { footprint.clone() }
            };
            for &(wx, wz) in &layer_fp {
                let is_perimeter_beam = !layer_fp.contains(&(wx + 1, wz))
                    || !layer_fp.contains(&(wx - 1, wz))
                    || !layer_fp.contains(&(wx, wz + 1))
                    || !layer_fp.contains(&(wx, wz - 1));
                if si == 0 {
                    // Ground floor: only fill where empty or dirt/grass so existing crafted floors stay safe
                    let cur = world.get_id(wx, fy, wz);
                    if cur == 0 || matches!(world.palette.vis(cur).base_name.as_str(), "grass_block" | "dirt") {
                        world.set_id(wx, fy, wz, if is_perimeter_beam { b_beam } else { b_floor });
                    }
                } else {
                    world.set_id(wx, fy, wz, if is_perimeter_beam { b_beam } else { b_floor });
                }
            }
        }
    }

    // 2) Place rhythmic structural column grid with bases, shafts, capitals & warm bay lanterns!
    if add_columns && span_x >= 6 && span_z >= 6 {
        let mut xs = Vec::new();
        let mut zs = Vec::new();
        // Symmetric bay placement inset by 2..3 blocks from interior walls
        let x_inset = 2.min(span_x / 4);
        let z_inset = 2.min(span_z / 4);
        let mut x = min_ix + x_inset;
        while x <= max_ix - x_inset {
            xs.push(x);
            x += bay_size;
        }
        let mut z = min_iz + z_inset;
        while z <= max_iz - z_inset {
            zs.push(z);
            z += bay_size;
        }
        let top_col_y = *story_ys.last().unwrap_or(&y0) + floor_h - 1;
        for &cx_c in &xs {
            for &cz_c in &zs {
                if !footprint.contains(&(cx_c, cz_c)) { continue; }
                // Don't block staircase footprint!
                if add_stairs && story_ys.len() > 1 {
                    let dist_st = ((cx_c - stair_cx).abs()).max((cz_c - stair_cz).abs());
                    if dist_st <= stair_r + 1 { continue; }
                }
                for (si, &fy) in story_ys.iter().enumerate() {
                    let ceil_y = if si + 1 < story_ys.len() { story_ys[si + 1] } else { attic_y.min(top_col_y) };
                    if ceil_y <= fy + 2 { continue; }
                    for wy in (fy + 1)..ceil_y {
                        if wy < world.min_y_limit || wy > world.max_y_limit { continue; }
                        let blk = if wy == fy + 1 || wy == ceil_y - 1 { b_col_base } else { b_col };
                        world.set_id(cx_c, wy, cz_c, blk);
                    }
                }
            }
        }
        // Hang warm lanterns at midpoints between column bays under upper floor ceilings!
        for pair_x in xs.windows(2) {
            for pair_z in zs.windows(2) {
                let lx = (pair_x[0] + pair_x[1]) / 2;
                let lz = (pair_z[0] + pair_z[1]) / 2;
                if !footprint.contains(&(lx, lz)) { continue; }
                for &fy in story_ys.iter().skip(1) {
                    if world.get_id(lx, fy - 1, lz) == 0 && world.get_id(lx, fy, lz) != 0 {
                        world.set_id(lx, fy - 1, lz, b_light);
                    }
                }
            }
        }
    }

    // 3) Connect multi-story floors with a headroom-verified Staircase!
    if add_stairs && story_ys.len() >= 2 {
        let top_floor_y = *story_ys.last().unwrap();
        let st_args = json!({
            "cx": stair_cx,
            "cz": stair_cz,
            "y_start": y0,
            "y_end": top_floor_y,
            "stair_type": stair_type,
            "radius": stair_r,
            "width": j_i32(args, "stair_width", 2),
            "headroom": 3,
            "step_block": j_str(args, "floor", "spruce_planks"),
            "pillar": j_str(args, "beam", "stripped_spruce_log"),
            "railing": j_str(args, "railing", "spruce_fence"),
            "facing": j_str(args, "stair_facing", "north")
        });
        build_interior_staircase(world, &st_args);
    }

    // 4) Fit exposed roof trusses cleanly beneath the top roof shell!
    if add_trusses && y1 > attic_y + 1 {
        let tr_args = json!({
            "bounds": [x0, attic_y.saturating_sub(2).max(y0), z0, x1, y1, z1],
            "tie_y": attic_y,
            "truss_spacing": j_i32(args, "truss_spacing", 4),
            "truss_style": j_str(args, "truss_style", "king_post"),
            "beam": j_str(args, "beam", "stripped_spruce_log"),
            "rafter": j_str(args, "floor", "spruce_planks"),
            "strut": j_str(args, "railing", "spruce_fence")
        });
        build_roof_truss(world, &tr_args);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interior::analyze_interior;
    use std::path::Path;

    #[test]
    fn test_parametric_roof_curved_hip_and_polygon_subblocks() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        w.begin_tx("test_roof", false);
        // 1) Concave hip-and-gable roof with upturned corners & automatic sub-blocks
        build_parametric_roof(
            &mut w,
            &json!({
                "cx": 0, "y": 72, "cz": 0,
                "w": 18, "d": 14, "h": 9,
                "footprint": "rect",
                "roof_type": "hip_and_gable",
                "profile": "concave",
                "curvature": 0.75,
                "corner_lift": 2.4,
                "roof": "deepslate_tiles",
                "trim": "polished_deepslate",
                "ridge": "gold_block"
            }),
        );
        // 2) Octagonal dome/ogee pavilion roof
        build_parametric_roof(
            &mut w,
            &json!({
                "cx": 30, "y": 72, "cz": 0,
                "w": 16, "d": 16, "h": 11,
                "footprint": "polygon",
                "sides": 8,
                "profile": "ogee",
                "curvature": 0.6,
                "corner_lift": 1.6,
                "roof": "oxidized_cut_copper",
                "trim": "polished_deepslate"
            }),
        );
        w.commit_tx();

        // Verify both roofs generated blocks, sub-blocks (stairs/slabs), AND stayed hollow underneath!
        let mut total = 0usize;
        let mut subblocks = 0usize;
        for y in 70..90 {
            for z in -12..=12 {
                for x in -12..=42 {
                    let id = w.get_id(x, y, z);
                    if id != 0 {
                        total += 1;
                        let bn = &w.palette.vis(id).base_name;
                        if bn.ends_with("_stairs") || bn.ends_with("_slab") {
                            subblocks += 1;
                        }
                    }
                }
            }
        }
        assert!(total > 600, "Expected rich roof shell blocks, got {}", total);
        assert!(subblocks > 80, "Expected slope-matched stairs/slabs anti-aliasing, got {}", subblocks);
        // Hollow interior right under center of roof 1
        assert_eq!(w.get_id(0, 73, 0), 0, "Roof interior should stay hollow!");
    }

    #[test]
    fn test_parametric_ribbed_vault_and_rose_tracery() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        w.begin_tx("test_vault", false);
        build_parametric_vault(
            &mut w,
            &json!({
                "cx": 0, "y": 64, "cz": 0,
                "vault_type": "ribbed",
                "arch_profile": "pointed",
                "w": 14, "d": 14, "h": 9, "spring_h": 4,
                "web": "calcite", "rib": "deepslate_bricks", "trim": "chiseled_deepslate"
            }),
        );
        build_parametric_vault(
            &mut w,
            &json!({
                "cx": 24, "y": 64, "cz": 0,
                "vault_type": "rose_tracery",
                "radius": 6.5, "spokes": 12, "rings": 2,
                "rib": "deepslate_bricks", "trim": "stone_bricks", "glass": "cyan_stained_glass"
            }),
        );
        w.commit_tx();

        // Vault center underneath springing must be cleanly open air!
        assert_eq!(w.get_id(0, 66, 0), 0, "Vault underside must be hollow air");
        // Vault crown near y=64+4+9=77 must be solid stone/trim!
        let crown_solid = (76..=79).any(|y| w.get_id(0, y, 0) != 0);
        assert!(crown_solid, "Ribbed vault crown should close overhead");
        // Rose tracery center hub + glass should be placed
        assert_ne!(w.get_id(24, 71, 0), 0, "Rose tracery hub should exist");
    }

    #[test]
    fn test_interior_structural_solver_walkable_spiral_and_trusses() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        w.begin_tx("test_shell_and_interior", false);

        // Construct a hollow 17x17 shell with a 3-block-tall open doorway + pitched gable roof!
        let stone = w.palette.get_or_insert("stone_bricks");
        for y in 64i32..=75 {
            for z in -8i32..=8 {
                for x in -8i32..=8 {
                    let on_wall = x.abs() == 8 || z.abs() == 8;
                    if y == 64 || on_wall {
                        w.set_id(x, y, z, stone);
                    }
                }
            }
        }
        // Carve 3-wide, 3-tall front entrance on z=8 AND lay exterior entry threshold pad at z=9..10!
        for x in -1..=1 {
            for y in 65..=67 {
                w.set_id(x, y, 8, 0);
            }
            w.set_id(x, 64, 9, stone);
            w.set_id(x, 64, 10, stone);
        }
        // Cap with parametric gable roof (y=75..83)
        build_parametric_roof(
            &mut w,
            &json!({
                "cx": 0, "y": 75, "cz": 0,
                "w": 17, "d": 17, "h": 8,
                "roof_type": "gable", "profile": "linear",
                "roof": "deepslate_tiles", "trim": "polished_deepslate"
            }),
        );

        // Now run the General Interior Structural Solver!
        build_interior_structure(
            &mut w,
            &json!({
                "bounds": [-8, 64, -8, 8, 84, 8],
                "floor_height": 5,
                "bay_size": 5,
                "stair_type": "spiral",
                "truss_style": "king_post",
                "floor": "spruce_planks",
                "beam": "stripped_spruce_log",
                "column": "stone_brick_wall"
            }),
        );
        w.commit_tx();

        // Verify upper story floor slab at y=69 exists INSIDE walls (and NOT outside at x=10!)
        assert_ne!(w.get_id(4, 69, 4), 0, "Upper interior floor slab at y=69 should be generated!");
        assert_eq!(w.get_id(10, 69, 0), 0, "Interior floor slab must NEVER poke outside shell walls!");

        // Verify exposed roof trusses generated inside attic (y=75..81)
        let mut truss_blocks = 0usize;
        for y in 75..82 {
            for z in -6..=6 {
                for x in -6..=6 {
                    let bn = &w.palette.vis(w.get_id(x, y, z)).base_name;
                    if bn.contains("spruce") {
                        truss_blocks += 1;
                    }
                }
            }
        }
        assert!(truss_blocks >= 15, "Expected exposed roof trusses inside attic, got {}", truss_blocks);

        // Verify real Minecraft 0.6x1.8 player walkability audit reaches BOTH ground & upper stories via the spiral staircase!
        let report = analyze_interior(&w, [-9, 64, -9, 9, 84, 10], Some([0, 65, 9]), 12).unwrap();
        assert!(!report.rooms.is_empty(), "Interior audit should discover rooms");
        let reachable = report.rooms.iter().filter(|r| r.reachable_by_player).count();
        assert!(
            reachable >= 2,
            "Player (0.6x1.8) should walk from exterior up spiral staircase to upper floor! rooms={:?}",
            report.rooms.iter().map(|r| (r.floor_y, r.reachable_by_player, r.min_headroom)).collect::<Vec<_>>()
        );
    }

    #[test]
    fn test_oblique_watertight_and_vanilla_renderer() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        // 1) Build a 30-degree watertight pitched hall via upgraded op_build_rotated
        crate::ops_geom::op_build_rotated(
            &mut w,
            &json!({
                "kind": "pitched_hall",
                "cx": 0, "y": 64, "cz": 0,
                "yaw": 30.0, "w": 14, "h": 8, "d": 12,
                "roof_h": 6, "watertight": true, "anti_alias": true,
                "wall": "calcite", "trim": "deepslate_bricks", "roof": "deepslate_tiles"
            }),
        )
        .unwrap();
        // Verify interior center (0, 67, 0) is cleanly hollow AND enclosed on all horizontal rays!
        assert_eq!(w.get_id(0, 67, 0), 0, "Oblique pitched_hall interior should be hollow");
        // Verify 3D flood-fill from interior (0, 67, 0) CANNOT leak out through diagonal wall pinholes!
        let mut vis: HashSet<(i32, i32, i32)> = HashSet::new();
        let mut q: VecDeque<(i32, i32, i32)> = VecDeque::new();
        vis.insert((0, 67, 0));
        q.push_back((0, 67, 0));
        let mut escaped = false;
        while let Some((x, y, z)) = q.pop_front() {
            if x.abs() > 12 || z.abs() > 12 || y > 82 || y < 62 {
                escaped = true;
                break;
            }
            for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
                let np = (x + dx, y + dy, z + dz);
                if w.get_id(np.0, np.1, np.2) == 0 && vis.insert(np) {
                    q.push_back(np);
                }
            }
        }
        assert!(!escaped, "30-degree watertight pitched_hall must have ZERO diagonal wall/roof leaks!");

        // 2) Render using Authentic Minecraft Vanilla Shader mode (GPU or CPU fallback) and check non-empty PNG!
        let vcfg = crate::gpu::RenderSettings::vanilla();
        let png = crate::raycast::render_camera_png_ex(
            &w,
            [22.0, 82.0, 22.0],
            [0.0, 70.0, 0.0],
            50.0,
            320,
            200,
            180.0,
            "day",
            None,
            &vcfg,
            None,
        );
        assert!(png.len() > 2000 && &png[0..4] == b"\x89PNG", "Vanilla renderer should output valid PNG");
    }
}
