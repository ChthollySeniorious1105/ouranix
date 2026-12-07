use super::*;

pub(super) fn hero_specs() -> Vec<HeroSpec> {
    vec![
        // --- SCULPTED & MECHANICAL HEROES ---
        HeroSpec {
            id: "grindstone",
            name_zh: "砂轮",
            metaphors: &[
                (
                    "by_role/structural/corbel_bracket",
                    "corbel_bracket",
                    "檐下牛腿 / 路灯悬臂托架",
                    "corbel_lamp_bracket",
                    "micro|standard",
                    "1x1..2x2",
                ),
                (
                    "by_role/mechanical_industrial/wheel_pulley",
                    "wheel_pulley",
                    "手推车轮 / 井台滑轮 / 炮架轮",
                    "cart_wheel_pulley",
                    "micro",
                    "1x1",
                ),
                (
                    "by_role/structural/arch_trim",
                    "arch_trim",
                    "壁挂环扣 / 拱券悬托",
                    "hanging_bracket",
                    "micro",
                    "1x1",
                ),
            ],
            face_tips: &[],
            extra_tags: &[
                "wheel",
                "pulley",
                "corbel",
                "bracket",
                "cannon",
                "streetlamp",
                "车轮",
                "滑轮",
                "牛腿",
                "托架",
            ],
        },
        HeroSpec {
            id: "anvil",
            name_zh: "铁砧",
            metaphors: &[
                (
                    "by_role/structural/column_base",
                    "column_base",
                    "重型金属柱础 / 柱头",
                    "heavy_column_base",
                    "micro",
                    "1x1",
                ),
                (
                    "by_role/structural/chimney_cap",
                    "chimney_cap",
                    "铸铁烟囱帽",
                    "cast_iron_chimney_cap",
                    "micro",
                    "1x1",
                ),
                (
                    "by_role/mechanical_industrial/pipe_rod",
                    "pipe_flange",
                    "蒸汽管道法兰接头 / 船锚锚头",
                    "pipe_flange_anchor",
                    "micro|standard",
                    "1x1",
                ),
            ],
            face_tips: &[],
            extra_tags: &[
                "pedestal",
                "column_base",
                "chimney",
                "flange",
                "anchor",
                "柱础",
                "烟囱帽",
                "法兰",
            ],
        },
        HeroSpec {
            id: "hopper",
            name_zh: "漏斗",
            metaphors: &[
                (
                    "by_role/structural/column_base",
                    "column_capital",
                    "倒锥金属柱头 / 吊灯伞罩",
                    "tapered_capital_lampshade",
                    "micro|standard",
                    "1x1",
                ),
                (
                    "by_role/structural/chimney_cap",
                    "chimney_cap",
                    "屋顶排烟漏斗 / 排水落水斗",
                    "chimney_gutter_hopper",
                    "micro|standard",
                    "1x1",
                ),
                (
                    "by_role/furniture_prop/container_basin",
                    "sink_basin",
                    "工业金属洗手槽 / 咖啡机漏斗",
                    "metal_sink_funnel",
                    "micro",
                    "1x1",
                ),
                (
                    "by_role/mechanical_industrial/pipe_rod",
                    "pipe_reducer",
                    "管道变径弯头 / 排气管",
                    "pipe_elbow_exhaust",
                    "micro|standard",
                    "1x1",
                ),
            ],
            face_tips: &[],
            extra_tags: &[
                "funnel",
                "chimney",
                "gutter",
                "sink",
                "pipe",
                "排水管",
                "烟囱",
                "洗手台",
                "灯罩",
            ],
        },
        HeroSpec {
            id: "cauldron",
            name_zh: "炼药锅",
            metaphors: &[
                (
                    "by_role/furniture_prop/container_basin",
                    "basin_sink",
                    "石质/铸铁洗手池 / 鸟浴盆 / 垃圾桶",
                    "sink_birdbath_basin",
                    "micro",
                    "1x1",
                ),
                (
                    "by_role/lighting_heat/hearth_glow",
                    "brazier_bowl",
                    "铁制火盆炉体",
                    "iron_brazier",
                    "micro|standard",
                    "1x1",
                ),
                (
                    "by_role/furniture_prop/container_basin",
                    "planter_pot",
                    "铸铁大型花盆底座",
                    "iron_planter",
                    "micro",
                    "1x1",
                ),
            ],
            face_tips: &[],
            extra_tags: &[
                "sink",
                "toilet",
                "basin",
                "brazier",
                "planter",
                "水池",
                "洗手台",
                "火盆",
                "花盆",
            ],
        },
        HeroSpec {
            id: "bell",
            name_zh: "钟",
            metaphors: &[
                (
                    "by_role/lighting_heat/hanging_lamp",
                    "brass_lamp_bell",
                    "黄铜吊灯罩 / 寺庙檐铃",
                    "brass_pendant_eave_bell",
                    "micro|standard",
                    "1x1",
                ),
                (
                    "by_role/structural/corbel_bracket",
                    "gilded_bracket",
                    "金色屋檐吊饰",
                    "gilded_eave_accent",
                    "micro",
                    "1x1",
                ),
            ],
            face_tips: &[],
            extra_tags: &[
                "brass",
                "gold",
                "bell",
                "chandelier",
                "eave",
                "黄铜",
                "檐铃",
                "吊灯",
            ],
        },
        HeroSpec {
            id: "lectern",
            name_zh: "讲台",
            metaphors: &[
                (
                    "by_role/furniture_prop/reading_desk",
                    "reading_stand",
                    "书案 / 演讲台 / 乐谱架 / 菜单牌",
                    "reading_desk_music_stand",
                    "micro",
                    "1x1",
                ),
                (
                    "by_role/furniture_prop/seat_surface",
                    "ornate_chair_arm",
                    "雕花木桌腿 / 扶手雕栏",
                    "ornate_table_leg",
                    "micro|standard",
                    "1x1",
                ),
                (
                    "by_role/structural/railing_grille",
                    "balustrade_rail",
                    "古典木栏杆立柱",
                    "wood_baluster",
                    "micro|standard",
                    "1x1",
                ),
            ],
            face_tips: &[],
            extra_tags: &[
                "desk",
                "music_stand",
                "baluster",
                "table_leg",
                "讲台",
                "书案",
                "栏杆",
                "桌腿",
            ],
        },
        HeroSpec {
            id: "brewing_stand",
            name_zh: "酿造台",
            metaphors: &[
                (
                    "by_role/furniture_prop/reading_desk",
                    "alchemy_coffee_set",
                    "手冲咖啡架 / 炼金实验台 / 桌灯支架",
                    "coffee_drip_alchemy_lamp",
                    "micro",
                    "1x1",
                ),
                (
                    "by_role/structural/roof_finial",
                    "delicate_finial",
                    "精密三叉铁艺尖顶",
                    "delicate_iron_finial",
                    "micro",
                    "1x1",
                ),
            ],
            face_tips: &[],
            extra_tags: &[
                "coffee",
                "alchemy",
                "lamp",
                "finial",
                "咖啡机",
                "炼金",
                "实验台",
            ],
        },
        HeroSpec {
            id: "conduit",
            name_zh: "潮涌核心",
            metaphors: &[
                (
                    "by_role/lighting_heat/hanging_lamp",
                    "floating_orb_lamp",
                    "悬浮球形吊灯 / 神秘能量球 / 街灯宝珠",
                    "orb_lamp_relic",
                    "micro|standard",
                    "1x1",
                ),
                (
                    "by_role/structural/roof_finial",
                    "orb_finial",
                    "屋顶宝珠脊饰",
                    "orb_roof_finial",
                    "micro|standard",
                    "1x1",
                ),
            ],
            face_tips: &[],
            extra_tags: &["orb", "sphere", "lamp", "relic", "宝珠", "球灯", "悬灯"],
        },
        HeroSpec {
            id: "heavy_core",
            name_zh: "重锤核心",
            metaphors: &[
                (
                    "by_role/structural/roof_finial",
                    "stone_finial_orb",
                    "石雕球形柱顶 / 桥头石球 / 门墩石狮球",
                    "stone_pier_cap_finial",
                    "micro|standard",
                    "1x1",
                ),
                (
                    "by_role/furniture_prop/container_basin",
                    "small_stone_urn",
                    "微型雕花石罐 / 香炉",
                    "mini_stone_urn_censer",
                    "micro",
                    "1x1",
                ),
            ],
            face_tips: &[],
            extra_tags: &[
                "pier_cap",
                "stone_ball",
                "urn",
                "censer",
                "柱头球",
                "香炉",
                "桥头柱",
            ],
        },
        HeroSpec {
            id: "lightning_rod",
            name_zh: "避雷针",
            metaphors: &[
                (
                    "by_role/structural/roof_finial",
                    "copper_spire_finial",
                    "铜制屋顶避雷尖顶 / 塔刹",
                    "copper_spire_finial",
                    "micro|standard",
                    "1x1..1x3",
                ),
                (
                    "by_role/mechanical_industrial/pipe_rod",
                    "copper_pipe",
                    "蒸汽朋克铜管 / 栏杆扶手 / 天线",
                    "copper_steam_pipe_antenna",
                    "micro|standard",
                    "1x1..1x4",
                ),
                (
                    "by_role/structural/column_shaft",
                    "slender_brass_post",
                    "极细铜柱 / 桌脚",
                    "slender_copper_post",
                    "micro",
                    "1x1",
                ),
            ],
            face_tips: &[],
            extra_tags: &[
                "pipe",
                "spire",
                "antenna",
                "rod",
                "steampunk",
                "铜管",
                "塔刹",
                "天线",
                "避雷针",
            ],
        },
        HeroSpec {
            id: "oxidized_lightning_rod",
            name_zh: "氧化避雷针",
            metaphors: &[
                (
                    "by_role/structural/roof_finial",
                    "patina_spire_finial",
                    "青铜氧化塔尖 / 古典屋脊针",
                    "verdigris_spire",
                    "micro|standard",
                    "1x1..1x3",
                ),
                (
                    "by_role/mechanical_industrial/pipe_rod",
                    "verdigris_pipe",
                    "老旧氧化铜管 / 排水管",
                    "patina_pipe",
                    "micro|standard",
                    "1x1..1x4",
                ),
            ],
            face_tips: &[],
            extra_tags: &["verdigris", "pipe", "spire", "青铜", "铜管", "塔尖"],
        },
        HeroSpec {
            id: "end_rod",
            name_zh: "末地烛",
            metaphors: &[
                (
                    "by_role/lighting_heat/standing_lamp",
                    "modern_tube_lamp",
                    "现代日光灯管 / 极简落地柱灯 / 霓虹灯条",
                    "tube_light_neon_bar",
                    "micro|standard",
                    "1x1..1x3",
                ),
                (
                    "by_role/structural/column_shaft",
                    "ivory_spindle",
                    "象牙白细雕栏杆柱 / 窗框竖梃",
                    "white_baluster_spindle",
                    "micro",
                    "1x1",
                ),
                (
                    "by_role/structural/roof_finial",
                    "ivory_spire",
                    "细长白塔尖",
                    "white_spire",
                    "micro|standard",
                    "1x1..1x3",
                ),
            ],
            face_tips: &[],
            extra_tags: &[
                "neon",
                "fluorescent",
                "spindle",
                "modern",
                "灯管",
                "霓虹",
                "白细柱",
            ],
        },
        HeroSpec {
            id: "iron_chain",
            name_zh: "铁链",
            metaphors: &[
                (
                    "by_role/mechanical_industrial/pipe_rod",
                    "hanging_chain_cable",
                    "吊灯悬链 / 吊桥拉索 / 井绳 / 工业细杆",
                    "chain_cable_suspension",
                    "micro|standard",
                    "1x1..1x8",
                ),
                (
                    "by_role/structural/column_shaft",
                    "thin_iron_rod",
                    "铁艺栏杆横杆 / 细悬挂架",
                    "wrought_iron_rod",
                    "micro",
                    "1x1",
                ),
            ],
            face_tips: &[],
            extra_tags: &[
                "chain",
                "cable",
                "hanging",
                "chandelier",
                "suspension",
                "吊链",
                "拉索",
                "井绳",
            ],
        },
        HeroSpec {
            id: "lantern",
            name_zh: "灯笼",
            metaphors: &[
                (
                    "by_role/lighting_heat/hanging_lamp",
                    "medieval_lantern",
                    "中世纪铁艺提灯 / 路灯灯头 / 廊下挂灯",
                    "wrought_iron_lantern",
                    "micro|standard",
                    "1x1",
                ),
                (
                    "by_role/lighting_heat/standing_lamp",
                    "table_lantern",
                    "桌案提灯 / 石阶地灯",
                    "table_path_lantern",
                    "micro",
                    "1x1",
                ),
            ],
            face_tips: &[],
            extra_tags: &["lantern", "streetlamp", "sconce", "灯笼", "路灯", "壁灯"],
        },
        HeroSpec {
            id: "soul_lantern",
            name_zh: "灵魂灯笼",
            metaphors: &[(
                "by_role/lighting_heat/hanging_lamp",
                "cyan_magic_lantern",
                "幽蓝秘术灯笼 / 哥特冷光路灯",
                "gothic_cyan_lantern",
                "micro|standard",
                "1x1",
            )],
            face_tips: &[],
            extra_tags: &["soul", "gothic", "fantasy", "magic", "蓝灯", "奇幻"],
        },
        HeroSpec {
            id: "candle",
            name_zh: "蜡烛",
            metaphors: &[(
                "by_role/lighting_heat/standing_lamp",
                "taper_candle",
                "枝形吊灯蜡烛 / 餐桌烛台 / 书桌小灯",
                "chandelier_table_candle",
                "micro",
                "1x1",
            )],
            face_tips: &[],
            extra_tags: &["candle", "chandelier", "wax", "蜡烛", "烛台"],
        },
        HeroSpec {
            id: "flower_pot",
            name_zh: "花盆",
            metaphors: &[(
                "by_role/furniture_prop/container_basin",
                "mug_planter",
                "桌面陶瓷茶杯 / 墨水瓶 / 窗台小花盆",
                "mug_inkwell_small_pot",
                "micro",
                "1x1",
            )],
            face_tips: &[],
            extra_tags: &[
                "cup",
                "mug",
                "inkwell",
                "planter",
                "茶杯",
                "墨水瓶",
                "小花盆",
            ],
        },
        HeroSpec {
            id: "decorated_pot",
            name_zh: "饰纹陶罐",
            metaphors: &[
                (
                    "by_role/furniture_prop/container_basin",
                    "ceramic_vase",
                    "古典彩陶花瓶 / 酒坛 / 庭院大陶罐",
                    "ceramic_amphora_vase",
                    "micro|standard",
                    "1x1",
                ),
                (
                    "by_role/structural/chimney_cap",
                    "terracotta_chimney_pot",
                    "欧式红陶烟囱罐",
                    "terracotta_chimney_pot",
                    "micro|standard",
                    "1x1",
                ),
            ],
            face_tips: &[],
            extra_tags: &[
                "vase",
                "amphora",
                "chimney_pot",
                "ceramic",
                "花瓶",
                "陶罐",
                "烟囱罐",
            ],
        },
        HeroSpec {
            id: "lever",
            name_zh: "拉杆",
            metaphors: &[(
                "by_role/mechanical_industrial/valve_switch",
                "faucet_handle_valve",
                "水龙头 / 机械拉闸 / 门把手 / 壁灯支架",
                "faucet_valve_handle",
                "micro",
                "1x1",
            )],
            face_tips: &[],
            extra_tags: &[
                "faucet",
                "tap",
                "switch",
                "handle",
                "水龙头",
                "拉闸",
                "阀门",
            ],
        },
        HeroSpec {
            id: "tripwire_hook",
            name_zh: "绊线钩",
            metaphors: &[(
                "by_role/mechanical_industrial/valve_switch",
                "wall_faucet_hook",
                "墙挂水龙头 / 衣帽钩 / 酒桶木塞龙头",
                "tap_coat_hook_spigot",
                "micro",
                "1x1",
            )],
            face_tips: &[],
            extra_tags: &[
                "faucet",
                "spigot",
                "hook",
                "tap",
                "水龙头",
                "酒桶龙头",
                "挂钩",
            ],
        },
        HeroSpec {
            id: "iron_bars",
            name_zh: "铁栏杆",
            metaphors: &[
                (
                    "by_role/structural/railing_grille",
                    "wrought_iron_grille",
                    "铁艺窗格 / 监狱栏杆 / 阳台护栏 / 吊灯支架",
                    "wrought_iron_grille_railing",
                    "micro|standard",
                    "1x1..3x3",
                ),
                (
                    "by_role/mechanical_industrial/pipe_rod",
                    "thin_iron_pole",
                    "孤立单根细铁柱 / 路灯细杆 / 旗杆",
                    "slender_iron_pole",
                    "micro|standard",
                    "1x1..1x5",
                ),
            ],
            face_tips: &[],
            extra_tags: &[
                "railing",
                "grille",
                "pole",
                "wrought_iron",
                "铁艺",
                "栏杆",
                "旗杆",
            ],
        },
        HeroSpec {
            id: "copper_grate",
            name_zh: "铜格栅",
            metaphors: &[(
                "by_role/structural/railing_grille",
                "industrial_catwalk_grate",
                "工业镂空走道格栅 / 通风窗 / 蒸汽机散热网",
                "industrial_grate_catwalk",
                "micro|standard|grand",
                "1x1..4x4",
            )],
            face_tips: &[],
            extra_tags: &[
                "grate",
                "catwalk",
                "vent",
                "steampunk",
                "格栅",
                "通风网",
                "走道",
            ],
        },
        HeroSpec {
            id: "oxidized_copper_grate",
            name_zh: "氧化铜格栅",
            metaphors: &[(
                "by_role/structural/railing_grille",
                "verdigris_grille",
                "氧化青铜镂空窗花 / 哥特通风花格",
                "verdigris_lattice_vent",
                "micro|standard|grand",
                "1x1..4x4",
            )],
            face_tips: &[],
            extra_tags: &["verdigris", "grate", "lattice", "青铜窗花", "格栅"],
        },
        HeroSpec {
            id: "copper_bulb",
            name_zh: "铜灯",
            metaphors: &[
                (
                    "by_role/lighting_heat/standing_lamp",
                    "industrial_caged_lamp",
                    "蒸汽朋克金属罩灯 / 工厂防爆壁灯 / 铆钉发光箱",
                    "steampunk_caged_bulb_lamp",
                    "micro|standard|grand",
                    "1x1..2x2",
                ),
                (
                    "by_role/surface_face/metal_plate_vent",
                    "riveted_copper_casing",
                    "未点亮时做铆钉铜质机箱/蒸汽锅炉面板",
                    "riveted_copper_machine_casing",
                    "micro|standard|grand",
                    "1x1..3x3",
                ),
            ],
            face_tips: &[(
                "side",
                "copper_bulb[lit=true]",
                "带网格金属框架的暖光复古灯罩",
                "caged_warm_industrial_lamp",
                "micro|standard",
                "by_face/metal_vent",
            )],
            extra_tags: &[
                "steampunk",
                "lamp",
                "bulb",
                "copper",
                "industrial",
                "防爆灯",
                "铜灯",
                "蒸汽朋克",
            ],
        },
        HeroSpec {
            id: "daylight_detector",
            name_zh: "阳光探测器",
            metaphors: &[
                (
                    "by_role/furniture_prop/table_top",
                    "solar_glass_counter",
                    "低矮玻璃展示柜顶 / 太阳能板 / 屋顶采光天窗",
                    "display_case_skylight_solar",
                    "micro|standard",
                    "1x1..3x3",
                ),
                (
                    "by_role/furniture_prop/seat_surface",
                    "low_bench_cushion",
                    "低矮长椅坐垫 / 琴键盖板",
                    "low_bench_keyboard",
                    "micro",
                    "1x1",
                ),
            ],
            face_tips: &[
                (
                    "top",
                    "daylight_detector[inverted=false]",
                    "浅米格纹玻璃台面/天窗",
                    "frosted_skylight_grid",
                    "micro|standard",
                    "by_face/parquet_tile",
                ),
                (
                    "top",
                    "daylight_detector[inverted=true]",
                    "深蓝灰太阳能板/琴键面板",
                    "dark_blue_solar_panel",
                    "micro|standard",
                    "by_face/metal_vent",
                ),
            ],
            extra_tags: &[
                "solar",
                "skylight",
                "piano",
                "display_case",
                "太阳能板",
                "天窗",
                "钢琴",
            ],
        },
        HeroSpec {
            id: "scaffolding",
            name_zh: "脚手架",
            metaphors: &[
                (
                    "by_role/furniture_prop/table_top",
                    "bamboo_frame_table",
                    "镂空竹木茶几 / 货架框架 / 日式灯架",
                    "bamboo_table_shelf_frame",
                    "micro|standard",
                    "1x1..2x2",
                ),
                (
                    "by_role/structural/railing_grille",
                    "timber_truss_frame",
                    "木构轻型桁架",
                    "timber_scaffold_frame",
                    "standard",
                    "1x1..3x3",
                ),
            ],
            face_tips: &[],
            extra_tags: &["table", "shelf", "bamboo", "truss", "茶几", "货架", "竹桌"],
        },
        HeroSpec {
            id: "rail",
            name_zh: "铁轨",
            metaphors: &[(
                "by_role/structural/arch_trim",
                "wooden_bridge_slats",
                "木吊桥横木板 / 屋顶装饰条 / 钢琴琴键 / 烤架",
                "bridge_slats_grill",
                "micro|standard",
                "1x1..4x1",
            )],
            face_tips: &[],
            extra_tags: &["bridge", "grill", "slats", "piano", "吊桥", "烤架", "横木"],
        },
        HeroSpec {
            id: "campfire",
            name_zh: "营火",
            metaphors: &[
                (
                    "by_role/lighting_heat/hearth_glow",
                    "fireplace_logs",
                    "壁炉燃木（熄灭后 lit=false 为原木棚顶/栈桥木排！）",
                    "hearth_logs_or_pergola",
                    "micro|standard",
                    "1x1..3x3",
                ),
                (
                    "by_role/structural/arch_trim",
                    "pergola_beam_roof",
                    "熄灭营火（lit=false）做木凉棚/葡萄架/栈桥木排",
                    "extinguished_pergola_roof",
                    "micro|standard",
                    "1x1..4x4",
                ),
            ],
            face_tips: &[],
            extra_tags: &[
                "fireplace",
                "pergola",
                "bridge",
                "logs",
                "壁炉",
                "凉棚",
                "葡萄架",
                "熄灭营火",
            ],
        },
        HeroSpec {
            id: "composter",
            name_zh: "堆肥桶",
            metaphors: &[(
                "by_role/furniture_prop/container_basin",
                "wooden_planter_barrel",
                "木箍大花盆 / 树池 / 酿酒木桶 / 垃圾桶",
                "wood_planter_tub",
                "micro|standard",
                "1x1",
            )],
            face_tips: &[],
            extra_tags: &["planter", "tub", "barrel", "花盆", "木桶", "树池"],
        },
        HeroSpec {
            id: "stonecutter",
            name_zh: "切石机",
            metaphors: &[(
                "by_role/mechanical_industrial/wheel_pulley",
                "sawblade_machinery",
                "工坊圆锯 / 蒸汽机切割齿轮",
                "workshop_sawblade",
                "micro",
                "1x1",
            )],
            face_tips: &[],
            extra_tags: &["saw", "machinery", "workshop", "圆锯", "工坊"],
        },
        HeroSpec {
            id: "amethyst_cluster",
            name_zh: "紫水晶簇",
            metaphors: &[(
                "by_role/nature_organic/crystal_spike",
                "magic_crystal_accent",
                "奇幻魔力晶簇 / 宝石吊饰",
                "fantasy_crystal",
                "micro|standard",
                "1x1",
            )],
            face_tips: &[],
            extra_tags: &["crystal", "magic", "fantasy", "水晶", "魔力"],
        },
        HeroSpec {
            id: "pointed_dripstone",
            name_zh: "滴水石锥",
            metaphors: &[
                (
                    "by_role/nature_organic/crystal_spike",
                    "icicle_stalactite_spike",
                    "屋檐冰柱 / 城门尖刺 / 钟乳石",
                    "icicle_portcullis_spike",
                    "micro|standard",
                    "1x1..1x3",
                ),
                (
                    "by_role/structural/roof_finial",
                    "gothic_stone_spike",
                    "哥特尖刺脊饰",
                    "gothic_spike",
                    "micro",
                    "1x1",
                ),
            ],
            face_tips: &[],
            extra_tags: &["icicle", "spike", "gothic", "冰柱", "尖刺", "城门"],
        },
        // --- SINGLE-FACE HIDDEN TEXTURE GOLDMINES ("单面露出神砖") ---
        HeroSpec {
            id: "loom",
            name_zh: "织布机",
            metaphors: &[(
                "by_role/surface_face/empty_shelf",
                "empty_bookshelf",
                "空木书架格（露背面或侧面与真书架混排制造虚实！）",
                "empty_bookshelf_mix",
                "micro|standard",
                "1x1..4x3",
            )],
            face_tips: &[
                (
                    "side",
                    "loom[facing=north]",
                    "空木书架格（侧面与真书架 1:1 对齐木色，制造虚实留白！）",
                    "empty_bookshelf_side",
                    "micro|standard",
                    "by_face/empty_shelf",
                ),
                (
                    "top",
                    "loom[facing=north]",
                    "精细木框台面",
                    "framed_wood_top",
                    "micro|standard",
                    "by_face/wood_panel",
                ),
            ],
            extra_tags: &[
                "bookshelf",
                "empty_shelf",
                "library",
                "cabinet",
                "空书架",
                "书柜",
                "收纳格",
            ],
        },
        HeroSpec {
            id: "chiseled_bookshelf",
            name_zh: "雕纹书架",
            metaphors: &[
                (
                    "by_role/surface_face/empty_shelf",
                    "modular_bookshelf",
                    "虚实可调书架（正面）+ 精致橡木拼板柜体（侧面/顶面）",
                    "modular_bookshelf_oak_cabinet",
                    "micro|standard",
                    "1x1..5x3",
                ),
                (
                    "by_role/surface_face/wood_panel",
                    "oak_cabinet_side",
                    "橡木镶板地板/柜侧（露顶面/侧面）",
                    "oak_parquet_cabinet",
                    "micro|standard|grand",
                    "1x1..6x6",
                ),
            ],
            face_tips: &[
                (
                    "front",
                    "chiseled_bookshelf[facing=north]",
                    "深凹格木书架/酒架",
                    "recessed_shelf_wine_rack",
                    "micro|standard",
                    "by_face/empty_shelf",
                ),
                (
                    "top",
                    "chiseled_bookshelf[facing=north]",
                    "精致拼花橡木地板/桌面",
                    "oak_parquet_top",
                    "micro|standard|grand",
                    "by_face/parquet_tile",
                ),
            ],
            extra_tags: &[
                "bookshelf",
                "wine_rack",
                "parquet",
                "cabinet",
                "书架",
                "酒架",
                "拼花木地板",
            ],
        },
        HeroSpec {
            id: "barrel",
            name_zh: "木桶",
            metaphors: &[
                (
                    "by_role/surface_face/wood_panel",
                    "rustic_wood_panel",
                    "复古深木护墙板/柜门（露底面或侧面）",
                    "rustic_wood_wainscot",
                    "micro|standard",
                    "1x1..4x3",
                ),
                (
                    "by_role/furniture_prop/container_basin",
                    "tavern_cask",
                    "酒馆橡木酒桶 / 港口货桶",
                    "tavern_wine_barrel",
                    "micro|standard",
                    "1x1",
                ),
            ],
            face_tips: &[
                (
                    "bottom",
                    "barrel[facing=up]",
                    "无铁环纯深棕木板（极佳墙裙/木天花板）",
                    "clean_dark_wood_panel",
                    "micro|standard|grand",
                    "by_face/wood_panel",
                ),
                (
                    "side",
                    "barrel[facing=up]",
                    "带铁箍货箱/酒桶立面",
                    "iron_banded_cask",
                    "micro|standard",
                    "by_face/wood_panel",
                ),
                (
                    "top",
                    "barrel[facing=north]",
                    "带拉手圆形木柜门/舱盖",
                    "cabinet_door_hatch",
                    "micro",
                    "by_face/wood_panel",
                ),
            ],
            extra_tags: &[
                "cask",
                "cabinet",
                "wainscot",
                "crate",
                "酒桶",
                "木柜",
                "护墙板",
            ],
        },
        HeroSpec {
            id: "blast_furnace",
            name_zh: "高炉",
            metaphors: &[
                (
                    "by_role/surface_face/metal_plate_vent",
                    "industrial_breaker_plate",
                    "工业铆钉铁板 / 配电柜 / 钢铁保险箱（露侧面/顶面）",
                    "riveted_steel_breaker_box",
                    "micro|standard|grand",
                    "1x1..4x4",
                ),
                (
                    "by_role/furniture_prop/table_top",
                    "hearth_oven",
                    "现代烤箱 / 锻铁壁炉芯（露正面）",
                    "oven_iron_hearth",
                    "micro|standard",
                    "1x1..2x2",
                ),
            ],
            face_tips: &[
                (
                    "side",
                    "blast_furnace[facing=north]",
                    "铆钉暗铁装甲板/通风百叶面板",
                    "riveted_iron_panel",
                    "micro|standard|grand",
                    "by_face/metal_vent",
                ),
                (
                    "top",
                    "blast_furnace[facing=north]",
                    "工业深灰金属地砖/机柜顶盖",
                    "industrial_metal_tile",
                    "micro|standard|grand",
                    "by_face/metal_vent",
                ),
            ],
            extra_tags: &[
                "industrial",
                "oven",
                "vent",
                "safe",
                "steel",
                "steampunk",
                "配电箱",
                "烤箱",
                "铁板",
                "通风口",
            ],
        },
        HeroSpec {
            id: "smoker",
            name_zh: "烟熏炉",
            metaphors: &[
                (
                    "by_role/surface_face/parquet_tile",
                    "framed_stone_tile",
                    "镶边深灰石砖天花/地砖（露底面）与木石柜体（露侧面）",
                    "framed_stone_cabinet",
                    "micro|standard",
                    "1x1..3x3",
                ),
                (
                    "by_role/furniture_prop/table_top",
                    "rustic_stove",
                    "乡村石砌烤炉 / 厨房炉灶",
                    "rustic_kitchen_stove",
                    "micro",
                    "1x1",
                ),
            ],
            face_tips: &[
                (
                    "bottom",
                    "smoker[facing=north]",
                    "无圆孔精致边框石砖（吊顶/壁炉台面神器）",
                    "clean_bordered_stone_tile",
                    "micro|standard|grand",
                    "by_face/parquet_tile",
                ),
                (
                    "top",
                    "smoker[facing=north]",
                    "圆孔炉灶口/排水窨井盖",
                    "stove_burner_manhole",
                    "micro",
                    "by_face/metal_vent",
                ),
            ],
            extra_tags: &[
                "stove",
                "kitchen",
                "manhole",
                "stone_tile",
                "炉灶",
                "井盖",
                "边框石砖",
            ],
        },
        HeroSpec {
            id: "furnace",
            name_zh: "熔炉",
            metaphors: &[(
                "by_role/surface_face/parquet_tile",
                "banded_cobble_tile",
                "带腰线石砖墙裙/工业炉灶",
                "banded_stone_tile",
                "micro|standard",
                "1x1..3x3",
            )],
            face_tips: &[(
                "top",
                "furnace[facing=north]",
                "无正面开口的粗粝边框石砖（做工业地砖极佳）",
                "rough_bordered_stone",
                "micro|standard|grand",
                "by_face/parquet_tile",
            )],
            extra_tags: &["stove", "oven", "stone_tile", "炉灶", "石砖"],
        },
        HeroSpec {
            id: "smithing_table",
            name_zh: "锻造台",
            metaphors: &[(
                "by_role/surface_face/metal_plate_vent",
                "dark_iron_counter",
                "黑曜暗铁工业台面（顶面）+ 深紫红木镶板（侧面）",
                "dark_iron_bench_panel",
                "micro|standard",
                "1x1..4x2",
            )],
            face_tips: &[
                (
                    "top",
                    "smithing_table",
                    "黑铁金属吧台/实验台台面",
                    "dark_metal_countertop",
                    "micro|standard",
                    "by_face/metal_vent",
                ),
                (
                    "bottom",
                    "smithing_table",
                    "纯深暗木纹天花板",
                    "dark_crimson_ceiling",
                    "micro|standard|grand",
                    "by_face/wood_panel",
                ),
            ],
            extra_tags: &["counter", "dark_metal", "bench", "黑铁台面", "锻造"],
        },
        HeroSpec {
            id: "cartography_table",
            name_zh: "制图台",
            metaphors: &[
                (
                    "by_role/furniture_prop/reading_desk",
                    "drafting_map_table",
                    "建筑制图桌 / 航海图台",
                    "drafting_map_desk",
                    "micro|standard",
                    "1x1..2x2",
                ),
                (
                    "by_role/surface_face/wood_panel",
                    "dark_framed_wainscot",
                    "深色橡木雕花护墙板（侧面）",
                    "dark_oak_wainscot",
                    "micro|standard",
                    "1x1..4x3",
                ),
            ],
            face_tips: &[
                (
                    "top",
                    "cartography_table",
                    "铺有羊皮纸地图的书桌台面",
                    "map_desk_top",
                    "micro",
                    "by_face/wood_panel",
                ),
                (
                    "bottom",
                    "cartography_table",
                    "深色橡木纯板底面",
                    "dark_oak_underside",
                    "micro|standard",
                    "by_face/wood_panel",
                ),
            ],
            extra_tags: &["desk", "map", "wainscot", "制图桌", "书桌", "护墙板"],
        },
        HeroSpec {
            id: "fletching_table",
            name_zh: "制箭台",
            metaphors: &[(
                "by_role/surface_face/wood_panel",
                "birch_craft_panel",
                "浅白桦精致天花/壁板（顶面与底面极干净！）",
                "clean_birch_panel",
                "micro|standard|grand",
                "1x1..4x4",
            )],
            face_tips: &[(
                "top",
                "fletching_table",
                "干净的浅色桦木嵌板（做清新墙面/桌面/地板极佳）",
                "clean_light_birch_top",
                "micro|standard|grand",
                "by_face/wood_panel",
            )],
            extra_tags: &["birch", "panel", "desk", "桦木饰面", "浅木墙"],
        },
        HeroSpec {
            id: "piston",
            name_zh: "活塞",
            metaphors: &[
                (
                    "by_role/surface_face/parquet_tile",
                    "wood_parquet_or_band",
                    "顶面为铁箍橡木拼花板，侧面为木石机械卡箍（工业/欧式梁托神器）",
                    "banded_wood_stone_clamp",
                    "micro|standard",
                    "1x1..4x4",
                ),
                (
                    "by_role/furniture_prop/table_top",
                    "pedestal_table_top",
                    "朝上伸出（extended=true）做极细单脚咖啡小圆桌！",
                    "single_leg_cafe_table",
                    "micro",
                    "1x1",
                ),
            ],
            face_tips: &[
                (
                    "top",
                    "piston[facing=up]",
                    "铁边镶框木质方砖（复古木地板/货箱盖）",
                    "iron_rimmed_wood_tile",
                    "micro|standard|grand",
                    "by_face/parquet_tile",
                ),
                (
                    "bottom",
                    "piston[facing=up]",
                    "粗石金属边框天花/底座",
                    "stone_clamp_base",
                    "micro|standard",
                    "by_face/metal_vent",
                ),
            ],
            extra_tags: &[
                "table",
                "parquet",
                "clamp",
                "industrial",
                "咖啡桌",
                "拼花地板",
                "卡箍",
            ],
        },
        HeroSpec {
            id: "observer",
            name_zh: "侦测器",
            metaphors: &[(
                "by_role/mechanical_industrial/gauge_panel",
                "sensor_console_face",
                "工业仪表背板 / 红色指示灯 / 建筑石雕滴水兽（正面）",
                "sensor_indicator_gargoyle",
                "micro|standard",
                "1x1",
            )],
            face_tips: &[
                (
                    "back",
                    "observer[facing=north]",
                    "红点指示灯/电源按钮面板",
                    "red_indicator_button",
                    "micro|standard",
                    "by_face/metal_vent",
                ),
                (
                    "side",
                    "observer[facing=north]",
                    "深灰箭头导轨石板",
                    "arrow_tech_panel",
                    "micro|standard",
                    "by_face/metal_vent",
                ),
            ],
            extra_tags: &[
                "console",
                "sensor",
                "gargoyle",
                "cyberpunk",
                "仪表盘",
                "滴水兽",
                "指示灯",
            ],
        },
        HeroSpec {
            id: "dispenser",
            name_zh: "发射器",
            metaphors: &[(
                "by_role/mechanical_industrial/gauge_panel",
                "cannon_pipe_port",
                "城墙炮口 / 排烟管道口 / 壁炉灶眼",
                "cannon_muzzle_flue_port",
                "micro|standard",
                "1x1",
            )],
            face_tips: &[(
                "front",
                "dispenser[facing=north]",
                "圆形石孔炮口/排水吐水口",
                "circular_stone_spout",
                "micro|standard",
                "by_face/carved_relief",
            )],
            extra_tags: &["cannon", "spout", "vent", "炮口", "吐水口", "排水口"],
        },
        HeroSpec {
            id: "crafter",
            name_zh: "合成器",
            metaphors: &[(
                "by_role/mechanical_industrial/gauge_panel",
                "steampunk_machine_box",
                "蒸汽朋克黄铜铸铁控制箱 / 精密工作台",
                "brass_iron_control_box",
                "micro|standard",
                "1x1..2x2",
            )],
            face_tips: &[(
                "top",
                "crafter[orientation=north_up]",
                "九宫格精密铁艺制图台面",
                "precision_grid_workbench",
                "micro|standard",
                "by_face/metal_vent",
            )],
            extra_tags: &[
                "steampunk",
                "machine",
                "console",
                "control_box",
                "控制箱",
                "蒸汽机",
            ],
        },
        HeroSpec {
            id: "beehive",
            name_zh: "蜂箱",
            metaphors: &[(
                "by_role/surface_face/wood_panel",
                "wood_louver_shutter",
                "横向木质百叶窗 / 复古暖气片 / 书柜抽屉（正面）+ 纯净浅橡木板（顶底/侧面）",
                "wood_louver_drawer_radiator",
                "micro|standard",
                "1x1..3x2",
            )],
            face_tips: &[
                (
                    "front",
                    "beehive[facing=north]",
                    "横向木百叶/抽屉格/通风口",
                    "wood_slatted_drawer",
                    "micro|standard",
                    "by_face/wood_panel",
                ),
                (
                    "top",
                    "beehive[facing=north]",
                    "超平整横向橡木天花板/桌面",
                    "smooth_oak_slats",
                    "micro|standard|grand",
                    "by_face/wood_panel",
                ),
            ],
            extra_tags: &[
                "louver",
                "drawer",
                "shutter",
                "radiator",
                "百叶窗",
                "抽屉",
                "木饰板",
            ],
        },
        HeroSpec {
            id: "dried_kelp_block",
            name_zh: "干海带块",
            metaphors: &[(
                "by_role/surface_face/woven_mat",
                "rope_crate_tatami",
                "绳捆暗绿货箱 / 复古草编垫 / 码头货物包",
                "rope_tied_cargo_tatami",
                "micro|standard",
                "1x1..3x2",
            )],
            face_tips: &[(
                "top",
                "dried_kelp_block",
                "草绳捆扎纹理（港口货箱/屋顶草捆神器）",
                "rope_strapped_bundle",
                "micro|standard",
                "by_face/woven_mat",
            )],
            extra_tags: &["cargo", "crate", "tatami", "rope", "货箱", "草捆", "榻榻米"],
        },
        HeroSpec {
            id: "hay_block",
            name_zh: "干草块",
            metaphors: &[(
                "by_role/surface_face/woven_mat",
                "thatch_tatami",
                "茅草屋顶 / 红绳稻草捆 / 农舍榻榻米",
                "thatch_roof_straw_bale",
                "micro|standard|grand",
                "1x1..6x4",
            )],
            face_tips: &[(
                "top",
                "hay_block[axis=y]",
                "无红绳纯金黄编织草席/茅草面",
                "pure_woven_straw_top",
                "micro|standard|grand",
                "by_face/woven_mat",
            )],
            extra_tags: &[
                "thatch",
                "straw",
                "tatami",
                "farm",
                "茅草顶",
                "草席",
                "干草",
            ],
        },
        HeroSpec {
            id: "bamboo_mosaic",
            name_zh: "竹马赛克",
            metaphors: &[(
                "by_role/surface_face/woven_mat",
                "rattan_tatami_parquet",
                "竹编榻榻米 / 藤编家具面 / 东亚拼花木地板",
                "bamboo_rattan_tatami",
                "micro|standard|grand",
                "1x1..6x6",
            )],
            face_tips: &[(
                "top",
                "bamboo_mosaic",
                "十字编织藤席/竹拼花地板",
                "woven_rattan_parquet",
                "micro|standard|grand",
                "by_face/woven_mat",
            )],
            extra_tags: &[
                "tatami",
                "rattan",
                "wicker",
                "japanese",
                "east_asian",
                "榻榻米",
                "藤编",
                "竹拼花",
            ],
        },
        HeroSpec {
            id: "jukebox",
            name_zh: "唱片机",
            metaphors: &[(
                "by_role/furniture_prop/reading_desk",
                "vintage_cabinet_speaker",
                "复古实木音箱 / 留声机柜 / 雕花红木边柜",
                "vintage_speaker_mahogany_cabinet",
                "micro",
                "1x1",
            )],
            face_tips: &[(
                "side",
                "jukebox",
                "暖红棕木框边柜/收音机立面",
                "warm_wood_cabinet_side",
                "micro|standard",
                "by_face/wood_panel",
            )],
            extra_tags: &[
                "speaker",
                "cabinet",
                "radio",
                "mahogany",
                "音箱",
                "木柜",
                "留声机",
            ],
        },
        HeroSpec {
            id: "note_block",
            name_zh: "音符盒",
            metaphors: &[(
                "by_role/surface_face/wood_panel",
                "acoustic_wood_tile",
                "红木格子音响面 / 复古天花嵌板 / 地板拼花",
                "wood_acoustic_coffer",
                "micro|standard|grand",
                "1x1..4x4",
            )],
            face_tips: &[(
                "top",
                "note_block",
                "精致暗红木嵌板（做书房吊顶/壁板极佳）",
                "dark_wood_coffer_tile",
                "micro|standard|grand",
                "by_face/wood_panel",
            )],
            extra_tags: &["coffer", "speaker", "ceiling", "红木吊顶", "音响"],
        },
        HeroSpec {
            id: "lodestone",
            name_zh: "磁石",
            metaphors: &[
                (
                    "by_role/surface_face/carved_relief",
                    "carved_stone_capital",
                    "精雕石柱头 / 广场中心罗盘地砖 / 祭坛底座",
                    "carved_capital_medallion",
                    "micro|standard|grand",
                    "1x1..3x3",
                ),
                (
                    "by_role/structural/column_base",
                    "carved_pedestal",
                    "古典雕花石柱础",
                    "carved_stone_pedestal",
                    "standard",
                    "1x1..2x2",
                ),
            ],
            face_tips: &[(
                "top",
                "lodestone",
                "同心几何浮雕石砖（广场地面/柱头顶面神器）",
                "concentric_stone_medallion",
                "micro|standard|grand",
                "by_face/carved_relief",
            )],
            extra_tags: &[
                "capital",
                "medallion",
                "pedestal",
                "relief",
                "柱头",
                "浮雕砖",
                "柱础",
            ],
        },
        HeroSpec {
            id: "spruce_trapdoor",
            name_zh: "云杉木活板门",
            metaphors: &[
                (
                    "by_role/surface_face/wood_panel",
                    "solid_shutter_planter",
                    "实心木百叶窗扇 / 花箱围板 / 椅背扶手 / 柜门",
                    "solid_wood_shutter_planter_wall",
                    "micro|standard",
                    "1x1..3x2",
                ),
                (
                    "by_role/furniture_prop/seat_surface",
                    "chair_back_arm",
                    "木椅靠背 / 沙发扶手",
                    "chair_back_armrest",
                    "micro",
                    "1x1",
                ),
            ],
            face_tips: &[],
            extra_tags: &[
                "shutter",
                "planter",
                "chair",
                "cabinet",
                "百叶窗",
                "花箱",
                "椅背",
                "柜门",
            ],
        },
        HeroSpec {
            id: "dark_oak_trapdoor",
            name_zh: "深色橡木活板门",
            metaphors: &[(
                "by_role/surface_face/wood_panel",
                "coffered_luxury_shutter",
                "法式巧克力方格护墙 / 豪华窗扇 / 古典椅背",
                "coffered_panel_shutter",
                "micro|standard",
                "1x1..3x2",
            )],
            face_tips: &[],
            extra_tags: &[
                "coffered",
                "shutter",
                "luxury",
                "baroque",
                "方格板",
                "窗扇",
                "雕花木门",
            ],
        },
        HeroSpec {
            id: "birch_trapdoor",
            name_zh: "白桦木活板门",
            metaphors: &[(
                "by_role/surface_face/wood_panel",
                "shoji_paper_screen",
                "日式障子纸拉门 / 中式花窗隔断 / 现代灯箱罩",
                "shoji_screen_lamp_diffuser",
                "micro|standard",
                "1x1..3x2",
            )],
            face_tips: &[],
            extra_tags: &[
                "shoji",
                "japanese",
                "screen",
                "lamp_shade",
                "障子门",
                "屏风",
                "灯罩",
            ],
        },
        HeroSpec {
            id: "oak_trapdoor",
            name_zh: "橡木活板门",
            metaphors: &[(
                "by_role/structural/railing_grille",
                "window_mullion_trellis",
                "木格花窗 / 爬藤花架 / 传统推窗",
                "wood_lattice_trellis",
                "micro|standard",
                "1x1..3x2",
            )],
            face_tips: &[],
            extra_tags: &["lattice", "window", "trellis", "窗格", "花架"],
        },
        HeroSpec {
            id: "iron_trapdoor",
            name_zh: "铁活板门",
            metaphors: &[(
                "by_role/surface_face/metal_plate_vent",
                "metal_vent_hatch",
                "白色通风百叶 / 井盖 / 幕墙金属压条 / 现代桌面",
                "vent_grille_hatch_trim",
                "micro|standard|grand",
                "1x1..4x4",
            )],
            face_tips: &[],
            extra_tags: &[
                "vent",
                "hatch",
                "modern",
                "metal",
                "通风窗",
                "井盖",
                "金属板",
            ],
        },
        HeroSpec {
            id: "oxidized_copper_trapdoor",
            name_zh: "氧化铜活板门",
            metaphors: &[(
                "by_role/structural/railing_grille",
                "verdigris_shutter_vent",
                "氧化青铜雕花窗扇 / 工业通风栅 / 哥特檐饰",
                "verdigris_shutter_grille",
                "micro|standard",
                "1x1..3x2",
            )],
            face_tips: &[],
            extra_tags: &["verdigris", "copper", "shutter", "青铜窗扇", "通风栅"],
        },
        // --- CARVED RELIEF & CLASSICAL PILLARS ---
        HeroSpec {
            id: "chiseled_tuff",
            name_zh: "雕纹凝灰岩",
            metaphors: &[(
                "by_role/surface_face/carved_relief",
                "gothic_frieze_stone",
                "古典回纹腰线 / 哥特柱头 / 浮雕墙裙",
                "classical_frieze_capital",
                "standard|grand",
                "1x1..6x1",
            )],
            face_tips: &[(
                "side",
                "chiseled_tuff",
                "精致螺旋回纹腰线雕饰",
                "spiral_frieze_relief",
                "standard|grand",
                "by_face/carved_relief",
            )],
            extra_tags: &[
                "frieze", "relief", "gothic", "capital", "回纹", "浮雕", "腰线",
            ],
        },
        HeroSpec {
            id: "chiseled_tuff_bricks",
            name_zh: "雕纹凝灰岩砖",
            metaphors: &[(
                "by_role/surface_face/carved_relief",
                "ornate_keystone",
                "门拱拱心石 / 雕纹壁柱头",
                "arch_keystone_capital",
                "standard|grand",
                "1x1..3x1",
            )],
            face_tips: &[],
            extra_tags: &["keystone", "relief", "gothic", "拱心石", "雕纹砖"],
        },
        HeroSpec {
            id: "chiseled_stone_bricks",
            name_zh: "雕纹石砖",
            metaphors: &[(
                "by_role/surface_face/carved_relief",
                "concentric_stone_relief",
                "同心方框柱头 / 欧式石雕徽章",
                "concentric_capital_relief",
                "standard|grand",
                "1x1..4x1",
            )],
            face_tips: &[],
            extra_tags: &["relief", "capital", "medieval", "雕纹", "柱头"],
        },
        HeroSpec {
            id: "chiseled_deepslate",
            name_zh: "雕纹深板岩",
            metaphors: &[(
                "by_role/surface_face/carved_relief",
                "dark_gothic_relief",
                "暗黑哥特纹章砖 / 深色壁柱基座",
                "dark_gothic_crest",
                "standard|grand",
                "1x1..4x1",
            )],
            face_tips: &[],
            extra_tags: &["gothic", "relief", "dark", "哥特", "深色雕纹"],
        },
        HeroSpec {
            id: "chiseled_quartz_block",
            name_zh: "雕纹石英块",
            metaphors: &[(
                "by_role/surface_face/carved_relief",
                "neoclassical_marble_frieze",
                "新古典纯白大理石浮雕 / 歌剧院柱头线脚",
                "neoclassical_marble_relief",
                "standard|grand",
                "1x1..6x1",
            )],
            face_tips: &[],
            extra_tags: &[
                "marble",
                "neoclassical",
                "opera",
                "frieze",
                "大理石浮雕",
                "歌剧院",
            ],
        },
        HeroSpec {
            id: "quartz_pillar",
            name_zh: "石英柱",
            metaphors: &[(
                "by_role/structural/column_shaft",
                "fluted_classical_column",
                "古典凹槽大理石柱身（标准/宏大尺度主力柱）",
                "fluted_marble_column",
                "standard|grand",
                "1x3..3x12",
            )],
            face_tips: &[(
                "side",
                "quartz_pillar[axis=y]",
                "经典竖向凹槽科林斯/多立克柱身",
                "fluted_column_shaft",
                "standard|grand",
                "by_face/carved_relief",
            )],
            extra_tags: &[
                "column",
                "fluted",
                "classical",
                "marble",
                "罗马柱",
                "凹槽柱",
                "大理石柱",
            ],
        },
        HeroSpec {
            id: "polished_basalt",
            name_zh: "磨制玄武岩",
            metaphors: &[(
                "by_role/structural/column_shaft",
                "fluted_dark_column",
                "深色凹槽玄武岩柱 / 工业铸铁大柱 / 烟囱筒身",
                "dark_fluted_column_chimney",
                "standard|grand",
                "1x3..3x10",
            )],
            face_tips: &[(
                "side",
                "polished_basalt[axis=y]",
                "深灰竖纹铸铁/玄武岩柱身",
                "dark_fluted_shaft",
                "standard|grand",
                "by_face/carved_relief",
            )],
            extra_tags: &[
                "column",
                "chimney",
                "industrial",
                "gothic",
                "玄武岩柱",
                "烟囱",
            ],
        },
        // --- LIGHTING GLOBES ---
        HeroSpec {
            id: "ochre_froglight",
            name_zh: "赭黄蛙明灯",
            metaphors: &[(
                "by_role/lighting_heat/standing_lamp",
                "warm_frosted_lamp_globe",
                "暖黄磨砂灯罩 / 宫灯灯芯 / 复古路灯球",
                "warm_frosted_lantern_core",
                "micro|standard|grand",
                "1x1..2x2",
            )],
            face_tips: &[],
            extra_tags: &["lamp", "warm", "globe", "palace_lantern", "宫灯", "暖灯罩"],
        },
        HeroSpec {
            id: "pearlescent_froglight",
            name_zh: "珠光蛙明灯",
            metaphors: &[(
                "by_role/lighting_heat/standing_lamp",
                "pearl_modern_lamp",
                "柔白珠光现代吊灯球 / 玻璃幕墙背光",
                "pearl_lamp_globe",
                "micro|standard|grand",
                "1x1..2x2",
            )],
            face_tips: &[],
            extra_tags: &["lamp", "modern", "pearl", "柔白灯"],
        },
        HeroSpec {
            id: "sea_lantern",
            name_zh: "海晶灯",
            metaphors: &[(
                "by_role/lighting_heat/standing_lamp",
                "cool_modern_panel_light",
                "冷白现代吸顶灯 / 科幻发光面板",
                "modern_ceiling_panel_light",
                "micro|standard|grand",
                "1x1..3x3",
            )],
            face_tips: &[],
            extra_tags: &["modern", "scifi", "ceiling_light", "吸顶灯", "面板灯"],
        },
        HeroSpec {
            id: "shroomlight",
            name_zh: "菌光体",
            metaphors: &[(
                "by_role/lighting_heat/hearth_glow",
                "amber_organic_glow",
                "琥珀暖光隐藏灯源（活板门/地毯遮罩后极柔和）",
                "amber_concealed_glow",
                "micro|standard|grand",
                "1x1..2x2",
            )],
            face_tips: &[],
            extra_tags: &["amber", "warm", "backlight", "隐藏光源", "琥珀灯"],
        },
        HeroSpec {
            id: "moss_carpet",
            name_zh: "苔藓地毯",
            metaphors: &[(
                "by_role/nature_organic/foliage_moss",
                "roof_moss_cushion",
                "屋檐青苔 / 隐藏地面光源遮盖 / 盆栽表土",
                "eave_moss_light_cover",
                "micro|standard|grand",
                "1x1..4x4",
            )],
            face_tips: &[],
            extra_tags: &["moss", "overgrowth", "hidden_light", "青苔", "藏灯"],
        },
    ]
}

pub(super) fn infer_generic_roles(name: &str, arch: &str, emissive: bool) -> Vec<ScaledMetaphor> {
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
            } else if name.contains("leaves")
                || name.contains("moss")
                || name.contains("vine")
                || name.contains("azalea")
            {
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
pub(super) fn apply_envelope_roles(
    name: &str,
    arch: &str,
    path_set: &mut BTreeSet<String>,
    metaphors: &mut Vec<ScaledMetaphor>,
) {
    let mut push_role =
        |role: &str, label_zh: &str, label_en: &str, scale: &str, fits_span: &str| {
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
pub(super) fn is_non_buildable_technical_block(name: &str) -> bool {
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

pub(super) fn role_to_tree_path(role: &str) -> &'static str {
    match role {
        "wall_cladding" => "by_role/wall_cladding",
        "roof_tile" => "by_role/roof_tile",
        "floor_paving" => "by_role/floor_paving",
        "window_glazing" => "by_role/window_glazing",
        "column_base" | "column_capital" | "carved_pedestal" => "by_role/structural/column_base",
        "column_shaft"
        | "slender_brass_post"
        | "ivory_spindle"
        | "thin_iron_rod"
        | "fluted_classical_column"
        | "fluted_dark_column" => "by_role/structural/column_shaft",
        "corbel_bracket" | "gilded_bracket" => "by_role/structural/corbel_bracket",
        "arch_trim" | "wooden_bridge_slats" | "pergola_beam_roof" => "by_role/structural/arch_trim",
        "railing_grille"
        | "wrought_iron_grille"
        | "industrial_catwalk_grate"
        | "verdigris_grille"
        | "timber_truss_frame"
        | "window_mullion_trellis"
        | "verdigris_shutter_vent" => "by_role/structural/railing_grille",
        "shutter_louver" => "by_role/structural/shutter_louver",
        "roof_finial"
        | "delicate_finial"
        | "orb_finial"
        | "stone_finial_orb"
        | "copper_spire_finial"
        | "patina_spire_finial"
        | "ivory_spire"
        | "gothic_stone_spike" => "by_role/structural/roof_finial",
        "chimney_cap" | "terracotta_chimney_pot" => "by_role/structural/chimney_cap",
        "empty_shelf" | "empty_bookshelf" | "modular_bookshelf" => {
            "by_role/surface_face/empty_shelf"
        }
        "wood_panel"
        | "oak_cabinet_side"
        | "rustic_wood_panel"
        | "dark_framed_wainscot"
        | "birch_craft_panel"
        | "wood_louver_shutter"
        | "acoustic_wood_tile"
        | "solid_shutter_planter"
        | "coffered_luxury_shutter"
        | "shoji_paper_screen" => "by_role/surface_face/wood_panel",
        "metal_plate_vent"
        | "industrial_breaker_plate"
        | "dark_iron_counter"
        | "metal_vent_hatch" => "by_role/surface_face/metal_plate_vent",
        "parquet_tile" | "framed_stone_tile" | "banded_cobble_tile" | "wood_parquet_or_band" => {
            "by_role/surface_face/parquet_tile"
        }
        "woven_mat" | "rope_crate_tatami" | "thatch_tatami" | "rattan_tatami_parquet" => {
            "by_role/surface_face/woven_mat"
        }
        "carved_relief"
        | "carved_stone_capital"
        | "gothic_frieze_stone"
        | "ornate_keystone"
        | "concentric_stone_relief"
        | "dark_gothic_relief"
        | "neoclassical_marble_frieze" => "by_role/surface_face/carved_relief",
        "hanging_lamp" | "brass_lamp_bell" | "floating_orb_lamp" | "medieval_lantern"
        | "cyan_magic_lantern" => "by_role/lighting_heat/hanging_lamp",
        "standing_lamp"
        | "modern_tube_lamp"
        | "table_lantern"
        | "taper_candle"
        | "warm_frosted_lamp_globe"
        | "pearl_modern_lamp"
        | "cool_modern_panel_light" => "by_role/lighting_heat/standing_lamp",
        "hearth_glow" | "brazier_bowl" | "fireplace_logs" | "amber_organic_glow" => {
            "by_role/lighting_heat/hearth_glow"
        }
        "seat_surface" | "ornate_chair_arm" | "low_bench_cushion" | "chair_back_arm" => {
            "by_role/furniture_prop/seat_surface"
        }
        "table_top"
        | "solar_glass_counter"
        | "bamboo_frame_table"
        | "hearth_oven"
        | "rustic_stove"
        | "pedestal_table_top" => "by_role/furniture_prop/table_top",
        "container_basin"
        | "sink_basin"
        | "basin_sink"
        | "planter_pot"
        | "mug_planter"
        | "ceramic_vase"
        | "wooden_planter_barrel"
        | "tavern_cask"
        | "small_stone_urn" => "by_role/furniture_prop/container_basin",
        "reading_desk"
        | "reading_stand"
        | "alchemy_coffee_set"
        | "drafting_map_table"
        | "vintage_cabinet_speaker" => "by_role/furniture_prop/reading_desk",
        "wheel_pulley" | "sawblade_machinery" => "by_role/mechanical_industrial/wheel_pulley",
        "pipe_rod"
        | "pipe_flange"
        | "pipe_reducer"
        | "copper_pipe"
        | "verdigris_pipe"
        | "hanging_chain_cable"
        | "thin_iron_pole" => "by_role/mechanical_industrial/pipe_rod",
        "valve_switch" | "faucet_handle_valve" | "wall_faucet_hook" => {
            "by_role/mechanical_industrial/valve_switch"
        }
        "gauge_panel" | "sensor_console_face" | "cannon_pipe_port" | "steampunk_machine_box" => {
            "by_role/mechanical_industrial/gauge_panel"
        }
        "foliage_moss" | "roof_moss_cushion" => "by_role/nature_organic/foliage_moss",
        "crystal_spike" | "magic_crystal_accent" | "icicle_stalactite_spike" => {
            "by_role/nature_organic/crystal_spike"
        }
        _ => "by_role/structural/arch_trim",
    }
}

/// Strip `waxed_` and copper oxidation prefixes (`exposed_` / `weathered_` / `oxidized_`)
/// to map any copper variant onto its canonical base hero/family name.
pub(super) fn canonical_copper_base(raw_name: &str) -> (String, bool, Option<&'static str>) {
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
pub(super) fn apply_material_family_fallbacks(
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
        let hero_opt = heroes.get(c_base.as_str()).or_else(|| {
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
        let col = raw_name
            .strip_suffix("_glazed_terracotta")
            .unwrap_or("colored");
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
                metaphor_zh: "比外墙内退 0.5 格形成天然窗洞进深阴影，混搭双色可拼哥特彩绘花窗！"
                    .to_string(),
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
                metaphor_zh: "多层叠放可制造彩色景深渐变雾效，背后藏灯可作彩色发光灯箱！"
                    .to_string(),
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
                metaphor_zh: format!(
                    "无缝细腻去皮{}直纹墙面/横梁/现代护墙板（比木板更顺滑无接缝）！",
                    wzh
                ),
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
        if raw_name == format!("{}_hanging_sign", wkey)
            || raw_name == format!("{}_wall_hanging_sign", wkey)
        {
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
                metaphor_zh: format!(
                    "双铁链垂吊{}极薄木牌：作酒馆招牌、屋檐垂帘、中式牌匾或灯笼翼片！",
                    wzh
                ),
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

pub(super) fn parse_patches_into(
    raw: &str,
    source_label: &str,
    map: &mut HashMap<String, ExternalAffordancePatch>,
) {
    let root: Value = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(err) => {
            eprintln!(
                "[ouranix][affordance] warning: failed to parse top-level JSON in {}: {}",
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
            "[ouranix][affordance] warning: expected 'entries' array in {}",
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
                    "[ouranix][affordance] warning: skipping malformed entry #{} in {}: {}",
                    idx_item, source_label, err
                );
            }
        }
    }
}

pub(super) fn external_patches_stamp(assets_dir: &Path, library_dir: &Path) -> u64 {
    let p0 = assets_dir.join("block_affordances.json");
    let p1 = library_dir.join("custom_affordances.json");
    file_mtime_stamp(&p0) ^ file_mtime_stamp(&p1).rotate_left(7)
}

/// Per-entry tolerant external affordance patch loader:
/// 1) Baked-in `include_str!("../assets/block_affordances.json")` (guaranteed even without external assets/)
/// 2) Hot-override from `<assets_dir>/block_affordances.json`
/// 3) User/corpus override from `<library_dir>/custom_affordances.json`
pub(super) fn load_external_patches(
    assets_dir: &Path,
    library_dir: &Path,
) -> (HashMap<String, ExternalAffordancePatch>, u64) {
    let mut map = HashMap::new();
    parse_patches_into(
        EMBEDDED_BLOCK_AFFORDANCES_JSON,
        "embedded:block_affordances.json",
        &mut map,
    );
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
