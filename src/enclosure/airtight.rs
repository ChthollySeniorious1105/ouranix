use crate::palette::BlockShape;
use crate::world::World;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};

#[inline]
pub(super) fn is_opaque_cube(world: &World, id: u16) -> bool {
    if id == 0 {
        return false;
    }
    match world.palette.id_to_vis.get(id as usize) {
        Some(vis) => vis.shape == BlockShape::FullCube && !vis.transparent && !vis.is_water,
        None => false,
    }
}

#[inline]
pub(super) fn is_partial_roof_or_shell(world: &World, id: u16) -> bool {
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
pub(super) fn is_glazed_or_closed_envelope(world: &World, id: u16) -> bool {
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
pub(super) fn is_roof_top_decor_skip(world: &World, id: u16) -> bool {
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
pub(super) fn is_wind_passable(world: &World, id: u16) -> bool {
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
pub(super) fn is_foliage_block(world: &World, id: u16) -> bool {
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
pub(super) fn is_bark_wood(world: &World, id: u16) -> bool {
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
pub(super) fn is_autumn_canopy_block(world: &World, id: u16) -> bool {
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
pub(super) fn is_tree_canopy_context(world: &World, x: i32, y: i32, z: i32) -> bool {
    if !world.palette.has_canopy_blocks {
        return false;
    }
    let cid = world.get_id(x, y, z);
    let b1 = world.get_id(x, y - 1, z);
    let a1 = world.get_id(x, y + 1, z);
    let near_autumn_core = is_autumn_canopy_block(world, cid)
        || is_autumn_canopy_block(world, b1)
        || is_autumn_canopy_block(world, a1);
    if !world.palette.has_tree_bark_blocks && !near_autumn_core {
        return false;
    }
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
    if !near_autumn_core {
        return false;
    }
    if foliage_hits >= 2 {
        return true;
    }
    if autumn_hits >= 3 && world.palette.has_tree_bark_blocks {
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
pub(super) fn is_terrain_or_foliage(world: &World, id: u16) -> bool {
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
pub(super) fn col_top_any_exact(world: &World, x: i32, z: i32, qy0: i32, qy1: i32) -> i32 {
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
pub(super) fn lookup_top_any(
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

/// Chunk-accelerated exact `stride = 1` architectural column heightmap + tight bounds.
/// Iterates ONLY occupied chunks & non-empty 16x16x16 sections inside `q`, making 512x512 worlds
/// 20x-100x faster while eliminating all `stride = 2` parity artifacts between audit and auto-seal!
fn collect_arch_top_any(world: &World, q: [i32; 6]) -> (HashMap<(i32, i32), i32>, [i32; 6], usize) {
    let [qx0, qy0, qz0, qx1, qy1, qz1] = q;
    let min_cx = qx0.div_euclid(16);
    let max_cx = qx1.div_euclid(16);
    let min_cz = qz0.div_euclid(16);
    let max_cz = qz1.div_euclid(16);
    let min_sy = qy0.div_euclid(16);
    let max_sy = qy1.div_euclid(16);

    let mut top_any: HashMap<(i32, i32), i32> = HashMap::new();
    let (mut ox0, mut oy0, mut oz0) = (i32::MAX, i32::MAX, i32::MAX);
    let (mut ox1, mut oy1, mut oz1) = (i32::MIN, i32::MIN, i32::MIN);
    let mut non_air = 0usize;

    for (&(cx, cz), col) in &world.chunks {
        if cx < min_cx || cx > max_cx || cz < min_cz || cz > max_cz || col.non_air == 0 {
            continue;
        }
        let base_x = cx * 16;
        let base_z = cz * 16;
        let lx0 = (qx0 - base_x).clamp(0, 15) as usize;
        let lx1 = (qx1 - base_x).clamp(0, 15) as usize;
        let lz0 = (qz0 - base_z).clamp(0, 15) as usize;
        let lz1 = (qz1 - base_z).clamp(0, 15) as usize;

        for (&sy, sec) in col.sections.range(min_sy..=max_sy) {
            if sec.non_air == 0 {
                continue;
            }
            let base_y = sy * 16;
            let ly0 = (qy0 - base_y).clamp(0, 15) as usize;
            let ly1 = (qy1 - base_y).clamp(0, 15) as usize;
            for ly in ly0..=ly1 {
                let y = base_y + ly as i32;
                for lz in lz0..=lz1 {
                    let z = base_z + lz as i32;
                    for lx in lx0..=lx1 {
                        let id = sec.get(lx, ly, lz);
                        if id == 0
                            || is_terrain_or_foliage(world, id)
                            || is_roof_top_decor_skip(world, id)
                        {
                            continue;
                        }
                        let x = base_x + lx as i32;
                        if is_bark_wood(world, id) && is_tree_canopy_context(world, x, y, z) {
                            continue;
                        }
                        non_air += 1;
                        ox0 = ox0.min(x);
                        oy0 = oy0.min(y);
                        oz0 = oz0.min(z);
                        ox1 = ox1.max(x);
                        oy1 = oy1.max(y);
                        oz1 = oz1.max(z);
                        let entry = top_any.entry((x, z)).or_insert(i32::MIN);
                        if y > *entry {
                            *entry = y;
                        }
                    }
                }
            }
        }
    }

    (top_any, [ox0, oy0, oz0, ox1, oy1, oz1], non_air)
}

/// Partition architectural `(x, z)` columns into 2D connected building/district island bounding boxes
/// (4x4 coarse cells, 8-way connected -> buildings within <=4 blocks stay grouped, distant 512x512
/// structures split cleanly so `detect_roof_open_holes` never hits area bailouts!).
fn cluster_top_any_bboxes(top_any: &HashMap<(i32, i32), i32>, oy0: i32, oy1: i32) -> Vec<[i32; 6]> {
    let mut cell_bounds: HashMap<(i32, i32), [i32; 4]> = HashMap::new();
    for &(x, z) in top_any.keys() {
        let key = (x.div_euclid(4), z.div_euclid(4));
        cell_bounds
            .entry(key)
            .and_modify(|b| {
                b[0] = b[0].min(x);
                b[1] = b[1].min(z);
                b[2] = b[2].max(x);
                b[3] = b[3].max(z);
            })
            .or_insert([x, z, x, z]);
    }
    let mut visited: HashSet<(i32, i32)> = HashSet::with_capacity(cell_bounds.len());
    let mut keys: Vec<(i32, i32)> = cell_bounds.keys().copied().collect();
    keys.sort_unstable();
    let mut out: Vec<[i32; 6]> = Vec::new();
    for start in keys {
        if !visited.insert(start) {
            continue;
        }
        let mut q = VecDeque::new();
        q.push_back(start);
        let mut bx0 = i32::MAX;
        let mut bz0 = i32::MAX;
        let mut bx1 = i32::MIN;
        let mut bz1 = i32::MIN;
        while let Some((cx, cz)) = q.pop_front() {
            if let Some(&[x0, z0, x1, z1]) = cell_bounds.get(&(cx, cz)) {
                bx0 = bx0.min(x0);
                bz0 = bz0.min(z0);
                bx1 = bx1.max(x1);
                bz1 = bz1.max(z1);
            }
            for dz in -1..=1 {
                for dx in -1..=1 {
                    if dx == 0 && dz == 0 {
                        continue;
                    }
                    let nb = (cx + dx, cz + dz);
                    if cell_bounds.contains_key(&nb) && visited.insert(nb) {
                        q.push_back(nb);
                    }
                }
            }
        }
        if bx0 <= bx1 && bz0 <= bz1 && (bx1 - bx0 + 1) >= 3 && (bz1 - bz0 + 1) >= 3 {
            out.push([bx0, oy0, bz0, bx1, oy1, bz1]);
        }
    }
    out
}

/// Detect sky-exposed open holes (`ROOF_OPEN_HOLE`) inside enclosed roofed interior rooms using
/// wall-bounded 2D floor-slice flood-fill (works across ANY building span, ANY ceiling height,
/// including 512x512 multi-building worlds via cluster + overlapping-tile dispatch — zero silent
/// area bailouts!).
pub(super) fn detect_roof_open_holes(
    world: &World,
    top_any: &HashMap<(i32, i32), i32>,
    bounds: [i32; 6],
    q_y: (i32, i32),
    stride: i32,
) -> RoofOpenHoleReport {
    let [ox0, oy0, oz0, ox1, oy1, oz1] = bounds;
    let w = (ox1 - ox0 + 1).max(1) as usize;
    let d = (oz1 - oz0 + 1).max(1) as usize;
    if w < 3 || d < 3 {
        return (0, Vec::new(), Vec::new());
    }
    if w * d <= 120_000 {
        return detect_roof_open_holes_single(world, top_any, bounds, q_y, stride);
    }

    // Large world (>120k XZ footprint, e.g. 512x512): cluster architectural footprints into
    // connected building islands and tile any continuous megastructure >120k with 16-block overlap.
    let clusters = cluster_top_any_bboxes(top_any, oy0, oy1);
    let mut sub_boxes: Vec<[i32; 6]> = Vec::new();
    for cb in clusters {
        let cw = (cb[3] - cb[0] + 1).max(1) as usize;
        let cd = (cb[5] - cb[2] + 1).max(1) as usize;
        if cw * cd <= 120_000 {
            sub_boxes.push(cb);
        } else {
            const TILE: i32 = 240;
            const STEP: i32 = 224;
            let mut tz = cb[2];
            while tz <= cb[5] {
                let tz1 = (tz + TILE - 1).min(cb[5]);
                let mut tx = cb[0];
                while tx <= cb[3] {
                    let tx1 = (tx + TILE - 1).min(cb[3]);
                    sub_boxes.push([tx, cb[1], tz, tx1, cb[4], tz1]);
                    if tx1 >= cb[3] {
                        break;
                    }
                    tx += STEP;
                }
                if tz1 >= cb[5] {
                    break;
                }
                tz += STEP;
            }
        }
    }

    let mut seen_cols: HashSet<(i32, i32)> = HashSet::new();
    let mut hole_samples: Vec<[i32; 3]> = Vec::new();
    let mut seen_seals: HashSet<(i32, i32, i32)> = HashSet::new();
    let mut seal_targets: Vec<(i32, i32, i32)> = Vec::new();

    for sb in sub_boxes {
        let (_cnt, samples, seals) = detect_roof_open_holes_single(world, top_any, sb, q_y, stride);
        for s in samples {
            if hole_samples.len() < 12 && !hole_samples.contains(&s) {
                hole_samples.push(s);
            }
        }
        for (hx, hy, hz) in seals {
            seen_cols.insert((hx, hz));
            if seen_seals.insert((hx, hy, hz)) {
                seal_targets.push((hx, hy, hz));
            }
        }
    }

    (seen_cols.len(), hole_samples, seal_targets)
}

fn detect_roof_open_holes_single(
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
    if w < 3 || d < 3 || oy1 < oy0 + 3 || w * d > 120_000 {
        return (0, Vec::new(), Vec::new());
    }

    // Step 1: Discover candidate architectural floor elevations (solid arch floor with >=2 air above).
    // Check cheap `(is_opaque_cube || is_partial_roof_or_shell) && air above` BEFORE `is_tree_canopy_context`
    // so buried terrain/wall blocks never trigger 5x5x5 canopy neighborhood scans!
    let mut floor_hist: HashMap<i32, usize> = HashMap::new();
    let sample_step = if w * d > 36_000 { 2 } else { 1 };
    let mut z = oz0;
    while z <= oz1 {
        let mut x = ox0;
        while x <= ox1 {
            let Some(col) = world.chunks.get(&(x.div_euclid(16), z.div_euclid(16))) else {
                x += sample_step;
                continue;
            };
            if col.non_air == 0 {
                x += sample_step;
                continue;
            }
            let lx = x.rem_euclid(16) as usize;
            let lz = z.rem_euclid(16) as usize;
            let sy0 = oy0.div_euclid(16);
            let sy1 = (oy1 - 3).div_euclid(16);
            for (&sy, sec) in col.sections.range(sy0..=sy1) {
                if sec.non_air == 0 {
                    continue;
                }
                let base_y = sy * 16;
                let ly0 = (oy0 - base_y).clamp(0, 15) as usize;
                let ly1 = ((oy1 - 3) - base_y).clamp(0, 15) as usize;
                for ly in ly0..=ly1 {
                    let id = sec.get(lx, ly, lz);
                    if id == 0
                        || is_terrain_or_foliage(world, id)
                        || is_roof_top_decor_skip(world, id)
                        || !(is_opaque_cube(world, id) || is_partial_roof_or_shell(world, id))
                    {
                        continue;
                    }
                    let y = base_y + ly as i32;
                    if world.get_id(x, y + 1, z) == 0
                        && world.get_id(x, y + 2, z) == 0
                        && !is_tree_canopy_context(world, x, y, z)
                    {
                        *floor_hist.entry(y).or_insert(0) += 1;
                    }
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
    let [_qx0, qy0, _qz0, _qx1, qy1, _qz1] = q;

    // 1. Chunk-accelerated exact `stride = 1` architectural bounds & per-column top heightmap
    //    (zero empty-terrain scans, zero stride=2 parity drift even on 512x512 worlds!).
    let stride = 1i32;
    let (top_any, [ox0, oy0, oz0, ox1, oy1, oz1], non_air) = collect_arch_top_any(world, q);

    if non_air == 0 || ox0 > ox1 {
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
    //    and PARTIAL_BLOCK_SHELL_GAP! Iterates exact `top_any` columns at stride=1 (skips 100% of empty terrain!).
    for (&(xs, zs), &ta) in &top_any {
        if xs < ox0 + 2 || xs > ox1 - 2 || zs < oz0 + 2 || zs > oz1 - 2 {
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
                            let up_pos =
                                is_opaque_cube(
                                    world,
                                    world.get_id(xs + dx * 2, y + 2, zs + dz * 2),
                                ) || is_opaque_cube(world, world.get_id(xs + dx, y + 2, zs + dz));
                            let up_neg =
                                is_opaque_cube(
                                    world,
                                    world.get_id(xs - dx * 2, y + 2, zs - dz * 2),
                                ) || is_opaque_cube(world, world.get_id(xs - dx, y + 2, zs - dz));
                            if (up_pos ^ up_neg)
                                && !is_tree_canopy_context(world, xs, y, zs)
                                && let Some((edx, edz)) = escapes_horizontally(xs, y, zs)
                            {
                                // Confirm the opposite inward side actually opens into a roofed interior room
                                // (>=2 blocks unobstructed air into an interior chamber AND air drops below
                                // the wall-top elevation at step 1 or 2, NOT a 1-block-tall exterior shadow
                                // groove running sideways along a solid cornice wall!)
                                let in1_open =
                                    is_wind_passable(world, world.get_id(xs - edx, y, zs - edz));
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
                            let tp =
                                lookup_top_any(world, &top_any, xs + dx, zs + dz, qy0, qy1, stride);
                            let tn =
                                lookup_top_any(world, &top_any, xs - dx, zs - dz, qy0, qy1, stride);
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

    // Precompute per-column top architectural block height via chunk-accelerated exact `stride = 1`
    let (top_any, [ox0, oy0, oz0, ox1, oy1, oz1], non_air) =
        collect_arch_top_any(world, [xa, ya, za, xb, yb, zb]);
    if non_air == 0 || ox0 > ox1 {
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

    // 2. Surgically seal EAVE_OVERHANG_GAP + 1..2-block tier-setback WALL_CEILING_SEAM slits
    //    (matching `run_enclosure_audit` 1:1 across occupied `top_any` columns at stride=1!)
    if auto_seal_seams {
        let mut to_place: Vec<(i32, i32, i32)> = Vec::new();
        let mut placed_set: HashSet<(i32, i32, i32)> = HashSet::new();
        {
            let has_interior_cavity_seam = |x: i32, y: i32, z: i32| -> Option<i32> {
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

            // 2a. Seal EAVE_OVERHANG_GAP (exact 1:1 parity with `run_enclosure_audit`)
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
                        let path_open = (1..=3).all(|s| {
                            is_wind_passable(world, world.get_id(x - edx * s, y_gap, z - edz * s))
                        });
                        if path_open {
                            let ix = x - edx * 3;
                            let iz = z - edz * 3;
                            let ta_in = top_any.get(&(ix, iz)).copied().unwrap_or(i32::MIN);
                            if ta_in > y_gap + 1
                                && has_interior_cavity_seam(ix, ta_in, iz).is_some()
                            {
                                for yf in y_gap..ty {
                                    if world.get_id(x, yf, z) == 0 && placed_set.insert((x, yf, z))
                                    {
                                        to_place.push((x, yf, z));
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // 2b. Seal WALL_CEILING_SEAM slits directly over occupied `top_any` columns
            for (&(x, z), &ta) in &top_any {
                if x < ox0 + 2 || x > ox1 - 2 || z < oz0 + 2 || z > oz1 - 2 {
                    continue;
                }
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
                                let up_pos =
                                    is_opaque_cube(
                                        world,
                                        world.get_id(x + dx * 2, y + 2, z + dz * 2),
                                    ) || is_opaque_cube(world, world.get_id(x + dx, y + 2, z + dz));
                                let up_neg =
                                    is_opaque_cube(
                                        world,
                                        world.get_id(x - dx * 2, y + 2, z - dz * 2),
                                    ) || is_opaque_cube(world, world.get_id(x - dx, y + 2, z - dz));
                                if (up_pos ^ up_neg)
                                    && let Some((edx, edz)) = escapes_horizontally(x, y, z)
                                {
                                    let in1 =
                                        is_wind_passable(world, world.get_id(x - edx, y, z - edz));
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
        for (x, y, z) in to_place {
            world.set_id(x, y, z, seal_id);
            dirty.insert((x.div_euclid(16), z.div_euclid(16)));
            seam_sealed += 1;
        }
    }

    (roof_sealed, seam_sealed, dirty)
}
