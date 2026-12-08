//! User-declared Intent Ledger, reference profile targets, and verifiable commitment evaluator.

use super::{
    EaveOverhangReport, MaterialCoherenceReport, RhythmSymmetryReport, RoofSilhouetteReport,
    glob_match,
};
use crate::color_gradient::{lab_to_lch, resolve_stop_lab};
use crate::world::World;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;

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
    /// Explicitly declare intentional rotated / oblique building orientation (`true` relieves global
    /// axis-aligned bilateral asymmetry penalties in `rhythm_symmetry` while keeping bay & load-path checks).
    #[serde(default)]
    pub rotation: Option<bool>,
    /// Explicitly declare an intentional asymmetric multi-building cluster / complex (`true` relieves
    /// global bounding-box bilateral symmetry penalties in `rhythm_symmetry`, evaluating dominant-facade
    /// rhythm, column grid alignment, and load-path continuity instead).
    #[serde(default)]
    pub cluster: Option<bool>,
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
            && self.rotation.is_none()
            && self.cluster.is_none()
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
            "arid"
                | "desert"
                | "arctic"
                | "snow"
                | "tundra"
                | "nether"
                | "end"
                | "industrial"
                | "interior"
                | "minimal"
                | "scifi"
                | "cyberpunk"
        ) {
            return true;
        }
        if matches!(
            c.as_str(),
            "temperate" | "garden" | "forest" | "lush" | "tropical"
        ) {
            return false;
        }
    }
    if matches!(
        dominant_register,
        "thematic_nether_sculk" | "thematic_end_exotic"
    ) {
        return true;
    }
    let g = dom_ground_block
        .strip_prefix("minecraft:")
        .unwrap_or(dom_ground_block);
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
                if id != 0
                    && (world.palette.vis(id).is_water || world.palette.vis(id).is_waterlogged)
                {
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
                mat.natural_share >= 0.90
                    && mat.register_intrusions.is_empty()
                    && mat.anomalous_blocks.is_empty()
            }
            "natural_mineral" => {
                mat.dominant_register == "natural_mineral"
                    && mat.register_intrusions.is_empty()
                    && mat.anomalous_blocks.is_empty()
            }
            "natural_timber" => {
                mat.dominant_register == "natural_timber"
                    && mat.register_intrusions.is_empty()
                    && mat.anomalous_blocks.is_empty()
            }
            "neutral_plaster_timber" => {
                mat.natural_share >= 0.90
                    && mat.register_intrusions.is_empty()
                    && mat.anomalous_blocks.is_empty()
            }
            "nether_sculk" | "thematic_nether_sculk" => {
                mat.dominant_register == "thematic_nether_sculk" && mat.anomalous_blocks.is_empty()
            }
            "end_exotic" | "thematic_end_exotic" => {
                mat.dominant_register == "thematic_end_exotic" && mat.anomalous_blocks.is_empty()
            }
            "ornate_ceramic" => {
                mat.register_intrusions.is_empty() && mat.anomalous_blocks.is_empty()
            }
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
            if intent
                .forbidden_blocks
                .iter()
                .any(|pat| glob_match(pat, bn))
            {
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
            details.insert(
                "lightness_range_err".to_string(),
                json!(((mat.lightness_range - tlr).abs() * 10.0).round() / 10.0),
            );
        }
        if let Some(tov) = rp.target_overhang_depth {
            let s = (1.0 - (eave.mean_projection_depth - tov).abs() / 2.5).clamp(0.0, 1.0);
            terms.push(s);
            details.insert(
                "overhang_depth_err".to_string(),
                json!(((eave.mean_projection_depth - tov).abs() * 100.0).round() / 100.0),
            );
        }
        if let Some(tc) = rp.target_roof_concavity {
            let s = (1.0 - (roof.concavity_ratio - tc).abs() / 1.5).clamp(0.0, 1.0);
            terms.push(s);
            details.insert(
                "concavity_err".to_string(),
                json!(((roof.concavity_ratio - tc).abs() * 100.0).round() / 100.0),
            );
        }
        if let Some(ts) = rp.target_symmetry {
            let s = (1.0 - (rhythm.column_symmetry - ts).abs()).clamp(0.0, 1.0);
            terms.push(s);
            details.insert(
                "symmetry_err".to_string(),
                json!(((rhythm.column_symmetry - ts).abs() * 100.0).round() / 100.0),
            );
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
