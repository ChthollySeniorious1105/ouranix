//! Level-2 Scale-Aware Micro-Detail Taxonomy Tree, Reverse Slot-Assembly Synthesizer
//! & Constrained Non-Full-Block Combo Discovery (`src/micro_details.rs`).
//!
//! Designed as the symbolic micro-detail counterpart to `src/subvoxel.rs`:
//! - `micro` (`1~2` blocks): clever sculpted/non-full block assemblies (grindstone, anvil, wall, chain, lantern, trapdoor).
//! - `standard` (`2~4` blocks): multi-block architectural assemblies (stair collars, pillars, shoji screens, hearths, furniture).
//! - `grand` (`4+` blocks): monumental multi-tier assemblies + automatic handoff guidance to `subvoxel_scale: 2|4`.
//!
//! Every built-in recipe and synthesized candidate supports:
//! - 2-level Faceted Tree navigation (`lighting/`, `facade_arch/`, `interior/`, `street_industry/`, `garden_nature/`)
//! - Full `palette_remap` (`wood:spruce -> dark_oak`, `stone:stone_brick -> deepslate_brick`, `color:red -> cyan`, exact overrides)
//! - `rotate_y` / `mirror_x` / `mirror_z` / `auto_ground` / MC `1.20.1..26.3` version canonicalization / atomic Undo
//! - Crisp GPU-accelerated 2x2 / 3x3 numbered Contact Sheet PNG preview BEFORE placement!

macro_rules! make_recipe {
    ($id:expr, $name_zh:expr, $name_en:expr, $tree_path:expr, $scale:expr, $styles:expr, $desc_zh:expr, $remap_hints:expr, $raw_voxels:expr $(,)?) => {
        build_recipe(RawRecipeSpec {
            id: $id,
            name_zh: $name_zh,
            name_en: $name_en,
            tree_path: $tree_path,
            scale: $scale,
            styles: $styles,
            desc_zh: $desc_zh,
            remap_hints: $remap_hints,
            raw_voxels: $raw_voxels,
        })
    };
}

mod cluster_perturb;
pub use cluster_perturb::*;
mod catalog_data;
pub use catalog_data::builtin_detail_recipes;

use crate::affordance::{
    AffordanceEntry, AffordanceIndex, check_version_compat, count_query_token_hits,
    levenshtein_dist,
};
use crate::import_world::{transform_block_spec, transform_local_xz};
use crate::library::apply_palette_remap;
use crate::mc_version::McVersion;
use crate::mods::ModRegistry;
use crate::raycast::render_camera_png;
use crate::world::World;
use image::{ImageBuffer, Rgba};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetailVoxel {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub block: String,
}

fn default_mount_floor() -> String {
    "floor".to_string()
}

fn default_facing_north() -> String {
    "north".to_string()
}

fn default_scale_standard() -> String {
    "standard".to_string()
}

fn default_unset_anchor() -> [i32; 3] {
    [i32::MIN, i32::MIN, i32::MIN]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MicroDetailRecipe {
    pub id: String,
    #[serde(default)]
    pub name_zh: String,
    #[serde(default)]
    pub name_en: String,
    pub tree_path: String, // e.g. "lighting/streetlamp" or 3-level "east_asian_arch/chinese/dougong"
    #[serde(default = "default_scale_standard")]
    pub scale: String, // "micro" | "standard" | "grand"
    #[serde(default)]
    pub styles: Vec<String>,
    #[serde(default)]
    pub description_zh: String,
    #[serde(default)]
    pub size: [i32; 3], // [w, h, d] (auto-computed if [0,0,0])
    #[serde(default = "default_unset_anchor")]
    pub anchor: [i32; 3], // local pivot placed at target (x, y, z)
    #[serde(default = "default_facing_north")]
    pub facing: String, // default facing ("north")
    #[serde(default = "default_mount_floor")]
    pub mount: String, // "floor" | "ceiling" | "wall"
    #[serde(default)]
    pub remap_hints: Vec<String>,
    pub voxels: Vec<DetailVoxel>,
    /// Morphogen §10.3 `Atom.rc`: Recognition Contribution (`0.0..=1.0`, higher = prioritized silhouette/signifier).
    #[serde(default)]
    pub rc: f32,
    /// Morphogen §10.3 `Atom.support_need`: `"none" | "below" | "lateral" | "both"`.
    #[serde(default)]
    pub support_need: String,
    /// Morphogen §10.3 `Atom.joints`: complementary topological connection ports (`top`/`bottom`/`left`/`right`/`back`).
    #[serde(default)]
    pub joints: BTreeMap<String, String>,
    /// Morphogen §10.3 `Atom.semantic_tags`: `load_bearing | enclosure | ornament | cladding | water | vegetation | circulation`.
    #[serde(default)]
    pub semantic_tags: Vec<String>,
    /// Morphogen §5.3 Gestalt constrained strategy: `similarity | proximity | continuity | closure`.
    #[serde(default)]
    pub gestalt_strategy: String,
}

#[derive(Debug, Clone, Default)]
pub struct DetailSearchParams {
    pub tree_path: Option<String>,
    pub depth: usize,
    pub scale: Option<String>, // "micro" | "standard" | "grand"
    pub style: Option<String>,
    pub mount: Option<String>, // "floor" | "ceiling" | "wall"
    pub query: Option<String>,
    pub max_size: Option<[i32; 3]>,
    pub mc_version: Option<McVersion>,
    pub limit: usize,
    pub offset: usize,
}

#[derive(Debug, Clone, Default)]
pub struct PlaceDetailOptions {
    pub rotate_y: i32,
    pub mirror_x: bool,
    pub mirror_z: bool,
    pub auto_ground: bool,
    pub mount: String, // "" or "floor" | "ceiling" | "wall"
    pub palette_remap: HashMap<String, String>,
    pub auto_resolve: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RemapFallbackEntry {
    pub requested: String,
    pub normalized_to: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlaceDetailReport {
    pub detail_id: String,
    pub detail_name: String,
    pub instances: usize,
    pub blocks_placed: usize,
    pub bounds: Option<[i32; 6]>,
    pub mount_used: String,
    pub auto_mount_snapped: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub remapped_fallbacks: Vec<RemapFallbackEntry>,
}

pub fn detail_taxonomy_label(path: &str) -> (&'static str, &'static str) {
    match path {
        "lighting" => ("照明灯具与火源", "Lighting & Braziers"),
        "lighting/streetlamp" => ("路灯 / 街灯柱", "Streetlamps & Lampposts"),
        "lighting/chandelier" => ("吊灯 / 枝形铁艺灯", "Chandeliers & Pendants"),
        "lighting/wall_sconce" => ("壁灯 / 墙挂烛台", "Wall Sconces"),
        "lighting/garden_lantern" => ("庭院石灯 / 日式石灯笼", "Garden & Stone Lanterns"),
        "lighting/brazier" => ("火盆 / 烽火台", "Braziers & Fire Bowls"),

        "facade_arch" => ("建筑立面与结构雕饰", "Facade & Architectural Trim"),
        "facade_arch/windows_small" => (
            "精致小窗与老虎窗（1×2 ~ 3×4）",
            "Small Recessed Windows & Dormers",
        ),
        "facade_arch/windows_large" => (
            "大气大窗 / 尖拱 / 飘窗 / 玫瑰窗 / 落地窗",
            "Large Gothic, Baroque, Bay, Rose & Modern Windows",
        ),
        "facade_arch/archways_doors" => (
            "门廊入口 / 石拱门 / 城堡铁闸",
            "Porches, Stone Archways & Portcullis Gates",
        ),
        "facade_arch/battlements_machicolation" => (
            "城垛堞口 / 悬挑战廊 / 尖塔护墙",
            "Battlements, Machicolations & Timber Hoardings",
        ),
        "facade_arch/buttress_gable" => (
            "哥特飞扶壁 / 屋顶山花 / 塔尖宝顶",
            "Flying Buttresses, Roof Gables & Spire Finials",
        ),
        "facade_arch/balcony_overhang" => (
            "悬挑木阳台 / 石雕回廊栏板",
            "Overhanging Balconies & Stone Balustrades",
        ),
        "facade_arch/corbel_bracket" => ("檐下牛腿 / 悬臂托架", "Corbels & Brackets"),
        "facade_arch/window_flowerbox" => ("窗台花箱 / 法式阳台", "Window Flowerboxes"),
        "facade_arch/shutter_frame" => ("百叶窗框 / 雕花窗楣", "Shutter & Pediment Windows"),
        "facade_arch/chimney_crown" => ("烟囱顶冠 / 排烟帽", "Chimney Crowns & Caps"),
        "facade_arch/column_capital" => ("柱础 / 柱身 / 柱头", "Columns, Plinths & Capitals"),
        "facade_arch/eave_dougong" => ("中式斗拱 / 雀替挑檐", "East Asian Dougong Brackets"),
        "facade_arch/gutter_pipe" => ("屋檐排水管 / 落水桶", "Downspouts & Rain Gutters"),

        "interior" => ("室内家具与叙事陈设", "Interior Furniture & Props"),
        "interior/seating" => ("餐椅 / 沙发 / 宴会餐桌", "Chairs, Sofas & Dining Tables"),
        "interior/study_library" => ("书桌 / 织布机虚实书架", "Desks & Living Bookshelves"),
        "interior/hearth_fireplace" => ("石砌壁炉 / 炉膛", "Hearths & Fireplaces"),
        "interior/kitchen_bath" => ("厨房灶台 / 抽油烟机 / 洗手台", "Kitchen Stoves & Sinks"),
        "interior/music_clock" => ("古典钢琴 / 落地钟", "Pianos & Grandfather Clocks"),
        "interior/tavern_alchemy" => ("酒桶吧台 / 炼金台 / 四柱床", "Tavern Bars, Alchemy & Beds"),
        "interior/workshop_forge" => (
            "铁匠铺锻造炉 / 旋转楼梯 / 领主王座",
            "Blacksmith Forges, Spiral Stairs & Thrones",
        ),

        "street_industry" => ("街景道具与机械工业", "Street Props & Industrial"),
        "street_industry/crane_waterwheel" => (
            "塔楼悬臂吊机 / 磨坊水车 / 商铺悬牌 / 货堆",
            "Tower Cranes, Waterwheels, Shop Signs & Cargo",
        ),
        "street_industry/steam_pipe_valve" => {
            ("蒸汽铜管 / 阀门锅炉", "Steam Pipes, Valves & Boilers")
        }
        "street_industry/electrical_console" => {
            ("配电柜 / 工业仪表盘", "Breaker Panels & Consoles")
        }
        "street_industry/wheel_carriage" => ("手推货车 / 舰炮车轮", "Handcarts & Ship Cannons"),
        "street_industry/well_winch" => ("村口古井 / 砂轮绞盘", "Wells & Winches"),
        "street_industry/bench_stall_post" => (
            "公园长椅 / 市集摊棚 / 邮筒 / 拴船柱",
            "Benches, Stalls, Postboxes & Bollards",
        ),

        "garden_nature" => ("园林水景与自然小品", "Garden, Water & Nature"),
        "garden_nature/fountain_birdbath" => {
            ("鸟浴盆 / 庭院叠水喷泉", "Birdbaths & Courtyard Fountains")
        }
        "garden_nature/bonsai_planter" => ("室内盆景 / 庭院树池", "Bonsai & Tree Planters"),
        "garden_nature/bamboo_water" => ("日式竹筒惊鹿水景", "Japanese Shishi-Odoshi Water"),
        "garden_nature/pier_bollard" => ("木栈道码头灯柱", "Timber Pier Pilings & Lamps"),
        "garden_nature/pergola_bridge" => (
            "垂藤花架凉棚 / 悬吊花篮 / 小溪拱桥",
            "Vine Pergolas, Hanging Baskets & Footbridges",
        ),

        // Expanded Civilizational, Roof, Modern, Cyberpunk, Fantasy, Agriculture, Terrain & Transport Branches (v1.0.8)
        "east_asian_arch" => (
            "东亚古建与东方园林构件",
            "East Asian Imperial & Zen Architecture",
        ),
        "east_asian_arch/chinese" => (
            "中式古建（唐宋明清/苏式园林）",
            "Chinese Tang-Song-Ming-Qing & Garden",
        ),
        "east_asian_arch/chinese/dougong" => (
            "中式斗拱 / 飞檐翘角 / 雀替梁架",
            "Chinese Dougong, Flying Eaves & Brackets",
        ),
        "east_asian_arch/chinese/paifang_gates" => (
            "牌坊 / 垂花门 / 影壁照壁 / 石狮",
            "Paifang, Festoon Gates, Screen Walls & Lions",
        ),
        "east_asian_arch/chinese/garden_pavilions" => (
            "月洞门 / 花漏窗 / 美人靠 / 假山茶席",
            "Moon Gates, Lattice Windows, Rockery & Tea Pavilions",
        ),
        "east_asian_arch/jiangnan" => (
            "江南水乡与徽派文人木构（Morphogen 精耕族）",
            "Jiangnan Canal & Huizhou Scholar Timber",
        ),
        "east_asian_arch/jiangnan/matouqiang" => (
            "马头墙叠落 / 翘角砖雕 / 粉墙黛瓦脊",
            "Horse-Head Gable Walls & Slate Ridges",
        ),
        "east_asian_arch/jiangnan/corridor_windows" => (
            "临水美人靠 / 冰裂花漏窗 / 青石埠头",
            "Meirenkao Corridors, Lattice Windows & Canal Docks",
        ),
        "east_asian_arch/japanese" => ("日式和风与禅意庭院", "Japanese Zen, Shrine & Edo Machiya"),
        "east_asian_arch/japanese/torii_shrine" => (
            "鸟居 / 手水舍 / 神社灯笼",
            "Torii Gates, Chozuya & Shrine Lanterns",
        ),
        "east_asian_arch/japanese/zen_garden" => (
            "枯山水石组 / 缘侧廊檐 / 温泉池边",
            "Karesansui Zen Stones, Engawa & Onsen",
        ),
        "east_asian_arch/japanese/machiya_shop" => (
            "障子推拉门 / 暖帘商铺 / 竹篱笆",
            "Shoji Screens, Noren Shops & Bamboo Fences",
        ),

        "roof_spires" => (
            "屋顶收口 / 老虎窗 / 脊饰与尖塔",
            "Roofs, Dormers, Ridge Ornaments & Spires",
        ),
        "roof_spires/dormers_gables" => (
            "多坡度老虎窗 / 巴洛克山花 / 山墙悬鱼",
            "Dormers, Baroque Pediments & Gable Pendants",
        ),
        "roof_spires/finials_spires" => (
            "琉璃脊兽 / 塔尖宝顶 / 钟楼尖冠",
            "Ridge Beasts, Pagoda Finials & Spire Crowns",
        ),
        "roof_spires/corner_eaves" => (
            "L型飞檐转角 / 檐口收边 / 瓦当挑檐",
            "L-Corner Flying Eaves & Roof Edge Caps",
        ),

        "desert_byzantine" => (
            "荒漠 / 拜占庭 / 丝路绿洲建筑",
            "Desert, Byzantine & Silk Road Architecture",
        ),
        "desert_byzantine/arches_mashrabiya" => (
            "马蹄拱 / 尖拱廊柱 / 镂空花砖窗",
            "Horseshoe Arches & Mashrabiya Lattice Windows",
        ),
        "desert_byzantine/domes_oasis" => (
            "洋葱穹顶冠饰 / 绿洲水渠喷泉",
            "Onion Dome Finials & Oasis Canals",
        ),
        "desert_byzantine/bazaar_caravan" => (
            "集市彩篷货摊 / 商队驼棚 / 棕榈微景",
            "Bazaar Canopies, Caravan Shelters & Palms",
        ),

        "modern_civic" => (
            "现代极简与城市市政设施",
            "Modern Minimalist & Municipal Streetscape",
        ),
        "modern_civic/facade_glazing" => (
            "玻璃幕墙转角 / 遮阳百叶 / 悬挑雨棚",
            "Curtain Wall Corners, Louvers & Cantilever Canopies",
        ),
        "modern_civic/street_municipal" => (
            "公交站台 / 红绿灯 / 电话亭 / 消防栓 / 垃圾箱",
            "Bus Stops, Traffic Lights, Hydrants & Street Civic",
        ),
        "modern_civic/rooftop_hvac" => (
            "空调外机 / 太阳能板 / 屋顶冷却塔",
            "HVAC Units, Solar Arrays & Cooling Towers",
        ),
        "modern_civic/plaza_recreation" => (
            "自动扶梯 / 泳池跳台沙滩伞 / 咖啡外摆雕塑",
            "Escalators, Pool Decks, Cafe Seating & Sculptures",
        ),

        "cyber_scifi" => (
            "赛博朋克 / 科幻工业与太空舱",
            "Cyberpunk, Sci-Fi & Space Infrastructure",
        ),
        "cyber_scifi/neon_signage" => (
            "多层全息霓虹灯牌 / 发光广告塔",
            "Multi-Tier Neon Holosigns & Ad Towers",
        ),
        "cyber_scifi/industrial_vents" => (
            "巨型排风扇 / 电缆桥架 / 管道簇",
            "Giant Exhaust Fans, Cable Trays & Conduit Bundles",
        ),
        "cyber_scifi/tech_consoles" => (
            "全息控制台 / 服务器机柜 / 扫描闸门",
            "Holo Consoles, Server Racks & Scanner Gates",
        ),
        "cyber_scifi/airlock_reactor" => (
            "气闸舱门 / 能量反应堆 / 机甲维修机械臂",
            "Airlock Doors, Energy Reactors & Mech Arms",
        ),

        "fantasy_magic" => (
            "奇幻精灵 / 秘术法阵与自然魔法",
            "Fantasy, Elven & Arcane Magic",
        ),
        "fantasy_magic/elven_arches" => (
            "精灵雕花拱门 / 发光藤灯 / 树桥",
            "Elven Carved Arches & Glowing Vine Lamps",
        ),
        "fantasy_magic/arcane_runes" => (
            "浮空符文法阵 / 占星仪 / 法师书塔药水架",
            "Arcane Rune Circles, Orreries & Wizard Props",
        ),
        "fantasy_magic/nature_magical" => (
            "水晶簇矿脉 / 巨型蘑菇屋构件 / 秘境泉眼",
            "Crystal Veins, Giant Mushroom Trim & Mystic Springs",
        ),

        "agriculture_craft" => (
            "农林工坊 / 蒸汽港口与中世纪攻防",
            "Agriculture, Craft Workshops, Port & Siege",
        ),
        "agriculture_craft/mills_windmills" => (
            "风车翼片 / 磨盘 / 磨坊水渠水车",
            "Windmill Sails, Millstones & Mill Flumes",
        ),
        "agriculture_craft/farm_winery" => (
            "蜂场 / 酒庄木桶窖 / 马厩饮水槽 / 维多利亚温室",
            "Apiaries, Wine Cellars, Stables & Greenhouses",
        ),
        "agriculture_craft/siege_fortress" => (
            "吊桥绞盘 / 钟楼巨钟架 / 攻城弩与投石机",
            "Drawbridge Winches, Belfries, Ballista & Trebuchet",
        ),
        "agriculture_craft/heavy_industry" => (
            "咬合齿轮组 / 港口龙门吊 / 矿井提升架 / 水塔高炉",
            "Interlocking Gears, Gantry Cranes, Mine Headframes & Furnaces",
        ),

        "terrain_transitions" => (
            "地形衔接与坡地过渡构件",
            "Terrain Transitions, Cliffs & Crossing Caps",
        ),
        "terrain_transitions/cliff_supports" => (
            "断崖支护拱 / 坡地吊脚斜撑 / 栈道悬架",
            "Cliff Support Arches & Hillside Stilt Braces",
        ),
        "terrain_transitions/retaining_drainage" => (
            "挡土墙排水孔 / 护坡石阶 / 坎墙收口",
            "Retaining Wall Weep Holes & Terraced Steps",
        ),
        "terrain_transitions/water_crossings" => (
            "溪流踏步石 / 瀑布跌水岩壁 / 木索吊桥",
            "Stream Stepping Stones, Waterfall Ledges & Rope Bridges",
        ),

        "transport_vehicles" => (
            "交通载具与航海航空微缩",
            "Transport, Vehicles, Ships & Aircraft",
        ),
        "transport_vehicles/carriages_wagons" => (
            "中世纪马车 / 蓬车 / 商队货车",
            "Medieval Carriages, Covered Wagons & Carts",
        ),
        "transport_vehicles/modern_rail_road" => (
            "蒸汽机车头 / 现代小车 / 复古货车 / 矿车漏斗",
            "Steam Locomotives, Cars, Trucks & Minecart Loaders",
        ),
        "transport_vehicles/ships_harbor" => (
            "帆船桅杆索具 / 划艇救生艇 / 船锚集装箱",
            "Ship Masts, Rowboats, Anchors & Containers",
        ),
        "transport_vehicles/airships_scifi" => (
            "蒸汽飞艇吊舱 / 科幻穿梭机 / 浮空平台",
            "Steampunk Airship Gondolas, Shuttles & Hoverpads",
        ),

        "interior/royal_sacred" => (
            "教堂祭坛 / 管风琴 / 王座华盖 / 礼仪陈设",
            "Cathedral Altars, Pipe Organs & Royal Canopies",
        ),
        "interior/shop_display" => (
            "商店货架 / 珠宝展柜 / 面包柜台 / 试衣镜",
            "Shop Displays, Bakery Counters & Showcases",
        ),
        "interior/lab_workshop" => (
            "实验室仪器 / 铁匠锻炉 / 附魔药水架 / 裁缝木工台",
            "Alchemy Labs, Forges, Enchanting & Craft Benches",
        ),
        "interior/bedroom_living" => (
            "卧室帷幔床 / 双层床 / 衣柜梳妆台 / 客厅沙发组",
            "Beds, Wardrobes & Living Salon Suites",
        ),
        "interior/stairs_circulation" => (
            "旋转楼梯 / 双跑平台楼梯 / 阁楼竖梯 / 回廊护栏",
            "Spiral & Landing Stairs, Attic Shafts & Galleries",
        ),

        "monuments_ruins" => (
            "古典神庙遗迹 / 维京雕饰与纪念碑",
            "Classical Ruins, Viking Carvings & Monuments",
        ),
        "monuments_ruins/classical_ruins" => (
            "古希腊断柱 / 哥特残拱 / 维京龙首 / 纪念方尖碑",
            "Broken Columns, Shattered Arches, Viking Gables & Obelisks",
        ),

        // Morphogen v1.1 Priority Regional Families + 3rd Semiotic Library (Pragmatic Cues)
        "mediterranean_arch" => (
            "地中海暖石拱廊与赤陶庭院（Morphogen 精耕族）",
            "Mediterranean Lime Plaster, Loggias & Terracotta",
        ),
        "mediterranean_arch/arches_loggia" => (
            "白灰拱廊 / 蓝白百叶拱窗 / 跨街石拱",
            "Loggia Arches, Shuttered Windows & Vaulted Passages",
        ),
        "mediterranean_arch/terracotta_courtyard" => (
            "葡萄藤凉棚 / 庭院壁泉 / 陶罐橄榄台",
            "Vine Pergolas, Wall Fountains & Olive Planters",
        ),
        "mediterranean_arch/coastal_balcony" => (
            "铁艺花箱阳台 / 山城跌落矮墙 / 陶瓦烟囱",
            "Juliet Balconies, Stepped Parapets & Chimneys",
        ),

        "nordic_alpine" => (
            "北欧与高山木石陡坡建筑（Morphogen 精耕族）",
            "Nordic & Alpine Timber-Stone Steep-Roof Architecture",
        ),
        "nordic_alpine/steep_gables" => (
            "维京龙首山花 / 阿尔卑斯深挑檐 / 抗雪老虎窗",
            "Dragon Gables, Alpine Deep Eaves & Snow Dormers",
        ),
        "nordic_alpine/timber_stone_hearth" => (
            "原石大壁炉 / 檐下柴火棚 / 陡坡石墩木柱",
            "Fieldstone Hearths, Firewood Shelters & Stilt Piers",
        ),
        "nordic_alpine/snow_porches" => (
            "防雪门廊 / 天竺葵木雕阳台 / 遮雪坡梯",
            "Snow Entry Porches, Alpine Balconies & Covered Stairs",
        ),

        "classical_baroque" => (
            "古典主义与巴洛克列柱雕饰",
            "Classical & Baroque Colonnades & Pediments",
        ),
        "classical_baroque/colonnade_pediment" => (
            "双联科林斯列柱 / 三角山花 / 鎏金宝瓶栏板",
            "Paired Columns, Triangular Pediments & Gilded Balustrades",
        ),

        "pragmatic_cues" => (
            "语用学暗示技法库（Morphogen 第三库：瞭望庇护/闭合留白/片段纪念）",
            "Pragmatic Architectural Cues (Prospect-Refuge, Closure & Rossi Fragments)",
        ),
        "pragmatic_cues/foreground_framing" => (
            "前景半遮蔽框景门洞 / 造型小树 / 低矮分景墙",
            "Foreground Framing Portals, Specimen Trees & Low Screen Walls",
        ),
        "pragmatic_cues/canopy_shelter" => (
            "半开敞观景庇护亭 / 遮阳檐廊 / 攀藤路径拱",
            "Prospect-Refuge Canopies, Shaded Awnings & Arbor Paths",
        ),
        "pragmatic_cues/rossi_fragments" => (
            "罗西式片段纪念残柱 / 独立标志拱 / 受控风化缺口",
            "Rossi Monumental Fragments & Controlled Ruin Closure",
        ),
        _ => ("微结构分类", "Micro-Detail Category"),
    }
}

fn infer_recipe_mount(id: &str, tree_path: &str) -> String {
    let id_l = id.to_lowercase();
    let tp_l = tree_path.to_lowercase();
    if tp_l == "lighting/chandelier"
        || tp_l.contains("hanging_pendant")
        || id_l.contains("chandelier")
        || id_l.contains("pendant")
        || id_l.contains("ceiling")
        || id_l.contains("hanging_chain_planter")
        || id_l.contains("suspended_neon")
        || id_l.contains("hanging_censer")
    {
        return "ceiling".to_string();
    }
    if tp_l == "lighting/wall_sconce"
        || tp_l.starts_with("facade_arch/windows_")
        || tp_l == "facade_arch/corbel_bracket"
        || tp_l == "facade_arch/window_flowerbox"
        || tp_l == "facade_arch/shutter_frame"
        || tp_l == "facade_arch/battlements_machicolation"
        || tp_l == "facade_arch/balcony_overhang"
        || tp_l == "facade_arch/eave_dougong"
        || tp_l == "facade_arch/gutter_pipe"
        || tp_l == "east_asian_arch/chinese/dougong"
        || tp_l == "roof_spires/corner_eaves"
        || tp_l == "roof_spires/dormers_gables"
        || tp_l == "cyber_scifi/neon_signage"
        || tp_l == "cyber_scifi/industrial_vents"
        || tp_l == "modern_civic/facade_glazing"
        || tp_l == "desert_byzantine/arches_mashrabiya"
        || tp_l == "terrain_transitions/cliff_supports"
        || tp_l.contains("wall_bracket")
        || tp_l.contains("wall_corbel")
        || tp_l.contains("shop_sign")
        || tp_l.contains("window_frame")
        || id_l.contains("tower_crane")
        || id_l.contains("shop_hanging_sign")
        || id_l.contains("wall_")
        || id_l.contains("sconce")
        || id_l.contains("balcony")
        || id_l.contains("flowerbox")
        || id_l.contains("machicolation")
        || id_l.contains("hoarding")
        || id_l.contains("dougong")
        || id_l.contains("neon_sign")
        || id_l.contains("canopy_unit")
    {
        return "wall".to_string();
    }
    "floor".to_string()
}

fn default_anchor_for_mount(mount: &str, w: i32, h: i32, d: i32) -> [i32; 3] {
    match mount {
        "ceiling" => [w / 2, (h - 1).max(0), d / 2],
        "wall" => [w / 2, h / 2, (d - 1).max(0)],
        _ => [w / 2, 0, d / 2],
    }
}

struct RawRecipeSpec<'a> {
    id: &'a str,
    name_zh: &'a str,
    name_en: &'a str,
    tree_path: &'a str,
    scale: &'a str,
    styles: &'a [&'a str],
    desc_zh: &'a str,
    remap_hints: &'a [&'a str],
    raw_voxels: &'a [(i32, i32, i32, &'a str)],
}

fn build_recipe(spec: RawRecipeSpec<'_>) -> MicroDetailRecipe {
    let RawRecipeSpec {
        id,
        name_zh,
        name_en,
        tree_path,
        scale,
        styles,
        desc_zh,
        remap_hints,
        raw_voxels,
    } = spec;
    let mut mnx = i32::MAX;
    let mut mny = i32::MAX;
    let mut mnz = i32::MAX;
    let mut mxx = i32::MIN;
    let mut mxy = i32::MIN;
    let mut mxz = i32::MIN;
    for &(x, y, z, _) in raw_voxels {
        mnx = mnx.min(x);
        mny = mny.min(y);
        mnz = mnz.min(z);
        mxx = mxx.max(x);
        mxy = mxy.max(y);
        mxz = mxz.max(z);
    }
    let w = (mxx - mnx + 1).max(1);
    let h = (mxy - mny + 1).max(1);
    let d = (mxz - mnz + 1).max(1);
    let voxels: Vec<DetailVoxel> = raw_voxels
        .iter()
        .map(|&(x, y, z, blk)| DetailVoxel {
            x: x - mnx,
            y: y - mny,
            z: z - mnz,
            block: blk.to_string(),
        })
        .collect();
    let mount = infer_recipe_mount(id, tree_path);
    let anchor = default_anchor_for_mount(&mount, w, h, d);
    let mut rec = MicroDetailRecipe {
        id: id.to_string(),
        name_zh: name_zh.to_string(),
        name_en: name_en.to_string(),
        tree_path: tree_path.to_string(),
        scale: scale.to_string(),
        styles: styles.iter().map(|s| s.to_string()).collect(),
        description_zh: desc_zh.to_string(),
        size: [w, h, d],
        anchor,
        facing: "north".to_string(),
        mount,
        remap_hints: remap_hints.iter().map(|s| s.to_string()).collect(),
        voxels,
        rc: 0.0,
        support_need: String::new(),
        joints: BTreeMap::new(),
        semantic_tags: Vec::new(),
        gestalt_strategy: String::new(),
    };
    enrich_atom_metadata(&mut rec);
    rec
}

/// Auto-populate Morphogen §10.3 `Atom` metadata (`rc`, `support_need`, `joints`, `semantic_tags`, `gestalt_strategy`)
/// whenever a recipe does not explicitly specify them (100% backward compatible!).
fn enrich_atom_metadata(r: &mut MicroDetailRecipe) {
    let tp = r.tree_path.to_lowercase();
    let id = r.id.to_lowercase();

    if r.rc <= 0.001 {
        let base_rc: f32 = if tp.starts_with("roof_spires")
            || tp.starts_with("east_asian_arch")
            || tp.starts_with("mediterranean_arch")
            || tp.starts_with("nordic_alpine")
            || tp.starts_with("classical_baroque")
            || tp.starts_with("pragmatic_cues")
            || tp.contains("archways")
            || tp.contains("buttress")
            || tp.contains("windows_large")
            || tp.contains("monuments")
        {
            0.90
        } else if tp.starts_with("facade_arch")
            || tp.starts_with("desert_byzantine")
            || tp.starts_with("terrain_transitions")
        {
            0.84
        } else if tp.starts_with("lighting")
            || tp.starts_with("garden_nature")
            || tp.starts_with("cyber_scifi")
        {
            0.78
        } else {
            0.72
        };
        let scale_adj = match r.scale.as_str() {
            "grand" => 0.05,
            "micro" => -0.04,
            _ => 0.0,
        };
        r.rc = ((base_rc + scale_adj).clamp(0.45, 0.99) * 100.0).round() / 100.0;
    }

    if r.support_need.is_empty() {
        r.support_need = match r.mount.as_str() {
            "wall" => "lateral".to_string(),
            "ceiling" => "none".to_string(),
            _ => "below".to_string(),
        };
    }

    if r.joints.is_empty() {
        match r.mount.as_str() {
            "wall" => {
                r.joints.insert("back".into(), "wall_anchor".into());
                if tp.contains("dougong") || tp.contains("corbel") || tp.contains("eave") {
                    r.joints.insert("top".into(), "eave_purlin".into());
                }
            }
            "ceiling" => {
                r.joints.insert("top".into(), "ceiling_hook".into());
            }
            _ => {
                r.joints.insert("bottom".into(), "floor_datum".into());
                if tp.contains("column") || tp.contains("pillar") || tp.contains("stilt") {
                    r.joints.insert("top".into(), "beam_socket".into());
                } else if tp.contains("corridor") || tp.contains("loggia") || tp.contains("parapet")
                {
                    r.joints.insert("left".into(), "bay_socket".into());
                    r.joints.insert("right".into(), "bay_socket".into());
                }
            }
        }
    }

    if r.semantic_tags.is_empty() {
        if tp.contains("column")
            || tp.contains("dougong")
            || tp.contains("corbel")
            || tp.contains("buttress")
            || tp.contains("cliff_supports")
            || tp.contains("arches")
        {
            r.semantic_tags.push("load_bearing".into());
        }
        if tp.contains("window")
            || tp.contains("roof")
            || tp.contains("wall")
            || tp.contains("parapet")
            || tp.contains("gable")
            || tp.contains("canopy")
        {
            r.semantic_tags.push("enclosure".into());
        }
        if tp.contains("stairs")
            || tp.contains("door")
            || tp.contains("gate")
            || tp.contains("bridge")
            || tp.contains("porch")
            || tp.contains("corridor")
        {
            r.semantic_tags.push("circulation".into());
        }
        if tp.contains("water")
            || tp.contains("fountain")
            || id.contains("fountain")
            || id.contains("pond")
        {
            r.semantic_tags.push("water".into());
        }
        if tp.contains("garden")
            || tp.contains("flower")
            || tp.contains("tree")
            || tp.contains("pergola")
            || id.contains("bonsai")
        {
            r.semantic_tags.push("vegetation".into());
        }
        if r.semantic_tags.is_empty() {
            r.semantic_tags.push("ornament".into());
        }
    }

    if r.gestalt_strategy.is_empty() {
        r.gestalt_strategy = if tp.starts_with("pragmatic_cues")
            || tp.contains("ruin")
            || tp.contains("arch")
            || tp.contains("window")
        {
            "closure".into()
        } else if tp.contains("corridor")
            || tp.contains("balustrade")
            || tp.contains("parapet")
            || tp.contains("gutter")
            || tp.contains("gable")
        {
            "continuity".into()
        } else if tp.starts_with("lighting")
            || tp.starts_with("street_industry")
            || tp.contains("seating")
        {
            "proximity".into()
        } else {
            "similarity".into()
        };
    }
}

// Complete built-in curated catalog of 48+ high-craft, scale-tiered, survival-legal MC micro-details!

/// Optional user/community JSON pack file (`assets/builtin_details_pack.json` or `<root>/library/custom_details.json`)
/// hot-loaded into the Level-2 tree & vector search with per-entry fault tolerance!
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomDetailsFile {
    #[serde(default)]
    pub details: Vec<MicroDetailRecipe>,
}

struct CachedDetailsPack {
    stamp: u64,
    recipes: Vec<MicroDetailRecipe>,
}

static DETAILS_CACHE: OnceLock<RwLock<Option<CachedDetailsPack>>> = OnceLock::new();
const EMBEDDED_DETAILS_PACK_JSON: &str = include_str!("../../assets/builtin_details_pack.json");

fn file_mtime_stamp(path: &Path) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for b in path.to_string_lossy().as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    if let Ok(m) = std::fs::metadata(path) {
        h ^= m.len().rotate_left(13);
        if let Ok(t) = m.modified()
            && let Ok(d) = t.duration_since(UNIX_EPOCH)
        {
            h ^= d.as_secs().wrapping_mul(0x9e3779b97f4a7c15) ^ (d.subsec_nanos() as u64);
        }
    }
    h
}

/// Locate bundled `assets/builtin_details_pack.json` reliably across dev, tests, and standalone portable builds!
fn locate_builtin_details_pack(assets_dir: Option<&Path>, library_dir: &Path) -> Option<PathBuf> {
    let mut cands: Vec<PathBuf> = Vec::new();
    if let Some(ad) = assets_dir {
        cands.push(ad.join("builtin_details_pack.json"));
    }
    if let Some(root) = library_dir.parent() {
        cands.push(root.join("assets").join("builtin_details_pack.json"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(p0) = exe.parent() {
            cands.push(p0.join("assets").join("builtin_details_pack.json"));
        }
        if let Some(p2) = exe
            .parent()
            .and_then(|p| p.parent())
            .and_then(|p| p.parent())
        {
            cands.push(p2.join("assets").join("builtin_details_pack.json"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        cands.push(cwd.join("assets").join("builtin_details_pack.json"));
    }
    cands.into_iter().find(|p| p.is_file())
}

/// Normalize a JSON-loaded `MicroDetailRecipe`: normalize coordinates to `(0,0,0)` if needed,
/// auto-compute `size` when `[0,0,0]`, and distinguish omitted `anchor` vs explicit `[0,0,0]`!
fn normalize_loaded_recipe(mut r: MicroDetailRecipe) -> Option<MicroDetailRecipe> {
    if r.id.trim().is_empty() || r.voxels.is_empty() {
        return None;
    }
    r.id = r.id.trim().to_string();
    r.tree_path = r.tree_path.trim().trim_matches('/').to_lowercase();
    if r.tree_path.is_empty() {
        r.tree_path = "facade_arch/archways_doors".to_string();
    }
    if r.name_zh.trim().is_empty() {
        r.name_zh = r.id.replace('_', " ");
    }
    if r.name_en.trim().is_empty() {
        r.name_en = r.id.replace('_', " ");
    }
    let sc = r.scale.trim().to_lowercase();
    r.scale = match sc.as_str() {
        "micro" | "standard" | "grand" => sc,
        _ => "standard".to_string(),
    };
    let anchor_was_unset = r.anchor[0] == i32::MIN;
    let mut mnx = i32::MAX;
    let mut mny = i32::MAX;
    let mut mnz = i32::MAX;
    let mut mxx = i32::MIN;
    let mut mxy = i32::MIN;
    let mut mxz = i32::MIN;
    for v in &r.voxels {
        mnx = mnx.min(v.x);
        mny = mny.min(v.y);
        mnz = mnz.min(v.z);
        mxx = mxx.max(v.x);
        mxy = mxy.max(v.y);
        mxz = mxz.max(v.z);
    }
    if mnx != 0 || mny != 0 || mnz != 0 {
        for v in &mut r.voxels {
            v.x -= mnx;
            v.y -= mny;
            v.z -= mnz;
        }
        if !anchor_was_unset {
            r.anchor[0] -= mnx;
            r.anchor[1] -= mny;
            r.anchor[2] -= mnz;
        }
    }
    let w = (mxx - mnx + 1).max(1);
    let h = (mxy - mny + 1).max(1);
    let d = (mxz - mnz + 1).max(1);
    if r.size == [0, 0, 0] {
        r.size = [w, h, d];
    }
    let mt = r.mount.trim().to_lowercase();
    r.mount = match mt.as_str() {
        "floor" | "ceiling" | "wall" => mt,
        _ => infer_recipe_mount(&r.id, &r.tree_path),
    };
    if anchor_was_unset {
        r.anchor = default_anchor_for_mount(&r.mount, w, h, d);
    }
    if r.facing.trim().is_empty() {
        r.facing = "north".to_string();
    }
    Some(r)
}

fn parse_details_json_str_tolerant(
    raw: &str,
    source_label: &str,
    out: &mut Vec<MicroDetailRecipe>,
    id_to_idx: &mut HashMap<String, usize>,
) {
    let root: Value = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(e) => {
            eprintln!(
                "[ouranix][micro_details] warning: failed to parse {}: {}",
                source_label, e
            );
            return;
        }
    };
    let arr = root
        .get("details")
        .and_then(|v| v.as_array())
        .or_else(|| root.as_array());
    let Some(items) = arr else {
        return;
    };
    for (idx, item) in items.iter().enumerate() {
        match serde_json::from_value::<MicroDetailRecipe>(item.clone()) {
            Ok(parsed) => {
                if let Some(norm) = normalize_loaded_recipe(parsed) {
                    if let Some(&slot) = id_to_idx.get(&norm.id) {
                        out[slot] = norm;
                    } else {
                        let ni = out.len();
                        id_to_idx.insert(norm.id.clone(), ni);
                        out.push(norm);
                    }
                }
            }
            Err(e) => {
                let bad_id = item
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("<unknown>");
                eprintln!(
                    "[ouranix][micro_details] warning: skipping invalid detail #{} ('{}') in {}: {}",
                    idx, bad_id, source_label, e
                );
            }
        }
    }
}

/// Per-entry tolerant JSON details loader: one malformed item logs a warning and is skipped
/// WITHOUT invalidating the rest of the pack!
fn load_details_json_tolerant(
    path: &Path,
    out: &mut Vec<MicroDetailRecipe>,
    id_to_idx: &mut HashMap<String, usize>,
) {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return;
    };
    parse_details_json_str_tolerant(&raw, &path.display().to_string(), out, id_to_idx);
}

/// Return ALL Level-2 micro-detail recipes (built-in Rust recipes + embedded `builtin_details_pack.json` +
/// optional on-disk `<assets_dir>/builtin_details_pack.json` hot-override + `<library_dir>/custom_details.json`),
/// cached via `OnceLock` for sub-millisecond reuse!
pub fn all_detail_recipes_with_assets(
    assets_dir: Option<&Path>,
    library_dir: &Path,
) -> Vec<MicroDetailRecipe> {
    let pack_opt = locate_builtin_details_pack(assets_dir, library_dir);
    let custom_p = library_dir.join("custom_details.json");
    let pack_stamp = pack_opt.as_deref().map(file_mtime_stamp).unwrap_or(0);
    let custom_stamp = file_mtime_stamp(&custom_p);
    let mut path_hash = 0xcbf29ce484222325u64;
    if let Some(ad) = assets_dir {
        for b in ad.to_string_lossy().as_bytes() {
            path_hash ^= *b as u64;
            path_hash = path_hash.wrapping_mul(0x100000001b3);
        }
    }
    for b in library_dir.to_string_lossy().as_bytes() {
        path_hash ^= *b as u64;
        path_hash = path_hash.wrapping_mul(0x100000001b3);
    }
    let stamp = pack_stamp ^ custom_stamp.rotate_left(11) ^ path_hash.rotate_left(23);

    let cell = DETAILS_CACHE.get_or_init(|| RwLock::new(None));
    {
        let g = cell.read();
        if let Some(ref c) = *g
            && c.stamp == stamp
        {
            return c.recipes.clone();
        }
    }

    let mut out = builtin_detail_recipes();
    let mut id_to_idx: HashMap<String, usize> = out
        .iter()
        .enumerate()
        .map(|(i, r)| (r.id.clone(), i))
        .collect();
    // Always load baked-in pack first so portable/standalone builds NEVER drop recipes!
    parse_details_json_str_tolerant(
        EMBEDDED_DETAILS_PACK_JSON,
        "embedded:builtin_details_pack.json",
        &mut out,
        &mut id_to_idx,
    );
    if let Some(ref pp) = pack_opt {
        load_details_json_tolerant(pp, &mut out, &mut id_to_idx);
    }
    load_details_json_tolerant(&custom_p, &mut out, &mut id_to_idx);
    for rec in &mut out {
        enrich_atom_metadata(rec);
    }

    *cell.write() = Some(CachedDetailsPack {
        stamp,
        recipes: out.clone(),
    });
    out
}

pub fn all_detail_recipes(library_dir: &Path) -> Vec<MicroDetailRecipe> {
    all_detail_recipes_with_assets(None, library_dir)
}

mod assemble;
mod combos_sheet;
mod search_place;
#[cfg(test)]
mod tests;

use assemble::*;
pub use assemble::{AssembleDetailOpts, assemble_detail_candidates, build_grand_subvoxel_handoff};
use combos_sheet::*;
pub use combos_sheet::{discover_constrained_combos, render_details_contact_sheet};
pub use search_place::{
    DetailBlueprint, place_detail_voxels, resolve_detail_tree_path, search_detail_tree,
    search_detail_tree_over,
};
