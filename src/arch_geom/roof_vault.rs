use super::*;

#[inline]
pub(super) fn downhill_facing(gx: f32, gz: f32) -> &'static str {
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
pub(super) fn eval_roof_profile(u_in: f32, profile: &str, curvature: f32, inflection: f32) -> f32 {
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
pub(super) struct RoofFootprintSpec<'a> {
    footprint: &'a str,
    roof_type: &'a str,
    hw: f32,
    hd: f32,
    sides: i32,
    ridge_axis_x: bool,
    ridge_ratio: f32,
    angle_offset: f32,
    arm_ratio: f32,
}

pub(super) fn eval_roof_footprint(
    dx: f32,
    dz: f32,
    spec: &RoofFootprintSpec<'_>,
) -> (f32, f32, bool) {
    let RoofFootprintSpec {
        footprint,
        roof_type,
        hw,
        hd,
        sides,
        ridge_axis_x,
        ridge_ratio,
        angle_offset,
        arm_ratio,
    } = *spec;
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
            let d_x = if in_x_arm {
                (nz / arm).max((nx - (1.0 - arm)).max(0.0) / arm)
            } else {
                2.0
            };
            let d_z = if in_z_arm {
                (nx / arm).max((nz - (1.0 - arm)).max(0.0) / arm)
            } else {
                2.0
            };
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
    let ridge_ratio = j_f32(
        args,
        "ridge_ratio",
        if roof_type == "hip_and_gable" {
            0.56
        } else {
            0.42
        },
    )
    .clamp(0.0, 0.95);
    let ridge_axis_x =
        j_str(args, "ridge_axis", if w >= d { "x" } else { "z" }).eq_ignore_ascii_case("x");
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
            if matches!(
                st,
                "stone_brick"
                    | "deepslate_brick"
                    | "deepslate_tile"
                    | "mud_brick"
                    | "nether_brick"
                    | "red_nether_brick"
                    | "end_stone_brick"
                    | "polished_blackstone_brick"
                    | "prismarine_brick"
                    | "tuff_brick"
                    | "brick"
            ) {
                format!("{}s", st)
            } else if matches!(
                st,
                "oak"
                    | "spruce"
                    | "birch"
                    | "jungle"
                    | "acacia"
                    | "dark_oak"
                    | "mangrove"
                    | "cherry"
                    | "bamboo"
                    | "crimson"
                    | "warped"
                    | "pale_oak"
            ) {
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
    let soffit_name_opt = args
        .get("soffit")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty());

    let explicit_stairs = args
        .get("roof_stairs")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .or_else(|| derive_subblock_name(&roof_solid_name, "stairs"));
    let explicit_slab = args
        .get("roof_slab")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .or_else(|| derive_subblock_name(&roof_solid_name, "slab"));
    let trim_slab = args
        .get("trim_slab")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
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
            if wy < world.min_y_limit || wy > world.max_y_limit {
                continue;
            }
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
                        world.set_id(
                            cx + dx,
                            wy,
                            cz + dz,
                            if on_rib || t > 0.88 { b_trim } else { b_roof },
                        );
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

    let fp_spec = RoofFootprintSpec {
        footprint: &footprint,
        roof_type: &roof_type,
        hw,
        hd,
        sides,
        ridge_axis_x,
        ridge_ratio,
        angle_offset,
        arm_ratio,
    };
    // Helper evaluating continuous roof height at floating `(dx, dz)`
    let sample_h = |fx: f32, fz: f32| -> Option<(f32, f32, f32)> {
        let (d_norm, corner_w, _in_gable) = eval_roof_footprint(fx, fz, &fp_spec);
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
            let Some((yf, d_norm, corner_w)) =
                h_grid[(dz + iz_span) as usize * gw + (dx + ix_span) as usize]
            else {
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
            let is_hip_rib = corner_w >= 0.55
                && d_norm >= 0.12
                && matches!(roof_type.as_str(), "hip" | "hip_and_gable" | "pyramid");

            // Fill vertical backing column on steep jumps so there are NEVER diagonal sky holes!
            let fill_bottom = (y_base - (shell_thickness - 1)).max(world.min_y_limit);
            let fill_top = (y_floor - 1).min(world.max_y_limit);
            if fill_bottom <= fill_top {
                for wy in fill_bottom..=fill_top {
                    world.set_id(
                        wx,
                        wy,
                        wz,
                        if is_eave || is_hip_rib {
                            b_trim
                        } else {
                            b_roof
                        },
                    );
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
                                world.palette.get_or_insert(&format!(
                                    "{}[facing={},half=bottom]",
                                    st, facing
                                ))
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

                // Watertight roof sheathing: whenever a sky-exposed stair/slab caps an interior roof cell,
                // back `y_floor - 1` with a solid sheathing block so there are zero roof pinhole leaks.
                let cap_is_partial = cap_id != b_roof && cap_id != b_trim && cap_id != b_ridge;
                if cap_is_partial
                    && (dx.abs() as f32) <= core_hw + 0.5
                    && (dz.abs() as f32) <= core_hd + 0.5
                    && y_floor > (y0 - 1).max(world.min_y_limit)
                    && world.get_id(wx, y_floor - 1, wz) == 0
                {
                    world.set_id(wx, y_floor - 1, wz, b_soffit.unwrap_or(b_roof));
                }

                world.set_id(wx, y_floor, wz, cap_id);
                min_wy = min_wy.min(y_floor);
                max_wy = max_wy.max(y_floor);
            }

            // Fill gable end triangular walls cleanly for `gable` / `hip_and_gable` / `barrel`!
            if fill_gable_wall && footprint == "rect" {
                let on_gable_face = match roof_type.as_str() {
                    "gable" | "barrel" => {
                        if ridge_axis_x {
                            (dx.abs() as f32 - core_hw).abs() <= 0.65
                                && (dz.abs() as f32) <= core_hd + 0.2
                        } else {
                            (dz.abs() as f32 - core_hd).abs() <= 0.65
                                && (dx.abs() as f32) <= core_hw + 0.2
                        }
                    }
                    "hip_and_gable" => {
                        let g_pos = ridge_ratio * if ridge_axis_x { hw } else { hd };
                        if ridge_axis_x {
                            (dx.abs() as f32 - g_pos).abs() <= 0.65
                                && (dz.abs() as f32) <= core_hd * 0.72
                        } else {
                            (dz.abs() as f32 - g_pos).abs() <= 0.65
                                && (dx.abs() as f32) <= core_hw * 0.72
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
        auto_join_stairs_in_tx(
            world,
            [
                cx - ix_span,
                min_wy,
                cz - iz_span,
                cx + ix_span,
                max_wy,
                cz + iz_span,
            ],
        );
    }
}

// ============================================================================
// 2. GENERAL-PURPOSE PARAMETRIC ARCH / VAULT / DOME / RADIAL TRACERY SOLVER
// ============================================================================

/// Evaluate normalized arch profile height in `[0..1]` for normalized half-span `s in [0..1]`.
/// Returns `None` if outside the open arch curve.
pub(super) fn eval_arch_curve(s_in: f32, arch_profile: &str, sharpness: f32) -> f32 {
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

    let b_web =
        world
            .palette
            .get_or_insert(j_str(args, "web", j_str(args, "block", "stone_bricks")));
    let b_rib = world
        .palette
        .get_or_insert(j_str(args, "rib", "polished_deepslate"));
    let b_trim = world
        .palette
        .get_or_insert(j_str(args, "trim", "chiseled_stone_bricks"));
    let b_glass = world
        .palette
        .get_or_insert(j_str(args, "glass", "light_blue_stained_glass"));
    let b_glass_alt = world
        .palette
        .get_or_insert(j_str(args, "glass_alt", "amber_stained_glass"));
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
                if r > radius + 0.65 {
                    continue;
                }
                let rn = r / radius.max(1.0);
                let ang = (dv as f32).atan2(du as f32);
                let loc = (ang.rem_euclid(sec) - sec * 0.5).abs();
                let arc_dist = r * loc; // tangential distance to nearest radial mullion
                let on_outer_frame = r >= radius - 0.85;
                let on_hub = rn <= 0.18;
                let on_spoke = rn > 0.16
                    && arc_dist <= 0.48
                    && (rn < 0.72 || ((ang / sec).floor() as i32) % 2 == 0);
                let mut on_ring = false;
                for rk in 1..=rings {
                    let ring_r = rk as f32 / (rings as f32 + 0.55);
                    // Subtle petal scalloping on outer ring!
                    let petal = if rk == rings {
                        0.045 * (ang * spokes).cos()
                    } else {
                        0.0
                    };
                    if (rn - (ring_r + petal)).abs() <= (0.65 / radius.max(3.0)) {
                        on_ring = true;
                    }
                }
                let wy = cy + dv;
                if wy < world.min_y_limit || wy > world.max_y_limit {
                    continue;
                }
                for dd in 0..depth {
                    let (wx, wz) = if axis_x {
                        (cx + dd, cz + du)
                    } else {
                        (cx + du, cz + dd)
                    };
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
                        let g_id = if (sector_idx + (rn * 3.0) as i32) % 2 == 0 {
                            b_glass
                        } else {
                            b_glass_alt
                        };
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
            if wy < world.min_y_limit || wy > world.max_y_limit {
                continue;
            }
            for dz in -iz_span..=iz_span {
                for dx in -ix_span..=ix_span {
                    let on_x = dx.abs() >= ix_span - 1;
                    let on_z = dz.abs() >= iz_span - 1;
                    let place_pier = match vault_type.as_str() {
                        "barrel" => {
                            if axis_x {
                                on_z
                            } else {
                                on_x
                            }
                        }
                        "dome" => {
                            let rn = ((dx as f32 / hw).powi(2) + (dz as f32 / hd).powi(2)).sqrt();
                            (0.86..=1.04).contains(&rn)
                        }
                        _ => on_x && on_z, // 4 corner piers for groin / ribbed / fan vaults!
                    };
                    if place_pier {
                        world.set_id(
                            cx + dx,
                            wy,
                            cz + dz,
                            if dy == 0 || dy == spring_h - 1 {
                                b_trim
                            } else {
                                b_rib
                            },
                        );
                    }
                }
            }
        }
    }

    // Evaluate continuous vault ceiling surface + ribs into a 2D grid first,
    // so steep dome/vault springings compute exact 4-neighbor vertical skirts (100% watertight, zero drum holes!).
    let gw = (ix_span * 2 + 1) as usize;
    let gd = (iz_span * 2 + 1) as usize;
    #[derive(Clone, Copy)]
    struct VaultCell {
        y_ceil: f32,
        yc_i: i32,
        is_rib: bool,
        is_boss: bool,
        inside_fp: bool,
        in_oculus: bool,
    }
    let mut vgrid = vec![
        VaultCell {
            y_ceil: 0.0,
            yc_i: y_spring,
            is_rib: false,
            is_boss: false,
            inside_fp: false,
            in_oculus: false,
        };
        gw * gd
    ];
    for dz in -iz_span..=iz_span {
        let gz = (dz + iz_span) as usize;
        for dx in -ix_span..=ix_span {
            let gx = (dx + ix_span) as usize;
            let nx = (dx as f32 / hw).abs();
            let nz = (dz as f32 / hd).abs();
            let (surf_norm, is_rib, is_boss, inside_fp, in_oculus) = match vault_type.as_str() {
                "barrel" => {
                    let s = if axis_x { nz } else { nx };
                    let along = if axis_x { dx } else { dz };
                    let c = eval_arch_curve(s, &arch_profile, sharpness);
                    let rib = along.rem_euclid(rib_spacing) == 0
                        || along.abs() >= (if axis_x { ix_span } else { iz_span }) - 1;
                    (c, rib, false, nx <= 1.02 && nz <= 1.02, false)
                }
                "groin" | "ribbed" => {
                    let cx_v = eval_arch_curve(nx, &arch_profile, sharpness);
                    let cz_v = eval_arch_curve(nz, &arch_profile, sharpness);
                    // Groin/ribbed vault ceiling = max of the two perpendicular intersecting vaults!
                    let c = cx_v.max(cz_v);
                    let diag_dist = (nx - nz).abs();
                    let on_diag_rib =
                        vault_type == "ribbed" && diag_dist <= (1.15 / hw.min(hd).max(2.0));
                    let on_edge_rib = vault_type == "ribbed" && (nx >= 0.90 || nz >= 0.90);
                    let on_ridge_rib = vault_type == "ribbed" && (nx <= 0.08 || nz <= 0.08);
                    let boss = nx <= 0.14 && nz <= 0.14;
                    (
                        c,
                        on_diag_rib || on_edge_rib || on_ridge_rib,
                        boss,
                        nx <= 1.02 && nz <= 1.02,
                        false,
                    )
                }
                "fan" => {
                    // Inverted conoids springing cleanly from the 4 corners `(±1, ±1)`!
                    let d_corner = ((1.0 - nx).powi(2) + (1.0 - nz).powi(2))
                        .sqrt()
                        .clamp(0.0, 1.42);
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
                        && (spoke_phase < 0.14
                            || spoke_phase > 0.86
                            || (d_corner - 0.52).abs() < 0.08
                            || (d_corner - 0.96).abs() < 0.08);
                    let boss = nx <= 0.16 && nz <= 0.16;
                    (c, on_fan_rib, boss, nx <= 1.02 && nz <= 1.02, false)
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
                    (
                        c,
                        on_rib || on_oculus_ring,
                        !in_oculus && r_norm <= 0.12,
                        r_norm <= 1.02 && !in_oculus,
                        in_oculus,
                    )
                }
            };
            let y_ceil = y_spring as f32 + surf_norm * h;
            vgrid[gz * gw + gx] = VaultCell {
                y_ceil,
                yc_i: y_ceil.round() as i32,
                is_rib,
                is_boss,
                inside_fp,
                in_oculus,
            };
        }
    }

    for dz in -iz_span..=iz_span {
        let gz = (dz + iz_span) as usize;
        for dx in -ix_span..=ix_span {
            let gx = (dx + ix_span) as usize;
            let cell = vgrid[gz * gw + gx];
            if !cell.inside_fp {
                continue;
            }
            let wx = cx + dx;
            let wz = cz + dz;
            let y_top = (cell.y_ceil + shell_t).ceil() as i32;

            // Compute exact 4-neighbor minimum ceiling height so steep vault/dome springings
            // drop a continuous vertical skirt down to meet adjacent lower rings (zero air holes!).
            let mut min_nb_y = if cell.is_rib {
                cell.yc_i - 1
            } else {
                cell.yc_i
            };
            for (odx, odz) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                let ngx = gx as isize + odx;
                let ngz = gz as isize + odz;
                if ngx >= 0 && ngz >= 0 && (ngx as usize) < gw && (ngz as usize) < gd {
                    let nb = vgrid[(ngz as usize) * gw + (ngx as usize)];
                    if nb.inside_fp {
                        min_nb_y = min_nb_y.min(nb.yc_i);
                    } else if !nb.in_oculus && matches!(vault_type.as_str(), "dome" | "barrel") {
                        // Outer springing rim of dome/barrel seals cleanly down to y_spring
                        min_nb_y = y_spring;
                    }
                } else if matches!(vault_type.as_str(), "dome" | "barrel") {
                    min_nb_y = y_spring;
                }
            }
            let y_bot = min_nb_y.max(y_spring);

            if carve_interior {
                for wy in y_spring.max(world.min_y_limit)..y_bot.min(world.max_y_limit) {
                    world.set_id(wx, wy, wz, 0);
                }
            }
            for wy in y_bot.max(world.min_y_limit)..=y_top.min(y_spring + hi).min(world.max_y_limit)
            {
                let id = if cell.is_boss && wy == y_bot {
                    b_trim
                } else if cell.is_rib && wy <= cell.yc_i + 1 {
                    b_rib
                } else {
                    b_web
                };
                world.set_id(wx, wy, wz, id);
            }
        }
    }
}
