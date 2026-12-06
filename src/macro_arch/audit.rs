use crate::color_gradient::rgb_to_lab;
use crate::world::World;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

// ============================================================================
// Pillar 4: Macro/Meso Large-Building Architectural Auditor (`audit_macro`)
// ============================================================================

/// Fast quantitative Macro/Meso architectural quality auditor for medium-to-massive buildings!
/// Checks:
/// 1. Relief-to-Width Ratio (`relief_depth / facade_width >= 3.5%` on >= 32-wide walls)
/// 2. Vertical Tripartite Hierarchy (Base 20% / Shaft 60% / Crown 20% contrast)
/// 3. Bay Repetition Monotony (catches robotic 2..4-block tile loops repeating >= 7x!)
/// 4. Fifth Facade Roof Richness (elevation tiers & material diversity from above)
/// 5. Void Ratio, Skyline Complexity & CIELAB Figure-Ground ΔE contrast against terrain!
pub fn run_macro_audit(world: &World, args: &Value) -> Result<Value, String> {
    let q = crate::text_vision::resolve_query_bounds(world, args)?;
    let [qx0, qy0, qz0, qx1, qy1, qz1] = q;

    // Auto-stride for huge bounds so audit runs in < 50ms even on 256x256 megastructures!
    let span_x = (qx1 - qx0 + 1).max(1);
    let span_z = (qz1 - qz0 + 1).max(1);
    let stride = if span_x.max(span_z) > 160 { 2 } else { 1 };

    // Scan tight occupied bounds & top heightmap
    let (mut ox0, mut oy0, mut oz0) = (i32::MAX, i32::MAX, i32::MAX);
    let (mut ox1, mut oy1, mut oz1) = (i32::MIN, i32::MIN, i32::MIN);
    let mut non_air = 0usize;
    let mut non_terrain_blocks = 0usize;
    let mut bld_rgb_sum = [0.0f64; 3];
    let mut ter_rgb_sum = [0.0f64; 3];
    let mut ter_cnt = 0usize;

    let mut top_y_map: HashMap<(i32, i32), (i32, u16)> = HashMap::new();
    let mut band_mats: [HashMap<u16, usize>; 3] = [HashMap::new(), HashMap::new(), HashMap::new()];
    let mut band_counts: [usize; 3] = [0, 0, 0];

    let mut z = qz0;
    while z <= qz1 {
        let mut x = qx0;
        while x <= qx1 {
            let mut top_here = i32::MIN;
            let mut top_id = 0u16;
            for y in qy0..=qy1 {
                let id = world.get_id(x, y, z);
                if id == 0 {
                    continue;
                }
                let vis = match world.palette.id_to_vis.get(id as usize) {
                    Some(v) => v,
                    None => continue,
                };
                if vis.is_water {
                    continue;
                }
                non_air += 1;
                ox0 = ox0.min(x);
                oy0 = oy0.min(y);
                oz0 = oz0.min(z);
                ox1 = ox1.max(x);
                oy1 = oy1.max(y);
                oz1 = oz1.max(z);
                if y > top_here {
                    top_here = y;
                    top_id = id;
                }
                let b = vis.base_name.as_str();
                if matches!(b, "grass_block" | "dirt" | "coarse_dirt" | "podzol" | "sand" | "red_sand" | "gravel" | "stone" | "deepslate" | "bedrock") {
                    ter_rgb_sum[0] += vis.rgb[0] as f64;
                    ter_rgb_sum[1] += vis.rgb[1] as f64;
                    ter_rgb_sum[2] += vis.rgb[2] as f64;
                    ter_cnt += 1;
                } else {
                    non_terrain_blocks += 1;
                    bld_rgb_sum[0] += vis.rgb[0] as f64;
                    bld_rgb_sum[1] += vis.rgb[1] as f64;
                    bld_rgb_sum[2] += vis.rgb[2] as f64;
                }
            }
            if top_here > i32::MIN {
                top_y_map.insert((x, z), (top_here, top_id));
            }
            x += stride;
        }
        z += stride;
    }

    if non_air == 0 {
        return Err("No non-air blocks found in query bounds for audit_macro".into());
    }

    let w = (ox1 - ox0 + 1).max(1);
    let h = (oy1 - oy0 + 1).max(1);
    let d = (oz1 - oz0 + 1).max(1);

    // 1. Vertical Tripartite Analysis (Base 20% / Shaft 60% / Crown 20%)
    let y_base_end = oy0 + ((h as f32 * 0.22).round() as i32).max(2);
    let y_shaft_end = oy0 + ((h as f32 * 0.80).round() as i32).max(y_base_end + 2);
    let mut z2 = oz0;
    while z2 <= oz1 {
        let mut x2 = ox0;
        while x2 <= ox1 {
            for y in oy0..=oy1 {
                let id = world.get_id(x2, y, z2);
                if id == 0 {
                    continue;
                }
                let band = if y < y_base_end { 0 } else if y < y_shaft_end { 1 } else { 2 };
                *band_mats[band].entry(id).or_insert(0) += 1;
                band_counts[band] += 1;
            }
            x2 += stride;
        }
        z2 += stride;
    }

    let top_set = |m: &HashMap<u16, usize>| -> HashSet<u16> {
        let mut v: Vec<(u16, usize)> = m.iter().map(|(&k, &c)| (k, c)).collect();
        v.sort_by_key(|b| std::cmp::Reverse(b.1));
        v.into_iter().take(4).map(|(k, _)| k).collect()
    };
    let s_base = top_set(&band_mats[0]);
    let s_shaft = top_set(&band_mats[1]);
    let s_crown = top_set(&band_mats[2]);
    let jaccard = |a: &HashSet<u16>, b: &HashSet<u16>| -> f32 {
        let uni = a.union(b).count();
        if uni == 0 { 1.0 } else { a.intersection(b).count() as f32 / uni as f32 }
    };
    let sim_bs = jaccard(&s_base, &s_shaft);
    let sim_sc = jaccard(&s_shaft, &s_crown);
    let has_tripartite = h < 18 || sim_bs < 0.85 || sim_sc < 0.85;

    // 2. 4-Facade Relief-to-Width Ratio (v1.0.10 Podium-Aware!) & Bay Repetition Monotony Check
    // Tall monumental podium buildings (e.g. Ming Drum Towers / City Gates / Classical Podium Temples)
    // feature an authentic clean battered masonry base under a richly articulated upper superstructure.
    // Probing BOTH the full wall band AND the upper superstructure band (`y >= oy0 + 34% * h`) prevents
    // false `SHALLOW_MACRO_RELIEF` penalties on 2M-block human masterpieces with monumental brick bases!
    let scan_y0 = oy0 + (h / 8).max(1);
    let scan_y1 = (oy0 + (h * 72) / 100).max(scan_y0 + 2).min(oy1);
    let upper_y0 = oy0 + (h * 34) / 100;
    let upper_y1 = (oy0 + (h * 84) / 100).max(upper_y0 + 2).min(oy1);
    let mut facade_reports: Vec<Value> = Vec::new();
    let mut shallow_facades: Vec<String> = Vec::new();
    let mut monotonous_facades: Vec<String> = Vec::new();

    for &(side_name, along_x, start_outer, dir_in) in &[
        ("north_-z", true, oz0, 1i32),
        ("south_+z", true, oz1, -1i32),
        ("west_-x", false, ox0, 1i32),
        ("east_+x", false, ox1, -1i32),
    ] {
        let f_width = if along_x { w } else { d };
        let max_probe = (if along_x { d } else { w }).min(24);
        let mut depths: Vec<i32> = Vec::new();
        let mut upper_depths: Vec<i32> = Vec::new();
        let mut col_sigs: Vec<u64> = Vec::new();

        let (u0, u1) = if along_x { (ox0, ox1) } else { (oz0, oz1) };
        for u in u0..=u1 {
            let mut col_h: u64 = 1469598103934665603;
            let mut y = scan_y0;
            while y <= scan_y1 {
                let mut found_d = -1i32;
                let mut found_id = 0u16;
                for step in 0..max_probe {
                    let p = start_outer + step * dir_in;
                    let (wx, wz) = if along_x { (u, p) } else { (p, u) };
                    let id = world.get_id(wx, y, wz);
                    if id != 0 {
                        found_d = step;
                        found_id = id;
                        break;
                    }
                }
                if found_d >= 0 {
                    depths.push(found_d);
                }
                col_h ^= ((found_d.max(0) as u64) << 16) ^ (found_id as u64);
                col_h = col_h.wrapping_mul(1099511628211);
                y += 2;
            }
            if h >= 36 {
                let mut yu = upper_y0;
                while yu <= upper_y1 {
                    for step in 0..max_probe {
                        let p = start_outer + step * dir_in;
                        let (wx, wz) = if along_x { (u, p) } else { (p, u) };
                        if world.get_id(wx, yu, wz) != 0 {
                            upper_depths.push(step);
                            break;
                        }
                    }
                    yu += 3;
                }
            }
            col_sigs.push(col_h);
        }

        // Compute 10th-to-90th percentile relief depth span (immune to single outlier spikes!)
        let pct_span = |mut v: Vec<i32>| -> (f32, f32) {
            if v.len() >= 10 {
                v.sort_unstable();
                let p10 = v[v.len() / 10];
                let p90 = v[(v.len() * 90) / 100];
                let sp = (p90 - p10) as f32;
                (sp, (sp / (f_width as f32).max(1.0)) * 100.0)
            } else {
                (0.0, 0.0)
            }
        };
        let (full_sp, full_pct) = pct_span(depths);
        let (up_sp, up_pct) = pct_span(upper_depths);
        let (relief_span, relief_ratio_pct) = if up_sp > full_sp {
            (up_sp, up_pct)
        } else {
            (full_sp, full_pct)
        };

        // Detect longest consecutive periodic repetition of 2..4-block tile slices
        let mut max_repeat_runs = 1usize;
        let mut best_period = 0usize;
        if col_sigs.len() >= 16 {
            for period in 2..=4usize {
                let mut run = 1usize;
                let mut i = period;
                while i < col_sigs.len() {
                    if col_sigs[i] == col_sigs[i - period] {
                        run += 1;
                    } else {
                        let cycles = run / period;
                        if cycles > max_repeat_runs {
                            max_repeat_runs = cycles;
                            best_period = period;
                        }
                        run = 1;
                    }
                    i += 1;
                }
                let cycles = run / period;
                if cycles > max_repeat_runs {
                    max_repeat_runs = cycles;
                    best_period = period;
                }
            }
        }

        let mut flags: Vec<&'static str> = Vec::new();
        if f_width >= 30 && (relief_span < 2.0 || relief_ratio_pct < 3.5) {
            flags.push("SHALLOW_MACRO_RELIEF");
            shallow_facades.push(side_name.to_string());
        }
        if f_width >= 28 && max_repeat_runs >= 7 {
            flags.push("MONOTONOUS_WALL_GRID");
            monotonous_facades.push(side_name.to_string());
        }

        facade_reports.push(json!({
            "side": side_name,
            "width": f_width,
            "relief_span_p90_p10": (relief_span * 10.0).round() / 10.0,
            "relief_to_width_pct": (relief_ratio_pct * 10.0).round() / 10.0,
            "max_identical_tile_repeats": max_repeat_runs,
            "dominant_tile_period": best_period,
            "flags": flags
        }));
    }

    // 3. Fifth Facade (Top-Down Roof) Richness & Skyline Complexity
    let mut top_y_hist: HashMap<i32, usize> = HashMap::new();
    let mut top_mat_set: HashSet<u16> = HashSet::new();
    let roof_y_thresh = oy0 + (h * 45) / 100;
    let mut roof_cells = 0usize;
    for &(ty, tid) in top_y_map.values() {
        if ty >= roof_y_thresh {
            *top_y_hist.entry(ty).or_insert(0) += 1;
            top_mat_set.insert(tid);
            roof_cells += 1;
        }
    }
    let dominant_plane_pct = if roof_cells > 0 {
        let mx = top_y_hist.values().copied().max().unwrap_or(0);
        ((mx as f64 / roof_cells as f64) * 1000.0).round() / 10.0
    } else {
        100.0
    };
    let distinct_roof_tiers = top_y_hist.len();
    let flat_fifth_facade = roof_cells >= 80 && dominant_plane_pct > 75.0 && distinct_roof_tiers <= 3;

    // 4. Negative-Space Void Ratio inside occupied bbox
    let sampled_vol = ((w / stride).max(1) as f64) * ((d / stride).max(1) as f64) * (h as f64);
    let void_ratio_pct = (((1.0 - (non_air as f64 / sampled_vol.max(1.0))).clamp(0.0, 1.0)) * 1000.0).round() / 10.0;

    // 5. CIELAB Figure-Ground ΔE Color Contrast vs Surrounding Terrain
    let delta_e = if non_terrain_blocks > 0 && ter_cnt > 0 {
        let br = [
            (bld_rgb_sum[0] / (non_terrain_blocks as f64 * 255.0)) as f32,
            (bld_rgb_sum[1] / (non_terrain_blocks as f64 * 255.0)) as f32,
            (bld_rgb_sum[2] / (non_terrain_blocks as f64 * 255.0)) as f32,
        ];
        let tr = [
            (ter_rgb_sum[0] / (ter_cnt as f64 * 255.0)) as f32,
            (ter_rgb_sum[1] / (ter_cnt as f64 * 255.0)) as f32,
            (ter_rgb_sum[2] / (ter_cnt as f64 * 255.0)) as f32,
        ];
        let lb = rgb_to_lab(br);
        let lt = rgb_to_lab(tr);
        let de = ((lb[0] - lt[0]).powi(2) + (lb[1] - lt[1]).powi(2) + (lb[2] - lt[2]).powi(2)).sqrt();
        Some(((de * 10.0).round() / 10.0) as f64)
    } else {
        None
    };

    // Score (0..100) + Actionable Macro Fixes
    let mut score: i32 = 100;
    let mut fixes: Vec<Value> = Vec::new();
    if !shallow_facades.is_empty() {
        score -= (shallow_facades.len() as i32 * 10).min(28);
        fixes.push(json!({
            "severity": "error",
            "code": "SHALLOW_MACRO_RELIEF",
            "detail": format!("Wide facade(s) {:?} have shallow relief (<3.5% of width or <2 blocks) — rebuild with 4..7-block Giant-Order pilasters, recessed arches & projecting cornices", shallow_facades),
            "suggested_tool": "ouranix_build_structure(kind='cga_facade', relief_depth=5)"
        }));
    }
    if !has_tripartite {
        score -= 14;
        fixes.push(json!({
            "severity": "warn",
            "code": "MISSING_TRIPARTITE_HIERARCHY",
            "detail": format!("Tall volume (h={}) lacks distinct Base/Shaft/Crown stratification (base-shaft sim={:.2}, shaft-crown sim={:.2})", h, sim_bs, sim_sc),
            "suggested_tool": "ouranix_build_structure(kind='cga_facade') + ouranix_replace_blocks(macro_painting=true)"
        }));
    }
    if !monotonous_facades.is_empty() {
        score -= (monotonous_facades.len() as i32 * 8).min(20);
        fixes.push(json!({
            "severity": "warn",
            "code": "MONOTONOUS_WALL_GRID",
            "detail": format!("Facade(s) {:?} repeat an identical 2..4-block tile >=7 times in a row — break rhythm with A-B-C-B-A bays, focal portal, or corner pavilions", monotonous_facades),
            "suggested_tool": "ouranix_build_structure(kind='cga_facade', bay_rhythm='abcba')"
        }));
    }
    if flat_fifth_facade {
        score -= 14;
        fixes.push(json!({
            "severity": "warn",
            "code": "FLAT_FIFTH_FACADE",
            "detail": format!("{:.1}% of roof area lies on a single flat plane ({} height tiers) — add multi-wing intersecting pitched/curved roofs, dormers, towers, or stepped roof gardens", dominant_plane_pct, distinct_roof_tiers),
            "suggested_tool": "ouranix_build_structure(kind='multi_wing_roof', dormer_every=10)"
        }));
    }
    if let Some(de) = delta_e
        && de < 12.0 {
            score -= 8;
            fixes.push(json!({
                "severity": "warn",
                "code": "LOW_FIGURE_GROUND_CONTRAST",
                "detail": format!("Building-vs-terrain CIELAB contrast ΔE={:.1} (<12.0) — silhouette blends into terrain; strengthen contrast or dark cornice trim", de),
                "suggested_tool": "ouranix_replace_blocks(gradient_mode='baked_ao', macro_painting=true)"
            }));
        }
    if void_ratio_pct < 18.0 && w.max(d) >= 24 {
        score -= 8;
        fixes.push(json!({
            "severity": "warn",
            "code": "OVER_SOLID_BLOCK_MASS",
            "detail": format!("Void ratio is only {:.1}% — add open courtyards, recessed loggias, arched porticos, or stepped setbacks for spatial breathing room", void_ratio_pct),
            "suggested_tool": "ouranix_build_structure(kind='macro_massing')"
        }));
    }

    // 6. v1.0.10 Auto-Embedded Airtightness / Leak Audit (`audit_enclosure`)!
    // Prevents any leaky build (roof pinholes, eave-overhang gaps, wall-ceiling slits) from scoring a false S!
    let include_enclosure = args.get("include_enclosure").and_then(|v| v.as_bool()).unwrap_or(true);
    let enclosure_opt = if include_enclosure {
        crate::enclosure::run_enclosure_audit(world, &json!({ "bounds": [ox0, oy0, oz0, ox1, oy1, oz1] })).ok()
    } else {
        None
    };
    if let Some(ref enc) = enclosure_opt {
        let enc_leaks = enc.get("total_leaks").and_then(|v| v.as_u64()).unwrap_or(0) as i32;
        let roof_pin = enc.get("roof_pinhole_leaks").and_then(|v| v.as_u64()).unwrap_or(0);
        let eave_gap = enc.get("eave_overhang_gaps").and_then(|v| v.as_u64()).unwrap_or(0);
        let wall_seam = enc.get("wall_ceiling_seams").and_then(|v| v.as_u64()).unwrap_or(0);
        if roof_pin > 0 || eave_gap > 0 || wall_seam > 0 {
            let pen = (6 + enc_leaks / 12).min(24);
            score -= pen;
            if let Some(efixes) = enc.get("fixes").and_then(|v| v.as_array()) {
                for ef in efixes {
                    fixes.push(ef.clone());
                }
            }
        }
    }

    score = score.clamp(0, 100);
    let grade = match score {
        90..=100 => "S",
        80..=89 => "A",
        65..=79 => "B",
        50..=64 => "C",
        _ => "D",
    };

    Ok(json!({
        "mode": "audit_macro",
        "bounds": [ox0, oy0, oz0, ox1, oy1, oz1],
        "dimensions": [w, h, d],
        "stride": stride,
        "macro_score": score,
        "macro_grade": grade,
        "vertical_tripartite": {
            "passed": has_tripartite,
            "base_shaft_similarity": (sim_bs * 100.0).round() / 100.0,
            "shaft_crown_similarity": (sim_sc * 100.0).round() / 100.0,
            "band_y_splits": [oy0, y_base_end, y_shaft_end, oy1]
        },
        "fifth_facade": {
            "passed": !flat_fifth_facade,
            "dominant_plane_pct": dominant_plane_pct,
            "distinct_roof_tiers": distinct_roof_tiers,
            "roof_material_variety": top_mat_set.len()
        },
        "void_ratio_pct": void_ratio_pct,
        "figure_ground_delta_e": delta_e,
        "macro_facades": facade_reports,
        "enclosure_audit": enclosure_opt,
        "fixes": fixes
    }))
}

