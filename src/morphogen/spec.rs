use serde::Serialize;
use serde_json::Value;
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize)]
pub struct BuildError {
    pub code: String,
    pub message: String,
    pub path: String,
    pub hints: Vec<String>,
}

const VALID_FUNCTIONS: &[&str] = &[
    "dwelling",
    "bathhouse",
    "shrine",
    "storage",
    "workshop",
    "tavern",
    "gatehouse",
    "watchtower",
    "bridge",
    "market",
    "school",
    "tomb",
];
const VALID_ERAS: &[&str] = &[
    "primitive",
    "premodern",
    "early_modern",
    "modern",
    "contemporary",
];
const VALID_REGIONS: &[&str] = &[
    "east_asian",
    "mediterranean",
    "northern_europe",
    "desert",
    "tropical",
    "alpine",
];
const VALID_CONSTRUCTIONS: &[&str] = &["timber", "stone", "brick", "rammed_earth", "mixed"];
const VALID_COLOR_TEMPS: &[&str] = &["cool", "neutral", "warm"];
const VALID_ROUGHNESS: &[&str] = &["clean", "weathered", "ruined"];
const VALID_BIOMES: &[&str] = &[
    "plains",
    "forest",
    "taiga",
    "desert",
    "savanna",
    "jungle",
    "mountains",
    "swamp",
    "badlands",
    "snowy",
];
const VALID_SLOPE_SHAPES: &[&str] = &["concave", "straight", "convex"];
const VALID_WINDS: &[&str] = &["N", "NE", "E", "SE", "S", "SW", "W", "NW"];

#[derive(Debug, Clone)]
pub struct ValidatedSpec {
    pub seed: u64,
    pub project_name: String,
    pub functions: Vec<String>,
    pub era: String,
    pub region: String,
    pub construction: String,
    pub ornament_density: f32,
    pub color_temperature: String,
    pub roughness: String,
    pub h_w: f32,
    pub w_d: f32,
    pub eave_depth_ratio: f32,
    pub roof_pitch_deg: f32,
    pub opening_density: f32,
    pub footprint_m2: f32,
    pub floors: i32,
    pub max_height_blocks: i32,
    pub modules: Option<i32>,
    pub biome: String,
    pub slope_pct: f32,
    pub slope_shape: String,
    pub keep_volume: bool,
    pub max_cut_blocks: i32,
    pub recognition_target: f32,
    pub aesthetic_target: f32,
    pub habitability_target: f32,
    pub closure_target: f32,
    pub occlusion_target: f32,
    pub vanilla_only: bool,
    pub no_redstone: bool,
    pub max_blocks: usize,
    pub optical_refinement: bool,
    pub settlement_layout: bool,
    pub interior: bool,
    pub ruin_mode: bool,
}

fn spec_err(path: &str, msg: impl Into<String>, hint: impl Into<String>) -> BuildError {
    BuildError {
        code: "E_SPEC_INVALID".into(),
        message: msg.into(),
        path: path.into(),
        hints: vec![hint.into()],
    }
}

fn req_enum(
    obj: &Value,
    key: &str,
    base_path: &str,
    allowed: &[&str],
    errs: &mut Vec<BuildError>,
) -> String {
    let p = format!("{}/{}", base_path, key);
    match obj.get(key) {
        None => {
            errs.push(spec_err(
                base_path,
                format!("'{}' is a required property", key),
                format!("Allowed values: {:?}", allowed),
            ));
            String::new()
        }
        Some(v) => match v.as_str() {
            Some(s) if allowed.contains(&s) => s.to_string(),
            Some(s) => {
                errs.push(spec_err(
                    &p,
                    format!("'{}' is not one of {:?}", s, allowed),
                    format!("Use one of {:?}", allowed),
                ));
                String::new()
            }
            None => {
                errs.push(spec_err(
                    &p,
                    "Expected string enum",
                    format!("Allowed values: {:?}", allowed),
                ));
                String::new()
            }
        },
    }
}

fn req_num(
    obj: &Value,
    key: &str,
    base_path: &str,
    lo: f64,
    hi: f64,
    errs: &mut Vec<BuildError>,
) -> f32 {
    let p = format!("{}/{}", base_path, key);
    match obj.get(key) {
        None => {
            errs.push(spec_err(
                base_path,
                format!("'{}' is a required property", key),
                format!("Provide a number in [{}..={}]", lo, hi),
            ));
            0.0
        }
        Some(v) => match v.as_f64() {
            Some(x) if x >= lo && x <= hi => x as f32,
            Some(x) => {
                errs.push(spec_err(
                    &p,
                    format!("{} is out of bounds [{}..={}]", x, lo, hi),
                    format!("Clamp to [{}..={}]", lo, hi),
                ));
                0.0
            }
            None => {
                errs.push(spec_err(
                    &p,
                    "Expected numeric value",
                    format!("Provide a number in [{}..={}]", lo, hi),
                ));
                0.0
            }
        },
    }
}

/// Strict validator enforcing Morphogen `BuildingSpec` JSON Schema (draft 2020-12, §10.3 & §10.6).
pub fn validate_building_spec(spec: &Value) -> Result<ValidatedSpec, Vec<BuildError>> {
    let mut errs: Vec<BuildError> = Vec::new();
    if !spec.is_object() {
        return Err(vec![spec_err(
            "",
            "BuildingSpec must be a JSON object",
            "Pass a valid BuildingSpec JSON object",
        )]);
    }

    // 1. spec_version == "1.0"
    match spec.get("spec_version").and_then(|v| v.as_str()) {
        Some("1.0") => {}
        Some(other) => errs.push(spec_err(
            "/spec_version",
            format!("'{}' does not match const '1.0'", other),
            "Set spec_version to \"1.0\"",
        )),
        None => errs.push(spec_err(
            "",
            "'spec_version' is a required property",
            "Set spec_version to \"1.0\"",
        )),
    }

    // 2. seed >= 0
    let seed = match spec.get("seed").and_then(|v| v.as_i64()) {
        Some(s) if s >= 0 => s as u64,
        Some(s) => {
            errs.push(spec_err(
                "/seed",
                format!("{} is less than minimum 0", s),
                "Provide non-negative integer seed",
            ));
            0
        }
        None => {
            errs.push(spec_err(
                "",
                "'seed' is a required property",
                "Provide deterministic integer seed >= 0",
            ));
            0
        }
    };

    let project_name = spec
        .get("project_name")
        .and_then(|v| v.as_str())
        .unwrap_or("morphogen_build")
        .chars()
        .take(64)
        .collect::<String>();

    // 3. function array (1..=4 unique valid enums)
    let mut functions = Vec::new();
    match spec.get("function").and_then(|v| v.as_array()) {
        None => errs.push(spec_err(
            "",
            "'function' is a required property",
            format!("Provide 1..4 of {:?}", VALID_FUNCTIONS),
        )),
        Some(arr) => {
            if arr.is_empty() || arr.len() > 4 {
                errs.push(spec_err(
                    "/function",
                    format!("function length {} must be in 1..=4", arr.len()),
                    "Provide 1..4 unique FunctionType entries",
                ));
            }
            let mut seen = HashSet::new();
            for (i, item) in arr.iter().enumerate() {
                match item.as_str() {
                    Some(s) if VALID_FUNCTIONS.contains(&s) => {
                        if !seen.insert(s) {
                            errs.push(spec_err(
                                &format!("/function/{}", i),
                                format!("duplicate function '{}'", s),
                                "function items must be unique",
                            ));
                        } else {
                            functions.push(s.to_string());
                        }
                    }
                    Some(s) => errs.push(spec_err(
                        &format!("/function/{}", i),
                        format!("'{}' is not one of {:?}", s, VALID_FUNCTIONS),
                        "Use a registered §5.2 FunctionType enum",
                    )),
                    None => errs.push(spec_err(
                        &format!("/function/{}", i),
                        "Expected string FunctionType",
                        "Use a registered FunctionType enum",
                    )),
                }
            }
        }
    }

    // 4. style_vec (6 semantic + 4 mandatory pure-geometry signifiers!)
    let (mut era, mut region, mut construction, mut color_temperature, mut roughness) = (
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
    );
    let (
        mut ornament_density,
        mut h_w,
        mut w_d,
        mut eave_depth_ratio,
        mut roof_pitch_deg,
        mut opening_density,
    ) = (0.45f32, 0.7f32, 1.5f32, 0.25f32, 30.0f32, 0.25f32);
    if let Some(sv) = spec.get("style_vec").filter(|v| v.is_object()) {
        era = req_enum(sv, "era", "/style_vec", VALID_ERAS, &mut errs);
        region = req_enum(sv, "region", "/style_vec", VALID_REGIONS, &mut errs);
        construction = req_enum(
            sv,
            "construction",
            "/style_vec",
            VALID_CONSTRUCTIONS,
            &mut errs,
        );
        ornament_density = req_num(sv, "ornament_density", "/style_vec", 0.0, 1.0, &mut errs);
        color_temperature = req_enum(
            sv,
            "color_temperature",
            "/style_vec",
            VALID_COLOR_TEMPS,
            &mut errs,
        );
        roughness = req_enum(sv, "roughness", "/style_vec", VALID_ROUGHNESS, &mut errs);
        if let Some(mr) = sv.get("mass_ratio").filter(|v| v.is_object()) {
            h_w = req_num(mr, "h_w", "/style_vec/mass_ratio", 0.3, 6.0, &mut errs);
            w_d = req_num(mr, "w_d", "/style_vec/mass_ratio", 0.3, 6.0, &mut errs);
        } else {
            errs.push(spec_err(
                "/style_vec",
                "'mass_ratio' is a required property",
                "Provide {\"h_w\": 0.3..6, \"w_d\": 0.3..6} (Risk 1 pure geometry)",
            ));
        }
        eave_depth_ratio = req_num(sv, "eave_depth_ratio", "/style_vec", 0.0, 0.6, &mut errs);
        roof_pitch_deg = req_num(sv, "roof_pitch_deg", "/style_vec", 0.0, 70.0, &mut errs);
        opening_density = req_num(sv, "opening_density", "/style_vec", 0.0, 0.9, &mut errs);
    } else {
        errs.push(spec_err(
            "",
            "'style_vec' is a required property",
            "Provide 10-field StyleVector (6 semantic + 4 mandatory pure-geometry dims)",
        ));
    }

    // 5. scale
    let (mut footprint_m2, mut floors, mut max_height_blocks, mut modules) =
        (256.0f32, 2i32, 24i32, None);
    if let Some(sc) = spec.get("scale").filter(|v| v.is_object()) {
        footprint_m2 = req_num(sc, "footprint_m2", "/scale", 9.0, 20000.0, &mut errs);
        floors = req_num(sc, "floors", "/scale", 1.0, 12.0, &mut errs).round() as i32;
        max_height_blocks =
            req_num(sc, "max_height_blocks", "/scale", 4.0, 120.0, &mut errs).round() as i32;
        if let Some(m) = sc.get("modules") {
            match m.as_i64() {
                Some(v) if (1..=40).contains(&v) => modules = Some(v as i32),
                _ => errs.push(spec_err(
                    "/scale/modules",
                    "modules must be integer in 1..=40",
                    "Provide 1..=40",
                )),
            }
        }
    } else {
        errs.push(spec_err(
            "",
            "'scale' is a required property",
            "Provide footprint_m2, floors, max_height_blocks",
        ));
    }

    // 6. site
    let (mut biome, mut slope_shape) = (String::new(), String::new());
    let mut slope_pct = 0.0f32;
    let mut keep_volume = true;
    let mut max_cut_blocks = 5i32;
    if let Some(st) = spec.get("site").filter(|v| v.is_object()) {
        biome = req_enum(st, "biome", "/site", VALID_BIOMES, &mut errs);
        slope_pct = req_num(st, "slope_pct", "/site", 0.0, 100.0, &mut errs);
        slope_shape = req_enum(st, "slope_shape", "/site", VALID_SLOPE_SHAPES, &mut errs);
        if let Some(w) = st.get("prevailing_wind").and_then(|v| v.as_str())
            && !VALID_WINDS.contains(&w)
        {
            errs.push(spec_err(
                "/site/prevailing_wind",
                format!("'{}' is not one of {:?}", w, VALID_WINDS),
                "Use compass N/NE/E/SE/S/SW/W/NW",
            ));
        }
        if let Some(ov) = st.get("terrain_overrides").filter(|v| v.is_object()) {
            if let Some(kv) = ov.get("keep_volume").and_then(|v| v.as_bool()) {
                keep_volume = kv;
            }
            if let Some(mc) = ov.get("max_cut_blocks").and_then(|v| v.as_i64()) {
                if (0..=20).contains(&mc) {
                    max_cut_blocks = mc as i32;
                } else {
                    errs.push(spec_err(
                        "/site/terrain_overrides/max_cut_blocks",
                        format!("{} out of 0..=20", mc),
                        "Clamp max_cut_blocks to 0..=20",
                    ));
                }
            }
        }
    } else {
        errs.push(spec_err(
            "",
            "'site' is a required property",
            "Provide biome, slope_pct (0..=100), slope_shape",
        ));
    }

    // 7. perception_targets
    let (mut recognition_target, mut aesthetic_target, mut habitability_target) =
        (0.80f32, 0.80f32, 0.70f32);
    let (mut closure_target, mut occlusion_target) = (0.20f32, 0.30f32);
    if let Some(pt) = spec.get("perception_targets").filter(|v| v.is_object()) {
        recognition_target = req_num(
            pt,
            "recognition_equivalence",
            "/perception_targets",
            0.0,
            1.0,
            &mut errs,
        );
        aesthetic_target = req_num(
            pt,
            "aesthetic_transcendence",
            "/perception_targets",
            0.0,
            1.0,
            &mut errs,
        );
        if let Some(h) = pt.get("habitability").and_then(|v| v.as_f64()) {
            if (0.0..=1.0).contains(&h) {
                habitability_target = h as f32;
            } else {
                errs.push(spec_err(
                    "/perception_targets/habitability",
                    "habitability out of 0..=1",
                    "Use 0.0..=1.0",
                ));
            }
        }
        if let Some(c) = pt.get("closure_ratio_target").and_then(|v| v.as_f64()) {
            if (0.0..=0.5).contains(&c) {
                closure_target = c as f32;
            } else {
                errs.push(spec_err(
                    "/perception_targets/closure_ratio_target",
                    "closure_ratio_target out of 0..=0.5",
                    "Recommended 0.15..=0.25 (§6.3)",
                ));
            }
        }
        if let Some(o) = pt.get("occlusion_ratio_target").and_then(|v| v.as_f64()) {
            if (0.0..=0.8).contains(&o) {
                occlusion_target = o as f32;
            } else {
                errs.push(spec_err(
                    "/perception_targets/occlusion_ratio_target",
                    "occlusion_ratio_target out of 0..=0.8",
                    "Recommended 0.20..=0.50 with open sightline (§6.3)",
                ));
            }
        }
    } else {
        errs.push(spec_err(
            "",
            "'perception_targets' is a required property",
            "Provide recognition_equivalence and aesthetic_transcendence",
        ));
    }

    // 8. constraints
    let (mut vanilla_only, mut no_redstone, mut max_blocks) = (true, true, 200_000usize);
    if let Some(cs) = spec.get("constraints").filter(|v| v.is_object()) {
        match cs.get("vanilla_materials_only").and_then(|v| v.as_bool()) {
            Some(b) => vanilla_only = b,
            None => errs.push(spec_err(
                "/constraints",
                "'vanilla_materials_only' is a required property",
                "Set boolean true/false",
            )),
        }
        if let Some(nr) = cs.get("no_redstone").and_then(|v| v.as_bool()) {
            no_redstone = nr;
        }
        if let Some(mb) = cs.get("max_blocks").and_then(|v| v.as_u64()) {
            if (100..=2_000_000).contains(&mb) {
                max_blocks = mb as usize;
            } else {
                errs.push(spec_err(
                    "/constraints/max_blocks",
                    "max_blocks out of 100..=2000000",
                    "Provide integer in 100..=2000000",
                ));
            }
        }
    } else {
        errs.push(spec_err(
            "",
            "'constraints' is a required property",
            "Provide constraints.vanilla_materials_only",
        ));
    }

    // 9. optional_modules (optical_refinement strictly defaults to false per Risk 3!)
    let om = spec.get("optional_modules").filter(|v| v.is_object());
    let optical_refinement = om
        .and_then(|m| m.get("optical_refinement"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let settlement_layout = om
        .and_then(|m| m.get("settlement_layout"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let interior = om
        .and_then(|m| m.get("interior"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let ruin_mode = om
        .and_then(|m| m.get("ruin_mode"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    if !errs.is_empty() {
        return Err(errs);
    }

    Ok(ValidatedSpec {
        seed,
        project_name,
        functions,
        era,
        region,
        construction,
        ornament_density,
        color_temperature,
        roughness,
        h_w,
        w_d,
        eave_depth_ratio,
        roof_pitch_deg,
        opening_density,
        footprint_m2,
        floors,
        max_height_blocks,
        modules,
        biome,
        slope_pct,
        slope_shape,
        keep_volume,
        max_cut_blocks,
        recognition_target,
        aesthetic_target,
        habitability_target,
        closure_target,
        occlusion_target,
        vanilla_only,
        no_redstone,
        max_blocks,
        optical_refinement,
        settlement_layout,
        interior,
        ruin_mode,
    })
}

// ============================================================================
// P1: Chapter 6 & 8 Perception Auditor (`audit_perception`)
//   - Strict Closure Ratio (留白度) vs Occlusion Ratio (遮挡度) Separation (C1/C2/C3)
//   - Scale Anchor Integrity (§7.3)
//   - Prototype Silhouette IoU (§8 B1)
//   - Figure-Ground CIELAB ΔE + G0/G1/G2/G3 Arbitration (§1.3)
// ============================================================================
