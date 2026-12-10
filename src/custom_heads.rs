//! Custom 3D-layered player head model generator, skin PNG exporter, and skull NBT serializer.
//!
//! - **Is / Is not**: Compiles user/AI-supplied pixel grids or 64x64 Minecraft skins into `BakedBlockModel`
//!   prisms + dynamic atlas tiles + versioned `minecraft:skull` NBT; not an automatic preset catalog.
//! - **Must / Must not**: Strictly opt-in (only invoked on explicit head requests). Exported blockstates
//!   MUST strip internal `ouranix_head=...` tags and emit vanilla `player_head` / `player_wall_head` with
//!   version-correct NBT (`SkullOwner` on 1.20.1; `profile` on 1.21.1 / 1.21.11 / 26.3).
//! - **Boundaries & caveats**: Hat extrusion is capped by `MAX_BAKED_BOXES_PER_BLOCK`; external skin URLs
//!   are strictly opt-in and validated against `textures.minecraft.net/texture/<hex>`.

use crate::mod_models::{
    BakedBlockModel, BakedBox, BakedFace, FACE_DOWN, FACE_EAST, FACE_NORTH, FACE_SOUTH, FACE_UP,
    FACE_WEST, MAX_BAKED_BOXES_PER_BLOCK,
};
use base64::Engine as _;
use image::{ImageBuffer, Rgba};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;

/// Canonical 6 face ordering inside `CustomHeadDef`:
/// 0 = top (+Y), 1 = bottom (-Y), 2 = front (+Z at rotation=0), 3 = back (-Z), 4 = left (+X), 5 = right (-X)
pub const HEAD_TOP: usize = 0;
pub const HEAD_BOTTOM: usize = 1;
pub const HEAD_FRONT: usize = 2;
pub const HEAD_BACK: usize = 3;
pub const HEAD_LEFT: usize = 4;
pub const HEAD_RIGHT: usize = 5;

/// Lightweight skull profile stored inside `World::block_entities` (`.ouranix` persisted & exported to MC NBT!).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct SkullProfileData {
    #[serde(default)]
    pub head_id: String,
    #[serde(default)]
    pub player_name: Option<String>,
    #[serde(default)]
    pub texture_value: Option<String>,
    #[serde(default)]
    pub texture_url: Option<String>,
    #[serde(default)]
    pub uuid: [i32; 4],
    #[serde(default)]
    pub skin_png_path: Option<String>,
    #[serde(default)]
    pub note_block_sound: Option<String>,
}

/// Complete persisted definition of a custom AI-painted or imported head (`<root>/library/custom_heads/<id>.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomHeadDef {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub material: String,
    #[serde(default)]
    pub emissive: bool,
    /// 6 faces (`top`, `bottom`, `front`, `back`, `left`, `right`), each 8×8 RGBA = 256 bytes, base64-encoded in JSON.
    pub faces_b64: [String; 6],
    /// Optional 6 outer hat overlay faces (`0.5625³` 3D solid extruded relief layer).
    #[serde(default)]
    pub hat_faces_b64: Option<[String; 6]>,
    #[serde(default)]
    pub texture_value: Option<String>,
    #[serde(default)]
    pub texture_url: Option<String>,
    #[serde(default)]
    pub player_name: Option<String>,
    #[serde(default)]
    pub uuid: [i32; 4],
    #[serde(default)]
    pub skin_png_path: Option<String>,
    #[serde(default)]
    pub avg_rgb: [u8; 3],
}

/// Runtime palette entry for a registered custom head (6 base tiles + optional 6 hat overlay tiles & opaque masks).
#[derive(Debug, Clone)]
pub struct CustomHeadPaletteEntry {
    pub face_tiles: [u16; 6],
    pub hat_tiles: Option<[u16; 6]>,
    pub hat_masks: Option<[u64; 6]>,
    pub emissive: bool,
    pub avg_rgb: [u8; 3],
}

/// Sanitize a user/AI head ID into a legal lowercase slug `[a-z0-9_-]`.
pub fn sanitize_head_id(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.trim().to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
        } else if (ch.is_whitespace() || ch == ':' || ch == '/' || ch == '.')
            && !out.ends_with('_')
            && !out.is_empty()
        {
            out.push('_');
        }
    }
    let clean = out.trim_matches('_').to_string();
    if clean.is_empty() {
        "custom_head".to_string()
    } else {
        let mut s = if clean.len() > 48 {
            clean[..48].to_string()
        } else {
            clean
        };
        if crate::io_guard::is_windows_reserved_name(&s) {
            s = format!("_{}", s);
        }
        s
    }
}

/// Deterministic 128-bit UUID (`[i32; 4]`) for a custom head (zero external deps, valid RFC-4122 bits).
pub fn deterministic_head_uuid(seed: &str) -> [i32; 4] {
    let mut h1: u64 = 0xcbf29ce484222325;
    let mut h2: u64 = 0x9e3779b97f4a7c15;
    for &b in seed.as_bytes() {
        h1 ^= b as u64;
        h1 = h1.wrapping_mul(0x100000001b3);
        h2 = h2.wrapping_add(b as u64).wrapping_mul(0xbf58476d1ce4e5b9);
    }
    let hi = (h1 & 0xFFFF_FFFF_FFFF_0FFF) | 0x0000_0000_0000_4000;
    let lo = (h2 & 0x3FFF_FFFF_FFFF_FFFF) | 0x8000_0000_0000_0000;
    [
        (hi >> 32) as u32 as i32,
        (hi & 0xFFFF_FFFF) as u32 as i32,
        (lo >> 32) as u32 as i32,
        (lo & 0xFFFF_FFFF) as u32 as i32,
    ]
}

/// Parse `#RRGGBB`, `#RRGGBBAA`, `#RGB`, or `"transparent"` / `""` into `[r, g, b, a]`.
pub fn parse_rgba_hex(raw: &str) -> Option<[u8; 4]> {
    let s = raw.trim().to_lowercase();
    if s.is_empty() || s == "transparent" || s == "none" || s == "air" || s == "clear" {
        return Some([0, 0, 0, 0]);
    }
    let hex = s.strip_prefix('#').unwrap_or(&s);
    match hex.len() {
        3 => {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            Some([r, g, b, 255])
        }
        4 => {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            let a = u8::from_str_radix(&hex[3..4], 16).ok()? * 17;
            Some([r, g, b, a])
        }
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some([r, g, b, 255])
        }
        8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
            Some([r, g, b, a])
        }
        _ => None,
    }
}

// ============================================================================
// Master-Artist Hue-Shifted Pixel-Art Depth & Micro-Shading Engine
// (Inspired by top-tier minecraft-heads.com & HeadDB 2-layer pixel craft!)
// ============================================================================

fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let l = (max + min) * 0.5;
    let d = max - min;
    if d < 1e-5 {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - rf).abs() < 1e-5 {
        ((gf - bf) / d + if gf < bf { 6.0 } else { 0.0 }) * 60.0
    } else if (max - gf).abs() < 1e-5 {
        ((bf - rf) / d + 2.0) * 60.0
    } else {
        ((rf - gf) / d + 4.0) * 60.0
    };
    (h.rem_euclid(360.0), s.clamp(0.0, 1.0), l.clamp(0.0, 1.0))
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [u8; 3] {
    if s < 1e-5 {
        let v = (l.clamp(0.0, 1.0) * 255.0).round() as u8;
        return [v, v, v];
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let hk = h.rem_euclid(360.0) / 360.0;
    let chan = |mut t: f32| -> u8 {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        let v = if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        };
        (v.clamp(0.0, 1.0) * 255.0).round() as u8
    };
    [chan(hk + 1.0 / 3.0), chan(hk), chan(hk - 1.0 / 3.0)]
}

/// Shift hue along shortest arc from `h` toward `target` by `max_deg` degrees.
fn shift_hue_toward(h: f32, target: f32, max_deg: f32) -> f32 {
    let mut diff = (target - h).rem_euclid(360.0);
    if diff > 180.0 {
        diff -= 360.0;
    }
    let step = diff.clamp(-max_deg, max_deg);
    (h + step).rem_euclid(360.0)
}

/// Professional pixel-art **Hue-Shifted Shade** (`delta_l` in `-0.4..+0.4`):
/// - Shadows shift subtly toward cool indigo/violet (`242°`) with slight saturation lift (NEVER muddy gray!)
/// - Highlights shift subtly toward warm golden daylight (`48°`) for lively handcrafted warmth!
fn hue_shift_pixel(px: [u8; 4], delta_l: f32) -> [u8; 4] {
    if px[3] < 128 || delta_l.abs() < 1e-4 {
        return px;
    }
    let (h, s, l) = rgb_to_hsl(px[0], px[1], px[2]);
    let amt = delta_l.abs().min(0.40);
    let new_h = if s > 0.08 {
        if delta_l < 0.0 {
            shift_hue_toward(h, 242.0, amt * 34.0)
        } else {
            shift_hue_toward(h, 48.0, amt * 26.0)
        }
    } else if delta_l < 0.0 && l > 0.15 {
        // Subtle cool tint even on whites/grays so shadowed whites look crisp instead of dirty!
        225.0
    } else {
        48.0
    };
    let new_s = if s <= 0.08 {
        (s + amt * 0.10).clamp(0.0, 0.22)
    } else if delta_l < 0.0 {
        (s + amt * 0.14).clamp(0.0, 0.96)
    } else {
        (s - amt * 0.06).clamp(0.0, 0.96)
    };
    let new_l = (l + delta_l).clamp(0.03, 0.98);
    let rgb = hsl_to_rgb(new_h, new_s, new_l);
    [rgb[0], rgb[1], rgb[2], px[3]]
}

#[inline]
fn px_at(face: &[u8; 256], x: usize, y: usize) -> [u8; 4] {
    let o = (y * 8 + x) * 4;
    [face[o], face[o + 1], face[o + 2], face[o + 3]]
}

#[inline]
fn set_px(face: &mut [u8; 256], x: usize, y: usize, px: [u8; 4]) {
    let o = (y * 8 + x) * 4;
    face[o..o + 4].copy_from_slice(&px);
}

#[inline]
fn color_dist_l1(a: [u8; 4], b: [u8; 4]) -> u16 {
    (a[0] as i16 - b[0] as i16).unsigned_abs()
        + (a[1] as i16 - b[1] as i16).unsigned_abs()
        + (a[2] as i16 - b[2] as i16).unsigned_abs()
}

/// Deterministic hash noise in `[-1.0, +1.0]` for organic pixel-art micro-texture.
#[inline]
fn det_noise(seed: u64, fi: usize, x: usize, y: usize) -> f32 {
    let mut h = seed
        ^ ((fi as u64).wrapping_mul(0x9e3779b97f4a7c15))
        ^ ((x as u64).wrapping_mul(0xbf58476d1ce4e5b9))
        ^ ((y as u64).wrapping_mul(0x94d049bb133111eb));
    h ^= h >> 30;
    h = h.wrapping_mul(0xbf58476d1ce4e5b9);
    h ^= h >> 27;

    ((h & 0xFFFF) as f32) / 32767.5 - 1.0
}

/// Apply master-artist **Minecraft-Heads Depth & Layering Pass** to AI-painted base & hat faces:
/// 1. **Hat-to-Base Contact Drop Shadow & Crevice AO** (makes recesses beneath raised hat layers look deep!)
/// 2. **Directional Overhead Volume Shading** (warm sunlit top, cool grounded base — ZERO ugly pillow shading!)
/// 3. **Sculpted 3D Hat Edge Bevel Highlighting** (upper exposed hat edges catch warm sky light; lower edges shade!)
/// 4. **Material-Aware Micro-Grain** on flat monochrome runs only (preserves crisp details like eyes/needles/runes!)
pub fn apply_minecraft_heads_craft_shading(
    faces: &mut [[u8; 256]; 6],
    hat_faces: &mut Option<[[u8; 256]; 6]>,
    material: &str,
    emissive: bool,
    intensity: f32,
    seed_str: &str,
) {
    if intensity <= 1e-4 {
        return;
    }
    let mut seed: u64 = 0xcbf29ce484222325;
    for &b in seed_str.as_bytes() {
        seed ^= b as u64;
        seed = seed.wrapping_mul(0x100000001b3);
    }
    let mat = material.trim().to_lowercase();
    let orig_faces = *faces;
    let orig_hats = *hat_faces;

    for fi in 0..6usize {
        let is_top = fi == HEAD_TOP;
        let is_bot = fi == HEAD_BOTTOM;
        let is_side = !is_top && !is_bot;

        for y in 0..8usize {
            for x in 0..8usize {
                let base_px = px_at(&orig_faces[fi], x, y);
                if base_px[3] < 128 {
                    continue;
                }
                let mut dl = 0.0f32;

                // 1. Directional top-lit volume (overhead MC sun, zero pillow shading!)
                if !emissive {
                    if is_top {
                        dl += 0.045;
                        if y == 0 || x == 0 {
                            dl += 0.015;
                        }
                    } else if is_bot {
                        dl -= 0.12;
                    } else if is_side {
                        // Gentle natural vertical lighting gradient across rows 0..7
                        let row_grad =
                            [0.055, 0.030, 0.012, 0.0, -0.012, -0.028, -0.052, -0.090][y];
                        dl += row_grad;
                    }
                } else if is_side && (y == 0 || y == 7 || x == 0 || x == 7) {
                    // Emissive lanterns keep bright warm centers & crisp darkened structural frames
                    let (_, _, lum) = rgb_to_hsl(base_px[0], base_px[1], base_px[2]);
                    if lum < 0.55 {
                        dl -= 0.04;
                    }
                }

                // 2. Hat-to-Base Recessed Contact Drop-Shadow & Crevice AO!
                if let Some(ref hf) = orig_hats {
                    let hat_here = px_at(&hf[fi], x, y)[3] >= 128;
                    let hat_above = y > 0 && px_at(&hf[fi], x, y - 1)[3] >= 128;
                    let hat_left = x > 0 && px_at(&hf[fi], x - 1, y)[3] >= 128;
                    let hat_right = x < 7 && px_at(&hf[fi], x + 1, y)[3] >= 128;
                    let hat_below = y < 7 && px_at(&hf[fi], x, y + 1)[3] >= 128;

                    if hat_here {
                        // Inner layer hidden right under raised hat -> recessed pocket shadow
                        dl -= 0.14;
                    } else {
                        if is_side && hat_above {
                            // Crisp overhead drop-shadow cast from raised hat onto exposed inner face!
                            dl -= 0.17;
                        }
                        let adj_cnt = (hat_left as u8)
                            + (hat_right as u8)
                            + (hat_below as u8)
                            + ((is_top && hat_above) as u8);
                        if adj_cnt > 0 {
                            dl -= 0.045 * (adj_cnt.min(3) as f32);
                        }
                    }
                }

                // 3. Material-aware organic micro-grain ONLY on flat similar-colored runs
                //    (protects sharp eyes, needles, runes, borders from noise!)
                let mut same_nb = 0u8;
                let mut total_nb = 0u8;
                for (dx, dy) in [(-1i32, 0), (1, 0), (0, -1), (0, 1)] {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if (0..8).contains(&nx) && (0..8).contains(&ny) {
                        total_nb += 1;
                        if color_dist_l1(base_px, px_at(&orig_faces[fi], nx as usize, ny as usize))
                            <= 18
                        {
                            same_nb += 1;
                        }
                    }
                }
                if total_nb > 0 && same_nb >= total_nb.saturating_sub(1) && mat != "none" {
                    let n = det_noise(seed, fi, x, y);
                    let grain = match mat.as_str() {
                        "fur" | "plush" | "animal" => {
                            // Directional soft fur tufts (subtle vertical streaks + warm/cool weave)
                            let tuft = if (x + y * 2) % 3 == 0 { 0.042 } else { -0.025 };
                            tuft + n * 0.032
                        }
                        "wood" | "plank" | "crate" => {
                            // Horizontal/vertical wood grain lines
                            let line_n = det_noise(seed ^ 0x55AA, fi, x / 2, y);
                            line_n * 0.055 + n * 0.018
                        }
                        "metal" | "brass" | "gold" | "iron" | "copper" => {
                            // Crisp diagonal metallic sheen + brushed reflection
                            let diag = (x + y) as i32;

                            if diag == 3 || diag == 4 {
                                0.075
                            } else if diag == 9 || diag == 10 {
                                -0.050
                            } else {
                                n * 0.020
                            }
                        }
                        "ceramic" | "porcelain" | "jade" | "pottery" => {
                            // Smooth curved glaze highlight on upper-left & subtle depth on lower-right
                            let gx = (x as f32 - 2.2) / 5.5;
                            let gy = (y as f32 - 2.2) / 5.5;
                            let spec = (1.0 - (gx * gx + gy * gy).sqrt()).max(0.0);
                            spec * 0.070 - 0.022 + n * 0.012
                        }
                        "stone" | "brick" | "carved" => {
                            // Mineral stone speckle
                            n * 0.052
                        }
                        "glass" | "crystal" | "orb" => {
                            // Diagonal specular glass glint
                            if (x as i32 - y as i32).abs() <= 1 && x <= 4 && y <= 4 {
                                0.085
                            } else {
                                n * 0.015
                            }
                        }
                        "fabric" | "cloth" | "woven" => {
                            // Subtle 2×2 woven textile crosshatch
                            let weave = if (x ^ y) & 1 == 0 { 0.026 } else { -0.026 };
                            weave + n * 0.012
                        }
                        "emissive" | "lantern" => n * 0.016,
                        _ => {
                            // "auto": refined gentle handcrafted micro-texture
                            n * 0.034
                        }
                    };
                    dl += grain;
                }

                let shaded = hue_shift_pixel(base_px, dl * intensity);
                set_px(&mut faces[fi], x, y, shaded);
            }
        }
    }

    // 4. Sculpted 3D Edge Beveling on outer `hat_faces`!
    //    Exposed upper rims catch crisp sky highlights; exposed underside rims gain cool bevel shade!
    if let (Some(ref mut hf_out), Some(hf_orig)) = (hat_faces.as_mut(), orig_hats.as_ref()) {
        for fi in 0..6usize {
            let is_top = fi == HEAD_TOP;
            let is_bot = fi == HEAD_BOTTOM;
            for y in 0..8usize {
                for x in 0..8usize {
                    let px = px_at(&hf_orig[fi], x, y);
                    if px[3] < 128 {
                        continue;
                    }
                    let mut dl = 0.0f32;
                    let up_empty = y == 0 || px_at(&hf_orig[fi], x, y - 1)[3] < 128;
                    let dn_empty = y == 7 || px_at(&hf_orig[fi], x, y + 1)[3] < 128;
                    let lt_empty = x == 0 || px_at(&hf_orig[fi], x - 1, y)[3] < 128;
                    let rt_empty = x == 7 || px_at(&hf_orig[fi], x + 1, y)[3] < 128;

                    if !emissive {
                        if is_top {
                            dl += 0.06;
                        } else if is_bot {
                            dl -= 0.10;
                        } else {
                            if up_empty {
                                dl += 0.070;
                            }
                            if dn_empty {
                                dl -= 0.075;
                            }
                            if lt_empty && !rt_empty {
                                dl += 0.022;
                            } else if rt_empty && !lt_empty {
                                dl -= 0.022;
                            }
                        }
                    }
                    let n = det_noise(seed ^ 0xCAFE, fi, x, y);
                    dl += n * 0.025;
                    set_px(&mut hf_out[fi], x, y, hue_shift_pixel(px, dl * intensity));
                }
            }
        }
    }
}

/// Decode one 8×8 RGBA face from either:
/// - Array of strings (`["........", ".GGGGGG.", ...]`, any NxM auto-resampled to 8×8 using `palette`)
/// - Array of arrays of hex strings (`[["#fff", ...], ...]`)
/// - Single hex color string (`"#d4af37"` -> solid 8×8 fill!)
fn parse_face_value(
    val: &Value,
    palette: &HashMap<char, [u8; 4]>,
    default_alpha: u8,
) -> Result<[u8; 256], String> {
    if let Some(hex_s) = val.as_str() {
        let mut rgba = parse_rgba_hex(hex_s)
            .ok_or_else(|| format!("Invalid solid face hex color '{}'", hex_s))?;
        if rgba[3] > 0 && default_alpha == 255 {
            rgba[3] = 255;
        }
        let mut out = [0u8; 256];
        for i in 0..64 {
            out[i * 4..i * 4 + 4].copy_from_slice(&rgba);
        }
        return Ok(out);
    }

    let arr = val
        .as_array()
        .ok_or("Face must be an array of 8 strings, an 8×8 hex array, or a hex color string")?;
    if arr.is_empty() {
        return Err("Face pixel array cannot be empty".into());
    }

    let mut rows: Vec<Vec<[u8; 4]>> = Vec::with_capacity(arr.len());
    for row_v in arr {
        if let Some(s) = row_v.as_str() {
            let chars: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).collect();
            if chars.is_empty() {
                continue;
            }
            let mut row = Vec::with_capacity(chars.len());
            for ch in chars {
                let col = palette.get(&ch).copied().unwrap_or({
                    if ch == '.' || ch == '_' || ch == ' ' {
                        [0, 0, 0, if default_alpha == 0 { 0 } else { 255 }]
                    } else {
                        [180, 180, 180, 255]
                    }
                });
                row.push(col);
            }
            rows.push(row);
        } else if let Some(cells) = row_v.as_array() {
            let mut row = Vec::with_capacity(cells.len());
            for c in cells {
                let cs = c.as_str().unwrap_or("");
                let mut cs_chars = cs.chars();
                let col = if let (Some(ch), None) = (cs_chars.next(), cs_chars.next()) {
                    palette
                        .get(&ch)
                        .copied()
                        .unwrap_or([0, 0, 0, default_alpha])
                } else {
                    parse_rgba_hex(cs).unwrap_or([180, 180, 180, default_alpha])
                };
                row.push(col);
            }
            if !row.is_empty() {
                rows.push(row);
            }
        }
    }

    if rows.is_empty() {
        return Err("Face contained no readable pixel rows".into());
    }

    let src_h = rows.len();
    let mut out = [0u8; 256];
    for y in 0..8usize {
        let sy = (y * src_h / 8).min(src_h - 1);
        let row = &rows[sy];
        let src_w = row.len().max(1);
        for x in 0..8usize {
            let sx = (x * src_w / 8).min(src_w - 1);
            let mut px = row[sx];
            if default_alpha == 255 && px[3] < 128 {
                px = [32, 32, 36, 255];
            }
            let o = (y * 8 + x) * 4;
            out[o..o + 4].copy_from_slice(&px);
        }
    }
    Ok(out)
}

/// Compute compact 6×`u64` opaque pixel bitmasks for `hat_faces` (bit `y * 8 + x` == 1 iff `alpha >= 128`).
pub fn compute_hat_masks(hat_faces: &[[u8; 256]; 6]) -> [u64; 6] {
    let mut masks = [0u64; 6];
    for fi in 0..6 {
        let mut m = 0u64;
        for i in 0..64 {
            if hat_faces[fi][i * 4 + 3] >= 128 {
                m |= 1u64 << i;
            }
        }
        masks[fi] = m;
    }
    masks
}

/// Upscale an 8×8 RGBA face (`256` bytes) into a crisp 2× nearest-neighbor 16×16 RGBA tile (`1024` bytes).
pub fn face_8x8_to_tile_16x16(face_8x8: &[u8; 256]) -> [u8; 1024] {
    let mut tile = [0u8; 1024];
    for y in 0..16usize {
        let sy = y / 2;
        for x in 0..16usize {
            let sx = x / 2;
            let si = (sy * 8 + sx) * 4;
            let di = (y * 16 + x) * 4;
            tile[di..di + 4].copy_from_slice(&face_8x8[si..si + 4]);
        }
    }
    tile
}

/// Compute mean RGB over opaque pixels across all 6 faces.
pub fn compute_avg_rgb(faces: &[[u8; 256]; 6]) -> [u8; 3] {
    let (mut r, mut g, mut b, mut n) = (0u64, 0u64, 0u64, 0u64);
    for f in faces {
        for i in 0..64 {
            let a = f[i * 4 + 3];
            if a >= 128 {
                r += f[i * 4] as u64;
                g += f[i * 4 + 1] as u64;
                b += f[i * 4 + 2] as u64;
                n += 1;
            }
        }
    }
    match (r.checked_div(n), g.checked_div(n), b.checked_div(n)) {
        (Some(rv), Some(gv), Some(bv)) => [rv as u8, gv as u8, bv as u8],
        _ => [180, 150, 120],
    }
}

/// Encode 6 base faces (+ optional 6 hat overlay faces) into an authentic official **64×64 Minecraft Skin PNG**!
/// Official Mojang 64×64 skin head UV layout:
/// - Base Head: Top=(8,0), Bottom=(16,0), Right=(0,8), Front=(8,8), Left=(16,8), Back=(24,8)
/// - Hat Layer: Top=(40,0), Bottom=(48,0), Right=(32,8), Front=(40,8), Left=(48,8), Back=(56,8)
pub fn encode_mc_skin_png_64x64(
    faces: &[[u8; 256]; 6],
    hat_faces: Option<&[[u8; 256]; 6]>,
) -> Result<Vec<u8>, String> {
    let mut img: ImageBuffer<Rgba<u8>, Vec<u8>> =
        ImageBuffer::from_pixel(64, 64, Rgba([0, 0, 0, 0]));
    let coords: [(u32, u32); 6] = [
        (8, 0),  // HEAD_TOP
        (16, 0), // HEAD_BOTTOM
        (8, 8),  // HEAD_FRONT
        (24, 8), // HEAD_BACK
        (16, 8), // HEAD_LEFT
        (0, 8),  // HEAD_RIGHT
    ];
    for (fi, &(ox, oy)) in coords.iter().enumerate() {
        let f = &faces[fi];
        for y in 0..8u32 {
            for x in 0..8u32 {
                let i = ((y * 8 + x) * 4) as usize;
                img.put_pixel(ox + x, oy + y, Rgba([f[i], f[i + 1], f[i + 2], f[i + 3]]));
            }
        }
    }
    if let Some(hats) = hat_faces {
        for (fi, &(ox, oy)) in coords.iter().enumerate() {
            let f = &hats[fi];
            for y in 0..8u32 {
                for x in 0..8u32 {
                    let i = ((y * 8 + x) * 4) as usize;
                    img.put_pixel(
                        ox + 32 + x,
                        oy + y,
                        Rgba([f[i], f[i + 1], f[i + 2], f[i + 3]]),
                    );
                }
            }
        }
    }
    let mut bytes = Vec::new();
    img.write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
        .map_err(|e| format!("Failed to encode 64x64 Minecraft skin PNG: {}", e))?;
    Ok(bytes)
}

/// 6 base faces plus optional 6 hat overlay faces extracted from a Minecraft skin PNG.
pub type DecodedSkinFaces = ([[u8; 256]; 6], Option<[[u8; 256]; 6]>);

/// Extract 6 base faces (+ optional 6 hat overlay faces if non-empty) from an official 64×64 or 64×32 Minecraft skin PNG!
pub fn decode_mc_skin_png(png_bytes: &[u8]) -> Result<DecodedSkinFaces, String> {
    let dyn_img = crate::io_guard::decode_image_skin(png_bytes)
        .map_err(|e| format!("Failed to decode skin PNG: {}", e))?;
    let rgba = dyn_img.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w < 32 || h < 16 {
        return Err(format!(
            "Skin PNG must be at least 64×32 (or 32×16 head strip), got {}×{}",
            w, h
        ));
    }
    let coords: [(u32, u32); 6] = [
        (8, 0),  // HEAD_TOP
        (16, 0), // HEAD_BOTTOM
        (8, 8),  // HEAD_FRONT
        (24, 8), // HEAD_BACK
        (16, 8), // HEAD_LEFT
        (0, 8),  // HEAD_RIGHT
    ];
    let mut faces = [[0u8; 256]; 6];
    for (fi, &(ox, oy)) in coords.iter().enumerate() {
        for y in 0..8u32 {
            for x in 0..8u32 {
                let p = rgba.get_pixel((ox + x).min(w - 1), (oy + y).min(h - 1)).0;
                let i = ((y * 8 + x) * 4) as usize;
                faces[fi][i..i + 4].copy_from_slice(&[p[0], p[1], p[2], 255]);
            }
        }
    }
    let mut has_hat = false;
    let mut hats = [[0u8; 256]; 6];
    if w >= 64 {
        for (fi, &(ox, oy)) in coords.iter().enumerate() {
            for y in 0..8u32 {
                for x in 0..8u32 {
                    let p = rgba
                        .get_pixel((ox + 32 + x).min(w - 1), (oy + y).min(h - 1))
                        .0;
                    if p[3] >= 128 {
                        has_hat = true;
                    }
                    let i = ((y * 8 + x) * 4) as usize;
                    hats[fi][i..i + 4].copy_from_slice(&p);
                }
            }
        }
    }
    Ok((faces, if has_hat { Some(hats) } else { None }))
}

impl CustomHeadDef {
    pub fn decode_faces(&self) -> Result<[[u8; 256]; 6], String> {
        let mut out = [[0u8; 256]; 6];
        for (i, face) in out.iter_mut().enumerate() {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(&self.faces_b64[i])
                .map_err(|e| format!("Invalid base64 on head '{}' face {}: {}", self.id, i, e))?;
            if bytes.len() != 256 {
                return Err(format!(
                    "Head '{}' face {} expected 256 bytes, got {}",
                    self.id,
                    i,
                    bytes.len()
                ));
            }
            face.copy_from_slice(&bytes);
        }
        Ok(out)
    }

    pub fn decode_hat_faces(&self) -> Option<[[u8; 256]; 6]> {
        let arr = self.hat_faces_b64.as_ref()?;
        let mut out = [[0u8; 256]; 6];
        for i in 0..6 {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(&arr[i])
                .ok()?;
            if bytes.len() != 256 {
                return None;
            }
            out[i].copy_from_slice(&bytes);
        }
        Some(out)
    }
}

pub struct RawHeadSpec {
    pub id: String,
    pub name: String,
    pub category: String,
    pub material: String,
    pub emissive: bool,
    pub faces: [[u8; 256]; 6],
    pub hat_faces: Option<[[u8; 256]; 6]>,
    pub texture_value: Option<String>,
    pub texture_url: Option<String>,
    pub player_name: Option<String>,
}

impl CustomHeadDef {
    pub fn from_raw_faces(spec: RawHeadSpec) -> Self {
        let RawHeadSpec {
            id,
            name,
            category,
            material,
            emissive,
            faces,
            hat_faces,
            texture_value,
            texture_url,
            player_name,
        } = spec;
        let id = sanitize_head_id(&id);
        let strip_ctl = |s: String| -> String {
            s.chars()
                .map(|c| {
                    if matches!(c, '\r' | '\n' | '\t') {
                        ' '
                    } else {
                        c
                    }
                })
                .filter(|c| !c.is_control())
                .collect::<String>()
                .trim()
                .to_string()
        };
        let name = strip_ctl(name);
        let category = strip_ctl(category);
        let material = strip_ctl(material);
        let player_name = player_name
            .map(|p| {
                p.chars()
                    .filter(|&c| c.is_ascii_alphanumeric() || c == '_')
                    .take(32)
                    .collect::<String>()
            })
            .filter(|s| !s.is_empty());
        let texture_url = texture_url
            .map(strip_ctl)
            .filter(|u| !u.is_empty() && !u.contains('"') && !u.contains('\\'));
        let avg_rgb = compute_avg_rgb(&faces);
        let faces_b64 =
            std::array::from_fn(|i| base64::engine::general_purpose::STANDARD.encode(faces[i]));
        let hat_faces_b64 = hat_faces.map(|hf| {
            std::array::from_fn(|i| base64::engine::general_purpose::STANDARD.encode(hf[i]))
        });

        // If `texture_url` was provided without `texture_value`, construct authentic Mojang base64 JSON payload!
        let eff_tex_val = texture_value.or_else(|| {
            texture_url.as_ref().map(|url| {
                let payload = json!({
                    "textures": { "SKIN": { "url": url } }
                });
                base64::engine::general_purpose::STANDARD.encode(payload.to_string().as_bytes())
            })
        });
        let uuid_seed = format!(
            "ouranix_head:{}:{}:{}",
            id,
            eff_tex_val.as_deref().unwrap_or(""),
            player_name.as_deref().unwrap_or("")
        );
        Self {
            id,
            name,
            category,
            material,
            emissive,
            faces_b64,
            hat_faces_b64,
            texture_value: eff_tex_val,
            texture_url,
            player_name,
            uuid: deterministic_head_uuid(&uuid_seed),
            skin_png_path: None,
            avg_rgb,
        }
    }

    pub fn to_skull_profile(&self) -> SkullProfileData {
        let tex_val = self.texture_value.clone().or_else(|| {
            let stub = json!({
                "ouranix_custom_head": self.id,
                "name": self.name,
                "skin_png": self.skin_png_path.as_deref().unwrap_or(""),
                "textures": {
                    "SKIN": {
                        "url": self.texture_url.as_deref().unwrap_or("https://textures.minecraft.net/texture/ouranix_local_head")
                    }
                }
            });
            Some(base64::engine::general_purpose::STANDARD.encode(stub.to_string().as_bytes()))
        });
        SkullProfileData {
            head_id: self.id.clone(),
            player_name: self.player_name.clone().or_else(|| {
                Some(format!(
                    "Ouranix_{}",
                    self.id.chars().take(8).collect::<String>()
                ))
            }),
            texture_value: tex_val,
            texture_url: self.texture_url.clone(),
            uuid: self.uuid,
            skin_png_path: self.skin_png_path.clone(),
            note_block_sound: None,
        }
    }
}

/// Greedy 2D rectangle merger on an 8×8 bitmask (`u64`), returning compact `(x0, y0, x1, y1)` rects!
fn greedy_merge_8x8(mask: u64) -> Vec<(usize, usize, usize, usize)> {
    let mut rem = mask;
    let mut rects = Vec::new();
    for y in 0..8usize {
        for x in 0..8usize {
            let bit = 1u64 << (y * 8 + x);
            if (rem & bit) == 0 {
                continue;
            }
            let mut x1 = x + 1;
            while x1 < 8 && (rem & (1u64 << (y * 8 + x1))) != 0 {
                x1 += 1;
            }
            let mut y1 = y + 1;
            'grow_y: while y1 < 8 {
                for cx in x..x1 {
                    if (rem & (1u64 << (y1 * 8 + cx))) == 0 {
                        break 'grow_y;
                    }
                }
                y1 += 1;
            }
            for cy in y..y1 {
                for cx in x..x1 {
                    rem &= !(1u64 << (cy * 8 + cx));
                }
            }
            rects.push((x, y, x1, y1));
        }
    }
    rects
}

/// Build an exact 3D `BakedBlockModel` for a floor `player_head` (`rotation=0..15`, exact 22.5° Y-rotation!)
/// or wall `player_wall_head` (`facing=north|south|east|west`) with 6 custom per-face tiles AND
/// **TRUE SOLID 3D EXTRUDED HAT RELIEF PRISMS** (with beveled side walls so raised ears, frames, lids,
/// ribbons, and crests have physical depth instead of paper-thin floating planes!).
pub fn build_custom_head_baked_model(
    is_wall: bool,
    rotation: u8, // 0..15 for floor head (0 = facing South +Z, 4 = West -X, 8 = North -Z, 12 = East +X)
    wall_facing: u8, // 0 = north (-Z), 1 = south (+Z), 2 = east (+X), 3 = west (-X)
    face_tiles: [u16; 6],
    hat_tiles: Option<[u16; 6]>,
    hat_masks: Option<[u64; 6]>,
) -> Arc<BakedBlockModel> {
    const UV_EPS: f32 = 0.004;
    let mk_face_uv = |tile: u16, u0: f32, v0: f32, u1: f32, v1: f32| -> BakedFace {
        let eu0 = (u0 + UV_EPS).min(u1 - 0.001).clamp(0.0, 1.0);
        let eu1 = (u1 - UV_EPS).max(u0 + 0.001).clamp(0.0, 1.0);
        let ev0 = (v0 + UV_EPS).min(v1 - 0.001).clamp(0.0, 1.0);
        let ev1 = (v1 - UV_EPS).max(v0 + 0.001).clamp(0.0, 1.0);
        BakedFace {
            present: true,
            tile,
            uv: [eu0, ev0, eu1, ev1],
            uv_rot: 0,
            tint: false,
            cullface: 255,
        }
    };
    let mk_face = |tile: u16| -> BakedFace { mk_face_uv(tile, 0.0, 0.0, 1.0, 1.0) };

    let base_faces_canon = |tiles: [u16; 6]| -> [BakedFace; 6] {
        let mut arr = [BakedFace::default(); 6];
        arr[FACE_UP] = mk_face(tiles[HEAD_TOP]);
        arr[FACE_DOWN] = mk_face(tiles[HEAD_BOTTOM]);
        arr[FACE_SOUTH] = mk_face(tiles[HEAD_FRONT]);
        arr[FACE_NORTH] = mk_face(tiles[HEAD_BACK]);
        arr[FACE_EAST] = mk_face(tiles[HEAD_LEFT]);
        arr[FACE_WEST] = mk_face(tiles[HEAD_RIGHT]);
        arr
    };

    let make_rotated_box = |bmin: [f32; 3],
                            bmax: [f32; 3],
                            pivot: [f32; 3],
                            angle_rad: f32,
                            shift: [f32; 3],
                            faces: [BakedFace; 6]|
     -> BakedBox {
        let shifted = shift[0].abs() > 1e-5 || shift[1].abs() > 1e-5 || shift[2].abs() > 1e-5;
        if angle_rad.abs() < 1e-4 && !shifted {
            BakedBox {
                bmin,
                bmax,
                has_rot: false,
                rot: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                trans: [0.0, 0.0, 0.0],
                faces,
            }
        } else {
            let c = angle_rad.cos();
            let s = angle_rad.sin();
            let rot = [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]];
            let tx = pivot[0] - (rot[0][0] * pivot[0] + rot[0][2] * pivot[2]) + shift[0];
            let ty = shift[1];
            let tz = pivot[2] - (rot[2][0] * pivot[0] + rot[2][2] * pivot[2]) + shift[2];
            BakedBox {
                bmin,
                bmax,
                has_rot: true,
                rot,
                trans: [tx, ty, tz],
                faces,
            }
        }
    };

    let (angle_rad, pivot, shift, base_y0, base_y1) = if !is_wall {
        let angle_deg = -(rotation as f32) * 22.5;
        (
            angle_deg.to_radians(),
            [0.5, 0.25, 0.5],
            [0.0, 0.0, 0.0],
            0.0f32,
            0.5f32,
        )
    } else {
        let (angle_deg, sh) = match wall_facing {
            0 => (180.0f32, [0.0, 0.0, 0.25]), // facing=north (-Z), attached to +Z wall
            1 => (0.0f32, [0.0, 0.0, -0.25]),  // facing=south (+Z), attached to -Z wall
            2 => (90.0f32, [-0.25, 0.0, 0.0]), // facing=east (+X), attached to -X wall
            _ => (-90.0f32, [0.25, 0.0, 0.0]), // facing=west (-X), attached to +X wall
        };
        (
            angle_deg.to_radians(),
            [0.5, 0.5, 0.5],
            sh,
            0.25f32,
            0.75f32,
        )
    };

    let mut boxes: Vec<BakedBox> = Vec::with_capacity(24);
    // 1. Inner 0.5³ core head cube
    boxes.push(make_rotated_box(
        [0.25, base_y0, 0.25],
        [0.75, base_y1, 0.75],
        pivot,
        angle_rad,
        shift,
        base_faces_canon(face_tiles),
    ));

    // 2. True Solid 3D Extruded Hat Relief Prisms (greedy-merged per face with beveled edge walls!)
    if let Some(ht) = hat_tiles {
        let masks_opt = hat_masks.filter(|m| m.iter().any(|&v| v != 0));
        if let Some(masks) = masks_opt {
            const PX: f32 = 0.5 / 8.0; // 0.0625 block per head texel
            const EXTRUDE: f32 = 0.03125; // authentic 0.5-texel Mojang hat relief thickness!
            const STEP_UV: f32 = 1.0 / 8.0;
            const EDGE_STRIP: f32 = 0.45 / 8.0;

            let mut relief_boxes: Vec<BakedBox> = Vec::new();
            let mut overflow = false;

            for fi in 0..6usize {
                if masks[fi] == 0 {
                    continue;
                }
                // On floor heads don't protrude underneath y=0; on wall heads don't protrude into backing wall (-Z)!
                if !is_wall && fi == HEAD_BOTTOM {
                    continue;
                }
                if is_wall && fi == HEAD_BACK {
                    continue;
                }
                let tile = ht[fi];
                let rects = greedy_merge_8x8(masks[fi]);
                if relief_boxes.len() + rects.len() >= MAX_BAKED_BOXES_PER_BLOCK - 2 {
                    overflow = true;
                    break;
                }

                for (rx0, ry0, rx1, ry1) in rects {
                    let u0 = rx0 as f32 * STEP_UV;
                    let v0 = ry0 as f32 * STEP_UV;
                    let u1 = rx1 as f32 * STEP_UV;
                    let v1 = ry1 as f32 * STEP_UV;
                    let mut faces = [BakedFace::default(); 6];

                    let (bmin, bmax) = match fi {
                        HEAD_FRONT => {
                            // Outer FACE_SOUTH (+Z); s -> +X, t -> -Y
                            let x0 = 0.25 + rx0 as f32 * PX;
                            let x1 = 0.25 + rx1 as f32 * PX;
                            let y1 = base_y1 - ry0 as f32 * PX;
                            let y0 = base_y1 - ry1 as f32 * PX;
                            faces[FACE_SOUTH] = mk_face_uv(tile, u0, v0, u1, v1);
                            faces[FACE_UP] = mk_face_uv(tile, u0, v0, u1, v0 + EDGE_STRIP);
                            faces[FACE_DOWN] = mk_face_uv(tile, u0, v1 - EDGE_STRIP, u1, v1);
                            faces[FACE_WEST] = mk_face_uv(tile, u0, v0, u0 + EDGE_STRIP, v1);
                            faces[FACE_EAST] = mk_face_uv(tile, u1 - EDGE_STRIP, v0, u1, v1);
                            ([x0, y0, 0.75], [x1, y1, 0.75 + EXTRUDE])
                        }
                        HEAD_BACK => {
                            // Outer FACE_NORTH (-Z); s -> -X, t -> -Y
                            let x1 = 0.75 - rx0 as f32 * PX;
                            let x0 = 0.75 - rx1 as f32 * PX;
                            let y1 = base_y1 - ry0 as f32 * PX;
                            let y0 = base_y1 - ry1 as f32 * PX;
                            faces[FACE_NORTH] = mk_face_uv(tile, u0, v0, u1, v1);
                            faces[FACE_UP] = mk_face_uv(tile, u0, v0, u1, v0 + EDGE_STRIP);
                            faces[FACE_DOWN] = mk_face_uv(tile, u0, v1 - EDGE_STRIP, u1, v1);
                            faces[FACE_EAST] = mk_face_uv(tile, u0, v0, u0 + EDGE_STRIP, v1);
                            faces[FACE_WEST] = mk_face_uv(tile, u1 - EDGE_STRIP, v0, u1, v1);
                            ([x0, y0, 0.25 - EXTRUDE], [x1, y1, 0.25])
                        }
                        HEAD_LEFT => {
                            // Outer FACE_EAST (+X); s -> -Z, t -> -Y
                            let z1 = 0.75 - rx0 as f32 * PX;
                            let z0 = 0.75 - rx1 as f32 * PX;
                            let y1 = base_y1 - ry0 as f32 * PX;
                            let y0 = base_y1 - ry1 as f32 * PX;
                            faces[FACE_EAST] = mk_face_uv(tile, u0, v0, u1, v1);
                            faces[FACE_UP] = mk_face_uv(tile, u0, v0, u1, v0 + EDGE_STRIP);
                            faces[FACE_DOWN] = mk_face_uv(tile, u0, v1 - EDGE_STRIP, u1, v1);
                            faces[FACE_SOUTH] = mk_face_uv(tile, u0, v0, u0 + EDGE_STRIP, v1);
                            faces[FACE_NORTH] = mk_face_uv(tile, u1 - EDGE_STRIP, v0, u1, v1);
                            ([0.75, y0, z0], [0.75 + EXTRUDE, y1, z1])
                        }
                        HEAD_RIGHT => {
                            // Outer FACE_WEST (-X); s -> +Z, t -> -Y
                            let z0 = 0.25 + rx0 as f32 * PX;
                            let z1 = 0.25 + rx1 as f32 * PX;
                            let y1 = base_y1 - ry0 as f32 * PX;
                            let y0 = base_y1 - ry1 as f32 * PX;
                            faces[FACE_WEST] = mk_face_uv(tile, u0, v0, u1, v1);
                            faces[FACE_UP] = mk_face_uv(tile, u0, v0, u1, v0 + EDGE_STRIP);
                            faces[FACE_DOWN] = mk_face_uv(tile, u0, v1 - EDGE_STRIP, u1, v1);
                            faces[FACE_NORTH] = mk_face_uv(tile, u0, v0, u0 + EDGE_STRIP, v1);
                            faces[FACE_SOUTH] = mk_face_uv(tile, u1 - EDGE_STRIP, v0, u1, v1);
                            ([0.25 - EXTRUDE, y0, z0], [0.25, y1, z1])
                        }
                        HEAD_TOP => {
                            // Outer FACE_UP (+Y); s -> +X, t -> +Z
                            let x0 = 0.25 + rx0 as f32 * PX;
                            let x1 = 0.25 + rx1 as f32 * PX;
                            let z0 = 0.25 + ry0 as f32 * PX;
                            let z1 = 0.25 + ry1 as f32 * PX;
                            faces[FACE_UP] = mk_face_uv(tile, u0, v0, u1, v1);
                            faces[FACE_NORTH] = mk_face_uv(tile, u0, v0, u1, v0 + EDGE_STRIP);
                            faces[FACE_SOUTH] = mk_face_uv(tile, u0, v1 - EDGE_STRIP, u1, v1);
                            faces[FACE_WEST] = mk_face_uv(tile, u0, v0, u0 + EDGE_STRIP, v1);
                            faces[FACE_EAST] = mk_face_uv(tile, u1 - EDGE_STRIP, v0, u1, v1);
                            ([x0, base_y1, z0], [x1, base_y1 + EXTRUDE, z1])
                        }
                        _ => {
                            // HEAD_BOTTOM (-Y, wall heads only)
                            let x0 = 0.25 + rx0 as f32 * PX;
                            let x1 = 0.25 + rx1 as f32 * PX;
                            let z1 = 0.75 - ry0 as f32 * PX;
                            let z0 = 0.75 - ry1 as f32 * PX;
                            faces[FACE_DOWN] = mk_face_uv(tile, u0, v0, u1, v1);
                            faces[FACE_SOUTH] = mk_face_uv(tile, u0, v0, u1, v0 + EDGE_STRIP);
                            faces[FACE_NORTH] = mk_face_uv(tile, u0, v1 - EDGE_STRIP, u1, v1);
                            faces[FACE_WEST] = mk_face_uv(tile, u0, v0, u0 + EDGE_STRIP, v1);
                            faces[FACE_EAST] = mk_face_uv(tile, u1 - EDGE_STRIP, v0, u1, v1);
                            ([x0, base_y0 - EXTRUDE, z0], [x1, base_y0, z1])
                        }
                    };
                    relief_boxes.push(make_rotated_box(bmin, bmax, pivot, angle_rad, shift, faces));
                }
            }

            if !overflow && !relief_boxes.is_empty() {
                boxes.extend(relief_boxes);
            } else {
                // Safe fallback for ultra-checkerboard hat patterns (>94 islands): standard Mojang 0.5625³ outer shell
                let hmin = if is_wall {
                    [0.21875, 0.21875, 0.25]
                } else {
                    [0.21875, 0.0, 0.21875]
                };
                let hmax = if is_wall {
                    [0.78125, 0.78125, 0.78125]
                } else {
                    [0.78125, 0.53125, 0.78125]
                };
                boxes.push(make_rotated_box(
                    hmin,
                    hmax,
                    pivot,
                    angle_rad,
                    shift,
                    base_faces_canon(ht),
                ));
            }
        }
    }

    Arc::new(BakedBlockModel {
        boxes,
        is_opaque_full_cube: false,
        casts_shadow: true,
    })
}

/// Strictly validate an official Mojang skin texture URL (`https://textures.minecraft.net/texture/<hex>`).
pub fn is_valid_mojang_skin_url(url: &str) -> bool {
    let trimmed = url.trim();
    let rest = trimmed
        .strip_prefix("https://textures.minecraft.net/texture/")
        .or_else(|| trimmed.strip_prefix("http://textures.minecraft.net/texture/"));
    let Some(hash) = rest else {
        return false;
    };
    !hash.is_empty()
        && hash.len() <= 128
        && hash != "ouranix_local_head"
        && hash.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Extract an authentic Mojang `textures.SKIN.url` from a base64-encoded Minecraft `texture_value` string.
pub fn extract_skin_url_from_texture_value(tex_val: &str) -> Option<String> {
    let clean = tex_val.trim();
    if clean.is_empty() {
        return None;
    }
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(clean)
        .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(clean))
        .ok()?;
    let v: Value = serde_json::from_slice(&decoded).ok()?;
    let url = v
        .get("textures")
        .and_then(|t| t.get("SKIN"))
        .and_then(|s| s.get("url"))
        .and_then(|u| u.as_str())?
        .trim();
    if is_valid_mojang_skin_url(url) {
        Some(url.to_string())
    } else {
        None
    }
}

/// Download a real 64×64 Minecraft skin PNG from an official validated `textures.minecraft.net/texture/<hex>` URL.
/// Uses the pure-Rust `ureq` + `rustls` (`ring`) HTTP client (zero external `curl` binary dependency)
/// with strict host allowlist validation, 3s connect / 5s global timeouts, and a 512 KiB size cap.
pub fn fetch_mojang_skin_png(url: &str) -> Option<Vec<u8>> {
    if !is_valid_mojang_skin_url(url) {
        return None;
    }
    let https_url = if let Some(rest) = url.trim().strip_prefix("http://") {
        format!("https://{}", rest)
    } else {
        url.trim().to_string()
    };
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let cfg = ureq::Agent::config_builder()
        .timeout_connect(Some(std::time::Duration::from_secs(3)))
        .timeout_global(Some(std::time::Duration::from_secs(5)))
        .max_redirects(2)
        .build();
    let agent: ureq::Agent = cfg.into();
    let resp = agent
        .get(&https_url)
        .header(
            "User-Agent",
            concat!(
                "Ouranix/",
                env!("CARGO_PKG_VERSION"),
                " (+https://github.com/ChthollySeniorious1105/ouranix)"
            ),
        )
        .call()
        .ok()?;
    use std::io::Read;
    let mut out = Vec::new();
    resp.into_body()
        .into_reader()
        .take((512 * 1024 + 1) as u64)
        .read_to_end(&mut out)
        .ok()?;
    if out.len() >= 64 && out.len() <= 512 * 1024 {
        Some(out)
    } else {
        None
    }
}

/// Attempt to rehydrate a missing `CustomHeadDef` for a persisted `SkullProfileData`
/// (from `<library_dir>/custom_heads/<id>.json|.png`, `skin_png_path`, or validated Mojang `texture_url`/`texture_value`).
pub fn try_rehydrate_head_from_skull(
    skull: &SkullProfileData,
    custom_name: Option<&str>,
    library_dir: &Path,
) -> Option<CustomHeadDef> {
    let hid = if !skull.head_id.trim().is_empty() {
        sanitize_head_id(&skull.head_id)
    } else {
        sanitize_head_id(skull.player_name.as_deref()?)
    };
    let dir = library_dir.join("custom_heads");
    let json_p = dir.join(format!("{}.json", hid));
    if json_p.is_file()
        && let Ok(raw) = fs::read_to_string(&json_p)
        && let Ok(def) = serde_json::from_str::<CustomHeadDef>(&raw)
        && !def.id.is_empty()
        && def.decode_faces().is_ok()
    {
        return Some(def);
    }

    let png_bytes: Option<Vec<u8>> = {
        let lib_png = dir.join(format!("{}.png", hid));
        if lib_png.is_file() {
            fs::read(&lib_png).ok()
        } else if let Some(p) = skull
            .skin_png_path
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            let pp = Path::new(p);
            if pp.is_file() {
                fs::read(pp).ok()
            } else {
                None
            }
        } else {
            None
        }
    }
    .or_else(|| {
        let url = skull
            .texture_url
            .as_deref()
            .filter(|u| is_valid_mojang_skin_url(u))
            .map(|s| s.to_string())
            .or_else(|| {
                skull
                    .texture_value
                    .as_deref()
                    .and_then(extract_skin_url_from_texture_value)
            })?;
        fetch_mojang_skin_png(&url)
    });

    let bytes = png_bytes?;
    let (faces, hats) = decode_mc_skin_png(&bytes).ok()?;
    let display_name = custom_name
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string())
        .or_else(|| skull.player_name.clone())
        .unwrap_or_else(|| hid.replace('_', " "));
    Some(CustomHeadDef::from_raw_faces(RawHeadSpec {
        id: hid,
        name: display_name,
        category: "rehydrated".to_string(),
        material: "raw".to_string(),
        emissive: false,
        faces,
        hat_faces: hats,
        texture_value: skull.texture_value.clone(),
        texture_url: skull.texture_url.clone(),
        player_name: skull.player_name.clone(),
    }))
}

/// Parse an AI/user JSON specification into a richly layered `CustomHeadDef`!
/// Zero hardcoded presets — supports:
/// - Bespoke AI-painted `palette` + `faces` (`top`, `bottom`, `front`, `back`, `left`, `right`, `side`, `all`)
///   + 3D extruded `hat_faces` + `material` (`auto|fur|wood|metal|ceramic|stone|glass|fabric|emissive|none`)
///   + `shading` (`craft` [default] | `subtle` | `raw`)
/// - Raw 64×64 / 64×32 Minecraft skin PNG (`skin_png_base64` / `skin_png_path`, defaults to `shading="raw"`)
/// - Authentic HeadDB / Mojang `texture_hash` / `texture_url` / `texture_value` / `player_name`!
pub fn parse_custom_head_from_args(args: &Value) -> Result<CustomHeadDef, String> {
    if args.get("preset").is_some() || args.get("head_preset").is_some() {
        return Err(
            "Built-in custom head presets are intentionally disabled: paint bespoke 2-layer pixel art with `palette` + `faces` + 3D `hat_faces` + `material` (e.g. 'fur'|'wood'|'metal'|'ceramic'|'stone'|'glass'|'fabric'), OR import a 64×64 Minecraft skin PNG / HeadDB `texture_hash` / `texture_value`!"
                .into(),
        );
    }

    let raw_id = args
        .get("head_id")
        .or_else(|| args.get("id"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            args.get("player_name")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
        })
        .or_else(|| {
            args.get("custom_name")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or("custom_head");
    let head_id = sanitize_head_id(raw_id);

    let name = args
        .get("custom_name")
        .or_else(|| args.get("name"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| head_id.replace('_', " "));

    let category = args
        .get("category")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "ai_crafted".to_string());

    let material = args
        .get("material")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "auto".to_string());

    let emissive = args
        .get("emissive")
        .and_then(|v| v.as_bool())
        .unwrap_or_else(|| material == "emissive" || material == "lantern");

    let texture_hash = args
        .get("texture_hash")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let texture_url = args
        .get("texture_url")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            texture_hash
                .as_ref()
                .map(|h| format!("https://textures.minecraft.net/texture/{}", h))
        });

    let texture_value = args
        .get("texture_value")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let player_name = args
        .get("player_name")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let mut imported_skin = args
        .get("skin_png_base64")
        .and_then(|v| v.as_str())
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false)
        || args
            .get("skin_png_path")
            .and_then(|v| v.as_str())
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
    let has_manual_pixels =
        args.get("faces").and_then(|v| v.as_object()).is_some() || args.get("pixels").is_some();

    let resolved_mojang_url = texture_url
        .as_deref()
        .filter(|u| is_valid_mojang_skin_url(u))
        .map(|s| s.to_string())
        .or_else(|| {
            texture_value
                .as_deref()
                .and_then(extract_skin_url_from_texture_value)
        });

    // Start from imported 64×64 skin PNG, Mojang texture URL, OR clean neutral canvas
    let (mut faces, mut hat_faces): ([[u8; 256]; 6], Option<[[u8; 256]; 6]>) = if let Some(b64) =
        args.get("skin_png_base64")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
    {
        let clean_b64 = b64.trim().split(',').next_back().unwrap_or(b64.trim());
        let raw = base64::engine::general_purpose::STANDARD
            .decode(clean_b64)
            .map_err(|e| format!("Invalid skin_png_base64: {}", e))?;
        decode_mc_skin_png(&raw)?
    } else if let Some(p) = args
        .get("skin_png_path")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
    {
        let raw =
            fs::read(p).map_err(|e| format!("Failed to read skin_png_path '{}': {}", p, e))?;
        decode_mc_skin_png(&raw)?
    } else if !has_manual_pixels {
        if let Some(raw) = resolved_mojang_url
            .as_deref()
            .and_then(fetch_mojang_skin_png)
        {
            if let Ok(decoded) = decode_mc_skin_png(&raw) {
                imported_skin = true;
                decoded
            } else {
                let fill_col = args
                    .get("color")
                    .and_then(|v| v.as_str())
                    .and_then(parse_rgba_hex)
                    .unwrap_or([186, 158, 128, 255]);
                let mut f = [[0u8; 256]; 6];
                for face in &mut f {
                    for px in face.as_chunks_mut::<4>().0 {
                        px.copy_from_slice(&[fill_col[0], fill_col[1], fill_col[2], 255]);
                    }
                }
                (f, None)
            }
        } else {
            let fill_col = args
                .get("color")
                .and_then(|v| v.as_str())
                .and_then(parse_rgba_hex)
                .unwrap_or([186, 158, 128, 255]);
            let mut f = [[0u8; 256]; 6];
            for face in &mut f {
                for px in face.as_chunks_mut::<4>().0 {
                    px.copy_from_slice(&[fill_col[0], fill_col[1], fill_col[2], 255]);
                }
            }
            (f, None)
        }
    } else {
        let fill_col = args
            .get("color")
            .and_then(|v| v.as_str())
            .and_then(parse_rgba_hex)
            .unwrap_or([186, 158, 128, 255]);
        let mut f = [[0u8; 256]; 6];
        for face in &mut f {
            for px in face.as_chunks_mut::<4>().0 {
                px.copy_from_slice(&[fill_col[0], fill_col[1], fill_col[2], 255]);
            }
        }
        (f, None)
    };

    // Parse ASCII color palette if provided
    let mut pal: HashMap<char, [u8; 4]> = HashMap::new();
    if let Some(pobj) = args.get("palette").and_then(|v| v.as_object()) {
        for (k, v) in pobj {
            if let (Some(ch), Some(vs)) = (k.chars().next(), v.as_str())
                && let Some(rgba) = parse_rgba_hex(vs)
            {
                pal.insert(ch, rgba);
            }
        }
    }

    let mut ai_painted_faces = false;
    if let Some(fobj) = args.get("faces").and_then(|v| v.as_object()) {
        ai_painted_faces = true;
        if let Some(all_v) = fobj.get("all") {
            let f = parse_face_value(all_v, &pal, 255)?;
            faces.fill(f);
        }
        if let Some(side_v) = fobj.get("side").or_else(|| fobj.get("sides")) {
            let f = parse_face_value(side_v, &pal, 255)?;
            faces[HEAD_FRONT] = f;
            faces[HEAD_BACK] = f;
            faces[HEAD_LEFT] = f;
            faces[HEAD_RIGHT] = f;
        }
        for &(k, idx_f) in &[
            ("top", HEAD_TOP),
            ("bottom", HEAD_BOTTOM),
            ("front", HEAD_FRONT),
            ("back", HEAD_BACK),
            ("left", HEAD_LEFT),
            ("right", HEAD_RIGHT),
        ] {
            if let Some(fv) = fobj.get(k) {
                faces[idx_f] = parse_face_value(fv, &pal, 255)?;
            }
        }
        let has_front = fobj.contains_key("front");
        let has_other_sides = fobj.contains_key("side")
            || fobj.contains_key("sides")
            || fobj.contains_key("back")
            || fobj.contains_key("left")
            || fobj.contains_key("right")
            || fobj.contains_key("all")
            || imported_skin;
        if has_front && !has_other_sides {
            let edge_px = [
                faces[HEAD_FRONT][0],
                faces[HEAD_FRONT][1],
                faces[HEAD_FRONT][2],
                255,
            ];
            for fi in [HEAD_BACK, HEAD_LEFT, HEAD_RIGHT, HEAD_TOP, HEAD_BOTTOM] {
                if (fi == HEAD_TOP && fobj.contains_key("top"))
                    || (fi == HEAD_BOTTOM && fobj.contains_key("bottom"))
                {
                    continue;
                }
                for i in 0..64 {
                    faces[fi][i * 4..i * 4 + 4].copy_from_slice(&edge_px);
                }
            }
        }
    } else if let Some(px_v) = args.get("pixels") {
        ai_painted_faces = true;
        let f = parse_face_value(px_v, &pal, 255)?;
        faces.fill(f);
    }

    // Optional outer 3D extruded hat layer (`hat_faces` with transparent cutout pixels!)
    if let Some(hobj) = args.get("hat_faces").and_then(|v| v.as_object()) {
        ai_painted_faces = true;
        let mut hf = hat_faces.unwrap_or([[0u8; 256]; 6]);
        if let Some(all_v) = hobj.get("all") {
            let f = parse_face_value(all_v, &pal, 0)?;
            hf.fill(f);
        }
        if let Some(side_v) = hobj.get("side").or_else(|| hobj.get("sides")) {
            let f = parse_face_value(side_v, &pal, 0)?;
            hf[HEAD_FRONT] = f;
            hf[HEAD_BACK] = f;
            hf[HEAD_LEFT] = f;
            hf[HEAD_RIGHT] = f;
        }
        for &(k, idx_f) in &[
            ("top", HEAD_TOP),
            ("bottom", HEAD_BOTTOM),
            ("front", HEAD_FRONT),
            ("back", HEAD_BACK),
            ("left", HEAD_LEFT),
            ("right", HEAD_RIGHT),
        ] {
            if let Some(fv) = hobj.get(k) {
                hf[idx_f] = parse_face_value(fv, &pal, 0)?;
            }
        }
        hat_faces = Some(hf);
    }

    // Apply master-artist Hue-Shifted Depth & Micro-Shading Pass (default `"craft"` for AI-painted heads,
    // `"raw"` when importing pre-shaded external 64×64 Minecraft skin PNGs!).
    let shading_mode = args
        .get("shading")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_lowercase())
        .unwrap_or_else(|| {
            if imported_skin && !ai_painted_faces {
                "raw".to_string()
            } else {
                "craft".to_string()
            }
        });
    let shade_intensity = match shading_mode.as_str() {
        "raw" | "none" | "off" | "flat" => 0.0,
        "subtle" | "soft" | "light" => 0.55,
        "strong" | "deep" | "dramatic" => 1.30,
        _ => 1.0,
    };
    if shade_intensity > 0.0 {
        apply_minecraft_heads_craft_shading(
            &mut faces,
            &mut hat_faces,
            &material,
            emissive,
            shade_intensity,
            &head_id,
        );
    }

    Ok(CustomHeadDef::from_raw_faces(RawHeadSpec {
        id: head_id,
        name,
        category,
        material,
        emissive,
        faces,
        hat_faces,
        texture_value,
        texture_url,
        player_name,
    }))
}

/// Save a `CustomHeadDef` + its official 64×64 Minecraft Skin PNG into `<library_dir>/custom_heads/`.
pub fn save_custom_head_to_disk(
    def: &mut CustomHeadDef,
    library_dir: &Path,
) -> Result<(String, String), String> {
    let dir = library_dir.join("custom_heads");
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create custom_heads dir: {}", e))?;
    let faces = def.decode_faces()?;
    let hats = def.decode_hat_faces();
    let png_bytes = encode_mc_skin_png_64x64(&faces, hats.as_ref())?;
    let png_path = dir.join(format!("{}.png", def.id));
    fs::write(&png_path, &png_bytes).map_err(|e| format!("Failed to write skin PNG: {}", e))?;
    let png_str = png_path.to_string_lossy().to_string();
    def.skin_png_path = Some(png_str.clone());

    let json_path = dir.join(format!("{}.json", def.id));
    let json_txt = serde_json::to_string_pretty(def).map_err(|e| e.to_string())?;
    fs::write(&json_path, json_txt).map_err(|e| format!("Failed to write head JSON: {}", e))?;
    Ok((png_str, json_path.to_string_lossy().to_string()))
}

/// Load all persisted custom heads from `<library_dir>/custom_heads/*.json` (per-file tolerant!).
pub fn load_persisted_custom_heads(library_dir: &Path) -> Vec<CustomHeadDef> {
    let dir = library_dir.join("custom_heads");
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(&dir) else {
        return out;
    };
    let mut paths: Vec<_> = rd
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))
        .collect();
    paths.sort();
    for p in paths {
        match fs::read_to_string(&p).and_then(|raw| {
            serde_json::from_str::<CustomHeadDef>(&raw)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
        }) {
            Ok(def) if !def.id.is_empty() && def.decode_faces().is_ok() => out.push(def),
            Ok(_) => eprintln!(
                "[ouranix][custom_heads] warning: skipping invalid head file {}",
                p.display()
            ),
            Err(e) => eprintln!(
                "[ouranix][custom_heads] warning: skipping {}: {}",
                p.display(),
                e
            ),
        }
    }
    out
}

/// Render a crisp 320×320 3D preview PNG of a single Custom Head (using Ouranix GPU Vanilla 2× RGSS SSAA + CPU fallback)!
pub fn render_custom_head_preview_png(
    head_id: &str,
    assets_dir: &Path,
    mods: &crate::mods::ModRegistry,
) -> Result<Vec<u8>, String> {
    let mut staging = crate::world::World::new(assets_dir);
    staging.palette.sync_from_mods(mods);
    let floor_id = staging.palette.get_or_insert("smooth_stone_slab[type=top]");
    for x in -1..=1 {
        for z in -1..=1 {
            staging.set_id(x, 0, z, floor_id);
        }
    }
    let spec = format!("minecraft:player_head[rotation=1,ouranix_head={}]", head_id);
    let hid = staging.palette.get_or_insert(&spec);
    staging.set_id(0, 1, 0, hid);

    let cam = [1.45f32, 1.85, 1.75];
    let look_at = [0.5f32, 1.26, 0.5];
    let view = crate::gpu::CameraView::new(cam, look_at, 35.0, [320, 320], 32.0, "day", None);
    if let Some(png) = crate::gpu::gpu_render_camera_png(&staging, &view) {
        return Ok(png);
    }
    Ok(crate::raycast::render_camera_png(&staging, &view))
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::read::GzDecoder;
    use std::io::Read;
    use std::path::PathBuf;

    #[test]
    fn test_presets_disabled_and_hue_shifted_shading_creates_depth() {
        // Hardcoded presets must be rejected cleanly
        let err = parse_custom_head_from_args(&json!({"preset": "plush_cat"}));
        assert!(err.is_err(), "Built-in presets must be disabled!");

        // AI-painted flat orange slab + hat ears -> craft shading creates top/bottom gradient,
        // recessed shadow under hat, and organic fur micro-grain!
        let args = json!({
            "head_id": "layered_cat_test",
            "material": "fur",
            "shading": "craft",
            "palette": {
                "O": "#e07a28",
                "W": "#f8efe2",
                "E": "#c45c18",
                ".": "transparent"
            },
            "faces": {
                "all": "#e07a28",
                "front": [
                    "OOOOOOOO",
                    "OOOOOOOO",
                    "OOWWWWOO",
                    "OOWWWWOO",
                    "OOWWWWOO",
                    "OOWWWWOO",
                    "WWWWWWWW",
                    "WWWWWWWW"
                ]
            },
            "hat_faces": {
                "front": [
                    "EE....EE",
                    "E......E",
                    "........",
                    "........",
                    "........",
                    "........",
                    "........",
                    "........"
                ]
            }
        });
        let def = parse_custom_head_from_args(&args).expect("parse layered head");
        let faces = def.decode_faces().unwrap();
        let hats = def.decode_hat_faces().unwrap();
        let masks = compute_hat_masks(&hats);
        assert_ne!(masks[HEAD_FRONT], 0);

        // Pixel directly beneath hat ear at (0, 2) must be darkened by hat overhang drop-shadow vs unshadowed center (3, 1)!
        let under_ear = px_at(&faces[HEAD_FRONT], 0, 2);
        let top_open = px_at(&faces[HEAD_FRONT], 3, 0);
        let (_, _, lum_under) = rgb_to_hsl(under_ear[0], under_ear[1], under_ear[2]);
        let (_, _, lum_top) = rgb_to_hsl(top_open[0], top_open[1], top_open[2]);
        assert!(
            lum_under < lum_top - 0.08,
            "Expected hat overhang shadow ({:.3}) < sunlit top ({:.3})",
            lum_under,
            lum_top
        );

        // Extruded 3D solid hat geometry produces > 1 box (core cube + greedy-merged extruded ear prisms!)
        let model = build_custom_head_baked_model(false, 2, 0, [10; 6], Some([20; 6]), Some(masks));
        assert!(
            model.boxes.len() >= 3,
            "Expected solid 3D extruded hat prisms (>=3 boxes), got {}",
            model.boxes.len()
        );
    }

    #[test]
    fn test_ai_painted_head_with_extruded_hat_skin_roundtrip_and_multiversion_export() {
        let args = json!({
            "head_id": "Royal Crest Shield",
            "custom_name": "皇家盾徽",
            "material": "metal",
            "shading": "raw",
            "texture_hash": "abc1234567890fedcba",
            "palette": {
                "G": "#e6b830",
                "R": "#b82028",
                "B": "#1f3a6d",
                "W": "#f8f4e8",
                ".": "transparent"
            },
            "faces": {
                "top": "#1f3a6d",
                "bottom": "#1f3a6d",
                "side": [
                    "GGGGGGGG",
                    "GBBBBBBG",
                    "GBWWWWBG",
                    "GBBBBBBG",
                    "GBRRRRBG",
                    "GBRRRRBG",
                    "GBBBBBBG",
                    "GGGGGGGG"
                ],
                "front": [
                    "GGGGGGGG",
                    "GBBWWBBG",
                    "GBWGGWBG",
                    "GRGGGGGG",
                    "GRRWWWRG",
                    "GRRWWWRG",
                    "GRRRRRRG",
                    "GGGGGGGG"
                ]
            },
            "hat_faces": {
                "front": [
                    "G......G",
                    "........",
                    "..G..G..",
                    "........",
                    "........",
                    "........",
                    "........",
                    "G......G"
                ]
            }
        });

        let def = parse_custom_head_from_args(&args).expect("parse painted head");
        assert_eq!(def.id, "royal_crest_shield");
        assert!(def.hat_faces_b64.is_some());
        assert_eq!(
            def.texture_url.as_deref(),
            Some("https://textures.minecraft.net/texture/abc1234567890fedcba")
        );

        let faces = def.decode_faces().unwrap();
        let hats = def.decode_hat_faces().unwrap();
        assert_eq!(&faces[HEAD_FRONT][0..4], &[0xe6, 0xb8, 0x30, 255]);
        assert_eq!(hats[HEAD_FRONT][0..4], [0xe6, 0xb8, 0x30, 255]);
        assert_eq!(hats[HEAD_FRONT][4..8], [0, 0, 0, 0]);

        // Official 64×64 Minecraft Skin PNG roundtrip
        let png = encode_mc_skin_png_64x64(&faces, Some(&hats)).unwrap();
        let (dec_f, dec_h) = decode_mc_skin_png(&png).unwrap();
        assert_eq!(dec_f[HEAD_FRONT][0..4], faces[HEAD_FRONT][0..4]);
        assert!(dec_h.is_some());
        assert_eq!(dec_h.unwrap()[HEAD_FRONT][0..4], [0xe6, 0xb8, 0x30, 255]);

        // Disk persistence + ModRegistry dynamic atlas + Palette 3D BakedBlockModel + CPU render!
        let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp_root = std::env::temp_dir().join(format!(
            "ouranix_v108_head_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let tmp_mods = tmp_root.join("mods");
        let _ = fs::remove_dir_all(&tmp_root);

        let mut reg = crate::mods::ModRegistry::init(assets.clone(), tmp_mods.clone());
        let rh = reg.register_custom_head(def.clone(), true).unwrap();
        assert!(rh.hat_tiles.is_some());
        assert!(rh.hat_masks.is_some());
        assert!(Path::new(rh.def.skin_png_path.as_ref().unwrap()).is_file());

        let reloaded = load_persisted_custom_heads(&tmp_root.join("library"));
        assert_eq!(reloaded.len(), 1);
        assert_eq!(reloaded[0].id, "royal_crest_shield");

        let mut world = crate::world::World::new(&assets);
        world.palette.sync_from_mods(&reg);
        let floor_bid = world
            .palette
            .get_or_insert("minecraft:player_head[rotation=5,ouranix_head=royal_crest_shield]");
        let wall_bid = world.palette.get_or_insert(
            "minecraft:player_wall_head[facing=east,ouranix_head=royal_crest_shield]",
        );
        world.set_id(0, 1, 0, floor_bid);
        world.set_id(1, 2, 0, wall_bid);

        let vis_f = world.palette.vis(floor_bid);
        let vis_w = world.palette.vis(wall_bid);
        assert!(!vis_f.is_full_cube);
        // 1 core box + 6 greedy extruded rivet prisms on front!
        assert_eq!(vis_f.baked_model.as_ref().unwrap().boxes.len(), 7);
        assert!(vis_f.baked_model.as_ref().unwrap().boxes[0].has_rot);
        assert_eq!(vis_w.baked_model.as_ref().unwrap().boxes.len(), 7);

        let png_out = crate::raycast::render_camera_png(
            &world,
            &crate::raycast::CameraView::new(
                [2.2, 2.5, 2.2],
                [0.5, 1.5, 0.5],
                45.0,
                [128, 96],
                24.0,
                "day",
                None,
            ),
        );
        assert!(png_out.starts_with(&[0x89, b'P', b'N', b'G']));

        // Multi-version pure vanilla export check: MC 1.20.1 (`SkullOwner`) & MC 1.21.11 (`profile`), ZERO `ouranix_head` leaked!
        let mut profile = rh.def.to_skull_profile();
        profile.player_name = Some("OuranixCrest".to_string());
        world.set_block_entity(
            0,
            1,
            0,
            crate::world::BlockEntityData {
                kind: "skull".to_string(),
                front_lines: Vec::new(),
                back_lines: Vec::new(),
                text_color: String::new(),
                glowing: false,
                patterns: Vec::new(),
                items: Vec::new(),
                custom_name: Some("皇家盾徽".to_string()),
                skull: Some(profile.clone()),
                align_items_to_bottom: false,
                copycat: None,
                ..Default::default()
            },
        );
        world.set_block_entity(
            1,
            2,
            0,
            crate::world::BlockEntityData {
                kind: "skull".to_string(),
                front_lines: Vec::new(),
                back_lines: Vec::new(),
                text_color: String::new(),
                glowing: false,
                patterns: Vec::new(),
                items: Vec::new(),
                custom_name: None,
                skull: Some(profile.clone()),
                align_items_to_bottom: false,
                copycat: None,
                ..Default::default()
            },
        );

        let exp_dir = tmp_root.join("exports");
        let lit_120 = crate::export_mca::export_litematic_with_version(
            &world,
            None,
            &exp_dir,
            Some("head_120"),
            Some(crate::mc_version::McVersion::V1_20_1),
            Some(6),
        )
        .unwrap();
        let lit_121 = crate::export_mca::export_litematic_with_version(
            &world,
            None,
            &exp_dir,
            Some("head_121"),
            Some(crate::mc_version::McVersion::V1_21_11),
            Some(7),
        )
        .unwrap();
        let schem_121 = crate::export_mca::export_schem_v3(
            &world,
            None,
            &exp_dir,
            Some("head_schem"),
            Some(crate::mc_version::McVersion::V1_21_11),
        )
        .unwrap();

        let gunzip_ascii = |p: &str| -> String {
            let raw = fs::read(p).unwrap();
            let mut dec = GzDecoder::new(&raw[..]);
            let mut buf = Vec::new();
            dec.read_to_end(&mut buf).unwrap();
            String::from_utf8_lossy(&buf).into_owned()
        };

        let s120 = gunzip_ascii(&lit_120.path);
        assert!(s120.contains("SkullOwner"));
        assert!(s120.contains("minecraft:player_head"));
        assert!(!s120.contains("ouranix_head="));

        let s121 = gunzip_ascii(&lit_121.path);
        assert!(s121.contains("profile"));
        assert!(s121.contains("minecraft:player_wall_head"));
        assert!(!s121.contains("ouranix_head="));

        let sschem = gunzip_ascii(&schem_121.path);
        assert!(sschem.contains("minecraft:player_head[rotation=5]"));
        assert!(sschem.contains("minecraft:player_wall_head[facing=east]"));
        assert!(!sschem.contains("ouranix_head="));

        let mut dst_121 = crate::world::World::new(&assets);
        let bytes_121 = fs::read(&lit_121.path).unwrap();
        crate::import_world::import_schematic_bytes(
            &mut dst_121,
            &bytes_121,
            "head_121.litematic",
            &crate::import_world::ImportOptions::default(),
        )
        .unwrap();
        let imported_be = dst_121
            .block_entities
            .get(&(0, 0, 0))
            .expect("imported skull BE 1.21");
        assert_eq!(imported_be.kind, "skull");
        assert_eq!(
            imported_be.skull.as_ref().unwrap().player_name.as_deref(),
            Some("OuranixCrest")
        );

        let mut dst_120 = crate::world::World::new(&assets);
        let bytes_120 = fs::read(&lit_120.path).unwrap();
        crate::import_world::import_schematic_bytes(
            &mut dst_120,
            &bytes_120,
            "head_120.litematic",
            &crate::import_world::ImportOptions::default(),
        )
        .unwrap();
        let imported_be_120 = dst_120
            .block_entities
            .get(&(0, 0, 0))
            .expect("imported skull BE 1.20");
        assert_eq!(
            imported_be_120
                .skull
                .as_ref()
                .unwrap()
                .player_name
                .as_deref(),
            Some("OuranixCrest")
        );

        let _ = fs::remove_dir_all(&tmp_root);
    }

    #[test]
    fn test_adversarial_custom_head_strings_sanitized() {
        let faces = [[200u8; 256]; 6];
        let def = CustomHeadDef::from_raw_faces(RawHeadSpec {
            id: "CON\\..\\evil\nhead".into(),
            name: "Bad\"Head\r\nop @a".into(),
            category: "cat\ninj".into(),
            material: "wood\0".into(),
            emissive: false,
            faces,
            hat_faces: None,
            texture_value: None,
            texture_url: Some("https://textures.minecraft.net/texture/abc\"}\nop @a".into()),
            player_name: Some("Player\"}\nop @a".into()),
        });
        assert!(!def.id.contains('/') && !def.id.contains('\\') && !def.id.contains('\n'));
        assert!(!def.name.contains('\n') && !def.name.contains('\r'));
        assert!(!def.category.contains('\n'));
        assert!(!def.material.contains('\0'));
        assert!(
            def.texture_url.is_none(),
            "URL containing quotes/newlines must be rejected"
        );
        assert_eq!(def.player_name.as_deref(), Some("Playeropa"));
    }
}
