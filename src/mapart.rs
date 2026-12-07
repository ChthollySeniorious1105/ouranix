use crate::world::World;
use base64::Engine;
use image::{ImageBuffer, Rgba, imageops::FilterType};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::time::Instant;

// ============================================================================
// Official Minecraft Java Edition 1.21.11 MapColor Palette (60 Base Colors × 3 Shades = 180 Colors!)
// Shade multipliers match vanilla MapColor.Brightness exactly:
//   Shade 0 (LOW / step DOWN south):  rgb * 180 / 255
//   Shade 1 (NORMAL / flat):          rgb * 220 / 255
//   Shade 2 (HIGH / step UP south):   rgb * 255 / 255
// ============================================================================

#[derive(Clone, Copy)]
struct MapColorDef {
    rgb: [u8; 3],
    block_full: &'static str,
    block_carpet: Option<&'static str>,
    block_concrete_terra: Option<&'static str>,
    block_wool: Option<&'static str>,
}

const MAP_COLORS: &[MapColorDef] = &[
    MapColorDef {
        rgb: [127, 178, 56],
        block_full: "slime_block",
        block_carpet: Some("grass_block"),
        block_concrete_terra: None,
        block_wool: None,
    },
    MapColorDef {
        rgb: [247, 233, 163],
        block_full: "birch_planks",
        block_carpet: Some("birch_planks"),
        block_concrete_terra: None,
        block_wool: None,
    },
    MapColorDef {
        rgb: [199, 199, 199],
        block_full: "mushroom_stem",
        block_carpet: Some("mushroom_stem"),
        block_concrete_terra: None,
        block_wool: None,
    },
    MapColorDef {
        rgb: [255, 0, 0],
        block_full: "redstone_block",
        block_carpet: None,
        block_concrete_terra: None,
        block_wool: None,
    },
    MapColorDef {
        rgb: [160, 160, 255],
        block_full: "packed_ice",
        block_carpet: Some("packed_ice"),
        block_concrete_terra: None,
        block_wool: None,
    },
    MapColorDef {
        rgb: [167, 167, 167],
        block_full: "iron_block",
        block_carpet: Some("iron_block"),
        block_concrete_terra: None,
        block_wool: None,
    },
    MapColorDef {
        rgb: [0, 124, 0],
        block_full: "oak_leaves[persistent=true]",
        block_carpet: Some("oak_leaves[persistent=true]"),
        block_concrete_terra: None,
        block_wool: None,
    },
    MapColorDef {
        rgb: [255, 255, 255],
        block_full: "white_concrete",
        block_carpet: Some("white_carpet"),
        block_concrete_terra: Some("white_concrete"),
        block_wool: Some("white_wool"),
    },
    MapColorDef {
        rgb: [164, 168, 184],
        block_full: "clay",
        block_carpet: Some("clay"),
        block_concrete_terra: None,
        block_wool: None,
    },
    MapColorDef {
        rgb: [151, 109, 77],
        block_full: "granite",
        block_carpet: Some("granite"),
        block_concrete_terra: None,
        block_wool: None,
    },
    MapColorDef {
        rgb: [112, 112, 112],
        block_full: "stone",
        block_carpet: Some("cobblestone"),
        block_concrete_terra: None,
        block_wool: None,
    },
    MapColorDef {
        rgb: [143, 119, 72],
        block_full: "oak_planks",
        block_carpet: Some("oak_planks"),
        block_concrete_terra: None,
        block_wool: None,
    },
    MapColorDef {
        rgb: [255, 252, 245],
        block_full: "quartz_block",
        block_carpet: Some("diorite"),
        block_concrete_terra: None,
        block_wool: None,
    },
    MapColorDef {
        rgb: [216, 127, 51],
        block_full: "orange_concrete",
        block_carpet: Some("orange_carpet"),
        block_concrete_terra: Some("orange_concrete"),
        block_wool: Some("orange_wool"),
    },
    MapColorDef {
        rgb: [178, 76, 216],
        block_full: "magenta_concrete",
        block_carpet: Some("magenta_carpet"),
        block_concrete_terra: Some("magenta_concrete"),
        block_wool: Some("magenta_wool"),
    },
    MapColorDef {
        rgb: [102, 153, 216],
        block_full: "light_blue_concrete",
        block_carpet: Some("light_blue_carpet"),
        block_concrete_terra: Some("light_blue_concrete"),
        block_wool: Some("light_blue_wool"),
    },
    MapColorDef {
        rgb: [229, 229, 51],
        block_full: "yellow_concrete",
        block_carpet: Some("yellow_carpet"),
        block_concrete_terra: Some("yellow_concrete"),
        block_wool: Some("yellow_wool"),
    },
    MapColorDef {
        rgb: [127, 204, 25],
        block_full: "lime_concrete",
        block_carpet: Some("lime_carpet"),
        block_concrete_terra: Some("lime_concrete"),
        block_wool: Some("lime_wool"),
    },
    MapColorDef {
        rgb: [242, 127, 165],
        block_full: "pink_concrete",
        block_carpet: Some("pink_carpet"),
        block_concrete_terra: Some("pink_concrete"),
        block_wool: Some("pink_wool"),
    },
    MapColorDef {
        rgb: [76, 76, 76],
        block_full: "gray_concrete",
        block_carpet: Some("gray_carpet"),
        block_concrete_terra: Some("gray_concrete"),
        block_wool: Some("gray_wool"),
    },
    MapColorDef {
        rgb: [153, 153, 153],
        block_full: "light_gray_concrete",
        block_carpet: Some("light_gray_carpet"),
        block_concrete_terra: Some("light_gray_concrete"),
        block_wool: Some("light_gray_wool"),
    },
    MapColorDef {
        rgb: [76, 127, 153],
        block_full: "cyan_concrete",
        block_carpet: Some("cyan_carpet"),
        block_concrete_terra: Some("cyan_concrete"),
        block_wool: Some("cyan_wool"),
    },
    MapColorDef {
        rgb: [127, 63, 178],
        block_full: "purple_concrete",
        block_carpet: Some("purple_carpet"),
        block_concrete_terra: Some("purple_concrete"),
        block_wool: Some("purple_wool"),
    },
    MapColorDef {
        rgb: [51, 76, 178],
        block_full: "blue_concrete",
        block_carpet: Some("blue_carpet"),
        block_concrete_terra: Some("blue_concrete"),
        block_wool: Some("blue_wool"),
    },
    MapColorDef {
        rgb: [102, 76, 51],
        block_full: "brown_concrete",
        block_carpet: Some("brown_carpet"),
        block_concrete_terra: Some("brown_concrete"),
        block_wool: Some("brown_wool"),
    },
    MapColorDef {
        rgb: [102, 127, 51],
        block_full: "green_concrete",
        block_carpet: Some("green_carpet"),
        block_concrete_terra: Some("green_concrete"),
        block_wool: Some("green_wool"),
    },
    MapColorDef {
        rgb: [153, 51, 51],
        block_full: "red_concrete",
        block_carpet: Some("red_carpet"),
        block_concrete_terra: Some("red_concrete"),
        block_wool: Some("red_wool"),
    },
    MapColorDef {
        rgb: [25, 25, 25],
        block_full: "black_concrete",
        block_carpet: Some("black_carpet"),
        block_concrete_terra: Some("black_concrete"),
        block_wool: Some("black_wool"),
    },
    MapColorDef {
        rgb: [250, 238, 77],
        block_full: "gold_block",
        block_carpet: None,
        block_concrete_terra: None,
        block_wool: None,
    },
    MapColorDef {
        rgb: [92, 219, 213],
        block_full: "prismarine_bricks",
        block_carpet: Some("prismarine_bricks"),
        block_concrete_terra: None,
        block_wool: None,
    },
    MapColorDef {
        rgb: [74, 128, 255],
        block_full: "lapis_block",
        block_carpet: None,
        block_concrete_terra: None,
        block_wool: None,
    },
    MapColorDef {
        rgb: [0, 217, 58],
        block_full: "emerald_block",
        block_carpet: None,
        block_concrete_terra: None,
        block_wool: None,
    },
    MapColorDef {
        rgb: [129, 86, 49],
        block_full: "spruce_planks",
        block_carpet: Some("spruce_planks"),
        block_concrete_terra: None,
        block_wool: None,
    },
    MapColorDef {
        rgb: [112, 2, 0],
        block_full: "nether_bricks",
        block_carpet: Some("netherrack"),
        block_concrete_terra: None,
        block_wool: None,
    },
    MapColorDef {
        rgb: [209, 177, 161],
        block_full: "white_terracotta",
        block_carpet: Some("white_terracotta"),
        block_concrete_terra: Some("white_terracotta"),
        block_wool: None,
    },
    MapColorDef {
        rgb: [159, 82, 36],
        block_full: "orange_terracotta",
        block_carpet: Some("orange_terracotta"),
        block_concrete_terra: Some("orange_terracotta"),
        block_wool: None,
    },
    MapColorDef {
        rgb: [149, 87, 108],
        block_full: "magenta_terracotta",
        block_carpet: Some("magenta_terracotta"),
        block_concrete_terra: Some("magenta_terracotta"),
        block_wool: None,
    },
    MapColorDef {
        rgb: [112, 108, 138],
        block_full: "light_blue_terracotta",
        block_carpet: Some("light_blue_terracotta"),
        block_concrete_terra: Some("light_blue_terracotta"),
        block_wool: None,
    },
    MapColorDef {
        rgb: [186, 133, 36],
        block_full: "yellow_terracotta",
        block_carpet: Some("yellow_terracotta"),
        block_concrete_terra: Some("yellow_terracotta"),
        block_wool: None,
    },
    MapColorDef {
        rgb: [103, 117, 53],
        block_full: "lime_terracotta",
        block_carpet: Some("lime_terracotta"),
        block_concrete_terra: Some("lime_terracotta"),
        block_wool: None,
    },
    MapColorDef {
        rgb: [160, 77, 78],
        block_full: "pink_terracotta",
        block_carpet: Some("pink_terracotta"),
        block_concrete_terra: Some("pink_terracotta"),
        block_wool: None,
    },
    MapColorDef {
        rgb: [57, 41, 35],
        block_full: "gray_terracotta",
        block_carpet: Some("gray_terracotta"),
        block_concrete_terra: Some("gray_terracotta"),
        block_wool: None,
    },
    MapColorDef {
        rgb: [135, 107, 98],
        block_full: "light_gray_terracotta",
        block_carpet: Some("light_gray_terracotta"),
        block_concrete_terra: Some("light_gray_terracotta"),
        block_wool: None,
    },
    MapColorDef {
        rgb: [87, 92, 92],
        block_full: "cyan_terracotta",
        block_carpet: Some("cyan_terracotta"),
        block_concrete_terra: Some("cyan_terracotta"),
        block_wool: None,
    },
    MapColorDef {
        rgb: [122, 73, 88],
        block_full: "purple_terracotta",
        block_carpet: Some("purple_terracotta"),
        block_concrete_terra: Some("purple_terracotta"),
        block_wool: None,
    },
    MapColorDef {
        rgb: [76, 62, 92],
        block_full: "blue_terracotta",
        block_carpet: Some("blue_terracotta"),
        block_concrete_terra: Some("blue_terracotta"),
        block_wool: None,
    },
    MapColorDef {
        rgb: [76, 50, 35],
        block_full: "brown_terracotta",
        block_carpet: Some("brown_terracotta"),
        block_concrete_terra: Some("brown_terracotta"),
        block_wool: None,
    },
    MapColorDef {
        rgb: [76, 82, 42],
        block_full: "green_terracotta",
        block_carpet: Some("green_terracotta"),
        block_concrete_terra: Some("green_terracotta"),
        block_wool: None,
    },
    MapColorDef {
        rgb: [142, 60, 46],
        block_full: "red_terracotta",
        block_carpet: Some("red_terracotta"),
        block_concrete_terra: Some("red_terracotta"),
        block_wool: None,
    },
    MapColorDef {
        rgb: [37, 22, 16],
        block_full: "black_terracotta",
        block_carpet: Some("black_terracotta"),
        block_concrete_terra: Some("black_terracotta"),
        block_wool: None,
    },
    MapColorDef {
        rgb: [189, 48, 49],
        block_full: "crimson_nylium",
        block_carpet: Some("crimson_nylium"),
        block_concrete_terra: None,
        block_wool: None,
    },
    MapColorDef {
        rgb: [148, 63, 97],
        block_full: "crimson_planks",
        block_carpet: Some("crimson_planks"),
        block_concrete_terra: None,
        block_wool: None,
    },
    MapColorDef {
        rgb: [92, 25, 29],
        block_full: "crimson_hyphae",
        block_carpet: Some("crimson_hyphae"),
        block_concrete_terra: None,
        block_wool: None,
    },
    MapColorDef {
        rgb: [22, 126, 134],
        block_full: "warped_nylium",
        block_carpet: Some("warped_nylium"),
        block_concrete_terra: None,
        block_wool: None,
    },
    MapColorDef {
        rgb: [58, 142, 140],
        block_full: "warped_planks",
        block_carpet: Some("warped_planks"),
        block_concrete_terra: None,
        block_wool: None,
    },
    MapColorDef {
        rgb: [86, 44, 62],
        block_full: "warped_hyphae",
        block_carpet: Some("warped_hyphae"),
        block_concrete_terra: None,
        block_wool: None,
    },
    MapColorDef {
        rgb: [20, 180, 133],
        block_full: "warped_wart_block",
        block_carpet: Some("warped_wart_block"),
        block_concrete_terra: None,
        block_wool: None,
    },
    MapColorDef {
        rgb: [100, 100, 100],
        block_full: "deepslate",
        block_carpet: Some("cobbled_deepslate"),
        block_concrete_terra: None,
        block_wool: None,
    },
    MapColorDef {
        rgb: [216, 175, 147],
        block_full: "raw_iron_block",
        block_carpet: None,
        block_concrete_terra: None,
        block_wool: None,
    },
    MapColorDef {
        rgb: [127, 167, 150],
        block_full: "verdant_froglight",
        block_carpet: None,
        block_concrete_terra: None,
        block_wool: None,
    },
];

#[derive(Debug, Clone)]
pub struct MapArtConfig {
    pub maps_x: u32,            // 1..=8 (each map = 128 blocks wide)
    pub maps_z: u32,            // 1..=8 (each map = 128 blocks tall)
    pub mode: String,           // "valley" | "classic" | "flat"
    pub dither: String,         // "floyd_steinberg" | "atkinson" | "bayer" | "none"
    pub preset: String,         // "full" | "survival_carpet" | "concrete_terracotta" | "wool_only"
    pub fit: String,            // "cover" | "contain" | "stretch"
    pub brightness: f32,        // -0.5..=0.5 (default 0.0)
    pub contrast: f32,          // 0.5..=2.0 (default 1.0)
    pub saturation: f32,        // 0.0..=2.0 (default 1.0)
    pub max_height: i32, // 0 = unlimited; >0 caps staircase height (e.g. 240 for strict Vanilla 384)
    pub origin: [i32; 3], // world origin [x0, base_y, z0]
    pub align_grid: bool, // snap origin XZ to vanilla 128x128 map grid (128*n - 64)
    pub support_block: String, // block placed under carpets/gravity blocks (default "cobblestone")
    pub noobline_block: String, // north reference row block at z0-1 (default "cobblestone")
    pub clear_first: bool,
}

impl Default for MapArtConfig {
    fn default() -> Self {
        Self {
            maps_x: 1,
            maps_z: 1,
            mode: "valley".to_string(),
            dither: "floyd_steinberg".to_string(),
            preset: "full".to_string(),
            fit: "cover".to_string(),
            brightness: 0.0,
            contrast: 1.0,
            saturation: 1.0,
            max_height: 0,
            origin: [-64, 64, -64],
            align_grid: true,
            support_block: "cobblestone".to_string(),
            noobline_block: "cobblestone".to_string(),
            clear_first: false,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct MaterialCount {
    pub block: String,
    pub count: usize,
    pub stacks: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MapArtPreviewReport {
    pub maps_x: u32,
    pub maps_z: u32,
    pub width_blocks: u32,
    pub depth_blocks: u32,
    pub height_span: i32,
    pub min_y: i32,
    pub max_y: i32,
    pub mode: String,
    pub dither: String,
    pub preset: String,
    pub palette_colors: usize,
    pub total_blocks: usize,
    pub support_blocks: usize,
    pub noobline_blocks: usize,
    pub origin: [i32; 3],
    pub materials: Vec<MaterialCount>,
    pub preview_png_b64: String,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MapArtBuildReport {
    pub preview: MapArtPreviewReport,
    pub bounds: [i32; 6],
    pub dirty_chunks: usize,
    pub elapsed_ms: u64,
}

#[derive(Clone, Copy)]
struct ActiveEntry {
    rgb: [u8; 3],
    rgb_f: [f32; 3],
    oklab: [f32; 3],
    shade: u8, // 0=down, 1=flat, 2=up
    block: &'static str,
}

#[inline]
fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
fn rgb_f_to_oklab(r: f32, g: f32, b: f32) -> [f32; 3] {
    let lr = srgb_to_linear(r.clamp(0.0, 1.0));
    let lg = srgb_to_linear(g.clamp(0.0, 1.0));
    let lb = srgb_to_linear(b.clamp(0.0, 1.0));

    let l = (0.412_221_46 * lr + 0.536_332_55 * lg + 0.051_445_995 * lb)
        .max(0.0)
        .cbrt();
    let m = (0.211_903_5 * lr + 0.680_699_5 * lg + 0.107_396_96 * lb)
        .max(0.0)
        .cbrt();
    let s = (0.088_302_46 * lr + 0.281_718_85 * lg + 0.629_978_7 * lb)
        .max(0.0)
        .cbrt();

    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

fn build_active_palette(preset: &str, is_flat: bool) -> Vec<ActiveEntry> {
    let mut out = Vec::with_capacity(180);
    let shades: &[u8] = if is_flat { &[1] } else { &[0, 1, 2] };
    for def in MAP_COLORS {
        let block_opt = match preset {
            "survival_carpet" | "carpet" => def.block_carpet,
            "concrete_terracotta" | "concrete" => def.block_concrete_terra,
            "wool_only" | "wool" => def.block_wool,
            _ => Some(def.block_full),
        };
        let Some(block) = block_opt else { continue };
        for &sh in shades {
            let mul = match sh {
                0 => 180u32,
                1 => 220u32,
                _ => 255u32,
            };
            let r = ((def.rgb[0] as u32 * mul) / 255) as u8;
            let g = ((def.rgb[1] as u32 * mul) / 255) as u8;
            let b = ((def.rgb[2] as u32 * mul) / 255) as u8;
            let rf = r as f32 / 255.0;
            let gf = g as f32 / 255.0;
            let bf = b as f32 / 255.0;
            out.push(ActiveEntry {
                rgb: [r, g, b],
                rgb_f: [rf, gf, bf],
                oklab: rgb_f_to_oklab(rf, gf, bf),
                shade: sh,
                block,
            });
        }
    }
    out
}

#[inline]
fn nearest_entry(pal: &[ActiveEntry], r: f32, g: f32, b: f32) -> usize {
    let lab = rgb_f_to_oklab(r, g, b);
    let mut best_i = 0usize;
    let mut best_d = f32::MAX;
    for (i, e) in pal.iter().enumerate() {
        let dl = lab[0] - e.oklab[0];
        let da = lab[1] - e.oklab[1];
        let db = lab[2] - e.oklab[2];
        // Slight weight on luminance preserves shading structure crisply
        let d = dl * dl * 1.15 + da * da + db * db;
        if d < best_d {
            best_d = d;
            best_i = i;
        }
    }
    best_i
}

const BAYER4: [[f32; 4]; 4] = [
    [0.0 / 16.0 - 0.5, 0.0, 2.0 / 16.0 - 0.5, 10.0 / 16.0 - 0.5],
    [
        12.0 / 16.0 - 0.5,
        4.0 / 16.0 - 0.5,
        14.0 / 16.0 - 0.5,
        6.0 / 16.0 - 0.5,
    ],
    [
        3.0 / 16.0 - 0.5,
        11.0 / 16.0 - 0.5,
        1.0 / 16.0 - 0.5,
        9.0 / 16.0 - 0.5,
    ],
    [
        15.0 / 16.0 - 0.5,
        7.0 / 16.0 - 0.5,
        13.0 / 16.0 - 0.5,
        5.0 / 16.0 - 0.5,
    ],
];

fn needs_support(block: &str) -> bool {
    block.ends_with("_carpet")
        || block.ends_with("_pressure_plate")
        || block == "sand"
        || block == "gravel"
}

/// Snap an arbitrary world coordinate to the nearest vanilla 128×128 filled_map corner (`128*n - 64`)
pub fn snap_map_grid(coord: i32) -> i32 {
    ((coord + 64).div_euclid(128)) * 128 - 64
}

/// Optimal two-pass exact Valley (minimum-height) column solver.
/// Returns `ys` of length `depth + 1` where `ys[0]` is the North Noobline (`z = z0 - 1`)
/// and `ys[z + 1]` is the height for pixel row `z`.
fn solve_column_heights(shades: &[u8], mode: &str, max_height: i32) -> Vec<i32> {
    let h = shades.len();
    let mut ys = vec![0i32; h + 1];
    if mode == "flat" {
        return ys;
    }
    if mode == "classic" {
        let mut cur = 0i32;
        let mut min_y = 0i32;
        for z in 0..h {
            match shades[z] {
                2 => cur += 1,
                0 => cur -= 1,
                _ => {}
            }
            ys[z + 1] = cur;
            min_y = min_y.min(cur);
        }
        for y in &mut ys {
            *y -= min_y;
        }
    } else {
        // Exact Minimum-Height Valley Algorithm:
        // Pass 1 (north -> south): step up by +1, stay flat, or reset to valley floor 0 on step down.
        for z in 0..h {
            match shades[z] {
                2 => ys[z + 1] = ys[z] + 1,
                1 => ys[z + 1] = ys[z],
                _ => ys[z + 1] = 0,
            }
        }
        // Pass 2 (south -> north): lift north neighbors strictly above south neighbors on step down,
        // and propagate lift backwards across flat runs. Never lowers any height -> 100% shade-exact!
        for z in (0..h).rev() {
            match shades[z] {
                0 => {
                    if ys[z] <= ys[z + 1] {
                        ys[z] = ys[z + 1] + 1;
                    }
                }
                1 => {
                    ys[z] = ys[z + 1];
                }
                _ => {}
            }
        }
        // Normalize column minimum to 0
        let min_y = ys.iter().copied().min().unwrap_or(0);
        if min_y != 0 {
            for y in &mut ys {
                *y -= min_y;
            }
        }
    }

    // Optional strict height ceiling clamp (e.g. keep inside Vanilla 384 even on huge 4x4 maps!)
    if max_height > 4 {
        let cap = max_height - 1;
        for y in &mut ys {
            if *y > cap {
                *y = (*y).rem_euclid(cap + 1);
            }
        }
    }
    ys
}

struct SolvedMapArt {
    width: usize,
    depth: usize,
    origin: [i32; 3],
    chosen: Vec<ActiveEntry>, // width * depth (row-major z * width + x)
    heights: Vec<Vec<i32>>,   // heights[x][z + 1] (index 0 is noobline z0 - 1)
    min_y: i32,
    max_y: i32,
    palette_colors: usize,
    support_blocks: usize,
    noobline_blocks: usize,
    materials: Vec<MaterialCount>,
    preview_png: Vec<u8>,
}

fn solve_mapart(img_bytes: &[u8], cfg: &MapArtConfig) -> Result<SolvedMapArt, String> {
    let maps_x = cfg.maps_x.clamp(1, 8);
    let maps_z = cfg.maps_z.clamp(1, 8);
    let width = (maps_x * 128) as usize;
    let depth = (maps_z * 128) as usize;

    let dyn_img = crate::io_guard::decode_image_standard(img_bytes)
        .map_err(|e| format!("无法解码图片（支持 PNG/JPG/WebP/BMP）: {}", e))?;
    let src_rgba = dyn_img.to_rgba8();
    let (sw, sh) = src_rgba.dimensions();
    if sw == 0 || sh == 0 {
        return Err("Empty image dimensions".to_string());
    }

    // Resize according to fit mode: cover (crop-fill) | contain (letterbox) | stretch
    let resized: ImageBuffer<Rgba<u8>, Vec<u8>> = match cfg.fit.as_str() {
        "stretch" => {
            image::imageops::resize(&src_rgba, width as u32, depth as u32, FilterType::Lanczos3)
        }
        "contain" => {
            let scale = (width as f64 / sw as f64).min(depth as f64 / sh as f64);
            let nw = ((sw as f64 * scale).round() as u32).clamp(1, width as u32);
            let nh = ((sh as f64 * scale).round() as u32).clamp(1, depth as u32);
            let tmp = image::imageops::resize(&src_rgba, nw, nh, FilterType::Lanczos3);
            let mut canvas =
                ImageBuffer::from_pixel(width as u32, depth as u32, Rgba([24, 24, 28, 255]));
            let ox = (width as u32 - nw) / 2;
            let oy = (depth as u32 - nh) / 2;
            image::imageops::overlay(&mut canvas, &tmp, ox as i64, oy as i64);
            canvas
        }
        _ => {
            // "cover": aspect-preserving center crop
            let target_ratio = width as f64 / depth as f64;
            let src_ratio = sw as f64 / sh as f64;
            let (cw, ch, cx, cy) = if src_ratio > target_ratio {
                let cw = ((sh as f64 * target_ratio).round() as u32).clamp(1, sw);
                (cw, sh, (sw - cw) / 2, 0)
            } else {
                let ch = ((sw as f64 / target_ratio).round() as u32).clamp(1, sh);
                (sw, ch, 0, (sh - ch) / 2)
            };
            let cropped = image::imageops::crop_imm(&src_rgba, cx, cy, cw, ch).to_image();
            image::imageops::resize(&cropped, width as u32, depth as u32, FilterType::Lanczos3)
        }
    };

    // Prepare floating-point sRGB working buffer with optional brightness / contrast / saturation
    let br = cfg.brightness.clamp(-0.5, 0.5);
    let ct = cfg.contrast.clamp(0.4, 2.2);
    let sat = cfg.saturation.clamp(0.0, 2.2);

    let mut buf: Vec<[f32; 3]> = Vec::with_capacity(width * depth);
    for p in resized.pixels() {
        let alpha = p[3] as f32 / 255.0;
        let mut r = (p[0] as f32 / 255.0) * alpha + 0.08 * (1.0 - alpha);
        let mut g = (p[1] as f32 / 255.0) * alpha + 0.08 * (1.0 - alpha);
        let mut b = (p[2] as f32 / 255.0) * alpha + 0.10 * (1.0 - alpha);

        // Contrast + Brightness
        r = ((r - 0.5) * ct + 0.5 + br).clamp(0.0, 1.0);
        g = ((g - 0.5) * ct + 0.5 + br).clamp(0.0, 1.0);
        b = ((b - 0.5) * ct + 0.5 + br).clamp(0.0, 1.0);

        // Saturation
        if (sat - 1.0).abs() > 0.005 {
            let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            r = (luma + (r - luma) * sat).clamp(0.0, 1.0);
            g = (luma + (g - luma) * sat).clamp(0.0, 1.0);
            b = (luma + (b - luma) * sat).clamp(0.0, 1.0);
        }
        buf.push([r, g, b]);
    }

    let is_flat = cfg.mode == "flat";
    let pal = build_active_palette(&cfg.preset, is_flat);
    if pal.is_empty() {
        return Err("Active mapart palette is empty".to_string());
    }

    let mut chosen: Vec<ActiveEntry> = Vec::with_capacity(width * depth);
    let dither = cfg.dither.as_str();

    for z in 0..depth {
        for x in 0..width {
            let idx = z * width + x;
            let [mut r, mut g, mut b] = buf[idx];
            if dither == "bayer" {
                let d = BAYER4[z & 3][x & 3] * 0.11;
                r = (r + d).clamp(0.0, 1.0);
                g = (g + d).clamp(0.0, 1.0);
                b = (b + d).clamp(0.0, 1.0);
            } else {
                r = r.clamp(0.0, 1.0);
                g = g.clamp(0.0, 1.0);
                b = b.clamp(0.0, 1.0);
            }

            let ei = nearest_entry(&pal, r, g, b);
            let e = pal[ei];
            chosen.push(e);

            if dither == "floyd_steinberg" || dither == "atkinson" {
                // Dampen error diffusion slightly (0.88) to avoid noisy speckles on flat gradients
                let er = (r - e.rgb_f[0]) * 0.88;
                let eg = (g - e.rgb_f[1]) * 0.88;
                let eb = (b - e.rgb_f[2]) * 0.88;

                let mut spread = |nx: isize, nz: isize, wt: f32| {
                    if nx >= 0 && nx < width as isize && nz >= 0 && nz < depth as isize {
                        let ni = (nz as usize) * width + (nx as usize);
                        buf[ni][0] = (buf[ni][0] + er * wt).clamp(0.0, 1.0);
                        buf[ni][1] = (buf[ni][1] + eg * wt).clamp(0.0, 1.0);
                        buf[ni][2] = (buf[ni][2] + eb * wt).clamp(0.0, 1.0);
                    }
                };
                let xi = x as isize;
                let zi = z as isize;
                if dither == "floyd_steinberg" {
                    spread(xi + 1, zi, 7.0 / 16.0);
                    spread(xi - 1, zi + 1, 3.0 / 16.0);
                    spread(xi, zi + 1, 5.0 / 16.0);
                    spread(xi + 1, zi + 1, 1.0 / 16.0);
                } else {
                    // Atkinson (distributes 6/8 of error -> crisp bright highlights)
                    let w1 = 1.0 / 8.0;
                    spread(xi + 1, zi, w1);
                    spread(xi + 2, zi, w1);
                    spread(xi - 1, zi + 1, w1);
                    spread(xi, zi + 1, w1);
                    spread(xi + 1, zi + 1, w1);
                    spread(xi, zi + 2, w1);
                }
            }
        }
    }

    // Solve per-column 3D staircase heights + generate exact in-game Map Preview PNG!
    let base_y = cfg.origin[1];
    let ox = if cfg.align_grid {
        snap_map_grid(cfg.origin[0])
    } else {
        cfg.origin[0]
    };
    let oz = if cfg.align_grid {
        snap_map_grid(cfg.origin[2])
    } else {
        cfg.origin[2]
    };

    let mut heights: Vec<Vec<i32>> = Vec::with_capacity(width);
    let mut min_y = i32::MAX;
    let mut max_y = i32::MIN;
    let mut col_shades = vec![1u8; depth];

    for x in 0..width {
        for z in 0..depth {
            col_shades[z] = chosen[z * width + x].shade;
        }
        let mut ys = solve_column_heights(&col_shades, &cfg.mode, cfg.max_height);
        for y in &mut ys {
            *y += base_y;
            min_y = min_y.min(*y);
            max_y = max_y.max(*y);
        }
        heights.push(ys);
    }

    // Render exact in-game filled_map preview PNG (using actual solved neighbor heights!)
    let mut preview_img: ImageBuffer<Rgba<u8>, Vec<u8>> =
        ImageBuffer::new(width as u32, depth as u32);
    let mut mat_counts: HashMap<String, usize> = HashMap::new();
    let mut support_blocks = 0usize;
    let sup_name = if cfg.support_block.trim().is_empty() {
        "cobblestone"
    } else {
        cfg.support_block.trim()
    };
    let noob_name = if cfg.noobline_block.trim().is_empty() {
        "cobblestone"
    } else {
        cfg.noobline_block.trim()
    };

    for x in 0..width {
        *mat_counts.entry(noob_name.to_string()).or_insert(0) += 1;
        for z in 0..depth {
            let e = chosen[z * width + x];
            let y_north = heights[x][z];
            let y_here = heights[x][z + 1];
            let actual_shade = if y_here > y_north {
                2u8
            } else if y_here < y_north {
                0u8
            } else {
                1u8
            };
            // Recompute exact rendered RGB based on actual solved height delta!
            let px_rgb = if actual_shade == e.shade {
                e.rgb
            } else {
                let prev_mul = match e.shade {
                    0 => 180.0,
                    1 => 220.0,
                    _ => 255.0,
                };
                let new_mul = match actual_shade {
                    0 => 180.0,
                    1 => 220.0,
                    _ => 255.0,
                };
                let ratio = new_mul / prev_mul;
                [
                    ((e.rgb[0] as f32 * ratio).round().clamp(0.0, 255.0)) as u8,
                    ((e.rgb[1] as f32 * ratio).round().clamp(0.0, 255.0)) as u8,
                    ((e.rgb[2] as f32 * ratio).round().clamp(0.0, 255.0)) as u8,
                ]
            };
            preview_img.put_pixel(
                x as u32,
                z as u32,
                Rgba([px_rgb[0], px_rgb[1], px_rgb[2], 255]),
            );

            *mat_counts.entry(e.block.to_string()).or_insert(0) += 1;
            if needs_support(e.block) {
                support_blocks += 1;
                *mat_counts.entry(sup_name.to_string()).or_insert(0) += 1;
            }
        }
    }

    let mut png_buf = Cursor::new(Vec::new());
    preview_img
        .write_to(&mut png_buf, image::ImageFormat::Png)
        .map_err(|e| format!("PNG encode failed: {}", e))?;

    let mut materials: Vec<MaterialCount> = mat_counts
        .into_iter()
        .map(|(block, count)| MaterialCount {
            block,
            count,
            stacks: ((count as f64 / 64.0) * 10.0).round() / 10.0,
        })
        .collect();
    materials.sort_by_key(|b| std::cmp::Reverse(b.count));

    Ok(SolvedMapArt {
        width,
        depth,
        origin: [ox, base_y, oz],
        chosen,
        heights,
        min_y,
        max_y,
        palette_colors: pal.len(),
        support_blocks,
        noobline_blocks: width,
        materials,
        preview_png: png_buf.into_inner(),
    })
}

pub fn preview_mapart(img_bytes: &[u8], cfg: &MapArtConfig) -> Result<MapArtPreviewReport, String> {
    let t0 = Instant::now();
    let solved = solve_mapart(img_bytes, cfg)?;
    let total_blocks = solved.width * solved.depth + solved.support_blocks + solved.noobline_blocks;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&solved.preview_png);
    Ok(MapArtPreviewReport {
        maps_x: cfg.maps_x.clamp(1, 8),
        maps_z: cfg.maps_z.clamp(1, 8),
        width_blocks: solved.width as u32,
        depth_blocks: solved.depth as u32,
        height_span: (solved.max_y - solved.min_y + 1).max(1),
        min_y: solved.min_y,
        max_y: solved.max_y,
        mode: cfg.mode.clone(),
        dither: cfg.dither.clone(),
        preset: cfg.preset.clone(),
        palette_colors: solved.palette_colors,
        total_blocks,
        support_blocks: solved.support_blocks,
        noobline_blocks: solved.noobline_blocks,
        origin: solved.origin,
        materials: solved.materials.into_iter().take(48).collect(),
        preview_png_b64: b64,
        elapsed_ms: t0.elapsed().as_millis() as u64,
    })
}

pub type MapArtBuildOutput = (MapArtBuildReport, HashSet<(i32, i32)>, Vec<(i32, i32)>);

pub fn build_mapart_in_world(
    world: &mut World,
    img_bytes: &[u8],
    cfg: &MapArtConfig,
    label_name: &str,
) -> Result<MapArtBuildOutput, String> {
    let t0 = Instant::now();
    let solved = solve_mapart(img_bytes, cfg)?;

    let mut removed_chunks = Vec::new();
    if cfg.clear_first {
        let clean: String = label_name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == '_' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let wname = if clean.is_empty() {
            "Ouranix_MapArt".to_string()
        } else {
            clean
        };
        removed_chunks = world.reset(wname, -64, 1023);
    }

    // Ensure world vertical limits cover the full staircase + support block cleanly
    let actual_min_y = if solved.support_blocks > 0 {
        solved.min_y - 1
    } else {
        solved.min_y
    };
    if solved.max_y > world.max_y_limit {
        let span = (((solved.max_y + 16) - world.min_y_limit + 15) / 16) * 16;
        world.max_y_limit = world.min_y_limit + span - 1;
    }
    if actual_min_y < world.min_y_limit {
        world.min_y_limit = actual_min_y.div_euclid(16) * 16;
    }

    let [ox, _, oz] = solved.origin;
    let sup_name = if cfg.support_block.trim().is_empty() {
        "cobblestone"
    } else {
        cfg.support_block.trim()
    };
    let noob_name = if cfg.noobline_block.trim().is_empty() {
        "cobblestone"
    } else {
        cfg.noobline_block.trim()
    };
    let id_support = world.palette.get_or_insert(sup_name);
    let id_noob = world.palette.get_or_insert(noob_name);

    // Pre-cache palette IDs for all chosen block types
    let mut block_ids: HashMap<&'static str, u16> = HashMap::new();
    for e in &solved.chosen {
        block_ids
            .entry(e.block)
            .or_insert_with(|| world.palette.get_or_insert(e.block));
    }

    world.begin_tx(&format!("立体地图画 {}", label_name), true);
    for x in 0..solved.width {
        let wx = ox + x as i32;
        // 1. Place north Noobline reference block at z0 - 1
        let y_noob = solved.heights[x][0];
        world.set_id(wx, y_noob, oz - 1, id_noob);

        // 2. Place every pixel along north->south staircase
        for z in 0..solved.depth {
            let wz = oz + z as i32;
            let wy = solved.heights[x][z + 1];
            let e = solved.chosen[z * solved.width + x];
            let bid = *block_ids.get(e.block).unwrap_or(&id_support);
            if needs_support(e.block) {
                world.set_id(wx, wy - 1, wz, id_support);
            }
            world.set_id(wx, wy, wz, bid);
        }
    }
    let dirty = world.commit_tx();

    // Update spawn point cleanly near the south-center overlooking the map art
    world.spawn = [
        ox + (solved.width as i32) / 2,
        solved.max_y + 12,
        oz + solved.depth as i32 + 4,
    ];

    let total_blocks = solved.width * solved.depth + solved.support_blocks + solved.noobline_blocks;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&solved.preview_png);
    let preview = MapArtPreviewReport {
        maps_x: cfg.maps_x.clamp(1, 8),
        maps_z: cfg.maps_z.clamp(1, 8),
        width_blocks: solved.width as u32,
        depth_blocks: solved.depth as u32,
        height_span: (solved.max_y - solved.min_y + 1).max(1),
        min_y: actual_min_y,
        max_y: solved.max_y,
        mode: cfg.mode.clone(),
        dither: cfg.dither.clone(),
        preset: cfg.preset.clone(),
        palette_colors: solved.palette_colors,
        total_blocks,
        support_blocks: solved.support_blocks,
        noobline_blocks: solved.noobline_blocks,
        origin: solved.origin,
        materials: solved.materials.into_iter().take(48).collect(),
        preview_png_b64: b64,
        elapsed_ms: t0.elapsed().as_millis() as u64,
    };

    let bounds = [
        ox,
        actual_min_y,
        oz - 1,
        ox + solved.width as i32 - 1,
        solved.max_y,
        oz + solved.depth as i32 - 1,
    ];
    let dirty_chunks = dirty.len();
    let rep = MapArtBuildReport {
        preview,
        bounds,
        dirty_chunks,
        elapsed_ms: t0.elapsed().as_millis() as u64,
    };
    Ok((rep, dirty, removed_chunks))
}

#[cfg(test)]
mod mapart_tests {
    use super::*;

    fn make_test_png_bytes() -> Vec<u8> {
        let mut img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(16, 16);
        for y in 0..16 {
            for x in 0..16 {
                let r = if x < 8 { 220 } else { 40 };
                let g = if y < 8 { 180 } else { 80 };
                let b = 120;
                img.put_pixel(x, y, Rgba([r, g, b, 255]));
            }
        }
        let mut out = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut out, image::ImageFormat::Png)
            .unwrap();
        out.into_inner()
    }

    #[test]
    fn test_snap_map_grid_aligns_to_vanilla_128_stride() {
        assert_eq!(snap_map_grid(0), -64);
        assert_eq!(snap_map_grid(-64), -64);
        assert_eq!(snap_map_grid(64), 64);
        assert_eq!(snap_map_grid(127), 64);
        assert_eq!(snap_map_grid(-65), -192);
    }

    #[test]
    fn test_mapart_preview_and_world_build_flat() {
        let png = make_test_png_bytes();
        let cfg = MapArtConfig {
            maps_x: 1,
            maps_z: 1,
            mode: "flat".to_string(),
            dither: "none".to_string(),
            preset: "concrete_terracotta".to_string(),
            ..MapArtConfig::default()
        };
        let preview = preview_mapart(&png, &cfg).expect("preview_mapart should succeed");
        assert_eq!(preview.width_blocks, 128);
        assert_eq!(preview.depth_blocks, 128);
        assert!(preview.total_blocks >= 128 * 128);
        assert!(!preview.preview_png_b64.is_empty());

        let assets = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        let (rep, dirty, _) = build_mapart_in_world(&mut w, &png, &cfg, "mapart_test")
            .expect("build_mapart should succeed");
        assert!(rep.dirty_chunks > 0 && !dirty.is_empty());
        assert!(w.info().non_air_blocks >= 128 * 128);
    }
}
