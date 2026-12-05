//! Ouranix v1.0.9 Pro — Macro/Meso Architectural Engine & L0.5 Terrain-Constraint Solver
//!
//! Solves the large-scale voxel architecture gap while keeping strictly 49 MCP tools:
//! 1. L0.5 Terrain Constraint Analyzer (`analyze_site_constraints`) & 18-technique Hillside
//!    Grounding Solver (`build_site_grounding`: plinth/terrace/drop_floor/stilts/cantilever/auto).
//! 2. Meso CGA Facade Compiler (`build_cga_facade`): Base-Shaft-Crown 3-part hierarchy,
//!    4..8-block proportional relief, Giant-Order pilasters, rhythmic A-B-C-B-A bays,
//!    6 architectural arch vocabularies, and human-scale anchors.
//! 3. Multi-Wing Intersecting Curved Roof Solver (`build_multi_wing_roof`): exact analytical
//!    upper-envelope `max_i(roof_y_i(x,z))` solving true 3D valley gutters (天沟) across
//!    L / T / U / Cross / Courtyard wing unions, with straight/concave_eave/convex_dome/ogee/
//!    gambrel/mansard profiles, corner lift, slope-matched stairs/slabs, and roof dormers.
//! 4. Greybox -> Meso -> Detailed Macro Massing Compiler (`build_macro_massing`): multi-wing
//!    interlocking architectural complexes with auto-grounding, walkable floor plates, open
//!    wing junctions, unified valley roofs, towers, bridges, and courtyard negative spaces.
//! 5. Organic Urban Parcel Fabric Compiler (`build_urban_parcel_fabric`): curved-street parcel
//!    subdivision with watertight 2x2 supersampled party-wall attached townhouses, varied roofs,
//!    street-level arcades, deliberate cross-alleys, and per-parcel slope grounding.
//! 6. Macro/Meso Large-Building Auditor (`run_macro_audit`): relief-to-width ratio, vertical
//!    tripartite hierarchy, bay repetition monotony entropy, fifth-facade roof richness,
//!    void ratio, skyline complexity, and CIELAB figure-ground ΔE contrast.

use crate::arch_geom::derive_subblock_name;
use crate::color_gradient::rgb_to_lab;
use crate::palette::Palette;
use crate::world::World;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

// ============================================================================
// Shared JSON, PRNG, Terrain & Style Palette Helpers
// ============================================================================

fn j_str<'a>(v: &'a Value, k: &str, def: &'a str) -> &'a str {
    v.get(k)
        .and_then(|x| x.as_str())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or(def)
}

fn j_i32(v: &Value, k: &str, def: i32) -> i32 {
    v.get(k).and_then(|x| x.as_i64()).map(|n| n as i32).unwrap_or(def)
}

fn j_f32(v: &Value, k: &str, def: f32) -> f32 {
    v.get(k).and_then(|x| x.as_f64()).map(|n| n as f32).unwrap_or(def)
}

fn j_bool(v: &Value, k: &str, def: bool) -> bool {
    v.get(k).and_then(|x| x.as_bool()).unwrap_or(def)
}

#[derive(Clone)]
struct Rng64(u64);

impl Rng64 {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_add(0x9E37_79B9_7F4A_7C15))
    }
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }
    fn range_i32(&mut self, lo: i32, hi: i32) -> i32 {
        if hi <= lo {
            return lo;
        }
        let span = (hi - lo + 1) as u64;
        lo + (self.next_u64() % span) as i32
    }
}

/// Natural solid terrain surface Y at (x, z), skipping leaves/logs/flora/snow/air so trees
/// never distort slope gradients or foundation grounding!
fn terrain_ground_y(world: &World, x: i32, z: i32, max_y_hint: Option<i32>) -> Option<(i32, bool)> {
    let top = world.surface_y(x, z, max_y_hint);
    if top <= world.min_y_limit {
        return None;
    }
    let min_scan = (top - 36).max(world.min_y_limit);
    for y in (min_scan..=top).rev() {
        let id = world.get_id(x, y, z);
        if id == 0 {
            continue;
        }
        let vis = match world.palette.id_to_vis.get(id as usize) {
            Some(v) => v,
            None => continue,
        };
        let b = vis.base_name.as_str();
        if vis.is_water || b == "lava" {
            return Some((y, true));
        }
        if is_foliage_or_decor(b) {
            continue;
        }
        if vis.is_full_cube || b.ends_with("_slab") || b.ends_with("_stairs") {
            return Some((y, false));
        }
    }
    Some((top, false))
}

fn is_foliage_or_decor(base: &str) -> bool {
    base.ends_with("_leaves")
        || base.ends_with("_log")
        || base.ends_with("_wood")
        || base.contains("grass")
        || base.contains("fern")
        || base.contains("flower")
        || base.contains("vine")
        || base.contains("bush")
        || base.contains("sapling")
        || base.contains("mushroom")
        || base.contains("petals")
        || base == "snow"
        || base == "moss_carpet"
        || base == "dandelion"
        || base == "poppy"
        || base == "blue_orchid"
        || base == "allium"
        || base == "azure_bluet"
        || base == "cornflower"
        || base == "lily_of_the_valley"
        || base == "bamboo"
        || base == "sugar_cane"
        || base == "cactus"
        || base == "lantern"
        || base == "torch"
        || base == "wall_torch"
}

#[derive(Clone, Debug)]
struct ArchPalette {
    base_stone: String,
    dark_stone: String,
    wall: String,
    wall_accent: String,
    trim: String,
    pillar: String,
    arch: String,
    glass: String,
    window_frame: String,
    cornice: String,
    roof: String,
    ridge: String,
    soffit: String,
    floor: String,
    wood: String,
    fence: String,
    door: String,
    light: String,
    awning_a: String,
    awning_b: String,
}

impl ArchPalette {
    fn for_style(style: &str) -> Self {
        match style.to_lowercase().as_str() {
            "jiangnan" | "huizhou" | "suzhou" => Self {
                base_stone: "andesite".into(),
                dark_stone: "mossy_stone_bricks".into(),
                wall: "calcite".into(),
                wall_accent: "white_terracotta".into(),
                trim: "dark_oak_planks".into(),
                pillar: "dark_oak_log".into(),
                arch: "spruce_planks".into(),
                glass: "white_stained_glass_pane".into(),
                window_frame: "bamboo_trapdoor".into(),
                cornice: "deepslate_tiles".into(),
                roof: "deepslate_tiles".into(),
                ridge: "deepslate_tile_wall".into(),
                soffit: "dark_oak_planks".into(),
                floor: "andesite".into(),
                wood: "stripped_dark_oak_log".into(),
                fence: "dark_oak_fence".into(),
                door: "dark_oak_door".into(),
                light: "lantern".into(),
                awning_a: "white_wool".into(),
                awning_b: "light_gray_wool".into(),
            },
            "mediterranean" | "italian" | "greek" | "tuscan" => Self {
                base_stone: "smooth_sandstone".into(),
                dark_stone: "mud_bricks".into(),
                wall: "calcite".into(),
                wall_accent: "white_terracotta".into(),
                trim: "cut_sandstone".into(),
                pillar: "smooth_sandstone".into(),
                arch: "smooth_sandstone".into(),
                glass: "light_blue_stained_glass_pane".into(),
                window_frame: "warped_trapdoor".into(),
                cornice: "terracotta".into(),
                roof: "bricks".into(),
                ridge: "orange_terracotta".into(),
                soffit: "spruce_planks".into(),
                floor: "smooth_sandstone".into(),
                wood: "stripped_oak_log".into(),
                fence: "iron_bars".into(),
                door: "oak_door".into(),
                light: "lantern".into(),
                awning_a: "white_wool".into(),
                awning_b: "light_blue_wool".into(),
            },
            "nordic" | "scandinavian" | "alpine" => Self {
                base_stone: "cobbled_deepslate".into(),
                dark_stone: "deepslate_bricks".into(),
                wall: "spruce_planks".into(),
                wall_accent: "stripped_spruce_log".into(),
                trim: "dark_oak_planks".into(),
                pillar: "spruce_log".into(),
                arch: "spruce_planks".into(),
                glass: "yellow_stained_glass_pane".into(),
                window_frame: "spruce_trapdoor".into(),
                cornice: "deepslate_tiles".into(),
                roof: "deepslate_tiles".into(),
                ridge: "spruce_log".into(),
                soffit: "spruce_planks".into(),
                floor: "spruce_planks".into(),
                wood: "spruce_log".into(),
                fence: "spruce_fence".into(),
                door: "spruce_door".into(),
                light: "lantern".into(),
                awning_a: "red_wool".into(),
                awning_b: "white_wool".into(),
            },
            "chinese" | "tang_song" | "tang" | "song" | "east_asian" => Self {
                base_stone: "smooth_quartz".into(),
                dark_stone: "polished_andesite".into(),
                wall: "red_terracotta".into(),
                wall_accent: "white_concrete".into(),
                trim: "stripped_dark_oak_log".into(),
                pillar: "red_nether_bricks".into(),
                arch: "dark_oak_planks".into(),
                glass: "white_stained_glass_pane".into(),
                window_frame: "spruce_trapdoor".into(),
                cornice: "oxidized_cut_copper".into(),
                roof: "dark_prismarine".into(),
                ridge: "gold_block".into(),
                soffit: "dark_oak_planks".into(),
                floor: "polished_diorite".into(),
                wood: "stripped_spruce_log".into(),
                fence: "dark_oak_fence".into(),
                door: "dark_oak_door".into(),
                light: "lantern".into(),
                awning_a: "red_wool".into(),
                awning_b: "yellow_wool".into(),
            },
            "japanese" | "japanese_machiya" | "edo" | "zen" => Self {
                base_stone: "cobblestone".into(),
                dark_stone: "deepslate_bricks".into(),
                wall: "calcite".into(),
                wall_accent: "diorite".into(),
                trim: "dark_oak_log".into(),
                pillar: "stripped_dark_oak_log".into(),
                arch: "spruce_planks".into(),
                glass: "white_stained_glass_pane".into(),
                window_frame: "dark_oak_trapdoor".into(),
                cornice: "deepslate_tiles".into(),
                roof: "deepslate_tiles".into(),
                ridge: "calcite".into(),
                soffit: "spruce_planks".into(),
                floor: "spruce_planks".into(),
                wood: "dark_oak_log".into(),
                fence: "dark_oak_fence".into(),
                door: "spruce_door".into(),
                light: "lantern".into(),
                awning_a: "blue_wool".into(),
                awning_b: "white_wool".into(),
            },
            "desert" | "desert_byzantine" | "desert_adobe" | "islamic" | "byzantine" => Self {
                base_stone: "cut_sandstone".into(),
                dark_stone: "cut_red_sandstone".into(),
                wall: "smooth_sandstone".into(),
                wall_accent: "mud_bricks".into(),
                trim: "terracotta".into(),
                pillar: "chiseled_sandstone".into(),
                arch: "smooth_quartz".into(),
                glass: "light_blue_stained_glass".into(),
                window_frame: "spruce_trapdoor".into(),
                cornice: "cut_red_sandstone".into(),
                roof: "oxidized_cut_copper".into(),
                ridge: "gold_block".into(),
                soffit: "stripped_jungle_log".into(),
                floor: "smooth_sandstone".into(),
                wood: "stripped_spruce_log".into(),
                fence: "oak_fence".into(),
                door: "spruce_door".into(),
                light: "lantern".into(),
                awning_a: "red_wool".into(),
                awning_b: "cyan_wool".into(),
            },
            "steampunk" | "victorian" | "victorian_mansard" => Self {
                base_stone: "deepslate_bricks".into(),
                dark_stone: "polished_deepslate".into(),
                wall: "bricks".into(),
                wall_accent: "mud_bricks".into(),
                trim: "tuff_bricks".into(),
                pillar: "polished_tuff".into(),
                arch: "cut_copper".into(),
                glass: "tinted_glass".into(),
                window_frame: "dark_oak_trapdoor".into(),
                cornice: "weathered_cut_copper".into(),
                roof: "oxidized_cut_copper".into(),
                ridge: "cut_copper".into(),
                soffit: "dark_oak_planks".into(),
                floor: "tuff_bricks".into(),
                wood: "stripped_dark_oak_log".into(),
                fence: "iron_bars".into(),
                door: "dark_oak_door".into(),
                light: "copper_bulb[lit=true]".into(),
                awning_a: "brown_wool".into(),
                awning_b: "orange_wool".into(),
            },
            "modern" | "modern_brutalist" | "modern_coastal" | "brutalist" => Self {
                base_stone: "polished_andesite".into(),
                dark_stone: "gray_concrete".into(),
                wall: "white_concrete".into(),
                wall_accent: "smooth_stone".into(),
                trim: "light_gray_concrete".into(),
                pillar: "smooth_stone".into(),
                arch: "white_concrete".into(),
                glass: "gray_stained_glass".into(),
                window_frame: "cyan_terracotta".into(),
                cornice: "smooth_quartz".into(),
                roof: "smooth_stone".into(),
                ridge: "white_concrete".into(),
                soffit: "stripped_jungle_log".into(),
                floor: "smooth_quartz".into(),
                wood: "stripped_jungle_log".into(),
                fence: "iron_bars".into(),
                door: "iron_door".into(),
                light: "sea_lantern".into(),
                awning_a: "white_wool".into(),
                awning_b: "light_gray_wool".into(),
            },
            "cyberpunk" | "cyberpunk_kowloon" | "scifi" => Self {
                base_stone: "polished_blackstone_bricks".into(),
                dark_stone: "deepslate_tiles".into(),
                wall: "gray_concrete".into(),
                wall_accent: "basalt".into(),
                trim: "cyan_terracotta".into(),
                pillar: "polished_deepslate".into(),
                arch: "polished_blackstone".into(),
                glass: "light_blue_stained_glass".into(),
                window_frame: "iron_bars".into(),
                cornice: "oxidized_copper_grate".into(),
                roof: "deepslate_tiles".into(),
                ridge: "sea_lantern".into(),
                soffit: "gray_concrete".into(),
                floor: "polished_blackstone".into(),
                wood: "polished_deepslate".into(),
                fence: "iron_bars".into(),
                door: "iron_door".into(),
                light: "sea_lantern".into(),
                awning_a: "magenta_stained_glass".into(),
                awning_b: "cyan_stained_glass".into(),
            },
            "fantasy" | "elven" | "organic" => Self {
                base_stone: "mossy_stone_bricks".into(),
                dark_stone: "tuff_bricks".into(),
                wall: "calcite".into(),
                wall_accent: "smooth_quartz".into(),
                trim: "stripped_pale_oak_log".into(),
                pillar: "quartz_pillar".into(),
                arch: "oxidized_cut_copper".into(),
                glass: "light_blue_stained_glass_pane".into(),
                window_frame: "pale_oak_trapdoor".into(),
                cornice: "prismarine_bricks".into(),
                roof: "oxidized_cut_copper".into(),
                ridge: "gold_block".into(),
                soffit: "pale_oak_planks".into(),
                floor: "calcite".into(),
                wood: "pale_oak_log".into(),
                fence: "pale_oak_fence".into(),
                door: "pale_oak_door".into(),
                light: "ochre_froglight".into(),
                awning_a: "cyan_wool".into(),
                awning_b: "white_wool".into(),
            },
            "classical" | "baroque" | "renaissance" => Self {
                base_stone: "tuff_bricks".into(),
                dark_stone: "stone_bricks".into(),
                wall: "smooth_sandstone".into(),
                wall_accent: "calcite".into(),
                trim: "smooth_quartz".into(),
                pillar: "quartz_pillar".into(),
                arch: "smooth_quartz".into(),
                glass: "gray_stained_glass_pane".into(),
                window_frame: "spruce_trapdoor".into(),
                cornice: "smooth_quartz".into(),
                roof: "weathered_cut_copper".into(),
                ridge: "polished_andesite".into(),
                soffit: "oak_planks".into(),
                floor: "polished_diorite".into(),
                wood: "stripped_spruce_log".into(),
                fence: "stone_brick_wall".into(),
                door: "dark_oak_door".into(),
                light: "lantern".into(),
                awning_a: "white_wool".into(),
                awning_b: "blue_wool".into(),
            },
            // Default: gothic / medieval_timber
            _ => Self {
                base_stone: "deepslate_bricks".into(),
                dark_stone: "cobbled_deepslate".into(),
                wall: "stone_bricks".into(),
                wall_accent: "tuff_bricks".into(),
                trim: "polished_andesite".into(),
                pillar: "tuff_bricks".into(),
                arch: "stone_bricks".into(),
                glass: "blue_stained_glass_pane".into(),
                window_frame: "spruce_trapdoor".into(),
                cornice: "deepslate_brick_slab".into(),
                roof: "deepslate_tiles".into(),
                ridge: "polished_deepslate".into(),
                soffit: "spruce_planks".into(),
                floor: "polished_andesite".into(),
                wood: "stripped_spruce_log".into(),
                fence: "spruce_fence".into(),
                door: "spruce_door".into(),
                light: "lantern".into(),
                awning_a: "red_wool".into(),
                awning_b: "white_wool".into(),
            },
        }
    }

    fn apply_overrides(&mut self, args: &Value) {
        let pal = args.get("palette").unwrap_or(args);
        let ov = |slot: &mut String, keys: &[&str]| {
            for k in keys {
                if let Some(s) = pal.get(*k).and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty()) {
                    *slot = s.to_string();
                    return;
                }
                if let Some(s) = args.get(*k).and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty()) {
                    *slot = s.to_string();
                    return;
                }
            }
        };
        ov(&mut self.base_stone, &["base_stone", "plinth", "stone"]);
        ov(&mut self.dark_stone, &["dark_stone", "foundation"]);
        ov(&mut self.wall, &["wall", "main_wall"]);
        ov(&mut self.wall_accent, &["wall_accent", "accent"]);
        ov(&mut self.trim, &["trim", "frame"]);
        ov(&mut self.pillar, &["pillar", "column", "buttress"]);
        ov(&mut self.arch, &["arch", "arch_stone"]);
        ov(&mut self.glass, &["glass", "window", "glazing"]);
        ov(&mut self.window_frame, &["window_frame", "shutter"]);
        ov(&mut self.cornice, &["cornice", "crown"]);
        ov(&mut self.roof, &["roof", "roof_block"]);
        ov(&mut self.ridge, &["ridge", "roof_trim"]);
        ov(&mut self.soffit, &["soffit"]);
        ov(&mut self.floor, &["floor"]);
        ov(&mut self.wood, &["wood", "timber", "brace"]);
        ov(&mut self.fence, &["fence", "railing"]);
        ov(&mut self.door, &["door"]);
        ov(&mut self.light, &["light", "lantern"]);
    }
}

fn stair_for(base: &str, facing: &str, half: &str) -> String {
    let bare = base.split('[').next().unwrap_or(base).trim_start_matches("minecraft:");
    let st = derive_subblock_name(bare, "_stairs")
        .unwrap_or_else(|| Palette::stair_slab_pair_for_base(bare).0.to_string());
    format!("{}[facing={},half={}]", st, facing, half)
}

fn slab_for(base: &str, kind: &str) -> String {
    let bare = base.split('[').next().unwrap_or(base).trim_start_matches("minecraft:");
    let sl = derive_subblock_name(bare, "_slab")
        .unwrap_or_else(|| Palette::stair_slab_pair_for_base(bare).1.to_string());
    format!("{}[type={}]", sl, kind)
}

fn wall_for(base: &str) -> String {
    let bare = base.split('[').next().unwrap_or(base).trim_start_matches("minecraft:");
    if let Some(w) = derive_subblock_name(bare, "_wall") {
        // Guard against invalid vanilla walls
        if !matches!(
            w.as_str(),
            "stone_wall"
                | "smooth_stone_wall"
                | "quartz_wall"
                | "polished_andesite_wall"
                | "polished_diorite_wall"
                | "polished_granite_wall"
                | "cut_copper_wall"
        ) && !w.contains("oak_wall")
            && !w.contains("spruce_wall")
            && !w.contains("birch_wall")
            && !w.contains("jungle_wall")
            && !w.contains("acacia_wall")
            && !w.contains("cherry_wall")
            && !w.contains("mangrove_wall")
            && !w.contains("bamboo_wall")
            && !w.contains("crimson_wall")
            && !w.contains("warped_wall")
        {
            return w;
        }
    }
    if bare.contains("deepslate") || bare.contains("blackstone") {
        "deepslate_brick_wall".into()
    } else if bare.contains("sandstone") {
        if bare.contains("red") {
            "red_sandstone_wall".into()
        } else {
            "sandstone_wall".into()
        }
    } else if bare.contains("mud") {
        "mud_brick_wall".into()
    } else if bare.contains("brick") && !bare.contains("stone") {
        "brick_wall".into()
    } else if bare.contains("tuff") {
        "tuff_brick_wall".into()
    } else if bare.contains("diorite") || bare.contains("quartz") || bare.contains("calcite") || bare.contains("white") {
        "diorite_wall".into()
    } else {
        "stone_brick_wall".into()
    }
}

fn put(world: &mut World, x: i32, y: i32, z: i32, spec: &str) {
    if y < world.min_y_limit || y > world.max_y_limit {
        return;
    }
    let id = world.palette.get_or_insert(spec);
    world.set_id(x, y, z, id);
}

fn slope_zone_for_pct(pct: f32) -> &'static str {
    if pct < 3.0 {
        "flat_lt3"
    } else if pct < 10.0 {
        "gentle_3_10"
    } else if pct < 25.0 {
        "medium_10_25"
    } else if pct < 50.0 {
        "steep_25_50"
    } else {
        "cliff_50_100"
    }
}

fn grounding_for_slope_zone(zone: &str) -> (&'static str, Vec<&'static str>, i32) {
    match zone {
        "flat_lt3" => ("on_grade", vec!["tai"], 2),
        "gentle_3_10" => ("on_grade", vec!["tai", "po", "tuo"], 3),
        "medium_10_25" => ("stepped", vec!["tai", "cuo", "tui", "pa"], 5),
        "steep_25_50" => ("elevated", vec!["diao_layer", "jia", "kua", "tiao"], 6),
        _ => ("elevated", vec!["jia", "tiao", "diao", "kao"], 4),
    }
}

fn compass_dir(dx: f64, dz: f64) -> &'static str {
    if dx.hypot(dz) < 1e-4 {
        return "none";
    }
    // Minecraft: +X = E, -X = W, +Z = S, -Z = N
    let deg = dz.atan2(dx).to_degrees(); // 0=E, 90=S, -90=N, +-180=W
    let a = (deg + 360.0) % 360.0;
    if a < 22.5 || a >= 337.5 {
        "E"
    } else if a < 67.5 {
        "SE"
    } else if a < 112.5 {
        "S"
    } else if a < 157.5 {
        "SW"
    } else if a < 202.5 {
        "W"
    } else if a < 247.5 {
        "NW"
    } else if a < 292.5 {
        "N"
    } else {
        "NE"
    }
}

// ============================================================================
// Pillar 1: L0.5 Terrain Constraint Analyzer & 18-Technique Grounding Solver
// ============================================================================

/// L0.5 Site Constraint Analyzer — scans terrain BEFORE architecture generation and emits
/// a machine-readable Morphogen-grade ConstraintSet + slope histogram + usable terraces!
pub fn analyze_site_constraints(world: &World, x0: i32, z0: i32, x1: i32, z1: i32) -> Value {
    let (xa, xb) = (x0.min(x1), x0.max(x1));
    let (za, zb) = (z0.min(z1), z0.max(z1));
    let span_x = (xb - xa + 1).max(1);
    let span_z = (zb - za + 1).max(1);
    let grid = span_x.max(span_z).clamp(8, 48) as usize;
    let step_x = (span_x as f64 / grid as f64).max(1.0);
    let step_z = (span_z as f64 / grid as f64).max(1.0);

    let mut hy = vec![i32::MIN; grid * grid];
    let mut is_water = vec![false; grid * grid];
    for gz in 0..grid {
        let wz = (za as f64 + (gz as f64 + 0.5) * step_z).floor() as i32;
        let wz = wz.clamp(za, zb);
        for gx in 0..grid {
            let wx = (xa as f64 + (gx as f64 + 0.5) * step_x).floor() as i32;
            let wx = wx.clamp(xa, xb);
            if let Some((y, wat)) = terrain_ground_y(world, wx, wz, None) {
                hy[gz * grid + gx] = y;
                is_water[gz * grid + gx] = wat;
            }
        }
    }

    let mut slopes: Vec<f32> = Vec::new();
    let mut zone_counts: HashMap<&'static str, usize> = HashMap::new();
    let mut grad_x_sum = 0.0f64;
    let mut grad_z_sum = 0.0f64;
    let mut lap_sum = 0.0f64;
    let mut lap_cnt = 0usize;
    let mut cell_slope = vec![-1.0f32; grid * grid];
    let mut min_y = i32::MAX;
    let mut max_y = i32::MIN;
    let mut water_cells = 0usize;

    for gz in 0..grid {
        for gx in 0..grid {
            let idx = gz * grid + gx;
            let yc = hy[idx];
            if yc == i32::MIN {
                continue;
            }
            if is_water[idx] {
                water_cells += 1;
                continue;
            }
            min_y = min_y.min(yc);
            max_y = max_y.max(yc);

            let xl = if gx > 0 && hy[idx - 1] > i32::MIN { hy[idx - 1] } else { yc };
            let xr = if gx + 1 < grid && hy[idx + 1] > i32::MIN { hy[idx + 1] } else { yc };
            let zu = if gz > 0 && hy[idx - grid] > i32::MIN { hy[idx - grid] } else { yc };
            let zd = if gz + 1 < grid && hy[idx + grid] > i32::MIN { hy[idx + grid] } else { yc };

            let dx_dist = (if gx > 0 && gx + 1 < grid { 2.0 } else { 1.0 }) * step_x;
            let dz_dist = (if gz > 0 && gz + 1 < grid { 2.0 } else { 1.0 }) * step_z;
            let dh_dx = (xr - xl) as f64 / dx_dist.max(1.0);
            let dh_dz = (zd - zu) as f64 / dz_dist.max(1.0);
            let sp = (dh_dx.hypot(dh_dz) * 100.0) as f32;
            cell_slope[idx] = sp;
            slopes.push(sp);
            *zone_counts.entry(slope_zone_for_pct(sp)).or_insert(0) += 1;

            grad_x_sum += dh_dx;
            grad_z_sum += dh_dz;

            if gx > 0 && gx + 1 < grid && gz > 0 && gz + 1 < grid {
                let lap = (xl + xr + zu + zd - 4 * yc) as f64;
                lap_sum += lap;
                lap_cnt += 1;
            }
        }
    }

    if slopes.is_empty() {
        return json!({
            "ok": false,
            "reason": "no_land_terrain_in_bounds",
            "water_cells": water_cells
        });
    }

    slopes.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mean_slope = slopes.iter().sum::<f32>() / slopes.len() as f32;
    let p50_slope = slopes[slopes.len() / 2];
    let p85_slope = slopes[(slopes.len() * 85 / 100).min(slopes.len() - 1)];
    let dominant_zone = slope_zone_for_pct(p50_slope);
    let (grounding, techniques, max_cut) = grounding_for_slope_zone(dominant_zone);

    let mean_lap = if lap_cnt > 0 { lap_sum / lap_cnt as f64 } else { 0.0 };
    let slope_shape = if mean_lap > 0.35 {
        "concave"
    } else if mean_lap < -0.35 {
        "convex"
    } else {
        "straight"
    };

    // Downhill drainage vector = negative mean gradient
    let drain_dir = compass_dir(-grad_x_sum, -grad_z_sum);
    let contour_deg = if grad_x_sum.hypot(grad_z_sum) > 1e-4 {
        let g_deg = grad_z_sum.atan2(grad_x_sum).to_degrees();
        let c = ((g_deg + 90.0) % 180.0 + 180.0) % 180.0;
        (c * 10.0).round() / 10.0
    } else {
        0.0
    };

    // Discover usable flat/gentle/medium terraces (BFS on cells with slope < 26%)
    let mut visited = vec![false; grid * grid];
    let mut terraces: Vec<Value> = Vec::new();
    for gz in 0..grid {
        for gx in 0..grid {
            let start = gz * grid + gx;
            if visited[start] || cell_slope[start] < 0.0 || cell_slope[start] >= 26.0 {
                continue;
            }
            let base_y = hy[start];
            let mut q = vec![(gx, gz)];
            visited[start] = true;
            let mut mem = Vec::new();
            while let Some((cx, cz)) = q.pop() {
                mem.push((cx, cz));
                for (dx, dz) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                    let nx = cx as isize + dx;
                    let nz = cz as isize + dz;
                    if nx < 0 || nz < 0 || nx >= grid as isize || nz >= grid as isize {
                        continue;
                    }
                    let ni = (nz as usize) * grid + (nx as usize);
                    if !visited[ni]
                        && cell_slope[ni] >= 0.0
                        && cell_slope[ni] < 26.0
                        && (hy[ni] - base_y).abs() <= 6
                    {
                        visited[ni] = true;
                        q.push((nx as usize, nz as usize));
                    }
                }
            }
            if mem.len() < 4 {
                continue;
            }
            let (mut gx0, mut gx1, mut gz0, mut gz1) = (grid, 0, grid, 0);
            let (mut y_sum, mut s_sum) = (0.0f64, 0.0f64);
            for &(mx, mz) in &mem {
                gx0 = gx0.min(mx);
                gx1 = gx1.max(mx);
                gz0 = gz0.min(mz);
                gz1 = gz1.max(mz);
                y_sum += hy[mz * grid + mx] as f64;
                s_sum += cell_slope[mz * grid + mx] as f64;
            }
            let avg_y = (y_sum / mem.len() as f64).round() as i32;
            let avg_s = ((s_sum / mem.len() as f64) * 10.0).round() / 10.0;
            let area = (mem.len() as f64 * step_x * step_z).round() as usize;
            let tz = slope_zone_for_pct(avg_s as f32);
            let (tg, ttech, _) = grounding_for_slope_zone(tz);
            let bx0 = xa + (gx0 as f64 * step_x).floor() as i32;
            let bx1 = (xa + ((gx1 + 1) as f64 * step_x).floor() as i32).min(xb);
            let bz0 = za + (gz0 as f64 * step_z).floor() as i32;
            let bz1 = (za + ((gz1 + 1) as f64 * step_z).floor() as i32).min(zb);
            terraces.push(json!({
                "xz_bounds": [bx0, bz0, bx1, bz1],
                "center": [(bx0 + bx1) / 2, avg_y, (bz0 + bz1) / 2],
                "y": avg_y,
                "area_m2": area,
                "slope_pct": avg_s,
                "slope_zone": tz,
                "recommended_grounding": tg,
                "recommended_techniques": ttech,
            }));
        }
    }
    terraces.sort_by(|a, b| {
        b["area_m2"].as_u64().unwrap_or(0).cmp(&a["area_m2"].as_u64().unwrap_or(0))
    });
    terraces.truncate(8);

    let total_land = slopes.len() as f64;
    let mut slope_hist = serde_json::Map::new();
    for k in ["flat_lt3", "gentle_3_10", "medium_10_25", "steep_25_50", "cliff_50_100"] {
        let c = *zone_counts.get(k).unwrap_or(&0);
        slope_hist.insert(k.to_string(), json!(((c as f64 / total_land) * 1000.0).round() / 10.0));
    }

    // Morphogen §3.4 Mountain Microclimate Siting Assessment (半山结穴 vs 谷底冷空气湖 vs 山巅强风剪切)
    let center_hy = hy[(grid / 2) * grid + (grid / 2)];
    let relief = (max_y - min_y).max(0);
    let rel_elev = if relief >= 6 && center_hy > i32::MIN {
        ((center_hy - min_y) as f32 / relief as f32).clamp(0.0, 1.0)
    } else {
        0.5
    };
    let (micro_zone, micro_score, micro_note) = if relief < 6 {
        ("flat_basin_neutral", 85, "平缓地形，无显著冷空气湖或山巅强风风险，注意基础排水")
    } else if rel_elev < 0.22 && slope_shape == "concave" {
        ("valley_cold_air_lake", 55, "谷底凹地易在晴夜汇聚冷空气湖（霜冻/湿雾），建议抬高台基或移至半山向阳台地")
    } else if rel_elev > 0.82 && slope_shape == "convex" {
        ("exposed_summit_wind", 62, "山巅凸脊暴露于强风剪切，建议做背风退台或降高庇护")
    } else {
        let bonus = if drain_dir == "S" || drain_dir == "SE" || drain_dir == "SW" { 96 } else { 90 };
        ("mid_slope_sunny_terrace", bonus, "半山腰台地（半山结穴）：避开谷底冷空气湖与山顶强风，冬夜气温高于谷底 3–5℃，为最优宅址")
    };

    json!({
        "ok": true,
        "bounds_xz": [xa, za, xb, zb],
        "elevation_range": [min_y, max_y],
        "relief_blocks": relief,
        "slope_pct_mean": (mean_slope * 10.0).round() / 10.0,
        "slope_pct_p50": (p50_slope * 10.0).round() / 10.0,
        "slope_pct_p85": (p85_slope * 10.0).round() / 10.0,
        "slope_zone_histogram_pct": slope_hist,
        "microclimate": {
            "siting_zone": micro_zone,
            "siting_score": micro_score,
            "relative_elevation_pct": (rel_elev * 100.0).round() as i32,
            "winter_wind_shadow": matches!(drain_dir, "S" | "SE" | "SW"),
            "note": micro_note
        },
        "constraint_set": {
            "slope_zone": dominant_zone,
            "slope_shape": slope_shape,
            "grounding": grounding,
            "techniques": techniques,
            "all_18_techniques": [
                "tai", "tiao", "diao", "po", "tuo", "suo",
                "kao", "kua", "jia", "cuo", "fen", "lian",
                "zhuan", "zuan", "tui", "rang", "diao_layer", "pa"
            ],
            "max_cut_blocks": max_cut,
            "max_cut_fill_ratio_pct": 30.0,
            "max_cantilever_blocks": 3,
            "max_road_grade_pct": { "full_blocks": 10.0, "slabs_stairs": 16.0 },
            "drain_direction": drain_dir,
            "contour_angle_deg": contour_deg,
            "recommended_orientation": if p50_slope >= 10.0 { "parallel_contour" } else { "free" },
            "anti_flat_pedestal_rule": "NEVER fill solid stone cubes on slopes >= 10%; use ouranix_build_structure(kind='site_grounding', technique='auto'|'tai'|'tiao'|'diao'|'po'|'tuo'|'suo'|'kao'|'kua'|'jia'|'cuo'|'fen'|'lian'|'zhuan'|'zuan'|'tui'|'rang'|'diao_layer'|'pa')"
        },
        "usable_terraces": terraces
    })
}

/// Morphogen §8 A Automatic Water Drainage Reachability BFS!
/// Traces downhill / non-ascending surface flow from perimeter low points outside `[x0..x1, z0..z1]`
/// up to `max_radius` blocks looking for natural water bodies or free boundary outflow.
pub fn check_drainage_bfs(
    world: &World,
    x0: i32,
    z0: i32,
    x1: i32,
    z1: i32,
    floor_y: i32,
    max_radius: i32,
) -> Value {
    let rad = max_radius.clamp(6, 40);
    let sx0 = x0 - rad;
    let sz0 = z0 - rad;
    let sx1 = x1 + rad;
    let sz1 = z1 + rad;
    let mut visited: HashSet<(i32, i32)> = HashSet::new();
    let mut queue: std::collections::VecDeque<(i32, i32, i32, usize)> = std::collections::VecDeque::new();

    // Seed ring directly around footprint perimeter (1 block outside)
    for x in (x0 - 1)..=(x1 + 1) {
        for &z in &[z0 - 1, z1 + 1] {
            if let Some((gy, wat)) = terrain_ground_y(world, x, z, Some(floor_y + 4)) {
                if wat {
                    return json!({
                        "passed": true,
                        "reaches_water": true,
                        "reaches_boundary": false,
                        "distance_blocks": 1,
                        "outlet": [x, gy, z]
                    });
                }
                if gy <= floor_y + 1 && visited.insert((x, z)) {
                    queue.push_back((x, z, gy, 0));
                }
            }
        }
    }
    for z in z0..=z1 {
        for &x in &[x0 - 1, x1 + 1] {
            if let Some((gy, wat)) = terrain_ground_y(world, x, z, Some(floor_y + 4)) {
                if wat {
                    return json!({
                        "passed": true,
                        "reaches_water": true,
                        "reaches_boundary": false,
                        "distance_blocks": 1,
                        "outlet": [x, gy, z]
                    });
                }
                if gy <= floor_y + 1 && visited.insert((x, z)) {
                    queue.push_back((x, z, gy, 0));
                }
            }
        }
    }

    let mut visited_count = 0usize;
    let mut lowest_pt = (x0, floor_y, z0);
    let mut reached_boundary = false;
    let mut boundary_dist = 0usize;
    let mut boundary_pt = [x0, floor_y, z0];

    while let Some((cx, cz, cy, dist)) = queue.pop_front() {
        visited_count += 1;
        if visited_count > 1600 {
            break;
        }
        if cy < lowest_pt.1 {
            lowest_pt = (cx, cy, cz);
        }
        if cx <= sx0 + 1 || cx >= sx1 - 1 || cz <= sz0 + 1 || cz >= sz1 - 1 {
            reached_boundary = true;
            boundary_dist = dist;
            boundary_pt = [cx, cy, cz];
            break;
        }
        for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let nx = cx + dx;
            let nz = cz + dz;
            if nx < sx0 || nx > sx1 || nz < sz0 || nz > sz1 {
                continue;
            }
            // Don't flow back inside the building footprint
            if nx >= x0 && nx <= x1 && nz >= z0 && nz <= z1 {
                continue;
            }
            if !visited.insert((nx, nz)) {
                continue;
            }
            if let Some((ny, wat)) = terrain_ground_y(world, nx, nz, Some(cy + 2)) {
                if wat && ny <= cy + 1 {
                    return json!({
                        "passed": true,
                        "reaches_water": true,
                        "reaches_boundary": false,
                        "distance_blocks": dist + 1,
                        "outlet": [nx, ny, nz]
                    });
                }
                if ny <= cy {
                    queue.push_back((nx, nz, ny, dist + 1));
                }
            }
        }
    }

    let has_clear_drop = lowest_pt.1 < floor_y;
    let passed = reached_boundary || has_clear_drop;
    json!({
        "passed": passed,
        "reaches_water": false,
        "reaches_boundary": reached_boundary,
        "distance_blocks": boundary_dist,
        "outlet": if reached_boundary { json!(boundary_pt) } else { json!([lowest_pt.0, lowest_pt.1, lowest_pt.2]) },
        "fallback_action": if passed { json!(null) } else { json!("open_drain") }
    })
}

/// Morphogen §8 `on_fail: "open_drain"` deterministic repair: carves a lined stone perimeter gutter
/// with downhill outlet trench so surface runoff never pools against the foundation!
pub fn carve_perimeter_drain(
    world: &mut World,
    x0: i32,
    z0: i32,
    x1: i32,
    z1: i32,
    floor_y: i32,
    drain_dir: &str,
) -> usize {
    let mut placed = 0usize;
    let gutter_y = floor_y - 1;
    // Lined perimeter stone-slab drip gutter 1 block outside footprint
    for x in (x0 - 1)..=(x1 + 1) {
        for &z in &[z0 - 1, z1 + 1] {
            put(world, x, gutter_y, z, "cobblestone_slab[type=bottom]");
            put(world, x, gutter_y + 1, z, "air");
            placed += 2;
        }
    }
    for z in z0..=z1 {
        for &x in &[x0 - 1, x1 + 1] {
            put(world, x, gutter_y, z, "cobblestone_slab[type=bottom]");
            put(world, x, gutter_y + 1, z, "air");
            placed += 2;
        }
    }
    // Downhill swale channel extending 10 blocks in drain direction
    let (dx, dz) = match drain_dir {
        "N" => (0, -1),
        "S" => (0, 1),
        "E" => (1, 0),
        "W" => (-1, 0),
        "NE" => (1, -1),
        "NW" => (-1, -1),
        "SE" => (1, 1),
        "SW" => (-1, 1),
        _ => (0, 1),
    };
    let start_x = if dx > 0 { x1 + 1 } else if dx < 0 { x0 - 1 } else { (x0 + x1) / 2 };
    let start_z = if dz > 0 { z1 + 1 } else if dz < 0 { z0 - 1 } else { (z0 + z1) / 2 };
    for step in 1..=10i32 {
        let tx = start_x + dx * step;
        let tz = start_z + dz * step;
        let ty = gutter_y - (step / 3);
        put(world, tx, ty - 1, tz, "mossy_cobblestone");
        put(world, tx, ty, tz, if step <= 3 { "iron_trapdoor[half=bottom,open=false]" } else { "cobblestone_slab[type=bottom]" });
        for cy in (ty + 1)..=(ty + 3) {
            put(world, tx, cy, tz, "air");
        }
        placed += 3;
    }
    placed
}

/// Build authentic architectural hillside grounding under a footprint (zero ugly solid cubes!).
pub fn build_site_grounding(world: &mut World, args: &Value) -> Value {
    let (x0, z0, x1, z1) = if let (Some(a0), Some(b0), Some(a1), Some(b1)) = (
        args.get("x0").and_then(|v| v.as_i64()),
        args.get("z0").and_then(|v| v.as_i64()),
        args.get("x1").and_then(|v| v.as_i64()),
        args.get("z1").and_then(|v| v.as_i64()),
    ) {
        (a0.min(a1) as i32, b0.min(b1) as i32, a0.max(a1) as i32, b0.max(b1) as i32)
    } else {
        let cx = j_i32(args, "cx", 0);
        let cz = j_i32(args, "cz", 0);
        let w = j_i32(args, "width", j_i32(args, "w", 24)).max(5);
        let d = j_i32(args, "depth", j_i32(args, "d", 18)).max(5);
        (cx - w / 2, cz - d / 2, cx - w / 2 + w - 1, cz - d / 2 + d - 1)
    };

    let w = (x1 - x0 + 1).max(4);
    let d = (z1 - z0 + 1).max(4);
    let style = j_str(args, "style", "gothic");
    let mut pal = ArchPalette::for_style(style);
    pal.apply_overrides(args);

    // Sample existing ground across footprint
    let mut gmap = vec![64i32; (w * d) as usize];
    let mut min_gy = i32::MAX;
    let mut max_gy = i32::MIN;
    let mut water_cnt = 0usize;
    for dz in 0..d {
        for dx in 0..w {
            let (gy, wat) = terrain_ground_y(world, x0 + dx, z0 + dz, None).unwrap_or((64, false));
            gmap[(dz * w + dx) as usize] = gy;
            min_gy = min_gy.min(gy);
            max_gy = max_gy.max(gy);
            if wat {
                water_cnt += 1;
            }
        }
    }
    if min_gy == i32::MAX {
        min_gy = 64;
        max_gy = 64;
    }

    let floor_y = args
        .get("floor_y")
        .or_else(|| args.get("y"))
        .and_then(|v| v.as_i64())
        .map(|v| v as i32)
        .unwrap_or(max_gy + 2);

    let span = (w.min(d) as f32).max(1.0);
    let slope_pct = ((max_gy - min_gy) as f32 / span) * 100.0;
    let drop = (floor_y - min_gy).max(0);
    let slope_zone = slope_zone_for_pct(slope_pct);

    let req_tech = j_str(args, "technique", "auto").to_lowercase();
    let enforce_hard_gate = j_bool(args, "enforce_hard_gate", false);
    let max_cut_fill_pct = j_f32(args, "max_cut_fill_ratio_pct", 30.0).clamp(5.0, 95.0);
    let mut tech = match req_tech.as_str() {
        "plinth" | "tai" => "plinth",
        "terrace" | "cuo" | "stepped" => "terrace",
        "drop_floor" | "diao_layer" | "undercroft" | "arcade" => "drop_floor",
        "stilts" | "jia" | "elevated" => "stilts",
        "cantilever" | "tiao" => "cantilever",
        // All 13 additional Morphogen §7.2 traditional hillside grounding techniques!
        "diao" => "diao",
        "po" => "po",
        "tuo" => "tuo",
        "suo" => "suo",
        "kao" => "kao",
        "kua" => "kua",
        "fen" => "fen",
        "lian" => "lian",
        "zhuan" => "zhuan",
        "zuan" => "zuan",
        "tui" => "tui",
        "rang" => "rang",
        "pa" => "pa",
        _ => {
            if water_cnt * 3 > (w * d) as usize || drop >= 16 || slope_pct >= 50.0 {
                "stilts"
            } else if drop >= 6 || slope_pct >= 24.0 {
                "drop_floor"
            } else if drop >= 3 || slope_pct >= 10.0 {
                "terrace"
            } else {
                "plinth"
            }
        }
    };

    // Estimate original terrain volume under footprint (above min_gy - 4 datum) for §8 A cut/fill hard gate!
    let base_ref_y = (min_gy - 4).max(world.min_y_limit);
    let orig_terrain_vol: usize = gmap
        .iter()
        .map(|&gy| (gy - base_ref_y).max(1) as usize)
        .sum::<usize>()
        .max(1);
    let mut gate_switched_from: Option<&'static str> = None;

    // L0.5 Hard Gate pre-check: if a heavy earthwork technique would exceed max_cut_fill_pct on steep terrain,
    // automatically switch to low-impact elevated stilts ("借天不借地，天平地不平")!
    if enforce_hard_gate && matches!(tech, "plinth" | "terrace" | "zuan") && slope_pct >= 25.0 && drop >= 8 {
        gate_switched_from = Some(tech);
        tech = "stilts";
    }

    let mut cut_blocks = 0usize;
    let mut fill_blocks = 0usize;
    let mut max_cut_height = 0i32;

    // Clear uphill protrusions strictly above floor_y inside footprint (skip for yielding/stepped techniques that hug natural rock!)
    let preserve_natural_uphill = matches!(tech, "rang" | "po" | "pa" | "fen" | "tui" | "zuan");
    if !preserve_natural_uphill {
        for dz in 0..d {
            for dx in 0..w {
                let gy = gmap[(dz * w + dx) as usize];
                if gy > floor_y {
                    max_cut_height = max_cut_height.max(gy - floor_y);
                    for y in (floor_y + 1)..=gy {
                        put(world, x0 + dx, y, z0 + dz, "air");
                        cut_blocks += 1;
                    }
                }
            }
        }
    }

    match tech {
        "stilts" => {
            // Timber/stone stilt grid with stone pad footings, horizontal ledger beams & 45° knee braces
            let gx_step = if w >= 18 { 6 } else { 5 };
            let gz_step = if d >= 18 { 6 } else { 5 };
            let mut xs = Vec::new();
            let mut x = x0 + 1;
            while x < x1 - 1 {
                xs.push(x);
                x += gx_step;
            }
            xs.push(x1 - 1);
            let mut zs = Vec::new();
            let mut z = z0 + 1;
            while z < z1 - 1 {
                zs.push(z);
                z += gz_step;
            }
            zs.push(z1 - 1);

            for &px in &xs {
                for &pz in &zs {
                    let gy = gmap[((pz - z0) * w + (px - x0)) as usize];
                    // Battered stone pad footing anchored into terrain
                    for oy in -2i32..=1i32 {
                        for ox in -1i32..=1i32 {
                            for oz in -1i32..=1i32 {
                                if oy == 1 && (ox.abs() + oz.abs() > 1) {
                                    continue;
                                }
                                if gy + oy < floor_y {
                                    put(world, px + ox, gy + oy, pz + oz, &pal.dark_stone);
                                    fill_blocks += 1;
                                }
                            }
                        }
                    }
                    // Vertical stilt column
                    for y in (gy + 1)..floor_y {
                        put(world, px, y, pz, &pal.wood);
                        fill_blocks += 1;
                    }
                    // 4-way diagonal knee braces directly below floor joists
                    for (bx, bz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                        if px + bx >= x0 && px + bx <= x1 && pz + bz >= z0 && pz + bz <= z1 {
                            if floor_y - 2 > gy {
                                put(world, px + bx, floor_y - 2, pz + bz, &pal.fence);
                                fill_blocks += 1;
                            }
                            if floor_y - 1 > gy {
                                put(world, px + bx, floor_y - 1, pz + bz, &pal.trim);
                                fill_blocks += 1;
                            }
                            if px + bx * 2 >= x0 && px + bx * 2 <= x1 && pz + bz * 2 >= z0 && pz + bz * 2 <= z1 && floor_y - 1 > gy {
                                put(world, px + bx * 2, floor_y - 1, pz + bz * 2, &pal.fence);
                                fill_blocks += 1;
                            }
                        }
                    }
                }
            }
            // Horizontal tie-beams every 6 blocks vertically between perimeter stilts
            let tie_y = floor_y - 6;
            if tie_y > min_gy + 2 {
                for x in x0 + 1..=x1 - 1 {
                    for &pz in &[z0 + 1, z1 - 1] {
                        let gy = gmap[((pz - z0) * w + (x - x0)) as usize];
                        if tie_y > gy {
                            put(world, x, tie_y, pz, &pal.trim);
                            fill_blocks += 1;
                        }
                    }
                }
                for z in z0 + 1..=z1 - 1 {
                    for &px in &[x0 + 1, x1 - 1] {
                        let gy = gmap[((z - z0) * w + (px - x0)) as usize];
                        if tie_y > gy {
                            put(world, px, tie_y, z, &pal.trim);
                            fill_blocks += 1;
                        }
                    }
                }
            }
            // Floor joist deck + perimeter cornice trim
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let edge = x == x0 || x == x1 || z == z0 || z == z1;
                    put(world, x, floor_y - 1, z, if edge { &pal.trim } else { &pal.soffit });
                    put(world, x, floor_y, z, if edge { &pal.base_stone } else { &pal.floor });
                    fill_blocks += 2;
                }
            }
        }
        "drop_floor" => {
            // Hollow walkable vaulted stone undercroft with open arches on exposed downhill sides!
            let cellar_floor = (min_gy + 1).min(floor_y - 5).max(world.min_y_limit + 2);
            let arch_span = if w.min(d) >= 16 { 6 } else { 5 };
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let gy = gmap[((z - z0) * w + (x - x0)) as usize];
                    let edge_x = x == x0 || x == x1;
                    let edge_z = z == z0 || z == z1;
                    let on_perim = edge_x || edge_z;
                    let is_corner = (x - x0 <= 1 || x1 - x <= 1) && (z - z0 <= 1 || z1 - z <= 1);

                    // Footing below cellar floor down to real ground
                    for y in (gy - 1).min(cellar_floor - 1)..=cellar_floor {
                        if on_perim || y == cellar_floor {
                            put(world, x, y, z, if on_perim { &pal.dark_stone } else { &pal.base_stone });
                            fill_blocks += 1;
                        }
                    }
                    // Vaulted open perimeter wall with arched openings
                    if on_perim {
                        let local_u = if edge_z { x - x0 } else { z - z0 };
                        let bay_pos = local_u % arch_span;
                        let is_pier = is_corner || bay_pos == 0 || bay_pos == arch_span - 1;
                        for y in (cellar_floor + 1)..floor_y {
                            let h_rel = y - cellar_floor;
                            let h_top = floor_y - y;
                            if y <= gy {
                                // Buried against uphill earth -> solid retaining backing
                                put(world, x, y, z, &pal.dark_stone);
                                fill_blocks += 1;
                            } else if is_pier || h_top <= 1 {
                                put(world, x, y, z, if is_corner { &pal.dark_stone } else { &pal.base_stone });
                                fill_blocks += 1;
                            } else if h_top == 2 && (bay_pos == 1 || bay_pos == arch_span - 2) {
                                // Arch springer shoulder
                                let f = if edge_z {
                                    if bay_pos == 1 { "west" } else { "east" }
                                } else if bay_pos == 1 {
                                    "north"
                                } else {
                                    "south"
                                };
                                put(world, x, y, z, &stair_for(&pal.base_stone, f, "top"));
                                fill_blocks += 1;
                            } else if h_rel >= 1 {
                                put(world, x, y, z, "air");
                            }
                        }
                        // Projecting exterior buttress at each pier
                        if is_pier && !is_corner {
                            let (bx, bz) = if z == z0 {
                                (x, z - 1)
                            } else if z == z1 {
                                (x, z + 1)
                            } else if x == x0 {
                                (x - 1, z)
                            } else {
                                (x + 1, z)
                            };
                            let bgy = terrain_ground_y(world, bx, bz, None).map(|t| t.0).unwrap_or(cellar_floor);
                            for y in bgy.min(cellar_floor)..=(floor_y - 1) {
                                put(world, bx, y, bz, &pal.dark_stone);
                                fill_blocks += 1;
                            }
                            put(world, bx, floor_y, bz, &slab_for(&pal.trim, "bottom"));
                        }
                    } else {
                        // Interior vaulted gallery air + recessed warm lanterns
                        for y in (cellar_floor + 1)..(floor_y - 1) {
                            if y > gy {
                                put(world, x, y, z, "air");
                            }
                        }
                        if (x - x0) % arch_span == arch_span / 2
                            && (z - z0) % arch_span == arch_span / 2
                            && floor_y - 2 > gy + 1
                        {
                            put(world, x, floor_y - 2, z, "lantern[hanging=true]");
                        }
                    }
                    // Vault ceiling & main upper floor deck
                    put(world, x, floor_y - 1, z, if on_perim { &pal.trim } else { &pal.soffit });
                    put(world, x, floor_y, z, if on_perim { &pal.base_stone } else { &pal.floor });
                    fill_blocks += 2;
                }
            }
        }
        "cantilever" => {
            // Rock-anchored rear shear wall + 45° diagonal masonry V-struts supporting projecting deck
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let gy = gmap[((z - z0) * w + (x - x0)) as usize];
                    let drop_here = floor_y - gy;
                    let on_perim = x == x0 || x == x1 || z == z0 || z == z1;
                    if drop_here <= 5 {
                        // Grounded rock-anchored core
                        for y in gy..=floor_y {
                            put(world, x, y, z, if on_perim { &pal.dark_stone } else { &pal.base_stone });
                            fill_blocks += 1;
                        }
                    } else {
                        // Projecting cantilever beam ribs every 5 blocks with stepped 45° corbel underside
                        let is_rib = (x - x0) % 5 == 0 || (z - z0) % 5 == 0;
                        if is_rib {
                            let corbel_d = ((drop_here - 2).clamp(1, 5)).min(floor_y - gy - 1);
                            for k in 1..=corbel_d {
                                put(world, x, floor_y - k, z, &pal.dark_stone);
                                fill_blocks += 1;
                            }
                        }
                        put(world, x, floor_y - 1, z, &pal.trim);
                        put(world, x, floor_y, z, if on_perim { &pal.base_stone } else { &pal.floor });
                        fill_blocks += 2;
                    }
                }
            }
        }
        "terrace" => {
            // Multi-tier stepped battered retaining terrace with projecting buttresses & molding
            let tiers = ((drop / 4).clamp(1, 4)) as i32;
            for t in (0..tiers).rev() {
                let expand = t; // lower tiers step outward by +1 block per tier!
                let ty_top = floor_y - t * 4;
                let ty_bot = (ty_top - 4).max(min_gy - 1);
                for z in (z0 - expand)..=(z1 + expand) {
                    for x in (x0 - expand)..=(x1 + expand) {
                        let on_edge = x == x0 - expand || x == x1 + expand || z == z0 - expand || z == z1 + expand;
                        let is_corner = (x - (x0 - expand)).abs() <= 1 && (z - (z0 - expand)).abs() <= 1
                            || (x - (x1 + expand)).abs() <= 1 && (z - (z0 - expand)).abs() <= 1
                            || (x - (x0 - expand)).abs() <= 1 && (z - (z1 + expand)).abs() <= 1
                            || (x - (x1 + expand)).abs() <= 1 && (z - (z1 + expand)).abs() <= 1;
                        let gy = terrain_ground_y(world, x, z, Some(ty_top)).map(|g| g.0).unwrap_or(min_gy);
                        if !on_edge && t > 0 {
                            continue;
                        }
                        let y_start = gy.min(ty_bot);
                        for y in y_start..=ty_top {
                            if t == 0 && !on_edge && y < ty_top {
                                continue;
                            }
                            let mat = if y == ty_top && on_edge && t > 0 {
                                &pal.trim
                            } else if is_corner {
                                &pal.dark_stone
                            } else if y == floor_y && !on_edge {
                                &pal.floor
                            } else {
                                &pal.base_stone
                            };
                            put(world, x, y, z, mat);
                            fill_blocks += 1;
                        }
                        // Rhythm buttress piers on outer retaining tiers
                        if on_edge && ((x - x0).abs() % 6 == 0 || (z - z0).abs() % 6 == 0) && ty_top > gy + 2 {
                            put(world, x, ty_top, z, &pal.trim);
                        }
                    }
                }
            }
            // Ensure solid top paved floor deck at floor_y
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let on_edge = x == x0 || x == x1 || z == z0 || z == z1;
                    put(world, x, floor_y, z, if on_edge { &pal.trim } else { &pal.floor });
                }
            }
        }
        "diao" => {
            // 吊 (Diaojiaolou): uphill solid timber-stone anchor + downhill overhanging stilt veranda with angled timber struts!
            let mid_y = (min_gy + max_gy) / 2;
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let gy = gmap[((z - z0) * w + (x - x0)) as usize];
                    let on_edge = x == x0 || x == x1 || z == z0 || z == z1;
                    if gy >= mid_y {
                        for y in gy..=floor_y {
                            if on_edge || y == floor_y {
                                put(world, x, y, z, if y == floor_y { &pal.floor } else { &pal.base_stone });
                                fill_blocks += 1;
                            }
                        }
                    } else {
                        let is_stilt = ((x - x0) % 4 == 0 || x == x1) && ((z - z0) % 4 == 0 || z == z1);
                        if is_stilt {
                            put(world, x, gy, z, &pal.dark_stone);
                            for y in (gy + 1)..floor_y {
                                put(world, x, y, z, &pal.wood);
                                fill_blocks += 1;
                            }
                            if floor_y - 2 > gy && x + 1 <= x1 {
                                put(world, x + 1, floor_y - 2, z, &pal.fence);
                                fill_blocks += 1;
                            }
                        }
                        put(world, x, floor_y - 1, z, &pal.soffit);
                        put(world, x, floor_y, z, if on_edge { &pal.trim } else { &pal.floor });
                        if on_edge {
                            put(world, x, floor_y + 1, z, &pal.fence);
                        }
                        fill_blocks += 2;
                    }
                }
            }
        }
        "po" => {
            // 坡 (Slope-hugging): floor steps smoothly along local ground contour (0 excavation!)
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let gy = gmap[((z - z0) * w + (x - x0)) as usize];
                    let on_edge = x == x0 || x == x1 || z == z0 || z == z1;
                    let deck_y = gy + 1;
                    put(world, x, gy, z, &pal.base_stone);
                    put(world, x, deck_y, z, if on_edge { &pal.trim } else { &pal.floor });
                    fill_blocks += 2;
                }
            }
        }
        "tuo" => {
            // 拖 (Trailing downhill service plinth): main platform + narrower stepped downhill service apron
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let gy = gmap[((z - z0) * w + (x - x0)) as usize];
                    let is_tail = (z - z0) > (d * 2) / 3;
                    let target_y = if is_tail { (floor_y - 2).max(gy + 1) } else { floor_y };
                    let on_edge = x == x0 || x == x1 || z == z0 || z == z1;
                    if is_tail && (x < x0 + w / 6 || x > x1 - w / 6) {
                        continue;
                    }
                    for y in gy..=target_y {
                        if on_edge || y == target_y {
                            put(world, x, y, z, if y == target_y { &pal.floor } else { &pal.base_stone });
                            fill_blocks += 1;
                        }
                    }
                }
            }
        }
        "suo" => {
            // 梭 (Streamlined ridge-hugging shuttle footprint tapering at both ends)
            let cx = (x0 + x1) as f32 * 0.5;
            let cz = (z0 + z1) as f32 * 0.5;
            let rx = (w as f32 * 0.5).max(2.0);
            let rz = (d as f32 * 0.5).max(2.0);
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let nx = (x as f32 - cx).abs() / rx;
                    let nz = (z as f32 - cz).abs() / rz;
                    if nx + nz * 0.85 > 1.15 {
                        continue;
                    }
                    let gy = gmap[((z - z0) * w + (x - x0)) as usize];
                    let rim = nx + nz * 0.85 > 0.92;
                    for y in gy..=floor_y {
                        if rim || y == floor_y {
                            put(world, x, y, z, if y == floor_y && !rim { &pal.floor } else { &pal.base_stone });
                            fill_blocks += 1;
                        }
                    }
                }
            }
        }
        "kao" => {
            // 靠 (Cliff-backed lean-to): rear solid retaining wall anchored into slope + open front stone arcade
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let gy = gmap[((z - z0) * w + (x - x0)) as usize];
                    let is_back = z <= z0 + 1;
                    let is_front = z >= z1 - 1;
                    if is_back {
                        for y in gy..=(floor_y + 3) {
                            put(world, x, y, z, &pal.dark_stone);
                            fill_blocks += 1;
                        }
                    } else if is_front && ((x - x0) % 4 == 0 || x == x1) {
                        for y in gy..=floor_y {
                            put(world, x, y, z, &pal.pillar);
                            fill_blocks += 1;
                        }
                    }
                    put(world, x, floor_y, z, if is_front { &pal.trim } else { &pal.floor });
                    fill_blocks += 1;
                }
            }
        }
        "kua" => {
            // 跨 (Spanning bridge/arch across gully or stream): solid stone abutments at opposite banks + parabolic vaulted arch!
            let span_x = w >= d;
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let gy = gmap[((z - z0) * w + (x - x0)) as usize];
                    let (u, total_u) = if span_x { (x - x0, w) } else { (z - z0, d) };
                    let t = ((u as f32 / (total_u.max(1) as f32)) * 2.0 - 1.0).abs(); // 0 center, 1 abutments
                    let edge = if span_x { z == z0 || z == z1 } else { x == x0 || x == x1 };
                    if t >= 0.72 {
                        // Grounded masonry bank abutments
                        for y in gy..=floor_y {
                            put(world, x, y, z, if edge { &pal.dark_stone } else { &pal.base_stone });
                            fill_blocks += 1;
                        }
                    } else {
                        // Parabolic arch underside clear above stream/gully!
                        let arch_thick = (1.0 + t * t * 4.5).round() as i32;
                        for dy in 1..=arch_thick {
                            if floor_y - dy > gy {
                                put(world, x, floor_y - dy, z, if edge { &pal.dark_stone } else { &pal.base_stone });
                                fill_blocks += 1;
                            }
                        }
                    }
                    put(world, x, floor_y, z, if edge { &pal.trim } else { &pal.floor });
                    if edge {
                        put(world, x, floor_y + 1, z, &wall_for(&pal.trim));
                    }
                    fill_blocks += 1;
                }
            }
        }
        "fen" => {
            // 分 (Split twin terraces): preserves a central natural rock/water corridor untouched between two pavilions!
            let mid_x = (x0 + x1) / 2;
            let gap_half = (w / 8).clamp(1, 3);
            for z in z0..=z1 {
                for x in x0..=x1 {
                    if (x - mid_x).abs() <= gap_half {
                        continue; // Leave central natural drainage/boulder corridor intact!
                    }
                    let gy = gmap[((z - z0) * w + (x - x0)) as usize];
                    let side_y = if x < mid_x { floor_y } else { (floor_y - 2).max(gy + 1) };
                    let edge = x == x0 || x == x1 || z == z0 || z == z1 || (x - mid_x).abs() == gap_half + 1;
                    for y in gy..=side_y {
                        if edge || y == side_y {
                            put(world, x, y, z, if y == side_y { &pal.floor } else { &pal.base_stone });
                            fill_blocks += 1;
                        }
                    }
                }
            }
        }
        "lian" => {
            // 联 (Linked multi-level platforms joined by a stepped stone bridge gallery)
            let mid_x = (x0 + x1) / 2;
            let mid_z = (z0 + z1) / 2;
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let gy = gmap[((z - z0) * w + (x - x0)) as usize];
                    let in_link = (x - mid_x).abs() <= 2 && (z - mid_z).abs() <= 2;
                    let is_west = x < mid_x - 2;
                    let is_east = x > mid_x + 2;
                    if !in_link && !is_west && !is_east {
                        continue;
                    }
                    let ty = if is_west {
                        floor_y
                    } else if is_east {
                        (floor_y - 2).max(min_gy + 1)
                    } else {
                        floor_y - 1
                    };
                    let edge = x == x0 || x == x1 || z == z0 || z == z1 || in_link;
                    for y in gy..=ty {
                        if edge || y == ty {
                            put(world, x, y, z, if y == ty { &pal.floor } else { &pal.base_stone });
                            fill_blocks += 1;
                        }
                    }
                }
            }
        }
        "zhuan" => {
            // 转 (L-shaped contour-turning foundation wrapping around a slope corner)
            let cut_x = x0 + (w * 55) / 100;
            let cut_z = z0 + (d * 55) / 100;
            for z in z0..=z1 {
                for x in x0..=x1 {
                    if x > cut_x && z > cut_z {
                        continue; // Open corner terrace / contour wrap
                    }
                    let gy = gmap[((z - z0) * w + (x - x0)) as usize];
                    let edge = x == x0 || x == x1 || z == z0 || z == z1 || x == cut_x || z == cut_z;
                    for y in gy..=floor_y {
                        if edge || y == floor_y {
                            put(world, x, y, z, if y == floor_y { &pal.floor } else { &pal.base_stone });
                            fill_blocks += 1;
                        }
                    }
                }
            }
        }
        "zuan" => {
            // 钻 (Earth-sheltered semi-subterranean cave/vault embedded into hillside with arched retaining facade)
            let vault_h = 5;
            let cave_y = (min_gy + 1).min(floor_y - 2);
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let edge = x == x0 || x == x1 || z == z0 || z == z1;
                    put(world, x, cave_y, z, &pal.floor);
                    fill_blocks += 1;
                    for y in (cave_y + 1)..=(cave_y + vault_h) {
                        let is_arch_open = z == z1 && (x - (x0 + x1) / 2).abs() <= 2 && y <= cave_y + 3;
                        if is_arch_open {
                            put(world, x, y, z, "air");
                        } else if edge || y == cave_y + vault_h {
                            put(world, x, y, z, &pal.base_stone);
                            fill_blocks += 1;
                        } else {
                            put(world, x, y, z, "air");
                            cut_blocks += 1;
                        }
                    }
                }
            }
        }
        "tui" => {
            // 退 (Receding setback terraces stepping gracefully along the hillside with planted roof ledges)
            let tiers = 3i32;
            for t in 0..tiers {
                let tz0 = z0 + (t * d) / tiers;
                let tz1 = if t == tiers - 1 { z1 } else { z0 + ((t + 1) * d) / tiers - 1 };
                let mut tier_max_g = i32::MIN;
                for z in tz0..=tz1 {
                    for x in x0..=x1 {
                        tier_max_g = tier_max_g.max(gmap[((z - z0) * w + (x - x0)) as usize]);
                    }
                }
                let ty = (floor_y - t * 2).max(tier_max_g + 1);
                for z in tz0..=tz1 {
                    for x in x0..=x1 {
                        let gy = gmap[((z - z0) * w + (x - x0)) as usize];
                        let edge = x == x0 || x == x1 || z == tz0 || z == tz1;
                        for y in gy.min(ty)..=ty {
                            if edge || y == ty {
                                put(world, x, y, z, if y == ty && !edge { &pal.floor } else { &pal.base_stone });
                                fill_blocks += 1;
                            }
                        }
                        if z == tz1 && (x - x0) % 3 == 1 {
                            put(world, x, ty + 1, z, "azalea_leaves[persistent=true]");
                        }
                    }
                }
            }
        }
        "rang" => {
            // 让 (Yielding cutaway deck): preserves any natural rock/tree/boulder protruding above `floor_y - 1` untouched!
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let gy = gmap[((z - z0) * w + (x - x0)) as usize];
                    if gy >= floor_y {
                        // Yield to existing landform! Frame politely with low stone border
                        put(world, x, gy, z, &pal.base_stone);
                        continue;
                    }
                    let edge = x == x0 || x == x1 || z == z0 || z == z1;
                    if edge && ((x - x0) % 4 == 0 || (z - z0) % 4 == 0) {
                        for y in gy..floor_y {
                            put(world, x, y, z, &pal.wood);
                            fill_blocks += 1;
                        }
                    }
                    put(world, x, floor_y, z, if edge { &pal.trim } else { &pal.floor });
                    fill_blocks += 1;
                }
            }
        }
        "pa" => {
            // 爬 (Hillside climbing cascade): stepped modular platforms climbing directly up the slope!
            let steps = ((drop / 3).clamp(2, 5)) as i32;
            for s in 0..steps {
                let sz0 = z0 + (s * d) / steps;
                let sz1 = if s == steps - 1 { z1 } else { z0 + ((s + 1) * d) / steps - 1 };
                let avg_g: i32 = {
                    let mut sum = 0i32;
                    let mut cnt = 0i32;
                    for z in sz0..=sz1 {
                        for x in x0..=x1 {
                            sum += gmap[((z - z0) * w + (x - x0)) as usize];
                            cnt += 1;
                        }
                    }
                    sum / cnt.max(1)
                };
                let sy = avg_g + 2;
                for z in sz0..=sz1 {
                    for x in x0..=x1 {
                        let gy = gmap[((z - z0) * w + (x - x0)) as usize];
                        let edge = x == x0 || x == x1 || z == sz0 || z == sz1;
                        for y in gy..=sy {
                            if edge || y == sy {
                                put(world, x, y, z, if y == sy { &pal.floor } else { &pal.base_stone });
                                fill_blocks += 1;
                            }
                        }
                    }
                }
            }
        }
        _ => {
            // "plinth" (tai): battered masonry podium with stepped water-table & corner quoins
            for z in (z0 - 1)..=(z1 + 1) {
                for x in (x0 - 1)..=(x1 + 1) {
                    let outer_ring = x < x0 || x > x1 || z < z0 || z > z1;
                    let on_edge = x == x0 || x == x1 || z == z0 || z == z1;
                    let gy = terrain_ground_y(world, x, z, Some(floor_y)).map(|g| g.0).unwrap_or(min_gy);
                    if outer_ring {
                        // Battered skirt along bottom 1..2 layers
                        let skirt_top = (floor_y - 1).min(gy + 2);
                        for y in gy..=skirt_top {
                            put(world, x, y, z, &pal.dark_stone);
                            fill_blocks += 1;
                        }
                        if skirt_top == floor_y - 1 {
                            put(world, x, floor_y - 1, z, &slab_for(&pal.trim, "bottom"));
                        }
                    } else {
                        for y in gy..=floor_y {
                            if !on_edge && y < floor_y {
                                continue;
                            }
                            let is_corner = (x == x0 || x == x1) && (z == z0 || z == z1);
                            let mat = if is_corner {
                                &pal.dark_stone
                            } else if y == floor_y && !on_edge {
                                &pal.floor
                            } else if y == floor_y {
                                &pal.trim
                            } else {
                                &pal.base_stone
                            };
                            put(world, x, y, z, mat);
                            fill_blocks += 1;
                        }
                    }
                }
            }
        }
    }

    let cut_fill_ratio_pct = (((cut_blocks + fill_blocks) as f64 / orig_terrain_vol as f64) * 1000.0).round() / 10.0;
    let excessive_alteration = cut_fill_ratio_pct > max_cut_fill_pct as f64;
    let drainage = check_drainage_bfs(world, x0, z0, x1, z1, floor_y, 20);
    let auto_drain = j_bool(args, "auto_drain", false);
    let mut drain_carved_blocks = 0usize;
    if auto_drain && !drainage["passed"].as_bool().unwrap_or(true) {
        drain_carved_blocks = carve_perimeter_drain(world, x0, z0, x1, z1, floor_y, "S");
    }

    json!({
        "kind": "site_grounding",
        "technique": tech,
        "gate_switched_from": gate_switched_from,
        "slope_zone": slope_zone,
        "slope_pct": (slope_pct * 10.0).round() / 10.0,
        "footprint_xz": [x0, z0, x1, z1],
        "terrain_y_range": [min_gy, max_gy],
        "floor_y": floor_y,
        "max_drop_blocks": drop,
        "earthwork": {
            "cut_blocks": cut_blocks,
            "fill_blocks": fill_blocks,
            "max_cut_height": max_cut_height,
            "cut_fill_ratio_pct": cut_fill_ratio_pct,
            "max_allowed_ratio_pct": max_cut_fill_pct,
            "excessive_terrain_alteration": excessive_alteration,
            "zero_flat_cement_pedestal": true
        },
        "drainage": drainage,
        "drain_carved_blocks": drain_carved_blocks
    })
}

// ============================================================================
// Pillar 2A: Meso CGA Facade Compiler (Base-Shaft-Crown + 4..8 Block Relief)
// ============================================================================

/// Compute rhythmic bay widths summing exactly to `total_w` (eliminates monotonous uniform loops!)
fn partition_bays(total_w: i32, target_bay: i32, rhythm: &str) -> Vec<(i32, i32, &'static str)> {
    let min_bay = 5;
    let bay_w = target_bay.clamp(min_bay, 15);
    let count = ((total_w as f32 / bay_w as f32).round() as i32).max(1);
    let n = if matches!(rhythm, "aba" | "abcba" | "focal_center") && count >= 3 && count % 2 == 0 {
        count + 1
    } else {
        count
    };
    let n = n.min((total_w / min_bay).max(1));
    if n <= 1 {
        return vec![(0, total_w, "focal")];
    }

    // Assign relative weights & bay roles
    let mid = n / 2;
    let mut roles: Vec<&'static str> = Vec::with_capacity(n as usize);
    let mut weights: Vec<f32> = Vec::with_capacity(n as usize);
    for i in 0..n {
        let dist_mid = (i - mid).abs();
        let (role, wt) = match rhythm {
            "aba" => {
                if dist_mid == 0 {
                    ("focal", 1.38)
                } else if i == 0 || i == n - 1 {
                    ("end", 1.05)
                } else {
                    ("standard", 0.92)
                }
            }
            "alternating" => {
                if i % 2 == 0 {
                    ("accent", 1.18)
                } else {
                    ("standard", 0.86)
                }
            }
            "progressive" => {
                let t = 1.0 - (dist_mid as f32 / (mid.max(1) as f32));
                if dist_mid == 0 {
                    ("focal", 1.42)
                } else {
                    ("standard", 0.85 + t * 0.35)
                }
            }
            "focal_center" => {
                if dist_mid == 0 {
                    ("focal", 1.55)
                } else {
                    ("standard", 0.90)
                }
            }
            // "abcba" default
            _ => {
                if dist_mid == 0 {
                    ("focal", 1.45)
                } else if dist_mid == 1 {
                    ("accent", 1.12)
                } else if i == 0 || i == n - 1 {
                    ("end", 1.08)
                } else {
                    ("standard", 0.88)
                }
            }
        };
        roles.push(role);
        weights.push(wt);
    }

    let w_sum: f32 = weights.iter().sum();
    let mut widths: Vec<i32> = weights
        .iter()
        .map(|wt| ((total_w as f32 * (*wt / w_sum)).round() as i32).max(min_bay))
        .collect();

    // Adjust to exact sum == total_w
    let mut diff: i32 = total_w - widths.iter().sum::<i32>();
    let mut cursor = mid as usize;
    let mut guard = 0;
    while diff != 0 && guard < 200 {
        guard += 1;
        if diff > 0 {
            widths[cursor] += 1;
            diff -= 1;
        } else if widths[cursor] > min_bay {
            widths[cursor] -= 1;
            diff += 1;
        }
        cursor = (cursor + 1) % widths.len();
    }

    let mut out = Vec::with_capacity(widths.len());
    let mut off = 0;
    for (i, bw) in widths.into_iter().enumerate() {
        out.push((off, bw, roles[i]));
        off += bw;
    }
    out
}

/// Evaluate whether a point `(u_rel, v_rel)` inside a bay window opening `[0..span_u, 0..span_v]`
/// is inside the architectural arch void for the chosen arch vocabulary.
fn inside_arch_opening(u_rel: f32, v_rel: f32, span_u: f32, span_v: f32, arch_style: &str) -> bool {
    if span_u < 1.0 || span_v < 1.0 {
        return false;
    }
    let half = span_u * 0.5;
    let du = (u_rel - half).abs();
    if du > half {
        return false;
    }
    match arch_style {
        "pointed_gothic" | "gothic" => {
            let arch_h = (span_u * 0.72).min(span_v * 0.45);
            let spring = span_v - arch_h;
            if v_rel <= spring {
                true
            } else {
                let t = ((v_rel - spring) / arch_h.max(0.5)).clamp(0.0, 1.0);
                // Pointed lancet ogive curve
                let max_du = half * (1.0 - t * t).powf(0.75);
                du <= max_du
            }
        }
        "horseshoe" | "islamic" | "desert" => {
            let r = half * 1.12;
            let cy = span_v - r;
            if v_rel < cy - r * 0.28 {
                du <= half * 0.82
            } else {
                let dy = v_rel - cy;
                (du * du + dy * dy).sqrt() <= r
            }
        }
        "curved_modern" | "modern" => {
            let corner_r = (span_u * 0.18).min(2.0);
            if v_rel <= span_v - corner_r {
                true
            } else {
                let dx = (du - (half - corner_r)).max(0.0);
                let dy = (v_rel - (span_v - corner_r)).max(0.0);
                dx * dx + dy * dy <= corner_r * corner_r + 0.1
            }
        }
        "flat_lintel" | "chinese_dougong" | "japanese" => v_rel <= span_v,
        // "semicircular" default
        _ => {
            let r = half;
            let spring = (span_v - r).max(span_v * 0.5);
            if v_rel <= spring {
                true
            } else {
                let dy = v_rel - spring;
                let ry = (span_v - spring).max(0.5);
                (du / r.max(0.5)).powi(2) + (dy / ry).powi(2) <= 1.02
            }
        }
    }
}

/// Core Meso CGA Facade generator along an axis-aligned span!
/// `facing`: `"south"` (+Z outward), `"north"` (-Z outward), `"east"` (+X outward), `"west"` (-X outward).
/// `d = 0` is outermost relief plane; `d = relief_depth` is deepest inner backing plane.
pub fn build_cga_facade(world: &mut World, args: &Value) -> Value {
    let facing = j_str(args, "facing", "south").to_lowercase();
    let style = j_str(args, "style", "gothic");
    let mut pal = ArchPalette::for_style(style);
    pal.apply_overrides(args);

    let y0 = j_i32(args, "y0", j_i32(args, "y", 64));
    let height = j_i32(args, "height", j_i32(args, "h", 26)).clamp(10, 140);

    // Determine origin (ox, oz), tangent (tx, tz), inward normal (ix, iz), and wall width
    let (ox, oz, tx, tz, ix, iz, width) = if args.get("x0").is_some() && args.get("x1").is_some() && matches!(facing.as_str(), "north" | "south") {
        let a0 = j_i32(args, "x0", 0);
        let a1 = j_i32(args, "x1", 32);
        let z = j_i32(args, "z0", j_i32(args, "z", 0));
        let (xa, xb) = (a0.min(a1), a0.max(a1));
        let in_z = if facing == "south" { -1 } else { 1 };
        (xa, z, 1, 0, 0, in_z, (xb - xa + 1).max(7))
    } else if args.get("z0").is_some() && args.get("z1").is_some() && matches!(facing.as_str(), "east" | "west") {
        let b0 = j_i32(args, "z0", 0);
        let b1 = j_i32(args, "z1", 32);
        let x = j_i32(args, "x0", j_i32(args, "x", 0));
        let (za, zb) = (b0.min(b1), b0.max(b1));
        let in_x = if facing == "east" { -1 } else { 1 };
        (x, za, 0, 1, in_x, 0, (zb - za + 1).max(7))
    } else {
        let cx = j_i32(args, "cx", 0);
        let cz = j_i32(args, "cz", 0);
        let w = j_i32(args, "width", j_i32(args, "w", 35)).max(7);
        match facing.as_str() {
            "north" => (cx - w / 2, cz, 1, 0, 0, 1, w),
            "east" => (cx, cz - w / 2, 0, 1, -1, 0, w),
            "west" => (cx, cz - w / 2, 0, 1, 1, 0, w),
            _ => (cx - w / 2, cz, 1, 0, 0, -1, w),
        }
    };

    // Proportional Meso relief: scales automatically with facade width so wide buildings NEVER look flat!
    let auto_relief = if width >= 48 {
        6
    } else if width >= 30 {
        5
    } else if width >= 18 {
        4
    } else {
        3
    };
    let relief = j_i32(args, "relief_depth", auto_relief).clamp(2, 8);
    let default_bay = if width >= 44 { 11 } else if width >= 24 { 9 } else { 7 };
    let bay_w = j_i32(args, "bay_width", default_bay).clamp(5, 17);
    let rhythm = j_str(args, "bay_rhythm", "abcba").to_lowercase();
    let arch_style = j_str(
        args,
        "arch_style",
        match style {
            "gothic" | "fantasy" => "pointed_gothic",
            "desert" | "desert_byzantine" | "islamic" => "horseshoe",
            "chinese" | "tang_song" => "chinese_dougong",
            "modern" | "modern_brutalist" | "cyberpunk" => "curved_modern",
            _ => "semicircular",
        },
    )
    .to_lowercase();
    let glazing_density = j_f32(args, "glazing_density", 0.42).clamp(0.0, 0.85);
    let has_ground_portal = j_bool(args, "ground_portal", true);

    // Base-Shaft-Crown Tripartite split
    let base_h = j_i32(args, "base_h", ((height as f32 * 0.24).round() as i32).clamp(5, 14)).min(height - 6);
    let crown_h = j_i32(args, "crown_h", ((height as f32 * 0.16).round() as i32).clamp(4, 10)).min(height - base_h - 3);
    let shaft_h = (height - base_h - crown_h).max(4);
    let floors = j_i32(args, "floors", (shaft_h / 7).max(1)).clamp(1, 10);
    let floor_step = (shaft_h as f32 / floors as f32).max(4.0);

    let bays = partition_bays(width, bay_w, &rhythm);
    let out_face = facing.as_str();
    let in_face = match out_face {
        "north" => "south",
        "south" => "north",
        "east" => "west",
        _ => "east",
    };

    let set_local = |world: &mut World, u: i32, vy: i32, depth: i32, spec: &str| {
        let wx = ox + u * tx + depth * ix;
        let wz = oz + u * tz + depth * iz;
        put(world, wx, y0 + vy, wz, spec);
    };

    // 1. Continuous deep backing shell & horizontal Base/Shaft/Crown moldings
    let inner_wall_d = (relief - 1).max(2);
    let mid_wall_d = (relief / 2).max(1);
    for u in 0..width {
        for vy in 0..height {
            let is_base = vy < base_h;
            let is_crown = vy >= base_h + shaft_h;
            // Solid inner plane (will be carved by windows & portals below)
            let base_mat = if is_base {
                &pal.base_stone
            } else if is_crown {
                &pal.cornice
            } else if vy % 5 == 0 {
                &pal.wall_accent
            } else {
                &pal.wall
            };
            set_local(world, u, vy, inner_wall_d, base_mat);

            // Base battered plinth layers extending forward to d=0..mid
            if is_base {
                let d_start = if vy == 0 {
                    0
                } else if vy == 1 {
                    1.min(mid_wall_d)
                } else {
                    mid_wall_d
                };
                for d in d_start..inner_wall_d {
                    let mat = if vy == base_h - 1 {
                        &pal.trim
                    } else if vy <= 1 {
                        &pal.dark_stone
                    } else {
                        &pal.base_stone
                    };
                    set_local(world, u, vy, d, mat);
                }
                if vy == base_h - 1 {
                    // Crisp protruding water-table cornice between Base and Shaft
                    set_local(world, u, vy, (mid_wall_d - 1).max(0), &stair_for(&pal.trim, in_face, "bottom"));
                }
            }

            // Crown deep cantilevered cornice / brackets / machicolation / dougong overhang!
            if is_crown {
                let cy = vy - (base_h + shaft_h);
                let overhang_out = if cy == crown_h - 1 {
                    -2
                } else if cy >= crown_h - 2 {
                    -1
                } else if cy >= 1 {
                    0
                } else {
                    1.min(mid_wall_d)
                };
                for d in overhang_out..=inner_wall_d {
                    if d == overhang_out && cy < crown_h - 1 {
                        // Bracket / corbel dentil rhythm
                        let is_corbel = match arch_style.as_str() {
                            "chinese_dougong" => (u % 3 == 0) || (cy >= crown_h - 2),
                            "pointed_gothic" => (u % 2 == 0) || (cy == crown_h - 2),
                            _ => (u % 3 != 1) || (cy >= crown_h - 2),
                        };
                        if is_corbel {
                            let bmat = if cy == 0 {
                                stair_for(&pal.trim, in_face, "top")
                            } else if cy == crown_h - 2 && arch_style == "chinese_dougong" {
                                pal.arch.clone()
                            } else {
                                pal.cornice.clone()
                            };
                            set_local(world, u, vy, d, &bmat);
                        }
                    } else if cy == crown_h - 1 {
                        // Top parapet / cornice cap
                        let is_merlon = arch_style == "pointed_gothic" && (u % 2 == 1) && d == overhang_out;
                        if is_merlon {
                            set_local(world, u, vy, d, &slab_for(&pal.trim, "bottom"));
                        } else {
                            set_local(world, u, vy, d, if d <= 0 { &pal.trim } else { &pal.cornice });
                        }
                    } else {
                        set_local(world, u, vy, d, if d <= 0 { &pal.trim } else { &pal.wall_accent });
                    }
                }
            }
        }

        // Intermediate floor stringcourse moldings inside Shaft
        for f in 1..floors {
            let fy = base_h + (f as f32 * floor_step).round() as i32;
            if fy < base_h + shaft_h - 1 {
                for d in (mid_wall_d - 1).max(0)..inner_wall_d {
                    set_local(world, u, fy, d, &pal.trim);
                }
                set_local(world, u, fy, (mid_wall_d - 1).max(0), &slab_for(&pal.trim, "top"));
            }
        }
    }

    // 2. Sculpt Giant-Order Pilasters/Buttresses & Deep Recessed Arched Bays
    let mut bay_reports: Vec<Value> = Vec::new();
    for (bi, &(u_start, bw, role)) in bays.iter().enumerate() {
        let u_end = u_start + bw - 1;
        let is_focal = role == "focal";
        let pier_w = if is_focal || bi == 0 || bi == bays.len() - 1 { 2 } else { 1 };

        // Projecting Giant-Order Pilasters / Buttresses at bay boundaries (full height, d=0..inner_wall_d)
        for &pier_side in &[0, 1] {
            let pu0 = if pier_side == 0 { u_start } else { (u_end - pier_w + 1).max(u_start) };
            let pu1 = if pier_side == 0 { (u_start + pier_w - 1).min(u_end) } else { u_end };
            let is_outer_corner = (bi == 0 && pier_side == 0) || (bi == bays.len() - 1 && pier_side == 1);
            let outer_d = if is_outer_corner || is_focal { 0 } else { 1.min(mid_wall_d) };
            for pu in pu0..=pu1 {
                for vy in 0..(base_h + shaft_h) {
                    let d_cur = if vy < base_h {
                        (outer_d - 1).max(0)
                    } else {
                        outer_d
                    };
                    for d in d_cur..inner_wall_d {
                        let mat = if vy < base_h {
                            &pal.dark_stone
                        } else if vy == base_h || vy == base_h + shaft_h - 1 {
                            &pal.trim
                        } else if is_outer_corner && (vy % 2 == 0) {
                            &pal.trim
                        } else {
                            &pal.pillar
                        };
                        set_local(world, pu, vy, d, mat);
                    }
                    // Decorative pilaster capital & stepped buttress shoulder
                    if vy == base_h + shaft_h - 2 && d_cur > 0 {
                        set_local(world, pu, vy, d_cur - 1, &stair_for(&pal.trim, in_face, "top"));
                    }
                }
            }
        }

        // Carve Ground-Level Base Archway / Focal Portal (Human Scale Anchor!)
        let open_u0 = u_start + pier_w;
        let open_u1 = u_end - pier_w;
        let open_w = (open_u1 - open_u0 + 1).max(1);
        if open_w >= 3 && base_h >= 5 {
            let portal_h = (base_h - 1).min(if is_focal { 7 } else { 5 });
            let portal_y0 = 1;
            for u in open_u0..=open_u1 {
                let u_rel = (u - open_u0) as f32 + 0.5;
                for vy in portal_y0..(portal_y0 + portal_h) {
                    let v_rel = (vy - portal_y0) as f32 + 0.5;
                    let inside = inside_arch_opening(u_rel, v_rel, open_w as f32, portal_h as f32, &arch_style);
                    if inside {
                        if is_focal && has_ground_portal {
                            // Deep shadowed monumental entry portal (walkable!)
                            for d in mid_wall_d..=inner_wall_d {
                                set_local(world, u, vy, d, "air");
                            }
                        } else {
                            // Recessed blind arcade / shop alcove on non-focal base bays
                            for d in mid_wall_d..inner_wall_d {
                                set_local(world, u, vy, d, "air");
                            }
                            if vy >= portal_y0 + 1 && vy <= portal_y0 + portal_h - 2 && glazing_density > 0.15 {
                                set_local(world, u, vy, inner_wall_d, &pal.glass);
                            }
                        }
                    } else if vy >= portal_y0 + portal_h / 2 {
                        // Carved stone archivolt surround at mid plane
                        set_local(world, u, vy, mid_wall_d, &pal.arch);
                    }
                }
            }
            // Human-scale entry steps + flanking warm lanterns at focal portal
            if is_focal && has_ground_portal {
                for u in open_u0..=open_u1 {
                    set_local(world, u, 0, 0, &stair_for(&pal.trim, in_face, "bottom"));
                    set_local(world, u, 0, -1, &slab_for(&pal.base_stone, "bottom"));
                }
                set_local(world, open_u0 - 1, 3.min(base_h - 1), 0, &pal.light);
                set_local(world, open_u1 + 1, 3.min(base_h - 1), 0, &pal.light);
            }
        }

        // Carve Multi-Floor Meso Compound Windows & Tracery inside Shaft!
        if open_w >= 3 && glazing_density > 0.05 {
            for f in 0..floors {
                let fy0 = base_h + (f as f32 * floor_step).round() as i32 + 1;
                let fy1 = (base_h + ((f + 1) as f32 * floor_step).round() as i32 - 2)
                    .min(base_h + shaft_h - 2);
                let win_h = fy1 - fy0 + 1;
                if win_h < 3 {
                    continue;
                }
                // Narrower window on standard bays, grand tall compound window on focal/accent bays
                let pad_u = if is_focal || role == "accent" || open_w <= 4 { 0 } else { 1 };
                let wu0 = open_u0 + pad_u;
                let wu1 = open_u1 - pad_u;
                let win_w = wu1 - wu0 + 1;
                if win_w < 2 {
                    continue;
                }

                // Sill / Balcony with human-scale railing anchor at floor ledge!
                for u in (wu0 - 1).max(u_start)..=(wu1 + 1).min(u_end) {
                    set_local(world, u, fy0 - 1, mid_wall_d, &pal.trim);
                    if is_focal && f == 0 && mid_wall_d >= 1 {
                        set_local(world, u, fy0 - 1, mid_wall_d - 1, &slab_for(&pal.trim, "top"));
                        set_local(world, u, fy0, mid_wall_d - 1, &wall_for(&pal.trim));
                    }
                }

                let mid_u = (wu0 + wu1) / 2;
                let has_mullion = win_w >= 5;
                let has_transom = win_h >= 6;
                let transom_y = fy0 + (win_h * 55) / 100;

                for u in wu0..=wu1 {
                    let u_rel = (u - wu0) as f32 + 0.5;
                    for vy in fy0..=fy1 {
                        let v_rel = (vy - fy0) as f32 + 0.5;
                        let inside = inside_arch_opening(u_rel, v_rel, win_w as f32, win_h as f32, &arch_style);
                        if inside {
                            // Deep shadow recess from mid_wall_d to inner_wall_d - 1
                            for d in mid_wall_d..inner_wall_d {
                                set_local(world, u, vy, d, "air");
                            }
                            // Central stone mullion / transom / rose oculus tracery at inner_wall_d - 1
                            let is_mullion = has_mullion && u == mid_u && vy < transom_y;
                            let is_transom = has_transom && vy == transom_y;
                            let is_rose_center = is_focal
                                && win_w >= 5
                                && win_h >= 5
                                && vy > transom_y
                                && (u - mid_u).abs() <= 1
                                && (vy - (transom_y + (fy1 - transom_y) / 2)).abs() <= 1
                                && ((u - mid_u).abs() + (vy - (transom_y + (fy1 - transom_y) / 2)).abs() == 1);

                            if is_mullion || is_transom || is_rose_center {
                                set_local(world, u, vy, (inner_wall_d - 1).max(mid_wall_d), &wall_for(&pal.trim));
                            }
                            set_local(world, u, vy, inner_wall_d, &pal.glass);
                        } else if vy >= fy0 + win_h / 2 {
                            // Carved arch spandrel framing the top of the window
                            set_local(world, u, vy, mid_wall_d, &pal.arch);
                        }
                    }
                }
            }
        }

        bay_reports.push(json!({
            "index": bi,
            "u_start": u_start,
            "width": bw,
            "role": role
        }));
    }

    json!({
        "kind": "cga_facade",
        "facing": out_face,
        "width": width,
        "height": height,
        "relief_depth": relief,
        "relief_to_width_pct": ((relief as f32 / width as f32) * 1000.0).round() / 10.0,
        "tripartite": { "base_h": base_h, "shaft_h": shaft_h, "crown_h": crown_h, "floors": floors },
        "arch_style": arch_style,
        "bay_rhythm": rhythm,
        "bays": bay_reports
    })
}

// ============================================================================
// Pillar 2B: Multi-Wing Intersecting Curved Roof Solver (Exact Valley Gutters!)
// ============================================================================

#[derive(Clone)]
struct RoofWing {
    x0: i32,
    z0: i32,
    x1: i32,
    z1: i32,
    eave_y: i32,
    ridge_axis: String, // "x" | "z" | "hip"
    pitch_deg: f32,
    profile: String, // "straight" | "concave_eave" | "convex_dome" | "ogee" | "gambrel" | "mansard"
    overhang: i32,
    corner_lift: f32,
    dormer_every: i32,
}

impl RoofWing {
    fn from_value(v: &Value, def_eave_y: i32, def_profile: &str, def_pitch: f32) -> Option<Self> {
        let (x0, z0, x1, z1) = if let (Some(a0), Some(b0), Some(a1), Some(b1)) = (
            v.get("x0").and_then(|x| x.as_i64()),
            v.get("z0").and_then(|x| x.as_i64()),
            v.get("x1").and_then(|x| x.as_i64()),
            v.get("z1").and_then(|x| x.as_i64()),
        ) {
            (a0.min(a1) as i32, b0.min(b1) as i32, a0.max(a1) as i32, b0.max(b1) as i32)
        } else {
            let cx = j_i32(v, "cx", 0);
            let cz = j_i32(v, "cz", 0);
            let w = j_i32(v, "w", j_i32(v, "width", 18)).max(4);
            let d = j_i32(v, "d", j_i32(v, "depth", 14)).max(4);
            (cx - w / 2, cz - d / 2, cx - w / 2 + w - 1, cz - d / 2 + d - 1)
        };
        let w = (x1 - x0 + 1).max(3);
        let d = (z1 - z0 + 1).max(3);
        let raw_axis = j_str(v, "ridge_axis", "auto").to_lowercase();
        let ridge_axis = if raw_axis == "auto" {
            if w >= d { "x".to_string() } else { "z".to_string() }
        } else {
            raw_axis
        };
        let profile = j_str(v, "profile", j_str(v, "roof_profile", def_profile)).to_lowercase();
        let pitch_deg = j_f32(v, "pitch_deg", j_f32(v, "roof_pitch_deg", def_pitch)).clamp(12.0, 68.0);
        let overhang = j_i32(v, "overhang", j_i32(v, "eave_depth", 2)).clamp(0, 6);
        let corner_lift = j_f32(v, "corner_lift", if profile == "concave_eave" { 2.5 } else { 0.0 }).clamp(0.0, 6.0);
        let dormer_every = j_i32(v, "dormer_every", 0).clamp(0, 32);
        Some(Self {
            x0,
            z0,
            x1,
            z1,
            eave_y: j_i32(v, "eave_y", def_eave_y),
            ridge_axis,
            pitch_deg,
            profile,
            overhang,
            corner_lift,
            dormer_every,
        })
    }

    /// Evaluate exact continuous roof surface height at (x, z), or None if outside this wing's padded envelope.
    fn eval_height(&self, x: i32, z: i32) -> Option<(f32, bool)> {
        let ov = self.overhang;
        if x < self.x0 - ov || x > self.x1 + ov || z < self.z0 - ov || z > self.z1 + ov {
            return None;
        }
        let cx = (self.x0 + self.x1) as f32 * 0.5;
        let cz = (self.z0 + self.z1) as f32 * 0.5;
        let hx = ((self.x1 - self.x0) as f32 * 0.5 + ov as f32).max(1.0);
        let hz = ((self.z1 - self.z0) as f32 * 0.5 + ov as f32).max(1.0);
        let dx = (x as f32 - cx).abs();
        let dz = (z as f32 - cz).abs();

        // Normalized slope coordinate s in [0 = ridge, 1 = eave]
        let (s, span_half, is_ridge) = match self.ridge_axis.as_str() {
            "x" => {
                let s = (dz / hz).clamp(0.0, 1.0);
                (s, hz, dz <= 0.65)
            }
            "z" => {
                let s = (dx / hx).clamp(0.0, 1.0);
                (s, hx, dx <= 0.65)
            }
            _ => {
                // "hip": pyramid/hip ridge along longer axis!
                let (long_d, long_h, short_d, short_h) = if hx >= hz {
                    (dx, hx, dz, hz)
                } else {
                    (dz, hz, dx, hx)
                };
                let ridge_half = (long_h - short_h).max(0.0);
                let dist_to_ridge = (long_d - ridge_half).max(0.0).max(short_d);
                let s = (dist_to_ridge / short_h).clamp(0.0, 1.0);
                (s, short_h, dist_to_ridge <= 0.65)
            }
        };

        let tan_p = self.pitch_deg.to_radians().tan();
        let peak_h = (span_half * tan_p).clamp(2.5, 42.0);
        let u = 1.0 - s; // 0 at eave, 1 at ridge

        let base_h = match self.profile.as_str() {
            "concave_eave" | "concave" | "pagoda" | "east_asian" => peak_h * u.powf(1.55),
            "convex_dome" | "convex" | "barrel" => peak_h * (1.0 - s * s).max(0.0).sqrt(),
            "ogee" | "onion" => {
                // Classic S-curve: steep concave near eave, convex inflection, pointed peak
                let smooth = u * u * (3.0 - 2.0 * u);
                peak_h * (0.65 * smooth + 0.35 * u.powf(1.8))
            }
            "gambrel" => {
                if s > 0.48 {
                    peak_h * 0.68 * ((1.0 - s) / 0.52)
                } else {
                    peak_h * (0.68 + 0.32 * ((0.48 - s) / 0.48))
                }
            }
            "mansard" => {
                if s > 0.25 {
                    peak_h * (0.88 + 0.12 * ((1.0 - s) / 0.75))
                } else {
                    peak_h * 0.88 * (s / 0.25).powf(0.45) // steep lower skirt!
                }
            }
            // "straight" default
            _ => peak_h * u,
        };

        // Authentic Mansard fix: s near 1.0 is eave (low), s near 0 is ridge (high)
        let prof_h = if self.profile == "mansard" {
            if s > 0.72 {
                // Steep lower skirt (s from 1.0 -> 0.72 rises 0 -> 0.84*peak)
                peak_h * 0.84 * ((1.0 - s) / 0.28).clamp(0.0, 1.0)
            } else {
                // Shallow upper crown (s from 0.72 -> 0.0 rises 0.84 -> 1.0)
                peak_h * (0.84 + 0.16 * ((0.72 - s) / 0.72).clamp(0.0, 1.0))
            }
        } else {
            base_h
        };

        // Optional East Asian upturned corner lift near both corners (dx/hx and dz/hz both near 1)
        let lift = if self.corner_lift > 0.01 {
            let cx_n = (dx / hx).clamp(0.0, 1.0);
            let cz_n = (dz / hz).clamp(0.0, 1.0);
            self.corner_lift * (cx_n * cz_n).powf(3.2)
        } else {
            0.0
        };

        Some((self.eave_y as f32 + prof_h + lift, is_ridge))
    }

    fn contains_wall_footprint(&self, x: i32, z: i32) -> bool {
        x >= self.x0 && x <= self.x1 && z >= self.z0 && z <= self.z1
    }
}

/// Exact Upper-Envelope Multi-Wing Intersecting Curved Roof Solver!
/// Eliminates interior roof slab collisions at L / T / U / Cross wing junctions automatically.
pub fn build_multi_wing_roof(world: &mut World, args: &Value) -> Value {
    let style = j_str(args, "style", "gothic");
    let mut pal = ArchPalette::for_style(style);
    pal.apply_overrides(args);

    let def_eave_y = j_i32(args, "eave_y", j_i32(args, "y", 76));
    let def_profile = j_str(
        args,
        "profile",
        match style {
            "chinese" | "tang_song" | "japanese" => "concave_eave",
            "steampunk" | "victorian" => "mansard",
            "desert" | "fantasy" => "ogee",
            "modern" => "convex_dome",
            _ => "straight",
        },
    );
    let def_pitch = j_f32(args, "pitch_deg", 38.0);

    let mut wings: Vec<RoofWing> = Vec::new();
    if let Some(arr) = args.get("wings").and_then(|v| v.as_array()) {
        for wv in arr {
            if let Some(rw) = RoofWing::from_value(wv, def_eave_y, def_profile, def_pitch) {
                wings.push(rw);
            }
        }
    } else if let Some(rw) = RoofWing::from_value(args, def_eave_y, def_profile, def_pitch) {
        wings.push(rw);
    }

    if wings.is_empty() {
        return json!({ "ok": false, "reason": "no_roof_wings_provided" });
    }

    let (mut min_x, mut min_z) = (i32::MAX, i32::MAX);
    let (mut max_x, mut max_z) = (i32::MIN, i32::MIN);
    for rw in &wings {
        min_x = min_x.min(rw.x0 - rw.overhang);
        max_x = max_x.max(rw.x1 + rw.overhang);
        min_z = min_z.min(rw.z0 - rw.overhang);
        max_z = max_z.max(rw.z1 + rw.overhang);
    }
    let gw = (max_x - min_x + 1) as usize;
    let gd = (max_z - min_z + 1) as usize;
    if gw * gd > 360_000 {
        return json!({ "ok": false, "reason": "roof_union_too_large" });
    }

    // 1. Evaluate upper envelope max_i(roof_y_i(x, z)) & track winning wing index (detects valleys!)
    let mut env_h = vec![f32::NEG_INFINITY; gw * gd];
    let mut env_wing = vec![usize::MAX; gw * gd];
    let mut env_ridge = vec![false; gw * gd];

    for gz in 0..gd {
        let wz = min_z + gz as i32;
        for gx in 0..gw {
            let wx = min_x + gx as i32;
            let mut best_h = f32::NEG_INFINITY;
            let mut best_i = usize::MAX;
            let mut best_r = false;
            for (wi, rw) in wings.iter().enumerate() {
                if let Some((h, is_r)) = rw.eval_height(wx, wz) {
                    if h > best_h {
                        best_h = h;
                        best_i = wi;
                        best_r = is_r;
                    }
                }
            }
            let idx = gz * gw + gx;
            env_h[idx] = best_h;
            env_wing[idx] = best_i;
            env_ridge[idx] = best_r;
        }
    }

    // 2. Rasterize roof shell with slope-matched stairs/slabs, soffit backing, and valley gutters!
    let mut placed_blocks = 0usize;
    let mut valley_cells = 0usize;
    let mut peak_y = i32::MIN;

    for gz in 0..gd {
        let wz = min_z + gz as i32;
        for gx in 0..gw {
            let wx = min_x + gx as i32;
            let idx = gz * gw + gx;
            let h = env_h[idx];
            if !h.is_finite() {
                continue;
            }
            let yi = h.floor() as i32;
            let frac = h - yi as f32;
            peak_y = peak_y.max(yi);
            let wi = env_wing[idx];

            // Neighbor heights for slope direction & valley detection
            let hl = if gx > 0 && env_h[idx - 1].is_finite() { env_h[idx - 1] } else { h };
            let hr = if gx + 1 < gw && env_h[idx + 1].is_finite() { env_h[idx + 1] } else { h };
            let hu = if gz > 0 && env_h[idx - gw].is_finite() { env_h[idx - gw] } else { h };
            let hd = if gz + 1 < gd && env_h[idx + gw].is_finite() { env_h[idx + gw] } else { h };

            let is_valley = (gx > 0 && env_wing[idx - 1] != usize::MAX && env_wing[idx - 1] != wi)
                || (gx + 1 < gw && env_wing[idx + 1] != usize::MAX && env_wing[idx + 1] != wi)
                || (gz > 0 && env_wing[idx - gw] != usize::MAX && env_wing[idx - gw] != wi)
                || (gz + 1 < gd && env_wing[idx + gw] != usize::MAX && env_wing[idx + gw] != wi);
            if is_valley {
                valley_cells += 1;
            }

            let is_outer_edge = (gx == 0 || !env_h[idx - 1].is_finite())
                || (gx + 1 == gw || !env_h[idx + 1].is_finite())
                || (gz == 0 || !env_h[idx - gw].is_finite())
                || (gz + 1 == gd || !env_h[idx + gw].is_finite());

            // Solid soffit under-block to seal diagonal gaps on steep slopes
            let min_n = hl.min(hr).min(hu).min(hd).floor() as i32;
            for sy in min_n.max(wings[wi].eave_y - 1)..yi {
                put(world, wx, sy, wz, if is_outer_edge { &pal.trim } else { &pal.soffit });
                placed_blocks += 1;
            }

            // Pick top surface block: ridge crest, valley trim, stair, slab, or full block
            if env_ridge[idx] {
                put(world, wx, yi, wz, &pal.ridge);
                if frac > 0.35 {
                    put(world, wx, yi + 1, wz, &slab_for(&pal.ridge, "bottom"));
                }
            } else if is_valley {
                put(world, wx, yi, wz, &pal.trim);
            } else {
                let gx_slope = hr - hl;
                let gz_slope = hd - hu;
                let max_slope = gx_slope.abs().max(gz_slope.abs());
                let mat_base = if is_outer_edge { &pal.ridge } else { &pal.roof };
                if max_slope >= 0.45 && frac < 0.78 {
                    let facing = if gx_slope.abs() >= gz_slope.abs() {
                        if gx_slope > 0.0 { "east" } else { "west" }
                    } else if gz_slope > 0.0 {
                        "south"
                    } else {
                        "north"
                    };
                    put(world, wx, yi, wz, &stair_for(mat_base, facing, "bottom"));
                } else if frac < 0.48 {
                    put(world, wx, yi, wz, &slab_for(mat_base, "bottom"));
                } else {
                    put(world, wx, yi, wz, mat_base);
                }
            }
            placed_blocks += 1;
        }
    }

    // 3. Close EXPOSED outer gable end-walls neatly (never inside intersecting wing junctions!)
    for (wi, rw) in wings.iter().enumerate() {
        if rw.ridge_axis == "hip" {
            continue;
        }
        let close_gable_pt = |world: &mut World, wx: i32, wz: i32, eave_y: i32| {
            // Skip if covered inside another wing's wall footprint
            for (oj, other) in wings.iter().enumerate() {
                if oj != wi && other.contains_wall_footprint(wx, wz) {
                    return;
                }
            }
            let gx = (wx - min_x) as usize;
            let gz = (wz - min_z) as usize;
            let h = env_h[gz * gw + gx];
            if !h.is_finite() {
                return;
            }
            let top_y = h.floor() as i32 - 1;
            for y in eave_y..=top_y {
                let is_center = if rw.ridge_axis == "x" {
                    (wz - (rw.z0 + rw.z1) / 2).abs() <= 1
                } else {
                    (wx - (rw.x0 + rw.x1) / 2).abs() <= 1
                };
                if is_center && y >= eave_y + 2 && y <= top_y - 2 {
                    put(world, wx, y, wz, &pal.glass);
                } else {
                    put(world, wx, y, wz, &pal.wall);
                }
            }
        };

        if rw.ridge_axis == "x" {
            for z in rw.z0..=rw.z1 {
                close_gable_pt(world, rw.x0, z, rw.eave_y);
                close_gable_pt(world, rw.x1, z, rw.eave_y);
            }
        } else {
            for x in rw.x0..=rw.x1 {
                close_gable_pt(world, x, rw.z0, rw.eave_y);
                close_gable_pt(world, x, rw.z1, rw.eave_y);
            }
        }

        // 4. Optional Rhythmic Fifth-Facade Roof Dormers on long wings!
        if rw.dormer_every >= 6 {
            let step = rw.dormer_every;
            if rw.ridge_axis == "x" && (rw.x1 - rw.x0) >= step * 2 {
                let mut dx = rw.x0 + step;
                while dx <= rw.x1 - step {
                    for &side_s in &[-1i32, 1i32] {
                        let dz = (rw.z0 + rw.z1) / 2 + side_s * ((rw.z1 - rw.z0) / 3).max(3);
                        if dz >= min_z + 1 && dz <= max_z - 1 {
                            let idx = ((dz - min_z) as usize) * gw + (dx - min_x) as usize;
                            if env_wing[idx] == wi && env_h[idx].is_finite() {
                                let dy = env_h[idx].floor() as i32;
                                // Compact 3-wide dormer box + pointed cap
                                for ox in -1..=1 {
                                    for oy in 0..=3 {
                                        let m = if ox == 0 && oy >= 1 && oy <= 2 { &pal.glass } else { &pal.trim };
                                        put(world, dx + ox, dy + oy, dz, m);
                                        put(world, dx + ox, dy + oy, dz - side_s, &pal.wall);
                                    }
                                    put(world, dx + ox, dy + 4, dz, &slab_for(&pal.ridge, "bottom"));
                                    put(world, dx + ox, dy + 4, dz - side_s, &pal.ridge);
                                }
                            }
                        }
                    }
                    dx += step;
                }
            }
        }
    }

    json!({
        "kind": "multi_wing_roof",
        "wings_count": wings.len(),
        "union_bounds_xz": [min_x, min_z, max_x, max_z],
        "peak_y": peak_y,
        "valley_gutter_cells": valley_cells,
        "placed_blocks": placed_blocks
    })
}

// ============================================================================
// Pillar 2C: Greybox -> Meso -> Detailed Multi-Wing Macro Massing Compiler
// ============================================================================

#[derive(Clone)]
struct MassWing {
    id: String,
    x0: i32,
    z0: i32,
    x1: i32,
    z1: i32,
    base_y: i32,
    floors: i32,
    floor_h: i32,
    height: i32,
    role: String, // "main" | "wing" | "tower" | "bridge" | "courtyard_void"
    relief_depth: i32,
    arch_style: String,
    bay_rhythm: String,
    roof_profile: String,
    roof_pitch_deg: f32,
    eave_depth: i32,
    ridge_axis: String,
    corner_lift: f32,
}

impl MassWing {
    fn from_value(v: &Value, idx: usize, def_base_y: i32, def_style: &str) -> Self {
        let (x0, z0, x1, z1) = if let (Some(a0), Some(b0), Some(a1), Some(b1)) = (
            v.get("x0").and_then(|x| x.as_i64()),
            v.get("z0").and_then(|x| x.as_i64()),
            v.get("x1").and_then(|x| x.as_i64()),
            v.get("z1").and_then(|x| x.as_i64()),
        ) {
            (a0.min(a1) as i32, b0.min(b1) as i32, a0.max(a1) as i32, b0.max(b1) as i32)
        } else {
            let cx = j_i32(v, "cx", 0);
            let cz = j_i32(v, "cz", 0);
            let w = j_i32(v, "w", j_i32(v, "width", 26)).max(6);
            let d = j_i32(v, "d", j_i32(v, "depth", 20)).max(6);
            (cx - w / 2, cz - d / 2, cx - w / 2 + w - 1, cz - d / 2 + d - 1)
        };
        let role = j_str(v, "role", if idx == 0 { "main" } else { "wing" }).to_lowercase();
        let floors = j_i32(v, "floors", if role == "tower" { 6 } else if role == "main" { 3 } else { 2 }).clamp(1, 16);
        let floor_h = j_i32(v, "floor_h", if role == "main" { 7 } else { 6 }).clamp(4, 14);
        let height = j_i32(v, "height", floors * floor_h + 5).clamp(8, 160);
        let w = x1 - x0 + 1;
        let d = z1 - z0 + 1;
        let def_relief = if w.max(d) >= 40 { 5 } else if w.max(d) >= 22 { 4 } else { 3 };
        let def_profile = match def_style {
            "chinese" | "tang_song" | "japanese" => "concave_eave",
            "steampunk" | "victorian" => "mansard",
            "desert" | "fantasy" => "ogee",
            "modern" => "convex_dome",
            _ => "straight",
        };
        let def_arch = match def_style {
            "gothic" | "fantasy" => "pointed_gothic",
            "desert" | "desert_byzantine" => "horseshoe",
            "chinese" | "tang_song" => "chinese_dougong",
            "modern" | "cyberpunk" => "curved_modern",
            _ => "semicircular",
        };
        Self {
            id: j_str(v, "id", &format!("wing_{}", idx)).to_string(),
            x0,
            z0,
            x1,
            z1,
            base_y: j_i32(v, "base_y", j_i32(v, "y", def_base_y)),
            floors,
            floor_h,
            height,
            role,
            relief_depth: j_i32(v, "relief_depth", def_relief).clamp(2, 8),
            arch_style: j_str(v, "arch_style", def_arch).to_lowercase(),
            bay_rhythm: j_str(v, "bay_rhythm", "abcba").to_lowercase(),
            roof_profile: j_str(v, "roof_profile", def_profile).to_lowercase(),
            roof_pitch_deg: j_f32(v, "roof_pitch_deg", 38.0).clamp(12.0, 68.0),
            eave_depth: j_i32(v, "eave_depth", if def_style == "chinese" || def_style == "japanese" { 4 } else { 2 }).clamp(0, 6),
            ridge_axis: j_str(v, "ridge_axis", "auto").to_lowercase(),
            corner_lift: j_f32(v, "corner_lift", if def_profile == "concave_eave" { 2.5 } else { 0.0 }),
        }
    }
}

/// Full Greybox -> Meso -> Detailed Multi-Wing Macro Massing Compiler!
pub fn build_macro_massing(world: &mut World, args: &Value) -> Value {
    let phase = j_str(args, "phase", "meso").to_lowercase();
    let style = j_str(args, "style", "gothic");
    let mut pal = ArchPalette::for_style(style);
    pal.apply_overrides(args);
    let auto_ground = j_bool(args, "auto_ground", true);
    let grounding_tech = j_str(args, "grounding_technique", "auto");
    let def_base_y = j_i32(args, "base_y", j_i32(args, "y", 64));

    let mut wings: Vec<MassWing> = Vec::new();
    if let Some(arr) = args.get("wings").and_then(|v| v.as_array()) {
        for (i, wv) in arr.iter().enumerate() {
            wings.push(MassWing::from_value(wv, i, def_base_y, style));
        }
    }
    if wings.is_empty() {
        // Sensible default multi-wing L-plan + tower composition around (cx, cz)
        let cx = j_i32(args, "cx", 0);
        let cz = j_i32(args, "cz", 0);
        wings.push(MassWing::from_value(&json!({"id":"main_hall","cx":cx,"cz":cz,"w":38,"d":22,"floors":3,"role":"main"}), 0, def_base_y, style));
        wings.push(MassWing::from_value(&json!({"id":"east_wing","cx":cx+16,"cz":cz+16,"w":18,"d":26,"floors":2,"role":"wing"}), 1, def_base_y, style));
        wings.push(MassWing::from_value(&json!({"id":"bell_tower","cx":cx-18,"cz":cz-8,"w":12,"d":12,"floors":6,"role":"tower"}), 2, def_base_y, style));
    }

    // Separate courtyard voids from solid wings
    let solid_wings: Vec<&MassWing> = wings.iter().filter(|w| w.role != "courtyard_void").collect();
    let voids: Vec<&MassWing> = wings.iter().filter(|w| w.role == "courtyard_void").collect();

    if phase == "greybox" || phase == "massing" {
        // Ultra-clean architectural Greybox Massing (colour-coded by structural role!)
        for w in &solid_wings {
            let base_h = ((w.height as f32 * 0.22).round() as i32).max(4);
            let shaft_top = w.base_y + w.height;
            let (b_blk, s_blk, r_blk) = match w.role.as_str() {
                "tower" => ("gray_concrete", "light_gray_concrete", "cyan_terracotta"),
                "bridge" => ("gray_concrete", "smooth_stone", "terracotta"),
                "main" => ("gray_concrete", "white_concrete", "red_terracotta"),
                _ => ("gray_concrete", "calcite", "orange_terracotta"),
            };
            for y in w.base_y..shaft_top {
                let blk = if y < w.base_y + base_h { b_blk } else { s_blk };
                for z in w.z0..=w.z1 {
                    for x in w.x0..=w.x1 {
                        let shell = x == w.x0 || x == w.x1 || z == w.z0 || z == w.z1 || y == w.base_y || y == shaft_top - 1;
                        if shell {
                            put(world, x, y, z, blk);
                        } else {
                            put(world, x, y, z, "air");
                        }
                    }
                }
            }
            // Stepped roof silhouette prism
            let roof_h = if w.role == "tower" { 14 } else { ((w.x1 - w.x0 + 1).min(w.z1 - w.z0 + 1) / 3).clamp(4, 16) };
            for ry in 0..roof_h {
                let inset = (ry * ((w.x1 - w.x0).min(w.z1 - w.z0) / 2)) / roof_h.max(1);
                for z in (w.z0 + inset)..=(w.z1 - inset) {
                    for x in (w.x0 + inset)..=(w.x1 - inset) {
                        if x == w.x0 + inset || x == w.x1 - inset || z == w.z0 + inset || z == w.z1 - inset || ry == roof_h - 1 {
                            put(world, x, shaft_top + ry, z, r_blk);
                        }
                    }
                }
            }
        }
        // Carve courtyard negative-space voids
        for v in &voids {
            for y in (v.base_y + 1)..=(v.base_y + v.height + 24) {
                for z in v.z0..=v.z1 {
                    for x in v.x0..=v.x1 {
                        put(world, x, y, z, "air");
                    }
                }
            }
            for z in v.z0..=v.z1 {
                for x in v.x0..=v.x1 {
                    put(world, x, v.base_y, z, "light_blue_concrete");
                }
            }
        }
        return json!({
            "kind": "macro_massing",
            "phase": "greybox",
            "wings_built": solid_wings.len(),
            "courtyards_carved": voids.len(),
            "next_step": "Inspect greybox via ouranix_capture_camera(preset='multiscale'), then re-run with phase='meso' or 'detailed'!"
        });
    }

    // Phase == "meso" | "detailed": Full Grounding + Interior Floors + CGA Facades + Multi-Wing Roof!
    let mut grounding_reports = Vec::new();
    let mut roof_wing_specs: Vec<Value> = Vec::new();

    // 1. Ground every solid wing (except elevated bridges) & hollow interior + floor slabs
    for w in &solid_wings {
        if auto_ground && w.role != "bridge" {
            let g_args = json!({
                "x0": w.x0, "z0": w.z0, "x1": w.x1, "z1": w.z1,
                "floor_y": w.base_y,
                "technique": grounding_tech,
                "style": style,
                "palette": args.get("palette").cloned().unwrap_or(json!({}))
            });
            grounding_reports.push(build_site_grounding(world, &g_args));
        }

        // Clear interior air & install walkable story floor slabs + warm ceiling lanterns
        let inset = (w.relief_depth - 1).clamp(1, 4);
        let ix0 = (w.x0 + inset).min(w.x1 - 1);
        let ix1 = (w.x1 - inset).max(w.x0 + 1);
        let iz0 = (w.z0 + inset).min(w.z1 - 1);
        let iz1 = (w.z1 - inset).max(w.z0 + 1);

        if w.role == "bridge" {
            // Arched sky-bridge deck, vaulted underside & parapets
            let along_x = (w.x1 - w.x0) >= (w.z1 - w.z0);
            let span = if along_x { w.x1 - w.x0 + 1 } else { w.z1 - w.z0 + 1 };
            for z in w.z0..=w.z1 {
                for x in w.x0..=w.x1 {
                    let edge = if along_x { z == w.z0 || z == w.z1 } else { x == w.x0 || x == w.x1 };
                    put(world, x, w.base_y, z, if edge { &pal.trim } else { &pal.floor });
                    if edge {
                        put(world, x, w.base_y + 1, z, &wall_for(&pal.trim));
                        let u = if along_x { x - w.x0 } else { z - w.z0 };
                        if u % 5 == 0 {
                            put(world, x, w.base_y + 2, z, &pal.pillar);
                            put(world, x, w.base_y + 3, z, &pal.light);
                        }
                    }
                    // Parabolic arch underside ribs
                    let u = if along_x { x - w.x0 } else { z - w.z0 };
                    let t = ((u as f32 / (span.max(1) as f32)) * 2.0 - 1.0).abs();
                    let arch_drop = (t * t * 5.0).round() as i32;
                    for d_y in 1..=arch_drop {
                        put(world, x, w.base_y - d_y, z, if edge { &pal.dark_stone } else { &pal.base_stone });
                    }
                }
            }
            continue;
        }

        // Walkable interior floors & vertical staircase core
        for y in (w.base_y + 1)..(w.base_y + w.height) {
            let rel_y = y - w.base_y;
            let is_floor = rel_y > 0 && rel_y % w.floor_h == 0 && y < w.base_y + w.height - 3;
            for z in iz0..=iz1 {
                for x in ix0..=ix1 {
                    if is_floor {
                        put(world, x, y, z, &pal.floor);
                    } else {
                        put(world, x, y, z, "air");
                    }
                }
            }
            // Warm interior lighting grid just below each ceiling slab
            if rel_y % w.floor_h == w.floor_h - 1 && y < w.base_y + w.height - 2 {
                let mut lx = ix0 + 3;
                while lx <= ix1 - 2 {
                    let mut lz = iz0 + 3;
                    while lz <= iz1 - 2 {
                        put(world, lx, y, lz, "lantern[hanging=true]");
                        lz += 7;
                    }
                    lx += 7;
                }
            }
        }

        // Compact walkable interior spiral stairwell inside each wing/tower (eliminates unreachable floors!)
        let st_cx = (ix0 + ix1) / 2;
        let st_cz = (iz0 + iz1) / 2;
        if ix1 - ix0 >= 4 && iz1 - iz0 >= 4 {
            let dirs = [(1, 0, "south"), (0, 1, "west"), (-1, 0, "north"), (0, -1, "east")];
            for step_y in 1..(w.height - 4) {
                let wy = w.base_y + step_y;
                put(world, st_cx, wy, st_cz, &pal.pillar);
                let (dx, dz, sf) = dirs[(step_y as usize) % 4];
                // Clear 3-block headroom above each stair tread
                for hy in 0..=3 {
                    if wy + hy < w.base_y + w.height - 1 {
                        put(world, st_cx + dx, wy + hy, st_cz + dz, "air");
                    }
                }
                put(world, st_cx + dx, wy, st_cz + dz, &stair_for(&pal.trim, sf, "bottom"));
            }
        }

        // 2. Build all 4 Meso CGA Facades on each solid wing!
        let faces = [
            ("south", json!({"x0": w.x0, "x1": w.x1, "z0": w.z1, "facing": "south"})),
            ("north", json!({"x0": w.x0, "x1": w.x1, "z0": w.z0, "facing": "north"})),
            ("east",  json!({"z0": w.z0, "z1": w.z1, "x0": w.x1, "facing": "east"})),
            ("west",  json!({"z0": w.z0, "z1": w.z1, "x0": w.x0, "facing": "west"})),
        ];
        for (_fname, fbase) in faces {
            let mut fa = fbase;
            fa["y0"] = json!(w.base_y);
            fa["height"] = json!(w.height);
            fa["relief_depth"] = json!(w.relief_depth);
            fa["floors"] = json!(w.floors);
            fa["arch_style"] = json!(w.arch_style);
            fa["bay_rhythm"] = json!(w.bay_rhythm);
            fa["style"] = json!(style);
            fa["ground_portal"] = json!(w.role == "main" || w.role == "tower");
            if let Some(p) = args.get("palette") {
                fa["palette"] = p.clone();
            }
            build_cga_facade(world, &fa);
        }

        // 3. Tower spire crown OR register wing for unified Multi-Wing Valley Roof!
        if w.role == "tower" {
            let eave_y = w.base_y + w.height;
            let cx = (w.x0 + w.x1) / 2;
            let cz = (w.z0 + w.z1) / 2;
            let r_max = ((w.x1 - w.x0 + 1).min(w.z1 - w.z0 + 1) as f32 * 0.5 + 1.0).max(3.0);
            let spire_h = (r_max * 2.8).round() as i32;
            for sy in 0..=spire_h {
                let t = sy as f32 / (spire_h.max(1) as f32);
                let r_cur = r_max * (1.0 - t).powf(1.25);
                let ri = r_cur.ceil() as i32;
                for dz in -ri..=ri {
                    for dx in -ri..=ri {
                        let dist = (dx as f32).hypot(dz as f32);
                        if dist <= r_cur + 0.35 && dist >= (r_cur - 1.4).max(0.0) {
                            let is_rib = dx == 0 || dz == 0 || dx.abs() == dz.abs();
                            put(world, cx + dx, eave_y + sy, cz + dz, if is_rib { &pal.ridge } else { &pal.roof });
                        }
                    }
                }
            }
            // Finial needle
            for fy in 1..=5 {
                put(world, cx, eave_y + spire_h + fy, cz, if fy <= 2 { &pal.ridge } else { "lightning_rod" });
            }
        } else {
            roof_wing_specs.push(json!({
                "x0": w.x0, "z0": w.z0, "x1": w.x1, "z1": w.z1,
                "eave_y": w.base_y + w.height,
                "ridge_axis": w.ridge_axis,
                "pitch_deg": w.roof_pitch_deg,
                "profile": w.roof_profile,
                "overhang": w.eave_depth,
                "corner_lift": w.corner_lift,
                "dormer_every": if phase == "detailed" { 10 } else { 0 }
            }));
        }
    }

    // 4. Open interior passages where two solid wings intersect (so L/T/U/Cross halls flow cleanly!)
    for i in 0..solid_wings.len() {
        for j in (i + 1)..solid_wings.len() {
            let a = solid_wings[i];
            let b = solid_wings[j];
            if a.role == "bridge" || b.role == "bridge" {
                continue;
            }
            let ox0 = a.x0.max(b.x0) + 2;
            let ox1 = a.x1.min(b.x1) - 2;
            let oz0 = a.z0.max(b.z0) + 2;
            let oz1 = a.z1.min(b.z1) - 2;
            let oy0 = a.base_y.max(b.base_y) + 1;
            let oy1 = (a.base_y + a.height).min(b.base_y + b.height) - 2;
            if ox0 <= ox1 && oz0 <= oz1 && oy0 <= oy1 {
                for y in oy0..=oy1 {
                    let is_floor = (y - a.base_y) % a.floor_h == 0;
                    for z in oz0..=oz1 {
                        for x in ox0..=ox1 {
                            if is_floor {
                                put(world, x, y, z, &pal.floor);
                            } else {
                                put(world, x, y, z, "air");
                            }
                        }
                    }
                }
            }
        }
    }

    // 5. Solve Unified Multi-Wing Intersecting Valley Roof across all non-tower wings!
    let roof_report = if !roof_wing_specs.is_empty() {
        let r_args = json!({
            "style": style,
            "wings": roof_wing_specs,
            "palette": args.get("palette").cloned().unwrap_or(json!({}))
        });
        build_multi_wing_roof(world, &r_args)
    } else {
        json!(null)
    };

    // 6. Carve & Landscape Courtyard Negative-Space Voids (Paved Plaza + Focal Reflecting Pool)
    for v in &voids {
        for y in (v.base_y + 1)..=(v.base_y + v.height + 24) {
            for z in v.z0..=v.z1 {
                for x in v.x0..=v.x1 {
                    put(world, x, y, z, "air");
                }
            }
        }
        let cx = (v.x0 + v.x1) / 2;
        let cz = (v.z0 + v.z1) / 2;
        let pool_r = ((v.x1 - v.x0).min(v.z1 - v.z0) / 4).clamp(2, 6);
        for z in v.z0..=v.z1 {
            for x in v.x0..=v.x1 {
                let d_pool = (x - cx).abs().max((z - cz).abs());
                if d_pool < pool_r {
                    put(world, x, v.base_y - 1, z, &pal.dark_stone);
                    put(world, x, v.base_y, z, "water[level=0]");
                } else if d_pool == pool_r {
                    put(world, x, v.base_y, z, &pal.trim);
                    put(world, x, v.base_y + 1, z, &slab_for(&pal.trim, "bottom"));
                } else {
                    let pat = ((x + z) & 1) == 0;
                    put(world, x, v.base_y, z, if pat { &pal.floor } else { &pal.base_stone });
                }
            }
        }
    }

    let wing_ids: Vec<&str> = solid_wings.iter().map(|w| w.id.as_str()).collect();
    json!({
        "kind": "macro_massing",
        "phase": phase,
        "style": style,
        "wing_ids": wing_ids,
        "wings_built": solid_wings.len(),
        "courtyards_landscaped": voids.len(),
        "grounding": grounding_reports,
        "unified_roof": roof_report
    })
}

// ============================================================================
// Pillar 3: Organic Urban Parcel Fabric & Street-Front Compiler
// ============================================================================

/// Subdivides curved street corridors into contiguous party-wall attached parcels
/// (eliminating "scattered toy-house grid" look in large cities!).
pub fn build_urban_parcel_fabric(world: &mut World, args: &Value) -> Value {
    let style = j_str(args, "style", "medieval_timber");
    let side_mode = j_str(args, "side", "both").to_lowercase();
    let road_width = j_i32(args, "road_width", 7).clamp(3, 15);
    let pave_road = j_bool(args, "pave_road", true);
    let seed = args.get("seed").and_then(|v| v.as_u64()).unwrap_or(10901);
    let mut rng = Rng64::new(seed);

    let parse_range = |key: &str, d0: i32, d1: i32| -> (i32, i32) {
        if let Some(arr) = args.get(key).and_then(|v| v.as_array()) {
            if arr.len() >= 2 {
                let a = arr[0].as_i64().unwrap_or(d0 as i64) as i32;
                let b = arr[1].as_i64().unwrap_or(d1 as i64) as i32;
                return (a.min(b), a.max(b));
            }
        }
        (d0, d1)
    };
    let (pw_min, pw_max) = parse_range("parcel_width_range", 7, 13);
    let (pd_min, pd_max) = parse_range("parcel_depth_range", 8, 13);
    let (fl_min, fl_max) = parse_range("floors_range", 2, 4);
    let alley_prob = j_f32(args, "courtyard_gap_prob", 0.16).clamp(0.0, 0.45);

    // Parse road centerline polyline
    let mut pts: Vec<(f32, f32)> = Vec::new();
    if let Some(arr) = args.get("road_points").and_then(|v| v.as_array()) {
        for p in arr {
            if let Some(pa) = p.as_array() {
                if pa.len() >= 2 {
                    let x = pa[0].as_f64().unwrap_or(0.0) as f32;
                    let z = pa[1].as_f64().unwrap_or(0.0) as f32;
                    pts.push((x, z));
                }
            }
        }
    }
    if pts.len() < 2 {
        let cx = j_i32(args, "cx", 0) as f32;
        let cz = j_i32(args, "cz", 0) as f32;
        pts = vec![(cx - 32.0, cz), (cx, cz + 6.0), (cx + 32.0, cz - 4.0)];
    }

    // Resample polyline at 1-block arc-length steps
    let mut samples: Vec<(f32, f32, f32, f32)> = Vec::new(); // (x, z, tx, tz)
    for seg in pts.windows(2) {
        let (x0, z0) = seg[0];
        let (x1, z1) = seg[1];
        let dx = x1 - x0;
        let dz = z1 - z0;
        let len = dx.hypot(dz).max(0.001);
        let steps = (len.ceil() as usize).max(1);
        let tx = dx / len;
        let tz = dz / len;
        for i in 0..steps {
            let t = i as f32 / steps as f32;
            samples.push((x0 + dx * t, z0 + dz * t, tx, tz));
        }
    }
    if let Some(&(lx, lz)) = pts.last() {
        let (tx, tz) = samples.last().map(|s| (s.2, s.3)).unwrap_or((1.0, 0.0));
        samples.push((lx, lz, tx, tz));
    }
    let road_len = samples.len();

    let mut base_pal = ArchPalette::for_style(style);
    base_pal.apply_overrides(args);

    // Style-specific roof & wall variant palettes for natural organic district variety
    let roof_variants: &[&str] = match style {
        "tang_song" | "chinese" => &["deepslate_tiles", "dark_prismarine", "polished_deepslate", "gray_terracotta"],
        "japanese_machiya" | "japanese" => &["deepslate_tiles", "deepslate_bricks", "blackstone", "oxidized_cut_copper"],
        "victorian_mansard" | "steampunk" => &["oxidized_cut_copper", "weathered_cut_copper", "deepslate_tiles", "tuff_bricks"],
        "desert_adobe" | "desert" => &["smooth_sandstone", "cut_sandstone", "terracotta", "mud_bricks"],
        "cyberpunk_kowloon" | "cyberpunk" => &["deepslate_tiles", "gray_concrete", "cyan_terracotta", "polished_blackstone"],
        "modern_coastal" | "modern" => &["white_concrete", "smooth_stone", "smooth_quartz", "light_gray_concrete"],
        _ => &["spruce_planks", "deepslate_tiles", "terracotta", "bricks", "dark_oak_planks"],
    };
    let wall_variants: &[&str] = match style {
        "tang_song" | "chinese" => &["white_concrete", "calcite", "diorite", "red_terracotta"],
        "japanese_machiya" | "japanese" => &["calcite", "spruce_planks", "diorite", "stripped_spruce_log"],
        "victorian_mansard" | "steampunk" => &["bricks", "mud_bricks", "tuff_bricks", "terracotta"],
        "desert_adobe" | "desert" => &["smooth_sandstone", "mud_bricks", "sandstone", "white_terracotta"],
        "cyberpunk_kowloon" | "cyberpunk" => &["gray_concrete", "light_gray_concrete", "cyan_terracotta", "tuff_bricks"],
        "modern_coastal" | "modern" => &["white_concrete", "calcite", "smooth_stone", "stripped_jungle_log"],
        _ => &["calcite", "white_terracotta", "stripped_birch_log", "light_gray_terracotta", "smooth_sandstone"],
    };

    // 1. Pave curved street following real terrain with curb edging & spaced lamps
    let half_rw = road_width as f32 * 0.5;
    if pave_road {
        let mut paved_xz: HashSet<(i32, i32)> = HashSet::new();
        for (si, &(rx, rz, tx, tz)) in samples.iter().enumerate() {
            let nx = -tz;
            let nz = tx;
            let mut off = -half_rw;
            while off <= half_rw + 0.01 {
                let wx = (rx + nx * off).round() as i32;
                let wz = (rz + nz * off).round() as i32;
                if paved_xz.insert((wx, wz)) {
                    if let Some((gy, wat)) = terrain_ground_y(world, wx, wz, None) {
                        if !wat {
                            let is_curb = off.abs() >= half_rw - 0.65;
                            let mat = if is_curb {
                                &base_pal.trim
                            } else if ((wx * 7 + wz * 13) & 3) == 0 {
                                &base_pal.dark_stone
                            } else {
                                &base_pal.base_stone
                            };
                            put(world, wx, gy, wz, mat);
                            // Clear 5 blocks air above street
                            for ay in 1..=5 {
                                put(world, wx, gy + ay, wz, "air");
                            }
                        }
                    }
                }
                off += 0.5;
            }
            // Streetlamp along alternate curbs every 13 blocks
            if si % 13 == 6 {
                let side_s = if (si / 13) % 2 == 0 { 1.0 } else { -1.0 };
                let lx = (rx + nx * (half_rw - 0.3) * side_s).round() as i32;
                let lz = (rz + nz * (half_rw - 0.3) * side_s).round() as i32;
                if let Some((gy, false)) = terrain_ground_y(world, lx, lz, None) {
                    put(world, lx, gy + 1, lz, &wall_for(&base_pal.dark_stone));
                    put(world, lx, gy + 2, lz, &base_pal.fence);
                    put(world, lx, gy + 3, lz, &base_pal.fence);
                    put(world, lx, gy + 4, lz, &base_pal.light);
                }
            }
        }
    }

    // 2. Subdivide left & right street fronts into contiguous party-wall attached parcels!
    let sides: Vec<f32> = match side_mode.as_str() {
        "left" => vec![-1.0],
        "right" => vec![1.0],
        _ => vec![-1.0, 1.0],
    };

    let mut parcels_built = 0usize;
    let mut alleys_carved = 0usize;
    let mut parcel_records: Vec<Value> = Vec::new();
    let has_jetty = matches!(style, "medieval_timber" | "gothic" | "tang_song" | "japanese_machiya" | "victorian_mansard");

    for side_sign in sides {
        let mut s_idx: usize = 2;
        while s_idx + (pw_min as usize) < road_len.saturating_sub(2) {
            // Deliberate negative-space cross-alley or pocket courtyard!
            if parcels_built > 0 && rng.next_f32() < alley_prob {
                let gap = rng.range_i32(3, 5) as usize;
                s_idx += gap;
                alleys_carved += 1;
                continue;
            }

            let pw = rng.range_i32(pw_min, pw_max).min((road_len - 2 - s_idx) as i32);
            if pw < 5 {
                break;
            }
            let pd = rng.range_i32(pd_min, pd_max);
            let floors = rng.range_i32(fl_min, fl_max);
            let floor_h = 4;
            let wall_h = floors * floor_h;

            // Anchor at midpoint of this parcel along the curved road!
            let mid_i = (s_idx + (pw as usize) / 2).min(road_len - 1);
            let (rx, rz, tx, tz) = samples[mid_i];
            let nx = -tz * side_sign;
            let nz = tx * side_sign;

            let front_off = half_rw + 1.0;
            let pcx = rx + nx * (front_off + pd as f32 * 0.5);
            let pcz = rz + nz * (front_off + pd as f32 * 0.5);

            // Sample parcel ground Y across its oriented footprint
            let mut min_gy = i32::MAX;
            let mut max_gy = i32::MIN;
            let mut water_hit = false;
            for lv in 0..=pd {
                for lu in 0..=pw {
                    let u_off = lu as f32 - pw as f32 * 0.5;
                    let v_off = lv as f32 - pd as f32 * 0.5;
                    let wx = (pcx + tx * u_off + nx * v_off).round() as i32;
                    let wz = (pcz + tz * u_off + nz * v_off).round() as i32;
                    if let Some((gy, wat)) = terrain_ground_y(world, wx, wz, None) {
                        if wat {
                            water_hit = true;
                        }
                        min_gy = min_gy.min(gy);
                        max_gy = max_gy.max(gy);
                    }
                }
            }
            if water_hit || min_gy == i32::MAX {
                s_idx += pw as usize;
                continue;
            }

            // Street-side curb height sets ground floor naturally (no giant floating plinth!)
            let curb_x = (rx + nx * front_off).round() as i32;
            let curb_z = (rz + nz * front_off).round() as i32;
            let curb_y = terrain_ground_y(world, curb_x, curb_z, None).map(|t| t.0).unwrap_or(max_gy);
            let base_y = (curb_y + 1).max(min_gy + 1);

            let roof_mat = roof_variants[(rng.next_u64() as usize) % roof_variants.len()];
            let wall_mat = wall_variants[(rng.next_u64() as usize) % wall_variants.len()];
            let awning_mat = if (parcels_built & 1) == 0 { &base_pal.awning_a } else { &base_pal.awning_b };
            let gable_faces_street = (rng.next_u64() & 1) == 0;
            let roof_h = if matches!(style, "desert_adobe" | "modern_coastal" | "cyberpunk_kowloon") {
                2
            } else {
                (pw.min(pd) / 2 + 1).clamp(3, 7)
            };

            // Watertight 2x2 supersampled rasterization into the parcel's exact oriented frame!
            // Half-step (0.5) guarantees zero diagonal pinholes on ANY curved road angle!
            let total_h = wall_h + roof_h + 2;
            let u_half = pw as f32 * 0.5;
            let v_half = pd as f32 * 0.5;

            let steps_u = (pw + 2) * 2;
            let steps_v = (pd + 4) * 2;
            for sv in -2..=steps_v {
                let lv = (sv as f32) * 0.5; // 0 = street front, pd = rear
                for su in -1..=steps_u {
                    let lu = (su as f32) * 0.5; // 0..pw along street
                    let wx = (pcx + tx * (lu - u_half) + nx * (lv - v_half)).round() as i32;
                    let wz = (pcz + tz * (lu - u_half) + nz * (lv - v_half)).round() as i32;

                    let in_base_u = lu >= -0.05 && lu <= pw as f32 + 0.05;
                    let in_base_v = lv >= -0.05 && lv <= pd as f32 + 0.05;
                    let in_jetty_v = lv >= (if has_jetty { -1.05 } else { -0.05 }) && lv <= pd as f32 + 0.05;
                    let in_roof_u = lu >= -0.6 && lu <= pw as f32 + 0.6;
                    let in_roof_v = lv >= (if has_jetty { -1.6 } else { -0.6 }) && lv <= pd as f32 + 0.6;

                    if !in_roof_u || !in_roof_v {
                        continue;
                    }

                    // Grounding below base_y down to real ground (open arched cellar on steep drop!)
                    if in_base_u && in_base_v {
                        let gy = terrain_ground_y(world, wx, wz, Some(base_y)).map(|t| t.0).unwrap_or(min_gy);
                        let on_edge = lu <= 0.6 || lu >= pw as f32 - 0.6 || lv <= 0.6 || lv >= pd as f32 - 0.6;
                        for y in gy..base_y {
                            let drop_h = base_y - y;
                            let is_open_arch = !on_edge || (drop_h <= 3 && (base_y - gy) >= 5 && (lu - u_half).abs() < u_half * 0.45 && lv >= pd as f32 - 0.7);
                            if !is_open_arch {
                                put(world, wx, y, wz, if on_edge { &base_pal.dark_stone } else { &base_pal.base_stone });
                            }
                        }
                        put(world, wx, base_y, wz, &base_pal.floor);
                    }

                    // Ground floor (vy = 1..floor_h) + Upper floors (vy = floor_h+1..wall_h)
                    for vy in 1..=total_h {
                        let wy = base_y + vy;
                        if vy <= wall_h {
                            let is_ground = vy <= floor_h;
                            if is_ground && !(in_base_u && in_base_v) {
                                // Ground floor shop awning overhanging street at vy == floor_h!
                                if vy == floor_h && in_base_u && lv >= -1.2 && lv < 0.0 {
                                    let stripe = (lu.floor() as i32) & 1 == 0;
                                    put(world, wx, wy, wz, if stripe { awning_mat } else { &base_pal.awning_b });
                                }
                                continue;
                            }
                            if !is_ground && !(in_base_u && in_jetty_v) {
                                continue;
                            }

                            let v_front = if is_ground { 0.0 } else if has_jetty { -1.0 } else { 0.0 };
                            let on_front = (lv - v_front).abs() <= 0.65;
                            let on_rear = (lv - pd as f32).abs() <= 0.65;
                            let on_side = lu <= 0.65 || lu >= pw as f32 - 0.65;
                            let on_shell = on_front || on_rear || on_side;
                            let is_corner = (on_front || on_rear) && on_side;
                            let is_floor_beam = vy % floor_h == 0;

                            if !on_shell {
                                if is_floor_beam {
                                    put(world, wx, wy, wz, &base_pal.floor);
                                } else {
                                    put(world, wx, wy, wz, "air");
                                }
                                continue;
                            }

                            // Street front doorway & shop window on ground floor; framed upper windows!
                            let in_door = is_ground && on_front && (lu - u_half).abs() <= 0.85 && vy <= 3;
                            let local_fy = (vy - 1) % floor_h;
                            let win_u_slot = ((lu - 1.5).floor() as i32).rem_euclid(3) == 1;
                            let in_window = !is_corner
                                && (on_front || on_rear)
                                && !is_floor_beam
                                && (local_fy == 1 || local_fy == 2)
                                && win_u_slot
                                && lu > 1.2
                                && lu < pw as f32 - 1.2;

                            if in_door {
                                put(world, wx, wy, wz, if vy == 3 { &base_pal.trim } else { "air" });
                            } else if is_corner || is_floor_beam {
                                put(world, wx, wy, wz, if is_ground { &base_pal.base_stone } else { &base_pal.wood });
                            } else if in_window {
                                put(world, wx, wy, wz, &base_pal.glass);
                            } else if is_ground {
                                put(world, wx, wy, wz, &base_pal.base_stone);
                            } else {
                                put(world, wx, wy, wz, wall_mat);
                            }
                        } else {
                            // Roof volume above wall_h
                            let ry = (vy - wall_h) as f32;
                            if matches!(style, "desert_adobe" | "modern_coastal" | "cyberpunk_kowloon") {
                                // Flat roof with crenellated parapet & rooftop accent (badgir / pergola / HVAC)
                                if ry <= 1.0 && in_base_u && in_jetty_v {
                                    let on_edge = lu <= 0.7 || lu >= pw as f32 - 0.7 || lv <= 0.7 || lv >= pd as f32 - 0.7;
                                    if on_edge {
                                        put(world, wx, wy, wz, &base_pal.trim);
                                    }
                                } else if ry <= 2.0 && style == "desert_adobe" && in_base_u && in_base_v {
                                    let on_edge = lu <= 0.7 || lu >= pw as f32 - 0.7 || lv <= 0.7 || lv >= pd as f32 - 0.7;
                                    if on_edge && (((lu + lv).floor() as i32) & 1 == 0) {
                                        put(world, wx, wy, wz, &slab_for(&base_pal.trim, "bottom"));
                                    }
                                }
                            } else {
                                // Sloped gable/hip roof aligned cleanly to the curved street!
                                let (dist_ridge, half_span) = if gable_faces_street {
                                    ((lu - u_half).abs(), u_half + 0.6)
                                } else {
                                    ((lv - v_half).abs(), v_half + (if has_jetty { 1.6 } else { 0.6 }))
                                };
                                let s = (dist_ridge / half_span.max(1.0)).clamp(0.0, 1.0);
                                let target_ry = if matches!(style, "tang_song" | "japanese_machiya") {
                                    roof_h as f32 * (1.0 - s).powf(1.45)
                                } else {
                                    roof_h as f32 * (1.0 - s)
                                };
                                if (ry - target_ry).abs() <= 0.75 {
                                    let is_ridge = dist_ridge <= 0.75;
                                    put(world, wx, wy, wz, if is_ridge { &base_pal.ridge } else { roof_mat });
                                } else if ry < target_ry && in_base_u && in_jetty_v {
                                    // Gable triangle wall closure at exposed ends
                                    let on_gable = if gable_faces_street {
                                        (lv - (if has_jetty { -1.0 } else { 0.0 })).abs() <= 0.65 || (lv - pd as f32).abs() <= 0.65
                                    } else {
                                        lu <= 0.65 || lu >= pw as f32 - 0.65
                                    };
                                    if on_gable {
                                        put(world, wx, wy, wz, wall_mat);
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Chimney / Badgir rooftop accent breaking the fifth facade
            let ch_x = (pcx + tx * (u_half * 0.45) + nx * (v_half * 0.35)).round() as i32;
            let ch_z = (pcz + tz * (u_half * 0.45) + nz * (v_half * 0.35)).round() as i32;
            for cy in (base_y + wall_h)..=(base_y + wall_h + roof_h + 2) {
                put(world, ch_x, cy, ch_z, &base_pal.dark_stone);
            }

            parcels_built += 1;
            parcel_records.push(json!({
                "center": [pcx.round() as i32, base_y, pcz.round() as i32],
                "width": pw, "depth": pd, "floors": floors,
                "wall": wall_mat, "roof": roof_mat
            }));

            // Advance by pw - 1 so adjacent houses share a 1-block PARTY WALL (共享山墙)!
            s_idx += (pw - 1).max(3) as usize;
        }
    }

    // Optional Lynch 5-Elements Urban Settlement Sequence (`settlement_layout=true`):
    // Carves a formal Node Plaza & Focal Landmark Tower/Obelisk at the climax end of the curved street!
    let settlement_layout = j_bool(args, "settlement_layout", false);
    let mut lynch_node_landmark: Option<Value> = None;
    if settlement_layout && !samples.is_empty() {
        let (ex, ez, tx, tz) = *samples.last().unwrap();
        let node_cx = (ex + tx * 8.0).round() as i32;
        let node_cz = (ez + tz * 8.0).round() as i32;
        let node_y = terrain_ground_y(world, node_cx, node_cz, None).map(|t| t.0).unwrap_or(64);
        let pr = 7i32;
        for dz in -pr..=pr {
            for dx in -pr..=pr {
                let d2 = dx * dx + dz * dz;
                if d2 <= pr * pr {
                    let px = node_cx + dx;
                    let pz = node_cz + dz;
                    put(world, px, node_y, pz, if d2 <= 9 { &base_pal.trim } else { &base_pal.floor });
                    for cy in 1..=14 {
                        put(world, px, node_y + cy, pz, "air");
                    }
                    if d2 >= (pr - 1) * (pr - 1) && ((dx.abs() + dz.abs()) % 4 == 0) {
                        put(world, px, node_y + 1, pz, &wall_for(&base_pal.base_stone));
                        put(world, px, node_y + 2, pz, &base_pal.light);
                    }
                }
            }
        }
        // Focal Landmark Obelisk / Clock-Pillar anchoring the Node Plaza
        for dz in -1..=1 {
            for dx in -1..=1 {
                put(world, node_cx + dx, node_y + 1, node_cz + dz, &base_pal.dark_stone);
                put(world, node_cx + dx, node_y + 2, node_cz + dz, &base_pal.base_stone);
            }
        }
        let trim_wall = wall_for(&base_pal.trim);
        for ly in 3..=15 {
            put(world, node_cx, node_y + ly, node_cz, if ly <= 9 { &base_pal.pillar } else { &trim_wall });
        }
        put(world, node_cx, node_y + 16, node_cz, &base_pal.ridge);
        put(world, node_cx, node_y + 17, node_cz, "lightning_rod");
        lynch_node_landmark = Some(json!({
            "node_plaza_center": [node_cx, node_y, node_cz],
            "node_radius": pr,
            "landmark_top_y": node_y + 17,
            "sequence": "narrow_street_path -> curved_edge -> node_plaza -> focal_landmark"
        }));
    }

    json!({
        "kind": "urban_parcel_fabric",
        "style": style,
        "seed": seed,
        "road_length_blocks": road_len,
        "parcels_built": parcels_built,
        "alleys_carved": alleys_carved,
        "party_wall_shared": true,
        "settlement_layout": settlement_layout,
        "lynch_node_landmark": lynch_node_landmark,
        "sample_parcels": parcel_records.into_iter().take(12).collect::<Vec<_>>()
    })
}

// ============================================================================
// Pillar 4: Macro/Meso Large-Building Architectural Auditor (`audit_macro`)
// ============================================================================

/// Fast quantitative Macro/Meso architectural quality auditor for medium-to-massive buildings!
/// Checks:
/// 1. Relief-to-Width Ratio (`relief_depth / facade_width >= 3.5%` on >= 32-wide walls)
/// 2. Vertical Tripartite Hierarchy (Base 20% / Shaft 60% / Crown 20% contrast)
/// 3. Bay Repetition Monotony (catches robotic 2..4-block tile loops repeating >= 7x!)
/// 4. Fifth Facade Roof Richness (elevation tiers & material diversity from above)
/// 5. Void Ratio, Skyline Complexity & CIELAB Figure-Ground ΔE contrast against terrain!
pub fn run_macro_audit(world: &World, args: &Value) -> Result<Value, String> {
    let q = crate::text_vision::resolve_query_bounds(world, args)?;
    let [qx0, qy0, qz0, qx1, qy1, qz1] = q;

    // Auto-stride for huge bounds so audit runs in < 50ms even on 256x256 megastructures!
    let span_x = (qx1 - qx0 + 1).max(1);
    let span_z = (qz1 - qz0 + 1).max(1);
    let stride = if span_x.max(span_z) > 160 { 2 } else { 1 };

    // Scan tight occupied bounds & top heightmap
    let (mut ox0, mut oy0, mut oz0) = (i32::MAX, i32::MAX, i32::MAX);
    let (mut ox1, mut oy1, mut oz1) = (i32::MIN, i32::MIN, i32::MIN);
    let mut non_air = 0usize;
    let mut non_terrain_blocks = 0usize;
    let mut bld_rgb_sum = [0.0f64; 3];
    let mut ter_rgb_sum = [0.0f64; 3];
    let mut ter_cnt = 0usize;

    let mut top_y_map: HashMap<(i32, i32), (i32, u16)> = HashMap::new();
    let mut band_mats: [HashMap<u16, usize>; 3] = [HashMap::new(), HashMap::new(), HashMap::new()];
    let mut band_counts: [usize; 3] = [0, 0, 0];

    let mut z = qz0;
    while z <= qz1 {
        let mut x = qx0;
        while x <= qx1 {
            let mut top_here = i32::MIN;
            let mut top_id = 0u16;
            for y in qy0..=qy1 {
                let id = world.get_id(x, y, z);
                if id == 0 {
                    continue;
                }
                let vis = match world.palette.id_to_vis.get(id as usize) {
                    Some(v) => v,
                    None => continue,
                };
                if vis.is_water {
                    continue;
                }
                non_air += 1;
                ox0 = ox0.min(x);
                oy0 = oy0.min(y);
                oz0 = oz0.min(z);
                ox1 = ox1.max(x);
                oy1 = oy1.max(y);
                oz1 = oz1.max(z);
                if y > top_here {
                    top_here = y;
                    top_id = id;
                }
                let b = vis.base_name.as_str();
                if matches!(b, "grass_block" | "dirt" | "coarse_dirt" | "podzol" | "sand" | "red_sand" | "gravel" | "stone" | "deepslate" | "bedrock") {
                    ter_rgb_sum[0] += vis.rgb[0] as f64;
                    ter_rgb_sum[1] += vis.rgb[1] as f64;
                    ter_rgb_sum[2] += vis.rgb[2] as f64;
                    ter_cnt += 1;
                } else {
                    non_terrain_blocks += 1;
                    bld_rgb_sum[0] += vis.rgb[0] as f64;
                    bld_rgb_sum[1] += vis.rgb[1] as f64;
                    bld_rgb_sum[2] += vis.rgb[2] as f64;
                }
            }
            if top_here > i32::MIN {
                top_y_map.insert((x, z), (top_here, top_id));
            }
            x += stride;
        }
        z += stride;
    }

    if non_air == 0 {
        return Err("No non-air blocks found in query bounds for audit_macro".into());
    }

    let w = (ox1 - ox0 + 1).max(1);
    let h = (oy1 - oy0 + 1).max(1);
    let d = (oz1 - oz0 + 1).max(1);

    // 1. Vertical Tripartite Analysis (Base 20% / Shaft 60% / Crown 20%)
    let y_base_end = oy0 + ((h as f32 * 0.22).round() as i32).max(2);
    let y_shaft_end = oy0 + ((h as f32 * 0.80).round() as i32).max(y_base_end + 2);
    let mut z2 = oz0;
    while z2 <= oz1 {
        let mut x2 = ox0;
        while x2 <= ox1 {
            for y in oy0..=oy1 {
                let id = world.get_id(x2, y, z2);
                if id == 0 {
                    continue;
                }
                let band = if y < y_base_end { 0 } else if y < y_shaft_end { 1 } else { 2 };
                *band_mats[band].entry(id).or_insert(0) += 1;
                band_counts[band] += 1;
            }
            x2 += stride;
        }
        z2 += stride;
    }

    let top_set = |m: &HashMap<u16, usize>| -> HashSet<u16> {
        let mut v: Vec<(u16, usize)> = m.iter().map(|(&k, &c)| (k, c)).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        v.into_iter().take(4).map(|(k, _)| k).collect()
    };
    let s_base = top_set(&band_mats[0]);
    let s_shaft = top_set(&band_mats[1]);
    let s_crown = top_set(&band_mats[2]);
    let jaccard = |a: &HashSet<u16>, b: &HashSet<u16>| -> f32 {
        let uni = a.union(b).count();
        if uni == 0 { 1.0 } else { a.intersection(b).count() as f32 / uni as f32 }
    };
    let sim_bs = jaccard(&s_base, &s_shaft);
    let sim_sc = jaccard(&s_shaft, &s_crown);
    let has_tripartite = h < 18 || sim_bs < 0.85 || sim_sc < 0.85;

    // 2. 4-Facade Relief-to-Width Ratio (v1.0.10 Podium-Aware!) & Bay Repetition Monotony Check
    // Tall monumental podium buildings (e.g. Ming Drum Towers / City Gates / Classical Podium Temples)
    // feature an authentic clean battered masonry base under a richly articulated upper superstructure.
    // Probing BOTH the full wall band AND the upper superstructure band (`y >= oy0 + 34% * h`) prevents
    // false `SHALLOW_MACRO_RELIEF` penalties on 2M-block human masterpieces with monumental brick bases!
    let scan_y0 = oy0 + (h / 8).max(1);
    let scan_y1 = (oy0 + (h * 72) / 100).max(scan_y0 + 2).min(oy1);
    let upper_y0 = oy0 + (h * 34) / 100;
    let upper_y1 = (oy0 + (h * 84) / 100).max(upper_y0 + 2).min(oy1);
    let mut facade_reports: Vec<Value> = Vec::new();
    let mut shallow_facades: Vec<String> = Vec::new();
    let mut monotonous_facades: Vec<String> = Vec::new();

    for &(side_name, along_x, start_outer, dir_in) in &[
        ("north_-z", true, oz0, 1i32),
        ("south_+z", true, oz1, -1i32),
        ("west_-x", false, ox0, 1i32),
        ("east_+x", false, ox1, -1i32),
    ] {
        let f_width = if along_x { w } else { d };
        let max_probe = (if along_x { d } else { w }).min(24);
        let mut depths: Vec<i32> = Vec::new();
        let mut upper_depths: Vec<i32> = Vec::new();
        let mut col_sigs: Vec<u64> = Vec::new();

        let (u0, u1) = if along_x { (ox0, ox1) } else { (oz0, oz1) };
        for u in u0..=u1 {
            let mut col_h: u64 = 1469598103934665603;
            let mut y = scan_y0;
            while y <= scan_y1 {
                let mut found_d = -1i32;
                let mut found_id = 0u16;
                for step in 0..max_probe {
                    let p = start_outer + step * dir_in;
                    let (wx, wz) = if along_x { (u, p) } else { (p, u) };
                    let id = world.get_id(wx, y, wz);
                    if id != 0 {
                        found_d = step;
                        found_id = id;
                        break;
                    }
                }
                if found_d >= 0 {
                    depths.push(found_d);
                }
                col_h ^= ((found_d.max(0) as u64) << 16) ^ (found_id as u64);
                col_h = col_h.wrapping_mul(1099511628211);
                y += 2;
            }
            if h >= 36 {
                let mut yu = upper_y0;
                while yu <= upper_y1 {
                    for step in 0..max_probe {
                        let p = start_outer + step * dir_in;
                        let (wx, wz) = if along_x { (u, p) } else { (p, u) };
                        if world.get_id(wx, yu, wz) != 0 {
                            upper_depths.push(step);
                            break;
                        }
                    }
                    yu += 3;
                }
            }
            col_sigs.push(col_h);
        }

        // Compute 10th-to-90th percentile relief depth span (immune to single outlier spikes!)
        let pct_span = |mut v: Vec<i32>| -> (f32, f32) {
            if v.len() >= 10 {
                v.sort_unstable();
                let p10 = v[v.len() / 10];
                let p90 = v[(v.len() * 90) / 100];
                let sp = (p90 - p10) as f32;
                (sp, (sp / (f_width as f32).max(1.0)) * 100.0)
            } else {
                (0.0, 0.0)
            }
        };
        let (full_sp, full_pct) = pct_span(depths);
        let (up_sp, up_pct) = pct_span(upper_depths);
        let (relief_span, relief_ratio_pct) = if up_sp > full_sp {
            (up_sp, up_pct)
        } else {
            (full_sp, full_pct)
        };

        // Detect longest consecutive periodic repetition of 2..4-block tile slices
        let mut max_repeat_runs = 1usize;
        let mut best_period = 0usize;
        if col_sigs.len() >= 16 {
            for period in 2..=4usize {
                let mut run = 1usize;
                let mut i = period;
                while i < col_sigs.len() {
                    if col_sigs[i] == col_sigs[i - period] {
                        run += 1;
                    } else {
                        let cycles = run / period;
                        if cycles > max_repeat_runs {
                            max_repeat_runs = cycles;
                            best_period = period;
                        }
                        run = 1;
                    }
                    i += 1;
                }
                let cycles = run / period;
                if cycles > max_repeat_runs {
                    max_repeat_runs = cycles;
                    best_period = period;
                }
            }
        }

        let mut flags: Vec<&'static str> = Vec::new();
        if f_width >= 30 && (relief_span < 2.0 || relief_ratio_pct < 3.5) {
            flags.push("SHALLOW_MACRO_RELIEF");
            shallow_facades.push(side_name.to_string());
        }
        if f_width >= 28 && max_repeat_runs >= 7 {
            flags.push("MONOTONOUS_WALL_GRID");
            monotonous_facades.push(side_name.to_string());
        }

        facade_reports.push(json!({
            "side": side_name,
            "width": f_width,
            "relief_span_p90_p10": (relief_span * 10.0).round() / 10.0,
            "relief_to_width_pct": (relief_ratio_pct * 10.0).round() / 10.0,
            "max_identical_tile_repeats": max_repeat_runs,
            "dominant_tile_period": best_period,
            "flags": flags
        }));
    }

    // 3. Fifth Facade (Top-Down Roof) Richness & Skyline Complexity
    let mut top_y_hist: HashMap<i32, usize> = HashMap::new();
    let mut top_mat_set: HashSet<u16> = HashSet::new();
    let roof_y_thresh = oy0 + (h * 45) / 100;
    let mut roof_cells = 0usize;
    for (_xz, &(ty, tid)) in &top_y_map {
        if ty >= roof_y_thresh {
            *top_y_hist.entry(ty).or_insert(0) += 1;
            top_mat_set.insert(tid);
            roof_cells += 1;
        }
    }
    let dominant_plane_pct = if roof_cells > 0 {
        let mx = top_y_hist.values().copied().max().unwrap_or(0);
        ((mx as f64 / roof_cells as f64) * 1000.0).round() / 10.0
    } else {
        100.0
    };
    let distinct_roof_tiers = top_y_hist.len();
    let flat_fifth_facade = roof_cells >= 80 && dominant_plane_pct > 75.0 && distinct_roof_tiers <= 3;

    // 4. Negative-Space Void Ratio inside occupied bbox
    let sampled_vol = ((w / stride).max(1) as f64) * ((d / stride).max(1) as f64) * (h as f64);
    let void_ratio_pct = (((1.0 - (non_air as f64 / sampled_vol.max(1.0))).clamp(0.0, 1.0)) * 1000.0).round() / 10.0;

    // 5. CIELAB Figure-Ground ΔE Color Contrast vs Surrounding Terrain
    let delta_e = if non_terrain_blocks > 0 && ter_cnt > 0 {
        let br = [
            (bld_rgb_sum[0] / (non_terrain_blocks as f64 * 255.0)) as f32,
            (bld_rgb_sum[1] / (non_terrain_blocks as f64 * 255.0)) as f32,
            (bld_rgb_sum[2] / (non_terrain_blocks as f64 * 255.0)) as f32,
        ];
        let tr = [
            (ter_rgb_sum[0] / (ter_cnt as f64 * 255.0)) as f32,
            (ter_rgb_sum[1] / (ter_cnt as f64 * 255.0)) as f32,
            (ter_rgb_sum[2] / (ter_cnt as f64 * 255.0)) as f32,
        ];
        let lb = rgb_to_lab(br);
        let lt = rgb_to_lab(tr);
        let de = ((lb[0] - lt[0]).powi(2) + (lb[1] - lt[1]).powi(2) + (lb[2] - lt[2]).powi(2)).sqrt();
        Some(((de * 10.0).round() / 10.0) as f64)
    } else {
        None
    };

    // Score (0..100) + Actionable Macro Fixes
    let mut score: i32 = 100;
    let mut fixes: Vec<Value> = Vec::new();
    if !shallow_facades.is_empty() {
        score -= (shallow_facades.len() as i32 * 10).min(28);
        fixes.push(json!({
            "severity": "error",
            "code": "SHALLOW_MACRO_RELIEF",
            "detail": format!("Wide facade(s) {:?} have shallow relief (<3.5% of width or <2 blocks) — rebuild with 4..7-block Giant-Order pilasters, recessed arches & projecting cornices", shallow_facades),
            "suggested_tool": "ouranix_build_structure(kind='cga_facade', relief_depth=5)"
        }));
    }
    if !has_tripartite {
        score -= 14;
        fixes.push(json!({
            "severity": "warn",
            "code": "MISSING_TRIPARTITE_HIERARCHY",
            "detail": format!("Tall volume (h={}) lacks distinct Base/Shaft/Crown stratification (base-shaft sim={:.2}, shaft-crown sim={:.2})", h, sim_bs, sim_sc),
            "suggested_tool": "ouranix_build_structure(kind='cga_facade') + ouranix_replace_blocks(macro_painting=true)"
        }));
    }
    if !monotonous_facades.is_empty() {
        score -= (monotonous_facades.len() as i32 * 8).min(20);
        fixes.push(json!({
            "severity": "warn",
            "code": "MONOTONOUS_WALL_GRID",
            "detail": format!("Facade(s) {:?} repeat an identical 2..4-block tile >=7 times in a row — break rhythm with A-B-C-B-A bays, focal portal, or corner pavilions", monotonous_facades),
            "suggested_tool": "ouranix_build_structure(kind='cga_facade', bay_rhythm='abcba')"
        }));
    }
    if flat_fifth_facade {
        score -= 14;
        fixes.push(json!({
            "severity": "warn",
            "code": "FLAT_FIFTH_FACADE",
            "detail": format!("{:.1}% of roof area lies on a single flat plane ({} height tiers) — add multi-wing intersecting pitched/curved roofs, dormers, towers, or stepped roof gardens", dominant_plane_pct, distinct_roof_tiers),
            "suggested_tool": "ouranix_build_structure(kind='multi_wing_roof', dormer_every=10)"
        }));
    }
    if let Some(de) = delta_e {
        if de < 12.0 {
            score -= 8;
            fixes.push(json!({
                "severity": "warn",
                "code": "LOW_FIGURE_GROUND_CONTRAST",
                "detail": format!("Building-vs-terrain CIELAB contrast ΔE={:.1} (<12.0) — silhouette blends into terrain; strengthen contrast or dark cornice trim", de),
                "suggested_tool": "ouranix_replace_blocks(gradient_mode='baked_ao', macro_painting=true)"
            }));
        }
    }
    if void_ratio_pct < 18.0 && w.max(d) >= 24 {
        score -= 8;
        fixes.push(json!({
            "severity": "warn",
            "code": "OVER_SOLID_BLOCK_MASS",
            "detail": format!("Void ratio is only {:.1}% — add open courtyards, recessed loggias, arched porticos, or stepped setbacks for spatial breathing room", void_ratio_pct),
            "suggested_tool": "ouranix_build_structure(kind='macro_massing')"
        }));
    }

    // 6. v1.0.10 Auto-Embedded Airtightness / Leak Audit (`audit_enclosure`)!
    // Prevents any leaky build (roof pinholes, eave-overhang gaps, wall-ceiling slits) from scoring a false S!
    let include_enclosure = args.get("include_enclosure").and_then(|v| v.as_bool()).unwrap_or(true);
    let enclosure_opt = if include_enclosure {
        crate::enclosure::run_enclosure_audit(world, &json!({ "bounds": [ox0, oy0, oz0, ox1, oy1, oz1] })).ok()
    } else {
        None
    };
    if let Some(ref enc) = enclosure_opt {
        let enc_leaks = enc.get("total_leaks").and_then(|v| v.as_u64()).unwrap_or(0) as i32;
        let roof_pin = enc.get("roof_pinhole_leaks").and_then(|v| v.as_u64()).unwrap_or(0);
        let eave_gap = enc.get("eave_overhang_gaps").and_then(|v| v.as_u64()).unwrap_or(0);
        let wall_seam = enc.get("wall_ceiling_seams").and_then(|v| v.as_u64()).unwrap_or(0);
        if roof_pin > 0 || eave_gap > 0 || wall_seam > 0 {
            let pen = (6 + enc_leaks / 12).min(24);
            score -= pen;
            if let Some(efixes) = enc.get("fixes").and_then(|v| v.as_array()) {
                for ef in efixes {
                    fixes.push(ef.clone());
                }
            }
        }
    }

    score = score.clamp(0, 100);
    let grade = match score {
        90..=100 => "S",
        80..=89 => "A",
        65..=79 => "B",
        50..=64 => "C",
        _ => "D",
    };

    Ok(json!({
        "mode": "audit_macro",
        "bounds": [ox0, oy0, oz0, ox1, oy1, oz1],
        "dimensions": [w, h, d],
        "stride": stride,
        "macro_score": score,
        "macro_grade": grade,
        "vertical_tripartite": {
            "passed": has_tripartite,
            "base_shaft_similarity": (sim_bs * 100.0).round() / 100.0,
            "shaft_crown_similarity": (sim_sc * 100.0).round() / 100.0,
            "band_y_splits": [oy0, y_base_end, y_shaft_end, oy1]
        },
        "fifth_facade": {
            "passed": !flat_fifth_facade,
            "dominant_plane_pct": dominant_plane_pct,
            "distinct_roof_tiers": distinct_roof_tiers,
            "roof_material_variety": top_mat_set.len()
        },
        "void_ratio_pct": void_ratio_pct,
        "figure_ground_delta_e": delta_e,
        "macro_facades": facade_reports,
        "enclosure_audit": enclosure_opt,
        "fixes": fixes
    }))
}

// ============================================================================
// Comprehensive Unit Tests for v1.0.9 Macro/Meso Engine & L0.5 Constraints
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn make_sloped_world(slope_per_block: f32) -> World {
        let assets = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        w.reset("test_macro".into(), -16, 255);
        let stone = w.palette.get_or_insert("stone");
        let grass = w.palette.get_or_insert("grass_block");
        for z in -32..=32 {
            for x in -32..=32 {
                let sy = (64.0 + z as f32 * slope_per_block).round() as i32;
                for y in 40..sy {
                    w.set_id(x, y, z, stone);
                }
                w.set_id(x, sy, z, grass);
            }
        }
        w
    }

    #[test]
    fn test_v109_site_constraints_slope_zones_and_grounding() {
        // 1. Flat site (<3%) -> flat_lt3 + on_grade + plinth
        let mut w_flat = make_sloped_world(0.0);
        let c_flat = analyze_site_constraints(&w_flat, -24, -24, 24, 24);
        assert_eq!(c_flat["constraint_set"]["slope_zone"], "flat_lt3");
        assert_eq!(c_flat["constraint_set"]["grounding"], "on_grade");
        let g_flat = build_site_grounding(&mut w_flat, &json!({"x0":-10,"z0":-8,"x1":10,"z1":8,"technique":"auto"}));
        assert_eq!(g_flat["technique"], "plinth");

        // 2. Steep site (~35%) -> steep_25_50 + elevated + drop_floor vaulted undercroft
        let mut w_steep = make_sloped_world(0.35);
        let c_steep = analyze_site_constraints(&w_steep, -24, -24, 24, 24);
        assert_eq!(c_steep["constraint_set"]["slope_zone"], "steep_25_50");
        assert_eq!(c_steep["constraint_set"]["drain_direction"], "N");
        let g_steep = build_site_grounding(&mut w_steep, &json!({"x0":-10,"z0":-8,"x1":10,"z1":8,"technique":"auto","style":"gothic"}));
        assert_eq!(g_steep["technique"], "drop_floor");
        assert!(g_steep["earthwork"]["fill_blocks"].as_u64().unwrap() > 100);

        // 3. Cliff site (~65%) -> cliff_50_100 + stilts
        let mut w_cliff = make_sloped_world(0.65);
        let c_cliff = analyze_site_constraints(&w_cliff, -20, -20, 20, 20);
        assert_eq!(c_cliff["constraint_set"]["slope_zone"], "cliff_50_100");
        let g_cliff = build_site_grounding(&mut w_cliff, &json!({"x0":-8,"z0":-8,"x1":8,"z1":8,"technique":"auto"}));
        assert_eq!(g_cliff["technique"], "stilts");
    }

    #[test]
    fn test_v109_macro_massing_multi_wing_roof_and_macro_audit() {
        let mut w = make_sloped_world(0.0);

        // Build a flat monotonous box first -> macro audit MUST catch SHALLOW_MACRO_RELIEF + FLAT_FIFTH_FACADE + MONOTONOUS_WALL_GRID!
        let brick = w.palette.get_or_insert("stone_bricks");
        let glass = w.palette.get_or_insert("glass");
        for y in 65..=90 {
            for z in -18..=18 {
                for x in -22..=22 {
                    let on_shell = x == -22 || x == 22 || z == -18 || z == 18 || y == 90;
                    if on_shell {
                        let is_win = y < 90 && (y % 4 == 2) && ((x + 100) % 3 == 0);
                        w.set_id(x, y, z, if is_win { glass } else { brick });
                    }
                }
            }
        }
        let bad_audit = run_macro_audit(&w, &json!({"bounds": [-24, 65, -20, 24, 92, 20]})).unwrap();
        let bad_score = bad_audit["macro_score"].as_i64().unwrap();
        let bad_codes: Vec<&str> = bad_audit["fixes"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|f| f["code"].as_str())
            .collect();
        assert!(bad_codes.contains(&"SHALLOW_MACRO_RELIEF"), "Expected SHALLOW_MACRO_RELIEF, got {:?}", bad_codes);
        assert!(bad_codes.contains(&"FLAT_FIFTH_FACADE"), "Expected FLAT_FIFTH_FACADE, got {:?}", bad_codes);
        assert!(bad_score <= 70, "Flat box should score <=70, got {}", bad_score);

        // Now build a true Multi-Wing Meso Macro Complex (Greybox -> Detailed) and verify valley roof + high macro_score!
        let mut w2 = make_sloped_world(0.0);
        let gb = build_macro_massing(&mut w2, &json!({
            "phase": "greybox",
            "style": "gothic",
            "base_y": 65,
            "wings": [
                {"id":"nave","cx":0,"cz":0,"w":42,"d":20,"floors":3,"role":"main","ridge_axis":"x"},
                {"id":"transept","cx":0,"cz":4,"w":18,"d":38,"floors":3,"role":"wing","ridge_axis":"z"},
                {"id":"spire","cx":-20,"cz":-8,"w":12,"d":12,"floors":5,"role":"tower"}
            ]
        }));
        assert_eq!(gb["phase"], "greybox");
        assert_eq!(gb["wings_built"], 3);

        let mut w3 = make_sloped_world(0.0);
        let det = build_macro_massing(&mut w3, &json!({
            "phase": "detailed",
            "style": "gothic",
            "base_y": 65,
            "wings": [
                {"id":"nave","cx":0,"cz":0,"w":42,"d":20,"floors":3,"role":"main","ridge_axis":"x","relief_depth":5},
                {"id":"transept","cx":0,"cz":4,"w":18,"d":38,"floors":3,"role":"wing","ridge_axis":"z","relief_depth":5},
                {"id":"spire","cx":-20,"cz":-8,"w":12,"d":12,"floors":5,"role":"tower"}
            ]
        }));
        assert!(det["unified_roof"]["valley_gutter_cells"].as_u64().unwrap() > 10, "Multi-wing cross roof must compute true valley gutter cells!");

        let good_audit = run_macro_audit(&w3, &json!({"bounds": [-30, 65, -24, 30, 128, 30]})).unwrap();
        let good_score = good_audit["macro_score"].as_i64().unwrap();
        assert!(good_score >= 85, "Meso/Detailed multi-wing complex should score >=85, got {} (audit={})", good_score, good_audit);
    }

    #[test]
    fn test_v109_urban_parcel_fabric_curved_road_and_determinism() {
        let mut w1 = make_sloped_world(0.08);
        let mut w2 = make_sloped_world(0.08);
        let req = json!({
            "style": "medieval_timber",
            "road_points": [[-26, -6], [-8, 0], [10, 8], [26, 4]],
            "road_width": 6,
            "side": "both",
            "seed": 424242
        });
        let r1 = build_urban_parcel_fabric(&mut w1, &req);
        let r2 = build_urban_parcel_fabric(&mut w2, &req);
        assert!(r1["parcels_built"].as_u64().unwrap() >= 6);
        assert_eq!(r1["parcels_built"], r2["parcels_built"]);
        assert_eq!(w1.occupied_bounds(), w2.occupied_bounds());
    }

    #[test]
    fn test_v109_multiscale_camera_and_macro_painting() {
        let mut w = make_sloped_world(0.15);
        build_macro_massing(&mut w, &json!({
            "phase": "detailed",
            "style": "chinese",
            "base_y": 68,
            "wings": [
                {"id": "hall", "cx": 0, "cz": 0, "w": 36, "d": 18, "floors": 2, "role": "main", "ridge_axis": "x"}
            ]
        }));
        // Verify macro_painting low-frequency brush stroke pass
        let (rep, dirty) = crate::ops_geom::op_replace_blocks(&mut w, &json!({
            "bounds": [-24, 64, -14, 24, 96, 14],
            "from": "red_terracotta",
            "to_palette": ["red_nether_bricks", "red_terracotta", "terracotta"],
            "macro_painting": true,
            "only_exposed": true,
            "exclude_gravity": true
        })).unwrap();
        assert!(!dirty.is_empty() || rep.get("blocks_painted").and_then(|v| v.as_u64()).unwrap_or(0) > 0);

        // Verify 4-Scale Multiscale Camera Contact Sheet PNG
        let (png, meta) = crate::raycast::render_multiscale_png(&w, [-24, 62, -16, 24, 98, 16], 50.0, 640, 360, "sunset", "vanilla");
        assert!(png.starts_with(b"\x89PNG"));
        assert_eq!(meta["preset"], "multiscale");
        assert_eq!(meta["scales"].as_object().unwrap().len(), 4);
    }
}
