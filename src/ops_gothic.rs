use crate::world::World;
use serde_json::Value;
use std::collections::HashSet;
use std::f32::consts::{PI, TAU};

#[inline]
fn j_i32(v: &Value, k: &str, def: i32) -> i32 {
    v.get(k).and_then(|x| x.as_i64()).map(|x| x as i32).unwrap_or(def)
}
#[inline]
fn j_f32(v: &Value, k: &str, def: f32) -> f32 {
    v.get(k).and_then(|x| x.as_f64()).map(|x| x as f32).unwrap_or(def)
}
#[inline]
fn j_bool(v: &Value, k: &str, def: bool) -> bool {
    v.get(k).and_then(|x| x.as_bool()).unwrap_or(def)
}
#[inline]
fn j_str<'a>(v: &'a Value, k: &str, def: &'a str) -> &'a str {
    v.get(k).and_then(|x| x.as_str()).unwrap_or(def)
}
fn j_vec3(v: &Value, k: &str, def: [f32; 3]) -> [f32; 3] {
    if let Some(a) = v.get(k).and_then(|x| x.as_array()) {
        if a.len() == 3 {
            return [
                a[0].as_f64().unwrap_or(def[0] as f64) as f32,
                a[1].as_f64().unwrap_or(def[1] as f64) as f32,
                a[2].as_f64().unwrap_or(def[2] as f64) as f32,
            ];
        }
    }
    def
}

#[inline]
fn hash2(x: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x.wrapping_mul(374761393))
        .wrapping_add(z.wrapping_mul(668265263))
        .wrapping_add((seed as i32).wrapping_mul(1274126177)) as u32;
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    ((h ^ (h >> 16)) & 0xFFFF) as f32 / 65535.0
}

#[inline]
fn vnoise(x: f32, z: f32, scale: f32, seed: u32) -> f32 {
    let sx = x / scale;
    let sz = z / scale;
    let ix = sx.floor() as i32;
    let iz = sz.floor() as i32;
    let fx = sx - ix as f32;
    let fz = sz - iz as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uz = fz * fz * (3.0 - 2.0 * fz);
    let a = hash2(ix, iz, seed) + (hash2(ix + 1, iz, seed) - hash2(ix, iz, seed)) * ux;
    let b = hash2(ix, iz + 1, seed) + (hash2(ix + 1, iz + 1, seed) - hash2(ix, iz + 1, seed)) * ux;
    a + (b - a) * uz
}

#[inline]
fn smooth_fbm(x: f32, z: f32, seed: f32) -> f32 {
    let mut out = 0.0f32;
    let mut amp = 1.0f32;
    let mut freq = 0.011f32;
    let mut norm = 0.0f32;
    for i in 0..4 {
        let ph = seed + i as f32 * 1.73;
        out += amp
            * (x * freq + (z * freq * 0.87 + ph).cos() * 1.6 + ph).sin()
            * (z * freq * 1.05 - (x * freq * 0.92 - ph).sin() * 1.4 - ph * 0.6).cos();
        norm += amp;
        amp *= 0.52;
        freq *= 2.08;
    }
    out / norm
}

#[inline]
fn fill_col(w: &mut World, x: i32, y0: i32, y1: i32, z: i32, bid: u16) {
    let (a, b) = (y0.min(y1), y0.max(y1));
    for y in a..=b {
        w.set_id(x, y, z, bid);
    }
}

fn line3d(w: &mut World, p0: [f32; 3], p1: [f32; 3], bid: u16, radius: f32) {
    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let dz = p1[2] - p0[2];
    let steps = (dx.abs().max(dy.abs()).max(dz.abs()) * 2.0).ceil().max(1.0) as i32;
    let ir = radius.ceil() as i32;
    let mut prev: Option<(i32, i32, i32)> = None;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let cx = (p0[0] + dx * t).round() as i32;
        let cy = (p0[1] + dy * t).round() as i32;
        let cz = (p0[2] + dz * t).round() as i32;
        if ir <= 0 {
            if let Some((px, py, pz)) = prev {
                if cx != px && cy != py {
                    w.set_id(cx, py, pz, bid);
                }
                if (cx != px || cy != py) && cz != pz {
                    w.set_id(cx, cy, pz, bid);
                }
            }
            w.set_id(cx, cy, cz, bid);
            prev = Some((cx, cy, cz));
        } else {
            let r2 = radius * radius + 0.25;
            for ox in -ir..=ir {
                for oy in -ir..=ir {
                    for oz in -ir..=ir {
                        if (ox * ox + oy * oy + oz * oz) as f32 <= r2 {
                            w.set_id(cx + ox, cy + oy, cz + oz, bid);
                        }
                    }
                }
            }
        }
    }
}

/// 1. Mirror-Lake Alpine Amphitheater Terrain + Stepped Octagonal Marble Sanctuary Island!
/// Uses 7 asymmetric ridged Dolomite/Alpine massifs + open scenic Mirror Sea coves + organic windswept snowdrifts
/// (ZERO circular mud-bowl walls, ZERO flat ruler snowlines!).
/// Supports optional `outer_only_min_r` to live-resculpt surrounding mountains without touching an already-built palace!
pub fn sculpt_mirror_lake_amphitheater(world: &mut World, args: &Value) -> HashSet<(i32, i32)> {
    let cx = j_i32(args, "cx", 0);
    let cz = j_i32(args, "cz", 0);
    let rx = j_i32(args, "rx", 230).clamp(48, 1024);
    let rz = j_i32(args, "rz", rx).clamp(48, 1024);
    let water_y = j_i32(args, "water_y", 62);
    let peak_h = j_f32(args, "peak_height", 118.0);
    let plaza_r = j_f32(args, "center_plaza_r", 78.0);
    let plaza_y = j_i32(args, "center_plaza_y", 68);
    let plaza_cz = j_i32(args, "center_plaza_z", cz - 8);
    let south_bay_z = j_f32(args, "south_bay_z", (cz + 146) as f32);
    let outer_only_min_r = j_f32(args, "outer_only_min_r", 0.0);
    let seed = j_f32(args, "seed", 1.37);

    let b_dslate = world.palette.get_or_insert("deepslate");
    let b_stone = world.palette.get_or_insert("stone");
    let b_and = world.palette.get_or_insert("andesite");
    let b_dior_raw = world.palette.get_or_insert("diorite");
    let b_dirt = world.palette.get_or_insert("dirt");
    let b_grass = world.palette.get_or_insert("grass_block");
    let b_moss = world.palette.get_or_insert("moss_block");
    let b_snow = world.palette.get_or_insert("snow_block");
    let b_water = world.palette.get_or_insert("water");
    let bw = world.palette.get_or_insert("white_concrete");
    let bq = world.palette.get_or_insert("smooth_quartz");
    let bcal = world.palette.get_or_insert("calcite");
    let bdior = world.palette.get_or_insert("polished_diorite");
    let bpil = world.palette.get_or_insert("quartz_pillar");
    let bdwall = world.palette.get_or_insert("diorite_wall");
    let blc = world.palette.get_or_insert("light_blue_concrete");
    let blt = world.palette.get_or_insert("cyan_concrete");
    let bcp = world.palette.get_or_insert("purple_concrete");
    let bcm = world.palette.get_or_insert("magenta_concrete");
    let bsc = world.palette.get_or_insert("sea_lantern");
    let bsp = world.palette.get_or_insert("pearlescent_froglight");
    let bl = world.palette.get_or_insert("lantern[hanging=false]");

    let w_span = (rx * 2 + 1) as usize;
    let d_span = (rz * 2 + 1) as usize;
    let x0 = cx - rx;
    let z0 = cz - rz;
    let mut hm = vec![water_y - 5; w_span * d_span];
    let mut is_pal = vec![false; w_span * d_span];
    let mut snow_n = vec![0.0f32; w_span * d_span];

    // 7 Dramatic Asymmetric Alpine Massifs & Gentle Cherry Peninsulas framing open Mirror Sea vistas!
    // (offset_x_frac, offset_z_frac, rx_frac, rz_frac, height_frac, ridge_angle_rad, spire_power)
    let massifs: [(f32, f32, f32, f32, f32, f32, f32); 7] = [
        (-0.54, -0.74, 0.36, 0.30, 1.02, 0.55, 1.45), // NW Grand Matterhorn Spire
        (0.56, -0.72, 0.38, 0.31, 1.10, -0.48, 1.40), // NE Colossal Dolomite Spire
        (-0.04, -0.82, 0.32, 0.24, 0.84, 0.12, 1.55), // North Central Backdrop Peak (with alpine passes on both sides!)
        (-0.84, -0.06, 0.28, 0.40, 0.44, 1.25, 1.25), // Far West Rolling Cherry Peninsula & Ridge
        (0.84, -0.04, 0.28, 0.40, 0.48, -1.20, 1.25), // Far East Rolling Cherry Peninsula & Ridge
        (-0.74, 0.66, 0.30, 0.26, 0.24, 0.70, 1.15),  // SW Emerald Cherry Cove Islet
        (0.74, 0.68, 0.30, 0.26, 0.22, -0.70, 1.15),  // SE Emerald Cherry Cove Islet
    ];

    let rxf = rx as f32;
    let rzf = rz as f32;

    for dz in 0..d_span {
        let wz = z0 + dz as i32;
        let zf = (wz - cz) as f32;
        for dx in 0..w_span {
            let wx = x0 + dx as i32;
            let xf = (wx - cx) as f32;

            let n1 = smooth_fbm(xf * 1.15, zf * 1.15, seed);
            let n2 = smooth_fbm(xf * 2.3 + 41.0, zf * 2.3 - 29.0, seed + 3.84);
            let n3 = smooth_fbm(xf * 4.4 - 17.0, zf * 4.4 + 63.0, seed + 8.12);
            let ridge_hi = 1.0 - n1.abs();
            let ridge_mid = 1.0 - n2.abs();

            let lake_bed = (water_y as f32 - 6.0) + n2 * 2.0;

            // Accumulate sculpted asymmetric peaks via smooth-max union
            let mut m_h = 0.0f32;
            for &(mx, mz, mrx, mrz, mh, mang, spow) in &massifs {
                let dxm = xf - mx * rxf;
                let dzm = zf - mz * rzf;
                let (cs, sn) = (mang.cos(), mang.sin());
                let rx_rot = (dxm * cs - dzm * sn) / (mrx * rxf);
                let rz_rot = (dxm * sn + dzm * cs) / (mrz * rzf);
                // Organic multi-spur alpine silhouette
                let ang_m = rz_rot.atan2(rx_rot);
                let spur = 1.0 + 0.20 * (ang_m * 3.0 + n1 * 2.4).sin() + 0.10 * (ang_m * 5.0 - n2 * 2.0).cos();
                let d_m = (rx_rot * rx_rot + rz_rot * rz_rot).sqrt() / spur;
                if d_m < 1.0 {
                    let base_fall = (1.0 - d_m).powf(spow);
                    let crest = 0.56 + 0.30 * ridge_hi * ridge_hi + 0.14 * ridge_mid;
                    let h_add = base_fall * peak_h * mh * crest + base_fall * n3 * 4.5;
                    // Smooth max blend between adjacent massifs
                    let diff = (m_h - h_add).abs();
                    m_h = m_h.max(h_add) + (8.0 - diff).max(0.0).powi(2) / 32.0;
                }
            }

            // Gentle seamless outer edge taper ONLY in the outermost 18 blocks so peaks never look clipped
            let edge_d = xf.abs().max(zf.abs());
            let edge_lim = rxf.min(rzf) - 22.0;
            let ot = 1.0 - (((edge_d - edge_lim) / 22.0).clamp(0.0, 1.0)).powi(2);
            let mut h = if m_h > 0.5 {
                let land_blend = (m_h / 14.0).clamp(0.0, 1.0);
                let land_h = (water_y as f32 + 1.2) + m_h * ot;
                lake_bed * (1.0 - land_blend) + land_h * land_blend
            } else {
                lake_bed
            };

            // Keep central Mirror Lake basin clear & serene around the Sanctuary Island and South Bay!
            let r_lake = (xf * xf + (wz - plaza_cz) as f32 * (wz - plaza_cz) as f32).sqrt();
            let clear_lake = 1.0 - ((r_lake - (plaza_r + 36.0)) / 32.0).clamp(0.0, 1.0);
            let d_bay = ((xf / 78.0).powi(2) + ((wz as f32 - south_bay_z) / 56.0).powi(2)).sqrt();
            let clear_bay = 1.0 - ((d_bay - 0.72) / 0.32).clamp(0.0, 1.0);
            let clear_w = clear_lake.max(clear_bay);
            h = h * (1.0 - clear_w) + lake_bed * clear_w;

            let idx = dz * w_span + dx;
            hm[idx] = h.round() as i32;
            snow_n[idx] = n1 * 0.6 + n2 * 0.4;

            if plaza_r > 4.0 && outer_only_min_r <= 0.0 {
                let d_circ = ((xf / plaza_r).powi(2) + ((wz - plaza_cz) as f32 / (plaza_r * 0.975)).powi(2)).sqrt();
                let d_oct = (xf.abs() * 0.88 + (wz - plaza_cz).abs() as f32 * 0.88) / (plaza_r * 1.30);
                is_pal[idx] = d_circ.max(d_oct) <= 1.0;
            }
        }
    }

    world.begin_tx("mirror_lake_amphitheater", true);
    let y_floor = water_y - 14;
    for dz in 0..d_span {
        let wz = z0 + dz as i32;
        for dx in 0..w_span {
            let wx = x0 + dx as i32;
            let idx = dz * w_span + dx;

            if outer_only_min_r > 0.0 {
                let xf = (wx - cx) as f32;
                let zrel = (wz - plaza_cz) as f32;
                let r_pal = (xf * xf + zrel * zrel).sqrt();
                if r_pal <= outer_only_min_r {
                    continue;
                }
                // Preserve South Resonance Plaza, Viaduct & Bridge Obelisks!
                let d_sp = ((xf).powi(2) + (wz as f32 - south_bay_z).powi(2)).sqrt();
                if d_sp <= 42.0 {
                    continue;
                }
                if (wx - cx).abs() <= 22 && wz >= plaza_cz + 58 && wz <= south_bay_z as i32 {
                    continue;
                }
            }

            if is_pal[idx] {
                fill_col(world, wx, y_floor, water_y - 8, wz, b_dslate);
                let xf = (wx - cx) as f32;
                let zrel = (wz - plaza_cz) as f32;
                let d_circ = ((xf / plaza_r).powi(2) + (zrel / (plaza_r * 0.975)).powi(2)).sqrt();
                let d_oct = (xf.abs() * 0.88 + zrel.abs() * 0.88) / (plaza_r * 1.30);
                let d_edge = d_circ.max(d_oct);

                fill_col(world, wx, water_y - 7, plaza_y - 2, wz, if d_edge > 0.94 { bdior } else { b_stone });
                world.set_id(wx, plaza_y - 1, wz, bq);
                if d_edge >= 0.968 {
                    world.set_id(wx, plaza_y, wz, bw);
                    if !(wx.abs() <= 12 && wz > plaza_cz + (plaza_r as i32 - 14)) {
                        if (wx.abs() + wz.abs()) % 7 == 0 {
                            world.set_id(wx, plaza_y + 1, wz, bpil);
                            world.set_id(wx, plaza_y + 2, wz, bpil);
                            world.set_id(wx, plaza_y + 3, wz, bl);
                        } else {
                            world.set_id(wx, plaza_y + 1, wz, bdwall);
                        }
                    }
                } else if d_edge >= 0.935 {
                    let is_l = wx < cx;
                    let blk = if (wx + wz).rem_euclid(4) == 0 {
                        if is_l { bsc } else { bsp }
                    } else if is_l {
                        blc
                    } else {
                        bcp
                    };
                    world.set_id(wx, plaza_y, wz, blk);
                } else {
                    let pblk = if wx.rem_euclid(8) == 0 || wz.rem_euclid(8) == 0 {
                        bw
                    } else if (wx.abs() + wz.abs()) % 16 == 0 {
                        if wx < cx { blt } else { bcm }
                    } else if (wx + wz).rem_euclid(2) == 0 {
                        bq
                    } else {
                        bcal
                    };
                    world.set_id(wx, plaza_y, wz, pblk);
                }
                continue;
            }

            let hy = hm[idx];
            let h_xm = hm[dz * w_span + dx.saturating_sub(1)];
            let h_xp = hm[dz * w_span + (dx + 1).min(w_span - 1)];
            let h_zm = hm[dz.saturating_sub(1) * w_span + dx];
            let h_zp = hm[(dz + 1).min(d_span - 1) * w_span + dx];
            let slope = (hy - h_xm).abs().max((hy - h_xp).abs()).max((hy - h_zm).abs()).max((hy - h_zp).abs());

            // In outer_only resculpt mode, erase old terrain/trees above the new surface while keeping sky crags/arcs/shards untouched!
            if outer_only_min_r > 0.0 {
                let clear_top = (hy.max(water_y) + 1).max(water_y + 1);
                // Avoid erasing floating crags perched around (±138, Y=88..176, -50)
                let near_crag = (((wx - cx).abs() as f32 - 138.0).powi(2) + ((wz - cz + 50) as f32).powi(2)).sqrt() < 34.0;
                let max_clear_y = if near_crag { 84 } else { 205 };
                for wy in clear_top..=max_clear_y {
                    let cur = world.get_id(wx, wy, wz);
                    if cur != 0 {
                        let bn = world.palette.vis(cur).base_name.as_str();
                        if matches!(
                            bn,
                            "grass_block" | "dirt" | "moss_block" | "stone" | "andesite" | "diorite"
                            | "deepslate" | "snow_block" | "calcite" | "spruce_log" | "spruce_leaves"
                            | "cherry_log" | "cherry_leaves" | "pink_stained_glass_pane" | "pink_stained_glass"
                        ) {
                            world.set_id(wx, wy, wz, 0);
                        }
                    }
                }
            }

            fill_col(world, wx, y_floor, water_y - 8, wz, b_dslate);
            let y_lo = water_y - 7;
            // Organic wind-swept alpine snow threshold (depends on BOTH noise AND slope!)
            let snow_thresh = 100.0 + snow_n[idx] * 26.0 + (slope as f32) * 14.0;

            if hy >= water_y + 1 {
                if hy - 4 >= y_lo {
                    fill_col(world, wx, y_lo, hy - 4, wz, b_stone);
                }
                for wy in (hy - 3).max(y_lo)..=hy {
                    let blk = if (wy as f32) >= snow_thresh && slope <= 2 {
                        if wy == hy { b_snow } else { bcal }
                    } else if slope >= 2 || (wy as f32) >= snow_thresh - 10.0 {
                        // Sculpted Pale Dolomite / Alpine Rock Strata (ZERO ugly muddy brown dirt walls!)
                        let st = (wy + (snow_n[idx] * 8.0) as i32).rem_euclid(11);
                        if wy == hy && (wy as f32) >= snow_thresh - 4.0 && slope <= 3 {
                            b_snow
                        } else if st <= 2 {
                            bcal
                        } else if st <= 5 {
                            b_dior_raw
                        } else if st <= 8 {
                            b_and
                        } else {
                            b_stone
                        }
                    } else if wy == hy {
                        // Lush emerald shoreline & gentle cherry-meadow hillsides
                        if hy <= water_y + 2 || (wx * 7 + wz * 13).rem_euclid(7) <= 1 {
                            b_moss
                        } else {
                            b_grass
                        }
                    } else if wy >= hy - 2 {
                        if hy <= water_y + 3 { b_moss } else { b_dirt }
                    } else {
                        b_and
                    };
                    world.set_id(wx, wy, wz, blk);
                }
            } else {
                if hy - 1 >= y_lo {
                    fill_col(world, wx, y_lo, hy - 1, wz, b_stone);
                }
                let dl = (((wx - cx) as f32).powi(2) + ((wz - plaza_cz) as f32).powi(2)).sqrt();
                let on_ring = (dl - (plaza_r + 18.0)).abs() < 1.15 || (dl - (plaza_r + 38.0)).abs() < 1.15;
                let ang_l = ((wz - plaza_cz) as f32).atan2((wx - cx) as f32);
                let on_ray = (dl >= plaza_r + 10.0 && dl <= plaza_r + 42.0) && (ang_l * 6.0).sin().abs() < 0.045;
                let blk = if on_ring || on_ray {
                    if wx < cx { bsc } else { bsp }
                } else if (wx + wz).rem_euclid(3) == 0 {
                    b_and
                } else {
                    b_stone
                };
                world.set_id(wx, hy, wz, blk);
            }

            if hy < water_y {
                fill_col(world, wx, (hy + 1).max(y_lo), water_y, wz, b_water);
            }
        }
    }
    world.commit_tx()
}

/// 2. Upgraded Multi-Lobed Organic Fractured Floating Sky Crag + Optional Waterfall & Belvedere!
pub fn sculpt_organic_sky_crag(world: &mut World, args: &Value) -> HashSet<(i32, i32)> {
    let cx = j_i32(args, "cx", 0);
    let cz = j_i32(args, "cz", 0);
    let top_y = j_i32(args, "top_y", 134);
    let rx = j_f32(args, "rx", 26.0).clamp(8.0, 120.0);
    let rz = j_f32(args, "rz", rx * 0.85).clamp(8.0, 120.0);
    let depth = j_i32(args, "depth", 42).clamp(12, 160);
    let theme = j_str(args, "theme", "").to_lowercase();
    let water_y = j_i32(args, "water_y", 62);
    let seed = j_i32(args, "seed", 701) as u32;
    let has_shrine = j_bool(args, "belvedere", false);
    let has_crystals = args.get("crystals").and_then(|v| v.as_bool()).unwrap_or(!theme.is_empty());
    let wf_dir = args.get("waterfall_dir").and_then(|v| v.as_array()).and_then(|a| {
        if a.len() == 2 {
            Some((a[0].as_i64().unwrap_or(0) as i32, a[1].as_i64().unwrap_or(0) as i32))
        } else {
            None
        }
    });

    let bstone = world.palette.get_or_insert(j_str(args, "rock", "stone"));
    let band = world.palette.get_or_insert(j_str(args, "cliff", "andesite"));
    let bds = world.palette.get_or_insert(j_str(args, "deep", "deepslate"));
    let bdirt = world.palette.get_or_insert(j_str(args, "sub", "dirt"));
    let bgrass = world.palette.get_or_insert(j_str(args, "top", "grass_block"));
    let bmoss = world.palette.get_or_insert(j_str(args, "top_alt", "moss_block"));
    let bwater = world.palette.get_or_insert("water");
    let bwglass = world.palette.get_or_insert("white_stained_glass");
    let bq = world.palette.get_or_insert(j_str(args, "rim", "stone_bricks"));
    let is_conflict = theme == "conflict";
    let def_crys = if is_conflict { "amethyst_block" } else { "packed_ice" };
    let def_glow = if is_conflict { "pearlescent_froglight" } else { "sea_lantern" };
    let bcrys = world.palette.get_or_insert(j_str(args, "crystal", def_crys));
    let bglow = world.palette.get_or_insert(j_str(args, "glow", def_glow));
    let bglass = world.palette.get_or_insert(if is_conflict { "magenta_stained_glass" } else { "light_blue_stained_glass" });

    world.begin_tx("sky_island", (rx * rz) > 500.0);
    let irx = rx.ceil() as i32 + 5;
    let irz = rz.ceil() as i32 + 5;
    for dz in -irz..=irz {
        for dx in -irx..=irx {
            let ang = (dz as f32).atan2(dx as f32);
            let lobe = 1.0 + 0.18 * (ang * 3.0 + seed as f32).sin() + 0.11 * (ang * 5.0 - seed as f32 * 0.5).cos();
            let rn = ((dx as f32 / (rx * lobe)).powi(2) + (dz as f32 / (rz * lobe)).powi(2)).sqrt();
            if rn > 1.0 {
                continue;
            }
            let wx = cx + dx;
            let wz = cz + dz;
            let nb = vnoise(wx as f32, wz as f32, 16.0, seed) * 2.0 - 1.0;
            let nc = (vnoise(wx as f32, wz as f32, 8.5, seed + 77) * 2.0 - 1.0).abs();
            let under = (depth as f32 * (1.0 - rn * rn).max(0.0).powf(0.78) * (0.68 + 0.52 * (0.5 + 0.5 * nb))
                + nc * 12.0 * (1.0 - rn))
                .round() as i32;
            let top_bump = (2.0 * (1.0 - rn * 1.2).max(0.0) + nb * 1.5).round() as i32;
            let y_hi = top_y + top_bump;
            let y_lo = (top_y - under.max(3)).max(world.min_y_limit + 1);
            for wy in y_lo..=y_hi {
                let blk = if wy == y_hi {
                    if nb > -0.25 || rn > 0.6 { bgrass } else { bmoss }
                } else if wy >= y_hi - 2 {
                    if rn < 0.82 { bdirt } else { band }
                } else if has_crystals && wy <= y_lo + 4 && nc > 0.36 {
                    if wy == y_lo && (dx + dz).rem_euclid(3) == 0 { bglow } else { bcrys }
                } else if wy < top_y - depth / 2 {
                    bds
                } else if (wy + (nb * 5.0) as i32).rem_euclid(7) < 2 {
                    band
                } else {
                    bstone
                };
                world.set_id(wx, wy, wz, blk);
            }
        }
    }

    if let Some((wdx, wdz)) = wf_dir {
        if wdx != 0 || wdz != 0 {
            let wf_x = cx + wdx * (rx * 0.72) as i32;
            let wf_z = cz + wdz * (rz * 0.72) as i32;
            for ox in -4..=4 {
                for oz in -4..=4 {
                    if ox * ox + oz * oz <= 15 {
                        world.set_id(wf_x + ox, top_y, wf_z + oz, if ox * ox + oz * oz <= 2 { bglow } else { bq });
                        world.set_id(wf_x + ox, top_y + 1, wf_z + oz, bwater);
                        world.set_id(wf_x + ox, top_y + 2, wf_z + oz, 0);
                    }
                }
            }
            let fx = cx + wdx * (rx as i32 + 1);
            let fz = cz + wdz * (rz as i32 + 1);
            line3d(world, [wf_x as f32, (top_y + 1) as f32, wf_z as f32], [fx as f32, (top_y + 1) as f32, fz as f32], bwater, 1.5);
            for wy in water_y..=top_y + 1 {
                for wo in -2..=2 {
                    let px = fx + (-wdz) * wo;
                    let pz = fz + wdx * wo;
                    world.set_id(px, wy, pz, if wo.abs() <= 1 || wy.rem_euclid(3) != 0 { bwater } else { bwglass });
                }
            }
            // Foam & crystal splash ring at lake surface!
            for ox in -6..=6 {
                for oz in -6..=6 {
                    let d = ((ox * ox + oz * oz) as f32).sqrt();
                    if d <= 2.4 {
                        world.set_id(fx + ox, water_y + 1, fz + oz, bwglass);
                    } else if d <= 4.2 && (ox + oz).rem_euclid(2) == 0 {
                        world.set_id(fx + ox, water_y, fz + oz, bwglass);
                    } else if d <= 5.4 && (ox * ox + oz * oz) % 5 == 0 {
                        world.set_id(fx + ox, water_y, fz + oz, bglass);
                    }
                }
            }
        }
    }

    if has_shrine {
        let mut s_args = args.clone();
        s_args["y"] = serde_json::json!(top_y + 2);
        s_args["radius"] = serde_json::json!((rx * 0.38).round().clamp(6.0, 14.0) as i32);
        build_belvedere_shrine(world, &s_args);
    }
    world.commit_tx()
}

pub fn build_winged_seraph_finial(world: &mut World, cx: i32, y_base: i32, cz: i32, facing_deg: f32, scale: f32) {
    let bw = world.palette.get_or_insert("white_concrete");
    let bq = world.palette.get_or_insert("smooth_quartz");
    let bg = world.palette.get_or_insert("gold_block");
    let bgl = world.palette.get_or_insert("ochre_froglight");
    let brod = world.palette.get_or_insert("end_rod");

    let h = (10.0 * scale).round().max(7.0) as i32;
    for dy in 0..h {
        world.set_id(cx, y_base + dy, cz, if dy % 2 == 0 { bw } else { bq });
        if dy <= 2 {
            for (ox, oz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                world.set_id(cx + ox, y_base + dy, cz + oz, bw);
            }
        }
    }
    world.set_id(cx, y_base + h, cz, bgl);
    world.set_id(cx, y_base + h + 1, cz, bg);
    world.set_id(cx, y_base + h + 2, cz, brod);
    world.set_id(cx, y_base + h + 3, cz, brod);

    let rad = facing_deg.to_radians();
    let (ux, uz) = (rad.cos(), rad.sin());
    let span = (8.0 * scale).round().max(5.0) as i32;
    for side in [-1.0f32, 1.0] {
        let mut py = y_base + (h as f32 * 0.45) as i32;
        let mut pz = cz;
        for step in 1..=span {
            let t = step as f32 / span as f32;
            let wx = (cx as f32 + side * ux * step as f32).round() as i32;
            let wz = (cz as f32 + side * uz * step as f32).round() as i32;
            let wy = (y_base as f32 + h as f32 * 0.35 + (t * PI * 0.72).sin() * (h as f32 * 0.85)).round() as i32;
            world.set_id(wx, py, pz, bw);
            world.set_id(wx, wy, pz, bw);
            world.set_id(wx, wy, wz, bw);
            let plume = ((1.0 - (t - 0.45).abs()) * 3.6 * scale).round().max(1.0) as i32;
            for fy in 1..=plume {
                world.set_id(wx, wy - fy, wz, if fy % 2 == 1 { bw } else { bq });
            }
            py = wy;
            pz = wz;
        }
    }
}

/// 3. Deep-Relief 8-Ribbed Frosted-White Gothic Lace Tower + Flared Wing-Eaves + Optional Spiral Ribbon!
pub fn build_lace_spire(world: &mut World, args: &Value) {
    let cx = j_i32(args, "cx", 0);
    let cz = j_i32(args, "cz", 0);
    let y_base = j_i32(args, "y", 68);
    let r = j_i32(args, "radius", 8).clamp(4, 24);
    let shaft_h = j_i32(args, "shaft_h", 72).clamp(16, 260);
    let spire_h = j_i32(args, "spire_h", 60).clamp(16, 220);
    let theme = j_str(args, "theme", "convergence").to_lowercase();
    let flared = j_bool(args, "flared_eaves", true);
    let winged = j_bool(args, "winged_finial", true);
    let wing_deg = j_f32(args, "wing_deg", if theme == "light" { 0.0 } else { 180.0 });
    let spiral = j_bool(args, "spiral_ribbon", false);
    let turns = j_f32(args, "turns", 2.0);
    let num_ribs = j_i32(args, "num_ribs", if r >= 6 { 8 } else { 4 }).max(4);
    let base_acc_h = j_i32(args, "base_accent_h", 12);
    let ground_y = j_i32(args, "ground_y", y_base - 6);

    let bw = world.palette.get_or_insert("white_concrete");
    let bq = world.palette.get_or_insert("smooth_quartz");
    let bcal = world.palette.get_or_insert("calcite");
    let bpil = world.palette.get_or_insert("quartz_pillar");
    let bdior = world.palette.get_or_insert("polished_diorite");
    let bdwall = world.palette.get_or_insert("diorite_wall");
    let bslab = world.palette.get_or_insert("smooth_quartz_slab[type=bottom]");
    let brod = world.palette.get_or_insert("end_rod");
    let bg = world.palette.get_or_insert("gold_block");
    let bgl = world.palette.get_or_insert("ochre_froglight");
    let bp = world.palette.get_or_insert("pearlescent_froglight");
    let bs = world.palette.get_or_insert("sea_lantern");
    let blh = world.palette.get_or_insert("lantern[hanging=true]");

    let (ba1, ba2, ba3, bc1, bc2, br1, br2, br3, bwg, bwl) = match theme.as_str() {
        "light" => (
            world.palette.get_or_insert("cyan_concrete"),
            world.palette.get_or_insert("light_blue_concrete"),
            world.palette.get_or_insert("packed_ice"),
            world.palette.get_or_insert("light_blue_concrete"),
            bg,
            world.palette.get_or_insert("light_blue_concrete"),
            world.palette.get_or_insert("cyan_concrete"),
            world.palette.get_or_insert("prismarine_bricks"),
            world.palette.get_or_insert("light_blue_stained_glass"),
            bs,
        ),
        "conflict" => (
            world.palette.get_or_insert("polished_blackstone"),
            world.palette.get_or_insert("red_concrete"),
            world.palette.get_or_insert("magenta_concrete"),
            world.palette.get_or_insert("purple_concrete"),
            world.palette.get_or_insert("magenta_concrete"),
            world.palette.get_or_insert("deepslate_tiles"),
            world.palette.get_or_insert("purple_concrete"),
            world.palette.get_or_insert("amethyst_block"),
            world.palette.get_or_insert("magenta_stained_glass"),
            bp,
        ),
        _ => (
            world.palette.get_or_insert("crimson_planks"),
            world.palette.get_or_insert("red_concrete"),
            world.palette.get_or_insert("pink_concrete"),
            world.palette.get_or_insert("blue_concrete"),
            world.palette.get_or_insert("light_blue_concrete"),
            world.palette.get_or_insert("purple_concrete"),
            world.palette.get_or_insert("deepslate_tiles"),
            world.palette.get_or_insert("amethyst_block"),
            world.palette.get_or_insert("light_blue_stained_glass"),
            bgl,
        ),
    };

    // 1. Grounded stepped marble plinth
    for wy in (ground_y.min(y_base - 4))..=(y_base + 3) {
        let dy = wy - y_base;
        let rr = r + if dy <= 0 { 2 } else if dy <= 2 { 1 } else { 0 };
        for dx in -rr..=rr {
            for dz in -rr..=rr {
                if ((dx * dx + dz * dz) as f32).sqrt() <= rr as f32 + 0.35 {
                    world.set_id(cx + dx, wy, cz + dz, if dy <= 0 { bdior } else { bw });
                }
            }
        }
    }

    // 2. Deep-Relief Ribbed Shaft
    let tier_step = (shaft_h / 3).max(14);
    let rf = r as f32;
    for dy in 4..shaft_h {
        let wy = y_base + dy;
        let is_belt = (dy % tier_step == 0) || (dy == shaft_h - 1);
        let is_sub = (dy % tier_step == 1) || (dy % tier_step == tier_step - 1);
        for dx in -(r + 2)..=(r + 2) {
            for dz in -(r + 2)..=(r + 2) {
                let d = ((dx * dx + dz * dz) as f32).sqrt();
                let ang = (dz as f32).atan2(dx as f32);
                let rib_phase = (ang * (num_ribs as f32 * 0.5)).cos().abs();
                let is_rib = rib_phase > 0.84;

                if is_belt && d >= rf - 1.4 && d <= rf + 1.5 {
                    world.set_id(cx + dx, wy, cz + dz, if d > rf { bw } else { bq });
                    if d > rf + 0.75 && is_rib {
                        world.set_id(cx + dx, wy + 1, cz + dz, bdwall);
                        world.set_id(cx + dx, wy - 1, cz + dz, if dy % 2 == 0 { bp } else { bq });
                    }
                    continue;
                }
                if d > rf + if is_rib { 1.1 } else { 0.15 } || d < rf - 2.3 {
                    continue;
                }
                if is_rib && d >= rf - 0.5 {
                    let blk = if dy < 4 + base_acc_h {
                        let frac = (dy - 4) as f32 / base_acc_h.max(1) as f32;
                        if frac < 0.38 { ba1 } else if frac < 0.72 { ba2 } else if dy % 2 == 0 { bw } else { ba3 }
                    } else if dy % 3 != 0 {
                        bw
                    } else {
                        bpil
                    };
                    world.set_id(cx + dx, wy, cz + dz, blk);
                    if dy % 6 == 0 && d >= rf + 0.25 {
                        world.set_id(cx + dx, wy + 1, cz + dz, bdwall);
                    }
                } else if d >= rf - 1.5 && d <= rf - 0.1 {
                    let mod_y = dy % tier_step;
                    if (3..=9).contains(&mod_y) && (rib_phase - (0.35 + (mod_y - 3) as f32 * 0.065)).abs() < 0.15 {
                        world.set_id(cx + dx, wy, cz + dz, if mod_y % 2 == 0 { bc1 } else { bc2 });
                    } else if rib_phase < 0.34 && mod_y >= 3 && mod_y <= tier_step - 4 {
                        world.set_id(cx + dx, wy, cz + dz, if d > rf - 0.9 { bwg } else { bwl });
                    } else {
                        world.set_id(cx + dx, wy, cz + dz, if is_sub { bw } else { bcal });
                    }
                } else if d < rf - 1.4 {
                    world.set_id(cx + dx, wy, cz + dz, bq);
                }
            }
        }
    }

    // 3. Open Gothic Belfry Lantern + Dramatic Flared Snow-White Wing-Eaves
    let y_lan = y_base + shaft_h - 1;
    let lan_h = ((spire_h as f32 * 0.30) as i32).max(11);
    let r_lan = ((rf * 0.80).round() as i32).max(3);
    for dx in -(r + 1)..=(r + 1) {
        for dz in -(r + 1)..=(r + 1) {
            let d = ((dx * dx + dz * dz) as f32).sqrt();
            if d <= rf + 0.9 {
                world.set_id(cx + dx, y_lan, cz + dz, bw);
                world.set_id(cx + dx, y_lan + 1, cz + dz, if d <= r_lan as f32 - 1.6 { bp } else { bw });
                if d >= rf - 0.3 && (dx.abs() + dz.abs()) % 2 == 0 {
                    world.set_id(cx + dx, y_lan + 2, cz + dz, bdwall);
                }
            }
        }
    }
    let n_cols = if r >= 6 { 8 } else { 4 };
    for i in 0..n_cols {
        let ang = TAU * i as f32 / n_cols as f32 + if n_cols == 4 { PI * 0.25 } else { 0.0 };
        let px = cx + (ang.cos() * r_lan as f32).round() as i32;
        let pz = cz + (ang.sin() * r_lan as f32).round() as i32;
        for dy in 1..=(lan_h + 1) {
            world.set_id(px, y_lan + dy, pz, if dy % 2 == 0 { bw } else { bpil });
        }
        if i % 2 == 0 {
            let a2 = ang + PI / n_cols as f32;
            let lx = cx + (a2.cos() * (r_lan as f32 - 0.5)).round() as i32;
            let lz = cz + (a2.sin() * (r_lan as f32 - 0.5)).round() as i32;
            world.set_id(lx, y_lan + lan_h - 1, lz, blh);
        }
        if flared && (i % if n_cols == 8 { 2 } else { 1 } == 0) {
            let eave_len = ((rf * 0.78) as i32).max(4);
            for step in 1..=eave_len {
                let ex = cx + (ang.cos() * (r_lan + step) as f32).round() as i32;
                let ez = cz + (ang.sin() * (r_lan + step) as f32).round() as i32;
                let ey = y_lan + lan_h - 2 + ((step as f32).powf(1.38) * 0.58).round() as i32;
                world.set_id(ex, ey, ez, bw);
                world.set_id(ex, ey - 1, ez, bq);
                if step == eave_len {
                    world.set_id(ex, ey + 1, ez, brod);
                } else if step == 1 {
                    world.set_id(ex, y_lan + lan_h - 3, ez, bw);
                }
            }
        }
    }
    for dy in 2..lan_h {
        world.set_id(cx, y_lan + dy, cz, if dy % 3 == 0 { bwl } else { bwg });
    }

    // 4. Steep Concave Gothic Needle Spire with Snow-White Crocket Ridges
    let y_sp = y_lan + lan_h;
    let cone_h = ((spire_h as f32 * 0.72) as i32).max(16);
    for dy in 0..=cone_h {
        let t = dy as f32 / cone_h as f32;
        let cur_r = ((r_lan as f32 + 1.1) * (1.0 - t).max(0.0).powf(1.28)).max(0.0);
        let ir = cur_r.ceil() as i32 + 1;
        for dx in -ir..=ir {
            for dz in -ir..=ir {
                let d = ((dx * dx + dz * dz) as f32).sqrt();
                if cur_r < 0.75 {
                    if dx == 0 && dz == 0 {
                        world.set_id(cx, y_sp + dy, cz, if dy % 2 == 0 { bw } else { bg });
                    }
                    continue;
                }
                if d >= cur_r - 1.35 && d <= cur_r + 0.35 {
                    let ang = (dz as f32).atan2(dx as f32);
                    let is_rib = (ang * (num_ribs as f32 * 0.5)).cos().abs() > 0.86;
                    let blk = if is_rib || dy <= 1 {
                        bw
                    } else if (dy + dx.abs() + dz.abs()) % 5 == 0 {
                        br3
                    } else if dy % 3 == 0 {
                        br2
                    } else {
                        br1
                    };
                    world.set_id(cx + dx, y_sp + dy, cz + dz, blk);
                    if is_rib && dy % 4 == 0 && cur_r >= 2.2 && d >= cur_r - 0.35 {
                        let ox = (dx as f32 * (cur_r + 0.9) / d.max(0.5)).round() as i32;
                        let oz = (dz as f32 * (cur_r + 0.9) / d.max(0.5)).round() as i32;
                        world.set_id(cx + ox, y_sp + dy, cz + oz, bdwall);
                    }
                }
            }
        }
    }

    let tip_y = y_sp + cone_h + 1;
    if winged {
        build_winged_seraph_finial(world, cx, tip_y, cz, wing_deg, (rf / 8.5).max(0.75));
    } else {
        for dy in 0..6 {
            world.set_id(cx, tip_y + dy, cz, if dy == 0 { bg } else if dy == 2 { bgl } else { brod });
        }
    }

    // Optional Coiling Glowing Spiral Staircase Ribbon!
    if spiral {
        let steps = shaft_h * 5;
        let b_trim = if theme == "light" { bc1 } else { bc2 };
        let b_em = if theme == "light" { bs } else { bp };
        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            let ang = t * turns * TAU + if theme == "light" { 0.0 } else { PI };
            let wy = y_base + 5 + (t * (shaft_h - 8) as f32).round() as i32;
            let rr = rf + 2.0;
            let px = cx + (ang.cos() * rr).round() as i32;
            let pz = cz + (ang.sin() * rr).round() as i32;
            world.set_id(px, wy, pz, bw);
            world.set_id(px, wy - 1, pz, if s % 4 != 0 { b_trim } else { b_em });
            world.set_id(px, wy + 1, pz, if s % 3 == 0 { bdwall } else if s % 9 == 0 { bg } else { bslab });
        }
    }
}

/// 4. Authentic Double-Tier Gothic Flying Buttress with Grounded Pinnacle Pier & Carved Flyers!
pub fn build_flying_buttress(world: &mut World, args: &Value) {
    let x_wall = j_i32(args, "x_wall", -22);
    let x_pier = j_i32(args, "x_pier", -33);
    let y_base = j_i32(args, "y", 68);
    let z = j_i32(args, "z", 0);
    let y_low = y_base + j_i32(args, "low_h", 26);
    let y_high = y_base + j_i32(args, "high_h", 41);
    let is_light = j_str(args, "theme", "light") != "conflict";

    let bw = world.palette.get_or_insert("white_concrete");
    let bq = world.palette.get_or_insert("smooth_quartz");
    let bdior = world.palette.get_or_insert("polished_diorite");
    let bdwall = world.palette.get_or_insert("diorite_wall");
    let brod = world.palette.get_or_insert("end_rod");
    let b_acc = world.palette.get_or_insert(if is_light { "light_blue_concrete" } else { "purple_concrete" });
    let b_glow = world.palette.get_or_insert(if is_light { "sea_lantern" } else { "pearlescent_froglight" });

    let pier_top = y_high + 8;
    for wy in (y_base - 6)..=pier_top {
        let pad: i32 = if wy <= y_base + 2 { 2 } else { 1 };
        for ox in -pad..=pad {
            for oz in -pad..=pad {
                if ox.abs() == pad && oz.abs() == pad && wy > y_base + 2 {
                    continue;
                }
                let blk = if wy <= y_base {
                    bdior
                } else if wy == y_base + 14 || wy == y_low {
                    b_acc
                } else if ox.abs() + oz.abs() == pad {
                    bw
                } else {
                    bq
                };
                world.set_id(x_pier + ox, wy, z + oz, blk);
            }
        }
    }
    for dy in 1..=12 {
        if dy <= 5 {
            world.set_id(x_pier, pier_top + dy, z, bw);
            if dy <= 3 {
                for (ox, oz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                    world.set_id(x_pier + ox, pier_top + dy, z + oz, bdwall);
                }
            }
        } else if dy <= 9 {
            world.set_id(x_pier, pier_top + dy, z, if dy % 2 == 1 { bdwall } else { b_glow });
        } else {
            world.set_id(x_pier, pier_top + dy, z, brod);
        }
    }

    let dist = (x_wall - x_pier).abs().max(1);
    let sgn = if x_wall > x_pier { 1 } else { -1 };
    for (ys, ye) in [(y_low - 8, y_low), (y_high - 9, y_high)] {
        for i in 0..=dist {
            let t = i as f32 / dist as f32;
            let wx = x_pier + sgn * i;
            let ay = (ys as f32 + (ye - ys) as f32 * (1.0 - (1.0 - t).powf(1.75)) + (t * PI).sin() * 2.4).round() as i32;
            for oz in -1..=1 {
                world.set_id(wx, ay, z + oz, if oz.abs() == 1 { bw } else { bq });
                world.set_id(wx, ay + 1, z + oz, if oz == 0 { bw } else { bdwall });
                if oz == 0 {
                    world.set_id(wx, ay - 1, z, bq);
                    if i % 3 == 1 {
                        world.set_id(wx, ay + 2, z, bdwall);
                    }
                }
            }
        }
    }
    for i in (2..(dist - 1)).step_by(3) {
        let t = i as f32 / dist as f32;
        let wx = x_pier + sgn * i;
        let yl = ((y_low - 8) as f32 + 8.0 * (1.0 - (1.0 - t).powf(1.75)) + (t * PI).sin() * 2.4).round() as i32;
        let yh = ((y_high - 9) as f32 + 9.0 * (1.0 - (1.0 - t).powf(1.75)) + (t * PI).sin() * 2.4).round() as i32;
        for wy in (yl + 1)..yh {
            world.set_id(wx, wy, z, bdwall);
        }
    }
}

/// 5. 100% SEALED Vaulted Gothic Nave with Reflecting Memory Canal, Bookshelf Archives & Chandeliers!
pub fn build_gothic_nave(world: &mut World, args: &Value) {
    let cx = j_i32(args, "cx", 0);
    let y0 = j_i32(args, "y", 68);
    let z_n = j_i32(args, "z0", -18);
    let z_s = j_i32(args, "z1", 46);
    let hw = j_i32(args, "half_w", 22).clamp(12, 42);
    let wall_h = j_i32(args, "wall_h", 44).clamp(20, 96);
    let peak_h = j_i32(args, "peak_h", 76).clamp(wall_h + 14, 140);

    let bw = world.palette.get_or_insert("white_concrete");
    let bq = world.palette.get_or_insert("smooth_quartz");
    let bcal = world.palette.get_or_insert("calcite");
    let bpil = world.palette.get_or_insert("quartz_pillar");
    let bdwall = world.palette.get_or_insert("diorite_wall");
    let bslab = world.palette.get_or_insert("smooth_quartz_slab[type=bottom]");
    let brod = world.palette.get_or_insert("end_rod");
    let bg = world.palette.get_or_insert("gold_block");
    let bgl = world.palette.get_or_insert("ochre_froglight");
    let bp = world.palette.get_or_insert("pearlescent_froglight");
    let bs = world.palette.get_or_insert("sea_lantern");
    let bshelf = world.palette.get_or_insert("chiseled_bookshelf");
    let bchain = world.palette.get_or_insert("iron_chain");
    let blh = world.palette.get_or_insert("lantern[hanging=true]");
    let bwater = world.palette.get_or_insert("water");

    let blc = world.palette.get_or_insert("light_blue_concrete");
    let blt = world.palette.get_or_insert("cyan_concrete");
    let blp = world.palette.get_or_insert("prismarine_bricks");
    let blg = world.palette.get_or_insert("light_blue_stained_glass");
    let btg = world.palette.get_or_insert("cyan_stained_glass");
    let bct = world.palette.get_or_insert("deepslate_tiles");
    let bcp = world.palette.get_or_insert("purple_concrete");
    let bcr = world.palette.get_or_insert("red_concrete");
    let bmg = world.palette.get_or_insert("magenta_stained_glass");
    let brg = world.palette.get_or_insert("red_stained_glass");

    let in_hw = hw - 4;
    let slope_k = (peak_h - wall_h + 2) as f32 / hw as f32;

    for wz in z_n.min(z_s)..=z_n.max(z_s) {
        let is_rib = (wz - z_n).rem_euclid(12) == 0;
        let bay_pos = (wz - z_n).rem_euclid(12);
        for dx in -(hw + 1)..=(hw + 1) {
            let adx = dx.abs();
            let ext_y = y0 + peak_h - (adx as f32 * slope_k).round() as i32;
            let in_y = if adx <= in_hw {
                (ext_y - 3).min(y0 + peak_h - 10 - ((adx as f32).powf(1.32) * 0.72).round() as i32)
            } else {
                y0
            };

            if adx <= in_hw && wz > z_n.min(z_s) && wz < z_n.max(z_s) {
                fill_col(world, cx + dx, y0 + 1, in_y - 1, wz, 0);
            }

            if adx >= in_hw + 1 {
                for wy in y0..=(y0 + wall_h) {
                    let dy = wy - y0;
                    let win_arch = (wall_h - 8) - (bay_pos - 6).abs() * 2;
                    let in_lancet = !is_rib && (3..=9).contains(&bay_pos) && dy >= 8 && dy <= win_arch;

                    if adx == in_hw + 1 && in_lancet {
                        if bay_pos == 6 {
                            world.set_id(cx + dx, wy, wz, bdwall);
                        } else {
                            let g = if dx < 0 {
                                if dy % 4 < 2 { blg } else { btg }
                            } else if dy % 4 < 2 {
                                brg
                            } else {
                                bmg
                            };
                            world.set_id(cx + dx, wy, wz, g);
                        }
                    } else if adx == in_hw + 2 && in_lancet && matches!(dy, 12 | 22 | 30) && bay_pos != 6 {
                        world.set_id(cx + dx, wy, wz, if dx < 0 { bs } else { bp });
                    } else if adx >= in_hw + 3 && !is_rib {
                        if adx == in_hw + 3 && !in_lancet {
                            world.set_id(cx + dx, wy, wz, if dy % 8 == 0 { bw } else { bq });
                        } else if adx == in_hw + 4 && (dy <= 2 || dy == wall_h - 6 || dy >= wall_h - 1) {
                            world.set_id(cx + dx, wy, wz, bw);
                        }
                    } else if is_rib {
                        world.set_id(cx + dx, wy, wz, if adx >= in_hw + 4 || dy % 4 == 0 { bw } else { bpil });
                    } else {
                        world.set_id(cx + dx, wy, wz, if dy % 12 == 0 || adx == in_hw + 1 { bw } else { bcal });
                    }
                }
                if adx == hw {
                    world.set_id(cx + dx, y0 + wall_h + 1, wz, bw);
                    world.set_id(cx + dx, y0 + wall_h + 2, wz, if is_rib { bw } else { bdwall });
                    if is_rib {
                        world.set_id(cx + dx, y0 + wall_h + 3, wz, bdwall);
                        world.set_id(cx + dx, y0 + wall_h + 4, wz, brod);
                    }
                }
            }

            if adx <= hw {
                let y_start = (y0 + wall_h - 2).max(in_y);
                for wy in y_start..=ext_y {
                    if wy >= ext_y - 1 {
                        let rblk = if is_rib || adx == 0 || adx == 6 || adx == hw {
                            bw
                        } else if dx < 0 {
                            if wz.rem_euclid(4) < 2 { blt } else if adx < 14 { blc } else { blp }
                        } else if wz.rem_euclid(4) < 2 {
                            bct
                        } else if adx < 14 {
                            bcp
                        } else {
                            bcr
                        };
                        world.set_id(cx + dx, wy, wz, rblk);
                    } else if wy == in_y && adx <= in_hw {
                        let vblk = if is_rib || adx == 0 {
                            bw
                        } else if (adx + wz).rem_euclid(9) == 0 {
                            bgl
                        } else if dx < 0 {
                            blc
                        } else {
                            bcp
                        };
                        world.set_id(cx + dx, wy, wz, vblk);
                    } else {
                        world.set_id(cx + dx, wy, wz, bq);
                    }
                }
                if adx == 0 {
                    world.set_id(cx, ext_y + 1, wz, bw);
                    if wz.rem_euclid(2) == 0 {
                        world.set_id(cx, ext_y + 2, wz, bdwall);
                    }
                    if is_rib {
                        world.set_id(cx, ext_y + 3, wz, bg);
                        world.set_id(cx, ext_y + 4, wz, brod);
                    }
                }
            }
        }
    }

    // Interior Reflecting Canal + Bookshelf Archives + Chandeliers
    for wz in (z_n.min(z_s) + 2)..=(z_n.max(z_s) - 2) {
        for dx in -in_hw..=in_hw {
            let adx = dx.abs();
            if adx <= 3 {
                world.set_id(cx + dx, y0 - 2, wz, bq);
                let sub = if adx == 0 || wz.rem_euclid(6) == 0 {
                    if dx < 0 { bs } else { bp }
                } else if dx < 0 {
                    blc
                } else {
                    bcp
                };
                world.set_id(cx + dx, y0 - 1, wz, sub);
                world.set_id(cx + dx, y0, wz, bwater);
            } else if adx == 4 {
                world.set_id(cx + dx, y0, wz, if wz.rem_euclid(4) == 0 { bg } else { bw });
            } else if adx >= in_hw - 2 {
                world.set_id(cx + dx, y0, wz, bq);
                if !matches!(wz.rem_euclid(12), 0 | 1 | 11) {
                    for dy in 1..=6 {
                        if adx == in_hw {
                            world.set_id(cx + dx, y0 + dy, wz, bshelf);
                        } else if dy == 1 && adx == in_hw - 1 {
                            world.set_id(cx + dx, y0 + dy, wz, bslab);
                        }
                    }
                }
            } else {
                world.set_id(cx + dx, y0, wz, if adx % 4 == 0 || wz.rem_euclid(6) == 0 { bw } else { bq });
            }
        }
    }

    let mut cz_ch = z_n.min(z_s) + 10;
    while cz_ch <= z_n.max(z_s) - 4 {
        for wy in (y0 + 30)..(y0 + peak_h - 12) {
            world.set_id(cx, wy, cz_ch, bchain);
        }
        for ox in -3..=3 {
            for oz in -3..=3 {
                let d = ((ox * ox + oz * oz) as f32).sqrt();
                if (2.2..=3.3).contains(&d) {
                    world.set_id(cx + ox, y0 + 30, cz_ch + oz, bg);
                    if ox.abs() == 3 || oz.abs() == 3 {
                        world.set_id(cx + ox, y0 + 29, cz_ch + oz, blh);
                    }
                }
            }
        }
        world.set_id(cx, y0 + 29, cz_ch, bgl);
        cz_ch += 12;
    }
}

/// 6. Colossal 76m-Wide Deep-Relief Gothic Fan Portal + 28m Recessed Arcaea Rose Window + Grand Staircase!
pub fn build_gothic_portal_facade(world: &mut World, args: &Value) {
    let cx = j_i32(args, "cx", 0);
    let y0 = j_i32(args, "y", 68);
    let z_fac = j_i32(args, "cz", 46);
    let half_w = j_i32(args, "half_w", 38).clamp(22, 60);
    let gable_peak = j_i32(args, "gable_h", 98).clamp(56, 160);
    let rw_r = j_i32(args, "rose_r", 14).clamp(8, 24);
    let rw_y = y0 + j_i32(args, "rose_y_off", 52);

    let bw = world.palette.get_or_insert("white_concrete");
    let bq = world.palette.get_or_insert("smooth_quartz");
    let bpil = world.palette.get_or_insert("quartz_pillar");
    let bdior = world.palette.get_or_insert("polished_diorite");
    let bdwall = world.palette.get_or_insert("diorite_wall");
    let brod = world.palette.get_or_insert("end_rod");
    let bg = world.palette.get_or_insert("gold_block");
    let bgl = world.palette.get_or_insert("ochre_froglight");
    let bp = world.palette.get_or_insert("pearlescent_froglight");
    let bs = world.palette.get_or_insert("sea_lantern");
    let bdark = world.palette.get_or_insert("dark_oak_planks");
    let bl = world.palette.get_or_insert("lantern[hanging=false]");
    let bqst_n = world.palette.get_or_insert("smooth_quartz_stairs[facing=north,half=bottom]");
    let blc = world.palette.get_or_insert("light_blue_concrete");
    let blt = world.palette.get_or_insert("cyan_concrete");
    let blg = world.palette.get_or_insert("light_blue_stained_glass");
    let bcr = world.palette.get_or_insert("red_concrete");
    let bcm = world.palette.get_or_insert("magenta_concrete");
    let bcp = world.palette.get_or_insert("purple_concrete");
    let brg = world.palette.get_or_insert("red_stained_glass");
    let bmg = world.palette.get_or_insert("magenta_stained_glass");

    // 1. 5-block Deep-Relief Snow-White Lace Facade
    for dx in -half_w..=half_w {
        let adx = dx.abs();
        let gh = (gable_peak as f32 - adx as f32 * 1.48).round() as i32;
        if gh < 34 {
            continue;
        }
        let is_col = adx % 4 == 0;
        let is_but = matches!(adx, 18 | 19 | 28 | 29);
        for dy in 0..=gh {
            let wy = y0 + dy;
            if adx <= 8 && dy < (32.0 - (adx * adx) as f32 * 0.28).round() as i32 {
                continue;
            }
            for dz in -3..=0 {
                world.set_id(cx + dx, wy, z_fac + dz, bq);
            }
            if is_but {
                for dz in 0..=3 {
                    world.set_id(cx + dx, wy, z_fac + dz, if dz >= 2 { bw } else { bpil });
                }
                if dy % 6 == 0 {
                    world.set_id(cx + dx, wy, z_fac + 4, bdwall);
                }
            } else if is_col {
                world.set_id(cx + dx, wy, z_fac + 1, bw);
                world.set_id(cx + dx, wy, z_fac + 2, if dy % 2 == 0 { bw } else { bpil });
            } else {
                let my = dy % 18;
                if (3..=13).contains(&my) && dy > 40 && adx <= 26 {
                    world.set_id(cx + dx, wy, z_fac + 1, if dx < 0 { blt } else { bcr });
                    if (7..=9).contains(&my) {
                        world.set_id(cx + dx, wy, z_fac + 2, if dx < 0 { blg } else { brg });
                    }
                } else {
                    world.set_id(cx + dx, wy, z_fac + 1, bw);
                }
            }

            if (dy - (gh - 3)).abs() <= 1 && adx <= 28 {
                world.set_id(cx + dx, wy, z_fac + 3, if dx < 0 { blc } else { bcr });
            } else if (dy - (gh - 10)).abs() <= 1 && adx <= 22 {
                world.set_id(cx + dx, wy, z_fac + 3, if dx < 0 { blt } else { bcm });
            }
            if dy >= gh - 1 {
                world.set_id(cx + dx, wy + 1, z_fac + 2, bw);
                world.set_id(cx + dx, wy + 1, z_fac + 3, bw);
                if adx % 3 == 0 {
                    world.set_id(cx + dx, wy + 2, z_fac + 3, bdwall);
                    if adx % 6 == 0 {
                        world.set_id(cx + dx, wy + 3, z_fac + 3, brod);
                    }
                }
            }
        }
    }
    build_winged_seraph_finial(world, cx, y0 + gable_peak + 1, z_fac + 3, 0.0, 0.85);

    // 2. Recessed Arcaea Diamond-Prism Rose Window
    let rrf = rw_r as f32;
    for dx in -(rw_r + 3)..=(rw_r + 3) {
        for dy in -(rw_r + 3)..=(rw_r + 4) {
            let d = ((dx * dx + dy * dy) as f32).sqrt();
            let pointed = dy > 0 && (dx.abs() as f32 * 1.18 + dy as f32 * 0.85 <= rrf + 4.0);
            if d <= rrf + 2.5 || pointed {
                let ang = (dy as f32).atan2(dx as f32);
                let md = dx.abs() as f32 / (rrf * 0.66) + dy.abs() as f32 / (rrf * 0.82);
                if d > rrf - 1.1 && !(pointed && d <= rrf + 1.2) {
                    world.set_id(cx + dx, rw_y + dy, z_fac + 3, bw);
                    world.set_id(cx + dx, rw_y + dy, z_fac + 2, if dx < 0 { blc } else { bcr });
                } else if d <= rrf {
                    let blk = if (md - 1.0).abs() <= 0.13 || (md - 0.52).abs() <= 0.10 || (ang * 6.0).sin().abs() < 0.16 {
                        bw
                    } else if d <= 2.8 {
                        if d <= 1.6 { bgl } else { bg }
                    } else if dx < 0 {
                        if md < 0.52 { blg } else if md < 1.0 { blc } else { blt }
                    } else if md < 0.52 {
                        brg
                    } else if md < 1.0 {
                        bmg
                    } else {
                        bcp
                    };
                    world.set_id(cx + dx, rw_y + dy, z_fac + 2, blk);
                    world.set_id(cx + dx, rw_y + dy, z_fac + 1, if dx < 0 { bs } else { bp });
                    world.set_id(cx + dx, rw_y + dy, z_fac, blk);
                    for dz in -3..=-1 {
                        world.set_id(cx + dx, rw_y + dy, z_fac + dz, 0);
                    }
                }
            }
        }
    }

    // 3. Monumental Gold-Inlaid Double Cathedral Doors (walkable archway!)
    for dx in -8i32..=8 {
        for dy in 1i32..=30 {
            if dy >= (32.0 - (dx * dx) as f32 * 0.28).round() as i32 {
                continue;
            }
            if dx.abs() <= 3 && dy <= 10 {
                for dz in -4..=3 {
                    world.set_id(cx + dx, y0 + dy, z_fac + dz, 0);
                }
                continue;
            }
            let is_bar = matches!(dx.abs(), 4 | 7) || matches!(dy, 11 | 19 | 26);
            world.set_id(cx + dx, y0 + dy, z_fac, if is_bar { bg } else { bdark });
            if is_bar && dy % 3 == 0 {
                world.set_id(cx + dx, y0 + dy, z_fac + 1, bgl);
            }
        }
    }

    // 4. Sweeping 8-Ribbed Dual-Polarity Gothic Fan Canopy Porch + Arrival Stairs!
    let apex_y = y0 + 39;
    for dz_off in 1i32..=12 {
        let wz = z_fac + dz_off;
        let z_drop = ((dz_off - 2).max(0) as f32 * 0.38).round() as i32;
        for dx in -32i32..=32 {
            let adx = dx.abs();
            let ry = apex_y - z_drop - ((adx as f32).powf(1.08) * 0.58).round() as i32;
            if ry < y0 + 13 {
                continue;
            }
            for ty in 0..=2 {
                world.set_id(cx + dx, ry - ty, wz, if ty == 2 || dz_off % 3 == 0 || adx % 4 == 0 { bw } else { bq });
            }
            if dz_off == 12 {
                world.set_id(cx + dx, ry - 3, wz, if dx < 0 { blc } else { bcr });
                if adx % 2 == 0 {
                    world.set_id(cx + dx, ry + 1, wz, bdwall);
                }
                if adx % 4 == 0 {
                    world.set_id(cx + dx, ry + 2, wz, brod);
                }
            }
            if adx == 0 && dz_off % 2 == 0 {
                world.set_id(cx, ry + 1, wz, bw);
                world.set_id(cx, ry + 2, wz, bdwall);
            }
        }
    }
    for side in [-1, 1] {
        let r_foot = if side < 0 { blt } else { bcr };
        let r_mid = if side < 0 { blc } else { bcm };
        let r_gl = if side < 0 { blg } else { brg };
        for (ri, x_end) in [11, 17, 23, 29].iter().enumerate() {
            let z_end = z_fac + 12 - ri as i32;
            let p_apex = [(side * 2) as f32, (apex_y - 2) as f32, (z_fac + 10) as f32];
            let p_mid = [side as f32 * (*x_end as f32 * 0.65), y0 as f32 + 23.0 - ri as f32 * 1.6, (z_end + 1) as f32];
            let p_base = [(side * x_end) as f32, y0 as f32, z_end as f32];
            for s in 0..=36 {
                let t = s as f32 / 36.0;
                let u = 1.0 - t;
                let rx = (u * u * p_base[0] + 2.0 * u * t * p_mid[0] + t * t * p_apex[0]).round() as i32;
                let ry = (u * u * p_base[1] + 2.0 * u * t * p_mid[1] + t * t * p_apex[1]).round() as i32;
                let rz = (u * u * p_base[2] + 2.0 * u * t * p_mid[2] + t * t * p_apex[2]).round() as i32;
                let blk = if t < 0.28 { r_foot } else if t < 0.56 { r_mid } else { bw };
                for ox in -1i32..=1 {
                    for oy in 0i32..=1 {
                        if ox.abs() + oy <= 1 {
                            world.set_id(cx + rx + ox, ry + oy, rz, blk);
                        }
                    }
                }
                if s % 7 == 0 && t > 0.3 {
                    world.set_id(cx + rx, ry - 1, rz, r_gl);
                }
            }
            for ox in -1..=1 {
                for oz in -1..=1 {
                    world.set_id(cx + side * x_end + ox, y0, z_end + oz, bdior);
                    world.set_id(cx + side * x_end + ox, y0 + 1, z_end + oz, bw);
                }
            }
        }
    }

    // Grand Stepped Marble Arrival Staircase
    for st in 0..4 {
        let wy = y0 - 3 + st;
        let wz = z_fac + 16 - st * 2;
        let wh = 16 - st;
        for dx in -wh..=wh {
            fill_col(world, cx + dx, y0 - 4, wy, wz - 1, bq);
            fill_col(world, cx + dx, y0 - 4, wy - 1, wz, bq);
            world.set_id(cx + dx, wy, wz, bqst_n);
        }
        for sx in [-wh - 1, wh + 1] {
            fill_col(world, cx + sx, y0 - 4, wy + 1, wz - 1, bw);
            fill_col(world, cx + sx, y0 - 4, wy + 1, wz, bw);
            world.set_id(cx + sx, wy + 2, wz, if st < 3 { bdwall } else { bl });
        }
    }
}

/// 7. Royal Crossing Crown Rotunda + Dual-Polarity Crystal Dome + Sky Beacon + Optional Suspended Glass Sword!
pub fn build_crown_rotunda(world: &mut World, args: &Value) {
    let cx = j_i32(args, "cx", 0);
    let y0 = j_i32(args, "y", 68);
    let cz = j_i32(args, "cz", -38);
    let r_drum = j_i32(args, "radius", 26).clamp(14, 48);
    let drum_h = j_i32(args, "drum_h", 84).clamp(36, 140);
    let dome_h = j_i32(args, "dome_h", 56).clamp(24, 96);
    let has_sword = j_bool(args, "glass_sword", true);
    let south_open = j_bool(args, "south_open", true);

    let bw = world.palette.get_or_insert("white_concrete");
    let bq = world.palette.get_or_insert("smooth_quartz");
    let bcal = world.palette.get_or_insert("calcite");
    let bpil = world.palette.get_or_insert("quartz_pillar");
    let bdwall = world.palette.get_or_insert("diorite_wall");
    let brod = world.palette.get_or_insert("end_rod");
    let bg = world.palette.get_or_insert("gold_block");
    let bgl = world.palette.get_or_insert("ochre_froglight");
    let bp = world.palette.get_or_insert("pearlescent_froglight");
    let bs = world.palette.get_or_insert("sea_lantern");
    let bbeac = world.palette.get_or_insert("beacon");
    let bwg = world.palette.get_or_insert("white_stained_glass");
    let bwater = world.palette.get_or_insert("water");

    let blc = world.palette.get_or_insert("light_blue_concrete");
    let bli = world.palette.get_or_insert("packed_ice");
    let blg = world.palette.get_or_insert("light_blue_stained_glass");
    let btg = world.palette.get_or_insert("cyan_stained_glass");
    let bcp = world.palette.get_or_insert("purple_concrete");
    let bca = world.palette.get_or_insert("amethyst_block");
    let bcg = world.palette.get_or_insert("purple_stained_glass");
    let bmg = world.palette.get_or_insert("magenta_stained_glass");
    let brg = world.palette.get_or_insert("red_stained_glass");

    let rdf = r_drum as f32;
    for dy in 0..=drum_h {
        let wy = y0 + dy;
        let is_belt = dy == 0 || dy == 2 || dy == drum_h / 3 || dy == (drum_h * 2) / 3 || dy >= drum_h - 1;
        for dx in -(r_drum + 4)..=(r_drum + 4) {
            for dz in -(r_drum + 4)..=(r_drum + 4) {
                let d = ((dx * dx + dz * dz) as f32).sqrt();
                if south_open && dz > r_drum / 2 && dx.abs() <= 17 && (1..=58).contains(&dy) {
                    if d <= rdf + 2.5 {
                        world.set_id(cx + dx, wy, cz + dz, 0);
                    }
                    continue;
                }
                if d < rdf - 2.6 {
                    if dy >= 1 {
                        world.set_id(cx + dx, wy, cz + dz, 0);
                    }
                    continue;
                }
                if d > rdf + 2.6 {
                    continue;
                }
                let ang = (dz as f32).atan2(dx as f32);
                let rib16 = (ang * 8.0).cos().abs();
                let is_pier = rib16 > 0.86;

                if is_belt && d >= rdf - 2.4 && d <= rdf + 2.4 {
                    world.set_id(cx + dx, wy, cz + dz, if d > rdf - 0.5 { bw } else { bq });
                    if dy >= drum_h / 3 && d > rdf + 1.5 && is_pier {
                        world.set_id(cx + dx, wy + 1, cz + dz, bdwall);
                    }
                    continue;
                }
                if is_pier {
                    world.set_id(cx + dx, wy, cz + dz, if d > rdf || dy % 3 == 0 { bw } else { bpil });
                } else if d >= rdf - 2.4 && d <= rdf + 0.2 {
                    let in_win = (6..=25).contains(&dy) || (33..=52).contains(&dy) || (60..=(drum_h - 5)).contains(&dy);
                    if in_win && rib16 < 0.62 {
                        let is_l = dx < 0;
                        let blk = if d > rdf - 0.9 {
                            if is_l {
                                if dy % 4 < 2 { blg } else { btg }
                            } else if dy % 4 < 2 {
                                brg
                            } else {
                                bmg
                            }
                        } else if is_l {
                            if dy % 6 == 0 { bs } else { blg }
                        } else if dy % 6 == 0 {
                            bp
                        } else {
                            bcg
                        };
                        world.set_id(cx + dx, wy, cz + dz, blk);
                    } else {
                        world.set_id(cx + dx, wy, cz + dz, if d > rdf - 0.8 { bw } else { bcal });
                    }
                }
            }
        }
    }

    // Exterior Colonnade Gallery around drum base
    for i in 0..16 {
        let ang = i as f32 * TAU / 16.0;
        let px = cx + (ang.cos() * (rdf + 3.0)).round() as i32;
        let pz = cz + (ang.sin() * (rdf + 3.0)).round() as i32;
        if south_open && pz > cz + r_drum / 2 && (px - cx).abs() < 20 {
            continue;
        }
        for dy in 0..29 {
            world.set_id(px, y0 + dy, pz, if dy % 2 == 0 { bw } else { bpil });
        }
        world.set_id(px, y0 + 29, pz, bdwall);
        world.set_id(px, y0 + 30, pz, brod);
    }

    // 8-Ribbed Dual-Polarity Crystal & Snow-White Lace Crown Dome!
    let dome_y0 = y0 + drum_h;
    for dy in 0..=dome_h {
        let t = dy as f32 / dome_h as f32;
        let cur_r = (rdf + 0.6) * (1.0 - t * t).max(0.0).powf(0.56);
        let ir = cur_r.ceil() as i32 + 2;
        for dx in -ir..=ir {
            for dz in -ir..=ir {
                let d = ((dx * dx + dz * dz) as f32).sqrt();
                if d >= cur_r - 2.3 && d <= cur_r + 0.7 {
                    let ang = (dz as f32).atan2(dx as f32);
                    let is_r8 = (ang * 4.0).cos().abs() > 0.87;
                    let is_r16 = (ang * 8.0).cos().abs() > 0.92;
                    let blk = if is_r8 || dy % 10 == 0 {
                        bw
                    } else if is_r16 && d >= cur_r - 0.6 {
                        if dy % 3 == 0 { bg } else { bw }
                    } else if dx < 0 {
                        if dy % 5 == 0 && (ang * 4.0).sin().abs() < 0.28 {
                            bs
                        } else if dy % 3 != 0 {
                            blg
                        } else if d < cur_r - 0.5 {
                            blc
                        } else {
                            bli
                        }
                    } else if dy % 5 == 0 && (ang * 4.0).sin().abs() < 0.28 {
                        bp
                    } else if dy % 3 != 0 {
                        bmg
                    } else if d < cur_r - 0.5 {
                        bcp
                    } else {
                        bca
                    };
                    world.set_id(cx + dx, dome_y0 + dy, cz + dz, blk);
                    if is_r8 && d >= cur_r - 0.25 && dy % 3 == 0 && cur_r > 4.0 {
                        let ox = (dx as f32 * (cur_r + 1.1) / d.max(0.5)).round() as i32;
                        let oz = (dz as f32 * (cur_r + 1.1) / d.max(0.5)).round() as i32;
                        world.set_id(cx + ox, dome_y0 + dy, cz + oz, bw);
                        if dy % 6 == 0 {
                            world.set_id(cx + ox, dome_y0 + dy + 1, cz + oz, bdwall);
                        }
                    }
                }
            }
        }
    }

    // Open Glass Crown Lantern + Soaring Needle Spire + Unobstructed Sky Beacon!
    let lan_y = dome_y0 + dome_h - 2;
    let r_lan = (r_drum / 4).max(6);
    for dx in -(r_lan + 2)..=(r_lan + 2) {
        for dz in -(r_lan + 2)..=(r_lan + 2) {
            let d = ((dx * dx + dz * dz) as f32).sqrt();
            if d <= r_lan as f32 + 1.6 {
                world.set_id(cx + dx, lan_y, cz + dz, if d > r_lan as f32 - 1.5 { bw } else { bgl });
                if d >= r_lan as f32 + 0.3 && (dx.abs() + dz.abs()) % 2 == 0 {
                    world.set_id(cx + dx, lan_y + 1, cz + dz, bdwall);
                }
            }
        }
    }
    for i in 0..8 {
        let ang = i as f32 * TAU / 8.0;
        let px = cx + (ang.cos() * r_lan as f32).round() as i32;
        let pz = cz + (ang.sin() * r_lan as f32).round() as i32;
        for dy in 1..20 {
            world.set_id(px, lan_y + dy, pz, if dy % 2 == 0 { bw } else { bpil });
        }
        for step in 1..=5 {
            let ex = cx + (ang.cos() * (r_lan + step) as f32).round() as i32;
            let ez = cz + (ang.sin() * (r_lan + step) as f32).round() as i32;
            let ey = lan_y + 17 + ((step as f32).powf(1.35) * 0.65).round() as i32;
            world.set_id(ex, ey, ez, bw);
            if step == 5 {
                world.set_id(ex, ey + 1, ez, brod);
            }
        }
    }
    let sp_y = lan_y + 20;
    let sp_h = 38;
    for dy in 0..=sp_h {
        let t = dy as f32 / sp_h as f32;
        let cr = ((r_lan as f32 + 0.6) * (1.0 - t).max(0.0).powf(1.32)).max(0.0);
        let ir = cr.ceil() as i32 + 1;
        for dx in -ir..=ir {
            for dz in -ir..=ir {
                let d = ((dx * dx + dz * dz) as f32).sqrt();
                if cr < 1.1 {
                    if dx == 0 && dz == 0 {
                        world.set_id(cx, sp_y + dy, cz, if dy < sp_h - 4 { bwg } else { brod });
                    } else if dx.abs() + dz.abs() == 1 && dy < sp_h - 8 {
                        world.set_id(cx + dx, sp_y + dy, cz + dz, if dy % 3 == 0 { bg } else { bw });
                    }
                } else if d >= cr - 1.2 && d <= cr + 0.35 {
                    let ang = (dz as f32).atan2(dx as f32);
                    let is_r = (ang * 4.0).cos().abs() > 0.85;
                    world.set_id(cx + dx, sp_y + dy, cz + dz, if is_r { bw } else if dx < 0 { blc } else { bcp });
                }
            }
        }
    }
    for ox in -1..=1 {
        for oz in -1..=1 {
            world.set_id(cx + ox, lan_y + 1, cz + oz, bg);
        }
    }
    world.set_id(cx, lan_y + 2, cz, bbeac);
    for wy in (lan_y + 3)..=(sp_y + sp_h + 1) {
        world.set_id(cx, wy, cz, if wy < sp_y + 4 { 0 } else { bwg });
    }

    // Interior Final Verdict Octagonal Altar + Suspended 54m Translucent Glass Sword!
    if has_sword {
        for dx in -(r_drum - 4)..=(r_drum - 4) {
            for dz in -(r_drum - 4)..=(r_drum - 4) {
                let d = ((dx * dx + dz * dz) as f32).sqrt();
                if d > (r_drum - 4) as f32 + 0.5 {
                    continue;
                }
                if d <= 10.0 {
                    let sh = if d <= 5.5 { 3 } else if d <= 7.8 { 2 } else { 1 };
                    for sy in 0..=sh {
                        let blk = if sy < sh {
                            bw
                        } else if d <= 2.2 {
                            bgl
                        } else if (d - 5.2).abs() < 0.7 {
                            bg
                        } else {
                            bq
                        };
                        world.set_id(cx + dx, y0 + sy, cz + dz, blk);
                    }
                } else if d <= 16.0 {
                    let sub = if (d as i32) % 3 == 0 {
                        if dx < 0 { bs } else { bp }
                    } else if dx < 0 {
                        blc
                    } else {
                        bcp
                    };
                    world.set_id(cx + dx, y0 - 1, cz + dz, sub);
                    world.set_id(cx + dx, y0, cz + dz, bwater);
                } else {
                    world.set_id(cx + dx, y0, cz + dz, if dx.rem_euclid(4) == 0 || dz.rem_euclid(4) == 0 { bw } else { bq });
                }
            }
        }
        let sw_tip = y0 + 10;
        let sw_guard = y0 + 50;
        let sw_pom = y0 + 64;
        for wy in sw_tip..=sw_guard {
            let t = (wy - sw_tip) as f32 / (sw_guard - sw_tip) as f32;
            let bwh = (3.6 * (t * 3.8).min(1.0) * (1.0 - 0.15 * t)).max(0.6);
            let ib = bwh.ceil() as i32;
            for dx in -ib..=ib {
                for dz in -2i32..=2 {
                    if dx.abs() as f32 / bwh.max(0.5) + dz.abs() as f32 / 2.2 <= 1.05 {
                        let blk = if dx == 0 && dz == 0 {
                            if wy % 3 == 0 { bgl } else { bg }
                        } else if dx < 0 {
                            if (dx.abs() as f32) < bwh - 0.6 { blg } else { bw }
                        } else if (dx.abs() as f32) < bwh - 0.6 {
                            bmg
                        } else {
                            bw
                        };
                        world.set_id(cx + dx, wy, cz + dz, blk);
                    }
                }
            }
        }
        for dx in -10i32..=10 {
            let gy = sw_guard + (dx.abs() as f32 * 0.35).round() as i32;
            for oy in -1i32..=1 {
                for oz in -1i32..=1 {
                    if oy.abs() + oz.abs() <= 1 {
                        world.set_id(cx + dx, gy + oy, cz + oz, if oy == 0 { bg } else { bw });
                    }
                }
            }
        }
        for wy in (sw_guard + 1)..=sw_pom {
            for (ox, oz) in [(0, 0), (-1, 0), (1, 0), (0, -1), (0, 1)] {
                if wy > sw_pom - 3 || (ox == 0 && oz == 0) {
                    world.set_id(cx + ox, wy, cz + oz, if wy % 2 == 0 { bg } else { bgl });
                }
            }
        }
        for (rr, tx, tz, ry) in [(14.5f32, 0.32f32, -0.18f32, y0 + 36), (11.5, -0.28, 0.25, y0 + 46)] {
            for s in 0..96 {
                let a = s as f32 * TAU / 96.0;
                let rx = a.cos() * rr;
                let rz = a.sin() * rr;
                let dy = (rx * tx + rz * tz).round() as i32;
                let blk = if s % 4 == 0 { bg } else if rx < 0.0 { bs } else { bp };
                world.set_id(cx + rx.round() as i32, ry + dy, cz + rz.round() as i32, blk);
            }
        }
    }
}

/// 8. Choir Apse (semi-circular 7-bay Gothic apse)
pub fn build_choir_apse(world: &mut World, args: &Value) {
    let cx = j_i32(args, "cx", 0);
    let y0 = j_i32(args, "y", 68);
    let cz = j_i32(args, "cz", -64);
    let ar = j_i32(args, "radius", 14).clamp(7, 28);
    let wh = j_i32(args, "wall_h", 44).clamp(18, 80);
    let dh = j_i32(args, "dome_h", 26).clamp(10, 50);

    let bw = world.palette.get_or_insert("white_concrete");
    let bcal = world.palette.get_or_insert("calcite");
    let blg = world.palette.get_or_insert("light_blue_stained_glass");
    let blt = world.palette.get_or_insert("cyan_concrete");
    let bmg = world.palette.get_or_insert("magenta_stained_glass");
    let bct = world.palette.get_or_insert("deepslate_tiles");
    let bs = world.palette.get_or_insert("sea_lantern");
    let bp = world.palette.get_or_insert("pearlescent_froglight");

    let arf = ar as f32;
    for dy in 0..wh {
        let wy = y0 + dy;
        for dx in -(ar + 1)..=(ar + 1) {
            for dz in -(ar + 1)..=2 {
                let d = ((dx * dx + dz * dz) as f32).sqrt();
                if d >= arf - 1.8 && d <= arf + 0.5 {
                    let ang = (dz as f32).atan2(dx as f32);
                    let is_r = (ang * 6.0).cos().abs() > 0.86;
                    let blk = if is_r || dy <= 1 || dy == wh / 2 || dy >= wh - 2 {
                        bw
                    } else if dy >= 5 && dy <= wh - 7 {
                        if d > arf - 0.9 {
                            if dx < 0 { blg } else { bmg }
                        } else if dx < 0 {
                            bs
                        } else {
                            bp
                        }
                    } else {
                        bcal
                    };
                    world.set_id(cx + dx, wy, cz + dz, blk);
                } else if d < arf - 1.8 && dy >= 1 {
                    world.set_id(cx + dx, wy, cz + dz, 0);
                }
            }
        }
    }
    for dy in 0..=dh {
        let t = dy as f32 / dh as f32;
        let cr = (arf + 0.5) * (1.0 - t * t).max(0.0).sqrt();
        let ir = cr.ceil() as i32 + 1;
        for dx in -ir..=ir {
            for dz in -ir..=1 {
                let d = ((dx * dx + dz * dz) as f32).sqrt();
                if d >= cr - 1.3 && d <= cr + 0.3 {
                    let ang = (dz as f32).atan2(dx as f32);
                    let is_r = (ang * 6.0).cos().abs() > 0.86;
                    world.set_id(cx + dx, y0 + wh + dy, cz + dz, if is_r { bw } else if dx < 0 { blt } else { bct });
                }
            }
        }
    }
}

/// 9. Flanking Gothic Palace Wing (Light Glass Conservatory OR Conflict Obsidian-Lace Cloister!)
pub fn build_palace_wing(world: &mut World, args: &Value) {
    let x0 = j_i32(args, "x0", -58);
    let x1 = j_i32(args, "x1", -23);
    let y0 = j_i32(args, "y", 68);
    let zc = j_i32(args, "cz", -4);
    let hd = j_i32(args, "half_d", 14).clamp(8, 24);
    let is_light = j_str(args, "theme", "light") != "conflict";

    let bw = world.palette.get_or_insert("white_concrete");
    let bq = world.palette.get_or_insert("smooth_quartz");
    let bdwall = world.palette.get_or_insert("diorite_wall");
    let brod = world.palette.get_or_insert("end_rod");
    let bwater = world.palette.get_or_insert("water");
    let w_acc = world.palette.get_or_insert(if is_light { "light_blue_concrete" } else { "purple_concrete" });
    let w_acc2 = world.palette.get_or_insert(if is_light { "cyan_concrete" } else { "red_concrete" });
    let w_gl = world.palette.get_or_insert(if is_light { "light_blue_stained_glass" } else { "magenta_stained_glass" });
    let w_em = world.palette.get_or_insert(if is_light { "sea_lantern" } else { "pearlescent_froglight" });
    let w_dark = world.palette.get_or_insert(if is_light { "smooth_quartz" } else { "polished_blackstone" });
    let bct = world.palette.get_or_insert("deepslate_tiles");
    let bco = world.palette.get_or_insert("crying_obsidian");

    let (xa, xb) = (x0.min(x1), x0.max(x1));
    for wx in xa..=xb {
        let is_rib = wx.abs() % 8 == 0;
        let bx = wx.abs() % 8;
        for dz in -(hd + 1)..=(hd + 1) {
            let adz = dz.abs();
            let wz = zc + dz;
            let roof_y = y0 + 36 - ((adz as f32).powf(1.35) * 0.56).round() as i32;
            let in_y = roof_y - 2;

            if adz <= hd - 2 && wx > xa && wx < xb {
                fill_col(world, wx, y0 + 1, in_y - 1, wz, 0);
                if adz <= 2 {
                    world.set_id(wx, y0 - 1, wz, if wx.abs() % 4 == 0 { w_em } else { w_acc });
                    world.set_id(wx, y0, wz, bwater);
                } else {
                    world.set_id(wx, y0, wz, if adz % 4 == 0 || wx.abs() % 4 == 0 { bw } else { bq });
                }
            }
            if adz >= hd - 1 {
                for wy in y0..(y0 + 23) {
                    let dy = wy - y0;
                    let in_arch = !is_rib && (2..=6).contains(&bx) && dy >= 3 && dy <= 18 - (bx - 4).abs();
                    if adz == hd - 1 && in_arch {
                        world.set_id(wx, wy, wz, if dy % 4 != 0 { w_gl } else { w_em });
                    } else if adz == hd && is_rib {
                        world.set_id(wx, wy, wz, if dy % 2 == 0 { bw } else { w_dark });
                    } else if adz == hd + 1 && is_rib && dy % 5 == 0 {
                        world.set_id(wx, wy, wz, bdwall);
                    } else if adz <= hd && !in_arch {
                        world.set_id(wx, wy, wz, if dy <= 1 || dy >= 21 || adz == hd - 1 { bw } else { w_dark });
                    }
                }
                if adz == hd {
                    world.set_id(wx, y0 + 23, wz, if is_rib { bw } else { bdwall });
                    if is_rib {
                        world.set_id(wx, y0 + 24, wz, brod);
                    }
                }
            }
            if adz <= hd {
                for wy in (y0 + 22).max(in_y)..=roof_y {
                    if wy == roof_y {
                        let rblk = if is_rib || adz == 0 || adz == hd {
                            bw
                        } else if is_light {
                            if (wx + dz).rem_euclid(3) != 0 { w_gl } else { w_acc }
                        } else if wx.rem_euclid(4) < 2 {
                            bct
                        } else if adz % 3 == 0 {
                            bco
                        } else {
                            w_acc2
                        };
                        world.set_id(wx, wy, wz, rblk);
                    } else {
                        world.set_id(wx, wy, wz, if is_light { w_gl } else { bq });
                    }
                }
                if adz == 0 {
                    world.set_id(wx, roof_y + 1, wz, bw);
                    if wx.rem_euclid(2) == 0 {
                        world.set_id(wx, roof_y + 2, wz, bdwall);
                    }
                }
            }
        }
    }
}

/// 10. Multi-Arch Pointed Gothic Viaduct & 4-Lane Golden Arcaea Rhythm Track!
pub fn build_rhythm_viaduct(world: &mut World, args: &Value) {
    let cx = j_i32(args, "cx", 0);
    let z0 = j_i32(args, "z0", 62);
    let z1 = j_i32(args, "z1", 114);
    let y0 = j_i32(args, "y0", 66);
    let y1 = j_i32(args, "y1", 64);
    let water_y = j_i32(args, "water_y", 62);
    let hw = j_i32(args, "half_w", 9).clamp(5, 16);

    let bw = world.palette.get_or_insert("white_concrete");
    let bq = world.palette.get_or_insert("smooth_quartz");
    let bdior = world.palette.get_or_insert("polished_diorite");
    let bdwall = world.palette.get_or_insert("diorite_wall");
    let bg = world.palette.get_or_insert("gold_block");
    let bgl = world.palette.get_or_insert("ochre_froglight");
    let blh = world.palette.get_or_insert("lantern[hanging=true]");
    let brod = world.palette.get_or_insert("end_rod");
    let blc = world.palette.get_or_insert("light_blue_concrete");
    let blt = world.palette.get_or_insert("cyan_concrete");
    let bsc = world.palette.get_or_insert("sea_lantern");
    let bcp = world.palette.get_or_insert("purple_concrete");
    let bcm = world.palette.get_or_insert("magenta_concrete");
    let bsp = world.palette.get_or_insert("pearlescent_froglight");

    let (za, zb) = (z0.min(z1), z0.max(z1));
    let span = (zb - za).max(1);
    for wz in za..=zb {
        let t = (wz - za) as f32 / span as f32;
        let deck_y = (y0 as f32 + (y1 - y0) as f32 * t).round() as i32;
        let rel = (wz - za).rem_euclid(16);
        let dist_p = rel.min(16 - rel);

        for dx in -hw..=hw {
            let adx = dx.abs();
            if dist_p <= 2 {
                fill_col(world, cx + dx, water_y - 7, deck_y - 1, wz, if dist_p == 2 { bdior } else { bq });
                if adx == hw && dist_p == 0 {
                    for py in deck_y..=(deck_y + 6) {
                        let blk = if py < deck_y + 5 { bw } else if py == deck_y + 5 { bg } else { brod };
                        world.set_id(cx + dx, py, wz, blk);
                    }
                    let ox = if dx > 0 { 1 } else { -1 };
                    world.set_id(cx + dx + ox, deck_y + 5, wz, bw);
                    world.set_id(cx + dx + ox, deck_y + 4, wz, blh);
                }
            } else {
                let y_bot = (water_y + 1).max(deck_y - 4 + ((dist_p as f32 / 8.0 * PI * 0.5).sin() * 3.0).round() as i32);
                fill_col(world, cx + dx, y_bot, deck_y - 1, wz, if adx == hw { bw } else { bq });
            }

            if adx == hw {
                world.set_id(cx + dx, deck_y, wz, bw);
                if dist_p != 0 {
                    world.set_id(cx + dx, deck_y + 1, wz, bdwall);
                }
            } else if adx == 0 || adx == 4 || adx == hw - 1 {
                world.set_id(cx + dx, deck_y, wz, if wz.rem_euclid(3) != 0 { bg } else { bgl });
            } else {
                let is_note = (wz + if adx > 4 { 3 } else { 0 }).rem_euclid(9) == 0;
                let blk = if dx < 0 {
                    if is_note { bsc } else if adx == 1 || adx == 5 { blc } else { blt }
                } else if is_note {
                    bsp
                } else if adx == 1 || adx == 5 {
                    bcm
                } else {
                    bcp
                };
                world.set_id(cx + dx, deck_y, wz, blk);
            }
        }
    }
}

/// 11. Iconic Circular Arcaea Resonance Prism Mirror Plaza + Corinthian Colonnade!
pub fn build_resonance_plaza(world: &mut World, args: &Value) {
    let pcx = j_i32(args, "cx", 0);
    let py = j_i32(args, "y", 64);
    let pcz = j_i32(args, "cz", 146);
    let pr = j_i32(args, "radius", 34).clamp(14, 72);
    let water_y = j_i32(args, "water_y", 62);

    let bw = world.palette.get_or_insert("white_concrete");
    let bq = world.palette.get_or_insert("smooth_quartz");
    let bpil = world.palette.get_or_insert("quartz_pillar");
    let bdior = world.palette.get_or_insert("polished_diorite");
    let bstone = world.palette.get_or_insert("stone");
    let bdwall = world.palette.get_or_insert("diorite_wall");
    let bg = world.palette.get_or_insert("gold_block");
    let bgl = world.palette.get_or_insert("ochre_froglight");
    let bl = world.palette.get_or_insert("lantern[hanging=false]");
    let brod = world.palette.get_or_insert("end_rod");
    let blc = world.palette.get_or_insert("light_blue_concrete");
    let blt = world.palette.get_or_insert("cyan_concrete");
    let blg = world.palette.get_or_insert("light_blue_stained_glass");
    let bsc = world.palette.get_or_insert("sea_lantern");
    let bcp = world.palette.get_or_insert("purple_concrete");
    let bcm = world.palette.get_or_insert("magenta_concrete");
    let bcr = world.palette.get_or_insert("red_concrete");
    let bsp = world.palette.get_or_insert("pearlescent_froglight");

    let prf = pr as f32;
    for dz in -(pr + 2)..=(pr + 2) {
        for dx in -(pr + 2)..=(pr + 2) {
            let d = ((dx * dx + dz * dz) as f32).sqrt();
            if d > prf + 1.5 {
                continue;
            }
            let wx = pcx + dx;
            let wz = pcz + dz;
            fill_col(world, wx, water_y - 7, py - 1, wz, if d > prf - 2.0 { bdior } else { bstone });
            if d >= prf - 0.6 {
                world.set_id(wx, py, wz, bw);
                if !(dx.abs() <= 10 && dz < -(pr - 14)) {
                    if (dx.abs() + dz.abs()) % 6 == 0 {
                        world.set_id(wx, py + 1, wz, bw);
                        world.set_id(wx, py + 2, wz, bl);
                    } else {
                        world.set_id(wx, py + 1, wz, bdwall);
                    }
                }
            } else {
                let md = dx.abs() as f32 / (prf * 0.42) + dz.abs() as f32 / (prf * 0.42);
                let blk = if (md - 1.0).abs() < 0.09 || (d - prf * 0.65).abs() < 0.85 || (d - prf * 0.88).abs() < 0.75 {
                    if (dx.abs() + dz.abs()) % 3 == 0 { bg } else { bw }
                } else if md < 0.35 {
                    if md < 0.16 { bgl } else { bg }
                } else if md < 1.0 {
                    if dx < 0 {
                        if (dx + dz).rem_euclid(2) == 0 { blc } else { bsc }
                    } else if (dx + dz).rem_euclid(2) == 0 {
                        bcm
                    } else {
                        bsp
                    }
                } else if d < prf * 0.65 {
                    if dx < 0 {
                        if (d as i32) % 3 == 0 { blt } else { blg }
                    } else if (d as i32) % 3 == 0 {
                        bcp
                    } else {
                        bcr
                    }
                } else if dx.rem_euclid(4) == 0 || dz.rem_euclid(4) == 0 {
                    bw
                } else {
                    bq
                };
                world.set_id(wx, py, wz, blk);
            }
        }
    }
    for i in 0..8 {
        let a = (i as f32 + 0.5) * TAU / 8.0;
        if (a + PI * 0.5).abs() < 0.42 || (a - PI * 1.5).abs() < 0.42 {
            continue;
        }
        let col_x = pcx + (a.cos() * (prf - 3.5)).round() as i32;
        let col_z = pcz + (a.sin() * (prf - 3.5)).round() as i32;
        let is_l = col_x < pcx;
        for dy in 1i32..22 {
            for ox in -1i32..=1 {
                for oz in -1i32..=1 {
                    if ox.abs() + oz.abs() == 2 && dy > 2 && dy < 19 {
                        continue;
                    }
                    let blk = if dy <= 2 || dy >= 19 {
                        bw
                    } else if ox.abs() + oz.abs() <= 1 {
                        bpil
                    } else {
                        bdwall
                    };
                    world.set_id(col_x + ox, py + dy, col_z + oz, blk);
                }
            }
        }
        world.set_id(col_x, py + 22, col_z, bg);
        world.set_id(col_x, py + 23, col_z, if is_l { bsc } else { bsp });
        world.set_id(col_x, py + 24, col_z, brod);
        world.set_id(col_x, py + 25, col_z, brod);
    }
}

/// 12. Sweeping Luminous 3D Sinusoidal Arcaea Sky-Arc Ribbon!
pub fn build_sky_arc(world: &mut World, args: &Value) {
    let p0 = j_vec3(args, "p0", [-14.0, 72.0, 140.0]);
    let p1 = j_vec3(args, "p1", [-56.0, 152.0, 16.0]);
    let arch_h = j_f32(args, "arch_h", 34.0);
    let wave_amp = j_f32(args, "wave_amp", 16.0);
    let wave_freq = j_f32(args, "wave_freq", 1.5);
    let phase = j_f32(args, "phase", 0.2);
    let color = j_str(args, "color", "cyan").to_lowercase();
    let radius = j_f32(args, "radius", 2.1).clamp(1.0, 5.0);

    let bw = world.palette.get_or_insert("white_concrete");
    let (b_gl, b_sol, b_em) = match color.as_str() {
        "magenta" | "conflict" | "pink" => (
            world.palette.get_or_insert("magenta_stained_glass"),
            world.palette.get_or_insert("magenta_concrete"),
            world.palette.get_or_insert("pearlescent_froglight"),
        ),
        "gold" | "amber" => (
            world.palette.get_or_insert("yellow_stained_glass"),
            world.palette.get_or_insert("gold_block"),
            world.palette.get_or_insert("ochre_froglight"),
        ),
        _ => (
            world.palette.get_or_insert("light_blue_stained_glass"),
            world.palette.get_or_insert("light_blue_concrete"),
            world.palette.get_or_insert("sea_lantern"),
        ),
    };

    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let dz = p1[2] - p0[2];
    let horiz = (dx * dx + dz * dz).sqrt().max(1.0);
    let (px_n, pz_n) = (-dz / horiz, dx / horiz);
    let steps = ((horiz * horiz + dy * dy).sqrt() * 2.4).max(48.0) as i32;
    let ir = radius.ceil() as i32;

    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let sw = (t * PI).sin();
        let lat = (t * PI * wave_freq + phase).sin() * wave_amp * sw;
        let ix = (p0[0] + dx * t + px_n * lat).round() as i32;
        let iy = (p0[1] + dy * t + sw * arch_h + (t * PI * 2.0 + phase).cos() * 5.0 * sw).round() as i32;
        let iz = (p0[2] + dz * t + pz_n * lat).round() as i32;
        for ox in -ir..=ir {
            for oy in -ir..=ir {
                for oz in -ir..=ir {
                    let d = ((ox * ox + oy * oy + oz * oz) as f32).sqrt();
                    if d <= radius {
                        let blk = if d <= 0.85 {
                            if i % 5 == 0 { b_em } else { b_sol }
                        } else if oy >= ir - 1 || ox.abs() == ir {
                            if i % 2 == 0 { bw } else { b_gl }
                        } else {
                            b_gl
                        };
                        world.set_id(ix + ox, iy + oy, iz + oz, blk);
                    }
                }
            }
        }
    }
}

/// 13. Thick 3D Faceted Octahedral Floating Arcaea Memory Glass Shard!
pub fn build_glass_shard(world: &mut World, args: &Value) {
    let cx = j_i32(args, "cx", 0);
    let cy = j_i32(args, "cy", 160);
    let cz = j_i32(args, "cz", 0);
    let rx = j_f32(args, "rx", 5.0).clamp(2.0, 18.0);
    let ry = j_i32(args, "ry", 16).clamp(5, 48);
    let rz = j_f32(args, "rz", rx).clamp(2.0, 18.0);
    let theme = j_str(args, "theme", "light").to_lowercase();
    let tilt_x = j_f32(args, "tilt_x", 0.0);
    let tilt_z = j_f32(args, "tilt_z", 0.0);

    let bw = world.palette.get_or_insert("white_concrete");
    let (bout, bmid, bcore) = match theme.as_str() {
        "conflict" | "purple" => (
            world.palette.get_or_insert("purple_stained_glass"),
            world.palette.get_or_insert("amethyst_block"),
            world.palette.get_or_insert("magenta_stained_glass"),
        ),
        "crimson" | "red" => (
            world.palette.get_or_insert("red_stained_glass"),
            world.palette.get_or_insert("red_concrete"),
            world.palette.get_or_insert("ochre_froglight"),
        ),
        "gold" | "prism" => (
            world.palette.get_or_insert("yellow_stained_glass"),
            world.palette.get_or_insert("gold_block"),
            world.palette.get_or_insert("pearlescent_froglight"),
        ),
        _ => (
            world.palette.get_or_insert("light_blue_stained_glass"),
            world.palette.get_or_insert("light_blue_concrete"),
            world.palette.get_or_insert("sea_lantern"),
        ),
    };

    for dy in -ry..=ry {
        let t = 1.0 - dy.abs() as f32 / ry.max(1) as f32;
        let crx = (rx * t.max(0.0).powf(0.92)).max(0.0);
        let crz = (rz * t.max(0.0).powf(0.92)).max(0.0);
        let ox = (dy as f32 * tilt_x).round() as i32;
        let oz = (dy as f32 * tilt_z).round() as i32;
        let irx = crx.ceil() as i32;
        let irz = crz.ceil() as i32;
        for dx in -irx..=irx {
            for dz in -irz..=irz {
                let d = dx.abs() as f32 / crx.max(0.5) + dz.abs() as f32 / crz.max(0.5);
                if d <= 1.08 {
                    let blk = if d <= 0.34 && (dy.abs() as f32) <= ry as f32 * 0.56 {
                        bcore
                    } else if d >= 0.84 && (dx == 0 || dz == 0) {
                        bw
                    } else if (dx + dy + dz).rem_euclid(3) == 0 {
                        bmid
                    } else {
                        bout
                    };
                    world.set_id(cx + ox + dx, cy + dy, cz + oz + dz, blk);
                }
            }
        }
    }
}

/// 14. 8-Ribbed Gothic Glass Belvedere Dome Shrine!
pub fn build_belvedere_shrine(world: &mut World, args: &Value) {
    let cx = j_i32(args, "cx", 0);
    let sy = j_i32(args, "y", 136);
    let cz = j_i32(args, "cz", 0);
    let sr = j_i32(args, "radius", 10).clamp(5, 18);
    let is_light = j_str(args, "theme", "light") != "conflict";

    let bw = world.palette.get_or_insert("white_concrete");
    let bpil = world.palette.get_or_insert("quartz_pillar");
    let bdior = world.palette.get_or_insert("polished_diorite");
    let bdwall = world.palette.get_or_insert("diorite_wall");
    let bg = world.palette.get_or_insert("gold_block");
    let brod = world.palette.get_or_insert("end_rod");
    let b_glow = world.palette.get_or_insert(if is_light { "sea_lantern" } else { "pearlescent_froglight" });
    let b_glass = world.palette.get_or_insert(if is_light { "light_blue_stained_glass" } else { "magenta_stained_glass" });
    let b_acc = world.palette.get_or_insert(if is_light { "light_blue_concrete" } else { "purple_concrete" });

    let srf = sr as f32;
    for dx in -(sr + 2)..=(sr + 2) {
        for dz in -(sr + 2)..=(sr + 2) {
            let d = ((dx * dx + dz * dz) as f32).sqrt();
            if d <= srf + 1.4 {
                world.set_id(cx + dx, sy - 1, cz + dz, bdior);
                let fl = if d <= 2.2 { b_glow } else if (d - srf * 0.55).abs() < 0.7 { b_acc } else { bw };
                world.set_id(cx + dx, sy, cz + dz, fl);
                if d >= srf + 0.1 && (dx.abs() + dz.abs()) % 2 == 0 {
                    world.set_id(cx + dx, sy + 1, cz + dz, bdwall);
                }
            }
        }
    }
    for i in 0..8 {
        let ang = i as f32 * TAU / 8.0;
        let px = cx + (ang.cos() * (srf - 1.0)).round() as i32;
        let pz = cz + (ang.sin() * (srf - 1.0)).round() as i32;
        for dy in 1..16 {
            world.set_id(px, sy + dy, pz, if dy % 2 == 0 { bw } else { bpil });
        }
    }
    for dy in 0..=14 {
        let t = dy as f32 / 14.0;
        let cr = (srf - 0.5) * (1.0 - t * t).max(0.0).sqrt();
        let ir = cr.ceil() as i32 + 1;
        for dx in -ir..=ir {
            for dz in -ir..=ir {
                let d = ((dx * dx + dz * dz) as f32).sqrt();
                if d >= cr - 1.15 && d <= cr + 0.35 {
                    let ang = (dz as f32).atan2(dx as f32);
                    let is_r = (ang * 4.0).cos().abs() > 0.85;
                    world.set_id(cx + dx, sy + 16 + dy, cz + dz, if is_r { bw } else if dy % 4 == 0 { b_acc } else { b_glass });
                }
            }
        }
    }
    for dy in 0..12 {
        world.set_id(cx, sy + 30 + dy, cz, if dy == 0 { bg } else if dy == 3 { b_glow } else if dy < 6 { bw } else { brod });
    }
}

/// 15. Hand-Sculpted Curving Cherry Blossom Tree & Tiered Alpine Pine!
pub fn plant_curved_cherry(world: &mut World, x: i32, y_ground: i32, z: i32, seed: u32, scale: f32) {
    let blog = world.palette.get_or_insert("cherry_log");
    let bleaf = world.palette.get_or_insert("cherry_leaves");
    let bpane = world.palette.get_or_insert("pink_stained_glass_pane");
    let bpg = world.palette.get_or_insert("pink_stained_glass");

    let r0 = hash2(x, z, seed);
    let r1 = hash2(x + 17, z - 11, seed + 3);
    let h = ((8.0 + r0 * 4.0) * scale).round().max(7.0) as i32;
    let lean_ang = r1 * TAU;
    let lean_amp = (1.6 + hash2(x - 9, z + 5, seed + 7) * 1.6) * scale;

    for ox in -1i32..=1 {
        for oz in -1i32..=1 {
            if ox.abs() + oz.abs() <= 1 {
                world.set_id(x + ox, y_ground, z + oz, blog);
                world.set_id(x + ox, y_ground - 1, z + oz, blog);
            }
        }
    }
    let tx = x as f32 + lean_ang.cos() * lean_amp;
    let tz = z as f32 + lean_ang.sin() * lean_amp;
    line3d(world, [x as f32, y_ground as f32, z as f32], [tx, (y_ground + h) as f32, tz], blog, 0.55);

    let n_br = if r0 > 0.5 { 4 } else { 3 };
    for i in 0..n_br {
        let bi = i as u32;
        let ba = lean_ang + (i as f32 * TAU / n_br as f32) + (hash2(x + i * 7, z, seed + bi) - 0.5) * 0.7;
        let blen = (3.8 + hash2(x, z + i * 13, seed + 19 + bi) * 2.2) * scale;
        let frac = 0.64 + hash2(x + i, z - i, seed + 31) * 0.24;
        let by0 = y_ground as f32 + h as f32 * frac;
        let bx0 = x as f32 + lean_ang.cos() * lean_amp * frac;
        let bz0 = z as f32 + lean_ang.sin() * lean_amp * frac;
        let bx1 = bx0 + ba.cos() * blen;
        let by1 = by0 + (2.0 + hash2(x - i * 3, z + i * 5, seed + 41) * 2.0) * scale;
        let bz1 = bz0 + ba.sin() * blen;
        line3d(world, [bx0, by0, bz0], [bx1, by1, bz1], blog, 0.0);

        let crx = (2.8 + hash2(x + i * 11, z, seed + 53) * 1.3) * scale;
        let cry = (1.8 + hash2(x, z - i * 11, seed + 61) * 0.8) * scale;
        let irx = crx.ceil() as i32;
        let iry = cry.ceil() as i32;
        let (ix1, iy1, iz1) = (bx1.round() as i32, by1.round() as i32, bz1.round() as i32);
        for dy in -iry..=iry {
            for dx in -irx..=irx {
                for dz in -irx..=irx {
                    let nd = (dx as f32 / crx).powi(2) + (dy as f32 / cry).powi(2) + (dz as f32 / crx).powi(2);
                    let jitter = (hash2(ix1 + dx, iz1 + dz + dy * 7, seed + 71) - 0.5) * 0.28;
                    if nd <= 1.0 + jitter {
                        let blk = if nd > 0.72 && hash2(ix1 + dx * 3, iz1 + dz * 5, seed + 83) < 0.11 {
                            bpg
                        } else {
                            bleaf
                        };
                        world.set_id(ix1 + dx, iy1 + dy, iz1 + dz, blk);
                    }
                }
            }
        }
        // Hanging blossom strands anchored to leaves above
        for k in 0..3 {
            let ox = ((hash2(ix1 + k, iz1, seed + 97) * 2.0 - 1.0) * (irx - 1).max(1) as f32).round() as i32;
            let oz = ((hash2(ix1, iz1 + k, seed + 101) * 2.0 - 1.0) * (irx - 1).max(1) as f32).round() as i32;
            if (ox as f32 / crx).powi(2) + (oz as f32 / crx).powi(2) < 0.72 {
                world.set_id(ix1 + ox, iy1 - iry, iz1 + oz, bleaf);
                world.set_id(ix1 + ox, iy1 - iry - 1, iz1 + oz, bpane);
            }
        }
    }
}

#[allow(dead_code)]
pub fn plant_alpine_pine(world: &mut World, x: i32, y_ground: i32, z: i32, seed: u32, scale: f32) {
    let blog = world.palette.get_or_insert("spruce_log");
    let bleaf = world.palette.get_or_insert("spruce_leaves");
    let h = ((13.0 + hash2(x, z, seed) * 6.0) * scale).round().max(11.0) as i32;
    fill_col(world, x, y_ground - 2, y_ground + h - 1, z, blog);
    let y_start = y_ground + 3;
    for wy in y_start..=(y_ground + h + 2) {
        let t = (wy - y_start) as f32 / (h - 1).max(1) as f32;
        let tw = if (wy - y_start) % 3 == 0 { 1.0 } else { 0.72 };
        let rad = ((1.0 - t).max(0.0) * 4.4 * scale * tw).max(0.0);
        let ir = rad.ceil() as i32;
        for dx in -ir..=ir {
            for dz in -ir..=ir {
                if dx == 0 && dz == 0 && wy < y_ground + h {
                    continue;
                }
                if ((dx * dx + dz * dz) as f32).sqrt() <= rad + 0.15 {
                    world.set_id(x + dx, wy, z + dz, bleaf);
                }
            }
        }
    }
    world.set_id(x, y_ground + h + 2, z, bleaf);
    world.set_id(x, y_ground + h + 3, z, bleaf);
}

/// 16. Waterfront Gondola, Courtyard Planter & Lotus Water-Lanterns!
pub fn build_gondola(world: &mut World, args: &Value) {
    let gx = j_i32(args, "cx", 0);
    let gz = j_i32(args, "cz", 0);
    let wy = j_i32(args, "y", 62);
    let along_x = j_bool(args, "along_x", true);
    let is_light = j_str(args, "theme", "light") != "conflict";

    let bdark = world.palette.get_or_insert("dark_oak_planks");
    let bpale = world.palette.get_or_insert("pale_oak_planks");
    let bw = world.palette.get_or_insert("white_concrete");
    let bl = world.palette.get_or_insert("lantern[hanging=false]");
    let btrim = world.palette.get_or_insert(if is_light { "light_blue_concrete" } else { "magenta_concrete" });

    for s in -5i32..=5 {
        let hw: i32 = if s.abs() <= 3 { 1 } else { 0 };
        for wo in -hw..=hw {
            let wx = gx + if along_x { s } else { wo };
            let wz = gz + if along_x { wo } else { s };
            world.set_id(wx, wy, wz, bdark);
            if wo.abs() == hw || s.abs() >= 4 {
                world.set_id(wx, wy + 1, wz, if s.abs() < 4 { bpale } else { btrim });
            }
        }
        if s.abs() == 5 {
            let wx = gx + if along_x { s } else { 0 };
            let wz = gz + if along_x { 0 } else { s };
            world.set_id(wx, wy + 2, wz, bw);
            world.set_id(wx, wy + 3, wz, bl);
        }
    }
}

pub fn build_courtyard_planter(world: &mut World, args: &Value) {
    let gx = j_i32(args, "cx", 0);
    let y0 = j_i32(args, "y", 68);
    let gz = j_i32(args, "cz", 0);
    let r = j_i32(args, "radius", 4).clamp(3, 8);
    let scale = j_f32(args, "scale", 0.82);

    let bw = world.palette.get_or_insert("white_concrete");
    let bgrass = world.palette.get_or_insert("grass_block");
    let bdwall = world.palette.get_or_insert("diorite_wall");

    for ox in -r..=r {
        for oz in -r..=r {
            let d = ((ox * ox + oz * oz) as f32).sqrt();
            if d <= r as f32 + 0.1 {
                world.set_id(gx + ox, y0 + 1, gz + oz, if d > r as f32 - 1.0 { bw } else { bgrass });
                if d > r as f32 - 1.0 && (ox.abs() + oz.abs()) % 3 == 0 {
                    world.set_id(gx + ox, y0 + 2, gz + oz, bdwall);
                }
            }
        }
    }
    plant_curved_cherry(world, gx, y0 + 1, gz, (gx.wrapping_mul(31) ^ gz) as u32, scale);
}

pub fn build_lotus_ring(world: &mut World, args: &Value) {
    let cx = j_i32(args, "cx", 0);
    let cz = j_i32(args, "cz", -8);
    let wy = j_i32(args, "water_y", 62);
    let r_min = j_f32(args, "r_min", 92.0);
    let count = j_i32(args, "count", 36).clamp(4, 120);

    let bmoss = world.palette.get_or_insert("moss_block");
    let bgl = world.palette.get_or_insert("ochre_froglight");
    let bsc = world.palette.get_or_insert("sea_lantern");
    let bsp = world.palette.get_or_insert("pearlescent_froglight");
    let bwater = world.palette.get_or_insert("water");

    for i in 0..count {
        let a = i as f32 * TAU / count as f32;
        let rad = r_min + (i % 3) as f32 * 14.0;
        let lx = cx + (a.cos() * rad).round() as i32;
        let lz = cz + (a.sin() * rad).round() as i32;
        if lx.abs() < 16 && lz > 56 {
            continue;
        }
        if world.get_id(lx, wy, lz) == bwater && world.get_id(lx, wy + 1, lz) == 0 {
            for (ox, oz) in [(0, 0), (-1, 0), (1, 0), (0, -1), (0, 1)] {
                world.set_id(lx + ox, wy, lz + oz, bmoss);
            }
            let lum = if lx < cx { bsc } else if i % 2 == 0 { bsp } else { bgl };
            world.set_id(lx, wy + 1, lz, lum);
        }
    }
}

#[cfg(test)]
mod ops_gothic_tests {
    use super::*;
    use serde_json::json;

    fn test_world() -> World {
        let assets = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        World::new(&assets)
    }

    #[test]
    fn test_ops_gothic_core_generators_place_geometry() {
        let mut w = test_world();
        build_gondola(&mut w, &json!({"cx": 0, "y": 64, "cz": 0, "dir": "x"}));
        let gondola_blocks = w.info().non_air_blocks;
        assert!(gondola_blocks > 10, "gondola should place hull & canopy blocks");

        build_courtyard_planter(&mut w, &json!({"cx": 24, "y": 64, "cz": 0, "radius": 4, "scale": 0.8}));
        let after_planter = w.info().non_air_blocks;
        assert!(after_planter > gondola_blocks, "courtyard planter should place rim & cherry tree");

        build_lace_spire(&mut w, &json!({"cx": -24, "y_base": 64, "cz": 0, "base_r": 4, "height": 20}));
        assert!(w.info().non_air_blocks > after_planter + 50, "lace spire should construct tapered tower geometry");
    }

    #[test]
    fn test_ops_gothic_lotus_ring_requires_water_surface() {
        let mut w = test_world();
        let bw = w.palette.get_or_insert("water");
        for x in -15..=15 {
            for z in -15..=15 {
                w.set_id(x, 62, z, bw);
            }
        }
        let before = w.info().non_air_blocks;
        build_lotus_ring(&mut w, &json!({"cx": 0, "cz": 0, "water_y": 62, "r_min": 6.0, "count": 8}));
        assert!(w.info().non_air_blocks > before, "lotus ring should place glowing lotus pads on water");
    }
}
