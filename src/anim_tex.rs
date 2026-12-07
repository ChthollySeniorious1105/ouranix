//! Animated Texture Frame Engine (`.png.mcmeta` `animation` + Built-in Vanilla Liquid/Emissive Strips).
//!
//! Powers zero-overhead animated textures across:
//! 1. Ouranix Studio WebGL2 Viewport — serves compact `/api/atlas/animations` manifest + `/assets/atlas_anim_strip.png`
//!    so the client performs surgical `gl.texSubImage2D` only on dirty tiles at MC's 20 TPS tick rhythm (< 0.05 ms).
//! 2. GPU Raytracer 60fps MP4 Studio — updates only dirty tiles in VRAM via `wgpu::Queue::write_buffer` (< 0.02 ms/frame).
//! 3. CPU Raycaster & Offline Captures — updates copy-on-write scratch `Palette` tiles cleanly.

use image::codecs::png::PngEncoder;
use image::{ColorType, ImageBuffer, ImageEncoder, Rgba};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnimFrameStep {
    pub frame_idx: u16,
    pub duration_ticks: u32,
}

/// Decoded raw animation strip prior to final atlas tile slot binding & rescaling.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawAnimStrip {
    pub name: String,
    pub src_tile_px: u32,
    pub interpolate: bool,
    pub schedule: Vec<AnimFrameStep>,
    /// Each frame is `src_tile_px * src_tile_px * 4` RGBA8 bytes.
    pub frames_rgba: Vec<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub struct AnimatedTile {
    pub tile_idx: u16,
    pub name: String,
    pub tile_px: u32,
    pub interpolate: bool,
    pub total_ticks: u32,
    pub schedule: Vec<AnimFrameStep>,
    /// Each frame is `tile_px * tile_px * 4` RGBA8 bytes.
    pub frames_rgba: Vec<Vec<u8>>,
}

impl AnimatedTile {
    /// Sample this animated tile at fractional Minecraft tick (`20.0 * time_sec`).
    /// Returns `(quantized_state_key, rgba_tile)` so callers skip GPU uploads when `key` did not change!
    pub fn sample_at_tick(&self, tick_f: f32) -> (u32, Vec<u8>) {
        if self.frames_rgba.is_empty() || self.schedule.is_empty() {
            return (0, Vec::new());
        }
        let tot = self.total_ticks.max(1) as f32;
        let t_mod = tick_f.rem_euclid(tot);
        let mut acc = 0.0f32;
        let mut step_i = 0usize;
        let mut local_t = 0.0f32;
        for (i, st) in self.schedule.iter().enumerate() {
            let dur = st.duration_ticks.max(1) as f32;
            if t_mod < acc + dur || i + 1 == self.schedule.len() {
                step_i = i;
                local_t = ((t_mod - acc) / dur).clamp(0.0, 0.9999);
                break;
            }
            acc += dur;
        }
        let fa = (self.schedule[step_i].frame_idx as usize).min(self.frames_rgba.len() - 1);
        let next_step = (step_i + 1) % self.schedule.len();
        let fb = (self.schedule[next_step].frame_idx as usize).min(self.frames_rgba.len() - 1);

        if !self.interpolate || fa == fb {
            return ((step_i as u32) << 3, self.frames_rgba[fa].clone());
        }
        // Quantize crossfade into 4 smooth sub-steps (0.00, 0.25, 0.50, 0.75) for silky 60fps MP4 & minimal dirty writes
        let q = ((local_t * 4.0).floor() as u32).min(3);
        let key = ((step_i as u32) << 3) | q;
        if q == 0 {
            return (key, self.frames_rgba[fa].clone());
        }
        let alpha = q as f32 * 0.25;
        let inv = 1.0 - alpha;
        let a = &self.frames_rgba[fa];
        let b = &self.frames_rgba[fb];
        let mut out = vec![0u8; a.len()];
        for i in 0..a.len().min(b.len()) {
            out[i] = (a[i] as f32 * inv + b[i] as f32 * alpha)
                .round()
                .clamp(0.0, 255.0) as u8;
        }
        (key, out)
    }

    /// Rescale all frames to `dst_px` (if different from `self.tile_px`).
    pub fn rescaled(&self, dst_px: u32) -> Self {
        if self.tile_px == dst_px {
            return self.clone();
        }
        let frames_rgba = self
            .frames_rgba
            .iter()
            .map(|f| crate::resource_pack::scale_rgba_tile(f, self.tile_px, dst_px))
            .collect();
        Self {
            tile_idx: self.tile_idx,
            name: self.name.clone(),
            tile_px: dst_px,
            interpolate: self.interpolate,
            total_ticks: self.total_ticks,
            schedule: self.schedule.clone(),
            frames_rgba,
        }
    }
}

/// Complete packed animation snapshot synced with the current Atlas (`ModRegistry::rebuild_atlas`).
pub struct AnimAtlasPack {
    pub atlas_version: u64,
    pub grid_cols: u32,
    pub tile_px: u32,
    pub atlas_px: u32,
    pub tiles: Vec<AnimatedTile>,
    pub manifest_json: Vec<u8>,
    pub strip_png: Vec<u8>,
}

static ACTIVE_ANIM_PACK: OnceLock<RwLock<Option<Arc<AnimAtlasPack>>>> = OnceLock::new();

fn anim_store() -> &'static RwLock<Option<Arc<AnimAtlasPack>>> {
    ACTIVE_ANIM_PACK.get_or_init(|| RwLock::new(None))
}

pub fn set_active_anim_pack(pack: AnimAtlasPack) {
    *anim_store().write() = Some(Arc::new(pack));
}

pub fn get_active_anim_pack() -> Option<Arc<AnimAtlasPack>> {
    anim_store().read().clone()
}

/// Parse a Minecraft Java `.png` vertical sprite strip + optional `.png.mcmeta` JSON into a `RawAnimStrip`.
/// Returns `None` when the texture is static (only 1 frame).
pub fn parse_mcmeta_strip(
    png_bytes: &[u8],
    mcmeta_bytes: Option<&[u8]>,
    target_px: u32,
    name: &str,
) -> Option<RawAnimStrip> {
    let img = crate::io_guard::decode_image_texture(png_bytes)
        .ok()?
        .to_rgba8();
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return None;
    }

    let mut frametime: u32 = 2;
    let mut interpolate = false;
    let mut custom_w: Option<u32> = None;
    let mut custom_h: Option<u32> = None;
    let mut custom_frames: Option<Vec<(u16, u32)>> = None;

    if let Some(mb) = mcmeta_bytes
        && let Ok(txt) = std::str::from_utf8(mb)
        && let Ok(val) = serde_json::from_str::<Value>(txt.trim_start_matches('\u{feff}'))
        && let Some(anim) = val.get("animation").and_then(|v| v.as_object())
    {
        frametime = anim
            .get("frametime")
            .and_then(|v| v.as_u64())
            .unwrap_or(1)
            .clamp(1, 200) as u32;
        interpolate = anim
            .get("interpolate")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        custom_w = anim
            .get("width")
            .and_then(|v| v.as_u64())
            .map(|x| x as u32)
            .filter(|&x| x > 0);
        custom_h = anim
            .get("height")
            .and_then(|v| v.as_u64())
            .map(|x| x as u32)
            .filter(|&x| x > 0);
        if let Some(arr) = anim.get("frames").and_then(|v| v.as_array()) {
            let mut parsed = Vec::with_capacity(arr.len());
            for it in arr {
                if let Some(idx) = it.as_u64() {
                    parsed.push((idx as u16, frametime));
                } else if let Some(obj) = it.as_object()
                    && let Some(idx) = obj.get("index").and_then(|v| v.as_u64())
                {
                    let t = obj
                        .get("time")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(frametime as u64)
                        .clamp(1, 200) as u32;
                    parsed.push((idx as u16, t));
                }
            }
            if !parsed.is_empty() {
                custom_frames = Some(parsed);
            }
        }
    }

    // Determine single-frame slice dimensions (standard MC strip: frame_h = w, or ratio height/width * w)
    let (frame_w, frame_h) = match (custom_w, custom_h) {
        (Some(cw), Some(ch)) if w % cw == 0 && h % ch == 0 => (cw, ch),
        (Some(cw), None) if w % cw == 0 => (cw, cw),
        (None, Some(ch)) if h % ch == 0 => (w, ch),
        _ => (w, w),
    };
    if frame_w == 0 || frame_h == 0 || h < frame_h * 2 {
        return None;
    }
    // Require either `.mcmeta` OR exact vertical strip integer multiple (`h % frame_h == 0`)
    if mcmeta_bytes.is_none() && (h % frame_h != 0) {
        return None;
    }
    let cols = (w / frame_w).max(1);
    let rows = (h / frame_h).min(64);
    let total_frames = (cols * rows).min(64) as usize;
    if total_frames < 2 {
        return None;
    }

    let tpx = target_px.clamp(16, 64);
    let mut frames_rgba = Vec::with_capacity(total_frames);
    for fi in 0..total_frames {
        let fx = ((fi as u32) % cols) * frame_w;
        let fy = ((fi as u32) / cols) * frame_h;
        let sub = image::imageops::crop_imm(&img, fx, fy, frame_w, frame_h).to_image();
        let resampled = crate::resource_pack::resample_tile_rgba(&sub, tpx);
        frames_rgba.push(resampled);
    }

    let schedule: Vec<AnimFrameStep> = match custom_frames {
        Some(cf) => cf
            .into_iter()
            .filter(|(idx, _)| (*idx as usize) < frames_rgba.len())
            .map(|(frame_idx, duration_ticks)| AnimFrameStep {
                frame_idx,
                duration_ticks,
            })
            .collect(),
        None => (0..frames_rgba.len())
            .map(|i| AnimFrameStep {
                frame_idx: i as u16,
                duration_ticks: frametime,
            })
            .collect(),
    };
    if schedule.len() < 2 {
        return None;
    }

    Some(RawAnimStrip {
        name: name.to_string(),
        src_tile_px: tpx,
        interpolate,
        schedule,
        frames_rgba,
    })
}

fn extract_atlas_tile(
    atlas_rgba: &[u8],
    grid_cols: u32,
    tile_px: u32,
    tile_idx: u16,
) -> Option<Vec<u8>> {
    let g = grid_cols as usize;
    let tpx = tile_px as usize;
    let apx = g * tpx;
    let ti = tile_idx as usize;
    if g == 0 || tpx == 0 || ti >= g * g || atlas_rgba.len() < apx * apx * 4 {
        return None;
    }
    let tx = ti % g;
    let ty = ti / g;
    let row_bytes = tpx * 4;
    let mut out = vec![0u8; tpx * row_bytes];
    for py in 0..tpx {
        let src_off = ((ty * tpx + py) * apx + tx * tpx) * 4;
        let dst_off = py * row_bytes;
        out[dst_off..dst_off + row_bytes]
            .copy_from_slice(&atlas_rgba[src_off..src_off + row_bytes]);
    }
    Some(out)
}

#[inline]
fn scale_rgb_u8(v: u8, mult: f32, add: f32) -> u8 {
    (v as f32 * mult + add).round().clamp(0.0, 255.0) as u8
}

struct AnimTileSpec<'a> {
    tile_px: u32,
    tile_idx: u16,
    name: &'a str,
    frametime: u32,
    interpolate: bool,
}

fn push_anim_tile(
    out: &mut Vec<AnimatedTile>,
    claimed: &mut HashSet<u16>,
    spec: AnimTileSpec<'_>,
    frames: Vec<Vec<u8>>,
) {
    if claimed.contains(&spec.tile_idx) || frames.len() < 2 {
        return;
    }
    claimed.insert(spec.tile_idx);
    let schedule: Vec<AnimFrameStep> = (0..frames.len())
        .map(|i| AnimFrameStep {
            frame_idx: i as u16,
            duration_ticks: spec.frametime,
        })
        .collect();
    let total_ticks = schedule.iter().map(|s| s.duration_ticks).sum();
    out.push(AnimatedTile {
        tile_idx: spec.tile_idx,
        name: spec.name.to_string(),
        tile_px: spec.tile_px,
        interpolate: spec.interpolate,
        total_ticks,
        schedule,
        frames_rgba: frames,
    });
}

/// Synthesize crisp, pixel-faithful procedural vanilla animated strips from the loaded vanilla atlas tiles
/// (`water`, `lava`, `sea_lantern`, `prismarine`, `magma_block`, `campfire`, `soul_campfire`, `nether_portal`, `fire`)
/// whenever a custom Resource Pack has NOT supplied a `.png.mcmeta` override for that tile!
pub fn build_builtin_vanilla_animations(
    atlas_rgba: &[u8],
    grid_cols: u32,
    tile_px: u32,
    vanilla_blocks: &HashMap<String, (u16, u16, u16, [u8; 3])>,
    existing_tiles: &HashSet<u16>,
) -> Vec<AnimatedTile> {
    let mut out = Vec::new();
    let mut claimed: HashSet<u16> = existing_tiles.clone();
    let tpx = tile_px as usize;

    // 1. Water — smooth seamless downward vertical scroll + gentle caustic sparkle
    if let Some(&(top_t, side_t, _, _)) = vanilla_blocks.get("water") {
        for (ti, nm) in [
            (top_t, "minecraft:water_still"),
            (side_t, "minecraft:water_flow"),
        ] {
            if claimed.contains(&ti) {
                continue;
            }
            if let Some(base) = extract_atlas_tile(atlas_rgba, grid_cols, tile_px, ti) {
                let n_frames = 16usize;
                let mut frames = Vec::with_capacity(n_frames);
                for f in 0..n_frames {
                    let phase = (f as f32 / n_frames as f32) * std::f32::consts::TAU;
                    let shift_y = (f * tpx) / n_frames;
                    let mut buf = vec![0u8; base.len()];
                    for py in 0..tpx {
                        let sy = (py + tpx - (shift_y % tpx)) % tpx;
                        for px in 0..tpx {
                            let sx = (px + ((f / 4) % tpx)) % tpx;
                            let si = (sy * tpx + sx) * 4;
                            let di = (py * tpx + px) * 4;
                            let wave = ((px as f32 * 0.55 + py as f32 * 0.35 + phase).sin()
                                * 0.065)
                                + ((px as f32 * 0.25 - py as f32 * 0.65 - phase).cos() * 0.045);
                            let m = 1.0 + wave;
                            buf[di] = scale_rgb_u8(base[si], m, wave * 12.0);
                            buf[di + 1] = scale_rgb_u8(base[si + 1], m, wave * 18.0);
                            buf[di + 2] = scale_rgb_u8(base[si + 2], m, wave * 22.0);
                            buf[di + 3] = base[si + 3];
                        }
                    }
                    frames.push(buf);
                }
                push_anim_tile(
                    &mut out,
                    &mut claimed,
                    AnimTileSpec {
                        tile_px,
                        tile_idx: ti,
                        name: nm,
                        frametime: 2,
                        interpolate: true,
                    },
                    frames,
                );
            }
        }
    }

    // 2. Lava — molten top convection pulse + glowing downward flow on side/bottom
    if let Some(&(top_t, side_t, bot_t, _)) = vanilla_blocks.get("lava") {
        if !claimed.contains(&top_t)
            && let Some(base) = extract_atlas_tile(atlas_rgba, grid_cols, tile_px, top_t)
        {
            let n_frames = 16usize;
            let mut frames = Vec::with_capacity(n_frames);
            for f in 0..n_frames {
                let phase = (f as f32 / n_frames as f32) * std::f32::consts::TAU;
                let shift = (f * tpx) / (n_frames * 2);
                let mut buf = vec![0u8; base.len()];
                for py in 0..tpx {
                    for px in 0..tpx {
                        let sy = (py + shift) % tpx;
                        let sx = (px + (shift / 2)) % tpx;
                        let si = (sy * tpx + sx) * 4;
                        let di = (py * tpx + px) * 4;
                        let pulse = (phase + px as f32 * 0.45 + py as f32 * 0.45).sin() * 0.13
                            + (phase * 2.0 - px as f32 * 0.35 + py as f32 * 0.55).cos() * 0.07;
                        buf[di] = scale_rgb_u8(base[si], 1.0 + pulse * 0.6, pulse * 24.0);
                        buf[di + 1] = scale_rgb_u8(base[si + 1], 1.0 + pulse * 1.15, pulse * 26.0);
                        buf[di + 2] = scale_rgb_u8(base[si + 2], 1.0 + pulse * 0.8, pulse * 8.0);
                        buf[di + 3] = base[si + 3];
                    }
                }
                frames.push(buf);
            }
            push_anim_tile(
                &mut out,
                &mut claimed,
                AnimTileSpec {
                    tile_px,
                    tile_idx: top_t,
                    name: "minecraft:lava_still",
                    frametime: 3,
                    interpolate: true,
                },
                frames,
            );
        }
        for (ti, nm) in [
            (side_t, "minecraft:lava_flow"),
            (bot_t, "minecraft:lava_bottom"),
        ] {
            if claimed.contains(&ti) {
                continue;
            }
            if let Some(base) = extract_atlas_tile(atlas_rgba, grid_cols, tile_px, ti) {
                let n_frames = 16usize;
                let mut frames = Vec::with_capacity(n_frames);
                for f in 0..n_frames {
                    let phase = (f as f32 / n_frames as f32) * std::f32::consts::TAU;
                    let shift_y = (f * tpx) / n_frames;
                    let mut buf = vec![0u8; base.len()];
                    for py in 0..tpx {
                        let sy = (py + tpx - (shift_y % tpx)) % tpx;
                        for px in 0..tpx {
                            let si = (sy * tpx + px) * 4;
                            let di = (py * tpx + px) * 4;
                            let pulse = (phase + py as f32 * 0.4).sin() * 0.10;
                            buf[di] = scale_rgb_u8(base[si], 1.0 + pulse * 0.5, pulse * 18.0);
                            buf[di + 1] =
                                scale_rgb_u8(base[si + 1], 1.0 + pulse * 1.1, pulse * 22.0);
                            buf[di + 2] =
                                scale_rgb_u8(base[si + 2], 1.0 + pulse * 0.7, pulse * 6.0);
                            buf[di + 3] = base[si + 3];
                        }
                    }
                    frames.push(buf);
                }
                push_anim_tile(
                    &mut out,
                    &mut claimed,
                    AnimTileSpec {
                        tile_px,
                        tile_idx: ti,
                        name: nm,
                        frametime: 3,
                        interpolate: true,
                    },
                    frames,
                );
            }
        }
    }

    // 3. Sea Lantern — luminous pulsing cyan-white center breathing
    if let Some(&(top_t, side_t, bot_t, _)) = vanilla_blocks.get("sea_lantern") {
        for (ti, nm) in [
            (top_t, "minecraft:sea_lantern_top"),
            (side_t, "minecraft:sea_lantern_side"),
            (bot_t, "minecraft:sea_lantern_bottom"),
        ] {
            if claimed.contains(&ti) {
                continue;
            }
            if let Some(base) = extract_atlas_tile(atlas_rgba, grid_cols, tile_px, ti) {
                let n_frames = 8usize;
                let mut frames = Vec::with_capacity(n_frames);
                let half = tpx as f32 * 0.5;
                for f in 0..n_frames {
                    let phase = (f as f32 / n_frames as f32) * std::f32::consts::TAU;
                    let glow = phase.sin();
                    let mut buf = vec![0u8; base.len()];
                    for py in 0..tpx {
                        for px in 0..tpx {
                            let idx = (py * tpx + px) * 4;
                            let dx = (px as f32 + 0.5 - half) / half;
                            let dy = (py as f32 + 0.5 - half) / half;
                            let core = (1.0 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
                            let boost = glow * (0.05 + 0.14 * core);
                            buf[idx] = scale_rgb_u8(base[idx], 1.0 + boost * 0.85, boost * 24.0);
                            buf[idx + 1] =
                                scale_rgb_u8(base[idx + 1], 1.0 + boost * 1.05, boost * 28.0);
                            buf[idx + 2] =
                                scale_rgb_u8(base[idx + 2], 1.0 + boost * 1.00, boost * 28.0);
                            buf[idx + 3] = base[idx + 3];
                        }
                    }
                    frames.push(buf);
                }
                push_anim_tile(
                    &mut out,
                    &mut claimed,
                    AnimTileSpec {
                        tile_px,
                        tile_idx: ti,
                        name: nm,
                        frametime: 4,
                        interpolate: true,
                    },
                    frames,
                );
            }
        }
    }

    // 4. Prismarine — authentic slow teal -> emerald -> aqua-indigo mineral color shift
    if let Some(&(top_t, _, _, _)) = vanilla_blocks.get("prismarine")
        && !claimed.contains(&top_t)
        && let Some(base) = extract_atlas_tile(atlas_rgba, grid_cols, tile_px, top_t)
    {
        let n_frames = 12usize;
        let mut frames = Vec::with_capacity(n_frames);
        for f in 0..n_frames {
            let phase = (f as f32 / n_frames as f32) * std::f32::consts::TAU;
            let mr = 1.0 + 0.08 * phase.cos();
            let mg = 1.0 + 0.14 * phase.sin();
            let mb = 1.0 - 0.12 * phase.sin() + 0.10 * phase.cos();
            let mut buf = vec![0u8; base.len()];
            for i in (0..base.len()).step_by(4) {
                buf[i] = scale_rgb_u8(base[i], mr, 0.0);
                buf[i + 1] = scale_rgb_u8(base[i + 1], mg, 0.0);
                buf[i + 2] = scale_rgb_u8(base[i + 2], mb, 0.0);
                buf[i + 3] = base[i + 3];
            }
            frames.push(buf);
        }
        push_anim_tile(
            &mut out,
            &mut claimed,
            AnimTileSpec {
                tile_px,
                tile_idx: top_t,
                name: "minecraft:prismarine",
                frametime: 10,
                interpolate: true,
            },
            frames,
        );
    }

    // 5. Magma Block — pulsing glowing hot cracks while dark basalt crust stays steady
    if let Some(&(top_t, side_t, bot_t, _)) = vanilla_blocks.get("magma_block") {
        for (ti, nm) in [
            (top_t, "minecraft:magma_top"),
            (side_t, "minecraft:magma_side"),
            (bot_t, "minecraft:magma_bottom"),
        ] {
            if claimed.contains(&ti) {
                continue;
            }
            if let Some(base) = extract_atlas_tile(atlas_rgba, grid_cols, tile_px, ti) {
                let n_frames = 8usize;
                let mut frames = Vec::with_capacity(n_frames);
                for f in 0..n_frames {
                    let phase = (f as f32 / n_frames as f32) * std::f32::consts::TAU;
                    let pulse = phase.sin();
                    let mut buf = vec![0u8; base.len()];
                    for i in (0..base.len()).step_by(4) {
                        let r = base[i] as f32;
                        let b = base[i + 2] as f32;
                        // Warm red-orange pixels = molten veins; dark gray pixels = crust
                        let hot = ((r - b) / 140.0).clamp(0.0, 1.0);
                        let p = pulse * hot;
                        buf[i] = scale_rgb_u8(base[i], 1.0 + p * 0.22, p * 24.0);
                        buf[i + 1] = scale_rgb_u8(base[i + 1], 1.0 + p * 0.45, p * 28.0);
                        buf[i + 2] = scale_rgb_u8(base[i + 2], 1.0 + p * 0.15, p * 6.0);
                        buf[i + 3] = base[i + 3];
                    }
                    frames.push(buf);
                }
                push_anim_tile(
                    &mut out,
                    &mut claimed,
                    AnimTileSpec {
                        tile_px,
                        tile_idx: ti,
                        name: nm,
                        frametime: 4,
                        interpolate: true,
                    },
                    frames,
                );
            }
        }
    }

    // 6. Optional fire / portal / campfire flicker if present in vanilla atlas
    for bname in ["campfire", "soul_campfire", "nether_portal", "fire"] {
        if let Some(&(top_t, side_t, _, _)) = vanilla_blocks.get(bname) {
            let ti = if bname.contains("campfire") {
                top_t
            } else {
                side_t
            };
            if claimed.contains(&ti) {
                continue;
            }
            if let Some(base) = extract_atlas_tile(atlas_rgba, grid_cols, tile_px, ti) {
                let n_frames = 8usize;
                let mut frames = Vec::with_capacity(n_frames);
                for f in 0..n_frames {
                    let phase = (f as f32 / n_frames as f32) * std::f32::consts::TAU;
                    let shift = (f * tpx) / n_frames;
                    let mut buf = vec![0u8; base.len()];
                    for py in 0..tpx {
                        let sy = (py + shift) % tpx;
                        for px in 0..tpx {
                            let si = (sy * tpx + px) * 4;
                            let di = (py * tpx + px) * 4;
                            let flk = 1.0 + 0.12 * (phase + px as f32 * 0.6).sin();
                            buf[di] = scale_rgb_u8(base[si], flk, 0.0);
                            buf[di + 1] = scale_rgb_u8(base[si + 1], flk, 0.0);
                            buf[di + 2] = scale_rgb_u8(base[si + 2], flk, 0.0);
                            buf[di + 3] = base[si + 3];
                        }
                    }
                    frames.push(buf);
                }
                push_anim_tile(
                    &mut out,
                    &mut claimed,
                    AnimTileSpec {
                        tile_px,
                        tile_idx: ti,
                        name: &format!("minecraft:{}", bname),
                        frametime: 2,
                        interpolate: false,
                    },
                    frames,
                );
            }
        }
    }

    out
}

/// Pack all active `AnimatedTile` entries into one compact sprite-sheet PNG + JSON manifest for Ouranix Studio WebGL2!
pub fn build_anim_atlas_pack(
    atlas_version: u64,
    grid_cols: u32,
    tile_px: u32,
    atlas_px: u32,
    tiles: Vec<AnimatedTile>,
) -> AnimAtlasPack {
    let mut normalized: Vec<AnimatedTile> = tiles
        .into_iter()
        .filter(|t| {
            (t.tile_idx as u32) < grid_cols * grid_cols
                && t.frames_rgba.len() >= 2
                && !t.schedule.is_empty()
        })
        .map(|t| t.rescaled(tile_px))
        .collect();
    normalized.sort_by_key(|t| t.tile_idx);
    normalized.dedup_by_key(|t| t.tile_idx);

    let max_frames = normalized
        .iter()
        .map(|t| t.frames_rgba.len())
        .max()
        .unwrap_or(1) as u32;
    let n_rows = normalized.len().max(1) as u32;
    let sheet_w = (max_frames * tile_px).max(tile_px);
    let sheet_h = (n_rows * tile_px).max(tile_px);

    let mut sheet =
        ImageBuffer::<Rgba<u8>, Vec<u8>>::from_pixel(sheet_w, sheet_h, Rgba([0, 0, 0, 0]));
    let mut tiles_json = Vec::with_capacity(normalized.len());

    for (row_i, tile) in normalized.iter().enumerate() {
        let row_y = (row_i as u32) * tile_px;
        for (fi, frame) in tile.frames_rgba.iter().enumerate() {
            let fx0 = (fi as u32) * tile_px;
            for py in 0..tile_px {
                for px in 0..tile_px {
                    let si = ((py * tile_px + px) * 4) as usize;
                    if si + 3 < frame.len() {
                        sheet.put_pixel(
                            fx0 + px,
                            row_y + py,
                            Rgba([frame[si], frame[si + 1], frame[si + 2], frame[si + 3]]),
                        );
                    }
                }
            }
        }
        let tx = (tile.tile_idx as u32) % grid_cols;
        let ty = (tile.tile_idx as u32) / grid_cols;
        let sched: Vec<[u32; 2]> = tile
            .schedule
            .iter()
            .map(|s| [s.frame_idx as u32, s.duration_ticks])
            .collect();
        tiles_json.push(json!({
            "tile_idx": tile.tile_idx,
            "name": tile.name,
            "tx": tx,
            "ty": ty,
            "interpolate": tile.interpolate,
            "total_ticks": tile.total_ticks,
            "sheet_row": row_i,
            "frame_count": tile.frames_rgba.len(),
            "schedule": sched,
        }));
    }

    let mut strip_png = Vec::new();
    let enc = PngEncoder::new(&mut strip_png);
    let _ = enc.write_image(sheet.as_raw(), sheet_w, sheet_h, ColorType::Rgba8.into());

    let manifest = json!({
        "atlas_version": atlas_version,
        "grid_cols": grid_cols,
        "tile_px": tile_px,
        "atlas_px": atlas_px,
        "sheet_w": sheet_w,
        "sheet_h": sheet_h,
        "count": normalized.len(),
        "tiles": tiles_json,
    });
    let manifest_json = serde_json::to_vec(&manifest).unwrap_or_else(|_| b"{}".to_vec());

    AnimAtlasPack {
        atlas_version,
        grid_cols,
        tile_px,
        atlas_px,
        tiles: normalized,
        manifest_json,
        strip_png,
    }
}

/// Apply ONLY the animated tiles that changed at `time_sec` (20 TPS) to BOTH GPU VRAM (`write_buffer`)
/// and the CPU scratch `Palette` (`patch_tile_rgba`)! Returns how many tiles were updated.
pub fn apply_anim_frame_for_render(
    scratch_palette: &mut crate::palette::Palette,
    time_sec: f32,
    prev_keys: &mut HashMap<u16, u32>,
) -> usize {
    let Some(pack) = get_active_anim_pack() else {
        return 0;
    };
    if pack.tiles.is_empty() {
        return 0;
    }
    let tick_f = time_sec * 20.0;
    let mut dirty_bufs: Vec<(u16, Vec<u8>)> = Vec::new();

    for tile in &pack.tiles {
        let (key, rgba) = tile.sample_at_tick(tick_f);
        if rgba.is_empty() {
            continue;
        }
        if prev_keys.get(&tile.tile_idx).copied() == Some(key) {
            continue;
        }
        prev_keys.insert(tile.tile_idx, key);
        if scratch_palette.tile_px == tile.tile_px {
            scratch_palette.patch_tile_rgba(tile.tile_idx, &rgba);
        }
        dirty_bufs.push((tile.tile_idx, rgba));
    }

    if !dirty_bufs.is_empty() {
        let refs: Vec<(u16, &[u8])> = dirty_bufs
            .iter()
            .map(|(ti, b)| (*ti, b.as_slice()))
            .collect();
        crate::gpu::patch_gpu_atlas_tiles(&refs);
    }
    dirty_bufs.len()
}

/// Restore GPU VRAM animated tiles back to frame 0 after a Render Studio video job finishes.
pub fn restore_gpu_atlas_base_frames() {
    let Some(pack) = get_active_anim_pack() else {
        return;
    };
    let refs: Vec<(u16, &[u8])> = pack
        .tiles
        .iter()
        .filter_map(|t| t.frames_rgba.first().map(|f| (t.tile_idx, f.as_slice())))
        .collect();
    if !refs.is_empty() {
        crate::gpu::patch_gpu_atlas_tiles(&refs);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_strip_png(w: u32, frames: &[[u8; 4]]) -> Vec<u8> {
        let h = w * frames.len() as u32;
        let mut img = ImageBuffer::<Rgba<u8>, Vec<u8>>::new(w, h);
        for (fi, &col) in frames.iter().enumerate() {
            for py in 0..w {
                for px in 0..w {
                    img.put_pixel(px, fi as u32 * w + py, Rgba(col));
                }
            }
        }
        let mut out = Vec::new();
        let enc = PngEncoder::new(&mut out);
        enc.write_image(img.as_raw(), w, h, ColorType::Rgba8.into())
            .unwrap();
        out
    }

    #[test]
    fn test_mcmeta_animation_parse_schedule_and_interpolation() {
        let strip_png = make_strip_png(
            16,
            &[[20, 40, 200, 255], [200, 80, 20, 255], [40, 220, 60, 255]],
        );
        let mcmeta = br#"{"animation":{"frametime":4,"interpolate":true,"frames":[0,{"index":2,"time":8},1]}}"#;
        let parsed = parse_mcmeta_strip(&strip_png, Some(mcmeta), 16, "test:plasma")
            .expect("parsed anim strip");
        assert_eq!(parsed.frames_rgba.len(), 3);
        assert!(parsed.interpolate);
        assert_eq!(parsed.schedule.len(), 3);
        assert_eq!(parsed.schedule[0].frame_idx, 0);
        assert_eq!(parsed.schedule[0].duration_ticks, 4);
        assert_eq!(parsed.schedule[1].frame_idx, 2);
        assert_eq!(parsed.schedule[1].duration_ticks, 8);

        let tile = AnimatedTile {
            tile_idx: 42,
            name: parsed.name,
            tile_px: 16,
            interpolate: parsed.interpolate,
            total_ticks: parsed.schedule.iter().map(|s| s.duration_ticks).sum(),
            schedule: parsed.schedule,
            frames_rgba: parsed.frames_rgba,
        };
        assert_eq!(tile.total_ticks, 16);
        let (k0, f0) = tile.sample_at_tick(0.0);
        assert_eq!(&f0[0..4], &[20, 40, 200, 255]);
        // Halfway through step 0 (t=2.0 of 4 ticks) -> 50% blend between frame 0 [20,40,200] and frame 2 [40,220,60]!
        let (k_mid, f_mid) = tile.sample_at_tick(2.0);
        assert_ne!(k0, k_mid);
        assert!(
            (f_mid[1] as i32 - 130).abs() <= 2,
            "Expected interpolated green ~130, got {}",
            f_mid[1]
        );

        let pack = build_anim_atlas_pack(1, 32, 16, 512, vec![tile]);
        assert_eq!(pack.tiles.len(), 1);
        let decoded = image::load_from_memory(&pack.strip_png).expect("Valid packed strip PNG");
        assert_eq!(decoded.width(), 48);
        assert_eq!(decoded.height(), 16);
    }
}
