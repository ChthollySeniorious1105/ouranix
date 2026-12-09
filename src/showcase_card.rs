// Copyright (c) 2026 Ouranix Contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! One-click Showcase Card PNG & Dimensioned Cutaway Plan PNG generator.
//!
//! Renders via the existing GPU/CPU DDA camera pipeline (`crate::raycast`) and composites
//! crisp pure-Rust vector overlays + embedded 5x7 bitmap typography (zero external font files
//! or new crate dependencies).

use crate::gpu::{CameraView, RenderSettings};
use crate::raycast::{camera_for_named_view, render_camera_rgba_with_meta};
use crate::weak_mode::run_craft_audit;
use crate::world::World;
use image::{ImageBuffer, Rgba};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::io::Cursor;

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ShowcaseCardOpts {
    pub title: Option<String>,
    pub author: Option<String>,
    pub time_of_day: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub quality: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ShowcaseCardOutput {
    pub width: u32,
    pub height: u32,
    pub renderer: &'static str,
    pub non_air_blocks: usize,
    pub dimensions_whd: [i32; 3],
    pub parts_count: usize,
    pub verdict: String,
    pub blocking_count: usize,
    pub advisory_count: usize,
    pub defect_budget_summary: String,
    pub defect_budget_items: Vec<String>,
    #[serde(skip_serializing)]
    pub png_bytes: Vec<u8>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct CutawayPlanOpts {
    pub title: Option<String>,
    /// Horizontal Y cut plane (blocks with `y > clip_y` are hidden). Defaults to `min_y + 4`.
    pub clip_y: Option<i32>,
    /// `"top"` (default calibrated orthographic floor plan) or `"iso"` (3/4 angled cutaway)
    pub view: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CutawayPlanOutput {
    pub width: u32,
    pub height: u32,
    pub clip_y: i32,
    pub view: String,
    pub renderer: &'static str,
    pub dimensions_whd: [i32; 3],
    pub bounds: [i32; 6],
    #[serde(skip_serializing)]
    pub png_bytes: Vec<u8>,
}

fn sanitize_ascii_label(raw: &str, fallback: &str, max_len: usize) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        let up = ch.to_ascii_uppercase();
        if up.is_ascii_alphanumeric()
            || matches!(
                up,
                ' ' | '-'
                    | '_'
                    | '.'
                    | ':'
                    | '/'
                    | '='
                    | ','
                    | '['
                    | ']'
                    | '('
                    | ')'
                    | '|'
                    | '+'
                    | '#'
                    | '<'
                    | '>'
            )
        {
            out.push(up);
        } else if !out.ends_with(' ') && !out.is_empty() {
            out.push(' ');
        }
        if out.len() >= max_len {
            break;
        }
    }
    let trimmed = out.trim().to_string();
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed
    }
}

fn format_commas(n: usize) -> String {
    let s = n.to_string();
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

/// Compact 5x7 ASCII bitmap font (each row uses the lower 5 bits, MSB = left pixel).
fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'B' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
        ],
        'C' => [
            0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
        ],
        'D' => [
            0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100,
        ],
        'E' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
        ],
        'F' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'G' => [
            0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110,
        ],
        'H' => [
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'I' => [
            0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        'J' => [
            0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100,
        ],
        'K' => [
            0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
        ],
        'L' => [
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
        ],
        'M' => [
            0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001,
        ],
        'N' => [
            0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
        ],
        'O' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'P' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'Q' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101,
        ],
        'R' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
        'S' => [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        'T' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'U' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'V' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
        ],
        'W' => [
            0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001,
        ],
        'X' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
        ],
        'Y' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'Z' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
        ],
        '0' => [
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        '1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        '2' => [
            0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111,
        ],
        '3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        '4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        '5' => [
            0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
        ],
        '6' => [
            0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        '7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        '8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        '9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110,
        ],
        '-' => [
            0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000,
        ],
        '_' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111,
        ],
        '.' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100,
        ],
        ',' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00110, 0b00100, 0b01000,
        ],
        ':' => [
            0b00000, 0b01100, 0b01100, 0b00000, 0b01100, 0b01100, 0b00000,
        ],
        '/' => [
            0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000,
        ],
        '=' => [
            0b00000, 0b00000, 0b11111, 0b00000, 0b11111, 0b00000, 0b00000,
        ],
        '|' => [
            0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        '[' => [
            0b01110, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b01110,
        ],
        ']' => [
            0b01110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00010, 0b01110,
        ],
        '(' => [
            0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010,
        ],
        ')' => [
            0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000,
        ],
        '+' => [
            0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000,
        ],
        '<' => [
            0b00010, 0b00100, 0b01000, 0b10000, 0b01000, 0b00100, 0b00010,
        ],
        '>' => [
            0b01000, 0b00100, 0b00010, 0b00001, 0b00010, 0b00100, 0b01000,
        ],
        '#' => [
            0b01010, 0b11111, 0b01010, 0b01010, 0b11111, 0b01010, 0b00000,
        ],
        _ => [0; 7],
    }
}

fn blend_px(img: &mut ImageBuffer<Rgba<u8>, Vec<u8>>, x: i32, y: i32, c: [u8; 4]) {
    if x < 0 || y < 0 {
        return;
    }
    let (ux, uy) = (x as u32, y as u32);
    if ux >= img.width() || uy >= img.height() {
        return;
    }
    let a = c[3] as f32 / 255.0;
    if a <= 0.0 {
        return;
    }
    let dst = img.get_pixel_mut(ux, uy);
    if a >= 0.999 {
        *dst = Rgba([c[0], c[1], c[2], 255]);
    } else {
        let inv = 1.0 - a;
        dst[0] = (c[0] as f32 * a + dst[0] as f32 * inv).round() as u8;
        dst[1] = (c[1] as f32 * a + dst[1] as f32 * inv).round() as u8;
        dst[2] = (c[2] as f32 * a + dst[2] as f32 * inv).round() as u8;
        dst[3] = 255;
    }
}

fn fill_rect(img: &mut ImageBuffer<Rgba<u8>, Vec<u8>>, x: i32, y: i32, w: i32, h: i32, c: [u8; 4]) {
    let x0 = x.max(0);
    let y0 = y.max(0);
    let x1 = (x + w).min(img.width() as i32);
    let y1 = (y + h).min(img.height() as i32);
    for yy in y0..y1 {
        for xx in x0..x1 {
            blend_px(img, xx, yy, c);
        }
    }
}

fn draw_rect_border(
    img: &mut ImageBuffer<Rgba<u8>, Vec<u8>>,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    thick: i32,
    c: [u8; 4],
) {
    fill_rect(img, x, y, w, thick, c);
    fill_rect(img, x, y + h - thick, w, thick, c);
    fill_rect(img, x, y, thick, h, c);
    fill_rect(img, x + w - thick, y, thick, h, c);
}

fn draw_text(
    img: &mut ImageBuffer<Rgba<u8>, Vec<u8>>,
    x: i32,
    y: i32,
    text: &str,
    scale: i32,
    color: [u8; 4],
) {
    let sc = scale.max(1);
    let mut cx = x;
    for ch in text.chars() {
        let rows = glyph_5x7(ch);
        for (ry, &bits) in rows.iter().enumerate() {
            for rx in 0..5 {
                if (bits & (1 << (4 - rx))) != 0 {
                    fill_rect(img, cx + rx * sc, y + ry as i32 * sc, sc, sc, color);
                }
            }
        }
        cx += 6 * sc;
    }
}

fn text_width_px(text: &str, scale: i32) -> i32 {
    let n = text.chars().count() as i32;
    if n == 0 {
        0
    } else {
        (n * 6 - 1) * scale.max(1)
    }
}

fn encode_png(img: &ImageBuffer<Rgba<u8>, Vec<u8>>) -> Result<Vec<u8>, String> {
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| format!("PNG encode failed: {}", e))?;
    Ok(out.into_inner())
}

/// Render a shareable architectural Showcase Card PNG with rendered 3/4 exterior + crisp
/// dark telemetry footer (dimensions, blocks, parts, MC version, and structural defect budget).
pub fn render_showcase_card_png(
    world: &mut World,
    opts: &ShowcaseCardOpts,
) -> Result<ShowcaseCardOutput, String> {
    let bounds = world
        .occupied_bounds()
        .ok_or_else(|| "World is empty (0 non-air blocks); build something first.".to_string())?;
    let w = opts.width.unwrap_or(1280).clamp(480, 2560);
    let h = opts.height.unwrap_or(760).clamp(320, 1600);
    let info = world.info();
    let dims = [
        (bounds[3] - bounds[0] + 1).max(1),
        (bounds[4] - bounds[1] + 1).max(1),
        (bounds[5] - bounds[2] + 1).max(1),
    ];
    let parts_count = world.parts.len();

    let audit = run_craft_audit(world, &json!({})).unwrap_or_else(|_| {
        json!({
            "verdict": "UNAUDITED",
            "defect_budget": {
                "blocking_count": 0,
                "advisory_count": 0,
                "summary": "结构：未审计",
                "summary_ascii": "STRUCT: UNAUDITED",
                "items": []
            }
        })
    });
    let verdict = audit["verdict"].as_str().unwrap_or("OK").to_string();
    let budget = &audit["defect_budget"];
    let blocking_count = budget["blocking_count"]
        .as_u64()
        .map(|n| n as usize)
        .unwrap_or_else(|| {
            audit["blocking_defects"]
                .as_array()
                .map(|a| a.len())
                .unwrap_or(0)
        });
    let advisory_count = budget["advisory_count"]
        .as_u64()
        .map(|n| n as usize)
        .unwrap_or_else(|| audit["advisories"].as_array().map(|a| a.len()).unwrap_or(0));
    let defect_budget_summary = budget["summary"]
        .as_str()
        .map(|s| s.to_string())
        .unwrap_or_else(|| {
            format!(
                "结构：{} 项阻断 / {} 项建议",
                blocking_count, advisory_count
            )
        });
    let budget_pill_ascii = budget["summary_ascii"]
        .as_str()
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("STRUCT: {} BLOCK / {} ADV", blocking_count, advisory_count));
    let defect_budget_items: Vec<String> = budget["items"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|it| it["label"].as_str().map(|s| s.to_string()))
                .take(4)
                .collect()
        })
        .unwrap_or_default();
    let defect_budget_items_ascii: Vec<String> = budget["items"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|it| it["label_ascii"].as_str().map(|s| s.to_string()))
                .take(2)
                .collect()
        })
        .unwrap_or_default();

    let tod = opts.time_of_day.as_deref().unwrap_or("golden");
    let aspect = w as f32 / h as f32;
    let (cam, look_at, fov_deg, max_dist) =
        camera_for_named_view(bounds, "front_right", "+z", false, 40.0, aspect);
    let view = CameraView {
        cam,
        look_at,
        fov_deg,
        width: w,
        height: h,
        max_dist,
        time_of_day: tod,
        clip_y: None,
    };
    let settings = match opts
        .quality
        .as_deref()
        .unwrap_or("standard")
        .to_ascii_lowercase()
        .as_str()
    {
        "vanilla" => RenderSettings::vanilla(),
        "cinematic" => RenderSettings::cinematic(),
        _ => RenderSettings::standard(),
    };
    let rendered = render_camera_rgba_with_meta(world, &view, &settings, None);
    let mut img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_raw(w, h, rendered.bytes)
        .ok_or_else(|| "Rendered RGBA buffer size mismatch".to_string())?;

    // Outer subtle architectural frame
    draw_rect_border(&mut img, 0, 0, w as i32, h as i32, 3, [56, 189, 248, 120]);

    // Top-left brand pill
    let scale_sm = if w >= 960 { 2 } else { 1 };
    let scale_lg = if w >= 960 { 3 } else { 2 };
    let badge_txt = format!("OURANIX STUDIO  |  MC {}", world.mc_version.as_str());
    let badge_w = text_width_px(&badge_txt, scale_sm) + 28;
    let badge_h = 7 * scale_sm + 18;
    fill_rect(&mut img, 20, 18, badge_w, badge_h, [10, 14, 24, 210]);
    draw_rect_border(&mut img, 20, 18, badge_w, badge_h, 2, [56, 189, 248, 180]);
    draw_text(&mut img, 34, 27, &badge_txt, scale_sm, [186, 230, 253, 255]);

    // Bottom architectural telemetry bar
    let bar_h = if w >= 960 { 112 } else { 78 };
    let bar_y = h as i32 - bar_h;
    fill_rect(&mut img, 0, bar_y, w as i32, bar_h, [9, 13, 22, 232]);
    fill_rect(&mut img, 0, bar_y, w as i32, 3, [56, 189, 248, 220]);

    let title_raw = opts.title.as_deref().unwrap_or(&info.name);
    let title = sanitize_ascii_label(title_raw, "OURANIX BUILD", 28);
    draw_text(
        &mut img,
        24,
        bar_y + 18,
        &title,
        scale_lg,
        [248, 250, 252, 255],
    );

    let sub_author = opts
        .author
        .as_deref()
        .map(|a| sanitize_ascii_label(a, "CREATOR", 18))
        .map(|a| format!("BY {}  |  ", a))
        .unwrap_or_default();
    let sub_line = format!(
        "{}SIZE {}X{}X{}  |  BLOCKS {}  |  STATES {}  |  PARTS {}",
        sub_author,
        dims[0],
        dims[1],
        dims[2],
        format_commas(info.non_air_blocks),
        info.unique_states,
        parts_count
    );
    draw_text(
        &mut img,
        24,
        bar_y + 18 + 7 * scale_lg + 14,
        &sub_line,
        scale_sm,
        [148, 163, 184, 255],
    );

    // Right-side Structural Defect Budget Pill + up to 2 concise defect lines (zero numeric scores / letter grades)
    let (pill_bg, pill_bd, pill_fg) = if blocking_count == 0 && advisory_count == 0 {
        (
            [16, 185, 129, 64],
            [52, 211, 153, 220],
            [167, 243, 208, 255],
        )
    } else if blocking_count == 0 || verdict == "FIXABLE" {
        (
            [245, 158, 11, 64],
            [251, 191, 36, 220],
            [254, 240, 138, 255],
        )
    } else {
        (
            [239, 68, 68, 64],
            [248, 113, 113, 220],
            [254, 202, 202, 255],
        )
    };
    let pw = text_width_px(&budget_pill_ascii, scale_sm) + 28;
    let ph = 7 * scale_sm + 18;
    let px = (w as i32 - pw - 22).max(24);
    let has_sub_lines = w >= 960 && !defect_budget_items_ascii.is_empty();
    let py = if has_sub_lines {
        bar_y + 14
    } else {
        bar_y + (bar_h - ph) / 2
    };
    fill_rect(&mut img, px, py, pw, ph, pill_bg);
    draw_rect_border(&mut img, px, py, pw, ph, 2, pill_bd);
    draw_text(
        &mut img,
        px + 14,
        py + 9,
        &budget_pill_ascii,
        scale_sm,
        pill_fg,
    );
    if has_sub_lines {
        let mut ly = py + ph + 10;
        for line_raw in &defect_budget_items_ascii {
            let line = format!("- {}", sanitize_ascii_label(line_raw, "DEFECT", 34));
            let lw = text_width_px(&line, 1);
            let lx = (w as i32 - lw - 24).max(24);
            draw_text(&mut img, lx, ly, &line, 1, [203, 213, 225, 255]);
            ly += 13;
        }
    }

    let png_bytes = encode_png(&img)?;
    Ok(ShowcaseCardOutput {
        width: w,
        height: h,
        renderer: rendered.renderer,
        non_air_blocks: info.non_air_blocks,
        dimensions_whd: dims,
        parts_count,
        verdict,
        blocking_count,
        advisory_count,
        defect_budget_summary,
        defect_budget_items,
        png_bytes,
    })
}

/// Render a 1-click horizontal Y-cutaway floor-plan PNG with blueprint dimension lines,
/// world coordinates, and a calibrated metric block scale bar.
pub fn render_dimensioned_cutaway_png(
    world: &World,
    opts: &CutawayPlanOpts,
) -> Result<CutawayPlanOutput, String> {
    let bounds = world
        .occupied_bounds()
        .ok_or_else(|| "World is empty (0 non-air blocks); build something first.".to_string())?;
    let w = opts.width.unwrap_or(1120).clamp(480, 2400);
    let h = opts.height.unwrap_or(920).clamp(400, 2000);
    let dims = [
        (bounds[3] - bounds[0] + 1).max(1),
        (bounds[4] - bounds[1] + 1).max(1),
        (bounds[5] - bounds[2] + 1).max(1),
    ];
    let default_clip_y = (bounds[1] + 4).min(bounds[4]);
    let clip_y = opts.clip_y.unwrap_or(default_clip_y);
    let view_mode = match opts
        .view
        .as_deref()
        .unwrap_or("top")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "iso" | "3/4" | "front_right" => "iso",
        _ => "top",
    };

    let aspect = w as f32 / h as f32;
    let is_ortho = view_mode == "top";
    let (cam, look_at, fov_deg, max_dist) = if is_ortho {
        camera_for_named_view(bounds, "top", "+z", true, 40.0, aspect)
    } else {
        camera_for_named_view(bounds, "front_right", "+z", false, 42.0, aspect)
    };
    let view = CameraView {
        cam,
        look_at,
        fov_deg,
        width: w,
        height: h,
        max_dist,
        time_of_day: "noon",
        clip_y: Some(clip_y),
    };
    let rendered = render_camera_rgba_with_meta(world, &view, &RenderSettings::standard(), None);
    let mut img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_raw(w, h, rendered.bytes)
        .ok_or_else(|| "Rendered cutaway RGBA buffer size mismatch".to_string())?;

    let scale_sm = if w >= 900 { 2 } else { 1 };
    let header_h = if w >= 900 { 52 } else { 38 };
    let footer_h = if w >= 900 { 64 } else { 48 };

    // Top blueprint title bar
    fill_rect(&mut img, 0, 0, w as i32, header_h, [9, 13, 22, 232]);
    fill_rect(&mut img, 0, header_h - 2, w as i32, 2, [56, 189, 248, 220]);
    let info = world.info();
    let title = sanitize_ascii_label(
        opts.title.as_deref().unwrap_or(&info.name),
        "OURANIX CUTAWAY",
        22,
    );
    let hdr_txt = format!(
        "CUTAWAY {}  |  Y <= {}  |  {}X{}X{}  |  MC {}",
        title,
        clip_y,
        dims[0],
        dims[1],
        dims[2],
        world.mc_version.as_str()
    );
    draw_text(
        &mut img,
        18,
        (header_h - 7 * scale_sm) / 2,
        &hdr_txt,
        scale_sm,
        [224, 242, 254, 255],
    );

    // Blueprint Dimension Lines around viewport interior
    let dim_col = [251, 191, 36, 235];
    let dim_bg = [9, 13, 22, 210];
    let top_dim_y = header_h + 22;
    let margin_x = 58;
    let span_x_px = (w as i32 - margin_x * 2).max(120);
    // Horizontal W dimension bar with end ticks
    fill_rect(&mut img, margin_x, top_dim_y, span_x_px, 2, dim_col);
    fill_rect(&mut img, margin_x, top_dim_y - 8, 2, 18, dim_col);
    fill_rect(
        &mut img,
        margin_x + span_x_px - 2,
        top_dim_y - 8,
        2,
        18,
        dim_col,
    );
    let w_lbl = format!("W = {} BLOCKS (X {}..{})", dims[0], bounds[0], bounds[3]);
    let w_lbl_w = text_width_px(&w_lbl, scale_sm) + 18;
    let w_lbl_x = margin_x + (span_x_px - w_lbl_w) / 2;
    fill_rect(
        &mut img,
        w_lbl_x,
        top_dim_y - 11,
        w_lbl_w,
        7 * scale_sm + 10,
        dim_bg,
    );
    draw_rect_border(
        &mut img,
        w_lbl_x,
        top_dim_y - 11,
        w_lbl_w,
        7 * scale_sm + 10,
        1,
        dim_col,
    );
    draw_text(
        &mut img,
        w_lbl_x + 9,
        top_dim_y - 6,
        &w_lbl,
        scale_sm,
        [254, 240, 138, 255],
    );

    // Left vertical D dimension bar with end ticks
    let left_dim_x = 24;
    let dim_y0 = top_dim_y + 28;
    let dim_y1 = h as i32 - footer_h - 24;
    let span_y_px = (dim_y1 - dim_y0).max(80);
    fill_rect(&mut img, left_dim_x, dim_y0, 2, span_y_px, dim_col);
    fill_rect(&mut img, left_dim_x - 8, dim_y0, 18, 2, dim_col);
    fill_rect(&mut img, left_dim_x - 8, dim_y1 - 2, 18, 2, dim_col);
    let d_lbl = format!("D={}B", dims[2]);
    let d_lbl_w = text_width_px(&d_lbl, scale_sm) + 14;
    let d_lbl_y = dim_y0 + span_y_px / 2 - 10;
    fill_rect(
        &mut img,
        left_dim_x + 8,
        d_lbl_y,
        d_lbl_w,
        7 * scale_sm + 10,
        dim_bg,
    );
    draw_rect_border(
        &mut img,
        left_dim_x + 8,
        d_lbl_y,
        d_lbl_w,
        7 * scale_sm + 10,
        1,
        dim_col,
    );
    draw_text(
        &mut img,
        left_dim_x + 15,
        d_lbl_y + 5,
        &d_lbl,
        scale_sm,
        [254, 240, 138, 255],
    );

    // Bottom footer bar + calibrated scale bar (exact world units for ortho top view!)
    let fy = h as i32 - footer_h;
    fill_rect(&mut img, 0, fy, w as i32, footer_h, [9, 13, 22, 232]);
    fill_rect(&mut img, 0, fy, w as i32, 2, [56, 189, 248, 220]);

    let bounds_txt = format!(
        "BOUNDS [{},{},{}]..[{},{},{}]  |  BLOCKS {}",
        bounds[0],
        bounds[1],
        bounds[2],
        bounds[3],
        bounds[4],
        bounds[5],
        format_commas(info.non_air_blocks)
    );
    draw_text(
        &mut img,
        18,
        fy + (footer_h - 7 * scale_sm) / 2,
        &bounds_txt,
        scale_sm,
        [148, 163, 184, 255],
    );

    // Calibrated graphic scale bar on bottom-right
    let px_per_block = if is_ortho && fov_deg < 0.0 {
        let ortho_half_h = (-fov_deg).max(1.0);
        h as f32 / (2.0 * ortho_half_h)
    } else {
        (w as f32 * 0.12) / 10.0
    };
    let bar_blocks = if px_per_block * 10.0 <= 220.0 && px_per_block * 10.0 >= 40.0 {
        10
    } else if px_per_block * 5.0 >= 32.0 {
        5
    } else {
        20
    };
    let bar_px = ((px_per_block * bar_blocks as f32).round() as i32).clamp(48, 240);
    let sb_x = w as i32 - bar_px - 26;
    let sb_y = fy + footer_h - 18;
    let sb_lbl = format!(
        "{} BLOCKS{}",
        bar_blocks,
        if is_ortho { "" } else { " (APPROX)" }
    );
    draw_text(
        &mut img,
        sb_x,
        sb_y - 7 * scale_sm - 8,
        &sb_lbl,
        scale_sm,
        [186, 230, 253, 255],
    );
    // Alternating white/cyan architectural scale segments
    let segs = 4;
    for i in 0..segs {
        let sx0 = sb_x + (bar_px * i) / segs;
        let sx1 = sb_x + (bar_px * (i + 1)) / segs;
        let col = if i % 2 == 0 {
            [248, 250, 252, 255]
        } else {
            [56, 189, 248, 255]
        };
        fill_rect(&mut img, sx0, sb_y, (sx1 - sx0).max(1), 6, col);
    }
    draw_rect_border(
        &mut img,
        sb_x - 1,
        sb_y - 1,
        bar_px + 2,
        8,
        1,
        [148, 163, 184, 220],
    );

    let png_bytes = encode_png(&img)?;
    Ok(CutawayPlanOutput {
        width: w,
        height: h,
        clip_y,
        view: view_mode.to_string(),
        renderer: rendered.renderer,
        dimensions_whd: dims,
        bounds,
        png_bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn make_sample_world() -> World {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new_with_auto_mc_jar(&assets, false);
        let stone = w.palette.get_or_insert("stone_bricks");
        let oak = w.palette.get_or_insert("oak_planks");
        for x in -4..=4 {
            for z in -4..=4 {
                w.set_id(x, 64, z, stone);
                if x == -4 || x == 4 || z == -4 || z == 4 {
                    for y in 65..=69 {
                        w.set_id(x, y, z, oak);
                    }
                }
                w.set_id(x, 70, z, stone);
            }
        }
        w.set_id(0, 65, 4, 0);
        w.set_id(0, 66, 4, 0);
        w
    }

    #[test]
    fn test_render_showcase_card_and_dimensioned_cutaway_png() {
        let mut w = make_sample_world();
        let card = render_showcase_card_png(
            &mut w,
            &ShowcaseCardOpts {
                title: Some("Canal Station".to_string()),
                width: Some(640),
                height: Some(420),
                ..Default::default()
            },
        )
        .expect("showcase card PNG must render");
        assert_eq!(card.width, 640);
        assert_eq!(card.height, 420);
        assert_eq!(card.dimensions_whd, [9, 7, 9]);
        assert!(card.png_bytes.starts_with(&[0x89, b'P', b'N', b'G']));
        let decoded = image::load_from_memory(&card.png_bytes).unwrap();
        assert_eq!(decoded.width(), 640);
        assert_eq!(decoded.height(), 420);

        let cut = render_dimensioned_cutaway_png(
            &w,
            &CutawayPlanOpts {
                title: Some("Canal Station".to_string()),
                clip_y: Some(66),
                view: Some("top".to_string()),
                width: Some(640),
                height: Some(520),
            },
        )
        .expect("cutaway plan PNG must render");
        assert_eq!(cut.clip_y, 66);
        assert_eq!(cut.view, "top");
        assert!(cut.png_bytes.starts_with(&[0x89, b'P', b'N', b'G']));
        let decoded_cut = image::load_from_memory(&cut.png_bytes).unwrap();
        assert_eq!(decoded_cut.width(), 640);
        assert_eq!(decoded_cut.height(), 520);
    }
}
