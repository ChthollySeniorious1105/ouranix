---
name: ouranos_style_desert_byzantine
description: >-
  Standalone Ouranos v1.0.0 Pro architectural skill for Desert, Silk Road, Islamic & Byzantine Minecraft Java builds (1.20.1–26.3, default 1.21.11): bulbous onion domes, pendentive dome clusters, tapered minarets, deep horseshoe/ogee iwan portals, Chahar Bagh four-part water courtyards, mashrabiya lattices, glazed mosaic tilework, terraced desert cliff casbahs, and date-palm oases. Triggers: 荒漠古城、丝路、伊斯兰、拜占庭、洋葱顶、宣礼塔、水院、花窗、绿洲宫殿.
---

# Ouranos Style · 荒漠 / 丝路 / 伊斯兰与拜占庭建筑专精 (v1.0.0 Pro)

本技能为 **100% 独立可安装** 的 Ouranos v1.0.0 Pro 风格专精包（无需依赖任何其他基础技能），专注在 Minecraft Java（`1.20.1 / 1.21.1 / 1.21.11 / 26.3`，默认 **`1.21.11`**）中打造饱满洋葱顶、拜占庭帆拱穹顶群、深凹 *Iwan* 门龛、四分水院与阶梯绿洲丝路古城。

---

## 一、独立运行准则与双模式自适应（Standalone Ouranos v1.0.0 Rules）

### 1. 自动识别用户意图并切换双创作模式
- **写实生存接地模式**（用户提及生存、可手撸、BOM 材料表、乐高逐层建造说明书、原存档写回时）：
  - 所有砂岩拱券、宣礼塔与阶梯崖城露台必须实石接地承重；
  - 调用 `ouranos_replace_blocks` 求解色带时务必设 `exclude_gravity=true`，彻底杜绝落沙/混凝土粉塌方；
  - 水院石渠底面做实体防渗层；终检运行 `ouranos_inspect_region(mode="audit_interior" | "audit_floating" | "material_list")` 核验 `0.6×1.8` 拱廊与宣礼塔旋梯；
  - **默认禁用 `ouranos_spawn_display_entities`**，仅在用户明确书面授权时按需启用。
- **色彩流艺术表现模式**（用户提及色彩流、CIELAB 色号渐变、烘培光影、创意展演、展示实体微雕时）：
  - 主动调用 `ouranos_replace_blocks(solve_palette_only=true)` + `gradient_mode="directional_light" | "baked_ao"` 绘出向阳暖金砂岩与深邃拱龛蓝紫冷影；
  - 自由雕琢反重力垂藤绿洲、飘逸彩色丝绸集市布幔、浮空花饰与按钮/活板门马赛克微雕（勿用 `audit_floating` 误删刻意设计的悬垂装饰）；
  - 主动调用 `ouranos_spawn_display_entities` 制作倾斜丝绸遮阳篷、悬吊黄铜马赛克彩灯与浮空星月纹章。

### 2. 边建边看、版本纪律与原子收口
- **双着色器渐进验图**：每完成水院底盘、*Iwan* 门楼、穹顶群或宣礼塔，立刻调用 `ouranos_capture_camera`——先用 `quality="vanilla"` 无滤镜审砂岩与松石/青金釉面明度对比，再用 `quality="cinematic"` 审斜阳穿 *Mashrabiya* 花窗与水渠倒影。
- **MC 多版本方块红线（默认 `1.21.11`）**：
  - 未指定版本默认 `1.21.11`；指定旧版时显式传 `mc_version` 给 `ouranos_new_world` / `ouranos_set_mc_version`：

| 目标版本 | 吊灯与镂空栏杆 | 砂岩 / 砖石 / 花窗核心 | 釉面与松石穹顶 |
| :--- | :--- | :--- | :--- |
| **`1.21.11 / 26.3`**（默认） | `iron_chain`、`copper_lantern`、`copper_bars` | `smooth_sandstone`、`resin_bricks`、`bamboo_trapdoor` | `cyan_glazed_terracotta`、`lapis_block`、`prismarine_bricks` |
| **`1.21.1`** | `chain`、`lantern`、`iron_bars` | `smooth_sandstone`、`mud_bricks`、`bamboo_trapdoor` | `cyan_glazed_terracotta`、`lapis_block`、`prismarine_bricks` |
| **`1.20.1`** | `chain`、`lantern`、`iron_bars` | `smooth_sandstone`、`mud_bricks`、`oak_trapdoor` | `cyan_glazed_terracotta`、`lapis_block`、`prismarine_bricks` |

  - **严禁臆造任何不存在的原版方块 ID**（如 `sandstone_fence`、`marble_block`、`cut_sandstone_stairs`、`quartz_wall`、`polished_granite_wall`）。
- **收尾闭环与停手原则**：验收通过后必跑 `ouranos_resolve_world`（自动接顺拱券楼梯、石墙与水下态，锁定棕榈叶 `persistent=true`）→ `ouranos_save_world`；用户喊停（**Stop Means Stop**）立即收口交付。

---

## 二、荒漠 / 伊斯兰与拜占庭建筑解剖与尺度铁律

1. **饱满洋葱顶与拜占庭帆拱穹顶群比例**：
   - **洋葱穹顶**：开窗鼓座高 `H_drum` : 饱满鼓腹高 `H_bulb` = **`1 : 1.5~1.8`**，最大腹径超出鼓座半径 **`15~28%`**，底微收颈、顶翻 S 形反曲尖并接金色弯月/莲花刹尖（*Alem*）；
   - **拜占庭帆拱穹顶群**：中央大扁穹顶直径 `D` + 两侧级联半穹顶 `0.55 D` + 底部一圈连续窄窗形成“悬浮光环”，外墙用 **`2` 层白石 + `1` 层红砖**水平叠带砌法。
2. **深凹 *Iwan* 门龛与三大拱券**：
   - 矩形门楼外框（*Pishtaq*）高出两翼廊墙 `4~7` 格，**内部拱龛必须向内深凹 `3~5` 格**，顶作阶梯状 *Muqarnas* 钟乳叠涩，在沙漠烈日下咬出厚重阴凉暗影；
   - 按地域选准半圆拱、内收喉口马蹄拱（*Horseshoe*）或波斯反曲尖拱（*Ogee*）。
3. **宣礼塔（*Minaret*）收分与挑台比例**：
   - 方形厚石基座 → 八角/圆形微收分细塔身，总高宽比 **`5:1 ~ 7:1`**；
   - 中上部设 `1~2` 道外挑 `1~2` 格的雕花环形阳台（*Sherefe*，下以双层倒梯叠涩托出），内通实步旋梯，顶收尖锥或小洋葱亭。
4. **四分水院（*Chahar Bagh*）荫水黄金配比**：
   - 十字轴线窄石水渠（宽 `2~3` 格、深 `1` 格）汇入中央八角多层喷泉池；
   - **四周深挑拱廊的阴凉面积须占庭院 `35~45%`**，下沉 `0.5` 格花坛植修剪绿篱与果丛。
5. **镂空花窗（*Mashrabiya*）与阶梯崖壁古城（*Casbah*）**：
   - 外墙严格克制开窗，用 `bamboo_trapdoor`/`oak_trapdoor`/对拼楼梯星洞/`copper_grate` 透光遮阳；
   - 崖壁沙漠古城沿等高线阶梯退台，**下层平顶露台即上层院落与盘升阶道**，严禁向下拉光板实心石墩。

---

## 三、4 套考据地域与情绪色板（CIELAB Hex + 合法 MC 1.21.11 方块，零禁色）

### 1. 撒马尔罕松石鎏金（Samarkand Turquoise & Lapis Gold）
- **适用题材**：丝路大清真寺、帖木儿经学院、苏丹穹顶宫殿与皇家水院
- **CIELAB `gradient_stops`**：`["#1B3B6F", "#1F8A8C", "#D6A849", "#E9D9B4"]`
- **主墙与釉框**：`smooth_sandstone` + `cut_sandstone` + `birch_planks`（暖沙基墙）｜`lapis_block` + `blue_terracotta` + `blue_glazed_terracotta`（门龛深蓝釉）
- **穹顶与金饰**：`prismarine_bricks` + `oxidized_copper` + `cyan_glazed_terracotta` + `warped_planks`｜`gold_block` + `raw_gold_block` + `honeycomb_block`

### 2. 君士坦丁堡红砖白石拜占庭（Byzantine Banded Brick & Marble）
- **适用题材**：圣索菲亚式帆拱大教堂、拜占庭帝国行宫与大拱廊广场
- **CIELAB `gradient_stops`**：`["#4A2E2B", "#A4553E", "#C9B99B", "#EFECE4"]`
- **红白叠带墙**：`bricks` + `terracotta` + `granite` 与 `calcite` + `smooth_quartz` + `diorite` 水平交替砌筑
- **穹顶与圣像**：`exposed_copper` + `weathered_copper` + `tuff_bricks`（铅灰色大穹顶）｜`yellow_terracotta` + `gold_block` + `ochre_froglight`（室内金箔马赛克）

### 3. 红砂岩崖城与玫瑰土坯（Petra Rose-Sandstone & Adobe Casbah）
- **适用题材**：佩特拉凿崖神殿、摩洛哥红土崖堡（*Casbah*）与丝路大巴扎
- **CIELAB `gradient_stops`**：`["#4E2A22", "#9D4B33", "#D27948", "#E6B98A"]`
- **崖墙与夯土**：`red_nether_bricks` + `brown_terracotta`（暗基）｜`red_sandstone` + `smooth_red_sandstone` + `resin_bricks` + `orange_terracotta`（玫瑰砂岩）
- **退台与织锦**：`packed_mud` + `mud_bricks` + `terracotta` + `stripped_acacia_log`｜`red_carpet` + `magenta_wool` + `campfire[lit=true]`

### 4. 月光绿洲象牙水院（Moonlit Oasis Ivory & Palm Jade）
- **适用题材**：阿尔罕布拉式月影水宫、绿洲椰枣园林与夜间星月驿站
- **CIELAB `gradient_stops`**：`["#2B3A42", "#5A8F76", "#D9CDB8", "#F4EFE6"]`
- **拱廊与水渠**：`calcite` + `smooth_quartz` + `end_stone_bricks` + `white_terracotta`（象牙拱廊）｜`cyan_terracotta` + `prismarine` + `water`（碧玉水渠）
- **椰枣与灯光**：`jungle_log` + `stripped_jungle_log` + `jungle_leaves[persistent=true]` + `moss_block`｜`sea_lantern` + `copper_lantern` + `candle[candles=3,lit=true]`

---

## 四、Ouranos v1.0.0 核心工具速查（Quick Recipes）

- **饱满洋葱顶与八角反曲亭顶**：`ouranos_build_structure(kind="parametric_roof", footprint="ellipse" | "polygon", profile="onion" | "ogee", curvature=0.95, roof="prismarine_bricks", trim="gold_block", auto_subblocks=true)`
- **拜占庭帆拱穹顶 / 马蹄拱廊 / 几何花窗**：`ouranos_build_structure(kind="parametric_vault", vault_type="dome" | "barrel" | "rose_tracery", arch_profile="horseshoe" | "ogee" | "semicircular", oculus_radius=2.0)`
- **斜向丝路巴扎街巷与沙漠石拱渡槽**：`ouranos_build_rotated(kind="pitched_hall" | "bridge_span", yaw=30, watertight=true, anti_alias=true)` + `ouranos_sculpt_curve(curve_type="catmull_rom", cross_section="arch_rib", support_pillars_every=7)`
- **一键烈日暖金与拱龛冷影渐变**：先 `ouranos_replace_blocks(solve_palette_only=true, gradient_stops=[...])` 求解色带，再以 `gradient_mode="directional_light"` + `sun_dir=[0.6, 0.7, 0.35]` + `only_exposed=true` 绘出强光冷影体积感
- **钟乳叠涩 *Iwan* 与瓜棱洋葱顶**：`ouranos_eval_sculpt`（Rhai 生成 4 格深 *Muqarnas* 门龛与八角窗鼓瓜棱穹顶）或超大绿洲古城配合 `./scripts/ovox_studio.py` 分阶段 `flush`

---

## 五、荒漠与拜占庭建筑 6 大 AI 反模式避坑（Anti-Patterns）

1. **纯单色平面砂岩火柴盒**：整栋楼只糊裸 `sandstone`，无 `3~5` 格深凹 *Iwan* 阴影龛、无拱廊退台、无松石/青金/鎏金釉面拼花；必靠明暗深龛与高饱和釉带点睛。
2. **圆锥或扁球“假洋葱顶”**：无开窗鼓座且缺乏下收颈口与中段外鼓；真洋葱顶腹径须外鼓 `15~28%`，顶端自然翻出反曲细尖与刹尖。
3. **孤立单颗大穹顶屋面**：平顶正中只杵一颗球；须以“中央主穹顶 + 两侧级联半穹顶/次穹顶 + 细高宣礼塔”构筑起伏天际线。
4. **现代通透落地大玻璃幕墙**：沙漠气候以遮阳蓄凉为魂，严禁糊大片透明 `glass`；应改为窄高马蹄窗与 *Mashrabiya* 镂空几何花窗。
5. **绿洲乱种橡树与直角水泥泳池**：改种弯曲细干椰枣棕榈（`jungle_log` + 放射下垂羽状叶 + `cocoa[age=2]` 枣串），水景做成窄石十字水渠与八角溢水喷泉。
6. **崖壁古城下方糊死实心沙岩高墩**：山地/峡谷 *Casbah* 严禁拉平地基糊实心墩；必须沿等高线阶梯退台、凿深拱石库并由折返石阶衔接。

---

## 六、4 步建造工作流与参考手册路由

1. **Step 1 · 沙丘崖壁与绿洲水脉基底**：塑出风蚀砂岩台地或绿洲谷地，先落定四分水院水渠、中央八角喷泉与退台标高；拍 `quality="vanilla"` 验高差咬合。
2. **Step 2 · 拱廊围合、深凹 *Iwan* 与叠带主墙**：用 `parametric_vault` 建马蹄/反曲拱廊与拜占庭红白叠带墙身，在主轴雕出 `3~5` 格深凹 *Iwan* 门楼；截图验虚实明暗。
3. **Step 3 · 穹顶群、宣礼塔、花窗与绿洲巴扎**：用 `parametric_roof(profile="onion")` 与 `eval_sculpt` 筑主次穹顶群与收分宣礼塔，嵌入 *Mashrabiya* 花窗、彩釉星纹、商队织锦布棚与室内软榻。
4. **Step 4 · 烈日冷影涂装与双模式终审**：`ouranos_replace_blocks(gradient_mode="directional_light" | "baked_ao")` 提亮向阳暖金并压深拱龛冷影 → `vanilla` + `cinematic` 双审（生存模式跑 `audit_interior`/`audit_floating`）→ `ouranos_resolve_world` → `ouranos_save_world`。

| 阶段 / 需求 | 参考手册路径 | 核心内容 |
| :--- | :--- | :--- |
| **建筑解剖与室内精装** | [references/architecture-anatomy.md](./references/architecture-anatomy.md) | 洋葱顶与帆拱剖面、宣礼塔、三大拱券、*Iwan* 叠涩、*Mashrabiya* 花窗、四分水院与 1.21.11 室内配方 |
| **Ouranos 工具与 Rhai 配方** | [references/ouranos-recipes.md](./references/ouranos-recipes.md) | 经源码核验的 JSON 参数模板、2 套 Rhai 脚本（*Muqarnas* *Iwan* + 瓜棱洋葱顶）与按需展示实体 |
| **高速 Python 体素库** | [scripts/ovox_studio.py](./scripts/ovox_studio.py) | 建造大型丝路崖壁古城/四分水院宫殿群时的 `OvoxCanvas` 二进制流式写入工具 |
