//! Next-Gen Single-Image & Multi-View Architectural Vision Engine (v2):
//! 1. Anti-Watermark / Anti-Cloud Connected-Component Foreground Mask + 2D Silhouette Alignment
//! 2. Architectural Structure Parser (Symmetry, Bay Periodicity, H-Datum Y-Table, Roof Pitch -> MC Step Ratio)
//! 3. Chromatic Adaptation Albedo De-Biasing (Sunlit + Shadow Paired Vanilla Swatches) & Auto Lighting Inference
//! 4. Auto-Camera Pose Refinement + Semantic Diff Overlay (Cyan/Magenta/Amber) + Z-Buffer 3D Fix Boxes
//! 5. Adaptive Salient Detail Auto-Zoom (`salient_crops`) + Multi-Frame Auto-Curation (`image_dir` / `auto_curate`)
//! 6. Color-Projected 3D Visual Hull (`colorize_hull`) + Single-Image 2.5D Monocular Depth Layer Planner

use crate::palette::Palette;
use crate::raycast::{render_camera_png, sample_camera_depth_grid};
use crate::vision::{
    MultiViewInput, SilhouetteSummary, VanillaSwatchIndex, blend_px, compute_sobel_edges,
    crop_region_rgba, draw_line_blend, draw_rect_fill, draw_text_badge, encode_png,
    extract_foreground_mask_raw, lab_dist2, oklab_to_rgb, rgb_to_oklab,
};
use crate::world::World;
use image::imageops::FilterType;
use image::{ImageBuffer, Rgba, RgbaImage};
use rayon::prelude::*;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::path::Path;

// ============================================================================
// #1. Anti-Watermark Connected-Component Cleaner + Auto-Aligned Silhouette IoU
// ============================================================================

/// Clean raw border-flood foreground mask by removing isolated corner watermarks/text HUDs
/// and tiny floating cloud speckles while preserving genuine multi-tower architecture!
pub(crate) fn clean_foreground_mask_components(raw: &[bool], w: usize, h: usize) -> Vec<bool> {
    let n = w * h;
    if raw.len() != n || n == 0 {
        return raw.to_vec();
    }
    let mut comp_id = vec![0usize; n];
    let mut comps: Vec<(usize, usize, usize, usize, usize, usize)> = Vec::new();
    // (id, count, min_x, max_x, min_y, max_y)
    let mut next_id = 1usize;
    let mut q: VecDeque<(usize, usize)> = VecDeque::new();

    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            if !raw[idx] || comp_id[idx] != 0 {
                continue;
            }
            let cid = next_id;
            next_id += 1;
            comp_id[idx] = cid;
            q.push_back((x, y));
            let (mut cnt, mut x0, mut x1, mut y0, mut y1) = (0usize, x, x, y, y);
            while let Some((cx, cy)) = q.pop_front() {
                cnt += 1;
                x0 = x0.min(cx);
                x1 = x1.max(cx);
                y0 = y0.min(cy);
                y1 = y1.max(cy);
                let nbrs = [
                    (cx.wrapping_sub(1), cy),
                    (cx + 1, cy),
                    (cx, cy.wrapping_sub(1)),
                    (cx, cy + 1),
                ];
                for (nx, ny) in nbrs {
                    if nx < w && ny < h {
                        let ni = ny * w + nx;
                        if raw[ni] && comp_id[ni] == 0 {
                            comp_id[ni] = cid;
                            q.push_back((nx, ny));
                        }
                    }
                }
            }
            comps.push((cid, cnt, x0, x1, y0, y1));
        }
    }

    if comps.is_empty() {
        return raw.to_vec();
    }
    let max_cnt = comps.iter().map(|c| c.1).max().unwrap_or(1);
    let min_keep_area = ((n as f32 * 0.014) as usize).max(10);
    let secondary_min = ((max_cnt as f32 * 0.04) as usize).max(min_keep_area);

    let mut keep = vec![false; next_id];
    let mut kept_any = false;
    for &(cid, cnt, x0, x1, y0, y1) in &comps {
        if cnt == max_cnt {
            keep[cid] = true;
            kept_any = true;
            continue;
        }
        // Reject corner watermarks/logos (e.g. top-right/top-left channel text in top 20% band!)
        let cy_norm = (y0 + y1) as f32 / (2.0 * h.max(1) as f32);
        let cx_norm = (x0 + x1) as f32 / (2.0 * w.max(1) as f32);
        let in_corner_watermark = (cy_norm < 0.20 || cy_norm > 0.90)
            && (cx_norm < 0.32 || cx_norm > 0.68)
            && cnt < (max_cnt / 4).max(1);
        if in_corner_watermark {
            continue;
        }
        // Reject tiny floating speckles/clouds while preserving secondary substantial structures
        if cnt >= secondary_min {
            keep[cid] = true;
            kept_any = true;
        }
    }
    if !kept_any {
        return raw.to_vec();
    }
    comp_id
        .into_iter()
        .map(|id| id < keep.len() && keep[id])
        .collect()
}

pub(crate) fn mask_bbox(mask: &[bool], w: usize, h: usize) -> [usize; 4] {
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0usize, 0usize);
    let mut found = false;
    for y in 0..h {
        for x in 0..w {
            if mask[y * w + x] {
                found = true;
                x0 = x0.min(x);
                x1 = x1.max(x);
                y0 = y0.min(y);
                y1 = y1.max(y);
            }
        }
    }
    if !found || x1 <= x0 || y1 <= y0 {
        [0, 0, w.saturating_sub(1), h.saturating_sub(1)]
    } else {
        [x0, y0, x1, y1]
    }
}

/// Warp a binary silhouette mask tightly into its own foreground bbox (`dw x dh`)
/// so camera zoom/pan offsets don't distort shape-similarity IoU!
pub(crate) fn compute_aligned_silhouette_metrics(
    m_ref: &[bool],
    m_ren: &[bool],
    w: usize,
    h: usize,
) -> (f32, [f32; 2], f32) {
    let b1 = mask_bbox(m_ref, w, h);
    let b2 = mask_bbox(m_ren, w, h);
    let c1x = (b1[0] + b1[2]) as f32 * 0.5 / w.max(1) as f32;
    let c1y = (b1[1] + b1[3]) as f32 * 0.5 / h.max(1) as f32;
    let c2x = (b2[0] + b2[2]) as f32 * 0.5 / w.max(1) as f32;
    let c2y = (b2[1] + b2[3]) as f32 * 0.5 / h.max(1) as f32;
    let offset_pct = [
        ((c2x - c1x) * 1000.0).round() / 10.0,
        ((c2y - c1y) * 1000.0).round() / 10.0,
    ];
    let s1 = ((b1[2] - b1[0] + 1) as f32 * (b1[3] - b1[1] + 1) as f32)
        .sqrt()
        .max(1.0);
    let s2 = ((b2[2] - b2[0] + 1) as f32 * (b2[3] - b2[1] + 1) as f32)
        .sqrt()
        .max(1.0);
    let scale_ratio = ((s2 / s1) * 100.0).round() / 100.0;

    let gw = 64usize;
    let gh = 48usize;
    let mut inter = 0usize;
    let mut union = 0usize;
    for gy in 0..gh {
        let v = gy as f32 / (gh - 1) as f32;
        let y1 = b1[1] + ((b1[3] - b1[1]) as f32 * v).round() as usize;
        let y2 = b2[1] + ((b2[3] - b2[1]) as f32 * v).round() as usize;
        for gx in 0..gw {
            let u = gx as f32 / (gw - 1) as f32;
            let x1 = b1[0] + ((b1[2] - b1[0]) as f32 * u).round() as usize;
            let x2 = b2[0] + ((b2[2] - b2[0]) as f32 * u).round() as usize;
            let a = m_ref[y1.min(h - 1) * w + x1.min(w - 1)];
            let b = m_ren[y2.min(h - 1) * w + x2.min(w - 1)];
            if a && b {
                inter += 1;
            }
            if a || b {
                union += 1;
            }
        }
    }
    let aligned_iou = if union > 0 {
        ((inter as f32 / union as f32) * 1000.0).round() / 10.0
    } else {
        0.0
    };
    (aligned_iou, offset_pct, scale_ratio)
}

// ============================================================================
// #2. Architectural Structure Parser (Symmetry, Bays, Datum Y-Table, Roof Pitch)
// ============================================================================

pub(crate) fn analyze_architectural_structure(img: &RgbaImage, geom: &SilhouetteSummary) -> Value {
    let small = image::imageops::resize(img, 192, 144, FilterType::Triangle);
    let w = small.width() as usize;
    let h = small.height() as usize;
    let mut lum = vec![0.0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let p = small.get_pixel(x as u32, y as u32);
            lum[y * w + x] = 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
        }
    }
    let mut gx_buf = vec![0.0f32; w * h];
    let mut gy_buf = vec![0.0f32; w * h];
    for y in 1..(h - 1) {
        let r0 = (y - 1) * w;
        let r1 = y * w;
        let r2 = (y + 1) * w;
        for x in 1..(w - 1) {
            gx_buf[r1 + x] = -lum[r0 + x - 1] + lum[r0 + x + 1] - 2.0 * lum[r1 + x - 1]
                + 2.0 * lum[r1 + x + 1]
                - lum[r2 + x - 1]
                + lum[r2 + x + 1];
            gy_buf[r1 + x] = -lum[r0 + x - 1] - 2.0 * lum[r0 + x] - lum[r0 + x + 1]
                + lum[r2 + x - 1]
                + 2.0 * lum[r2 + x]
                + lum[r2 + x + 1];
        }
    }

    let x0 = ((geom.fg_bbox[0] / 100.0 * w as f32).floor() as usize).clamp(1, w.saturating_sub(3));
    let y0 = ((geom.fg_bbox[1] / 100.0 * h as f32).floor() as usize).clamp(1, h.saturating_sub(3));
    let x1 = ((geom.fg_bbox[2] / 100.0 * w as f32).ceil() as usize).clamp(x0 + 2, w - 1);
    let y1 = ((geom.fg_bbox[3] / 100.0 * h as f32).ceil() as usize).clamp(y0 + 2, h - 1);
    let fw = (x1 - x0).max(4);
    let fh = (y1 - y0).max(4);

    // 2A. Bilateral Symmetry Score & Mirror Axis inside Foreground BBox
    let mut best_sym = 0.0f32;
    let mut best_axis_x = (x0 + x1) as f32 * 0.5;
    let ax_min = x0 + (fw * 40 / 100);
    let ax_max = (x0 + (fw * 60 / 100)).min(x1 - 1);
    for ax in ax_min..=ax_max {
        let max_d = (ax - x0).min(x1 - ax);
        if max_d < 4 {
            continue;
        }
        let mut diff_sum = 0.0f32;
        let mut cnt = 0usize;
        for y in (y0..y1).step_by(2) {
            for d in (1..max_d).step_by(2) {
                diff_sum += (lum[y * w + (ax - d)] - lum[y * w + (ax + d)]).abs();
                cnt += 1;
            }
        }
        let score = (1.0 - (diff_sum / cnt.max(1) as f32) / 110.0).clamp(0.0, 1.0);
        if score > best_sym {
            best_sym = score;
            best_axis_x = ax as f32;
        }
    }
    let sym_pct = (best_sym * 1000.0).round() / 10.0;
    let mirror_x_pct = ((best_axis_x / w as f32) * 1000.0).round() / 10.0;

    // 2B. Horizontal Edge-Projection (H-Profile) -> Exact Architectural Datum Lines & Y-Table!
    let mut h_prof = vec![0.0f32; fh];
    for (dy, slot) in h_prof.iter_mut().enumerate().take(fh) {
        let y = y0 + dy;
        let mut s = 0.0f32;
        for x in x0..x1 {
            s += gy_buf[y * w + x].abs();
        }
        *slot = s / fw as f32;
    }
    // 3-tap smooth
    let mut h_sm = h_prof.clone();
    for i in 1..(fh.saturating_sub(1)) {
        h_sm[i] = (h_prof[i - 1] + 2.0 * h_prof[i] + h_prof[i + 1]) * 0.25;
    }
    let h_max = h_sm.iter().cloned().fold(1.0f32, f32::max);
    let mut h_peaks: Vec<(f32, usize)> = Vec::new();
    for i in 2..(fh.saturating_sub(2)) {
        if h_sm[i] >= h_sm[i - 1] && h_sm[i] >= h_sm[i + 1] && h_sm[i] > h_max * 0.32 {
            h_peaks.push((h_sm[i], i));
        }
    }
    h_peaks.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let min_sep = (fh / 9).max(3);
    let mut datum_dys: Vec<usize> = Vec::new();
    for (_, dy) in h_peaks {
        if datum_dys.iter().all(|&p| p.abs_diff(dy) >= min_sep) {
            datum_dys.push(dy);
            if datum_dys.len() >= 5 {
                break;
            }
        }
    }
    datum_dys.sort_unstable();
    let rec_h = geom.recommended_dims[1].max(10);
    let y_base = 64i32;
    let mut datum_y_pcts: Vec<f32> = Vec::new();
    let mut datum_y_blocks: Vec<i32> = Vec::new();
    for &dy in &datum_dys {
        let frac_from_top = dy as f32 / fh.max(1) as f32;
        let img_y_pct = (((y0 + dy) as f32 / h as f32) * 1000.0).round() / 10.0;
        let world_y = y_base + ((1.0 - frac_from_top) * rec_h as f32).round() as i32;
        datum_y_pcts.push(img_y_pct);
        datum_y_blocks.push(world_y);
    }
    let eave_frac_from_top = datum_dys
        .iter()
        .copied()
        .find(|&dy| dy >= fh * 15 / 100 && dy <= fh * 58 / 100)
        .map(|dy| dy as f32 / fh as f32)
        .unwrap_or(0.38);
    let y_eave = y_base + ((1.0 - eave_frac_from_top) * rec_h as f32).round() as i32;
    let y_plinth = y_base + (rec_h / 10).clamp(1, 3);

    // 2C. Vertical Bay / Column Rhythm via Autocorrelation of V-Profile in Mid Facade Band!
    let mid_y0 = y0 + (fh * 30 / 100);
    let mid_y1 = (y0 + (fh * 84 / 100)).max(mid_y0 + 2).min(y1);
    let mut v_prof = vec![0.0f32; fw];
    for (dx, slot) in v_prof.iter_mut().enumerate().take(fw) {
        let x = x0 + dx;
        let mut s = 0.0f32;
        for y in mid_y0..mid_y1 {
            s += gx_buf[y * w + x].abs();
        }
        *slot = s / (mid_y1 - mid_y0).max(1) as f32;
    }
    let v_mean = v_prof.iter().sum::<f32>() / fw as f32;
    let v_zero: Vec<f32> = v_prof.iter().map(|&v| v - v_mean).collect();
    let v_var: f32 = v_zero.iter().map(|v| v * v).sum::<f32>().max(1e-4);

    let min_lag = (fw / 14).max(4);
    let max_lag = (fw / 3).max(min_lag + 1).min(fw.saturating_sub(2));
    let mut best_lag = 0usize;
    let mut best_corr = 0.12f32;
    for lag in min_lag..=max_lag {
        let mut acc = 0.0f32;
        for i in 0..(fw - lag) {
            acc += v_zero[i] * v_zero[i + lag];
        }
        let corr = acc / v_var;
        if corr > best_corr {
            best_corr = corr;
            best_lag = lag;
        }
    }
    let detected_bays = if best_lag > 0 {
        ((fw as f32 / best_lag as f32).round() as i32).clamp(2, 16)
    } else {
        3
    };
    let bay_spacing_pct = if best_lag > 0 {
        ((best_lag as f32 / fw as f32) * 1000.0).round() / 10.0
    } else {
        33.3
    };

    // 2D. Dominant Roof Pitch Angle (10..82 deg) -> Exact Vanilla Stair/Slab Stepping Recipe!
    let roof_y1 = (y0 + (fh * 44 / 100)).max(y0 + 3).min(y1);
    let mut pitch_bins = [0.0f32; 18]; // 5-deg bins covering 0..90 deg slope
    for y in y0..roof_y1 {
        for x in x0..x1 {
            let gx = gx_buf[y * w + x];
            let gy = gy_buf[y * w + x];
            let mag = (gx * gx + gy * gy).sqrt();
            if mag < 42.0 {
                continue;
            }
            // Edge tangent angle relative to horizontal: tangent = (-gy, gx) -> slope = atan(|gx| / |gy|)
            let slope_deg = gx.abs().atan2(gy.abs().max(1e-4)).to_degrees();
            if (12.0..=82.0).contains(&slope_deg) {
                let b = ((slope_deg / 5.0) as usize).min(17);
                pitch_bins[b] += mag;
            }
        }
    }
    let (best_bin, best_w) = pitch_bins
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(i, &v)| (i, v))
        .unwrap_or((9, 0.0));
    let roof_pitch_deg = if best_w > 1.0 {
        (best_bin as f32 * 5.0 + 2.5).round()
    } else {
        45.0
    };
    let mc_roof_recipe = if roof_pitch_deg < 22.0 {
        "flat_or_low_slab (1:3 slabs, <22 deg)"
    } else if roof_pitch_deg < 35.0 {
        "gentle_slab_stair (1:2 alternating slab+block, ~27 deg)"
    } else if roof_pitch_deg < 53.0 {
        "classic_full_stairs (1:1 stairs, ~45 deg)"
    } else if roof_pitch_deg < 69.0 {
        "steep_gothic_2to1 (2:1 block+stair alternating, ~63 deg)"
    } else {
        "needle_spire_ogive (3:1 vertical taper + wall/slab crockets, >68 deg)"
    };

    json!({
        "symmetry_score_pct": sym_pct,
        "mirror_axis_x_pct": mirror_x_pct,
        "symmetry_verdict": if sym_pct >= 78.0 { "BILATERAL_SYMMETRICAL" } else if sym_pct >= 62.0 { "MOSTLY_SYMMETRICAL" } else { "ASYMMETRIC_OR_OBLIQUE" },
        "detected_horizontal_bays": detected_bays,
        "bay_spacing_pct": bay_spacing_pct,
        "bay_rhythm_confidence": (best_corr * 100.0).round() / 100.0,
        "roof_pitch_deg": roof_pitch_deg,
        "mc_roof_step_recipe": mc_roof_recipe,
        "horizontal_datum_y_pcts": datum_y_pcts,
        "suggested_y_datum_table": {
            "y_ground": y_base,
            "y_plinth": y_plinth,
            "y_eave": y_eave,
            "y_ridge": y_base + rec_h,
            "detected_band_ys": datum_y_blocks
        }
    })
}

// ============================================================================
// #3. Chromatic Adaptation Albedo De-Biasing & Auto Lighting Inference
// ============================================================================

pub(crate) struct LightingProfile {
    pub inferred_time_of_day: String,
    pub color_cast_verdict: String,
    pub wb_gains: [f32; 3],
    pub mean_bg_rgb: [u8; 3],
}

pub(crate) fn estimate_lighting_and_wb(img: &RgbaImage, fg_mask_96x72: &[bool]) -> LightingProfile {
    let small = image::imageops::resize(img, 96, 72, FilterType::Triangle);
    let (mut bg_r, mut bg_g, mut bg_b, mut bg_n) = (0.0f32, 0.0f32, 0.0f32, 0usize);
    let mut hi_pixels: Vec<(f32, [f32; 3])> = Vec::new();
    let (mut fg_lum_sum, mut fg_n) = (0.0f32, 0usize);

    for y in 0..72usize {
        for x in 0..96usize {
            let p = small.get_pixel(x as u32, y as u32);
            if p[3] < 128 {
                continue;
            }
            let r = p[0] as f32;
            let g = p[1] as f32;
            let b = p[2] as f32;
            let lum = 0.299 * r + 0.587 * g + 0.114 * b;
            let idx = y * 96 + x;
            let is_fg = idx < fg_mask_96x72.len() && fg_mask_96x72[idx];
            if !is_fg {
                bg_r += r;
                bg_g += g;
                bg_b += b;
                bg_n += 1;
            } else {
                fg_lum_sum += lum;
                fg_n += 1;
                // Collect near-neutral highlights for specular/white-point chromatic adaptation
                let cmax = r.max(g).max(b);
                let cmin = r.min(g).min(b);
                let sat = if cmax > 1.0 {
                    (cmax - cmin) / cmax
                } else {
                    0.0
                };
                if lum > 90.0 && sat < 0.34 {
                    hi_pixels.push((lum, [r, g, b]));
                }
            }
        }
    }

    let bg_avg = if bg_n > 10 {
        [bg_r / bg_n as f32, bg_g / bg_n as f32, bg_b / bg_n as f32]
    } else {
        [150.0, 185.0, 225.0]
    };
    let bg_lum = 0.299 * bg_avg[0] + 0.587 * bg_avg[1] + 0.114 * bg_avg[2];
    let fg_lum = if fg_n > 0 {
        fg_lum_sum / fg_n as f32
    } else {
        bg_lum
    };
    let warmth = (bg_avg[0] - bg_avg[2]) / 255.0;

    let inferred_tod = if bg_lum < 48.0 && fg_lum < 85.0 {
        "night"
    } else if bg_lum < 95.0 && warmth < 0.06 {
        "twilight"
    } else if warmth > 0.14 && bg_lum < 195.0 {
        "sunset"
    } else {
        "day"
    };

    // Estimate gentle Von Kries white-balance gains from top 25% brightest near-neutral pixels
    hi_pixels.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let take_n = (hi_pixels.len() / 4).clamp(1, hi_pixels.len().max(1));
    let gains = if hi_pixels.len() >= 8 {
        let (mut sr, mut sg, mut sb) = (0.0f32, 0.0f32, 0.0f32);
        for &(_, rgb) in hi_pixels.iter().take(take_n) {
            sr += rgb[0];
            sg += rgb[1];
            sb += rgb[2];
        }
        let inv = 1.0 / take_n as f32;
        let (mr, mg, mb) = (sr * inv, sg * inv, sb * inv);
        let target = (mr + mg + mb) / 3.0;
        // Blend 65% toward neutral white balance, clamped tightly so vibrant natural materials stay vivid!
        let gr = (1.0 + ((target / mr.max(10.0)) - 1.0) * 0.65).clamp(0.80, 1.26);
        let gg = (1.0 + ((target / mg.max(10.0)) - 1.0) * 0.65).clamp(0.85, 1.18);
        let gb = (1.0 + ((target / mb.max(10.0)) - 1.0) * 0.65).clamp(0.80, 1.26);
        [gr, gg, gb]
    } else {
        [1.0, 1.0, 1.0]
    };

    let cast = if gains[2] < 0.91 && gains[0] > 1.05 {
        "COOL_CYAN_SHADER_HAZE"
    } else if gains[0] < 0.91 && gains[2] > 1.05 {
        "WARM_GOLDEN_HOUR_CAST"
    } else if fg_lum < 85.0 {
        "DARK_SHADOWED"
    } else {
        "NEUTRAL_DAYLIGHT"
    };

    LightingProfile {
        inferred_time_of_day: inferred_tod.to_string(),
        color_cast_verdict: cast.to_string(),
        wb_gains: [
            (gains[0] * 100.0).round() / 100.0,
            (gains[1] * 100.0).round() / 100.0,
            (gains[2] * 100.0).round() / 100.0,
        ],
        mean_bg_rgb: [
            bg_avg[0].round().clamp(0.0, 255.0) as u8,
            bg_avg[1].round().clamp(0.0, 255.0) as u8,
            bg_avg[2].round().clamp(0.0, 255.0) as u8,
        ],
    }
}

pub(crate) fn apply_chromatic_adaptation(img: &RgbaImage, gains: [f32; 3]) -> RgbaImage {
    let mut out = img.clone();
    // Subtle shadow lift + Von Kries gains -> cleaner true material albedo!
    for p in out.pixels_mut() {
        let r = (p[0] as f32 * gains[0]).clamp(0.0, 255.0);
        let g = (p[1] as f32 * gains[1]).clamp(0.0, 255.0);
        let b = (p[2] as f32 * gains[2]).clamp(0.0, 255.0);
        p[0] = r.round() as u8;
        p[1] = g.round() as u8;
        p[2] = b.round() as u8;
    }
    out
}

/// Extract Sunlit + Shadow Paired Vanilla Architectural Swatches from Albedo-normalized ROI!
pub(crate) fn extract_albedo_paired_band_palette(
    albedo: &RgbaImage,
    roi: [f32; 4],
    k_clusters: usize,
    swatches: &VanillaSwatchIndex,
) -> Vec<Value> {
    let w = albedo.width().max(1);
    let h = albedo.height().max(1);
    let x0 = ((roi[0].clamp(0.0, 1.0) * w as f32).floor() as u32).min(w - 1);
    let y0 = ((roi[1].clamp(0.0, 1.0) * h as f32).floor() as u32).min(h - 1);
    let x1 = ((roi[2].clamp(0.0, 1.0) * w as f32).ceil() as u32).clamp(x0 + 1, w);
    let y1 = ((roi[3].clamp(0.0, 1.0) * h as f32).ceil() as u32).clamp(y0 + 1, h);
    let step_x = ((x1 - x0) / 40).max(1);
    let step_y = ((y1 - y0) / 40).max(1);
    let mut samples: Vec<[f32; 3]> = Vec::new();
    let mut y = y0;
    while y < y1 {
        let mut x = x0;
        while x < x1 {
            let p = albedo.get_pixel(x, y);
            if p[3] >= 128 {
                samples.push(rgb_to_oklab([p[0], p[1], p[2]]));
            }
            x += step_x;
        }
        y += step_y;
    }
    if samples.is_empty() {
        return Vec::new();
    }
    let k = k_clusters.clamp(1, 4).min(samples.len());
    samples.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap_or(std::cmp::Ordering::Equal));
    let mut centers: Vec<[f32; 3]> = (0..k)
        .map(|i| samples[(((i * 2 + 1) * samples.len()) / (2 * k)).min(samples.len() - 1)])
        .collect();
    let mut counts = vec![0usize; k];
    for _ in 0..6 {
        let mut sums = vec![[0.0f32; 3]; k];
        counts.fill(0);
        for &s in &samples {
            let mut best = 0usize;
            let mut bd = f32::MAX;
            for (ci, &c) in centers.iter().enumerate() {
                let d = lab_dist2(s, c);
                if d < bd {
                    bd = d;
                    best = ci;
                }
            }
            sums[best][0] += s[0];
            sums[best][1] += s[1];
            sums[best][2] += s[2];
            counts[best] += 1;
        }
        for ci in 0..k {
            if counts[ci] > 0 {
                let inv = 1.0 / counts[ci] as f32;
                centers[ci] = [sums[ci][0] * inv, sums[ci][1] * inv, sums[ci][2] * inv];
            }
        }
    }
    let total = samples.len() as f32;
    let mut clusters: Vec<(usize, [f32; 3])> = counts
        .into_iter()
        .zip(centers)
        .filter(|(c, _)| *c > 0)
        .collect();
    clusters.sort_by_key(|b| std::cmp::Reverse(b.0));
    clusters
        .into_iter()
        .map(|(cnt, lab)| {
            let rgb = oklab_to_rgb(lab);
            let shadow_lab = [
                (lab[0] - 0.085).clamp(0.08, 0.96),
                lab[1] * 0.92,
                lab[2] * 0.92,
            ];
            json!({
                "albedo_hex": format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]),
                "pct": ((cnt as f32 / total) * 1000.0).round() / 10.0,
                "sunlit_vanilla": swatches.top_matches(lab, 2),
                "shadow_companion": swatches.top_matches(shadow_lab, 2),
            })
        })
        .collect()
}

pub(crate) fn lighting_profile_json(lp: &LightingProfile) -> Value {
    json!({
        "inferred_time_of_day": lp.inferred_time_of_day,
        "color_cast_verdict": lp.color_cast_verdict,
        "wb_gains_rgb": lp.wb_gains,
        "mean_backdrop_hex": format!("#{:02X}{:02X}{:02X}", lp.mean_bg_rgb[0], lp.mean_bg_rgb[1], lp.mean_bg_rgb[2]),
    })
}

// ============================================================================
// #4. Auto-Camera Pose Fitting + Semantic Diff Overlay + Z-Buffer 3D Fix Boxes
// ============================================================================

/// Fast 2-stage coarse-to-fine coordinate descent refining `(cam, fov)` against `ref_img`
/// by maximizing Foreground Silhouette IoU + Edge Overlap on fast low-res renders!
pub fn auto_match_camera_pose(
    world: &World,
    ref_path: &Path,
    init_view: &crate::raycast::CameraView<'_>,
) -> Result<([f32; 3], f32, Value), String> {
    let crate::raycast::CameraView {
        cam: init_cam,
        look_at,
        fov_deg: init_fov,
        max_dist,
        time_of_day,
        clip_y,
        ..
    } = *init_view;
    let raw = std::fs::read(ref_path)
        .map_err(|e| format!("auto_match_camera failed reading {:?}: {}", ref_path, e))?;
    let ref_img = crate::io_guard::decode_image_standard(&raw)
        .map_err(|e| format!("auto_match_camera failed decoding {:?}: {}", ref_path, e))?
        .to_rgba8();

    let (gw, gh) = (96u32, 72u32);
    let m_ref = clean_foreground_mask_components(
        &extract_foreground_mask_raw(&ref_img, gw, gh),
        gw as usize,
        gh as usize,
    );
    let ref_small = image::imageops::resize(&ref_img, gw, gh, FilterType::Triangle);
    let e_ref = compute_sobel_edges(&ref_small);

    let dx = init_cam[0] - look_at[0];
    let dy = init_cam[1] - look_at[1];
    let dz = init_cam[2] - look_at[2];
    let dist0 = (dx * dx + dy * dy + dz * dz).sqrt().max(2.0);
    let mut best_yaw = dz.atan2(dx);
    let mut best_pitch = (dy / dist0).clamp(-0.96, 0.96).asin();
    let mut best_dist = dist0;
    let mut best_fov = init_fov;
    let is_ortho = init_fov < 0.0;

    let score_pose = |yaw: f32, pitch: f32, dist: f32, fov_v: f32| -> (f32, f32, [f32; 3]) {
        let cp = pitch.cos();
        let cam = [
            look_at[0] + dist * cp * yaw.cos(),
            look_at[1] + dist * pitch.sin(),
            look_at[2] + dist * cp * yaw.sin(),
        ];
        let png = render_camera_png(
            world,
            &crate::raycast::CameraView::new(
                cam,
                look_at,
                fov_v,
                [224, 140],
                max_dist,
                time_of_day,
                clip_y,
            ),
        );
        let Ok(ren_dyn) = crate::io_guard::decode_image_standard(&png) else {
            return (0.0, 0.0, cam);
        };
        let ren_im = ren_dyn.to_rgba8();
        let m_ren = clean_foreground_mask_components(
            &extract_foreground_mask_raw(&ren_im, gw, gh),
            gw as usize,
            gh as usize,
        );
        let ren_sm = image::imageops::resize(&ren_im, gw, gh, FilterType::Triangle);
        let e_ren = compute_sobel_edges(&ren_sm);

        let (mut inter, mut union, mut e_hit, mut e_tot) = (0usize, 0usize, 0usize, 0usize);
        for i in 0..(gw as usize * gh as usize) {
            if m_ref[i] && m_ren[i] {
                inter += 1;
            }
            if m_ref[i] || m_ren[i] {
                union += 1;
            }
            if e_ref[i] > 42 {
                e_tot += 1;
                if e_ren[i] > 32 {
                    e_hit += 1;
                }
            }
        }
        let iou = if union > 0 {
            inter as f32 / union as f32
        } else {
            0.0
        };
        let edge_ov = if e_tot > 0 {
            e_hit as f32 / e_tot as f32
        } else {
            0.0
        };
        (iou * 0.72 + edge_ov * 0.28, iou * 100.0, cam)
    };

    let (mut best_score, iou_before, mut best_cam) =
        score_pose(best_yaw, best_pitch, best_dist, best_fov);
    let mut best_iou = iou_before;

    // 2 coarse-to-fine coordinate descent sweeps (yaw, pitch, distance/ortho-scale, fov)
    for &(dyaw, dpitch, dscale) in &[(0.16f32, 0.11f32, 0.18f32), (0.06f32, 0.045f32, 0.07f32)] {
        // Yaw
        for sgn in [-1.0f32, 1.0] {
            let cy = best_yaw + sgn * dyaw;
            let (sc, iou, cm) = score_pose(cy, best_pitch, best_dist, best_fov);
            if sc > best_score + 0.004 {
                best_score = sc;
                best_iou = iou;
                best_yaw = cy;
                best_cam = cm;
            }
        }
        // Pitch
        for sgn in [-1.0f32, 1.0] {
            let cp = (best_pitch + sgn * dpitch).clamp(-1.25, 1.35);
            let (sc, iou, cm) = score_pose(best_yaw, cp, best_dist, best_fov);
            if sc > best_score + 0.004 {
                best_score = sc;
                best_iou = iou;
                best_pitch = cp;
                best_cam = cm;
            }
        }
        // Distance or Ortho Scale
        for sgn in [-1.0f32, 1.0] {
            if is_ortho {
                let nf = (best_fov * (1.0 + sgn * dscale)).clamp(-1200.0, -2.0);
                let (sc, iou, cm) = score_pose(best_yaw, best_pitch, best_dist, nf);
                if sc > best_score + 0.004 {
                    best_score = sc;
                    best_iou = iou;
                    best_fov = nf;
                    best_cam = cm;
                }
            } else {
                let nd = (best_dist * (1.0 + sgn * dscale)).clamp(3.0, max_dist * 0.9);
                let (sc, iou, cm) = score_pose(best_yaw, best_pitch, nd, best_fov);
                if sc > best_score + 0.004 {
                    best_score = sc;
                    best_iou = iou;
                    best_dist = nd;
                    best_cam = cm;
                }
            }
        }
        // Perspective FOV micro-tune
        if !is_ortho {
            for sgn in [-1.0f32, 1.0] {
                let nf = (best_fov + sgn * (dscale * 38.0)).clamp(24.0, 82.0);
                let (sc, iou, cm) = score_pose(best_yaw, best_pitch, best_dist, nf);
                if sc > best_score + 0.004 {
                    best_score = sc;
                    best_iou = iou;
                    best_fov = nf;
                    best_cam = cm;
                }
            }
        }
    }

    let report = json!({
        "initial_cam": [init_cam[0].round(), init_cam[1].round(), init_cam[2].round()],
        "matched_cam": [(best_cam[0] * 10.0).round() / 10.0, (best_cam[1] * 10.0).round() / 10.0, (best_cam[2] * 10.0).round() / 10.0],
        "matched_fov": (best_fov * 10.0).round() / 10.0,
        "iou_before_pct": (iou_before * 10.0).round() / 10.0,
        "iou_after_pct": (best_iou * 10.0).round() / 10.0,
    });
    Ok((best_cam, best_fov, report))
}

/// Overlay 3-channel Semantic Diff directly onto the render panel:
/// - CYAN (#00E5FF)    = MISSING MASS (in Reference silhouette, empty sky in Render)
/// - MAGENTA (#FF2E93) = EXCESS MASS  (in Render silhouette, empty backdrop in Reference)
/// - AMBER (#FFB300)   = COLOR/MATERIAL DRIFT (both foreground, high Oklab delta > 0.16)
pub fn overlay_semantic_diff_on_render(ref_panel: &RgbaImage, ren_panel: &mut RgbaImage) {
    let w = ren_panel.width().min(ref_panel.width());
    let h = ren_panel.height().min(ref_panel.height());
    let (gw, gh) = (96usize, 72usize);
    let m_ref = clean_foreground_mask_components(
        &extract_foreground_mask_raw(ref_panel, gw as u32, gh as u32),
        gw,
        gh,
    );
    let m_ren = clean_foreground_mask_components(
        &extract_foreground_mask_raw(ren_panel, gw as u32, gh as u32),
        gw,
        gh,
    );
    for y in 0..h {
        let gy = ((y as usize * gh) / h.max(1) as usize).min(gh - 1);
        for x in 0..w {
            let gx = ((x as usize * gw) / w.max(1) as usize).min(gw - 1);
            let idx = gy * gw + gx;
            let a = m_ref[idx];
            let b = m_ren[idx];
            if a && !b {
                blend_px(ren_panel, x as i32, y as i32, [0, 229, 255], 0.44);
            } else if !a && b {
                blend_px(ren_panel, x as i32, y as i32, [255, 46, 147], 0.42);
            } else if a && b {
                let p1 = ref_panel.get_pixel(x, y);
                let p2 = ren_panel.get_pixel(x, y);
                let d = lab_dist2(
                    rgb_to_oklab([p1[0], p1[1], p1[2]]),
                    rgb_to_oklab([p2[0], p2[1], p2[2]]),
                )
                .sqrt();
                if d > 0.16 {
                    let al = ((d - 0.16) * 2.2).clamp(0.18, 0.52);
                    blend_px(ren_panel, x as i32, y as i32, [255, 179, 0], al);
                }
            }
        }
    }
    let bh = ren_panel.height() as i32;
    draw_text_badge(
        ren_panel,
        [8, bh - 22],
        "CYAN=MISSING  MAGENTA=EXCESS  AMBER=COLOR DRIFT",
        1,
        [255, 255, 255],
        [10, 16, 28],
        0.84,
    );
}

/// Depth-Unprojected 3D Actionable Repair Radar:
/// Maps the worst 2D visual errors (COLOR_MISMATCH, EXCESS_MASS, MISSING_MASS) directly through
/// Ouranix's Z-buffer raycaster into exact 3D world-space `[x0,y0,z0,x1,y1,z1]` fix boxes!
pub fn compute_3d_fix_boxes(
    world: &World,
    ref_panel: &RgbaImage,
    ren_panel: &RgbaImage,
    view: &crate::raycast::CameraView<'_>,
) -> Vec<Value> {
    let (gw, gh) = (96u32, 72u32);
    let depth_view = crate::raycast::CameraView {
        width: gw,
        height: gh,
        ..*view
    };
    let hits = sample_camera_depth_grid(world, &depth_view);
    let m_ref = clean_foreground_mask_components(
        &extract_foreground_mask_raw(ref_panel, gw, gh),
        gw as usize,
        gh as usize,
    );
    let m_ren = clean_foreground_mask_components(
        &extract_foreground_mask_raw(ren_panel, gw, gh),
        gw as usize,
        gh as usize,
    );

    let lp = estimate_lighting_and_wb(ref_panel, &m_ref);
    let ref_albedo = apply_chromatic_adaptation(ref_panel, lp.wb_gains);
    let ref_sm = image::imageops::resize(&ref_albedo, gw, gh, FilterType::Triangle);
    let ren_sm = image::imageops::resize(ren_panel, gw, gh, FilterType::Triangle);
    let swatches = VanillaSwatchIndex::from_palette(&world.palette);

    let cols = ['A', 'B', 'C'];
    let mut boxes_out: Vec<(f32, Value)> = Vec::new();
    let gw_u = gw as usize;
    let gh_u = gh as usize;

    for r in 0..3usize {
        for (c, &col_ch) in cols.iter().enumerate() {
            let x0 = (gw_u * c) / 3;
            let x1 = (gw_u * (c + 1)) / 3;
            let y0 = (gh_u * r) / 3;
            let y1 = (gh_u * (r + 1)) / 3;
            let cell_name = format!("{}{}", col_ch, r + 1);

            let mut color_pts: Vec<([i32; 3], u16)> = Vec::new();
            let mut color_ref_lab = [0.0f32; 3];
            let mut color_delta_sum = 0.0f32;
            let mut excess_pts: Vec<([i32; 3], u16)> = Vec::new();
            let mut missing_cnt = 0usize;
            let mut cell_tot = 0usize;

            for gy in y0..y1 {
                for gx in x0..x1 {
                    cell_tot += 1;
                    let idx = gy * gw_u + gx;
                    let a = m_ref[idx];
                    let b = m_ren[idx];
                    if a && !b {
                        missing_cnt += 1;
                    } else if !a && b {
                        if let Some(hit) = hits[idx] {
                            excess_pts.push(hit);
                        }
                    } else if a && b {
                        let p1 = ref_sm.get_pixel(gx as u32, gy as u32);
                        let p2 = ren_sm.get_pixel(gx as u32, gy as u32);
                        let l1 = rgb_to_oklab([p1[0], p1[1], p1[2]]);
                        let l2 = rgb_to_oklab([p2[0], p2[1], p2[2]]);
                        let d = lab_dist2(l1, l2).sqrt();
                        if d > 0.14
                            && let Some(hit) = hits[idx]
                        {
                            color_pts.push(hit);
                            color_ref_lab[0] += l1[0];
                            color_ref_lab[1] += l1[1];
                            color_ref_lab[2] += l1[2];
                            color_delta_sum += d;
                        }
                    }
                }
            }

            let summarize_box = |pts: &[([i32; 3], u16)]| -> ([i32; 6], Vec<String>) {
                let (mut bx0, mut by0, mut bz0) = (i32::MAX, i32::MAX, i32::MAX);
                let (mut bx1, mut by1, mut bz1) = (i32::MIN, i32::MIN, i32::MIN);
                let mut freq: HashMap<&str, usize> = HashMap::new();
                for &(pos, bid) in pts {
                    bx0 = bx0.min(pos[0]);
                    by0 = by0.min(pos[1]);
                    bz0 = bz0.min(pos[2]);
                    bx1 = bx1.max(pos[0]);
                    by1 = by1.max(pos[1]);
                    bz1 = bz1.max(pos[2]);
                    let bn = world.palette.vis(bid).base_name.as_str();
                    *freq.entry(bn).or_insert(0) += 1;
                }
                let mut pairs: Vec<(&str, usize)> = freq.into_iter().collect();
                pairs.sort_by_key(|b| std::cmp::Reverse(b.1));
                let top_cur: Vec<String> = pairs
                    .into_iter()
                    .take(2)
                    .map(|(s, _)| s.to_string())
                    .collect();
                ([bx0, by0, bz0, bx1, by1, bz1], top_cur)
            };

            // Report significant COLOR_MISMATCH 3D world box
            if color_pts.len() >= (cell_tot / 12).max(8) {
                let inv = 1.0 / color_pts.len() as f32;
                let mean_lab = [
                    color_ref_lab[0] * inv,
                    color_ref_lab[1] * inv,
                    color_ref_lab[2] * inv,
                ];
                let mean_delta = ((color_delta_sum * inv) * 100.0).round() / 100.0;
                let (wbox, cur_blocks) = summarize_box(&color_pts);
                let sug: Vec<String> = swatches
                    .top_matches(mean_lab, 2)
                    .into_iter()
                    .filter_map(|v| v["block"].as_str().map(|s| s.to_string()))
                    .collect();
                let score = color_pts.len() as f32 * mean_delta;
                boxes_out.push((
                    score,
                    json!({
                        "issue": "COLOR_MISMATCH",
                        "cell": cell_name,
                        "mean_oklab_delta": mean_delta,
                        "world_box": wbox,
                        "current_blocks": cur_blocks,
                        "suggested_vanilla": sug,
                    }),
                ));
            }
            // Report significant EXCESS_MASS 3D world box
            if excess_pts.len() >= (cell_tot / 8).max(12) {
                let (wbox, cur_blocks) = summarize_box(&excess_pts);
                let pct =
                    ((excess_pts.len() as f32 / cell_tot.max(1) as f32) * 1000.0).round() / 10.0;
                boxes_out.push((
                    excess_pts.len() as f32 * 0.45,
                    json!({
                        "issue": "EXCESS_MASS",
                        "cell": cell_name,
                        "cell_coverage_pct": pct,
                        "world_box": wbox,
                        "current_blocks": cur_blocks,
                        "action": "Trim or step back silhouette inside world_box to match reference contour"
                    }),
                ));
            }
            // Report significant MISSING_MASS cell (with anchor center near look_at plane!)
            if missing_cnt >= (cell_tot / 7).max(16) {
                let pct = ((missing_cnt as f32 / cell_tot.max(1) as f32) * 1000.0).round() / 10.0;
                boxes_out.push((
                    missing_cnt as f32 * 0.40,
                    json!({
                        "issue": "MISSING_MASS",
                        "cell": cell_name,
                        "cell_coverage_pct": pct,
                        "action": format!("Add missing architectural mass in cell {} (cyan region in semantic overlay)", cell_name)
                    }),
                ));
            }
        }
    }

    boxes_out.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    boxes_out.into_iter().take(4).map(|(_, v)| v).collect()
}

// ============================================================================
// #5. Adaptive Salient Detail Auto-Zoom + Multi-Frame Auto-Curation (`auto_curate`)
// ============================================================================

/// Detect Top-4 highest-detail non-overlapping architectural regions (portals, rose windows, spires, trims)
/// using a Sobel edge-energy integral image + Non-Maximum Suppression!
pub(crate) fn detect_salient_detail_regions(
    img: &RgbaImage,
    fg_mask_96x72: &[bool],
) -> Vec<[f32; 4]> {
    let (gw, gh) = (96usize, 72usize);
    let sm = image::imageops::resize(img, gw as u32, gh as u32, FilterType::Triangle);
    let edges = compute_sobel_edges(&sm);

    // Integral image of foreground-weighted Sobel edge energy
    let mut sat = vec![0.0f32; (gw + 1) * (gh + 1)];
    for y in 0..gh {
        let mut row_s = 0.0f32;
        for x in 0..gw {
            let idx = y * gw + x;
            let e = edges[idx] as f32;
            let wgt = if idx < fg_mask_96x72.len() && fg_mask_96x72[idx] {
                1.0
            } else {
                0.08
            };
            row_s += e * wgt;
            sat[(y + 1) * (gw + 1) + (x + 1)] = sat[y * (gw + 1) + (x + 1)] + row_s;
        }
    }

    let win_w = 28usize; // ~29% image width
    let win_h = 22usize; // ~30% image height
    let mut cands: Vec<(f32, usize, usize)> = Vec::new();
    for y in (2..=(gh.saturating_sub(win_h + 2))).step_by(3) {
        for x in (2..=(gw.saturating_sub(win_w + 2))).step_by(3) {
            let x2 = x + win_w;
            let y2 = y + win_h;
            let sum = sat[y2 * (gw + 1) + x2] - sat[y * (gw + 1) + x2] - sat[y2 * (gw + 1) + x]
                + sat[y * (gw + 1) + x];
            cands.push((sum, x, y));
        }
    }
    cands.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

    let mut chosen: Vec<(usize, usize)> = Vec::new();
    for (_, cx, cy) in cands {
        let overlaps = chosen.iter().any(|&(px, py)| {
            let ix0 = cx.max(px);
            let iy0 = cy.max(py);
            let ix1 = (cx + win_w).min(px + win_w);
            let iy1 = (cy + win_h).min(py + win_h);
            if ix1 <= ix0 || iy1 <= iy0 {
                return false;
            }
            let inter = (ix1 - ix0) * (iy1 - iy0);
            let area = win_w * win_h;
            (inter as f32 / (2 * area - inter).max(1) as f32) > 0.20
        });
        if !overlaps {
            chosen.push((cx, cy));
            if chosen.len() >= 4 {
                break;
            }
        }
    }
    if chosen.is_empty() {
        return vec![
            [0.15, 0.15, 0.55, 0.55],
            [0.45, 0.15, 0.85, 0.55],
            [0.15, 0.45, 0.55, 0.85],
            [0.45, 0.45, 0.85, 0.85],
        ];
    }
    chosen
        .into_iter()
        .map(|(x, y)| {
            [
                ((x as f32 / gw as f32) * 1000.0).round() / 1000.0,
                ((y as f32 / gh as f32) * 1000.0).round() / 1000.0,
                (((x + win_w) as f32 / gw as f32) * 1000.0).round() / 1000.0,
                (((y + win_h) as f32 / gh as f32) * 1000.0).round() / 1000.0,
            ]
        })
        .collect()
}

pub(crate) fn render_salient_crops_sheet(
    src: &RgbaImage,
    albedo: &RgbaImage,
    rois: &[[f32; 4]],
    swatches: &VanillaSwatchIndex,
    out_w: u32,
    out_h: u32,
) -> (RgbaImage, Vec<Value>) {
    let pw = (out_w / 2).max(320);
    let ph = (out_h / 2).max(240);
    let mut sheet: RgbaImage =
        ImageBuffer::from_pixel(pw * 2 + 4, ph * 2 + 4, Rgba([16, 22, 34, 255]));
    let mut details = Vec::new();
    let offsets = [(0u32, 0u32), (pw + 4, 0), (0, ph + 4), (pw + 4, ph + 4)];

    for (i, &roi) in rois.iter().take(4).enumerate() {
        let mut tile = crop_region_rgba(src, roi, pw, ph);
        let tag = format!(
            "S{} DETAIL {:.0}%-{:.0}%X {:.0}%-{:.0}%Y",
            i + 1,
            roi[0] * 100.0,
            roi[2] * 100.0,
            roi[1] * 100.0,
            roi[3] * 100.0
        );
        draw_text_badge(
            &mut tile,
            [8, 8],
            &tag,
            1,
            [254, 240, 138],
            [10, 16, 28],
            0.85,
        );
        let (ox, oy) = offsets[i];
        for y in 0..ph {
            for x in 0..pw {
                sheet.put_pixel(ox + x, oy + y, *tile.get_pixel(x, y));
            }
        }
        details.push(json!({
            "id": format!("S{}", i + 1),
            "roi_normalized": roi,
            "albedo_palette": extract_albedo_paired_band_palette(albedo, roi, 3, swatches),
        }));
    }
    (sheet, details)
}

/// Overlay numbered golden target boxes for Top-4 Salient Detail Regions onto an overview image!
pub(crate) fn draw_salient_boxes_overlay(img: &mut RgbaImage, rois: &[[f32; 4]]) {
    let w = img.width() as f32;
    let h = img.height() as f32;
    for (i, &roi) in rois.iter().take(4).enumerate() {
        let x0 = (roi[0] * w).round() as i32;
        let y0 = (roi[1] * h).round() as i32;
        let x1 = ((roi[2] * w).round() as i32).min(img.width() as i32 - 1);
        let y1 = ((roi[3] * h).round() as i32).min(img.height() as i32 - 1);
        draw_line_blend(img, x0, y0, x1, y0, [255, 215, 64], 0.88);
        draw_line_blend(img, x0, y1, x1, y1, [255, 215, 64], 0.88);
        draw_line_blend(img, x0, y0, x0, y1, [255, 215, 64], 0.88);
        draw_line_blend(img, x1, y0, x1, y1, [255, 215, 64], 0.88);
        draw_text_badge(
            img,
            [x0 + 3, y0 + 3],
            &format!("S{}", i + 1),
            1,
            [255, 235, 120],
            [10, 16, 28],
            0.82,
        );
    }
}

/// Fast 64-bit Perceptual dHash (8x8 horizontal luminance gradient) for near-duplicate video frame dedup!
fn compute_dhash64(img: &RgbaImage) -> u64 {
    let sm = image::imageops::resize(img, 9, 8, FilterType::Triangle);
    let mut hash = 0u64;
    for y in 0..8u32 {
        for x in 0..8u32 {
            let p0 = sm.get_pixel(x, y);
            let p1 = sm.get_pixel(x + 1, y);
            let l0 = 0.299 * p0[0] as f32 + 0.587 * p0[1] as f32 + 0.114 * p0[2] as f32;
            let l1 = 0.299 * p1[0] as f32 + 0.587 * p1[1] as f32 + 0.114 * p1[2] as f32;
            if l0 < l1 {
                hash |= 1u64 << (y * 8 + x);
            }
        }
    }
    hash
}

/// Fast Laplacian sharpness variance score (rejects blurry transition/motion-smear frames!)
fn compute_sharpness_score(img: &RgbaImage) -> f32 {
    let sm = image::imageops::resize(img, 160, 90, FilterType::Triangle);
    let (w, h) = (sm.width() as usize, sm.height() as usize);
    let mut lum = vec![0.0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let p = sm.get_pixel(x as u32, y as u32);
            lum[y * w + x] = 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
        }
    }
    let mut sum = 0.0f32;
    let mut sq = 0.0f32;
    let mut cnt = 0usize;
    for y in 1..(h - 1) {
        for x in 1..(w - 1) {
            let lap = -4.0 * lum[y * w + x]
                + lum[(y - 1) * w + x]
                + lum[(y + 1) * w + x]
                + lum[y * w + x - 1]
                + lum[y * w + x + 1];
            sum += lap;
            sq += lap * lap;
            cnt += 1;
        }
    }
    let n = cnt.max(1) as f32;
    let mean = sum / n;
    ((sq / n - mean * mean).max(0.0)).sqrt()
}

/// Auto-curate 2..240+ images (from `image_dir` or large `views` array):
/// Filters blurry/fade frames (Laplacian sharpness), deduplicates near-identical frames (64-bit dHash),
/// classifies viewpoints (`front_wide | facade_closeup | oblique_34 | top_plan | interior`),
/// and greedily picks up to `max_views` maximally diverse, complementary architectural shots!
pub fn curate_multiview_candidates(
    candidates: &[MultiViewInput],
    max_views: usize,
) -> Result<(Vec<MultiViewInput>, Value), String> {
    if candidates.is_empty() {
        return Err("No candidate images found to curate".into());
    }
    let cap = max_views.clamp(2, 12);
    struct ScoredFrame {
        input: MultiViewInput,
        dhash: u64,
        sharpness: f32,
        category: String,
        fg_cov: f32,
        sym_pct: f32,
    }

    let scored: Vec<ScoredFrame> = candidates
        .par_iter()
        .take(240)
        .filter_map(|inp| {
            let raw = std::fs::read(&inp.path).ok()?;
            let img = crate::io_guard::decode_image_standard(&raw)
                .ok()?
                .to_rgba8();
            let sharp = compute_sharpness_score(&img);
            let dhash = compute_dhash64(&img);
            let m_raw = extract_foreground_mask_raw(&img, 96, 72);
            let m = clean_foreground_mask_components(&m_raw, 96, 72);
            let fg_cnt = m.iter().filter(|&&b| b).count();
            let fg_cov = fg_cnt as f32 / (96.0 * 72.0);
            // Top-row sky fraction + overall luminance
            let top_bg = (0..96).filter(|&x| !m[x]).count() as f32 / 96.0;
            let sm = image::imageops::resize(&img, 64, 48, FilterType::Triangle);
            let mut lum_sum = 0.0f32;
            let mut sym_diff = 0.0f32;
            for y in 0..48u32 {
                for x in 0..64u32 {
                    let p = sm.get_pixel(x, y);
                    lum_sum += 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
                }
                for x in 0..32u32 {
                    let pl = sm.get_pixel(x, y);
                    let pr = sm.get_pixel(63 - x, y);
                    sym_diff += ((pl[0] as f32 - pr[0] as f32).abs()
                        + (pl[1] as f32 - pr[1] as f32).abs())
                        * 0.5;
                }
            }
            let avg_lum = lum_sum / (64.0 * 48.0);
            let sym_pct =
                ((1.0 - (sym_diff / (32.0 * 48.0)) / 95.0).clamp(0.0, 1.0) * 1000.0).round() / 10.0;

            let cat = if !inp.view.is_empty() && inp.view != "auto" && inp.view != "front" {
                inp.view.clone()
            } else if avg_lum < 92.0 && top_bg < 0.20 {
                "interior".to_string()
            } else if top_bg < 0.12 && fg_cov > 0.78 {
                "top_plan".to_string()
            } else if fg_cov > 0.68 {
                "facade_closeup".to_string()
            } else if sym_pct >= 72.0 {
                "front_wide".to_string()
            } else {
                "oblique_34".to_string()
            };

            Some(ScoredFrame {
                input: inp.clone(),
                dhash,
                sharpness: (sharp * 10.0).round() / 10.0,
                category: cat,
                fg_cov: (fg_cov * 1000.0).round() / 10.0,
                sym_pct,
            })
        })
        .collect();

    if scored.is_empty() {
        return Err("Failed to decode any candidate image during auto_curate".into());
    }

    // Reject very blurry / blank fade frames (keep at least top 40% sharpest)
    let mut sharp_vals: Vec<f32> = scored.iter().map(|s| s.sharpness).collect();
    sharp_vals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let min_sharp = sharp_vals[sharp_vals.len() / 5].min(6.0);

    // Greedy category-balanced + max-diversity selection!
    let mut selected_idx: Vec<usize> = Vec::with_capacity(cap);
    let mut used_cats: HashMap<String, usize> = HashMap::new();

    while selected_idx.len() < cap {
        let mut best_i: Option<usize> = None;
        let mut best_val = -1.0f32;
        for (i, sf) in scored.iter().enumerate() {
            if selected_idx.contains(&i) {
                continue;
            }
            if sf.sharpness < min_sharp && scored.len() > cap {
                continue;
            }
            // Min Hamming distance to already-selected frames (rejects duplicates!)
            let min_ham = if selected_idx.is_empty() {
                32u32
            } else {
                selected_idx
                    .iter()
                    .map(|&j| (sf.dhash ^ scored[j].dhash).count_ones())
                    .min()
                    .unwrap_or(0)
            };
            if !selected_idx.is_empty() && min_ham <= 7 && scored.len() > cap * 2 {
                continue;
            }
            let cat_seen = *used_cats.get(&sf.category).unwrap_or(&0);
            let cat_bonus = if cat_seen == 0 {
                2.2
            } else if cat_seen == 1 {
                1.25
            } else {
                0.75
            };
            let val = (sf.sharpness.min(60.0) / 60.0 * 0.45
                + (min_ham as f32 / 32.0).min(1.0) * 0.55)
                * cat_bonus;
            if val > best_val {
                best_val = val;
                best_i = Some(i);
            }
        }
        match best_i {
            Some(i) => {
                *used_cats.entry(scored[i].category.clone()).or_insert(0) += 1;
                selected_idx.push(i);
            }
            None => break,
        }
    }

    let mut out_views = Vec::with_capacity(selected_idx.len());
    let mut report_rows = Vec::with_capacity(selected_idx.len());
    for (rank, &i) in selected_idx.iter().enumerate() {
        let sf = &scored[i];
        let mut mv = sf.input.clone();
        mv.view = sf.category.clone();
        if mv.label.is_empty() || mv.label.starts_with('V') {
            mv.label = Path::new(&mv.path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("frame")
                .to_string();
        }
        report_rows.push(json!({
            "rank": rank + 1,
            "view_class": sf.category,
            "path": sf.input.path,
            "label": mv.label,
            "sharpness": sf.sharpness,
            "fg_coverage_pct": sf.fg_cov,
            "symmetry_pct": sf.sym_pct,
        }));
        out_views.push(mv);
    }

    let summary = json!({
        "candidates_scanned": candidates.len().min(240),
        "decoded_ok": scored.len(),
        "selected_count": out_views.len(),
        "categories_covered": used_cats,
        "selected_frames": report_rows,
    });
    Ok((out_views, summary))
}

/// Collect candidate image files from a local directory (`png|jpg|jpeg|webp|bmp`, sorted alphabetically).
pub fn list_images_in_dir(dir: &Path) -> Result<Vec<MultiViewInput>, String> {
    let rd =
        std::fs::read_dir(dir).map_err(|e| format!("Failed to read image_dir {:?}: {}", dir, e))?;
    let mut paths: Vec<std::path::PathBuf> = rd
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .map(|ext| {
                        matches!(
                            ext.to_ascii_lowercase().as_str(),
                            "png" | "jpg" | "jpeg" | "webp" | "bmp"
                        )
                    })
                    .unwrap_or(false)
        })
        .collect();
    paths.sort();
    Ok(paths
        .into_iter()
        .enumerate()
        .map(|(i, p)| MultiViewInput {
            view: "auto".into(),
            label: p
                .file_stem()
                .and_then(|s| s.to_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("F{:03}", i + 1)),
            path: p.to_string_lossy().to_string(),
        })
        .collect())
}

// ============================================================================
// #6. Single-Image 2.5D Monocular Depth Layers + Colorized 3D Visual Hull
// ============================================================================

/// Pure-Rust 2.5D Monocular Architectural Depth-Layer Estimator:
/// Breaks any single reference image into 4 concrete depth planes so builds NEVER flatten into 2D cardboard walls!
pub(crate) fn estimate_25d_depth_layers(img: &RgbaImage, geom: &SilhouetteSummary) -> Value {
    let small = image::imageops::resize(img, 96, 72, FilterType::Triangle);
    let (w, h) = (96usize, 72usize);
    let edges = compute_sobel_edges(&small);
    let m = clean_foreground_mask_components(&extract_foreground_mask_raw(img, 96, 72), w, h);

    let x0 = ((geom.fg_bbox[0] / 100.0 * w as f32).floor() as usize).clamp(0, w - 1);
    let y0 = ((geom.fg_bbox[1] / 100.0 * h as f32).floor() as usize).clamp(0, h - 1);
    let x1 = ((geom.fg_bbox[2] / 100.0 * w as f32).ceil() as usize).clamp(x0 + 1, w);
    let y1 = ((geom.fg_bbox[3] / 100.0 * h as f32).ceil() as usize).clamp(y0 + 1, h);
    let fh = (y1 - y0).max(4);

    // Detect recessed dark window/portal openings inside mid facade band
    let mid_y0 = y0 + fh * 32 / 100;
    let mid_y1 = (y0 + fh * 82 / 100).min(y1);
    let (mut fg_lum_sum, mut fg_cnt) = (0.0f32, 0usize);
    for y in mid_y0..mid_y1 {
        for x in x0..x1 {
            if m[y * w + x] {
                let p = small.get_pixel(x as u32, y as u32);
                fg_lum_sum += 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
                fg_cnt += 1;
            }
        }
    }
    let mid_mean_lum = if fg_cnt > 0 {
        fg_lum_sum / fg_cnt as f32
    } else {
        140.0
    };
    let mut recessed_px = 0usize;
    for y in mid_y0..mid_y1 {
        for x in x0..x1 {
            if m[y * w + x] {
                let p = small.get_pixel(x as u32, y as u32);
                let l = 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
                if l < mid_mean_lum * 0.62 && edges[y * w + x] > 18 {
                    recessed_px += 1;
                }
            }
        }
    }
    let recess_ratio_pct = ((recessed_px as f32 / fg_cnt.max(1) as f32) * 1000.0).round() / 10.0;

    // Detect protruding lower foreground (steps, porch, wings extending wider/lower than upper facade)
    let bot_y0 = y0 + fh * 76 / 100;
    let mut bot_w = 0usize;
    let mut top_w = 0usize;
    let top_y1 = (y0 + fh * 32 / 100).min(y1);
    for x in x0..x1 {
        if (bot_y0..y1).any(|y| m[y * w + x]) {
            bot_w += 1;
        }
        if (y0..top_y1).any(|y| m[y * w + x]) {
            top_w += 1;
        }
    }
    let has_upper_setback = (top_w as f32) < (bot_w.max(1) as f32 * 0.72);
    let rec_d = geom.recommended_dims[2].max(14);
    let porch_dz = (rec_d / 6).clamp(2, 6);
    let tower_setback_dz = if has_upper_setback {
        (rec_d / 4).clamp(3, 8)
    } else {
        2
    };

    json!({
        "recessed_openings_pct": recess_ratio_pct,
        "has_upper_setback_towers": has_upper_setback,
        "recommended_depth_relief_blocks": {
            "L1_foreground_porch_steps_eaves": format!("+{} to +{} blocks IN FRONT of main facade", 1, porch_dz),
            "L2_pilasters_buttresses_frames": "+1 to +2 blocks projecting relief over wall plane",
            "L3_main_facade_wall": "0 (primary datum wall plane)",
            "L4_recessed_windows_portals": if recess_ratio_pct > 10.0 { "-2 blocks deep recessed behind stone frame" } else { "-1 block recessed behind trim" },
            "L5_upper_roof_and_rear_spires": format!("-{} to -{} blocks stepped back behind main facade", tower_setback_dz, (rec_d / 2).max(tower_setback_dz + 2))
        }
    })
}

pub type ColorizedVisualHullOutput = (Vec<([i32; 3], String)>, Vec<u8>, Value);

/// Color-Projected Multi-View Visual Hull:
/// Projects Albedo-normalized colors from every visible reference view onto the carved 3D Visual Hull surface
/// and maps each surface voxel directly to its nearest pure-Vanilla MC 1.21.11 architectural block!
pub fn colorize_visual_hull(
    palette: &Palette,
    views: &[MultiViewInput],
    voxels: &[[i32; 3]],
    dims: [usize; 3],
) -> Result<ColorizedVisualHullOutput, String> {
    let [dim_w, dim_h, dim_d] = dims;
    if voxels.is_empty() || dim_w == 0 || dim_h == 0 || dim_d == 0 {
        return Err("colorize_visual_hull requires non-empty voxels".into());
    }
    let swatches = VanillaSwatchIndex::from_palette(palette);

    struct ViewColorProj {
        view: String,
        img: RgbaImage,
        w: usize,
        h: usize,
    }
    let mut projs: Vec<ViewColorProj> = Vec::new();
    for v in views.iter().take(6) {
        let raw =
            std::fs::read(&v.path).map_err(|e| format!("Failed to read '{}': {}", v.path, e))?;
        let src = crate::io_guard::decode_image_standard(&raw)
            .map_err(|e| format!("Failed to decode '{}': {}", v.path, e))?
            .to_rgba8();
        let m_raw = extract_foreground_mask_raw(&src, 96, 72);
        let m = clean_foreground_mask_components(&m_raw, 96, 72);
        let lp = estimate_lighting_and_wb(&src, &m);
        let alb = apply_chromatic_adaptation(&src, lp.wb_gains);
        let bb = mask_bbox(&m, 96, 72);
        let roi = [
            bb[0] as f32 / 96.0,
            bb[1] as f32 / 72.0,
            (bb[2] + 1) as f32 / 96.0,
            (bb[3] + 1) as f32 / 72.0,
        ];
        let cropped = crop_region_rgba(&alb, roi, 96, 72);
        projs.push(ViewColorProj {
            view: v.view.to_ascii_lowercase(),
            img: cropped,
            w: 96,
            h: 72,
        });
    }

    let mut occ = vec![false; dim_w * dim_h * dim_d];
    for &[x, y, z] in voxels {
        if x >= 0
            && y >= 0
            && z >= 0
            && (x as usize) < dim_w
            && (y as usize) < dim_h
            && (z as usize) < dim_d
        {
            occ[(y as usize * dim_d + z as usize) * dim_w + x as usize] = true;
        }
    }
    let is_occ = |x: i32, y: i32, z: i32| -> bool {
        if x < 0
            || y < 0
            || z < 0
            || (x as usize) >= dim_w
            || (y as usize) >= dim_h
            || (z as usize) >= dim_d
        {
            return false;
        }
        occ[(y as usize * dim_d + z as usize) * dim_w + x as usize]
    };

    let mut colored: Vec<([i32; 3], String)> = Vec::with_capacity(voxels.len());
    let mut block_counts: HashMap<String, usize> = HashMap::new();
    let mut front_rgb = vec![[22u8, 30, 44]; dim_w * dim_h];
    let mut side_rgb = vec![[22u8, 30, 44]; dim_d * dim_h];

    for &[x, y, z] in voxels {
        // Keep only exposed surface shell voxels for lightweight, editable 3D color scaffold!
        let exposed = !is_occ(x - 1, y, z)
            || !is_occ(x + 1, y, z)
            || !is_occ(x, y - 1, z)
            || !is_occ(x, y + 1, z)
            || !is_occ(x, y, z - 1)
            || !is_occ(x, y, z + 1);
        if !exposed {
            continue;
        }
        let nx = (x as f32 + 0.5) / dim_w as f32;
        let vy = 1.0 - (y as f32 + 0.5) / dim_h as f32;
        let nz = (z as f32 + 0.5) / dim_d as f32;

        let mut acc_lab = [0.0f32; 3];
        let mut w_sum = 0.0f32;
        for vp in &projs {
            let (u, v, wgt) = match vp.view.as_str() {
                "front" => (nx, vy, if !is_occ(x, y, z + 1) { 2.0 } else { 0.4 }),
                "back" => (1.0 - nx, vy, if !is_occ(x, y, z - 1) { 2.0 } else { 0.4 }),
                "right" | "side" => (1.0 - nz, vy, if !is_occ(x + 1, y, z) { 2.0 } else { 0.4 }),
                "left" => (nz, vy, if !is_occ(x - 1, y, z) { 2.0 } else { 0.4 }),
                "top" | "plan" => (nx, nz, if !is_occ(x, y + 1, z) { 2.2 } else { 0.25 }),
                _ => (nx, vy, 0.8),
            };
            let px = ((u.clamp(0.0, 1.0) * (vp.w - 1) as f32).round() as u32).min(vp.w as u32 - 1);
            let py = ((v.clamp(0.0, 1.0) * (vp.h - 1) as f32).round() as u32).min(vp.h as u32 - 1);
            let p = vp.img.get_pixel(px, py);
            let lab = rgb_to_oklab([p[0], p[1], p[2]]);
            acc_lab[0] += lab[0] * wgt;
            acc_lab[1] += lab[1] * wgt;
            acc_lab[2] += lab[2] * wgt;
            w_sum += wgt;
        }
        let avg_lab = if w_sum > 0.0 {
            [acc_lab[0] / w_sum, acc_lab[1] / w_sum, acc_lab[2] / w_sum]
        } else {
            [0.7, 0.0, 0.0]
        };
        let bname = swatches
            .top_matches(avg_lab, 1)
            .into_iter()
            .next()
            .and_then(|v| v["block"].as_str().map(|s| s.to_string()))
            .unwrap_or_else(|| "smooth_quartz".to_string());
        let rgb = oklab_to_rgb(avg_lab);
        let ry = dim_h - 1 - y as usize;
        front_rgb[ry * dim_w + x as usize] = rgb;
        side_rgb[ry * dim_d + z as usize] = rgb;
        *block_counts.entry(bname.clone()).or_insert(0) += 1;
        colored.push(([x, y, z], bname));
    }

    // Render crisp 1x2 Colorized Front + Side Hull Preview PNG
    let pw = 360u32;
    let ph = 270u32;
    let mut canvas: RgbaImage = ImageBuffer::from_pixel(pw * 2 + 4, ph, Rgba([14, 20, 32, 255]));
    let draw_rgb_grid =
        |img: &mut RgbaImage, ox: u32, rw: usize, rh: usize, buf: &[[u8; 3]], tag: &str| {
            let cell = ((pw - 24) / rw.max(1) as u32)
                .min((ph - 40) / rh.max(1) as u32)
                .max(2);
            let sx0 = ox + (pw - cell * rw as u32) / 2;
            let sy0 = 26 + (ph - 30 - cell * rh as u32) / 2;
            for y in 0..rh {
                for x in 0..rw {
                    let col = buf[y * rw + x];
                    if col != [22, 30, 44] {
                        draw_rect_fill(
                            img,
                            (sx0 + x as u32 * cell) as i32,
                            (sy0 + y as u32 * cell) as i32,
                            cell as i32,
                            cell as i32,
                            col,
                            1.0,
                        );
                    }
                }
            }
            draw_text_badge(
                img,
                [ox as i32 + 8, 6],
                tag,
                1,
                [254, 240, 138],
                [10, 16, 28],
                0.85,
            );
        };
    draw_rgb_grid(
        &mut canvas,
        0,
        dim_w,
        dim_h,
        &front_rgb,
        "1 COLORIZED FRONT HULL",
    );
    draw_rgb_grid(
        &mut canvas,
        pw + 4,
        dim_d,
        dim_h,
        &side_rgb,
        "2 COLORIZED SIDE HULL",
    );

    let mut top_pal: Vec<(String, usize)> = block_counts.into_iter().collect();
    top_pal.sort_by_key(|b| std::cmp::Reverse(b.1));
    let pal_json: Vec<Value> = top_pal
        .into_iter()
        .take(12)
        .map(|(b, c)| json!({ "block": b, "voxels": c }))
        .collect();

    Ok((
        colored,
        encode_png(&canvas),
        json!({
            "colorized": true,
            "surface_shell_voxels": pal_json.iter().filter_map(|v| v["voxels"].as_u64()).sum::<u64>(),
            "hull_vanilla_palette": pal_json,
        }),
    ))
}

#[cfg(test)]
mod vision_arch_tests {
    use super::*;

    #[test]
    fn test_clean_foreground_mask_removes_small_corner_speckle() {
        let (w, h) = (32usize, 32usize);
        let mut raw = vec![false; w * h];
        // Main architectural silhouette in center (12x16 = 192 px)
        for y in 8..24 {
            for x in 10..22 {
                raw[y * w + x] = true;
            }
        }
        // Tiny 2x2 corner watermark speckle at top-left (4 px)
        raw[0] = true;
        raw[1] = true;
        raw[w] = true;
        raw[w + 1] = true;

        let cleaned = clean_foreground_mask_components(&raw, w, h);
        assert!(
            !cleaned[0] && !cleaned[1],
            "corner watermark speckle must be removed"
        );
        assert!(
            cleaned[16 * w + 16],
            "main architectural body must be preserved"
        );
        assert_eq!(mask_bbox(&cleaned, w, h), [10, 8, 21, 23]);
    }

    #[test]
    fn test_apply_chromatic_adaptation_preserves_size_and_clamps_rgb() {
        let mut img = RgbaImage::new(8, 6);
        for p in img.pixels_mut() {
            *p = Rgba([100, 120, 200, 255]);
        }
        let adapted = apply_chromatic_adaptation(&img, [1.5, 0.5, 2.0]);
        assert_eq!(adapted.dimensions(), (8, 6));
        let px = adapted.get_pixel(0, 0).0;
        assert_eq!(px[0], 150);
        assert_eq!(px[1], 60);
        assert_eq!(px[2], 255);
        assert_eq!(px[3], 255);
    }
}
