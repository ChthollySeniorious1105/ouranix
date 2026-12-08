use crate::world::World;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::f32::consts::PI;

#[inline]
fn hash2(x: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x.wrapping_mul(374761393))
        .wrapping_add(z.wrapping_mul(668265263))
        .wrapping_add((seed as i32).wrapping_mul(1274126177)) as u32;
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    ((h ^ (h >> 16)) & 0xFFFF) as f32 / 65535.0
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0).max(1e-5)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn value_noise2(x: f32, z: f32, scale: f32, seed: u32) -> f32 {
    let sx = x / scale;
    let sz = z / scale;
    let ix = sx.floor() as i32;
    let iz = sz.floor() as i32;
    let fx = sx - ix as f32;
    let fz = sz - iz as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uz = fz * fz * (3.0 - 2.0 * fz);
    let v00 = hash2(ix, iz, seed);
    let v10 = hash2(ix + 1, iz, seed);
    let v01 = hash2(ix, iz + 1, seed);
    let v11 = hash2(ix + 1, iz + 1, seed);
    let a = v00 + (v10 - v00) * ux;
    let b = v01 + (v11 - v01) * ux;
    a + (b - a) * uz
}

fn fbm2(x: f32, z: f32, seed: u32) -> f32 {
    0.55 * value_noise2(x, z, 140.0, seed)
        + 0.28 * value_noise2(x, z, 64.0, seed + 17)
        + 0.12 * value_noise2(x, z, 28.0, seed + 31)
        + 0.05 * value_noise2(x, z, 12.0, seed + 53)
}

fn ridged2(x: f32, z: f32, seed: u32) -> f32 {
    let n1 = 1.0 - (2.0 * value_noise2(x, z, 130.0, seed) - 1.0).abs();
    let n2 = 1.0 - (2.0 * value_noise2(x, z, 55.0, seed + 19) - 1.0).abs();
    let n3 = 1.0 - (2.0 * value_noise2(x, z, 24.0, seed + 37) - 1.0).abs();
    (0.55 * n1 * n1 + 0.30 * n2 * n2 + 0.15 * n3 * n3).clamp(0.0, 1.0)
}

fn j_i32(v: &Value, k: &str, def: i32) -> i32 {
    v.get(k)
        .and_then(|x| x.as_i64())
        .map(|x| x as i32)
        .unwrap_or(def)
}
fn j_f32(v: &Value, k: &str, def: f32) -> f32 {
    v.get(k)
        .and_then(|x| x.as_f64())
        .map(|x| x as f32)
        .unwrap_or(def)
}
fn j_bool(v: &Value, k: &str, def: bool) -> bool {
    v.get(k).and_then(|x| x.as_bool()).unwrap_or(def)
}
fn j_str<'a>(v: &'a Value, k: &str, def: &'a str) -> &'a str {
    v.get(k).and_then(|x| x.as_str()).unwrap_or(def)
}

/// Resolve `y` field: supports integer OR `"auto_ground"` -> automatically snaps to terrain surface!
fn resolve_y(world: &World, v: &Value, key: &str, cx: i32, cz: i32, def: i32) -> i32 {
    if let Some(yv) = v.get(key) {
        if let Some(n) = yv.as_i64() {
            return n as i32;
        }
        if let Some(s) = yv.as_str() {
            let sl = s.trim().to_lowercase();
            if sl == "auto_ground" || sl == "auto" || sl == "ground" || sl == "surface" {
                return world.surface_y(cx, cz, None);
            }
        }
    }
    def
}

/// Physical particle hydraulic droplet erosion: runs on Hardware GPU (WGSL atomic heightmap) when detected,
/// falling back cleanly to CPU droplet simulation when `--no-gpu` is active.
/// Returns `(eroded_heights_f32, wear_delta_f32, used_gpu)`.
pub fn erode_heightmap_gpu_or_cpu(
    heights_in: &[f32],
    w_span: usize,
    d_span: usize,
    droplets: u32,
    strength: f32,
    seed: u32,
) -> (Vec<f32>, Vec<f32>, bool) {
    if let Some((eh, ew)) =
        crate::gpu::gpu_erode_heightmap(heights_in, w_span, d_span, droplets, strength, seed)
    {
        return (eh, ew, true);
    }
    let mut hm = heights_in.to_vec();
    let mut wear = vec![0.0f32; hm.len()];
    if w_span < 8 || d_span < 8 {
        return (hm, wear, false);
    }
    let str_c = strength.clamp(0.15, 3.0);
    let inertia = 0.10f32;
    let cap_mul = 5.5f32 * str_c;
    let erode_sp = 0.34f32 * str_c;
    let dep_sp = 0.28f32;
    let evap = 0.025f32;
    let grav = 4.0f32;
    let min_slope = 0.02f32;

    let rng_u32 = |mut x: u32| -> u32 {
        x = (x ^ (x >> 16)).wrapping_mul(0x045d_9f3b);
        x = (x ^ (x >> 16)).wrapping_mul(0x045d_9f3b);
        x ^ (x >> 16)
    };

    for i in 0..droplets {
        let s0 = rng_u32(
            i.wrapping_mul(1664525)
                .wrapping_add(seed.wrapping_mul(1013904223))
                .wrapping_add(374761393),
        );
        let s1 = rng_u32(s0 ^ 0x9e37_79b9);
        let mut px = 2.0 + ((s0 & 0xFFFF) as f32 / 65536.0) * (w_span - 5) as f32;
        let mut pz = 2.0 + ((s1 & 0xFFFF) as f32 / 65536.0) * (d_span - 5) as f32;
        let (mut dx, mut dz) = (0.0f32, 0.0f32);
        let (mut speed, mut water, mut sed) = (1.0f32, 1.0f32, 0.0f32);

        for step in 0..52u32 {
            let ix = px as usize;
            let iz = pz as usize;
            if ix < 1 || iz < 1 || ix >= w_span - 2 || iz >= d_span - 2 {
                break;
            }
            let fx = px - ix as f32;
            let fz = pz - iz as f32;
            let h00 = hm[iz * w_span + ix];
            let h10 = hm[iz * w_span + ix + 1];
            let h01 = hm[(iz + 1) * w_span + ix];
            let h11 = hm[(iz + 1) * w_span + ix + 1];
            let gx = (h10 - h00) * (1.0 - fz) + (h11 - h01) * fz;
            let gz = (h01 - h00) * (1.0 - fx) + (h11 - h10) * fx;
            let old_h =
                (h00 * (1.0 - fx) + h10 * fx) * (1.0 - fz) + (h01 * (1.0 - fx) + h11 * fx) * fz;

            dx = dx * inertia - gx * (1.0 - inertia);
            dz = dz * inertia - gz * (1.0 - inertia);
            let dlen = (dx * dx + dz * dz).sqrt();
            if dlen < 1e-5 {
                let ang =
                    (rng_u32(s0.wrapping_add(step.wrapping_mul(97))) & 1023) as f32 * 0.0061359;
                dx = ang.cos();
                dz = ang.sin();
            } else {
                dx /= dlen;
                dz /= dlen;
            }

            let nx = px + dx;
            let nz = pz + dz;
            if nx < 2.0 || nz < 2.0 || nx >= (w_span - 3) as f32 || nz >= (d_span - 3) as f32 {
                break;
            }
            let nix = nx as usize;
            let niz = nz as usize;
            let nfx = nx - nix as f32;
            let nfz = nz - niz as f32;
            let new_h = (hm[niz * w_span + nix] * (1.0 - nfx) + hm[niz * w_span + nix + 1] * nfx)
                * (1.0 - nfz)
                + (hm[(niz + 1) * w_span + nix] * (1.0 - nfx)
                    + hm[(niz + 1) * w_span + nix + 1] * nfx)
                    * nfz;
            let dh = new_h - old_h;
            let dh_c = dh.clamp(-2.0, 2.0);
            let max_step = (0.24 * str_c).clamp(0.08, 0.40);

            let cap = (-dh_c * speed * water * cap_mul)
                .max(min_slope)
                .clamp(0.0, 3.0);
            if sed > cap || dh_c > 0.0 {
                let dep = (if dh_c > 0.0 {
                    dh_c.min(sed)
                } else {
                    (sed - cap) * dep_sp
                })
                .clamp(0.0, max_step);
                sed = (sed - dep).clamp(0.0, 3.0);
                let weights = [
                    (iz * w_span + ix, (1.0 - fx) * (1.0 - fz)),
                    (iz * w_span + ix + 1, fx * (1.0 - fz)),
                    ((iz + 1) * w_span + ix, (1.0 - fx) * fz),
                    ((iz + 1) * w_span + ix + 1, fx * fz),
                ];
                for (idx, wt) in weights {
                    hm[idx] += dep * wt;
                    wear[idx] += dep * wt;
                }
            } else {
                let ero = ((cap - sed) * erode_sp)
                    .min(-dh_c * 0.5)
                    .clamp(0.0, max_step);
                sed = (sed + ero).clamp(0.0, 3.0);
                let brush = [
                    (iz * w_span + ix, 0.40f32),
                    (iz * w_span + ix + 1, 0.15),
                    (iz * w_span + ix - 1, 0.15),
                    ((iz + 1) * w_span + ix, 0.15),
                    ((iz - 1) * w_span + ix, 0.15),
                ];
                for (idx, wt) in brush {
                    hm[idx] -= ero * wt;
                    wear[idx] -= ero * wt;
                }
            }
            speed = (speed * speed - dh_c * grav).clamp(0.05, 9.0).sqrt();
            water *= 1.0 - evap;
            if water < 0.02 {
                break;
            }
            px = nx;
            pz = nz;
        }
    }
    let max_cut = 16.0 * str_c;
    let max_fill = 6.0 * str_c;
    for i in 0..hm.len() {
        let net = (hm[i] - heights_in[i]).clamp(-max_cut, max_fill);
        hm[i] = heights_in[i] + net;
        wear[i] = net;
    }
    (hm, wear, false)
}

/// Sculpt terrain across ANY arbitrary X/Z bounds (supports 64x64 up to 2048x2048+!)
pub fn op_sculpt_terrain(world: &mut World, args: &Value) -> HashSet<(i32, i32)> {
    let cx = j_i32(args, "cx", 0);
    let cz = j_i32(args, "cz", 0);
    let rx = j_i32(args, "rx", 128).clamp(8, 2048);
    let rz = j_i32(args, "rz", rx).clamp(8, 2048);
    let profile = j_str(args, "profile", "alpine_peaks").to_lowercase();
    let base_y = j_i32(args, "base_y", 64);
    let water_y = j_i32(args, "water_y", base_y);
    let default_peak = match profile.as_str() {
        "hill" | "mound" => 10,
        "flat" | "flatten_plaza" => 4,
        _ => 120,
    };
    let peak_h = j_i32(args, "peak_height", default_peak).clamp(4, 1400);
    let seed = j_i32(args, "seed", 2026) as u32;
    let plaza_r = j_f32(args, "center_plaza_r", 0.0);
    let is_hill_like = matches!(profile.as_str(), "hill" | "mound");
    let plaza_y = if is_hill_like && plaza_r > 0.0 {
        j_i32(args, "center_plaza_y", base_y)
    } else {
        j_i32(args, "center_plaza_y", base_y + 4)
    };
    // Prevent `hill`/`mound` with a central plaza at `base_y` from erupting into a taller volcano rim
    // that buries the plaza in a crater: let the plaza sit proudly on top of the hill crest!
    let (eff_base_y, eff_peak_h) = if is_hill_like && plaza_r > 0.0 {
        if plaza_y <= base_y + 2 {
            ((plaza_y - peak_h).max(world.min_y_limit + 6), peak_h)
        } else {
            (base_y, (plaza_y - base_y).max(peak_h))
        }
    } else {
        (base_y, peak_h)
    };
    let snow_y = j_i32(args, "snow_y", eff_base_y + (eff_peak_h * 65 / 100));

    let id_top = world
        .palette
        .get_or_insert(j_str(args, "top", "grass_block"));
    let id_sub = world.palette.get_or_insert(j_str(args, "sub", "dirt"));
    let id_rock = world.palette.get_or_insert(j_str(args, "rock", "stone"));
    let id_cliff = world
        .palette
        .get_or_insert(j_str(args, "cliff", "andesite"));
    let id_snow = world
        .palette
        .get_or_insert(j_str(args, "snow", "snow_block"));
    let id_sand = world.palette.get_or_insert(j_str(args, "sand", "sand"));
    let id_gravel = world.palette.get_or_insert(j_str(args, "scree", "gravel"));
    let id_cobble = world.palette.get_or_insert("cobblestone");
    let id_tuff = world.palette.get_or_insert("tuff");
    let id_water = world.palette.get_or_insert("water");

    let bio_meadow = world.get_or_insert_biome("minecraft:meadow");
    let bio_snow = world.get_or_insert_biome("minecraft:snowy_peaks");
    let bio_jagged = world.get_or_insert_biome("minecraft:jagged_peaks");
    let bio_ocean = world.get_or_insert_biome("minecraft:ocean");
    let bio_river = world.get_or_insert_biome("minecraft:river");
    let bio_badlands = world.get_or_insert_biome("minecraft:badlands");

    let w_span = (rx * 2 + 1) as usize;
    let d_span = (rz * 2 + 1) as usize;
    let x0 = cx - rx;
    let z0 = cz - rz;

    // Precompute heightmap cleanly (automatically offloaded to Hardware GPU compute shader when available!)
    let hm: Vec<i32> = if let Some(gpu_hm) = crate::gpu::gpu_compute_terrain_heightmap(
        &profile,
        &crate::gpu::TerrainHeightmapSpec {
            origin: [x0, z0],
            center: [cx, cz],
            radii: [rx, rz],
            span: [w_span, d_span],
            base_y: eff_base_y,
            water_y,
            peak_h: eff_peak_h,
            plaza_r,
            plaza_y,
            y_clamp: [world.min_y_limit + 2, world.max_y_limit - 8],
            seed,
        },
    ) {
        gpu_hm
    } else {
        let mut hm_cpu = vec![eff_base_y; w_span * d_span];
        for dz in 0..d_span {
            let wz = z0 + dz as i32;
            let nz = (wz - cz) as f32 / (rz as f32);
            for dx in 0..w_span {
                let wx = x0 + dx as i32;
                let nx = (wx - cx) as f32 / (rx as f32);
                let rad = (nx * nx + nz * nz).sqrt();
                let rad_j = (rad
                    + (value_noise2(wx as f32, wz as f32, 80.0, seed + 13) - 0.5) * 0.16)
                    .clamp(0.0, 1.6);
                let taper = 1.0 - smoothstep(0.68, 0.97, rad_j);

                let f = fbm2(wx as f32, wz as f32, seed);
                let r = ridged2(wx as f32, wz as f32, seed + 7);
                let mut h_f = match profile.as_str() {
                    "archipelago" => {
                        let core = (-(rad_j / 0.30).powi(2)).exp();
                        let ring = (-((rad_j - 0.56) / 0.14).powi(2)).exp() * 0.42;
                        let raw = (water_y as f32 - 8.0)
                            + taper
                                * (10.0 * f
                                    + core * peak_h as f32 * (0.45 + 0.55 * r)
                                    + ring * peak_h as f32 * 0.4 * f);
                        raw * taper + (water_y as f32 - 3.0) * (1.0 - taper)
                    }
                    "floating_realm" => {
                        let basin = smoothstep(0.20, 0.55, rad_j);
                        let rim =
                            (-((rad_j - 0.64) / 0.16).powi(2)).exp() * peak_h as f32 * 0.55 * r;
                        let raw = (base_y as f32 - 5.0) + taper * (12.0 * f + basin * 10.0 + rim);
                        raw * taper + base_y as f32 * (1.0 - taper)
                    }
                    "canyon_mesa" => {
                        let river_x = cx as f32 + ((wz as f32) * 0.015).sin() * (rx as f32 * 0.22);
                        let gorge = smoothstep(14.0, 62.0, (wx as f32 - river_x).abs());
                        let raw = (0.35 + 0.65 * f) * peak_h as f32 * gorge * taper;
                        let stepped =
                            (raw / 14.0).floor() * 14.0 + ((raw % 14.0) * 1.4).min(14.0) * 0.25;
                        (base_y as f32 - 6.0) + stepped + (1.0 - gorge) * 2.0
                    }
                    "hill" | "mound" => {
                        let dome = ((1.0 - rad_j).max(0.0)).powf(1.25);
                        eff_base_y as f32 + dome * eff_peak_h as f32 * (0.85 + 0.25 * f)
                    }
                    "flat" | "flatten_plaza" => base_y as f32,
                    _ => {
                        let valley = smoothstep(0.14, 0.44, rad_j);
                        let center = (-(rad_j / 0.22).powi(2)).exp() * 14.0;
                        base_y as f32
                            + taper * ((f - 0.42) * 12.0 + center)
                            + valley * taper * peak_h as f32 * (0.32 * f + 0.68 * r.powf(1.3))
                    }
                };

                if plaza_r > 0.0 {
                    let d_p = (((wx - cx) * (wx - cx) + (wz - cz) * (wz - cz)) as f32).sqrt();
                    let bl = 1.0 - smoothstep(plaza_r * 0.72, plaza_r * 1.18, d_p);
                    h_f = h_f * (1.0 - bl) + plaza_y as f32 * bl;
                }
                hm_cpu[dz * w_span + dx] =
                    (h_f.round() as i32).clamp(world.min_y_limit + 2, world.max_y_limit - 8);
            }
        }
        hm_cpu
    };

    // Optional physical GPU/CPU Hydraulic Erosion pass (automatic for `eroded_mountains`, or via `erosion_droplets`!)
    let default_drops: u32 = if profile == "eroded_mountains" || profile == "eroded" {
        ((w_span * d_span) as u32).clamp(24_000, 260_000)
    } else {
        0
    };
    let erosion_droplets = args
        .get("erosion_droplets")
        .or_else(|| args.get("erosion"))
        .and_then(|v| v.as_u64())
        .map(|v| (v as u32).min(500_000))
        .unwrap_or(default_drops);
    let erosion_strength = j_f32(args, "erosion_strength", 1.0).clamp(0.15, 3.0);

    let (hm, wear_opt): (Vec<i32>, Option<Vec<f32>>) =
        if erosion_droplets >= 100 && w_span >= 8 && d_span >= 8 {
            let hf: Vec<f32> = hm.iter().map(|&v| v as f32).collect();
            let (eh, ew, _) = erode_heightmap_gpu_or_cpu(
                &hf,
                w_span,
                d_span,
                erosion_droplets,
                erosion_strength,
                seed.wrapping_add(409),
            );
            let lo = world.min_y_limit + 2;
            let hi = world.max_y_limit - 8;
            let hi_i: Vec<i32> = eh
                .into_iter()
                .map(|v| (v.round() as i32).clamp(lo, hi))
                .collect();
            (hi_i, Some(ew))
        } else {
            (hm, None)
        };

    let tx_lbl = args
        .get("label")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("sculpt_terrain({})", profile));
    world.begin_tx(&tx_lbl, w_span * d_span > 10_000);
    let fill_depth = j_i32(args, "depth", 16).clamp(1, 64);
    let fill_floor = (base_y - fill_depth).max(world.min_y_limit + 1);
    for dz in 0..d_span {
        let wz = z0 + dz as i32;
        for dx in 0..w_span {
            let wx = x0 + dx as i32;
            let idx = dz * w_span + dx;
            let h = hm[idx];
            let hx = hm[dz * w_span + dx.saturating_sub(1)];
            let hz = hm[dz.saturating_sub(1) * w_span + dx];
            let slope = (h - hx).abs().max((h - hz).abs());
            let wear_v = wear_opt.as_ref().map(|w| w[idx]).unwrap_or(0.0);

            for y in fill_floor..=h {
                let bid = if y == h {
                    if h >= snow_y && slope <= 3 && wear_v > -0.75 {
                        id_snow
                    } else if (profile == "archipelago" && h <= water_y + 2) || h < water_y {
                        id_sand
                    } else if wear_v < -0.65 {
                        // Carved hydraulic gully exposed rock strata!
                        if (h + (wx ^ wz)).rem_euclid(5) == 0 {
                            id_tuff
                        } else if slope >= 2 {
                            id_cliff
                        } else {
                            id_rock
                        }
                    } else if wear_v > 0.40 && slope <= 2 {
                        // Deposited alluvial fan / scree talus!
                        if (wx + wz).rem_euclid(3) == 0 {
                            id_cobble
                        } else {
                            id_gravel
                        }
                    } else if slope >= 2 {
                        id_cliff
                    } else {
                        id_top
                    }
                } else if y >= h - 3 && slope <= 2 && h > water_y && wear_v > -0.55 {
                    id_sub
                } else {
                    id_rock
                };
                world.set_id(wx, y, wz, bid);
            }
            if h < water_y {
                for y in (h + 1)..=water_y {
                    world.set_id(wx, y, wz, id_water);
                }
            }
            if (dx & 3) == 0 && (dz & 3) == 0 {
                let b_auto = if h < water_y {
                    if profile == "archipelago" {
                        bio_ocean
                    } else {
                        bio_river
                    }
                } else if profile == "canyon_mesa" {
                    bio_badlands
                } else if h >= snow_y {
                    if slope >= 3 { bio_jagged } else { bio_snow }
                } else {
                    bio_meadow
                };
                world.set_biome(wx, wz, b_auto);
            }
        }
    }
    world.commit_tx()
}

/// Multi-lobed organic fractured floating sky island terrain with optional waterfall cascade.
pub fn op_sky_island(world: &mut World, args: &Value) -> HashSet<(i32, i32)> {
    let cx = j_i32(args, "cx", 0);
    let cz = j_i32(args, "cz", 0);
    let top_y = j_i32(args, "top_y", 134);
    let rx = j_f32(args, "rx", 26.0).clamp(8.0, 120.0);
    let rz = j_f32(args, "rz", rx * 0.85).clamp(8.0, 120.0);
    let depth = j_i32(args, "depth", 42).clamp(12, 160);
    let water_y = j_i32(args, "water_y", 62);
    let seed = j_i32(args, "seed", 701) as u32;
    let has_crystals = args
        .get("crystals")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let wf_dir = args
        .get("waterfall_dir")
        .and_then(|v| v.as_array())
        .and_then(|a| {
            if a.len() == 2 {
                Some((
                    a[0].as_i64().unwrap_or(0) as i32,
                    a[1].as_i64().unwrap_or(0) as i32,
                ))
            } else {
                None
            }
        });

    let bstone = world.palette.get_or_insert(j_str(args, "rock", "stone"));
    let band = world
        .palette
        .get_or_insert(j_str(args, "cliff", "andesite"));
    let bds = world
        .palette
        .get_or_insert(j_str(args, "deep", "deepslate"));
    let bdirt = world.palette.get_or_insert(j_str(args, "sub", "dirt"));
    let bgrass = world
        .palette
        .get_or_insert(j_str(args, "top", "grass_block"));
    let bmoss = world
        .palette
        .get_or_insert(j_str(args, "top_alt", "moss_block"));
    let bwater = world.palette.get_or_insert("water");
    let bwglass = world.palette.get_or_insert("white_stained_glass");
    let bq = world
        .palette
        .get_or_insert(j_str(args, "rim", "stone_bricks"));
    let bcrys = world
        .palette
        .get_or_insert(j_str(args, "crystal", "packed_ice"));
    let bglow = world
        .palette
        .get_or_insert(j_str(args, "glow", "sea_lantern"));

    let vnoise_2d = |x: f32, z: f32, scale: f32, s: u32| -> f32 {
        let h2 = |ix: i32, iz: i32| -> f32 {
            let mut h = ix
                .wrapping_mul(374761393)
                .wrapping_add(iz.wrapping_mul(668265263))
                .wrapping_add((s as i32).wrapping_mul(1274126177)) as u32;
            h = (h ^ (h >> 13)).wrapping_mul(1274126177);
            ((h ^ (h >> 16)) & 0xFFFF) as f32 / 65535.0
        };
        let (sx, sz) = (x / scale, z / scale);
        let (ix, iz) = (sx.floor() as i32, sz.floor() as i32);
        let (fx, fz) = (sx - ix as f32, sz - iz as f32);
        let (ux, uz) = (fx * fx * (3.0 - 2.0 * fx), fz * fz * (3.0 - 2.0 * fz));
        let a = h2(ix, iz) + (h2(ix + 1, iz) - h2(ix, iz)) * ux;
        let b = h2(ix, iz + 1) + (h2(ix + 1, iz + 1) - h2(ix, iz + 1)) * ux;
        a + (b - a) * uz
    };

    let tx_lbl = j_str(args, "label", "sky_island");
    world.begin_tx(tx_lbl, (rx * rz) > 500.0);
    let irx = rx.ceil() as i32 + 5;
    let irz = rz.ceil() as i32 + 5;
    for dz in -irz..=irz {
        for dx in -irx..=irx {
            let ang = (dz as f32).atan2(dx as f32);
            let lobe = 1.0
                + 0.18 * (ang * 3.0 + seed as f32).sin()
                + 0.11 * (ang * 5.0 - seed as f32 * 0.5).cos();
            let rn = ((dx as f32 / (rx * lobe)).powi(2) + (dz as f32 / (rz * lobe)).powi(2)).sqrt();
            if rn > 1.0 {
                continue;
            }
            let wx = cx + dx;
            let wz = cz + dz;
            let nb = vnoise_2d(wx as f32, wz as f32, 16.0, seed) * 2.0 - 1.0;
            let nc = (vnoise_2d(wx as f32, wz as f32, 8.5, seed + 77) * 2.0 - 1.0).abs();
            let under = (depth as f32
                * (1.0 - rn * rn).max(0.0).powf(0.78)
                * (0.68 + 0.52 * (0.5 + 0.5 * nb))
                + nc * 12.0 * (1.0 - rn))
                .round() as i32;
            let top_bump = (2.0 * (1.0 - rn * 1.2).max(0.0) + nb * 1.5).round() as i32;
            let y_hi = top_y + top_bump;
            let y_lo = (top_y - under.max(3)).max(world.min_y_limit + 1);
            for wy in y_lo..=y_hi {
                let blk = if wy == y_hi {
                    if nb > -0.25 || rn > 0.6 {
                        bgrass
                    } else {
                        bmoss
                    }
                } else if wy >= y_hi - 2 {
                    if rn < 0.82 { bdirt } else { band }
                } else if has_crystals && wy <= y_lo + 4 && nc > 0.36 {
                    if wy == y_lo && (dx + dz).rem_euclid(3) == 0 {
                        bglow
                    } else {
                        bcrys
                    }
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

    if let Some((wdx, wdz)) = wf_dir
        && (wdx != 0 || wdz != 0)
    {
        let wf_x = cx + wdx * (rx * 0.72) as i32;
        let wf_z = cz + wdz * (rz * 0.72) as i32;
        for ox in -4..=4 {
            for oz in -4..=4 {
                if ox * ox + oz * oz <= 15 {
                    world.set_id(
                        wf_x + ox,
                        top_y,
                        wf_z + oz,
                        if ox * ox + oz * oz <= 2 { bglow } else { bq },
                    );
                    world.set_id(wf_x + ox, top_y + 1, wf_z + oz, bwater);
                    world.set_id(wf_x + ox, top_y + 2, wf_z + oz, 0);
                }
            }
        }
        let fx = cx + wdx * (rx as i32 + 1);
        let fz = cz + wdz * (rz as i32 + 1);
        let steps = ((fx - wf_x).abs().max((fz - wf_z).abs()) * 2).max(1);
        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            let px = (wf_x as f32 + (fx - wf_x) as f32 * t).round() as i32;
            let pz = (wf_z as f32 + (fz - wf_z) as f32 * t).round() as i32;
            for ox in -1..=1 {
                for oz in -1..=1 {
                    world.set_id(px + ox, top_y + 1, pz + oz, bwater);
                }
            }
        }
        for wy in water_y..=top_y + 1 {
            for wo in -2..=2 {
                let px = fx + (-wdz) * wo;
                let pz = fz + wdx * wo;
                world.set_id(
                    px,
                    wy,
                    pz,
                    if wo.abs() <= 1 || wy.rem_euclid(3) != 0 {
                        bwater
                    } else {
                        bwglass
                    },
                );
            }
        }
    }
    world.commit_tx()
}

/// Hard safety cap on a single `fill_box` volume to prevent accidental OOM / write-lock freezes
/// from malformed LLM coordinates (e.g. `x1 = 100_000`). 16M voxels covers a 256×256×244 solid cube.
pub const MAX_FILL_BOX_VOLUME: i64 = 16_000_000;

type ValidatedBoxBounds = (i32, i32, i32, i32, i32, i32, i64);

fn validate_box_bounds(
    p0: [i32; 3],
    p1: [i32; 3],
    min_y: i32,
    max_y: i32,
) -> Result<ValidatedBoxBounds, String> {
    let (ax0, ax1) = (p0[0].min(p1[0]), p0[0].max(p1[0]));
    let (ay0, ay1) = (p0[1].min(p1[1]), p0[1].max(p1[1]));
    let (az0, az1) = (p0[2].min(p1[2]), p0[2].max(p1[2]));
    if ay0 < min_y || ay1 > max_y {
        return Err(format!(
            "fill_box Y range [{}..={}] exceeds world vertical limits [{}..={}]",
            ay0, ay1, min_y, max_y
        ));
    }
    let dx = (ax1 as i64) - (ax0 as i64) + 1;
    let dy = (ay1 as i64) - (ay0 as i64) + 1;
    let dz = (az1 as i64) - (az0 as i64) + 1;
    let vol = dx.saturating_mul(dy).saturating_mul(dz);
    if vol <= 0 || vol > MAX_FILL_BOX_VOLUME {
        return Err(format!(
            "fill_box volume {} ({}×{}×{}) exceeds safety cap of {} blocks; split into smaller regions or check coordinates.",
            vol, dx, dy, dz, MAX_FILL_BOX_VOLUME
        ));
    }
    Ok((ax0, ax1, ay0, ay1, az0, az1, vol))
}

pub fn op_fill_box(world: &mut World, args: &Value) -> Result<HashSet<(i32, i32)>, String> {
    crate::mcp::contracts::validate_dims_and_coords("ouranix_fill_box", args)?;
    crate::mcp::contracts::validate_world_block_args(world, "ouranix_fill_box", args)?;
    let x0 = j_i32(args, "x0", 0);
    let y0 = j_i32(args, "y0", 64);
    let z0 = j_i32(args, "z0", 0);
    let x1 = j_i32(args, "x1", x0);
    let y1 = j_i32(args, "y1", y0);
    let z1 = j_i32(args, "z1", z0);
    let (ax0, ax1, ay0, ay1, az0, az1, vol) = validate_box_bounds(
        [x0, y0, z0],
        [x1, y1, z1],
        world.min_y_limit,
        world.max_y_limit,
    )?;

    let hollow = j_bool(args, "hollow", false);
    let blk = world
        .palette
        .get_or_insert(j_str(args, "block", "stone_bricks"));
    let alt_spec = args.get("alt_block").and_then(|v| v.as_str());
    let alt_id = alt_spec
        .map(|s| world.palette.get_or_insert(s))
        .unwrap_or(blk);
    let alt_p = j_f32(args, "alt_prob", 0.0);

    let tx_lbl = j_str(args, "label", "fill_box");
    world.begin_tx(tx_lbl, vol > 120_000);
    for x in ax0..=ax1 {
        for y in ay0..=ay1 {
            for z in az0..=az1 {
                if hollow && x > ax0 && x < ax1 && y > ay0 && y < ay1 && z > az0 && z < az1 {
                    continue;
                }
                let id = if alt_p > 0.0 && hash2(x ^ y, z, 71) < alt_p {
                    alt_id
                } else {
                    blk
                };
                world.set_id(x, y, z, id);
            }
        }
    }
    Ok(world.commit_tx())
}

pub fn op_set_blocks(world: &mut World, args: &Value) -> HashSet<(i32, i32)> {
    op_set_blocks_with_stats(world, args).0
}

/// Set blocks at standard `1×` resolution OR compile `2×` (`2×2×2` octants) / `4×` (`4×4×4` 4px micro-grid)
/// sub-voxel ASCII elevation/floorplan matrices & coordinates automatically into legal MC stairs/slabs/walls/trapdoors/panes!
pub fn op_set_blocks_with_stats(
    world: &mut World,
    args: &Value,
) -> (
    HashSet<(i32, i32)>,
    Option<crate::subvoxel::SubVoxelCompileStats>,
) {
    let blocks_arr = args.get("blocks").and_then(|v| v.as_array());
    let layers_arr = args.get("layers").and_then(|v| v.as_array());
    if blocks_arr.is_none() && layers_arr.is_none() {
        return (HashSet::new(), None);
    }

    let subvoxel_scale = args
        .get("subvoxel_scale")
        .and_then(|v| v.as_i64())
        .map(|v| match v {
            4 => 4i32,
            2 => 2i32,
            _ => 1i32,
        })
        .unwrap_or(1);

    if subvoxel_scale > 1 {
        let has_explicit_origin = args.get("origin").is_some()
            || args.get("ox").is_some()
            || args.get("oy").is_some()
            || args.get("oz").is_some();
        let origin = if let Some(oa) = args.get("origin").and_then(|v| v.as_array()) {
            [
                oa.first().and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                oa.get(1).and_then(|v| v.as_i64()).unwrap_or(64) as i32,
                oa.get(2).and_then(|v| v.as_i64()).unwrap_or(0) as i32,
            ]
        } else if has_explicit_origin || layers_arr.is_some() {
            [
                j_i32(args, "ox", j_i32(args, "x", 0)),
                j_i32(args, "oy", j_i32(args, "y", 64)),
                j_i32(args, "oz", j_i32(args, "z", 0)),
            ]
        } else {
            [0, 0, 0]
        };

        let opts = crate::subvoxel::CompileOptions::from_args(args);
        let mut grid = crate::subvoxel::SubVoxelGrid::new(subvoxel_scale, origin);

        if let Some(layers) = layers_arr {
            let plane = j_str(args, "plane", "xz").trim().to_ascii_lowercase();
            let flip_h = j_bool(args, "flip_h", false);
            let bottom_up = j_bool(args, "bottom_up", false);

            let mut char_to_spec: std::collections::HashMap<char, Option<String>> =
                std::collections::HashMap::new();
            char_to_spec.insert('.', None); // skip existing
            char_to_spec.insert('_', Some("air".to_string())); // explicit sub-voxel carve
            if let Some(leg) = args.get("legend").and_then(|v| v.as_object()) {
                for (k, v) in leg {
                    if let (Some(ch), Some(spec)) = (k.chars().next(), v.as_str()) {
                        let st = spec.trim();
                        if st.eq_ignore_ascii_case("skip") || st.is_empty() {
                            char_to_spec.insert(ch, None);
                        } else {
                            char_to_spec.insert(ch, Some(st.to_string()));
                        }
                    }
                }
            }

            for (li, layer_val) in layers.iter().enumerate() {
                let (depth_sv, rows_opt) = if let Some(arr) = layer_val.as_array() {
                    (li as i32, Some(arr))
                } else if let Some(obj) = layer_val.as_object() {
                    let coord = match plane.as_str() {
                        "xy" => obj
                            .get("dz")
                            .or_else(|| obj.get("d"))
                            .or_else(|| obj.get("z"))
                            .and_then(|v| v.as_i64())
                            .map(|v| v as i32)
                            .unwrap_or(li as i32),
                        "zy" | "yz" => obj
                            .get("dx")
                            .or_else(|| obj.get("d"))
                            .or_else(|| obj.get("x"))
                            .and_then(|v| v.as_i64())
                            .map(|v| v as i32)
                            .unwrap_or(li as i32),
                        _ => obj
                            .get("dy")
                            .or_else(|| obj.get("d"))
                            .or_else(|| obj.get("y"))
                            .and_then(|v| v.as_i64())
                            .map(|v| v as i32)
                            .unwrap_or(li as i32),
                    };
                    (coord, obj.get("rows").and_then(|v| v.as_array()))
                } else {
                    continue;
                };
                let Some(rows) = rows_opt else { continue };
                let n_rows = rows.len() as i32;
                for (ri, row_v) in rows.iter().enumerate() {
                    let Some(row_s) = row_v.as_str() else {
                        continue;
                    };
                    let tokens: Vec<char> = row_s.chars().filter(|c| !c.is_whitespace()).collect();
                    let n_cols = tokens.len() as i32;
                    for (ci, ch) in tokens.into_iter().enumerate() {
                        let Some(Some(spec)) = char_to_spec.get(&ch) else {
                            continue;
                        };
                        let col_eff = if flip_h {
                            n_cols - 1 - ci as i32
                        } else {
                            ci as i32
                        };
                        let (sx, sy, sz) = match plane.as_str() {
                            "xy" => {
                                let sy = if bottom_up {
                                    ri as i32
                                } else {
                                    n_rows - 1 - ri as i32
                                };
                                (col_eff, sy, depth_sv)
                            }
                            "zy" | "yz" => {
                                let sy = if bottom_up {
                                    ri as i32
                                } else {
                                    n_rows - 1 - ri as i32
                                };
                                (depth_sv, sy, col_eff)
                            }
                            _ => (col_eff, depth_sv, ri as i32),
                        };
                        grid.set_sub(
                            if opts.merge_existing {
                                Some(&*world)
                            } else {
                                None
                            },
                            sx,
                            sy,
                            sz,
                            spec,
                        );
                    }
                }
            }
        }

        if let Some(list) = blocks_arr {
            for item in list {
                let sx = j_i32(item, "x", 0);
                let sy = j_i32(item, "y", 0);
                let sz = j_i32(item, "z", 0);
                let spec = j_str(item, "block", "stone_bricks");
                grid.set_sub(
                    if opts.merge_existing {
                        Some(&*world)
                    } else {
                        None
                    },
                    sx,
                    sy,
                    sz,
                    spec,
                );
            }
        }

        let (stats, dirty) =
            grid.compile_into_world(world, &format!("set_blocks_{}x", subvoxel_scale), &opts);
        return (dirty, Some(stats));
    }

    let approx_n = blocks_arr.map_or(0, |a| a.len()) + layers_arr.map_or(0, |a| a.len() * 256);
    let tx_lbl = j_str(args, "label", "set_blocks");
    world.begin_tx(tx_lbl, approx_n > 80_000);

    // 1. Optional 2D Layered ASCII Blueprint Matrix (`origin` + `legend` + `layers`, supporting horizontal `plane="xz"` AND vertical elevations `plane="xy"` / `plane="zy"`!)
    // Built-in defaults: '.' = skip existing block, '_' = minecraft:air, whitespace ignored for crisp alignment.
    if let Some(layers) = layers_arr {
        let (ox, oy, oz) = if let Some(oa) = args.get("origin").and_then(|v| v.as_array()) {
            (
                oa.first().and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                oa.get(1).and_then(|v| v.as_i64()).unwrap_or(64) as i32,
                oa.get(2).and_then(|v| v.as_i64()).unwrap_or(0) as i32,
            )
        } else {
            (
                j_i32(args, "ox", j_i32(args, "x", 0)),
                j_i32(args, "oy", j_i32(args, "y", 64)),
                j_i32(args, "oz", j_i32(args, "z", 0)),
            )
        };
        let plane = j_str(args, "plane", "xz").trim().to_ascii_lowercase();
        let flip_h = j_bool(args, "flip_h", false);
        let bottom_up = j_bool(args, "bottom_up", false);

        let mut char_to_id: std::collections::HashMap<char, Option<u16>> =
            std::collections::HashMap::new();
        char_to_id.insert('.', None); // skip by default
        char_to_id.insert('_', Some(0)); // explicit air by default
        if let Some(leg) = args.get("legend").and_then(|v| v.as_object()) {
            for (k, v) in leg {
                let mut chars = k.chars();
                if let Some(ch) = chars.next()
                    && let Some(spec) = v.as_str()
                {
                    let st = spec.trim();
                    if st.eq_ignore_ascii_case("skip") || st.is_empty() {
                        char_to_id.insert(ch, None);
                    } else {
                        let bid = world.palette.get_or_insert(st);
                        char_to_id.insert(ch, Some(bid));
                    }
                }
            }
        }

        for (li, layer_val) in layers.iter().enumerate() {
            let (depth_coord, rows_opt) = if let Some(arr) = layer_val.as_array() {
                let base = match plane.as_str() {
                    "xy" => oz,
                    "zy" | "yz" => ox,
                    _ => oy,
                };
                (base + li as i32, Some(arr))
            } else if let Some(obj) = layer_val.as_object() {
                let coord = match plane.as_str() {
                    "xy" => {
                        if let Some(z_abs) = obj.get("z").and_then(|v| v.as_i64()) {
                            z_abs as i32
                        } else if let Some(dz) = obj
                            .get("dz")
                            .or_else(|| obj.get("d"))
                            .and_then(|v| v.as_i64())
                        {
                            oz + dz as i32
                        } else {
                            oz + li as i32
                        }
                    }
                    "zy" | "yz" => {
                        if let Some(x_abs) = obj.get("x").and_then(|v| v.as_i64()) {
                            x_abs as i32
                        } else if let Some(dx) = obj
                            .get("dx")
                            .or_else(|| obj.get("d"))
                            .and_then(|v| v.as_i64())
                        {
                            ox + dx as i32
                        } else {
                            ox + li as i32
                        }
                    }
                    _ => {
                        if let Some(y_abs) = obj.get("y").and_then(|v| v.as_i64()) {
                            y_abs as i32
                        } else if let Some(dy) = obj
                            .get("dy")
                            .or_else(|| obj.get("d"))
                            .and_then(|v| v.as_i64())
                        {
                            oy + dy as i32
                        } else {
                            oy + li as i32
                        }
                    }
                };
                let rows = obj.get("rows").and_then(|v| v.as_array());
                (coord, rows)
            } else {
                continue;
            };
            let Some(rows) = rows_opt else { continue };
            let n_rows = rows.len() as i32;
            for (ri, row_v) in rows.iter().enumerate() {
                let Some(row_s) = row_v.as_str() else {
                    continue;
                };
                let tokens: Vec<char> = row_s.chars().filter(|c| !c.is_whitespace()).collect();
                let n_cols = tokens.len() as i32;
                for (ci, ch) in tokens.into_iter().enumerate() {
                    let Some(Some(bid)) = char_to_id.get(&ch) else {
                        continue;
                    };
                    let col_eff = if flip_h {
                        n_cols - 1 - ci as i32
                    } else {
                        ci as i32
                    };
                    match plane.as_str() {
                        "xy" => {
                            let wy = if bottom_up {
                                oy + ri as i32
                            } else {
                                oy + (n_rows - 1 - ri as i32)
                            };
                            world.set_id(ox + col_eff, wy, depth_coord, *bid);
                        }
                        "zy" | "yz" => {
                            let wy = if bottom_up {
                                oy + ri as i32
                            } else {
                                oy + (n_rows - 1 - ri as i32)
                            };
                            world.set_id(depth_coord, wy, oz + col_eff, *bid);
                        }
                        _ => {
                            world.set_id(ox + col_eff, depth_coord, oz + ri as i32, *bid);
                        }
                    }
                }
            }
        }
    }

    // 2. Individual explicit blocks list `[{x, y, z, block}]` (applied after layers so surgical overrides win!)
    if let Some(list) = blocks_arr {
        for item in list {
            let x = j_i32(item, "x", 0);
            let y = j_i32(item, "y", 64);
            let z = j_i32(item, "z", 0);
            let bid = world
                .palette
                .get_or_insert(j_str(item, "block", "stone_bricks"));
            world.set_id(x, y, z, bid);
        }
    }

    (world.commit_tx(), None)
}

/// High-Craft Architectural Structure Builder in Rust!
pub const VALID_BUILD_STRUCTURE_KINDS: &[&str] = &[
    "site_grounding",
    "grounding",
    "site_connector",
    "adaptive_path",
    "terrain_grade",
    "slope_grade",
    "seam_blend",
    "blend_seams",
    "cga_facade",
    "meso_facade",
    "multi_wing_roof",
    "valley_roof",
    "east_asian_roof",
    "feiyan_roof",
    "cruciform_xieshan",
    "chinese_column_grid",
    "timber_column_grid",
    "zhuwang",
    "macro_massing",
    "greybox_massing",
    "urban_parcel_fabric",
    "parcel_fabric",
    "morphogen_spec",
    "morphogen",
    "interior_structure",
    "auto_interior",
    "tree",
    "custom_tree",
    "botanical_tree",
    "garden_rock",
    "taihu_rock",
    "rockery",
    "boulder",
    "waterfall",
    "cascade_waterfall",
    "garden_waterfall",
    "garden_path",
    "stepping_stones",
    "winding_path",
    "garden_bridge",
    "zigzag_bridge",
    "timber_bridge",
    "plinth",
    "hall_box",
    "cyl_tower",
    "roof_gable",
    "roof_hip",
    "roof_pagoda",
    "roof_dome",
    "roof_spire",
    "roof_mound",
    "arch_bridge",
    "colonnade",
    "staircase",
    "chimney",
    "gear_wheel",
    "courtyard_wall",
    "mega_spire",
    "parametric_roof",
    "curved_roof",
    "parametric_vault",
    "vault",
    "rose_tracery",
    "interior_staircase",
    "spiral_staircase",
    "switchback_staircase",
    "roof_truss",
    "roof_trusses",
    "fill_box",
    "voxel_box",
    "voxel_ring",
];

fn edit_distance_str(a: &str, b: &str) -> usize {
    let ab: Vec<char> = a.chars().collect();
    let bb: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=bb.len()).collect();
    let mut curr = vec![0usize; bb.len() + 1];
    for (i, &ac) in ab.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &bc) in bb.iter().enumerate() {
            let cost = if ac == bc { 0 } else { 1 };
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[bb.len()]
}

fn suggest_structure_kind(raw: &str) -> Option<&'static str> {
    let mut best: Option<(&'static str, usize)> = None;
    for &cand in VALID_BUILD_STRUCTURE_KINDS {
        let d = edit_distance_str(raw, cand);
        if d <= 5 && best.map(|(_, bd)| d < bd).unwrap_or(true) {
            best = Some((cand, d));
        }
    }
    best.map(|(k, _)| k)
}

fn unknown_kind_error(kind: &str) -> String {
    let hint = suggest_structure_kind(kind)
        .map(|s| format!(" Did you mean '{}'?", s))
        .unwrap_or_default();
    format!(
        "Unknown build_structure kind '{}'.{} Supported primary kinds: hall_box, cyl_tower, plinth, courtyard_wall, colonnade, arch_bridge, staircase, roof_gable, roof_hip, roof_pagoda, roof_dome, roof_spire, parametric_roof, parametric_vault, east_asian_roof, chinese_column_grid, multi_wing_roof, cga_facade, macro_massing, site_grounding, site_connector, terrain_grade, seam_blend, urban_parcel_fabric, morphogen_spec, interior_structure, interior_staircase, roof_truss, tree, garden_rock, waterfall, garden_path, garden_bridge.",
        kind, hint
    )
}

const STRUCTURE_DISPATCHER_META_KEYS: &[&str] = &[
    "kind",
    "op",
    "world_id",
    "world",
    "part_id",
    "label",
    "see",
    "see_mode",
    "see_preset",
];

const ARCH_PALETTE_OVERRIDE_KEYS: &[&str] = &[
    "palette",
    "base_stone",
    "plinth",
    "stone",
    "dark_stone",
    "foundation",
    "wall",
    "main_wall",
    "wall_accent",
    "accent",
    "trim",
    "frame",
    "pillar",
    "column",
    "buttress",
    "arch",
    "arch_stone",
    "glass",
    "window",
    "glazing",
    "window_frame",
    "shutter",
    "cornice",
    "crown",
    "roof",
    "roof_block",
    "ridge",
    "roof_trim",
    "soffit",
    "floor",
    "wood",
    "timber",
    "brace",
    "fence",
    "railing",
    "door",
    "light",
    "lantern",
];

const EAST_ASIAN_PALETTE_OVERRIDE_KEYS: &[&str] = &[
    "tile_full",
    "tile_slab",
    "tile_stair",
    "trim_full",
    "trim_slab",
    "trim_stair",
    "wangban",
    "soffit",
    "eave_rafter",
    "fly_rafter",
    "purlin",
    "rafter_tip",
    "wadang_trapdoor",
    "ridge_accent",
    "gable_wall",
];

/// Return the authoritative list of recognized argument keys for a canonical `build_structure` kind.
/// Every kind in `VALID_BUILD_STRUCTURE_KINDS` MUST have an explicit entry here (verified by unit test).
pub fn known_args_for_structure_kind(kind: &str) -> Vec<&'static str> {
    let mut keys: Vec<&'static str> = match kind {
        "site_grounding" | "grounding" => {
            let mut v = vec![
                "auto_drain",
                "cx",
                "cz",
                "d",
                "depth",
                "enforce_hard_gate",
                "floor_y",
                "max_cut_fill_ratio_pct",
                "style",
                "technique",
                "w",
                "width",
                "x0",
                "x1",
                "y",
                "z0",
                "z1",
            ];
            v.extend_from_slice(ARCH_PALETTE_OVERRIDE_KEYS);
            v
        }
        "site_connector" | "adaptive_path" => vec![
            "block",
            "bridge_clearance",
            "bridge_deck",
            "clear_headroom",
            "connect_water",
            "foundation",
            "from",
            "light",
            "parapet",
            "pier_spacing",
            "points",
            "railing",
            "seed",
            "smooth_curve",
            "stair",
            "stairs",
            "support",
            "surface",
            "surface_alt",
            "to",
            "waypoints",
            "width",
            "x0",
            "x1",
            "y0",
            "y1",
            "z0",
            "z1",
        ],
        "terrain_grade" | "slope_grade" => vec![
            "blend_radius",
            "cx",
            "cz",
            "d",
            "footprint",
            "mode",
            "retaining",
            "rock",
            "rx",
            "rz",
            "step_height",
            "subsurface",
            "surface",
            "target_y",
            "w",
            "water_y",
            "x",
            "x0",
            "x1",
            "y",
            "z",
            "z0",
            "z1",
        ],
        "seam_blend" | "blend_seams" => vec![
            "base_band",
            "base_transition_blocks",
            "bounds",
            "density",
            "ground_scatter_blocks",
            "ledge_overhang_blocks",
            "seed",
            "water_y",
            "waterline_band",
            "waterline_blocks",
        ],
        "cga_facade" | "meso_facade" => {
            let mut v = vec![
                "arch_style",
                "base_h",
                "bay_rhythm",
                "bay_width",
                "crown_h",
                "cx",
                "cz",
                "facing",
                "floors",
                "glazing_density",
                "ground_portal",
                "h",
                "height",
                "miter_corners",
                "relief_depth",
                "style",
                "w",
                "width",
                "x",
                "x0",
                "x1",
                "y",
                "y0",
                "z",
                "z0",
                "z1",
            ];
            v.extend_from_slice(ARCH_PALETTE_OVERRIDE_KEYS);
            v
        }
        "multi_wing_roof" | "valley_roof" => {
            let mut v = vec!["eave_y", "pitch_deg", "profile", "style", "wings", "y"];
            v.extend_from_slice(ARCH_PALETTE_OVERRIDE_KEYS);
            v
        }
        "east_asian_roof" | "feiyan_roof" | "cruciform_xieshan" => {
            let mut v = vec![
                "clear_above",
                "coffered_ceiling",
                "corner_zone",
                "cx",
                "cz",
                "double_rafter",
                "eave_depth",
                "era",
                "era_profile",
                "fly_rafter_depth",
                "height",
                "juzhe_fold",
                "palette",
                "palette_preset",
                "purlin_ratios",
                "rafter_structure",
                "rib_pitch",
                "rib_relief",
                "roof_style",
                "rx",
                "rz",
                "shengqi",
                "shoushan",
                "style",
                "tile_mode",
                "trapdoor_wadang",
                "trim_border_width",
                "watertight",
                "wind_bells",
                "wing_flare",
                "wing_lift",
                "y",
            ];
            v.extend_from_slice(EAST_ASIAN_PALETTE_OVERRIDE_KEYS);
            v
        }
        "chinese_column_grid" | "timber_column_grid" | "zhuwang" => vec![
            "add_lintels",
            "baosha_wings",
            "bay_depth",
            "bays_x",
            "bays_z",
            "beam",
            "cijian_w",
            "clear_stale_columns",
            "col_height",
            "column",
            "column_base",
            "column_base_slab",
            "cx",
            "cz",
            "era",
            "era_profile",
            "height",
            "jianzhu_omit",
            "lintel_accent",
            "min_spacing",
            "mingjian_w",
            "perimeter_only",
            "radius_mode",
            "shaojian_w",
            "shengqi_rise",
            "x_axes",
            "y",
            "y_floor",
            "z_axes",
        ],
        "macro_massing" | "greybox_massing" => {
            let mut v = vec![
                "auto_ground",
                "base_y",
                "cx",
                "cz",
                "grounding_technique",
                "palette",
                "phase",
                "style",
                "wings",
                "y",
            ];
            v.extend_from_slice(ARCH_PALETTE_OVERRIDE_KEYS);
            v
        }
        "urban_parcel_fabric" | "parcel_fabric" => {
            let mut v = vec![
                "courtyard_gap_prob",
                "cx",
                "cz",
                "pave_road",
                "road_points",
                "road_width",
                "seed",
                "setback_jitter",
                "settlement_layout",
                "side",
                "style",
                "yaw_jitter_deg",
            ];
            v.extend_from_slice(ARCH_PALETTE_OVERRIDE_KEYS);
            v
        }
        "morphogen_spec" | "morphogen" => vec![
            "cx",
            "cz",
            "mode",
            "origin",
            "slope_pct_p50",
            "spec",
            "target",
            "y",
        ],
        "interior_structure" | "auto_interior" => vec![
            "accent_color",
            "bay_size",
            "beam",
            "bounds",
            "bracket",
            "column",
            "column_base",
            "columns",
            "cx",
            "cz",
            "d",
            "floor",
            "floor_height",
            "floors",
            "furnish",
            "h",
            "light",
            "rafter",
            "railing",
            "room_type",
            "span_axis",
            "stair_cx",
            "stair_cz",
            "stair_facing",
            "stair_type",
            "stair_width",
            "stairs",
            "story_rooms",
            "strut",
            "tie_y",
            "truss_spacing",
            "truss_style",
            "trusses",
            "w",
            "y",
        ],
        "tree" | "custom_tree" | "botanical_tree" => vec![
            "cx",
            "cz",
            "h",
            "height",
            "leaf_litter",
            "lean",
            "lean_angle",
            "lean_x",
            "lean_z",
            "leaves",
            "leaves_alt",
            "leaves_highlight",
            "log",
            "radius",
            "seed",
            "snow_cap",
            "species",
            "style",
            "tree_type",
            "wood",
            "x",
            "y",
            "z",
        ],
        "garden_rock" | "taihu_rock" | "rockery" | "boulder" => vec![
            "cx",
            "cz",
            "h",
            "height",
            "mini_pine",
            "mossy",
            "radius",
            "rock_style",
            "rx",
            "rz",
            "seed",
            "stone",
            "style",
            "x",
            "y",
            "z",
        ],
        "waterfall" | "cascade_waterfall" | "garden_waterfall" => vec![
            "bottom_y",
            "build_cliff",
            "cx",
            "cz",
            "facing",
            "pool_radius",
            "seed",
            "tiers",
            "top_y",
            "width",
            "x",
            "y_bot",
            "y_top",
            "z",
        ],
        "garden_path" | "stepping_stones" | "winding_path" => vec![
            "lanterns", "meander", "points", "seed", "style", "width", "x0", "x1", "y", "z0", "z1",
        ],
        "garden_bridge" | "zigzag_bridge" | "timber_bridge" => vec![
            "arch_height",
            "axis",
            "bridge_style",
            "cx",
            "cz",
            "length",
            "span",
            "style",
            "width",
            "x",
            "y",
            "z",
        ],
        "plinth" => vec![
            "balustrade",
            "block",
            "cx",
            "cz",
            "d",
            "fence",
            "ground_skirt",
            "h",
            "stair_apron",
            "top",
            "w",
            "y",
        ],
        "hall_box" => vec![
            "accent",
            "arch_door",
            "balcony_side",
            "bay_step",
            "crenellated",
            "cx",
            "cz",
            "d",
            "detail_level",
            "door_block",
            "door_frame",
            "door_side",
            "floors",
            "foundation",
            "glow",
            "ground_skirt",
            "h",
            "jetty",
            "pillar",
            "porch_depth",
            "porch_side",
            "railing",
            "style",
            "trim",
            "w",
            "wall",
            "wall_alt",
            "window",
            "y",
        ],
        "cyl_tower" => vec![
            "balcony_y",
            "crenellated",
            "cx",
            "cz",
            "detail_level",
            "fence",
            "foundation",
            "glow",
            "ground_skirt",
            "h",
            "lantern_h",
            "lantern_room",
            "pillar",
            "r",
            "r_bottom",
            "r_top",
            "ribs",
            "stripe_band_h",
            "stripe_block",
            "trim",
            "wall",
            "window",
            "y",
        ],
        "roof_gable" => vec![
            "axis", "cx", "cz", "d", "overhang", "ridge", "roof", "w", "wall", "y",
        ],
        "roof_hip" => vec![
            "cx", "cz", "d", "max_h", "overhang", "ridge", "roof", "w", "y",
        ],
        "roof_pagoda" => vec![
            "beam", "cx", "cz", "d", "h", "overhang", "ridge", "roof", "upcurve", "w", "y",
        ],
        "roof_dome" => vec![
            "cx",
            "cz",
            "finial",
            "finial_h",
            "h",
            "r",
            "rib",
            "ribs",
            "roof",
            "shape",
            "telescope",
            "y",
        ],
        "roof_spire" => vec![
            "cx",
            "cz",
            "detail_level",
            "finial_h",
            "h",
            "r",
            "roof",
            "shape",
            "trim",
            "y",
        ],
        "roof_mound" => vec!["alt", "cx", "cz", "h", "rx", "rz", "top", "y"],
        "arch_bridge" => vec![
            "arch_rise",
            "deck",
            "glow",
            "grounded_piers",
            "pillar",
            "rail",
            "style",
            "wall",
            "width",
            "window",
            "x1",
            "x2",
            "y1",
            "y2",
            "z1",
            "z2",
        ],
        "colonnade" => vec![
            "cx",
            "cz",
            "d",
            "foundation",
            "h",
            "pillar",
            "spacing",
            "trim",
            "w",
            "y",
        ],
        "staircase" => vec!["block", "width", "x1", "x2", "y1", "y2", "z1", "z2"],
        "chimney" => vec![
            "block", "cx", "cz", "h", "r", "smoke", "trim", "x", "y", "z",
        ],
        "gear_wheel" => vec!["axis", "block", "cx", "cy", "cz", "hub", "r", "teeth"],
        "courtyard_wall" => vec![
            "cap",
            "crenellated",
            "cx",
            "cz",
            "d",
            "detail_level",
            "foundation",
            "gate_side",
            "h",
            "pillar",
            "w",
            "wall",
            "y",
        ],
        "mega_spire" => vec![
            "cx", "cz", "glow", "h", "pillar", "r_bottom", "r_top", "ribs", "roof", "trim",
            "twist", "wall", "window", "y",
        ],
        "parametric_roof" | "curved_roof" => vec![
            "angle_offset",
            "arm_ratio",
            "auto_subblocks",
            "block",
            "corner_lift",
            "curvature",
            "cx",
            "cz",
            "d",
            "fill_gable_wall",
            "footprint",
            "gable_wall",
            "h",
            "inflection",
            "overhang",
            "profile",
            "ridge",
            "ridge_axis",
            "ridge_ratio",
            "roof",
            "roof_slab",
            "roof_stairs",
            "roof_type",
            "sides",
            "soffit",
            "thickness",
            "trim",
            "trim_slab",
            "w",
            "wall",
            "y",
        ],
        "parametric_vault" | "vault" | "rose_tracery" => vec![
            "arch_profile",
            "axis",
            "block",
            "carve_interior",
            "cx",
            "cz",
            "d",
            "depth",
            "glass",
            "glass_alt",
            "h",
            "oculus_radius",
            "radius",
            "rib",
            "rib_spacing",
            "rings",
            "sharpness",
            "sides",
            "spokes",
            "spring_h",
            "thickness",
            "trim",
            "vault_type",
            "w",
            "web",
            "y",
        ],
        "interior_staircase" | "spiral_staircase" | "switchback_staircase" => vec![
            "block",
            "cx",
            "cz",
            "facing",
            "headroom",
            "pillar",
            "radius",
            "railing",
            "rise",
            "stair_type",
            "step_block",
            "step_slab",
            "step_stairs",
            "width",
            "y",
            "y_end",
            "y_start",
        ],
        "roof_truss" | "roof_trusses" => vec![
            "beam",
            "bounds",
            "bracket",
            "cx",
            "cz",
            "d",
            "h",
            "rafter",
            "span_axis",
            "strut",
            "tie_y",
            "truss_spacing",
            "truss_style",
            "w",
            "y",
        ],
        "fill_box" | "voxel_box" => vec!["block", "x0", "x1", "y0", "y1", "z0", "z1"],
        "voxel_ring" => vec!["block", "cx", "cy", "cz", "r", "thickness"],
        _ => Vec::new(),
    };
    keys.sort_unstable();
    keys.dedup();
    keys
}

pub struct NormalizedStructureArgs {
    pub args: Value,
    pub aliased_args: serde_json::Map<String, Value>,
    pub ignored_args: Vec<String>,
    pub warnings: Vec<String>,
}

/// Normalize safe, unambiguous parameter aliases for `build_structure` (e.g. `w`/`d` -> `rx=w/2`/`rz=d/2`
/// on `east_asian_roof` & `roof_mound`, `h` -> `height`/`max_h`, `radius` <-> `r`, `x`/`z` -> `cx`/`cz`)
/// and report ANY remaining unrecognized keys in `ignored_args` + `warnings` so LLM parameter mistakes
/// are NEVER silently swallowed!
pub fn normalize_build_structure_args(kind: &str, args: &Value) -> NormalizedStructureArgs {
    let known = known_args_for_structure_kind(kind);
    let known_set: HashSet<&'static str> = known.iter().copied().collect();
    let mut normalized = args.clone();
    let mut aliased_args = serde_json::Map::new();
    let mut consumed_aliases: HashSet<String> = HashSet::new();

    if let Some(map) = normalized.as_object_mut() {
        let orig_keys: Vec<String> = map.keys().cloned().collect();
        let has_key = |m: &serde_json::Map<String, Value>, k: &str| m.contains_key(k);

        // 1. Half-extent radial roofs & rocks: `w`/`width` -> `rx = max(min_r, w/2)`, `d`/`depth` -> `rz = max(min_r, d/2)`
        let is_half_extent_kind = matches!(
            kind,
            "east_asian_roof"
                | "feiyan_roof"
                | "cruciform_xieshan"
                | "roof_mound"
                | "garden_rock"
                | "taihu_rock"
                | "rockery"
                | "boulder"
        );
        if is_half_extent_kind {
            let min_r: i64 = if matches!(
                kind,
                "east_asian_roof" | "feiyan_roof" | "cruciform_xieshan"
            ) {
                4
            } else {
                2
            };
            if !has_key(map, "rx") {
                for src in ["w", "width"] {
                    if let Some(n) = map.get(src).and_then(|v| v.as_f64())
                        && n > 0.0
                    {
                        let half = ((n / 2.0).round() as i64).clamp(min_r, 96);
                        map.insert("rx".to_string(), json!(half));
                        aliased_args.insert(
                            src.to_string(),
                            json!(format!("rx={} (half of {}={})", half, src, n)),
                        );
                        consumed_aliases.insert(src.to_string());
                        break;
                    }
                }
            }
            if !has_key(map, "rz") {
                for src in ["d", "depth"] {
                    if let Some(n) = map.get(src).and_then(|v| v.as_f64())
                        && n > 0.0
                    {
                        let half = ((n / 2.0).round() as i64).clamp(min_r, 96);
                        map.insert("rz".to_string(), json!(half));
                        aliased_args.insert(
                            src.to_string(),
                            json!(format!("rz={} (half of {}={})", half, src, n)),
                        );
                        consumed_aliases.insert(src.to_string());
                        break;
                    }
                }
            }
        }

        // 2. Intuitive direct dimension, coordinate, radius, and roof-block aliases
        let mut try_direct_alias = |from: &str, to: &str| {
            if !known_set.contains(from)
                && known_set.contains(to)
                && !has_key(map, to)
                && let Some(val) = map.get(from).cloned()
            {
                map.insert(to.to_string(), val.clone());
                aliased_args.insert(from.to_string(), json!(format!("{}={}", to, val)));
                consumed_aliases.insert(from.to_string());
            }
        };
        try_direct_alias("width", "w");
        try_direct_alias("depth", "d");
        try_direct_alias("w", "width");
        try_direct_alias("h", "height");
        try_direct_alias("height", "h");
        if kind == "roof_hip" {
            try_direct_alias("h", "max_h");
            try_direct_alias("height", "max_h");
        }
        try_direct_alias("radius", "r");
        try_direct_alias("r", "radius");
        try_direct_alias("x", "cx");
        try_direct_alias("z", "cz");
        try_direct_alias("y", "cy");
        try_direct_alias("cy", "y");
        if matches!(
            kind,
            "roof_gable" | "roof_hip" | "roof_pagoda" | "roof_dome" | "roof_spire"
        ) {
            try_direct_alias("block", "roof");
            try_direct_alias("roof_block", "roof");
        } else if matches!(kind, "parametric_roof" | "curved_roof") {
            try_direct_alias("roof_block", "roof");
        }

        // 3. Collect any original keys that are NOT metadata, NOT consumed aliases, and NOT known by this kind!
        let mut ignored_args: Vec<String> = orig_keys
            .into_iter()
            .filter(|k| {
                !STRUCTURE_DISPATCHER_META_KEYS.contains(&k.as_str())
                    && !consumed_aliases.contains(k)
                    && !known_set.contains(k.as_str())
            })
            .collect();
        ignored_args.sort();
        ignored_args.dedup();

        let mut warnings = Vec::new();
        if !ignored_args.is_empty() {
            let formatted: Vec<String> = ignored_args
                .iter()
                .map(|bad| {
                    let mut best: Option<(&'static str, usize)> = None;
                    for &cand in &known {
                        let dist = edit_distance_str(bad, cand);
                        if dist <= 3 && best.map(|(_, bd)| dist < bd).unwrap_or(true) {
                            best = Some((cand, dist));
                        }
                    }
                    if let Some((hint, _)) = best {
                        format!("'{}' (did you mean '{}'?)", bad, hint)
                    } else {
                        format!("'{}'", bad)
                    }
                })
                .collect();
            warnings.push(format!(
                "Ignored unrecognized argument(s) for build_structure kind '{}': {}.",
                kind,
                formatted.join(", ")
            ));
        }

        return NormalizedStructureArgs {
            args: normalized,
            aliased_args,
            ignored_args,
            warnings,
        };
    }

    NormalizedStructureArgs {
        args: normalized,
        aliased_args,
        ignored_args: Vec::new(),
        warnings: Vec::new(),
    }
}

/// Supports: plinth, hall_box, cyl_tower, roof_gable, roof_hip, roof_pagoda, roof_dome,
///           roof_spire, roof_mound, arch_bridge, colonnade, staircase, chimney, gear_wheel,
///           tree, waterfall, courtyard_wall, mega_spire, parametric/macro/botanical compilers!
pub fn op_build_structure(world: &mut World, args: &Value) -> Result<HashSet<(i32, i32)>, String> {
    op_build_structure_with_report(world, args).map(|(dirty, _)| dirty)
}

pub type StructureBuildResult = (HashSet<(i32, i32)>, Option<Value>);

pub fn op_build_structure_with_report(
    world: &mut World,
    args: &Value,
) -> Result<StructureBuildResult, String> {
    crate::mcp::contracts::validate_dims_and_coords("ouranix_build_structure", args)?;
    let kind = j_str(args, "kind", j_str(args, "op", "hall_box"))
        .trim()
        .to_lowercase();
    if !VALID_BUILD_STRUCTURE_KINDS.contains(&kind.as_str()) {
        return Err(unknown_kind_error(&kind));
    }
    let norm = normalize_build_structure_args(&kind, args);
    crate::mcp::contracts::validate_world_block_args(world, "ouranix_build_structure", &norm.args)?;
    let massive = matches!(
        kind.as_str(),
        "mega_spire"
            | "crown_rotunda"
            | "gothic_nave"
            | "gothic_portal_facade"
            | "resonance_plaza"
            | "palace_wing"
            | "rhythm_viaduct"
            | "lace_spire"
            | "macro_massing"
            | "urban_parcel_fabric"
            | "multi_wing_roof"
            | "site_connector"
            | "adaptive_path"
            | "terrain_grade"
            | "slope_grade"
            | "seam_blend"
            | "blend_seams"
            | "east_asian_roof"
            | "feiyan_roof"
            | "cruciform_xieshan"
            | "chinese_column_grid"
            | "timber_column_grid"
            | "zhuwang"
            | "morphogen_spec"
            | "morphogen"
    );
    let tx_lbl = norm
        .args
        .get("label")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("build_{}", kind));
    world.begin_tx(&tx_lbl, massive);
    let mut report = match execute_structure_inner(world, &kind, &norm.args) {
        Ok(rep) => rep,
        Err(e) => {
            let _ = world.commit_tx();
            return Err(e);
        }
    };
    if !norm.ignored_args.is_empty() || !norm.aliased_args.is_empty() || !norm.warnings.is_empty() {
        let mut rep_obj = match report.take() {
            Some(Value::Object(m)) => m,
            Some(other) => {
                let mut m = serde_json::Map::new();
                m.insert("result".to_string(), other);
                m
            }
            None => serde_json::Map::new(),
        };
        if !norm.ignored_args.is_empty() {
            rep_obj.insert("ignored_args".to_string(), json!(norm.ignored_args));
        }
        if !norm.aliased_args.is_empty() {
            rep_obj.insert("aliased_args".to_string(), Value::Object(norm.aliased_args));
        }
        if !norm.warnings.is_empty() {
            let mut existing = rep_obj
                .get("warnings")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            for w in norm.warnings {
                existing.push(Value::String(w));
            }
            rep_obj.insert("warnings".to_string(), Value::Array(existing));
        }
        report = Some(Value::Object(rep_obj));
    }
    Ok((world.commit_tx(), report))
}

/// Batch-execute a complete multi-op architectural blueprint in ONE atomic Undo/Redo transaction!
pub fn op_build_blueprint(world: &mut World, args: &Value) -> Result<HashSet<(i32, i32)>, String> {
    let ops = match args.get("ops").and_then(|v| v.as_array()) {
        Some(a) => a,
        None => return Err("Missing required 'ops' array for ouranix_build_blueprint".to_string()),
    };
    // Pre-validate every op's kind, dimensions, coordinates, and block specs BEFORE opening a transaction!
    let mut normalized_ops: Vec<(String, Value)> = Vec::with_capacity(ops.len());
    for (idx, op) in ops.iter().enumerate() {
        let kind = j_str(op, "op", j_str(op, "kind", "")).trim().to_lowercase();
        if kind.is_empty() {
            return Err(format!("Blueprint ops[{}] is missing 'op'/'kind'", idx));
        }
        if !VALID_BUILD_STRUCTURE_KINDS.contains(&kind.as_str()) {
            return Err(format!(
                "Blueprint ops[{}]: {}",
                idx,
                unknown_kind_error(&kind)
            ));
        }
        crate::mcp::contracts::validate_dims_and_coords("ouranix_build_structure", op)
            .map_err(|e| format!("Blueprint ops[{}]: {}", idx, e))?;
        let norm = normalize_build_structure_args(&kind, op);
        crate::mcp::contracts::validate_world_block_args(
            world,
            "ouranix_build_structure",
            &norm.args,
        )
        .map_err(|e| format!("Blueprint ops[{}]: {}", idx, e))?;
        normalized_ops.push((kind, norm.args));
    }
    let title = j_str(args, "title", "blueprint");
    world.begin_tx(title, normalized_ops.len() > 15);
    for (idx, (kind, op_args)) in normalized_ops.iter().enumerate() {
        if let Err(e) = execute_structure_inner(world, kind, op_args) {
            let _ = world.commit_tx();
            return Err(format!("Blueprint ops[{}] ('{}') failed: {}", idx, kind, e));
        }
    }
    Ok(world.commit_tx())
}

fn execute_structure_inner(
    world: &mut World,
    kind: &str,
    args: &Value,
) -> Result<Option<Value>, String> {
    match kind {
        "site_grounding" | "grounding" => {
            return Ok(Some(crate::macro_arch::build_site_grounding(world, args)));
        }
        "site_connector" | "adaptive_path" => {
            return Ok(Some(crate::macro_arch::build_site_connector(world, args)));
        }
        "terrain_grade" | "slope_grade" => {
            return Ok(Some(crate::macro_arch::build_terrain_grade(world, args)));
        }
        "seam_blend" | "blend_seams" => {
            return Ok(Some(crate::macro_arch::build_seam_blend(world, args)));
        }
        "cga_facade" | "meso_facade" => {
            return Ok(Some(crate::macro_arch::build_cga_facade(world, args)));
        }
        "multi_wing_roof" | "valley_roof" => {
            return Ok(Some(crate::macro_arch::build_multi_wing_roof(world, args)));
        }
        "east_asian_roof" | "feiyan_roof" | "cruciform_xieshan" => {
            return Ok(Some(crate::enclosure::build_east_asian_roof(world, args)));
        }
        "chinese_column_grid" | "timber_column_grid" | "zhuwang" => {
            return Ok(Some(crate::enclosure::build_chinese_column_grid(
                world, args,
            )));
        }
        "macro_massing" | "greybox_massing" => {
            return Ok(Some(crate::macro_arch::build_macro_massing(world, args)));
        }
        "urban_parcel_fabric" | "parcel_fabric" => {
            return Ok(Some(crate::macro_arch::build_urban_parcel_fabric(
                world, args,
            )));
        }
        "morphogen_spec" | "morphogen" => {
            return Ok(Some(crate::morphogen::run_morphogen_spec(world, args)));
        }
        "interior_structure" | "auto_interior" => {
            return Ok(Some(
                crate::arch_geom::build_interior_structure_with_report(world, args),
            ));
        }
        "tree" | "custom_tree" | "botanical_tree" => {
            return Ok(Some(crate::botanical::build_custom_tree_with_report(
                world, args,
            )));
        }
        "garden_rock" | "taihu_rock" | "rockery" | "boulder" => {
            return Ok(Some(crate::botanical::build_garden_rock_with_report(
                world, args,
            )));
        }
        "waterfall" | "cascade_waterfall" | "garden_waterfall" => {
            return Ok(Some(crate::botanical::build_waterfall_with_report(
                world, args,
            )));
        }
        "garden_path" | "stepping_stones" | "winding_path" => {
            return Ok(Some(crate::botanical::build_garden_path_with_report(
                world, args,
            )));
        }
        "garden_bridge" | "zigzag_bridge" | "timber_bridge" => {
            return Ok(Some(crate::botanical::build_garden_bridge_with_report(
                world, args,
            )));
        }
        _ => {}
    }
    match kind {
        "plinth" => build_plinth(world, args),
        "hall_box" => build_hall_box(world, args),
        "cyl_tower" => build_cyl_tower(world, args),
        "roof_gable" => build_roof_gable(world, args),
        "roof_hip" => build_roof_hip(world, args),
        "roof_pagoda" => build_roof_pagoda(world, args),
        "roof_dome" => build_roof_dome(world, args),
        "roof_spire" => build_roof_spire(world, args),
        "roof_mound" => build_roof_mound(world, args),
        "arch_bridge" => build_arch_bridge(world, args),
        "colonnade" => build_colonnade(world, args),
        "staircase" => build_staircase(world, args),
        "chimney" => build_chimney(world, args),
        "gear_wheel" => build_gear_wheel(world, args),
        "courtyard_wall" => build_courtyard_wall(world, args),
        "mega_spire" => build_mega_spire(world, args),
        // General-Purpose Style-Agnostic Parametric Architectural Geometry & Interior Structural Solvers!
        "parametric_roof" | "curved_roof" => crate::arch_geom::build_parametric_roof(world, args),
        "parametric_vault" | "vault" | "rose_tracery" => {
            crate::arch_geom::build_parametric_vault(world, args)
        }
        "interior_staircase" | "spiral_staircase" | "switchback_staircase" => {
            crate::arch_geom::build_interior_staircase(world, args)
        }
        "roof_truss" | "roof_trusses" => crate::arch_geom::build_roof_truss(world, args),
        "fill_box" | "voxel_box" => {
            let x0 = j_i32(args, "x0", 0);
            let y0 = j_i32(args, "y0", 64);
            let z0 = j_i32(args, "z0", 0);
            let x1 = j_i32(args, "x1", x0);
            let y1 = j_i32(args, "y1", y0);
            let z1 = j_i32(args, "z1", z0);
            let (ax0, ax1, ay0, ay1, az0, az1, _) = validate_box_bounds(
                [x0, y0, z0],
                [x1, y1, z1],
                world.min_y_limit,
                world.max_y_limit,
            )?;
            let bid = world
                .palette
                .get_or_insert(j_str(args, "block", "stone_bricks"));
            for x in ax0..=ax1 {
                for y in ay0..=ay1 {
                    for z in az0..=az1 {
                        world.set_id(x, y, z, bid);
                    }
                }
            }
        }
        "voxel_ring" => {
            let cx = j_i32(args, "cx", 0);
            let cy = j_i32(args, "cy", 80).clamp(world.min_y_limit, world.max_y_limit);
            let cz = j_i32(args, "cz", 0);
            let r = j_f32(args, "r", 10.0).clamp(2.0, 256.0);
            let th = j_f32(args, "thickness", 1.2).clamp(0.5, 32.0);
            let bid = world
                .palette
                .get_or_insert(j_str(args, "block", "sea_lantern"));
            let ri = (r + th).ceil() as i32 + 1;
            for dx in -ri..=ri {
                for dz in -ri..=ri {
                    if (((dx * dx + dz * dz) as f32).sqrt() - r).abs() <= th * 0.65 {
                        world.set_id(cx + dx, cy, cz + dz, bid);
                    }
                }
            }
        }
        _ => return Err(unknown_kind_error(kind)),
    }
    Ok(None)
}

fn build_plinth(world: &mut World, args: &Value) {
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

fn build_hall_box(world: &mut World, args: &Value) {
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

    // 4a. Cantilevered Upper Jetty (`jetty=true`)
    if j_bool(args, "jetty", false) && h >= 8 {
        let jy = floor_ys
            .get(1)
            .copied()
            .unwrap_or(y0 + h / 2)
            .clamp(y0 + 4, y1 - 2);
        // Corbel brackets at jy-1 and cantilevered timber/masonry collar from jy..=y1
        for x in (x0 - 1)..=(x1 + 1) {
            for &(zz, dz_out, corb) in &[(z0 - 1, -1, tst_s), (z1 + 1, 1, tst_n)] {
                world.set_id(x, jy - 1, zz, corb);
                world.set_id(x, jy, zz, trim);
                for yy in (jy + 1)..y1 {
                    let on_post = (x == x0 - 1) || (x == x1 + 1) || ((x - x0).rem_euclid(bay) == 0);
                    if on_post {
                        world.set_id(x, yy, zz, pil);
                    } else if yy == jy + 1 || yy == y1 - 1 {
                        world.set_id(x, yy, zz, wall);
                    } else if ((x - x0).rem_euclid(bay) == bay / 2)
                        && world.get_id(x, yy, zz - dz_out) == win
                    {
                        world.set_id(x, yy, zz, 0);
                        world.set_id(x, yy, zz + dz_out, 0);
                    } else {
                        world.set_id(x, yy, zz, wall);
                    }
                }
                world.set_id(x, y1, zz, trim);
                world.set_id(x, y1, zz + dz_out, tsl_top);
            }
        }
        for z in (z0 - 1)..=(z1 + 1) {
            for &(xx, dx_out, corb) in &[(x0 - 1, -1, tst_e), (x1 + 1, 1, tst_w)] {
                world.set_id(xx, jy - 1, z, corb);
                world.set_id(xx, jy, z, trim);
                for yy in (jy + 1)..y1 {
                    let on_post = (z == z0 - 1) || (z == z1 + 1) || ((z - z0).rem_euclid(bay) == 0);
                    if on_post {
                        world.set_id(xx, yy, z, pil);
                    } else if yy == jy + 1 || yy == y1 - 1 {
                        world.set_id(xx, yy, z, wall);
                    } else if ((z - z0).rem_euclid(bay) == bay / 2)
                        && world.get_id(xx - dx_out, yy, z) == win
                    {
                        world.set_id(xx, yy, z, 0);
                    } else {
                        world.set_id(xx, yy, z, wall);
                    }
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

fn build_cyl_tower(world: &mut World, args: &Value) {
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
}

fn build_roof_gable(world: &mut World, args: &Value) {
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

fn build_roof_hip(world: &mut World, args: &Value) {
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

fn build_roof_pagoda(world: &mut World, args: &Value) {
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

fn build_roof_dome(world: &mut World, args: &Value) {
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

fn build_roof_spire(world: &mut World, args: &Value) {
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

fn build_roof_mound(world: &mut World, args: &Value) {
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

fn build_arch_bridge(world: &mut World, args: &Value) {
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

fn build_colonnade(world: &mut World, args: &Value) {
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

fn build_staircase(world: &mut World, args: &Value) {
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

fn build_chimney(world: &mut World, args: &Value) {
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

fn build_gear_wheel(world: &mut World, args: &Value) {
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
fn build_courtyard_wall(world: &mut World, args: &Value) {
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

fn build_mega_spire(world: &mut World, args: &Value) {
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

pub fn op_scatter_forest(world: &mut World, args: &Value) -> HashSet<(i32, i32)> {
    let cx = j_i32(args, "cx", 0);
    let cz = j_i32(args, "cz", 0);
    let r_min = j_f32(args, "r_min", 16.0);
    let r_max = j_f32(args, "r_max", 140.0);
    let count = j_i32(args, "count", 80).clamp(1, 500);
    let kind = j_str(args, "kind", "oak").to_lowercase();
    let custom_log = args.get("log").and_then(|v| v.as_str());
    let custom_leaves = args.get("leaves").and_then(|v| v.as_str());
    let has_custom_mat = custom_log.is_some() || custom_leaves.is_some();
    let min_y = j_i32(args, "min_y", 65);
    let max_y = j_i32(args, "max_y", 125);
    let min_sep = j_f32(args, "min_sep", if kind == "cherry" { 13.0 } else { 11.0 });
    let seed = j_i32(args, "seed", 2026) as u32;
    let water_id = world.palette.get_or_insert("water");

    let tx_lbl = j_str(args, "label", "scatter_forest");
    world.begin_tx(tx_lbl, count > 30);
    let mut placed_pts: Vec<(i32, i32)> = Vec::new();
    let mut placed = 0;
    for i in 0..(count * 14) {
        if placed >= count {
            break;
        }
        let ang = hash2(i, 1, seed) * 2.0 * PI;
        let rr =
            (r_min * r_min + hash2(i, 2, seed) * (r_max * r_max - r_min * r_min).max(1.0)).sqrt();
        let tx = cx + (ang.cos() * rr).round() as i32;
        let tz = cz + (ang.sin() * rr).round() as i32;
        if placed_pts.iter().any(|&(px, pz)| {
            let dx = (tx - px) as f32;
            let dz = (tz - pz) as f32;
            dx * dx + dz * dz < min_sep * min_sep
        }) {
            continue;
        }
        let ty = world.surface_y(tx, tz, None);
        if ty < min_y || ty > max_y || world.get_id(tx, ty, tz) == water_id {
            continue;
        }
        // Only plant trees on genuine soil (NEVER on top of stone, roofs, or other tree canopies!)
        let surf_name = world
            .palette
            .vis(world.get_id(tx, ty, tz))
            .base_name
            .as_str();
        if !matches!(surf_name, "grass_block" | "dirt" | "moss_block" | "podzol") {
            continue;
        }
        let s1 = (world.surface_y(tx + 2, tz, None) - ty).abs();
        let s2 = (world.surface_y(tx - 2, tz, None) - ty).abs();
        let s3 = (world.surface_y(tx, tz + 2, None) - ty).abs();
        let s4 = (world.surface_y(tx, tz - 2, None) - ty).abs();
        if s1.max(s2).max(s3).max(s4) > 3 {
            continue;
        }
        let chosen_species: &str = match kind.as_str() {
            "jiangnan" | "oriental" | "chinese_garden" => match placed % 5 {
                0 => "willow",
                1 => "bonsai_pine",
                2 => "cherry",
                3 => "maple",
                _ => "bamboo_grove",
            },
            "autumn" | "autumn_woods" => match placed % 4 {
                0 | 1 => "maple",
                2 => "ginkgo",
                _ => "oak",
            },
            "alpine" | "nordic" => match placed % 4 {
                0..=2 => "alpine_spruce",
                _ => "bonsai_pine",
            },
            "tropical" | "coastal" => match placed % 3 {
                0 | 1 => "palm",
                _ => "jungle",
            },
            "mediterranean" => match placed % 3 {
                0 | 1 => "cypress",
                _ => "oak",
            },
            _ => kind.as_str(),
        };
        let th = 9 + (hash2(i, 3, seed) * 7.0) as i32;
        let t_seed = seed.wrapping_add(i as u32 * 37 + 19);
        let mut t_args = serde_json::json!({
            "x": tx,
            "y": ty + 1,
            "z": tz,
            "h": th,
            "species": chosen_species,
            "seed": t_seed,
            "snow_cap": j_bool(args, "snow_cap", false),
            "leaf_litter": j_bool(args, "leaf_litter", true)
        });
        if let Some(l) = custom_log {
            t_args["log"] = serde_json::json!(l);
        }
        if let Some(lf) = custom_leaves {
            t_args["leaves"] = serde_json::json!(lf);
        }
        let _ = crate::botanical::build_custom_tree_with_report(world, &t_args);

        // Optional organic forest undergrowth (mossy boulders & ferns between trees)
        if j_bool(args, "undergrowth", true) && placed % 4 == 2 && !has_custom_mat {
            let rx = tx + if i % 2 == 0 { 4 } else { -4 };
            let rz = tz + if i % 3 == 0 { 3 } else { -3 };
            let ry = world.surface_y(rx, rz, None);
            if ry >= min_y && ry <= max_y && world.get_id(rx, ry, rz) != water_id {
                let _ = crate::botanical::build_garden_rock_with_report(
                    world,
                    &serde_json::json!({
                        "x": rx, "y": ry + 1, "z": rz,
                        "style": "mossy_boulder", "h": 3, "radius": 2.4, "seed": t_seed.wrapping_add(99)
                    }),
                );
            }
        }
        placed_pts.push((tx, tz));
        placed += 1;
    }
    world.commit_tx()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::Path;

    fn test_world() -> World {
        World::new(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("assets")
                .as_path(),
        )
    }

    #[test]
    fn test_fill_box_valid_solid_and_hollow() {
        let mut w = test_world();
        let dirty = op_fill_box(
            &mut w,
            &json!({ "x0": 0, "y0": 64, "z0": 0, "x1": 4, "y1": 68, "z1": 4, "block": "stone_bricks", "hollow": true }),
        )
        .unwrap();
        assert!(!dirty.is_empty());
        assert_eq!(w.palette.vis(w.get_id(0, 64, 0)).base_name, "stone_bricks");
        assert_eq!(w.get_id(2, 66, 2), 0, "Hollow box interior must remain air");
    }

    #[test]
    fn test_fill_box_rejects_excessive_volume_and_overflow() {
        let mut w = test_world();
        let err_big = op_fill_box(
            &mut w,
            &json!({ "x0": 0, "y0": 64, "z0": 0, "x1": 10000, "y1": 100, "z1": 10000, "block": "stone" }),
        )
        .unwrap_err();
        assert!(
            err_big.contains("exceeds safety cap"),
            "Unexpected error: {}",
            err_big
        );

        let err_ovf = op_fill_box(
            &mut w,
            &json!({ "x0": i32::MIN, "y0": 64, "z0": 0, "x1": i32::MAX, "y1": 70, "z1": 10, "block": "stone" }),
        )
        .unwrap_err();
        assert!(
            err_ovf.contains("exceeds safety cap"),
            "Unexpected overflow error: {}",
            err_ovf
        );

        let err_y = op_fill_box(
            &mut w,
            &json!({ "x0": 0, "y0": 64, "z0": 0, "x1": 2, "y1": 5000, "z1": 2, "block": "stone" }),
        )
        .unwrap_err();
        assert!(
            err_y.contains("vertical limits"),
            "Unexpected vertical error: {}",
            err_y
        );
        assert_eq!(
            w.info().non_air_blocks,
            0,
            "Rejected fill_box must not mutate world"
        );
    }

    #[test]
    fn test_build_structure_unknown_kind_returns_error_with_suggestion() {
        let mut w = test_world();
        let err = op_build_structure(
            &mut w,
            &json!({ "kind": "hal_box", "cx": 0, "y": 64, "cz": 0 }),
        )
        .unwrap_err();
        assert!(
            err.contains("Unknown build_structure kind 'hal_box'"),
            "Err: {}",
            err
        );
        assert!(
            err.contains("Did you mean 'hall_box'"),
            "Expected typo suggestion in: {}",
            err
        );
        assert_eq!(
            w.undo_stack.len(),
            0,
            "Unknown kind must fail before opening an Undo tx"
        );

        // build_structure(kind="fill_box") must also enforce the volume cap!
        let err_box = op_build_structure(
            &mut w,
            &json!({ "kind": "fill_box", "x0": 0, "y0": 64, "z0": 0, "x1": 5000, "y1": 100, "z1": 5000 }),
        )
        .unwrap_err();
        assert!(err_box.contains("exceeds safety cap"), "Err: {}", err_box);
    }

    #[test]
    fn test_build_blueprint_rejects_unknown_kind_atomically() {
        let mut w = test_world();
        let err = op_build_blueprint(
            &mut w,
            &json!({
                "title": "bad_bp",
                "ops": [
                    { "kind": "plinth", "cx": 0, "y": 64, "cz": 0, "w": 8, "d": 8, "h": 2 },
                    { "kind": "nonexistent_cathedral_xyz", "cx": 0, "y": 66, "cz": 0 }
                ]
            }),
        )
        .unwrap_err();
        assert!(err.contains("Unknown build_structure kind"), "Err: {}", err);
        assert_eq!(
            w.info().non_air_blocks,
            0,
            "Pre-validation must prevent partial blueprint writes"
        );
    }

    #[test]
    fn test_core_ops_structures_build_geometry() {
        let mut w = test_world();
        for spec in [
            json!({ "kind": "plinth", "cx": 0, "y": 60, "cz": 0, "w": 14, "d": 14, "h": 4 }),
            json!({ "kind": "hall_box", "cx": 0, "y": 64, "cz": 0, "w": 12, "h": 8, "d": 10 }),
            json!({ "kind": "roof_hip", "cx": 0, "y": 72, "cz": 0, "w": 12, "d": 10, "h": 5 }),
            json!({ "kind": "cyl_tower", "cx": 14, "y": 64, "cz": 0, "r": 4, "h": 12 }),
            json!({ "kind": "arch_bridge", "cx": 0, "y": 64, "cz": 14, "len": 14, "w": 5, "arch_h": 4 }),
            json!({ "kind": "courtyard_wall", "cx": 0, "y": 64, "cz": 0, "w": 24, "d": 24, "h": 4 }),
        ] {
            let dirty = op_build_structure(&mut w, &spec).unwrap();
            assert!(
                !dirty.is_empty(),
                "Expected non-empty dirty chunks for {}",
                spec
            );
        }
        assert!(w.info().non_air_blocks > 500);
    }

    #[test]
    fn test_hall_box_arch_door_never_sealed_by_jetty_porch_or_elevation() {
        for door_side in ["north", "south", "east", "west"] {
            for jetty in [false, true] {
                for porch_side in ["none", "south"] {
                    for base_y in [64i32, 65i32] {
                        let mut w = test_world();
                        op_sculpt_terrain(
                            &mut w,
                            &json!({
                                "cx": 0, "cz": 0, "rx": 24, "rz": 24,
                                "profile": "flat", "base_y": 63
                            }),
                        );
                        op_build_structure(
                            &mut w,
                            &json!({
                                "kind": "hall_box",
                                "cx": 0, "y": base_y, "cz": 0,
                                "w": 13, "h": 10, "d": 11,
                                "wall": "stone_bricks",
                                "trim": "deepslate_bricks",
                                "door_side": door_side,
                                "arch_door": "semicircle",
                                "jetty": jetty,
                                "porch_side": porch_side,
                                "detail_level": "high"
                            }),
                        )
                        .expect("hall_box build");

                        let audit = crate::weak_mode::run_craft_audit(&w, &json!({})).unwrap();
                        let has_sealed = audit["blocking_defects"]
                            .as_array()
                            .map(|arr| {
                                arr.iter().any(|d| {
                                    d["code"].as_str() == Some("UNREACHABLE_SEALED_INTERIOR")
                                })
                            })
                            .unwrap_or(false);
                        assert!(
                            !has_sealed,
                            "hall_box(y={base_y}, door_side={door_side}, jetty={jetty}, porch_side={porch_side}) must NEVER produce UNREACHABLE_SEALED_INTERIOR: {}",
                            audit["blocking_defects"]
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn test_known_args_covers_every_valid_build_structure_kind() {
        for &kind in VALID_BUILD_STRUCTURE_KINDS {
            let known = known_args_for_structure_kind(kind);
            assert!(
                !known.is_empty(),
                "VALID_BUILD_STRUCTURE_KINDS entry '{}' MUST have explicit known_args_for_structure_kind coverage",
                kind
            );
        }
    }

    #[test]
    fn test_build_structure_east_asian_roof_wd_aliases_and_ignored_args() {
        // 1. Passing `w`/`d`/`h` to `east_asian_roof` MUST map cleanly to `rx=w/2`, `rz=d/2`, `height=h`
        //    instead of silently falling back to a monstrous 52x40 (`rx=24, rz=18`) roof!
        let mut w = test_world();
        let (dirty, report) = op_build_structure_with_report(
            &mut w,
            &json!({
                "kind": "east_asian_roof",
                "cx": 0, "y": 74, "cz": 0,
                "w": 14, "d": 12, "h": 6
            }),
        )
        .expect("east_asian_roof with w/d/h aliases");
        assert!(!dirty.is_empty());
        let rep = report.expect("east_asian_roof returns report");
        assert!(
            rep.get("ignored_args").is_none(),
            "Valid w/d/h aliases should NOT be flagged as ignored_args: {}",
            rep
        );
        let aliases = rep["aliased_args"]
            .as_object()
            .expect("aliased_args should record w/d/h -> rx/rz/height");
        assert!(aliases.contains_key("w"));
        assert!(aliases.contains_key("d"));
        assert!(aliases.contains_key("h"));
        let bounds = w.occupied_bounds().expect("roof bounds");
        let span_x = bounds[3] - bounds[0] + 1;
        let span_z = bounds[5] - bounds[2] + 1;
        assert!(
            span_x <= 24 && span_z <= 22,
            "Aliased w=14, d=12 roof must stay compact (<=24x22), NOT default 52x40! Got {}x{} ({:?})",
            span_x,
            span_z,
            bounds
        );

        // 2. Truly unknown/misspelled args MUST be surfaced in `ignored_args` + `warnings`
        let mut w2 = test_world();
        let (_, rep2) = op_build_structure_with_report(
            &mut w2,
            &json!({
                "kind": "east_asian_roof",
                "cx": 0, "y": 74, "cz": 0,
                "rx": 8, "rz": 7,
                "w": 20,
                "eave_overhang": 3,
                "bogus_param": true
            }),
        )
        .expect("east_asian_roof with unknown args");
        let rep2 = rep2.expect("report with ignored_args");
        assert_eq!(
            rep2["ignored_args"],
            json!(["bogus_param", "eave_overhang", "w"]),
            "Unknown args and redundant overridden alias `w` must appear in ignored_args: {}",
            rep2
        );
        let warn_str = rep2["warnings"][0].as_str().unwrap_or("");
        assert!(warn_str.contains("bogus_param") && warn_str.contains("eave_overhang"));

        // 3. Typo suggestion on `hall_box` (`widht` -> did you mean 'w'?)
        let mut w3 = test_world();
        let (_, rep3) = op_build_structure_with_report(
            &mut w3,
            &json!({
                "kind": "hall_box",
                "cx": 0, "y": 64, "cz": 0,
                "w": 11, "h": 7, "d": 9,
                "widht": 15,
                "radius": 6
            }),
        )
        .expect("hall_box with typo args");
        let rep3 = rep3.expect("report with ignored_args");
        assert_eq!(rep3["ignored_args"], json!(["radius", "widht"]));
        let w3_warn = rep3["warnings"][0].as_str().unwrap_or("");
        assert!(
            w3_warn.contains("widht") && w3_warn.contains("did you mean"),
            "Expected typo suggestion in warning: {}",
            w3_warn
        );
    }
}
