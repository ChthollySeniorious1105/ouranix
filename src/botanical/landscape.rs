use super::trees::ground_onto_terrain;
use super::*;

// ============================================================================
// Organic Landscape & Garden Solvers (Taihu Rockery / Waterfall / Path / Bridge)
// ============================================================================

/// Sculptural Garden Rockery Solver (`kind="garden_rock" | "taihu_rock" | "rockery" | "boulder"`).
/// Styles: `taihu` (瘦皱漏透 with carved erosion holes!), `layered_cliff`, `mossy_boulder`, `zen_rock`.
pub fn build_garden_rock_with_report(world: &mut World, args: &Value) -> Value {
    let cx = j_i32(args, "x", j_i32(args, "cx", 0));
    let cz = j_i32(args, "z", j_i32(args, "cz", 0));
    let y0 = resolve_y(world, args, "y", cx, cz, 65) - 1; // Embed rock firmly into ground!
    let raw_style = j_str(args, "style", j_str(args, "rock_style", "taihu")).to_lowercase();
    let style =
        if raw_style.contains("cliff") || raw_style.contains("layer") || raw_style.contains("层岩")
        {
            "layered_cliff"
        } else if raw_style.contains("zen") || raw_style.contains("枯山水") {
            "zen_rock"
        } else if raw_style.contains("boulder") || raw_style.contains("巨石") {
            "mossy_boulder"
        } else {
            "taihu"
        };
    let h = j_i32(
        args,
        "h",
        j_i32(args, "height", if style == "taihu" { 9 } else { 6 }),
    )
    .clamp(3, 24);
    let rx = j_f32(
        args,
        "rx",
        j_f32(args, "radius", (h as f32 * 0.55).clamp(2.5, 9.0)),
    )
    .clamp(2.0, 14.0);
    let rz = j_f32(args, "rz", rx * 0.82).clamp(2.0, 14.0);
    let seed = args
        .get("seed")
        .and_then(|v| v.as_u64())
        .map(|s| s as u32)
        .unwrap_or_else(|| {
            ((cx.wrapping_mul(19349663)) ^ (cz.wrapping_mul(83492791)) ^ 0x51a7) as u32
        });
    let mossy = j_bool(args, "mossy", style != "zen_rock");
    let mini_pine = j_bool(args, "mini_pine", false);

    let stone = world.palette.get_or_insert(j_str(args, "stone", "stone"));
    let andesite = world.palette.get_or_insert("andesite");
    let cobble = world.palette.get_or_insert("cobblestone");
    let mossy_cob = world.palette.get_or_insert("mossy_cobblestone");
    let tuff = world.palette.get_or_insert("tuff");
    let deepslate = world.palette.get_or_insert("deepslate");
    let and_slab = world.palette.get_or_insert("andesite_slab[type=bottom]");
    let and_wall = world.palette.get_or_insert("andesite_wall");
    let moss_blk = world.palette.get_or_insert("moss_block");
    let moss_carp = world.palette.get_or_insert("moss_carpet");
    let fern = world.palette.get_or_insert("fern");
    let gravel = world.palette.get_or_insert("gravel");
    let zen_sand = world.palette.get_or_insert("light_gray_concrete_powder");

    let mut solid_cells: HashSet<(i32, i32, i32)> = HashSet::new();
    let mut placed = 0usize;
    let mut carved_holes = 0usize;

    // Optional raked Zen dry-garden gravel ring (`枯山水`)
    if style == "zen_rock" {
        let zen_r = (rx.max(rz) + 4.0).round() as i32;
        for dx in -zen_r..=zen_r {
            for dz in -zen_r..=zen_r {
                let d = ((dx * dx + dz * dz) as f32).sqrt();
                if d <= zen_r as f32 {
                    let ring = (d.round() as i32) % 2 == 0;
                    world.set_id(cx + dx, y0, cz + dz, if ring { gravel } else { zen_sand });
                    placed += 1;
                }
            }
        }
    }

    let i_rx = rx.ceil() as i32 + 1;
    let i_rz = rz.ceil() as i32 + 1;

    // Sculpt main rock mass according to geological archetype
    let hole_y = y0 + (h as f32 * 0.45).round() as i32;
    let hole_r = (rx.min(rz) * 0.36).clamp(1.1, 2.4);

    for dy in 0..=h {
        let wy = y0 + dy;
        if wy < world.min_y_limit || wy > world.max_y_limit {
            continue;
        }
        let t = dy as f32 / h.max(1) as f32;
        for dx in -i_rx..=i_rx {
            for dz in -i_rz..=i_rz {
                let wx = cx + dx;
                let wz = cz + dz;
                let n = fbm3(wx as f32 * 0.24, wy as f32 * 0.26, wz as f32 * 0.24, seed);

                let inside = match style {
                    "taihu" => {
                        // Iconic Taihu "瘦皱漏透": narrow base waist -> dramatic flaring sculpted upper crest!
                        let waist =
                            0.72 + 0.46 * ((t * PI * 1.15 - 0.35).sin()).max(0.0) - t * t * 0.32;
                        let lean_x = (t * 1.6 - 0.5) * rx * 0.24;
                        let nx = (dx as f32 - lean_x) / (rx * waist).max(0.9);
                        let nz = dz as f32 / (rz * waist).max(0.9);
                        let d = (nx * nx + nz * nz).sqrt() + (n - 0.5) * 0.72;
                        // Carve authentic wind-eroded see-through Taihu cavity (`漏/透`)!
                        let hole_d = (((dx as f32 - lean_x * 0.6).powi(2)
                            + (wy - hole_y).pow(2) as f32)
                            .sqrt())
                            / hole_r;
                        if hole_d < 0.88 && t > 0.22 && t < 0.78 && h >= 6 {
                            carved_holes += 1;
                            false
                        } else {
                            d <= 0.96
                        }
                    }
                    "layered_cliff" => {
                        // Sedimentary horizontal strata shelves with natural stepped overhangs
                        let strata = ((dy % 3) as f32 * 0.14) + 0.18 * (dy as f32 * 1.3).sin();
                        let taper = (1.12 - t * 0.78 + strata).max(0.22);
                        let nx = dx as f32 / (rx * taper).max(0.9);
                        let nz = dz as f32 / (rz * taper).max(0.9);
                        (nx * nx + nz * nz).sqrt() + (n - 0.5) * 0.52 <= 1.0
                    }
                    _ => {
                        // Mossy boulder or Zen stone triad
                        let nx = dx as f32 / rx;
                        let ny = (dy as f32) / (h as f32).max(1.0);
                        let nz = dz as f32 / rz;
                        (nx * nx + ny * ny * 1.05 + nz * nz).sqrt() + (n - 0.5) * 0.48 <= 1.0
                    }
                };

                if inside {
                    // Weathering gradient: dark deepslate/tuff base -> andesite/stone body -> mossy pockets
                    let blk = if dy <= 1 && n < 0.55 {
                        deepslate
                    } else if mossy && n > 0.64 && t < 0.72 {
                        mossy_cob
                    } else if n < 0.32 {
                        tuff
                    } else if n < 0.56 {
                        andesite
                    } else if n < 0.78 {
                        stone
                    } else {
                        cobble
                    };
                    world.set_id(wx, wy, wz, blk);
                    solid_cells.insert((wx, wy, wz));
                    placed += 1;
                }
            }
        }
    }

    // Ground every bottom rock cell firmly onto slope so boulders never hover on hillsides!
    let base_cells: Vec<(i32, i32)> = solid_cells
        .iter()
        .filter(|&&(_, wy, _)| wy == y0)
        .map(|&(wx, _, wz)| (wx, wz))
        .collect();
    for (wx, wz) in base_cells {
        ground_onto_terrain(world, wx, y0, wz, tuff, 6);
    }

    // Sculpted silhouette chisel pass: top ledges get organic slabs/moss/ferns, narrow spires get walls!
    let mut top_y_by_col: std::collections::HashMap<(i32, i32), i32> =
        std::collections::HashMap::new();
    for &(wx, wy, wz) in &solid_cells {
        let e = top_y_by_col.entry((wx, wz)).or_insert(wy);
        if wy > *e {
            *e = wy;
        }
    }
    let mut peak_pt = (cx, y0 + 2, cz);
    for (&(wx, wz), &ty) in &top_y_by_col {
        if ty > peak_pt.1 {
            peak_pt = (wx, ty, wz);
        }
        if ty + 1 > world.max_y_limit || world.get_id(wx, ty + 1, wz) != 0 {
            continue;
        }
        let h2 = hash2(wx, wz, seed.wrapping_add(419));
        if mossy && h2 < 0.28 {
            world.set_id(wx, ty, wz, moss_blk);
            world.set_id(wx, ty + 1, wz, if h2 < 0.12 { fern } else { moss_carp });
            placed += 1;
        } else if h2 > 0.74 {
            world.set_id(
                wx,
                ty + 1,
                wz,
                if style == "taihu" && h2 > 0.90 {
                    and_wall
                } else {
                    and_slab
                },
            );
            placed += 1;
        }
    }

    // Optional clinging miniature bonsai pine perched on the rockery peak!
    if mini_pine && h >= 5 {
        let _ = build_custom_tree_with_report(
            world,
            &json!({
                "x": peak_pt.0,
                "y": peak_pt.1 + 1,
                "z": peak_pt.2,
                "species": "bonsai_pine",
                "h": 6,
                "lean": 0.52,
                "leaf_litter": false,
                "seed": seed.wrapping_add(907)
            }),
        );
    }

    json!({
        "kind": "garden_rock",
        "style": style,
        "origin": [cx, y0, cz],
        "height": h,
        "blocks_placed": placed,
        "taihu_cavities_carved": carved_holes,
        "peak": [peak_pt.0, peak_pt.1, peak_pt.2]
    })
}

/// Multi-Tier Cascade Waterfall + Sculpted Cliff + Natural Plunge Pool & Shoreline Ecology (`kind="waterfall"`).
/// 100% backwards-compatible with legacy `(x, z, y_top, y_bot, width, facing)` params!
pub fn build_waterfall_with_report(world: &mut World, args: &Value) -> Value {
    let x = j_i32(args, "x", j_i32(args, "cx", 0));
    let z = j_i32(args, "z", j_i32(args, "cz", 0));
    let y_bot = j_i32(args, "y_bot", j_i32(args, "bottom_y", 64));
    let y_top = j_i32(args, "y_top", j_i32(args, "top_y", y_bot + 12)).max(y_bot + 3);
    let width = j_i32(args, "width", 4).clamp(2, 16);
    let facing = j_str(args, "facing", "south").to_lowercase();
    let drop_h = y_top - y_bot;
    let tiers = j_i32(
        args,
        "tiers",
        if drop_h >= 14 {
            3
        } else if drop_h >= 8 {
            2
        } else {
            1
        },
    )
    .clamp(1, 4);
    let build_cliff = j_bool(args, "build_cliff", true);
    let pool_r = j_i32(args, "pool_radius", (width + 3).clamp(4, 12));
    let seed = args
        .get("seed")
        .and_then(|v| v.as_u64())
        .map(|s| s as u32)
        .unwrap_or_else(|| ((x.wrapping_mul(31337)) ^ (z.wrapping_mul(7919)) ^ y_top) as u32);

    let (ddx, ddz) = match facing.as_str() {
        "north" => (0, -1),
        "east" => (1, 0),
        "west" => (-1, 0),
        _ => (0, 1),
    };
    let (px, pz) = (-ddz, ddx);

    let water = world.palette.get_or_insert("water");
    let foam_glass = world.palette.get_or_insert("white_stained_glass");
    let foam_pane = world.palette.get_or_insert("white_stained_glass_pane");
    let calcite = world.palette.get_or_insert("calcite");
    let stone = world.palette.get_or_insert("stone");
    let andesite = world.palette.get_or_insert("andesite");
    let mossy_cob = world.palette.get_or_insert("mossy_cobblestone");
    let deepslate = world.palette.get_or_insert("deepslate");
    let gravel = world.palette.get_or_insert("gravel");
    let clay = world.palette.get_or_insert("clay");
    let moss_blk = world.palette.get_or_insert("moss_block");
    let moss_carp = world.palette.get_or_insert("moss_carpet");
    let lily = world.palette.get_or_insert("lily_pad");
    let reed = world.palette.get_or_insert("sugar_cane");
    let fern = world.palette.get_or_insert("fern");
    let azalea = world
        .palette
        .get_or_insert("azalea_leaves[persistent=true]");
    let lantern_sub = world.palette.get_or_insert("sea_lantern");

    let hw = width / 2;
    let mut blocks = 0usize;

    // 1) Multi-tier cascade trajectory & organic irregular flanking crag cliff (never a flat rectangular slab!)
    let mut tier_end_out = 1i32;
    let cliff_top_extra = if build_cliff { 4 } else { 0 };
    for y in (y_bot..=(y_top + cliff_top_extra)).rev() {
        let t = ((y_top - y).max(0) as f32 / drop_h.max(1) as f32).clamp(0.0, 1.0);
        // Stepped cascade ledges: water steps outward smoothly across `tiers` rocky shelves
        let tier_step = (t * tiers as f32).floor() as i32;
        let out = 1 + tier_step * 2 + (t * 2.4).round() as i32;
        if y <= y_top {
            tier_end_out = tier_end_out.max(out);
        }

        // Organic tapering natural mountain crag framing the water notch
        if build_cliff {
            let max_flank = hw + 5 + ((t * 3.2) as i32);
            for k in -max_flank..=max_flank {
                let lat = k.abs() as f32 / max_flank.max(1) as f32;
                let n = fbm3(
                    (x + px * k) as f32 * 0.22,
                    y as f32 * 0.24,
                    (z + pz * k) as f32 * 0.22,
                    seed,
                );
                let is_channel = k.abs() <= hw;
                // Natural saddle notch for water channel + rugged flanking crag peaks tapering smoothly to ground!
                let col_crest = if is_channel {
                    y_top
                } else {
                    let peak_bump = ((1.0 - ((lat - 0.42).abs() * 2.2).min(1.0)) * 4.5)
                        - lat * lat * (drop_h as f32 * 0.65);
                    y_top + (peak_bump + (n - 0.45) * 4.5).round() as i32
                };
                if y > col_crest {
                    continue;
                }
                let back_depth = ((1.0 - lat * 0.55) * (3.2 + t * 3.0 + n * 2.2))
                    .round()
                    .max(1.0) as i32;
                let front_out = if is_channel {
                    out - 1
                } else {
                    out + ((0.55 - lat) * 2.2 + (n - 0.42) * 2.4).round() as i32
                };
                for d_out in (front_out - back_depth)..=front_out {
                    let wx = x + ddx * d_out + px * k;
                    let wz = z + ddz * d_out + pz * k;
                    if y < world.min_y_limit || y > world.max_y_limit {
                        continue;
                    }
                    let is_cap = y == col_crest && !is_channel;
                    let blk = if is_cap && n > 0.48 {
                        moss_blk
                    } else if d_out == front_out && is_channel && n > 0.58 {
                        mossy_cob
                    } else if y <= y_bot + 2 {
                        deepslate
                    } else if n < 0.35 {
                        andesite
                    } else if n < 0.70 {
                        stone
                    } else {
                        mossy_cob
                    };
                    world.set_id(wx, y, wz, blk);
                    blocks += 1;
                    // Add lush cliff-shoulder shrubs & ferns on top ledges
                    if is_cap && y < world.max_y_limit && world.get_id(wx, y + 1, wz) == 0 {
                        let hc = hash2(wx, wz, seed.wrapping_add(811));
                        if hc < 0.24 {
                            world.set_id(wx, y + 1, wz, moss_carp);
                        } else if hc < 0.36 {
                            world.set_id(wx, y + 1, wz, fern);
                        } else if hc > 0.90 {
                            world.set_id(wx, y + 1, wz, azalea);
                        }
                    }
                }
            }
        }
        if y > y_top {
            continue;
        }

        // Flowing water ribbon (organic width variation + rocky catch ledge at tier joints)
        let is_tier_lip =
            tiers > 1 && ((y_top - y) % (drop_h / tiers).max(2) == 0) && y > y_bot && y < y_top;
        for k in -hw..=hw {
            let wx = x + ddx * out + px * k;
            let wz = z + ddz * out + pz * k;
            if y >= world.min_y_limit && y <= world.max_y_limit {
                world.set_id(wx, y, wz, water);
                blocks += 1;
                if is_tier_lip {
                    // Wet foam/mist accent at intermediate cascade catch pool
                    let fx = wx + ddx;
                    let fz = wz + ddz;
                    if world.get_id(fx, y, fz) == 0
                        && hash2(fx, fz, seed.wrapping_add(y as u32)) < 0.55
                    {
                        world.set_id(fx, y, fz, if k.abs() == hw { calcite } else { foam_pane });
                        blocks += 1;
                    }
                }
            }
        }
    }

    // 2) Natural Recessed Pebble-Lined Plunge Pool + Shoreline Ecology!
    let pcx = x + ddx * (tier_end_out + pool_r / 2);
    let pcz = z + ddz * (tier_end_out + pool_r / 2);
    let rim_r = pool_r as f32 + 2.2;
    let ir = rim_r.ceil() as i32;

    for dx in -ir..=ir {
        for dz in -ir..=ir {
            let wx = pcx + dx;
            let wz = pcz + dz;
            let n = noise3(
                wx as f32 * 0.25,
                y_bot as f32 * 0.25,
                wz as f32 * 0.25,
                seed.wrapping_add(311),
            );
            let d = ((dx * dx + dz * dz) as f32).sqrt() + (n - 0.5) * 2.2;
            if d <= pool_r as f32 {
                let depth = if d < pool_r as f32 * 0.55 { 3 } else { 2 };
                // Natural gravel/clay/mossy riverbed + subtle sunken lantern shimmer at plunge center
                let bed_y = (y_bot - depth).max(world.min_y_limit);
                let bed_blk = if d < 1.5 {
                    lantern_sub
                } else if n < 0.35 {
                    gravel
                } else if n < 0.65 {
                    clay
                } else {
                    mossy_cob
                };
                world.set_id(wx, bed_y, wz, bed_blk);
                for wy in (bed_y + 1)..=y_bot {
                    world.set_id(wx, wy, wz, water);
                    blocks += 1;
                }
                // Clear air pocket above pool so cliff overhang doesn't bury pool surface
                if wx != x && wz != z {
                    for ay in (y_bot + 1)..=(y_bot + 2) {
                        if ay <= world.max_y_limit && world.get_id(wx, ay, wz) != water {
                            let bn = world
                                .palette
                                .vis(world.get_id(wx, ay, wz))
                                .base_name
                                .as_str();
                            if matches!(bn, "grass_block" | "dirt" | "sand") {
                                world.set_id(wx, ay, wz, 0);
                            }
                        }
                    }
                }
                // Foamy white splash near impact zone, serene lily pads near outer calm water!
                let impact_d = (((wx - (x + ddx * tier_end_out)).pow(2)
                    + (wz - (z + ddz * tier_end_out)).pow(2))
                    as f32)
                    .sqrt();
                let h2 = hash2(wx, wz, seed.wrapping_add(521));
                if impact_d <= width as f32 * 0.95
                    && h2 < 0.42
                    && world.get_id(wx, y_bot + 1, wz) == 0
                {
                    world.set_id(
                        wx,
                        y_bot + 1,
                        wz,
                        if h2 < 0.22 { foam_glass } else { foam_pane },
                    );
                    blocks += 1;
                } else if d > pool_r as f32 * 0.58
                    && d < pool_r as f32 - 0.6
                    && h2 < 0.16
                    && world.get_id(wx, y_bot + 1, wz) == 0
                {
                    world.set_id(wx, y_bot + 1, wz, lily);
                    blocks += 1;
                }
            } else if d <= rim_r {
                // Organic mossy bank stones, reeds & lush shoreline shrubs
                let h2 = hash2(wx, wz, seed.wrapping_add(647));
                if world.get_id(wx, y_bot, wz) == 0 || world.get_id(wx, y_bot, wz) == water {
                    world.set_id(wx, y_bot, wz, if h2 < 0.45 { moss_blk } else { mossy_cob });
                    world.ground_down(wx, y_bot, wz, stone, 4);
                    blocks += 1;
                }
                if world.get_id(wx, y_bot + 1, wz) == 0 {
                    if h2 < 0.16 {
                        for ry in 1..=(2 + (h2 * 10.0) as i32 % 2) {
                            world.set_id(wx, y_bot + ry, wz, reed);
                        }
                        blocks += 2;
                    } else if h2 < 0.34 {
                        world.set_id(wx, y_bot + 1, wz, fern);
                        blocks += 1;
                    } else if h2 < 0.50 {
                        world.set_id(wx, y_bot + 1, wz, moss_carp);
                        blocks += 1;
                    } else if h2 > 0.88 {
                        world.set_id(wx, y_bot + 1, wz, azalea);
                        blocks += 1;
                    }
                }
            }
        }
    }

    json!({
        "kind": "waterfall",
        "crest": [x, y_top, z],
        "plunge_pool_center": [pcx, y_bot, pcz],
        "facing": facing,
        "tiers": tiers,
        "pool_radius": pool_r,
        "blocks_placed": blocks
    })
}

/// Natural Weathered Garden Path / Stepping Stones / Waterfront Boardwalk (`kind="garden_path"`).
pub fn build_garden_path_with_report(world: &mut World, args: &Value) -> Value {
    let raw_style = j_str(args, "style", "flagstone").to_lowercase();
    let style = if raw_style.contains("step") || raw_style.contains("汀步") {
        "stepping_stones"
    } else if raw_style.contains("board")
        || raw_style.contains("wood")
        || raw_style.contains("栈道")
    {
        "wooden_boardwalk"
    } else if raw_style.contains("cobble") || raw_style.contains("鹅卵石") {
        "cobble"
    } else if raw_style.contains("gravel") || raw_style.contains("砂") {
        "gravel"
    } else {
        "flagstone"
    };
    let width = j_f32(
        args,
        "width",
        if style == "stepping_stones" { 1.6 } else { 2.6 },
    )
    .clamp(1.2, 6.0);
    let lanterns = j_bool(args, "lanterns", true);
    let seed = args
        .get("seed")
        .and_then(|v| v.as_u64())
        .map(|s| s as u32)
        .unwrap_or(2026);

    let default_hint_y: Option<f32> = args.get("y").and_then(|v| v.as_f64()).map(|v| v as f32);

    // Collect polyline waypoints from `points: [[x,z], ...]` or `[[x,y,z], ...]` OR auto S-curve from (x0,z0)->(x1,z1)
    let mut pts: Vec<(f32, Option<f32>, f32)> = Vec::new();
    if let Some(arr) = args.get("points").and_then(|v| v.as_array()) {
        for p in arr {
            if let Some(a) = p.as_array() {
                if a.len() >= 3 {
                    let px = a[0].as_f64().unwrap_or(0.0) as f32;
                    let py = a[1].as_f64().map(|v| v as f32);
                    let pz = a[2].as_f64().unwrap_or(0.0) as f32;
                    pts.push((px, py, pz));
                } else if a.len() == 2 {
                    let px = a[0].as_f64().unwrap_or(0.0) as f32;
                    let pz = a[1].as_f64().unwrap_or(0.0) as f32;
                    pts.push((px, default_hint_y, pz));
                }
            }
        }
    }
    if pts.len() < 2 {
        let x0 = j_f32(args, "x0", -12.0);
        let z0 = j_f32(args, "z0", 0.0);
        let x1 = j_f32(args, "x1", 12.0);
        let z1 = j_f32(args, "z1", 0.0);
        let meander = j_f32(args, "meander", 2.5);
        let dx = x1 - x0;
        let dz = z1 - z0;
        let len = (dx * dx + dz * dz).sqrt().max(1.0);
        let nx = -dz / len;
        let nz = dx / len;
        let segs = (len / 2.0).ceil().clamp(4.0, 48.0) as usize;
        for i in 0..=segs {
            let t = i as f32 / segs as f32;
            let sway = (t * PI * 2.0).sin() * meander * (t * PI).sin();
            pts.push((
                x0 + dx * t + nx * sway,
                default_hint_y,
                z0 + dz * t + nz * sway,
            ));
        }
    }

    // Strict terrain-only surface detector: paths NEVER overwrite roofs, eaves, plinths, or building walls!
    let is_paveable_terrain = |world: &World, id: u16| -> bool {
        if id == 0 {
            return false;
        }
        let bn = world.palette.vis(id).base_name.as_str();
        matches!(
            bn,
            "grass_block"
                | "dirt"
                | "coarse_dirt"
                | "podzol"
                | "rooted_dirt"
                | "moss_block"
                | "mud"
                | "packed_mud"
                | "clay"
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
                | "cobblestone"
                | "mossy_cobblestone"
                | "snow_block"
                | "dirt_path"
                | "water"
        )
    };
    let find_path_ground_y =
        |world: &World, wx: i32, wz: i32, hint_y: Option<f32>| -> Option<i32> {
            let (y_hi, y_lo) = if let Some(hy) = hint_y {
                let yi = hy.round() as i32;
                (
                    (yi + 4).min(world.max_y_limit),
                    (yi - 4).max(world.min_y_limit),
                )
            } else {
                let top = world.surface_y(wx, wz, None).min(world.max_y_limit);
                (top, (top - 24).max(world.min_y_limit))
            };
            for wy in (y_lo..=y_hi).rev() {
                let id = world.get_id(wx, wy, wz);
                if !is_paveable_terrain(world, id) {
                    continue;
                }
                // Must have walkable air/foliage directly above (so we never burrow through solid plinth/wall cores)
                if wy < world.max_y_limit {
                    let above = world.get_id(wx, wy + 1, wz);
                    if above != 0 {
                        let abn = world.palette.vis(above).base_name.as_str();
                        let passable = matches!(
                            abn,
                            "short_grass"
                                | "tall_grass"
                                | "fern"
                                | "large_fern"
                                | "dandelion"
                                | "poppy"
                                | "pink_petals"
                                | "moss_carpet"
                                | "snow"
                                | "water"
                        );
                        if !passable {
                            continue;
                        }
                    }
                }
                return Some(wy);
            }
            None
        };

    let sb = world.palette.get_or_insert("stone_bricks");
    let csb = world.palette.get_or_insert("cracked_stone_bricks");
    let msb = world.palette.get_or_insert("mossy_stone_bricks");
    let andesite = world.palette.get_or_insert("andesite");
    let cobble = world.palette.get_or_insert("cobblestone");
    let mcob = world.palette.get_or_insert("mossy_cobblestone");
    let gravel = world.palette.get_or_insert("gravel");
    let coarse = world.palette.get_or_insert("coarse_dirt");
    let stone_slab = world.palette.get_or_insert("stone_brick_slab[type=bottom]");
    let planks = world.palette.get_or_insert("spruce_planks");
    let slab_w = world.palette.get_or_insert("spruce_slab[type=top]");
    let post = world.palette.get_or_insert("spruce_fence");
    let log = world.palette.get_or_insert("stripped_spruce_log[axis=y]");
    let wall_lan = world.palette.get_or_insert("stone_brick_wall");
    let lan = world.palette.get_or_insert("lantern[hanging=false]");
    let water_id = world.palette.get_or_insert("water");
    let fern = world.palette.get_or_insert("fern");
    let moss_carp = world.palette.get_or_insert("moss_carpet");

    let mut visited: HashSet<(i32, i32)> = HashSet::new();
    let mut blocks = 0usize;
    let mut lantern_count = 0usize;
    let mut accum_dist = 0.0f32;
    let mut next_step_dist = 0.0f32;
    let mut next_lantern_dist = 4.0f32;

    for seg in pts.windows(2) {
        let (ax, ay_opt, az) = seg[0];
        let (bx, by_opt, bz) = seg[1];
        let slen = ((bx - ax).powi(2) + (bz - az).powi(2)).sqrt().max(0.5);
        let steps = (slen * 2.5).ceil() as i32;
        let nx = -(bz - az) / slen;
        let nz = (bx - ax) / slen;

        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            let px = ax + (bx - ax) * t;
            let pz = az + (bz - az) * t;
            let py_hint = match (ay_opt, by_opt) {
                (Some(a), Some(b)) => Some(a + (b - a) * t),
                (Some(a), None) => Some(a),
                (None, Some(b)) => Some(b),
                (None, None) => None,
            };
            let step_d = slen / steps as f32;
            accum_dist += step_d;

            if style == "stepping_stones" {
                if accum_dist >= next_step_dist {
                    let ix = px.round() as i32;
                    let iz = pz.round() as i32;
                    if let Some(sy) = find_path_ground_y(world, ix, iz, py_hint) {
                        let is_water = world.get_id(ix, sy, iz) == water_id;
                        for (dx, dz) in [(0, 0), (1, 0), (0, 1)] {
                            if (dx + dz == 0 || hash2(ix + dx, iz + dz, seed) < 0.45)
                                && let Some(ty) =
                                    find_path_ground_y(world, ix + dx, iz + dz, Some(sy as f32))
                            {
                                world.set_id(
                                    ix + dx,
                                    ty,
                                    iz + dz,
                                    if is_water { msb } else { andesite },
                                );
                                if is_water {
                                    world.ground_down(ix + dx, ty, iz + dz, mcob, 6);
                                }
                                blocks += 1;
                            }
                        }
                    }
                    next_step_dist = accum_dist + 2.1 + hash2(ix, iz, seed.wrapping_add(13)) * 0.7;
                }
                continue;
            }

            let half_w = width * 0.5;
            let ir = (half_w + 1.2).ceil() as i32;
            for ox in -ir..=ir {
                for oz in -ir..=ir {
                    let wx = px.round() as i32 + ox;
                    let wz = pz.round() as i32 + oz;
                    let d = ((wx as f32 - px).powi(2) + (wz as f32 - pz).powi(2)).sqrt();
                    let n = hash2(wx, wz, seed.wrapping_add(47));
                    // Feathered organic edge (never a sterile ruler stripe!)
                    if d > half_w + (n - 0.5) * 0.75 {
                        continue;
                    }
                    if !visited.insert((wx, wz)) {
                        continue;
                    }
                    let Some(sy) = find_path_ground_y(world, wx, wz, py_hint) else {
                        continue;
                    };
                    let cur_id = world.get_id(wx, sy, wz);
                    let is_water = cur_id == water_id;

                    if style == "wooden_boardwalk" {
                        let deck_y = if is_water { sy + 1 } else { sy };
                        world.set_id(
                            wx,
                            deck_y,
                            wz,
                            if (wx + wz).rem_euclid(3) == 0 {
                                slab_w
                            } else {
                                planks
                            },
                        );
                        if is_water && (wx.rem_euclid(4) == 0 && wz.rem_euclid(2) == 0) {
                            world.ground_down(wx, deck_y - 1, wz, log, 8);
                        }
                        blocks += 1;
                    } else {
                        if is_water {
                            world.set_id(wx, sy, wz, msb);
                            world.ground_down(wx, sy, wz, mcob, 5);
                        } else {
                            let blk = match style {
                                "cobble" => {
                                    if n < 0.35 {
                                        cobble
                                    } else if n < 0.65 {
                                        mcob
                                    } else if n < 0.85 {
                                        andesite
                                    } else {
                                        gravel
                                    }
                                }
                                "gravel" => {
                                    if n < 0.55 {
                                        gravel
                                    } else if n < 0.82 {
                                        coarse
                                    } else {
                                        andesite
                                    }
                                }
                                _ => {
                                    // Weathered Jiangnan/classical flagstone
                                    if d > half_w * 0.78 && n < 0.45 {
                                        if n < 0.22 { coarse } else { mcob }
                                    } else if n < 0.34 {
                                        sb
                                    } else if n < 0.58 {
                                        csb
                                    } else if n < 0.76 {
                                        andesite
                                    } else {
                                        msb
                                    }
                                }
                            };
                            world.set_id(wx, sy, wz, blk);
                            // Clear wild grass right on the paved path surface
                            if sy < world.max_y_limit {
                                let above_bn = world
                                    .palette
                                    .vis(world.get_id(wx, sy + 1, wz))
                                    .base_name
                                    .as_str();
                                if matches!(
                                    above_bn,
                                    "short_grass" | "tall_grass" | "fern" | "dandelion" | "poppy"
                                ) {
                                    world.set_id(wx, sy + 1, wz, 0);
                                }
                            }
                        }
                        blocks += 1;
                    }
                }
            }

            // Border stone lanterns & mossy roadside accents every ~9 blocks (ONLY on open natural terrain!)
            if lanterns && accum_dist >= next_lantern_dist {
                let side = if lantern_count.is_multiple_of(2) {
                    1.0
                } else {
                    -1.0
                };
                let lx = (px + nx * (half_w + 1.4) * side).round() as i32;
                let lz = (pz + nz * (half_w + 1.4) * side).round() as i32;
                if let Some(lsy) = find_path_ground_y(world, lx, lz, py_hint)
                    && world.get_id(lx, lsy, lz) != water_id
                    && world.get_id(lx, lsy + 1, lz) == 0
                    && world.get_id(lx, lsy + 2, lz) == 0
                    && world.get_id(lx, lsy + 3, lz) == 0
                {
                    world.set_id(
                        lx,
                        lsy + 1,
                        lz,
                        if style == "wooden_boardwalk" {
                            post
                        } else {
                            wall_lan
                        },
                    );
                    world.set_id(lx, lsy + 2, lz, lan);
                    if world.get_id(lx + 1, lsy + 1, lz) == 0
                        && is_paveable_terrain(world, world.get_id(lx + 1, lsy, lz))
                    {
                        world.set_id(
                            lx + 1,
                            lsy + 1,
                            lz,
                            if lantern_count.is_multiple_of(2) {
                                fern
                            } else {
                                moss_carp
                            },
                        );
                    }
                    blocks += 2;
                    lantern_count += 1;
                }
                next_lantern_dist = accum_dist + 9.0;
            }
        }
    }

    // Touch stone_slab so palette doesn't warn unused
    let _ = stone_slab;

    json!({
        "kind": "garden_path",
        "style": style,
        "waypoints": pts.len(),
        "cells_paved": visited.len(),
        "lanterns_placed": lantern_count,
        "blocks_placed": blocks
    })
}

/// Scenic Garden Bridge Solver (`kind="garden_bridge" | "zigzag_bridge" | "timber_bridge"`).
/// Styles: `stone_arch` (江南青石拱桥), `timber_arch` (朱栏木拱桥), `zigzag_bridge` (九曲桥).
pub fn build_garden_bridge_with_report(world: &mut World, args: &Value) -> Value {
    let cx = j_i32(args, "cx", j_i32(args, "x", 0));
    let cz = j_i32(args, "cz", j_i32(args, "z", 0));
    let y0 = j_i32(args, "y", world.surface_y(cx, cz, None).max(63));
    let length = j_i32(args, "length", j_i32(args, "span", 15)).clamp(7, 45);
    let width = j_i32(args, "width", 4).clamp(3, 9);
    let arch_h = j_f32(args, "arch_height", (length as f32 * 0.22).clamp(2.0, 5.5)).clamp(1.0, 8.0);
    let axis = j_str(args, "axis", "x").to_lowercase();
    let raw_style = j_str(args, "style", j_str(args, "bridge_style", "stone_arch")).to_lowercase();
    let style = if raw_style.contains("zig")
        || raw_style.contains("曲桥")
        || j_str(args, "kind", "").contains("zigzag")
    {
        "zigzag_bridge"
    } else if raw_style.contains("timber")
        || raw_style.contains("wood")
        || raw_style.contains("木")
        || raw_style.contains("朱")
    {
        "timber_arch"
    } else {
        "stone_arch"
    };

    let along_z = axis == "z" || axis == "ns" || axis == "north" || axis == "south";
    let (dx_l, dz_l) = if along_z { (0, 1) } else { (1, 0) };
    let (dx_w, dz_w) = if along_z { (1, 0) } else { (0, 1) };
    let half_l = length / 2;
    let half_w = width / 2;

    let sb = world.palette.get_or_insert("stone_bricks");
    let sb_slab = world.palette.get_or_insert("stone_brick_slab[type=bottom]");
    let sb_slab_top = world.palette.get_or_insert("stone_brick_slab[type=top]");
    let sb_wall = world.palette.get_or_insert("stone_brick_wall");
    let chiseled = world.palette.get_or_insert("chiseled_stone_bricks");
    let planks = world.palette.get_or_insert("dark_oak_planks");
    let wood_slab = world.palette.get_or_insert("dark_oak_slab[type=bottom]");
    let red_rail = world.palette.get_or_insert("mangrove_fence");
    let timber_beam = world.palette.get_or_insert("stripped_dark_oak_log[axis=y]");
    let lan = world.palette.get_or_insert("lantern[hanging=false]");
    let mut blocks = 0usize;

    if style == "zigzag_bridge" {
        // Classic Nine-Turn Zigzag Garden Bridge (九曲桥) over lotus pond!
        let jog = (width + 1).clamp(3, 5);
        let seg1_end = -half_l / 3;
        let seg2_end = half_l / 3;
        let deck_y = y0 + 1;

        let mut place_deck = |w: &mut World, x: i32, z: i32, is_edge: bool, is_post: bool| {
            w.set_id(x, deck_y, z, if is_edge { sb } else { planks });
            blocks += 1;
            if is_post {
                w.set_id(x, deck_y + 1, z, chiseled);
                w.set_id(x, deck_y + 2, z, lan);
                w.ground_down(x, deck_y - 1, z, sb, 8);
                blocks += 2;
            } else if is_edge {
                w.set_id(x, deck_y + 1, z, sb_slab);
                blocks += 1;
            }
        };

        // 3 longitudinal spans + 2 perpendicular jogs
        for l in -half_l..=half_l {
            let lat_off = if l < seg1_end {
                -jog / 2
            } else if l <= seg2_end {
                jog / 2
            } else {
                -jog / 2
            };
            for w_off in -(half_w.min(1))..=(half_w.min(1)) {
                let bx = cx + dx_l * l + dx_w * (lat_off + w_off);
                let bz = cz + dz_l * l + dz_w * (lat_off + w_off);
                let edge = w_off.abs() == half_w.min(1);
                let post = edge && (l == -half_l || l == half_l || l == seg1_end || l == seg2_end);
                place_deck(world, bx, bz, edge, post);
            }
        }
        // Connect the two lateral jog steps smoothly
        for &joint_l in &[seg1_end, seg2_end] {
            for lat in (-jog / 2)..=(jog / 2) {
                for l_off in -1..=1 {
                    let bx = cx + dx_l * (joint_l + l_off) + dx_w * lat;
                    let bz = cz + dz_l * (joint_l + l_off) + dz_w * lat;
                    let edge = l_off.abs() == 1;
                    place_deck(world, bx, bz, edge, false);
                }
            }
        }
    } else {
        // Graceful Parabolic Arch Bridge (`stone_arch` or `timber_arch`)!
        let is_timber = style == "timber_arch";
        let deck_blk = if is_timber { planks } else { sb };
        let slab_blk = if is_timber { wood_slab } else { sb_slab };
        let rail_blk = if is_timber { red_rail } else { sb_wall };
        let pier_blk = if is_timber { timber_beam } else { sb };

        for l in -half_l..=half_l {
            let norm = l as f32 / half_l.max(1) as f32;
            let arch_f = (1.0 - norm * norm).max(0.0);
            let yf = y0 as f32 + arch_f * arch_h;
            let yi = yf.floor() as i32;
            let frac = yf - yi as f32;
            let is_abutment = l.abs() >= half_l - 1;
            let is_post = l == 0 || l.abs() == half_l || l.abs() == half_l / 2;

            for w_off in -half_w..=half_w {
                let bx = cx + dx_l * l + dx_w * w_off;
                let bz = cz + dz_l * l + dz_w * w_off;
                let is_edge = w_off.abs() == half_w;

                // Structural parabolic arch rib underneath deck
                world.set_id(
                    bx,
                    yi,
                    bz,
                    if is_edge || frac >= 0.45 {
                        deck_blk
                    } else {
                        sb_slab_top
                    },
                );
                if frac >= 0.5 && !is_edge {
                    world.set_id(bx, yi + 1, bz, slab_blk);
                    blocks += 1;
                }
                blocks += 1;

                // Grounded stone/timber abutments on both banks
                if is_abutment {
                    ground_onto_terrain(world, bx, yi - 1, bz, pier_blk, 8);
                } else if is_edge && l.abs() >= half_l - 3 {
                    // Graceful arch spandrel fill curving into banks
                    for sy in y0..yi {
                        world.set_id(bx, sy, bz, deck_blk);
                        blocks += 1;
                    }
                }

                // Clear headroom above deck so players walk smoothly across the arch!
                for cy in (yi + 2)..=(yi + 4) {
                    if cy <= world.max_y_limit {
                        let cid = world.get_id(bx, cy, bz);
                        if cid != 0 && world.palette.vis(cid).base_name == "water" {
                            world.set_id(bx, cy, bz, 0);
                        }
                    }
                }

                // Carved balustrade parapet & warm bridge lanterns
                if is_edge {
                    let rail_y = yi + 1;
                    world.set_id(bx, rail_y, bz, if is_post { chiseled } else { rail_blk });
                    blocks += 1;
                    if is_post {
                        world.set_id(bx, rail_y + 1, bz, lan);
                        blocks += 1;
                    }
                }
            }
        }
    }

    json!({
        "kind": "garden_bridge",
        "style": style,
        "center": [cx, y0, cz],
        "length": length,
        "width": width,
        "axis": if along_z { "z" } else { "x" },
        "blocks_placed": blocks
    })
}
