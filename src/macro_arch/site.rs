use super::{
    ArchPalette, compass_dir, grounding_for_slope_zone, j_bool, j_f32, j_i32, j_str, put, slab_for,
    slope_zone_for_pct, stair_for, terrain_ground_y, wall_for,
};
use crate::world::World;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

// ============================================================================
// Pillar 1: L0.5 Terrain Constraint Analyzer & 18-Technique Grounding Solver
// ============================================================================

/// L0.5 Site Constraint Analyzer — scans terrain BEFORE architecture generation and emits
/// a machine-readable Morphogen-grade ConstraintSet + slope histogram + usable terraces!
pub fn analyze_site_constraints(world: &World, x0: i32, z0: i32, x1: i32, z1: i32) -> Value {
    let (xa, xb) = (x0.min(x1), x0.max(x1));
    let (za, zb) = (z0.min(z1), z0.max(z1));
    let span_x = (xb - xa + 1).max(1);
    let span_z = (zb - za + 1).max(1);
    let grid = span_x.max(span_z).clamp(8, 48) as usize;
    let step_x = (span_x as f64 / grid as f64).max(1.0);
    let step_z = (span_z as f64 / grid as f64).max(1.0);

    let mut hy = vec![i32::MIN; grid * grid];
    let mut is_water = vec![false; grid * grid];
    for gz in 0..grid {
        let wz = (za as f64 + (gz as f64 + 0.5) * step_z).floor() as i32;
        let wz = wz.clamp(za, zb);
        for gx in 0..grid {
            let wx = (xa as f64 + (gx as f64 + 0.5) * step_x).floor() as i32;
            let wx = wx.clamp(xa, xb);
            if let Some((y, wat)) = terrain_ground_y(world, wx, wz, None) {
                hy[gz * grid + gx] = y;
                is_water[gz * grid + gx] = wat;
            }
        }
    }

    let mut slopes: Vec<f32> = Vec::new();
    let mut zone_counts: HashMap<&'static str, usize> = HashMap::new();
    let mut grad_x_sum = 0.0f64;
    let mut grad_z_sum = 0.0f64;
    let mut lap_sum = 0.0f64;
    let mut lap_cnt = 0usize;
    let mut cell_slope = vec![-1.0f32; grid * grid];
    let mut min_y = i32::MAX;
    let mut max_y = i32::MIN;
    let mut water_cells = 0usize;

    for gz in 0..grid {
        for gx in 0..grid {
            let idx = gz * grid + gx;
            let yc = hy[idx];
            if yc == i32::MIN {
                continue;
            }
            if is_water[idx] {
                water_cells += 1;
                continue;
            }
            min_y = min_y.min(yc);
            max_y = max_y.max(yc);

            let xl = if gx > 0 && hy[idx - 1] > i32::MIN {
                hy[idx - 1]
            } else {
                yc
            };
            let xr = if gx + 1 < grid && hy[idx + 1] > i32::MIN {
                hy[idx + 1]
            } else {
                yc
            };
            let zu = if gz > 0 && hy[idx - grid] > i32::MIN {
                hy[idx - grid]
            } else {
                yc
            };
            let zd = if gz + 1 < grid && hy[idx + grid] > i32::MIN {
                hy[idx + grid]
            } else {
                yc
            };

            let dx_dist = (if gx > 0 && gx + 1 < grid { 2.0 } else { 1.0 }) * step_x;
            let dz_dist = (if gz > 0 && gz + 1 < grid { 2.0 } else { 1.0 }) * step_z;
            let dh_dx = (xr - xl) as f64 / dx_dist.max(1.0);
            let dh_dz = (zd - zu) as f64 / dz_dist.max(1.0);
            let sp = (dh_dx.hypot(dh_dz) * 100.0) as f32;
            cell_slope[idx] = sp;
            slopes.push(sp);
            *zone_counts.entry(slope_zone_for_pct(sp)).or_insert(0) += 1;

            grad_x_sum += dh_dx;
            grad_z_sum += dh_dz;

            if gx > 0 && gx + 1 < grid && gz > 0 && gz + 1 < grid {
                let lap = (xl + xr + zu + zd - 4 * yc) as f64;
                lap_sum += lap;
                lap_cnt += 1;
            }
        }
    }

    if slopes.is_empty() {
        return json!({
            "ok": false,
            "reason": "no_land_terrain_in_bounds",
            "water_cells": water_cells
        });
    }

    slopes.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mean_slope = slopes.iter().sum::<f32>() / slopes.len() as f32;
    let p50_slope = slopes[slopes.len() / 2];
    let p85_slope = slopes[(slopes.len() * 85 / 100).min(slopes.len() - 1)];
    let dominant_zone = slope_zone_for_pct(p50_slope);
    let (grounding, techniques, max_cut) = grounding_for_slope_zone(dominant_zone);

    let mean_lap = if lap_cnt > 0 {
        lap_sum / lap_cnt as f64
    } else {
        0.0
    };
    let slope_shape = if mean_lap > 0.35 {
        "concave"
    } else if mean_lap < -0.35 {
        "convex"
    } else {
        "straight"
    };

    // Downhill drainage vector = negative mean gradient
    let drain_dir = compass_dir(-grad_x_sum, -grad_z_sum);
    let contour_deg = if grad_x_sum.hypot(grad_z_sum) > 1e-4 {
        let g_deg = grad_z_sum.atan2(grad_x_sum).to_degrees();
        let c = ((g_deg + 90.0) % 180.0 + 180.0) % 180.0;
        (c * 10.0).round() / 10.0
    } else {
        0.0
    };

    // Discover usable flat/gentle/medium terraces (BFS on cells with slope < 26%)
    let mut visited = vec![false; grid * grid];
    let mut terraces: Vec<Value> = Vec::new();
    for gz in 0..grid {
        for gx in 0..grid {
            let start = gz * grid + gx;
            if visited[start] || cell_slope[start] < 0.0 || cell_slope[start] >= 26.0 {
                continue;
            }
            let base_y = hy[start];
            let mut q = vec![(gx, gz)];
            visited[start] = true;
            let mut mem = Vec::new();
            while let Some((cx, cz)) = q.pop() {
                mem.push((cx, cz));
                for (dx, dz) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                    let nx = cx as isize + dx;
                    let nz = cz as isize + dz;
                    if nx < 0 || nz < 0 || nx >= grid as isize || nz >= grid as isize {
                        continue;
                    }
                    let ni = (nz as usize) * grid + (nx as usize);
                    if !visited[ni]
                        && cell_slope[ni] >= 0.0
                        && cell_slope[ni] < 26.0
                        && (hy[ni] - base_y).abs() <= 6
                    {
                        visited[ni] = true;
                        q.push((nx as usize, nz as usize));
                    }
                }
            }
            if mem.len() < 4 {
                continue;
            }
            let (mut gx0, mut gx1, mut gz0, mut gz1) = (grid, 0, grid, 0);
            let (mut y_sum, mut s_sum) = (0.0f64, 0.0f64);
            for &(mx, mz) in &mem {
                gx0 = gx0.min(mx);
                gx1 = gx1.max(mx);
                gz0 = gz0.min(mz);
                gz1 = gz1.max(mz);
                y_sum += hy[mz * grid + mx] as f64;
                s_sum += cell_slope[mz * grid + mx] as f64;
            }
            let avg_y = (y_sum / mem.len() as f64).round() as i32;
            let avg_s = ((s_sum / mem.len() as f64) * 10.0).round() / 10.0;
            let area = (mem.len() as f64 * step_x * step_z).round() as usize;
            let tz = slope_zone_for_pct(avg_s as f32);
            let (tg, ttech, _) = grounding_for_slope_zone(tz);
            let bx0 = xa + (gx0 as f64 * step_x).floor() as i32;
            let bx1 = (xa + ((gx1 + 1) as f64 * step_x).floor() as i32).min(xb);
            let bz0 = za + (gz0 as f64 * step_z).floor() as i32;
            let bz1 = (za + ((gz1 + 1) as f64 * step_z).floor() as i32).min(zb);
            terraces.push(json!({
                "xz_bounds": [bx0, bz0, bx1, bz1],
                "center": [(bx0 + bx1) / 2, avg_y, (bz0 + bz1) / 2],
                "y": avg_y,
                "area_m2": area,
                "slope_pct": avg_s,
                "slope_zone": tz,
                "recommended_grounding": tg,
                "recommended_techniques": ttech,
            }));
        }
    }
    terraces.sort_by(|a, b| {
        b["area_m2"]
            .as_u64()
            .unwrap_or(0)
            .cmp(&a["area_m2"].as_u64().unwrap_or(0))
    });
    terraces.truncate(8);

    let total_land = slopes.len() as f64;
    let mut slope_hist = serde_json::Map::new();
    for k in [
        "flat_lt3",
        "gentle_3_10",
        "medium_10_25",
        "steep_25_50",
        "cliff_50_100",
    ] {
        let c = *zone_counts.get(k).unwrap_or(&0);
        slope_hist.insert(
            k.to_string(),
            json!(((c as f64 / total_land) * 1000.0).round() / 10.0),
        );
    }

    // Morphogen §3.4 Mountain Microclimate Siting Assessment (半山结穴 vs 谷底冷空气湖 vs 山巅强风剪切)
    let center_hy = hy[(grid / 2) * grid + (grid / 2)];
    let relief = (max_y - min_y).max(0);
    let rel_elev = if relief >= 6 && center_hy > i32::MIN {
        ((center_hy - min_y) as f32 / relief as f32).clamp(0.0, 1.0)
    } else {
        0.5
    };
    let (micro_zone, micro_score, micro_note) = if relief < 6 {
        (
            "flat_basin_neutral",
            85,
            "平缓地形，无显著冷空气湖或山巅强风风险，注意基础排水",
        )
    } else if rel_elev < 0.22 && slope_shape == "concave" {
        (
            "valley_cold_air_lake",
            55,
            "谷底凹地易在晴夜汇聚冷空气湖（霜冻/湿雾），建议抬高台基或移至半山向阳台地",
        )
    } else if rel_elev > 0.82 && slope_shape == "convex" {
        (
            "exposed_summit_wind",
            62,
            "山巅凸脊暴露于强风剪切，建议做背风退台或降高庇护",
        )
    } else {
        let bonus = if drain_dir == "S" || drain_dir == "SE" || drain_dir == "SW" {
            96
        } else {
            90
        };
        (
            "mid_slope_sunny_terrace",
            bonus,
            "半山腰台地（半山结穴）：避开谷底冷空气湖与山顶强风，冬夜气温高于谷底 3–5℃，为最优宅址",
        )
    };

    json!({
        "ok": true,
        "bounds_xz": [xa, za, xb, zb],
        "elevation_range": [min_y, max_y],
        "relief_blocks": relief,
        "slope_pct_mean": (mean_slope * 10.0).round() / 10.0,
        "slope_pct_p50": (p50_slope * 10.0).round() / 10.0,
        "slope_pct_p85": (p85_slope * 10.0).round() / 10.0,
        "slope_zone_histogram_pct": slope_hist,
        "microclimate": {
            "siting_zone": micro_zone,
            "siting_score": micro_score,
            "relative_elevation_pct": (rel_elev * 100.0).round() as i32,
            "winter_wind_shadow": matches!(drain_dir, "S" | "SE" | "SW"),
            "note": micro_note
        },
        "constraint_set": {
            "slope_zone": dominant_zone,
            "slope_shape": slope_shape,
            "grounding": grounding,
            "techniques": techniques,
            "all_18_techniques": [
                "tai", "tiao", "diao", "po", "tuo", "suo",
                "kao", "kua", "jia", "cuo", "fen", "lian",
                "zhuan", "zuan", "tui", "rang", "diao_layer", "pa"
            ],
            "max_cut_blocks": max_cut,
            "max_cut_fill_ratio_pct": 30.0,
            "max_cantilever_blocks": 3,
            "max_road_grade_pct": { "full_blocks": 10.0, "slabs_stairs": 16.0 },
            "drain_direction": drain_dir,
            "contour_angle_deg": contour_deg,
            "recommended_orientation": if p50_slope >= 10.0 { "parallel_contour" } else { "free" },
            "anti_flat_pedestal_rule": "NEVER fill solid stone cubes on slopes >= 10%; use ouranix_build_structure(kind='site_grounding', technique='auto'|'tai'|'tiao'|'diao'|'po'|'tuo'|'suo'|'kao'|'kua'|'jia'|'cuo'|'fen'|'lian'|'zhuan'|'zuan'|'tui'|'rang'|'diao_layer'|'pa')"
        },
        "usable_terraces": terraces
    })
}

/// Morphogen §8 A Automatic Water Drainage Reachability BFS!
/// Traces downhill / non-ascending surface flow from perimeter low points outside `[x0..x1, z0..z1]`
/// up to `max_radius` blocks looking for natural water bodies or free boundary outflow.
pub fn check_drainage_bfs(
    world: &World,
    x0: i32,
    z0: i32,
    x1: i32,
    z1: i32,
    floor_y: i32,
    max_radius: i32,
) -> Value {
    let rad = max_radius.clamp(6, 40);
    let sx0 = x0 - rad;
    let sz0 = z0 - rad;
    let sx1 = x1 + rad;
    let sz1 = z1 + rad;
    let mut visited: HashSet<(i32, i32)> = HashSet::new();
    let mut queue: std::collections::VecDeque<(i32, i32, i32, usize)> =
        std::collections::VecDeque::new();

    // Seed ring directly around footprint perimeter (1 block outside)
    for x in (x0 - 1)..=(x1 + 1) {
        for &z in &[z0 - 1, z1 + 1] {
            if let Some((gy, wat)) = terrain_ground_y(world, x, z, Some(floor_y + 4)) {
                if wat {
                    return json!({
                        "passed": true,
                        "reaches_water": true,
                        "reaches_boundary": false,
                        "distance_blocks": 1,
                        "outlet": [x, gy, z]
                    });
                }
                if gy <= floor_y + 1 && visited.insert((x, z)) {
                    queue.push_back((x, z, gy, 0));
                }
            }
        }
    }
    for z in z0..=z1 {
        for &x in &[x0 - 1, x1 + 1] {
            if let Some((gy, wat)) = terrain_ground_y(world, x, z, Some(floor_y + 4)) {
                if wat {
                    return json!({
                        "passed": true,
                        "reaches_water": true,
                        "reaches_boundary": false,
                        "distance_blocks": 1,
                        "outlet": [x, gy, z]
                    });
                }
                if gy <= floor_y + 1 && visited.insert((x, z)) {
                    queue.push_back((x, z, gy, 0));
                }
            }
        }
    }

    let mut visited_count = 0usize;
    let mut lowest_pt = (x0, floor_y, z0);
    let mut reached_boundary = false;
    let mut boundary_dist = 0usize;
    let mut boundary_pt = [x0, floor_y, z0];

    while let Some((cx, cz, cy, dist)) = queue.pop_front() {
        visited_count += 1;
        if visited_count > 1600 {
            break;
        }
        if cy < lowest_pt.1 {
            lowest_pt = (cx, cy, cz);
        }
        if cx <= sx0 + 1 || cx >= sx1 - 1 || cz <= sz0 + 1 || cz >= sz1 - 1 {
            reached_boundary = true;
            boundary_dist = dist;
            boundary_pt = [cx, cy, cz];
            break;
        }
        for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let nx = cx + dx;
            let nz = cz + dz;
            if nx < sx0 || nx > sx1 || nz < sz0 || nz > sz1 {
                continue;
            }
            // Don't flow back inside the building footprint
            if nx >= x0 && nx <= x1 && nz >= z0 && nz <= z1 {
                continue;
            }
            if !visited.insert((nx, nz)) {
                continue;
            }
            if let Some((ny, wat)) = terrain_ground_y(world, nx, nz, Some(cy + 2)) {
                if wat && ny <= cy + 1 {
                    return json!({
                        "passed": true,
                        "reaches_water": true,
                        "reaches_boundary": false,
                        "distance_blocks": dist + 1,
                        "outlet": [nx, ny, nz]
                    });
                }
                if ny <= cy {
                    queue.push_back((nx, nz, ny, dist + 1));
                }
            }
        }
    }

    let has_clear_drop = lowest_pt.1 < floor_y;
    let passed = reached_boundary || has_clear_drop;
    json!({
        "passed": passed,
        "reaches_water": false,
        "reaches_boundary": reached_boundary,
        "distance_blocks": boundary_dist,
        "outlet": if reached_boundary { json!(boundary_pt) } else { json!([lowest_pt.0, lowest_pt.1, lowest_pt.2]) },
        "fallback_action": if passed { json!(null) } else { json!("open_drain") }
    })
}

/// Morphogen §8 `on_fail: "open_drain"` deterministic repair: carves a lined stone perimeter gutter
/// with downhill outlet trench so surface runoff never pools against the foundation!
pub fn carve_perimeter_drain(
    world: &mut World,
    x0: i32,
    z0: i32,
    x1: i32,
    z1: i32,
    floor_y: i32,
    drain_dir: &str,
) -> usize {
    let mut placed = 0usize;
    let gutter_y = floor_y - 1;
    // Lined perimeter stone-slab drip gutter 1 block outside footprint
    for x in (x0 - 1)..=(x1 + 1) {
        for &z in &[z0 - 1, z1 + 1] {
            put(world, x, gutter_y, z, "cobblestone_slab[type=bottom]");
            put(world, x, gutter_y + 1, z, "air");
            placed += 2;
        }
    }
    for z in z0..=z1 {
        for &x in &[x0 - 1, x1 + 1] {
            put(world, x, gutter_y, z, "cobblestone_slab[type=bottom]");
            put(world, x, gutter_y + 1, z, "air");
            placed += 2;
        }
    }
    // Downhill swale channel extending 10 blocks in drain direction
    let (dx, dz) = match drain_dir {
        "N" => (0, -1),
        "S" => (0, 1),
        "E" => (1, 0),
        "W" => (-1, 0),
        "NE" => (1, -1),
        "NW" => (-1, -1),
        "SE" => (1, 1),
        "SW" => (-1, 1),
        _ => (0, 1),
    };
    let start_x = if dx > 0 {
        x1 + 1
    } else if dx < 0 {
        x0 - 1
    } else {
        (x0 + x1) / 2
    };
    let start_z = if dz > 0 {
        z1 + 1
    } else if dz < 0 {
        z0 - 1
    } else {
        (z0 + z1) / 2
    };
    for step in 1..=10i32 {
        let tx = start_x + dx * step;
        let tz = start_z + dz * step;
        let ty = gutter_y - (step / 3);
        put(world, tx, ty - 1, tz, "mossy_cobblestone");
        put(
            world,
            tx,
            ty,
            tz,
            if step <= 3 {
                "iron_trapdoor[half=bottom,open=false]"
            } else {
                "cobblestone_slab[type=bottom]"
            },
        );
        for cy in (ty + 1)..=(ty + 3) {
            put(world, tx, cy, tz, "air");
        }
        placed += 3;
    }
    placed
}

/// Build authentic architectural hillside grounding under a footprint (zero ugly solid cubes!).
pub fn build_site_grounding(world: &mut World, args: &Value) -> Value {
    let (x0, z0, x1, z1) = if let (Some(a0), Some(b0), Some(a1), Some(b1)) = (
        args.get("x0").and_then(|v| v.as_i64()),
        args.get("z0").and_then(|v| v.as_i64()),
        args.get("x1").and_then(|v| v.as_i64()),
        args.get("z1").and_then(|v| v.as_i64()),
    ) {
        (
            a0.min(a1) as i32,
            b0.min(b1) as i32,
            a0.max(a1) as i32,
            b0.max(b1) as i32,
        )
    } else {
        let cx = j_i32(args, "cx", 0);
        let cz = j_i32(args, "cz", 0);
        let w = j_i32(args, "width", j_i32(args, "w", 24)).max(5);
        let d = j_i32(args, "depth", j_i32(args, "d", 18)).max(5);
        (
            cx - w / 2,
            cz - d / 2,
            cx - w / 2 + w - 1,
            cz - d / 2 + d - 1,
        )
    };

    let w = (x1 - x0 + 1).max(4);
    let d = (z1 - z0 + 1).max(4);
    let style = j_str(args, "style", "gothic");
    let mut pal = ArchPalette::for_style(style);
    pal.apply_overrides(args);

    // Sample existing ground across footprint
    let mut gmap = vec![64i32; (w * d) as usize];
    let mut min_gy = i32::MAX;
    let mut max_gy = i32::MIN;
    let mut water_cnt = 0usize;
    for dz in 0..d {
        for dx in 0..w {
            let (gy, wat) = terrain_ground_y(world, x0 + dx, z0 + dz, None).unwrap_or((64, false));
            gmap[(dz * w + dx) as usize] = gy;
            min_gy = min_gy.min(gy);
            max_gy = max_gy.max(gy);
            if wat {
                water_cnt += 1;
            }
        }
    }
    if min_gy == i32::MAX {
        min_gy = 64;
        max_gy = 64;
    }

    let floor_y = args
        .get("floor_y")
        .or_else(|| args.get("y"))
        .and_then(|v| v.as_i64())
        .map(|v| v as i32)
        .unwrap_or(max_gy + 2);

    let span = (w.min(d) as f32).max(1.0);
    let slope_pct = ((max_gy - min_gy) as f32 / span) * 100.0;
    let drop = (floor_y - min_gy).max(0);
    let slope_zone = slope_zone_for_pct(slope_pct);

    let req_tech = j_str(args, "technique", "auto").to_lowercase();
    let enforce_hard_gate = j_bool(args, "enforce_hard_gate", false);
    let max_cut_fill_pct = j_f32(args, "max_cut_fill_ratio_pct", 30.0).clamp(5.0, 95.0);
    let mut tech = match req_tech.as_str() {
        "plinth" | "tai" => "plinth",
        "terrace" | "cuo" | "stepped" => "terrace",
        "drop_floor" | "diao_layer" | "undercroft" | "arcade" => "drop_floor",
        "stilts" | "jia" | "elevated" => "stilts",
        "cantilever" | "tiao" => "cantilever",
        // All 13 additional Morphogen §7.2 traditional hillside grounding techniques!
        "diao" => "diao",
        "po" => "po",
        "tuo" => "tuo",
        "suo" => "suo",
        "kao" => "kao",
        "kua" => "kua",
        "fen" => "fen",
        "lian" => "lian",
        "zhuan" => "zhuan",
        "zuan" => "zuan",
        "tui" => "tui",
        "rang" => "rang",
        "pa" => "pa",
        _ => {
            if water_cnt * 3 > (w * d) as usize || drop >= 16 || slope_pct >= 50.0 {
                "stilts"
            } else if drop >= 6 || slope_pct >= 24.0 {
                "drop_floor"
            } else if drop >= 3 || slope_pct >= 10.0 {
                "terrace"
            } else {
                "plinth"
            }
        }
    };

    // Estimate original terrain volume under footprint (above min_gy - 4 datum) for §8 A cut/fill hard gate!
    let base_ref_y = (min_gy - 4).max(world.min_y_limit);
    let orig_terrain_vol: usize = gmap
        .iter()
        .map(|&gy| (gy - base_ref_y).max(1) as usize)
        .sum::<usize>()
        .max(1);
    let mut gate_switched_from: Option<&'static str> = None;

    // L0.5 Hard Gate pre-check: if a heavy earthwork technique would exceed max_cut_fill_pct on steep terrain,
    // automatically switch to low-impact elevated stilts ("借天不借地，天平地不平")!
    if enforce_hard_gate
        && matches!(tech, "plinth" | "terrace" | "zuan")
        && slope_pct >= 25.0
        && drop >= 8
    {
        gate_switched_from = Some(tech);
        tech = "stilts";
    }

    let mut cut_blocks = 0usize;
    let mut fill_blocks = 0usize;
    let mut max_cut_height = 0i32;

    // Clear uphill protrusions strictly above floor_y inside footprint (skip for yielding/stepped techniques that hug natural rock!)
    let preserve_natural_uphill = matches!(tech, "rang" | "po" | "pa" | "fen" | "tui" | "zuan");
    if !preserve_natural_uphill {
        for dz in 0..d {
            for dx in 0..w {
                let gy = gmap[(dz * w + dx) as usize];
                if gy > floor_y {
                    max_cut_height = max_cut_height.max(gy - floor_y);
                    for y in (floor_y + 1)..=gy {
                        put(world, x0 + dx, y, z0 + dz, "air");
                        cut_blocks += 1;
                    }
                }
            }
        }
    }

    match tech {
        "stilts" => {
            // Timber/stone stilt grid with stone pad footings, horizontal ledger beams & 45° knee braces
            let gx_step = if w >= 18 { 6 } else { 5 };
            let gz_step = if d >= 18 { 6 } else { 5 };
            let mut xs = Vec::new();
            let mut x = x0 + 1;
            while x < x1 - 1 {
                xs.push(x);
                x += gx_step;
            }
            xs.push(x1 - 1);
            let mut zs = Vec::new();
            let mut z = z0 + 1;
            while z < z1 - 1 {
                zs.push(z);
                z += gz_step;
            }
            zs.push(z1 - 1);

            for &px in &xs {
                for &pz in &zs {
                    let gy = gmap[((pz - z0) * w + (px - x0)) as usize];
                    // Battered stone pad footing anchored into terrain
                    for oy in -2i32..=1i32 {
                        for ox in -1i32..=1i32 {
                            for oz in -1i32..=1i32 {
                                if oy == 1 && (ox.abs() + oz.abs() > 1) {
                                    continue;
                                }
                                if gy + oy < floor_y {
                                    put(world, px + ox, gy + oy, pz + oz, &pal.dark_stone);
                                    fill_blocks += 1;
                                }
                            }
                        }
                    }
                    // Vertical stilt column
                    for y in (gy + 1)..floor_y {
                        put(world, px, y, pz, &pal.wood);
                        fill_blocks += 1;
                    }
                    // 4-way diagonal knee braces directly below floor joists
                    for (bx, bz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                        if px + bx >= x0 && px + bx <= x1 && pz + bz >= z0 && pz + bz <= z1 {
                            if floor_y - 2 > gy {
                                put(world, px + bx, floor_y - 2, pz + bz, &pal.fence);
                                fill_blocks += 1;
                            }
                            if floor_y - 1 > gy {
                                put(world, px + bx, floor_y - 1, pz + bz, &pal.trim);
                                fill_blocks += 1;
                            }
                            if px + bx * 2 >= x0
                                && px + bx * 2 <= x1
                                && pz + bz * 2 >= z0
                                && pz + bz * 2 <= z1
                                && floor_y - 1 > gy
                            {
                                put(world, px + bx * 2, floor_y - 1, pz + bz * 2, &pal.fence);
                                fill_blocks += 1;
                            }
                        }
                    }
                }
            }
            // Horizontal tie-beams every 6 blocks vertically between perimeter stilts
            let tie_y = floor_y - 6;
            if tie_y > min_gy + 2 {
                for x in x0 + 1..=x1 - 1 {
                    for &pz in &[z0 + 1, z1 - 1] {
                        let gy = gmap[((pz - z0) * w + (x - x0)) as usize];
                        if tie_y > gy {
                            put(world, x, tie_y, pz, &pal.trim);
                            fill_blocks += 1;
                        }
                    }
                }
                for z in z0 + 1..=z1 - 1 {
                    for &px in &[x0 + 1, x1 - 1] {
                        let gy = gmap[((z - z0) * w + (px - x0)) as usize];
                        if tie_y > gy {
                            put(world, px, tie_y, z, &pal.trim);
                            fill_blocks += 1;
                        }
                    }
                }
            }
            // Floor joist deck + perimeter cornice trim
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let edge = x == x0 || x == x1 || z == z0 || z == z1;
                    put(
                        world,
                        x,
                        floor_y - 1,
                        z,
                        if edge { &pal.trim } else { &pal.soffit },
                    );
                    put(
                        world,
                        x,
                        floor_y,
                        z,
                        if edge { &pal.base_stone } else { &pal.floor },
                    );
                    fill_blocks += 2;
                }
            }
        }
        "drop_floor" => {
            // Hollow walkable vaulted stone undercroft with open arches on exposed downhill sides!
            let cellar_floor = (min_gy + 1).min(floor_y - 5).max(world.min_y_limit + 2);
            let arch_span = if w.min(d) >= 16 { 6 } else { 5 };
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let gy = gmap[((z - z0) * w + (x - x0)) as usize];
                    let edge_x = x == x0 || x == x1;
                    let edge_z = z == z0 || z == z1;
                    let on_perim = edge_x || edge_z;
                    let is_corner = (x - x0 <= 1 || x1 - x <= 1) && (z - z0 <= 1 || z1 - z <= 1);

                    // Footing below cellar floor down to real ground
                    for y in (gy - 1).min(cellar_floor - 1)..=cellar_floor {
                        if on_perim || y == cellar_floor {
                            put(
                                world,
                                x,
                                y,
                                z,
                                if on_perim {
                                    &pal.dark_stone
                                } else {
                                    &pal.base_stone
                                },
                            );
                            fill_blocks += 1;
                        }
                    }
                    // Vaulted open perimeter wall with arched openings
                    if on_perim {
                        let local_u = if edge_z { x - x0 } else { z - z0 };
                        let bay_pos = local_u % arch_span;
                        let is_pier = is_corner || bay_pos == 0 || bay_pos == arch_span - 1;
                        for y in (cellar_floor + 1)..floor_y {
                            let h_rel = y - cellar_floor;
                            let h_top = floor_y - y;
                            if y <= gy {
                                // Buried against uphill earth -> solid retaining backing
                                put(world, x, y, z, &pal.dark_stone);
                                fill_blocks += 1;
                            } else if is_pier || h_top <= 1 {
                                put(
                                    world,
                                    x,
                                    y,
                                    z,
                                    if is_corner {
                                        &pal.dark_stone
                                    } else {
                                        &pal.base_stone
                                    },
                                );
                                fill_blocks += 1;
                            } else if h_top == 2 && (bay_pos == 1 || bay_pos == arch_span - 2) {
                                // Arch springer shoulder
                                let f = if edge_z {
                                    if bay_pos == 1 { "west" } else { "east" }
                                } else if bay_pos == 1 {
                                    "north"
                                } else {
                                    "south"
                                };
                                put(world, x, y, z, &stair_for(&pal.base_stone, f, "top"));
                                fill_blocks += 1;
                            } else if h_rel >= 1 {
                                put(world, x, y, z, "air");
                            }
                        }
                        // Projecting exterior buttress at each pier
                        if is_pier && !is_corner {
                            let (bx, bz) = if z == z0 {
                                (x, z - 1)
                            } else if z == z1 {
                                (x, z + 1)
                            } else if x == x0 {
                                (x - 1, z)
                            } else {
                                (x + 1, z)
                            };
                            let bgy = terrain_ground_y(world, bx, bz, None)
                                .map(|t| t.0)
                                .unwrap_or(cellar_floor);
                            for y in bgy.min(cellar_floor)..=(floor_y - 1) {
                                put(world, bx, y, bz, &pal.dark_stone);
                                fill_blocks += 1;
                            }
                            put(world, bx, floor_y, bz, &slab_for(&pal.trim, "bottom"));
                        }
                    } else {
                        // Interior vaulted gallery air + recessed warm lanterns
                        for y in (cellar_floor + 1)..(floor_y - 1) {
                            if y > gy {
                                put(world, x, y, z, "air");
                            }
                        }
                        if (x - x0) % arch_span == arch_span / 2
                            && (z - z0) % arch_span == arch_span / 2
                            && floor_y - 2 > gy + 1
                        {
                            put(world, x, floor_y - 2, z, "lantern[hanging=true]");
                        }
                    }
                    // Vault ceiling & main upper floor deck
                    put(
                        world,
                        x,
                        floor_y - 1,
                        z,
                        if on_perim { &pal.trim } else { &pal.soffit },
                    );
                    put(
                        world,
                        x,
                        floor_y,
                        z,
                        if on_perim {
                            &pal.base_stone
                        } else {
                            &pal.floor
                        },
                    );
                    fill_blocks += 2;
                }
            }
        }
        "cantilever" => {
            // Rock-anchored rear shear wall + 45° diagonal masonry V-struts supporting projecting deck
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let gy = gmap[((z - z0) * w + (x - x0)) as usize];
                    let drop_here = floor_y - gy;
                    let on_perim = x == x0 || x == x1 || z == z0 || z == z1;
                    if drop_here <= 5 {
                        // Grounded rock-anchored core
                        for y in gy..=floor_y {
                            put(
                                world,
                                x,
                                y,
                                z,
                                if on_perim {
                                    &pal.dark_stone
                                } else {
                                    &pal.base_stone
                                },
                            );
                            fill_blocks += 1;
                        }
                    } else {
                        // Projecting cantilever beam ribs every 5 blocks with stepped 45° corbel underside
                        let is_rib = (x - x0) % 5 == 0 || (z - z0) % 5 == 0;
                        if is_rib {
                            let corbel_d = ((drop_here - 2).clamp(1, 5)).min(floor_y - gy - 1);
                            for k in 1..=corbel_d {
                                put(world, x, floor_y - k, z, &pal.dark_stone);
                                fill_blocks += 1;
                            }
                        }
                        put(world, x, floor_y - 1, z, &pal.trim);
                        put(
                            world,
                            x,
                            floor_y,
                            z,
                            if on_perim {
                                &pal.base_stone
                            } else {
                                &pal.floor
                            },
                        );
                        fill_blocks += 2;
                    }
                }
            }
        }
        "terrace" => {
            // Multi-tier stepped battered retaining terrace with projecting buttresses & molding
            let tiers = (drop / 4).clamp(1, 4);
            for t in (0..tiers).rev() {
                let expand = t; // lower tiers step outward by +1 block per tier!
                let ty_top = floor_y - t * 4;
                let ty_bot = (ty_top - 4).max(min_gy - 1);
                for z in (z0 - expand)..=(z1 + expand) {
                    for x in (x0 - expand)..=(x1 + expand) {
                        let on_edge = x == x0 - expand
                            || x == x1 + expand
                            || z == z0 - expand
                            || z == z1 + expand;
                        let is_corner = (x - (x0 - expand)).abs() <= 1
                            && (z - (z0 - expand)).abs() <= 1
                            || (x - (x1 + expand)).abs() <= 1 && (z - (z0 - expand)).abs() <= 1
                            || (x - (x0 - expand)).abs() <= 1 && (z - (z1 + expand)).abs() <= 1
                            || (x - (x1 + expand)).abs() <= 1 && (z - (z1 + expand)).abs() <= 1;
                        let gy = terrain_ground_y(world, x, z, Some(ty_top))
                            .map(|g| g.0)
                            .unwrap_or(min_gy);
                        if !on_edge && t > 0 {
                            continue;
                        }
                        let y_start = gy.min(ty_bot);
                        for y in y_start..=ty_top {
                            if t == 0 && !on_edge && y < ty_top {
                                continue;
                            }
                            let mat = if y == ty_top && on_edge && t > 0 {
                                &pal.trim
                            } else if is_corner {
                                &pal.dark_stone
                            } else if y == floor_y && !on_edge {
                                &pal.floor
                            } else {
                                &pal.base_stone
                            };
                            put(world, x, y, z, mat);
                            fill_blocks += 1;
                        }
                        // Rhythm buttress piers on outer retaining tiers
                        if on_edge
                            && ((x - x0).abs() % 6 == 0 || (z - z0).abs() % 6 == 0)
                            && ty_top > gy + 2
                        {
                            put(world, x, ty_top, z, &pal.trim);
                        }
                    }
                }
            }
            // Ensure solid top paved floor deck at floor_y
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let on_edge = x == x0 || x == x1 || z == z0 || z == z1;
                    put(
                        world,
                        x,
                        floor_y,
                        z,
                        if on_edge { &pal.trim } else { &pal.floor },
                    );
                }
            }
        }
        "diao" => {
            // 吊 (Diaojiaolou): uphill solid timber-stone anchor + downhill overhanging stilt veranda with angled timber struts!
            let mid_y = (min_gy + max_gy) / 2;
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let gy = gmap[((z - z0) * w + (x - x0)) as usize];
                    let on_edge = x == x0 || x == x1 || z == z0 || z == z1;
                    if gy >= mid_y {
                        for y in gy..=floor_y {
                            if on_edge || y == floor_y {
                                put(
                                    world,
                                    x,
                                    y,
                                    z,
                                    if y == floor_y {
                                        &pal.floor
                                    } else {
                                        &pal.base_stone
                                    },
                                );
                                fill_blocks += 1;
                            }
                        }
                    } else {
                        let is_stilt =
                            ((x - x0) % 4 == 0 || x == x1) && ((z - z0) % 4 == 0 || z == z1);
                        if is_stilt {
                            put(world, x, gy, z, &pal.dark_stone);
                            for y in (gy + 1)..floor_y {
                                put(world, x, y, z, &pal.wood);
                                fill_blocks += 1;
                            }
                            if floor_y - 2 > gy && x < x1 {
                                put(world, x + 1, floor_y - 2, z, &pal.fence);
                                fill_blocks += 1;
                            }
                        }
                        put(world, x, floor_y - 1, z, &pal.soffit);
                        put(
                            world,
                            x,
                            floor_y,
                            z,
                            if on_edge { &pal.trim } else { &pal.floor },
                        );
                        if on_edge {
                            put(world, x, floor_y + 1, z, &pal.fence);
                        }
                        fill_blocks += 2;
                    }
                }
            }
        }
        "po" => {
            // 坡 (Slope-hugging): floor steps smoothly along local ground contour (0 excavation!)
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let gy = gmap[((z - z0) * w + (x - x0)) as usize];
                    let on_edge = x == x0 || x == x1 || z == z0 || z == z1;
                    let deck_y = gy + 1;
                    put(world, x, gy, z, &pal.base_stone);
                    put(
                        world,
                        x,
                        deck_y,
                        z,
                        if on_edge { &pal.trim } else { &pal.floor },
                    );
                    fill_blocks += 2;
                }
            }
        }
        "tuo" => {
            // 拖 (Trailing downhill service plinth): main platform + narrower stepped downhill service apron
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let gy = gmap[((z - z0) * w + (x - x0)) as usize];
                    let is_tail = (z - z0) > (d * 2) / 3;
                    let target_y = if is_tail {
                        (floor_y - 2).max(gy + 1)
                    } else {
                        floor_y
                    };
                    let on_edge = x == x0 || x == x1 || z == z0 || z == z1;
                    if is_tail && (x < x0 + w / 6 || x > x1 - w / 6) {
                        continue;
                    }
                    for y in gy..=target_y {
                        if on_edge || y == target_y {
                            put(
                                world,
                                x,
                                y,
                                z,
                                if y == target_y {
                                    &pal.floor
                                } else {
                                    &pal.base_stone
                                },
                            );
                            fill_blocks += 1;
                        }
                    }
                }
            }
        }
        "suo" => {
            // 梭 (Streamlined ridge-hugging shuttle footprint tapering at both ends)
            let cx = (x0 + x1) as f32 * 0.5;
            let cz = (z0 + z1) as f32 * 0.5;
            let rx = (w as f32 * 0.5).max(2.0);
            let rz = (d as f32 * 0.5).max(2.0);
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let nx = (x as f32 - cx).abs() / rx;
                    let nz = (z as f32 - cz).abs() / rz;
                    if nx + nz * 0.85 > 1.15 {
                        continue;
                    }
                    let gy = gmap[((z - z0) * w + (x - x0)) as usize];
                    let rim = nx + nz * 0.85 > 0.92;
                    for y in gy..=floor_y {
                        if rim || y == floor_y {
                            put(
                                world,
                                x,
                                y,
                                z,
                                if y == floor_y && !rim {
                                    &pal.floor
                                } else {
                                    &pal.base_stone
                                },
                            );
                            fill_blocks += 1;
                        }
                    }
                }
            }
        }
        "kao" => {
            // 靠 (Cliff-backed lean-to): rear solid retaining wall anchored into slope + open front stone arcade
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let gy = gmap[((z - z0) * w + (x - x0)) as usize];
                    let is_back = z <= z0 + 1;
                    let is_front = z >= z1 - 1;
                    if is_back {
                        for y in gy..=(floor_y + 3) {
                            put(world, x, y, z, &pal.dark_stone);
                            fill_blocks += 1;
                        }
                    } else if is_front && ((x - x0) % 4 == 0 || x == x1) {
                        for y in gy..=floor_y {
                            put(world, x, y, z, &pal.pillar);
                            fill_blocks += 1;
                        }
                    }
                    put(
                        world,
                        x,
                        floor_y,
                        z,
                        if is_front { &pal.trim } else { &pal.floor },
                    );
                    fill_blocks += 1;
                }
            }
        }
        "kua" => {
            // 跨 (Spanning bridge/arch across gully or stream): solid stone abutments at opposite banks + parabolic vaulted arch!
            let span_x = w >= d;
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let gy = gmap[((z - z0) * w + (x - x0)) as usize];
                    let (u, total_u) = if span_x { (x - x0, w) } else { (z - z0, d) };
                    let t = ((u as f32 / (total_u.max(1) as f32)) * 2.0 - 1.0).abs(); // 0 center, 1 abutments
                    let edge = if span_x {
                        z == z0 || z == z1
                    } else {
                        x == x0 || x == x1
                    };
                    if t >= 0.72 {
                        // Grounded masonry bank abutments
                        for y in gy..=floor_y {
                            put(
                                world,
                                x,
                                y,
                                z,
                                if edge {
                                    &pal.dark_stone
                                } else {
                                    &pal.base_stone
                                },
                            );
                            fill_blocks += 1;
                        }
                    } else {
                        // Parabolic arch underside clear above stream/gully!
                        let arch_thick = (1.0 + t * t * 4.5).round() as i32;
                        for dy in 1..=arch_thick {
                            if floor_y - dy > gy {
                                put(
                                    world,
                                    x,
                                    floor_y - dy,
                                    z,
                                    if edge {
                                        &pal.dark_stone
                                    } else {
                                        &pal.base_stone
                                    },
                                );
                                fill_blocks += 1;
                            }
                        }
                    }
                    put(
                        world,
                        x,
                        floor_y,
                        z,
                        if edge { &pal.trim } else { &pal.floor },
                    );
                    if edge {
                        put(world, x, floor_y + 1, z, &wall_for(&pal.trim));
                    }
                    fill_blocks += 1;
                }
            }
        }
        "fen" => {
            // 分 (Split twin terraces): preserves a central natural rock/water corridor untouched between two pavilions!
            let mid_x = (x0 + x1) / 2;
            let gap_half = (w / 8).clamp(1, 3);
            for z in z0..=z1 {
                for x in x0..=x1 {
                    if (x - mid_x).abs() <= gap_half {
                        continue; // Leave central natural drainage/boulder corridor intact!
                    }
                    let gy = gmap[((z - z0) * w + (x - x0)) as usize];
                    let side_y = if x < mid_x {
                        floor_y
                    } else {
                        (floor_y - 2).max(gy + 1)
                    };
                    let edge = x == x0
                        || x == x1
                        || z == z0
                        || z == z1
                        || (x - mid_x).abs() == gap_half + 1;
                    for y in gy..=side_y {
                        if edge || y == side_y {
                            put(
                                world,
                                x,
                                y,
                                z,
                                if y == side_y {
                                    &pal.floor
                                } else {
                                    &pal.base_stone
                                },
                            );
                            fill_blocks += 1;
                        }
                    }
                }
            }
        }
        "lian" => {
            // 联 (Linked multi-level platforms joined by a stepped stone bridge gallery)
            let mid_x = (x0 + x1) / 2;
            let mid_z = (z0 + z1) / 2;
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let gy = gmap[((z - z0) * w + (x - x0)) as usize];
                    let in_link = (x - mid_x).abs() <= 2 && (z - mid_z).abs() <= 2;
                    let is_west = x < mid_x - 2;
                    let is_east = x > mid_x + 2;
                    if !in_link && !is_west && !is_east {
                        continue;
                    }
                    let ty = if is_west {
                        floor_y
                    } else if is_east {
                        (floor_y - 2).max(min_gy + 1)
                    } else {
                        floor_y - 1
                    };
                    let edge = x == x0 || x == x1 || z == z0 || z == z1 || in_link;
                    for y in gy..=ty {
                        if edge || y == ty {
                            put(
                                world,
                                x,
                                y,
                                z,
                                if y == ty { &pal.floor } else { &pal.base_stone },
                            );
                            fill_blocks += 1;
                        }
                    }
                }
            }
        }
        "zhuan" => {
            // 转 (L-shaped contour-turning foundation wrapping around a slope corner)
            let cut_x = x0 + (w * 55) / 100;
            let cut_z = z0 + (d * 55) / 100;
            for z in z0..=z1 {
                for x in x0..=x1 {
                    if x > cut_x && z > cut_z {
                        continue; // Open corner terrace / contour wrap
                    }
                    let gy = gmap[((z - z0) * w + (x - x0)) as usize];
                    let edge = x == x0 || x == x1 || z == z0 || z == z1 || x == cut_x || z == cut_z;
                    for y in gy..=floor_y {
                        if edge || y == floor_y {
                            put(
                                world,
                                x,
                                y,
                                z,
                                if y == floor_y {
                                    &pal.floor
                                } else {
                                    &pal.base_stone
                                },
                            );
                            fill_blocks += 1;
                        }
                    }
                }
            }
        }
        "zuan" => {
            // 钻 (Earth-sheltered semi-subterranean cave/vault embedded into hillside with arched retaining facade)
            let vault_h = 5;
            let cave_y = (min_gy + 1).min(floor_y - 2);
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let edge = x == x0 || x == x1 || z == z0 || z == z1;
                    put(world, x, cave_y, z, &pal.floor);
                    fill_blocks += 1;
                    for y in (cave_y + 1)..=(cave_y + vault_h) {
                        let is_arch_open =
                            z == z1 && (x - (x0 + x1) / 2).abs() <= 2 && y <= cave_y + 3;
                        if is_arch_open {
                            put(world, x, y, z, "air");
                        } else if edge || y == cave_y + vault_h {
                            put(world, x, y, z, &pal.base_stone);
                            fill_blocks += 1;
                        } else {
                            put(world, x, y, z, "air");
                            cut_blocks += 1;
                        }
                    }
                }
            }
        }
        "tui" => {
            // 退 (Receding setback terraces stepping gracefully along the hillside with planted roof ledges)
            let tiers = 3i32;
            for t in 0..tiers {
                let tz0 = z0 + (t * d) / tiers;
                let tz1 = if t == tiers - 1 {
                    z1
                } else {
                    z0 + ((t + 1) * d) / tiers - 1
                };
                let mut tier_max_g = i32::MIN;
                for z in tz0..=tz1 {
                    for x in x0..=x1 {
                        tier_max_g = tier_max_g.max(gmap[((z - z0) * w + (x - x0)) as usize]);
                    }
                }
                let ty = (floor_y - t * 2).max(tier_max_g + 1);
                for z in tz0..=tz1 {
                    for x in x0..=x1 {
                        let gy = gmap[((z - z0) * w + (x - x0)) as usize];
                        let edge = x == x0 || x == x1 || z == tz0 || z == tz1;
                        for y in gy.min(ty)..=ty {
                            if edge || y == ty {
                                put(
                                    world,
                                    x,
                                    y,
                                    z,
                                    if y == ty && !edge {
                                        &pal.floor
                                    } else {
                                        &pal.base_stone
                                    },
                                );
                                fill_blocks += 1;
                            }
                        }
                        if z == tz1 && (x - x0) % 3 == 1 {
                            put(world, x, ty + 1, z, "azalea_leaves[persistent=true]");
                        }
                    }
                }
            }
        }
        "rang" => {
            // 让 (Yielding cutaway deck): preserves any natural rock/tree/boulder protruding above `floor_y - 1` untouched!
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let gy = gmap[((z - z0) * w + (x - x0)) as usize];
                    if gy >= floor_y {
                        // Yield to existing landform! Frame politely with low stone border
                        put(world, x, gy, z, &pal.base_stone);
                        continue;
                    }
                    let edge = x == x0 || x == x1 || z == z0 || z == z1;
                    if edge && ((x - x0) % 4 == 0 || (z - z0) % 4 == 0) {
                        for y in gy..floor_y {
                            put(world, x, y, z, &pal.wood);
                            fill_blocks += 1;
                        }
                    }
                    put(
                        world,
                        x,
                        floor_y,
                        z,
                        if edge { &pal.trim } else { &pal.floor },
                    );
                    fill_blocks += 1;
                }
            }
        }
        "pa" => {
            // 爬 (Hillside climbing cascade): stepped modular platforms climbing directly up the slope!
            let steps = (drop / 3).clamp(2, 5);
            for s in 0..steps {
                let sz0 = z0 + (s * d) / steps;
                let sz1 = if s == steps - 1 {
                    z1
                } else {
                    z0 + ((s + 1) * d) / steps - 1
                };
                let avg_g: i32 = {
                    let mut sum = 0i32;
                    let mut cnt = 0i32;
                    for z in sz0..=sz1 {
                        for x in x0..=x1 {
                            sum += gmap[((z - z0) * w + (x - x0)) as usize];
                            cnt += 1;
                        }
                    }
                    sum / cnt.max(1)
                };
                let sy = avg_g + 2;
                for z in sz0..=sz1 {
                    for x in x0..=x1 {
                        let gy = gmap[((z - z0) * w + (x - x0)) as usize];
                        let edge = x == x0 || x == x1 || z == sz0 || z == sz1;
                        for y in gy..=sy {
                            if edge || y == sy {
                                put(
                                    world,
                                    x,
                                    y,
                                    z,
                                    if y == sy { &pal.floor } else { &pal.base_stone },
                                );
                                fill_blocks += 1;
                            }
                        }
                    }
                }
            }
        }
        _ => {
            // "plinth" (tai): battered masonry podium with stepped water-table & corner quoins
            for z in (z0 - 1)..=(z1 + 1) {
                for x in (x0 - 1)..=(x1 + 1) {
                    let outer_ring = x < x0 || x > x1 || z < z0 || z > z1;
                    let on_edge = x == x0 || x == x1 || z == z0 || z == z1;
                    let gy = terrain_ground_y(world, x, z, Some(floor_y))
                        .map(|g| g.0)
                        .unwrap_or(min_gy);
                    if outer_ring {
                        // Battered skirt along bottom 1..2 layers
                        let skirt_top = (floor_y - 1).min(gy + 2);
                        for y in gy..=skirt_top {
                            put(world, x, y, z, &pal.dark_stone);
                            fill_blocks += 1;
                        }
                        if skirt_top == floor_y - 1 {
                            put(world, x, floor_y - 1, z, &slab_for(&pal.trim, "bottom"));
                        }
                    } else {
                        for y in gy..=floor_y {
                            if !on_edge && y < floor_y {
                                continue;
                            }
                            let is_corner = (x == x0 || x == x1) && (z == z0 || z == z1);
                            let mat = if is_corner {
                                &pal.dark_stone
                            } else if y == floor_y && !on_edge {
                                &pal.floor
                            } else if y == floor_y {
                                &pal.trim
                            } else {
                                &pal.base_stone
                            };
                            put(world, x, y, z, mat);
                            fill_blocks += 1;
                        }
                    }
                }
            }
        }
    }

    let cut_fill_ratio_pct =
        (((cut_blocks + fill_blocks) as f64 / orig_terrain_vol as f64) * 1000.0).round() / 10.0;
    let excessive_alteration = cut_fill_ratio_pct > max_cut_fill_pct as f64;
    let drainage = check_drainage_bfs(world, x0, z0, x1, z1, floor_y, 20);
    let auto_drain = j_bool(args, "auto_drain", false);
    let mut drain_carved_blocks = 0usize;
    if auto_drain && !drainage["passed"].as_bool().unwrap_or(true) {
        drain_carved_blocks = carve_perimeter_drain(world, x0, z0, x1, z1, floor_y, "S");
    }

    json!({
        "kind": "site_grounding",
        "technique": tech,
        "gate_switched_from": gate_switched_from,
        "slope_zone": slope_zone,
        "slope_pct": (slope_pct * 10.0).round() / 10.0,
        "footprint_xz": [x0, z0, x1, z1],
        "terrain_y_range": [min_gy, max_gy],
        "floor_y": floor_y,
        "max_drop_blocks": drop,
        "earthwork": {
            "cut_blocks": cut_blocks,
            "fill_blocks": fill_blocks,
            "max_cut_height": max_cut_height,
            "cut_fill_ratio_pct": cut_fill_ratio_pct,
            "max_allowed_ratio_pct": max_cut_fill_pct,
            "excessive_terrain_alteration": excessive_alteration,
            "zero_flat_cement_pedestal": true
        },
        "drainage": drainage,
        "drain_carved_blocks": drain_carved_blocks
    })
}
