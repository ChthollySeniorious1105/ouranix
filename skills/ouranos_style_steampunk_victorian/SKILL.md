---
name: ouranos_style_steampunk_victorian
description: >-
  Standalone Ouranos v1.0.0 Pro architectural skill for Steampunk & Victorian Industrial Minecraft Java builds (1.20.1–26.3, default 1.21.11): oxidized copper-brass pipe networks, riveted steam boilers, clockwork gear facades, Victorian red-brick clocktowers, cast-iron glass conservatory domes, elevated steam viaducts, airship sky-docks, and steam plumes. Triggers: 蒸汽朋克、维多利亚工业、飞艇船坞、齿轮钟楼、铜管锅炉、铸铁温室、蒸汽高架桥.
---

# Ouranos Style · 蒸汽朋克与维多利亚工业建筑专精 (v1.0.0 Pro)

本技能为 **100% 独立可安装** 的 Ouranos v1.0.0 Pro 风格专精包（无需依赖任何其他基础技能），专注在 Minecraft Java（`1.20.1 / 1.21.1 / 1.21.11 / 26.3`，默认 **`1.21.11`**）中打造兼具重工业机械张力与维多利亚复古优雅比例的蒸汽朋克建筑群。

---

## 一、独立运行准则与双模式自适应（Standalone Ouranos v1.0.0 Rules）

### 1. 自动识别用户意图并切换双创作模式
- **写实生存接地模式**（用户提及生存、可手撸、BOM 材料表、乐高逐层建造说明书、原存档写回时）：
  - 所有蒸汽主管、高架蒸汽桥与飞艇登艇栈桥必须有真实承重柱墩与斜撑落地；
  - 调用 `ouranos_replace_blocks` 求解色带时务必设 `exclude_gravity=true`，杜绝混凝土粉/沙砾悬空塌方；
  - 终检运行 `ouranos_inspect_region(mode="audit_interior" | "audit_floating" | "material_list")` 核验 `0.6×1.8` 走道、天桥护栏与旋梯防碰头净空；
  - **默认禁用 `ouranos_spawn_display_entities`**，仅在用户明确书面授权时按需启用。
- **色彩流艺术表现模式**（用户提及色彩流、CIELAB 色号渐变、烘培光影、创意展演、展示实体微雕时）：
  - 主动调用 `ouranos_replace_blocks(solve_palette_only=true)` + `gradient_mode="baked_ao" | "directional_light"` 绘出屋檐煤烟熏黑与红铜→铜绿的绘画级氧化过渡；
  - 自由雕琢反重力顺风蒸汽羽流（`cobweb` + 渐淡玻璃/羊毛）、外悬齿轮连杆、藤蔓与按钮/活板门铆钉微雕（勿用 `audit_floating` 误删刻意设计的蒸汽云团）；
  - 主动调用 `ouranos_spawn_display_entities` 制作倾斜黄铜钟针、超细旋转齿轮辐条与发光维多利亚金属厂牌。

### 2. 边建边看、版本纪律与原子收口
- **双着色器渐进验图**：每落完一个结构阶段（基座/高架 → 主墙与孟莎/温室顶 → 管道/齿轮/飞艇），立即调用 `ouranos_capture_camera`——先用 `quality="vanilla"` 无滤镜审红砖、深板岩与四阶氧化铜的明度阶梯，再用 `quality="cinematic"` 审锅炉火光与蒸汽氛围。
- **MC 多版本方块红线（默认 `1.21.11`）**：
  - 未指定版本默认 `1.21.11`；指定旧版时显式传 `mc_version` 给 `ouranos_new_world` / `ouranos_set_mc_version`：

| 目标版本 | 标志性工业锁链与栅栏 | 铜系机械与灯具 | 暖砖与深石结构 |
| :--- | :--- | :--- | :--- |
| **`1.21.11 / 26.3`**（默认） | `iron_chain`、`copper_chain`、`copper_bars` | `copper_grate`、`copper_bulb`、`copper_lantern`、`copper_chest` | `resin_bricks`、`tuff_bricks`、`deepslate_tiles` |
| **`1.21.1`** | `chain`、`iron_bars` | `copper_grate`、`copper_bulb`、`lantern`、`barrel` | `bricks`、`tuff_bricks`、`deepslate_tiles` |
| **`1.20.1`** | `chain`、`iron_bars` | `cut_copper`、`ochre_froglight`、`lantern`、`barrel` | `bricks`、`stone_bricks`、`deepslate_tiles` |

  - **严禁臆造任何不存在的原版方块 ID**（如 `brass_block`、`polished_andesite_wall`、`smooth_stone_stairs`、`cut_copper_wall`、`brick_fence`）。
- **收尾闭环与停手原则**：验收通过后必跑 `ouranos_resolve_world`（自动接顺楼梯拐角、墙柱、铜铁栏杆与水下态）→ `ouranos_save_world`；用户喊停（**Stop Means Stop**）立即收口交付。

---

## 二、蒸汽朋克与维多利亚工业建筑解剖与尺度铁律

1. **三段式工业立面与 5 层景深**：
   - 严格保持 **砖石重型基座 : 铸铁拱廊主墙 : 氧化铜孟莎/玻璃穹顶 = `1 : 1.4 : 1.1`**；
   - 外立面拉出 `5` 层立体景深：外露蒸汽主管/扶壁柱（`0`）→ 铸铁外挑天桥与栏杆（`+1`）→ 红砖壁柱与拱券窗框（`+2`）→ 工业格子窗与铜格栅百叶（`+3`）→ 暖光锅炉/旋转齿轮内景（`+4`）。
2. **巨型齿轮机械立面尺度**：
   - 半径 `R = 5~14` 格，齿数 `N = 8~16`，齿深 `1.5~2.5` 格，轮厚 `2~3` 格；
   - 必须包含 **凸出中心轴毂 + 镂空 `4/6/8` 辐条 + 外圈铆钉按钮**；相邻啮合双齿轮中心距 `≈ R1 + R2 + 1.2` 且角度错开半齿距。
3. **蒸汽管道与铆钉锅炉比例**：
   - 主干管径 `3×3`（切角八边/圆形），每隔 `4~6` 格套一圈外凸 `polished_deepslate` / `chiseled_copper` 法兰环并配 `grindstone` / `lever` 阀门；支管用 `2×2` 或 `1×1` 铜块，末端接 `lightning_rod` / `copper_chain` 毛细管；
   - 卧式/立式锅炉罐体配铸铁鞍座、`polished_blackstone_button` 铆钉带与内凹 `iron_bars` 炉火观察口。
4. **维多利亚红砖钟楼与铸铁玻璃温室**：
   - 红砖钟楼高宽比 `3.5:1 ~ 4.5:1`，表盘直径占塔面宽 `60~70%`，四角突出深板岩壁柱，顶接四坡凹曲或双折孟莎铜顶 + 避雷针；
   - 铸铁温室以 `polished_deepslate` + `iron_bars` 作径向骨架肋（间距 `4~6` 格），嵌 `glass`/`light_gray_stained_glass` 穹顶与抬高气楼。
5. **高空飞艇船坞与齐柏林飞艇尺度**：
   - 硬式飞艇气囊长径比严格 **`3 : 1`**（如 `48 × 16 × 16`），表面每 `7~8` 格绕一圈黄铜/铜肋带，配十字尾翼与悬链下挂木铜吊舱；
   - 停泊塔顶距地高 `>= 36` 格，设双层外挑 `copper_grate` 登艇栈桥与悬链线缆索锚固。

---

## 三、4 套考据时代与情绪色板（CIELAB Hex + 合法 MC 1.21.11 方块，零禁色）

### 1. 雾都红砖与氧化铜（London Brass & Patina Foundry）
- **适用题材**：经典维多利亚炼铜厂、红砖大钟楼、蒸汽火车总站与雾都商行
- **CIELAB `gradient_stops`**：`["#2B262B", "#6D3B32", "#B86B43", "#5A9E8F"]`
- **基座与主墙**：`deepslate_tiles` + `tuff_bricks`（重基座）｜`bricks` + `granite` + `resin_bricks` + `terracotta`（风化红砖墙）
- **屋顶与点缀**：`copper_block` → `exposed_copper` → `weathered_copper` → `oxidized_copper` + `prismarine_bricks`｜`raw_gold_block` + `copper_bulb` + `ochre_froglight`

### 2. 煤烟铸铁与琥珀炉火（Coal-Soot Ironworks & Furnace Glow）
- **适用题材**：高炉冶炼厂、蒸汽机车库、煤铁船厂与地下锅炉城
- **CIELAB `gradient_stops`**：`["#1A1B20", "#3F4147", "#7D6A56", "#F0A848"]`
- **基座与主墙**：`polished_blackstone_bricks` + `polished_deepslate` + `basalt`（铸铁骨架）｜`tuff_bricks` + `mud_bricks` + `gray_terracotta`（烟熏厂墙）
- **机械与火光**：`blast_furnace` + `anvil` + `iron_bars` + `copper_grate`｜`campfire[lit=true]` + `shroomlight` + `orange_stained_glass`

### 3. 天空之城黄铜船坞（Aether Brass & Ivory Skyport）
- **适用题材**：云端飞艇母港、皇家天文台、高空停泊塔与空中轨道站
- **CIELAB `gradient_stops`**：`["#3E352F", "#8E6F4E", "#D6B06C", "#ECE6D8"]`
- **构架与黄铜**：`dark_oak_planks` + `stripped_spruce_log`（木桁架）｜`raw_gold_block` + `honeycomb_block` + `copper_block` + `yellow_terracotta`（黄铜）
- **蒙皮与航标**：`calcite` + `smooth_quartz` + `white_wool`（艇囊蒙皮与白石基座）｜`cyan_stained_glass` + `copper_lantern`（航标信号灯）

### 4. 维多利亚植物温室与蓝灰雾岚（Victorian Conservatory & Slate Mist）
- **适用题材**：水晶宫式铸铁玻璃穹顶、蒸汽植物暖房与蒸汽浴场
- **CIELAB `gradient_stops`**：`["#262D38", "#506473", "#8BA8A8", "#DDE8E4"]`
- **骨架与弧穹**：`polished_deepslate` + `deepslate_brick_wall`（铸铁廊柱）｜`oxidized_cut_copper` + `warped_planks` + `cyan_terracotta`（冷青铜拱肋）
- **玻璃与绿植**：`tinted_glass` + `light_gray_stained_glass` + `white_stained_glass`｜`moss_block` + `azalea_leaves[persistent=true]` + `flowering_azalea_leaves[persistent=true]`

---

## 四、Ouranos v1.0.0 核心工具速查（Quick Recipes）

- **维多利亚孟莎铜顶**：`ouranos_build_structure(kind="parametric_roof", footprint="rect", roof_type="mansard", profile="concave", roof="weathered_cut_copper", trim="polished_deepslate", auto_subblocks=true)`
- **铸铁温室穹顶 / 钟楼 12 刻表盘**：`ouranos_build_structure(kind="parametric_vault", vault_type="dome" | "rose_tracery", arch_profile="semicircular", sides=12, web="light_gray_stained_glass", rib="polished_deepslate")`
- **斜向蒸汽高架桥 / 倾斜引擎短舱**：`ouranos_build_rotated(kind="bridge_span" | "pitched_hall" | "cylinder", yaw=25, watertight=true, anti_alias=true)`
- **弯曲氧化铜主管 & 悬链线锚缆**：`ouranos_sculpt_curve(curve_type="catmull_rom" | "catenary", points=[...], cross_section="circle" | loft_bounds=[...])`
- **一键 CIELAB 铜绿氧化 & 煤烟烘培**：先 `ouranos_replace_blocks(solve_palette_only=true, gradient_stops=[...])` 求解色带，再用 `gradient_mode="baked_ao"` + `only_exposed=true` + `mask` 精准涂装屋顶氧化与檐底烟熏
- **机械几何雕刻**：`ouranos_eval_sculpt`（Rhai 生成 3D 啮合齿轮、3:1 齐柏林飞艇与锅炉）或超大工业港区配合 `./scripts/ovox_studio.py` 分阶段 `flush`

---

## 五、蒸汽朋克建筑 6 大 AI 反模式避坑（Anti-Patterns）

1. **裸平红铜方盒子**：只拿纯 `copper_block` 糊光板墙，毫无铸铁肋骨、法兰铆钉、外挑天桥与烟熏压暗；必用深色铸铁框架划分柱间模数并分层退进。
2. **管道悬空穿模无支架**：蒸汽管孤零零飞过空中戳穿窗户；每 `4~6` 格须加外凸法兰环与落地/贴墙石墙铁砧托架。
3. **单层扁平“纸片齿轮”**：贴墙 1 格薄片毫无机械体量；必须做 `2~3` 格立体轮厚、凹陷镂空辐条、凸出中心轴毂与按钮铆钉。
4. **直筒香肠或方盒飞艇**：艇囊两端钝平且缺肋带与尾翼；必须按 `3:1` 椭球放样、绕黄铜绑带、配十字安定尾翼与悬链木铜吊舱。
5. **烟囱顶孤立插两块蜘蛛网**：须以隐藏 `campfire[lit=true]` 为烟源，用 `white_wool` → `white_stained_glass` → `light_gray_stained_glass` → `cobweb` 顺统一风向斜升渐散。
6. **外壳华丽、室内空洞暗黑**：工业建筑内部须落 `interior_structure` 钢格栅天桥（`copper_grate`）、旋转钢梯、锅炉炉膛暖火与仪表控制台。

---

## 六、4 步建造工作流与参考手册路由

1. **Step 1 · 立体场址与重型基座**：拉出运河驳岸、厂区鹅卵石街与高架桥 3 层高差，筑好 `deepslate_tiles`/`tuff_bricks` 拱墩与高架主梁；拍 `quality="vanilla"` 验体量。
2. **Step 2 · 砖铁主墙、孟莎顶与钟楼温室**：用 `parametric_roof` / `parametric_vault` 搭主厂房、大钟楼与铸铁玻璃穹顶，刻出 5 层景深拱窗与外挑走道；截图验剪影。
3. **Step 3 · 机械灵魂注入**：用 `sculpt_curve` 贯通主支蒸汽管网，用 `eval_sculpt` 雕刻 3D 啮合齿轮、铆钉锅炉与停泊飞艇，叠加室内精装与顺风蒸汽羽流。
4. **Step 4 · 铜绿烟熏涂装与双模式终审**：`ouranos_replace_blocks(gradient_mode="baked_ao")` 绘出檐底煤烟与屋顶氧化 → `vanilla` + `cinematic` 双审（生存模式跑 `audit_interior`/`audit_floating`）→ `ouranos_resolve_world` → `ouranos_save_world`。

| 阶段 / 需求 | 参考手册路径 | 核心内容 |
| :--- | :--- | :--- |
| **建筑解剖与室内精装** | [references/architecture-anatomy.md](./references/architecture-anatomy.md) | 孟莎顶剖面、铸铁穹顶、四级管网、锅炉烟羽、立体齿轮、飞艇船坞与 1.21.11 室内配方 |
| **Ouranos 工具与 Rhai 配方** | [references/ouranos-recipes.md](./references/ouranos-recipes.md) | 经源码核验的 JSON 参数模板、2 套 Rhai 脚本（3D 齿轮 + 齐柏林飞艇）与按需展示实体 |
| **高速 Python 体素库** | [scripts/ovox_studio.py](./scripts/ovox_studio.py) | 建造大型维多利亚工业城/高空船坞群落时的 `OvoxCanvas` 二进制流式写入工具 |
