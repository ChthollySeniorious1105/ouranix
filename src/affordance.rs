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

use crate::color_gradient::{rgb_to_hex, rgb_to_lab};
use crate::mc_version::McVersion;
use crate::mods::ModRegistry;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;
use std::sync::{OnceLock, RwLock};
use std::time::UNIX_EPOCH;

/// Real-world architectural reuse tip when exposing a specific face of a block ("单面露出").
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExposedFaceTip {
    pub face: String,       // "top" | "bottom" | "side" | "back" | "front"
    pub state: String,      // Example legal blockstate, e.g. "loom[facing=north]"
    pub metaphor_zh: String,
    pub metaphor_en: String,
    pub fits_scale: String, // "micro" | "standard" | "grand" | "micro|standard" | "all"
}

/// Scale-tagged real-world architectural metaphor ("现实映射带尺度标签").
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScaledMetaphor {
    pub role: String,       // e.g. "corbel_bracket", "wheel_pulley", "column_base"
    pub label_zh: String,
    pub label_en: String,
    pub scale: String,      // "micro" | "standard" | "grand" | "micro|standard" | "all"
    pub fits_span: String,  // e.g. "1x1", "1x1..2x2", "2x2..4x4"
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

#[allow(dead_code)]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalAffordanceFile {
    #[serde(default)]
    pub entries: Vec<ExternalAffordancePatch>,
}

/// Query parameters for Level-1 multi-dimensional tree search.
#[derive(Debug, Clone, Default)]
pub struct AffordanceQuery {
    pub scope: String,                // "all" | "vanilla" | "mod"
    pub namespace: Option<String>,
    pub tree_path: Option<String>,    // None = flat/filtered search; Some("") = root tree; Some("by_role/structural") = subtree
    pub depth: usize,                 // Tree TOC depth (default 2)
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
    if let Some((ns, _)) = id.split_once(':') {
        if ns != "minecraft" {
            return (true, None);
        }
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
    #[allow(dead_code)]
    pub by_id: HashMap<String, usize>,
    pub tree_index: BTreeMap<String, Vec<usize>>,
    pub atlas_version: u64,
    pub custom_stamp: u64,
}

static CACHED_INDEX: OnceLock<RwLock<Option<AffordanceIndex>>> = OnceLock::new();
const EMBEDDED_BLOCK_AFFORDANCES_JSON: &str = include_str!("../assets/block_affordances.json");

fn file_mtime_stamp(path: &Path) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in path.to_string_lossy().as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    if let Ok(m) = fs::metadata(path) {
        h ^= m.len().rotate_left(13);
        if let Ok(t) = m.modified() {
            if let Ok(d) = t.duration_since(UNIX_EPOCH) {
                h ^= d.as_secs().wrapping_mul(0x9e3779b97f4a7c15) ^ (d.subsec_nanos() as u64);
            }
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
        "by_role/structural/column_base" => ("柱础 / 底座 / 重基座", "Column Base & Heavy Pedestal"),
        "by_role/structural/column_shaft" => ("细柱 / 立柱 / 撑杆", "Column Shaft, Post & Pillar"),
        "by_role/structural/corbel_bracket" => ("牛腿 / 托架 / 悬臂承托", "Corbel, Bracket & Cantilever"),
        "by_role/structural/arch_trim" => ("拱沿 / 线脚 / 台阶倒角", "Arch Molding, Trim & Steps"),
        "by_role/structural/railing_grille" => ("护栏 / 格栅 / 镂空窗格", "Railing, Grille & Mullion"),
        "by_role/structural/shutter_louver" => ("百叶窗扇 / 隔断门板 / 检修活板", "Shutters, Louvers & Hatches"),
        "by_role/structural/roof_finial" => ("屋脊尖顶 / 宝顶 / 避雷针", "Roof Finial, Spire & Tip"),
        "by_role/structural/chimney_cap" => ("烟囱帽 / 排烟口", "Chimney Cap & Flue"),

        "by_role/surface_face" => ("单面露出隐藏纹理（饰面）", "Single-Face Exposed Textures"),
        "by_role/surface_face/empty_shelf" => ("空书架 / 壁龛收纳格", "Empty Bookshelf & Cubby"),
        "by_role/surface_face/wood_panel" => ("木饰板 / 护墙板 / 柜门", "Wood Paneling, Shutter & Cabinet"),
        "by_role/surface_face/metal_plate_vent" => ("铆钉铁板 / 通风栅 / 配电面", "Riveted Metal Plate & Vent"),
        "by_role/surface_face/parquet_tile" => ("拼花地砖 / 镶边石砖", "Parquet Floor & Framed Tile"),
        "by_role/surface_face/woven_mat" => ("榻榻米 / 草席 / 绳捆木箱", "Woven Tatami, Rattan & Rope Crate"),
        "by_role/surface_face/carved_relief" => ("浮雕纹样 / 雕花腰线", "Carved Relief & Frieze"),

        "by_role/lighting_heat" => ("照明灯具与炉火热源", "Lighting, Lanterns & Hearth"),
        "by_role/lighting_heat/hanging_lamp" => ("吊灯 / 悬吊灯头", "Hanging Lamp & Chandelier Head"),
        "by_role/lighting_heat/standing_lamp" => ("台灯 / 柱灯 / 发光玻璃罩", "Standing Lamp & Frosted Globe"),
        "by_role/lighting_heat/hearth_glow" => ("炉火 / 火盆 / 暗藏灯带", "Hearth, Brazier & Backlight"),

        "by_role/furniture_prop" => ("室内家具与叙事小品", "Furniture & Interior Props"),
        "by_role/furniture_prop/seat_surface" => ("座面 / 扶手 / 椅背", "Seat, Armrest & Chair Back"),
        "by_role/furniture_prop/table_top" => ("桌面 / 吧台 / 工作台面", "Tabletop, Counter & Bench"),
        "by_role/furniture_prop/container_basin" => ("盆 / 槽 / 木桶 / 花盆", "Basin, Planter, Barrel & Pot"),
        "by_role/furniture_prop/reading_desk" => ("书案 / 讲台 / 展示架", "Reading Desk, Lectern & Stand"),

        "by_role/mechanical_industrial" => ("机械工业与航海构件", "Mechanical, Industrial & Nautical"),
        "by_role/mechanical_industrial/wheel_pulley" => ("车轮 / 滑轮 / 齿轮", "Wheel, Pulley & Gear"),
        "by_role/mechanical_industrial/pipe_rod" => ("细管 / 锁链 / 桅杆天线", "Pipe, Rod, Chain & Antenna"),
        "by_role/mechanical_industrial/valve_switch" => ("阀门 / 拉杆 / 开关水龙头", "Valve, Lever, Tap & Switch"),
        "by_role/mechanical_industrial/gauge_panel" => ("仪表盘 / 控制台 / 炮口", "Gauge, Console & Nozzle"),

        "by_role/nature_organic" => ("自然植被与有机点缀", "Nature, Foliage & Organic Accents"),
        "by_role/nature_organic/foliage_moss" => ("苔藓 / 垂藤 / 盆栽树冠", "Moss, Hanging Vines & Topiary"),
        "by_role/nature_organic/crystal_spike" => ("晶簇 / 钟乳尖刺 / 珊瑚", "Crystal Cluster & Spikes"),

        "by_shape" => ("按 3D 几何原语（尺度无关本质）", "By 3D Geometric Archetype (Scale-Invariant)"),
        "by_shape/full_cube" => ("整块立方体", "Full Cubes"),
        "by_shape/full_cube/uniform" => ("六面一致整块", "Uniform All-Faces Cube"),
        "by_shape/full_cube/layered" => ("顶底/侧面异纹整块", "Distinct Top/Side/Bottom Cube"),
        "by_shape/full_cube/directional" => ("带方向功能面整块", "Directional Functional Cube"),
        "by_shape/full_cube/pillar_axis" => ("轴向柱体/原木", "Axis-Aligned Pillar / Log"),
        "by_shape/partial_solid" => ("局部切块与薄板", "Partial Solids & Thin Panels"),
        "by_shape/partial_solid/half_slab" => ("半砖（0.5 格高）", "Half Slabs (0.5h)"),
        "by_shape/partial_solid/stair_step" => ("L 形楼梯（40 态）", "L-Shaped Stairs"),
        "by_shape/partial_solid/thin_panel" => ("活板门/门扇薄板（0.19 厚）", "Thin Panels / Trapdoors / Doors"),
        "by_shape/partial_solid/thin_mat" => ("地毯/压力板薄片（0.06 高）", "Thin Mats / Carpets / Plates"),
        "by_shape/slender_linear" => ("细长柱杆与薄片格栅", "Slender Posts, Rods & Grilles"),
        "by_shape/slender_linear/wall_post" => ("石墙/栅栏立柱（0.25~0.5 宽）", "Wall & Fence Posts"),
        "by_shape/slender_linear/thin_rod" => ("锁链/避雷针/末地烛细杆", "Chains, Lightning Rods & End Rods"),
        "by_shape/slender_linear/grate_pane" => ("栏杆/玻璃板/镂空格栅", "Bars, Panes & Open Grates"),
        "by_shape/sculpted_object" => ("异形雕塑与复合道具", "Sculpted & Multi-Part Objects"),
        "by_shape/sculpted_object/waisted_pedestal" => ("收腰基座（铁砧/漏斗/讲台）", "Waisted Pedestal / Anvil / Hopper"),
        "by_shape/sculpted_object/wheel_bracket" => ("悬臂圆轮/支架（砂轮/钟）", "Wheel & Bracket (Grindstone / Bell)"),
        "by_shape/sculpted_object/hollow_basin" => ("空心盆槽（炼药锅/堆肥桶/花盆）", "Hollow Basin / Cauldron / Pot"),
        "by_shape/sculpted_object/hanging_body" => ("悬吊体（灯笼/潮涌核心/吊牌）", "Hanging Body / Lantern / Sign"),
        "by_shape/sculpted_object/stand_cluster" => ("立架与簇状（酿造台/蜡烛/拉杆）", "Stands, Clusters & Levers"),

        "by_face" => ("按单面纹理语法（局部露出专用）", "By Single-Face Texture Grammar"),
        "by_face/empty_shelf" => ("空书架/收纳格面", "Empty Shelf Face"),
        "by_face/wood_panel" => ("木框/护墙/百叶木面", "Wood Panel / Louver Face"),
        "by_face/metal_vent" => ("铁板/铆钉/通风口面", "Metal Plate / Vent Face"),
        "by_face/parquet_tile" => ("拼花/镶边石砖面", "Parquet / Framed Tile Face"),
        "by_face/woven_mat" => ("编织/草席/绳捆面", "Woven / Tatami / Rope Face"),
        "by_face/carved_relief" => ("雕花/浮雕纹样面", "Carved Relief Face"),
        "by_face/distinct_top_bottom" => ("顶底与侧面贴图各异的方块", "Distinct Top/Side/Bottom Blocks"),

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
        "by_color/accent_vivid/purple_magenta" => ("紫晶/洋红/秘术紫系", "Purple & Magenta Accents"),
        "by_color/accent_vivid/red_pink" => ("朱红/樱粉/玫瑰红系", "Red & Pink Accents"),
        "by_color/accent_vivid/yellow_amber" => ("明黄/琥珀/暖橙点缀", "Yellow & Amber Accents"),

        "by_scale" => ("按适用建筑尺度档位", "By Architectural Scale Tier"),
        "by_scale/micro" => ("微型尺度（1:1 室内/凉亭，1~2 格巧用）", "Micro Scale (1:1, 1–2 blocks)"),
        "by_scale/standard" => ("标准尺度（1.5:1 宅院街区，2~4 格构件）", "Standard Scale (1.5:1, 2–4 blocks)"),
        "by_scale/grand" => ("宏大尺度（3:1+ 宫殿大教堂，大面肌理）", "Grand Scale (3:1+, monumental)"),

        "by_terrain" => ("按地形接地适配（L0.5 坡地/架空/临水）", "By Terrain Grounding Affinity (L0.5)"),
        "by_terrain/flat_plinth" => ("平地台基与勒脚型（<10% 平缓地）", "Flat Plinth & Podium (<10% slope)"),
        "by_terrain/slope_retaining" => ("坡地挡土/错层/筑台型（10%–35% 坡地）", "Slope Retaining & Terrace (10%–35%)"),
        "by_terrain/elevated_stilt" => ("陡坡架空/吊脚/悬挑型（>25% 陡崖）", "Elevated Stilt & Cantilever (>25%)"),
        "by_terrain/waterfront_damp" => ("临水防潮/石埠/排水沟型", "Waterfront, Damp-Proof & Drainage"),

        "by_culture" => ("按地域文化与色彩所指（§7.4 语义）", "By Regional Culture & Color Signifier"),
        "by_culture/east_asian_imperial" => ("东亚官式宫殿（朱墙/黄琉璃/汉白玉台基）", "East Asian Imperial (Vermilion, Gold, Marble)"),
        "by_culture/jiangnan_scholar" => ("江南文人水乡（粉墙黛瓦/青石板/素木）", "Jiangnan Scholar (White Plaster, Slate Tile, Timber)"),
        "by_culture/mediterranean_lime" => ("地中海暖石拱廊（白灰泥/赤陶瓦/暖砂岩）", "Mediterranean Lime, Terracotta & Warm Stone"),
        "by_culture/nordic_alpine" => ("北欧与高山木石（深云杉/暗板岩/原石暖炉）", "Nordic & Alpine (Dark Timber, Slate, Cobble)"),
        "by_culture/desert_byzantine" => ("荒漠与拜占庭（暖砂岩/夯土砖/青金青铜釉）", "Desert & Byzantine (Sandstone, Mudbrick, Azure/Gold)"),
        "by_culture/gothic_classical" => ("欧式哥特与古典巴洛克（凝灰石灰石/氧化铜顶）", "Gothic & Classical Baroque (Limestone, Tuff, Patina)"),
        "by_culture/industrial_cyber" => ("蒸汽工业与赛博科幻（黑石铆铁/铜管/霓虹光效）", "Industrial Steampunk & Cyberpunk (Dark Iron, Copper, Neon)"),
        _ => ("分类节点", "Category Node"),
    }
}

/// Analyze a 16x16 RGBA tile into `(hex, luma, roughness_label, pattern_label, opaque_frac)`.
fn analyze_tile_rgba(tile: Option<&[u8; 1024]>, fallback_rgb: [u8; 3]) -> (String, u8, String, String, f32) {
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
                } else if px >= 3 && px <= 12 && py >= 3 && py <= 12 {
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

    (hex, luma, roughness.to_string(), pattern.to_string(), opaque_frac)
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
    } else if n.contains("copper") || n.contains("iron") || n.contains("gold") || n.contains("chain") || n.contains("anvil") || n.contains("cauldron") || n.contains("bell") {
        "metal"
    } else if n.contains("glass") || n.contains("ice") {
        "glazing"
    } else if n.contains("terracotta") || n.contains("brick") || n.contains("mud") || n.contains("clay") || n.contains("resin") {
        "ceramic_masonry"
    } else if n.contains("leaves") || n.contains("moss") || n.contains("vine") || n.contains("azalea") || n.contains("flower") || n.contains("fern") || n.contains("grass") {
        "botanical"
    } else if n.contains("wool") || n.contains("carpet") || n.contains("banner") || n.contains("bed") {
        "textile"
    } else if n.contains("stone") || n.contains("deepslate") || n.contains("tuff") || n.contains("andesite") || n.contains("diorite") || n.contains("granite") || n.contains("quartz") || n.contains("calcite") || n.contains("blackstone") || n.contains("prismarine") || n.contains("basalt") {
        "stone_masonry"
    } else {
        "composite"
    };
    format!("{}_{}", mat_class, arch)
}

/// Morphogen L0.5 terrain grounding affinity classification (`by_terrain/*`).
fn classify_terrain_paths(name: &str, arch: &str, transparent: bool, has_gravity: bool) -> (Vec<&'static str>, Vec<String>) {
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
    if is_timber_frame || matches!(arch, "pillar_axis" | "wall_post" | "thin_rod" | "stair_step" | "half_slab") {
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

    if n.contains("red_terracotta") || n.contains("red_nether") || n.contains("crimson") || n.contains("gold") || n.contains("yellow_glazed") || n.contains("cinnabar") || n.contains("mangrove") || n.contains("quartz") || n.contains("lantern") || n.contains("dark_prismarine") {
        paths.push("by_culture/east_asian_imperial");
        sigs.push("east_asian_imperial:礼制朱红/琉璃金/白玉台基".into());
    }
    if n.contains("calcite") || n.contains("white_concrete") || n.contains("diorite") || n.contains("deepslate_tile") || n.contains("gray_terracotta") || n.contains("dark_oak") || n.contains("bamboo") || n.contains("moss") || n.contains("andesite") || n.contains("spruce_trapdoor") || n.contains("cherry") {
        paths.push("by_culture/jiangnan_scholar");
        sigs.push("jiangnan_scholar:粉墙黛瓦/青石水乡/文人素木".into());
    }
    if n.contains("terracotta") || n.contains("brick") || n.contains("sandstone") || n.contains("calcite") || n.contains("white_terracotta") || n.contains("orange") || n.contains("acacia") || n.contains("jungle") || n.contains("flower_pot") || n.contains("azalea") || n.contains("copper") {
        paths.push("by_culture/mediterranean_lime");
        sigs.push("mediterranean_lime:暖阳白灰泥/赤陶坡瓦/庭院暖石".into());
    }
    if n.contains("spruce") || n.contains("dark_oak") || n.contains("pale_oak") || n.contains("deepslate") || n.contains("cobble") || n.contains("stone_brick") || n.contains("snow") || n.contains("campfire") || n.contains("tuff") || n.contains("basalt") || n.contains("birch") {
        paths.push("by_culture/nordic_alpine");
        sigs.push("nordic_alpine:寒带深木/冷灰石砌/陡坡抗雪".into());
    }
    if n.contains("sandstone") || n.contains("mud_brick") || n.contains("terracotta") || n.contains("lapis") || n.contains("blue_glazed") || n.contains("cyan_glazed") || n.contains("gold") || n.contains("oxidized_cut_copper") || n.contains("prismarine") {
        paths.push("by_culture/desert_byzantine");
        sigs.push("desert_byzantine:大漠夯土砂岩/拜占庭金蓝釉顶".into());
    }
    if n.contains("stone_brick") || n.contains("tuff") || n.contains("andesite") || n.contains("quartz") || n.contains("smooth_sandstone") || n.contains("weathered_cut_copper") || n.contains("oxidized_cut_copper") || n.contains("stained_glass") || n.contains("deepslate_brick") || n.contains("calcite") {
        paths.push("by_culture/gothic_classical");
        sigs.push("gothic_classical:雕砌石灰石/铜绿穹顶/古典柱廊".into());
    }
    if n.contains("iron") || n.contains("copper") || n.contains("blackstone") || n.contains("deepslate") || n.contains("blast_furnace") || n.contains("piston") || n.contains("observer") || n.contains("sea_lantern") || n.contains("froglight") || n.contains("cyan_concrete") || n.contains("magenta") || n.contains("chain") || n.contains("rod") {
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
    let rf = [rgb[0] as f32 / 255.0, rgb[1] as f32 / 255.0, rgb[2] as f32 / 255.0];
    let max_c = rf[0].max(rf[1]).max(rf[2]);
    let min_c = rf[0].min(rf[1]).min(rf[2]);
    let delta = max_c - min_c;
    let sat = if max_c > 1e-4 { delta / max_c } else { 0.0 };

    // 1. Check foliage/leaves/moss BEFORE wood names so oak_leaves/spruce_sapling never land in warm_wood!
    if name.contains("cherry_leaves") || name.contains("cherry_sapling") || name == "pink_petals" {
        return "by_color/accent_vivid/red_pink".to_string();
    }
    if name.contains("pale_oak_leaves") || name.contains("pale_oak_sapling") || name.contains("pale_moss") || name.contains("pale_hanging_moss") {
        return "by_color/stone_neutral/light_gray".to_string();
    }
    if name.contains("mossy_stone") || name.contains("mossy_cobblestone") {
        return "by_color/stone_neutral/light_gray".to_string();
    }
    if name == "bamboo" || name == "bamboo_block" || name.contains("leaves") || name.contains("sapling") || name.contains("moss") || name.contains("vine") || name.contains("azalea") || name.contains("grass") || name.contains("kelp") || name.contains("fern") || name.contains("lily_pad") || name.contains("bush") {
        return "by_color/foliage_green".to_string();
    }

    // 2. Explicit semantic boosts for copper/wood/gold/brick
    if name.contains("oxidized") || name.contains("weathered") || name.contains("prismarine") || name.contains("warped") {
        return "by_color/copper_metal/oxidized_teal".to_string();
    }
    if name.contains("gold") || name.contains("bell") || name.contains("brass") || name.contains("raw_gold") || name.contains("glowstone") || name.contains("ochre") {
        return "by_color/copper_metal/gold_brass".to_string();
    }
    if name.contains("copper") {
        return "by_color/copper_metal/copper_orange".to_string();
    }
    if name.contains("birch") || name.contains("pale_oak") || name.contains("bamboo") || name.contains("poplar") || (name.contains("sandstone") && !name.contains("red_")) {
        return "by_color/warm_wood/light".to_string();
    }
    if name.contains("dark_oak") || name.contains("spruce") || name.contains("barrel") || name.contains("composter") || name.contains("bookshelf") || name.contains("loom") || name.contains("jukebox") || name.contains("note_block") || name.contains("lectern") || name.contains("cartography") {
        return if name.contains("dark_oak") || luma < 36 {
            "by_color/warm_wood/dark".to_string()
        } else {
            "by_color/warm_wood/mid".to_string()
        };
    }
    if name.contains("oak") || name.contains("jungle") || name.contains("acacia") || name.contains("beehive") || name.contains("fletching") || name.contains("chest") || name.contains("ladder") || name.contains("scaffolding") {
        return "by_color/warm_wood/mid".to_string();
    }
    if name.contains("brick") && !name.contains("stone_brick") && !name.contains("deepslate") && !name.contains("tuff") && !name.contains("blackstone") && !name.contains("quartz") && !name.contains("prismarine") && !name.contains("end_stone") {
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
        if h >= 18.0 && h < 45.0 {
            if sat >= 0.72 && luma >= 55 {
                "by_color/accent_vivid/yellow_amber".to_string()
            } else if luma >= 66 {
                "by_color/warm_wood/light".to_string()
            } else if luma >= 38 {
                "by_color/warm_wood/mid".to_string()
            } else {
                "by_color/warm_wood/dark".to_string()
            }
        } else if h >= 45.0 && h < 72.0 {
            if name.contains("yellow") || name.contains("amber") || name.contains("honey") || name.contains("sulfur") || name.contains("dandelion") {
                "by_color/accent_vivid/yellow_amber".to_string()
            } else {
                "by_color/copper_metal/gold_brass".to_string()
            }
        } else if h >= 72.0 && h < 155.0 {
            "by_color/foliage_green".to_string()
        } else if h >= 155.0 && h < 205.0 {
            "by_color/copper_metal/oxidized_teal".to_string()
        } else if h >= 205.0 && h < 258.0 {
            "by_color/accent_vivid/blue_indigo".to_string()
        } else if h >= 258.0 && h < 318.0 {
            "by_color/accent_vivid/purple_magenta".to_string()
        } else if (h < 18.0 || h >= 340.0) && sat < 0.62 {
            "by_color/terracotta_brick".to_string()
        } else {
            "by_color/accent_vivid/red_pink".to_string()
        }
    }
}

fn color_bucket_matches_rgb(rgb: [u8; 3], bucket: &str) -> bool {
    let rf = [rgb[0] as f32 / 255.0, rgb[1] as f32 / 255.0, rgb[2] as f32 / 255.0];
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
        "gray" | "grey" | "silver" | "stone" => sat < 0.20 && luma >= 0.22 && luma < 0.78,
        "black" | "dark" | "obsidian" => luma < 0.24,
        "brown" | "wood" => sat >= 0.15 && h >= 12.0 && h <= 48.0 && luma < 0.68,
        "red" | "crimson" => sat >= 0.22 && (h < 18.0 || h >= 335.0),
        "orange" | "copper" => sat >= 0.24 && h >= 16.0 && h < 42.0 && luma >= 0.35,
        "yellow" | "gold" | "brass" => sat >= 0.24 && h >= 40.0 && h < 72.0 && luma >= 0.45,
        "green" | "moss" => sat >= 0.18 && h >= 72.0 && h < 158.0,
        "cyan" | "teal" | "oxidized" => sat >= 0.16 && h >= 152.0 && h < 210.0,
        "blue" => sat >= 0.20 && h >= 205.0 && h < 260.0,
        "purple" | "violet" => sat >= 0.18 && h >= 258.0 && h < 305.0,
        "pink" | "magenta" => sat >= 0.18 && h >= 302.0 && h < 345.0,
        _ => true,
    }
}

/// Infer geometric archetype, bbox, hollow_pct, shape_hint, and `is_non_full_detail` for a vanilla block name.
fn infer_vanilla_geometry(name: &str, transparent: bool, distinct_faces: bool) -> (&'static str, &'static str, [f32; 3], u8, bool) {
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
    if name.ends_with("_carpet") || name.ends_with("_pressure_plate") || name == "moss_carpet" || name == "pale_moss_carpet" || name == "leaf_litter" || name == "wildflowers" || name == "pink_petals" {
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
    if name.ends_with("anvil") || name == "hopper" || name == "lectern" || name == "enchanting_table" || name == "stonecutter" {
        return ("waisted_pedestal", "decor", [0.85, 0.85, 0.85], 45, true);
    }
    if name == "cauldron" || name == "composter" || name == "flower_pot" || name == "decorated_pot" || name == "campfire" || name == "soul_campfire" {
        return ("hollow_basin", "decor", [0.85, 0.85, 0.85], 42, true);
    }
    if name == "brewing_stand" || name.ends_with("candle") || name == "lever" || name == "tripwire_hook" || name.ends_with("torch") || name.ends_with("skull") || name.ends_with("_head") || name == "sea_pickle" || name == "turtle_egg" || name.contains("copper_golem_statue") {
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
    if name.ends_with("_pillar") || name.ends_with("_log") || name.ends_with("_stem") || name == "basalt" || name == "polished_basalt" || name == "bone_block" {
        return ("pillar_axis", "full_cube", [1.0, 1.0, 1.0], 0, false);
    }
    if name == "loom" || name == "blast_furnace" || name == "smoker" || name == "furnace" || name == "observer" || name == "dispenser" || name == "dropper" || name == "crafter" || name == "piston" || name == "sticky_piston" || name == "beehive" || name == "bee_nest" || name == "barrel" || name == "chiseled_bookshelf" {
        return ("full_cube_directional", "full_cube", [1.0, 1.0, 1.0], 0, false);
    }
    if transparent && (name.contains("leaves") || name.contains("vine") || name.contains("lichen") || name.contains("roots") || name.contains("flower") || name.contains("fern") || name.contains("sapling") || name.contains("coral") || name.contains("bush") || name.contains("tulip") || name.contains("poppy") || name.contains("dandelion")) {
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
    metaphors: &'static [(&'static str, &'static str, &'static str, &'static str, &'static str, &'static str)],
    // (face, state_example, metaphor_zh, metaphor_en, fits_scale, by_face_leaf)
    face_tips: &'static [(&'static str, &'static str, &'static str, &'static str, &'static str, &'static str)],
    extra_tags: &'static [&'static str],
}

fn hero_specs() -> Vec<HeroSpec> {
    vec![
        // --- SCULPTED & MECHANICAL HEROES ---
        HeroSpec {
            id: "grindstone",
            name_zh: "砂轮",
            metaphors: &[
                ("by_role/structural/corbel_bracket", "corbel_bracket", "檐下牛腿 / 路灯悬臂托架", "corbel_lamp_bracket", "micro|standard", "1x1..2x2"),
                ("by_role/mechanical_industrial/wheel_pulley", "wheel_pulley", "手推车轮 / 井台滑轮 / 炮架轮", "cart_wheel_pulley", "micro", "1x1"),
                ("by_role/structural/arch_trim", "arch_trim", "壁挂环扣 / 拱券悬托", "hanging_bracket", "micro", "1x1"),
            ],
            face_tips: &[],
            extra_tags: &["wheel", "pulley", "corbel", "bracket", "cannon", "streetlamp", "车轮", "滑轮", "牛腿", "托架"],
        },
        HeroSpec {
            id: "anvil",
            name_zh: "铁砧",
            metaphors: &[
                ("by_role/structural/column_base", "column_base", "重型金属柱础 / 柱头", "heavy_column_base", "micro", "1x1"),
                ("by_role/structural/chimney_cap", "chimney_cap", "铸铁烟囱帽", "cast_iron_chimney_cap", "micro", "1x1"),
                ("by_role/mechanical_industrial/pipe_rod", "pipe_flange", "蒸汽管道法兰接头 / 船锚锚头", "pipe_flange_anchor", "micro|standard", "1x1"),
            ],
            face_tips: &[],
            extra_tags: &["pedestal", "column_base", "chimney", "flange", "anchor", "柱础", "烟囱帽", "法兰"],
        },
        HeroSpec {
            id: "hopper",
            name_zh: "漏斗",
            metaphors: &[
                ("by_role/structural/column_base", "column_capital", "倒锥金属柱头 / 吊灯伞罩", "tapered_capital_lampshade", "micro|standard", "1x1"),
                ("by_role/structural/chimney_cap", "chimney_cap", "屋顶排烟漏斗 / 排水落水斗", "chimney_gutter_hopper", "micro|standard", "1x1"),
                ("by_role/furniture_prop/container_basin", "sink_basin", "工业金属洗手槽 / 咖啡机漏斗", "metal_sink_funnel", "micro", "1x1"),
                ("by_role/mechanical_industrial/pipe_rod", "pipe_reducer", "管道变径弯头 / 排气管", "pipe_elbow_exhaust", "micro|standard", "1x1"),
            ],
            face_tips: &[],
            extra_tags: &["funnel", "chimney", "gutter", "sink", "pipe", "排水管", "烟囱", "洗手台", "灯罩"],
        },
        HeroSpec {
            id: "cauldron",
            name_zh: "炼药锅",
            metaphors: &[
                ("by_role/furniture_prop/container_basin", "basin_sink", "石质/铸铁洗手池 / 鸟浴盆 / 垃圾桶", "sink_birdbath_basin", "micro", "1x1"),
                ("by_role/lighting_heat/hearth_glow", "brazier_bowl", "铁制火盆炉体", "iron_brazier", "micro|standard", "1x1"),
                ("by_role/furniture_prop/container_basin", "planter_pot", "铸铁大型花盆底座", "iron_planter", "micro", "1x1"),
            ],
            face_tips: &[],
            extra_tags: &["sink", "toilet", "basin", "brazier", "planter", "水池", "洗手台", "火盆", "花盆"],
        },
        HeroSpec {
            id: "bell",
            name_zh: "钟",
            metaphors: &[
                ("by_role/lighting_heat/hanging_lamp", "brass_lamp_bell", "黄铜吊灯罩 / 寺庙檐铃", "brass_pendant_eave_bell", "micro|standard", "1x1"),
                ("by_role/structural/corbel_bracket", "gilded_bracket", "金色屋檐吊饰", "gilded_eave_accent", "micro", "1x1"),
            ],
            face_tips: &[],
            extra_tags: &["brass", "gold", "bell", "chandelier", "eave", "黄铜", "檐铃", "吊灯"],
        },
        HeroSpec {
            id: "lectern",
            name_zh: "讲台",
            metaphors: &[
                ("by_role/furniture_prop/reading_desk", "reading_stand", "书案 / 演讲台 / 乐谱架 / 菜单牌", "reading_desk_music_stand", "micro", "1x1"),
                ("by_role/furniture_prop/seat_surface", "ornate_chair_arm", "雕花木桌腿 / 扶手雕栏", "ornate_table_leg", "micro|standard", "1x1"),
                ("by_role/structural/railing_grille", "balustrade_rail", "古典木栏杆立柱", "wood_baluster", "micro|standard", "1x1"),
            ],
            face_tips: &[],
            extra_tags: &["desk", "music_stand", "baluster", "table_leg", "讲台", "书案", "栏杆", "桌腿"],
        },
        HeroSpec {
            id: "brewing_stand",
            name_zh: "酿造台",
            metaphors: &[
                ("by_role/furniture_prop/reading_desk", "alchemy_coffee_set", "手冲咖啡架 / 炼金实验台 / 桌灯支架", "coffee_drip_alchemy_lamp", "micro", "1x1"),
                ("by_role/structural/roof_finial", "delicate_finial", "精密三叉铁艺尖顶", "delicate_iron_finial", "micro", "1x1"),
            ],
            face_tips: &[],
            extra_tags: &["coffee", "alchemy", "lamp", "finial", "咖啡机", "炼金", "实验台"],
        },
        HeroSpec {
            id: "conduit",
            name_zh: "潮涌核心",
            metaphors: &[
                ("by_role/lighting_heat/hanging_lamp", "floating_orb_lamp", "悬浮球形吊灯 / 神秘能量球 / 街灯宝珠", "orb_lamp_relic", "micro|standard", "1x1"),
                ("by_role/structural/roof_finial", "orb_finial", "屋顶宝珠脊饰", "orb_roof_finial", "micro|standard", "1x1"),
            ],
            face_tips: &[],
            extra_tags: &["orb", "sphere", "lamp", "relic", "宝珠", "球灯", "悬灯"],
        },
        HeroSpec {
            id: "heavy_core",
            name_zh: "重锤核心",
            metaphors: &[
                ("by_role/structural/roof_finial", "stone_finial_orb", "石雕球形柱顶 / 桥头石球 / 门墩石狮球", "stone_pier_cap_finial", "micro|standard", "1x1"),
                ("by_role/furniture_prop/container_basin", "small_stone_urn", "微型雕花石罐 / 香炉", "mini_stone_urn_censer", "micro", "1x1"),
            ],
            face_tips: &[],
            extra_tags: &["pier_cap", "stone_ball", "urn", "censer", "柱头球", "香炉", "桥头柱"],
        },
        HeroSpec {
            id: "lightning_rod",
            name_zh: "避雷针",
            metaphors: &[
                ("by_role/structural/roof_finial", "copper_spire_finial", "铜制屋顶避雷尖顶 / 塔刹", "copper_spire_finial", "micro|standard", "1x1..1x3"),
                ("by_role/mechanical_industrial/pipe_rod", "copper_pipe", "蒸汽朋克铜管 / 栏杆扶手 / 天线", "copper_steam_pipe_antenna", "micro|standard", "1x1..1x4"),
                ("by_role/structural/column_shaft", "slender_brass_post", "极细铜柱 / 桌脚", "slender_copper_post", "micro", "1x1"),
            ],
            face_tips: &[],
            extra_tags: &["pipe", "spire", "antenna", "rod", "steampunk", "铜管", "塔刹", "天线", "避雷针"],
        },
        HeroSpec {
            id: "oxidized_lightning_rod",
            name_zh: "氧化避雷针",
            metaphors: &[
                ("by_role/structural/roof_finial", "patina_spire_finial", "青铜氧化塔尖 / 古典屋脊针", "verdigris_spire", "micro|standard", "1x1..1x3"),
                ("by_role/mechanical_industrial/pipe_rod", "verdigris_pipe", "老旧氧化铜管 / 排水管", "patina_pipe", "micro|standard", "1x1..1x4"),
            ],
            face_tips: &[],
            extra_tags: &["verdigris", "pipe", "spire", "青铜", "铜管", "塔尖"],
        },
        HeroSpec {
            id: "end_rod",
            name_zh: "末地烛",
            metaphors: &[
                ("by_role/lighting_heat/standing_lamp", "modern_tube_lamp", "现代日光灯管 / 极简落地柱灯 / 霓虹灯条", "tube_light_neon_bar", "micro|standard", "1x1..1x3"),
                ("by_role/structural/column_shaft", "ivory_spindle", "象牙白细雕栏杆柱 / 窗框竖梃", "white_baluster_spindle", "micro", "1x1"),
                ("by_role/structural/roof_finial", "ivory_spire", "细长白塔尖", "white_spire", "micro|standard", "1x1..1x3"),
            ],
            face_tips: &[],
            extra_tags: &["neon", "fluorescent", "spindle", "modern", "灯管", "霓虹", "白细柱"],
        },
        HeroSpec {
            id: "iron_chain",
            name_zh: "铁链",
            metaphors: &[
                ("by_role/mechanical_industrial/pipe_rod", "hanging_chain_cable", "吊灯悬链 / 吊桥拉索 / 井绳 / 工业细杆", "chain_cable_suspension", "micro|standard", "1x1..1x8"),
                ("by_role/structural/column_shaft", "thin_iron_rod", "铁艺栏杆横杆 / 细悬挂架", "wrought_iron_rod", "micro", "1x1"),
            ],
            face_tips: &[],
            extra_tags: &["chain", "cable", "hanging", "chandelier", "suspension", "吊链", "拉索", "井绳"],
        },
        HeroSpec {
            id: "lantern",
            name_zh: "灯笼",
            metaphors: &[
                ("by_role/lighting_heat/hanging_lamp", "medieval_lantern", "中世纪铁艺提灯 / 路灯灯头 / 廊下挂灯", "wrought_iron_lantern", "micro|standard", "1x1"),
                ("by_role/lighting_heat/standing_lamp", "table_lantern", "桌案提灯 / 石阶地灯", "table_path_lantern", "micro", "1x1"),
            ],
            face_tips: &[],
            extra_tags: &["lantern", "streetlamp", "sconce", "灯笼", "路灯", "壁灯"],
        },
        HeroSpec {
            id: "soul_lantern",
            name_zh: "灵魂灯笼",
            metaphors: &[
                ("by_role/lighting_heat/hanging_lamp", "cyan_magic_lantern", "幽蓝秘术灯笼 / 哥特冷光路灯", "gothic_cyan_lantern", "micro|standard", "1x1"),
            ],
            face_tips: &[],
            extra_tags: &["soul", "gothic", "fantasy", "magic", "蓝灯", "奇幻"],
        },
        HeroSpec {
            id: "candle",
            name_zh: "蜡烛",
            metaphors: &[
                ("by_role/lighting_heat/standing_lamp", "taper_candle", "枝形吊灯蜡烛 / 餐桌烛台 / 书桌小灯", "chandelier_table_candle", "micro", "1x1"),
            ],
            face_tips: &[],
            extra_tags: &["candle", "chandelier", "wax", "蜡烛", "烛台"],
        },
        HeroSpec {
            id: "flower_pot",
            name_zh: "花盆",
            metaphors: &[
                ("by_role/furniture_prop/container_basin", "mug_planter", "桌面陶瓷茶杯 / 墨水瓶 / 窗台小花盆", "mug_inkwell_small_pot", "micro", "1x1"),
            ],
            face_tips: &[],
            extra_tags: &["cup", "mug", "inkwell", "planter", "茶杯", "墨水瓶", "小花盆"],
        },
        HeroSpec {
            id: "decorated_pot",
            name_zh: "饰纹陶罐",
            metaphors: &[
                ("by_role/furniture_prop/container_basin", "ceramic_vase", "古典彩陶花瓶 / 酒坛 / 庭院大陶罐", "ceramic_amphora_vase", "micro|standard", "1x1"),
                ("by_role/structural/chimney_cap", "terracotta_chimney_pot", "欧式红陶烟囱罐", "terracotta_chimney_pot", "micro|standard", "1x1"),
            ],
            face_tips: &[],
            extra_tags: &["vase", "amphora", "chimney_pot", "ceramic", "花瓶", "陶罐", "烟囱罐"],
        },
        HeroSpec {
            id: "lever",
            name_zh: "拉杆",
            metaphors: &[
                ("by_role/mechanical_industrial/valve_switch", "faucet_handle_valve", "水龙头 / 机械拉闸 / 门把手 / 壁灯支架", "faucet_valve_handle", "micro", "1x1"),
            ],
            face_tips: &[],
            extra_tags: &["faucet", "tap", "switch", "handle", "水龙头", "拉闸", "阀门"],
        },
        HeroSpec {
            id: "tripwire_hook",
            name_zh: "绊线钩",
            metaphors: &[
                ("by_role/mechanical_industrial/valve_switch", "wall_faucet_hook", "墙挂水龙头 / 衣帽钩 / 酒桶木塞龙头", "tap_coat_hook_spigot", "micro", "1x1"),
            ],
            face_tips: &[],
            extra_tags: &["faucet", "spigot", "hook", "tap", "水龙头", "酒桶龙头", "挂钩"],
        },
        HeroSpec {
            id: "iron_bars",
            name_zh: "铁栏杆",
            metaphors: &[
                ("by_role/structural/railing_grille", "wrought_iron_grille", "铁艺窗格 / 监狱栏杆 / 阳台护栏 / 吊灯支架", "wrought_iron_grille_railing", "micro|standard", "1x1..3x3"),
                ("by_role/mechanical_industrial/pipe_rod", "thin_iron_pole", "孤立单根细铁柱 / 路灯细杆 / 旗杆", "slender_iron_pole", "micro|standard", "1x1..1x5"),
            ],
            face_tips: &[],
            extra_tags: &["railing", "grille", "pole", "wrought_iron", "铁艺", "栏杆", "旗杆"],
        },
        HeroSpec {
            id: "copper_grate",
            name_zh: "铜格栅",
            metaphors: &[
                ("by_role/structural/railing_grille", "industrial_catwalk_grate", "工业镂空走道格栅 / 通风窗 / 蒸汽机散热网", "industrial_grate_catwalk", "micro|standard|grand", "1x1..4x4"),
            ],
            face_tips: &[],
            extra_tags: &["grate", "catwalk", "vent", "steampunk", "格栅", "通风网", "走道"],
        },
        HeroSpec {
            id: "oxidized_copper_grate",
            name_zh: "氧化铜格栅",
            metaphors: &[
                ("by_role/structural/railing_grille", "verdigris_grille", "氧化青铜镂空窗花 / 哥特通风花格", "verdigris_lattice_vent", "micro|standard|grand", "1x1..4x4"),
            ],
            face_tips: &[],
            extra_tags: &["verdigris", "grate", "lattice", "青铜窗花", "格栅"],
        },
        HeroSpec {
            id: "copper_bulb",
            name_zh: "铜灯",
            metaphors: &[
                ("by_role/lighting_heat/standing_lamp", "industrial_caged_lamp", "蒸汽朋克金属罩灯 / 工厂防爆壁灯 / 铆钉发光箱", "steampunk_caged_bulb_lamp", "micro|standard|grand", "1x1..2x2"),
                ("by_role/surface_face/metal_plate_vent", "riveted_copper_casing", "未点亮时做铆钉铜质机箱/蒸汽锅炉面板", "riveted_copper_machine_casing", "micro|standard|grand", "1x1..3x3"),
            ],
            face_tips: &[
                ("side", "copper_bulb[lit=true]", "带网格金属框架的暖光复古灯罩", "caged_warm_industrial_lamp", "micro|standard", "by_face/metal_vent"),
            ],
            extra_tags: &["steampunk", "lamp", "bulb", "copper", "industrial", "防爆灯", "铜灯", "蒸汽朋克"],
        },
        HeroSpec {
            id: "daylight_detector",
            name_zh: "阳光探测器",
            metaphors: &[
                ("by_role/furniture_prop/table_top", "solar_glass_counter", "低矮玻璃展示柜顶 / 太阳能板 / 屋顶采光天窗", "display_case_skylight_solar", "micro|standard", "1x1..3x3"),
                ("by_role/furniture_prop/seat_surface", "low_bench_cushion", "低矮长椅坐垫 / 琴键盖板", "low_bench_keyboard", "micro", "1x1"),
            ],
            face_tips: &[
                ("top", "daylight_detector[inverted=false]", "浅米格纹玻璃台面/天窗", "frosted_skylight_grid", "micro|standard", "by_face/parquet_tile"),
                ("top", "daylight_detector[inverted=true]", "深蓝灰太阳能板/琴键面板", "dark_blue_solar_panel", "micro|standard", "by_face/metal_vent"),
            ],
            extra_tags: &["solar", "skylight", "piano", "display_case", "太阳能板", "天窗", "钢琴"],
        },
        HeroSpec {
            id: "scaffolding",
            name_zh: "脚手架",
            metaphors: &[
                ("by_role/furniture_prop/table_top", "bamboo_frame_table", "镂空竹木茶几 / 货架框架 / 日式灯架", "bamboo_table_shelf_frame", "micro|standard", "1x1..2x2"),
                ("by_role/structural/railing_grille", "timber_truss_frame", "木构轻型桁架", "timber_scaffold_frame", "standard", "1x1..3x3"),
            ],
            face_tips: &[],
            extra_tags: &["table", "shelf", "bamboo", "truss", "茶几", "货架", "竹桌"],
        },
        HeroSpec {
            id: "rail",
            name_zh: "铁轨",
            metaphors: &[
                ("by_role/structural/arch_trim", "wooden_bridge_slats", "木吊桥横木板 / 屋顶装饰条 / 钢琴琴键 / 烤架", "bridge_slats_grill", "micro|standard", "1x1..4x1"),
            ],
            face_tips: &[],
            extra_tags: &["bridge", "grill", "slats", "piano", "吊桥", "烤架", "横木"],
        },
        HeroSpec {
            id: "campfire",
            name_zh: "营火",
            metaphors: &[
                ("by_role/lighting_heat/hearth_glow", "fireplace_logs", "壁炉燃木（熄灭后 lit=false 为原木棚顶/栈桥木排！）", "hearth_logs_or_pergola", "micro|standard", "1x1..3x3"),
                ("by_role/structural/arch_trim", "pergola_beam_roof", "熄灭营火（lit=false）做木凉棚/葡萄架/栈桥木排", "extinguished_pergola_roof", "micro|standard", "1x1..4x4"),
            ],
            face_tips: &[],
            extra_tags: &["fireplace", "pergola", "bridge", "logs", "壁炉", "凉棚", "葡萄架", "熄灭营火"],
        },
        HeroSpec {
            id: "composter",
            name_zh: "堆肥桶",
            metaphors: &[
                ("by_role/furniture_prop/container_basin", "wooden_planter_barrel", "木箍大花盆 / 树池 / 酿酒木桶 / 垃圾桶", "wood_planter_tub", "micro|standard", "1x1"),
            ],
            face_tips: &[],
            extra_tags: &["planter", "tub", "barrel", "花盆", "木桶", "树池"],
        },
        HeroSpec {
            id: "stonecutter",
            name_zh: "切石机",
            metaphors: &[
                ("by_role/mechanical_industrial/wheel_pulley", "sawblade_machinery", "工坊圆锯 / 蒸汽机切割齿轮", "workshop_sawblade", "micro", "1x1"),
            ],
            face_tips: &[],
            extra_tags: &["saw", "machinery", "workshop", "圆锯", "工坊"],
        },
        HeroSpec {
            id: "amethyst_cluster",
            name_zh: "紫水晶簇",
            metaphors: &[
                ("by_role/nature_organic/crystal_spike", "magic_crystal_accent", "奇幻魔力晶簇 / 宝石吊饰", "fantasy_crystal", "micro|standard", "1x1"),
            ],
            face_tips: &[],
            extra_tags: &["crystal", "magic", "fantasy", "水晶", "魔力"],
        },
        HeroSpec {
            id: "pointed_dripstone",
            name_zh: "滴水石锥",
            metaphors: &[
                ("by_role/nature_organic/crystal_spike", "icicle_stalactite_spike", "屋檐冰柱 / 城门尖刺 / 钟乳石", "icicle_portcullis_spike", "micro|standard", "1x1..1x3"),
                ("by_role/structural/roof_finial", "gothic_stone_spike", "哥特尖刺脊饰", "gothic_spike", "micro", "1x1"),
            ],
            face_tips: &[],
            extra_tags: &["icicle", "spike", "gothic", "冰柱", "尖刺", "城门"],
        },
        // --- SINGLE-FACE HIDDEN TEXTURE GOLDMINES ("单面露出神砖") ---
        HeroSpec {
            id: "loom",
            name_zh: "织布机",
            metaphors: &[
                ("by_role/surface_face/empty_shelf", "empty_bookshelf", "空木书架格（露背面或侧面与真书架混排制造虚实！）", "empty_bookshelf_mix", "micro|standard", "1x1..4x3"),
            ],
            face_tips: &[
                ("side", "loom[facing=north]", "空木书架格（侧面与真书架 1:1 对齐木色，制造虚实留白！）", "empty_bookshelf_side", "micro|standard", "by_face/empty_shelf"),
                ("top", "loom[facing=north]", "精细木框台面", "framed_wood_top", "micro|standard", "by_face/wood_panel"),
            ],
            extra_tags: &["bookshelf", "empty_shelf", "library", "cabinet", "空书架", "书柜", "收纳格"],
        },
        HeroSpec {
            id: "chiseled_bookshelf",
            name_zh: "雕纹书架",
            metaphors: &[
                ("by_role/surface_face/empty_shelf", "modular_bookshelf", "虚实可调书架（正面）+ 精致橡木拼板柜体（侧面/顶面）", "modular_bookshelf_oak_cabinet", "micro|standard", "1x1..5x3"),
                ("by_role/surface_face/wood_panel", "oak_cabinet_side", "橡木镶板地板/柜侧（露顶面/侧面）", "oak_parquet_cabinet", "micro|standard|grand", "1x1..6x6"),
            ],
            face_tips: &[
                ("front", "chiseled_bookshelf[facing=north]", "深凹格木书架/酒架", "recessed_shelf_wine_rack", "micro|standard", "by_face/empty_shelf"),
                ("top", "chiseled_bookshelf[facing=north]", "精致拼花橡木地板/桌面", "oak_parquet_top", "micro|standard|grand", "by_face/parquet_tile"),
            ],
            extra_tags: &["bookshelf", "wine_rack", "parquet", "cabinet", "书架", "酒架", "拼花木地板"],
        },
        HeroSpec {
            id: "barrel",
            name_zh: "木桶",
            metaphors: &[
                ("by_role/surface_face/wood_panel", "rustic_wood_panel", "复古深木护墙板/柜门（露底面或侧面）", "rustic_wood_wainscot", "micro|standard", "1x1..4x3"),
                ("by_role/furniture_prop/container_basin", "tavern_cask", "酒馆橡木酒桶 / 港口货桶", "tavern_wine_barrel", "micro|standard", "1x1"),
            ],
            face_tips: &[
                ("bottom", "barrel[facing=up]", "无铁环纯深棕木板（极佳墙裙/木天花板）", "clean_dark_wood_panel", "micro|standard|grand", "by_face/wood_panel"),
                ("side", "barrel[facing=up]", "带铁箍货箱/酒桶立面", "iron_banded_cask", "micro|standard", "by_face/wood_panel"),
                ("top", "barrel[facing=north]", "带拉手圆形木柜门/舱盖", "cabinet_door_hatch", "micro", "by_face/wood_panel"),
            ],
            extra_tags: &["cask", "cabinet", "wainscot", "crate", "酒桶", "木柜", "护墙板"],
        },
        HeroSpec {
            id: "blast_furnace",
            name_zh: "高炉",
            metaphors: &[
                ("by_role/surface_face/metal_plate_vent", "industrial_breaker_plate", "工业铆钉铁板 / 配电柜 / 钢铁保险箱（露侧面/顶面）", "riveted_steel_breaker_box", "micro|standard|grand", "1x1..4x4"),
                ("by_role/furniture_prop/table_top", "hearth_oven", "现代烤箱 / 锻铁壁炉芯（露正面）", "oven_iron_hearth", "micro|standard", "1x1..2x2"),
            ],
            face_tips: &[
                ("side", "blast_furnace[facing=north]", "铆钉暗铁装甲板/通风百叶面板", "riveted_iron_panel", "micro|standard|grand", "by_face/metal_vent"),
                ("top", "blast_furnace[facing=north]", "工业深灰金属地砖/机柜顶盖", "industrial_metal_tile", "micro|standard|grand", "by_face/metal_vent"),
            ],
            extra_tags: &["industrial", "oven", "vent", "safe", "steel", "steampunk", "配电箱", "烤箱", "铁板", "通风口"],
        },
        HeroSpec {
            id: "smoker",
            name_zh: "烟熏炉",
            metaphors: &[
                ("by_role/surface_face/parquet_tile", "framed_stone_tile", "镶边深灰石砖天花/地砖（露底面）与木石柜体（露侧面）", "framed_stone_cabinet", "micro|standard", "1x1..3x3"),
                ("by_role/furniture_prop/table_top", "rustic_stove", "乡村石砌烤炉 / 厨房炉灶", "rustic_kitchen_stove", "micro", "1x1"),
            ],
            face_tips: &[
                ("bottom", "smoker[facing=north]", "无圆孔精致边框石砖（吊顶/壁炉台面神器）", "clean_bordered_stone_tile", "micro|standard|grand", "by_face/parquet_tile"),
                ("top", "smoker[facing=north]", "圆孔炉灶口/排水窨井盖", "stove_burner_manhole", "micro", "by_face/metal_vent"),
            ],
            extra_tags: &["stove", "kitchen", "manhole", "stone_tile", "炉灶", "井盖", "边框石砖"],
        },
        HeroSpec {
            id: "furnace",
            name_zh: "熔炉",
            metaphors: &[
                ("by_role/surface_face/parquet_tile", "banded_cobble_tile", "带腰线石砖墙裙/工业炉灶", "banded_stone_tile", "micro|standard", "1x1..3x3"),
            ],
            face_tips: &[
                ("top", "furnace[facing=north]", "无正面开口的粗粝边框石砖（做工业地砖极佳）", "rough_bordered_stone", "micro|standard|grand", "by_face/parquet_tile"),
            ],
            extra_tags: &["stove", "oven", "stone_tile", "炉灶", "石砖"],
        },
        HeroSpec {
            id: "smithing_table",
            name_zh: "锻造台",
            metaphors: &[
                ("by_role/surface_face/metal_plate_vent", "dark_iron_counter", "黑曜暗铁工业台面（顶面）+ 深紫红木镶板（侧面）", "dark_iron_bench_panel", "micro|standard", "1x1..4x2"),
            ],
            face_tips: &[
                ("top", "smithing_table", "黑铁金属吧台/实验台台面", "dark_metal_countertop", "micro|standard", "by_face/metal_vent"),
                ("bottom", "smithing_table", "纯深暗木纹天花板", "dark_crimson_ceiling", "micro|standard|grand", "by_face/wood_panel"),
            ],
            extra_tags: &["counter", "dark_metal", "bench", "黑铁台面", "锻造"],
        },
        HeroSpec {
            id: "cartography_table",
            name_zh: "制图台",
            metaphors: &[
                ("by_role/furniture_prop/reading_desk", "drafting_map_table", "建筑制图桌 / 航海图台", "drafting_map_desk", "micro|standard", "1x1..2x2"),
                ("by_role/surface_face/wood_panel", "dark_framed_wainscot", "深色橡木雕花护墙板（侧面）", "dark_oak_wainscot", "micro|standard", "1x1..4x3"),
            ],
            face_tips: &[
                ("top", "cartography_table", "铺有羊皮纸地图的书桌台面", "map_desk_top", "micro", "by_face/wood_panel"),
                ("bottom", "cartography_table", "深色橡木纯板底面", "dark_oak_underside", "micro|standard", "by_face/wood_panel"),
            ],
            extra_tags: &["desk", "map", "wainscot", "制图桌", "书桌", "护墙板"],
        },
        HeroSpec {
            id: "fletching_table",
            name_zh: "制箭台",
            metaphors: &[
                ("by_role/surface_face/wood_panel", "birch_craft_panel", "浅白桦精致天花/壁板（顶面与底面极干净！）", "clean_birch_panel", "micro|standard|grand", "1x1..4x4"),
            ],
            face_tips: &[
                ("top", "fletching_table", "干净的浅色桦木嵌板（做清新墙面/桌面/地板极佳）", "clean_light_birch_top", "micro|standard|grand", "by_face/wood_panel"),
            ],
            extra_tags: &["birch", "panel", "desk", "桦木饰面", "浅木墙"],
        },
        HeroSpec {
            id: "piston",
            name_zh: "活塞",
            metaphors: &[
                ("by_role/surface_face/parquet_tile", "wood_parquet_or_band", "顶面为铁箍橡木拼花板，侧面为木石机械卡箍（工业/欧式梁托神器）", "banded_wood_stone_clamp", "micro|standard", "1x1..4x4"),
                ("by_role/furniture_prop/table_top", "pedestal_table_top", "朝上伸出（extended=true）做极细单脚咖啡小圆桌！", "single_leg_cafe_table", "micro", "1x1"),
            ],
            face_tips: &[
                ("top", "piston[facing=up]", "铁边镶框木质方砖（复古木地板/货箱盖）", "iron_rimmed_wood_tile", "micro|standard|grand", "by_face/parquet_tile"),
                ("bottom", "piston[facing=up]", "粗石金属边框天花/底座", "stone_clamp_base", "micro|standard", "by_face/metal_vent"),
            ],
            extra_tags: &["table", "parquet", "clamp", "industrial", "咖啡桌", "拼花地板", "卡箍"],
        },
        HeroSpec {
            id: "observer",
            name_zh: "侦测器",
            metaphors: &[
                ("by_role/mechanical_industrial/gauge_panel", "sensor_console_face", "工业仪表背板 / 红色指示灯 / 建筑石雕滴水兽（正面）", "sensor_indicator_gargoyle", "micro|standard", "1x1"),
            ],
            face_tips: &[
                ("back", "observer[facing=north]", "红点指示灯/电源按钮面板", "red_indicator_button", "micro|standard", "by_face/metal_vent"),
                ("side", "observer[facing=north]", "深灰箭头导轨石板", "arrow_tech_panel", "micro|standard", "by_face/metal_vent"),
            ],
            extra_tags: &["console", "sensor", "gargoyle", "cyberpunk", "仪表盘", "滴水兽", "指示灯"],
        },
        HeroSpec {
            id: "dispenser",
            name_zh: "发射器",
            metaphors: &[
                ("by_role/mechanical_industrial/gauge_panel", "cannon_pipe_port", "城墙炮口 / 排烟管道口 / 壁炉灶眼", "cannon_muzzle_flue_port", "micro|standard", "1x1"),
            ],
            face_tips: &[
                ("front", "dispenser[facing=north]", "圆形石孔炮口/排水吐水口", "circular_stone_spout", "micro|standard", "by_face/carved_relief"),
            ],
            extra_tags: &["cannon", "spout", "vent", "炮口", "吐水口", "排水口"],
        },
        HeroSpec {
            id: "crafter",
            name_zh: "合成器",
            metaphors: &[
                ("by_role/mechanical_industrial/gauge_panel", "steampunk_machine_box", "蒸汽朋克黄铜铸铁控制箱 / 精密工作台", "brass_iron_control_box", "micro|standard", "1x1..2x2"),
            ],
            face_tips: &[
                ("top", "crafter[orientation=north_up]", "九宫格精密铁艺制图台面", "precision_grid_workbench", "micro|standard", "by_face/metal_vent"),
            ],
            extra_tags: &["steampunk", "machine", "console", "control_box", "控制箱", "蒸汽机"],
        },
        HeroSpec {
            id: "beehive",
            name_zh: "蜂箱",
            metaphors: &[
                ("by_role/surface_face/wood_panel", "wood_louver_shutter", "横向木质百叶窗 / 复古暖气片 / 书柜抽屉（正面）+ 纯净浅橡木板（顶底/侧面）", "wood_louver_drawer_radiator", "micro|standard", "1x1..3x2"),
            ],
            face_tips: &[
                ("front", "beehive[facing=north]", "横向木百叶/抽屉格/通风口", "wood_slatted_drawer", "micro|standard", "by_face/wood_panel"),
                ("top", "beehive[facing=north]", "超平整横向橡木天花板/桌面", "smooth_oak_slats", "micro|standard|grand", "by_face/wood_panel"),
            ],
            extra_tags: &["louver", "drawer", "shutter", "radiator", "百叶窗", "抽屉", "木饰板"],
        },
        HeroSpec {
            id: "dried_kelp_block",
            name_zh: "干海带块",
            metaphors: &[
                ("by_role/surface_face/woven_mat", "rope_crate_tatami", "绳捆暗绿货箱 / 复古草编垫 / 码头货物包", "rope_tied_cargo_tatami", "micro|standard", "1x1..3x2"),
            ],
            face_tips: &[
                ("top", "dried_kelp_block", "草绳捆扎纹理（港口货箱/屋顶草捆神器）", "rope_strapped_bundle", "micro|standard", "by_face/woven_mat"),
            ],
            extra_tags: &["cargo", "crate", "tatami", "rope", "货箱", "草捆", "榻榻米"],
        },
        HeroSpec {
            id: "hay_block",
            name_zh: "干草块",
            metaphors: &[
                ("by_role/surface_face/woven_mat", "thatch_tatami", "茅草屋顶 / 红绳稻草捆 / 农舍榻榻米", "thatch_roof_straw_bale", "micro|standard|grand", "1x1..6x4"),
            ],
            face_tips: &[
                ("top", "hay_block[axis=y]", "无红绳纯金黄编织草席/茅草面", "pure_woven_straw_top", "micro|standard|grand", "by_face/woven_mat"),
            ],
            extra_tags: &["thatch", "straw", "tatami", "farm", "茅草顶", "草席", "干草"],
        },
        HeroSpec {
            id: "bamboo_mosaic",
            name_zh: "竹马赛克",
            metaphors: &[
                ("by_role/surface_face/woven_mat", "rattan_tatami_parquet", "竹编榻榻米 / 藤编家具面 / 东亚拼花木地板", "bamboo_rattan_tatami", "micro|standard|grand", "1x1..6x6"),
            ],
            face_tips: &[
                ("top", "bamboo_mosaic", "十字编织藤席/竹拼花地板", "woven_rattan_parquet", "micro|standard|grand", "by_face/woven_mat"),
            ],
            extra_tags: &["tatami", "rattan", "wicker", "japanese", "east_asian", "榻榻米", "藤编", "竹拼花"],
        },
        HeroSpec {
            id: "jukebox",
            name_zh: "唱片机",
            metaphors: &[
                ("by_role/furniture_prop/reading_desk", "vintage_cabinet_speaker", "复古实木音箱 / 留声机柜 / 雕花红木边柜", "vintage_speaker_mahogany_cabinet", "micro", "1x1"),
            ],
            face_tips: &[
                ("side", "jukebox", "暖红棕木框边柜/收音机立面", "warm_wood_cabinet_side", "micro|standard", "by_face/wood_panel"),
            ],
            extra_tags: &["speaker", "cabinet", "radio", "mahogany", "音箱", "木柜", "留声机"],
        },
        HeroSpec {
            id: "note_block",
            name_zh: "音符盒",
            metaphors: &[
                ("by_role/surface_face/wood_panel", "acoustic_wood_tile", "红木格子音响面 / 复古天花嵌板 / 地板拼花", "wood_acoustic_coffer", "micro|standard|grand", "1x1..4x4"),
            ],
            face_tips: &[
                ("top", "note_block", "精致暗红木嵌板（做书房吊顶/壁板极佳）", "dark_wood_coffer_tile", "micro|standard|grand", "by_face/wood_panel"),
            ],
            extra_tags: &["coffer", "speaker", "ceiling", "红木吊顶", "音响"],
        },
        HeroSpec {
            id: "lodestone",
            name_zh: "磁石",
            metaphors: &[
                ("by_role/surface_face/carved_relief", "carved_stone_capital", "精雕石柱头 / 广场中心罗盘地砖 / 祭坛底座", "carved_capital_medallion", "micro|standard|grand", "1x1..3x3"),
                ("by_role/structural/column_base", "carved_pedestal", "古典雕花石柱础", "carved_stone_pedestal", "standard", "1x1..2x2"),
            ],
            face_tips: &[
                ("top", "lodestone", "同心几何浮雕石砖（广场地面/柱头顶面神器）", "concentric_stone_medallion", "micro|standard|grand", "by_face/carved_relief"),
            ],
            extra_tags: &["capital", "medallion", "pedestal", "relief", "柱头", "浮雕砖", "柱础"],
        },
        HeroSpec {
            id: "spruce_trapdoor",
            name_zh: "云杉木活板门",
            metaphors: &[
                ("by_role/surface_face/wood_panel", "solid_shutter_planter", "实心木百叶窗扇 / 花箱围板 / 椅背扶手 / 柜门", "solid_wood_shutter_planter_wall", "micro|standard", "1x1..3x2"),
                ("by_role/furniture_prop/seat_surface", "chair_back_arm", "木椅靠背 / 沙发扶手", "chair_back_armrest", "micro", "1x1"),
            ],
            face_tips: &[],
            extra_tags: &["shutter", "planter", "chair", "cabinet", "百叶窗", "花箱", "椅背", "柜门"],
        },
        HeroSpec {
            id: "dark_oak_trapdoor",
            name_zh: "深色橡木活板门",
            metaphors: &[
                ("by_role/surface_face/wood_panel", "coffered_luxury_shutter", "法式巧克力方格护墙 / 豪华窗扇 / 古典椅背", "coffered_panel_shutter", "micro|standard", "1x1..3x2"),
            ],
            face_tips: &[],
            extra_tags: &["coffered", "shutter", "luxury", "baroque", "方格板", "窗扇", "雕花木门"],
        },
        HeroSpec {
            id: "birch_trapdoor",
            name_zh: "白桦木活板门",
            metaphors: &[
                ("by_role/surface_face/wood_panel", "shoji_paper_screen", "日式障子纸拉门 / 中式花窗隔断 / 现代灯箱罩", "shoji_screen_lamp_diffuser", "micro|standard", "1x1..3x2"),
            ],
            face_tips: &[],
            extra_tags: &["shoji", "japanese", "screen", "lamp_shade", "障子门", "屏风", "灯罩"],
        },
        HeroSpec {
            id: "oak_trapdoor",
            name_zh: "橡木活板门",
            metaphors: &[
                ("by_role/structural/railing_grille", "window_mullion_trellis", "木格花窗 / 爬藤花架 / 传统推窗", "wood_lattice_trellis", "micro|standard", "1x1..3x2"),
            ],
            face_tips: &[],
            extra_tags: &["lattice", "window", "trellis", "窗格", "花架"],
        },
        HeroSpec {
            id: "iron_trapdoor",
            name_zh: "铁活板门",
            metaphors: &[
                ("by_role/surface_face/metal_plate_vent", "metal_vent_hatch", "白色通风百叶 / 井盖 / 幕墙金属压条 / 现代桌面", "vent_grille_hatch_trim", "micro|standard|grand", "1x1..4x4"),
            ],
            face_tips: &[],
            extra_tags: &["vent", "hatch", "modern", "metal", "通风窗", "井盖", "金属板"],
        },
        HeroSpec {
            id: "oxidized_copper_trapdoor",
            name_zh: "氧化铜活板门",
            metaphors: &[
                ("by_role/structural/railing_grille", "verdigris_shutter_vent", "氧化青铜雕花窗扇 / 工业通风栅 / 哥特檐饰", "verdigris_shutter_grille", "micro|standard", "1x1..3x2"),
            ],
            face_tips: &[],
            extra_tags: &["verdigris", "copper", "shutter", "青铜窗扇", "通风栅"],
        },
        // --- CARVED RELIEF & CLASSICAL PILLARS ---
        HeroSpec {
            id: "chiseled_tuff",
            name_zh: "雕纹凝灰岩",
            metaphors: &[
                ("by_role/surface_face/carved_relief", "gothic_frieze_stone", "古典回纹腰线 / 哥特柱头 / 浮雕墙裙", "classical_frieze_capital", "standard|grand", "1x1..6x1"),
            ],
            face_tips: &[
                ("side", "chiseled_tuff", "精致螺旋回纹腰线雕饰", "spiral_frieze_relief", "standard|grand", "by_face/carved_relief"),
            ],
            extra_tags: &["frieze", "relief", "gothic", "capital", "回纹", "浮雕", "腰线"],
        },
        HeroSpec {
            id: "chiseled_tuff_bricks",
            name_zh: "雕纹凝灰岩砖",
            metaphors: &[
                ("by_role/surface_face/carved_relief", "ornate_keystone", "门拱拱心石 / 雕纹壁柱头", "arch_keystone_capital", "standard|grand", "1x1..3x1"),
            ],
            face_tips: &[],
            extra_tags: &["keystone", "relief", "gothic", "拱心石", "雕纹砖"],
        },
        HeroSpec {
            id: "chiseled_stone_bricks",
            name_zh: "雕纹石砖",
            metaphors: &[
                ("by_role/surface_face/carved_relief", "concentric_stone_relief", "同心方框柱头 / 欧式石雕徽章", "concentric_capital_relief", "standard|grand", "1x1..4x1"),
            ],
            face_tips: &[],
            extra_tags: &["relief", "capital", "medieval", "雕纹", "柱头"],
        },
        HeroSpec {
            id: "chiseled_deepslate",
            name_zh: "雕纹深板岩",
            metaphors: &[
                ("by_role/surface_face/carved_relief", "dark_gothic_relief", "暗黑哥特纹章砖 / 深色壁柱基座", "dark_gothic_crest", "standard|grand", "1x1..4x1"),
            ],
            face_tips: &[],
            extra_tags: &["gothic", "relief", "dark", "哥特", "深色雕纹"],
        },
        HeroSpec {
            id: "chiseled_quartz_block",
            name_zh: "雕纹石英块",
            metaphors: &[
                ("by_role/surface_face/carved_relief", "neoclassical_marble_frieze", "新古典纯白大理石浮雕 / 歌剧院柱头线脚", "neoclassical_marble_relief", "standard|grand", "1x1..6x1"),
            ],
            face_tips: &[],
            extra_tags: &["marble", "neoclassical", "opera", "frieze", "大理石浮雕", "歌剧院"],
        },
        HeroSpec {
            id: "quartz_pillar",
            name_zh: "石英柱",
            metaphors: &[
                ("by_role/structural/column_shaft", "fluted_classical_column", "古典凹槽大理石柱身（标准/宏大尺度主力柱）", "fluted_marble_column", "standard|grand", "1x3..3x12"),
            ],
            face_tips: &[
                ("side", "quartz_pillar[axis=y]", "经典竖向凹槽科林斯/多立克柱身", "fluted_column_shaft", "standard|grand", "by_face/carved_relief"),
            ],
            extra_tags: &["column", "fluted", "classical", "marble", "罗马柱", "凹槽柱", "大理石柱"],
        },
        HeroSpec {
            id: "polished_basalt",
            name_zh: "磨制玄武岩",
            metaphors: &[
                ("by_role/structural/column_shaft", "fluted_dark_column", "深色凹槽玄武岩柱 / 工业铸铁大柱 / 烟囱筒身", "dark_fluted_column_chimney", "standard|grand", "1x3..3x10"),
            ],
            face_tips: &[
                ("side", "polished_basalt[axis=y]", "深灰竖纹铸铁/玄武岩柱身", "dark_fluted_shaft", "standard|grand", "by_face/carved_relief"),
            ],
            extra_tags: &["column", "chimney", "industrial", "gothic", "玄武岩柱", "烟囱"],
        },
        // --- LIGHTING GLOBES ---
        HeroSpec {
            id: "ochre_froglight",
            name_zh: "赭黄蛙明灯",
            metaphors: &[
                ("by_role/lighting_heat/standing_lamp", "warm_frosted_lamp_globe", "暖黄磨砂灯罩 / 宫灯灯芯 / 复古路灯球", "warm_frosted_lantern_core", "micro|standard|grand", "1x1..2x2"),
            ],
            face_tips: &[],
            extra_tags: &["lamp", "warm", "globe", "palace_lantern", "宫灯", "暖灯罩"],
        },
        HeroSpec {
            id: "pearlescent_froglight",
            name_zh: "珠光蛙明灯",
            metaphors: &[
                ("by_role/lighting_heat/standing_lamp", "pearl_modern_lamp", "柔白珠光现代吊灯球 / 玻璃幕墙背光", "pearl_lamp_globe", "micro|standard|grand", "1x1..2x2"),
            ],
            face_tips: &[],
            extra_tags: &["lamp", "modern", "pearl", "柔白灯"],
        },
        HeroSpec {
            id: "sea_lantern",
            name_zh: "海晶灯",
            metaphors: &[
                ("by_role/lighting_heat/standing_lamp", "cool_modern_panel_light", "冷白现代吸顶灯 / 科幻发光面板", "modern_ceiling_panel_light", "micro|standard|grand", "1x1..3x3"),
            ],
            face_tips: &[],
            extra_tags: &["modern", "scifi", "ceiling_light", "吸顶灯", "面板灯"],
        },
        HeroSpec {
            id: "shroomlight",
            name_zh: "菌光体",
            metaphors: &[
                ("by_role/lighting_heat/hearth_glow", "amber_organic_glow", "琥珀暖光隐藏灯源（活板门/地毯遮罩后极柔和）", "amber_concealed_glow", "micro|standard|grand", "1x1..2x2"),
            ],
            face_tips: &[],
            extra_tags: &["amber", "warm", "backlight", "隐藏光源", "琥珀灯"],
        },
        HeroSpec {
            id: "moss_carpet",
            name_zh: "苔藓地毯",
            metaphors: &[
                ("by_role/nature_organic/foliage_moss", "roof_moss_cushion", "屋檐青苔 / 隐藏地面光源遮盖 / 盆栽表土", "eave_moss_light_cover", "micro|standard|grand", "1x1..4x4"),
            ],
            face_tips: &[],
            extra_tags: &["moss", "overgrowth", "hidden_light", "青苔", "藏灯"],
        },
    ]
}

fn infer_generic_roles(name: &str, arch: &str, emissive: bool) -> Vec<ScaledMetaphor> {
    let mut out = Vec::new();
    if emissive {
        out.push(ScaledMetaphor {
            role: "standing_lamp".to_string(),
            label_zh: "自发光建筑光源 / 灯体".to_string(),
            label_en: "emissive_light_source".to_string(),
            scale: "micro|standard|grand".to_string(),
            fits_span: "1x1..3x3".to_string(),
        });
    }
    match arch {
        "stair_step" => {
            out.push(ScaledMetaphor {
                role: "arch_trim".to_string(),
                label_zh: "拱券线脚 / 檐口牛腿 / 坡屋顶瓦面".to_string(),
                label_en: "arch_molding_corbel_roof".to_string(),
                scale: "micro|standard|grand".to_string(),
                fits_span: "1x1..5x5".to_string(),
            });
            out.push(ScaledMetaphor {
                role: "seat_surface".to_string(),
                label_zh: "室内长椅 / 沙发座体".to_string(),
                label_en: "bench_sofa_seat".to_string(),
                scale: "micro".to_string(),
                fits_span: "1x1..3x1".to_string(),
            });
        }
        "half_slab" => {
            out.push(ScaledMetaphor {
                role: "arch_trim".to_string(),
                label_zh: "薄挑檐 / 窗台板 / 缓坡顶".to_string(),
                label_en: "sill_eave_trim".to_string(),
                scale: "micro|standard|grand".to_string(),
                fits_span: "1x1..5x5".to_string(),
            });
            out.push(ScaledMetaphor {
                role: "table_top".to_string(),
                label_zh: "吧台台面 / 桌面 / 书架隔板".to_string(),
                label_en: "counter_shelf_slab".to_string(),
                scale: "micro|standard".to_string(),
                fits_span: "1x1..4x2".to_string(),
            });
        }
        "wall_post" => {
            out.push(ScaledMetaphor {
                role: "column_shaft".to_string(),
                label_zh: "细石柱 / 栏杆柱 / 窗框竖梃 / 烟囱管".to_string(),
                label_en: "slender_pillar_mullion_baluster".to_string(),
                scale: "micro|standard".to_string(),
                fits_span: "1x1..1x6".to_string(),
            });
            out.push(ScaledMetaphor {
                role: "railing_grille".to_string(),
                label_zh: "阳台矮墙 / 庭院护栏".to_string(),
                label_en: "balcony_parapet_railing".to_string(),
                scale: "micro|standard".to_string(),
                fits_span: "1x1..8x1".to_string(),
            });
        }
        "thin_panel" => {
            if name.ends_with("_trapdoor") {
                out.push(ScaledMetaphor {
                    role: "wood_panel".to_string(),
                    label_zh: "百叶窗扇 / 柜门 / 椅背 / 花箱围板".to_string(),
                    label_en: "shutter_cabinet_planter_panel".to_string(),
                    scale: "micro|standard".to_string(),
                    fits_span: "1x1..3x2".to_string(),
                });
            } else if name.ends_with("_fence_gate") {
                out.push(ScaledMetaphor {
                    role: "corbel_bracket".to_string(),
                    label_zh: "梁下木撑 / 屋檐横梁接头 / 椅扶手".to_string(),
                    label_en: "beam_brace_corbel_armrest".to_string(),
                    scale: "micro|standard".to_string(),
                    fits_span: "1x1..2x1".to_string(),
                });
            }
        }
        "grate_pane" => {
            out.push(ScaledMetaphor {
                role: "railing_grille".to_string(),
                label_zh: "薄玻璃窗 / 铁艺格栅 / 护栏".to_string(),
                label_en: "thin_window_grille".to_string(),
                scale: "micro|standard|grand".to_string(),
                fits_span: "1x1..4x4".to_string(),
            });
        }
        "thin_rod" => {
            out.push(ScaledMetaphor {
                role: "pipe_rod".to_string(),
                label_zh: "极细金属杆 / 吊链 / 天线 / 避雷针".to_string(),
                label_en: "slender_rod_chain_pipe".to_string(),
                scale: "micro|standard".to_string(),
                fits_span: "1x1..1x6".to_string(),
            });
        }
        "thin_mat" => {
            if name.ends_with("_carpet") {
                out.push(ScaledMetaphor {
                    role: "seat_surface".to_string(),
                    label_zh: "桌布 / 坐垫 / 地毯 / 藏灯盖板".to_string(),
                    label_en: "tablecloth_cushion_rug".to_string(),
                    scale: "micro|standard".to_string(),
                    fits_span: "1x1..4x4".to_string(),
                });
            } else if name.ends_with("_pressure_plate") {
                out.push(ScaledMetaphor {
                    role: "table_top".to_string(),
                    label_zh: "餐盘 / 桌面垫板 / 踏板 / 笔记本".to_string(),
                    label_en: "plate_mat_notebook".to_string(),
                    scale: "micro".to_string(),
                    fits_span: "1x1".to_string(),
                });
            } else if name.ends_with("_button") {
                out.push(ScaledMetaphor {
                    role: "valve_switch".to_string(),
                    label_zh: "铆钉 / 门把手 / 鹅卵石 / 梁头木钉".to_string(),
                    label_en: "rivet_knob_pebble_peg".to_string(),
                    scale: "micro|standard".to_string(),
                    fits_span: "1x1".to_string(),
                });
            }
        }
        "pillar_axis" => {
            out.push(ScaledMetaphor {
                role: "column_shaft".to_string(),
                label_zh: "标准/宏大尺度承重柱身与木构横梁".to_string(),
                label_en: "structural_column_beam".to_string(),
                scale: "standard|grand".to_string(),
                fits_span: "1x3..3x12".to_string(),
            });
        }
        _ => {
            if name.contains("chiseled") {
                out.push(ScaledMetaphor {
                    role: "carved_relief".to_string(),
                    label_zh: "雕纹石饰 / 柱头 / 腰线徽章".to_string(),
                    label_en: "carved_frieze_relief".to_string(),
                    scale: "standard|grand".to_string(),
                    fits_span: "1x1..4x1".to_string(),
                });
            } else if name.contains("leaves") || name.contains("moss") || name.contains("vine") || name.contains("azalea") {
                out.push(ScaledMetaphor {
                    role: "foliage_moss".to_string(),
                    label_zh: "灌木球 / 窗台绿植 / 爬藤植被".to_string(),
                    label_en: "shrub_foliage_overgrowth".to_string(),
                    scale: "micro|standard|grand".to_string(),
                    fits_span: "1x1..6x6".to_string(),
                });
            }
        }
    }

    out
}

/// Unconditional architectural envelope role classifier (`wall_cladding`, `roof_tile`, `floor_paving`, `window_glazing`)
/// plus 1.21.11 shelves/statues. Runs for ALL non-technical blocks regardless of HeroSpec/material-family hit!
fn apply_envelope_roles(
    name: &str,
    arch: &str,
    path_set: &mut BTreeSet<String>,
    metaphors: &mut Vec<ScaledMetaphor>,
) {
    let mut push_role = |role: &str, label_zh: &str, label_en: &str, scale: &str, fits_span: &str| {
        path_set.insert(role_to_tree_path(role).to_string());
        if !metaphors.iter().any(|m| m.role == role) {
            metaphors.push(ScaledMetaphor {
                role: role.to_string(),
                label_zh: label_zh.to_string(),
                label_en: label_en.to_string(),
                scale: scale.to_string(),
                fits_span: fits_span.to_string(),
            });
        }
    };

    if name.ends_with("_shelf") {
        push_role(
            "empty_shelf",
            "原生三格置物壁架 / 商铺展示货架",
            "native_3slot_display_shelf",
            "micro|standard",
            "1x1..4x2",
        );
    }
    if name.contains("copper_golem_statue") {
        push_role(
            "carved_relief",
            "蒸汽黄铜机偶雕像 / 壁龛装饰摆件",
            "copper_golem_figurine_statue",
            "micro|standard",
            "1x1",
        );
    }

    let is_full_cube_arch = matches!(
        arch,
        "full_cube_uniform" | "full_cube_layered" | "pillar_axis" | "full_cube_directional"
    );
    let is_glass = name == "glass"
        || name == "tinted_glass"
        || name == "glass_pane"
        || name.ends_with("_stained_glass")
        || name.ends_with("_stained_glass_pane")
        || name == "ice"
        || name == "packed_ice"
        || name == "blue_ice"
        || name.contains("copper_grate");
    if is_glass {
        push_role(
            "window_glazing",
            "采光玻璃 / 彩绘花窗 / 现代玻璃幕墙",
            "window_glazing_curtain_wall",
            "micro|standard|grand",
            "1x1..8x8",
        );
    }

    if is_full_cube_arch
        && !is_glass
        && !name.contains("leaves")
        && !name.contains("ore")
        && !name.contains("bed")
        && !name.contains("shulker")
        && !name.ends_with("_powder")
        && !name.contains("gravel")
        && !name.ends_with("sand")
    {
        let wall_mat = name.contains("stone")
            || name.contains("brick")
            || name.contains("deepslate")
            || name.contains("tuff")
            || name.contains("andesite")
            || name.contains("diorite")
            || name.contains("granite")
            || name.contains("quartz")
            || name.contains("calcite")
            || name.contains("terracotta")
            || name.contains("concrete")
            || name.contains("planks")
            || name.contains("wood")
            || name.contains("log")
            || name.contains("stem")
            || name.contains("prismarine")
            || name.contains("copper")
            || name.contains("purpur")
            || name.contains("basalt")
            || name.contains("nether")
            || name.contains("mud")
            || name.contains("wool")
            || name.contains("resin")
            || name.contains("cinnabar")
            || name.contains("sulfur")
            || name.contains("bone_block")
            || name.contains("obsidian");
        if wall_mat
            && !name.contains("torch")
            && !name.contains("lantern")
            && !name.contains("chest")
            && !name.contains("glowstone")
            && !name.contains("redstone_")
            && !name.contains("magma")
        {
            push_role(
                "wall_cladding",
                "建筑外墙主材 / 砌筑墙面与立面色带",
                "wall_cladding_masonry_envelope",
                "standard|grand",
                "2x2..24x16",
            );
        }
        let floor_mat = name.contains("planks")
            || name.contains("polished_")
            || name.contains("smooth_")
            || name.contains("bricks")
            || name.contains("tiles")
            || name.contains("terracotta")
            || name.contains("quartz")
            || name.contains("sandstone")
            || name.contains("cobblestone")
            || name.contains("andesite")
            || name.contains("diorite")
            || name.contains("granite")
            || name.contains("tuff")
            || name.contains("blackstone")
            || name.contains("mosaic")
            || name.contains("wool")
            || name.contains("concrete");
        if floor_mat && !name.contains("torch") && !name.contains("lantern") {
            push_role(
                "floor_paving",
                "室内地板 / 广场石板与庭院铺装",
                "floor_paving_plaza_decking",
                "micro|standard|grand",
                "2x2..32x32",
            );
        }
    }

    let roof_mat = name.contains("tile")
        || name.contains("brick")
        || name.contains("copper")
        || name.contains("prismarine")
        || name.contains("terracotta")
        || name.contains("planks")
        || name.contains("blackstone")
        || name.contains("deepslate")
        || name.contains("hay_block")
        || name.contains("bamboo_mosaic")
        || name.contains("nether")
        || name.contains("purpur")
        || name.contains("sandstone")
        || name.contains("quartz")
        || name.contains("wool")
        || name.contains("concrete")
        || name.contains("poplar");
    if roof_mat
        && (is_full_cube_arch || matches!(arch, "stair_step" | "half_slab"))
        && !name.ends_with("_powder")
        && !name.contains("ore")
        && !name.contains("torch")
        && !name.contains("lantern")
        && !name.contains("chest")
    {
        push_role(
            "roof_tile",
            "坡屋顶瓦材 / 檐口斜坡与穹顶表皮",
            "roof_tile_shingle_slope",
            "micro|standard|grand",
            "2x2..24x12",
        );
    }
}

/// Filter out non-buildable technical, infested, portal, or transient runtime blocks from Level-1 tree.
fn is_non_buildable_technical_block(name: &str) -> bool {
    matches!(
        name,
        "air"
            | "cave_air"
            | "void_air"
            | "barrier"
            | "structure_void"
            | "structure_block"
            | "jigsaw"
            | "light"
            | "command_block"
            | "chain_command_block"
            | "repeating_command_block"
            | "moving_piston"
            | "piston_head"
            | "bubble_column"
            | "frosted_ice"
            | "nether_portal"
            | "end_portal"
            | "end_gateway"
            | "test_block"
            | "test_instance_block"
            | "water_cauldron"
            | "lava_cauldron"
            | "powder_snow_cauldron"
            | "fire"
            | "soul_fire"
            | "redstone_wire"
            | "tripwire"
            | "bamboo_sapling"
            | "potted_cactus"
            | "bedrock"
            | "spawner"
            | "trial_spawner"
            | "vault"
            | "end_portal_frame"
            | "reinforced_deepslate"
    ) || name.starts_with("infested_")
        || name.ends_with("_candle_cake")
        || (name.starts_with("attached_") && name.ends_with("_stem"))
}

fn role_to_tree_path(role: &str) -> &'static str {
    match role {
        "wall_cladding" => "by_role/wall_cladding",
        "roof_tile" => "by_role/roof_tile",
        "floor_paving" => "by_role/floor_paving",
        "window_glazing" => "by_role/window_glazing",
        "column_base" | "column_capital" | "carved_pedestal" => "by_role/structural/column_base",
        "column_shaft" | "slender_brass_post" | "ivory_spindle" | "thin_iron_rod" | "fluted_classical_column" | "fluted_dark_column" => "by_role/structural/column_shaft",
        "corbel_bracket" | "gilded_bracket" => "by_role/structural/corbel_bracket",
        "arch_trim" | "wooden_bridge_slats" | "pergola_beam_roof" => "by_role/structural/arch_trim",
        "railing_grille" | "wrought_iron_grille" | "industrial_catwalk_grate" | "verdigris_grille" | "timber_truss_frame" | "window_mullion_trellis" | "verdigris_shutter_vent" => "by_role/structural/railing_grille",
        "shutter_louver" => "by_role/structural/shutter_louver",
        "roof_finial" | "delicate_finial" | "orb_finial" | "stone_finial_orb" | "copper_spire_finial" | "patina_spire_finial" | "ivory_spire" | "gothic_stone_spike" => "by_role/structural/roof_finial",
        "chimney_cap" | "terracotta_chimney_pot" => "by_role/structural/chimney_cap",
        "empty_shelf" | "empty_bookshelf" | "modular_bookshelf" => "by_role/surface_face/empty_shelf",
        "wood_panel" | "oak_cabinet_side" | "rustic_wood_panel" | "dark_framed_wainscot" | "birch_craft_panel" | "wood_louver_shutter" | "acoustic_wood_tile" | "solid_shutter_planter" | "coffered_luxury_shutter" | "shoji_paper_screen" => "by_role/surface_face/wood_panel",
        "metal_plate_vent" | "industrial_breaker_plate" | "dark_iron_counter" | "metal_vent_hatch" => "by_role/surface_face/metal_plate_vent",
        "parquet_tile" | "framed_stone_tile" | "banded_cobble_tile" | "wood_parquet_or_band" => "by_role/surface_face/parquet_tile",
        "woven_mat" | "rope_crate_tatami" | "thatch_tatami" | "rattan_tatami_parquet" => "by_role/surface_face/woven_mat",
        "carved_relief" | "carved_stone_capital" | "gothic_frieze_stone" | "ornate_keystone" | "concentric_stone_relief" | "dark_gothic_relief" | "neoclassical_marble_frieze" => "by_role/surface_face/carved_relief",
        "hanging_lamp" | "brass_lamp_bell" | "floating_orb_lamp" | "medieval_lantern" | "cyan_magic_lantern" => "by_role/lighting_heat/hanging_lamp",
        "standing_lamp" | "modern_tube_lamp" | "table_lantern" | "taper_candle" | "warm_frosted_lamp_globe" | "pearl_modern_lamp" | "cool_modern_panel_light" => "by_role/lighting_heat/standing_lamp",
        "hearth_glow" | "brazier_bowl" | "fireplace_logs" | "amber_organic_glow" => "by_role/lighting_heat/hearth_glow",
        "seat_surface" | "ornate_chair_arm" | "low_bench_cushion" | "chair_back_arm" => "by_role/furniture_prop/seat_surface",
        "table_top" | "solar_glass_counter" | "bamboo_frame_table" | "hearth_oven" | "rustic_stove" | "pedestal_table_top" => "by_role/furniture_prop/table_top",
        "container_basin" | "sink_basin" | "basin_sink" | "planter_pot" | "mug_planter" | "ceramic_vase" | "wooden_planter_barrel" | "tavern_cask" | "small_stone_urn" => "by_role/furniture_prop/container_basin",
        "reading_desk" | "reading_stand" | "alchemy_coffee_set" | "drafting_map_table" | "vintage_cabinet_speaker" => "by_role/furniture_prop/reading_desk",
        "wheel_pulley" | "sawblade_machinery" => "by_role/mechanical_industrial/wheel_pulley",
        "pipe_rod" | "pipe_flange" | "pipe_reducer" | "copper_pipe" | "verdigris_pipe" | "hanging_chain_cable" | "thin_iron_pole" => "by_role/mechanical_industrial/pipe_rod",
        "valve_switch" | "faucet_handle_valve" | "wall_faucet_hook" => "by_role/mechanical_industrial/valve_switch",
        "gauge_panel" | "sensor_console_face" | "cannon_pipe_port" | "steampunk_machine_box" => "by_role/mechanical_industrial/gauge_panel",
        "foliage_moss" | "roof_moss_cushion" => "by_role/nature_organic/foliage_moss",
        "crystal_spike" | "magic_crystal_accent" | "icicle_stalactite_spike" => "by_role/nature_organic/crystal_spike",
        _ => "by_role/structural/arch_trim",
    }
}

/// Strip `waxed_` and copper oxidation prefixes (`exposed_` / `weathered_` / `oxidized_`)
/// to map any copper variant onto its canonical base hero/family name.
fn canonical_copper_base(raw_name: &str) -> (String, bool, Option<&'static str>) {
    let (no_wax, waxed) = match raw_name.strip_prefix("waxed_") {
        Some(rest) => (rest, true),
        None => (raw_name, false),
    };
    let (base, ox) = if let Some(r) = no_wax.strip_prefix("oxidized_") {
        (r, Some("oxidized"))
    } else if let Some(r) = no_wax.strip_prefix("weathered_") {
        (r, Some("weathered"))
    } else if let Some(r) = no_wax.strip_prefix("exposed_") {
        (r, Some("exposed"))
    } else {
        (no_wax, None)
    };
    (base.to_string(), waxed, ox)
}

/// Apply Material-Family Auto-Inheritance fallbacks (Item 3):
/// 1. Waxed/oxidized copper variants inherit their base copper hero affordances.
/// 2. All 16 `*_glazed_terracotta` inherit 4-tile rotational parquet & carved relief tips.
/// 3. All 16 `*_stained_glass` & `*_stained_glass_pane` inherit recessed glazing / rose-window tips.
/// 4. All 12 vanilla wood families inherit trapdoor, stripped log/stem, and hanging sign tips.
fn apply_material_family_fallbacks(
    raw_name: &str,
    heroes: &HashMap<&'static str, HeroSpec>,
    path_set: &mut BTreeSet<String>,
    metaphors: &mut Vec<ScaledMetaphor>,
    face_tips: &mut Vec<ExposedFaceTip>,
    tags: &mut Vec<String>,
    name_zh: &mut String,
) -> bool {
    let mut matched_family = false;

    // 1. Copper Family Inheritance (strip `waxed_` + oxidation prefix)
    let (c_base, is_waxed, ox_stage) = canonical_copper_base(raw_name);
    if is_waxed || ox_stage.is_some() {
        let hero_opt = heroes
            .get(c_base.as_str())
            .or_else(|| {
                if c_base == "copper_trapdoor" {
                    heroes.get("oxidized_copper_trapdoor")
                } else if c_base == "copper_grate" {
                    heroes.get("copper_grate")
                } else if c_base == "lightning_rod" {
                    heroes.get("lightning_rod")
                } else {
                    None
                }
            });
        if let Some(hero) = hero_opt {
            matched_family = true;
            let prefix_zh = match ox_stage {
                Some("oxidized") => "氧化",
                Some("weathered") => "风化",
                Some("exposed") => "斑驳",
                _ => "",
            };
            let wax_zh = if is_waxed { "涂蜡" } else { "" };
            let clean_hero_zh = hero.name_zh.strip_prefix("氧化").unwrap_or(hero.name_zh);
            *name_zh = format!("{}{}{}", wax_zh, prefix_zh, clean_hero_zh);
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
                let adapted_state = st.replacen(hero.id, raw_name, 1);
                face_tips.push(ExposedFaceTip {
                    face: fc.to_string(),
                    state: adapted_state,
                    metaphor_zh: mzh.to_string(),
                    metaphor_en: men.to_string(),
                    fits_scale: fsc.to_string(),
                });
            }
            for &tg in hero.extra_tags {
                tags.push(tg.to_string());
            }
            if is_waxed {
                tags.push("waxed".to_string());
            }
            if let Some(ox) = ox_stage {
                tags.push(ox.to_string());
                if ox == "oxidized" || ox == "weathered" {
                    tags.push("verdigris".to_string());
                    tags.push("青铜".to_string());
                }
            }
        } else if c_base.contains("copper_door")
            || c_base.contains("copper_bars")
            || c_base.contains("copper_chain")
            || c_base.contains("copper_lantern")
        {
            matched_family = true;
            tags.push("copper".to_string());
            tags.push("steampunk".to_string());
            if c_base.contains("copper_bars") {
                path_set.insert("by_role/structural/railing_grille".to_string());
                metaphors.push(ScaledMetaphor {
                    role: "railing_grille".to_string(),
                    label_zh: "铜制铁艺窗格 / 蒸汽管道护栏".to_string(),
                    label_en: "copper_wrought_grille_railing".to_string(),
                    scale: "micro|standard".to_string(),
                    fits_span: "1x1..3x3".to_string(),
                });
            } else if c_base.contains("copper_chain") {
                path_set.insert("by_role/mechanical_industrial/pipe_rod".to_string());
                metaphors.push(ScaledMetaphor {
                    role: "pipe_rod".to_string(),
                    label_zh: "铜链吊索 / 蒸汽吊灯拉杆".to_string(),
                    label_en: "copper_hanging_chain_cable".to_string(),
                    scale: "micro|standard".to_string(),
                    fits_span: "1x1..1x6".to_string(),
                });
            } else if c_base.contains("copper_lantern") {
                path_set.insert("by_role/lighting_heat/hanging_lamp".to_string());
                metaphors.push(ScaledMetaphor {
                    role: "hanging_lamp".to_string(),
                    label_zh: "铜制复古提灯 / 蒸汽朋克路灯灯头".to_string(),
                    label_en: "copper_vintage_lantern".to_string(),
                    scale: "micro|standard".to_string(),
                    fits_span: "1x1".to_string(),
                });
            } else if c_base.contains("copper_door") {
                path_set.insert("by_role/surface_face/metal_plate_vent".to_string());
                metaphors.push(ScaledMetaphor {
                    role: "metal_plate_vent".to_string(),
                    label_zh: "铜制工业舱门 / 蒸汽朋克玻璃格门".to_string(),
                    label_en: "copper_industrial_hatch_door".to_string(),
                    scale: "micro|standard".to_string(),
                    fits_span: "1x2".to_string(),
                });
            }
        }
    }

    // 2. 16-Color `*_glazed_terracotta` Family (4-tile rotational mandala floor & carved relief!)
    if raw_name.ends_with("_glazed_terracotta") {
        matched_family = true;
        let col = raw_name.strip_suffix("_glazed_terracotta").unwrap_or("colored");
        path_set.insert("by_role/surface_face/parquet_tile".to_string());
        path_set.insert("by_role/surface_face/carved_relief".to_string());
        path_set.insert("by_face/parquet_tile".to_string());
        path_set.insert("by_face/carved_relief".to_string());
        metaphors.push(ScaledMetaphor {
            role: "parquet_tile".to_string(),
            label_zh: "4格旋转对称拼花地砖 / 拜占庭彩色釉面壁饰".to_string(),
            label_en: "4tile_rotational_parquet_mandala".to_string(),
            scale: "standard|grand".to_string(),
            fits_span: "2x2..6x6".to_string(),
        });
        metaphors.push(ScaledMetaphor {
            role: "carved_relief".to_string(),
            label_zh: "彩色琉璃浮雕腰线 / 异域风情门楣雕饰".to_string(),
            label_en: "glazed_ceramic_relief_frieze".to_string(),
            scale: "micro|standard".to_string(),
            fits_span: "1x1..3x1".to_string(),
        });
        face_tips.push(ExposedFaceTip {
            face: "top".to_string(),
            state: format!("{}[facing=north]", raw_name),
            metaphor_zh: "4块按 N/E/S/W 围绕中心旋转拼接形成华丽对称花砖地毯！".to_string(),
            metaphor_en: "rotational_4tile_symmetrical_floor_medallion".to_string(),
            fits_scale: "standard|grand".to_string(),
        });
        tags.extend([
            col.to_string(),
            "glazed_terracotta".to_string(),
            "parquet".to_string(),
            "tile".to_string(),
            "mosaic".to_string(),
            "byzantine".to_string(),
            "拼花地砖".to_string(),
            "釉面陶瓦".to_string(),
            "浮雕".to_string(),
        ]);
    }

    // 3. 16-Color `*_stained_glass` & `*_stained_glass_pane` Family
    if raw_name.ends_with("_stained_glass") || raw_name.ends_with("_stained_glass_pane") {
        matched_family = true;
        let is_pane = raw_name.ends_with("_pane");
        let col = raw_name
            .strip_suffix("_stained_glass_pane")
            .or_else(|| raw_name.strip_suffix("_stained_glass"))
            .unwrap_or("colored");
        path_set.insert("by_role/structural/railing_grille".to_string());
        if is_pane {
            metaphors.push(ScaledMetaphor {
                role: "railing_grille".to_string(),
                label_zh: "内退彩绘玻璃窗 / 哥特玫瑰窗薄片 / 现代玻璃护栏".to_string(),
                label_en: "recessed_stained_glass_lancet_balustrade".to_string(),
                scale: "micro|standard|grand".to_string(),
                fits_span: "1x1..5x7".to_string(),
            });
            face_tips.push(ExposedFaceTip {
                face: "front".to_string(),
                state: raw_name.to_string(),
                metaphor_zh: "比外墙内退 0.5 格形成天然窗洞进深阴影，混搭双色可拼哥特彩绘花窗！".to_string(),
                metaphor_en: "half_block_recessed_stained_window_depth".to_string(),
                fits_scale: "micro|standard|grand".to_string(),
            });
        } else {
            metaphors.push(ScaledMetaphor {
                role: "standing_lamp".to_string(),
                label_zh: "背光彩绘幕墙 / 彩色雾化采光天窗 / 奇幻光幕".to_string(),
                label_en: "backlit_stained_curtain_wall_skylight".to_string(),
                scale: "standard|grand".to_string(),
                fits_span: "1x1..8x8".to_string(),
            });
            face_tips.push(ExposedFaceTip {
                face: "front".to_string(),
                state: raw_name.to_string(),
                metaphor_zh: "多层叠放可制造彩色景深渐变雾效，背后藏灯可作彩色发光灯箱！".to_string(),
                metaphor_en: "layered_fog_or_backlit_stained_lightbox".to_string(),
                fits_scale: "standard|grand".to_string(),
            });
        }
        tags.extend([
            col.to_string(),
            "stained_glass".to_string(),
            "window".to_string(),
            "rose_window".to_string(),
            "lancet".to_string(),
            "彩绘玻璃".to_string(),
            "花窗".to_string(),
        ]);
    }

    // 4. All 12 Vanilla Wood Families: trapdoors, stripped logs/woods/stems, and hanging signs!
    const WOOD_FAMILIES: &[(&str, &str)] = &[
        ("oak", "橡木"),
        ("spruce", "云杉"),
        ("birch", "白桦"),
        ("jungle", "丛林木"),
        ("acacia", "金合欢"),
        ("dark_oak", "深色橡木"),
        ("mangrove", "红树木"),
        ("cherry", "樱花木"),
        ("bamboo", "竹木"),
        ("crimson", "绯红菌木"),
        ("warped", "诡异菌木"),
        ("pale_oak", "苍白橡木"),
    ];
    for &(wkey, wzh) in WOOD_FAMILIES {
        if raw_name == format!("{}_trapdoor", wkey) && !heroes.contains_key(raw_name) {
            matched_family = true;
            *name_zh = format!("{}活板门", wzh);
            path_set.insert("by_role/surface_face/wood_panel".to_string());
            path_set.insert("by_role/furniture_prop/seat_surface".to_string());
            path_set.insert("by_face/wood_panel".to_string());
            metaphors.push(ScaledMetaphor {
                role: "wood_panel".to_string(),
                label_zh: format!("{}百叶窗扇 / 花箱围板 / 护墙柜门 / 椅背扶手", wzh),
                label_en: format!("{}_shutter_planter_cabinet_chairback", wkey),
                scale: "micro|standard".to_string(),
                fits_span: "1x1..3x2".to_string(),
            });
            face_tips.push(ExposedFaceTip {
                face: "front".to_string(),
                state: format!("{}[facing=north,open=true]", raw_name),
                metaphor_zh: format!("竖起作 0.19 格超薄{}窗扇/护墙木板/书架侧板！", wzh),
                metaphor_en: format!("vertical_thin_{}_shutter_or_panel", wkey),
                fits_scale: "micro|standard".to_string(),
            });
            tags.extend([
                wkey.to_string(),
                wzh.to_string(),
                "shutter".to_string(),
                "cabinet".to_string(),
                "wood_panel".to_string(),
                "百叶窗".to_string(),
                "花箱".to_string(),
                "椅背".to_string(),
            ]);
            break;
        }
        if raw_name == format!("stripped_{}_log", wkey)
            || raw_name == format!("stripped_{}_wood", wkey)
            || raw_name == format!("stripped_{}_stem", wkey)
            || raw_name == format!("stripped_{}_hyphae", wkey)
            || (wkey == "bamboo" && raw_name == "stripped_bamboo_block")
        {
            matched_family = true;
            *name_zh = format!("去皮{}原木", wzh);
            path_set.insert("by_role/structural/column_shaft".to_string());
            path_set.insert("by_role/surface_face/wood_panel".to_string());
            path_set.insert("by_face/wood_panel".to_string());
            metaphors.push(ScaledMetaphor {
                role: "column_shaft".to_string(),
                label_zh: format!("{}去皮木构承重梁柱 / 半木结构框架", wzh),
                label_en: format!("stripped_{}_timber_framing_beam", wkey),
                scale: "micro|standard|grand".to_string(),
                fits_span: "1x1..1x8".to_string(),
            });
            face_tips.push(ExposedFaceTip {
                face: "side".to_string(),
                state: format!("{}[axis=y]", raw_name),
                metaphor_zh: format!("无缝细腻去皮{}直纹墙面/横梁/现代护墙板（比木板更顺滑无接缝）！", wzh),
                metaphor_en: format!("smooth_barkless_{}_timber_beam_paneling", wkey),
                fits_scale: "micro|standard|grand".to_string(),
            });
            tags.extend([
                wkey.to_string(),
                wzh.to_string(),
                "stripped_log".to_string(),
                "timber".to_string(),
                "beam".to_string(),
                "木构".to_string(),
                "梁柱".to_string(),
                "去皮原木".to_string(),
            ]);
            break;
        }
        if raw_name == format!("{}_hanging_sign", wkey) || raw_name == format!("{}_wall_hanging_sign", wkey) {
            matched_family = true;
            *name_zh = format!("{}悬挂告示牌", wzh);
            path_set.insert("by_role/surface_face/wood_panel".to_string());
            path_set.insert("by_role/structural/corbel_bracket".to_string());
            path_set.insert("by_face/wood_panel".to_string());
            metaphors.push(ScaledMetaphor {
                role: "wood_panel".to_string(),
                label_zh: format!("{}商铺悬挑招牌 / 檐下垂挂木牌 / 超薄隔断帘片", wzh),
                label_en: format!("{}_shop_hanging_signboard_valance", wkey),
                scale: "micro|standard".to_string(),
                fits_span: "1x1..2x1".to_string(),
            });
            face_tips.push(ExposedFaceTip {
                face: "front".to_string(),
                state: raw_name.to_string(),
                metaphor_zh: format!("双铁链垂吊{}极薄木牌：作酒馆招牌、屋檐垂帘、中式牌匾或灯笼翼片！", wzh),
                metaphor_en: format!("chain_hung_thin_{}_signboard_valance", wkey),
                fits_scale: "micro|standard".to_string(),
            });
            tags.extend([
                wkey.to_string(),
                wzh.to_string(),
                "hanging_sign".to_string(),
                "sign".to_string(),
                "shop".to_string(),
                "plaque".to_string(),
                "招牌".to_string(),
                "牌匾".to_string(),
                "悬挂告示牌".to_string(),
            ]);
            break;
        }
    }

    matched_family
}

fn parse_patches_into(raw: &str, source_label: &str, map: &mut HashMap<String, ExternalAffordancePatch>) {
    let root: Value = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(err) => {
            eprintln!(
                "[ouranos][affordance] warning: failed to parse top-level JSON in {}: {}",
                source_label, err
            );
            return;
        }
    };
    let arr_opt = root
        .get("entries")
        .and_then(|v| v.as_array())
        .or_else(|| root.as_array());
    let Some(items) = arr_opt else {
        eprintln!(
            "[ouranos][affordance] warning: expected 'entries' array in {}",
            source_label
        );
        return;
    };
    for (idx_item, item) in items.iter().enumerate() {
        match serde_json::from_value::<ExternalAffordancePatch>(item.clone()) {
            Ok(mut patch) => {
                let id_clean = patch.id.trim().to_lowercase();
                if id_clean.is_empty() {
                    continue;
                }
                let norm_id = if id_clean.contains(':') {
                    id_clean
                } else {
                    format!("minecraft:{}", id_clean)
                };
                patch.id = norm_id.clone();
                map.insert(norm_id, patch);
            }
            Err(err) => {
                eprintln!(
                    "[ouranos][affordance] warning: skipping malformed entry #{} in {}: {}",
                    idx_item, source_label, err
                );
            }
        }
    }
}

fn external_patches_stamp(assets_dir: &Path, library_dir: &Path) -> u64 {
    let p0 = assets_dir.join("block_affordances.json");
    let p1 = library_dir.join("custom_affordances.json");
    file_mtime_stamp(&p0) ^ file_mtime_stamp(&p1).rotate_left(7)
}

/// Per-entry tolerant external affordance patch loader:
/// 1) Baked-in `include_str!("../assets/block_affordances.json")` (guaranteed even without external assets/)
/// 2) Hot-override from `<assets_dir>/block_affordances.json`
/// 3) User/corpus override from `<library_dir>/custom_affordances.json`
fn load_external_patches(assets_dir: &Path, library_dir: &Path) -> (HashMap<String, ExternalAffordancePatch>, u64) {
    let mut map = HashMap::new();
    parse_patches_into(EMBEDDED_BLOCK_AFFORDANCES_JSON, "embedded:block_affordances.json", &mut map);
    let paths = [
        assets_dir.join("block_affordances.json"),
        library_dir.join("custom_affordances.json"),
    ];
    for p in &paths {
        if let Ok(raw) = fs::read_to_string(p) {
            parse_patches_into(&raw, &p.display().to_string(), &mut map);
        }
    }
    (map, external_patches_stamp(assets_dir, library_dir))
}

/// Build (or return cached) unified Level-1 Visual Affordance Index over ALL vanilla + loaded mod blocks.
pub fn get_or_build_index(
    mods: &ModRegistry,
    assets_dir: &Path,
    library_dir: &Path,
) -> AffordanceIndex {
    let stamp = external_patches_stamp(assets_dir, library_dir);
    let cell = CACHED_INDEX.get_or_init(|| RwLock::new(None));
    if let Ok(g) = cell.read() {
        if let Some(ref idx) = *g {
            if idx.atlas_version == mods.atlas_version && idx.custom_stamp == stamp {
                return idx.clone();
            }
        }
    }

    let (ext_patches, ext_stamp) = load_external_patches(assets_dir, library_dir);
    let heroes: HashMap<&'static str, HeroSpec> = hero_specs().into_iter().map(|h| (h.id, h)).collect();

    let mut entries: Vec<AffordanceEntry> = Vec::with_capacity(1200);
    let mut by_id: HashMap<String, usize> = HashMap::new();

    // 1. All Vanilla Blocks from UNION of `base_meta_json["blocks"]` AND `base_meta_json["valid_blocks"]` (~1,165+ blocks!)
    let mut all_vanilla_names: BTreeSet<String> = BTreeSet::new();
    let blocks_map = mods.base_meta_json.get("blocks").and_then(|v| v.as_object());
    if let Some(bm) = blocks_map {
        for k in bm.keys() {
            all_vanilla_names.insert(k.clone());
        }
    }
    if let Some(vb) = mods.base_meta_json.get("valid_blocks").and_then(|v| v.as_array()) {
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
        "poplar_log", "stripped_poplar_log", "poplar_planks", "poplar_stairs", "poplar_slab",
        "poplar_fence", "poplar_fence_gate", "poplar_trapdoor", "poplar_door",
        "poplar_shelf", "poplar_hanging_sign", "poplar_leaves",
        "red_poplar_leaves", "orange_poplar_leaves", "yellow_poplar_leaves",
        "cinnabar_block", "polished_cinnabar", "chiseled_cinnabar",
        "cinnabar_bricks", "cinnabar_brick_stairs", "cinnabar_brick_slab", "cinnabar_brick_wall",
        "sulfur_block", "sulfur_crystal",
        "white_wool_stairs", "white_wool_slab", "red_wool_stairs", "red_wool_slab",
        "white_concrete_stairs", "white_concrete_slab", "gray_concrete_stairs", "gray_concrete_slab",
        "black_concrete_stairs", "black_concrete_slab",
        "golden_dandelion", "straw_bed", "cushion", "shelf_mushroom", "red_shrub",
    ] {
        all_vanilla_names.insert((*mc263).to_string());
    }

    for raw_name in &all_vanilla_names {
        if is_non_buildable_technical_block(raw_name) {
            continue;
        }
        let bval_opt = blocks_map.and_then(|bm| bm.get(raw_name));
        let (top_idx, side_idx, bot_idx, transparent, emissive, rgb, has_tile_meta) = if let Some(bval) = bval_opt {
            let ti = bval.get("top").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let si = bval.get("side").and_then(|v| v.as_u64()).unwrap_or(ti as u64) as usize;
            let bi = bval.get("bottom").and_then(|v| v.as_u64()).unwrap_or(ti as u64) as usize;
            let tr = bval.get("transparent").and_then(|v| v.as_bool()).unwrap_or(false);
            let em = bval.get("emissive").and_then(|v| v.as_bool()).unwrap_or(false);
            let rgb = bval
                .get("rgb")
                .and_then(|v| v.as_array())
                .filter(|a| a.len() >= 3)
                .map(|a| [
                    a[0].as_u64().unwrap_or(128) as u8,
                    a[1].as_u64().unwrap_or(128) as u8,
                    a[2].as_u64().unwrap_or(128) as u8,
                ])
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
            } else if raw_name.contains("loom") || raw_name.contains("lectern") || raw_name.contains("bookshelf") || raw_name.contains("beehive") || raw_name.contains("fletching") || raw_name.contains("oak") || raw_name.contains("composter") {
                [158, 122, 78]
            } else if raw_name.contains("barrel") || raw_name.contains("cartography") || raw_name.contains("spruce") || raw_name.contains("dark_oak") || raw_name.contains("jukebox") || raw_name.contains("note_block") {
                [112, 82, 54]
            } else if raw_name.contains("decorated_pot") || raw_name.contains("terracotta") || raw_name.contains("brick") {
                [154, 92, 74]
            } else if raw_name.contains("cauldron") || raw_name.contains("hopper") || raw_name.contains("blast_furnace") || raw_name.contains("smithing") || raw_name.contains("anvil") || raw_name.contains("deepslate") || raw_name.contains("blackstone") {
                [76, 78, 84]
            } else if raw_name.contains("grindstone") || raw_name.contains("smoker") || raw_name.contains("stonecutter") || raw_name.contains("crafter") || raw_name.contains("observer") || raw_name.contains("dispenser") || raw_name.contains("dropper") || raw_name.contains("piston") || raw_name.contains("furnace") {
                [136, 134, 130]
            } else if raw_name.contains("kelp") || raw_name.contains("moss") || raw_name.contains("leaves") || raw_name.contains("azalea") {
                [86, 126, 56]
            } else {
                [142, 140, 138]
            };
            let em = raw_name.contains("lantern") || raw_name.contains("campfire") || raw_name.contains("torch") || raw_name.contains("glow") || raw_name.contains("candle") || raw_name.contains("beacon");
            let tr = raw_name.contains("glass") || raw_name.contains("bars") || raw_name.contains("grate") || raw_name.contains("leaves") || raw_name.contains("vine") || raw_name.contains("rail");
            (0usize, 0usize, 0usize, tr, em, rgb, false)
        };

        let distinct_faces = if has_tile_meta {
            top_idx != side_idx || top_idx != bot_idx || side_idx != bot_idx
        } else {
            matches!(
                raw_name.as_str(),
                "loom" | "barrel" | "blast_furnace" | "smoker" | "furnace" | "smithing_table" | "cartography_table"
                | "fletching_table" | "piston" | "sticky_piston" | "observer" | "dispenser" | "dropper" | "crafter"
                | "beehive" | "bee_nest" | "chiseled_bookshelf" | "jukebox" | "daylight_detector" | "lectern"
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

        let rf = [rgb[0] as f32 / 255.0, rgb[1] as f32 / 255.0, rgb[2] as f32 / 255.0];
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
        let mut tags: Vec<String> = vec![raw_name.to_string(), shape_hint.to_string(), arch.to_string()];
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
            if let Some(ref nz) = patch.name_zh {
                if !nz.trim().is_empty() {
                    name_zh = nz.clone();
                }
            }
            if let Some(ref sa) = patch.shape_archetype {
                let sa_trim = sa.trim();
                if !sa_trim.is_empty() && sa_trim != final_arch {
                    path_set.retain(|p| !p.starts_with("by_shape/"));
                    final_arch = sa_trim.to_string();
                    path_set.insert(shape_archetype_tree_path(&final_arch).to_string());
                    final_non_full = !matches!(
                        final_arch.as_str(),
                        "full_cube_uniform" | "full_cube_layered" | "full_cube_directional" | "pillar_axis"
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
                } else if !metaphors.iter().any(|em| em.role == m.role && em.label_zh == m.label_zh) {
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
        let (t_paths, terrain_tags) = classify_terrain_paths(raw_name, &final_arch, transparent, has_gravity);
        for tp in t_paths {
            path_set.insert(tp.to_string());
        }
        let (c_paths, cultural_signifiers) = classify_culture_paths(raw_name, rgb, luma.max(side_luma));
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
        let distinct_faces = mb.top_tile != mb.side_tile || mb.top_tile != mb.bottom_tile || mb.side_tile != mb.bottom_tile;
        let (top_hex, _, _, top_pat, _) = analyze_tile_rgba(mods.tiles.get(mb.top_tile as usize), mb.rgb);
        let (side_hex, _, roughness, side_pat, opaque_frac) =
            analyze_tile_rgba(mods.tiles.get(mb.side_tile as usize), mb.rgb);
        let (bot_hex, _, _, bot_pat, _) = analyze_tile_rgba(mods.tiles.get(mb.bottom_tile as usize), mb.rgb);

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
        let bbox = [round05(raw_bbox[0]), round05(raw_bbox[1]), round05(raw_bbox[2])];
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

        let rf = [mb.rgb[0] as f32 / 255.0, mb.rgb[1] as f32 / 255.0, mb.rgb[2] as f32 / 255.0];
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
        let mod_hay = format!("{} {} {}", id_low, mb.display_name_en.to_lowercase(), mb.display_name_zh.to_lowercase());
        if mod_hay.contains("chair") || mod_hay.contains("sofa") || mod_hay.contains("bench") || mod_hay.contains("stool") || mod_hay.contains("seat") || mod_hay.contains("椅") || mod_hay.contains("凳") || mod_hay.contains("沙发") {
            path_set.insert("by_role/furniture_prop/seat_surface".to_string());
        }
        if mod_hay.contains("table") || mod_hay.contains("desk") || mod_hay.contains("counter") || mod_hay.contains("桌") || mod_hay.contains("吧台") || mod_hay.contains("台面") {
            path_set.insert("by_role/furniture_prop/table_top".to_string());
        }
        if mod_hay.contains("lamp") || mod_hay.contains("lantern") || mod_hay.contains("chandelier") || mod_hay.contains("sconce") || mod_hay.contains("candle") || mod_hay.contains("hearth") || mod_hay.contains("brazier") || mod_hay.contains("灯") || mod_hay.contains("烛") || mod_hay.contains("火盆") || mb.emissive {
            if mod_hay.contains("hearth") || mod_hay.contains("brazier") || mod_hay.contains("fire") || mod_hay.contains("stove") || mod_hay.contains("火盆") || mod_hay.contains("炉") {
                path_set.insert("by_role/lighting_heat/hearth_glow".to_string());
            } else if mod_hay.contains("floor") || mod_hay.contains("post") || mod_hay.contains("street") || mod_hay.contains("standing") || mod_hay.contains("candle") || mod_hay.contains("台灯") || mod_hay.contains("路灯") || mod_hay.contains("石灯") {
                path_set.insert("by_role/lighting_heat/standing_lamp".to_string());
            } else {
                path_set.insert("by_role/lighting_heat/hanging_lamp".to_string());
            }
        }
        if mod_hay.contains("crate") || mod_hay.contains("barrel") || mod_hay.contains("chest") || mod_hay.contains("pot") || mod_hay.contains("tub") || mod_hay.contains("sink") || mod_hay.contains("basin") || mod_hay.contains("桶") || mod_hay.contains("箱") || mod_hay.contains("盆") || mod_hay.contains("罐") {
            path_set.insert("by_role/furniture_prop/container_basin".to_string());
        }
        if mod_hay.contains("lectern") || mod_hay.contains("altar") || mod_hay.contains("easel") || mod_hay.contains("讲台") || mod_hay.contains("祭坛") || mod_hay.contains("书案") {
            path_set.insert("by_role/furniture_prop/reading_desk".to_string());
        }
        if mod_hay.contains("chimney") || mod_hay.contains("flue") || mod_hay.contains("烟囱") {
            path_set.insert("by_role/structural/chimney_cap".to_string());
        }
        if mod_hay.contains("finial") || mod_hay.contains("spire") || mod_hay.contains("weathervane") || mod_hay.contains("宝顶") || mod_hay.contains("塔尖") || mod_hay.contains("脊兽") {
            path_set.insert("by_role/structural/roof_finial".to_string());
        }
        if mod_hay.contains("floor") || mod_hay.contains("paving") || mod_hay.contains("rug") || mod_hay.contains("carpet") || mod_hay.contains("tatami") || mod_hay.contains("地板") || mod_hay.contains("地毯") || mod_hay.contains("榻榻米") || mod_hay.contains("铺装") {
            path_set.insert("by_role/floor_paving".to_string());
        }
        if mod_hay.contains("gear") || mod_hay.contains("cog") || mod_hay.contains("wheel") || mod_hay.contains("pulley") || mod_hay.contains("齿") || mod_hay.contains("轮") {
            path_set.insert("by_role/mechanical_industrial/wheel_pulley".to_string());
        }
        if mod_hay.contains("pipe") || mod_hay.contains("rod") || mod_hay.contains("chain") || mod_hay.contains("cable") || mod_hay.contains("管") || mod_hay.contains("链") {
            path_set.insert("by_role/mechanical_industrial/pipe_rod".to_string());
        }
        if mod_hay.contains("valve") || mod_hay.contains("lever") || mod_hay.contains("switch") || mod_hay.contains("redstone") || mod_hay.contains("阀") || mod_hay.contains("开关") {
            path_set.insert("by_role/mechanical_industrial/valve_switch".to_string());
        }
        if mod_hay.contains("shelf") || mod_hay.contains("cabinet") || mod_hay.contains("book") || mod_hay.contains("书架") || mod_hay.contains("柜") {
            path_set.insert("by_role/surface_face/empty_shelf".to_string());
        }
        if mod_hay.contains("window") || mod_hay.contains("shutter") || mod_hay.contains("pane") || mod_hay.contains("glass") || mod_hay.contains("glazed") || mod_hay.contains("窗") || mod_hay.contains("百叶") || mod_hay.contains("玻璃") {
            path_set.insert("by_role/window_glazing".to_string());
            path_set.insert("by_role/structural/railing_grille".to_string());
        }
        if mod_hay.contains("door") || mod_hay.contains("gate") || mod_hay.contains("arch") || mod_hay.contains("门") || mod_hay.contains("拱") {
            path_set.insert("by_role/structural/arch_trim".to_string());
        }
        if mod_hay.contains("roof") || mod_hay.contains("shingle") || mod_hay.contains("tile") || mod_hay.contains("eave") || mod_hay.contains("ridge") || mod_hay.contains("瓦") || mod_hay.contains("屋顶") || mod_hay.contains("檐") || mod_hay.contains("脊") {
            path_set.insert("by_role/roof_tile".to_string());
        }
        if mod_hay.contains("pillar") || mod_hay.contains("column") || mod_hay.contains("post") || mod_hay.contains("baluster") || mod_hay.contains("柱") || mod_hay.contains("栏") {
            path_set.insert("by_role/structural/column_shaft".to_string());
        }
        if mod_hay.contains("dougong") || mod_hay.contains("bracket") || mod_hay.contains("corbel") || mod_hay.contains("斗拱") || mod_hay.contains("牛腿") || mod_hay.contains("雀替") || mod_hay.contains("托架") {
            path_set.insert("by_role/structural/corbel_bracket".to_string());
        }
        if mod_hay.contains("plaque") || mod_hay.contains("statue") || mod_hay.contains("carved") || mod_hay.contains("relief") || mod_hay.contains("frieze") || mod_hay.contains("牌匾") || mod_hay.contains("雕") || mod_hay.contains("浮雕") || mod_hay.contains("纹") {
            path_set.insert("by_role/surface_face/carved_relief".to_string());
        }
        if mod_hay.contains("plant") || mod_hay.contains("flower") || mod_hay.contains("pot") || mod_hay.contains("bonsai") || mod_hay.contains("vine") || mod_hay.contains("moss") || mod_hay.contains("花") || mod_hay.contains("盆") || mod_hay.contains("竹") || mod_hay.contains("苔") {
            path_set.insert("by_role/nature_organic/foliage_moss".to_string());
        }
        if !is_non_full_detail && (mod_hay.contains("wall") || mod_hay.contains("brick") || mod_hay.contains("stone") || mod_hay.contains("planks") || mod_hay.contains("plaster") || mod_hay.contains("砖") || mod_hay.contains("石") || mod_hay.contains("墙") || mod_hay.contains("木板")) {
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
        let (t_paths, terrain_tags) = classify_terrain_paths(&mb.id, arch, mb.transparent, mod_gravity);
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
    if let Ok(mut w) = cell.write() {
        *w = Some(built.clone());
    }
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
    &["牛腿", "托架", "斗拱", "悬臂", "斜撑", "corbel", "bracket", "console", "cantilever", "dougong", "strut"],
    &["护栏", "栏杆", "格栅", "窗格", "栅栏", "铁艺", "矮墙", "railing", "baluster", "balustrade", "grille", "bars", "fence", "grate", "parapet"],
    &["水龙头", "阀门", "拉闸", "开关", "龙头", "旋钮", "faucet", "tap", "valve", "spigot", "lever", "switch", "handle"],
    &["百叶", "百叶窗", "窗扇", "窗棂", "窗框", "障子", "shutter", "louver", "mullion", "lattice", "trellis", "trapdoor", "shoji"],
    &["柱础", "底座", "基座", "柱头", "柱身", "立柱", "罗马柱", "pedestal", "plinth", "column_base", "column", "pillar", "capital", "shaft"],
    &["书架", "空书架", "书柜", "壁龛", "收纳格", "bookshelf", "empty_shelf", "shelf", "cabinet", "loom", "library"],
    &["吊灯", "路灯", "街灯", "壁灯", "灯笼", "灯罩", "台灯", "lamp", "lantern", "chandelier", "sconce", "streetlamp", "pendant", "light", "globe"],
    &["烟囱", "壁炉", "炉灶", "火盆", "排烟", "chimney", "fireplace", "hearth", "stove", "brazier", "flue", "campfire"],
    &["车轮", "滑轮", "齿轮", "绞盘", "手推车", "wheel", "pulley", "gear", "cog", "winch", "cart", "grindstone"],
    &["护墙板", "木饰板", "木板", "柜门", "护墙", "wainscot", "wood_panel", "panel", "barrel", "plank"],
    &["拼花", "地砖", "花砖", "釉面砖", "镶边", "parquet", "tile", "glazed", "mosaic", "framed"],
    &["榻榻米", "草席", "藤编", "茅草", "绳捆", "tatami", "woven", "rattan", "thatch", "straw", "bamboo", "kelp"],
    &["浮雕", "雕花", "回纹", "腰线", "拱心石", "雕纹", "relief", "carved", "chiseled", "frieze", "keystone", "medallion"],
    &["塔尖", "宝顶", "尖顶", "脊饰", "避雷针", "塔刹", "finial", "spire", "lightning_rod", "tip", "orb"],
    &["铁板", "铆钉", "通风口", "配电箱", "仪表盘", "metal_plate", "rivet", "vent", "breaker", "console", "gauge", "blast_furnace"],
    &["花盆", "水池", "洗手台", "盆槽", "陶罐", "花瓶", "planter", "pot", "basin", "sink", "cauldron", "urn", "vase", "composter"],
    &["管道", "铜管", "铁链", "拉索", "天线", "排水管", "pipe", "chain", "rod", "cable", "antenna", "downspout"],
    &["椅子", "座椅", "沙发", "长椅", "桌子", "书桌", "吧台", "chair", "seat", "sofa", "bench", "table", "desk", "counter"],
    &["彩玻", "彩绘玻璃", "花窗", "玫瑰窗", "尖拱窗", "玻璃", "采光", "stained_glass", "glass", "window", "window_glazing", "lancet", "rose"],
    &["招牌", "指示牌", "牌匾", "挂牌", "暖帘", "hanging_sign", "sign", "shop", "plaque", "noren"],
    &["墙面", "外墙", "砌筑", "墙体主材", "wall_cladding", "cladding", "masonry", "brick", "plaster"],
    &["屋顶", "屋面", "瓦材", "瓦片", "琉璃瓦", "roof_tile", "roof", "shingle", "tile", "eave"],
    &["地面", "地板", "铺装", "广场砖", "floor_paving", "floor", "paving", "decking", "planks"],
    &["牌坊", "鸟居", "影壁", "照壁", "石狮", "垂花门", "paifang", "torii", "screen_wall", "guardian_lion", "festoon_gate"],
    &["马车", "货车", "汽车", "列车", "火车", "帆船", "划艇", "飞艇", "穿梭机", "载具", "carriage", "wagon", "car", "truck", "train", "locomotive", "ship", "boat", "airship", "shuttle", "vehicle"],
    &["红绿灯", "公交站", "电话亭", "消防栓", "空调", "太阳能", "冷却塔", "扶梯", "traffic_light", "bus_stop", "phone_booth", "hydrant", "hvac", "solar", "cooling_tower", "escalator"],
    &["赛博", "全息", "霓虹", "服务器", "反应堆", "气闸", "机械臂", "cyberpunk", "hologram", "neon", "server", "reactor", "airlock", "mech_arm", "scifi"],
    &["风车", "水车", "磨坊", "蜂场", "酒窖", "谷仓", "马厩", "攻城", "windmill", "waterwheel", "mill", "apiary", "winery", "barn", "stable", "trebuchet", "ballista"],
    &["假山", "枯山水", "瀑布", "喷泉", "吊桥", "踏步石", "挡土墙", "rockery", "karesansui", "waterfall", "fountain", "suspension_bridge", "stepping_stone", "retaining_wall"],
    &["祭坛", "王座", "钟楼", "法阵", "占星", "水晶", "altar", "throne", "belfry", "bell_tower", "rune_circle", "orrery", "crystal"],
    &["老虎窗", "脊兽", "悬鱼", "飞檐", "翘角", "dormer", "ridge_beast", "gable_pendant", "flying_eave"],
];

pub(crate) fn expand_token_synonyms(tok: &str) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    let is_ascii = tok.is_ascii();
    if is_ascii {
        if tok.len() <= 2
            || matches!(
                tok,
                "the" | "and" | "for" | "with" | "from" | "into" | "onto" | "this" | "that" | "not"
            )
        {
            return out;
        }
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
                let w_stem = if w.is_ascii() && w.len() >= 4 && w.ends_with('s') && !w.ends_with("ss") {
                    &w[..w.len() - 1]
                } else {
                    w
                };
                if w_stem == tok_stem {
                    return true;
                }
                tok.len() >= 5 && w.is_ascii() && (w.contains(tok) || (w.len() >= 5 && tok.contains(w)))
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
        "mod" => {
            if e.is_vanilla {
                return false;
            }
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
                other => e.shape_hint == other || e.shape_archetype == other || e.shape_archetype.contains(other),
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
                    || syns.iter().any(|&s| m_role.contains(s) || m_en.contains(s) || m_zh.contains(s))
            }) || e.tree_paths.iter().any(|p| p.contains(&rl) || syns.iter().any(|&s| p.contains(s)));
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
        if !prefix.is_empty() {
            if !k.starts_with(prefix) || k.len() <= prefix.len() || k.as_bytes()[prefix.len()] != b'/' {
                continue;
            }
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
                if version_fallbacks.len() < 12 {
                    if let Some(sub) = sub_opt {
                        version_fallbacks.push(json!({
                            "filtered_block": e.id,
                            "mc_version": ver.as_str(),
                            "version_fallback": format!("minecraft:{}", sub),
                        }));
                    }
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
        || eff_q.exposed_face.as_deref().is_some_and(|s| !s.trim().is_empty());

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
        if scored.is_empty() && eff_q.exposed_face.as_deref().is_some_and(|s| !s.trim().is_empty()) {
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
                (eb.exposed_face_tips.len() * 3 + eb.metaphors.len() * 2 + usize::from(eb.is_non_full_detail))
                    .cmp(&(ea.exposed_face_tips.len() * 3 + ea.metaphors.len() * 2 + usize::from(ea.is_non_full_detail)))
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

    let lim = if q.limit == 0 { 30 } else { q.limit.clamp(1, 200) };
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
        Some(_) if !child_nodes.is_empty() && q_tokens.is_empty() && q.limit == 0 => {
            matched
                .iter()
                .skip(q.offset)
                .take(12)
                .map(|&i| entry_to_compact_json(&idx.entries[i], q.mc_version))
                .collect()
        }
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
        "v1.1.1 One-to-Many Material Family Guidance: treat matched blocks as a visual family distribution (`family_cluster_summary`) rather than 1 rigid hardcoded block — keep shared visual invariants while freely varying tone/grain/weathering! Visually inspect picks with `ouranos_capture_camera(preset='render_block_states', states=[...])`."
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
        pairs.into_iter().take(max_take).map(|(k, _)| k.to_string()).collect()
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
        let tmp_mods = std::env::temp_dir().join("ouranos_test_aff_mods");
        let tmp_lib = std::env::temp_dir().join("ouranos_test_aff_lib");
        let _ = fs::create_dir_all(&tmp_mods);
        let _ = fs::create_dir_all(&tmp_lib);
        let mods = ModRegistry::init(assets.clone(), tmp_mods.clone());
        let idx = get_or_build_index(&mods, &assets, &tmp_lib);

        assert!(idx.entries.len() >= 800, "Expected >=800 vanilla blocks indexed, got {}", idx.entries.len());

        // 1. Root tree TOC returns all 5 top-level orthogonal dimensions!
        let root_res = query_affordance_tree(&idx, &AffordanceQuery {
            scope: "vanilla".into(),
            tree_path: Some("".into()),
            depth: 2,
            ..Default::default()
        });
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
        let shelf_res = query_affordance_tree(&idx, &AffordanceQuery {
            scope: "vanilla".into(),
            tree_path: Some("by_role/surface_face/empty_shelf".into()),
            ..Default::default()
        });
        let shelf_ids: Vec<&str> = shelf_res["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|b| b["id"].as_str())
            .collect();
        assert!(shelf_ids.contains(&"minecraft:loom"), "Expected loom in empty_shelf, got {:?}", shelf_ids);
        assert!(shelf_ids.contains(&"minecraft:chiseled_bookshelf"));

        // 3. Scale-tagged corbel bracket lookup finds grindstone at micro|standard!
        let corbel_res = query_affordance_tree(&idx, &AffordanceQuery {
            scope: "vanilla".into(),
            tree_path: Some("by_role/structural/corbel_bracket".into()),
            scale: Some("micro".into()),
            ..Default::default()
        });
        let corbel_ids: Vec<&str> = corbel_res["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|b| b["id"].as_str())
            .collect();
        assert!(corbel_ids.contains(&"minecraft:grindstone"), "Expected grindstone in micro corbel_bracket");

        // 4. Single-face bottom exposure finds barrel & smoker & smithing_table!
        let bot_res = query_affordance_tree(&idx, &AffordanceQuery {
            scope: "vanilla".into(),
            exposed_face: Some("bottom".into()),
            ..Default::default()
        });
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
        let tmp_mods = std::env::temp_dir().join("ouranos_test_v107_aff_mods");
        let tmp_lib = std::env::temp_dir().join("ouranos_test_v107_aff_lib");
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
        let em_idx = *idx.by_id.get("minecraft:emerald_block").expect("emerald_block indexed");
        assert!(
            idx.entries[em_idx].tags.iter().any(|t| t == "jade_inlay_custom_test"),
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
            relaxed["relaxed_filters"].as_array().map_or(false, |a| !a.is_empty()),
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
            v120["version_fallbacks"].as_array().map_or(false, |a| !a.is_empty()),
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
        let tmp_mods = std::env::temp_dir().join("ouranos_test_v108_aff_mods");
        let tmp_lib = std::env::temp_dir().join("ouranos_test_v108_aff_lib");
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
            assert!(cnt >= 20, "Expected >=20 blocks in {}, got {}", role_path, cnt);
        }
        assert!(idx.tree_index["by_role/window_glazing"].iter().any(|&i| idx.entries[i].id == "minecraft:blue_stained_glass_pane"));
        assert!(idx.tree_index["by_role/wall_cladding"].iter().any(|&i| idx.entries[i].id == "minecraft:stone_bricks"));
        assert!(!idx.tree_index["by_role/wall_cladding"].iter().any(|&i| idx.entries[i].id == "minecraft:glowstone"));

        // 2. Non-buildable technical/infested blocks are excluded
        for bad in ["minecraft:command_block", "minecraft:infested_stone", "minecraft:nether_portal", "minecraft:jigsaw"] {
            assert!(!idx.by_id.contains_key(bad), "Technical block '{}' should be excluded", bad);
        }

        // 3. Leaves/saplings are NOT misclassified into warm_wood, and cherry_leaves is red_pink!
        let oak_leaves = &idx.entries[idx.by_id["minecraft:oak_leaves"]];
        assert!(oak_leaves.tree_paths.iter().any(|p| p == "by_color/foliage_green"), "oak_leaves color: {:?}", oak_leaves.tree_paths);
        assert!(!oak_leaves.tree_paths.iter().any(|p| p.starts_with("by_color/warm_wood")));
        let cherry_leaves = &idx.entries[idx.by_id["minecraft:cherry_leaves"]];
        assert!(cherry_leaves.tree_paths.iter().any(|p| p == "by_color/accent_vivid/red_pink"), "cherry_leaves color: {:?}", cherry_leaves.tree_paths);

        // 4. MC 1.21.11 copper_lantern & oak_shelf classification + MC 26.3 filtered out in 1.21.11!
        let cop_lan = &idx.entries[idx.by_id["minecraft:copper_lantern"]];
        assert_eq!(cop_lan.shape_archetype, "hanging_body");
        let oak_shelf = &idx.entries[idx.by_id["minecraft:oak_shelf"]];
        assert_eq!(oak_shelf.shape_archetype, "thin_panel");
        assert!(oak_shelf.tree_paths.iter().any(|p| p == "by_role/surface_face/empty_shelf"));

        let q_263_in_12111 = query_affordance_tree(&idx, &AffordanceQuery {
            scope: "vanilla".into(),
            query: Some("chiseled_cinnabar".into()),
            mc_version: Some(McVersion::V1_21_11),
            limit: 100,
            ..Default::default()
        });
        let leaked_263 = q_263_in_12111["blocks"]
            .as_array()
            .map(|a| a.iter().any(|b| b["id"].as_str() == Some("minecraft:chiseled_cinnabar")))
            .unwrap_or(false);
        assert!(!leaked_263, "MC 26.3 block 'minecraft:chiseled_cinnabar' leaked into 1.21.11!");
        let q_poplar_12111 = query_affordance_tree(&idx, &AffordanceQuery {
            scope: "vanilla".into(),
            query: Some("poplar_planks".into()),
            mc_version: Some(McVersion::V1_21_11),
            limit: 100,
            ..Default::default()
        });
        let leaked_poplar = q_poplar_12111["blocks"]
            .as_array()
            .map(|a| a.iter().any(|b| b["id"].as_str() == Some("minecraft:poplar_planks")))
            .unwrap_or(false);
        assert!(!leaked_poplar, "MC 26.3 poplar_planks leaked into 1.21.11!");
        let q_poplar_263 = query_affordance_tree(&idx, &AffordanceQuery {
            scope: "vanilla".into(),
            query: Some("poplar_planks".into()),
            mc_version: Some(McVersion::V26_3),
            limit: 20,
            ..Default::default()
        });
        let found_poplar_263 = q_poplar_263["blocks"]
            .as_array()
            .map(|a| a.iter().any(|b| b["id"].as_str() == Some("minecraft:poplar_planks")))
            .unwrap_or(false);
        assert!(found_poplar_263, "MC 26.3 poplar_planks should be discoverable when mc_version=26.3!");

        // 5. No duplicate exposed_face_tips after external block_affordances.json merge
        let loom = &idx.entries[idx.by_id["minecraft:loom"]];
        let side_tips = loom.exposed_face_tips.iter().filter(|t| t.face == "side").count();
        assert_eq!(side_tips, 1, "Expected deduplicated loom side tip, got {}", side_tips);

        // 6. exclude_gravity + emissive_only + transparent_only filters on root tree_path=""
        let q_em = query_affordance_tree(&idx, &AffordanceQuery {
            scope: "vanilla".into(),
            tree_path: Some("".into()),
            emissive_only: true,
            exclude_gravity: true,
            limit: 50,
            ..Default::default()
        });
        assert!(q_em["returned"].as_u64().unwrap_or(0) >= 10);
        for b in q_em["blocks"].as_array().unwrap() {
            assert_eq!(b["has_gravity"].as_bool().unwrap_or(true), false);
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
        let tmp_mods = std::env::temp_dir().join("ouranos_test_v111_aff_mods");
        let tmp_lib = std::env::temp_dir().join("ouranos_test_v111_aff_lib");
        let _ = fs::create_dir_all(&tmp_mods);
        let _ = fs::create_dir_all(&tmp_lib);
        let mods = ModRegistry::init(assets.clone(), tmp_mods.clone());
        let idx = get_or_build_index(&mods, &assets, &tmp_lib);

        let q = query_affordance_tree(&idx, &AffordanceQuery {
            scope: "vanilla".into(),
            tree_path: Some("by_role/roof_tile".into()),
            limit: 12,
            ..Default::default()
        });
        assert!(q["returned"].as_u64().unwrap_or(0) >= 3);
        let fcs = &q["family_cluster_summary"];
        assert_eq!(fcs["paradigm"], "one_to_many_material_family");
        assert!(fcs["sample_count"].as_u64().unwrap_or(0) >= 3);
        assert!(fcs["shared_visual_invariants"]["luma_range"].as_array().unwrap().len() == 2);
        assert!(!fcs["variation_axes"]["distinct_hex_tones"].as_array().unwrap().is_empty());

        let _ = fs::remove_dir_all(&tmp_mods);
        let _ = fs::remove_dir_all(&tmp_lib);
    }
}
