use super::{j_bool, j_f32, j_i32, j_str, resolve_y};
use crate::world::World;
use serde_json::Value;
use std::f32::consts::PI;

pub(super) fn build_arch_bridge(world: &mut World, args: &Value) {
    let x1 = j_i32(args, "x1", -20);
    let y1 = j_i32(args, "y1", 72);
    let z1 = j_i32(args, "z1", 0);
    let x2 = j_i32(args, "x2", 20);
    let y2 = j_i32(args, "y2", y1);
    let z2 = j_i32(args, "z2", 0);
    let width = j_i32(args, "width", 5).max(3);
    let style = j_str(args, "style", "stone_arch").to_lowercase();
    let rise = j_f32(
        args,
        "arch_rise",
        if style == "stone_arch" { 4.0 } else { 0.0 },
    );
    let deck = world.palette.get_or_insert(j_str(
        args,
        "deck",
        if style == "pier" {
            "spruce_planks"
        } else {
            "stone_bricks"
        },
    ));
    let wall = world
        .palette
        .get_or_insert(j_str(args, "wall", "stone_bricks"));
    let rail = world.palette.get_or_insert(j_str(
        args,
        "rail",
        if style == "pier" {
            "spruce_fence"
        } else {
            "stone_brick_wall"
        },
    ));
    let pil = world
        .palette
        .get_or_insert(j_str(args, "pillar", "spruce_log"));
    let win = world
        .palette
        .get_or_insert(j_str(args, "window", "cyan_stained_glass"));
    let glow = world.palette.get_or_insert(j_str(args, "glow", "lantern"));
    let grounded = j_bool(args, "grounded_piers", true);

    let dist = (((x2 - x1).pow(2) + (z2 - z1).pow(2)) as f32)
        .sqrt()
        .max(1.0);
    let steps = (dist * 1.5).ceil() as i32;
    let nx = -(z2 - z1) as f32 / dist;
    let nz = (x2 - x1) as f32 / dist;
    let hw = width as f32 * 0.5;
    let n_arches = (dist / 28.0).round().max(1.0);

    for i in 0..=steps {
        let t = i as f32 / steps.max(1) as f32;
        let bx = x1 as f32 + (x2 - x1) as f32 * t;
        let bz = z1 as f32 + (z2 - z1) as f32 * t;
        let iy = (y1 as f32 + (y2 - y1) as f32 * t + (PI * t).sin() * rise).round() as i32;
        let ap = (t * n_arches) % 1.0;
        let is_pier = (ap < 0.12 || ap > 0.88) && t > 0.04 && t < 0.96;

        for wi in 0..=(width + 1) {
            let wo = -hw + (wi as f32 / (width + 1) as f32) * (width as f32);
            let px = (bx + nx * wo).round() as i32;
            let pz = (bz + nz * wo).round() as i32;
            let edge = wo.abs() >= hw - 0.55;
            world.set_id(px, iy, pz, if edge { wall } else { deck });
            if style == "skybridge" {
                for hy in 1..=4 {
                    world.set_id(
                        px,
                        iy + hy,
                        pz,
                        if hy == 4 {
                            if edge { wall } else { win }
                        } else if edge {
                            if i % 6 == 0 && hy == 2 { glow } else { win }
                        } else {
                            0
                        },
                    );
                }
                if edge {
                    world.set_id(px, iy - 1, pz, if i % 4 == 0 { glow } else { wall });
                }
            } else if style == "pier" {
                if edge {
                    if i % 6 == 0 {
                        world.set_id(px, iy + 1, pz, pil);
                        world.set_id(px, iy + 2, pz, glow);
                        if grounded {
                            world.ground_down(px, iy, pz, pil, 60);
                        }
                    } else {
                        world.set_id(px, iy + 1, pz, rail);
                    }
                }
            } else {
                if edge {
                    world.set_id(px, iy + 1, pz, rail);
                    if i % 8 == 0 {
                        world.set_id(px, iy + 1, pz, wall);
                        world.set_id(px, iy + 2, pz, glow);
                    }
                }
                if is_pier && grounded {
                    world.ground_down(px, iy, pz, wall, 160);
                } else {
                    let drop = (7.0 - (PI * ap).sin() * 5.0).round().max(1.0) as i32;
                    for dy in 1..=drop {
                        world.set_id(px, iy - dy, pz, wall);
                    }
                }
            }
        }
    }
}

pub(super) fn build_colonnade(world: &mut World, args: &Value) {
    let cx = j_i32(args, "cx", 0);
    let cz = j_i32(args, "cz", 0);
    let y0 = resolve_y(world, args, "y", cx, cz, 64);
    let w = j_i32(args, "w", 24).max(6);
    let d = j_i32(args, "d", 24).max(6);
    let h = j_i32(args, "h", 8).max(4);
    let sp = j_i32(args, "spacing", 4).max(3);
    let pil = world.palette.get_or_insert(&format!(
        "{}[axis=y]",
        j_str(args, "pillar", "quartz_pillar")
    ));
    let trim = world
        .palette
        .get_or_insert(j_str(args, "trim", "smooth_quartz"));
    let fnd = world
        .palette
        .get_or_insert(j_str(args, "foundation", "stone_bricks"));
    let (x0, x1) = (cx - w / 2, cx + (w - 1) / 2);
    let (z0, z1) = (cz - d / 2, cz + (d - 1) / 2);
    for x in x0..=x1 {
        for z in [z0, z1] {
            world.set_id(x, y0 + h - 1, z, trim);
            world.set_id(x, y0 + h, z, trim);
            if (x - x0) % sp == 0 || x == x1 {
                world.ground_down(x, y0, z, fnd, 12);
                world.set_id(x, y0, z, fnd);
                for yy in (y0 + 1)..(y0 + h - 1) {
                    world.set_id(x, yy, z, pil);
                }
            }
        }
    }
    for z in z0..=z1 {
        for x in [x0, x1] {
            world.set_id(x, y0 + h - 1, z, trim);
            world.set_id(x, y0 + h, z, trim);
            if (z - z0) % sp == 0 || z == z1 {
                world.ground_down(x, y0, z, fnd, 12);
                world.set_id(x, y0, z, fnd);
                for yy in (y0 + 1)..(y0 + h - 1) {
                    world.set_id(x, yy, z, pil);
                }
            }
        }
    }
}

pub(super) fn build_staircase(world: &mut World, args: &Value) {
    let x1 = j_i32(args, "x1", 0);
    let y1 = j_i32(args, "y1", 64);
    let z1 = j_i32(args, "z1", 20);
    let x2 = j_i32(args, "x2", 0);
    let y2 = j_i32(args, "y2", 72);
    let z2 = j_i32(args, "z2", 10);
    let width = j_i32(args, "width", 5).max(3);
    let blk_s = j_str(args, "block", "stone_bricks");
    let wall = world.palette.get_or_insert(blk_s);
    let (stn, _) = world.palette.stair_slab_pair(blk_s);
    let (dx, dz) = (x2 - x1, z2 - z1);
    let facing = if dx.abs() >= dz.abs() {
        if dx > 0 { "east" } else { "west" }
    } else if dz > 0 {
        "south"
    } else {
        "north"
    };
    let st = world
        .palette
        .get_or_insert(&format!("{}[facing={},half=bottom]", stn, facing));
    let steps = dx.abs().max(dz.abs()).max((y2 - y1).abs()).max(2);
    let dist = ((dx * dx + dz * dz) as f32).sqrt().max(1.0);
    let (nx, nz) = (-(dz as f32) / dist, dx as f32 / dist);
    let hw = width / 2;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let bx = x1 as f32 + dx as f32 * t;
        let bz = z1 as f32 + dz as f32 * t;
        let by = (y1 as f32 + (y2 - y1) as f32 * t).round() as i32;
        for k in -(hw + 1)..=(hw + 1) {
            let px = (bx + nx * k as f32).round() as i32;
            let pz = (bz + nz * k as f32).round() as i32;
            if k.abs() == hw + 1 {
                world.set_id(px, by, pz, wall);
                world.set_id(px, by + 1, pz, wall);
            } else {
                world.set_id(px, by, pz, st);
            }
            world.ground_down(px, by, pz, wall, 24);
        }
    }
}

pub(super) fn build_chimney(world: &mut World, args: &Value) {
    let cx = j_i32(args, "cx", j_i32(args, "x", 0));
    let cz = j_i32(args, "cz", j_i32(args, "z", 0));
    let y0 = resolve_y(world, args, "y", cx, cz, 72);
    let h = j_i32(args, "h", 12).max(4);
    let r = j_i32(args, "r", 1).max(1);
    let blk = world.palette.get_or_insert(j_str(args, "block", "bricks"));
    let trim = world
        .palette
        .get_or_insert(j_str(args, "trim", "polished_deepslate"));
    let smoke = world.palette.get_or_insert("white_stained_glass");
    for dy in 0..h {
        let cr = if dy < h / 2 { r } else { (r - 1).max(1) };
        for dx in -cr..=cr {
            for dz in -cr..=cr {
                if cr >= 2 && dx.abs() == cr && dz.abs() == cr {
                    continue;
                }
                world.set_id(
                    cx + dx,
                    y0 + dy,
                    cz + dz,
                    if dy == h - 1 { trim } else { blk },
                );
            }
        }
    }
    if j_bool(args, "smoke", true) {
        for k in 1..=5 {
            world.set_id_if_air(cx + k / 2, y0 + h + k, cz + k / 3, smoke);
        }
    }
}

pub(super) fn build_gear_wheel(world: &mut World, args: &Value) {
    let cx = j_i32(args, "cx", 0);
    let cy = j_i32(args, "cy", 80);
    let cz = j_i32(args, "cz", 0);
    let r = j_i32(args, "r", 6).max(3);
    let axis = j_str(args, "axis", "z").to_lowercase();
    let blk = world
        .palette
        .get_or_insert(j_str(args, "block", "copper_block"));
    let hub = world
        .palette
        .get_or_insert(j_str(args, "hub", "gold_block"));
    let teeth = j_i32(args, "teeth", 8).max(6) as f32;
    for u in -(r + 2)..=(r + 2) {
        for v in -(r + 2)..=(r + 2) {
            let d = ((u * u + v * v) as f32).sqrt();
            let ph = (((v as f32).atan2(u as f32) / (2.0 * PI)) * teeth).rem_euclid(1.0);
            let on = d <= 1.4
                || (d >= r as f32 - 1.2 && d <= r as f32 + 0.3)
                || (d > r as f32 && d <= r as f32 + 1.5 && ph < 0.42)
                || (d < r as f32 - 0.8 && (u == 0 || v == 0));
            if on {
                let b = if d <= 1.4 { hub } else { blk };
                if axis == "z" {
                    world.set_id(cx + u, cy + v, cz, b);
                } else {
                    world.set_id(cx, cy + v, cz + u, b);
                }
            }
        }
    }
}

/// 6-connected solid trunk + anchored multi-cluster organic canopy (ZERO floating trunks or leaves!)
pub(super) fn build_courtyard_wall(world: &mut World, args: &Value) {
    let cx = j_i32(args, "cx", 0);
    let cz = j_i32(args, "cz", 0);
    let y0 = resolve_y(world, args, "y", cx, cz, 64);
    let w = j_i32(args, "w", 34).max(8);
    let d = j_i32(args, "d", 34).max(8);
    let h = j_i32(args, "h", 5).max(3);
    let wall_s = j_str(args, "wall", "stone_bricks");
    let cap_s = j_str(args, "cap", "deepslate_tiles");
    let pil_s = j_str(args, "pillar", cap_s);
    let fnd_s = j_str(args, "foundation", pil_s);
    let wall = world.palette.get_or_insert(wall_s);
    let cap = world.palette.get_or_insert(cap_s);
    let pil = world.palette.get_or_insert(pil_s);
    let fnd = world.palette.get_or_insert(fnd_s);
    let gate = j_str(args, "gate_side", "south").to_lowercase();
    let high_detail = j_str(args, "detail_level", "").eq_ignore_ascii_case("high")
        || j_str(args, "detail_level", "").eq_ignore_ascii_case("sculpted");
    // Respect model's explicit `crenellated` choice (default false — NEVER force medieval castle merlons onto non-castle builds!)
    let cren = j_bool(args, "crenellated", false);
    let (x0, x1) = (cx - w / 2, cx + (w - 1) / 2);
    let (z0, z1) = (cz - d / 2, cz + (d - 1) / 2);

    if high_detail {
        // Pure material-neutral architectural courtyard wall:
        // derives all coping stairs & slabs dynamically from the model's OWN `cap` and `wall`!
        // - `crenellated=false` (default): elegant 1-thick wall + grounded base + projecting pilasters + overhanging pitched `cap` coping + pitched gate lintel!
        // - `crenellated=true`: thick 3-block walkable rampart + projecting buttresses + merlons + twin gatehouse piers (still 100% using model's own blocks!).
        let (cap_st, cap_sl) = world.palette.stair_slab_pair(cap_s);
        let cap_sl_b = world
            .palette
            .get_or_insert(&format!("{}[type=bottom]", cap_sl));
        let cap_st_n = world
            .palette
            .get_or_insert(&format!("{}[facing=north,half=bottom]", cap_st));
        let cap_st_s = world
            .palette
            .get_or_insert(&format!("{}[facing=south,half=bottom]", cap_st));
        let cap_st_e = world
            .palette
            .get_or_insert(&format!("{}[facing=east,half=bottom]", cap_st));
        let cap_st_w = world
            .palette
            .get_or_insert(&format!("{}[facing=west,half=bottom]", cap_st));
        let lan = world.palette.get_or_insert("lantern");
        let lan_h = world.palette.get_or_insert("lantern[hanging=true]");

        if cren {
            for x in x0..=x1 {
                for z in z0..=z1 {
                    let dx_edge = (x - x0).min(x1 - x);
                    let dz_edge = (z - z0).min(z1 - z);
                    let edge_dist = dx_edge.min(dz_edge);
                    if edge_dist > 2 {
                        continue;
                    }
                    let is_outer = edge_dist == 0;
                    let is_inner = edge_dist == 2;
                    let post = ((x == x0 || x == x1) && (z == z0 || z == z1))
                        || (is_outer
                            && ((x - x0) % 6 == 0 && (z == z0 || z == z1)
                                || (z - z0) % 6 == 0 && (x == x0 || x == x1)));
                    world.ground_down(x, y0, z, fnd, 14);
                    for yy in y0..(y0 + h) {
                        let b = if yy <= y0 + 1 {
                            fnd
                        } else if post {
                            pil
                        } else if yy == y0 + h - 1 && edge_dist == 1 {
                            cap
                        } else {
                            wall
                        };
                        world.set_id(x, yy, z, b);
                    }
                    if is_outer {
                        if (x + z).rem_euclid(2) == 0 || post {
                            world.set_id(x, y0 + h, z, if post { pil } else { wall });
                            world.set_id(x, y0 + h + 1, z, if post { lan } else { cap_sl_b });
                        } else {
                            world.set_id(x, y0 + h, z, cap_sl_b);
                        }
                        if post {
                            let ox = if x == x0 {
                                -1
                            } else if x == x1 {
                                1
                            } else {
                                0
                            };
                            let oz = if z == z0 {
                                -1
                            } else if z == z1 {
                                1
                            } else {
                                0
                            };
                            world.ground_down(x + ox, y0, z + oz, fnd, 14);
                            for yy in y0..(y0 + h) {
                                world.set_id(
                                    x + ox,
                                    yy,
                                    z + oz,
                                    if yy <= y0 + 1 { fnd } else { pil },
                                );
                            }
                            world.set_id(x + ox, y0 + h, z + oz, cap_sl_b);
                        }
                    } else if is_inner {
                        world.set_id(x, y0 + h, z, cap_sl_b);
                    }
                }
            }
            if matches!(gate.as_str(), "north" | "south" | "east" | "west") {
                let is_z = gate == "north" || gate == "south";
                let fc = match gate.as_str() {
                    "north" => z0,
                    "south" => z1,
                    "west" => x0,
                    _ => x1,
                };
                let in_d = if gate == "north" || gate == "west" {
                    1
                } else {
                    -1
                };
                let uc = if is_z { cx } else { cz };
                let gh = (h - 1).clamp(4, 6);
                for du in -4i32..=4i32 {
                    for dep in -1i32..=3i32 {
                        let (gx, gz) = if is_z {
                            (uc + du, fc + in_d * dep)
                        } else {
                            (fc + in_d * dep, uc + du)
                        };
                        if du.abs() <= 2 && (0..=2).contains(&dep) {
                            for dy in 0..gh {
                                if dy == gh - 1 && du.abs() == 2 {
                                    world.set_id(gx, y0 + dy, gz, pil);
                                } else {
                                    world.set_id(gx, y0 + dy, gz, 0);
                                }
                            }
                        } else if (du.abs() == 3 || du.abs() == 4) && (-1..=2).contains(&dep) {
                            for dy in 0..(h + 3) {
                                world.set_id(
                                    gx,
                                    y0 + dy,
                                    gz,
                                    if dy <= 1 {
                                        fnd
                                    } else if du.abs() == 3 {
                                        pil
                                    } else {
                                        wall
                                    },
                                );
                            }
                            if (du + dep).rem_euclid(2) == 0 {
                                world.set_id(gx, y0 + h + 3, gz, cap_sl_b);
                            }
                        }
                    }
                }
                for du in [-3, 3] {
                    let (lx, lz) = if is_z {
                        (uc + du, fc - in_d * 2)
                    } else {
                        (fc - in_d * 2, uc + du)
                    };
                    world.set_id(lx, y0 + 3, lz, lan);
                }
            }
        } else {
            // Non-crenellated architectural perimeter wall: grounded base + wall body + projecting pilasters + overhanging pitched `cap` coping!
            for x in x0..=x1 {
                for z in z0..=z1 {
                    let on_x = x == x0 || x == x1;
                    let on_z = z == z0 || z == z1;
                    if !(on_x || on_z) {
                        continue;
                    }
                    let post = (on_x && on_z)
                        || (on_z && (x - x0) % 6 == 0)
                        || (on_x && (z - z0) % 6 == 0);
                    world.ground_down(x, y0, z, fnd, 14);
                    for yy in y0..(y0 + h) {
                        let b = if yy == y0 {
                            fnd
                        } else if post {
                            pil
                        } else {
                            wall
                        };
                        world.set_id(x, yy, z, b);
                    }
                    // Overhanging pitched tile/stone coping along wall top (`y0 + h`)
                    world.set_id(x, y0 + h, z, cap);
                    world.set_id(x, y0 + h + 1, z, if post { cap } else { cap_sl_b });
                    if on_z && !on_x {
                        world.set_id_if_air(x, y0 + h, z - 1, cap_st_s);
                        world.set_id_if_air(x, y0 + h, z + 1, cap_st_n);
                    }
                    if on_x && !on_z {
                        world.set_id_if_air(x - 1, y0 + h, z, cap_st_e);
                        world.set_id_if_air(x + 1, y0 + h, z, cap_st_w);
                    }
                    if on_x && on_z {
                        world.set_id(x, y0 + h + 1, z, cap);
                        world.set_id(x, y0 + h + 2, z, lan);
                    }
                }
            }
            // Sculpted roofed entrance portal using model's own `pillar` & `cap`!
            if matches!(gate.as_str(), "north" | "south" | "east" | "west") {
                let is_z = gate == "north" || gate == "south";
                let fc = match gate.as_str() {
                    "north" => z0,
                    "south" => z1,
                    "west" => x0,
                    _ => x1,
                };
                let uc = if is_z { cx } else { cz };
                let gh = (h - 1).clamp(3, 5);
                for du in -3i32..=3i32 {
                    let (gx, gz) = if is_z { (uc + du, fc) } else { (fc, uc + du) };
                    if du.abs() <= 1 {
                        for dy in 0..gh {
                            world.set_id(gx, y0 + dy, gz, 0);
                        }
                        world.set_id(gx, y0 + gh, gz, pil);
                    } else if du.abs() == 2 {
                        for dy in 0..=(gh + 1) {
                            world.set_id(gx, y0 + dy, gz, if dy == 0 { fnd } else { pil });
                        }
                    }
                }
                // Compact pitched gatehouse roof rising +2 above lintel using model's `cap`
                let gy_roof = y0 + gh + 1;
                for du in -3i32..=3i32 {
                    for dep in -2i32..=2i32 {
                        let (rx, rz) = if is_z {
                            (uc + du, fc + dep)
                        } else {
                            (fc + dep, uc + du)
                        };
                        let ry = gy_roof + (2 - dep.abs());
                        let b = if dep == 0 {
                            cap
                        } else if dep.abs() == 1 {
                            if is_z {
                                if dep < 0 { cap_st_s } else { cap_st_n }
                            } else {
                                if dep < 0 { cap_st_e } else { cap_st_w }
                            }
                        } else {
                            cap_sl_b
                        };
                        world.set_id(rx, ry, rz, b);
                    }
                }
                for du in [-2, 2] {
                    let (lx, lz) = if is_z {
                        (uc + du, fc + if gate == "north" { -1 } else { 1 })
                    } else {
                        (fc + if gate == "west" { -1 } else { 1 }, uc + du)
                    };
                    world.set_id_if_air(lx, y0 + gh, lz, lan_h);
                }
            }
        }
        return;
    }

    for x in x0..=x1 {
        for z in z0..=z1 {
            if !(x == x0 || x == x1 || z == z0 || z == z1) {
                continue;
            }
            let post = ((x == x0 || x == x1) && (z == z0 || z == z1))
                || ((x - x0) % 6 == 0 && (z == z0 || z == z1))
                || ((z - z0) % 6 == 0 && (x == x0 || x == x1));
            world.ground_down(x, y0, z, if post { pil } else { wall }, 14);
            for yy in y0..(y0 + h) {
                world.set_id(x, yy, z, if post { pil } else { wall });
            }
            if !cren || (x + z) % 2 == 0 || post {
                world.set_id(x, y0 + h, z, cap);
            }
        }
    }
    if matches!(gate.as_str(), "north" | "south" | "east" | "west") {
        for du in -2i32..=2i32 {
            for dy in 0..h.min(4) {
                if dy == h.min(4) - 1 && du.abs() == 2 {
                    continue;
                }
                let gx = if gate == "north" || gate == "south" {
                    cx + du
                } else if gate == "west" {
                    x0
                } else {
                    x1
                };
                let gz = if gate == "north" {
                    z0
                } else if gate == "south" {
                    z1
                } else {
                    cz + du
                };
                world.set_id(gx, y0 + dy, gz, 0);
            }
        }
    }
}

pub(super) fn build_mega_spire(world: &mut World, args: &Value) {
    let cx = j_i32(args, "cx", 0);
    let cz = j_i32(args, "cz", 0);
    let y0 = resolve_y(world, args, "y", cx, cz, 64);
    let h = j_i32(args, "h", 260).clamp(30, world.max_y_limit - y0 - 4);
    let r_bot = j_f32(args, "r_bottom", 26.0).max(8.0);
    let r_top = j_f32(args, "r_top", 3.5).max(1.5);
    let wall = world
        .palette
        .get_or_insert(j_str(args, "wall", "smooth_quartz"));
    let pil = world
        .palette
        .get_or_insert(j_str(args, "pillar", "quartz_pillar"));
    let trim = world
        .palette
        .get_or_insert(j_str(args, "trim", "gold_block"));
    let roof = world
        .palette
        .get_or_insert(j_str(args, "roof", "prismarine_bricks"));
    let win = world
        .palette
        .get_or_insert(j_str(args, "window", "cyan_stained_glass"));
    let glow = world
        .palette
        .get_or_insert(j_str(args, "glow", "sea_lantern"));
    let ribs = j_i32(args, "ribs", 8).max(4);
    let twist = j_f32(args, "twist", 0.25);

    let rbi = r_bot.ceil() as i32 + 2;
    for dx in -rbi..=rbi {
        for dz in -rbi..=rbi {
            if ((dx * dx + dz * dz) as f32).sqrt() <= r_bot + 0.5 {
                world.ground_down(cx + dx, y0, cz + dz, wall, 24);
            }
        }
    }
    for dy in 0..h {
        let y = y0 + dy;
        let t = dy as f32 / (h - 1).max(1) as f32;
        let mut r = r_bot * (1.0 - t).powf(0.85) + r_top * t.powf(0.85);
        if t > 0.82 {
            r *= 1.0 - ((t - 0.82) / 0.18) * 0.85;
        }
        let ring = dy > 10 && dy < (h * 82 / 100) && (dy % 44 < 3);
        let ri = (r + if ring { 1.5 } else { 0.5 }).ceil() as i32 + 1;
        for dx in -ri..=ri {
            for dz in -ri..=ri {
                let dist = ((dx * dx + dz * dz) as f32).sqrt();
                let re = r + if ring { 1.2 } else { 0.0 };
                if dist > re + 0.45 || dist < r - 2.0 {
                    continue;
                }
                let ang = (dz as f32).atan2(dx as f32) + t * twist * 2.0 * PI;
                let sa = 2.0 * PI / ribs as f32;
                let on_rib = (((ang + sa * 0.5).rem_euclid(sa)) - sa * 0.5).abs() < 0.14;
                let b = if t > 0.82 {
                    if on_rib { trim } else { roof }
                } else if ring {
                    if dy % 44 == 1 { trim } else { glow }
                } else if on_rib {
                    pil
                } else if (dy % 10 >= 3 && dy % 10 <= 6)
                    && ((ang.rem_euclid(sa)) - sa * 0.5).abs() < 0.12
                {
                    win
                } else {
                    wall
                };
                world.set_id(cx + dx, y, cz + dz, b);
            }
        }
    }
}
