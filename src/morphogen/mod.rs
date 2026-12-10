//! Building specification validator, spatial perception auditor, urban legibility analyzer, and auto-fallback rules.
//!
//! - **Is / Is not**: Validates declarative `BuildingSpec` inputs and evaluates quantitative spatial metrics
//!   (`closure_ratio`, `occlusion_ratio`, scale anchors, silhouette IoU, figure-ground CIELAB ΔE, Lynch
//!   5-elements); not a general aesthetic scorer and not invoked automatically unless requested.
//! - **Must / Must not**: `audit_perception` MUST keep `closure_ratio` and `occlusion_ratio` strictly separate;
//!   experimental `optical_refinement` MUST default to `false` (strictly opt-in).
//! - **Boundaries & caveats**: Metrics operate on occupied voxel bounding boxes and assume a non-empty world;
//!   fallback actions (`switch_grounding`, `open_drain`, etc.) mutate `World` only when explicitly executed.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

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

mod builder;
mod perception;
mod spec;
pub use builder::*;
pub use perception::*;
pub use spec::*;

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
mod tests;
