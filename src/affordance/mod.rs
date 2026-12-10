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

static CACHED_INDEX: OnceLock<RwLock<Option<AffordanceIndex>>> = OnceLock::new();
const EMBEDDED_BLOCK_AFFORDANCES_JSON: &str = include_str!("../../assets/block_affordances.json");

fn file_mtime_stamp(path: &Path) -> u64 {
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

/// Analyze a 16x16 RGBA tile into `(hex, luma, roughness_label, pattern_label, opaque_frac)`.
fn analyze_tile_rgba(
    tile: Option<&[u8; 1024]>,
    fallback_rgb: [u8; 3],
) -> (String, u8, String, String, f32) {
    let Some(pxs) = tile else {
        let rf = [
            fallback_rgb[0] as f32 / 255.0,
            fallback_rgb[1] as f32 / 255.0,
            fallback_rgb[2] as f32 / 255.0,
        ];
        let lab = rgb_to_lab(rf);
        return (
            rgb_to_hex(rf),
            lab[0].round().clamp(0.0, 100.0) as u8,
            "textured".to_string(),
            "solid".to_string(),
            1.0,
        );
    };

    let mut r_sum = 0.0f32;
    let mut g_sum = 0.0f32;
    let mut b_sum = 0.0f32;
    let mut y_grid = [0.0f32; 256];
    let mut a_grid = [false; 256];
    let mut opaque_n = 0u32;
    let mut y_sum = 0.0f32;
    let mut y2_sum = 0.0f32;
    let mut border_sum = 0.0f32;
    let mut border_n = 0u32;
    let mut inner_sum = 0.0f32;
    let mut inner_n = 0u32;

    for py in 0..16usize {
        for px in 0..16usize {
            let idx = py * 16 + px;
            let o = idx * 4;
            let a = pxs[o + 3];
            if a >= 128 {
                let r = pxs[o] as f32;
                let g = pxs[o + 1] as f32;
                let b = pxs[o + 2] as f32;
                let y = 0.299 * r + 0.587 * g + 0.114 * b;
                y_grid[idx] = y;
                a_grid[idx] = true;
                r_sum += r;
                g_sum += g;
                b_sum += b;
                y_sum += y;
                y2_sum += y * y;
                opaque_n += 1;
                if px == 0 || px == 15 || py == 0 || py == 15 {
                    border_sum += y;
                    border_n += 1;
                } else if (3..=12).contains(&px) && (3..=12).contains(&py) {
                    inner_sum += y;
                    inner_n += 1;
                }
            }
        }
    }

    let opaque_frac = opaque_n as f32 / 256.0;
    let mean_rgb = if opaque_n >= 4 {
        [
            (r_sum / opaque_n as f32) / 255.0,
            (g_sum / opaque_n as f32) / 255.0,
            (b_sum / opaque_n as f32) / 255.0,
        ]
    } else {
        [
            fallback_rgb[0] as f32 / 255.0,
            fallback_rgb[1] as f32 / 255.0,
            fallback_rgb[2] as f32 / 255.0,
        ]
    };
    let hex = rgb_to_hex(mean_rgb);
    let lab = rgb_to_lab(mean_rgb);
    let luma = lab[0].round().clamp(0.0, 100.0) as u8;

    let std_y = if opaque_n >= 4 {
        let m = y_sum / opaque_n as f32;
        ((y2_sum / opaque_n as f32) - m * m).max(0.0).sqrt()
    } else {
        0.0
    };
    let roughness = if std_y < 10.0 {
        "smooth"
    } else if std_y < 26.0 {
        "textured"
    } else {
        "noisy"
    };

    // Directional gradient analysis for texture grammar (slatted/striped/framed/cutout/speckled/solid)
    let mut dx_sum = 0.0f32;
    let mut dy_sum = 0.0f32;
    let mut pair_n = 0u32;
    for py in 0..15usize {
        for px in 0..15usize {
            let i = py * 16 + px;
            if a_grid[i] && a_grid[i + 1] && a_grid[i + 16] {
                dx_sum += (y_grid[i + 1] - y_grid[i]).abs();
                dy_sum += (y_grid[i + 16] - y_grid[i]).abs();
                pair_n += 1;
            }
        }
    }

    let pattern = if opaque_frac < 0.85 && opaque_frac > 0.05 {
        "cutout_grille"
    } else if std_y < 6.5 {
        "smooth_solid"
    } else if border_n >= 16
        && inner_n >= 16
        && ((border_sum / border_n as f32) - (inner_sum / inner_n as f32)).abs() > 16.0
    {
        "bordered_frame"
    } else if pair_n >= 32 {
        let ratio = (dx_sum + 1.0) / (dy_sum + 1.0);
        if ratio > 1.65 {
            "vert_slatted"
        } else if ratio < 0.60 {
            "horiz_striped"
        } else if std_y >= 24.0 {
            "speckled_grain"
        } else {
            "textured_grid"
        }
    } else {
        "textured_grid"
    };

    (
        hex,
        luma,
        roughness.to_string(),
        pattern.to_string(),
        opaque_frac,
    )
}

/// Morphogen L0 cross-material collapsed blockstate morphology family (形态族).
fn classify_morph_family(name: &str, arch: &str) -> String {
    let n = name.to_lowercase();
    let mat_class = if n.contains("wood")
        || n.contains("plank")
        || n.contains("log")
        || n.contains("oak")
        || n.contains("spruce")
        || n.contains("birch")
        || n.contains("jungle")
        || n.contains("acacia")
        || n.contains("cherry")
        || n.contains("mangrove")
        || n.contains("bamboo")
        || n.contains("crimson")
        || n.contains("warped")
        || n.contains("poplar")
    {
        "timber"
    } else if n.contains("copper")
        || n.contains("iron")
        || n.contains("gold")
        || n.contains("chain")
        || n.contains("anvil")
        || n.contains("cauldron")
        || n.contains("bell")
    {
        "metal"
    } else if n.contains("glass") || n.contains("ice") {
        "glazing"
    } else if n.contains("terracotta")
        || n.contains("brick")
        || n.contains("mud")
        || n.contains("clay")
        || n.contains("resin")
    {
        "ceramic_masonry"
    } else if n.contains("leaves")
        || n.contains("moss")
        || n.contains("vine")
        || n.contains("azalea")
        || n.contains("flower")
        || n.contains("fern")
        || n.contains("grass")
    {
        "botanical"
    } else if n.contains("wool")
        || n.contains("carpet")
        || n.contains("banner")
        || n.contains("bed")
    {
        "textile"
    } else if n.contains("stone")
        || n.contains("deepslate")
        || n.contains("tuff")
        || n.contains("andesite")
        || n.contains("diorite")
        || n.contains("granite")
        || n.contains("quartz")
        || n.contains("calcite")
        || n.contains("blackstone")
        || n.contains("prismarine")
        || n.contains("basalt")
    {
        "stone_masonry"
    } else {
        "composite"
    };
    format!("{}_{}", mat_class, arch)
}

/// Morphogen L0.5 terrain grounding affinity classification (`by_terrain/*`).
fn classify_terrain_paths(
    name: &str,
    arch: &str,
    transparent: bool,
    has_gravity: bool,
) -> (Vec<&'static str>, Vec<String>) {
    let n = name.to_lowercase();
    let mut paths: Vec<&'static str> = Vec::new();
    let mut tags: Vec<String> = Vec::new();

    if has_gravity {
        paths.push("by_terrain/flat_plinth");
        tags.push("flat_plinth".into());
        return (paths, tags);
    }

    let is_heavy_stone = n.contains("stone")
        || n.contains("deepslate")
        || n.contains("tuff")
        || n.contains("andesite")
        || n.contains("diorite")
        || n.contains("granite")
        || n.contains("blackstone")
        || n.contains("basalt")
        || n.contains("brick")
        || n.contains("cobble")
        || n.contains("quartz")
        || n.contains("calcite")
        || n.contains("prismarine");
    let is_timber_frame = n.contains("log")
        || n.contains("wood")
        || n.contains("plank")
        || n.contains("fence")
        || n.contains("spruce")
        || n.contains("dark_oak")
        || n.contains("oak")
        || n.contains("bamboo")
        || n.contains("mangrove");
    let is_damp_safe = n.contains("mossy")
        || n.contains("prismarine")
        || n.contains("deepslate")
        || n.contains("cobblestone")
        || n.contains("tuff")
        || n.contains("stone_brick")
        || n.contains("mud_brick")
        || n.contains("mangrove")
        || n.contains("copper")
        || n.contains("grate")
        || n.contains("iron_bars")
        || n.contains("lantern")
        || n.contains("oxidized")
        || n.contains("weathered");

    if is_heavy_stone && !transparent {
        paths.push("by_terrain/flat_plinth");
        tags.push("flat_plinth".into());
        paths.push("by_terrain/slope_retaining");
        tags.push("slope_retaining".into());
    }
    if is_timber_frame
        || matches!(
            arch,
            "pillar_axis" | "wall_post" | "thin_rod" | "stair_step" | "half_slab"
        )
    {
        paths.push("by_terrain/elevated_stilt");
        tags.push("elevated_stilt".into());
    }
    if is_damp_safe {
        paths.push("by_terrain/waterfront_damp");
        tags.push("waterfront_damp".into());
    }
    if paths.is_empty() {
        paths.push("by_terrain/flat_plinth");
        tags.push("flat_plinth".into());
    }
    (paths, tags)
}

/// Morphogen §7.4 cultural & regional color-material signifier classification (`by_culture/*`).
fn classify_culture_paths(name: &str, rgb: [u8; 3], luma: u8) -> (Vec<&'static str>, Vec<String>) {
    let n = name.to_lowercase();
    let mut paths: Vec<&'static str> = Vec::new();
    let mut sigs: Vec<String> = Vec::new();

    if n.contains("red_terracotta")
        || n.contains("red_nether")
        || n.contains("crimson")
        || n.contains("gold")
        || n.contains("yellow_glazed")
        || n.contains("cinnabar")
        || n.contains("mangrove")
        || n.contains("quartz")
        || n.contains("lantern")
        || n.contains("dark_prismarine")
    {
        paths.push("by_culture/east_asian_imperial");
        sigs.push("east_asian_imperial:礼制朱红/琉璃金/白玉台基".into());
    }
    if n.contains("calcite")
        || n.contains("white_concrete")
        || n.contains("diorite")
        || n.contains("deepslate_tile")
        || n.contains("gray_terracotta")
        || n.contains("dark_oak")
        || n.contains("bamboo")
        || n.contains("moss")
        || n.contains("andesite")
        || n.contains("spruce_trapdoor")
        || n.contains("cherry")
    {
        paths.push("by_culture/jiangnan_scholar");
        sigs.push("jiangnan_scholar:粉墙黛瓦/青石水乡/文人素木".into());
    }
    if n.contains("terracotta")
        || n.contains("brick")
        || n.contains("sandstone")
        || n.contains("calcite")
        || n.contains("white_terracotta")
        || n.contains("orange")
        || n.contains("acacia")
        || n.contains("jungle")
        || n.contains("flower_pot")
        || n.contains("azalea")
        || n.contains("copper")
    {
        paths.push("by_culture/mediterranean_lime");
        sigs.push("mediterranean_lime:暖阳白灰泥/赤陶坡瓦/庭院暖石".into());
    }
    if n.contains("spruce")
        || n.contains("dark_oak")
        || n.contains("pale_oak")
        || n.contains("deepslate")
        || n.contains("cobble")
        || n.contains("stone_brick")
        || n.contains("snow")
        || n.contains("campfire")
        || n.contains("tuff")
        || n.contains("basalt")
        || n.contains("birch")
    {
        paths.push("by_culture/nordic_alpine");
        sigs.push("nordic_alpine:寒带深木/冷灰石砌/陡坡抗雪".into());
    }
    if n.contains("sandstone")
        || n.contains("mud_brick")
        || n.contains("terracotta")
        || n.contains("lapis")
        || n.contains("blue_glazed")
        || n.contains("cyan_glazed")
        || n.contains("gold")
        || n.contains("oxidized_cut_copper")
        || n.contains("prismarine")
    {
        paths.push("by_culture/desert_byzantine");
        sigs.push("desert_byzantine:大漠夯土砂岩/拜占庭金蓝釉顶".into());
    }
    if n.contains("stone_brick")
        || n.contains("tuff")
        || n.contains("andesite")
        || n.contains("quartz")
        || n.contains("smooth_sandstone")
        || n.contains("weathered_cut_copper")
        || n.contains("oxidized_cut_copper")
        || n.contains("stained_glass")
        || n.contains("deepslate_brick")
        || n.contains("calcite")
    {
        paths.push("by_culture/gothic_classical");
        sigs.push("gothic_classical:雕砌石灰石/铜绿穹顶/古典柱廊".into());
    }
    if n.contains("iron")
        || n.contains("copper")
        || n.contains("blackstone")
        || n.contains("deepslate")
        || n.contains("blast_furnace")
        || n.contains("piston")
        || n.contains("observer")
        || n.contains("sea_lantern")
        || n.contains("froglight")
        || n.contains("cyan_concrete")
        || n.contains("magenta")
        || n.contains("chain")
        || n.contains("rod")
    {
        paths.push("by_culture/industrial_cyber");
        sigs.push("industrial_cyber:铆铁黑石/工业铜管/赛博霓虹".into());
    }
    if paths.is_empty() {
        // Fallback by perceptual lightness/warmth so every block has a cultural color signifier!
        let warm = rgb[0] as i32 - rgb[2] as i32;
        if luma >= 72 {
            paths.push("by_culture/mediterranean_lime");
            sigs.push("mediterranean_lime:高明度浅色墙面/反射暖光".into());
        } else if warm > 24 {
            paths.push("by_culture/desert_byzantine");
            sigs.push("desert_byzantine:暖色土石基调".into());
        } else if luma <= 35 {
            paths.push("by_culture/nordic_alpine");
            sigs.push("nordic_alpine:深沉冷色调稳重压顶".into());
        } else {
            paths.push("by_culture/gothic_classical");
            sigs.push("gothic_classical:中性建筑石木过渡色".into());
        }
    }
    (paths, sigs)
}

fn classify_color_tree_path(rgb: [u8; 3], luma: u8, name: &str) -> String {
    let rf = [
        rgb[0] as f32 / 255.0,
        rgb[1] as f32 / 255.0,
        rgb[2] as f32 / 255.0,
    ];
    let max_c = rf[0].max(rf[1]).max(rf[2]);
    let min_c = rf[0].min(rf[1]).min(rf[2]);
    let delta = max_c - min_c;
    let sat = if max_c > 1e-4 { delta / max_c } else { 0.0 };

    // 1. Check foliage/leaves/moss BEFORE wood names so oak_leaves/spruce_sapling never land in warm_wood!
    if name.contains("cherry_leaves") || name.contains("cherry_sapling") || name == "pink_petals" {
        return "by_color/accent_vivid/red_pink".to_string();
    }
    if name.contains("pale_oak_leaves")
        || name.contains("pale_oak_sapling")
        || name.contains("pale_moss")
        || name.contains("pale_hanging_moss")
    {
        return "by_color/stone_neutral/light_gray".to_string();
    }
    if name.contains("mossy_stone") || name.contains("mossy_cobblestone") {
        return "by_color/stone_neutral/light_gray".to_string();
    }
    if name == "bamboo"
        || name == "bamboo_block"
        || name.contains("leaves")
        || name.contains("sapling")
        || name.contains("moss")
        || name.contains("vine")
        || name.contains("azalea")
        || name.contains("grass")
        || name.contains("kelp")
        || name.contains("fern")
        || name.contains("lily_pad")
        || name.contains("bush")
    {
        return "by_color/foliage_green".to_string();
    }

    // 2. Explicit semantic boosts for copper/wood/gold/brick
    if name.contains("oxidized")
        || name.contains("weathered")
        || name.contains("prismarine")
        || name.contains("warped")
    {
        return "by_color/copper_metal/oxidized_teal".to_string();
    }
    if name.contains("gold")
        || name.contains("bell")
        || name.contains("brass")
        || name.contains("raw_gold")
        || name.contains("glowstone")
        || name.contains("ochre")
    {
        return "by_color/copper_metal/gold_brass".to_string();
    }
    if name.contains("copper") {
        return "by_color/copper_metal/copper_orange".to_string();
    }
    if name.contains("birch")
        || name.contains("pale_oak")
        || name.contains("bamboo")
        || name.contains("poplar")
        || (name.contains("sandstone") && !name.contains("red_"))
    {
        return "by_color/warm_wood/light".to_string();
    }
    if name.contains("dark_oak")
        || name.contains("spruce")
        || name.contains("barrel")
        || name.contains("composter")
        || name.contains("bookshelf")
        || name.contains("loom")
        || name.contains("jukebox")
        || name.contains("note_block")
        || name.contains("lectern")
        || name.contains("cartography")
    {
        return if name.contains("dark_oak") || luma < 36 {
            "by_color/warm_wood/dark".to_string()
        } else {
            "by_color/warm_wood/mid".to_string()
        };
    }
    if name.contains("oak")
        || name.contains("jungle")
        || name.contains("acacia")
        || name.contains("beehive")
        || name.contains("fletching")
        || name.contains("chest")
        || name.contains("ladder")
        || name.contains("scaffolding")
    {
        return "by_color/warm_wood/mid".to_string();
    }
    if name.contains("brick")
        && !name.contains("stone_brick")
        && !name.contains("deepslate")
        && !name.contains("tuff")
        && !name.contains("blackstone")
        && !name.contains("quartz")
        && !name.contains("prismarine")
        && !name.contains("end_stone")
    {
        return "by_color/terracotta_brick".to_string();
    }

    if sat < 0.16 {
        if luma >= 78 {
            "by_color/stone_neutral/white".to_string()
        } else if luma >= 46 {
            "by_color/stone_neutral/light_gray".to_string()
        } else if luma >= 22 {
            "by_color/stone_neutral/dark_slate".to_string()
        } else {
            "by_color/stone_neutral/black".to_string()
        }
    } else {
        // Hue in degrees 0..360
        let h = if delta < 1e-5 {
            0.0
        } else if (max_c - rf[0]).abs() < 1e-5 {
            60.0 * (((rf[1] - rf[2]) / delta).rem_euclid(6.0))
        } else if (max_c - rf[1]).abs() < 1e-5 {
            60.0 * (((rf[2] - rf[0]) / delta) + 2.0)
        } else {
            60.0 * (((rf[0] - rf[1]) / delta) + 4.0)
        };
        if (18.0..45.0).contains(&h) {
            if sat >= 0.72 && luma >= 55 {
                "by_color/accent_vivid/yellow_amber".to_string()
            } else if luma >= 66 {
                "by_color/warm_wood/light".to_string()
            } else if luma >= 38 {
                "by_color/warm_wood/mid".to_string()
            } else {
                "by_color/warm_wood/dark".to_string()
            }
        } else if (45.0..72.0).contains(&h) {
            if name.contains("yellow")
                || name.contains("amber")
                || name.contains("honey")
                || name.contains("sulfur")
                || name.contains("dandelion")
            {
                "by_color/accent_vivid/yellow_amber".to_string()
            } else {
                "by_color/copper_metal/gold_brass".to_string()
            }
        } else if (72.0..155.0).contains(&h) {
            "by_color/foliage_green".to_string()
        } else if (155.0..205.0).contains(&h) {
            "by_color/copper_metal/oxidized_teal".to_string()
        } else if (205.0..258.0).contains(&h) {
            "by_color/accent_vivid/blue_indigo".to_string()
        } else if (258.0..318.0).contains(&h) {
            "by_color/accent_vivid/purple_magenta".to_string()
        } else if (h < 18.0 || h >= 340.0) && sat < 0.62 {
            "by_color/terracotta_brick".to_string()
        } else {
            "by_color/accent_vivid/red_pink".to_string()
        }
    }
}

fn color_bucket_matches_rgb(rgb: [u8; 3], bucket: &str) -> bool {
    let rf = [
        rgb[0] as f32 / 255.0,
        rgb[1] as f32 / 255.0,
        rgb[2] as f32 / 255.0,
    ];
    let max_c = rf[0].max(rf[1]).max(rf[2]);
    let min_c = rf[0].min(rf[1]).min(rf[2]);
    let delta = max_c - min_c;
    let sat = if max_c > 1e-4 { delta / max_c } else { 0.0 };
    let luma = 0.299 * rf[0] + 0.587 * rf[1] + 0.114 * rf[2];
    let h = if delta < 1e-5 {
        0.0
    } else if (max_c - rf[0]).abs() < 1e-5 {
        60.0 * (((rf[1] - rf[2]) / delta).rem_euclid(6.0))
    } else if (max_c - rf[1]).abs() < 1e-5 {
        60.0 * (((rf[2] - rf[0]) / delta) + 2.0)
    } else {
        60.0 * (((rf[0] - rf[1]) / delta) + 4.0)
    };
    match bucket {
        "white" | "ivory" => sat < 0.18 && luma >= 0.76,
        "gray" | "grey" | "silver" | "stone" => sat < 0.20 && (0.22..0.78).contains(&luma),
        "black" | "dark" | "obsidian" => luma < 0.24,
        "brown" | "wood" => sat >= 0.15 && (12.0..=48.0).contains(&h) && luma < 0.68,
        "red" | "crimson" => sat >= 0.22 && (h < 18.0 || h >= 335.0),
        "orange" | "copper" => sat >= 0.24 && (16.0..42.0).contains(&h) && luma >= 0.35,
        "yellow" | "gold" | "brass" => sat >= 0.24 && (40.0..72.0).contains(&h) && luma >= 0.45,
        "green" | "moss" => sat >= 0.18 && (72.0..158.0).contains(&h),
        "cyan" | "teal" | "oxidized" => sat >= 0.16 && (152.0..210.0).contains(&h),
        "blue" => sat >= 0.20 && (205.0..260.0).contains(&h),
        "purple" | "violet" => sat >= 0.18 && (258.0..305.0).contains(&h),
        "pink" | "magenta" => sat >= 0.18 && (302.0..345.0).contains(&h),
        _ => true,
    }
}

/// Infer geometric archetype, bbox, hollow_pct, shape_hint, and `is_non_full_detail` for a vanilla block name.
fn infer_vanilla_geometry(
    name: &str,
    transparent: bool,
    distinct_faces: bool,
) -> (&'static str, &'static str, [f32; 3], u8, bool) {
    if name.ends_with("_stairs") {
        return ("stair_step", "stairs", [1.0, 1.0, 1.0], 25, true);
    }
    if name.ends_with("_slab") {
        return ("half_slab", "slab", [1.0, 0.5, 1.0], 50, true);
    }
    if name.ends_with("_wall") {
        return ("wall_post", "wall", [0.5, 1.0, 0.5], 70, true);
    }
    if name.ends_with("_fence") {
        return ("wall_post", "fence", [0.25, 1.0, 0.25], 84, true);
    }
    if name.ends_with("_fence_gate") {
        return ("thin_panel", "fence_gate", [1.0, 1.0, 0.25], 76, true);
    }
    if name.ends_with("_trapdoor") {
        return ("thin_panel", "trapdoor", [1.0, 0.2, 1.0], 81, true);
    }
    if name.ends_with("_door") {
        return ("thin_panel", "door", [1.0, 1.0, 0.2], 81, true);
    }
    if name.ends_with("_shelf") {
        return ("thin_panel", "shelf", [1.0, 1.0, 0.5], 50, true);
    }
    if name.ends_with("_bars") || name.ends_with("_glass_pane") || name == "glass_pane" {
        return ("grate_pane", "pane", [1.0, 1.0, 0.15], 88, true);
    }
    if name.ends_with("_grate") {
        return ("grate_pane", "grate", [1.0, 1.0, 1.0], 55, true);
    }
    if name.ends_with("_carpet")
        || name.ends_with("_pressure_plate")
        || name == "moss_carpet"
        || name == "pale_moss_carpet"
        || name == "leaf_litter"
        || name == "wildflowers"
        || name == "pink_petals"
    {
        return ("thin_mat", "carpet", [1.0, 0.05, 1.0], 94, true);
    }
    if name.ends_with("_button") {
        return ("thin_mat", "button", [0.4, 0.15, 0.25], 96, true);
    }
    if name.ends_with("chain") || name.ends_with("lightning_rod") || name == "end_rod" {
        return ("thin_rod", "rod", [0.2, 1.0, 0.2], 95, true);
    }
    if name == "lantern"
        || name == "soul_lantern"
        || (name.ends_with("_lantern") && name != "sea_lantern" && name != "jack_o_lantern")
        || name == "conduit"
        || name == "heavy_core"
        || name.ends_with("hanging_sign")
    {
        return ("hanging_body", "lantern", [0.4, 0.55, 0.4], 85, true);
    }
    if name == "grindstone" || name == "bell" {
        return ("wheel_bracket", "decor", [0.75, 0.8, 0.5], 68, true);
    }
    if name.ends_with("anvil")
        || name == "hopper"
        || name == "lectern"
        || name == "enchanting_table"
        || name == "stonecutter"
    {
        return ("waisted_pedestal", "decor", [0.85, 0.85, 0.85], 45, true);
    }
    if name == "cauldron"
        || name == "composter"
        || name == "flower_pot"
        || name == "decorated_pot"
        || name == "campfire"
        || name == "soul_campfire"
    {
        return ("hollow_basin", "decor", [0.85, 0.85, 0.85], 42, true);
    }
    if name == "brewing_stand"
        || name.ends_with("candle")
        || name == "lever"
        || name == "tripwire_hook"
        || name.ends_with("torch")
        || name.ends_with("skull")
        || name.ends_with("_head")
        || name == "sea_pickle"
        || name == "turtle_egg"
        || name.contains("copper_golem_statue")
    {
        return ("stand_cluster", "decor", [0.45, 0.65, 0.45], 88, true);
    }
    if name.ends_with("_rail") || name == "rail" || name == "daylight_detector" {
        return ("thin_mat", "rail", [1.0, 0.15, 1.0], 88, true);
    }
    if name == "amethyst_cluster" || name.ends_with("amethyst_bud") || name == "pointed_dripstone" {
        return ("stand_cluster", "cross_plant", [0.6, 0.8, 0.6], 75, true);
    }
    if name == "scaffolding" {
        return ("grate_pane", "decor", [1.0, 1.0, 1.0], 62, true);
    }
    if name.ends_with("_pillar")
        || name.ends_with("_log")
        || name.ends_with("_stem")
        || name == "basalt"
        || name == "polished_basalt"
        || name == "bone_block"
    {
        return ("pillar_axis", "full_cube", [1.0, 1.0, 1.0], 0, false);
    }
    if name == "loom"
        || name == "blast_furnace"
        || name == "smoker"
        || name == "furnace"
        || name == "observer"
        || name == "dispenser"
        || name == "dropper"
        || name == "crafter"
        || name == "piston"
        || name == "sticky_piston"
        || name == "beehive"
        || name == "bee_nest"
        || name == "barrel"
        || name == "chiseled_bookshelf"
    {
        return (
            "full_cube_directional",
            "full_cube",
            [1.0, 1.0, 1.0],
            0,
            false,
        );
    }
    if transparent
        && (name.contains("leaves")
            || name.contains("vine")
            || name.contains("lichen")
            || name.contains("roots")
            || name.contains("flower")
            || name.contains("fern")
            || name.contains("sapling")
            || name.contains("coral")
            || name.contains("bush")
            || name.contains("tulip")
            || name.contains("poppy")
            || name.contains("dandelion"))
    {
        return ("stand_cluster", "cross_plant", [0.7, 0.8, 0.7], 70, false);
    }
    if distinct_faces {
        ("full_cube_layered", "full_cube", [1.0, 1.0, 1.0], 0, false)
    } else {
        ("full_cube_uniform", "full_cube", [1.0, 1.0, 1.0], 0, false)
    }
}

fn shape_archetype_tree_path(arch: &str) -> &'static str {
    match arch {
        "full_cube_uniform" => "by_shape/full_cube/uniform",
        "full_cube_layered" => "by_shape/full_cube/layered",
        "full_cube_directional" => "by_shape/full_cube/directional",
        "pillar_axis" => "by_shape/full_cube/pillar_axis",
        "half_slab" => "by_shape/partial_solid/half_slab",
        "stair_step" => "by_shape/partial_solid/stair_step",
        "thin_panel" => "by_shape/partial_solid/thin_panel",
        "thin_mat" => "by_shape/partial_solid/thin_mat",
        "wall_post" => "by_shape/slender_linear/wall_post",
        "thin_rod" => "by_shape/slender_linear/thin_rod",
        "grate_pane" => "by_shape/slender_linear/grate_pane",
        "waisted_pedestal" => "by_shape/sculpted_object/waisted_pedestal",
        "wheel_bracket" => "by_shape/sculpted_object/wheel_bracket",
        "hollow_basin" => "by_shape/sculpted_object/hollow_basin",
        "hanging_body" => "by_shape/sculpted_object/hanging_body",
        _ => "by_shape/sculpted_object/stand_cluster",
    }
}

struct HeroSpec {
    id: &'static str,
    name_zh: &'static str,
    // (role_tree_leaf, role, label_zh, label_en, scale, fits_span)
    metaphors: &'static [(
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
    )],
    // (face, state_example, metaphor_zh, metaphor_en, fits_scale, by_face_leaf)
    face_tips: &'static [(
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
    )],
    extra_tags: &'static [&'static str],
}

/// Build (or return cached) unified Level-1 Visual Affordance Index over ALL vanilla + loaded mod blocks.
pub fn get_or_build_index(
    mods: &ModRegistry,
    assets_dir: &Path,
    library_dir: &Path,
) -> AffordanceIndex {
    let stamp = external_patches_stamp(assets_dir, library_dir);
    let cell = CACHED_INDEX.get_or_init(|| RwLock::new(None));
    {
        let g = cell.read();
        if let Some(ref idx) = *g
            && idx.atlas_version == mods.atlas_version
            && idx.custom_stamp == stamp
        {
            return idx.clone();
        }
    }

    let (ext_patches, ext_stamp) = load_external_patches(assets_dir, library_dir);
    let heroes: HashMap<&'static str, HeroSpec> =
        hero_specs().into_iter().map(|h| (h.id, h)).collect();

    let mut entries: Vec<AffordanceEntry> = Vec::with_capacity(1200);
    let mut by_id: HashMap<String, usize> = HashMap::new();

    // 1. All Vanilla Blocks from UNION of `base_meta_json["blocks"]` AND `base_meta_json["valid_blocks"]` (~1,165+ blocks!)
    let mut all_vanilla_names: BTreeSet<String> = BTreeSet::new();
    let blocks_map = mods
        .base_meta_json
        .get("blocks")
        .and_then(|v| v.as_object());
    if let Some(bm) = blocks_map {
        for k in bm.keys() {
            all_vanilla_names.insert(k.clone());
        }
    }
    if let Some(vb) = mods
        .base_meta_json
        .get("valid_blocks")
        .and_then(|v| v.as_array())
    {
        for v in vb {
            if let Some(s) = v.as_str() {
                all_vanilla_names.insert(s.to_string());
            }
        }
    }
    // Also ensure every curated hero block + MC 26.3 native architectural blocks (matching `mc_version.rs`!) are guaranteed present!
    for h in heroes.keys() {
        all_vanilla_names.insert((*h).to_string());
    }
    for mc263 in &[
        "poplar_log",
        "stripped_poplar_log",
        "poplar_planks",
        "poplar_stairs",
        "poplar_slab",
        "poplar_fence",
        "poplar_fence_gate",
        "poplar_trapdoor",
        "poplar_door",
        "poplar_shelf",
        "poplar_hanging_sign",
        "poplar_leaves",
        "red_poplar_leaves",
        "orange_poplar_leaves",
        "yellow_poplar_leaves",
        "cinnabar_block",
        "polished_cinnabar",
        "chiseled_cinnabar",
        "cinnabar_bricks",
        "cinnabar_brick_stairs",
        "cinnabar_brick_slab",
        "cinnabar_brick_wall",
        "sulfur_block",
        "sulfur_crystal",
        "white_wool_stairs",
        "white_wool_slab",
        "red_wool_stairs",
        "red_wool_slab",
        "white_concrete_stairs",
        "white_concrete_slab",
        "gray_concrete_stairs",
        "gray_concrete_slab",
        "black_concrete_stairs",
        "black_concrete_slab",
        "golden_dandelion",
        "straw_bed",
        "cushion",
        "shelf_mushroom",
        "red_shrub",
    ] {
        all_vanilla_names.insert((*mc263).to_string());
    }

    for raw_name in &all_vanilla_names {
        if is_non_buildable_technical_block(raw_name) {
            continue;
        }
        let bval_opt = blocks_map.and_then(|bm| bm.get(raw_name));
        let (top_idx, side_idx, bot_idx, transparent, emissive, rgb, has_tile_meta) =
            if let Some(bval) = bval_opt {
                let ti = bval.get("top").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                let si = bval
                    .get("side")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(ti as u64) as usize;
                let bi = bval
                    .get("bottom")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(ti as u64) as usize;
                let tr = bval
                    .get("transparent")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let em = bval
                    .get("emissive")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let rgb = bval
                    .get("rgb")
                    .and_then(|v| v.as_array())
                    .filter(|a| a.len() >= 3)
                    .map(|a| {
                        [
                            a[0].as_u64().unwrap_or(128) as u8,
                            a[1].as_u64().unwrap_or(128) as u8,
                            a[2].as_u64().unwrap_or(128) as u8,
                        ]
                    })
                    .unwrap_or([128, 128, 128]);
                (ti, si, bi, tr, em, rgb, true)
            } else {
                // Valid MC block whose tile is resolved via palette aliases (e.g. loom, barrel, grindstone, bell, hopper, cauldron, lectern, smoker, crafter!)
                let rgb = if raw_name.contains("bell") || raw_name.contains("gold") {
                    [225, 190, 62]
                } else if raw_name.contains("copper") && raw_name.contains("oxidized") {
                    [82, 162, 132]
                } else if raw_name.contains("copper") {
                    [192, 108, 79]
                } else if raw_name.contains("loom")
                    || raw_name.contains("lectern")
                    || raw_name.contains("bookshelf")
                    || raw_name.contains("beehive")
                    || raw_name.contains("fletching")
                    || raw_name.contains("oak")
                    || raw_name.contains("composter")
                {
                    [158, 122, 78]
                } else if raw_name.contains("barrel")
                    || raw_name.contains("cartography")
                    || raw_name.contains("spruce")
                    || raw_name.contains("dark_oak")
                    || raw_name.contains("jukebox")
                    || raw_name.contains("note_block")
                {
                    [112, 82, 54]
                } else if raw_name.contains("decorated_pot")
                    || raw_name.contains("terracotta")
                    || raw_name.contains("brick")
                {
                    [154, 92, 74]
                } else if raw_name.contains("cauldron")
                    || raw_name.contains("hopper")
                    || raw_name.contains("blast_furnace")
                    || raw_name.contains("smithing")
                    || raw_name.contains("anvil")
                    || raw_name.contains("deepslate")
                    || raw_name.contains("blackstone")
                {
                    [76, 78, 84]
                } else if raw_name.contains("grindstone")
                    || raw_name.contains("smoker")
                    || raw_name.contains("stonecutter")
                    || raw_name.contains("crafter")
                    || raw_name.contains("observer")
                    || raw_name.contains("dispenser")
                    || raw_name.contains("dropper")
                    || raw_name.contains("piston")
                    || raw_name.contains("furnace")
                {
                    [136, 134, 130]
                } else if raw_name.contains("kelp")
                    || raw_name.contains("moss")
                    || raw_name.contains("leaves")
                    || raw_name.contains("azalea")
                {
                    [86, 126, 56]
                } else {
                    [142, 140, 138]
                };
                let em = raw_name.contains("lantern")
                    || raw_name.contains("campfire")
                    || raw_name.contains("torch")
                    || raw_name.contains("glow")
                    || raw_name.contains("candle")
                    || raw_name.contains("beacon");
                let tr = raw_name.contains("glass")
                    || raw_name.contains("bars")
                    || raw_name.contains("grate")
                    || raw_name.contains("leaves")
                    || raw_name.contains("vine")
                    || raw_name.contains("rail");
                (0usize, 0usize, 0usize, tr, em, rgb, false)
            };

        let distinct_faces = if has_tile_meta {
            top_idx != side_idx || top_idx != bot_idx || side_idx != bot_idx
        } else {
            matches!(
                raw_name.as_str(),
                "loom"
                    | "barrel"
                    | "blast_furnace"
                    | "smoker"
                    | "furnace"
                    | "smithing_table"
                    | "cartography_table"
                    | "fletching_table"
                    | "piston"
                    | "sticky_piston"
                    | "observer"
                    | "dispenser"
                    | "dropper"
                    | "crafter"
                    | "beehive"
                    | "bee_nest"
                    | "chiseled_bookshelf"
                    | "jukebox"
                    | "daylight_detector"
                    | "lectern"
            )
        };
        let (top_hex, _, _, top_pat, _) = if has_tile_meta {
            analyze_tile_rgba(mods.tiles.get(top_idx), rgb)
        } else {
            analyze_tile_rgba(None, rgb)
        };
        let (side_hex, side_luma, roughness, side_pat, opaque_frac) = if has_tile_meta {
            analyze_tile_rgba(mods.tiles.get(side_idx), rgb)
        } else {
            analyze_tile_rgba(None, rgb)
        };
        let (bot_hex, _, _, bot_pat, _) = if has_tile_meta {
            analyze_tile_rgba(mods.tiles.get(bot_idx), rgb)
        } else {
            analyze_tile_rgba(None, rgb)
        };

        let (arch, shape_hint, bbox, base_hollow, is_non_full_detail) =
            infer_vanilla_geometry(raw_name, transparent, distinct_faces);
        let eff_hollow = if base_hollow == 0 && opaque_frac < 0.85 {
            ((1.0 - opaque_frac) * 100.0).round().clamp(0.0, 95.0) as u8
        } else {
            base_hollow
        };

        let rf = [
            rgb[0] as f32 / 255.0,
            rgb[1] as f32 / 255.0,
            rgb[2] as f32 / 255.0,
        ];
        let lab = rgb_to_lab(rf);
        let hex = rgb_to_hex(rf);
        let luma = lab[0].round().clamp(0.0, 100.0) as u8;
        let full_id = format!("minecraft:{}", raw_name);

        let mut path_set: BTreeSet<String> = BTreeSet::new();
        path_set.insert(shape_archetype_tree_path(arch).to_string());
        path_set.insert(classify_color_tree_path(rgb, luma.max(side_luma), raw_name));
        if distinct_faces {
            path_set.insert("by_face/distinct_top_bottom".to_string());
        }

        let mut metaphors: Vec<ScaledMetaphor> = Vec::new();
        let mut face_tips: Vec<ExposedFaceTip> = Vec::new();
        let mut tags: Vec<String> = vec![
            raw_name.to_string(),
            shape_hint.to_string(),
            arch.to_string(),
        ];
        let mut name_zh = raw_name.replace('_', " ");

        if let Some(hero) = heroes.get(&raw_name[..]) {
            name_zh = hero.name_zh.to_string();
            for &(tpath, role, lzh, len, sc, span) in hero.metaphors {
                path_set.insert(tpath.to_string());
                metaphors.push(ScaledMetaphor {
                    role: role.to_string(),
                    label_zh: lzh.to_string(),
                    label_en: len.to_string(),
                    scale: sc.to_string(),
                    fits_span: span.to_string(),
                });
            }
            for &(fc, st, mzh, men, fsc, bf_path) in hero.face_tips {
                path_set.insert(bf_path.to_string());
                face_tips.push(ExposedFaceTip {
                    face: fc.to_string(),
                    state: st.to_string(),
                    metaphor_zh: mzh.to_string(),
                    metaphor_en: men.to_string(),
                    fits_scale: fsc.to_string(),
                });
            }
            for &tg in hero.extra_tags {
                tags.push(tg.to_string());
            }
        } else {
            let fam_hit = apply_material_family_fallbacks(
                raw_name,
                &heroes,
                &mut path_set,
                &mut metaphors,
                &mut face_tips,
                &mut tags,
                &mut name_zh,
            );
            if !fam_hit {
                let generic_roles = infer_generic_roles(raw_name, arch, emissive);
                for m in generic_roles {
                    path_set.insert(role_to_tree_path(&m.role).to_string());
                    metaphors.push(m);
                }
            }
        }

        // Unconditionally add architectural envelope roles (`wall_cladding`, `roof_tile`, `floor_paving`, `window_glazing`) + 1.21.11 shelves/statues
        apply_envelope_roles(raw_name, arch, &mut path_set, &mut metaphors);

        // Apply optional external VLM/curated patch (deduplicating tips & metaphors + syncing shape_archetype!)
        let mut final_arch = arch.to_string();
        let mut final_non_full = is_non_full_detail;
        if let Some(patch) = ext_patches.get(&full_id) {
            if let Some(ref nz) = patch.name_zh
                && !nz.trim().is_empty()
            {
                name_zh = nz.clone();
            }
            if let Some(ref sa) = patch.shape_archetype {
                let sa_trim = sa.trim();
                if !sa_trim.is_empty() && sa_trim != final_arch {
                    path_set.retain(|p| !p.starts_with("by_shape/"));
                    final_arch = sa_trim.to_string();
                    path_set.insert(shape_archetype_tree_path(&final_arch).to_string());
                    final_non_full = !matches!(
                        final_arch.as_str(),
                        "full_cube_uniform"
                            | "full_cube_layered"
                            | "full_cube_directional"
                            | "pillar_axis"
                    );
                }
            }
            for tip in &patch.exposed_face_tips {
                if let Some(existing) = face_tips.iter_mut().find(|t| t.face == tip.face) {
                    *existing = tip.clone();
                } else {
                    face_tips.push(tip.clone());
                }
            }
            for m in &patch.metaphors {
                path_set.insert(role_to_tree_path(&m.role).to_string());
                if let Some(existing) = metaphors
                    .iter_mut()
                    .find(|em| em.role == m.role && em.label_en == m.label_en)
                {
                    *existing = m.clone();
                } else if !metaphors
                    .iter()
                    .any(|em| em.role == m.role && em.label_zh == m.label_zh)
                {
                    metaphors.push(m.clone());
                }
            }
            for tp in &patch.tree_paths {
                path_set.insert(tp.trim_matches('/').to_string());
            }
            for tg in &patch.tags {
                if !tags.iter().any(|t| t == tg) {
                    tags.push(tg.clone());
                }
            }
        }
        let is_non_full_detail = final_non_full;

        // Populate `by_scale/` from metaphors + geometry
        let mut has_scale = false;
        for m in &metaphors {
            for sc in m.scale.split('|') {
                let s = sc.trim();
                if matches!(s, "micro" | "standard" | "grand") {
                    path_set.insert(format!("by_scale/{}", s));
                    has_scale = true;
                } else if s == "all" {
                    path_set.insert("by_scale/micro".to_string());
                    path_set.insert("by_scale/standard".to_string());
                    path_set.insert("by_scale/grand".to_string());
                    has_scale = true;
                }
            }
        }
        if !has_scale {
            if is_non_full_detail {
                path_set.insert("by_scale/micro".to_string());
                path_set.insert("by_scale/standard".to_string());
            } else {
                path_set.insert("by_scale/standard".to_string());
                path_set.insert("by_scale/grand".to_string());
            }
        }

        let has_gravity = block_has_gravity(raw_name);
        if has_gravity {
            tags.push("gravity".to_string());
        }

        // Morphogen L0 MorphFamily + L0.5 Terrain Affinity + §7.4 Cultural Signifiers
        let morph_family = classify_morph_family(raw_name, &final_arch);
        let (t_paths, terrain_tags) =
            classify_terrain_paths(raw_name, &final_arch, transparent, has_gravity);
        for tp in t_paths {
            path_set.insert(tp.to_string());
        }
        let (c_paths, cultural_signifiers) =
            classify_culture_paths(raw_name, rgb, luma.max(side_luma));
        for cp in c_paths {
            path_set.insert(cp.to_string());
        }
        tags.push(morph_family.clone());
        for tt in &terrain_tags {
            tags.push(tt.clone());
        }

        let mut uniq_tags: BTreeSet<String> = BTreeSet::new();
        for t in tags {
            uniq_tags.insert(t.to_lowercase());
        }

        let idx = entries.len();
        by_id.insert(full_id.clone(), idx);
        by_id.insert(raw_name.to_string(), idx);
        entries.push(AffordanceEntry {
            id: full_id,
            namespace: "minecraft".to_string(),
            name_en: raw_name.replace('_', " "),
            name_zh,
            is_vanilla: true,
            shape_archetype: final_arch,
            shape_hint: shape_hint.to_string(),
            bbox,
            hollow_pct: eff_hollow,
            rgb,
            hex,
            luma,
            lab,
            roughness,
            emissive,
            transparent,
            is_non_full_detail,
            has_gravity,
            faces: FaceProfile {
                distinct_faces,
                top_hex,
                side_hex,
                bottom_hex: bot_hex,
                top_pattern: top_pat,
                side_pattern: side_pat,
                bottom_pattern: bot_pat,
            },
            exposed_face_tips: face_tips,
            metaphors,
            tree_paths: path_set.into_iter().collect(),
            tags: uniq_tags.into_iter().collect(),
            morph_family,
            terrain_tags,
            cultural_signifiers,
        });
    }

    // 2. All Loaded Mod Blocks (auto-mounted into the SAME multi-dimensional taxonomy tree!)
    for mb in mods.blocks.values() {
        let distinct_faces = mb.top_tile != mb.side_tile
            || mb.top_tile != mb.bottom_tile
            || mb.side_tile != mb.bottom_tile;
        let (top_hex, _, _, top_pat, _) =
            analyze_tile_rgba(mods.tiles.get(mb.top_tile as usize), mb.rgb);
        let (side_hex, _, roughness, side_pat, opaque_frac) =
            analyze_tile_rgba(mods.tiles.get(mb.side_tile as usize), mb.rgb);
        let (bot_hex, _, _, bot_pat, _) =
            analyze_tile_rgba(mods.tiles.get(mb.bottom_tile as usize), mb.rgb);

        let (raw_bbox, geom_fill) = if let Some(ref mdef) = mb.model_def {
            if let Some(cm) = mdef.models.iter().find(|m| !m.elements.is_empty()) {
                let mut bmin = [f32::INFINITY; 3];
                let mut bmax = [f32::NEG_INFINITY; 3];
                let mut vol = 0.0f32;
                for el in &cm.elements {
                    for a in 0..3 {
                        bmin[a] = bmin[a].min(el.from[a].min(el.to[a]));
                        bmax[a] = bmax[a].max(el.from[a].max(el.to[a]));
                    }
                    vol += (el.to[0].clamp(0.0, 1.0) - el.from[0].clamp(0.0, 1.0)).abs()
                        * (el.to[1].clamp(0.0, 1.0) - el.from[1].clamp(0.0, 1.0)).abs()
                        * (el.to[2].clamp(0.0, 1.0) - el.from[2].clamp(0.0, 1.0)).abs();
                }
                (
                    [
                        (bmax[0] - bmin[0]).clamp(0.05, 4.0),
                        (bmax[1] - bmin[1]).clamp(0.05, 4.0),
                        (bmax[2] - bmin[2]).clamp(0.05, 4.0),
                    ],
                    vol.clamp(0.02, 1.0),
                )
            } else {
                ([1.0, 1.0, 1.0], 1.0)
            }
        } else {
            match mb.shape_hint.as_str() {
                "slab" => ([1.0, 0.5, 1.0], 0.5),
                "stairs" => ([1.0, 1.0, 1.0], 0.75),
                "wall" => ([0.5, 1.0, 0.5], 0.3),
                "fence" | "fence_gate" => ([0.25, 1.0, 0.25], 0.16),
                "pane" | "bars" => ([1.0, 1.0, 0.15], 0.12),
                "trapdoor" | "door" => ([1.0, 0.2, 1.0], 0.19),
                "lantern" => ([0.4, 0.55, 0.4], 0.15),
                "carpet" | "pressure_plate" => ([1.0, 0.05, 1.0], 0.06),
                "cross_plant" | "torch" | "chain" | "rod" => ([0.4, 0.8, 0.4], 0.08),
                _ => ([1.0, 1.0, 1.0], 0.9),
            }
        };
        let round05 = |v: f32| ((v * 20.0).round() / 20.0).max(0.05);
        let bbox = [
            round05(raw_bbox[0]),
            round05(raw_bbox[1]),
            round05(raw_bbox[2]),
        ];
        let hollow_pct = ((1.0 - (geom_fill * opaque_frac).clamp(0.0, 1.0)) * 100.0).round() as u8;

        let arch = match mb.shape_hint.as_str() {
            "stairs" => "stair_step",
            "slab" => "half_slab",
            "wall" | "fence" => "wall_post",
            "trapdoor" | "door" | "fence_gate" => "thin_panel",
            "pane" | "bars" => "grate_pane",
            "lantern" => "hanging_body",
            "carpet" | "pressure_plate" => "thin_mat",
            "chain" | "rod" => "thin_rod",
            "full_cube" if distinct_faces => "full_cube_layered",
            "full_cube" => "full_cube_uniform",
            _ => "stand_cluster",
        };
        let is_non_full_detail = arch != "full_cube_uniform" && arch != "full_cube_layered";

        let rf = [
            mb.rgb[0] as f32 / 255.0,
            mb.rgb[1] as f32 / 255.0,
            mb.rgb[2] as f32 / 255.0,
        ];
        let lab = rgb_to_lab(rf);
        let hex = rgb_to_hex(rf);
        let luma = lab[0].round().clamp(0.0, 100.0) as u8;

        let mut path_set: BTreeSet<String> = BTreeSet::new();
        path_set.insert(shape_archetype_tree_path(arch).to_string());
        path_set.insert(classify_color_tree_path(mb.rgb, luma, &mb.id));
        if distinct_faces {
            path_set.insert("by_face/distinct_top_bottom".to_string());
        }
        let mut metaphors = infer_generic_roles(&mb.id, arch, mb.emissive);
        for m in &metaphors {
            path_set.insert(role_to_tree_path(&m.role).to_string());
        }
        // Map mod categories & bilingual EN/ZH names into rich `by_role/` subtrees!
        let id_low = mb.id.to_lowercase();
        let mod_hay = format!(
            "{} {} {}",
            id_low,
            mb.display_name_en.to_lowercase(),
            mb.display_name_zh.to_lowercase()
        );
        if mod_hay.contains("chair")
            || mod_hay.contains("sofa")
            || mod_hay.contains("bench")
            || mod_hay.contains("stool")
            || mod_hay.contains("seat")
            || mod_hay.contains("椅")
            || mod_hay.contains("凳")
            || mod_hay.contains("沙发")
        {
            path_set.insert("by_role/furniture_prop/seat_surface".to_string());
        }
        if mod_hay.contains("table")
            || mod_hay.contains("desk")
            || mod_hay.contains("counter")
            || mod_hay.contains("桌")
            || mod_hay.contains("吧台")
            || mod_hay.contains("台面")
        {
            path_set.insert("by_role/furniture_prop/table_top".to_string());
        }
        if mod_hay.contains("lamp")
            || mod_hay.contains("lantern")
            || mod_hay.contains("chandelier")
            || mod_hay.contains("sconce")
            || mod_hay.contains("candle")
            || mod_hay.contains("hearth")
            || mod_hay.contains("brazier")
            || mod_hay.contains("灯")
            || mod_hay.contains("烛")
            || mod_hay.contains("火盆")
            || mb.emissive
        {
            if mod_hay.contains("hearth")
                || mod_hay.contains("brazier")
                || mod_hay.contains("fire")
                || mod_hay.contains("stove")
                || mod_hay.contains("火盆")
                || mod_hay.contains("炉")
            {
                path_set.insert("by_role/lighting_heat/hearth_glow".to_string());
            } else if mod_hay.contains("floor")
                || mod_hay.contains("post")
                || mod_hay.contains("street")
                || mod_hay.contains("standing")
                || mod_hay.contains("candle")
                || mod_hay.contains("台灯")
                || mod_hay.contains("路灯")
                || mod_hay.contains("石灯")
            {
                path_set.insert("by_role/lighting_heat/standing_lamp".to_string());
            } else {
                path_set.insert("by_role/lighting_heat/hanging_lamp".to_string());
            }
        }
        if mod_hay.contains("crate")
            || mod_hay.contains("barrel")
            || mod_hay.contains("chest")
            || mod_hay.contains("pot")
            || mod_hay.contains("tub")
            || mod_hay.contains("sink")
            || mod_hay.contains("basin")
            || mod_hay.contains("桶")
            || mod_hay.contains("箱")
            || mod_hay.contains("盆")
            || mod_hay.contains("罐")
        {
            path_set.insert("by_role/furniture_prop/container_basin".to_string());
        }
        if mod_hay.contains("lectern")
            || mod_hay.contains("altar")
            || mod_hay.contains("easel")
            || mod_hay.contains("讲台")
            || mod_hay.contains("祭坛")
            || mod_hay.contains("书案")
        {
            path_set.insert("by_role/furniture_prop/reading_desk".to_string());
        }
        if mod_hay.contains("chimney") || mod_hay.contains("flue") || mod_hay.contains("烟囱") {
            path_set.insert("by_role/structural/chimney_cap".to_string());
        }
        if mod_hay.contains("finial")
            || mod_hay.contains("spire")
            || mod_hay.contains("weathervane")
            || mod_hay.contains("宝顶")
            || mod_hay.contains("塔尖")
            || mod_hay.contains("脊兽")
        {
            path_set.insert("by_role/structural/roof_finial".to_string());
        }
        if mod_hay.contains("floor")
            || mod_hay.contains("paving")
            || mod_hay.contains("rug")
            || mod_hay.contains("carpet")
            || mod_hay.contains("tatami")
            || mod_hay.contains("地板")
            || mod_hay.contains("地毯")
            || mod_hay.contains("榻榻米")
            || mod_hay.contains("铺装")
        {
            path_set.insert("by_role/floor_paving".to_string());
        }
        if mod_hay.contains("gear")
            || mod_hay.contains("cog")
            || mod_hay.contains("wheel")
            || mod_hay.contains("pulley")
            || mod_hay.contains("齿")
            || mod_hay.contains("轮")
        {
            path_set.insert("by_role/mechanical_industrial/wheel_pulley".to_string());
        }
        if mod_hay.contains("pipe")
            || mod_hay.contains("rod")
            || mod_hay.contains("chain")
            || mod_hay.contains("cable")
            || mod_hay.contains("管")
            || mod_hay.contains("链")
        {
            path_set.insert("by_role/mechanical_industrial/pipe_rod".to_string());
        }
        if mod_hay.contains("valve")
            || mod_hay.contains("lever")
            || mod_hay.contains("switch")
            || mod_hay.contains("redstone")
            || mod_hay.contains("阀")
            || mod_hay.contains("开关")
        {
            path_set.insert("by_role/mechanical_industrial/valve_switch".to_string());
        }
        if mod_hay.contains("shelf")
            || mod_hay.contains("cabinet")
            || mod_hay.contains("book")
            || mod_hay.contains("书架")
            || mod_hay.contains("柜")
        {
            path_set.insert("by_role/surface_face/empty_shelf".to_string());
        }
        if mod_hay.contains("window")
            || mod_hay.contains("shutter")
            || mod_hay.contains("pane")
            || mod_hay.contains("glass")
            || mod_hay.contains("glazed")
            || mod_hay.contains("窗")
            || mod_hay.contains("百叶")
            || mod_hay.contains("玻璃")
        {
            path_set.insert("by_role/window_glazing".to_string());
            path_set.insert("by_role/structural/railing_grille".to_string());
        }
        if mod_hay.contains("door")
            || mod_hay.contains("gate")
            || mod_hay.contains("arch")
            || mod_hay.contains("门")
            || mod_hay.contains("拱")
        {
            path_set.insert("by_role/structural/arch_trim".to_string());
        }
        if mod_hay.contains("roof")
            || mod_hay.contains("shingle")
            || mod_hay.contains("tile")
            || mod_hay.contains("eave")
            || mod_hay.contains("ridge")
            || mod_hay.contains("瓦")
            || mod_hay.contains("屋顶")
            || mod_hay.contains("檐")
            || mod_hay.contains("脊")
        {
            path_set.insert("by_role/roof_tile".to_string());
        }
        if mod_hay.contains("pillar")
            || mod_hay.contains("column")
            || mod_hay.contains("post")
            || mod_hay.contains("baluster")
            || mod_hay.contains("柱")
            || mod_hay.contains("栏")
        {
            path_set.insert("by_role/structural/column_shaft".to_string());
        }
        if mod_hay.contains("dougong")
            || mod_hay.contains("bracket")
            || mod_hay.contains("corbel")
            || mod_hay.contains("斗拱")
            || mod_hay.contains("牛腿")
            || mod_hay.contains("雀替")
            || mod_hay.contains("托架")
        {
            path_set.insert("by_role/structural/corbel_bracket".to_string());
        }
        if mod_hay.contains("plaque")
            || mod_hay.contains("statue")
            || mod_hay.contains("carved")
            || mod_hay.contains("relief")
            || mod_hay.contains("frieze")
            || mod_hay.contains("牌匾")
            || mod_hay.contains("雕")
            || mod_hay.contains("浮雕")
            || mod_hay.contains("纹")
        {
            path_set.insert("by_role/surface_face/carved_relief".to_string());
        }
        if mod_hay.contains("plant")
            || mod_hay.contains("flower")
            || mod_hay.contains("pot")
            || mod_hay.contains("bonsai")
            || mod_hay.contains("vine")
            || mod_hay.contains("moss")
            || mod_hay.contains("花")
            || mod_hay.contains("盆")
            || mod_hay.contains("竹")
            || mod_hay.contains("苔")
        {
            path_set.insert("by_role/nature_organic/foliage_moss".to_string());
        }
        if !is_non_full_detail
            && (mod_hay.contains("wall")
                || mod_hay.contains("brick")
                || mod_hay.contains("stone")
                || mod_hay.contains("planks")
                || mod_hay.contains("plaster")
                || mod_hay.contains("砖")
                || mod_hay.contains("石")
                || mod_hay.contains("墙")
                || mod_hay.contains("木板"))
        {
            path_set.insert("by_role/wall_cladding".to_string());
            path_set.insert("by_role/floor_paving".to_string());
        }
        if is_non_full_detail {
            path_set.insert("by_scale/micro".to_string());
            path_set.insert("by_scale/standard".to_string());
        } else {
            path_set.insert("by_scale/standard".to_string());
            path_set.insert("by_scale/grand".to_string());
        }

        let mut face_tips = Vec::new();
        let mut tags: BTreeSet<String> = mb.categories.iter().map(|s| s.to_lowercase()).collect();
        tags.insert(mb.namespace.to_lowercase());
        tags.insert(mb.shape_hint.to_lowercase());
        let mut name_zh = mb.display_name_zh.clone();
        if let Some(patch) = ext_patches.get(&id_low) {
            if let Some(ref nz) = patch.name_zh {
                name_zh = nz.clone();
            }
            for tip in &patch.exposed_face_tips {
                face_tips.push(tip.clone());
            }
            for m in &patch.metaphors {
                path_set.insert(role_to_tree_path(&m.role).to_string());
                metaphors.push(m.clone());
            }
            for tp in &patch.tree_paths {
                path_set.insert(tp.trim_matches('/').to_string());
            }
            for tg in &patch.tags {
                tags.insert(tg.to_lowercase());
            }
        }

        let mod_gravity = block_has_gravity(&mb.id);
        let morph_family = classify_morph_family(&mb.id, arch);
        let (t_paths, terrain_tags) =
            classify_terrain_paths(&mb.id, arch, mb.transparent, mod_gravity);
        for tp in t_paths {
            path_set.insert(tp.to_string());
        }
        let (c_paths, cultural_signifiers) = classify_culture_paths(&mb.id, mb.rgb, luma);
        for cp in c_paths {
            path_set.insert(cp.to_string());
        }
        tags.insert(morph_family.clone());

        let idx = entries.len();
        by_id.insert(mb.id.clone(), idx);
        entries.push(AffordanceEntry {
            id: mb.id.clone(),
            namespace: mb.namespace.clone(),
            name_en: mb.display_name_en.clone(),
            name_zh,
            is_vanilla: false,
            shape_archetype: arch.to_string(),
            shape_hint: mb.shape_hint.clone(),
            bbox,
            hollow_pct,
            rgb: mb.rgb,
            hex,
            luma,
            lab,
            roughness,
            emissive: mb.emissive,
            transparent: mb.transparent,
            is_non_full_detail,
            has_gravity: mod_gravity,
            faces: FaceProfile {
                distinct_faces,
                top_hex,
                side_hex,
                bottom_hex: bot_hex,
                top_pattern: top_pat,
                side_pattern: side_pat,
                bottom_pattern: bot_pat,
            },
            exposed_face_tips: face_tips,
            metaphors,
            tree_paths: path_set.into_iter().collect(),
            tags: tags.into_iter().collect(),
            morph_family,
            terrain_tags,
            cultural_signifiers,
        });
    }

    // Build prefix tree index (every ancestor prefix maps to deduplicated entry indices!)
    let mut tree_sets: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
    for (idx, e) in entries.iter().enumerate() {
        for tp in &e.tree_paths {
            let parts: Vec<&str> = tp.split('/').filter(|s| !s.is_empty()).collect();
            let mut cur = String::new();
            for p in parts {
                if !cur.is_empty() {
                    cur.push('/');
                }
                cur.push_str(p);
                tree_sets.entry(cur.clone()).or_default().insert(idx);
            }
        }
    }
    let tree_index: BTreeMap<String, Vec<usize>> = tree_sets
        .into_iter()
        .map(|(k, s)| (k, s.into_iter().collect()))
        .collect();

    let built = AffordanceIndex {
        entries,
        by_id,
        tree_index,
        atlas_version: mods.atlas_version,
        custom_stamp: ext_stamp,
    };
    *cell.write() = Some(built.clone());
    built
}

/// Compact Levenshtein edit distance (character-based, handles typos cleanly).
pub(crate) fn levenshtein_dist(a: &str, b: &str) -> usize {
    let av: Vec<char> = a.chars().collect();
    let bv: Vec<char> = b.chars().collect();
    if av.is_empty() {
        return bv.len();
    }
    if bv.is_empty() {
        return av.len();
    }
    let mut prev: Vec<usize> = (0..=bv.len()).collect();
    let mut curr = vec![0usize; bv.len() + 1];
    for (i, &ca) in av.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in bv.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[bv.len()]
}

/// Fuzzy-snap an abbreviated, shorthand, or misspelled `tree_path` to the closest valid node
/// in `idx.tree_index`. Returns `(resolved_path, was_corrected)`.
pub fn resolve_tree_path(idx: &AffordanceIndex, raw: &str) -> (String, bool) {
    let norm = raw.trim().trim_matches('/').to_lowercase();
    if norm.is_empty() || idx.tree_index.contains_key(&norm) {
        return (norm, false);
    }

    let raw_tail = norm.rsplit('/').next().unwrap_or(&norm);
    let mut best_key: Option<String> = None;
    let mut best_score: i32 = i32::MAX;

    for key in idx.tree_index.keys() {
        let k_tail = key.rsplit('/').next().unwrap_or(key);
        // Priority 1: Exact tail-segment match (e.g. "corbel_bracket" -> "by_role/structural/corbel_bracket")
        if k_tail == norm || k_tail == raw_tail {
            let bonus = if key.contains(&norm) { 0 } else { 1 };
            let sc = bonus * 10 + (key.len() as i32) / 20;
            if sc < best_score {
                best_score = sc;
                best_key = Some(key.clone());
            }
            continue;
        }
        // Priority 2: Substring/suffix overlap on full key or tail
        if key.ends_with(&norm) || k_tail.contains(raw_tail) || raw_tail.contains(k_tail) {
            let diff = (k_tail.chars().count() as i32 - raw_tail.chars().count() as i32).abs();
            let sc = 100 + diff;
            if sc < best_score {
                best_score = sc;
                best_key = Some(key.clone());
            }
            continue;
        }
        // Priority 3: Levenshtein edit distance on tail segment or full key
        let d_tail = levenshtein_dist(raw_tail, k_tail);
        let d_full = levenshtein_dist(&norm, key);
        let max_tail_len = raw_tail.chars().count().max(k_tail.chars().count()).max(1);
        let max_full_len = norm.chars().count().max(key.chars().count()).max(1);
        if d_tail <= (max_tail_len / 2).max(2) {
            let sc = 200 + (d_tail as i32) * 10 + (d_full as i32).min(40);
            if sc < best_score {
                best_score = sc;
                best_key = Some(key.clone());
            }
        } else if d_full <= (max_full_len / 3).max(3) {
            let sc = 400 + (d_full as i32) * 10;
            if sc < best_score {
                best_score = sc;
                best_key = Some(key.clone());
            }
        }
    }

    match best_key {
        Some(k) => (k, true),
        None => (norm, false),
    }
}

/// Built-in lightweight ZH ↔ EN Architectural Synonym Bridge (Item 2).
const ARCH_SYNONYM_GROUPS: &[&[&str]] = &[
    &[
        "牛腿",
        "托架",
        "斗拱",
        "悬臂",
        "斜撑",
        "corbel",
        "bracket",
        "console",
        "cantilever",
        "dougong",
        "strut",
    ],
    &[
        "护栏",
        "栏杆",
        "格栅",
        "窗格",
        "栅栏",
        "铁艺",
        "矮墙",
        "railing",
        "baluster",
        "balustrade",
        "grille",
        "bars",
        "fence",
        "grate",
        "parapet",
    ],
    &[
        "水龙头",
        "阀门",
        "拉闸",
        "开关",
        "龙头",
        "旋钮",
        "faucet",
        "tap",
        "valve",
        "spigot",
        "lever",
        "switch",
        "handle",
    ],
    &[
        "百叶",
        "百叶窗",
        "窗扇",
        "窗棂",
        "窗框",
        "障子",
        "shutter",
        "louver",
        "mullion",
        "lattice",
        "trellis",
        "trapdoor",
        "shoji",
    ],
    &[
        "柱础",
        "底座",
        "基座",
        "柱头",
        "柱身",
        "立柱",
        "罗马柱",
        "pedestal",
        "plinth",
        "column_base",
        "column",
        "pillar",
        "capital",
        "shaft",
    ],
    &[
        "书架",
        "空书架",
        "书柜",
        "壁龛",
        "收纳格",
        "bookshelf",
        "empty_shelf",
        "shelf",
        "cabinet",
        "loom",
        "library",
    ],
    &[
        "吊灯",
        "路灯",
        "街灯",
        "壁灯",
        "灯笼",
        "灯罩",
        "台灯",
        "lamp",
        "lantern",
        "chandelier",
        "sconce",
        "streetlamp",
        "pendant",
        "light",
        "globe",
    ],
    &[
        "烟囱",
        "壁炉",
        "炉灶",
        "火盆",
        "排烟",
        "chimney",
        "fireplace",
        "hearth",
        "stove",
        "brazier",
        "flue",
        "campfire",
    ],
    &[
        "车轮",
        "滑轮",
        "齿轮",
        "绞盘",
        "手推车",
        "wheel",
        "pulley",
        "gear",
        "cog",
        "winch",
        "cart",
        "grindstone",
    ],
    &[
        "护墙板",
        "木饰板",
        "木板",
        "柜门",
        "护墙",
        "wainscot",
        "wood_panel",
        "panel",
        "barrel",
        "plank",
    ],
    &[
        "拼花",
        "地砖",
        "花砖",
        "釉面砖",
        "镶边",
        "parquet",
        "tile",
        "glazed",
        "mosaic",
        "framed",
    ],
    &[
        "榻榻米",
        "草席",
        "藤编",
        "茅草",
        "绳捆",
        "tatami",
        "woven",
        "rattan",
        "thatch",
        "straw",
        "bamboo",
        "kelp",
    ],
    &[
        "浮雕",
        "雕花",
        "回纹",
        "腰线",
        "拱心石",
        "雕纹",
        "relief",
        "carved",
        "chiseled",
        "frieze",
        "keystone",
        "medallion",
    ],
    &[
        "塔尖",
        "宝顶",
        "尖顶",
        "脊饰",
        "避雷针",
        "塔刹",
        "finial",
        "spire",
        "lightning_rod",
        "tip",
        "orb",
    ],
    &[
        "铁板",
        "铆钉",
        "通风口",
        "配电箱",
        "仪表盘",
        "metal_plate",
        "rivet",
        "vent",
        "breaker",
        "console",
        "gauge",
        "blast_furnace",
    ],
    &[
        "花盆",
        "水池",
        "洗手台",
        "盆槽",
        "陶罐",
        "花瓶",
        "planter",
        "pot",
        "basin",
        "sink",
        "cauldron",
        "urn",
        "vase",
        "composter",
    ],
    &[
        "管道",
        "铜管",
        "铁链",
        "拉索",
        "天线",
        "排水管",
        "pipe",
        "chain",
        "rod",
        "cable",
        "antenna",
        "downspout",
    ],
    &[
        "椅子", "座椅", "沙发", "长椅", "桌子", "书桌", "吧台", "chair", "seat", "sofa", "bench",
        "table", "desk", "counter",
    ],
    &[
        "彩玻",
        "彩绘玻璃",
        "花窗",
        "玫瑰窗",
        "尖拱窗",
        "玻璃",
        "采光",
        "stained_glass",
        "glass",
        "window",
        "window_glazing",
        "lancet",
        "rose",
    ],
    &[
        "招牌",
        "指示牌",
        "牌匾",
        "挂牌",
        "暖帘",
        "hanging_sign",
        "sign",
        "shop",
        "plaque",
        "noren",
    ],
    &[
        "墙面",
        "外墙",
        "砌筑",
        "墙体主材",
        "wall_cladding",
        "cladding",
        "masonry",
        "brick",
        "plaster",
    ],
    &[
        "屋顶",
        "屋面",
        "瓦材",
        "瓦片",
        "琉璃瓦",
        "roof_tile",
        "roof",
        "shingle",
        "tile",
        "eave",
    ],
    &[
        "地面",
        "地板",
        "铺装",
        "广场砖",
        "floor_paving",
        "floor",
        "paving",
        "decking",
        "planks",
    ],
    &[
        "牌坊",
        "鸟居",
        "影壁",
        "照壁",
        "石狮",
        "垂花门",
        "paifang",
        "torii",
        "screen_wall",
        "guardian_lion",
        "festoon_gate",
    ],
    &[
        "马车",
        "货车",
        "汽车",
        "列车",
        "火车",
        "帆船",
        "划艇",
        "飞艇",
        "穿梭机",
        "载具",
        "carriage",
        "wagon",
        "car",
        "truck",
        "train",
        "locomotive",
        "ship",
        "boat",
        "airship",
        "shuttle",
        "vehicle",
    ],
    &[
        "红绿灯",
        "公交站",
        "电话亭",
        "消防栓",
        "空调",
        "太阳能",
        "冷却塔",
        "扶梯",
        "traffic_light",
        "bus_stop",
        "phone_booth",
        "hydrant",
        "hvac",
        "solar",
        "cooling_tower",
        "escalator",
    ],
    &[
        "赛博",
        "全息",
        "霓虹",
        "服务器",
        "反应堆",
        "气闸",
        "机械臂",
        "cyberpunk",
        "hologram",
        "neon",
        "server",
        "reactor",
        "airlock",
        "mech_arm",
        "scifi",
    ],
    &[
        "风车",
        "水车",
        "磨坊",
        "蜂场",
        "酒窖",
        "谷仓",
        "马厩",
        "攻城",
        "windmill",
        "waterwheel",
        "mill",
        "apiary",
        "winery",
        "barn",
        "stable",
        "trebuchet",
        "ballista",
    ],
    &[
        "假山",
        "枯山水",
        "瀑布",
        "喷泉",
        "吊桥",
        "踏步石",
        "挡土墙",
        "rockery",
        "karesansui",
        "waterfall",
        "fountain",
        "suspension_bridge",
        "stepping_stone",
        "retaining_wall",
    ],
    &[
        "祭坛",
        "王座",
        "钟楼",
        "法阵",
        "占星",
        "水晶",
        "altar",
        "throne",
        "belfry",
        "bell_tower",
        "rune_circle",
        "orrery",
        "crystal",
    ],
    &[
        "老虎窗",
        "脊兽",
        "悬鱼",
        "飞檐",
        "翘角",
        "dormer",
        "ridge_beast",
        "gable_pendant",
        "flying_eave",
    ],
];

pub(crate) fn expand_token_synonyms(tok: &str) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    let is_ascii = tok.is_ascii();
    if is_ascii
        && (tok.len() <= 2
            || matches!(
                tok,
                "the" | "and" | "for" | "with" | "from" | "into" | "onto" | "this" | "that" | "not"
            ))
    {
        return out;
    }
    let tok_stem = if is_ascii && tok.len() >= 4 && tok.ends_with('s') && !tok.ends_with("ss") {
        &tok[..tok.len() - 1]
    } else {
        tok
    };
    for group in ARCH_SYNONYM_GROUPS {
        let hit = group.iter().any(|&w| {
            if w == tok || w == tok_stem {
                return true;
            }
            if is_ascii {
                let w_stem =
                    if w.is_ascii() && w.len() >= 4 && w.ends_with('s') && !w.ends_with("ss") {
                        &w[..w.len() - 1]
                    } else {
                        w
                    };
                if w_stem == tok_stem {
                    return true;
                }
                tok.len() >= 5
                    && w.is_ascii()
                    && (w.contains(tok) || (w.len() >= 5 && tok.contains(w)))
            } else {
                tok.chars().count() >= 2 && (w.contains(tok) || tok.contains(w))
            }
        });
        if hit {
            for &w in *group {
                if !out.contains(&w) {
                    out.push(w);
                }
            }
        }
    }
    out
}

fn build_entry_haystack(e: &AffordanceEntry) -> String {
    let mut hay = format!(
        "{} {} {} {} {}",
        e.id.to_lowercase(),
        e.name_en.to_lowercase(),
        e.name_zh.to_lowercase(),
        e.shape_archetype,
        e.tags.join(" ")
    );
    for m in &e.metaphors {
        hay.push(' ');
        hay.push_str(&m.role.to_lowercase());
        hay.push(' ');
        hay.push_str(&m.label_zh.to_lowercase());
        hay.push(' ');
        hay.push_str(&m.label_en.to_lowercase());
    }
    for t in &e.exposed_face_tips {
        hay.push(' ');
        hay.push_str(&t.metaphor_zh.to_lowercase());
        hay.push(' ');
        hay.push_str(&t.metaphor_en.to_lowercase());
    }
    for tp in &e.tree_paths {
        hay.push(' ');
        hay.push_str(tp);
    }
    hay
}

/// Count how many query tokens match `hay` directly OR via the ZH↔EN architectural synonym bridge.
pub(crate) fn count_query_token_hits(hay: &str, q_tokens: &[String]) -> (usize, usize) {
    let mut matched_tokens = 0usize;
    let mut direct_hits = 0usize;
    for tok in q_tokens {
        if hay.contains(tok.as_str()) {
            matched_tokens += 1;
            direct_hits += 1;
        } else {
            let syns = expand_token_synonyms(tok);
            if syns.iter().any(|&s| hay.contains(s)) {
                matched_tokens += 1;
            }
        }
    }
    (matched_tokens, direct_hits)
}

fn entry_matches_non_query_filters(e: &AffordanceEntry, q: &AffordanceQuery) -> bool {
    match q.scope.as_str() {
        "vanilla" => {
            if !e.is_vanilla {
                return false;
            }
        }
        "mod" if e.is_vanilla => {
            return false;
        }
        _ => {}
    }
    if let Some(ref ns) = q.namespace {
        let nsl = ns.trim().to_lowercase();
        if !nsl.is_empty() && nsl != "all" && e.namespace != nsl {
            return false;
        }
    }
    if q.non_full_only && !e.is_non_full_detail {
        return false;
    }
    if q.exclude_gravity && e.has_gravity {
        return false;
    }
    if q.emissive_only && !e.emissive {
        return false;
    }
    if q.transparent_only && !e.transparent {
        return false;
    }
    if let Some(ref sh) = q.shape {
        let s = sh.trim().to_lowercase();
        if !s.is_empty() {
            let ok = match s.as_str() {
                "emissive" | "light" => e.emissive,
                "transparent" | "glass" => e.transparent,
                "decor" | "prop" => e.is_non_full_detail,
                other => {
                    e.shape_hint == other
                        || e.shape_archetype == other
                        || e.shape_archetype.contains(other)
                }
            };
            if !ok {
                return false;
            }
        }
    }
    if let Some(ref col) = q.color {
        let c = col.trim().to_lowercase();
        if !c.is_empty() && !color_bucket_matches_rgb(e.rgb, &c) {
            return false;
        }
    }
    if let Some(ref sc) = q.scale {
        let sl = sc.trim().to_lowercase();
        if !sl.is_empty() {
            let need = format!("by_scale/{}", sl);
            if !e.tree_paths.iter().any(|p| p == &need) {
                return false;
            }
        }
    }
    if let Some(ref r) = q.role {
        let rl = r.trim().to_lowercase();
        if !rl.is_empty() {
            let syns = expand_token_synonyms(&rl);
            let ok = e.metaphors.iter().any(|m| {
                let m_role = m.role.to_lowercase();
                let m_en = m.label_en.to_lowercase();
                let m_zh = m.label_zh.to_lowercase();
                m_role.contains(&rl)
                    || m_en.contains(&rl)
                    || m_zh.contains(&rl)
                    || syns
                        .iter()
                        .any(|&s| m_role.contains(s) || m_en.contains(s) || m_zh.contains(s))
            }) || e
                .tree_paths
                .iter()
                .any(|p| p.contains(&rl) || syns.iter().any(|&s| p.contains(s)));
            if !ok {
                return false;
            }
        }
    }
    if let Some(ref ef) = q.exposed_face {
        let fl = ef.trim().to_lowercase();
        if !fl.is_empty() {
            let ok = match fl.as_str() {
                "any" | "any_distinct" => e.faces.distinct_faces || !e.exposed_face_tips.is_empty(),
                other => e.exposed_face_tips.iter().any(|t| t.face == other),
            };
            if !ok {
                return false;
            }
        }
    }
    true
}

fn entry_to_compact_json(e: &AffordanceEntry, mc_ver: Option<McVersion>) -> Value {
    let visual = format!(
        "{} ({}, L={}, {}, {}x{}x{}, hollow {}%)",
        e.hex,
        e.shape_archetype,
        e.luma,
        e.roughness,
        e.bbox[0],
        e.bbox[1],
        e.bbox[2],
        e.hollow_pct
    );
    let mut obj = json!({
        "id": e.id,
        "name_en": e.name_en,
        "name_zh": e.name_zh,
        "vanilla": e.is_vanilla,
        "shape": e.shape_hint,
        "shape_archetype": e.shape_archetype,
        "morph_family": e.morph_family,
        "terrain_tags": e.terrain_tags,
        "cultural_signifiers": e.cultural_signifiers,
        "hex": e.hex,
        "luma": e.luma,
        "roughness": e.roughness,
        "bbox": e.bbox,
        "hollow_pct": e.hollow_pct,
        "emissive": e.emissive,
        "transparent": e.transparent,
        "has_gravity": e.has_gravity,
        "visual": visual,
        "faces": {
            "distinct": e.faces.distinct_faces,
            "top": format!("{} ({})", e.faces.top_hex, e.faces.top_pattern),
            "side": format!("{} ({})", e.faces.side_hex, e.faces.side_pattern),
            "bottom": format!("{} ({})", e.faces.bottom_hex, e.faces.bottom_pattern),
        },
        "tree_paths": e.tree_paths,
    });
    if !e.metaphors.is_empty() {
        obj["metaphors"] = json!(e.metaphors);
    }
    if !e.exposed_face_tips.is_empty() {
        obj["exposed_face_tips"] = json!(e.exposed_face_tips);
    }
    if let Some(ver) = mc_ver {
        let (compat, sub) = check_version_compat(&e.id, ver);
        if let Some(s) = sub {
            obj["version_fallback"] = json!({
                "mc_version": ver.as_str(),
                "native": compat,
                "use_block": format!("minecraft:{}", s),
            });
        }
    }
    obj
}

fn build_tree_toc(
    idx: &AffordanceIndex,
    prefix: &str,
    max_depth: usize,
    matched_set: &BTreeSet<usize>,
) -> Vec<Value> {
    let base_depth = if prefix.is_empty() {
        0
    } else {
        prefix.split('/').filter(|s| !s.is_empty()).count()
    };
    let mut children: BTreeMap<String, usize> = BTreeMap::new();
    for (k, vec_ids) in &idx.tree_index {
        if !prefix.is_empty()
            && (!k.starts_with(prefix)
                || k.len() <= prefix.len()
                || k.as_bytes()[prefix.len()] != b'/')
        {
            continue;
        }
        let d = k.split('/').filter(|s| !s.is_empty()).count();
        if d == base_depth + 1 {
            let cnt = vec_ids.iter().filter(|i| matched_set.contains(i)).count();
            if cnt > 0 {
                children.insert(k.clone(), cnt);
            }
        }
    }

    children
        .into_iter()
        .map(|(path, count)| {
            let (lzh, len) = taxonomy_label(&path);
            let mut node = json!({
                "path": path,
                "label_zh": lzh,
                "label_en": len,
                "count": count,
            });
            if max_depth > 1 {
                let sub = build_tree_toc(idx, &path, max_depth - 1, matched_set);
                if !sub.is_empty() {
                    node["children"] = json!(sub);
                }
            }
            node
        })
        .collect()
}

/// Helper to run one filtered pass over `idx` with optional MC-version guard & AND/OR query scoring.
/// Returns `(matched_scored: Vec<(entry_idx, token_hits, direct_hits)>, used_or_fallback, version_fallbacks)`.
fn run_affordance_pass(
    idx: &AffordanceIndex,
    eff_tp: Option<&str>,
    q: &AffordanceQuery,
    q_tokens: &[String],
) -> (Vec<(usize, usize, usize)>, bool, Vec<Value>) {
    let candidate_indices: Vec<usize> = match eff_tp {
        Some(tp) if !tp.is_empty() => idx.tree_index.get(tp).cloned().unwrap_or_default(),
        _ => (0..idx.entries.len()).collect(),
    };

    let mut version_fallbacks: Vec<Value> = Vec::new();
    let mut and_hits: Vec<(usize, usize, usize)> = Vec::new();
    let mut or_hits: Vec<(usize, usize, usize)> = Vec::new();

    for i in candidate_indices {
        let e = &idx.entries[i];
        if !entry_matches_non_query_filters(e, q) {
            continue;
        }
        let (tok_hits, dir_hits) = if q_tokens.is_empty() {
            (0, 0)
        } else {
            let hay = build_entry_haystack(e);
            count_query_token_hits(&hay, q_tokens)
        };
        if !q_tokens.is_empty() && tok_hits == 0 {
            continue;
        }
        // Item 4: MC multi-version compatibility guard!
        if let Some(ver) = q.mc_version {
            let (is_compat, sub_opt) = check_version_compat(&e.id, ver);
            if !is_compat {
                if version_fallbacks.len() < 12
                    && let Some(sub) = sub_opt
                {
                    version_fallbacks.push(json!({
                        "filtered_block": e.id,
                        "mc_version": ver.as_str(),
                        "version_fallback": format!("minecraft:{}", sub),
                    }));
                }
                continue;
            }
        }

        if q_tokens.is_empty() || tok_hits == q_tokens.len() {
            and_hits.push((i, tok_hits, dir_hits));
        } else {
            or_hits.push((i, tok_hits, dir_hits));
        }
    }

    if !and_hits.is_empty() || q_tokens.is_empty() {
        (and_hits, false, version_fallbacks)
    } else if !or_hits.is_empty() {
        (or_hits, true, version_fallbacks)
    } else {
        (Vec::new(), false, version_fallbacks)
    }
}

/// Execute a Level-1 Multi-Dimensional Tree + Filter Search with v1.0.7 Fallbacks:
/// - Fuzzy `tree_path` snapping (`resolved_path`)
/// - Bilingual ZH↔EN architectural synonym bridge + `AND` -> `OR` scored degradation
/// - Progressive constraint relaxation (`scale` -> `color` -> parent `tree_path` -> `exposed_face`)
/// - MC multi-version compatibility filtering + `version_fallbacks`
pub fn query_affordance_tree(idx: &AffordanceIndex, q: &AffordanceQuery) -> Value {
    let q_tokens: Vec<String> = q
        .query
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_lowercase()
        .split_whitespace()
        .map(|s| s.to_string())
        .collect();

    // Item 1a: Fuzzy tree_path resolution
    let orig_tp = q
        .tree_path
        .as_deref()
        .map(|s| s.trim().trim_matches('/').to_lowercase());
    let (resolved_tp, tp_was_corrected) = match orig_tp.as_deref() {
        Some(raw) if !raw.is_empty() => {
            let (res, corr) = resolve_tree_path(idx, raw);
            (Some(res), corr)
        }
        Some("") => (Some(String::new()), false),
        _ => (None, false),
    };

    // Initial strict pass
    let mut eff_q = q.clone();
    let mut eff_tp = resolved_tp.clone();
    let mut relaxed_filters: Vec<String> = Vec::new();
    let (mut scored, mut used_or, mut version_fallbacks) =
        run_affordance_pass(idx, eff_tp.as_deref(), &eff_q, &q_tokens);

    // Item 1b: Progressive Constraint Relaxation (`scale` -> `color` -> parent `tree_path` -> `exposed_face`)
    // Only triggers when intersection yields 0 AND at least one relaxable constraint is present!
    let has_relaxable = eff_q.scale.as_deref().is_some_and(|s| !s.trim().is_empty())
        || eff_q.color.as_deref().is_some_and(|s| !s.trim().is_empty())
        || eff_tp.as_deref().is_some_and(|s| s.contains('/'))
        || eff_q
            .exposed_face
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty());

    if scored.is_empty() && has_relaxable {
        if eff_q.scale.as_deref().is_some_and(|s| !s.trim().is_empty()) {
            eff_q.scale = None;
            relaxed_filters.push("scale".to_string());
            let (s2, u2, vf2) = run_affordance_pass(idx, eff_tp.as_deref(), &eff_q, &q_tokens);
            scored = s2;
            used_or = u2;
            if version_fallbacks.is_empty() {
                version_fallbacks = vf2;
            }
        }
        if scored.is_empty() && eff_q.color.as_deref().is_some_and(|s| !s.trim().is_empty()) {
            eff_q.color = None;
            relaxed_filters.push("color".to_string());
            let (s2, u2, vf2) = run_affordance_pass(idx, eff_tp.as_deref(), &eff_q, &q_tokens);
            scored = s2;
            used_or = u2;
            if version_fallbacks.is_empty() {
                version_fallbacks = vf2;
            }
        }
        while scored.is_empty() {
            let parent_opt = eff_tp
                .as_deref()
                .and_then(|tp| tp.rsplit_once('/').map(|(p, _)| p.to_string()));
            let Some(parent) = parent_opt else {
                break;
            };
            relaxed_filters.push(format!("tree_path->{}", parent));
            eff_tp = Some(parent);
            let (s2, u2, vf2) = run_affordance_pass(idx, eff_tp.as_deref(), &eff_q, &q_tokens);
            scored = s2;
            used_or = u2;
            if version_fallbacks.is_empty() {
                version_fallbacks = vf2;
            }
        }
        if scored.is_empty()
            && eff_q
                .exposed_face
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
        {
            eff_q.exposed_face = None;
            relaxed_filters.push("exposed_face".to_string());
            let (s2, u2, vf2) = run_affordance_pass(idx, eff_tp.as_deref(), &eff_q, &q_tokens);
            scored = s2;
            used_or = u2;
            if version_fallbacks.is_empty() {
                version_fallbacks = vf2;
            }
        }
    }

    // Sort: token hit count (for OR fallback) -> direct hit boost -> curated hero richness -> alphabetical!
    scored.sort_by(|&(a, ah, ad), &(b, bh, bd)| {
        bh.cmp(&ah)
            .then_with(|| bd.cmp(&ad))
            .then_with(|| {
                let ea = &idx.entries[a];
                let eb = &idx.entries[b];
                (eb.exposed_face_tips.len() * 3
                    + eb.metaphors.len() * 2
                    + usize::from(eb.is_non_full_detail))
                .cmp(
                    &(ea.exposed_face_tips.len() * 3
                        + ea.metaphors.len() * 2
                        + usize::from(ea.is_non_full_detail)),
                )
            })
            .then_with(|| idx.entries[a].id.cmp(&idx.entries[b].id))
    });

    let matched: Vec<usize> = scored.iter().map(|&(i, _, _)| i).collect();
    let matched_set: BTreeSet<usize> = matched.iter().copied().collect();
    let total_matched = matched.len();

    let tp_prefix = eff_tp.as_deref().unwrap_or("");
    let depth = if q.depth == 0 { 2 } else { q.depth.clamp(1, 3) };
    let child_nodes = if eff_tp.is_some() {
        build_tree_toc(idx, tp_prefix, depth, &matched_set)
    } else {
        Vec::new()
    };

    let lim = if q.limit == 0 {
        30
    } else {
        q.limit.clamp(1, 200)
    };
    let return_blocks = match eff_tp.as_deref() {
        Some("")
            if q_tokens.is_empty()
                && q.role.is_none()
                && q.exposed_face.is_none()
                && q.shape.is_none()
                && q.color.is_none()
                && q.scale.is_none()
                && !q.non_full_only
                && !q.emissive_only
                && !q.transparent_only
                && !q.exclude_gravity =>
        {
            Vec::new()
        }
        Some(_) if !child_nodes.is_empty() && q_tokens.is_empty() && q.limit == 0 => matched
            .iter()
            .skip(q.offset)
            .take(12)
            .map(|&i| entry_to_compact_json(&idx.entries[i], q.mc_version))
            .collect(),
        _ => matched
            .iter()
            .skip(q.offset)
            .take(lim)
            .map(|&i| entry_to_compact_json(&idx.entries[i], q.mc_version))
            .collect(),
    };

    let mut resp = json!({
        "mode": "level1_visual_affordance_tree",
        "scope": if q.scope.is_empty() { "all" } else { q.scope.as_str() },
        "total_indexed": idx.entries.len(),
        "total_matched": total_matched,
        "offset": q.offset,
        "returned": return_blocks.len(),
    });
    if let Some(ver) = q.mc_version {
        resp["mc_version"] = json!(ver.as_str());
    }
    if let Some(ref tp) = eff_tp {
        resp["tree_path"] = json!(tp);
        if !tp.is_empty() {
            let (lzh, len) = taxonomy_label(tp);
            resp["node_label_zh"] = json!(lzh);
            resp["node_label_en"] = json!(len);
        }
        if !child_nodes.is_empty() {
            resp["tree"] = json!(child_nodes);
        }
    }
    if tp_was_corrected {
        if let Some(ref res_tp) = resolved_tp {
            resp["resolved_path"] = json!(res_tp);
        }
        if let Some(ref orig) = orig_tp {
            resp["original_tree_path"] = json!(orig);
        }
    }
    if !relaxed_filters.is_empty() {
        resp["relaxed_filters"] = json!(relaxed_filters);
    }
    if used_or {
        resp["query_match_mode"] = json!("or_fallback");
    }
    if !version_fallbacks.is_empty() {
        resp["version_fallbacks"] = json!(version_fallbacks);
    }
    if !return_blocks.is_empty() {
        resp["blocks"] = json!(return_blocks);
        let sample_entries: Vec<&AffordanceEntry> = matched
            .iter()
            .skip(q.offset)
            .take(lim.max(12))
            .map(|&i| &idx.entries[i])
            .collect();
        if sample_entries.len() >= 2 {
            resp["family_cluster_summary"] = build_family_cluster_summary(&sample_entries);
        }
    }
    resp["tip"] = json!(
        "v1.1.1 One-to-Many Material Family Guidance: treat matched blocks as a visual family distribution (`family_cluster_summary`) rather than 1 rigid hardcoded block — keep shared visual invariants while freely varying tone/grain/weathering! Visually inspect picks with `ouranix_capture_camera(preset='render_block_states', states=[...])`."
    );
    resp
}

/// v1.1.1 Level-1 One-to-Many Material Family Invariant & Variation Summary.
/// Extracts shared visual invariants (shape/luma/roughness/morph_family/terrain/culture consensus)
/// and variation axes across multiple matched candidate blocks so agents learn material-family syntax
/// instead of locking onto a single rigid lookup result.
pub fn build_family_cluster_summary(entries: &[&AffordanceEntry]) -> Value {
    let n = entries.len().max(1);
    let mut shape_cnt: HashMap<&str, usize> = HashMap::new();
    let mut rough_cnt: HashMap<&str, usize> = HashMap::new();
    let mut morph_cnt: HashMap<&str, usize> = HashMap::new();
    let mut terrain_cnt: HashMap<&str, usize> = HashMap::new();
    let mut culture_cnt: HashMap<&str, usize> = HashMap::new();
    let mut luma_min = u8::MAX;
    let mut luma_max = u8::MIN;
    let mut hex_set: Vec<String> = Vec::new();
    let mut gravity_count = 0usize;

    for e in entries {
        *shape_cnt.entry(e.shape_archetype.as_str()).or_insert(0) += 1;
        *rough_cnt.entry(e.roughness.as_str()).or_insert(0) += 1;
        if !e.morph_family.is_empty() {
            *morph_cnt.entry(e.morph_family.as_str()).or_insert(0) += 1;
        }
        for t in &e.terrain_tags {
            *terrain_cnt.entry(t.as_str()).or_insert(0) += 1;
        }
        for c in &e.cultural_signifiers {
            *culture_cnt.entry(c.as_str()).or_insert(0) += 1;
        }
        luma_min = luma_min.min(e.luma);
        luma_max = luma_max.max(e.luma);
        if !hex_set.contains(&e.hex) && hex_set.len() < 8 {
            hex_set.push(e.hex.clone());
        }
        if e.has_gravity {
            gravity_count += 1;
        }
    }

    let top_keys = |map: &HashMap<&str, usize>, min_ratio: f32, max_take: usize| -> Vec<String> {
        let mut pairs: Vec<(&str, usize)> = map.iter().map(|(&k, &v)| (k, v)).collect();
        pairs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        pairs
            .into_iter()
            .filter(|(_, c)| (*c as f32) / (n as f32) >= min_ratio)
            .take(max_take)
            .map(|(k, _)| k.to_string())
            .collect()
    };

    let all_keys = |map: &HashMap<&str, usize>, max_take: usize| -> Vec<String> {
        let mut pairs: Vec<(&str, usize)> = map.iter().map(|(&k, &v)| (k, v)).collect();
        pairs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        pairs
            .into_iter()
            .take(max_take)
            .map(|(k, _)| k.to_string())
            .collect()
    };

    json!({
        "paradigm": "one_to_many_material_family",
        "sample_count": entries.len(),
        "shared_visual_invariants": {
            "dominant_shape_archetypes": top_keys(&shape_cnt, 0.4, 3),
            "luma_range": [luma_min, luma_max],
            "dominant_roughness": top_keys(&rough_cnt, 0.4, 2),
            "shared_morph_families": top_keys(&morph_cnt, 0.35, 3),
            "shared_terrain_tags": top_keys(&terrain_cnt, 0.35, 3),
            "shared_cultural_signifiers": top_keys(&culture_cnt, 0.35, 3),
            "gravity_safe_ratio": (((n - gravity_count) as f32 / n as f32) * 100.0).round() / 100.0
        },
        "variation_axes": {
            "distinct_hex_tones": hex_set,
            "roughness_variants": all_keys(&rough_cnt, 4),
            "morph_family_variants": all_keys(&morph_cnt, 6),
            "shape_variants": all_keys(&shape_cnt, 5)
        },
        "guidance": "Treat these matched blocks as a cohesive material family rather than 1 rigid hardcoded block — preserve the shared value/shape/cultural invariants while freely blending tones, weathering, or grain."
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_level1_faceted_tree_and_per_face_affordances() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let assets = root.join("assets");
        let tmp_mods = std::env::temp_dir().join("ouranix_test_aff_mods");
        let tmp_lib = std::env::temp_dir().join("ouranix_test_aff_lib");
        let _ = fs::create_dir_all(&tmp_mods);
        let _ = fs::create_dir_all(&tmp_lib);
        let mods = ModRegistry::init(assets.clone(), tmp_mods.clone());
        let idx = get_or_build_index(&mods, &assets, &tmp_lib);

        assert!(
            idx.entries.len() >= 800,
            "Expected >=800 vanilla blocks indexed, got {}",
            idx.entries.len()
        );

        // 1. Root tree TOC returns all 5 top-level orthogonal dimensions!
        let root_res = query_affordance_tree(
            &idx,
            &AffordanceQuery {
                scope: "vanilla".into(),
                tree_path: Some("".into()),
                depth: 2,
                ..Default::default()
            },
        );
        let top_paths: Vec<&str> = root_res["tree"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|n| n["path"].as_str())
            .collect();
        assert!(top_paths.contains(&"by_role"));
        assert!(top_paths.contains(&"by_shape"));
        assert!(top_paths.contains(&"by_face"));
        assert!(top_paths.contains(&"by_color"));
        assert!(top_paths.contains(&"by_scale"));

        // 2. Drill down into single-face hidden texture goldmine: empty_shelf -> loom & chiseled_bookshelf!
        let shelf_res = query_affordance_tree(
            &idx,
            &AffordanceQuery {
                scope: "vanilla".into(),
                tree_path: Some("by_role/surface_face/empty_shelf".into()),
                ..Default::default()
            },
        );
        let shelf_ids: Vec<&str> = shelf_res["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|b| b["id"].as_str())
            .collect();
        assert!(
            shelf_ids.contains(&"minecraft:loom"),
            "Expected loom in empty_shelf, got {:?}",
            shelf_ids
        );
        assert!(shelf_ids.contains(&"minecraft:chiseled_bookshelf"));

        // 3. Scale-tagged corbel bracket lookup finds grindstone at micro|standard!
        let corbel_res = query_affordance_tree(
            &idx,
            &AffordanceQuery {
                scope: "vanilla".into(),
                tree_path: Some("by_role/structural/corbel_bracket".into()),
                scale: Some("micro".into()),
                ..Default::default()
            },
        );
        let corbel_ids: Vec<&str> = corbel_res["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|b| b["id"].as_str())
            .collect();
        assert!(
            corbel_ids.contains(&"minecraft:grindstone"),
            "Expected grindstone in micro corbel_bracket"
        );

        // 4. Single-face bottom exposure finds barrel & smoker & smithing_table!
        let bot_res = query_affordance_tree(
            &idx,
            &AffordanceQuery {
                scope: "vanilla".into(),
                exposed_face: Some("bottom".into()),
                ..Default::default()
            },
        );
        let bot_ids: Vec<&str> = bot_res["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|b| b["id"].as_str())
            .collect();
        assert!(bot_ids.contains(&"minecraft:barrel"));
        assert!(bot_ids.contains(&"minecraft:smoker"));

        let _ = fs::remove_dir_all(&tmp_mods);
        let _ = fs::remove_dir_all(&tmp_lib);
    }

    #[test]
    fn test_v107_affordance_fallbacks_all_pillars() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let assets = root.join("assets");
        let tmp_mods = std::env::temp_dir().join("ouranix_test_v107_aff_mods");
        let tmp_lib = std::env::temp_dir().join("ouranix_test_v107_aff_lib");
        let _ = fs::remove_dir_all(&tmp_mods);
        let _ = fs::remove_dir_all(&tmp_lib);
        let _ = fs::create_dir_all(&tmp_mods);
        let _ = fs::create_dir_all(&tmp_lib);

        // Item 8: Per-entry tolerant external JSON (1 valid + 2 malformed entries!)
        let custom_json = json!({
            "entries": [
                {
                    "id": "minecraft:emerald_block",
                    "name_zh": "翡翠装饰主石",
                    "metaphors": [
                        {
                            "role": "carved_relief",
                            "label_zh": "翡翠镶嵌徽章砖",
                            "label_en": "jade_inlay_medallion",
                            "scale": "standard",
                            "fits_span": "1x1"
                        }
                    ],
                    "tree_paths": ["by_role/surface_face/carved_relief"],
                    "tags": ["jade_inlay_custom_test"]
                },
                { "id": 12345, "name_zh": "broken_type" },
                "not_even_an_object"
            ]
        });
        fs::write(
            tmp_lib.join("custom_affordances.json"),
            serde_json::to_string_pretty(&custom_json).unwrap(),
        )
        .unwrap();

        let mods = ModRegistry::init(assets.clone(), tmp_mods.clone());
        let idx = get_or_build_index(&mods, &assets, &tmp_lib);

        // Verify Item 8: valid emerald_block patch loaded despite malformed sibling entries!
        let em_idx = *idx
            .by_id
            .get("minecraft:emerald_block")
            .expect("emerald_block indexed");
        assert!(
            idx.entries[em_idx]
                .tags
                .iter()
                .any(|t| t == "jade_inlay_custom_test"),
            "Expected valid custom_affordances entry to survive malformed siblings"
        );

        // Item 1a: Fuzzy tree_path resolution (tail shorthand & typo!)
        let fuzzy1 = query_affordance_tree(
            &idx,
            &AffordanceQuery {
                scope: "vanilla".into(),
                tree_path: Some("corbel_bracket".into()),
                ..Default::default()
            },
        );
        assert_eq!(fuzzy1["resolved_path"], "by_role/structural/corbel_bracket");
        assert!(fuzzy1["total_matched"].as_u64().unwrap_or(0) > 0);

        let fuzzy2 = query_affordance_tree(
            &idx,
            &AffordanceQuery {
                scope: "vanilla".into(),
                tree_path: Some("by_role/structural/corbel_braket".into()),
                ..Default::default()
            },
        );
        assert_eq!(fuzzy2["resolved_path"], "by_role/structural/corbel_bracket");

        // Item 1b: Progressive constraint relaxation (never empty dead-end!)
        let relaxed = query_affordance_tree(
            &idx,
            &AffordanceQuery {
                scope: "vanilla".into(),
                tree_path: Some("by_role/surface_face/empty_shelf".into()),
                scale: Some("grand".into()),
                color: Some("purple".into()),
                exposed_face: Some("bottom".into()),
                ..Default::default()
            },
        );
        assert!(
            relaxed["total_matched"].as_u64().unwrap_or(0) > 0,
            "Expected progressive relaxation to recover non-empty results"
        );
        assert!(
            relaxed["relaxed_filters"]
                .as_array()
                .is_some_and(|a| !a.is_empty()),
            "Expected relaxed_filters to report relaxed constraints, got {:?}",
            relaxed
        );

        // Item 2: Bilingual synonym bridge + AND -> OR fallback
        let syn_res = query_affordance_tree(
            &idx,
            &AffordanceQuery {
                scope: "vanilla".into(),
                query: Some("水龙头".into()),
                ..Default::default()
            },
        );
        let syn_ids: Vec<&str> = syn_res["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|b| b["id"].as_str())
            .collect();
        assert!(
            syn_ids.contains(&"minecraft:lever") || syn_ids.contains(&"minecraft:tripwire_hook"),
            "Expected faucet synonym to recall lever/tripwire_hook, got {:?}",
            syn_ids
        );

        let or_res = query_affordance_tree(
            &idx,
            &AffordanceQuery {
                scope: "vanilla".into(),
                query: Some("牛腿 绝对不存在的占位词xyz".into()),
                ..Default::default()
            },
        );
        assert_eq!(or_res["query_match_mode"], "or_fallback");
        assert!(or_res["total_matched"].as_u64().unwrap_or(0) > 0);

        // Item 3: Material family auto-inheritance (waxed copper, glazed terracotta, stained glass, 12 woods)
        for id in [
            "minecraft:waxed_weathered_copper_grate",
            "minecraft:blue_glazed_terracotta",
            "minecraft:magenta_stained_glass_pane",
            "minecraft:cherry_trapdoor",
            "minecraft:stripped_mangrove_log",
            "minecraft:bamboo_hanging_sign",
        ] {
            if let Some(&ei) = idx.by_id.get(id) {
                let e = &idx.entries[ei];
                assert!(
                    !e.metaphors.is_empty(),
                    "Expected material family inheritance to populate metaphors for {}",
                    id
                );
            }
        }
        if let Some(&ei) = idx.by_id.get("minecraft:blue_glazed_terracotta") {
            assert!(
                !idx.entries[ei].exposed_face_tips.is_empty(),
                "Expected glazed_terracotta to have 4-tile rotational floor face tip"
            );
        }

        // Item 4: MC 1.20.1 compatibility filter blocks post-1.20.1 blocks & reports version_fallbacks!
        let v120 = query_affordance_tree(
            &idx,
            &AffordanceQuery {
                scope: "vanilla".into(),
                query: Some("grate".into()),
                mc_version: Some(McVersion::V1_20_1),
                ..Default::default()
            },
        );
        let v120_ids: Vec<&str> = v120
            .get("blocks")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|b| b["id"].as_str()).collect())
            .unwrap_or_default();
        assert!(
            !v120_ids.contains(&"minecraft:copper_grate"),
            "MC 1.20.1 query must not recommend copper_grate!"
        );
        assert!(
            v120["version_fallbacks"]
                .as_array()
                .is_some_and(|a| !a.is_empty()),
            "Expected version_fallbacks when post-1.20.1 blocks were filtered"
        );

        // Item 5: Gravity flag accuracy
        assert!(block_has_gravity("minecraft:anvil"));
        assert!(block_has_gravity("chipped_anvil"));
        assert!(block_has_gravity("pointed_dripstone"));
        assert!(block_has_gravity("red_concrete_powder"));
        assert!(block_has_gravity("gravel"));
        assert!(!block_has_gravity("minecraft:grindstone"));
        assert!(!block_has_gravity("minecraft:stone_bricks"));
        if let Some(&ai) = idx.by_id.get("minecraft:anvil") {
            assert!(idx.entries[ai].has_gravity);
        }

        let _ = fs::remove_dir_all(&tmp_mods);
        let _ = fs::remove_dir_all(&tmp_lib);
    }

    #[test]
    fn test_v108_level1_envelope_colors_filters_and_dedup() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let assets = root.join("assets");
        let tmp_mods = std::env::temp_dir().join("ouranix_test_v108_aff_mods");
        let tmp_lib = std::env::temp_dir().join("ouranix_test_v108_aff_lib");
        let _ = fs::remove_dir_all(&tmp_mods);
        let _ = fs::remove_dir_all(&tmp_lib);
        let _ = fs::create_dir_all(&tmp_mods);
        let _ = fs::create_dir_all(&tmp_lib);

        let mods = ModRegistry::init(assets.clone(), tmp_mods.clone());
        let idx = get_or_build_index(&mods, &assets, &tmp_lib);

        // 1. Unconditional envelope roles include hero & stained-glass blocks
        for role_path in [
            "by_role/wall_cladding",
            "by_role/roof_tile",
            "by_role/floor_paving",
            "by_role/window_glazing",
        ] {
            let cnt = idx.tree_index.get(role_path).map(|v| v.len()).unwrap_or(0);
            assert!(
                cnt >= 20,
                "Expected >=20 blocks in {}, got {}",
                role_path,
                cnt
            );
        }
        assert!(
            idx.tree_index["by_role/window_glazing"]
                .iter()
                .any(|&i| idx.entries[i].id == "minecraft:blue_stained_glass_pane")
        );
        assert!(
            idx.tree_index["by_role/wall_cladding"]
                .iter()
                .any(|&i| idx.entries[i].id == "minecraft:stone_bricks")
        );
        assert!(
            !idx.tree_index["by_role/wall_cladding"]
                .iter()
                .any(|&i| idx.entries[i].id == "minecraft:glowstone")
        );

        // 2. Non-buildable technical/infested blocks are excluded
        for bad in [
            "minecraft:command_block",
            "minecraft:infested_stone",
            "minecraft:nether_portal",
            "minecraft:jigsaw",
        ] {
            assert!(
                !idx.by_id.contains_key(bad),
                "Technical block '{}' should be excluded",
                bad
            );
        }

        // 3. Leaves/saplings are NOT misclassified into warm_wood, and cherry_leaves is red_pink!
        let oak_leaves = &idx.entries[idx.by_id["minecraft:oak_leaves"]];
        assert!(
            oak_leaves
                .tree_paths
                .iter()
                .any(|p| p == "by_color/foliage_green"),
            "oak_leaves color: {:?}",
            oak_leaves.tree_paths
        );
        assert!(
            !oak_leaves
                .tree_paths
                .iter()
                .any(|p| p.starts_with("by_color/warm_wood"))
        );
        let cherry_leaves = &idx.entries[idx.by_id["minecraft:cherry_leaves"]];
        assert!(
            cherry_leaves
                .tree_paths
                .iter()
                .any(|p| p == "by_color/accent_vivid/red_pink"),
            "cherry_leaves color: {:?}",
            cherry_leaves.tree_paths
        );

        // 4. MC 1.21.11 copper_lantern & oak_shelf classification + MC 26.3 filtered out in 1.21.11!
        let cop_lan = &idx.entries[idx.by_id["minecraft:copper_lantern"]];
        assert_eq!(cop_lan.shape_archetype, "hanging_body");
        let oak_shelf = &idx.entries[idx.by_id["minecraft:oak_shelf"]];
        assert_eq!(oak_shelf.shape_archetype, "thin_panel");
        assert!(
            oak_shelf
                .tree_paths
                .iter()
                .any(|p| p == "by_role/surface_face/empty_shelf")
        );

        let q_263_in_12111 = query_affordance_tree(
            &idx,
            &AffordanceQuery {
                scope: "vanilla".into(),
                query: Some("chiseled_cinnabar".into()),
                mc_version: Some(McVersion::V1_21_11),
                limit: 100,
                ..Default::default()
            },
        );
        let leaked_263 = q_263_in_12111["blocks"]
            .as_array()
            .map(|a| {
                a.iter()
                    .any(|b| b["id"].as_str() == Some("minecraft:chiseled_cinnabar"))
            })
            .unwrap_or(false);
        assert!(
            !leaked_263,
            "MC 26.3 block 'minecraft:chiseled_cinnabar' leaked into 1.21.11!"
        );
        let q_poplar_12111 = query_affordance_tree(
            &idx,
            &AffordanceQuery {
                scope: "vanilla".into(),
                query: Some("poplar_planks".into()),
                mc_version: Some(McVersion::V1_21_11),
                limit: 100,
                ..Default::default()
            },
        );
        let leaked_poplar = q_poplar_12111["blocks"]
            .as_array()
            .map(|a| {
                a.iter()
                    .any(|b| b["id"].as_str() == Some("minecraft:poplar_planks"))
            })
            .unwrap_or(false);
        assert!(!leaked_poplar, "MC 26.3 poplar_planks leaked into 1.21.11!");
        let q_poplar_263 = query_affordance_tree(
            &idx,
            &AffordanceQuery {
                scope: "vanilla".into(),
                query: Some("poplar_planks".into()),
                mc_version: Some(McVersion::V26_3),
                limit: 20,
                ..Default::default()
            },
        );
        let found_poplar_263 = q_poplar_263["blocks"]
            .as_array()
            .map(|a| {
                a.iter()
                    .any(|b| b["id"].as_str() == Some("minecraft:poplar_planks"))
            })
            .unwrap_or(false);
        assert!(
            found_poplar_263,
            "MC 26.3 poplar_planks should be discoverable when mc_version=26.3!"
        );

        // 5. No duplicate exposed_face_tips after external block_affordances.json merge
        let loom = &idx.entries[idx.by_id["minecraft:loom"]];
        let side_tips = loom
            .exposed_face_tips
            .iter()
            .filter(|t| t.face == "side")
            .count();
        assert_eq!(
            side_tips, 1,
            "Expected deduplicated loom side tip, got {}",
            side_tips
        );

        // 6. exclude_gravity + emissive_only + transparent_only filters on root tree_path=""
        let q_em = query_affordance_tree(
            &idx,
            &AffordanceQuery {
                scope: "vanilla".into(),
                tree_path: Some("".into()),
                emissive_only: true,
                exclude_gravity: true,
                limit: 50,
                ..Default::default()
            },
        );
        assert!(q_em["returned"].as_u64().unwrap_or(0) >= 10);
        for b in q_em["blocks"].as_array().unwrap() {
            assert!(!b["has_gravity"].as_bool().unwrap_or(true));
        }

        // 7. English short stopword guard in expand_token_synonyms ("in" must NOT match railing/window!)
        assert!(expand_token_synonyms("in").is_empty());
        assert!(!expand_token_synonyms("window").is_empty());

        let _ = fs::remove_dir_all(&tmp_mods);
        let _ = fs::remove_dir_all(&tmp_lib);
    }

    #[test]
    fn test_v111_l1_family_cluster_summary_returned_on_multi_block_query() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let assets = root.join("assets");
        let tmp_mods = std::env::temp_dir().join("ouranix_test_v111_aff_mods");
        let tmp_lib = std::env::temp_dir().join("ouranix_test_v111_aff_lib");
        let _ = fs::create_dir_all(&tmp_mods);
        let _ = fs::create_dir_all(&tmp_lib);
        let mods = ModRegistry::init(assets.clone(), tmp_mods.clone());
        let idx = get_or_build_index(&mods, &assets, &tmp_lib);

        let q = query_affordance_tree(
            &idx,
            &AffordanceQuery {
                scope: "vanilla".into(),
                tree_path: Some("by_role/roof_tile".into()),
                limit: 12,
                ..Default::default()
            },
        );
        assert!(q["returned"].as_u64().unwrap_or(0) >= 3);
        let fcs = &q["family_cluster_summary"];
        assert_eq!(fcs["paradigm"], "one_to_many_material_family");
        assert!(fcs["sample_count"].as_u64().unwrap_or(0) >= 3);
        assert!(
            fcs["shared_visual_invariants"]["luma_range"]
                .as_array()
                .unwrap()
                .len()
                == 2
        );
        assert!(
            !fcs["variation_axes"]["distinct_hex_tones"]
                .as_array()
                .unwrap()
                .is_empty()
        );

        let _ = fs::remove_dir_all(&tmp_mods);
        let _ = fs::remove_dir_all(&tmp_lib);
    }

    #[test]
    fn test_affordance_bilingual_zh_and_en_query_fallback() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let assets = root.join("assets");
        let tmp = std::env::temp_dir().join(format!("ouranix_aff_bi_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let mods = ModRegistry::init(assets.clone(), tmp.join("mods"));
        let idx = get_or_build_index(&mods, &assets, &tmp.join("lib"));

        for query in ["瓦", "屋顶", "灯笼", "stone brick", "lantern", "wood plank"] {
            let res = query_affordance_tree(
                &idx,
                &AffordanceQuery {
                    scope: "vanilla".into(),
                    query: Some(query.into()),
                    limit: 8,
                    ..Default::default()
                },
            );
            assert!(
                res["returned"].as_u64().unwrap_or(0) >= 1,
                "bilingual query '{query}' should return >= 1 block: {}",
                res
            );
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_affordance_unknown_query_graceful_empty_without_panic() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let assets = root.join("assets");
        let tmp = std::env::temp_dir().join(format!("ouranix_aff_unk_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let mods = ModRegistry::init(assets.clone(), tmp.join("mods"));
        let idx = get_or_build_index(&mods, &assets, &tmp.join("lib"));

        let res = query_affordance_tree(
            &idx,
            &AffordanceQuery {
                scope: "vanilla".into(),
                query: Some("zxqv_nonexistent_gibberish_99999".into()),
                limit: 10,
                ..Default::default()
            },
        );
        assert!(
            res.is_object(),
            "unknown query must return JSON object: {}",
            res
        );
        assert_eq!(res["returned"].as_u64().unwrap_or(0), 0);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_affordance_block_has_gravity_and_version_compat() {
        assert!(block_has_gravity("minecraft:sand"));
        assert!(block_has_gravity("gravel"));
        assert!(block_has_gravity("red_concrete_powder"));
        assert!(!block_has_gravity("minecraft:stone_bricks"));
        assert!(!block_has_gravity("red_concrete"));

        let (ok20, sub20) = check_version_compat("minecraft:pale_oak_planks", McVersion::V1_20_1);
        assert!(!ok20);
        assert!(sub20.is_some());
        let (ok21, _) = check_version_compat("minecraft:stone_bricks", McVersion::V1_21_11);
        assert!(ok21);
    }

    #[test]
    fn test_affordance_taxonomy_labels_and_resolve_tree_path() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let assets = root.join("assets");
        let tmp = std::env::temp_dir().join(format!("ouranix_aff_tree_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let mods = ModRegistry::init(assets.clone(), tmp.join("mods"));
        let idx = get_or_build_index(&mods, &assets, &tmp.join("lib"));

        let (zh, en) = taxonomy_label("by_role/roof_tile");
        assert!(!zh.is_empty() && !en.is_empty());

        let (exact_path, corrected) = resolve_tree_path(&idx, "by_role/roof_tile");
        assert_eq!(exact_path, "by_role/roof_tile");
        assert!(!corrected);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_affordance_shape_full_cube_filter_excludes_non_cubes() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let assets = root.join("assets");
        let tmp = std::env::temp_dir().join(format!("ouranix_aff_cube_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let mods = ModRegistry::init(assets.clone(), tmp.join("mods"));
        let idx = get_or_build_index(&mods, &assets, &tmp.join("lib"));

        let res = query_affordance_tree(
            &idx,
            &AffordanceQuery {
                scope: "vanilla".into(),
                shape: Some("full_cube".into()),
                exclude_gravity: true,
                limit: 20,
                ..Default::default()
            },
        );
        let arr = res["blocks"].as_array().expect("blocks array");
        assert!(!arr.is_empty());
        for b in arr {
            let id = b["id"].as_str().unwrap_or("");
            assert!(!id.ends_with("_stairs") && !id.ends_with("_slab") && !id.ends_with("_fence"));
            assert!(!b["has_gravity"].as_bool().unwrap_or(true));
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_affordance_deterministic_query_ordering_and_limit_clamp() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let assets = root.join("assets");
        let tmp = std::env::temp_dir().join(format!("ouranix_aff_det_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let mods = ModRegistry::init(assets.clone(), tmp.join("mods"));
        let idx = get_or_build_index(&mods, &assets, &tmp.join("lib"));

        let q = AffordanceQuery {
            scope: "vanilla".into(),
            tree_path: Some("by_role/wall_body".into()),
            limit: 5,
            ..Default::default()
        };
        let r1 = query_affordance_tree(&idx, &q);
        let r2 = query_affordance_tree(&idx, &q);
        assert_eq!(r1["blocks"], r2["blocks"]);
        assert!(r1["blocks"].as_array().unwrap().len() <= 5);
        let _ = fs::remove_dir_all(&tmp);
    }
}
