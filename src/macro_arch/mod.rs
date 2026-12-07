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
use crate::palette::Palette;
use crate::world::World;
use serde_json::Value;

mod audit;
mod connector;
mod facade;
mod massing;
mod roof;
mod site;
#[cfg(test)]
mod tests;

pub use audit::{
    analyze_cluster_regularity, detect_flat_blank_wall_panels, run_composition_audit,
    run_macro_audit, run_night_lighting_audit,
};
pub use connector::{build_seam_blend, build_site_connector, build_terrain_grade};
pub use facade::build_cga_facade;
pub use massing::{build_macro_massing, build_urban_parcel_fabric};
pub use roof::build_multi_wing_roof;
pub use site::{analyze_site_constraints, build_site_grounding, carve_perimeter_drain, check_drainage_bfs};

// ============================================================================
// Shared JSON, PRNG, Terrain & Style Palette Helpers
// ============================================================================

pub(super) fn j_str<'a>(v: &'a Value, k: &str, def: &'a str) -> &'a str {
    v.get(k)
        .and_then(|x| x.as_str())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or(def)
}

pub(super) fn j_i32(v: &Value, k: &str, def: i32) -> i32 {
    v.get(k).and_then(|x| x.as_i64()).map(|n| n as i32).unwrap_or(def)
}

pub(super) fn j_f32(v: &Value, k: &str, def: f32) -> f32 {
    v.get(k).and_then(|x| x.as_f64()).map(|n| n as f32).unwrap_or(def)
}

pub(super) fn j_bool(v: &Value, k: &str, def: bool) -> bool {
    v.get(k).and_then(|x| x.as_bool()).unwrap_or(def)
}

#[derive(Clone)]
pub(super) struct Rng64(pub(super) u64);

impl Rng64 {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_add(0x9E37_79B9_7F4A_7C15))
    }
    pub(super) fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }
    pub(super) fn range_i32(&mut self, lo: i32, hi: i32) -> i32 {
        if hi <= lo {
            return lo;
        }
        let span = (hi - lo + 1) as u64;
        lo + (self.next_u64() % span) as i32
    }
}

/// Natural solid terrain surface Y at (x, z), skipping leaves/logs/flora/snow/air so trees
/// never distort slope gradients or foundation grounding!
pub(super) fn terrain_ground_y(world: &World, x: i32, z: i32, max_y_hint: Option<i32>) -> Option<(i32, bool)> {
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

pub(super) fn is_foliage_or_decor(base: &str) -> bool {
    base.ends_with("_leaves")
        || base.ends_with("_log")
        || base.ends_with("_wood")
        || (base.contains("grass") && base != "grass_block")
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
pub(super) struct ArchPalette {
    pub(super) base_stone: String,
    pub(super) dark_stone: String,
    pub(super) wall: String,
    pub(super) wall_accent: String,
    pub(super) trim: String,
    pub(super) pillar: String,
    pub(super) arch: String,
    pub(super) glass: String,
    pub(super) window_frame: String,
    pub(super) cornice: String,
    pub(super) roof: String,
    pub(super) ridge: String,
    pub(super) soffit: String,
    pub(super) floor: String,
    pub(super) wood: String,
    pub(super) fence: String,
    pub(super) door: String,
    pub(super) light: String,
    pub(super) awning_a: String,
    pub(super) awning_b: String,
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

pub(super) fn stair_for(base: &str, facing: &str, half: &str) -> String {
    let bare = base.split('[').next().unwrap_or(base).trim_start_matches("minecraft:");
    let st = derive_subblock_name(bare, "_stairs")
        .unwrap_or_else(|| Palette::stair_slab_pair_for_base(bare).0.to_string());
    format!("{}[facing={},half={}]", st, facing, half)
}

pub(super) fn slab_for(base: &str, kind: &str) -> String {
    let bare = base.split('[').next().unwrap_or(base).trim_start_matches("minecraft:");
    let sl = derive_subblock_name(bare, "_slab")
        .unwrap_or_else(|| Palette::stair_slab_pair_for_base(bare).1.to_string());
    format!("{}[type={}]", sl, kind)
}

pub(super) fn wall_for(base: &str) -> String {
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

pub(super) fn put(world: &mut World, x: i32, y: i32, z: i32, spec: &str) {
    if y < world.min_y_limit || y > world.max_y_limit {
        return;
    }
    let id = world.palette.get_or_insert(spec);
    world.set_id(x, y, z, id);
}

pub(super) fn slope_zone_for_pct(pct: f32) -> &'static str {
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

pub(super) fn grounding_for_slope_zone(zone: &str) -> (&'static str, Vec<&'static str>, i32) {
    match zone {
        "flat_lt3" => ("on_grade", vec!["tai"], 2),
        "gentle_3_10" => ("on_grade", vec!["tai", "po", "tuo"], 3),
        "medium_10_25" => ("stepped", vec!["tai", "cuo", "tui", "pa"], 5),
        "steep_25_50" => ("elevated", vec!["diao_layer", "jia", "kua", "tiao"], 6),
        _ => ("elevated", vec!["jia", "tiao", "diao", "kao"], 4),
    }
}

pub(super) fn compass_dir(dx: f64, dz: f64) -> &'static str {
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

