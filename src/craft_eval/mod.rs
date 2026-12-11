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
//!     strictly reduce `structural_score` (internal regression baseline) at every step.
//!   - MUST stay style-neutral when evaluating low-chroma neutral plasters (`white_concrete`,
//!     `light_gray_concrete`, `calcite`, etc.) and allow explicit overrides via `IntentLedger`.
//!   - Read-only evaluation and pairwise `compare_variants` MUST NOT mutate the live `World`.
//! - **Boundaries & caveats**: Geometric axes analyze voxel occupancy inside the detected
//!   architectural bounding box (excluding terrain base, water, and foliage). Very small props
//!   (`< 40` architectural blocks) have limited column/roof signal and use neutral fallbacks.

use crate::palette::BlockShape;
use crate::world::World;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};

pub mod fixer;
pub mod geometry;
pub mod intent;
pub mod material;
pub mod spatial;

#[cfg(test)]
mod tests;

pub use fixer::{CraftFixReq, FixDefectReport, is_auto_fixable_code, run_craft_fix};

pub use geometry::{
    EaveOverhangReport, RhythmSymmetryReport, RoofSilhouetteReport, evaluate_eave_overhang,
    evaluate_rhythm_symmetry, evaluate_roof_silhouette,
};
pub use intent::{
    IntentEvalReport, IntentLedger, ReferenceProfile, evaluate_intent_ledger,
    is_non_botanical_context,
};
pub use material::{
    MaterialCoherenceReport, MaterialRegister, classify_material_register,
    evaluate_material_coherence, is_anomalous_non_arch_block, is_strictly_anomalous_block,
    is_thematic_end_exotic_block, is_thematic_nether_sculk_block,
};
pub use spatial::{SpatialInteriorReport, evaluate_spatial_interior};

#[inline]
pub fn finite_or_zero(v: f64) -> f64 {
    if v.is_finite() { v } else { 0.0 }
}

pub(super) fn glob_match(pat: &str, text: &str) -> bool {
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
        "grass_block"
            | "dirt"
            | "coarse_dirt"
            | "rooted_dirt"
            | "podzol"
            | "mycelium"
            | "moss_block"
            | "sand"
            | "gravel"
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
    if !world.palette.has_canopy_blocks {
        return false;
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
    // Tree trunks, buttress roots, boughs, and twigs (`*_wood`, `*_log`, `*_fence`, wooden `*_slab` in canopy):
    // recognized physically when directly topped by or adjacent to a leaf/wart canopy with no roof masonry above.
    let is_wood_twig_slab = bn.ends_with("_slab")
        && matches!(
            bn,
            "oak_slab"
                | "spruce_slab"
                | "birch_slab"
                | "jungle_slab"
                | "acacia_slab"
                | "dark_oak_slab"
                | "mangrove_slab"
                | "cherry_slab"
                | "pale_oak_slab"
                | "bamboo_slab"
                | "crimson_slab"
                | "warped_slab"
        );
    if bn.ends_with("_wood") || bn.ends_with("_log") || bn.ends_with("_fence") || is_wood_twig_slab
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

#[inline]
fn is_natural_hill_rock(bn: &str) -> bool {
    matches!(
        bn,
        "stone"
            | "andesite"
            | "diorite"
            | "granite"
            | "deepslate"
            | "tuff"
            | "snow_block"
            | "packed_ice"
            | "ice"
    )
}

fn has_soil_or_snow_cap_above(world: &World, x: i32, y: i32, z: i32) -> bool {
    for dy in 1..=5 {
        let aid = world.get_id(x, y + dy, z);
        if aid == 0 {
            return false;
        }
        let abn = world.palette.vis(aid).base_name.as_str();
        if matches!(
            abn,
            "grass_block"
                | "dirt"
                | "coarse_dirt"
                | "podzol"
                | "snow"
                | "snow_block"
                | "sand"
                | "red_sand"
                | "gravel"
        ) {
            return true;
        }
        if !is_natural_hill_rock(abn) {
            return false;
        }
    }
    false
}

pub(super) fn is_arch_voxel(world: &World, x: i32, y: i32, z: i32, id: u16, ground_y: i32) -> bool {
    if id == 0 || y <= ground_y {
        return false;
    }
    let vis = world.palette.vis(id);
    if vis.is_water || matches!(vis.shape, BlockShape::Fluid { .. }) {
        return false;
    }
    let bn = vis.base_name.as_str();
    if is_nature_or_terrain(bn) {
        return false;
    }
    if is_natural_hill_rock(bn) {
        if let Some(ab) = world.arch_edit_bounds
            && (x < ab[0] || x > ab[3] || y < ab[1] || y > ab[4] || z < ab[2] || z > ab[5])
        {
            return false;
        }
        if has_soil_or_snow_cap_above(world, x, y, z) {
            return false;
        }
    }
    !is_botanical_tree_voxel(world, x, y, z, ground_y)
}

/// 2D principal orientation frame of a building footprint estimated via minimum-area
/// oriented bounding box (works reliably for BOTH rectangles and 45°-rotated squares!).
#[derive(Debug, Clone, Copy)]
pub(super) struct PrincipalFrame {
    cx: f64,
    cz: f64,
    ux: f64,
    uz: f64,
    vx: f64,
    vz: f64,
    is_orthogonal: bool,
}

pub(super) fn estimate_principal_frame(cols: &[(i32, i32)]) -> PrincipalFrame {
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
pub(super) fn discover_arch_components(
    world: &World,
    eff_bounds: [i32; 6],
    ground_y: i32,
) -> Vec<([i32; 6], usize)> {
    let [x0, y0, z0, x1, y1, z1] = eff_bounds;
    let min_cx = x0.div_euclid(16);
    let max_cx = x1.div_euclid(16);
    let min_cz = z0.div_euclid(16);
    let max_cz = z1.div_euclid(16);
    let min_sy = y0.div_euclid(16);
    let max_sy = y1.div_euclid(16);

    // Chunk-accelerated exact `stride = 1` architectural column discovery (skips 100% of empty chunks
    // and empty sections so 512x512 multi-building worlds discover every building with exact bounds!).
    let mut occ_cols: HashMap<(i32, i32), (i32, i32)> = HashMap::new();
    for (&(cx, cz), col) in &world.chunks {
        if cx < min_cx || cx > max_cx || cz < min_cz || cz > max_cz || col.non_air == 0 {
            continue;
        }
        let base_x = cx * 16;
        let base_z = cz * 16;
        let lx0 = (x0 - base_x).clamp(0, 15) as usize;
        let lx1 = (x1 - base_x).clamp(0, 15) as usize;
        let lz0 = (z0 - base_z).clamp(0, 15) as usize;
        let lz1 = (z1 - base_z).clamp(0, 15) as usize;

        for (&sy, sec) in col.sections.range(min_sy..=max_sy) {
            if sec.non_air == 0 {
                continue;
            }
            let base_y = sy * 16;
            let ly0 = (y0 - base_y).clamp(0, 15) as usize;
            let ly1 = (y1 - base_y).clamp(0, 15) as usize;
            for ly in ly0..=ly1 {
                let y = base_y + ly as i32;
                for lz in lz0..=lz1 {
                    let z = base_z + lz as i32;
                    for lx in lx0..=lx1 {
                        let id = sec.get(lx, ly, lz);
                        if id == 0 {
                            continue;
                        }
                        let x = base_x + lx as i32;
                        if is_arch_voxel(world, x, y, z, id, ground_y) {
                            occ_cols
                                .entry((x, z))
                                .and_modify(|(cmin, cmax)| {
                                    *cmin = (*cmin).min(y);
                                    *cmax = (*cmax).max(y);
                                })
                                .or_insert((y, y));
                        }
                    }
                }
            }
        }
    }
    if occ_cols.is_empty() {
        return vec![(eff_bounds, 1)];
    }

    let mut visited: HashSet<(i32, i32)> = HashSet::with_capacity(occ_cols.len());
    let mut comps: Vec<Vec<(i32, i32)>> = Vec::new();
    let mut sorted_keys: Vec<(i32, i32)> = occ_cols.keys().copied().collect();
    sorted_keys.sort_unstable();
    for start in sorted_keys {
        if !visited.insert(start) {
            continue;
        }
        let mut comp = Vec::new();
        let mut q = VecDeque::new();
        q.push_back(start);
        while let Some((cx, cz)) = q.pop_front() {
            comp.push((cx, cz));
            for dx in [-1i32, 0, 1] {
                for dz in [-1i32, 0, 1] {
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
    let min_keep = (largest * 8 / 100).clamp(16, 48);
    let mut out: Vec<([i32; 6], usize)> = Vec::new();
    for comp in comps.into_iter().take(12) {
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

pub(super) fn is_nature_or_terrain(bn: &str) -> bool {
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
                "value_histogram": {
                    "dark_pct": (self.material.dark_value_pct * 10.0).round() / 10.0,
                    "mid_pct": (self.material.mid_value_pct * 10.0).round() / 10.0,
                    "light_pct": (self.material.light_value_pct * 10.0).round() / 10.0,
                    "active_tiers": self.material.active_value_tiers,
                },
                "accent_area_pct": (self.material.accent_area_pct * 10.0).round() / 10.0,
                "local_16x16_materials": {
                    "mean": (self.material.mean_materials_per_16x16 * 10.0).round() / 10.0,
                    "max": self.material.max_materials_per_16x16,
                    "mean_families": (self.material.mean_families_per_16x16 * 10.0).round() / 10.0,
                    "max_families": self.material.max_families_per_16x16,
                },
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
                "roof_eave_y": (self.roof.eave_y * 10.0).round() / 10.0,
                "roof_mean_pitch_deg": (self.roof.mean_pitch_deg * 10.0).round() / 10.0,
                "roof_concavity_ratio": (self.roof.concavity_ratio * 100.0).round() / 100.0,
                "roof_reversal_rate": (self.roof.reversal_rate * 1000.0).round() / 1000.0,
                "roof_kink_energy": (self.roof.kink_energy * 1000.0).round() / 1000.0,
                "roof_symmetry": (self.roof.roof_symmetry * 1000.0).round() / 1000.0,
                "eave_mean_projection": (self.eave.mean_projection_depth * 100.0).round() / 100.0,
                "eave_p90_projection": (self.eave.p90_projection_depth * 100.0).round() / 100.0,
                "eave_overhang_area_ratio": (self.eave.overhang_area_ratio * 1000.0).round() / 1000.0,
                "detected_columns": self.rhythm.detected_columns,
                "column_symmetry": (self.rhythm.column_symmetry * 1000.0).round() / 1000.0,
                "dominant_facade_symmetry": (self.rhythm.dominant_facade_symmetry * 1000.0).round() / 1000.0,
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
                "sealed_rooms_count": self.spatial_interior.sealed_rooms_count,
                "sealed_room_bounds": self.spatial_interior.sealed_room_bounds,
                "unreachable_upper_floors_count": self.spatial_interior.unreachable_upper_floors_count,
                "unreachable_floor_bounds": self.spatial_interior.unreachable_upper_floor_bounds,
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

pub fn evaluate_signed_quality(
    world: &World,
    inp: &PositiveQualityInput<'_>,
) -> SignedQualityReport {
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
        let total_area: f64 = components
            .iter()
            .map(|(_, a)| *a as f64)
            .sum::<f64>()
            .max(1.0);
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

    // Axis 6 (Orthogonal Spatial & Interior Walkability — closes solid movie-set facade shell loophole
    // AND evaluates ALL distinct buildings in multi-building / 512x512 complexes!)
    let spatial_interior = if components.len() <= 1 {
        evaluate_spatial_interior(world, primary_bounds, inp.ground_y, inp.intent)
    } else {
        let mut combined =
            evaluate_spatial_interior(world, primary_bounds, inp.ground_y, inp.intent);
        let mut total_weight = if combined.applicable {
            combined.interior_cols.max(1) as f64
        } else {
            0.0
        };
        let mut axis_acc = if combined.applicable {
            combined.axis_score * total_weight
        } else {
            0.0
        };
        let mut headroom_acc = if combined.applicable && combined.walkable_cells > 0 {
            combined.mean_headroom * combined.walkable_cells as f64
        } else {
            0.0
        };
        let mut hollow_acc = if combined.applicable {
            combined.interior_hollow_ratio * combined.interior_cols as f64
        } else {
            0.0
        };
        let mut has_solid_defect = combined
            .defects
            .iter()
            .any(|d| d["code"].as_str() == Some("SOLID_HOLLOWLESS_SHELL"));
        let mut any_sealed_building = !combined.entry_connected && combined.applicable;
        if any_sealed_building && combined.sealed_room_bounds.is_empty() {
            combined.sealed_room_bounds.push(primary_bounds);
            combined.sealed_rooms_count = combined.sealed_room_bounds.len();
        }
        for &(cb, _area) in components.iter().skip(1).take(11) {
            let cs = evaluate_spatial_interior(world, cb, inp.ground_y, inp.intent);
            if !cs.applicable {
                continue;
            }
            let wt = cs.interior_cols.max(1) as f64;
            if !combined.applicable {
                combined.applicable = true;
            }
            total_weight += wt;
            axis_acc += cs.axis_score * wt;
            headroom_acc += cs.mean_headroom * cs.walkable_cells as f64;
            hollow_acc += cs.interior_hollow_ratio * cs.interior_cols as f64;
            combined.interior_cols += cs.interior_cols;
            combined.walkable_cells += cs.walkable_cells;
            combined.reachable_cells += cs.reachable_cells;
            combined.loss = combined.loss.max(cs.loss);
            if cs
                .defects
                .iter()
                .any(|d| d["code"].as_str() == Some("SOLID_HOLLOWLESS_SHELL"))
                && !has_solid_defect
            {
                has_solid_defect = true;
                for d in &cs.defects {
                    if d["code"].as_str() == Some("SOLID_HOLLOWLESS_SHELL") {
                        combined.defects.push(d.clone());
                    }
                }
            }
            if !cs.entry_connected {
                any_sealed_building = true;
                if cs.sealed_room_bounds.is_empty() {
                    if !combined.sealed_room_bounds.contains(&cb) {
                        combined.sealed_room_bounds.push(cb);
                    }
                } else {
                    for b in cs.sealed_room_bounds {
                        if !combined.sealed_room_bounds.contains(&b) {
                            combined.sealed_room_bounds.push(b);
                        }
                    }
                }
            }
            for ub in cs.unreachable_upper_floor_bounds {
                if !combined.unreachable_upper_floor_bounds.contains(&ub) {
                    combined.unreachable_upper_floor_bounds.push(ub);
                }
            }
        }
        if total_weight > 0.0 {
            combined.axis_score = (axis_acc / total_weight).clamp(0.0, 1.0);
            combined.interior_hollow_ratio =
                (hollow_acc / combined.interior_cols.max(1) as f64).clamp(0.0, 1.0);
            combined.mean_headroom = if combined.walkable_cells > 0 {
                headroom_acc / combined.walkable_cells as f64
            } else {
                0.0
            };
        }
        combined.sealed_rooms_count = combined.sealed_room_bounds.len();
        combined.unreachable_upper_floors_count = combined.unreachable_upper_floor_bounds.len();
        combined.entry_connected = !any_sealed_building;
        if any_sealed_building && !has_solid_defect {
            combined.loss = combined.loss.max(12.0);
            combined
                .defects
                .retain(|d| d["code"].as_str() != Some("UNREACHABLE_SEALED_INTERIOR"));
            combined.defects.push(json!({
                "code": "UNREACHABLE_SEALED_INTERIOR",
                "severity": "fixable",
                "interior_cols": combined.interior_cols,
                "walkable_cells": combined.walkable_cells,
                "reachable_cells": combined.reachable_cells,
                "sealed_rooms_count": combined.sealed_rooms_count.max(1),
                "sealed_room_bounds": combined.sealed_room_bounds,
                "message": format!(
                    "Detected {} sealed building chamber(s) across the multi-building complex ({} walkable cells, {} reachable) without a walkable exterior entrance.",
                    combined.sealed_rooms_count.max(1),
                    combined.walkable_cells,
                    combined.reachable_cells
                )
            }));
        }
        if combined.unreachable_upper_floors_count > 0 && !has_solid_defect {
            combined.loss = combined.loss.max(10.0);
            combined
                .defects
                .retain(|d| d["code"].as_str() != Some("UNREACHABLE_UPPER_FLOOR"));
            combined.defects.push(json!({
                "code": "UNREACHABLE_UPPER_FLOOR",
                "severity": "fixable",
                "blocking": true,
                "unreachable_upper_floors_count": combined.unreachable_upper_floors_count,
                "unreachable_floor_bounds": combined.unreachable_upper_floor_bounds,
                "message": format!(
                    "Detected {} unreachable upper story chamber(s) across the building complex without a walkable staircase or ladder.",
                    combined.unreachable_upper_floors_count
                )
            }));
        }
        combined
    };

    // Axis 5: 3D Massing & Relief (anti-gaming coherence-weighted!)
    let relief_norm = (inp.facade_relief_score as f64 / 75.0).clamp(0.0, 1.0);
    let tier_norm = (inp.silhouette_tiers.min(4) as f64 / 4.0).clamp(0.0, 1.0);
    let non_box_norm = ((1.0 - inp.footprint_boxiness).clamp(0.0, 0.55) / 0.45).clamp(0.0, 1.0);
    let coh_factor = (1.0 - ((inp.chaotic_subblock_pct - 20.0).max(0.0) / 55.0)).clamp(0.15, 1.0);
    let sculpt_norm = (inp.subblock_sculpt_pct / 28.0).clamp(0.0, 1.0) * coh_factor;
    let spam_drop = (inp.liveliness_spam_penalty as f64 / 30.0).clamp(0.0, 0.85);
    let massing_relief_axis =
        (relief_norm * 0.35 + tier_norm * 0.25 + non_box_norm * 0.20 + sculpt_norm * 0.20
            - spam_drop)
            .clamp(0.0, 1.0);

    // Axis 7: Site Integration (biome-context-aware: arid/arctic/nether/industrial/interior contexts
    // redistribute foliage weight onto lighting & varied ground so desert temples never plant fake trees!)
    let non_botanical_context = is_non_botanical_context(
        inp.intent,
        inp.dom_ground_block,
        &material.dominant_register,
    );
    let light_norm = (inp.light_sources as f64 / 12.0).clamp(0.0, 1.0);
    let foliage_norm = (inp.foliage_blocks as f64 / 80.0).clamp(0.0, 1.0);
    let ground_norm = if inp.ground_is_monotone_stone {
        0.15
    } else {
        1.0
    };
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
            .map(|s| {
                matches!(
                    s.trim().to_ascii_lowercase().as_str(),
                    "flat" | "dome" | "crenellated"
                )
            })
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

    let intent_eval = inp.intent.filter(|i| !i.is_empty()).map(|il| {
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

    let intent_penalty = intent_eval
        .as_ref()
        .map(|i| i.unfulfilled_penalty)
        .unwrap_or(0.0);
    // Continuous, strictly monotonic, NON-SATURATING attenuation:
    // Using smooth exponential decay `positive_total * exp(-negative_loss / 100.0)` ensures:
    //   1. No ceiling saturation at 100 (positive axes span realistic ~50..96 headroom).
    //   2. No floor saturation at 0: stacking 1st, 2nd, 3rd category errors (`lime_concrete` ->
    //      `+magenta_glazed_terracotta` -> `+bedrock`) ALWAYS strictly reduces `quality_score`!
    let positive_total = finite_or_zero(positive_total).clamp(0.0, 100.0);
    let negative_loss = finite_or_zero(
        (material.chroma_outlier_loss * 0.48)
            + (material.register_intrusion_loss * 0.55)
            + (material.anomalous_block_loss * 1.35)
            + (inp.structural_defect_loss * 0.85)
            + spatial_interior.loss
            + intent_penalty,
    )
    .max(0.0);

    let quality_score =
        finite_or_zero(positive_total * (-negative_loss / 100.0).exp()).clamp(0.0, 100.0);
    let massing_relief_axis = finite_or_zero(massing_relief_axis).clamp(0.0, 1.0);
    let site_integration_axis = finite_or_zero(site_integration_axis).clamp(0.0, 1.0);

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

/// Pairwise A/B comparison of two `World` states across objective structural defect budgets
/// (plus optional offline `structural_score` deltas when `OURANIX_BENCHMARK_SCORING=1`).
pub fn compare_world_states(
    world_a: &World,
    world_b: &World,
    label_a: &str,
    label_b: &str,
    args: &Value,
) -> Result<Value, String> {
    compare_world_states_with_bench(
        world_a,
        world_b,
        label_a,
        label_b,
        args,
        crate::weak_mode::benchmark_scoring_enabled(),
    )
}

pub fn compare_world_states_for_bench(
    world_a: &World,
    world_b: &World,
    label_a: &str,
    label_b: &str,
    args: &Value,
) -> Result<Value, String> {
    compare_world_states_with_bench(world_a, world_b, label_a, label_b, args, true)
}

fn compare_world_states_with_bench(
    world_a: &World,
    world_b: &World,
    label_a: &str,
    label_b: &str,
    args: &Value,
    include_benchmark_score: bool,
) -> Result<Value, String> {
    let audit_a =
        crate::weak_mode::run_craft_audit_with_options(world_a, args, include_benchmark_score)?;
    let audit_b =
        crate::weak_mode::run_craft_audit_with_options(world_b, args, include_benchmark_score)?;

    let blk_a = audit_a["blocking_defects"]
        .as_array()
        .map(|a| a.len())
        .unwrap_or(0);
    let blk_b = audit_b["blocking_defects"]
        .as_array()
        .map(|a| a.len())
        .unwrap_or(0);
    let adv_a = audit_a["advisories"]
        .as_array()
        .map(|a| a.len())
        .unwrap_or(0);
    let adv_b = audit_b["advisories"]
        .as_array()
        .map(|a| a.len())
        .unwrap_or(0);

    let mut reasons: Vec<String> = Vec::new();
    if blk_a != blk_b {
        let cleaner = if blk_a < blk_b { label_a } else { label_b };
        reasons.push(format!(
            "blocking_defects: {} has fewer blocking structural defects ({} vs {})",
            cleaner,
            blk_a.min(blk_b),
            blk_a.max(blk_b)
        ));
    }
    if adv_a != adv_b {
        let cleaner = if adv_a < adv_b { label_a } else { label_b };
        reasons.push(format!(
            "advisories: {} has fewer structural advisories ({} vs {})",
            cleaner,
            adv_a.min(adv_b),
            adv_a.max(adv_b)
        ));
    }

    let mut out = json!({
        "mode": "compare_variants",
        "label_a": label_a,
        "label_b": label_b,
        "verdict_a": audit_a["verdict"],
        "verdict_b": audit_b["verdict"],
        "blocking_defects_a": blk_a,
        "blocking_defects_b": blk_b,
        "advisories_a": adv_a,
        "advisories_b": adv_b,
        "defect_budget_a": audit_a["defect_budget"],
        "defect_budget_b": audit_b["defect_budget"],
        "reasons": reasons,
    });

    if include_benchmark_score {
        let sa = audit_a["structural_score"].as_f64().unwrap_or(0.0);
        let sb = audit_b["structural_score"].as_f64().unwrap_or(0.0);
        let delta_s = ((sa - sb) * 100.0).round() / 100.0;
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
        for ax in axes {
            let va = audit_a["positive_axes"][ax].as_f64().unwrap_or(0.0);
            let vb = audit_b["positive_axes"][ax].as_f64().unwrap_or(0.0);
            let d = ((va - vb) * 1000.0).round() / 1000.0;
            axes_delta.insert(ax.to_string(), json!(d));
        }
        out["structural_score_a"] = json!(sa);
        out["structural_score_b"] = json!(sb);
        out["delta_structural_score"] = json!(delta_s);
        out["axes_delta"] = Value::Object(axes_delta);
    }

    Ok(out)
}

/// Pairwise A/B comparison of two saved `DesignVariant` snapshots (or `"current"` live world)
/// without mutating the live `World`.
pub fn compare_saved_variants(world: &World, args: &Value) -> Result<Value, String> {
    compare_saved_variants_with_bench(world, args, crate::weak_mode::benchmark_scoring_enabled())
}

pub fn compare_saved_variants_for_bench(world: &World, args: &Value) -> Result<Value, String> {
    compare_saved_variants_with_bench(world, args, true)
}

fn compare_saved_variants_with_bench(
    world: &World,
    args: &Value,
    include_benchmark_score: bool,
) -> Result<Value, String> {
    let va_key = args
        .get("variant_a")
        .and_then(|v| v.as_str())
        .unwrap_or("current")
        .trim();
    let vb_key = args
        .get("variant_b")
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            "compare_variants requires `variant_b` (variant id/name, or `variant_a` + `variant_b`)."
                .to_string()
        })?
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
    compare_world_states_with_bench(&wa, &wb, &la, &lb, args, include_benchmark_score)
}
