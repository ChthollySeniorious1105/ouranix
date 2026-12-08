use crate::palette::Palette;
use image::imageops::FilterType;
use image::{ImageBuffer, Rgba, RgbaImage};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::Cursor;
use std::path::Path;

// ============================================================================
// Pure-Rust 5x7 Bitmap Pixel Font + Drawing Primitives (Zero External Fonts!)
// ============================================================================

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1F],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x0E, 0x10, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x01, 0x0E],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        ',' => [0x00, 0x00, 0x00, 0x00, 0x04, 0x04, 0x08],
        ':' => [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x0C, 0x00],
        '/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
        '[' => [0x0E, 0x08, 0x08, 0x08, 0x08, 0x08, 0x0E],
        ']' => [0x0E, 0x02, 0x02, 0x02, 0x02, 0x02, 0x0E],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        '<' => [0x02, 0x04, 0x08, 0x10, 0x08, 0x04, 0x02],
        '>' => [0x08, 0x04, 0x02, 0x01, 0x02, 0x04, 0x08],
        '=' => [0x00, 0x00, 0x1F, 0x00, 0x1F, 0x00, 0x00],
        '%' => [0x19, 0x19, 0x02, 0x04, 0x08, 0x13, 0x13],
        '|' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        '&' => [0x0C, 0x12, 0x14, 0x08, 0x15, 0x12, 0x0D],
        '_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1F],
        '#' => [0x0A, 0x0A, 0x1F, 0x0A, 0x1F, 0x0A, 0x0A],
        _ => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
    }
}

#[inline]
pub(crate) fn blend_px(img: &mut RgbaImage, x: i32, y: i32, rgb: [u8; 3], alpha: f32) {
    if x < 0 || y < 0 {
        return;
    }
    let (ux, uy) = (x as u32, y as u32);
    if ux >= img.width() || uy >= img.height() {
        return;
    }
    let p = img.get_pixel_mut(ux, uy);
    let a = alpha.clamp(0.0, 1.0);
    let inv = 1.0 - a;
    p[0] = (p[0] as f32 * inv + rgb[0] as f32 * a)
        .round()
        .clamp(0.0, 255.0) as u8;
    p[1] = (p[1] as f32 * inv + rgb[1] as f32 * a)
        .round()
        .clamp(0.0, 255.0) as u8;
    p[2] = (p[2] as f32 * inv + rgb[2] as f32 * a)
        .round()
        .clamp(0.0, 255.0) as u8;
    p[3] = 255;
}

pub fn draw_rect_fill(
    img: &mut RgbaImage,
    x0: i32,
    y0: i32,
    w: i32,
    h: i32,
    rgb: [u8; 3],
    alpha: f32,
) {
    for y in y0..(y0 + h) {
        for x in x0..(x0 + w) {
            blend_px(img, x, y, rgb, alpha);
        }
    }
}

pub fn draw_line_blend(
    img: &mut RgbaImage,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    rgb: [u8; 3],
    alpha: f32,
) {
    let dx = (x1 - x0) as f32;
    let dy = (y1 - y0) as f32;
    let steps = dx.abs().max(dy.abs()).ceil().max(1.0) as i32;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        blend_px(
            img,
            (x0 as f32 + dx * t).round() as i32,
            (y0 as f32 + dy * t).round() as i32,
            rgb,
            alpha,
        );
    }
}

pub fn draw_text_badge(
    img: &mut RgbaImage,
    pos: [i32; 2],
    text: &str,
    scale: i32,
    fg: [u8; 3],
    bg: [u8; 3],
    bg_alpha: f32,
) {
    let [x, y] = pos;
    let sc = scale.max(1);
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return;
    }
    let pad_x = 4 * sc;
    let pad_y = 3 * sc;
    let tw = (chars.len() as i32) * 6 * sc - sc;
    let th = 7 * sc;
    let bw = tw + pad_x * 2;
    let bh = th + pad_y * 2;
    draw_rect_fill(img, x, y, bw, bh, bg, bg_alpha);
    draw_line_blend(img, x, y, x + bw - 1, y, fg, 0.35);
    draw_line_blend(img, x, y + bh - 1, x + bw - 1, y + bh - 1, fg, 0.25);

    for (ci, &ch) in chars.iter().enumerate() {
        let g = glyph_5x7(ch);
        let gx = x + pad_x + (ci as i32) * 6 * sc;
        let gy = y + pad_y;
        for (row, &bits) in g.iter().enumerate() {
            for col in 0..5 {
                if (bits & (1 << (4 - col))) != 0 {
                    for sy in 0..sc {
                        for sx in 0..sc {
                            blend_px(
                                img,
                                gx + col * sc + sx,
                                gy + (row as i32) * sc + sy,
                                fg,
                                0.96,
                            );
                        }
                    }
                }
            }
        }
    }
}

// ============================================================================
// A1-C3 Spatial Grid + Percentage Ruler & Camera Compass/Coordinate HUD
// ============================================================================

/// Draw crisp 3x3 A1..C3 spatial grid + optional 10% edge ruler ticks and 15% outer margin guides.
pub fn overlay_a1_c3_grid(img: &mut RgbaImage, show_ruler: bool) {
    let w = img.width() as i32;
    let h = img.height() as i32;
    if w < 64 || h < 48 {
        return;
    }
    let scale = if w >= 900 { 2 } else { 1 };
    let line_col = [56u8, 224, 248];
    let shadow_col = [10u8, 16, 26];

    for k in 1..=2 {
        let gx = (w * k) / 3;
        let gy = (h * k) / 3;
        draw_line_blend(img, gx - 1, 0, gx - 1, h - 1, shadow_col, 0.45);
        draw_line_blend(img, gx, 0, gx, h - 1, line_col, 0.72);
        draw_line_blend(img, 0, gy - 1, w - 1, gy - 1, shadow_col, 0.45);
        draw_line_blend(img, 0, gy, w - 1, gy, line_col, 0.72);
    }

    if show_ruler {
        let lx = (w as f32 * 0.15).round() as i32;
        let rx = (w as f32 * 0.85).round() as i32;
        for y in (0..h).step_by(8) {
            draw_line_blend(img, lx, y, lx, (y + 3).min(h - 1), [250, 204, 21], 0.42);
            draw_line_blend(img, rx, y, rx, (y + 3).min(h - 1), [250, 204, 21], 0.42);
        }
        for p in 1..10 {
            let tx = (w * p) / 10;
            let ty = (h * p) / 10;
            let tick = if p == 5 { 10 } else { 6 };
            draw_line_blend(img, tx, 0, tx, tick, [255, 255, 255], 0.85);
            draw_line_blend(img, 0, ty, tick, ty, [255, 255, 255], 0.85);
            if p == 2 || p == 5 || p == 8 {
                let lbl = format!("{}%", p * 10);
                draw_text_badge(
                    img,
                    [tx - 10, tick + 2],
                    &lbl,
                    1,
                    [240, 248, 255],
                    [12, 18, 28],
                    0.68,
                );
                draw_text_badge(
                    img,
                    [tick + 2, ty - 5],
                    &lbl,
                    1,
                    [240, 248, 255],
                    [12, 18, 28],
                    0.68,
                );
            }
        }
    }

    let cols = ['A', 'B', 'C'];
    for row in 0..3 {
        for col in 0..3 {
            let cx = (w * col) / 3 + 6;
            let cy = (h * row) / 3 + if row == 0 && show_ruler { 22 } else { 6 };
            let tag = format!("{}{}", cols[col as usize], row + 1);
            draw_text_badge(
                img,
                [cx, cy],
                &tag,
                scale,
                [125, 245, 255],
                [12, 20, 32],
                0.72,
            );
        }
    }
}

/// Overlay camera cardinal direction, mini yaw-aligned N/E/S/W compass rose, and world coordinate HUD!
pub fn overlay_camera_axes_hud(
    img: &mut RgbaImage,
    cam: [f32; 3],
    look_at: [f32; 3],
    bounds_opt: Option<[i32; 6]>,
    clip_y_opt: Option<i32>,
) {
    let w = img.width() as i32;
    let h = img.height() as i32;
    if w < 120 || h < 90 {
        return;
    }
    let dx = look_at[0] - cam[0];
    let dz = look_at[2] - cam[2];
    let hl = (dx * dx + dz * dz).sqrt();
    let (fx, fz, dir_lbl) = if hl > 1e-4 {
        let nx = dx / hl;
        let nz = dz / hl;
        let deg = nz.atan2(nx).to_degrees();
        let lbl = if (-22.5..22.5).contains(&deg) {
            "EAST +X"
        } else if (22.5..67.5).contains(&deg) {
            "SE +X+Z"
        } else if (67.5..112.5).contains(&deg) {
            "SOUTH +Z"
        } else if (112.5..157.5).contains(&deg) {
            "SW -X+Z"
        } else if (-67.5..-22.5).contains(&deg) {
            "NE +X-Z"
        } else if (-112.5..-67.5).contains(&deg) {
            "NORTH -Z"
        } else if (-157.5..-112.5).contains(&deg) {
            "NW -X-Z"
        } else {
            "WEST -X"
        };
        (nx, nz, lbl)
    } else {
        (0.0, -1.0, "TOP-DOWN")
    };

    let mut hud = format!(
        "DIR {} | CAM [{:.0},{:.0},{:.0}] -> [{:.0},{:.0},{:.0}]",
        dir_lbl, cam[0], cam[1], cam[2], look_at[0], look_at[1], look_at[2]
    );
    if let Some(cy) = clip_y_opt {
        hud.push_str(&format!(" | CLIP Y<={}", cy));
    }
    draw_text_badge(
        img,
        [8, h - 22],
        &hud,
        1,
        [241, 245, 249],
        [10, 16, 28],
        0.78,
    );
    if let Some(b) = bounds_opt {
        let btxt = format!(
            "BOX X[{}..{}] Y[{}..{}] Z[{}..{}]",
            b[0], b[3], b[1], b[4], b[2], b[5]
        );
        draw_text_badge(
            img,
            [8, h - 38],
            &btxt,
            1,
            [148, 226, 255],
            [10, 16, 28],
            0.72,
        );
    }

    let r = 24i32;
    let cx = w - r - 14;
    let cy = r + 14;
    draw_rect_fill(
        img,
        cx - r - 6,
        cy - r - 6,
        (r + 6) * 2,
        (r + 6) * 2,
        [10, 16, 28],
        0.72,
    );
    let rx = -fz;
    let rz = fx;
    let dirs = [
        (0.0f32, -1.0f32, "N", [248u8, 113, 113]),
        (1.0, 0.0, "E", [250, 204, 21]),
        (0.0, 1.0, "S", [148, 163, 184]),
        (-1.0, 0.0, "W", [148, 163, 184]),
    ];
    for (wx, wz, lbl, col) in dirs {
        let sx = wx * rx + wz * rz;
        let sy = -(wx * fx + wz * fz);
        let ex = cx + (sx * (r - 6) as f32).round() as i32;
        let ey = cy + (sy * (r - 6) as f32).round() as i32;
        draw_line_blend(img, cx, cy, ex, ey, col, 0.92);
        let lx = cx + (sx * (r - 1) as f32).round() as i32 - 3;
        let ly = cy + (sy * (r - 1) as f32).round() as i32 - 4;
        for (row_i, &bits) in glyph_5x7(lbl.chars().next().unwrap_or('N'))
            .iter()
            .enumerate()
        {
            for c_i in 0..5 {
                if (bits & (1 << (4 - c_i))) != 0 {
                    blend_px(img, lx + c_i, ly + row_i as i32, col, 0.98);
                }
            }
        }
    }
}

pub fn apply_camera_overlays_png(
    png_bytes: &[u8],
    cam: [f32; 3],
    look_at: [f32; 3],
    bounds_opt: Option<[i32; 6]>,
    clip_y_opt: Option<i32>,
    overlay_axes: bool,
    overlay_grid: bool,
) -> Vec<u8> {
    if !overlay_axes && !overlay_grid {
        return png_bytes.to_vec();
    }
    let Ok(dyn_img) = crate::io_guard::decode_image_standard(png_bytes) else {
        return png_bytes.to_vec();
    };
    let mut img = dyn_img.to_rgba8();
    if overlay_grid {
        overlay_a1_c3_grid(&mut img, false);
    }
    if overlay_axes {
        overlay_camera_axes_hud(&mut img, cam, look_at, bounds_opt, clip_y_opt);
    }
    encode_png(&img)
}

pub fn encode_png(img: &RgbaImage) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png)
        .expect("PNG encode failed");
    out.into_inner()
}

// ============================================================================
// Oklab Perceptual Color Space & Pure-Vanilla Architectural Block Matcher
// ============================================================================

#[inline]
fn srgb_to_linear(u: u8) -> f32 {
    let c = u as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
pub fn rgb_to_oklab(rgb: [u8; 3]) -> [f32; 3] {
    let r = srgb_to_linear(rgb[0]);
    let g = srgb_to_linear(rgb[1]);
    let b = srgb_to_linear(rgb[2]);
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b)
        .max(0.0)
        .cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b)
        .max(0.0)
        .cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b)
        .max(0.0)
        .cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

#[inline]
fn linear_to_srgb_u8(v: f32) -> u8 {
    let c = v.clamp(0.0, 1.0);
    let s = if c <= 0.0031308 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

pub(crate) fn oklab_to_rgb(lab: [f32; 3]) -> [u8; 3] {
    let l_ = lab[0] + 0.396_337_78 * lab[1] + 0.215_803_76 * lab[2];
    let m_ = lab[0] - 0.105_561_346 * lab[1] - 0.063_854_17 * lab[2];
    let s_ = lab[0] - 0.089_484_18 * lab[1] - 1.291_485_5 * lab[2];
    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;
    [
        linear_to_srgb_u8(4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s),
        linear_to_srgb_u8(-1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s),
        linear_to_srgb_u8(-0.0041960863 * l - 0.703_418_6 * m + 1.707_614_7 * s),
    ]
}

#[inline]
pub(crate) fn lab_dist2(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dl = a[0] - b[0];
    let da = a[1] - b[1];
    let db = a[2] - b[2];
    dl * dl + da * da + db * db
}

pub(crate) struct VanillaSwatchIndex {
    entries: Vec<(String, [u8; 3], [f32; 3])>,
}

impl VanillaSwatchIndex {
    pub(crate) fn from_palette(pal: &Palette) -> Self {
        let entries = pal
            .vanilla_architectural_swatches()
            .into_iter()
            .map(|(name, rgb)| {
                let lab = rgb_to_oklab(rgb);
                (name, rgb, lab)
            })
            .collect();
        Self { entries }
    }

    pub(crate) fn top_matches(&self, target_lab: [f32; 3], k: usize) -> Vec<Value> {
        let mut scored: Vec<(f32, &str, [u8; 3])> = self
            .entries
            .iter()
            .map(|(name, rgb, lab)| (lab_dist2(target_lab, *lab), name.as_str(), *rgb))
            .collect();
        scored.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        scored
            .into_iter()
            .take(k)
            .map(|(d2, name, _)| {
                let (stair, slab) = Palette::stair_slab_pair_for_base(name);
                json!({
                    "block": name,
                    "delta": (d2.sqrt() * 100.0).round() / 100.0,
                    "stairs_slab": [stair, slab]
                })
            })
            .collect()
    }
}

fn kmeans_oklab_swatches(
    samples: &mut [[f32; 3]],
    k_clusters: usize,
    swatches: &VanillaSwatchIndex,
    top_blocks_per_swatch: usize,
) -> Vec<Value> {
    if samples.is_empty() {
        return Vec::new();
    }
    let k = k_clusters.clamp(1, 6).min(samples.len());
    samples.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap_or(std::cmp::Ordering::Equal));
    let mut centers: Vec<[f32; 3]> = (0..k)
        .map(|i| {
            let idx = ((i * 2 + 1) * samples.len()) / (2 * k);
            samples[idx.min(samples.len() - 1)]
        })
        .collect();
    let mut counts = vec![0usize; k];

    for _ in 0..8 {
        let mut sums = vec![[0.0f32; 3]; k];
        counts.fill(0);
        for &s in samples.iter() {
            let mut best = 0usize;
            let mut best_d = f32::MAX;
            for (ci, &c) in centers.iter().enumerate() {
                let d = lab_dist2(s, c);
                if d < best_d {
                    best_d = d;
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
            let hex = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
            let pct = ((cnt as f32 / total) * 1000.0).round() / 10.0;
            json!({
                "hex": hex,
                "pct": pct,
                "vanilla_matches": swatches.top_matches(lab, top_blocks_per_swatch)
            })
        })
        .collect()
}

fn collect_roi_lab_samples(img: &RgbaImage, roi: [f32; 4], out: &mut Vec<[f32; 3]>) {
    let w = img.width().max(1);
    let h = img.height().max(1);
    let x0 = ((roi[0].clamp(0.0, 1.0) * w as f32).floor() as u32).min(w - 1);
    let y0 = ((roi[1].clamp(0.0, 1.0) * h as f32).floor() as u32).min(h - 1);
    let x1 = ((roi[2].clamp(0.0, 1.0) * w as f32).ceil() as u32).clamp(x0 + 1, w);
    let y1 = ((roi[3].clamp(0.0, 1.0) * h as f32).ceil() as u32).clamp(y0 + 1, h);

    let rw = (x1 - x0).max(1);
    let rh = (y1 - y0).max(1);
    let step_x = (rw / 48).max(1);
    let step_y = (rh / 48).max(1);

    let mut y = y0;
    while y < y1 {
        let mut x = x0;
        while x < x1 {
            let p = img.get_pixel(x, y);
            if p[3] >= 128 {
                out.push(rgb_to_oklab([p[0], p[1], p[2]]));
            }
            x += step_x;
        }
        y += step_y;
    }
}

fn extract_roi_swatches(
    img: &RgbaImage,
    roi: [f32; 4],
    k_clusters: usize,
    swatches: &VanillaSwatchIndex,
    top_blocks_per_swatch: usize,
) -> Vec<Value> {
    let mut samples = Vec::with_capacity(2400);
    collect_roi_lab_samples(img, roi, &mut samples);
    kmeans_oklab_swatches(&mut samples, k_clusters, swatches, top_blocks_per_swatch)
}

// ============================================================================
// Sobel Structural Edge Extraction + Foreground Building Silhouette Geometry
// ============================================================================

/// Fast Sobel structural edge magnitude buffer (`0..=255` per pixel).
pub fn compute_sobel_edges(img: &RgbaImage) -> Vec<u8> {
    let w = img.width() as usize;
    let h = img.height() as usize;
    if w < 3 || h < 3 {
        return vec![0; w * h];
    }
    let mut lum = vec![0.0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let p = img.get_pixel(x as u32, y as u32);
            lum[y * w + x] = 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
        }
    }
    let mut out = vec![0u8; w * h];
    for y in 1..(h - 1) {
        let r0 = (y - 1) * w;
        let r1 = y * w;
        let r2 = (y + 1) * w;
        for x in 1..(w - 1) {
            let gx = -lum[r0 + x - 1] + lum[r0 + x + 1] - 2.0 * lum[r1 + x - 1]
                + 2.0 * lum[r1 + x + 1]
                - lum[r2 + x - 1]
                + lum[r2 + x + 1];
            let gy = -lum[r0 + x - 1] - 2.0 * lum[r0 + x] - lum[r0 + x + 1]
                + lum[r2 + x - 1]
                + 2.0 * lum[r2 + x]
                + lum[r2 + x + 1];
            let mag = (gx * gx + gy * gy).sqrt() * 0.45;
            out[r1 + x] = mag.clamp(0.0, 255.0) as u8;
        }
    }
    out
}

/// Render a high-contrast architectural Sobel edge blueprint image (with A1-C3 grid) for reading dark/subtle lines!
fn render_edge_blueprint_image(src: &RgbaImage, max_w: u32, max_h: u32) -> RgbaImage {
    let small = resize_fit(src, max_w, max_h);
    let edges = compute_sobel_edges(&small);
    let w = small.width();
    let h = small.height();
    let mut out: RgbaImage = ImageBuffer::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let p = small.get_pixel(x, y);
            let e = edges[(y * w + x) as usize] as f32 / 255.0;
            // Subtle dark blueprint tint + vivid cyan-white architectural edges
            let base_r = p[0] as f32 * 0.20 + 8.0;
            let base_g = p[1] as f32 * 0.22 + 12.0;
            let base_b = p[2] as f32 * 0.26 + 20.0;
            let boost = if e > 0.14 {
                ((e - 0.14) / 0.86).powf(0.75)
            } else {
                0.0
            };
            let r = (base_r + boost * 225.0).clamp(0.0, 255.0) as u8;
            let g = (base_g + boost * 245.0).clamp(0.0, 255.0) as u8;
            let b = (base_b + boost * 255.0).clamp(0.0, 255.0) as u8;
            out.put_pixel(x, y, Rgba([r, g, b, 255]));
        }
    }
    overlay_a1_c3_grid(&mut out, true);
    let oh = out.height() as i32;
    draw_text_badge(
        &mut out,
        [10, oh - 26],
        "REF SOBEL STRUCTURAL EDGES (A1-C3)",
        1,
        [254, 240, 138],
        [10, 16, 28],
        0.84,
    );
    out
}

/// Raw border-seeded foreground building silhouette mask (`true` = foreground, `false` = sky / backdrop)
/// before connected-component watermark & floating-cloud cleanup.
pub(crate) fn extract_foreground_mask_raw(img: &RgbaImage, grid_w: u32, grid_h: u32) -> Vec<bool> {
    let small = image::imageops::resize(img, grid_w.max(16), grid_h.max(16), FilterType::Triangle);
    let w = small.width() as usize;
    let h = small.height() as usize;
    let edges = compute_sobel_edges(&small);

    let mut labs = vec![[0.0f32; 3]; w * h];
    for y in 0..h {
        for x in 0..w {
            let p = small.get_pixel(x as u32, y as u32);
            labs[y * w + x] = rgb_to_oklab([p[0], p[1], p[2]]);
        }
    }

    // Sample sky/backdrop prototypes along top edge and upper left/right margins (top 35%)
    let mut bg_seeds: Vec<[f32; 3]> = Vec::new();
    for x in (0..w).step_by((w / 16).max(1)) {
        bg_seeds.push(labs[x]);
        if h > 2 {
            bg_seeds.push(labs[w + x]);
        }
    }
    for y in (0..(h * 4 / 10).max(2)).step_by((h / 12).max(1)) {
        bg_seeds.push(labs[y * w]);
        bg_seeds.push(labs[y * w + w - 1]);
    }

    // Flood-fill background from top/left/right border pixels that match backdrop color and have low edge gradient
    let mut is_bg = vec![false; w * h];
    let mut q: VecDeque<(usize, usize)> = VecDeque::new();
    let is_near_bg = |lab: [f32; 3], px_edge: u8, local_ref: [f32; 3]| -> bool {
        if px_edge > 34 {
            return false;
        }
        let d_local = lab_dist2(lab, local_ref).sqrt();
        if d_local > 0.085 {
            return false;
        }
        // Also close to at least one border sky/backdrop seed (allows smooth sky vertical gradient!)
        bg_seeds.iter().any(|&s| lab_dist2(lab, s).sqrt() < 0.22)
    };

    // Seed from top row & upper side margins (and transparent pixels if any)
    for x in 0..w {
        let p = small.get_pixel(x as u32, 0);
        if p[3] < 128 || edges[x] < 38 {
            is_bg[x] = true;
            q.push_back((x, 0));
        }
    }
    for y in 0..h {
        for &x in &[0usize, w - 1] {
            let idx = y * w + x;
            let p = small.get_pixel(x as u32, y as u32);
            if !is_bg[idx]
                && (p[3] < 128
                    || (edges[idx] < 34
                        && bg_seeds
                            .iter()
                            .any(|&s| lab_dist2(labs[idx], s).sqrt() < 0.14)))
            {
                is_bg[idx] = true;
                q.push_back((x, y));
            }
        }
    }

    while let Some((cx, cy)) = q.pop_front() {
        let cur_lab = labs[cy * w + cx];
        let neighbors = [
            (cx.wrapping_sub(1), cy),
            (cx + 1, cy),
            (cx, cy.wrapping_sub(1)),
            (cx, cy + 1),
        ];
        for (nx, ny) in neighbors {
            if nx < w && ny < h {
                let nidx = ny * w + nx;
                if is_bg[nidx] {
                    continue;
                }
                let p = small.get_pixel(nx as u32, ny as u32);
                if p[3] < 128 || is_near_bg(labs[nidx], edges[nidx], cur_lab) {
                    is_bg[nidx] = true;
                    q.push_back((nx, ny));
                }
            }
        }
    }

    is_bg.into_iter().map(|b| !b).collect()
}

/// Robust anti-watermark, anti-cloud foreground building silhouette mask (`true` = foreground object).
pub fn extract_foreground_mask(img: &RgbaImage, grid_w: u32, grid_h: u32) -> Vec<bool> {
    let w = grid_w.max(16) as usize;
    let h = grid_h.max(16) as usize;
    let raw = extract_foreground_mask_raw(img, w as u32, h as u32);
    crate::vision::arch::clean_foreground_mask_components(&raw, w, h)
}

pub(crate) struct SilhouetteSummary {
    pub(crate) fg_bbox: [f32; 4], // normalized [x0, y0, x1, y1]
    pub(crate) aspect_wh: f32,
    pub(crate) peak_x_pct: f32,
    pub(crate) peak_y_pct: f32,
    pub(crate) skyline_16: Vec<f32>, // 16 bins: normalized height (0=bottom, 100=top)
    pub(crate) fg_coverage_pct: f32,
    pub(crate) edge_density_pct: f32,
    pub(crate) high_detail_tiles: Vec<String>,
    pub(crate) recommended_dims: [i32; 3],
}

fn analyze_silhouette_geometry(img: &RgbaImage) -> SilhouetteSummary {
    let gw = 96u32;
    let gh = 72u32;
    let mask = extract_foreground_mask(img, gw, gh);
    let w = gw as usize;
    let h = gh as usize;

    let mut min_x = w;
    let mut max_x = 0usize;
    let mut min_y = h;
    let mut max_y = 0usize;
    let mut fg_cnt = 0usize;
    let mut peak_y = h;
    let mut peak_x = w / 2;

    for y in 0..h {
        for x in 0..w {
            if mask[y * w + x] {
                fg_cnt += 1;
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
                if y < peak_y {
                    peak_y = y;
                    peak_x = x;
                }
            }
        }
    }
    if fg_cnt < 12 || max_x <= min_x || max_y <= min_y {
        min_x = w / 10;
        max_x = w * 9 / 10;
        min_y = h / 10;
        max_y = h * 9 / 10;
        peak_y = min_y;
        peak_x = w / 2;
    }

    let x0_n = min_x as f32 / w as f32;
    let y0_n = min_y as f32 / h as f32;
    let x1_n = (max_x + 1) as f32 / w as f32;
    let y1_n = (max_y + 1) as f32 / h as f32;
    let img_aspect = img.width().max(1) as f32 / img.height().max(1) as f32;
    let real_w = (x1_n - x0_n) * img_aspect;
    let real_h = (y1_n - y0_n).max(0.05);
    let aspect_wh = (real_w / real_h * 100.0).round() / 100.0;

    // 16-bin top skyline contour profile inside foreground horizontal span
    let mut skyline_16 = Vec::with_capacity(16);
    for b in 0..16 {
        let bx0 = min_x + ((max_x - min_x + 1) * b) / 16;
        let bx1 = (min_x + ((max_x - min_x + 1) * (b + 1)) / 16)
            .max(bx0 + 1)
            .min(w);
        let mut top_y = max_y;
        for x in bx0..bx1 {
            for y in min_y..=max_y {
                if mask[y * w + x] {
                    top_y = top_y.min(y);
                    break;
                }
            }
        }
        let h_pct =
            ((max_y.saturating_sub(top_y)) as f32 / (max_y - min_y).max(1) as f32 * 100.0).round();
        skyline_16.push(h_pct);
    }

    // Edge detail density & top-3 highest-detail A1..C3 cells (for smart single-image zooming!)
    let small = image::imageops::resize(img, 192, 144, FilterType::Triangle);
    let edges = compute_sobel_edges(&small);
    let sw = small.width() as usize;
    let sh = small.height() as usize;
    let mut strong_edges = 0usize;
    let mut cell_scores: Vec<(f32, String)> = Vec::with_capacity(9);
    let cols = ['A', 'B', 'C'];
    for r in 0..3 {
        for (c, &col_ch) in cols.iter().enumerate() {
            let cx0 = (sw * c) / 3;
            let cx1 = (sw * (c + 1)) / 3;
            let cy0 = (sh * r) / 3;
            let cy1 = (sh * (r + 1)) / 3;
            let mut sum = 0.0f32;
            let mut cnt = 0usize;
            for y in cy0..cy1 {
                for x in cx0..cx1 {
                    let ev = edges[y * sw + x];
                    if ev > 36 {
                        strong_edges += 1;
                    }
                    sum += ev as f32;
                    cnt += 1;
                }
            }
            cell_scores.push((sum / cnt.max(1) as f32, format!("{}{}", col_ch, r + 1)));
        }
    }
    cell_scores.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let high_detail_tiles: Vec<String> = cell_scores.into_iter().take(3).map(|(_, t)| t).collect();
    let edge_density_pct = ((strong_edges as f32 / (sw * sh) as f32) * 1000.0).round() / 10.0;

    // Recommend non-cramped voxel scale based on detail density & silhouette aspect ratio!
    let base_w = if edge_density_pct > 26.0 {
        32
    } else if edge_density_pct > 15.0 {
        26
    } else {
        20
    };
    let rec_h = ((base_w as f32 / aspect_wh.clamp(0.55, 2.2)).round() as i32).clamp(14, 42);
    let rec_d = ((base_w as f32 * 0.78).round() as i32).clamp(14, 36);

    SilhouetteSummary {
        fg_bbox: [
            (x0_n * 1000.0).round() / 10.0,
            (y0_n * 1000.0).round() / 10.0,
            (x1_n * 1000.0).round() / 10.0,
            (y1_n * 1000.0).round() / 10.0,
        ],
        aspect_wh,
        peak_x_pct: ((peak_x as f32 / w as f32) * 1000.0).round() / 10.0,
        peak_y_pct: ((peak_y as f32 / h as f32) * 1000.0).round() / 10.0,
        skyline_16,
        fg_coverage_pct: ((fg_cnt as f32 / (w * h) as f32) * 1000.0).round() / 10.0,
        edge_density_pct,
        high_detail_tiles,
        recommended_dims: [base_w, rec_h, rec_d],
    }
}

fn silhouette_summary_json(s: &SilhouetteSummary) -> Value {
    json!({
        "fg_bbox_pct": s.fg_bbox,
        "aspect_w_over_h": s.aspect_wh,
        "peak_x_pct": s.peak_x_pct,
        "peak_y_pct": s.peak_y_pct,
        "fg_coverage_pct": s.fg_coverage_pct,
        "edge_detail_density_pct": s.edge_density_pct,
        "high_detail_tiles": s.high_detail_tiles,
        "recommended_scale_blocks": s.recommended_dims,
        "skyline_profile_16": s.skyline_16
    })
}

/// Overlay Reference Sobel structural edges in vivid translucent cyan/amber directly onto an Ouranix render!
pub fn overlay_reference_edges_on_render(ref_panel: &RgbaImage, ren_panel: &mut RgbaImage) {
    let w = ren_panel.width().min(ref_panel.width());
    let h = ren_panel.height().min(ref_panel.height());
    let edges = compute_sobel_edges(ref_panel);
    let rw = ref_panel.width() as usize;
    for y in 0..h {
        for x in 0..w {
            let e = edges[y as usize * rw + x as usize];
            if e > 38 {
                let strength = ((e as f32 - 38.0) / 140.0).clamp(0.28, 0.90);
                // Crisp amber-cyan ghost outline so roofline, chimney, dormer & window deviations jump right out!
                let col = if e > 95 {
                    [255u8, 230, 64]
                } else {
                    [56u8, 240, 255]
                };
                blend_px(ren_panel, x as i32, y as i32, col, strength);
            }
        }
    }
}

/// Quantitative Visual-Error Radar: computes per-cell (A1..C3) Oklab color drift (`worst_cells`)
/// + foreground Silhouette IoU, Aspect Ratio mismatch, Peak X shift, and Skyline MAE!
pub fn compute_visual_diff_metrics(
    palette: &Palette,
    ref_panel: &RgbaImage,
    ren_panel: &RgbaImage,
) -> Value {
    let swatches = VanillaSwatchIndex::from_palette(palette);
    let gw = 96u32;
    let gh = 72u32;
    let m_ref = extract_foreground_mask(ref_panel, gw, gh);
    let m_ren = extract_foreground_mask(ren_panel, gw, gh);

    let mut inter = 0usize;
    let mut union = 0usize;
    for (&a, &b) in m_ref.iter().zip(m_ren.iter()) {
        if a && b {
            inter += 1;
        }
        if a || b {
            union += 1;
        }
    }
    let iou_pct = if union > 0 {
        ((inter as f32 / union as f32) * 1000.0).round() / 10.0
    } else {
        0.0
    };

    let (aligned_iou_pct, framing_offset_pct, framing_scale_ratio) =
        crate::vision::arch::compute_aligned_silhouette_metrics(
            &m_ref,
            &m_ren,
            gw as usize,
            gh as usize,
        );
    let ref_lp = crate::vision::arch::estimate_lighting_and_wb(ref_panel, &m_ref);

    let s_ref = analyze_silhouette_geometry(ref_panel);
    let s_ren = analyze_silhouette_geometry(ren_panel);
    let sky_mae =
        if s_ref.skyline_16.len() == s_ren.skyline_16.len() && !s_ref.skyline_16.is_empty() {
            let sum: f32 = s_ref
                .skyline_16
                .iter()
                .zip(s_ren.skyline_16.iter())
                .map(|(a, b)| (a - b).abs())
                .sum();
            ((sum / s_ref.skyline_16.len() as f32) * 10.0).round() / 10.0
        } else {
            0.0
        };

    let ratio_rel = s_ren.aspect_wh / s_ref.aspect_wh.max(0.05);
    let aspect_verdict = if ratio_rel < 0.84 {
        "RENDER_TOO_NARROW_OR_TALL"
    } else if ratio_rel > 1.18 {
        "RENDER_TOO_WIDE_OR_SHORT"
    } else {
        "MATCHED"
    };

    // Per-cell A1..C3 Oklab color drift between Reference and Render
    let cols = ['A', 'B', 'C'];
    let mut cell_drifts: Vec<(f32, Value)> = Vec::with_capacity(9);
    for r in 0..3 {
        for (c, &col_ch) in cols.iter().enumerate() {
            let roi = [
                c as f32 / 3.0,
                r as f32 / 3.0,
                (c + 1) as f32 / 3.0,
                (r + 1) as f32 / 3.0,
            ];
            let mut s1 = Vec::new();
            let mut s2 = Vec::new();
            collect_roi_lab_samples(ref_panel, roi, &mut s1);
            collect_roi_lab_samples(ren_panel, roi, &mut s2);
            if s1.is_empty() || s2.is_empty() {
                continue;
            }
            let mean_lab = |arr: &[[f32; 3]]| -> [f32; 3] {
                let mut acc = [0.0f32; 3];
                for x in arr {
                    acc[0] += x[0];
                    acc[1] += x[1];
                    acc[2] += x[2];
                }
                let inv = 1.0 / arr.len() as f32;
                [acc[0] * inv, acc[1] * inv, acc[2] * inv]
            };
            let l1 = mean_lab(&s1);
            let l2 = mean_lab(&s2);
            let delta = (lab_dist2(l1, l2).sqrt() * 100.0).round() / 100.0;
            let rgb1 = oklab_to_rgb(l1);
            let rgb2 = oklab_to_rgb(l2);
            let cell_name = format!("{}{}", col_ch, r + 1);
            let suggested: Vec<String> = swatches
                .top_matches(l1, 2)
                .into_iter()
                .filter_map(|v| v["block"].as_str().map(|s| s.to_string()))
                .collect();
            cell_drifts.push((
                delta,
                json!({
                    "cell": cell_name,
                    "oklab_delta": delta,
                    "ref_hex": format!("#{:02X}{:02X}{:02X}", rgb1[0], rgb1[1], rgb1[2]),
                    "render_hex": format!("#{:02X}{:02X}{:02X}", rgb2[0], rgb2[1], rgb2[2]),
                    "ref_vanilla_hints": suggested
                }),
            ));
        }
    }
    cell_drifts.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let worst_cells: Vec<Value> = cell_drifts.into_iter().take(3).map(|(_, v)| v).collect();

    let mut hints: Vec<String> = Vec::new();
    if aspect_verdict != "MATCHED" {
        hints.push(format!(
            "Proportion mismatch ({}): ref aspect W/H={:.2} vs render W/H={:.2}",
            aspect_verdict, s_ref.aspect_wh, s_ren.aspect_wh
        ));
    }
    let peak_dx = s_ren.peak_x_pct - s_ref.peak_x_pct;
    if peak_dx.abs() > 8.0 {
        hints.push(format!(
            "Highest peak shifted horizontally by {:+.1}% (ref={:.1}%, render={:.1}%)",
            peak_dx, s_ref.peak_x_pct, s_ren.peak_x_pct
        ));
    }
    if sky_mae > 14.0 {
        hints.push(format!(
            "Roofline/skyline contour MAE={:.1}% — check roof pitch, eaves height, or chimney/dormer placement",
            sky_mae
        ));
    }
    if let Some(wc) = worst_cells.first()
        && wc["oklab_delta"].as_f64().unwrap_or(0.0) > 0.14
    {
        let block_list = wc["ref_vanilla_hints"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str())
                    .collect::<Vec<_>>()
                    .join(" / ")
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "vanilla palette match".to_string());
        hints.push(format!(
            "Largest color mismatch in cell {} (delta={:.2}: ref {} vs render {}; try {})",
            wc["cell"].as_str().unwrap_or("?"),
            wc["oklab_delta"].as_f64().unwrap_or(0.0),
            wc["ref_hex"].as_str().unwrap_or("?"),
            wc["render_hex"].as_str().unwrap_or("?"),
            block_list
        ));
    }

    json!({
        "silhouette_iou_pct": iou_pct,
        "aligned_silhouette_iou_pct": aligned_iou_pct,
        "framing_offset_pct": framing_offset_pct,
        "framing_scale_ratio": framing_scale_ratio,
        "ref_lighting": crate::vision::arch::lighting_profile_json(&ref_lp),
        "ref_aspect_wh": s_ref.aspect_wh,
        "render_aspect_wh": s_ren.aspect_wh,
        "aspect_verdict": aspect_verdict,
        "ref_peak_x_pct": s_ref.peak_x_pct,
        "render_peak_x_pct": s_ren.peak_x_pct,
        "skyline_mae_pct": sky_mae,
        "worst_cells": worst_cells,
        "actionable_hints": hints
    })
}

// ============================================================================
// Single-Image Reference Analyzer (Upgraded: FG-Focused Crops + Edges + Geometry!)
// ============================================================================

fn parse_tile_roi(tile: &str) -> Option<([f32; 4], String)> {
    let t = tile.trim().to_ascii_uppercase();
    if t.len() == 2 {
        let col = match t.as_bytes()[0] {
            b'A' => 0,
            b'B' => 1,
            b'C' => 2,
            _ => return None,
        };
        let row = match t.as_bytes()[1] {
            b'1' => 0,
            b'2' => 1,
            b'3' => 2,
            _ => return None,
        };
        let pad = 0.06f32;
        let x0 = (col as f32 / 3.0 - pad).clamp(0.0, 1.0);
        let x1 = ((col + 1) as f32 / 3.0 + pad).clamp(0.0, 1.0);
        let y0 = (row as f32 / 3.0 - pad).clamp(0.0, 1.0);
        let y1 = ((row + 1) as f32 / 3.0 + pad).clamp(0.0, 1.0);
        return Some(([x0, y0, x1, y1], t));
    }
    None
}

fn resize_fit(img: &RgbaImage, max_w: u32, max_h: u32) -> RgbaImage {
    let (w, h) = (img.width().max(1), img.height().max(1));
    let scale = (max_w as f32 / w as f32)
        .min(max_h as f32 / h as f32)
        .min(1.0);
    if scale >= 0.999 {
        return img.clone();
    }
    let nw = ((w as f32 * scale).round() as u32).max(16);
    let nh = ((h as f32 * scale).round() as u32).max(16);
    image::imageops::resize(img, nw, nh, FilterType::Lanczos3)
}

pub(crate) fn crop_region_rgba(
    img: &RgbaImage,
    roi: [f32; 4],
    target_w: u32,
    target_h: u32,
) -> RgbaImage {
    let (w, h) = (img.width().max(1), img.height().max(1));
    let x0 = ((roi[0].clamp(0.0, 0.98) * w as f32).floor() as u32).min(w - 1);
    let y0 = ((roi[1].clamp(0.0, 0.98) * h as f32).floor() as u32).min(h - 1);
    let x1 = ((roi[2].clamp(0.02, 1.0) * w as f32).ceil() as u32).clamp(x0 + 1, w);
    let y1 = ((roi[3].clamp(0.02, 1.0) * h as f32).ceil() as u32).clamp(y0 + 1, h);
    let sub = image::imageops::crop_imm(img, x0, y0, x1 - x0, y1 - y0).to_image();
    let mut canvas: RgbaImage =
        ImageBuffer::from_pixel(target_w, target_h, Rgba([16, 22, 34, 255]));
    let s = (target_w as f32 / sub.width().max(1) as f32)
        .min(target_h as f32 / sub.height().max(1) as f32);
    let nw = ((sub.width() as f32 * s).round() as u32).clamp(1, target_w);
    let nh = ((sub.height() as f32 * s).round() as u32).clamp(1, target_h);
    let resized = image::imageops::resize(&sub, nw, nh, FilterType::Lanczos3);
    let ox = (target_w - nw) / 2;
    let oy = (target_h - nh) / 2;
    for y in 0..nh {
        for x in 0..nw {
            canvas.put_pixel(ox + x, oy + y, *resized.get_pixel(x, y));
        }
    }
    canvas
}

/// Analyze ANY local reference image for complete, zero-blindspot architectural comprehension:
/// - `ref_view`: `"both"` (A1-C3 gridded+ruled overview + foreground-focused 2x2 high-res overlapping crops),
///   `"grid"`, `"crops"`, `"edges"` (high-contrast Sobel structural blueprint!), or `"all"` (grid + crops + edges!).
/// - `tile="A1".."C3"` or `crop=[x0,y0,x1,y1]` returns full-resolution zoomed crop + dedicated ROI Oklab palette.
/// - Always includes `single_view_geometry` (silhouette bbox, aspect ratio, skyline profile, high-detail tiles, recommended voxel scale!).
pub type ReferenceAnalysisOutput = (Vec<(String, Vec<u8>)>, Value);
pub type CamPoseTuple = ([f32; 3], [f32; 3], f32, f32, Option<i32>);
pub type WorldCamPose<'a> = (
    &'a crate::world::World,
    [f32; 3],
    [f32; 3],
    f32,
    f32,
    Option<i32>,
);
pub type VisualHullOutput = (Vec<u8>, Value, Vec<[i32; 3]>);

pub fn analyze_reference_image(
    palette: &Palette,
    ref_path: &Path,
    ref_view: &str,
    crop_opt: Option<[f32; 4]>,
    tile_opt: Option<&str>,
    width: u32,
    height: u32,
) -> Result<ReferenceAnalysisOutput, String> {
    analyze_reference_image_with_opts(
        palette,
        ref_path,
        ref_view,
        crop_opt,
        tile_opt,
        [width, height],
        true,
    )
}

pub fn analyze_reference_image_with_opts(
    palette: &Palette,
    ref_path: &Path,
    ref_view: &str,
    crop_opt: Option<[f32; 4]>,
    tile_opt: Option<&str>,
    dims: [u32; 2],
    render_images: bool,
) -> Result<ReferenceAnalysisOutput, String> {
    let [width, height] = dims;
    let raw_bytes = std::fs::read(ref_path)
        .map_err(|e| format!("Failed to read reference_image {:?}: {}", ref_path, e))?;
    let src = crate::io_guard::decode_image_standard(&raw_bytes)
        .map_err(|e| format!("Failed to decode reference_image {:?}: {}", ref_path, e))?
        .to_rgba8();
    let (sw, sh) = (src.width(), src.height());
    let aspect = (sw as f32 / sh.max(1) as f32 * 100.0).round() / 100.0;
    let swatches = VanillaSwatchIndex::from_palette(palette);
    let geom = analyze_silhouette_geometry(&src);

    let out_w = width.clamp(640, 1600);
    let out_h = height.clamp(420, 1200);

    let explicit_roi = crop_opt
        .map(|c| {
            let x0 = c[0].min(c[2]).clamp(0.0, 0.98);
            let y0 = c[1].min(c[3]).clamp(0.0, 0.98);
            let x1 = c[0].max(c[2]).clamp(x0 + 0.02, 1.0);
            let y1 = c[1].max(c[3]).clamp(y0 + 0.02, 1.0);
            (
                [x0, y0, x1, y1],
                format!(
                    "CROP {:.0}%-{:.0}%X {:.0}%-{:.0}%Y",
                    x0 * 100.0,
                    x1 * 100.0,
                    y0 * 100.0,
                    y1 * 100.0
                ),
            )
        })
        .or_else(|| tile_opt.and_then(parse_tile_roi));

    if let Some((roi, lbl)) = explicit_roi {
        let mut zoomed = crop_region_rgba(&src, roi, out_w, out_h);
        draw_text_badge(
            &mut zoomed,
            [10, 10],
            &format!("REF ZOOM {}", lbl),
            2,
            [254, 240, 138],
            [12, 18, 30],
            0.82,
        );
        let roi_swatches = extract_roi_swatches(&src, roi, 5, &swatches, 3);
        let meta = json!({
            "preset": "analyze_ref",
            "mode": "zoom",
            "source_resolution": [sw, sh],
            "aspect_ratio": aspect,
            "zoom_label": lbl,
            "roi_normalized": roi,
            "target_mc_version": palette.target_version.as_str(),
            "roi_vanilla_palette": roi_swatches
        });
        let imgs = if render_images {
            vec![("zoom".into(), encode_png(&zoomed))]
        } else {
            Vec::new()
        };
        return Ok((imgs, meta));
    }

    let mode = ref_view.trim().to_ascii_lowercase();
    let want_grid =
        render_images && (mode.is_empty() || mode == "both" || mode == "grid" || mode == "all");
    let want_crops =
        render_images && (mode.is_empty() || mode == "both" || mode == "crops" || mode == "all");
    let want_edges = render_images && (mode == "edges" || mode == "all");
    let want_salient =
        render_images && (mode == "salient_crops" || mode == "salient" || mode == "all");

    let fg_mask = extract_foreground_mask(&src, 96, 72);
    let lp = crate::vision::arch::estimate_lighting_and_wb(&src, &fg_mask);
    let albedo_img = crate::vision::arch::apply_chromatic_adaptation(&src, lp.wb_gains);
    let salient_rois = crate::vision::arch::detect_salient_detail_regions(&src, &fg_mask);
    let structure_meta = crate::vision::arch::analyze_architectural_structure(&src, &geom);
    let depth_meta = crate::vision::arch::estimate_25d_depth_layers(&src, &geom);

    let mut images: Vec<(String, Vec<u8>)> = Vec::new();
    if want_grid {
        let mut grid_img = resize_fit(&src, out_w, out_h);
        overlay_a1_c3_grid(&mut grid_img, true);
        if want_salient {
            crate::vision::arch::draw_salient_boxes_overlay(&mut grid_img, &salient_rois);
        }
        let gh = grid_img.height() as i32;
        draw_text_badge(
            &mut grid_img,
            [10, gh - 26],
            "REF A1-C3 GRID + 15% EDGE GUIDES",
            1,
            [241, 245, 249],
            [10, 16, 28],
            0.80,
        );
        images.push(("grid".into(), encode_png(&grid_img)));
    }
    if want_crops {
        // Smart Foreground-Aware 2x2 overlapping crops: tighten top sky whitespace while keeping full width & 15% edges!
        let fg_y0 = (geom.fg_bbox[1] / 100.0 - 0.06).clamp(0.0, 0.25);
        let fg_y1 = (geom.fg_bbox[3] / 100.0 + 0.04).clamp(0.75, 1.0);
        let ym = (fg_y0 + fg_y1) * 0.5;
        let overlap_y = ((fg_y1 - fg_y0) * 0.09).max(0.04);

        let pw = (out_w / 2).max(320);
        let ph = (out_h / 2).max(240);
        let full_w = pw * 2;
        let full_h = ph * 2;
        let mut sheet: RgbaImage = ImageBuffer::from_pixel(full_w, full_h, Rgba([16, 22, 34, 255]));
        let specs: [([f32; 4], u32, u32, &str); 4] = [
            (
                [0.00, fg_y0, 0.58, (ym + overlap_y).min(1.0)],
                0,
                0,
                "1 TL A1-B2",
            ),
            (
                [0.42, fg_y0, 1.00, (ym + overlap_y).min(1.0)],
                pw,
                0,
                "2 TR B1-C2",
            ),
            (
                [0.00, (ym - overlap_y).max(0.0), 0.58, fg_y1],
                0,
                ph,
                "3 BL A2-B3",
            ),
            (
                [0.42, (ym - overlap_y).max(0.0), 1.00, fg_y1],
                pw,
                ph,
                "4 BR B2-C3",
            ),
        ];
        for (roi, ox, oy, tag) in specs {
            let mut tile_img = crop_region_rgba(&src, roi, pw, ph);
            draw_text_badge(
                &mut tile_img,
                [8, 8],
                tag,
                2,
                [254, 240, 138],
                [10, 16, 28],
                0.82,
            );
            for y in 0..ph {
                for x in 0..pw {
                    sheet.put_pixel(ox + x, oy + y, *tile_img.get_pixel(x, y));
                }
            }
        }
        let border = Rgba([30u8, 41, 59, 255]);
        for y in 0..full_h {
            sheet.put_pixel(pw.saturating_sub(1), y, border);
            sheet.put_pixel(pw.min(full_w - 1), y, border);
        }
        for x in 0..full_w {
            sheet.put_pixel(x, ph.saturating_sub(1), border);
            sheet.put_pixel(x, ph.min(full_h - 1), border);
        }
        images.push(("crops_2x2".into(), encode_png(&sheet)));
    }
    if want_edges {
        let edge_img = render_edge_blueprint_image(&src, out_w, out_h);
        images.push(("sobel_edges".into(), encode_png(&edge_img)));
    }
    let salient_details = if want_salient {
        let (sal_sheet, det) = crate::vision::arch::render_salient_crops_sheet(
            &src,
            &albedo_img,
            &salient_rois,
            &swatches,
            out_w,
            out_h,
        );
        images.push(("salient_crops".into(), encode_png(&sal_sheet)));
        det
    } else {
        salient_rois
            .iter()
            .enumerate()
            .map(|(i, roi)| json!({ "id": format!("S{}", i + 1), "roi_normalized": roi }))
            .collect()
    };

    let bands = json!({
        "top_roof_band": extract_roi_swatches(&src, [0.10, 0.02, 0.90, 0.36], 3, &swatches, 3),
        "mid_facade_band": extract_roi_swatches(&src, [0.12, 0.32, 0.88, 0.72], 4, &swatches, 3),
        "base_ground_band": extract_roi_swatches(&src, [0.05, 0.68, 0.95, 0.98], 3, &swatches, 3),
        "left_edge_15pct": extract_roi_swatches(&src, [0.00, 0.15, 0.18, 0.95], 2, &swatches, 2),
        "right_edge_15pct": extract_roi_swatches(&src, [0.82, 0.15, 1.00, 0.95], 2, &swatches, 2),
    });

    let albedo_bands = json!({
        "top_roof_band": crate::vision::arch::extract_albedo_paired_band_palette(&albedo_img, [0.10, 0.02, 0.90, 0.36], 3, &swatches),
        "mid_facade_band": crate::vision::arch::extract_albedo_paired_band_palette(&albedo_img, [0.12, 0.32, 0.88, 0.72], 3, &swatches),
        "base_ground_band": crate::vision::arch::extract_albedo_paired_band_palette(&albedo_img, [0.05, 0.68, 0.95, 0.98], 2, &swatches),
    });

    let mut grid_palette = serde_json::Map::new();
    let cols = ['A', 'B', 'C'];
    for r in 0..3 {
        for (c, &col_ch) in cols.iter().enumerate() {
            let key = format!("{}{}", col_ch, r + 1);
            let roi = [
                c as f32 / 3.0,
                r as f32 / 3.0,
                (c + 1) as f32 / 3.0,
                (r + 1) as f32 / 3.0,
            ];
            grid_palette.insert(key, json!(extract_roi_swatches(&src, roi, 2, &swatches, 2)));
        }
    }

    let meta = json!({
        "preset": "analyze_ref",
        "mode": if mode.is_empty() { "both" } else { mode.as_str() },
        "source_resolution": [sw, sh],
        "aspect_ratio": aspect,
        "target_mc_version": palette.target_version.as_str(),
        "images_returned": images.iter().map(|(k, _)| k.clone()).collect::<Vec<_>>(),
        "single_view_geometry": silhouette_summary_json(&geom),
        "architectural_structure": structure_meta,
        "lighting_profile": crate::vision::arch::lighting_profile_json(&lp),
        "depth_layers": depth_meta,
        "salient_regions": salient_details,
        "albedo_debiased_palette": albedo_bands,
        "vanilla_palette_by_band": bands,
        "vanilla_palette_by_cell": Value::Object(grid_palette),
        "vision_tip": "Lock architectural_structure (symmetry/bays/roof_pitch_deg/y_datum) + depth_layers + albedo_debiased_palette (sunlit + shadow companion); call ref_view='salient_crops' or 'all' for auto-detected hero detail crops!"
    });
    Ok((images, meta))
}

// ============================================================================
// Side-by-Side Visual Diff + Ghost Edge Overlay + Quantitative Error Radar!
// ============================================================================

/// Compose a 1:1 Side-by-Side Visual Diff Sheet (LEFT = Reference Image, RIGHT = Live Ouranix Render)
/// with optional matching A1-C3 grids, Sobel `edge_overlay`, Semantic Diff overlay (Cyan/Magenta/Amber),
/// optional Z-buffer 3D `fix_boxes_world`, and quantitative Oklab/silhouette `diff_metrics`!
pub fn compose_side_by_side_diff_with_metrics_ex(
    world_cam: Option<WorldCamPose<'_>>,
    palette: &Palette,
    ref_path: &Path,
    render_png_bytes: &[u8],
    overlay_grid: bool,
    edge_overlay: bool,
    semantic_overlay: bool,
) -> Result<(Vec<u8>, Value), String> {
    let ref_raw = std::fs::read(ref_path)
        .map_err(|e| format!("Failed to read compare_image {:?}: {}", ref_path, e))?;
    let ref_img = crate::io_guard::decode_image_standard(&ref_raw)
        .map_err(|e| format!("Failed to decode compare_image {:?}: {}", ref_path, e))?
        .to_rgba8();
    let mut ren_img = crate::io_guard::decode_image_standard(render_png_bytes)
        .map_err(|e| format!("Failed to decode render PNG: {}", e))?
        .to_rgba8();

    let pw = ren_img.width().max(320);
    let ph = ren_img.height().max(240);
    if ren_img.width() != pw || ren_img.height() != ph {
        ren_img = image::imageops::resize(&ren_img, pw, ph, FilterType::Triangle);
    }
    let mut left_panel = crop_region_rgba(&ref_img, [0.0, 0.0, 1.0, 1.0], pw, ph);

    // Compute quantitative error radar + Z-buffer 3D fix boxes BEFORE drawing overlays/badges!
    let mut metrics = compute_visual_diff_metrics(palette, &left_panel, &ren_img);
    if let Some((w, cam, look_at, fov_deg, max_dist, clip_y)) = world_cam {
        let fix_boxes = crate::vision::arch::compute_3d_fix_boxes(
            w,
            &left_panel,
            &ren_img,
            &crate::raycast::CameraView::new(
                cam,
                look_at,
                fov_deg,
                [0, 0],
                max_dist,
                "day",
                clip_y,
            ),
        );
        if !fix_boxes.is_empty() {
            metrics["fix_boxes_world"] = json!(fix_boxes);
        }
    }

    if semantic_overlay {
        crate::vision::arch::overlay_semantic_diff_on_render(&left_panel, &mut ren_img);
    }
    if edge_overlay {
        overlay_reference_edges_on_render(&left_panel, &mut ren_img);
    }
    if overlay_grid {
        overlay_a1_c3_grid(&mut left_panel, false);
        overlay_a1_c3_grid(&mut ren_img, false);
    }
    let sc = if pw >= 720 { 2 } else { 1 };
    let r_tag = match (semantic_overlay, edge_overlay) {
        (true, true) => "RENDER + SEMANTIC + EDGES",
        (true, false) => "RENDER + SEMANTIC DIFF",
        (false, true) => "RENDER + REF EDGES",
        (false, false) => "OURANIX RENDER",
    };
    draw_text_badge(
        &mut left_panel,
        [8, 8],
        "REFERENCE",
        sc,
        [254, 240, 138],
        [10, 16, 28],
        0.84,
    );
    draw_text_badge(
        &mut ren_img,
        [8, 8],
        r_tag,
        sc,
        [125, 245, 255],
        [10, 16, 28],
        0.84,
    );

    let div = 4u32;
    let mut canvas: RgbaImage = ImageBuffer::from_pixel(pw * 2 + div, ph, Rgba([22, 30, 44, 255]));
    for y in 0..ph {
        for x in 0..pw {
            canvas.put_pixel(x, y, *left_panel.get_pixel(x, y));
            canvas.put_pixel(pw + div + x, y, *ren_img.get_pixel(x, y));
        }
    }
    Ok((encode_png(&canvas), metrics))
}

pub fn compose_side_by_side_diff_with_metrics(
    palette: &Palette,
    ref_path: &Path,
    render_png_bytes: &[u8],
    overlay_grid: bool,
    edge_overlay: bool,
) -> Result<(Vec<u8>, Value), String> {
    compose_side_by_side_diff_with_metrics_ex(
        None,
        palette,
        ref_path,
        render_png_bytes,
        overlay_grid,
        edge_overlay,
        false,
    )
}

pub fn compose_side_by_side_diff(
    ref_path: &Path,
    render_png_bytes: &[u8],
    overlay_grid: bool,
) -> Result<Vec<u8>, String> {
    let ref_raw = std::fs::read(ref_path)
        .map_err(|e| format!("Failed to read compare_image {:?}: {}", ref_path, e))?;
    let ref_img = crate::io_guard::decode_image_standard(&ref_raw)
        .map_err(|e| format!("Failed to decode compare_image {:?}: {}", ref_path, e))?
        .to_rgba8();
    let mut ren_img = crate::io_guard::decode_image_standard(render_png_bytes)
        .map_err(|e| format!("Failed to decode render PNG: {}", e))?
        .to_rgba8();

    let pw = ren_img.width().max(320);
    let ph = ren_img.height().max(240);
    if ren_img.width() != pw || ren_img.height() != ph {
        ren_img = image::imageops::resize(&ren_img, pw, ph, FilterType::Triangle);
    }
    let mut left_panel = crop_region_rgba(&ref_img, [0.0, 0.0, 1.0, 1.0], pw, ph);
    if overlay_grid {
        overlay_a1_c3_grid(&mut left_panel, false);
        overlay_a1_c3_grid(&mut ren_img, false);
    }
    let sc = if pw >= 720 { 2 } else { 1 };
    draw_text_badge(
        &mut left_panel,
        [8, 8],
        "REFERENCE",
        sc,
        [254, 240, 138],
        [10, 16, 28],
        0.84,
    );
    draw_text_badge(
        &mut ren_img,
        [8, 8],
        "OURANIX RENDER",
        sc,
        [125, 245, 255],
        [10, 16, 28],
        0.84,
    );

    let div = 4u32;
    let mut canvas: RgbaImage = ImageBuffer::from_pixel(pw * 2 + div, ph, Rgba([22, 30, 44, 255]));
    for y in 0..ph {
        for x in 0..pw {
            canvas.put_pixel(x, y, *left_panel.get_pixel(x, y));
            canvas.put_pixel(pw + div + x, y, *ren_img.get_pixel(x, y));
        }
    }
    Ok(encode_png(&canvas))
}

// ============================================================================
// Multi-View Reference Intake Board + Fused Oklab Palette (`analyze_multiview`)
// ============================================================================

#[derive(Clone)]
pub struct MultiViewInput {
    pub view: String,
    pub path: String,
    pub label: String,
}

/// Analyze 1..=12 multi-view reference images simultaneously:
/// - Renders a unified Multi-View Reference Board with A1-C3 grids & shared horizontal Y-datum lines;
/// - Computes Fused Raw + Albedo De-Biased Multi-View Oklab Vanilla Palettes (eliminating shader/lighting bias!);
/// - Reports per-view silhouette geometry, structural symmetry/bays/roof-pitch, lighting profile & 3D scale!
pub fn analyze_multiview_references(
    palette: &Palette,
    views: &[MultiViewInput],
    width: u32,
    height: u32,
) -> Result<(Vec<u8>, Value), String> {
    if views.is_empty() {
        return Err("analyze_multiview requires at least 1 entry in 'views'".into());
    }
    let swatches = VanillaSwatchIndex::from_palette(palette);
    let n = views.len().min(12);
    let cols_grid = if n == 1 {
        1u32
    } else if n <= 6 {
        2u32
    } else {
        3u32
    };
    let rows_grid = (n as u32).div_ceil(cols_grid);
    let pw = (width / cols_grid).clamp(320, 760);
    let ph = (height / rows_grid.max(1)).clamp(200, 480);
    let div = 4u32;
    let full_w = pw * cols_grid + div * (cols_grid - 1);
    let full_h = ph * rows_grid + div * (rows_grid - 1);
    let mut board: RgbaImage = ImageBuffer::from_pixel(full_w, full_h, Rgba([18, 26, 38, 255]));

    let mut roof_samples: Vec<[f32; 3]> = Vec::new();
    let mut wall_samples: Vec<[f32; 3]> = Vec::new();
    let mut base_samples: Vec<[f32; 3]> = Vec::new();
    let mut alb_roof: Vec<[f32; 3]> = Vec::new();
    let mut alb_wall: Vec<[f32; 3]> = Vec::new();
    let mut alb_base: Vec<[f32; 3]> = Vec::new();
    let mut per_view_json: Vec<Value> = Vec::with_capacity(n);
    let mut front_w = 24i32;
    let mut side_d = 20i32;
    let mut max_h = 20i32;
    let mut inferred_tod = "day".to_string();

    for (idx, v) in views.iter().take(n).enumerate() {
        let raw = std::fs::read(&v.path)
            .map_err(|e| format!("Failed to read view '{}' ({}): {}", v.view, v.path, e))?;
        let src = crate::io_guard::decode_image_standard(&raw)
            .map_err(|e| format!("Failed to decode view '{}' ({}): {}", v.view, v.path, e))?
            .to_rgba8();

        let fg_mask = extract_foreground_mask(&src, 96, 72);
        let lp = crate::vision::arch::estimate_lighting_and_wb(&src, &fg_mask);
        if idx == 0 {
            inferred_tod = lp.inferred_time_of_day.clone();
        }
        let albedo = crate::vision::arch::apply_chromatic_adaptation(&src, lp.wb_gains);

        collect_roi_lab_samples(&src, [0.10, 0.02, 0.90, 0.36], &mut roof_samples);
        collect_roi_lab_samples(&src, [0.12, 0.32, 0.88, 0.72], &mut wall_samples);
        collect_roi_lab_samples(&src, [0.05, 0.68, 0.95, 0.98], &mut base_samples);
        collect_roi_lab_samples(&albedo, [0.10, 0.02, 0.90, 0.36], &mut alb_roof);
        collect_roi_lab_samples(&albedo, [0.12, 0.32, 0.88, 0.72], &mut alb_wall);
        collect_roi_lab_samples(&albedo, [0.05, 0.68, 0.95, 0.98], &mut alb_base);

        let geom = analyze_silhouette_geometry(&src);
        let structure = crate::vision::arch::analyze_architectural_structure(&src, &geom);
        let vn = v.view.to_ascii_lowercase();
        if vn.contains("front") || vn.contains("back") {
            front_w = front_w.max(geom.recommended_dims[0]);
            max_h = max_h.max(geom.recommended_dims[1]);
        } else if vn.contains("left") || vn.contains("right") || vn.contains("side") {
            side_d = ((max_h as f32 * geom.aspect_wh).round() as i32).clamp(14, 48);
        } else {
            max_h = max_h.max(geom.recommended_dims[1]);
        }

        per_view_json.push(json!({
            "index": idx + 1,
            "view": v.view,
            "label": v.label,
            "source_resolution": [src.width(), src.height()],
            "lighting": crate::vision::arch::lighting_profile_json(&lp),
            "geometry": silhouette_summary_json(&geom),
            "structure": structure,
        }));

        let mut tile = crop_region_rgba(&src, [0.0, 0.0, 1.0, 1.0], pw, ph);
        overlay_a1_c3_grid(&mut tile, true);
        // Shared horizontal Y-datum alignment reference hairlines (25%, 50%, 75%) across ALL panels!
        for pct in [0.25f32, 0.50, 0.75] {
            let yy = (ph as f32 * pct).round() as i32;
            for x in (0..pw as i32).step_by(10) {
                draw_line_blend(
                    &mut tile,
                    x,
                    yy,
                    (x + 4).min(pw as i32 - 1),
                    yy,
                    [255, 168, 76],
                    0.45,
                );
            }
        }
        let badge = format!("{} {} ({})", idx + 1, v.view.to_ascii_uppercase(), v.label);
        draw_text_badge(
            &mut tile,
            [8, 8],
            &badge,
            1,
            [254, 240, 138],
            [10, 16, 28],
            0.85,
        );

        let gx = (idx as u32 % cols_grid) * (pw + div);
        let gy = (idx as u32 / cols_grid) * (ph + div);
        for y in 0..ph {
            for x in 0..pw {
                board.put_pixel(gx + x, gy + y, *tile.get_pixel(x, y));
            }
        }
    }

    let fused_palette = json!({
        "top_roof_band": kmeans_oklab_swatches(&mut roof_samples, 3, &swatches, 3),
        "mid_facade_band": kmeans_oklab_swatches(&mut wall_samples, 4, &swatches, 3),
        "base_ground_band": kmeans_oklab_swatches(&mut base_samples, 3, &swatches, 3),
    });
    let fused_albedo = json!({
        "top_roof_band": kmeans_oklab_swatches(&mut alb_roof, 3, &swatches, 3),
        "mid_facade_band": kmeans_oklab_swatches(&mut alb_wall, 4, &swatches, 3),
        "base_ground_band": kmeans_oklab_swatches(&mut alb_base, 3, &swatches, 3),
    });

    let meta = json!({
        "preset": "analyze_multiview",
        "view_count": n,
        "target_mc_version": palette.target_version.as_str(),
        "inferred_time_of_day": inferred_tod,
        "recommended_3d_scale_blocks": [front_w, max_h, side_d],
        "per_view_geometry": per_view_json,
        "fused_albedo_vanilla_palette": fused_albedo,
        "fused_vanilla_palette_by_band": fused_palette,
        "workflow_tip": "Lock ONE shared Y-datum table from per_view_geometry[*].structure, prefer fused_albedo_vanilla_palette when refs have shader tint, and verify via preset='multiview_diff' with auto_match_camera=true and diff_mode='semantic_edges'!"
    });
    Ok((encode_png(&board), meta))
}

// ============================================================================
// Multi-View Sync Visual Diff Matrix (`multiview_diff`)
// ============================================================================

pub struct MultiViewDiffItem<'a> {
    pub view: &'a str,
    pub ref_path: &'a Path,
    pub render_png: &'a [u8],
    pub cam: Option<CamPoseTuple>,
    pub matched_pose: Option<Value>,
}

/// Stitch 1..=6 `(view, ref_path, render_png)` pairs into one synchronized multi-row
/// `REF | RENDER` Visual Diff Matrix with A1-C3 grids, Sobel `edge_overlay`, Semantic Diff overlay,
/// Z-buffer 3D `fix_boxes_world`, and per-view quantitative radar!
pub fn compose_multiview_diff_ex(
    world_opt: Option<&crate::world::World>,
    palette: &Palette,
    items: &[MultiViewDiffItem<'_>],
    overlay_grid: bool,
    edge_overlay: bool,
    semantic_overlay: bool,
) -> Result<(Vec<u8>, Value), String> {
    if items.is_empty() {
        return Err("multiview_diff requires at least 1 view item".into());
    }
    let mut row_imgs: Vec<RgbaImage> = Vec::with_capacity(items.len());
    let mut per_view_metrics: Vec<Value> = Vec::with_capacity(items.len());
    let mut iou_sum = 0.0f64;
    let mut aligned_iou_sum = 0.0f64;

    for (idx, item) in items.iter().enumerate() {
        let vname = item.view;
        let ref_raw = std::fs::read(item.ref_path).map_err(|e| {
            format!(
                "Failed to read view '{}' ref {:?}: {}",
                vname, item.ref_path, e
            )
        })?;
        let ref_im = crate::io_guard::decode_image_standard(&ref_raw)
            .map_err(|e| {
                format!(
                    "Failed to decode view '{}' ref {:?}: {}",
                    vname, item.ref_path, e
                )
            })?
            .to_rgba8();
        let mut ren_im = crate::io_guard::decode_image_standard(item.render_png)
            .map_err(|e| format!("Failed to decode view '{}' render PNG: {}", vname, e))?
            .to_rgba8();

        let pw = ren_im.width().max(280);
        let ph = ren_im.height().max(180);
        let mut left = crop_region_rgba(&ref_im, [0.0, 0.0, 1.0, 1.0], pw, ph);
        let mut m = compute_visual_diff_metrics(palette, &left, &ren_im);
        iou_sum += m["silhouette_iou_pct"].as_f64().unwrap_or(0.0);
        aligned_iou_sum += m["aligned_silhouette_iou_pct"].as_f64().unwrap_or(0.0);

        if let (Some(w), Some((vc, vl, vf, vmax, cy))) = (world_opt, item.cam) {
            let fix_boxes = crate::vision::arch::compute_3d_fix_boxes(
                w,
                &left,
                &ren_im,
                &crate::raycast::CameraView::new(vc, vl, vf, [0, 0], vmax, "day", cy),
            );
            if !fix_boxes.is_empty() {
                m["fix_boxes_world"] = json!(fix_boxes);
            }
        }
        if let Some(ref mp) = item.matched_pose {
            m["auto_matched_camera"] = mp.clone();
        }

        if semantic_overlay {
            crate::vision::arch::overlay_semantic_diff_on_render(&left, &mut ren_im);
        }
        if edge_overlay {
            overlay_reference_edges_on_render(&left, &mut ren_im);
        }
        if overlay_grid {
            overlay_a1_c3_grid(&mut left, false);
            overlay_a1_c3_grid(&mut ren_im, false);
        }
        let l_tag = format!("{} {} REF", idx + 1, vname.to_ascii_uppercase());
        let r_tag = match (semantic_overlay, edge_overlay) {
            (true, true) => format!("{} {} SEMANTIC+EDGES", idx + 1, vname.to_ascii_uppercase()),
            (true, false) => format!("{} {} SEMANTIC DIFF", idx + 1, vname.to_ascii_uppercase()),
            (false, true) => format!("{} {} RENDER+EDGES", idx + 1, vname.to_ascii_uppercase()),
            (false, false) => format!("{} {} RENDER", idx + 1, vname.to_ascii_uppercase()),
        };
        draw_text_badge(
            &mut left,
            [6, 6],
            &l_tag,
            1,
            [254, 240, 138],
            [10, 16, 28],
            0.85,
        );
        draw_text_badge(
            &mut ren_im,
            [6, 6],
            &r_tag,
            1,
            [125, 245, 255],
            [10, 16, 28],
            0.85,
        );

        let div = 4u32;
        let mut row: RgbaImage = ImageBuffer::from_pixel(pw * 2 + div, ph, Rgba([22, 30, 44, 255]));
        for y in 0..ph {
            for x in 0..pw {
                row.put_pixel(x, y, *left.get_pixel(x, y));
                row.put_pixel(pw + div + x, y, *ren_im.get_pixel(x, y));
            }
        }
        row_imgs.push(row);
        per_view_metrics.push(json!({
            "view": vname,
            "metrics": m
        }));
    }

    let full_w = row_imgs.iter().map(|r| r.width()).max().unwrap_or(640);
    let rdiv = 4u32;
    let full_h: u32 = row_imgs.iter().map(|r| r.height()).sum::<u32>()
        + rdiv * (row_imgs.len().saturating_sub(1) as u32);
    let mut sheet: RgbaImage = ImageBuffer::from_pixel(full_w, full_h, Rgba([16, 22, 34, 255]));
    let mut cy = 0u32;
    for r in &row_imgs {
        for y in 0..r.height() {
            for x in 0..r.width() {
                sheet.put_pixel(x, cy + y, *r.get_pixel(x, y));
            }
        }
        cy += r.height() + rdiv;
    }

    let mean_iou = ((iou_sum / items.len() as f64) * 10.0).round() / 10.0;
    let mean_aligned = ((aligned_iou_sum / items.len() as f64) * 10.0).round() / 10.0;
    let meta = json!({
        "preset": "multiview_diff",
        "view_count": items.len(),
        "edge_overlay": edge_overlay,
        "semantic_overlay": semantic_overlay,
        "overlay_grid": overlay_grid,
        "mean_silhouette_iou_pct": mean_iou,
        "mean_aligned_silhouette_iou_pct": mean_aligned,
        "per_view_diff": per_view_metrics
    });
    Ok((encode_png(&sheet), meta))
}

pub fn compose_multiview_diff(
    palette: &Palette,
    items: &[(&str, &Path, &[u8])],
    overlay_grid: bool,
    edge_overlay: bool,
) -> Result<(Vec<u8>, Value), String> {
    let wrapped: Vec<MultiViewDiffItem<'_>> = items
        .iter()
        .map(|&(v, p, b)| MultiViewDiffItem {
            view: v,
            ref_path: p,
            render_png: b,
            cam: None,
            matched_pose: None,
        })
        .collect();
    compose_multiview_diff_ex(None, palette, &wrapped, overlay_grid, edge_overlay, false)
}

// ============================================================================
// Pure-Rust Multi-View Silhouette Visual Hull Voxel Envelope (`visual_hull`)
// ============================================================================

struct HullViewMask {
    view: String,
    mask: Vec<bool>,
    w: usize,
    h: usize,
    aspect_wh: f32,
}

fn load_cropped_silhouette_mask(path: &str, view: &str) -> Result<HullViewMask, String> {
    let raw = std::fs::read(path)
        .map_err(|e| format!("Failed to read view '{}' ({}): {}", view, path, e))?;
    let src = crate::io_guard::decode_image_standard(&raw)
        .map_err(|e| format!("Failed to decode view '{}' ({}): {}", view, path, e))?
        .to_rgba8();
    let gw = 96u32;
    let gh = 72u32;
    let mask0 = extract_foreground_mask(&src, gw, gh);
    let w = gw as usize;
    let h = gh as usize;

    let (mut min_x, mut max_x, mut min_y, mut max_y) = (w, 0usize, h, 0usize);
    for y in 0..h {
        for x in 0..w {
            if mask0[y * w + x] {
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }
    }
    if max_x <= min_x || max_y <= min_y {
        min_x = 0;
        max_x = w - 1;
        min_y = 0;
        max_y = h - 1;
    }
    let cw = (max_x - min_x + 1).max(1);
    let ch = (max_y - min_y + 1).max(1);
    let mut cropped = vec![false; cw * ch];
    for y in 0..ch {
        for x in 0..cw {
            cropped[y * cw + x] = mask0[(min_y + y) * w + (min_x + x)];
        }
    }
    let img_aspect = src.width().max(1) as f32 / src.height().max(1) as f32;
    let norm_w = (cw as f32 / w as f32) * img_aspect;
    let norm_h = (ch as f32 / h as f32).max(0.05);
    Ok(HullViewMask {
        view: view.to_ascii_lowercase(),
        mask: cropped,
        w: cw,
        h: ch,
        aspect_wh: (norm_w / norm_h).clamp(0.4, 3.0),
    })
}

impl HullViewMask {
    #[inline]
    fn sample(&self, u: f32, v: f32) -> bool {
        if u < 0.0 || u > 1.0 || v < 0.0 || v > 1.0 {
            return false;
        }
        let ix = ((u * (self.w - 1) as f32).round() as usize).min(self.w - 1);
        let iy = ((v * (self.h - 1) as f32).round() as usize).min(self.h - 1);
        self.mask[iy * self.w + ix]
    }
}

/// Validate that all views supplied to `visual_hull` carry calibrated canonical orthographic poses
/// (`front`, `back`, `left`, `right`, `side`, `top`, `plan`) spanning >= 2 orthogonal axes.
/// Rejects omitted/unknown poses, 3/4 oblique views, casual phone/perspective photos, or single-axis pairs.
pub fn validate_visual_hull_poses(
    views: &[MultiViewInput],
    top_pose: Option<&str>,
    explicit_top_projection: Option<&str>,
    per_view_flags: &[(Option<String>, Option<String>)],
) -> Result<(), String> {
    let is_bad_pose = |p: &str| {
        matches!(
            p.trim().to_ascii_lowercase().as_str(),
            "unknown"
                | "auto"
                | "3/4"
                | "three_quarter"
                | "oblique"
                | "perspective"
                | "persp"
                | "pinhole"
                | "phone"
                | "casual"
                | "photo"
                | "handheld"
                | "uncalibrated"
        )
    };
    if let Some(tp) = top_pose
        && !tp.trim().is_empty()
        && is_bad_pose(tp)
    {
        return Err(format!(
            "camera pose '{}' is unknown or perspective/oblique — visual_hull requires calibrated orthographic views (front / side [left|right] / back / top; 需要正/侧/背/顶正交视图)",
            tp.trim()
        ));
    }
    if let Some(proj) = explicit_top_projection
        && !proj.trim().is_empty()
        && !proj.eq_ignore_ascii_case("ortho")
        && !proj.eq_ignore_ascii_case("orthographic")
    {
        return Err(format!(
            "projection '{}' is non-orthographic — visual_hull requires calibrated orthographic views (front / side [left|right] / back / top; 需要正/侧/背/顶正交视图)",
            proj.trim()
        ));
    }
    if views.len() < 2 {
        return Err(
            "fewer than 2 orthographic views supplied — visual_hull requires at least 2 orthogonal views (e.g. front + left/right, or front + side + top; 需要正/侧/背/顶正交视图)"
                .to_string(),
        );
    }

    let mut has_fb = false;
    let mut has_lr = false;
    let mut has_tb = false;
    for (idx, v) in views.iter().enumerate() {
        let vn = v.view.trim().to_ascii_lowercase();
        if let Some((pv_pose, pv_proj)) = per_view_flags.get(idx) {
            if let Some(pp) = pv_pose.as_deref()
                && !pp.trim().is_empty()
                && is_bad_pose(pp)
            {
                return Err(format!(
                    "view #{} ('{}') declares non-orthographic/unknown pose '{}' — visual_hull requires front / side (left|right) / back / top orthographic views (需要正/侧/背/顶正交视图)",
                    idx + 1,
                    v.label,
                    pp.trim()
                ));
            }
            if let Some(pr) = pv_proj.as_deref()
                && !pr.trim().is_empty()
                && !pr.eq_ignore_ascii_case("ortho")
                && !pr.eq_ignore_ascii_case("orthographic")
            {
                return Err(format!(
                    "view #{} ('{}') uses non-orthographic projection '{}' — visual_hull requires front / side (left|right) / back / top orthographic views (需要正/侧/背/顶正交视图)",
                    idx + 1,
                    v.label,
                    pr.trim()
                ));
            }
        }
        match vn.as_str() {
            "front" | "back" => has_fb = true,
            "left" | "right" | "side" => has_lr = true,
            "top" | "plan" => has_tb = true,
            "" => {
                return Err(format!(
                    "view #{} ('{}') omitted explicit orthographic `view` pose — pose is unknown; visual_hull requires explicit front / side (left|right) / back / top views (需要正/侧/背/顶正交视图)",
                    idx + 1,
                    v.label
                ));
            }
            other => {
                return Err(format!(
                    "view #{} ('{}') has non-orthographic/unknown view '{}' (3/4 oblique, perspective, or uncalibrated photo cannot carve a reliable 3D visual hull) — requires front / side (left|right) / back / top views (需要正/侧/背/顶正交视图)",
                    idx + 1,
                    v.label,
                    other
                ));
            }
        }
    }

    let axis_count = usize::from(has_fb) + usize::from(has_lr) + usize::from(has_tb);
    if axis_count < 2 {
        return Err(
            "supplied views only cover 1 orthogonal axis (e.g. front+back with no side or top) — visual_hull requires >= 2 orthogonal axes from front/back + left/right/side + top (需要正/侧/背/顶正交视图)"
                .to_string(),
        );
    }
    Ok(())
}

/// Structure-only fallback analysis when `visual_hull` refuses unknown/oblique/3/4 camera poses.
/// Extracts per-view geometry, architectural structure (bays/datum/pitch/symmetry), depth layers,
/// lighting profile, and albedo-debiased palette without carving an erroneous 3D hull.
pub fn analyze_views_structure_only(
    palette: &Palette,
    views: &[MultiViewInput],
) -> Result<Value, String> {
    let swatches = VanillaSwatchIndex::from_palette(palette);
    let mut per_views: Vec<Value> = Vec::with_capacity(views.len());
    for (idx, v) in views.iter().take(6).enumerate() {
        let raw = std::fs::read(&v.path)
            .map_err(|e| format!("Failed to read view '{}' ({}): {}", v.label, v.path, e))?;
        let src = crate::io_guard::decode_image_standard(&raw)
            .map_err(|e| format!("Failed to decode view '{}' ({}): {}", v.label, v.path, e))?
            .to_rgba8();
        let fg_mask = extract_foreground_mask(&src, 96, 72);
        let lp = crate::vision::arch::estimate_lighting_and_wb(&src, &fg_mask);
        let albedo = crate::vision::arch::apply_chromatic_adaptation(&src, lp.wb_gains);
        let geom = analyze_silhouette_geometry(&src);
        let structure = crate::vision::arch::analyze_architectural_structure(&src, &geom);
        let depth = crate::vision::arch::estimate_25d_depth_layers(&src, &geom);
        let albedo_bands = json!({
            "top_roof_band": crate::vision::arch::extract_albedo_paired_band_palette(&albedo, [0.10, 0.02, 0.90, 0.36], 3, &swatches),
            "mid_facade_band": crate::vision::arch::extract_albedo_paired_band_palette(&albedo, [0.12, 0.32, 0.88, 0.72], 3, &swatches),
            "base_ground_band": crate::vision::arch::extract_albedo_paired_band_palette(&albedo, [0.05, 0.68, 0.95, 0.98], 2, &swatches),
        });
        per_views.push(json!({
            "index": idx + 1,
            "view": if v.view.trim().is_empty() { "unknown" } else { v.view.as_str() },
            "label": v.label,
            "source_resolution": [src.width(), src.height()],
            "geometry": silhouette_summary_json(&geom),
            "structure": structure,
            "depth_layers": depth,
            "lighting": crate::vision::arch::lighting_profile_json(&lp),
            "albedo_debiased_palette": albedo_bands,
        }));
    }
    Ok(json!({
        "mode": "structure_only",
        "view_count": per_views.len(),
        "views": per_views,
    }))
}

/// Pure-Rust Multi-View Silhouette Back-Projection Visual Hull:
/// Intersects 2..=6 calibrated orthographic silhouette views (`front`, `back`, `left`, `right`, `side`, `top`, `plan`)
/// spanning >= 2 orthogonal axes into an exact `W x H x D` 3D voxel proportion cage + ASCII elevations & plans + 2x2 PNG sheet.
pub fn compute_visual_hull(
    views: &[MultiViewInput],
    target_width: i32,
) -> Result<VisualHullOutput, String> {
    validate_visual_hull_poses(views, None, None, &[])?;
    let mut masks: Vec<HullViewMask> = Vec::with_capacity(views.len());
    for v in views.iter().take(6) {
        masks.push(load_cropped_silhouette_mask(&v.path, &v.view)?);
    }

    let dim_w = target_width.clamp(10, 64) as usize;
    let front_aspect = masks
        .iter()
        .find(|m| m.view == "front" || m.view == "back")
        .or_else(|| masks.first())
        .map(|m| m.aspect_wh)
        .unwrap_or(1.2);
    let dim_h = ((dim_w as f32 / front_aspect).round() as usize).clamp(8, 56);
    let side_aspect = masks
        .iter()
        .find(|m| m.view == "left" || m.view == "right" || m.view == "side")
        .map(|m| m.aspect_wh)
        .unwrap_or(front_aspect * 0.85);
    let dim_d = ((dim_h as f32 * side_aspect).round() as usize).clamp(8, 64);

    let mut grid = vec![false; dim_w * dim_h * dim_d];
    let mut filled: Vec<[i32; 3]> = Vec::new();
    let mut peak_y = 0usize;
    let mut peak_pos = [dim_w as i32 / 2, 0, dim_d as i32 / 2];

    for y in 0..dim_h {
        // v = 0 at TOP of silhouette, 1 at BOTTOM!
        let vy = 1.0 - (y as f32 + 0.5) / dim_h as f32;
        for z in 0..dim_d {
            let nz = (z as f32 + 0.5) / dim_d as f32;
            for x in 0..dim_w {
                let nx = (x as f32 + 0.5) / dim_w as f32;
                let mut inside = true;
                for m in &masks {
                    let hit = match m.view.as_str() {
                        "front" => m.sample(nx, vy),
                        "back" => m.sample(1.0 - nx, vy),
                        "right" | "side" => m.sample(1.0 - nz, vy),
                        "left" => m.sample(nz, vy),
                        "top" | "plan" => m.sample(nx, nz),
                        "front_right" | "3/4" | "front_34" => {
                            let u = 0.5 + ((nx - 0.5) * 0.707 + (0.5 - nz) * 0.707);
                            m.sample(u, vy)
                        }
                        "front_left" => {
                            let u = 0.5 + ((nx - 0.5) * 0.707 + (nz - 0.5) * 0.707);
                            m.sample(u, vy)
                        }
                        "back_right" => {
                            let u = 0.5 + ((0.5 - nx) * 0.707 + (0.5 - nz) * 0.707);
                            m.sample(u, vy)
                        }
                        "back_left" => {
                            let u = 0.5 + ((0.5 - nx) * 0.707 + (nz - 0.5) * 0.707);
                            m.sample(u, vy)
                        }
                        _ => m.sample(nx, vy),
                    };
                    if !hit {
                        inside = false;
                        break;
                    }
                }
                if inside {
                    grid[(y * dim_d + z) * dim_w + x] = true;
                    filled.push([x as i32, y as i32, z as i32]);
                    if y >= peak_y {
                        peak_y = y;
                        peak_pos = [x as i32, y as i32, z as i32];
                    }
                }
            }
        }
    }

    // Build compact ASCII Front Elevation (XY), Right Side Elevation (ZY), and 3 XZ Floorplans!
    let mut front_xy: Vec<String> = Vec::with_capacity(dim_h);
    for y in (0..dim_h).rev() {
        let mut s = String::with_capacity(dim_w);
        for x in 0..dim_w {
            let occ = (0..dim_d).any(|z| grid[(y * dim_d + z) * dim_w + x]);
            s.push(if occ { '#' } else { '.' });
        }
        front_xy.push(s);
    }
    let mut side_zy: Vec<String> = Vec::with_capacity(dim_h);
    for y in (0..dim_h).rev() {
        let mut s = String::with_capacity(dim_d);
        for z in 0..dim_d {
            let occ = (0..dim_w).any(|x| grid[(y * dim_d + z) * dim_w + x]);
            s.push(if occ { '#' } else { '.' });
        }
        side_zy.push(s);
    }
    let make_xz_slice = |y_lvl: usize| -> Vec<String> {
        let y_cl = y_lvl.min(dim_h - 1);
        let mut rows = Vec::with_capacity(dim_d);
        for z in 0..dim_d {
            let mut s = String::with_capacity(dim_w);
            for x in 0..dim_w {
                s.push(if grid[(y_cl * dim_d + z) * dim_w + x] {
                    '#'
                } else {
                    '.'
                });
            }
            rows.push(s);
        }
        rows
    };
    let y_lo = (dim_h * 15 / 100).min(dim_h - 1);
    let y_mid = (dim_h * 50 / 100).min(dim_h - 1);
    let y_hi = (dim_h * 80 / 100).min(dim_h - 1);

    // Render crisp 2x2 Visual Hull Blueprint Preview PNG!
    let pw = 360u32;
    let ph = 270u32;
    let mut canvas: RgbaImage =
        ImageBuffer::from_pixel(pw * 2 + 4, ph * 2 + 4, Rgba([14, 20, 32, 255]));
    let draw_ascii_panel =
        |img: &mut RgbaImage, ox: u32, oy: u32, rows: &[String], col: [u8; 3], tag: &str| {
            let rh = rows.len().max(1);
            let rw = rows.first().map(|r| r.len()).unwrap_or(1).max(1);
            let cell = ((pw - 32) / rw as u32).min((ph - 44) / rh as u32).max(2);
            let sx0 = ox + (pw - cell * rw as u32) / 2;
            let sy0 = oy + 26 + (ph - 32 - cell * rh as u32) / 2;
            for (ry, r) in rows.iter().enumerate() {
                for (rx, ch) in r.chars().enumerate() {
                    if ch == '#' {
                        draw_rect_fill(
                            img,
                            (sx0 + rx as u32 * cell) as i32,
                            (sy0 + ry as u32 * cell) as i32,
                            (cell.saturating_sub(1)).max(1) as i32,
                            (cell.saturating_sub(1)).max(1) as i32,
                            col,
                            0.92,
                        );
                    }
                }
            }
            draw_text_badge(
                img,
                [ox as i32 + 8, oy as i32 + 6],
                tag,
                1,
                [254, 240, 138],
                [10, 16, 28],
                0.85,
            );
        };

    let plan_lo = make_xz_slice(y_lo);
    let plan_mid = make_xz_slice(y_mid);
    let plan_hi = make_xz_slice(y_hi);
    draw_ascii_panel(
        &mut canvas,
        0,
        0,
        &front_xy,
        [56, 224, 248],
        &format!("1 FRONT HULL XY ({}x{})", dim_w, dim_h),
    );
    draw_ascii_panel(
        &mut canvas,
        pw + 4,
        0,
        &side_zy,
        [129, 199, 132],
        &format!("2 SIDE HULL ZY ({}x{})", dim_d, dim_h),
    );
    draw_ascii_panel(
        &mut canvas,
        0,
        ph + 4,
        &plan_lo,
        [250, 204, 21],
        &format!("3 BASE PLAN Y={} ({}x{})", y_lo, dim_w, dim_d),
    );
    draw_ascii_panel(
        &mut canvas,
        pw + 4,
        ph + 4,
        &plan_hi,
        [244, 114, 182],
        &format!("4 UPPER PLAN Y={}", y_hi),
    );

    let fill_pct =
        ((filled.len() as f32 / (dim_w * dim_h * dim_d).max(1) as f32) * 1000.0).round() / 10.0;
    let meta = json!({
        "preset": "visual_hull",
        "views_used": masks.iter().map(|m| m.view.clone()).collect::<Vec<_>>(),
        "derived_dims_whd": [dim_w, dim_h, dim_d],
        "filled_voxels": filled.len(),
        "fill_ratio_pct": fill_pct,
        "peak_voxel_xyz": peak_pos,
        "ascii_front_elevation_xy": front_xy,
        "ascii_side_elevation_zy": side_zy,
        "ascii_plan_base_xz": plan_lo,
        "ascii_plan_mid_xz": plan_mid,
        "ascii_plan_upper_xz": plan_hi,
        "tip": "Use derived_dims_whd and ascii_front_elevation_xy / ascii_side_elevation_zy directly as proportion guides with ouranix_set_blocks(plane='xy'|'zy')!"
    });
    Ok((encode_png(&canvas), meta, filled))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raycast::{render_camera_png, render_closeups_png, render_ortho_elevations_png};
    use crate::world::World;

    #[test]
    fn test_vision_analyzer_closeups_diff_and_hud() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        let _ = crate::gpu::init_gpu(&assets, true);

        // 1. Create a synthetic architectural cottage silhouette image (sky blue backdrop + red pitched roof + cream wall + dark base)
        let mut ref_img: RgbaImage = ImageBuffer::from_pixel(360, 270, Rgba([135, 192, 235, 255]));
        for y in 45..115 {
            let half = ((y - 45) * 110 / 70).max(4);
            for x in (180 - half)..=(180 + half) {
                ref_img.put_pixel(x, y, Rgba([154, 66, 52, 255])); // pitched terracotta roof
            }
        }
        for y in 115..205 {
            for x in 80..280 {
                ref_img.put_pixel(x, y, Rgba([228, 224, 210, 255])); // cream plaster wall
            }
        }
        for y in 205..245 {
            for x in 75..285 {
                ref_img.put_pixel(x, y, Rgba([64, 68, 74, 255])); // dark stone base
            }
        }
        // 1b. Add a synthetic bright top-right watermark block to verify anti-watermark foreground segmentation (#1)!
        for y in 4..16 {
            for x in 310..354 {
                ref_img.put_pixel(x, y, Rgba([255, 255, 255, 255]));
            }
        }
        let tmp_ref = std::env::temp_dir().join("ouranix_test_vision_ref.png");
        ref_img.save(&tmp_ref).unwrap();

        // 2. Analyze single image in `all` mode (grid + crops_2x2 + sobel_edges + salient_crops + structure + albedo + depth!)
        let (imgs, meta) =
            analyze_reference_image(&w.palette, &tmp_ref, "all", None, None, 960, 640).unwrap();
        assert_eq!(
            imgs.len(),
            4,
            "Expected grid + crops_2x2 + sobel_edges + salient_crops"
        );
        assert_eq!(imgs[0].0, "grid");
        assert_eq!(imgs[1].0, "crops_2x2");
        assert_eq!(imgs[2].0, "sobel_edges");
        assert_eq!(imgs[3].0, "salient_crops");
        assert!(imgs.iter().all(|(_, b)| b.starts_with(b"\x89PNG")));
        assert_eq!(
            meta["vanilla_palette_by_cell"].as_object().unwrap().len(),
            9
        );
        assert!(
            meta["single_view_geometry"]["aspect_w_over_h"]
                .as_f64()
                .unwrap()
                > 0.5
        );
        // Watermark in top-right corner MUST be stripped so peak stays centered near 50% (not 1% or 95%)!
        let peak_x = meta["single_view_geometry"]["peak_x_pct"].as_f64().unwrap();
        assert!(
            (35.0..=65.0).contains(&peak_x),
            "Watermark contaminated peak_x_pct={}",
            peak_x
        );
        assert_eq!(
            meta["single_view_geometry"]["high_detail_tiles"]
                .as_array()
                .unwrap()
                .len(),
            3
        );
        assert!(
            meta["architectural_structure"]["symmetry_score_pct"]
                .as_f64()
                .unwrap()
                >= 75.0
        );
        assert!(
            meta["architectural_structure"]["roof_pitch_deg"]
                .as_f64()
                .unwrap()
                > 15.0
        );
        assert!(
            meta["lighting_profile"]["inferred_time_of_day"]
                .as_str()
                .is_some()
        );
        assert!(
            !meta["albedo_debiased_palette"]["mid_facade_band"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        assert!(meta["depth_layers"]["recommended_depth_relief_blocks"].is_object());
        assert_eq!(meta["salient_regions"].as_array().unwrap().len(), 4);

        // 3. Full-resolution Tile zoom (`tile="B2"`) and explicit `crop` zoom
        let (z_imgs, z_meta) =
            analyze_reference_image(&w.palette, &tmp_ref, "both", None, Some("B2"), 640, 480)
                .unwrap();
        assert_eq!(z_imgs.len(), 1);
        assert_eq!(z_meta["mode"], "zoom");
        assert_eq!(z_meta["zoom_label"], "B2");
        let (c_imgs, c_meta) = analyze_reference_image(
            &w.palette,
            &tmp_ref,
            "both",
            Some([0.1, 0.1, 0.5, 0.5]),
            None,
            640,
            480,
        )
        .unwrap();
        assert_eq!(c_imgs.len(), 1);
        assert_eq!(c_meta["mode"], "zoom");

        // 4. Multi-View Reference Intake + Auto-Curation + Colorized Visual Hull Back-Projection!
        let mv_views = vec![
            MultiViewInput {
                view: "front".into(),
                path: tmp_ref.to_string_lossy().into(),
                label: "Front".into(),
            },
            MultiViewInput {
                view: "right".into(),
                path: tmp_ref.to_string_lossy().into(),
                label: "Right".into(),
            },
        ];
        let (curated, cur_meta) =
            crate::vision::arch::curate_multiview_candidates(&mv_views, 4).unwrap();
        assert!(!curated.is_empty());
        assert_eq!(cur_meta["candidates_scanned"], 2);

        let (mv_png, mv_meta) =
            analyze_multiview_references(&w.palette, &mv_views, 960, 540).unwrap();
        assert!(mv_png.starts_with(b"\x89PNG"));
        assert_eq!(mv_meta["view_count"], 2);
        assert!(
            !mv_meta["fused_albedo_vanilla_palette"]["mid_facade_band"]
                .as_array()
                .unwrap()
                .is_empty()
        );

        let (hull_png, hull_meta, hull_vox) = compute_visual_hull(&mv_views, 16).unwrap();
        assert!(hull_png.starts_with(b"\x89PNG"));
        assert!(
            !hull_vox.is_empty(),
            "Visual hull should carve a non-empty 3D envelope!"
        );
        let dims = [
            hull_meta["derived_dims_whd"][0].as_u64().unwrap() as usize,
            hull_meta["derived_dims_whd"][1].as_u64().unwrap() as usize,
            hull_meta["derived_dims_whd"][2].as_u64().unwrap() as usize,
        ];
        assert_eq!(dims[0], 16);
        assert!(
            !hull_meta["ascii_front_elevation_xy"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        let (col_vox, col_png, col_meta) =
            crate::vision::arch::colorize_visual_hull(&w.palette, &mv_views, &hull_vox, dims)
                .unwrap();
        assert!(col_png.starts_with(b"\x89PNG"));
        assert!(!col_vox.is_empty());
        assert_eq!(col_meta["colorized"], true);

        // 5. Build a mini cottage using VERTICAL `plane="xy"` ASCII elevation + verify ortho_elevations, closeups, auto_match_camera, semantic diff & 3D fix boxes!
        let xy_args = serde_json::json!({
            "origin": [0, 64, 0],
            "plane": "xy",
            "legend": { "S": "stone_bricks", "C": "calcite", "R": "brick_stairs[facing=north,half=bottom]" },
            "layers": [
                {"dz": 0, "rows": ["..RRR..", ".CCCCC.", ".C_C_C.", "SSSSSSS"]},
                {"dz": 1, "rows": ["..RRR..", ".C___C.", ".C___C.", "SSSSSSS"]},
                {"dz": 2, "rows": ["..RRR..", ".CCCCC.", ".C_C_C.", "SSSSSSS"]}
            ]
        });
        let dirty = crate::ops::op_set_blocks(&mut w, &xy_args);
        assert!(!dirty.is_empty());
        assert_eq!(w.palette.vis(w.get_id(0, 64, 0)).base_name, "stone_bricks");
        assert_eq!(w.palette.vis(w.get_id(2, 67, 0)).base_name, "brick_stairs");

        let (ortho_png, ortho_meta) = render_ortho_elevations_png(
            &w,
            [0, 64, 0, 6, 67, 2],
            &crate::raycast::OrthoElevationOpts {
                front_axis: "+z",
                width: 640,
                height: 480,
                time_of_day: "day",
                overlay_grid: true,
                overlay_axes: true,
            },
        );
        assert!(ortho_png.starts_with(b"\x89PNG"));
        assert_eq!(ortho_meta["preset"], "ortho_elevations");
        assert_eq!(ortho_meta["projection"], "ortho");

        let (close_png, close_meta) =
            render_closeups_png(&w, [0, 64, 0, 6, 67, 2], 640, 480, "day", true, true);
        assert!(close_png.starts_with(b"\x89PNG"));
        assert_eq!(close_meta["preset"], "closeups");

        let (matched_cam, matched_fov, match_rep) = crate::vision::arch::auto_match_camera_pose(
            &w,
            &tmp_ref,
            &crate::raycast::CameraView::new(
                [3.5, 66.0, 14.0],
                [3.5, 65.5, 1.0],
                54.0,
                [224, 140],
                128.0,
                "day",
                None,
            ),
        )
        .unwrap();
        assert!(match_rep["iou_after_pct"].as_f64().is_some());

        let raw_ren = render_camera_png(
            &w,
            &crate::raycast::CameraView::new(
                matched_cam,
                [3.5, 65.5, 1.0],
                matched_fov,
                [320, 240],
                128.0,
                "day",
                None,
            ),
        );
        let (diff_png, diff_metrics) = compose_side_by_side_diff_with_metrics_ex(
            Some((&w, matched_cam, [3.5, 65.5, 1.0], matched_fov, 128.0, None)),
            &w.palette,
            &tmp_ref,
            &raw_ren,
            true,
            true,
            true,
        )
        .unwrap();
        assert!(diff_png.starts_with(b"\x89PNG"));
        assert!(
            diff_metrics["aligned_silhouette_iou_pct"]
                .as_f64()
                .is_some()
        );
        assert!(!diff_metrics["worst_cells"].as_array().unwrap().is_empty());

        let (mvd_png, mvd_meta) = compose_multiview_diff_ex(
            Some(&w),
            &w.palette,
            &[
                MultiViewDiffItem {
                    view: "front",
                    ref_path: tmp_ref.as_path(),
                    render_png: raw_ren.as_slice(),
                    cam: Some((matched_cam, [3.5, 65.5, 1.0], matched_fov, 128.0, None)),
                    matched_pose: Some(match_rep.clone()),
                },
                MultiViewDiffItem {
                    view: "right",
                    ref_path: tmp_ref.as_path(),
                    render_png: raw_ren.as_slice(),
                    cam: Some((matched_cam, [3.5, 65.5, 1.0], matched_fov, 128.0, None)),
                    matched_pose: None,
                },
            ],
            true,
            true,
            true,
        )
        .unwrap();
        assert!(mvd_png.starts_with(b"\x89PNG"));
        assert_eq!(mvd_meta["view_count"], 2);
        assert_eq!(mvd_meta["edge_overlay"], true);
        assert_eq!(mvd_meta["semantic_overlay"], true);
        assert!(
            mvd_meta["mean_aligned_silhouette_iou_pct"]
                .as_f64()
                .is_some()
        );

        let _ = std::fs::remove_file(&tmp_ref);
    }
}
