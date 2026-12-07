use super::{is_foliage_or_decor, j_bool, j_f32, j_i32, j_str, terrain_ground_y};
use crate::arch_geom::derive_subblock_name;
use crate::palette::BlockShape;
use crate::world::World;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

#[inline]
fn set_blk(world: &mut World, x: i32, y: i32, z: i32, spec: &str) {
    if y < world.min_y_limit || y > world.max_y_limit {
        return;
    }
    let id = world.palette.get_or_insert(spec);
    world.set_id(x, y, z, id);
}

#[inline]
fn hash_2d(x: i32, z: i32, seed: u64) -> f32 {
    let mut h = (x as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (z as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ seed.wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 30;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    ((h >> 40) as f32) / ((1u32 << 24) as f32)
}

#[inline]
fn is_natural_terrain_block(base: &str) -> bool {
    matches!(
        base,
        "grass_block"
            | "dirt"
            | "coarse_dirt"
            | "rooted_dirt"
            | "podzol"
            | "mycelium"
            | "sand"
            | "red_sand"
            | "gravel"
            | "stone"
            | "deepslate"
            | "tuff"
            | "andesite"
            | "diorite"
            | "granite"
            | "snow_block"
            | "ice"
            | "packed_ice"
            | "blue_ice"
            | "mud"
            | "clay"
            | "moss_block"
            | "terracotta"
            | "netherrack"
            | "soul_sand"
            | "soul_soil"
            | "basalt"
            | "blackstone"
            | "end_stone"
            | "sandstone"
            | "red_sandstone"
            | "calcite"
            | "dripstone_block"
    )
}

fn parse_str_list(args: &Value, key: &str) -> Vec<String> {
    args.get(key)
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn catmull_rom_2d(p0: [f32; 2], p1: [f32; 2], p2: [f32; 2], p3: [f32; 2], u: f32) -> [f32; 2] {
    let u2 = u * u;
    let u3 = u2 * u;
    [
        0.5 * ((2.0 * p1[0])
            + (-p0[0] + p2[0]) * u
            + (2.0 * p0[0] - 5.0 * p1[0] + 4.0 * p2[0] - p3[0]) * u2
            + (-p0[0] + 3.0 * p1[0] - 3.0 * p2[0] + p3[0]) * u3),
        0.5 * ((2.0 * p1[1])
            + (-p0[1] + p2[1]) * u
            + (2.0 * p0[1] - 5.0 * p1[1] + 4.0 * p2[1] - p3[1]) * u2
            + (-p0[1] + 3.0 * p1[1] - 3.0 * p2[1] + p3[1]) * u3),
    ]
}

fn parse_waypoints(args: &Value) -> Vec<(i32, Option<i32>, i32)> {
    let mut out = Vec::new();
    if let Some(arr) = args
        .get("points")
        .or_else(|| args.get("waypoints"))
        .and_then(|v| v.as_array())
    {
        for item in arr.iter().take(32) {
            if let Some(a) = item.as_array() {
                if a.len() == 2 {
                    let x = a[0].as_i64().unwrap_or(0) as i32;
                    let z = a[1].as_i64().unwrap_or(0) as i32;
                    out.push((x, None, z));
                } else if a.len() >= 3 {
                    let x = a[0].as_i64().unwrap_or(0) as i32;
                    let y = a[1].as_i64().map(|v| v as i32);
                    let z = a[2].as_i64().unwrap_or(0) as i32;
                    out.push((x, y, z));
                }
            }
        }
    }
    if out.len() >= 2 {
        return out;
    }
    // Fallback shorthand: `from` + `to` OR `x0, z0, x1, z1`
    let parse_pt = |key: &str| -> Option<(i32, Option<i32>, i32)> {
        let a = args.get(key)?.as_array()?;
        if a.len() == 2 {
            Some((a[0].as_i64()? as i32, None, a[1].as_i64()? as i32))
        } else if a.len() >= 3 {
            Some((
                a[0].as_i64()? as i32,
                a[1].as_i64().map(|v| v as i32),
                a[2].as_i64()? as i32,
            ))
        } else {
            None
        }
    };
    if let (Some(a), Some(b)) = (parse_pt("from"), parse_pt("to")) {
        return vec![a, b];
    }
    if args.get("x0").is_some() && args.get("x1").is_some() {
        let x0 = j_i32(args, "x0", 0);
        let z0 = j_i32(args, "z0", 0);
        let x1 = j_i32(args, "x1", 20);
        let z1 = j_i32(args, "z1", 0);
        let y0 = args.get("y0").and_then(|v| v.as_i64()).map(|v| v as i32);
        let y1 = args.get("y1").and_then(|v| v.as_i64()).map(|v| v as i32);
        return vec![(x0, y0, z0), (x1, y1, z1)];
    }
    out
}

fn cardinal_facing(dx: f32, dz: f32) -> &'static str {
    if dx.abs() >= dz.abs() {
        if dx >= 0.0 { "east" } else { "west" }
    } else if dz >= 0.0 {
        "south"
    } else {
        "north"
    }
}

/// Universal Style-Agnostic Terrain-Adaptive Path / Stair / Arched-Bridge Connector (`kind="site_connector"`).
///
/// Connects arbitrary 2D/3D waypoints across any terrain:
/// - Smoothly follows gentle slopes with contoured paving and grounded cheek retaining walls
/// - Automatically inserts properly oriented stairs (`facing=...`) on every walkable elevation step
/// - Automatically spans water crossings and deep valleys/ravines with arched decks, grounded piers, and railings
/// - Clears overhanging foliage/obstacles to `clear_headroom` while respecting caller-chosen materials (zero style bias!)
pub fn build_site_connector(world: &mut World, args: &Value) -> Value {
    let waypoints = parse_waypoints(args);
    if waypoints.len() < 2 {
        return json!({
            "ok": false,
            "kind": "site_connector",
            "error": "site_connector requires at least 2 waypoints via 'points' ([[x,z], ...] or [[x,y,z], ...]) or 'from'/'to'"
        });
    }

    let width = j_i32(args, "width", 3).clamp(2, 12);
    let half_w = width / 2;
    let surface = j_str(args, "surface", j_str(args, "block", "stone_bricks")).to_string();
    let surface_alt = args
        .get("surface_alt")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let stair = args
        .get("stair")
        .or_else(|| args.get("stairs"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            derive_subblock_name(&surface, "stairs")
                .unwrap_or_else(|| "stone_brick_stairs".to_string())
        });
    let support = j_str(args, "support", j_str(args, "foundation", "cobblestone")).to_string();
    let bridge_deck = j_str(args, "bridge_deck", &surface).to_string();
    let railing = args
        .get("railing")
        .or_else(|| args.get("parapet"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| {
            derive_subblock_name(&support, "wall").unwrap_or_else(|| "stone_brick_wall".to_string())
        });
    let light_blk = args
        .get("light")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let clear_headroom = j_i32(args, "clear_headroom", 4).clamp(3, 8);
    let bridge_clearance = j_i32(args, "bridge_clearance", 3).clamp(2, 16);
    let pier_spacing = j_i32(args, "pier_spacing", 10).clamp(5, 20);
    let smooth_curve = j_bool(args, "smooth_curve", true);
    let connect_water = j_str(args, "connect_water", "bridge").to_lowercase();
    let seed = j_i32(args, "seed", 141) as u64;

    // Resolve each waypoint's anchor Y (explicit Y or live terrain surface)
    let mut wp_y: Vec<i32> = Vec::with_capacity(waypoints.len());
    let mut fallback_y = 64i32;
    for &(wx, oy, wz) in &waypoints {
        let y = match oy {
            Some(v) => v,
            None => terrain_ground_y(world, wx, wz, None)
                .map(|(gy, _)| gy)
                .unwrap_or(fallback_y),
        };
        fallback_y = y;
        wp_y.push(y);
    }

    // Sample centerline at fine sub-block steps and deduplicate to contiguous integer (x, z) path
    let mut center_pts: Vec<(i32, i32, f32)> = Vec::new(); // (x, z, interpolated_anchor_y)
    let n_seg = waypoints.len() - 1;
    let get_wp2 = |idx: isize| -> [f32; 2] {
        let i = idx.clamp(0, (waypoints.len() - 1) as isize) as usize;
        [waypoints[i].0 as f32, waypoints[i].2 as f32]
    };

    for seg in 0..n_seg {
        let p1 = get_wp2(seg as isize);
        let p2 = get_wp2((seg + 1) as isize);
        let seg_len = ((p2[0] - p1[0]).hypot(p2[1] - p1[1])).max(1.0);
        let steps = ((seg_len * 3.0).ceil() as usize).clamp(4, 600);
        let y_a = wp_y[seg] as f32;
        let y_b = wp_y[seg + 1] as f32;
        for s in 0..=steps {
            let u = s as f32 / steps as f32;
            let pt = if smooth_curve && waypoints.len() >= 3 {
                catmull_rom_2d(
                    get_wp2(seg as isize - 1),
                    p1,
                    p2,
                    get_wp2(seg as isize + 2),
                    u,
                )
            } else {
                [p1[0] + (p2[0] - p1[0]) * u, p1[1] + (p2[1] - p1[1]) * u]
            };
            let ix = pt[0].round() as i32;
            let iz = pt[1].round() as i32;
            let iy_hint = y_a + (y_b - y_a) * u;
            if center_pts
                .last()
                .map(|&(lx, lz, _)| lx != ix || lz != iz)
                .unwrap_or(true)
            {
                center_pts.push((ix, iz, iy_hint));
                if center_pts.len() >= 1200 {
                    break;
                }
            }
        }
        if center_pts.len() >= 1200 {
            break;
        }
    }

    let n = center_pts.len();
    if n < 2 {
        return json!({ "ok": false, "kind": "site_connector", "error": "Waypoints collapsed to fewer than 2 distinct blocks" });
    }

    // Sample underlying terrain & classify water/valley bridge spans
    let mut ground_y = vec![0i32; n];
    let mut is_water = vec![false; n];
    let mut is_void = vec![false; n];
    for i in 0..n {
        let (px, pz, y_hint) = center_pts[i];
        match terrain_ground_y(world, px, pz, None) {
            Some((gy, wat)) => {
                ground_y[i] = gy;
                is_water[i] = wat;
            }
            None => {
                ground_y[i] = y_hint.round() as i32;
                is_void[i] = true;
            }
        }
    }

    let mut is_bridge = vec![false; n];
    for i in 0..n {
        let hint_y = center_pts[i].2.round() as i32;
        if (is_water[i] && connect_water != "ford")
            || is_void[i]
            || (hint_y - ground_y[i] >= bridge_clearance)
        {
            is_bridge[i] = true;
        }
    }
    // Bridge interior smoothing: bridge 1-2 block tiny rock islets inside water/ravine spans cleanly
    for i in 1..(n - 1) {
        if !is_bridge[i] && is_bridge[i - 1] && is_bridge[i + 1] {
            is_bridge[i] = true;
        }
    }

    // Compute smooth walkable elevation profile `deck_y`
    let mut deck_y: Vec<i32> = (0..n)
        .map(|i| {
            if is_bridge[i] {
                let wy_min = if is_water[i] {
                    ground_y[i] + 2
                } else {
                    ground_y[i] + bridge_clearance
                };
                (center_pts[i].2.round() as i32).max(wy_min)
            } else {
                ground_y[i]
            }
        })
        .collect();

    // Smooth ground segments with 2 box-filter passes & enforce |Δy| <= 1 walkability
    for _ in 0..2 {
        let prev = deck_y.clone();
        for i in 1..(n - 1) {
            if !is_bridge[i] && !is_bridge[i - 1] && !is_bridge[i + 1] {
                deck_y[i] = ((prev[i - 1] + prev[i] * 2 + prev[i + 1]) as f32 / 4.0).round() as i32;
            }
        }
    }
    // Bridge parabolic crown camber across each contiguous bridge span
    let mut bridge_spans: Vec<(usize, usize)> = Vec::new();
    let mut i = 0usize;
    while i < n {
        if is_bridge[i] {
            let s0 = i;
            while i + 1 < n && is_bridge[i + 1] {
                i += 1;
            }
            let s1 = i;
            bridge_spans.push((s0, s1));
            let y_left = if s0 > 0 { deck_y[s0 - 1] } else { deck_y[s0] };
            let y_right = if s1 + 1 < n {
                deck_y[s1 + 1]
            } else {
                deck_y[s1]
            };
            let max_water = (s0..=s1)
                .filter(|&k| is_water[k])
                .map(|k| ground_y[k])
                .max();
            let span_len = (s1 - s0 + 1) as f32;
            let camber = ((span_len * 0.12).round() as i32)
                .max(bridge_clearance.saturating_sub(1))
                .clamp(1, 5);
            for (offset, y_slot) in deck_y[s0..=s1].iter_mut().enumerate() {
                let u = if s1 > s0 {
                    offset as f32 / (s1 - s0) as f32
                } else {
                    0.5
                };
                let lin = y_left as f32 + (y_right - y_left) as f32 * u;
                let arch = 4.0 * u * (1.0 - u) * camber as f32;
                let mut target = (lin + arch).round() as i32;
                if let Some(wy) = max_water {
                    target = target.max(wy + 2);
                }
                *y_slot = target;
            }
        }
        i += 1;
    }

    // Final walkability pass: clamp consecutive step jumps to <= 1 block
    for pass in 0..4 {
        if pass % 2 == 0 {
            for k in 1..n {
                if deck_y[k] > deck_y[k - 1] + 1 {
                    deck_y[k] = deck_y[k - 1] + 1;
                } else if deck_y[k] < deck_y[k - 1] - 1 {
                    deck_y[k] = deck_y[k - 1] - 1;
                }
            }
        } else {
            for k in (0..(n - 1)).rev() {
                if deck_y[k] > deck_y[k + 1] + 1 {
                    deck_y[k] = deck_y[k + 1] + 1;
                } else if deck_y[k] < deck_y[k + 1] - 1 {
                    deck_y[k] = deck_y[k + 1] - 1;
                }
            }
        }
    }

    // Track placed deck cells so stair transitions & railings never clobber the walkway itself
    let mut deck_cells: HashMap<(i32, i32), i32> = HashMap::new();
    let mut bridge_deck_cells: HashSet<(i32, i32)> = HashSet::new();
    let mut road_blocks = 0usize;
    let mut stair_blocks = 0usize;
    let mut pier_blocks = 0usize;
    let mut railing_blocks = 0usize;
    let mut min_y_walked = i32::MAX;
    let mut max_y_walked = i32::MIN;
    let mut max_grade: f32 = 0.0;

    // Pass 1: Clear headroom, lay deck/stairs, and ground cheek walls / bridge soffits
    for k in 0..n {
        let (px, pz, _) = center_pts[k];
        let py = deck_y[k];
        min_y_walked = min_y_walked.min(py);
        max_y_walked = max_y_walked.max(py);

        let (prev_x, prev_z, _) = center_pts[k.saturating_sub(1)];
        let (next_x, next_z, _) = center_pts[(k + 1).min(n - 1)];
        let tx = (next_x - prev_x) as f32;
        let tz = (next_z - prev_z) as f32;
        let tlen = tx.hypot(tz).max(1e-4);
        let nx = -tz / tlen;
        let nz = tx / tlen;

        // Detect climb direction for automatic stairs
        let dy_prev = if k > 0 { py - deck_y[k - 1] } else { 0 };
        let dy_next = if k + 1 < n { deck_y[k + 1] - py } else { 0 };
        let step_dist = if k > 0 {
            ((px - prev_x) as f32).hypot((pz - prev_z) as f32).max(1.0)
        } else {
            1.0
        };
        max_grade = max_grade.max((dy_prev.abs() as f32) / step_dist);

        let stair_spec: Option<String> = if dy_prev > 0 && dy_next >= 0 {
            let f = cardinal_facing((px - prev_x) as f32, (pz - prev_z) as f32);
            Some(format!("{}[facing={},half=bottom]", stair, f))
        } else if dy_next < 0 && dy_prev <= 0 && k + 1 < n {
            let f = cardinal_facing((px - next_x) as f32, (pz - next_z) as f32);
            Some(format!("{}[facing={},half=bottom]", stair, f))
        } else {
            None
        };

        for lat in -half_w..=half_w {
            let wx = (px as f32 + nx * lat as f32).round() as i32;
            let wz = (pz as f32 + nz * lat as f32).round() as i32;

            // Clear headroom above deck
            for cy in (py + 1)..=(py + clear_headroom) {
                if !deck_cells
                    .get(&(wx, wz))
                    .map(|&dy| dy >= cy)
                    .unwrap_or(false)
                {
                    set_blk(world, wx, cy, wz, "air");
                }
            }

            if is_bridge[k] {
                if let Some(ref st) = stair_spec {
                    set_blk(world, wx, py, wz, st);
                    set_blk(world, wx, py - 1, wz, &support);
                    stair_blocks += 1;
                } else {
                    set_blk(world, wx, py, wz, &bridge_deck);
                    set_blk(world, wx, py - 1, wz, &support);
                    road_blocks += 1;
                }
                bridge_deck_cells.insert((wx, wz));
            } else {
                let use_alt = surface_alt
                    .as_deref()
                    .filter(|_| hash_2d(wx, wz, seed) < 0.28);
                if let Some(ref st) = stair_spec {
                    set_blk(world, wx, py, wz, st);
                    set_blk(world, wx, py - 1, wz, &support);
                    stair_blocks += 1;
                } else {
                    set_blk(world, wx, py, wz, use_alt.unwrap_or(&surface));
                    road_blocks += 1;
                }
                // Ground exposed side-slopes down to real terrain (zero floating paths!)
                for dy in 1..=20i32 {
                    let sy = py - dy;
                    if sy < world.min_y_limit {
                        break;
                    }
                    let below = world.get_id(wx, sy, wz);
                    if below != 0 {
                        let vis = world.palette.vis(below);
                        if vis.is_full_cube && !vis.is_water && !is_foliage_or_decor(&vis.base_name)
                        {
                            break;
                        }
                    }
                    set_blk(world, wx, sy, wz, &support);
                    pier_blocks += 1;
                }
            }
            deck_cells.insert((wx, wz), py);
        }
    }

    // Pass 2: Bridge piers grounded to riverbed/valley floor + parabolic arch ribs + outer railings & lights
    for &(s0, s1) in &bridge_spans {
        let span_len = s1 - s0 + 1;
        for k in s0..=s1 {
            let (px, pz, _) = center_pts[k];
            let py = deck_y[k];
            let (prev_x, prev_z, _) = center_pts[k.saturating_sub(1)];
            let (next_x, next_z, _) = center_pts[(k + 1).min(n - 1)];
            let tx = (next_x - prev_x) as f32;
            let tz = (next_z - prev_z) as f32;
            let tlen = tx.hypot(tz).max(1e-4);
            let nx = -tz / tlen;
            let nz = tx / tlen;

            let offset = k - s0;
            let is_pier_step = offset == 0
                || k == s1
                || (span_len >= pier_spacing as usize + 2 && offset % (pier_spacing as usize) == 0);

            if is_pier_step {
                for &edge_lat in &[-half_w, half_w] {
                    let wx = (px as f32 + nx * edge_lat as f32).round() as i32;
                    let wz = (pz as f32 + nz * edge_lat as f32).round() as i32;
                    for dy in 1..=48i32 {
                        let sy = py - dy;
                        if sy < world.min_y_limit {
                            break;
                        }
                        let cur = world.get_id(wx, sy, wz);
                        if cur != 0 {
                            let vis = world.palette.vis(cur);
                            if vis.is_full_cube
                                && !vis.is_water
                                && !is_foliage_or_decor(&vis.base_name)
                            {
                                break;
                            }
                        }
                        set_blk(world, wx, sy, wz, &support);
                        pier_blocks += 1;
                    }
                }
            } else {
                // Parabolic under-arch ribs curving downward toward piers
                let local_mod = (offset as i32) % pier_spacing;
                let u_arch = (local_mod as f32) / (pier_spacing as f32);
                let rib_drop = ((1.0 - 4.0 * u_arch * (1.0 - u_arch)) * 3.0).round() as i32;
                if rib_drop > 0 {
                    for &edge_lat in &[-half_w, half_w] {
                        let wx = (px as f32 + nx * edge_lat as f32).round() as i32;
                        let wz = (pz as f32 + nz * edge_lat as f32).round() as i32;
                        for dy in 1..=rib_drop {
                            set_blk(world, wx, py - 1 - dy, wz, &support);
                            pier_blocks += 1;
                        }
                    }
                }
            }

            // Outer parapets / railings on bridges (never blocking interior deck!)
            if !railing.is_empty() {
                for &edge_lat in &[-(half_w + 1), half_w + 1] {
                    let wx = (px as f32 + nx * edge_lat as f32).round() as i32;
                    let wz = (pz as f32 + nz * edge_lat as f32).round() as i32;
                    if deck_cells.contains_key(&(wx, wz)) {
                        continue;
                    }
                    set_blk(world, wx, py, wz, &support);
                    set_blk(world, wx, py + 1, wz, &railing);
                    railing_blocks += 1;
                    if let Some(ref lb) = light_blk
                        && offset % 6 == 0
                    {
                        set_blk(world, wx, py + 2, wz, lb);
                    }
                }
            }
        }
    }

    // Optional road-side lights on non-bridge segments if caller explicitly passed `light`
    if let Some(ref lb) = light_blk {
        for k in (0..n).step_by(8) {
            if is_bridge[k] {
                continue;
            }
            let (px, pz, _) = center_pts[k];
            let py = deck_y[k];
            let (prev_x, prev_z, _) = center_pts[k.saturating_sub(1)];
            let (next_x, next_z, _) = center_pts[(k + 1).min(n - 1)];
            let tx = (next_x - prev_x) as f32;
            let tz = (next_z - prev_z) as f32;
            let tlen = tx.hypot(tz).max(1e-4);
            let nx = -tz / tlen;
            let nz = tx / tlen;
            let side = if (k / 8) % 2 == 0 {
                half_w + 1
            } else {
                -(half_w + 1)
            };
            let wx = (px as f32 + nx * side as f32).round() as i32;
            let wz = (pz as f32 + nz * side as f32).round() as i32;
            if !deck_cells.contains_key(&(wx, wz)) {
                set_blk(world, wx, py, wz, &support);
                if !railing.is_empty() {
                    set_blk(world, wx, py + 1, wz, &railing);
                    set_blk(world, wx, py + 2, wz, lb);
                } else {
                    set_blk(world, wx, py + 1, wz, lb);
                }
            }
        }
    }

    json!({
        "ok": true,
        "kind": "site_connector",
        "waypoints": waypoints.len(),
        "centerline_steps": n,
        "width": width,
        "road_blocks": road_blocks,
        "stair_blocks": stair_blocks,
        "bridge_spans": bridge_spans.len(),
        "bridge_deck_cells": bridge_deck_cells.len(),
        "pier_and_retaining_blocks": pier_blocks,
        "railing_blocks": railing_blocks,
        "max_grade": (max_grade * 100.0).round() / 100.0,
        "elevation_range": [min_y_walked, max_y_walked]
    })
}

/// Universal Style-Agnostic Cut-and-Fill Slope Grading & Multi-Tier Terracing (`kind="terrain_grade"`).
///
/// Smoothly grades a building/plaza footprint into surrounding sloping terrain using cosine-eased
/// cut-and-fill ramps (`mode="smooth_ramp"`) or stepped retaining terraces (`mode="terraced"`),
/// eliminating abrupt vertical dirt scars or floating plinth corners in ANY biome or genre.
pub fn build_terrain_grade(world: &mut World, args: &Value) -> Value {
    let (x0, z0, x1, z1) = if let Some(fp) = args.get("footprint").and_then(|v| v.as_array())
        && fp.len() == 4
    {
        let ax0 = fp[0].as_i64().unwrap_or(-8) as i32;
        let az0 = fp[1].as_i64().unwrap_or(-8) as i32;
        let ax1 = fp[2].as_i64().unwrap_or(8) as i32;
        let az1 = fp[3].as_i64().unwrap_or(8) as i32;
        (ax0.min(ax1), az0.min(az1), ax0.max(ax1), az0.max(az1))
    } else if args.get("x0").is_some() && args.get("x1").is_some() {
        let ax0 = j_i32(args, "x0", -8);
        let ax1 = j_i32(args, "x1", 8);
        let az0 = j_i32(args, "z0", -8);
        let az1 = j_i32(args, "z1", 8);
        (ax0.min(ax1), az0.min(az1), ax0.max(ax1), az0.max(az1))
    } else {
        let cx = j_i32(args, "cx", j_i32(args, "x", 0));
        let cz = j_i32(args, "cz", j_i32(args, "z", 0));
        let rx = args
            .get("rx")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32)
            .unwrap_or_else(|| (j_i32(args, "w", 16) / 2).max(2))
            .clamp(2, 96);
        let rz = args
            .get("rz")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32)
            .unwrap_or_else(|| (j_i32(args, "d", 16) / 2).max(2))
            .clamp(2, 96);
        (cx - rx, cz - rz, cx + rx, cz + rz)
    };

    let blend_radius = j_i32(args, "blend_radius", 8).clamp(2, 32);
    let mode = j_str(args, "mode", "smooth_ramp").to_lowercase();
    let step_height = j_i32(args, "step_height", 3).clamp(2, 6);
    let surface = j_str(args, "surface", "grass_block").to_string();
    let subsurface = j_str(args, "subsurface", "dirt").to_string();
    let rock = j_str(args, "rock", "stone").to_string();
    let retaining = j_str(args, "retaining", "stone_bricks").to_string();
    let water_y = args
        .get("water_y")
        .and_then(|v| v.as_i64())
        .map(|v| v as i32);

    let bx0 = x0 - blend_radius;
    let bx1 = x1 + blend_radius;
    let bz0 = z0 - blend_radius;
    let bz1 = z1 + blend_radius;
    let span_x = (bx1 - bx0 + 1).clamp(1, 256) as usize;
    let span_z = (bz1 - bz0 + 1).clamp(1, 256) as usize;

    // Sample existing ground heights across [bx0..=bx1, bz0..=bz1]
    let mut orig_h = vec![None::<(i32, bool)>; span_x * span_z];
    let mut fp_samples: Vec<i32> = Vec::new();
    for dz in 0..span_z {
        let wz = bz0 + dz as i32;
        for dx in 0..span_x {
            let wx = bx0 + dx as i32;
            let sample = terrain_ground_y(world, wx, wz, None);
            orig_h[dz * span_x + dx] = sample;
            if wx >= x0
                && wx <= x1
                && wz >= z0
                && wz <= z1
                && let Some((gy, false)) = sample
            {
                fp_samples.push(gy);
            }
        }
    }

    let target_y = args
        .get("target_y")
        .or_else(|| args.get("y"))
        .and_then(|v| v.as_i64())
        .map(|v| v as i32)
        .unwrap_or_else(|| {
            if fp_samples.is_empty() {
                64
            } else {
                fp_samples.sort_unstable();
                fp_samples[fp_samples.len() / 2]
            }
        });

    let mut new_h = vec![target_y; span_x * span_z];
    for dz in 0..span_z {
        let wz = bz0 + dz as i32;
        for dx in 0..span_x {
            let wx = bx0 + dx as i32;
            let idx = dz * span_x + dx;
            let orig_y = orig_h[idx].map(|(y, _)| y).unwrap_or(target_y);
            let ox = if wx < x0 {
                x0 - wx
            } else if wx > x1 {
                wx - x1
            } else {
                0
            };
            let oz = if wz < z0 {
                z0 - wz
            } else if wz > z1 {
                wz - z1
            } else {
                0
            };
            let dist = ((ox * ox + oz * oz) as f32).sqrt();
            if dist <= 0.001 {
                new_h[idx] = target_y;
            } else if dist >= blend_radius as f32 {
                new_h[idx] = orig_y;
            } else {
                let u = (dist / blend_radius as f32).clamp(0.0, 1.0);
                let w_cos = 0.5 * (1.0 + (std::f32::consts::PI * u).cos());
                let smooth_y =
                    (orig_y as f32 * (1.0 - w_cos) + target_y as f32 * w_cos).round() as i32;
                new_h[idx] = if mode == "terraced" || mode == "terrace" {
                    let delta = smooth_y - orig_y;
                    if delta.abs() >= step_height {
                        let steps = (delta as f32 / step_height as f32).round() as i32;
                        orig_y + steps * step_height
                    } else {
                        smooth_y
                    }
                } else {
                    smooth_y
                };
            }
        }
    }

    let mut cut_columns = 0usize;
    let mut fill_columns = 0usize;
    let mut retaining_blocks = 0usize;

    for dz in 0..span_z {
        let wz = bz0 + dz as i32;
        for dx in 0..span_x {
            let wx = bx0 + dx as i32;
            let idx = dz * span_x + dx;
            let Some((orig_y, orig_water)) = orig_h[idx] else {
                continue;
            };
            let ny = new_h[idx].clamp(world.min_y_limit + 2, world.max_y_limit - 4);
            if ny == orig_y && !orig_water {
                continue;
            }
            if ny < orig_y {
                cut_columns += 1;
                for y in (ny + 1)..=(orig_y + 4).min(world.max_y_limit) {
                    let fill_air_or_water = if let Some(wy) = water_y
                        && y <= wy
                    {
                        "water"
                    } else {
                        "air"
                    };
                    set_blk(world, wx, y, wz, fill_air_or_water);
                }
                set_blk(world, wx, ny, wz, &surface);
                if ny > world.min_y_limit + 1 {
                    set_blk(world, wx, ny - 1, wz, &subsurface);
                }
            } else if ny > orig_y {
                fill_columns += 1;
                let max_neigh_drop = [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)]
                    .iter()
                    .filter_map(|&(ndx, ndz)| {
                        let nx = dx as isize + ndx;
                        let nz = dz as isize + ndz;
                        if nx >= 0 && nx < span_x as isize && nz >= 0 && nz < span_z as isize {
                            Some(ny - new_h[(nz as usize) * span_x + (nx as usize)])
                        } else {
                            None
                        }
                    })
                    .max()
                    .unwrap_or(0);
                let is_retaining_riser =
                    (mode == "terraced" || mode == "terrace") && max_neigh_drop >= 2;
                for y in orig_y..=ny {
                    if is_retaining_riser && y > ny - max_neigh_drop {
                        set_blk(world, wx, y, wz, &retaining);
                        retaining_blocks += 1;
                    } else if y == ny {
                        set_blk(world, wx, y, wz, &surface);
                    } else if y >= ny - 2 {
                        set_blk(world, wx, y, wz, &subsurface);
                    } else {
                        set_blk(world, wx, y, wz, &rock);
                    }
                }
            }
        }
    }

    json!({
        "ok": true,
        "kind": "terrain_grade",
        "mode": mode,
        "footprint": [x0, z0, x1, z1],
        "target_y": target_y,
        "blend_radius": blend_radius,
        "cut_columns": cut_columns,
        "fill_columns": fill_columns,
        "retaining_blocks": retaining_blocks
    })
}

/// Universal Material-Driven Environmental Seam Blender (`kind="seam_blend"`).
///
/// Zero style templates: blends the 3 universal physical junctions across ANY biome or architectural genre
/// using caller-specified block palettes:
/// 1. **Waterline Seam** (`waterline_blocks`): organic tide/moisture weathering band above `water_y`.
/// 2. **Structure-to-Terrain Base Seam** (`base_transition_blocks` + `ground_scatter_blocks`): fuses
///    wall bases into natural terrain with bottom-course weathering & strictly grounded scatter.
/// 3. **Ledge / Drop-off Lip Seam** (`ledge_overhang_blocks`): drapes edge accents along steep drops.
pub fn build_seam_blend(world: &mut World, args: &Value) -> Value {
    let bounds = if let Some(b) = args.get("bounds").and_then(|v| v.as_array())
        && b.len() == 6
    {
        let x0 = b[0].as_i64().unwrap_or(0) as i32;
        let y0 = b[1].as_i64().unwrap_or(0) as i32;
        let z0 = b[2].as_i64().unwrap_or(0) as i32;
        let x1 = b[3].as_i64().unwrap_or(0) as i32;
        let y1 = b[4].as_i64().unwrap_or(0) as i32;
        let z1 = b[5].as_i64().unwrap_or(0) as i32;
        [
            x0.min(x1),
            y0.min(y1),
            z0.min(z1),
            x0.max(x1),
            y0.max(y1),
            z0.max(z1),
        ]
    } else if let Some(occ) = world.occupied_bounds() {
        occ
    } else {
        return json!({ "ok": false, "kind": "seam_blend", "error": "World is empty and no bounds provided" });
    };

    let [ox0, oy0, oz0, ox1, oy1, oz1] = bounds;
    let density = j_f32(args, "density", 0.45).clamp(0.05, 1.0);
    let waterline_band = j_i32(args, "waterline_band", 2).clamp(1, 5);
    let base_band = j_i32(args, "base_band", 2).clamp(1, 4);
    let seed = j_i32(args, "seed", 701) as u64;

    let waterline_blocks = parse_str_list(args, "waterline_blocks");
    let base_transition_blocks = parse_str_list(args, "base_transition_blocks");
    let ground_scatter_blocks = parse_str_list(args, "ground_scatter_blocks");
    let ledge_overhang_blocks = parse_str_list(args, "ledge_overhang_blocks");

    if waterline_blocks.is_empty()
        && base_transition_blocks.is_empty()
        && ground_scatter_blocks.is_empty()
        && ledge_overhang_blocks.is_empty()
    {
        return json!({
            "ok": false,
            "kind": "seam_blend",
            "error": "Provide at least one palette list: waterline_blocks, base_transition_blocks, ground_scatter_blocks, or ledge_overhang_blocks"
        });
    }

    // Collect water positions & auto-detect water_y inside bounds
    let cx0 = ox0.div_euclid(16);
    let cx1 = ox1.div_euclid(16);
    let cz0 = oz0.div_euclid(16);
    let cz1 = oz1.div_euclid(16);
    let sy0 = oy0.div_euclid(16);
    let sy1 = oy1.div_euclid(16);

    let mut detected_water_y: Option<i32> = None;
    let mut water_xz: HashSet<(i32, i32)> = HashSet::new();
    let mut scanned = 0usize;
    const MAX_SCAN: usize = 1_500_000;

    'scan_water: for (&(cx, cz), col) in &world.chunks {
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
                        let id = sec.get(lx, ly, lz);
                        if id == 0 {
                            continue;
                        }
                        scanned += 1;
                        if scanned > MAX_SCAN {
                            break 'scan_water;
                        }
                        if world.palette.vis(id).is_water {
                            detected_water_y = Some(detected_water_y.map_or(wy, |m| m.max(wy)));
                            water_xz.insert((wx, wz));
                        }
                    }
                }
            }
        }
    }

    let eff_water_y = args
        .get("water_y")
        .and_then(|v| v.as_i64())
        .map(|v| v as i32)
        .or(detected_water_y);

    // Collect candidate edits first so mutating world never interferes with neighborhood detection!
    let mut waterline_edits: Vec<(i32, i32, i32, String)> = Vec::new();
    let mut base_edits: Vec<(i32, i32, i32, String)> = Vec::new();
    let mut scatter_edits: Vec<(i32, i32, i32, String)> = Vec::new();
    let mut ledge_edits: Vec<(i32, i32, i32, String)> = Vec::new();
    let mut scatter_taken: HashSet<(i32, i32, i32)> = HashSet::new();

    let pick_blk = |list: &[String], x: i32, y: i32, z: i32, salt: u64| -> String {
        let h = hash_2d(x.wrapping_add(y * 17), z.wrapping_sub(y * 13), seed ^ salt);
        let idx = ((h * list.len() as f32).floor() as usize).min(list.len() - 1);
        list[idx].clone()
    };

    let mut scanned2 = 0usize;
    'scan_seams: for (&(cx, cz), col) in &world.chunks {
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
                        let id = sec.get(lx, ly, lz);
                        if id == 0 {
                            continue;
                        }
                        scanned2 += 1;
                        if scanned2 > MAX_SCAN {
                            break 'scan_seams;
                        }
                        let vis = world.palette.vis(id);
                        if vis.shape != BlockShape::FullCube
                            || vis.transparent
                            || vis.is_water
                            || vis.emissive
                        {
                            continue;
                        }
                        let is_nat = is_natural_terrain_block(&vis.base_name);

                        // Check 4-horizontal air/water exposure
                        let mut exposed_air_dirs: Vec<(i32, i32)> = Vec::new();
                        let mut near_natural = false;
                        for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                            let nid = world.get_id(wx + dx, wy, wz + dz);
                            if nid == 0 {
                                exposed_air_dirs.push((dx, dz));
                            } else {
                                let nv = world.palette.vis(nid);
                                if is_natural_terrain_block(&nv.base_name) {
                                    near_natural = true;
                                }
                            }
                            if !is_nat {
                                let diag_down = world.get_id(wx + dx, wy - 1, wz + dz);
                                if diag_down != 0
                                    && is_natural_terrain_block(
                                        &world.palette.vis(diag_down).base_name,
                                    )
                                {
                                    near_natural = true;
                                }
                            }
                        }
                        if exposed_air_dirs.is_empty() && world.get_id(wx, wy + 1, wz) != 0 {
                            continue;
                        }

                        // 1. Waterline Seam
                        if !waterline_blocks.is_empty()
                            && let Some(w_y) = eff_water_y
                            && wy >= w_y - 1
                            && wy <= w_y + waterline_band
                        {
                            let near_w = (-2..=2).any(|dx| {
                                (-2..=2).any(|dz| water_xz.contains(&(wx + dx, wz + dz)))
                            });
                            if near_w {
                                let tide_jitter = if hash_2d(wx, wz, seed ^ 0x11) < 0.45 {
                                    1
                                } else {
                                    0
                                };
                                let h_above = (wy - w_y).max(0);
                                let prob = density
                                    * (1.0
                                        - (h_above as f32)
                                            / ((waterline_band + 1 + tide_jitter) as f32))
                                        .clamp(0.18, 1.0);
                                if hash_2d(wx ^ (wy * 31), wz, seed ^ 0x22) < prob {
                                    waterline_edits.push((
                                        wx,
                                        wy,
                                        wz,
                                        pick_blk(&waterline_blocks, wx, wy, wz, 0x33),
                                    ));
                                    continue;
                                }
                            }
                        }

                        // 2. Structure-to-Terrain Base Seam (architectural blocks meeting natural ground!)
                        if !is_nat && near_natural && !exposed_air_dirs.is_empty() {
                            if !base_transition_blocks.is_empty()
                                && hash_2d(wx ^ (wy * 19), wz, seed ^ 0x44) < density * 0.85
                            {
                                base_edits.push((
                                    wx,
                                    wy,
                                    wz,
                                    pick_blk(&base_transition_blocks, wx, wy, wz, 0x55),
                                ));
                                // Optionally taper 1 block upward if base_band >= 2
                                if base_band >= 2 {
                                    let up_id = world.get_id(wx, wy + 1, wz);
                                    if up_id != 0 {
                                        let uv = world.palette.vis(up_id);
                                        if uv.shape == BlockShape::FullCube
                                            && !uv.transparent
                                            && !uv.emissive
                                            && !is_natural_terrain_block(&uv.base_name)
                                            && hash_2d(wx, wz ^ ((wy + 1) * 13), seed ^ 0x66)
                                                < density * 0.42
                                        {
                                            base_edits.push((
                                                wx,
                                                wy + 1,
                                                wz,
                                                pick_blk(
                                                    &base_transition_blocks,
                                                    wx,
                                                    wy + 1,
                                                    wz,
                                                    0x77,
                                                ),
                                            ));
                                        }
                                    }
                                }
                            }
                            if !ground_scatter_blocks.is_empty() {
                                for &(dx, dz) in &exposed_air_dirs {
                                    let sx = wx + dx;
                                    let sz = wz + dz;
                                    let below_id = world.get_id(sx, wy - 1, sz);
                                    if below_id == 0 {
                                        continue;
                                    }
                                    let bv = world.palette.vis(below_id);
                                    let valid_support = bv.shape == BlockShape::FullCube
                                        || bv.shape == BlockShape::SlabTop;
                                    if valid_support
                                        && !bv.is_water
                                        && world.get_id(sx, wy, sz) == 0
                                        && scatter_taken.insert((sx, wy, sz))
                                        && hash_2d(sx, sz, seed ^ 0x88) < density * 0.65
                                    {
                                        scatter_edits.push((
                                            sx,
                                            wy,
                                            sz,
                                            pick_blk(&ground_scatter_blocks, sx, wy, sz, 0x99),
                                        ));
                                    }
                                }
                            }
                        }

                        // 3. Ledge / Drop-off Lip Seam (exposed top rim overlooking >=3 block drop)
                        if !ledge_overhang_blocks.is_empty()
                            && world.get_id(wx, wy + 1, wz) == 0
                            && !exposed_air_dirs.is_empty()
                        {
                            for &(dx, dz) in &exposed_air_dirs {
                                let ox = wx + dx;
                                let oz = wz + dz;
                                let clear_drop = (0..=3).all(|d| world.get_id(ox, wy - d, oz) == 0);
                                if clear_drop && hash_2d(ox, oz, seed ^ 0xAA) < density * 0.55 {
                                    let raw_spec =
                                        pick_blk(&ledge_overhang_blocks, ox, wy, oz, 0xBB);
                                    let len = 1
                                        + ((hash_2d(ox ^ 7, oz ^ 13, seed ^ 0xCC) * 3.0) as i32)
                                            .min(2);
                                    let final_spec =
                                        if raw_spec == "vine" || raw_spec == "minecraft:vine" {
                                            // Attach vine facing back toward the solid ledge block!
                                            let prop = match (dx, dz) {
                                                (1, 0) => "west=true",
                                                (-1, 0) => "east=true",
                                                (0, 1) => "north=true",
                                                _ => "south=true",
                                            };
                                            format!("vine[{}]", prop)
                                        } else {
                                            raw_spec
                                        };
                                    for d in 0..len {
                                        let hy = wy - d;
                                        if world.get_id(ox, hy, oz) == 0 {
                                            ledge_edits.push((ox, hy, oz, final_spec.clone()));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    for (x, y, z, spec) in &waterline_edits {
        set_blk(world, *x, *y, *z, spec);
    }
    for (x, y, z, spec) in &base_edits {
        set_blk(world, *x, *y, *z, spec);
    }
    for (x, y, z, spec) in &scatter_edits {
        set_blk(world, *x, *y, *z, spec);
    }
    for (x, y, z, spec) in &ledge_edits {
        set_blk(world, *x, *y, *z, spec);
    }

    json!({
        "ok": true,
        "kind": "seam_blend",
        "bounds": bounds,
        "detected_water_y": eff_water_y,
        "waterline_blended": waterline_edits.len(),
        "base_seam_blended": base_edits.len(),
        "ground_scatter_placed": scatter_edits.len(),
        "ledge_overhang_placed": ledge_edits.len()
    })
}
