use super::{hash2, j_f32, j_i32, j_str};
use crate::world::World;
use serde_json::Value;
use std::f32::consts::PI;

pub(super) fn build_roof_gable(world: &mut World, args: &Value) {
    let cx = j_i32(args, "cx", 0);
    let y0 = j_i32(args, "y", 74);
    let cz = j_i32(args, "cz", 0);
    let w = j_i32(args, "w", 16).max(5);
    let d = j_i32(args, "d", 14).max(5);
    let axis = j_str(args, "axis", if w >= d { "x" } else { "z" }).to_lowercase();
    let ov = j_i32(args, "overhang", 2).clamp(1, 3);
    let roof_s = j_str(args, "roof", "deepslate_tiles");
    let roof = world.palette.get_or_insert(roof_s);
    let (stn, sln) = world.palette.stair_slab_pair(roof_s);
    let st_s = world
        .palette
        .get_or_insert(&format!("{}[facing=south,half=bottom]", stn));
    let st_n = world
        .palette
        .get_or_insert(&format!("{}[facing=north,half=bottom]", stn));
    let st_e = world
        .palette
        .get_or_insert(&format!("{}[facing=east,half=bottom]", stn));
    let st_w = world
        .palette
        .get_or_insert(&format!("{}[facing=west,half=bottom]", stn));
    let sl_b = world
        .palette
        .get_or_insert(&format!("{}[type=bottom]", sln));
    let ridge = world
        .palette
        .get_or_insert(j_str(args, "ridge", "polished_deepslate"));
    let wall = world.palette.get_or_insert(j_str(args, "wall", "calcite"));

    let (hw, hd) = (w / 2, d / 2);
    let span = if axis == "x" { hd } else { hw };
    for step in 0..=(span + ov) {
        let ry = y0 + step;
        let dist = (span + ov) - step;
        if axis == "x" {
            for x in (cx - hw - ov)..=(cx + hw + ov) {
                if dist == 0 {
                    world.set_id(x, ry, cz, ridge);
                    world.set_id(x, ry + 1, cz, sl_b);
                } else {
                    world.set_id(x, ry, cz - dist, st_s);
                    world.set_id(x, ry, cz + dist, st_n);
                    world.set_id_if_air(x, ry, cz - dist + 1, roof);
                    world.set_id_if_air(x, ry, cz + dist - 1, roof);
                }
                if (x == cx - hw || x == cx + hw) && dist <= hd {
                    for iz in (cz - dist + 1)..(cz + dist) {
                        world.set_id(x, ry, iz, wall);
                    }
                }
            }
        } else {
            for z in (cz - hd - ov)..=(cz + hd + ov) {
                if dist == 0 {
                    world.set_id(cx, ry, z, ridge);
                    world.set_id(cx, ry + 1, z, sl_b);
                } else {
                    world.set_id(cx - dist, ry, z, st_e);
                    world.set_id(cx + dist, ry, z, st_w);
                    world.set_id_if_air(cx - dist + 1, ry, z, roof);
                    world.set_id_if_air(cx + dist - 1, ry, z, roof);
                }
                if (z == cz - hd || z == cz + hd) && dist <= hw {
                    for ix in (cx - dist + 1)..(cx + dist) {
                        world.set_id(ix, ry, z, wall);
                    }
                }
            }
        }
    }
    // Close the vertical wall-to-eave collar (`y0 .. y0 + ov`) along the roof footprint perimeter
    // so placing `roof_gable` at `y = @hall.roof_y` seals seamlessly onto the supporting walls without floating!
    for cy in y0..(y0 + ov) {
        for x in (cx - hw)..=(cx + hw) {
            world.set_id_if_air(x, cy, cz - hd, wall);
            world.set_id_if_air(x, cy, cz + hd, wall);
        }
        for z in (cz - hd + 1)..(cz + hd) {
            world.set_id_if_air(cx - hw, cy, z, wall);
            world.set_id_if_air(cx + hw, cy, z, wall);
        }
    }
}

pub(super) fn build_roof_hip(world: &mut World, args: &Value) {
    let cx = j_i32(args, "cx", 0);
    let y0 = j_i32(args, "y", 74);
    let cz = j_i32(args, "cz", 0);
    let w = j_i32(args, "w", 16).max(5);
    let d = j_i32(args, "d", 14).max(5);
    let ov = j_i32(args, "overhang", 2).clamp(1, 3);
    let roof_s = j_str(args, "roof", "deepslate_tiles");
    let roof = world.palette.get_or_insert(roof_s);
    let (stn, _) = world.palette.stair_slab_pair(roof_s);
    let st_s = world
        .palette
        .get_or_insert(&format!("{}[facing=south,half=bottom]", stn));
    let st_n = world
        .palette
        .get_or_insert(&format!("{}[facing=north,half=bottom]", stn));
    let st_e = world
        .palette
        .get_or_insert(&format!("{}[facing=east,half=bottom]", stn));
    let st_w = world
        .palette
        .get_or_insert(&format!("{}[facing=west,half=bottom]", stn));
    let ridge = world
        .palette
        .get_or_insert(j_str(args, "ridge", "polished_deepslate"));
    let (rx0, rz0) = (w / 2 + ov, d / 2 + ov);
    let steps = rx0.min(rz0).min(j_i32(args, "max_h", w.max(d) / 2 + 2));

    for s in 0..=steps {
        let y = y0 + s;
        let (rx, rz) = (rx0 - s, rz0 - s);
        if rx <= 0 || rz <= 0 || s == steps {
            for x in (cx - rx.max(0))..=(cx + rx.max(0)) {
                for z in (cz - rz.max(0))..=(cz + rz.max(0)) {
                    let e = x == cx - rx || x == cx + rx || z == cz - rz || z == cz + rz;
                    world.set_id(x, y, z, if e { ridge } else { roof });
                }
            }
            break;
        }
        for x in (cx - rx)..=(cx + rx) {
            world.set_id(x, y, cz - rz, st_s);
            world.set_id(x, y, cz + rz, st_n);
            world.set_id_if_air(x, y, cz - rz + 1, roof);
            world.set_id_if_air(x, y, cz + rz - 1, roof);
        }
        for z in (cz - rz + 1)..(cz + rz) {
            world.set_id(cx - rx, y, z, st_e);
            world.set_id(cx + rx, y, z, st_w);
            world.set_id_if_air(cx - rx + 1, y, z, roof);
            world.set_id_if_air(cx + rx - 1, y, z, roof);
        }
    }
}

pub(super) fn build_roof_pagoda(world: &mut World, args: &Value) {
    let cx = j_i32(args, "cx", 0);
    let y0 = j_i32(args, "y", 74);
    let cz = j_i32(args, "cz", 0);
    let w = j_i32(args, "w", 18).max(6);
    let d = j_i32(args, "d", 14).max(6);
    let ov = j_i32(args, "overhang", 3).clamp(2, 5);
    let h = j_i32(args, "h", w.min(d) / 2 + 3).max(4);
    let upcurve = j_f32(args, "upcurve", 2.8);
    let roof_s = j_str(args, "roof", "deepslate_tiles");
    let roof = world.palette.get_or_insert(roof_s);
    let (stn, sln) = world.palette.stair_slab_pair(roof_s);
    let st_s = world
        .palette
        .get_or_insert(&format!("{}[facing=south,half=bottom]", stn));
    let st_n = world
        .palette
        .get_or_insert(&format!("{}[facing=north,half=bottom]", stn));
    let st_e = world
        .palette
        .get_or_insert(&format!("{}[facing=east,half=bottom]", stn));
    let st_w = world
        .palette
        .get_or_insert(&format!("{}[facing=west,half=bottom]", stn));
    let sl_b = world
        .palette
        .get_or_insert(&format!("{}[type=bottom]", sln));
    let sl_t = world.palette.get_or_insert(&format!("{}[type=top]", sln));
    let ridge = world
        .palette
        .get_or_insert(j_str(args, "ridge", "gold_block"));
    let beam = world
        .palette
        .get_or_insert(j_str(args, "beam", "red_concrete"));

    let (rx0, rz0) = (w / 2 + ov, d / 2 + ov);
    for x in (cx - rx0 + 1)..(cx + rx0) {
        if (x - cx) % 2 == 0 {
            world.set_id(x, y0 - 1, cz - rz0 + 2, beam);
            world.set_id(x, y0 - 1, cz + rz0 - 2, beam);
        }
    }
    for z in (cz - rz0 + 1)..(cz + rz0) {
        if (z - cz) % 2 == 0 {
            world.set_id(cx - rx0 + 2, y0 - 1, z, beam);
            world.set_id(cx + rx0 - 2, y0 - 1, z, beam);
        }
    }

    for x in (cx - rx0)..=(cx + rx0) {
        for z in (cz - rz0)..=(cz + rz0) {
            let ux = (x - cx).abs() as f32 / rx0.max(1) as f32;
            let uz = (z - cz).abs() as f32 / rz0.max(1) as f32;
            let u = ux.max(uz);
            let base_h = (1.0 - u).powf(1.45) * h as f32;
            let ct = ((ux.min(uz) - 0.55) / 0.45).max(0.0) * ((u - 0.55) / 0.45).max(0.0);
            let lift = ct.powf(1.4) * upcurve;
            let ry = y0 + (base_h + lift).round() as i32;

            if u < 0.94 {
                world.set_id_if_air(x, ry - 1, z, roof);
                if ry - 2 >= y0 {
                    world.set_id_if_air(x, ry - 2, z, roof);
                }
            }
            let ridge_half = ((rx0 - rz0).abs() + 2).max(1);
            let is_ridge = (w >= d && z == cz && (x - cx).abs() <= ridge_half)
                || (d > w && x == cx && (z - cz).abs() <= ridge_half);
            let is_hip = (ux - uz).abs() < 0.06 && u > 0.25;
            if is_ridge {
                world.set_id(x, ry, z, roof);
                world.set_id(x, ry + 1, z, ridge);
                if (w >= d && (x - cx).abs() == ridge_half)
                    || (d > w && (z - cz).abs() == ridge_half)
                {
                    world.set_id(x, ry + 2, z, ridge);
                }
            } else if lift >= 0.85 {
                world.set_id(x, ry, z, if lift > 1.5 { sl_t } else { sl_b });
                if is_hip && u > 0.86 {
                    world.set_id(x, ry + 1, z, ridge);
                }
            } else if is_hip {
                world.set_id(x, ry, z, roof);
            } else if ux > uz {
                world.set_id(x, ry, z, if x < cx { st_e } else { st_w });
            } else {
                world.set_id(x, ry, z, if z < cz { st_s } else { st_n });
            }
        }
    }
}

pub(super) fn build_roof_dome(world: &mut World, args: &Value) {
    let cx = j_i32(args, "cx", 0);
    let y0 = j_i32(args, "y", 80);
    let cz = j_i32(args, "cz", 0);
    let r = j_f32(args, "r", 8.0).max(3.5);
    let h = j_f32(args, "h", r * 1.15).max(4.0);
    let shape = j_str(args, "shape", "hemisphere").to_lowercase();
    let roof = world
        .palette
        .get_or_insert(j_str(args, "roof", "oxidized_copper"));
    let rib = world
        .palette
        .get_or_insert(j_str(args, "rib", "gold_block"));
    let finial = world
        .palette
        .get_or_insert(j_str(args, "finial", "gold_block"));
    let ribs = j_i32(args, "ribs", 8);
    let fin_h = j_i32(args, "finial_h", 4);
    let hi = h.ceil() as i32;

    let rad_at = |dy: i32| -> f32 {
        let t = (dy as f32 / hi.max(1) as f32).clamp(0.0, 1.0);
        match shape.as_str() {
            "onion" => {
                let mut v =
                    r * (1.0 + 0.16 * (PI * (t * 1.7).min(1.0)).sin()) * (1.0 - t).powf(0.85);
                if t > 0.72 {
                    v *= ((1.0 - t) / 0.28).max(0.0).powf(0.55);
                }
                v
            }
            "pointed" => r * (1.0 - t.powf(1.35)).max(0.0).powf(0.72),
            _ => r * (1.0 - t * t).max(0.0).sqrt(),
        }
    };

    for dy in 0..=hi {
        let rad = rad_at(dy);
        let rad_next = if dy < hi { rad_at(dy + 1) } else { 0.0 };
        // Guarantee horizontal radial overlap between consecutive vertical rings so flat crowns
        // and bulbous onion necks NEVER leave concentric open-sky rings!
        let inner_r = if dy == hi {
            0.0
        } else {
            (rad - 1.25).min(rad_next - 0.55).max(0.0)
        };
        let outer_r = rad.max(rad_next) + 0.45;
        let ri = outer_r.ceil() as i32 + 1;
        for dx in -ri..=ri {
            for dz in -ri..=ri {
                let dist = ((dx * dx + dz * dz) as f32).sqrt();
                if dist >= inner_r && dist <= outer_r {
                    if shape == "observatory_slit" && dx.abs() <= 1 && dz >= 0 && dy >= 1 {
                        world.set_id(
                            cx + dx,
                            y0 + dy,
                            cz + dz,
                            if dx.abs() == 1 { rib } else { 0 },
                        );
                        continue;
                    }
                    let on_rib = if ribs > 0 && rad >= 2.5 {
                        let ang = (dz as f32).atan2(dx as f32);
                        let sa = 2.0 * PI / ribs as f32;
                        (((ang + sa * 0.5).rem_euclid(sa)) - sa * 0.5).abs() < 0.11
                    } else {
                        false
                    };
                    world.set_id(cx + dx, y0 + dy, cz + dz, if on_rib { rib } else { roof });
                }
            }
        }
    }
    if shape == "observatory_slit" {
        let tube = world
            .palette
            .get_or_insert(j_str(args, "telescope", "copper_block"));
        let lens = world.palette.get_or_insert("light_blue_stained_glass");
        let len = (r * 1.15) as i32;
        for k in 0..len {
            let ty = y0 + 2 + (k as f32 * 0.65).round() as i32;
            world.set_id(cx, ty, cz + k, tube);
            world.set_id(cx, ty + 1, cz + k, tube);
        }
        world.set_id(
            cx,
            y0 + 2 + (len as f32 * 0.65).round() as i32,
            cz + len,
            lens,
        );
    } else {
        for k in 1..=fin_h {
            world.set_id(cx, y0 + hi + k, cz, finial);
        }
    }
}

pub(super) fn build_roof_spire(world: &mut World, args: &Value) {
    let cx = j_i32(args, "cx", 0);
    let y0 = j_i32(args, "y", 80);
    let cz = j_i32(args, "cz", 0);
    let r = j_f32(args, "r", 5.5).max(2.5);
    let h = j_i32(args, "h", 16).max(6);
    let shape = j_str(args, "shape", "cone").to_lowercase();
    let high_detail = j_str(args, "detail_level", "").eq_ignore_ascii_case("high")
        || j_str(args, "detail_level", "").eq_ignore_ascii_case("sculpted");
    let roof_s = j_str(args, "roof", "deepslate_tiles");
    let roof = world.palette.get_or_insert(roof_s);
    let trim = world.palette.get_or_insert(j_str(
        args,
        "trim",
        if high_detail {
            "polished_deepslate"
        } else {
            "gold_block"
        },
    ));
    let fin_h = j_i32(args, "finial_h", 4);
    let fin_wall = world.palette.get_or_insert("deepslate_tile_wall");
    let fin_bar = world.palette.get_or_insert("iron_bars");
    let fin_rod = world.palette.get_or_insert("lightning_rod");
    for dy in 0..h {
        let t = dy as f32 / (h - 1).max(1) as f32;
        let rad = if shape == "curved" || high_detail {
            r * (1.0 - t).powf(1.38)
        } else {
            r * (1.0 - t)
        };
        let ri = rad.ceil() as i32 + 1;
        for dx in -ri..=ri {
            for dz in -ri..=ri {
                let dist = if shape == "pyramid" {
                    dx.abs().max(dz.abs()) as f32
                } else {
                    ((dx * dx + dz * dz) as f32).sqrt()
                };
                if dist >= rad - 1.25 && dist <= rad + 0.45 {
                    let spiral = shape == "spiral"
                        && rad > 1.2
                        && (((dz as f32).atan2(dx as f32) + dy as f32 * 0.45).rem_euclid(PI))
                            < 0.35;
                    world.set_id(
                        cx + dx,
                        y0 + dy,
                        cz + dz,
                        if spiral || dy == 0 || (!high_detail && dy == h / 2) {
                            trim
                        } else {
                            roof
                        },
                    );
                }
            }
        }
    }
    if high_detail {
        for k in 0..fin_h {
            let fb = if k == 0 {
                fin_wall
            } else if k + 1 == fin_h {
                fin_rod
            } else {
                fin_bar
            };
            world.set_id(cx, y0 + h + k, cz, fb);
        }
    } else {
        for k in 0..fin_h {
            world.set_id(cx, y0 + h + k, cz, trim);
        }
    }
}

pub(super) fn build_roof_mound(world: &mut World, args: &Value) {
    let cx = j_i32(args, "cx", 0);
    let y0 = j_i32(args, "y", 72);
    let cz = j_i32(args, "cz", 0);
    let rx = j_f32(args, "rx", 12.0).max(4.0);
    let rz = j_f32(args, "rz", 11.0).max(4.0);
    let h = j_i32(args, "h", 7).max(3);
    let top = world
        .palette
        .get_or_insert(j_str(args, "top", "grass_block"));
    let alt = world
        .palette
        .get_or_insert(j_str(args, "alt", "moss_block"));
    let dirt = world.palette.get_or_insert("dirt");
    for x in (cx - rx as i32 - 1)..=(cx + rx as i32 + 1) {
        for z in (cz - rz as i32 - 1)..=(cz + rz as i32 + 1) {
            let r = (((x - cx) as f32 / rx).powi(2) + ((z - cz) as f32 / rz).powi(2)).sqrt();
            if r > 1.0 {
                continue;
            }
            let ry = y0 + (h as f32 * (r * PI * 0.5).cos().max(0.0).powf(1.15)).round() as i32;
            for yy in y0..=ry {
                let b = if yy == ry {
                    if hash2(x, z, 23) < 0.22 { alt } else { top }
                } else {
                    dirt
                };
                world.set_id(x, yy, z, b);
            }
        }
    }
}
