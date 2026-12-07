use super::{ArchPalette, j_f32, j_i32, j_str, put, slab_for, stair_for};
use crate::world::World;
use serde_json::{Value, json};

// ============================================================================
// Pillar 2B: Multi-Wing Intersecting Curved Roof Solver (Exact Valley Gutters!)
// ============================================================================

#[derive(Clone)]
struct RoofWing {
    x0: i32,
    z0: i32,
    x1: i32,
    z1: i32,
    eave_y: i32,
    ridge_axis: String, // "x" | "z" | "hip"
    pitch_deg: f32,
    profile: String, // "straight" | "concave_eave" | "convex_dome" | "ogee" | "gambrel" | "mansard"
    overhang: i32,
    corner_lift: f32,
    dormer_every: i32,
}

impl RoofWing {
    fn from_value(v: &Value, def_eave_y: i32, def_profile: &str, def_pitch: f32) -> Option<Self> {
        let (x0, z0, x1, z1) = if let (Some(a0), Some(b0), Some(a1), Some(b1)) = (
            v.get("x0").and_then(|x| x.as_i64()),
            v.get("z0").and_then(|x| x.as_i64()),
            v.get("x1").and_then(|x| x.as_i64()),
            v.get("z1").and_then(|x| x.as_i64()),
        ) {
            (
                a0.min(a1) as i32,
                b0.min(b1) as i32,
                a0.max(a1) as i32,
                b0.max(b1) as i32,
            )
        } else {
            let cx = j_i32(v, "cx", 0);
            let cz = j_i32(v, "cz", 0);
            let w = j_i32(v, "w", j_i32(v, "width", 18)).max(4);
            let d = j_i32(v, "d", j_i32(v, "depth", 14)).max(4);
            (
                cx - w / 2,
                cz - d / 2,
                cx - w / 2 + w - 1,
                cz - d / 2 + d - 1,
            )
        };
        let w = (x1 - x0 + 1).max(3);
        let d = (z1 - z0 + 1).max(3);
        let raw_axis = j_str(v, "ridge_axis", "auto").to_lowercase();
        let ridge_axis = if raw_axis == "auto" {
            if w >= d {
                "x".to_string()
            } else {
                "z".to_string()
            }
        } else {
            raw_axis
        };
        let profile = j_str(v, "profile", j_str(v, "roof_profile", def_profile)).to_lowercase();
        let pitch_deg =
            j_f32(v, "pitch_deg", j_f32(v, "roof_pitch_deg", def_pitch)).clamp(12.0, 68.0);
        let overhang = j_i32(v, "overhang", j_i32(v, "eave_depth", 2)).clamp(0, 6);
        let corner_lift = j_f32(
            v,
            "corner_lift",
            if profile == "concave_eave" { 2.5 } else { 0.0 },
        )
        .clamp(0.0, 6.0);
        let dormer_every = j_i32(v, "dormer_every", 0).clamp(0, 32);
        Some(Self {
            x0,
            z0,
            x1,
            z1,
            eave_y: j_i32(v, "eave_y", def_eave_y),
            ridge_axis,
            pitch_deg,
            profile,
            overhang,
            corner_lift,
            dormer_every,
        })
    }

    /// Evaluate exact continuous roof surface height at (x, z), or None if outside this wing's padded envelope.
    fn eval_height(&self, x: i32, z: i32) -> Option<(f32, bool)> {
        let ov = self.overhang;
        if x < self.x0 - ov || x > self.x1 + ov || z < self.z0 - ov || z > self.z1 + ov {
            return None;
        }
        let cx = (self.x0 + self.x1) as f32 * 0.5;
        let cz = (self.z0 + self.z1) as f32 * 0.5;
        let hx = ((self.x1 - self.x0) as f32 * 0.5 + ov as f32).max(1.0);
        let hz = ((self.z1 - self.z0) as f32 * 0.5 + ov as f32).max(1.0);
        let dx = (x as f32 - cx).abs();
        let dz = (z as f32 - cz).abs();

        // Normalized slope coordinate s in [0 = ridge, 1 = eave]
        let (s, span_half, is_ridge) = match self.ridge_axis.as_str() {
            "x" => {
                let s = (dz / hz).clamp(0.0, 1.0);
                (s, hz, dz <= 0.65)
            }
            "z" => {
                let s = (dx / hx).clamp(0.0, 1.0);
                (s, hx, dx <= 0.65)
            }
            _ => {
                // "hip": pyramid/hip ridge along longer axis!
                let (long_d, long_h, short_d, short_h) = if hx >= hz {
                    (dx, hx, dz, hz)
                } else {
                    (dz, hz, dx, hx)
                };
                let ridge_half = (long_h - short_h).max(0.0);
                let dist_to_ridge = (long_d - ridge_half).max(0.0).max(short_d);
                let s = (dist_to_ridge / short_h).clamp(0.0, 1.0);
                (s, short_h, dist_to_ridge <= 0.65)
            }
        };

        let tan_p = self.pitch_deg.to_radians().tan();
        let peak_h = (span_half * tan_p).clamp(2.5, 42.0);
        let u = 1.0 - s; // 0 at eave, 1 at ridge

        let base_h = match self.profile.as_str() {
            "concave_eave" | "concave" | "pagoda" | "east_asian" => peak_h * u.powf(1.55),
            "convex_dome" | "convex" | "barrel" => peak_h * (1.0 - s * s).max(0.0).sqrt(),
            "ogee" | "onion" => {
                // Classic S-curve: steep concave near eave, convex inflection, pointed peak
                let smooth = u * u * (3.0 - 2.0 * u);
                peak_h * (0.65 * smooth + 0.35 * u.powf(1.8))
            }
            "gambrel" => {
                if s > 0.48 {
                    peak_h * 0.68 * ((1.0 - s) / 0.52)
                } else {
                    peak_h * (0.68 + 0.32 * ((0.48 - s) / 0.48))
                }
            }
            "mansard" => {
                if s > 0.25 {
                    peak_h * (0.88 + 0.12 * ((1.0 - s) / 0.75))
                } else {
                    peak_h * 0.88 * (s / 0.25).powf(0.45) // steep lower skirt!
                }
            }
            // "straight" default
            _ => peak_h * u,
        };

        // Authentic Mansard fix: s near 1.0 is eave (low), s near 0 is ridge (high)
        let prof_h = if self.profile == "mansard" {
            if s > 0.72 {
                // Steep lower skirt (s from 1.0 -> 0.72 rises 0 -> 0.84*peak)
                peak_h * 0.84 * ((1.0 - s) / 0.28).clamp(0.0, 1.0)
            } else {
                // Shallow upper crown (s from 0.72 -> 0.0 rises 0.84 -> 1.0)
                peak_h * (0.84 + 0.16 * ((0.72 - s) / 0.72).clamp(0.0, 1.0))
            }
        } else {
            base_h
        };

        // Optional East Asian upturned corner lift near both corners (dx/hx and dz/hz both near 1)
        let lift = if self.corner_lift > 0.01 {
            let cx_n = (dx / hx).clamp(0.0, 1.0);
            let cz_n = (dz / hz).clamp(0.0, 1.0);
            self.corner_lift * (cx_n * cz_n).powf(3.2)
        } else {
            0.0
        };

        Some((self.eave_y as f32 + prof_h + lift, is_ridge))
    }

    fn contains_wall_footprint(&self, x: i32, z: i32) -> bool {
        x >= self.x0 && x <= self.x1 && z >= self.z0 && z <= self.z1
    }
}

/// Exact Upper-Envelope Multi-Wing Intersecting Curved Roof Solver!
/// Eliminates interior roof slab collisions at L / T / U / Cross wing junctions automatically.
pub fn build_multi_wing_roof(world: &mut World, args: &Value) -> Value {
    let style = j_str(args, "style", "gothic");
    let mut pal = ArchPalette::for_style(style);
    pal.apply_overrides(args);

    let def_eave_y = j_i32(args, "eave_y", j_i32(args, "y", 76));
    let def_profile = j_str(
        args,
        "profile",
        match style {
            "chinese" | "tang_song" | "japanese" => "concave_eave",
            "steampunk" | "victorian" => "mansard",
            "desert" | "fantasy" => "ogee",
            "modern" => "convex_dome",
            _ => "straight",
        },
    );
    let def_pitch = j_f32(args, "pitch_deg", 38.0);

    let mut wings: Vec<RoofWing> = Vec::new();
    if let Some(arr) = args.get("wings").and_then(|v| v.as_array()) {
        for wv in arr {
            if let Some(rw) = RoofWing::from_value(wv, def_eave_y, def_profile, def_pitch) {
                wings.push(rw);
            }
        }
    } else if let Some(rw) = RoofWing::from_value(args, def_eave_y, def_profile, def_pitch) {
        wings.push(rw);
    }

    if wings.is_empty() {
        return json!({ "ok": false, "reason": "no_roof_wings_provided" });
    }

    let (mut min_x, mut min_z) = (i32::MAX, i32::MAX);
    let (mut max_x, mut max_z) = (i32::MIN, i32::MIN);
    for rw in &wings {
        min_x = min_x.min(rw.x0 - rw.overhang);
        max_x = max_x.max(rw.x1 + rw.overhang);
        min_z = min_z.min(rw.z0 - rw.overhang);
        max_z = max_z.max(rw.z1 + rw.overhang);
    }
    let gw = (max_x - min_x + 1) as usize;
    let gd = (max_z - min_z + 1) as usize;
    if gw * gd > 360_000 {
        return json!({ "ok": false, "reason": "roof_union_too_large" });
    }

    // 1. Evaluate upper envelope max_i(roof_y_i(x, z)) & track winning wing index (detects valleys!)
    let mut env_h = vec![f32::NEG_INFINITY; gw * gd];
    let mut env_wing = vec![usize::MAX; gw * gd];
    let mut env_ridge = vec![false; gw * gd];

    for gz in 0..gd {
        let wz = min_z + gz as i32;
        for gx in 0..gw {
            let wx = min_x + gx as i32;
            let mut best_h = f32::NEG_INFINITY;
            let mut best_i = usize::MAX;
            let mut best_r = false;
            for (wi, rw) in wings.iter().enumerate() {
                if let Some((h, is_r)) = rw.eval_height(wx, wz)
                    && h > best_h
                {
                    best_h = h;
                    best_i = wi;
                    best_r = is_r;
                }
            }
            let idx = gz * gw + gx;
            env_h[idx] = best_h;
            env_wing[idx] = best_i;
            env_ridge[idx] = best_r;
        }
    }

    // 2. Rasterize roof shell with slope-matched stairs/slabs, soffit backing, and valley gutters!
    let mut placed_blocks = 0usize;
    let mut valley_cells = 0usize;
    let mut peak_y = i32::MIN;

    for gz in 0..gd {
        let wz = min_z + gz as i32;
        for gx in 0..gw {
            let wx = min_x + gx as i32;
            let idx = gz * gw + gx;
            let h = env_h[idx];
            if !h.is_finite() {
                continue;
            }
            let yi = h.floor() as i32;
            let frac = h - yi as f32;
            peak_y = peak_y.max(yi);
            let wi = env_wing[idx];

            // Neighbor heights for slope direction & valley detection
            let hl = if gx > 0 && env_h[idx - 1].is_finite() {
                env_h[idx - 1]
            } else {
                h
            };
            let hr = if gx + 1 < gw && env_h[idx + 1].is_finite() {
                env_h[idx + 1]
            } else {
                h
            };
            let hu = if gz > 0 && env_h[idx - gw].is_finite() {
                env_h[idx - gw]
            } else {
                h
            };
            let hd = if gz + 1 < gd && env_h[idx + gw].is_finite() {
                env_h[idx + gw]
            } else {
                h
            };

            let is_valley = (gx > 0 && env_wing[idx - 1] != usize::MAX && env_wing[idx - 1] != wi)
                || (gx + 1 < gw && env_wing[idx + 1] != usize::MAX && env_wing[idx + 1] != wi)
                || (gz > 0 && env_wing[idx - gw] != usize::MAX && env_wing[idx - gw] != wi)
                || (gz + 1 < gd && env_wing[idx + gw] != usize::MAX && env_wing[idx + gw] != wi);
            if is_valley {
                valley_cells += 1;
            }

            let is_outer_edge = (gx == 0 || !env_h[idx - 1].is_finite())
                || (gx + 1 == gw || !env_h[idx + 1].is_finite())
                || (gz == 0 || !env_h[idx - gw].is_finite())
                || (gz + 1 == gd || !env_h[idx + gw].is_finite());

            // Solid soffit under-block to seal diagonal gaps on steep slopes
            let min_n = hl.min(hr).min(hu).min(hd).floor() as i32;
            for sy in min_n.max(wings[wi].eave_y - 1)..yi {
                put(
                    world,
                    wx,
                    sy,
                    wz,
                    if is_outer_edge {
                        &pal.trim
                    } else {
                        &pal.soffit
                    },
                );
                placed_blocks += 1;
            }

            // Pick top surface block: ridge crest, valley trim, stair, slab, or full block
            let mut placed_partial = false;
            if env_ridge[idx] {
                put(world, wx, yi, wz, &pal.ridge);
                if frac > 0.35 {
                    put(world, wx, yi + 1, wz, &slab_for(&pal.ridge, "bottom"));
                }
            } else if is_valley {
                put(world, wx, yi, wz, &pal.trim);
            } else {
                let gx_slope = hr - hl;
                let gz_slope = hd - hu;
                let max_slope = gx_slope.abs().max(gz_slope.abs());
                let mat_base = if is_outer_edge { &pal.ridge } else { &pal.roof };
                if max_slope >= 0.45 && frac < 0.78 {
                    let facing = if gx_slope.abs() >= gz_slope.abs() {
                        if gx_slope > 0.0 { "east" } else { "west" }
                    } else if gz_slope > 0.0 {
                        "south"
                    } else {
                        "north"
                    };
                    put(world, wx, yi, wz, &stair_for(mat_base, facing, "bottom"));
                    placed_partial = true;
                } else if frac < 0.48 {
                    put(world, wx, yi, wz, &slab_for(mat_base, "bottom"));
                    placed_partial = true;
                } else {
                    put(world, wx, yi, wz, mat_base);
                }
            }
            // Guarantee solid watertight backing directly below any stair/slab over an interior wing footprint
            if placed_partial
                && !is_outer_edge
                && wings[wi].contains_wall_footprint(wx, wz)
                && world.get_id(wx, yi - 1, wz) == 0
            {
                put(world, wx, yi - 1, wz, &pal.soffit);
                placed_blocks += 1;
            }
            placed_blocks += 1;
        }
    }

    // 3. Close EXPOSED outer gable end-walls AND side eave-to-roof junctions neatly
    // (including stepped upper gables & lower wing side walls passing underneath a taller perpendicular wing's eave!)
    for (wi, rw) in wings.iter().enumerate() {
        let close_eave_wall_pt = |world: &mut World, wx: i32, wz: i32, eave_y: i32| {
            let mut start_y = eave_y;
            for (oj, other) in wings.iter().enumerate() {
                if oj != wi && other.contains_wall_footprint(wx, wz) {
                    if let Some((oh, _)) = other.eval_height(wx, wz) {
                        start_y = start_y.max(oh.floor() as i32);
                    } else {
                        return;
                    }
                }
            }
            let gx = (wx - min_x) as usize;
            let gz = (wz - min_z) as usize;
            let h = env_h[gz * gw + gx];
            if !h.is_finite() {
                return;
            }
            let top_y = h.floor() as i32 - 1;
            if start_y > top_y {
                return;
            }
            for y in start_y..=top_y {
                if world.get_id(wx, y, wz) == 0 {
                    put(
                        world,
                        wx,
                        y,
                        wz,
                        if y == eave_y { &pal.cornice } else { &pal.wall },
                    );
                }
            }
        };

        if rw.ridge_axis == "hip" {
            for x in rw.x0..=rw.x1 {
                close_eave_wall_pt(world, x, rw.z0, rw.eave_y);
                close_eave_wall_pt(world, x, rw.z1, rw.eave_y);
            }
            for z in rw.z0..=rw.z1 {
                close_eave_wall_pt(world, rw.x0, z, rw.eave_y);
                close_eave_wall_pt(world, rw.x1, z, rw.eave_y);
            }
            continue;
        }
        let close_gable_pt = |world: &mut World, wx: i32, wz: i32, eave_y: i32| {
            // If another wing's wall footprint overlaps (wx, wz), only close above that lower wing's roof!
            let mut start_y = eave_y;
            for (oj, other) in wings.iter().enumerate() {
                if oj != wi && other.contains_wall_footprint(wx, wz) {
                    if let Some((oh, _)) = other.eval_height(wx, wz) {
                        start_y = start_y.max(oh.floor() as i32);
                    } else {
                        return;
                    }
                }
            }
            let gx = (wx - min_x) as usize;
            let gz = (wz - min_z) as usize;
            let h = env_h[gz * gw + gx];
            if !h.is_finite() {
                return;
            }
            let top_y = h.floor() as i32 - 1;
            if start_y > top_y {
                return;
            }
            for y in start_y..=top_y {
                let is_center = if rw.ridge_axis == "x" {
                    (wz - (rw.z0 + rw.z1) / 2).abs() <= 1
                } else {
                    (wx - (rw.x0 + rw.x1) / 2).abs() <= 1
                };
                if is_center && y >= eave_y + 2 && y <= top_y - 2 {
                    put(world, wx, y, wz, &pal.glass);
                } else {
                    put(world, wx, y, wz, &pal.wall);
                }
            }
        };

        if rw.ridge_axis == "x" {
            for z in rw.z0..=rw.z1 {
                close_gable_pt(world, rw.x0, z, rw.eave_y);
                close_gable_pt(world, rw.x1, z, rw.eave_y);
            }
            for x in rw.x0..=rw.x1 {
                close_eave_wall_pt(world, x, rw.z0, rw.eave_y);
                close_eave_wall_pt(world, x, rw.z1, rw.eave_y);
            }
        } else {
            for x in rw.x0..=rw.x1 {
                close_gable_pt(world, x, rw.z0, rw.eave_y);
                close_gable_pt(world, x, rw.z1, rw.eave_y);
            }
            for z in rw.z0..=rw.z1 {
                close_eave_wall_pt(world, rw.x0, z, rw.eave_y);
                close_eave_wall_pt(world, rw.x1, z, rw.eave_y);
            }
        }

        // 4. Optional Rhythmic Fifth-Facade Roof Dormers on long wings!
        if rw.dormer_every >= 6 {
            let step = rw.dormer_every;
            if rw.ridge_axis == "x" && (rw.x1 - rw.x0) >= step * 2 {
                let mut dx = rw.x0 + step;
                while dx <= rw.x1 - step {
                    for &side_s in &[-1i32, 1i32] {
                        let dz = (rw.z0 + rw.z1) / 2 + side_s * ((rw.z1 - rw.z0) / 3).max(3);
                        if dz > min_z && dz < max_z {
                            let idx = ((dz - min_z) as usize) * gw + (dx - min_x) as usize;
                            if env_wing[idx] == wi && env_h[idx].is_finite() {
                                let dy = env_h[idx].floor() as i32;
                                // Compact 3-wide dormer box + pointed cap
                                for ox in -1..=1 {
                                    for oy in 0..=3 {
                                        let m = if ox == 0 && (1..=2).contains(&oy) {
                                            &pal.glass
                                        } else {
                                            &pal.trim
                                        };
                                        put(world, dx + ox, dy + oy, dz, m);
                                        put(world, dx + ox, dy + oy, dz - side_s, &pal.wall);
                                    }
                                    put(
                                        world,
                                        dx + ox,
                                        dy + 4,
                                        dz,
                                        &slab_for(&pal.ridge, "bottom"),
                                    );
                                    put(world, dx + ox, dy + 4, dz - side_s, &pal.ridge);
                                }
                            }
                        }
                    }
                    dx += step;
                }
            }
        }
    }

    json!({
        "kind": "multi_wing_roof",
        "wings_count": wings.len(),
        "union_bounds_xz": [min_x, min_z, max_x, max_z],
        "peak_y": peak_y,
        "valley_gutter_cells": valley_cells,
        "placed_blocks": placed_blocks
    })
}
