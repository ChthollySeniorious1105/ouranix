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

use crate::affordance::{
    check_version_compat, count_query_token_hits, levenshtein_dist, AffordanceEntry, AffordanceIndex,
};
use crate::import_world::{transform_block_spec, transform_local_xz};
use crate::library::apply_palette_remap;
use crate::mc_version::McVersion;
use crate::mods::ModRegistry;
use crate::raycast::render_camera_png;
use crate::world::World;
use image::{ImageBuffer, Rgba};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{OnceLock, RwLock};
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
    pub scale: String,     // "micro" | "standard" | "grand"
    #[serde(default)]
    pub styles: Vec<String>,
    #[serde(default)]
    pub description_zh: String,
    #[serde(default)]
    pub size: [i32; 3],    // [w, h, d] (auto-computed if [0,0,0])
    #[serde(default = "default_unset_anchor")]
    pub anchor: [i32; 3],  // local pivot placed at target (x, y, z)
    #[serde(default = "default_facing_north")]
    pub facing: String,    // default facing ("north")
    #[serde(default = "default_mount_floor")]
    pub mount: String,     // "floor" | "ceiling" | "wall"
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
        "facade_arch/windows_small" => ("精致小窗与老虎窗（1×2 ~ 3×4）", "Small Recessed Windows & Dormers"),
        "facade_arch/windows_large" => ("大气大窗 / 尖拱 / 飘窗 / 玫瑰窗 / 落地窗", "Large Gothic, Baroque, Bay, Rose & Modern Windows"),
        "facade_arch/archways_doors" => ("门廊入口 / 石拱门 / 城堡铁闸", "Porches, Stone Archways & Portcullis Gates"),
        "facade_arch/battlements_machicolation" => ("城垛堞口 / 悬挑战廊 / 尖塔护墙", "Battlements, Machicolations & Timber Hoardings"),
        "facade_arch/buttress_gable" => ("哥特飞扶壁 / 屋顶山花 / 塔尖宝顶", "Flying Buttresses, Roof Gables & Spire Finials"),
        "facade_arch/balcony_overhang" => ("悬挑木阳台 / 石雕回廊栏板", "Overhanging Balconies & Stone Balustrades"),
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
        "interior/workshop_forge" => ("铁匠铺锻造炉 / 旋转楼梯 / 领主王座", "Blacksmith Forges, Spiral Stairs & Thrones"),

        "street_industry" => ("街景道具与机械工业", "Street Props & Industrial"),
        "street_industry/crane_waterwheel" => ("塔楼悬臂吊机 / 磨坊水车 / 商铺悬牌 / 货堆", "Tower Cranes, Waterwheels, Shop Signs & Cargo"),
        "street_industry/steam_pipe_valve" => ("蒸汽铜管 / 阀门锅炉", "Steam Pipes, Valves & Boilers"),
        "street_industry/electrical_console" => ("配电柜 / 工业仪表盘", "Breaker Panels & Consoles"),
        "street_industry/wheel_carriage" => ("手推货车 / 舰炮车轮", "Handcarts & Ship Cannons"),
        "street_industry/well_winch" => ("村口古井 / 砂轮绞盘", "Wells & Winches"),
        "street_industry/bench_stall_post" => ("公园长椅 / 市集摊棚 / 邮筒 / 拴船柱", "Benches, Stalls, Postboxes & Bollards"),

        "garden_nature" => ("园林水景与自然小品", "Garden, Water & Nature"),
        "garden_nature/fountain_birdbath" => ("鸟浴盆 / 庭院叠水喷泉", "Birdbaths & Courtyard Fountains"),
        "garden_nature/bonsai_planter" => ("室内盆景 / 庭院树池", "Bonsai & Tree Planters"),
        "garden_nature/bamboo_water" => ("日式竹筒惊鹿水景", "Japanese Shishi-Odoshi Water"),
        "garden_nature/pier_bollard" => ("木栈道码头灯柱", "Timber Pier Pilings & Lamps"),
        "garden_nature/pergola_bridge" => ("垂藤花架凉棚 / 悬吊花篮 / 小溪拱桥", "Vine Pergolas, Hanging Baskets & Footbridges"),

        // Expanded Civilizational, Roof, Modern, Cyberpunk, Fantasy, Agriculture, Terrain & Transport Branches (v1.0.8)
        "east_asian_arch" => ("东亚古建与东方园林构件", "East Asian Imperial & Zen Architecture"),
        "east_asian_arch/chinese" => ("中式古建（唐宋明清/苏式园林）", "Chinese Tang-Song-Ming-Qing & Garden"),
        "east_asian_arch/chinese/dougong" => ("中式斗拱 / 飞檐翘角 / 雀替梁架", "Chinese Dougong, Flying Eaves & Brackets"),
        "east_asian_arch/chinese/paifang_gates" => ("牌坊 / 垂花门 / 影壁照壁 / 石狮", "Paifang, Festoon Gates, Screen Walls & Lions"),
        "east_asian_arch/chinese/garden_pavilions" => ("月洞门 / 花漏窗 / 美人靠 / 假山茶席", "Moon Gates, Lattice Windows, Rockery & Tea Pavilions"),
        "east_asian_arch/jiangnan" => ("江南水乡与徽派文人木构（Morphogen 精耕族）", "Jiangnan Canal & Huizhou Scholar Timber"),
        "east_asian_arch/jiangnan/matouqiang" => ("马头墙叠落 / 翘角砖雕 / 粉墙黛瓦脊", "Horse-Head Gable Walls & Slate Ridges"),
        "east_asian_arch/jiangnan/corridor_windows" => ("临水美人靠 / 冰裂花漏窗 / 青石埠头", "Meirenkao Corridors, Lattice Windows & Canal Docks"),
        "east_asian_arch/japanese" => ("日式和风与禅意庭院", "Japanese Zen, Shrine & Edo Machiya"),
        "east_asian_arch/japanese/torii_shrine" => ("鸟居 / 手水舍 / 神社灯笼", "Torii Gates, Chozuya & Shrine Lanterns"),
        "east_asian_arch/japanese/zen_garden" => ("枯山水石组 / 缘侧廊檐 / 温泉池边", "Karesansui Zen Stones, Engawa & Onsen"),
        "east_asian_arch/japanese/machiya_shop" => ("障子推拉门 / 暖帘商铺 / 竹篱笆", "Shoji Screens, Noren Shops & Bamboo Fences"),

        "roof_spires" => ("屋顶收口 / 老虎窗 / 脊饰与尖塔", "Roofs, Dormers, Ridge Ornaments & Spires"),
        "roof_spires/dormers_gables" => ("多坡度老虎窗 / 巴洛克山花 / 山墙悬鱼", "Dormers, Baroque Pediments & Gable Pendants"),
        "roof_spires/finials_spires" => ("琉璃脊兽 / 塔尖宝顶 / 钟楼尖冠", "Ridge Beasts, Pagoda Finials & Spire Crowns"),
        "roof_spires/corner_eaves" => ("L型飞檐转角 / 檐口收边 / 瓦当挑檐", "L-Corner Flying Eaves & Roof Edge Caps"),

        "desert_byzantine" => ("荒漠 / 拜占庭 / 丝路绿洲建筑", "Desert, Byzantine & Silk Road Architecture"),
        "desert_byzantine/arches_mashrabiya" => ("马蹄拱 / 尖拱廊柱 / 镂空花砖窗", "Horseshoe Arches & Mashrabiya Lattice Windows"),
        "desert_byzantine/domes_oasis" => ("洋葱穹顶冠饰 / 绿洲水渠喷泉", "Onion Dome Finials & Oasis Canals"),
        "desert_byzantine/bazaar_caravan" => ("集市彩篷货摊 / 商队驼棚 / 棕榈微景", "Bazaar Canopies, Caravan Shelters & Palms"),

        "modern_civic" => ("现代极简与城市市政设施", "Modern Minimalist & Municipal Streetscape"),
        "modern_civic/facade_glazing" => ("玻璃幕墙转角 / 遮阳百叶 / 悬挑雨棚", "Curtain Wall Corners, Louvers & Cantilever Canopies"),
        "modern_civic/street_municipal" => ("公交站台 / 红绿灯 / 电话亭 / 消防栓 / 垃圾箱", "Bus Stops, Traffic Lights, Hydrants & Street Civic"),
        "modern_civic/rooftop_hvac" => ("空调外机 / 太阳能板 / 屋顶冷却塔", "HVAC Units, Solar Arrays & Cooling Towers"),
        "modern_civic/plaza_recreation" => ("自动扶梯 / 泳池跳台沙滩伞 / 咖啡外摆雕塑", "Escalators, Pool Decks, Cafe Seating & Sculptures"),

        "cyber_scifi" => ("赛博朋克 / 科幻工业与太空舱", "Cyberpunk, Sci-Fi & Space Infrastructure"),
        "cyber_scifi/neon_signage" => ("多层全息霓虹灯牌 / 发光广告塔", "Multi-Tier Neon Holosigns & Ad Towers"),
        "cyber_scifi/industrial_vents" => ("巨型排风扇 / 电缆桥架 / 管道簇", "Giant Exhaust Fans, Cable Trays & Conduit Bundles"),
        "cyber_scifi/tech_consoles" => ("全息控制台 / 服务器机柜 / 扫描闸门", "Holo Consoles, Server Racks & Scanner Gates"),
        "cyber_scifi/airlock_reactor" => ("气闸舱门 / 能量反应堆 / 机甲维修机械臂", "Airlock Doors, Energy Reactors & Mech Arms"),

        "fantasy_magic" => ("奇幻精灵 / 秘术法阵与自然魔法", "Fantasy, Elven & Arcane Magic"),
        "fantasy_magic/elven_arches" => ("精灵雕花拱门 / 发光藤灯 / 树桥", "Elven Carved Arches & Glowing Vine Lamps"),
        "fantasy_magic/arcane_runes" => ("浮空符文法阵 / 占星仪 / 法师书塔药水架", "Arcane Rune Circles, Orreries & Wizard Props"),
        "fantasy_magic/nature_magical" => ("水晶簇矿脉 / 巨型蘑菇屋构件 / 秘境泉眼", "Crystal Veins, Giant Mushroom Trim & Mystic Springs"),

        "agriculture_craft" => ("农林工坊 / 蒸汽港口与中世纪攻防", "Agriculture, Craft Workshops, Port & Siege"),
        "agriculture_craft/mills_windmills" => ("风车翼片 / 磨盘 / 磨坊水渠水车", "Windmill Sails, Millstones & Mill Flumes"),
        "agriculture_craft/farm_winery" => ("蜂场 / 酒庄木桶窖 / 马厩饮水槽 / 维多利亚温室", "Apiaries, Wine Cellars, Stables & Greenhouses"),
        "agriculture_craft/siege_fortress" => ("吊桥绞盘 / 钟楼巨钟架 / 攻城弩与投石机", "Drawbridge Winches, Belfries, Ballista & Trebuchet"),
        "agriculture_craft/heavy_industry" => ("咬合齿轮组 / 港口龙门吊 / 矿井提升架 / 水塔高炉", "Interlocking Gears, Gantry Cranes, Mine Headframes & Furnaces"),

        "terrain_transitions" => ("地形衔接与坡地过渡构件", "Terrain Transitions, Cliffs & Crossing Caps"),
        "terrain_transitions/cliff_supports" => ("断崖支护拱 / 坡地吊脚斜撑 / 栈道悬架", "Cliff Support Arches & Hillside Stilt Braces"),
        "terrain_transitions/retaining_drainage" => ("挡土墙排水孔 / 护坡石阶 / 坎墙收口", "Retaining Wall Weep Holes & Terraced Steps"),
        "terrain_transitions/water_crossings" => ("溪流踏步石 / 瀑布跌水岩壁 / 木索吊桥", "Stream Stepping Stones, Waterfall Ledges & Rope Bridges"),

        "transport_vehicles" => ("交通载具与航海航空微缩", "Transport, Vehicles, Ships & Aircraft"),
        "transport_vehicles/carriages_wagons" => ("中世纪马车 / 蓬车 / 商队货车", "Medieval Carriages, Covered Wagons & Carts"),
        "transport_vehicles/modern_rail_road" => ("蒸汽机车头 / 现代小车 / 复古货车 / 矿车漏斗", "Steam Locomotives, Cars, Trucks & Minecart Loaders"),
        "transport_vehicles/ships_harbor" => ("帆船桅杆索具 / 划艇救生艇 / 船锚集装箱", "Ship Masts, Rowboats, Anchors & Containers"),
        "transport_vehicles/airships_scifi" => ("蒸汽飞艇吊舱 / 科幻穿梭机 / 浮空平台", "Steampunk Airship Gondolas, Shuttles & Hoverpads"),

        "interior/royal_sacred" => ("教堂祭坛 / 管风琴 / 王座华盖 / 礼仪陈设", "Cathedral Altars, Pipe Organs & Royal Canopies"),
        "interior/shop_display" => ("商店货架 / 珠宝展柜 / 面包柜台 / 试衣镜", "Shop Displays, Bakery Counters & Showcases"),
        "interior/lab_workshop" => ("实验室仪器 / 铁匠锻炉 / 附魔药水架 / 裁缝木工台", "Alchemy Labs, Forges, Enchanting & Craft Benches"),
        "interior/bedroom_living" => ("卧室帷幔床 / 双层床 / 衣柜梳妆台 / 客厅沙发组", "Beds, Wardrobes & Living Salon Suites"),
        "interior/stairs_circulation" => ("旋转楼梯 / 双跑平台楼梯 / 阁楼竖梯 / 回廊护栏", "Spiral & Landing Stairs, Attic Shafts & Galleries"),

        "monuments_ruins" => ("古典神庙遗迹 / 维京雕饰与纪念碑", "Classical Ruins, Viking Carvings & Monuments"),
        "monuments_ruins/classical_ruins" => ("古希腊断柱 / 哥特残拱 / 维京龙首 / 纪念方尖碑", "Broken Columns, Shattered Arches, Viking Gables & Obelisks"),

        // Morphogen v1.1 Priority Regional Families + 3rd Semiotic Library (Pragmatic Cues)
        "mediterranean_arch" => ("地中海暖石拱廊与赤陶庭院（Morphogen 精耕族）", "Mediterranean Lime Plaster, Loggias & Terracotta"),
        "mediterranean_arch/arches_loggia" => ("白灰拱廊 / 蓝白百叶拱窗 / 跨街石拱", "Loggia Arches, Shuttered Windows & Vaulted Passages"),
        "mediterranean_arch/terracotta_courtyard" => ("葡萄藤凉棚 / 庭院壁泉 / 陶罐橄榄台", "Vine Pergolas, Wall Fountains & Olive Planters"),
        "mediterranean_arch/coastal_balcony" => ("铁艺花箱阳台 / 山城跌落矮墙 / 陶瓦烟囱", "Juliet Balconies, Stepped Parapets & Chimneys"),

        "nordic_alpine" => ("北欧与高山木石陡坡建筑（Morphogen 精耕族）", "Nordic & Alpine Timber-Stone Steep-Roof Architecture"),
        "nordic_alpine/steep_gables" => ("维京龙首山花 / 阿尔卑斯深挑檐 / 抗雪老虎窗", "Dragon Gables, Alpine Deep Eaves & Snow Dormers"),
        "nordic_alpine/timber_stone_hearth" => ("原石大壁炉 / 檐下柴火棚 / 陡坡石墩木柱", "Fieldstone Hearths, Firewood Shelters & Stilt Piers"),
        "nordic_alpine/snow_porches" => ("防雪门廊 / 天竺葵木雕阳台 / 遮雪坡梯", "Snow Entry Porches, Alpine Balconies & Covered Stairs"),

        "classical_baroque" => ("古典主义与巴洛克列柱雕饰", "Classical & Baroque Colonnades & Pediments"),
        "classical_baroque/colonnade_pediment" => ("双联科林斯列柱 / 三角山花 / 鎏金宝瓶栏板", "Paired Columns, Triangular Pediments & Gilded Balustrades"),

        "pragmatic_cues" => ("语用学暗示技法库（Morphogen 第三库：瞭望庇护/闭合留白/片段纪念）", "Pragmatic Architectural Cues (Prospect-Refuge, Closure & Rossi Fragments)"),
        "pragmatic_cues/foreground_framing" => ("前景半遮蔽框景门洞 / 造型小树 / 低矮分景墙", "Foreground Framing Portals, Specimen Trees & Low Screen Walls"),
        "pragmatic_cues/canopy_shelter" => ("半开敞观景庇护亭 / 遮阳檐廊 / 攀藤路径拱", "Prospect-Refuge Canopies, Shaded Awnings & Arbor Paths"),
        "pragmatic_cues/rossi_fragments" => ("罗西式片段纪念残柱 / 独立标志拱 / 受控风化缺口", "Rossi Monumental Fragments & Controlled Ruin Closure"),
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

fn make_recipe(
    id: &str,
    name_zh: &str,
    name_en: &str,
    tree_path: &str,
    scale: &str,
    styles: &[&str],
    desc_zh: &str,
    remap_hints: &[&str],
    raw_voxels: &[(i32, i32, i32, &str)],
) -> MicroDetailRecipe {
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
        } else if tp.starts_with("facade_arch") || tp.starts_with("desert_byzantine") || tp.starts_with("terrain_transitions") {
            0.84
        } else if tp.starts_with("lighting") || tp.starts_with("garden_nature") || tp.starts_with("cyber_scifi") {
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
                } else if tp.contains("corridor") || tp.contains("loggia") || tp.contains("parapet") {
                    r.joints.insert("left".into(), "bay_socket".into());
                    r.joints.insert("right".into(), "bay_socket".into());
                }
            }
        }
    }

    if r.semantic_tags.is_empty() {
        if tp.contains("column") || tp.contains("dougong") || tp.contains("corbel") || tp.contains("buttress") || tp.contains("cliff_supports") || tp.contains("arches") {
            r.semantic_tags.push("load_bearing".into());
        }
        if tp.contains("window") || tp.contains("roof") || tp.contains("wall") || tp.contains("parapet") || tp.contains("gable") || tp.contains("canopy") {
            r.semantic_tags.push("enclosure".into());
        }
        if tp.contains("stairs") || tp.contains("door") || tp.contains("gate") || tp.contains("bridge") || tp.contains("porch") || tp.contains("corridor") {
            r.semantic_tags.push("circulation".into());
        }
        if tp.contains("water") || tp.contains("fountain") || id.contains("fountain") || id.contains("pond") {
            r.semantic_tags.push("water".into());
        }
        if tp.contains("garden") || tp.contains("flower") || tp.contains("tree") || tp.contains("pergola") || id.contains("bonsai") {
            r.semantic_tags.push("vegetation".into());
        }
        if r.semantic_tags.is_empty() {
            r.semantic_tags.push("ornament".into());
        }
    }

    if r.gestalt_strategy.is_empty() {
        r.gestalt_strategy = if tp.starts_with("pragmatic_cues") || tp.contains("ruin") || tp.contains("arch") || tp.contains("window") {
            "closure".into()
        } else if tp.contains("corridor") || tp.contains("balustrade") || tp.contains("parapet") || tp.contains("gutter") || tp.contains("gable") {
            "continuity".into()
        } else if tp.starts_with("lighting") || tp.starts_with("street_industry") || tp.contains("seating") {
            "proximity".into()
        } else {
            "similarity".into()
        };
    }
}

/// Complete built-in curated catalog of 48+ high-craft, scale-tiered, survival-legal MC micro-details!
pub fn builtin_detail_recipes() -> Vec<MicroDetailRecipe> {
    vec![
        // ==================== 1. LIGHTING ====================
        make_recipe(
            "victorian_streetlamp_micro",
            "微型维多利亚铁艺路灯",
            "Micro Victorian Streetlamp",
            "lighting/streetlamp",
            "micro",
            &["victorian", "medieval", "gothic", "steampunk"],
            "1×5×2 极简窄路灯：深板岩基座 + 细铁杆 + 顶部悬臂 + 下挂提灯，无悬空零占地，适合窄巷与庭院小径。",
            &["stone:deepslate_brick -> stone_brick", "wood:spruce -> dark_oak"],
            &[
                (0, 0, 0, "deepslate_brick_wall"),
                (0, 1, 0, "iron_bars"),
                (0, 2, 0, "iron_bars"),
                (0, 3, 0, "deepslate_brick_wall"),
                (0, 3, -1, "spruce_fence_gate[facing=east]"),
                (0, 2, -1, "lantern[hanging=true]"),
                (0, 4, 0, "deepslate_brick_slab[type=bottom]"),
            ],
        ),
        make_recipe(
            "classic_iron_streetlamp",
            "标准悬臂铁艺街灯",
            "Classic Cantilever Streetlamp",
            "lighting/streetlamp",
            "standard",
            &["medieval", "victorian", "european"],
            "1×5×2 标准单臂街灯：石砖底座 + 铁栏细杆 + 云杉栅栏门悬臂 + 吊灯 + 石板帽檐。",
            &["stone:stone_brick -> deepslate_brick", "wood:spruce -> dark_oak"],
            &[
                (0, 0, 0, "stone_brick_wall"),
                (0, 1, 0, "stone_brick_wall"),
                (0, 2, 0, "iron_bars"),
                (0, 3, 0, "iron_bars"),
                (0, 4, 0, "stone_brick_wall"),
                (0, 4, -1, "spruce_fence_gate[facing=east]"),
                (0, 3, -1, "lantern[hanging=true]"),
                (0, 5, 0, "stone_brick_slab[type=bottom]"),
            ],
        ),
        make_recipe(
            "double_arm_avenue_lamp",
            "大道双臂对称路灯",
            "Double-Arm Avenue Lamppost",
            "lighting/streetlamp",
            "standard",
            &["victorian", "baroque", "neoclassical"],
            "3×5×1 巴黎/欧式大道双臂对称路灯：铁砧底座 + 雕纹石墙 + 双向云杉悬臂与双提灯。",
            &["stone:deepslate_brick -> polished_blackstone_brick", "wood:spruce -> dark_oak"],
            &[
                (0, 0, 0, "anvil[facing=north]"),
                (0, 1, 0, "deepslate_brick_wall"),
                (0, 2, 0, "deepslate_brick_wall"),
                (0, 3, 0, "deepslate_brick_wall"),
                (0, 4, 0, "deepslate_brick_wall"),
                (-1, 4, 0, "spruce_fence"),
                (1, 4, 0, "spruce_fence"),
                (-1, 3, 0, "lantern[hanging=true]"),
                (1, 3, 0, "lantern[hanging=true]"),
                (0, 5, 0, "oxidized_lightning_rod[facing=up]"),
            ],
        ),
        make_recipe(
            "grand_plaza_lamppost",
            "宏大广场纪念碑灯柱",
            "Grand Plaza Monumental Lamppost",
            "lighting/streetlamp",
            "grand",
            &["neoclassical", "baroque", "gothic", "opera"],
            "3×7×3 广场级宏大灯柱：倒置楼梯基台 + 雕纹石芯 + 活板门包框暖灯罩 + 青铜避雷塔尖。",
            &["stone:deepslate_brick -> quartz", "wood:dark_oak -> spruce"],
            &[
                (-1, 0, 0, "deepslate_brick_stairs[facing=east,half=bottom]"),
                (1, 0, 0, "deepslate_brick_stairs[facing=west,half=bottom]"),
                (0, 0, -1, "deepslate_brick_stairs[facing=south,half=bottom]"),
                (0, 0, 1, "deepslate_brick_stairs[facing=north,half=bottom]"),
                (0, 0, 0, "chiseled_deepslate"),
                (0, 1, 0, "deepslate_brick_wall"),
                (0, 2, 0, "deepslate_brick_wall"),
                (0, 3, 0, "deepslate_brick_wall"),
                (0, 4, 0, "chiseled_deepslate"),
                (0, 5, 0, "ochre_froglight"),
                (-1, 5, 0, "dark_oak_trapdoor[facing=west,open=true]"),
                (1, 5, 0, "dark_oak_trapdoor[facing=east,open=true]"),
                (0, 5, -1, "dark_oak_trapdoor[facing=north,open=true]"),
                (0, 5, 1, "dark_oak_trapdoor[facing=south,open=true]"),
                (0, 6, 0, "oxidized_cut_copper"),
                (0, 7, 0, "oxidized_lightning_rod[facing=up]"),
            ],
        ),
        make_recipe(
            "iron_chain_pendant",
            "微型铁链吊灯",
            "Micro Iron Chain Pendant",
            "lighting/chandelier",
            "micro",
            &["medieval", "rustic", "gothic"],
            "1×3×1 简洁走廊/门廊悬吊铁艺灯：双节铁链 + 提灯。",
            &[],
            &[
                (0, 2, 0, "iron_chain[axis=y]"),
                (0, 1, 0, "iron_chain[axis=y]"),
                (0, 0, 0, "lantern[hanging=true]"),
            ],
        ),
        make_recipe(
            "medieval_wheel_chandelier",
            "中世纪木轮铁链枝形吊灯",
            "Medieval Wheel Chandelier",
            "lighting/chandelier",
            "standard",
            &["medieval", "tavern", "fantasy"],
            "3×4×3 大厅主吊灯：铁链垂吊 + 十字木栅栏灯架 + 底部黄铜钟芯 + 四角烛台与吊灯。",
            &["wood:spruce -> dark_oak"],
            &[
                (0, 3, 0, "iron_chain[axis=y]"),
                (0, 2, 0, "iron_chain[axis=y]"),
                (0, 1, 0, "spruce_fence"),
                (-1, 1, 0, "spruce_fence"),
                (1, 1, 0, "spruce_fence"),
                (0, 1, -1, "spruce_fence"),
                (0, 1, 1, "spruce_fence"),
                (0, 0, 0, "bell[attachment=ceiling]"),
                (-1, 0, 0, "lantern[hanging=true]"),
                (1, 0, 0, "lantern[hanging=true]"),
                (0, 0, -1, "lantern[hanging=true]"),
                (0, 0, 1, "lantern[hanging=true]"),
                (-1, 2, 0, "candle[candles=2,lit=true]"),
                (1, 2, 0, "candle[candles=2,lit=true]"),
            ],
        ),
        make_recipe(
            "cathedral_tiered_chandelier",
            "大教堂双层巨型锻铁吊灯",
            "Cathedral Tiered Chandelier",
            "lighting/chandelier",
            "grand",
            &["gothic", "baroque", "opera", "cathedral"],
            "5×5×5 歌剧院/大教堂级双层吊灯：铁链悬索 + 暖光核心 + 铁栏杆外环 + 8 盏垂挂提灯与金钟。",
            &["wood:dark_oak -> spruce"],
            &[
                (0, 4, 0, "iron_chain[axis=y]"),
                (0, 3, 0, "iron_chain[axis=y]"),
                (0, 2, 0, "ochre_froglight"),
                (-1, 2, 0, "iron_bars"),
                (1, 2, 0, "iron_bars"),
                (0, 2, -1, "iron_bars"),
                (0, 2, 1, "iron_bars"),
                (-2, 2, 0, "dark_oak_trapdoor[facing=west,half=top,open=false]"),
                (2, 2, 0, "dark_oak_trapdoor[facing=east,half=top,open=false]"),
                (0, 2, -2, "dark_oak_trapdoor[facing=north,half=top,open=false]"),
                (0, 2, 2, "dark_oak_trapdoor[facing=south,half=top,open=false]"),
                (-1, 2, -1, "dark_oak_slab[type=top]"),
                (1, 2, -1, "dark_oak_slab[type=top]"),
                (-1, 2, 1, "dark_oak_slab[type=top]"),
                (1, 2, 1, "dark_oak_slab[type=top]"),
                (-2, 1, 0, "lantern[hanging=true]"),
                (2, 1, 0, "lantern[hanging=true]"),
                (0, 1, -2, "lantern[hanging=true]"),
                (0, 1, 2, "lantern[hanging=true]"),
                (-1, 1, -1, "lantern[hanging=true]"),
                (1, 1, -1, "lantern[hanging=true]"),
                (-1, 1, 1, "lantern[hanging=true]"),
                (1, 1, 1, "lantern[hanging=true]"),
                (0, 1, 0, "iron_chain[axis=y]"),
                (0, 0, 0, "bell[attachment=ceiling]"),
            ],
        ),
        make_recipe(
            "wall_grindstone_sconce",
            "砂轮托臂中世纪壁灯",
            "Wall Grindstone Sconce",
            "lighting/wall_sconce",
            "micro",
            &["medieval", "gothic", "dungeon"],
            "1×2×1 贴墙砂轮托臂 + 下挂铁艺灯笼，零占地凸显立体悬挑。",
            &[],
            &[
                (0, 1, 0, "grindstone[face=wall,facing=north]"),
                (0, 0, 0, "lantern[hanging=true]"),
            ],
        ),
        make_recipe(
            "palace_candelabra_sconce",
            "宫廷多烛壁灯架",
            "Palace Candelabra Sconce",
            "lighting/wall_sconce",
            "standard",
            &["baroque", "neoclassical", "opera"],
            "1×3×2 雕纹石壁座 + 铁栏悬臂 + 三支点亮蜡烛，适合走廊柱侧。",
            &["stone:stone_brick -> quartz"],
            &[
                (0, 1, 1, "chiseled_stone_bricks"),
                (0, 1, 0, "stone_brick_slab[type=top]"),
                (0, 2, 0, "candle[candles=3,lit=true]"),
                (0, 0, 1, "stone_brick_stairs[facing=south,half=top]"),
            ],
        ),
        make_recipe(
            "japanese_toro_lantern_micro",
            "微型日式石灯笼",
            "Micro Japanese Stone Lantern",
            "lighting/garden_lantern",
            "micro",
            &["japanese", "east_asian", "garden"],
            "1×3×1 枯山水庭院小石灯：安山岩石墙柱 + 暖提灯 + 石砖屋帽。",
            &["stone:stone_brick -> mossy_stone_brick"],
            &[
                (0, 0, 0, "andesite_wall"),
                (0, 1, 0, "lantern[hanging=false]"),
                (0, 2, 0, "stone_brick_slab[type=bottom]"),
            ],
        ),
        make_recipe(
            "japanese_ishi_doro",
            "标准雪见/春日日式石灯笼",
            "Japanese Ishi-Doro Stone Lantern",
            "lighting/garden_lantern",
            "standard",
            &["japanese", "east_asian", "garden"],
            "3×4×3 庭院主石灯笼：圆石墙脚 + 蛙明灯配白桦障子活板门灯箱 + 石砖斜檐宝顶。",
            &["stone:stone_brick -> tuff_brick", "wood:birch -> spruce"],
            &[
                (0, 0, 0, "cobblestone_wall"),
                (0, 1, 0, "stone_brick_slab[type=top]"),
                (0, 2, 0, "ochre_froglight"),
                (-1, 2, 0, "birch_trapdoor[facing=west,open=true]"),
                (1, 2, 0, "birch_trapdoor[facing=east,open=true]"),
                (0, 2, -1, "birch_trapdoor[facing=north,open=true]"),
                (0, 2, 1, "birch_trapdoor[facing=south,open=true]"),
                (-1, 3, 0, "stone_brick_stairs[facing=east,half=bottom]"),
                (1, 3, 0, "stone_brick_stairs[facing=west,half=bottom]"),
                (0, 3, -1, "stone_brick_stairs[facing=south,half=bottom]"),
                (0, 3, 1, "stone_brick_stairs[facing=north,half=bottom]"),
                (0, 3, 0, "stone_brick_slab[type=bottom]"),
                (0, 4, 0, "heavy_core"),
            ],
        ),
        make_recipe(
            "iron_brazier_micro",
            "微型铸铁营火盆",
            "Micro Iron Brazier",
            "lighting/brazier",
            "micro",
            &["medieval", "fantasy", "fortress"],
            "1×2×1 炼药锅火盆座 + 燃烧营火，适合城门两侧与祭坛。",
            &[],
            &[
                (0, 0, 0, "cauldron"),
                (0, 1, 0, "campfire[lit=true]"),
            ],
        ),
        make_recipe(
            "fortress_watch_brazier",
            "要塞大型石砌烽火盆",
            "Fortress Stone Brazier",
            "lighting/brazier",
            "standard",
            &["medieval", "gothic", "fortress"],
            "3×3×3 深板岩倒置楼梯火盆托盘 + 营火芯 + 四角铁栏杆护框。",
            &["stone:deepslate_brick -> blackstone"],
            &[
                (0, 0, 0, "chiseled_deepslate"),
                (-1, 1, 0, "deepslate_brick_stairs[facing=east,half=top]"),
                (1, 1, 0, "deepslate_brick_stairs[facing=west,half=top]"),
                (0, 1, -1, "deepslate_brick_stairs[facing=south,half=top]"),
                (0, 1, 1, "deepslate_brick_stairs[facing=north,half=top]"),
                (0, 1, 0, "deepslate_bricks"),
                (0, 2, 0, "campfire[lit=true]"),
                (-1, 2, 0, "iron_bars"),
                (1, 2, 0, "iron_bars"),
                (0, 2, -1, "iron_bars"),
                (0, 2, 1, "iron_bars"),
            ],
        ),

        // ==================== 2. FACADE & ARCH TRIM ====================
        make_recipe(
            "grindstone_eave_corbel",
            "微型砂轮檐下牛腿",
            "Micro Grindstone Eave Corbel",
            "facade_arch/corbel_bracket",
            "micro",
            &["medieval", "steampunk", "gothic"],
            "1×2×1 贴墙砂轮牛腿托起木质挑檐，1 格即可做出精致建筑受力感。",
            &["wood:spruce -> dark_oak"],
            &[
                (0, 0, 0, "grindstone[face=wall,facing=north]"),
                (0, 1, 0, "spruce_slab[type=top]"),
            ],
        ),
        make_recipe(
            "medieval_timber_corbel",
            "标准木构斜撑牛腿",
            "Medieval Timber Corbel",
            "facade_arch/corbel_bracket",
            "standard",
            &["medieval", "tudor", "rustic"],
            "1×3×2 阶梯倒置木楼梯 + 栅栏门斜撑 + 上半砖挑檐，用于木筋墙二层悬挑。",
            &["wood:spruce -> oak"],
            &[
                (0, 0, 1, "spruce_stairs[facing=south,half=top]"),
                (0, 1, 1, "spruce_planks"),
                (0, 1, 0, "spruce_stairs[facing=south,half=top]"),
                (0, 2, 1, "spruce_slab[type=top]"),
                (0, 2, 0, "spruce_slab[type=top]"),
                (0, 0, 0, "spruce_fence_gate[facing=east]"),
            ],
        ),
        make_recipe(
            "gothic_stone_corbel_console",
            "宏大石雕哥特牛腿托座",
            "Gothic Stone Corbel Console",
            "facade_arch/corbel_bracket",
            "grand",
            &["gothic", "neoclassical", "cathedral"],
            "3×4×2 雕纹凝灰岩心 + 双层倒置石砖楼梯叠挑 + 石墙肋柱，适合高墙檐口与阳台承托。",
            &["stone:stone_brick -> deepslate_brick"],
            &[
                (0, 0, 1, "stone_brick_wall"),
                (0, 1, 1, "stone_brick_stairs[facing=south,half=top]"),
                (-1, 2, 1, "stone_brick_stairs[facing=east,half=top]"),
                (1, 2, 1, "stone_brick_stairs[facing=west,half=top]"),
                (0, 2, 1, "chiseled_tuff"),
                (0, 2, 0, "stone_brick_stairs[facing=south,half=top]"),
                (-1, 3, 1, "stone_brick_slab[type=top]"),
                (0, 3, 1, "stone_brick_slab[type=top]"),
                (1, 3, 1, "stone_brick_slab[type=top]"),
                (-1, 3, 0, "stone_brick_slab[type=top]"),
                (0, 3, 0, "stone_brick_slab[type=top]"),
                (1, 3, 0, "stone_brick_slab[type=top]"),
            ],
        ),
        make_recipe(
            "cottage_flowerbox_micro",
            "农舍窗台活板门花箱",
            "Cottage Window Flowerbox",
            "facade_arch/window_flowerbox",
            "micro",
            &["medieval", "cottage", "rustic", "european"],
            "3×2×1 经典云杉活板门围土花箱 + 杜鹃花叶与小花盆，瞬间打破平墙单调。",
            &["wood:spruce -> dark_oak"],
            &[
                (-1, 0, 0, "spruce_trapdoor[facing=north,open=true]"),
                (0, 0, 0, "moss_block"),
                (1, 0, 0, "spruce_trapdoor[facing=north,open=true]"),
                (-1, 1, 0, "flower_pot"),
                (0, 1, 0, "flowering_azalea_leaves[persistent=true]"),
                (1, 1, 0, "azalea_leaves[persistent=true]"),
            ],
        ),
        make_recipe(
            "french_balcony_flowerbox",
            "法式铁艺窗台花箱阳台",
            "French Balcony Flowerbox",
            "facade_arch/window_flowerbox",
            "standard",
            &["baroque", "victorian", "neoclassical", "opera"],
            "3×3×2 倒置石砖牛腿托起半砖窗台 + 铁艺栏杆 + 花箱植被，欧式豪宅标配。",
            &["stone:stone_brick -> quartz"],
            &[
                (-1, 0, 1, "stone_brick_stairs[facing=south,half=top]"),
                (1, 0, 1, "stone_brick_stairs[facing=south,half=top]"),
                (-1, 1, 1, "stone_brick_slab[type=top]"),
                (0, 1, 1, "moss_block"),
                (1, 1, 1, "stone_brick_slab[type=top]"),
                (-1, 1, 0, "spruce_trapdoor[facing=north,open=true]"),
                (0, 1, 0, "spruce_trapdoor[facing=north,open=true]"),
                (1, 1, 0, "spruce_trapdoor[facing=north,open=true]"),
                (-1, 2, 1, "iron_bars"),
                (0, 2, 1, "flowering_azalea_leaves[persistent=true]"),
                (1, 2, 1, "iron_bars"),
            ],
        ),
        make_recipe(
            "rustic_shuttered_window",
            "微型百叶窗框组",
            "Micro Shuttered Window",
            "facade_arch/shutter_frame",
            "micro",
            &["medieval", "cottage", "european"],
            "3×3×1 居中玻璃板窗 + 两侧云杉实心百叶窗扇 + 上下窗台檐板。",
            &["wood:spruce -> dark_oak"],
            &[
                (-1, 0, 0, "spruce_slab[type=top]"),
                (0, 0, 0, "spruce_slab[type=top]"),
                (1, 0, 0, "spruce_slab[type=top]"),
                (-1, 1, 0, "spruce_trapdoor[facing=north,open=true]"),
                (0, 1, 0, "light_gray_stained_glass_pane"),
                (1, 1, 0, "spruce_trapdoor[facing=north,open=true]"),
                (-1, 2, 0, "spruce_trapdoor[facing=north,open=true]"),
                (0, 2, 0, "light_gray_stained_glass_pane"),
                (1, 2, 0, "spruce_trapdoor[facing=north,open=true]"),
                (0, 3, 0, "spruce_slab[type=bottom]"),
            ],
        ),
        make_recipe(
            "baroque_pediment_window",
            "标准巴洛克山花雕窗",
            "Baroque Pediment Window",
            "facade_arch/shutter_frame",
            "standard",
            &["baroque", "neoclassical", "opera"],
            "3×5×2 石英楼梯三角山花窗楣 + 内退玻璃窗 + 深色橡木巧克力方格窗扇 + 突窗台。",
            &["stone:quartz -> sandstone", "wood:dark_oak -> spruce"],
            &[
                (-1, 0, 0, "quartz_stairs[facing=south,half=top]"),
                (0, 0, 0, "quartz_slab[type=top]"),
                (1, 0, 0, "quartz_stairs[facing=south,half=top]"),
                (-1, 1, 0, "dark_oak_trapdoor[facing=north,open=true]"),
                (0, 1, 1, "light_gray_stained_glass_pane"),
                (1, 1, 0, "dark_oak_trapdoor[facing=north,open=true]"),
                (-1, 2, 0, "dark_oak_trapdoor[facing=north,open=true]"),
                (0, 2, 1, "light_gray_stained_glass_pane"),
                (1, 2, 0, "dark_oak_trapdoor[facing=north,open=true]"),
                (-1, 3, 0, "quartz_stairs[facing=east,half=bottom]"),
                (0, 3, 0, "chiseled_quartz_block"),
                (1, 3, 0, "quartz_stairs[facing=west,half=bottom]"),
                (0, 4, 0, "quartz_slab[type=bottom]"),
            ],
        ),
        make_recipe(
            "anvil_chimney_cap",
            "微型铁砧烟囱帽",
            "Micro Anvil Chimney Cap",
            "facade_arch/chimney_crown",
            "micro",
            &["medieval", "cottage", "industrial"],
            "1×3×1 红砖石墙烟道 + 铁砧烟囱帽，小木屋屋顶利器。",
            &["stone:brick -> stone_brick"],
            &[
                (0, 0, 0, "brick_wall"),
                (0, 1, 0, "brick_wall"),
                (0, 2, 0, "anvil[facing=north]"),
            ],
        ),
        make_recipe(
            "terracotta_pot_chimney",
            "标准红砖陶罐冒烟烟囱",
            "Standard Terracotta Pot Chimney",
            "facade_arch/chimney_crown",
            "standard",
            &["victorian", "tudor", "european"],
            "2×4×2 砖砌烟囱筒 + 楼梯收口 + 内藏营火冒烟 + 饰纹陶罐排烟管。",
            &["stone:brick -> deepslate_brick"],
            &[
                (0, 0, 0, "bricks"),
                (1, 0, 0, "bricks"),
                (0, 1, 0, "bricks"),
                (1, 1, 0, "bricks"),
                (0, 2, 0, "campfire[lit=true]"),
                (1, 2, 0, "brick_stairs[facing=west,half=top]"),
                (0, 2, -1, "spruce_trapdoor[facing=north,open=true]"),
                (0, 2, 1, "spruce_trapdoor[facing=south,open=true]"),
                (0, 3, 0, "decorated_pot"),
                (1, 3, 0, "brick_wall"),
            ],
        ),
        make_recipe(
            "slender_wall_column",
            "微型铁砧-石墙细柱",
            "Micro Waisted Slender Column",
            "facade_arch/column_capital",
            "micro",
            &["medieval", "gothic", "interior"],
            "1×4×1 铁砧柱础 + 石砖墙细柱身 + 漏斗柱头，适合室内回廊与凉亭。",
            &["stone:stone_brick -> deepslate_brick"],
            &[
                (0, 0, 0, "anvil[facing=north]"),
                (0, 1, 0, "stone_brick_wall"),
                (0, 2, 0, "stone_brick_wall"),
                (0, 3, 0, "hopper"),
            ],
        ),
        make_recipe(
            "classical_fluted_column",
            "标准古典凹槽罗马柱",
            "Standard Classical Fluted Column",
            "facade_arch/column_capital",
            "standard",
            &["neoclassical", "baroque", "opera", "roman"],
            "3×6×3 石英楼梯基座 + 凹槽石英柱身 + 雕纹石英柱头 + 四向倒置楼梯冠。",
            &["stone:quartz -> sandstone"],
            &[
                (0, 0, 0, "chiseled_quartz_block"),
                (-1, 0, 0, "quartz_stairs[facing=east,half=bottom]"),
                (1, 0, 0, "quartz_stairs[facing=west,half=bottom]"),
                (0, 0, -1, "quartz_stairs[facing=south,half=bottom]"),
                (0, 0, 1, "quartz_stairs[facing=north,half=bottom]"),
                (0, 1, 0, "quartz_pillar[axis=y]"),
                (0, 2, 0, "quartz_pillar[axis=y]"),
                (0, 3, 0, "quartz_pillar[axis=y]"),
                (0, 4, 0, "quartz_pillar[axis=y]"),
                (0, 5, 0, "chiseled_quartz_block"),
                (-1, 5, 0, "quartz_stairs[facing=east,half=top]"),
                (1, 5, 0, "quartz_stairs[facing=west,half=top]"),
                (0, 5, -1, "quartz_stairs[facing=south,half=top]"),
                (0, 5, 1, "quartz_stairs[facing=north,half=top]"),
            ],
        ),
        make_recipe(
            "monumental_corinthian_pier",
            "宏大神殿多立克/科林斯巨柱",
            "Grand Monumental Temple Pier",
            "facade_arch/column_capital",
            "grand",
            &["neoclassical", "baroque", "opera", "cathedral"],
            "3×8×3 殿堂级大柱：双层阶梯 plinth + 柱身石墙肋条 + 磁石/雕纹石英柱头冠（5×5 以上建议配合 subvoxel_scale=2 精雕涡卷）。",
            &["stone:quartz -> deepslate_brick"],
            &[
                (-1, 0, -1, "quartz_slab[type=bottom]"),
                (0, 0, -1, "quartz_stairs[facing=south,half=bottom]"),
                (1, 0, -1, "quartz_slab[type=bottom]"),
                (-1, 0, 0, "quartz_stairs[facing=east,half=bottom]"),
                (0, 0, 0, "chiseled_quartz_block"),
                (1, 0, 0, "quartz_stairs[facing=west,half=bottom]"),
                (-1, 0, 1, "quartz_slab[type=bottom]"),
                (0, 0, 1, "quartz_stairs[facing=north,half=bottom]"),
                (1, 0, 1, "quartz_slab[type=bottom]"),
                (0, 1, 0, "lodestone"),
                (0, 2, 0, "quartz_pillar[axis=y]"),
                (0, 3, 0, "quartz_pillar[axis=y]"),
                (0, 4, 0, "quartz_pillar[axis=y]"),
                (0, 5, 0, "quartz_pillar[axis=y]"),
                (-1, 2, 0, "diorite_wall"),
                (1, 2, 0, "diorite_wall"),
                (0, 2, -1, "diorite_wall"),
                (0, 2, 1, "diorite_wall"),
                (-1, 5, 0, "diorite_wall"),
                (1, 5, 0, "diorite_wall"),
                (0, 5, -1, "diorite_wall"),
                (0, 5, 1, "diorite_wall"),
                (0, 6, 0, "chiseled_quartz_block"),
                (-1, 6, 0, "quartz_stairs[facing=east,half=top]"),
                (1, 6, 0, "quartz_stairs[facing=west,half=top]"),
                (0, 6, -1, "quartz_stairs[facing=south,half=top]"),
                (0, 6, 1, "quartz_stairs[facing=north,half=top]"),
                (-1, 7, -1, "quartz_slab[type=bottom]"),
                (0, 7, -1, "quartz_slab[type=bottom]"),
                (1, 7, -1, "quartz_slab[type=bottom]"),
                (-1, 7, 0, "quartz_slab[type=bottom]"),
                (0, 7, 0, "lodestone"),
                (1, 7, 0, "quartz_slab[type=bottom]"),
                (-1, 7, 1, "quartz_slab[type=bottom]"),
                (0, 7, 1, "quartz_slab[type=bottom]"),
                (1, 7, 1, "quartz_slab[type=bottom]"),
            ],
        ),
        make_recipe(
            "east_asian_dougong_bracket",
            "标准中式斗拱雀替组",
            "East Asian Dougong Eave Bracket",
            "east_asian_arch/chinese/dougong",
            "standard",
            &["chinese", "japanese", "east_asian"],
            "3×3×2 红木额枋 + 阶梯外挑斗拱 + 横向栅栏门昂嘴 + 顶层檐椽。",
            &["wood:dark_oak -> crimson"],
            &[
                (-1, 0, 1, "stripped_spruce_log[axis=x]"),
                (0, 0, 1, "stripped_spruce_log[axis=x]"),
                (1, 0, 1, "stripped_spruce_log[axis=x]"),
                (0, 0, 0, "dark_oak_fence_gate[facing=east]"),
                (-1, 1, 0, "dark_oak_stairs[facing=east,half=top]"),
                (0, 1, 0, "dark_oak_stairs[facing=south,half=top]"),
                (1, 1, 0, "dark_oak_stairs[facing=west,half=top]"),
                (-1, 2, 0, "dark_oak_slab[type=top]"),
                (0, 2, 0, "dark_oak_slab[type=top]"),
                (1, 2, 0, "dark_oak_slab[type=top]"),
            ],
        ),
        make_recipe(
            "copper_downspout_pipe",
            "氧化铜屋檐落水管与雨水桶",
            "Copper Roof Downspout & Rain Barrel",
            "facade_arch/gutter_pipe",
            "micro",
            &["victorian", "medieval", "steampunk"],
            "1×5×1 漏斗集水斗 + 氧化避雷针落水管 + 地面炼药锅接水桶，建筑转角写实神细节。",
            &[],
            &[
                (0, 0, 0, "cauldron"),
                (0, 1, 0, "oxidized_lightning_rod[facing=up]"),
                (0, 2, 0, "oxidized_lightning_rod[facing=up]"),
                (0, 3, 0, "oxidized_lightning_rod[facing=up]"),
                (0, 4, 0, "hopper"),
            ],
        ),

        // ==================== 3. INTERIOR FURNITURE ====================
        make_recipe(
            "carved_dining_chair",
            "微型雕花扶手木椅",
            "Micro Carved Dining Chair",
            "interior/seating",
            "micro",
            &["medieval", "rustic", "european"],
            "1×2×1 楼梯坐垫 + 三面云杉活板门扶手与高靠背。",
            &["wood:spruce -> dark_oak"],
            &[
                (0, 0, 0, "spruce_stairs[facing=south,half=bottom]"),
                (-1, 0, 0, "spruce_trapdoor[facing=west,open=true]"),
                (1, 0, 0, "spruce_trapdoor[facing=east,open=true]"),
                (0, 1, 0, "spruce_trapdoor[facing=north,open=true]"),
            ],
        ),
        make_recipe(
            "plush_armchair_sofa",
            "标准客厅绒面三人沙发",
            "Standard Plush 3-Seat Sofa",
            "interior/seating",
            "standard",
            &["victorian", "modern", "baroque", "cottage"],
            "4×2×2 温暖楼梯/羊毛软包沙发 + 深橡木扶手 + 边几提灯。",
            &["wood:dark_oak -> spruce"],
            &[
                (-1, 0, 0, "dark_oak_trapdoor[facing=west,open=true]"),
                (0, 0, 0, "spruce_stairs[facing=south,half=bottom]"),
                (1, 0, 0, "spruce_stairs[facing=south,half=bottom]"),
                (2, 0, 0, "spruce_stairs[facing=south,half=bottom]"),
                (3, 0, 0, "spruce_slab[type=top]"),
                (3, 1, 0, "lantern[hanging=false]"),
                (0, 0, 1, "red_carpet"),
                (1, 0, 1, "red_carpet"),
                (2, 0, 1, "red_carpet"),
            ],
        ),
        make_recipe(
            "banquet_dining_table",
            "标准宴会实木长餐桌",
            "Standard Banquet Dining Table",
            "interior/seating",
            "standard",
            &["medieval", "european", "tavern"],
            "4×2×3 栅栏桌腿 + 上半砖桌面 + 白色桌旗 + 烛台与陶瓷茶杯。",
            &["wood:spruce -> oak", "color:white -> red"],
            &[
                (0, 0, 0, "spruce_fence"),
                (3, 0, 0, "spruce_fence"),
                (0, 0, 1, "spruce_fence"),
                (3, 0, 1, "spruce_fence"),
                (0, 1, 0, "spruce_slab[type=bottom]"),
                (1, 1, 0, "spruce_slab[type=bottom]"),
                (2, 1, 0, "spruce_slab[type=bottom]"),
                (3, 1, 0, "spruce_slab[type=bottom]"),
                (0, 1, 1, "spruce_slab[type=bottom]"),
                (1, 1, 1, "spruce_slab[type=bottom]"),
                (2, 1, 1, "spruce_slab[type=bottom]"),
                (3, 1, 1, "spruce_slab[type=bottom]"),
                (1, 2, 0, "candle[candles=3,lit=true]"),
                (2, 2, 1, "flower_pot"),
            ],
        ),
        make_recipe(
            "scholar_writing_desk",
            "学者书案与墨水台灯",
            "Scholar Writing Desk",
            "interior/study_library",
            "micro",
            &["medieval", "victorian", "study"],
            "3×2×1 倒置木楼梯双侧书桌柜 + 上半砖桌面 + 花盆墨水瓶 + 书桌提灯 + 讲台。",
            &["wood:spruce -> dark_oak"],
            &[
                (0, 0, 0, "spruce_stairs[facing=east,half=top]"),
                (1, 0, 0, "spruce_slab[type=top]"),
                (2, 0, 0, "spruce_stairs[facing=west,half=top]"),
                (0, 1, 0, "lantern[hanging=false]"),
                (2, 1, 0, "flower_pot"),
                (1, 0, 1, "spruce_stairs[facing=north,half=bottom]"),
            ],
        ),
        make_recipe(
            "living_bookshelf_wall",
            "虚实错落织布机书架墙",
            "Living Bookshelf Wall (Loom Trick)",
            "interior/study_library",
            "standard",
            &["medieval", "victorian", "library", "study"],
            "5×4×1 经典大神单面技巧：真书架 + 织布机(空书架) + 雕纹书架混排，配壁龛提灯与陶瓷盆景，彻底告别呆板书架墙。",
            &["wood:spruce -> dark_oak"],
            &[
                (0, 0, 0, "barrel[facing=up]"),
                (1, 0, 0, "bookshelf"),
                (2, 0, 0, "loom[facing=east]"),
                (3, 0, 0, "chiseled_bookshelf[facing=south]"),
                (4, 0, 0, "barrel[facing=up]"),
                (0, 1, 0, "bookshelf"),
                (1, 1, 0, "loom[facing=east]"),
                (2, 1, 0, "spruce_slab[type=bottom]"),
                (3, 1, 0, "bookshelf"),
                (4, 1, 0, "chiseled_bookshelf[facing=south]"),
                (2, 2, 0, "lantern[hanging=false]"),
                (0, 2, 0, "chiseled_bookshelf[facing=south]"),
                (1, 2, 0, "bookshelf"),
                (3, 2, 0, "loom[facing=east]"),
                (4, 2, 0, "bookshelf"),
                (0, 3, 0, "spruce_stairs[facing=south,half=top]"),
                (1, 3, 0, "spruce_slab[type=top]"),
                (2, 3, 0, "spruce_slab[type=top]"),
                (3, 3, 0, "spruce_slab[type=top]"),
                (4, 3, 0, "spruce_stairs[facing=south,half=top]"),
            ],
        ),
        make_recipe(
            "cottage_hearth_micro",
            "微型农舍壁炉",
            "Micro Cottage Fireplace",
            "interior/hearth_fireplace",
            "micro",
            &["medieval", "cottage", "rustic"],
            "3×3×2 石砖拱口 + 营火炉膛 + 铁栏杆挡火栅 + 石砖壁炉台。",
            &["stone:stone_brick -> cobblestone"],
            &[
                (0, 0, 0, "stone_bricks"),
                (1, 0, 0, "campfire[lit=true]"),
                (2, 0, 0, "stone_bricks"),
                (1, 0, 1, "iron_bars"),
                (0, 1, 0, "stone_brick_stairs[facing=east,half=top]"),
                (2, 1, 0, "stone_brick_stairs[facing=west,half=top]"),
                (0, 2, 0, "stone_brick_slab[type=bottom]"),
                (1, 2, 0, "stone_brick_slab[type=bottom]"),
                (2, 2, 0, "stone_brick_slab[type=bottom]"),
                (1, 2, 1, "spruce_slab[type=top]"),
            ],
        ),
        make_recipe(
            "manor_stone_fireplace",
            "标准庄园石砌壁炉",
            "Manor Grand Stone Fireplace",
            "interior/hearth_fireplace",
            "standard",
            &["medieval", "victorian", "gothic", "manor"],
            "5×4×2 深板岩壁炉拱门 + 铁栏杆护网 + 实木壁炉架摆烛台花盆 + 收分烟囱胸墙。",
            &["stone:deepslate_brick -> stone_brick", "wood:spruce -> dark_oak"],
            &[
                (0, 0, 0, "deepslate_bricks"),
                (1, 0, 0, "deepslate_bricks"),
                (2, 0, 0, "campfire[lit=true]"),
                (3, 0, 0, "deepslate_bricks"),
                (4, 0, 0, "deepslate_bricks"),
                (2, 0, 1, "iron_bars"),
                (0, 1, 0, "deepslate_brick_wall"),
                (1, 1, 0, "deepslate_brick_stairs[facing=east,half=top]"),
                (3, 1, 0, "deepslate_brick_stairs[facing=west,half=top]"),
                (4, 1, 0, "deepslate_brick_wall"),
                (0, 2, 0, "spruce_slab[type=top]"),
                (1, 2, 0, "spruce_slab[type=top]"),
                (2, 2, 0, "spruce_slab[type=top]"),
                (3, 2, 0, "spruce_slab[type=top]"),
                (4, 2, 0, "spruce_slab[type=top]"),
                (1, 3, 0, "candle[candles=3,lit=true]"),
                (2, 3, 0, "deepslate_brick_wall"),
                (3, 3, 0, "flower_pot"),
            ],
        ),
        make_recipe(
            "kitchen_sink_faucet",
            "微型厨房/浴室洗手台",
            "Micro Kitchen Sink & Faucet",
            "interior/kitchen_bath",
            "micro",
            &["medieval", "cottage", "modern"],
            "1×2×2 靠墙石背板 + 炼药锅水池 + 绊线钩水龙头，100% 实墙承托。",
            &[],
            &[
                (0, 0, 1, "smooth_quartz"),
                (0, 1, 1, "smooth_quartz"),
                (0, 0, 0, "cauldron"),
                (0, 1, 0, "tripwire_hook[facing=north]"),
            ],
        ),
        make_recipe(
            "medieval_kitchen_stove_hood",
            "标准厨房炉灶与抽油烟机",
            "Medieval Kitchen Stove & Range Hood",
            "interior/kitchen_bath",
            "standard",
            &["medieval", "cottage", "tavern"],
            "3×4×2 烟熏炉/高炉双灶 + 木桶储物柜 + 铁活板门炉盘 + 漏斗深板岩抽油烟罩。",
            &["stone:deepslate_brick -> stone_brick"],
            &[
                (0, 0, 0, "barrel[facing=up]"),
                (1, 0, 0, "smoker[facing=south]"),
                (2, 0, 0, "blast_furnace[facing=south]"),
                (1, 1, 0, "iron_trapdoor[facing=south,half=bottom,open=false]"),
                (2, 1, 0, "flower_pot"),
                (0, 2, 0, "deepslate_brick_stairs[facing=east,half=top]"),
                (1, 2, 0, "hopper"),
                (2, 2, 0, "deepslate_brick_stairs[facing=west,half=top]"),
                (1, 3, 0, "deepslate_brick_wall"),
            ],
        ),
        make_recipe(
            "grandfather_clock",
            "古典落地摆钟",
            "Vintage Grandfather Clock",
            "interior/music_clock",
            "micro",
            &["victorian", "baroque", "manor"],
            "1×3×1 实木活板门钟柜 + 内部黄铜钟摆 + 钟面 + 顶冠半砖。",
            &["wood:spruce -> dark_oak"],
            &[
                (0, 0, 0, "spruce_planks"),
                (0, 1, 0, "bell[attachment=ceiling]"),
                (-1, 1, 0, "spruce_trapdoor[facing=west,open=true]"),
                (1, 1, 0, "spruce_trapdoor[facing=east,open=true]"),
                (0, 2, 0, "chiseled_bookshelf[facing=south]"),
                (0, 3, 0, "spruce_slab[type=bottom]"),
            ],
        ),
        make_recipe(
            "upright_grand_piano",
            "标准立式古典钢琴",
            "Standard Upright Piano",
            "interior/music_clock",
            "standard",
            &["victorian", "baroque", "opera", "modern"],
            "3×2×2 深色橡木琴身 + 阳光探测器/铁轨黑白琴键 + 讲台乐谱架 + 琴凳。",
            &["wood:dark_oak -> spruce"],
            &[
                (0, 0, 0, "dark_oak_planks"),
                (1, 0, 0, "dark_oak_planks"),
                (2, 0, 0, "dark_oak_planks"),
                (0, 1, 0, "dark_oak_stairs[facing=north,half=bottom]"),
                (1, 1, 0, "daylight_detector[inverted=true]"),
                (2, 1, 0, "dark_oak_stairs[facing=north,half=bottom]"),
                (1, 2, 0, "candle[candles=2,lit=true]"),
                (1, 0, 1, "dark_oak_slab[type=bottom]"),
            ],
        ),
        make_recipe(
            "tavern_barrel_counter",
            "酒馆橡木酒桶吧台",
            "Tavern Barrel Counter",
            "interior/tavern_alchemy",
            "standard",
            &["medieval", "tavern", "rustic"],
            "4×2×2 酒桶底座配绊线钩酒龙头 + 木质吧台面 + 茶杯酒碗与提灯。",
            &["wood:spruce -> oak"],
            &[
                (0, 0, 0, "barrel[facing=south]"),
                (1, 0, 0, "barrel[facing=south]"),
                (2, 0, 0, "barrel[facing=south]"),
                (3, 0, 0, "spruce_stairs[facing=north,half=top]"),
                (0, 0, 1, "tripwire_hook[facing=south]"),
                (2, 0, 1, "tripwire_hook[facing=south]"),
                (0, 1, 0, "spruce_slab[type=bottom]"),
                (1, 1, 0, "flower_pot"),
                (2, 1, 0, "spruce_slab[type=bottom]"),
                (3, 1, 0, "lantern[hanging=false]"),
            ],
        ),
        make_recipe(
            "alchemist_workbench",
            "奇幻炼金术士工作台",
            "Alchemist Workbench",
            "interior/tavern_alchemy",
            "standard",
            &["medieval", "fantasy", "gothic"],
            "3×3×2 酿造台药剂架 + 炼药锅 + 烛台 + 虚实药典书架。",
            &["wood:spruce -> dark_oak"],
            &[
                (0, 0, 0, "cauldron"),
                (1, 0, 0, "spruce_slab[type=top]"),
                (2, 0, 0, "barrel[facing=up]"),
                (1, 1, 0, "brewing_stand[has_bottle_0=true,has_bottle_1=true,has_bottle_2=true]"),
                (2, 1, 0, "candle[candles=3,lit=true]"),
                (0, 2, 0, "bookshelf"),
                (1, 2, 0, "loom[facing=east]"),
                (2, 2, 0, "bookshelf"),
            ],
        ),
        make_recipe(
            "canopy_four_poster_bed",
            "古典四柱帷幔床",
            "Canopy Four-Poster Bed",
            "interior/bedroom_living",
            "standard",
            &["medieval", "baroque", "victorian"],
            "3×4×3 四根深色橡木栅栏床柱 + 红色绒面床体 + 白色枕头 + 实木活板门床顶冠。",
            &["wood:dark_oak -> spruce", "color:red -> blue"],
            &[
                (0, 0, 0, "dark_oak_fence"),
                (2, 0, 0, "dark_oak_fence"),
                (0, 0, 2, "dark_oak_fence"),
                (2, 0, 2, "dark_oak_fence"),
                (1, 0, 0, "white_wool"),
                (1, 0, 1, "red_wool"),
                (1, 0, 2, "red_wool"),
                (0, 1, 0, "dark_oak_fence"),
                (2, 1, 0, "dark_oak_fence"),
                (0, 1, 2, "dark_oak_fence"),
                (2, 1, 2, "dark_oak_fence"),
                (0, 2, 0, "dark_oak_fence"),
                (2, 2, 0, "dark_oak_fence"),
                (0, 2, 2, "dark_oak_fence"),
                (2, 2, 2, "dark_oak_fence"),
                (0, 3, 0, "dark_oak_slab[type=bottom]"),
                (1, 3, 0, "dark_oak_trapdoor[facing=north,half=bottom,open=false]"),
                (2, 3, 0, "dark_oak_slab[type=bottom]"),
                (0, 3, 1, "dark_oak_trapdoor[facing=west,half=bottom,open=false]"),
                (1, 3, 1, "lantern[hanging=true]"),
                (2, 3, 1, "dark_oak_trapdoor[facing=east,half=bottom,open=false]"),
                (0, 3, 2, "dark_oak_slab[type=bottom]"),
                (1, 3, 2, "dark_oak_trapdoor[facing=south,half=bottom,open=false]"),
                (2, 3, 2, "dark_oak_slab[type=bottom]"),
            ],
        ),

        // ==================== 4. STREET & INDUSTRIAL ====================
        make_recipe(
            "copper_steam_valve",
            "蒸汽朋克铜管阀门组",
            "Steampunk Copper Steam Pipe & Valve",
            "street_industry/steam_pipe_valve",
            "micro",
            &["steampunk", "industrial", "cyberpunk"],
            "3×2×1 水平铜避雷针管道 + 铁砧法兰接头 + 铜格栅阀体 + 拉杆手轮。",
            &[],
            &[
                (0, 0, 0, "lightning_rod[facing=east]"),
                (1, 0, 0, "copper_grate"),
                (2, 0, 0, "lightning_rod[facing=west]"),
                (1, 1, 0, "lever[face=floor,facing=north]"),
            ],
        ),
        make_recipe(
            "steampunk_boiler_manifold",
            "标准蒸汽锅炉与控制柜",
            "Steampunk Boiler & Control Manifold",
            "street_industry/steam_pipe_valve",
            "standard",
            &["steampunk", "industrial"],
            "3×3×2 高炉锅炉体 + 合成器黄铜仪表箱 + 氧化铜格栅 + 漏斗排汽口与铜管。",
            &[],
            &[
                (0, 0, 0, "blast_furnace[facing=south]"),
                (1, 0, 0, "crafter"),
                (2, 0, 0, "copper_grate"),
                (0, 1, 0, "hopper"),
                (1, 1, 0, "lever[face=floor,facing=south]"),
                (2, 1, 0, "lightning_rod[facing=up]"),
                (0, 2, 0, "oxidized_lightning_rod[facing=up]"),
                (2, 2, 0, "lightning_rod[facing=up]"),
            ],
        ),
        make_recipe(
            "industrial_breaker_panel",
            "工业配电箱与指示仪表",
            "Industrial Breaker & Console Panel",
            "street_industry/electrical_console",
            "micro",
            &["industrial", "cyberpunk", "modern", "steampunk"],
            "2×2×1 高炉铆钉暗铁面 + 侦测器红点指示灯 + 顶置拉杆电闸 + 铁门盖板。",
            &[],
            &[
                (0, 0, 0, "blast_furnace[facing=east]"),
                (1, 0, 0, "observer[facing=north]"),
                (0, 1, 0, "iron_trapdoor[facing=south,open=true]"),
                (1, 1, 0, "lever[face=floor,facing=south]"),
            ],
        ),
        make_recipe(
            "medieval_handcart",
            "中世纪砂轮双轮手推货车",
            "Medieval Grindstone Handcart",
            "transport_vehicles/carriages_wagons",
            "micro",
            &["medieval", "market", "rustic"],
            "3×2×2 两侧砂轮充当真木轮 + 云杉车斗 + 木桶干草货物 + 栅栏门车把。",
            &["wood:spruce -> oak"],
            &[
                (0, 0, 0, "grindstone[face=floor,facing=east]"),
                (1, 0, 0, "spruce_slab[type=top]"),
                (2, 0, 0, "spruce_fence_gate[facing=north]"),
                (0, 0, 1, "grindstone[face=floor,facing=east]"),
                (1, 0, 1, "spruce_slab[type=top]"),
                (2, 0, 1, "spruce_fence_gate[facing=north]"),
                (1, 1, 0, "barrel[facing=up]"),
                (1, 1, 1, "hay_block[axis=y]"),
            ],
        ),
        make_recipe(
            "naval_ship_cannon",
            "帆船/城防古典火炮",
            "Naval Ship Cannon",
            "agriculture_craft/siege_fortress",
            "standard",
            &["medieval", "nautical", "fortress", "steampunk"],
            "3×2×2 深板岩炮架 + 砂轮炮轮 + 铁砧炮身 + 发射器圆形炮口。",
            &[],
            &[
                (0, 0, 0, "grindstone[face=floor,facing=north]"),
                (1, 0, 0, "deepslate_brick_stairs[facing=east,half=bottom]"),
                (0, 1, 0, "dispenser[facing=west]"),
                (1, 1, 0, "anvil[facing=west]"),
                (2, 1, 0, "deepslate_brick_wall"),
            ],
        ),
        make_recipe(
            "village_roof_well",
            "村口砂轮绞盘古井",
            "Village Roofed Well with Winch",
            "street_industry/well_winch",
            "standard",
            &["medieval", "cottage", "rustic"],
            "3×5×3 石砖井台 + 井水 + 双木柱 + 砂轮绞盘 + 铁链井绳 + 人字坡木屋顶。",
            &["stone:stone_brick -> cobblestone", "wood:spruce -> oak"],
            &[
                (0, 0, 0, "stone_brick_stairs[facing=south,half=bottom]"),
                (1, 0, 0, "stone_brick_stairs[facing=south,half=bottom]"),
                (2, 0, 0, "stone_brick_stairs[facing=south,half=bottom]"),
                (0, 0, 1, "stone_brick_stairs[facing=east,half=bottom]"),
                (1, 0, 1, "water"),
                (2, 0, 1, "stone_brick_stairs[facing=west,half=bottom]"),
                (0, 0, 2, "stone_brick_stairs[facing=north,half=bottom]"),
                (1, 0, 2, "stone_brick_stairs[facing=north,half=bottom]"),
                (2, 0, 2, "stone_brick_stairs[facing=north,half=bottom]"),
                (0, 1, 1, "spruce_fence"),
                (2, 1, 1, "spruce_fence"),
                (1, 1, 1, "iron_chain[axis=y]"),
                (0, 2, 1, "spruce_fence"),
                (2, 2, 1, "spruce_fence"),
                (1, 2, 1, "grindstone[face=ceiling,facing=north]"),
                (0, 3, 0, "spruce_stairs[facing=south,half=bottom]"),
                (1, 3, 0, "spruce_stairs[facing=south,half=bottom]"),
                (2, 3, 0, "spruce_stairs[facing=south,half=bottom]"),
                (0, 3, 2, "spruce_stairs[facing=north,half=bottom]"),
                (1, 3, 2, "spruce_stairs[facing=north,half=bottom]"),
                (2, 3, 2, "spruce_stairs[facing=north,half=bottom]"),
                (0, 4, 1, "spruce_slab[type=bottom]"),
                (1, 4, 1, "spruce_slab[type=bottom]"),
                (2, 4, 1, "spruce_slab[type=bottom]"),
            ],
        ),
        make_recipe(
            "park_bench_micro",
            "街边实木公园长椅",
            "Park Wooden Bench",
            "street_industry/bench_stall_post",
            "micro",
            &["victorian", "european", "modern", "garden"],
            "3×1×1 三联云杉楼梯座面 + 两侧铁/木活板门扶手。",
            &["wood:spruce -> oak"],
            &[
                (0, 0, 0, "spruce_trapdoor[facing=west,open=true]"),
                (1, 0, 0, "spruce_stairs[facing=north,half=bottom]"),
                (2, 0, 0, "spruce_stairs[facing=north,half=bottom]"),
                (3, 0, 0, "spruce_trapdoor[facing=east,open=true]"),
            ],
        ),
        make_recipe(
            "harbor_mooring_bollard",
            "港口铁砧系缆桩",
            "Harbor Mooring Bollard",
            "street_industry/bench_stall_post",
            "micro",
            &["nautical", "medieval", "industrial"],
            "1×2×1 码头铁砧系缆桩 + 垂挂铁链，港口码头灵魂点缀。",
            &[],
            &[
                (0, 0, 0, "anvil[facing=north]"),
                (0, 0, 1, "iron_chain[axis=z]"),
            ],
        ),
        make_recipe(
            "market_awning_stall",
            "中世纪市集红白条纹摊位",
            "Medieval Market Awning Stall",
            "street_industry/bench_stall_post",
            "standard",
            &["medieval", "market", "european"],
            "5×4×3 四柱木架 + 红白条纹地毯遮阳篷 + 木桶/干草/堆肥桶货箱 + 提灯。",
            &["wood:spruce -> oak", "color:red -> blue"],
            &[
                (0, 0, 0, "spruce_fence"),
                (4, 0, 0, "spruce_fence"),
                (0, 0, 2, "spruce_fence"),
                (4, 0, 2, "spruce_fence"),
                (1, 0, 0, "barrel[facing=up]"),
                (2, 0, 0, "composter"),
                (3, 0, 0, "hay_block[axis=y]"),
                (0, 1, 0, "spruce_fence"),
                (4, 1, 0, "spruce_fence"),
                (0, 1, 2, "spruce_fence"),
                (4, 1, 2, "spruce_fence"),
                (0, 2, 0, "spruce_fence"),
                (4, 2, 0, "spruce_fence"),
                (0, 2, 2, "spruce_fence"),
                (4, 2, 2, "spruce_fence"),
                (1, 2, 2, "spruce_trapdoor[facing=north,half=top,open=false]"),
                (2, 2, 2, "spruce_trapdoor[facing=north,half=top,open=false]"),
                (3, 2, 2, "spruce_trapdoor[facing=north,half=top,open=false]"),
                (2, 2, 0, "lantern[hanging=true]"),
                (0, 3, 0, "red_wool"),
                (1, 3, 0, "white_wool"),
                (2, 3, 0, "red_wool"),
                (3, 3, 0, "white_wool"),
                (4, 3, 0, "red_wool"),
                (0, 3, 1, "red_wool"),
                (1, 3, 1, "white_wool"),
                (2, 3, 1, "red_wool"),
                (3, 3, 1, "white_wool"),
                (4, 3, 1, "red_wool"),
                (0, 3, 2, "red_carpet"),
                (1, 3, 2, "white_carpet"),
                (2, 3, 2, "red_carpet"),
                (3, 3, 2, "white_carpet"),
                (4, 3, 2, "red_carpet"),
            ],
        ),

        // ==================== 5. GARDEN & NATURE ====================
        make_recipe(
            "stone_birdbath",
            "微型花园石雕鸟浴盆",
            "Micro Garden Stone Birdbath",
            "garden_nature/fountain_birdbath",
            "micro",
            &["garden", "cottage", "european"],
            "1×2×1 石砖石墙细柱 + 炼药锅/水盆，适合小花园草坪中心。",
            &["stone:stone_brick -> andesite"],
            &[
                (0, 0, 0, "stone_brick_wall"),
                (0, 1, 0, "cauldron"),
            ],
        ),
        make_recipe(
            "courtyard_tiered_fountain",
            "标准庭院大理石叠水喷泉",
            "Courtyard Tiered Quartz Fountain",
            "garden_nature/fountain_birdbath",
            "standard",
            &["neoclassical", "baroque", "garden", "european"],
            "5×4×5 平滑石英楼梯围池 + 清水 + 闪长岩墙中心水柱 + 上层半砖溢水盘。",
            &["stone:smooth_quartz -> stone_brick"],
            &[
                (-1, 0, -2, "smooth_quartz_stairs[facing=south,half=bottom]"),
                (0, 0, -2, "smooth_quartz_stairs[facing=south,half=bottom]"),
                (1, 0, -2, "smooth_quartz_stairs[facing=south,half=bottom]"),
                (-1, 0, 2, "smooth_quartz_stairs[facing=north,half=bottom]"),
                (0, 0, 2, "smooth_quartz_stairs[facing=north,half=bottom]"),
                (1, 0, 2, "smooth_quartz_stairs[facing=north,half=bottom]"),
                (-2, 0, -1, "smooth_quartz_stairs[facing=east,half=bottom]"),
                (-2, 0, 0, "smooth_quartz_stairs[facing=east,half=bottom]"),
                (-2, 0, 1, "smooth_quartz_stairs[facing=east,half=bottom]"),
                (2, 0, -1, "smooth_quartz_stairs[facing=west,half=bottom]"),
                (2, 0, 0, "smooth_quartz_stairs[facing=west,half=bottom]"),
                (2, 0, 1, "smooth_quartz_stairs[facing=west,half=bottom]"),
                (-1, 0, -1, "water"),
                (0, 0, -1, "water"),
                (1, 0, -1, "water"),
                (-1, 0, 0, "water"),
                (1, 0, 0, "water"),
                (-1, 0, 1, "water"),
                (0, 0, 1, "water"),
                (1, 0, 1, "water"),
                (0, 0, 0, "chiseled_quartz_block"),
                (0, 1, 0, "diorite_wall"),
                (0, 2, 0, "smooth_quartz_slab[type=top]"),
                (0, 3, 0, "heavy_core"),
            ],
        ),
        make_recipe(
            "indoor_bonsai_pot",
            "微型室内陶罐盆景树",
            "Micro Indoor Bonsai Planter",
            "garden_nature/bonsai_planter",
            "micro",
            &["east_asian", "japanese", "modern", "interior"],
            "1×3×1 堆肥桶/饰纹陶罐花盆 + 木栅栏树干 + 樱花/杜鹃树冠。",
            &["wood:spruce -> cherry"],
            &[
                (0, 0, 0, "composter"),
                (0, 1, 0, "spruce_fence"),
                (0, 2, 0, "flowering_azalea_leaves[persistent=true]"),
            ],
        ),
        make_recipe(
            "courtyard_tree_planter",
            "标准广场石阶树池",
            "Courtyard Stone Tree Planter",
            "garden_nature/bonsai_planter",
            "standard",
            &["european", "modern", "garden"],
            "3×4×3 石砖楼梯围边树池 + 苔藓表土 + 栅栏主干 + 蓬松杜鹃树冠。",
            &["stone:stone_brick -> smooth_quartz"],
            &[
                (-1, 0, -1, "stone_brick_slab[type=bottom]"),
                (0, 0, -1, "stone_brick_stairs[facing=south,half=bottom]"),
                (1, 0, -1, "stone_brick_slab[type=bottom]"),
                (-1, 0, 0, "stone_brick_stairs[facing=east,half=bottom]"),
                (0, 0, 0, "moss_block"),
                (1, 0, 0, "stone_brick_stairs[facing=west,half=bottom]"),
                (-1, 0, 1, "stone_brick_slab[type=bottom]"),
                (0, 0, 1, "stone_brick_stairs[facing=north,half=bottom]"),
                (1, 0, 1, "stone_brick_slab[type=bottom]"),
                (0, 1, 0, "spruce_fence"),
                (0, 2, 0, "azalea_leaves[persistent=true]"),
                (-1, 2, 0, "flowering_azalea_leaves[persistent=true]"),
                (1, 2, 0, "azalea_leaves[persistent=true]"),
                (0, 2, -1, "azalea_leaves[persistent=true]"),
                (0, 2, 1, "flowering_azalea_leaves[persistent=true]"),
                (0, 3, 0, "flowering_azalea_leaves[persistent=true]"),
            ],
        ),
        make_recipe(
            "japanese_shishi_odoshi",
            "日式庭院竹筒惊鹿水景",
            "Japanese Bamboo Shishi-Odoshi Water Feature",
            "east_asian_arch/japanese/zen_garden",
            "standard",
            &["japanese", "east_asian", "garden"],
            "3×2×2 竹栅栏引水管 + 竹半砖敲石惊鹿 + 炼药锅石钵 + 苔藓圆石墙。",
            &[],
            &[
                (0, 0, 0, "moss_block"),
                (1, 0, 0, "cauldron"),
                (2, 0, 0, "cobblestone_wall"),
                (0, 1, 0, "bamboo_fence"),
                (1, 1, 0, "bamboo_slab[type=bottom]"),
                (2, 1, 0, "bamboo_fence"),
                (0, 0, 1, "moss_carpet"),
            ],
        ),
        make_recipe(
            "timber_dock_bollard_lamp",
            "木栈道码头系船灯桩",
            "Timber Dock Piling & Lamp",
            "garden_nature/pier_bollard",
            "standard",
            &["nautical", "medieval", "rustic"],
            "1×4×1 去皮云杉码头桩 + 铁链缠绕 + 挂灯，水岸港口标配。",
            &["wood:spruce -> dark_oak"],
            &[
                (0, 0, 0, "stripped_spruce_log[axis=y]"),
                (0, 1, 0, "stripped_spruce_log[axis=y]"),
                (0, 2, 0, "spruce_fence"),
                (0, 3, 0, "lantern[hanging=false]"),
            ],
        ),

        // ==================== 6. SMALL WINDOWS & DORMERS (Bilibili -方块Ze- & YouTube Grian/BlueNerd) ====================
        make_recipe(
            "small_win_recessed_sill",
            "小窗① 经典内退立体花台小窗",
            "Small Window #1: Recessed Sill & Shutter",
            "facade_arch/windows_small",
            "micro",
            &["medieval", "cottage", "european", "rustic"],
            "3×4×2 黄金立体小窗：墙面内退 1 格玻璃板 + 下方楼梯窗台摆花盆 + 上方倒置楼梯窗檐 + 双侧云杉百叶活板门。",
            &["wood:spruce -> dark_oak", "stone:stone_brick -> deepslate_brick"],
            &[
                (-1, 0, 1, "stone_bricks"), (0, 0, 1, "stone_brick_stairs[facing=south,half=top]"), (1, 0, 1, "stone_bricks"),
                (0, 0, 0, "spruce_slab[type=top]"),
                (-1, 1, 1, "stone_bricks"), (0, 1, 1, "light_gray_stained_glass_pane"), (1, 1, 1, "stone_bricks"),
                (-1, 1, 0, "spruce_trapdoor[facing=west,open=true]"), (0, 1, 0, "flower_pot"), (1, 1, 0, "spruce_trapdoor[facing=east,open=true]"),
                (-1, 2, 1, "stone_bricks"), (0, 2, 1, "light_gray_stained_glass_pane"), (1, 2, 1, "stone_bricks"),
                (-1, 2, 0, "spruce_trapdoor[facing=west,open=true]"), (1, 2, 0, "spruce_trapdoor[facing=east,open=true]"),
                (-1, 3, 1, "stone_bricks"), (0, 3, 1, "stone_brick_stairs[facing=south,half=bottom]"), (1, 3, 1, "stone_bricks"),
                (-1, 3, 0, "spruce_slab[type=bottom]"), (0, 3, 0, "spruce_stairs[facing=south,half=bottom]"), (1, 3, 0, "spruce_slab[type=bottom]"),
            ],
        ),
        make_recipe(
            "small_win_castle_arrowslit",
            "小窗② 城堡箭垛高窄防御窗",
            "Small Window #2: Castle Arrowslit Embrasure",
            "facade_arch/windows_small",
            "micro",
            &["medieval", "gothic", "fortress", "castle"],
            "3×4×2 中世纪城堡高窄箭垛窗：中央石砖墙形成真实竖缝 + 上下阶梯倒角收口 + 深色石框层次。",
            &["stone:stone_brick -> deepslate_brick"],
            &[
                (-1, 0, 1, "stone_bricks"), (0, 0, 1, "stone_brick_stairs[facing=north,half=bottom]"), (1, 0, 1, "stone_bricks"),
                (-1, 1, 1, "stone_bricks"), (0, 1, 1, "stone_brick_wall"), (1, 1, 1, "stone_bricks"),
                (-1, 2, 1, "stone_bricks"), (0, 2, 1, "stone_brick_wall"), (1, 2, 1, "stone_bricks"),
                (-1, 3, 1, "stone_bricks"), (0, 3, 1, "stone_brick_stairs[facing=north,half=top]"), (1, 3, 1, "stone_bricks"),
                (0, 0, 0, "stone_brick_stairs[facing=south,half=top]"),
                (0, 3, 0, "stone_brick_slab[type=bottom]"),
            ],
        ),
        make_recipe(
            "small_win_cross_mullion",
            "小窗③ 复古十字木格花窗",
            "Small Window #3: Cross-Mullion Cottage Window",
            "facade_arch/windows_small",
            "micro",
            &["medieval", "cottage", "rustic", "tavern"],
            "4×4×2 复古 2×2 十字格小窗：木栅栏/铁栏杆窗棂 + 凹进厚墙 + 活板门花箱与顶部垂藤。",
            &["wood:spruce -> oak", "stone:stone_brick -> cobblestone"],
            &[
                (0, 0, 1, "stripped_spruce_log[axis=y]"), (1, 0, 1, "stone_bricks"), (2, 0, 1, "stone_bricks"), (3, 0, 1, "stripped_spruce_log[axis=y]"),
                (1, 0, 0, "spruce_trapdoor[facing=north,open=true]"), (2, 0, 0, "spruce_trapdoor[facing=north,open=true]"),
                (0, 1, 1, "stripped_spruce_log[axis=y]"), (1, 1, 1, "oak_fence"), (2, 1, 1, "oak_fence"), (3, 1, 1, "stripped_spruce_log[axis=y]"),
                (1, 1, 0, "azalea_leaves[persistent=true]"), (2, 1, 0, "flowering_azalea_leaves[persistent=true]"),
                (0, 2, 1, "stripped_spruce_log[axis=y]"), (1, 2, 1, "oak_fence"), (2, 2, 1, "oak_fence"), (3, 2, 1, "stripped_spruce_log[axis=y]"),
                (0, 3, 1, "stripped_spruce_log[axis=y]"), (1, 3, 1, "spruce_stairs[facing=south,half=top]"), (2, 3, 1, "spruce_stairs[facing=south,half=top]"), (3, 3, 1, "stripped_spruce_log[axis=y]"),
                (0, 3, 0, "spruce_slab[type=bottom]"), (1, 3, 0, "spruce_slab[type=bottom]"), (2, 3, 0, "spruce_slab[type=bottom]"), (3, 3, 0, "spruce_slab[type=bottom]"),
            ],
        ),
        make_recipe(
            "small_win_arched_dormer",
            "屋顶老虎窗 / 阁楼山花凸窗",
            "Arched Roof Dormer Window (Grian/BlueNerd)",
            "facade_arch/windows_small",
            "standard",
            &["medieval", "victorian", "cottage", "european"],
            "3×5×3 打破大坡顶单调的经典老虎窗：独立小人字坡屋顶 + 原木角柱 + 内退小窗 + 悬吊提灯。",
            &["wood:spruce -> dark_oak", "stone:deepslate_tile -> stone_brick"],
            &[
                (-1, 0, 0, "stripped_spruce_log[axis=y]"), (0, 0, 0, "spruce_stairs[facing=south,half=top]"), (1, 0, 0, "stripped_spruce_log[axis=y]"),
                (-1, 0, 1, "stripped_spruce_log[axis=y]"), (0, 0, 1, "white_terracotta"), (1, 0, 1, "stripped_spruce_log[axis=y]"),
                (-1, 1, 0, "stripped_spruce_log[axis=y]"), (0, 1, 1, "light_gray_stained_glass_pane"), (1, 1, 0, "stripped_spruce_log[axis=y]"),
                (0, 1, 0, "flower_pot"),
                (-1, 2, 0, "stripped_spruce_log[axis=y]"), (0, 2, 1, "light_gray_stained_glass_pane"), (1, 2, 0, "stripped_spruce_log[axis=y]"),
                (-1, 2, 1, "white_terracotta"), (1, 2, 1, "white_terracotta"),
                (-1, 3, 0, "deepslate_tile_stairs[facing=east,half=bottom]"), (0, 3, 0, "spruce_fence_gate[facing=east]"), (1, 3, 0, "deepslate_tile_stairs[facing=west,half=bottom]"),
                (-1, 3, 1, "deepslate_tile_stairs[facing=east,half=bottom]"), (0, 3, 1, "white_terracotta"), (1, 3, 1, "deepslate_tile_stairs[facing=west,half=bottom]"),
                (-1, 3, 2, "deepslate_tile_stairs[facing=east,half=bottom]"), (0, 3, 2, "white_terracotta"), (1, 3, 2, "deepslate_tile_stairs[facing=west,half=bottom]"),
                (0, 4, 0, "deepslate_tile_slab[type=bottom]"), (0, 4, 1, "deepslate_tile_slab[type=bottom]"), (0, 4, 2, "deepslate_tile_slab[type=bottom]"),
                (0, 2, 0, "lantern[hanging=true]"),
            ],
        ),
        make_recipe(
            "small_win_east_asian_lattice",
            "小窗④ 东方障子花格小窗",
            "Small Window #4: East Asian Shoji Lattice",
            "facade_arch/windows_small",
            "micro",
            &["japanese", "chinese", "east_asian"],
            "3×3×2 白桦障子纸格活板门 + 深木挑檐与下承雀替，和风/苏式小窗标配。",
            &["wood:dark_oak -> spruce"],
            &[
                (-1, 0, 1, "white_concrete"), (0, 0, 1, "dark_oak_stairs[facing=south,half=top]"), (1, 0, 1, "white_concrete"),
                (-1, 1, 1, "dark_oak_fence"), (0, 1, 1, "birch_trapdoor[facing=north,open=true]"), (1, 1, 1, "dark_oak_fence"),
                (-1, 2, 1, "dark_oak_stairs[facing=south,half=bottom]"), (0, 2, 1, "dark_oak_slab[type=bottom]"), (1, 2, 1, "dark_oak_stairs[facing=south,half=bottom]"),
                (-1, 2, 0, "dark_oak_slab[type=bottom]"), (0, 2, 0, "dark_oak_slab[type=bottom]"), (1, 2, 0, "dark_oak_slab[type=bottom]"),
            ],
        ),

        // ==================== 7. LARGE WINDOWS (Bilibili -方块Ze- 五大窗 + Gothic/Baroque/Bay/Rose/Modern/Chinese) ====================
        make_recipe(
            "large_win_gothic_lancet",
            "大窗① 哥特尖拱彩绘石棂大窗",
            "Large Window #1: Gothic Pointed Lancet",
            "facade_arch/windows_large",
            "standard",
            &["gothic", "medieval", "cathedral"],
            "5×7×2 经典哥特尖拱大窗：深板岩阶梯尖拱外框 + 内退双色染色玻璃板 + 石墙竖向窗棂（Mullions）+ 底部牛腿窗台。",
            &["stone:deepslate_brick -> stone_brick", "color:cyan -> blue"],
            &[
                // Outer recessed frame (z=0) + Inner glass & mullions (z=1)
                (0, 0, 0, "deepslate_brick_stairs[facing=south,half=top]"), (1, 0, 0, "deepslate_brick_slab[type=top]"), (2, 0, 0, "deepslate_brick_stairs[facing=south,half=top]"), (3, 0, 0, "deepslate_brick_slab[type=top]"), (4, 0, 0, "deepslate_brick_stairs[facing=south,half=top]"),
                (0, 0, 1, "deepslate_bricks"), (1, 0, 1, "deepslate_bricks"), (2, 0, 1, "deepslate_bricks"), (3, 0, 1, "deepslate_bricks"), (4, 0, 1, "deepslate_bricks"),
                (0, 1, 0, "deepslate_brick_wall"), (4, 1, 0, "deepslate_brick_wall"),
                (0, 1, 1, "deepslate_bricks"), (1, 1, 1, "cyan_stained_glass_pane"), (2, 1, 1, "deepslate_brick_wall"), (3, 1, 1, "cyan_stained_glass_pane"), (4, 1, 1, "deepslate_bricks"),
                (0, 2, 0, "deepslate_brick_wall"), (4, 2, 0, "deepslate_brick_wall"),
                (0, 2, 1, "deepslate_bricks"), (1, 2, 1, "light_blue_stained_glass_pane"), (2, 2, 1, "deepslate_brick_wall"), (3, 2, 1, "light_blue_stained_glass_pane"), (4, 2, 1, "deepslate_bricks"),
                (0, 3, 0, "deepslate_brick_wall"), (4, 3, 0, "deepslate_brick_wall"),
                (0, 3, 1, "deepslate_bricks"), (1, 3, 1, "cyan_stained_glass_pane"), (2, 3, 1, "deepslate_brick_wall"), (3, 3, 1, "cyan_stained_glass_pane"), (4, 3, 1, "deepslate_bricks"),
                (0, 4, 0, "deepslate_brick_stairs[facing=east,half=bottom]"), (4, 4, 0, "deepslate_brick_stairs[facing=west,half=bottom]"),
                (0, 4, 1, "deepslate_bricks"), (1, 4, 1, "deepslate_brick_stairs[facing=west,half=top]"), (2, 4, 1, "yellow_stained_glass_pane"), (3, 4, 1, "deepslate_brick_stairs[facing=east,half=top]"), (4, 4, 1, "deepslate_bricks"),
                (1, 5, 0, "deepslate_brick_stairs[facing=east,half=bottom]"), (2, 5, 0, "chiseled_deepslate"), (3, 5, 0, "deepslate_brick_stairs[facing=west,half=bottom]"),
                (1, 5, 1, "deepslate_bricks"), (2, 5, 1, "deepslate_brick_stairs[facing=south,half=top]"), (3, 5, 1, "deepslate_bricks"),
                (2, 6, 0, "deepslate_brick_slab[type=bottom]"), (2, 6, 1, "deepslate_bricks"),
            ],
        ),
        make_recipe(
            "large_win_baroque_balcony",
            "大窗② 巴洛克山花法式阳台落地大窗",
            "Large Window #2: Baroque Pediment Balcony Window",
            "facade_arch/windows_large",
            "standard",
            &["baroque", "neoclassical", "opera", "victorian"],
            "5×6×3 巴黎歌剧院/宫廷风落地大窗：石英凹槽双柱 + 三角山花窗楣 + 挑出铁艺护栏小阳台与花簇。",
            &["stone:quartz -> sandstone"],
            &[
                // Balcony base (y=0, z=0..2)
                (0, 0, 1, "quartz_stairs[facing=south,half=top]"), (1, 0, 1, "quartz_slab[type=top]"), (2, 0, 1, "quartz_slab[type=top]"), (3, 0, 1, "quartz_slab[type=top]"), (4, 0, 1, "quartz_stairs[facing=south,half=top]"),
                (1, 0, 0, "quartz_slab[type=top]"), (2, 0, 0, "quartz_slab[type=top]"), (3, 0, 0, "quartz_slab[type=top]"),
                // Balcony iron railing & flowerpots (y=1, z=0) + columns (x=0,4 z=1) + recessed glass (z=2)
                (1, 1, 0, "iron_bars"), (2, 1, 0, "iron_bars"), (3, 1, 0, "iron_bars"),
                (0, 1, 1, "quartz_pillar[axis=y]"), (4, 1, 1, "quartz_pillar[axis=y]"),
                (1, 1, 1, "flower_pot"), (3, 1, 1, "flower_pot"),
                (0, 1, 2, "smooth_quartz"), (1, 1, 2, "light_gray_stained_glass_pane"), (2, 1, 2, "light_gray_stained_glass_pane"), (3, 1, 2, "light_gray_stained_glass_pane"), (4, 1, 2, "smooth_quartz"),
                (0, 2, 1, "quartz_pillar[axis=y]"), (4, 2, 1, "quartz_pillar[axis=y]"),
                (0, 2, 2, "smooth_quartz"), (1, 2, 2, "light_gray_stained_glass_pane"), (2, 2, 2, "white_stained_glass_pane"), (3, 2, 2, "light_gray_stained_glass_pane"), (4, 2, 2, "smooth_quartz"),
                (0, 3, 1, "quartz_pillar[axis=y]"), (4, 3, 1, "quartz_pillar[axis=y]"),
                (0, 3, 2, "smooth_quartz"), (1, 3, 2, "light_gray_stained_glass_pane"), (2, 3, 2, "light_gray_stained_glass_pane"), (3, 3, 2, "light_gray_stained_glass_pane"), (4, 3, 2, "smooth_quartz"),
                // Pediment cornice (y=4..5)
                (0, 4, 1, "chiseled_quartz_block"), (1, 4, 1, "quartz_stairs[facing=south,half=top]"), (2, 4, 1, "chiseled_quartz_block"), (3, 4, 1, "quartz_stairs[facing=south,half=top]"), (4, 4, 1, "chiseled_quartz_block"),
                (0, 4, 2, "smooth_quartz"), (1, 4, 2, "smooth_quartz"), (2, 4, 2, "smooth_quartz"), (3, 4, 2, "smooth_quartz"), (4, 4, 2, "smooth_quartz"),
                (0, 5, 1, "quartz_slab[type=bottom]"), (1, 5, 1, "quartz_stairs[facing=east,half=bottom]"), (2, 5, 1, "quartz_slab[type=top]"), (3, 5, 1, "quartz_stairs[facing=west,half=bottom]"), (4, 5, 1, "quartz_slab[type=bottom]"),
            ],
        ),
        make_recipe(
            "large_win_tudor_bay",
            "大窗③ 英式外凸三面飘窗 (Bay Window)",
            "Large Window #3: Tudor Protruding Bay Window",
            "facade_arch/windows_large",
            "standard",
            &["medieval", "tudor", "victorian", "cottage"],
            "5×5×3 极具建筑体积感的外凸三面飘窗：底部倒置楼梯托座 + 三面采光玻璃 + 去皮原木立柱 + 顶部陡坡小雨棚。",
            &["wood:spruce -> dark_oak", "stone:stone_brick -> deepslate_brick"],
            &[
                // Support corbels & bay floor (y=0)
                (1, 0, 0, "spruce_stairs[facing=south,half=top]"), (2, 0, 0, "spruce_slab[type=top]"), (3, 0, 0, "spruce_stairs[facing=south,half=top]"),
                (0, 0, 1, "stripped_spruce_log[axis=y]"), (1, 0, 1, "spruce_planks"), (2, 0, 1, "spruce_planks"), (3, 0, 1, "spruce_planks"), (4, 0, 1, "stripped_spruce_log[axis=y]"),
                // Bay window body (y=1..2)
                (0, 1, 1, "stripped_spruce_log[axis=y]"), (1, 1, 0, "glass_pane"), (2, 1, 0, "glass_pane"), (3, 1, 0, "glass_pane"), (4, 1, 1, "stripped_spruce_log[axis=y]"),
                (0, 1, 0, "spruce_fence"), (4, 1, 0, "spruce_fence"),
                (2, 1, 1, "flower_pot"),
                (0, 2, 1, "stripped_spruce_log[axis=y]"), (1, 2, 0, "glass_pane"), (2, 2, 0, "glass_pane"), (3, 2, 0, "glass_pane"), (4, 2, 1, "stripped_spruce_log[axis=y]"),
                (0, 2, 0, "spruce_fence"), (4, 2, 0, "spruce_fence"),
                // Steep bay awning roof (y=3..4)
                (0, 3, 0, "stone_brick_slab[type=bottom]"), (1, 3, 0, "stone_brick_stairs[facing=south,half=bottom]"), (2, 3, 0, "stone_brick_stairs[facing=south,half=bottom]"), (3, 3, 0, "stone_brick_stairs[facing=south,half=bottom]"), (4, 3, 0, "stone_brick_slab[type=bottom]"),
                (0, 3, 1, "stone_brick_stairs[facing=east,half=bottom]"), (1, 3, 1, "stone_bricks"), (2, 3, 1, "stone_bricks"), (3, 3, 1, "stone_bricks"), (4, 3, 1, "stone_brick_stairs[facing=west,half=bottom]"),
                (1, 4, 1, "stone_brick_slab[type=bottom]"), (2, 4, 1, "stone_brick_slab[type=bottom]"), (3, 4, 1, "stone_brick_slab[type=bottom]"),
            ],
        ),
        make_recipe(
            "large_win_cathedral_rose",
            "大窗④ 大教堂玫瑰星花圆窗 (Rose Window)",
            "Large Window #4: Cathedral Gothic Rose Window",
            "facade_arch/windows_large",
            "grand",
            &["gothic", "cathedral", "baroque", "fantasy"],
            "7×7×2 教堂正立面灵魂玫瑰窗：对称楼梯圆石框 + 铁栏杆/铜格栅星形窗花 + 琥珀与湛蓝彩绘玻璃。",
            &["stone:deepslate_brick -> stone_brick"],
            &[
                // Outer stone circle ring (z=0)
                (2, 0, 0, "deepslate_brick_stairs[facing=east,half=top]"), (3, 0, 0, "chiseled_deepslate"), (4, 0, 0, "deepslate_brick_stairs[facing=west,half=top]"),
                (1, 1, 0, "deepslate_brick_stairs[facing=east,half=top]"), (5, 1, 0, "deepslate_brick_stairs[facing=west,half=top]"),
                (0, 2, 0, "deepslate_brick_stairs[facing=north,half=top]"), (6, 2, 0, "deepslate_brick_stairs[facing=north,half=top]"),
                (0, 3, 0, "chiseled_deepslate"), (6, 3, 0, "chiseled_deepslate"),
                (0, 4, 0, "deepslate_brick_stairs[facing=south,half=bottom]"), (6, 4, 0, "deepslate_brick_stairs[facing=south,half=bottom]"),
                (1, 5, 0, "deepslate_brick_stairs[facing=east,half=bottom]"), (5, 5, 0, "deepslate_brick_stairs[facing=west,half=bottom]"),
                (2, 6, 0, "deepslate_brick_stairs[facing=east,half=bottom]"), (3, 6, 0, "chiseled_deepslate"), (4, 6, 0, "deepslate_brick_stairs[facing=west,half=bottom]"),
                // Recessed stained glass + star iron tracery (z=1)
                (2, 1, 1, "blue_stained_glass_pane"), (3, 1, 1, "iron_bars"), (4, 1, 1, "blue_stained_glass_pane"),
                (1, 2, 1, "blue_stained_glass_pane"), (2, 2, 1, "yellow_stained_glass_pane"), (3, 2, 1, "iron_bars"), (4, 2, 1, "yellow_stained_glass_pane"), (5, 2, 1, "blue_stained_glass_pane"),
                (1, 3, 1, "iron_bars"), (2, 3, 1, "iron_bars"), (3, 3, 1, "oxidized_copper_grate"), (4, 3, 1, "iron_bars"), (5, 3, 1, "iron_bars"),
                (1, 4, 1, "blue_stained_glass_pane"), (2, 4, 1, "yellow_stained_glass_pane"), (3, 4, 1, "iron_bars"), (4, 4, 1, "yellow_stained_glass_pane"), (5, 4, 1, "blue_stained_glass_pane"),
                (2, 5, 1, "blue_stained_glass_pane"), (3, 5, 1, "iron_bars"), (4, 5, 1, "blue_stained_glass_pane"),
            ],
        ),
        make_recipe(
            "large_win_modern_floor_ceiling",
            "大窗⑤ 现代极简双层落地全景大窗",
            "Large Window #5: Modern Floor-to-Ceiling Panoramic",
            "facade_arch/windows_large",
            "grand",
            &["modern", "minimalist", "cyberpunk"],
            "6×5×2 现代别墅/展馆全景大窗：纯白石英巨幅外框 + 玻璃块与玻璃板错层纵深 + 竖向铁栏杆格栅 + 垂绿与末地烛灯带。",
            &["stone:smooth_quartz -> polished_deepslate"],
            &[
                // Thick modern quartz frame (z=0)
                (0, 0, 0, "smooth_quartz"), (1, 0, 0, "smooth_quartz"), (2, 0, 0, "smooth_quartz"), (3, 0, 0, "smooth_quartz"), (4, 0, 0, "smooth_quartz"), (5, 0, 0, "smooth_quartz"),
                (0, 1, 0, "smooth_quartz"), (5, 1, 0, "smooth_quartz"),
                (0, 2, 0, "smooth_quartz"), (5, 2, 0, "smooth_quartz"),
                (0, 3, 0, "smooth_quartz"), (5, 3, 0, "smooth_quartz"),
                (0, 4, 0, "smooth_quartz"), (1, 4, 0, "smooth_quartz"), (2, 4, 0, "smooth_quartz"), (3, 4, 0, "smooth_quartz"), (4, 4, 0, "smooth_quartz"), (5, 4, 0, "smooth_quartz"),
                // Exterior vertical mullions + foliage accent (z=0)
                (1, 1, 0, "iron_bars"), (1, 2, 0, "iron_bars"), (1, 3, 0, "iron_bars"),
                (4, 3, 0, "azalea_leaves[persistent=true]"), (4, 2, 0, "flowering_azalea_leaves[persistent=true]"),
                // Recessed full panoramic glass + dark slate interior trim (z=1)
                (0, 1, 1, "polished_deepslate"), (1, 1, 1, "light_gray_stained_glass"), (2, 1, 1, "light_gray_stained_glass_pane"), (3, 1, 1, "light_gray_stained_glass_pane"), (4, 1, 1, "light_gray_stained_glass"), (5, 1, 1, "polished_deepslate"),
                (0, 2, 1, "polished_deepslate"), (1, 2, 1, "light_gray_stained_glass"), (2, 2, 1, "light_gray_stained_glass_pane"), (3, 2, 1, "light_gray_stained_glass_pane"), (4, 2, 1, "light_gray_stained_glass"), (5, 2, 1, "polished_deepslate"),
                (0, 3, 1, "polished_deepslate"), (1, 3, 1, "light_gray_stained_glass"), (2, 3, 1, "light_gray_stained_glass_pane"), (3, 3, 1, "light_gray_stained_glass_pane"), (4, 3, 1, "light_gray_stained_glass"), (5, 3, 1, "polished_deepslate"),
                (2, 4, 1, "end_rod[facing=east]"), (3, 4, 1, "end_rod[facing=west]"),
            ],
        ),
        make_recipe(
            "large_win_chinese_moon_window",
            "大窗⑥ 中式园林月洞漏景大窗",
            "Large Window #6: Chinese Garden Moon Window",
            "facade_arch/windows_large",
            "standard",
            &["chinese", "east_asian", "garden"],
            "5×5×2 苏式白墙月洞漏窗：对称楼梯圆洞 + 深色橡木中式花格 + 青石门槛与垂挂红灯。",
            &["wood:dark_oak -> spruce"],
            &[
                (0, 0, 0, "white_concrete"), (1, 0, 0, "deepslate_tile_stairs[facing=east,half=top]"), (2, 0, 0, "deepslate_tile_slab[type=bottom]"), (3, 0, 0, "deepslate_tile_stairs[facing=west,half=top]"), (4, 0, 0, "white_concrete"),
                (0, 1, 0, "white_concrete"), (1, 1, 1, "dark_oak_fence"), (2, 1, 1, "dark_oak_fence"), (3, 1, 1, "dark_oak_fence"), (4, 1, 0, "white_concrete"),
                (0, 2, 0, "deepslate_tile_stairs[facing=south,half=top]"), (1, 2, 1, "dark_oak_fence"), (2, 2, 1, "lantern[hanging=true]"), (3, 2, 1, "dark_oak_fence"), (4, 2, 0, "deepslate_tile_stairs[facing=south,half=top]"),
                (0, 3, 0, "white_concrete"), (1, 3, 0, "deepslate_tile_stairs[facing=east,half=bottom]"), (2, 3, 1, "dark_oak_fence"), (3, 3, 0, "deepslate_tile_stairs[facing=west,half=bottom]"), (4, 3, 0, "white_concrete"),
                (0, 4, 0, "deepslate_tile_slab[type=bottom]"), (1, 4, 0, "deepslate_tile_slab[type=bottom]"), (2, 4, 0, "deepslate_tile_slab[type=bottom]"), (3, 4, 0, "deepslate_tile_slab[type=bottom]"), (4, 4, 0, "deepslate_tile_slab[type=bottom]"),
            ],
        ),

        // ==================== 8. ARCHWAYS, PORCHES & PERGOLAS (YouTube Grian / MythicalSausage / Zaypixel) ====================
        make_recipe(
            "cottage_porch_doorway",
            "农舍雨棚立体门廊入口",
            "Cozy Cottage Porched Doorway (Zaypixel)",
            "facade_arch/archways_doors",
            "micro",
            &["cottage", "medieval", "rustic"],
            "3×4×2 凹进木门 + 双侧木撑雨棚 + 门口提灯与盆栽，告别墙面贴平门。",
            &["wood:spruce -> oak"],
            &[
                (0, 0, 0, "spruce_fence"), (2, 0, 0, "spruce_fence"),
                (0, 0, 1, "stripped_spruce_log[axis=y]"), (1, 0, 1, "spruce_door[facing=south,half=lower]"), (2, 0, 1, "stripped_spruce_log[axis=y]"),
                (0, 1, 0, "spruce_fence"), (2, 1, 0, "spruce_fence"),
                (0, 1, 1, "stripped_spruce_log[axis=y]"), (1, 1, 1, "spruce_door[facing=south,half=upper]"), (2, 1, 1, "stripped_spruce_log[axis=y]"),
                (0, 2, 0, "spruce_stairs[facing=east,half=top]"), (1, 2, 0, "lantern[hanging=true]"), (2, 2, 0, "spruce_stairs[facing=west,half=top]"),
                (0, 2, 1, "stripped_spruce_log[axis=y]"), (1, 2, 1, "spruce_stairs[facing=south,half=top]"), (2, 2, 1, "stripped_spruce_log[axis=y]"),
                (0, 3, 0, "spruce_slab[type=bottom]"), (1, 3, 0, "spruce_stairs[facing=south,half=bottom]"), (2, 3, 0, "spruce_slab[type=bottom]"),
            ],
        ),
        make_recipe(
            "medieval_stone_archway",
            "中世纪厚重石拱门廊",
            "Medieval Recessed Stone Archway (Grian)",
            "facade_arch/archways_doors",
            "standard",
            &["medieval", "gothic", "european"],
            "5×5×3 经典阶梯曲线拱门（楼梯→半砖→拱心石→半砖→楼梯）+ 对比色去皮原木立柱 + 双侧挂灯。",
            &["stone:stone_brick -> deepslate_brick", "wood:spruce -> dark_oak"],
            &[
                // Outer arch pillars (z=0 & z=2) + inner recessed timber pillars (z=1)
                (0, 0, 0, "stone_bricks"), (4, 0, 0, "stone_bricks"),
                (0, 0, 1, "stripped_spruce_log[axis=y]"), (4, 0, 1, "stripped_spruce_log[axis=y]"),
                (0, 1, 0, "stone_brick_wall"), (4, 1, 0, "stone_brick_wall"),
                (0, 1, 1, "stripped_spruce_log[axis=y]"), (4, 1, 1, "stripped_spruce_log[axis=y]"),
                (0, 2, 0, "stone_brick_wall"), (4, 2, 0, "stone_brick_wall"),
                (0, 2, 1, "stripped_spruce_log[axis=y]"), (4, 2, 1, "stripped_spruce_log[axis=y]"),
                (0, 3, 0, "stone_bricks"), (1, 3, 0, "stone_brick_stairs[facing=west,half=top]"), (3, 3, 0, "stone_brick_stairs[facing=east,half=top]"), (4, 3, 0, "stone_bricks"),
                (1, 2, 0, "lantern[hanging=true]"), (3, 2, 0, "lantern[hanging=true]"),
                (0, 3, 1, "stripped_spruce_log[axis=y]"), (1, 3, 1, "spruce_stairs[facing=west,half=top]"), (3, 3, 1, "spruce_stairs[facing=east,half=top]"), (4, 3, 1, "stripped_spruce_log[axis=y]"),
                (0, 4, 0, "stone_brick_slab[type=bottom]"), (1, 4, 0, "stone_bricks"), (2, 4, 0, "chiseled_tuff_bricks"), (3, 4, 0, "stone_bricks"), (4, 4, 0, "stone_brick_slab[type=bottom]"),
                (1, 4, 1, "spruce_slab[type=top]"), (2, 4, 1, "spruce_slab[type=top]"), (3, 4, 1, "spruce_slab[type=top]"),
            ],
        ),
        make_recipe(
            "fortress_portcullis_gate",
            "城堡铁闸吊门厚重城拱",
            "Fortress Portcullis Gate Arch (MythicalSausage)",
            "facade_arch/archways_doors",
            "grand",
            &["medieval", "gothic", "fortress", "castle"],
            "5×6×3 要塞防卫城门：深板岩厚拱 + 半降铁栏杆铁闸 + 顶部滴水石锥齿牙 + 门侧火盆。",
            &["stone:deepslate_brick -> stone_brick"],
            &[
                (0, 0, 0, "deepslate_bricks"), (4, 0, 0, "deepslate_bricks"),
                (0, 0, 1, "deepslate_bricks"), (4, 0, 1, "deepslate_bricks"),
                (0, 1, 0, "deepslate_brick_wall"), (4, 1, 0, "deepslate_brick_wall"),
                (0, 1, 1, "deepslate_bricks"), (4, 1, 1, "deepslate_bricks"),
                (0, 2, 0, "deepslate_brick_wall"), (4, 2, 0, "deepslate_brick_wall"),
                (0, 2, 1, "deepslate_bricks"), (4, 2, 1, "deepslate_bricks"),
                (0, 3, 0, "deepslate_bricks"), (1, 3, 1, "iron_bars"), (2, 3, 1, "iron_bars"), (3, 3, 1, "iron_bars"), (4, 3, 0, "deepslate_bricks"),
                (0, 3, 1, "deepslate_bricks"), (4, 3, 1, "deepslate_bricks"),
                (0, 4, 0, "deepslate_bricks"), (1, 4, 0, "deepslate_brick_stairs[facing=west,half=top]"), (3, 4, 0, "deepslate_brick_stairs[facing=east,half=top]"), (4, 4, 0, "deepslate_bricks"),
                (0, 4, 1, "deepslate_bricks"), (1, 4, 1, "iron_bars"), (2, 4, 1, "iron_bars"), (3, 4, 1, "iron_bars"), (4, 4, 1, "deepslate_bricks"),
                (0, 5, 0, "deepslate_brick_slab[type=bottom]"), (1, 5, 0, "deepslate_bricks"), (2, 5, 0, "chiseled_deepslate"), (3, 5, 0, "deepslate_bricks"), (4, 5, 0, "deepslate_brick_slab[type=bottom]"),
                (1, 5, 1, "deepslate_bricks"), (2, 5, 1, "deepslate_bricks"), (3, 5, 1, "deepslate_bricks"),
            ],
        ),
        make_recipe(
            "vine_campfire_pergola",
            "熄灭营火垂藤花架凉棚",
            "Extinguished-Campfire Vine Pergola (Bdubs/Zaypixel)",
            "garden_nature/pergola_bridge",
            "standard",
            &["garden", "cottage", "medieval", "rustic"],
            "5×4×4 经典社区技巧：去皮木四柱 + 熄灭营火(lit=false)铺出逼真木格栅凉棚顶 + 垂花杜鹃与吊灯。",
            &["wood:spruce -> oak"],
            &[
                (0, 0, 0, "stripped_spruce_log[axis=y]"), (4, 0, 0, "stripped_spruce_log[axis=y]"), (0, 0, 3, "stripped_spruce_log[axis=y]"), (4, 0, 3, "stripped_spruce_log[axis=y]"),
                (0, 1, 0, "spruce_fence"), (4, 1, 0, "spruce_fence"), (0, 1, 3, "spruce_fence"), (4, 1, 3, "spruce_fence"),
                (0, 2, 0, "spruce_fence"), (4, 2, 0, "spruce_fence"), (0, 2, 3, "spruce_fence"), (4, 2, 3, "spruce_fence"),
                (2, 2, 1, "lantern[hanging=true]"),
                (0, 3, 0, "spruce_slab[type=bottom]"), (1, 3, 0, "campfire[lit=false]"), (2, 3, 0, "campfire[lit=false]"), (3, 3, 0, "campfire[lit=false]"), (4, 3, 0, "spruce_slab[type=bottom]"),
                (0, 3, 1, "spruce_slab[type=bottom]"), (1, 3, 1, "campfire[lit=false]"), (2, 3, 1, "campfire[lit=false]"), (3, 3, 1, "campfire[lit=false]"), (4, 3, 1, "spruce_slab[type=bottom]"),
                (0, 3, 2, "spruce_slab[type=bottom]"), (1, 3, 2, "campfire[lit=false]"), (2, 3, 2, "campfire[lit=false]"), (3, 3, 2, "campfire[lit=false]"), (4, 3, 2, "spruce_slab[type=bottom]"),
                (0, 3, 3, "spruce_slab[type=bottom]"), (1, 3, 3, "campfire[lit=false]"), (2, 3, 3, "campfire[lit=false]"), (3, 3, 3, "campfire[lit=false]"), (4, 3, 3, "spruce_slab[type=bottom]"),
                (0, 4, 0, "flowering_azalea_leaves[persistent=true]"), (1, 4, 0, "azalea_leaves[persistent=true]"), (4, 4, 3, "flowering_azalea_leaves[persistent=true]"), (3, 4, 3, "azalea_leaves[persistent=true]"),
            ],
        ),
        make_recipe(
            "hanging_chain_planter",
            "铁链悬吊空中花篮",
            "Hanging Chain Planter Basket",
            "garden_nature/pergola_bridge",
            "micro",
            &["garden", "cottage", "european"],
            "1×3×1 铁链垂吊 + 苔藓球 + 四周活板门花篮 + 杜鹃花冠，挂在门廊或路灯下极出彩。",
            &["wood:spruce -> oak"],
            &[
                (0, 2, 0, "iron_chain[axis=y]"),
                (0, 1, 0, "flowering_azalea_leaves[persistent=true]"),
                (0, 0, 0, "moss_block"),
                (-1, 0, 0, "spruce_trapdoor[facing=west,open=true]"),
                (1, 0, 0, "spruce_trapdoor[facing=east,open=true]"),
                (0, 0, -1, "spruce_trapdoor[facing=north,open=true]"),
                (0, 0, 1, "spruce_trapdoor[facing=south,open=true]"),
            ],
        ),
        make_recipe(
            "timber_arch_footbridge",
            "庭院小溪木石拱桥",
            "Garden Stream Arched Footbridge",
            "garden_nature/pergola_bridge",
            "standard",
            &["garden", "medieval", "cottage", "japanese"],
            "7×3×3 半砖+熄灭营火平滑小拱桥 + 木栅栏扶手 + 桥头暖提灯。",
            &["wood:spruce -> dark_oak"],
            &[
                (0, 0, 0, "spruce_slab[type=bottom]"), (0, 0, 1, "spruce_slab[type=bottom]"), (0, 0, 2, "spruce_slab[type=bottom]"),
                (1, 0, 0, "spruce_stairs[facing=east,half=bottom]"), (1, 0, 1, "spruce_stairs[facing=east,half=bottom]"), (1, 0, 2, "spruce_stairs[facing=east,half=bottom]"),
                (2, 1, 0, "spruce_slab[type=bottom]"), (2, 1, 1, "campfire[lit=false]"), (2, 1, 2, "spruce_slab[type=bottom]"),
                (3, 1, 0, "spruce_slab[type=bottom]"), (3, 1, 1, "campfire[lit=false]"), (3, 1, 2, "spruce_slab[type=bottom]"),
                (4, 1, 0, "spruce_slab[type=bottom]"), (4, 1, 1, "campfire[lit=false]"), (4, 1, 2, "spruce_slab[type=bottom]"),
                (5, 0, 0, "spruce_stairs[facing=west,half=bottom]"), (5, 0, 1, "spruce_stairs[facing=west,half=bottom]"), (5, 0, 2, "spruce_stairs[facing=west,half=bottom]"),
                (6, 0, 0, "spruce_slab[type=bottom]"), (6, 0, 1, "spruce_slab[type=bottom]"), (6, 0, 2, "spruce_slab[type=bottom]"),
                (1, 1, 0, "spruce_fence"), (1, 1, 2, "spruce_fence"), (3, 2, 0, "spruce_fence"), (3, 2, 2, "spruce_fence"), (5, 1, 0, "spruce_fence"), (5, 1, 2, "spruce_fence"),
                (1, 2, 0, "lantern[hanging=false]"), (5, 2, 2, "lantern[hanging=false]"),
            ],
        ),

        // ==================== 9. BATTLEMENTS, BUTTRESSES, GABLES, CRANES, WATERWHEELS, FORGES & BALCONIES ====================
        make_recipe(
            "medieval_machicolation_bay",
            "中世纪悬挑堞口城垛段",
            "Medieval Machicolation & Battlement Bay",
            "facade_arch/battlements_machicolation",
            "standard",
            &["medieval", "castle", "fortress", "gothic"],
            "5×4×2 经典城堡/塔楼顶冠悬挑堞口：倒置楼梯外挑 + 底部石墙留出投石缝隙 + 上层堞口高低错落。",
            &["stone:stone_brick -> deepslate_brick"],
            &[
                // Corbel overhang with machicolation gaps (y=0..1)
                (0, 0, 0, "stone_brick_stairs[facing=south,half=top]"), (2, 0, 0, "stone_brick_stairs[facing=south,half=top]"), (4, 0, 0, "stone_brick_stairs[facing=south,half=top]"),
                (0, 0, 1, "stone_bricks"), (1, 0, 1, "stone_bricks"), (2, 0, 1, "stone_bricks"), (3, 0, 1, "stone_bricks"), (4, 0, 1, "stone_bricks"),
                (0, 1, 0, "stone_bricks"), (1, 1, 0, "stone_brick_stairs[facing=south,half=top]"), (2, 1, 0, "stone_bricks"), (3, 1, 0, "stone_brick_stairs[facing=south,half=top]"), (4, 1, 0, "stone_bricks"),
                (0, 1, 1, "stone_bricks"), (1, 1, 1, "stone_bricks"), (2, 1, 1, "stone_bricks"), (3, 1, 1, "stone_bricks"), (4, 1, 1, "stone_bricks"),
                // Crenellated merlons (y=2..3)
                (0, 2, 0, "stone_bricks"), (1, 2, 0, "stone_brick_slab[type=bottom]"), (2, 2, 0, "stone_bricks"), (3, 2, 0, "stone_brick_slab[type=bottom]"), (4, 2, 0, "stone_bricks"),
                (0, 3, 0, "stone_brick_slab[type=bottom]"), (2, 3, 0, "stone_brick_wall"), (4, 3, 0, "stone_brick_slab[type=bottom]"),
                (2, 4, 0, "lantern[hanging=false]"),
            ],
        ),
        make_recipe(
            "timber_hoarding_overhang",
            "中世纪塔楼木构悬挑战廊",
            "Medieval Timber Hoarding Gallery",
            "facade_arch/battlements_machicolation",
            "standard",
            &["medieval", "castle", "tudor", "tower"],
            "5×4×3 中世纪木构战廊悬挑层：深色原木斜撑挑梁 + 云杉护墙与活板门射击口 + 陡坡挑檐。",
            &["wood:spruce -> dark_oak", "stone:deepslate_tile -> stone_brick"],
            &[
                (0, 0, 1, "spruce_stairs[facing=south,half=top]"), (2, 0, 1, "spruce_stairs[facing=south,half=top]"), (4, 0, 1, "spruce_stairs[facing=south,half=top]"),
                (0, 1, 0, "stripped_spruce_log[axis=z]"), (1, 1, 0, "spruce_planks"), (2, 1, 0, "stripped_spruce_log[axis=z]"), (3, 1, 0, "spruce_planks"), (4, 1, 0, "stripped_spruce_log[axis=z]"),
                (0, 1, 1, "stripped_spruce_log[axis=z]"), (1, 1, 1, "spruce_planks"), (2, 1, 1, "stripped_spruce_log[axis=z]"), (3, 1, 1, "spruce_planks"), (4, 1, 1, "stripped_spruce_log[axis=z]"),
                (0, 2, 0, "stripped_spruce_log[axis=y]"), (1, 2, 0, "spruce_trapdoor[facing=north,open=true]"), (2, 2, 0, "stripped_spruce_log[axis=y]"), (3, 2, 0, "spruce_trapdoor[facing=north,open=true]"), (4, 2, 0, "stripped_spruce_log[axis=y]"),
                (0, 3, 0, "deepslate_tile_stairs[facing=south,half=bottom]"), (1, 3, 0, "deepslate_tile_stairs[facing=south,half=bottom]"), (2, 3, 0, "deepslate_tile_stairs[facing=south,half=bottom]"), (3, 3, 0, "deepslate_tile_stairs[facing=south,half=bottom]"), (4, 3, 0, "deepslate_tile_stairs[facing=south,half=bottom]"),
            ],
        ),
        make_recipe(
            "gothic_flying_buttress",
            "哥特式石砌飞扶壁",
            "Gothic Stone Flying Buttress",
            "facade_arch/buttress_gable",
            "grand",
            &["gothic", "cathedral", "medieval", "tower"],
            "1×7×5 高塔与大教堂侧面灵魂承重结构：独立厚墩 + 阶梯斜拱跨接主墙 + 石墙镂空肋条 + 顶部尖塔饰。",
            &["stone:stone_brick -> deepslate_brick"],
            &[
                // Outer pier (z=0..1) + flying arch bridging to main wall at z=4
                (0, 0, 0, "stone_brick_stairs[facing=south,half=bottom]"), (0, 0, 1, "stone_bricks"), (0, 0, 2, "stone_brick_stairs[facing=north,half=bottom]"),
                (0, 1, 1, "stone_bricks"), (0, 2, 1, "stone_bricks"), (0, 3, 1, "stone_bricks"),
                (0, 2, 2, "stone_brick_stairs[facing=north,half=top]"),
                (0, 3, 2, "stone_brick_wall"), (0, 3, 3, "stone_brick_stairs[facing=north,half=top]"),
                (0, 4, 1, "chiseled_stone_bricks"), (0, 4, 2, "stone_brick_stairs[facing=south,half=bottom]"), (0, 4, 3, "stone_bricks"), (0, 4, 4, "stone_brick_stairs[facing=north,half=top]"),
                (0, 5, 1, "stone_brick_wall"), (0, 5, 3, "stone_brick_stairs[facing=south,half=bottom]"), (0, 5, 4, "stone_bricks"),
                (0, 6, 1, "iron_bars"), (0, 6, 4, "stone_brick_stairs[facing=south,half=bottom]"),
            ],
        ),
        make_recipe(
            "tudor_half_timber_gable",
            "都铎半木构屋顶山花",
            "Tudor Half-Timbered Roof Gable",
            "roof_spires/dormers_gables",
            "standard",
            &["medieval", "tudor", "cottage", "european"],
            "7×6×2 阶梯陡坡屋顶山花：深板岩瓦边 + 去皮云杉人字木筋 + 暖白灰泥内填 + 顶部交叉脊饰与悬吊提灯。",
            &["stone:deepslate_tile -> stone_brick", "wood:spruce -> dark_oak"],
            &[
                (0, 0, 0, "deepslate_tile_stairs[facing=east,half=bottom]"), (6, 0, 0, "deepslate_tile_stairs[facing=west,half=bottom]"),
                (1, 0, 1, "stripped_spruce_log[axis=y]"), (2, 0, 1, "white_terracotta"), (3, 0, 1, "stripped_spruce_log[axis=y]"), (4, 0, 1, "white_terracotta"), (5, 0, 1, "stripped_spruce_log[axis=y]"),
                (1, 1, 0, "deepslate_tile_stairs[facing=east,half=bottom]"), (5, 1, 0, "deepslate_tile_stairs[facing=west,half=bottom]"),
                (1, 1, 1, "stripped_spruce_log[axis=y]"), (2, 1, 1, "white_terracotta"), (3, 1, 1, "light_gray_stained_glass_pane"), (4, 1, 1, "white_terracotta"), (5, 1, 1, "stripped_spruce_log[axis=y]"),
                (1, 2, 0, "deepslate_tile_stairs[facing=west,half=top]"), (2, 2, 0, "deepslate_tile_stairs[facing=east,half=bottom]"), (4, 2, 0, "deepslate_tile_stairs[facing=west,half=bottom]"), (5, 2, 0, "deepslate_tile_stairs[facing=east,half=top]"),
                (2, 2, 1, "stripped_spruce_log[axis=y]"), (3, 2, 1, "white_terracotta"), (4, 2, 1, "stripped_spruce_log[axis=y]"),
                (2, 3, 0, "deepslate_tile_stairs[facing=west,half=top]"), (3, 3, 0, "deepslate_tile_stairs[facing=south,half=top]"), (4, 3, 0, "deepslate_tile_stairs[facing=east,half=top]"),
                (3, 3, 1, "stripped_spruce_log[axis=y]"),
                (3, 4, 0, "deepslate_tile_wall"), (3, 5, 0, "oxidized_lightning_rod[facing=up]"),
                (3, 2, 0, "lantern[hanging=true]"),
            ],
        ),
        make_recipe(
            "medieval_spire_finial",
            "中世纪锥顶宝顶塔尖",
            "Medieval Tower Spire Finial",
            "roof_spires/finials_spires",
            "standard",
            &["medieval", "gothic", "castle", "tower"],
            "3×5×3 塔楼收尖宝顶：四向楼梯锥顶 + 石墙过渡 + 氧化铜避雷针细塔刹。",
            &["stone:deepslate_tile -> oxidized_cut_copper"],
            &[
                (-1, 0, 0, "deepslate_tile_stairs[facing=east,half=bottom]"), (1, 0, 0, "deepslate_tile_stairs[facing=west,half=bottom]"),
                (0, 0, -1, "deepslate_tile_stairs[facing=south,half=bottom]"), (0, 0, 1, "deepslate_tile_stairs[facing=north,half=bottom]"),
                (0, 0, 0, "deepslate_tiles"),
                (0, 1, 0, "deepslate_tile_wall"),
                (0, 2, 0, "deepslate_tile_wall"),
                (0, 3, 0, "iron_bars"),
                (0, 4, 0, "oxidized_lightning_rod[facing=up]"),
            ],
        ),
        make_recipe(
            "medieval_wooden_balcony",
            "中世纪悬挑木阳台",
            "Medieval Overhanging Wooden Balcony",
            "facade_arch/balcony_overhang",
            "standard",
            &["medieval", "tudor", "cottage", "tower"],
            "5×4×3 倒置楼梯与栅栏门牛腿托起二层外挑木阳台，石墙与木栅栏混搭护栏 + 下挂灯笼与花箱。",
            &["wood:spruce -> dark_oak"],
            &[
                (0, 0, 1, "spruce_stairs[facing=south,half=top]"), (2, 0, 1, "spruce_stairs[facing=south,half=top]"), (4, 0, 1, "spruce_stairs[facing=south,half=top]"),
                (0, 0, 0, "spruce_fence_gate[facing=east]"), (4, 0, 0, "spruce_fence_gate[facing=east]"),
                (0, 1, 0, "spruce_slab[type=top]"), (1, 1, 0, "spruce_slab[type=top]"), (2, 1, 0, "spruce_slab[type=top]"), (3, 1, 0, "spruce_slab[type=top]"), (4, 1, 0, "spruce_slab[type=top]"),
                (0, 1, 1, "spruce_planks"), (1, 1, 1, "spruce_planks"), (2, 1, 1, "spruce_planks"), (3, 1, 1, "spruce_planks"), (4, 1, 1, "spruce_planks"),
                (0, 2, 0, "spruce_fence"), (1, 2, 0, "spruce_fence_gate[facing=north]"), (2, 2, 0, "spruce_fence"), (3, 2, 0, "spruce_fence_gate[facing=north]"), (4, 2, 0, "spruce_fence"),
                (0, 2, 1, "spruce_fence"), (4, 2, 1, "spruce_fence"),
                (0, 3, 0, "lantern[hanging=false]"), (4, 3, 0, "flower_pot"),
            ],
        ),
        make_recipe(
            "gothic_stone_balustrade",
            "哥特石雕回廊阳台栏板",
            "Gothic Stone Balustrade Balcony",
            "facade_arch/balcony_overhang",
            "standard",
            &["gothic", "neoclassical", "baroque", "castle"],
            "5×3×2 石砖牛腿托板 + 石墙镂空栏杆 + 重锤核心柱头石球。",
            &["stone:stone_brick -> quartz"],
            &[
                (0, 0, 0, "stone_brick_stairs[facing=south,half=top]"), (1, 0, 0, "stone_brick_slab[type=top]"), (2, 0, 0, "stone_brick_stairs[facing=south,half=top]"), (3, 0, 0, "stone_brick_slab[type=top]"), (4, 0, 0, "stone_brick_stairs[facing=south,half=top]"),
                (0, 1, 0, "stone_brick_wall"), (1, 1, 0, "iron_bars"), (2, 1, 0, "stone_brick_wall"), (3, 1, 0, "iron_bars"), (4, 1, 0, "stone_brick_wall"),
                (0, 2, 0, "heavy_core"), (4, 2, 0, "heavy_core"),
            ],
        ),
        make_recipe(
            "medieval_tower_crane",
            "中世纪塔楼/仓库木构悬臂吊机",
            "Medieval Tower Cargo Crane (Bdubs/MythicalSausage)",
            "agriculture_craft/heavy_industry",
            "standard",
            &["medieval", "harbor", "tower", "industrial"],
            "1×5×5 高塔货仓招牌细节：伸出墙面的去皮云杉挑梁 + 斜撑 + 砂轮定滑轮 + 垂直铁链垂吊木桶货箱。",
            &["wood:spruce -> dark_oak"],
            &[
                // Wall anchor at z=4 extending out to z=0
                (0, 3, 4, "stripped_spruce_log[axis=z]"), (0, 3, 3, "stripped_spruce_log[axis=z]"), (0, 3, 2, "stripped_spruce_log[axis=z]"), (0, 3, 1, "spruce_slab[type=top]"),
                (0, 2, 3, "spruce_stairs[facing=south,half=top]"), (0, 2, 2, "spruce_fence"),
                (0, 4, 3, "spruce_fence"), (0, 4, 2, "spruce_slab[type=bottom]"),
                (0, 3, 0, "grindstone[face=wall,facing=north]"),
                (0, 2, 0, "iron_chain[axis=y]"),
                (0, 1, 0, "iron_chain[axis=y]"),
                (0, 0, 0, "barrel[facing=up]"),
            ],
        ),
        make_recipe(
            "mill_waterwheel_unit",
            "中世纪磨坊木制大水车",
            "Medieval Mill Waterwheel",
            "agriculture_craft/mills_windmills",
            "grand",
            &["medieval", "cottage", "rustic", "steampunk"],
            "2×7×7 河畔高塔/磨坊灵魂动态感装置：去皮原木轴心 + 环形木楼梯叶片 + 十字木辐条与活板门挡水板。",
            &["wood:spruce -> oak"],
            &[
                // Axle (x=0..1, y=3, z=3) + Wheel spokes & rim (x=0)
                (0, 3, 3, "stripped_spruce_log[axis=x]"), (1, 3, 3, "stripped_spruce_log[axis=x]"),
                (0, 3, 1, "spruce_fence"), (0, 3, 2, "spruce_fence"), (0, 3, 4, "spruce_fence"), (0, 3, 5, "spruce_fence"),
                (0, 1, 3, "spruce_fence"), (0, 2, 3, "spruce_fence"), (0, 4, 3, "spruce_fence"), (0, 5, 3, "spruce_fence"),
                // Circular wheel rim (7x7)
                (0, 0, 2, "spruce_stairs[facing=south,half=top]"), (0, 0, 3, "spruce_planks"), (0, 0, 4, "spruce_stairs[facing=north,half=top]"),
                (0, 1, 1, "spruce_planks"), (0, 1, 5, "spruce_planks"),
                (0, 2, 0, "spruce_stairs[facing=south,half=top]"), (0, 3, 0, "spruce_planks"), (0, 4, 0, "spruce_stairs[facing=south,half=bottom]"),
                (0, 2, 6, "spruce_stairs[facing=north,half=top]"), (0, 3, 6, "spruce_planks"), (0, 4, 6, "spruce_stairs[facing=north,half=bottom]"),
                (0, 5, 1, "spruce_planks"), (0, 5, 5, "spruce_planks"),
                (0, 6, 2, "spruce_stairs[facing=south,half=bottom]"), (0, 6, 3, "spruce_planks"), (0, 6, 4, "spruce_stairs[facing=north,half=bottom]"),
                // Outer paddle buckets on x=-1 face
                (-1, 0, 3, "spruce_trapdoor[facing=west,open=true]"), (-1, 3, 0, "spruce_trapdoor[facing=west,open=true]"), (-1, 3, 6, "spruce_trapdoor[facing=west,open=true]"), (-1, 6, 3, "spruce_trapdoor[facing=west,open=true]"),
            ],
        ),
        make_recipe(
            "medieval_shop_hanging_sign",
            "中世纪商铺悬挑招牌架",
            "Medieval Hanging Shop Sign Bracket",
            "street_industry/bench_stall_post",
            "micro",
            &["medieval", "market", "tavern", "european"],
            "1×3×3 伸出墙面的铁艺挑杆 + 铁链悬吊木质匾额 + 尾端暖提灯，商业街立面必备。",
            &["wood:spruce -> dark_oak"],
            &[
                (0, 2, 2, "spruce_fence"), (0, 2, 1, "spruce_fence_gate[facing=east]"), (0, 2, 0, "iron_bars"),
                (0, 1, 1, "spruce_trapdoor[facing=east,open=true]"),
                (0, 1, 0, "lantern[hanging=true]"),
            ],
        ),
        make_recipe(
            "harbor_cargo_crate_pile",
            "码头/仓库木桶干草货箱堆",
            "Harbor Cargo Barrel & Crate Stack",
            "street_industry/bench_stall_post",
            "micro",
            &["medieval", "nautical", "market", "rustic"],
            "4×3×3 散落错落的木桶 + 干海带绳箱 + 干草块 + 脚手架货台，瞬间让街角和塔底充满生活气息。",
            &[],
            &[
                (0, 0, 0, "barrel[facing=up]"), (1, 0, 0, "dried_kelp_block"), (2, 0, 0, "hay_block[axis=y]"), (3, 0, 0, "scaffolding"),
                (0, 0, 1, "barrel[facing=east]"), (1, 0, 1, "hay_block[axis=x]"), (2, 0, 1, "composter"),
                (0, 1, 0, "barrel[facing=up]"), (1, 1, 0, "hay_block[axis=y]"), (3, 1, 0, "lantern[hanging=false]"),
                (1, 2, 0, "spruce_trapdoor[facing=north,half=bottom,open=false]"),
            ],
        ),
        make_recipe(
            "blacksmith_forge_hearth",
            "中世纪铁匠铺锻造炉与铁砧工位",
            "Medieval Blacksmith Forge & Anvil Station",
            "interior/lab_workshop",
            "standard",
            &["medieval", "industrial", "fortress", "rustic"],
            "4×4×3 完整铁匠工作台：圆石深板岩锻炉 + 营火炉膛 + 铁栏杆挡火 + 铁砧 + 砂轮 + 炼药锅淬火槽。",
            &["stone:deepslate_brick -> stone_brick"],
            &[
                (0, 0, 0, "deepslate_bricks"), (1, 0, 0, "campfire[lit=true]"), (2, 0, 0, "deepslate_bricks"), (3, 0, 0, "cauldron"),
                (0, 0, 2, "anvil[facing=north]"), (2, 0, 2, "grindstone[face=floor,facing=north]"),
                (1, 0, 1, "iron_bars"),
                (0, 1, 0, "deepslate_brick_stairs[facing=east,half=top]"), (2, 1, 0, "deepslate_brick_stairs[facing=west,half=top]"), (3, 1, 0, "barrel[facing=up]"),
                (0, 2, 0, "deepslate_bricks"), (1, 2, 0, "deepslate_bricks"), (2, 2, 0, "deepslate_bricks"),
                (1, 3, 0, "deepslate_brick_wall"), (3, 2, 0, "lantern[hanging=false]"),
            ],
        ),
        make_recipe(
            "compact_spiral_staircase",
            "塔楼 3×3 紧凑木石旋转楼梯段",
            "Compact 3x3 Tower Spiral Staircase Segment",
            "interior/stairs_circulation",
            "standard",
            &["medieval", "castle", "tower", "gothic"],
            "3×5×3 可直接堆叠的塔楼旋转楼梯：居中去皮原木柱轴 + 顺时针半砖/楼梯踏步 + 柱侧提灯，史蒂夫丝滑上下不碰头。",
            &["wood:spruce -> oak", "stone:stone_brick -> deepslate_brick"],
            &[
                // Center pillar (1, 0..4, 1)
                (1, 0, 1, "stripped_spruce_log[axis=y]"), (1, 1, 1, "stripped_spruce_log[axis=y]"),
                (1, 2, 1, "stripped_spruce_log[axis=y]"), (1, 3, 1, "stripped_spruce_log[axis=y]"),
                (1, 4, 1, "stripped_spruce_log[axis=y]"),
                // Spiral steps wrapping cleanly around center pillar (0.5 height rise per step!)
                (1, 0, 2, "stone_brick_slab[type=bottom]"),
                (0, 0, 2, "stone_brick_slab[type=top]"),
                (0, 1, 1, "stone_brick_slab[type=bottom]"),
                (0, 1, 0, "stone_brick_slab[type=top]"),
                (1, 2, 0, "stone_brick_slab[type=bottom]"),
                (2, 2, 0, "stone_brick_slab[type=top]"),
                (2, 3, 1, "stone_brick_slab[type=bottom]"),
                (2, 3, 2, "stone_brick_slab[type=top]"),
                (1, 4, 2, "stone_brick_slab[type=bottom]"),
            ],
        ),
        make_recipe(
            "medieval_throne_banner",
            "领主大厅阶梯王座",
            "Medieval Lord's Throne & Dais",
            "interior/royal_sacred",
            "standard",
            &["medieval", "gothic", "castle", "baroque"],
            "5×5×3 领主议事厅主座：石阶高台 + 深橡木与红绒宝座 + 双侧高柱火盆。",
            &["stone:deepslate_brick -> stone_brick", "wood:dark_oak -> spruce"],
            &[
                (0, 0, 0, "deepslate_brick_stairs[facing=south,half=bottom]"), (1, 0, 0, "deepslate_bricks"), (2, 0, 0, "deepslate_bricks"), (3, 0, 0, "deepslate_bricks"), (4, 0, 0, "deepslate_brick_stairs[facing=south,half=bottom]"),
                (1, 0, 1, "deepslate_brick_stairs[facing=north,half=bottom]"), (2, 0, 1, "red_carpet"), (3, 0, 1, "deepslate_brick_stairs[facing=north,half=bottom]"),
                (0, 1, 0, "cauldron"), (1, 1, 0, "dark_oak_trapdoor[facing=west,open=true]"), (2, 1, 0, "dark_oak_stairs[facing=north,half=bottom]"), (3, 1, 0, "dark_oak_trapdoor[facing=east,open=true]"), (4, 1, 0, "cauldron"),
                (0, 2, 0, "campfire[lit=true]"), (2, 2, 0, "red_wool"), (4, 2, 0, "campfire[lit=true]"),
                (1, 2, 0, "dark_oak_fence"), (3, 2, 0, "dark_oak_fence"),
                (1, 3, 0, "dark_oak_stairs[facing=east,half=bottom]"), (2, 3, 0, "gold_block"), (3, 3, 0, "dark_oak_stairs[facing=west,half=bottom]"),
            ],
        ),
    ]
}

/// Optional user/community JSON pack file (`assets/builtin_details_pack.json` or `<root>/library/custom_details.json`)
/// hot-loaded into the Level-2 tree & vector search with per-entry fault tolerance!
#[allow(dead_code)]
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
const EMBEDDED_DETAILS_PACK_JSON: &str = include_str!("../assets/builtin_details_pack.json");

fn file_mtime_stamp(path: &Path) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for b in path.to_string_lossy().as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    if let Ok(m) = std::fs::metadata(path) {
        h ^= m.len().rotate_left(13);
        if let Ok(t) = m.modified() {
            if let Ok(d) = t.duration_since(UNIX_EPOCH) {
                h ^= d.as_secs().wrapping_mul(0x9e3779b97f4a7c15) ^ (d.subsec_nanos() as u64);
            }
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
        if let Some(p2) = exe.parent().and_then(|p| p.parent()).and_then(|p| p.parent()) {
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
            eprintln!("[ouranos][micro_details] warning: failed to parse {}: {}", source_label, e);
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
                let bad_id = item.get("id").and_then(|v| v.as_str()).unwrap_or("<unknown>");
                eprintln!(
                    "[ouranos][micro_details] warning: skipping invalid detail #{} ('{}') in {}: {}",
                    idx, bad_id, source_label, e
                );
            }
        }
    }
}

/// Per-entry tolerant JSON details loader: one malformed item logs a warning and is skipped
/// WITHOUT invalidating the rest of the pack!
fn load_details_json_tolerant(path: &Path, out: &mut Vec<MicroDetailRecipe>, id_to_idx: &mut HashMap<String, usize>) {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return;
    };
    parse_details_json_str_tolerant(&raw, &path.display().to_string(), out, id_to_idx);
}

/// Return ALL Level-2 micro-detail recipes (built-in Rust recipes + embedded `builtin_details_pack.json` +
/// optional on-disk `<assets_dir>/builtin_details_pack.json` hot-override + `<library_dir>/custom_details.json`),
/// cached via `OnceLock` for sub-millisecond reuse!
pub fn all_detail_recipes_with_assets(assets_dir: Option<&Path>, library_dir: &Path) -> Vec<MicroDetailRecipe> {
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
    if let Ok(g) = cell.read() {
        if let Some(ref c) = *g {
            if c.stamp == stamp {
                return c.recipes.clone();
            }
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

    if let Ok(mut w) = cell.write() {
        *w = Some(CachedDetailsPack {
            stamp,
            recipes: out.clone(),
        });
    }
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
        if !compat {
            if let Some(s) = sub {
                let msg = format!("{}->{}", base.strip_prefix("minecraft:").unwrap_or(base), s);
                if seen.insert(msg.clone()) && subs.len() < 6 {
                    subs.push(msg);
                }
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
fn build_detail_tree_toc(matched: &[&MicroDetailRecipe], prefix: &str, max_depth: usize) -> Vec<Value> {
    let mut node_counts: BTreeMap<String, (usize, BTreeMap<String, usize>)> = BTreeMap::new();
    for r in matched {
        let mut cur = String::new();
        for seg in r.tree_path.split('/').filter(|s| !s.is_empty()) {
            if !cur.is_empty() {
                cur.push('/');
            }
            cur.push_str(seg);
            let ent = node_counts.entry(cur.clone()).or_insert_with(|| (0, BTreeMap::new()));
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
            if !pref.is_empty() {
                if !path.starts_with(pref)
                    || path.len() <= pref.len()
                    || path.as_bytes()[pref.len()] != b'/'
                {
                    continue;
                }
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
        if let Some(tp) = tp_opt {
            if !tp.is_empty() && !(r.tree_path == tp || r.tree_path.starts_with(&format!("{}/", tp))) {
                continue;
            }
        }
        if let Some(sc) = scale_f {
            if r.scale != sc {
                continue;
            }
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
        if let Some(mt) = mount_f {
            if r.mount != mt {
                continue;
            }
        }
        if let Some(ms) = max_size {
            if (ms[0] > 0 && r.size[0] > ms[0])
                || (ms[1] > 0 && r.size[1] > ms[1])
                || (ms[2] > 0 && r.size[2] > ms[2])
            {
                continue;
            }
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
#[allow(dead_code)]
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
    let mut eff_scale = params.scale.as_deref().map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty());
    let mut eff_style = params.style.as_deref().map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty());
    let mut eff_mount = params.mount.as_deref().map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty());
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
            let (s2, u2) = run_detail_pass(all, eff_tp.as_deref(), eff_scale.as_deref(), eff_style.as_deref(), eff_mount.as_deref(), eff_max_size, &q_tokens);
            scored = s2;
            used_or = u2;
        }
        if scored.is_empty() && eff_style.is_some() {
            eff_style = None;
            relaxed_filters.push("style".to_string());
            let (s2, u2) = run_detail_pass(all, eff_tp.as_deref(), eff_scale.as_deref(), eff_style.as_deref(), eff_mount.as_deref(), eff_max_size, &q_tokens);
            scored = s2;
            used_or = u2;
        }
        if scored.is_empty() && eff_scale.is_some() {
            eff_scale = None;
            relaxed_filters.push("scale".to_string());
            let (s2, u2) = run_detail_pass(all, eff_tp.as_deref(), eff_scale.as_deref(), eff_style.as_deref(), eff_mount.as_deref(), eff_max_size, &q_tokens);
            scored = s2;
            used_or = u2;
        }
        if scored.is_empty() && eff_mount.is_some() {
            eff_mount = None;
            relaxed_filters.push("mount".to_string());
            let (s2, u2) = run_detail_pass(all, eff_tp.as_deref(), eff_scale.as_deref(), eff_style.as_deref(), eff_mount.as_deref(), eff_max_size, &q_tokens);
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
            let (s2, u2) = run_detail_pass(all, eff_tp.as_deref(), eff_scale.as_deref(), eff_style.as_deref(), eff_mount.as_deref(), eff_max_size, &q_tokens);
            scored = s2;
            used_or = u2;
        }
        if scored.is_empty() && eff_tp.as_deref().is_some_and(|s| !s.is_empty()) && !q_tokens.is_empty() {
            relaxed_filters.push("tree_path->all".to_string());
            eff_tp = Some(String::new());
            let (s2, u2) = run_detail_pass(all, eff_tp.as_deref(), eff_scale.as_deref(), eff_style.as_deref(), eff_mount.as_deref(), eff_max_size, &q_tokens);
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
    let depth = if params.depth == 0 { 2 } else { params.depth.clamp(1, 4) };
    let tree_nodes = build_detail_tree_toc(&matched, tp_prefix, depth);

    let lim = if params.limit == 0 { 24 } else { params.limit.clamp(1, 100) };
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
            "For monumental >4-block grand-scale capitals, arches, moldings & ornate reliefs, pair these recipes with `ouranos_eval_sculpt(subvoxel_scale=2|4)` for continuous curved geometry!"
        );
    }
    resp["tip"] = json!(
        "Preview any matching ids via `ouranos_template(action='preview_details', ids=[...])` (numbered 3x3 Contact Sheet PNG), or place directly with `ouranos_template(action='place_detail', id='...', x=..., y=..., z=..., palette_remap={...})`. For bespoke inventions, use `action='assemble_detail'` or `action='discover_combos'`!"
    );
    resp
}

/// Place a MicroDetailRecipe (or custom voxel list from `assemble_detail` / `discover_combos`) into `world`
/// with full `palette_remap`, `rotate_y`, `mirror_x/z`, mount-aware `auto_ground` (`floor | ceiling | wall`),
/// MC version canonicalization, transparent `remapped_fallbacks` reporting, and atomic Undo!
pub fn place_detail_voxels(
    world: &mut World,
    detail_id: &str,
    detail_name: &str,
    voxels: &[DetailVoxel],
    size: [i32; 3],
    anchor: [i32; 3],
    targets: &[(i32, i32, i32, i32)], // (wx, wy, wz, extra_rotate_y)
    opts: &PlaceDetailOptions,
) -> Result<(PlaceDetailReport, HashSet<(i32, i32)>), String> {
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
        let (ax, az) = transform_local_xz(anchor[0], anchor[2], size[0], size[2], turns_cw, opts.mirror_x, opts.mirror_z);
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
                    const WALL_DIRS: &[(i32, i32, i32)] = &[
                        (0, 1, 0),
                        (-1, 0, 90),
                        (0, -1, 180),
                        (1, 0, 270),
                    ];
                    let mut found_wall: Option<(i32, i32, i32, i32, i32)> = None;
                    'wall_scan: for dist in 1..=3 {
                        for &(dx, dz, wrot) in WALL_DIRS {
                            let wx = tx + dx * dist;
                            let wz = tz + dz * dist;
                            if is_solid_wall(world, wx, ty, wz) || is_solid_wall(world, wx, ty + 1, wz) {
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
            let (rx, rz) = transform_local_xz(v.x, v.z, size[0], size[2], turns_cw, opts.mirror_x, opts.mirror_z);
            let wx = ox + rx;
            let wy = oy + v.y;
            let wz = oz + rz;

            let remapped = apply_palette_remap(&v.block, &opts.palette_remap);
            let transformed = transform_block_spec(&remapped, turns_cw, opts.mirror_x, opts.mirror_z);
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
        if role.contains("capital") || role.contains("corbel") || role.contains("bracket") || role.contains("top") {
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
pub fn build_grand_subvoxel_handoff(query: &str, scale: &str, max_size: Option<[i32; 3]>) -> Option<Value> {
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
            "tool": "ouranos_eval_sculpt",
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
            "tool": "ouranos_build_structure",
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
pub fn assemble_detail_candidates(
    idx: &AffordanceIndex,
    query: &str,
    scale: &str,
    color_hint: Option<&str>,
    explicit_slots: &[String],
    count: usize,
    seed: u64,
    mc_version: Option<McVersion>,
    max_size: Option<[i32; 3]>,
) -> (Vec<MicroDetailRecipe>, Value) {
    let ql = query.trim().to_lowercase();
    let sc = if scale.trim().is_empty() { "micro" } else { scale.trim() };
    let target_n = count.clamp(1, 9);

    // Determine assembly topology + per-slot Level-1 tree branches!
    // Each slot = (dx, dy, dz, role_hint, tree_branch_path)
    let (archetype_name, slot_specs): (&str, Vec<(i32, i32, i32, &str, String)>) = if !explicit_slots.is_empty() {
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
                    "rod" | "thin_rod" | "chain" | "pipe" => "by_shape/slender_linear/thin_rod".into(),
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
    } else if ql.contains("chair") || ql.contains("sofa") || ql.contains("bench") || ql.contains("seat") || ql.contains("stool")
        || ql.contains("椅") || ql.contains("沙发") || ql.contains("长椅") || ql.contains("凳")
    {
        (
            "chair_sofa_bench",
            vec![
                (0, 0, 0, "seat", "by_role/furniture_prop/seat_surface".into()),
                (-1, 0, 0, "wall_arm", "by_shape/partial_solid/thin_panel".into()),
                (1, 0, 0, "wall_arm", "by_shape/partial_solid/thin_panel".into()),
                (0, 1, 1, "wall_back", "by_role/surface_face/wood_panel".into()),
            ],
        )
    } else if ql.contains("table") || ql.contains("desk") || ql.contains("counter") || ql.contains("bar")
        || ql.contains("桌") || ql.contains("吧台") || ql.contains("柜台") || ql.contains("书案")
    {
        (
            "table_desk_counter",
            vec![
                (-1, 0, 0, "base", "by_shape/slender_linear/wall_post".into()),
                (1, 0, 0, "base", "by_shape/slender_linear/wall_post".into()),
                (-1, 1, 0, "top_slab", "by_role/furniture_prop/table_top".into()),
                (0, 1, 0, "top_slab", "by_role/furniture_prop/table_top".into()),
                (1, 1, 0, "top_slab", "by_role/furniture_prop/table_top".into()),
            ],
        )
    } else if ql.contains("bookshelf") || ql.contains("shelf") || ql.contains("cabinet") || ql.contains("alcove") || ql.contains("library")
        || ql.contains("书架") || ql.contains("书柜") || ql.contains("壁龛") || ql.contains("收纳")
    {
        (
            "bookshelf_wall_alcove",
            vec![
                (-1, 0, 1, "base", "by_role/surface_face/wood_panel".into()),
                (0, 0, 1, "base", "by_role/surface_face/empty_shelf".into()),
                (1, 0, 1, "base", "by_role/surface_face/wood_panel".into()),
                (0, 1, 1, "wall_shelf", "by_role/surface_face/empty_shelf".into()),
                (-1, 2, 0, "top_cornice", "by_shape/partial_solid/half_slab".into()),
                (0, 2, 0, "top_cornice", "by_shape/partial_solid/half_slab".into()),
                (1, 2, 0, "top_cornice", "by_shape/partial_solid/half_slab".into()),
            ],
        )
    } else if ql.contains("window") || ql.contains("mullion") || ql.contains("shutter") || ql.contains("lancet") || ql.contains("dormer")
        || ql.contains("窗") || ql.contains("百叶")
    {
        (
            "window_frame_shutter",
            vec![
                (-1, 0, 0, "wall_sill", "by_shape/partial_solid/stair_step".into()),
                (0, 0, 0, "wall_sill", "by_shape/partial_solid/half_slab".into()),
                (1, 0, 0, "wall_sill", "by_shape/partial_solid/stair_step".into()),
                (-1, 1, 0, "wall_shutter", "by_shape/partial_solid/thin_panel".into()),
                (0, 1, 1, "wall_glass", "by_role/window_glazing".into()),
                (1, 1, 0, "wall_shutter", "by_shape/partial_solid/thin_panel".into()),
                (-1, 2, 0, "top_lintel", "by_shape/partial_solid/stair_step".into()),
                (0, 2, 0, "top_lintel", "by_shape/partial_solid/half_slab".into()),
                (1, 2, 0, "top_lintel", "by_shape/partial_solid/stair_step".into()),
            ],
        )
    } else if ql.contains("fireplace") || ql.contains("hearth") || ql.contains("stove") || ql.contains("forge")
        || ql.contains("壁炉") || ql.contains("炉膛") || ql.contains("炉灶") || ql.contains("锻炉")
    {
        (
            "fireplace_hearth_mantel",
            vec![
                (-1, 0, 1, "base", "by_shape/slender_linear/wall_post".into()),
                (0, 0, 1, "base_fire", "by_role/lighting_heat/hearth_glow".into()),
                (1, 0, 1, "base", "by_shape/slender_linear/wall_post".into()),
                (-1, 1, 1, "wall_jamb", "by_shape/slender_linear/wall_post".into()),
                (0, 1, 0, "wall_grille", "by_role/structural/railing_grille".into()),
                (1, 1, 1, "wall_jamb", "by_shape/slender_linear/wall_post".into()),
                (-1, 2, 0, "top_mantel", "by_shape/partial_solid/stair_step".into()),
                (0, 2, 0, "top_mantel", "by_shape/partial_solid/half_slab".into()),
                (1, 2, 0, "top_mantel", "by_shape/partial_solid/stair_step".into()),
            ],
        )
    } else if ql.contains("sign") || ql.contains("plaque") || ql.contains("shop") || ql.contains("signboard")
        || ql.contains("招牌") || ql.contains("指示牌") || ql.contains("牌匾") || ql.contains("挂牌")
    {
        (
            "wall_shop_sign",
            vec![
                (0, 1, 2, "wall_bracket", "by_role/structural/corbel_bracket".into()),
                (0, 1, 1, "arm_horiz", "by_shape/slender_linear/wall_post".into()),
                (0, 1, 0, "arm_horiz", "by_shape/slender_linear/thin_rod".into()),
                (0, 0, 1, "hang_sign", "by_shape/sculpted_object/hanging_body".into()),
                (0, 0, 0, "hang", "by_role/lighting_heat/hanging_lamp".into()),
            ],
        )
    } else if ql.contains("railing") || ql.contains("balustrade") || ql.contains("parapet") || ql.contains("fence")
        || ql.contains("护栏") || ql.contains("栏杆") || ql.contains("扶手") || ql.contains("矮墙")
    {
        (
            "balustrade_railing",
            vec![
                (-1, 0, 0, "base", "by_shape/slender_linear/wall_post".into()),
                (0, 0, 0, "rail_grille", "by_role/structural/railing_grille".into()),
                (1, 0, 0, "base", "by_shape/slender_linear/wall_post".into()),
                (-1, 1, 0, "top_cap", "by_shape/partial_solid/half_slab".into()),
                (0, 1, 0, "top_cap", "by_shape/partial_solid/half_slab".into()),
                (1, 1, 0, "top_cap", "by_shape/partial_solid/half_slab".into()),
            ],
        )
    } else if ql.contains("wheel") || ql.contains("cart") || ql.contains("carriage") || ql.contains("cannon")
        || ql.contains("车") || ql.contains("手推车") || ql.contains("轮") || ql.contains("炮架")
    {
        (
            "wheeled_cart_chassis",
            vec![
                (-1, 0, 0, "base_wheel", "by_role/mechanical_industrial/wheel_pulley".into()),
                (0, 0, 0, "base", "by_shape/partial_solid/half_slab".into()),
                (1, 0, 0, "base_wheel", "by_role/mechanical_industrial/wheel_pulley".into()),
                (0, 1, 0, "top_cargo", "by_role/furniture_prop/container_basin".into()),
            ],
        )
    } else if ql.contains("dougong") || ql.contains("eave") || ql.contains("斗拱") || ql.contains("飞檐") || ql.contains("雀替") {
        (
            "east_asian_dougong_bracket",
            vec![
                (0, 0, 1, "wall_post", "by_role/structural/column_shaft".into()),
                (0, 1, 1, "wall_bracket", "by_role/structural/corbel_bracket".into()),
                (0, 1, 0, "corbel_step", "by_shape/partial_solid/stair_step".into()),
                (-1, 2, 0, "top_eave", "by_shape/partial_solid/half_slab".into()),
                (0, 2, 0, "top_eave", "by_shape/partial_solid/half_slab".into()),
                (1, 2, 0, "top_eave", "by_shape/partial_solid/half_slab".into()),
            ],
        )
    } else if ql.contains("neon") || ql.contains("cyber") || ql.contains("holo") || ql.contains("霓虹") || ql.contains("赛博") || ql.contains("全息") {
        (
            "cyber_wall_neon_sign",
            vec![
                (0, 0, 1, "wall_mount", "by_role/mechanical_industrial/pipe_rod".into()),
                (0, 2, 1, "wall_mount", "by_role/mechanical_industrial/pipe_rod".into()),
                (0, 0, 0, "wall_glass", "by_role/window_glazing".into()),
                (0, 1, 0, "stand", "by_role/lighting_heat/standing_lamp".into()),
                (0, 2, 0, "wall_glass", "by_role/window_glazing".into()),
            ],
        )
    } else if ql.contains("canopy") || ql.contains("awning") || ql.contains("hvac") || ql.contains("雨棚") || ql.contains("空调") {
        (
            "modern_wall_canopy_unit",
            vec![
                (-1, 0, 1, "wall_back", "by_role/surface_face/metal_plate_vent".into()),
                (0, 0, 1, "wall_back", "by_role/surface_face/metal_plate_vent".into()),
                (1, 0, 1, "wall_back", "by_role/surface_face/metal_plate_vent".into()),
                (-1, 0, 0, "top_cap", "by_shape/partial_solid/half_slab".into()),
                (0, 0, 0, "top_cap", "by_shape/partial_solid/half_slab".into()),
                (1, 0, 0, "top_cap", "by_shape/partial_solid/half_slab".into()),
            ],
        )
    } else if ql.contains("altar") || ql.contains("rune") || ql.contains("magic") || ql.contains("arcane") || ql.contains("祭坛") || ql.contains("法阵") || ql.contains("魔法") {
        (
            "arcane_rune_pedestal",
            vec![
                (-1, 0, 0, "base", "by_role/structural/column_base".into()),
                (0, 0, 0, "base", "by_role/furniture_prop/reading_desk".into()),
                (1, 0, 0, "base", "by_role/structural/column_base".into()),
                (-1, 1, 0, "stand", "by_role/lighting_heat/standing_lamp".into()),
                (1, 1, 0, "stand", "by_role/lighting_heat/standing_lamp".into()),
            ],
        )
    } else if ql.contains("chandelier") || ql.contains("pendant") || ql.contains("吊灯") {
        (
            "hanging_pendant_lamp",
            vec![
                (0, 2, 0, "hang_rod", "by_shape/slender_linear/thin_rod".into()),
                (0, 1, 0, "hang_mid", "by_role/structural/corbel_bracket".into()),
                (0, 0, 0, "hang", "by_role/lighting_heat/hanging_lamp".into()),
            ],
        )
    } else if ql.contains("corbel") || ql.contains("bracket") || ql.contains("sconce") || ql.contains("牛腿") || ql.contains("托架") || ql.contains("壁灯") {
        (
            "wall_corbel_accent",
            vec![
                (0, 1, 0, "wall_bracket", "by_role/structural/corbel_bracket".into()),
                (0, 0, 0, "hang", "by_role/lighting_heat/hanging_lamp".into()),
            ],
        )
    } else if ql.contains("lamp") || ql.contains("lantern") || ql.contains("路灯") || ql.contains("街灯") || ql.contains("灯柱") {
        if sc == "grand" || sc == "standard" {
            (
                "cantilever_streetlamp",
                vec![
                    (0, 0, 0, "base", "by_role/structural/column_base".into()),
                    (0, 1, 0, "shaft", "by_shape/slender_linear/wall_post".into()),
                    (0, 2, 0, "shaft", "by_shape/slender_linear/wall_post".into()),
                    (0, 3, 0, "cap_top", "by_shape/slender_linear/wall_post".into()),
                    (0, 3, -1, "arm_horiz", "by_role/structural/corbel_bracket".into()),
                    (0, 2, -1, "hang", "by_role/lighting_heat/hanging_lamp".into()),
                ],
            )
        } else {
            (
                "micro_lamp_post",
                vec![
                    (0, 0, 0, "base", "by_shape/slender_linear/wall_post".into()),
                    (0, 1, 0, "shaft", "by_shape/slender_linear/thin_rod".into()),
                    (0, 2, 0, "stand", "by_role/lighting_heat/standing_lamp".into()),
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
    } else if ql.contains("valve") || ql.contains("pipe") || ql.contains("steampunk") || ql.contains("蒸汽") || ql.contains("管道") || ql.contains("机械") {
        (
            "industrial_pipe_valve",
            vec![
                (0, 0, 0, "base", "by_role/surface_face/metal_plate_vent".into()),
                (0, 1, 0, "shaft", "by_role/mechanical_industrial/pipe_rod".into()),
                (0, 2, 0, "top", "by_role/mechanical_industrial/valve_switch".into()),
            ],
        )
    } else if ql.contains("planter") || ql.contains("bonsai") || ql.contains("fountain") || ql.contains("花盆") || ql.contains("盆景") || ql.contains("水钵") {
        (
            "garden_planter_accent",
            vec![
                (0, 0, 0, "base", "by_role/furniture_prop/container_basin".into()),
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
            if let Some(ver) = mc_version {
                if !check_version_compat(&e.id, ver).0 {
                    return false;
                }
            }
            true
        };

        let mut pool: Vec<&AffordanceEntry> = idx
            .tree_index
            .get(branch.as_str())
            .map(|ids| ids.iter().map(|&i| &idx.entries[i]).filter(|e| is_slot_legal(e)).collect())
            .unwrap_or_default();
        if let Some(ch) = color_hint {
            let colored: Vec<&AffordanceEntry> = pool.iter().copied().filter(|e| entry_matches_color_str(e, ch)).collect();
            if !colored.is_empty() {
                pool = colored;
            }
        }
        pool.sort_by(|a, b| {
            let sa = b.metaphors.len() * 4 + usize::from(b.is_non_full_detail) * 3 + usize::from(b.emissive);
            let sb = a.metaphors.len() * 4 + usize::from(a.is_non_full_detail) * 3 + usize::from(a.emissive);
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
        *st = st.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*st >> 33) as usize
    };

    for attempt in 0..(target_n * 18).max(36) {
        if candidates.len() >= target_n {
            break;
        }
        let mut chosen: Vec<&AffordanceEntry> = Vec::with_capacity(slot_specs.len());
        let mut anchor_lab = [50.0f32, 0.0, 0.0];

        for (si, pool) in pools.iter().enumerate() {
            let top_k = pool.len().min(18).max(1);
            let pick = if si == 0 {
                let idx_p = (attempt + next_rand(&mut rng_state) % top_k.min(6).max(1)) % top_k;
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
                    let width_pen = if prev_e.bbox[0] < 0.35 && cand.bbox[0] > 0.85 && !role.contains("top") && !role.contains("cap") {
                        35.0
                    } else {
                        0.0
                    };
                    let jitter = ((next_rand(&mut rng_state) % 100) as f32) * 0.18 + (ci as f32) * 0.4;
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

        let sig: String = chosen.iter().map(|e| e.id.as_str()).collect::<Vec<_>>().join("+");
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
        let raw_refs: Vec<(i32, i32, i32, &str)> = vox.iter().map(|(x, y, z, s)| (*x, *y, *z, s.as_str())).collect();
        let rec = make_recipe(
            &cid,
            &format!("装配方案 #{}: {}", candidates.len() + 1, part_names.join(" + ")),
            &format!("Assembled #{} ({})", candidates.len() + 1, archetype_name),
            &format!("assembled/{}", archetype_name),
            sc,
            &[archetype_name],
            &format!("由一级视觉树自动逆向装配（已启用重力防塌方与版本兼容守卫）：{}", part_names.join(" → ")),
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
                    && mc_version.map_or(true, |ver| check_version_compat(&e.id, ver).0)
            })
            .collect();
        if let Some(ch) = color_hint {
            let c: Vec<&AffordanceEntry> = v.iter().copied().filter(|e| entry_matches_color_str(e, ch)).collect();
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
            filter_arch(&["wheel_bracket", "stair_step", "thin_panel", "wall_post"], true),
            filter_arch(&["hanging_body", "stand_cluster", "hollow_basin", "thin_rod"], true),
            None,
        ),
        "hanging_pendant" => (
            filter_arch(&["thin_rod", "wall_post"], true),
            filter_arch(&["wheel_bracket", "waisted_pedestal", "grate_pane", "thin_rod"], true),
            Some(filter_arch(&["hanging_body", "stand_cluster", "hollow_basin"], true)),
        ),
        _ => (
            filter_arch(&["waisted_pedestal", "wall_post", "hollow_basin"], false),
            filter_arch(&["wall_post", "thin_rod", "grate_pane", "wheel_bracket"], true),
            Some(filter_arch(&["hanging_body", "wheel_bracket", "stand_cluster", "thin_rod", "hollow_basin"], true)),
        ),
    };

    if pool_a.is_empty() || pool_b.is_empty() {
        return Vec::new();
    }

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut st = seed.wrapping_add(0x517C_C1B7_2722_0A95);
    let mut next_r = || -> usize {
        st = st.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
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
        let refs: Vec<(i32, i32, i32, &str)> = vox.iter().map(|(x, y, z, s)| (*x, *y, *z, s.as_str())).collect();
        out.push(make_recipe(
            &cid,
            &format!("受约束异形组合 #{}: {}", out.len() + 1, names.join(" + ")),
            &format!("Discovered Combo #{} ({})", out.len() + 1, m),
            &format!("discovered/{}", m),
            "micro",
            &[m, "discovered"],
            &format!("非满格异形块物理支撑 + 色调和谐探索组合（{}）：{}", m, names.join(" + ")),
            &[],
            &refs,
        ));
    }
    out
}

fn draw_badge_digit(img: &mut ImageBuffer<Rgba<u8>, Vec<u8>>, x0: u32, y0: u32, ch: char, scale: u32, col: Rgba<u8>) {
    let rows: [u8; 7] = match ch {
        '#' => [0b01010, 0b11111, 0b01010, 0b01010, 0b11111, 0b01010, 0b00000],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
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
    let rows: u32 = ((chosen.len() as u32) + cols - 1) / cols;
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
                let ceil_id = staging.palette.get_or_insert("smooth_stone_slab[type=bottom]");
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

        // Prefer GPU Vanilla 2x RGSS SSAA (ultra-crisp sub-blocks!), fallback to CPU raycaster
        let tile_rgba: Option<ImageBuffer<Rgba<u8>, Vec<u8>>> = crate::gpu::gpu_render_camera_rgba_ex(
            &staging,
            cam,
            [cx, cy, cz],
            42.0,
            cell,
            cell,
            (dist * 4.0).max(48.0),
            "day",
            None,
            &crate::gpu::RenderSettings::vanilla(),
            None,
        )
        .and_then(|raw| ImageBuffer::<Rgba<u8>, Vec<u8>>::from_raw(cell, cell, raw))
        .or_else(|| {
            let png = render_camera_png(&staging, cam, [cx, cy, cz], 42.0, cell, cell, (dist * 4.0).max(48.0), "day", None);
            image::load_from_memory(&png).ok().map(|im| im.to_rgba8())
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
        draw_badge_digit(&mut canvas, ox + 12, oy + 11, '#', 2, Rgba([56, 189, 248, 255]));
        draw_badge_digit(&mut canvas, ox + 28, oy + 11, num_ch, 2, Rgba([255, 255, 255, 255]));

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
    if b.contains("lantern") || b.contains("torch") || b.contains("froglight") || b.contains("glowstone")
        || b.contains("sea_lantern") || b.contains("candle") || b.contains("shroomlight") || b.contains("campfire")
        || b.contains("end_rod") || b.contains("redstone_lamp")
    {
        "warm_or_accent_lighting"
    } else if b.contains("leaves") || b.contains("bamboo") || b.contains("moss") || b.contains("vine")
        || b.contains("azalea") || b.contains("lily") || b.contains("flower") || b.contains("fern")
        || b.contains("sapling") || b.contains("petals")
    {
        "foliage_nature"
    } else if b.contains("glass") || b.contains("pane") {
        "glazing_screen"
    } else if b.contains("copper") || b.contains("prismarine") {
        "copper_or_glazed_trim"
    } else if b.contains("iron") || b.contains("chain") || b.contains("anvil") || b.contains("cauldron")
        || b.contains("bell") || b.contains("hopper") || b.contains("lightning_rod") || b.contains("gold")
    {
        "metal_hardware"
    } else if b.contains("calcite") || b.contains("quartz") || b.contains("diorite")
        || b.contains("white_concrete") || b.contains("white_terracotta") || b.contains("snow")
    {
        "light_plaster_or_marble"
    } else if b.contains("deepslate") || b.contains("blackstone") || b.contains("basalt") || b.contains("obsidian") {
        "dark_slate_or_roof_tile"
    } else if b.contains("sandstone") || b.contains("terracotta") || b.contains("brick") || b.contains("mud") {
        "warm_masonry_or_terracotta"
    } else if b.contains("stone") || b.contains("andesite") || b.contains("tuff") || b.contains("cobble") || b.contains("granite") {
        "structural_stone_masonry"
    } else if b.contains("log") || b.contains("wood") || b.contains("plank") || b.contains("stair")
        || b.contains("slab") || b.contains("fence") || b.contains("trapdoor") || b.contains("door")
        || b.contains("sign") || b.contains("bookshelf") || b.contains("barrel") || b.contains("loom")
        || b.contains("lectern") || b.contains("bamboo") || b.contains("crimson") || b.contains("warped")
    {
        "timber_carpentry"
    } else if b.contains("water") {
        "water_feature"
    } else if b.contains("wool") || b.contains("carpet") || b.contains("banner") || b.contains("bed") {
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
    let ja: HashSet<String> = a.joints.iter().map(|(k, v)| format!("{}:{}", k, v)).collect();
    let jb: HashSet<String> = b.joints.iter().map(|(k, v)| format!("{}:{}", k, v)).collect();
    let j_dist = if ja.is_empty() && jb.is_empty() {
        0.0
    } else {
        1.0 - (ja.intersection(&jb).count() as f32 / ja.union(&jb).count().max(1) as f32)
    };
    let mg_diff = (if a.mount != b.mount { 0.5 } else { 0.0 })
        + (if a.gestalt_strategy != b.gestalt_strategy { 0.5 } else { 0.0 });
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

/// Select a maximally diverse One-to-Many reference cluster (`K = 2..=8`) from matched recipes
/// and automatically induce their `shared_invariants` (family grammar) and `variation_axes`
/// (freedom space), intentionally omitting raw voxel coordinates to prevent verbatim copy-paste!
pub fn study_detail_cluster(
    candidates: &[MicroDetailRecipe],
    target_count: usize,
    context_label: &str,
) -> (Vec<MicroDetailRecipe>, Value) {
    study_detail_cluster_with_seed(candidates, target_count, context_label, None)
}

/// Seeded variant of `study_detail_cluster` (v1.1.2):
/// When `seed_opt` is `Some(seed)`, rotates the MMR starting anchor across the top `min(12, len)`
/// relevant candidates instead of always locking onto `candidates[0]`, preventing deterministic
/// Layer-1 recall collapse across repeated same-prompt runs while staying 100% reproducible per seed!
pub fn study_detail_cluster_with_seed(
    candidates: &[MicroDetailRecipe],
    target_count: usize,
    context_label: &str,
    seed_opt: Option<u64>,
) -> (Vec<MicroDetailRecipe>, Value) {
    let k = target_count.clamp(2, 8).min(candidates.len());
    if candidates.is_empty() {
        return (
            Vec::new(),
            json!({
                "mode": "study_cluster",
                "paradigm": "one_to_many_invariant_induction",
                "context": context_label,
                "cluster_size": 0,
                "specimens": [],
                "tip": "No matching L2 recipes found; broaden `tree_path`, `style`, or `semantic_query` to retrieve a 3..6 specimen family cluster."
            }),
        );
    }

    // Greedy Max-Min Diversity (MMR) selection: pick starting seed anchor (rotated by `seed_opt`
    // within top-12 relevant candidates when provided), then iteratively maximize minimum dissimilarity!
    let mut selected: Vec<MicroDetailRecipe> = Vec::with_capacity(k);
    let mut used: Vec<bool> = vec![false; candidates.len()];
    let top_anchor_pool = candidates.len().min(12);
    let first_idx = match seed_opt {
        Some(s) if top_anchor_pool > 1 => (s as usize) % top_anchor_pool,
        _ => 0,
    };
    selected.push(candidates[first_idx].clone());
    used[first_idx] = true;

    // Limit candidate scan pool to top 64 relevant matches so relevance stays high while diversity is maximized
    let scan_pool = candidates.len().min(64);
    while selected.len() < k {
        let mut best_idx: Option<usize> = None;
        let mut best_score = -1.0f32;
        for i in 0..scan_pool {
            if used[i] {
                continue;
            }
            let min_dist = selected
                .iter()
                .map(|s| recipe_structural_dissimilarity(s, &candidates[i]))
                .fold(1.0f32, f32::min);
            // Slight relevance tie-breaker favoring earlier ranked items when dissimilarity ties
            let rel_bonus = 0.08 * (1.0 - (i as f32 / scan_pool.max(1) as f32));
            let combined = min_dist + rel_bonus;
            if combined > best_score {
                best_score = combined;
                best_idx = Some(i);
            }
        }
        if let Some(bi) = best_idx {
            used[bi] = true;
            selected.push(candidates[bi].clone());
        } else {
            break;
        }
    }

    // Compute mean pairwise structural diversity across chosen cluster
    let mut pair_sum = 0.0f32;
    let mut pair_cnt = 0usize;
    for i in 0..selected.len() {
        for j in (i + 1)..selected.len() {
            pair_sum += recipe_structural_dissimilarity(&selected[i], &selected[j]);
            pair_cnt += 1;
        }
    }
    let cluster_diversity = if pair_cnt > 0 {
        (pair_sum / pair_cnt as f32 * 1000.0).round() / 1000.0
    } else {
        0.0
    };

    // Induce Shared Invariants vs Variation Axes across the K specimens
    let n = selected.len() as f32;
    let mut role_freq: HashMap<String, usize> = HashMap::new();
    let mut joint_freq: HashMap<String, usize> = HashMap::new();
    let mut tag_freq: HashMap<String, usize> = HashMap::new();
    let mut style_freq: HashMap<String, usize> = HashMap::new();
    let mut mount_freq: HashMap<String, usize> = HashMap::new();
    let mut support_freq: HashMap<String, usize> = HashMap::new();
    let mut gestalt_set: BTreeSet<String> = BTreeSet::new();
    let mut sub_branches: BTreeSet<String> = BTreeSet::new();
    let mut high_rc_anchors: Vec<String> = Vec::new();

    let (mut w_min, mut w_max) = (i32::MAX, i32::MIN);
    let (mut h_min, mut h_max) = (i32::MAX, i32::MIN);
    let (mut d_min, mut d_max) = (i32::MAX, i32::MIN);
    let (mut hw_min, mut hw_max) = (f32::MAX, f32::MIN);

    // Common branch prefix
    let mut prefix_parts: Vec<String> = selected[0]
        .tree_path
        .split('/')
        .map(|s| s.to_string())
        .collect();
    for rec in &selected[1..] {
        let parts: Vec<&str> = rec.tree_path.split('/').collect();
        let mut keep = 0usize;
        while keep < prefix_parts.len() && keep < parts.len() && prefix_parts[keep] == parts[keep] {
            keep += 1;
        }
        prefix_parts.truncate(keep);
    }
    let common_branch_prefix = prefix_parts.join("/");

    let mut specimens_json: Vec<Value> = Vec::with_capacity(selected.len());
    for rec in &selected {
        let roles = recipe_material_roles(rec);
        for r in &roles {
            *role_freq.entry(r.clone()).or_insert(0) += 1;
        }
        for (k_j, v_j) in &rec.joints {
            *joint_freq.entry(format!("{}:{}", k_j, v_j)).or_insert(0) += 1;
        }
        for t in &rec.semantic_tags {
            *tag_freq.entry(t.clone()).or_insert(0) += 1;
        }
        for st in &rec.styles {
            *style_freq.entry(st.clone()).or_insert(0) += 1;
        }
        *mount_freq.entry(rec.mount.clone()).or_insert(0) += 1;
        if !rec.support_need.is_empty() {
            *support_freq.entry(rec.support_need.clone()).or_insert(0) += 1;
        }
        if !rec.gestalt_strategy.is_empty() {
            gestalt_set.insert(rec.gestalt_strategy.clone());
        }
        sub_branches.insert(rec.tree_path.clone());
        if rec.rc >= 0.70 {
            let anchor_desc = format!("{} (rc={:.2}, {})", rec.name_en, rec.rc, rec.tree_path);
            if high_rc_anchors.len() < 6 {
                high_rc_anchors.push(anchor_desc);
            }
        }
        w_min = w_min.min(rec.size[0]);
        w_max = w_max.max(rec.size[0]);
        h_min = h_min.min(rec.size[1]);
        h_max = h_max.max(rec.size[1]);
        d_min = d_min.min(rec.size[2]);
        d_max = d_max.max(rec.size[2]);
        let hw = (rec.size[1].max(1) as f32) / (rec.size[0].max(rec.size[2]).max(1) as f32);
        hw_min = hw_min.min(hw);
        hw_max = hw_max.max(hw);

        // Intentionally abstract summary — NO raw voxel array so agent learns principles instead of pasting!
        specimens_json.push(json!({
            "id": rec.id,
            "name_en": rec.name_en,
            "name_zh": rec.name_zh,
            "tree_path": rec.tree_path,
            "scale": rec.scale,
            "size": rec.size,
            "mount": rec.mount,
            "rc": (rec.rc * 100.0).round() / 100.0,
            "support_need": rec.support_need,
            "joints": rec.joints,
            "semantic_tags": rec.semantic_tags,
            "gestalt_strategy": rec.gestalt_strategy,
            "material_roles": roles.into_iter().collect::<Vec<_>>(),
            "description_zh": rec.description_zh
        }));
    }

    let split_common_vs_variant = |freq: &HashMap<String, usize>, thresh: f32| -> (Vec<String>, Vec<String>) {
        let mut common = Vec::new();
        let mut variant = Vec::new();
        let mut pairs: Vec<(&String, &usize)> = freq.iter().collect();
        pairs.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
        for (k_str, &cnt) in pairs {
            if (cnt as f32) / n >= thresh {
                common.push(k_str.clone());
            } else {
                variant.push(k_str.clone());
            }
        }
        (common, variant)
    };

    let (shared_roles, variant_roles) = split_common_vs_variant(&role_freq, 0.50);
    let (shared_joints, variant_joints) = split_common_vs_variant(&joint_freq, 0.50);
    let (shared_tags, variant_tags) = split_common_vs_variant(&tag_freq, 0.50);
    let (shared_styles, _) = split_common_vs_variant(&style_freq, 0.50);
    let (shared_mounts, variant_mounts) = split_common_vs_variant(&mount_freq, 0.50);
    let (shared_supports, _) = split_common_vs_variant(&support_freq, 0.50);

    let report = json!({
        "mode": "study_cluster",
        "paradigm": "one_to_many_invariant_induction",
        "context": context_label,
        "used_seed": seed_opt,
        "pool_matched": candidates.len(),
        "cluster_size": selected.len(),
        "cluster_diversity_score": cluster_diversity,
        "raw_voxels_omitted": true,
        "do_not_copy_protocol": "DO NOT paste or copy any single specimen verbatim! Learn the `shared_invariants` (family grammar: proportions, material roles, structural logic, identity anchors) and explore `variation_axes` (silhouettes, sub-forms, topology, accent materials) to synthesize a BRAND-NEW N+1th build tailored to the current site, scale, and neighboring buildings.",
        "shared_invariants": {
            "common_branch_prefix": common_branch_prefix,
            "shared_material_roles": shared_roles,
            "shared_structural_joints": shared_joints,
            "shared_semantic_tags": shared_tags,
            "consensus_styles": shared_styles,
            "consensus_mount": shared_mounts,
            "consensus_support_need": shared_supports,
            "high_rc_identity_anchors": high_rc_anchors,
            "proportion_envelope": {
                "width_range": [w_min, w_max],
                "height_range": [h_min, h_max],
                "depth_range": [d_min, d_max],
                "height_to_width_ratio_range": [
                    (hw_min * 100.0).round() / 100.0,
                    (hw_max * 100.0).round() / 100.0
                ]
            }
        },
        "variation_axes": {
            "distinct_sub_branches": sub_branches.into_iter().collect::<Vec<_>>(),
            "interchangeable_material_accents": variant_roles,
            "optional_joint_variants": variant_joints,
            "optional_semantic_roles": variant_tags,
            "mount_variants": variant_mounts,
            "composition_strategies_observed": gestalt_set.into_iter().collect::<Vec<_>>(),
            "composition_freedom_note": "Gestalt strategies (similarity/proximity/continuity/closure) are heuristics, NOT rigid bans — controlled random variation, asymmetric massing, and organic cross-combination are explicitly encouraged when serving site narrative."
        },
        "specimens": specimens_json
    });

    (selected, report)
}

// ============================================================================
// v1.1.2 Stochastic Prompt Chunk Perturbation ("词块拆解 + 冲突屏蔽 + 概率硬修饰 / 留白")
// Breaks LLM semantic mode collapse on identical/repeated prompts while strictly
// preserving 100% of original prompt intent & user-locked constraints.
// Default ON (`enabled: true, intensity: 0.45`); controllable via Artismix slider
// or per-call `perturb_prompt=false` / `intensity=0.0..1.0`.
// ============================================================================

static PERTURB_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn next_entropy_seed() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    let seq = PERTURB_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut x = nanos ^ seq.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptPerturbConfig {
    /// Global default switch (v1.1.2: default `true`; user/agent can disable when strict literal adherence is desired).
    pub enabled: bool,
    /// Continuous intensity slider in `0.0..=1.0` (default `0.45` = balanced).
    /// 0.0 = off, ~0.25 = subtle (1 mod, ~69% blank), ~0.45 = balanced (2 mods, ~56% blank), ~0.75 = bold (3 mods, ~36% blank).
    pub intensity: f32,
}

impl Default for PromptPerturbConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            intensity: 0.45,
        }
    }
}

impl PromptPerturbConfig {
    pub fn effective_leave_blank_prob(&self) -> f32 {
        if !self.enabled || self.intensity <= 0.001 {
            1.0
        } else {
            (0.85 - 0.65 * self.intensity.clamp(0.0, 1.0)).clamp(0.15, 0.90)
        }
    }

    pub fn effective_max_slots(&self) -> usize {
        let t = self.intensity.clamp(0.0, 1.0);
        if !self.enabled || t <= 0.001 {
            0
        } else if t < 0.35 {
            1
        } else if t < 0.68 {
            2
        } else if t < 0.90 {
            3
        } else {
            4
        }
    }

    /// Number of pure physical/geometric orthogonal coordinate axes sampled alongside chunk slots.
    /// Zero hardcoded style/era/motif words — only physical relief, compass orientation, 3D massing & season/light!
    pub fn effective_coord_count(&self) -> usize {
        let t = self.intensity.clamp(0.0, 1.0);
        if !self.enabled || t <= 0.001 {
            0
        } else if t < 0.35 {
            1
        } else if t < 0.68 {
            3
        } else {
            4
        }
    }

    pub fn intensity_label(&self) -> &'static str {
        let t = self.intensity.clamp(0.0, 1.0);
        if !self.enabled || t <= 0.001 {
            "off (关闭)"
        } else if t < 0.35 {
            "subtle (克制)"
        } else if t < 0.68 {
            "balanced (均衡)"
        } else if t < 0.90 {
            "bold (大胆)"
        } else {
            "wild (高探索)"
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "enabled": self.enabled,
            "intensity": (self.intensity.clamp(0.0, 1.0) * 100.0).round() / 100.0,
            "intensity_pct": (self.intensity.clamp(0.0, 1.0) * 100.0).round() as i32,
            "intensity_label": self.intensity_label(),
            "leave_blank_prob": (self.effective_leave_blank_prob() * 100.0).round() / 100.0,
            "max_slots": self.effective_max_slots(),
            "max_coords": self.effective_coord_count(),
            "mode": "open_llm_self_expansion_with_orthogonal_physical_coords"
        })
    }
}

#[derive(Clone, Copy)]
struct PhysicalCoordOpt {
    code: &'static str,
    zh: &'static str,
    en: &'static str,
}

const PHYS_RELIEF_OPTS: &[PhysicalCoordOpt] = &[
    PhysicalCoordOpt { code: "flat_ground", zh: "平坦开阔地面（0~2格微差，无陡崖无瀑布）", en: "flat open ground (0-2b relief, no cliffs or waterfalls)" },
    PhysicalCoordOpt { code: "gentle_terraces", zh: "缓坡微起伏阶地（3~8格温和坡度，无高崖跌瀑）", en: "gentle rolling terraces (3-8b slope, no cliff waterfall)" },
    PhysicalCoordOpt { code: "water_islet", zh: "环水孤洲/湖心半岛（建筑坐落水中岛礁或三面临水端头）", en: "water-surrounded islet or peninsula (anchored amid open water)" },
    PhysicalCoordOpt { code: "flat_water_channel", zh: "平缓水岸/平直微弯水巷（两岸平齐无山崖瀑布）", en: "level waterfront channel / twin flat banks (no mountain cliff)" },
    PhysicalCoordOpt { code: "steep_ridge_cliff", zh: "陡坡山脊/高崖峭壁（15~30+格显著高差）", en: "steep ridge or cliff face (15-30+b vertical drop)" },
    PhysicalCoordOpt { code: "sunken_basin", zh: "外高内低下沉盆地/台地凹谷（围合聚气地势）", en: "sunken stepped basin / terraced hollow (enclosed outer rim)" },
];

const PHYS_ORIENT_OPTS: &[PhysicalCoordOpt] = &[
    PhysicalCoordOpt { code: "south", zh: "主立面朝南（+Z，建筑主体偏北）", en: "primary facade facing South (+Z, massing North)" },
    PhysicalCoordOpt { code: "east", zh: "主立面朝东（+X，建筑主体偏西）", en: "primary facade facing East (+X, massing West)" },
    PhysicalCoordOpt { code: "west", zh: "主立面朝西（-X，建筑主体偏东）", en: "primary facade facing West (-X, massing East)" },
    PhysicalCoordOpt { code: "north", zh: "主立面朝北（-Z，建筑主体偏南）", en: "primary facade facing North (-Z, massing South)" },
    PhysicalCoordOpt { code: "diagonal_se", zh: "主轴东南 45° 斜向展开（破除正交网格）", en: "diagonal SE 45-deg primary axis (off-grid layout)" },
    PhysicalCoordOpt { code: "diagonal_sw", zh: "主轴西南 45° 斜向展开（破除正交网格）", en: "diagonal SW 45-deg primary axis (off-grid layout)" },
];

const PHYS_MASSING_OPTS: &[PhysicalCoordOpt] = &[
    PhysicalCoordOpt { code: "horizontal_courtyard", zh: "低矮宽广围合院落（内向中庭，高宽比 < 0.5）", en: "low wide enclosed courtyard massing (inward court, H/W < 0.5)" },
    PhysicalCoordOpt { code: "vertical_tower", zh: "纵深拔起的多层高耸主焦（垂直天际线，高宽比 > 1.1）", en: "tall vertical multi-tier focal massing (vertical skyline, H/W > 1.1)" },
    PhysicalCoordOpt { code: "linear_street", zh: "沿街/沿巷线性带状连排（紧凑界面与转角巷道）", en: "compact linear street / alley frontage with corner turn" },
    PhysicalCoordOpt { code: "asymmetric_cluster", zh: "高低错落非对称多体量折角组团（L/U 形主副翼）", en: "asymmetric stepped multi-wing L/U cluster" },
    PhysicalCoordOpt { code: "spanning_bridge_mass", zh: "跨通道/跨水架空串联式构筑（以跨体/连廊为主轴）", en: "spanning over-channel / elevated gallery-linked composition" },
    PhysicalCoordOpt { code: "radial_central_pavilion", zh: "中心辐射式多边形/十字开敞独栋焦点（四周通透）", en: "central radial polygonal / cruciform open focal massing" },
];

const PHYS_SEASON_OPTS: &[PhysicalCoordOpt] = &[
    PhysicalCoordOpt { code: "spring_morning", zh: "春日清晨（柔和晨光、新绿与浅色早花）", en: "spring morning (soft dawn light, fresh greenery & blossoms)" },
    PhysicalCoordOpt { code: "summer_noon", zh: "盛夏晴昼（高仰角明影、浓荫深绿高对比）", en: "summer bright noon (crisp high-sun shadows, deep lush foliage)" },
    PhysicalCoordOpt { code: "autumn_dusk", zh: "深秋黄昏（低角度暖金斜阳、红黄霜叶）", en: "autumn golden dusk (low warm sun, amber & crimson foliage)" },
    PhysicalCoordOpt { code: "winter_snow", zh: "初冬霁雪（冷白轻雪覆顶、室内暖灯冷暖对比）", en: "crisp winter snow (snow-dusted roofs & warm interior glow)" },
    PhysicalCoordOpt { code: "rainy_overcast", zh: "烟雨微阴（湿润深色石面青苔、水雾柔光）", en: "misty overcast rain (damp dark stone, moss & soft mist light)" },
    PhysicalCoordOpt { code: "twilight_lantern", zh: "暮色蓝调（蓝灰微暮天空、暖黄灯火主控焦点）", en: "blue-hour twilight (cool indigo sky, warm architectural glow)" },
];

/// Detect physical axes explicitly constrained by the user's original prompt so orthogonal
/// physical dice NEVER contradict locked constraints (e.g., never roll `steep_ridge_cliff` on a waterfront creek brief!).
fn detect_locked_physical_axes(prompt_lower: &str) -> (HashSet<&'static str>, bool) {
    let mut locked: HashSet<&'static str> = HashSet::new();

    // 1. Concrete landform / hydrology cues lock `relief_profile` (note: generic meta-word "地形" does NOT lock!)
    for kw in [
        "水乡", "弯溪", "临水", "河畔", "溪畔", "运河", "水巷", "孤岛", "湖心", "海滨", "海岸",
        "悬崖", "峭壁", "陡崖", "峡谷", "平地", "平原", "沙漠", "雪山", "梯田", "山坡", "盆地",
        "waterfront", "canal", "creek", "river", "island", "islet", "cliff", "canyon", "flat ground",
        "plain", "desert", "coastal", "hillside", "basin",
    ] {
        if prompt_lower.contains(kw) {
            locked.insert("relief_profile");
            break;
        }
    }

    // 2. Explicit compass facing locks `orientation_axis`
    for kw in [
        "坐北朝南", "坐南朝北", "坐西朝东", "坐东朝西", "朝东", "朝西", "朝北", "朝南",
        "面东", "面西", "面北", "面南", "斜向45", "facing south", "facing north",
        "facing east", "facing west", "diagonal axis",
    ] {
        if prompt_lower.contains(kw) {
            locked.insert("orientation_axis");
            break;
        }
    }

    // 3. Explicit massing topology locks `massing_silhouette`
    for kw in [
        "四合院", "围屋", "土楼", "l形", "l型", "u形", "回字", "八角", "十字形", "连排街",
        "高塔", "宝塔", "钟塔", "灯塔", "摩天", "courtyard house", "octagonal", "cruciform",
        "pagoda", "tower", "skyscraper", "rowhouse",
    ] {
        if prompt_lower.contains(kw) {
            locked.insert("massing_silhouette");
            break;
        }
    }
    // Low explicit story count excludes `vertical_tower` without locking other compatible silhouettes!
    let low_story_only = ["一层", "单层", "二层", "两层", "平房", "single-story", "one-story", "two-story", "2-story"]
        .iter()
        .any(|kw| prompt_lower.contains(kw));

    // 4. Explicit season / weather / time-of-day locks `season_light`
    for kw in [
        "春日", "暮春", "初春", "盛夏", "夏日", "深秋", "初秋", "秋意", "冬日", "初冬", "雪景", "残雪", "飘雪",
        "雨夜", "烟雨", "清晨", "黄昏", "傍晚", "夜景", "夜晚", "月夜",
        "spring", "summer", "autumn", "fall ", "winter", "snow", "rainy", "overcast", "morning", "dusk", "sunset", "night", "twilight",
    ] {
        if prompt_lower.contains(kw) {
            locked.insert("season_light");
            break;
        }
    }

    (locked, low_story_only)
}

fn sample_orthogonal_physical_coords(
    prompt: &str,
    max_coords: usize,
    is_cjk: bool,
    rng: &mut XorShift64,
) -> (Vec<Value>, Vec<&'static str>, String) {
    if max_coords == 0 {
        return (Vec::new(), Vec::new(), String::new());
    }
    let plower = prompt.to_lowercase();
    let (locked, low_story_only) = detect_locked_physical_axes(&plower);

    let all_axes: &[(&str, &str, &str, &[PhysicalCoordOpt])] = &[
        ("relief_profile", "地势地貌", "Terrain Relief", PHYS_RELIEF_OPTS),
        ("orientation_axis", "主轴朝向", "Orientation", PHYS_ORIENT_OPTS),
        ("massing_silhouette", "体量轮廓", "Massing Silhouette", PHYS_MASSING_OPTS),
        ("season_light", "时节光影", "Season & Light", PHYS_SEASON_OPTS),
    ];

    let mut unlocked: Vec<(&str, &str, &str, &[PhysicalCoordOpt])> = all_axes
        .iter()
        .copied()
        .filter(|(k, _, _, _)| !locked.contains(k))
        .collect();

    // Fisher-Yates shuffle unlocked physical axes so lower intensities sample different subsets per seed
    for i in (1..unlocked.len()).rev() {
        let j = (rng.next_u64() as usize) % (i + 1);
        unlocked.swap(i, j);
    }

    let mut picked_json: Vec<Value> = Vec::new();
    let mut summary_parts: Vec<String> = Vec::new();

    for (axis_key, lbl_zh, lbl_en, opts) in unlocked.into_iter().take(max_coords) {
        let filtered: Vec<PhysicalCoordOpt> = opts
            .iter()
            .copied()
            .filter(|o| !(axis_key == "massing_silhouette" && low_story_only && o.code == "vertical_tower"))
            .collect();
        if filtered.is_empty() {
            continue;
        }
        let chosen = filtered[(rng.next_u64() as usize) % filtered.len()];
        if is_cjk {
            summary_parts.push(format!("{}={}", lbl_zh, chosen.zh));
        } else {
            summary_parts.push(format!("{}={}", lbl_en, chosen.en));
        }
        picked_json.push(json!({
            "axis": axis_key,
            "axis_label_zh": lbl_zh,
            "axis_label_en": lbl_en,
            "code": chosen.code,
            "value_zh": chosen.zh,
            "value_en": chosen.en
        }));
    }

    let mut locked_sorted: Vec<&'static str> = locked.into_iter().collect();
    locked_sorted.sort_unstable();
    let summary = summary_parts.join(if is_cjk { "；" } else { "; " });
    (picked_json, locked_sorted, summary)
}

struct XorShift64(u64);
impl XorShift64 {
    fn new(seed: u64) -> Self {
        Self(if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed })
    }
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u64 << 24) as f32)
    }
}

/// Split a ZH/EN prompt into semantic chunks while keeping exact separators for lossless reconstruction.
fn split_prompt_chunks(prompt: &str) -> Vec<(String, String)> {
    // Returns Vec<(chunk_text, trailing_separator)>
    let mut out: Vec<(String, String)> = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = prompt.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if matches!(ch, '，' | ',' | '、' | '；' | ';' | '+' | '＋' | '。' | '\n') {
            let mut sep = ch.to_string();
            i += 1;
            while i < chars.len() && chars[i] == ' ' {
                sep.push(' ');
                i += 1;
            }
            if !cur.trim().is_empty() {
                out.push((cur.trim().to_string(), sep));
                cur.clear();
            } else if let Some(last) = out.last_mut() {
                last.1.push_str(&sep);
            }
            continue;
        }
        // Split on light Chinese conjunctions ("与"/"和"/"配"/"带") once current chunk has >= 3 chars
        if matches!(ch, '与' | '和' | '配' | '带') && cur.chars().count() >= 3 {
            out.push((cur.trim().to_string(), ch.to_string()));
            cur.clear();
            i += 1;
            continue;
        }
        // Split on English conjunctions (" and " / " with ") once current chunk has >= 6 chars
        if ch == ' ' && cur.chars().count() >= 6 {
            let rem: String = chars[i..chars.len().min(i + 7)].iter().collect();
            let rem_low = rem.to_lowercase();
            if rem_low.starts_with(" and ") {
                out.push((cur.trim().to_string(), " and ".to_string()));
                cur.clear();
                i += 5;
                continue;
            }
            if rem_low.starts_with(" with ") {
                out.push((cur.trim().to_string(), " with ".to_string()));
                cur.clear();
                i += 6;
                continue;
            }
        }
        cur.push(ch);
        i += 1;
    }
    if !cur.trim().is_empty() {
        out.push((cur.trim().to_string(), String::new()));
    }
    if out.is_empty() && !prompt.trim().is_empty() {
        out.push((prompt.trim().to_string(), String::new()));
    }
    out
}

/// Core v1.1.2 Zero-Word-Pool Stochastic Prompt Chunk Slot Masking Engine.
/// Splits the original prompt into lossless semantic chunks and probabilistically opens
/// 0..=max_slots `before` / `after` open expansion slots (leaving remaining chunks untouched / blank!).
/// ZERO hardcoded modifier word pools are used — the LLM itself freely invents context-fitting,
/// non-contradictory architectural modifiers at active slots while preserving 100% of original prompt intent.
pub fn perturb_prompt_chunks(
    prompt: &str,
    cfg: &PromptPerturbConfig,
    seed_opt: Option<u64>,
    leave_blank_override: Option<f32>,
    max_slots_override: Option<usize>,
) -> Value {
    let trimmed = prompt.trim();
    let used_seed = seed_opt.unwrap_or_else(next_entropy_seed);
    let eff_blank = leave_blank_override
        .map(|v| v.clamp(0.0, 1.0))
        .unwrap_or_else(|| cfg.effective_leave_blank_prob());
    let eff_max = max_slots_override
        .map(|v| v.min(6))
        .unwrap_or_else(|| cfg.effective_max_slots());
    let eff_coords = if !cfg.enabled || eff_max == 0 || eff_blank >= 0.999 {
        0
    } else {
        cfg.effective_coord_count()
    };

    if trimmed.is_empty() || !cfg.enabled || eff_max == 0 || eff_blank >= 0.999 {
        return json!({
            "enabled": cfg.enabled,
            "mode": "open_llm_self_expansion_with_orthogonal_physical_coords",
            "perturbation_applied": false,
            "intensity": (cfg.intensity.clamp(0.0, 1.0) * 100.0).round() / 100.0,
            "intensity_pct": (cfg.intensity.clamp(0.0, 1.0) * 100.0).round() as i32,
            "intensity_label": cfg.intensity_label(),
            "leave_blank_prob": (eff_blank * 100.0).round() / 100.0,
            "max_slots": eff_max,
            "max_coords": 0,
            "active_slot_count": 0,
            "used_seed": used_seed,
            "original_prompt": trimmed,
            "slot_template": trimmed,
            "chunks": [],
            "orthogonal_coords": [],
            "locked_physical_axes": [],
            "physical_coord_summary": "",
            "note": if !cfg.enabled || eff_max == 0 {
                "Prompt chunk perturbation is disabled (literal prompt preserved verbatim)."
            } else {
                "Empty prompt or leave_blank_prob=1.0; original prompt preserved verbatim."
            }
        });
    }

    let is_cjk = trimmed.chars().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c));
    let raw_chunks = split_prompt_chunks(trimmed);
    let n_chunks = raw_chunks.len();
    let mut rng = XorShift64::new(used_seed);

    // Build all candidate (chunk_idx, is_after) sites and Fisher-Yates shuffle with `used_seed`
    let mut sites: Vec<(usize, bool)> = Vec::with_capacity(n_chunks * 2);
    for idx in 0..n_chunks {
        sites.push((idx, false)); // before chunk
        sites.push((idx, true));  // after chunk
    }
    for i in (1..sites.len()).rev() {
        let j = (rng.next_u64() as usize) % (i + 1);
        sites.swap(i, j);
    }

    // Roll probabilistic leave-blank vs open expansion slot per site
    // When >= 2 chunks exist, cap at 1 active slot per chunk first so expansions spread cleanly across chunks
    let mut before_open = vec![false; n_chunks];
    let mut after_open = vec![false; n_chunks];
    let mut active_count = 0usize;

    for &(cidx, is_after) in &sites {
        if active_count >= eff_max {
            break;
        }
        if n_chunks >= 2 && (before_open[cidx] || after_open[cidx]) {
            continue;
        }
        if rng.next_f32() < eff_blank {
            continue; // Deliberately left blank!
        }
        if is_after {
            after_open[cidx] = true;
        } else {
            before_open[cidx] = true;
        }
        active_count += 1;
    }

    // If intensity >= 0.40 (balanced or higher) and caller did not override leave_blank_prob,
    // guarantee at least 1 open slot when all dice rolled blank so moderate+ runs reliably diversify.
    if active_count == 0 && leave_blank_override.is_none() && cfg.intensity >= 0.40 && !sites.is_empty() {
        let (cidx, is_after) = sites[0];
        if is_after {
            after_open[cidx] = true;
        } else {
            before_open[cidx] = true;
        }
        active_count = 1;
    }

    let before_tok = if is_cjk { "【+自拟前修饰】" } else { "[+expand before] " };
    let after_tok = if is_cjk { "【+自拟后修饰】" } else { " [+expand after]" };

    let mut slot_template = String::new();
    let mut chunk_reports: Vec<Value> = Vec::with_capacity(n_chunks);
    let mut blank_chunks = 0usize;

    for (idx, (ctext, sep)) in raw_chunks.iter().enumerate() {
        let b = before_open[idx];
        let a = after_open[idx];
        if !b && !a {
            blank_chunks += 1;
        }
        let action = match (b, a) {
            (false, false) => "leave_blank",
            (true, false) => "expand_before",
            (false, true) => "expand_after",
            (true, true) => "expand_both",
        };

        let mut piece = String::new();
        if b {
            piece.push_str(before_tok);
        }
        piece.push_str(ctext);
        if a {
            piece.push_str(after_tok);
        }

        chunk_reports.push(json!({
            "index": idx,
            "original_chunk": ctext,
            "before_slot": if b { "expand" } else { "leave_blank" },
            "after_slot": if a { "expand" } else { "leave_blank" },
            "action": action,
            "template_chunk": piece
        }));

        slot_template.push_str(&piece);
        slot_template.push_str(sep);
    }

    let (orthogonal_coords, locked_phys, phys_summary) =
        sample_orthogonal_physical_coords(trimmed, eff_coords, is_cjk, &mut rng);

    json!({
        "enabled": true,
        "mode": "open_llm_self_expansion_with_orthogonal_physical_coords",
        "perturbation_applied": active_count > 0 || !orthogonal_coords.is_empty(),
        "intensity": (cfg.intensity.clamp(0.0, 1.0) * 100.0).round() / 100.0,
        "intensity_pct": (cfg.intensity.clamp(0.0, 1.0) * 100.0).round() as i32,
        "intensity_label": cfg.intensity_label(),
        "leave_blank_prob": (eff_blank * 100.0).round() / 100.0,
        "max_slots": eff_max,
        "max_coords": eff_coords,
        "total_chunks": n_chunks,
        "active_slot_count": active_count,
        "leave_blank_chunk_count": blank_chunks,
        "used_seed": used_seed,
        "original_prompt": trimmed,
        "slot_template": slot_template,
        "chunks": chunk_reports,
        "orthogonal_coords": orthogonal_coords,
        "locked_physical_axes": locked_phys,
        "physical_coord_summary": phys_summary,
        "model_expansion_protocol": "ZERO hardcoded architectural style/era/motif vocabulary is used! (1) YOU (the model) freely invent 1 concise, physically buildable, non-contradictory modifier for each active `expand_before` / `expand_after` slot (`【+自拟前修饰】`/`【+自拟后修饰】`) and leave every `leave_blank` chunk untouched; (2) HONOR the rolled pure physical/geometric `orthogonal_coords` (relief, compass orientation, 3D massing silhouette, season/light — automatically excluding any axis already locked by the user) to genuinely break default cliff+waterfall+south-facing comfort-zone layouts while preserving 100% of the user's original intent!"
    })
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
        let tmp_mods = std::env::temp_dir().join("ouranos_test_md_mods");
        let tmp_lib = std::env::temp_dir().join("ouranos_test_md_lib");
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
        assert!(branches.len() >= 14, "Expected >=14 top branches, got {:?}", branches);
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
        assert_eq!(micro_lamps["details"][0]["id"], "victorian_streetlamp_micro");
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
            &rec.id,
            &rec.name_zh,
            &rec.voxels,
            rec.size,
            rec.anchor,
            &[(10, 64, 10, 0)],
            &opts,
        )
        .unwrap();
        assert_eq!(rep.blocks_placed, rec.voxels.len());
        // Verify remapped dark_oak_fence_gate was placed!
        let has_dark_oak = (8..=12).any(|x| {
            (64..=70).any(|y| {
                (8..=12).any(|z| world.palette.vis(world.get_id(x, y, z)).base_name == "dark_oak_fence_gate")
            })
        });
        assert!(has_dark_oak, "Expected wood:spruce -> dark_oak remap to produce dark_oak_fence_gate");

        // 4. Reverse slot-assembly & constrained discovery using Level-1 tree
        let mods = ModRegistry::init(assets.clone(), tmp_mods.clone());
        let aff = get_or_build_index(&mods, &assets, &tmp_lib);
        let (assembled, _) = assemble_detail_candidates(&aff, "victorian copper streetlamp", "standard", None, &[], 4, 42, None, None);
        assert!(assembled.len() >= 3, "Expected >=3 assembled streetlamp candidates, got {}", assembled.len());

        let discovered = discover_constrained_combos(&aff, "vertical_stack", Some("stone"), 4, 7, None);
        assert!(discovered.len() >= 3, "Expected >=3 constrained combos, got {}", discovered.len());

        // 5. Contact sheet PNG renders cleanly
        let (png, legend) = render_details_contact_sheet(&assembled[..4.min(assembled.len())], &assets, Some(&mods), &HashMap::new()).unwrap();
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
        let tmp_mods = std::env::temp_dir().join("ouranos_test_v107_md_mods");
        let tmp_lib = std::env::temp_dir().join("ouranos_test_v107_md_lib");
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
        let (hang_assembled, _) = assemble_detail_candidates(&aff, "hanging chandelier", "micro", None, &[], 6, 99, None, None);
        for rec in &hang_assembled {
            for v in &rec.voxels {
                assert!(!block_has_gravity(&v.block), "Gravity block '{}' forbidden in hanging chandelier", v.block);
            }
        }

        // Item 4: MC 1.20.1 compatibility in assemble_detail & discover_combos!
        let (v120_assembled, _) = assemble_detail_candidates(&aff, "industrial balustrade", "standard", None, &[], 6, 7, Some(McVersion::V1_20_1), None);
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
            let (cands, meta) = assemble_detail_candidates(&aff, q, "micro", None, &[], 2, 11, None, None);
            assert_eq!(meta["archetype"], expected_arch, "Query '{}' mapped to wrong archetype", q);
            assert!(!cands.is_empty());
        }
        let (_, grand_meta) = assemble_detail_candidates(&aff, "cathedral gothic arch", "grand", None, &[], 2, 5, None, Some([7, 9, 3]));
        assert!(
            grand_meta.get("subvoxel_handoff").is_some(),
            "Expected executable subvoxel_handoff for grand/>4-block assembly"
        );
        assert_eq!(grand_meta["subvoxel_handoff"]["recommended_eval_sculpt"]["arguments"]["subvoxel_scale"], 2);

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
            &pendant.id,
            &pendant.name_zh,
            &pendant.voxels,
            pendant.size,
            pendant.anchor,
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
        assert_eq!(ceil_rep.bounds.unwrap()[4], 67, "Expected ceiling pendant top to snap flush below y=68");

        // Wall mount: sconce detects North wall at z=10 and snaps flush at z=11!
        let sconce = builtin_detail_recipes()
            .into_iter()
            .find(|r| r.id == "wall_grindstone_sconce")
            .unwrap();
        assert_eq!(sconce.mount, "wall");
        let (wall_rep, _) = place_detail_voxels(
            &mut world,
            &sconce.id,
            &sconce.name_zh,
            &sconce.voxels,
            sconce.size,
            sconce.anchor,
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
        assert_eq!(wall_rep.bounds.unwrap()[2], 11, "Expected wall sconce to snap flush to North wall z=10 at z=11");

        // Remap fallback report: remapping spruce -> quartz triggers canonical fallback on missing quartz_fence_gate!
        let lamp = builtin_detail_recipes()
            .into_iter()
            .find(|r| r.id == "classic_iron_streetlamp")
            .unwrap();
        let mut bad_remap = HashMap::new();
        bad_remap.insert("wood:spruce".to_string(), "quartz".to_string());
        let (fb_rep, _) = place_detail_voxels(
            &mut world,
            &lamp.id,
            &lamp.name_zh,
            &lamp.voxels,
            lamp.size,
            lamp.anchor,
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
        let tmp_lib = std::env::temp_dir().join("ouranos_test_v108_md_lib");
        let _ = std::fs::remove_dir_all(&tmp_lib);
        let _ = std::fs::create_dir_all(&tmp_lib);

        let all = all_detail_recipes_with_assets(Some(&assets), &tmp_lib);
        assert!(all.len() >= 295, "Expected >=295 total recipes, got {}", all.len());

        // 1. Zero duplicate IDs, zero thin (<3) leaves, zero gravity blocks, all leaves persistent=true, zero unlabelled paths!
        let mut ids = HashSet::new();
        let mut leaf_counts: HashMap<String, usize> = HashMap::new();
        let mut grand_count = 0usize;
        let mut ceiling_count = 0usize;
        let mut wall_count = 0usize;
        for r in &all {
            assert!(ids.insert(r.id.clone()), "Duplicate recipe id '{}'", r.id);
            *leaf_counts.entry(r.tree_path.clone()).or_insert(0) += 1;
            if r.scale == "grand" { grand_count += 1; }
            if r.mount == "ceiling" { ceiling_count += 1; }
            if r.mount == "wall" { wall_count += 1; }
            assert_ne!(detail_taxonomy_label(&r.tree_path).0, "微结构分类", "Unlabelled detail tree_path '{}'", r.tree_path);
            for v in &r.voxels {
                let base = v.block.split('[').next().unwrap_or(&v.block).strip_prefix("minecraft:").unwrap_or(&v.block);
                assert!(!matches!(base, "sand" | "red_sand" | "gravel" | "pointed_dripstone"), "Gravity block '{}' in '{}'", base, r.id);
                if base.ends_with("_leaves") {
                    assert!(v.block.contains("persistent=true"), "Leaf without persistent=true in '{}': {}", r.id, v.block);
                }
            }
        }
        for (leaf, cnt) in &leaf_counts {
            assert!(*cnt >= 3, "Thin leaf '{}' has only {} recipes!", leaf, cnt);
        }
        assert!(grand_count >= 60, "Expected >=60 grand recipes, got {}", grand_count);
        assert!(ceiling_count >= 12, "Expected >=12 ceiling recipes, got {}", ceiling_count);
        assert!(wall_count >= 50, "Expected >=50 wall recipes, got {}", wall_count);

        // 2. Legacy alias redirection + 3-level TOC + offset pagination + copper oxidation remap safety!
        let aliased = search_detail_tree_over(&all, &DetailSearchParams {
            tree_path: Some("facade_arch/eave_dougong".into()),
            ..Default::default()
        });
        assert_eq!(aliased["resolved_path"], "east_asian_arch/chinese/dougong");
        assert!(aliased["total_matched"].as_u64().unwrap_or(0) >= 6);

        let p1 = search_detail_tree_over(&all, &DetailSearchParams { limit: 5, offset: 0, ..Default::default() });
        let p2 = search_detail_tree_over(&all, &DetailSearchParams { limit: 5, offset: 5, ..Default::default() });
        assert_ne!(p1["details"][0]["id"], p2["details"][0]["id"]);

        let mut cop_remap = HashMap::new();
        cop_remap.insert("copper:copper".to_string(), "oxidized".to_string());
        assert_eq!(apply_palette_remap("cut_copper_slab[type=bottom]", &cop_remap), "minecraft:oxidized_cut_copper_slab[type=bottom]");
        assert_eq!(apply_palette_remap("copper_ore", &cop_remap), "copper_ore");
        assert_eq!(apply_palette_remap("copper_torch", &cop_remap), "copper_torch");

        // 3. Mount-aware contact sheet renders wall + ceiling + floor recipes cleanly
        let sample: Vec<MicroDetailRecipe> = ["imperial_grand_dougong_cluster", "cn_imperial_tassel_palace_lantern_ceiling", "grand_classic_steam_locomotive"]
            .iter()
            .filter_map(|id| all.iter().find(|r| r.id == *id).cloned())
            .collect();
        assert_eq!(sample.len(), 3);
        let (png, legend) = render_details_contact_sheet(&sample, &assets, None, &HashMap::new()).unwrap();
        assert!(png.len() > 2000 && &png[0..4] == b"\x89PNG");
        assert_eq!(legend.len(), 3);

        let _ = std::fs::remove_dir_all(&tmp_lib);
    }

    #[test]
    fn test_v111_l2_study_cluster_one_to_many_omits_voxels_and_induces_invariants() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let assets = root.join("assets");
        let tmp_lib = std::env::temp_dir().join("ouranos_test_study_cluster_lib");
        let _ = std::fs::create_dir_all(&tmp_lib);
        let all = all_detail_recipes_with_assets(Some(&assets), &tmp_lib);
        let ea_pool: Vec<MicroDetailRecipe> = all
            .iter()
            .filter(|r| r.tree_path.starts_with("east_asian_arch/"))
            .cloned()
            .collect();
        assert!(ea_pool.len() >= 10, "Need rich East Asian pool for 1-to-many cluster study");

        let (chosen, rep) = study_detail_cluster(&ea_pool, 5, "east_asian_arch");
        assert_eq!(chosen.len(), 5);
        assert_eq!(rep["paradigm"], "one_to_many_invariant_induction");
        assert_eq!(rep["raw_voxels_omitted"], true);
        assert!(rep["cluster_diversity_score"].as_f64().unwrap_or(0.0) > 0.20);
        assert!(rep["do_not_copy_protocol"].as_str().unwrap_or("").contains("DO NOT"));
        assert!(rep["shared_invariants"]["common_branch_prefix"].as_str().unwrap_or("").starts_with("east_asian_arch"));
        assert!(!rep["variation_axes"]["distinct_sub_branches"].as_array().unwrap().is_empty());

        let specs = rep["specimens"].as_array().unwrap();
        assert_eq!(specs.len(), 5);
        for s in specs {
            assert!(s.get("voxels").is_none(), "study_cluster must NOT leak raw voxels for copy-paste!");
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
        assert_eq!(r1, r2, "Identical seed must produce deterministic slot template + orthogonal coords");
        assert_eq!(r1["mode"], "open_llm_self_expansion_with_orthogonal_physical_coords");
        assert_eq!(r1["perturbation_applied"], true);
        let tpl = r1["slot_template"].as_str().unwrap();
        // Original chunks preserved 100% verbatim!
        assert!(tpl.contains("江南水乡") && tpl.contains("临水二层茶楼") && tpl.contains("青石小拱桥"));
        // Only open slot markers added, never hardcoded style words!
        let stripped = tpl.replace("【+自拟前修饰】", "").replace("【+自拟后修饰】", "");
        assert_eq!(stripped, zh_prompt, "Removing open slot markers must reconstruct original prompt 100% losslessly!");
        // Waterfront detailed prompt must lock `relief_profile` and NEVER roll `vertical_tower` for a 2-story teahouse!
        let locked_zh: Vec<&str> = r1["locked_physical_axes"].as_array().unwrap().iter().filter_map(|v| v.as_str()).collect();
        assert!(locked_zh.contains(&"relief_profile"), "Waterfront prompt must lock relief_profile, got {:?}", locked_zh);
        for s in 1..=30u64 {
            let rr = perturb_prompt_chunks(zh_prompt, &PromptPerturbConfig { enabled: true, intensity: 0.90 }, Some(s), None, None);
            for c in rr["orthogonal_coords"].as_array().unwrap() {
                assert_ne!(c["axis"], "relief_profile", "Must never override user-locked waterfront relief!");
                assert_ne!(c["code"], "vertical_tower", "Must never roll vertical_tower for explicit 2-story teahouse!");
            }
        }

        // 2b. Open Chinese prompt unlocks ALL 4 physical axes (meta-word '地形' must NOT lock relief_profile!)
        let open_prompt = "建造一座 96×96 的中式传统建筑及其周边环境，风格、朝代、地形、布局与色彩完全由你决定。";
        let mut reliefs = HashSet::new();
        let mut orients = HashSet::new();
        let mut seasons = HashSet::new();
        for s in 1..=25u64 {
            let ro = perturb_prompt_chunks(open_prompt, &def, Some(s), None, None);
            assert!(ro["locked_physical_axes"].as_array().unwrap().is_empty(), "Open prompt must have 0 locked physical axes!");
            assert_eq!(ro["orthogonal_coords"].as_array().unwrap().len(), 3, "Balanced 45% must roll 3 physical coords on open prompt!");
            for c in ro["orthogonal_coords"].as_array().unwrap() {
                let code = c["code"].as_str().unwrap().to_string();
                match c["axis"].as_str().unwrap() {
                    "relief_profile" => { reliefs.insert(code); }
                    "orientation_axis" => { orients.insert(code); }
                    "season_light" => { seasons.insert(code); }
                    _ => {}
                }
            }
        }
        assert!(reliefs.len() >= 4, "Open prompt must diversify terrain reliefs across seeds (breaking cliff+waterfall collapse!), got {:?}", reliefs);
        assert!(orients.len() >= 4, "Open prompt must diversify compass orientations, got {:?}", orients);
        assert!(seasons.len() >= 4, "Open prompt must diversify seasons/lighting, got {:?}", seasons);

        // 3. Multi-seed divergence across 20 runs
        let mut unique_tpls = HashSet::new();
        for s in 1..=20u64 {
            let r = perturb_prompt_chunks(zh_prompt, &def, Some(s), None, None);
            unique_tpls.insert(r["slot_template"].as_str().unwrap().to_string());
        }
        assert!(unique_tpls.len() >= 4, "Expected diverse slot masks across seeds, got {:?}", unique_tpls);

        // 4. EN lossless chunking & open markers
        let en_prompt = "Gothic stone library, arched bell tower and mossy cloister";
        let ren = perturb_prompt_chunks(en_prompt, &PromptPerturbConfig { enabled: true, intensity: 0.75 }, Some(42), Some(0.0), Some(3));
        assert_eq!(ren["active_slot_count"], 3);
        let en_stripped = ren["slot_template"]
            .as_str()
            .unwrap()
            .replace("[+expand before] ", "")
            .replace(" [+expand after]", "");
        assert_eq!(en_stripped, en_prompt);

        // 5. Disabled / 0% intensity / leave_blank=1.0 preserve literal prompt verbatim & roll 0 physical coords
        let off = perturb_prompt_chunks(zh_prompt, &PromptPerturbConfig { enabled: false, intensity: 0.45 }, Some(123), None, None);
        assert_eq!(off["perturbation_applied"], false);
        assert_eq!(off["slot_template"], zh_prompt);
        assert!(off["orthogonal_coords"].as_array().unwrap().is_empty());
        let zero = perturb_prompt_chunks(zh_prompt, &PromptPerturbConfig { enabled: true, intensity: 0.0 }, Some(123), None, None);
        assert_eq!(zero["perturbation_applied"], false);
        assert_eq!(zero["slot_template"], zh_prompt);
        assert!(zero["orthogonal_coords"].as_array().unwrap().is_empty());
        let all_blank = perturb_prompt_chunks(zh_prompt, &def, Some(123), Some(1.0), None);
        assert_eq!(all_blank["perturbation_applied"], false);
        assert_eq!(all_blank["slot_template"], zh_prompt);
        assert!(all_blank["orthogonal_coords"].as_array().unwrap().is_empty());

        // 6. Seeded study_detail_cluster rotates starting anchor across seeds
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let assets = root.join("assets");
        let tmp_lib = std::env::temp_dir().join("ouranos_test_v112_seeded_cluster");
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
        assert_ne!(c_a[0].id, c_b[0].id, "Different seeds must rotate MMR starting specimen!");
        let _ = std::fs::remove_dir_all(&tmp_lib);
    }
}
