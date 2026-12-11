use super::StudioKeyframe;

/// Uniform Catmull-Rom 3D cubic spline segment evaluation (tau = 0.5).
#[inline]
pub(super) fn catmull_rom_3(
    p0: [f32; 3],
    p1: [f32; 3],
    p2: [f32; 3],
    p3: [f32; 3],
    u: f32,
) -> [f32; 3] {
    let u2 = u * u;
    let u3 = u2 * u;
    let mut out = [0.0f32; 3];
    for k in 0..3 {
        out[k] = 0.5
            * ((2.0 * p1[k])
                + (-p0[k] + p2[k]) * u
                + (2.0 * p0[k] - 5.0 * p1[k] + 4.0 * p2[k] - p3[k]) * u2
                + (-p0[k] + 3.0 * p1[k] - 3.0 * p2[k] + p3[k]) * u3);
    }
    out
}

/// Precomputed arc-length-parameterized Catmull-Rom camera spline for silky-smooth fly-throughs!
pub(super) struct KeyframeSpline {
    kfs: Vec<StudioKeyframe>,
    default_fov: f32,
    lut_s: Vec<f32>, // normalized cumulative arc length 0..=1
    lut_u: Vec<f32>, // corresponding spline parameter 0..=(n-1)
}

impl KeyframeSpline {
    pub(super) fn build(kfs: &[StudioKeyframe], default_fov: f32) -> Result<Self, String> {
        if kfs.len() < 2 {
            return Err("关键帧运镜模式至少需要 2 个视角关键帧 (keyframes.len() >= 2)".to_string());
        }
        let n_seg = kfs.len() - 1;
        let samples_per_seg = 32usize;
        let total_pts = n_seg * samples_per_seg + 1;
        let mut lut_u = Vec::with_capacity(total_pts);
        let mut lut_s = Vec::with_capacity(total_pts);
        let mut sp = Self {
            kfs: kfs.to_vec(),
            default_fov,
            lut_s: Vec::new(),
            lut_u: Vec::new(),
        };
        let mut prev_pos = sp.eval_raw_u(0.0).0;
        let mut acc_len = 0.0f32;
        lut_u.push(0.0);
        lut_s.push(0.0);
        for i in 1..total_pts {
            let u = (i as f32) / (samples_per_seg as f32);
            let pos = sp.eval_raw_u(u).0;
            let dx = pos[0] - prev_pos[0];
            let dy = pos[1] - prev_pos[1];
            let dz = pos[2] - prev_pos[2];
            acc_len += (dx * dx + dy * dy + dz * dz).sqrt().max(1e-4);
            lut_u.push(u);
            lut_s.push(acc_len);
            prev_pos = pos;
        }
        let inv = 1.0 / acc_len.max(1e-4);
        for s in &mut lut_s {
            *s *= inv;
        }
        sp.lut_s = lut_s;
        sp.lut_u = lut_u;
        Ok(sp)
    }

    fn eval_raw_u(&self, u_global: f32) -> ([f32; 3], [f32; 3], f32) {
        let n = self.kfs.len();
        let max_u = (n - 1) as f32;
        let ug = u_global.clamp(0.0, max_u);
        let seg = (ug.floor() as usize).min(n - 2);
        let u = (ug - seg as f32).clamp(0.0, 1.0);

        let get_cam = |idx: isize| -> [f32; 3] {
            if idx < 0 {
                let a = self.kfs[0].cam;
                let b = self.kfs[1].cam;
                [2.0 * a[0] - b[0], 2.0 * a[1] - b[1], 2.0 * a[2] - b[2]]
            } else if idx as usize >= n {
                let a = self.kfs[n - 1].cam;
                let b = self.kfs[n - 2].cam;
                [2.0 * a[0] - b[0], 2.0 * a[1] - b[1], 2.0 * a[2] - b[2]]
            } else {
                self.kfs[idx as usize].cam
            }
        };
        let get_look = |idx: isize| -> [f32; 3] {
            if idx < 0 {
                let a = self.kfs[0].look_at;
                let b = self.kfs[1].look_at;
                [2.0 * a[0] - b[0], 2.0 * a[1] - b[1], 2.0 * a[2] - b[2]]
            } else if idx as usize >= n {
                let a = self.kfs[n - 1].look_at;
                let b = self.kfs[n - 2].look_at;
                [2.0 * a[0] - b[0], 2.0 * a[1] - b[1], 2.0 * a[2] - b[2]]
            } else {
                self.kfs[idx as usize].look_at
            }
        };

        let i = seg as isize;
        let cam = catmull_rom_3(
            get_cam(i - 1),
            get_cam(i),
            get_cam(i + 1),
            get_cam(i + 2),
            u,
        );
        let look = catmull_rom_3(
            get_look(i - 1),
            get_look(i),
            get_look(i + 1),
            get_look(i + 2),
            u,
        );
        let f0 = self.kfs[seg].fov_deg.unwrap_or(self.default_fov);
        let f1 = self.kfs[seg + 1].fov_deg.unwrap_or(self.default_fov);
        let smooth_u = u * u * (3.0 - 2.0 * u);
        let fov = (f0 + (f1 - f0) * smooth_u).clamp(15.0, 115.0);
        (cam, look, fov)
    }

    /// Evaluate camera at normalized timeline `t` in `0.0..=1.0` with uniform velocity + gentle cinema ease-in/out!
    pub(super) fn sample(&self, t: f32) -> ([f32; 3], [f32; 3], f32) {
        let tc = t.clamp(0.0, 1.0);
        // Gentle S-curve blend (65% linear cruise + 35% smoothstep ease)
        let s_target = 0.65 * tc + 0.35 * (tc * tc * (3.0 - 2.0 * tc));
        let idx = match self.lut_s.binary_search_by(|v| {
            v.partial_cmp(&s_target)
                .unwrap_or(std::cmp::Ordering::Equal)
        }) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        };
        let i0 = idx.min(self.lut_s.len() - 1);
        let i1 = (i0 + 1).min(self.lut_s.len() - 1);
        let u = if i0 == i1 {
            self.lut_u[i0]
        } else {
            let denom = (self.lut_s[i1] - self.lut_s[i0]).max(1e-6);
            let frac = ((s_target - self.lut_s[i0]) / denom).clamp(0.0, 1.0);
            self.lut_u[i0] + (self.lut_u[i1] - self.lut_u[i0]) * frac
        };
        self.eval_raw_u(u)
    }
}

/// Crisp 5x7 ASCII bitmap glyph table for Cinema Corner Watermark Pill (zero font file dependency!).
pub(super) fn glyph_5x7(ch: char) -> [u8; 7] {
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
        '.' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100,
        ],
        ',' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100, 0b01000,
        ],
        ':' => [
            0b00000, 0b01100, 0b01100, 0b00000, 0b01100, 0b01100, 0b00000,
        ],
        '-' => [
            0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000,
        ],
        '_' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111,
        ],
        '/' => [
            0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000,
        ],
        '|' => [
            0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        '+' => [
            0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000,
        ],
        '(' => [
            0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010,
        ],
        ')' => [
            0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000,
        ],
        '·' | '*' => [
            0b00000, 0b00000, 0b00100, 0b01110, 0b00100, 0b00000, 0b00000,
        ],
        '#' => [
            0b01010, 0b11111, 0b01010, 0b01010, 0b11111, 0b01010, 0b00000,
        ],
        '!' => [
            0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100,
        ],
        '%' => [
            0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011,
        ],
        _ => [0b00000; 7],
    }
}

/// Apply 2.35:1 cinema widescreen letterbox matte bars (returns top/bottom bar height in pixels).
pub fn apply_cinema_letterbox(rgba: &mut [u8], w: u32, h: u32) -> u32 {
    if w < 160 || h < 90 || rgba.len() < (w as usize) * (h as usize) * 4 {
        return 0;
    }
    let active_h = ((w as f32) / 2.35).round() as u32;
    if h <= active_h + 4 {
        return 0;
    }
    let bar_h = ((h - active_h) / 2).min(h / 4);
    if bar_h == 0 {
        return 0;
    }
    let row_bytes = (w as usize) * 4;
    for y in 0..bar_h {
        let top_row = (y as usize) * row_bytes;
        let bot_row = ((h - 1 - y) as usize) * row_bytes;
        let is_rim = y + 1 == bar_h;
        let px: [u8; 4] = if is_rim {
            [28, 34, 48, 255]
        } else {
            [4, 6, 10, 255]
        };
        for x in 0..(w as usize) {
            let ti = top_row + x * 4;
            let bi = bot_row + x * 4;
            rgba[ti..ti + 4].copy_from_slice(&px);
            rgba[bi..bi + 4].copy_from_slice(&px);
        }
    }
    bar_h
}

/// Render a sleek frosted dark-glass Cinema Corner Watermark / Telemetry Pill onto an RGBA8 frame.
pub fn stamp_cinema_watermark(rgba: &mut [u8], w: u32, h: u32, text: &str) {
    stamp_cinema_watermark_ex(rgba, w, h, text, 0);
}

pub(super) fn stamp_cinema_watermark_ex(
    rgba: &mut [u8],
    w: u32,
    h: u32,
    text: &str,
    bottom_pad: i32,
) {
    let clean: Vec<char> = text
        .chars()
        .map(|c| if c.is_ascii() || c == '·' { c } else { ' ' })
        .take(68)
        .collect();
    if clean.is_empty() || w < 200 || h < 120 {
        return;
    }
    let sc: i32 = if w >= 2400 {
        3
    } else if w >= 1100 {
        2
    } else {
        1
    };
    let char_adv = 6 * sc;
    let glyph_h = 7 * sc;
    let pad_x = 12 * sc;
    let pad_y = 7 * sc;
    let emblem_w = 10 * sc;
    let text_w = (clean.len() as i32) * char_adv - sc;
    let pill_w = (pad_x * 2 + emblem_w + text_w).min(w as i32 - 20);
    let pill_h = glyph_h + pad_y * 2;
    let margin = if w >= 2400 {
        40
    } else if w >= 1100 {
        24
    } else {
        14
    };
    let x0 = (w as i32 - pill_w - margin).max(4);
    let y0 = (h as i32 - pill_h - margin - bottom_pad.max(0)).max(4);
    let x1 = (x0 + pill_w).min(w as i32 - 1);
    let y1 = (y0 + pill_h).min(h as i32 - 1);
    let radius = (pill_h / 2).min(10 * sc);

    let blend_px = |buf: &mut [u8], px: i32, py: i32, cr: u8, cg: u8, cb: u8, a: f32| {
        if px < 0 || py < 0 || px >= w as i32 || py >= h as i32 {
            return;
        }
        let idx = ((py as usize) * (w as usize) + (px as usize)) * 4;
        let inv = 1.0 - a;
        buf[idx] = (buf[idx] as f32 * inv + cr as f32 * a).clamp(0.0, 255.0) as u8;
        buf[idx + 1] = (buf[idx + 1] as f32 * inv + cg as f32 * a).clamp(0.0, 255.0) as u8;
        buf[idx + 2] = (buf[idx + 2] as f32 * inv + cb as f32 * a).clamp(0.0, 255.0) as u8;
    };

    // Draw rounded dark-glass pill with subtle indigo-gold hairline border
    for py in y0..=y1 {
        for px in x0..=x1 {
            let lx = (px - x0).min(x1 - px);
            let ly = (py - y0).min(y1 - py);
            let dist_corner = if lx < radius && ly < radius {
                let dx = (radius - lx) as f32;
                let dy = (radius - ly) as f32;
                (dx * dx + dy * dy).sqrt() - radius as f32
            } else {
                -((lx.min(ly)) as f32)
            };
            if dist_corner > 0.6 {
                continue;
            }
            if dist_corner > -1.2 {
                // Translucent metallic accent rim
                blend_px(rgba, px, py, 165, 185, 255, 0.42);
            } else {
                blend_px(rgba, px, py, 10, 14, 24, 0.72);
            }
        }
    }

    // Draw glowing Ouranix Pro diamond emblem on left of pill
    let ex = x0 + pad_x + 3 * sc;
    let ey = y0 + pill_h / 2;
    let er = 3 * sc;
    for dy in -er..=er {
        for dx in -er..=er {
            let manh = dx.abs() + dy.abs();
            if manh <= er {
                let is_core = manh <= (er / 2).max(1);
                if is_core {
                    blend_px(rgba, ex + dx, ey + dy, 255, 224, 130, 0.98);
                } else {
                    blend_px(rgba, ex + dx, ey + dy, 125, 145, 255, 0.92);
                }
            }
        }
    }

    // Draw crisp scaled bitmap typography (highlight "OURANIX PRO" prefix in warm gold, rest in crisp snow white)
    let mut cx = x0 + pad_x + emblem_w;
    let cy = y0 + pad_y;
    for (ci, &ch) in clean.iter().enumerate() {
        if cx + 5 * sc >= x1 - 4 {
            break;
        }
        let rows = glyph_5x7(ch);
        let is_brand = ci < 11;
        let (tr, tg, tb) = if ch == '|' {
            (130, 148, 196)
        } else if is_brand {
            (255, 214, 128)
        } else {
            (238, 242, 252)
        };
        for (ry, &bits) in rows.iter().enumerate() {
            for rx in 0..5 {
                if (bits >> (4 - rx)) & 1 != 0 {
                    for sy in 0..sc {
                        for sx in 0..sc {
                            blend_px(
                                rgba,
                                cx + rx * sc + sx,
                                cy + (ry as i32) * sc + sy,
                                tr,
                                tg,
                                tb,
                                0.95,
                            );
                        }
                    }
                }
            }
        }
        cx += char_adv;
    }
}
