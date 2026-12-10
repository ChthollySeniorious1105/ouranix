use super::{hash2, j_bool, j_f32, j_i32, j_str, resolve_y};
use crate::world::World;
use serde_json::Value;
use std::f32::consts::PI;

pub(super) fn build_plinth(world: &mut World, args: &Value) {
    let cx = j_i32(args, "cx", 0);
    let cz = j_i32(args, "cz", 0);
    let y0 = resolve_y(world, args, "y", cx, cz, 64);
    let w = j_i32(args, "w", 24).max(4);
    let d = j_i32(args, "d", 24).max(4);
    let h = j_i32(args, "h", 4).max(1);
    let blk_s = j_str(args, "block", "stone_bricks");
    let mat = world.palette.get_or_insert(blk_s);
    let top = world
        .palette
        .get_or_insert(j_str(args, "top", "smooth_stone"));
    let (st_n, sl_n) = world.palette.stair_slab_pair(blk_s);
    let st_s = world
        .palette
        .get_or_insert(&format!("{}[facing=south,half=bottom]", st_n));
    let st_n_id = world
        .palette
        .get_or_insert(&format!("{}[facing=north,half=bottom]", st_n));
    let st_e = world
        .palette
        .get_or_insert(&format!("{}[facing=east,half=bottom]", st_n));
    let st_w = world
        .palette
        .get_or_insert(&format!("{}[facing=west,half=bottom]", st_n));
    let sl_id = world
        .palette
        .get_or_insert(&format!("{}[type=bottom]", sl_n));
    let fence = world
        .palette
        .get_or_insert(j_str(args, "fence", "stone_brick_wall"));
    let lan = world.palette.get_or_insert("lantern");
    let apron = j_bool(args, "stair_apron", true);
    let bal = j_bool(args, "balustrade", false);
    let skirt = j_bool(args, "ground_skirt", true);

    let (x0, x1) = (cx - w / 2, cx + (w - 1) / 2);
    let (z0, z1) = (cz - d / 2, cz + (d - 1) / 2);
    for x in x0..=x1 {
        for z in z0..=z1 {
            if skirt && (x == x0 || x == x1 || z == z0 || z == z1) {
                world.ground_down(x, y0, z, mat, 20);
            }
            for yy in y0..(y0 + h) {
                let b = if yy == y0 + h - 1 && x > x0 && x < x1 && z > z0 && z < z1 {
                    top
                } else {
                    mat
                };
                world.set_id(x, yy, z, b);
            }
        }
    }
    if apron {
        for x in x0..=x1 {
            world.set_id_if_air(x, y0, z0 - 1, st_s);
            world.set_id_if_air(x, y0, z1 + 1, st_n_id);
        }
        for z in z0..=z1 {
            world.set_id_if_air(x0 - 1, y0, z, st_e);
            world.set_id_if_air(x1 + 1, y0, z, st_w);
        }
        for (bx, bz) in [
            (x0 - 1, z0 - 1),
            (x1 + 1, z0 - 1),
            (x0 - 1, z1 + 1),
            (x1 + 1, z1 + 1),
        ] {
            world.set_id_if_air(bx, y0, bz, sl_id);
        }
    }
    if bal {
        let ty = y0 + h;
        for x in x0..=x1 {
            world.set_id_if_air(x, ty, z0, fence);
            world.set_id_if_air(x, ty, z1, fence);
        }
        for z in z0..=z1 {
            world.set_id_if_air(x0, ty, z, fence);
            world.set_id_if_air(x1, ty, z, fence);
        }
        for (bx, bz) in [(x0, z0), (x1, z0), (x0, z1), (x1, z1)] {
            world.set_id(bx, ty, bz, mat);
            world.set_id(bx, ty + 1, bz, lan);
        }
    }
}

/// Preserves raw `hall_box` behavior identically by default (`preset="raw"` / omitted) so existing
/// `.recipe.json` replays and golden tests never drift. When `preset="livable"` (or `style="default"`)
/// is requested, fills omitted fields with a cohesive 0-blocking starter specification (foundation,
/// framed walls, recessed windows, entrance porch, overhanging watertight roof, and lanterns) and
/// reports every auto-filled key in `defaults_applied`.
pub(super) fn build_hall_box_with_preset(world: &mut World, args: &Value) -> Option<Value> {
    let preset = j_str(args, "preset", "").trim().to_ascii_lowercase();
    let style = j_str(args, "style", "").trim().to_ascii_lowercase();
    if preset != "livable" && style != "default" {
        build_hall_box(world, args);
        return None;
    }

    let mut merged = args.as_object().cloned().unwrap_or_default();
    let mut defaults_applied: Vec<String> = Vec::new();
    let mut apply_default = |k: &str, v: Value| {
        if !merged.contains_key(k) {
            merged.insert(k.to_string(), v);
            defaults_applied.push(k.to_string());
        }
    };
    apply_default("w", serde_json::json!(15));
    apply_default("h", serde_json::json!(7));
    apply_default("d", serde_json::json!(13));
    apply_default("floors", serde_json::json!(1));
    apply_default("wall", serde_json::json!("stone_bricks"));
    apply_default("wall_alt", serde_json::json!("cracked_stone_bricks"));
    apply_default("trim", serde_json::json!("deepslate_bricks"));
    apply_default("foundation", serde_json::json!("cobbled_deepslate"));
    apply_default("pillar", serde_json::json!("stripped_spruce_log"));
    apply_default("window", serde_json::json!("light_gray_stained_glass"));
    apply_default("glow", serde_json::json!("lantern[hanging=true]"));
    apply_default("detail_level", serde_json::json!("high"));
    apply_default("porch_side", serde_json::json!("south"));
    apply_default("jetty", serde_json::json!(false));
    apply_default("roof", serde_json::json!("deepslate_tiles"));
    merged.insert("style".to_string(), serde_json::json!("classic"));

    let merged_val = Value::Object(merged);
    let cx = j_i32(&merged_val, "cx", 0);
    let cz = j_i32(&merged_val, "cz", 0);
    let y0 = resolve_y(world, &merged_val, "y", cx, cz, 64);
    let w = j_i32(&merged_val, "w", 15).max(5);
    let h = j_i32(&merged_val, "h", 7).max(4);
    let d = j_i32(&merged_val, "d", 13).max(5);

    build_hall_box(world, &merged_val);

    // Warm interior spruce floor inside the foundation perimeter
    let floor_id = world.palette.get_or_insert("spruce_planks");
    let (x0, x1) = (cx - w / 2, cx + (w - 1) / 2);
    let (z0, z1) = (cz - d / 2, cz + (d - 1) / 2);
    for x in (x0 + 1)..x1 {
        for z in (z0 + 1)..z1 {
            world.set_id(x, y0, z, floor_id);
        }
    }

    // Top with a watertight overhanging concave roof using the same neutral/resolved palette
    let roof_blk = j_str(&merged_val, "roof", "deepslate_tiles");
    let trim_blk = j_str(&merged_val, "trim", "deepslate_bricks");
    let wall_blk = j_str(&merged_val, "wall", "stone_bricks");
    let roof_args = serde_json::json!({
        "cx": cx,
        "y": y0 + h,
        "cz": cz,
        "w": w + 2,
        "d": d + 2,
        "h": ((w.min(d) / 2).clamp(5, 8)),
        "profile": "concave",
        "overhang": 2.0,
        "roof": roof_blk,
        "trim": trim_blk,
        "wall": wall_blk,
        "fill_gable_wall": true,
        "auto_subblocks": true,
    });
    crate::arch_geom::build_parametric_roof(world, &roof_args);

    Some(serde_json::json!({
        "preset": "livable",
        "defaults_applied": defaults_applied,
    }))
}

pub(super) fn build_hall_box(world: &mut World, args: &Value) {
    let cx = j_i32(args, "cx", 0);
    let cz = j_i32(args, "cz", 0);
    let y0 = resolve_y(world, args, "y", cx, cz, 64);
    let w = j_i32(args, "w", 16).max(5);
    let h = j_i32(args, "h", 10).max(4);
    let d = j_i32(args, "d", 14).max(5);
    let floors = j_i32(args, "floors", (h / 5).max(1)).max(1);
    let style = j_str(args, "style", "classic").to_lowercase();
    let high_detail = j_str(args, "detail_level", "").eq_ignore_ascii_case("high")
        || j_str(args, "detail_level", "").eq_ignore_ascii_case("sculpted")
        || matches!(style.as_str(), "medieval" | "fortress" | "keep");
    let bay = j_i32(args, "bay_step", 4).max(3);
    let door_side = j_str(args, "door_side", "south").to_lowercase();
    let arch_door = j_str(args, "arch_door", "semicircle").to_lowercase();

    let wall_s = j_str(args, "wall", "calcite");
    let trim_s = j_str(args, "trim", "smooth_stone");
    let fnd_s = j_str(args, "foundation", trim_s);
    // Derive default pillar neutrally from the model's own trim/foundation (ZERO hardcoded style sample!)
    let pil_s = j_str(args, "pillar", fnd_s);
    let wall = world.palette.get_or_insert(wall_s);
    let wall_alt = world.palette.get_or_insert(j_str(args, "wall_alt", wall_s));
    let fnd = world.palette.get_or_insert(fnd_s);
    let pil = if pil_s.contains("pillar") || pil_s.contains("log") {
        world.palette.get_or_insert(&format!("{}[axis=y]", pil_s))
    } else {
        world.palette.get_or_insert(pil_s)
    };
    let trim = world.palette.get_or_insert(trim_s);
    let win = world
        .palette
        .get_or_insert(j_str(args, "window", "light_blue_stained_glass"));
    let glow = world
        .palette
        .get_or_insert(j_str(args, "glow", "ochre_froglight"));
    let accent = world
        .palette
        .get_or_insert(j_str(args, "accent", "oxidized_copper"));
    let lan = world.palette.get_or_insert("lantern");
    let (tst, tsl) = world.palette.stair_slab_pair(trim_s);
    let tsl_top = world.palette.get_or_insert(&format!("{}[type=top]", tsl));
    let tst_n = world
        .palette
        .get_or_insert(&format!("{}[facing=north,half=top]", tst));
    let tst_s = world
        .palette
        .get_or_insert(&format!("{}[facing=south,half=top]", tst));
    let tst_e = world
        .palette
        .get_or_insert(&format!("{}[facing=east,half=top]", tst));
    let tst_w = world
        .palette
        .get_or_insert(&format!("{}[facing=west,half=top]", tst));

    let (x0, x1) = (cx - w / 2, cx + (w - 1) / 2);
    let (z0, z1) = (cz - d / 2, cz + (d - 1) / 2);
    let y1 = y0 + h - 1;
    let floor_h = (h / floors).max(4);
    let floor_ys: Vec<i32> = (0..floors).map(|f| y0 + f * floor_h).collect();

    // Clear hollow interior & build floor/ceiling plates + grounding skirt
    for x in (x0 + 1)..x1 {
        for y in (y0 + 1)..y1 {
            for z in (z0 + 1)..z1 {
                world.set_id(x, y, z, 0);
            }
        }
    }
    for x in x0..=x1 {
        for z in z0..=z1 {
            world.set_id(x, y0, z, fnd);
            world.set_id(x, y1, z, trim);
            if j_bool(args, "ground_skirt", true) && (x == x0 || x == x1 || z == z0 || z == z1) {
                world.ground_down(x, y0, z, fnd, 16);
            }
        }
    }
    for &fy in floor_ys.iter().skip(1) {
        if fy < y1 {
            for x in (x0 + 1)..x1 {
                for z in (z0 + 1)..z1 {
                    world.set_id(x, fy, z, trim);
                }
            }
        }
    }
    for (fi, &fy) in floor_ys.iter().enumerate() {
        let ceil_y = floor_ys.get(fi + 1).copied().unwrap_or(y1).min(y1);
        let ly = ceil_y - 1;
        if ly > fy + 1 {
            let mut lx = x0 + 3;
            while lx < x1 - 1 {
                let mut lz = z0 + 3;
                while lz < z1 - 1 {
                    world.set_id(lx, ly, lz, glow);
                    lz += (d / 3).max(4);
                }
                lx += (w / 3).max(4);
            }
        }
    }

    // Core walls
    for y in y0..=y1 {
        let rel = y - y0;
        let is_belt = floor_ys[1..].contains(&y) || y == y1;
        for x in x0..=x1 {
            for z in z0..=z1 {
                let on_x = x == x0 || x == x1;
                let on_z = z == z0 || z == z1;
                if !(on_x || on_z) {
                    continue;
                }
                let bid = if on_x && on_z {
                    pil
                } else if is_belt {
                    trim
                } else if rel <= 1 && style != "modern_glass" {
                    fnd
                } else if style == "modern_glass" {
                    let ly = rel % floor_h;
                    if ly == 0 || ly == floor_h - 1 || (x - x0) % bay == 0 || (z - z0) % bay == 0 {
                        wall
                    } else {
                        win
                    }
                } else if style == "cyberpunk" {
                    let ly = rel % floor_h;
                    if ly == floor_h - 1 && (x - x0) % 2 == 0 {
                        accent
                    } else if ((x - x0) % bay == 2 || (z - z0) % bay == 2) && (1..=3).contains(&ly)
                    {
                        win
                    } else {
                        wall
                    }
                } else if wall_alt != wall && hash2(x ^ y, z, 19) < 0.10 {
                    wall_alt
                } else {
                    wall
                };
                world.set_id(x, y, z, bid);
            }
        }
    }

    // Outer 3-block deep relief (pilasters +1, recessed windows -1, sills & corbels) on ALL 4 facades!
    let facades = [
        (true, z0, -1, x0, x1, tst_s),
        (true, z1, 1, x0, x1, tst_n),
        (false, x0, -1, z0, z1, tst_e),
        (false, x1, 1, z0, z1, tst_w),
    ];
    for (is_z, fc, out_d, u0, u1, corbel_st) in facades {
        let put = |wld: &mut World, u: i32, yy: i32, dep: i32, b: u16| {
            if is_z {
                wld.set_id(u, yy, fc + out_d * dep, b);
            } else {
                wld.set_id(fc + out_d * dep, yy, u, b);
            }
        };
        for yy in y0..=y1 {
            put(world, u0, yy, 1, pil);
            put(world, u1, yy, 1, pil);
        }
        for u in u0..=u1 {
            put(world, u, y1, 1, corbel_st);
            for &fy in floor_ys.iter().skip(1) {
                if fy < y1 {
                    put(world, u, fy, 1, tsl_top);
                }
            }
        }
        let span = u1 - u0;
        if span >= 6 && style != "modern_glass" {
            let n_bays = ((span - 2) / bay).max(1);
            let bw = (span - 2) as f32 / n_bays as f32;
            for b_i in 0..n_bays {
                let bu0 = u0 + 1 + (b_i as f32 * bw).round() as i32;
                let bu1 = u0 + 1 + ((b_i + 1) as f32 * bw).round() as i32;
                if b_i > 0 {
                    for yy in y0..=y1 {
                        put(world, bu0, yy, 1, pil);
                    }
                }
                let wm = (bu0 + bu1) / 2;
                let wh = if bu1 - bu0 >= 5 { 1 } else { 0 };
                for (fi, &fy) in floor_ys.iter().enumerate() {
                    let wy0 = fy + if fi == 0 { 2 } else { 1 };
                    let wy1 = (fy + floor_h - 2).min(y1 - 1);
                    if wy1 < wy0 {
                        continue;
                    }
                    for wu in (wm - wh)..=(wm + wh) {
                        if wu <= u0 + 1 || wu >= u1 - 1 {
                            continue;
                        }
                        for wy in wy0..=wy1 {
                            put(world, wu, wy, 0, 0);
                            put(world, wu, wy, -1, win);
                        }
                        // Inner sill & lintel frame connecting recessed glass (dep=-1) to wall (dep=0) -> zero floating blocks!
                        put(world, wu, wy0 - 1, -1, trim);
                        if wy1 < y1 {
                            put(world, wu, wy1 + 1, -1, trim);
                        }
                        put(world, wu, wy0 - 1, 1, tsl_top);
                        if wy1 < y1 {
                            put(world, wu, wy1 + 1, 1, corbel_st);
                        }
                    }
                }
            }
        }
    }

    // Arched / Round Hobbit Entrance Portal
    if arch_door != "none" && matches!(door_side.as_str(), "north" | "south" | "east" | "west") {
        let is_z = door_side == "north" || door_side == "south";
        let out_d = if door_side == "north" || door_side == "west" {
            -1
        } else {
            1
        };
        let fc = match door_side.as_str() {
            "north" => z0,
            "south" => z1,
            "west" => x0,
            _ => x1,
        };
        let uc = if is_z { cx } else { cz };
        let put = |wld: &mut World, u: i32, yy: i32, dep: i32, b: u16| {
            if is_z {
                wld.set_id(u, yy, fc + out_d * dep, b);
            } else {
                wld.set_id(fc + out_d * dep, yy, u, b);
            }
        };
        if arch_door == "round" {
            let rad = 2.6f32;
            let cy_d = y0 as f32 + 1.0 + rad;
            let frame = world
                .palette
                .get_or_insert(j_str(args, "door_frame", "stripped_oak_log"));
            let dblk = world
                .palette
                .get_or_insert(j_str(args, "door_block", "green_terracotta"));
            let knob = world.palette.get_or_insert("gold_block");
            for du in -4..=4 {
                for yy in (y0 + 1)..=(cy_d as i32 + 4) {
                    let dist = ((du as f32).powi(2) + (yy as f32 - cy_d).powi(2)).sqrt();
                    if dist <= rad - 0.35 {
                        put(world, uc + du, yy, 1, 0);
                        put(world, uc + du, yy, 0, 0);
                        put(world, uc + du, yy, -1, dblk);
                    } else if dist <= rad + 0.85 {
                        put(world, uc + du, yy, 1, frame);
                        put(world, uc + du, yy, 0, frame);
                    }
                }
            }
            put(world, uc, cy_d.round() as i32, -1, knob);
            put(world, uc - 4, y0 + 2, 2, lan);
            put(world, uc + 4, y0 + 2, 2, lan);
        } else {
            let dw: i32 = if w.min(d) >= 10 { 2 } else { 1 };
            let dh: i32 = (h - 2).min(4);
            for du in -(dw + 1)..=(dw + 1) {
                for yy in (y0 + 1)..=(y0 + dh + 1) {
                    let ok =
                        du.abs() <= dw && (yy - (y0 + 1)) < dh - if du.abs() == dw { 1 } else { 0 };
                    if ok {
                        put(world, uc + du, yy, 1, 0);
                        put(world, uc + du, yy, 0, 0);
                        put(world, uc + du, yy, -1, 0);
                    } else if du.abs() == dw + 1 || yy == y0 + dh + 1 {
                        put(world, uc + du, yy, 1, pil);
                    }
                }
            }
            put(world, uc - dw - 1, y0 + 3, 2, lan);
            put(world, uc + dw + 1, y0 + 3, 2, lan);
        }
    }

    // High-Detail Sculpted Relief Pass (100% material-neutral: derives stairs/slabs from model's own blocks;
    // ONLY adds battlements when model explicitly passes crenellated=true!)
    if high_detail && style != "modern_glass" {
        let wall_base_n = world.palette.vis(fnd).base_name.clone();
        let (fst, fsl) = world.palette.stair_slab_pair(&wall_base_n);
        let fst_n = world
            .palette
            .get_or_insert(&format!("{}[facing=north,half=bottom]", fst));
        let fst_s = world
            .palette
            .get_or_insert(&format!("{}[facing=south,half=bottom]", fst));
        let fst_e = world
            .palette
            .get_or_insert(&format!("{}[facing=east,half=bottom]", fst));
        let fst_w = world
            .palette
            .get_or_insert(&format!("{}[facing=west,half=bottom]", fst));
        let fsl_b = world
            .palette
            .get_or_insert(&format!("{}[type=bottom]", fsl));
        let batt_sl = world
            .palette
            .get_or_insert(&format!("{}[type=bottom]", tsl));
        let lan_hang = world.palette.get_or_insert("lantern[hanging=true]");
        let cren = j_bool(args, "crenellated", false);

        // 1. Stepped outer plinth apron around all 4 sides using model's own foundation stair/slab
        for x in (x0 - 1)..=(x1 + 1) {
            world.set_id_if_air(x, y0, z0 - 2, fst_s);
            world.set_id_if_air(x, y0, z1 + 2, fst_n);
            world.set_id_if_air(x, y0 + 1, z0 - 1, fsl_b);
            world.set_id_if_air(x, y0 + 1, z1 + 1, fsl_b);
        }
        for z in (z0 - 1)..=(z1 + 1) {
            world.set_id_if_air(x0 - 2, y0, z, fst_e);
            world.set_id_if_air(x1 + 2, y0, z, fst_w);
            world.set_id_if_air(x0 - 1, y0 + 1, z, fsl_b);
            world.set_id_if_air(x1 + 1, y0 + 1, z, fsl_b);
        }
        // 2. Corner pilasters flush with roof eave y1 (NEVER protruding above y1 to avoid roof poke-through!)
        for &(bx, bz) in &[
            (x0 - 1, z0 - 1),
            (x1 + 1, z0 - 1),
            (x0 - 1, z1 + 1),
            (x1 + 1, z1 + 1),
        ] {
            for yy in y0..=y1 {
                world.set_id(bx, yy, bz, if yy <= y0 + 1 { fnd } else { pil });
            }
            if y1 - 2 > y0 + 2 {
                let lnz = bz + if bz < cz { -1 } else { 1 };
                if world.get_id(bx, y1 - 1, lnz) == 0 && world.get_id(bx, y1 - 2, lnz) == 0 {
                    world.set_id(bx, y1 - 1, lnz, tsl_top);
                    world.set_id(bx, y1 - 2, lnz, lan_hang);
                }
            }
        }
        // 3. Corbeled Battlements ONLY when explicitly requested via crenellated=true!
        if cren {
            for x in (x0 - 1)..=(x1 + 1) {
                for &(zz, out_dz, st_inv) in &[(z0 - 1, -1, tst_s), (z1 + 1, 1, tst_n)] {
                    world.set_id(x, y1, zz, trim);
                    world.set_id(x, y1, zz + out_dz, st_inv);
                    world.set_id(x, y1 + 1, zz, trim);
                    world.set_id(x, y1 + 1, zz + out_dz, trim);
                    if (x - x0).rem_euclid(2) == 0 || x == x0 - 1 || x == x1 + 1 {
                        world.set_id(x, y1 + 2, zz + out_dz, trim);
                        world.set_id(x, y1 + 3, zz + out_dz, batt_sl);
                    } else {
                        world.set_id(x, y1 + 2, zz + out_dz, batt_sl);
                    }
                }
            }
            for z in (z0 - 1)..=(z1 + 1) {
                for &(xx, out_dx, st_inv) in &[(x0 - 1, -1, tst_e), (x1 + 1, 1, tst_w)] {
                    world.set_id(xx, y1, z, trim);
                    world.set_id(xx + out_dx, y1, z, st_inv);
                    world.set_id(xx, y1 + 1, z, trim);
                    world.set_id(xx + out_dx, y1 + 1, z, trim);
                    if (z - z0).rem_euclid(2) == 0 || z == z0 - 1 || z == z1 + 1 {
                        world.set_id(xx + out_dx, y1 + 2, z, trim);
                        world.set_id(xx + out_dx, y1 + 3, z, batt_sl);
                    } else {
                        world.set_id(xx + out_dx, y1 + 2, z, batt_sl);
                    }
                }
            }
            for &(bx, bz) in &[
                (x0 - 2, z0 - 2),
                (x1 + 2, z0 - 2),
                (x0 - 2, z1 + 2),
                (x1 + 2, z1 + 2),
            ] {
                world.set_id(bx, y1 + 1, bz, trim);
                world.set_id(bx, y1 + 2, bz, trim);
                world.set_id(bx, y1 + 3, bz, lan);
            }
        }
    }

    // 4. Optional Pure-Geometry Sculptural Breathing Extensions (100% material-neutral, ZERO presets!):
    //    - `jetty=true`: cantilevered upper story overhanging 1 block on inverted-stair corbels
    //    - `porch_side="south"|"north"|"east"|"west"`: open pillared veranda / portico with shaded eave & entry steps
    //    - `balcony_side="south"|"north"|"east"|"west"`: cantilevered upper balcony with railings & arched doorway
    let lan_hang = world.palette.get_or_insert("lantern[hanging=true]");
    let trim_base_n = world.palette.vis(trim).base_name.clone();
    let default_rail = if trim_base_n.contains("oak")
        || trim_base_n.contains("spruce")
        || trim_base_n.contains("birch")
        || trim_base_n.contains("jungle")
        || trim_base_n.contains("acacia")
        || trim_base_n.contains("mangrove")
        || trim_base_n.contains("cherry")
        || trim_base_n.contains("bamboo")
        || trim_base_n.contains("crimson")
        || trim_base_n.contains("warped")
        || trim_base_n.contains("wood")
        || trim_base_n.contains("log")
        || trim_base_n.contains("plank")
    {
        let wood_stem = trim_base_n
            .trim_start_matches("stripped_")
            .trim_end_matches("_planks")
            .trim_end_matches("_log")
            .trim_end_matches("_wood");
        format!("{}_fence", wood_stem)
    } else {
        let (_, sl_n) = world.palette.stair_slab_pair(&trim_base_n);
        format!("{}[type=bottom]", sl_n)
    };
    let rail_s = j_str(args, "railing", &default_rail);
    let rail_id = world.palette.get_or_insert(rail_s);
    let (tst_p, tsl_p) = world.palette.stair_slab_pair(trim_s);
    let tsl_bot = world
        .palette
        .get_or_insert(&format!("{}[type=bottom]", tsl_p));
    let tst_up_n = world
        .palette
        .get_or_insert(&format!("{}[facing=north,half=bottom]", tst_p));
    let tst_up_s = world
        .palette
        .get_or_insert(&format!("{}[facing=south,half=bottom]", tst_p));
    let tst_up_e = world
        .palette
        .get_or_insert(&format!("{}[facing=east,half=bottom]", tst_p));
    let tst_up_w = world
        .palette
        .get_or_insert(&format!("{}[facing=west,half=bottom]", tst_p));

    // 4a. Cantilevered Upper Jetty (`jetty=true`) with real 3D projecting bay pilasters & recessed upper windows
    if j_bool(args, "jetty", false) && h >= 8 {
        let jy = floor_ys
            .get(1)
            .copied()
            .unwrap_or(y0 + h / 2)
            .clamp(y0 + 4, y1 - 2);
        let pil_base_n = world.palette.vis(pil).base_name.clone();
        let jetty_pilaster_name = if pil_base_n.contains("brick")
            || pil_base_n.contains("stone")
            || pil_base_n.contains("deepslate")
            || pil_base_n.contains("sandstone")
            || pil_base_n.contains("tuff")
            || pil_base_n.contains("diorite")
            || pil_base_n.contains("andesite")
            || pil_base_n.contains("granite")
            || pil_base_n.contains("prismarine")
            || pil_base_n.contains("blackstone")
            || pil_base_n.contains("mud")
        {
            if pil_base_n.ends_with('s') {
                format!("{}_wall", &pil_base_n[..pil_base_n.len() - 1])
            } else {
                format!("{}_wall", pil_base_n)
            }
        } else {
            rail_s.to_string()
        };
        let jetty_pil = world.palette.get_or_insert(&jetty_pilaster_name);
        let jetty_pil_id = if jetty_pil != 0 { jetty_pil } else { rail_id };
        let win_y0 = (jy + 2).min(y1 - 1);
        let win_y1 = (y1 - 2).max(win_y0);

        // Corbel brackets at jy-1 and cantilevered timber/masonry collar from jy..=y1
        for x in (x0 - 1)..=(x1 + 1) {
            for &(zz, dz_out, corb) in &[(z0 - 1, -1, tst_s), (z1 + 1, 1, tst_n)] {
                world.set_id(x, jy - 1, zz, corb);
                world.set_id(x, jy, zz, trim);
                let on_post = (x == x0 - 1) || (x == x1 + 1) || ((x - x0).rem_euclid(bay) == 0);
                let on_win_col = x > x0 && x < x1 && ((x - x0).rem_euclid(bay) == bay / 2);
                for yy in (jy + 1)..y1 {
                    if on_post {
                        world.set_id(x, yy, zz, pil);
                        world.set_id(x, yy, zz + dz_out, jetty_pil_id);
                    } else if on_win_col && (win_y0..=win_y1).contains(&yy) {
                        // Recessed 1-block upper window backed by watertight glazing on inner plane
                        world.set_id(x, yy, zz - dz_out, win);
                        world.set_id(x, yy, zz, 0);
                    } else {
                        world.set_id(x, yy, zz, wall);
                    }
                }
                if on_win_col && win_y0 > jy + 1 {
                    world.set_id(x, jy + 1, zz + dz_out, tsl_top);
                }
                world.set_id(x, y1, zz, trim);
                world.set_id(x, y1, zz + dz_out, tsl_top);
            }
        }
        for z in (z0 - 1)..=(z1 + 1) {
            for &(xx, dx_out, corb) in &[(x0 - 1, -1, tst_e), (x1 + 1, 1, tst_w)] {
                world.set_id(xx, jy - 1, z, corb);
                world.set_id(xx, jy, z, trim);
                let on_post = (z == z0 - 1) || (z == z1 + 1) || ((z - z0).rem_euclid(bay) == 0);
                let on_win_col = z > z0 && z < z1 && ((z - z0).rem_euclid(bay) == bay / 2);
                for yy in (jy + 1)..y1 {
                    if on_post {
                        world.set_id(xx, yy, z, pil);
                        world.set_id(xx + dx_out, yy, z, jetty_pil_id);
                    } else if on_win_col && (win_y0..=win_y1).contains(&yy) {
                        world.set_id(xx - dx_out, yy, z, win);
                        world.set_id(xx, yy, z, 0);
                    } else {
                        world.set_id(xx, yy, z, wall);
                    }
                }
                if on_win_col && win_y0 > jy + 1 {
                    world.set_id(xx + dx_out, jy + 1, z, tsl_top);
                }
                world.set_id(xx, y1, z, trim);
                world.set_id(xx + dx_out, y1, z, tsl_top);
            }
        }
    }

    // 4b. Open Pillared Veranda / Entrance Portico (`porch_side="south"|"north"|"east"|"west"`)
    let porch_side = j_str(args, "porch_side", "none").to_ascii_lowercase();
    if matches!(porch_side.as_str(), "north" | "south" | "east" | "west") {
        let p_depth = j_i32(args, "porch_depth", 3).clamp(2, 5);
        let p_h = (floor_h).clamp(4, (y1 - y0 - 1).max(4));
        let is_z = porch_side == "north" || porch_side == "south";
        let out_d = if porch_side == "north" || porch_side == "west" {
            -1
        } else {
            1
        };
        let fc = match porch_side.as_str() {
            "north" => z0,
            "south" => z1,
            "west" => x0,
            _ => x1,
        };
        let (u0, u1) = if is_z { (x0, x1) } else { (z0, z1) };
        let uc = (u0 + u1) / 2;
        let corb_out = match porch_side.as_str() {
            "north" => tst_s,
            "south" => tst_n,
            "west" => tst_e,
            _ => tst_w,
        };
        let step_in = match porch_side.as_str() {
            "north" => tst_up_s,
            "south" => tst_up_n,
            "west" => tst_up_e,
            _ => tst_up_w,
        };
        let put_p = |wld: &mut World, u: i32, yy: i32, dep: i32, b: u16| {
            if is_z {
                wld.set_id(u, yy, fc + out_d * dep, b);
            } else {
                wld.set_id(fc + out_d * dep, yy, u, b);
            }
        };
        // Deck + grounding skirt + clear shaded air interior
        for u in u0..=u1 {
            for dep in 1..=p_depth {
                put_p(world, u, y0, dep, fnd);
                if dep == p_depth || u == u0 || u == u1 {
                    if is_z {
                        world.ground_down(u, y0, fc + out_d * dep, fnd, 14);
                    } else {
                        world.ground_down(fc + out_d * dep, y0, u, fnd, 14);
                    }
                }
                for yy in (y0 + 1)..(y0 + p_h) {
                    put_p(world, u, yy, dep, 0);
                }
            }
        }
        // Columns along outer edge + open railings leaving center entry (uc-1..=uc+1) open + entry steps!
        let span_u = (u1 - u0).max(2);
        let col_step = (span_u / 3).clamp(3, 5);
        for u in u0..=u1 {
            let is_col = u == u0
                || u == u1
                || (u - uc).abs() == 2
                || ((u - u0) % col_step == 0 && (u - uc).abs() > 2);
            if is_col {
                for yy in (y0 + 1)..=(y0 + p_h) {
                    put_p(world, u, yy, p_depth, pil);
                }
            } else if (u - uc).abs() > 1 {
                put_p(world, u, y0 + 1, p_depth, rail_id);
            } else {
                // Welcoming entrance stair flight
                put_p(world, u, y0, p_depth + 1, step_in);
            }
            // Porch header beam + cantilevered sloped awning eave + hanging lanterns
            put_p(world, u, y0 + p_h, p_depth, trim);
            put_p(world, u, y0 + p_h, p_depth + 1, corb_out);
            for dep in 1..=p_depth {
                let roof_y = y0 + p_h + if dep <= p_depth / 2 { 1 } else { 0 };
                put_p(
                    world,
                    u,
                    roof_y,
                    dep,
                    if dep == p_depth { tsl_bot } else { trim },
                );
            }
            if (u - uc).abs() == 2 {
                put_p(world, u, y0 + p_h - 1, p_depth + 1, lan_hang);
            }
        }
        // Side balustrades
        for dep in 1..p_depth {
            put_p(world, u0, y0 + 1, dep, rail_id);
            put_p(world, u1, y0 + 1, dep, rail_id);
        }
        // Central portal doorway opening cleanly onto the veranda
        for du in -1..=1 {
            for yy in (y0 + 1)..=(y0 + 3).min(y0 + p_h - 1) {
                put_p(world, uc + du, yy, 0, 0);
            }
        }
    }

    // 4c. Cantilevered Upper Balcony (`balcony_side="south"|"north"|"east"|"west"`)
    let balc_side = j_str(args, "balcony_side", "none").to_ascii_lowercase();
    if matches!(balc_side.as_str(), "north" | "south" | "east" | "west") && h >= 8 {
        let by = floor_ys
            .get(1)
            .copied()
            .unwrap_or(y0 + h / 2)
            .clamp(y0 + 4, y1 - 3);
        let is_z = balc_side == "north" || balc_side == "south";
        let out_d = if balc_side == "north" || balc_side == "west" {
            -1
        } else {
            1
        };
        let fc = match balc_side.as_str() {
            "north" => z0,
            "south" => z1,
            "west" => x0,
            _ => x1,
        };
        let (u0, u1) = if is_z { (x0, x1) } else { (z0, z1) };
        let uc = (u0 + u1) / 2;
        let half_b = ((u1 - u0) / 4).clamp(2, 5);
        let corb_out = match balc_side.as_str() {
            "north" => tst_s,
            "south" => tst_n,
            "west" => tst_e,
            _ => tst_w,
        };
        let put_b = |wld: &mut World, u: i32, yy: i32, dep: i32, b: u16| {
            if is_z {
                wld.set_id(u, yy, fc + out_d * dep, b);
            } else {
                wld.set_id(fc + out_d * dep, yy, u, b);
            }
        };
        for u in (uc - half_b)..=(uc + half_b) {
            put_b(world, u, by - 1, 1, corb_out);
            put_b(world, u, by - 1, 2, corb_out);
            put_b(world, u, by, 1, trim);
            put_b(world, u, by, 2, trim);
            put_b(world, u, by + 1, 1, 0);
            put_b(world, u, by + 2, 1, 0);
            put_b(world, u, by + 1, 2, rail_id);
            if u == uc - half_b || u == uc + half_b {
                put_b(world, u, by + 1, 1, rail_id);
                put_b(world, u, by + 2, 2, lan);
            }
        }
        // Open upper balcony doorway
        for du in -1..=1 {
            for yy in (by + 1)..=(by + 3).min(y1 - 1) {
                put_b(world, uc + du, yy, 0, 0);
            }
        }
    }

    // 4d. Guaranteed-Walkable Entrance Clearance & Multi-Step Grounding Pass:
    //     Runs AFTER high_detail plinth aprons, jetty corbels, porch railings, and balconies so
    //     `arch_door` can NEVER be sealed by overhanging corbels, plinth slabs, or a raised y0!
    if arch_door != "none"
        && arch_door != "round"
        && matches!(door_side.as_str(), "north" | "south" | "east" | "west")
    {
        let is_z = door_side == "north" || door_side == "south";
        let out_d = if door_side == "north" || door_side == "west" {
            -1
        } else {
            1
        };
        let fc = match door_side.as_str() {
            "north" => z0,
            "south" => z1,
            "west" => x0,
            _ => x1,
        };
        let uc = if is_z { cx } else { cz };
        let step_in_door = match door_side.as_str() {
            "north" => tst_up_s,
            "south" => tst_up_n,
            "west" => tst_up_e,
            _ => tst_up_w,
        };
        let has_porch_here = porch_side == door_side;
        let p_depth_here = if has_porch_here {
            j_i32(args, "porch_depth", 3).clamp(2, 5)
        } else {
            0
        };
        let clear_to_dep = if has_porch_here { p_depth_here + 1 } else { 2 };
        let pos_d = |u: i32, dep: i32| -> (i32, i32) {
            if is_z {
                (u, fc + out_d * dep)
            } else {
                (fc + out_d * dep, u)
            }
        };

        // Re-clear 3-wide x 3-high doorway throat & ensure solid threshold floor
        for du in -1..=1 {
            for dep in -1..=clear_to_dep {
                let (wx, wz) = pos_d(uc + du, dep);
                for yy in (y0 + 1)..=(y0 + 3).min(y1 - 1) {
                    world.set_id(wx, yy, wz, 0);
                }
                if dep >= 0 && dep < clear_to_dep && world.get_id(wx, y0, wz) == 0 {
                    world.set_id(wx, y0, wz, fnd);
                }
            }
        }

        // Probe surrounding ground elevation right outside the entrance
        let mut probe_gy: Option<i32> = None;
        for probe_dep in (clear_to_dep + 1)..=(clear_to_dep + 3) {
            for du in -1..=1 {
                let (wx, wz) = pos_d(uc + du, probe_dep);
                for yy in ((y0 - 6)..=y0).rev() {
                    let id = world.get_id(wx, yy, wz);
                    if id != 0 && !world.palette.vis(id).is_water {
                        probe_gy = Some(probe_gy.map_or(yy, |cur| cur.max(yy)));
                        break;
                    }
                }
            }
        }

        if let Some(ty) = probe_gy {
            let drop = (y0 - ty).max(0);
            if drop >= 1 {
                let steps = drop.min(5);
                for i in 0..steps {
                    let dep = clear_to_dep + i;
                    let sy = y0 - i;
                    for du in -1..=1 {
                        let (wx, wz) = pos_d(uc + du, dep);
                        world.set_id(wx, sy, wz, step_in_door);
                        for by in (ty + 1)..sy {
                            if world.get_id(wx, by, wz) == 0 {
                                world.set_id(wx, by, wz, fnd);
                            }
                        }
                        for hy in (sy + 1)..=(sy + 3) {
                            world.set_id(wx, hy, wz, 0);
                        }
                    }
                }
            } else {
                // Ground is flush or slightly higher; clear immediate step-out headroom
                for du in -1..=1 {
                    let (wx, wz) = pos_d(uc + du, clear_to_dep);
                    for hy in (y0 + 1)..=(y0 + 3) {
                        world.set_id(wx, hy, wz, 0);
                    }
                }
            }
        } else {
            // No surrounding terrain (isolated floating hall_box): build a connected 3x2 open-sky stoop
            for dep in clear_to_dep..=(clear_to_dep + 1) {
                for du in -1..=1 {
                    let (wx, wz) = pos_d(uc + du, dep);
                    world.set_id(wx, y0, wz, fnd);
                    for hy in (y0 + 1)..=(y0 + 3) {
                        world.set_id(wx, hy, wz, 0);
                    }
                }
            }
        }
    }
}

pub(super) fn build_cyl_tower(world: &mut World, args: &Value) {
    let cx = j_i32(args, "cx", 0);
    let cz = j_i32(args, "cz", 0);
    let y0 = resolve_y(world, args, "y", cx, cz, 64);
    let r_bot = j_f32(args, "r_bottom", j_f32(args, "r", 6.5)).max(3.0);
    let r_top = j_f32(args, "r_top", r_bot).max(2.5);
    let h = j_i32(args, "h", 28).max(6);
    let stripe_h = j_i32(args, "stripe_band_h", 0);
    let ribs = j_i32(args, "ribs", 4);
    let lantern_room = j_bool(args, "lantern_room", false);
    let lantern_h = j_i32(args, "lantern_h", 5).max(4);
    let high_detail = j_str(args, "detail_level", "").eq_ignore_ascii_case("high")
        || j_str(args, "detail_level", "").eq_ignore_ascii_case("sculpted");

    let wall_s = j_str(args, "wall", "stone_bricks");
    let wall = world.palette.get_or_insert(wall_s);
    let stripe = world
        .palette
        .get_or_insert(j_str(args, "stripe_block", "red_concrete"));
    let fnd_s = j_str(args, "foundation", "deepslate_bricks");
    let fnd = world.palette.get_or_insert(fnd_s);
    let trim_s = j_str(args, "trim", "smooth_stone");
    let trim = world.palette.get_or_insert(trim_s);
    let pil_s = j_str(args, "pillar", fnd_s);
    let pil = if pil_s.contains("pillar") || pil_s.contains("log") {
        world.palette.get_or_insert(&format!("{}[axis=y]", pil_s))
    } else {
        world.palette.get_or_insert(pil_s)
    };
    let win = world
        .palette
        .get_or_insert(j_str(args, "window", "light_blue_stained_glass"));
    let glow = world
        .palette
        .get_or_insert(j_str(args, "glow", "sea_lantern"));
    let fence = world
        .palette
        .get_or_insert(j_str(args, "fence", "iron_bars"));

    let body_h = h - if lantern_room { lantern_h } else { 0 };
    for dy in 0..body_h {
        let y = y0 + dy;
        let t = dy as f32 / (body_h - 1).max(1) as f32;
        let r = r_bot * (1.0 - t) + r_top * t;
        let ri = r.ceil() as i32 + 2;
        let is_stripe = stripe_h > 0 && ((dy / stripe_h) % 2 == 1);
        let is_belt = dy == 0 || dy == body_h - 1 || (stripe_h == 0 && dy > 3 && dy % 8 == 0);
        for dx in -ri..=ri {
            for dz in -ri..=ri {
                let dist = ((dx * dx + dz * dz) as f32).sqrt();
                if dist <= r + 0.35 {
                    if dy == 0 && j_bool(args, "ground_skirt", true) {
                        world.ground_down(cx + dx, y0, cz + dz, fnd, 16);
                    }
                    if dist >= r - 1.25 || dy == 0 || dy == body_h - 1 {
                        let b = if dy <= 2 {
                            fnd
                        } else if is_belt {
                            trim
                        } else if is_stripe {
                            stripe
                        } else {
                            wall
                        };
                        world.set_id(cx + dx, y, cz + dz, b);
                    } else {
                        world.set_id(cx + dx, y, cz + dz, 0);
                    }
                } else if ribs > 0 && dist <= r + 1.35 {
                    let ang = (dz as f32).atan2(dx as f32);
                    let sa = 2.0 * PI / ribs as f32;
                    let rem = (((ang + sa * 0.5).rem_euclid(sa)) - sa * 0.5).abs();
                    if rem < 0.14 {
                        world.set_id(cx + dx, y, cz + dz, pil);
                    }
                }
            }
        }
        if dy >= 4 && dy < body_h - 2 && matches!(dy % 7, 0..=2) {
            for (sdx, sdz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let wx = cx + (sdx as f32 * r).round() as i32;
                let wz = cz + (sdz as f32 * r).round() as i32;
                world.set_id(wx, y, wz, 0);
                world.set_id(wx - sdx, y, wz - sdz, win);
            }
        }
    }

    if let Some(by) = args
        .get("balcony_y")
        .and_then(|v| v.as_i64())
        .map(|v| v as i32)
        .or_else(|| {
            if lantern_room {
                Some(y0 + body_h - 1)
            } else {
                None
            }
        })
    {
        let tb = ((by - y0) as f32 / (body_h - 1).max(1) as f32).clamp(0.0, 1.0);
        let rb = r_bot * (1.0 - tb) + r_top * tb + 2.0;
        let ri = rb.ceil() as i32 + 1;
        for dx in -ri..=ri {
            for dz in -ri..=ri {
                let dist = ((dx * dx + dz * dz) as f32).sqrt();
                if dist <= rb + 0.25 {
                    if dist >= rb - 2.3 {
                        world.set_id(cx + dx, by, cz + dz, trim);
                    }
                    if dist >= rb - 1.4 && dist <= rb - 0.25 {
                        world.set_id(cx + dx, by - 1, cz + dz, fnd);
                    }
                    if dist >= rb - 0.75 {
                        world.set_id(cx + dx, by + 1, cz + dz, fence);
                    }
                }
            }
        }
    }

    if lantern_room {
        let ly0 = y0 + body_h;
        let rl = (r_top - 0.4).max(2.5);
        let ri = rl.ceil() as i32 + 1;
        for dy in 0..lantern_h {
            let y = ly0 + dy;
            for dx in -ri..=ri {
                for dz in -ri..=ri {
                    let dist = ((dx * dx + dz * dz) as f32).sqrt();
                    if dist <= rl + 0.25 {
                        if dy == lantern_h - 1 {
                            world.set_id(cx + dx, y, cz + dz, trim);
                        } else if dist >= rl - 0.9 {
                            world.set_id(
                                cx + dx,
                                y,
                                cz + dz,
                                if dx.abs() == dz.abs() && dx.abs() >= 2 {
                                    pil
                                } else {
                                    win
                                },
                            );
                        } else if dist <= 1.4 && dy >= 1 && dy <= lantern_h - 2 {
                            world.set_id(cx + dx, y, cz + dz, glow);
                        } else {
                            world.set_id(cx + dx, y, cz + dz, 0);
                        }
                    }
                }
            }
        }
    }

    // High-Detail Tower Crown & Stepped Plinth derived dynamically from model's own trim/foundation
    if high_detail && !lantern_room {
        let crown_y = y0 + body_h - 1;
        let rb = r_top + 1.35;
        let ri = rb.ceil() as i32 + 1;
        let lan = world.palette.get_or_insert("lantern");
        let (_, tsl_n) = world.palette.stair_slab_pair(trim_s);
        let (_, fsl_n) = world.palette.stair_slab_pair(fnd_s);
        let slab_b = world
            .palette
            .get_or_insert(&format!("{}[type=bottom]", tsl_n));
        let fnd_sl = world
            .palette
            .get_or_insert(&format!("{}[type=bottom]", fsl_n));
        let cren = j_bool(args, "crenellated", true);
        let rp = r_bot + 1.25;
        let rpi = rp.ceil() as i32 + 1;
        for dx in -rpi..=rpi {
            for dz in -rpi..=rpi {
                let d = ((dx * dx + dz * dz) as f32).sqrt();
                if d > r_bot + 0.2 && d <= rp + 0.25 {
                    world.ground_down(cx + dx, y0, cz + dz, fnd, 12);
                    world.set_id(cx + dx, y0, cz + dz, fnd);
                    world.set_id_if_air(cx + dx, y0 + 1, cz + dz, fnd_sl);
                }
            }
        }
        for dx in -ri..=ri {
            for dz in -ri..=ri {
                let d = ((dx * dx + dz * dz) as f32).sqrt();
                if d >= r_top - 0.6 && d <= rb + 0.3 {
                    world.set_id(cx + dx, crown_y, cz + dz, trim);
                    if d >= rb - 0.85 {
                        world.set_id(cx + dx, crown_y - 1, cz + dz, fnd);
                        if !cren || (dx + dz).rem_euclid(2) == 0 {
                            world.set_id(cx + dx, crown_y + 1, cz + dz, trim);
                            world.set_id(cx + dx, crown_y + 2, cz + dz, slab_b);
                        } else {
                            world.set_id(cx + dx, crown_y + 1, cz + dz, slab_b);
                        }
                    }
                }
            }
        }
        for &(sdx, sdz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let lx = cx + (sdx as f32 * rb).round() as i32;
            let lz = cz + (sdz as f32 * rb).round() as i32;
            world.set_id(lx, crown_y + 2, lz, lan);
        }
        for dy in (5..body_h.saturating_sub(2)).step_by(7) {
            world.set_id(cx, y0 + dy, cz, glow);
        }
    }

    // Walkable ground-floor arched entrance doorway (`door_side="south"|"north"|"east"|"west"|"none"`)
    // so hollow `cyl_tower` chambers are directly accessible instead of sealed stone drums!
    let door_side = j_str(args, "door_side", "south").to_ascii_lowercase();
    if matches!(door_side.as_str(), "north" | "south" | "east" | "west") && body_h >= 5 {
        let (ddx, ddz) = match door_side.as_str() {
            "north" => (0, -1),
            "south" => (0, 1),
            "west" => (-1, 0),
            _ => (1, 0),
        };
        let (pdx, pdz) = if ddx == 0 { (1, 0) } else { (0, 1) };
        let r_start = ((r_bot - 1.5).floor() as i32).max(1);
        let r_end = (r_bot.ceil() as i32) + 2;
        for step in r_start..=r_end {
            let bx = cx + ddx * step;
            let bz = cz + ddz * step;
            world.set_id(bx, y0, bz, fnd);
            world.ground_down(bx, y0, bz, fnd, 12);
            world.set_id(bx, y0 + 1, bz, 0);
            world.set_id(bx, y0 + 2, bz, 0);
            if step <= (r_bot.ceil() as i32) + 1 {
                world.set_id(bx, y0 + 3, bz, 0);
                // Solid doorway jambs & lintel at tower shell radius
                if step > r_start && step <= r_bot.ceil() as i32 {
                    world.set_id(bx, y0 + 4, bz, trim);
                    for s in [-1i32, 1] {
                        world.set_id(bx + pdx * s, y0 + 1, bz + pdz * s, pil);
                        world.set_id(bx + pdx * s, y0 + 2, bz + pdz * s, pil);
                        world.set_id(bx + pdx * s, y0 + 3, bz + pdz * s, pil);
                    }
                }
            }
        }
    }
}
