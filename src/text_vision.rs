//! Text-Native Spatial Feedback & Architectural Linter for Ouranix.
//!
//! Designed as a zero-overhead win-win for BOTH:
//!   1. Pure-text (non-multimodal) LLMs: gives deterministic ASCII orthographic facades +
//!      relief-depth maps + floorplan slices (`preset="ascii_views"`) and a compiler-style
//!      architectural QA report (`mode="text_audit"`) with exact `[x,y,z]` fix coordinates.
//!   2. Multimodal (vision) LLMs: `text_audit` acts as a microscopic bug catcher (floating
//!      lanterns, foundation gaps, reversed trapdoors, stair head-bumps, unreachable rooms,
//!      flat facades) while `ascii_views` stays strictly opt-in so regular PNG renders incur
//!      ZERO extra context tokens.

use crate::palette::BlockShape;
use crate::world::World;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

fn j_i32(v: &Value, k: &str, def: i32) -> i32 {
    v.get(k)
        .and_then(|x| x.as_i64())
        .map(|x| x as i32)
        .unwrap_or(def)
}

fn j_bool(v: &Value, k: &str, def: bool) -> bool {
    v.get(k).and_then(|x| x.as_bool()).unwrap_or(def)
}

/// Resolve query bounds from `bounds: [x0,y0,z0,x1,y1,z1]` or `x0..z1` or tight world bounds.
pub fn resolve_query_bounds(world: &World, args: &Value) -> Result<[i32; 6], String> {
    if let Some(arr) = args.get("bounds").and_then(|v| v.as_array())
        && arr.len() == 6
    {
        let x0 = arr[0].as_i64().unwrap_or(0) as i32;
        let y0 = arr[1].as_i64().unwrap_or(0) as i32;
        let z0 = arr[2].as_i64().unwrap_or(0) as i32;
        let x1 = arr[3].as_i64().unwrap_or(0) as i32;
        let y1 = arr[4].as_i64().unwrap_or(0) as i32;
        let z1 = arr[5].as_i64().unwrap_or(0) as i32;
        return Ok([
            x0.min(x1),
            y0.min(y1),
            z0.min(z1),
            x0.max(x1),
            y0.max(y1),
            z0.max(z1),
        ]);
    }
    if args.get("x0").is_some() && args.get("x1").is_some() {
        let x0 = j_i32(args, "x0", 0);
        let y0 = j_i32(args, "y0", world.min_y_limit);
        let z0 = j_i32(args, "z0", 0);
        let x1 = j_i32(args, "x1", x0);
        let y1 = j_i32(args, "y1", world.max_y_limit);
        let z1 = j_i32(args, "z1", z0);
        return Ok([
            x0.min(x1),
            y0.min(y1),
            z0.min(z1),
            x0.max(x1),
            y0.max(y1),
            z0.max(z1),
        ]);
    }
    if let Some(b) = world.info().bounds {
        return Ok([b.min_x, b.min_y, b.min_z, b.max_x, b.max_y, b.max_z]);
    }
    Err("World is empty; nothing to inspect or render".to_string())
}

type OccupiedRegionScan = ([i32; 6], usize, usize, HashMap<String, usize>);

/// Find tight occupied non-air bounds inside `[xa..=xb, ya..=yb, za..=zb]` plus material histogram.
fn scan_occupied(world: &World, q: [i32; 6]) -> Option<OccupiedRegionScan> {
    let [xa, ya, za, xb, yb, zb] = q;
    let cx0 = xa.div_euclid(16);
    let cx1 = xb.div_euclid(16);
    let cz0 = za.div_euclid(16);
    let cz1 = zb.div_euclid(16);
    let sy0 = ya.div_euclid(16);
    let sy1 = yb.div_euclid(16);

    let (mut ox0, mut ox1) = (i32::MAX, i32::MIN);
    let (mut oy0, mut oy1) = (i32::MAX, i32::MIN);
    let (mut oz0, mut oz1) = (i32::MAX, i32::MIN);
    let mut non_air = 0usize;
    let mut sub_voxel = 0usize;
    let mut counts: HashMap<String, usize> = HashMap::new();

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
                        non_air += 1;
                        ox0 = ox0.min(wx);
                        ox1 = ox1.max(wx);
                        oy0 = oy0.min(wy);
                        oy1 = oy1.max(wy);
                        oz0 = oz0.min(wz);
                        oz1 = oz1.max(wz);
                        let vis = world.palette.vis(gid);
                        if !vis.is_full_cube && !vis.is_water && vis.base_name != "lava" {
                            sub_voxel += 1;
                        }
                        *counts.entry(vis.base_name.clone()).or_insert(0) += 1;
                    }
                }
            }
        }
    }

    if non_air == 0 {
        None
    } else {
        Some(([ox0, oy0, oz0, ox1, oy1, oz1], non_air, sub_voxel, counts))
    }
}

fn is_glazing_or_opening_block(base: &str) -> bool {
    base.contains("glass")
        || base.contains("bars")
        || base.contains("fence")
        || base.contains("grate")
        || base.contains("lattice")
        || base.ends_with("_door")
        || base.ends_with("_trapdoor")
}

fn is_foliage_or_ground_cover(base: &str) -> bool {
    base.ends_with("_leaves")
        || base == "grass_block"
        || base == "dirt"
        || base == "coarse_dirt"
        || base == "podzol"
        || base == "mycelium"
        || base == "short_grass"
        || base == "tall_grass"
        || base == "fern"
        || base == "vine"
        || base == "water"
        || base == "lava"
        || base == "snow"
}

fn is_passable_headspace(world: &World, x: i32, y: i32, z: i32) -> bool {
    let id = world.get_id(x, y, z);
    if id == 0 {
        return true;
    }
    let vis = world.palette.vis(id);
    matches!(
        vis.shape,
        BlockShape::Torch
            | BlockShape::WallTorch { .. }
            | BlockShape::WallFlat { .. }
            | BlockShape::Sign { .. }
            | BlockShape::Banner { .. }
            | BlockShape::PressurePlate
            | BlockShape::Carpet
            | BlockShape::CrossPlant
            | BlockShape::Door { .. }
    )
}

#[derive(Debug, Clone)]
struct FacadeAudit {
    side: &'static str,
    width: i32,
    wall_height: i32,
    relief_std: f64,
    depth_layers: usize,
    window_ratio_pct: f64,
    symmetry_pct: f64,
    asymmetry_samples: Vec<[i32; 3]>,
    flags: Vec<&'static str>,
}

impl FacadeAudit {
    fn to_json(&self) -> Value {
        json!({
            "side": self.side,
            "width": self.width,
            "wall_height": self.wall_height,
            "relief_std": (self.relief_std * 100.0).round() / 100.0,
            "depth_layers": self.depth_layers,
            "window_ratio_pct": (self.window_ratio_pct * 10.0).round() / 10.0,
            "symmetry_pct": (self.symmetry_pct * 10.0).round() / 10.0,
            "asymmetry_samples": self.asymmetry_samples,
            "flags": self.flags,
        })
    }
}

/// Analyze all 4 cardinal facades (relief depth std-dev, depth layers, glazing %, symmetry %).
fn analyze_facades(world: &World, occ: [i32; 6]) -> (i32, i32, Vec<FacadeAudit>) {
    let [ox0, oy0, oz0, ox1, oy1, oz1] = occ;
    let w = ox1 - ox0 + 1;
    let h = oy1 - oy0 + 1;
    let d = oz1 - oz0 + 1;

    // Auto-estimate wall vertical band so narrow spires/roof peaks don't distort wall glazing/relief metrics
    let step_x = (w / 48).max(1);
    let step_z = (d / 48).max(1);
    let mut y_counts = vec![0usize; h as usize];
    let mut max_row = 0usize;
    for yi in 0..h {
        let wy = oy0 + yi;
        let mut cnt = 0usize;
        let mut wz = oz0;
        while wz <= oz1 {
            let mut wx = ox0;
            while wx <= ox1 {
                let id = world.get_id(wx, wy, wz);
                if id != 0 && !is_foliage_or_ground_cover(&world.palette.vis(id).base_name) {
                    cnt += 1;
                }
                wx += step_x;
            }
            wz += step_z;
        }
        y_counts[yi as usize] = cnt;
        max_row = max_row.max(cnt);
    }

    let wall_y0 = if h >= 4 { oy0 + 1 } else { oy0 };
    let thresh = ((max_row as f64) * 0.30).ceil() as usize;
    let mut wall_y1 = oy1;
    if thresh > 0 {
        for yi in (0..h).rev() {
            if y_counts[yi as usize] >= thresh {
                wall_y1 = (oy0 + yi).max(wall_y0);
                break;
            }
        }
    }
    let wall_h = (wall_y1 - wall_y0 + 1).max(1);

    let sides: [(&'static str, i32, i32); 4] = [
        ("north_-z", w, d),
        ("south_+z", w, d),
        ("west_-x", d, w),
        ("east_+x", d, w),
    ];

    let mut out = Vec::with_capacity(4);
    for (side_name, span_u, span_perp) in sides {
        let max_probe = (span_perp / 2).clamp(1, 16);
        let u_step = (span_u / 64).max(1);
        let y_step = (wall_h / 40).max(1);
        let cols = ((span_u + u_step - 1) / u_step) as usize;
        let rows = ((wall_h + y_step - 1) / y_step) as usize;

        // cell = Some((inward_depth, is_window, world_coord))
        let mut grid: Vec<Option<(i32, bool, [i32; 3])>> = vec![None; cols * rows];
        let mut depth_hist: HashMap<i32, usize> = HashMap::new();
        let mut depths: Vec<f64> = Vec::new();
        let mut win_cells = 0usize;

        for ri in 0..rows {
            let wy = (wall_y0 + ri as i32 * y_step).min(wall_y1);
            for ci in 0..cols {
                let u_off = (ci as i32 * u_step).min(span_u - 1);
                let mut hit: Option<(i32, bool, [i32; 3])> = None;
                for dep in 0..max_probe {
                    let (wx, wz) = match side_name {
                        "north_-z" => (ox0 + u_off, oz0 + dep),
                        "south_+z" => (ox1 - u_off, oz1 - dep),
                        "west_-x" => (ox0 + dep, oz1 - u_off),
                        _ => (ox1 - dep, oz0 + u_off), // east_+x
                    };
                    let id = world.get_id(wx, wy, wz);
                    if id == 0 {
                        continue;
                    }
                    let vis = world.palette.vis(id);
                    if vis.is_water || vis.base_name == "lava" || vis.base_name.ends_with("_leaves")
                    {
                        continue;
                    }
                    let is_win = is_glazing_or_opening_block(&vis.base_name);
                    hit = Some((dep, is_win, [wx, wy, wz]));
                    break;
                }
                if let Some((dep, is_win, coord)) = hit {
                    grid[ri * cols + ci] = Some((dep, is_win, coord));
                    *depth_hist.entry(dep).or_insert(0) += 1;
                    depths.push(dep as f64);
                    if is_win {
                        win_cells += 1;
                    }
                }
            }
        }

        let covered = depths.len();
        let relief_std = if covered >= 2 {
            let mean = depths.iter().sum::<f64>() / covered as f64;
            let var = depths.iter().map(|&v| (v - mean) * (v - mean)).sum::<f64>() / covered as f64;
            var.sqrt()
        } else {
            0.0
        };
        let layer_min_cells = ((covered as f64) * 0.05).ceil().max(2.0) as usize;
        let depth_layers = depth_hist
            .values()
            .filter(|&&c| c >= layer_min_cells)
            .count();
        let window_ratio_pct = if covered > 0 {
            (win_cells as f64 / covered as f64) * 100.0
        } else {
            0.0
        };

        // Left-right symmetry score across the wall band
        let mut sym_total = 0usize;
        let mut sym_match = 0usize;
        let mut asym_samples: Vec<[i32; 3]> = Vec::new();
        for ri in 0..rows {
            for ci in 0..(cols / 2) {
                let opp = cols - 1 - ci;
                let a = grid[ri * cols + ci];
                let b = grid[ri * cols + opp];
                if a.is_none() && b.is_none() {
                    continue;
                }
                sym_total += 1;
                match (a, b) {
                    (Some((da, wa, _)), Some((db, wb, _))) if (da - db).abs() <= 1 && wa == wb => {
                        sym_match += 1;
                    }
                    (Some((_, _, ca)), _) => {
                        if asym_samples.len() < 4 {
                            asym_samples.push(ca);
                        }
                    }
                    (_, Some((_, _, cb))) if asym_samples.len() < 4 => {
                        asym_samples.push(cb);
                    }
                    _ => {}
                }
            }
        }
        let symmetry_pct = if sym_total > 0 {
            (sym_match as f64 / sym_total as f64) * 100.0
        } else {
            100.0
        };

        let mut flags = Vec::new();
        if span_u >= 7 && wall_h >= 4 && covered >= 16 && relief_std < 0.35 && depth_layers <= 1 {
            flags.push("FLAT_FACADE");
        }
        if span_u >= 7 && wall_h >= 5 && covered >= 24 && window_ratio_pct < 1.5 {
            flags.push("BLIND_WALL");
        }
        if covered >= 24 && window_ratio_pct > 68.0 {
            flags.push("GLASS_BOX");
        }

        out.push(FacadeAudit {
            side: side_name,
            width: span_u,
            wall_height: wall_h,
            relief_std,
            depth_layers,
            window_ratio_pct,
            symmetry_pct,
            asymmetry_samples: asym_samples,
            flags,
        });
    }

    (wall_y0, wall_y1, out)
}

/// Detect structural wall/pillar bottom blocks hovering 1..3 blocks over air (foundation gaps)
/// AND walkable staircase head-bump spots (`bottom stair` with passable `y+1` but solid `y+2`).
fn scan_foundation_and_headbumps(
    world: &World,
    occ: [i32; 6],
) -> (usize, Vec<[i32; 3]>, usize, Vec<[i32; 3]>) {
    let [ox0, oy0, oz0, ox1, oy1, oz1] = occ;
    let cx0 = ox0.div_euclid(16);
    let cx1 = ox1.div_euclid(16);
    let cz0 = oz0.div_euclid(16);
    let cz1 = oz1.div_euclid(16);
    let sy0 = oy0.div_euclid(16);
    let sy1 = oy1.div_euclid(16);

    let mut foundation_total = 0usize;
    let mut foundation_samples: Vec<[i32; 3]> = Vec::new();
    let mut headbump_total = 0usize;
    let mut headbump_samples: Vec<[i32; 3]> = Vec::new();

    let mut scanned = 0usize;
    const MAX_SCAN: usize = 450_000;

    'outer: for (&(cx, cz), col) in &world.chunks {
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
                if wy < oy0 || wy > oy1 {
                    continue;
                }
                for lz in 0..16 {
                    let wz = bz0 + lz as i32;
                    if wz < oz0 || wz > oz1 {
                        continue;
                    }
                    for lx in 0..16 {
                        let wx = bx0 + lx as i32;
                        if wx < ox0 || wx > ox1 {
                            continue;
                        }
                        let gid = sec.get(lx, ly, lz);
                        if gid == 0 {
                            continue;
                        }
                        scanned += 1;
                        if scanned > MAX_SCAN {
                            break 'outer;
                        }
                        let vis = world.palette.vis(gid);

                        // 1. Foundation gap: solid structural wall/pillar block near base (oy0+1..=oy0+3)
                        //    that has air below AND another solid wall/pillar directly above (not roof eaves or canopy!)
                        if wy > oy0
                            && wy <= oy0 + 3
                            && vis.is_full_cube
                            && !is_foliage_or_ground_cover(&vis.base_name)
                        {
                            let below = world.get_id(wx, wy - 1, wz);
                            if below == 0 {
                                let above = world.get_id(wx, wy + 1, wz);
                                if above != 0 && world.palette.vis(above).is_full_cube {
                                    // Confirm this isn't an intentional doorway/arch lintel:
                                    // an arch lintel has air at y-1 AND y-2 with a solid floor beneath;
                                    // a foundation gap has air all the way down to oy0!
                                    let mut supported_within_3 = false;
                                    for dy in 2..=3 {
                                        if wy - dy >= oy0 && world.get_id(wx, wy - dy, wz) != 0 {
                                            supported_within_3 = true;
                                            break;
                                        }
                                    }
                                    if !supported_within_3 {
                                        foundation_total += 1;
                                        if foundation_samples.len() < 12 {
                                            foundation_samples.push([wx, wy, wz]);
                                        }
                                    }
                                }
                            }
                        }

                        // 2. Walkable Stair Head-Bump: bottom-half stair where player steps onto it
                        //    (`y+1` is passable) but `y+2` is a solid full block (headroom < 2 above stair!)
                        if let BlockShape::Stair { top: false, .. } = vis.shape {
                            let above1_pass = is_passable_headspace(world, wx, wy + 1, wz);
                            let above2_id = world.get_id(wx, wy + 2, wz);
                            if above1_pass
                                && above2_id != 0
                                && world.palette.vis(above2_id).is_full_cube
                            {
                                // Only count stairs that look like walkable steps (have an adjacent stair or floor)
                                let has_walk_adj =
                                    [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dz)| {
                                        let nid = world.get_id(wx + dx, wy, wz + dz);
                                        let nid_lo = world.get_id(wx + dx, wy - 1, wz + dz);
                                        let nid_hi = world.get_id(wx + dx, wy + 1, wz + dz);
                                        matches!(
                                            world.palette.vis(nid).shape,
                                            BlockShape::Stair { top: false, .. }
                                        ) || matches!(
                                            world.palette.vis(nid_lo).shape,
                                            BlockShape::Stair { top: false, .. }
                                        ) || matches!(
                                            world.palette.vis(nid_hi).shape,
                                            BlockShape::Stair { top: false, .. }
                                        ) || (nid_lo != 0
                                            && world.palette.vis(nid_lo).is_full_cube
                                            && is_passable_headspace(world, wx + dx, wy, wz + dz))
                                    });
                                if has_walk_adj {
                                    headbump_total += 1;
                                    if headbump_samples.len() < 12 {
                                        headbump_samples.push([wx, wy, wz]);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    (
        foundation_total,
        foundation_samples,
        headbump_total,
        headbump_samples,
    )
}

/// Unified, read-only Architectural Quality Compiler (`ouranix_inspect_region(mode="text_audit")`).
/// Combines micro-architecture lint, floating cluster detection, 4-facade relief/glazing/symmetry,
/// foundation gaps, stair head-bumps, interior walkability, and material balance into ONE compact
/// prioritized fix list with exact `[x,y,z]` coordinates.
pub fn run_text_audit(world: &mut World, args: &Value) -> Result<Value, String> {
    let q = resolve_query_bounds(world, args)?;
    let (occ, non_air, sub_voxel, counts) = scan_occupied(world, q)
        .ok_or_else(|| "No non-air blocks found in query bounds".to_string())?;
    let [ox0, oy0, oz0, ox1, oy1, oz1] = occ;
    let w = ox1 - ox0 + 1;
    let h = oy1 - oy0 + 1;
    let d = oz1 - oz0 + 1;

    // 1. Material balance (60/30/10 sanity check)
    let mut sorted_mats: Vec<(String, usize)> = counts.into_iter().collect();
    sorted_mats.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let top_mats: Vec<Value> = sorted_mats
        .iter()
        .take(6)
        .map(|(k, c)| {
            let pct = ((*c as f64 / non_air as f64) * 1000.0).round() / 10.0;
            json!({ "block": k, "count": c, "pct": pct })
        })
        .collect();
    let top1_pct = sorted_mats
        .first()
        .map(|(_, c)| *c as f64 * 100.0 / non_air as f64)
        .unwrap_or(0.0);
    let top3_pct: f64 = sorted_mats
        .iter()
        .take(3)
        .map(|(_, c)| *c as f64 * 100.0 / non_air as f64)
        .sum();
    let sub_voxel_pct = ((sub_voxel as f64 / non_air as f64) * 1000.0).round() / 10.0;

    // 2. 4-Facade Relief, Glazing & Symmetry Audit
    let (wall_y0, wall_y1, facades) = analyze_facades(world, occ);

    // 3. Foundation Gaps & Stair Head-Bumps
    let (
        foundation_gap_count,
        foundation_gap_samples,
        stair_headbump_count,
        stair_headbump_samples,
    ) = scan_foundation_and_headbumps(world, occ);

    // 4. Reuse existing `audit_micro` (100% read-only)
    let micro_args = json!({ "mode": "audit_micro", "bounds": occ });
    let micro_res = crate::ops_geom::op_inspect_region(world, &micro_args)
        .map(|(v, _)| v)
        .unwrap_or_else(|_| json!({}));

    // 5. Reuse existing `audit_floating` (read-only, auto_remove_max_size=0) if volume is reasonable
    let float_res = if non_air <= 250_000 {
        let f_args = json!({
            "mode": "audit_floating",
            "bounds": occ,
            "auto_remove_max_size": 0,
            "largest_is_grounded": j_bool(args, "largest_is_grounded", true)
        });
        crate::ops_geom::op_inspect_region(world, &f_args)
            .map(|(v, _)| v)
            .ok()
    } else {
        None
    };

    // 6. Reuse existing `interior::analyze_interior` when build fits standard building scale
    let interior_summary = if w <= 160 && h <= 160 && d <= 160 {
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
        crate::interior::analyze_interior(world, occ, walk_start, 16).ok().map(|rep| {
            let unreachable: Vec<[i32; 3]> = rep
                .rooms
                .iter()
                .filter(|r| !r.reachable_by_player)
                .take(6)
                .map(|r| [r.camera_eye[0].round() as i32, r.floor_y, r.camera_eye[2].round() as i32])
                .collect();
            let dark_rooms: Vec<[i32; 3]> = rep
                .rooms
                .iter()
                .filter(|r| r.flags.iter().any(|f| f == "dark"))
                .take(6)
                .map(|r| [r.camera_eye[0].round() as i32, r.floor_y, r.camera_eye[2].round() as i32])
                .collect();
            let bare_rooms: Vec<usize> = rep
                .rooms
                .iter()
                .filter(|r| r.flags.iter().any(|f| f == "bare_shell"))
                .map(|r| r.room_id)
                .collect();
            let low_headroom_rooms: Vec<Value> = rep
                .rooms
                .iter()
                .filter(|r| r.min_headroom < 2)
                .take(6)
                .map(|r| json!({ "room_id": r.room_id, "min_headroom": r.min_headroom, "pos": [r.camera_eye[0].round() as i32, r.floor_y, r.camera_eye[2].round() as i32] }))
                .collect();
            json!({
                "rooms_found": rep.rooms.len(),
                "reachable_rooms": rep.rooms.iter().filter(|r| r.reachable_by_player).count(),
                "unreachable_room_coords": unreachable,
                "dark_room_coords": dark_rooms,
                "bare_shell_room_ids": bare_rooms,
                "low_headroom_rooms": low_headroom_rooms,
                "doorway_clearance_issues": rep.doorway_clearance_issues.iter().take(6).cloned().collect::<Vec<_>>(),
                "hollow_shafts": rep.hollow_shafts.iter().take(4).cloned().collect::<Vec<_>>(),
                "walkable_cells_reached": rep.walkable_cells_reached
            })
        })
    } else {
        None
    };

    // 7. Compute compact prioritized `fixes` checklist & overall architectural QA score (0..100)
    let mut score: i32 = 100;
    let mut fixes: Vec<Value> = Vec::new();

    let push_fix = |fixes: &mut Vec<Value>,
                    severity: &str,
                    code: &str,
                    msg: String,
                    coords: Value,
                    tool: &str| {
        if fixes.len() < 15 {
            fixes.push(json!({
                "severity": severity,
                "code": code,
                "msg": msg,
                "sample_coords": coords,
                "suggested_tool": tool
            }));
        }
    };

    let extract_positions = |arr_val: Option<&Value>, max_n: usize| -> Vec<Value> {
        arr_val
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .take(max_n)
                    .filter_map(|item| item.get("pos").cloned())
                    .collect()
            })
            .unwrap_or_default()
    };

    if let Some(ref fl) = float_res {
        let fc = fl
            .get("floating_clusters")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as usize;
        let fv = fl
            .get("floating_voxels")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as usize;
        if fc > 0 {
            score -= ((fc as i32) * 4).min(18);
            let sample_bboxes: Vec<Value> = fl
                .get("clusters")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .take(6)
                        .filter_map(|c| c.get("bbox").cloned())
                        .collect()
                })
                .unwrap_or_default();
            push_fix(
                &mut fixes,
                "error",
                "FLOATING_DEBRIS",
                format!("{} detached floating cluster(s) ({} blocks)", fc, fv),
                json!(sample_bboxes),
                "ouranix_inspect_region(mode='audit_floating', auto_remove_max_size=12)",
            );
        }
    }

    if foundation_gap_count > 0 {
        score -= ((foundation_gap_count as i32) * 2).min(14);
        push_fix(
            &mut fixes,
            "error",
            "FOUNDATION_GAP",
            format!(
                "{} base wall/pillar column(s) hover over air — extend foundation down to ground",
                foundation_gap_count
            ),
            json!(foundation_gap_samples.iter().take(6).collect::<Vec<_>>()),
            "ouranix_fill_box",
        );
    }

    let inc_doors = micro_res
        .get("incomplete_doors")
        .and_then(|v| v.as_array())
        .map_or(0, |a| a.len());
    if inc_doors > 0 {
        score -= ((inc_doors as i32) * 5).min(15);
        push_fix(
            &mut fixes,
            "error",
            "INCOMPLETE_DOOR",
            format!(
                "{} door block(s) missing matching upper/lower half",
                inc_doors
            ),
            json!(extract_positions(micro_res.get("incomplete_doors"), 6)),
            "ouranix_set_blocks",
        );
    }

    let inc_beds = micro_res
        .get("incomplete_beds")
        .and_then(|v| v.as_array())
        .map_or(0, |a| a.len());
    if inc_beds > 0 {
        score -= ((inc_beds as i32) * 4).min(12);
        push_fix(
            &mut fixes,
            "error",
            "INCOMPLETE_BED",
            format!("{} bed block(s) missing head/foot partner", inc_beds),
            json!(extract_positions(micro_res.get("incomplete_beds"), 6)),
            "ouranix_set_blocks",
        );
    }

    let unsup_decor = micro_res
        .get("unsupported_decor")
        .and_then(|v| v.as_array())
        .map_or(0, |a| a.len());
    if unsup_decor > 0 {
        score -= ((unsup_decor as i32) * 2).min(12);
        push_fix(
            &mut fixes,
            "warn",
            "UNSUPPORTED_DECOR",
            format!(
                "{} lantern/torch/sign/pot/wall-decor block(s) missing support block",
                unsup_decor
            ),
            json!(extract_positions(micro_res.get("unsupported_decor"), 6)),
            "ouranix_set_blocks",
        );
    }

    let float_trap = micro_res
        .get("floating_open_trapdoors")
        .and_then(|v| v.as_array())
        .map_or(0, |a| a.len());
    if float_trap > 0 {
        score -= ((float_trap as i32) * 2).min(10);
        push_fix(
            &mut fixes,
            "warn",
            "REVERSED_OR_FLOATING_TRAPDOOR",
            format!(
                "{} open trapdoor(s) floating or facing backwards against hinge wall",
                float_trap
            ),
            json!(extract_positions(
                micro_res.get("floating_open_trapdoors"),
                6
            )),
            "ouranix_set_blocks",
        );
    }

    let unjoined_stairs = micro_res
        .get("unjoined_stair_corners")
        .and_then(|v| v.as_array())
        .map_or(0, |a| a.len());
    if unjoined_stairs > 0 {
        score -= 4;
        push_fix(
            &mut fixes,
            "warn",
            "UNJOINED_STAIR_CORNERS",
            format!(
                "{} perpendicular stair corner(s) still shape=straight",
                unjoined_stairs
            ),
            json!(extract_positions(
                micro_res.get("unjoined_stair_corners"),
                6
            )),
            "ouranix_resolve_world",
        );
    }

    let blocked_doors = micro_res
        .get("blocked_doorways")
        .and_then(|v| v.as_array())
        .map_or(0, |a| a.len());
    if blocked_doors > 0 {
        score -= ((blocked_doors as i32) * 4).min(12);
        push_fix(
            &mut fixes,
            "error",
            "BLOCKED_DOORWAY",
            format!("{} doorway(s) blocked on both sides", blocked_doors),
            json!(extract_positions(micro_res.get("blocked_doorways"), 6)),
            "ouranix_set_blocks",
        );
    }

    if stair_headbump_count > 0 {
        score -= ((stair_headbump_count as i32) * 3).min(12);
        push_fix(
            &mut fixes,
            "error",
            "STAIR_HEADBUMP",
            format!(
                "{} walkable stair step(s) have a solid ceiling at y+2 (player head-bump)",
                stair_headbump_count
            ),
            json!(stair_headbump_samples.iter().take(6).collect::<Vec<_>>()),
            "ouranix_set_blocks",
        );
    }

    for f in &facades {
        if f.flags.contains(&"FLAT_FACADE") {
            score -= 4;
            push_fix(
                &mut fixes,
                "warn",
                "FLAT_FACADE",
                format!(
                    "{} facade ({}x{}) is flat (relief_std={:.2}, layers={}) — add protruding pilasters, recessed windows, or cornice ledges",
                    f.side, f.width, f.wall_height, f.relief_std, f.depth_layers
                ),
                json!([]),
                "ouranix_set_blocks",
            );
        }
        if f.flags.contains(&"BLIND_WALL") {
            score -= 3;
            push_fix(
                &mut fixes,
                "warn",
                "BLIND_WALL",
                format!(
                    "{} facade has {:.1}% window/opening ratio — consider framed windows or niches",
                    f.side, f.window_ratio_pct
                ),
                json!([]),
                "ouranix_set_blocks",
            );
        }
    }

    if let Some(ref int_s) = interior_summary {
        let unreach = int_s
            .get("unreachable_room_coords")
            .and_then(|v| v.as_array())
            .map_or(0, |a| a.len());
        if unreach > 0 {
            score -= ((unreach as i32) * 5).min(15);
            push_fix(
                &mut fixes,
                "error",
                "UNREACHABLE_ROOM",
                format!(
                    "{} interior room(s) unreachable by 0.6x1.8 player walkability BFS",
                    unreach
                ),
                int_s
                    .get("unreachable_room_coords")
                    .cloned()
                    .unwrap_or(json!([])),
                "ouranix_set_blocks",
            );
        }
        let dark = int_s
            .get("dark_room_coords")
            .and_then(|v| v.as_array())
            .map_or(0, |a| a.len());
        if dark > 0 {
            score -= ((dark as i32) * 2).min(8);
            push_fix(
                &mut fixes,
                "warn",
                "DARK_INTERIOR_ROOM",
                format!(
                    "{} interior room(s) lack light sources (lantern/sea_lantern/glowstone)",
                    dark
                ),
                int_s.get("dark_room_coords").cloned().unwrap_or(json!([])),
                "ouranix_set_blocks",
            );
        }
    }

    if non_air >= 200 && top1_pct > 82.0 {
        score -= 6;
        push_fix(
            &mut fixes,
            "warn",
            "MONOTONE_MATERIAL",
            format!(
                "Single material accounts for {:.1}% of build — apply CIELAB gradient/weathering or trim contrast",
                top1_pct
            ),
            json!([]),
            "ouranix_replace_blocks",
        );
    }
    if non_air >= 250 && sub_voxel_pct < 6.0 {
        score -= 4;
        push_fix(
            &mut fixes,
            "tip",
            "LOW_SUBVOXEL_DETAIL",
            format!(
                "Sub-voxel detail ratio is only {:.1}% — add stairs/slabs/walls/trapdoors for finer silhouette relief",
                sub_voxel_pct
            ),
            json!([]),
            "ouranix_set_blocks",
        );
    }

    // 6. Auto-embed Airtightness / Enclosure Leak Audit (`audit_enclosure`), Flat-Wall Panel Scan & Macro/Cluster Audit!
    let enclosure_audit_opt =
        crate::enclosure::run_enclosure_audit(world, &json!({ "bounds": occ })).ok();
    let mut has_critical_enclosure_leak = false;
    if let Some(ref enc) = enclosure_audit_opt {
        let ro = enc
            .get("roof_open_holes")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let rp = enc
            .get("roof_pinhole_leaks")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let eg = enc
            .get("eave_overhang_gaps")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let ws = enc
            .get("wall_ceiling_seams")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let crit = ro + rp + eg + ws;
        if crit > 0 {
            has_critical_enclosure_leak = true;
            score -= (10 + (crit as i32) / 10).min(24);
            if let Some(efixes) = enc.get("fixes").and_then(|v| v.as_array()) {
                for ef in efixes {
                    let code = ef
                        .get("code")
                        .and_then(|v| v.as_str())
                        .unwrap_or("ENCLOSURE_LEAK");
                    let sev = ef
                        .get("severity")
                        .and_then(|v| v.as_str())
                        .unwrap_or("error");
                    let det = ef.get("detail").and_then(|v| v.as_str()).unwrap_or("");
                    let tool = ef
                        .get("suggested_tool")
                        .and_then(|v| v.as_str())
                        .unwrap_or("ouranix_resolve_world(auto_seal_roof=true)");
                    let coords = ef.get("sample_coords").cloned().unwrap_or(json!([]));
                    push_fix(&mut fixes, sev, code, det.to_string(), coords, tool);
                }
            }
        }
    }

    // 6b. 3D Coplanar Flat-Wall Panel scan across ALL buildings (catches flat blank walls even inside cities in Flagship Mode!)
    let flat_wall_panels = crate::macro_arch::detect_flat_blank_wall_panels(world, occ);
    let flat_panel_cnt = flat_wall_panels["panel_count"].as_u64().unwrap_or(0);
    if flat_panel_cnt > 0 {
        score -= (6 + (flat_panel_cnt as i32) * 3).min(18);
        let worst = &flat_wall_panels["panels"][0];
        push_fix(
            &mut fixes,
            "error",
            "FLAT_BLANK_WALL_PANEL",
            format!(
                "Detected {} dead-flat unadorned exterior wall slab(s) (worst: {}x{} '{}' facing {} at {}) with ZERO 3D relief — add protruding pilasters, belt courses, framed windows, or focal portal!",
                flat_panel_cnt,
                worst["width"].as_i64().unwrap_or(0),
                worst["height"].as_i64().unwrap_or(0),
                worst["dominant_block"].as_str().unwrap_or("wall"),
                worst["facing"].as_str().unwrap_or("unknown"),
                worst["center"]
            ),
            flat_wall_panels["sample_coords"].clone(),
            "ouranix_build_structure(kind='cga_facade') or ouranix_set_blocks",
        );
    }

    let allow_orthogonal = args
        .get("allow_orthogonal_grid")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let macro_audit_opt = if w.max(d) >= 32 {
        crate::macro_arch::run_macro_audit(
            world,
            &json!({ "bounds": occ, "include_enclosure": false, "allow_orthogonal_grid": allow_orthogonal }),
        )
        .ok()
    } else {
        None
    };
    let cluster_regularity_opt = macro_audit_opt
        .as_ref()
        .and_then(|ma| ma.get("cluster_regularity").cloned());
    if let Some(ref ma) = macro_audit_opt
        && let Some(mfixes) = ma.get("fixes").and_then(|v| v.as_array())
    {
        for mf in mfixes {
            let code = mf
                .get("code")
                .and_then(|v| v.as_str())
                .unwrap_or("MACRO_ISSUE");
            if code == "FLAT_BLANK_WALL_PANEL" {
                continue; // Already reported with exact coordinates in step 6b
            }
            let sev = mf
                .get("severity")
                .and_then(|v| v.as_str())
                .unwrap_or("warn");
            let det = mf.get("detail").and_then(|v| v.as_str()).unwrap_or("");
            let tool = mf
                .get("suggested_tool")
                .and_then(|v| v.as_str())
                .unwrap_or("ouranix_build_structure");
            if code == "SHALLOW_MACRO_RELIEF" || code == "RIGID_CLUSTER_GRID" {
                score -= 6;
            } else if matches!(
                code,
                "FLAT_FIFTH_FACADE"
                    | "MONOTONOUS_WALL_GRID"
                    | "MISSING_TRIPARTITE_HIERARCHY"
                    | "CLONED_CLUSTER_MASSES"
            ) {
                score -= 4;
            }
            push_fix(&mut fixes, sev, code, det.to_string(), json!([]), tool);
        }
    }

    if has_critical_enclosure_leak {
        score = score.min(82);
    }
    score = score.clamp(0, 100);
    let grade = match score {
        92..=100 => "S",
        80..=91 => "A",
        65..=79 => "B",
        50..=64 => "C",
        _ => "D",
    };

    let perception_summary =
        crate::morphogen::run_perception_audit(world, &json!({ "bounds": occ, "auto_fix": false }))
            .ok()
            .map(|p| {
                json!({
                    "perception_score": p["perception_score"],
                    "perception_grade": p["perception_grade"],
                    "closure_ratio": p["gestalt_metrics"]["closure_ratio"],
                    "occlusion_ratio": p["gestalt_metrics"]["occlusion_ratio"],
                    "sightline_open_pct": p["gestalt_metrics"]["sightline_open_pct"],
                    "silhouette_iou": p["silhouette"]["silhouette_iou"],
                    "matched_prototype": p["silhouette"]["matched_prototype"],
                    "scale_anchors_ok": p["scale_anchors"]["passed"]
                })
            });

    Ok(json!({
        "ok": true,
        "mode": "text_audit",
        "score": score,
        "grade": grade,
        "enclosure_passed": !has_critical_enclosure_leak,
        "occupied_bounds": occ,
        "dimensions_whd": [w, h, d],
        "wall_y_band": [wall_y0, wall_y1],
        "non_air_blocks": non_air,
        "sub_voxel_ratio_pct": sub_voxel_pct,
        "material_balance": {
            "unique_materials": sorted_mats.len(),
            "top1_pct": (top1_pct * 10.0).round() / 10.0,
            "top3_pct": (top3_pct * 10.0).round() / 10.0,
            "top_materials": top_mats
        },
        "facades": facades.iter().map(|f| f.to_json()).collect::<Vec<_>>(),
        "flat_wall_panels": flat_wall_panels,
        "cluster_regularity": cluster_regularity_opt,
        "foundation_gaps": {
            "count": foundation_gap_count,
            "samples": foundation_gap_samples
        },
        "stair_headbumps": {
            "count": stair_headbump_count,
            "samples": stair_headbump_samples
        },
        "floating_summary": float_res.map(|fl| json!({
            "floating_clusters": fl.get("floating_clusters").cloned().unwrap_or(json!(0)),
            "floating_voxels": fl.get("floating_voxels").cloned().unwrap_or(json!(0)),
            "clusters": fl.get("clusters").and_then(|v| v.as_array()).map(|a| a.iter().take(6).cloned().collect::<Vec<_>>()).unwrap_or_default()
        })),
        "micro_summary": {
            "issue_count": micro_res.get("issue_count").cloned().unwrap_or(json!(0)),
            "incomplete_doors": inc_doors,
            "incomplete_beds": inc_beds,
            "unsupported_decor": unsup_decor,
            "floating_open_trapdoors": float_trap,
            "unjoined_stair_corners": unjoined_stairs,
            "blocked_doorways": blocked_doors
        },
        "interior_summary": interior_summary,
        "enclosure_audit": enclosure_audit_opt,
        "macro_audit": macro_audit_opt,
        "perception_summary": perception_summary,
        "fixes": fixes
    }))
}

// ============================================================================
// ASCII ORTHOGRAPHIC FACADES + RELIEF DEPTH + TOP FOOTPRINT + FLOOR SLICES
// ============================================================================

fn pick_semantic_char(base: &str, used: &HashSet<char>) -> char {
    let preferred: &[char] = if base == "water" || base == "lava" {
        &['~', 'W', 'L']
    } else if base.contains("glass") || base.contains("bars") {
        &['G', 'g', 'I']
    } else if base.contains("lantern")
        || base.contains("glow")
        || base.contains("torch")
        || base.contains("lamp")
    {
        &['*', 'L', 'O']
    } else if base.ends_with("_leaves") || base.contains("vine") || base.contains("moss") {
        &['F', 'f', 'V']
    } else if base.ends_with("_stairs") {
        &['^', 'T', 'S']
    } else if base.ends_with("_slab") {
        &['_', 's', 'T']
    } else if base.contains("deepslate") || base.contains("blackstone") || base.contains("obsidian")
    {
        &['D', 'K', 'N']
    } else if base.contains("brick") {
        &['B', 'b', 'M']
    } else if base.contains("planks")
        || base.contains("log")
        || base.contains("wood")
        || base.contains("stem")
    {
        &['W', 'P', 'H']
    } else if base.contains("copper") || base.contains("terracotta") || base.contains("tile") {
        &['R', 'C', 'T']
    } else if base.contains("quartz")
        || base.contains("calcite")
        || base.contains("snow")
        || base.contains("white")
    {
        &['Q', 'C', 'Y']
    } else if base.contains("stone")
        || base.contains("andesite")
        || base.contains("cobble")
        || base.contains("tuff")
    {
        &['S', 'A', 'E']
    } else if base.contains("door") || base.contains("gate") {
        &['+', 'E', 'U']
    } else {
        &['M', 'X', 'Z', 'H', 'J', 'K']
    };
    for &c in preferred {
        if !used.contains(&c) {
            return c;
        }
    }
    for c in "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz".chars() {
        if !used.contains(&c) {
            return c;
        }
    }
    '#'
}

/// Strictly opt-in pure-text spatial views (`ouranix_capture_camera(preset="ascii_views")`).
/// Returns 4 orthographic ASCII facades + relief depth maps + top-down footprint/heightmap +
/// key horizontal XZ floorplan slices so non-multimodal LLMs can inspect 3D form, layering,
/// symmetry, windows, roofs, and interior layout without vision tokens.
pub fn render_ascii_views(world: &mut World, args: &Value) -> Result<Value, String> {
    let q = resolve_query_bounds(world, args)?;
    let (occ, non_air, _sub, counts) = scan_occupied(world, q)
        .ok_or_else(|| "No non-air blocks found in query bounds".to_string())?;
    let [ox0, oy0, oz0, ox1, oy1, oz1] = occ;
    let w = ox1 - ox0 + 1;
    let h = oy1 - oy0 + 1;
    let d = oz1 - oz0 + 1;

    let max_cols = j_i32(args, "max_cols", 44).clamp(16, 80);
    let max_rows = j_i32(args, "max_rows", 26).clamp(10, 48);
    let include_depth = j_bool(args, "include_depth", true);
    let include_audit = j_bool(args, "include_audit", false);

    // Assign concise 1-char legend symbols for Top-14 materials
    let mut sorted_mats: Vec<(String, usize)> = counts.into_iter().collect();
    sorted_mats.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let mut used_chars: HashSet<char> = ['.', '#', ' '].into_iter().collect();
    let mut mat_to_ch: HashMap<String, char> = HashMap::new();
    let mut legend_entries: Vec<(char, String, usize)> = Vec::new();
    for (mat, cnt) in sorted_mats.iter().take(14) {
        let ch = pick_semantic_char(mat, &used_chars);
        used_chars.insert(ch);
        mat_to_ch.insert(mat.clone(), ch);
        legend_entries.push((ch, mat.clone(), *cnt));
    }

    let char_for_id = |id: u16| -> char {
        if id == 0 {
            return '.';
        }
        let bn = &world.palette.vis(id).base_name;
        *mat_to_ch.get(bn).unwrap_or(&'#')
    };

    let depth_char = |dep: i32| -> char {
        if dep < 0 {
            '.'
        } else if dep <= 9 {
            (b'0' + dep as u8) as char
        } else {
            '+'
        }
    };

    let mut text_out = String::with_capacity(4096);
    text_out.push_str(&format!(
        "=== OURANIX ASCII 3D VIEWS | bounds=[{},{},{} .. {},{},{}] | size={}x{}x{} | blocks={} ===\n",
        ox0, oy0, oz0, ox1, oy1, oz1, w, h, d, non_air
    ));
    text_out.push_str("LEGEND: .=air #=other");
    for (ch, mat, _) in &legend_entries {
        text_out.push_str(&format!(" {}={}", ch, mat));
    }
    text_out.push('\n');
    if include_depth {
        text_out.push_str(
            "DEPTH MAP: 0=outermost eave/trim, 1..9=recessed N blocks inward, +=>=10, .=air\n",
        );
    }

    let mut views_json = serde_json::Map::new();

    // 1. 4 Cardinal Orthographic Facade Elevations
    let facades_spec: [(&str, &str, i32, i32); 4] = [
        ("north_-z", "NORTH (-Z face, left=-X -> right=+X)", w, d),
        ("south_+z", "SOUTH (+Z face, left=+X -> right=-X)", w, d),
        ("west_-x", "WEST (-X face, left=+Z -> right=-Z)", d, w),
        ("east_+x", "EAST (+X face, left=-Z -> right=+Z)", d, w),
    ];

    let rows_y = h.min(max_rows);
    for (key, title, span_u, span_perp) in facades_spec {
        let cols_u = span_u.min(max_cols);
        let mut mat_lines: Vec<String> = Vec::with_capacity(rows_y as usize);
        let mut dep_lines: Vec<String> = Vec::with_capacity(rows_y as usize);

        for ri in 0..rows_y {
            let wy = if rows_y <= 1 {
                oy1
            } else {
                oy1 - ((ri as f64 / (rows_y - 1) as f64) * (h - 1) as f64).round() as i32
            };
            let mut mrow = String::with_capacity(cols_u as usize);
            let mut drow = String::with_capacity(cols_u as usize);
            for ci in 0..cols_u {
                let u_off = if cols_u <= 1 {
                    0
                } else {
                    ((ci as f64 / (cols_u - 1) as f64) * (span_u - 1) as f64).round() as i32
                };
                let mut hit_id = 0u16;
                let mut hit_dep = -1i32;
                for dep in 0..span_perp {
                    let (wx, wz) = match key {
                        "north_-z" => (ox0 + u_off, oz0 + dep),
                        "south_+z" => (ox1 - u_off, oz1 - dep),
                        "west_-x" => (ox0 + dep, oz1 - u_off),
                        _ => (ox1 - dep, oz0 + u_off),
                    };
                    let id = world.get_id(wx, wy, wz);
                    if id != 0 {
                        hit_id = id;
                        hit_dep = dep;
                        break;
                    }
                }
                mrow.push(char_for_id(hit_id));
                drow.push(depth_char(hit_dep));
            }
            mat_lines.push(format!("Y={:>4}| {}", wy, mrow));
            dep_lines.push(format!("Y={:>4}| {}", wy, drow));
        }

        text_out.push_str(&format!(
            "\n--- {} (scale {}x{} -> {}x{}) ---\n",
            title, span_u, h, cols_u, rows_y
        ));
        if include_depth && cols_u <= 38 {
            // Side-by-side Material | Relief-Depth when compact!
            text_out.push_str(&format!(
                "{:<width$}  |  RELIEF DEPTH\n",
                "MATERIAL",
                width = (cols_u as usize + 8)
            ));
            for (ml, dl) in mat_lines.iter().zip(dep_lines.iter()) {
                let d_only = dl.split_once("| ").map(|(_, r)| r).unwrap_or(dl);
                text_out.push_str(&format!("{}  |  {}\n", ml, d_only));
            }
        } else {
            for ml in &mat_lines {
                text_out.push_str(ml);
                text_out.push('\n');
            }
            if include_depth {
                text_out.push_str("[RELIEF DEPTH]\n");
                for dl in &dep_lines {
                    text_out.push_str(dl);
                    text_out.push('\n');
                }
            }
        }

        views_json.insert(
            key.to_string(),
            json!({
                "material": mat_lines,
                "relief_depth": if include_depth { Value::from(dep_lines) } else { Value::Null }
            }),
        );
    }

    // 2. Top-Down Footprint (Material + Normalized 0..9 Heightmap)
    let top_cols = w.min(max_cols);
    let top_rows = d.min(max_rows);
    let mut top_mat_lines = Vec::with_capacity(top_rows as usize);
    let mut top_h_lines = Vec::with_capacity(top_rows as usize);
    for ri in 0..top_rows {
        let wz = if top_rows <= 1 {
            oz0
        } else {
            oz0 + ((ri as f64 / (top_rows - 1) as f64) * (d - 1) as f64).round() as i32
        };
        let mut mrow = String::with_capacity(top_cols as usize);
        let mut hrow = String::with_capacity(top_cols as usize);
        for ci in 0..top_cols {
            let wx = if top_cols <= 1 {
                ox0
            } else {
                ox0 + ((ci as f64 / (top_cols - 1) as f64) * (w - 1) as f64).round() as i32
            };
            let mut found = None;
            for wy in (oy0..=oy1).rev() {
                let id = world.get_id(wx, wy, wz);
                if id != 0 {
                    found = Some((wy, id));
                    break;
                }
            }
            if let Some((wy, id)) = found {
                mrow.push(char_for_id(id));
                let tier = if h <= 1 {
                    9
                } else {
                    (((wy - oy0) as f64 / (h - 1) as f64) * 9.0)
                        .round()
                        .clamp(0.0, 9.0) as u8
                };
                hrow.push((b'0' + tier) as char);
            } else {
                mrow.push('.');
                hrow.push('.');
            }
        }
        top_mat_lines.push(format!("Z={:>4}| {}", wz, mrow));
        top_h_lines.push(format!("Z={:>4}| {}", wz, hrow));
    }

    text_out.push_str(&format!(
        "\n--- TOP FOOTPRINT & HEIGHTMAP (X={}..{}, Z={}..{}) ---\n",
        ox0, ox1, oz0, oz1
    ));
    if top_cols <= 38 {
        text_out.push_str(&format!(
            "{:<width$}  |  HEIGHT(0=min,9=max)\n",
            "TOP MATERIAL",
            width = (top_cols as usize + 8)
        ));
        for (ml, hl) in top_mat_lines.iter().zip(top_h_lines.iter()) {
            let h_only = hl.split_once("| ").map(|(_, r)| r).unwrap_or(hl);
            text_out.push_str(&format!("{}  |  {}\n", ml, h_only));
        }
    } else {
        for ml in &top_mat_lines {
            text_out.push_str(ml);
            text_out.push('\n');
        }
        text_out.push_str("[HEIGHTMAP 0..9]\n");
        for hl in &top_h_lines {
            text_out.push_str(hl);
            text_out.push('\n');
        }
    }

    // 3. Key Horizontal Floor Slices (up to 3 XZ floorplans)
    let mut slice_ys: Vec<i32> = args
        .get("slice_ys")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_i64().map(|n| (n as i32).clamp(oy0, oy1)))
                .take(4)
                .collect()
        })
        .unwrap_or_default();
    if slice_ys.is_empty() {
        let candidates = [oy0 + 1, oy0 + (h / 3).max(2), oy0 + ((h * 2) / 3).max(3)];
        for &sy in &candidates {
            let clamped = sy.clamp(oy0, oy1);
            if !slice_ys.contains(&clamped) {
                slice_ys.push(clamped);
            }
        }
    }

    let mut slices_json: Vec<Value> = Vec::new();
    for sy in slice_ys {
        let mut s_lines = Vec::with_capacity(top_rows as usize);
        for ri in 0..top_rows {
            let wz = if top_rows <= 1 {
                oz0
            } else {
                oz0 + ((ri as f64 / (top_rows - 1) as f64) * (d - 1) as f64).round() as i32
            };
            let mut srow = String::with_capacity(top_cols as usize);
            for ci in 0..top_cols {
                let wx = if top_cols <= 1 {
                    ox0
                } else {
                    ox0 + ((ci as f64 / (top_cols - 1) as f64) * (w - 1) as f64).round() as i32
                };
                srow.push(char_for_id(world.get_id(wx, sy, wz)));
            }
            s_lines.push(format!("Z={:>4}| {}", wz, srow));
        }
        text_out.push_str(&format!(
            "\n--- FLOOR SLICE Y={} (X={}..{}, Z={}..{}) ---\n",
            sy, ox0, ox1, oz0, oz1
        ));
        for sl in &s_lines {
            text_out.push_str(sl);
            text_out.push('\n');
        }
        slices_json.push(json!({ "y": sy, "grid": s_lines }));
    }

    let audit_opt = if include_audit {
        run_text_audit(world, &json!({ "bounds": occ })).ok()
    } else {
        None
    };

    let legend_map: serde_json::Map<String, Value> = legend_entries
        .into_iter()
        .map(|(ch, mat, cnt)| (ch.to_string(), json!({ "block": mat, "count": cnt })))
        .collect();

    Ok(json!({
        "ok": true,
        "preset": "ascii_views",
        "occupied_bounds": occ,
        "dimensions_whd": [w, h, d],
        "non_air_blocks": non_air,
        "legend": legend_map,
        "rendered_text": text_out,
        "views": views_json,
        "top_footprint": { "material": top_mat_lines, "heightmap": top_h_lines },
        "floor_slices": slices_json,
        "text_audit": audit_opt
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_text_audit_and_ascii_views_detect_defects_and_relief() {
        let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);

        let sb = w.palette.get_or_insert("stone_bricks");
        let oak = w.palette.get_or_insert("oak_planks");
        let stair = w
            .palette
            .get_or_insert("oak_stairs[facing=north,half=bottom]");
        let lantern_bad = w.palette.get_or_insert("lantern[hanging=true]");
        let door_low = w.palette.get_or_insert("oak_door[facing=south,half=lower]");
        let glass = w.palette.get_or_insert("glass_pane");

        // Build a small 9x7x9 house shell at [0..8, 64..70, 0..8]
        for x in 0..=8 {
            for z in 0..=8 {
                w.set_id(x, 64, z, sb); // floor
                w.set_id(x, 70, z, oak); // roof
                if x == 0 || x == 8 || z == 0 || z == 8 {
                    for y in 65..=69 {
                        w.set_id(x, y, z, sb);
                    }
                }
            }
        }
        // Carve a window on south face & incomplete door (missing upper half)
        w.set_id(4, 66, 8, glass);
        w.set_id(4, 67, 8, glass);
        w.set_id(2, 65, 8, door_low);
        w.set_id(2, 66, 8, 0);

        // Deliberate defects:
        // 1. Floating hanging lantern (air above)
        w.set_id(4, 67, 4, lantern_bad);
        // 2. Stair with solid ceiling directly at y+2 (head-bump!)
        w.set_id(5, 65, 5, stair);
        w.set_id(5, 66, 5, 0);
        w.set_id(5, 67, 5, sb);
        // 3. Detached floating debris cluster outside
        w.set_id(11, 72, 4, sb);

        let audit = run_text_audit(&mut w, &json!({})).expect("text_audit should succeed");
        assert_eq!(audit["ok"], true);
        assert_eq!(audit["mode"], "text_audit");
        assert!(audit["micro_summary"]["incomplete_doors"].as_u64().unwrap() >= 1);
        assert!(
            audit["micro_summary"]["unsupported_decor"]
                .as_u64()
                .unwrap()
                >= 1
        );
        assert!(audit["stair_headbumps"]["count"].as_u64().unwrap() >= 1);
        assert!(
            audit["floating_summary"]["floating_clusters"]
                .as_u64()
                .unwrap()
                >= 1
        );

        let fixes = audit["fixes"].as_array().unwrap();
        let codes: Vec<&str> = fixes.iter().filter_map(|f| f["code"].as_str()).collect();
        assert!(codes.contains(&"FLOATING_DEBRIS"));
        assert!(codes.contains(&"INCOMPLETE_DOOR"));
        assert!(codes.contains(&"UNSUPPORTED_DECOR"));
        assert!(codes.contains(&"STAIR_HEADBUMP"));
        assert!(codes.contains(&"FLAT_FACADE"));
        assert!(audit["score"].as_i64().unwrap() < 90);

        // Test ASCII views rendering
        let ascii = render_ascii_views(
            &mut w,
            &json!({ "include_depth": true, "include_audit": false }),
        )
        .expect("ascii_views should succeed");
        assert_eq!(ascii["ok"], true);
        let txt = ascii["rendered_text"].as_str().unwrap();
        assert!(txt.contains("NORTH (-Z face"));
        assert!(txt.contains("SOUTH (+Z face"));
        assert!(txt.contains("WEST (-X face"));
        assert!(txt.contains("EAST (+X face"));
        assert!(txt.contains("TOP FOOTPRINT"));
        assert!(txt.contains("FLOOR SLICE Y="));
        assert!(txt.contains("RELIEF DEPTH"));
    }
}
