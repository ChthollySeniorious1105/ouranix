//! Material register classification, tectonic weight, and non-saturating CIELAB coherence evaluation.

use super::{IntentLedger, is_arch_voxel};
use crate::color_gradient::{hue_diff_deg, lab_to_lch, resolve_stop_lab};
use crate::world::World;
use serde_json::{Value, json};
use std::collections::HashMap;

// ============================================================================
// 2. MATERIAL REGISTER CLASSIFICATION & NON-SATURATING COHERENCE AUDIT
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MaterialRegister {
    NaturalMineral,
    NaturalTimber,
    NeutralPlaster,
    RefinedMineralMetal,
    ThematicNetherSculk,
    ThematicEndExotic,
    SyntheticHighChroma,
    OrnateGlazed,
    AnomalousNonArch,
}

impl MaterialRegister {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::NaturalMineral => "natural_mineral",
            Self::NaturalTimber => "natural_timber",
            Self::NeutralPlaster => "neutral_plaster",
            Self::RefinedMineralMetal => "refined_mineral_metal",
            Self::ThematicNetherSculk => "thematic_nether_sculk",
            Self::ThematicEndExotic => "thematic_end_exotic",
            Self::SyntheticHighChroma => "synthetic_high_chroma",
            Self::OrnateGlazed => "ornate_glazed",
            Self::AnomalousNonArch => "anomalous_non_arch",
        }
    }

    pub fn is_natural_or_plaster(&self) -> bool {
        matches!(
            self,
            Self::NaturalMineral
                | Self::NaturalTimber
                | Self::NeutralPlaster
                | Self::RefinedMineralMetal
        )
    }
}

/// Strictly technical, unbuildable, survival-impossible, ore-noise, or hazard blocks that are
/// anomalous in ANY architectural style when placed above world bedrock floor.
pub fn is_strictly_anomalous_block(base_name: &str) -> bool {
    let bn = base_name.strip_prefix("minecraft:").unwrap_or(base_name);
    if matches!(
        bn,
        "bedrock"
            | "barrier"
            | "light"
            | "command_block"
            | "chain_command_block"
            | "repeating_command_block"
            | "structure_block"
            | "structure_void"
            | "jigsaw"
            | "spawner"
            | "trial_spawner"
            | "vault"
            | "tnt"
            | "sponge"
            | "wet_sponge"
            | "slime_block"
            | "honey_block"
            | "raw_iron_block"
            | "raw_copper_block"
            | "raw_gold_block"
            | "end_portal_frame"
            | "dragon_egg"
            | "test_block"
            | "test_instance_block"
    ) {
        return true;
    }
    bn.ends_with("_ore") || bn.starts_with("infested_")
}

/// Thematic Nether / Sculk / Dark-Fantasy blocks: valid inside predominantly Nether/Sculk/Obsidian
/// builds (or when `intent.material_register == "nether_sculk"`), intrusive when dropped into a
/// natural overworld timber/stone/plaster build.
pub fn is_thematic_nether_sculk_block(base_name: &str) -> bool {
    let bn = base_name.strip_prefix("minecraft:").unwrap_or(base_name);
    matches!(
        bn,
        "crying_obsidian"
            | "obsidian"
            | "magma_block"
            | "netherrack"
            | "respawn_anchor"
            | "reinforced_deepslate"
            | "sculk"
            | "sculk_vein"
            | "sculk_catalyst"
            | "sculk_shrieker"
            | "sculk_sensor"
            | "calibrated_sculk_sensor"
            | "soul_sand"
            | "soul_soil"
            | "gilded_blackstone"
    ) || bn.contains("nether_brick")
        || bn.contains("blackstone")
        || bn.contains("basalt")
        || bn.starts_with("crimson_")
        || bn.starts_with("warped_")
}

/// Thematic End-dimension exotic blocks (`end_stone*`, `purpur*`, `chorus*`, `shulker_box`):
/// valid inside End/fantasy-exotic builds (`exotic_share >= 25%` or `intent.material_register="end_exotic"`),
/// intrusive when dropped into a natural overworld stone/timber build.
pub fn is_thematic_end_exotic_block(base_name: &str) -> bool {
    let bn = base_name.strip_prefix("minecraft:").unwrap_or(base_name);
    bn.starts_with("end_stone")
        || bn.starts_with("purpur")
        || bn.starts_with("chorus_")
        || bn.ends_with("shulker_box")
}

/// Tectonic structural weight class (`3` = heavy stone/masonry foundation, `2` = mid timber/mud/metal,
/// `1` = light planks/tiles/glass/slabs) used to check grounded gravity-respecting material hierarchy.
fn tectonic_weight(bn: &str) -> u8 {
    if bn.ends_with("_planks")
        || bn.contains("_tiles")
        || bn.contains("_tile_")
        || bn.contains("glass")
        || bn.ends_with("_carpet")
        || bn.ends_with("_wool")
        || bn.ends_with("_fence")
        || bn.ends_with("_trapdoor")
    {
        return 1;
    }
    if bn.contains("stone")
        || bn.contains("brick")
        || bn.contains("deepslate")
        || bn.contains("blackstone")
        || bn.contains("basalt")
        || bn.contains("granite")
        || bn.contains("andesite")
        || bn.contains("diorite")
        || bn.contains("tuff")
        || bn.contains("quartz")
        || bn.contains("concrete")
        || bn.contains("calcite")
        || bn.contains("obsidian")
        || bn.contains("prismarine")
    {
        return 3;
    }
    2
}

/// Backwards-compatible helper checking strictly technical/unbuildable non-architectural blocks.
pub fn is_anomalous_non_arch_block(base_name: &str) -> bool {
    is_strictly_anomalous_block(base_name)
}

pub fn classify_material_register(base_name: &str, chroma: f32) -> MaterialRegister {
    let bn = base_name.strip_prefix("minecraft:").unwrap_or(base_name);
    if is_strictly_anomalous_block(bn) {
        return MaterialRegister::AnomalousNonArch;
    }
    if is_thematic_nether_sculk_block(bn) {
        return MaterialRegister::ThematicNetherSculk;
    }
    if is_thematic_end_exotic_block(bn) {
        return MaterialRegister::ThematicEndExotic;
    }
    if bn.ends_with("_glazed_terracotta") {
        return MaterialRegister::OrnateGlazed;
    }
    if bn.ends_with("_concrete")
        || bn.ends_with("_concrete_powder")
        || bn.ends_with("_wool")
        || bn.ends_with("_carpet")
    {
        // Low-chroma neutral concrete/wool (`white_concrete`, `light_gray_concrete`, `gray_concrete`,
        // `black_concrete`, `brown_concrete`) function as clean plaster/stucco in traditional & modern builds.
        if chroma > 34.0 {
            return MaterialRegister::SyntheticHighChroma;
        }
        return MaterialRegister::NeutralPlaster;
    }
    if matches!(
        bn,
        "calcite"
            | "bone_block"
            | "snow_block"
            | "smooth_quartz"
            | "quartz_block"
            | "quartz_bricks"
            | "quartz_pillar"
    ) || bn.starts_with("quartz_")
        || bn.starts_with("smooth_quartz")
    {
        return MaterialRegister::NeutralPlaster;
    }
    if [
        "oak",
        "spruce",
        "birch",
        "jungle",
        "acacia",
        "dark_oak",
        "mangrove",
        "cherry",
        "bamboo",
        "pale_oak",
        "wood",
        "log",
        "planks",
        "stripped_",
        "shelf",
        "bookshelf",
        "barrel",
        "lectern",
        "fence",
        "trapdoor",
        "door",
        "sign",
    ]
    .iter()
    .any(|k| bn.contains(k))
    {
        return MaterialRegister::NaturalTimber;
    }
    if [
        "copper",
        "iron",
        "gold",
        "lantern",
        "chain",
        "glass",
        "bars",
        "prismarine",
        "amethyst",
        "purpur",
        "sea_lantern",
        "glowstone",
        "shroomlight",
        "froglight",
        "end_rod",
        "candle",
        "bell",
        "cauldron",
        "resin",
    ]
    .iter()
    .any(|k| bn.contains(k))
    {
        return MaterialRegister::RefinedMineralMetal;
    }
    // Natural baked-earth / Badlands adobe terracotta (`terracotta`, `orange_terracotta`, `red_terracotta`,
    // `yellow_terracotta`, `brown_terracotta`, etc.) stays NaturalMineral; only extreme neon (>62 C*)
    // dyed surfaces behave like SyntheticHighChroma.
    if bn.ends_with("terracotta")
        && !matches!(
            bn,
            "terracotta"
                | "orange_terracotta"
                | "red_terracotta"
                | "yellow_terracotta"
                | "brown_terracotta"
                | "white_terracotta"
                | "light_gray_terracotta"
                | "gray_terracotta"
                | "black_terracotta"
        )
        && chroma > 58.0
    {
        return MaterialRegister::SyntheticHighChroma;
    }
    MaterialRegister::NaturalMineral
}

/// Normalize block variants (prefixes, shape suffixes, and masonry/timber forms) into an objective
/// material family using two-stage stripping so `stone_bricks` / `stone_brick_stairs` / `cobblestone`
/// and `bricks` / `brick_stairs` group together without splitting family counts.
pub fn normalize_material_family(base_name: &str) -> String {
    let mut b = base_name
        .trim()
        .strip_prefix("minecraft:")
        .unwrap_or(base_name.trim())
        .to_string();
    const PREFIXES: &[&str] = &[
        "waxed_",
        "exposed_",
        "weathered_",
        "oxidized_",
        "stripped_",
        "cracked_",
        "mossy_",
        "polished_",
        "chiseled_",
        "smooth_",
        "cut_",
        "infested_",
        "cobbled_",
    ];
    loop {
        let mut changed = false;
        if b == "cobblestone" {
            b = "stone".to_string();
            changed = true;
        } else if let Some(rest) = b.strip_prefix("cobblestone_") {
            b = format!("stone_{rest}");
            changed = true;
        } else {
            for &pre in PREFIXES {
                if let Some(rest) = b.strip_prefix(pre)
                    && !rest.is_empty()
                {
                    b = rest.to_string();
                    changed = true;
                    break;
                }
            }
        }
        if !changed {
            break;
        }
    }
    const SHAPE_SUFFIXES: &[&str] = &[
        "_stained_glass_pane",
        "_stained_glass",
        "_hanging_sign",
        "_pressure_plate",
        "_fence_gate",
        "_trapdoor",
        "_stairs",
        "_slab",
        "_wall",
        "_fence",
        "_door",
        "_button",
        "_sign",
        "_pane",
        "_bars",
        "_grate",
        "_bulb",
    ];
    for &suf in SHAPE_SUFFIXES {
        if let Some(rest) = b.strip_suffix(suf)
            && !rest.is_empty()
        {
            b = rest.to_string();
            break;
        }
    }
    const FORM_SUFFIXES: &[&str] = &[
        "_bricks", "_brick", "_tiles", "_tile", "_planks", "_log", "_wood", "_stem", "_hyphae",
        "_pillar", "_block", "_glass",
    ];
    for &suf in FORM_SUFFIXES {
        if let Some(rest) = b.strip_suffix(suf)
            && !rest.is_empty()
        {
            b = rest.to_string();
            break;
        }
    }
    if b == "bricks" {
        b = "brick".to_string();
    }
    if b.is_empty() {
        base_name.to_string()
    } else {
        b
    }
}

/// Interior props, workstations, soft textiles, and lighting fixtures excluded from structural
/// 16x16 material-family noise counts so richly furnished interiors do not trigger false alerts.
fn is_interior_prop_or_light(bn: &str) -> bool {
    matches!(
        bn,
        "bookshelf"
            | "chiseled_bookshelf"
            | "crafting_table"
            | "lectern"
            | "barrel"
            | "chest"
            | "trapped_chest"
            | "ender_chest"
            | "furnace"
            | "blast_furnace"
            | "smoker"
            | "flower_pot"
            | "jukebox"
            | "loom"
            | "cartography_table"
            | "smithing_table"
            | "fletching_table"
            | "stonecutter"
            | "grindstone"
            | "anvil"
            | "chipped_anvil"
            | "damaged_anvil"
            | "cauldron"
            | "water_cauldron"
            | "enchanting_table"
            | "brewing_stand"
            | "composter"
            | "bell"
            | "decorated_pot"
            | "scaffolding"
            | "armor_stand"
            | "note_block"
            | "cake"
            | "beacon"
            | "lantern"
            | "soul_lantern"
            | "torch"
            | "wall_torch"
            | "soul_torch"
            | "soul_wall_torch"
            | "redstone_torch"
            | "redstone_wall_torch"
            | "glowstone"
            | "sea_lantern"
            | "shroomlight"
            | "redstone_lamp"
            | "ochre_froglight"
            | "verdant_froglight"
            | "pearlescent_froglight"
            | "end_rod"
            | "campfire"
            | "soul_campfire"
            | "jack_o_lantern"
            | "candle"
            | "chain"
            | "iron_chain"
            | "ladder"
            | "lightning_rod"
    ) || bn.ends_with("_carpet")
        || bn.ends_with("_bed")
        || bn.ends_with("_banner")
        || bn.ends_with("_sign")
        || bn.ends_with("_hanging_sign")
        || bn.ends_with("_candle")
        || bn.ends_with("_lantern")
        || bn.ends_with("_shelf")
        || bn.ends_with("_bulb")
        || bn.starts_with("potted_")
}

#[derive(Debug, Clone)]
pub struct MaterialCoherenceReport {
    pub axis_score: f64,
    pub total_material_loss: f64,
    pub chroma_outlier_loss: f64,
    pub register_intrusion_loss: f64,
    pub anomalous_block_loss: f64,
    pub vertical_hierarchy_score: f64,
    pub share_balance_score: f64,
    pub weighted_median_chroma: f64,
    pub mean_lab: [f32; 3],
    pub lightness_range: f64,
    pub dark_value_pct: f64,
    pub mid_value_pct: f64,
    pub light_value_pct: f64,
    pub active_value_tiers: usize,
    pub accent_area_pct: f64,
    pub mean_materials_per_16x16: f64,
    pub max_materials_per_16x16: usize,
    pub mean_families_per_16x16: f64,
    pub max_families_per_16x16: usize,
    pub dominant_register: String,
    pub natural_share: f64,
    pub chroma_outliers: Vec<Value>,
    pub register_intrusions: Vec<Value>,
    pub anomalous_blocks: Vec<Value>,
    pub defects: Vec<Value>,
}

pub fn evaluate_material_coherence(
    world: &World,
    eff_bounds: [i32; 6],
    ground_y: i32,
    arch_counts: &HashMap<String, usize>,
    arch_total: usize,
    material_continuity_pct: f64,
    intent: Option<&IntentLedger>,
) -> MaterialCoherenceReport {
    if arch_total == 0 || arch_counts.is_empty() {
        return MaterialCoherenceReport {
            axis_score: 0.0,
            total_material_loss: 0.0,
            chroma_outlier_loss: 0.0,
            register_intrusion_loss: 0.0,
            anomalous_block_loss: 0.0,
            vertical_hierarchy_score: 0.0,
            share_balance_score: 0.0,
            weighted_median_chroma: 0.0,
            mean_lab: [50.0, 0.0, 0.0],
            lightness_range: 0.0,
            dark_value_pct: 0.0,
            mid_value_pct: 0.0,
            light_value_pct: 0.0,
            active_value_tiers: 0,
            accent_area_pct: 0.0,
            mean_materials_per_16x16: 0.0,
            max_materials_per_16x16: 0,
            mean_families_per_16x16: 0.0,
            max_families_per_16x16: 0,
            dominant_register: "none".to_string(),
            natural_share: 0.0,
            chroma_outliers: Vec::new(),
            register_intrusions: Vec::new(),
            anomalous_blocks: Vec::new(),
            defects: Vec::new(),
        };
    }

    let mut reg_counts: HashMap<MaterialRegister, usize> = HashMap::new();
    let mut chroma_samples: Vec<(f32, usize)> = Vec::new();
    type BlockLabEntry = (String, usize, f64, [f32; 3], [f32; 3], MaterialRegister);
    let mut block_labs: Vec<BlockLabEntry> = Vec::new();
    let mut sum_l = 0.0f64;
    let mut sum_a = 0.0f64;
    let mut sum_b = 0.0f64;
    let mut min_l = 100.0f32;
    let mut max_l = 0.0f32;
    let mut dom_share = 0.0f64;
    let mut dark_voxels = 0usize;
    let mut mid_voxels = 0usize;
    let mut light_voxels = 0usize;
    let mut accent_voxels = 0usize;

    for (bname, &cnt) in arch_counts {
        if cnt == 0 {
            continue;
        }
        let share = cnt as f64 / arch_total as f64;
        dom_share = dom_share.max(share);
        let lab = resolve_stop_lab(world, bname, false)
            .map(|(_, l)| l)
            .unwrap_or([50.0, 0.0, 0.0]);
        let lch = lab_to_lch(lab);
        let reg = classify_material_register(bname, lch[1]);
        *reg_counts.entry(reg).or_insert(0) += cnt;
        chroma_samples.push((lch[1], cnt));
        sum_l += lab[0] as f64 * cnt as f64;
        sum_a += lab[1] as f64 * cnt as f64;
        sum_b += lab[2] as f64 * cnt as f64;
        if lch[0] < 42.0 {
            dark_voxels += cnt;
        } else if lch[0] <= 68.0 {
            mid_voxels += cnt;
        } else {
            light_voxels += cnt;
        }
        // Focal accent share: vivid chroma blocks (C* >= 28; or C* >= 34 for warm natural terracotta/wood)
        let is_vivid_accent = if reg.is_natural_or_plaster() {
            lch[1] >= 34.0
        } else {
            lch[1] >= 28.0
        };
        if is_vivid_accent {
            accent_voxels += cnt;
        }
        if share >= 0.025 {
            min_l = min_l.min(lch[0]);
            max_l = max_l.max(lch[0]);
        }
        block_labs.push((bname.clone(), cnt, share, lab, lch, reg));
    }

    let dark_value_pct = (dark_voxels as f64 / arch_total as f64) * 100.0;
    let mid_value_pct = (mid_voxels as f64 / arch_total as f64) * 100.0;
    let light_value_pct = (light_voxels as f64 / arch_total as f64) * 100.0;
    let active_value_tiers = usize::from(dark_value_pct >= 8.0)
        + usize::from(mid_value_pct >= 8.0)
        + usize::from(light_value_pct >= 8.0);
    let accent_area_pct = (accent_voxels as f64 / arch_total as f64) * 100.0;

    let mean_lab = [
        (sum_l / arch_total as f64) as f32,
        (sum_a / arch_total as f64) as f32,
        (sum_b / arch_total as f64) as f32,
    ];
    let lightness_range = if max_l >= min_l {
        (max_l - min_l) as f64
    } else {
        0.0
    };

    // Weighted median chroma across architectural surface voxels
    chroma_samples.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut acc_c = 0usize;
    let mut weighted_median_chroma = 0.0f64;
    for &(c, cnt) in &chroma_samples {
        acc_c += cnt;
        if acc_c * 2 >= arch_total {
            weighted_median_chroma = c as f64;
            break;
        }
    }

    let natural_voxels: usize = reg_counts
        .iter()
        .filter(|(r, _)| r.is_natural_or_plaster())
        .map(|(_, &c)| c)
        .sum();
    let natural_share = natural_voxels as f64 / arch_total as f64;
    let thematic_dark_voxels: usize = *reg_counts
        .get(&MaterialRegister::ThematicNetherSculk)
        .unwrap_or(&0);
    let thematic_dark_share = thematic_dark_voxels as f64 / arch_total as f64;
    let thematic_end_voxels: usize = *reg_counts
        .get(&MaterialRegister::ThematicEndExotic)
        .unwrap_or(&0);
    let thematic_end_share = thematic_end_voxels as f64 / arch_total as f64;
    let dominant_register = reg_counts
        .iter()
        .max_by_key(|&(_, &c)| c)
        .map(|(r, _)| r.as_str().to_string())
        .unwrap_or_else(|| "natural_mineral".to_string());

    let intent_reg = intent
        .and_then(|i| i.material_register.as_deref())
        .map(|s| s.trim().to_ascii_lowercase());
    let allow_synthetic = matches!(
        intent_reg.as_deref(),
        Some("synthetic_modern") | Some("any")
    );
    let allow_ornate_ceramic =
        allow_synthetic || matches!(intent_reg.as_deref(), Some("ornate_ceramic"));
    let allow_nether_sculk = allow_synthetic
        || matches!(
            intent_reg.as_deref(),
            Some("nether_sculk") | Some("thematic_nether_sculk")
        )
        || thematic_dark_share >= 0.25;
    let allow_end_exotic = allow_synthetic
        || matches!(
            intent_reg.as_deref(),
            Some("end_exotic") | Some("thematic_end_exotic")
        )
        || thematic_end_share >= 0.25;

    // Channel A: Single-Outlier Chroma Intrusion + Multi-Hue Clash (continuous & additive!)
    let mut chroma_outlier_loss = 0.0f64;
    let mut chroma_outliers: Vec<Value> = Vec::new();
    let mut sat_hues: Vec<(f32, f64, String)> = Vec::new();
    let mut high_chroma_share = 0.0f64;

    // Channel B: Material-Register Intrusion (SyntheticHighChroma / OrnateGlazed / out-of-theme NetherSculk)
    let mut register_intrusion_loss = 0.0f64;
    let mut register_intrusions: Vec<Value> = Vec::new();

    // Channel C: Strictly Technical / Survival-Impossible Anomalous Blocks (`bedrock`, `command_block`, ores, tnt)
    // Also scan `ground_y` plinth floor & interior voxels (above world floor `min_y_limit + 4`) so hiding
    // `bedrock` inside a floor or wall core cannot escape detection.
    let mut anomalous_block_loss = 0.0f64;
    let mut anomalous_blocks: Vec<Value> = Vec::new();
    let mut seen_anomalous: HashMap<String, usize> = HashMap::new();

    // Deterministic ordering by descending voxel count
    block_labs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    for (bname, cnt, share, _lab, lch, reg) in &block_labs {
        let chroma = lch[1] as f64;
        let hue = lch[2];
        if *reg == MaterialRegister::AnomalousNonArch {
            *seen_anomalous.entry(bname.clone()).or_insert(0) += *cnt;
            continue;
        }

        if chroma > 40.0 {
            high_chroma_share += *share;
            if *share >= 0.015 {
                sat_hues.push((hue, *share, bname.clone()));
            }
        }

        // Single-outlier chroma intrusion: catches even ONE blinding neon wall (e.g. `lime_concrete`,
        // C*≈78) dropped into a muted/natural build without waiting for a second clashing hue!
        // Restrained accents (<4% glazed tilework) and earthy natural Badlands adobe clays (C*<=54) stay allowed.
        let outlier_min_share = if *reg == MaterialRegister::OrnateGlazed {
            0.04
        } else {
            0.015
        };
        let chroma_thresh = if *reg == MaterialRegister::NaturalMineral {
            55.0
        } else {
            42.0
        };
        if !allow_synthetic
            && !(*reg == MaterialRegister::OrnateGlazed && allow_ornate_ceramic)
            && !(*reg == MaterialRegister::ThematicNetherSculk && allow_nether_sculk)
            && !(*reg == MaterialRegister::ThematicEndExotic && allow_end_exotic)
            && chroma > chroma_thresh
            && *share >= outlier_min_share
            && (chroma - weighted_median_chroma) > 20.0
        {
            let excess_c = (chroma - 36.0).max(0.0);
            let term = (2.8 + (excess_c / 10.0).min(6.5)) * (0.55 + share.sqrt() * 2.0);
            chroma_outlier_loss += term;
            chroma_outliers.push(json!({
                "block": bname,
                "chroma": chroma.round(),
                "median_chroma": weighted_median_chroma.round(),
                "pct": (share * 1000.0).round() / 10.0,
                "loss": (term * 10.0).round() / 10.0,
            }));
        }

        // Cross-register category errors:
        // - Synthetic high-chroma concrete/wool (`share >= 1.2%`) intruding into natural builds
        // - Large-area ornate glazed terracotta (`share >= 4.0%`, permitting restrained Byzantine/Silk Road accents!)
        // - Out-of-theme Nether/Sculk blocks (`magma_block`, `netherrack`, `sculk_shrieker`) intruding into
        //   overworld timber/stone builds (while permitting full Nether/Sculk builds with `thematic_dark_share >= 25%`!)
        let is_intrusion = match *reg {
            MaterialRegister::SyntheticHighChroma => {
                !allow_synthetic && natural_share >= 0.40 && *share >= 0.012
            }
            MaterialRegister::OrnateGlazed => {
                !allow_ornate_ceramic && natural_share >= 0.40 && *share >= 0.04
            }
            MaterialRegister::ThematicEndExotic => {
                !allow_end_exotic && natural_share >= 0.55 && *share >= 0.015
            }
            MaterialRegister::ThematicNetherSculk => {
                !allow_nether_sculk
                    && natural_share >= 0.55
                    && *share >= 0.015
                    && matches!(
                        bname.as_str(),
                        "netherrack"
                            | "magma_block"
                            | "sculk_catalyst"
                            | "sculk_shrieker"
                            | "sculk_sensor"
                            | "calibrated_sculk_sensor"
                            | "respawn_anchor"
                            | "crying_obsidian"
                    )
            }
            _ => false,
        };
        if is_intrusion {
            let base = if *reg == MaterialRegister::OrnateGlazed {
                4.2
            } else {
                3.5
            };
            let term = base + 16.0 * share.sqrt();
            register_intrusion_loss += term;
            register_intrusions.push(json!({
                "block": bname,
                "register": reg.as_str(),
                "dominant_register": dominant_register,
                "pct": (share * 1000.0).round() / 10.0,
                "loss": (term * 10.0).round() / 10.0,
            }));
        }
    }

    // Also scan floor/plinth (`y >= ground_y`, strictly above world bottom `min_y_limit + 4`) and interior
    // within `eff_bounds` for strictly technical/anomalous blocks (`bedrock`, `command_block`, `barrier`, `tnt`)
    // so hiding bedrock in the plinth floor or wall core never escapes detection.
    {
        let [bx0, _by0, bz0, bx1, by1, bz1] = eff_bounds;
        let scan_y0 = ground_y.max(world.min_y_limit + 5);
        let step_a = (((bx1 - bx0 + 1).max(bz1 - bz0 + 1)) / 64).max(1);
        let mut scanned_anomalous: HashMap<String, usize> = HashMap::new();
        let mut sz = bz0;
        while sz <= bz1 {
            let mut sx = bx0;
            while sx <= bx1 {
                for sy in scan_y0..=by1 {
                    let id = world.get_id(sx, sy, sz);
                    if id == 0 {
                        continue;
                    }
                    let bn = world.palette.vis(id).base_name.as_str();
                    if is_strictly_anomalous_block(bn) {
                        *scanned_anomalous.entry(bn.to_string()).or_insert(0) += 1;
                    }
                }
                sx += step_a;
            }
            sz += step_a;
        }
        for (bn, cnt) in scanned_anomalous {
            let entry = seen_anomalous.entry(bn).or_insert(0);
            *entry = (*entry).max(cnt);
        }
    }
    let mut anom_sorted: Vec<(String, usize)> = seen_anomalous.into_iter().collect();
    anom_sorted.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    for (bname, cnt) in anom_sorted {
        let share = (cnt as f64 / arch_total.max(1) as f64).min(1.0);
        let term = 7.0 + 30.0 * share.sqrt() + (cnt as f64).ln_1p() * 1.5;
        anomalous_block_loss += term;
        anomalous_blocks.push(json!({
            "block": bname,
            "count": cnt,
            "pct": (share * 1000.0).round() / 10.0,
            "loss": (term * 10.0).round() / 10.0,
        }));
    }

    // Additive multi-hue clash penalty across pairs of high-chroma blocks (`lime` vs `magenta` -> ~170 deg!)
    let mut max_hue_spread = 0.0f32;
    let mut pair_clash_loss = 0.0f64;
    for i in 0..sat_hues.len() {
        for j in (i + 1)..sat_hues.len() {
            let hd = hue_diff_deg(sat_hues[i].0, sat_hues[j].0);
            max_hue_spread = max_hue_spread.max(hd);
            if hd > 55.0 {
                let min_s = sat_hues[i].1.min(sat_hues[j].1);
                pair_clash_loss += (hd as f64 / 50.0) * (2.5 + 14.0 * min_s.sqrt());
            }
        }
    }
    chroma_outlier_loss += pair_clash_loss;

    // Positive Signal 1: Vertical Tonal & Material Hierarchy (Plinth / Wall-Body / Roof-Crown differentiation)
    let [x0, y0, z0, x1, y1, z1] = eff_bounds;
    let span_y = (y1 - y0 + 1).max(1);
    let band_base_max = y0 + (span_y * 14 / 100).max(1);
    let band_body_max = y0 + (span_y * 46 / 100).max(3);
    let step_xz = (((x1 - x0 + 1).max(z1 - z0 + 1)) / 48).max(1);

    let mut base_cnts: HashMap<String, usize> = HashMap::new();
    let mut plinth_cnts: HashMap<String, usize> = HashMap::new();
    let mut body_cnts: HashMap<String, usize> = HashMap::new();
    let mut crown_cnts: HashMap<String, usize> = HashMap::new();
    let mut band_l_sum = [0.0f64; 3];
    let mut band_n = [0usize; 3];
    type ChunkMatStats = (
        usize,
        std::collections::HashSet<String>,
        std::collections::HashSet<String>,
    );
    let mut chunk_16_mats: HashMap<(i32, i32), ChunkMatStats> = HashMap::new();

    let mut z = z0;
    while z <= z1 {
        let mut x = x0;
        while x <= x1 {
            for y in y0..=y1 {
                let id = world.get_id(x, y, z);
                if !is_arch_voxel(world, x, y, z, id, ground_y) {
                    continue;
                }
                // Track local 16x16 patch material diversity (both raw blocks and structural families)
                let ck = (x.div_euclid(16), z.div_euclid(16));
                let c_entry = chunk_16_mats.entry(ck).or_insert_with(|| {
                    (
                        0,
                        std::collections::HashSet::new(),
                        std::collections::HashSet::new(),
                    )
                });
                c_entry.0 += 1;
                let base_nm = world.palette.vis(id).base_name.as_str();
                c_entry.1.insert(base_nm.to_string());
                if !is_interior_prop_or_light(base_nm) {
                    c_entry.2.insert(normalize_material_family(base_nm));
                }
                // Check exposed
                let exp = world.get_id(x + 1, y, z) == 0
                    || world.get_id(x - 1, y, z) == 0
                    || world.get_id(x, y + 1, z) == 0
                    || world.get_id(x, y - 1, z) == 0
                    || world.get_id(x, y, z + 1) == 0
                    || world.get_id(x, y, z - 1) == 0;
                if !exp {
                    continue;
                }
                let bn = world.palette.vis(id).base_name.as_str();
                if y <= y0 + 1 {
                    *plinth_cnts.entry(bn.to_string()).or_insert(0) += 1;
                }
                let b_idx = if y <= band_base_max {
                    0
                } else if y <= band_body_max {
                    1
                } else {
                    2
                };
                match b_idx {
                    0 => *base_cnts.entry(bn.to_string()).or_insert(0) += 1,
                    1 => *body_cnts.entry(bn.to_string()).or_insert(0) += 1,
                    _ => *crown_cnts.entry(bn.to_string()).or_insert(0) += 1,
                }
                let l_val = resolve_stop_lab(world, bn, false)
                    .map(|(_, l)| l[0] as f64)
                    .unwrap_or(50.0);
                band_l_sum[b_idx] += l_val;
                band_n[b_idx] += 1;
            }
            x += step_xz;
        }
        z += step_xz;
    }

    let dom_plinth = plinth_cnts
        .iter()
        .max_by_key(|&(_, &c)| c)
        .map(|(k, _)| k.as_str());
    let dom_base = base_cnts
        .iter()
        .max_by_key(|&(_, &c)| c)
        .map(|(k, _)| k.as_str());
    let dom_body = body_cnts
        .iter()
        .max_by_key(|&(_, &c)| c)
        .map(|(k, _)| k.as_str());
    let dom_crown = crown_cnts
        .iter()
        .max_by_key(|&(_, &c)| c)
        .map(|(k, _)| k.as_str());
    let mut distinct_pairs = 0.0f64;
    if dom_base.is_some() && dom_body.is_some() && dom_base != dom_body {
        distinct_pairs += 1.0;
    }
    if dom_body.is_some() && dom_crown.is_some() && dom_body != dom_crown {
        distinct_pairs += 1.0;
    }
    if dom_base.is_some() && dom_crown.is_some() && dom_base != dom_crown {
        distinct_pairs += 0.5;
    }
    let material_tripartite = (distinct_pairs / 2.5).clamp(0.0, 1.0);
    let mean_l_band = [
        if band_n[0] > 0 {
            band_l_sum[0] / band_n[0] as f64
        } else {
            50.0
        },
        if band_n[1] > 0 {
            band_l_sum[1] / band_n[1] as f64
        } else {
            50.0
        },
        if band_n[2] > 0 {
            band_l_sum[2] / band_n[2] as f64
        } else {
            50.0
        },
    ];
    let vertical_l_contrast = ((mean_l_band[1] - mean_l_band[2]).abs() / 22.0).clamp(0.0, 1.0)
        * 0.6
        + ((mean_l_band[0] - mean_l_band[1]).abs() / 18.0).clamp(0.0, 1.0) * 0.4;
    // Tectonic gravity-order check: grounded stone/masonry plinth supporting lighter walls & tiles
    // earns full hierarchy credit; upside-down inversions (light wood planks as foundation plinth
    // under heavy stone/brick body & roof) are strictly penalized!
    let plinth_w = dom_plinth.or(dom_base).map(tectonic_weight).unwrap_or(2);
    let body_w = dom_body.map(tectonic_weight).unwrap_or(2);
    let crown_w = dom_crown.map(tectonic_weight).unwrap_or(2);
    let tectonic_inversion = dom_plinth
        .or(dom_base)
        .map(|b| b.ends_with("_planks"))
        .unwrap_or(false)
        && (body_w >= 3 || crown_w >= 3);
    let tectonic_bonus = if plinth_w >= body_w && plinth_w >= 2 {
        0.12
    } else {
        0.0
    };
    let mut vertical_hierarchy_score =
        (material_tripartite * 0.58 + vertical_l_contrast * 0.30 + tectonic_bonus).clamp(0.0, 1.0);
    if tectonic_inversion {
        vertical_hierarchy_score *= 0.38;
    }

    // Positive Signal 2: Material Share Balance + Minimalist-Safe Diversity + Tonal Range + Continuity
    // Minimalist disciplined palettes (4-5 cohesive materials) achieve full diversity credit without
    // incentivizing useless junk-block padding; monotone >62% single-material walls still drop sharply.
    let ideal_dom_cap = if matches!(
        intent_reg.as_deref(),
        Some("neutral_plaster_timber") | Some("synthetic_modern")
    ) {
        0.58
    } else {
        0.52
    };
    let share_balance_score = if dom_share <= ideal_dom_cap {
        (0.78 + 0.22 * (dom_share / 0.38).min(1.0)).clamp(0.0, 1.0)
    } else {
        (1.0 - ((dom_share - ideal_dom_cap) / (0.94 - ideal_dom_cap))).clamp(0.05, 1.0)
    };
    let unique_diversity = ((arch_counts.len().min(5) as f64 - 1.0).max(0.0) / 3.5).clamp(0.0, 1.0);
    let tonal_range_score = (lightness_range / 42.0).clamp(0.0, 1.0);
    let continuity_norm = (material_continuity_pct / 85.0).clamp(0.0, 1.0);

    let positive_mat = share_balance_score * 0.28
        + vertical_hierarchy_score * 0.34
        + unique_diversity * 0.16
        + tonal_range_score * 0.12
        + continuity_norm * 0.10;

    let mut chunk_var_sum = 0usize;
    let mut chunk_fam_sum = 0usize;
    let mut chunk_var_cnt = 0usize;
    let mut max_materials_per_16x16 = 0usize;
    let mut max_families_per_16x16 = 0usize;
    for (vox_cnt, mats, fams) in chunk_16_mats.values() {
        if *vox_cnt >= 24 {
            chunk_var_sum += mats.len();
            chunk_fam_sum += fams.len();
            chunk_var_cnt += 1;
            max_materials_per_16x16 = max_materials_per_16x16.max(mats.len());
            max_families_per_16x16 = max_families_per_16x16.max(fams.len());
        }
    }
    let mean_materials_per_16x16 = if chunk_var_cnt > 0 {
        chunk_var_sum as f64 / chunk_var_cnt as f64
    } else {
        arch_counts.len() as f64
    };
    let mean_families_per_16x16 = if chunk_var_cnt > 0 {
        chunk_fam_sum as f64 / chunk_var_cnt as f64
    } else {
        max_families_per_16x16 as f64
    };
    // Composite local material noise gate (material family count + spatial continuity):
    // - Blocking (`severe_local_noise`): broken spatial continuity (<60%) combined with heavy
    //   16x16 fragmentation (>=12 structural families or >=21 distinct blocks).
    // - Advisory (`advisory_local_noise`): either degraded spatial continuity (<75%) with >=8
    //   structural families (patchwork walls), or extreme structural family clutter (>18 families
    //   with continuity <85%). Cohesive builds with matching stairs/slabs/walls and rich interior
    //   furnishings (>=85% continuity or <=18 structural families) no longer emit false noise!
    let severe_local_noise = arch_total >= 120
        && material_continuity_pct < 60.0
        && (max_families_per_16x16 >= 12 || max_materials_per_16x16 >= 21);
    let advisory_local_noise = arch_total >= 120
        && (severe_local_noise
            || (max_families_per_16x16 >= 8 && material_continuity_pct < 75.0)
            || (max_families_per_16x16 > 18 && material_continuity_pct < 85.0));
    let local_noise_loss = if severe_local_noise {
        ((max_materials_per_16x16.saturating_sub(20)) as f64 * 2.0 + 8.0).min(18.0)
    } else {
        0.0
    };

    let total_material_loss =
        chroma_outlier_loss + register_intrusion_loss + anomalous_block_loss + local_noise_loss;
    let axis_score = (positive_mat - total_material_loss / 45.0).clamp(0.0, 1.0);

    // Structured actionable defects (emitted for genuine material category / anomalous errors)
    let mut defects: Vec<Value> = Vec::new();
    if !anomalous_blocks.is_empty() {
        defects.push(json!({
            "code": "ANOMALOUS_STRUCTURAL_BLOCK",
            "severity": "fixable",
            "blocks": anomalous_blocks,
            "loss": (anomalous_block_loss * 10.0).round() / 10.0,
            "message": format!(
                "Found {} non-architectural / survival-impossible block type(s) (e.g. '{}') placed on elevated architecture. Replace with structural timber, stone, brick, or metal blocks.",
                anomalous_blocks.len(),
                anomalous_blocks[0]["block"].as_str().unwrap_or("bedrock")
            )
        }));
    }
    if !register_intrusions.is_empty() {
        defects.push(json!({
            "code": "MATERIAL_REGISTER_INTRUSION",
            "severity": "fixable",
            "dominant_register": dominant_register,
            "natural_share_pct": (natural_share * 100.0).round(),
            "intrusions": register_intrusions,
            "loss": (register_intrusion_loss * 10.0).round() / 10.0,
            "message": format!(
                "Detected {} synthetic high-chroma / ornate-glazed block type(s) (e.g. '{}') intruding into a predominantly {} build ({:.0}% natural/mineral/timber). Replace with cohesive materials in your chosen register or declare `intent.material_register='synthetic_modern'`.",
                register_intrusions.len(),
                register_intrusions[0]["block"].as_str().unwrap_or("concrete"),
                dominant_register,
                natural_share * 100.0
            )
        }));
    } else if !chroma_outliers.is_empty() && high_chroma_share >= 0.04 {
        defects.push(json!({
            "code": "SINGLE_OUTLIER_CHROMA_CLASH",
            "severity": "fixable",
            "outliers": chroma_outliers,
            "clashing_hues_deg": max_hue_spread.round(),
            "loss": (chroma_outlier_loss * 10.0).round() / 10.0,
            "message": format!(
                "Detected {} isolated high-chroma outlier block(s) (e.g. '{}', C*={:.0} vs build median C*={:.0}). Harmonize using `palette_harmony` or restrict bright accents to <=3% of the facade.",
                chroma_outliers.len(),
                chroma_outliers[0]["block"].as_str().unwrap_or("block"),
                chroma_outliers[0]["chroma"].as_f64().unwrap_or(0.0),
                weighted_median_chroma
            )
        }));
    }

    // Non-blocking Aesthetic Advisories (guide weak & flagship models on value separation, accent budget, and local material discipline)
    if arch_total >= 120 && mid_value_pct >= 86.0 && lightness_range < 18.0 {
        defects.push(json!({
            "code": "COMPRESSED_VALUE_RANGE",
            "severity": "advisory",
            "blocking": false,
            "mid_value_pct": (mid_value_pct * 10.0).round() / 10.0,
            "lightness_range": (lightness_range * 10.0).round() / 10.0,
            "message": format!(
                "{:.1}% of exposed architecture sits in a narrow mid-tone band (L* 42..68, range {:.1} < 18). Separate primary walls, structural trim/roof, and accents by >= 18 L* via `palette_harmony`.",
                mid_value_pct, lightness_range
            )
        }));
    }
    if arch_total >= 120
        && !allow_synthetic
        && accent_area_pct > 12.0
        && register_intrusions.is_empty()
    {
        defects.push(json!({
            "code": "ACCENT_AREA_OVER_BUDGET",
            "severity": "advisory",
            "blocking": false,
            "accent_area_pct": (accent_area_pct * 10.0).round() / 10.0,
            "recommended_max_pct": 8.0,
            "message": format!(
                "High-chroma focal accent blocks occupy {:.1}% of the facade (recommended <= 8-10%). Keep ~90% of area in calmer primary wall & structural tones so focal accents read cleanly.",
                accent_area_pct
            )
        }));
    }
    if advisory_local_noise {
        defects.push(json!({
            "code": "LOCAL_MATERIAL_NOISE",
            "severity": if severe_local_noise { "fixable" } else { "advisory" },
            "blocking": severe_local_noise,
            "max_materials_per_16x16": max_materials_per_16x16,
            "mean_materials_per_16x16": (mean_materials_per_16x16 * 10.0).round() / 10.0,
            "max_families_per_16x16": max_families_per_16x16,
            "mean_families_per_16x16": (mean_families_per_16x16 * 10.0).round() / 10.0,
            "material_continuity_pct": (material_continuity_pct * 10.0).round() / 10.0,
            "message": if severe_local_noise {
                format!(
                    "Severe local material confetti: a 16x16 architectural patch mixes {} structural material families ({} block types) with low spatial continuity ({:.1}% < 60%). Consolidate each architectural zone into cohesive bands instead of random noise.",
                    max_families_per_16x16, max_materials_per_16x16, material_continuity_pct
                )
            } else {
                format!(
                    "A 16x16 architectural patch mixes {} structural material families ({} block types) with {:.1}% spatial continuity. Consider consolidating fragmented facade/trim materials into coherent bands.",
                    max_families_per_16x16, max_materials_per_16x16, material_continuity_pct
                )
            }
        }));
    }

    MaterialCoherenceReport {
        axis_score,
        total_material_loss,
        chroma_outlier_loss,
        register_intrusion_loss,
        anomalous_block_loss,
        vertical_hierarchy_score,
        share_balance_score,
        weighted_median_chroma,
        mean_lab,
        lightness_range,
        dark_value_pct,
        mid_value_pct,
        light_value_pct,
        active_value_tiers,
        accent_area_pct,
        mean_materials_per_16x16,
        max_materials_per_16x16,
        mean_families_per_16x16,
        max_families_per_16x16,
        dominant_register,
        natural_share,
        chroma_outliers,
        register_intrusions,
        anomalous_blocks,
        defects,
    }
}
