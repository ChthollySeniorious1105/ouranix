//! Roof silhouette/curvature, eave overhang projection, and structural rhythm/symmetry evaluators.

use super::{IntentLedger, estimate_principal_frame, is_arch_voxel};
use crate::palette::BlockShape;
use crate::world::World;
use std::collections::{HashMap, HashSet, VecDeque};

// ============================================================================
// 3. ROOF SILHOUETTE & CURVATURE (`举折`) SENSITIVITY EVALUATOR
// ============================================================================

#[derive(Debug, Clone)]
pub struct RoofSilhouetteReport {
    pub axis_score: f64,
    pub roof_cols: usize,
    pub rise_blocks: f64,
    pub concavity_ratio: f64,
    pub reversal_rate: f64,
    pub kink_energy: f64,
    pub roof_symmetry: f64,
    pub subblock_ratio: f64,
    pub detected_profile: String,
    pub eave_y: f64,
    pub ridge_y: f64,
    pub mean_pitch_deg: f64,
}

fn subvoxel_top_offset(shape: BlockShape, _spec: &str) -> f64 {
    match shape {
        BlockShape::SlabBottom => 0.5,
        BlockShape::SlabTop => 1.0,
        BlockShape::Stair { top, .. } => {
            if top {
                1.0
            } else {
                0.75
            }
        }
        BlockShape::Trapdoor { top, .. } => {
            if top {
                1.0
            } else {
                0.18
            }
        }
        BlockShape::Carpet | BlockShape::PressurePlate | BlockShape::Button { .. } => 0.18,
        BlockShape::WallPost | BlockShape::FencePost | BlockShape::FenceGate { .. } => 0.85,
        _ => 1.0,
    }
}

pub fn evaluate_roof_silhouette(
    world: &World,
    eff_bounds: [i32; 6],
    ground_y: i32,
    intent: Option<&IntentLedger>,
) -> RoofSilhouetteReport {
    let [x0, y0, z0, x1, y1, z1] = eff_bounds;
    let span_x = (x1 - x0 + 1).max(1);
    let span_y = (y1 - y0 + 1).max(1);
    let span_z = (z1 - z0 + 1).max(1);
    if span_y < 3 || span_x < 3 || span_z < 3 {
        return RoofSilhouetteReport {
            axis_score: 0.4,
            roof_cols: 0,
            rise_blocks: 0.0,
            concavity_ratio: 1.0,
            reversal_rate: 0.0,
            kink_energy: 0.0,
            roof_symmetry: 1.0,
            subblock_ratio: 0.0,
            detected_profile: "flat".to_string(),
            eave_y: y0 as f64,
            ridge_y: y1 as f64,
            mean_pitch_deg: 0.0,
        };
    }

    let roof_band_y = y0 + (span_y * 42 / 100).max(2);
    let step = ((span_x.max(span_z)) / 96).max(1);

    // Heightfield of upper roof band: (x, z) -> (effective_top_y, is_subblock)
    let mut hmap: HashMap<(i32, i32), (f64, bool)> = HashMap::new();
    let mut sub_cnt = 0usize;
    let mut h_min = f64::MAX;
    let mut h_max = f64::MIN;

    let mut z = z0;
    while z <= z1 {
        let mut x = x0;
        while x <= x1 {
            for y in (roof_band_y..=y1).rev() {
                let id = world.get_id(x, y, z);
                if !is_arch_voxel(world, x, y, z, id, ground_y) {
                    continue;
                }
                let vis = world.palette.vis(id);
                let top = y as f64 + subvoxel_top_offset(vis.shape, &vis.full_spec);
                let is_sub = vis.shape != BlockShape::FullCube;
                if is_sub {
                    sub_cnt += 1;
                }
                h_min = h_min.min(top);
                h_max = h_max.max(top);
                hmap.insert((x, z), (top, is_sub));
                break;
            }
            x += step;
        }
        z += step;
    }

    let roof_cols = hmap.len();
    if roof_cols < 12 {
        return RoofSilhouetteReport {
            axis_score: 0.35,
            roof_cols,
            rise_blocks: 0.0,
            concavity_ratio: 1.0,
            reversal_rate: 0.0,
            kink_energy: 0.0,
            roof_symmetry: 1.0,
            subblock_ratio: 0.0,
            detected_profile: "flat".to_string(),
            eave_y: if h_min.is_finite() { h_min } else { y0 as f64 },
            ridge_y: if h_max.is_finite() { h_max } else { y1 as f64 },
            mean_pitch_deg: 0.0,
        };
    }

    // Multi-source BFS inward distance from outer roof perimeter
    let mut dist: HashMap<(i32, i32), i32> = HashMap::with_capacity(roof_cols);
    let mut q: VecDeque<(i32, i32)> = VecDeque::new();
    for &(x, z) in hmap.keys() {
        let is_edge = !hmap.contains_key(&(x + step, z))
            || !hmap.contains_key(&(x - step, z))
            || !hmap.contains_key(&(x, z + step))
            || !hmap.contains_key(&(x, z - step));
        if is_edge {
            dist.insert((x, z), 0);
            q.push_back((x, z));
        }
    }
    let mut max_d = 0i32;
    while let Some((x, z)) = q.pop_front() {
        let d = dist[&(x, z)];
        max_d = max_d.max(d);
        for (dx, dz) in [(step, 0), (-step, 0), (0, step), (0, -step)] {
            let nk = (x + dx, z + dz);
            if hmap.contains_key(&nk) && !dist.contains_key(&nk) {
                dist.insert(nk, d + 1);
                q.push_back(nk);
            }
        }
    }

    // Compute per-ring mean height to measure rise and concave/convex profile (`举折`)
    let mut ring_sum: Vec<f64> = vec![0.0; (max_d + 1) as usize];
    let mut ring_cnt: Vec<usize> = vec![0; (max_d + 1) as usize];
    for (&pos, &(h, _)) in &hmap {
        if let Some(&d) = dist.get(&pos) {
            let idx = d as usize;
            ring_sum[idx] += h;
            ring_cnt[idx] += 1;
        }
    }
    let ring_mean: Vec<f64> = ring_sum
        .iter()
        .zip(ring_cnt.iter())
        .map(|(&s, &c)| if c > 0 { s / c as f64 } else { h_min })
        .collect();

    let rise_blocks = if !ring_mean.is_empty() {
        (ring_mean[ring_mean.len() - 1] - ring_mean[0]).max(h_max - h_min)
    } else {
        (h_max - h_min).max(0.0)
    };

    // Concavity ratio: inner-half slope vs outer-half slope
    let mut concavity_ratio = 1.0f64;
    let mut s_outer = 0.0f64;
    let mut s_inner = 0.0f64;
    if ring_mean.len() >= 3 {
        let mid = ring_mean.len() / 2;
        let last = ring_mean.len() - 1;
        s_outer = (ring_mean[mid] - ring_mean[0]) / (mid as f64).max(1.0);
        s_inner = (ring_mean[last] - ring_mean[mid]) / ((last - mid) as f64).max(1.0);
        if s_outer.abs() > 0.05 {
            concavity_ratio = (s_inner / s_outer).clamp(0.1, 4.0);
        } else if s_inner > 0.15 {
            concavity_ratio = 2.0;
        }
    }

    // Measure inward monotonicity reversals and off-ridge discrete 2nd-derivative kink energy
    let mut inward_edges = 0usize;
    let mut reversals = 0usize;
    let mut lap_sum = 0.0f64;
    let mut lap_cnt = 0usize;

    for (&(x, z), &(h, _)) in &hmap {
        let d = dist.get(&(x, z)).copied().unwrap_or(0);
        // Check inward step monotonicity (moving toward ridge should not drop!)
        for (dx, dz) in [(step, 0), (-step, 0), (0, step), (0, -step)] {
            let nk = (x + dx, z + dz);
            if let (Some(&nd), Some(&(nh, _))) = (dist.get(&nk), hmap.get(&nk))
                && nd == d + 1
            {
                inward_edges += 1;
                if nh < h - 0.20 {
                    reversals += 1;
                }
            }
        }
        // Check 1D second-difference kinks along X and Z (skipping true ridge crests where both neighbors are lower)
        for (dx, dz) in [(step, 0), (0, step)] {
            if let (Some(&(hp, _)), Some(&(hn, _))) =
                (hmap.get(&(x - dx, z - dz)), hmap.get(&(x + dx, z + dz)))
            {
                let is_ridge_peak = h > hp + 0.15 && h > hn + 0.15;
                if !is_ridge_peak {
                    let lap = (hp - 2.0 * h + hn).abs();
                    // Smooth curved slopes naturally have small |d²h| <= 0.5; larger jumps are kinks
                    lap_sum += (lap - 0.35).max(0.0);
                    lap_cnt += 1;
                }
            }
        }
    }

    let reversal_rate = if inward_edges > 0 {
        reversals as f64 / inward_edges as f64
    } else {
        0.0
    };
    let kink_energy = if lap_cnt > 0 {
        lap_sum / lap_cnt as f64
    } else {
        0.0
    };

    // Bilateral heightfield reflection symmetry in the roof's principal orientation frame
    // (exact integer X/Z mirror when orthogonal; PCA/OBB `(u, v)` mirror for 22.5°/30°/45° rotated builds!).
    let roof_coords: Vec<(i32, i32)> = hmap.keys().copied().collect();
    let frame = estimate_principal_frame(&roof_coords);
    let roof_symmetry = if frame.is_orthogonal {
        let (mut rx0, mut rx1, mut rz0, mut rz1) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
        for &(x, z) in hmap.keys() {
            rx0 = rx0.min(x);
            rx1 = rx1.max(x);
            rz0 = rz0.min(z);
            rz1 = rz1.max(z);
        }
        let sum_rx = rx0 + rx1;
        let sum_rz = rz0 + rz1;
        let mut diff_x_sum = 0.0f64;
        let mut diff_z_sum = 0.0f64;
        for (&(x, z), &(h, _)) in &hmap {
            let hx = hmap.get(&(sum_rx - x, z)).map(|v| v.0).unwrap_or(h - 2.5);
            let hz = hmap.get(&(x, sum_rz - z)).map(|v| v.0).unwrap_or(h - 2.5);
            diff_x_sum += (h - hx).abs().min(3.0);
            diff_z_sum += (h - hz).abs().min(3.0);
        }
        let sym_x = 1.0 - (diff_x_sum / roof_cols as f64 / 1.8).clamp(0.0, 1.0);
        let sym_z = 1.0 - (diff_z_sum / roof_cols as f64 / 1.8).clamp(0.0, 1.0);
        sym_x.max(sym_z) * 0.60 + sym_x.min(sym_z) * 0.40
    } else {
        let mut diff_u_sum = 0.0f64;
        let mut diff_v_sum = 0.0f64;
        let sample_near = |tx: f64, tz: f64, ref_h: f64| -> f64 {
            let ix = tx.round() as i32;
            let iz = tz.round() as i32;
            let mut best = 2.5f64;
            for dx in -step..=step {
                for dz in -step..=step {
                    if let Some(&(mh, _)) = hmap.get(&(ix + dx, iz + dz)) {
                        best = best.min((ref_h - mh).abs());
                    }
                }
            }
            best.min(3.0)
        };
        for (&(x, z), &(h, _)) in &hmap {
            let dx = x as f64 - frame.cx;
            let dz = z as f64 - frame.cz;
            let u = dx * frame.ux + dz * frame.uz;
            let v = dx * frame.vx + dz * frame.vz;
            // Mirror across v-axis (-u, v) and across u-axis (u, -v)
            let mx1 = frame.cx + (-u) * frame.ux + v * frame.vx;
            let mz1 = frame.cz + (-u) * frame.uz + v * frame.vz;
            let mx2 = frame.cx + u * frame.ux + (-v) * frame.vx;
            let mz2 = frame.cz + u * frame.uz + (-v) * frame.vz;
            diff_u_sum += sample_near(mx1, mz1, h);
            diff_v_sum += sample_near(mx2, mz2, h);
        }
        let sym_u = 1.0 - (diff_u_sum / roof_cols as f64 / 1.8).clamp(0.0, 1.0);
        let sym_v = 1.0 - (diff_v_sum / roof_cols as f64 / 1.8).clamp(0.0, 1.0);
        sym_u.max(sym_v) * 0.60 + sym_u.min(sym_v) * 0.40
    };

    // Detect deliberate modern/brutalist flat-roof parapet coping or multi-level stepped terraces
    // (distinguishes articulated modern architecture from bare unarticulated box tops AND prevents
    // 2-story stepped flat terraces from being misclassified as pitched/concave roofs!).
    let mut edge_h_sum = 0.0f64;
    let mut edge_n = 0usize;
    let mut inner_h_sum = 0.0f64;
    let mut inner_n = 0usize;
    let mut parapet_rim_hits = 0usize;
    let mut terrace_bins: HashMap<i32, usize> = HashMap::new();
    let mut adj_pairs = 0usize;
    let mut gradual_slope_pairs = 0usize;
    let mut flush_or_coping_pairs = 0usize;
    for (&(x, z), &(h, _)) in &hmap {
        let d = dist.get(&(x, z)).copied().unwrap_or(0);
        if d == 0 {
            edge_h_sum += h;
            edge_n += 1;
            let raised_over_inner =
                [(step, 0), (-step, 0), (0, step), (0, -step)]
                    .iter()
                    .any(|&(dx, dz)| {
                        let nk = (x + dx, z + dz);
                        dist.get(&nk).copied().unwrap_or(0) == 1
                            && hmap
                                .get(&nk)
                                .map(|&(nh, _)| h - nh >= 0.35 && h - nh <= 1.6)
                                .unwrap_or(false)
                    });
            if raised_over_inner {
                parapet_rim_hits += 1;
            }
        } else {
            inner_h_sum += h;
            inner_n += 1;
        }
        *terrace_bins.entry(h.floor() as i32).or_insert(0) += 1;
        for (dx, dz) in [(step, 0), (0, step)] {
            if let Some(&(nh, _)) = hmap.get(&(x + dx, z + dz)) {
                adj_pairs += 1;
                let dh = (h - nh).abs();
                if dh <= 0.55 {
                    flush_or_coping_pairs += 1;
                } else if dh <= 1.65 {
                    gradual_slope_pairs += 1;
                }
            }
        }
    }
    let edge_mean = if edge_n > 0 {
        edge_h_sum / edge_n as f64
    } else {
        h_min
    };
    let inner_mean = if inner_n > 0 {
        inner_h_sum / inner_n as f64
    } else {
        edge_mean
    };
    let parapet_rim_ratio = if edge_n > 0 {
        parapet_rim_hits as f64 / edge_n as f64
    } else {
        0.0
    };
    let has_parapet = edge_n >= 8
        && inner_n >= 8
        && ((edge_mean - inner_mean) >= 0.35 || parapet_rim_ratio >= 0.45);
    let sig_plateaus = terrace_bins
        .values()
        .filter(|&&c| c * 100 >= roof_cols * 14)
        .count();
    let gradual_slope_frac = if adj_pairs > 0 {
        gradual_slope_pairs as f64 / adj_pairs as f64
    } else {
        0.0
    };
    let flush_frac = if adj_pairs > 0 {
        flush_or_coping_pairs as f64 / adj_pairs as f64
    } else {
        1.0
    };
    let is_stepped_flat_terrace =
        sig_plateaus >= 2 && gradual_slope_frac <= 0.14 && flush_frac >= 0.78;
    let parapet_articulation: f64 = (if has_parapet { 0.65_f64 } else { 0.0_f64 }
        + if sig_plateaus >= 2 { 0.35_f64 } else { 0.0_f64 })
    .clamp(0.0, 1.0);

    // Detect crenellated fortress battlements (alternating merlons & crenels along outer perimeter rim)
    // AND multi-tier lower eaves (`重檐`) when `span_y >= 12` so lower roof skirts aren't Z-buffer occluded.
    let mut edge_step_pairs = 0usize;
    let mut merlon_alt_pairs = 0usize;
    for (&(x, z), &(h, _)) in &hmap {
        if dist.get(&(x, z)).copied().unwrap_or(0) != 0 {
            continue;
        }
        for (dx, dz) in [(step, 0), (0, step)] {
            let nk = (x + dx, z + dz);
            if dist.get(&nk).copied().unwrap_or(99) == 0
                && let Some(&(nh, _)) = hmap.get(&nk)
            {
                edge_step_pairs += 1;
                if (h - nh).abs() >= 0.45 && (h - nh).abs() <= 1.6 {
                    merlon_alt_pairs += 1;
                }
            }
        }
    }
    let merlon_alt_ratio = if edge_step_pairs > 0 {
        merlon_alt_pairs as f64 / edge_step_pairs as f64
    } else {
        0.0
    };
    let has_crenellations =
        edge_step_pairs >= 10 && merlon_alt_ratio >= 0.35 && (h_max - h_min) <= 3.5;

    let mut lower_tier_sub = 0usize;
    let mut lower_tier_tot = 0usize;
    if span_y >= 12 {
        let lt_y0 = y0 + 3;
        let lt_y1 = y0 + (span_y * 62 / 100);
        let mut lz = z0;
        while lz <= z1 {
            let mut lx = x0;
            while lx <= x1 {
                if let Some(&(top_h, _)) = hmap.get(&(lx, lz)) {
                    for y in lt_y0..=lt_y1 {
                        if (y as f64) + 2.5 >= top_h {
                            break;
                        }
                        let id = world.get_id(lx, y, lz);
                        if !is_arch_voxel(world, lx, y, lz, id, ground_y) {
                            continue;
                        }
                        // Lower-tier eave edge: open air below and laterally exposed outside
                        let open_below = !is_arch_voxel(
                            world,
                            lx,
                            y - 1,
                            lz,
                            world.get_id(lx, y - 1, lz),
                            ground_y,
                        );
                        let open_above = !is_arch_voxel(
                            world,
                            lx,
                            y + 1,
                            lz,
                            world.get_id(lx, y + 1, lz),
                            ground_y,
                        );
                        if open_below && open_above {
                            lower_tier_tot += 1;
                            if world.palette.vis(id).shape != BlockShape::FullCube {
                                lower_tier_sub += 1;
                            }
                        }
                    }
                }
                lx += step;
            }
            lz += step;
        }
    }
    let effective_sub_ratio = if lower_tier_tot >= 8 {
        ((sub_cnt + lower_tier_sub) as f64 / (roof_cols + lower_tier_tot) as f64).clamp(0.0, 1.0)
    } else {
        sub_cnt as f64 / roof_cols as f64
    };
    let subblock_ratio = effective_sub_ratio;
    let intent_flat = intent
        .and_then(|i| i.roof_profile.as_deref())
        .map(|s| s.eq_ignore_ascii_case("flat") || s.eq_ignore_ascii_case("crenellated"))
        .unwrap_or(false)
        || intent
            .and_then(|i| i.eave_style.as_deref())
            .map(|s| s.eq_ignore_ascii_case("crenellated") || s.eq_ignore_ascii_case("parapet"))
            .unwrap_or(false);

    let detected_profile = if has_crenellations {
        "crenellated"
    } else if rise_blocks < 1.2
        || is_stepped_flat_terrace
        || (has_parapet && (h_max - h_min) <= 2.5)
    {
        "flat"
    } else if s_inner > s_outer * 1.06 && s_inner > 0.20 {
        "concave"
    } else if s_outer > s_inner * 1.25 && s_outer > 0.25 {
        "dome"
    } else {
        "pitched"
    }
    .to_string();

    let raw_smoothness = (1.0 - reversal_rate * 2.4 - kink_energy * 0.65).clamp(0.0, 1.0);
    let refinement_score = (subblock_ratio / 0.55).clamp(0.0, 1.0);

    let axis_score = if detected_profile == "crenellated" {
        // Medieval fortress battlements / castle keep crenellated wallwalk
        let cren_art = (0.55 + (merlon_alt_ratio * 0.45).min(0.45)).clamp(0.0, 1.0);
        (cren_art * 0.48 + roof_symmetry * 0.28 + refinement_score * 0.14 + flush_frac * 0.10)
            .clamp(0.0, 1.0)
    } else if detected_profile == "flat" && (intent_flat || parapet_articulation >= 0.50) {
        // Deliberate articulated modern/brutalist/desert flat roof (parapet coping or stepped terraces,
        // or explicitly declared `intent.roof_profile="flat"`): score cleanliness & articulation without demanding pitch!
        let flat_clean = (flush_frac * 0.75
            + (1.0 - gradual_slope_frac * 2.5).clamp(0.0, 1.0) * 0.25)
            .clamp(0.0, 1.0);
        let intent_bonus = if intent_flat { 0.18 } else { 0.0 };
        (parapet_articulation * 0.44
            + flat_clean * 0.26
            + roof_symmetry * 0.14
            + refinement_score * 0.16
            + intent_bonus)
            .clamp(0.0, 1.0)
    } else {
        let rise_score = (rise_blocks / 4.5).clamp(0.0, 1.0);
        let profile_score = match detected_profile.as_str() {
            "concave" => {
                let bonus = ((concavity_ratio - 1.0).clamp(0.0, 0.8) / 0.8) * 0.25;
                (0.75 + bonus).clamp(0.0, 1.0)
            }
            "dome" => 0.84,
            "pitched" => 0.72,
            _ => 0.10 + parapet_articulation * 0.30,
        };
        // Smoothness rewards pitched/curved slopes rather than giving free points to a bare flat box top
        let smoothness_score = raw_smoothness * (0.20 + 0.80 * rise_score);
        let sym_weighted = roof_symmetry * (0.35 + 0.65 * rise_score);
        (rise_score * 0.22
            + profile_score * 0.28
            + smoothness_score * 0.26
            + sym_weighted * 0.14
            + refinement_score * 0.10)
            .clamp(0.0, 1.0)
    };

    let mut perimeter_hs: Vec<f64> = hmap
        .iter()
        .filter(|(pos, _)| dist.get(*pos).copied().unwrap_or(0) == 0)
        .map(|(_, &(h, _))| h)
        .collect();
    perimeter_hs.sort_by(|a, b| a.total_cmp(b));
    let eave_y = if !perimeter_hs.is_empty() {
        perimeter_hs[perimeter_hs.len() / 4]
    } else if h_min.is_finite() {
        h_min
    } else {
        y0 as f64
    };
    let ridge_y = if h_max.is_finite() { h_max } else { y1 as f64 };
    let mean_pitch_deg = if ring_mean.len() >= 2 {
        let run = ((ring_mean.len() - 1) as f64 * step as f64).max(1.0);
        let rise = (ridge_y - eave_y).max(0.0);
        (rise / run).atan().to_degrees()
    } else {
        0.0
    };

    RoofSilhouetteReport {
        axis_score,
        roof_cols,
        rise_blocks,
        concavity_ratio,
        reversal_rate,
        kink_energy,
        roof_symmetry,
        subblock_ratio,
        detected_profile,
        eave_y,
        ridge_y,
        mean_pitch_deg,
    }
}

// ============================================================================
// 4. EAVE OVERHANG PROJECTION DEPTH EVALUATOR (`檐口出檐`)
// ============================================================================

#[derive(Debug, Clone)]
pub struct EaveOverhangReport {
    pub axis_score: f64,
    pub overhang_cols: usize,
    pub roof_cols: usize,
    pub wall_cols: usize,
    pub mean_projection_depth: f64,
    pub p90_projection_depth: f64,
    pub overhang_area_ratio: f64,
    pub perimeter_shelter_ratio: f64,
}

pub fn evaluate_eave_overhang(
    world: &World,
    eff_bounds: [i32; 6],
    ground_y: i32,
) -> EaveOverhangReport {
    let [x0, y0, z0, x1, y1, z1] = eff_bounds;
    let span_x = (x1 - x0 + 1).max(1);
    let span_y = (y1 - y0 + 1).max(1);
    let span_z = (z1 - z0 + 1).max(1);
    if span_y < 4 {
        return EaveOverhangReport {
            axis_score: 0.0,
            overhang_cols: 0,
            roof_cols: 0,
            wall_cols: 0,
            mean_projection_depth: 0.0,
            p90_projection_depth: 0.0,
            overhang_area_ratio: 0.0,
            perimeter_shelter_ratio: 0.0,
        };
    }

    // Physically locate the eave-line elevation `eave_y` (mode of lowest overhanging architectural voxels
    // sitting >= 3 blocks above base over open air/water) so flattening a roof never shifts the wall/roof cut!
    let step = ((span_x.max(span_z)) / 96).max(1);
    let mut overhang_ys: HashMap<i32, usize> = HashMap::new();
    let mut z = z0;
    while z <= z1 {
        let mut x = x0;
        while x <= x1 {
            // Single linear O(H) pass from `y0 + 1` upward: the lowest architectural voxel in this
            // column determines whether it is a grounded wall (`<= y0 + 2`) or an exterior overhang (`>= y0 + 3`).
            for y in (y0 + 1)..=y1 {
                let id = world.get_id(x, y, z);
                if id == 0 || !is_arch_voxel(world, x, y, z, id, ground_y) {
                    continue;
                }
                if y >= y0 + 3 {
                    *overhang_ys.entry(y).or_insert(0) += 1;
                }
                break;
            }
            x += step;
        }
        z += step;
    }

    let wall_y0 = (y0 + 1).min(y1);
    let eave_y = overhang_ys
        .iter()
        .max_by_key(|&(&y, &cnt)| (cnt, -y))
        .map(|(&y, _)| y)
        .unwrap_or_else(|| (y0 + (span_y * 46 / 100).max(3)).min(y1));
    let wall_y1 = (eave_y - 1).max(wall_y0);
    let roof_y0 = eave_y;

    let mut wall_set: HashSet<(i32, i32)> = HashSet::new();
    let mut roof_set: HashSet<(i32, i32)> = HashSet::new();

    let is_wall_bearing = |id: u16| -> bool {
        let shape = world.palette.vis(id).shape;
        !matches!(
            shape,
            BlockShape::Lantern { .. }
                | BlockShape::ChainRod { .. }
                | BlockShape::EndRod { .. }
                | BlockShape::Torch
                | BlockShape::WallTorch { .. }
                | BlockShape::HangingSign { .. }
                | BlockShape::Sign { .. }
                | BlockShape::Banner { .. }
                | BlockShape::Bell
                | BlockShape::Carpet
                | BlockShape::PressurePlate
                | BlockShape::Button { .. }
        )
    };

    // A column belongs to the load-bearing wall footprint (`wall_set`) only when it occupies the
    // lower/mid wall zone or has >= 2 stacked bearing voxels (preventing a 1-block overhanging eave
    // slab at `y = eave_y - 1` from being mistaken for a wall when an outer brim sits 1 block higher!).
    let lower_wall_y1 = (wall_y0 + ((wall_y1 - wall_y0) * 75 / 100))
        .max(wall_y0 + 1)
        .min(wall_y1);
    let mut z = z0;
    while z <= z1 {
        let mut x = x0;
        while x <= x1 {
            let mut bearing_cnt = 0usize;
            let mut has_lower = false;
            for y in wall_y0..=wall_y1 {
                let id = world.get_id(x, y, z);
                if is_arch_voxel(world, x, y, z, id, ground_y) && is_wall_bearing(id) {
                    bearing_cnt += 1;
                    if y <= lower_wall_y1 {
                        has_lower = true;
                    }
                }
            }
            if has_lower || bearing_cnt >= 2 {
                wall_set.insert((x, z));
            }
            let mut has_r = false;
            for y in roof_y0..=y1 {
                if is_arch_voxel(world, x, y, z, world.get_id(x, y, z), ground_y) {
                    has_r = true;
                    break;
                }
            }
            if has_r {
                roof_set.insert((x, z));
            }
            x += step;
        }
        z += step;
    }

    if wall_set.is_empty() || roof_set.is_empty() {
        return EaveOverhangReport {
            axis_score: 0.0,
            overhang_cols: 0,
            roof_cols: roof_set.len(),
            wall_cols: wall_set.len(),
            mean_projection_depth: 0.0,
            p90_projection_depth: 0.0,
            overhang_area_ratio: 0.0,
            perimeter_shelter_ratio: 0.0,
        };
    }

    // Fill interior enclosed floor area into `wall_core` so hollow interior rooms under a roof
    // (even with an open south doorway/veranda) are NEVER miscounted as exterior overhanging eaves!
    let mut wall_core = wall_set.clone();
    let mut z_in = z0;
    while z_in <= z1 {
        let mut x_in = x0;
        while x_in <= x1 {
            if !wall_core.contains(&(x_in, z_in)) && roof_set.contains(&(x_in, z_in)) {
                let mut bounded_rays = 0u8;
                if (x_in + step..=x1)
                    .step_by(step as usize)
                    .any(|rx| wall_set.contains(&(rx, z_in)))
                {
                    bounded_rays += 1;
                }
                if (x0..x_in)
                    .rev()
                    .step_by(step as usize)
                    .any(|rx| wall_set.contains(&(rx, z_in)))
                {
                    bounded_rays += 1;
                }
                if (z_in + step..=z1)
                    .step_by(step as usize)
                    .any(|rz| wall_set.contains(&(x_in, rz)))
                {
                    bounded_rays += 1;
                }
                if (z0..z_in)
                    .rev()
                    .step_by(step as usize)
                    .any(|rz| wall_set.contains(&(x_in, rz)))
                {
                    bounded_rays += 1;
                }
                if bounded_rays >= 3 {
                    wall_core.insert((x_in, z_in));
                }
            }
            x_in += step;
        }
        z_in += step;
    }

    // Multi-source BFS outward from `wall_core` to measure exact Chebyshev exterior projection distance
    let mut w_dist: HashMap<(i32, i32), i32> = HashMap::new();
    let mut q: VecDeque<(i32, i32)> = VecDeque::new();
    for &pos in &wall_core {
        w_dist.insert(pos, 0);
        q.push_back(pos);
    }
    while let Some((x, z)) = q.pop_front() {
        let d = w_dist[&(x, z)];
        if d >= 8 {
            continue;
        }
        for dx in [-step, 0, step] {
            for dz in [-step, 0, step] {
                if dx == 0 && dz == 0 {
                    continue;
                }
                let nk = (x + dx, z + dz);
                if roof_set.contains(&nk) && !w_dist.contains_key(&nk) {
                    w_dist.insert(nk, d + 1);
                    q.push_back(nk);
                }
            }
        }
    }

    let mut proj_depths: Vec<f64> = Vec::new();
    let mut overhang_set: HashSet<(i32, i32)> = HashSet::new();
    for &pos in &roof_set {
        if !wall_core.contains(&pos)
            && let Some(&d) = w_dist.get(&pos)
            && d > 0
        {
            overhang_set.insert(pos);
            proj_depths.push(d as f64 * step as f64);
        }
    }

    // Perimeter shelter coverage: fraction of wall_core exterior boundary columns adjacent to an overhang column
    let mut wall_perim = 0usize;
    let mut sheltered_perim = 0usize;
    for &(wx, wz) in &wall_core {
        let is_perim = !wall_core.contains(&(wx + step, wz))
            || !wall_core.contains(&(wx - step, wz))
            || !wall_core.contains(&(wx, wz + step))
            || !wall_core.contains(&(wx, wz - step));
        if is_perim {
            wall_perim += 1;
            let sheltered = [(step, 0), (-step, 0), (0, step), (0, -step)]
                .iter()
                .any(|&(dx, dz)| overhang_set.contains(&(wx + dx, wz + dz)));
            if sheltered {
                sheltered_perim += 1;
            }
        }
    }

    let overhang_cols = proj_depths.len();
    proj_depths.sort_by(|a, b| a.total_cmp(b));
    let mean_projection_depth = if overhang_cols > 0 {
        proj_depths.iter().sum::<f64>() / overhang_cols as f64
    } else {
        0.0
    };
    let p90_projection_depth = if overhang_cols > 0 {
        proj_depths[(overhang_cols * 90 / 100).min(overhang_cols - 1)]
    } else {
        0.0
    };
    let overhang_area_ratio = overhang_cols as f64 / roof_set.len().max(1) as f64;
    let perimeter_shelter_ratio = if wall_perim > 0 {
        sheltered_perim as f64 / wall_perim as f64
    } else {
        0.0
    };

    // Peaked proportion curve (anti-Goodhart):
    // - Rewards crisp 1.5..2.3-block architectural overhangs (`2-block eave` > `1-block retracted`).
    // - Decays steeply when an absurdly wide unsupported "sombrero pancake brim" (>2.4 mean proj, >3.2 p90,
    //   or >56% overhang area ratio / >130% of wall core area) is slapped onto a wall box!
    let depth_mean_score = if mean_projection_depth <= 2.3 {
        (mean_projection_depth / 1.9).clamp(0.0, 1.0)
    } else {
        (1.0 - (mean_projection_depth - 2.3) / 1.6).clamp(0.08, 1.0)
    };
    let depth_p90_score = if p90_projection_depth <= 3.0 {
        (p90_projection_depth / 2.2).clamp(0.0, 1.0)
    } else {
        (1.0 - (p90_projection_depth - 3.0) / 2.2).clamp(0.05, 1.0)
    };
    let area_score = if overhang_area_ratio <= 0.56 {
        (overhang_area_ratio / 0.46).clamp(0.0, 1.0)
    } else {
        (1.0 - (overhang_area_ratio - 0.56) / 0.24).clamp(0.05, 1.0)
    };
    let brim_bloat_ratio = overhang_cols as f64 / wall_core.len().max(1) as f64;
    let bloat_penalty = if brim_bloat_ratio > 1.25 {
        ((brim_bloat_ratio - 1.25) * 0.35).clamp(0.0, 0.65)
    } else {
        0.0
    };
    let depth_term = depth_mean_score * 0.42 + depth_p90_score * 0.24;
    let area_term = area_score * 0.22;
    let shelter_term = perimeter_shelter_ratio * 0.12;
    let axis_score = (depth_term + area_term + shelter_term - bloat_penalty).clamp(0.0, 1.0);

    EaveOverhangReport {
        axis_score,
        overhang_cols,
        roof_cols: roof_set.len(),
        wall_cols: wall_set.len(),
        mean_projection_depth,
        p90_projection_depth,
        overhang_area_ratio,
        perimeter_shelter_ratio,
    }
}

// ============================================================================
// 5. STRUCTURAL COLUMN RHYTHM, SYMMETRY & LOAD-PATH EVALUATOR (`柱网对称与韵律`)
// ============================================================================

#[derive(Debug, Clone)]
pub struct RhythmSymmetryReport {
    pub axis_score: f64,
    pub detected_columns: usize,
    pub column_symmetry: f64,
    pub dominant_facade_symmetry: f64,
    pub grid_alignment: f64,
    pub bay_regularity: f64,
    pub load_path_alignment: f64,
    pub mass_symmetry: f64,
}

fn is_structural_post_material(bn: &str) -> bool {
    bn.ends_with("_log")
        || bn.ends_with("_wood")
        || bn.ends_with("_pillar")
        || bn.ends_with("_wall")
        || bn.ends_with("_fence")
        || bn.starts_with("stripped_")
        || bn.contains("bamboo_block")
}

fn is_masonry_pier_material(bn: &str) -> bool {
    bn.contains("stone")
        || bn.contains("brick")
        || bn.contains("deepslate")
        || bn.contains("quartz")
        || bn.contains("terracotta")
        || bn.contains("concrete")
        || bn.contains("basalt")
        || bn.contains("blackstone")
        || bn.contains("tuff")
}

pub fn evaluate_rhythm_symmetry(
    world: &World,
    eff_bounds: [i32; 6],
    ground_y: i32,
    intent: Option<&IntentLedger>,
) -> RhythmSymmetryReport {
    let [x0, y0, z0, x1, y1, z1] = eff_bounds;
    let span_x = (x1 - x0 + 1).max(1);
    let span_y = (y1 - y0 + 1).max(1);
    let span_z = (z1 - z0 + 1).max(1);
    if span_y < 4 || span_x < 4 || span_z < 4 {
        return RhythmSymmetryReport {
            axis_score: 0.5,
            detected_columns: 0,
            column_symmetry: 0.5,
            dominant_facade_symmetry: 0.5,
            grid_alignment: 0.5,
            bay_regularity: 0.5,
            load_path_alignment: 1.0,
            mass_symmetry: 0.5,
        };
    }

    let wall_y0 = y0;
    let wall_y1 = (y0 + (span_y * 58 / 100).max(3)).min(y1);
    let step = if span_x.max(span_z) > 96 { 2 } else { 1 };

    // 1. Detect structural vertical columns & protruding masonry piers `(x, z) -> (bot_y, top_y, is_fence_like)`
    let mut raw_columns: HashMap<(i32, i32), (i32, i32, bool)> = HashMap::new();
    let mut wall_occ: HashSet<(i32, i32, i32)> = HashSet::new();
    let mut wall_cols_2d: HashSet<(i32, i32)> = HashSet::new();

    let mut z = z0;
    while z <= z1 {
        let mut x = x0;
        while x <= x1 {
            let mut run_len = 0i32;
            let mut run_start = 0i32;
            let mut run_fence = false;
            let mut best_run = (0i32, 0i32, 0i32, false);
            for y in wall_y0..=wall_y1 {
                let id = world.get_id(x, y, z);
                if is_arch_voxel(world, x, y, z, id, ground_y) {
                    wall_occ.insert((x, y, z));
                    wall_cols_2d.insert((x, z));
                    let vis = world.palette.vis(id);
                    let bn = vis.base_name.as_str();
                    let is_post_mat = is_structural_post_material(bn);
                    let is_masonry_mat =
                        vis.shape == BlockShape::FullCube && is_masonry_pier_material(bn);
                    // Fast-path: check 4 horizontal neighbors via raw `get_id` first!
                    // A buried cliff/wall interior voxel surrounded on all 4 sides by identical solid
                    // blocks can NEVER be a freestanding post, timber column, or protruding masonry pier.
                    let n_ids = [
                        world.get_id(x + 1, y, z),
                        world.get_id(x - 1, y, z),
                        world.get_id(x, y, z + 1),
                        world.get_id(x, y, z - 1),
                    ];
                    if n_ids.iter().all(|&nid| nid == id) {
                        run_len = 0;
                        continue;
                    }
                    let is_fence_like =
                        matches!(vis.shape, BlockShape::FencePost | BlockShape::WallPost);
                    let same_mat_horiz_nb = n_ids
                        .iter()
                        .filter(|&&nid| nid != 0 && world.palette.vis(nid).base_name.as_str() == bn)
                        .count();
                    let nb_dirs = [(1, 0), (-1, 0), (0, 1), (0, -1)];
                    let horiz_nb = nb_dirs
                        .iter()
                        .zip(n_ids.iter())
                        .filter(|&(&(dx, dz), &nid)| {
                            nid != 0 && is_arch_voxel(world, x + dx, y, z + dz, nid, ground_y)
                        })
                        .count();
                    // Recognize:
                    //  (a) Explicit timber/pillar/post material (not a continuous horizontal slab/wall interior)
                    //  (b) Free-standing slender post (`horiz_nb <= 1`)
                    //  (c) Protruding masonry pier (`horiz_nb <= 1`) OR flush contrasting structural pier/pilaster
                    //      embedded between glazing/cladding panels (`same_mat_horiz_nb == 0 && horiz_nb <= 2`)
                    let is_masonry_pier = is_masonry_mat
                        && (horiz_nb <= 1 || (same_mat_horiz_nb == 0 && horiz_nb <= 2));
                    if (is_post_mat && horiz_nb <= 3) || horiz_nb == 0 || is_masonry_pier {
                        if run_len == 0 {
                            run_start = y;
                            run_fence = is_fence_like;
                        }
                        run_len += 1;
                        if run_len > best_run.0 {
                            best_run = (run_len, run_start, y, run_fence);
                        }
                    } else {
                        run_len = 0;
                    }
                } else {
                    run_len = 0;
                }
            }
            if best_run.0 >= 3 {
                raw_columns.insert((x, z), (best_run.1, best_run.2, best_run.3));
            }
            x += step;
        }
        z += step;
    }

    // Filter out Goodhart "unloaded decorative fence-spike spam" AND fake outer "fence-cage + 1D top rail"
    // exploits! A fence/wall post only counts as a load-bearing column when it supports a real 2D roof/deck
    // canopy (overhead bearing block having BOTH an X-axis and a Z-axis architectural neighbor, not a thin
    // 1-block-wide floating rail!). Solid timber/masonry piers still qualify normally.
    let mut columns: HashMap<(i32, i32), (i32, i32)> = HashMap::new();
    let mut unloaded_spam_posts = 0usize;
    let mut load_ok = 0usize;

    for (&(x, z), &(bot_y, top_y, is_fence_like)) in &raw_columns {
        let bot_supported = world.get_id(x, bot_y - 1, z) != 0 || bot_y <= ground_y + 1;
        let top_supported = if is_fence_like {
            (1..=2).any(|dy| {
                let oy = top_y + dy;
                let oid = world.get_id(x, oy, z);
                if !is_arch_voxel(world, x, oy, z, oid, ground_y) {
                    return false;
                }
                let oshape = world.palette.vis(oid).shape;
                if matches!(oshape, BlockShape::FencePost | BlockShape::WallPost) {
                    return false;
                }
                // Verify genuine story-level 2D canopy/roof load above (reaches story eave/ceiling OR
                // carries upper roof/floor mass on top of the beam, AND spans both X and Z — rejecting
                // mid-wall fake fence cages capped with a 1-block floating plank strip!)
                let carries_roof_or_story = oy >= wall_y1 - 1
                    || is_arch_voxel(world, x, oy + 1, z, world.get_id(x, oy + 1, z), ground_y);
                carries_roof_or_story
                    && (0..=1).any(|ry| {
                        let cy = oy + ry;
                        let has_x = is_arch_voxel(
                            world,
                            x + 1,
                            cy,
                            z,
                            world.get_id(x + 1, cy, z),
                            ground_y,
                        ) || is_arch_voxel(
                            world,
                            x - 1,
                            cy,
                            z,
                            world.get_id(x - 1, cy, z),
                            ground_y,
                        );
                        let has_z = is_arch_voxel(
                            world,
                            x,
                            cy,
                            z + 1,
                            world.get_id(x, cy, z + 1),
                            ground_y,
                        ) || is_arch_voxel(
                            world,
                            x,
                            cy,
                            z - 1,
                            world.get_id(x, cy, z - 1),
                            ground_y,
                        );
                        has_x && has_z
                    })
            })
        } else {
            (1..=2).any(|dy| {
                is_arch_voxel(
                    world,
                    x,
                    top_y + dy,
                    z,
                    world.get_id(x, top_y + dy, z),
                    ground_y,
                )
            })
        };
        if is_fence_like && !top_supported {
            unloaded_spam_posts += 1;
            continue;
        }
        if bot_supported && top_supported {
            load_ok += 1;
        }
        columns.insert((x, z), (bot_y, top_y));
    }

    let wall_coords: Vec<(i32, i32)> = wall_cols_2d.iter().copied().collect();
    let frame = estimate_principal_frame(&wall_coords);

    // Wall-zone voxel bilateral symmetry (exact integer when orthogonal; PCA/OBB frame when rotated!)
    let mass_symmetry = if !wall_occ.is_empty() {
        if frame.is_orthogonal {
            let sum_x = x0 + x1;
            let sum_z = z0 + z1;
            let mut match_x = 0usize;
            let mut match_z = 0usize;
            for &(x, y, z) in &wall_occ {
                if wall_occ.contains(&(sum_x - x, y, z)) {
                    match_x += 1;
                }
                if wall_occ.contains(&(x, y, sum_z - z)) {
                    match_z += 1;
                }
            }
            let sx = match_x as f64 / wall_occ.len() as f64;
            let sz = match_z as f64 / wall_occ.len() as f64;
            sx.max(sz) * 0.65 + sx.min(sz) * 0.35
        } else {
            let mut match_u = 0usize;
            let mut match_v = 0usize;
            let has_near = |tx: f64, y: i32, tz: f64| -> bool {
                let ix = tx.round() as i32;
                let iz = tz.round() as i32;
                for dx in -step..=step {
                    for dz in -step..=step {
                        if wall_occ.contains(&(ix + dx, y, iz + dz)) {
                            return true;
                        }
                    }
                }
                false
            };
            for &(x, y, z) in &wall_occ {
                let dx = x as f64 - frame.cx;
                let dz = z as f64 - frame.cz;
                let u = dx * frame.ux + dz * frame.uz;
                let v = dx * frame.vx + dz * frame.vz;
                if has_near(
                    frame.cx + (-u) * frame.ux + v * frame.vx,
                    y,
                    frame.cz + (-u) * frame.uz + v * frame.vz,
                ) {
                    match_u += 1;
                }
                if has_near(
                    frame.cx + u * frame.ux + (-v) * frame.vx,
                    y,
                    frame.cz + u * frame.uz + (-v) * frame.vz,
                ) {
                    match_v += 1;
                }
            }
            let su = match_u as f64 / wall_occ.len() as f64;
            let sv = match_v as f64 / wall_occ.len() as f64;
            su.max(sv) * 0.65 + su.min(sv) * 0.35
        }
    } else {
        0.5
    };

    // Dominant facade plane symmetry: pick the single densest vertical wall plane (X=const or Z=const)
    // and measure bilateral reflection symmetry strictly within that plane's own horizontal span so
    // asymmetric multi-building compounds (e.g. hall + side clocktower) expose fair primary-facade rhythm!
    let dominant_facade_symmetry = if !wall_occ.is_empty() {
        let mut by_x_plane: HashMap<i32, Vec<(i32, i32)>> = HashMap::new();
        let mut by_z_plane: HashMap<i32, Vec<(i32, i32)>> = HashMap::new();
        for &(x, y, z) in &wall_occ {
            by_x_plane.entry(x).or_default().push((z, y));
            by_z_plane.entry(z).or_default().push((x, y));
        }
        let best_plane = by_x_plane
            .values()
            .chain(by_z_plane.values())
            .max_by_key(|pts| pts.len());
        if let Some(pts) = best_plane
            && pts.len() >= 12
        {
            let u_min = pts.iter().map(|p| p.0).min().unwrap_or(0);
            let u_max = pts.iter().map(|p| p.0).max().unwrap_or(0);
            let u_sum = u_min + u_max;
            let set: HashSet<(i32, i32)> = pts.iter().copied().collect();
            let matched = pts
                .iter()
                .filter(|&&(u, y)| set.contains(&(u_sum - u, y)))
                .count();
            (matched as f64 / pts.len() as f64).clamp(0.0, 1.0)
        } else {
            mass_symmetry
        }
    } else {
        0.5
    };

    let intent_asymmetric = intent.and_then(|i| i.axial_symmetry) == Some(false)
        || intent.and_then(|i| i.cluster) == Some(true)
        || intent.and_then(|i| i.rotation) == Some(true);
    let spam_penalty = if unloaded_spam_posts > 0 {
        let ratio =
            unloaded_spam_posts as f64 / (columns.len() + unloaded_spam_posts).max(1) as f64;
        (0.08 + ratio * 0.45).clamp(0.0, 0.55)
    } else {
        0.0
    };

    let detected_columns = columns.len();
    if detected_columns < 2 {
        let base_s = if intent_asymmetric {
            (dominant_facade_symmetry * 0.40 + 0.42).clamp(0.50, 0.90)
        } else {
            (mass_symmetry * 0.70 + 0.15).clamp(0.0, 1.0)
        };
        return RhythmSymmetryReport {
            axis_score: (base_s - spam_penalty).clamp(0.0, 1.0),
            detected_columns,
            column_symmetry: mass_symmetry,
            dominant_facade_symmetry,
            grid_alignment: 0.5,
            bay_regularity: 0.5,
            load_path_alignment: if unloaded_spam_posts > 0 { 0.4 } else { 0.8 },
            mass_symmetry,
        };
    }

    let load_path_alignment =
        (load_ok as f64 / (detected_columns + unloaded_spam_posts) as f64).clamp(0.0, 1.0);

    // 2. Column bilateral symmetry, grid alignment, and bay spacing regularity (orthogonal OR rotated PCA frame!)
    let (column_symmetry, grid_alignment, bay_regularity) = if frame.is_orthogonal {
        let sum_x = x0 + x1;
        let sum_z = z0 + z1;
        let mut c_mx = 0usize;
        let mut c_mz = 0usize;
        let mut by_x: HashMap<i32, Vec<i32>> = HashMap::new();
        let mut by_z: HashMap<i32, Vec<i32>> = HashMap::new();
        for &(x, z) in columns.keys() {
            if columns.contains_key(&(sum_x - x, z)) {
                c_mx += 1;
            }
            if columns.contains_key(&(x, sum_z - z)) {
                c_mz += 1;
            }
            by_x.entry(x).or_default().push(z);
            by_z.entry(z).or_default().push(x);
        }
        let sx = c_mx as f64 / detected_columns as f64;
        let sz = c_mz as f64 / detected_columns as f64;
        let col_sym = sx.max(sz) * 0.55 + sx.min(sz) * 0.45;

        let mut grid_aligned_score = 0.0f64;
        for &(x, z) in columns.keys() {
            let on_x_line = by_x.get(&x).map(|v| v.len() >= 2).unwrap_or(false);
            let on_z_line = by_z.get(&z).map(|v| v.len() >= 2).unwrap_or(false);
            grid_aligned_score += match (on_x_line, on_z_line) {
                (true, true) => 1.0,
                (true, false) | (false, true) => 0.45,
                (false, false) => 0.0,
            };
        }
        let g_align = grid_aligned_score / detected_columns as f64;

        let mut line_regs: Vec<f64> = Vec::new();
        for line in by_x.values().chain(by_z.values()) {
            if line.len() < 3 {
                continue;
            }
            let mut coords = line.clone();
            coords.sort_unstable();
            let gaps: Vec<f64> = coords
                .windows(2)
                .map(|w| (w[1] - w[0]) as f64)
                .filter(|&g| g > 1.0)
                .collect();
            if gaps.len() >= 2 {
                let mean = gaps.iter().sum::<f64>() / gaps.len() as f64;
                let var = gaps.iter().map(|&g| (g - mean).powi(2)).sum::<f64>() / gaps.len() as f64;
                let cv = var.sqrt() / mean.max(1.0);
                line_regs.push((1.0 - cv * 1.4).clamp(0.0, 1.0));
            }
        }
        let b_reg = if !line_regs.is_empty() {
            line_regs.iter().sum::<f64>() / line_regs.len() as f64
        } else {
            g_align
        };
        (col_sym, g_align, b_reg)
    } else {
        // Rotated principal `(u, v)` frame evaluation for 22.5°/30°/45° oblique structures
        let uv_pts: Vec<(f64, f64)> = columns
            .keys()
            .map(|&(x, z)| {
                let dx = x as f64 - frame.cx;
                let dz = z as f64 - frame.cz;
                (dx * frame.ux + dz * frame.uz, dx * frame.vx + dz * frame.vz)
            })
            .collect();
        let mut c_mu = 0usize;
        let mut c_mv = 0usize;
        let mut by_u: HashMap<i32, Vec<f64>> = HashMap::new();
        let mut by_v: HashMap<i32, Vec<f64>> = HashMap::new();
        for &(u, v) in &uv_pts {
            if uv_pts
                .iter()
                .any(|&(ou, ov)| (ou + u).abs() <= 1.4 && (ov - v).abs() <= 1.4)
            {
                c_mu += 1;
            }
            if uv_pts
                .iter()
                .any(|&(ou, ov)| (ou - u).abs() <= 1.4 && (ov + v).abs() <= 1.4)
            {
                c_mv += 1;
            }
            by_u.entry((u / 1.5).round() as i32).or_default().push(v);
            by_v.entry((v / 1.5).round() as i32).or_default().push(u);
        }
        let su = c_mu as f64 / detected_columns as f64;
        let sv = c_mv as f64 / detected_columns as f64;
        let col_sym = su.max(sv) * 0.55 + su.min(sv) * 0.45;
        let mut g_sum = 0.0f64;
        for &(u, v) in &uv_pts {
            let on_u = by_u
                .get(&((u / 1.5).round() as i32))
                .map(|l| l.len() >= 2)
                .unwrap_or(false);
            let on_v = by_v
                .get(&((v / 1.5).round() as i32))
                .map(|l| l.len() >= 2)
                .unwrap_or(false);
            g_sum += match (on_u, on_v) {
                (true, true) => 1.0,
                (true, false) | (false, true) => 0.45,
                (false, false) => 0.0,
            };
        }
        let g_align = g_sum / detected_columns as f64;
        let mut line_regs: Vec<f64> = Vec::new();
        for line in by_u.values().chain(by_v.values()) {
            if line.len() < 3 {
                continue;
            }
            let mut coords = line.clone();
            coords.sort_by(|a, b| a.total_cmp(b));
            let gaps: Vec<f64> = coords
                .windows(2)
                .map(|w| w[1] - w[0])
                .filter(|&g| g > 1.2)
                .collect();
            if gaps.len() >= 2 {
                let mean = gaps.iter().sum::<f64>() / gaps.len() as f64;
                let var = gaps.iter().map(|&g| (g - mean).powi(2)).sum::<f64>() / gaps.len() as f64;
                let cv = var.sqrt() / mean.max(1.0);
                line_regs.push((1.0 - cv * 1.4).clamp(0.0, 1.0));
            }
        }
        let b_reg = if !line_regs.is_empty() {
            line_regs.iter().sum::<f64>() / line_regs.len() as f64
        } else {
            g_align
        };
        (col_sym, g_align, b_reg)
    };

    let raw_axis = if intent_asymmetric {
        // Explicitly asymmetric / cluster / rotated intent: evaluate structural grid discipline,
        // bay regularity, load-path continuity & dominant-facade rhythm without penalizing global
        // bounding-box bilateral asymmetry!
        grid_alignment * 0.30
            + bay_regularity * 0.25
            + load_path_alignment * 0.25
            + dominant_facade_symmetry * 0.20
    } else {
        column_symmetry * 0.34
            + grid_alignment * 0.24
            + bay_regularity * 0.16
            + load_path_alignment * 0.10
            + mass_symmetry * 0.16
    };
    let axis_score = (raw_axis - spam_penalty).clamp(0.0, 1.0);

    RhythmSymmetryReport {
        axis_score,
        detected_columns,
        column_symmetry,
        dominant_facade_symmetry,
        grid_alignment,
        bay_regularity,
        load_path_alignment,
        mass_symmetry,
    }
}
