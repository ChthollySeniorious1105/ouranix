//! Signed architectural quality evaluator, Intent Ledger verifier, and pairwise A/B comparator.
//!
//! - **Is / Is not**: Evaluates a built voxel region along BOTH a **positive architectural fitness
//!   gradient** (material coherence, roof silhouette/curvature, eave overhang projection, column
//!   rhythm & bilateral symmetry, 3D massing relief, site integration) AND **continuous,
//!   non-saturating negative losses** (single-outlier chroma intrusion, material-register mismatch,
//!   anomalous non-architectural blocks such as `bedrock`, structural defects, and unfulfilled
//!   intent commitments). It is NOT a subjective "aesthetic taste" oracle; it converts explicit
//!   architectural criteria, declared commitments, and reference targets into reproducible,
//!   perturbation-sensitive numbers.
//! - **Must / Must not**:
//!   - MUST NOT saturate at a flat `100` simply for having zero hard defects ("no bugs != great").
//!   - MUST NOT saturate penalty channels on a single boolean flag: stacking a second or third
//!     category error (e.g., `lime_concrete` -> `+magenta_glazed_terracotta` -> `+bedrock`) MUST
//!     strictly reduce `quality_score` and `craft_score` at every step.
//!   - MUST stay style-neutral when evaluating low-chroma neutral plasters (`white_concrete`,
//!     `light_gray_concrete`, `calcite`, etc.) and allow explicit overrides via `IntentLedger`.
//!   - Read-only evaluation and pairwise `compare_variants` MUST NOT mutate the live `World`.
//! - **Boundaries & caveats**: Geometric axes analyze voxel occupancy inside the detected
//!   architectural bounding box (excluding terrain base, water, and foliage). Very small props
//!   (`< 40` architectural blocks) have limited column/roof signal and use neutral fallbacks.

use crate::color_gradient::{hue_diff_deg, lab_to_lch, resolve_stop_lab};
use crate::palette::BlockShape;
use crate::world::World;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};

fn glob_match(pat: &str, text: &str) -> bool {
    let p = pat.strip_prefix("minecraft:").unwrap_or(pat);
    let t = text.strip_prefix("minecraft:").unwrap_or(text);
    if !p.contains('*') {
        return p == t;
    }
    let parts: Vec<&str> = p.split('*').collect();
    let mut pos = 0usize;
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() {
            continue;
        }
        if i == 0 && !p.starts_with('*') {
            if !t.starts_with(part) {
                return false;
            }
            pos = part.len();
        } else if i == parts.len() - 1 && !p.ends_with('*') {
            if !t[pos..].ends_with(part) {
                return false;
            }
            pos = t.len();
        } else if let Some(idx) = t[pos..].find(part) {
            pos += idx + part.len();
        } else {
            return false;
        }
    }
    true
}

// ============================================================================
// 1. INTENT LEDGER (意图账本) & REFERENCE TARGET PROFILE
// ============================================================================

/// Optional numeric reference target profile ("move closer to reference X").
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ReferenceProfile {
    /// Target average CIELAB `[L*, a*, b*]` of primary architectural surfaces.
    #[serde(default)]
    pub target_mean_lab: Option<[f32; 3]>,
    /// Target lightness spread `max_L - min_L` across exposed architecture.
    #[serde(default)]
    pub target_lightness_range: Option<f64>,
    /// Target mean eave overhang projection depth in blocks (e.g., `2.0`).
    #[serde(default)]
    pub target_overhang_depth: Option<f64>,
    /// Target roof concavity ratio `s_inner / s_outer` (e.g., `1.35` for concave East-Asian eaves).
    #[serde(default)]
    pub target_roof_concavity: Option<f64>,
    /// Target bilateral symmetry score (`0.0..=1.0`).
    #[serde(default)]
    pub target_symmetry: Option<f64>,
}

/// Machine-verifiable architectural commitments declared before or during building.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct IntentLedger {
    /// Optional short label or architectural thesis (recorded verbatim in audit output).
    #[serde(default)]
    pub thesis: Option<String>,
    /// Expected material register: `"natural_timber_mineral"` | `"natural_mineral"` |
    /// `"natural_timber"` | `"neutral_plaster_timber"` | `"synthetic_modern"` | `"any"`.
    #[serde(default)]
    pub material_register: Option<String>,
    /// Optional glob allowlist of architectural blocks (e.g. `["*_mud*", "*spruce*", "*deepslate*"]`).
    #[serde(default)]
    pub allowed_blocks: Vec<String>,
    /// Explicit forbidden block globs (e.g. `["bedrock", "*_concrete", "*glazed_terracotta"]`).
    #[serde(default)]
    pub forbidden_blocks: Vec<String>,
    /// Maximum allowed CIELAB chroma `C*` for major architectural blocks (`share >= 2%`).
    #[serde(default)]
    pub max_chroma: Option<f32>,
    /// Optional anchor Hex color (`#RRGGBB`) or block name that primary surfaces should harmonize around.
    #[serde(default)]
    pub anchor_hex: Option<String>,
    /// Minimum required mean eave overhang depth in blocks (e.g., `1.5` or `2.0`).
    #[serde(default)]
    pub min_eave_overhang: Option<f64>,
    /// Expected roof profile: `"concave"` | `"pitched"` | `"dome"` | `"flat"` | `"crenellated"`.
    #[serde(default)]
    pub roof_profile: Option<String>,
    /// Optional eave silhouette policy: `"overhanging"` | `"flush"` | `"parapet"` | `"crenellated"`.
    /// When set to `"flush"`, `"parapet"`, or `"crenellated"`, shifts overhang weight onto roof/massing.
    #[serde(default)]
    pub eave_style: Option<String>,
    /// Optional biome/environmental context: `"temperate"` (default) | `"arid"` | `"arctic"` |
    /// `"nether"` | `"end"` | `"industrial"` | `"interior"` | `"minimal"`. Non-botanical contexts
    /// exempt the build from forced foliage requirements.
    #[serde(default)]
    pub biome_context: Option<String>,
    /// Whether the building must provide a hollow, exterior-reachable walkable interior cavity
    /// (default `true` for enclosed buildings; set `false` for solid monuments, statues, or bridges).
    #[serde(default)]
    pub require_interior: Option<bool>,
    /// Require strong bilateral axial symmetry (`>= 0.80`).
    #[serde(default)]
    pub axial_symmetry: Option<bool>,
    /// Require direct water contact along/under the building footprint (e.g. waterside pavilion).
    #[serde(default)]
    pub water_contact: Option<bool>,
    /// Minimum skyline height tiers (`>= 2`).
    #[serde(default)]
    pub min_tiers: Option<usize>,
    /// Optional reference target metrics for signed progress measurement.
    #[serde(default)]
    pub reference_profile: Option<ReferenceProfile>,
}

impl IntentLedger {
    pub fn is_empty(&self) -> bool {
        self.material_register.is_none()
            && self.allowed_blocks.is_empty()
            && self.forbidden_blocks.is_empty()
            && self.max_chroma.is_none()
            && self.anchor_hex.is_none()
            && self.min_eave_overhang.is_none()
            && self.roof_profile.is_none()
            && self.eave_style.is_none()
            && self.biome_context.is_none()
            && self.require_interior.is_none()
            && self.axial_symmetry.is_none()
            && self.water_contact.is_none()
            && self.min_tiers.is_none()
            && self.reference_profile.is_none()
    }
}

/// Returns true when the architectural/environmental context naturally lacks lush overworld foliage
/// (arid desert, arctic snow/ice, Nether/End sanctuary, industrial/sci-fi hall, or interior showcase),
/// preventing false-positive `NO_BOTANICAL_LANDSCAPE` penalties or forced tree planting.
pub fn is_non_botanical_context(
    intent: Option<&IntentLedger>,
    dom_ground_block: &str,
    dominant_register: &str,
) -> bool {
    if let Some(ctx) = intent.and_then(|i| i.biome_context.as_deref()) {
        let c = ctx.trim().to_ascii_lowercase();
        if matches!(
            c.as_str(),
            "arid" | "desert" | "arctic" | "snow" | "tundra" | "nether" | "end" | "industrial" | "interior" | "minimal" | "scifi" | "cyberpunk"
        ) {
            return true;
        }
        if matches!(c.as_str(), "temperate" | "garden" | "forest" | "lush" | "tropical") {
            return false;
        }
    }
    if matches!(dominant_register, "thematic_nether_sculk" | "thematic_end_exotic") {
        return true;
    }
    let g = dom_ground_block.strip_prefix("minecraft:").unwrap_or(dom_ground_block);
    matches!(
        g,
        "sand"
            | "red_sand"
            | "sandstone"
            | "red_sandstone"
            | "smooth_sandstone"
            | "terracotta"
            | "red_terracotta"
            | "orange_terracotta"
            | "snow_block"
            | "snow"
            | "ice"
            | "packed_ice"
            | "blue_ice"
            | "netherrack"
            | "blackstone"
            | "basalt"
            | "soul_sand"
            | "soul_soil"
            | "end_stone"
    )
}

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
        "calcite" | "bone_block" | "snow_block" | "smooth_quartz" | "quartz_block" | "quartz_bricks" | "quartz_pillar"
    ) || bn.starts_with("quartz_")
        || bn.starts_with("smooth_quartz")
    {
        return MaterialRegister::NeutralPlaster;
    }
    if [
        "oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry",
        "bamboo", "pale_oak", "wood", "log", "planks", "stripped_",
        "shelf", "bookshelf", "barrel", "lectern", "fence", "trapdoor", "door", "sign",
    ]
    .iter()
    .any(|k| bn.contains(k))
    {
        return MaterialRegister::NaturalTimber;
    }
    if [
        "copper", "iron", "gold", "lantern", "chain", "glass", "bars", "prismarine",
        "amethyst", "purpur", "sea_lantern", "glowstone", "shroomlight", "froglight",
        "end_rod", "candle", "bell", "cauldron", "resin",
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
    pub dominant_register: String,
    pub natural_share: f64,
    pub chroma_outliers: Vec<Value>,
    pub register_intrusions: Vec<Value>,
    pub anomalous_blocks: Vec<Value>,
    pub defects: Vec<Value>,
}

fn is_canopy_leaf_block(bn: &str) -> bool {
    bn.ends_with("_leaves")
        || bn == "nether_wart_block"
        || bn == "warped_wart_block"
        || bn == "azalea"
        || bn == "flowering_azalea"
        || bn == "moss_block"
        || bn == "pink_petals"
        || bn == "spore_blossom"
}

fn is_ground_terrain_mat(bn: &str) -> bool {
    matches!(
        bn,
        "grass_block" | "dirt" | "coarse_dirt" | "rooted_dirt" | "podzol" | "mycelium" | "moss_block" | "sand" | "gravel"
    )
}

/// Returns true when voxel `(x, y, z)` belongs to a botanical tree (leaves, autumn canopy blocks,
/// fallen petal carpets on terrain, or tree trunk/boughs sitting under a leaf canopy) rather than architecture.
pub fn is_botanical_tree_voxel(world: &World, x: i32, y: i32, z: i32, ground_y: i32) -> bool {
    let id = world.get_id(x, y, z);
    if id == 0 {
        return false;
    }
    let vis = world.palette.vis(id);
    let bn = vis.base_name.as_str();
    if is_nature_or_terrain(bn) {
        return true;
    }
    // Fallen petal / autumn leaf litter (`*_carpet` resting directly on natural terrain at ground level)
    if bn.ends_with("_carpet") && y <= ground_y + 2 {
        let below = world.get_id(x, y - 1, z);
        if below != 0 && is_ground_terrain_mat(world.palette.vis(below).base_name.as_str()) {
            return true;
        }
    }
    // Autumn/cherry botanical canopy substitutes (`nether_wart_block`, `warped_wart_block`, colored terracotta/glass)
    // when touching leaves or perched inside a tree canopy (not resting on an architectural wall).
    if matches!(
        bn,
        "nether_wart_block"
            | "warped_wart_block"
            | "red_terracotta"
            | "orange_terracotta"
            | "yellow_terracotta"
            | "pink_terracotta"
    ) {
        for dx in -2..=2 {
            for dy in -1..=2 {
                for dz in -2..=2 {
                    if dx == 0 && dy == 0 && dz == 0 {
                        continue;
                    }
                    let nid = world.get_id(x + dx, y + dy, z + dz);
                    if nid != 0 {
                        let nbn = world.palette.vis(nid).base_name.as_str();
                        if nbn.ends_with("_leaves")
                            || (bn == "nether_wart_block" && nbn.ends_with("_wood"))
                            || (nbn == "nether_wart_block" && bn.ends_with("_terracotta"))
                        {
                            return true;
                        }
                    }
                }
            }
        }
    }
    // Tree trunks, buttress roots, boughs, and twigs (`*_wood`, `*_log`, `*_fence`, `*_slab` in canopy):
    // recognized physically when directly topped by or adjacent to a leaf/wart canopy with no roof masonry above.
    if bn.ends_with("_wood")
        || bn.ends_with("_log")
        || bn.ends_with("_fence")
        || bn.ends_with("_slab")
    {
        let mut saw_canopy = false;
        let mut saw_masonry_above = false;
        for dy in 1..=9 {
            for &(dx, dz) in &[(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                let nid = world.get_id(x + dx, y + dy, z + dz);
                if nid == 0 {
                    continue;
                }
                let nbn = world.palette.vis(nid).base_name.as_str();
                if is_canopy_leaf_block(nbn) {
                    saw_canopy = true;
                } else if dx == 0
                    && dz == 0
                    && (nbn.contains("brick")
                        || nbn.contains("tile")
                        || nbn.contains("stone")
                        || nbn.contains("planks")
                        || nbn.contains("deepslate")
                        || nbn.contains("mud")
                        || nbn.contains("concrete"))
                {
                    saw_masonry_above = true;
                }
            }
        }
        if saw_canopy && !saw_masonry_above {
            return true;
        }
    }
    false
}

fn is_arch_voxel(world: &World, x: i32, y: i32, z: i32, id: u16, ground_y: i32) -> bool {
    if id == 0 || y <= ground_y {
        return false;
    }
    let vis = world.palette.vis(id);
    if vis.is_water || matches!(vis.shape, BlockShape::Fluid { .. }) {
        return false;
    }
    if is_botanical_tree_voxel(world, x, y, z, ground_y) {
        return false;
    }
    true
}

/// 2D principal orientation frame of a building footprint estimated via minimum-area
/// oriented bounding box (works reliably for BOTH rectangles and 45°-rotated squares!).
#[derive(Debug, Clone, Copy)]
struct PrincipalFrame {
    cx: f64,
    cz: f64,
    ux: f64,
    uz: f64,
    vx: f64,
    vz: f64,
    is_orthogonal: bool,
}

fn estimate_principal_frame(cols: &[(i32, i32)]) -> PrincipalFrame {
    if cols.is_empty() {
        return PrincipalFrame {
            cx: 0.0,
            cz: 0.0,
            ux: 1.0,
            uz: 0.0,
            vx: 0.0,
            vz: 1.0,
            is_orthogonal: true,
        };
    }
    let n = cols.len() as f64;
    let cx = cols.iter().map(|&(x, _)| x as f64).sum::<f64>() / n;
    let cz = cols.iter().map(|&(_, z)| z as f64).sum::<f64>() / n;

    // Scan angles 0°..90° in 2.5° increments (includes exact 0°, 22.5°, 30°, 45°, 60°, 67.5°).
    // Give orthogonal (0°) a tiny 3% tie-break preference so axis-aligned boxes stay exact integer.
    let mut best_theta = 0.0f64;
    let mut best_area = f64::MAX;
    for k in 0..36 {
        let theta = (k as f64 * 2.5).to_radians();
        let (st, ct) = theta.sin_cos();
        let (mut u0, mut u1, mut v0, mut v1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for &(x, z) in cols {
            let dx = x as f64 - cx;
            let dz = z as f64 - cz;
            let u = dx * ct + dz * st;
            let v = -dx * st + dz * ct;
            u0 = u0.min(u);
            u1 = u1.max(u);
            v0 = v0.min(v);
            v1 = v1.max(v);
        }
        let raw_area = (u1 - u0 + 1.0) * (v1 - v0 + 1.0);
        let eff_area = if k == 0 { raw_area * 0.97 } else { raw_area };
        if eff_area < best_area {
            best_area = eff_area;
            best_theta = theta;
        }
    }

    let deg = best_theta.to_degrees();
    let is_orthogonal = deg <= 5.5 || (90.0 - deg).abs() <= 5.5;
    if is_orthogonal {
        PrincipalFrame {
            cx,
            cz,
            ux: 1.0,
            uz: 0.0,
            vx: 0.0,
            vz: 1.0,
            is_orthogonal: true,
        }
    } else {
        let (st, ct) = best_theta.sin_cos();
        PrincipalFrame {
            cx,
            cz,
            ux: ct,
            uz: st,
            vx: -st,
            vz: ct,
            is_orthogonal: false,
        }
    }
}

/// Discover all significant 2D connected architectural building components inside `eff_bounds`
/// (area >= 25 cols OR >= 15% of the largest building, capped at top 4) so multi-building
/// compounds evaluate secondary pavilions/wings alongside the primary hall instead of ignoring them.
fn discover_arch_components(world: &World, eff_bounds: [i32; 6], ground_y: i32) -> Vec<([i32; 6], usize)> {
    let [x0, y0, z0, x1, y1, z1] = eff_bounds;
    let span_x = (x1 - x0 + 1).max(1);
    let span_z = (z1 - z0 + 1).max(1);
    let step = ((span_x.max(span_z)) / 96).max(1);

    let mut occ_cols: HashMap<(i32, i32), (i32, i32)> = HashMap::new();
    let mut z = z0;
    while z <= z1 {
        let mut x = x0;
        while x <= x1 {
            let mut cmin = i32::MAX;
            let mut cmax = i32::MIN;
            for y in y0..=y1 {
                let id = world.get_id(x, y, z);
                if is_arch_voxel(world, x, y, z, id, ground_y) {
                    cmin = cmin.min(y);
                    cmax = cmax.max(y);
                }
            }
            if cmin <= cmax {
                occ_cols.insert((x, z), (cmin, cmax));
            }
            x += step;
        }
        z += step;
    }
    if occ_cols.is_empty() {
        return vec![(eff_bounds, 1)];
    }

    let mut visited: HashSet<(i32, i32)> = HashSet::with_capacity(occ_cols.len());
    let mut comps: Vec<Vec<(i32, i32)>> = Vec::new();
    for &start in occ_cols.keys() {
        if !visited.insert(start) {
            continue;
        }
        let mut comp = Vec::new();
        let mut q = VecDeque::new();
        q.push_back(start);
        while let Some((cx, cz)) = q.pop_front() {
            comp.push((cx, cz));
            for dx in [-step, 0, step] {
                for dz in [-step, 0, step] {
                    if dx == 0 && dz == 0 {
                        continue;
                    }
                    let nk = (cx + dx, cz + dz);
                    if occ_cols.contains_key(&nk) && visited.insert(nk) {
                        q.push_back(nk);
                    }
                }
            }
        }
        comps.push(comp);
    }

    comps.sort_by_key(|c| std::cmp::Reverse(c.len()));
    let largest = comps.first().map(|c| c.len()).unwrap_or(0);
    if largest < 12 {
        return vec![(eff_bounds, largest.max(1))];
    }
    let min_keep = (largest * 8 / 100).clamp(9, 20);
    let mut out: Vec<([i32; 6], usize)> = Vec::new();
    for comp in comps.into_iter().take(6) {
        if out.is_empty() || comp.len() >= min_keep {
            let area = comp.len();
            let (mut bx0, mut by0, mut bz0) = (i32::MAX, i32::MAX, i32::MAX);
            let (mut bx1, mut by1, mut bz1) = (i32::MIN, i32::MIN, i32::MIN);
            for (cx, cz) in comp {
                let (cy0, cy1) = occ_cols[&(cx, cz)];
                bx0 = bx0.min(cx);
                bx1 = bx1.max(cx);
                by0 = by0.min(cy0);
                by1 = by1.max(cy1);
                bz0 = bz0.min(cz);
                bz1 = bz1.max(cz);
            }
            out.push(([bx0, by0, bz0, bx1, by1, bz1], area));
        }
    }
    out
}

fn is_nature_or_terrain(bn: &str) -> bool {
    bn.ends_with("_leaves")
        || bn.ends_with("_sapling")
        || bn.ends_with("_tulip")
        || bn.ends_with("_blossom")
        || bn.ends_with("_petals")
        || bn.ends_with("_vines")
        || bn.ends_with("_vines_plant")
        || matches!(
            bn,
            "grass_block"
                | "dirt"
                | "coarse_dirt"
                | "rooted_dirt"
                | "podzol"
                | "mycelium"
                | "sand"
                | "red_sand"
                | "gravel"
                | "clay"
                | "snow"
                | "water"
                | "lava"
                | "ice"
                | "packed_ice"
                | "blue_ice"
                | "moss_block"
                | "moss_carpet"
                | "short_grass"
                | "tall_grass"
                | "fern"
                | "large_fern"
                | "vine"
                | "lily_pad"
                | "seagrass"
                | "tall_seagrass"
                | "kelp"
                | "kelp_plant"
                | "sugar_cane"
                | "bamboo"
                | "azalea"
                | "flowering_azalea"
                | "dandelion"
                | "golden_dandelion"
                | "poppy"
                | "blue_orchid"
                | "allium"
                | "azure_bluet"
                | "oxeye_daisy"
                | "cornflower"
                | "lily_of_the_valley"
                | "sunflower"
                | "lilac"
                | "rose_bush"
                | "peony"
                | "sweet_berry_bush"
                | "big_dripleaf"
                | "small_dripleaf"
                | "spore_blossom"
                | "bush"
                | "firefly_bush"
                | "wildflowers"
                | "leaf_litter"
                | "nether_wart_block"
                | "warped_wart_block"
        )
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
        if share >= 0.025 {
            min_l = min_l.min(lch[0]);
            max_l = max_l.max(lch[0]);
        }
        block_labs.push((bname.clone(), cnt, share, lab, lch, reg));
    }

    let mean_lab = [
        (sum_l / arch_total as f64) as f32,
        (sum_a / arch_total as f64) as f32,
        (sum_b / arch_total as f64) as f32,
    ];
    let lightness_range = if max_l >= min_l { (max_l - min_l) as f64 } else { 0.0 };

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
    let allow_synthetic = matches!(intent_reg.as_deref(), Some("synthetic_modern") | Some("any"));
    let allow_ornate_ceramic = allow_synthetic || matches!(intent_reg.as_deref(), Some("ornate_ceramic"));
    let allow_nether_sculk = allow_synthetic
        || matches!(intent_reg.as_deref(), Some("nether_sculk") | Some("thematic_nether_sculk"))
        || thematic_dark_share >= 0.25;
    let allow_end_exotic = allow_synthetic
        || matches!(intent_reg.as_deref(), Some("end_exotic") | Some("thematic_end_exotic"))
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
        let outlier_min_share = if *reg == MaterialRegister::OrnateGlazed { 0.04 } else { 0.015 };
        let chroma_thresh = if *reg == MaterialRegister::NaturalMineral { 55.0 } else { 42.0 };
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
            MaterialRegister::SyntheticHighChroma => !allow_synthetic && natural_share >= 0.40 && *share >= 0.012,
            MaterialRegister::OrnateGlazed => !allow_ornate_ceramic && natural_share >= 0.40 && *share >= 0.04,
            MaterialRegister::ThematicEndExotic => !allow_end_exotic && natural_share >= 0.55 && *share >= 0.015,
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
            let base = if *reg == MaterialRegister::OrnateGlazed { 4.2 } else { 3.5 };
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

    let mut z = z0;
    while z <= z1 {
        let mut x = x0;
        while x <= x1 {
            for y in y0..=y1 {
                let id = world.get_id(x, y, z);
                if !is_arch_voxel(world, x, y, z, id, ground_y) {
                    continue;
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

    let dom_plinth = plinth_cnts.iter().max_by_key(|&(_, &c)| c).map(|(k, _)| k.as_str());
    let dom_base = base_cnts.iter().max_by_key(|&(_, &c)| c).map(|(k, _)| k.as_str());
    let dom_body = body_cnts.iter().max_by_key(|&(_, &c)| c).map(|(k, _)| k.as_str());
    let dom_crown = crown_cnts.iter().max_by_key(|&(_, &c)| c).map(|(k, _)| k.as_str());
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
        if band_n[0] > 0 { band_l_sum[0] / band_n[0] as f64 } else { 50.0 },
        if band_n[1] > 0 { band_l_sum[1] / band_n[1] as f64 } else { 50.0 },
        if band_n[2] > 0 { band_l_sum[2] / band_n[2] as f64 } else { 50.0 },
    ];
    let vertical_l_contrast = ((mean_l_band[1] - mean_l_band[2]).abs() / 22.0).clamp(0.0, 1.0) * 0.6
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
    let tectonic_bonus = if plinth_w >= body_w && plinth_w >= 2 { 0.12 } else { 0.0 };
    let mut vertical_hierarchy_score = (material_tripartite * 0.58 + vertical_l_contrast * 0.30 + tectonic_bonus)
        .clamp(0.0, 1.0);
    if tectonic_inversion {
        vertical_hierarchy_score *= 0.38;
    }

    // Positive Signal 2: Material Share Balance + Minimalist-Safe Diversity + Tonal Range + Continuity
    // Minimalist disciplined palettes (4-5 cohesive materials) achieve full diversity credit without
    // incentivizing useless junk-block padding; monotone >62% single-material walls still drop sharply.
    let ideal_dom_cap = if matches!(intent_reg.as_deref(), Some("neutral_plaster_timber") | Some("synthetic_modern")) {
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

    let total_material_loss = chroma_outlier_loss + register_intrusion_loss + anomalous_block_loss;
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
        dominant_register,
        natural_share,
        chroma_outliers,
        register_intrusions,
        anomalous_blocks,
        defects,
    }
}

// ============================================================================
// 3. ROOF SILHOUETTE & CURVATURE (`举折`) SENSITIVITY EVALUATOR
// ============================================================================

#[derive(Debug, Clone)]
pub struct RoofSilhouetteReport {
    pub axis_score: f64,
    pub roof_cols: usize,
    pub rise_blocks: f64,
    pub concavity_ratio: f64,
    pub reversal_rate: f64,
    pub kink_energy: f64,
    pub roof_symmetry: f64,
    pub subblock_ratio: f64,
    pub detected_profile: String,
}

fn subvoxel_top_offset(shape: BlockShape, _spec: &str) -> f64 {
    match shape {
        BlockShape::SlabBottom => 0.5,
        BlockShape::SlabTop => 1.0,
        BlockShape::Stair { top, .. } => if top { 1.0 } else { 0.75 },
        BlockShape::Trapdoor { top, .. } => if top { 1.0 } else { 0.18 },
        BlockShape::Carpet | BlockShape::PressurePlate => 0.18,
        BlockShape::WallPost | BlockShape::FencePost | BlockShape::FenceGate { .. } => 0.85,
        _ => 1.0,
    }
}

pub fn evaluate_roof_silhouette(
    world: &World,
    eff_bounds: [i32; 6],
    ground_y: i32,
    intent: Option<&IntentLedger>,
) -> RoofSilhouetteReport {
    let [x0, y0, z0, x1, y1, z1] = eff_bounds;
    let span_x = (x1 - x0 + 1).max(1);
    let span_y = (y1 - y0 + 1).max(1);
    let span_z = (z1 - z0 + 1).max(1);
    if span_y < 3 || span_x < 3 || span_z < 3 {
        return RoofSilhouetteReport {
            axis_score: 0.4,
            roof_cols: 0,
            rise_blocks: 0.0,
            concavity_ratio: 1.0,
            reversal_rate: 0.0,
            kink_energy: 0.0,
            roof_symmetry: 1.0,
            subblock_ratio: 0.0,
            detected_profile: "flat".to_string(),
        };
    }

    let roof_band_y = y0 + (span_y * 42 / 100).max(2);
    let step = ((span_x.max(span_z)) / 96).max(1);

    // Heightfield of upper roof band: (x, z) -> (effective_top_y, is_subblock)
    let mut hmap: HashMap<(i32, i32), (f64, bool)> = HashMap::new();
    let mut sub_cnt = 0usize;
    let mut h_min = f64::MAX;
    let mut h_max = f64::MIN;

    let mut z = z0;
    while z <= z1 {
        let mut x = x0;
        while x <= x1 {
            for y in (roof_band_y..=y1).rev() {
                let id = world.get_id(x, y, z);
                if !is_arch_voxel(world, x, y, z, id, ground_y) {
                    continue;
                }
                let vis = world.palette.vis(id);
                let top = y as f64 + subvoxel_top_offset(vis.shape, &vis.full_spec);
                let is_sub = vis.shape != BlockShape::FullCube;
                if is_sub {
                    sub_cnt += 1;
                }
                h_min = h_min.min(top);
                h_max = h_max.max(top);
                hmap.insert((x, z), (top, is_sub));
                break;
            }
            x += step;
        }
        z += step;
    }

    let roof_cols = hmap.len();
    if roof_cols < 12 {
        return RoofSilhouetteReport {
            axis_score: 0.35,
            roof_cols,
            rise_blocks: 0.0,
            concavity_ratio: 1.0,
            reversal_rate: 0.0,
            kink_energy: 0.0,
            roof_symmetry: 1.0,
            subblock_ratio: 0.0,
            detected_profile: "flat".to_string(),
        };
    }

    // Multi-source BFS inward distance from outer roof perimeter
    let mut dist: HashMap<(i32, i32), i32> = HashMap::with_capacity(roof_cols);
    let mut q: VecDeque<(i32, i32)> = VecDeque::new();
    for &(x, z) in hmap.keys() {
        let is_edge = !hmap.contains_key(&(x + step, z))
            || !hmap.contains_key(&(x - step, z))
            || !hmap.contains_key(&(x, z + step))
            || !hmap.contains_key(&(x, z - step));
        if is_edge {
            dist.insert((x, z), 0);
            q.push_back((x, z));
        }
    }
    let mut max_d = 0i32;
    while let Some((x, z)) = q.pop_front() {
        let d = dist[&(x, z)];
        max_d = max_d.max(d);
        for (dx, dz) in [(step, 0), (-step, 0), (0, step), (0, -step)] {
            let nk = (x + dx, z + dz);
            if hmap.contains_key(&nk) && !dist.contains_key(&nk) {
                dist.insert(nk, d + 1);
                q.push_back(nk);
            }
        }
    }

    // Compute per-ring mean height to measure rise and concave/convex profile (`举折`)
    let mut ring_sum: Vec<f64> = vec![0.0; (max_d + 1) as usize];
    let mut ring_cnt: Vec<usize> = vec![0; (max_d + 1) as usize];
    for (&pos, &(h, _)) in &hmap {
        if let Some(&d) = dist.get(&pos) {
            let idx = d as usize;
            ring_sum[idx] += h;
            ring_cnt[idx] += 1;
        }
    }
    let ring_mean: Vec<f64> = ring_sum
        .iter()
        .zip(ring_cnt.iter())
        .map(|(&s, &c)| if c > 0 { s / c as f64 } else { h_min })
        .collect();

    let rise_blocks = if !ring_mean.is_empty() {
        (ring_mean[ring_mean.len() - 1] - ring_mean[0]).max(h_max - h_min)
    } else {
        (h_max - h_min).max(0.0)
    };

    // Concavity ratio: inner-half slope vs outer-half slope
    let mut concavity_ratio = 1.0f64;
    let mut s_outer = 0.0f64;
    let mut s_inner = 0.0f64;
    if ring_mean.len() >= 3 {
        let mid = ring_mean.len() / 2;
        let last = ring_mean.len() - 1;
        s_outer = (ring_mean[mid] - ring_mean[0]) / (mid as f64).max(1.0);
        s_inner = (ring_mean[last] - ring_mean[mid]) / ((last - mid) as f64).max(1.0);
        if s_outer.abs() > 0.05 {
            concavity_ratio = (s_inner / s_outer).clamp(0.1, 4.0);
        } else if s_inner > 0.15 {
            concavity_ratio = 2.0;
        }
    }

    // Measure inward monotonicity reversals and off-ridge discrete 2nd-derivative kink energy
    let mut inward_edges = 0usize;
    let mut reversals = 0usize;
    let mut lap_sum = 0.0f64;
    let mut lap_cnt = 0usize;

    for (&(x, z), &(h, _)) in &hmap {
        let d = dist.get(&(x, z)).copied().unwrap_or(0);
        // Check inward step monotonicity (moving toward ridge should not drop!)
        for (dx, dz) in [(step, 0), (-step, 0), (0, step), (0, -step)] {
            let nk = (x + dx, z + dz);
            if let (Some(&nd), Some(&(nh, _))) = (dist.get(&nk), hmap.get(&nk))
                && nd == d + 1
            {
                inward_edges += 1;
                if nh < h - 0.20 {
                    reversals += 1;
                }
            }
        }
        // Check 1D second-difference kinks along X and Z (skipping true ridge crests where both neighbors are lower)
        for (dx, dz) in [(step, 0), (0, step)] {
            if let (Some(&(hp, _)), Some(&(hn, _))) = (
                hmap.get(&(x - dx, z - dz)),
                hmap.get(&(x + dx, z + dz)),
            ) {
                let is_ridge_peak = h > hp + 0.15 && h > hn + 0.15;
                if !is_ridge_peak {
                    let lap = (hp - 2.0 * h + hn).abs();
                    // Smooth curved slopes naturally have small |d²h| <= 0.5; larger jumps are kinks
                    lap_sum += (lap - 0.35).max(0.0);
                    lap_cnt += 1;
                }
            }
        }
    }

    let reversal_rate = if inward_edges > 0 {
        reversals as f64 / inward_edges as f64
    } else {
        0.0
    };
    let kink_energy = if lap_cnt > 0 {
        lap_sum / lap_cnt as f64
    } else {
        0.0
    };

    // Bilateral heightfield reflection symmetry in the roof's principal orientation frame
    // (exact integer X/Z mirror when orthogonal; PCA/OBB `(u, v)` mirror for 22.5°/30°/45° rotated builds!).
    let roof_coords: Vec<(i32, i32)> = hmap.keys().copied().collect();
    let frame = estimate_principal_frame(&roof_coords);
    let roof_symmetry = if frame.is_orthogonal {
        let (mut rx0, mut rx1, mut rz0, mut rz1) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
        for &(x, z) in hmap.keys() {
            rx0 = rx0.min(x);
            rx1 = rx1.max(x);
            rz0 = rz0.min(z);
            rz1 = rz1.max(z);
        }
        let sum_rx = rx0 + rx1;
        let sum_rz = rz0 + rz1;
        let mut diff_x_sum = 0.0f64;
        let mut diff_z_sum = 0.0f64;
        for (&(x, z), &(h, _)) in &hmap {
            let hx = hmap.get(&(sum_rx - x, z)).map(|v| v.0).unwrap_or(h - 2.5);
            let hz = hmap.get(&(x, sum_rz - z)).map(|v| v.0).unwrap_or(h - 2.5);
            diff_x_sum += (h - hx).abs().min(3.0);
            diff_z_sum += (h - hz).abs().min(3.0);
        }
        let sym_x = 1.0 - (diff_x_sum / roof_cols as f64 / 1.8).clamp(0.0, 1.0);
        let sym_z = 1.0 - (diff_z_sum / roof_cols as f64 / 1.8).clamp(0.0, 1.0);
        sym_x.max(sym_z) * 0.60 + sym_x.min(sym_z) * 0.40
    } else {
        let mut diff_u_sum = 0.0f64;
        let mut diff_v_sum = 0.0f64;
        let sample_near = |tx: f64, tz: f64, ref_h: f64| -> f64 {
            let ix = tx.round() as i32;
            let iz = tz.round() as i32;
            let mut best = 2.5f64;
            for dx in -step..=step {
                for dz in -step..=step {
                    if let Some(&(mh, _)) = hmap.get(&(ix + dx, iz + dz)) {
                        best = best.min((ref_h - mh).abs());
                    }
                }
            }
            best.min(3.0)
        };
        for (&(x, z), &(h, _)) in &hmap {
            let dx = x as f64 - frame.cx;
            let dz = z as f64 - frame.cz;
            let u = dx * frame.ux + dz * frame.uz;
            let v = dx * frame.vx + dz * frame.vz;
            // Mirror across v-axis (-u, v) and across u-axis (u, -v)
            let mx1 = frame.cx + (-u) * frame.ux + v * frame.vx;
            let mz1 = frame.cz + (-u) * frame.uz + v * frame.vz;
            let mx2 = frame.cx + u * frame.ux + (-v) * frame.vx;
            let mz2 = frame.cz + u * frame.uz + (-v) * frame.vz;
            diff_u_sum += sample_near(mx1, mz1, h);
            diff_v_sum += sample_near(mx2, mz2, h);
        }
        let sym_u = 1.0 - (diff_u_sum / roof_cols as f64 / 1.8).clamp(0.0, 1.0);
        let sym_v = 1.0 - (diff_v_sum / roof_cols as f64 / 1.8).clamp(0.0, 1.0);
        sym_u.max(sym_v) * 0.60 + sym_u.min(sym_v) * 0.40
    };

    // Detect deliberate modern/brutalist flat-roof parapet coping or multi-level stepped terraces
    // (distinguishes articulated modern architecture from bare unarticulated box tops AND prevents
    // 2-story stepped flat terraces from being misclassified as pitched/concave roofs!).
    let mut edge_h_sum = 0.0f64;
    let mut edge_n = 0usize;
    let mut inner_h_sum = 0.0f64;
    let mut inner_n = 0usize;
    let mut parapet_rim_hits = 0usize;
    let mut terrace_bins: HashMap<i32, usize> = HashMap::new();
    let mut adj_pairs = 0usize;
    let mut gradual_slope_pairs = 0usize;
    let mut flush_or_coping_pairs = 0usize;
    for (&(x, z), &(h, _)) in &hmap {
        let d = dist.get(&(x, z)).copied().unwrap_or(0);
        if d == 0 {
            edge_h_sum += h;
            edge_n += 1;
            let raised_over_inner = [(step, 0), (-step, 0), (0, step), (0, -step)]
                .iter()
                .any(|&(dx, dz)| {
                    let nk = (x + dx, z + dz);
                    dist.get(&nk).copied().unwrap_or(0) == 1
                        && hmap
                            .get(&nk)
                            .map(|&(nh, _)| h - nh >= 0.35 && h - nh <= 1.6)
                            .unwrap_or(false)
                });
            if raised_over_inner {
                parapet_rim_hits += 1;
            }
        } else {
            inner_h_sum += h;
            inner_n += 1;
        }
        *terrace_bins.entry(h.floor() as i32).or_insert(0) += 1;
        for (dx, dz) in [(step, 0), (0, step)] {
            if let Some(&(nh, _)) = hmap.get(&(x + dx, z + dz)) {
                adj_pairs += 1;
                let dh = (h - nh).abs();
                if dh <= 0.55 {
                    flush_or_coping_pairs += 1;
                } else if dh <= 1.65 {
                    gradual_slope_pairs += 1;
                }
            }
        }
    }
    let edge_mean = if edge_n > 0 { edge_h_sum / edge_n as f64 } else { h_min };
    let inner_mean = if inner_n > 0 { inner_h_sum / inner_n as f64 } else { edge_mean };
    let parapet_rim_ratio = if edge_n > 0 { parapet_rim_hits as f64 / edge_n as f64 } else { 0.0 };
    let has_parapet = edge_n >= 8 && inner_n >= 8 && ((edge_mean - inner_mean) >= 0.35 || parapet_rim_ratio >= 0.45);
    let sig_plateaus = terrace_bins.values().filter(|&&c| c * 100 >= roof_cols * 14).count();
    let gradual_slope_frac = if adj_pairs > 0 {
        gradual_slope_pairs as f64 / adj_pairs as f64
    } else {
        0.0
    };
    let flush_frac = if adj_pairs > 0 {
        flush_or_coping_pairs as f64 / adj_pairs as f64
    } else {
        1.0
    };
    let is_stepped_flat_terrace = sig_plateaus >= 2 && gradual_slope_frac <= 0.14 && flush_frac >= 0.78;
    let parapet_articulation: f64 = (if has_parapet { 0.65_f64 } else { 0.0_f64 }
        + if sig_plateaus >= 2 { 0.35_f64 } else { 0.0_f64 })
        .clamp(0.0, 1.0);

    // Detect crenellated fortress battlements (alternating merlons & crenels along outer perimeter rim)
    // AND multi-tier lower eaves (`重檐`) when `span_y >= 12` so lower roof skirts aren't Z-buffer occluded.
    let mut edge_step_pairs = 0usize;
    let mut merlon_alt_pairs = 0usize;
    for (&(x, z), &(h, _)) in &hmap {
        if dist.get(&(x, z)).copied().unwrap_or(0) != 0 {
            continue;
        }
        for (dx, dz) in [(step, 0), (0, step)] {
            let nk = (x + dx, z + dz);
            if dist.get(&nk).copied().unwrap_or(99) == 0
                && let Some(&(nh, _)) = hmap.get(&nk)
            {
                edge_step_pairs += 1;
                if (h - nh).abs() >= 0.45 && (h - nh).abs() <= 1.6 {
                    merlon_alt_pairs += 1;
                }
            }
        }
    }
    let merlon_alt_ratio = if edge_step_pairs > 0 {
        merlon_alt_pairs as f64 / edge_step_pairs as f64
    } else {
        0.0
    };
    let has_crenellations = edge_step_pairs >= 10 && merlon_alt_ratio >= 0.35 && (h_max - h_min) <= 3.5;

    let mut lower_tier_sub = 0usize;
    let mut lower_tier_tot = 0usize;
    if span_y >= 12 {
        let lt_y0 = y0 + 3;
        let lt_y1 = y0 + (span_y * 62 / 100);
        let mut lz = z0;
        while lz <= z1 {
            let mut lx = x0;
            while lx <= x1 {
                if let Some(&(top_h, _)) = hmap.get(&(lx, lz)) {
                    for y in lt_y0..=lt_y1 {
                        if (y as f64) + 2.5 >= top_h {
                            break;
                        }
                        let id = world.get_id(lx, y, lz);
                        if !is_arch_voxel(world, lx, y, lz, id, ground_y) {
                            continue;
                        }
                        // Lower-tier eave edge: open air below and laterally exposed outside
                        let open_below = !is_arch_voxel(world, lx, y - 1, lz, world.get_id(lx, y - 1, lz), ground_y);
                        let open_above = !is_arch_voxel(world, lx, y + 1, lz, world.get_id(lx, y + 1, lz), ground_y);
                        if open_below && open_above {
                            lower_tier_tot += 1;
                            if world.palette.vis(id).shape != BlockShape::FullCube {
                                lower_tier_sub += 1;
                            }
                        }
                    }
                }
                lx += step;
            }
            lz += step;
        }
    }
    let effective_sub_ratio = if lower_tier_tot >= 8 {
        ((sub_cnt + lower_tier_sub) as f64 / (roof_cols + lower_tier_tot) as f64).clamp(0.0, 1.0)
    } else {
        sub_cnt as f64 / roof_cols as f64
    };
    let subblock_ratio = effective_sub_ratio;
    let intent_flat = intent
        .and_then(|i| i.roof_profile.as_deref())
        .map(|s| s.eq_ignore_ascii_case("flat") || s.eq_ignore_ascii_case("crenellated"))
        .unwrap_or(false)
        || intent
            .and_then(|i| i.eave_style.as_deref())
            .map(|s| s.eq_ignore_ascii_case("crenellated") || s.eq_ignore_ascii_case("parapet"))
            .unwrap_or(false);

    let detected_profile = if has_crenellations {
        "crenellated"
    } else if rise_blocks < 1.2 || is_stepped_flat_terrace || (has_parapet && (h_max - h_min) <= 2.5) {
        "flat"
    } else if s_inner > s_outer * 1.06 && s_inner > 0.20 {
        "concave"
    } else if s_outer > s_inner * 1.25 && s_outer > 0.25 {
        "dome"
    } else {
        "pitched"
    }
    .to_string();

    let raw_smoothness = (1.0 - reversal_rate * 2.4 - kink_energy * 0.65).clamp(0.0, 1.0);
    let refinement_score = (subblock_ratio / 0.55).clamp(0.0, 1.0);

    let axis_score = if detected_profile == "crenellated" {
        // Medieval fortress battlements / castle keep crenellated wallwalk
        let cren_art = (0.55 + (merlon_alt_ratio * 0.45).min(0.45)).clamp(0.0, 1.0);
        (cren_art * 0.48 + roof_symmetry * 0.28 + refinement_score * 0.14 + flush_frac * 0.10).clamp(0.0, 1.0)
    } else if detected_profile == "flat" && (intent_flat || parapet_articulation >= 0.50) {
        // Deliberate articulated modern/brutalist/desert flat roof (parapet coping or stepped terraces,
        // or explicitly declared `intent.roof_profile="flat"`): score cleanliness & articulation without demanding pitch!
        let flat_clean = (flush_frac * 0.75 + (1.0 - gradual_slope_frac * 2.5).clamp(0.0, 1.0) * 0.25).clamp(0.0, 1.0);
        let intent_bonus = if intent_flat { 0.18 } else { 0.0 };
        (parapet_articulation * 0.44
            + flat_clean * 0.26
            + roof_symmetry * 0.14
            + refinement_score * 0.16
            + intent_bonus)
            .clamp(0.0, 1.0)
    } else {
        let rise_score = (rise_blocks / 4.5).clamp(0.0, 1.0);
        let profile_score = match detected_profile.as_str() {
            "concave" => {
                let bonus = ((concavity_ratio - 1.0).clamp(0.0, 0.8) / 0.8) * 0.25;
                (0.75 + bonus).clamp(0.0, 1.0)
            }
            "dome" => 0.84,
            "pitched" => 0.72,
            _ => 0.10 + parapet_articulation * 0.30,
        };
        // Smoothness rewards pitched/curved slopes rather than giving free points to a bare flat box top
        let smoothness_score = raw_smoothness * (0.20 + 0.80 * rise_score);
        let sym_weighted = roof_symmetry * (0.35 + 0.65 * rise_score);
        (rise_score * 0.22
            + profile_score * 0.28
            + smoothness_score * 0.26
            + sym_weighted * 0.14
            + refinement_score * 0.10)
            .clamp(0.0, 1.0)
    };

    RoofSilhouetteReport {
        axis_score,
        roof_cols,
        rise_blocks,
        concavity_ratio,
        reversal_rate,
        kink_energy,
        roof_symmetry,
        subblock_ratio,
        detected_profile,
    }
}

// ============================================================================
// 4. EAVE OVERHANG PROJECTION DEPTH EVALUATOR (`檐口出檐`)
// ============================================================================

#[derive(Debug, Clone)]
pub struct EaveOverhangReport {
    pub axis_score: f64,
    pub overhang_cols: usize,
    pub roof_cols: usize,
    pub wall_cols: usize,
    pub mean_projection_depth: f64,
    pub p90_projection_depth: f64,
    pub overhang_area_ratio: f64,
    pub perimeter_shelter_ratio: f64,
}

pub fn evaluate_eave_overhang(
    world: &World,
    eff_bounds: [i32; 6],
    ground_y: i32,
) -> EaveOverhangReport {
    let [x0, y0, z0, x1, y1, z1] = eff_bounds;
    let span_x = (x1 - x0 + 1).max(1);
    let span_y = (y1 - y0 + 1).max(1);
    let span_z = (z1 - z0 + 1).max(1);
    if span_y < 4 {
        return EaveOverhangReport {
            axis_score: 0.0,
            overhang_cols: 0,
            roof_cols: 0,
            wall_cols: 0,
            mean_projection_depth: 0.0,
            p90_projection_depth: 0.0,
            overhang_area_ratio: 0.0,
            perimeter_shelter_ratio: 0.0,
        };
    }

    // Physically locate the eave-line elevation `eave_y` (mode of lowest overhanging architectural voxels
    // sitting >= 3 blocks above base over open air/water) so flattening a roof never shifts the wall/roof cut!
    let step = ((span_x.max(span_z)) / 96).max(1);
    let mut overhang_ys: HashMap<i32, usize> = HashMap::new();
    let mut z = z0;
    while z <= z1 {
        let mut x = x0;
        while x <= x1 {
            for y in (y0 + 3)..=y1 {
                let id = world.get_id(x, y, z);
                if !is_arch_voxel(world, x, y, z, id, ground_y) {
                    continue;
                }
                // Check if this column has open air/water beneath it down to `y0 + 1` (exterior eave!)
                let mut open_below = true;
                for by in (y0 + 1)..y {
                    if is_arch_voxel(world, x, by, z, world.get_id(x, by, z), ground_y) {
                        open_below = false;
                        break;
                    }
                }
                if open_below {
                    *overhang_ys.entry(y).or_insert(0) += 1;
                    break;
                }
            }
            x += step;
        }
        z += step;
    }

    let wall_y0 = (y0 + 1).min(y1);
    let eave_y = overhang_ys
        .iter()
        .max_by_key(|&(&y, &cnt)| (cnt, -y))
        .map(|(&y, _)| y)
        .unwrap_or_else(|| (y0 + (span_y * 46 / 100).max(3)).min(y1));
    let wall_y1 = (eave_y - 1).max(wall_y0);
    let roof_y0 = eave_y;

    let mut wall_set: HashSet<(i32, i32)> = HashSet::new();
    let mut roof_set: HashSet<(i32, i32)> = HashSet::new();

    let is_wall_bearing = |id: u16| -> bool {
        let shape = world.palette.vis(id).shape;
        !matches!(
            shape,
            BlockShape::Lantern { .. }
                | BlockShape::ChainRod { .. }
                | BlockShape::EndRod { .. }
                | BlockShape::Torch
                | BlockShape::WallTorch { .. }
                | BlockShape::HangingSign { .. }
                | BlockShape::Sign { .. }
                | BlockShape::Banner { .. }
                | BlockShape::Bell
                | BlockShape::Carpet
                | BlockShape::PressurePlate
        )
    };

    // A column belongs to the load-bearing wall footprint (`wall_set`) only when it occupies the
    // lower/mid wall zone or has >= 2 stacked bearing voxels (preventing a 1-block overhanging eave
    // slab at `y = eave_y - 1` from being mistaken for a wall when an outer brim sits 1 block higher!).
    let lower_wall_y1 = (wall_y0 + ((wall_y1 - wall_y0) * 75 / 100)).max(wall_y0 + 1).min(wall_y1);
    let mut z = z0;
    while z <= z1 {
        let mut x = x0;
        while x <= x1 {
            let mut bearing_cnt = 0usize;
            let mut has_lower = false;
            for y in wall_y0..=wall_y1 {
                let id = world.get_id(x, y, z);
                if is_arch_voxel(world, x, y, z, id, ground_y) && is_wall_bearing(id) {
                    bearing_cnt += 1;
                    if y <= lower_wall_y1 {
                        has_lower = true;
                    }
                }
            }
            if has_lower || bearing_cnt >= 2 {
                wall_set.insert((x, z));
            }
            let mut has_r = false;
            for y in roof_y0..=y1 {
                if is_arch_voxel(world, x, y, z, world.get_id(x, y, z), ground_y) {
                    has_r = true;
                    break;
                }
            }
            if has_r {
                roof_set.insert((x, z));
            }
            x += step;
        }
        z += step;
    }

    if wall_set.is_empty() || roof_set.is_empty() {
        return EaveOverhangReport {
            axis_score: 0.0,
            overhang_cols: 0,
            roof_cols: roof_set.len(),
            wall_cols: wall_set.len(),
            mean_projection_depth: 0.0,
            p90_projection_depth: 0.0,
            overhang_area_ratio: 0.0,
            perimeter_shelter_ratio: 0.0,
        };
    }

    // Fill interior enclosed floor area into `wall_core` so hollow interior rooms under a roof
    // (even with an open south doorway/veranda) are NEVER miscounted as exterior overhanging eaves!
    let mut wall_core = wall_set.clone();
    let mut z_in = z0;
    while z_in <= z1 {
        let mut x_in = x0;
        while x_in <= x1 {
            if !wall_core.contains(&(x_in, z_in)) && roof_set.contains(&(x_in, z_in)) {
                let mut bounded_rays = 0u8;
                if (x_in + step..=x1).step_by(step as usize).any(|rx| wall_set.contains(&(rx, z_in))) {
                    bounded_rays += 1;
                }
                if (x0..x_in).rev().step_by(step as usize).any(|rx| wall_set.contains(&(rx, z_in))) {
                    bounded_rays += 1;
                }
                if (z_in + step..=z1).step_by(step as usize).any(|rz| wall_set.contains(&(x_in, rz))) {
                    bounded_rays += 1;
                }
                if (z0..z_in).rev().step_by(step as usize).any(|rz| wall_set.contains(&(x_in, rz))) {
                    bounded_rays += 1;
                }
                if bounded_rays >= 3 {
                    wall_core.insert((x_in, z_in));
                }
            }
            x_in += step;
        }
        z_in += step;
    }

    // Multi-source BFS outward from `wall_core` to measure exact Chebyshev exterior projection distance
    let mut w_dist: HashMap<(i32, i32), i32> = HashMap::new();
    let mut q: VecDeque<(i32, i32)> = VecDeque::new();
    for &pos in &wall_core {
        w_dist.insert(pos, 0);
        q.push_back(pos);
    }
    while let Some((x, z)) = q.pop_front() {
        let d = w_dist[&(x, z)];
        if d >= 8 {
            continue;
        }
        for dx in [-step, 0, step] {
            for dz in [-step, 0, step] {
                if dx == 0 && dz == 0 {
                    continue;
                }
                let nk = (x + dx, z + dz);
                if roof_set.contains(&nk) && !w_dist.contains_key(&nk) {
                    w_dist.insert(nk, d + 1);
                    q.push_back(nk);
                }
            }
        }
    }

    let mut proj_depths: Vec<f64> = Vec::new();
    let mut overhang_set: HashSet<(i32, i32)> = HashSet::new();
    for &pos in &roof_set {
        if !wall_core.contains(&pos)
            && let Some(&d) = w_dist.get(&pos)
            && d > 0
        {
            overhang_set.insert(pos);
            proj_depths.push(d as f64 * step as f64);
        }
    }

    // Perimeter shelter coverage: fraction of wall_core exterior boundary columns adjacent to an overhang column
    let mut wall_perim = 0usize;
    let mut sheltered_perim = 0usize;
    for &(wx, wz) in &wall_core {
        let is_perim = !wall_core.contains(&(wx + step, wz))
            || !wall_core.contains(&(wx - step, wz))
            || !wall_core.contains(&(wx, wz + step))
            || !wall_core.contains(&(wx, wz - step));
        if is_perim {
            wall_perim += 1;
            let sheltered = [(step, 0), (-step, 0), (0, step), (0, -step)]
                .iter()
                .any(|&(dx, dz)| overhang_set.contains(&(wx + dx, wz + dz)));
            if sheltered {
                sheltered_perim += 1;
            }
        }
    }

    let overhang_cols = proj_depths.len();
    proj_depths.sort_by(|a, b| a.total_cmp(b));
    let mean_projection_depth = if overhang_cols > 0 {
        proj_depths.iter().sum::<f64>() / overhang_cols as f64
    } else {
        0.0
    };
    let p90_projection_depth = if overhang_cols > 0 {
        proj_depths[(overhang_cols * 90 / 100).min(overhang_cols - 1)]
    } else {
        0.0
    };
    let overhang_area_ratio = overhang_cols as f64 / roof_set.len().max(1) as f64;
    let perimeter_shelter_ratio = if wall_perim > 0 {
        sheltered_perim as f64 / wall_perim as f64
    } else {
        0.0
    };

    // Peaked proportion curve (anti-Goodhart):
    // - Rewards crisp 1.5..2.3-block architectural overhangs (`2-block eave` > `1-block retracted`).
    // - Decays steeply when an absurdly wide unsupported "sombrero pancake brim" (>2.4 mean proj, >3.2 p90,
    //   or >56% overhang area ratio / >130% of wall core area) is slapped onto a wall box!
    let depth_mean_score = if mean_projection_depth <= 2.3 {
        (mean_projection_depth / 1.9).clamp(0.0, 1.0)
    } else {
        (1.0 - (mean_projection_depth - 2.3) / 1.6).clamp(0.08, 1.0)
    };
    let depth_p90_score = if p90_projection_depth <= 3.0 {
        (p90_projection_depth / 2.2).clamp(0.0, 1.0)
    } else {
        (1.0 - (p90_projection_depth - 3.0) / 2.2).clamp(0.05, 1.0)
    };
    let area_score = if overhang_area_ratio <= 0.56 {
        (overhang_area_ratio / 0.46).clamp(0.0, 1.0)
    } else {
        (1.0 - (overhang_area_ratio - 0.56) / 0.24).clamp(0.05, 1.0)
    };
    let brim_bloat_ratio = overhang_cols as f64 / wall_core.len().max(1) as f64;
    let bloat_penalty = if brim_bloat_ratio > 1.25 {
        ((brim_bloat_ratio - 1.25) * 0.35).clamp(0.0, 0.65)
    } else {
        0.0
    };
    let depth_term = depth_mean_score * 0.42 + depth_p90_score * 0.24;
    let area_term = area_score * 0.22;
    let shelter_term = perimeter_shelter_ratio * 0.12;
    let axis_score = (depth_term + area_term + shelter_term - bloat_penalty).clamp(0.0, 1.0);

    EaveOverhangReport {
        axis_score,
        overhang_cols,
        roof_cols: roof_set.len(),
        wall_cols: wall_set.len(),
        mean_projection_depth,
        p90_projection_depth,
        overhang_area_ratio,
        perimeter_shelter_ratio,
    }
}

// ============================================================================
// 5. STRUCTURAL COLUMN RHYTHM, SYMMETRY & LOAD-PATH EVALUATOR (`柱网对称与韵律`)
// ============================================================================

#[derive(Debug, Clone)]
pub struct RhythmSymmetryReport {
    pub axis_score: f64,
    pub detected_columns: usize,
    pub column_symmetry: f64,
    pub grid_alignment: f64,
    pub bay_regularity: f64,
    pub load_path_alignment: f64,
    pub mass_symmetry: f64,
}

fn is_structural_post_material(bn: &str) -> bool {
    bn.ends_with("_log")
        || bn.ends_with("_wood")
        || bn.ends_with("_pillar")
        || bn.ends_with("_wall")
        || bn.ends_with("_fence")
        || bn.starts_with("stripped_")
        || bn.contains("bamboo_block")
}

fn is_masonry_pier_material(bn: &str) -> bool {
    bn.contains("stone")
        || bn.contains("brick")
        || bn.contains("deepslate")
        || bn.contains("quartz")
        || bn.contains("terracotta")
        || bn.contains("concrete")
        || bn.contains("basalt")
        || bn.contains("blackstone")
        || bn.contains("tuff")
}

pub fn evaluate_rhythm_symmetry(
    world: &World,
    eff_bounds: [i32; 6],
    ground_y: i32,
    intent: Option<&IntentLedger>,
) -> RhythmSymmetryReport {
    let [x0, y0, z0, x1, y1, z1] = eff_bounds;
    let span_x = (x1 - x0 + 1).max(1);
    let span_y = (y1 - y0 + 1).max(1);
    let span_z = (z1 - z0 + 1).max(1);
    if span_y < 4 || span_x < 4 || span_z < 4 {
        return RhythmSymmetryReport {
            axis_score: 0.5,
            detected_columns: 0,
            column_symmetry: 0.5,
            grid_alignment: 0.5,
            bay_regularity: 0.5,
            load_path_alignment: 1.0,
            mass_symmetry: 0.5,
        };
    }

    let wall_y0 = y0;
    let wall_y1 = (y0 + (span_y * 58 / 100).max(3)).min(y1);
    let step = if span_x.max(span_z) > 96 { 2 } else { 1 };

    // 1. Detect structural vertical columns & protruding masonry piers `(x, z) -> (bot_y, top_y, is_fence_like)`
    let mut raw_columns: HashMap<(i32, i32), (i32, i32, bool)> = HashMap::new();
    let mut wall_occ: HashSet<(i32, i32, i32)> = HashSet::new();
    let mut wall_cols_2d: HashSet<(i32, i32)> = HashSet::new();

    let mut z = z0;
    while z <= z1 {
        let mut x = x0;
        while x <= x1 {
            let mut run_len = 0i32;
            let mut run_start = 0i32;
            let mut run_fence = false;
            let mut best_run = (0i32, 0i32, 0i32, false);
            for y in wall_y0..=wall_y1 {
                let id = world.get_id(x, y, z);
                if is_arch_voxel(world, x, y, z, id, ground_y) {
                    wall_occ.insert((x, y, z));
                    wall_cols_2d.insert((x, z));
                    let vis = world.palette.vis(id);
                    let bn = vis.base_name.as_str();
                    let is_post_mat = is_structural_post_material(bn);
                    let is_fence_like = matches!(vis.shape, BlockShape::FencePost | BlockShape::WallPost);
                    let horiz_nb = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                        .iter()
                        .filter(|&&(dx, dz)| is_arch_voxel(world, x + dx, y, z + dz, world.get_id(x + dx, y, z + dz), ground_y))
                        .count();
                    let same_mat_horiz_nb = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                        .iter()
                        .filter(|&&(dx, dz)| {
                            let nid = world.get_id(x + dx, y, z + dz);
                            nid != 0 && world.palette.vis(nid).base_name.as_str() == bn
                        })
                        .count();
                    // Recognize:
                    //  (a) Explicit timber/pillar/post material (not a continuous horizontal slab/wall interior)
                    //  (b) Free-standing slender post (`horiz_nb <= 1`)
                    //  (c) Protruding masonry pier (`horiz_nb <= 1`) OR flush contrasting structural pier/pilaster
                    //      embedded between glazing/cladding panels (`same_mat_horiz_nb == 0 && horiz_nb <= 2`)
                    let is_masonry_pier = vis.shape == BlockShape::FullCube
                        && is_masonry_pier_material(bn)
                        && (horiz_nb <= 1 || (same_mat_horiz_nb == 0 && horiz_nb <= 2));
                    if (is_post_mat && horiz_nb <= 3) || horiz_nb == 0 || is_masonry_pier {
                        if run_len == 0 {
                            run_start = y;
                            run_fence = is_fence_like;
                        }
                        run_len += 1;
                        if run_len > best_run.0 {
                            best_run = (run_len, run_start, y, run_fence);
                        }
                    } else {
                        run_len = 0;
                    }
                } else {
                    run_len = 0;
                }
            }
            if best_run.0 >= 3 {
                raw_columns.insert((x, z), (best_run.1, best_run.2, best_run.3));
            }
            x += step;
        }
        z += step;
    }

    // Filter out Goodhart "unloaded decorative fence-spike spam" AND fake outer "fence-cage + 1D top rail"
    // exploits! A fence/wall post only counts as a load-bearing column when it supports a real 2D roof/deck
    // canopy (overhead bearing block having BOTH an X-axis and a Z-axis architectural neighbor, not a thin
    // 1-block-wide floating rail!). Solid timber/masonry piers still qualify normally.
    let mut columns: HashMap<(i32, i32), (i32, i32)> = HashMap::new();
    let mut unloaded_spam_posts = 0usize;
    let mut load_ok = 0usize;

    for (&(x, z), &(bot_y, top_y, is_fence_like)) in &raw_columns {
        let bot_supported = world.get_id(x, bot_y - 1, z) != 0 || bot_y <= ground_y + 1;
        let top_supported = if is_fence_like {
            (1..=2).any(|dy| {
                let oy = top_y + dy;
                let oid = world.get_id(x, oy, z);
                if !is_arch_voxel(world, x, oy, z, oid, ground_y) {
                    return false;
                }
                let oshape = world.palette.vis(oid).shape;
                if matches!(oshape, BlockShape::FencePost | BlockShape::WallPost) {
                    return false;
                }
                // Verify genuine story-level 2D canopy/roof load above (reaches story eave/ceiling OR
                // carries upper roof/floor mass on top of the beam, AND spans both X and Z — rejecting
                // mid-wall fake fence cages capped with a 1-block floating plank strip!)
                let carries_roof_or_story = oy >= wall_y1 - 1
                    || is_arch_voxel(world, x, oy + 1, z, world.get_id(x, oy + 1, z), ground_y);
                carries_roof_or_story
                    && (0..=1).any(|ry| {
                        let cy = oy + ry;
                        let has_x = is_arch_voxel(world, x + 1, cy, z, world.get_id(x + 1, cy, z), ground_y)
                            || is_arch_voxel(world, x - 1, cy, z, world.get_id(x - 1, cy, z), ground_y);
                        let has_z = is_arch_voxel(world, x, cy, z + 1, world.get_id(x, cy, z + 1), ground_y)
                            || is_arch_voxel(world, x, cy, z - 1, world.get_id(x, cy, z - 1), ground_y);
                        has_x && has_z
                    })
            })
        } else {
            (1..=2).any(|dy| is_arch_voxel(world, x, top_y + dy, z, world.get_id(x, top_y + dy, z), ground_y))
        };
        if is_fence_like && !top_supported {
            unloaded_spam_posts += 1;
            continue;
        }
        if bot_supported && top_supported {
            load_ok += 1;
        }
        columns.insert((x, z), (bot_y, top_y));
    }

    let wall_coords: Vec<(i32, i32)> = wall_cols_2d.iter().copied().collect();
    let frame = estimate_principal_frame(&wall_coords);

    // Wall-zone voxel bilateral symmetry (exact integer when orthogonal; PCA/OBB frame when rotated!)
    let mass_symmetry = if !wall_occ.is_empty() {
        if frame.is_orthogonal {
            let sum_x = x0 + x1;
            let sum_z = z0 + z1;
            let mut match_x = 0usize;
            let mut match_z = 0usize;
            for &(x, y, z) in &wall_occ {
                if wall_occ.contains(&(sum_x - x, y, z)) {
                    match_x += 1;
                }
                if wall_occ.contains(&(x, y, sum_z - z)) {
                    match_z += 1;
                }
            }
            let sx = match_x as f64 / wall_occ.len() as f64;
            let sz = match_z as f64 / wall_occ.len() as f64;
            sx.max(sz) * 0.65 + sx.min(sz) * 0.35
        } else {
            let mut match_u = 0usize;
            let mut match_v = 0usize;
            let has_near = |tx: f64, y: i32, tz: f64| -> bool {
                let ix = tx.round() as i32;
                let iz = tz.round() as i32;
                for dx in -step..=step {
                    for dz in -step..=step {
                        if wall_occ.contains(&(ix + dx, y, iz + dz)) {
                            return true;
                        }
                    }
                }
                false
            };
            for &(x, y, z) in &wall_occ {
                let dx = x as f64 - frame.cx;
                let dz = z as f64 - frame.cz;
                let u = dx * frame.ux + dz * frame.uz;
                let v = dx * frame.vx + dz * frame.vz;
                if has_near(frame.cx + (-u) * frame.ux + v * frame.vx, y, frame.cz + (-u) * frame.uz + v * frame.vz) {
                    match_u += 1;
                }
                if has_near(frame.cx + u * frame.ux + (-v) * frame.vx, y, frame.cz + u * frame.uz + (-v) * frame.vz) {
                    match_v += 1;
                }
            }
            let su = match_u as f64 / wall_occ.len() as f64;
            let sv = match_v as f64 / wall_occ.len() as f64;
            su.max(sv) * 0.65 + su.min(sv) * 0.35
        }
    } else {
        0.5
    };

    let intent_asymmetric = intent.and_then(|i| i.axial_symmetry) == Some(false);
    let spam_penalty = if unloaded_spam_posts > 0 {
        let ratio = unloaded_spam_posts as f64 / (columns.len() + unloaded_spam_posts).max(1) as f64;
        (0.08 + ratio * 0.45).clamp(0.0, 0.55)
    } else {
        0.0
    };

    let detected_columns = columns.len();
    if detected_columns < 2 {
        let base_s = if intent_asymmetric {
            0.70
        } else {
            (mass_symmetry * 0.70 + 0.15).clamp(0.0, 1.0)
        };
        return RhythmSymmetryReport {
            axis_score: (base_s - spam_penalty).clamp(0.0, 1.0),
            detected_columns,
            column_symmetry: mass_symmetry,
            grid_alignment: 0.5,
            bay_regularity: 0.5,
            load_path_alignment: if unloaded_spam_posts > 0 { 0.4 } else { 0.8 },
            mass_symmetry,
        };
    }

    let load_path_alignment = (load_ok as f64 / (detected_columns + unloaded_spam_posts) as f64).clamp(0.0, 1.0);

    // 2. Column bilateral symmetry, grid alignment, and bay spacing regularity (orthogonal OR rotated PCA frame!)
    let (column_symmetry, grid_alignment, bay_regularity) = if frame.is_orthogonal {
        let sum_x = x0 + x1;
        let sum_z = z0 + z1;
        let mut c_mx = 0usize;
        let mut c_mz = 0usize;
        let mut by_x: HashMap<i32, Vec<i32>> = HashMap::new();
        let mut by_z: HashMap<i32, Vec<i32>> = HashMap::new();
        for &(x, z) in columns.keys() {
            if columns.contains_key(&(sum_x - x, z)) {
                c_mx += 1;
            }
            if columns.contains_key(&(x, sum_z - z)) {
                c_mz += 1;
            }
            by_x.entry(x).or_default().push(z);
            by_z.entry(z).or_default().push(x);
        }
        let sx = c_mx as f64 / detected_columns as f64;
        let sz = c_mz as f64 / detected_columns as f64;
        let col_sym = sx.max(sz) * 0.55 + sx.min(sz) * 0.45;

        let mut grid_aligned_score = 0.0f64;
        for &(x, z) in columns.keys() {
            let on_x_line = by_x.get(&x).map(|v| v.len() >= 2).unwrap_or(false);
            let on_z_line = by_z.get(&z).map(|v| v.len() >= 2).unwrap_or(false);
            grid_aligned_score += match (on_x_line, on_z_line) {
                (true, true) => 1.0,
                (true, false) | (false, true) => 0.45,
                (false, false) => 0.0,
            };
        }
        let g_align = grid_aligned_score / detected_columns as f64;

        let mut line_regs: Vec<f64> = Vec::new();
        for line in by_x.values().chain(by_z.values()) {
            if line.len() < 3 {
                continue;
            }
            let mut coords = line.clone();
            coords.sort_unstable();
            let gaps: Vec<f64> = coords.windows(2).map(|w| (w[1] - w[0]) as f64).filter(|&g| g > 1.0).collect();
            if gaps.len() >= 2 {
                let mean = gaps.iter().sum::<f64>() / gaps.len() as f64;
                let var = gaps.iter().map(|&g| (g - mean).powi(2)).sum::<f64>() / gaps.len() as f64;
                let cv = var.sqrt() / mean.max(1.0);
                line_regs.push((1.0 - cv * 1.4).clamp(0.0, 1.0));
            }
        }
        let b_reg = if !line_regs.is_empty() {
            line_regs.iter().sum::<f64>() / line_regs.len() as f64
        } else {
            g_align
        };
        (col_sym, g_align, b_reg)
    } else {
        // Rotated principal `(u, v)` frame evaluation for 22.5°/30°/45° oblique structures
        let uv_pts: Vec<(f64, f64)> = columns
            .keys()
            .map(|&(x, z)| {
                let dx = x as f64 - frame.cx;
                let dz = z as f64 - frame.cz;
                (dx * frame.ux + dz * frame.uz, dx * frame.vx + dz * frame.vz)
            })
            .collect();
        let mut c_mu = 0usize;
        let mut c_mv = 0usize;
        let mut by_u: HashMap<i32, Vec<f64>> = HashMap::new();
        let mut by_v: HashMap<i32, Vec<f64>> = HashMap::new();
        for &(u, v) in &uv_pts {
            if uv_pts.iter().any(|&(ou, ov)| (ou + u).abs() <= 1.4 && (ov - v).abs() <= 1.4) {
                c_mu += 1;
            }
            if uv_pts.iter().any(|&(ou, ov)| (ou - u).abs() <= 1.4 && (ov + v).abs() <= 1.4) {
                c_mv += 1;
            }
            by_u.entry((u / 1.5).round() as i32).or_default().push(v);
            by_v.entry((v / 1.5).round() as i32).or_default().push(u);
        }
        let su = c_mu as f64 / detected_columns as f64;
        let sv = c_mv as f64 / detected_columns as f64;
        let col_sym = su.max(sv) * 0.55 + su.min(sv) * 0.45;
        let mut g_sum = 0.0f64;
        for &(u, v) in &uv_pts {
            let on_u = by_u.get(&((u / 1.5).round() as i32)).map(|l| l.len() >= 2).unwrap_or(false);
            let on_v = by_v.get(&((v / 1.5).round() as i32)).map(|l| l.len() >= 2).unwrap_or(false);
            g_sum += match (on_u, on_v) {
                (true, true) => 1.0,
                (true, false) | (false, true) => 0.45,
                (false, false) => 0.0,
            };
        }
        let g_align = g_sum / detected_columns as f64;
        let mut line_regs: Vec<f64> = Vec::new();
        for line in by_u.values().chain(by_v.values()) {
            if line.len() < 3 {
                continue;
            }
            let mut coords = line.clone();
            coords.sort_by(|a, b| a.total_cmp(b));
            let gaps: Vec<f64> = coords.windows(2).map(|w| w[1] - w[0]).filter(|&g| g > 1.2).collect();
            if gaps.len() >= 2 {
                let mean = gaps.iter().sum::<f64>() / gaps.len() as f64;
                let var = gaps.iter().map(|&g| (g - mean).powi(2)).sum::<f64>() / gaps.len() as f64;
                let cv = var.sqrt() / mean.max(1.0);
                line_regs.push((1.0 - cv * 1.4).clamp(0.0, 1.0));
            }
        }
        let b_reg = if !line_regs.is_empty() {
            line_regs.iter().sum::<f64>() / line_regs.len() as f64
        } else {
            g_align
        };
        (col_sym, g_align, b_reg)
    };

    let raw_axis = if intent_asymmetric {
        // Explicitly asymmetric architectural intent: evaluate structural grid discipline & load-path
        // continuity without penalizing intentional bilateral asymmetry!
        grid_alignment * 0.35 + bay_regularity * 0.30 + load_path_alignment * 0.35
    } else {
        column_symmetry * 0.34
            + grid_alignment * 0.24
            + bay_regularity * 0.16
            + load_path_alignment * 0.10
            + mass_symmetry * 0.16
    };
    let axis_score = (raw_axis - spam_penalty).clamp(0.0, 1.0);

    RhythmSymmetryReport {
        axis_score,
        detected_columns,
        column_symmetry,
        grid_alignment,
        bay_regularity,
        load_path_alignment,
        mass_symmetry,
    }
}

// ============================================================================
// 5b. ORTHOGONAL SPATIAL & INTERIOR WALKABILITY EVALUATOR (ANTI-SOLID-SHELL)
// ============================================================================

#[derive(Debug, Clone)]
pub struct SpatialInteriorReport {
    pub axis_score: f64,
    pub applicable: bool,
    pub interior_cols: usize,
    pub walkable_cells: usize,
    pub reachable_cells: usize,
    pub interior_hollow_ratio: f64,
    pub mean_headroom: f64,
    pub entry_connected: bool,
    pub loss: f64,
    pub defects: Vec<Value>,
}

fn is_walkable_passable(world: &World, x: i32, y: i32, z: i32) -> bool {
    let id = world.get_id(x, y, z);
    if id == 0 {
        return true;
    }
    let vis = world.palette.vis(id);
    if vis.is_water || matches!(vis.shape, BlockShape::Fluid { .. }) {
        return false;
    }
    let bn = vis.base_name.as_str();
    if bn.ends_with("_door") || bn.ends_with("_fence_gate") {
        return true;
    }
    matches!(
        vis.shape,
        BlockShape::Door { .. }
            | BlockShape::FenceGate { .. }
            | BlockShape::Carpet
            | BlockShape::PressurePlate
            | BlockShape::Sign { .. }
            | BlockShape::HangingSign { .. }
            | BlockShape::Banner { .. }
            | BlockShape::Torch
            | BlockShape::WallTorch { .. }
            | BlockShape::Lantern { .. }
            | BlockShape::CrossPlant
            | BlockShape::WallFlat { .. }
            | BlockShape::FlowerPot { .. }
    )
}

fn is_solid_floor_block(world: &World, x: i32, y: i32, z: i32) -> bool {
    let id = world.get_id(x, y, z);
    if id == 0 {
        return false;
    }
    let vis = world.palette.vis(id);
    if vis.is_water || matches!(vis.shape, BlockShape::Fluid { .. }) {
        return false;
    }
    let bn = vis.base_name.as_str();
    if bn.ends_with("_leaves") {
        return false;
    }
    !is_walkable_passable(world, x, y, z)
}

fn is_standable(world: &World, x: i32, y: i32, z: i32) -> bool {
    is_solid_floor_block(world, x, y - 1, z)
        && is_walkable_passable(world, x, y, z)
        && is_walkable_passable(world, x, y + 1, z)
}

pub fn evaluate_spatial_interior(
    world: &World,
    primary_bounds: [i32; 6],
    ground_y: i32,
    intent: Option<&IntentLedger>,
) -> SpatialInteriorReport {
    let require_interior = intent.and_then(|i| i.require_interior).unwrap_or(true);
    let [x0, y0, z0, x1, y1, z1] = primary_bounds;
    let span_x = (x1 - x0 + 1).max(1);
    let span_y = (y1 - y0 + 1).max(1);
    let span_z = (z1 - z0 + 1).max(1);
    if !require_interior || span_x < 5 || span_z < 5 || span_y < 5 {
        return SpatialInteriorReport {
            axis_score: 0.80,
            applicable: false,
            interior_cols: 0,
            walkable_cells: 0,
            reachable_cells: 0,
            interior_hollow_ratio: 1.0,
            mean_headroom: 3.0,
            entry_connected: true,
            loss: 0.0,
            defects: Vec::new(),
        };
    }

    let step = if span_x.max(span_z) > 64 { 2 } else { 1 };
    let wall_y0 = (y0 + 1).min(y1);
    // Ground-floor wall-enclosure band strictly below eaves (`y0+1..=y0+3`) so overhanging roofs
    // above the eave line NEVER get mistaken for ground-floor enclosing walls!
    let lower_wall_y1 = (y0 + 3).min(y0 + (span_y * 38 / 100).max(2)).min(y1);
    let wall_y1 = (y0 + (span_y * 52 / 100).max(3)).min(y1);

    // 1. Precompute per-column roof ceiling Y and lower-story wall-zone occupancy inside `primary_bounds`.
    let mut roof_top: HashMap<(i32, i32), i32> = HashMap::new();
    let mut has_wall_mass: HashSet<(i32, i32)> = HashSet::new();
    let mut z = z0;
    while z <= z1 {
        let mut x = x0;
        while x <= x1 {
            for y in (wall_y0 + 2..=y1).rev() {
                let id = world.get_id(x, y, z);
                if is_arch_voxel(world, x, y, z, id, ground_y) && !is_walkable_passable(world, x, y, z) {
                    roof_top.insert((x, z), y);
                    break;
                }
            }
            for y in wall_y0..=lower_wall_y1 {
                let id = world.get_id(x, y, z);
                if is_arch_voxel(world, x, y, z, id, ground_y) && !is_walkable_passable(world, x, y, z) {
                    has_wall_mass.insert((x, z));
                    break;
                }
            }
            x += step;
        }
        z += step;
    }

    // 2. Identify roof-sheltered interior columns: under a solid roof/ceiling AND enclosed on >=3
    //    of 4 cardinal directions by wall mass within `primary_bounds` (handles 4-wall halls AND
    //    3-wall open-front waterside pavilions/verandas, while excluding exterior eave overhangs!).
    let mut interior_col_set: HashSet<(i32, i32)> = HashSet::new();
    for (&(x, z), &_ry) in &roof_top {
        if x <= x0 || x >= x1 || z <= z0 || z >= z1 {
            continue;
        }
        let mut enclosed_dirs = 0u8;
        let hit_wall = |dx: i32, dz: i32| -> bool {
            let mut cx = x + dx * step;
            let mut cz = z + dz * step;
            while cx >= x0 && cx <= x1 && cz >= z0 && cz <= z1 {
                if has_wall_mass.contains(&(cx, cz)) {
                    return true;
                }
                cx += dx * step;
                cz += dz * step;
            }
            false
        };
        if hit_wall(1, 0) {
            enclosed_dirs += 1;
        }
        if hit_wall(-1, 0) {
            enclosed_dirs += 1;
        }
        if hit_wall(0, 1) {
            enclosed_dirs += 1;
        }
        if hit_wall(0, -1) {
            enclosed_dirs += 1;
        }
        if enclosed_dirs >= 3 {
            interior_col_set.insert((x, z));
        }
    }

    // Remove the outer perimeter wall shell ring itself from `interior_col_set` IF that column is solid
    // wall while having an interior hollow neighbor OR sits on the outer wall boundary (`<= 2` enclosed
    // neighbors inside `interior_col_set`). Wait: for a 100% solid brick box, every interior column
    // inside `x0+1..x1-1, z0+1..z1-1` has 4 enclosed directions and IS properly in `interior_col_set`!
    // Exclude perimeter wall columns that are adjacent to non-wall exterior air at mid-wall height so
    // hollow building walls aren't double-counted as "solid-filled interior"!
    let mut true_interior_cols: HashSet<(i32, i32)> = HashSet::new();
    let mid_y = ((wall_y0 + wall_y1) / 2).max(wall_y0);
    for &(x, z) in &interior_col_set {
        let is_outer_wall_col = has_wall_mass.contains(&(x, z))
            && !is_walkable_passable(world, x, mid_y, z)
            && [(step, 0), (-step, 0), (0, step), (0, -step)]
                .iter()
                .any(|&(dx, dz)| !interior_col_set.contains(&(x + dx, z + dz)));
        if !is_outer_wall_col {
            true_interior_cols.insert((x, z));
        }
    }

    let interior_cols = true_interior_cols.len();
    if interior_cols < 12 {
        // Tiny gazebo / spire / monument footprint — interior room check not applicable
        return SpatialInteriorReport {
            axis_score: 0.78,
            applicable: false,
            interior_cols,
            walkable_cells: 0,
            reachable_cells: 0,
            interior_hollow_ratio: 1.0,
            mean_headroom: 3.0,
            entry_connected: true,
            loss: 0.0,
            defects: Vec::new(),
        };
    }

    // 3. Measure walkable standable cells, hollow cavity ratio, and headroom inside `true_interior_cols`
    //    strictly within the primary ground-floor story (`y0+1 ..= main_story_top`, capped at the lowest
    //    ceiling slab above any interior air pocket so hollow pitched-roof attics above a solid-filled
    //    ground-floor block mass NEVER disguise a solid movie-set shell!).
    let mut walkable_set: HashSet<(i32, i32, i32)> = HashSet::new();
    let mut total_cavity_voxels = 0usize;
    let mut passable_cavity_voxels = 0usize;
    let mut headroom_sum = 0.0f64;
    let mut headroom_cnt = 0usize;

    let cavity_y0 = (y0 + 1).min(y1);
    let story_cap = (y0 + (span_y * 45 / 100).clamp(3, 6)).min(y1);
    for &(x, z) in &true_interior_cols {
        let ceil_y = roof_top.get(&(x, z)).copied().unwrap_or(story_cap + 1);
        let top_scan = (ceil_y - 1).min(story_cap).max(cavity_y0);
        for y in cavity_y0..=top_scan {
            total_cavity_voxels += 1;
            if is_walkable_passable(world, x, y, z) {
                passable_cavity_voxels += 1;
            }
            if is_standable(world, x, y, z) {
                walkable_set.insert((x, y, z));
                let mut hr = 2.0f64;
                let mut hy = y + 2;
                while hy < ceil_y && hy <= y + 7 && is_walkable_passable(world, x, hy, z) {
                    hr += 1.0;
                    hy += 1;
                }
                headroom_sum += hr;
                headroom_cnt += 1;
            }
        }
    }

    let walkable_cells = walkable_set.len();
    let interior_hollow_ratio = if total_cavity_voxels > 0 {
        passable_cavity_voxels as f64 / total_cavity_voxels as f64
    } else {
        0.0
    };
    let mean_headroom = if headroom_cnt > 0 {
        headroom_sum / headroom_cnt as f64
    } else {
        0.0
    };

    // 4. 3D Exterior-to-Interior Walkability BFS (handles doors, gates, open verandas, stairs,
    //    AND open-sky courtyards inside walled compounds!)
    let mut reachable_cells = 0usize;
    if walkable_cells > 0 {
        let bx0 = x0 - 2;
        let bx1 = x1 + 2;
        let bz0 = z0 - 2;
        let bz1 = z1 + 2;
        let by0 = (ground_y - 1).min(y0);
        let by1 = (wall_y1 + 2).min(y1);

        let mut visited: HashSet<(i32, i32, i32)> = HashSet::new();
        let mut q: VecDeque<(i32, i32, i32)> = VecDeque::new();

        // Seed all standable open-sky exterior cells in the bounding envelope (outside perimeter
        // OR open-sky courtyard directly facing doors, strictly excluding `true_interior_cols`!)
        let seed_y_max = (y0 + 4).max(ground_y + 3).min(by1);
        let mut sz = bz0;
        while sz <= bz1 {
            let mut sx = bx0;
            while sx <= bx1 {
                if !true_interior_cols.contains(&(sx, sz)) && !roof_top.contains_key(&(sx, sz)) {
                    for sy in by0..=seed_y_max {
                        if is_standable(world, sx, sy, sz) && visited.insert((sx, sy, sz)) {
                            q.push_back((sx, sy, sz));
                        }
                    }
                }
                sx += step;
            }
            sz += step;
        }

        const MAX_BFS_VISITS: usize = 16_000;
        let mut visits = 0usize;
        while let Some((cx, cy, cz)) = q.pop_front() {
            visits += 1;
            if visits > MAX_BFS_VISITS {
                break;
            }
            if walkable_set.contains(&(cx, cy, cz)) {
                reachable_cells += 1;
            }
            for &(dx, dz) in &[(step, 0), (-step, 0), (0, step), (0, -step)] {
                let nx = cx + dx;
                let nz = cz + dz;
                if nx < bx0 || nx > bx1 || nz < bz0 || nz > bz1 {
                    continue;
                }
                for dy in [-1i32, 0, 1] {
                    let ny = cy + dy;
                    if ny < by0 || ny > by1 {
                        continue;
                    }
                    if visited.contains(&(nx, ny, nz)) {
                        continue;
                    }
                    // When stepping up +1, head clearance above current cell `(cx, cy+2, cz)` must be open
                    if dy == 1 && !is_walkable_passable(world, cx, cy + 2, cz) {
                        continue;
                    }
                    if is_standable(world, nx, ny, nz) {
                        visited.insert((nx, ny, nz));
                        q.push_back((nx, ny, nz));
                    }
                }
            }
        }
    }

    let entry_connected = reachable_cells > 0;
    let reachable_ratio = if walkable_cells > 0 {
        (reachable_cells as f64 / walkable_cells as f64).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let hollow_norm = (interior_hollow_ratio / 0.55).clamp(0.0, 1.0);
    let headroom_norm = ((mean_headroom - 1.5).max(0.0) / 2.2).clamp(0.0, 1.0);
    let walk_coverage = (walkable_cells as f64 / interior_cols.max(1) as f64).clamp(0.0, 1.0);

    let mut defects: Vec<Value> = Vec::new();
    let mut loss = 0.0f64;
    let min_walk_req = (interior_cols / 5).max(4);
    let is_solid_shell = walkable_cells < min_walk_req || interior_hollow_ratio < 0.22;

    if is_solid_shell {
        loss = 18.0;
        defects.push(json!({
            "code": "SOLID_HOLLOWLESS_SHELL",
            "severity": "fixable",
            "interior_cols": interior_cols,
            "walkable_cells": walkable_cells,
            "interior_hollow_pct": (interior_hollow_ratio * 100.0).round(),
            "message": format!(
                "Building interior is solid-filled / unwalkable ({} walkable cells across {} interior footprint cols, {:.0}% hollow). Carve real rooms with >=2.5-block headroom and a walkable entrance, or declare `intent.require_interior=false` for solid monuments/statues.",
                walkable_cells, interior_cols, interior_hollow_ratio * 100.0
            )
        }));
    } else if !entry_connected {
        loss = 12.0;
        defects.push(json!({
            "code": "UNREACHABLE_SEALED_INTERIOR",
            "severity": "fixable",
            "interior_cols": interior_cols,
            "walkable_cells": walkable_cells,
            "reachable_cells": 0,
            "message": format!(
                "Building has a hollow interior ({} walkable cells) but ZERO walkable doorway/archway/veranda connecting exterior ground to the interior. Add an accessible doorway (`*_door`, open portal, or entry steps).",
                walkable_cells
            )
        }));
    }

    let axis_score = if is_solid_shell {
        (hollow_norm * 0.15).clamp(0.0, 0.15)
    } else if !entry_connected {
        (hollow_norm * 0.25 + headroom_norm * 0.15 + walk_coverage * 0.10).clamp(0.0, 0.45)
    } else {
        (hollow_norm * 0.25 + headroom_norm * 0.25 + walk_coverage * 0.20 + reachable_ratio * 0.30)
            .clamp(0.0, 1.0)
    };

    SpatialInteriorReport {
        axis_score,
        applicable: true,
        interior_cols,
        walkable_cells,
        reachable_cells,
        interior_hollow_ratio,
        mean_headroom,
        entry_connected,
        loss,
        defects,
    }
}

// ============================================================================
// 6. INTENT LEDGER VERIFICATION & REFERENCE TARGET PROGRESS
// ============================================================================

#[derive(Debug, Clone)]
pub struct IntentEvalReport {
    pub declared_count: usize,
    pub fulfilled_count: usize,
    pub intent_score: f64,
    pub unfulfilled_penalty: f64,
    pub commitments: Vec<Value>,
    pub reference_alignment: Option<Value>,
    pub defects: Vec<Value>,
}

fn check_water_contact(world: &World, eff_bounds: [i32; 6], ground_y: i32) -> bool {
    let [x0, _y0, z0, x1, _y1, z1] = eff_bounds;
    let margin = 4;
    let mut water_cells = 0usize;
    for z in (z0 - margin)..=(z1 + margin) {
        for x in (x0 - margin)..=(x1 + margin) {
            for y in (ground_y - 2)..=(ground_y + 1) {
                let id = world.get_id(x, y, z);
                if id != 0 && (world.palette.vis(id).is_water || world.palette.vis(id).is_waterlogged) {
                    water_cells += 1;
                    if water_cells >= 8 {
                        return true;
                    }
                }
            }
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
pub fn evaluate_intent_ledger(
    world: &World,
    eff_bounds: [i32; 6],
    ground_y: i32,
    arch_counts: &HashMap<String, usize>,
    arch_total: usize,
    silhouette_tiers: usize,
    mat: &MaterialCoherenceReport,
    roof: &RoofSilhouetteReport,
    eave: &EaveOverhangReport,
    rhythm: &RhythmSymmetryReport,
    intent: &IntentLedger,
) -> IntentEvalReport {
    let mut commitments: Vec<Value> = Vec::new();
    let mut defects: Vec<Value> = Vec::new();
    let mut fulfilled = 0usize;
    let mut unfulfilled_penalty = 0.0f64;

    // 1. Material register commitment
    if let Some(ref expected_reg) = intent.material_register {
        let exp = expected_reg.trim().to_ascii_lowercase();
        let ok = match exp.as_str() {
            "any" => true,
            "natural_timber_mineral" | "natural" => {
                mat.natural_share >= 0.90 && mat.register_intrusions.is_empty() && mat.anomalous_blocks.is_empty()
            }
            "natural_mineral" => {
                mat.dominant_register == "natural_mineral" && mat.register_intrusions.is_empty() && mat.anomalous_blocks.is_empty()
            }
            "natural_timber" => {
                mat.dominant_register == "natural_timber" && mat.register_intrusions.is_empty() && mat.anomalous_blocks.is_empty()
            }
            "neutral_plaster_timber" => {
                mat.natural_share >= 0.90 && mat.register_intrusions.is_empty() && mat.anomalous_blocks.is_empty()
            }
            "nether_sculk" | "thematic_nether_sculk" => {
                mat.dominant_register == "thematic_nether_sculk" && mat.anomalous_blocks.is_empty()
            }
            "end_exotic" | "thematic_end_exotic" => {
                mat.dominant_register == "thematic_end_exotic" && mat.anomalous_blocks.is_empty()
            }
            "ornate_ceramic" => mat.register_intrusions.is_empty() && mat.anomalous_blocks.is_empty(),
            "synthetic_modern" => mat.anomalous_blocks.is_empty(),
            _ => mat.dominant_register == exp && mat.anomalous_blocks.is_empty(),
        };
        if ok {
            fulfilled += 1;
        } else {
            unfulfilled_penalty += 8.0;
            defects.push(json!({
                "code": "INTENT_COMMITMENT_FAILED",
                "severity": "fixable",
                "commitment": "material_register",
                "expected": expected_reg,
                "actual": mat.dominant_register,
                "message": format!("Intent commitment `material_register='{}'` violated (natural_share={:.0}%, intrusions={}, anomalous={}).", expected_reg, mat.natural_share * 100.0, mat.register_intrusions.len(), mat.anomalous_blocks.len())
            }));
        }
        commitments.push(json!({
            "id": "material_register",
            "expected": expected_reg,
            "actual": format!("{} ({:.0}% natural)", mat.dominant_register, mat.natural_share * 100.0),
            "fulfilled": ok
        }));
    }

    // 2. Forbidden blocks commitment
    if !intent.forbidden_blocks.is_empty() {
        let mut hits: Vec<String> = Vec::new();
        for (bn, &cnt) in arch_counts {
            if cnt == 0 {
                continue;
            }
            if intent.forbidden_blocks.iter().any(|pat| glob_match(pat, bn)) {
                hits.push(bn.clone());
            }
        }
        hits.sort();
        let ok = hits.is_empty();
        if ok {
            fulfilled += 1;
        } else {
            unfulfilled_penalty += 6.0 * hits.len() as f64;
            defects.push(json!({
                "code": "INTENT_COMMITMENT_FAILED",
                "severity": "fixable",
                "commitment": "forbidden_blocks",
                "violating_blocks": hits,
                "message": format!("Intent commitment `forbidden_blocks` violated by {:?}.", hits)
            }));
        }
        commitments.push(json!({
            "id": "forbidden_blocks",
            "expected": "0 forbidden blocks",
            "actual": if ok { "none".to_string() } else { hits.join(", ") },
            "fulfilled": ok
        }));
    }

    // 3. Allowed blocks commitment
    if !intent.allowed_blocks.is_empty() && arch_total > 0 {
        let mut dis_cnt = 0usize;
        let mut dis_list: Vec<String> = Vec::new();
        for (bn, &cnt) in arch_counts {
            if cnt == 0 {
                continue;
            }
            if !intent.allowed_blocks.iter().any(|pat| glob_match(pat, bn)) {
                dis_cnt += cnt;
                dis_list.push(bn.clone());
            }
        }
        dis_list.sort();
        let share = dis_cnt as f64 / arch_total as f64;
        let ok = share <= 0.05;
        if ok {
            fulfilled += 1;
        } else {
            unfulfilled_penalty += 8.0 * share.sqrt();
            defects.push(json!({
                "code": "INTENT_COMMITMENT_FAILED",
                "severity": "fixable",
                "commitment": "allowed_blocks",
                "disallowed_pct": (share * 100.0).round(),
                "sample_disallowed": dis_list.iter().take(6).cloned().collect::<Vec<_>>(),
                "message": format!("Intent commitment `allowed_blocks` violated: {:.1}% of blocks outside allowlist.", share * 100.0)
            }));
        }
        commitments.push(json!({
            "id": "allowed_blocks",
            "expected": "<=5% outside allowlist",
            "actual": format!("{:.1}% outside", share * 100.0),
            "fulfilled": ok
        }));
    }

    // 4. Max chroma commitment
    if let Some(max_c) = intent.max_chroma {
        let mut peak_c = 0.0f32;
        let mut peak_blk = String::new();
        for (bn, &cnt) in arch_counts {
            if cnt == 0 || (cnt as f64 / arch_total.max(1) as f64) < 0.02 {
                continue;
            }
            if let Ok((_, lab)) = resolve_stop_lab(world, bn, false) {
                let c = lab_to_lch(lab)[1];
                if c > peak_c {
                    peak_c = c;
                    peak_blk = bn.clone();
                }
            }
        }
        let ok = peak_c <= max_c;
        if ok {
            fulfilled += 1;
        } else {
            unfulfilled_penalty += ((peak_c - max_c) as f64 / 5.0).clamp(3.0, 14.0);
            defects.push(json!({
                "code": "INTENT_COMMITMENT_FAILED",
                "severity": "fixable",
                "commitment": "max_chroma",
                "expected": max_c,
                "actual": peak_c.round(),
                "block": peak_blk,
                "message": format!("Intent commitment `max_chroma <= {:.0}` violated by '{}' (C*={:.1}).", max_c, peak_blk, peak_c)
            }));
        }
        commitments.push(json!({
            "id": "max_chroma",
            "expected": format!("<= {:.1}", max_c),
            "actual": format!("{:.1} ({})", peak_c, peak_blk),
            "margin": ((max_c - peak_c) as f64 * 10.0).round() / 10.0,
            "fulfilled": ok
        }));
    }

    // 5. Anchor hex harmony commitment
    if let Some(ref anchor) = intent.anchor_hex
        && let Ok((_, anchor_lab)) = resolve_stop_lab(world, anchor, false)
    {
        let dl = mat.mean_lab[0] - anchor_lab[0];
        let da = mat.mean_lab[1] - anchor_lab[1];
        let db = mat.mean_lab[2] - anchor_lab[2];
        let de = (dl * dl + da * da + db * db).sqrt() as f64;
        let ok = de <= 36.0;
        if ok {
            fulfilled += 1;
        } else {
            unfulfilled_penalty += ((de - 36.0) / 5.0).clamp(2.0, 10.0);
        }
        commitments.push(json!({
            "id": "anchor_hex",
            "expected": format!("ΔE <= 36 from {}", anchor),
            "actual": format!("ΔE = {:.1}", de),
            "margin": ((36.0 - de) * 10.0).round() / 10.0,
            "fulfilled": ok
        }));
    }

    // 6. Minimum eave overhang depth commitment
    if let Some(min_ov) = intent.min_eave_overhang {
        let actual_ov = eave.p90_projection_depth.max(eave.mean_projection_depth);
        let ok = actual_ov + 1e-6 >= min_ov;
        if ok {
            fulfilled += 1;
        } else {
            unfulfilled_penalty += ((min_ov - actual_ov) * 7.0).clamp(3.0, 12.0);
            defects.push(json!({
                "code": "INTENT_COMMITMENT_FAILED",
                "severity": "fixable",
                "commitment": "min_eave_overhang",
                "expected": min_ov,
                "actual": (actual_ov * 100.0).round() / 100.0,
                "message": format!("Intent commitment `min_eave_overhang >= {:.1}` not met (measured {:.2} blocks).", min_ov, actual_ov)
            }));
        }
        commitments.push(json!({
            "id": "min_eave_overhang",
            "expected": format!(">= {:.2} blocks", min_ov),
            "actual": format!("{:.2} blocks (mean {:.2})", actual_ov, eave.mean_projection_depth),
            "margin": ((actual_ov - min_ov) * 100.0).round() / 100.0,
            "fulfilled": ok
        }));
    }

    // 7. Roof profile commitment
    if let Some(ref exp_roof) = intent.roof_profile {
        let exp = exp_roof.trim().to_ascii_lowercase();
        let ok = roof.detected_profile == exp
            || (exp == "pitched" && roof.detected_profile == "concave")
            || (exp == "flat" && roof.detected_profile == "crenellated");
        if ok {
            fulfilled += 1;
        } else {
            unfulfilled_penalty += 7.0;
            defects.push(json!({
                "code": "INTENT_COMMITMENT_FAILED",
                "severity": "fixable",
                "commitment": "roof_profile",
                "expected": exp,
                "actual": roof.detected_profile,
                "message": format!("Intent commitment `roof_profile='{}'` not met (detected '{}', rise={:.1}).", exp, roof.detected_profile, roof.rise_blocks)
            }));
        }
        commitments.push(json!({
            "id": "roof_profile",
            "expected": exp,
            "actual": format!("{} (concavity={:.2})", roof.detected_profile, roof.concavity_ratio),
            "fulfilled": ok
        }));
    }

    // 8. Axial symmetry commitment
    if let Some(req_sym) = intent.axial_symmetry {
        let sym_val = rhythm.column_symmetry.min(rhythm.mass_symmetry + 0.15);
        let ok = !req_sym || sym_val >= 0.85;
        if ok {
            fulfilled += 1;
        } else {
            unfulfilled_penalty += ((0.85 - sym_val) * 28.0).clamp(3.0, 12.0);
            defects.push(json!({
                "code": "INTENT_COMMITMENT_FAILED",
                "severity": "fixable",
                "commitment": "axial_symmetry",
                "expected": ">= 0.85",
                "actual": (sym_val * 100.0).round() / 100.0,
                "message": format!("Intent commitment `axial_symmetry=true` not met (column_symmetry={:.2}).", rhythm.column_symmetry)
            }));
        }
        commitments.push(json!({
            "id": "axial_symmetry",
            "expected": if req_sym { ">= 0.85" } else { "optional" },
            "actual": format!("{:.2}", sym_val),
            "fulfilled": ok
        }));
    }

    // 9. Water contact commitment
    if let Some(req_water) = intent.water_contact {
        let has_water = check_water_contact(world, eff_bounds, ground_y);
        let ok = !req_water || has_water;
        if ok {
            fulfilled += 1;
        } else {
            unfulfilled_penalty += 7.0;
            defects.push(json!({
                "code": "INTENT_COMMITMENT_FAILED",
                "severity": "fixable",
                "commitment": "water_contact",
                "expected": true,
                "actual": false,
                "message": "Intent commitment `water_contact=true` not met (no water body adjacent to building footprint)."
            }));
        }
        commitments.push(json!({
            "id": "water_contact",
            "expected": req_water,
            "actual": has_water,
            "fulfilled": ok
        }));
    }

    // 10. Minimum height tiers commitment
    if let Some(min_t) = intent.min_tiers {
        let ok = silhouette_tiers >= min_t;
        if ok {
            fulfilled += 1;
        } else {
            unfulfilled_penalty += 5.0;
        }
        commitments.push(json!({
            "id": "min_tiers",
            "expected": min_t,
            "actual": silhouette_tiers,
            "fulfilled": ok
        }));
    }

    // Optional Reference Profile signed distance (`0.0..=100.0`)
    let reference_alignment = intent.reference_profile.as_ref().map(|rp| {
        let mut terms: Vec<f64> = Vec::new();
        let mut details = serde_json::Map::new();
        if let Some(tlab) = rp.target_mean_lab {
            let dl = mat.mean_lab[0] - tlab[0];
            let da = mat.mean_lab[1] - tlab[1];
            let db = mat.mean_lab[2] - tlab[2];
            let de = (dl * dl + da * da + db * db).sqrt() as f64;
            let s = (1.0 - de / 60.0).clamp(0.0, 1.0);
            terms.push(s);
            details.insert("lab_delta_e".to_string(), json!((de * 10.0).round() / 10.0));
        }
        if let Some(tlr) = rp.target_lightness_range {
            let s = (1.0 - (mat.lightness_range - tlr).abs() / 45.0).clamp(0.0, 1.0);
            terms.push(s);
            details.insert("lightness_range_err".to_string(), json!(((mat.lightness_range - tlr).abs() * 10.0).round() / 10.0));
        }
        if let Some(tov) = rp.target_overhang_depth {
            let s = (1.0 - (eave.mean_projection_depth - tov).abs() / 2.5).clamp(0.0, 1.0);
            terms.push(s);
            details.insert("overhang_depth_err".to_string(), json!(((eave.mean_projection_depth - tov).abs() * 100.0).round() / 100.0));
        }
        if let Some(tc) = rp.target_roof_concavity {
            let s = (1.0 - (roof.concavity_ratio - tc).abs() / 1.5).clamp(0.0, 1.0);
            terms.push(s);
            details.insert("concavity_err".to_string(), json!(((roof.concavity_ratio - tc).abs() * 100.0).round() / 100.0));
        }
        if let Some(ts) = rp.target_symmetry {
            let s = (1.0 - (rhythm.column_symmetry - ts).abs()).clamp(0.0, 1.0);
            terms.push(s);
            details.insert("symmetry_err".to_string(), json!(((rhythm.column_symmetry - ts).abs() * 100.0).round() / 100.0));
        }
        let align_score = if terms.is_empty() {
            100.0
        } else {
            (terms.iter().sum::<f64>() / terms.len() as f64) * 100.0
        };
        json!({
            "alignment_score": (align_score * 100.0).round() / 100.0,
            "details": Value::Object(details)
        })
    });

    let declared_count = commitments.len();
    let intent_score = if declared_count > 0 {
        (fulfilled as f64 / declared_count as f64) * 100.0
    } else {
        100.0
    };

    IntentEvalReport {
        declared_count,
        fulfilled_count: fulfilled,
        intent_score,
        unfulfilled_penalty,
        commitments,
        reference_alignment,
        defects,
    }
}

// ============================================================================
// 7. COMBINED SIGNED QUALITY EVALUATION & PAIRWISE A/B COMPARATOR
// ============================================================================

#[derive(Debug, Clone)]
pub struct PositiveQualityInput<'a> {
    pub eff_bounds: [i32; 6],
    pub ground_y: i32,
    pub arch_counts: &'a HashMap<String, usize>,
    pub arch_total: usize,
    pub facade_relief_score: i64,
    pub silhouette_tiers: usize,
    pub footprint_boxiness: f64,
    pub subblock_sculpt_pct: f64,
    pub chaotic_subblock_pct: f64,
    pub material_continuity_pct: f64,
    pub liveliness_spam_penalty: i64,
    pub light_sources: usize,
    pub foliage_blocks: usize,
    pub dom_ground_block: &'a str,
    pub ground_is_monotone_stone: bool,
    pub structural_defect_loss: f64,
    pub intent: Option<&'a IntentLedger>,
}

#[derive(Debug, Clone)]
pub struct SignedQualityReport {
    pub quality_score: f64,
    pub positive_total: f64,
    pub negative_loss: f64,
    pub material: MaterialCoherenceReport,
    pub roof: RoofSilhouetteReport,
    pub eave: EaveOverhangReport,
    pub rhythm: RhythmSymmetryReport,
    pub spatial_interior: SpatialInteriorReport,
    pub massing_relief_axis: f64,
    pub site_integration_axis: f64,
    pub evaluated_buildings_count: usize,
    pub non_botanical_context: bool,
    pub no_eave_style: bool,
    pub intent: Option<IntentEvalReport>,
    pub extra_defects: Vec<Value>,
}

impl SignedQualityReport {
    pub fn to_json(&self) -> Value {
        let mut obj = json!({
            "quality_score": (self.quality_score * 100.0).round() / 100.0,
            "positive_total": (self.positive_total * 100.0).round() / 100.0,
            "negative_loss": (self.negative_loss * 100.0).round() / 100.0,
            "positive_axes": {
                "material_coherence": (self.material.axis_score * 1000.0).round() / 1000.0,
                "roof_silhouette": (self.roof.axis_score * 1000.0).round() / 1000.0,
                "eave_overhang": (self.eave.axis_score * 1000.0).round() / 1000.0,
                "rhythm_symmetry": (self.rhythm.axis_score * 1000.0).round() / 1000.0,
                "massing_relief": (self.massing_relief_axis * 1000.0).round() / 1000.0,
                "spatial_interior": (self.spatial_interior.axis_score * 1000.0).round() / 1000.0,
                "site_integration": (self.site_integration_axis * 1000.0).round() / 1000.0,
            },
            "material_audit": {
                "dominant_register": self.material.dominant_register,
                "natural_share_pct": (self.material.natural_share * 100.0).round(),
                "weighted_median_chroma": (self.material.weighted_median_chroma * 10.0).round() / 10.0,
                "lightness_range": (self.material.lightness_range * 10.0).round() / 10.0,
                "vertical_hierarchy": (self.material.vertical_hierarchy_score * 100.0).round() / 100.0,
                "share_balance": (self.material.share_balance_score * 100.0).round() / 100.0,
                "total_material_loss": (self.material.total_material_loss * 10.0).round() / 10.0,
                "chroma_outlier_loss": (self.material.chroma_outlier_loss * 10.0).round() / 10.0,
                "register_intrusion_loss": (self.material.register_intrusion_loss * 10.0).round() / 10.0,
                "anomalous_block_loss": (self.material.anomalous_block_loss * 10.0).round() / 10.0,
                "chroma_outliers": self.material.chroma_outliers,
                "register_intrusions": self.material.register_intrusions,
                "anomalous_blocks": self.material.anomalous_blocks,
            },
            "geometry_audit": {
                "evaluated_buildings_count": self.evaluated_buildings_count,
                "no_eave_style": self.no_eave_style,
                "non_botanical_context": self.non_botanical_context,
                "roof_profile": self.roof.detected_profile,
                "roof_rise_blocks": (self.roof.rise_blocks * 100.0).round() / 100.0,
                "roof_concavity_ratio": (self.roof.concavity_ratio * 100.0).round() / 100.0,
                "roof_reversal_rate": (self.roof.reversal_rate * 1000.0).round() / 1000.0,
                "roof_kink_energy": (self.roof.kink_energy * 1000.0).round() / 1000.0,
                "roof_symmetry": (self.roof.roof_symmetry * 1000.0).round() / 1000.0,
                "eave_mean_projection": (self.eave.mean_projection_depth * 100.0).round() / 100.0,
                "eave_p90_projection": (self.eave.p90_projection_depth * 100.0).round() / 100.0,
                "eave_overhang_area_ratio": (self.eave.overhang_area_ratio * 1000.0).round() / 1000.0,
                "detected_columns": self.rhythm.detected_columns,
                "column_symmetry": (self.rhythm.column_symmetry * 1000.0).round() / 1000.0,
                "grid_alignment": (self.rhythm.grid_alignment * 1000.0).round() / 1000.0,
                "bay_regularity": (self.rhythm.bay_regularity * 1000.0).round() / 1000.0,
                "load_path_alignment": (self.rhythm.load_path_alignment * 1000.0).round() / 1000.0,
            },
            "spatial_audit": {
                "applicable": self.spatial_interior.applicable,
                "interior_cols": self.spatial_interior.interior_cols,
                "walkable_cells": self.spatial_interior.walkable_cells,
                "reachable_cells": self.spatial_interior.reachable_cells,
                "interior_hollow_pct": (self.spatial_interior.interior_hollow_ratio * 100.0).round(),
                "mean_headroom": (self.spatial_interior.mean_headroom * 100.0).round() / 100.0,
                "entry_connected": self.spatial_interior.entry_connected,
            }
        });
        if let Some(ref ir) = self.intent {
            obj["intent_report"] = json!({
                "declared_count": ir.declared_count,
                "fulfilled_count": ir.fulfilled_count,
                "intent_score": (ir.intent_score * 10.0).round() / 10.0,
                "unfulfilled_penalty": (ir.unfulfilled_penalty * 10.0).round() / 10.0,
                "commitments": ir.commitments,
                "reference_alignment": ir.reference_alignment,
            });
        }
        obj
    }
}

pub fn evaluate_signed_quality(world: &World, inp: &PositiveQualityInput<'_>) -> SignedQualityReport {
    let components = discover_arch_components(world, inp.eff_bounds, inp.ground_y);
    let evaluated_buildings_count = components.len();
    let primary_bounds = components[0].0;
    let material = evaluate_material_coherence(
        world,
        inp.eff_bounds,
        inp.ground_y,
        inp.arch_counts,
        inp.arch_total,
        inp.material_continuity_pct,
        inp.intent,
    );

    // Evaluate geometry axes across ALL significant building components (area-weighted average).
    // For single-building worlds this reduces identically to `primary_bounds`.
    let (roof, eave, rhythm) = if components.len() == 1 {
        (
            evaluate_roof_silhouette(world, primary_bounds, inp.ground_y, inp.intent),
            evaluate_eave_overhang(world, primary_bounds, inp.ground_y),
            evaluate_rhythm_symmetry(world, primary_bounds, inp.ground_y, inp.intent),
        )
    } else {
        let total_area: f64 = components.iter().map(|(_, a)| *a as f64).sum::<f64>().max(1.0);
        let mut r_rep = evaluate_roof_silhouette(world, primary_bounds, inp.ground_y, inp.intent);
        let mut e_rep = evaluate_eave_overhang(world, primary_bounds, inp.ground_y);
        let mut s_rep = evaluate_rhythm_symmetry(world, primary_bounds, inp.ground_y, inp.intent);
        let w0 = components[0].1 as f64 / total_area;
        let mut r_acc = r_rep.axis_score * w0;
        let mut e_acc = e_rep.axis_score * w0;
        let mut s_acc = s_rep.axis_score * w0;
        let mut cols_total = s_rep.detected_columns;
        for &(cb, area) in components.iter().skip(1) {
            let wt = area as f64 / total_area;
            let cr = evaluate_roof_silhouette(world, cb, inp.ground_y, inp.intent);
            let ce = evaluate_eave_overhang(world, cb, inp.ground_y);
            let cs = evaluate_rhythm_symmetry(world, cb, inp.ground_y, inp.intent);
            r_acc += cr.axis_score * wt;
            e_acc += ce.axis_score * wt;
            s_acc += cs.axis_score * wt;
            cols_total += cs.detected_columns;
        }
        r_rep.axis_score = r_acc.clamp(0.0, 1.0);
        e_rep.axis_score = e_acc.clamp(0.0, 1.0);
        s_rep.axis_score = s_acc.clamp(0.0, 1.0);
        s_rep.detected_columns = cols_total;
        (r_rep, e_rep, s_rep)
    };

    // Axis 6 (Orthogonal Spatial & Interior Walkability — closes solid movie-set facade shell loophole!)
    let spatial_interior = evaluate_spatial_interior(world, primary_bounds, inp.ground_y, inp.intent);

    // Axis 5: 3D Massing & Relief (anti-gaming coherence-weighted!)
    let relief_norm = (inp.facade_relief_score as f64 / 75.0).clamp(0.0, 1.0);
    let tier_norm = (inp.silhouette_tiers.min(4) as f64 / 4.0).clamp(0.0, 1.0);
    let non_box_norm = ((1.0 - inp.footprint_boxiness).clamp(0.0, 0.55) / 0.45).clamp(0.0, 1.0);
    let coh_factor = (1.0 - ((inp.chaotic_subblock_pct - 20.0).max(0.0) / 55.0)).clamp(0.15, 1.0);
    let sculpt_norm = (inp.subblock_sculpt_pct / 28.0).clamp(0.0, 1.0) * coh_factor;
    let spam_drop = (inp.liveliness_spam_penalty as f64 / 30.0).clamp(0.0, 0.85);
    let massing_relief_axis = (relief_norm * 0.35 + tier_norm * 0.25 + non_box_norm * 0.20 + sculpt_norm * 0.20 - spam_drop)
        .clamp(0.0, 1.0);

    // Axis 7: Site Integration (biome-context-aware: arid/arctic/nether/industrial/interior contexts
    // redistribute foliage weight onto lighting & varied ground so desert temples never plant fake trees!)
    let non_botanical_context = is_non_botanical_context(inp.intent, inp.dom_ground_block, &material.dominant_register);
    let light_norm = (inp.light_sources as f64 / 12.0).clamp(0.0, 1.0);
    let foliage_norm = (inp.foliage_blocks as f64 / 80.0).clamp(0.0, 1.0);
    let ground_norm = if inp.ground_is_monotone_stone { 0.15 } else { 1.0 };
    let site_integration_axis = if non_botanical_context {
        (light_norm * 0.50 + ground_norm * 0.50).clamp(0.0, 1.0)
    } else {
        (light_norm * 0.35 + foliage_norm * 0.40 + ground_norm * 0.25).clamp(0.0, 1.0)
    };

    // Positive-sign weighted sum across all 7 orthogonal axes (sum = 100.0):
    // Auto-adapt overhang weight for genuinely non-overhanging architectural traditions (flat parapet
    // modernism, domes, crenellated medieval keeps, or explicit `eave_style="flush"|"parapet"|"crenellated"`).
    let no_eave_style = inp
        .intent
        .and_then(|i| i.eave_style.as_deref())
        .map(|s| {
            matches!(
                s.trim().to_ascii_lowercase().as_str(),
                "flush" | "parapet" | "crenellated" | "none"
            )
        })
        .unwrap_or(false)
        || inp
            .intent
            .and_then(|i| i.roof_profile.as_deref())
            .map(|s| matches!(s.trim().to_ascii_lowercase().as_str(), "flat" | "dome" | "crenellated"))
            .unwrap_or(false)
        || matches!(roof.detected_profile.as_str(), "dome" | "crenellated")
        || (roof.detected_profile == "flat" && roof.axis_score >= 0.55);

    let mut positive_total = if no_eave_style {
        material.axis_score * 22.0
            + roof.axis_score * 22.0
            + eave.axis_score * 5.0
            + rhythm.axis_score * 14.0
            + massing_relief_axis * 17.0
            + spatial_interior.axis_score * 12.0
            + site_integration_axis * 8.0
    } else {
        material.axis_score * 22.0
            + roof.axis_score * 18.0
            + eave.axis_score * 14.0
            + rhythm.axis_score * 14.0
            + massing_relief_axis * 12.0
            + spatial_interior.axis_score * 12.0
            + site_integration_axis * 8.0
    };

    let intent_eval = inp
        .intent
        .filter(|i| !i.is_empty())
        .map(|il| {
            evaluate_intent_ledger(
                world,
                inp.eff_bounds,
                inp.ground_y,
                inp.arch_counts,
                inp.arch_total,
                inp.silhouette_tiers,
                &material,
                &roof,
                &eave,
                &rhythm,
                il,
            )
        });

    // If a reference_profile is provided, gently blend signed progress toward reference (+0..6 pts)
    if let Some(ref ie) = intent_eval
        && let Some(ref ra) = ie.reference_alignment
        && let Some(as_val) = ra["alignment_score"].as_f64()
    {
        positive_total = positive_total * 0.90 + as_val * 0.10;
    }

    let intent_penalty = intent_eval.as_ref().map(|i| i.unfulfilled_penalty).unwrap_or(0.0);
    // Continuous, strictly monotonic, NON-SATURATING attenuation:
    // Using smooth exponential decay `positive_total * exp(-negative_loss / 100.0)` ensures:
    //   1. No ceiling saturation at 100 (positive axes span realistic ~50..96 headroom).
    //   2. No floor saturation at 0: stacking 1st, 2nd, 3rd category errors (`lime_concrete` ->
    //      `+magenta_glazed_terracotta` -> `+bedrock`) ALWAYS strictly reduces `quality_score`!
    let negative_loss = (material.chroma_outlier_loss * 0.48)
        + (material.register_intrusion_loss * 0.55)
        + (material.anomalous_block_loss * 1.35)
        + (inp.structural_defect_loss * 0.85)
        + spatial_interior.loss
        + intent_penalty;

    let quality_score = (positive_total * (-negative_loss / 100.0).exp()).clamp(0.0, 100.0);

    let mut extra_defects = material.defects.clone();
    extra_defects.extend(spatial_interior.defects.clone());
    if let Some(ref ie) = intent_eval {
        extra_defects.extend(ie.defects.clone());
    }

    SignedQualityReport {
        quality_score,
        positive_total,
        negative_loss,
        material,
        roof,
        eave,
        rhythm,
        spatial_interior,
        massing_relief_axis,
        site_integration_axis,
        evaluated_buildings_count,
        non_botanical_context,
        no_eave_style,
        intent: intent_eval,
        extra_defects,
    }
}

/// Pairwise A/B comparison of two `World` states across both negative gates and positive axes.
pub fn compare_world_states(
    world_a: &World,
    world_b: &World,
    label_a: &str,
    label_b: &str,
    args: &Value,
) -> Result<Value, String> {
    let audit_a = crate::weak_mode::run_craft_audit(world_a, args)?;
    let audit_b = crate::weak_mode::run_craft_audit(world_b, args)?;

    let qa = audit_a["quality_score"].as_f64().unwrap_or(0.0);
    let qb = audit_b["quality_score"].as_f64().unwrap_or(0.0);
    let ca = audit_a["craft_score"].as_i64().unwrap_or(0);
    let cb = audit_b["craft_score"].as_i64().unwrap_or(0);
    let delta_q = ((qa - qb) * 100.0).round() / 100.0;

    let winner = if delta_q > 0.25 {
        "A"
    } else if delta_q < -0.25 {
        "B"
    } else {
        "tie"
    };

    let axes = [
        "material_coherence",
        "roof_silhouette",
        "eave_overhang",
        "rhythm_symmetry",
        "massing_relief",
        "spatial_interior",
        "site_integration",
    ];
    let mut axes_delta = serde_json::Map::new();
    let mut reasons: Vec<String> = Vec::new();
    for ax in axes {
        let va = audit_a["positive_axes"][ax].as_f64().unwrap_or(0.0);
        let vb = audit_b["positive_axes"][ax].as_f64().unwrap_or(0.0);
        let d = ((va - vb) * 1000.0).round() / 1000.0;
        axes_delta.insert(ax.to_string(), json!(d));
        if d.abs() >= 0.02 {
            let better = if d > 0.0 { label_a } else { label_b };
            reasons.push(format!("{}: {} leads by {:+.3}", ax, better, d.abs()));
        }
    }
    let loss_a = audit_a["negative_loss"].as_f64().unwrap_or(0.0);
    let loss_b = audit_b["negative_loss"].as_f64().unwrap_or(0.0);
    let loss_diff = ((loss_b - loss_a) * 100.0).round() / 100.0;
    if loss_diff.abs() >= 0.5 {
        let cleaner = if loss_diff > 0.0 { label_a } else { label_b };
        reasons.push(format!(
            "negative_loss: {} has {:.2} less defect/material penalty",
            cleaner,
            loss_diff.abs()
        ));
    }

    Ok(json!({
        "mode": "compare_variants",
        "winner": winner,
        "winner_label": match winner {
            "A" => label_a,
            "B" => label_b,
            _ => "tie",
        },
        "label_a": label_a,
        "label_b": label_b,
        "quality_score_a": qa,
        "quality_score_b": qb,
        "delta_quality_score": delta_q,
        "craft_score_a": ca,
        "craft_score_b": cb,
        "delta_craft_score": ca - cb,
        "verdict_a": audit_a["verdict"],
        "verdict_b": audit_b["verdict"],
        "axes_delta": Value::Object(axes_delta),
        "reasons": reasons,
    }))
}

/// Pairwise A/B comparison of two saved `DesignVariant` snapshots (or `"current"` live world)
/// without mutating the live `World`.
pub fn compare_saved_variants(world: &World, args: &Value) -> Result<Value, String> {
    let va_key = args
        .get("variant_a")
        .and_then(|v| v.as_str())
        .unwrap_or("current")
        .trim();
    let vb_key = args
        .get("variant_b")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "compare_variants requires `variant_b` (variant id/name, or `variant_a` + `variant_b`).".to_string())?
        .trim();

    let build_candidate = |key: &str| -> Result<(World, String), String> {
        let mut snap = world.clone_for_studio(false);
        snap.variants = world.variants.clone();
        snap.intent_ledger = world.intent_ledger.clone();
        if key.eq_ignore_ascii_case("current") {
            return Ok((snap, "current".to_string()));
        }
        let found = snap
            .variants
            .iter()
            .find(|v| v.id == key || v.name.eq_ignore_ascii_case(key))
            .map(|v| (v.id.clone(), v.name.clone()))
            .ok_or_else(|| format!("Variant '{}' not found on world '{}'.", key, world.name))?;
        let _ = crate::variants::apply_variant(&mut snap, &found.0)?;
        Ok((snap, found.1))
    };

    let (wa, la) = build_candidate(va_key)?;
    let (wb, lb) = build_candidate(vb_key)?;
    compare_world_states(&wa, &wb, &la, &lb, args)
}

// ============================================================================
// 8. CI PERTURBATION SENSITIVITY & MONOTONICITY TEST SUITE ("品味测试进 CI")
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weak_mode::run_craft_audit;
    use std::path::Path;

    /// Build a clean, grounded Jiangnan waterside pavilion (石台基 + 临水荷池 + 8 木柱 +
    /// `packed_mud` 夯土墙 + 2 格出檐凹曲举折深板岩瓦顶 + 檐枋 + 暖灯 + 真骨架园林树)
    /// used as the canonical reference fixture for CI perturbation sensitivity tests.
    fn build_reference_waterside_pavilion() -> World {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        w.begin_tx("ref_pavilion", false);

        let grass = w.palette.get_or_insert("grass_block");
        let water = w.palette.get_or_insert("water");
        let moss = w.palette.get_or_insert("moss_block");
        let gravel = w.palette.get_or_insert("coarse_dirt");
        let plinth = w.palette.get_or_insert("stone_bricks");
        let plinth_alt = w.palette.get_or_insert("mossy_stone_bricks");
        let plinth_slab = w.palette.get_or_insert("stone_brick_slab[type=bottom]");
        let pillar = w.palette.get_or_insert("stripped_spruce_log[axis=y]");
        let beam_x = w.palette.get_or_insert("stripped_spruce_log[axis=x]");
        let beam_z = w.palette.get_or_insert("stripped_spruce_log[axis=z]");
        let mud_wall = w.palette.get_or_insert("packed_mud");
        let mud_alt = w.palette.get_or_insert("mud_bricks");
        let fence = w.palette.get_or_insert("spruce_fence");
        let window = w.palette.get_or_insert("spruce_trapdoor[facing=south,half=top,open=true]");
        let roof_block = w.palette.get_or_insert("deepslate_tiles");
        let roof_slab = w.palette.get_or_insert("deepslate_tile_slab[type=bottom]");
        let roof_slab_top = w.palette.get_or_insert("deepslate_tile_slab[type=top]");
        let roof_ridge = w.palette.get_or_insert("polished_deepslate");
        let lantern = w.palette.get_or_insert("lantern[hanging=true]");
        let lily = w.palette.get_or_insert("lily_pad");

        // 1. Ground + waterside pond surrounding south/east edge (`y=63`)
        for x in -22..=22 {
            for z in -22..=22 {
                let in_pond = z >= 3 && (-14..=14).contains(&x) && (x * x + (z - 10) * (z - 10)) <= 169;
                if in_pond {
                    w.set_id(x, 61, z, plinth);
                    w.set_id(x, 62, z, water);
                    w.set_id(x, 63, z, water);
                } else {
                    let g = if (x + z).rem_euclid(7) == 0 { moss } else if (x * 3 + z).rem_euclid(11) == 0 { gravel } else { grass };
                    w.set_id(x, 63, z, g);
                }
            }
        }
        for &(lx, lz) in &[(-8, 12), (-5, 14), (6, 13), (9, 11)] {
            w.set_id(lx, 64, lz, lily);
        }

        // 2. Stepped stone plinth (`x in -6..=6, z in -5..=5, y=64`) stepping lightly over pond edge
        for x in -6i32..=6 {
            for z in -5i32..=5 {
                let b = if (x + z).rem_euclid(4) == 0 { plinth_alt } else { plinth };
                w.set_id(x, 64, z, b);
                // Grounded pier legs into pond bottom where z >= 3
                if z >= 3 && (x.abs() == 6 || x == 0) && (z == 5 || z == 3) {
                    w.set_id(x, 63, z, plinth);
                    w.set_id(x, 62, z, plinth);
                }
            }
        }
        // Plinth apron step
        for x in -7i32..=7 {
            w.set_id(x, 64, -6, plinth_slab);
        }

        // 3. Symmetrical 8-column structural grid (`x in {-5, 0, 5}`, `z in {-4, 0, 4}` perimeter = 8 posts!)
        let post_coords = [
            (-5, -4), (0, -4), (5, -4),
            (-5, 0),           (5, 0),
            (-5, 4),  (0, 4),  (5, 4),
        ];
        for &(px, pz) in &post_coords {
            for y in 65..=70 {
                w.set_id(px, y, pz, pillar);
            }
        }

        // 4. Recessed `packed_mud` walls on North/West/East + open shaded veranda on South (`z=4`)
        for y in 65..=69 {
            for x in -4i32..=4 {
                if x == 0 {
                    continue; // center column
                }
                if y == 67 && x.abs() == 2 {
                    w.set_id(x, y, -4, window);
                } else {
                    let wb = if y == 65 { mud_alt } else { mud_wall };
                    w.set_id(x, y, -4, wb);
                }
            }
            for z in -3i32..=3 {
                if z == 0 {
                    continue;
                }
                if y == 67 && z.abs() == 2 {
                    w.set_id(-5, y, z, window);
                    w.set_id(5, y, z, window);
                } else {
                    let wb = if y == 65 { mud_alt } else { mud_wall };
                    w.set_id(-5, y, z, wb);
                    w.set_id(5, y, z, wb);
                }
            }
        }
        // Veranda balustrade along south water edge
        for x in -4i32..=4 {
            if x.abs() >= 2 {
                w.set_id(x, 65, 4, fence);
            }
        }

        // 5. Eave beams (`檐枋`) connecting all columns cleanly at `y=70`
        for x in -5i32..=5 {
            w.set_id(x, 70, -4, beam_x);
            w.set_id(x, 70, 4, beam_x);
        }
        for z in -4i32..=4 {
            w.set_id(-5, 70, z, beam_z);
            w.set_id(5, 70, z, beam_z);
        }
        // Ceiling deck at y=70 (watertight interior ceiling)
        for x in -4i32..=4 {
            for z in -3i32..=3 {
                w.set_id(x, 70, z, mud_alt);
            }
        }

        // 6. Smooth concave East-Asian (`举折`) hip-gable roof with 2-block overhanging eaves
        //    Wall core: `x in -5..=5, z in -4..=4`. Roof footprint: `x in -7..=7, z in -6..=6` (2-block overhang!)
        //    Distance inward `d` from outer roof edge `0..=6` follows smooth concave curve `y(d) = 70.5 + 0.16*d^2 + 0.22*d`
        for x in -7i32..=7 {
            for z in -6i32..=6 {
                let dx_edge = (7 - x.abs()).max(0);
                let dz_edge = (6 - z.abs()).max(0);
                let d = dx_edge.min(dz_edge) as f64;
                // Gentle corner lift at the 4 diagonal wingtips (`x.abs()>=6 && z.abs()>=5`)
                let corner_lift = if x.abs() >= 6 && z.abs() >= 5 { 0.5 } else { 0.0 };
                let h_cont = 70.5 + 0.16 * d * d + 0.22 * d + corner_lift;
                let yi = h_cont.floor() as i32;
                let frac = h_cont - yi as f64;
                // Continuous watertight sheathing under slope
                for sy in 71..yi {
                    w.set_id(x, sy, z, roof_block);
                }
                if dz_edge == 6 {
                    // Main central ridge (`正脊`)
                    w.set_id(x, yi, z, roof_ridge);
                } else if frac < 0.35 {
                    w.set_id(x, yi, z, roof_slab);
                } else if frac < 0.72 {
                    w.set_id(x, yi, z, roof_slab_top);
                } else {
                    w.set_id(x, yi, z, roof_block);
                }
            }
        }

        // 7. Hanging lanterns under eave corners + veranda
        for &(lx, lz) in &[(-6, 5), (6, 5), (-6, -5), (6, -5), (-2, 4), (2, 4)] {
            w.set_id(lx, 69, lz, lantern);
        }

        // 8. Botanical trees flanking the pavilion
        let _ = crate::botanical::build_custom_tree_with_report(
            &mut w,
            &json!({"x": -14, "y": 64, "z": -10, "species": "willow", "h": 9, "seed": 11}),
        );
        let _ = crate::botanical::build_custom_tree_with_report(
            &mut w,
            &json!({"x": 14, "y": 64, "z": -9, "species": "maple", "h": 9, "seed": 23}),
        );

        w.commit_tx();
        w
    }

    #[test]
    fn test_ci_user_4state_material_degradation_monotonic_zero_saturation() {
        // Reproduces the exact 4-state experiment reported by the user:
        //   0. Baseline waterside pavilion (packed_mud walls, deepslate_tiles roof, spruce eave beams)
        //   1. Wall `packed_mud` -> `lime_concrete`
        //   2. + Roof `deepslate_tile*` -> `magenta_glazed_terracotta`
        //   3. + Eave beams `stripped_spruce_log[axis=x|z]` -> `bedrock`
        // Asserts STRICT monotonic score decrease at every single step (NO blind spots, NO saturation!).
        let baseline = build_reference_waterside_pavilion();

        let mut s1_lime = baseline.clone_for_studio(false);
        let _ = crate::ops_geom::op_replace_blocks(
            &mut s1_lime,
            &json!({ "from": "packed_mud", "to": "lime_concrete" }),
        )
        .unwrap();

        let mut s2_magenta = s1_lime.clone_for_studio(false);
        let _ = crate::ops_geom::op_replace_blocks(
            &mut s2_magenta,
            &json!({
                "from": ["deepslate_tiles", "deepslate_tile_slab"],
                "to": "magenta_glazed_terracotta",
                "preserve_state": false
            }),
        )
        .unwrap();

        let mut s3_bedrock = s2_magenta.clone_for_studio(false);
        // Replace the elevated horizontal eave beams (`y=70`) with `bedrock`
        let br = s3_bedrock.palette.get_or_insert("bedrock");
        for x in -5..=5 {
            s3_bedrock.set_id(x, 70, -4, br);
            s3_bedrock.set_id(x, 70, 4, br);
        }
        for z in -4..=4 {
            s3_bedrock.set_id(-5, 70, z, br);
            s3_bedrock.set_id(5, 70, z, br);
        }

        let r0 = run_craft_audit(&baseline, &json!({})).unwrap();
        let r1 = run_craft_audit(&s1_lime, &json!({})).unwrap();
        let r2 = run_craft_audit(&s2_magenta, &json!({})).unwrap();
        let r3 = run_craft_audit(&s3_bedrock, &json!({})).unwrap();

        let q0 = r0["quality_score"].as_f64().unwrap();
        let q1 = r1["quality_score"].as_f64().unwrap();
        let q2 = r2["quality_score"].as_f64().unwrap();
        let q3 = r3["quality_score"].as_f64().unwrap();
        let c0 = r0["craft_score"].as_i64().unwrap();
        let c1 = r1["craft_score"].as_i64().unwrap();
        let c2 = r2["craft_score"].as_i64().unwrap();
        let c3 = r3["craft_score"].as_i64().unwrap();

        println!(
            "[CI 4-State Table] baseline={:.2} ({}/{}) | +lime_concrete={:.2} ({}/{}) | +magenta_glazed={:.2} ({}/{}) | +bedrock={:.2} ({}/{})",
            q0, c0, r0["verdict"].as_str().unwrap_or("?"),
            q1, c1, r1["verdict"].as_str().unwrap_or("?"),
            q2, c2, r2["verdict"].as_str().unwrap_or("?"),
            q3, c3, r3["verdict"].as_str().unwrap_or("?"),
        );

        assert_eq!(r0["verdict"], "PASS", "Reference pavilion must PASS: {}", r0);
        assert!(
            q0 < 99.5,
            "Baseline quality_score must NOT saturate at fake 100.0 (leave headroom for genuine positive improvement), got {}",
            q0
        );
        assert!(
            q0 > q1 + 4.0 && c0 > c1,
            "lime_concrete wall in Jiangnan pavilion MUST strictly drop score (baseline={:.2}/{} vs lime={:.2}/{}): {}",
            q0, c0, q1, c1, r1
        );
        assert_ne!(
            r1["verdict"], "PASS",
            "lime_concrete wall intrusion in natural timber/mud pavilion must NOT silently PASS"
        );
        assert!(
            q1 > q2 + 4.0 && c1 > c2,
            "Adding magenta_glazed_terracotta roof MUST drop score further (lime={:.2}/{} vs +magenta={:.2}/{}): {}",
            q1, c1, q2, c2, r2
        );
        assert!(
            q2 > q3 + 3.0 && c2 > c3,
            "Adding bedrock eave beams MUST drop score further with ZERO saturation (+magenta={:.2}/{} vs +bedrock={:.2}/{}): {}",
            q2, c2, q3, c3, r3
        );
        let r3_codes: Vec<&str> = r3["defects"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|d| d["code"].as_str())
            .collect();
        assert!(
            r3_codes.contains(&"ANOMALOUS_STRUCTURAL_BLOCK"),
            "bedrock on eave beam must emit ANOMALOUS_STRUCTURAL_BLOCK: {:?}",
            r3_codes
        );
    }

    #[test]
    fn test_ci_geometric_micro_perturbations_strict_sensitivity_and_stable_ranking() {
        // The CI "taste / perturbation sensitivity" test:
        // Given a clean reference pavilion, apply 5 distinct micro-perturbations and assert:
        //   1. `quality_score(good) > quality_score(perturbed)` for EVERY single perturbation
        //   2. The exact responsible architectural axis drops on each perturbation
        //   3. Pairwise `compare_world_states(good, perturbed)` stably ranks `winner == "A"`!
        let good = build_reference_waterside_pavilion();
        let rg = run_craft_audit(&good, &json!({})).unwrap();
        let qg = rg["quality_score"].as_f64().unwrap();

        // Perturbation 1: Roof curvature ±2° kink (distort south roof slope rows breaking smooth `举折`)
        let mut p_roof_kink = good.clone_for_studio(false);
        let tile = p_roof_kink.palette.get_or_insert("deepslate_tiles");
        for x in -5..=5 {
            // Bump outer course up +2 and carve dip behind it -> kinked non-monotonic curvature
            p_roof_kink.set_id(x, 72, 5, tile);
            p_roof_kink.set_id(x, 73, 5, tile);
            p_roof_kink.set_id(x, 72, 3, 0);
            p_roof_kink.set_id(x, 73, 3, 0);
        }

        // Perturbation 2: Roof flattened into a rigid flat slab roof
        let mut p_roof_flat = good.clone_for_studio(false);
        let tile2 = p_roof_flat.palette.get_or_insert("deepslate_tiles");
        for x in -7..=7 {
            for z in -6..=6 {
                for y in 71..=79 {
                    p_roof_flat.set_id(x, y, z, if y == 71 { tile2 } else { 0 });
                }
            }
        }

        // Perturbation 3: Shift ONE column by 1 block (`(5, 4)` -> `(4, 4)` and `(-5, 0)` -> `(-5, 1)`)
        let mut p_col_shift = good.clone_for_studio(false);
        let pillar = p_col_shift.palette.get_or_insert("stripped_spruce_log[axis=y]");
        for y in 65..=69 {
            p_col_shift.set_id(5, y, 4, 0);
            p_col_shift.set_id(4, y, 4, pillar);
        }

        // Perturbation 4: Retract outer eave perimeter by 1 block (`x.abs()==7` or `z.abs()==6`)
        let mut p_eave_retract = good.clone_for_studio(false);
        for x in -7i32..=7 {
            for z in -6i32..=6 {
                if x.abs() == 7 || z.abs() == 6 {
                    for y in 70..=75 {
                        p_eave_retract.set_id(x, y, z, 0);
                    }
                }
            }
        }

        // Perturbation 5: Material downgrade (collapse distinct mud/slate/plinth into uniform cobblestone)
        let mut p_mat_down = good.clone_for_studio(false);
        let _ = crate::ops_geom::op_replace_blocks(
            &mut p_mat_down,
            &json!({
                "from": ["packed_mud", "mud_bricks", "deepslate_tiles", "deepslate_tile_slab", "polished_deepslate"],
                "to": "cobblestone",
                "preserve_state": false
            }),
        )
        .unwrap();

        let cases: [(&str, &World, &str); 5] = [
            ("roof_kink_perturbation", &p_roof_kink, "roof_silhouette"),
            ("roof_flattened", &p_roof_flat, "roof_silhouette"),
            ("column_shifted_1_block", &p_col_shift, "rhythm_symmetry"),
            ("eave_retracted_1_block", &p_eave_retract, "eave_overhang"),
            ("material_downgraded_cobble", &p_mat_down, "material_coherence"),
        ];

        for (label, perturbed, expected_axis) in cases {
            let rp = run_craft_audit(perturbed, &json!({})).unwrap();
            let qp = rp["quality_score"].as_f64().unwrap();
            let ax_g = rg["positive_axes"][expected_axis].as_f64().unwrap();
            let ax_p = rp["positive_axes"][expected_axis].as_f64().unwrap();
            println!(
                "[CI Perturbation] {:28} | good={:.2} -> pert={:.2} (delta={:+.2}) | axis {}: {:.3} -> {:.3}",
                label, qg, qp, qp - qg, expected_axis, ax_g, ax_p
            );

            assert!(
                qg > qp + 0.5,
                "[{}] Expected score(good) > score(perturbed), got good={:.2} vs perturbed={:.2}\ngood_axes={}\npert_axes={}",
                label, qg, qp, rg["positive_axes"], rp["positive_axes"]
            );
            assert!(
                ax_g > ax_p + 0.02,
                "[{}] Expected axis '{}' to strictly drop: good={:.3} vs perturbed={:.3}",
                label, expected_axis, ax_g, ax_p
            );

            let cmp = compare_world_states(&good, perturbed, "good", label, &json!({})).unwrap();
            assert_eq!(
                cmp["winner"], "A",
                "[{}] Pairwise comparator must rank good > perturbed: {}",
                label, cmp
            );
        }
    }

    #[test]
    fn test_ci_intent_ledger_reference_direction_and_variant_comparison() {
        let mut good = build_reference_waterside_pavilion();
        let intent = IntentLedger {
            thesis: Some("Jiangnan waterside timber pavilion with concave overhanging eaves".to_string()),
            material_register: Some("natural_timber_mineral".to_string()),
            forbidden_blocks: vec!["bedrock".to_string(), "*glazed_terracotta".to_string()],
            max_chroma: Some(36.0),
            min_eave_overhang: Some(1.5),
            roof_profile: Some("concave".to_string()),
            axial_symmetry: Some(true),
            water_contact: Some(true),
            reference_profile: Some(ReferenceProfile {
                target_overhang_depth: Some(1.8),
                target_roof_concavity: Some(1.3),
                target_symmetry: Some(1.0),
                ..Default::default()
            }),
            ..Default::default()
        };
        good.intent_ledger = Some(intent.clone());

        let rg = run_craft_audit(&good, &json!({})).unwrap();
        assert_eq!(
            rg["intent_report"]["intent_score"].as_f64().unwrap(),
            100.0,
            "Reference pavilion must fulfill 100% of its declared intent commitments: {}",
            rg["intent_report"]
        );

        // Save "good" as Variant A, then retract eave by 1 block and save as Variant B -> compare_saved_variants!
        let _ = crate::variants::save_variant(
            &mut good,
            &crate::variants::SaveVariantReq {
                world_id: None,
                id: Some("var_good".to_string()),
                name: "Good Eaves".to_string(),
                group: "roof_study".to_string(),
                bounds: Some([-8, 63, -7, 8, 78, 7]),
                thumbnail: String::new(),
            },
        )
        .unwrap();

        good.begin_tx("retract_eave_for_var_b", false);
        for x in -7i32..=7 {
            for z in -6i32..=6 {
                if x.abs() == 7 || z.abs() == 6 {
                    for y in 70..=75 {
                        good.set_id(x, y, z, 0);
                    }
                }
            }
        }
        good.commit_tx();

        let _ = crate::variants::save_variant(
            &mut good,
            &crate::variants::SaveVariantReq {
                world_id: None,
                id: Some("var_short".to_string()),
                name: "Retracted Eaves".to_string(),
                group: "roof_study".to_string(),
                bounds: Some([-8, 63, -7, 8, 78, 7]),
                thumbnail: String::new(),
            },
        )
        .unwrap();

        // Retracted eave must fail `min_eave_overhang: 1.5` in Intent Ledger!
        let rb = run_craft_audit(&good, &json!({})).unwrap();
        assert!(
            rb["intent_report"]["intent_score"].as_f64().unwrap() < 100.0,
            "Retracting eave by 1 block must break `min_eave_overhang` commitment: {}",
            rb["intent_report"]
        );
        assert!(
            rg["intent_report"]["reference_alignment"]["alignment_score"].as_f64().unwrap()
                > rb["intent_report"]["reference_alignment"]["alignment_score"].as_f64().unwrap(),
            "Reference alignment must move strictly closer for Good Eaves than Retracted Eaves"
        );

        // Pairwise variant comparison must select var_good without mutating live world!
        let rev_before = good.revision;
        let cmp = compare_saved_variants(
            &good,
            &json!({ "variant_a": "var_good", "variant_b": "var_short" }),
        )
        .unwrap();
        assert_eq!(good.revision, rev_before, "compare_saved_variants must be strictly read-only");
        assert_eq!(cmp["winner"], "A", "Pairwise variant comparator must pick Good Eaves: {}", cmp);
        assert!(cmp["delta_quality_score"].as_f64().unwrap() > 1.0);
    }

    #[test]
    fn test_ci_anti_gaming_chaotic_noise_never_improves_score() {
        let good = build_reference_waterside_pavilion();
        let rg = run_craft_audit(&good, &json!({})).unwrap();
        let qg = rg["quality_score"].as_f64().unwrap();

        // Spam random un-rhythmic stairs/slabs along the exterior facade
        let mut noisy = good.clone_for_studio(false);
        let spam_blocks = [
            "oak_stairs[facing=north,half=top]",
            "cobblestone_slab[type=bottom]",
            "birch_stairs[facing=east,half=bottom]",
            "granite_slab[type=top]",
            "acacia_stairs[facing=west,half=top]",
        ];
        for (i, x) in (-4i32..=4).enumerate() {
            let sid = noisy.palette.get_or_insert(spam_blocks[i % spam_blocks.len()]);
            noisy.set_id(x, 66 + (i as i32 % 3), -5, sid);
        }
        let rn = run_craft_audit(&noisy, &json!({})).unwrap();
        let qn = rn["quality_score"].as_f64().unwrap();
        assert!(
            qg > qn,
            "Dumping chaotic stair/slab spam must NEVER improve quality_score (good={:.2} vs noisy={:.2})",
            qg, qn
        );
    }

    #[test]
    fn test_ci_flat_roof_modern_and_asymmetric_intent_not_penalized() {
        // Minimalist modernist villa with stepped parapet flat roof + intentionally asymmetric upper studio wing:
        // must score strongly and PASS without being forced into a pitched symmetrical roof!
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        w.begin_tx("modern_villa", false);

        let grass = w.palette.get_or_insert("grass_block");
        let moss = w.palette.get_or_insert("moss_block");
        let gravel = w.palette.get_or_insert("coarse_dirt");
        let plinth = w.palette.get_or_insert("smooth_stone");
        let concrete = w.palette.get_or_insert("white_concrete");
        let dark_frame = w.palette.get_or_insert("gray_concrete");
        let slat = w.palette.get_or_insert("stripped_spruce_log[axis=y]");
        let glass = w.palette.get_or_insert("light_gray_stained_glass");
        let coping = w.palette.get_or_insert("smooth_stone_slab[type=bottom]");
        let lantern = w.palette.get_or_insert("sea_lantern");

        for x in -22i32..=22 {
            for z in -22i32..=22 {
                let g = if (x + z).rem_euclid(7) == 0 { moss } else if (x * 3 + z).rem_euclid(11) == 0 { gravel } else { grass };
                w.set_id(x, 63, z, g);
            }
        }
        // Stepped plinth (`x in -7..=7, z in -5..=5, y=64`)
        for x in -7..=7 {
            for z in -5..=5 {
                w.set_id(x, 64, z, plinth);
            }
        }
        // Ground floor structural grid (`x in {-6, -2, 2, 6}, z in {-4, 0, 4}`) with recessed glazing + timber slats
        for &px in &[-6, -2, 2, 6] {
            for &pz in &[-4, 4] {
                for y in 65..=69 {
                    w.set_id(px, y, pz, dark_frame);
                }
            }
        }
        for y in 65..=69 {
            for x in -5i32..=5 {
                if x == -2 || x == 2 {
                    continue;
                }
                w.set_id(x, y, -4, if y == 65 { plinth } else { concrete });
                // Walkable central entrance portal on south facade (`x in -1..=1, y in 65..=67`)
                if x.abs() <= 1 && (65..=67).contains(&y) {
                    w.set_id(x, y, 4, 0);
                } else {
                    w.set_id(x, y, 4, if (66..=68).contains(&y) { glass } else { dark_frame });
                }
            }
            for z in -3i32..=3 {
                w.set_id(-6, y, z, if z.abs() == 1 && (66..=68).contains(&y) { slat } else { concrete });
                w.set_id(6, y, z, if z.abs() == 1 && (66..=68).contains(&y) { glass } else { concrete });
            }
        }
        // Cantilevered lower roof deck (`y=70`, extending 1 block south & east) + raised parapet coping (`y=71`)
        for x in -7i32..=7 {
            for z in -5i32..=5 {
                w.set_id(x, 70, z, concrete);
                if x.abs() == 7 || z.abs() == 5 {
                    w.set_id(x, 71, z, coping);
                }
            }
        }
        // Intentionally ASYMMETRIC upper studio volume shifted to West side (`x in -6..=1, z in -4..=3, y=71..=74`)
        for y in 71..=74 {
            for x in -6..=1 {
                for z in -4..=3 {
                    let is_edge = x == -6 || x == 1 || z == -4 || z == 3;
                    if is_edge {
                        let is_corner = (x == -6 || x == 1) && (z == -4 || z == 3);
                        let b = if is_corner {
                            dark_frame
                        } else if z == 3 && (72..=73).contains(&y) {
                            glass
                        } else {
                            concrete
                        };
                        w.set_id(x, y, z, b);
                    }
                }
            }
        }
        // Upper roof deck (`y=75`) with raised parapet coping (`y=76`)
        for x in -7..=2 {
            for z in -5..=4 {
                w.set_id(x, 75, z, dark_frame);
                if x == -7 || x == 2 || z == -5 || z == 4 {
                    w.set_id(x, 76, z, coping);
                }
            }
        }
        // Embedded warm recessed lighting + garden trees (keep entry threshold clear)
        for &(lx, ly, lz) in &[(-4, 65, 5), (0, 64, 5), (4, 65, 5), (-4, 71, 4), (0, 71, 4), (4, 71, 0), (-4, 65, -5), (4, 65, -5)] {
            w.set_id(lx, ly, lz, lantern);
        }
        let _ = crate::botanical::build_custom_tree_with_report(
            &mut w,
            &json!({"x": -14, "y": 64, "z": -9, "species": "birch", "h": 8, "seed": 7}),
        );
        let _ = crate::botanical::build_custom_tree_with_report(
            &mut w,
            &json!({"x": 14, "y": 64, "z": -8, "species": "oak", "h": 8, "seed": 19}),
        );
        w.commit_tx();

        w.intent_ledger = Some(IntentLedger {
            thesis: Some("Asymmetric modernist stepped concrete villa with flat parapet terraces".to_string()),
            material_register: Some("neutral_plaster_timber".to_string()),
            roof_profile: Some("flat".to_string()),
            axial_symmetry: Some(false),
            ..Default::default()
        });

        let rm = run_craft_audit(&w, &json!({})).unwrap();
        let qm = rm["quality_score"].as_f64().unwrap();
        let roof_ax = rm["positive_axes"]["roof_silhouette"].as_f64().unwrap();
        let rhy_ax = rm["positive_axes"]["rhythm_symmetry"].as_f64().unwrap();
        println!(
            "[CI Modern Flat] quality={:.2} verdict={} roof_profile={} roof_ax={:.3} rhy_ax={:.3} intent={}",
            qm,
            rm["verdict"].as_str().unwrap_or("?"),
            rm["geometry_audit"]["roof_profile"].as_str().unwrap_or("?"),
            roof_ax,
            rhy_ax,
            rm["intent_report"]["intent_score"]
        );

        assert_eq!(rm["verdict"], "PASS", "Articulated modernist flat-roof villa must PASS: {}", rm);
        assert_eq!(rm["geometry_audit"]["roof_profile"], "flat");
        assert!(roof_ax >= 0.72, "Flat roof with parapet + terrace + intent must score >=0.72, got {:.3}", roof_ax);
        assert!(rhy_ax >= 0.70, "Asymmetric intent with clean grid must not be penalized for asymmetry, got {:.3}", rhy_ax);
        assert_eq!(rm["intent_report"]["intent_score"].as_f64().unwrap(), 100.0);

        // Sanity: stripping the parapet coping and upper terrace into a bare box must strictly lower quality_score!
        let mut bare_box = w.clone_for_studio(false);
        bare_box.intent_ledger = None;
        for x in -8..=8 {
            for z in -6..=6 {
                for y in 71..=78 {
                    bare_box.set_id(x, y, z, 0);
                }
            }
        }
        let rb = run_craft_audit(&bare_box, &json!({})).unwrap();
        let qb = rb["quality_score"].as_f64().unwrap();
        assert!(
            qm > qb + 8.0,
            "Articulated modern stepped parapet villa ({:.2}) must beat unarticulated bare flat box ({:.2})",
            qm, qb
        );
    }

    #[test]
    fn test_ci_rotated_45deg_pavilion_obb_symmetry_fairness() {
        // 45°-rotated square diamond pavilion (`|x| + |z| <= R`) where standard 2x2 PCA covariance is isotropic,
        // verifying that minimum-area OBB `PrincipalFrame` recovers exact diagonal symmetry!
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        w.begin_tx("rot45_pavilion", false);

        let grass = w.palette.get_or_insert("grass_block");
        let moss = w.palette.get_or_insert("moss_block");
        let plinth = w.palette.get_or_insert("stone_bricks");
        let plinth_slab = w.palette.get_or_insert("stone_brick_slab[type=bottom]");
        let pillar = w.palette.get_or_insert("stripped_spruce_log[axis=y]");
        let wall = w.palette.get_or_insert("packed_mud");
        let window = w.palette.get_or_insert("spruce_trapdoor[facing=south,half=top,open=true]");
        let roof = w.palette.get_or_insert("deepslate_tiles");
        let roof_slab = w.palette.get_or_insert("deepslate_tile_slab[type=bottom]");
        let roof_slab_top = w.palette.get_or_insert("deepslate_tile_slab[type=top]");
        let lantern = w.palette.get_or_insert("lantern[hanging=true]");

        for x in -20i32..=20 {
            for z in -20i32..=20 {
                w.set_id(x, 63, z, if (x + z).rem_euclid(5) == 0 { moss } else { grass });
            }
        }
        // Diamond stone plinth (`|x| + |z| <= 6`, y=64) + beveled slab apron (`|x| + |z| == 7`)
        for x in -7i32..=7 {
            for z in -7i32..=7 {
                let manh = x.abs() + z.abs();
                if manh <= 6 {
                    w.set_id(x, 64, z, plinth);
                } else if manh == 7 {
                    w.set_id(x, 64, z, plinth_slab);
                }
            }
        }
        // Diamond walls (`|x| + |z| == 5`, y=65..=69) with symmetrical perimeter timber columns,
        // recessed lattice windows & symmetrical walkable entrance portals at `(±1, ±4)`!
        let diag_cols = [(5, 0), (-5, 0), (0, 5), (0, -5), (3, 2), (-3, -2), (2, -3), (-2, 3), (3, -2), (-3, 2), (2, 3), (-2, -3)];
        for x in -5i32..=5 {
            for z in -5i32..=5 {
                if x.abs() + z.abs() == 5 {
                    let is_col = diag_cols.contains(&(x, z));
                    let is_portal = x.abs() == 1 && z.abs() == 4;
                    for y in 65..=69 {
                        let blk = if is_col {
                            pillar
                        } else if is_portal && y <= 67 {
                            0
                        } else if y == 67 {
                            window
                        } else {
                            wall
                        };
                        w.set_id(x, y, z, blk);
                    }
                    w.set_id(x, 70, z, pillar);
                }
            }
        }
        // Concave 45°-rotated diamond pyramid roof (`|x| + |z| <= 7`, 2-block overhang!)
        for x in -7i32..=7 {
            for z in -7i32..=7 {
                let manh = x.abs() + z.abs();
                if manh <= 7 {
                    let d = (7 - manh) as f64;
                    let h_cont = 70.5 + 0.14 * d * d + 0.24 * d;
                    let yi = h_cont.floor() as i32;
                    let frac = h_cont - yi as f64;
                    for sy in 71..yi {
                        w.set_id(x, sy, z, roof);
                    }
                    let top_b = if frac < 0.35 {
                        roof_slab
                    } else if frac < 0.72 {
                        roof_slab_top
                    } else {
                        roof
                    };
                    w.set_id(x, yi, z, top_b);
                }
            }
        }
        for &(lx, lz) in &[(6, 0), (-6, 0), (0, 6), (0, -6)] {
            w.set_id(lx, 69, lz, lantern);
        }
        let _ = crate::botanical::build_custom_tree_with_report(
            &mut w,
            &json!({"x": -13, "y": 64, "z": -10, "species": "willow", "h": 8, "seed": 5}),
        );
        w.commit_tx();

        let rr = run_craft_audit(&w, &json!({})).unwrap();
        let roof_sym = rr["geometry_audit"]["roof_symmetry"].as_f64().unwrap();
        let col_sym = rr["geometry_audit"]["column_symmetry"].as_f64().unwrap();
        let rhy_ax = rr["positive_axes"]["rhythm_symmetry"].as_f64().unwrap();
        println!(
            "[CI Rotated 45°] quality={:.2} verdict={} roof_sym={:.3} col_sym={:.3} rhy_ax={:.3}",
            rr["quality_score"].as_f64().unwrap(),
            rr["verdict"].as_str().unwrap_or("?"),
            roof_sym, col_sym, rhy_ax
        );
        assert_eq!(rr["verdict"], "PASS", "Symmetrical 45°-rotated pavilion must PASS: {}", rr);
        assert!(roof_sym >= 0.85, "45°-rotated diamond roof must achieve high OBB symmetry >=0.85, got {:.3}", roof_sym);
        assert!(col_sym >= 0.85, "45°-rotated diamond columns must achieve high OBB symmetry >=0.85, got {:.3}", col_sym);
        assert!(rhy_ax >= 0.72, "45°-rotated pavilion rhythm_symmetry must not be crushed, got {:.3}", rhy_ax);
    }

    #[test]
    fn test_ci_dryland_neutral_and_puddle_gaming_gives_zero_boost() {
        // Fill the waterside pond completely with natural dryland terrain -> must stay style-neutral,
        // and digging an 8-block water puddle must give ZERO free site_integration / quality boost!
        let mut dry = build_reference_waterside_pavilion();
        let grass = dry.palette.get_or_insert("grass_block");
        let moss = dry.palette.get_or_insert("moss_block");
        let dirt = dry.palette.get_or_insert("dirt");
        for x in -18i32..=18 {
            for z in 1i32..=22 {
                for y in 61..=64 {
                    let id = dry.get_id(x, y, z);
                    if id != 0 {
                        let bn = dry.palette.vis(id).base_name.as_str();
                        if bn == "water" || bn == "lily_pad" {
                            let rep = if y == 63 {
                                if (x + z).rem_euclid(5) == 0 { moss } else { grass }
                            } else if y < 63 {
                                dirt
                            } else {
                                0
                            };
                            dry.set_id(x, y, z, rep);
                        }
                    }
                }
            }
        }
        let r_dry = run_craft_audit(&dry, &json!({})).unwrap();

        let mut puddle = dry.clone_for_studio(false);
        let water = puddle.palette.get_or_insert("water");
        for x in 8..=11 {
            for z in 7..=8 {
                puddle.set_id(x, 63, z, water);
            }
        }
        let r_puddle = run_craft_audit(&puddle, &json!({})).unwrap();

        let site_dry = r_dry["positive_axes"]["site_integration"].as_f64().unwrap();
        let site_puddle = r_puddle["positive_axes"]["site_integration"].as_f64().unwrap();
        let q_dry = r_dry["quality_score"].as_f64().unwrap();
        let q_puddle = r_puddle["quality_score"].as_f64().unwrap();
        println!(
            "[CI Dryland Neutral] dry_q={:.2} site={:.3} | +puddle_q={:.2} site={:.3}",
            q_dry, site_dry, q_puddle, site_puddle
        );

        assert_eq!(r_dry["verdict"], "PASS", "Dryland pavilion must PASS cleanly without water bias: {}", r_dry);
        assert!(
            (site_dry - site_puddle).abs() < 1e-6,
            "Digging an 8-voxel puddle must grant ZERO site_integration boost ({:.4} vs {:.4})",
            site_dry, site_puddle
        );
        assert!(
            (q_dry - q_puddle).abs() < 0.05,
            "Digging a puddle must grant ZERO quality_score boost ({:.2} vs {:.2})",
            q_dry, q_puddle
        );

        // Water contact IS strictly enforced when explicitly requested via IntentLedger!
        dry.intent_ledger = Some(IntentLedger {
            water_contact: Some(true),
            ..Default::default()
        });
        let r_req = run_craft_audit(&dry, &json!({})).unwrap();
        assert!(
            r_req["intent_report"]["intent_score"].as_f64().unwrap() < 100.0,
            "Dryland build must fail explicit `water_contact=true` intent commitment"
        );
    }

    #[test]
    fn test_ci_nether_sculk_theme_no_false_positive_and_floor_bedrock_caught() {
        // (A) Predominantly Blackstone/Basalt/Crimson/Nether-Brick sanctuary with crying_obsidian & magma_block
        //     must NOT trigger false-positive anomalous or register-intrusion penalties!
        let mut nether = build_reference_waterside_pavilion();
        let _ = crate::ops_geom::op_replace_blocks(
            &mut nether,
            &json!({ "from": ["stone_bricks", "mossy_stone_bricks"], "to": "polished_blackstone_bricks", "preserve_state": false }),
        )
        .unwrap();
        let _ = crate::ops_geom::op_replace_blocks(
            &mut nether,
            &json!({ "from": ["packed_mud", "mud_bricks"], "to": "basalt", "preserve_state": false }),
        )
        .unwrap();
        let _ = crate::ops_geom::op_replace_blocks(
            &mut nether,
            &json!({ "from": "stripped_spruce_log", "to": "crimson_stem", "preserve_state": true }),
        )
        .unwrap();
        let _ = crate::ops_geom::op_replace_blocks(
            &mut nether,
            &json!({ "from": "deepslate_tiles", "to": "nether_bricks", "preserve_state": false }),
        )
        .unwrap();
        let _ = crate::ops_geom::op_replace_blocks(
            &mut nether,
            &json!({ "from": "deepslate_tile_slab", "to": "nether_brick_slab", "preserve_state": true }),
        )
        .unwrap();
        let cry = nether.palette.get_or_insert("crying_obsidian");
        let magma = nether.palette.get_or_insert("magma_block");
        for x in -3..=3 {
            nether.set_id(x, 65, -4, cry);
        }
        for x in -2..=2 {
            nether.set_id(x, 64, 0, magma);
        }
        let rn = run_craft_audit(&nether, &json!({})).unwrap();
        println!(
            "[CI Nether Theme] quality={:.2} register={} anomalous={} intrusions={}",
            rn["quality_score"].as_f64().unwrap(),
            rn["material_audit"]["dominant_register"].as_str().unwrap_or("?"),
            rn["material_audit"]["anomalous_blocks"],
            rn["material_audit"]["register_intrusions"]
        );
        assert_eq!(rn["material_audit"]["dominant_register"], "thematic_nether_sculk");
        assert!(
            rn["material_audit"]["anomalous_blocks"].as_array().unwrap().is_empty(),
            "crying_obsidian & magma_block in Nether sanctuary must NOT be flagged anomalous: {}",
            rn["material_audit"]
        );
        assert!(
            rn["material_audit"]["register_intrusions"].as_array().unwrap().is_empty(),
            "Coherent Nether sanctuary must have 0 register intrusions: {}",
            rn["material_audit"]
        );

        // (B) Hiding `bedrock` in floor (`y=63`) or plinth interior (`y=64`) MUST STILL BE CAUGHT!
        let base = build_reference_waterside_pavilion();
        let r_base = run_craft_audit(&base, &json!({})).unwrap();
        let mut floor_br = base.clone_for_studio(false);
        let br = floor_br.palette.get_or_insert("bedrock");
        for x in -1..=1 {
            for z in -1..=1 {
                floor_br.set_id(x, 63, z, br);
            }
        }
        let r_fbr = run_craft_audit(&floor_br, &json!({})).unwrap();
        assert!(
            r_fbr["material_audit"]["anomalous_blocks"]
                .as_array()
                .unwrap()
                .iter()
                .any(|e| e["block"] == "bedrock" && e["count"].as_u64().unwrap_or(0) >= 9),
            "Bedrock hidden at ground floor (y=63) must be caught with exact count >= 9: {}",
            r_fbr["material_audit"]
        );
        assert!(
            r_base["quality_score"].as_f64().unwrap() > r_fbr["quality_score"].as_f64().unwrap() + 10.0,
            "Floor-hidden bedrock must sharply penalize quality_score"
        );

        // (C) Restrained Byzantine/Silk Road glazed terracotta accent (<4%) must NOT trigger intrusion!
        let mut accent = base.clone_for_studio(false);
        let gt = accent.palette.get_or_insert("blue_glazed_terracotta");
        for x in -2..=2 {
            accent.set_id(x, 68, -4, gt);
        }
        let r_acc = run_craft_audit(&accent, &json!({})).unwrap();
        assert!(
            r_acc["material_audit"]["register_intrusions"].as_array().unwrap().is_empty(),
            "Restrained <4% glazed terracotta trim accent must be allowed without false positive: {}",
            r_acc["material_audit"]
        );
    }

    #[test]
    fn test_ci_goodhart_sombrero_brim_fence_spam_and_multi_building_eval() {
        let good = build_reference_waterside_pavilion();
        let rg = run_craft_audit(&good, &json!({})).unwrap();
        let qg = rg["quality_score"].as_f64().unwrap();
        let eave_g = rg["positive_axes"]["eave_overhang"].as_f64().unwrap();
        let rhy_g = rg["positive_axes"]["rhythm_symmetry"].as_f64().unwrap();

        // (A) Sombrero pancake brim Goodhart attack: extend an absurd 5-block wide flat overhang around the roof!
        let mut sombrero = good.clone_for_studio(false);
        let tile = sombrero.palette.get_or_insert("deepslate_tiles");
        for x in -11i32..=11 {
            for z in -10i32..=10 {
                if x.abs() > 7 || z.abs() > 6 {
                    sombrero.set_id(x, 71, z, tile);
                }
            }
        }
        let rs = run_craft_audit(&sombrero, &json!({})).unwrap();
        let qs = rs["quality_score"].as_f64().unwrap();
        let eave_s = rs["positive_axes"]["eave_overhang"].as_f64().unwrap();
        println!(
            "[CI Anti-Goodhart Sombrero] good_q={:.2} eave={:.3} | sombrero_q={:.2} eave={:.3}",
            qg, eave_g, qs, eave_s
        );
        assert!(
            eave_g > eave_s + 0.05 && qg > qs,
            "Absurd 5-block sombrero pancake brim MUST score strictly worse than balanced 2-block eave (good eave={:.3}/q={:.2} vs sombrero eave={:.3}/q={:.2})",
            eave_g, qg, eave_s, qs
        );

        // (B) Unloaded fence-spike spam attack: plant 8 grounded 3-block fence spikes along the plinth
        //     apron (`y=65..=67`, no beam/roof load resting on top) trying to farm column symmetry!
        let mut spam = good.clone_for_studio(false);
        let fence = spam.palette.get_or_insert("spruce_fence");
        for &(fx, fz) in &[(-6, -5), (-6, -3), (-6, 3), (-6, 5), (6, -5), (6, -3), (6, 3), (6, 5)] {
            for y in 65..=67 {
                spam.set_id(fx, y, fz, fence);
            }
        }
        let rf = run_craft_audit(&spam, &json!({})).unwrap();
        let qf = rf["quality_score"].as_f64().unwrap();
        let rhy_f = rf["positive_axes"]["rhythm_symmetry"].as_f64().unwrap();
        println!(
            "[CI Anti-Goodhart FenceSpam] good_q={:.2} rhy={:.3} | spam_q={:.2} rhy={:.3}",
            qg, rhy_g, qf, rhy_f
        );
        assert!(
            rhy_g > rhy_f + 0.05 && qg > qf,
            "Unloaded decorative fence-spike spam MUST strictly reduce rhythm_symmetry and quality_score (good rhy={:.3}/q={:.2} vs spam rhy={:.3}/q={:.2})",
            rhy_g, qg, rhy_f, qf
        );

        // (C) Multi-building compound coverage: stamp a second pavilion 22 blocks East (`dx = +22`)
        //     and verify BOTH buildings are evaluated and flattening ONLY the 2nd lowers compound score!
        let mut compound = good.clone_for_studio(false);
        let grass = compound.palette.get_or_insert("grass_block");
        for x in 12..=34 {
            for z in -12..=12 {
                if compound.get_id(x, 63, z) == 0 {
                    compound.set_id(x, 63, z, grass);
                }
            }
        }
        for x in -7..=7 {
            for z in -6..=6 {
                for y in 64..=78 {
                    let id = good.get_id(x, y, z);
                    if id != 0 {
                        let spec = good.palette.vis(id).full_spec.clone();
                        let nid = compound.palette.get_or_insert(&spec);
                        compound.set_id(x + 22, y, z, nid);
                    }
                }
            }
        }
        let rc_both = run_craft_audit(&compound, &json!({})).unwrap();
        let bld_cnt = rc_both["geometry_audit"]["evaluated_buildings_count"].as_u64().unwrap_or(0);

        let mut compound_flat2 = compound.clone_for_studio(false);
        let tile2 = compound_flat2.palette.get_or_insert("deepslate_tiles");
        for x in (22 - 7)..=(22 + 7) {
            for z in -6..=6 {
                for y in 71..=79 {
                    compound_flat2.set_id(x, y, z, if y == 71 { tile2 } else { 0 });
                }
            }
        }
        let rc_flat2 = run_craft_audit(&compound_flat2, &json!({})).unwrap();
        println!(
            "[CI Multi-Building] evaluated_buildings={} | both_good={:.2} -> 2nd_flattened={:.2}",
            bld_cnt,
            rc_both["quality_score"].as_f64().unwrap(),
            rc_flat2["quality_score"].as_f64().unwrap(),
        );
        assert!(
            bld_cnt >= 2,
            "Multi-building compound must evaluate >= 2 buildings, got {}",
            bld_cnt
        );
        assert!(
            rc_both["quality_score"].as_f64().unwrap() > rc_flat2["quality_score"].as_f64().unwrap() + 2.0,
            "Flattening the secondary building in a compound must strictly lower compound score ({:.2} vs {:.2})",
            rc_both["quality_score"].as_f64().unwrap(),
            rc_flat2["quality_score"].as_f64().unwrap()
        );
    }

    #[test]
    fn test_ci_solid_movie_set_shell_and_sealed_box_rejected() {
        // Closes the "surface-only movie-set facade shell" loophole:
        //  (A) Solid-filled interior MUST emit `SOLID_HOLLOWLESS_SHELL` and drop score steeply.
        //  (B) Hollow interior with every doorway walled shut MUST emit `UNREACHABLE_SEALED_INTERIOR`.
        //  (C) Monument with `intent.require_interior = Some(false)` cleanly exempts the room check.
        let good = build_reference_waterside_pavilion();
        let rg = run_craft_audit(&good, &json!({})).unwrap();
        let qg = rg["quality_score"].as_f64().unwrap();
        assert_eq!(rg["spatial_audit"]["entry_connected"], true);
        assert!(rg["positive_axes"]["spatial_interior"].as_f64().unwrap() >= 0.85);

        // (A) Solid movie-set facade shell (fill interior `x in -4..=4, z in -3..=3, y in 65..=69`)
        let mut solid = good.clone_for_studio(false);
        let fill = solid.palette.get_or_insert("packed_mud");
        for x in -4..=4 {
            for z in -3..=3 {
                for y in 65..=69 {
                    solid.set_id(x, y, z, fill);
                }
            }
        }
        let rs = run_craft_audit(&solid, &json!({})).unwrap();
        let qs = rs["quality_score"].as_f64().unwrap();
        let rs_codes: Vec<&str> = rs["defects"].as_array().unwrap().iter().filter_map(|d| d["code"].as_str()).collect();
        println!(
            "[CI Solid Shell] good={:.2} sp={:.3} | solid={:.2} sp={:.3} codes={:?}",
            qg,
            rg["positive_axes"]["spatial_interior"].as_f64().unwrap(),
            qs,
            rs["positive_axes"]["spatial_interior"].as_f64().unwrap(),
            rs_codes
        );
        assert!(rs_codes.contains(&"SOLID_HOLLOWLESS_SHELL"), "Solid facade shell must emit SOLID_HOLLOWLESS_SHELL: {:?}", rs_codes);
        assert_ne!(rs["verdict"], "PASS");
        assert!(qg > qs + 15.0, "Solid movie-set shell must score much lower ({:.2} vs {:.2})", qg, qs);

        // (B) Hermetically sealed hollow box (wall shut the south veranda `z = 4`)
        let mut sealed = good.clone_for_studio(false);
        let mud = sealed.palette.get_or_insert("packed_mud");
        for x in -4..=4 {
            if x == 0 {
                continue;
            }
            for y in 65..=69 {
                sealed.set_id(x, y, 4, mud);
            }
        }
        let rseal = run_craft_audit(&sealed, &json!({})).unwrap();
        let qseal = rseal["quality_score"].as_f64().unwrap();
        let seal_codes: Vec<&str> = rseal["defects"].as_array().unwrap().iter().filter_map(|d| d["code"].as_str()).collect();
        println!(
            "[CI Sealed Box] good={:.2} | sealed={:.2} sp={:.3} codes={:?}",
            qg, qseal, rseal["positive_axes"]["spatial_interior"].as_f64().unwrap(), seal_codes
        );
        assert!(seal_codes.contains(&"UNREACHABLE_SEALED_INTERIOR"), "Sealed hollow box must emit UNREACHABLE_SEALED_INTERIOR: {:?}", seal_codes);
        assert_ne!(rseal["verdict"], "PASS");
        assert!(qg > qseal + 10.0, "Sealed box must score strictly lower ({:.2} vs {:.2})", qg, qseal);

        // (C) Explicit `require_interior = Some(false)` exempts solid monuments cleanly
        solid.intent_ledger = Some(IntentLedger {
            require_interior: Some(false),
            ..Default::default()
        });
        let rmon = run_craft_audit(&solid, &json!({})).unwrap();
        let mon_codes: Vec<&str> = rmon["defects"].as_array().unwrap().iter().filter_map(|d| d["code"].as_str()).collect();
        assert!(!mon_codes.contains(&"SOLID_HOLLOWLESS_SHELL"), "require_interior=false must exempt solid monument: {:?}", mon_codes);
    }

    #[test]
    fn test_ci_arid_desert_temple_zero_trees_and_crenellated_keep_no_eave_bias() {
        // (A) Arid desert sandstone temple with ZERO foliage blocks sitting on sand/sandstone:
        //     must PASS cleanly without being forced to plant fake trees!
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut desert = World::new(&assets);
        desert.begin_tx("desert_temple", false);
        let sand = desert.palette.get_or_insert("sand");
        let sandstone = desert.palette.get_or_insert("sandstone");
        let smooth_sand = desert.palette.get_or_insert("smooth_sandstone");
        let cut_sand = desert.palette.get_or_insert("cut_sandstone");
        let terracotta = desert.palette.get_or_insert("orange_terracotta");
        let slab = desert.palette.get_or_insert("smooth_sandstone_slab[type=bottom]");
        let stairs = desert.palette.get_or_insert("sandstone_stairs[facing=south,half=bottom]");
        let wall_post = desert.palette.get_or_insert("sandstone_wall");
        let lantern = desert.palette.get_or_insert("lantern");

        for x in -20i32..=20 {
            for z in -20i32..=20 {
                // Solid sandstone bedrock under desert sand so gravity checks pass cleanly!
                desert.set_id(x, 62, z, sandstone);
                let g = if (x + z).rem_euclid(6) == 0 { sandstone } else { sand };
                desert.set_id(x, 63, z, g);
            }
        }
        // Stepped sandstone plinth (`x in -6..=6, z in -5..=5, y=64`)
        for x in -6i32..=6 {
            for z in -5i32..=5 {
                desert.set_id(x, 64, z, smooth_sand);
            }
        }
        // Crenellated / stepped fortress walls (`x in -5..=5, z in -4..=4, y=65..=70`) with contrasting piers,
        // recessed terracotta frieze, open south archway, and ZERO overhanging eaves!
        let piers = [(-5, -4), (0, -4), (5, -4), (-5, 0), (5, 0), (-5, 4), (5, 4)];
        for y in 65..=70 {
            for x in -5i32..=5 {
                for z in -4i32..=4 {
                    if x.abs() == 5 || z.abs() == 4 {
                        // South entrance portal (`x in -1..=1, z == 4, y in 65..=68`)
                        if z == 4 && x.abs() <= 1 && y <= 68 {
                            continue;
                        }
                        let b = if piers.contains(&(x, z)) {
                            cut_sand
                        } else if y == 68 {
                            terracotta
                        } else if y == 67 && (x.abs() == 2 || z.abs() == 2) {
                            wall_post
                        } else {
                            sandstone
                        };
                        desert.set_id(x, y, z, b);
                    }
                }
            }
        }
        // Protruding buttress pilasters on ALL 4 facades (breaking flat wall panels) + entry steps (`stairs`)
        for &(bx, bz) in &[
            (-6, -4), (6, -4), (-6, 0), (6, 0), (-6, 4), (6, 4),
            (-5, -5), (0, -5), (5, -5), (-5, 5), (5, 5),
        ] {
            for y in 65..=70 {
                desert.set_id(bx, y, bz, smooth_sand);
            }
            desert.set_id(bx, 71, bz, slab);
        }
        for x in -2..=2 {
            desert.set_id(x, 64, 6, stairs);
        }
        // Flat wallwalk roof deck (`y=71`) with alternating medieval/desert merlon battlements (`y=72`)!
        for x in -5i32..=5 {
            for z in -4i32..=4 {
                desert.set_id(x, 71, z, smooth_sand);
                if x.abs() == 5 || z.abs() == 4 {
                    if (x + z).rem_euclid(2) == 0 {
                        desert.set_id(x, 72, z, cut_sand);
                        desert.set_id(x, 73, z, slab);
                    } else {
                        desert.set_id(x, 72, z, slab);
                    }
                }
            }
        }
        // Lighting braziers/lanterns (ZERO trees or leaves!)
        for &(lx, ly, lz) in &[(-3, 65, 5), (3, 65, 5), (-3, 65, -5), (3, 65, -5), (-3, 72, 0), (3, 72, 0), (0, 72, -2), (0, 72, 2)] {
            desert.set_id(lx, ly, lz, lantern);
        }
        desert.commit_tx();

        desert.intent_ledger = Some(IntentLedger {
            thesis: Some("Arid crenellated sandstone fortress temple with zero trees and flush battlements".to_string()),
            biome_context: Some("arid".to_string()),
            eave_style: Some("crenellated".to_string()),
            roof_profile: Some("crenellated".to_string()),
            ..Default::default()
        });

        let rd = run_craft_audit(&desert, &json!({})).unwrap();
        let d_codes: Vec<&str> = rd["defects"].as_array().unwrap().iter().filter_map(|d| d["code"].as_str()).collect();
        println!(
            "[CI Arid Crenellated Keep] quality={:.2} verdict={} roof_profile={} no_eave={} non_botanical={} defects={:?}",
            rd["quality_score"].as_f64().unwrap(),
            rd["verdict"].as_str().unwrap_or("?"),
            rd["geometry_audit"]["roof_profile"].as_str().unwrap_or("?"),
            rd["geometry_audit"]["no_eave_style"],
            rd["geometry_audit"]["non_botanical_context"],
            d_codes
        );
        assert_eq!(rd["verdict"], "PASS", "Arid crenellated temple with 0 trees and 0 eaves must PASS: {}", rd);
        assert_eq!(rd["geometry_audit"]["non_botanical_context"], true);
        assert_eq!(rd["geometry_audit"]["no_eave_style"], true);
        assert_eq!(rd["geometry_audit"]["roof_profile"], "crenellated");
        assert!(!d_codes.contains(&"NO_BOTANICAL_LANDSCAPE"));
        assert!(!d_codes.contains(&"LACKS_BREATHABLE_GREY_SPACE"));
        assert!(rd["quality_score"].as_f64().unwrap() >= 76.0);
    }

    #[test]
    fn test_ci_tectonic_inversion_end_exotic_intrusion_and_minimalist_palette() {
        let good = build_reference_waterside_pavilion();
        let rg = run_craft_audit(&good, &json!({})).unwrap();
        let qg = rg["quality_score"].as_f64().unwrap();
        let vh_g = rg["material_audit"]["vertical_hierarchy"].as_f64().unwrap();

        // (A) Tectonic upside-down inversion: swap grounded stone_bricks plinth (`y=64`) to light `oak_planks`,
        //     and swap upper walls to heavy `stone_bricks` -> heavy stone resting on wood planks!
        let mut inverted = good.clone_for_studio(false);
        let planks = inverted.palette.get_or_insert("oak_planks");
        let stone = inverted.palette.get_or_insert("stone_bricks");
        for x in -6..=6 {
            for z in -5..=5 {
                inverted.set_id(x, 64, z, planks);
            }
        }
        for x in -5..=5 {
            for z in -4..=4 {
                for y in 65..=69 {
                    let id = inverted.get_id(x, y, z);
                    if id != 0 && inverted.palette.vis(id).base_name == "packed_mud" {
                        inverted.set_id(x, y, z, stone);
                    }
                }
            }
        }
        let rinv = run_craft_audit(&inverted, &json!({})).unwrap();
        let vh_inv = rinv["material_audit"]["vertical_hierarchy"].as_f64().unwrap();
        println!(
            "[CI Tectonic Inversion] good_vh={:.2} q={:.2} | inverted_vh={:.2} q={:.2}",
            vh_g, qg, vh_inv, rinv["quality_score"].as_f64().unwrap()
        );
        assert!(
            vh_g > vh_inv + 0.25 && qg > rinv["quality_score"].as_f64().unwrap() + 2.0,
            "Planks foundation supporting heavy stone walls must strictly penalize vertical_hierarchy ({:.2} vs {:.2})",
            vh_g, vh_inv
        );

        // (B) End-dimension exotic intrusion (`purpur_block` dropped into natural Jiangnan pavilion)
        let mut purp = good.clone_for_studio(false);
        let _ = crate::ops_geom::op_replace_blocks(
            &mut purp,
            &json!({ "from": "packed_mud", "to": "purpur_block", "preserve_state": false }),
        )
        .unwrap();
        let rpurp = run_craft_audit(&purp, &json!({})).unwrap();
        let p_codes: Vec<&str> = rpurp["defects"].as_array().unwrap().iter().filter_map(|d| d["code"].as_str()).collect();
        println!(
            "[CI End Exotic Intrusion] good={:.2} | +purpur={:.2} codes={:?}",
            qg, rpurp["quality_score"].as_f64().unwrap(), p_codes
        );
        assert!(
            p_codes.contains(&"MATERIAL_REGISTER_INTRUSION"),
            "purpur_block intruding into natural timber/stone pavilion must trigger MATERIAL_REGISTER_INTRUSION: {:?}",
            p_codes
        );
        assert_ne!(rpurp["verdict"], "PASS", "End-exotic purpur_block intrusion must block PASS");
        assert!(
            qg > rpurp["quality_score"].as_f64().unwrap() + 6.0,
            "End-exotic purpur_block intrusion must strictly drop quality_score ({:.2} vs {:.2})",
            qg,
            rpurp["quality_score"].as_f64().unwrap()
        );
    }

    #[test]
    fn test_ci_fake_outer_fence_cage_with_top_rail_blocked() {
        // Adversarial bypass attempt: plant grounded 3-block fence posts along the outer plinth AND
        // connect their tops with a 1-block-wide wooden plank rail (`y=68`) to trick `top_supported`!
        let good = build_reference_waterside_pavilion();
        let rg = run_craft_audit(&good, &json!({})).unwrap();
        let qg = rg["quality_score"].as_f64().unwrap();
        let rhy_g = rg["positive_axes"]["rhythm_symmetry"].as_f64().unwrap();

        let mut cage = good.clone_for_studio(false);
        let fence = cage.palette.get_or_insert("spruce_fence");
        let rail = cage.palette.get_or_insert("spruce_planks");
        for &fx in &[-6i32, 6] {
            for &fz in &[-5i32, -3, -1, 1, 3, 5] {
                for y in 65..=67 {
                    cage.set_id(fx, y, fz, fence);
                }
            }
            // Thin 1-block-wide floating top rail linking the fake outer fence cage
            for fz in -5i32..=5 {
                cage.set_id(fx, 68, fz, rail);
            }
        }
        let rc = run_craft_audit(&cage, &json!({})).unwrap();
        let qc = rc["quality_score"].as_f64().unwrap();
        let rhy_c = rc["positive_axes"]["rhythm_symmetry"].as_f64().unwrap();
        println!(
            "[CI Fake Fence Cage] good_q={:.2} rhy={:.3} | cage_q={:.2} rhy={:.3}",
            qg, rhy_g, qc, rhy_c
        );
        assert!(
            rhy_g > rhy_c + 0.05 && qg > qc,
            "Fake outer fence-cage with 1D top rail MUST still be penalized (good rhy={:.3}/q={:.2} vs cage rhy={:.3}/q={:.2})",
            rhy_g, qg, rhy_c, qc
        );
    }
}
