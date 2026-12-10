use super::*;

#[inline]
pub(super) fn rotate_vec3_quat(v: [f32; 3], q: [f32; 4]) -> [f32; 3] {
    let [qx, qy, qz, qw] = q;
    let tx = 2.0 * (qy * v[2] - qz * v[1]);
    let ty = 2.0 * (qz * v[0] - qx * v[2]);
    let tz = 2.0 * (qx * v[1] - qy * v[0]);
    [
        v[0] + qw * tx + (qy * tz - qz * ty),
        v[1] + qw * ty + (qz * tx - qx * tz),
        v[2] + qw * tz + (qx * ty - qy * tx),
    ]
}

pub(super) fn parse_mc_color_rgb(name: &str) -> [u8; 3] {
    let s = name.trim().to_lowercase();
    if let Some(hex) = s.strip_prefix('#')
        && hex.len() == 6
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&hex[0..2], 16),
            u8::from_str_radix(&hex[2..4], 16),
            u8::from_str_radix(&hex[4..6], 16),
        )
    {
        return [r, g, b];
    }
    match s.as_str() {
        "gold" => [255, 198, 66],
        "yellow" => [255, 255, 92],
        "aqua" | "cyan" => [72, 232, 245],
        "dark_aqua" => [24, 175, 185],
        "green" => [88, 242, 118],
        "dark_green" => [30, 170, 56],
        "red" => [255, 92, 92],
        "dark_red" => [186, 36, 36],
        "light_purple" | "pink" => [244, 114, 244],
        "dark_purple" | "purple" => [176, 86, 235],
        "blue" => [96, 156, 255],
        "gray" => [180, 188, 200],
        "dark_gray" => [110, 118, 130],
        "black" => [28, 32, 40],
        _ => [246, 249, 255],
    }
}

#[inline]
pub(super) fn blend_px(
    img: &mut ImageBuffer<Rgba<u8>, Vec<u8>>,
    x: i32,
    y: i32,
    rgb: [u8; 3],
    a: f32,
) {
    if x < 0 || y < 0 || x >= img.width() as i32 || y >= img.height() as i32 {
        return;
    }
    let p = img.get_pixel_mut(x as u32, y as u32);
    let inv = 1.0 - a;
    p[0] = ((rgb[0] as f32) * a + (p[0] as f32) * inv).clamp(0.0, 255.0) as u8;
    p[1] = ((rgb[1] as f32) * a + (p[1] as f32) * inv).clamp(0.0, 255.0) as u8;
    p[2] = ((rgb[2] as f32) * a + (p[2] as f32) * inv).clamp(0.0, 255.0) as u8;
    p[3] = 255;
}

pub(super) fn raster_tri(
    img: &mut ImageBuffer<Rgba<u8>, Vec<u8>>,
    p0: [f32; 2],
    p1: [f32; 2],
    p2: [f32; 2],
    rgb: [u8; 3],
    alpha: f32,
) {
    let min_x = p0[0].min(p1[0]).min(p2[0]).floor().max(0.0) as i32;
    let max_x = p0[0]
        .max(p1[0])
        .max(p2[0])
        .ceil()
        .min(img.width() as f32 - 1.0) as i32;
    let min_y = p0[1].min(p1[1]).min(p2[1]).floor().max(0.0) as i32;
    let max_y = p0[1]
        .max(p1[1])
        .max(p2[1])
        .ceil()
        .min(img.height() as f32 - 1.0) as i32;
    let area = (p1[0] - p0[0]) * (p2[1] - p0[1]) - (p2[0] - p0[0]) * (p1[1] - p0[1]);
    if area.abs() < 0.25 {
        return;
    }
    let inv_area = 1.0 / area;
    for y in min_y..=max_y {
        let py = y as f32 + 0.5;
        for x in min_x..=max_x {
            let px = x as f32 + 0.5;
            let w0 = ((p1[0] - px) * (p2[1] - py) - (p2[0] - px) * (p1[1] - py)) * inv_area;
            let w1 = ((p2[0] - px) * (p0[1] - py) - (p0[0] - px) * (p2[1] - py)) * inv_area;
            let w2 = 1.0 - w0 - w1;
            if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                blend_px(img, x, y, rgb, alpha);
            }
        }
    }
}

/// Minimal crisp 5x7 pixel bitmap glyphs for legible ASCII `text_display` rendering in offline GPU/CPU captures!
pub(super) fn glyph_5x7(c: char) -> [u8; 7] {
    match c.to_ascii_uppercase() {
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
            0b01110, 0b10011, 0b10101, 0b10101, 0b11001, 0b10001, 0b01110,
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
        '=' => [
            0b00000, 0b00000, 0b11111, 0b00000, 0b11111, 0b00000, 0b00000,
        ],
        '+' => [
            0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000,
        ],
        '.' | '·' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100,
        ],
        ',' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100, 0b01000,
        ],
        ':' => [
            0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000,
        ],
        '/' => [
            0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000,
        ],
        '|' => [
            0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        '(' => [
            0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010,
        ],
        ')' => [
            0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000,
        ],
        '[' => [
            0b01110, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b01110,
        ],
        ']' => [
            0b01110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00010, 0b01110,
        ],
        '#' => [
            0b01010, 0b11111, 0b01010, 0b01010, 0b11111, 0b01010, 0b00000,
        ],
        '!' => [
            0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100,
        ],
        '?' => [
            0b01110, 0b10001, 0b00010, 0b00100, 0b00100, 0b00000, 0b00100,
        ],
        ' ' => [0; 7],
        _ => [
            0b01110, 0b10101, 0b11111, 0b00100, 0b11111, 0b00100, 0b01110,
        ],
    }
}

/// Fast opaque voxel line-of-sight check so Display Entities behind solid buildings stay naturally occluded!
pub(super) fn is_occluded_by_world(world: &World, cam: [f32; 3], target: [f32; 3]) -> bool {
    let dx = target[0] - cam[0];
    let dy = target[1] - cam[1];
    let dz = target[2] - cam[2];
    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
    if dist < 1.2 {
        return false;
    }
    let steps = (dist * 1.4).ceil().min(280.0) as i32;
    let inv = 1.0 / (steps.max(1) as f32);
    let max_t = (1.0 - 0.85 / dist).clamp(0.0, 0.98);
    for i in 1..steps {
        let t = i as f32 * inv;
        if t >= max_t {
            break;
        }
        let px = (cam[0] + dx * t).floor() as i32;
        let py = (cam[1] + dy * t).floor() as i32;
        let pz = (cam[2] + dz * t).floor() as i32;
        let id = world.get_id(px, py, pz);
        if id != 0 {
            let vis = world.palette.vis(id);
            if !vis.transparent && vis.is_full_cube {
                return true;
            }
        }
    }
    false
}

/// Composite 3D-projected MC 1.21.11 Display Entities (`block_display`, `text_display`, `item_display`)
/// over either GPU or CPU raycast PNG captures with true block RGB lookup, voxel occlusion & crisp 5x7 glyphs!
pub(super) fn composite_display_entities_overlay(
    png_bytes: Vec<u8>,
    world: &World,
    view: &CameraView<'_>,
) -> Vec<u8> {
    let CameraView {
        cam,
        look_at,
        fov_deg,
        width: w,
        height: h,
        max_dist,
        ..
    } = *view;
    let mut img = match crate::io_guard::decode_image_standard(&png_bytes) {
        Ok(im) => im.to_rgba8(),
        Err(_) => return png_bytes,
    };

    let fx = look_at[0] - cam[0];
    let fy = look_at[1] - cam[1];
    let fz = look_at[2] - cam[2];
    let fl = (fx * fx + fy * fy + fz * fz).sqrt().max(1e-5);
    let fwd = [fx / fl, fy / fl, fz / fl];
    let up_ref = if fwd[1].abs() > 0.98 {
        [0.0, 0.0, -1.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let rx = fwd[1] * up_ref[2] - fwd[2] * up_ref[1];
    let ry = fwd[2] * up_ref[0] - fwd[0] * up_ref[2];
    let rz = fwd[0] * up_ref[1] - fwd[1] * up_ref[0];
    let rl = (rx * rx + ry * ry + rz * rz).sqrt().max(1e-5);
    let right = [rx / rl, ry / rl, rz / rl];
    let up = [
        right[1] * fwd[2] - right[2] * fwd[1],
        right[2] * fwd[0] - right[0] * fwd[2],
        right[0] * fwd[1] - right[1] * fwd[0],
    ];

    let wf = w as f32;
    let hf = h as f32;
    let half_h = (fov_deg.to_radians() * 0.5).tan();
    let half_w = half_h * (wf / hf);

    let project = |p: [f32; 3]| -> Option<([f32; 2], f32)> {
        let vx = p[0] - cam[0];
        let vy = p[1] - cam[1];
        let vz = p[2] - cam[2];
        let depth = vx * fwd[0] + vy * fwd[1] + vz * fwd[2];
        if depth <= 0.15 || depth > max_dist {
            return None;
        }
        let cx = vx * right[0] + vy * right[1] + vz * right[2];
        let cy = vx * up[0] + vy * up[1] + vz * up[2];
        let ndc_x = cx / (depth * half_w);
        let ndc_y = cy / (depth * half_h);
        let sx = (ndc_x * 0.5 + 0.5) * wf;
        let sy = (0.5 - ndc_y * 0.5) * hf;
        Some(([sx, sy], depth))
    };

    // Sort back-to-front by camera depth
    let mut order: Vec<(usize, f32)> = world
        .display_entities
        .iter()
        .enumerate()
        .filter_map(|(idx, de)| {
            let cx = de.pos[0] as f32 + de.translation[0];
            let cy = de.pos[1] as f32 + de.translation[1];
            let cz = de.pos[2] as f32 + de.translation[2];
            let d = (cx - cam[0]) * fwd[0] + (cy - cam[1]) * fwd[1] + (cz - cam[2]) * fwd[2];
            if d > 0.15 && d < max_dist {
                Some((idx, d))
            } else {
                None
            }
        })
        .collect();
    order.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    // Unit cube vertices [0..1]^3 and 6 CCW faces + shading factors
    const VERTS: [[f32; 3]; 8] = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 1.0],
        [1.0, 1.0, 1.0],
        [0.0, 1.0, 1.0],
    ];
    const FACES: [([usize; 4], [f32; 3], f32); 6] = [
        ([3, 2, 6, 7], [0.0, 1.0, 0.0], 1.00),  // +Y
        ([0, 4, 5, 1], [0.0, -1.0, 0.0], 0.58), // -Y
        ([1, 5, 6, 2], [1.0, 0.0, 0.0], 0.86),  // +X
        ([4, 0, 3, 7], [-1.0, 0.0, 0.0], 0.78), // -X
        ([4, 7, 6, 5], [0.0, 0.0, 1.0], 0.90),  // +Z
        ([0, 1, 2, 3], [0.0, 0.0, -1.0], 0.72), // -Z
    ];

    for (idx, depth) in order {
        let de = &world.display_entities[idx];
        let ent_center = [
            de.pos[0] as f32 + de.translation[0],
            de.pos[1] as f32 + de.translation[1],
            de.pos[2] as f32 + de.translation[2],
        ];
        if is_occluded_by_world(world, cam, ent_center) {
            continue;
        }
        match de.kind.as_str() {
            "block_display" => {
                let q = crate::world::euler_to_quat_mc(de.yaw, de.pitch, de.roll);
                let (base_rgb, is_trans) = world.palette.lookup_rgb_trans(&de.block_spec);
                let alpha = if is_trans { 0.62f32 } else { 0.96f32 };
                let mut wv = [[0.0f32; 3]; 8];
                let mut pv = [None; 8];
                for i in 0..8 {
                    let sv = [
                        VERTS[i][0] * de.scale[0],
                        VERTS[i][1] * de.scale[1],
                        VERTS[i][2] * de.scale[2],
                    ];
                    let rv = rotate_vec3_quat(sv, q);
                    wv[i] = [
                        de.pos[0] as f32 + de.translation[0] + rv[0],
                        de.pos[1] as f32 + de.translation[1] + rv[1],
                        de.pos[2] as f32 + de.translation[2] + rv[2],
                    ];
                    pv[i] = project(wv[i]);
                }
                for (fi, lnrm, shade) in FACES {
                    let rn = rotate_vec3_quat(lnrm, q);
                    let fc = [
                        (wv[fi[0]][0] + wv[fi[2]][0]) * 0.5,
                        (wv[fi[0]][1] + wv[fi[2]][1]) * 0.5,
                        (wv[fi[0]][2] + wv[fi[2]][2]) * 0.5,
                    ];
                    let to_cam = [cam[0] - fc[0], cam[1] - fc[1], cam[2] - fc[2]];
                    if rn[0] * to_cam[0] + rn[1] * to_cam[1] + rn[2] * to_cam[2] <= 0.0 {
                        continue;
                    }
                    if let (Some((p0, _)), Some((p1, _)), Some((p2, _)), Some((p3, _))) =
                        (pv[fi[0]], pv[fi[1]], pv[fi[2]], pv[fi[3]])
                    {
                        let s = if de.bright {
                            (shade * 1.10).min(1.15)
                        } else {
                            shade
                        };
                        let col = [
                            ((base_rgb[0] as f32) * s).clamp(0.0, 255.0) as u8,
                            ((base_rgb[1] as f32) * s).clamp(0.0, 255.0) as u8,
                            ((base_rgb[2] as f32) * s).clamp(0.0, 255.0) as u8,
                        ];
                        raster_tri(&mut img, p0, p1, p2, col, alpha);
                        raster_tri(&mut img, p0, p2, p3, col, alpha);
                    }
                }
            }
            "text_display" => {
                if let Some(([sx, sy], _)) = project(ent_center) {
                    let px_per_block = hf / (2.0 * depth * half_h).max(0.01);
                    let txt: Vec<char> = de.text.trim().chars().take(24).collect();
                    if txt.is_empty() {
                        continue;
                    }
                    let pix =
                        ((0.065 * de.scale[1].max(0.5) * px_per_block).round() as i32).clamp(1, 5);
                    let char_w = 6 * pix;
                    let text_w = (txt.len() as i32) * char_w - pix;
                    let text_h = 7 * pix;
                    let pad_x = (pix * 3).max(4);
                    let pad_y = (pix * 2).max(3);
                    let rw = text_w + pad_x * 2;
                    let rh = text_h + pad_y * 2;
                    let x0 = sx as i32 - rw / 2;
                    let y0 = sy as i32 - rh / 2;
                    let tc = parse_mc_color_rgb(&de.text_color);
                    let bg_a = (((de.background as u32) >> 24) & 0xFF) as f32 / 255.0;
                    if bg_a > 0.02 {
                        let bg_col = [
                            (((de.background as u32) >> 16) & 0xFF) as u8,
                            (((de.background as u32) >> 8) & 0xFF) as u8,
                            ((de.background as u32) & 0xFF) as u8,
                        ];
                        let use_col = if bg_col == [0, 0, 0] {
                            [14, 18, 28]
                        } else {
                            bg_col
                        };
                        for y in y0..=(y0 + rh) {
                            for x in x0..=(x0 + rw) {
                                let border = x == x0 || x == x0 + rw || y == y0 || y == y0 + rh;
                                if border {
                                    blend_px(&mut img, x, y, tc, (bg_a * 1.4).min(0.75));
                                } else {
                                    blend_px(&mut img, x, y, use_col, bg_a.min(0.78));
                                }
                            }
                        }
                    }
                    // Render crisp 5x7 pixel bitmap glyphs!
                    for (ci, &ch) in txt.iter().enumerate() {
                        let rows = glyph_5x7(ch);
                        let gx = x0 + pad_x + (ci as i32) * char_w;
                        let gy = y0 + pad_y;
                        for (ry, &bits) in rows.iter().enumerate() {
                            for rx in 0..5 {
                                if (bits & (1 << (4 - rx))) != 0 {
                                    for py_off in 0..pix {
                                        for px_off in 0..pix {
                                            blend_px(
                                                &mut img,
                                                gx + rx * pix + px_off,
                                                gy + (ry as i32) * pix + py_off,
                                                tc,
                                                0.96,
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            _ => {
                // item_display glowing diamond marker
                let p = [
                    de.pos[0] as f32 + de.translation[0],
                    de.pos[1] as f32 + de.translation[1],
                    de.pos[2] as f32 + de.translation[2],
                ];
                if let Some(([sx, sy], _)) = project(p) {
                    let px_per_block = hf / (2.0 * depth * half_h).max(0.01);
                    let r = (0.42 * de.scale[0].max(de.scale[1]) * px_per_block).clamp(5.0, 42.0)
                        as i32;
                    let col = if let Some(gc) = de.glow_color {
                        [
                            ((gc >> 16) & 255) as u8,
                            ((gc >> 8) & 255) as u8,
                            (gc & 255) as u8,
                        ]
                    } else {
                        [255, 224, 102]
                    };
                    for dy in -r..=r {
                        for dx in -r..=r {
                            let md = dx.abs() + dy.abs();
                            if md <= r {
                                let a = if md <= r / 2 { 0.95 } else { 0.65 };
                                blend_px(&mut img, sx as i32 + dx, sy as i32 + dy, col, a);
                            }
                        }
                    }
                }
            }
        }
    }

    match encode_rgba_image_png(&img, "composite_display_entities_overlay") {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("[Ouranix] {err}; returning base PNG without display overlay");
            png_bytes
        }
    }
}

/// Fast 2-level empty-skipping Rayon DDA primary-hit Z-buffer sampler (works identically for Perspective & True Ortho!).
/// Returns `grid_w * grid_h` cells of `Option<([ix, iy, iz], block_state_id)>` in ~2ms for 3D visual-diff unprojection!
pub fn sample_camera_depth_grid(
    world: &World,
    view: &CameraView<'_>,
) -> Vec<Option<([i32; 3], u16)>> {
    let CameraView {
        cam,
        look_at,
        fov_deg,
        width: grid_w,
        height: grid_h,
        max_dist,
        clip_y,
        ..
    } = *view;
    let w = grid_w.clamp(16, 256);
    let h = grid_h.clamp(12, 192);
    let max_dist = max_dist.clamp(64.0, 16000.0);

    let fx = look_at[0] - cam[0];
    let fy = look_at[1] - cam[1];
    let fz = look_at[2] - cam[2];
    let fl = (fx * fx + fy * fy + fz * fz).sqrt().max(1e-5);
    let fwd = [fx / fl, fy / fl, fz / fl];
    let up_ref = if fwd[1].abs() > 0.98 {
        [0.0, 0.0, -1.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let rx = fwd[1] * up_ref[2] - fwd[2] * up_ref[1];
    let ry = fwd[2] * up_ref[0] - fwd[0] * up_ref[2];
    let rz = fwd[0] * up_ref[1] - fwd[1] * up_ref[0];
    let rl = (rx * rx + ry * ry + rz * rz).sqrt().max(1e-5);
    let right = [rx / rl, ry / rl, rz / rl];
    let up = [
        right[1] * fwd[2] - right[2] * fwd[1],
        right[2] * fwd[0] - right[0] * fwd[2],
        right[0] * fwd[1] - right[1] * fwd[0],
    ];

    let aspect = w as f32 / h as f32;
    let is_ortho = fov_deg < 0.0;
    let (half_h, half_w) = if is_ortho {
        let oh = (-fov_deg).clamp(1.0, 2000.0);
        (oh, oh * aspect)
    } else {
        let hh = (fov_deg.clamp(10.0, 130.0).to_radians() * 0.5).tan();
        (hh, hh * aspect)
    };
    let bounds = match world.info().bounds {
        Some(b) => b,
        None => return vec![None; (w * h) as usize],
    };
    let bmin = [
        bounds.min_x as f32 - 1.0,
        bounds.min_y as f32 - 1.0,
        bounds.min_z as f32 - 1.0,
    ];
    let bmax_y = match clip_y {
        Some(cy) => (bounds.max_y as f32 + 2.0).min((cy + 1) as f32 + 0.05),
        None => bounds.max_y as f32 + 2.0,
    };
    let bmax = [bounds.max_x as f32 + 2.0, bmax_y, bounds.max_z as f32 + 2.0];

    let rows: Vec<Vec<_>> = (0..h)
        .into_par_iter()
        .map(|py| {
            let ndc_y = 1.0 - 2.0 * ((py as f32 + 0.5) / h as f32);
            let mut row = Vec::with_capacity(w as usize);
            for px in 0..w {
                let ndc_x = 2.0 * ((px as f32 + 0.5) / w as f32) - 1.0;
                let (ray_o, rd) = if is_ortho {
                    let ro = [
                        cam[0] + right[0] * (ndc_x * half_w) + up[0] * (ndc_y * half_h),
                        cam[1] + right[1] * (ndc_x * half_w) + up[1] * (ndc_y * half_h),
                        cam[2] + right[2] * (ndc_x * half_w) + up[2] * (ndc_y * half_h),
                    ];
                    (ro, fwd)
                } else {
                    let dx = fwd[0] + right[0] * (ndc_x * half_w) + up[0] * (ndc_y * half_h);
                    let dy = fwd[1] + right[1] * (ndc_x * half_w) + up[1] * (ndc_y * half_h);
                    let dz = fwd[2] + right[2] * (ndc_x * half_w) + up[2] * (ndc_y * half_h);
                    let dl = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-6);
                    (cam, [dx / dl, dy / dl, dz / dl])
                };

                let mut t_enter = 0.0f32;
                let mut t_exit = max_dist;
                let mut hit_box = true;
                for a in 0..3 {
                    if rd[a].abs() < 1e-7 {
                        if ray_o[a] < bmin[a] || ray_o[a] > bmax[a] {
                            hit_box = false;
                            break;
                        }
                    } else {
                        let inv = 1.0 / rd[a];
                        let mut t0 = (bmin[a] - ray_o[a]) * inv;
                        let mut t1 = (bmax[a] - ray_o[a]) * inv;
                        if t0 > t1 {
                            std::mem::swap(&mut t0, &mut t1);
                        }
                        t_enter = t_enter.max(t0);
                        t_exit = t_exit.min(t1);
                        if t_enter > t_exit {
                            hit_box = false;
                            break;
                        }
                    }
                }
                if !hit_box {
                    row.push(None);
                    continue;
                }

                let start_t = (t_enter - 0.02).max(0.0);
                let ox = ray_o[0] + rd[0] * start_t;
                let oy = ray_o[1] + rd[1] * start_t;
                let oz = ray_o[2] + rd[2] * start_t;
                let step_x = if rd[0] >= 0.0 { 1 } else { -1 };
                let step_y = if rd[1] >= 0.0 { 1 } else { -1 };
                let step_z = if rd[2] >= 0.0 { 1 } else { -1 };
                let tdx = if rd[0].abs() > 1e-7 {
                    (1.0 / rd[0]).abs()
                } else {
                    1e9
                };
                let tdy = if rd[1].abs() > 1e-7 {
                    (1.0 / rd[1]).abs()
                } else {
                    1e9
                };
                let tdz = if rd[2].abs() > 1e-7 {
                    (1.0 / rd[2]).abs()
                } else {
                    1e9
                };

                let mut ix = ox.floor() as i32;
                let mut iy = oy.floor() as i32;
                let mut iz = oz.floor() as i32;
                let mut tmx = if rd[0] > 0.0 {
                    ((ix + 1) as f32 - ox) * tdx
                } else {
                    (ox - ix as f32) * tdx
                };
                let mut tmy = if rd[1] > 0.0 {
                    ((iy + 1) as f32 - oy) * tdy
                } else {
                    (oy - iy as f32) * tdy
                };
                let mut tmz = if rd[2] > 0.0 {
                    ((iz + 1) as f32 - oz) * tdz
                } else {
                    (oz - iz as f32) * tdz
                };
                let mut cur_t = 0.0f32;
                let limit_t = t_exit - start_t;
                let mut hit: Option<([i32; 3], u16)> = None;

                for _ in 0..8192 {
                    if cur_t > limit_t {
                        break;
                    }
                    let cx = ix.div_euclid(16);
                    let cz = iz.div_euclid(16);
                    let col = match world.chunks.get(&(cx, cz)) {
                        Some(c) if c.non_air > 0 => c,
                        _ => {
                            let jump =
                                next_cell16_t(ox, rd[0], cx).min(next_cell16_t(oz, rd[2], cz));
                            cur_t = if jump <= cur_t + 1e-4 {
                                cur_t + 0.02
                            } else {
                                jump + 1e-4
                            };
                            ix = (ox + rd[0] * cur_t).floor() as i32;
                            iy = (oy + rd[1] * cur_t).floor() as i32;
                            iz = (oz + rd[2] * cur_t).floor() as i32;
                            tmx = if rd[0] > 0.0 {
                                ((ix + 1) as f32 - ox) * tdx
                            } else {
                                (ox - ix as f32) * tdx
                            };
                            tmy = if rd[1] > 0.0 {
                                ((iy + 1) as f32 - oy) * tdy
                            } else {
                                (oy - iy as f32) * tdy
                            };
                            tmz = if rd[2] > 0.0 {
                                ((iz + 1) as f32 - oz) * tdz
                            } else {
                                (oz - iz as f32) * tdz
                            };
                            continue;
                        }
                    };
                    let sy = iy.div_euclid(16);
                    let sec = match col.sections.get(&sy) {
                        Some(s) if s.non_air > 0 => s,
                        _ => {
                            let jump = next_cell16_t(ox, rd[0], cx)
                                .min(next_cell16_t(oy, rd[1], sy))
                                .min(next_cell16_t(oz, rd[2], cz));
                            cur_t = if jump <= cur_t + 1e-4 {
                                cur_t + 0.02
                            } else {
                                jump + 1e-4
                            };
                            ix = (ox + rd[0] * cur_t).floor() as i32;
                            iy = (oy + rd[1] * cur_t).floor() as i32;
                            iz = (oz + rd[2] * cur_t).floor() as i32;
                            tmx = if rd[0] > 0.0 {
                                ((ix + 1) as f32 - ox) * tdx
                            } else {
                                (ox - ix as f32) * tdx
                            };
                            tmy = if rd[1] > 0.0 {
                                ((iy + 1) as f32 - oy) * tdy
                            } else {
                                (oy - iy as f32) * tdy
                            };
                            tmz = if rd[2] > 0.0 {
                                ((iz + 1) as f32 - oz) * tdz
                            } else {
                                (oz - iz as f32) * tdz
                            };
                            continue;
                        }
                    };
                    let id = if clip_y.is_some_and(|cy| iy > cy) {
                        0
                    } else {
                        sec.get(
                            ix.rem_euclid(16) as usize,
                            iy.rem_euclid(16) as usize,
                            iz.rem_euclid(16) as usize,
                        )
                    };
                    if id != 0 {
                        hit = Some(([ix, iy, iz], id));
                        break;
                    }
                    if tmx < tmy && tmx < tmz {
                        cur_t = tmx;
                        ix += step_x;
                        tmx += tdx;
                    } else if tmy < tmz {
                        cur_t = tmy;
                        iy += step_y;
                        tmy += tdy;
                    } else {
                        cur_t = tmz;
                        iz += step_z;
                        tmz += tdz;
                    }
                }
                row.push(hit);
            }
            row
        })
        .collect();

    let mut out = Vec::with_capacity((w * h) as usize);
    for r in rows {
        out.extend(r);
    }
    out
}
