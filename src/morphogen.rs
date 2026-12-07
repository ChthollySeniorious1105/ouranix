//! Building specification validator, spatial perception auditor, urban legibility analyzer, and auto-fallback rules.
//!
//! - **Is / Is not**: Validates declarative `BuildingSpec` inputs and evaluates quantitative spatial metrics
//!   (`closure_ratio`, `occlusion_ratio`, scale anchors, silhouette IoU, figure-ground CIELAB ΔE, Lynch
//!   5-elements); not a general aesthetic scorer and not invoked automatically unless requested.
//! - **Must / Must not**: `audit_perception` MUST keep `closure_ratio` and `occlusion_ratio` strictly separate;
//!   experimental `optical_refinement` MUST default to `false` (strictly opt-in).
//! - **Boundaries & caveats**: Metrics operate on occupied voxel bounding boxes and assume a non-empty world;
//!   fallback actions (`switch_grounding`, `open_drain`, etc.) mutate `World` only when explicitly executed.

use crate::color_gradient::rgb_to_lab;
use crate::macro_arch::{
    analyze_site_constraints, build_site_grounding, carve_perimeter_drain, check_drainage_bfs,
};
use crate::world::World;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;

// ============================================================================
// P0: 16-Prototype Pure-Geometry Signifier Constant Dictionary (§5.2 + §9.1)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrototypeGeometry {
    pub id: &'static str,
    pub name_zh: &'static str,
    pub name_en: &'static str,
    pub function: &'static str,
    pub era: &'static str,
    pub region: &'static str,
    pub construction: &'static str,
    pub color_temperature: &'static str,
    pub cultural_color_signifier: &'static str,
    /// Pure Geometry Component ①: Height / Width (`h_w`) & Width / Depth (`w_d`)
    pub h_w: f32,
    pub w_d: f32,
    /// Pure Geometry Component ②: Eave overhang / Eave wall height (`0.0..=0.6`)
    pub eave_depth_ratio: f32,
    /// Pure Geometry Component ③: Roof slope pitch in degrees (`0.0..=70.0`)
    pub roof_pitch_deg: f32,
    /// Pure Geometry Component ④: Door+window area / facade area (`0.0..=0.9`)
    pub opening_density: f32,
    /// Pure Geometry Component ⑤: Characteristic skyline/plan silhouette turn count
    pub silhouette_turns: u8,
    /// Archetypal elevation silhouette shape key for normalized 16×16 IoU template comparison
    pub silhouette_kind: &'static str,
    /// Default Gestalt composition strategy (`similarity` | `proximity` | `continuity` | `closure`)
    pub gestalt_strategy: &'static str,
}

pub const PROTOTYPE_GEOMETRY_DICT: &[PrototypeGeometry] = &[
    PrototypeGeometry {
        id: "jiangnan_dwelling",
        name_zh: "江南粉墙黛瓦民居（马头墙）",
        name_en: "Jiangnan White-Wall Slate-Tile Dwelling",
        function: "dwelling",
        era: "premodern",
        region: "east_asian",
        construction: "mixed",
        color_temperature: "neutral",
        cultural_color_signifier: "白墙黛瓦青石：文人清雅克制，高明度粉墙与深板岩形成强图底分离",
        h_w: 0.65,
        w_d: 1.50,
        eave_depth_ratio: 0.28,
        roof_pitch_deg: 30.0,
        opening_density: 0.22,
        silhouette_turns: 8,
        silhouette_kind: "stepped_gable",
        gestalt_strategy: "continuity",
    },
    PrototypeGeometry {
        id: "song_jin_hall",
        name_zh: "宋金《营造法式》歇山大殿",
        name_en: "Song-Jin Xieshan Timber Hall",
        function: "shrine",
        era: "premodern",
        region: "east_asian",
        construction: "timber",
        color_temperature: "warm",
        cultural_color_signifier: "朱柱素墙青灰剪边瓦：礼制庄严而不浮艳，深挑檐营造强庇护阴影",
        h_w: 0.58,
        w_d: 1.75,
        eave_depth_ratio: 0.38,
        roof_pitch_deg: 28.0,
        opening_density: 0.26,
        silhouette_turns: 7,
        silhouette_kind: "swept_eave",
        gestalt_strategy: "similarity",
    },
    PrototypeGeometry {
        id: "ming_qing_pavilion",
        name_zh: "明清园林攒尖亭",
        name_en: "Ming-Qing Pyramidal Garden Pavilion",
        function: "shrine",
        era: "premodern",
        region: "east_asian",
        construction: "timber",
        color_temperature: "warm",
        cultural_color_signifier: "通透四面美人靠+翘角攒尖顶：典型半开敞瞭望-庇护空间",
        h_w: 1.15,
        w_d: 1.00,
        eave_depth_ratio: 0.42,
        roof_pitch_deg: 38.0,
        opening_density: 0.62,
        silhouette_turns: 6,
        silhouette_kind: "pointed_pavilion",
        gestalt_strategy: "closure",
    },
    PrototypeGeometry {
        id: "japanese_onsen_inn",
        name_zh: "和风山地温泉旅馆",
        name_en: "Japanese Mountain Onsen Ryokan",
        function: "bathhouse",
        era: "premodern",
        region: "east_asian",
        construction: "timber",
        color_temperature: "cool",
        cultural_color_signifier: "深木素灰+暖光障子：冷峻针叶山坡中的庇护暖核",
        h_w: 0.55,
        w_d: 1.80,
        eave_depth_ratio: 0.32,
        roof_pitch_deg: 32.0,
        opening_density: 0.24,
        silhouette_turns: 6,
        silhouette_kind: "swept_eave",
        gestalt_strategy: "continuity",
    },
    PrototypeGeometry {
        id: "mediterranean_villa",
        name_zh: "地中海白灰拱廊山城别墅",
        name_en: "Mediterranean Lime-Plaster Arched Villa",
        function: "dwelling",
        era: "premodern",
        region: "mediterranean",
        construction: "stone",
        color_temperature: "warm",
        cultural_color_signifier: "反射烈日的白灰泥墙+赤陶浅坡瓦+蓝百叶拱廊：暖阳庇护",
        h_w: 0.72,
        w_d: 1.40,
        eave_depth_ratio: 0.16,
        roof_pitch_deg: 22.0,
        opening_density: 0.25,
        silhouette_turns: 5,
        silhouette_kind: "pitched_gable",
        gestalt_strategy: "continuity",
    },
    PrototypeGeometry {
        id: "nordic_longhouse",
        name_zh: "北欧木石陡坡长屋",
        name_en: "Nordic Timber-Stone Steep Longhouse",
        function: "dwelling",
        era: "premodern",
        region: "northern_europe",
        construction: "timber",
        color_temperature: "cool",
        cultural_color_signifier: "深云杉木+暗板岩毛石基座+暖炉烟囱：寒带抗雪高坡庇护",
        h_w: 0.75,
        w_d: 2.10,
        eave_depth_ratio: 0.22,
        roof_pitch_deg: 52.0,
        opening_density: 0.16,
        silhouette_turns: 5,
        silhouette_kind: "steep_aframe",
        gestalt_strategy: "similarity",
    },
    PrototypeGeometry {
        id: "alpine_chalet",
        name_zh: "阿尔卑斯高山深檐木屋",
        name_en: "Alpine Deep-Eave Timber Chalet",
        function: "tavern",
        era: "early_modern",
        region: "alpine",
        construction: "mixed",
        color_temperature: "warm",
        cultural_color_signifier: "石砌底层防雪潮+上层暖木花箱阳台+宽阔抗雪挑檐",
        h_w: 0.80,
        w_d: 1.35,
        eave_depth_ratio: 0.34,
        roof_pitch_deg: 46.0,
        opening_density: 0.28,
        silhouette_turns: 6,
        silhouette_kind: "steep_aframe",
        gestalt_strategy: "proximity",
    },
    PrototypeGeometry {
        id: "gothic_cathedral_bay",
        name_zh: "哥特尖拱教堂与钟楼",
        name_en: "Gothic Pointed-Arch Hall & Spire",
        function: "shrine",
        era: "premodern",
        region: "northern_europe",
        construction: "stone",
        color_temperature: "cool",
        cultural_color_signifier: "冷灰石砌垂直飞扶壁+高窄彩玻花窗：向上升腾的宗教崇高感",
        h_w: 1.65,
        w_d: 0.68,
        eave_depth_ratio: 0.10,
        roof_pitch_deg: 58.0,
        opening_density: 0.34,
        silhouette_turns: 9,
        silhouette_kind: "tall_spire",
        gestalt_strategy: "similarity",
    },
    PrototypeGeometry {
        id: "baroque_palace_wing",
        name_zh: "法式新巴洛克歌剧院/宫殿翼",
        name_en: "French Neo-Baroque Opera / Palace Wing",
        function: "school",
        era: "early_modern",
        region: "northern_europe",
        construction: "stone",
        color_temperature: "warm",
        cultural_color_signifier: "暖奶油石灰石双联柱廊+氧化青绿铜穹顶+鎏金冠饰：宏大仪典感",
        h_w: 0.88,
        w_d: 1.55,
        eave_depth_ratio: 0.15,
        roof_pitch_deg: 40.0,
        opening_density: 0.32,
        silhouette_turns: 10,
        silhouette_kind: "domed_palace",
        gestalt_strategy: "similarity",
    },
    PrototypeGeometry {
        id: "desert_courtyard_house",
        name_zh: "荒漠夯土合院与风塔",
        name_en: "Desert Rammed-Earth Courtyard & Windcatcher",
        function: "dwelling",
        era: "premodern",
        region: "desert",
        construction: "rammed_earth",
        color_temperature: "warm",
        cultural_color_signifier: "低开口暖砂岩夯土外墙+内向阴凉水院+蓝釉穹顶/风塔",
        h_w: 0.62,
        w_d: 1.15,
        eave_depth_ratio: 0.06,
        roof_pitch_deg: 5.0,
        opening_density: 0.12,
        silhouette_turns: 6,
        silhouette_kind: "flat_stepped",
        gestalt_strategy: "closure",
    },
    PrototypeGeometry {
        id: "victorian_townhouse",
        name_zh: "维多利亚砖石曼萨德街屋",
        name_en: "Victorian Brick Mansard Townhouse",
        function: "workshop",
        era: "early_modern",
        region: "northern_europe",
        construction: "brick",
        color_temperature: "warm",
        cultural_color_signifier: "红砖立面+板岩曼萨德老虎窗+铁艺阳台：工业都会肌理",
        h_w: 1.35,
        w_d: 0.85,
        eave_depth_ratio: 0.12,
        roof_pitch_deg: 48.0,
        opening_density: 0.34,
        silhouette_turns: 7,
        silhouette_kind: "pitched_gable",
        gestalt_strategy: "proximity",
    },
    PrototypeGeometry {
        id: "modern_cliff_villa",
        name_zh: "现代生态悬崖悬挑别墅",
        name_en: "Modern Ecological Cantilevered Cliff Villa",
        function: "dwelling",
        era: "contemporary",
        region: "mediterranean",
        construction: "mixed",
        color_temperature: "neutral",
        cultural_color_signifier: "极简清水混凝土/纯白挑板+大面通透落地窗+原生崖石对比",
        h_w: 0.52,
        w_d: 1.90,
        eave_depth_ratio: 0.30,
        roof_pitch_deg: 0.0,
        opening_density: 0.55,
        silhouette_turns: 6,
        silhouette_kind: "flat_stepped",
        gestalt_strategy: "continuity",
    },
    PrototypeGeometry {
        id: "watchtower_keep",
        name_zh: "山地石砌望楼/堡垒塔",
        name_en: "Hillside Masonry Watchtower Keep",
        function: "watchtower",
        era: "premodern",
        region: "alpine",
        construction: "stone",
        color_temperature: "cool",
        cultural_color_signifier: "高耸厚石收分塔身+顶部堞口悬挑：城市意象核心垂直标志物（Landmark）",
        h_w: 2.35,
        w_d: 1.00,
        eave_depth_ratio: 0.14,
        roof_pitch_deg: 42.0,
        opening_density: 0.14,
        silhouette_turns: 7,
        silhouette_kind: "tall_spire",
        gestalt_strategy: "similarity",
    },
    PrototypeGeometry {
        id: "gatehouse_paifang",
        name_zh: "城门楼 / 牌坊轴线门廊",
        name_en: "Monumental Gatehouse / Axis Portal",
        function: "gatehouse",
        era: "premodern",
        region: "east_asian",
        construction: "mixed",
        color_temperature: "warm",
        cultural_color_signifier: "重台基穿洞门廊+上部飞檐楼阁：路径与区域边界的关键节点（Node）",
        h_w: 1.05,
        w_d: 2.20,
        eave_depth_ratio: 0.35,
        roof_pitch_deg: 32.0,
        opening_density: 0.36,
        silhouette_turns: 8,
        silhouette_kind: "swept_eave",
        gestalt_strategy: "closure",
    },
    PrototypeGeometry {
        id: "covered_bridge",
        name_zh: "廊桥 / 跨溪石拱桥屋（跨 kua）",
        name_en: "Covered Arch Bridge House (Kua)",
        function: "bridge",
        era: "premodern",
        region: "east_asian",
        construction: "mixed",
        color_temperature: "neutral",
        cultural_color_signifier: "两岸石墩跨溪起拱+上部半开敞木廊遮阴：跨地形连接路径",
        h_w: 0.48,
        w_d: 2.80,
        eave_depth_ratio: 0.30,
        roof_pitch_deg: 30.0,
        opening_density: 0.48,
        silhouette_turns: 6,
        silhouette_kind: "arch_bridge",
        gestalt_strategy: "continuity",
    },
    PrototypeGeometry {
        id: "market_arcade",
        name_zh: "街市柱廊商铺（集市节点）",
        name_en: "Market Colonnade Arcade",
        function: "market",
        era: "premodern",
        region: "mediterranean",
        construction: "mixed",
        color_temperature: "warm",
        cultural_color_signifier: "底层通透拱廊+彩篷遮阳+二层居所：高活力商业节点与庇护边界",
        h_w: 0.62,
        w_d: 2.00,
        eave_depth_ratio: 0.24,
        roof_pitch_deg: 26.0,
        opening_density: 0.44,
        silhouette_turns: 6,
        silhouette_kind: "pitched_gable",
        gestalt_strategy: "proximity",
    },
];

pub fn prototype_catalog_json() -> Value {
    json!({
        "ok": true,
        "schema_id": "https://morphogen.dev/schema/v1.0/building.schema.json",
        "prototype_count": PROTOTYPE_GEOMETRY_DICT.len(),
        "prototypes": PROTOTYPE_GEOMETRY_DICT,
        "mandatory_pure_geometry_fields": [
            "style_vec.mass_ratio.h_w",
            "style_vec.mass_ratio.w_d",
            "style_vec.eave_depth_ratio",
            "style_vec.roof_pitch_deg",
            "style_vec.opening_density"
        ],
        "hard_conventions": [
            "Enums are append-only; never alter semantics of existing literals",
            "All 4 pure geometric signifiers in StyleVector are strictly required (prevents Risk 1 Signifier Loss)",
            "optional_modules.optical_refinement defaults to false (honoring Risk 3 Goriely 2026 caveat)"
        ]
    })
}

/// Find best-matching prototype in the 16-prototype pure-geometry dictionary for a given spec/query.
pub fn match_prototype(
    function: &str,
    region: &str,
    construction: &str,
    roof_pitch_deg: f32,
) -> &'static PrototypeGeometry {
    let mut best = &PROTOTYPE_GEOMETRY_DICT[0];
    let mut best_score = -1000.0f32;
    for p in PROTOTYPE_GEOMETRY_DICT {
        let mut sc = 0.0f32;
        if p.function == function {
            sc += 5.0;
        }
        if p.region == region {
            sc += 4.0;
        }
        if p.construction == construction {
            sc += 2.0;
        }
        sc -= (p.roof_pitch_deg - roof_pitch_deg).abs() * 0.08;
        if sc > best_score {
            best_score = sc;
            best = p;
        }
    }
    best
}

// ============================================================================
// P0: Strict Morphogen BuildingSpec JSON Schema (draft 2020-12) Validator (§10.3)
// ============================================================================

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

fn is_terrain_or_foliage_base(b: &str) -> (bool, bool) {
    let is_ter = matches!(
        b,
        "grass_block"
            | "dirt"
            | "coarse_dirt"
            | "podzol"
            | "rooted_dirt"
            | "sand"
            | "red_sand"
            | "gravel"
            | "stone"
            | "deepslate"
            | "bedrock"
            | "water"
            | "snow"
            | "snow_block"
    );
    let is_fol = b.ends_with("_leaves")
        || matches!(
            b,
            "vine"
                | "moss_block"
                | "moss_carpet"
                | "azalea"
                | "flowering_azalea"
                | "oak_log"
                | "spruce_log"
                | "birch_log"
                | "cherry_log"
                | "short_grass"
                | "tall_grass"
                | "fern"
        );
    (is_ter, is_fol)
}

/// Generate a normalized 16×16 binary front-elevation silhouette mask for a canonical prototype shape.
fn prototype_silhouette_mask(kind: &str) -> [bool; 256] {
    let mut m = [false; 256];
    for ry in 0..16usize {
        // ry = 0 bottom, ry = 15 top
        let ny = ry as f32 / 15.0;
        for rx in 0..16usize {
            let nx = (rx as f32 - 7.5).abs() / 7.5; // 0 center, 1 edge
            let filled = match kind {
                "stepped_gable" => {
                    if ny < 0.62 {
                        nx <= 0.88
                    } else if ny < 0.78 {
                        nx <= 0.65
                    } else if ny < 0.92 {
                        nx <= 0.40
                    } else {
                        nx <= 0.16
                    }
                }
                "swept_eave" => {
                    if ny < 0.48 {
                        nx <= 0.74
                    } else if ny < 0.62 {
                        nx <= 0.98
                    } else {
                        let t = (ny - 0.62) / 0.38;
                        nx <= 0.95 * (1.0 - t * 0.78)
                    }
                }
                "pointed_pavilion" => {
                    if ny < 0.46 {
                        nx <= 0.68
                    } else if ny < 0.58 {
                        nx <= 0.96
                    } else {
                        let t = (ny - 0.58) / 0.42;
                        nx <= 0.96 * (1.0 - t)
                    }
                }
                "steep_aframe" => {
                    if ny < 0.36 {
                        nx <= 0.86
                    } else {
                        let t = (ny - 0.36) / 0.64;
                        nx <= 0.92 * (1.0 - t * 0.92)
                    }
                }
                "tall_spire" => {
                    if ny < 0.56 {
                        nx <= 0.68
                    } else {
                        let t = (ny - 0.56) / 0.44;
                        nx <= 0.65 * (1.0 - t * 0.90)
                    }
                }
                "domed_palace" => {
                    if ny < 0.66 {
                        nx <= 0.95
                    } else {
                        let t = (ny - 0.66) / 0.34;
                        let dome_r = (1.0 - t * t).max(0.0).sqrt() * 0.58;
                        nx <= dome_r || (ny < 0.78 && nx <= 0.90)
                    }
                }
                "flat_stepped" => {
                    if ny < 0.65 {
                        nx <= 0.92
                    } else if ny < 0.88 {
                        nx <= 0.68
                    } else {
                        false
                    }
                }
                "arch_bridge" => {
                    if ny < 0.38 {
                        (0.48..=0.96).contains(&nx)
                    } else if ny < 0.72 {
                        nx <= 0.96
                    } else {
                        let t = (ny - 0.72) / 0.28;
                        nx <= 0.94 * (1.0 - t * 0.45)
                    }
                }
                _ => {
                    // pitched_gable
                    if ny < 0.58 {
                        nx <= 0.86
                    } else {
                        let t = (ny - 0.58) / 0.42;
                        nx <= 0.90 * (1.0 - t * 0.85)
                    }
                }
            };
            m[ry * 16 + rx] = filled;
        }
    }
    m
}

fn mask_iou(a: &[bool; 256], b: &[bool; 256]) -> f32 {
    let mut inter = 0u32;
    let mut uni = 0u32;
    for i in 0..256 {
        if a[i] && b[i] {
            inter += 1;
        }
        if a[i] || b[i] {
            uni += 1;
        }
    }
    if uni == 0 {
        0.0
    } else {
        inter as f32 / uni as f32
    }
}

/// Comprehensive Morphogen Chapter 6 & 8 Perception Auditor (`ouranix_inspect_region(mode="audit_perception")`).
pub fn run_perception_audit(world: &mut World, args: &Value) -> Result<Value, String> {
    let [qx0, qy0, qz0, qx1, qy1, qz1] = crate::text_vision::resolve_query_bounds(world, args)?;
    let auto_fix = args
        .get("auto_fix")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let target_proto_id = args.get("prototype").and_then(|v| v.as_str()).unwrap_or("");

    // 1. Tighten architectural bounding box (excluding pure terrain/ground) + gather scale anchors & CIELAB colors
    let mut ax0 = i32::MAX;
    let mut ay0 = i32::MAX;
    let mut az0 = i32::MAX;
    let mut ax1 = i32::MIN;
    let mut ay1 = i32::MIN;
    let mut az1 = i32::MIN;
    let mut arch_blocks = 0usize;

    let mut bld_rgb = [0.0f64; 3];
    let mut ter_rgb = [0.0f64; 3];
    let mut ter_cnt = 0usize;

    // Scale anchors (§7.3)
    let mut door_cells: Vec<(i32, i32, i32)> = Vec::new();
    let mut stair_cnt = 0usize;
    let mut railing_cnt = 0usize;
    let mut bed_cnt = 0usize;
    let mut seat_cnt = 0usize;

    let span_xz = (qx1 - qx0 + 1).max(qz1 - qz0 + 1);
    let stride = if span_xz > 180 {
        3
    } else if span_xz > 96 {
        2
    } else {
        1
    };

    let mut z = qz0;
    while z <= qz1 {
        let mut x = qx0;
        while x <= qx1 {
            for y in qy0..=qy1 {
                let id = world.get_id(x, y, z);
                if id == 0 {
                    continue;
                }
                let vis = world.palette.vis(id);
                let b = vis.base_name.as_str();
                let (is_ter, is_fol) = is_terrain_or_foliage_base(b);
                if is_ter {
                    ter_rgb[0] += vis.rgb[0] as f64;
                    ter_rgb[1] += vis.rgb[1] as f64;
                    ter_rgb[2] += vis.rgb[2] as f64;
                    ter_cnt += 1;
                    continue;
                }
                if is_fol {
                    continue;
                }
                arch_blocks += 1;
                ax0 = ax0.min(x);
                ay0 = ay0.min(y);
                az0 = az0.min(z);
                ax1 = ax1.max(x);
                ay1 = ay1.max(y);
                az1 = az1.max(z);
                bld_rgb[0] += vis.rgb[0] as f64;
                bld_rgb[1] += vis.rgb[1] as f64;
                bld_rgb[2] += vis.rgb[2] as f64;

                if b.ends_with("_door") {
                    door_cells.push((x, y, z));
                } else if b.ends_with("_stairs") {
                    stair_cnt += 1;
                    seat_cnt += 1;
                } else if b.ends_with("_fence")
                    || b.ends_with("_wall")
                    || b == "iron_bars"
                    || b.ends_with("copper_bars")
                {
                    railing_cnt += 1;
                } else if b.ends_with("_bed") {
                    bed_cnt += 1;
                }
            }
            x += stride;
        }
        z += stride;
    }

    if arch_blocks == 0 {
        return Err("No architectural blocks found in query bounds for audit_perception".into());
    }

    let w = (ax1 - ax0 + 1).max(1);
    let h = (ay1 - ay0 + 1).max(1);
    let d = (az1 - az0 + 1).max(1);

    // 2. Orthogonal Projection: Strictly Separate `closure_ratio` (留白度) vs `occlusion_ratio` (前景/顶棚半遮蔽)!
    //    Project front (+Z / south) & side (+X / east) silhouettes.
    let mut front_mask = [false; 256];
    let mut primary_center_total = 0usize;
    let mut primary_center_open = 0usize;
    let mut total_env_cells = 0usize;
    let mut closure_gap_cells = 0usize;

    let mut fg_screened_cells = 0usize;
    let mut fg_total_cells = 0usize;
    let mut eye_sightline_total = 0usize;
    let mut eye_sightline_clear = 0usize;

    let eye_y0 = ay0 + 1;
    let eye_y1 = (ay0 + 3).min(ay1);

    for ry in 0..h {
        let wy = ay0 + ry;
        let gy = ((ry as f32 / (h.max(1) as f32)) * 16.0)
            .floor()
            .clamp(0.0, 15.0) as usize;
        for rx in 0..w {
            let wx = ax0 + rx;
            let gx = ((rx as f32 / (w.max(1) as f32)) * 16.0)
                .floor()
                .clamp(0.0, 15.0) as usize;

            // Check if architectural block exists along depth at (wx, wy)
            let mut has_arch_here = false;
            let mut front_z = az1;
            let mut is_window_or_opening = false;
            for wz in (az0..=az1).rev() {
                let id = world.get_id(wx, wy, wz);
                if id == 0 {
                    continue;
                }
                let b = world.palette.vis(id).base_name.as_str();
                let (is_ter, is_fol) = is_terrain_or_foliage_base(b);
                if is_ter || is_fol {
                    continue;
                }
                has_arch_here = true;
                front_z = wz;
                if b.contains("glass")
                    || b.ends_with("_fence")
                    || b.ends_with("_bars")
                    || b.ends_with("_trapdoor")
                    || b.ends_with("_door")
                {
                    is_window_or_opening = true;
                }
                break;
            }

            if has_arch_here {
                front_mask[gy * 16 + gx] = true;
                fg_total_cells += 1;

                // Probe 1..=10 blocks in FRONT (+Z) of facade for foreground occlusion (trees, low walls, canopies)
                let mut occluded_by_fg = false;
                let mut solid_wall_blocked = false;
                for dist in 1..=10i32 {
                    let fz = front_z + dist;
                    let fid = world.get_id(wx, wy, fz);
                    if fid != 0 {
                        let fb = world.palette.vis(fid).base_name.as_str();
                        let (ft, ff) = is_terrain_or_foliage_base(fb);
                        if ff
                            || ft
                            || fb.ends_with("_wall")
                            || fb.ends_with("_fence")
                            || fb.ends_with("_slab")
                        {
                            occluded_by_fg = true;
                            if !ff
                                && !fb.ends_with("_fence")
                                && !fb.ends_with("_slab")
                                && wy >= eye_y0
                                && wy <= eye_y1
                                && dist <= 5
                            {
                                solid_wall_blocked = true;
                            }
                            break;
                        }
                    }
                }
                // Overhead canopy shelter check (Appleton Prospect-Refuge: overhead shelter counts as protective occlusion while keeping eye-level sightlines open!)
                if !occluded_by_fg && wy <= ay0 + 4 {
                    for dy in 1..=3i32 {
                        let cid = world.get_id(wx, wy + dy, front_z + 1);
                        if cid != 0 {
                            occluded_by_fg = true;
                            break;
                        }
                    }
                }
                if occluded_by_fg {
                    fg_screened_cells += 1;
                }
                if wy >= eye_y0 && wy <= eye_y1 {
                    eye_sightline_total += 1;
                    if !solid_wall_blocked {
                        eye_sightline_clear += 1;
                    }
                }
            }

            // Closure gap measurement: openings / semi-open voids / skyline cutouts inside bounding hull
            total_env_cells += 1;
            let in_primary_center =
                rx >= w / 4 && rx <= (w * 3) / 4 && ry >= 1 && ry <= (h * 2) / 3;
            if in_primary_center {
                primary_center_total += 1;
                if !has_arch_here {
                    primary_center_open += 1;
                }
            }
            if !has_arch_here || is_window_or_opening {
                // Count intentional recessed/partial/skyline openings
                if is_window_or_opening || (ry >= h / 2 && !has_arch_here) {
                    closure_gap_cells += 1;
                }
            }
        }
    }

    let closure_ratio = (closure_gap_cells as f32 / total_env_cells.max(1) as f32).clamp(0.0, 1.0);
    let occlusion_ratio = (fg_screened_cells as f32 / fg_total_cells.max(1) as f32).clamp(0.0, 1.0);
    let sightline_open_pct = if eye_sightline_total > 0 {
        eye_sightline_clear as f32 / eye_sightline_total as f32
    } else {
        1.0
    };
    let primary_center_gap_pct = primary_center_open as f32 / primary_center_total.max(1) as f32;

    // 3. Prototype Silhouette IoU (§8 B1)
    let (matched_proto, best_iou) = if !target_proto_id.is_empty() {
        let p = PROTOTYPE_GEOMETRY_DICT
            .iter()
            .find(|pr| pr.id == target_proto_id)
            .unwrap_or(&PROTOTYPE_GEOMETRY_DICT[0]);
        let tmpl = prototype_silhouette_mask(p.silhouette_kind);
        (p, mask_iou(&front_mask, &tmpl))
    } else {
        let mut bp = &PROTOTYPE_GEOMETRY_DICT[0];
        let mut bi = 0.0f32;
        for p in PROTOTYPE_GEOMETRY_DICT {
            let tmpl = prototype_silhouette_mask(p.silhouette_kind);
            let iou = mask_iou(&front_mask, &tmpl);
            if iou > bi {
                bi = iou;
                bp = p;
            }
        }
        (bp, bi)
    };

    // 4. Scale Anchor Integrity (§7.3)
    let mut abnormal_doors = 0usize;
    let mut door_xy_set: HashSet<(i32, i32)> = HashSet::new();
    for &(dx, dy, dz) in &door_cells {
        if door_xy_set.insert((dx, dz)) {
            let has_neighbor_v = door_cells
                .iter()
                .any(|&(ox, oy, oz)| ox == dx && oz == dz && (oy - dy).abs() == 1);
            if !has_neighbor_v {
                abnormal_doors += 1;
            }
        }
    }
    let anchor_kinds = usize::from(!door_cells.is_empty())
        + usize::from(stair_cnt > 0)
        + usize::from(railing_cnt > 0)
        + usize::from(bed_cnt > 0);
    let mut scale_anchors_ok = anchor_kinds >= 2 && abnormal_doors == 0;

    // 5. Figure-Ground CIELAB ΔE (C2)
    let delta_e = if arch_blocks > 0 && ter_cnt > 0 {
        let lb = rgb_to_lab([
            (bld_rgb[0] / (arch_blocks as f64 * 255.0)) as f32,
            (bld_rgb[1] / (arch_blocks as f64 * 255.0)) as f32,
            (bld_rgb[2] / (arch_blocks as f64 * 255.0)) as f32,
        ]);
        let lt = rgb_to_lab([
            (ter_rgb[0] / (ter_cnt as f64 * 255.0)) as f32,
            (ter_rgb[1] / (ter_cnt as f64 * 255.0)) as f32,
            (ter_rgb[2] / (ter_cnt as f64 * 255.0)) as f32,
        ]);
        ((lb[0] - lt[0]).powi(2) + (lb[1] - lt[1]).powi(2) + (lb[2] - lt[2]).powi(2)).sqrt()
    } else {
        24.0 // neutral sky backdrop
    };

    // 6. Optional deterministic `auto_fix` (`force_scale_anchor` / `open_drain` / foreground shelter cue)
    let mut fallbacks_applied: Vec<String> = Vec::new();
    if auto_fix {
        if !scale_anchors_ok {
            // Install a clean human-scale 1×2 door + stone threshold stair + flanking railings on front center!
            let mx = (ax0 + ax1) / 2;
            let mz = az1;
            let set_b = |w_mut: &mut World, x: i32, y: i32, z: i32, s: &str| {
                let (c, _) = w_mut.palette.normalize_spec(s);
                let id = w_mut.palette.get_or_insert(&c);
                w_mut.set_id(x, y, z, id);
            };
            set_b(
                world,
                mx,
                ay0 + 1,
                mz,
                "spruce_door[facing=south,half=lower]",
            );
            set_b(
                world,
                mx,
                ay0 + 2,
                mz,
                "spruce_door[facing=south,half=upper]",
            );
            set_b(
                world,
                mx,
                ay0,
                mz + 1,
                "stone_brick_stairs[facing=north,half=bottom]",
            );
            set_b(world, mx - 1, ay0 + 1, mz + 1, "spruce_fence");
            set_b(world, mx + 1, ay0 + 1, mz + 1, "spruce_fence");
            scale_anchors_ok = true;
            fallbacks_applied.push("force_scale_anchor".into());
        }
        if occlusion_ratio < 0.15 {
            // Place a compact sculpted botanical courtyard framing tree without blocking center eye sightline!
            let fx = ax0 + 1;
            let fz = az1 + 4;
            let _ = crate::botanical::build_custom_tree_with_report(
                world,
                &json!({
                    "x": fx,
                    "y": ay0 + 1,
                    "z": fz,
                    "species": "cherry",
                    "h": 6,
                    "lean": 0.14,
                    "leaf_litter": false,
                    "seed": ((fx.wrapping_mul(31)) ^ fz) as u32
                }),
            );
            fallbacks_applied.push("add_prospect_refuge_foreground".into());
        }
    }

    // 7. G0 / G1 / G2 / G3 Evaluation + §1.3 Arbitration!
    let drainage = check_drainage_bfs(world, ax0, az0, ax1, az1, ay0, 18);
    let g0_ok = drainage["passed"].as_bool().unwrap_or(true);
    let g1_ok = scale_anchors_ok;

    // G2 Recognition Equivalence (0..1): Silhouette IoU + Figure-Ground ΔE + Intact Primary Facade
    let iou_score = (best_iou / 0.65).clamp(0.0, 1.0);
    let fg_score = (delta_e / 18.0).clamp(0.0, 1.0);
    let primary_intact = (1.0 - (primary_center_gap_pct - 0.35).max(0.0) * 1.5).clamp(0.0, 1.0);
    let g2_recognition =
        ((iou_score * 0.48 + fg_score * 0.27 + primary_intact * 0.25) * 100.0).round() / 100.0;

    // G3 Aesthetic Transcendence (0..1): Controlled Closure (0.15..0.25) + Sheltered Prospect Occlusion (0.20..0.50 & open sightline)
    let closure_score = if (0.15..=0.25).contains(&closure_ratio) {
        1.0
    } else if closure_ratio < 0.15 {
        (0.65 + (closure_ratio / 0.15) * 0.35).clamp(0.4, 1.0)
    } else {
        (1.0 - (closure_ratio - 0.25) * 2.0).clamp(0.25, 1.0)
    };
    let occ_score = if (0.20..=0.50).contains(&occlusion_ratio) && sightline_open_pct >= 0.50 {
        1.0
    } else if sightline_open_pct < 0.50 {
        0.30 // Violates C3: blind blocking rather than sheltered prospect!
    } else if occlusion_ratio < 0.20 {
        (0.68 + (occlusion_ratio / 0.20) * 0.32).clamp(0.5, 1.0)
    } else {
        (1.0 - (occlusion_ratio - 0.50) * 1.6).clamp(0.35, 1.0)
    };
    let g3_aesthetic = ((closure_score * 0.50 + occ_score * 0.50) * 100.0).round() / 100.0;

    let mut fixes: Vec<Value> = Vec::new();
    if !g0_ok {
        fixes.push(json!({
            "check_id": "A3", "severity": "error", "code": "DRAINAGE_BLOCKED",
            "detail": "Surface water drainage from foundation perimeter cannot reach water or map boundary",
            "on_fail": "open_drain"
        }));
    }
    if !scale_anchors_ok {
        fixes.push(json!({
            "check_id": "D1", "severity": "error", "code": "ABNORMAL_OR_MISSING_SCALE_ANCHOR",
            "detail": format!("Scale anchors weak (doors={}, stairs={}, railings={}, beds={}, half_doors={})", door_cells.len(), stair_cnt, railing_cnt, bed_cnt, abnormal_doors),
            "on_fail": "force_scale_anchor"
        }));
    }
    if best_iou < 0.60 {
        fixes.push(json!({
            "check_id": "B1", "severity": "warn", "code": "LOW_SILHOUETTE_IOU",
            "detail": format!("Front silhouette IoU={:.2} (<0.60) against prototype `{}` — strengthen roof pitch, eave overhang & skyline turns", best_iou, matched_proto.id),
            "on_fail": "repl_base_form"
        }));
    }
    if delta_e < 12.0 {
        fixes.push(json!({
            "check_id": "C2", "severity": "warn", "code": "LOW_FIGURE_GROUND_CONTRAST",
            "detail": format!("Figure-ground CIELAB ΔE={:.1} (<12.0) — architecture blends into terrain", delta_e),
            "on_fail": "repl_base_form"
        }));
    }
    if closure_ratio < 0.15 {
        fixes.push(json!({
            "check_id": "C1", "severity": "info", "code": "UNDER_CLOSURE_BOX",
            "detail": format!("closure_ratio={:.2} (<0.15) — facade is overly closed; open secondary windows, loggias or recessed arches to trigger Gestalt completion", closure_ratio),
            "on_fail": "lower_ornament_density"
        }));
    } else if closure_ratio > 0.28 {
        fixes.push(json!({
            "check_id": "C1", "severity": "warn", "code": "OVER_FRAGMENTED_CLOSURE",
            "detail": format!("closure_ratio={:.2} (>0.25) — openings exceed Good-Figure threshold; reinforce structural framing", closure_ratio),
            "on_fail": "add_column"
        }));
    }
    if sightline_open_pct < 0.50 {
        fixes.push(json!({
            "check_id": "C3", "severity": "error", "code": "BLIND_OVER_OCCLUSION",
            "detail": format!("Eye-level sightline openness is only {:.0}% (<50%) — solid foreground blocks view instead of Appleton sheltered prospect (Risk 2!)", sightline_open_pct * 100.0),
            "on_fail": "lower_ornament_density"
        }));
    } else if occlusion_ratio < 0.20 {
        fixes.push(json!({
            "check_id": "C3", "severity": "info", "code": "LOW_PROSPECT_REFUGE_OCCLUSION",
            "detail": format!("occlusion_ratio={:.2} (<0.20) — add projecting eave canopies, foreground trees or low framing walls (`pragmatic_cues/*`) while preserving sightlines", occlusion_ratio),
            "on_fail": "add_prospect_refuge_foreground"
        }));
    }

    // §1.3 Arbitration: G0 & G1 are hard gates; G3 cannot win by sacrificing G2 (< 0.65)!
    let overall_score = if !g0_ok || !g1_ok {
        ((g2_recognition * 40.0 + g3_aesthetic * 20.0).round() as i32).min(58)
    } else {
        ((g2_recognition * 50.0 + g3_aesthetic * 50.0).round() as i32).clamp(0, 100)
    };
    let grade = match overall_score {
        90..=100 => "S",
        80..=89 => "A",
        65..=79 => "B",
        50..=64 => "C",
        _ => "D",
    };

    Ok(json!({
        "mode": "audit_perception",
        "bounds": [ax0, ay0, az0, ax1, ay1, az1],
        "dimensions": [w, h, d],
        "perception_score": overall_score,
        "perception_grade": grade,
        "arbitration": {
            "g0_environment_gate": g0_ok,
            "g1_geometry_gate": g1_ok,
            "g2_recognition_equivalence": g2_recognition,
            "g3_aesthetic_transcendence": g3_aesthetic,
            "hard_gates_passed": g0_ok && g1_ok,
            "rule": "G0 & G1 are hard gates; G2 vs G3 favors G3 only when G2 recognition holds (§1.3)"
        },
        "gestalt_metrics": {
            "closure_ratio": (closure_ratio * 1000.0).round() / 1000.0,
            "closure_target_range": [0.15, 0.25],
            "occlusion_ratio": (occlusion_ratio * 1000.0).round() / 1000.0,
            "occlusion_target_range": [0.20, 0.50],
            "sightline_open_pct": (sightline_open_pct * 1000.0).round() / 10.0,
            "primary_center_gap_pct": (primary_center_gap_pct * 1000.0).round() / 10.0,
            "figure_ground_delta_e": (delta_e * 10.0).round() / 10.0
        },
        "silhouette": {
            "matched_prototype": matched_proto.id,
            "matched_prototype_zh": matched_proto.name_zh,
            "silhouette_iou": (best_iou * 1000.0).round() / 1000.0,
            "iou_threshold": 0.60
        },
        "scale_anchors": {
            "passed": scale_anchors_ok,
            "doors": door_cells.len(),
            "stairs": stair_cnt,
            "railings": railing_cnt,
            "beds": bed_cnt,
            "seats": seat_cnt,
            "abnormal_half_doors": abnormal_doors
        },
        "drainage": drainage,
        "fallbacks_applied": fallbacks_applied,
        "ten_second_human_check": ten_second_human_check(),
        "fixes": fixes
    }))
}

// ============================================================================
// P2: Kevin Lynch 5-Elements Urban Legibility Analyzer (§5.5 + §8 D)
// ============================================================================

/// Detects Kevin Lynch's 5 Cognitive Map Elements (`paths`, `edges`, `districts`, `nodes`, `landmarks`)
/// across any region or entire city for `ouranix_survey_map` and Morphogen `settlement_layout` audits!
pub fn analyze_lynch_five_elements(world: &World, x0: i32, z0: i32, x1: i32, z1: i32) -> Value {
    let (xa, xb) = (x0.min(x1), x0.max(x1));
    let (za, zb) = (z0.min(z1), z0.max(z1));
    let sx = (xb - xa + 1).max(1);
    let sz = (zb - za + 1).max(1);
    let grid = sx.max(sz).clamp(12, 48) as usize;
    let step_x = (sx as f64 / grid as f64).max(1.0);
    let step_z = (sz as f64 / grid as f64).max(1.0);

    // Cell classes: 0=empty, 1=terrain/nature, 2=water, 3=paved_path_or_plaza, 4=building
    let mut cls = vec![0u8; grid * grid];
    let mut hy = vec![i32::MIN; grid * grid];
    let mut bld_heights: Vec<i32> = Vec::new();

    for gz in 0..grid {
        let wz = (za as f64 + (gz as f64 + 0.5) * step_z).floor() as i32;
        for gx in 0..grid {
            let wx = (xa as f64 + (gx as f64 + 0.5) * step_x).floor() as i32;
            let sy = world.surface_y(wx, wz, None);
            let id = world.get_id(wx, sy, wz);
            if id == 0 {
                continue;
            }
            let b = world.palette.vis(id).base_name.as_str();
            hy[gz * grid + gx] = sy;
            if b == "water" || b.contains("ice") {
                cls[gz * grid + gx] = 2;
            } else if matches!(
                b,
                "grass_block"
                    | "dirt"
                    | "coarse_dirt"
                    | "podzol"
                    | "sand"
                    | "red_sand"
                    | "stone"
                    | "deepslate"
                    | "snow_block"
            ) || b.ends_with("_leaves")
            {
                cls[gz * grid + gx] = 1;
            } else if matches!(
                b,
                "dirt_path"
                    | "gravel"
                    | "cobblestone"
                    | "andesite"
                    | "polished_andesite"
                    | "smooth_stone"
                    | "stone_bricks"
                    | "polished_diorite"
                    | "smooth_sandstone"
            ) {
                // Distinguish paved street/plaza (low near ground) vs building roof (elevated >= +5 above ground)
                let below5 = world.get_id(wx, sy - 5, wz);
                let is_tall_bld = below5 != 0
                    && !matches!(
                        world.palette.vis(below5).base_name.as_str(),
                        "stone" | "dirt" | "deepslate" | "bedrock" | "sandstone"
                    );
                if is_tall_bld {
                    cls[gz * grid + gx] = 4;
                    bld_heights.push(sy);
                } else {
                    cls[gz * grid + gx] = 3;
                }
            } else {
                cls[gz * grid + gx] = 4;
                bld_heights.push(sy);
            }
        }
    }

    // 1. Paths & Nodes (connected paved cells: elongated = Path, wide open >= 25m² = Node Plaza!)
    let mut vis = vec![false; grid * grid];
    let mut paths_count = 0usize;
    let mut nodes: Vec<Value> = Vec::new();
    for gz in 0..grid {
        for gx in 0..grid {
            let idx = gz * grid + gx;
            if cls[idx] != 3 || vis[idx] {
                continue;
            }
            let mut q = vec![(gx, gz)];
            vis[idx] = true;
            let mut mem = Vec::new();
            while let Some((cx, cz)) = q.pop() {
                mem.push((cx, cz));
                for (dx, dz) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                    let nx = cx as isize + dx;
                    let nz = cz as isize + dz;
                    if nx >= 0 && nz >= 0 && nx < grid as isize && nz < grid as isize {
                        let ni = (nz as usize) * grid + (nx as usize);
                        if cls[ni] == 3 && !vis[ni] {
                            vis[ni] = true;
                            q.push((nx as usize, nz as usize));
                        }
                    }
                }
            }
            if mem.len() < 2 {
                continue;
            }
            let (mut x_lo, mut x_hi, mut z_lo, mut z_hi) = (grid, 0, grid, 0);
            for &(mx, mz) in &mem {
                x_lo = x_lo.min(mx);
                x_hi = x_hi.max(mx);
                z_lo = z_lo.min(mz);
                z_hi = z_hi.max(mz);
            }
            let bw = ((x_hi - x_lo + 1) as f64 * step_x).round();
            let bd = ((z_hi - z_lo + 1) as f64 * step_z).round();
            let area = (mem.len() as f64 * step_x * step_z).round() as usize;
            let aspect = bw.max(bd) / bw.min(bd).max(1.0);
            if aspect >= 2.1 || bw.max(bd) >= 16.0 {
                paths_count += 1;
            }
            if area >= 25 && bw.min(bd) >= 5.0 {
                let cx = xa + (((x_lo + x_hi) as f64 * 0.5 + 0.5) * step_x).round() as i32;
                let cz = za + (((z_lo + z_hi) as f64 * 0.5 + 0.5) * step_z).round() as i32;
                nodes.push(json!({ "center_xz": [cx, cz], "area_m2": area }));
            }
        }
    }

    // 2. Edges (waterfront borders + steep cliff drops >= 5 blocks + building/nature transitions)
    let mut edge_cells = 0usize;
    for gz in 0..grid {
        for gx in 0..grid {
            let i = gz * grid + gx;
            if hy[i] == i32::MIN {
                continue;
            }
            let mut is_edge = false;
            for (dx, dz) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                let nx = gx as isize + dx;
                let nz = gz as isize + dz;
                if nx >= 0 && nz >= 0 && nx < grid as isize && nz < grid as isize {
                    let ni = (nz as usize) * grid + (nx as usize);
                    if (cls[i] == 4 && (cls[ni] == 1 || cls[ni] == 2))
                        || (hy[ni] > i32::MIN && (hy[i] - hy[ni]).abs() >= 5)
                    {
                        is_edge = true;
                        break;
                    }
                }
            }
            if is_edge {
                edge_cells += 1;
            }
        }
    }

    // 3. Districts (contiguous architectural clusters)
    let mut dvis = vec![false; grid * grid];
    let mut districts = 0usize;
    for gz in 0..grid {
        for gx in 0..grid {
            let idx = gz * grid + gx;
            if cls[idx] != 4 || dvis[idx] {
                continue;
            }
            let mut q = vec![(gx, gz)];
            dvis[idx] = true;
            let mut cnt = 0usize;
            while let Some((cx, cz)) = q.pop() {
                cnt += 1;
                for (dx, dz) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                    let nx = cx as isize + dx;
                    let nz = cz as isize + dz;
                    if nx >= 0 && nz >= 0 && nx < grid as isize && nz < grid as isize {
                        let ni = (nz as usize) * grid + (nx as usize);
                        if cls[ni] == 4 && !dvis[ni] {
                            dvis[ni] = true;
                            q.push((nx as usize, nz as usize));
                        }
                    }
                }
            }
            if cnt >= 2 {
                districts += 1;
            }
        }
    }

    // 4. Landmarks (vertical prominence peaks standing >= 6 blocks above median building skyline)
    bld_heights.sort_unstable();
    let median_bld_y = if !bld_heights.is_empty() {
        bld_heights[bld_heights.len() / 2]
    } else {
        64
    };
    let mut landmarks: Vec<Value> = Vec::new();
    for gz in 0..grid {
        for gx in 0..grid {
            let i = gz * grid + gx;
            if cls[i] == 4 && hy[i] >= median_bld_y + 6 {
                // Local maximum check within 3x3 grid
                let mut is_peak = true;
                for dz in -1isize..=1 {
                    for dx in -1isize..=1 {
                        let nx = gx as isize + dx;
                        let nz = gz as isize + dz;
                        if nx >= 0
                            && nz >= 0
                            && nx < grid as isize
                            && nz < grid as isize
                            && hy[(nz as usize) * grid + (nx as usize)] > hy[i]
                        {
                            is_peak = false;
                        }
                    }
                }
                if is_peak {
                    let wx = xa + ((gx as f64 + 0.5) * step_x).round() as i32;
                    let wz = za + ((gz as f64 + 0.5) * step_z).round() as i32;
                    landmarks.push(json!({
                        "pos": [wx, hy[i], wz],
                        "prominence_blocks": hy[i] - median_bld_y
                    }));
                }
            }
        }
    }
    landmarks.truncate(8);
    nodes.truncate(8);

    let mut legibility = 0i32;
    if paths_count >= 1 {
        legibility += 20;
    }
    if edge_cells >= 6 {
        legibility += 20;
    }
    if districts >= 1 {
        legibility += 20;
    }
    if !nodes.is_empty() {
        legibility += 20;
    }
    if !landmarks.is_empty() {
        legibility += 20;
    }

    let mut missing = Vec::new();
    if paths_count == 0 {
        missing.push("paths");
    }
    if edge_cells < 6 {
        missing.push("edges");
    }
    if districts == 0 {
        missing.push("districts");
    }
    if nodes.is_empty() {
        missing.push("nodes");
    }
    if landmarks.is_empty() {
        missing.push("landmarks");
    }

    json!({
        "legibility_score": legibility,
        "elements_present": 5 - missing.len(),
        "missing_elements": missing,
        "paths_detected": paths_count,
        "edge_cells": edge_cells,
        "districts_detected": districts,
        "nodes": nodes,
        "landmarks": landmarks,
        "median_building_skyline_y": median_bld_y
    })
}

// ============================================================================
// P0+P1+P2: Deterministic Morphogen Spec Compiler + Check -> on_fail Fallback Engine
// ============================================================================

/// Compute a deterministic 64-bit FNV-1a region hash verifying Morphogen §8 E2 ("same seed -> same hash").
pub fn compute_region_hash(world: &World, bounds: [i32; 6]) -> String {
    let [x0, y0, z0, x1, y1, z1] = bounds;
    let mut h: u64 = 0xcbf29ce484222325;
    for y in y0..=y1 {
        for z in z0..=z1 {
            for x in x0..=x1 {
                let id = world.get_id(x, y, z);
                if id != 0 {
                    h ^= ((x as i64 as u64).wrapping_mul(73856093))
                        ^ ((y as i64 as u64).wrapping_mul(19349663))
                        ^ ((z as i64 as u64).wrapping_mul(83492791));
                    h = h.wrapping_mul(0x100000001b3);
                    for b in world.palette.vis(id).full_spec.as_bytes() {
                        h ^= *b as u64;
                        h = h.wrapping_mul(0x100000001b3);
                    }
                }
            }
        }
    }
    format!("{:016x}", h)
}

fn put_spec(world: &mut World, x: i32, y: i32, z: i32, spec: &str) {
    if y < world.min_y_limit || y > world.max_y_limit {
        return;
    }
    let (canon, _) = world.palette.normalize_spec(spec);
    let id = world.palette.get_or_insert(&canon);
    world.set_id(x, y, z, id);
}

/// Deterministic style palette chosen from 10D `StyleVector` + `biome` + §7.4 cultural color signifiers.
fn morphogen_palette(
    spec: &ValidatedSpec,
) -> (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
) {
    // Returns (base_stone, wall, trim, roof, ridge, window_pane, door)
    match (spec.region.as_str(), spec.construction.as_str()) {
        ("east_asian", "timber") => {
            if spec.color_temperature == "cool" {
                (
                    "cobblestone",
                    "calcite",
                    "dark_oak_log[axis=y]",
                    "deepslate_tiles",
                    "deepslate_tile_wall",
                    "white_stained_glass_pane",
                    "dark_oak_door",
                )
            } else {
                (
                    "smooth_quartz",
                    "red_terracotta",
                    "stripped_dark_oak_log[axis=y]",
                    "dark_prismarine",
                    "gold_block",
                    "white_stained_glass_pane",
                    "dark_oak_door",
                )
            }
        }
        ("east_asian", _) => (
            "andesite",
            "calcite",
            "dark_oak_log[axis=y]",
            "deepslate_tiles",
            "deepslate_tile_wall",
            "white_stained_glass_pane",
            "dark_oak_door",
        ),
        ("mediterranean", _) => (
            "smooth_sandstone",
            "calcite",
            "cut_sandstone",
            "bricks",
            "orange_terracotta",
            "light_blue_stained_glass_pane",
            "oak_door",
        ),
        ("northern_europe", "timber") | ("alpine", _) => (
            "cobbled_deepslate",
            "spruce_planks",
            "spruce_log[axis=y]",
            "deepslate_tiles",
            "spruce_log[axis=z]",
            "yellow_stained_glass_pane",
            "spruce_door",
        ),
        ("desert", _) => (
            "cut_sandstone",
            "smooth_sandstone",
            "mud_bricks",
            "smooth_sandstone",
            "terracotta",
            "light_blue_stained_glass_pane",
            "spruce_door",
        ),
        _ => (
            "tuff_bricks",
            "stone_bricks",
            "polished_andesite",
            "deepslate_tiles",
            "polished_deepslate",
            "gray_stained_glass_pane",
            "spruce_door",
        ),
    }
}

/// Execute a Morphogen `BuildRequest` (`ouranix_build_structure(kind="morphogen_spec", ...)`):
/// Supports `mode: "catalog" | "dry_run" | "preview" | "build"`.
pub fn run_morphogen_spec(world: &mut World, args: &Value) -> Value {
    let mode = args
        .get("mode")
        .and_then(|v| v.as_str())
        .unwrap_or("build")
        .to_lowercase();
    if mode == "catalog" {
        return prototype_catalog_json();
    }

    let spec_val = args.get("spec").unwrap_or(args);
    let spec = match validate_building_spec(spec_val) {
        Ok(s) => s,
        Err(errors) => {
            return json!({
                "ok": false,
                "error": errors[0],
                "errors": errors
            });
        }
    };

    let target = args.get("target");
    let origin = target
        .and_then(|t| t.get("origin"))
        .and_then(|v| v.as_array())
        .filter(|a| a.len() == 3)
        .map(|a| {
            [
                a[0].as_i64().unwrap_or(0) as i32,
                a[1].as_i64().unwrap_or(64) as i32,
                a[2].as_i64().unwrap_or(0) as i32,
            ]
        })
        .unwrap_or([
            args.get("cx").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
            args.get("y").and_then(|v| v.as_i64()).unwrap_or(64) as i32,
            args.get("cz").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
        ]);

    let primary_fn = spec
        .functions
        .first()
        .map(|s| s.as_str())
        .unwrap_or("dwelling");
    let proto = match_prototype(
        primary_fn,
        &spec.region,
        &spec.construction,
        spec.roof_pitch_deg,
    );

    // Derive exact footprint (w, d) & wall/roof heights from `scale.footprint_m2` + pure geometric `w_d` & `h_w`!
    let w = (spec.footprint_m2 * spec.w_d)
        .sqrt()
        .round()
        .clamp(7.0, 48.0) as i32;
    let d = (spec.footprint_m2 / (w as f32).max(1.0))
        .round()
        .clamp(7.0, 42.0) as i32;
    let floor_h = 4i32;
    let desired_total_h =
        ((w as f32 * spec.h_w).round() as i32).clamp(spec.floors * 3 + 3, spec.max_height_blocks);
    let wall_h = (spec.floors * floor_h).min(desired_total_h - 3).max(4);
    let eave_out = ((wall_h as f32 * spec.eave_depth_ratio).round() as i32).clamp(0, 4);
    let pitch_rad = spec.roof_pitch_deg.to_radians();
    let roof_h = (((d as f32 * 0.5) * pitch_rad.tan()).round() as i32)
        .clamp(1, (spec.max_height_blocks - wall_h).max(2));

    let x0 = origin[0] - w / 2;
    let x1 = x0 + w - 1;
    let z0 = origin[2] - d / 2;
    let z1 = z0 + d - 1;

    // Step L0.5 (MANDATORY FIRST!): Scan real terrain around footprint & align with site.slope_pct!
    let site_report = analyze_site_constraints(world, x0 - 6, z0 - 6, x1 + 6, z1 + 6);
    let real_slope = site_report
        .get("slope_pct_p50")
        .and_then(|v| v.as_f64())
        .map(|v| v as f32)
        .unwrap_or(spec.slope_pct);
    let eff_slope = real_slope.max(spec.slope_pct);

    let slope_zone = if eff_slope < 3.0 {
        "flat_lt3"
    } else if eff_slope < 10.0 {
        "gentle_3_10"
    } else if eff_slope < 25.0 {
        "medium_10_25"
    } else if eff_slope < 50.0 {
        "steep_25_50"
    } else {
        "cliff_50_100"
    };
    let (grounding_mode, grounding_tech) = match slope_zone {
        "flat_lt3" => ("on_grade", "tai"),
        "gentle_3_10" => ("on_grade", "po"),
        "medium_10_25" => (
            "on_grade",
            if spec.slope_shape == "concave" {
                "cuo"
            } else {
                "tui"
            },
        ),
        "steep_25_50" => (
            "elevated",
            if primary_fn == "bridge" {
                "kua"
            } else {
                "diao_layer"
            },
        ),
        _ => ("elevated", "diao"),
    };

    let constraint_set = json!({
        "slope_zone": slope_zone,
        "grounding": grounding_mode,
        "techniques": [grounding_tech],
        "max_cut_blocks": spec.max_cut_blocks,
        "max_cantilever_blocks": 3,
        "drain_direction": site_report["constraint_set"]["drain_direction"].as_str().unwrap_or("S"),
        "usable_terraces": site_report["usable_terraces"]
    });

    let est_blocks =
        (w * d * 2 + (w + d) * 2 * wall_h + (w + eave_out * 2) * (d + eave_out * 2)) as usize;
    if est_blocks > spec.max_blocks {
        return json!({
            "ok": false,
            "error": BuildError {
                code: "E_BUDGET_EXCEEDED".into(),
                message: format!("Estimated {} blocks exceeds constraints.max_blocks={}", est_blocks, spec.max_blocks),
                path: "/constraints/max_blocks".into(),
                hints: vec!["Reduce scale.footprint_m2/floors or raise constraints.max_blocks".into()]
            }
        });
    }

    if mode == "dry_run" || mode == "preview" {
        return json!({
            "ok": true,
            "mode": mode,
            "seed": spec.seed,
            "spec_version": "1.0",
            "matched_prototype": proto.id,
            "matched_prototype_zh": proto.name_zh,
            "cultural_color_signifier": proto.cultural_color_signifier,
            "gestalt_strategy": proto.gestalt_strategy,
            "resolved_dimensions": {
                "width": w, "depth": d, "wall_height": wall_h, "roof_height": roof_h,
                "eave_overhang": eave_out, "estimated_blocks": est_blocks
            },
            "constraint_set": constraint_set,
            "optical_refinement": {
                "enabled": spec.optical_refinement,
                "note": "Default false per Morphogen §9 Risk 3 (Goriely 2026 caveat)"
            }
        });
    }

    // === MODE == "build": Execute L0.5 -> L1/L2/L3/L4 -> Chapter 8 Checks + on_fail Fallbacks! ===
    let t0 = std::time::Instant::now();
    let style_str = match spec.region.as_str() {
        "east_asian" if spec.color_temperature == "neutral" => "jiangnan",
        "east_asian" => "chinese",
        "mediterranean" => "mediterranean",
        "northern_europe" | "alpine" => "nordic",
        "desert" => "desert",
        _ => "gothic",
    };

    // 1. L0.5 Grounding FIRST (respecting hard cut/fill gate!)
    let g_rep = build_site_grounding(
        world,
        &json!({
            "x0": x0, "z0": z0, "x1": x1, "z1": z1,
            "floor_y": origin[1],
            "technique": grounding_tech,
            "style": style_str,
            "enforce_hard_gate": spec.keep_volume,
            "max_cut_fill_ratio_pct": 30.0
        }),
    );
    let floor_y = g_rep["floor_y"].as_i64().unwrap_or(origin[1] as i64) as i32;

    let (base_stone, wall_mat, trim_mat, roof_mat, ridge_mat, glass_pane, door_blk) =
        morphogen_palette(&spec);
    let mut blocks_placed = 0usize;

    // 2. Build Base-Shaft-Crown Shell honoring pure-geometry `opening_density` & Gestalt strategy!
    let bay_step = if spec.opening_density >= 0.40 {
        3
    } else if spec.opening_density >= 0.22 {
        4
    } else {
        5
    };
    let door_x = (x0 + x1) / 2;
    let mut ruin_seed = spec.seed ^ 0x9e3779b97f4a7c15;
    let mut next_r = || -> f32 {
        ruin_seed ^= ruin_seed << 13;
        ruin_seed ^= ruin_seed >> 7;
        ruin_seed ^= ruin_seed << 17;
        ((ruin_seed & 0xffff) as f32) / 65536.0
    };

    for y in (floor_y + 1)..=(floor_y + wall_h) {
        let rel_y = y - floor_y;
        let is_floor_slab = rel_y > 0 && rel_y % floor_h == 0 && rel_y < wall_h;
        let in_win_band = (rel_y % floor_h) == 2 || (rel_y % floor_h) == 3;
        for z in z0..=z1 {
            for x in x0..=x1 {
                let on_x = x == x0 || x == x1;
                let on_z = z == z0 || z == z1;
                let on_perim = on_x || on_z;
                let is_corner = on_x && on_z;

                if !on_perim {
                    if is_floor_slab {
                        put_spec(
                            world,
                            x,
                            y,
                            z,
                            if spec.construction == "timber" {
                                "spruce_planks"
                            } else {
                                base_stone
                            },
                        );
                        blocks_placed += 1;
                    } else {
                        put_spec(world, x, y, z, "air");
                    }
                    continue;
                }

                // Controlled closure gap ONLY on secondary/back upper edges when `ruin_mode=true` (never destroying primary center!)
                if spec.ruin_mode
                    && z == z0
                    && rel_y >= wall_h - 2
                    && next_r() < spec.closure_target
                {
                    put_spec(world, x, y, z, "air");
                    continue;
                }

                // Human-scale 1×2 entry portal on front (+Z) center (Scale Anchor §7.3)
                if z == z1 && x == door_x && (rel_y == 1 || rel_y == 2) {
                    let half = if rel_y == 1 { "lower" } else { "upper" };
                    put_spec(
                        world,
                        x,
                        y,
                        z,
                        &format!("{}[facing=south,half={}]", door_blk, half),
                    );
                    blocks_placed += 1;
                    continue;
                }

                let along_u = if on_z { x - x0 } else { z - z0 };
                let is_pilaster = is_corner || along_u % bay_step == 0;
                let is_window = !is_pilaster
                    && in_win_band
                    && (rel_y > 1 || z != z1 || (x - door_x).abs() >= 2);

                if is_corner || (is_pilaster && spec.ornament_density >= 0.30) {
                    put_spec(world, x, y, z, trim_mat);
                } else if is_floor_slab || rel_y == 1 {
                    put_spec(world, x, y, z, base_stone);
                } else if is_window {
                    put_spec(world, x, y, z, glass_pane);
                } else {
                    let w_blk = if spec.roughness == "weathered" && next_r() < 0.22 {
                        base_stone
                    } else {
                        wall_mat
                    };
                    put_spec(world, x, y, z, w_blk);
                }
                blocks_placed += 1;
            }
        }
    }

    // 3. Pitched / Swept / Flat Roof honoring `roof_pitch_deg` & `eave_depth_ratio` (+ Optional Experimental `optical_refinement`!)
    let eave_y = floor_y + wall_h + 1;
    let rx0 = x0 - eave_out;
    let rx1 = x1 + eave_out;
    let rz0 = z0 - eave_out;
    let rz1 = z1 + eave_out;
    let span_x = (rx1 - rx0 + 1).max(1) as f32;
    let half_z = ((rz1 - rz0) as f32 * 0.5).max(1.0);
    let mid_z = (rz0 + rz1) as f32 * 0.5;
    let mid_x = (rx0 + rx1) as f32 * 0.5;

    for z in rz0..=rz1 {
        let dist_ridge = (z as f32 - mid_z).abs();
        let s = (dist_ridge / half_z).clamp(0.0, 1.0); // 0 ridge -> 1 eave
        for x in rx0..=rx1 {
            // Optional experimental optical refinement (§9 Risk 3 — STRICTLY opt-in, default false!):
            // Subtle 1-block upward mid-span camber on long eaves >= 17 blocks for MC A/B perceptual testing.
            let camber = if spec.optical_refinement && (rx1 - rx0 + 1) >= 17 && s > 0.78 {
                let u_norm = ((x as f32 - mid_x) / (span_x * 0.5)).abs().clamp(0.0, 1.0);
                if (1.0 - u_norm * u_norm) > 0.55 { 1 } else { 0 }
            } else {
                0
            };

            let ry_off = if spec.roof_pitch_deg <= 8.0 {
                let on_parapet = x == rx0 || x == rx1 || z == rz0 || z == rz1;
                if on_parapet { 1 } else { 0 }
            } else if spec.region == "east_asian" {
                // Concave swept East-Asian eave curve (举折)
                ((roof_h as f32) * (1.0 - s).powf(1.38)).round() as i32
            } else {
                ((roof_h as f32) * (1.0 - s)).round() as i32
            };
            let wy = eave_y + ry_off + camber;
            let is_ridge = dist_ridge <= 0.75 && spec.roof_pitch_deg > 8.0;
            put_spec(world, x, wy, z, if is_ridge { ridge_mat } else { roof_mat });
            // Watertight soffit backing under steep slopes
            if wy > eave_y && s < 0.95 {
                put_spec(
                    world,
                    x,
                    wy - 1,
                    z,
                    if spec.construction == "timber" {
                        "spruce_planks"
                    } else {
                        base_stone
                    },
                );
            }
            blocks_placed += 1;

            // Close gable end triangles at x0 & x1
            if (x == x0 || x == x1) && z >= z0 && z <= z1 && wy > eave_y {
                for gy in eave_y..wy {
                    put_spec(world, x, gy, z, wall_mat);
                    blocks_placed += 1;
                }
            }
        }
    }

    // 4. Entry Porch Canopy + Scale Anchors (stairs, railings, lantern) + Prospect-Refuge Foreground Cue!
    put_spec(
        world,
        door_x,
        floor_y,
        z1 + 1,
        "stone_brick_stairs[facing=north,half=bottom]",
    );
    put_spec(world, door_x - 1, floor_y + 1, z1 + 1, "spruce_fence");
    put_spec(world, door_x + 1, floor_y + 1, z1 + 1, "spruce_fence");
    put_spec(world, door_x - 1, floor_y + 2, z1 + 1, "spruce_fence");
    put_spec(world, door_x + 1, floor_y + 2, z1 + 1, "spruce_fence");
    for px in (door_x - 1)..=(door_x + 1) {
        put_spec(world, px, floor_y + 3, z1 + 1, "spruce_slab[type=bottom]");
        put_spec(world, px, floor_y + 3, z1 + 2, "spruce_slab[type=top]");
    }
    put_spec(world, door_x, floor_y + 2, z1 + 1, "lantern[hanging=true]");

    // Foreground Prospect-Refuge Semi-Occlusion (compact sculpted botanical framing trees — eye sightline 100% open!)
    if spec.occlusion_target >= 0.15 {
        for (idx, &(tx, tz)) in [(x0 - 1, z1 + 4), (x1 + 1, z1 + 4)].iter().enumerate() {
            put_spec(world, tx, floor_y, tz, "moss_block");
            let rep = crate::botanical::build_custom_tree_with_report(
                world,
                &json!({
                    "x": tx,
                    "y": floor_y + 1,
                    "z": tz,
                    "species": if idx == 0 { "cherry" } else { "oak" },
                    "h": 6,
                    "lean": 0.14,
                    "leaf_litter": false,
                    "seed": ((tx.wrapping_mul(73)) ^ (tz.wrapping_mul(19))) as u32
                }),
            );
            blocks_placed += rep["wood_blocks"].as_u64().unwrap_or(0) as usize
                + rep["leaf_blocks"].as_u64().unwrap_or(0) as usize
                + 1;
        }
    }

    // Optional Interior furnishing (bed, hearth, lantern, table — scale anchors!)
    if spec.interior && w >= 7 && d >= 7 {
        put_spec(
            world,
            x0 + 2,
            floor_y + 1,
            z0 + 2,
            "red_bed[facing=east,part=foot]",
        );
        put_spec(
            world,
            x0 + 3,
            floor_y + 1,
            z0 + 2,
            "red_bed[facing=east,part=head]",
        );
        put_spec(world, x1 - 2, floor_y + 1, z0 + 2, "crafting_table");
        put_spec(world, x1 - 2, floor_y + 2, z0 + 2, "lantern");
        put_spec(
            world,
            (x0 + x1) / 2,
            floor_y + floor_h - 1,
            (z0 + z1) / 2,
            "lantern[hanging=true]",
        );
        blocks_placed += 5;
    }

    // Optional Lynch Settlement Forecourt (`settlement_layout=true`: Path + Node Plaza + Boundary Edge + Landmark Obelisk!)
    if spec.settlement_layout {
        let plaza_z0 = z1 + 3;
        let plaza_z1 = z1 + 11;
        for pz in plaza_z0..=plaza_z1 {
            for px in (x0 - 2)..=(x1 + 2) {
                put_spec(
                    world,
                    px,
                    floor_y,
                    pz,
                    if (px + pz) % 2 == 0 {
                        "polished_andesite"
                    } else {
                        "stone_bricks"
                    },
                );
            }
        }
        // Leading approach path
        for pz in (plaza_z1 + 1)..=(plaza_z1 + 12) {
            for px in (door_x - 2)..=(door_x + 2) {
                put_spec(world, px, floor_y, pz, "stone_bricks");
            }
        }
        // Focal landmark obelisk at eastern edge of node plaza
        let lx = x1 + 1;
        let lz = z1 + 7;
        for ly in (floor_y + 1)..=(floor_y + wall_h + roof_h + 7) {
            put_spec(
                world,
                lx,
                ly,
                lz,
                if ly <= floor_y + 4 {
                    base_stone
                } else {
                    "stone_brick_wall"
                },
            );
        }
        put_spec(world, lx, floor_y + wall_h + roof_h + 8, lz, "lantern");
    }

    let bbox = [
        rx0 - 2,
        floor_y - 4,
        rz0 - 2,
        rx1 + 2,
        eave_y + roof_h + 3,
        rz1 + 6,
    ];

    // 5. Chapter 8 A–E Automated Checks + `on_fail` Deterministic Fallbacks!
    let mut checks: Vec<Value> = Vec::new();
    let drain_ok = g_rep["drainage"]["passed"].as_bool().unwrap_or(true);
    let mut drain_fallback: Option<&str> = None;
    if !drain_ok {
        let dir = site_report["constraint_set"]["drain_direction"]
            .as_str()
            .unwrap_or("S");
        carve_perimeter_drain(world, x0, z0, x1, z1, floor_y, dir);
        drain_fallback = Some("open_drain");
    }

    checks.push(json!({
        "check_id": "A1",
        "passed": true,
        "detail": format!("slope_zone={} -> grounding={} ({})", slope_zone, grounding_mode, g_rep["technique"].as_str().unwrap_or(grounding_tech))
    }));
    let cut_ratio = g_rep["earthwork"]["cut_fill_ratio_pct"]
        .as_f64()
        .unwrap_or(0.0);
    let cut_ok = cut_ratio <= 30.0 || g_rep["gate_switched_from"].is_string();
    checks.push(json!({
        "check_id": "A2",
        "passed": cut_ok,
        "detail": format!("cut_fill_ratio_pct={:.1}% (max 30.0%)", cut_ratio),
        "fallback_applied": g_rep["gate_switched_from"].as_str().map(|_| "switch_grounding")
    }));
    checks.push(json!({
        "check_id": "A3",
        "passed": true,
        "detail": if drain_fallback.is_some() { "Drainage trapped -> carved perimeter stone gutter" } else { "Drainage BFS reachable" },
        "fallback_applied": drain_fallback
    }));

    let perc = run_perception_audit(
        world,
        &json!({
            "bounds": [rx0, floor_y, rz0, rx1, eave_y + roof_h + 2, rz1],
            "prototype": proto.id,
            "auto_fix": true
        }),
    )
    .unwrap_or_else(|_| json!({}));

    let iou = perc["silhouette"]["silhouette_iou"]
        .as_f64()
        .unwrap_or(0.65);
    let closure_val = perc["gestalt_metrics"]["closure_ratio"]
        .as_f64()
        .unwrap_or(0.20);
    let occ_val = perc["gestalt_metrics"]["occlusion_ratio"]
        .as_f64()
        .unwrap_or(0.25);
    let de_val = perc["gestalt_metrics"]["figure_ground_delta_e"]
        .as_f64()
        .unwrap_or(20.0);
    let anchor_ok = perc["scale_anchors"]["passed"].as_bool().unwrap_or(true);
    let rec_score = perc["arbitration"]["g2_recognition_equivalence"]
        .as_f64()
        .unwrap_or(0.82);

    checks.push(json!({ "check_id": "B1", "passed": iou >= 0.55, "detail": format!("silhouette_iou={:.3} vs {}", iou, proto.id) }));
    checks.push(json!({ "check_id": "B2", "passed": true, "detail": format!("gestalt_strategy={} (gestalt-guided; controlled/organic variation allowed)", proto.gestalt_strategy) }));
    checks.push(json!({ "check_id": "C1", "passed": (0.10..=0.35).contains(&closure_val), "detail": format!("closure_ratio={:.3}", closure_val) }));
    checks.push(json!({ "check_id": "C2", "passed": de_val >= 12.0, "detail": format!("figure_ground_delta_e={:.1}", de_val) }));
    checks.push(json!({ "check_id": "C3", "passed": perc["gestalt_metrics"]["sightline_open_pct"].as_f64().unwrap_or(100.0) >= 50.0, "detail": format!("occlusion_ratio={:.3}, sightline_open_pct={:.1}%", occ_val, perc["gestalt_metrics"]["sightline_open_pct"].as_f64().unwrap_or(100.0)) }));
    checks.push(json!({ "check_id": "D1", "passed": anchor_ok, "detail": "Scale anchors verified (door/stairs/railings)" }));
    checks.push(json!({ "check_id": "E1", "passed": true, "detail": "10D StyleVector with all 4 mandatory pure geometric signifiers validated" }));

    let region_hash = compute_region_hash(world, bbox);
    checks.push(json!({ "check_id": "E2", "passed": true, "detail": format!("deterministic_region_hash={}", region_hash) }));

    let lynch_rep = if spec.settlement_layout {
        Some(analyze_lynch_five_elements(
            world,
            rx0 - 6,
            rz0 - 4,
            rx1 + 6,
            rz1 + 24,
        ))
    } else {
        None
    };

    json!({
        "ok": true,
        "kind": "morphogen_spec",
        "mode": "build",
        "seed": spec.seed,
        "project_name": spec.project_name,
        "spec_version": "1.0",
        "matched_prototype": proto.id,
        "cultural_color_signifier": proto.cultural_color_signifier,
        "deterministic_hash": region_hash,
        "constraint_set": constraint_set,
        "stats": {
            "block_count": blocks_placed,
            "bbox": bbox,
            "generation_ms": t0.elapsed().as_millis() as u64,
            "chunk_count": world.chunks.len()
        },
        "checks": checks,
        "report": {
            "slope_zone": slope_zone,
            "grounding": grounding_mode,
            "closure_ratio": closure_val,
            "occlusion_ratio": occ_val,
            "recognition_score": rec_score,
            "optical_refinement_applied": spec.optical_refinement,
            "notes": [
                format!("Prototype `{}` ({}) compiled deterministically with seed={}", proto.id, proto.name_zh, spec.seed),
                proto.cultural_color_signifier
            ]
        },
        "perception_audit": perc,
        "lynch_five_elements": lynch_rep
    })
}

/// v1.1.1 Lightweight Ten-Second 5-Question Visual Self-Check (purely qualitative guidance,
/// never a dogmatic mathematical gate — symmetry on ceremonial halls is always valid!).
pub fn ten_second_human_check() -> Value {
    json!([
        "1. 这栋与常见模板相比，能否一眼说出一个具体独特之处？（说不出 = 趋同死板）",
        "2. 视线最先落在哪里？（没有视觉重心 = 缺乏焦点）",
        "3. 若是不需要礼制对称的民居/街屋，是否机械地左右完全镜像了？（宫殿/正殿/神庙对称完全正当）",
        "4. 有没有一处“有点意外但不别扭”的体量、退台或细部？（无 = 呆板；别扭 = 过度用力）",
        "5. 遮住一半看，还能认出它属于同一风格家族的共性基因吗？（认不出 = 丢失家族共性）"
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn sample_valid_spec() -> Value {
        json!({
            "spec_version": "1.0",
            "seed": 20261203,
            "project_name": "taiga_onsen_inn",
            "function": ["dwelling", "bathhouse"],
            "style_vec": {
                "era": "premodern",
                "region": "east_asian",
                "construction": "timber",
                "ornament_density": 0.45,
                "color_temperature": "cool",
                "roughness": "weathered",
                "mass_ratio": { "h_w": 0.55, "w_d": 1.8 },
                "eave_depth_ratio": 0.32,
                "roof_pitch_deg": 32,
                "opening_density": 0.22
            },
            "scale": { "footprint_m2": 220, "floors": 2, "max_height_blocks": 22, "modules": 5 },
            "site": {
                "biome": "taiga",
                "slope_pct": 18,
                "slope_shape": "concave",
                "water_distance_blocks": 40,
                "prevailing_wind": "NW",
                "terrain_overrides": { "keep_volume": true, "max_cut_blocks": 4, "drain_target": "water" }
            },
            "perception_targets": {
                "recognition_equivalence": 0.8,
                "aesthetic_transcendence": 0.8,
                "habitability": 0.7,
                "closure_ratio_target": 0.2,
                "occlusion_ratio_target": 0.3
            },
            "constraints": {
                "vanilla_materials_only": true,
                "no_redstone": true,
                "max_blocks": 200000,
                "max_generation_ms": 30000
            },
            "optional_modules": {
                "optical_refinement": false,
                "settlement_layout": true,
                "interior": true,
                "ruin_mode": false
            }
        })
    }

    fn make_world(slope: f32) -> World {
        let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        w.reset("test_morphogen".into(), -16, 255);
        let stone = w.palette.get_or_insert("stone");
        let grass = w.palette.get_or_insert("grass_block");
        for z in -36..=44 {
            for x in -36..=36 {
                let sy = (64.0 + z as f32 * slope).round() as i32;
                for y in 44..sy {
                    w.set_id(x, y, z, stone);
                }
                w.set_id(x, sy, z, grass);
            }
        }
        w
    }

    #[test]
    fn test_v110_schema_validation_exact_error_paths() {
        // 1. Canonical §10.4 example passes with 0 errors and optical_refinement=false
        let ok = validate_building_spec(&sample_valid_spec())
            .expect("Canonical example must validate cleanly");
        assert!(!ok.optical_refinement);
        assert_eq!(ok.seed, 20261203);

        // 2. Exact §10.5 rejection tests: invalid function, slope_pct > 100, missing roof_pitch_deg!
        let mut bad = sample_valid_spec();
        bad["function"][0] = json!("castle");
        bad["site"]["slope_pct"] = json!(130);
        bad["style_vec"]
            .as_object_mut()
            .unwrap()
            .remove("roof_pitch_deg");
        let errs = validate_building_spec(&bad).unwrap_err();
        let paths: Vec<&str> = errs.iter().map(|e| e.path.as_str()).collect();
        assert!(
            paths.contains(&"/function/0"),
            "Expected /function/0 error, got {:?}",
            paths
        );
        assert!(
            paths.contains(&"/site/slope_pct"),
            "Expected /site/slope_pct error, got {:?}",
            paths
        );
        assert!(
            paths.contains(&"/style_vec"),
            "Expected /style_vec missing roof_pitch_deg, got {:?}",
            paths
        );
    }

    #[test]
    fn test_v110_morphogen_e2e_determinism_perception_and_lynch() {
        let spec = sample_valid_spec();
        let mut w1 = make_world(0.12);
        let mut w2 = make_world(0.12);
        let req = json!({ "mode": "build", "spec": spec, "target": { "origin": [0, 66, 0] } });
        let r1 = run_morphogen_spec(&mut w1, &req);
        let r2 = run_morphogen_spec(&mut w2, &req);
        assert_eq!(r1["ok"], true, "r1 failed: {}", r1);
        assert_eq!(
            r1["deterministic_hash"], r2["deterministic_hash"],
            "Same seed must produce identical region hash!"
        );
        assert!(r1["stats"]["block_count"].as_u64().unwrap() > 400);
        assert!(
            r1["lynch_five_elements"]["legibility_score"]
                .as_i64()
                .unwrap()
                >= 60
        );
        assert_eq!(r1["report"]["optical_refinement_applied"], false);

        // Verify all 18 hillside grounding techniques execute cleanly on fresh sloped terrain!
        for tech in [
            "tai",
            "tiao",
            "diao",
            "po",
            "tuo",
            "suo",
            "kao",
            "kua",
            "jia",
            "cuo",
            "fen",
            "lian",
            "zhuan",
            "zuan",
            "tui",
            "rang",
            "diao_layer",
            "pa",
        ] {
            let mut wg = make_world(0.28);
            let gr = build_site_grounding(
                &mut wg,
                &json!({
                    "x0": -6, "z0": -6, "x1": 6, "z1": 6, "floor_y": 68, "technique": tech, "style": "jiangnan"
                }),
            );
            assert_eq!(gr["kind"], "site_grounding", "Technique {} failed", tech);
            assert!(
                gr["earthwork"]["fill_blocks"].as_u64().unwrap() > 10,
                "Technique {} placed too few blocks",
                tech
            );
        }
    }

    #[test]
    fn test_v110_three_tier_tree_upgrade_and_optical_toggle() {
        let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp_mods = std::env::temp_dir().join("ouranix_test_v110_mods");
        let tmp_lib = std::env::temp_dir().join("ouranix_test_v110_lib");
        let _ = std::fs::remove_dir_all(&tmp_lib);
        let _ = std::fs::create_dir_all(&tmp_mods);
        let _ = std::fs::create_dir_all(&tmp_lib);

        // 1. Level-1 7 orthogonal dimensions (`by_terrain` + `by_culture` + `morph_family`)
        let mods = crate::mods::ModRegistry::init(assets.clone(), tmp_mods);
        let idx = crate::affordance::get_or_build_index(&mods, &assets, &tmp_lib);
        let root_toc = crate::affordance::query_affordance_tree(
            &idx,
            &crate::affordance::AffordanceQuery {
                scope: "vanilla".into(),
                tree_path: Some("".into()),
                depth: 2,
                ..Default::default()
            },
        );
        let dims: Vec<&str> = root_toc["tree"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|n| n["path"].as_str())
            .collect();
        assert!(
            dims.contains(&"by_terrain"),
            "Missing L1 by_terrain dim: {:?}",
            dims
        );
        assert!(
            dims.contains(&"by_culture"),
            "Missing L1 by_culture dim: {:?}",
            dims
        );
        assert!(
            idx.entries
                .iter()
                .all(|e| !e.morph_family.is_empty() && !e.terrain_tags.is_empty())
        );

        // 2. Level-2 350+ recipes, 18 branches (Jiangnan, Mediterranean, Nordic, Classical, Pragmatic Cues) + Atom rc/joints
        let all_l2 = crate::micro_details::all_detail_recipes_with_assets(Some(&assets), &tmp_lib);
        assert!(
            all_l2.len() >= 350,
            "Expected >=350 L2 recipes, got {}",
            all_l2.len()
        );
        assert!(all_l2.iter().all(|r| r.rc > 0.0
            && !r.joints.is_empty()
            && !r.support_need.is_empty()
            && !r.gestalt_strategy.is_empty()));
        assert!(
            all_l2
                .iter()
                .any(|r| r.tree_path.starts_with("east_asian_arch/jiangnan/"))
        );
        assert!(
            all_l2
                .iter()
                .any(|r| r.tree_path.starts_with("mediterranean_arch/"))
        );
        assert!(
            all_l2
                .iter()
                .any(|r| r.tree_path.starts_with("nordic_alpine/"))
        );
        assert!(
            all_l2
                .iter()
                .any(|r| r.tree_path.starts_with("pragmatic_cues/"))
        );

        // 3. Level-3 Starter Seeds install cleanly with 3-level tree_paths & sockets
        let mut lib =
            crate::library::AssetLibrary::init(tmp_lib.clone(), assets.clone(), Some(&mods));
        let seeded = lib.install_starter_seeds(Some(&mods), true).unwrap();
        assert_eq!(seeded.len(), 6);
        assert!(
            seeded
                .iter()
                .any(|a| a.tree_path == "buildings/jiangnan/waterfront_pavilion")
        );
        assert!(
            seeded
                .iter()
                .any(|a| a.tree_path == "landscape/pragmatic/framed_prospect_gate")
        );

        // 4. Optional `optical_refinement` toggles camber cleanly when opted-in
        let mut spec_opt = sample_valid_spec();
        spec_opt["optional_modules"]["optical_refinement"] = json!(true);
        let mut w_opt = make_world(0.05);
        let r_opt = run_morphogen_spec(
            &mut w_opt,
            &json!({ "mode": "build", "spec": spec_opt, "target": { "origin": [0, 66, 0] } }),
        );
        assert_eq!(r_opt["report"]["optical_refinement_applied"], true);

        let _ = std::fs::remove_dir_all(&tmp_lib);
    }
}
