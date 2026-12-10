use super::{
    eval_bezier_de_casteljau, eval_catmull_rom, fbm2, j_bool, j_f32, j_i32, j_str, parse_points,
    ridged2, smoothstep, v3_add, v3_cross, v3_len, v3_mul, v3_norm, v3_sub, value_noise2,
};
use crate::world::{VoxelTemplate, World};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::f32::consts::TAU;

pub fn op_sculpt_curve(world: &mut World, args: &Value) -> Result<HashSet<(i32, i32)>, String> {
    // Custom 3D Cross-Section Path Loft / Extrude mode when `loft_bounds: [x0,y0,z0,x1,y1,z1]` is provided!
    if let Some(arr) = args.get("loft_bounds").and_then(|v| v.as_array())
        && arr.len() >= 6
    {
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
            repeat_length: args
                .get("repeat_length")
                .and_then(|v| v.as_f64())
                .map(|x| x as f32),
            skip_air: j_bool(args, "skip_air", true),
            auto_resolve: j_bool(args, "auto_resolve", true),
        };
        let (_, dirty) = crate::sculpt_tools::apply_path_loft(world, &req)?;
        return Ok(dirty);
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
        return Err("ouranix_sculpt_curve requires at least 2 control points in `points` (or curve_type='helix')".into());
    }

    // Estimate curve arc length for crisp sampling
    let approx_len = if curve_type == "helix" {
        ((TAU * helix_r * turns).powi(2) + helix_h * helix_h).sqrt()
    } else {
        pts.windows(2)
            .map(|w| v3_len(v3_sub(w[1], w[0])))
            .sum::<f32>()
            .max(8.0)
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

    world.begin_tx(
        &format!("sculpt_curve({})", curve_type),
        steps * (r_start.max(r_end) as usize + 1) > 4000,
    );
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
                world.set_id(
                    wp[0].round() as i32,
                    wp[1].round() as i32,
                    wp[2].round() as i32,
                    bid,
                );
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
        if matches!(
            s.trim().to_lowercase().as_str(),
            "auto_ground" | "auto" | "ground" | "surface"
        ) {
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
    let b_wall = world
        .palette
        .get_or_insert(j_str(args, "wall", j_str(args, "block", "calcite")));
    let b_trim = world
        .palette
        .get_or_insert(j_str(args, "trim", "deepslate_bricks"));
    let b_roof = world.palette.get_or_insert(roof_str);
    let b_floor = world.palette.get_or_insert(floor_str);
    let b_win = world
        .palette
        .get_or_insert(j_str(args, "window", "light_blue_stained_glass"));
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
        let Some(arr) = args
            .get("source_bounds")
            .or_else(|| args.get("bounds"))
            .and_then(|v| v.as_array())
        else {
            return Err(
                "kind='rotate_bounds' requires `source_bounds: [x0,y0,z0,x1,y1,z1]`".into(),
            );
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
                                let tr = crate::import_world::transform_block_spec(
                                    &spec, turns_cw, false, false,
                                );
                                world.palette.get_or_insert(&tr)
                            })
                        };
                        let idx = ((y - by0) as usize * sd + (z - bz0) as usize) * sw
                            + (x - bx0) as usize;
                        src_grid[idx] = mapped;
                    }
                }
            }
        }
        let hsw = sw as f32 * 0.5;
        let hsd = sd as f32 * 0.5;
        let fsh = sh as f32;
        let mut min_x = f32::MAX;
        let mut max_x = f32::MIN;
        let mut min_y = f32::MAX;
        let mut max_y = f32::MIN;
        let mut min_z = f32::MAX;
        let mut max_z = f32::MIN;
        for &lx in &[-hsw - 1.5, hsw + 1.5] {
            for &ly in &[-1.5, fsh + 1.5] {
                for &lz in &[-hsd - 1.5, hsd + 1.5] {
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
        let sample_src = |lx: f32, ly: f32, lz: f32| -> u16 {
            let sx = (lx + hsw).floor() as isize;
            let sy = ly.floor() as isize;
            let sz = (lz + hsd).floor() as isize;
            if sx < 0
                || sy < 0
                || sz < 0
                || sx >= sw as isize
                || sy >= sh as isize
                || sz >= sd as isize
            {
                return 0;
            }
            src_grid[(sy as usize * sd + sz as usize) * sw + sx as usize]
        };
        let mut buf: HashMap<(i32, i32, i32), u16> = HashMap::new();
        let offsets: &[[f32; 3]] = if watertight {
            &[
                [0.0, 0.0, 0.0],
                [-0.26, 0.0, -0.26],
                [0.26, 0.0, -0.26],
                [-0.26, 0.0, 0.26],
                [0.26, 0.0, 0.26],
            ]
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
    let roof_extra_h = if kind == "pitched_hall" {
        j_f32(args, "roof_h", (w * 0.35).clamp(4.0, 18.0))
    } else {
        0.0
    };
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
        return Err(format!(
            "Rotated bounding volume too large ({} voxels; max 8M)",
            vol
        ));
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
                if lx.abs() <= hw + 1.5 && lz.abs() <= hd + 1.5 && ly >= 0.0 && ly <= total_h + 1.2
                {
                    let roof_y = h + roof_extra_h * (1.0 - (lx.abs() / (hw + 1.4)).clamp(0.0, 1.0));
                    if ly >= h - 0.3 && ly <= roof_y + wall_t * 0.65 && ly >= roof_y - wall_t * 0.85
                    {
                        let is_eave =
                            lz.abs() >= hd + 0.3 || lx.abs() <= 0.9 || lx.abs() >= hw + 0.5;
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
                    if hollow_c
                        && r_norm < (1.0 - wall_t / rx.min(rz)).max(0.0)
                        && ly > 1.0
                        && ly < h - 1.0
                    {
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
                        if let Some(id) = eval_local(sp[0], sp[1], sp[2])
                            && id != 0
                        {
                            solid_hits += 1;
                            // Prefer structural trim/wall/roof over glass on seam overlaps
                            if chosen == 0 || id == b_trim || (chosen == b_win && id != b_win) {
                                chosen = id;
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
    if watertight
        && matches!(
            kind.as_str(),
            "hollow_box" | "hall" | "pitched_hall" | "gable_roof"
        )
    {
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
    let strength = j_f32(args, "strength", 10.0).clamp(0.05, 256.0);
    let target_y = j_i32(args, "target_y", world.surface_y(cx, cz, None).max(64));
    let water_y = j_i32(args, "water_y", 62);
    let seed = j_i32(args, "seed", 2026) as u32;
    let biome_opt = args
        .get("biome")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty());

    let id_top = world
        .palette
        .get_or_insert(j_str(args, "top", "grass_block"));
    let id_sub = world.palette.get_or_insert(j_str(args, "sub", "dirt"));
    let id_rock = world.palette.get_or_insert(j_str(args, "rock", "stone"));
    let id_cliff = world
        .palette
        .get_or_insert(j_str(args, "cliff", "andesite"));
    let id_snow = world
        .palette
        .get_or_insert(j_str(args, "snow", "snow_block"));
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

    // For `erode`, run real hydraulic droplet erosion over the brush patch and blend smoothly by
    // falloff, plus subtle gully accentuation so fractional strengths like `0.6` visibly sculpt!
    let erode_hm_opt: Option<Vec<f32>> = if mode == "erode" && span >= 8 {
        let hf: Vec<f32> = hm.iter().map(|&v| v as f32).collect();
        let norm_str = if strength <= 3.0 {
            strength.clamp(0.15, 3.0)
        } else {
            (strength / 6.0).clamp(0.25, 3.0)
        };
        let drops = ((span * span) as u32 * 3).clamp(3_000, 60_000);
        let (eh, _ew, _) = crate::ops::erode_heightmap_gpu_or_cpu(
            &hf,
            span,
            span,
            drops,
            norm_str,
            seed.wrapping_add(409),
        );
        Some(eh)
    } else {
        None
    };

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
                        if nz < 0 || nz >= span as i32 {
                            continue;
                        }
                        for ox in -kr..=kr {
                            let nx = dx as i32 + ox;
                            if nx < 0 || nx >= span as i32 {
                                continue;
                            }
                            acc += hm[nz as usize * span + nx as usize] as f32;
                            cnt += 1.0;
                        }
                    }
                    let avg = if cnt > 0.0 { acc / cnt } else { cur_h };
                    cur_h + (avg - cur_h) * (falloff * (strength / 10.0).clamp(0.15, 1.0))
                }
                "erode" => {
                    // Combine physical hydraulic droplet erosion with smooth gully rill carving
                    // so normalized strengths (e.g. 0.4..1.5) and larger brush strengths both
                    // visibly carve channels and deposit talus instead of rounding to 0!
                    let hx = hm[dz * span + dx.saturating_sub(1)] as f32;
                    let hz = hm[dz.saturating_sub(1) * span + dx] as f32;
                    let slope = (cur_h - hx).abs().max((cur_h - hz).abs());
                    let gully = (1.0
                        - (2.0 * value_noise2(wx as f32, wz as f32, 14.0, seed + 41) - 1.0).abs())
                    .powi(2);
                    let norm_str = if strength <= 3.0 {
                        strength.clamp(0.15, 3.0)
                    } else {
                        (strength / 6.0).clamp(0.25, 3.0)
                    };
                    let hydro_delta = erode_hm_opt
                        .as_ref()
                        .map(|eh| (eh[idx] - cur_h) * falloff)
                        .unwrap_or(0.0);
                    let rill_delta = -falloff * norm_str * 1.45 * gully * (0.55 + slope * 0.35);
                    cur_h + hydro_delta + rill_delta
                }
                _ => cur_h, // paint_strata / paint_snow preserve height
            };
            new_hm[idx] =
                (updated.round() as i32).clamp(world.min_y_limit + 2, world.max_y_limit - 4);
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
                        if ((h as f32 + warp) as i32).rem_euclid(11) < 5 {
                            id_cliff
                        } else {
                            id_rock
                        }
                    } else {
                        id_top
                    };
                    world.set_id(wx, h, wz, b_surf);
                    for d_i in 1..=3 {
                        if h - d_i >= world.min_y_limit {
                            let cur = world.get_id(wx, h - d_i, wz);
                            if cur != 0 && cur != id_water {
                                world.set_id(
                                    wx,
                                    h - d_i,
                                    wz,
                                    if slope >= 2 { id_rock } else { id_sub },
                                );
                            }
                        }
                    }
                }
                continue;
            }

            // Height-modifying brush modes
            let is_natural_terrain_id = |wld: &World, bid: u16| -> bool {
                if bid == 0
                    || bid == id_top
                    || bid == id_sub
                    || bid == id_rock
                    || bid == id_cliff
                    || bid == id_snow
                {
                    return true;
                }
                matches!(
                    wld.palette.vis(bid).base_name.as_str(),
                    "grass_block"
                        | "dirt"
                        | "coarse_dirt"
                        | "podzol"
                        | "mycelium"
                        | "stone"
                        | "andesite"
                        | "diorite"
                        | "granite"
                        | "tuff"
                        | "deepslate"
                        | "cobblestone"
                        | "gravel"
                        | "sand"
                        | "red_sand"
                        | "clay"
                        | "mud"
                        | "snow_block"
                        | "moss_block"
                )
            };
            if h < old_h {
                for y in (h + 1)..=old_h {
                    world.set_id(wx, y, wz, if y <= water_y { id_water } else { 0 });
                }
                // Restore grass/top cover (or cliff rock on steep cuts) on the newly exposed dry
                // surface so `flatten`, `lower`, and `erode` never leave raw exposed dirt scars!
                if h > water_y {
                    let cur_surf = world.get_id(wx, h, wz);
                    if is_natural_terrain_id(world, cur_surf) {
                        world.set_id(wx, h, wz, if slope >= 2 { id_cliff } else { id_top });
                        if slope < 2 && h > world.min_y_limit {
                            let below = world.get_id(wx, h - 1, wz);
                            if below == id_rock || below == id_cliff {
                                world.set_id(wx, h - 1, wz, id_sub);
                            }
                        }
                    }
                }
            } else if h > old_h {
                let y_bot = if exists[idx] {
                    old_h
                } else {
                    (h - 14).max(world.min_y_limit + 1)
                };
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
pub fn op_template(
    world: &mut World,
    args: &Value,
) -> Result<(serde_json::Value, HashSet<(i32, i32)>), String> {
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
            Ok((
                serde_json::json!({ "ok": true, "templates": list }),
                HashSet::new(),
            ))
        }
        "delete" => {
            let name = j_str(args, "name", "").trim().to_string();
            let removed = world.templates.remove(&name).is_some();
            Ok((
                serde_json::json!({ "ok": removed, "deleted": name }),
                HashSet::new(),
            ))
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
                return Err(format!(
                    "Template copy volume too large ({} voxels; max 2M)",
                    vol
                ));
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
                                (a[3].as_i64().unwrap_or(rotate_deg as i64) as i32 / 90)
                                    .rem_euclid(4)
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
                        let tr = (obj
                            .get("rotate_y")
                            .and_then(|v| v.as_i64())
                            .unwrap_or(rotate_deg as i64) as i32
                            / 90)
                            .rem_euclid(4);
                        targets.push((tx, ty, tz, tr));
                    }
                }
            }
            if targets.is_empty() {
                targets.push((
                    j_i32(args, "x", 0),
                    j_i32(args, "y", 64),
                    j_i32(args, "z", 0),
                    turns,
                ));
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
                        let rot_s = crate::import_world::transform_block_spec(
                            &spec, tr, mirror_x, mirror_z,
                        );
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
        _ => Err(format!(
            "Unknown template action '{}'; use copy|paste|list|delete",
            action
        )),
    }
}

/// --------------------------------------------------------------------------
/// P2.1: Multi-Biome Painter (`ouranix_set_biome`)
/// --------------------------------------------------------------------------
pub fn op_set_biome(
    world: &mut World,
    args: &Value,
) -> Result<(serde_json::Value, HashSet<(i32, i32)>), String> {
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
