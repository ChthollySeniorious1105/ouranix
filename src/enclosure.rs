//! Structural enclosure/floating auditors, watertight roof/seam sealer, and East-Asian roof compiler.
//!
//! - **Is / Is not**: Provides read-only structural audits (`audit_enclosure`, `audit_floating`),
//!   targeted gap sealing (`seal_world_enclosure`), and curved roof geometry (`build_east_asian_roof`);
//!   not a full Minecraft physics/block-tick simulator.
//! - **Must / Must not**: `audit_floating` MUST evaluate `BlockAttachmentRule` (gravity support, hanging/wall
//!   attachment, water-surface support for `lily_pad`/`frogspawn`, submerged support for `kelp`/`seagrass`,
//!   vine support, and standing/wall signs & banners) before flagging disconnected components so `auto_repair`
//!   does not delete valid aquatic/foliage/sign blocks. Read-only audits MUST NOT mutate `World`.
//! - **Boundaries & caveats**: Diagonal-only eave ornaments have narrow exemption rules; custom/modded
//!   blocks without known attachment rules fall back to 6-neighbor BFS connectivity. Roof sealing operates
//!   strictly within the audited bounding region and may skip open courtyards without enclosing walls.

use crate::palette::BlockShape;
use crate::world::World;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

fn j_str<'a>(v: &'a Value, k: &str, d: &'a str) -> &'a str {
    v.get(k).and_then(|x| x.as_str()).unwrap_or(d)
}
fn j_i32(v: &Value, k: &str, d: i32) -> i32 {
    v.get(k)
        .and_then(|x| x.as_i64())
        .map(|n| n as i32)
        .unwrap_or(d)
}
fn j_f32(v: &Value, k: &str, d: f32) -> f32 {
    v.get(k)
        .and_then(|x| x.as_f64())
        .map(|n| n as f32)
        .unwrap_or(d)
}
fn j_bool(v: &Value, k: &str, d: bool) -> bool {
    v.get(k).and_then(|x| x.as_bool()).unwrap_or(d)
}

#[inline]
fn is_opaque_cube(world: &World, id: u16) -> bool {
    if id == 0 {
        return false;
    }
    match world.palette.id_to_vis.get(id as usize) {
        Some(vis) => vis.shape == BlockShape::FullCube && !vis.transparent && !vis.is_water,
        None => false,
    }
}

#[inline]
fn is_partial_roof_or_shell(world: &World, id: u16) -> bool {
    if id == 0 {
        return false;
    }
    match world.palette.id_to_vis.get(id as usize) {
        Some(vis) => matches!(
            vis.shape,
            BlockShape::Stair { .. } | BlockShape::SlabBottom | BlockShape::SlabTop
        ),
        None => false,
    }
}

/// True if `id` acts as a watertight architectural envelope barrier against wind/rain/sky:
/// full opaque cubes, glass blocks & glass panes, closed doors, and closed trapdoors.
#[inline]
fn is_glazed_or_closed_envelope(world: &World, id: u16) -> bool {
    if id == 0 {
        return false;
    }
    if is_opaque_cube(world, id) {
        return true;
    }
    let vis = match world.palette.id_to_vis.get(id as usize) {
        Some(v) => v,
        None => return false,
    };
    let bn = vis.base_name.as_str();
    if bn.contains("glass") {
        return true;
    }
    if bn.ends_with("_door") || bn.ends_with("_trapdoor") {
        return !vis.full_spec.contains("open=true");
    }
    false
}

/// Decorative non-envelope attachments sitting on/around roofs (lanterns, chains, fences, bars,
/// banners, signs, leaves, rods, carpets) that should not be treated as leaking roof tiles.
#[inline]
fn is_roof_top_decor_skip(world: &World, id: u16) -> bool {
    if id == 0 {
        return false;
    }
    let bn = match world.palette.id_to_vis.get(id as usize) {
        Some(v) => v.base_name.as_str(),
        None => return false,
    };
    bn.ends_with("_fence")
        || bn.ends_with("_fence_gate")
        || bn.ends_with("_bars")
        || bn.contains("chain")
        || bn.contains("lantern")
        || bn.ends_with("_leaves")
        || bn.ends_with("_wall")
        || bn.contains("banner")
        || bn.contains("sign")
        || bn == "lightning_rod"
        || bn.ends_with("_carpet")
        || bn.ends_with("_button")
        || bn.ends_with("_pressure_plate")
        || bn.contains("torch")
}

/// True if a horizontal ray/flood-fill passes through `id` as open non-sealing air/decor.
/// Crucially: glass blocks/panes, closed doors, closed trapdoors, solid cubes, slabs, stairs,
/// and stone walls BLOCK horizontal wind escape (preventing false leaks through glazed windows!).
#[inline]
fn is_wind_passable(world: &World, id: u16) -> bool {
    if id == 0 {
        return true;
    }
    if is_glazed_or_closed_envelope(world, id) || is_partial_roof_or_shell(world, id) {
        return false;
    }
    let vis = match world.palette.id_to_vis.get(id as usize) {
        Some(v) => v,
        None => return false,
    };
    let bn = vis.base_name.as_str();
    if bn.ends_with("_wall") || vis.shape == BlockShape::FullCube {
        return false;
    }
    bn.ends_with("_fence")
        || bn.ends_with("_fence_gate")
        || bn.ends_with("_door")
        || bn.ends_with("_trapdoor")
        || bn.ends_with("_bars")
        || bn.contains("chain")
        || bn.contains("lantern")
        || bn.ends_with("_leaves")
        || bn.contains("banner")
        || bn.contains("sign")
        || bn.contains("torch")
        || bn.ends_with("_carpet")
        || bn == "vine"
}

#[inline]
fn is_foliage_block(world: &World, id: u16) -> bool {
    if id == 0 {
        return false;
    }
    let bn = match world.palette.id_to_vis.get(id as usize) {
        Some(v) => v.base_name.as_str(),
        None => return false,
    };
    bn.ends_with("_leaves")
        || matches!(
            bn,
            "vine"
                | "moss_block"
                | "moss_carpet"
                | "azalea"
                | "flowering_azalea"
                | "pink_petals"
                | "fern"
                | "large_fern"
                | "bamboo"
                | "hanging_roots"
                | "spore_blossom"
                | "lily_pad"
                | "sugar_cane"
                | "dead_bush"
                | "sweet_berry_bush"
        )
}

#[inline]
fn is_bark_wood(world: &World, id: u16) -> bool {
    if id == 0 {
        return false;
    }
    let bn = match world.palette.id_to_vis.get(id as usize) {
        Some(v) => v.base_name.as_str(),
        None => return false,
    };
    (bn.ends_with("_wood") && !bn.starts_with("stripped_"))
        || matches!(bn, "crimson_hyphae" | "warped_hyphae")
}

#[inline]
fn is_autumn_canopy_block(world: &World, id: u16) -> bool {
    if id == 0 {
        return false;
    }
    let bn = match world.palette.id_to_vis.get(id as usize) {
        Some(v) => v.base_name.as_str(),
        None => return false,
    };
    bn.ends_with("_stained_glass")
        || matches!(
            bn,
            "nether_wart_block" | "yellow_terracotta" | "orange_terracotta"
        )
}

/// Detect whether `(x, y, z)` sits inside a botanical tree trunk/branch/canopy (unstripped `*_wood`
/// trunks/branches + branch-tip slabs surrounded by or beneath leaves/autumn canopy), so enclosure
/// leak audits and auto-sealers never mistake trees for roofs or wall-ceiling slits.
fn is_tree_canopy_context(world: &World, x: i32, y: i32, z: i32) -> bool {
    let cid = world.get_id(x, y, z);
    let b1 = world.get_id(x, y - 1, z);
    let a1 = world.get_id(x, y + 1, z);
    let self_or_vert_bark =
        is_bark_wood(world, cid) || is_bark_wood(world, b1) || is_bark_wood(world, a1);
    let mut nearby_bark = self_or_vert_bark;
    let mut foliage_hits = 0usize;
    let mut autumn_hits = 0usize;
    let y_hi = if self_or_vert_bark { 6 } else { 2 };
    for dy in -2..=y_hi {
        for dz in -2..=2 {
            for dx in -2..=2 {
                let nid = world.get_id(x + dx, y + dy, z + dz);
                if nid == 0 {
                    continue;
                }
                if dy <= 2 && !nearby_bark && is_bark_wood(world, nid) {
                    nearby_bark = true;
                }
                if is_foliage_block(world, nid) {
                    foliage_hits += 1;
                } else if is_autumn_canopy_block(world, nid) {
                    autumn_hits += 1;
                }
            }
        }
    }
    if self_or_vert_bark && (foliage_hits >= 1 || autumn_hits >= 2) {
        return true;
    }
    if nearby_bark && (foliage_hits >= 2 || autumn_hits >= 3) {
        return true;
    }
    // Outer autumn maple/ginkgo canopy pads (`nether_wart_block` / `yellow_terracotta` + stained_glass):
    // MUST verify real foliage OR a nearby unstripped tree trunk/bough (`±4` XZ, `-6..=+2` Y) so
    // stained-glass roofs, desert terracotta palaces & red nether-wart roofs are NEVER skipped!
    let near_autumn_core = is_autumn_canopy_block(world, cid)
        || is_autumn_canopy_block(world, b1)
        || is_autumn_canopy_block(world, a1);
    if !near_autumn_core {
        return false;
    }
    if foliage_hits >= 2 {
        return true;
    }
    if autumn_hits >= 3 {
        for dy in -6..=2 {
            for dz in -4..=4 {
                for dx in -4..=4 {
                    if is_bark_wood(world, world.get_id(x + dx, y + dy, z + dz)) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

#[inline]
fn is_terrain_or_foliage(world: &World, id: u16) -> bool {
    if id == 0 {
        return false;
    }
    if is_foliage_block(world, id) {
        return true;
    }
    let bn = match world.palette.id_to_vis.get(id as usize) {
        Some(v) => v.base_name.as_str(),
        None => return false,
    };
    matches!(
        bn,
        "grass_block"
            | "dirt"
            | "coarse_dirt"
            | "podzol"
            | "sand"
            | "red_sand"
            | "gravel"
            | "bedrock"
            | "short_grass"
            | "tall_grass"
            | "water"
            | "lava"
            | "snow"
    )
}

/// Compute exact architectural top-Y for column `(x, z)` directly from `world` (eliminates `stride=2` parity bugs!).
#[inline]
fn col_top_any_exact(world: &World, x: i32, z: i32, qy0: i32, qy1: i32) -> i32 {
    for y in (qy0..=qy1).rev() {
        let id = world.get_id(x, y, z);
        if id == 0
            || is_terrain_or_foliage(world, id)
            || is_roof_top_decor_skip(world, id)
            || (is_bark_wood(world, id) && is_tree_canopy_context(world, x, y, z))
        {
            continue;
        }
        return y;
    }
    i32::MIN
}

#[inline]
fn lookup_top_any(
    world: &World,
    top_any: &HashMap<(i32, i32), i32>,
    x: i32,
    z: i32,
    qy0: i32,
    qy1: i32,
    stride: i32,
) -> i32 {
    if let Some(&v) = top_any.get(&(x, z)) {
        return v;
    }
    if stride <= 1 {
        return i32::MIN;
    }
    col_top_any_exact(world, x, z, qy0, qy1)
}

type RoofOpenHoleReport = (usize, Vec<[i32; 3]>, Vec<(i32, i32, i32)>);

/// Detect sky-exposed open holes (`ROOF_OPEN_HOLE`) inside enclosed roofed interior rooms using
/// wall-bounded 2D floor-slice flood-fill (works across ANY building span, ANY ceiling height,
/// catches missing roof patches & round-spire-on-square-tower corners, zero false positives on courtyards!).
fn detect_roof_open_holes(
    world: &World,
    top_any: &HashMap<(i32, i32), i32>,
    bounds: [i32; 6],
    q_y: (i32, i32),
    stride: i32,
) -> RoofOpenHoleReport {
    let [ox0, oy0, oz0, ox1, oy1, oz1] = bounds;
    let (qy0, qy1) = q_y;
    let w = (ox1 - ox0 + 1).max(1) as usize;
    let d = (oz1 - oz0 + 1).max(1) as usize;
    if w < 3 || d < 3 || w * d > 120_000 {
        return (0, Vec::new(), Vec::new());
    }

    // Step 1: Discover candidate architectural floor elevations (solid arch floor with >=2 air above)
    let mut floor_hist: HashMap<i32, usize> = HashMap::new();
    let sample_step = if w * d > 36_000 { 2 } else { 1 };
    let mut z = oz0;
    while z <= oz1 {
        let mut x = ox0;
        while x <= ox1 {
            for y in oy0..=(oy1 - 3) {
                let id = world.get_id(x, y, z);
                if id == 0
                    || is_terrain_or_foliage(world, id)
                    || is_roof_top_decor_skip(world, id)
                    || is_tree_canopy_context(world, x, y, z)
                {
                    continue;
                }
                if (is_opaque_cube(world, id) || is_partial_roof_or_shell(world, id))
                    && world.get_id(x, y + 1, z) == 0
                    && world.get_id(x, y + 2, z) == 0
                {
                    *floor_hist.entry(y).or_insert(0) += 1;
                }
            }
            x += sample_step;
        }
        z += sample_step;
    }

    let min_floor_samples = if sample_step == 2 { 3 } else { 6 };
    let mut floor_levels: Vec<(i32, usize)> = floor_hist
        .into_iter()
        .filter(|&(_, cnt)| cnt >= min_floor_samples)
        .collect();
    floor_levels.sort_by_key(|&(_, cnt)| std::cmp::Reverse(cnt));
    floor_levels.truncate(16);

    let gw = w + 2;
    let gd = d + 2;
    let mut hole_set: HashSet<(i32, i32)> = HashSet::new();
    let mut hole_samples: Vec<[i32; 3]> = Vec::new();
    let mut seal_targets: Vec<(i32, i32, i32)> = Vec::new();

    // Helper: is (wx, wy, wz) a wall/envelope blocker at chest/head height (including doorway throats)?
    let is_wall_cell = |wx: i32, y_f: i32, wz: i32| -> bool {
        let id1 = world.get_id(wx, y_f + 1, wz);
        let id2 = world.get_id(wx, y_f + 2, wz);
        let b2 = is_glazed_or_closed_envelope(world, id2)
            || is_partial_roof_or_shell(world, id2)
            || (id2 != 0 && world.palette.vis(id2).base_name.ends_with("_wall"));
        if b2 {
            return true;
        }
        let b1 = is_glazed_or_closed_envelope(world, id1)
            || is_partial_roof_or_shell(world, id1)
            || (id1 != 0 && world.palette.vis(id1).base_name.ends_with("_wall"));
        if b1 && id2 == 0 {
            // Half-height wall or low parapet — check y_f + 3 for lintel/roof
            let id3 = world.get_id(wx, y_f + 3, wz);
            if is_glazed_or_closed_envelope(world, id3) || is_partial_roof_or_shell(world, id3) {
                return true;
            }
        }
        // Check doorway/portal throat (open air flanked on opposite sides within 1..=3 blocks by solid walls
        // AND capped overhead by a lintel within y_f+3..=y_f+8!)
        if id1 == 0 || id2 == 0 {
            let has_lintel = (3..=8).any(|dy| {
                let lid = world.get_id(wx, y_f + dy, wz);
                is_glazed_or_closed_envelope(world, lid) || is_partial_roof_or_shell(world, lid)
            });
            if has_lintel {
                for &(dx, dz) in &[(1, 0), (0, 1)] {
                    let hit_pos = (1..=3).any(|s| {
                        is_glazed_or_closed_envelope(
                            world,
                            world.get_id(wx + dx * s, y_f + 2, wz + dz * s),
                        )
                    });
                    let hit_neg = (1..=3).any(|s| {
                        is_glazed_or_closed_envelope(
                            world,
                            world.get_id(wx - dx * s, y_f + 2, wz - dz * s),
                        )
                    });
                    if hit_pos && hit_neg {
                        return true;
                    }
                }
            }
        }
        false
    };

    for (y_f, _) in floor_levels {
        // 0 = outside/no-floor, 1 = walkable floor cell, 2 = wall/envelope barrier
        let mut grid = vec![0u8; gw * gd];
        for lz in 0..d {
            let wz = oz0 + lz as i32;
            for lx in 0..w {
                let wx = ox0 + lx as i32;
                let gi = (lz + 1) * gw + (lx + 1);
                if is_wall_cell(wx, y_f, wz) {
                    grid[gi] = 2;
                } else {
                    let fid = world.get_id(wx, y_f, wz);
                    let f_ok = fid != 0
                        && !is_terrain_or_foliage(world, fid)
                        && !is_roof_top_decor_skip(world, fid)
                        && (is_opaque_cube(world, fid) || is_partial_roof_or_shell(world, fid));
                    if f_ok {
                        grid[gi] = 1;
                    }
                }
            }
        }

        // Flood-fill exterior (`0`) from padded border + all non-floor cells through non-wall cells
        let mut ext = vec![false; gw * gd];
        let mut q: std::collections::VecDeque<(usize, usize)> = std::collections::VecDeque::new();
        for gz in 0..gd {
            for gx in 0..gw {
                let gi = gz * gw + gx;
                if grid[gi] == 0 {
                    ext[gi] = true;
                    q.push_back((gx, gz));
                }
            }
        }
        while let Some((cx, cz)) = q.pop_front() {
            for (dx, dz) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                let nx = cx as isize + dx;
                let nz = cz as isize + dz;
                if nx >= 0 && nz >= 0 && (nx as usize) < gw && (nz as usize) < gd {
                    let ni = (nz as usize) * gw + (nx as usize);
                    if !ext[ni] && grid[ni] != 2 {
                        ext[ni] = true;
                        q.push_back((nx as usize, nz as usize));
                    }
                }
            }
        }

        // Extract each enclosed interior room component and check roof coverage vs open-sky punctures
        let mut vis = vec![false; gw * gd];
        for gz in 1..=d {
            for gx in 1..=w {
                let gi = gz * gw + gx;
                if grid[gi] != 1 || ext[gi] || vis[gi] {
                    continue;
                }
                let mut comp: Vec<(i32, i32)> = Vec::new();
                let mut rq = std::collections::VecDeque::new();
                vis[gi] = true;
                rq.push_back((gx, gz));
                while let Some((cx, cz)) = rq.pop_front() {
                    comp.push((ox0 + (cx - 1) as i32, oz0 + (cz - 1) as i32));
                    for (dx, dz) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                        let nx = cx as isize + dx;
                        let nz = cz as isize + dz;
                        if nx >= 1 && nz >= 1 && (nx as usize) <= w && (nz as usize) <= d {
                            let ni = (nz as usize) * gw + (nx as usize);
                            if grid[ni] == 1 && !ext[ni] && !vis[ni] {
                                vis[ni] = true;
                                rq.push_back((nx as usize, nz as usize));
                            }
                        }
                    }
                }
                if comp.len() < 4 {
                    continue;
                }
                let mut roofed_cnt = 0usize;
                let mut roof_ys: Vec<i32> = Vec::new();
                let mut open_sky_cols: Vec<(i32, i32)> = Vec::new();
                for &(wx, wz) in &comp {
                    let ta = lookup_top_any(world, top_any, wx, wz, qy0, qy1, stride);
                    if ta >= y_f + 3 {
                        roofed_cnt += 1;
                        roof_ys.push(ta);
                    } else {
                        open_sky_cols.push((wx, wz));
                    }
                }
                let roof_ratio = roofed_cnt as f32 / comp.len() as f32;
                // Enclosed chamber that is clearly roofed (>=35% roofed, >=6 roofed cells) -> any sky-open column
                // inside this room is a definite ROOF_OPEN_HOLE (zero false positives on open courtyards <20% roofed!).
                if roofed_cnt >= 6 && roof_ratio >= 0.35 && !open_sky_cols.is_empty() {
                    roof_ys.sort_unstable();
                    let med_roof_y = roof_ys[roof_ys.len() / 2];
                    for (hx, hz) in open_sky_cols {
                        if hole_set.insert((hx, hz)) {
                            // Prefer immediate neighboring roof height if adjacent to a roof edge
                            let mut nb_ys = Vec::new();
                            for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                                let ny = lookup_top_any(
                                    world,
                                    top_any,
                                    hx + dx,
                                    hz + dz,
                                    qy0,
                                    qy1,
                                    stride,
                                );
                                if ny >= y_f + 3 {
                                    nb_ys.push(ny);
                                }
                            }
                            let est_y = if !nb_ys.is_empty() {
                                nb_ys.sort_unstable();
                                nb_ys[nb_ys.len() / 2]
                            } else {
                                med_roof_y
                            };
                            if hole_samples.len() < 12 {
                                hole_samples.push([hx, est_y, hz]);
                            }
                            seal_targets.push((hx, est_y, hz));
                        }
                    }
                }
            }
        }
    }

    (hole_set.len(), hole_samples, seal_targets)
}

/// Fast 3D Airtightness & Enclosure Leak Auditor (`mode = "audit_enclosure"` / `"audit_leaks"`).
///
/// Detects 5 distinct structural airtightness defects ("漏风"):
/// 1. `ROOF_OPEN_HOLE`: Direct sky-open puncture(s) inside an enclosed roofed interior chamber
///    (missing roof patches, square tower corners around round spires, unsealed valleys — ANY span/height!).
/// 2. `ROOF_PINHOLE_LEAK`: Steep curved/pitched roof/dome stairs/slabs with diagonal air gaps or
///    missing opaque underside sheathing / steep dome springing openings leaking sky into interiors.
/// 3. `EAVE_OVERHANG_GAP`: Horizontal sky-gap cavities between a lower flat eave/Dougong deck
///    and an upper lifted curved `飞檐` roof layer exposing daylight from inside upper chambers.
/// 4. `WALL_CEILING_SEAM`: Thin 1..2-block horizontal slits where a lower enclosing wall stops
///    short of a setback upper wall/ceiling without a horizontal closure ring.
/// 5. `PARTIAL_BLOCK_SHELL_GAP`: Non-opaque stairs/slabs acting as a single-layer interior-to-exterior
///    envelope barrier without opaque backing.
pub fn run_enclosure_audit(world: &World, args: &Value) -> Result<Value, String> {
    let q = crate::text_vision::resolve_query_bounds(world, args)?;
    let [qx0, qy0, qz0, qx1, qy1, qz1] = q;

    // 1. Tight occupied bounds (excluding pure terrain/water/foliage) & per-column top heightmaps
    // Full stride=1 up to 300x300 (90,000 columns); even on huge spans (>90k), `lookup_top_any`
    // resolves exact off-stride columns on demand so parity bugs are impossible!
    let span_x = (qx1 - qx0 + 1).max(1);
    let span_z = (qz1 - qz0 + 1).max(1);
    let stride = if (span_x as u64) * (span_z as u64) > 90_000 {
        2
    } else {
        1
    };

    let (mut ox0, mut oy0, mut oz0) = (i32::MAX, i32::MAX, i32::MAX);
    let (mut ox1, mut oy1, mut oz1) = (i32::MIN, i32::MIN, i32::MIN);
    let mut non_air = 0usize;

    let mut top_any: HashMap<(i32, i32), i32> = HashMap::new();

    let mut z = qz0;
    while z <= qz1 {
        let mut x = qx0;
        while x <= qx1 {
            let mut ta = i32::MIN;
            for y in qy0..=qy1 {
                let id = world.get_id(x, y, z);
                if id == 0
                    || is_terrain_or_foliage(world, id)
                    || is_roof_top_decor_skip(world, id)
                    || (is_bark_wood(world, id) && is_tree_canopy_context(world, x, y, z))
                {
                    continue;
                }
                non_air += 1;
                ox0 = ox0.min(x);
                oy0 = oy0.min(y);
                oz0 = oz0.min(z);
                ox1 = ox1.max(x);
                oy1 = oy1.max(y);
                oz1 = oz1.max(z);
                if y > ta {
                    ta = y;
                }
            }
            if ta > i32::MIN {
                top_any.insert((x, z), ta);
            }
            x += stride;
        }
        z += stride;
    }

    if non_air == 0 {
        return Err("No architectural blocks found in bounds for audit_enclosure".into());
    }

    let w = (ox1 - ox0 + 1).max(1);
    let h = (oy1 - oy0 + 1).max(1);
    let d = (oz1 - oz0 + 1).max(1);
    let max_ray = w.max(d).clamp(16, 64);

    // Helper: does column (x, z) have an enclosed roofed interior cavity below `y`?
    // Supports wide-span halls/cathedrals (up to 128-wide via 64-block rays) AND low wings beside tall towers!
    let has_interior_cavity_below = |x: i32, y: i32, z: i32| -> Option<i32> {
        let mut air_below = 0usize;
        let mut local_floor_y = oy0;
        let mut found_floor = false;
        for dy in 1..=36 {
            let yy = y - dy;
            if yy < oy0 {
                break;
            }
            let bid = world.get_id(x, yy, z);
            if is_wind_passable(world, bid) {
                air_below += 1;
            } else {
                local_floor_y = yy;
                found_floor = true;
                break;
            }
        }
        if air_below < 2
            || !found_floor
            || is_terrain_or_foliage(world, world.get_id(x, local_floor_y, z))
        {
            return None;
        }
        let check_y1 = (y - 3).max(local_floor_y + 1).max(oy0);
        let check_y2 = if found_floor && local_floor_y + 2 < check_y1 {
            Some(local_floor_y + 2)
        } else {
            None
        };
        let mut dirs_y1 = 0usize;
        let mut dirs_y2 = 0usize;
        for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let mut hit1 = false;
            let mut hit2 = false;
            for step in 1..=max_ray {
                let nx = x + dx * step;
                let nz = z + dz * step;
                if nx < ox0 || nx > ox1 || nz < oz0 || nz > oz1 {
                    break;
                }
                if !hit1 {
                    let nid1 = world.get_id(nx, check_y1, nz);
                    if nid1 != 0
                        && !is_terrain_or_foliage(world, nid1)
                        && !is_roof_top_decor_skip(world, nid1)
                        && !is_tree_canopy_context(world, nx, check_y1, nz)
                    {
                        hit1 = true;
                    }
                }
                if !hit2 && let Some(cy2) = check_y2 {
                    let nid2 = world.get_id(nx, cy2, nz);
                    if nid2 != 0
                        && !is_terrain_or_foliage(world, nid2)
                        && !is_roof_top_decor_skip(world, nid2)
                        && !is_tree_canopy_context(world, nx, cy2, nz)
                    {
                        hit2 = true;
                    }
                }
                if hit1 && (hit2 || check_y2.is_none()) {
                    break;
                }
            }
            if hit1 {
                dirs_y1 += 1;
            }
            if hit2 {
                dirs_y2 += 1;
            }
        }
        if dirs_y1 >= 3 || dirs_y2 >= 3 {
            Some(local_floor_y)
        } else {
            None
        }
    };

    // Helper: does an air cell `(x, y, z)` have an unobstructed horizontal wind escape to exterior sky?
    // Properly stops at opaque walls, glass blocks/panes, closed doors, and closed trapdoors!
    let escapes_horizontally = |x: i32, y: i32, z: i32| -> Option<(i32, i32)> {
        for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let mut blocked = false;
            for step in 1..=24 {
                let nx = x + dx * step;
                let nz = z + dz * step;
                if nx < ox0 || nx > ox1 || nz < oz0 || nz > oz1 {
                    return Some((dx, dz));
                }
                let id = world.get_id(nx, y, nz);
                if !is_wind_passable(world, id) {
                    blocked = true;
                    break;
                }
            }
            if !blocked {
                let ex = x + dx * 24;
                let ez = z + dz * 24;
                let ta_out = lookup_top_any(world, &top_any, ex, ez, qy0, qy1, stride);
                if ta_out < y {
                    return Some((dx, dz));
                }
            }
        }
        None
    };

    // 1b. TRUE 2D Wall-Bounded Roofed-Chamber Open Sky-Hole Scan (`ROOF_OPEN_HOLE`)
    let (roof_open_hole_count, roof_open_holes, _open_hole_seals) = detect_roof_open_holes(
        world,
        &top_any,
        [ox0, oy0, oz0, ox1, oy1, oz1],
        (qy0, qy1),
        stride,
    );

    let mut roof_pinholes: Vec<[i32; 3]> = Vec::new();
    let mut roof_pinhole_count = 0usize;

    let mut eave_gaps: Vec<[i32; 3]> = Vec::new();
    let mut eave_gap_count = 0usize;

    let mut wall_ceiling_seams: Vec<[i32; 3]> = Vec::new();
    let mut wall_ceiling_seam_count = 0usize;

    let mut partial_shell_gaps: Vec<[i32; 3]> = Vec::new();
    let mut partial_shell_gap_count = 0usize;

    // 2. Scan sky-exposed roof & dome surfaces for diagonal pinholes, steep dome-shell breaches & eave gaps!
    // Uses local floor clearance (no global `h / 5` cutoff that skips lower wings beside tall towers!)
    for (&(x, z), &ty) in &top_any {
        if ty < oy0 + 3 {
            continue;
        }
        let top_id = world.get_id(x, ty, z);
        if top_id == 0
            || is_roof_top_decor_skip(world, top_id)
            || is_terrain_or_foliage(world, top_id)
            || is_tree_canopy_context(world, x, ty, z)
        {
            continue;
        }
        let top_vis = world.palette.vis(top_id);
        let top_is_partial = is_partial_roof_or_shell(world, top_id);
        let top_is_slab = matches!(top_vis.shape, BlockShape::SlabTop | BlockShape::SlabBottom);
        let below1 = world.get_id(x, ty - 1, z);
        let below1_sealed = is_glazed_or_closed_envelope(world, below1);

        // Check if this is a watertight flat horizontal slab ceiling: all 4 cardinal neighbors at identical `y = ty`
        // are either a closed/opaque wall/roof cube (even if the wall rises higher: `ny >= ty`) OR a matching slab half,
        // meaning ZERO diagonal or horizontal gap exists around `(x, ty, z)`.
        let is_watertight_flat_slab = if top_is_slab {
            let mut all_level = true;
            for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let nid = world.get_id(x + dx, ty, z + dz);
                if nid == 0 {
                    all_level = false;
                    break;
                }
                let nshape = world.palette.vis(nid).shape;
                if nshape != top_vis.shape && !is_glazed_or_closed_envelope(world, nid) {
                    all_level = false;
                    break;
                }
            }
            all_level
        } else {
            false
        };

        // (a) ROOF_PINHOLE_LEAK:
        // Case 1: Sky-facing sloped stair/slab whose immediate underside is air/non-sealed over an interior cavity!
        // Exclude exterior wall-mounted cornice overhangs / parapet merlons whose underside sits strictly
        // outside an enclosing wall (immediate cardinal neighbor is open sky < ty-1 AND opposite side is solid wall).
        let is_exterior_wall_overhang = if top_is_partial && !below1_sealed {
            let mut ext_lip = false;
            for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let ny_out = lookup_top_any(world, &top_any, x + dx, z + dz, qy0, qy1, stride);
                if ny_out < ty - 1 && !is_wind_passable(world, world.get_id(x - dx, ty - 1, z - dz))
                {
                    ext_lip = true;
                    break;
                }
            }
            ext_lip
        } else {
            false
        };
        if top_is_partial
            && !is_watertight_flat_slab
            && !is_exterior_wall_overhang
            && !below1_sealed
            && has_interior_cavity_below(x, ty, z).is_some()
        {
            roof_pinhole_count += 1;
            if roof_pinholes.len() < 12 {
                roof_pinholes.push([x, ty, z]);
            }
        } else {
            // Case 2: Steep roof/dome/vault slope jump (ty - ny >= 2) where intermediate vertical shell is open air!
            // Checks exact adjacent cardinal neighbors (±1, zero stride parity skip!) and catches tall dome drum
            // gaps up to `ty - ny <= 12` when `ny` sits on a roof/drum elevation above the local floor!
            let mut steep_leak = false;
            let mut leak_y = ty - 1;
            let mut cached_cavity: Option<Option<i32>> = None;
            for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let ny = lookup_top_any(world, &top_any, x + dx, z + dz, qy0, qy1, stride);
                if ny == i32::MIN {
                    continue;
                }
                let drop = ty - ny;
                if (2..=12).contains(&drop) {
                    let cav =
                        *cached_cavity.get_or_insert_with(|| has_interior_cavity_below(x, ty, z));
                    let Some(local_floor_y) = cav else {
                        break;
                    };
                    // For drops > 4 (e.g. steep domes/vault drums), require `ny` above ground-floor doorway height
                    // so open ground-floor portals at `local_floor_y` are never mistaken for dome leaks.
                    if drop > 4 && ny <= local_floor_y + 3 {
                        continue;
                    }
                    let y_lo = (ny + 1).max(local_floor_y + 3).max(ty - 8);
                    for ym in y_lo..ty {
                        let id_here = world.get_id(x, ym, z);
                        let id_nb = world.get_id(x + dx, ym, z + dz);
                        if !is_glazed_or_closed_envelope(world, id_here)
                            && !is_glazed_or_closed_envelope(world, id_nb)
                        {
                            steep_leak = true;
                            leak_y = ym;
                            break;
                        }
                    }
                }
                if steep_leak {
                    break;
                }
            }
            if steep_leak {
                roof_pinhole_count += 1;
                if roof_pinholes.len() < 12 {
                    roof_pinholes.push([x, leak_y, z]);
                }
            }
        }

        // (b) EAVE_OVERHANG_GAP:
        // Lifted upper roof layer (at `ty`) hovering 2..5 blocks directly above a lower flat eave/Dougong
        // deck (`y_bot`), with an open horizontal air gap between `y_bot` and `ty` that sees exterior sky
        // on one side and an interior chamber on the other!
        let mut gap_air = 0i32;
        let mut lower_deck_y = None;
        for dy in 1..=6 {
            let yy = ty - dy;
            if yy < oy0 + 3 {
                break;
            }
            let bid = world.get_id(x, yy, z);
            if bid == 0 {
                gap_air += 1;
            } else if (1..=4).contains(&gap_air)
                && (is_glazed_or_closed_envelope(world, bid)
                    || is_partial_roof_or_shell(world, bid))
            {
                lower_deck_y = Some(yy);
                break;
            } else {
                break;
            }
        }
        if let Some(y_deck) = lower_deck_y {
            let y_gap = y_deck + 1;
            let mut deck_nbs = 0;
            for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                if !is_wind_passable(world, world.get_id(x + dx, y_deck, z + dz)) {
                    deck_nbs += 1;
                }
            }
            if deck_nbs >= 2
                && let Some((edx, edz)) = escapes_horizontally(x, y_gap, z)
            {
                // Verify ALL inward steps 1..=3 along (-edx, -edz) are genuinely wind-passable air
                // (never teleporting through a solid exterior facade wall!) AND lead under a roofed interior!
                let path_open = (1..=3).all(|s| {
                    is_wind_passable(world, world.get_id(x - edx * s, y_gap, z - edz * s))
                });
                if path_open {
                    let ix = x - edx * 3;
                    let iz = z - edz * 3;
                    let ta_in = lookup_top_any(world, &top_any, ix, iz, qy0, qy1, stride);
                    if ta_in > y_gap + 1 && has_interior_cavity_below(ix, ta_in, iz).is_some() {
                        eave_gap_count += 1;
                        if eave_gaps.len() < 12 {
                            eave_gaps.push([x, y_gap, z]);
                        }
                    }
                }
            }
        }
    }

    // 3. Scan interior wall tops & tier setbacks for WALL_CEILING_SEAM (thin 1..2-block horizontal slits!)
    //    and PARTIAL_BLOCK_SHELL_GAP!
    let seam_stride = if (span_x as u64) * (span_z as u64) > 64_000 {
        2
    } else {
        1
    };
    let mut zs = oz0 + 2;
    while zs <= oz1 - 2 {
        let mut xs = ox0 + 2;
        while xs <= ox1 - 2 {
            let ta = lookup_top_any(world, &top_any, xs, zs, qy0, qy1, stride);
            if ta == i32::MIN {
                xs += seam_stride;
                continue;
            }
            // Scan upward all the way to `ta - 1` so top wall-to-roof 1-block slits are never missed!
            let y_end = (ta - 1).min(oy1 - 1);
            for y in (oy0 + 3)..=y_end {
                let id = world.get_id(xs, y, zs);
                if id == 0 {
                    let above1 = world.get_id(xs, y + 1, zs);
                    let above2 = world.get_id(xs, y + 2, zs);
                    let below1 = world.get_id(xs, y - 1, zs);
                    let below2 = world.get_id(xs, y - 2, zs);
                    let thin_slit_vertical = is_opaque_cube(world, below1)
                        && is_opaque_cube(world, below2)
                        && (is_glazed_or_closed_envelope(world, above1)
                            || (above1 == 0 && is_glazed_or_closed_envelope(world, above2)));

                    if thin_slit_vertical {
                        for &(dx, dz) in &[(1, 0), (0, 1)] {
                            let a_pos = world.get_id(xs + dx, y, zs + dz) == 0;
                            let a_neg = world.get_id(xs - dx, y, zs - dz) == 0;
                            if a_pos && a_neg {
                                let up_pos = is_opaque_cube(
                                    world,
                                    world.get_id(xs + dx * 2, y + 2, zs + dz * 2),
                                ) || is_opaque_cube(
                                    world,
                                    world.get_id(xs + dx, y + 2, zs + dz),
                                );
                                let up_neg = is_opaque_cube(
                                    world,
                                    world.get_id(xs - dx * 2, y + 2, zs - dz * 2),
                                ) || is_opaque_cube(
                                    world,
                                    world.get_id(xs - dx, y + 2, zs - dz),
                                );
                                if (up_pos ^ up_neg)
                                    && !is_tree_canopy_context(world, xs, y, zs)
                                    && let Some((edx, edz)) = escapes_horizontally(xs, y, zs)
                                {
                                    // Confirm the opposite inward side actually opens into a roofed interior room
                                    // (>=2 blocks unobstructed air into an interior chamber AND air drops below
                                    // the wall-top elevation at step 1 or 2, NOT a 1-block-tall exterior shadow
                                    // groove running sideways along a solid cornice wall!)
                                    let in1_open = is_wind_passable(
                                        world,
                                        world.get_id(xs - edx, y, zs - edz),
                                    );
                                    let in2_open = is_wind_passable(
                                        world,
                                        world.get_id(xs - edx * 2, y, zs - edz * 2),
                                    );
                                    let in3_open = is_wind_passable(
                                        world,
                                        world.get_id(xs - edx * 3, y, zs - edz * 3),
                                    );
                                    let ix = xs - edx * 3;
                                    let iz = zs - edz * 3;
                                    let enters_room_volume =
                                        is_wind_passable(
                                            world,
                                            world.get_id(xs - edx, y - 1, zs - edz),
                                        ) || is_wind_passable(
                                            world,
                                            world.get_id(xs - edx, y + 1, zs - edz),
                                        ) || is_wind_passable(
                                            world,
                                            world.get_id(xs - edx * 2, y - 1, zs - edz * 2),
                                        ) || is_wind_passable(
                                            world,
                                            world.get_id(xs - edx * 2, y + 1, zs - edz * 2),
                                        ) || is_wind_passable(world, world.get_id(ix, y - 1, iz))
                                            || is_wind_passable(world, world.get_id(ix, y + 1, iz));
                                    let ta_in =
                                        lookup_top_any(world, &top_any, ix, iz, qy0, qy1, stride);
                                    if in1_open
                                        && in2_open
                                        && in3_open
                                        && enters_room_volume
                                        && ta_in > y + 1
                                        && has_interior_cavity_below(ix, ta_in, iz).is_some()
                                    {
                                        wall_ceiling_seam_count += 1;
                                        if wall_ceiling_seams.len() < 12 {
                                            wall_ceiling_seams.push([xs, y, zs]);
                                        }
                                        break;
                                    }
                                }
                            }
                        }
                    }
                } else if is_partial_roof_or_shell(world, id)
                    && !is_tree_canopy_context(world, xs, y, zs)
                {
                    // Single-layer non-opaque stair/slab acting as an enclosing wall between sky-exposed
                    // outside air and a roofed interior cavity (requires wall support above OR below to
                    // avoid false-flagging purely decorative exterior window sills / balcony steps!).
                    let wall_above = !is_wind_passable(world, world.get_id(xs, y + 1, zs));
                    let wall_below = !is_wind_passable(world, world.get_id(xs, y - 1, zs));
                    if wall_above && wall_below {
                        for &(dx, dz) in &[(1, 0), (0, 1)] {
                            let id_p = world.get_id(xs + dx, y, zs + dz);
                            let id_n = world.get_id(xs - dx, y, zs - dz);
                            if id_p == 0 && id_n == 0 {
                                let tp = lookup_top_any(
                                    world,
                                    &top_any,
                                    xs + dx,
                                    zs + dz,
                                    qy0,
                                    qy1,
                                    stride,
                                );
                                let tn = lookup_top_any(
                                    world,
                                    &top_any,
                                    xs - dx,
                                    zs - dz,
                                    qy0,
                                    qy1,
                                    stride,
                                );
                                if (tp < y && tn > y + 3) || (tn < y && tp > y + 3) {
                                    partial_shell_gap_count += 1;
                                    if partial_shell_gaps.len() < 12 {
                                        partial_shell_gaps.push([xs, y, zs]);
                                    }
                                    break;
                                }
                            }
                        }
                    }
                }
            }
            xs += seam_stride;
        }
        zs += seam_stride;
    }

    // 4. Compute Enclosure Score (0..100) & Actionable Fixes
    let mut score: i32 = 100;
    let mut fixes: Vec<Value> = Vec::new();

    if roof_open_hole_count > 0 {
        score -= (14 + (roof_open_hole_count as i32) / 6).min(38);
        fixes.push(json!({
            "severity": "error",
            "code": "ROOF_OPEN_HOLE",
            "count": roof_open_hole_count,
            "detail": format!("{} sky-exposed roof hole(s) inside enclosed roofed chamber(s) (missing roof blocks, unsealed tower corners, or open dome/valley punctures) — close the roof deck or glaze with glass!", roof_open_hole_count),
            "sample_coords": roof_open_holes.iter().take(6).collect::<Vec<_>>(),
            "suggested_tool": "ouranix_resolve_world(auto_seal_roof=true) or ouranix_set_blocks"
        }));
    }
    if roof_pinhole_count > 0 {
        score -= (8 + (roof_pinhole_count as i32) / 10).min(30);
        fixes.push(json!({
            "severity": "error",
            "code": "ROOF_PINHOLE_LEAK",
            "count": roof_pinhole_count,
            "detail": format!("{} steep-slope roof/dome pinhole or vertical shell gap(s) leaking sky into interior — add continuous vertical sheathing (min_neighbor_y..y-1)", roof_pinhole_count),
            "sample_coords": roof_pinholes.iter().take(6).collect::<Vec<_>>(),
            "suggested_tool": "ouranix_resolve_world(auto_seal_roof=true) or ouranix_build_structure(kind='east_asian_roof', watertight=true)"
        }));
    }
    if eave_gap_count > 0 {
        score -= (10 + (eave_gap_count as i32) / 8).min(28);
        fixes.push(json!({
            "severity": "error",
            "code": "EAVE_OVERHANG_GAP",
            "count": eave_gap_count,
            "detail": format!("{} eave-to-roof horizontal gap(s) where a lifted curved eave hovers over a flat Dougong/cornice deck, leaking daylight into upper chambers — synchronize curving soffit rafters or seal inner eave wedge", eave_gap_count),
            "sample_coords": eave_gaps.iter().take(6).collect::<Vec<_>>(),
            "suggested_tool": "ouranix_build_structure(kind='east_asian_roof', watertight=true, coffered_ceiling=true)"
        }));
    }
    if wall_ceiling_seam_count > 0 {
        score -= (8 + (wall_ceiling_seam_count as i32) / 8).min(26);
        fixes.push(json!({
            "severity": "error",
            "code": "WALL_CEILING_SEAM",
            "count": wall_ceiling_seam_count,
            "detail": format!("{} thin horizontal wall-to-ceiling setback slit(s) where lower wall terminates without horizontal ceiling ring bridging to the recessed upper wall", wall_ceiling_seam_count),
            "sample_coords": wall_ceiling_seams.iter().take(6).collect::<Vec<_>>(),
            "suggested_tool": "ouranix_resolve_world(auto_seal_seams=true)"
        }));
    }
    if partial_shell_gap_count > 0 {
        score -= (4 + (partial_shell_gap_count as i32) / 14).min(16);
        fixes.push(json!({
            "severity": "warn",
            "code": "PARTIAL_BLOCK_SHELL_GAP",
            "count": partial_shell_gap_count,
            "detail": format!("{} single-layer stair/slab enclosure cell(s) without opaque interior backing", partial_shell_gap_count),
            "sample_coords": partial_shell_gaps.iter().take(6).collect::<Vec<_>>(),
            "suggested_tool": "ouranix_set_blocks (add solid backing block behind single-layer wall stair/slab)"
        }));
    }

    score = score.clamp(0, 100);
    let critical_leaks =
        roof_open_hole_count + roof_pinhole_count + eave_gap_count + wall_ceiling_seam_count;
    let grade = match score {
        92..=100 => "S",
        80..=91 => "A",
        65..=79 => "B",
        50..=64 => "C",
        _ => "D",
    };

    Ok(json!({
        "mode": "audit_enclosure",
        "bounds": [ox0, oy0, oz0, ox1, oy1, oz1],
        "dimensions": [w, h, d],
        "stride": stride,
        "enclosure_score": score,
        "enclosure_grade": grade,
        "passed": score >= 85 && critical_leaks == 0,
        "critical_leaks": critical_leaks,
        "total_leaks": critical_leaks + partial_shell_gap_count,
        "roof_open_holes": roof_open_hole_count,
        "roof_pinhole_leaks": roof_pinhole_count,
        "eave_overhang_gaps": eave_gap_count,
        "wall_ceiling_seams": wall_ceiling_seam_count,
        "partial_shell_gaps": partial_shell_gap_count,
        "samples": {
            "roof_open_holes": roof_open_holes,
            "roof_pinholes": roof_pinholes,
            "eave_overhang_gaps": eave_gaps,
            "wall_ceiling_seams": wall_ceiling_seams,
            "partial_shell_gaps": partial_shell_gaps
        },
        "fixes": fixes
    }))
}

/// Deterministic Watertight Roof & Wall-Ceiling Seam Auto-Sealer (`ouranix_resolve_world(auto_seal_roof=true, auto_seal_seams=true)`).
///
/// Strictly surgical: ONLY seals verified interior roof pinholes, steep dome/slope vertical gaps,
/// sky-exposed roof holes, and setback wall-ceiling slits — NEVER thickens flat watertight roofs,
/// exterior bridges/balconies/open eaves, or intentional 1-block windows/arch openings!
pub fn seal_world_enclosure(
    world: &mut World,
    bounds: Option<[i32; 6]>,
    auto_seal_roof: bool,
    auto_seal_seams: bool,
    seal_block: &str,
) -> (usize, usize, HashSet<(i32, i32)>) {
    if !auto_seal_roof && !auto_seal_seams {
        return (0, 0, HashSet::new());
    }
    let Some([x0, y0, z0, x1, y1, z1]) = bounds.or_else(|| world.occupied_bounds()) else {
        return (0, 0, HashSet::new());
    };
    let (xa, xb) = (x0.min(x1), x0.max(x1));
    let (ya, yb) = (y0.min(y1), y0.max(y1));
    let (za, zb) = (z0.min(z1), z0.max(z1));

    let eff_seal_block = if seal_block.trim().is_empty()
        || seal_block.trim().eq_ignore_ascii_case("air")
        || seal_block.trim().eq_ignore_ascii_case("minecraft:air")
    {
        "stone_bricks"
    } else {
        seal_block.trim()
    };
    let seal_id = world.palette.get_or_insert(eff_seal_block);
    if seal_id == 0 {
        return (0, 0, HashSet::new());
    }
    let mut dirty: HashSet<(i32, i32)> = HashSet::new();
    let mut roof_sealed = 0usize;
    let mut seam_sealed = 0usize;

    // Precompute per-column top architectural block height (exact stride=1 inside bounds)
    let mut top_any: HashMap<(i32, i32), i32> = HashMap::new();
    let (mut ox0, mut oy0, mut oz0) = (i32::MAX, i32::MAX, i32::MAX);
    let (mut ox1, mut oy1, mut oz1) = (i32::MIN, i32::MIN, i32::MIN);
    for z in za..=zb {
        for x in xa..=xb {
            let mut ty = i32::MIN;
            for y in ya..=yb {
                let id = world.get_id(x, y, z);
                if id != 0
                    && !is_terrain_or_foliage(world, id)
                    && !is_roof_top_decor_skip(world, id)
                    && !(is_bark_wood(world, id) && is_tree_canopy_context(world, x, y, z))
                {
                    if y > ty {
                        ty = y;
                    }
                    ox0 = ox0.min(x);
                    oy0 = oy0.min(y);
                    oz0 = oz0.min(z);
                    ox1 = ox1.max(x);
                    oy1 = oy1.max(y);
                    oz1 = oz1.max(z);
                }
            }
            if ty > i32::MIN {
                top_any.insert((x, z), ty);
            }
        }
    }
    if ox0 > ox1 {
        return (0, 0, HashSet::new());
    }

    let max_ray = (ox1 - ox0 + 1).max(oz1 - oz0 + 1).clamp(16, 64);

    // 1. Surgical Watertight Roof & Dome Skirt Backing + Open Roof Hole Patching
    if auto_seal_roof {
        let mut to_place: Vec<(i32, i32, i32)> = Vec::new();
        let mut placed_set: HashSet<(i32, i32, i32)> = HashSet::new();

        {
            let has_interior_cavity = |x: i32, y: i32, z: i32| -> Option<i32> {
                let mut air_below = 0usize;
                let mut local_floor_y = oy0;
                let mut found_floor = false;
                for dy in 1..=36 {
                    let yy = y - dy;
                    if yy < oy0 {
                        break;
                    }
                    let bid = world.get_id(x, yy, z);
                    if is_wind_passable(world, bid) {
                        air_below += 1;
                    } else {
                        local_floor_y = yy;
                        found_floor = true;
                        break;
                    }
                }
                if air_below < 2
                    || !found_floor
                    || is_terrain_or_foliage(world, world.get_id(x, local_floor_y, z))
                {
                    return None;
                }
                let check_y1 = (y - 3).max(local_floor_y + 1).max(oy0);
                let check_y2 = if found_floor && local_floor_y + 2 < check_y1 {
                    Some(local_floor_y + 2)
                } else {
                    None
                };
                let mut dirs_y1 = 0usize;
                let mut dirs_y2 = 0usize;
                for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let mut hit1 = false;
                    let mut hit2 = false;
                    for step in 1..=max_ray {
                        let nx = x + dx * step;
                        let nz = z + dz * step;
                        if nx < ox0 || nx > ox1 || nz < oz0 || nz > oz1 {
                            break;
                        }
                        if !hit1 {
                            let nid1 = world.get_id(nx, check_y1, nz);
                            if nid1 != 0
                                && !is_terrain_or_foliage(world, nid1)
                                && !is_roof_top_decor_skip(world, nid1)
                                && !is_tree_canopy_context(world, nx, check_y1, nz)
                            {
                                hit1 = true;
                            }
                        }
                        if !hit2 && let Some(cy2) = check_y2 {
                            let nid2 = world.get_id(nx, cy2, nz);
                            if nid2 != 0
                                && !is_terrain_or_foliage(world, nid2)
                                && !is_roof_top_decor_skip(world, nid2)
                                && !is_tree_canopy_context(world, nx, cy2, nz)
                            {
                                hit2 = true;
                            }
                        }
                        if hit1 && (hit2 || check_y2.is_none()) {
                            break;
                        }
                    }
                    if hit1 {
                        dirs_y1 += 1;
                    }
                    if hit2 {
                        dirs_y2 += 1;
                    }
                }
                if dirs_y1 >= 3 || dirs_y2 >= 3 {
                    Some(local_floor_y)
                } else {
                    None
                }
            };

            // 1a. Patch detected sky-open roof holes inside enclosed roofed chambers
            let (_, _, open_holes) = detect_roof_open_holes(
                world,
                &top_any,
                [ox0, oy0, oz0, ox1, oy1, oz1],
                (ya, yb),
                1,
            );
            for (hx, hy, hz) in open_holes {
                if world.get_id(hx, hy, hz) == 0 && placed_set.insert((hx, hy, hz)) {
                    to_place.push((hx, hy, hz));
                }
            }

            // 1b. Seal ONLY truly leaky interior-backed roof/dome tiles (never flat opaque roofs, bridges, or open eaves!)
            for (&(x, z), &ty) in &top_any {
                if ty < oy0 + 3 {
                    continue;
                }
                let tid = world.get_id(x, ty, z);
                if tid == 0
                    || is_roof_top_decor_skip(world, tid)
                    || is_terrain_or_foliage(world, tid)
                    || is_tree_canopy_context(world, x, ty, z)
                {
                    continue;
                }
                let top_vis = world.palette.vis(tid);
                let top_is_partial = is_partial_roof_or_shell(world, tid);
                let top_is_slab =
                    matches!(top_vis.shape, BlockShape::SlabTop | BlockShape::SlabBottom);
                let below1_sealed = is_glazed_or_closed_envelope(world, world.get_id(x, ty - 1, z));

                let mut min_steep_nb = ty;
                let mut has_steep_drop = false;
                let mut cached_cav: Option<Option<i32>> = None;

                for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    if let Some(&ny) = top_any.get(&(x + dx, z + dz)) {
                        let drop = ty - ny;
                        if (2..=12).contains(&drop) {
                            let cav =
                                *cached_cav.get_or_insert_with(|| has_interior_cavity(x, ty, z));
                            if let Some(local_floor_y) = cav
                                && (drop <= 4 || ny > local_floor_y + 3)
                            {
                                let y_lo = (ny + 1).max(local_floor_y + 3).max(ty - 8);
                                let mut has_gap = false;
                                for ym in y_lo..ty {
                                    if !is_glazed_or_closed_envelope(world, world.get_id(x, ym, z))
                                        && !is_glazed_or_closed_envelope(
                                            world,
                                            world.get_id(x + dx, ym, z + dz),
                                        )
                                    {
                                        has_gap = true;
                                        break;
                                    }
                                }
                                if has_gap {
                                    has_steep_drop = true;
                                    min_steep_nb = min_steep_nb.min(y_lo);
                                }
                            }
                        }
                    }
                }

                let is_watertight_flat_slab = if top_is_slab {
                    let mut all_level = true;
                    for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let nid = world.get_id(x + dx, ty, z + dz);
                        if nid == 0 {
                            all_level = false;
                            break;
                        }
                        let nshape = world.palette.vis(nid).shape;
                        if nshape != top_vis.shape && !is_glazed_or_closed_envelope(world, nid) {
                            all_level = false;
                            break;
                        }
                    }
                    all_level
                } else {
                    false
                };
                let is_ext_overhang = if top_is_partial && !below1_sealed {
                    let mut ext_lip = false;
                    for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let ny_out = top_any.get(&(x + dx, z + dz)).copied().unwrap_or(i32::MIN);
                        if ny_out < ty - 1
                            && !is_wind_passable(world, world.get_id(x - dx, ty - 1, z - dz))
                        {
                            ext_lip = true;
                            break;
                        }
                    }
                    ext_lip
                } else {
                    false
                };
                let needs_partial_backing = top_is_partial
                    && !is_watertight_flat_slab
                    && !is_ext_overhang
                    && !below1_sealed
                    && cached_cav
                        .unwrap_or_else(|| has_interior_cavity(x, ty, z))
                        .is_some();

                if has_steep_drop || needs_partial_backing {
                    let y_fill_bot = if has_steep_drop {
                        min_steep_nb.min(ty - 1)
                    } else {
                        ty - 1
                    };
                    for yf in y_fill_bot..=(ty - 1) {
                        if world.get_id(x, yf, z) == 0 && placed_set.insert((x, yf, z)) {
                            to_place.push((x, yf, z));
                        }
                    }
                }
            }
        }
        for (x, y, z) in to_place {
            world.set_id(x, y, z, seal_id);
            dirty.insert((x.div_euclid(16), z.div_euclid(16)));
            roof_sealed += 1;
        }
    }

    // 2. Surgically seal 1..2-block tier-setback wall-to-ceiling slits (matching audit criteria 1:1!)
    if auto_seal_seams {
        let mut to_place: Vec<(i32, i32, i32)> = Vec::new();
        let mut placed_set: HashSet<(i32, i32, i32)> = HashSet::new();
        {
            let escapes_horizontally = |x: i32, y: i32, z: i32| -> Option<(i32, i32)> {
                for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let mut blocked = false;
                    for step in 1..=24 {
                        let nx = x + dx * step;
                        let nz = z + dz * step;
                        if nx < ox0 || nx > ox1 || nz < oz0 || nz > oz1 {
                            return Some((dx, dz));
                        }
                        if !is_wind_passable(world, world.get_id(nx, y, nz)) {
                            blocked = true;
                            break;
                        }
                    }
                    if !blocked {
                        let ta_out = top_any
                            .get(&(x + dx * 24, z + dz * 24))
                            .copied()
                            .unwrap_or(i32::MIN);
                        if ta_out < y {
                            return Some((dx, dz));
                        }
                    }
                }
                None
            };

            for z in (oz0 + 2)..=(oz1 - 2) {
                for x in (ox0 + 2)..=(ox1 - 2) {
                    let ta = match top_any.get(&(x, z)) {
                        Some(&v) => v,
                        None => continue,
                    };
                    let y_end = (ta - 1).min(oy1 - 1);
                    for y in (oy0 + 3)..=y_end {
                        if world.get_id(x, y, z) != 0 {
                            continue;
                        }
                        let b1 = is_opaque_cube(world, world.get_id(x, y - 1, z));
                        let b2 = is_opaque_cube(world, world.get_id(x, y - 2, z));
                        let a1_id = world.get_id(x, y + 1, z);
                        let a1 = is_glazed_or_closed_envelope(world, a1_id);
                        let a2 = a1_id == 0
                            && is_glazed_or_closed_envelope(world, world.get_id(x, y + 2, z));
                        if b1 && b2 && (a1 || a2) && !is_tree_canopy_context(world, x, y, z) {
                            for &(dx, dz) in &[(1, 0), (0, 1)] {
                                if world.get_id(x + dx, y, z + dz) == 0
                                    && world.get_id(x - dx, y, z - dz) == 0
                                {
                                    let up_pos = is_opaque_cube(
                                        world,
                                        world.get_id(x + dx * 2, y + 2, z + dz * 2),
                                    ) || is_opaque_cube(
                                        world,
                                        world.get_id(x + dx, y + 2, z + dz),
                                    );
                                    let up_neg = is_opaque_cube(
                                        world,
                                        world.get_id(x - dx * 2, y + 2, z - dz * 2),
                                    ) || is_opaque_cube(
                                        world,
                                        world.get_id(x - dx, y + 2, z - dz),
                                    );
                                    if (up_pos ^ up_neg)
                                        && let Some((edx, edz)) = escapes_horizontally(x, y, z)
                                    {
                                        let in1 = is_wind_passable(
                                            world,
                                            world.get_id(x - edx, y, z - edz),
                                        );
                                        let in2 = is_wind_passable(
                                            world,
                                            world.get_id(x - edx * 2, y, z - edz * 2),
                                        );
                                        let in3 = is_wind_passable(
                                            world,
                                            world.get_id(x - edx * 3, y, z - edz * 3),
                                        );
                                        let enters_room = is_wind_passable(
                                            world,
                                            world.get_id(x - edx, y - 1, z - edz),
                                        ) || is_wind_passable(
                                            world,
                                            world.get_id(x - edx, y + 1, z - edz),
                                        ) || is_wind_passable(
                                            world,
                                            world.get_id(x - edx * 2, y - 1, z - edz * 2),
                                        ) || is_wind_passable(
                                            world,
                                            world.get_id(x - edx * 2, y + 1, z - edz * 2),
                                        ) || is_wind_passable(
                                            world,
                                            world.get_id(x - edx * 3, y - 1, z - edz * 3),
                                        ) || is_wind_passable(
                                            world,
                                            world.get_id(x - edx * 3, y + 1, z - edz * 3),
                                        );
                                        let ta_in = top_any
                                            .get(&(x - edx * 3, z - edz * 3))
                                            .copied()
                                            .unwrap_or(i32::MIN);
                                        if in1 && in2 && in3 && enters_room && ta_in > y + 1 {
                                            if placed_set.insert((x, y, z)) {
                                                to_place.push((x, y, z));
                                            }
                                            if a2 && placed_set.insert((x, y + 1, z)) {
                                                to_place.push((x, y + 1, z));
                                            }
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        for (x, y, z) in to_place {
            world.set_id(x, y, z, seal_id);
            dirty.insert((x.div_euclid(16), z.div_euclid(16)));
            seam_sealed += 1;
        }
    }

    (roof_sealed, seam_sealed, dirty)
}

// ============================================================================
// v1.0.10 Chinese Architecture Specialization:
// 1. Cross-Dynasty & Regional Parametric Grammar (`era_profile`: 唐辽 / 宋金《营造法式》/
//    元 / 明清《工程做法则例》/ 江南水戗嫩戗发戗 / 晋陕重楼 / 徽派民居 + custom purlin_ratios)
// 2. C²-Continuous Calligraphic Feiyan (`生起` + `冲出` + `翼角起翘`, zero kink / zero bent-flap)
// 3. Material-Consistent 3D Geometric Roof Tiling (`tile_mode="geometric_rib"`: unified tile
//    field with physically raised `筒瓦` ribs over `板瓦` troughs + clean structural `剪边`)
// 4. Rigorous 5-Layer Timber Roof Assembly (`檩/撩檐枋 → 檐椽 → 飞椽/老仔角梁 → 望板 → 瓦作`)
// 5. Canonical Odd-Bay Deduplicated Column Grid Builder (`build_chinese_column_grid`)
// 6. Chinese Tectonic Auditor (`run_chinese_audit`: catches fake color-noise tiling, missing
//    wangban/rafters, unnatural feiyan curves, and messy/leftover uncleaned columns!)
// ============================================================================

/// Cross-dynasty & regional metrological profile for Chinese timber-frame roofs.
/// Never locked to a single dynasty: spans Tang-Liao, Song-Jin (营造法式), Yuan,
/// Ming-Qing (工程做法则例), Jiangnan/Southern 发戗, Shanxi vernacular, and Huizhou minju,
/// while allowing every parameter to be explicitly overridden per call.
#[derive(Clone, Debug)]
struct ChineseEraProfile {
    name: &'static str,
    label: &'static str,
    /// Normalized purlin station curve `(u in [0..1], h in [0..1])`
    purlin_pts: Vec<(f32, f32)>,
    /// Authentic roof rise / full span (`H / (2 * min(rx, rz))`)
    height_to_span: f32,
    /// Eave projection fraction of half-span
    eave_overhang_frac: f32,
    /// Eave smile (`生起`) as fraction of half-span
    shengqi_frac: f32,
    /// Corner outward sweep (`冲出`) as fraction of half-span
    wing_flare_frac: f32,
    /// Corner upward lift (`翼角起翘`) as fraction of half-span
    wing_lift_frac: f32,
    /// Fraction of eave half-length affected by the C² calligraphic corner sweep
    corner_zone: f32,
    /// Two-tier rafters (`檐椽` + stepped upper `飞椽/飞子`) vs single-layer vernacular rafters
    double_rafter: bool,
    /// Depth (blocks) of outer flying-rafter (`飞椽`) projection beyond `檐椽`
    fly_rafter_depth: f32,
    /// Default structural glazed trim border width (`剪边`, 0 = monochrome field)
    default_trim_border: f32,
    /// Authentic Dougong-to-column height ratio (for metadata & column-grid hints)
    dougong_col_ratio: f32,
}

/// Northern Song《营造法式》authentic top-down recursive `举折` purlin-station generator.
fn build_song_juzhe_pts(n_bays: usize, fold_first: f32) -> Vec<(f32, f32)> {
    let n = n_bays.clamp(2, 6);
    let mut ys = vec![0.0f32; n + 1];
    ys[n] = 1.0;
    for step in 0..(n - 1) {
        let k = n - 1 - step; // purlin index from top down: n-1, n-2, ..., 1
        let u_k = k as f32 / n as f32;
        let u_next = (k + 1) as f32 / n as f32;
        let y_chord = ys[k + 1] * (u_k / u_next);
        let drop = fold_first / 2.0_f32.powi(step as i32);
        ys[k] = (y_chord - drop).clamp(0.02 * u_k, ys[k + 1] - 0.05);
    }
    (0..=n).map(|k| (k as f32 / n as f32, ys[k])).collect()
}

/// Ming-Qing《工程做法则例》authentic bottom-up `举架` purlin-station generator (e.g. 五举→六五举→七五举→九举).
fn build_jujia_pts(bay_pitches: &[f32]) -> Vec<(f32, f32)> {
    let n = bay_pitches.len().max(2);
    let sum: f32 = bay_pitches.iter().copied().sum::<f32>().max(1e-4);
    let mut pts = Vec::with_capacity(n + 1);
    pts.push((0.0, 0.0));
    let mut acc = 0.0f32;
    for (i, &p) in bay_pitches.iter().enumerate() {
        acc += p.max(0.05);
        pts.push(((i + 1) as f32 / n as f32, (acc / sum).clamp(0.0, 1.0)));
    }
    if let Some(last) = pts.last_mut() {
        *last = (1.0, 1.0);
    }
    pts
}

impl ChineseEraProfile {
    fn from_name(raw: &str) -> Self {
        match raw.trim().to_lowercase().as_str() {
            "tang" | "liao" | "tang_liao" | "tang_dynasty" => Self {
                name: "tang_liao",
                label: "唐辽大木作（低平舒展·极深出檐·雄浑宽冲微翘）",
                purlin_pts: build_song_juzhe_pts(4, 0.075),
                height_to_span: 0.235,
                eave_overhang_frac: 0.29,
                shengqi_frac: 0.058,
                wing_flare_frac: 0.12,
                wing_lift_frac: 0.105,
                corner_zone: 0.36,
                double_rafter: true,
                fly_rafter_depth: 2.0,
                default_trim_border: 0.0,
                dougong_col_ratio: 0.48,
            },
            "yuan" | "yuan_dynasty" => Self {
                name: "yuan",
                label: "元代减柱大木作（稳健举折·刚劲出檐）",
                purlin_pts: build_song_juzhe_pts(4, 0.095),
                height_to_span: 0.305,
                eave_overhang_frac: 0.22,
                shengqi_frac: 0.036,
                wing_flare_frac: 0.11,
                wing_lift_frac: 0.16,
                corner_zone: 0.36,
                double_rafter: true,
                fly_rafter_depth: 2.0,
                default_trim_border: 1.5,
                dougong_col_ratio: 0.30,
            },
            "ming" | "qing" | "ming_qing" | "ming_qing_official" | "imperial"
            | "gongcheng_zuofa" => Self {
                name: "ming_qing_official",
                label: "明清官式《工程做法则例》（五举→六五举→七五举→九举·高峻威严·利落起翘）",
                purlin_pts: build_jujia_pts(&[0.50, 0.65, 0.75, 0.90]),
                height_to_span: 0.365,
                eave_overhang_frac: 0.19,
                shengqi_frac: 0.026,
                wing_flare_frac: 0.10,
                wing_lift_frac: 0.165,
                corner_zone: 0.32,
                double_rafter: true,
                fly_rafter_depth: 2.0,
                default_trim_border: 2.0,
                dougong_col_ratio: 0.20,
            },
            "jiangnan" | "southern" | "jiangnan_southern" | "suzhou" | "fujian" | "minnan" => {
                Self {
                    name: "jiangnan_southern",
                    label: "江南/苏式/闽粤发戗（轻盈柔折·水戗嫩戗大冲高翘如飞翼）",
                    purlin_pts: build_song_juzhe_pts(4, 0.115),
                    height_to_span: 0.295,
                    eave_overhang_frac: 0.23,
                    shengqi_frac: 0.055,
                    wing_flare_frac: 0.17,
                    wing_lift_frac: 0.26,
                    corner_zone: 0.42,
                    double_rafter: true,
                    fly_rafter_depth: 2.5,
                    default_trim_border: 0.0,
                    dougong_col_ratio: 0.24,
                }
            }
            "shanxi" | "vernacular_shanxi" | "gulou" | "northern_tower" => Self {
                name: "vernacular_shanxi",
                label: "晋陕北方重楼/鼓楼（劲健举架·深挑有力·琉璃剪边）",
                purlin_pts: build_jujia_pts(&[0.50, 0.65, 0.80, 0.95]),
                height_to_span: 0.345,
                eave_overhang_frac: 0.24,
                shengqi_frac: 0.046,
                wing_flare_frac: 0.14,
                wing_lift_frac: 0.21,
                corner_zone: 0.38,
                double_rafter: true,
                fly_rafter_depth: 2.0,
                default_trim_border: 2.0,
                dougong_col_ratio: 0.30,
            },
            "huizhou" | "huizhou_minju" | "minju" | "vernacular" => Self {
                name: "huizhou_minju",
                label: "徽派/江南民居（平缓小青瓦·素木单椽·轻折浅檐）",
                purlin_pts: build_jujia_pts(&[0.45, 0.55, 0.65]),
                height_to_span: 0.265,
                eave_overhang_frac: 0.14,
                shengqi_frac: 0.015,
                wing_flare_frac: 0.04,
                wing_lift_frac: 0.05,
                corner_zone: 0.24,
                double_rafter: false,
                fly_rafter_depth: 0.0,
                default_trim_border: 0.0,
                dougong_col_ratio: 0.15,
            },
            // Default: Northern Song / Jin《营造法式》balanced authentic baseline
            _ => Self {
                name: "song_jin",
                label: "宋金《营造法式》正统举折制（1/10·1/20·1/40折减·柔美反宇·双层重椽）",
                purlin_pts: build_song_juzhe_pts(4, 0.10),
                height_to_span: 0.285,
                eave_overhang_frac: 0.24,
                shengqi_frac: 0.046,
                wing_flare_frac: 0.12,
                wing_lift_frac: 0.17,
                corner_zone: 0.38,
                double_rafter: true,
                fly_rafter_depth: 2.0,
                default_trim_border: 2.0,
                dougong_col_ratio: 0.34,
            },
        }
    }
}

/// Fritsch-Carlson monotone cubic Hermite spline through historical purlin stations.
/// Produces C¹-smooth, strictly monotone, authentic concave roof sections with zero overshoot!
fn eval_purlin_spline(pts: &[(f32, f32)], u_in: f32) -> f32 {
    let n = pts.len();
    if n == 0 {
        return u_in.clamp(0.0, 1.0);
    }
    if n == 1 {
        return pts[0].1;
    }
    let u = u_in.clamp(pts[0].0, pts[n - 1].0);
    if n == 2 {
        let t = (u - pts[0].0) / (pts[1].0 - pts[0].0).max(1e-5);
        return pts[0].1 + t * (pts[1].1 - pts[0].1);
    }

    // Secant slopes
    let mut d = Vec::with_capacity(n - 1);
    for i in 0..(n - 1) {
        let h = (pts[i + 1].0 - pts[i].0).max(1e-5);
        d.push((pts[i + 1].1 - pts[i].1) / h);
    }
    // Monotone tangents
    let mut m = vec![0.0f32; n];
    m[0] = d[0];
    m[n - 1] = d[n - 2];
    for i in 1..(n - 1) {
        if d[i - 1] * d[i] <= 0.0 {
            m[i] = 0.0;
        } else {
            m[i] = 2.0 * d[i - 1] * d[i] / (d[i - 1] + d[i]);
        }
    }
    // Enforce Fritsch-Carlson monotonicity clamps
    for i in 0..(n - 1) {
        if d[i].abs() < 1e-6 {
            m[i] = 0.0;
            m[i + 1] = 0.0;
        } else {
            let a = m[i] / d[i];
            let b = m[i + 1] / d[i];
            let s = a * a + b * b;
            if s > 9.0 {
                let tau = 3.0 / s.sqrt();
                m[i] = tau * a * d[i];
                m[i + 1] = tau * b * d[i];
            }
        }
    }

    // Locate segment
    let mut seg = n - 2;
    for i in 0..(n - 1) {
        if u <= pts[i + 1].0 {
            seg = i;
            break;
        }
    }
    let h = (pts[seg + 1].0 - pts[seg].0).max(1e-5);
    let t = ((u - pts[seg].0) / h).clamp(0.0, 1.0);
    let t2 = t * t;
    let t3 = t2 * t;
    let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
    let h10 = t3 - 2.0 * t2 + t;
    let h01 = -2.0 * t3 + 3.0 * t2;
    let h11 = t3 - t2;
    (h00 * pts[seg].1 + h10 * h * m[seg] + h01 * pts[seg + 1].1 + h11 * h * m[seg + 1])
        .clamp(0.0, 1.0)
}

/// C²-continuous quintic smoothstep `s5(t) in [0..1]` (`f'=0, f''=0` at both ends).
#[inline]
fn smooth5(t_in: f32) -> f32 {
    let t = t_in.clamp(0.0, 1.0);
    t * t * t * (10.0 + t * (-15.0 + 6.0 * t))
}

struct EastAsianPalette {
    // Unified main roof field (筒瓦 & 板瓦 share ONE authentic material family — depth comes from 3D geometry!)
    tile_field_slab: String,
    tile_field_stair: String,
    tile_field_full: String,
    // Optional legacy trough tone (ONLY used when caller explicitly selects `tile_mode="alternating_tone"`)
    tile_alt_slab: String,
    tile_alt_stair: String,
    tile_alt_full: String,
    // Structural glazed border (`剪边`) — ONLY on outer eave trim & ridges, NEVER mixed into field!
    trim_slab: String,
    trim_stair: String,
    trim_full: String,
    ridge_full: String,
    ridge_accent: String,
    // Authentic 5-layer timber roof carpentry (`望板 / 檐椽 / 飞椽 / 檩条·角梁 / 飞椽头 / 瓦当`)
    wangban_full: String,
    eave_rafter_log: String,
    fly_rafter_log: String,
    purlin_log: String,
    rafter_tip_slab: String,
    wadang_trapdoor: String,
    // Gable & coffered ceiling
    gable_wall: String,
    gable_frame: String,
    ceiling_beam: String,
    ceiling_panel: String,
    ceiling_accent: String,
}

impl EastAsianPalette {
    fn from_preset(preset: &str, args: &Value) -> Self {
        let mut p = match preset.to_lowercase().as_str() {
            "song_grey_green_trim" | "moni_song" | "song_green_trim" => Self {
                // Authentic Song grey cylindrical tile field + emerald green glazed trim (`青灰筒瓦 + 绿琉璃剪边`)
                tile_field_slab: "deepslate_tile_slab".into(),
                tile_field_stair: "deepslate_tile_stairs".into(),
                tile_field_full: "deepslate_tiles".into(),
                tile_alt_slab: "polished_deepslate_slab".into(),
                tile_alt_stair: "polished_deepslate_stairs".into(),
                tile_alt_full: "polished_deepslate".into(),
                trim_slab: "dark_prismarine_slab".into(),
                trim_stair: "dark_prismarine_stairs".into(),
                trim_full: "dark_prismarine".into(),
                ridge_full: "dark_prismarine".into(),
                ridge_accent: "waxed_oxidized_cut_copper".into(),
                wangban_full: "spruce_planks".into(),
                eave_rafter_log: "stripped_spruce_log".into(),
                fly_rafter_log: "stripped_dark_oak_log".into(),
                purlin_log: "stripped_mangrove_log".into(),
                rafter_tip_slab: "smooth_quartz_slab".into(),
                wadang_trapdoor: "warped_trapdoor".into(),
                gable_wall: "calcite".into(),
                gable_frame: "stripped_mangrove_wood".into(),
                ceiling_beam: "stripped_mangrove_wood".into(),
                ceiling_panel: "spruce_planks".into(),
                ceiling_accent: "dark_prismarine".into(),
            },
            "tang_charcoal" | "song_slate" | "charcoal" | "huizhou_slate" => Self {
                // Pure monochrome charcoal/grey cylindrical tiles (`纯黛青灰瓦`)
                tile_field_slab: "deepslate_tile_slab".into(),
                tile_field_stair: "deepslate_tile_stairs".into(),
                tile_field_full: "deepslate_tiles".into(),
                tile_alt_slab: "polished_deepslate_slab".into(),
                tile_alt_stair: "polished_deepslate_stairs".into(),
                tile_alt_full: "polished_deepslate".into(),
                trim_slab: "polished_deepslate_slab".into(),
                trim_stair: "polished_deepslate_stairs".into(),
                trim_full: "polished_deepslate".into(),
                ridge_full: "polished_deepslate".into(),
                ridge_accent: "stone_bricks".into(),
                wangban_full: "spruce_planks".into(),
                eave_rafter_log: "stripped_spruce_log".into(),
                fly_rafter_log: "stripped_dark_oak_log".into(),
                purlin_log: "stripped_mangrove_log".into(),
                rafter_tip_slab: "smooth_quartz_slab".into(),
                wadang_trapdoor: "spruce_trapdoor".into(),
                gable_wall: "calcite".into(),
                gable_frame: "stripped_mangrove_wood".into(),
                ceiling_beam: "stripped_spruce_wood".into(),
                ceiling_panel: "spruce_planks".into(),
                ceiling_accent: "dark_prismarine".into(),
            },
            "imperial_gold" | "ming_yellow" | "gold" | "ming_imperial_gold" => Self {
                // Authentic Unified Ming-Qing Imperial Amber-Gold Glazed Tiles (`故宫官式黄琉璃瓦`)
                // Uses cohesive warm bamboo_mosaic + yellow_terracotta + raw_gold_block accents
                // (ZERO pale sandstone checkerboard, ZERO bright-orange raw copper, ZERO neon gold walls!)
                tile_field_slab: "bamboo_mosaic_slab".into(),
                tile_field_stair: "bamboo_mosaic_stairs".into(),
                tile_field_full: "yellow_terracotta".into(),
                tile_alt_slab: "bamboo_slab".into(),
                tile_alt_stair: "bamboo_stairs".into(),
                tile_alt_full: "yellow_terracotta".into(),
                trim_slab: "bamboo_slab".into(),
                trim_stair: "bamboo_stairs".into(),
                trim_full: "raw_gold_block".into(),
                ridge_full: "yellow_terracotta".into(),
                ridge_accent: "raw_gold_block".into(),
                wangban_full: "spruce_planks".into(),
                eave_rafter_log: "stripped_mangrove_log".into(),
                fly_rafter_log: "stripped_dark_oak_log".into(),
                purlin_log: "stripped_mangrove_log".into(),
                rafter_tip_slab: "dark_oak_slab".into(),
                wadang_trapdoor: "bamboo_trapdoor".into(),
                gable_wall: "red_terracotta".into(),
                gable_frame: "stripped_mangrove_wood".into(),
                ceiling_beam: "mangrove_planks".into(),
                ceiling_panel: "spruce_planks".into(),
                ceiling_accent: "dark_prismarine".into(),
            },
            // Shanxi glazed jade — unified oxidized copper jade roof field + muted aged copper trim!
            _ => Self {
                tile_field_slab: "waxed_oxidized_cut_copper_slab".into(),
                tile_field_stair: "waxed_oxidized_cut_copper_stairs".into(),
                tile_field_full: "waxed_oxidized_cut_copper".into(),
                tile_alt_slab: "dark_prismarine_slab".into(),
                tile_alt_stair: "dark_prismarine_stairs".into(),
                tile_alt_full: "dark_prismarine".into(),
                trim_slab: "waxed_weathered_cut_copper_slab".into(),
                trim_stair: "waxed_weathered_cut_copper_stairs".into(),
                trim_full: "waxed_weathered_cut_copper".into(),
                ridge_full: "dark_prismarine".into(),
                ridge_accent: "raw_gold_block".into(),
                wangban_full: "dark_oak_planks".into(),
                eave_rafter_log: "stripped_spruce_log".into(),
                fly_rafter_log: "stripped_dark_oak_log".into(),
                purlin_log: "stripped_mangrove_log".into(),
                rafter_tip_slab: "dark_oak_slab".into(),
                wadang_trapdoor: "bamboo_trapdoor".into(),
                gable_wall: "dark_prismarine".into(),
                gable_frame: "stripped_mangrove_wood".into(),
                ceiling_beam: "mangrove_planks".into(),
                ceiling_panel: "spruce_planks".into(),
                ceiling_accent: "dark_prismarine".into(),
            },
        };
        let ov = |dst: &mut String, k: &str| {
            if let Some(s) = args
                .get(k)
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
            {
                *dst = s.trim().trim_start_matches("minecraft:").to_string();
            }
        };
        ov(&mut p.tile_field_full, "tile_full");
        ov(&mut p.tile_field_slab, "tile_slab");
        ov(&mut p.tile_field_stair, "tile_stair");
        ov(&mut p.trim_full, "trim_full");
        ov(&mut p.trim_slab, "trim_slab");
        ov(&mut p.trim_stair, "trim_stair");
        ov(&mut p.wangban_full, "wangban");
        ov(&mut p.wangban_full, "soffit");
        ov(&mut p.eave_rafter_log, "eave_rafter");
        ov(&mut p.fly_rafter_log, "fly_rafter");
        ov(&mut p.purlin_log, "purlin");
        ov(&mut p.rafter_tip_slab, "rafter_tip");
        ov(&mut p.wadang_trapdoor, "wadang_trapdoor");
        ov(&mut p.ridge_accent, "ridge_accent");
        ov(&mut p.gable_wall, "gable_wall");
        p
    }
}

/// Format a log/wood block with exact axis orientation (`axis=x|y|z`), safely falling back for non-axis blocks.
fn oriented_timber(world: &mut World, base: &str, axis: char) -> u16 {
    let clean = base.trim().split('[').next().unwrap_or(base).trim();
    if clean.ends_with("_log")
        || clean.ends_with("_wood")
        || clean.ends_with("_stem")
        || clean.ends_with("_hyphae")
        || clean.ends_with("_pillar")
    {
        world
            .palette
            .get_or_insert(&format!("{}[axis={}]", clean, axis))
    } else {
        world.palette.get_or_insert(base)
    }
}

/// Build a 100%-watertight, cross-dynasty Chinese Classical Curved Roof
/// (`kind = "east_asian_roof"` / `"feiyan_roof"` / `"cruciform_xieshan"`).
///
/// v1.0.10 Chinese Architecture Specialization upgrades:
/// 1. **Cross-Dynasty & Regional `era_profile`**: `tang_liao` | `song_jin` (营造法式) | `yuan` |
///    `ming_qing_official` (工程做法则例) | `jiangnan_southern` (水戗/嫩戗发戗) |
///    `vernacular_shanxi` (晋陕鼓楼重楼) | `huizhou_minju` (徽派民居), plus custom `purlin_ratios`!
/// 2. **C²-Continuous Calligraphic Feiyan**: exact Fritsch-Carlson monotone cubic Hermite purlin
///    spline + C² quintic `生起` / `冲出` / `翼角起翘` sweep — ZERO corner creases or bent flaps!
/// 3. **Material-Consistent 3D Geometric Tiling (`tile_mode="geometric_rib"`)**: unified roof-field
///    tile material with physically raised `+0.45`-block `筒瓦` ribs over recessed `板瓦` troughs
///    (real 3D sunlight & AO shadows — ZERO fake dark/light zebra paint!) + clean structural `剪边`.
/// 4. **Rigorous 5-Layer Timber Carpentry (`rafter_structure=true`)**:
///    `檩/撩檐枋` (horizontal purlins) → `檐椽` (spaced lower eave rafters) → `飞椽/飞子` (stepped
///    upper flying rafters) + diagonal `老角梁/仔角梁` → continuous airtight `望板` sheathing → `瓦作`!
pub fn build_east_asian_roof(world: &mut World, args: &Value) -> Value {
    let cx = j_i32(args, "cx", 0);
    let y_eave = j_i32(args, "y", 64);
    let cz = j_i32(args, "cz", 0);
    let rx = j_i32(args, "rx", 24).clamp(4, 96);
    let rz = j_i32(args, "rz", 18).clamp(4, 96);

    let era_name = j_str(args, "era_profile", j_str(args, "era", "song_jin"));
    let mut era = ChineseEraProfile::from_name(era_name);

    // Allow custom bottom-up `purlin_ratios` (e.g. `[0.5, 0.65, 0.75, 0.9]`) or top-down `juzhe_fold`!
    if let Some(arr) = args.get("purlin_ratios").and_then(|v| v.as_array()) {
        let pitches: Vec<f32> = arr
            .iter()
            .filter_map(|x| x.as_f64().map(|n| n as f32))
            .collect();
        if pitches.len() >= 2 {
            era.purlin_pts = build_jujia_pts(&pitches);
        }
    } else if let Some(fold) = args.get("juzhe_fold").and_then(|v| v.as_f64()) {
        era.purlin_pts = build_song_juzhe_pts(4, (fold as f32).clamp(0.03, 0.16));
    }

    let min_half = rx.min(rz) as f32;
    let min_span = rx.min(rz) * 2;
    // v1.1.1 Scale-Proportional Eave Thickness Law (`材份缩放`):
    // Small pavilions/teahouses/corridors (min_span <= 16) default to light sleek eaves instead of heavy 5-layer hall carpentry;
    // Medium halls (17..=28) default to clean single-tier rafters; Large monumental halls (>= 29) engage full 5-layer double rafters!
    // Explicit caller parameters ALWAYS override these scale-aware defaults.
    let (scale_tier, def_rib_relief, def_trim_cap, def_rafter_struct, def_double_rafter) =
        if min_span <= 16 {
            ("small_thin_eave", 0.25f32, 1.0f32, false, false)
        } else if min_span <= 28 {
            ("medium_single_rafter", 0.35f32, 1.5f32, true, false)
        } else {
            ("large_five_layer", 0.45f32, 5.0f32, true, era.double_rafter)
        };
    let default_h = ((min_half * 2.0) * era.height_to_span).round() as i32;
    let height = j_i32(args, "height", default_h).clamp(4, 64);

    let roof_style = j_str(args, "roof_style", j_str(args, "style", "xieshan")).to_lowercase();
    let default_pal = match era.name {
        "tang_liao" | "huizhou_minju" | "jiangnan_southern" => "tang_charcoal",
        "ming_qing_official" => "ming_imperial_gold",
        "vernacular_shanxi" => "shanxi_jade",
        _ => "song_grey_green_trim",
    };
    let palette_preset = j_str(args, "palette_preset", j_str(args, "palette", default_pal));
    let tile_mode = j_str(args, "tile_mode", "geometric_rib").to_lowercase();
    let rib_pitch = j_i32(args, "rib_pitch", 2).clamp(2, 4);
    let rib_relief = j_f32(args, "rib_relief", def_rib_relief).clamp(0.0, 0.75);
    let trim_border = j_f32(
        args,
        "trim_border_width",
        era.default_trim_border.min(def_trim_cap),
    )
    .clamp(0.0, 5.0);

    let shengqi = j_f32(
        args,
        "shengqi",
        (min_half * era.shengqi_frac * 1.65).clamp(0.9, 3.0),
    )
    .clamp(0.0, 4.5);
    let wing_lift = j_f32(
        args,
        "wing_lift",
        (min_half * era.wing_lift_frac).clamp(0.8, 5.2),
    )
    .clamp(0.0, 8.5);
    let wing_flare = j_f32(
        args,
        "wing_flare",
        (min_half * era.wing_flare_frac).clamp(0.6, 2.8),
    )
    .clamp(0.0, 6.5);
    let corner_zone = j_f32(args, "corner_zone", era.corner_zone).clamp(0.20, 0.55);
    let eave_depth = j_f32(
        args,
        "eave_depth",
        (min_half * era.eave_overhang_frac).clamp(2.0, 7.5),
    )
    .clamp(1.5, 10.0);
    let double_rafter = j_bool(args, "double_rafter", def_double_rafter);
    let fly_depth = if double_rafter {
        j_f32(args, "fly_rafter_depth", era.fly_rafter_depth).clamp(1.5, 4.0)
    } else {
        0.0
    };
    let rafter_structure = j_bool(args, "rafter_structure", def_rafter_struct);

    let shoushan =
        j_i32(args, "shoushan", ((rx as f32) * 0.28).round() as i32).clamp(2, (rx - 3).max(2));
    let watertight = j_bool(args, "watertight", true);
    let trapdoor_wadang = j_bool(args, "trapdoor_wadang", true);
    let coffered_ceiling = j_bool(args, "coffered_ceiling", true);
    let wind_bells = j_bool(args, "wind_bells", true);

    let pal = EastAsianPalette::from_preset(palette_preset, args);
    let purlin_pts = era.purlin_pts.clone();
    let eval_section =
        |t: f32| -> f32 { y_eave as f32 + (height as f32) * eval_purlin_spline(&purlin_pts, t) };

    let rxf = rx as f32;
    let rzf = rz as f32;
    let bf_x = (rx - shoushan).max(3) as f32;
    let bf_z = (rz - shoushan.min(rz - 3).max(2)).max(3) as f32;
    let is_gable_only = matches!(roof_style.as_str(), "yingshan" | "xuanshan" | "gable");

    // 1. Evaluate exact C²-continuous heightfield:
    //    `surf[(lx, lz)] = (yf, in_dir, ed, lift, t_eff, nx, nz)`
    type RoofSurfaceSample = (f32, &'static str, f32, f32, f32, f32, f32);
    let pad = (wing_flare.ceil() as i32) + 2;
    let mut surf: HashMap<(i32, i32), RoofSurfaceSample> = HashMap::new();

    for lx in -(rx + pad)..=(rx + pad) {
        for lz in -(rz + pad)..=(rz + pad) {
            let ax = (lx as f32).abs();
            let az = (lz as f32).abs();

            // True 6-connected concave sweeping eave plan (`冲出`):
            // Straight eaves flare smoothly outward over the outer `corner_zone` of each edge,
            // meeting cleanly at the 45° diagonal wingtip with ZERO square ears AND ZERO detached corner blocks!
            let (lim_x, lim_z) = if is_gable_only || wing_flare <= 0.05 {
                (rxf, rzf)
            } else {
                let eff_cz = corner_zone.max(0.38);
                let fx_start = rzf * (1.0 - eff_cz);
                let fz_start = rxf * (1.0 - eff_cz);
                let fx_t =
                    ((az - fx_start) / (rzf * eff_cz + wing_flare * 0.85).max(1.0)).clamp(0.0, 1.0);
                let fz_t =
                    ((ax - fz_start) / (rxf * eff_cz + wing_flare * 0.85).max(1.0)).clamp(0.0, 1.0);
                // Smooth convex-to-concave quadratic flare (`t^1.65`) guarantees every flared eave step
                // has full face-adjacent shoulder support while tapering smoothly to a crisp corner tip!
                let curve_x = fx_t.powf(1.65);
                let curve_z = fz_t.powf(1.65);
                (rxf + wing_flare * curve_x, rzf + wing_flare * curve_z)
            };

            if ax > lim_x + 0.30 || az > lim_z + 0.30 {
                continue;
            }
            // Enforce crisp diagonal corner taper outside the core rectangle so corners never bulge into square paws:
            if !is_gable_only && ax > rxf + 0.30 && az > rzf + 0.30 {
                let ox = ax - rxf;
                let oz = az - rzf;
                let horn_u = (ox.max(oz) / wing_flare.max(0.5)).clamp(0.0, 1.0);
                let max_diag_spread = (wing_flare * 0.55 * (1.0 - 0.65 * horn_u)).max(1.05);
                if (ox - oz).abs() > max_diag_spread {
                    continue;
                }
            }

            let ed = (lim_x - ax).min(lim_z - az).max(0.0);
            let max_reach_x = (rxf + wing_flare).max(1.0);
            let max_reach_z = (rzf + wing_flare).max(1.0);
            let nx = (ax / max_reach_x).clamp(0.0, 1.0);
            let nz = (az / max_reach_z).clamp(0.0, 1.0);

            // Unified C²-smooth `生起` (eave smile) + `翼角起翘` (gradual sweeping corner upturn to tip!)
            let sq_blend_depth = (min_half * 0.42).max(5.0);
            let inward_sq = 1.0 - smooth5((ed / sq_blend_depth).clamp(0.0, 1.0));
            let s_edge = if is_gable_only { nx } else { nx.max(nz) };
            let sq_lift = shengqi * s_edge.powf(2.4) * inward_sq;

            let corner_l = if is_gable_only {
                sq_lift
            } else {
                let c_min = ((nx.min(nz) - (1.0 - corner_zone.max(0.40))) / corner_zone.max(0.40))
                    .clamp(0.0, 1.0);
                let c_max = ((nx.max(nz) - (1.0 - corner_zone.max(0.40))) / corner_zone.max(0.40))
                    .clamp(0.0, 1.0);
                let corner_u = (c_min * c_max).sqrt();
                // Gentle gradual quadratic-cubic upturn (`u^1.9`) so the whole corner wing lifts smoothly
                // instead of snapping vertically at the single last pixel!
                sq_lift + wing_lift * corner_u.powf(1.9)
            };

            // Roof slope coordinate `t_eff in [0..1]` mapped smoothly onto the flared plan!
            let tz = ((lim_z - az) / lim_z.max(1.0)).clamp(0.0, 1.0);
            let tx = ((lim_x - ax) / lim_x.max(1.0)).clamp(0.0, 1.0);
            let tx_hip = ((lim_x - ax) / lim_z.max(1.0)).clamp(0.0, 1.0);
            let tz_hip = ((lim_z - az) / lim_x.max(1.0)).clamp(0.0, 1.0);

            let (t_eff, in_dir) = match roof_style.as_str() {
                "cruciform_xieshan" | "cruciform" | "cross_xieshan" => {
                    let ta = if ax <= bf_x { tz } else { tz.min(tx_hip) };
                    let tb = if az <= bf_z { tx } else { tx.min(tz_hip) };
                    if ta >= tb {
                        let d = if ax > bf_x && tx_hip < tz {
                            if lx > 0 { "west" } else { "east" }
                        } else if lz > 0 {
                            "north"
                        } else {
                            "south"
                        };
                        (ta, d)
                    } else {
                        let d = if az > bf_z && tz_hip < tx {
                            if lz > 0 { "north" } else { "south" }
                        } else if lx > 0 {
                            "west"
                        } else {
                            "east"
                        };
                        (tb, d)
                    }
                }
                "wudian" | "hip" | "cuanjian" | "pavilion" | "pyramid" => {
                    let t_h = tx.min(tz);
                    let d = if tx <= tz {
                        if lx > 0 { "west" } else { "east" }
                    } else if lz > 0 {
                        "north"
                    } else {
                        "south"
                    };
                    (t_h, d)
                }
                "yingshan" | "xuanshan" | "gable" => (tz, if lz > 0 { "north" } else { "south" }),
                // Default: authentic Xieshan (`歇山顶`) with inset `收山` gables at ±bf_x
                _ => {
                    if ax <= bf_x {
                        (tz, if lz > 0 { "north" } else { "south" })
                    } else {
                        let t_h = tz.min(tx_hip);
                        let d = if tx_hip <= tz {
                            if lx > 0 { "west" } else { "east" }
                        } else if lz > 0 {
                            "north"
                        } else {
                            "south"
                        };
                        (t_h, d)
                    }
                }
            };

            let yf = eval_section(t_eff) + corner_l;
            surf.insert((lx, lz), (yf, in_dir, ed, corner_l, t_eff, nx, nz));
        }
    }

    // Prune any diagonally-only isolated tip cells (ensure 100% 6-connected eave corners — zero floating dots!)
    if !is_gable_only {
        let mut changed = true;
        while changed {
            changed = false;
            let isolated: Vec<(i32, i32)> = surf
                .keys()
                .copied()
                .filter(|&(lx, lz)| {
                    if (lx as f32).abs() <= rxf && (lz as f32).abs() <= rzf {
                        return false;
                    }
                    let face_nb = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                        .iter()
                        .filter(|&&(dx, dz)| surf.contains_key(&(lx + dx, lz + dz)))
                        .count();
                    face_nb == 0
                })
                .collect();
            for k in isolated {
                surf.remove(&k);
                changed = true;
            }
        }
    }

    // Palette IDs
    let wangban_id = world.palette.get_or_insert(&pal.wangban_full);
    let eave_rafter_x = oriented_timber(world, &pal.eave_rafter_log, 'x');
    let eave_rafter_z = oriented_timber(world, &pal.eave_rafter_log, 'z');
    let fly_rafter_x = oriented_timber(world, &pal.fly_rafter_log, 'x');
    let fly_rafter_z = oriented_timber(world, &pal.fly_rafter_log, 'z');
    let purlin_x = oriented_timber(world, &pal.purlin_log, 'x');
    let purlin_z = oriented_timber(world, &pal.purlin_log, 'z');
    let corner_beam_id = oriented_timber(world, &pal.purlin_log, 'y');
    let rafter_tip_top_id = world
        .palette
        .get_or_insert(&format!("{}[type=top]", pal.rafter_tip_slab));

    let field_full_id = world.palette.get_or_insert(&pal.tile_field_full);
    let field_slab_bot_id = world
        .palette
        .get_or_insert(&format!("{}[type=bottom]", pal.tile_field_slab));
    let alt_full_id = world.palette.get_or_insert(&pal.tile_alt_full);
    let alt_slab_bot_id = world
        .palette
        .get_or_insert(&format!("{}[type=bottom]", pal.tile_alt_slab));

    let trim_full_id = world.palette.get_or_insert(&pal.trim_full);
    let trim_slab_bot_id = world
        .palette
        .get_or_insert(&format!("{}[type=bottom]", pal.trim_slab));
    let ridge_full_id = world.palette.get_or_insert(&pal.ridge_full);
    let ridge_acc_id = world.palette.get_or_insert(&pal.ridge_accent);

    let mut voxels_placed = 0usize;
    let mut wangban_placed = 0usize;
    let mut rafter_placed = 0usize;
    let mut fly_rafter_placed = 0usize;
    let mut purlin_placed = 0usize;
    let mut corner_beam_placed = 0usize;

    // 2. Render Rigorous 5-Layer Chinese Timber Roof Assembly + Material-Consistent 3D Geometric Tiles!
    for (&(lx, lz), &(yf, in_dir, ed, lift, t_eff, nx, nz)) in &surf {
        let wx = cx + lx;
        let wz = cz + lz;
        let slope_along_z = in_dir == "north" || in_dir == "south";
        let rib_coord = if slope_along_z { lx } else { lz };
        let is_rib = rib_coord.rem_euclid(rib_pitch) == 0;
        let is_rafter_col = rib_coord.rem_euclid(2) == 0;
        let is_rim = ed <= 1.05;
        let is_trim_band = trim_border > 0.25 && ed <= trim_border;
        let on_corner_diag = !is_gable_only && nx > 0.50 && nz > 0.50 && (nx - nz).abs() <= 0.11;

        // Base sheathing reference height (from un-ribbed continuous curve `yf`)
        let y_base_half = (yf * 2.0).round() * 0.5;
        let yi_base = y_base_half.floor() as i32;

        // v1.2.1 Roof Poke-Through Guard: shave stray 1..3-block parapets/corner pillars protruding
        // directly through the curved roof slope while 100% preserving tall upper stories (y+4 solid) & trees!
        if j_bool(args, "clear_above", true) && world.get_id(wx, yi_base + 4, wz) == 0 {
            for yc in (yi_base + 1)..=(yi_base + 3) {
                let cid = world.get_id(wx, yc, wz);
                if cid != 0 && !is_foliage_block(world, cid) {
                    world.set_id(wx, yc, wz, 0);
                }
            }
        }

        // Neighbor minimum base height guarantees continuous watertight `望板` vertical skirt!
        let mut min_nb_y = yi_base;
        for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
            if let Some(&(nyf, _, _, _, _, _, _)) = surf.get(&(lx + dx, lz + dz)) {
                let nyi = ((nyf * 2.0).round() * 0.5).floor() as i32;
                if nyi < min_nb_y {
                    min_nb_y = nyi;
                }
            }
        }

        // ---- LAYER 4: Continuous 100%-Watertight `望板` (Roof Sheathing Deck, ABOVE rafters, BELOW tiles!) ----
        let y_sheath_bot = if watertight {
            let mut yb = (min_nb_y - 1).max(y_eave - 1);
            if ed > fly_depth + 0.8 && ed <= eave_depth + 1.5 && lift >= 0.5 && yb > y_eave {
                // Close inner eave wedge right down to y_eave -> ZERO EAVE_OVERHANG_GAP!
                yb = y_eave;
            }
            yb.min(yi_base - 1)
        } else {
            yi_base - 1
        };

        let is_horn_tip =
            !is_gable_only && (lx as f32).abs() > rxf + 0.2 && (lz as f32).abs() > rzf + 0.2;
        if !is_rim {
            for ys in y_sheath_bot..=(yi_base - 1) {
                world.set_id(wx, ys, wz, wangban_id);
                wangban_placed += 1;
            }
        } else if is_horn_tip {
            // Outer rim of flying corner horn: sleek thin underside
            world.set_id(wx, yi_base - 1, wz, rafter_tip_top_id);
            wangban_placed += 1;
        } else {
            // Outer eave nose (`小连檐 / 望板收口`) directly beneath eave lip
            world.set_id(
                wx,
                yi_base - 1,
                wz,
                if is_rafter_col {
                    rafter_tip_top_id
                } else {
                    wangban_id
                },
            );
            wangban_placed += 1;
        }

        // ---- LAYERS 1..3: Rigorous Timber Carpentry (`檩条 → 檐椽 → 飞椽/飞子 → 老/仔角梁`) ----
        if rafter_structure {
            let y_under = y_sheath_bot - 1;
            if on_corner_diag && ed <= eave_depth + 4.0 {
                // Heavy diagonal `老角梁` (Main Corner Hip Beam) + `仔角梁` (Upturned Subsidiary Corner Beam)
                world.set_id(wx, y_under, wz, corner_beam_id);
                if ed > 1.2 {
                    world.set_id(
                        wx,
                        y_under - 1,
                        wz,
                        if slope_along_z { purlin_x } else { purlin_z },
                    );
                }
                corner_beam_placed += 1;
            } else if double_rafter && ed <= fly_depth + 0.5 {
                // LAYER 3: Upper Tier `飞椽 / 飞子` (Square Flying Rafters) — spaced with authentic shadow gaps!
                if is_rafter_col {
                    let fly_id = if is_rim {
                        rafter_tip_top_id
                    } else if slope_along_z {
                        fly_rafter_z
                    } else {
                        fly_rafter_x
                    };
                    world.set_id(wx, y_under, wz, fly_id);
                    fly_rafter_placed += 1;
                }
            } else {
                // LAYER 2: Lower Tier `檐椽` (Round Eave Rafters) — perpendicular to eave, spaced 1-on/1-off!
                let stepped_eave_band =
                    double_rafter && ed > fly_depth + 0.5 && ed <= fly_depth + 2.2;
                let y_rafter = if stepped_eave_band {
                    y_under - 1
                } else {
                    y_under
                };
                if is_rafter_col {
                    let raf_id = if slope_along_z {
                        eave_rafter_z
                    } else {
                        eave_rafter_x
                    };
                    world.set_id(wx, y_rafter, wz, raf_id);
                    rafter_placed += 1;
                }
                // `连檐 / 撩檐枋` horizontal eave tie-beam directly beneath the outer tip of `檐椽`!
                if (ed - (fly_depth + 1.2)).abs() <= 0.65 || (ed - eave_depth).abs() <= 0.65 {
                    let beam_id = if slope_along_z { purlin_x } else { purlin_z };
                    world.set_id(wx, y_rafter - 1, wz, beam_id);
                    purlin_placed += 1;
                }
                // LAYER 1: Horizontal `槫 / 檩` Purlins parallel to eave at authentic historical purlin stations!
                let on_purlin_station = purlin_pts
                    .iter()
                    .skip(1)
                    .any(|&(u_st, _)| (t_eff - u_st).abs() <= 0.032);
                if on_purlin_station && ed > eave_depth {
                    let p_id = if slope_along_z { purlin_x } else { purlin_z };
                    world.set_id(wx, y_rafter - 1, wz, p_id);
                    purlin_placed += 1;
                }
            }
        }

        // ---- LAYER 5: Material-Consistent 3D Geometric Roof Tiles (`筒瓦` physically higher than `板瓦`!) ----
        let y_tile_f = if tile_mode == "geometric_rib" && is_rib && !is_rim {
            yf + rib_relief
        } else {
            yf
        };
        let y_tile_half = (y_tile_f * 2.0).round() * 0.5;
        let yi = y_tile_half.floor() as i32;
        let is_upper = (y_tile_half - yi as f32) >= 0.25;

        // If raised 3D rib stepped up by +1 full voxel above `yi_base`, keep base opaque so zero pinhole forms!
        if yi > yi_base {
            world.set_id(
                wx,
                yi_base,
                wz,
                if is_trim_band {
                    trim_full_id
                } else {
                    field_full_id
                },
            );
        }

        let (use_full, use_slab_bot, use_stair_base) = if is_trim_band {
            (trim_full_id, trim_slab_bot_id, pal.trim_stair.as_str())
        } else if tile_mode == "alternating_tone" && !is_rib {
            (alt_full_id, alt_slab_bot_id, pal.tile_alt_stair.as_str())
        } else {
            // DEFAULT `geometric_rib` & `monochrome`: 100% unified authentic tile material across the roof field!
            (
                field_full_id,
                field_slab_bot_id,
                pal.tile_field_stair.as_str(),
            )
        };

        let stair_id = world.palette.get_or_insert(&format!(
            "{}[facing={},half=bottom,shape=straight]",
            use_stair_base, in_dir
        ));

        if is_rim {
            // Keep outer eave edge continuous & crisp (NEVER alternating full/slab battlement teeth!).
            if is_horn_tip {
                world.set_id(wx, yi, wz, if is_upper { use_full } else { use_slab_bot });
                if is_upper {
                    world.set_id(wx, yi + 1, wz, use_slab_bot);
                }
            } else if is_upper {
                world.set_id(wx, yi, wz, use_full);
                world.set_id(wx, yi + 1, wz, use_slab_bot);
            } else {
                world.set_id(wx, yi, wz, stair_id);
            }
            // Subtle 0.18-block `瓦当` fascia micro-detail tucked cleanly on the shadowed underside (`yi - 1`)
            // of large monumental eaves — NEVER jutting out at `yi` as crenellated sawtooth teeth!
            if trapdoor_wadang
                && scale_tier == "large_five_layer"
                && is_rib
                && ed <= 0.85
                && !is_horn_tip
            {
                let (ox, oz, out_f) = match in_dir {
                    "north" => (0, 1, "south"),
                    "south" => (0, -1, "north"),
                    "west" => (1, 0, "east"),
                    _ => (-1, 0, "west"),
                };
                if !surf.contains_key(&(lx + ox, lz + oz))
                    && world.get_id(wx + ox, yi - 1, wz + oz) == 0
                {
                    let td_id = world.palette.get_or_insert(&format!(
                        "{}[facing={},half=top,open=true]",
                        pal.wadang_trapdoor, out_f
                    ));
                    world.set_id(wx + ox, yi - 1, wz + oz, td_id);
                    voxels_placed += 1;
                }
            }
        } else if is_upper {
            world.set_id(wx, yi, wz, use_full);
            world.set_id(wx, yi + 1, wz, use_slab_bot);
        } else {
            world.set_id(wx, yi, wz, stair_id);
        }
        voxels_placed += 1;
    }

    // 3. Recessed Xieshan `山花` Gables & Main Ridge (`正脊`) + Glazed `鸱吻`
    let y_ridge = eval_section(1.0).floor() as i32;
    let gable_wall_id = world.palette.get_or_insert(&pal.gable_wall);
    let gable_frame_id = world.palette.get_or_insert(&pal.gable_frame);

    let place_gable_end = |world: &mut World, is_x: bool, sign: i32, bf: i32, half_span: i32| {
        let g_wall_pos = bf - 2;
        let y_gbase = eval_section(((rx - g_wall_pos).max(0) as f32) / rzf.max(1.0)).floor() as i32;
        for w in -(half_span)..=(half_span) {
            let t = ((half_span as f32) - (w as f32).abs()) / (half_span as f32).max(1.0);
            let yr = eval_section(t).floor() as i32;
            if yr > y_gbase {
                for y in y_gbase..yr {
                    let id = if w == 0 || y == y_gbase {
                        gable_frame_id
                    } else {
                        gable_wall_id
                    };
                    if is_x {
                        world.set_id(cx + g_wall_pos * sign, y, cz + w, id);
                        world.set_id(cx + (g_wall_pos - 1) * sign, y, cz + w, wangban_id);
                    } else {
                        world.set_id(cx + w, y, cz + g_wall_pos * sign, id);
                        world.set_id(cx + w, y, cz + (g_wall_pos - 1) * sign, wangban_id);
                    }
                }
            }
            // Overhanging `博风板` & `垂脊`
            if is_x {
                world.set_id(cx + bf * sign, yr, cz + w, ridge_full_id);
                world.set_id(
                    cx + bf * sign,
                    yr + 1,
                    cz + w,
                    if w.rem_euclid(2) == 0 {
                        trim_slab_bot_id
                    } else {
                        field_slab_bot_id
                    },
                );
            } else {
                world.set_id(cx + w, yr, cz + bf * sign, ridge_full_id);
                world.set_id(
                    cx + w,
                    yr + 1,
                    cz + bf * sign,
                    if w.rem_euclid(2) == 0 {
                        trim_slab_bot_id
                    } else {
                        field_slab_bot_id
                    },
                );
            }
        }
    };

    if matches!(
        roof_style.as_str(),
        "xieshan"
            | "cruciform_xieshan"
            | "cruciform"
            | "cross_xieshan"
            | "yingshan"
            | "xuanshan"
            | "gable"
    ) {
        let bfx = if is_gable_only { rx } else { bf_x as i32 };
        for x in -bfx..=bfx {
            world.set_id(cx + x, y_ridge, cz, ridge_full_id);
            world.set_id(
                cx + x,
                y_ridge + 1,
                cz,
                if x.rem_euclid(2) == 0 {
                    ridge_acc_id
                } else {
                    ridge_full_id
                },
            );
            world.set_id(cx + x, y_ridge + 2, cz, trim_slab_bot_id);
        }
        for sx in [-1i32, 1i32] {
            world.set_id(cx + (bfx - 1) * sx, y_ridge + 2, cz, ridge_acc_id);
            world.set_id(cx + (bfx - 1) * sx, y_ridge + 3, cz, ridge_acc_id);
            world.set_id(cx + (bfx - 1) * sx, y_ridge + 4, cz, trim_slab_bot_id);
            world.set_id(cx + (bfx - 2) * sx, y_ridge + 3, cz, trim_slab_bot_id);
            place_gable_end(world, true, sx, bfx, rz - 2);
        }
    }
    if matches!(
        roof_style.as_str(),
        "cruciform_xieshan" | "cruciform" | "cross_xieshan"
    ) {
        let bfz = bf_z as i32;
        for z in -bfz..=bfz {
            world.set_id(cx, y_ridge, cz + z, ridge_full_id);
            world.set_id(
                cx,
                y_ridge + 1,
                cz + z,
                if z.rem_euclid(2) == 0 {
                    ridge_acc_id
                } else {
                    ridge_full_id
                },
            );
            world.set_id(cx, y_ridge + 2, cz + z, trim_slab_bot_id);
        }
        for sz in [-1i32, 1i32] {
            world.set_id(cx, y_ridge + 2, cz + (bfz - 1) * sz, ridge_acc_id);
            world.set_id(cx, y_ridge + 3, cz + (bfz - 1) * sz, ridge_acc_id);
            world.set_id(cx, y_ridge + 4, cz + (bfz - 1) * sz, trim_slab_bot_id);
            world.set_id(cx, y_ridge + 3, cz + (bfz - 2) * sz, trim_slab_bot_id);
            place_gable_end(world, false, sz, bfz, rx - 2);
        }
        for dy in 1..=5 {
            world.set_id(
                cx,
                y_ridge + dy,
                cz,
                if dy % 2 == 1 {
                    ridge_acc_id
                } else {
                    ridge_full_id
                },
            );
        }
        let rod = world.palette.get_or_insert("lightning_rod");
        world.set_id(cx, y_ridge + 6, cz, rod);
    }

    // 4. Optional Wind Bells (`风铃`) hanging cleanly beneath the 4 smooth 6-connected wingtips (no vertical cactus pegs!)
    if wind_bells && !is_gable_only {
        let chain_id = world.palette.get_or_insert("iron_chain[axis=y]");
        let lantern_id = world.palette.get_or_insert("lantern[hanging=true]");
        for sx in [-1i32, 1i32] {
            for sz in [-1i32, 1i32] {
                if let Some((&(tlx, tlz), &(yf, _, _, _, _, _, _))) = surf
                    .iter()
                    .filter(|&(&(lx, lz), _)| lx * sx > 0 && lz * sz > 0)
                    .max_by_key(|&(&(lx, lz), _)| lx * sx + lz * sz)
                {
                    let ty = ((yf * 2.0).round() * 0.5).floor() as i32;
                    world.set_id(cx + tlx, ty - 1, cz + tlz, chain_id);
                    world.set_id(cx + tlx, ty - 2, cz + tlz, lantern_id);
                }
            }
        }
    }

    // 5. Optional Watertight Interior Coffered Ceiling (`井口天花`; set `false` for `彻上露明造` exposed purlins/rafters!)
    let mut ceiling_placed = 0usize;
    if coffered_ceiling {
        let beam_id = world.palette.get_or_insert(&pal.ceiling_beam);
        let panel_id = world.palette.get_or_insert(&pal.ceiling_panel);
        let acc_id = world.palette.get_or_insert(&pal.ceiling_accent);
        let in_rx = (rx - 4).max(2);
        let in_rz = (rz - 4).max(2);
        for lx in -in_rx..=in_rx {
            for lz in -in_rz..=in_rz {
                let on_beam = lx.rem_euclid(6) == 0 || lz.rem_euclid(6) == 0;
                let on_acc = lx.rem_euclid(6) == 3 || lz.rem_euclid(6) == 3;
                world.set_id(cx + lx, y_eave, cz + lz, panel_id);
                if on_beam {
                    world.set_id(cx + lx, y_eave - 1, cz + lz, beam_id);
                } else if on_acc {
                    world.set_id(cx + lx, y_eave - 1, cz + lz, acc_id);
                }
                ceiling_placed += 1;
            }
        }
    }

    json!({
        "ok": true,
        "kind": "east_asian_roof",
        "scale_tier": scale_tier,
        "era_profile": era.name,
        "era_label": era.label,
        "roof_style": roof_style,
        "palette_preset": palette_preset,
        "tile_mode": tile_mode,
        "rib_pitch": rib_pitch,
        "rib_relief": rib_relief,
        "trim_border_width": trim_border,
        "rafter_structure": rafter_structure,
        "double_rafter": double_rafter,
        "watertight": watertight,
        "trapdoor_wadang": trapdoor_wadang,
        "coffered_ceiling": coffered_ceiling,
        "center": [cx, y_eave, cz],
        "span_xz": [rx * 2 + 1, rz * 2 + 1],
        "height": height,
        "rise_to_span_ratio": ((height as f32) / (min_half * 2.0).max(1.0) * 1000.0).round() / 1000.0,
        "shengqi": (shengqi * 100.0).round() / 100.0,
        "wing_flare": (wing_flare * 100.0).round() / 100.0,
        "wing_lift": (wing_lift * 100.0).round() / 100.0,
        "ridge_y": y_ridge,
        "roof_voxels": voxels_placed,
        "wangban_sheathing_voxels": wangban_placed,
        "sheathing_voxels": wangban_placed,
        "rafter_voxels": rafter_placed,
        "fly_rafter_voxels": fly_rafter_placed,
        "purlin_voxels": purlin_placed,
        "corner_beam_voxels": corner_beam_placed,
        "ceiling_voxels": ceiling_placed
    })
}

// ============================================================================
// Canonical Odd-Bay Deduplicated Chinese Column Grid Builder (`chinese_column_grid`)
// ============================================================================

/// Build a strictly axis-aligned, odd-bay, deduplicated Chinese Timber Column Network (`柱网`),
/// with optional stale-column pre-cleanup (`clear_stale_columns=true`), Song/Tang `生起` corner rise,
/// `减柱造` explicit column omission, `抱厦` shared-axis wings (zero double-column collisions!),
/// carved `覆盆柱础` stone bases, and continuous `阑额 / 额枋` lintel beams!
pub fn build_chinese_column_grid(world: &mut World, args: &Value) -> Value {
    let cx = j_i32(args, "cx", 0);
    let cz = j_i32(args, "cz", 0);
    let y_floor = j_i32(args, "y_floor", j_i32(args, "y", 64));
    let col_height = j_i32(args, "col_height", j_i32(args, "height", 10)).clamp(4, 32);
    let era_name = j_str(args, "era_profile", j_str(args, "era", "song_jin"));
    let era = ChineseEraProfile::from_name(era_name);

    let radius_mode = j_i32(args, "radius_mode", 1).clamp(0, 2); // 0=1x1, 1=3x3 cross/octagonal, 2=3x3 monumental
    let min_spacing = j_i32(args, "min_spacing", if radius_mode == 0 { 3 } else { 5 }).clamp(3, 12);
    let clear_stale = j_bool(args, "clear_stale_columns", true);
    let perimeter_only = j_bool(args, "perimeter_only", false);
    let add_lintels = j_bool(args, "add_lintels", true);
    let add_shengqi = j_bool(
        args,
        "shengqi_rise",
        matches!(
            era.name,
            "tang_liao" | "song_jin" | "yuan" | "vernacular_shanxi"
        ),
    );

    let col_block = j_str(args, "column", "stripped_mangrove_wood");
    let base_block = j_str(args, "column_base", "polished_andesite");
    let base_slab_block = j_str(args, "column_base_slab", "polished_andesite_slab");
    let beam_block = j_str(args, "beam", "mangrove_planks");
    let lintel_accent = j_str(args, "lintel_accent", "dark_prismarine");

    // 1. Parse or synthesize canonical symmetric ODD-BAY `x_axes` & `z_axes`!
    let parse_axes = |k: &str| -> Option<Vec<i32>> {
        args.get(k)
            .and_then(|v| v.as_array())
            .map(|a| {
                let mut xs: Vec<i32> = a
                    .iter()
                    .filter_map(|x| x.as_i64().map(|n| n as i32))
                    .collect();
                xs.sort_unstable();
                xs.dedup();
                xs
            })
            .filter(|v| v.len() >= 2)
    };

    let x_axes: Vec<i32> = parse_axes("x_axes").unwrap_or_else(|| {
        let mut bays_x = j_i32(args, "bays_x", 5).clamp(3, 11);
        if bays_x % 2 == 0 {
            bays_x += 1; // Enforce authentic Chinese odd-bay symmetry!
        }
        let ming_w = j_i32(args, "mingjian_w", 8).clamp(4, 24);
        let ci_w = j_i32(args, "cijian_w", (ming_w - 2).max(4)).clamp(4, 20);
        let shao_w = j_i32(args, "shaojian_w", (ci_w - 1).max(4)).clamp(3, 18);
        let half_bays = (bays_x - 1) / 2;
        let mut xs = vec![cx - ming_w / 2, cx + ming_w / 2];
        let mut pos_r = cx + ming_w / 2;
        let mut pos_l = cx - ming_w / 2;
        for b in 0..half_bays {
            let step = if b == 0 { ci_w } else { shao_w };
            pos_r += step;
            pos_l -= step;
            xs.push(pos_l);
            xs.push(pos_r);
        }
        xs.sort_unstable();
        xs.dedup();
        xs
    });

    let z_axes: Vec<i32> = parse_axes("z_axes").unwrap_or_else(|| {
        let bays_z = j_i32(args, "bays_z", 3).clamp(2, 9);
        let depth_step = j_i32(args, "bay_depth", 7).clamp(4, 20);
        let total = bays_z * depth_step;
        let z0 = cz - total / 2;
        (0..=bays_z).map(|i| z0 + i * depth_step).collect()
    });

    let x_min = *x_axes.first().unwrap_or(&cx);
    let x_max = *x_axes.last().unwrap_or(&cx);
    let z_min = *z_axes.first().unwrap_or(&cz);
    let z_max = *z_axes.last().unwrap_or(&cz);

    // Parse explicit `减柱造` omit list
    let mut omit_set: HashSet<(i32, i32)> = HashSet::new();
    if let Some(arr) = args.get("jianzhu_omit").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(pair) = item.as_array()
                && pair.len() >= 2
                && let (Some(ox), Some(oz)) = (pair[0].as_i64(), pair[1].as_i64())
            {
                omit_set.insert((ox as i32, oz as i32));
            }
        }
    }

    // 2. Collect candidate canonical column points (main hall + optional shared-axis `抱厦` wings)
    //    and deduplicate strictly by `min_spacing` so NO two columns EVER collide!
    let mut candidates: Vec<(i32, i32, bool)> = Vec::new(); // (x, z, is_outer)
    for &x in &x_axes {
        for &z in &z_axes {
            let is_outer = x == x_min || x == x_max || z == z_min || z == z_max;
            if perimeter_only && !is_outer {
                continue;
            }
            if omit_set.contains(&(x, z)) {
                continue;
            }
            candidates.push((x, z, is_outer));
        }
    }

    // Optional `baosha_wings` sharing canonical grid coordinates
    if let Some(wings) = args.get("baosha_wings").and_then(|v| v.as_array()) {
        for w in wings {
            let wxs: Vec<i32> = w
                .get("x_axes")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_i64().map(|n| n as i32))
                        .collect()
                })
                .unwrap_or_default();
            let wzs: Vec<i32> = w
                .get("z_axes")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_i64().map(|n| n as i32))
                        .collect()
                })
                .unwrap_or_default();
            for &wx in &wxs {
                for &wz in &wzs {
                    if !omit_set.contains(&(wx, wz)) {
                        candidates.push((wx, wz, true));
                    }
                }
            }
        }
    }

    let mut placed_cols: Vec<(i32, i32, bool)> = Vec::new();
    let mut deduplicated = 0usize;
    let mut gx0 = x_min;
    let mut gx1 = x_max;
    let mut gz0 = z_min;
    let mut gz1 = z_max;

    for (x, z, is_outer) in candidates {
        let too_close = placed_cols.iter().any(|&(px, pz, _)| {
            let dx = (px - x) as f32;
            let dz = (pz - z) as f32;
            (dx * dx + dz * dz).sqrt() < (min_spacing as f32 - 0.1)
        });
        if too_close {
            deduplicated += 1;
            continue;
        }
        gx0 = gx0.min(x);
        gx1 = gx1.max(x);
        gz0 = gz0.min(z);
        gz1 = gz1.max(z);
        placed_cols.push((x, z, is_outer));
    }

    // 3. Optional Stale-Column Pre-Cleanup (`clear_stale_columns=true`):
    //    Removes leftover column-block residues from earlier iterations inside the column band!
    let col_id = world.palette.get_or_insert(col_block);
    let col_base_name = world.palette.vis(col_id).base_name.clone();
    let mut stale_cleared = 0usize;
    if clear_stale {
        let pad = if radius_mode == 0 { 1 } else { 2 };
        for y in (y_floor + 1)..=(y_floor + col_height + 2) {
            for z in (gz0 - pad)..=(gz1 + pad) {
                for x in (gx0 - pad)..=(gx1 + pad) {
                    let cur = world.get_id(x, y, z);
                    if cur != 0 && world.palette.vis(cur).base_name == col_base_name {
                        world.set_id(x, y, z, 0);
                        stale_cleared += 1;
                    }
                }
            }
        }
    }

    // 4. Place Grounded Columns (`柱础` + `柱身` + `生起` corner rise)
    let base_id = world.palette.get_or_insert(base_block);
    let base_slab_id = world
        .palette
        .get_or_insert(&format!("{}[type=bottom]", base_slab_block));
    let beam_id = world.palette.get_or_insert(beam_block);
    let accent_id = world.palette.get_or_insert(lintel_accent);

    for &(px, pz, is_outer) in &placed_cols {
        let is_corner = is_outer && (px == x_min || px == x_max) && (pz == z_min || pz == z_max);
        let rise = if add_shengqi && is_corner { 1 } else { 0 };
        let y_base = y_floor + 1;
        let y_top = y_floor + col_height + rise;

        // Carved `覆盆柱础` stone column base
        if radius_mode == 0 {
            world.set_id(px, y_base, pz, base_id);
        } else {
            for dx in -1i32..=1i32 {
                for dz in -1i32..=1i32 {
                    let id = if dx.abs() == 1 && dz.abs() == 1 {
                        base_slab_id
                    } else {
                        base_id
                    };
                    world.set_id(px + dx, y_base, pz + dz, id);
                }
            }
        }

        // Column shaft
        for y in (y_base + 1)..=y_top {
            if radius_mode == 0 {
                world.set_id(px, y, pz, col_id);
            } else {
                for dx in -1i32..=1i32 {
                    for dz in -1i32..=1i32 {
                        let md = dx.abs() + dz.abs();
                        if (radius_mode == 1 && md <= 1) || (radius_mode == 2 && md <= 2) {
                            world.set_id(px + dx, y, pz + dz, col_id);
                        }
                    }
                }
            }
        }
    }

    // 5. Continuous `阑额 / 额枋` & interior `大梁 / 顺梁` timber frame tying EVERY column cleanly together!
    let mut lintel_voxels = 0usize;
    if add_lintels {
        // Place timber beams cleanly ATOP the column capitals (`y_floor + col_height + 1`) + painted fascia below!
        let y_beam_top = y_floor + col_height + 1;
        let y_beam_sub = y_floor + col_height;
        // Outer perimeter `阑额 / 额枋`
        for &z in &[z_min, z_max] {
            for x in x_min..=x_max {
                world.set_id(x, y_beam_top, z, beam_id);
                if world.get_id(x, y_beam_sub, z) == 0 {
                    world.set_id(x, y_beam_sub, z, accent_id);
                }
                lintel_voxels += 2;
            }
        }
        for &x in &[x_min, x_max] {
            for z in z_min..=z_max {
                world.set_id(x, y_beam_top, z, beam_id);
                if world.get_id(x, y_beam_sub, z) == 0 {
                    world.set_id(x, y_beam_sub, z, accent_id);
                }
                lintel_voxels += 2;
            }
        }
        // Interior cross-beams (`内槽大梁 / 顺梁`) connecting interior `金柱` across X and Z axes!
        if !perimeter_only {
            for &x in &x_axes {
                if x == x_min || x == x_max {
                    continue;
                }
                let has_col_on_x = placed_cols
                    .iter()
                    .any(|&(px, pz, _)| px == x && pz > z_min && pz < z_max);
                if has_col_on_x {
                    for z in z_min..=z_max {
                        world.set_id(x, y_beam_top, z, beam_id);
                        lintel_voxels += 1;
                    }
                }
            }
            for &z in &z_axes {
                if z == z_min || z == z_max {
                    continue;
                }
                let has_col_on_z = placed_cols
                    .iter()
                    .any(|&(px, pz, _)| pz == z && px > x_min && px < x_max);
                if has_col_on_z {
                    for x in x_min..=x_max {
                        world.set_id(x, y_beam_top, z, beam_id);
                        lintel_voxels += 1;
                    }
                }
            }
        }
    }

    let bays_x_count = x_axes.len().saturating_sub(1);
    let bays_z_count = z_axes.len().saturating_sub(1);
    let center_x = (x_min + x_max) / 2;
    let center_axis_clear = !placed_cols
        .iter()
        .any(|&(x, z, _)| (x - center_x).abs() <= 1 && (z == z_min || z == z_max));

    json!({
        "ok": true,
        "kind": "chinese_column_grid",
        "era_profile": era.name,
        "x_axes": x_axes,
        "z_axes": z_axes,
        "bays_x": bays_x_count,
        "bays_z": bays_z_count,
        "odd_bay_verified": bays_x_count % 2 == 1,
        "center_axis_clear": center_axis_clear,
        "columns_placed": placed_cols.len(),
        "deduplicated_collisions": deduplicated,
        "stale_blocks_cleared": stale_cleared,
        "lintel_voxels": lintel_voxels,
        "dougong_recommended_height": ((col_height as f32) * era.dougong_col_ratio).round() as i32
    })
}

// ============================================================================
// Specialized Chinese Architecture Tectonic Auditor (`mode = "audit_chinese"`)
// ============================================================================

#[inline]
fn lab_delta_e(world: &World, id_a: u16, id_b: u16) -> f32 {
    let ra = world.palette.vis(id_a).rgb;
    let rb = world.palette.vis(id_b).rgb;
    let la = crate::color_gradient::rgb_to_lab([
        ra[0] as f32 / 255.0,
        ra[1] as f32 / 255.0,
        ra[2] as f32 / 255.0,
    ]);
    let lb = crate::color_gradient::rgb_to_lab([
        rb[0] as f32 / 255.0,
        rb[1] as f32 / 255.0,
        rb[2] as f32 / 255.0,
    ]);
    let dl = la[0] - lb[0];
    let da = la[1] - lb[1];
    let db = la[2] - lb[2];
    (dl * dl + da * da + db * db).sqrt()
}

#[inline]
fn is_timber_or_column_mat(world: &World, id: u16) -> bool {
    if id == 0 {
        return false;
    }
    let bn = world.palette.vis(id).base_name.as_str();
    bn.ends_with("_log")
        || bn.ends_with("_wood")
        || bn.ends_with("_stem")
        || bn.ends_with("_pillar")
        || bn == "red_terracotta"
        || bn == "mangrove_planks"
        || bn == "dark_oak_planks"
        || bn == "spruce_planks"
        || bn == "crimson_planks"
}

#[inline]
fn is_timber_rafter_mat(world: &World, id: u16) -> bool {
    if id == 0 {
        return false;
    }
    let vis = world.palette.vis(id);
    let bn = vis.base_name.as_str();
    bn.ends_with("_log")
        || bn.ends_with("_wood")
        || bn.ends_with("_planks")
        || bn.ends_with("_slab")
        || bn.ends_with("_stairs")
        || bn.ends_with("_trapdoor")
        || bn.ends_with("_fence")
        || bn.ends_with("_fence_gate")
        || bn.contains("campfire")
        || bn.contains("quartz")
}

/// Comprehensive Chinese Classical Architecture Tectonic Auditor (`ouranix_inspect_region(mode="audit_chinese")`).
///
/// Audits all 4 critical Chinese-architecture craft pillars + airtightness in 1 call:
/// 1. `ROOF_COLOR_NOISE_ZEBRA`: Catches flat-level high-contrast dark/light color mixing inside the
///    main roof field (excluding valid `剪边` eave borders & ridges) pretending to be 3D light/shadow.
/// 2. `MISSING_WANGBAN_SHEATHING` & `MISSING_EAVE_RAFTERS`: Verifies continuous opaque `望板`
///    backing under roof tiles AND rhythmic `檐椽/飞椽` timber carpentry along eave undersides.
/// 3. `UNNATURAL_FEIYAN_CURVE`: Measures roof concavity (`举折反宇`), rise-to-span ratio (`举高比`
///    mapped across Tang/Song/Yuan/Ming-Qing/Jiangnan dynasties), eave smoothness (kinks), and
///    horizontal `冲出` flare consistency.
/// 4. `MESSY_COLUMN_GRID`: Clusters vertical column shafts to catch crowded duplicate columns
///    (`dist <= 4`), off-axis uncleaned stray pillars, and unsupported/floating stub columns!
pub fn run_chinese_audit(world: &World, args: &Value) -> Result<Value, String> {
    let q = crate::text_vision::resolve_query_bounds(world, args)?;
    let [qx0, qy0, qz0, qx1, qy1, qz1] = q;

    // 1. Tight architectural bounds + top heightmap
    let mut ox0 = i32::MAX;
    let mut oy0 = i32::MAX;
    let mut oz0 = i32::MAX;
    let mut ox1 = i32::MIN;
    let mut oy1 = i32::MIN;
    let mut oz1 = i32::MIN;
    let mut top_any: HashMap<(i32, i32), (i32, u16)> = HashMap::new();

    for z in qz0..=qz1 {
        for x in qx0..=qx1 {
            let mut best_y = i32::MIN;
            let mut best_id = 0u16;
            for y in qy0..=qy1 {
                let id = world.get_id(x, y, z);
                if id == 0
                    || is_terrain_or_foliage(world, id)
                    || (is_bark_wood(world, id) && is_tree_canopy_context(world, x, y, z))
                {
                    continue;
                }
                ox0 = ox0.min(x);
                oy0 = oy0.min(y);
                oz0 = oz0.min(z);
                ox1 = ox1.max(x);
                oy1 = oy1.max(y);
                oz1 = oz1.max(z);
                if y > best_y {
                    best_y = y;
                    best_id = id;
                }
            }
            if best_y > i32::MIN {
                top_any.insert((x, z), (best_y, best_id));
            }
        }
    }

    if top_any.is_empty() {
        return Err("No architectural blocks found in bounds for audit_chinese".into());
    }

    let w = (ox1 - ox0 + 1).max(1);
    let h = (oy1 - oy0 + 1).max(1);
    let d = (oz1 - oz0 + 1).max(1);
    let roof_y_min = oy0 + ((h as f32) * 0.42).floor() as i32;

    // Identify roof columns (above roof_y_min, excluding thin freestanding 1-block decorations)
    let mut roof_cols: HashMap<(i32, i32), (i32, u16)> = HashMap::new();
    for (&(x, z), &(ty, id)) in &top_any {
        let bn_ch = world.palette.vis(id).base_name.as_str();
        if ty >= roof_y_min
            && !is_roof_top_decor_skip(world, id)
            && !bn_ch.ends_with("_trapdoor")
            && !bn_ch.ends_with("_door")
            && !bn_ch.contains("glass")
        {
            roof_cols.insert((x, z), (ty, id));
        }
    }

    // Distance inward from outer roof perimeter (up to 6 blocks) via BFS so we cleanly separate
    // outer `剪边` eave trim (ed <= 3) from interior roof tile field (ed >= 4)!
    let mut eave_dist: HashMap<(i32, i32), i32> = HashMap::new();
    let mut bfs_q: std::collections::VecDeque<(i32, i32)> = std::collections::VecDeque::new();
    for &(x, z) in roof_cols.keys() {
        let is_edge = [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .iter()
            .any(|&(dx, dz)| !roof_cols.contains_key(&(x + dx, z + dz)));
        if is_edge {
            eave_dist.insert((x, z), 0);
            bfs_q.push_back((x, z));
        }
    }
    while let Some((x, z)) = bfs_q.pop_front() {
        let cur_d = eave_dist[&(x, z)];
        if cur_d >= 6 {
            continue;
        }
        for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let nk = (x + dx, z + dz);
            if roof_cols.contains_key(&nk) && !eave_dist.contains_key(&nk) {
                eave_dist.insert(nk, cur_d + 1);
                bfs_q.push_back(nk);
            }
        }
    }

    // ---- CHECK 1: ROOF_COLOR_NOISE_ZEBRA (铺瓦深浅混贴伪造空间光影) ----
    let mut flat_pairs = 0usize;
    let mut flat_zebra_pairs = 0usize;
    let mut geom_rib_pairs = 0usize;
    let mut zebra_samples: Vec<[i32; 3]> = Vec::new();

    for (&(x, z), &(ty, id)) in &roof_cols {
        let ed = eave_dist.get(&(x, z)).copied().unwrap_or(6);
        if ed < 3 {
            continue; // Exclude legitimate outer `剪边` trim border!
        }
        // Exclude true elevated main/hip ridge crest blocks (higher_nbs == 0 AND drops off on at least 1 side!)
        let mut higher_nbs = 0;
        let mut lower_nbs = 0;
        for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
            if let Some(&(ny, _)) = roof_cols.get(&(x + dx, z + dz)) {
                if ny > ty {
                    higher_nbs += 1;
                } else if ny < ty {
                    lower_nbs += 1;
                }
            }
        }
        if higher_nbs == 0 && lower_nbs >= 1 {
            continue; // Genuine ridge crest
        }

        let sh_a = world.palette.vis(id).shape;
        for &(dx, dz) in &[(1, 0), (0, 1)] {
            let nk = (x + dx, z + dz);
            let Some(&(ny, nid)) = roof_cols.get(&nk) else {
                continue;
            };
            let ned = eave_dist.get(&nk).copied().unwrap_or(6);
            if ned < 3 {
                continue;
            }
            let sh_b = world.palette.vis(nid).shape;
            let de = lab_delta_e(world, id, nid);
            let same_elevation = ty == ny && sh_a == sh_b;
            let geom_relief = (ty - ny).abs() == 1 || (ty == ny && sh_a != sh_b);
            if same_elevation {
                flat_pairs += 1;
                if de >= 15.0 {
                    flat_zebra_pairs += 1;
                    if zebra_samples.len() < 10 {
                        zebra_samples.push([x, ty, z]);
                    }
                }
            } else if geom_relief && de < 15.0 {
                geom_rib_pairs += 1;
            }
        }
    }
    let total_field_pairs = flat_pairs + geom_rib_pairs;
    let flat_zebra_ratio = if total_field_pairs > 0 {
        flat_zebra_pairs as f32 / total_field_pairs as f32
    } else {
        0.0
    };

    // ---- CHECK 2: MISSING_WANGBAN_SHEATHING & MISSING_EAVE_RAFTERS (望板与椽子严谨性) ----
    let mut field_cells = 0usize;
    let mut wangban_backed = 0usize;
    let mut missing_wangban_samples: Vec<[i32; 3]> = Vec::new();

    let mut eave_cells = 0usize;
    let mut eave_rafter_hits = 0usize;
    let mut eave_rafter_gaps = 0usize;
    let mut missing_rafter_samples: Vec<[i32; 3]> = Vec::new();

    for (&(x, z), &(ty, _id)) in &roof_cols {
        let ed = eave_dist.get(&(x, z)).copied().unwrap_or(6);
        if ed >= 2 {
            field_cells += 1;
            let below1 = world.get_id(x, ty - 1, z);
            if is_opaque_cube(world, below1) {
                wangban_backed += 1;
            } else if missing_wangban_samples.len() < 8 {
                missing_wangban_samples.push([x, ty - 1, z]);
            }
        }
        if (1..=4).contains(&ed) {
            eave_cells += 1;
            // Check beneath sheathing (ty-2 or ty-3) for timber rafter/beam articulation!
            let b1 = world.get_id(x, ty - 1, z);
            let b2 = world.get_id(x, ty - 2, z);
            let b3 = world.get_id(x, ty - 3, z);
            let has_timber_below = (is_opaque_cube(world, b1) && is_timber_rafter_mat(world, b2))
                || (is_opaque_cube(world, b2) && is_timber_rafter_mat(world, b3));
            if has_timber_below {
                eave_rafter_hits += 1;
            } else if b2 == 0 && is_opaque_cube(world, b1) {
                // Deliberate air gap between spaced rafters (`椽碗空当`) directly under solid `望板`!
                eave_rafter_gaps += 1;
            } else if missing_rafter_samples.len() < 8 {
                missing_rafter_samples.push([x, ty - 2, z]);
            }
        }
    }
    let wangban_pct = if field_cells > 0 {
        (wangban_backed as f32 / field_cells as f32) * 100.0
    } else {
        100.0
    };
    let rafter_coverage_pct = if eave_cells > 0 {
        (eave_rafter_hits as f32 / eave_cells as f32) * 100.0
    } else {
        100.0
    };
    let rafter_rhythm_ok =
        rafter_coverage_pct >= 22.0 && (eave_rafter_gaps > 0 || rafter_coverage_pct >= 38.0);

    // ---- CHECK 3: UNNATURAL_FEIYAN_CURVE (举折曲率、举高比与翼角顺滑度) ----
    let mut rx0 = i32::MAX;
    let mut rx1 = i32::MIN;
    let mut rz0 = i32::MAX;
    let mut rz1 = i32::MIN;
    let mut ry_min = i32::MAX;
    let mut ry_max = i32::MIN;
    for (&(x, z), &(ty, _)) in &roof_cols {
        rx0 = rx0.min(x);
        rx1 = rx1.max(x);
        rz0 = rz0.min(z);
        rz1 = rz1.max(z);
        ry_min = ry_min.min(ty);
        ry_max = ry_max.max(ty);
    }
    let roof_w = (rx1 - rx0 + 1).max(1);
    let roof_d = (rz1 - rz0 + 1).max(1);
    let roof_span = roof_w.min(roof_d).max(1) as f32;
    let roof_rise = (ry_max - ry_min).max(1) as f32;
    let rise_to_span = roof_rise / roof_span;

    // Sample midpoint concavity along central cross-section perpendicular to longer roof axis
    let rcx = (rx0 + rx1) / 2;
    let rcz = (rz0 + rz1) / 2;
    let mut sec_pts: Vec<(f32, f32)> = Vec::new();
    if roof_w >= roof_d {
        for z in rcz..=rz1 {
            if let Some(&(ty, _)) = roof_cols.get(&(rcx, z)) {
                sec_pts.push(((rz1 - z) as f32 / (rz1 - rcz).max(1) as f32, ty as f32));
            }
        }
    } else {
        for x in rcx..=rx1 {
            if let Some(&(ty, _)) = roof_cols.get(&(x, rcz)) {
                sec_pts.push(((rx1 - x) as f32 / (rx1 - rcx).max(1) as f32, ty as f32));
            }
        }
    }
    let mut concavity = 0.05f32;
    if sec_pts.len() >= 6 {
        let y_e = sec_pts
            .iter()
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|p| p.1)
            .unwrap_or(ry_min as f32);
        let y_r = sec_pts
            .iter()
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|p| p.1)
            .unwrap_or(ry_max as f32);
        let span_y = (y_r - y_e).max(1.0);
        if let Some(mid) = sec_pts
            .iter()
            .min_by(|a, b| (a.0 - 0.5).abs().total_cmp(&(b.0 - 0.5).abs()))
        {
            let h_mid_norm = (mid.1 - y_e) / span_y;
            concavity = 0.5 - h_mid_norm; // > 0 means authentic concave `举折反宇`!
        }
    }

    // Measure outer eave smoothness (max 2nd-difference kink along south/north perimeter edge!)
    let mut eave_ys: Vec<(i32, i32)> = roof_cols
        .iter()
        .filter(|(k, _)| {
            eave_dist.get(*k).copied().unwrap_or(9) == 0 && (k.1 == rz1 || k.1 == rz1 - 1)
        })
        .map(|(&(x, _), &(ty, _))| (x, ty))
        .collect();
    eave_ys.sort_unstable_by_key(|p| p.0);
    eave_ys.dedup_by_key(|p| p.0);
    let mut max_eave_kink = 0i32;
    let mut kink_coord: Option<[i32; 3]> = None;
    for win in eave_ys.windows(3) {
        if win[1].0 - win[0].0 == 1 && win[2].0 - win[1].0 == 1 {
            let d2 = (win[2].1 - 2 * win[1].1 + win[0].1).abs();
            if d2 > max_eave_kink {
                max_eave_kink = d2;
                kink_coord = Some([win[1].0, win[1].1, rz1]);
            }
        }
    }

    let closest_dynasty = if rise_to_span < 0.255 {
        "tang_liao (唐辽低平舒展 0.22~0.255)"
    } else if rise_to_span <= 0.325 {
        "song_jin / jiangnan (宋金《营造法式》/江南 0.255~0.325)"
    } else if rise_to_span <= 0.43 {
        "ming_qing_official / shanxi (明清《工程做法》/晋陕重楼 0.33~0.43)"
    } else {
        "steep_tower_or_exaggerated (>0.43 偏陡)"
    };

    // ---- CHECK 4: MESSY_COLUMN_GRID (柱网混乱、重叠挤柱与未删干净残柱检测) ----
    let (col_y_lo, col_y_hi) =
        if let Some(arr) = args.get("column_y_range").and_then(|v| v.as_array()) {
            if arr.len() >= 2 {
                (
                    arr[0].as_i64().unwrap_or((oy0 + 2) as i64) as i32,
                    arr[1].as_i64().unwrap_or((oy0 + 10) as i64) as i32,
                )
            } else {
                (
                    oy0 + ((h as f32) * 0.14).floor() as i32,
                    oy0 + ((h as f32) * 0.38).ceil() as i32,
                )
            }
        } else {
            (
                oy0 + ((h as f32) * 0.14).floor().max(2.0) as i32,
                (oy0 + ((h as f32) * 0.38).ceil().max(7.0) as i32).min(oy1 - 2),
            )
        };
    let band_h = (col_y_hi - col_y_lo + 1).max(3);

    // Find vertical timber/column cells occupying >= 70% of the story column band
    let mut col_cells: HashSet<(i32, i32)> = HashSet::new();
    for z in oz0..=oz1 {
        for x in ox0..=ox1 {
            let mut hits = 0i32;
            for y in col_y_lo..=col_y_hi {
                if is_timber_or_column_mat(world, world.get_id(x, y, z)) {
                    hits += 1;
                }
            }
            if hits * 10 >= band_h * 7 {
                col_cells.insert((x, z));
            }
        }
    }

    // Connected components of column cells -> keep compact pillar shafts (area <= 16, bounding box <= 4x4)
    // so long solid timber walls are NOT misclassified as columns!
    let mut visited_c: HashSet<(i32, i32)> = HashSet::new();
    struct DetectedCol {
        cx: i32,
        cz: i32,
        y_bot: i32,
        floating_base: bool,
        unsupported_top: bool,
    }
    let mut detected_cols: Vec<DetectedCol> = Vec::new();
    for &(sx, sz) in &col_cells {
        if !visited_c.insert((sx, sz)) {
            continue;
        }
        let mut comp = vec![(sx, sz)];
        let mut q_c = std::collections::VecDeque::new();
        q_c.push_back((sx, sz));
        let (mut cx0, mut cx1, mut cz0, mut cz1) = (sx, sx, sz, sz);
        while let Some((px, pz)) = q_c.pop_front() {
            for dx in -1..=1 {
                for dz in -1..=1 {
                    if dx == 0 && dz == 0 {
                        continue;
                    }
                    let nk = (px + dx, pz + dz);
                    if col_cells.contains(&nk) && visited_c.insert(nk) {
                        cx0 = cx0.min(nk.0);
                        cx1 = cx1.max(nk.0);
                        cz0 = cz0.min(nk.1);
                        cz1 = cz1.max(nk.1);
                        comp.push(nk);
                        q_c.push_back(nk);
                    }
                }
            }
        }
        let cw = cx1 - cx0 + 1;
        let cd = cz1 - cz0 + 1;
        if comp.len() <= 16 && cw <= 4 && cd <= 4 {
            let ccx = (cx0 + cx1) / 2;
            let ccz = (cz0 + cz1) / 2;
            // Trace full vertical extent of this pillar shaft
            let mut yb = col_y_lo;
            while yb > oy0
                && world.get_id(ccx, yb - 1, ccz) != 0
                && is_timber_or_column_mat(world, world.get_id(ccx, yb - 1, ccz))
            {
                yb -= 1;
            }
            let mut yt = col_y_hi;
            while yt < oy1
                && world.get_id(ccx, yt + 1, ccz) != 0
                && is_timber_or_column_mat(world, world.get_id(ccx, yt + 1, ccz))
            {
                yt += 1;
            }
            let floating_base = yb > oy0 && world.get_id(ccx, yb - 1, ccz) == 0;
            let mut top_supported = false;
            for dx in -1..=1 {
                for dz in -1..=1 {
                    if world.get_id(ccx + dx, yt + 1, ccz + dz) != 0 {
                        top_supported = true;
                    }
                }
            }
            // Also supported if `yt` itself joins into a horizontal tie-beam/lintel extending laterally past the shaft!
            if !top_supported {
                for &(dx, dz) in &[(2, 0), (-2, 0), (0, 2), (0, -2)] {
                    if world.get_id(ccx + dx, yt, ccz + dz) != 0
                        || world.get_id(ccx + dx, yt - 1, ccz + dz) != 0
                    {
                        top_supported = true;
                        break;
                    }
                }
            }
            detected_cols.push(DetectedCol {
                cx: ccx,
                cz: ccz,
                y_bot: yb,
                floating_base,
                unsupported_top: !top_supported,
            });
        }
    }

    // Cluster dominant X and Z grid axes (axes shared by >= 2 columns within ±1 block)
    let cluster_axes = |vals: &[i32]| -> Vec<i32> {
        let mut sorted = vals.to_vec();
        sorted.sort_unstable();
        let mut axes = Vec::new();
        let mut i = 0;
        while i < sorted.len() {
            let mut j = i + 1;
            let mut sum = sorted[i];
            while j < sorted.len() && (sorted[j] - sorted[i]).abs() <= 1 {
                sum += sorted[j];
                j += 1;
            }
            let cnt = j - i;
            if cnt >= 2 {
                axes.push((sum as f32 / cnt as f32).round() as i32);
            }
            i = j;
        }
        axes
    };
    let all_cx: Vec<i32> = detected_cols.iter().map(|c| c.cx).collect();
    let all_cz: Vec<i32> = detected_cols.iter().map(|c| c.cz).collect();
    let dom_x_axes = cluster_axes(&all_cx);
    let dom_z_axes = cluster_axes(&all_cz);

    let mut crowded_pairs: Vec<Value> = Vec::new();
    for i in 0..detected_cols.len() {
        for j in (i + 1)..detected_cols.len() {
            let a = &detected_cols[i];
            let b = &detected_cols[j];
            let dist = (((a.cx - b.cx).pow(2) + (a.cz - b.cz).pow(2)) as f32).sqrt();
            if dist <= 4.2 {
                crowded_pairs.push(json!({
                    "col_a": [a.cx, a.y_bot, a.cz],
                    "col_b": [b.cx, b.y_bot, b.cz],
                    "distance": (dist * 10.0).round() / 10.0
                }));
            }
        }
    }

    let mut off_axis_strays: Vec<[i32; 3]> = Vec::new();
    let mut orphan_stubs: Vec<[i32; 3]> = Vec::new();
    for c in &detected_cols {
        if c.floating_base || c.unsupported_top {
            orphan_stubs.push([c.cx, c.y_bot, c.cz]);
        }
        if dom_x_axes.len() >= 2 && dom_z_axes.len() >= 2 {
            let on_x = dom_x_axes.iter().any(|&ax| (c.cx - ax).abs() <= 1);
            let on_z = dom_z_axes.iter().any(|&az| (c.cz - az).abs() <= 1);
            if !on_x && !on_z {
                off_axis_strays.push([c.cx, c.y_bot, c.cz]);
            }
        }
    }

    // ---- CHECK 5: Embed Airtightness (`audit_enclosure`) Summary ----
    let enc_opt =
        run_enclosure_audit(world, &json!({ "bounds": [ox0, oy0, oz0, ox1, oy1, oz1] })).ok();
    let enc_leaks = enc_opt
        .as_ref()
        .and_then(|e| e["total_leaks"].as_u64())
        .unwrap_or(0);

    // ---- Score (0..100) & Actionable Chinese Tectonic Fixes ----
    let mut score = 100i32;
    let mut fixes: Vec<Value> = Vec::new();

    if total_field_pairs >= 20 && flat_zebra_pairs >= 16 && flat_zebra_ratio > 0.16 {
        let pen = (12 + (flat_zebra_ratio * 30.0) as i32).min(28);
        score -= pen;
        fixes.push(json!({
            "severity": "error",
            "code": "ROOF_COLOR_NOISE_ZEBRA",
            "flat_zebra_ratio_pct": (flat_zebra_ratio * 1000.0).round() / 10.0,
            "detail": format!("{:.1}% of same-height roof-field tiles mix high-contrast dark/light blocks (ΔE>=15) to fake lighting! Use ONE unified tile material + physical 3D geometric `筒瓦/板瓦` height relief (`tile_mode='geometric_rib'`), keeping color contrast strictly on structural `剪边`/ridges.", flat_zebra_ratio * 100.0),
            "sample_coords": zebra_samples,
            "suggested_tool": "ouranix_build_structure(kind='east_asian_roof', tile_mode='geometric_rib', rib_relief=0.45)"
        }));
    }

    // v1.1.1 Scale-Aware Carpentry Check: `roof_span` is measured eave-tip-to-eave-tip (including ~4-6 blocks of corner wing flare!),
    // so core small pavilions/minju (`rx <= 8`, tip-to-tip `<= 21`) are praised for thin sleek eaves rather than bullied into heavy rafters!
    let scale_tier = if roof_span <= 21.0 {
        "small_thin_eave"
    } else if roof_span <= 34.0 {
        "medium_single_rafter"
    } else {
        "large_five_layer"
    };
    let wangban_min_pct = if scale_tier == "small_thin_eave" {
        60.0
    } else {
        92.0
    };

    if field_cells >= 20 && wangban_pct < wangban_min_pct {
        score -= (14 + ((wangban_min_pct - wangban_pct) * 0.4) as i32).min(26);
        fixes.push(json!({
            "severity": "error",
            "code": "MISSING_WANGBAN_SHEATHING",
            "wangban_coverage_pct": (wangban_pct * 10.0).round() / 10.0,
            "detail": format!("Only {:.1}% of roof tiles have continuous opaque `望板` sheathing directly underneath (min {:.0}% for `{}`) — seal interior roof underside to prevent leaks/see-through without thickening outer eave tips.", wangban_pct, wangban_min_pct, scale_tier),
            "sample_coords": missing_wangban_samples,
            "suggested_tool": "ouranix_resolve_world(auto_seal_roof=true)"
        }));
    }

    if scale_tier != "small_thin_eave" && eave_cells >= 16 && !rafter_rhythm_ok {
        score -= 14;
        fixes.push(json!({
            "severity": "warn",
            "code": "MISSING_EAVE_RAFTERS",
            "rafter_coverage_pct": (rafter_coverage_pct * 10.0).round() / 10.0,
            "detail": format!("Eave underside lacks rhythmic timber `檐椽` rafter articulation beneath `望板` ({:.1}% timber articulation, {} rafter gaps) for `{}` scale — consider single rafters for medium halls or double rafters for monumental halls.", rafter_coverage_pct, eave_rafter_gaps, scale_tier),
            "sample_coords": missing_rafter_samples,
            "suggested_tool": if scale_tier == "large_five_layer" {
                "ouranix_build_structure(kind='east_asian_roof', rafter_structure=true, double_rafter=true)"
            } else {
                "ouranix_build_structure(kind='east_asian_roof', rafter_structure=true, double_rafter=false)"
            }
        }));
    }

    let curve_unnatural = (sec_pts.len() >= 6 && concavity < 0.015)
        || max_eave_kink >= 3
        || rise_to_span < 0.16
        || rise_to_span > 0.62;
    if curve_unnatural {
        score -= 14;
        fixes.push(json!({
            "severity": "warn",
            "code": "UNNATURAL_FEIYAN_CURVE",
            "rise_to_span_ratio": (rise_to_span * 1000.0).round() / 1000.0,
            "concavity_ratio": (concavity * 1000.0).round() / 1000.0,
            "max_eave_kink": max_eave_kink,
            "closest_dynasty": closest_dynasty,
            "detail": format!("Roof curve deviates from authentic Chinese concave `举折/举架` smoothness (concavity={:.3}, max_eave_kink={}, H/span={:.3}) — use `era_profile` (`tang_liao`|`song_jin`|`yuan`|`ming_qing_official`|`jiangnan_southern`|`vernacular_shanxi`) with C² purlin spline!", concavity, max_eave_kink, rise_to_span),
            "sample_coord": kink_coord,
            "suggested_tool": "ouranix_build_structure(kind='east_asian_roof', era_profile='song_jin'|'ming_qing_official'|'tang_liao'|'jiangnan_southern')"
        }));
    }

    let messy_col_issues = crowded_pairs.len() + off_axis_strays.len() + orphan_stubs.len();
    if messy_col_issues > 0 {
        score -= (8 + messy_col_issues as i32 * 4).min(26);
        fixes.push(json!({
            "severity": "error",
            "code": "MESSY_COLUMN_GRID",
            "crowded_duplicate_pairs": crowded_pairs.len(),
            "off_axis_strays": off_axis_strays.len(),
            "orphan_or_floating_stubs": orphan_stubs.len(),
            "detail": format!("Detected {} column-grid defect(s): {} crowded/double columns (dist<=4.2), {} off-axis stray columns, {} floating/unsupported stub columns — clean stale columns before re-placing canonical odd-bay axes!", messy_col_issues, crowded_pairs.len(), off_axis_strays.len(), orphan_stubs.len()),
            "samples": {
                "crowded_pairs": crowded_pairs.iter().take(6).collect::<Vec<_>>(),
                "off_axis_strays": off_axis_strays.iter().take(6).collect::<Vec<_>>(),
                "orphan_stubs": orphan_stubs.iter().take(6).collect::<Vec<_>>()
            },
            "suggested_tool": "ouranix_build_structure(kind='chinese_column_grid', clear_stale_columns=true)"
        }));
    }

    let enc_crit = enc_opt
        .as_ref()
        .and_then(|e| e["critical_leaks"].as_u64())
        .unwrap_or(enc_leaks);
    if enc_crit > 0 {
        score -= (6 + (enc_crit as i32) / 10).min(18);
        if let Some(efixes) = enc_opt.as_ref().and_then(|e| e["fixes"].as_array()) {
            for ef in efixes {
                fixes.push(ef.clone());
            }
        }
    }

    score = score.clamp(0, 100);
    let grade = match score {
        92..=100 => "S",
        80..=91 => "A",
        65..=79 => "B",
        50..=64 => "C",
        _ => "D",
    };

    Ok(json!({
        "mode": "audit_chinese",
        "bounds": [ox0, oy0, oz0, ox1, oy1, oz1],
        "dimensions": [w, h, d],
        "chinese_score": score,
        "chinese_grade": grade,
        "passed": score >= 85 && fixes.iter().all(|f| f["severity"] != "error"),
        "roof_tiling": {
            "flat_pairs_checked": flat_pairs,
            "flat_zebra_pairs": flat_zebra_pairs,
            "flat_zebra_ratio_pct": (flat_zebra_ratio * 1000.0).round() / 10.0,
            "geometric_rib_pairs": geom_rib_pairs
        },
        "roof_carpentry": {
            "scale_tier": scale_tier,
            "roof_span": roof_span,
            "wangban_coverage_pct": (wangban_pct * 10.0).round() / 10.0,
            "eave_rafter_coverage_pct": (rafter_coverage_pct * 10.0).round() / 10.0,
            "eave_rafter_shadow_gaps": eave_rafter_gaps,
            "rafter_rhythm_ok": if scale_tier == "small_thin_eave" { true } else { rafter_rhythm_ok }
        },
        "feiyan_curve": {
            "rise_to_span_ratio": (rise_to_span * 1000.0).round() / 1000.0,
            "closest_dynasty_proportion": closest_dynasty,
            "concavity_ratio": (concavity * 1000.0).round() / 1000.0,
            "max_eave_kink": max_eave_kink,
            "curve_natural": !curve_unnatural
        },
        "column_grid": {
            "column_band_y": [col_y_lo, col_y_hi],
            "columns_detected": detected_cols.len(),
            "dominant_x_axes": dom_x_axes,
            "dominant_z_axes": dom_z_axes,
            "crowded_duplicate_pairs": crowded_pairs.len(),
            "off_axis_strays": off_axis_strays.len(),
            "orphan_or_floating_stubs": orphan_stubs.len(),
            "clean": messy_col_issues == 0
        },
        "enclosure_summary": enc_opt.as_ref().map(|e| json!({
            "enclosure_score": e["enclosure_score"],
            "enclosure_grade": e["enclosure_grade"],
            "critical_leaks": e["critical_leaks"],
            "total_leaks": e["total_leaks"]
        })),
        "enclosure_audit": enc_opt,
        "fixes": fixes
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_world() -> World {
        let assets = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        w.reset("test_enclosure".into(), 0, 255);
        w
    }

    #[test]
    fn test_v1010_enclosure_audit_catches_roof_pinhole_and_auto_seal_fixes_it() {
        let mut w = test_world();
        let stone = w.palette.get_or_insert("stone_bricks");
        let stair = w
            .palette
            .get_or_insert("deepslate_tile_stairs[facing=north,half=bottom]");
        // Build a 13x10x13 enclosed stone hall with a steep unbacked single-layer stair roof!
        for x in -6i32..=6i32 {
            for z in -6i32..=6i32 {
                w.set_id(x, 10, z, stone);
                if x.abs() == 6 || z.abs() == 6 {
                    for y in 11..=16 {
                        w.set_id(x, y, z, stone);
                    }
                }
            }
        }
        // Steep unbacked roof (stairs only, no sheathing underneath -> guaranteed pinholes!)
        for x in -6i32..=6i32 {
            for z in -6i32..=6i32 {
                let d = x.abs().max(z.abs());
                let ry = 17 + (6 - d) * 2; // steep 2:1 slope!
                w.set_id(x, ry, z, stair);
            }
        }

        let rep_before =
            run_enclosure_audit(&w, &json!({ "bounds": [-7, 10, -7, 7, 32, 7] })).unwrap();
        assert!(
            rep_before["roof_pinhole_leaks"].as_u64().unwrap() > 0,
            "Expected unbacked steep stair roof to trigger ROOF_PINHOLE_LEAK, got: {}",
            rep_before
        );
        assert!(!rep_before["passed"].as_bool().unwrap());

        // Now run v1.0.10 auto_seal_roof -> should seal every pinhole!
        let (r_sealed, _s_sealed, _) = seal_world_enclosure(
            &mut w,
            Some([-7, 10, -7, 7, 32, 7]),
            true,
            true,
            "dark_oak_planks",
        );
        assert!(
            r_sealed > 20,
            "Expected auto_seal_roof to place sheathing, placed {}",
            r_sealed
        );

        let rep_after =
            run_enclosure_audit(&w, &json!({ "bounds": [-7, 10, -7, 7, 32, 7] })).unwrap();
        assert_eq!(
            rep_after["roof_pinhole_leaks"].as_u64().unwrap(),
            0,
            "Expected 0 roof pinholes after auto_seal_roof, got: {}",
            rep_after
        );
    }

    #[test]
    fn test_v1010_watertight_cruciform_east_asian_roof_has_zero_leaks() {
        let mut w = test_world();
        let wall = w.palette.get_or_insert("red_terracotta");
        // Enclosed hall walls (Y=10..24)
        for x in -12..=12 {
            for z in -12..=12 {
                w.set_id(x, 10, z, wall);
                if x.abs() == 12 || z.abs() == 12 {
                    for y in 11..=23 {
                        w.set_id(x, y, z, wall);
                    }
                }
            }
        }
        // Build native v1.0.10 watertight cruciform Xieshan roof + 5-layer timber carpentry + 3D geometric tile ribs!
        let res = build_east_asian_roof(
            &mut w,
            &json!({
                "cx": 0, "y": 24, "cz": 0,
                "rx": 16, "rz": 16, "height": 14,
                "era_profile": "song_jin",
                "roof_style": "cruciform_xieshan",
                "palette_preset": "song_grey_green_trim",
                "tile_mode": "geometric_rib",
                "rafter_structure": true,
                "double_rafter": true,
                "watertight": true,
                "trapdoor_wadang": true,
                "coffered_ceiling": true
            }),
        );
        assert_eq!(res["ok"].as_bool(), Some(true));
        assert!(res["wangban_sheathing_voxels"].as_u64().unwrap() > 400);
        assert!(res["rafter_voxels"].as_u64().unwrap() > 100);
        assert!(res["fly_rafter_voxels"].as_u64().unwrap() > 40);
        assert!(res["purlin_voxels"].as_u64().unwrap() > 50);
        assert!(res["corner_beam_voxels"].as_u64().unwrap() > 10);
        assert!(res["ceiling_voxels"].as_u64().unwrap() > 200);

        let audit =
            run_enclosure_audit(&w, &json!({ "bounds": [-24, 10, -24, 24, 50, 24] })).unwrap();
        assert_eq!(
            audit["roof_pinhole_leaks"].as_u64().unwrap(),
            0,
            "Watertight east_asian_roof must produce 0 roof pinholes! Got: {}",
            audit
        );
    }

    #[test]
    fn test_v1010_chinese_specialization_dynasties_column_grid_and_audit() {
        // 1) Cross-dynasty purlin spline & rise ratios generalize authentically across eras!
        let tang = ChineseEraProfile::from_name("tang_liao");
        let song = ChineseEraProfile::from_name("song_jin");
        let qing = ChineseEraProfile::from_name("ming_qing_official");
        let jiangnan = ChineseEraProfile::from_name("jiangnan_southern");
        assert!(
            tang.height_to_span < song.height_to_span && song.height_to_span < qing.height_to_span
        );
        assert!(
            jiangnan.wing_lift_frac > song.wing_lift_frac
                && song.wing_lift_frac > tang.wing_lift_frac
        );
        // Song 《营造法式》 spline must be strictly concave at midpoint (`h(0.5) < 0.44`)
        let mid_song = eval_purlin_spline(&song.purlin_pts, 0.5);
        assert!(
            mid_song < 0.44 && mid_song > 0.30,
            "Song Juzhe midpoint should be authentically concave, got {}",
            mid_song
        );

        // 2) Build a complete clean Song hall using canonical `chinese_column_grid` + `east_asian_roof`!
        let mut w = test_world();
        let floor = w.palette.get_or_insert("stone_bricks");
        for x in -22..=22 {
            for z in -16..=16 {
                w.set_id(x, 10, z, floor);
            }
        }
        // Plant an intentional stale leftover column off-axis at (5, 11..20, 4) -> `clear_stale_columns=true` MUST erase it!
        let stale_col = w.palette.get_or_insert("stripped_mangrove_wood");
        for y in 11..=20 {
            w.set_id(5, y, 4, stale_col);
        }

        let col_rep = build_chinese_column_grid(
            &mut w,
            &json!({
                "cx": 0, "cz": 0, "y_floor": 10, "col_height": 10,
                "era_profile": "song_jin",
                "bays_x": 5, "mingjian_w": 8, "cijian_w": 6, "shaojian_w": 6,
                "bays_z": 3, "bay_depth": 6,
                "radius_mode": 1, "clear_stale_columns": true
            }),
        );
        assert_eq!(col_rep["odd_bay_verified"].as_bool(), Some(true));
        assert_eq!(col_rep["center_axis_clear"].as_bool(), Some(true));
        assert!(
            col_rep["stale_blocks_cleared"].as_u64().unwrap() >= 10,
            "Stale column must be wiped!"
        );
        assert_eq!(
            w.get_id(5, 15, 4),
            0,
            "Stale off-axis column residue should be completely deleted!"
        );

        let roof_rep = build_east_asian_roof(
            &mut w,
            &json!({
                "cx": 0, "y": 22, "cz": 0,
                "rx": 22, "rz": 14,
                "era_profile": "song_jin",
                "roof_style": "xieshan",
                "palette_preset": "song_grey_green_trim",
                "tile_mode": "geometric_rib",
                "rafter_structure": true,
                "double_rafter": true,
                "coffered_ceiling": false
            }),
        );
        assert_eq!(roof_rep["ok"].as_bool(), Some(true));

        let ch_audit =
            run_chinese_audit(&w, &json!({ "bounds": [-28, 10, -22, 28, 46, 22] })).unwrap();
        assert!(
            ch_audit["roof_tiling"]["flat_zebra_ratio_pct"]
                .as_f64()
                .unwrap()
                < 2.0,
            "Unified 3D geometric tile ribs must have <2% flat zebra color noise! Got: {}",
            ch_audit
        );
        assert!(
            ch_audit["roof_tiling"]["geometric_rib_pairs"]
                .as_u64()
                .unwrap()
                > 200,
            "Unified 3D geometric tile ribs must have rich 3D height-relief pairs! Got: {}",
            ch_audit
        );
        assert!(
            ch_audit["roof_carpentry"]["wangban_coverage_pct"]
                .as_f64()
                .unwrap()
                >= 95.0,
            "Wangban sheathing coverage must be >=95%! Got: {}",
            ch_audit
        );
        assert_eq!(
            ch_audit["roof_carpentry"]["rafter_rhythm_ok"].as_bool(),
            Some(true),
            "Rafter rhythm under eave must pass! Got: {}",
            ch_audit
        );
        assert_eq!(
            ch_audit["column_grid"]["clean"].as_bool(),
            Some(true),
            "Canonical column grid must pass clean! Got: {}",
            ch_audit
        );
        assert!(
            ch_audit["chinese_score"].as_i64().unwrap() >= 85,
            "Clean specialized Song hall should score >=85! Got: {}",
            ch_audit
        );

        // 3) Negative test: inject fake dark/light zebra roof painting AND an uncleaned crowded stray column!
        let mut w_bad = test_world();
        let bad_floor = w_bad.palette.get_or_insert("stone_bricks");
        let dark_tile = w_bad.palette.get_or_insert("black_concrete");
        let light_tile = w_bad.palette.get_or_insert("white_concrete");
        let bad_col = w_bad.palette.get_or_insert("stripped_mangrove_wood");
        for x in -14..=14 {
            for z in -10..=10 {
                w_bad.set_id(x, 10, z, bad_floor);
                // Flat zebra alternating black/white roof with NO wangban underneath!
                let id = if (x + z).rem_euclid(2) == 0 {
                    dark_tile
                } else {
                    light_tile
                };
                w_bad.set_id(x, 22, z, id);
            }
        }
        // Two awkwardly crowded columns only 2 blocks apart!
        for y in 11..=20 {
            w_bad.set_id(-6, y, -6, bad_col);
            w_bad.set_id(-4, y, -6, bad_col);
            w_bad.set_id(6, y, -6, bad_col);
            w_bad.set_id(-6, y, 6, bad_col);
            w_bad.set_id(6, y, 6, bad_col);
        }
        let bad_rep =
            run_chinese_audit(&w_bad, &json!({ "bounds": [-16, 10, -12, 16, 26, 12] })).unwrap();
        let codes: Vec<&str> = bad_rep["fixes"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|f| f["code"].as_str())
            .collect();
        assert!(
            codes.contains(&"ROOF_COLOR_NOISE_ZEBRA"),
            "Must catch flat zebra color noise! Got: {:?}",
            codes
        );
        assert!(
            codes.contains(&"MISSING_WANGBAN_SHEATHING"),
            "Must catch missing wangban! Got: {:?}",
            codes
        );
        assert!(
            codes.contains(&"MESSY_COLUMN_GRID"),
            "Must catch crowded duplicate columns! Got: {:?}",
            codes
        );
    }

    #[test]
    fn test_v111_scale_proportional_chinese_roof_defaults_and_thin_eave_audit() {
        // 1. Small pavilion (rx=7, rz=7 => min_span=14 <= 16) defaults to sleek thin eaves!
        let mut w_small = test_world();
        let res_small = build_east_asian_roof(
            &mut w_small,
            &json!({
                "era_profile": "jiangnan_southern",
                "roof_style": "cuanjian",
                "cx": 0, "y": 14, "cz": 0, "rx": 7, "rz": 7
            }),
        );
        assert_eq!(res_small["scale_tier"], "small_thin_eave");
        assert_eq!(res_small["double_rafter"], false);
        assert_eq!(res_small["rafter_structure"], false);
        assert!(res_small["trim_border_width"].as_f64().unwrap_or(9.0) <= 1.0);

        let audit_small =
            run_chinese_audit(&w_small, &json!({ "bounds": [-12, 8, -12, 12, 28, 12] })).unwrap();
        assert_eq!(
            audit_small["roof_carpentry"]["scale_tier"],
            "small_thin_eave"
        );
        let small_codes: Vec<&str> = audit_small["fixes"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|f| f["code"].as_str())
            .collect();
        assert!(
            !small_codes.contains(&"MISSING_EAVE_RAFTERS"),
            "Small thin-eave pavilion must NOT be penalized for omitting heavy hall rafters! Got: {:?}",
            small_codes
        );

        // 2. Large monumental hall (rx=18, rz=16 => min_span=32 >= 29) engages full 5-layer double rafters!
        let mut w_big = test_world();
        let res_big = build_east_asian_roof(
            &mut w_big,
            &json!({
                "era_profile": "song_jin",
                "roof_style": "xieshan",
                "cx": 0, "y": 18, "cz": 0, "rx": 18, "rz": 16
            }),
        );
        assert_eq!(res_big["scale_tier"], "large_five_layer");
        assert_eq!(res_big["double_rafter"], true);
        assert_eq!(res_big["rafter_structure"], true);
    }

    #[test]
    fn test_v114_botanical_trees_never_trigger_false_enclosure_leaks_or_sealing() {
        let mut w = test_world();
        let grass = w.palette.get_or_insert("grass_block");
        let wall = w.palette.get_or_insert("white_concrete");
        for x in -28..=28 {
            for z in -28..=28 {
                w.set_id(x, 63, z, grass);
            }
        }
        // Build a compact watertight pavilion + curved East-Asian roof
        for x in -6..=6 {
            for z in -5..=5 {
                w.set_id(x, 64, z, wall);
                if x.abs() == 6 || z.abs() == 5 {
                    for y in 65..=70 {
                        w.set_id(x, y, z, wall);
                    }
                }
            }
        }
        let _ = build_east_asian_roof(
            &mut w,
            &json!({
                "era_profile": "jiangnan_southern",
                "roof_style": "xieshan",
                "cx": 0, "y": 71, "cz": 0, "rx": 8, "rz": 7, "watertight": true
            }),
        );
        // Plant willow, cherry, and autumn maple trees right next to the pavilion!
        let _ = crate::botanical::build_custom_tree_with_report(
            &mut w,
            &json!({ "x": 14, "y": 64, "z": 0, "species": "willow", "height": 11, "seed": 101 }),
        );
        let _ = crate::botanical::build_custom_tree_with_report(
            &mut w,
            &json!({ "x": -13, "y": 64, "z": -8, "species": "cherry", "height": 10, "seed": 303 }),
        );
        let _ = crate::botanical::build_custom_tree_with_report(
            &mut w,
            &json!({ "x": -13, "y": 64, "z": 9, "species": "maple", "height": 10, "seed": 404 }),
        );

        let (_, _, _) = seal_world_enclosure(
            &mut w,
            Some([-26, 63, -26, 26, 92, 26]),
            true,
            true,
            "spruce_planks",
        );
        let rep =
            run_enclosure_audit(&w, &json!({ "bounds": [-26, 63, -26, 26, 92, 26] })).unwrap();
        assert_eq!(
            rep["roof_pinhole_leaks"], 0,
            "Botanical trees must not trigger roof pinholes: {}",
            rep
        );
        assert_eq!(
            rep["wall_ceiling_seams"], 0,
            "Botanical trees must not trigger wall-ceiling seams: {}",
            rep
        );

        // Verify auto_seal placed ZERO spruce_planks anywhere inside the willow, cherry, or maple trees!
        let seal_id = w.palette.get_or_insert("spruce_planks");
        let mut tree_vandalized = 0usize;
        for x in -26i32..=26 {
            for z in -26i32..=26 {
                if x.abs() <= 9 && z.abs() <= 8 {
                    continue; // pavilion footprint (real roof/corner sealing allowed here)
                }
                for y in 64..=92 {
                    if w.get_id(x, y, z) == seal_id {
                        tree_vandalized += 1;
                    }
                }
            }
        }
        assert_eq!(
            tree_vandalized, 0,
            "auto_seal must place 0 spruce_planks inside botanical tree crowns!"
        );
    }

    #[test]
    fn test_east_asian_roof_tapered_concave_wingtips_no_boxy_corner_ears() {
        let mut w = test_world();
        let res = build_east_asian_roof(
            &mut w,
            &json!({
                "cx": 0, "y": 64, "cz": 0,
                "rx": 18, "rz": 11,
                "era_profile": "jiangnan_southern",
                "roof_style": "xieshan",
                "wing_flare": 3.5,
                "palette_preset": "song_grey_green_trim",
                "wind_bells": true
            }),
        );
        assert_eq!(res["ok"], true);
        let mut max_x = 0i32;
        let mut max_z = 0i32;
        for x in 18..=26 {
            for z in 11..=19 {
                for y in 63..=80 {
                    if w.get_id(x, y, z) != 0 {
                        max_x = max_x.max(x);
                        max_z = max_z.max(z);
                    }
                }
            }
        }
        assert!(
            max_x >= 20 && max_z >= 13,
            "Corner horn should sweep outward: max=({},{})",
            max_x,
            max_z
        );
        // Far off-diagonal square-ear cell `(max_x, rz)` MUST be empty (no giant square crab-claw box!)
        let mut off_diag_blocks = 0usize;
        for y in 62..=78 {
            if w.get_id(max_x, y, 11) != 0 {
                off_diag_blocks += 1;
            }
        }
        assert_eq!(
            off_diag_blocks, 0,
            "Far off-diagonal square-ear position ({}, y, 11) must be empty — no boxy crab-claw corner ears!",
            max_x
        );
        // Straight eave rim must stay smooth without sawtooth battlements
        let mut heights: Vec<i32> = Vec::new();
        for x in -8..=8 {
            let mut top_y = 0;
            for y in 63..=74 {
                if w.get_id(x, y, 11) != 0 {
                    top_y = y;
                }
            }
            heights.push(top_y);
        }
        for pair in heights.windows(2) {
            assert!(
                (pair[0] - pair[1]).abs() <= 1,
                "Straight eave rim must stay smooth without sawtooth battlements: {:?}",
                heights
            );
        }
    }

    #[test]
    fn test_enclosure_wide_hall_open_holes_safe_sealing_terracotta_and_watertight_dome() {
        // 1. Wide 42x12x42 yellow_terracotta hall (>32 span + terracotta, previously skipped by 16-block ray cap & autumn-tree bug!)
        let mut w = test_world();
        let terra = w.palette.get_or_insert("yellow_terracotta");
        let stone = w.palette.get_or_insert("stone_bricks");
        for x in -21..=21 {
            for z in -21..=21 {
                w.set_id(x, 64, z, stone);
                if x.abs() == 21 || z.abs() == 21 {
                    for y in 65..=75 {
                        w.set_id(x, y, z, terra);
                    }
                }
                // Roof at y=76 with a 3x3 open sky puncture right in the center!
                if x.abs() > 1 || z.abs() > 1 {
                    w.set_id(x, 76, z, terra);
                }
            }
        }
        // Leave an intentional 1-block open window at (0, 68, 21) to ensure safe auto_seal_seams NEVER bricks it shut!
        w.set_id(0, 68, 21, 0);

        let before =
            run_enclosure_audit(&w, &json!({ "bounds": [-23, 64, -23, 23, 80, 23] })).unwrap();
        assert_eq!(
            before["roof_open_holes"].as_u64().unwrap(),
            9,
            "Wide 42x42 yellow_terracotta hall center 3x3 roof hole must be caught (not skipped as autumn tree or >32 span!): {}",
            before
        );
        assert_eq!(before["passed"], false);

        // Run surgical auto-seal: must seal ONLY the 9 open holes, NOT thicken the flat opaque roof (~1700 blocks)
        // and NOT brick shut the intentional 1-block window at (0, 68, 21)!
        let (r_sealed, s_sealed, _) = seal_world_enclosure(
            &mut w,
            Some([-23, 64, -23, 23, 80, 23]),
            true,
            true,
            "dark_oak_planks",
        );
        assert_eq!(
            r_sealed, 9,
            "Surgical auto_seal_roof must seal ONLY the 9 open holes, not thicken the flat roof (placed {})",
            r_sealed
        );
        assert_eq!(
            s_sealed, 0,
            "Surgical auto_seal_seams must NOT brick shut an intentional 1-block wall window (placed {})",
            s_sealed
        );
        assert_eq!(
            w.get_id(0, 68, 21),
            0,
            "Intentional 1-block window must remain open!"
        );
        assert_eq!(
            w.get_id(10, 75, 10),
            0,
            "Flat opaque roof underside must NOT be thickened!"
        );

        let after =
            run_enclosure_audit(&w, &json!({ "bounds": [-23, 64, -23, 23, 80, 23] })).unwrap();
        assert_eq!(after["roof_open_holes"].as_u64().unwrap(), 0);
        assert_eq!(
            after["passed"], true,
            "After sealing 9 holes, hall must pass cleanly: {}",
            after
        );

        // 2. Watertight `parametric_vault(vault_type="dome")` on an enclosed hall must have 0 dome springing leaks!
        let mut wd = test_world();
        let brick = wd.palette.get_or_insert("stone_bricks");
        for x in -10..=10 {
            for z in -10..=10 {
                wd.set_id(x, 64, z, brick);
                if x.abs() == 10 || z.abs() == 10 {
                    for y in 65..=72 {
                        wd.set_id(x, y, z, brick);
                    }
                }
                // Roof deck outside the circular dome drum (r=8)
                let dist = ((x * x + z * z) as f32).sqrt();
                if dist >= 7.5 {
                    wd.set_id(x, 73, z, brick);
                }
            }
        }
        crate::arch_geom::build_parametric_vault(
            &mut wd,
            &json!({
                "vault_type": "dome", "cx": 0, "y": 73, "cz": 0,
                "w": 16, "d": 16, "h": 11, "spring_h": 0,
                "web": "oxidized_copper", "rib": "weathered_copper", "trim": "gold_block"
            }),
        );
        let d_rep =
            run_enclosure_audit(&wd, &json!({ "bounds": [-12, 64, -12, 12, 90, 12] })).unwrap();
        assert_eq!(
            d_rep["roof_open_holes"].as_u64().unwrap(),
            0,
            "Watertight dome must have 0 open holes: {}",
            d_rep
        );
        assert_eq!(
            d_rep["roof_pinhole_leaks"].as_u64().unwrap(),
            0,
            "Watertight dome springing must have 0 drum gaps: {}",
            d_rep
        );
        assert_eq!(
            d_rep["passed"], true,
            "Watertight dome hall must pass enclosure audit: {}",
            d_rep
        );

        // 3. Slab typo canonicalization (`half=top` -> `type=top`) + `audit_micro` floating-on-bottom-slab catch!
        let mut ws = test_world();
        let (canon_slab, _) = ws.palette.normalize_spec("mangrove_slab[half=top]");
        assert_eq!(canon_slab, "minecraft:mangrove_slab[type=top]");
        let top_slab = ws.palette.get_or_insert(&canon_slab);
        assert_eq!(ws.palette.vis(top_slab).shape, BlockShape::SlabTop);
        let bot_slab = ws.palette.get_or_insert("mangrove_slab[type=bottom]");
        let candle = ws.palette.get_or_insert("white_candle[candles=3]");
        ws.set_id(0, 64, 0, bot_slab);
        ws.set_id(0, 65, 0, candle);
        let (micro_bad, _) = crate::ops_geom::op_inspect_region(
            &mut ws,
            &json!({
                "mode": "audit_micro", "bounds": [-2, 63, -2, 2, 67, 2]
            }),
        )
        .unwrap();
        assert_eq!(
            micro_bad["unsupported_decor"].as_array().unwrap().len(),
            1,
            "Candle on bottom slab must be flagged: {}",
            micro_bad
        );
        ws.set_id(0, 64, 0, top_slab);
        let (micro_ok, _) = crate::ops_geom::op_inspect_region(
            &mut ws,
            &json!({
                "mode": "audit_micro", "bounds": [-2, 63, -2, 2, 67, 2]
            }),
        )
        .unwrap();
        assert_eq!(
            micro_ok["unsupported_decor"].as_array().unwrap().len(),
            0,
            "Candle on top slab must pass: {}",
            micro_ok
        );
    }

    #[test]
    fn test_attachment_gravity_rules_and_eave_ornament_exemption() {
        let mut w = test_world();
        let stone = w.palette.get_or_insert("stone_bricks");
        for x in -6..=6 {
            for z in -6..=6 {
                w.set_id(x, 64, z, stone);
            }
        }
        // 1. Unsupported gravity block (floating sand) -> MUST be caught as GravitySupportBelow
        let sand = w.palette.get_or_insert("sand");
        w.set_id(0, 68, 0, sand);
        // Connect it horizontally to a pillar so 6-BFS alone wouldn't see it as detached!
        for y in 65..=68 {
            w.set_id(1, y, 0, stone);
        }
        // 2. Wall torch facing east requires solid block to its WEST (x-1); leave west empty!
        let wtorch = w.palette.get_or_insert("wall_torch[facing=east]");
        w.set_id(2, 67, 0, wtorch); // block is at x=1 (west!), so THIS one IS supported!
        w.set_id(-2, 67, 0, wtorch); // west (-3,67,0) is air -> UNSUPPORTED!
        // 3. Hanging lantern with air above -> UNSUPPORTED; hanging lantern beneath stone -> OK
        let hlantern = w.palette.get_or_insert("lantern[hanging=true]");
        w.set_id(0, 70, 2, hlantern); // air above -> UNSUPPORTED
        w.set_id(1, 69, 0, stone);
        w.set_id(1, 68, 1, stone);
        w.set_id(1, 67, 1, hlantern); // stone at (1,68,1) above -> SUPPORTED
        // 4. Vertical chain with air both above and below -> UNSUPPORTED
        let vchain = w.palette.get_or_insert("chain[axis=y]");
        w.set_id(-3, 68, 2, vchain);
        // 5. Wall banner facing north requires solid block to its SOUTH (z+1) -> air at z+1 -> UNSUPPORTED
        let wbanner = w.palette.get_or_insert("white_wall_banner[facing=north]");
        w.set_id(3, 67, 3, wbanner);

        let report = audit_block_attachments(&w, [-6, 64, -6, 6, 72, 6]);
        assert!(
            report.gravity_violations >= 1,
            "Must catch hanging sand attached only sideways: {:?}",
            report.violations
        );
        let rules: Vec<&str> = report.violations.iter().map(|v| v.rule.as_str()).collect();
        assert!(
            rules.contains(&"gravity_support_below"),
            "Missing gravity violation: {:?}",
            rules
        );
        assert!(
            rules.contains(&"wall_mounted_facing"),
            "Missing wall_torch/wall_banner violation: {:?}",
            rules
        );
        assert!(
            rules.contains(&"hanging_ceiling_support"),
            "Missing hanging lantern violation: {:?}",
            rules
        );
        assert!(
            rules.contains(&"chain_attachment"),
            "Missing floating chain violation: {:?}",
            rules
        );
        // Supported wall torch at (2,67,0) and supported hanging lantern at (1,67,1) MUST NOT be flagged
        assert!(
            !report.violations.iter().any(|v| v.pos == [2, 67, 0]),
            "Supported wall_torch falsely flagged"
        );
        assert!(
            !report.violations.iter().any(|v| v.pos == [1, 67, 1]),
            "Supported hanging lantern falsely flagged"
        );

        // 6. Diagonal cantilevered eave ornament (upturned slab tip diagonally off a roof corner) -> EXEMPTED!
        let mut we = test_world();
        let roof_st = we
            .palette
            .get_or_insert("deepslate_tile_stairs[facing=north]");
        let roof_sl = we.palette.get_or_insert("deepslate_tile_slab[type=bottom]");
        let plank = we.palette.get_or_insert("spruce_planks");
        for y in 64..=68 {
            we.set_id(0, y, 0, plank);
        }
        we.set_id(1, 68, 1, roof_st); // eave corner connected to pillar? Connect (1,68,0) too
        we.set_id(1, 68, 0, roof_st);
        // Place diagonal upturned corner tip at (2, 69, 2) touching (1, 68, 1) diagonally (not 6-connected!)
        we.set_id(2, 69, 2, roof_sl);
        let (fl, _) = crate::ops_geom::op_inspect_region(&mut we, &json!({
            "mode": "audit_floating", "bounds": [-2, 64, -2, 4, 72, 4], "auto_remove_max_size": 0
        })).unwrap();
        assert_eq!(
            fl["floating_clusters"].as_u64().unwrap(),
            0,
            "Diagonal eave corner slab tip should be exempted: {}",
            fl
        );
        assert!(
            fl["exempted_eave_ornaments"].as_u64().unwrap() >= 1,
            "Must record exempted diagonal eave ornament: {}",
            fl
        );
    }
}

// ============================================================================
// MC Block Attachment & Gravity Semantics for `audit_floating`
// ============================================================================

/// Minecraft physical attachment & gravity dependency rules used to augment
/// 6-neighbor BFS floating detection with authentic MC support semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockAttachmentRule {
    /// Gravity-affected blocks (sand, gravel, concrete_powder, anvil, dragon_egg)
    /// require a non-air, non-fluid block directly underneath `(x, y - 1, z)`.
    GravitySupportBelow,
    /// Standing floor-mounted blocks (torches, standing lanterns, standing banners/signs,
    /// carpets, candles, flower pots, rails, pressure plates) require solid top support below.
    StandingFloorSupport,
    /// Ceiling-hung blocks (`lantern[hanging=true]`, hanging signs, spore blossom, hanging roots)
    /// require a non-air, non-fluid support directly above `(x, y + 1, z)`.
    HangingCeilingSupport,
    /// Chains require support along their axis (`axis=y` -> above or below; `axis=x` -> `x±1`; `axis=z` -> `z±1`).
    ChainAttachment,
    /// Wall-mounted blocks (`wall_torch`, `*_wall_banner`, `*_wall_sign`, `ladder`, `tripwire_hook`,
    /// `lever`, `*_button`) require solid backing in the opposite direction of `facing` (or `face=floor|ceiling`).
    WallMountedFacing,
    /// Water-surface blocks (`lily_pad`, `frogspawn`) require `water`, `*ice`, or a `waterlogged=true` block directly below.
    WaterSurfaceSupport,
    /// Underwater aquatic flora (`kelp`, `kelp_plant`, `seagrass`, `tall_seagrass`, `sea_pickle`, corals).
    AquaticSubmergedSupport,
    /// Climbing/hanging vines & surface lichens (`vine`, `cave_vines*`, `twisting_vines*`, `glow_lichen`, `sculk_vein`).
    VineAttachment,
}

impl BlockAttachmentRule {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::GravitySupportBelow => "gravity_support_below",
            Self::StandingFloorSupport => "standing_floor_support",
            Self::HangingCeilingSupport => "hanging_ceiling_support",
            Self::ChainAttachment => "chain_attachment",
            Self::WallMountedFacing => "wall_mounted_facing",
            Self::WaterSurfaceSupport => "water_surface_support",
            Self::AquaticSubmergedSupport => "aquatic_submerged_support",
            Self::VineAttachment => "vine_attachment",
        }
    }
}

#[derive(Debug, Clone)]
pub struct AttachmentViolation {
    pub pos: [i32; 3],
    pub block: String,
    pub rule: BlockAttachmentRule,
    pub expected_support: [i32; 3],
    pub reason: String,
}

#[derive(Debug, Clone, Default)]
pub struct AttachmentAuditReport {
    pub violations: Vec<AttachmentViolation>,
    pub gravity_violations: usize,
    pub attachment_violations: usize,
}

#[inline]
fn spec_prop<'a>(spec: &'a str, key: &str) -> Option<&'a str> {
    let start = spec.find('[')?;
    let inner = spec[start + 1..].trim_end_matches(']');
    for kv in inner.split(',') {
        if let Some(eq) = kv.find('=')
            && kv[..eq].trim() == key
        {
            return Some(kv[eq + 1..].trim());
        }
    }
    None
}

#[inline]
fn facing_back_offset(facing: &str) -> (i32, i32) {
    match facing {
        "north" => (0, 1),
        "south" => (0, -1),
        "west" => (1, 0),
        "east" => (-1, 0),
        _ => (0, 1),
    }
}

/// Classify a Minecraft block's physical gravity / attachment rule from its canonical base name and state spec.
pub fn classify_attachment_rule(base_name: &str, full_spec: &str) -> Option<BlockAttachmentRule> {
    // 1. Gravity blocks
    if matches!(
        base_name,
        "sand"
            | "red_sand"
            | "gravel"
            | "anvil"
            | "chipped_anvil"
            | "damaged_anvil"
            | "dragon_egg"
            | "suspicious_sand"
            | "suspicious_gravel"
    ) || base_name.ends_with("_concrete_powder")
    {
        return Some(BlockAttachmentRule::GravitySupportBelow);
    }

    // 2. Chains (axis-aware support)
    if base_name == "chain" || base_name == "iron_chain" || base_name.ends_with("_chain") {
        return Some(BlockAttachmentRule::ChainAttachment);
    }

    // 3. Lanterns (hanging vs standing)
    if base_name == "lantern" || base_name == "soul_lantern" || base_name.ends_with("_lantern") {
        if spec_prop(full_spec, "hanging") == Some("true") {
            return Some(BlockAttachmentRule::HangingCeilingSupport);
        }
        return Some(BlockAttachmentRule::StandingFloorSupport);
    }

    // 4. Wall-mounted blocks (torches, banners, signs, ladders, levers, buttons, tripwire hooks)
    if matches!(
        base_name,
        "wall_torch"
            | "soul_wall_torch"
            | "redstone_wall_torch"
            | "copper_wall_torch"
            | "ladder"
            | "tripwire_hook"
    ) || base_name.ends_with("_wall_banner")
        || base_name.ends_with("_wall_sign")
        || base_name.ends_with("_wall_hanging_sign")
        || base_name == "lever"
        || base_name.ends_with("_button")
    {
        return Some(BlockAttachmentRule::WallMountedFacing);
    }

    // 5. Water-surface blocks (lily pads, frogspawn)
    if matches!(base_name, "lily_pad" | "frogspawn") {
        return Some(BlockAttachmentRule::WaterSurfaceSupport);
    }

    // 6. Aquatic submerged flora (kelp, seagrass, sea pickles, corals)
    if matches!(
        base_name,
        "kelp" | "kelp_plant" | "seagrass" | "tall_seagrass" | "sea_pickle"
    ) || (base_name.ends_with("_coral") && !base_name.ends_with("_coral_block"))
        || base_name.ends_with("_coral_fan")
        || base_name.ends_with("_coral_wall_fan")
    {
        return Some(BlockAttachmentRule::AquaticSubmergedSupport);
    }

    // 7. Vines & surface lichens (climbing, hanging, twisting)
    if matches!(
        base_name,
        "vine"
            | "glow_lichen"
            | "sculk_vein"
            | "cave_vines"
            | "cave_vines_plant"
            | "twisting_vines"
            | "twisting_vines_plant"
    ) {
        return Some(BlockAttachmentRule::VineAttachment);
    }

    // 8. Ceiling-hung decorative/nature blocks
    if base_name.ends_with("_hanging_sign")
        || matches!(
            base_name,
            "hanging_roots" | "spore_blossom" | "weeping_vines" | "weeping_vines_plant"
        )
    {
        return Some(BlockAttachmentRule::HangingCeilingSupport);
    }

    // 9. Standing floor-dependent blocks (torches, banners, signs, carpets, candles, pots, plates, rails)
    if matches!(
        base_name,
        "torch"
            | "soul_torch"
            | "redstone_torch"
            | "copper_torch"
            | "flower_pot"
            | "candle"
            | "rail"
            | "powered_rail"
            | "detector_rail"
            | "activator_rail"
    ) || base_name.starts_with("potted_")
        || base_name.ends_with("_banner")
        || base_name.ends_with("_sign")
        || base_name.ends_with("_carpet")
        || base_name.ends_with("_candle")
        || base_name.ends_with("_pressure_plate")
    {
        return Some(BlockAttachmentRule::StandingFloorSupport);
    }

    None
}

#[inline]
fn is_water_or_ice_block(world: &World, x: i32, y: i32, z: i32) -> bool {
    let id = world.get_id(x, y, z);
    if id == 0 {
        return false;
    }
    let vis = world.palette.vis(id);
    vis.is_water
        || vis.is_waterlogged
        || matches!(
            vis.base_name.as_str(),
            "ice" | "packed_ice" | "blue_ice" | "frosted_ice"
        )
}

/// True if `(x, y, z)` rests on a grounded water body or ice surface (walking down through water
/// up to 64 blocks to confirm the water rests on solid bed / query boundary rather than floating in sky).
pub fn is_water_or_ice_grounded_support(
    world: &World,
    x: i32,
    y: i32,
    z: i32,
    min_y_bound: i32,
) -> bool {
    if !is_water_or_ice_block(world, x, y - 1, z) {
        return false;
    }
    let mut cy = y - 1;
    for _ in 0..64 {
        if cy <= min_y_bound || cy <= world.min_y_limit {
            return true;
        }
        let id = world.get_id(x, cy, z);
        if id == 0 {
            return false;
        }
        let vis = world.palette.vis(id);
        if !vis.is_water {
            return true;
        }
        cy -= 1;
    }
    true
}

#[inline]
fn is_non_fluid_block(world: &World, x: i32, y: i32, z: i32) -> bool {
    let id = world.get_id(x, y, z);
    if id == 0 {
        return false;
    }
    let vis = world.palette.vis(id);
    !vis.is_water && vis.base_name != "lava"
}

#[inline]
fn has_solid_top_surface(world: &World, x: i32, y: i32, z: i32) -> bool {
    let id = world.get_id(x, y, z);
    if id == 0 {
        return false;
    }
    let vis = world.palette.vis(id);
    if vis.is_water || vis.base_name == "lava" {
        return false;
    }
    // Bottom-only slab leaves top half empty; standing decor placed above it floats visually by 0.5 blocks!
    if vis.shape == BlockShape::SlabBottom {
        return false;
    }
    // Thin non-supporting items (torches, banners, carpets, vines) cannot support standing blocks above them
    let bn = vis.base_name.as_str();
    !(bn.contains("torch") || bn.contains("banner") || bn.ends_with("_carpet") || bn == "vine")
}

/// Evaluate whether a single block at `(x, y, z)` violates its `BlockAttachmentRule`.
pub fn check_block_attachment(
    world: &World,
    x: i32,
    y: i32,
    z: i32,
) -> Option<AttachmentViolation> {
    let id = world.get_id(x, y, z);
    if id == 0 {
        return None;
    }
    let vis = world.palette.vis(id);
    let bn = vis.base_name.as_str();
    let spec = vis.full_spec.as_str();
    let rule = classify_attachment_rule(bn, spec)?;

    match rule {
        BlockAttachmentRule::GravitySupportBelow => {
            if y <= world.min_y_limit || is_non_fluid_block(world, x, y - 1, z) {
                return None;
            }
            Some(AttachmentViolation {
                pos: [x, y, z],
                block: spec.to_string(),
                rule,
                expected_support: [x, y - 1, z],
                reason: format!(
                    "Gravity block '{}' has no support underneath at ({},{},{})",
                    bn,
                    x,
                    y - 1,
                    z
                ),
            })
        }
        BlockAttachmentRule::StandingFloorSupport => {
            // In vanilla Minecraft, standing signs and banners can mount on ANY non-fluid block
            // (slabs, stairs, fences, walls, trapdoors, other signs, etc.).
            let supported = if y <= world.min_y_limit {
                true
            } else if bn.ends_with("_sign") || bn.ends_with("_banner") {
                is_non_fluid_block(world, x, y - 1, z)
            } else {
                has_solid_top_surface(world, x, y - 1, z)
            };
            if supported {
                return None;
            }
            Some(AttachmentViolation {
                pos: [x, y, z],
                block: spec.to_string(),
                rule,
                expected_support: [x, y - 1, z],
                reason: format!(
                    "Standing '{}' lacks solid top-face support below at ({},{},{})",
                    bn,
                    x,
                    y - 1,
                    z
                ),
            })
        }
        BlockAttachmentRule::HangingCeilingSupport => {
            if is_non_fluid_block(world, x, y + 1, z) {
                return None;
            }
            Some(AttachmentViolation {
                pos: [x, y, z],
                block: spec.to_string(),
                rule,
                expected_support: [x, y + 1, z],
                reason: format!(
                    "Hanging '{}' lacks ceiling/chain support above at ({},{},{})",
                    bn,
                    x,
                    y + 1,
                    z
                ),
            })
        }
        BlockAttachmentRule::ChainAttachment => {
            let axis = spec_prop(spec, "axis").unwrap_or("y");
            let supported = match axis {
                "x" => {
                    is_non_fluid_block(world, x - 1, y, z) || is_non_fluid_block(world, x + 1, y, z)
                }
                "z" => {
                    is_non_fluid_block(world, x, y, z - 1) || is_non_fluid_block(world, x, y, z + 1)
                }
                _ => {
                    is_non_fluid_block(world, x, y + 1, z) || is_non_fluid_block(world, x, y - 1, z)
                }
            };
            if supported {
                return None;
            }
            let exp = match axis {
                "x" => [x - 1, y, z],
                "z" => [x, y, z - 1],
                _ => [x, y + 1, z],
            };
            Some(AttachmentViolation {
                pos: [x, y, z],
                block: spec.to_string(),
                rule,
                expected_support: exp,
                reason: format!(
                    "Chain (axis={}) has no axial anchor block along its axis",
                    axis
                ),
            })
        }
        BlockAttachmentRule::WallMountedFacing => {
            // Levers and buttons may specify face=floor or face=ceiling in addition to face=wall
            if bn == "lever" || bn.ends_with("_button") {
                match spec_prop(spec, "face") {
                    Some("floor") => {
                        if y <= world.min_y_limit || has_solid_top_surface(world, x, y - 1, z) {
                            return None;
                        }
                        return Some(AttachmentViolation {
                            pos: [x, y, z],
                            block: spec.to_string(),
                            rule,
                            expected_support: [x, y - 1, z],
                            reason: format!(
                                "Floor-mounted '{}' lacks support below at ({},{},{})",
                                bn,
                                x,
                                y - 1,
                                z
                            ),
                        });
                    }
                    Some("ceiling") => {
                        if is_non_fluid_block(world, x, y + 1, z) {
                            return None;
                        }
                        return Some(AttachmentViolation {
                            pos: [x, y, z],
                            block: spec.to_string(),
                            rule,
                            expected_support: [x, y + 1, z],
                            reason: format!(
                                "Ceiling-mounted '{}' lacks support above at ({},{},{})",
                                bn,
                                x,
                                y + 1,
                                z
                            ),
                        });
                    }
                    _ => {}
                }
            }
            // Wall hanging signs hang from side blocks perpendicular to facing (left OR right) or above
            if bn.ends_with("_wall_hanging_sign") {
                let facing = spec_prop(spec, "facing").unwrap_or("north");
                let ok = match facing {
                    "north" | "south" => {
                        is_non_fluid_block(world, x - 1, y, z)
                            || is_non_fluid_block(world, x + 1, y, z)
                            || is_non_fluid_block(world, x, y + 1, z)
                    }
                    _ => {
                        is_non_fluid_block(world, x, y, z - 1)
                            || is_non_fluid_block(world, x, y, z + 1)
                            || is_non_fluid_block(world, x, y + 1, z)
                    }
                };
                if ok {
                    return None;
                }
                return Some(AttachmentViolation {
                    pos: [x, y, z],
                    block: spec.to_string(),
                    rule,
                    expected_support: [x, y + 1, z],
                    reason: format!(
                        "Wall hanging sign '{}' lacks side bar or ceiling support",
                        bn
                    ),
                });
            }
            let explicit_facing = spec_prop(spec, "facing");
            if let Some(facing) = explicit_facing {
                let (bx, bz) = facing_back_offset(facing);
                if is_non_fluid_block(world, x + bx, y, z + bz) {
                    return None;
                }
                return Some(AttachmentViolation {
                    pos: [x, y, z],
                    block: spec.to_string(),
                    rule,
                    expected_support: [x + bx, y, z + bz],
                    reason: format!(
                        "Wall-mounted '{}' [facing={}] lacks backing support at ({},{},{})",
                        bn,
                        facing,
                        x + bx,
                        y,
                        z + bz
                    ),
                });
            }
            // If no explicit `facing=` was specified, allow any horizontal solid backing for wall signs/banners/ladders
            if bn.ends_with("_wall_sign") || bn.ends_with("_wall_banner") || bn == "ladder" {
                let any_horiz = is_non_fluid_block(world, x + 1, y, z)
                    || is_non_fluid_block(world, x - 1, y, z)
                    || is_non_fluid_block(world, x, y, z + 1)
                    || is_non_fluid_block(world, x, y, z - 1);
                if any_horiz {
                    return None;
                }
            }
            let (bx, bz) = facing_back_offset("north");
            if is_non_fluid_block(world, x + bx, y, z + bz) {
                return None;
            }
            Some(AttachmentViolation {
                pos: [x, y, z],
                block: spec.to_string(),
                rule,
                expected_support: [x + bx, y, z + bz],
                reason: format!(
                    "Wall-mounted '{}' [facing=north] lacks backing support at ({},{},{})",
                    bn,
                    x + bx,
                    y,
                    z + bz
                ),
            })
        }
        BlockAttachmentRule::WaterSurfaceSupport => {
            if y <= world.min_y_limit || is_water_or_ice_block(world, x, y - 1, z) {
                return None;
            }
            Some(AttachmentViolation {
                pos: [x, y, z],
                block: spec.to_string(),
                rule,
                expected_support: [x, y - 1, z],
                reason: format!(
                    "Water-surface '{}' requires water/ice underneath at ({},{},{})",
                    bn,
                    x,
                    y - 1,
                    z
                ),
            })
        }
        BlockAttachmentRule::AquaticSubmergedSupport => {
            if bn.ends_with("_coral_wall_fan") {
                let has_side = is_non_fluid_block(world, x + 1, y, z)
                    || is_non_fluid_block(world, x - 1, y, z)
                    || is_non_fluid_block(world, x, y, z + 1)
                    || is_non_fluid_block(world, x, y, z - 1);
                if has_side {
                    return None;
                }
            } else if y <= world.min_y_limit || is_non_fluid_block(world, x, y - 1, z) {
                return None;
            }
            Some(AttachmentViolation {
                pos: [x, y, z],
                block: spec.to_string(),
                rule,
                expected_support: [x, y - 1, z],
                reason: format!(
                    "Aquatic '{}' lacks underwater floor/wall support at ({},{},{})",
                    bn,
                    x,
                    y - 1,
                    z
                ),
            })
        }
        BlockAttachmentRule::VineAttachment => {
            let ok = match bn {
                "cave_vines" | "cave_vines_plant" => is_non_fluid_block(world, x, y + 1, z),
                "twisting_vines" | "twisting_vines_plant" => {
                    y <= world.min_y_limit || is_non_fluid_block(world, x, y - 1, z)
                }
                "vine" => {
                    is_non_fluid_block(world, x, y + 1, z)
                        || is_non_fluid_block(world, x + 1, y, z)
                        || is_non_fluid_block(world, x - 1, y, z)
                        || is_non_fluid_block(world, x, y, z + 1)
                        || is_non_fluid_block(world, x, y, z - 1)
                }
                _ => {
                    // glow_lichen / sculk_vein can cling to any 6-neighbor surface
                    is_non_fluid_block(world, x, y + 1, z)
                        || is_non_fluid_block(world, x, y - 1, z)
                        || is_non_fluid_block(world, x + 1, y, z)
                        || is_non_fluid_block(world, x - 1, y, z)
                        || is_non_fluid_block(world, x, y, z + 1)
                        || is_non_fluid_block(world, x, y, z - 1)
                }
            };
            if ok {
                return None;
            }
            Some(AttachmentViolation {
                pos: [x, y, z],
                block: spec.to_string(),
                rule,
                expected_support: [x, y + 1, z],
                reason: format!(
                    "Vine/lichen '{}' has no adjacent surface or parent vine anchor",
                    bn
                ),
            })
        }
    }
}

/// Scan all blocks in `bounds` against Minecraft gravity & directional/hanging attachment rules.
pub fn audit_block_attachments(world: &World, bounds: [i32; 6]) -> AttachmentAuditReport {
    let [xa, ya, za, xb, yb, zb] = bounds;
    let cx0 = xa.div_euclid(16);
    let cx1 = xb.div_euclid(16);
    let cz0 = za.div_euclid(16);
    let cz1 = zb.div_euclid(16);
    let sy0 = ya.div_euclid(16);
    let sy1 = yb.div_euclid(16);

    let mut report = AttachmentAuditReport::default();
    const MAX_VIOLATION_SAMPLES: usize = 64;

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
                        if let Some(v) = check_block_attachment(world, wx, wy, wz) {
                            if v.rule == BlockAttachmentRule::GravitySupportBelow {
                                report.gravity_violations += 1;
                            } else {
                                report.attachment_violations += 1;
                            }
                            if report.violations.len() < MAX_VIOLATION_SAMPLES {
                                report.violations.push(v);
                            }
                        }
                    }
                }
            }
        }
    }
    report
}

/// Exempt specific diagonal cantilevered eave ornaments (e.g. upturned East-Asian flying-eave
/// corner tips, finials, wind-bell brackets, diagonal corbel slabs/stairs/trapdoors/rods)
/// when a small detached 6-BFS cluster (`<= 4` voxels) consists purely of valid eave ornament
/// shapes AND makes diagonal 26-neighbor contact with a grounded roof/eave structural block
/// (never exempting gravity blocks or mid-air sky debris).
pub fn is_diagonal_eave_ornament_exempt(
    world: &World,
    members: &[(i32, i32, i32)],
    grounded_solids: &HashSet<(i32, i32, i32)>,
) -> bool {
    if members.is_empty() || members.len() > 4 {
        return false;
    }
    let mut has_diag_roof_anchor = false;
    for &(x, y, z) in members {
        let id = world.get_id(x, y, z);
        if id == 0 {
            return false;
        }
        let vis = world.palette.vis(id);
        let bn = vis.base_name.as_str();
        // Never exempt gravity blocks or invalid wall/ceiling-attached blocks!
        if matches!(
            classify_attachment_rule(bn, &vis.full_spec),
            Some(BlockAttachmentRule::GravitySupportBelow)
        ) {
            return false;
        }
        let allowed_ornament = matches!(
            vis.shape,
            BlockShape::SlabBottom
                | BlockShape::SlabTop
                | BlockShape::Stair { .. }
                | BlockShape::Trapdoor { .. }
                | BlockShape::FencePost
                | BlockShape::WallPost
                | BlockShape::EndRod { .. }
                | BlockShape::Lantern { .. }
                | BlockShape::ChainRod { .. }
                | BlockShape::PaneThin
        ) || matches!(bn, "lightning_rod" | "bell" | "amethyst_cluster")
            || bn.ends_with("_head")
            || bn.ends_with("_skull");
        if !allowed_ornament {
            return false;
        }

        // Check 26-neighbor diagonal contact with a grounded roof/architectural eave block
        // (excluding bare terrain/foliage and ensuring it's actually near an eave/roof contour)
        if !has_diag_roof_anchor {
            'diag: for dy in -1..=1 {
                for dz in -1..=1 {
                    for dx in -1..=1 {
                        if dx == 0 && dy == 0 && dz == 0 {
                            continue;
                        }
                        let nx = x + dx;
                        let ny = y + dy;
                        let nz = z + dz;
                        if !grounded_solids.contains(&(nx, ny, nz)) {
                            continue;
                        }
                        let nid = world.get_id(nx, ny, nz);
                        if nid == 0 || is_terrain_or_foliage(world, nid) {
                            continue;
                        }
                        let nvis = world.palette.vis(nid);
                        // Anchor must be a roof/eave/beam element (stair, slab, trapdoor, wall, fence, or architectural full block)
                        let is_eave_anchor = matches!(
                            nvis.shape,
                            BlockShape::Stair { .. }
                                | BlockShape::SlabBottom
                                | BlockShape::SlabTop
                                | BlockShape::Trapdoor { .. }
                                | BlockShape::FencePost
                                | BlockShape::WallPost
                                | BlockShape::FullCube
                        );
                        if is_eave_anchor {
                            // Prefer diagonal roof/eave tip contact (either horizontal diagonal or sloped step)
                            if (dx != 0 && dz != 0) || (dy != 0 && (dx != 0 || dz != 0)) {
                                has_diag_roof_anchor = true;
                                break 'diag;
                            }
                        }
                    }
                }
            }
        }
    }
    has_diag_roof_anchor
}
