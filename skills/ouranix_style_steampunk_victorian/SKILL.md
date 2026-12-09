---
name: ouranix_style_steampunk_victorian
description: >-
  Standalone Ouranix Pro architectural skill for Steampunk & Victorian Industrial Minecraft Java builds (1.20.1–26.3, default 1.21.11):
  oxidized copper-brass pipe networks, riveted steam boilers, clockwork gear facades, Victorian red-brick clocktowers,
  cast-iron glass conservatory domes, elevated steam viaducts, airship sky-docks, and wind-swept steam plumes
  (蒸汽朋克、维多利亚工业、飞艇船坞、齿轮钟楼、铜管锅炉、铸铁温室、蒸汽高架桥).
---

# Ouranix Style · 蒸汽朋克与维多利亚工业建筑专精

100% 独立的 **Ouranix Pro MCP** 风格专精技能，专精重工业机械张力与维多利亚复古比例的红砖钟楼、铸铁温室、铜管锅炉、齿轮立面、高架蒸汽桥与飞艇船坞。

---

## 一、独立运行准则与双模式自适应

> **最高优先级硬性规定（用户要求绝对优先）**：当本 Skill 中的任何默认规范、风格比例、配色习惯或流程步骤与**用户的明确要求**发生冲突时，**一律以用户要求为准**——严禁用 Skill 中的建议否决或擅自改写用户的明确指令（仅系统安全与合法合规边界除外）。

0. **主动上网查真实资料、以实图定比例（不死套数值）**：动工前只要环境具备联网搜索/浏览能力，先多上网查阅维多利亚车站、铸铁温室、工业钟楼、高架桥与蒸汽机械的真实建筑照片、立面比例与细节构造；下方尺寸与配方作为 MC 体素翻译参考而非死教条，应随真实参考与体量弹性调整；不确定参数先调 `ouranix_discover_tools(tool, kind)`，建筑写入必传 `part_id`。
1. **双模式自动切换**：
   - **生存接地模式**（提生存/手撸/BOM/逐层说明书/原存档写回或未授权特效）：蒸汽主管/高架桥/栈桥必有真实承重柱墩与斜撑落地、`replace_blocks` 设 `exclude_gravity=true`、跑 `audit_interior`+`audit_floating` 验 `0.6×1.8` 走道旋梯、**禁用 `ouranix_spawn_display_entities`**。
   - **色彩流艺术模式**（提色彩流/渐变/烘培光影/展示微雕）：启用 CIELAB + `baked_ao`/`directional_light` 绘煤烟熏黑与红铜→铜绿氧化过渡、允许顺风反重力蒸汽羽流与外悬齿轮铆钉、按 `tag` 用 `ouranix_spawn_display_entities` 做黄铜钟针/细辐条/厂牌。
   - **按需红线**：未获明确许可严禁放自定义头颅（`player_head`）或自绘材质包（`paint_resource_pack`）。
2. **渐进审图与版本纪律**：每完成基座高架、孟莎/温室顶或管道齿轮飞艇即拍 `capture_camera(quality="vanilla"|"cinematic")` 用 `read_file` 验红砖/深板岩/四阶氧化铜明度与炉火氛围。默认 **`1.21.11`**（兼容 `1.20.1/1.21.1/26.3`），树叶必 `persistent=true`；**严禁臆造非法 ID**（无 `brass_block`/`polished_andesite_wall`/`smooth_stone_stairs`/`cut_copper_wall`/`brick_fence`）：
   - `1.21.11/26.3`：`iron_chain`/`copper_chain`/`copper_bars`、`copper_grate`/`copper_bulb`/`copper_lantern`/`copper_chest`、`resin_bricks`/`tuff_bricks`/`deepslate_tiles`；
   - `1.21.1`：`chain`/`iron_bars`、`copper_grate`/`copper_bulb`/`lantern`/`barrel`、`bricks`/`tuff_bricks`/`deepslate_tiles`；
   - `1.20.1`：`chain`/`iron_bars`、`cut_copper`/`ochre_froglight`/`lantern`/`barrel`、`bricks`/`stone_bricks`/`deepslate_tiles`。
3. **收口与停机**：验收后 `ouranix_resolve_world` → `ouranix_save_world`；**Stop Means Stop**。

---

## 二、建筑解剖与机械尺度铁律

1. **三段式工业立面与 5 层景深**：**重基座 : 铸铁拱廊主墙 : 氧化铜孟莎/玻璃穹顶 = `1 : 1.4 : 1.1`**；5 层景深由外至内为外露蒸汽主管/扶壁（`0`）→ 外挑天桥栏杆（`+1`）→ 红砖壁柱拱窗框（`+2`）→ 工业格子窗与铜格栅百叶（`+3`）→ 锅炉/齿轮内景（`+4`）。
2. **立体齿轮机械立面**：半径 `R = 5~14` 格，齿数 `N = 8~16`，齿深 `1.5~2.5` 格，轮厚 `2~3` 格；必含**凸出轴毂 + 镂空 `4/6/8` 辐条 + 外圈铆钉按钮**；啮合双齿轮中心距 `≈ R1 + R2 + 1.2` 且错开半齿距。
3. **蒸汽管网与铆钉锅炉**：主干 `3×3` 切角管每 `4~6` 格套外凸 `polished_deepslate`/`chiseled_copper` 法兰环与 `grindstone`/`lever` 阀门，支管 `2×2`/`1×1` 末端接 `lightning_rod`/`copper_chain`；锅炉配铸铁鞍座、`polished_blackstone_button` 铆钉带与内凹 `iron_bars` 炉火窗。
4. **维多利亚红砖钟楼与铸铁温室**：钟楼高宽比 `3.5:1 ~ 4.5:1`，表盘占塔宽 `60~70%`，四角深板岩壁柱 + 孟莎铜顶避雷针；温室用 `polished_deepslate` + `iron_bars` 径向肋（距 `4~6` 格）嵌浅灰玻璃穹顶与抬高气楼。
5. **高空飞艇船坞与齐柏林飞艇**：气囊长径比严格 **`3:1`**（如 `48×16×16`），每 `7~8` 格绕黄铜肋带，配十字尾翼与悬链吊舱；停泊塔高 `>= 36` 格，设双层外挑 `copper_grate` 栈桥与悬链锚索。

---

## 三、4 套时代色板（CIELAB Hex × MC 1.21.11，零禁色）

1. **雾都红砖与氧化铜**：`["#2B262B","#6D3B32","#B86B43","#5A9E8F"]` — `deepslate_tiles`/`tuff_bricks` + `bricks`/`granite`/`resin_bricks`/`terracotta` + 四阶铜 `copper_block`→`oxidized_copper`/`prismarine_bricks` + `raw_gold_block`/`copper_bulb`/`ochre_froglight`。
2. **煤烟铸铁与琥珀炉火**：`["#1A1B20","#3F4147","#7D6A56","#F0A848"]` — `polished_blackstone_bricks`/`polished_deepslate`/`basalt` + `tuff_bricks`/`mud_bricks`/`gray_terracotta` + `blast_furnace`/`anvil`/`iron_bars`/`copper_grate` + `campfire[lit=true]`/`shroomlight`/`orange_stained_glass`。
3. **天空之城黄铜船坞**：`["#3E352F","#8E6F4E","#D6B06C","#ECE6D8"]` — `dark_oak_planks`/`stripped_spruce_log` + `raw_gold_block`/`honeycomb_block`/`copper_block`/`yellow_terracotta` + `calcite`/`smooth_quartz`/`white_wool` + `cyan_stained_glass`/`copper_lantern`。
4. **维多利亚温室与蓝灰雾岚**：`["#262D38","#506473","#8BA8A8","#DDE8E4"]` — `polished_deepslate`/`deepslate_brick_wall` + `oxidized_cut_copper`/`warped_planks`/`cyan_terracotta` + `tinted_glass`/`light_gray_stained_glass`/`white_stained_glass` + `moss_block`/`azalea_leaves[persistent=true]`/`flowering_azalea_leaves[persistent=true]`。

---

## 四、Ouranix 工具速查与 6 大反模式

**核心工具配方**：
- 孟莎铜顶：`build_structure(kind="parametric_roof", footprint="rect", roof_type="mansard", profile="concave", roof="weathered_cut_copper", trim="polished_deepslate", auto_subblocks=true)`；
- 温室穹顶/12刻表盘：`parametric_vault(vault_type="dome"|"rose_tracery", arch_profile="semicircular", sides=12, web="light_gray_stained_glass", rib="polished_deepslate")`；
- 斜向高架桥/引擎短舱：`build_rotated(kind="bridge_span"|"pitched_hall"|"cylinder", yaw=25, watertight=true, anti_alias=true)`；
- 弯曲铜管/悬链锚索：`sculpt_curve(curve_type="catmull_rom"|"catenary", cross_section="circle" | loft_bounds=[...])`；
- 氧化烟熏涂装与机械精雕：`replace_blocks(solve_palette_only=true)` → `gradient_mode="baked_ao", only_exposed=true`；立体齿轮与 3:1 飞艇用 `eval_sculpt`（Rhai）或 `scripts/ouranix_canvas.py`。

**6 大致命反模式**：
1. ❌ 裸平红铜方盒（必用深色铸铁肋骨分模数、加铆钉天桥与烟熏压暗）；
2. ❌ 管道悬空穿窗无支架（每 `4~6` 格加法兰环与落地/贴墙铁砧托架）；
3. ❌ 1 格薄片纸片齿轮（须 `2~3` 格立体轮厚、镂空辐条、凸轴毂与按钮铆钉）；
4. ❌ 直筒香肠/方盒飞艇（须 `3:1` 椭球放样、黄铜肋带、十字尾翼与悬链吊舱）；
5. ❌ 烟囱顶孤插两块蜘蛛网（藏 `campfire[lit=true]`，用 `white_wool`→`white_stained_glass`→`light_gray_stained_glass`→`cobweb` 顺风斜升渐散）；
6. ❌ 外壳华丽室内空洞（落 `interior_structure` 铜格栅天桥、旋梯、锅炉暖火与仪表台）。

---

## 五、4 步建造流与参考手册路由

1. **Step 1 · 立体场址与重型基座**：拉出运河驳岸、鹅卵石街与高架 3 层高差，筑拱墩主梁 → 拍 `vanilla` 验体量。
2. **Step 2 · 砖铁主墙、孟莎顶与钟楼温室**：`parametric_roof/vault` 搭厂房、钟楼与玻璃穹顶，刻 5 层景深拱窗与外挑走道 → 截图验剪影。
3. **Step 3 · 机械灵魂注入**：`sculpt_curve` 贯通管网、`eval_sculpt` 雕齿轮/锅炉/飞艇，叠加室内精装与顺风蒸汽羽流。
4. **Step 4 · 铜绿烟熏涂装与终审**：`replace_blocks(gradient_mode="baked_ao")` → `vanilla`+`cinematic`（生存跑 `audit_interior`/`audit_floating`）→ `resolve_world` → `save_world`。

| 阶段 / 需求 | 路径 | 核心内容 |
| :--- | :--- | :--- |
| **建筑解剖与室内精装** | [references/architecture-anatomy.md](./references/architecture-anatomy.md) | 孟莎顶、铸铁穹顶、四级管网、锅炉烟羽、立体齿轮、飞艇船坞与 1.21.11 室内 |
| **Ouranix 工具与 Rhai 配方** | [references/ouranix-recipes.md](./references/ouranix-recipes.md) | JSON 参数模板、3D 齿轮与齐柏林飞艇 Rhai 脚本及按需展示实体 |
| **高速 Python 体素库** | [scripts/ouranix_canvas.py](./scripts/ouranix_canvas.py) | 大型维多利亚工业城/船坞群的 `OuranixCanvas` 写入工具 |
