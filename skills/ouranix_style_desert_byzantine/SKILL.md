---
name: ouranix_style_desert_byzantine
description: >-
  Standalone Ouranix Pro architectural skill for Desert, Silk Road, Islamic & Byzantine Minecraft Java builds (1.20.1–26.3, default 1.21.11):
  bulbous onion domes, pendentive dome clusters, tapered minarets, deep horseshoe/ogee iwan portals, Chahar Bagh four-part water courtyards,
  mashrabiya lattices, glazed mosaic tilework, terraced desert cliff casbahs, and date-palm oases
  (荒漠古城、丝路、伊斯兰、拜占庭、洋葱顶、宣礼塔、水院、花窗、绿洲宫殿).
---

# Ouranix Style · 荒漠 / 丝路 / 伊斯兰与拜占庭建筑专精

100% 独立的 **Ouranix Pro MCP** 风格专精技能，专精饱满洋葱顶、拜占庭帆拱穹顶群、深凹 *Iwan* 门龛、四分水院与阶梯绿洲丝路古城。

---

## 一、独立运行准则与双模式自适应

> **最高优先级硬性规定（用户要求绝对优先）**：当本 Skill 中的任何默认规范、风格比例、配色习惯或流程步骤与**用户的明确要求**发生冲突时，**一律以用户要求为准**——严禁用 Skill 中的建议否决或擅自改写用户的明确指令（仅系统安全与合法合规边界除外）。

0. **主动上网查真实资料、以实图定比例（不死套数值）**：动工前只要环境具备联网搜索/浏览能力，先多上网查阅拜占庭帆拱穹顶、波斯/伊斯兰四分水院、丝路绿洲古城与夯土民居的真实照片、立面比例与花纹构造；下方尺寸与配方作为 MC 体素翻译参考而非死教条，应随真实参考与体量弹性调整；不确定参数先调 `ouranix_discover_tools(tool, kind)`，建筑写入必传 `part_id`。
1. **双模式自动切换**：
   - **生存接地模式**（提生存/手撸/BOM/逐层说明书/原存档写回或未授权特效）：砂岩拱券/宣礼塔/崖城露台实石落地、`replace_blocks` 设 `exclude_gravity=true`、水渠实底防渗、跑 `audit_interior`+`audit_floating` 验 `0.6×1.8` 拱廊与旋梯、**禁用 `ouranix_spawn_display_entities`**。
   - **色彩流艺术模式**（提色彩流/渐变/烘培光影/展示微雕）：启用 CIELAB + `directional_light`/`baked_ao` 绘烈日暖金与拱龛冷影、允许飘逸丝绸布幔与反重力垂藤、按 `tag` 用 `ouranix_spawn_display_entities` 雕斜篷/铜灯/星月纹章。
   - **按需红线**：未获明确许可严禁放自定义头颅（`player_head`）或自绘材质包（`paint_resource_pack`）。
2. **渐进审图与版本纪律**：每完成水院底盘、*Iwan* 门楼、穹顶群或宣礼塔即拍 `capture_camera(quality="vanilla"|"cinematic")` 用 `read_file` 审明度对比与花窗倒影。默认 **`1.21.11`**（兼容 `1.20.1/1.21.1/26.3`），棕榈叶必 `persistent=true`；**严禁臆造非法 ID**（无 `sandstone_fence`/`marble_block`/`cut_sandstone_stairs`/`quartz_wall`/`polished_granite_wall`）：
   - `1.21.11/26.3`：`iron_chain`/`copper_lantern`/`copper_bars` + `smooth_sandstone`/`resin_bricks`/`bamboo_trapdoor` + `cyan_glazed_terracotta`/`lapis_block`/`prismarine_bricks`；
   - `1.21.1`：`chain`/`lantern`/`iron_bars` + `mud_bricks`/`bamboo_trapdoor`；
   - `1.20.1`：`chain`/`lantern`/`iron_bars` + `mud_bricks`/`oak_trapdoor`。
3. **收口与停止规则**：验收后 `ouranix_resolve_world` → `ouranix_save_world`；用户要求停止或直接导出时立刻保存/导出。

---

## 二、建筑解剖与尺度铁律

1. **洋葱顶与拜占庭帆拱穹顶群**：
   - **洋葱穹顶**：开窗鼓座高 `H_drum` : 鼓腹高 `H_bulb` = **`1 : 1.5~1.8`**，最大腹径超鼓座半径 **`15~28%`**，底微收颈、顶翻 S 形反曲尖接金色刹尖（*Alem*）；
   - **拜占庭帆拱群**：中央扁穹顶直径 `D` + 两侧级联半穹顶 `0.55 D` + 底部一圈连续窄窗，外墙 **`2` 层白石 + `1` 层红砖**水平叠带。
2. **深凹 *Iwan* 门龛与三大拱券**：门楼外框（*Pishtaq*）高出两翼 `4~7` 格，**内部拱龛深凹 `3~5` 格**并做阶梯 *Muqarnas* 叠涩；按地域选半圆拱、内收喉口马蹄拱（*Horseshoe*）或波斯反曲尖拱（*Ogee*）。
3. **宣礼塔（*Minaret*）**：方厚石基 → 八角/圆微收分细塔身（高宽比 **`5:1 ~ 7:1`**），中上设 `1~2` 道外挑 `1~2` 格雕花环形阳台（*Sherefe*，双层倒梯托出），内通旋梯。
4. **四分水院（*Chahar Bagh*）**：十字窄石水渠（宽 `2~3`、深 `1` 格）汇入中央八角喷泉；**四周深挑拱廊阴影面积占 `35~45%`**，下沉 `0.5` 格花坛植绿篱果丛。
5. ***Mashrabiya* 花窗与阶梯崖城（*Casbah*）**：外墙克制开窗，用活板门/对拼楼梯星洞/`copper_grate` 遮阳透光；崖城沿等高线退台，下层平顶即上层院落与阶道，禁实心石墩。

---

## 三、4 套地域色板（CIELAB Hex × MC 1.21.11）

1. **撒马尔罕松石鎏金**：`["#1B3B6F","#1F8A8C","#D6A849","#E9D9B4"]` — `smooth_sandstone`/`cut_sandstone`/`birch_planks` + 深蓝釉 `lapis_block`/`blue_terracotta`/`blue_glazed_terracotta` + 穹顶金饰 `prismarine_bricks`/`oxidized_copper`/`cyan_glazed_terracotta`/`warped_planks`/`gold_block`/`honeycomb_block`/`yellow_terracotta`。
2. **君士坦丁堡红砖白石拜占庭**：`["#4A2E2B","#A4553E","#C9B99B","#EFECE4"]` — 红白叠带 `bricks`/`terracotta`/`granite` 交替 `calcite`/`smooth_quartz`/`diorite` + 铅灰穹顶 `exposed_copper`/`weathered_copper`/`tuff_bricks` + 室内金箔 `yellow_terracotta`/`gold_block`/`ochre_froglight`。
3. **红砂岩崖城与玫瑰土坯（佩特拉/Casbah）**：`["#4E2A22","#9D4B33","#D27948","#E6B98A"]` — `red_nether_bricks`/`brown_terracotta` → `red_sandstone`/`smooth_red_sandstone`/`resin_bricks`/`orange_terracotta` + `packed_mud`/`mud_bricks`/`terracotta`/`stripped_acacia_log` + `red_carpet`/`magenta_wool`/`campfire[lit=true]`。
4. **月光绿洲象牙水院（阿尔罕布拉）**：`["#2B3A42","#5A8F76","#D9CDB8","#F4EFE6"]` — `calcite`/`smooth_quartz`/`end_stone_bricks`/`white_terracotta` + 碧玉水渠 `cyan_terracotta`/`prismarine`/`water` + 椰枣灯光 `jungle_log`/`stripped_jungle_log`/`jungle_leaves[persistent=true]`/`moss_block`/`sea_lantern`/`copper_lantern`/`candle[candles=3,lit=true]`。

---

## 四、Ouranix 工具速查与 6 大反模式

**核心工具配方**：
- 洋葱顶/反曲亭顶：`build_structure(kind="parametric_roof", footprint="ellipse"|"polygon", profile="onion"|"ogee", curvature=0.95, roof="prismarine_bricks", trim="gold_block", auto_subblocks=true)`；
- 帆拱穹顶/马蹄拱廊/花窗：`parametric_vault(vault_type="dome"|"barrel"|"rose_tracery", arch_profile="horseshoe"|"ogee"|"semicircular", oculus_radius=2.0)`；
- 斜向巴扎/沙漠渡槽：`build_rotated(yaw=30, watertight=true, anti_alias=true)` + `sculpt_curve(curve_type="catmull_rom", cross_section="arch_rib", support_pillars_every=7)`；
- 烈日暖金与冷影：`replace_blocks(solve_palette_only=true)` → `gradient_mode="directional_light", sun_dir=[0.6,0.7,0.35], only_exposed=true`；*Muqarnas* 门龛与瓜棱穹顶用 `eval_sculpt`（Rhai）或 `scripts/ouranix_canvas.py`。

**6 大致命反模式**：
1. ❌ 纯单色平面砂岩盒（必设 `3~5` 格深凹 *Iwan* 阴龛、拱廊退台与松石/青金釉带）；
2. ❌ 圆锥或扁球假洋葱顶（必有开窗鼓座、下收颈口、腹径外鼓 `15~28%` 与反曲刹尖）；
3. ❌ 屋顶正中孤立一颗大球（须“主穹顶 + 级联半穹顶 + 细高宣礼塔”构天际线）；
4. ❌ 沙漠建筑糊现代通透大玻璃幕墙（改窄高马蹄窗与 *Mashrabiya* 镂空花窗）；
5. ❌ 绿洲种橡树配直角泳池（改弯曲 `jungle_log` 椰枣棕榈 + `cocoa[age=2]` 与窄石十字水渠）；
6. ❌ 崖壁 *Casbah* 下糊实心砂岩高墩（必须沿等高线阶梯退台与深拱石库）。

---

## 五、4 步建造流与参考手册路由

1. **Step 1 · 沙丘崖壁与绿洲水脉**：塑台地/谷地，落四分水院水渠、中央八角喷泉与退台 → 拍 `vanilla` 验高差。
2. **Step 2 · 拱廊、深凹 *Iwan* 与叠带主墙**：`parametric_vault` 建马蹄/反曲拱廊与红白叠带墙，雕 `3~5` 格深凹 *Iwan* → 截图验明暗。
3. **Step 3 · 穹顶群、宣礼塔、花窗与巴扎**：`parametric_roof(profile="onion")` + `eval_sculpt` 筑主次穹顶群与宣礼塔，嵌 *Mashrabiya*、釉星纹、商队布棚与室内软榻。
4. **Step 4 · 烈日冷影涂装与终审**：`replace_blocks(gradient_mode="directional_light"|"baked_ao")` → `vanilla`+`cinematic`（生存跑 `audit_interior`/`audit_floating`）→ `resolve_world` → `save_world`。

| 阶段 / 需求 | 路径 | 核心内容 |
| :--- | :--- | :--- |
| **建筑解剖与室内精装** | [references/architecture-anatomy.md](./references/architecture-anatomy.md) | 洋葱顶与帆拱剖面、宣礼塔、三大拱券、*Iwan* 叠涩、花窗、水院与 1.21.11 室内 |
| **Ouranix 工具与 Rhai 配方** | [references/ouranix-recipes.md](./references/ouranix-recipes.md) | JSON 参数模板、*Muqarnas* *Iwan* 与瓜棱洋葱顶 Rhai 脚本及按需展示实体 |
| **高速 Python 体素库** | [scripts/ouranix_canvas.py](./scripts/ouranix_canvas.py) | 大型丝路崖壁古城/四分水院宫殿群的 `OuranixCanvas` 写入工具 |
