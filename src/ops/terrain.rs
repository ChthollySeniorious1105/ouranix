use super::{fbm2, hash2, j_bool, j_f32, j_i32, j_str, ridged2, smoothstep, value_noise2};
use crate::world::World;
use serde_json::Value;
use std::collections::HashSet;
use std::f32::consts::PI;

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
    let (mut min_h, mut max_h) = (f32::INFINITY, f32::NEG_INFINITY);
    for &h in heights_in {
        min_h = min_h.min(h);
        max_h = max_h.max(h);
    }
    let relief = (max_h - min_h).max(1.0);
    let area = (w_span * d_span).max(1) as f32;
    let str_c = strength.clamp(0.15, 3.0);
    // Scale erosion intensity proportionally to actual terrain relief AND damp excess droplet
    // density so gentle hills (peak_height 8-15) carve natural rills instead of being erased!
    let relief_scale = (relief / 48.0).clamp(0.18, 1.0);
    let density_damp = (1.8 / (droplets as f32 / area).max(1.8)).sqrt();
    let eff_str = (str_c * relief_scale * density_damp).clamp(0.08, 3.0);
    let inertia = 0.10f32;
    let cap_mul = 5.5f32 * eff_str;
    let erode_sp = 0.34f32 * eff_str;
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
            let max_step = (0.24 * eff_str).clamp(0.04, 0.40);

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
    let max_cut = (16.0 * str_c).min((relief * 0.35 * str_c.min(1.5)).max(1.5));
    let max_fill = (6.0 * str_c).min((relief * 0.22 * str_c.min(1.5)).max(1.0));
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
    let water_y = j_i32(
        args,
        "water_y",
        if is_hill_like { eff_base_y } else { base_y },
    );
    // Low gentle hills, mounds, flats, and sub-40-block rises must NOT receive alpine snow caps by
    // default — only place snow when the caller explicitly passes `snow_y` or builds a tall alpine peak.
    let default_snow_y = if is_hill_like
        || matches!(profile.as_str(), "flat" | "flatten_plaza")
        || eff_peak_h < 40
    {
        world.max_y_limit + 128
    } else {
        (eff_base_y + (eff_peak_h * 65 / 100)).max(eff_base_y + 32)
    };
    let snow_y = j_i32(args, "snow_y", default_snow_y);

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
                        // Domain-warped organic rolling hill profile (eliminates concentric wedding-cake rings)
                        let ws = ((rx.min(rz) as f32) * 0.55).max(10.0);
                        let ds = ((rx.min(rz) as f32) * 0.26).max(5.0);
                        let wx_f = wx as f32;
                        let wz_f = wz as f32;
                        let warp_x = (value_noise2(wx_f + 37.0, wz_f - 19.0, ws, seed + 41) - 0.5)
                            * 0.42
                            + (value_noise2(wx_f - 11.0, wz_f + 29.0, ds, seed + 59) - 0.5) * 0.18;
                        let warp_z = (value_noise2(wx_f - 23.0, wz_f + 43.0, ws, seed + 71) - 0.5)
                            * 0.42
                            + (value_noise2(wx_f + 17.0, wz_f - 31.0, ds, seed + 83) - 0.5) * 0.18;
                        let ex = nx + warp_x;
                        let ez = nz + warp_z;
                        let rx_rot = ex * 0.88 - ez * 0.47;
                        let rz_rot = ex * 0.47 + ez * 0.88;
                        let r_org = (rx_rot * rx_rot * 0.82 + rz_rot * rz_rot * 1.18).sqrt();
                        let env = 1.0 - smoothstep(0.08, 1.02, r_org);
                        let undul = 0.65 * value_noise2(wx_f, wz_f, ws, seed + 97)
                            + 0.35 * value_noise2(wx_f, wz_f, ds, seed + 113);
                        let hill_factor = (env * (0.72 + 0.42 * undul)).clamp(0.0, 1.08);
                        eff_base_y as f32 + hill_factor * eff_peak_h as f32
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
    let gully_rock_thresh = -(eff_peak_h as f32 * 0.14).clamp(0.85, 2.6);
    let scree_fill_thresh = (eff_peak_h as f32 * 0.08).clamp(0.65, 1.8);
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
                    if h >= snow_y && slope <= 3 && wear_v > gully_rock_thresh {
                        id_snow
                    } else if (profile == "archipelago" && h <= water_y + 2) || h < water_y {
                        id_sand
                    } else if wear_v < gully_rock_thresh
                        && (slope >= 2 || wear_v < gully_rock_thresh * 1.6)
                    {
                        // Carved hydraulic gully exposed rock strata!
                        if (h + (wx ^ wz)).rem_euclid(5) == 0 {
                            id_tuff
                        } else if slope >= 2 {
                            id_cliff
                        } else {
                            id_rock
                        }
                    } else if wear_v > scree_fill_thresh && slope <= 2 {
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
                } else if y >= h - 3 && slope <= 2 && h > water_y && wear_v > gully_rock_thresh {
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
