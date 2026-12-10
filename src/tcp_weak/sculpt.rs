use super::*;

pub(super) fn det_hash_f32(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x.wrapping_mul(374761393) as u32)
        ^ (y.wrapping_mul(668265263) as u32)
        ^ (z.wrapping_mul(2147483647) as u32)
        ^ seed.wrapping_mul(1664525);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h ^= h >> 16;
    (h & 0x00FF_FFFF) as f32 / 16777216.0
}

pub(super) fn eval_bezier_2d(pts: &[[f32; 2]], t: f32) -> [f32; 2] {
    let mut tmp: Vec<[f32; 2]> = pts.to_vec();
    while tmp.len() > 1 {
        let mut next = Vec::with_capacity(tmp.len() - 1);
        for i in 0..(tmp.len() - 1) {
            next.push([
                tmp[i][0] + (tmp[i + 1][0] - tmp[i][0]) * t,
                tmp[i][1] + (tmp[i + 1][1] - tmp[i][1]) * t,
            ]);
        }
        tmp = next;
    }
    tmp[0]
}

pub(super) fn is_carvable_terrain_or_nature(bn: &str) -> bool {
    matches!(
        bn,
        "air"
            | "grass_block"
            | "dirt"
            | "coarse_dirt"
            | "rooted_dirt"
            | "podzol"
            | "mycelium"
            | "mud"
            | "muddy_mangrove_roots"
            | "sand"
            | "red_sand"
            | "gravel"
            | "clay"
            | "stone"
            | "andesite"
            | "diorite"
            | "granite"
            | "tuff"
            | "deepslate"
            | "moss_block"
            | "moss_carpet"
            | "snow"
            | "snow_block"
            | "water"
            | "short_grass"
            | "tall_grass"
            | "fern"
            | "large_fern"
            | "dandelion"
            | "poppy"
            | "azure_bluet"
            | "oxeye_daisy"
            | "cornflower"
            | "lily_of_the_valley"
            | "sugar_cane"
            | "lily_pad"
            | "seagrass"
            | "dirt_path"
    )
}

pub(super) fn is_arch_wall_block(bn: &str) -> bool {
    !is_carvable_terrain_or_nature(bn)
        && !bn.ends_with("_leaves")
        && !bn.ends_with("_sapling")
        && !bn.contains("water")
        && !bn.contains("lava")
        && !bn.ends_with("_door")
        && !bn.ends_with("_gate")
        && !bn.ends_with("_trapdoor")
        && !bn.ends_with("_stairs")
        && !bn.ends_with("_slab")
        && !bn.ends_with("_fence")
        && !bn.contains("lantern")
        && !bn.contains("torch")
        && !bn.contains("vine")
        && !bn.contains("glass")
}

/// Pure-Geometry Bézier Organic Stream / Canal / Pond Carver (ZERO hardcoded architectural styles!).
pub(super) fn run_tcp_sculpt_stream(
    state: &Arc<AppState>,
    wf: &Arc<crate::projects::WorkflowEntry>,
    args: &Value,
    part_id_req: Option<&str>,
) -> Result<(Option<PartRecord>, Value), String> {
    let raw_pts = args
        .get("points")
        .and_then(|v| v.as_array())
        .ok_or_else(|| {
            "sculpt_stream requires `points: [[x,z], ...]` with >= 2 control points.".to_string()
        })?;
    let mut pts: Vec<[f32; 2]> = Vec::new();
    for p in raw_pts {
        if let Some(arr) = p.as_array() {
            if arr.len() == 2 {
                pts.push([
                    arr[0].as_f64().unwrap_or(0.0) as f32,
                    arr[1].as_f64().unwrap_or(0.0) as f32,
                ]);
            } else if arr.len() >= 3 {
                pts.push([
                    arr[0].as_f64().unwrap_or(0.0) as f32,
                    arr[2].as_f64().unwrap_or(0.0) as f32,
                ]);
            }
        }
    }
    if pts.len() < 2 {
        return Err("sculpt_stream requires at least 2 control points.".to_string());
    }

    let half_w =
        (args.get("width").and_then(|v| v.as_f64()).unwrap_or(3.6) as f32 * 0.5).clamp(1.2, 8.0);
    let depth = (args.get("depth").and_then(|v| v.as_i64()).unwrap_or(2) as i32).clamp(1, 5);
    let seed = args.get("seed").and_then(|v| v.as_u64()).unwrap_or(1337) as u32;
    let stepping_stones = args
        .get("stepping_stones")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let step_block_s = args
        .get("stepping_block")
        .and_then(|v| v.as_str())
        .unwrap_or("cobblestone_slab[type=bottom]");

    let parse_str_list = |key: &str, defs: &[&str]| -> Vec<String> {
        args.get(key)
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(|s| s.to_string()))
                    .collect::<Vec<_>>()
            })
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| defs.iter().map(|s| s.to_string()).collect())
    };
    let bed_names = parse_str_list("bed_blocks", &["gravel", "clay", "mud"]);
    let shallow_bed_names = parse_str_list("shallow_bed_blocks", &["sand", "gravel", "clay"]);
    let bank_names = parse_str_list("bank_blocks", &["sand", "gravel", "mud", "moss_block"]);
    let transition_names = parse_str_list(
        "transition_blocks",
        &["coarse_dirt", "moss_block", "gravel", "sand"],
    );
    let rock_names = parse_str_list(
        "rock_blocks",
        &["mossy_cobblestone", "andesite", "cobblestone"],
    );
    let flora_names = parse_str_list("flora_blocks", &["sugar_cane", "lily_pad", "fern"]);

    let mut total_len = 0.0f32;
    for i in 0..(pts.len() - 1) {
        total_len += (pts[i + 1][0] - pts[i][0]).hypot(pts[i + 1][1] - pts[i][1]);
    }
    let samples = ((total_len * 3.0).ceil() as usize).clamp(24, 360);
    let mut curve_pts: Vec<[f32; 2]> = Vec::with_capacity(samples + 1);
    let (mut min_x, mut max_x) = (f32::MAX, f32::MIN);
    let (mut min_z, mut max_z) = (f32::MAX, f32::MIN);
    for i in 0..=samples {
        let t = i as f32 / samples as f32;
        let p = eval_bezier_2d(&pts, t);
        min_x = min_x.min(p[0]);
        max_x = max_x.max(p[0]);
        min_z = min_z.min(p[1]);
        max_z = max_z.max(p[1]);
        curve_pts.push(p);
    }

    let (
        dirty,
        part_rec,
        water_voxels,
        shallow_shelf_voxels,
        bank_voxels,
        transition_voxels,
        flora_voxels,
        water_y,
    ) = {
        let mut w = wf.world.write();
        // Pick water_y cleanly as min terrain surface along the curve (so water sits naturally IN the terrain, never buried!)
        let mut min_curve_surf = i32::MAX;
        for idx in (0..curve_pts.len()).step_by((curve_pts.len() / 12).max(1)) {
            let p = curve_pts[idx];
            let sy = w.surface_y(p[0].round() as i32, p[1].round() as i32, None);
            if sy > w.min_y_limit + 4 {
                min_curve_surf = min_curve_surf.min(sy);
            }
        }
        let detected_surf = if min_curve_surf < i32::MAX {
            min_curve_surf
        } else {
            let mid = curve_pts[curve_pts.len() / 2];
            w.surface_y(mid[0].round() as i32, mid[1].round() as i32, None)
        };
        let water_y = args
            .get("water_y")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32)
            .unwrap_or(detected_surf - 1);

        let id_water = w.palette.get_or_insert("water");
        let id_step = w.palette.get_or_insert(step_block_s);
        let id_subbed = w.palette.get_or_insert("stone");
        let bed_ids: Vec<u16> = bed_names
            .iter()
            .map(|s| w.palette.get_or_insert(s))
            .collect();
        let shallow_bed_ids: Vec<u16> = shallow_bed_names
            .iter()
            .map(|s| w.palette.get_or_insert(s))
            .collect();
        let bank_ids: Vec<u16> = bank_names
            .iter()
            .map(|s| w.palette.get_or_insert(s))
            .collect();
        let transition_ids: Vec<u16> = transition_names
            .iter()
            .map(|s| w.palette.get_or_insert(s))
            .collect();
        let rock_ids: Vec<u16> = rock_names
            .iter()
            .map(|s| w.palette.get_or_insert(s))
            .collect();

        w.begin_tx("tcp:sculpt_stream", false);
        let pad = (half_w + 4.0).ceil() as i32;
        let x0 = min_x.floor() as i32 - pad;
        let x1 = max_x.ceil() as i32 + pad;
        let z0 = min_z.floor() as i32 - pad;
        let z1 = max_z.ceil() as i32 + pad;

        let mut water_cnt = 0usize;
        let mut shallow_cnt = 0usize;
        let mut bank_cnt = 0usize;
        let mut trans_cnt = 0usize;
        let mut flora_cnt = 0usize;
        let mut water_cols: Vec<(i32, i32)> = Vec::new();
        let mut bank_cols: Vec<(i32, i32)> = Vec::new();

        for x in x0..=x1 {
            for z in z0..=z1 {
                let mut best_d2 = f32::MAX;
                for p in &curve_pts {
                    let dx = x as f32 - p[0];
                    let dz = z as f32 - p[1];
                    let d2 = dx * dx + dz * dz;
                    if d2 < best_d2 {
                        best_d2 = d2;
                    }
                }
                let dist = best_d2.sqrt();
                // Low-frequency shoreline meander wobble (coherent 3-block patches instead of 1-block jagged sawtooth)
                let patch_n = det_hash_f32(x.div_euclid(3), 0, z.div_euclid(3), seed);
                let fine_n = det_hash_f32(x, 0, z, seed ^ 0x1357_9BDF);
                let wobble = (patch_n - 0.5) * 0.95 + (fine_n - 0.5) * 0.35;
                let eff_w = (half_w + wobble).max(1.2);
                if dist > eff_w + 3.0 {
                    continue;
                }
                let local_surf = w.surface_y(x, z, None).max(water_y + 1);
                // Protect non-terrain architecture (bridges, walls, piers) from being carved!
                let mut has_arch = false;
                for yy in (water_y - depth)..=(local_surf + 2) {
                    let id = w.get_id(x, yy, z);
                    if id != 0
                        && !is_carvable_terrain_or_nature(w.palette.vis(id).base_name.as_str())
                    {
                        has_arch = true;
                        break;
                    }
                }
                if has_arch {
                    continue;
                }

                let hval = det_hash_f32(x, water_y, z, seed ^ 0x9E37_79B9);
                let ribbon_n = det_hash_f32(
                    x.div_euclid(3),
                    water_y,
                    z.div_euclid(3),
                    seed ^ 0x4F1B_BCDC,
                );
                if dist <= eff_w {
                    // Two-tier depth: deeper center channel (<= 58% radius) + sunlit 1-block shallow littoral shelf
                    let is_shallow_shelf = depth >= 2 && dist > eff_w * 0.58;
                    let local_depth = if is_shallow_shelf {
                        1
                    } else {
                        (((1.0 - (dist / eff_w).powi(2)).sqrt() * depth as f32).round() as i32)
                            .clamp(1, depth)
                    };
                    let bed_y = water_y - local_depth;
                    let bed_id = if is_shallow_shelf {
                        shallow_cnt += 1;
                        shallow_bed_ids[(ribbon_n * shallow_bed_ids.len() as f32) as usize
                            % shallow_bed_ids.len()]
                    } else {
                        bed_ids[(ribbon_n * bed_ids.len() as f32) as usize % bed_ids.len()]
                    };
                    if w.get_id(x, bed_y - 1, z) == 0 {
                        w.set_id(x, bed_y - 1, z, id_subbed);
                    }
                    w.set_id(x, bed_y, z, bed_id);
                    for yy in (bed_y + 1)..=water_y {
                        w.set_id(x, yy, z, id_water);
                        water_cnt += 1;
                    }
                    // Carve open sky valley all the way through gentle hill slopes above water_y!
                    for yy in (water_y + 1)..=(local_surf + 2) {
                        let cur = w.get_id(x, yy, z);
                        if cur != 0
                            && is_carvable_terrain_or_nature(w.palette.vis(cur).base_name.as_str())
                        {
                            w.set_id(x, yy, z, 0);
                        }
                    }
                    water_cols.push((x, z));
                } else if dist <= eff_w + 1.45 {
                    // Inner wet shoreline band (sand / gravel / mud / moss) in coherent low-frequency patches
                    let bank_top = water_y
                        + if dist > eff_w + 1.05 && local_surf > water_y + 1 {
                            1
                        } else {
                            0
                        };
                    let bank_id =
                        bank_ids[(ribbon_n * bank_ids.len() as f32) as usize % bank_ids.len()];
                    if w.get_id(x, water_y - 2, z) == 0 {
                        w.set_id(x, water_y - 2, z, id_subbed);
                    }
                    for yy in (water_y - 1)..=bank_top {
                        w.set_id(x, yy, z, bank_id);
                    }
                    for yy in (bank_top + 1)..=(local_surf + 2) {
                        let cur = w.get_id(x, yy, z);
                        if cur != 0
                            && is_carvable_terrain_or_nature(w.palette.vis(cur).base_name.as_str())
                        {
                            w.set_id(x, yy, z, 0);
                        }
                    }
                    // Clustered shoreline boulder outcrops (~8% on coarse noise peaks)
                    if ribbon_n > 0.78 && hval > 0.72 && w.get_id(x, bank_top + 1, z) == 0 {
                        let rk = rock_ids[(det_hash_f32(x, 1, z, seed) * rock_ids.len() as f32)
                            as usize
                            % rock_ids.len()];
                        w.set_id(x, bank_top + 1, z, rk);
                    }
                    bank_cnt += 1;
                    if bank_top == water_y {
                        bank_cols.push((x, z));
                    }
                } else if dist <= eff_w + 2.75 {
                    // Outer feathered transition band (coarse_dirt / moss / gravel / sand -> surrounding grass)
                    let frac = ((dist - (eff_w + 1.45)) / 1.30).clamp(0.0, 1.0);
                    let keep_prob = (0.78 - frac * 0.58) * (0.65 + 0.55 * ribbon_n);
                    if hval < keep_prob {
                        let trans_y = w.surface_y(x, z, None).clamp(water_y, local_surf);
                        let cur = w.get_id(x, trans_y, z);
                        if cur != 0
                            && is_carvable_terrain_or_nature(w.palette.vis(cur).base_name.as_str())
                        {
                            let tid = transition_ids[(ribbon_n * transition_ids.len() as f32)
                                as usize
                                % transition_ids.len()];
                            w.set_id(x, trans_y, z, tid);
                            trans_cnt += 1;
                        }
                    }
                }
            }
        }

        // Clustered riparian flora (reeds & lilies grouped in natural clumps with open breathing space!)
        let has_cane = flora_names.iter().any(|s| s.contains("sugar_cane"));
        let has_lily = flora_names.iter().any(|s| s.contains("lily_pad"));
        let id_cane = if has_cane {
            Some(w.palette.get_or_insert("sugar_cane"))
        } else {
            None
        };
        let id_lily = if has_lily {
            Some(w.palette.get_or_insert("lily_pad"))
        } else {
            None
        };
        let bank_flora_ids: Vec<u16> = flora_names
            .iter()
            .filter(|s| !s.contains("sugar_cane") && !s.contains("lily_pad"))
            .map(|s| w.palette.get_or_insert(s))
            .collect();

        for &(x, z) in &bank_cols {
            if w.get_id(x, water_y + 1, z) != 0 {
                continue;
            }
            let clump = det_hash_f32(x.div_euclid(4), 7, z.div_euclid(4), seed ^ 0x517C_C1B7);
            let r = det_hash_f32(x, 7, z, seed ^ 0x517C_C1B7);
            let adj_water = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .any(|&(dx, dz)| w.get_id(x + dx, water_y, z + dz) == id_water);
            if adj_water && clump < 0.28 && r < 0.55 {
                if let Some(cid) = id_cane {
                    let ch = if r < 0.20 { 3 } else { 2 };
                    for dy in 1..=ch {
                        if w.get_id(x, water_y + dy, z) == 0 {
                            w.set_id(x, water_y + dy, z, cid);
                            flora_cnt += 1;
                        }
                    }
                }
            } else if !bank_flora_ids.is_empty() && clump > 0.68 && r < 0.45 {
                let fid = bank_flora_ids[((r * 100.0) as usize) % bank_flora_ids.len()];
                w.set_id(x, water_y + 1, z, fid);
                flora_cnt += 1;
            }
        }

        if let Some(lid) = id_lily {
            for &(x, z) in &water_cols {
                let clump = det_hash_f32(x.div_euclid(4), 11, z.div_euclid(4), seed);
                let r = det_hash_f32(x, 11, z, seed);
                if clump < 0.20 && r < 0.32 && w.get_id(x, water_y + 1, z) == 0 {
                    w.set_id(x, water_y + 1, z, lid);
                    flora_cnt += 1;
                }
            }
        }

        if stepping_stones && curve_pts.len() > 8 {
            let mid_p = curve_pts[curve_pts.len() / 2];
            let next_p = curve_pts[(curve_pts.len() / 2 + 2).min(curve_pts.len() - 1)];
            let tx = next_p[0] - mid_p[0];
            let tz = next_p[1] - mid_p[1];
            let tl = tx.hypot(tz).max(1e-4);
            let (nx, nz) = (-tz / tl, tx / tl);
            let span = (half_w + 1.5).ceil() as i32;
            for step in -span..=span {
                if step % 2 == 0 {
                    let sx = (mid_p[0] + nx * step as f32).round() as i32;
                    let sz = (mid_p[1] + nz * step as f32).round() as i32;
                    if w.get_id(sx, water_y, sz) == id_water {
                        w.set_id(sx, water_y, sz, bed_ids[0]);
                        w.set_id(sx, water_y + 1, sz, id_step);
                    }
                }
            }
        }

        let dirty = w.commit_tx();
        state
            .weak_ledger
            .mark_stage(&w, &wf.id, "S5_landscape_life");
        let rec = w.last_tx_bounds.map(|b| {
            state.tcp_part_ledger.record_part(
                &wf.id,
                w.uid,
                PartRecordSpec {
                    explicit_id: part_id_req,
                    op: "sculpt_stream",
                    kind: "stream",
                    bounds: b,
                    blocks: w.last_tx_blocks,
                    revision: w.revision,
                },
            )
        });
        (
            dirty,
            rec,
            water_cnt,
            shallow_cnt,
            bank_cnt,
            trans_cnt,
            flora_cnt,
            water_y,
        )
    };

    if !dirty.is_empty() {
        broadcast_workflow_dirty(state, wf, dirty, "tcp:sculpt_stream");
    }
    Ok((
        part_rec,
        json!({
            "water_y": water_y,
            "water_voxels": water_voxels,
            "shallow_shelf_voxels": shallow_shelf_voxels,
            "bank_voxels": bank_voxels,
            "transition_voxels": transition_voxels,
            "flora_voxels": flora_voxels,
        }),
    ))
}

/// Pure-Geometry Architectural Edge-Softener (ZERO hardcoded styles/palettes!).
/// Scans exterior concave corners & wall-ground junctions inside `bounds` and organically tucks
/// model-supplied foliage, groundcover, accents, and hanging vines while keeping doorways clear.
pub(super) fn run_tcp_soften_edges(
    state: &Arc<AppState>,
    wf: &Arc<crate::projects::WorkflowEntry>,
    args: &Value,
    part_id_req: Option<&str>,
) -> Result<(Option<PartRecord>, Value), String> {
    let density =
        (args.get("density").and_then(|v| v.as_f64()).unwrap_or(0.45) as f32).clamp(0.05, 1.0);
    let seed = args.get("seed").and_then(|v| v.as_u64()).unwrap_or(4242) as u32;

    let parse_str_list = |key: &str, defs: &[&str]| -> Vec<String> {
        args.get(key)
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(|s| s.to_string()))
                    .collect::<Vec<_>>()
            })
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| defs.iter().map(|s| s.to_string()).collect())
    };
    let foliage_names = parse_str_list(
        "foliage",
        &["oak_leaves[persistent=true]", "moss_carpet", "fern"],
    );
    let accent_names = parse_str_list("accents", &[]);
    let vine_name_opt = args
        .get("vines")
        .and_then(|v| v.as_str())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty());

    let (
        dirty,
        part_rec,
        junctions,
        foliage_cnt,
        accent_cnt,
        vine_cnt,
        clusters_created,
        whitespace_pct,
    ) = {
        let mut w = wf.world.write();
        let bounds = crate::text_vision::resolve_query_bounds(&w, args)?;
        let [x0, y0, z0, x1, y1, z1] = bounds;

        let shrub_ids: Vec<u16> = foliage_names
            .iter()
            .filter(|s| {
                s.contains("leaves")
                    || s.contains("azalea")
                    || s.contains("moss_block")
                    || s.contains("bush")
            })
            .map(|s| w.palette.get_or_insert(s))
            .collect();
        let ground_ids: Vec<u16> = foliage_names
            .iter()
            .filter(|s| !s.contains("leaves") || s.contains("carpet"))
            .map(|s| w.palette.get_or_insert(s))
            .collect();
        let all_fol_ids: Vec<u16> = foliage_names
            .iter()
            .map(|s| w.palette.get_or_insert(s))
            .collect();
        let accent_ids: Vec<u16> = accent_names
            .iter()
            .map(|s| w.palette.get_or_insert(s))
            .collect();
        let vine_id = vine_name_opt.map(|s| w.palette.get_or_insert(s));

        // Collect candidate exterior ground-to-wall junctions before mutating!
        let mut candidates: Vec<(i32, i32, i32, usize)> = Vec::new();
        for x in x0..=x1 {
            for z in z0..=z1 {
                for y in (y0 + 1)..=y1.min(y0 + 24) {
                    if w.get_id(x, y, z) != 0 {
                        continue;
                    }
                    let below = w.get_id(x, y - 1, z);
                    if below == 0 {
                        continue;
                    }
                    let below_bn = w.palette.vis(below).base_name.as_str();
                    if !matches!(
                        below_bn,
                        "grass_block"
                            | "dirt"
                            | "coarse_dirt"
                            | "podzol"
                            | "moss_block"
                            | "sand"
                            | "red_sand"
                            | "stone"
                            | "cobblestone"
                            | "gravel"
                            | "andesite"
                            | "snow_block"
                            | "mud"
                    ) {
                        continue;
                    }
                    // Require sky visibility above so we never stuff bushes inside rooms!
                    let mut sky_clear = true;
                    for yy in (y + 1)..=(y + 5).min(y1) {
                        let aid = w.get_id(x, yy, z);
                        if aid != 0 && !w.palette.vis(aid).base_name.ends_with("_leaves") {
                            sky_clear = false;
                            break;
                        }
                    }
                    if !sky_clear {
                        continue;
                    }
                    // Count adjacent solid architectural wall blocks (y and y+1) & skip doorways!
                    let mut wall_adj = 0usize;
                    let mut near_opening = false;
                    for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let n0 = w.get_id(x + dx, y, z + dz);
                        let n1 = w.get_id(x + dx, y + 1, z + dz);
                        if n0 != 0 {
                            let bn0 = w.palette.vis(n0).base_name.as_str();
                            if bn0.ends_with("_door")
                                || bn0.ends_with("_stairs")
                                || bn0.ends_with("_gate")
                            {
                                near_opening = true;
                            } else if is_arch_wall_block(bn0)
                                && (n1 != 0
                                    && is_arch_wall_block(w.palette.vis(n1).base_name.as_str()))
                            {
                                wall_adj += 1;
                            }
                        } else if n1 == 0 {
                            // Check if adjacent to an archway/doorway gap flanked by walls
                            let fl = w.get_id(x + dx - dz, y, z + dz + dx);
                            let fr = w.get_id(x + dx + dz, y, z + dz - dx);
                            if fl != 0
                                && fr != 0
                                && is_arch_wall_block(w.palette.vis(fl).base_name.as_str())
                                && is_arch_wall_block(w.palette.vis(fr).base_name.as_str())
                            {
                                near_opening = true;
                            }
                        }
                    }
                    if wall_adj >= 1 && !near_opening {
                        candidates.push((x, y, z, wall_adj));
                    }
                    break;
                }
            }
        }

        w.begin_tx("tcp:soften_edges", false);
        let mut junc_cnt = 0usize;
        let mut fol_cnt = 0usize;
        let mut acc_cnt = 0usize;
        let mut vin_cnt = 0usize;

        // Poisson-spaced organic botanical clusters + deliberate open whitespace (typically 55-75% open breathing room)
        // Prefer concave corners (`wall_adj >= 2`) as cluster anchors, then grow core shrub + skirt groundcover!
        let total_candidates = candidates.len();
        let min_spacing = (6.2 - density * 3.0).clamp(2.8, 6.0);
        let min_spacing_sq = min_spacing * min_spacing;
        let mut anchor_order: Vec<usize> = (0..candidates.len()).collect();
        anchor_order.sort_by(|&a, &b| {
            let ca = candidates[a];
            let cb = candidates[b];
            cb.3.cmp(&ca.3).then_with(|| {
                let ha = det_hash_f32(ca.0, ca.1, ca.2, seed);
                let hb = det_hash_f32(cb.0, cb.1, cb.2, seed);
                ha.total_cmp(&hb)
            })
        });

        let mut anchors: Vec<(i32, i32, i32, usize, f32)> = Vec::new();
        for idx in anchor_order {
            let (ax, ay, az, aw) = candidates[idx];
            let far_enough = anchors.iter().all(|&(px, _, pz, _, _)| {
                let dx = (ax - px) as f32;
                let dz = (az - pz) as f32;
                dx * dx + dz * dz >= min_spacing_sq
            });
            if far_enough {
                let radius =
                    (1.5 + density * 1.4 + det_hash_f32(ax, 17, az, seed) * 0.9).clamp(1.4, 3.0);
                anchors.push((ax, ay, az, aw, radius));
            }
        }
        let cluster_cnt = anchors.len();

        for (x, y, z, wall_adj) in candidates {
            // Find nearest Poisson botanical cluster anchor
            let mut nearest_d = f32::MAX;
            let mut nearest_r = 0.0f32;
            let mut nearest_aw = 0usize;
            for &(ax, ay, az, aw, ar) in &anchors {
                if (y - ay).abs() > 2 {
                    continue;
                }
                let d = ((x - ax) as f32).hypot((z - az) as f32);
                if d < nearest_d {
                    nearest_d = d;
                    nearest_r = ar;
                    nearest_aw = aw;
                }
            }
            if nearest_d > nearest_r {
                continue;
            }
            let r2 = det_hash_f32(x, y + 3, z, seed ^ 0xA5A5_1234);
            // Soft outer skirt falloff so clusters read as organic clumps rather than circles
            if nearest_d > 1.15 && r2 > (0.85 - (nearest_d - 1.15) / nearest_r.max(1.0) * 0.55) {
                continue;
            }

            junc_cnt += 1;
            let is_core = nearest_d <= 1.05;
            if is_core && !accent_ids.is_empty() && (wall_adj >= 2 || nearest_aw >= 2) && r2 < 0.28
            {
                let aid = accent_ids[((r2 * 100.0) as usize) % accent_ids.len()];
                w.set_id(x, y, z, aid);
                acc_cnt += 1;
            } else if is_core && !shrub_ids.is_empty() {
                let sid = shrub_ids[((r2 * 100.0) as usize) % shrub_ids.len()];
                w.set_id(x, y, z, sid);
                fol_cnt += 1;
                if (wall_adj >= 2 || nearest_d < 0.1) && r2 < 0.52 && w.get_id(x, y + 1, z) == 0 {
                    w.set_id(x, y + 1, z, sid);
                    fol_cnt += 1;
                }
            } else if !ground_ids.is_empty() {
                let gid = ground_ids[((r2 * 100.0) as usize) % ground_ids.len()];
                w.set_id(x, y, z, gid);
                fol_cnt += 1;
            } else if !all_fol_ids.is_empty() {
                let fid = all_fol_ids[((r2 * 100.0) as usize) % all_fol_ids.len()];
                w.set_id(x, y, z, fid);
                fol_cnt += 1;
            }
        }
        let ws_pct = if total_candidates > 0 {
            (((total_candidates.saturating_sub(junc_cnt)) as f64 / total_candidates as f64)
                * 1000.0)
                .round()
                / 10.0
        } else {
            100.0
        };

        // Optional hanging vines draping 1-3 blocks beneath overhanging eaves
        if let Some(vid) = vine_id {
            for x in x0..=x1 {
                for z in z0..=z1 {
                    for y in (y0 + 5)..=y1 {
                        let id = w.get_id(x, y, z);
                        if id == 0 || !is_arch_wall_block(w.palette.vis(id).base_name.as_str()) {
                            continue;
                        }
                        if w.get_id(x, y - 1, z) == 0 && w.get_id(x, y - 2, z) == 0 {
                            let rv = det_hash_f32(x, y, z, seed ^ 0xBEEF_0042);
                            if rv < density * 0.14 {
                                let len = 1 + ((rv * 100.0) as i32 % 3);
                                for dy in 1..=len {
                                    if y - dy > y0 + 2 && w.get_id(x, y - dy, z) == 0 {
                                        w.set_id(x, y - dy, z, vid);
                                        vin_cnt += 1;
                                    } else {
                                        break;
                                    }
                                }
                            }
                            break;
                        }
                    }
                }
            }
        }

        let dirty = w.commit_tx();
        state
            .weak_ledger
            .mark_stage(&w, &wf.id, "S5_landscape_life");
        let rec = w.last_tx_bounds.map(|b| {
            state.tcp_part_ledger.record_part(
                &wf.id,
                w.uid,
                PartRecordSpec {
                    explicit_id: part_id_req,
                    op: "soften_edges",
                    kind: "edge_soften",
                    bounds: b,
                    blocks: w.last_tx_blocks,
                    revision: w.revision,
                },
            )
        });
        (
            dirty,
            rec,
            junc_cnt,
            fol_cnt,
            acc_cnt,
            vin_cnt,
            cluster_cnt,
            ws_pct,
        )
    };

    if !dirty.is_empty() {
        broadcast_workflow_dirty(state, wf, dirty, "tcp:soften_edges");
    }
    Ok((
        part_rec,
        json!({
            "junctions_softened": junctions,
            "foliage_placed": foliage_cnt,
            "accents_placed": accent_cnt,
            "vines_placed": vine_cnt,
            "clusters_created": clusters_created,
            "whitespace_pct": whitespace_pct,
        }),
    ))
}
