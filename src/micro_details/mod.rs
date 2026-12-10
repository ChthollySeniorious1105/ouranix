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

fn recipe_version_compat(r: &MicroDetailRecipe, ver: McVersion) -> (bool, Vec<String>) {
    let mut subs = Vec::new();
    let mut seen = HashSet::new();
    for v in &r.voxels {
        let base = v.block.split('[').next().unwrap_or(&v.block);
        let (compat, sub) = check_version_compat(base, ver);
        if !compat && let Some(s) = sub {
            let msg = format!("{}->{}", base.strip_prefix("minecraft:").unwrap_or(base), s);
            if seen.insert(msg.clone()) && subs.len() < 6 {
                subs.push(msg);
            }
        }
    }
    (subs.is_empty(), subs)
}

fn recipe_summary_json(r: &MicroDetailRecipe, mc_ver: Option<McVersion>) -> Value {
    let mut obj = json!({
        "id": r.id,
        "name_zh": r.name_zh,
        "name_en": r.name_en,
        "tree_path": r.tree_path,
        "scale": r.scale,
        "mount": r.mount,
        "styles": r.styles,
        "size": r.size,
        "anchor": r.anchor,
        "block_count": r.voxels.len(),
        "rc": r.rc,
        "support_need": r.support_need,
        "joints": r.joints,
        "semantic_tags": r.semantic_tags,
        "gestalt_strategy": r.gestalt_strategy,
        "description_zh": r.description_zh,
        "remap_hints": r.remap_hints,
    });
    if let Some(ver) = mc_ver {
        let (compat, subs) = recipe_version_compat(r, ver);
        obj["mc_version_compatible"] = json!(compat);
        if !subs.is_empty() {
            obj["version_substitutions"] = json!(subs);
        }
    }
    obj
}

/// Fuzzy-snap an abbreviated, shorthand, or misspelled Level-2 `tree_path` to the closest valid
/// prefix node in `all` (supporting 1..4 level multi-tier paths!). Returns `(resolved_path, was_corrected)`.
pub fn resolve_detail_tree_path(all: &[MicroDetailRecipe], raw: &str) -> (String, bool) {
    let norm = raw.trim().trim_matches('/').to_lowercase();
    if norm.is_empty() {
        return (norm, false);
    }
    // Backward-compatible legacy alias redirection ONLY for consolidated leaves (keep `facade_arch/eave_dougong` unified with `east_asian_arch/chinese/dougong`)
    let aliased = match norm.as_str() {
        "facade_arch/eave_dougong" => Some("east_asian_arch/chinese/dougong"),
        _ => None,
    };
    if let Some(target) = aliased {
        return (target.to_string(), true);
    }
    let mut prefixes: BTreeSet<String> = BTreeSet::new();
    for r in all {
        let mut cur = String::new();
        for seg in r.tree_path.split('/').filter(|s| !s.is_empty()) {
            if !cur.is_empty() {
                cur.push('/');
            }
            cur.push_str(seg);
            prefixes.insert(cur.clone());
        }
    }
    if prefixes.contains(&norm) {
        return (norm, false);
    }
    let raw_tail = norm.rsplit('/').next().unwrap_or(&norm);
    let mut best_key: Option<String> = None;
    let mut best_score = i32::MAX;
    for key in &prefixes {
        let k_tail = key.rsplit('/').next().unwrap_or(key);
        if k_tail == norm || k_tail == raw_tail {
            let bonus = if key.contains(&norm) { 0 } else { 1 };
            let sc = bonus * 10 + (key.len() as i32) / 20;
            if sc < best_score {
                best_score = sc;
                best_key = Some(key.clone());
            }
            continue;
        }
        if key.ends_with(&norm) || k_tail.contains(raw_tail) || raw_tail.contains(k_tail) {
            let diff = (k_tail.chars().count() as i32 - raw_tail.chars().count() as i32).abs();
            let sc = 100 + diff;
            if sc < best_score {
                best_score = sc;
                best_key = Some(key.clone());
            }
            continue;
        }
        let d_tail = levenshtein_dist(raw_tail, k_tail);
        let d_full = levenshtein_dist(&norm, key);
        let max_tail = raw_tail.chars().count().max(k_tail.chars().count()).max(1);
        let max_full = norm.chars().count().max(key.chars().count()).max(1);
        if d_tail <= (max_tail / 2).max(2) {
            let sc = 200 + (d_tail as i32) * 10 + (d_full as i32).min(40);
            if sc < best_score {
                best_score = sc;
                best_key = Some(key.clone());
            }
        } else if d_full <= (max_full / 3).max(3) {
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

/// Universal 1..4 level multi-tier prefix tree TOC over matched Level-2 micro-detail recipes!
fn build_detail_tree_toc(
    matched: &[&MicroDetailRecipe],
    prefix: &str,
    max_depth: usize,
) -> Vec<Value> {
    let mut node_counts: BTreeMap<String, (usize, BTreeMap<String, usize>)> = BTreeMap::new();
    for r in matched {
        let mut cur = String::new();
        for seg in r.tree_path.split('/').filter(|s| !s.is_empty()) {
            if !cur.is_empty() {
                cur.push('/');
            }
            cur.push_str(seg);
            let ent = node_counts
                .entry(cur.clone())
                .or_insert_with(|| (0, BTreeMap::new()));
            ent.0 += 1;
            *ent.1.entry(r.scale.clone()).or_insert(0) += 1;
        }
    }

    fn recurse(
        counts: &BTreeMap<String, (usize, BTreeMap<String, usize>)>,
        pref: &str,
        rem_depth: usize,
    ) -> Vec<Value> {
        let base_d = if pref.is_empty() {
            0
        } else {
            pref.split('/').filter(|s| !s.is_empty()).count()
        };
        let mut out = Vec::new();
        for (path, (cnt, scales)) in counts {
            if !pref.is_empty()
                && (!path.starts_with(pref)
                    || path.len() <= pref.len()
                    || path.as_bytes()[pref.len()] != b'/')
            {
                continue;
            }
            let d = path.split('/').filter(|s| !s.is_empty()).count();
            if d == base_d + 1 {
                let (lzh, len) = detail_taxonomy_label(path);
                let mut node = json!({
                    "path": path,
                    "label_zh": lzh,
                    "label_en": len,
                    "count": cnt,
                    "scales": scales,
                });
                if rem_depth > 1 {
                    let ch = recurse(counts, path, rem_depth - 1);
                    if !ch.is_empty() {
                        node["children"] = json!(ch);
                    }
                }
                out.push(node);
            }
        }
        out
    }

    recurse(&node_counts, prefix, max_depth.clamp(1, 4))
}

fn build_recipe_haystack(r: &MicroDetailRecipe) -> String {
    format!(
        "{} {} {} {} {} {} {} {}",
        r.id.to_lowercase(),
        r.name_en.to_lowercase(),
        r.name_zh.to_lowercase(),
        r.tree_path,
        r.scale,
        r.mount,
        r.styles.join(" ").to_lowercase(),
        r.description_zh.to_lowercase()
    )
}

fn run_detail_pass<'a>(
    all: &'a [MicroDetailRecipe],
    tp_opt: Option<&str>,
    scale_f: Option<&str>,
    style_f: Option<&str>,
    mount_f: Option<&str>,
    max_size: Option<[i32; 3]>,
    q_tokens: &[String],
) -> (Vec<(&'a MicroDetailRecipe, usize, usize)>, bool) {
    let mut and_hits: Vec<(&'a MicroDetailRecipe, usize, usize)> = Vec::new();
    let mut or_hits: Vec<(&'a MicroDetailRecipe, usize, usize)> = Vec::new();

    for r in all {
        if let Some(tp) = tp_opt
            && !tp.is_empty()
            && !(r.tree_path == tp || r.tree_path.starts_with(&format!("{}/", tp)))
        {
            continue;
        }
        if let Some(sc) = scale_f
            && r.scale != sc
        {
            continue;
        }
        if let Some(st) = style_f {
            let st_syns = crate::affordance::expand_token_synonyms(st);
            let ok = r.styles.iter().any(|x| {
                let xl = x.to_lowercase();
                xl.contains(st) || st_syns.iter().any(|&s| xl.contains(s))
            }) || r.tree_path.contains(st);
            if !ok {
                continue;
            }
        }
        if let Some(mt) = mount_f
            && r.mount != mt
        {
            continue;
        }
        if let Some(ms) = max_size
            && ((ms[0] > 0 && r.size[0] > ms[0])
                || (ms[1] > 0 && r.size[1] > ms[1])
                || (ms[2] > 0 && r.size[2] > ms[2]))
        {
            continue;
        }
        if q_tokens.is_empty() {
            and_hits.push((r, 0, 0));
        } else {
            let hay = build_recipe_haystack(r);
            let (th, dh) = count_query_token_hits(&hay, q_tokens);
            if th == q_tokens.len() {
                and_hits.push((r, th, dh));
            } else if th > 0 {
                or_hits.push((r, th, dh));
            }
        }
    }

    if !and_hits.is_empty() || q_tokens.is_empty() {
        (and_hits, false)
    } else if !or_hits.is_empty() {
        (or_hits, true)
    } else {
        (Vec::new(), false)
    }
}

/// Level-2 Multi-Level Hierarchical Tree + Fuzzy Fallbacks + Scale/Style/Mount/Size Search
/// over built-in + `assets/builtin_details_pack.json` + hot-loaded `custom_details.json`!
pub fn search_detail_tree(params: &DetailSearchParams) -> Value {
    let all = all_detail_recipes(Path::new("library"));
    search_detail_tree_over(&all, params)
}

pub fn search_detail_tree_over(all: &[MicroDetailRecipe], params: &DetailSearchParams) -> Value {
    let orig_tp = params
        .tree_path
        .as_deref()
        .map(|s| s.trim().trim_matches('/').to_lowercase());
    let (resolved_tp, tp_was_corrected) = match orig_tp.as_deref() {
        Some(raw) if !raw.is_empty() => {
            let (res, corr) = resolve_detail_tree_path(all, raw);
            (Some(res), corr)
        }
        Some("") => (Some(String::new()), false),
        _ => (None, false),
    };

    let mut eff_tp = resolved_tp.clone();
    let mut eff_scale = params
        .scale
        .as_deref()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty());
    let mut eff_style = params
        .style
        .as_deref()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty());
    let mut eff_mount = params
        .mount
        .as_deref()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty());
    let mut eff_max_size = params.max_size;
    let q_tokens: Vec<String> = params
        .query
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_lowercase()
        .split_whitespace()
        .map(|s| s.to_string())
        .collect();

    let mut relaxed_filters: Vec<String> = Vec::new();
    let (mut scored, mut used_or) = run_detail_pass(
        all,
        eff_tp.as_deref(),
        eff_scale.as_deref(),
        eff_style.as_deref(),
        eff_mount.as_deref(),
        eff_max_size,
        &q_tokens,
    );

    // Progressive Constraint Relaxation on 0 hits (`max_size` -> `style` -> `scale` -> `mount` -> parent `tree_path` -> drop `tree_path`)
    let has_relaxable = eff_max_size.is_some()
        || eff_style.is_some()
        || eff_scale.is_some()
        || eff_mount.is_some()
        || eff_tp.as_deref().is_some_and(|s| !s.is_empty());

    if scored.is_empty() && has_relaxable {
        if eff_max_size.is_some() {
            eff_max_size = None;
            relaxed_filters.push("max_size".to_string());
            let (s2, u2) = run_detail_pass(
                all,
                eff_tp.as_deref(),
                eff_scale.as_deref(),
                eff_style.as_deref(),
                eff_mount.as_deref(),
                eff_max_size,
                &q_tokens,
            );
            scored = s2;
            used_or = u2;
        }
        if scored.is_empty() && eff_style.is_some() {
            eff_style = None;
            relaxed_filters.push("style".to_string());
            let (s2, u2) = run_detail_pass(
                all,
                eff_tp.as_deref(),
                eff_scale.as_deref(),
                eff_style.as_deref(),
                eff_mount.as_deref(),
                eff_max_size,
                &q_tokens,
            );
            scored = s2;
            used_or = u2;
        }
        if scored.is_empty() && eff_scale.is_some() {
            eff_scale = None;
            relaxed_filters.push("scale".to_string());
            let (s2, u2) = run_detail_pass(
                all,
                eff_tp.as_deref(),
                eff_scale.as_deref(),
                eff_style.as_deref(),
                eff_mount.as_deref(),
                eff_max_size,
                &q_tokens,
            );
            scored = s2;
            used_or = u2;
        }
        if scored.is_empty() && eff_mount.is_some() {
            eff_mount = None;
            relaxed_filters.push("mount".to_string());
            let (s2, u2) = run_detail_pass(
                all,
                eff_tp.as_deref(),
                eff_scale.as_deref(),
                eff_style.as_deref(),
                eff_mount.as_deref(),
                eff_max_size,
                &q_tokens,
            );
            scored = s2;
            used_or = u2;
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
            let (s2, u2) = run_detail_pass(
                all,
                eff_tp.as_deref(),
                eff_scale.as_deref(),
                eff_style.as_deref(),
                eff_mount.as_deref(),
                eff_max_size,
                &q_tokens,
            );
            scored = s2;
            used_or = u2;
        }
        if scored.is_empty()
            && eff_tp.as_deref().is_some_and(|s| !s.is_empty())
            && !q_tokens.is_empty()
        {
            relaxed_filters.push("tree_path->all".to_string());
            eff_tp = Some(String::new());
            let (s2, u2) = run_detail_pass(
                all,
                eff_tp.as_deref(),
                eff_scale.as_deref(),
                eff_style.as_deref(),
                eff_mount.as_deref(),
                eff_max_size,
                &q_tokens,
            );
            scored = s2;
            used_or = u2;
        }
    }

    scored.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| b.2.cmp(&a.2))
            .then_with(|| a.0.id.cmp(&b.0.id))
    });
    let matched: Vec<&MicroDetailRecipe> = scored.into_iter().map(|(r, _, _)| r).collect();

    let tp_prefix = eff_tp.as_deref().unwrap_or("");
    let depth = if params.depth == 0 {
        2
    } else {
        params.depth.clamp(1, 4)
    };
    let tree_nodes = build_detail_tree_toc(&matched, tp_prefix, depth);

    let lim = if params.limit == 0 {
        24
    } else {
        params.limit.clamp(1, 100)
    };
    let return_details: Vec<Value> = match eff_tp.as_deref() {
        Some("")
            if q_tokens.is_empty()
                && params.scale.is_none()
                && params.style.is_none()
                && params.mount.is_none()
                && params.max_size.is_none() =>
        {
            Vec::new()
        }
        _ => matched
            .iter()
            .skip(params.offset)
            .take(lim)
            .map(|r| recipe_summary_json(r, params.mc_version))
            .collect(),
    };

    let mut resp = json!({
        "mode": "level2_micro_detail_tree",
        "total_catalog": all.len(),
        "total_matched": matched.len(),
        "offset": params.offset,
        "returned": return_details.len(),
    });
    if let Some(ref tp) = eff_tp {
        resp["tree_path"] = json!(tp);
        if !tp.is_empty() {
            let (lzh, len) = detail_taxonomy_label(tp);
            resp["node_label_zh"] = json!(lzh);
            resp["node_label_en"] = json!(len);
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
    if let Some(ver) = params.mc_version {
        resp["mc_version"] = json!(ver.as_str());
    }
    if !tree_nodes.is_empty() {
        resp["tree"] = json!(tree_nodes);
    }
    if !return_details.is_empty() {
        resp["details"] = json!(return_details);
    }
    if params.scale.as_deref() == Some("grand") {
        resp["subvoxel_tip"] = json!(
            "For monumental >4-block grand-scale capitals, arches, moldings & ornate reliefs, pair these recipes with `ouranix_eval_sculpt(subvoxel_scale=2|4)` for continuous curved geometry!"
        );
    }
    resp["tip"] = json!(
        "Preview any matching ids via `ouranix_template(action='preview_details', ids=[...])` (numbered 3x3 Contact Sheet PNG), or place directly with `ouranix_template(action='place_detail', id='...', x=..., y=..., z=..., palette_remap={...})`. For bespoke inventions, use `action='assemble_detail'` or `action='discover_combos'`!"
    );
    resp
}

pub struct DetailBlueprint<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub voxels: &'a [DetailVoxel],
    pub size: [i32; 3],
    pub anchor: [i32; 3],
}

/// Place a MicroDetailRecipe (or custom voxel list from `assemble_detail` / `discover_combos`) into `world`
/// with full `palette_remap`, `rotate_y`, `mirror_x/z`, mount-aware `auto_ground` (`floor | ceiling | wall`),
/// MC version canonicalization, transparent `remapped_fallbacks` reporting, and atomic Undo!
pub fn place_detail_voxels(
    world: &mut World,
    bp: &DetailBlueprint<'_>,
    targets: &[(i32, i32, i32, i32)], // (wx, wy, wz, extra_rotate_y)
    opts: &PlaceDetailOptions,
) -> Result<(PlaceDetailReport, HashSet<(i32, i32)>), String> {
    let DetailBlueprint {
        id: detail_id,
        name: detail_name,
        voxels,
        size,
        anchor,
    } = *bp;
    if voxels.is_empty() {
        return Err("Detail voxel list is empty".into());
    }
    if targets.is_empty() {
        return Err("No target placement coordinates specified".into());
    }

    let mount_eff = match opts.mount.trim().to_lowercase().as_str() {
        "ceiling" => "ceiling",
        "wall" => "wall",
        _ => "floor",
    };

    let tx_label = format!("Place detail '{}'", detail_id);
    world.begin_tx(&tx_label, false);
    let mut dirty = HashSet::new();
    let mut blocks_placed = 0usize;
    let mut auto_mount_snapped = false;
    let mut seen_fallbacks: HashSet<(String, String)> = HashSet::new();
    let mut remapped_fallbacks: Vec<RemapFallbackEntry> = Vec::new();
    let mut mnx = i32::MAX;
    let mut mny = i32::MAX;
    let mut mnz = i32::MAX;
    let mut mxx = i32::MIN;
    let mut mxy = i32::MIN;
    let mut mxz = i32::MIN;

    for &(tx, ty, tz, extra_rot) in targets {
        let mut total_rot = (opts.rotate_y + extra_rot).rem_euclid(360);
        let mut turns_cw = (total_rot / 90).rem_euclid(4);
        let (ax, az) = transform_local_xz(
            anchor[0],
            anchor[2],
            size[0],
            size[2],
            turns_cw,
            opts.mirror_x,
            opts.mirror_z,
        );
        let mut ox = tx - ax;
        let mut oy = ty - anchor[1];
        let mut oz = tz - az;

        if opts.auto_ground {
            let is_solid_wall = |w: &World, x: i32, y: i32, z: i32| -> bool {
                let bid = w.get_id(x, y, z);
                if bid == 0 {
                    return false;
                }
                let vis = w.palette.vis(bid);
                vis.is_full_cube && !vis.transparent && !vis.is_water
            };
            let is_solid_ceil = |w: &World, x: i32, y: i32, z: i32| -> bool {
                let bid = w.get_id(x, y, z);
                if bid == 0 {
                    return false;
                }
                let vis = w.palette.vis(bid);
                !vis.is_water && (vis.is_full_cube || !vis.transparent)
            };
            match mount_eff {
                "ceiling" => {
                    // Scan upward up to 24 blocks for solid ceiling block above (tx, ty, tz)
                    let mut found_ceil: Option<i32> = None;
                    for scan_y in ty..=(ty + 24) {
                        if is_solid_ceil(world, tx, scan_y, tz) {
                            found_ceil = Some(scan_y);
                            break;
                        }
                    }
                    if let Some(ceil_y) = found_ceil {
                        oy = ceil_y - size[1];
                        auto_mount_snapped = true;
                    }
                }
                "wall" => {
                    // Scan 4 cardinal directions (dist 1..=3) for adjacent SOLID FULL backing wall!
                    // Default recipe back is +Z (facing north/-Z -> rot=0).
                    // Backing wall dir (dx, dz) -> outward-facing rotation:
                    //   S (+Z): rot=0 | W (-X): rot=90 | N (-Z): rot=180 | E (+X): rot=270
                    const WALL_DIRS: &[(i32, i32, i32)] =
                        &[(0, 1, 0), (-1, 0, 90), (0, -1, 180), (1, 0, 270)];
                    let mut found_wall: Option<(i32, i32, i32, i32, i32)> = None;
                    'wall_scan: for dist in 1..=3 {
                        for &(dx, dz, wrot) in WALL_DIRS {
                            let wx = tx + dx * dist;
                            let wz = tz + dz * dist;
                            if is_solid_wall(world, wx, ty, wz)
                                || is_solid_wall(world, wx, ty + 1, wz)
                            {
                                found_wall = Some((wx, wz, dx, dz, wrot));
                                break 'wall_scan;
                            }
                        }
                    }
                    if let Some((wx, wz, dx, dz, wrot)) = found_wall {
                        if opts.rotate_y == 0 && extra_rot == 0 {
                            total_rot = wrot;
                            turns_cw = (total_rot / 90).rem_euclid(4);
                        }
                        let wall_ax = anchor[0].clamp(0, (size[0] - 1).max(0));
                        let wall_az = anchor[2].clamp(0, (size[2] - 1).max(0));
                        let (bx, bz) = transform_local_xz(
                            wall_ax,
                            wall_az,
                            size[0],
                            size[2],
                            turns_cw,
                            opts.mirror_x,
                            opts.mirror_z,
                        );
                        ox = (wx - dx) - bx;
                        oz = (wz - dz) - bz;
                        oy = ty - anchor[1];
                        auto_mount_snapped = true;
                    }
                }
                _ => {
                    let eff_y = world.surface_y(tx, tz, None) + 1;
                    oy = eff_y - anchor[1];
                    auto_mount_snapped = true;
                }
            }
        }

        for v in voxels {
            let (rx, rz) = transform_local_xz(
                v.x,
                v.z,
                size[0],
                size[2],
                turns_cw,
                opts.mirror_x,
                opts.mirror_z,
            );
            let wx = ox + rx;
            let wy = oy + v.y;
            let wz = oz + rz;

            let remapped = apply_palette_remap(&v.block, &opts.palette_remap);
            let transformed =
                transform_block_spec(&remapped, turns_cw, opts.mirror_x, opts.mirror_z);
            let (canon, _) = world.palette.normalize_spec(&transformed);

            // Track any base-block fallback substitution done by `normalize_spec` (e.g. missing family variant or version downgrade)
            let req_base = transformed
                .split('[')
                .next()
                .unwrap_or(&transformed)
                .trim()
                .strip_prefix("minecraft:")
                .unwrap_or(transformed.split('[').next().unwrap_or(&transformed).trim())
                .to_lowercase();
            let canon_base = canon
                .split('[')
                .next()
                .unwrap_or(&canon)
                .trim()
                .strip_prefix("minecraft:")
                .unwrap_or(canon.split('[').next().unwrap_or(&canon).trim())
                .to_lowercase();
            if !req_base.is_empty()
                && !canon_base.is_empty()
                && req_base != canon_base
                && !(req_base == "chain" && canon_base == "iron_chain")
                && seen_fallbacks.insert((req_base.clone(), canon_base.clone()))
            {
                let reason = if !opts.palette_remap.is_empty() {
                    "palette_remap_missing_family_variant"
                } else {
                    "canonical_or_version_fallback"
                };
                remapped_fallbacks.push(RemapFallbackEntry {
                    requested: req_base,
                    normalized_to: canon_base,
                    reason: reason.to_string(),
                });
            }

            let bid = world.palette.get_or_insert(&canon);
            world.set_id(wx, wy, wz, bid);
            dirty.insert((wx >> 4, wz >> 4));
            blocks_placed += 1;
            mnx = mnx.min(wx);
            mny = mny.min(wy);
            mnz = mnz.min(wz);
            mxx = mxx.max(wx);
            mxy = mxy.max(wy);
            mxz = mxz.max(wz);
        }
    }

    if opts.auto_resolve && blocks_placed > 0 {
        let _ = crate::resolve::resolve_world(
            world,
            Some([mnx - 1, mny - 1, mnz - 1, mxx + 1, mxy + 1, mxz + 1]),
            false,
            true,
            true,
        );
    }
    world.commit_tx();

    let bounds = if blocks_placed > 0 {
        Some([mnx, mny, mnz, mxx, mxy, mxz])
    } else {
        None
    };
    Ok((
        PlaceDetailReport {
            detail_id: detail_id.to_string(),
            detail_name: detail_name.to_string(),
            instances: targets.len(),
            blocks_placed,
            bounds,
            mount_used: mount_eff.to_string(),
            auto_mount_snapped,
            remapped_fallbacks,
        },
        dirty,
    ))
}

fn lab_dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dl = a[0] - b[0];
    let da = a[1] - b[1];
    let db = a[2] - b[2];
    (dl * dl + da * da + db * db).sqrt()
}

fn entry_matches_color_str(e: &AffordanceEntry, color: &str) -> bool {
    let cl = color.trim().to_lowercase();
    if cl.is_empty() {
        return true;
    }
    e.tree_paths.iter().any(|p| p.contains(&cl))
        || e.id.to_lowercase().contains(&cl)
        || e.tags.iter().any(|t| t.contains(&cl))
}

/// Choose a clean legal blockstate for a Level-1 AffordanceEntry when placed in a slot role!
fn state_for_slot(entry: &AffordanceEntry, role: &str) -> String {
    let base = entry.id.strip_prefix("minecraft:").unwrap_or(&entry.id);
    if base == "lantern"
        || base == "soul_lantern"
        || (base.ends_with("_lantern") && base != "sea_lantern" && base != "jack_o_lantern")
    {
        if role.contains("hang") {
            return format!("{}[hanging=true]", base);
        }
        return format!("{}[hanging=false]", base);
    }
    if base.ends_with("_leaves") {
        return format!("{}[persistent=true]", base);
    }
    if base == "grindstone" {
        if role.contains("hang") {
            return "grindstone[face=ceiling,facing=north]".to_string();
        }
        if role.contains("wall") || role.contains("arm") || role.contains("bracket") {
            return "grindstone[face=wall,facing=north]".to_string();
        }
        return "grindstone[face=floor,facing=north]".to_string();
    }
    if base == "bell" {
        if role.contains("hang") {
            return "bell[attachment=ceiling]".to_string();
        }
        return "bell[attachment=floor]".to_string();
    }
    if base.ends_with("lightning_rod") {
        if role.contains("arm") || role.contains("horiz") {
            return format!("{}[facing=north]", base);
        }
        return format!("{}[facing=up]", base);
    }
    if base.ends_with("chain") {
        if role.contains("arm") || role.contains("horiz") {
            return format!("{}[axis=z]", base);
        }
        return format!("{}[axis=y]", base);
    }
    if base.ends_with("_slab") {
        if role.contains("top") || role.contains("cap") || role.contains("arm") {
            return format!("{}[type=top]", base);
        }
        return format!("{}[type=bottom]", base);
    }
    if base.ends_with("_stairs") {
        if role.contains("capital")
            || role.contains("corbel")
            || role.contains("bracket")
            || role.contains("top")
        {
            return format!("{}[facing=south,half=top]", base);
        }
        return format!("{}[facing=south,half=bottom]", base);
    }
    if base.ends_with("_trapdoor") {
        if role.contains("wall") || role.contains("shutter") || role.contains("back") {
            return format!("{}[facing=north,open=true]", base);
        }
        return format!("{}[facing=north,half=top,open=false]", base);
    }
    if base == "candle" || base.ends_with("_candle") {
        return format!("{}[candles=3,lit=true]", base);
    }
    if base == "campfire" || base == "soul_campfire" {
        return format!("{}[lit=true]", base);
    }
    if base == "lever" {
        if role.contains("wall") {
            return "lever[face=wall,facing=north]".to_string();
        }
        return "lever[face=floor,facing=north]".to_string();
    }
    base.to_string()
}

/// Build an executable Grand-Scale / >4-block Sub-Voxel & Parametric Structure Handoff template (Item 6).
pub fn build_grand_subvoxel_handoff(
    query: &str,
    scale: &str,
    max_size: Option<[i32; 3]>,
) -> Option<Value> {
    let ql = query.trim().to_lowercase();
    let is_grand_size = max_size.is_some_and(|s| s[0] > 4 || s[1] > 4 || s[2] > 4);
    let is_grand_kw = ql.contains("grand")
        || ql.contains("cathedral")
        || ql.contains("palace")
        || ql.contains("monumental")
        || ql.contains("宏大")
        || ql.contains("大教堂")
        || ql.contains("殿堂")
        || ql.contains("大型");
    if scale != "grand" && !is_grand_size && !is_grand_kw {
        return None;
    }
    let span = max_size.map(|s| s[0].max(5)).unwrap_or(7);
    let height = max_size.map(|s| s[1].max(6)).unwrap_or(9);
    Some(json!({
        "reason": "Target scale is 'grand' or exceeds 4 blocks: combine Level-1/2 details with continuous 2x Sub-Voxel curved geometry or parametric vault/roof solvers for museum-grade sculptural relief.",
        "recommended_eval_sculpt": {
            "tool": "ouranix_eval_sculpt",
            "arguments": {
                "subvoxel_scale": 2,
                "label": format!("Grand sculpted detail: {}", if query.trim().is_empty() { "arch_molding" } else { query.trim() }),
                "code": format!(
                    "let r = {}.0; for x in -{}..={} {{ for y in 0..={} {{ let d = ((x*x) as f64 + ((y - {})*(y - {})) as f64).sqrt(); if d >= r - 1.4 && d <= r + 0.5 {{ set(x, y, 0, \"deepslate_bricks\"); }} }} }}",
                    span, span, span, height * 2, height, height
                )
            }
        },
        "recommended_parametric_structure": {
            "tool": "ouranix_build_structure",
            "arguments": {
                "type": "parametric_vault",
                "width": span,
                "height": height,
                "depth": span,
                "rib_material": "deepslate_bricks",
                "web_material": "stone_bricks"
            }
        }
    }))
}

/// Level-2 Reverse Slot-Assembly Synthesizer (`assemble_detail`) with v1.0.7 Hardenings:
/// - Expanded horizontal & wall-mounted topologies (chair/sofa, table/desk, bookshelf alcove, window frame,
///   fireplace hearth, shop sign, balustrade railing, wheeled cart + classic vertical/hanging/wall fixtures)
/// - Survival gravity anti-collapse guard (hard-forbids gravity blocks in non-floor/upper/hanging/wall slots)
/// - MC multi-version compatibility filtering (`mc_version`)
/// - Executable grand-scale / >4-block `subvoxel_handoff` guidance
pub struct AssembleDetailOpts<'a> {
    pub query: &'a str,
    pub scale: &'a str,
    pub color_hint: Option<&'a str>,
    pub explicit_slots: &'a [String],
    pub count: usize,
    pub seed: u64,
    pub mc_version: Option<McVersion>,
    pub max_size: Option<[i32; 3]>,
}

pub fn assemble_detail_candidates(
    idx: &AffordanceIndex,
    opts: &AssembleDetailOpts<'_>,
) -> (Vec<MicroDetailRecipe>, Value) {
    let AssembleDetailOpts {
        query,
        scale,
        color_hint,
        explicit_slots,
        count,
        seed,
        mc_version,
        max_size,
    } = *opts;
    let ql = query.trim().to_lowercase();
    let sc = if scale.trim().is_empty() {
        "micro"
    } else {
        scale.trim()
    };
    let target_n = count.clamp(1, 9);

    // Determine assembly topology + per-slot Level-1 tree branches!
    // Each slot = (dx, dy, dz, role_hint, tree_branch_path)
    type AssemblySlotSpec<'a> = (i32, i32, i32, &'a str, String);
    let (archetype_name, slot_specs): (&str, Vec<AssemblySlotSpec<'_>>) = if !explicit_slots
        .is_empty()
    {
        let mut parsed = Vec::new();
        for (i, raw) in explicit_slots.iter().enumerate() {
            let (role_lbl, branch) = match raw.split_once(':') {
                Some((r, b)) => (r.trim(), b.trim().trim_matches('/').to_string()),
                None => ("part", raw.trim().trim_matches('/').to_string()),
            };
            let resolved_branch = if branch.contains('/') {
                branch
            } else {
                match branch.as_str() {
                    "pedestal" | "base" | "column_base" => "by_role/structural/column_base".into(),
                    "post" | "shaft" | "column_shaft" => "by_role/structural/column_shaft".into(),
                    "rod" | "thin_rod" | "chain" | "pipe" => {
                        "by_shape/slender_linear/thin_rod".into()
                    }
                    "bracket" | "corbel" | "arm" => "by_role/structural/corbel_bracket".into(),
                    "lamp" | "hanging_lamp" => "by_role/lighting_heat/hanging_lamp".into(),
                    "standing_lamp" | "globe" => "by_role/lighting_heat/standing_lamp".into(),
                    "finial" | "tip" | "spire" => "by_role/structural/roof_finial".into(),
                    "basin" | "pot" => "by_role/furniture_prop/container_basin".into(),
                    "valve" | "switch" => "by_role/mechanical_industrial/valve_switch".into(),
                    "wheel" | "pulley" => "by_role/mechanical_industrial/wheel_pulley".into(),
                    "seat" | "chair" => "by_role/furniture_prop/seat_surface".into(),
                    "table" | "top" => "by_role/furniture_prop/table_top".into(),
                    "shelf" | "bookshelf" => "by_role/surface_face/empty_shelf".into(),
                    "railing" | "grille" => "by_role/structural/railing_grille".into(),
                    "panel" | "shutter" => "by_role/surface_face/wood_panel".into(),
                    _ => format!("by_role/structural/{}", branch),
                }
            };
            let role_s: &'static str = if role_lbl.contains("hang") {
                "hang"
            } else if role_lbl.contains("arm") || role_lbl.contains("bracket") {
                "arm"
            } else if role_lbl.contains("wall") {
                "wall_bracket"
            } else if role_lbl.contains("cap") || role_lbl.contains("top") {
                "top"
            } else {
                "stack"
            };
            parsed.push((0, i as i32, 0, role_s, resolved_branch));
        }
        ("custom_slots", parsed)
    } else if ql.contains("chair")
        || ql.contains("sofa")
        || ql.contains("bench")
        || ql.contains("seat")
        || ql.contains("stool")
        || ql.contains("椅")
        || ql.contains("沙发")
        || ql.contains("长椅")
        || ql.contains("凳")
    {
        (
            "chair_sofa_bench",
            vec![
                (
                    0,
                    0,
                    0,
                    "seat",
                    "by_role/furniture_prop/seat_surface".into(),
                ),
                (
                    -1,
                    0,
                    0,
                    "wall_arm",
                    "by_shape/partial_solid/thin_panel".into(),
                ),
                (
                    1,
                    0,
                    0,
                    "wall_arm",
                    "by_shape/partial_solid/thin_panel".into(),
                ),
                (
                    0,
                    1,
                    1,
                    "wall_back",
                    "by_role/surface_face/wood_panel".into(),
                ),
            ],
        )
    } else if ql.contains("table")
        || ql.contains("desk")
        || ql.contains("counter")
        || ql.contains("bar")
        || ql.contains("桌")
        || ql.contains("吧台")
        || ql.contains("柜台")
        || ql.contains("书案")
    {
        (
            "table_desk_counter",
            vec![
                (-1, 0, 0, "base", "by_shape/slender_linear/wall_post".into()),
                (1, 0, 0, "base", "by_shape/slender_linear/wall_post".into()),
                (
                    -1,
                    1,
                    0,
                    "top_slab",
                    "by_role/furniture_prop/table_top".into(),
                ),
                (
                    0,
                    1,
                    0,
                    "top_slab",
                    "by_role/furniture_prop/table_top".into(),
                ),
                (
                    1,
                    1,
                    0,
                    "top_slab",
                    "by_role/furniture_prop/table_top".into(),
                ),
            ],
        )
    } else if ql.contains("bookshelf")
        || ql.contains("shelf")
        || ql.contains("cabinet")
        || ql.contains("alcove")
        || ql.contains("library")
        || ql.contains("书架")
        || ql.contains("书柜")
        || ql.contains("壁龛")
        || ql.contains("收纳")
    {
        (
            "bookshelf_wall_alcove",
            vec![
                (-1, 0, 1, "base", "by_role/surface_face/wood_panel".into()),
                (0, 0, 1, "base", "by_role/surface_face/empty_shelf".into()),
                (1, 0, 1, "base", "by_role/surface_face/wood_panel".into()),
                (
                    0,
                    1,
                    1,
                    "wall_shelf",
                    "by_role/surface_face/empty_shelf".into(),
                ),
                (
                    -1,
                    2,
                    0,
                    "top_cornice",
                    "by_shape/partial_solid/half_slab".into(),
                ),
                (
                    0,
                    2,
                    0,
                    "top_cornice",
                    "by_shape/partial_solid/half_slab".into(),
                ),
                (
                    1,
                    2,
                    0,
                    "top_cornice",
                    "by_shape/partial_solid/half_slab".into(),
                ),
            ],
        )
    } else if ql.contains("window")
        || ql.contains("mullion")
        || ql.contains("shutter")
        || ql.contains("lancet")
        || ql.contains("dormer")
        || ql.contains("窗")
        || ql.contains("百叶")
    {
        (
            "window_frame_shutter",
            vec![
                (
                    -1,
                    0,
                    0,
                    "wall_sill",
                    "by_shape/partial_solid/stair_step".into(),
                ),
                (
                    0,
                    0,
                    0,
                    "wall_sill",
                    "by_shape/partial_solid/half_slab".into(),
                ),
                (
                    1,
                    0,
                    0,
                    "wall_sill",
                    "by_shape/partial_solid/stair_step".into(),
                ),
                (
                    -1,
                    1,
                    0,
                    "wall_shutter",
                    "by_shape/partial_solid/thin_panel".into(),
                ),
                (0, 1, 1, "wall_glass", "by_role/window_glazing".into()),
                (
                    1,
                    1,
                    0,
                    "wall_shutter",
                    "by_shape/partial_solid/thin_panel".into(),
                ),
                (
                    -1,
                    2,
                    0,
                    "top_lintel",
                    "by_shape/partial_solid/stair_step".into(),
                ),
                (
                    0,
                    2,
                    0,
                    "top_lintel",
                    "by_shape/partial_solid/half_slab".into(),
                ),
                (
                    1,
                    2,
                    0,
                    "top_lintel",
                    "by_shape/partial_solid/stair_step".into(),
                ),
            ],
        )
    } else if ql.contains("fireplace")
        || ql.contains("hearth")
        || ql.contains("stove")
        || ql.contains("forge")
        || ql.contains("壁炉")
        || ql.contains("炉膛")
        || ql.contains("炉灶")
        || ql.contains("锻炉")
    {
        (
            "fireplace_hearth_mantel",
            vec![
                (-1, 0, 1, "base", "by_shape/slender_linear/wall_post".into()),
                (
                    0,
                    0,
                    1,
                    "base_fire",
                    "by_role/lighting_heat/hearth_glow".into(),
                ),
                (1, 0, 1, "base", "by_shape/slender_linear/wall_post".into()),
                (
                    -1,
                    1,
                    1,
                    "wall_jamb",
                    "by_shape/slender_linear/wall_post".into(),
                ),
                (
                    0,
                    1,
                    0,
                    "wall_grille",
                    "by_role/structural/railing_grille".into(),
                ),
                (
                    1,
                    1,
                    1,
                    "wall_jamb",
                    "by_shape/slender_linear/wall_post".into(),
                ),
                (
                    -1,
                    2,
                    0,
                    "top_mantel",
                    "by_shape/partial_solid/stair_step".into(),
                ),
                (
                    0,
                    2,
                    0,
                    "top_mantel",
                    "by_shape/partial_solid/half_slab".into(),
                ),
                (
                    1,
                    2,
                    0,
                    "top_mantel",
                    "by_shape/partial_solid/stair_step".into(),
                ),
            ],
        )
    } else if ql.contains("sign")
        || ql.contains("plaque")
        || ql.contains("shop")
        || ql.contains("signboard")
        || ql.contains("招牌")
        || ql.contains("指示牌")
        || ql.contains("牌匾")
        || ql.contains("挂牌")
    {
        (
            "wall_shop_sign",
            vec![
                (
                    0,
                    1,
                    2,
                    "wall_bracket",
                    "by_role/structural/corbel_bracket".into(),
                ),
                (
                    0,
                    1,
                    1,
                    "arm_horiz",
                    "by_shape/slender_linear/wall_post".into(),
                ),
                (
                    0,
                    1,
                    0,
                    "arm_horiz",
                    "by_shape/slender_linear/thin_rod".into(),
                ),
                (
                    0,
                    0,
                    1,
                    "hang_sign",
                    "by_shape/sculpted_object/hanging_body".into(),
                ),
                (0, 0, 0, "hang", "by_role/lighting_heat/hanging_lamp".into()),
            ],
        )
    } else if ql.contains("railing")
        || ql.contains("balustrade")
        || ql.contains("parapet")
        || ql.contains("fence")
        || ql.contains("护栏")
        || ql.contains("栏杆")
        || ql.contains("扶手")
        || ql.contains("矮墙")
    {
        (
            "balustrade_railing",
            vec![
                (-1, 0, 0, "base", "by_shape/slender_linear/wall_post".into()),
                (
                    0,
                    0,
                    0,
                    "rail_grille",
                    "by_role/structural/railing_grille".into(),
                ),
                (1, 0, 0, "base", "by_shape/slender_linear/wall_post".into()),
                (
                    -1,
                    1,
                    0,
                    "top_cap",
                    "by_shape/partial_solid/half_slab".into(),
                ),
                (
                    0,
                    1,
                    0,
                    "top_cap",
                    "by_shape/partial_solid/half_slab".into(),
                ),
                (
                    1,
                    1,
                    0,
                    "top_cap",
                    "by_shape/partial_solid/half_slab".into(),
                ),
            ],
        )
    } else if ql.contains("wheel")
        || ql.contains("cart")
        || ql.contains("carriage")
        || ql.contains("cannon")
        || ql.contains("车")
        || ql.contains("手推车")
        || ql.contains("轮")
        || ql.contains("炮架")
    {
        (
            "wheeled_cart_chassis",
            vec![
                (
                    -1,
                    0,
                    0,
                    "base_wheel",
                    "by_role/mechanical_industrial/wheel_pulley".into(),
                ),
                (0, 0, 0, "base", "by_shape/partial_solid/half_slab".into()),
                (
                    1,
                    0,
                    0,
                    "base_wheel",
                    "by_role/mechanical_industrial/wheel_pulley".into(),
                ),
                (
                    0,
                    1,
                    0,
                    "top_cargo",
                    "by_role/furniture_prop/container_basin".into(),
                ),
            ],
        )
    } else if ql.contains("dougong")
        || ql.contains("eave")
        || ql.contains("斗拱")
        || ql.contains("飞檐")
        || ql.contains("雀替")
    {
        (
            "east_asian_dougong_bracket",
            vec![
                (
                    0,
                    0,
                    1,
                    "wall_post",
                    "by_role/structural/column_shaft".into(),
                ),
                (
                    0,
                    1,
                    1,
                    "wall_bracket",
                    "by_role/structural/corbel_bracket".into(),
                ),
                (
                    0,
                    1,
                    0,
                    "corbel_step",
                    "by_shape/partial_solid/stair_step".into(),
                ),
                (
                    -1,
                    2,
                    0,
                    "top_eave",
                    "by_shape/partial_solid/half_slab".into(),
                ),
                (
                    0,
                    2,
                    0,
                    "top_eave",
                    "by_shape/partial_solid/half_slab".into(),
                ),
                (
                    1,
                    2,
                    0,
                    "top_eave",
                    "by_shape/partial_solid/half_slab".into(),
                ),
            ],
        )
    } else if ql.contains("neon")
        || ql.contains("cyber")
        || ql.contains("holo")
        || ql.contains("霓虹")
        || ql.contains("赛博")
        || ql.contains("全息")
    {
        (
            "cyber_wall_neon_sign",
            vec![
                (
                    0,
                    0,
                    1,
                    "wall_mount",
                    "by_role/mechanical_industrial/pipe_rod".into(),
                ),
                (
                    0,
                    2,
                    1,
                    "wall_mount",
                    "by_role/mechanical_industrial/pipe_rod".into(),
                ),
                (0, 0, 0, "wall_glass", "by_role/window_glazing".into()),
                (
                    0,
                    1,
                    0,
                    "stand",
                    "by_role/lighting_heat/standing_lamp".into(),
                ),
                (0, 2, 0, "wall_glass", "by_role/window_glazing".into()),
            ],
        )
    } else if ql.contains("canopy")
        || ql.contains("awning")
        || ql.contains("hvac")
        || ql.contains("雨棚")
        || ql.contains("空调")
    {
        (
            "modern_wall_canopy_unit",
            vec![
                (
                    -1,
                    0,
                    1,
                    "wall_back",
                    "by_role/surface_face/metal_plate_vent".into(),
                ),
                (
                    0,
                    0,
                    1,
                    "wall_back",
                    "by_role/surface_face/metal_plate_vent".into(),
                ),
                (
                    1,
                    0,
                    1,
                    "wall_back",
                    "by_role/surface_face/metal_plate_vent".into(),
                ),
                (
                    -1,
                    0,
                    0,
                    "top_cap",
                    "by_shape/partial_solid/half_slab".into(),
                ),
                (
                    0,
                    0,
                    0,
                    "top_cap",
                    "by_shape/partial_solid/half_slab".into(),
                ),
                (
                    1,
                    0,
                    0,
                    "top_cap",
                    "by_shape/partial_solid/half_slab".into(),
                ),
            ],
        )
    } else if ql.contains("altar")
        || ql.contains("rune")
        || ql.contains("magic")
        || ql.contains("arcane")
        || ql.contains("祭坛")
        || ql.contains("法阵")
        || ql.contains("魔法")
    {
        (
            "arcane_rune_pedestal",
            vec![
                (-1, 0, 0, "base", "by_role/structural/column_base".into()),
                (
                    0,
                    0,
                    0,
                    "base",
                    "by_role/furniture_prop/reading_desk".into(),
                ),
                (1, 0, 0, "base", "by_role/structural/column_base".into()),
                (
                    -1,
                    1,
                    0,
                    "stand",
                    "by_role/lighting_heat/standing_lamp".into(),
                ),
                (
                    1,
                    1,
                    0,
                    "stand",
                    "by_role/lighting_heat/standing_lamp".into(),
                ),
            ],
        )
    } else if ql.contains("chandelier") || ql.contains("pendant") || ql.contains("吊灯") {
        (
            "hanging_pendant_lamp",
            vec![
                (
                    0,
                    2,
                    0,
                    "hang_rod",
                    "by_shape/slender_linear/thin_rod".into(),
                ),
                (
                    0,
                    1,
                    0,
                    "hang_mid",
                    "by_role/structural/corbel_bracket".into(),
                ),
                (0, 0, 0, "hang", "by_role/lighting_heat/hanging_lamp".into()),
            ],
        )
    } else if ql.contains("corbel")
        || ql.contains("bracket")
        || ql.contains("sconce")
        || ql.contains("牛腿")
        || ql.contains("托架")
        || ql.contains("壁灯")
    {
        (
            "wall_corbel_accent",
            vec![
                (
                    0,
                    1,
                    0,
                    "wall_bracket",
                    "by_role/structural/corbel_bracket".into(),
                ),
                (0, 0, 0, "hang", "by_role/lighting_heat/hanging_lamp".into()),
            ],
        )
    } else if ql.contains("lamp")
        || ql.contains("lantern")
        || ql.contains("路灯")
        || ql.contains("街灯")
        || ql.contains("灯柱")
    {
        if sc == "grand" || sc == "standard" {
            (
                "cantilever_streetlamp",
                vec![
                    (0, 0, 0, "base", "by_role/structural/column_base".into()),
                    (0, 1, 0, "shaft", "by_shape/slender_linear/wall_post".into()),
                    (0, 2, 0, "shaft", "by_shape/slender_linear/wall_post".into()),
                    (
                        0,
                        3,
                        0,
                        "cap_top",
                        "by_shape/slender_linear/wall_post".into(),
                    ),
                    (
                        0,
                        3,
                        -1,
                        "arm_horiz",
                        "by_role/structural/corbel_bracket".into(),
                    ),
                    (
                        0,
                        2,
                        -1,
                        "hang",
                        "by_role/lighting_heat/hanging_lamp".into(),
                    ),
                ],
            )
        } else {
            (
                "micro_lamp_post",
                vec![
                    (0, 0, 0, "base", "by_shape/slender_linear/wall_post".into()),
                    (0, 1, 0, "shaft", "by_shape/slender_linear/thin_rod".into()),
                    (
                        0,
                        2,
                        0,
                        "stand",
                        "by_role/lighting_heat/standing_lamp".into(),
                    ),
                ],
            )
        }
    } else if ql.contains("column") || ql.contains("pillar") || ql.contains("柱") {
        (
            "tiered_column",
            vec![
                (0, 0, 0, "base", "by_role/structural/column_base".into()),
                (0, 1, 0, "shaft", "by_role/structural/column_shaft".into()),
                (0, 2, 0, "shaft", "by_role/structural/column_shaft".into()),
                (0, 3, 0, "capital", "by_role/structural/column_base".into()),
            ],
        )
    } else if ql.contains("chimney") || ql.contains("烟囱") {
        (
            "chimney_stack",
            vec![
                (0, 0, 0, "base", "by_shape/slender_linear/wall_post".into()),
                (0, 1, 0, "shaft", "by_shape/slender_linear/wall_post".into()),
                (0, 2, 0, "cap", "by_role/structural/chimney_cap".into()),
            ],
        )
    } else if ql.contains("valve")
        || ql.contains("pipe")
        || ql.contains("steampunk")
        || ql.contains("蒸汽")
        || ql.contains("管道")
        || ql.contains("机械")
    {
        (
            "industrial_pipe_valve",
            vec![
                (
                    0,
                    0,
                    0,
                    "base",
                    "by_role/surface_face/metal_plate_vent".into(),
                ),
                (
                    0,
                    1,
                    0,
                    "shaft",
                    "by_role/mechanical_industrial/pipe_rod".into(),
                ),
                (
                    0,
                    2,
                    0,
                    "top",
                    "by_role/mechanical_industrial/valve_switch".into(),
                ),
            ],
        )
    } else if ql.contains("planter")
        || ql.contains("bonsai")
        || ql.contains("fountain")
        || ql.contains("花盆")
        || ql.contains("盆景")
        || ql.contains("水钵")
    {
        (
            "garden_planter_accent",
            vec![
                (
                    0,
                    0,
                    0,
                    "base",
                    "by_role/furniture_prop/container_basin".into(),
                ),
                (0, 1, 0, "shaft", "by_shape/slender_linear/wall_post".into()),
                (0, 2, 0, "top", "by_role/nature_organic/foliage_moss".into()),
            ],
        )
    } else {
        (
            "architectural_finial_pedestal",
            vec![
                (0, 0, 0, "base", "by_role/structural/column_base".into()),
                (0, 1, 0, "shaft", "by_shape/slender_linear/wall_post".into()),
                (0, 2, 0, "top", "by_role/structural/roof_finial".into()),
            ],
        )
    };

    // Resolve candidate entry pools per slot from Level-1 tree with MC version + Survival Gravity guards!
    let mut pools: Vec<Vec<&AffordanceEntry>> = Vec::with_capacity(slot_specs.len());
    for &(_dx, dy, _dz, role, ref branch) in &slot_specs {
        // Item 5: Hard-forbid gravity blocks (anvil, pointed_dripstone, sand, gravel, concrete_powder)
        // in ANY non-floor / upper / hanging / wall / cantilevered / cap slot!
        let forbid_gravity = dy > 0
            || role.contains("hang")
            || role.contains("wall")
            || role.contains("arm")
            || role.contains("bracket")
            || role.contains("shutter")
            || role.contains("cap")
            || role.contains("top")
            || role.contains("rail")
            || role.contains("sign")
            || role.contains("capital")
            || role.contains("mantel");

        let is_slot_legal = |e: &&AffordanceEntry| -> bool {
            if forbid_gravity && e.has_gravity {
                return false;
            }
            if let Some(ver) = mc_version
                && !check_version_compat(&e.id, ver).0
            {
                return false;
            }
            true
        };

        let mut pool: Vec<&AffordanceEntry> = idx
            .tree_index
            .get(branch.as_str())
            .map(|ids| {
                ids.iter()
                    .map(|&i| &idx.entries[i])
                    .filter(|e| is_slot_legal(e))
                    .collect()
            })
            .unwrap_or_default();
        if let Some(ch) = color_hint {
            let colored: Vec<&AffordanceEntry> = pool
                .iter()
                .copied()
                .filter(|e| entry_matches_color_str(e, ch))
                .collect();
            if !colored.is_empty() {
                pool = colored;
            }
        }
        pool.sort_by(|a, b| {
            let sa = b.metaphors.len() * 4
                + usize::from(b.is_non_full_detail) * 3
                + usize::from(b.emissive);
            let sb = a.metaphors.len() * 4
                + usize::from(a.is_non_full_detail) * 3
                + usize::from(a.emissive);
            sa.cmp(&sb).then_with(|| a.id.cmp(&b.id))
        });
        if pool.is_empty() {
            pool = idx
                .entries
                .iter()
                .filter(|e| e.is_non_full_detail && is_slot_legal(e))
                .take(24)
                .collect();
        }
        pools.push(pool);
    }

    // Build diverse, CIELAB-harmonious multi-block assemblies!
    let mut candidates: Vec<MicroDetailRecipe> = Vec::new();
    let mut used_sigs: HashSet<String> = HashSet::new();
    let mut rng_state = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let next_rand = |st: &mut u64| -> usize {
        *st = st
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (*st >> 33) as usize
    };

    for attempt in 0..(target_n * 18).max(36) {
        if candidates.len() >= target_n {
            break;
        }
        let mut chosen: Vec<&AffordanceEntry> = Vec::with_capacity(slot_specs.len());
        let mut anchor_lab = [50.0f32, 0.0, 0.0];

        for (si, pool) in pools.iter().enumerate() {
            let top_k = pool.len().clamp(1, 18);
            let pick = if si == 0 {
                let idx_p = (attempt + next_rand(&mut rng_state) % top_k.clamp(1, 6)) % top_k;
                let e = pool[idx_p];
                anchor_lab = e.lab;
                e
            } else {
                let prev_e = chosen[si - 1];
                let mut best_e = pool[0];
                let mut best_sc = f32::INFINITY;
                for (ci, &cand) in pool.iter().take(top_k).enumerate() {
                    let de = lab_dist(cand.lab, anchor_lab);
                    let col_pen = if cand.emissive { de * 0.15 } else { de };
                    let role = slot_specs[si].3;
                    let width_pen = if prev_e.bbox[0] < 0.35
                        && cand.bbox[0] > 0.85
                        && !role.contains("top")
                        && !role.contains("cap")
                    {
                        35.0
                    } else {
                        0.0
                    };
                    let jitter =
                        ((next_rand(&mut rng_state) % 100) as f32) * 0.18 + (ci as f32) * 0.4;
                    let score = col_pen + width_pen + jitter;
                    if score < best_sc {
                        best_sc = score;
                        best_e = cand;
                    }
                }
                best_e
            };
            chosen.push(pick);
        }

        let sig: String = chosen
            .iter()
            .map(|e| e.id.as_str())
            .collect::<Vec<_>>()
            .join("+");
        if !used_sigs.insert(sig) {
            continue;
        }

        let mut vox: Vec<(i32, i32, i32, String)> = Vec::new();
        let mut part_names = Vec::new();
        for (si, &(dx, dy, dz, role, _)) in slot_specs.iter().enumerate() {
            let e = chosen[si];
            let st = state_for_slot(e, role);
            vox.push((dx, dy, dz, st));
            if !part_names.contains(&e.name_zh) {
                part_names.push(e.name_zh.clone());
            }
        }
        let cid = format!("assembled_{}_{}", archetype_name, candidates.len() + 1);
        let raw_refs: Vec<(i32, i32, i32, &str)> = vox
            .iter()
            .map(|(x, y, z, s)| (*x, *y, *z, s.as_str()))
            .collect();
        let rec = make_recipe!(
            &cid,
            &format!(
                "装配方案 #{}: {}",
                candidates.len() + 1,
                part_names.join(" + ")
            ),
            &format!("Assembled #{} ({})", candidates.len() + 1, archetype_name),
            &format!("assembled/{}", archetype_name),
            sc,
            &[archetype_name],
            &format!(
                "由一级视觉树自动逆向装配（已启用重力防塌方与版本兼容守卫）：{}",
                part_names.join(" → ")
            ),
            &[],
            &raw_refs,
        );
        candidates.push(rec);
    }

    let slot_meta: Vec<Value> = slot_specs
        .iter()
        .map(|(dx, dy, dz, role, br)| json!({"offset": [dx, dy, dz], "role": role, "level1_branch": br}))
        .collect();
    let mut meta = json!({
        "archetype": archetype_name,
        "scale": sc,
        "gravity_safe": true,
        "slots": slot_meta,
        "candidates": candidates,
    });
    if let Some(ver) = mc_version {
        meta["mc_version"] = json!(ver.as_str());
    }
    if let Some(handoff) = build_grand_subvoxel_handoff(query, sc, max_size) {
        meta["subvoxel_handoff"] = handoff;
    }
    (candidates, meta)
}

/// Level-2 Constrained Non-Full-Block Combo Discovery (`discover_combos`)!
/// Strictly restricts search to sculpted / slender non-full detail blocks (~90–120 blocks)
/// under survival gravity anti-collapse + MC version compat + silhouette contrast + CIELAB color harmony constraints!
pub fn discover_constrained_combos(
    idx: &AffordanceIndex,
    mode: &str, // "vertical_stack" | "wall_bracket" | "hanging_pendant"
    color_hint: Option<&str>,
    count: usize,
    seed: u64,
    mc_version: Option<McVersion>,
) -> Vec<MicroDetailRecipe> {
    let target_n = count.clamp(1, 9);
    let m = match mode.trim().to_lowercase().as_str() {
        "wall_bracket" | "wall" => "wall_bracket",
        "hanging_pendant" | "hanging" | "pendant" => "hanging_pendant",
        _ => "vertical_stack",
    };

    let filter_arch = |arches: &[&str], forbid_gravity: bool| -> Vec<&AffordanceEntry> {
        let mut v: Vec<&AffordanceEntry> = idx
            .entries
            .iter()
            .filter(|e| {
                e.is_non_full_detail
                    && arches.contains(&e.shape_archetype.as_str())
                    && (!forbid_gravity || !e.has_gravity)
                    && mc_version.is_none_or(|ver| check_version_compat(&e.id, ver).0)
            })
            .collect();
        if let Some(ch) = color_hint {
            let c: Vec<&AffordanceEntry> = v
                .iter()
                .copied()
                .filter(|e| entry_matches_color_str(e, ch))
                .collect();
            if !c.is_empty() {
                v = c;
            }
        }
        v.sort_by(|a, b| {
            let sa = b.metaphors.len() * 3 + usize::from(b.emissive) * 2;
            let sb = a.metaphors.len() * 3 + usize::from(a.emissive) * 2;
            sa.cmp(&sb).then_with(|| a.id.cmp(&b.id))
        });
        v
    };

    // Item 5: Hard-forbid gravity blocks on ALL wall_bracket & hanging_pendant slots,
    // AND on upper non-floor slots (pool_b / pool_c) of vertical_stack!
    let (pool_a, pool_b, pool_c_opt) = match m {
        "wall_bracket" => (
            filter_arch(
                &["wheel_bracket", "stair_step", "thin_panel", "wall_post"],
                true,
            ),
            filter_arch(
                &["hanging_body", "stand_cluster", "hollow_basin", "thin_rod"],
                true,
            ),
            None,
        ),
        "hanging_pendant" => (
            filter_arch(&["thin_rod", "wall_post"], true),
            filter_arch(
                &[
                    "wheel_bracket",
                    "waisted_pedestal",
                    "grate_pane",
                    "thin_rod",
                ],
                true,
            ),
            Some(filter_arch(
                &["hanging_body", "stand_cluster", "hollow_basin"],
                true,
            )),
        ),
        _ => (
            filter_arch(&["waisted_pedestal", "wall_post", "hollow_basin"], false),
            filter_arch(
                &["wall_post", "thin_rod", "grate_pane", "wheel_bracket"],
                true,
            ),
            Some(filter_arch(
                &[
                    "hanging_body",
                    "wheel_bracket",
                    "stand_cluster",
                    "thin_rod",
                    "hollow_basin",
                ],
                true,
            )),
        ),
    };

    if pool_a.is_empty() || pool_b.is_empty() {
        return Vec::new();
    }

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut st = seed.wrapping_add(0x517C_C1B7_2722_0A95);
    let mut next_r = || -> usize {
        st = st
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (st >> 33) as usize
    };

    let cap_a = pool_a.len().min(28);
    let cap_b = pool_b.len().min(28);
    for _ in 0..(target_n * 30) {
        if out.len() >= target_n {
            break;
        }
        let a = pool_a[next_r() % cap_a];
        let b = pool_b[next_r() % cap_b];
        if a.id == b.id && a.shape_archetype != "wall_post" && a.shape_archetype != "thin_rod" {
            continue;
        }
        // Require silhouette contrast (different shape archetype) AND reasonable CIELAB harmony!
        if a.shape_archetype == b.shape_archetype && m != "vertical_stack" {
            continue;
        }
        let de_ab = lab_dist(a.lab, b.lab);
        if de_ab > 42.0 && !a.emissive && !b.emissive {
            continue;
        }

        let c_opt = pool_c_opt.as_ref().and_then(|pc| {
            if pc.is_empty() {
                None
            } else {
                let cap_c = pc.len().min(24);
                let c = pc[next_r() % cap_c];
                if c.id == b.id { None } else { Some(c) }
            }
        });

        let sig = match c_opt {
            Some(c) => format!("{}+{}+{}", a.id, b.id, c.id),
            None => format!("{}+{}", a.id, b.id),
        };
        if !seen.insert(sig) {
            continue;
        }

        let mut vox: Vec<(i32, i32, i32, String)> = Vec::new();
        let mut names = vec![a.name_zh.clone(), b.name_zh.clone()];
        match m {
            "wall_bracket" => {
                vox.push((0, 1, 0, state_for_slot(a, "wall_bracket")));
                vox.push((0, 0, 0, state_for_slot(b, "hang")));
            }
            "hanging_pendant" => {
                vox.push((0, 2, 0, state_for_slot(a, "hang_rod")));
                vox.push((0, 1, 0, state_for_slot(b, "hang")));
                if let Some(c) = c_opt {
                    vox.push((0, 0, 0, state_for_slot(c, "hang")));
                    names.push(c.name_zh.clone());
                }
            }
            _ => {
                vox.push((0, 0, 0, state_for_slot(a, "base")));
                vox.push((0, 1, 0, state_for_slot(b, "shaft")));
                if let Some(c) = c_opt {
                    vox.push((0, 2, 0, state_for_slot(c, "top")));
                    names.push(c.name_zh.clone());
                }
            }
        }
        let cid = format!("discovered_{}_{}", m, out.len() + 1);
        let refs: Vec<(i32, i32, i32, &str)> = vox
            .iter()
            .map(|(x, y, z, s)| (*x, *y, *z, s.as_str()))
            .collect();
        out.push(make_recipe!(
            &cid,
            &format!("受约束异形组合 #{}: {}", out.len() + 1, names.join(" + ")),
            &format!("Discovered Combo #{} ({})", out.len() + 1, m),
            &format!("discovered/{}", m),
            "micro",
            &[m, "discovered"],
            &format!(
                "非满格异形块物理支撑 + 色调和谐探索组合（{}）：{}",
                m,
                names.join(" + ")
            ),
            &[],
            &refs,
        ));
    }
    out
}

fn draw_badge_digit(
    img: &mut ImageBuffer<Rgba<u8>, Vec<u8>>,
    x0: u32,
    y0: u32,
    ch: char,
    scale: u32,
    col: Rgba<u8>,
) {
    let rows: [u8; 7] = match ch {
        '#' => [
            0b01010, 0b11111, 0b01010, 0b01010, 0b11111, 0b01010, 0b00000,
        ],
        '1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        '2' => [
            0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111,
        ],
        '3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        '4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        '5' => [
            0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
        ],
        '6' => [
            0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        '7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        '8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        '9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110,
        ],
        _ => [0; 7],
    };
    let (iw, ih) = img.dimensions();
    for (r, bits) in rows.iter().enumerate() {
        for c in 0..5u32 {
            if (bits >> (4 - c)) & 1 != 0 {
                for dy in 0..scale {
                    for dx in 0..scale {
                        let px = x0 + c * scale + dx;
                        let py = y0 + (r as u32) * scale + dy;
                        if px < iw && py < ih {
                            img.put_pixel(px, py, col);
                        }
                    }
                }
            }
        }
    }
}

/// Render up to 9 `MicroDetailRecipe`s onto a crisp numbered Contact Sheet PNG (GPU Vanilla 2x RGSS SSAA + CPU fallback)!
pub fn render_details_contact_sheet(
    recipes: &[MicroDetailRecipe],
    assets_dir: &Path,
    mods: Option<&ModRegistry>,
    palette_remap: &HashMap<String, String>,
) -> Result<(Vec<u8>, Vec<Value>), String> {
    let chosen: Vec<&MicroDetailRecipe> = recipes.iter().take(9).collect();
    if chosen.is_empty() {
        return Err("No micro-detail recipes provided for contact sheet preview".into());
    }
    let cols: u32 = if chosen.len() <= 1 {
        1
    } else if chosen.len() <= 4 {
        2
    } else {
        3
    };
    let rows: u32 = (chosen.len() as u32).div_ceil(cols);
    let cell: u32 = 256;
    let pad: u32 = 8;
    let out_w = cols * cell + (cols + 1) * pad;
    let out_h = rows * cell + (rows + 1) * pad;
    let mut canvas: ImageBuffer<Rgba<u8>, Vec<u8>> =
        ImageBuffer::from_pixel(out_w, out_h, Rgba([18, 22, 30, 255]));
    let mut legend = Vec::new();

    for (i, rec) in chosen.iter().enumerate() {
        let mut staging = World::new(assets_dir);
        if let Some(reg) = mods {
            staging.palette.sync_from_mods(reg);
        }
        // Mount-aware neutral architectural studio stage:
        // - `wall`: neutral backing wall behind back plane (z = size[2]) + camera viewing FRONT (-Z outward!)
        // - `ceiling`: neutral ceiling slab above (y = size[1]) so hanging chains/lanterns clearly suspend from ceiling
        // - `floor`: subtle 1-layer stone pedestal under footprint (y = -1)
        let pad_xz = 1;
        match rec.mount.as_str() {
            "wall" => {
                let wall_id = staging.palette.get_or_insert("smooth_stone");
                let back_z = rec.size[2];
                for wx in -pad_xz..=(rec.size[0] - 1 + pad_xz) {
                    for wy in -1..=(rec.size[1]) {
                        staging.set_id(wx, wy, back_z, wall_id);
                    }
                }
            }
            "ceiling" => {
                let ceil_id = staging
                    .palette
                    .get_or_insert("smooth_stone_slab[type=bottom]");
                let top_y = rec.size[1];
                for fx in -pad_xz..=(rec.size[0] - 1 + pad_xz) {
                    for fz in -pad_xz..=(rec.size[2] - 1 + pad_xz) {
                        staging.set_id(fx, top_y, fz, ceil_id);
                    }
                }
            }
            _ => {
                let floor_id = staging.palette.get_or_insert("smooth_stone_slab[type=top]");
                for fx in -pad_xz..=(rec.size[0] - 1 + pad_xz) {
                    for fz in -pad_xz..=(rec.size[2] - 1 + pad_xz) {
                        staging.set_id(fx, -1, fz, floor_id);
                    }
                }
            }
        }
        for v in &rec.voxels {
            let remapped = apply_palette_remap(&v.block, palette_remap);
            let (canon, _) = staging.palette.normalize_spec(&remapped);
            let bid = staging.palette.get_or_insert(&canon);
            staging.set_id(v.x, v.y, v.z, bid);
        }

        let cx = (rec.size[0] as f32) * 0.5;
        let cy = (rec.size[1] as f32) * 0.5 - 0.1;
        let cz = (rec.size[2] as f32) * 0.5;
        let sx = (rec.size[0] as f32).max(1.5);
        let sy = (rec.size[1] as f32).max(1.5);
        let sz = (rec.size[2] as f32).max(1.5);
        let radius = (sx * sx + sy * sy + sz * sz).sqrt() * 0.5;
        let dist = (radius * 2.45).max(4.6);
        let cam = match rec.mount.as_str() {
            "wall" => {
                // View from front (-Z outward side) at subtle 32° hero oblique angle so backing wall is behind!
                let yaw = 32.0f32.to_radians();
                let pitch = 14.0f32.to_radians();
                [
                    cx + dist * pitch.cos() * yaw.sin(),
                    cy + dist * pitch.sin(),
                    cz - dist * pitch.cos() * yaw.cos(),
                ]
            }
            "ceiling" => {
                // Slightly lower pitch looking cleanly across & upward at ceiling-suspended fixture
                let yaw = 36.0f32.to_radians();
                let pitch = (-12.0f32).to_radians();
                [
                    cx + dist * pitch.cos() * yaw.sin(),
                    cy + dist * pitch.sin(),
                    cz + dist * pitch.cos() * yaw.cos(),
                ]
            }
            _ => {
                let yaw = 38.0f32.to_radians();
                let pitch = 24.0f32.to_radians();
                [
                    cx + dist * pitch.cos() * yaw.sin(),
                    cy + dist * pitch.sin(),
                    cz + dist * pitch.cos() * yaw.cos(),
                ]
            }
        };

        let detail_view = crate::gpu::CameraView::new(
            cam,
            [cx, cy, cz],
            42.0,
            [cell, cell],
            (dist * 4.0).max(48.0),
            "day",
            None,
        );
        // Prefer GPU Vanilla 2x RGSS SSAA (ultra-crisp sub-blocks!), fallback to CPU raycaster
        let tile_rgba: Option<ImageBuffer<Rgba<u8>, Vec<u8>>> =
            crate::gpu::gpu_render_camera_rgba_ex(
                &staging,
                &detail_view,
                &crate::gpu::RenderSettings::vanilla(),
                None,
            )
            .and_then(|raw| ImageBuffer::<Rgba<u8>, Vec<u8>>::from_raw(cell, cell, raw))
            .or_else(|| {
                let png = render_camera_png(&staging, &detail_view);
                crate::io_guard::decode_image_standard(&png)
                    .ok()
                    .map(|im| im.to_rgba8())
            });

        let gx = (i as u32) % cols;
        let gy = (i as u32) / cols;
        let ox = pad + gx * (cell + pad);
        let oy = pad + gy * (cell + pad);
        if let Some(tile) = tile_rgba {
            for py in 0..cell {
                for px in 0..cell {
                    canvas.put_pixel(ox + px, oy + py, *tile.get_pixel(px, py));
                }
            }
        }
        // High-contrast #1..#9 badge
        for by in 6..34u32 {
            for bx in 6..52u32 {
                canvas.put_pixel(ox + bx, oy + by, Rgba([10, 12, 16, 225]));
            }
        }
        let num_ch = char::from_digit((i + 1) as u32, 10).unwrap_or('?');
        draw_badge_digit(
            &mut canvas,
            ox + 12,
            oy + 11,
            '#',
            2,
            Rgba([56, 189, 248, 255]),
        );
        draw_badge_digit(
            &mut canvas,
            ox + 28,
            oy + 11,
            num_ch,
            2,
            Rgba([255, 255, 255, 255]),
        );

        legend.push(json!({
            "index": i + 1,
            "id": rec.id,
            "name_zh": rec.name_zh,
            "name_en": rec.name_en,
            "tree_path": rec.tree_path,
            "scale": rec.scale,
            "size": rec.size,
            "blocks": rec.voxels.len(),
        }));
    }

    let mut out = Cursor::new(Vec::new());
    canvas
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| format!("Encode detail contact sheet failed: {}", e))?;
    Ok((out.into_inner(), legend))
}

// ============================================================================
// v1.1.1 One-to-Many Reference Cluster & Shared-Invariant / Variation-Axis Induction
// ("树状映射易僵化 -> 一对多召回 -> 禁直接照搬 -> 学多的共性再生成")
// ============================================================================

/// Classify a block spec into a broad architectural material role family for cross-specimen commonality learning.
fn classify_detail_material_role(block_spec: &str) -> &'static str {
    let b = block_spec
        .split('[')
        .next()
        .unwrap_or(block_spec)
        .trim_start_matches("minecraft:")
        .to_lowercase();
    if b.contains("lantern")
        || b.contains("torch")
        || b.contains("froglight")
        || b.contains("glowstone")
        || b.contains("sea_lantern")
        || b.contains("candle")
        || b.contains("shroomlight")
        || b.contains("campfire")
        || b.contains("end_rod")
        || b.contains("redstone_lamp")
    {
        "warm_or_accent_lighting"
    } else if b.contains("leaves")
        || b.contains("bamboo")
        || b.contains("moss")
        || b.contains("vine")
        || b.contains("azalea")
        || b.contains("lily")
        || b.contains("flower")
        || b.contains("fern")
        || b.contains("sapling")
        || b.contains("petals")
    {
        "foliage_nature"
    } else if b.contains("glass") || b.contains("pane") {
        "glazing_screen"
    } else if b.contains("copper") || b.contains("prismarine") {
        "copper_or_glazed_trim"
    } else if b.contains("iron")
        || b.contains("chain")
        || b.contains("anvil")
        || b.contains("cauldron")
        || b.contains("bell")
        || b.contains("hopper")
        || b.contains("lightning_rod")
        || b.contains("gold")
    {
        "metal_hardware"
    } else if b.contains("calcite")
        || b.contains("quartz")
        || b.contains("diorite")
        || b.contains("white_concrete")
        || b.contains("white_terracotta")
        || b.contains("snow")
    {
        "light_plaster_or_marble"
    } else if b.contains("deepslate")
        || b.contains("blackstone")
        || b.contains("basalt")
        || b.contains("obsidian")
    {
        "dark_slate_or_roof_tile"
    } else if b.contains("sandstone")
        || b.contains("terracotta")
        || b.contains("brick")
        || b.contains("mud")
    {
        "warm_masonry_or_terracotta"
    } else if b.contains("stone")
        || b.contains("andesite")
        || b.contains("tuff")
        || b.contains("cobble")
        || b.contains("granite")
    {
        "structural_stone_masonry"
    } else if b.contains("log")
        || b.contains("wood")
        || b.contains("plank")
        || b.contains("stair")
        || b.contains("slab")
        || b.contains("fence")
        || b.contains("trapdoor")
        || b.contains("door")
        || b.contains("sign")
        || b.contains("bookshelf")
        || b.contains("barrel")
        || b.contains("loom")
        || b.contains("lectern")
        || b.contains("bamboo")
        || b.contains("crimson")
        || b.contains("warped")
    {
        "timber_carpentry"
    } else if b.contains("water") {
        "water_feature"
    } else if b.contains("wool")
        || b.contains("carpet")
        || b.contains("banner")
        || b.contains("bed")
    {
        "textile_canopy_or_accent"
    } else {
        "other_prop"
    }
}

fn recipe_material_roles(r: &MicroDetailRecipe) -> BTreeSet<String> {
    r.voxels
        .iter()
        .map(|v| classify_detail_material_role(&v.block).to_string())
        .collect()
}

/// Pairwise structural dissimilarity in `0.0..=1.0` between two L2 recipes (higher = more diverse).
fn recipe_structural_dissimilarity(a: &MicroDetailRecipe, b: &MicroDetailRecipe) -> f32 {
    let mut score = 0.0f32;
    // 1. Sub-branch / leaf difference (0.28)
    if a.tree_path != b.tree_path {
        score += 0.28;
    }
    // 2. Bounding-box aspect & scale difference (0.22)
    let aw = a.size[0].max(1) as f32;
    let ah = a.size[1].max(1) as f32;
    let ad = a.size[2].max(1) as f32;
    let bw = b.size[0].max(1) as f32;
    let bh = b.size[1].max(1) as f32;
    let bd = b.size[2].max(1) as f32;
    let ar_a = ah / aw.max(ad);
    let ar_b = bh / bw.max(bd);
    let vol_a = (aw * ah * ad).ln();
    let vol_b = (bw * bh * bd).ln();
    let geom_diff = ((ar_a - ar_b).abs() / (ar_a.max(ar_b) + 0.5)).min(1.0) * 0.6
        + ((vol_a - vol_b).abs() / 3.0).min(1.0) * 0.4;
    score += 0.22 * geom_diff;

    // 3. Material role Jaccard distance (0.20)
    let ra = recipe_material_roles(a);
    let rb = recipe_material_roles(b);
    let inter_r = ra.intersection(&rb).count() as f32;
    let union_r = ra.union(&rb).count().max(1) as f32;
    score += 0.20 * (1.0 - inter_r / union_r);

    // 4. Joints & mount & gestalt difference (0.18)
    let ja: HashSet<String> = a
        .joints
        .iter()
        .map(|(k, v)| format!("{}:{}", k, v))
        .collect();
    let jb: HashSet<String> = b
        .joints
        .iter()
        .map(|(k, v)| format!("{}:{}", k, v))
        .collect();
    let j_dist = if ja.is_empty() && jb.is_empty() {
        0.0
    } else {
        1.0 - (ja.intersection(&jb).count() as f32 / ja.union(&jb).count().max(1) as f32)
    };
    let mg_diff = (if a.mount != b.mount { 0.5 } else { 0.0 })
        + (if a.gestalt_strategy != b.gestalt_strategy {
            0.5
        } else {
            0.0
        });
    score += 0.18 * (j_dist * 0.6 + mg_diff * 0.4);

    // 5. Semantic tags Jaccard distance (0.12)
    let ta: HashSet<&str> = a.semantic_tags.iter().map(|s| s.as_str()).collect();
    let tb: HashSet<&str> = b.semantic_tags.iter().map(|s| s.as_str()).collect();
    let t_dist = if ta.is_empty() && tb.is_empty() {
        0.0
    } else {
        1.0 - (ta.intersection(&tb).count() as f32 / ta.union(&tb).count().max(1) as f32)
    };
    score += 0.12 * t_dist;
    score.clamp(0.0, 1.0)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::affordance::get_or_build_index;
    use std::path::PathBuf;

    #[test]
    fn test_level2_micro_detail_tree_remap_assembly_and_discovery() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let assets = root.join("assets");
        let tmp_mods = std::env::temp_dir().join("ouranix_test_md_mods");
        let tmp_lib = std::env::temp_dir().join("ouranix_test_md_lib");
        let _ = std::fs::create_dir_all(&tmp_mods);
        let _ = std::fs::create_dir_all(&tmp_lib);

        // 1. Tree TOC covers all 5 core + 10 expanded v1.0.8 top branches (15 total)
        let toc = search_detail_tree(&DetailSearchParams {
            tree_path: Some("".into()),
            depth: 2,
            ..Default::default()
        });
        let branches: Vec<&str> = toc["tree"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|n| n["path"].as_str())
            .collect();
        assert!(
            branches.len() >= 14,
            "Expected >=14 top branches, got {:?}",
            branches
        );
        assert!(branches.contains(&"lighting"));
        assert!(branches.contains(&"facade_arch"));
        assert!(branches.contains(&"interior"));
        assert!(branches.contains(&"street_industry"));
        assert!(branches.contains(&"garden_nature"));
        assert!(branches.contains(&"east_asian_arch"));
        assert!(branches.contains(&"roof_spires"));
        assert!(branches.contains(&"cyber_scifi"));
        assert!(branches.contains(&"modern_civic"));
        assert!(branches.contains(&"transport_vehicles"));

        // 2. Scale filtering returns different recipes for micro vs grand streetlamps!
        let micro_lamps = search_detail_tree(&DetailSearchParams {
            tree_path: Some("lighting/streetlamp".into()),
            scale: Some("micro".into()),
            ..Default::default()
        });
        let grand_lamps = search_detail_tree(&DetailSearchParams {
            tree_path: Some("lighting/streetlamp".into()),
            scale: Some("grand".into()),
            ..Default::default()
        });
        assert_eq!(
            micro_lamps["details"][0]["id"],
            "victorian_streetlamp_micro"
        );
        assert_eq!(grand_lamps["details"][0]["id"], "grand_plaza_lamppost");

        // 3. Place with wood:spruce -> dark_oak palette_remap + rotate_y=90 + Undo!
        let mut world = World::new(&assets);
        let rec = builtin_detail_recipes()
            .into_iter()
            .find(|r| r.id == "classic_iron_streetlamp")
            .unwrap();
        let mut remap = HashMap::new();
        remap.insert("wood:spruce".to_string(), "dark_oak".to_string());
        let opts = PlaceDetailOptions {
            rotate_y: 90,
            palette_remap: remap,
            ..Default::default()
        };
        let (rep, _) = place_detail_voxels(
            &mut world,
            &DetailBlueprint {
                id: &rec.id,
                name: &rec.name_zh,
                voxels: &rec.voxels,
                size: rec.size,
                anchor: rec.anchor,
            },
            &[(10, 64, 10, 0)],
            &opts,
        )
        .unwrap();
        assert_eq!(rep.blocks_placed, rec.voxels.len());
        // Verify remapped dark_oak_fence_gate was placed!
        let has_dark_oak = (8..=12).any(|x| {
            (64..=70).any(|y| {
                (8..=12).any(|z| {
                    world.palette.vis(world.get_id(x, y, z)).base_name == "dark_oak_fence_gate"
                })
            })
        });
        assert!(
            has_dark_oak,
            "Expected wood:spruce -> dark_oak remap to produce dark_oak_fence_gate"
        );

        // 4. Reverse slot-assembly & constrained discovery using Level-1 tree
        let mods = ModRegistry::init(assets.clone(), tmp_mods.clone());
        let aff = get_or_build_index(&mods, &assets, &tmp_lib);
        let (assembled, _) = assemble_detail_candidates(
            &aff,
            &AssembleDetailOpts {
                query: "victorian copper streetlamp",
                scale: "standard",
                color_hint: None,
                explicit_slots: &[],
                count: 4,
                seed: 42,
                mc_version: None,
                max_size: None,
            },
        );
        assert!(
            assembled.len() >= 3,
            "Expected >=3 assembled streetlamp candidates, got {}",
            assembled.len()
        );

        let discovered =
            discover_constrained_combos(&aff, "vertical_stack", Some("stone"), 4, 7, None);
        assert!(
            discovered.len() >= 3,
            "Expected >=3 constrained combos, got {}",
            discovered.len()
        );

        // 5. Contact sheet PNG renders cleanly
        let (png, legend) = render_details_contact_sheet(
            &assembled[..4.min(assembled.len())],
            &assets,
            Some(&mods),
            &HashMap::new(),
        )
        .unwrap();
        assert!(png.len() > 2000 && &png[0..4] == b"\x89PNG");
        assert_eq!(legend.len(), assembled.len().min(4));

        let _ = std::fs::remove_dir_all(&tmp_mods);
        let _ = std::fs::remove_dir_all(&tmp_lib);
    }

    #[test]
    fn test_v107_micro_details_gravity_topologies_mounts_and_fallbacks() {
        use crate::affordance::{block_has_gravity, get_or_build_index};
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let assets = root.join("assets");
        let tmp_mods = std::env::temp_dir().join("ouranix_test_v107_md_mods");
        let tmp_lib = std::env::temp_dir().join("ouranix_test_v107_md_lib");
        let _ = std::fs::create_dir_all(&tmp_mods);
        let _ = std::fs::create_dir_all(&tmp_lib);
        let mods = ModRegistry::init(assets.clone(), tmp_mods.clone());
        let aff = get_or_build_index(&mods, &assets, &tmp_lib);

        // Item 5: Survival gravity anti-collapse in hanging_pendant & wall_bracket & assemble_detail!
        for mode in ["hanging_pendant", "wall_bracket"] {
            let combos = discover_constrained_combos(&aff, mode, None, 9, 13, None);
            assert!(!combos.is_empty());
            for rec in &combos {
                for v in &rec.voxels {
                    assert!(
                        !block_has_gravity(&v.block),
                        "Gravity block '{}' must be forbidden in discover_combos mode '{}'",
                        v.block,
                        mode
                    );
                }
            }
        }
        let (hang_assembled, _) = assemble_detail_candidates(
            &aff,
            &AssembleDetailOpts {
                query: "hanging chandelier",
                scale: "micro",
                color_hint: None,
                explicit_slots: &[],
                count: 6,
                seed: 99,
                mc_version: None,
                max_size: None,
            },
        );
        for rec in &hang_assembled {
            for v in &rec.voxels {
                assert!(
                    !block_has_gravity(&v.block),
                    "Gravity block '{}' forbidden in hanging chandelier",
                    v.block
                );
            }
        }

        // Item 4: MC 1.20.1 compatibility in assemble_detail & discover_combos!
        let (v120_assembled, _) = assemble_detail_candidates(
            &aff,
            &AssembleDetailOpts {
                query: "industrial balustrade",
                scale: "standard",
                color_hint: None,
                explicit_slots: &[],
                count: 6,
                seed: 7,
                mc_version: Some(McVersion::V1_20_1),
                max_size: None,
            },
        );
        for rec in &v120_assembled {
            for v in &rec.voxels {
                assert!(
                    check_version_compat(&v.block, McVersion::V1_20_1).0,
                    "Post-1.20.1 block '{}' leaked into 1.20.1 assembly",
                    v.block
                );
            }
        }

        // Item 6: 8 new horizontal & wall-mounted topologies + grand subvoxel handoff!
        let topo_cases = [
            ("木椅", "chair_sofa_bench"),
            ("dining table", "table_desk_counter"),
            ("library bookshelf", "bookshelf_wall_alcove"),
            ("shuttered window", "window_frame_shutter"),
            ("stone fireplace", "fireplace_hearth_mantel"),
            ("tavern shop sign", "wall_shop_sign"),
            ("stone balustrade", "balustrade_railing"),
            ("wheeled handcart", "wheeled_cart_chassis"),
        ];
        for (q, expected_arch) in topo_cases {
            let (cands, meta) = assemble_detail_candidates(
                &aff,
                &AssembleDetailOpts {
                    query: q,
                    scale: "micro",
                    color_hint: None,
                    explicit_slots: &[],
                    count: 2,
                    seed: 11,
                    mc_version: None,
                    max_size: None,
                },
            );
            assert_eq!(
                meta["archetype"], expected_arch,
                "Query '{}' mapped to wrong archetype",
                q
            );
            assert!(!cands.is_empty());
        }
        let (_, grand_meta) = assemble_detail_candidates(
            &aff,
            &AssembleDetailOpts {
                query: "cathedral gothic arch",
                scale: "grand",
                color_hint: None,
                explicit_slots: &[],
                count: 2,
                seed: 5,
                mc_version: None,
                max_size: Some([7, 9, 3]),
            },
        );
        assert!(
            grand_meta.get("subvoxel_handoff").is_some(),
            "Expected executable subvoxel_handoff for grand/>4-block assembly"
        );
        assert_eq!(
            grand_meta["subvoxel_handoff"]["recommended_eval_sculpt"]["arguments"]["subvoxel_scale"],
            2
        );

        // Item 7: Mount-aware auto_ground (ceiling + wall) & remapped_fallbacks report!
        let mut world = World::new(&assets);
        let stone_id = world.palette.get_or_insert("stone_bricks");
        // Solid ceiling at y=68 and solid North wall at z=10
        for x in 0..=10 {
            for z in 10..=16 {
                world.set_id(x, 60, z, stone_id);
                world.set_id(x, 68, z, stone_id);
            }
            for y in 61..=67 {
                world.set_id(x, y, 10, stone_id);
            }
        }

        // Ceiling mount: chandelier snaps cleanly up under y=68 (max y == 67!)
        let pendant = builtin_detail_recipes()
            .into_iter()
            .find(|r| r.id == "iron_chain_pendant")
            .unwrap();
        assert_eq!(pendant.mount, "ceiling");
        let (ceil_rep, _) = place_detail_voxels(
            &mut world,
            &DetailBlueprint {
                id: &pendant.id,
                name: &pendant.name_zh,
                voxels: &pendant.voxels,
                size: pendant.size,
                anchor: pendant.anchor,
            },
            &[(5, 63, 13, 0)],
            &PlaceDetailOptions {
                auto_ground: true,
                mount: pendant.mount.clone(),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(ceil_rep.auto_mount_snapped);
        assert_eq!(ceil_rep.mount_used, "ceiling");
        assert_eq!(
            ceil_rep.bounds.unwrap()[4],
            67,
            "Expected ceiling pendant top to snap flush below y=68"
        );

        // Wall mount: sconce detects North wall at z=10 and snaps flush at z=11!
        let sconce = builtin_detail_recipes()
            .into_iter()
            .find(|r| r.id == "wall_grindstone_sconce")
            .unwrap();
        assert_eq!(sconce.mount, "wall");
        let (wall_rep, _) = place_detail_voxels(
            &mut world,
            &DetailBlueprint {
                id: &sconce.id,
                name: &sconce.name_zh,
                voxels: &sconce.voxels,
                size: sconce.size,
                anchor: sconce.anchor,
            },
            &[(5, 64, 12, 0)],
            &PlaceDetailOptions {
                auto_ground: true,
                mount: sconce.mount.clone(),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(wall_rep.auto_mount_snapped);
        assert_eq!(wall_rep.mount_used, "wall");
        assert_eq!(
            wall_rep.bounds.unwrap()[2],
            11,
            "Expected wall sconce to snap flush to North wall z=10 at z=11"
        );

        // Remap fallback report: remapping spruce -> quartz triggers canonical fallback on missing quartz_fence_gate!
        let lamp = builtin_detail_recipes()
            .into_iter()
            .find(|r| r.id == "classic_iron_streetlamp")
            .unwrap();
        let mut bad_remap = HashMap::new();
        bad_remap.insert("wood:spruce".to_string(), "quartz".to_string());
        let (fb_rep, _) = place_detail_voxels(
            &mut world,
            &DetailBlueprint {
                id: &lamp.id,
                name: &lamp.name_zh,
                voxels: &lamp.voxels,
                size: lamp.size,
                anchor: lamp.anchor,
            },
            &[(2, 61, 14, 0)],
            &PlaceDetailOptions {
                palette_remap: bad_remap,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(
            !fb_rep.remapped_fallbacks.is_empty(),
            "Expected remapped_fallbacks to report normalized missing family blocks"
        );

        let _ = std::fs::remove_dir_all(&tmp_mods);
        let _ = std::fs::remove_dir_all(&tmp_lib);
    }

    #[test]
    fn test_v108_mega_details_300_integrity_aliases_and_camera() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let assets = root.join("assets");
        let tmp_lib = std::env::temp_dir().join("ouranix_test_v108_md_lib");
        let _ = std::fs::remove_dir_all(&tmp_lib);
        let _ = std::fs::create_dir_all(&tmp_lib);

        let all = all_detail_recipes_with_assets(Some(&assets), &tmp_lib);
        assert!(
            all.len() >= 295,
            "Expected >=295 total recipes, got {}",
            all.len()
        );

        // 1. Zero duplicate IDs, zero thin (<3) leaves, zero gravity blocks, all leaves persistent=true, zero unlabelled paths!
        let mut ids = HashSet::new();
        let mut leaf_counts: HashMap<String, usize> = HashMap::new();
        let mut grand_count = 0usize;
        let mut ceiling_count = 0usize;
        let mut wall_count = 0usize;
        for r in &all {
            assert!(ids.insert(r.id.clone()), "Duplicate recipe id '{}'", r.id);
            *leaf_counts.entry(r.tree_path.clone()).or_insert(0) += 1;
            if r.scale == "grand" {
                grand_count += 1;
            }
            if r.mount == "ceiling" {
                ceiling_count += 1;
            }
            if r.mount == "wall" {
                wall_count += 1;
            }
            assert_ne!(
                detail_taxonomy_label(&r.tree_path).0,
                "微结构分类",
                "Unlabelled detail tree_path '{}'",
                r.tree_path
            );
            for v in &r.voxels {
                let base = v
                    .block
                    .split('[')
                    .next()
                    .unwrap_or(&v.block)
                    .strip_prefix("minecraft:")
                    .unwrap_or(&v.block);
                assert!(
                    !matches!(base, "sand" | "red_sand" | "gravel" | "pointed_dripstone"),
                    "Gravity block '{}' in '{}'",
                    base,
                    r.id
                );
                if base.ends_with("_leaves") {
                    assert!(
                        v.block.contains("persistent=true"),
                        "Leaf without persistent=true in '{}': {}",
                        r.id,
                        v.block
                    );
                }
            }
        }
        for (leaf, cnt) in &leaf_counts {
            assert!(*cnt >= 3, "Thin leaf '{}' has only {} recipes!", leaf, cnt);
        }
        assert!(
            grand_count >= 60,
            "Expected >=60 grand recipes, got {}",
            grand_count
        );
        assert!(
            ceiling_count >= 12,
            "Expected >=12 ceiling recipes, got {}",
            ceiling_count
        );
        assert!(
            wall_count >= 50,
            "Expected >=50 wall recipes, got {}",
            wall_count
        );

        // 2. Legacy alias redirection + 3-level TOC + offset pagination + copper oxidation remap safety!
        let aliased = search_detail_tree_over(
            &all,
            &DetailSearchParams {
                tree_path: Some("facade_arch/eave_dougong".into()),
                ..Default::default()
            },
        );
        assert_eq!(aliased["resolved_path"], "east_asian_arch/chinese/dougong");
        assert!(aliased["total_matched"].as_u64().unwrap_or(0) >= 6);

        let p1 = search_detail_tree_over(
            &all,
            &DetailSearchParams {
                limit: 5,
                offset: 0,
                ..Default::default()
            },
        );
        let p2 = search_detail_tree_over(
            &all,
            &DetailSearchParams {
                limit: 5,
                offset: 5,
                ..Default::default()
            },
        );
        assert_ne!(p1["details"][0]["id"], p2["details"][0]["id"]);

        let mut cop_remap = HashMap::new();
        cop_remap.insert("copper:copper".to_string(), "oxidized".to_string());
        assert_eq!(
            apply_palette_remap("cut_copper_slab[type=bottom]", &cop_remap),
            "minecraft:oxidized_cut_copper_slab[type=bottom]"
        );
        assert_eq!(apply_palette_remap("copper_ore", &cop_remap), "copper_ore");
        assert_eq!(
            apply_palette_remap("copper_torch", &cop_remap),
            "copper_torch"
        );

        // 3. Mount-aware contact sheet renders wall + ceiling + floor recipes cleanly
        let sample: Vec<MicroDetailRecipe> = [
            "imperial_grand_dougong_cluster",
            "cn_imperial_tassel_palace_lantern_ceiling",
            "grand_classic_steam_locomotive",
        ]
        .iter()
        .filter_map(|id| all.iter().find(|r| r.id == *id).cloned())
        .collect();
        assert_eq!(sample.len(), 3);
        let (png, legend) =
            render_details_contact_sheet(&sample, &assets, None, &HashMap::new()).unwrap();
        assert!(png.len() > 2000 && &png[0..4] == b"\x89PNG");
        assert_eq!(legend.len(), 3);

        let _ = std::fs::remove_dir_all(&tmp_lib);
    }

    #[test]
    fn test_v111_l2_study_cluster_one_to_many_omits_voxels_and_induces_invariants() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let assets = root.join("assets");
        let tmp_lib = std::env::temp_dir().join("ouranix_test_study_cluster_lib");
        let _ = std::fs::create_dir_all(&tmp_lib);
        let all = all_detail_recipes_with_assets(Some(&assets), &tmp_lib);
        let ea_pool: Vec<MicroDetailRecipe> = all
            .iter()
            .filter(|r| r.tree_path.starts_with("east_asian_arch/"))
            .cloned()
            .collect();
        assert!(
            ea_pool.len() >= 10,
            "Need rich East Asian pool for 1-to-many cluster study"
        );

        let (chosen, rep) = study_detail_cluster(&ea_pool, 5, "east_asian_arch");
        assert_eq!(chosen.len(), 5);
        assert_eq!(rep["paradigm"], "one_to_many_invariant_induction");
        assert_eq!(rep["raw_voxels_omitted"], true);
        assert!(rep["cluster_diversity_score"].as_f64().unwrap_or(0.0) > 0.20);
        assert!(
            rep["do_not_copy_protocol"]
                .as_str()
                .unwrap_or("")
                .contains("DO NOT")
        );
        assert!(
            rep["shared_invariants"]["common_branch_prefix"]
                .as_str()
                .unwrap_or("")
                .starts_with("east_asian_arch")
        );
        assert!(
            !rep["variation_axes"]["distinct_sub_branches"]
                .as_array()
                .unwrap()
                .is_empty()
        );

        let specs = rep["specimens"].as_array().unwrap();
        assert_eq!(specs.len(), 5);
        for s in specs {
            assert!(
                s.get("voxels").is_none(),
                "study_cluster must NOT leak raw voxels for copy-paste!"
            );
            assert!(s.get("material_roles").is_some());
        }
        let _ = std::fs::remove_dir_all(&tmp_lib);
    }

    #[test]
    fn test_v112_zero_word_pool_prompt_chunk_perturbation_and_seeded_cluster() {
        // 1. Default config is ON at balanced 45%
        let def = PromptPerturbConfig::default();
        assert!(def.enabled);
        assert!((def.intensity - 0.45).abs() < 0.01);
        assert_eq!(def.effective_max_slots(), 2);
        assert_eq!(def.effective_coord_count(), 3);
        assert!(def.effective_leave_blank_prob() > 0.50 && def.effective_leave_blank_prob() < 0.62);

        // 2. ZH lossless chunking + deterministic seed reproducibility + zero hardcoded words + locked physical axis guard
        let zh_prompt = "江南水乡，临水二层茶楼与青石小拱桥";
        let r1 = perturb_prompt_chunks(zh_prompt, &def, Some(777), None, None);
        let r2 = perturb_prompt_chunks(zh_prompt, &def, Some(777), None, None);
        assert_eq!(
            r1, r2,
            "Identical seed must produce deterministic slot template + orthogonal coords"
        );
        assert_eq!(
            r1["mode"],
            "open_llm_self_expansion_with_orthogonal_physical_coords"
        );
        assert_eq!(r1["perturbation_applied"], true);
        let tpl = r1["slot_template"].as_str().unwrap();
        // Original chunks preserved 100% verbatim!
        assert!(
            tpl.contains("江南水乡") && tpl.contains("临水二层茶楼") && tpl.contains("青石小拱桥")
        );
        // Only open slot markers added, never hardcoded style words!
        let stripped = tpl
            .replace("【+自拟前修饰】", "")
            .replace("【+自拟后修饰】", "");
        assert_eq!(
            stripped, zh_prompt,
            "Removing open slot markers must reconstruct original prompt 100% losslessly!"
        );
        // Waterfront detailed prompt must lock `relief_profile` and NEVER roll `vertical_tower` for a 2-story teahouse!
        let locked_zh: Vec<&str> = r1["locked_physical_axes"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v.as_str())
            .collect();
        assert!(
            locked_zh.contains(&"relief_profile"),
            "Waterfront prompt must lock relief_profile, got {:?}",
            locked_zh
        );
        for s in 1..=30u64 {
            let rr = perturb_prompt_chunks(
                zh_prompt,
                &PromptPerturbConfig {
                    enabled: true,
                    intensity: 0.90,
                },
                Some(s),
                None,
                None,
            );
            for c in rr["orthogonal_coords"].as_array().unwrap() {
                assert_ne!(
                    c["axis"], "relief_profile",
                    "Must never override user-locked waterfront relief!"
                );
                assert_ne!(
                    c["code"], "vertical_tower",
                    "Must never roll vertical_tower for explicit 2-story teahouse!"
                );
            }
        }

        // 2b. Open Chinese prompt unlocks ALL 4 physical axes (meta-word '地形' must NOT lock relief_profile!)
        let open_prompt =
            "建造一座 96×96 的中式传统建筑及其周边环境，风格、朝代、地形、布局与色彩完全由你决定。";
        let mut reliefs = HashSet::new();
        let mut orients = HashSet::new();
        let mut seasons = HashSet::new();
        for s in 1..=25u64 {
            let ro = perturb_prompt_chunks(open_prompt, &def, Some(s), None, None);
            assert!(
                ro["locked_physical_axes"].as_array().unwrap().is_empty(),
                "Open prompt must have 0 locked physical axes!"
            );
            assert_eq!(
                ro["orthogonal_coords"].as_array().unwrap().len(),
                3,
                "Balanced 45% must roll 3 physical coords on open prompt!"
            );
            for c in ro["orthogonal_coords"].as_array().unwrap() {
                let code = c["code"].as_str().unwrap().to_string();
                match c["axis"].as_str().unwrap() {
                    "relief_profile" => {
                        reliefs.insert(code);
                    }
                    "orientation_axis" => {
                        orients.insert(code);
                    }
                    "season_light" => {
                        seasons.insert(code);
                    }
                    _ => {}
                }
            }
        }
        assert!(
            reliefs.len() >= 4,
            "Open prompt must diversify terrain reliefs across seeds (breaking cliff+waterfall collapse!), got {:?}",
            reliefs
        );
        assert!(
            orients.len() >= 4,
            "Open prompt must diversify compass orientations, got {:?}",
            orients
        );
        assert!(
            seasons.len() >= 4,
            "Open prompt must diversify seasons/lighting, got {:?}",
            seasons
        );

        // 3. Multi-seed divergence across 20 runs
        let mut unique_tpls = HashSet::new();
        for s in 1..=20u64 {
            let r = perturb_prompt_chunks(zh_prompt, &def, Some(s), None, None);
            unique_tpls.insert(r["slot_template"].as_str().unwrap().to_string());
        }
        assert!(
            unique_tpls.len() >= 4,
            "Expected diverse slot masks across seeds, got {:?}",
            unique_tpls
        );

        // 4. EN lossless chunking & open markers
        let en_prompt = "Gothic stone library, arched bell tower and mossy cloister";
        let ren = perturb_prompt_chunks(
            en_prompt,
            &PromptPerturbConfig {
                enabled: true,
                intensity: 0.75,
            },
            Some(42),
            Some(0.0),
            Some(3),
        );
        assert_eq!(ren["active_slot_count"], 3);
        let en_stripped = ren["slot_template"]
            .as_str()
            .unwrap()
            .replace("[+expand before] ", "")
            .replace(" [+expand after]", "");
        assert_eq!(en_stripped, en_prompt);

        // 5. Disabled / 0% intensity / leave_blank=1.0 preserve literal prompt verbatim & roll 0 physical coords
        let off = perturb_prompt_chunks(
            zh_prompt,
            &PromptPerturbConfig {
                enabled: false,
                intensity: 0.45,
            },
            Some(123),
            None,
            None,
        );
        assert_eq!(off["perturbation_applied"], false);
        assert_eq!(off["slot_template"], zh_prompt);
        assert!(off["orthogonal_coords"].as_array().unwrap().is_empty());
        let zero = perturb_prompt_chunks(
            zh_prompt,
            &PromptPerturbConfig {
                enabled: true,
                intensity: 0.0,
            },
            Some(123),
            None,
            None,
        );
        assert_eq!(zero["perturbation_applied"], false);
        assert_eq!(zero["slot_template"], zh_prompt);
        assert!(zero["orthogonal_coords"].as_array().unwrap().is_empty());
        let all_blank = perturb_prompt_chunks(zh_prompt, &def, Some(123), Some(1.0), None);
        assert_eq!(all_blank["perturbation_applied"], false);
        assert_eq!(all_blank["slot_template"], zh_prompt);
        assert!(
            all_blank["orthogonal_coords"]
                .as_array()
                .unwrap()
                .is_empty()
        );

        // 6. Seeded study_detail_cluster rotates starting anchor across seeds
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let assets = root.join("assets");
        let tmp_lib = std::env::temp_dir().join("ouranix_test_v112_seeded_cluster");
        let _ = std::fs::create_dir_all(&tmp_lib);
        let all = all_detail_recipes_with_assets(Some(&assets), &tmp_lib);
        let ea_pool: Vec<MicroDetailRecipe> = all
            .iter()
            .filter(|r| r.tree_path.starts_with("east_asian_arch/"))
            .cloned()
            .collect();
        let (c_a, rep_a) = study_detail_cluster_with_seed(&ea_pool, 5, "east_asian", Some(0));
        let (c_b, rep_b) = study_detail_cluster_with_seed(&ea_pool, 5, "east_asian", Some(5));
        assert_eq!(rep_a["used_seed"], 0);
        assert_eq!(rep_b["used_seed"], 5);
        assert_ne!(
            c_a[0].id, c_b[0].id,
            "Different seeds must rotate MMR starting specimen!"
        );
        let _ = std::fs::remove_dir_all(&tmp_lib);
    }

    #[test]
    fn test_micro_details_bilingual_search_and_style_filter() {
        let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp = std::env::temp_dir().join(format!("ouranix_md_search_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        let all = all_detail_recipes_with_assets(Some(&assets), &tmp);
        assert!(!all.is_empty());

        for q in ["灯", "窗", "lantern", "window"] {
            let res = search_detail_tree_over(
                &all,
                &DetailSearchParams {
                    query: Some(q.into()),
                    limit: 10,
                    ..Default::default()
                },
            );
            assert!(
                res["returned"].as_u64().unwrap_or(0) >= 1,
                "bilingual micro-detail query '{q}' should match >= 1 recipe: {}",
                res
            );
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_micro_details_place_clamps_to_world_y_limits() {
        let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        w.reset("y_clamp_test".into(), 0, 15);
        let voxels = vec![
            DetailVoxel {
                x: 0,
                y: 0,
                z: 0,
                block: "minecraft:stone_bricks".into(),
            },
            DetailVoxel {
                x: 0,
                y: 1,
                z: 0,
                block: "minecraft:oak_planks".into(),
            },
            DetailVoxel {
                x: 0,
                y: 2,
                z: 0,
                block: "minecraft:lantern".into(),
            },
        ];
        let bp = DetailBlueprint {
            id: "tall_lamp",
            name: "Tall Lamp",
            voxels: &voxels,
            size: [1, 3, 1],
            anchor: [0, 0, 0],
        };
        let opts = PlaceDetailOptions {
            auto_ground: false,
            ..Default::default()
        };
        // Place near top Y boundary (y = 14); y=16 exceeds max_y_limit=15 and must not crash or leak above limit
        let (rep, _) =
            place_detail_voxels(&mut w, &bp, &[(0, 14, 0, 0)], &opts).expect("place near top");
        assert!(rep.blocks_placed >= 1);
        for col in w.chunks.values() {
            for &sy in col.sections.keys() {
                assert!(
                    sy * 16 <= w.max_y_limit,
                    "section y={} escaped max_y_limit={}",
                    sy * 16,
                    w.max_y_limit
                );
            }
        }
    }

    #[test]
    fn test_micro_details_grounded_placement_zero_floating_blocks() {
        let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        let floor = w.palette.get_or_insert("minecraft:stone_bricks");
        for x in -4..=4 {
            for z in -4..=4 {
                w.set_id(x, 63, z, floor);
            }
        }
        let voxels = vec![
            DetailVoxel {
                x: 0,
                y: 0,
                z: 0,
                block: "minecraft:stone_brick_wall".into(),
            },
            DetailVoxel {
                x: 0,
                y: 1,
                z: 0,
                block: "minecraft:oak_fence".into(),
            },
            DetailVoxel {
                x: 0,
                y: 2,
                z: 0,
                block: "minecraft:lantern".into(),
            },
        ];
        let bp = DetailBlueprint {
            id: "grounded_post",
            name: "Grounded Post",
            voxels: &voxels,
            size: [1, 3, 1],
            anchor: [0, 0, 0],
        };
        let opts = PlaceDetailOptions {
            mount: "floor".into(),
            auto_ground: true,
            ..Default::default()
        };
        // Intentionally pass floating target y = 68; auto_ground must snap cleanly onto y = 64!
        let (rep, _) =
            place_detail_voxels(&mut w, &bp, &[(0, 68, 0, 0)], &opts).expect("grounded place");
        assert_eq!(rep.blocks_placed, 3);
        assert_ne!(w.get_id(0, 64, 0), 0, "base of post must touch ground y=64");
        assert_eq!(
            w.get_id(0, 68, 0),
            0,
            "must not leave floating blocks at y=68"
        );
    }

    #[test]
    fn test_micro_details_rotation_90_180_270_conserves_voxel_count() {
        let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        let voxels = vec![
            DetailVoxel {
                x: 0,
                y: 0,
                z: 0,
                block: "minecraft:oak_stairs[facing=north,half=bottom]".into(),
            },
            DetailVoxel {
                x: 1,
                y: 0,
                z: 0,
                block: "minecraft:oak_planks".into(),
            },
            DetailVoxel {
                x: 1,
                y: 1,
                z: 0,
                block: "minecraft:oak_fence".into(),
            },
        ];
        let bp = DetailBlueprint {
            id: "bench_rot",
            name: "Bench",
            voxels: &voxels,
            size: [2, 2, 1],
            anchor: [0, 0, 0],
        };
        for rot in [0, 90, 180, 270] {
            let mut w = World::new(&assets);
            let opts = PlaceDetailOptions {
                rotate_y: rot,
                auto_ground: false,
                ..Default::default()
            };
            let (rep, _) =
                place_detail_voxels(&mut w, &bp, &[(0, 64, 0, 0)], &opts).expect("rot place");
            assert_eq!(
                rep.blocks_placed, 3,
                "rotation {rot} must conserve all 3 voxels"
            );
            let total: usize = w.chunks.values().map(|c| c.non_air).sum();
            assert_eq!(total, 3);
        }
    }

    #[test]
    fn test_micro_details_empty_inputs_return_clean_errors() {
        let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        let empty_bp = DetailBlueprint {
            id: "empty",
            name: "Empty",
            voxels: &[],
            size: [0, 0, 0],
            anchor: [0, 0, 0],
        };
        assert!(
            place_detail_voxels(
                &mut w,
                &empty_bp,
                &[(0, 64, 0, 0)],
                &PlaceDetailOptions::default()
            )
            .is_err()
        );

        let one = [DetailVoxel {
            x: 0,
            y: 0,
            z: 0,
            block: "minecraft:stone".into(),
        }];
        let ok_bp = DetailBlueprint {
            id: "one",
            name: "One",
            voxels: &one,
            size: [1, 1, 1],
            anchor: [0, 0, 0],
        };
        assert!(place_detail_voxels(&mut w, &ok_bp, &[], &PlaceDetailOptions::default()).is_err());
    }

    #[test]
    fn test_micro_details_perturb_prompt_empty_and_punctuation_safe() {
        let cfg = PromptPerturbConfig::default();
        for s in ["", "   ", ",,,。。。!!!"] {
            let out = perturb_prompt_chunks(s, &cfg, Some(7), None, None);
            assert!(out["slot_template"].is_string());
        }
        // Determinism: identical seed produces identical slot_template and coords
        let r1 = perturb_prompt_chunks(
            "Song dynasty stone bridge over misty canal",
            &cfg,
            Some(99),
            None,
            None,
        );
        let r2 = perturb_prompt_chunks(
            "Song dynasty stone bridge over misty canal",
            &cfg,
            Some(99),
            None,
            None,
        );
        assert_eq!(r1["slot_template"], r2["slot_template"]);
        assert_eq!(r1["orthogonal_coords"], r2["orthogonal_coords"]);
    }
}
