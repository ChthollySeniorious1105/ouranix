use super::*;
use image::{DynamicImage, ImageBuffer, RgbImage, Rgba, imageops::FilterType};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;

/// One named landmark correspondence `(ref_xy, render_xy)` for alignment & horizontal mirror verification.
#[derive(Debug, Clone)]
pub struct RefLandmark {
    pub name: String,
    pub ref_xy: [f64; 2],
    pub render_xy: [f64; 2],
}

/// Output bundle of `preset="ref_compare"`.
pub struct RefCompareOutput {
    pub side_by_side_png: Vec<u8>,
    pub alpha_overlay_png: Vec<u8>,
    pub meta: Value,
}

fn parse_xy_pair(v: &Value, label: &str, role: &str) -> Result<[f64; 2], String> {
    let Some(xy) = v.as_array() else {
        return Err(format!("Landmark '{}' `{}` must be [x, y].", label, role));
    };
    if xy.len() != 2 {
        return Err(format!(
            "Landmark '{}' `{}` must have 2 numeric coordinates.",
            label, role
        ));
    }
    let x = xy[0]
        .as_f64()
        .filter(|n| n.is_finite())
        .ok_or_else(|| format!("Landmark '{}' `{}` X must be finite.", label, role))?;
    let y = xy[1]
        .as_f64()
        .filter(|n| n.is_finite())
        .ok_or_else(|| format!("Landmark '{}' `{}` Y must be finite.", label, role))?;
    Ok([x, y])
}

/// Parse structured `landmarks` input cleanly in deterministic name order.
///
/// Accepts either:
/// - Array of objects: `[{"name": "left_tower", "ref_xy": [x, y], "render_xy": [x, y]}, ...]`
/// - Object map: `{"left_tower": {"ref_xy": [x, y], "render_xy": [x, y]}, ...}`
pub fn parse_ref_landmarks(raw: &Value) -> Result<Vec<RefLandmark>, String> {
    let mut by_name: BTreeMap<String, RefLandmark> = BTreeMap::new();
    match raw {
        Value::Array(arr) => {
            if arr.is_empty() {
                return Err("`landmarks` array cannot be empty when supplied.".to_string());
            }
            for (idx, item) in arr.iter().enumerate() {
                let Some(obj) = item.as_object() else {
                    return Err(format!(
                        "Invalid landmark at index {}: expected object `{{name, ref_xy, render_xy}}`.",
                        idx
                    ));
                };
                let name = obj
                    .get("name")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .unwrap_or_else(|| format!("landmark_{}", idx + 1));
                let ref_v = obj.get("ref_xy").ok_or_else(|| {
                    format!("Landmark '{}' missing required `ref_xy: [x, y]`.", name)
                })?;
                let ren_v = obj.get("render_xy").ok_or_else(|| {
                    format!("Landmark '{}' missing required `render_xy: [x, y]`.", name)
                })?;
                let ref_xy = parse_xy_pair(ref_v, &name, "ref_xy")?;
                let render_xy = parse_xy_pair(ren_v, &name, "render_xy")?;
                by_name.insert(
                    name.clone(),
                    RefLandmark {
                        name,
                        ref_xy,
                        render_xy,
                    },
                );
            }
        }
        Value::Object(map) => {
            if map.is_empty() {
                return Err("`landmarks` object cannot be empty when supplied.".to_string());
            }
            for (name, val) in map {
                let Some(obj) = val.as_object() else {
                    return Err(format!(
                        "Invalid landmark '{}': expected `{{ref_xy: [x, y], render_xy: [x, y]}}`.",
                        name
                    ));
                };
                let ref_v = obj.get("ref_xy").ok_or_else(|| {
                    format!("Landmark '{}' missing required `ref_xy: [x, y]`.", name)
                })?;
                let ren_v = obj.get("render_xy").ok_or_else(|| {
                    format!("Landmark '{}' missing required `render_xy: [x, y]`.", name)
                })?;
                let ref_xy = parse_xy_pair(ref_v, name, "ref_xy")?;
                let render_xy = parse_xy_pair(ren_v, name, "render_xy")?;
                by_name.insert(
                    name.clone(),
                    RefLandmark {
                        name: name.clone(),
                        ref_xy,
                        render_xy,
                    },
                );
            }
        }
        _ => {
            return Err(
                "Invalid `landmarks`: expected array `[{\"name\", \"ref_xy\": [x,y], \"render_xy\": [x,y]}]` or object map."
                    .to_string(),
            );
        }
    }
    Ok(by_name.into_values().collect())
}

/// Extract JPEG EXIF Orientation tag (1..=8) without external crate dependencies.
fn parse_jpeg_exif_orientation(bytes: &[u8]) -> u16 {
    if bytes.len() < 12 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return 1;
    }
    let mut pos = 2usize;
    while pos + 4 <= bytes.len() {
        if bytes[pos] != 0xFF {
            break;
        }
        while pos < bytes.len() && bytes[pos] == 0xFF {
            pos += 1;
        }
        if pos >= bytes.len() {
            break;
        }
        let marker = bytes[pos];
        pos += 1;
        if marker == 0xD9 || marker == 0xDA {
            break;
        }
        if pos + 2 > bytes.len() {
            break;
        }
        let seg_len = u16::from_be_bytes([bytes[pos], bytes[pos + 1]]) as usize;
        if seg_len < 2 || pos + seg_len > bytes.len() {
            break;
        }
        if marker == 0xE1 && seg_len >= 16 {
            let seg = &bytes[pos + 2..pos + seg_len];
            if seg.starts_with(b"Exif\0\0") && seg.len() >= 14 {
                let tiff = &seg[6..];
                let le = match &tiff[0..2] {
                    b"II" => true,
                    b"MM" => false,
                    _ => return 1,
                };
                let r16 = |o: usize| -> Option<u16> {
                    if o + 2 > tiff.len() {
                        return None;
                    }
                    Some(if le {
                        u16::from_le_bytes([tiff[o], tiff[o + 1]])
                    } else {
                        u16::from_be_bytes([tiff[o], tiff[o + 1]])
                    })
                };
                let r32 = |o: usize| -> Option<u32> {
                    if o + 4 > tiff.len() {
                        return None;
                    }
                    Some(if le {
                        u32::from_le_bytes([tiff[o], tiff[o + 1], tiff[o + 2], tiff[o + 3]])
                    } else {
                        u32::from_be_bytes([tiff[o], tiff[o + 1], tiff[o + 2], tiff[o + 3]])
                    })
                };
                if let Some(ifd0) = r32(4).map(|v| v as usize)
                    && let Some(count) = r16(ifd0)
                {
                    for idx in 0..(count as usize).min(64) {
                        let eoff = ifd0 + 2 + idx * 12;
                        if let Some(tag) = r16(eoff)
                            && tag == 0x0112
                            && let Some(val) = r16(eoff + 8)
                        {
                            return val;
                        }
                    }
                }
            }
        }
        pos += seg_len;
    }
    1
}

fn apply_exif_orientation(img: DynamicImage, orientation: u16) -> DynamicImage {
    match orientation {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    }
}

/// Safely read and decode a local reference image with decompression-bomb protection & EXIF transpose.
pub fn read_reference_image_exif(path: &Path) -> Result<RgbImage, String> {
    let bytes = crate::io_guard::read_file_bounded(path, 32 * 1024 * 1024, "reference image")?;
    let orientation = parse_jpeg_exif_orientation(&bytes);
    let dyn_img = crate::io_guard::decode_image_standard(&bytes)?;
    Ok(apply_exif_orientation(dyn_img, orientation).to_rgb8())
}

/// Validate or auto-derive render dimensions matching the reference image aspect ratio.
pub fn resolve_ref_compare_render_size(
    ref_w: u32,
    ref_h: u32,
    req_w: Option<u32>,
    req_h: Option<u32>,
) -> Result<(u32, u32), String> {
    if ref_w == 0 || ref_h == 0 {
        return Err("Reference image has zero width or height.".to_string());
    }
    match (req_w, req_h) {
        (Some(w), Some(h)) => {
            let w_c = w.clamp(160, 2048);
            let h_c = h.clamp(120, 2048);
            let cross = ((ref_w as i64) * (h_c as i64) - (ref_h as i64) * (w_c as i64)).abs();
            let tol = ref_w.max(ref_h).max(w_c).max(h_c) as i64;
            if cross > tol {
                return Err(format!(
                    "Frame aspect ratios differ (reference {}x{} vs requested render {}x{}). Omit width/height to auto-match or pass matching aspect ratio.",
                    ref_w, ref_h, w_c, h_c
                ));
            }
            Ok((w_c, h_c))
        }
        (Some(w), None) => {
            let w_c = w.clamp(160, 1600);
            let h_c = ((w_c as f64 * ref_h as f64) / ref_w as f64)
                .round()
                .clamp(120.0, 1600.0) as u32;
            Ok((w_c, h_c))
        }
        (None, Some(h)) => {
            let h_c = h.clamp(120, 1600);
            let w_c = ((h_c as f64 * ref_w as f64) / ref_h as f64)
                .round()
                .clamp(160.0, 1600.0) as u32;
            Ok((w_c, h_c))
        }
        (None, None) => {
            let longest = ref_w.max(ref_h);
            let target_longest = longest.clamp(480, 1024);
            let scale = target_longest as f64 / longest as f64;
            let w_c = ((ref_w as f64 * scale).round() as u32).clamp(160, 1024);
            let h_c = ((ref_h as f64 * scale).round() as u32).clamp(120, 1024);
            Ok((w_c, h_c))
        }
    }
}

/// Measure pixel & normalized landmark alignment deltas and detect horizontal left/right mirror inversions.
pub fn measure_ref_landmarks(
    landmarks: &[RefLandmark],
    ref_size: (u32, u32),
    render_size: (u32, u32),
) -> Result<Value, String> {
    let (rw, rh) = (ref_size.0 as f64, ref_size.1 as f64);
    let (sw, sh) = (render_size.0 as f64, render_size.1 as f64);
    let mut deltas: Vec<Value> = Vec::with_capacity(landmarks.len());
    let mut dists_px: Vec<f64> = Vec::with_capacity(landmarks.len());
    let mut dists_norm: Vec<f64> = Vec::with_capacity(landmarks.len());

    for lm in landmarks {
        if !(0.0 <= lm.ref_xy[0] && lm.ref_xy[0] < rw && 0.0 <= lm.ref_xy[1] && lm.ref_xy[1] < rh) {
            return Err(format!(
                "Landmark '{}' ref_xy {:?} outside reference image {}x{}.",
                lm.name, lm.ref_xy, ref_size.0, ref_size.1
            ));
        }
        if !(0.0 <= lm.render_xy[0]
            && lm.render_xy[0] < sw
            && 0.0 <= lm.render_xy[1]
            && lm.render_xy[1] < sh)
        {
            return Err(format!(
                "Landmark '{}' render_xy {:?} outside render image {}x{}.",
                lm.name, lm.render_xy, render_size.0, render_size.1
            ));
        }
        let dx_px = lm.render_xy[0] * rw / sw - lm.ref_xy[0];
        let dy_px = lm.render_xy[1] * rh / sh - lm.ref_xy[1];
        let dx_norm = lm.render_xy[0] / sw - lm.ref_xy[0] / rw;
        let dy_norm = lm.render_xy[1] / sh - lm.ref_xy[1] / rh;
        let dist_px = (dx_px * dx_px + dy_px * dy_px).sqrt();
        let dist_norm = (dx_norm * dx_norm + dy_norm * dy_norm).sqrt();
        dists_px.push(dist_px);
        dists_norm.push(dist_norm);
        deltas.push(json!({
            "name": lm.name,
            "dx_px": (dx_px * 100.0).round() / 100.0,
            "dy_px": (dy_px * 100.0).round() / 100.0,
            "dist_px": (dist_px * 100.0).round() / 100.0,
            "dx_norm": (dx_norm * 10000.0).round() / 10000.0,
            "dy_norm": (dy_norm * 10000.0).round() / 10000.0,
        }));
    }

    let mut horizontal_order_warnings: Vec<Value> = Vec::new();
    for i in 0..landmarks.len() {
        for j in (i + 1)..landmarks.len() {
            let a = &landmarks[i];
            let b = &landmarks[j];
            let ref_dx = a.ref_xy[0] - b.ref_xy[0];
            let ren_dx = a.render_xy[0] - b.render_xy[0];
            if ref_dx * ren_dx < 0.0 {
                let (left_name, right_name) = if a.ref_xy[0] <= b.ref_xy[0] {
                    (&a.name, &b.name)
                } else {
                    (&b.name, &a.name)
                };
                horizontal_order_warnings.push(json!({
                    "left_landmark": left_name,
                    "right_landmark": right_name,
                    "reason": "horizontal_order_inverted",
                }));
            }
        }
    }

    let mean_px = if dists_px.is_empty() {
        0.0
    } else {
        dists_px.iter().sum::<f64>() / dists_px.len() as f64
    };
    let max_px = dists_px.iter().copied().fold(0.0f64, f64::max);
    let mean_norm = if dists_norm.is_empty() {
        0.0
    } else {
        dists_norm.iter().sum::<f64>() / dists_norm.len() as f64
    };
    let mirror_detected = !horizontal_order_warnings.is_empty();

    Ok(json!({
        "reference_size": [ref_size.0, ref_size.1],
        "render_size": [render_size.0, render_size.1],
        "landmark_deltas": deltas,
        "horizontal_order_warnings": horizontal_order_warnings,
        "mirror_detected": mirror_detected,
        "mean_offset_px": (mean_px * 100.0).round() / 100.0,
        "max_offset_px": (max_px * 100.0).round() / 100.0,
        "mean_offset_norm": (mean_norm * 10000.0).round() / 10000.0,
    }))
}

fn draw_crosshair(img: &mut ImageBuffer<Rgba<u8>, Vec<u8>>, cx: i32, cy: i32, color: Rgba<u8>) {
    let w = img.width() as i32;
    let h = img.height() as i32;
    for d in -5..=5 {
        for (px, py) in [(cx + d, cy), (cx, cy + d)] {
            if px >= 0 && px < w && py >= 0 && py < h {
                img.put_pixel(px as u32, py as u32, color);
            }
        }
    }
}

fn draw_line_rgba(
    img: &mut ImageBuffer<Rgba<u8>, Vec<u8>>,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    color: Rgba<u8>,
) {
    let w = img.width() as i32;
    let h = img.height() as i32;
    let steps = (x1 - x0).abs().max((y1 - y0).abs()).max(1);
    for s in 0..=steps {
        let t = s as f32 / steps as f32;
        let px = (x0 as f32 + (x1 - x0) as f32 * t).round() as i32;
        let py = (y0 as f32 + (y1 - y0) as f32 * t).round() as i32;
        if px >= 0 && px < w && py >= 0 && py < h {
            img.put_pixel(px as u32, py as u32, color);
        }
    }
}

/// Compose side-by-side comparison PNG, adjustable alpha-overlay PNG, and quantitative landmark alignment report.
pub fn compose_ref_compare(
    ref_img: &RgbImage,
    render_png: &[u8],
    landmarks: &[RefLandmark],
    overlay_alpha: f32,
) -> Result<RefCompareOutput, String> {
    let shot_img = crate::io_guard::decode_image_standard(render_png)?.to_rgb8();
    let (rw, rh) = ref_img.dimensions();
    let (sw, sh) = shot_img.dimensions();

    // Enforce frame aspect-ratio parity
    let cross = ((rw as i64) * (sh as i64) - (rh as i64) * (sw as i64)).abs();
    let tol = rw.max(rh).max(sw).max(sh) as i64;
    if cross > tol {
        return Err(format!(
            "Frame aspect ratios differ (reference {}x{} vs render {}x{}). Re-render at the reference aspect ratio.",
            rw, rh, sw, sh
        ));
    }

    let landmark_report = if !landmarks.is_empty() {
        Some(measure_ref_landmarks(landmarks, (rw, rh), (sw, sh))?)
    } else {
        None
    };

    // Cap display canvas width reasonably while keeping exact reference aspect ratio
    let longest = rw.max(rh);
    let (dw, dh) = if longest > 1280 {
        let scale = 1280.0 / longest as f64;
        (
            ((rw as f64 * scale).round() as u32).max(160),
            ((rh as f64 * scale).round() as u32).max(120),
        )
    } else {
        (rw, rh)
    };
    let ref_disp = if (dw, dh) == (rw, rh) {
        ref_img.clone()
    } else {
        image::imageops::resize(ref_img, dw, dh, FilterType::Lanczos3)
    };
    let shot_disp = if (dw, dh) == (sw, sh) {
        shot_img
    } else {
        image::imageops::resize(&shot_img, dw, dh, FilterType::Lanczos3)
    };

    let alpha = overlay_alpha.clamp(0.10, 0.90);
    let inv_alpha = 1.0 - alpha;

    let mut side_by_side_canvas: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(dw * 2, dh);
    let mut overlay_canvas: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(dw, dh);
    let mut mae_acc = 0.0f64;

    for y in 0..dh {
        for x in 0..dw {
            let rp = ref_disp.get_pixel(x, y);
            let sp = shot_disp.get_pixel(x, y);
            side_by_side_canvas.put_pixel(x, y, Rgba([rp[0], rp[1], rp[2], 255]));
            side_by_side_canvas.put_pixel(dw + x, y, Rgba([sp[0], sp[1], sp[2], 255]));

            let br = (rp[0] as f32 * inv_alpha + sp[0] as f32 * alpha)
                .round()
                .clamp(0.0, 255.0) as u8;
            let bg = (rp[1] as f32 * inv_alpha + sp[1] as f32 * alpha)
                .round()
                .clamp(0.0, 255.0) as u8;
            let bb = (rp[2] as f32 * inv_alpha + sp[2] as f32 * alpha)
                .round()
                .clamp(0.0, 255.0) as u8;
            overlay_canvas.put_pixel(x, y, Rgba([br, bg, bb, 255]));

            mae_acc += ((rp[0] as i32 - sp[0] as i32).abs()
                + (rp[1] as i32 - sp[1] as i32).abs()
                + (rp[2] as i32 - sp[2] as i32).abs()) as f64
                / (3.0 * 255.0);
        }
    }

    // Crisp center divider in side-by-side view
    for y in 0..dh {
        side_by_side_canvas.put_pixel(dw.saturating_sub(1), y, Rgba([15, 23, 42, 255]));
        side_by_side_canvas.put_pixel(dw.min(dw * 2 - 1), y, Rgba([15, 23, 42, 255]));
    }

    let mirror_detected = landmark_report
        .as_ref()
        .and_then(|r| r.get("mirror_detected"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let sx_ref = dw as f64 / rw as f64;
    let sy_ref = dh as f64 / rh as f64;
    let sx_shot = dw as f64 / sw as f64;
    let sy_shot = dh as f64 / sh as f64;

    for lm in landmarks {
        let rx = (lm.ref_xy[0] * sx_ref).round() as i32;
        let ry = (lm.ref_xy[1] * sy_ref).round() as i32;
        let mx = (lm.render_xy[0] * sx_shot).round() as i32;
        let my = (lm.render_xy[1] * sy_shot).round() as i32;
        let c_ref = Rgba([34, 211, 238, 255]); // cyan = reference landmark
        let c_shot = Rgba([250, 204, 21, 255]); // amber = render landmark
        let c_vec = if !mirror_detected {
            Rgba([74, 222, 128, 255])
        } else {
            Rgba([248, 113, 113, 255])
        };
        draw_crosshair(&mut side_by_side_canvas, rx, ry, c_ref);
        draw_crosshair(&mut side_by_side_canvas, dw as i32 + mx, my, c_shot);
        draw_line_rgba(&mut overlay_canvas, rx, ry, mx, my, c_vec);
        draw_crosshair(&mut overlay_canvas, rx, ry, c_ref);
        draw_crosshair(&mut overlay_canvas, mx, my, c_shot);
    }

    crate::vision::draw_text_badge(
        &mut side_by_side_canvas,
        [8, 8],
        "REFERENCE",
        1,
        [34, 211, 238],
        [15, 23, 42],
        0.82,
    );
    crate::vision::draw_text_badge(
        &mut side_by_side_canvas,
        [(dw + 8) as i32, 8],
        "RENDER",
        1,
        [250, 204, 21],
        [15, 23, 42],
        0.82,
    );
    let ov_lbl = if mirror_detected {
        format!(
            "ALPHA OVERLAY ({}%) | MIRROR DETECTED",
            (alpha * 100.0).round() as u32
        )
    } else {
        format!("ALPHA OVERLAY ({}%)", (alpha * 100.0).round() as u32)
    };
    crate::vision::draw_text_badge(
        &mut overlay_canvas,
        [8, 8],
        &ov_lbl,
        1,
        if !mirror_detected {
            [248, 250, 252]
        } else {
            [248, 113, 113]
        },
        [15, 23, 42],
        0.85,
    );

    let pixel_mae = mae_acc / (dw as f64 * dh as f64).max(1.0);
    let side_by_side_png = encode_rgba_image_png(&side_by_side_canvas, "ref_compare_side_by_side")?;
    let alpha_overlay_png = encode_rgba_image_png(&overlay_canvas, "ref_compare_alpha_overlay")?;

    let mut meta = json!({
        "preset": "ref_compare",
        "reference_size": [rw, rh],
        "render_size": [sw, sh],
        "display_panel_size": [dw, dh],
        "overlay_alpha": (alpha * 100.0).round() / 100.0,
        "aspect_ratio_matched": true,
        "pixel_mae": (pixel_mae * 10000.0).round() / 10000.0,
        "mirror_detected": mirror_detected,
    });
    if let Some(lr) = landmark_report {
        meta["landmark_deltas"] = lr["landmark_deltas"].clone();
        meta["horizontal_order_warnings"] = lr["horizontal_order_warnings"].clone();
        meta["mean_offset_px"] = lr["mean_offset_px"].clone();
        meta["max_offset_px"] = lr["max_offset_px"].clone();
        meta["mean_offset_norm"] = lr["mean_offset_norm"].clone();
        if mirror_detected {
            meta["mirror_warning"] = json!(
                "Horizontal landmark ordering is inverted between reference and render — verify camera orientation or X/Z symmetry before detailing."
            );
        }
    }
    Ok(RefCompareOutput {
        side_by_side_png,
        alpha_overlay_png,
        meta,
    })
}
