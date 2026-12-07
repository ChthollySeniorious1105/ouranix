//! Interior spatial walkability, headroom, daylight, and exterior-to-interior reachability evaluator.

use super::{IntentLedger, is_arch_voxel};
use crate::palette::BlockShape;
use crate::world::World;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};

// ============================================================================
// 5b. ORTHOGONAL SPATIAL & INTERIOR WALKABILITY EVALUATOR (ANTI-SOLID-SHELL)
// ============================================================================

#[derive(Debug, Clone)]
pub struct SpatialInteriorReport {
    pub axis_score: f64,
    pub applicable: bool,
    pub interior_cols: usize,
    pub walkable_cells: usize,
    pub reachable_cells: usize,
    pub interior_hollow_ratio: f64,
    pub mean_headroom: f64,
    pub entry_connected: bool,
    pub loss: f64,
    pub defects: Vec<Value>,
}

fn is_walkable_passable(world: &World, x: i32, y: i32, z: i32) -> bool {
    let id = world.get_id(x, y, z);
    if id == 0 {
        return true;
    }
    let vis = world.palette.vis(id);
    if vis.is_water || matches!(vis.shape, BlockShape::Fluid { .. }) {
        return false;
    }
    let bn = vis.base_name.as_str();
    if bn.ends_with("_door") || bn.ends_with("_fence_gate") {
        return true;
    }
    matches!(
        vis.shape,
        BlockShape::Door { .. }
            | BlockShape::FenceGate { .. }
            | BlockShape::Carpet
            | BlockShape::PressurePlate
            | BlockShape::Sign { .. }
            | BlockShape::HangingSign { .. }
            | BlockShape::Banner { .. }
            | BlockShape::Torch
            | BlockShape::WallTorch { .. }
            | BlockShape::Lantern { .. }
            | BlockShape::CrossPlant
            | BlockShape::WallFlat { .. }
            | BlockShape::FlowerPot { .. }
    )
}

fn is_solid_floor_block(world: &World, x: i32, y: i32, z: i32) -> bool {
    let id = world.get_id(x, y, z);
    if id == 0 {
        return false;
    }
    let vis = world.palette.vis(id);
    if vis.is_water || matches!(vis.shape, BlockShape::Fluid { .. }) {
        return false;
    }
    let bn = vis.base_name.as_str();
    if bn.ends_with("_leaves") {
        return false;
    }
    !is_walkable_passable(world, x, y, z)
}

fn is_standable(world: &World, x: i32, y: i32, z: i32) -> bool {
    is_solid_floor_block(world, x, y - 1, z)
        && is_walkable_passable(world, x, y, z)
        && is_walkable_passable(world, x, y + 1, z)
}

pub fn evaluate_spatial_interior(
    world: &World,
    primary_bounds: [i32; 6],
    ground_y: i32,
    intent: Option<&IntentLedger>,
) -> SpatialInteriorReport {
    let require_interior = intent.and_then(|i| i.require_interior).unwrap_or(true);
    let [x0, y0, z0, x1, y1, z1] = primary_bounds;
    let span_x = (x1 - x0 + 1).max(1);
    let span_y = (y1 - y0 + 1).max(1);
    let span_z = (z1 - z0 + 1).max(1);
    if !require_interior || span_x < 5 || span_z < 5 || span_y < 5 {
        return SpatialInteriorReport {
            axis_score: 0.80,
            applicable: false,
            interior_cols: 0,
            walkable_cells: 0,
            reachable_cells: 0,
            interior_hollow_ratio: 1.0,
            mean_headroom: 3.0,
            entry_connected: true,
            loss: 0.0,
            defects: Vec::new(),
        };
    }

    let step = if span_x.max(span_z) > 64 { 2 } else { 1 };
    let wall_y0 = (y0 + 1).min(y1);
    // Ground-floor wall-enclosure band strictly below eaves (`y0+1..=y0+3`) so overhanging roofs
    // above the eave line NEVER get mistaken for ground-floor enclosing walls!
    let lower_wall_y1 = (y0 + 3).min(y0 + (span_y * 38 / 100).max(2)).min(y1);
    let wall_y1 = (y0 + (span_y * 52 / 100).max(3)).min(y1);

    // 1. Precompute per-column roof ceiling Y and lower-story wall-zone occupancy inside `primary_bounds`.
    let mut roof_top: HashMap<(i32, i32), i32> = HashMap::new();
    let mut has_wall_mass: HashSet<(i32, i32)> = HashSet::new();
    let mut z = z0;
    while z <= z1 {
        let mut x = x0;
        while x <= x1 {
            for y in (wall_y0 + 2..=y1).rev() {
                let id = world.get_id(x, y, z);
                if is_arch_voxel(world, x, y, z, id, ground_y)
                    && !is_walkable_passable(world, x, y, z)
                {
                    roof_top.insert((x, z), y);
                    break;
                }
            }
            for y in wall_y0..=lower_wall_y1 {
                let id = world.get_id(x, y, z);
                if is_arch_voxel(world, x, y, z, id, ground_y)
                    && !is_walkable_passable(world, x, y, z)
                {
                    has_wall_mass.insert((x, z));
                    break;
                }
            }
            x += step;
        }
        z += step;
    }

    // 2. Identify roof-sheltered interior columns: under a solid roof/ceiling AND enclosed on >=3
    //    of 4 cardinal directions by wall mass within `primary_bounds` (handles 4-wall halls AND
    //    3-wall open-front waterside pavilions/verandas, while excluding exterior eave overhangs!).
    let mut interior_col_set: HashSet<(i32, i32)> = HashSet::new();
    for (&(x, z), &_ry) in &roof_top {
        if x <= x0 || x >= x1 || z <= z0 || z >= z1 {
            continue;
        }
        let mut enclosed_dirs = 0u8;
        let hit_wall = |dx: i32, dz: i32| -> bool {
            let mut cx = x + dx * step;
            let mut cz = z + dz * step;
            while cx >= x0 && cx <= x1 && cz >= z0 && cz <= z1 {
                if has_wall_mass.contains(&(cx, cz)) {
                    return true;
                }
                cx += dx * step;
                cz += dz * step;
            }
            false
        };
        if hit_wall(1, 0) {
            enclosed_dirs += 1;
        }
        if hit_wall(-1, 0) {
            enclosed_dirs += 1;
        }
        if hit_wall(0, 1) {
            enclosed_dirs += 1;
        }
        if hit_wall(0, -1) {
            enclosed_dirs += 1;
        }
        if enclosed_dirs >= 3 {
            interior_col_set.insert((x, z));
        }
    }

    // Remove the outer perimeter wall shell ring itself from `interior_col_set` IF that column is solid
    // wall while having an interior hollow neighbor OR sits on the outer wall boundary (`<= 2` enclosed
    // neighbors inside `interior_col_set`). Wait: for a 100% solid brick box, every interior column
    // inside `x0+1..x1-1, z0+1..z1-1` has 4 enclosed directions and IS properly in `interior_col_set`!
    // Exclude perimeter wall columns that are adjacent to non-wall exterior air at mid-wall height so
    // hollow building walls aren't double-counted as "solid-filled interior"!
    let mut true_interior_cols: HashSet<(i32, i32)> = HashSet::new();
    let mid_y = ((wall_y0 + wall_y1) / 2).max(wall_y0);
    for &(x, z) in &interior_col_set {
        let is_outer_wall_col = has_wall_mass.contains(&(x, z))
            && !is_walkable_passable(world, x, mid_y, z)
            && [(step, 0), (-step, 0), (0, step), (0, -step)]
                .iter()
                .any(|&(dx, dz)| !interior_col_set.contains(&(x + dx, z + dz)));
        if !is_outer_wall_col {
            true_interior_cols.insert((x, z));
        }
    }

    let interior_cols = true_interior_cols.len();
    if interior_cols < 12 {
        // Tiny gazebo / spire / monument footprint — interior room check not applicable
        return SpatialInteriorReport {
            axis_score: 0.78,
            applicable: false,
            interior_cols,
            walkable_cells: 0,
            reachable_cells: 0,
            interior_hollow_ratio: 1.0,
            mean_headroom: 3.0,
            entry_connected: true,
            loss: 0.0,
            defects: Vec::new(),
        };
    }

    // 3. Measure walkable standable cells, hollow cavity ratio, and headroom inside `true_interior_cols`
    //    strictly within the primary ground-floor story (`y0+1 ..= main_story_top`, capped at the lowest
    //    ceiling slab above any interior air pocket so hollow pitched-roof attics above a solid-filled
    //    ground-floor block mass NEVER disguise a solid movie-set shell!).
    let mut walkable_set: HashSet<(i32, i32, i32)> = HashSet::new();
    let mut total_cavity_voxels = 0usize;
    let mut passable_cavity_voxels = 0usize;
    let mut headroom_sum = 0.0f64;
    let mut headroom_cnt = 0usize;

    let cavity_y0 = (y0 + 1).min(y1);
    let story_cap = (y0 + (span_y * 45 / 100).clamp(3, 6)).min(y1);
    for &(x, z) in &true_interior_cols {
        let ceil_y = roof_top.get(&(x, z)).copied().unwrap_or(story_cap + 1);
        let top_scan = (ceil_y - 1).min(story_cap).max(cavity_y0);
        for y in cavity_y0..=top_scan {
            total_cavity_voxels += 1;
            if is_walkable_passable(world, x, y, z) {
                passable_cavity_voxels += 1;
            }
            if is_standable(world, x, y, z) {
                walkable_set.insert((x, y, z));
                let mut hr = 2.0f64;
                let mut hy = y + 2;
                while hy < ceil_y && hy <= y + 7 && is_walkable_passable(world, x, hy, z) {
                    hr += 1.0;
                    hy += 1;
                }
                headroom_sum += hr;
                headroom_cnt += 1;
            }
        }
    }

    let walkable_cells = walkable_set.len();
    let interior_hollow_ratio = if total_cavity_voxels > 0 {
        passable_cavity_voxels as f64 / total_cavity_voxels as f64
    } else {
        0.0
    };
    let mean_headroom = if headroom_cnt > 0 {
        headroom_sum / headroom_cnt as f64
    } else {
        0.0
    };

    // 4. 3D Exterior-to-Interior Walkability BFS (handles doors, gates, open verandas, stairs,
    //    AND open-sky courtyards inside walled compounds!)
    let mut reachable_cells = 0usize;
    if walkable_cells > 0 {
        let bx0 = x0 - 2;
        let bx1 = x1 + 2;
        let bz0 = z0 - 2;
        let bz1 = z1 + 2;
        let by0 = (ground_y - 1).min(y0);
        let by1 = (wall_y1 + 2).min(y1);

        let mut visited: HashSet<(i32, i32, i32)> = HashSet::new();
        let mut q: VecDeque<(i32, i32, i32)> = VecDeque::new();

        // Seed all standable open-sky exterior cells in the bounding envelope (outside perimeter
        // OR open-sky courtyard directly facing doors, strictly excluding `true_interior_cols`!)
        let seed_y_max = (y0 + 4).max(ground_y + 3).min(by1);
        let mut sz = bz0;
        while sz <= bz1 {
            let mut sx = bx0;
            while sx <= bx1 {
                if !true_interior_cols.contains(&(sx, sz)) && !roof_top.contains_key(&(sx, sz)) {
                    for sy in by0..=seed_y_max {
                        if is_standable(world, sx, sy, sz) && visited.insert((sx, sy, sz)) {
                            q.push_back((sx, sy, sz));
                        }
                    }
                }
                sx += step;
            }
            sz += step;
        }

        const MAX_BFS_VISITS: usize = 16_000;
        let mut visits = 0usize;
        while let Some((cx, cy, cz)) = q.pop_front() {
            visits += 1;
            if visits > MAX_BFS_VISITS {
                break;
            }
            if walkable_set.contains(&(cx, cy, cz)) {
                reachable_cells += 1;
            }
            for &(dx, dz) in &[(step, 0), (-step, 0), (0, step), (0, -step)] {
                let nx = cx + dx;
                let nz = cz + dz;
                if nx < bx0 || nx > bx1 || nz < bz0 || nz > bz1 {
                    continue;
                }
                for dy in [-1i32, 0, 1] {
                    let ny = cy + dy;
                    if ny < by0 || ny > by1 {
                        continue;
                    }
                    if visited.contains(&(nx, ny, nz)) {
                        continue;
                    }
                    // When stepping up +1, head clearance above current cell `(cx, cy+2, cz)` must be open
                    if dy == 1 && !is_walkable_passable(world, cx, cy + 2, cz) {
                        continue;
                    }
                    if is_standable(world, nx, ny, nz) {
                        visited.insert((nx, ny, nz));
                        q.push_back((nx, ny, nz));
                    }
                }
            }
        }
    }

    let entry_connected = reachable_cells > 0;
    let reachable_ratio = if walkable_cells > 0 {
        (reachable_cells as f64 / walkable_cells as f64).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let hollow_norm = (interior_hollow_ratio / 0.55).clamp(0.0, 1.0);
    let headroom_norm = ((mean_headroom - 1.5).max(0.0) / 2.2).clamp(0.0, 1.0);
    let walk_coverage = (walkable_cells as f64 / interior_cols.max(1) as f64).clamp(0.0, 1.0);

    let mut defects: Vec<Value> = Vec::new();
    let mut loss = 0.0f64;
    let min_walk_req = (interior_cols / 5).max(4);
    let is_solid_shell = walkable_cells < min_walk_req || interior_hollow_ratio < 0.22;

    if is_solid_shell {
        loss = 18.0;
        defects.push(json!({
            "code": "SOLID_HOLLOWLESS_SHELL",
            "severity": "fixable",
            "interior_cols": interior_cols,
            "walkable_cells": walkable_cells,
            "interior_hollow_pct": (interior_hollow_ratio * 100.0).round(),
            "message": format!(
                "Building interior is solid-filled / unwalkable ({} walkable cells across {} interior footprint cols, {:.0}% hollow). Carve real rooms with >=2.5-block headroom and a walkable entrance, or declare `intent.require_interior=false` for solid monuments/statues.",
                walkable_cells, interior_cols, interior_hollow_ratio * 100.0
            )
        }));
    } else if !entry_connected {
        loss = 12.0;
        defects.push(json!({
            "code": "UNREACHABLE_SEALED_INTERIOR",
            "severity": "fixable",
            "interior_cols": interior_cols,
            "walkable_cells": walkable_cells,
            "reachable_cells": 0,
            "message": format!(
                "Building has a hollow interior ({} walkable cells) but ZERO walkable doorway/archway/veranda connecting exterior ground to the interior. Add an accessible doorway (`*_door`, open portal, or entry steps).",
                walkable_cells
            )
        }));
    }

    let axis_score = if is_solid_shell {
        (hollow_norm * 0.15).clamp(0.0, 0.15)
    } else if !entry_connected {
        (hollow_norm * 0.25 + headroom_norm * 0.15 + walk_coverage * 0.10).clamp(0.0, 0.45)
    } else {
        (hollow_norm * 0.25 + headroom_norm * 0.25 + walk_coverage * 0.20 + reachable_ratio * 0.30)
            .clamp(0.0, 1.0)
    };

    SpatialInteriorReport {
        axis_score,
        applicable: true,
        interior_cols,
        walkable_cells,
        reachable_cells,
        interior_hollow_ratio,
        mean_headroom,
        entry_connected,
        loss,
        defects,
    }
}
