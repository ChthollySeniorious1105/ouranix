// Copyright (c) 2026 Ouranix Contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Ground-story exterior door carving and upper-floor vertical ladder access helpers.

use crate::world::World;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub(super) struct DoorCandidate {
    pub(super) face: &'static str,
    pub(super) face_zh: &'static str,
    pub(super) is_z: bool,
    pub(super) out_sign: i32,
    pub(super) u_start: i32,
    pub(super) inner_edge: i32,
    pub(super) wall_out: i32,
    pub(super) landing_end: i32,
    pub(super) door_floor_y: i32,
}

impl DoorCandidate {
    fn pos_at(&self, du: i32, y: i32, axis_coord: i32) -> [i32; 3] {
        if self.is_z {
            [self.u_start + du, y, axis_coord]
        } else {
            [axis_coord, y, self.u_start + du]
        }
    }

    pub(super) fn wall_sample_pos(&self) -> [i32; 3] {
        self.pos_at(0, self.door_floor_y, self.wall_out)
    }
}

pub(super) fn is_solid_non_air(world: &World, x: i32, y: i32, z: i32) -> bool {
    let id = world.get_id(x, y, z);
    if id == 0 {
        return false;
    }
    let vis = world.palette.vis(id);
    !vis.is_water && !vis.base_name.ends_with("_leaves")
}

/// Inspect the actual sheltered hollow interior inside `eff_bounds` to find the true ground-floor
/// standing elevation `door_floor_y` (immune to misestimated `metrics.ground_y` in no-terrain scenes
/// and immune to high overhanging roof/attic cavities above `story_cap`) and produce up to 4
/// exterior-facing wall door candidates in order: south -> east -> north -> west.
///
/// Includes a `>= 30%` horizontal footprint-overlap guardrail: if the detected interior column set
/// spills outside the lower-story wall footprint or covers `< 30%` of the building's horizontal
/// bounding box (e.g. a malformed oversized roof canopy over a tiny room), aborts cleanly by
/// returning an empty candidate list so `ouranix_fix` reports `manual_door_required` without
/// targeting roof cavities.
pub(super) fn find_sealed_interior_door_candidates(
    world: &World,
    eff_bounds: [i32; 6],
    fallback_ground_y: i32,
) -> Vec<DoorCandidate> {
    let [x0, y0, z0, x1, y1, z1] = eff_bounds;
    let span_y = (y1 - y0 + 1).max(1);
    let lower_wall_y0 = (y0 + 1).min(y1);
    // Align with `spatial.rs` ground-story wall & cavity bands so high roof/attic cavities
    // (such as a coffered-ceiling East-Asian roof attic) NEVER hijack ground-floor door placement!
    let lower_wall_y1 = (y0 + 3).min(y0 + (span_y * 38 / 100).max(2)).min(y1);
    let scan_y0 = lower_wall_y0;
    let scan_y1 = (y0 + (span_y * 45 / 100).clamp(3, 6)).min(y1.saturating_sub(2));

    // 0. Measure lower-story wall footprint AND overall above-base structure horizontal bbox
    let mut lower_wall_cols: HashSet<(i32, i32)> = HashSet::new();
    let (mut lx0, mut lx1, mut lz0, mut lz1) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
    let (mut sx0, mut sx1, mut sz0, mut sz1) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
    for z in z0..=z1 {
        for x in x0..=x1 {
            let mut has_struct = false;
            for yy in lower_wall_y0..=y1 {
                if is_solid_non_air(world, x, yy, z) {
                    has_struct = true;
                    if yy <= lower_wall_y1 {
                        lower_wall_cols.insert((x, z));
                        lx0 = lx0.min(x);
                        lx1 = lx1.max(x);
                        lz0 = lz0.min(z);
                        lz1 = lz1.max(z);
                    }
                    break;
                }
            }
            if has_struct {
                sx0 = sx0.min(x);
                sx1 = sx1.max(x);
                sz0 = sz0.min(z);
                sz1 = sz1.max(z);
            }
        }
    }
    let struct_area = if sx0 <= sx1 && sz0 <= sz1 {
        ((sx1 - sx0 + 1) as f64) * ((sz1 - sz0 + 1) as f64)
    } else {
        ((x1 - x0 + 1).max(1) as f64) * ((z1 - z0 + 1).max(1) as f64)
    };

    // 1. Collect sheltered standable interior cells `(x, y, z)` (solid floor at y-1, air at y..=y+1,
    //    overhead roof/ceiling block at >= y+2, and bounded horizontally inside the ground-story shell).
    let mut by_y: HashMap<i32, Vec<(i32, i32)>> = HashMap::new();
    for z in (z0 + 1)..z1 {
        for x in (x0 + 1)..x1 {
            let mut roof_y: Option<i32> = None;
            for yy in (scan_y0 + 2..=y1).rev() {
                if is_solid_non_air(world, x, yy, z) {
                    roof_y = Some(yy);
                    break;
                }
            }
            let Some(ry) = roof_y else {
                continue;
            };
            for y in scan_y0..=scan_y1.min(ry - 2) {
                if is_solid_non_air(world, x, y - 1, z)
                    && world.get_id(x, y, z) == 0
                    && world.get_id(x, y + 1, z) == 0
                {
                    let mut enclosed = 0u8;
                    for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let mut cx = x + dx;
                        let mut cz = z + dz;
                        while cx >= x0 && cx <= x1 && cz >= z0 && cz <= z1 {
                            if is_solid_non_air(world, cx, y, cz)
                                || is_solid_non_air(world, cx, y + 1, cz)
                            {
                                enclosed += 1;
                                break;
                            }
                            cx += dx;
                            cz += dz;
                        }
                    }
                    if enclosed >= 3 {
                        by_y.entry(y).or_default().push((x, z));
                        break;
                    }
                }
            }
        }
    }

    // 2. Filter candidate floor levels with the >= 30% footprint-overlap guardrail:
    //    - Must overlap >= 30% with the lower-story wall footprint (rejects overhanging roof cavities)
    //    - Enclosed room+wall footprint must cover >= 30% of the structure's horizontal bounding box
    //      (aborts cleanly on severely malformed oversized-canopy scenes instead of guessing)
    let mut valid_levels: Vec<(i32, Vec<(i32, i32)>)> = Vec::new();
    for (y, cells) in by_y {
        if cells.len() < 4 {
            continue;
        }
        if !lower_wall_cols.is_empty() {
            let in_lower = cells
                .iter()
                .filter(|&&(x, z)| x >= lx0 && x <= lx1 && z >= lz0 && z <= lz1)
                .count();
            if (in_lower as f64 / cells.len() as f64) < 0.30 {
                continue;
            }
        }
        let cix0 = cells.iter().map(|p| p.0).min().unwrap_or(x0 + 1);
        let cix1 = cells.iter().map(|p| p.0).max().unwrap_or(x1 - 1);
        let ciz0 = cells.iter().map(|p| p.1).min().unwrap_or(z0 + 1);
        let ciz1 = cells.iter().map(|p| p.1).max().unwrap_or(z1 - 1);
        let enclosed_area = ((cix1 - cix0 + 3).max(1) as f64) * ((ciz1 - ciz0 + 3).max(1) as f64);
        if (enclosed_area / struct_area.max(1.0)) < 0.30 {
            continue;
        }
        valid_levels.push((y, cells));
    }

    // Prefer the lowest genuine ground-story floor (tie-breaking within 1 block by larger cell count)
    valid_levels.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.len().cmp(&a.1.len())));

    let (door_floor_y, interior_cells) =
        if let Some((best_y, cells)) = valid_levels.into_iter().next() {
            (best_y, cells)
        } else {
            // Guardrail: if lower walls cover < 30% of structure horizontal bbox (e.g. giant overhanging
            // roof canopy or floating attic with no matching ground shell), abort cleanly instead of guessing!
            let lower_area = if lx0 <= lx1 && lz0 <= lz1 {
                ((lx1 - lx0 + 1) as f64) * ((lz1 - lz0 + 1) as f64)
            } else {
                0.0
            };
            if lower_wall_cols.is_empty() || (lower_area / struct_area.max(1.0)) < 0.30 {
                return Vec::new();
            }
            let clamped_base = fallback_ground_y.clamp(y0 - 1, y0 + 1);
            let fy = (clamped_base + 1).max(y0 + 1).min(y1.saturating_sub(2));
            let mut pts = Vec::new();
            for z in (lz0 + 1).min(lz1)..=(lz1 - 1).max(lz0) {
                for x in (lx0 + 1).min(lx1)..=(lx1 - 1).max(lx0) {
                    pts.push((x, z));
                }
            }
            (fy, pts)
        };

    if interior_cells.is_empty() {
        return Vec::new();
    }

    let ix0 = interior_cells.iter().map(|p| p.0).min().unwrap_or(x0 + 1);
    let ix1 = interior_cells.iter().map(|p| p.0).max().unwrap_or(x1 - 1);
    let iz0 = interior_cells.iter().map(|p| p.1).min().unwrap_or(z0 + 1);
    let iz1 = interior_cells.iter().map(|p| p.1).max().unwrap_or(z1 - 1);

    let faces: [(&'static str, &'static str, bool, i32); 4] = [
        ("south", "南立面", true, 1),
        ("east", "东立面", false, 1),
        ("north", "北立面", true, -1),
        ("west", "西立面", false, -1),
    ];

    let mut out = Vec::with_capacity(4);
    for (face, face_zh, is_z, out_sign) in faces {
        // Pick lateral door center from actual interior hollow cells near this face edge
        let mut edge_us: Vec<i32> = interior_cells
            .iter()
            .filter(|&&(x, z)| match (is_z, out_sign) {
                (true, 1) => z >= iz1 - 1,
                (true, -1) => z <= iz0 + 1,
                (false, 1) => x >= ix1 - 1,
                _ => x <= ix0 + 1,
            })
            .map(|&(x, z)| if is_z { x } else { z })
            .collect();
        edge_us.sort_unstable();
        edge_us.dedup();
        let u_mid = if !edge_us.is_empty() {
            edge_us[edge_us.len() / 2]
        } else if is_z {
            (ix0 + ix1) / 2
        } else {
            (iz0 + iz1) / 2
        };
        let (u_min_bound, u_max_bound) = if is_z {
            (x0 + 1, x1 - 2)
        } else {
            (z0 + 1, z1 - 2)
        };
        let u_start = u_mid.clamp(u_min_bound.min(u_max_bound), u_max_bound.max(u_min_bound));

        let inner_edge = match (is_z, out_sign) {
            (true, 1) => iz1,
            (true, -1) => iz0,
            (false, 1) => ix1,
            _ => ix0,
        };
        let bound_limit = match (is_z, out_sign) {
            (true, 1) => z1 + 3,
            (true, -1) => z0 - 3,
            (false, 1) => x1 + 3,
            _ => x0 - 3,
        };

        // Scan outward from inner_edge to find outermost wall block and outermost eave drip line
        let mut wall_out = inner_edge + out_sign;
        let mut eave_out = wall_out;
        let max_steps = (bound_limit - inner_edge).abs().clamp(2, 20);
        for s in 1..=max_steps {
            let c = inner_edge + out_sign * s;
            let mut hit_wall = false;
            let mut hit_eave = false;
            for du in 0..=1 {
                for dy in 0..=2 {
                    let p = if is_z {
                        [u_start + du, door_floor_y + dy, c]
                    } else {
                        [c, door_floor_y + dy, u_start + du]
                    };
                    if is_solid_non_air(world, p[0], p[1], p[2]) {
                        hit_wall = true;
                    }
                }
                for yy in (door_floor_y + 2)..=y1 {
                    let p = if is_z {
                        [u_start + du, yy, c]
                    } else {
                        [c, yy, u_start + du]
                    };
                    if is_solid_non_air(world, p[0], p[1], p[2]) {
                        hit_eave = true;
                        break;
                    }
                }
            }
            if hit_wall {
                wall_out = c;
            }
            if hit_eave {
                eave_out = c;
            }
        }

        let eave_ext = if (eave_out - wall_out).abs() <= 6 {
            eave_out
        } else {
            wall_out + out_sign
        };
        let outer_extent = if out_sign > 0 {
            wall_out.max(eave_ext)
        } else {
            wall_out.min(eave_ext)
        };
        let landing_end = outer_extent + out_sign * 2;
        out.push(DoorCandidate {
            face,
            face_zh,
            is_z,
            out_sign,
            u_start,
            inner_edge,
            wall_out,
            landing_end,
            door_floor_y,
        });
    }
    out
}

/// Carve a 2-wide x 3-high walkable doorway on `cand`, add an open-sky exterior landing pad
/// beyond the roof drip line, and step down smoothly to surrounding terrain if present.
pub(super) fn carve_verified_door_candidate(
    world: &mut World,
    cand: &DoorCandidate,
) -> (usize, HashSet<(i32, i32)>) {
    world.begin_tx(
        &format!("ouranix_fix:UNREACHABLE_SEALED_INTERIOR:{}", cand.face),
        false,
    );
    let mut changed = 0usize;
    let floor_id = world.palette.get_or_insert("stone_bricks");
    let step_facing = match cand.face {
        "south" => "north",
        "north" => "south",
        "east" => "west",
        _ => "east",
    };
    let stair_id = world.palette.get_or_insert(&format!(
        "stone_brick_stairs[facing={},half=bottom]",
        step_facing
    ));

    let total_steps = (cand.landing_end - cand.inner_edge).abs().max(2);
    // 1. Carve 2-wide x 3-high clear corridor + solid 2-wide floor threshold through landing_end
    for s in 0..=total_steps {
        let c = cand.inner_edge + cand.out_sign * s;
        for du in 0..=1 {
            // Solid floor at door_floor_y - 1
            let fp = cand.pos_at(du, cand.door_floor_y - 1, c);
            if world.get_id(fp[0], fp[1], fp[2]) == 0 {
                world.set_id(fp[0], fp[1], fp[2], floor_id);
                changed += 1;
            }
            // Clear 3-block headroom at door_floor_y..=door_floor_y + 2
            for dy in 0..=2 {
                let ap = cand.pos_at(du, cand.door_floor_y + dy, c);
                if world.get_id(ap[0], ap[1], ap[2]) != 0 {
                    world.set_id(ap[0], ap[1], ap[2], 0);
                    changed += 1;
                }
            }
        }
    }

    // 2. Probe surrounding terrain just past landing_end; if terrain lies 1..=6 blocks below the
    //    landing floor, build a smooth 1-block-per-step descending stair flight to ground!
    let mut terrain_y_opt: Option<i32> = None;
    for probe_s in 1..=3 {
        let pc = cand.landing_end + cand.out_sign * probe_s;
        for du in 0..=1 {
            for yy in ((cand.door_floor_y - 8)..=(cand.door_floor_y - 1)).rev() {
                let p = cand.pos_at(du, yy, pc);
                if is_solid_non_air(world, p[0], p[1], p[2]) {
                    terrain_y_opt = Some(terrain_y_opt.map_or(yy, |cur| cur.max(yy)));
                    break;
                }
            }
        }
    }

    if let Some(ty) = terrain_y_opt {
        // Ground the outer landing edge down to terrain so there are zero overhang gaps
        for s in 1..=total_steps {
            let c = cand.inner_edge + cand.out_sign * s;
            for du in 0..=1 {
                for yy in (ty + 1)..(cand.door_floor_y - 1) {
                    let p = cand.pos_at(du, yy, c);
                    if world.get_id(p[0], p[1], p[2]) == 0 {
                        world.set_id(p[0], p[1], p[2], floor_id);
                        changed += 1;
                    }
                }
            }
        }
        // Step down 1 block per outward step from (door_floor_y - 2) down to (ty + 1)
        let drop = (cand.door_floor_y - 1) - ty;
        if drop >= 2 {
            let n_steps = (drop - 1).min(6);
            for i in 1..=n_steps {
                let sc = cand.landing_end + cand.out_sign * i;
                let sy = (cand.door_floor_y - 1) - i;
                for du in 0..=1 {
                    let sp = cand.pos_at(du, sy, sc);
                    world.set_id(sp[0], sp[1], sp[2], stair_id);
                    changed += 1;
                    // Support underneath down to terrain
                    for yy in (ty + 1)..sy {
                        let bp = cand.pos_at(du, yy, sc);
                        if world.get_id(bp[0], bp[1], bp[2]) == 0 {
                            world.set_id(bp[0], bp[1], bp[2], floor_id);
                            changed += 1;
                        }
                    }
                    // Clear 3 blocks headroom above each stair
                    for dy in 1..=3 {
                        let hp = cand.pos_at(du, sy + dy, sc);
                        if world.get_id(hp[0], hp[1], hp[2]) != 0 {
                            world.set_id(hp[0], hp[1], hp[2], 0);
                            changed += 1;
                        }
                    }
                }
            }
        } else {
            // Clear headroom right outside the landing so player steps straight onto terrain
            let sc = cand.landing_end + cand.out_sign;
            for du in 0..=1 {
                for dy in 0..=2 {
                    let hp = cand.pos_at(du, cand.door_floor_y + dy, sc);
                    if world.get_id(hp[0], hp[1], hp[2]) != 0 {
                        world.set_id(hp[0], hp[1], hp[2], 0);
                        changed += 1;
                    }
                }
            }
        }
    }

    let tx_dirty = world.commit_tx();
    (changed, tx_dirty)
}

#[derive(Debug, Clone)]
pub(super) struct UpperAccessCandidate {
    pub(super) x: i32,
    pub(super) z: i32,
    pub(super) lower_y: i32,
    pub(super) upper_y: i32,
    pub(super) backing_x: i32,
    pub(super) backing_z: i32,
    pub(super) ladder_facing: &'static str,
    pub(super) needs_backing_post: bool,
    pub(super) priority: i32,
}

fn is_fragile_or_glazing(world: &World, x: i32, y: i32, z: i32) -> bool {
    let id = world.get_id(x, y, z);
    if id == 0 {
        return false;
    }
    let bn = world.palette.vis(id).base_name.as_str();
    bn.contains("glass")
        || bn.ends_with("_door")
        || bn.ends_with("_pane")
        || bn.ends_with("_lantern")
        || bn == "lantern"
        || bn.contains("torch")
        || bn.ends_with("_lamp")
}

fn is_passable_air_for_ladder(world: &World, x: i32, y: i32, z: i32) -> bool {
    let id = world.get_id(x, y, z);
    if id == 0 {
        return true;
    }
    let vis = world.palette.vis(id);
    if vis.is_water || matches!(vis.shape, crate::palette::BlockShape::Fluid { .. }) {
        return false;
    }
    let bn = vis.base_name.as_str();
    bn.ends_with("_door")
        || bn.ends_with("_fence_gate")
        || bn == "ladder"
        || matches!(
            vis.shape,
            crate::palette::BlockShape::Carpet
                | crate::palette::BlockShape::Torch
                | crate::palette::BlockShape::WallTorch { .. }
                | crate::palette::BlockShape::Sign { .. }
                | crate::palette::BlockShape::Banner { .. }
        )
}

fn is_standable_cell(world: &World, x: i32, y: i32, z: i32) -> bool {
    let floor_id = world.get_id(x, y - 1, z);
    if floor_id == 0 || is_passable_air_for_ladder(world, x, y - 1, z) {
        return false;
    }
    let fvis = world.palette.vis(floor_id);
    if fvis.is_water || fvis.base_name.ends_with("_leaves") {
        return false;
    }
    is_passable_air_for_ladder(world, x, y, z) && is_passable_air_for_ladder(world, x, y + 1, z)
}

/// Find interior vertical ladder hatch candidates connecting an unreachable upper story chamber
/// (`upper_bounds = [rx0, ry0, rz0, rx1, ry1, rz1]`) down to a standable lower floor directly
/// beneath it, preferring existing solid full-cube interior walls as backing and never carving
/// glazing, doors, or light fixtures.
pub(super) fn find_upper_floor_access_candidates(
    world: &World,
    upper_bounds: [i32; 6],
    global_bounds: [i32; 6],
) -> Vec<UpperAccessCandidate> {
    let [rx0, ry0, rz0, rx1, _ry1, rz1] = upper_bounds;
    let upper_y = ry0;
    let min_lower = (upper_y - 10).max(global_bounds[1] + 1);
    let max_lower = upper_y - 2;
    if min_lower > max_lower {
        return Vec::new();
    }

    // Cardinal backing offset -> ladder facing toward `(x, z)`
    let dirs: [(i32, i32, &'static str); 4] = [
        (0, -1, "south"), // wall to north (z-1) => ladder faces south
        (0, 1, "north"),  // wall to south (z+1) => ladder faces north
        (-1, 0, "east"),  // wall to west  (x-1) => ladder faces east
        (1, 0, "west"),   // wall to east  (x+1) => ladder faces west
    ];

    let mut out: Vec<UpperAccessCandidate> = Vec::new();
    for z in rz0..=rz1 {
        for x in rx0..=rx1 {
            if !is_standable_cell(world, x, upper_y, z) {
                continue;
            }
            // Locate nearest standable lower floor directly under `(x, upper_y, z)`
            let mut found_lower: Option<i32> = None;
            for ly in (min_lower..=max_lower).rev() {
                if is_standable_cell(world, x, ly, z) {
                    found_lower = Some(ly);
                    break;
                }
            }
            let Some(lower_y) = found_lower else {
                continue;
            };
            // Never carve glazing/doors/lights in the vertical hatch column
            let mut fragile_in_shaft = false;
            for wy in lower_y..=(upper_y + 1) {
                if is_fragile_or_glazing(world, x, wy, z) {
                    fragile_in_shaft = true;
                    break;
                }
            }
            if fragile_in_shaft {
                continue;
            }

            // Require at least one adjacent standable upper-floor step-off AND lower-floor approach
            for &(bdx, bdz, facing) in &dirs {
                let bx = x + bdx;
                let bz = z + bdz;
                let has_upper_exit = dirs.iter().any(|&(dx, dz, _)| {
                    (dx != bdx || dz != bdz) && is_standable_cell(world, x + dx, upper_y, z + dz)
                });
                let has_lower_entry = dirs.iter().any(|&(dx, dz, _)| {
                    (dx != bdx || dz != bdz) && is_standable_cell(world, x + dx, lower_y, z + dz)
                });
                if !has_upper_exit || !has_lower_entry {
                    continue;
                }

                // Check whether `(bx, lower_y..=upper_y-1, bz)` is ALREADY a solid full-cube wall
                let mut existing_solid_wall = true;
                let mut backing_has_fragile = false;
                for wy in lower_y..=(upper_y - 1) {
                    let bid = world.get_id(bx, wy, bz);
                    if bid == 0 {
                        existing_solid_wall = false;
                    } else {
                        if is_fragile_or_glazing(world, bx, wy, bz) {
                            backing_has_fragile = true;
                            existing_solid_wall = false;
                        } else if world.palette.vis(bid).shape
                            != crate::palette::BlockShape::FullCube
                        {
                            existing_solid_wall = false;
                        }
                    }
                }
                if backing_has_fragile {
                    continue;
                }

                // If we'd need to place a backing post, only allow it when the backing column
                // sits inside the room footprint and has solid support below `lower_y`
                let needs_post = !existing_solid_wall;
                if needs_post {
                    let inside_footprint = bx >= rx0 && bx <= rx1 && bz >= rz0 && bz <= rz1;
                    let supported_below = is_solid_non_air(world, bx, lower_y - 1, bz);
                    if !inside_footprint || !supported_below {
                        continue;
                    }
                }

                // Prefer corners/edges along existing solid walls (higher priority = tried first)
                let dist_edge = (x - rx0).min(rx1 - x).min(z - rz0).min(rz1 - z);
                let priority = (if existing_solid_wall { 100 } else { 20 }) - dist_edge * 4;
                out.push(UpperAccessCandidate {
                    x,
                    z,
                    lower_y,
                    upper_y,
                    backing_x: bx,
                    backing_z: bz,
                    ladder_facing: facing,
                    needs_backing_post: needs_post,
                    priority,
                });
            }
        }
    }

    out.sort_by(|a, b| {
        b.priority
            .cmp(&a.priority)
            .then_with(|| a.z.cmp(&b.z))
            .then_with(|| a.x.cmp(&b.x))
    });
    // Keep up to 6 spatially distinct column candidates
    let mut picked: Vec<UpperAccessCandidate> = Vec::new();
    for c in out {
        if picked.len() >= 6 {
            break;
        }
        if picked
            .iter()
            .all(|p| (p.x - c.x).abs() + (p.z - c.z).abs() >= 2)
        {
            picked.push(c);
        }
    }
    picked
}

pub(super) fn install_upper_floor_ladder(
    world: &mut World,
    cand: &UpperAccessCandidate,
) -> (usize, HashSet<(i32, i32)>) {
    world.begin_tx("ouranix_fix:UNREACHABLE_UPPER_FLOOR", false);
    let ladder_id = world
        .palette
        .get_or_insert(&format!("ladder[facing={}]", cand.ladder_facing));
    let post_id = world.palette.get_or_insert("stripped_spruce_log");
    let mut changed = 0usize;

    if cand.needs_backing_post {
        for wy in cand.lower_y..=(cand.upper_y - 1) {
            if world.get_id(cand.backing_x, wy, cand.backing_z) != post_id {
                world.set_id(cand.backing_x, wy, cand.backing_z, post_id);
                changed += 1;
            }
        }
    }
    for wy in cand.lower_y..=(cand.upper_y - 1) {
        if world.get_id(cand.x, wy, cand.z) != ladder_id {
            world.set_id(cand.x, wy, cand.z, ladder_id);
            changed += 1;
        }
    }
    // Ensure 2-block headroom above the upper floor hatch
    for wy in cand.upper_y..=(cand.upper_y + 1) {
        if world.get_id(cand.x, wy, cand.z) != 0 {
            world.set_id(cand.x, wy, cand.z, 0);
            changed += 1;
        }
    }

    let tx_dirty = world.commit_tx();
    (changed, tx_dirty)
}
