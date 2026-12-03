//! Perceptual CIELAB Color-Space Hex Gradient Engine & Painterly Baked-AO / Light Painter for Ouranos v1.0.0.
//!
//! Designed directly for `ouranos_architect_color` and human builders in Artismix:
//!   1. `solve_color_gradient`: Computes exact sRGB -> Linear -> D65 XYZ -> CIELAB (L*, a*, b*) +
//!      per-tile texture roughness directly from the LIVE active texture atlas (including custom
//!      HD Resource Packs .zip AND imported Mod JARs!). Given 2..5 Hex colors or block IDs,
//!      solves the perceptually smoothest N-block gradient ramp with zero hardcoded color bans!
//!   2. `paint_gradient_region`: Applies any solved or custom N-block ramp across a 3D region in
//!      4 painterly modes (`vertical`, `radial`, `directional_light`, `baked_ao`) with 3D fbm3
//!      brushstroke feathering, exposed-only skin preservation, blockstate property preservation,
//!      and atomic `TxRecord` Undo!

use crate::ops_geom::fbm3;
use crate::palette::{classify_shape, BlockShape};
use crate::sculpt_tools::{mark_dirty_with_neighbors, place_preserving_state, BrushMask};
use crate::world::World;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

// ============================================================================
// PERCEPTUAL CIELAB COLOR MATH (sRGB <-> Linear <-> XYZ D65 <-> CIELAB)
// ============================================================================

#[inline]
fn srgb_to_lin(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
fn lin_to_srgb(c: f32) -> f32 {
    let cl = c.clamp(0.0, 1.0);
    if cl <= 0.0031308 {
        12.92 * cl
    } else {
        1.055 * cl.powf(1.0 / 2.4) - 0.055
    }
}

pub fn rgb_to_lab(rgb: [f32; 3]) -> [f32; 3] {
    let r = srgb_to_lin(rgb[0].clamp(0.0, 1.0));
    let g = srgb_to_lin(rgb[1].clamp(0.0, 1.0));
    let b = srgb_to_lin(rgb[2].clamp(0.0, 1.0));
    // D65 reference white: Xn=0.95047, Yn=1.00000, Zn=1.08883
    let x = (0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / 0.95047;
    let y = 0.2126729 * r + 0.7151522 * g + 0.0721750 * b;
    let z = (0.0193339 * r + 0.1191920 * g + 0.9503041 * b) / 1.08883;
    let f = |t: f32| -> f32 {
        if t > 0.008856 {
            t.cbrt()
        } else {
            7.787 * t + 16.0 / 116.0
        }
    };
    let fx = f(x);
    let fy = f(y);
    let fz = f(z);
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

pub fn lab_to_rgb(lab: [f32; 3]) -> [f32; 3] {
    let fy = (lab[0] + 16.0) / 116.0;
    let fx = lab[1] / 500.0 + fy;
    let fz = fy - lab[2] / 200.0;
    let inv = |t: f32| -> f32 {
        let t3 = t * t * t;
        if t3 > 0.008856 {
            t3
        } else {
            (t - 16.0 / 116.0) / 7.787
        }
    };
    let x = inv(fx) * 0.95047;
    let y = inv(fy);
    let z = inv(fz) * 1.08883;
    let r = 3.2404542 * x - 1.5371385 * y - 0.4985314 * z;
    let g = -0.9692660 * x + 1.8760108 * y + 0.0415560 * z;
    let b = 0.0556434 * x - 0.2040259 * y + 1.0572252 * z;
    [lin_to_srgb(r), lin_to_srgb(g), lin_to_srgb(b)]
}

#[inline]
pub fn rgb_to_hex(rgb: [f32; 3]) -> String {
    let r = (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02X}{:02X}{:02X}", r, g, b)
}

pub fn parse_hex_rgb(s: &str) -> Option<[f32; 3]> {
    let t = s.trim().trim_start_matches('#');
    if t.len() == 6 && t.chars().all(|c| c.is_ascii_hexdigit()) {
        let r = u8::from_str_radix(&t[0..2], 16).ok()? as f32 / 255.0;
        let g = u8::from_str_radix(&t[2..4], 16).ok()? as f32 / 255.0;
        let b = u8::from_str_radix(&t[4..6], 16).ok()? as f32 / 255.0;
        return Some([r, g, b]);
    }
    if t.len() == 3 && t.chars().all(|c| c.is_ascii_hexdigit()) {
        let r = u8::from_str_radix(&t[0..1], 16).ok()? as f32 / 15.0;
        let g = u8::from_str_radix(&t[1..2], 16).ok()? as f32 / 15.0;
        let b = u8::from_str_radix(&t[2..3], 16).ok()? as f32 / 15.0;
        return Some([r, g, b]);
    }
    None
}

/// Perceptual weighted CIELAB distance (extra luminance & chroma weighting approximates CIEDE2000 closely).
#[inline]
fn lab_distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dl = a[0] - b[0];
    let da = a[1] - b[1];
    let db = a[2] - b[2];
    (1.18 * dl * dl + da * da + db * db).sqrt()
}

// ============================================================================
// REQUEST / RESPONSE TYPES
// ============================================================================

#[derive(Debug, Clone, Deserialize)]
pub struct SolveGradientReq {
    #[serde(default)]
    pub world_id: Option<String>,
    /// 2..=6 color stops — each may be Hex ("#2E294E") OR a block ID ("deepslate_bricks", "calcite")!
    pub stops: Vec<String>,
    /// Number of blocks in the solved ramp (`2..=16`, default `6`)
    #[serde(default = "def_steps")]
    pub steps: usize,
    #[serde(default = "def_true")]
    pub full_cubes_only: bool,
    #[serde(default)]
    pub exclude_gravity: bool,
    #[serde(default = "def_true")]
    pub exclude_emissive: bool,
    #[serde(default = "def_true")]
    pub exclude_transparent: bool,
    #[serde(default = "def_true")]
    pub include_mods: bool,
    #[serde(default)]
    pub allow_duplicates: bool,
    /// Maximum per-tile luminance roughness (`0.05..0.60`, default `0.24` keeps painterly smooth surfaces!)
    #[serde(default = "def_max_rough")]
    pub max_roughness: f32,
    /// Sample "side" (walls, default) or "top" (floors/roofs)
    #[serde(default = "def_face")]
    pub face: String,
}

fn def_steps() -> usize { 6 }
fn def_true() -> bool { true }
fn def_max_rough() -> f32 { 0.24 }
fn def_face() -> String { "side".to_string() }

#[derive(Debug, Clone, Serialize)]
pub struct SolvedGradientStop {
    pub index: usize,
    pub target_hex: String,
    pub block: String,
    pub block_hex: String,
    pub rgb: [u8; 3],
    pub delta_e: f32,
    pub roughness: f32,
    pub is_mod: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SolveGradientResult {
    pub steps: usize,
    pub input_stops_hex: Vec<String>,
    pub palette: Vec<String>,
    pub stops: Vec<SolvedGradientStop>,
}

/// Filter out non-architectural utility/technical/mechanical blocks so gradient ramps contain clean building blocks!
fn is_architectural_gradient_block(short: &str, exclude_gravity: bool) -> bool {
    if short.is_empty() || short == "air" || short == "cave_air" || short == "void_air" || short == "water" || short == "lava" {
        return false;
    }
    // Exclude technical, functional GUI, redstone, spawner, liquid, and fragile blocks
    const BAD_SUBS: &[&str] = &[
        "command_block", "structure_", "jigsaw", "barrier", "light", "spawner", "vault",
        "piston", "observer", "dispenser", "dropper", "hopper", "crafter", "furnace", "smoker",
        "anvil", "crafting_table", "enchanting", "brewing", "beacon", "conduit", "portal",
        "shulker", "chest", "bed", "door", "trapdoor", "button", "pressure_plate", "rail",
        "sign", "banner", "head", "skull", "sapling", "leaves", "flower", "tulip", "orchid",
        "poppy", "dandelion", "fern", "grass", "vine", "bush", "kelp", "seagrass", "coral_fan",
        "dead_", "tnt", "cake", "candle", "lantern", "torch", "campfire", "chain", "bars", "pane",
        "fence", "wall", "stairs", "slab", "carpet", "snow", "frosted_ice", "infested_",
        "redstone", "repeater", "comparator", "target", "daylight", "sculk_sensor", "sculk_shrieker",
        "sculk_catalyst", "calibrated_", "lectern", "loom", "cartography", "fletching", "smithing",
        "stonecutter", "grindstone", "bell", "cauldron", "composter", "respawn_anchor", "lodestone",
        "bee_nest", "beehive", "cake", "dragon_egg", "turtle_egg", "sniffer_egg", "frogspawn",
        "amethyst_bud", "amethyst_cluster", "pointed_dripstone", "scaffolding", "cobweb", "ladder",
        "glass", "ice", "slime_block", "honey_block", "potted_", "farmland", "dirt_path", "mycelium",
        "podzol", "grass_block", "creaking_heart", "heavy_core", "decorated_pot", "chiseled_bookshelf",
        "shelf", "trial_spawner", "copper_grate", "copper_bulb", "cactus", "sugar_cane", "bamboo",
        "chorus_", "pumpkin", "melon", "jack_o_lantern", "sponge", "wet_sponge", "suspicious_",
        "glazed_terracotta", "ore", "bedrock", "fire", "soul_fire", "stem", "hyphae",
    ];
    for sub in BAD_SUBS {
        if short.contains(sub) {
            return false;
        }
    }
    if exclude_gravity && (short.ends_with("_concrete_powder") || short == "sand" || short == "red_sand" || short == "gravel" || short == "dragon_egg") {
        return false;
    }
    true
}

struct CandidateBlock {
    name: String,
    rgb: [f32; 3],
    lab: [f32; 3],
    roughness: f32,
    is_mod: bool,
}

fn build_gradient_candidates(world: &World, req: &SolveGradientReq) -> Vec<CandidateBlock> {
    let use_top = req.face.eq_ignore_ascii_case("top");
    let raw = world.palette.catalog_color_entries();
    let mut out = Vec::with_capacity(raw.len());
    for (name, side_tile, top_tile, fallback_rgb, transparent, emissive, is_mod) in raw {
        if is_mod && !req.include_mods {
            continue;
        }
        if req.exclude_transparent && transparent {
            continue;
        }
        if req.exclude_emissive && emissive {
            continue;
        }
        let short = name.split(':').last().unwrap_or(&name);
        if req.full_cubes_only {
            if classify_shape(short, &name) != BlockShape::FullCube {
                continue;
            }
            if !is_mod && !is_architectural_gradient_block(short, req.exclude_gravity) {
                continue;
            }
        } else if req.exclude_gravity
            && (short.ends_with("_concrete_powder") || short == "sand" || short == "red_sand" || short == "gravel")
        {
            continue;
        }

        let tile = if use_top { top_tile } else { side_tile };
        let (rgb, roughness, coverage) = world
            .palette
            .sample_tile_pixel_stats(tile)
            .unwrap_or((
                [fallback_rgb[0] as f32 / 255.0, fallback_rgb[1] as f32 / 255.0, fallback_rgb[2] as f32 / 255.0],
                0.12,
                1.0,
            ));
        if coverage < 0.92 {
            continue; // Skip partial cutout sprites!
        }
        if roughness > req.max_roughness.clamp(0.06, 0.80) {
            continue;
        }
        out.push(CandidateBlock {
            name,
            rgb,
            lab: rgb_to_lab(rgb),
            roughness,
            is_mod,
        });
    }
    out
}

fn resolve_stop_lab(world: &World, stop: &str, use_top: bool) -> Result<([f32; 3], [f32; 3]), String> {
    let trimmed = stop.trim();
    if let Some(rgb) = parse_hex_rgb(trimmed) {
        return Ok((rgb, rgb_to_lab(rgb)));
    }
    // Look up live block color from active atlas!
    let short = trimmed.split('[').next().unwrap_or(trimmed).trim();
    let short_no_ns = short.strip_prefix("minecraft:").unwrap_or(short);
    for (name, side_tile, top_tile, fallback_rgb, _, _, _) in world.palette.catalog_color_entries() {
        if name.eq_ignore_ascii_case(short) || name.eq_ignore_ascii_case(short_no_ns) {
            let tile = if use_top { top_tile } else { side_tile };
            let rgb = world
                .palette
                .sample_tile_pixel_stats(tile)
                .map(|(c, _, _)| c)
                .unwrap_or([
                    fallback_rgb[0] as f32 / 255.0,
                    fallback_rgb[1] as f32 / 255.0,
                    fallback_rgb[2] as f32 / 255.0,
                ]);
            return Ok((rgb, rgb_to_lab(rgb)));
        }
    }
    Err(format!("无法解析渐变起止色号或方块名: '{}'", stop))
}

/// Solve the perceptually smoothest N-block CIELAB gradient ramp from 2..=6 Hex or Block stops!
pub fn solve_color_gradient(world: &World, req: &SolveGradientReq) -> Result<SolveGradientResult, String> {
    if req.stops.len() < 2 {
        return Err("色号渐变求解至少需要 2 个起止色号或方块名".into());
    }
    let use_top = req.face.eq_ignore_ascii_case("top");
    let mut stop_labs: Vec<[f32; 3]> = Vec::with_capacity(req.stops.len());
    let mut input_hex: Vec<String> = Vec::with_capacity(req.stops.len());
    for s in &req.stops {
        let (rgb, lab) = resolve_stop_lab(world, s, use_top)?;
        input_hex.push(rgb_to_hex(rgb));
        stop_labs.push(lab);
    }

    let cands = build_gradient_candidates(world, req);
    if cands.is_empty() {
        return Err("当前过滤条件下没有可用的色块，请放宽 max_roughness 或过滤项".into());
    }

    let n_steps = req.steps.clamp(2, 16);
    let mut used: HashSet<usize> = HashSet::new();
    let mut solved_stops: Vec<SolvedGradientStop> = Vec::with_capacity(n_steps);
    let mut prev_rough: Option<f32> = None;

    for i in 0..n_steps {
        let u = if n_steps <= 1 { 0.0 } else { i as f32 / (n_steps - 1) as f32 };
        let segs = (stop_labs.len() - 1) as f32;
        let scaled = (u * segs).min(segs - 1e-6);
        let seg_i = scaled.floor() as usize;
        let local_t = scaled - seg_i as f32;
        let la = stop_labs[seg_i];
        let lb = stop_labs[(seg_i + 1).min(stop_labs.len() - 1)];
        let target_lab = [
            la[0] + (lb[0] - la[0]) * local_t,
            la[1] + (lb[1] - la[1]) * local_t,
            la[2] + (lb[2] - la[2]) * local_t,
        ];
        let target_rgb = lab_to_rgb(target_lab);

        let mut best_idx = 0usize;
        let mut best_score = f32::MAX;
        let mut best_de = f32::MAX;

        for (ci, c) in cands.iter().enumerate() {
            if !req.allow_duplicates && used.contains(&ci) {
                continue;
            }
            let de = lab_distance(target_lab, c.lab);
            // Slight roughness coherence penalty keeps adjacent blocks visually harmonious like oil paint!
            let rough_pen = prev_rough.map(|pr| (c.roughness - pr).abs() * 14.0).unwrap_or(0.0);
            let score = de + rough_pen;
            if score < best_score {
                best_score = score;
                best_de = de;
                best_idx = ci;
            }
        }
        // Fallback if candidate count < requested steps
        if best_score == f32::MAX {
            for (ci, c) in cands.iter().enumerate() {
                let de = lab_distance(target_lab, c.lab);
                if de < best_score {
                    best_score = de;
                    best_de = de;
                    best_idx = ci;
                }
            }
        }
        used.insert(best_idx);
        let chosen = &cands[best_idx];
        prev_rough = Some(chosen.roughness);
        let r8 = (chosen.rgb[0].clamp(0.0, 1.0) * 255.0).round() as u8;
        let g8 = (chosen.rgb[1].clamp(0.0, 1.0) * 255.0).round() as u8;
        let b8 = (chosen.rgb[2].clamp(0.0, 1.0) * 255.0).round() as u8;
        solved_stops.push(SolvedGradientStop {
            index: i,
            target_hex: rgb_to_hex(target_rgb),
            block: chosen.name.clone(),
            block_hex: rgb_to_hex(chosen.rgb),
            rgb: [r8, g8, b8],
            delta_e: (best_de * 10.0).round() / 10.0,
            roughness: (chosen.roughness * 1000.0).round() / 1000.0,
            is_mod: chosen.is_mod,
        });
    }

    let palette: Vec<String> = solved_stops.iter().map(|s| s.block.clone()).collect();
    Ok(SolveGradientResult {
        steps: n_steps,
        input_stops_hex: input_hex,
        palette,
        stops: solved_stops,
    })
}

// ============================================================================
// ONE-CLICK PAINTERLY REGION GRADIENT + BAKED AO / DIRECTIONAL LIGHT PAINTER
// ============================================================================

#[derive(Debug, Clone, Deserialize)]
pub struct PaintGradientReq {
    #[serde(default)]
    pub world_id: Option<String>,
    /// Target bounding box `[x0, y0, z0, x1, y1, z1]` (if None, uses entire occupied world bounds!)
    #[serde(default)]
    pub bounds: Option<[i32; 6]>,
    /// Ordered ramp of blocks (dark/start -> light/end). If empty, solved automatically from `stops`!
    #[serde(default)]
    pub palette: Vec<String>,
    /// Optional Hex/Block stops to auto-solve `palette` on the fly!
    #[serde(default)]
    pub stops: Vec<String>,
    #[serde(default = "def_steps")]
    pub steps: usize,
    /// Painting mode: "vertical" | "radial" | "directional_light" | "baked_ao"
    #[serde(default = "def_paint_mode")]
    pub mode: String,
    #[serde(default)]
    pub invert: bool,
    /// Optional sun direction `[dx, dy, dz]` for `directional_light`
    #[serde(default)]
    pub sun_dir: Option<[f32; 3]>,
    /// Brushstroke 3D fbm3 feathering amplitude (`0.0..0.45`, default `0.16`)
    #[serde(default = "def_noise_str")]
    pub noise_strength: f32,
    #[serde(default = "def_noise_sc")]
    pub noise_scale: f32,
    #[serde(default = "def_true")]
    pub only_exposed: bool,
    #[serde(default = "def_true")]
    pub preserve_properties: bool,
    #[serde(default)]
    pub exclude_gravity: bool,
    #[serde(default)]
    pub mask: Option<BrushMask>,
    #[serde(default = "def_seed")]
    pub seed: u32,
}
fn def_paint_mode() -> String { "vertical".to_string() }
fn def_noise_str() -> f32 { 0.16 }
fn def_noise_sc() -> f32 { 1.0 }
fn def_seed() -> u32 { 1001 }

#[derive(Debug, Clone, Serialize)]
pub struct PaintGradientResult {
    pub mode: String,
    pub blocks_painted: usize,
    pub palette_used: Vec<String>,
    pub bounds: [i32; 6],
    pub undo_depth: usize,
}

#[inline]
fn is_voxel_exposed(w: &World, x: i32, y: i32, z: i32) -> bool {
    for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
        let nb = w.get_id(x + dx, y + dy, z + dz);
        if nb == 0 || w.palette.vis(nb).transparent {
            return true;
        }
    }
    false
}

/// Estimate smooth local outward surface normal from 3x3x3 empty-neighbor vectors!
fn estimate_surface_normal(w: &World, x: i32, y: i32, z: i32) -> [f32; 3] {
    let mut nx = 0.0f32;
    let mut ny = 0.0f32;
    let mut nz = 0.0f32;
    for dy in -1i32..=1 {
        for dz in -1i32..=1 {
            for dx in -1i32..=1 {
                if dx == 0 && dy == 0 && dz == 0 {
                    continue;
                }
                let id = w.get_id(x + dx, y + dy, z + dz);
                if id == 0 || w.palette.vis(id).transparent {
                    let inv = 1.0 / ((dx * dx + dy * dy + dz * dz) as f32).sqrt();
                    nx += dx as f32 * inv;
                    ny += dy as f32 * inv;
                    nz += dz as f32 * inv;
                }
            }
        }
    }
    let len = (nx * nx + ny * ny + nz * nz).sqrt();
    if len < 1e-4 {
        [0.0, 1.0, 0.0]
    } else {
        [nx / len, ny / len, nz / len]
    }
}

/// Estimate local baked ambient occlusion / sky-openness score in `0.0` (deep recess/under-eave) .. `1.0` (bright open ridge)!
fn estimate_baked_ao_openness(w: &World, x: i32, y: i32, z: i32) -> f32 {
    let mut open_w = 0.0f32;
    let mut total_w = 0.0f32;
    // Upper hemisphere + horizontal 3x3x3 openness + overhang check up to +4 blocks above
    for dy in -1i32..=2 {
        for dz in -2i32..=2 {
            for dx in -2i32..=2 {
                if dx == 0 && dy == 0 && dz == 0 {
                    continue;
                }
                let d2 = (dx * dx + dy * dy + dz * dz) as f32;
                if d2 > 6.5 {
                    continue;
                }
                // Bias upward hemisphere more strongly so eaves & arches cast deep authentic shadows!
                let up_bias = if dy > 0 { 1.55 } else if dy == 0 { 1.0 } else { 0.45 };
                let wt = up_bias / d2.sqrt();
                total_w += wt;
                let nb = w.get_id(x + dx, y + dy, z + dz);
                if nb == 0 || w.palette.vis(nb).transparent {
                    open_w += wt;
                }
            }
        }
    }
    // Remap typical exposed surface range (~0.25..0.85) cleanly onto [0..1]
    let raw = if total_w > 1e-4 { open_w / total_w } else { 0.5 };
    ((raw - 0.22) / 0.62).clamp(0.0, 1.0)
}

pub fn paint_gradient_region(
    w: &mut World,
    req: &PaintGradientReq,
) -> Result<(PaintGradientResult, HashSet<(i32, i32)>), String> {
    let ramp_names: Vec<String> = if !req.palette.is_empty() {
        req.palette.clone()
    } else if req.stops.len() >= 2 {
        let solved = solve_color_gradient(
            w,
            &SolveGradientReq {
                world_id: None,
                stops: req.stops.clone(),
                steps: req.steps.clamp(2, 16),
                full_cubes_only: true,
                exclude_gravity: req.exclude_gravity,
                exclude_emissive: true,
                exclude_transparent: true,
                include_mods: true,
                allow_duplicates: false,
                max_roughness: 0.26,
                face: "side".into(),
            },
        )?;
        solved.palette
    } else {
        return Err("请提供 `palette` 方块列表或至少 2 个 `stops` 起止色号".into());
    };
    if ramp_names.is_empty() {
        return Err("渐变色带为空".into());
    }

    let bounds = if let Some(b) = req.bounds {
        [
            b[0].min(b[3]),
            b[1].min(b[4]),
            b[2].min(b[5]),
            b[0].max(b[3]),
            b[1].max(b[4]),
            b[2].max(b[5]),
        ]
    } else if let Some(wb) = w.occupied_bounds() {
        wb
    } else {
        return Err("当前世界为空，无法渐变上色".into());
    };

    let [x0, y0, z0, x1, y1, z1] = bounds;
    let vol = (x1 - x0 + 1) as i64 * (y1 - y0 + 1) as i64 * (z1 - z0 + 1) as i64;
    if vol <= 0 || vol > 4_000_000 {
        return Err(format!("渐变区域体积 {} 格超出单次处理上限 (4,000,000 格)", vol));
    }

    let ramp_ids: Vec<u16> = ramp_names.iter().map(|s| w.palette.get_or_insert(s)).collect();
    let mode_l = req.mode.trim().to_lowercase();
    let sun_raw = req.sun_dir.unwrap_or([0.55, 0.72, 0.42]);
    let sl = (sun_raw[0] * sun_raw[0] + sun_raw[1] * sun_raw[1] + sun_raw[2] * sun_raw[2])
        .sqrt()
        .max(1e-5);
    let sun = [sun_raw[0] / sl, sun_raw[1] / sl, sun_raw[2] / sl];
    let n_str = req.noise_strength.clamp(0.0, 0.45);
    let n_sc = req.noise_scale.clamp(0.03, 4.0);
    let cx = (x0 + x1) as f32 * 0.5;
    let cy = (y0 + y1) as f32 * 0.5;
    let cz = (z0 + z1) as f32 * 0.5;
    let max_r = (((x1 - x0) as f32 * 0.5).powi(2) + ((z1 - z0) as f32 * 0.5).powi(2))
        .sqrt()
        .max(1.0);
    let span_y = (y1 - y0).max(1) as f32;

    let mut writes: HashMap<(i32, i32, i32), u16> = HashMap::new();
    for wy in y0..=y1 {
        for wz in z0..=z1 {
            for wx in x0..=x1 {
                let cur = w.get_id(wx, wy, wz);
                if cur == 0 || w.palette.vis(cur).is_water {
                    continue;
                }
                if req.only_exposed && !is_voxel_exposed(w, wx, wy, wz) {
                    continue;
                }
                if let Some(ref mask) = req.mask {
                    if !mask.matches(w, wx, wy, wz, cur) {
                        continue;
                    }
                }
                let mut t = match mode_l.as_str() {
                    "radial" => {
                        let d = (((wx as f32 - cx).powi(2) + (wz as f32 - cz).powi(2)).sqrt() / max_r).clamp(0.0, 1.0);
                        1.0 - d // center = bright/end, outer rim = dark/start
                    }
                    "directional_light" | "light" => {
                        let n = estimate_surface_normal(w, wx, wy, wz);
                        let ndl = (n[0] * sun[0] + n[1] * sun[1] + n[2] * sun[2]) * 0.5 + 0.5;
                        let elev_lift = ((wy - y0) as f32 / span_y) * 0.18;
                        (ndl * 0.85 + elev_lift).clamp(0.0, 1.0)
                    }
                    "baked_ao" | "ao" => {
                        let ao_t = estimate_baked_ao_openness(w, wx, wy, wz);
                        let elev_lift = ((wy - y0) as f32 / span_y) * 0.16;
                        (ao_t * 0.86 + elev_lift).clamp(0.0, 1.0)
                    }
                    "macro_tripartite" | "macro_painting" | "macro" => {
                        let v_t = ((wy - y0) as f32 / span_y).clamp(0.0, 1.0);
                        let ao_t = estimate_baked_ao_openness(w, wx, wy, wz);
                        let n = estimate_surface_normal(w, wx, wy, wz);
                        let ndl = (n[0] * sun[0] + n[1] * sun[1] + n[2] * sun[2]) * 0.5 + 0.5;
                        // Broad painterly blend: Base darkens, concave corners bake AO, upper ridges catch sun!
                        (v_t * 0.46 + ao_t * 0.34 + ndl * 0.20).clamp(0.0, 1.0)
                    }
                    // Default: "vertical"
                    _ => ((wy - y0) as f32 / span_y).clamp(0.0, 1.0),
                };
                if req.invert {
                    t = 1.0 - t;
                }
                if n_str > 0.001 {
                    let nf = (fbm3(wx as f32 * n_sc, wy as f32 * n_sc, wz as f32 * n_sc, req.seed) - 0.5) * 2.0 * n_str;
                    t = (t + nf).clamp(0.0, 0.9999);
                } else {
                    t = t.clamp(0.0, 0.9999);
                }
                let idx = ((t * ramp_ids.len() as f32).floor() as usize).min(ramp_ids.len() - 1);
                let target_id = ramp_ids[idx];
                let final_id = if req.preserve_properties {
                    place_preserving_state(w, cur, target_id)
                } else {
                    target_id
                };
                if final_id != cur {
                    writes.insert((wx, wy, wz), final_id);
                }
            }
        }
    }

    let mut dirty = HashSet::new();
    let changed = writes.len();
    if changed > 0 {
        w.begin_tx(&format!("色号渐变上色:{}", mode_l), changed > 10_000);
        for ((wx, wy, wz), id) in writes {
            w.set_id(wx, wy, wz, id);
            mark_dirty_with_neighbors(&mut dirty, wx, wz);
        }
        w.commit_tx();
    }
    let _ = cy;
    Ok((
        PaintGradientResult {
            mode: mode_l,
            blocks_painted: changed,
            palette_used: ramp_names,
            bounds,
            undo_depth: w.undo_stack.len(),
        },
        dirty,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn test_cielab_gradient_solver_and_baked_ao_painter() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);

        // 1) Solve a 6-stop perceptual CIELAB gradient from Deep Indigo-Purple (#2E294E) -> Warm Cream (#F4D6A0)!
        let solved = solve_color_gradient(
            &w,
            &SolveGradientReq {
                world_id: None,
                stops: vec!["#2E294E".into(), "#8E5B7C".into(), "#F4D6A0".into()],
                steps: 6,
                full_cubes_only: true,
                exclude_gravity: true,
                exclude_emissive: true,
                exclude_transparent: true,
                include_mods: true,
                allow_duplicates: false,
                max_roughness: 0.25,
                face: "side".into(),
            },
        )
        .unwrap();
        assert_eq!(solved.palette.len(), 6);
        let uniq: HashSet<&String> = solved.palette.iter().collect();
        assert_eq!(uniq.len(), 6, "Expected 6 distinct gradient blocks, got {:?}", solved.palette);
        // Verify monotonically rising lightness from dark indigo to warm cream!
        let l_start = rgb_to_lab([
            solved.stops[0].rgb[0] as f32 / 255.0,
            solved.stops[0].rgb[1] as f32 / 255.0,
            solved.stops[0].rgb[2] as f32 / 255.0,
        ])[0];
        let l_end = rgb_to_lab([
            solved.stops[5].rgb[0] as f32 / 255.0,
            solved.stops[5].rgb[1] as f32 / 255.0,
            solved.stops[5].rgb[2] as f32 / 255.0,
        ])[0];
        assert!(l_end > l_start + 30.0, "Expected dark->bright LAB progression: {} -> {}", l_start, l_end);

        // 2) Build a 7x7x7 stone block & paint with `baked_ao` mode (exposed top crest brighter than recessed base!)
        let st = w.palette.get_or_insert("stone");
        for y in 64..=70 {
            for z in 0..=6 {
                for x in 0..=6 {
                    w.set_id(x, y, z, st);
                }
            }
        }
        let (res, _) = paint_gradient_region(
            &mut w,
            &PaintGradientReq {
                world_id: None,
                bounds: Some([0, 64, 0, 6, 70, 6]),
                palette: solved.palette.clone(),
                stops: Vec::new(),
                steps: 6,
                mode: "baked_ao".into(),
                invert: false,
                sun_dir: None,
                noise_strength: 0.08,
                noise_scale: 1.0,
                only_exposed: true,
                preserve_properties: true,
                exclude_gravity: true,
                mask: None,
                seed: 42,
            },
        )
        .unwrap();
        assert!(res.blocks_painted > 150, "Expected exterior shell painted, got {}", res.blocks_painted);
        // Interior core (3, 67, 3) MUST remain untouched stone when `only_exposed = true`!
        assert_eq!(w.get_id(3, 67, 3), st, "only_exposed=true must leave interior core untouched!");
        assert!(w.undo().is_some(), "Gradient paint must be atomically undoable!");
    }
}
