//! CIELAB perceptual color-space palette solver and 3D region gradient painter.
//!
//! - **Is / Is not**: Samples mean sRGB + texture roughness from the active `World` palette/atlas
//!   (including loaded resource packs and mods) to compute `solve_color_gradient`, `solve_palette_harmony`,
//!   and `paint_gradient_region`; not a block-geometry builder.
//! - **Must / Must not**: Architectural candidate filtering (`is_architectural_gradient_block`) MUST reject
//!   non-FullCube shapes, vanilla non-cube baked models (e.g. `lever`, `*_shelf`, `*copper_golem_statue`),
//!   technical/command/test blocks, and—when `exclude_gravity=true`—gravity blocks (`sand`, `gravel`,
//!   `*_concrete_powder`). MUST preserve existing blockstate properties when re-skinning surfaces.
//! - **Boundaries & caveats**: Color distance reflects the currently loaded atlas (procedural fallback vs
//!   extracted vanilla/RP `.jar`); `paint_gradient_region` writes atomically inside the caller's `TxRecord`.

use crate::ops_geom::fbm3;
use crate::palette::{BlockShape, classify_shape};
use crate::sculpt_tools::{BrushMask, mark_dirty_with_neighbors, place_preserving_state};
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
    let z = (0.0193339 * r + 0.119_192 * g + 0.9503041 * b) / 1.08883;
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
    let g = -0.969_266 * x + 1.8760108 * y + 0.0415560 * z;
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

fn def_steps() -> usize {
    6
}
fn def_true() -> bool {
    true
}
fn def_max_rough() -> f32 {
    0.24
}
fn def_face() -> String {
    "side".to_string()
}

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

/// Filter out non-architectural utility/technical/mechanical blocks so gradient ramps and
/// `palette_harmony` ONLY contain clean, full-cube, survival-buildable architectural blocks!
pub fn is_architectural_gradient_block(short: &str, exclude_gravity: bool) -> bool {
    if short.is_empty()
        || short == "air"
        || short == "cave_air"
        || short == "void_air"
        || short == "water"
        || short == "lava"
        || crate::palette::is_vanilla_non_cube_baked_model(short)
        || crate::craft_eval::is_strictly_anomalous_block(short)
        || short.starts_with("raw_")
    {
        return false;
    }
    // Exclude technical/operator, functional GUI, redstone, interactive, spawner, liquid, nature & fragile blocks
    const BAD_SUBS: &[&str] = &[
        "command_block",
        "command",
        "structure_",
        "jigsaw",
        "barrier",
        "light",
        "debug",
        "test_block",
        "test_instance_block",
        "spawner",
        "vault",
        "lever",
        "tripwire",
        "piston",
        "observer",
        "dispenser",
        "dropper",
        "hopper",
        "crafter",
        "furnace",
        "smoker",
        "anvil",
        "crafting_table",
        "enchanting",
        "brewing",
        "beacon",
        "conduit",
        "portal",
        "gateway",
        "shulker",
        "chest",
        "barrel",
        "bed",
        "door",
        "trapdoor",
        "button",
        "pressure_plate",
        "rail",
        "sign",
        "banner",
        "head",
        "skull",
        "sapling",
        "leaves",
        "flower",
        "tulip",
        "orchid",
        "poppy",
        "dandelion",
        "fern",
        "grass",
        "vine",
        "bush",
        "kelp",
        "seagrass",
        "coral",
        "dead_",
        "tnt",
        "cake",
        "candle",
        "lantern",
        "torch",
        "campfire",
        "chain",
        "bars",
        "pane",
        "fence",
        "wall",
        "stairs",
        "slab",
        "carpet",
        "snow",
        "ice",
        "infested_",
        "moving_",
        "redstone",
        "repeater",
        "comparator",
        "target",
        "daylight",
        "sculk",
        "calibrated_",
        "lectern",
        "loom",
        "cartography",
        "fletching",
        "smithing",
        "stonecutter",
        "grindstone",
        "bell",
        "cauldron",
        "composter",
        "respawn_anchor",
        "lodestone",
        "jukebox",
        "note_block",
        "bee_",
        "beehive",
        "egg",
        "frogspawn",
        "amethyst_bud",
        "amethyst_cluster",
        "budding_",
        "pointed_dripstone",
        "scaffolding",
        "cobweb",
        "ladder",
        "glass",
        "slime",
        "honey",
        "potted_",
        "farmland",
        "dirt_path",
        "mycelium",
        "podzol",
        "creaking_heart",
        "heavy_core",
        "decorated_pot",
        "bookshelf",
        "shelf",
        "copper_grate",
        "copper_bulb",
        "copper_golem",
        "lightning_rod",
        "end_rod",
        "cactus",
        "sugar_cane",
        "bamboo",
        "chorus_",
        "pumpkin",
        "melon",
        "jack_o_lantern",
        "sponge",
        "suspicious_",
        "glazed_terracotta",
        "ore",
        "bedrock",
        "reinforced_deepslate",
        "fire",
        "stem",
        "hyphae",
        "leaf_litter",
        "pink_petals",
        "wildflowers",
        "lily_pad",
        "dripleaf",
        "glow_lichen",
        "hanging_roots",
        "spore_blossom",
        "propagule",
        "sea_pickle",
        "wheat",
        "carrot",
        "potato",
        "beetroot",
        "nether_wart",
        "berry",
        "eyeblossom",
        "azalea",
        "cocoa",
        "resin_clump",
        "pale_hanging_moss",
        "mushroom",
        "nether_sprouts",
        "roots",
        "fungus",
        "pitcher",
        "bubble_column",
    ];
    for sub in BAD_SUBS {
        if short.contains(sub) {
            return false;
        }
    }
    !(exclude_gravity
        && (short.ends_with("_concrete_powder")
            || short == "sand"
            || short == "red_sand"
            || short == "gravel"
            || short == "dragon_egg"))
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
        let short = name.split(':').next_back().unwrap_or(&name);
        if req.full_cubes_only {
            if classify_shape(short, &name) != BlockShape::FullCube {
                continue;
            }
            if is_mod {
                // Reject ALL non-cube 3D mod props (chairs, stools, columns, pipes, girders, ladders, lamps, cutouts)
                // AND mechanical/interactive machinery blocks so CIELAB gradients only pick solid architectural masonry!
                if !world.palette.is_mod_solid_full_cube(&name) {
                    continue;
                }
                const MOD_BAD_SUBS: &[&str] = &[
                    "chair",
                    "seat",
                    "stool",
                    "sofa",
                    "couch",
                    "bench",
                    "table",
                    "desk",
                    "cabinet",
                    "bookshelf",
                    "shelf",
                    "drawer",
                    "counter",
                    "wardrobe",
                    "refrigerator",
                    "audio",
                    "speaker",
                    "bicycle",
                    "backpack",
                    "basket",
                    "gift_box",
                    "phone",
                    "clock",
                    "pipe",
                    "girder",
                    "funnel",
                    "tunnel",
                    "gearbox",
                    "gearshift",
                    "controller",
                    "deployer",
                    "harvester",
                    "drill",
                    "saw",
                    "press",
                    "mixer",
                    "crusher",
                    "motor",
                    "clutch",
                    "encased_",
                    "nixie",
                    "postbox",
                    "toolbox",
                    "sail",
                    "chute",
                    "belt",
                    "track",
                    "cart",
                    "valve",
                    "gauge",
                    "pump",
                    "tank",
                    "boiler",
                    "engine",
                    "bearing",
                    "pulley",
                    "chassis",
                    "flywheel",
                    "cogwheel",
                    "shaft",
                    "column_",
                    "pole_",
                    "post_",
                    "stick_",
                    "board_",
                    "frame_",
                    "handrail",
                    "road_marking",
                    "car_",
                    "sign",
                    "poster",
                    "billboard",
                    "ladder",
                    "scaffolding",
                    "curtain",
                    "awning",
                    "blind",
                    "window",
                    "door",
                    "trapdoor",
                    "fence",
                    "wall",
                    "stairs",
                    "slab",
                    "carpet",
                    "pane",
                    "bars",
                    "grate",
                    "lantern",
                    "lamp",
                    "light",
                    "torch",
                    "candle",
                    "flower",
                    "plant",
                    "leaf",
                    "leaves",
                    "ore",
                ];
                if MOD_BAD_SUBS.iter().any(|sub| short.contains(sub)) {
                    continue;
                }
            } else if !is_architectural_gradient_block(short, req.exclude_gravity) {
                continue;
            }
        } else if req.exclude_gravity
            && (short.ends_with("_concrete_powder")
                || short == "sand"
                || short == "red_sand"
                || short == "gravel")
        {
            continue;
        }

        let tile = if use_top { top_tile } else { side_tile };
        let (rgb, roughness, coverage) = world.palette.sample_tile_pixel_stats(tile).unwrap_or((
            [
                fallback_rgb[0] as f32 / 255.0,
                fallback_rgb[1] as f32 / 255.0,
                fallback_rgb[2] as f32 / 255.0,
            ],
            0.12,
            1.0,
        ));
        if coverage < 0.95 {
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

pub fn resolve_stop_lab(
    world: &World,
    stop: &str,
    use_top: bool,
) -> Result<([f32; 3], [f32; 3]), String> {
    let trimmed = stop.trim();
    if let Some(rgb) = parse_hex_rgb(trimmed) {
        return Ok((rgb, rgb_to_lab(rgb)));
    }
    // Look up live block color from active atlas!
    let short = trimmed.split('[').next().unwrap_or(trimmed).trim();
    let short_no_ns = short.strip_prefix("minecraft:").unwrap_or(short);
    for (name, side_tile, top_tile, fallback_rgb, _, _, _) in world.palette.catalog_color_entries()
    {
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
pub fn solve_color_gradient(
    world: &World,
    req: &SolveGradientReq,
) -> Result<SolveGradientResult, String> {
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
        let u = if n_steps <= 1 {
            0.0
        } else {
            i as f32 / (n_steps - 1) as f32
        };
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
            let rough_pen = prev_rough
                .map(|pr| (c.roughness - pr).abs() * 14.0)
                .unwrap_or(0.0);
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
fn def_paint_mode() -> String {
    "vertical".to_string()
}
fn def_noise_str() -> f32 {
    0.16
}
fn def_noise_sc() -> f32 {
    1.0
}
fn def_seed() -> u32 {
    1001
}

#[derive(Debug, Clone, Serialize)]
pub struct PaintGradientResult {
    pub mode: String,
    pub blocks_painted: usize,
    pub palette_used: Vec<String>,
    pub bounds: [i32; 6],
    pub undo_depth: usize,
}

#[inline]
pub(crate) fn is_voxel_exposed(w: &World, x: i32, y: i32, z: i32) -> bool {
    for (dx, dy, dz) in [
        (1, 0, 0),
        (-1, 0, 0),
        (0, 1, 0),
        (0, -1, 0),
        (0, 0, 1),
        (0, 0, -1),
    ] {
        let nb = w.get_id(x + dx, y + dy, z + dz);
        if nb == 0 || w.palette.vis(nb).transparent {
            return true;
        }
    }
    false
}

/// Estimate smooth local outward surface normal from 3x3x3 empty-neighbor vectors!
pub(crate) fn estimate_surface_normal(w: &World, x: i32, y: i32, z: i32) -> [f32; 3] {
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
pub(crate) fn estimate_baked_ao_openness(w: &World, x: i32, y: i32, z: i32) -> f32 {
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
                let up_bias = if dy > 0 {
                    1.55
                } else if dy == 0 {
                    1.0
                } else {
                    0.45
                };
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
    let raw = if total_w > 1e-4 {
        open_w / total_w
    } else {
        0.5
    };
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
        return Err(format!(
            "渐变区域体积 {} 格超出单次处理上限 (4,000,000 格)",
            vol
        ));
    }

    let ramp_ids: Vec<u16> = ramp_names
        .iter()
        .map(|s| w.palette.get_or_insert(s))
        .collect();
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
                if let Some(ref mask) = req.mask
                    && !mask.matches(w, wx, wy, wz, cur)
                {
                    continue;
                }
                let mut t = match mode_l.as_str() {
                    "radial" => {
                        let d = (((wx as f32 - cx).powi(2) + (wz as f32 - cz).powi(2)).sqrt()
                            / max_r)
                            .clamp(0.0, 1.0);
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
                    let nf = (fbm3(
                        wx as f32 * n_sc,
                        wy as f32 * n_sc,
                        wz as f32 * n_sc,
                        req.seed,
                    ) - 0.5)
                        * 2.0
                        * n_str;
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

/// Convert CIELAB `[L*, a*, b*]` to cylindrical LCH `[L*, C*, h_deg in 0..360)`.
#[inline]
pub fn lab_to_lch(lab: [f32; 3]) -> [f32; 3] {
    let c = (lab[1] * lab[1] + lab[2] * lab[2]).sqrt();
    let mut h = lab[2].atan2(lab[1]).to_degrees();
    if h < 0.0 {
        h += 360.0;
    }
    [lab[0], c, h]
}

/// Convert cylindrical LCH `[L*, C*, h_deg]` back to CIELAB `[L*, a*, b*]`.
#[inline]
pub fn lch_to_lab(lch: [f32; 3]) -> [f32; 3] {
    let rad = lch[2].to_radians();
    [lch[0], lch[1] * rad.cos(), lch[1] * rad.sin()]
}

/// Minimal angular hue difference in degrees `[0..180]`.
#[inline]
pub fn hue_diff_deg(a: f32, b: f32) -> f32 {
    let d = (a - b).abs() % 360.0;
    if d > 180.0 { 360.0 - d } else { d }
}

/// Check if a candidate block has a real matching stairs/slab family in MC (not just generic stone/stone_brick fallback).
fn has_native_stair_slab(world: &World, block: &str) -> bool {
    let short = block.split(':').next_back().unwrap_or(block);
    if matches!(
        short,
        "stone"
            | "cobblestone"
            | "stone_bricks"
            | "mossy_stone_bricks"
            | "mossy_cobblestone"
            | "smooth_stone"
    ) {
        return true;
    }
    let (st, _sl) = world.palette.stair_slab_pair(short);
    st != "stone_stairs" && st != "cobblestone_stairs" && st != "stone_brick_stairs"
}

/// Filter out non-architectural raw-ore/cave/organic-food/fabric blocks from automated palette harmony selection
/// (keeps 100% of real masonry, bricks, stone, wood planks/logs, terracotta, concrete, copper, quartz, slate, sandstone!).
fn is_refined_palette_block(block: &str, role: &str) -> bool {
    let short = block.split(':').next_back().unwrap_or(block);
    if !is_architectural_gradient_block(short, true) {
        return false;
    }
    const EXCLUDE_ANY: &[&str] = &[
        "raw_iron",
        "raw_gold",
        "raw_copper",
        "dripstone_block",
        "coal_block",
        "diamond_block",
        "emerald_block",
        "lapis_block",
        "iron_block",
        "gold_block",
        "netherite_block",
        "hay_block",
        "bone_block",
        "dried_kelp",
        "magma_block",
        "soul_soil",
        "soul_sand",
        "netherrack",
        "sponge",
        "tnt",
        "melon",
        "pumpkin",
        "note_block",
        "jukebox",
        "bookshelf",
        "sculk",
        "mushroom_block",
        "mushroom_stem",
        "shroomlight",
        "coral_block",
        "wart_block",
        "ochre_froglight",
        "verdant_froglight",
        "pearlescent_froglight",
        "glowstone",
        "sea_lantern",
        "end_stone",
        "purpur_pillar",
        "obsidian",
        "crying_obsidian",
        "clay",
        "gravel",
        "dirt",
        "mud",
        "moss_block",
        "rooted_dirt",
        "coarse_dirt",
        "snow_block",
        "powder_snow",
        "packed_ice",
        "blue_ice",
        "ice",
        "bedrock",
    ];
    for ex in EXCLUDE_ANY {
        if short == *ex || short.contains(ex) {
            if *ex == "mud" && (short == "mud_bricks" || short == "packed_mud") {
                continue;
            }
            if *ex == "end_stone" && short == "end_stone_bricks" {
                continue;
            }
            return false;
        }
    }
    if short.ends_with("_wool") || short.ends_with("_concrete_powder") || short.contains("_glazed_")
    {
        return false;
    }
    match role {
        "foundation" | "road" => {
            !short.ends_with("_log") && !short.ends_with("_wood") && !short.ends_with("_planks")
        }
        "roof" => {
            !short.ends_with("_log")
                && !short.ends_with("_wood")
                && !short.ends_with("_concrete")
                && !short.ends_with("_terracotta")
        }
        "wall" => !short.ends_with("_log") && !short.ends_with("_wood"),
        _ => true,
    }
}

/// Pure CIELAB Color-Theory Architectural Palette Harmony Solver (ZERO hardcoded styles or presets!).
/// Takes ANY user/model anchor (Hex color OR real Minecraft block ID) + color-wheel harmony rule
/// (`analogous` | `complementary_muted` | `split_complementary` | `earth_tonal`) and solves
/// perceptually balanced `foundation`, `wall_ramp`, `trim`, `roof_ramp`, `accent`, and `road_ramp`
/// blocks directly from the live active texture atlas.
pub fn solve_palette_harmony(
    world: &World,
    args: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    let anchor = args
        .get("anchor")
        .or_else(|| args.get("seed_block"))
        .or_else(|| args.get("color"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("stone_bricks");
    let harmony = args
        .get("harmony")
        .and_then(|v| v.as_str())
        .unwrap_or("analogous")
        .trim()
        .to_ascii_lowercase();
    let contrast = args
        .get("contrast")
        .and_then(|v| v.as_str())
        .unwrap_or("balanced")
        .trim()
        .to_ascii_lowercase();
    let roof_tone = args
        .get("roof_tone")
        .and_then(|v| v.as_str())
        .unwrap_or("darker")
        .trim()
        .to_ascii_lowercase();
    let exclude_gravity = args
        .get("exclude_gravity")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let include_mods = args
        .get("include_mods")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);

    let (anchor_rgb, anchor_lab) = resolve_stop_lab(world, anchor, false)?;
    let [la, ca, ha] = lab_to_lch(anchor_lab);
    // For near-neutral anchors (C* < 4), give a subtle natural warm/cool reference hue based on lightness
    let base_h = if ca < 4.0 {
        if la > 60.0 { 68.0 } else { 225.0 }
    } else {
        ha
    };

    let cands = build_gradient_candidates(
        world,
        &SolveGradientReq {
            world_id: None,
            stops: vec![],
            steps: 6,
            full_cubes_only: true,
            exclude_gravity,
            exclude_emissive: true,
            exclude_transparent: true,
            include_mods,
            allow_duplicates: false,
            max_roughness: 0.25,
            face: "side".to_string(),
        },
    );
    if cands.is_empty() {
        return Err("No candidate architectural blocks available in active atlas.".to_string());
    }

    let (roof_dh, accent_dh, chroma_scale) = match harmony.as_str() {
        "complementary" | "complementary_muted" => (175.0f32, 185.0f32, 0.85f32),
        "split_complementary" | "split" => (150.0, -150.0, 0.90),
        "earth_tonal" | "tonal" | "monochrome" => (-12.0, 16.0, 0.65),
        _ => (26.0, -28.0, 0.85), // analogous
    };
    let contrast_span: f32 = match contrast.as_str() {
        "soft" => 16.0,
        "dramatic" => 36.0,
        _ => 26.0,
    };

    let mut used: HashSet<usize> = HashSet::new();
    let pick_closest = |target_lch: [f32; 3],
                        role: &str,
                        require_stairs: bool,
                        max_chroma: f32,
                        used_set: &mut HashSet<usize>|
     -> (String, [f32; 3], String) {
        let target_lab = lch_to_lab(target_lch);
        let mut best_i = 0usize;
        let mut best_cost = f32::MAX;
        for (i, c) in cands.iter().enumerate() {
            if used_set.contains(&i) {
                continue;
            }
            if !c.is_mod && !is_refined_palette_block(&c.name, role) {
                continue;
            }
            if require_stairs && !has_native_stair_slab(world, &c.name) {
                continue;
            }
            let c_lch = lab_to_lch(c.lab);
            let mut cost = lab_distance(target_lab, c.lab);
            if c_lch[1] > max_chroma {
                cost += (c_lch[1] - max_chroma) * 2.5;
            }
            cost += c.roughness * 16.0;
            if cost < best_cost {
                best_cost = cost;
                best_i = i;
            }
        }
        // Fallback if strict role filter was empty (still strictly architectural full blocks only!)
        if best_cost == f32::MAX {
            for (i, c) in cands.iter().enumerate() {
                if used_set.contains(&i) {
                    continue;
                }
                if !c.is_mod && !is_refined_palette_block(&c.name, "any") {
                    continue;
                }
                let cost = lab_distance(target_lab, c.lab);
                if cost < best_cost {
                    best_cost = cost;
                    best_i = i;
                }
            }
        }
        if best_cost == f32::MAX {
            for (i, c) in cands.iter().enumerate() {
                if used_set.contains(&i) {
                    continue;
                }
                let cost = lab_distance(target_lab, c.lab);
                if cost < best_cost {
                    best_cost = cost;
                    best_i = i;
                }
            }
        }
        used_set.insert(best_i);
        let ch = &cands[best_i];
        (ch.name.clone(), lab_to_lch(ch.lab), rgb_to_hex(ch.rgb))
    };

    // 1. Wall ramp (60% primary body: preserves both light limestone/plaster and dark slate/timber anchors!)
    let wall_mid_l = la.clamp(28.0, 82.0);
    let wall_c = (ca * chroma_scale).clamp(2.0, 22.0);
    let mut wall_ramp = Vec::with_capacity(3);
    let mut wall_l_sum = 0.0f32;
    for &dl in &[-9.0f32, 0.0, 8.0] {
        let (bn, chosen_lch, _) = pick_closest(
            [(wall_mid_l + dl).clamp(20.0, 94.0), wall_c, base_h],
            "wall",
            false,
            26.0,
            &mut used,
        );
        wall_l_sum += chosen_lch[0];
        wall_ramp.push(bn);
    }
    let wall_primary = wall_ramp[1].clone();
    let wall_actual_l = wall_l_sum / 3.0;
    let is_light_body = wall_actual_l >= 52.0;

    // 2. Foundation (grounded masonry/stone with native stair/slab, low chroma)
    let fnd_l = if is_light_body {
        (wall_actual_l - contrast_span - 6.0).clamp(18.0, 44.0)
    } else {
        (wall_actual_l - 10.0).clamp(14.0, 34.0)
    };
    let (foundation, _, _) = pick_closest(
        [fnd_l, (wall_c * 0.45).clamp(1.0, 12.0), base_h],
        "foundation",
        true,
        15.0,
        &mut used,
    );

    // 3. Structural trim / pillar (30% structure tier: enforce >= min_sep relative L* contrast from wall!)
    let min_sep = match contrast.as_str() {
        "soft" => 15.0f32,
        "dramatic" => 30.0f32,
        _ => 22.0f32,
    };
    let trim_l = if is_light_body {
        (wall_actual_l - contrast_span.max(min_sep)).clamp(20.0, 48.0)
    } else {
        (wall_actual_l + contrast_span.max(min_sep)).clamp(62.0, 88.0)
    };
    let (trim, trim_lch, _) = pick_closest(
        [
            trim_l,
            (wall_c * 0.75).clamp(2.0, 18.0),
            (base_h + 8.0) % 360.0,
        ],
        "trim",
        true,
        22.0,
        &mut used,
    );

    // 4. Roof ramp (3 cohesive blocks with harmony hue shift, HARD-REQUIRING native stair/slab on primary!)
    let roof_h = (base_h + roof_dh).rem_euclid(360.0);
    let (roof_mid_l, roof_c) = match roof_tone.as_str() {
        "lighter" => (72.0f32, (ca * 0.65).clamp(4.0, 22.0)),
        "accent_hue" | "accent" => (42.0f32, (ca * 0.95).clamp(12.0, 30.0)),
        _ => (
            if is_light_body { 30.0f32 } else { 24.0f32 },
            (ca * 0.70).clamp(3.0, 22.0),
        ), // darker grounded roof
    };
    let mut roof_ramp = Vec::with_capacity(3);
    for &dl in &[-8.0f32, 0.0, 8.0] {
        let (bn, _, _) = pick_closest(
            [(roof_mid_l + dl).clamp(16.0, 86.0), roof_c, roof_h],
            "roof",
            true,
            32.0,
            &mut used,
        );
        roof_ramp.push(bn);
    }
    let roof_primary = roof_ramp[1].clone();

    // 5. Accent (<= 8% focal character tier: clear value polarity <= 42 or >= 78 so accents punctuate instead of muddying mid-tones!)
    let accent_h = (base_h + accent_dh).rem_euclid(360.0);
    let accent_l = if is_light_body {
        // Dark rich accent on light walls (or bright highlight if wall is already mid-light <= 64)
        if wall_actual_l >= 66.0 { 36.0 } else { 82.0 }
    } else {
        // Bright luminous focal accent on dark walls
        82.0
    };
    let (accent, accent_lch, _) = pick_closest(
        [accent_l, (ca * 1.1).clamp(16.0, 34.0), accent_h],
        "accent",
        false,
        38.0,
        &mut used,
    );

    // 6. Grounded neutral road/plaza ramp (3 masonry blocks, low chroma <= 10)
    let mut road_ramp = Vec::with_capacity(3);
    for &rl in &[36.0f32, 48.0, 60.0] {
        let (bn, _, _) = pick_closest([rl, 4.0, base_h], "road", false, 12.0, &mut used);
        road_ramp.push(bn);
    }

    let (trim_stairs, trim_slab) = world.palette.stair_slab_pair(&trim);
    let (roof_stairs, roof_slab) = world.palette.stair_slab_pair(&roof_primary);
    let (foundation_stairs, foundation_slab) = world.palette.stair_slab_pair(&foundation);
    let delta_l_wall_struct = (wall_actual_l - trim_lch[0]).abs();

    Ok(serde_json::json!({
        "anchor": anchor,
        "anchor_hex": rgb_to_hex(anchor_rgb),
        "anchor_lch": [la.round(), ca.round(), ha.round()],
        "harmony": harmony,
        "contrast": contrast,
        "roof_tone": roof_tone,
        "foundation": foundation,
        "foundation_stairs": foundation_stairs,
        "foundation_slab": foundation_slab,
        "wall": wall_primary,
        "wall_ramp": wall_ramp,
        "trim": trim,
        "trim_stairs": trim_stairs,
        "trim_slab": trim_slab,
        "roof": roof_primary,
        "roof_ramp": roof_ramp,
        "roof_stairs": roof_stairs,
        "roof_slab": roof_slab,
        "accent": accent,
        "road_ramp": road_ramp,
        "value_hierarchy": {
            "scheme": if is_light_body { "light_body_dark_structure" } else { "dark_body_light_structure" },
            "wall_l_star": (wall_actual_l * 10.0).round() / 10.0,
            "structure_l_star": (trim_lch[0] * 10.0).round() / 10.0,
            "accent_l_star": (accent_lch[0] * 10.0).round() / 10.0,
            "delta_l_wall_structure": (delta_l_wall_struct * 10.0).round() / 10.0,
            "recommended_area_pct": {
                "primary": 60,
                "structure": 30,
                "accent_max": 8
            }
        }
    }))
}

/// Perceptual CIELAB palette harmony audit over exposed architectural blocks (ZERO hardcoded palettes!).
/// Measures extreme chroma overload (`C* > 42`), competing saturated hue clash (`> 55°`), and tonal flatness.
pub fn audit_palette_harmony_lab(
    world: &World,
    arch_counts: &HashMap<String, usize>,
    arch_total: usize,
) -> serde_json::Value {
    if arch_total == 0 || arch_counts.is_empty() {
        return serde_json::json!({
            "harmony_clash": false,
            "flat_tonal_range": false,
            "high_chroma_pct": 0.0,
            "clashing_hues_deg": 0.0,
            "lightness_range": 0.0,
            "loud_blocks": [],
        });
    }

    let mut high_chroma_voxels = 0usize;
    let mut min_l = 100.0f32;
    let mut max_l = 0.0f32;
    let mut sat_hues: Vec<(f32, String, usize)> = Vec::new();
    let mut loud_blocks: Vec<(String, f32, f32, usize)> = Vec::new();

    for (bname, &cnt) in arch_counts {
        if cnt == 0 {
            continue;
        }
        let share = cnt as f32 / arch_total as f32;
        let lab = match resolve_stop_lab(world, bname, false) {
            Ok((_, l)) => l,
            Err(_) => continue,
        };
        let [l, c, h] = lab_to_lch(lab);
        if share >= 0.03 {
            min_l = min_l.min(l);
            max_l = max_l.max(l);
        }
        if c > 42.0 {
            high_chroma_voxels += cnt;
            loud_blocks.push((bname.clone(), c, h, cnt));
        }
        if c > 34.0 && share >= 0.05 {
            sat_hues.push((h, bname.clone(), cnt));
        }
    }

    let high_chroma_pct = (high_chroma_voxels as f32 / arch_total as f32) * 100.0;
    let lightness_range = if max_l >= min_l { max_l - min_l } else { 0.0 };
    let mut max_hue_spread = 0.0f32;
    for i in 0..sat_hues.len() {
        for j in (i + 1)..sat_hues.len() {
            max_hue_spread = max_hue_spread.max(hue_diff_deg(sat_hues[i].0, sat_hues[j].0));
        }
    }

    loud_blocks.sort_by_key(|b| std::cmp::Reverse(b.3));
    let loud_json: Vec<serde_json::Value> = loud_blocks
        .iter()
        .take(4)
        .map(|(n, c, h, cnt)| {
            serde_json::json!({
                "block": n,
                "chroma": c.round(),
                "hue_deg": h.round(),
                "pct": ((*cnt as f32 / arch_total as f32) * 1000.0).round() / 10.0,
            })
        })
        .collect();

    let harmony_clash = high_chroma_pct > 28.0 && max_hue_spread > 55.0;
    let flat_tonal_range = arch_total >= 120 && lightness_range < 14.0 && arch_counts.len() <= 4;

    serde_json::json!({
        "harmony_clash": harmony_clash,
        "flat_tonal_range": flat_tonal_range,
        "high_chroma_pct": (high_chroma_pct * 10.0).round() / 10.0,
        "clashing_hues_deg": max_hue_spread.round(),
        "lightness_range": lightness_range.round(),
        "loud_blocks": loud_json,
    })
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
        assert_eq!(
            uniq.len(),
            6,
            "Expected 6 distinct gradient blocks, got {:?}",
            solved.palette
        );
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
        assert!(
            l_end > l_start + 30.0,
            "Expected dark->bright LAB progression: {} -> {}",
            l_start,
            l_end
        );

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
        assert!(
            res.blocks_painted > 150,
            "Expected exterior shell painted, got {}",
            res.blocks_painted
        );
        // Interior core (3, 67, 3) MUST remain untouched stone when `only_exposed = true`!
        assert_eq!(
            w.get_id(3, 67, 3),
            st,
            "only_exposed=true must leave interior core untouched!"
        );
        assert!(
            w.undo().is_some(),
            "Gradient paint must be atomically undoable!"
        );

        // 3) Pure CIELAB palette harmony solver (zero hardcoded styles!) + clash auditor
        let harm = solve_palette_harmony(
            &w,
            &serde_json::json!({
                "anchor": "#9C6B4E",
                "harmony": "analogous",
                "contrast": "balanced",
                "roof_tone": "darker"
            }),
        )
        .unwrap();
        assert_eq!(harm["wall_ramp"].as_array().unwrap().len(), 3);
        assert_eq!(harm["roof_ramp"].as_array().unwrap().len(), 3);
        assert!(harm["trim"].as_str().unwrap().len() > 2);
        assert!(harm["roof_stairs"].as_str().unwrap().ends_with("_stairs"));

        let mut clash_map = HashMap::new();
        clash_map.insert("yellow_concrete".to_string(), 120);
        clash_map.insert("magenta_concrete".to_string(), 120);
        clash_map.insert("lime_concrete".to_string(), 120);
        let clash_rep = audit_palette_harmony_lab(&w, &clash_map, 360);
        assert_eq!(
            clash_rep["harmony_clash"], true,
            "Expected neon clash flagged: {}",
            clash_rep
        );

        let mut calm_map = HashMap::new();
        calm_map.insert("calcite".to_string(), 180);
        calm_map.insert("deepslate_tiles".to_string(), 120);
        calm_map.insert("spruce_planks".to_string(), 60);
        let calm_rep = audit_palette_harmony_lab(&w, &calm_map, 360);
        assert_eq!(
            calm_rep["harmony_clash"], false,
            "Calm palette must not flag clash: {}",
            calm_rep
        );

        // Verify 3-tier relative L* value hierarchy works for BOTH light-body and dark-body anchors
        let light_harm = solve_palette_harmony(
            &w,
            &serde_json::json!({
                "anchor": "calcite",
                "harmony": "analogous",
                "contrast": "balanced"
            }),
        )
        .unwrap();
        let lvh = &light_harm["value_hierarchy"];
        assert_eq!(lvh["scheme"], "light_body_dark_structure");
        assert!(
            lvh["delta_l_wall_structure"].as_f64().unwrap_or(0.0) >= 15.0,
            "Light body must clearly separate structure L*: {}",
            lvh
        );
        assert_eq!(lvh["recommended_area_pct"]["accent_max"], 8);

        let dark_harm = solve_palette_harmony(
            &w,
            &serde_json::json!({
                "anchor": "deepslate_bricks",
                "harmony": "analogous",
                "contrast": "balanced"
            }),
        )
        .unwrap();
        let dvh = &dark_harm["value_hierarchy"];
        assert_eq!(dvh["scheme"], "dark_body_light_structure");
        assert!(
            dvh["wall_l_star"].as_f64().unwrap_or(100.0) < 52.0,
            "Dark anchor must remain a dark-body palette: {}",
            dvh
        );
        assert!(
            dvh["delta_l_wall_structure"].as_f64().unwrap_or(0.0) >= 15.0,
            "Dark body must separate structure L* upward: {}",
            dvh
        );
    }
}
