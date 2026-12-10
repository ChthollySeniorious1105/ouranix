use super::interior::parse_bounds_from_args;
use super::*;

// ============================================================================
// 3. GENERAL-PURPOSE INTERIOR STRUCTURAL SOLVER (FLOORS / COLUMNS / STAIRS / TRUSSES)
// ============================================================================

/// Detect 2D interior footprint cells strictly enclosed by existing solid walls at height band `[y_lo..=y_hi]`.
/// Falls back to inner inset of bounds if no enclosure walls exist yet!
pub(super) fn detect_interior_footprint(
    world: &World,
    x0: i32,
    z0: i32,
    x1: i32,
    z1: i32,
    y_lo: i32,
    y_hi: i32,
) -> HashSet<(i32, i32)> {
    let w = (x1 - x0 + 1) as usize;
    let d = (z1 - z0 + 1) as usize;
    if w < 3 || d < 3 {
        return HashSet::new();
    }
    // A column `(x, z)` counts as a wall barrier if at least 1 solid non-air block exists in `[y_lo..=y_hi]`
    let mut blocked = vec![false; w * d];
    let mut wall_count = 0usize;
    for lz in 0..d {
        for lx in 0..w {
            let wx = x0 + lx as i32;
            let wz = z0 + lz as i32;
            let mut is_wall = false;
            for wy in y_lo..=y_hi {
                let id = world.get_id(wx, wy, wz);
                if id != 0 && !world.palette.vis(id).is_water {
                    is_wall = true;
                    break;
                }
            }
            if is_wall {
                blocked[lz * w + lx] = true;
                wall_count += 1;
            }
        }
    }

    // Flood-fill exterior from the outer perimeter of the query box
    let mut exterior = vec![false; w * d];
    let mut q: VecDeque<(usize, usize)> = VecDeque::new();
    for lx in 0..w {
        for lz in [0, d - 1] {
            if !blocked[lz * w + lx] && !exterior[lz * w + lx] {
                exterior[lz * w + lx] = true;
                q.push_back((lx, lz));
            }
        }
    }
    for lz in 0..d {
        for lx in [0, w - 1] {
            if !blocked[lz * w + lx] && !exterior[lz * w + lx] {
                exterior[lz * w + lx] = true;
                q.push_back((lx, lz));
            }
        }
    }
    while let Some((lx, lz)) = q.pop_front() {
        for (dx, dz) in [(1isize, 0), (-1, 0), (0, 1), (0, -1)] {
            let nx = lx as isize + dx;
            let nz = lz as isize + dz;
            if nx >= 0 && nx < w as isize && nz >= 0 && nz < d as isize {
                let ux = nx as usize;
                let uz = nz as usize;
                let idx = uz * w + ux;
                if !blocked[idx] && !exterior[idx] {
                    exterior[idx] = true;
                    q.push_back((ux, uz));
                }
            }
        }
    }

    let mut interior = HashSet::new();
    for lz in 0..d {
        for lx in 0..w {
            let idx = lz * w + lx;
            if !blocked[idx] && !exterior[idx] {
                interior.insert((x0 + lx as i32, z0 + lz as i32));
            }
        }
    }

    // If user called on an open box or unenclosed shell (interior empty or open doorways leaked flood-fill),
    // compute wall bounding box inside `[x0..=x1, z0..=z1]` and return its safe inset!
    if interior.len() < 9 && wall_count < (w + d) {
        for wz in (z0 + 1)..=(z1 - 1) {
            for wx in (x0 + 1)..=(x1 - 1) {
                interior.insert((wx, wz));
            }
        }
    } else if interior.len() < 9 {
        // Enclosure likely had wide open doorways: seal 1..3-block doorway gaps along wall perimeter cleanly via scanline interior test!
        for lz in 1..(d - 1) {
            let mut min_w = None;
            let mut max_w = None;
            for lx in 0..w {
                if blocked[lz * w + lx] {
                    if min_w.is_none() {
                        min_w = Some(lx);
                    }
                    max_w = Some(lx);
                }
            }
            if let (Some(a), Some(b)) = (min_w, max_w) {
                for lx in (a + 1)..b {
                    if !blocked[lz * w + lx] {
                        interior.insert((x0 + lx as i32, z0 + lz as i32));
                    }
                }
            }
        }
    }
    interior
}

/// Build a headroom-verified (`>= 3` air above every tread, `<= 0.5`-block smooth step-up)
/// Spiral, Switchback (Double-Run), or Straight Grand Staircase connecting `y_start -> y_end`.
pub fn build_interior_staircase(world: &mut World, args: &Value) {
    let _ = build_interior_staircase_with_report(world, args);
}

fn is_protected_stair_target(world: &World, x: i32, y: i32, z: i32) -> bool {
    let id = world.get_id(x, y, z);
    if id == 0 {
        return false;
    }
    let vis = world.palette.vis(id);
    let bn = vis.base_name.as_str();
    if bn.contains("glass")
        || bn.ends_with("_pane")
        || bn.ends_with("_door")
        || bn == "lantern"
        || bn == "soul_lantern"
        || bn.contains("torch")
        || bn.ends_with("_lamp")
        || bn == "glowstone"
        || bn == "sea_lantern"
        || bn == "shroomlight"
        || bn == "end_rod"
    {
        return true;
    }
    // Protect exterior-facing full-cube perimeter walls (open sky within 1..=3 blocks outside)
    if vis.shape == crate::palette::BlockShape::FullCube {
        for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let mut clear_out = true;
            for step in 1..=3 {
                if world.get_id(x + dx * step, y, z + dz * step) != 0 {
                    clear_out = false;
                    break;
                }
            }
            if clear_out {
                let ox = x + dx * 3;
                let oz = z + dz * 3;
                let top_y = (y + 24).min(world.max_y_limit);
                let mut open_sky = true;
                for yy in (y + 2)..=top_y {
                    if world.get_id(ox, yy, oz) != 0 {
                        open_sky = false;
                        break;
                    }
                }
                if open_sky {
                    return true;
                }
            }
        }
    }
    false
}

/// Build a headroom-verified interior staircase and return an itemized carve/protection report
/// (`carved_block_count`, `carved_blocks`, `protected_blocks_skipped`, `warnings`).
pub fn build_interior_staircase_with_report(world: &mut World, args: &Value) -> Value {
    let cx = j_i32(args, "cx", 0);
    let cz = j_i32(args, "cz", 0);
    let y_start = j_i32(args, "y_start", resolve_y(world, args, "y", cx, cz, 64));
    let y_end = j_i32(args, "y_end", y_start + j_i32(args, "rise", 6)).max(y_start + 1);
    let stair_type = j_str(args, "stair_type", "spiral").to_lowercase();
    let width = j_i32(args, "width", 2).clamp(1, 5);
    let radius = j_i32(args, "radius", 3).clamp(2, 6);
    let headroom = j_i32(args, "headroom", 3).clamp(3, 6);
    let facing = j_str(args, "facing", "north").to_lowercase();
    let protect_exterior = j_bool(args, "protect_exterior", true);
    let force_carve = j_bool(args, "force_carve", false);
    let guard_exterior = protect_exterior && !force_carve;

    let step_base = j_str(args, "step_block", j_str(args, "block", "oak_planks"));
    let slab_name = args
        .get("step_slab")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .or_else(|| derive_subblock_name(step_base, "slab"))
        .unwrap_or_else(|| "oak_slab".to_string());
    let stairs_name = args
        .get("step_stairs")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .or_else(|| derive_subblock_name(step_base, "stairs"))
        .unwrap_or_else(|| "oak_stairs".to_string());
    let pillar_id = world
        .palette
        .get_or_insert(j_str(args, "pillar", "stripped_spruce_log"));
    let rail_id = world
        .palette
        .get_or_insert(j_str(args, "railing", "spruce_fence"));
    let solid_id = world.palette.get_or_insert(step_base);
    let slab_bot_id = world
        .palette
        .get_or_insert(&format!("{}[type=bottom]", slab_name));
    let slab_top_id = world
        .palette
        .get_or_insert(&format!("{}[type=top]", slab_name));

    let mut carved_blocks: std::collections::BTreeMap<String, usize> =
        std::collections::BTreeMap::new();
    let mut protected_skipped: std::collections::BTreeMap<String, usize> =
        std::collections::BTreeMap::new();
    let mut touched: HashSet<(i32, i32, i32)> = HashSet::new();
    let mut protected_cells: HashSet<(i32, i32, i32)> = HashSet::new();
    let mut carved_block_count = 0usize;
    let mut protected_blocks_skipped = 0usize;

    let mut write_cell = |w: &mut World, x: i32, y: i32, z: i32, new_id: u16| {
        if y < w.min_y_limit || y > w.max_y_limit {
            return;
        }
        if protected_cells.contains(&(x, y, z)) {
            return;
        }
        let prev_id = w.get_id(x, y, z);
        if prev_id != 0 && prev_id != new_id && !touched.contains(&(x, y, z)) {
            let bn = w.palette.vis(prev_id).base_name.clone();
            if guard_exterior && is_protected_stair_target(w, x, y, z) {
                *protected_skipped.entry(bn).or_insert(0) += 1;
                protected_blocks_skipped += 1;
                protected_cells.insert((x, y, z));
                touched.insert((x, y, z));
                return;
            }
            *carved_blocks.entry(bn).or_insert(0) += 1;
            carved_block_count += 1;
        }
        touched.insert((x, y, z));
        w.set_id(x, y, z, new_id);
    };

    match stair_type.as_str() {
        "switchback" | "double_run" | "u_turn" => {
            // Double-run switchback staircase with mid-landing & central newel divider!
            // Guaranteed zero head-bonk: every tread carves `headroom >= 3` clear air above it!
            let total_rise = y_end - y_start;
            let first_rise = total_rise / 2;
            let second_rise = total_rise - first_rise;
            let (fx, fz, rx, rz, dir_up, dir_ret) = match facing.as_str() {
                "south" => (0, 1, -1, 0, "south", "north"),
                "east" => (1, 0, 0, 1, "east", "west"),
                "west" => (-1, 0, 0, -1, "west", "east"),
                _ => (0, -1, 1, 0, "north", "south"),
            };
            let st_up = world
                .palette
                .get_or_insert(&format!("{}[facing={},half=bottom]", stairs_name, dir_up));
            let st_ret = world
                .palette
                .get_or_insert(&format!("{}[facing={},half=bottom]", stairs_name, dir_ret));
            let st_up_inv = world
                .palette
                .get_or_insert(&format!("{}[facing={},half=top]", stairs_name, dir_ret));
            let st_ret_inv = world
                .palette
                .get_or_insert(&format!("{}[facing={},half=top]", stairs_name, dir_up));

            // Flight 1: ascending from step 0..first_rise along `(fx, fz)` at lateral offset `0..width`
            for s in 0..first_rise {
                let sy = y_start + s + 1;
                for u in 0..width {
                    let wx = cx + fx * s + rx * u;
                    let wz = cz + fz * s + rz * u;
                    for dy in 1..=headroom {
                        write_cell(world, wx, sy + dy, wz, 0);
                    }
                    write_cell(world, wx, sy, wz, st_up);
                    if s > 0 {
                        write_cell(world, wx, sy - 1, wz, st_up_inv);
                    }
                }
                // Outer side handrail
                let ox = cx + fx * s - rx;
                let oz = cz + fz * s - rz;
                write_cell(world, ox, sy, oz, solid_id);
                write_cell(world, ox, sy + 1, oz, rail_id);
            }

            // Mid-landing spanning BOTH flights + central divider width!
            let land_y = y_start + first_rise;
            let total_w = width * 2 + 1;
            for d_step in first_rise..(first_rise + 2) {
                for u in 0..total_w {
                    let wx = cx + fx * d_step + rx * u;
                    let wz = cz + fz * d_step + rz * u;
                    for dy in 1..=headroom {
                        write_cell(world, wx, land_y + dy, wz, 0);
                    }
                    write_cell(world, wx, land_y, wz, solid_id);
                    if d_step == first_rise + 1 {
                        let bx = wx + fx;
                        let bz = wz + fz;
                        write_cell(world, bx, land_y + 1, bz, rail_id);
                    }
                }
            }

            // Central newel / divider stringer at lateral offset `width`
            for s in 0..first_rise.max(second_rise) {
                let wx = cx + fx * s + rx * width;
                let wz = cz + fz * s + rz * width;
                let top_y = (y_start + s + 2).min(y_end + 1);
                for wy in y_start..=top_y {
                    write_cell(world, wx, wy, wz, if s == 0 { pillar_id } else { solid_id });
                }
                write_cell(world, wx, top_y + 1, wz, rail_id);
            }

            // Flight 2: returning from mid-landing back along `(-fx, -fz)` at lateral offset `(width+1)..(width*2+1)`
            for s in 0..second_rise {
                let sy = land_y + s + 1;
                let back_d = first_rise - 1 - s;
                for u in (width + 1)..total_w {
                    let wx = cx + fx * back_d + rx * u;
                    let wz = cz + fz * back_d + rz * u;
                    for dy in 1..=headroom {
                        write_cell(world, wx, sy + dy, wz, 0);
                    }
                    write_cell(world, wx, sy, wz, st_ret);
                    if s > 0 {
                        write_cell(world, wx, sy - 1, wz, st_ret_inv);
                    }
                }
                // Outer handrail on return side
                let ox = cx + fx * back_d + rx * total_w;
                let oz = cz + fz * back_d + rz * total_w;
                write_cell(world, ox, sy, oz, solid_id);
                write_cell(world, ox, sy + 1, oz, rail_id);
            }
            // Top exit landing clearance (2 blocks past top stair)
            let top_exit_d = first_rise - 1 - second_rise;
            for step_out in 0..2 {
                for u in (width + 1)..total_w {
                    let wx = cx + fx * (top_exit_d - step_out) + rx * u;
                    let wz = cz + fz * (top_exit_d - step_out) + rz * u;
                    for dy in 1..=headroom {
                        write_cell(world, wx, y_end + dy, wz, 0);
                    }
                    if world.get_id(wx, y_end, wz) == 0 {
                        write_cell(world, wx, y_end, wz, solid_id);
                    }
                }
            }
        }
        "straight" | "grand" => {
            let total_rise = y_end - y_start;
            let (fx, fz, rx, rz, dir_up, dir_inv) = match facing.as_str() {
                "south" => (0, 1, -1, 0, "south", "north"),
                "east" => (1, 0, 0, 1, "east", "west"),
                "west" => (-1, 0, 0, -1, "west", "east"),
                _ => (0, -1, 1, 0, "north", "south"),
            };
            let st_up = world
                .palette
                .get_or_insert(&format!("{}[facing={},half=bottom]", stairs_name, dir_up));
            let st_inv = world
                .palette
                .get_or_insert(&format!("{}[facing={},half=top]", stairs_name, dir_inv));
            for s in 0..total_rise {
                let sy = y_start + s + 1;
                for u in 0..width {
                    let wx = cx + fx * s + rx * u;
                    let wz = cz + fz * s + rz * u;
                    for dy in 1..=headroom {
                        write_cell(world, wx, sy + dy, wz, 0);
                    }
                    write_cell(world, wx, sy, wz, st_up);
                    if s > 0 {
                        write_cell(world, wx, sy - 1, wz, st_inv);
                    }
                }
                // Left & right stringers + balustrades
                for side_u in [-1, width] {
                    let sx = cx + fx * s + rx * side_u;
                    let sz = cz + fz * s + rz * side_u;
                    write_cell(world, sx, sy, sz, solid_id);
                    write_cell(world, sx, sy + 1, sz, rail_id);
                }
            }
            // Clear top entry landing
            for u in 0..width {
                let wx = cx + fx * total_rise + rx * u;
                let wz = cz + fz * total_rise + rz * u;
                for dy in 1..=headroom {
                    write_cell(world, wx, y_end + dy, wz, 0);
                }
                if world.get_id(wx, y_end, wz) == 0 {
                    write_cell(world, wx, y_end, wz, solid_id);
                }
            }
        }
        // Default: Headroom-Verified "spiral" Staircase!
        // Uses 12 half-block steps per full 360° revolution (= 6 full blocks rise per full turn!),
        // guaranteeing >= 5 blocks clear vertical distance between overlapping treads (ZERO head-bonks!).
        _ => {
            let total_rise = y_end - y_start;
            let total_half_steps = total_rise * 2;
            let steps_per_turn = 12usize; // 12 half-steps = 6.0 blocks vertical rise per full turn!

            // 1) Carve clean cylindrical stairwell opening through any intermediate floors first!
            for wy in (y_start + 1)..=(y_end + headroom) {
                if wy < world.min_y_limit || wy > world.max_y_limit {
                    continue;
                }
                for dz in -radius..=radius {
                    for dx in -radius..=radius {
                        let dist = ((dx * dx + dz * dz) as f32).sqrt();
                        if dist <= radius as f32 + 0.25 {
                            write_cell(world, cx + dx, wy, cz + dz, 0);
                        }
                    }
                }
            }

            // 2) Central load-bearing newel column
            for wy in y_start..=(y_end + 2).min(world.max_y_limit) {
                write_cell(world, cx, wy, cz, pillar_id);
            }

            // 3) Smooth 0.5-block-rise radial treads around the central newel!
            let mut step_cells: Vec<(i32, i32, i32, u16)> = Vec::new();
            for step in 1..=total_half_steps {
                let cur_h = y_start as f32 + step as f32 * 0.5;
                let y_blk = cur_h.floor() as i32;
                let is_half = (cur_h - y_blk as f32) >= 0.25;
                let ang0 = ((step - 1) as f32 / steps_per_turn as f32) * TAU;
                let ang1 = (step as f32 / steps_per_turn as f32) * TAU;
                for sub_a in 0..=4 {
                    let ang = ang0 + (ang1 - ang0) * (sub_a as f32 / 4.0);
                    for sub_r in 1..=(radius * 2) {
                        let rr =
                            0.85 + (sub_r as f32 / (radius * 2) as f32) * (radius as f32 - 0.85);
                        let dx = (ang.cos() * rr).round() as i32;
                        let dz = (ang.sin() * rr).round() as i32;
                        if dx == 0 && dz == 0 {
                            continue;
                        }
                        let blk = if is_half { slab_top_id } else { slab_bot_id };
                        step_cells.push((cx + dx, y_blk, cz + dz, blk));
                    }
                }
            }
            for (wx, wy, wz, blk) in step_cells {
                if wy >= world.min_y_limit && wy <= world.max_y_limit {
                    let cur = world.get_id(wx, wy, wz);
                    if cur == 0 || (cur == slab_bot_id && blk == slab_top_id) {
                        let target = if cur == slab_bot_id && blk == slab_top_id {
                            solid_id
                        } else {
                            blk
                        };
                        write_cell(world, wx, wy, wz, target);
                    }
                    for dy in 1..=headroom {
                        write_cell(world, wx, wy + dy, wz, 0);
                    }
                }
            }
            // Re-affirm central column
            for wy in y_start..=(y_end + 1).min(world.max_y_limit) {
                write_cell(world, cx, wy, cz, pillar_id);
            }
            // Connect top landing cleanly out along the exit angle AND ensure ground approach is clear!
            let exit_ang = (total_half_steps as f32 / steps_per_turn as f32) * TAU;
            let ex = (exit_ang.cos() * (radius as f32 + 1.0)).round() as i32;
            let ez = (exit_ang.sin() * (radius as f32 + 1.0)).round() as i32;
            for ddx in -1..=1 {
                for ddz in -1..=1 {
                    let lx = cx + ex + ddx;
                    let lz = cz + ez + ddz;
                    if (lx - cx).abs() + (lz - cz).abs() > 1 {
                        if world.get_id(lx, y_end, lz) == 0 {
                            write_cell(world, lx, y_end, lz, solid_id);
                        }
                        for dy in 1..=headroom {
                            write_cell(world, lx, y_end + dy, lz, 0);
                        }
                    }
                }
            }
        }
    }

    let mut warnings: Vec<String> = Vec::new();
    if carved_block_count > 0 {
        let mut top_mats: Vec<(&String, &usize)> = carved_blocks.iter().collect();
        top_mats.sort_by(|a, b| b.1.cmp(a.1));
        let summary_str: Vec<String> = top_mats
            .into_iter()
            .take(5)
            .map(|(k, v)| format!("{}:{}", k, v))
            .collect();
        warnings.push(format!(
            "Carved {} existing block(s) for stairwell clearance ({}). Use ouranix_undo if unintended.",
            carved_block_count,
            summary_str.join(", ")
        ));
    }
    if protected_blocks_skipped > 0 {
        warnings.push(format!(
            "Protected {} exterior wall/glazing/door/light block(s) from stairwell carving (protect_exterior=true; pass force_carve=true to override).",
            protected_blocks_skipped
        ));
    }

    json!({
        "stair_type": stair_type,
        "y_start": y_start,
        "y_end": y_end,
        "protect_exterior": guard_exterior,
        "carved_block_count": carved_block_count,
        "carved_blocks": carved_blocks,
        "protected_blocks_skipped": protected_blocks_skipped,
        "protected_skipped_blocks": protected_skipped,
        "warnings": warnings,
    })
}

/// Automatically detect the underside of ANY existing pitched/curved/vaulted roof inside `bounds`
/// and fit clean exposed architectural Roof Trusses (king_post | hammerbeam | arched | rafter) + purlins!
pub fn build_roof_truss(world: &mut World, args: &Value) {
    let bounds = parse_bounds_from_args(args);
    let [x0, y0, z0, x1, y1, z1] = bounds;
    let spacing = j_i32(args, "truss_spacing", 4).clamp(2, 12);
    let style = j_str(args, "truss_style", "king_post").to_lowercase();
    let span_axis = j_str(args, "span_axis", "auto").to_lowercase();

    let b_beam = world
        .palette
        .get_or_insert(j_str(args, "beam", "stripped_spruce_log"));
    let b_strut = world
        .palette
        .get_or_insert(j_str(args, "strut", "spruce_fence"));
    let b_rafter = world
        .palette
        .get_or_insert(j_str(args, "rafter", "spruce_planks"));
    let b_bracket_n = world.palette.get_or_insert(j_str(
        args,
        "bracket",
        "spruce_stairs[facing=north,half=top]",
    ));
    let _ = b_bracket_n;
    let stair_stem = derive_subblock_name(j_str(args, "rafter", "spruce_planks"), "stairs")
        .unwrap_or_else(|| "spruce_stairs".to_string());

    let beam_x_id = if world.palette.vis(b_beam).base_name.ends_with("_log")
        || world.palette.vis(b_beam).base_name.ends_with("_wood")
    {
        world
            .palette
            .get_or_insert(&format!("{}[axis=x]", world.palette.vis(b_beam).base_name))
    } else {
        b_beam
    };
    let beam_z_id = if world.palette.vis(b_beam).base_name.ends_with("_log")
        || world.palette.vis(b_beam).base_name.ends_with("_wood")
    {
        world
            .palette
            .get_or_insert(&format!("{}[axis=z]", world.palette.vis(b_beam).base_name))
    } else {
        b_beam
    };

    // Scan roof underside height for every `(x, z)` inside `[x0..=x1, z0..=z1]`
    let mut ceil_map: HashMap<(i32, i32), i32> = HashMap::new();
    let mut min_ceil = y1;
    let mut max_ceil = y0;
    for wz in z0..=z1 {
        for wx in x0..=x1 {
            // Scan from top downward to find lowest contiguous roof block above open interior air
            let mut found_roof = false;
            let mut underside_y = None;
            for wy in (y0..=y1).rev() {
                let id = world.get_id(wx, wy, wz);
                if id != 0 && !world.palette.vis(id).is_water {
                    found_roof = true;
                } else if found_roof {
                    underside_y = Some(wy);
                    break;
                }
            }
            if let Some(uy) = underside_y
                && uy > y0 + 1
            {
                ceil_map.insert((wx, wz), uy);
                min_ceil = min_ceil.min(uy);
                max_ceil = max_ceil.max(uy);
            }
        }
    }
    if ceil_map.is_empty() || max_ceil <= min_ceil {
        return;
    }

    // Decide which axis the trusses span across (shorter dimension = truss span, longer = ridge!)
    let w_span = x1 - x0;
    let d_span = z1 - z0;
    let truss_spans_x = match span_axis.as_str() {
        "x" => true,
        "z" => false,
        _ => w_span <= d_span,
    };

    let tie_y = j_i32(args, "tie_y", min_ceil.max(y0 + 3));
    let (along0, along1, across0, across1) = if truss_spans_x {
        (z0 + 1, z1 - 1, x0, x1)
    } else {
        (x0 + 1, x1 - 1, z0, z1)
    };
    let tie_beam_id = if truss_spans_x { beam_x_id } else { beam_z_id };
    let purlin_id = if truss_spans_x { beam_z_id } else { beam_x_id };

    // Place longitudinal ridge purlin cleanly under the highest ceiling line!
    let mut ridge_pts: Vec<(i32, i32, i32)> = Vec::new();
    for a in along0..=along1 {
        let mut best_y = -10000;
        let mut best_c = (across0 + across1) / 2;
        for c in across0..=across1 {
            let (wx, wz) = if truss_spans_x { (c, a) } else { (a, c) };
            if let Some(&uy) = ceil_map.get(&(wx, wz))
                && uy > best_y
            {
                best_y = uy;
                best_c = c;
            }
        }
        if best_y > tie_y + 1 {
            let (wx, wz) = if truss_spans_x {
                (best_c, a)
            } else {
                (a, best_c)
            };
            world.set_id(wx, best_y, wz, purlin_id);
            ridge_pts.push((wx, best_y, wz));
        }
    }

    // Place rhythmic structural trusses along the ridge axis!
    let mut a = along0 + 1;
    while a < along1 {
        // Find actual roofed span `[c_min..=c_max]` and apex at this slice `a`
        let mut c_min = i32::MAX;
        let mut c_max = i32::MIN;
        let mut apex_y = tie_y;
        let mut apex_c = (across0 + across1) / 2;
        for c in across0..=across1 {
            let (wx, wz) = if truss_spans_x { (c, a) } else { (a, c) };
            if let Some(&uy) = ceil_map.get(&(wx, wz))
                && uy >= tie_y
            {
                c_min = c_min.min(c);
                c_max = c_max.max(c);
                if uy > apex_y {
                    apex_y = uy;
                    apex_c = c;
                }
            }
        }
        if c_min < c_max && apex_y >= tie_y + 2 {
            let half_s = ((c_max - c_min) as f32 * 0.5).max(1.0);
            let mid_c = (c_min + c_max) / 2;
            let (dir_neg, dir_pos) = if truss_spans_x {
                ("west", "east")
            } else {
                ("north", "south")
            };
            let brk_neg = world
                .palette
                .get_or_insert(&format!("{}[facing={},half=top]", stair_stem, dir_neg));
            let brk_pos = world
                .palette
                .get_or_insert(&format!("{}[facing={},half=top]", stair_stem, dir_pos));

            for c in c_min..=c_max {
                let (wx, wz) = if truss_spans_x { (c, a) } else { (a, c) };
                let Some(&uy) = ceil_map.get(&(wx, wz)) else {
                    continue;
                };
                // Principal rafter directly under roof slope
                if uy > tie_y {
                    world.set_id(wx, uy, wz, b_rafter);
                }

                let dist_mid = (c - mid_c).abs();
                match style.as_str() {
                    "hammerbeam" => {
                        // Cantilevered lower hammerbeams at edges + raised collar beam near upper third!
                        let collar_y = tie_y + ((apex_y - tie_y) * 2 / 3).max(2);
                        let edge_d = (c - c_min).min(c_max - c);
                        if edge_d <= (half_s * 0.35).ceil() as i32 && uy > tie_y {
                            world.set_id(wx, tie_y, wz, tie_beam_id);
                            if edge_d == (half_s * 0.35).ceil() as i32 && uy > tie_y + 1 {
                                // Vertical hammer post rising to rafter!
                                for wy in (tie_y + 1)..uy {
                                    world.set_id(wx, wy, wz, b_beam);
                                }
                            }
                            if edge_d <= 1 && tie_y - 1 > y0 {
                                world.set_id(
                                    wx,
                                    tie_y - 1,
                                    wz,
                                    if c < mid_c { brk_neg } else { brk_pos },
                                );
                            }
                        }
                        if uy >= collar_y {
                            world.set_id(wx, collar_y, wz, tie_beam_id);
                        }
                    }
                    "arched" => {
                        // Graceful arched tie-beam bowing upward toward center for tall vaulted halls!
                        let s = (dist_mid as f32 / half_s).clamp(0.0, 1.0);
                        let arch_y = tie_y
                            + ((1.0 - s * s) * ((apex_y - tie_y) as f32 * 0.45)).round() as i32;
                        if arch_y <= uy {
                            world.set_id(wx, arch_y, wz, tie_beam_id);
                        }
                        if dist_mid == 0 {
                            for wy in (arch_y + 1)..uy {
                                world.set_id(wx, wy, wz, b_beam);
                            }
                        }
                    }
                    "rafter" => {
                        // Clean exposed rafters + high collar beam only (keeps maximum vault height!)
                        let collar_y = tie_y + ((apex_y - tie_y) / 2).max(1);
                        if uy >= collar_y && (dist_mid as f32) <= half_s * 0.55 {
                            world.set_id(wx, collar_y, wz, tie_beam_id);
                        }
                    }
                    // Default: "king_post" (horizontal tie-beam + central vertical king-post + diagonal struts!)
                    _ => {
                        world.set_id(wx, tie_y, wz, tie_beam_id);
                        // Edge corbel brackets beneath tie-beam
                        if (c == c_min || c == c_max) && tie_y - 1 > y0 {
                            world.set_id(
                                wx,
                                tie_y - 1,
                                wz,
                                if c == c_min { brk_neg } else { brk_pos },
                            );
                        }
                        // Central vertical king-post
                        if c == apex_c {
                            for wy in (tie_y + 1)..uy {
                                world.set_id(wx, wy, wz, b_beam);
                            }
                        } else if dist_mid >= 1 && dist_mid <= ((apex_y - tie_y) / 2).max(2) {
                            // 45° diagonal struts bracing the rafters from king-post base!
                            let strut_y = tie_y + dist_mid;
                            if strut_y < uy && strut_y > tie_y {
                                world.set_id(wx, strut_y, wz, b_strut);
                            }
                        }
                    }
                }
            }
        }
        a += spacing;
    }
    let _ = ridge_pts;
}
