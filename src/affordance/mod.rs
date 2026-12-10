//! Level-1 Visual Affordance & Per-Face Multi-Tree Index (`src/affordance.rs`).
//!
//! Decouples every Minecraft vanilla & modded block's **scale-invariant geometric + per-face
//! texture essence** from its **scale-tagged real-world architectural metaphors**, mounted into
//! a 2–3 level multi-parent DAG taxonomy (`by_role/`, `by_shape/`, `by_face/`, `by_color/`,
//! `by_scale/`) for ultra-low-token progressive tree search by AI agents and humans.
//!
//! Also hot-loads optional external VLM-generated enrichments from:
//! - `<assets_dir>/block_affordances.json`
//! - `<root>/library/custom_affordances.json`

mod hero_data;
use hero_data::*;

use crate::color_gradient::{rgb_to_hex, rgb_to_lab};
use crate::mc_version::McVersion;
use crate::mods::ModRegistry;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;
use std::sync::OnceLock;
use std::time::UNIX_EPOCH;

/// Real-world architectural reuse tip when exposing a specific face of a block ("单面露出").
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExposedFaceTip {
    pub face: String,  // "top" | "bottom" | "side" | "back" | "front"
    pub state: String, // Example legal blockstate, e.g. "loom[facing=north]"
    pub metaphor_zh: String,
    pub metaphor_en: String,
    pub fits_scale: String, // "micro" | "standard" | "grand" | "micro|standard" | "all"
}

/// Scale-tagged real-world architectural metaphor ("现实映射带尺度标签").
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScaledMetaphor {
    pub role: String, // e.g. "corbel_bracket", "wheel_pulley", "column_base"
    pub label_zh: String,
    pub label_en: String,
    pub scale: String, // "micro" | "standard" | "grand" | "micro|standard" | "all"
    pub fits_span: String, // e.g. "1x1", "1x1..2x2", "2x2..4x4"
}

/// Live-analyzed per-face appearance summary (computed directly from atlas 16x16 RGBA tiles!).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FaceProfile {
    pub distinct_faces: bool,
    pub top_hex: String,
    pub side_hex: String,
    pub bottom_hex: String,
    pub top_pattern: String,
    pub side_pattern: String,
    pub bottom_pattern: String,
}

/// Canonical Level-1 entry for a single vanilla or modded block.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AffordanceEntry {
    pub id: String,
    pub namespace: String,
    pub name_en: String,
    pub name_zh: String,
    pub is_vanilla: bool,
    pub shape_archetype: String,
    pub shape_hint: String,
    pub bbox: [f32; 3],
    pub hollow_pct: u8,
    pub rgb: [u8; 3],
    pub hex: String,
    pub luma: u8,
    pub lab: [f32; 3],
    pub roughness: String,
    pub emissive: bool,
    pub transparent: bool,
    pub is_non_full_detail: bool,
    #[serde(default)]
    pub has_gravity: bool,
    pub faces: FaceProfile,
    pub exposed_face_tips: Vec<ExposedFaceTip>,
    pub metaphors: Vec<ScaledMetaphor>,
    pub tree_paths: Vec<String>,
    pub tags: Vec<String>,
    /// Morphogen L0 cross-material collapsed blockstate morphology family (形态族).
    #[serde(default)]
    pub morph_family: String,
    /// Morphogen L0.5 terrain grounding affinity tags (`flat_plinth`, `slope_retaining`, `elevated_stilt`, `waterfront_damp`).
    #[serde(default)]
    pub terrain_tags: Vec<String>,
    /// Morphogen §7.4 cultural/regional color-material signifiers (文化所指).
    #[serde(default)]
    pub cultural_signifiers: Vec<String>,
}

/// External JSON schema for optional VLM-generated enrichments (`block_affordances.json` / `custom_affordances.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalAffordancePatch {
    pub id: String,
    #[serde(default)]
    pub name_zh: Option<String>,
    #[serde(default)]
    pub shape_archetype: Option<String>,
    #[serde(default)]
    pub exposed_face_tips: Vec<ExposedFaceTip>,
    #[serde(default)]
    pub metaphors: Vec<ScaledMetaphor>,
    #[serde(default)]
    pub tree_paths: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalAffordanceFile {
    #[serde(default)]
    pub entries: Vec<ExternalAffordancePatch>,
}

/// Query parameters for Level-1 multi-dimensional tree search.
#[derive(Debug, Clone, Default)]
pub struct AffordanceQuery {
    pub scope: String, // "all" | "vanilla" | "mod"
    pub namespace: Option<String>,
    pub tree_path: Option<String>, // None = flat/filtered search; Some("") = root tree; Some("by_role/structural") = subtree
    pub depth: usize,              // Tree TOC depth (default 2)
    pub query: Option<String>,
    pub role: Option<String>,
    pub shape: Option<String>,
    pub color: Option<String>,
    pub scale: Option<String>,        // "micro" | "standard" | "grand"
    pub exposed_face: Option<String>, // "top" | "bottom" | "side" | "back" | "front" | "any_distinct"
    pub non_full_only: bool,
    pub exclude_gravity: bool,
    pub emissive_only: bool,
    pub transparent_only: bool,
    pub mc_version: Option<McVersion>, // Optional target MC version compatibility filter
    pub limit: usize,
    pub offset: usize,
}

/// Returns true if a Minecraft block is affected by survival gravity (falls when unsupported!).
pub fn block_has_gravity(raw_name: &str) -> bool {
    let base = raw_name
        .split('[')
        .next()
        .unwrap_or(raw_name)
        .strip_prefix("minecraft:")
        .unwrap_or(raw_name)
        .trim()
        .to_lowercase();
    matches!(
        base.as_str(),
        "anvil"
            | "chipped_anvil"
            | "damaged_anvil"
            | "pointed_dripstone"
            | "sand"
            | "red_sand"
            | "suspicious_sand"
            | "gravel"
            | "suspicious_gravel"
            | "dragon_egg"
    ) || base.ends_with("_concrete_powder")
}

/// Check whether a block ID natively exists in `ver`.
/// Returns `(is_native_compatible, optional_fallback_id)`.
/// Pure ID renames that exist natively under an older name (e.g. `iron_chain` -> `chain` in <=1.21.1)
/// return `(true, Some("chain"))`; genuinely newer blocks (e.g. `chiseled_tuff`, `copper_grate`, `crafter`,
/// `heavy_core`, `pale_oak_*` in `1.20.1`) return `(false, Some(substitute))`.
pub fn check_version_compat(id: &str, ver: McVersion) -> (bool, Option<&'static str>) {
    if let Some((ns, _)) = id.split_once(':')
        && ns != "minecraft"
    {
        return (true, None);
    }
    let base = id
        .split('[')
        .next()
        .unwrap_or(id)
        .strip_prefix("minecraft:")
        .unwrap_or(id)
        .trim();
    match ver.substitute_vanilla_block(base) {
        None => (true, None),
        Some(sub) => {
            if base == "iron_chain" && sub == "chain" {
                (true, Some(sub))
            } else {
                (false, Some(sub))
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct AffordanceIndex {
    pub entries: Vec<AffordanceEntry>,
    pub by_id: HashMap<String, usize>,
    pub tree_index: BTreeMap<String, Vec<usize>>,
    pub atlas_version: u64,
    pub custom_stamp: u64,
}

pub(super) static CACHED_INDEX: OnceLock<RwLock<Option<AffordanceIndex>>> = OnceLock::new();
pub(super) const EMBEDDED_BLOCK_AFFORDANCES_JSON: &str =
    include_str!("../../assets/block_affordances.json");

pub(super) fn file_mtime_stamp(path: &Path) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in path.to_string_lossy().as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    if let Ok(m) = fs::metadata(path) {
        h ^= m.len().rotate_left(13);
        if let Ok(t) = m.modified()
            && let Ok(d) = t.duration_since(UNIX_EPOCH)
        {
            h ^= d.as_secs().wrapping_mul(0x9e3779b97f4a7c15) ^ (d.subsec_nanos() as u64);
        }
    }
    h
}

/// Human-friendly Chinese + English taxonomy branch labels.
pub fn taxonomy_label(path: &str) -> (&'static str, &'static str) {
    match path {
        "by_role" => ("按建筑巧用与现实隐喻", "By Architectural Role & Metaphor"),
        "by_role/wall_cladding" => ("墙体主材 / 砌筑外墙", "Wall Cladding & Masonry"),
        "by_role/roof_tile" => ("屋面瓦材 / 坡顶覆材", "Roofing Tiles & Shingles"),
        "by_role/floor_paving" => ("地面铺装 / 广场石板", "Flooring & Plaza Paving"),
        "by_role/window_glazing" => ("采光透光 / 彩玻 / 窗格面", "Window Glazing & Stained Glass"),
        "by_role/structural" => ("结构构件与檐柱装饰", "Structural Trim, Columns & Brackets"),
        "by_role/structural/column_base" => {
            ("柱础 / 底座 / 重基座", "Column Base & Heavy Pedestal")
        }
        "by_role/structural/column_shaft" => ("细柱 / 立柱 / 撑杆", "Column Shaft, Post & Pillar"),
        "by_role/structural/corbel_bracket" => {
            ("牛腿 / 托架 / 悬臂承托", "Corbel, Bracket & Cantilever")
        }
        "by_role/structural/arch_trim" => ("拱沿 / 线脚 / 台阶倒角", "Arch Molding, Trim & Steps"),
        "by_role/structural/railing_grille" => {
            ("护栏 / 格栅 / 镂空窗格", "Railing, Grille & Mullion")
        }
        "by_role/structural/shutter_louver" => (
            "百叶窗扇 / 隔断门板 / 检修活板",
            "Shutters, Louvers & Hatches",
        ),
        "by_role/structural/roof_finial" => {
            ("屋脊尖顶 / 宝顶 / 避雷针", "Roof Finial, Spire & Tip")
        }
        "by_role/structural/chimney_cap" => ("烟囱帽 / 排烟口", "Chimney Cap & Flue"),

        "by_role/surface_face" => ("单面露出隐藏纹理（饰面）", "Single-Face Exposed Textures"),
        "by_role/surface_face/empty_shelf" => ("空书架 / 壁龛收纳格", "Empty Bookshelf & Cubby"),
        "by_role/surface_face/wood_panel" => {
            ("木饰板 / 护墙板 / 柜门", "Wood Paneling, Shutter & Cabinet")
        }
        "by_role/surface_face/metal_plate_vent" => {
            ("铆钉铁板 / 通风栅 / 配电面", "Riveted Metal Plate & Vent")
        }
        "by_role/surface_face/parquet_tile" => {
            ("拼花地砖 / 镶边石砖", "Parquet Floor & Framed Tile")
        }
        "by_role/surface_face/woven_mat" => (
            "榻榻米 / 草席 / 绳捆木箱",
            "Woven Tatami, Rattan & Rope Crate",
        ),
        "by_role/surface_face/carved_relief" => ("浮雕纹样 / 雕花腰线", "Carved Relief & Frieze"),

        "by_role/lighting_heat" => ("照明灯具与炉火热源", "Lighting, Lanterns & Hearth"),
        "by_role/lighting_heat/hanging_lamp" => {
            ("吊灯 / 悬吊灯头", "Hanging Lamp & Chandelier Head")
        }
        "by_role/lighting_heat/standing_lamp" => {
            ("台灯 / 柱灯 / 发光玻璃罩", "Standing Lamp & Frosted Globe")
        }
        "by_role/lighting_heat/hearth_glow" => {
            ("炉火 / 火盆 / 暗藏灯带", "Hearth, Brazier & Backlight")
        }

        "by_role/furniture_prop" => ("室内家具与叙事小品", "Furniture & Interior Props"),
        "by_role/furniture_prop/seat_surface" => {
            ("座面 / 扶手 / 椅背", "Seat, Armrest & Chair Back")
        }
        "by_role/furniture_prop/table_top" => {
            ("桌面 / 吧台 / 工作台面", "Tabletop, Counter & Bench")
        }
        "by_role/furniture_prop/container_basin" => {
            ("盆 / 槽 / 木桶 / 花盆", "Basin, Planter, Barrel & Pot")
        }
        "by_role/furniture_prop/reading_desk" => {
            ("书案 / 讲台 / 展示架", "Reading Desk, Lectern & Stand")
        }

        "by_role/mechanical_industrial" => {
            ("机械工业与航海构件", "Mechanical, Industrial & Nautical")
        }
        "by_role/mechanical_industrial/wheel_pulley" => {
            ("车轮 / 滑轮 / 齿轮", "Wheel, Pulley & Gear")
        }
        "by_role/mechanical_industrial/pipe_rod" => {
            ("细管 / 锁链 / 桅杆天线", "Pipe, Rod, Chain & Antenna")
        }
        "by_role/mechanical_industrial/valve_switch" => {
            ("阀门 / 拉杆 / 开关水龙头", "Valve, Lever, Tap & Switch")
        }
        "by_role/mechanical_industrial/gauge_panel" => {
            ("仪表盘 / 控制台 / 炮口", "Gauge, Console & Nozzle")
        }

        "by_role/nature_organic" => ("自然植被与有机点缀", "Nature, Foliage & Organic Accents"),
        "by_role/nature_organic/foliage_moss" => {
            ("苔藓 / 垂藤 / 盆栽树冠", "Moss, Hanging Vines & Topiary")
        }
        "by_role/nature_organic/crystal_spike" => {
            ("晶簇 / 钟乳尖刺 / 珊瑚", "Crystal Cluster & Spikes")
        }

        "by_shape" => (
            "按 3D 几何原语（尺度无关本质）",
            "By 3D Geometric Archetype (Scale-Invariant)",
        ),
        "by_shape/full_cube" => ("整块立方体", "Full Cubes"),
        "by_shape/full_cube/uniform" => ("六面一致整块", "Uniform All-Faces Cube"),
        "by_shape/full_cube/layered" => ("顶底/侧面异纹整块", "Distinct Top/Side/Bottom Cube"),
        "by_shape/full_cube/directional" => ("带方向功能面整块", "Directional Functional Cube"),
        "by_shape/full_cube/pillar_axis" => ("轴向柱体/原木", "Axis-Aligned Pillar / Log"),
        "by_shape/partial_solid" => ("局部切块与薄板", "Partial Solids & Thin Panels"),
        "by_shape/partial_solid/half_slab" => ("半砖（0.5 格高）", "Half Slabs (0.5h)"),
        "by_shape/partial_solid/stair_step" => ("L 形楼梯（40 态）", "L-Shaped Stairs"),
        "by_shape/partial_solid/thin_panel" => (
            "活板门/门扇薄板（0.19 厚）",
            "Thin Panels / Trapdoors / Doors",
        ),
        "by_shape/partial_solid/thin_mat" => {
            ("地毯/压力板薄片（0.06 高）", "Thin Mats / Carpets / Plates")
        }
        "by_shape/slender_linear" => ("细长柱杆与薄片格栅", "Slender Posts, Rods & Grilles"),
        "by_shape/slender_linear/wall_post" => {
            ("石墙/栅栏立柱（0.25~0.5 宽）", "Wall & Fence Posts")
        }
        "by_shape/slender_linear/thin_rod" => (
            "锁链/避雷针/末地烛细杆",
            "Chains, Lightning Rods & End Rods",
        ),
        "by_shape/slender_linear/grate_pane" => {
            ("栏杆/玻璃板/镂空格栅", "Bars, Panes & Open Grates")
        }
        "by_shape/sculpted_object" => ("异形雕塑与复合道具", "Sculpted & Multi-Part Objects"),
        "by_shape/sculpted_object/waisted_pedestal" => (
            "收腰基座（铁砧/漏斗/讲台）",
            "Waisted Pedestal / Anvil / Hopper",
        ),
        "by_shape/sculpted_object/wheel_bracket" => (
            "悬臂圆轮/支架（砂轮/钟）",
            "Wheel & Bracket (Grindstone / Bell)",
        ),
        "by_shape/sculpted_object/hollow_basin" => (
            "空心盆槽（炼药锅/堆肥桶/花盆）",
            "Hollow Basin / Cauldron / Pot",
        ),
        "by_shape/sculpted_object/hanging_body" => (
            "悬吊体（灯笼/潮涌核心/吊牌）",
            "Hanging Body / Lantern / Sign",
        ),
        "by_shape/sculpted_object/stand_cluster" => (
            "立架与簇状（酿造台/蜡烛/拉杆）",
            "Stands, Clusters & Levers",
        ),

        "by_face" => (
            "按单面纹理语法（局部露出专用）",
            "By Single-Face Texture Grammar",
        ),
        "by_face/empty_shelf" => ("空书架/收纳格面", "Empty Shelf Face"),
        "by_face/wood_panel" => ("木框/护墙/百叶木面", "Wood Panel / Louver Face"),
        "by_face/metal_vent" => ("铁板/铆钉/通风口面", "Metal Plate / Vent Face"),
        "by_face/parquet_tile" => ("拼花/镶边石砖面", "Parquet / Framed Tile Face"),
        "by_face/woven_mat" => ("编织/草席/绳捆面", "Woven / Tatami / Rope Face"),
        "by_face/carved_relief" => ("雕花/浮雕纹样面", "Carved Relief Face"),
        "by_face/distinct_top_bottom" => (
            "顶底与侧面贴图各异的方块",
            "Distinct Top/Side/Bottom Blocks",
        ),

        "by_color" => ("按 CIELAB 感知色系与明度", "By CIELAB Color Family & Luma"),
        "by_color/warm_wood" => ("暖木与棕褐系", "Warm Wood & Brown"),
        "by_color/warm_wood/light" => ("浅木/桦木/苍白橡木", "Light Wood"),
        "by_color/warm_wood/mid" => ("橡木/云杉/丛林木", "Mid Wood"),
        "by_color/warm_wood/dark" => ("深色橡木/黑胡桃", "Dark Wood"),
        "by_color/stone_neutral" => ("黑白灰石材系", "Stone & Neutrals"),
        "by_color/stone_neutral/white" => ("纯白/石英/方解石", "White / Marble"),
        "by_color/stone_neutral/light_gray" => ("浅灰/安山岩/闪长岩", "Light Gray"),
        "by_color/stone_neutral/dark_slate" => ("深灰/深板岩/玄武岩", "Dark Slate"),
        "by_color/stone_neutral/black" => ("炭黑/黑曜石/黑石", "Black / Obsidian"),
        "by_color/copper_metal" => ("金属与氧化铜系", "Copper & Metals"),
        "by_color/copper_metal/gold_brass" => ("金黄/黄铜", "Gold & Brass"),
        "by_color/copper_metal/copper_orange" => ("原铜/锈橙", "Raw & Exposed Copper"),
        "by_color/copper_metal/oxidized_teal" => ("青铜/氧化绿蓝", "Weathered & Oxidized Teal"),
        "by_color/terracotta_brick" => ("红砖/陶瓦/暖赤系", "Brick, Terracotta & Crimson"),
        "by_color/foliage_green" => ("绿植/苔藓/翡翠系", "Foliage & Green"),
        "by_color/accent_vivid" => ("彩玻/宝石/高饱和点缀", "Vivid Glass, Gem & Accents"),
        "by_color/accent_vivid/blue_indigo" => ("深蓝/靛青/青金石系", "Blue & Indigo Accents"),
        "by_color/accent_vivid/purple_magenta" => {
            ("紫晶/洋红/秘术紫系", "Purple & Magenta Accents")
        }
        "by_color/accent_vivid/red_pink" => ("朱红/樱粉/玫瑰红系", "Red & Pink Accents"),
        "by_color/accent_vivid/yellow_amber" => ("明黄/琥珀/暖橙点缀", "Yellow & Amber Accents"),

        "by_scale" => ("按适用建筑尺度档位", "By Architectural Scale Tier"),
        "by_scale/micro" => (
            "微型尺度（1:1 室内/凉亭，1~2 格巧用）",
            "Micro Scale (1:1, 1–2 blocks)",
        ),
        "by_scale/standard" => (
            "标准尺度（1.5:1 宅院街区，2~4 格构件）",
            "Standard Scale (1.5:1, 2–4 blocks)",
        ),
        "by_scale/grand" => (
            "宏大尺度（3:1+ 宫殿大教堂，大面肌理）",
            "Grand Scale (3:1+, monumental)",
        ),

        "by_terrain" => (
            "按地形接地适配（L0.5 坡地/架空/临水）",
            "By Terrain Grounding Affinity (L0.5)",
        ),
        "by_terrain/flat_plinth" => (
            "平地台基与勒脚型（<10% 平缓地）",
            "Flat Plinth & Podium (<10% slope)",
        ),
        "by_terrain/slope_retaining" => (
            "坡地挡土/错层/筑台型（10%–35% 坡地）",
            "Slope Retaining & Terrace (10%–35%)",
        ),
        "by_terrain/elevated_stilt" => (
            "陡坡架空/吊脚/悬挑型（>25% 陡崖）",
            "Elevated Stilt & Cantilever (>25%)",
        ),
        "by_terrain/waterfront_damp" => (
            "临水防潮/石埠/排水沟型",
            "Waterfront, Damp-Proof & Drainage",
        ),

        "by_culture" => (
            "按地域文化与色彩所指（§7.4 语义）",
            "By Regional Culture & Color Signifier",
        ),
        "by_culture/east_asian_imperial" => (
            "东亚官式宫殿（朱墙/黄琉璃/汉白玉台基）",
            "East Asian Imperial (Vermilion, Gold, Marble)",
        ),
        "by_culture/jiangnan_scholar" => (
            "江南文人水乡（粉墙黛瓦/青石板/素木）",
            "Jiangnan Scholar (White Plaster, Slate Tile, Timber)",
        ),
        "by_culture/mediterranean_lime" => (
            "地中海暖石拱廊（白灰泥/赤陶瓦/暖砂岩）",
            "Mediterranean Lime, Terracotta & Warm Stone",
        ),
        "by_culture/nordic_alpine" => (
            "北欧与高山木石（深云杉/暗板岩/原石暖炉）",
            "Nordic & Alpine (Dark Timber, Slate, Cobble)",
        ),
        "by_culture/desert_byzantine" => (
            "荒漠与拜占庭（暖砂岩/夯土砖/青金青铜釉）",
            "Desert & Byzantine (Sandstone, Mudbrick, Azure/Gold)",
        ),
        "by_culture/gothic_classical" => (
            "欧式哥特与古典巴洛克（凝灰石灰石/氧化铜顶）",
            "Gothic & Classical Baroque (Limestone, Tuff, Patina)",
        ),
        "by_culture/industrial_cyber" => (
            "蒸汽工业与赛博科幻（黑石铆铁/铜管/霓虹光效）",
            "Industrial Steampunk & Cyberpunk (Dark Iron, Copper, Neon)",
        ),
        _ => ("分类节点", "Category Node"),
    }
}

mod classify;
mod index_build;
mod query;
#[cfg(test)]
mod tests;

use index_build::HeroSpec;
pub use index_build::get_or_build_index;
pub use query::{build_family_cluster_summary, query_affordance_tree, resolve_tree_path};
pub(crate) use query::{count_query_token_hits, expand_token_synonyms, levenshtein_dist};
