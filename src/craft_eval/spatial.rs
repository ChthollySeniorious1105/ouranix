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
    pub sealed_rooms_count: usize,
    pub sealed_room_bounds: Vec<[i32; 6]>,
    pub unreachable_upper_floors_count: usize,
    pub unreachable_upper_floor_bounds: Vec<[i32; 6]>,
    pub loss: f64,
    pub defects: Vec<Value>,
}

fn is_climbable(world: &World, x: i32, y: i32, z: i32) -> bool {
    let id = world.get_id(x, y, z);
    if id == 0 {
        return false;
    }
    matches!(
        world.palette.vis(id).base_name.as_str(),
        "ladder" | "scaffolding" | "vine" | "weeping_vines" | "twisting_vines"
    )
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
    if bn.ends_with("_door")
        || bn.ends_with("_fence_gate")
        || matches!(
            bn,
            "ladder" | "scaffolding" | "vine" | "weeping_vines" | "twisting_vines"
        )
    {
        return true;
    }
    matches!(
        vis.shape,
        BlockShape::Door { .. }
            | BlockShape::FenceGate { .. }
            | BlockShape::Carpet
            | BlockShape::PressurePlate
            | BlockShape::Button { .. }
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

#[derive(Clone, Copy)]
struct SkyQueryCtx {
    y_min: i32,
    y1: i32,
    ground_y: i32,
}

/// Cached highest solid non-passable architectural voxel Y in column `(x, z)` up to `y1`,
/// making repeated `is_open_sky_at` & 3x3 courtyard queries inside 3D BFS O(1) per column!
fn cached_top_solid_arch_y(
    world: &World,
    cache: &mut HashMap<(i32, i32), i32>,
    x: i32,
    z: i32,
    ctx: SkyQueryCtx,
) -> i32 {
    if let Some(&ty) = cache.get(&(x, z)) {
        return ty;
    }
    let mut top = i32::MIN;
    let lo = ctx.y_min.max(ctx.ground_y + 1);
    if lo <= ctx.y1 {
        for yy in (lo..=ctx.y1).rev() {
            let id = world.get_id(x, yy, z);
            if id != 0
                && is_arch_voxel(world, x, yy, z, id, ctx.ground_y)
                && !is_walkable_passable(world, x, yy, z)
            {
                top = yy;
                break;
            }
        }
    }
    cache.insert((x, z), top);
    top
}

/// True iff column `(x, z)` has open sky above player head height (`y + 2 ..= y1`) with zero
/// solid architectural roof/canopy overhead.
#[inline]
fn is_open_sky_at(
    world: &World,
    sky_cache: &mut HashMap<(i32, i32), i32>,
    x: i32,
    y: i32,
    z: i32,
    ctx: SkyQueryCtx,
) -> bool {
    cached_top_solid_arch_y(world, sky_cache, x, z, ctx) < y + 2
}

/// True iff `(x, y, z)` represents genuine exterior / open-sky courtyard arrival (either outside
/// the room's wall ring with open sky, OR inside a >= 3x3 open-sky courtyard patch — never a
/// single-block roof pinhole inside a sealed room).
fn is_exterior_exit_cell(
    world: &World,
    sky_cache: &mut HashMap<(i32, i32), i32>,
    pos: (i32, i32, i32),
    room_xz: [i32; 4],
    ctx: SkyQueryCtx,
) -> bool {
    let (x, y, z) = pos;
    if !is_open_sky_at(world, sky_cache, x, y, z, ctx) {
        return false;
    }
    let [rx0, rz0, rx1, rz1] = room_xz;
    if x < rx0 - 1 || x > rx1 + 1 || z < rz0 - 1 || z > rz1 + 1 {
        return true;
    }
    // Strictly outside the room footprint on an adjacent open-sky terrace/porch (e.g. `z == rz1 + 1`)
    // with >= 2 contiguous open-sky exterior cells (prevents a 1-block wall notch from counting).
    let outside_room = x < rx0 || x > rx1 || z < rz0 || z > rz1;
    if outside_room {
        let ext_sky_nb = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dz)| {
            let (nx, nz) = (x + dx, z + dz);
            (nx < rx0 || nx > rx1 || nz < rz0 || nz > rz1)
                && is_open_sky_at(world, sky_cache, nx, y, nz, ctx)
        });
        if ext_sky_nb {
            return true;
        }
    }
    // Inside a courtyard enclosed by wings: require a genuine >= 3x3 open-sky courtyard patch
    // (ALL 9 cells open to sky — so a 1x1 or 2x2 roof hole inside a sealed room NEVER counts as an exit!)
    for dz in -1..=1 {
        for dx in -1..=1 {
            if !is_open_sky_at(world, sky_cache, x + dx, y, z + dz, ctx) {
                return false;
            }
        }
    }
    true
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
            sealed_rooms_count: 0,
            sealed_room_bounds: Vec::new(),
            unreachable_upper_floors_count: 0,
            unreachable_upper_floor_bounds: Vec::new(),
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
            sealed_rooms_count: 0,
            sealed_room_bounds: Vec::new(),
            unreachable_upper_floors_count: 0,
            unreachable_upper_floor_bounds: Vec::new(),
            loss: 0.0,
            defects: Vec::new(),
        };
    }

    // 3. Measure walkable standable cells, hollow cavity ratio, and headroom inside `true_interior_cols`.
    //    For flat-ground buildings (`span_y <= 16`), scan strictly within the ground-floor story
    //    (`y0+1 ..= story_cap`) so a hollow pitched-roof attic above a solid-filled ground-floor box
    //    NEVER disguises a solid movie-set shell.
    //    For terraced / cliffside / high-plinth compounds (`span_y > 16`, where `y0` is the bottom of
    //    a solid cliff/plinth 10-35 blocks below the building's actual entrance floor), also discover
    //    genuine walled elevated story rooms (`y_room <= ceil_y - 3`, enclosed on >=2 cardinal sides)
    //    and separate solid lower-terrace / open-courtyard cliff columns from roofed building rooms!
    let mut walkable_set: HashSet<(i32, i32, i32)> = HashSet::new();
    let mut upper_walkable_set: HashSet<(i32, i32, i32)> = HashSet::new();
    let mut total_cavity_voxels = 0usize;
    let mut passable_cavity_voxels = 0usize;
    let mut headroom_sum = 0.0f64;
    let mut headroom_cnt = 0usize;
    let mut elevated_room_cols = 0usize;
    let mut terrace_only_cols = 0usize;
    let mut terrace_only_cavity_voxels = 0usize;

    let cavity_y0 = y0.min(y1);
    let story_cap = (y0 + (span_y * 45 / 100).clamp(3, 6)).min(y1);
    let elev_room_max_y = y0 + (span_y * 78 / 100);
    let lower_terrace_max_y = y0 + (span_y * 55 / 100);

    let is_walled_room_cell = |wx: i32, wy: i32, wz: i32| -> bool {
        let mut wall_dirs = 0u8;
        for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
            for dist in 1..=20 {
                let nx = wx + dx * dist;
                let nz = wz + dz * dist;
                if nx < x0 || nx > x1 || nz < z0 || nz > z1 {
                    break;
                }
                let nid = world.get_id(nx, wy + 1, nz);
                if nid != 0
                    && is_arch_voxel(world, nx, wy + 1, nz, nid, ground_y)
                    && !is_walkable_passable(world, nx, wy + 1, nz)
                {
                    wall_dirs += 1;
                    break;
                }
            }
            if wall_dirs >= 2 {
                return true;
            }
        }
        false
    };

    let is_vertical_walled_upper_story = |wx: i32, wy: i32, wz: i32| -> bool {
        let is_vert_wall_voxel = |x: i32, y: i32, z: i32| -> bool {
            let id = world.get_id(x, y, z);
            if id == 0
                || !is_arch_voxel(world, x, y, z, id, ground_y)
                || is_walkable_passable(world, x, y, z)
            {
                return false;
            }
            let vis = world.palette.vis(id);
            vis.shape == BlockShape::FullCube
                || matches!(vis.shape, BlockShape::PaneThin | BlockShape::Door { .. })
        };
        let mut wall_dirs = 0u8;
        for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
            for dist in 1..=20 {
                let nx = wx + dx * dist;
                let nz = wz + dz * dist;
                if nx < x0 || nx > x1 || nz < z0 || nz > z1 {
                    break;
                }
                let nid = world.get_id(nx, wy + 1, nz);
                if nid != 0
                    && is_arch_voxel(world, nx, wy + 1, nz, nid, ground_y)
                    && !is_walkable_passable(world, nx, wy + 1, nz)
                {
                    // Genuine upper-story perimeter walls stand vertically for >=3 consecutive
                    // blocks (`wy`, `wy+1`, `wy+2`), allowing 1-block recessed windows whose sill
                    // or lintel sits 1 block outward at `(nx+dx, y, nz+dz)`. Inward-sloping roof
                    // attics have open sky at BOTH `(nx, wy+2, nz)` and `(nx+dx, wy+2, nz+dz)`!
                    let wall_at_lo =
                        is_vert_wall_voxel(nx, wy, nz) || is_vert_wall_voxel(nx + dx, wy, nz + dz);
                    let wall_at_mid = is_vert_wall_voxel(nx, wy + 1, nz);
                    let wall_at_hi = is_vert_wall_voxel(nx, wy + 2, nz)
                        || is_vert_wall_voxel(nx + dx, wy + 2, nz + dz);
                    if wall_at_lo && wall_at_mid && wall_at_hi {
                        wall_dirs += 1;
                    }
                    break;
                }
            }
        }
        wall_dirs >= 3
    };

    for &(x, z) in &true_interior_cols {
        let ceil_y = roof_top.get(&(x, z)).copied().unwrap_or(story_cap + 1);
        let top_scan = (ceil_y - 1).min(story_cap).max(cavity_y0);
        let mut col_tot = 0usize;
        let mut col_pass = 0usize;
        let mut col_walk = 0usize;
        for y in cavity_y0..=top_scan {
            let passable = is_walkable_passable(world, x, y, z);
            // Do not penalize a solid raised floor slab sitting at `y == y0` as solid room fill,
            // while still checking `y == y0` when a hall's floor is flush with `ground_y`!
            if y > cavity_y0 || passable {
                col_tot += 1;
                if passable {
                    col_pass += 1;
                }
            }
            if is_standable(world, x, y, z) {
                col_walk += 1;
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

        // Cliffside / high-plinth building whose real floor sits above the solid cliff base `story_cap`
        if span_y > 16 && col_walk == 0 && ceil_y > story_cap + 3 {
            let scan_hi = (ceil_y - 3).min(elev_room_max_y);
            let mut found_floor: Option<i32> = None;
            for y in (story_cap + 1)..=scan_hi {
                if is_standable(world, x, y, z) && is_walled_room_cell(x, y, z) {
                    found_floor = Some(y);
                    break;
                }
            }
            if let Some(y_room) = found_floor {
                elevated_room_cols += 1;
                col_tot = 0;
                col_pass = 0;
                let room_hi = (ceil_y - 1).min(y_room + 5);
                for y in y_room..=room_hi {
                    col_tot += 1;
                    if is_walkable_passable(world, x, y, z) {
                        col_pass += 1;
                    }
                    if is_standable(world, x, y, z) {
                        col_walk += 1;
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
        }

        // Also scan genuine vertical-walled upper stories starting at `y0 + 4` (right where the
        // ground-story check `ry0 <= y0 + 3` ends, closing any gap up to `story_cap`) so 2nd/3rd
        // floors of multi-story halls/houses are ALWAYS verified for vertical reachability!
        let upper_lo = (y0 + 4).max(cavity_y0 + 3);
        let upper_hi = (ceil_y - 3).min(y1 - 2);
        if upper_lo <= upper_hi {
            for y in upper_lo..=upper_hi {
                if is_standable(world, x, y, z) && is_vertical_walled_upper_story(x, y, z) {
                    upper_walkable_set.insert((x, y, z));
                }
            }
        }

        total_cavity_voxels += col_tot;
        passable_cavity_voxels += col_pass;
        if col_walk == 0 && col_pass == 0 && ceil_y <= lower_terrace_max_y {
            terrace_only_cols += 1;
            terrace_only_cavity_voxels += col_tot;
        }
    }

    let mut eff_interior_cols = interior_cols;
    if span_y > 16
        && (elevated_room_cols >= 16 || walkable_set.len() >= 48)
        && terrace_only_cols > 0
        && interior_cols > terrace_only_cols + 12
    {
        eff_interior_cols = interior_cols - terrace_only_cols;
        total_cavity_voxels = total_cavity_voxels.saturating_sub(terrace_only_cavity_voxels);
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

    // 4. Per-Chamber 3D-Walkable Component Clustering + Stride-1 Outward Reachability BFS:
    //    Partition `walkable_set` directly by 3D walkable adjacency (NEVER across solid walls, so an
    //    exterior eave-overhang sidewalk can NEVER merge with a sealed interior chamber!), then run a
    //    stride-1 outward 3D walk from each chamber toward genuine open-sky exterior / >=3x3 courtyards.
    //    Works identically at 96x96, 512x512, and 2048x2048: zero lawn-budget exhaustion & zero 1-block door skips!
    let mut reachable_cells = 0usize;
    let mut sealed_room_bounds: Vec<[i32; 6]> = Vec::new();
    let mut ground_story_sealed = false;
    let mut total_room_components = 0usize;
    let mut reachable_room_components = 0usize;
    if walkable_cells > 0 {
        let mut seen_walk: HashSet<(i32, i32, i32)> = HashSet::with_capacity(walkable_set.len());
        let mut room_components: Vec<Vec<(i32, i32, i32)>> = Vec::new();
        let mut sorted_walk: Vec<(i32, i32, i32)> = walkable_set.iter().copied().collect();
        sorted_walk.sort_unstable();

        for start_cell in sorted_walk {
            if !seen_walk.insert(start_cell) {
                continue;
            }
            let mut comp_walk = Vec::new();
            let mut cq = VecDeque::new();
            cq.push_back(start_cell);
            while let Some((cx, cy, cz)) = cq.pop_front() {
                comp_walk.push((cx, cy, cz));
                for &(dx, dz) in &[(step, 0), (-step, 0), (0, step), (0, -step)] {
                    let nx = cx + dx;
                    let nz = cz + dz;
                    for dy in [-1i32, 0, 1] {
                        let nb = (nx, cy + dy, nz);
                        if walkable_set.contains(&nb) && seen_walk.insert(nb) {
                            cq.push_back(nb);
                        }
                    }
                }
            }
            if !comp_walk.is_empty() {
                room_components.push(comp_walk);
            }
        }

        // Largest chambers first so primary halls/buildings are always evaluated within budget
        room_components.sort_by_key(|a| std::cmp::Reverse(a.len()));

        let global_bx0 = x0 - 4;
        let global_bx1 = x1 + 4;
        let global_bz0 = z0 - 4;
        let global_bz1 = z1 + 4;
        let by0 = (ground_y - 2).min(y0);
        let by1 = y1;
        const MAX_ROOM_BFS_VISITS: usize = 8_000;
        let mut sky_cache: HashMap<(i32, i32), i32> = HashMap::with_capacity(roof_top.len() * 2);
        for (&pos, &ry) in &roof_top {
            sky_cache.insert(pos, ry);
        }

        type UnreachedGroundCand = (Vec<(i32, i32, i32)>, [i32; 6], i32);
        let mut reachable_cells_set: HashSet<(i32, i32, i32)> = HashSet::new();
        let mut unreached_ground_candidates: Vec<UnreachedGroundCand> = Vec::new();

        for comp_walk in room_components.into_iter().take(24) {
            total_room_components += 1;
            let mut rx0 = i32::MAX;
            let mut rx1 = i32::MIN;
            let mut rz0 = i32::MAX;
            let mut rz1 = i32::MIN;
            let mut ry0 = i32::MAX;
            let mut ry1 = i32::MIN;
            for &(cx, wy, cz) in &comp_walk {
                rx0 = rx0.min(cx);
                rx1 = rx1.max(cx);
                rz0 = rz0.min(cz);
                rz1 = rz1.max(cz);
                ry0 = ry0.min(wy);
                ry1 = ry1.max(wy);
            }
            let room_xz = [rx0, rz0, rx1, rz1];
            let lbx0 = (rx0 - 16).max(global_bx0);
            let lbx1 = (rx1 + 16).min(global_bx1);
            let lbz0 = (rz0 - 16).max(global_bz0);
            let lbz1 = (rz1 + 16).min(global_bz1);
            let lby0 = by0;
            let lby1 = (ry1 + 5).min(by1);

            let mut visited: HashSet<(i32, i32, i32)> = HashSet::new();
            let mut q: VecDeque<(i32, i32, i32)> = VecDeque::new();

            // Seed up to 16 evenly spaced walkable interior cells from this isolated chamber
            let seed_stride = (comp_walk.len() / 16).max(1);
            for (idx, &cell) in comp_walk.iter().enumerate() {
                if idx % seed_stride == 0 && visited.insert(cell) {
                    q.push_back(cell);
                }
            }
            if q.is_empty()
                && let Some(&first) = comp_walk.first()
                && visited.insert(first)
            {
                q.push_back(first);
            }

            let mut found_exit = false;
            let mut visits = 0usize;
            while let Some((cx, cy, cz)) = q.pop_front() {
                visits += 1;
                if visits > MAX_ROOM_BFS_VISITS {
                    break;
                }
                if is_exterior_exit_cell(
                    world,
                    &mut sky_cache,
                    (cx, cy, cz),
                    room_xz,
                    SkyQueryCtx {
                        y_min: by0 + 2,
                        y1,
                        ground_y,
                    },
                ) {
                    found_exit = true;
                    break;
                }
                // Vertical ladder / scaffolding climbing
                if is_climbable(world, cx, cy, cz) || is_climbable(world, cx, cy - 1, cz) {
                    for dy in [-1i32, 1] {
                        let ny = cy + dy;
                        if ny >= lby0
                            && ny <= lby1
                            && !visited.contains(&(cx, ny, cz))
                            && is_walkable_passable(world, cx, ny, cz)
                            && is_walkable_passable(world, cx, ny + 1, cz)
                            && (is_climbable(world, cx, ny, cz)
                                || is_climbable(world, cx, cy, cz)
                                || is_solid_floor_block(world, cx, ny - 1, cz))
                        {
                            visited.insert((cx, ny, cz));
                            q.push_back((cx, ny, cz));
                        }
                    }
                }
                for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let nx = cx + dx;
                    let nz = cz + dz;
                    if nx < lbx0 || nx > lbx1 || nz < lbz0 || nz > lbz1 {
                        continue;
                    }
                    for dy in [-1i32, 0, 1] {
                        let ny = cy + dy;
                        if ny < lby0 || ny > lby1 {
                            continue;
                        }
                        if visited.contains(&(nx, ny, nz)) {
                            continue;
                        }
                        // When stepping up +1, head clearance above current cell `(cx, cy+2, cz)` must be open
                        if dy == 1 && !is_walkable_passable(world, cx, cy + 2, cz) {
                            continue;
                        }
                        if is_standable(world, nx, ny, nz)
                            || (is_climbable(world, nx, ny, nz)
                                && is_walkable_passable(world, nx, ny + 1, nz))
                        {
                            visited.insert((nx, ny, nz));
                            q.push_back((nx, ny, nz));
                        }
                    }
                }
            }

            if found_exit {
                reachable_room_components += 1;
                reachable_cells += comp_walk.len();
                reachable_cells_set.extend(comp_walk.iter().copied());
            } else {
                // Only flag significant ground-story chambers (ignore tiny 2x2 decorative niches or
                // un-staired upper-story lofts above `y0 + 3`).
                let min_sig_walk = if step >= 2 { 4 } else { 12 };
                let is_ground_story = ry0 <= y0 + 3;
                if comp_walk.len() >= min_sig_walk && is_ground_story {
                    // For single-building bounds (`span <= 96`), pass the full `primary_bounds` so
                    // fixer's >= 30% canopy-overlap guardrail stays exact; for mega-compounds (`> 96`),
                    // emit a tight local building envelope around the sealed room!
                    let sb = if span_x.max(span_z) <= 96 {
                        primary_bounds
                    } else {
                        [
                            (rx0 - 4).max(x0),
                            (ry0 - 1).max(y0),
                            (rz0 - 4).max(z0),
                            (rx1 + 4).min(x1),
                            (ry1 + 10).min(y1),
                            (rz1 + 4).min(z1),
                        ]
                    };
                    unreached_ground_candidates.push((comp_walk, sb, ry0));
                }
            }
        }

        // Distinguish genuine walled-off sealed chambers from elevated interior props/machinery/
        // boilers/ledges standing INSIDE an already-reachable open room (`ry0 > y0` where stepping
        // horizontally off the prop drops uninterrupted through open air onto `reachable_cells_set`).
        for (comp_walk, sb, ry0) in unreached_ground_candidates {
            let is_interior_prop_ledge = ry0 > y0
                && !reachable_cells_set.is_empty()
                && comp_walk.iter().any(|&(cx, cy, cz)| {
                    [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dz)| {
                        let nx = cx + dx;
                        let nz = cz + dz;
                        if !is_walkable_passable(world, nx, cy, nz)
                            || !is_walkable_passable(world, nx, cy + 1, nz)
                        {
                            return false;
                        }
                        for drop in 1..=6 {
                            let ny = cy - drop;
                            if ny < by0 {
                                break;
                            }
                            if reachable_cells_set.contains(&(nx, ny, nz)) {
                                return true;
                            }
                            if !is_walkable_passable(world, nx, ny, nz) {
                                break;
                            }
                        }
                        false
                    })
                });
            if is_interior_prop_ledge {
                continue;
            }
            ground_story_sealed = true;
            if !sealed_room_bounds.contains(&sb) {
                sealed_room_bounds.push(sb);
            }
        }
    }

    // 4b. Verify reachability of substantial vertical-walled upper stories (`upper_walkable_set`):
    //     Walk outward (including descending stairs/ladders all the way to ground exit) and flag any
    //     disconnected upper story as a hard blocking `UNREACHABLE_UPPER_FLOOR` defect!
    let mut unreachable_upper_floor_bounds: Vec<[i32; 6]> = Vec::new();
    if !upper_walkable_set.is_empty() {
        let mut seen_up: HashSet<(i32, i32, i32)> =
            HashSet::with_capacity(upper_walkable_set.len());
        let mut up_comps: Vec<Vec<(i32, i32, i32)>> = Vec::new();
        let mut sorted_up: Vec<(i32, i32, i32)> = upper_walkable_set.iter().copied().collect();
        sorted_up.sort_unstable();
        for sc in sorted_up {
            if !seen_up.insert(sc) {
                continue;
            }
            let mut comp = Vec::new();
            let mut cq = VecDeque::new();
            cq.push_back(sc);
            while let Some((cx, cy, cz)) = cq.pop_front() {
                comp.push((cx, cy, cz));
                for &(dx, dz) in &[(step, 0), (-step, 0), (0, step), (0, -step)] {
                    for dy in [-1i32, 0, 1] {
                        let nb = (cx + dx, cy + dy, cz + dz);
                        if upper_walkable_set.contains(&nb) && seen_up.insert(nb) {
                            cq.push_back(nb);
                        }
                    }
                }
            }
            if !comp.is_empty() {
                up_comps.push(comp);
            }
        }
        up_comps.sort_by_key(|a| std::cmp::Reverse(a.len()));

        let global_bx0 = x0 - 4;
        let global_bx1 = x1 + 4;
        let global_bz0 = z0 - 4;
        let global_bz1 = z1 + 4;
        let by0 = (ground_y - 2).min(y0);
        let by1 = y1;
        let mut sky_cache: HashMap<(i32, i32), i32> = HashMap::with_capacity(roof_top.len() * 2);
        for (&pos, &ry) in &roof_top {
            sky_cache.insert(pos, ry);
        }
        let min_sig_upper = if step >= 2 { 6 } else { 16 };

        for comp in up_comps.into_iter().take(12) {
            if comp.len() < min_sig_upper {
                continue;
            }
            let (mut rx0, mut rx1) = (i32::MAX, i32::MIN);
            let (mut rz0, mut rz1) = (i32::MAX, i32::MIN);
            let (mut ry0, mut ry1) = (i32::MAX, i32::MIN);
            for &(cx, wy, cz) in &comp {
                rx0 = rx0.min(cx);
                rx1 = rx1.max(cx);
                rz0 = rz0.min(cz);
                rz1 = rz1.max(cz);
                ry0 = ry0.min(wy);
                ry1 = ry1.max(wy);
            }
            if (rx1 - rx0 + 1) < 3 || (rz1 - rz0 + 1) < 3 {
                continue;
            }
            let room_xz = [rx0, rz0, rx1, rz1];
            let lbx0 = (rx0 - 16).max(global_bx0);
            let lbx1 = (rx1 + 16).min(global_bx1);
            let lbz0 = (rz0 - 16).max(global_bz0);
            let lbz1 = (rz1 + 16).min(global_bz1);

            let mut visited: HashSet<(i32, i32, i32)> = HashSet::new();
            let mut q: VecDeque<(i32, i32, i32)> = VecDeque::new();
            let seed_stride = (comp.len() / 16).max(1);
            for (idx, &cell) in comp.iter().enumerate() {
                if idx % seed_stride == 0 && visited.insert(cell) {
                    q.push_back(cell);
                }
            }
            if q.is_empty()
                && let Some(&first) = comp.first()
                && visited.insert(first)
            {
                q.push_back(first);
            }
            let mut found_exit = false;
            let mut visits = 0usize;
            while let Some((cx, cy, cz)) = q.pop_front() {
                visits += 1;
                if visits > 12_000 {
                    break;
                }
                if is_exterior_exit_cell(
                    world,
                    &mut sky_cache,
                    (cx, cy, cz),
                    room_xz,
                    SkyQueryCtx {
                        y_min: by0 + 2,
                        y1,
                        ground_y,
                    },
                ) {
                    found_exit = true;
                    break;
                }
                if is_climbable(world, cx, cy, cz) || is_climbable(world, cx, cy - 1, cz) {
                    for dy in [-1i32, 1] {
                        let ny = cy + dy;
                        if ny >= by0
                            && ny <= by1
                            && !visited.contains(&(cx, ny, cz))
                            && is_walkable_passable(world, cx, ny, cz)
                            && is_walkable_passable(world, cx, ny + 1, cz)
                            && (is_climbable(world, cx, ny, cz)
                                || is_climbable(world, cx, cy, cz)
                                || is_solid_floor_block(world, cx, ny - 1, cz))
                        {
                            visited.insert((cx, ny, cz));
                            q.push_back((cx, ny, cz));
                        }
                    }
                }
                for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let nx = cx + dx;
                    let nz = cz + dz;
                    if nx < lbx0 || nx > lbx1 || nz < lbz0 || nz > lbz1 {
                        continue;
                    }
                    for dy in [-1i32, 0, 1] {
                        let ny = cy + dy;
                        if ny < by0 || ny > by1 || visited.contains(&(nx, ny, nz)) {
                            continue;
                        }
                        if dy == 1 && !is_walkable_passable(world, cx, cy + 2, cz) {
                            continue;
                        }
                        if is_standable(world, nx, ny, nz)
                            || (is_climbable(world, nx, ny, nz)
                                && is_walkable_passable(world, nx, ny + 1, nz))
                        {
                            visited.insert((nx, ny, nz));
                            q.push_back((nx, ny, nz));
                        }
                    }
                }
            }
            if !found_exit {
                let ub = [rx0, ry0, rz0, rx1, ry1.max(ry0 + 2), rz1];
                if !unreachable_upper_floor_bounds.contains(&ub) {
                    unreachable_upper_floor_bounds.push(ub);
                }
            }
        }
    }

    let sealed_rooms_count = sealed_room_bounds.len();
    let unreachable_upper_floors_count = unreachable_upper_floor_bounds.len();
    let entry_connected = if reachable_cells == 0 || ground_story_sealed {
        false
    } else if total_room_components > 1 && span_x.max(span_z) > 96 {
        sealed_rooms_count == 0
    } else {
        reachable_room_components > 0
    };
    let reachable_ratio = if walkable_cells > 0 {
        (reachable_cells as f64 / walkable_cells as f64).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let hollow_norm = (interior_hollow_ratio / 0.55).clamp(0.0, 1.0);
    let headroom_norm = ((mean_headroom - 1.5).max(0.0) / 2.2).clamp(0.0, 1.0);
    let walk_coverage = (walkable_cells as f64 / eff_interior_cols.max(1) as f64).clamp(0.0, 1.0);

    let mut defects: Vec<Value> = Vec::new();
    let mut loss = 0.0f64;
    let min_walk_req = (eff_interior_cols / 5).max(4);
    let is_solid_shell = walkable_cells < min_walk_req || interior_hollow_ratio < 0.22;

    if is_solid_shell {
        loss = 18.0;
        defects.push(json!({
            "code": "SOLID_HOLLOWLESS_SHELL",
            "severity": "fixable",
            "interior_cols": eff_interior_cols,
            "walkable_cells": walkable_cells,
            "interior_hollow_pct": (interior_hollow_ratio * 100.0).round(),
            "message": format!(
                "Building interior is solid-filled / unwalkable ({} walkable cells across {} interior footprint cols, {:.0}% hollow). Carve real rooms with >=2.5-block headroom and a walkable entrance, or declare `intent.require_interior=false` for solid monuments/statues.",
                walkable_cells, eff_interior_cols, interior_hollow_ratio * 100.0
            )
        }));
    } else if !entry_connected {
        loss = 12.0;
        defects.push(json!({
            "code": "UNREACHABLE_SEALED_INTERIOR",
            "severity": "fixable",
            "interior_cols": eff_interior_cols,
            "walkable_cells": walkable_cells,
            "reachable_cells": reachable_cells,
            "sealed_rooms_count": sealed_rooms_count.max(1),
            "sealed_room_bounds": if sealed_room_bounds.is_empty() {
                vec![primary_bounds]
            } else {
                sealed_room_bounds.clone()
            },
            "message": format!(
                "Building has a hollow interior ({} walkable cells, {} reachable, {} sealed chamber(s)) without a walkable doorway/archway/veranda connecting exterior ground to the sealed interior. Add an accessible doorway (`*_door`, open portal, or entry steps).",
                walkable_cells, reachable_cells, sealed_rooms_count.max(1)
            )
        }));
    }
    if !is_solid_shell && unreachable_upper_floors_count > 0 {
        loss = loss.max(10.0);
        defects.push(json!({
            "code": "UNREACHABLE_UPPER_FLOOR",
            "severity": "fixable",
            "blocking": true,
            "unreachable_upper_floors_count": unreachable_upper_floors_count,
            "unreachable_floor_bounds": unreachable_upper_floor_bounds.clone(),
            "message": format!(
                "Detected {} unreachable upper story chamber(s) without a walkable interior staircase or ladder connecting them to the reachable lower floor. Add `interior_staircase` / ladder or run `ouranix_fix(defect_code='UNREACHABLE_UPPER_FLOOR')`.",
                unreachable_upper_floors_count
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
        interior_cols: eff_interior_cols,
        walkable_cells,
        reachable_cells,
        interior_hollow_ratio,
        mean_headroom,
        entry_connected,
        sealed_rooms_count,
        sealed_room_bounds,
        unreachable_upper_floors_count,
        unreachable_upper_floor_bounds,
        loss,
        defects,
    }
}
