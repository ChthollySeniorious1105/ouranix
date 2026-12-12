---
name: ouranix_style_desert_byzantine
description: >-
  Standalone Ouranix architectural skill for Desert, Silk Road, Islamic & Byzantine Minecraft Java builds (1.20.1–26.3, default 1.21.11):
  bulbous onion domes, pendentive dome clusters, tapered minarets, deep horseshoe/ogee iwan portals, Chahar Bagh four-part water courtyards,
  mashrabiya lattices, glazed mosaic tilework, terraced desert cliff casbahs, date-palm oases,
  and programmable Rhai (`ouranix_eval_sculpt`) + `parametric_roof`/`parametric_vault` recipes
  (荒漠古城、丝路、伊斯兰、拜占庭、洋葱顶、宣礼塔、水院、花窗、绿洲宫殿).
---

# Ouranix Style · 荒漠 / 丝路 / 伊斯兰与拜占庭建筑专精参考

面向 **Ouranix MCP** 的独立风格专精参考，覆盖饱满洋葱顶、拜占庭帆拱穹顶群、深凹 *Iwan* 门龛、四分水院与阶梯绿洲丝路古城。

---

## 一、边界与双模式说明

> **用户意图优先**：本 Skill 提供的是丝路、伊斯兰与拜占庭建筑的比例、拱券构造词典与可选工具起点，不是硬性审美规则。任何默认比例、配色或工具路线与用户明确要求冲突时，以用户要求为准（仅合法方块 ID、物理落地与按需扩展开关除外）。需要瓜棱洋葱顶、*Muqarnas* 叠涩或帆拱曲面时，可直接用 `ouranix_eval_sculpt`（Rhai 旋转体/镜像/SDF）自由编写。

0. **真实参考与参数查询**：动工前如环境支持联网搜索，查阅拜占庭帆拱穹顶、波斯四分水院、丝路绿洲古城与夯土民居的实景照片往往更贴合题材；不确定参数先调 `ouranix_discover_tools(tool, kind)`，主体建筑写入建议携带 `part_id`。
1. **双模式与按需扩展开关**：
   - **生存接地模式**（提生存/手撸/BOM/逐层说明书/原存档写回或未授权特效）：砂岩拱券/宣礼塔/崖城露台实石落地、`replace_blocks` 设 `exclude_gravity=true`、水渠实底防渗、跑 `audit_interior` + `audit_floating` 验 `0.6×1.8` 拱廊旋梯、默认不调用 `ouranix_spawn_display_entities`。
   - **色彩流艺术模式**（提色彩流/渐变/烘培光影/展示微雕）：启用 CIELAB + `directional_light`/`baked_ao` 绘烈日暖金与拱龛冷影、丝绸布幔与垂藤，按 `tag` 点缀 `ouranix_spawn_display_entities`（斜篷/铜灯/星月纹章）。
   - **四条系统安全红线（禁止 / MUST NOT）**：未获用户明确授权，**禁止**调用 `export_world(patch_world_dir=...)` 原地改存档、**禁止**放置自定义 `player_head` 或调用 `paint_resource_pack` / `paint_block_texture`、**禁止**在生存模式下调用 `ouranix_spawn_display_entities`；**禁止**模型自行审批 `appeal_audit`（须由用户在 Studio 签发 `approval_token`）。其余艺术表达 100% 自由发挥。
2. **版本方块差异与收口**：默认 `1.21.11`（兼容 `1.20.1 / 1.21.1 / 26.3`），棕榈叶带 `persistent=true`，**禁止（MUST NOT）**臆造非法 ID（无 `sandstone_fence` / `marble_block` / `cut_sandstone_stairs` / `quartz_wall` / `polished_granite_wall`）：
   - `1.21.11 / 26.3`：`iron_chain`/`copper_lantern`/`copper_bars` + `smooth_sandstone`/`resin_bricks`/`bamboo_trapdoor` + `cyan_glazed_terracotta`/`lapis_block`/`prismarine_bricks`；
   - `1.21.1`：`chain`/`lantern`/`iron_bars` + `mud_bricks`/`bamboo_trapdoor`；
   - `1.20.1`：`chain`/`lantern`/`iron_bars` + `mud_bricks`/`oak_trapdoor`。
   - 分阶段拍 `capture_camera(quality="vanilla"|"cinematic")` 审图纠偏；用户要求停止或直接导出时立即 `resolve_world` → `save_world` 导出。

---

## 二、建筑解剖与尺度比例参考

1. **洋葱顶与拜占庭帆拱穹顶群**：
   - **洋葱穹顶**：开窗鼓座高 `H_drum` : 鼓腹高 `H_bulb` ≈ `1 : 1.5~1.8`，最大腹径常超鼓座半径 `15~28%`，底微收颈、顶翻 S 形反曲尖接金色刹尖（*Alem*）；
   - **拜占庭帆拱群**：中央扁穹顶直径 `D` + 两侧级联半穹顶 `0.55 D` + 底部一圈连续窄窗，外墙常用 `2` 层白石 + `1` 层红砖水平叠带。
2. **深凹 *Iwan* 门龛与三大拱券**：门楼外框（*Pishtaq*）高出两翼 `4~7` 格，内部拱龛深凹 `3~5` 格配阶梯 *Muqarnas* 叠涩；按地域选用半圆拱、内收喉口马蹄拱（*Horseshoe*）或波斯反曲尖拱（*Ogee*）。
3. **宣礼塔（*Minaret*）**：方厚石基 → 八角/圆微收分细塔身（高宽比约 `5:1 ~ 7:1`），中上设 `1~2` 道外挑 `1~2` 格雕花环形阳台（*Sherefe*，双层倒梯托出），内通旋梯。
4. **四分水院（*Chahar Bagh*）**：十字窄石水渠（宽 `2~3`、深 `1` 格）汇入中央八角喷泉；四周深挑拱廊阴凉面积常占 `35~45%`，下沉 `0.5` 格花坛植绿篱果丛。
5. ***Mashrabiya* 花窗与阶梯崖城（*Casbah*）**：外墙以活板门/对拼楼梯星洞/`copper_grate` 遮阳透光；崖城顺等高线退台，下层平顶自然成为上层院落与阶道。

---

## 三、4 套地域色板参考（CIELAB Hex × MC 1.21.11）

1. **撒马尔罕松石鎏金**：`["#1B3B6F","#1F8A8C","#D6A849","#E9D9B4"]` — `smooth_sandstone`/`cut_sandstone`/`birch_planks` + 深蓝釉 `lapis_block`/`blue_terracotta`/`blue_glazed_terracotta` + 穹顶金饰 `prismarine_bricks`/`oxidized_copper`/`cyan_glazed_terracotta`/`warped_planks`/`gold_block`/`honeycomb_block`/`yellow_terracotta`。
2. **君士坦丁堡红砖白石拜占庭**：`["#4A2E2B","#A4553E","#C9B99B","#EFECE4"]` — 红白叠带 `bricks`/`terracotta`/`granite` 交替 `calcite`/`smooth_quartz`/`diorite` + 铅灰穹顶 `exposed_copper`/`weathered_copper`/`tuff_bricks` + 室内金箔 `yellow_terracotta`/`gold_block`/`ochre_froglight`。
3. **红砂岩崖城与玫瑰土坯（佩特拉/Casbah）**：`["#4E2A22","#9D4B33","#D27948","#E6B98A"]` — `red_nether_bricks`/`brown_terracotta` → `red_sandstone`/`smooth_red_sandstone`/`resin_bricks`/`orange_terracotta` + `packed_mud`/`mud_bricks`/`terracotta`/`stripped_acacia_log` + `red_carpet`/`magenta_wool`/`campfire[lit=true]`。
4. **月光绿洲象牙水院（阿尔罕布拉）**：`["#2B3A42","#5A8F76","#D9CDB8","#F4EFE6"]` — `calcite`/`smooth_quartz`/`end_stone_bricks`/`white_terracotta` + 碧玉水渠 `cyan_terracotta`/`prismarine`/`water` + 椰枣灯光 `jungle_log`/`stripped_jungle_log`/`jungle_leaves[persistent=true]`/`moss_block`/`sea_lantern`/`copper_lantern`/`candle[candles=3,lit=true]`。

---

## 四、可选工具路径与常见走形提醒

**可选工具路径**（`eval_sculpt` Rhai 自由脚本与 `build_structure` 预设可自由混用）：
- **可编程雕刻（Rhai）**：*Muqarnas* 深凹门龛、瓜棱洋葱穹顶、旋转鼓座与帆拱曲面可直接用 `ouranix_eval_sculpt` 编写；大型古城配 `scripts/ouranix_canvas.py`。
- **可选预设起点**：洋葱顶/反曲亭顶 `parametric_roof(footprint="ellipse"|"polygon", profile="onion"|"ogee", curvature=0.95, auto_subblocks=true)`；帆拱穹顶/马蹄拱廊/花窗 `parametric_vault(vault_type="dome"|"barrel"|"rose_tracery", arch_profile="horseshoe"|"ogee"|"semicircular")`；斜向巴扎/沙漠渡槽 `build_rotated` + `sculpt_curve(cross_section="arch_rib")`；烈日暖金与冷影 `replace_blocks(gradient_mode="directional_light", sun_dir=[0.6,0.7,0.35], only_exposed=true)`。

**常见走形自查点**：纯平单色砂岩盒缺深凹 *Iwan* 与釉带 ｜ 扁球或圆锥假洋葱顶缺鼓座收颈与反曲刹尖 ｜ 孤立单穹顶缺级联半穹顶与宣礼塔呼应 ｜ 沙漠古城糊现代大玻璃幕墙 ｜ 绿洲种球形橡树配直角大泳池 ｜ 崖城下糊实心高砂岩墩。

---

## 五、推荐 4 步建造流与参考手册路由

1. **Step 1 · 沙丘崖壁与绿洲水脉**：塑台地/谷地，落四分水院水渠、中央八角喷泉与退台 → 拍 `vanilla` 验高差。
2. **Step 2 · 拱廊、深凹 *Iwan* 与叠带主墙**：组合 `eval_sculpt` / `parametric_vault` 建马蹄/反曲拱廊、红白叠带墙与深凹 *Iwan* → 截图验明暗。
3. **Step 3 · 穹顶群、宣礼塔、花窗与巴扎**：筑主次穹顶群与宣礼塔，嵌 *Mashrabiya*、釉星纹、商队布棚与室内软榻。
4. **Step 4 · 烈日冷影涂装与终审**：`replace_blocks(gradient_mode="directional_light"|"baked_ao")` → `vanilla` + `cinematic`（生存跑 `audit_craft(physical_only=true)` / `audit_interior` / `audit_floating`）→ `resolve_world` → `save_world`。

| 主题 | 路径 | 核心内容 |
| :--- | :--- | :--- |
| **建筑解剖与室内精装** | [references/architecture-anatomy.md](./references/architecture-anatomy.md) | 洋葱顶与帆拱剖面、宣礼塔、三大拱券、*Iwan* 叠涩、花窗、水院与 1.21.11 室内 |
| **Ouranix 可选配方与 Rhai 脚本** | [references/ouranix-recipes.md](./references/ouranix-recipes.md) | 参数起点、*Muqarnas* *Iwan* 与瓜棱洋葱顶 Rhai 脚本及按需展示实体 |
| **高速 Python 体素库** | [scripts/ouranix_canvas.py](./scripts/ouranix_canvas.py) | 大型丝路崖壁古城/四分水院宫殿群的 `OuranixCanvas` 写入工具 |
