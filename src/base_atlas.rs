//! Clean-room base texture atlas loader & procedural synthesizer (`src/base_atlas.rs`).
//!
//! Ouranix ships ZERO Mojang copyrighted textures (`assets/atlas.png` is never redistributed).
//! At runtime, base block textures resolve in strict priority order:
//! 1. Explicit `--mc-jar <PATH>` / `OURANIX_MC_JAR`.
//! 2. Dedicated local drop-in folder `<ouranix_root>/client_jars/*.jar` (highest automatic priority).
//! 3. Local user cache `<assets_dir>/atlas.png` (validated against `assets/.atlas_jar_stamp`).
//! 4. Standard OS Minecraft launcher installations (Windows/macOS/Linux, when auto-scan is enabled).
//! 5. Built-in 100% clean-room procedural 16x16 material pixel-art fallback synthesized directly
//!    from `assets/atlas_meta.json` (zero external files or Mojang pixels required).

use image::codecs::png::PngEncoder;
use image::{ColorType, ImageEncoder};
use parking_lot::RwLock;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use zip::ZipArchive;

type ProceduralCacheKey = (u32, u32, usize, u64, u64);
type ProceduralCacheVal = (Vec<[u8; 1024]>, Vec<u8>, Vec<u8>);
type ProceduralCacheMap = HashMap<ProceduralCacheKey, ProceduralCacheVal>;

static OVERRIDE_MC_JAR: OnceLock<RwLock<Option<PathBuf>>> = OnceLock::new();
static AUTO_MC_JAR_CACHE: OnceLock<Option<PathBuf>> = OnceLock::new();
static PROCEDURAL_ATLAS_CACHE: OnceLock<RwLock<ProceduralCacheMap>> = OnceLock::new();

fn jar_override_lock() -> &'static RwLock<Option<PathBuf>> {
    OVERRIDE_MC_JAR.get_or_init(|| RwLock::new(None))
}

fn procedural_cache_lock() -> &'static RwLock<ProceduralCacheMap> {
    PROCEDURAL_ATLAS_CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

/// Deterministic 128-bit content hash (dual independent FNV-1a / Murmur-mixed lanes) for cache keying.
fn hash_bytes_128(data: &[u8]) -> (u64, u64) {
    let mut h1: u64 = 0xcbf2_9ce4_8422_2325;
    let mut h2: u64 = 0x8422_2325_cbf2_9ce4 ^ (data.len() as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    for (i, &b) in data.iter().enumerate() {
        h1 ^= b as u64;
        h1 = h1.wrapping_mul(0x0000_0100_0000_01b3);
        h2 ^= (b as u64).wrapping_add((i as u64).wrapping_mul(31));
        h2 = h2.rotate_left(13).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    }
    h1 ^= h1 >> 33;
    h2 ^= h2 >> 31;
    (h1, h2)
}

/// Set an explicit local Minecraft client `.jar` path (e.g. from `--mc-jar <PATH>` CLI flag).
pub fn set_mc_jar_override(path: Option<PathBuf>) {
    *jar_override_lock().write() = path;
}

pub struct LoadedBaseAtlas {
    pub grid_cols: u32,
    pub tile_px: u32,
    pub atlas_px: u32,
    pub tile_count: usize,
    pub base_tiles: Vec<[u8; 1024]>,
    pub atlas_rgba: Vec<u8>,
    pub atlas_png_bytes: Vec<u8>,
    pub meta_str: String,
    pub base_meta_json: Value,
    pub vanilla_block_tiles: HashMap<String, (u16, u16, u16, [u8; 3])>,
    pub source_label: String,
    pub is_procedural_fallback: bool,
    pub client_jars_dir: PathBuf,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FaceRole {
    Top,
    Side,
    Bottom,
}

#[derive(Clone)]
struct TileHint {
    block: String,
    role: FaceRole,
    rgb: [u8; 3],
    transparent: bool,
    emissive: bool,
}

#[inline]
fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

#[inline]
fn hash_pixel(seed: u32, x: u32, y: u32) -> f32 {
    let h = hash_u32(seed ^ x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263));
    (h & 0xFFFF) as f32 / 65535.0
}

#[inline]
fn clamp_u8(v: f32) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

#[inline]
fn scale_rgb(rgb: [u8; 3], factor: f32) -> [u8; 3] {
    [
        clamp_u8(rgb[0] as f32 * factor),
        clamp_u8(rgb[1] as f32 * factor),
        clamp_u8(rgb[2] as f32 * factor),
    ]
}

#[inline]
fn blend_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let u = t.clamp(0.0, 1.0);
    [
        clamp_u8(a[0] as f32 * (1.0 - u) + b[0] as f32 * u),
        clamp_u8(a[1] as f32 * (1.0 - u) + b[1] as f32 * u),
        clamp_u8(a[2] as f32 * (1.0 - u) + b[2] as f32 * u),
    ]
}

/// Synthesize one clean-room 16x16 procedural pixel-art tile calibrated around `hint.rgb`.
fn paint_cleanroom_tile(tidx: usize, hint: Option<&TileHint>) -> [u8; 1024] {
    let mut tile = [0u8; 1024];
    let default_hint = TileHint {
        block: "stone".to_string(),
        role: FaceRole::Side,
        rgb: [138, 138, 138],
        transparent: false,
        emissive: false,
    };
    let h = hint.unwrap_or(&default_hint);
    let blk = h.block.as_str();
    let seed = hash_u32((tidx as u32).wrapping_mul(2_654_435_761) ^ 0x517c_c1b7);

    let is_water = blk == "water";
    let is_lava = blk == "lava";
    let is_glass = blk.contains("glass") || blk == "ice" || blk == "frosted_ice";
    let is_leaves = blk.contains("leaves") || blk.contains("vine") || blk.contains("azalea");
    let is_grass_side = blk == "grass_block" && h.role == FaceRole::Side;
    let is_grass_top = blk == "grass_block" && h.role == FaceRole::Top;
    let is_bricks = blk.contains("brick") || blk.contains("tiles");
    let is_planks = blk.contains("planks")
        || blk.contains("shelf")
        || blk.contains("door")
        || blk.contains("trapdoor")
        || blk.contains("gate")
        || blk.contains("sign");
    let is_bookshelf = blk.contains("bookshelf") && h.role == FaceRole::Side;
    let is_log = blk.contains("_log") || blk.contains("_stem") || blk.contains("_wood") || blk.contains("hyphae");
    let is_metal = blk.contains("copper")
        || blk.contains("iron_block")
        || blk.contains("gold_block")
        || blk.contains("diamond_block")
        || blk.contains("emerald_block")
        || blk.contains("netherite_block")
        || blk.contains("quartz_block");
    let is_wool = blk.contains("wool") || blk.contains("carpet") || blk.contains("bed");
    let is_cobble = blk.contains("cobble") || blk.contains("cobbled") || blk.contains("gravel");
    let is_prismarine = blk.contains("prismarine");
    let is_red_brick = blk == "bricks" || blk.starts_with("brick_");
    let is_bars_or_chain = blk.contains("bars") || blk.contains("chain") || blk.contains("grate");
    let is_flower_or_plant = h.transparent
        && !is_glass
        && !is_water
        && !is_bars_or_chain
        && !h.emissive
        && (blk.contains("grass")
            || blk.contains("fern")
            || blk.contains("flower")
            || blk.contains("poppy")
            || blk.contains("dandelion")
            || blk.contains("orchid")
            || blk.contains("tulip")
            || blk.contains("sapling")
            || blk.contains("bush")
            || blk.contains("cane")
            || blk.contains("bamboo")
            || blk.contains("cobweb"));

    for y in 0..16u32 {
        for x in 0..16u32 {
            let off = ((y * 16 + x) * 4) as usize;
            let n = hash_pixel(seed, x, y);
            let n_coarse = hash_pixel(seed ^ 0x9e37_79b9, x / 2, y / 2);

            let (rgb, alpha) = if is_water {
                let wave = (((x as f32 * 0.65) + (y as f32 * 0.45)).sin() * 0.5 + 0.5) * 0.16;
                (scale_rgb(h.rgb, 0.92 + wave + (n - 0.5) * 0.06), 184u8)
            } else if is_lava {
                let ridge = (((x as f32 * 0.55) - (y as f32 * 0.7)).sin().abs()) * 0.28;
                let base = blend_rgb(h.rgb, [255, 224, 96], ridge);
                (scale_rgb(base, 0.92 + n * 0.16), 255u8)
            } else if is_glass {
                let border = x == 0 || x == 15 || y == 0 || y == 15;
                let inner_glint = (x + y == 6 && (2..=4).contains(&x))
                    || (x + y == 7 && (3..=4).contains(&x))
                    || (x + y == 23 && (11..=13).contains(&x));
                if border {
                    (scale_rgb(h.rgb, 1.08), 215u8)
                } else if inner_glint {
                    (blend_rgb(h.rgb, [255, 255, 255], 0.65), 185u8)
                } else {
                    (h.rgb, 78u8)
                }
            } else if is_bars_or_chain {
                let frame = x == 1 || x == 14 || y == 1 || y == 14 || x == 7 || x == 8 || y == 7 || y == 8;
                if frame {
                    (scale_rgb(h.rgb, 0.88 + n * 0.24), 255u8)
                } else {
                    ([0, 0, 0], 0u8)
                }
            } else if is_flower_or_plant {
                let dx = (x as i32 - 8).abs();
                let stem = dx <= 1 && y >= 6;
                let crown = (2..=9).contains(&y) && (dx * dx + (y as i32 - 6) * (y as i32 - 6)) <= 20 && n > 0.22;
                if stem || crown {
                    (scale_rgb(h.rgb, 0.86 + n * 0.26), 255u8)
                } else {
                    ([0, 0, 0], 0u8)
                }
            } else if is_grass_side {
                let fringe = 3 + (hash_u32(seed ^ x.wrapping_mul(19)) & 3);
                if y < fringe {
                    let gcol = [86, 134, 68];
                    (scale_rgb(gcol, 0.84 + n * 0.28), 255u8)
                } else {
                    let dirt = [132, 94, 65];
                    (scale_rgb(dirt, 0.84 + n * 0.28), 255u8)
                }
            } else if is_grass_top {
                let gcol = [72, 110, 62];
                let blade = 0.84 + n * 0.26 + (n_coarse - 0.5) * 0.14;
                (scale_rgb(gcol, blade), 255u8)
            } else if is_bookshelf {
                if y <= 1 || y >= 14 || y == 7 || y == 8 {
                    (scale_rgb(h.rgb, 0.90 + n * 0.14), 255u8)
                } else {
                    let book_col = match (x / 2 + (y / 8) * 3) % 5 {
                        0 => [168, 56, 48],
                        1 => [52, 108, 160],
                        2 => [64, 134, 78],
                        3 => [186, 148, 66],
                        _ => [124, 76, 138],
                    };
                    (scale_rgb(book_col, 0.88 + n * 0.18), 255u8)
                }
            } else if is_bricks {
                let row = y / 4;
                let mortar_h = y % 4 == 0;
                let shift = if row % 2 == 0 { 0 } else { 4 };
                let mortar_v = (x + shift) % 8 == 0;
                if mortar_h || mortar_v {
                    if is_red_brick {
                        (blend_rgb(h.rgb, [196, 188, 180], 0.36), 255u8)
                    } else {
                        (scale_rgb(h.rgb, 0.64), 255u8)
                    }
                } else {
                    let brick_id = row * 4 + ((x + shift) / 8);
                    let bevel_hi = if y % 4 == 1 { 0.11 } else if y % 4 == 3 { -0.08 } else { 0.0 };
                    let shade = 0.96 + ((hash_u32(seed ^ brick_id) & 255) as f32 / 255.0) * 0.20 + bevel_hi;
                    let base = if is_red_brick {
                        blend_rgb(h.rgb, [164, 78, 60], 0.24)
                    } else {
                        h.rgb
                    };
                    (scale_rgb(base, shade + (n - 0.5) * 0.12), 255u8)
                }
            } else if is_planks {
                let seam_h = y % 4 == 0;
                let plank_row = y / 4;
                let joint_x = (plank_row * 5 + 3) % 16;
                if seam_h || x == joint_x {
                    (scale_rgb(h.rgb, 0.72), 255u8)
                } else {
                    let bevel_hi = if y % 4 == 1 { 0.10 } else if y % 4 == 3 { -0.06 } else { 0.0 };
                    let grain = 0.98 + hash_pixel(seed ^ plank_row, x / 3, y) * 0.18 + (n - 0.5) * 0.08 + bevel_hi;
                    (scale_rgb(h.rgb, grain), 255u8)
                }
            } else if is_prismarine {
                let cell_x = x % 4;
                let cell_y = y % 4;
                let checker = ((x / 4) + (y / 4)) % 2 == 0;
                let seam = cell_x == 0 || cell_y == 0;
                let f = if seam {
                    0.66
                } else if checker {
                    1.14 + (n - 0.5) * 0.14
                } else {
                    0.94 + (n - 0.5) * 0.14
                };
                (scale_rgb(h.rgb, f), 255u8)
            } else if is_log {
                if h.role == FaceRole::Top || h.role == FaceRole::Bottom {
                    let dx = (x as f32 - 7.5).abs();
                    let dy = (y as f32 - 7.5).abs();
                    let ring = dx.max(dy);
                    let outer_bark = ring >= 6.5;
                    if outer_bark {
                        (scale_rgb(h.rgb, 0.76 + n * 0.12), 255u8)
                    } else {
                        let band = if (ring as u32).is_multiple_of(2) { 1.14 } else { 0.96 };
                        (scale_rgb(h.rgb, band + (n - 0.5) * 0.08), 255u8)
                    }
                } else {
                    let stripe = if x % 3 == 0 { 0.84 } else { 1.04 };
                    let bark = stripe + (hash_pixel(seed, x, y / 2) - 0.5) * 0.18;
                    (scale_rgb(h.rgb, bark), 255u8)
                }
            } else if is_leaves {
                let cutout = n < 0.18 && ((x + y) % 2 == 0);
                if cutout && h.transparent {
                    ([0, 0, 0], 0u8)
                } else {
                    let cluster = 0.80 + n_coarse * 0.26 + (n - 0.5) * 0.12;
                    (scale_rgb(h.rgb, cluster), 255u8)
                }
            } else if h.emissive {
                let dx = (x as f32 - 7.5) / 7.5;
                let dy = (y as f32 - 7.5) / 7.5;
                let r = (dx * dx + dy * dy).sqrt().min(1.0);
                let border = x == 0 || x == 15 || y == 0 || y == 15;
                if border && blk.contains("lantern") {
                    (scale_rgb(h.rgb, 0.55), 255u8)
                } else {
                    let core = blend_rgb(h.rgb, [255, 250, 224], (1.0 - r) * 0.45);
                    (scale_rgb(core, 0.92 + n * 0.14), 255u8)
                }
            } else if is_metal {
                let border = x == 0 || x == 15 || y == 0 || y == 15;
                let bevel_hi = (x == 1 || y == 1) && !border;
                let bevel_lo = (x == 14 || y == 14) && !border && !bevel_hi;
                let diag = (((x as f32 + y as f32) / 30.0) - 0.5).abs();
                let sheen = (1.0 - diag * 2.0).max(0.0) * 0.22;
                let rivet = blk.contains("copper")
                    && ((x == 3 || x == 12) && (y == 3 || y == 12));
                let f = if border {
                    0.78
                } else if rivet {
                    0.82
                } else if bevel_hi {
                    1.22
                } else if bevel_lo {
                    0.86
                } else {
                    0.96 + sheen + (n - 0.5) * 0.10
                };
                (scale_rgb(h.rgb, f), 255u8)
            } else if is_wool {
                let weave = if (x + y) % 2 == 0 { 1.04 } else { 0.95 };
                (scale_rgb(h.rgb, weave + (n - 0.5) * 0.07), 255u8)
            } else if is_cobble {
                let cell_edge = ((x + (y / 4) * 3) % 5 == 0) || (y % 4 == 0 && (x % 3 != 0));
                let f = if cell_edge {
                    0.74
                } else {
                    0.88 + n_coarse * 0.22 + (n - 0.5) * 0.08
                };
                (scale_rgb(h.rgb, f), 255u8)
            } else {
                // Stone / terracotta / concrete / sandstone / dirt subtle micro-grain
                let strata = if blk.contains("sandstone") && (y == 3 || y == 11) {
                    0.91
                } else {
                    1.0
                };
                let jitter = if blk.contains("concrete") && !blk.contains("powder") {
                    (n - 0.5) * 0.06
                } else {
                    (n - 0.5) * 0.18 + (n_coarse - 0.5) * 0.12
                };
                (scale_rgb(h.rgb, strata + jitter), 255u8)
            };

            tile[off] = rgb[0];
            tile[off + 1] = rgb[1];
            tile[off + 2] = rgb[2];
            tile[off + 3] = alpha;
        }
    }

    // Calibrate mean luminance of opaque procedural tiles back to `h.rgb` so mortar/seams
    // add tactile depth without systematically darkening or desaturating the palette!
    if !h.transparent && !is_grass_side && !is_grass_top && !is_bookshelf && !is_lava && !h.emissive {
        let mut sr = 0.0f32;
        let mut sg = 0.0f32;
        let mut sb = 0.0f32;
        let mut cnt = 0.0f32;
        for px in tile.as_chunks::<4>().0 {
            if px[3] > 32 {
                sr += px[0] as f32;
                sg += px[1] as f32;
                sb += px[2] as f32;
                cnt += 1.0;
            }
        }
        if cnt > 0.0 {
            let cur_lum = (sr * 0.299 + sg * 0.587 + sb * 0.114) / cnt;
            let tgt_lum = h.rgb[0] as f32 * 0.299 + h.rgb[1] as f32 * 0.587 + h.rgb[2] as f32 * 0.114;
            if cur_lum > 4.0 && tgt_lum > 4.0 {
                let gain = (tgt_lum / cur_lum).clamp(0.85, 1.24);
                for px in tile.as_chunks_mut::<4>().0 {
                    if px[3] > 32 {
                        px[0] = clamp_u8(px[0] as f32 * gain);
                        px[1] = clamp_u8(px[1] as f32 * gain);
                        px[2] = clamp_u8(px[2] as f32 * gain);
                    }
                }
            }
        }
    }
    tile
}

fn build_tile_hints(base_meta_json: &Value) -> HashMap<u16, TileHint> {
    let mut hints: HashMap<u16, TileHint> = HashMap::new();
    let Some(blks) = base_meta_json.get("blocks").and_then(|v| v.as_object()) else {
        return hints;
    };
    let mut keys: Vec<&String> = blks.keys().collect();
    keys.sort();
    // Prefer base blocks over derived stairs/slabs/walls when multiple blocks share a tile index
    keys.sort_by_key(|k| {
        let derived = k.ends_with("_stairs")
            || k.ends_with("_slab")
            || k.ends_with("_wall")
            || k.ends_with("_fence")
            || k.ends_with("_button")
            || k.ends_with("_pressure_plate");
        (derived as u8, k.len())
    });
    for k in keys {
        let v = &blks[k];
        let rgb = [
            v["rgb"][0].as_u64().unwrap_or(145) as u8,
            v["rgb"][1].as_u64().unwrap_or(145) as u8,
            v["rgb"][2].as_u64().unwrap_or(145) as u8,
        ];
        let transparent = v["transparent"].as_bool().unwrap_or(false);
        let emissive = v["emissive"].as_bool().unwrap_or(false);
        for (field, role) in [
            ("top", FaceRole::Top),
            ("side", FaceRole::Side),
            ("bottom", FaceRole::Bottom),
        ] {
            if let Some(tidx) = v[field].as_u64().map(|n| n as u16) {
                hints.entry(tidx).or_insert_with(|| TileHint {
                    block: k.clone(),
                    role,
                    rgb,
                    transparent,
                    emissive,
                });
            }
        }
    }
    hints
}

fn synthesize_cleanroom_procedural_tiles(
    base_meta_json: &Value,
    base_tile_count: usize,
) -> Vec<[u8; 1024]> {
    let hints = build_tile_hints(base_meta_json);
    let mut out = Vec::with_capacity(base_tile_count);
    for tidx in 0..base_tile_count {
        out.push(paint_cleanroom_tile(tidx, hints.get(&(tidx as u16))));
    }
    out
}

fn pack_tiles_rgba_and_png(
    tiles: &[[u8; 1024]],
    grid_cols: u32,
    tile_px: u32,
) -> (Vec<u8>, Vec<u8>) {
    assert_eq!(tile_px, 16, "pack_tiles_rgba_and_png requires 16x16 base tiles");
    let apx = grid_cols * tile_px;
    let mut rgba = vec![0u8; (apx as usize) * (apx as usize) * 4];
    for (tidx, tile) in tiles.iter().enumerate() {
        let gx = (tidx as u32) % grid_cols;
        let gy = (tidx as u32) / grid_cols;
        if gy >= grid_cols {
            break;
        }
        for py in 0..16u32 {
            let src_off = (py * 16 * 4) as usize;
            let dst_off = (((gy * 16 + py) * apx + gx * 16) * 4) as usize;
            if dst_off + 64 <= rgba.len() {
                rgba[dst_off..dst_off + 64].copy_from_slice(&tile[src_off..src_off + 64]);
            }
        }
    }
    let mut png_buf = Vec::with_capacity((apx as usize) * (apx as usize) / 2);
    let enc = PngEncoder::new_with_quality(
        &mut png_buf,
        image::codecs::png::CompressionType::Fast,
        image::codecs::png::FilterType::Sub,
    );
    let _ = enc.write_image(&rgba, apx, apx, ColorType::Rgba8.into());
    (rgba, png_buf)
}

/// Resolve the dedicated local drop-in client `.jar` directory (`<ouranix_root>/client_jars`).
pub fn client_jars_dir_for_assets(assets_dir: &Path) -> PathBuf {
    let base = assets_dir.parent().unwrap_or_else(|| Path::new("."));
    let candidate = base.join("client_jars");
    fs::canonicalize(base)
        .map(|canon| crate::io_guard::strip_win_verbatim_prefix(&canon).join("client_jars"))
        .unwrap_or(candidate)
}

pub fn jar_contains_vanilla_block_textures(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if meta.len() == 0 || meta.len() > crate::io_guard::MAX_MC_JAR_BYTES {
        return false;
    }
    let Ok(f) = fs::File::open(path) else {
        return false;
    };
    let Ok(mut zf) = ZipArchive::new(f) else {
        return false;
    };
    zf.by_name("assets/minecraft/textures/block/stone.png").is_ok()
}

pub fn jar_bytes_contain_vanilla_block_textures(bytes: &[u8]) -> bool {
    if bytes.is_empty() || (bytes.len() as u64) > crate::io_guard::MAX_MC_JAR_BYTES {
        return false;
    }
    let Ok(mut zf) = ZipArchive::new(std::io::Cursor::new(bytes)) else {
        return false;
    };
    zf.by_name("assets/minecraft/textures/block/stone.png").is_ok()
}

/// Scan the dedicated `<ouranix_root>/client_jars/` directory (and immediate 1-level subdirs)
/// for user-supplied Minecraft client `.jar` files, returning the highest-scoring valid `.jar`.
pub fn scan_client_jars_dir(dir: &Path) -> Option<PathBuf> {
    let rd = fs::read_dir(dir).ok()?;
    let mut candidates: Vec<PathBuf> = Vec::new();
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_file()
            && p.extension()
                .and_then(|s| s.to_str())
                .map(|e| e.eq_ignore_ascii_case("jar"))
                .unwrap_or(false)
        {
            candidates.push(p);
        } else if p.is_dir()
            && let Ok(sub) = fs::read_dir(&p) {
                for se in sub.flatten() {
                    let sp = se.path();
                    if sp.is_file()
                        && sp
                            .extension()
                            .and_then(|s| s.to_str())
                            .map(|e| e.eq_ignore_ascii_case("jar"))
                            .unwrap_or(false)
                    {
                        candidates.push(sp);
                    }
                }
            }
    }
    candidates.sort_by(|a, b| {
        let ma = fs::metadata(a).and_then(|m| m.modified()).ok();
        let mb = fs::metadata(b).and_then(|m| m.modified()).ok();
        jar_version_score(b)
            .cmp(&jar_version_score(a))
            .then_with(|| mb.cmp(&ma))
            .then_with(|| b.cmp(a))
    });
    candidates
        .into_iter()
        .take(24)
        .find(|cand| jar_contains_vanilla_block_textures(cand))
}

const ATLAS_EXTRACTOR_VERSION: &str = "v2";

fn jar_stamp(path: &Path) -> String {
    let meta = fs::metadata(path).ok();
    let len = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let mtime = meta
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("client.jar");
    format!("{}|{}|{}|{}", ATLAS_EXTRACTOR_VERSION, name, len, mtime)
}

fn discover_explicit_or_folder_mc_jar(client_jars_dir: &Path) -> Option<(PathBuf, &'static str)> {
    if let Some(ref p) = *jar_override_lock().read()
        && p.is_file() && jar_contains_vanilla_block_textures(p) {
            return Some((p.clone(), "CLI --mc-jar"));
        }
    if let Ok(env_p) = std::env::var("OURANIX_MC_JAR") {
        let p = PathBuf::from(env_p.trim());
        if p.is_file() && jar_contains_vanilla_block_textures(&p) {
            return Some((p, "OURANIX_MC_JAR"));
        }
    }
    if let Some(p) = scan_client_jars_dir(client_jars_dir) {
        return Some((p, "Client JAR Folder"));
    }
    None
}

fn jar_version_score(path: &Path) -> u32 {
    let s = path.to_string_lossy().to_ascii_lowercase();
    if s.contains("1.21.11") {
        1000
    } else if s.contains("26.") {
        950
    } else if s.contains("1.21.") {
        800
    } else if s.contains("1.20.") {
        600
    } else {
        300
    }
}

/// Discover a legitimately installed local Minecraft client `.jar` on the user's own machine.
/// Never downloads anything from the internet; only reads local launcher caches or explicit `--mc-jar`.
pub fn discover_local_mc_jar() -> Option<PathBuf> {
    if let Some(ref p) = *jar_override_lock().read()
        && p.is_file() && jar_contains_vanilla_block_textures(p) {
            return Some(p.clone());
        }
    if let Ok(env_p) = std::env::var("OURANIX_MC_JAR") {
        let p = PathBuf::from(env_p.trim());
        if p.is_file() && jar_contains_vanilla_block_textures(&p) {
            return Some(p);
        }
    }
    AUTO_MC_JAR_CACHE.get_or_init(scan_launcher_mc_jars).clone()
}

fn scan_launcher_mc_jars() -> Option<PathBuf> {

    let mut search_roots: Vec<PathBuf> = Vec::new();
    if let Ok(appdata) = std::env::var("APPDATA") {
        let ad = PathBuf::from(appdata);
        search_roots.push(ad.join(".minecraft").join("versions"));
        search_roots.push(ad.join("PrismLauncher").join("libraries").join("com").join("mojang").join("minecraft"));
        search_roots.push(ad.join("ModrinthApp").join("meta").join("versions"));
    }
    if let Ok(home) = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")) {
        let h = PathBuf::from(home);
        search_roots.push(h.join(".gradle").join("caches").join("fabric-loom"));
        search_roots.push(h.join(".minecraft").join("versions"));
        search_roots.push(h.join("Library").join("Application Support").join("minecraft").join("versions"));
        search_roots.push(
            h.join("Library")
                .join("Application Support")
                .join("PrismLauncher")
                .join("libraries")
                .join("com")
                .join("mojang")
                .join("minecraft"),
        );
        search_roots.push(
            h.join("Library")
                .join("Application Support")
                .join("ModrinthApp")
                .join("meta")
                .join("versions"),
        );
    }

    let mut candidates: Vec<PathBuf> = Vec::new();
    for root in search_roots {
        let Ok(rd) = fs::read_dir(&root) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_file() && p.extension().and_then(|s| s.to_str()).map(|e| e.eq_ignore_ascii_case("jar")).unwrap_or(false) {
                candidates.push(p);
            } else if p.is_dir()
                && let Ok(sub) = fs::read_dir(&p) {
                    for se in sub.flatten() {
                        let sp = se.path();
                        if sp.is_file()
                            && sp
                                .extension()
                                .and_then(|s| s.to_str())
                                .map(|e| e.eq_ignore_ascii_case("jar"))
                                .unwrap_or(false)
                        {
                            candidates.push(sp);
                        }
                    }
                }
        }
    }

    candidates.sort_by(|a, b| jar_version_score(b).cmp(&jar_version_score(a)).then_with(|| b.cmp(a)));
    candidates
        .into_iter()
        .take(24)
        .find(|cand| jar_contains_vanilla_block_textures(cand))
}

/// Load the base 16x16 texture atlas from local cache (`assets/atlas.png`), or auto-extract from
/// the user's own local Minecraft client `.jar`, or fall back to Ouranix's built-in 100% clean-room
/// procedural pixel-art atlas (zero Mojang copyrighted pixels redistributed).
pub fn load_or_synthesize_base_atlas(assets_dir: &Path) -> LoadedBaseAtlas {
    let allow_auto_jar = std::env::var("OURANIX_NO_AUTO_MC_JAR")
        .map(|v| v.trim() != "1" && !v.eq_ignore_ascii_case("true"))
        .unwrap_or(true);
    load_or_synthesize_base_atlas_ex(assets_dir, allow_auto_jar)
}

pub fn load_or_synthesize_base_atlas_ex(
    assets_dir: &Path,
    allow_auto_mc_jar: bool,
) -> LoadedBaseAtlas {
    load_or_synthesize_base_atlas_inner(assets_dir, allow_auto_mc_jar, None)
}

fn load_or_synthesize_base_atlas_inner(
    assets_dir: &Path,
    allow_auto_mc_jar: bool,
    explicit_override: Option<&Path>,
) -> LoadedBaseAtlas {
    let meta_path = assets_dir.join("atlas_meta.json");
    let atlas_path = assets_dir.join("atlas.png");
    let stamp_path = assets_dir.join(".atlas_jar_stamp");
    let client_jars_dir = client_jars_dir_for_assets(assets_dir);

    let meta_str = fs::read_to_string(&meta_path)
        .unwrap_or_else(|e| panic!("Failed to read {:?}: {}", meta_path, e));
    let base_meta_json: Value = serde_json::from_str(&meta_str).expect("Invalid atlas_meta.json");
    let base_grid = base_meta_json["grid_cols"].as_u64().unwrap_or(32) as u32;
    let tile_px = base_meta_json["tile_px"].as_u64().unwrap_or(16) as u32;
    let base_tile_count = base_meta_json["tile_count"]
        .as_u64()
        .unwrap_or((base_grid * base_grid) as u64) as usize;
    let atlas_px = base_grid * tile_px;

    let mut vanilla_block_tiles = HashMap::new();
    if let Some(blks) = base_meta_json.get("blocks").and_then(|v| v.as_object()) {
        for (k, v) in blks {
            let top = v["top"].as_u64().unwrap_or(0) as u16;
            let side = v["side"].as_u64().unwrap_or(0) as u16;
            let bot = v["bottom"].as_u64().unwrap_or(0) as u16;
            let rgb = [
                v["rgb"][0].as_u64().unwrap_or(150) as u8,
                v["rgb"][1].as_u64().unwrap_or(150) as u8,
                v["rgb"][2].as_u64().unwrap_or(150) as u8,
            ];
            vanilla_block_tiles.insert(k.clone(), (top, side, bot, rgb));
        }
    }

    // Priority 1 & 2: Explicit `--mc-jar` / `OURANIX_MC_JAR` OR dedicated `<root>/client_jars/` folder!
    let preferred_jar = if let Some(p) = explicit_override {
        if jar_contains_vanilla_block_textures(p) {
            Some((p.to_path_buf(), "CLI --mc-jar"))
        } else {
            discover_explicit_or_folder_mc_jar(&client_jars_dir)
        }
    } else {
        discover_explicit_or_folder_mc_jar(&client_jars_dir)
    };
    let stamp_prefix = format!("{}|", ATLAS_EXTRACTOR_VERSION);
    let cache_matches_preferred = match &preferred_jar {
        Some((jp, _)) => {
            atlas_path.is_file()
                && fs::read_to_string(&stamp_path)
                    .map(|s| s.trim() == jar_stamp(jp))
                    .unwrap_or(false)
        }
        None => {
            atlas_path.is_file()
                && (!stamp_path.is_file()
                    || fs::read_to_string(&stamp_path)
                        .map(|s| s.trim().starts_with(&stamp_prefix))
                        .unwrap_or(false))
        }
    };

    // Fast path: reuse local gitignored `assets/atlas.png` cache if no newer/different priority `.jar` is waiting!
    if cache_matches_preferred
        && let Ok(raw_png) = fs::read(&atlas_path)
            && let Ok(dyn_img) = crate::io_guard::decode_image_standard(&raw_png) {
                let img = dyn_img.to_rgba8();
                let (aw, ah) = img.dimensions();
                if aw >= atlas_px && ah >= atlas_px {
                    let raw_rgba = img.into_raw();
                    let mut base_tiles: Vec<[u8; 1024]> = Vec::with_capacity(base_tile_count);
                    for tidx in 0..base_tile_count {
                        let tx = (tidx as u32) % base_grid;
                        let ty = (tidx as u32) / base_grid;
                        let mut tile = [0u8; 1024];
                        for py in 0..16u32 {
                            let src_off = (((ty * 16 + py) * aw + tx * 16) * 4) as usize;
                            let dst_off = (py * 16 * 4) as usize;
                            if src_off + 64 <= raw_rgba.len() {
                                tile[dst_off..dst_off + 64]
                                    .copy_from_slice(&raw_rgba[src_off..src_off + 64]);
                            }
                        }
                        base_tiles.push(tile);
                    }
                    let src_lbl = match &preferred_jar {
                        Some((jp, origin)) => {
                            let jn = jp.file_name().and_then(|s| s.to_str()).unwrap_or("client.jar");
                            format!("{} ({}, cached)", origin, jn)
                        }
                        None => "Local Cache (assets/atlas.png)".to_string(),
                    };
                    return LoadedBaseAtlas {
                        grid_cols: base_grid,
                        tile_px,
                        atlas_px,
                        tile_count: base_tile_count,
                        base_tiles,
                        atlas_rgba: raw_rgba,
                        atlas_png_bytes: raw_png,
                        meta_str,
                        base_meta_json,
                        vanilla_block_tiles,
                        source_label: src_lbl,
                        is_procedural_fallback: false,
                        client_jars_dir,
                    };
                }
            }

    // Cached 100% clean-room procedural 16x16 material pixel-art base tiles (O(1) repeat loads!)
    assert_eq!(tile_px, 16, "atlas_meta.json tile_px must be 16 for base atlas synthesis");
    let (meta_h1, meta_h2) = hash_bytes_128(meta_str.as_bytes());
    let cache_key = (base_grid, tile_px, base_tile_count, meta_h1, meta_h2);
    let (mut base_tiles, cached_rgba, cached_png) = {
        let guard = procedural_cache_lock().read();
        if let Some(hit) = guard.get(&cache_key) {
            hit.clone()
        } else {
            drop(guard);
            let tiles = synthesize_cleanroom_procedural_tiles(&base_meta_json, base_tile_count);
            let (rgba, png) = pack_tiles_rgba_and_png(&tiles, base_grid, tile_px);
            procedural_cache_lock()
                .write()
                .insert(cache_key, (tiles.clone(), rgba.clone(), png.clone()));
            (tiles, rgba, png)
        }
    };
    let source_label =
        "Clean-Room Procedural Atlas (0 Mojang pixel assets; palette calibrated from block-average RGB metadata; drop a Minecraft client .jar into client_jars/ or pass --mc-jar)"
            .to_string();

    // Extract locally from Priority 1/2 (`--mc-jar` / `OURANIX_MC_JAR` / `client_jars/`) OR Priority 4 (standard launchers)
    let chosen_jar: Option<(PathBuf, &'static str)> = preferred_jar.or_else(|| {
        if allow_auto_mc_jar {
            discover_local_mc_jar().map(|p| (p, "Local Minecraft Launcher JAR"))
        } else {
            None
        }
    });

    if let Some((jar_path, origin_label)) = chosen_jar
        && let Ok(jar_bytes) = crate::io_guard::read_file_bounded(
            &jar_path,
            crate::io_guard::MAX_MC_JAR_BYTES,
            "local Minecraft client jar",
        ) {
            let jar_name = jar_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("minecraft-client.jar")
                .to_string();
            if let Ok(overlay) = crate::resource_pack::parse_resource_pack_zip(
                &jar_bytes,
                &jar_name,
                &vanilla_block_tiles,
                base_tile_count,
                16,
            )
                && overlay.info.replaced_tiles >= 64 {
                    for (&tidx, px) in &overlay.tile_overrides {
                        let idx = tidx as usize;
                        if idx < base_tiles.len() && px.len() == 1024 {
                            base_tiles[idx].copy_from_slice(px);
                        }
                    }
                    let (atlas_rgba, atlas_png_bytes) =
                        pack_tiles_rgba_and_png(&base_tiles, base_grid, tile_px);
                    // Best-effort local disk cache (gitignored) + jar stamp so future startups take ~5ms
                    let _ = crate::projects::write_file_atomic(&atlas_path, &atlas_png_bytes, false);
                    let _ = crate::projects::write_file_atomic(
                        &stamp_path,
                        jar_stamp(&jar_path).as_bytes(),
                        false,
                    );
                    let resolved_label = format!(
                        "{} ({}, {} tiles extracted locally)",
                        origin_label, jar_name, overlay.info.replaced_tiles
                    );
                    return LoadedBaseAtlas {
                        grid_cols: base_grid,
                        tile_px,
                        atlas_px,
                        tile_count: base_tile_count,
                        base_tiles,
                        atlas_rgba,
                        atlas_png_bytes,
                        meta_str,
                        base_meta_json,
                        vanilla_block_tiles,
                        source_label: resolved_label,
                        is_procedural_fallback: false,
                        client_jars_dir,
                    };
                }
        }

    LoadedBaseAtlas {
        grid_cols: base_grid,
        tile_px,
        atlas_px,
        tile_count: base_tile_count,
        base_tiles,
        atlas_rgba: cached_rgba,
        atlas_png_bytes: cached_png,
        meta_str,
        base_meta_json,
        vanilla_block_tiles,
        source_label,
        is_procedural_fallback: true,
        client_jars_dir,
    }
}

/// Quick validation check for PNG magic bytes (used in tests & sanity assertions).
pub fn is_valid_png_bytes(bytes: &[u8]) -> bool {
    bytes.len() > 24
        && &bytes[..8] == b"\x89PNG\r\n\x1a\n"
        && crate::io_guard::decode_image_standard(bytes).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cleanroom_procedural_atlas_synthesizes_without_atlas_png() {
        let src_meta = Path::new("assets").join("atlas_meta.json");
        assert!(src_meta.is_file(), "assets/atlas_meta.json must exist");

        // Create an isolated assets dir containing ONLY `atlas_meta.json` (NO `atlas.png`!)
        let tmp = std::env::temp_dir().join(format!(
            "ouranix_cleanroom_atlas_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let tmp_assets = tmp.join("assets");
        let tmp_mods = tmp.join("mods");
        fs::create_dir_all(&tmp_assets).unwrap();
        fs::copy(&src_meta, tmp_assets.join("atlas_meta.json")).unwrap();
        assert!(!tmp_assets.join("atlas.png").exists());

        // Force pure clean-room procedural synthesis (disable local MC JAR auto-detect)
        let loaded = load_or_synthesize_base_atlas_ex(&tmp_assets, false);
        assert!(loaded.source_label.contains("Clean-Room Procedural Atlas"));
        assert_eq!(loaded.tile_px, 16);
        assert!(loaded.tile_count >= 700);
        assert_eq!(
            loaded.atlas_rgba.len(),
            (loaded.atlas_px as usize) * (loaded.atlas_px as usize) * 4
        );
        assert!(is_valid_png_bytes(&loaded.atlas_png_bytes), "Synthesized PNG must decode cleanly");
        // Must NOT write procedural fallback PNG to disk so local MC JAR auto-upgrade stays clean
        assert!(!tmp_assets.join("atlas.png").exists());

        // Verify distinct material textures: stone_bricks opaque, glass translucent, grass_block top green
        let &(sb_top, _, _, _) = loaded.vanilla_block_tiles.get("stone_bricks").unwrap();
        let sb_tile = &loaded.base_tiles[sb_top as usize];
        assert!(sb_tile.as_chunks::<4>().0.iter().all(|px| px[3] == 255), "stone_bricks must be opaque");

        let &(gl_top, _, _, _) = loaded.vanilla_block_tiles.get("glass").unwrap();
        let gl_tile = &loaded.base_tiles[gl_top as usize];
        let center_alpha = gl_tile[((8 * 16 + 8) * 4) + 3];
        assert!(center_alpha < 150, "glass interior must be translucent, got alpha={}", center_alpha);

        // Verify Palette::load & ModRegistry::init both succeed cleanly without `atlas.png` on disk
        let pal = crate::palette::Palette::load(&tmp_assets);
        assert!(pal.atlas_rgba.len() == loaded.atlas_rgba.len());
        let reg = crate::mods::ModRegistry::init(tmp_assets.clone(), tmp_mods);
        assert!(is_valid_png_bytes(&reg.atlas_png_bytes));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_extracts_from_synthetic_minimal_mc_jar() {
        use std::io::Write;
        use zip::write::SimpleFileOptions;
        use zip::ZipWriter;

        let src_meta = Path::new("assets").join("atlas_meta.json");
        let meta_str = fs::read_to_string(&src_meta).unwrap();
        let meta_json: Value = serde_json::from_str(&meta_str).unwrap();
        let blocks = meta_json["blocks"].as_object().unwrap();

        let tmp = std::env::temp_dir().join(format!(
            "ouranix_synth_jar_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let tmp_assets = tmp.join("assets");
        fs::create_dir_all(&tmp_assets).unwrap();
        fs::copy(&src_meta, tmp_assets.join("atlas_meta.json")).unwrap();

        // Synthesize a minimal client .jar with 72 valid 16x16 block PNGs (including stone = [42,173,211])
        let make_solid_png = |rgba: [u8; 4]| -> Vec<u8> {
            let mut raw = [0u8; 16 * 16 * 4];
            for px in raw.as_chunks_mut::<4>().0 {
                px.copy_from_slice(&rgba);
            }
            let mut png = Vec::new();
            let enc = PngEncoder::new(&mut png);
            enc.write_image(&raw, 16, 16, ColorType::Rgba8.into()).unwrap();
            png
        };
        let stone_png = make_solid_png([42, 173, 211, 255]);
        let other_png = make_solid_png([120, 140, 160, 255]);

        let jar_path = tmp.join("synthetic-1.21.11.jar");
        {
            let f = fs::File::create(&jar_path).unwrap();
            let mut zw = ZipWriter::new(f);
            let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
            zw.start_file("assets/minecraft/textures/block/stone.png", opts).unwrap();
            zw.write_all(&stone_png).unwrap();
            let mut added = 1usize;
            for (k, v) in blocks {
                let top = v["top"].as_u64().unwrap_or(0);
                let side = v["side"].as_u64().unwrap_or(1);
                let bot = v["bottom"].as_u64().unwrap_or(2);
                if k == "stone" || top != side || side != bot || added >= 160 {
                    continue;
                }
                if k.ends_with("_stairs")
                    || k.ends_with("_slab")
                    || k.ends_with("_wall")
                    || k.ends_with("_fence")
                    || k.ends_with("_gate")
                    || k.ends_with("_button")
                    || k.ends_with("_pressure_plate")
                    || k.ends_with("_carpet")
                    || k.ends_with("_pane")
                {
                    continue;
                }
                let entry_name = format!("assets/minecraft/textures/block/{}.png", k);
                zw.start_file(entry_name, opts).unwrap();
                zw.write_all(&other_png).unwrap();
                added += 1;
            }
            zw.finish().unwrap();
        }

        let loaded = load_or_synthesize_base_atlas_inner(&tmp_assets, true, Some(&jar_path));

        assert!(
            !loaded.is_procedural_fallback && loaded.source_label.contains("CLI --mc-jar"),
            "Expected CLI --mc-jar extraction, got: {}",
            loaded.source_label
        );
        let &(st_top, _, _, _) = loaded.vanilla_block_tiles.get("stone").unwrap();
        let st_px = &loaded.base_tiles[st_top as usize][0..4];
        assert_eq!(st_px, &[42, 173, 211, 255], "Extracted stone tile must reflect local JAR pixel!");
        assert!(tmp_assets.join("atlas.png").is_file(), "Local cache should be written under tmp assets");

        // Also verify dedicated `<root>/client_jars/` folder takes priority over procedural fallback even when allow_auto_mc_jar=false!
        let _ = fs::remove_file(tmp_assets.join("atlas.png"));
        let _ = fs::remove_file(tmp_assets.join(".atlas_jar_stamp"));
        let fallback_first = load_or_synthesize_base_atlas_ex(&tmp_assets, false);
        assert!(fallback_first.is_procedural_fallback, "Empty client_jars/ must report is_procedural_fallback=true");

        let cj_dir = tmp.join("client_jars");
        fs::create_dir_all(&cj_dir).unwrap();
        fs::copy(&jar_path, cj_dir.join("1.21.11.jar")).unwrap();
        let loaded_folder = load_or_synthesize_base_atlas_ex(&tmp_assets, false);
        assert!(
            !loaded_folder.is_procedural_fallback && loaded_folder.source_label.contains("Client JAR Folder"),
            "Expected Client JAR Folder priority extraction, got: {}",
            loaded_folder.source_label
        );
        assert_eq!(&loaded_folder.base_tiles[st_top as usize][0..4], &[42, 173, 211, 255]);
        assert!(
            fs::read_to_string(tmp_assets.join(".atlas_jar_stamp"))
                .unwrap()
                .starts_with("v2|"),
            "written .atlas_jar_stamp must include v2 extractor version"
        );

        // Stale v1 stamp (without `v2|` prefix) must invalidate cached atlas.png and re-extract!
        fs::write(tmp_assets.join(".atlas_jar_stamp"), "1.21.11.jar|123|456").unwrap();
        let reloaded = load_or_synthesize_base_atlas_ex(&tmp_assets, false);
        assert!(
            reloaded.source_label.contains("tiles extracted locally"),
            "stale v1 stamp must trigger re-extraction, got: {}",
            reloaded.source_label
        );

        let _ = fs::remove_dir_all(&tmp);
    }
}
