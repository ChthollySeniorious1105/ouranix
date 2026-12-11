---
name: ouranix_style_cyberpunk_scifi
description: >-
  Standalone Ouranix Pro Minecraft Java skill specializing in Cyberpunk & Sci-Fi Megastructure architecture (1.20.1–26.3):
  3-tier vertical Megablocks, rain-slicked dark alleys, elevated monorails, cantilevered neon skybridges, brutalist corporate spires,
  industrial HVAC/pipe greebling, holographic Display Entity billboards, ribbed sci-fi domes, and landing pads
  (赛博朋克、科幻巨构、垂直都市、霓虹城寨、高架单轨、巨企摩天塔、星际基地、穹顶停机坪).
---

# Ouranix Style · Cyberpunk & Sci-Fi Megastructures — 赛博朋克与科幻巨构建筑专精

100% 独立的 **Ouranix Pro MCP** 风格专精技能，专精赛博朋克垂直叠层都市、Megablock 城寨、巨企斜塔、高架单轨与星际穹顶停机坪。

---

## 一、独立运行规范与双模式自适应

> **最高优先级硬性规定（用户要求绝对优先）**：当本 Skill 中的任何默认规范、风格比例、配色习惯或流程步骤与**用户的明确要求**发生冲突时，**一律以用户要求为准**——严禁用 Skill 中的建议否决或擅自改写用户的明确指令（仅系统安全与合法合规边界除外）。

0. **主动上网查真实资料与概念参考（不死套数值）**：动工前只要环境具备联网搜索/浏览能力，先多上网查阅高密度立体都市、工业巨构、高架单轨与科幻概念建筑的实景/设定参考、层高节奏与灯光层次；下方尺寸与配方作为 MC 体素翻译参考而非死教条，应随题材与体量弹性调整；不确定参数先调 `ouranix_discover_tools(tool, kind)`，建筑写入必传 `part_id`。
1. **双模式自动切换**：
   - **生存接地模式**（提生存/手撸/BOM/逐层说明书/Litematica 或未授权特效）：天桥/单轨/悬臂停机坪必配工业钢柱斜撑落地、`replace_blocks` 传 `exclude_gravity=true`、**禁用 `ouranix_spawn_display_entities`**（改用原版发光体+彩玻板+发光告示牌做霓虹），按需交付 BOM + 逐层说明书 `.html` + `.litematic`。
   - **色彩流艺术模式**（提夜景大片/霓虹渐变/全息广告/科幻概念）：启用 CIELAB + `baked_ao`/`directional_light`，按 `tag` 主动用 `ouranix_spawn_display_entities` 打造双语悬浮全息灯牌、斜置光环、激光灯刃与徽标。
   - **按需红线**：未获明确许可严禁放自定义头颅（`player_head`）或自绘材质包（`paint_resource_pack`）。
2. **双时段审图与版本纪律**：每完成暗巷底座、单轨天桥、主塔穹顶或霓虹 Greebling 即先拍 `capture_camera(quality="vanilla", time_of_day="day")` 验暗工业体块与剪影（防夜景泛光遮盖空洞），再拍 `quality="cinematic", time_of_day="night"|"dusk"` 验霓虹与雨夜反光。默认 **`1.21.11`**（兼容 `1.20.1/1.21.1/26.3`），树叶必 `persistent=true`；**严禁臆造非法 ID**（无 `steel_block`/`neon_block`/`concrete_stairs`/`smooth_stone_stairs`/`polished_andesite_wall`）：
   - `1.21.11/26.3`：`iron_chain`/`copper_chain`/`copper_bars`/`copper_lantern`、`tuff_bricks`/`copper_grate`/`copper_bulb[lit=true]`/`heavy_core`；
   - `1.21.1`：`chain`、`iron_bars`/`lantern`；
   - `1.20.1`：`chain` + `polished_andesite`/`stone_bricks`/`ochre_froglight` 替代凝灰岩砖/铜格栅/铜灯。
3. **收口与停止规则**：导出前必 `ouranix_resolve_world` → `ouranix_save_world`；用户要求停止或直接导出时立刻保存/导出。

---

## 二、垂直三层巨构解剖与视觉比例

| 层级 | 相对标高 | 空间骨架与构造重点 | 照明与色彩角色 |
| :--- | :--- | :--- | :--- |
| **L1 底层潮湿暗巷** | `Y+0~+14` | 窄巷（宽高比 `1:3~1:5`，宽 `5–9` 格）、排水渠、双层玻璃反光路面、粗排风管、档口雨棚与蒸汽井盖 | 湿冷黑曜反光底 + 近景暖橙/冷青店招点光 |
| **L2 中层天桥单轨** | `Y+15~+42` | 错层设备露台、双层跨街天桥、曲线单轨箱梁（断面 `5×4`）、密集外挑霓虹牌、胶囊公寓立面 | **霓虹最高密度带**：纵横错落双语招牌 + 轨道光条 |
| **L3 上层巨企斜塔** | `Y+43~+120+` | 粗野阶梯退台塔身、`15°~22.5°` 斜切外骨骼翼楼、悬臂八角停机坪（径 `19–31` 格）、双层肋拱穹顶与通讯针塔 | 克制冷白/青蓝洗墙光带 + 红白航空信标 |

**核心数值锚点**：
- **暗部 vs 霓虹预算**：**70–75%** 哑光暗工业肌理 + **15–25%** 深炭黑负空间阴影 + **仅 10–15%** 高饱和霓虹爆发；
- **Greebling 节奏**：每 **`4–7` 格** 植入机械微件（空调外机、散热鳍片、`copper_grate`、`iron_bars` 梯、`observer`/`blast_furnace`/`hopper`/`cauldron`、`iron_chain` 电缆束）；
- **4 层纵深**：`d=-1` 暗幕玻璃/散热槽 → `d=0` 墙芯 → `d=+1` 柱肋/风管/外机 → `d=+2` 外挑霓虹支架/猫道/电缆；
- **穹顶与停机坪**：肋穹高跨比 `0.45–0.65`（外骨骼肋凸 `1` 格）；停机坪距邻塔保 `≥6` 格净空，边缘黑黄警示纹 + 导向灯。

---

## 三、四大子风格与 CIELAB 色板

1. **雨夜九龙霓虹城寨**：`["#0D1017","#1F2633","#364152","#526072","#00E5FF","#FF2A85"]` — `black_concrete`/`deepslate_tiles`/`deepslate_bricks`/`polished_basalt`/`cyan_terracotta`/`tuff_bricks` + `tinted_glass`/`black_stained_glass`/`copper_grate`/`iron_bars`/`sea_lantern`/`pearlescent_froglight`/`cyan_stained_glass_pane`/`magenta_stained_glass_pane`。
2. **重工业废土巨构**：`["#1A1615","#3E2F2A","#6F4632","#A8633B","#D98A42","#F4C25B"]` — `polished_blackstone`/`deepslate_bricks`/`brown_terracotta`/`mud_bricks`/`exposed_cut_copper`/`cut_copper`/`resin_bricks` + `copper_grate`/`copper_chain`/`copper_bulb[lit=true]`/`ochre_froglight`/`shroomlight`/`orange_stained_glass`/`yellow_concrete`。
3. **极地星际科研基地**：`["#1B2028","#454E5B","#8D96A3","#CFD5DC","#F0F2F5","#5EEBFF"]` — `gray_concrete`/`polished_deepslate`/`polished_andesite`/`light_gray_concrete`/`smooth_quartz`/`white_concrete`/`iron_block` + `tinted_glass`/`light_blue_stained_glass`/`sea_lantern`/`end_rod`/`lightning_rod`/`heavy_core`/`iron_trapdoor`。
4. **幽匿暗网生态城**：`["#070D14","#0E2530","#134B54","#1D7E7F","#38B8A7","#9BFCE8"]` — `sculk`/`obsidian`/`dark_prismarine`/`warped_planks`/`oxidized_cut_copper`/`prismarine_bricks` + `oxidized_copper_grate`/`oxidized_copper_bulb[lit=true]`/`verdant_froglight`/`soul_lantern`/`cyan_stained_glass`/`sculk_vein`。

---

## 四、Ouranix 工具速查与 6 大反模式

**核心工具配方**：
- 油污/烘培暗角渐变：`replace_blocks(gradient_stops=..., gradient_mode="baked_ao"|"vertical", only_exposed=true, mask={...})`；
- 斜切巨企塔翼/跨街斜桥：`build_rotated(kind="hollow_box"|"bridge_span", yaw=..., pitch=..., watertight=true, anti_alias=true)`；
- 高架单轨/巨型电缆束：`sculpt_curve(curve_type="catmull_rom"|"bezier", loft_bounds=[...], auto_resolve=true)`；
- 星际肋拱穹顶/楼板：`build_structure(kind="parametric_vault"|"interior_structure")`；散热槽与八角停机坪用 `eval_sculpt`（Rhai）或 `OuranixCanvas`；艺术向全息灯牌/光环用 `spawn_display_entities`。

**6 大致命反模式**：
1. ❌ 霓虹棋盘格发光大箱子（缺深炭灰骨骼、暗巷管网与跨街连廊）；
2. ❌ 发光块超表面 20%（严守 70%+ 暗哑壳体与 15–25% 阴影负空间）；
3. ❌ 扁平单层摊大饼街区（大型垂直都市题材建议兼顾底层暗巷、中层天桥单轨与高层退台，单体站点或独立实验室按实际尺度设计即可）；
4. ❌ 单轨/天桥/停机坪无支撑浮空（非反重力设定必配粗 Y 型墩、斜撑与拉索）；
5. ❌ 纯光面黑色混凝土一糊到底（用 `deepslate_tiles`/`polished_basalt`/`tuff_bricks` 混拼与 Greebling 破面）；
6. ❌ 霓虹招牌齐平贴墙（须用 `iron_bars`/`iron_chain` 外挑 `1–3` 格、横竖错落叠压）。

---

## 五、4 步建造流与参考手册路由

1. **Step 1 · 色带与三层垂直标高**：选子风格，规划 L1/L2/L3 标高与动线；建独立 `world_id`（塔高超 180 格设 `max_y=511`）。
2. **Step 2 · 巨构体块与高架动脉**：`eval_sculpt`/`build_rotated`/`sculpt_curve`/`parametric_vault` 成型骨架 → 拍 `vanilla (day)` 验退台比例与负空间。
3. **Step 3 · Greebling、烘培涂装与室内**：装外机/风管/猫道/反光路面与赛博室内 → `replace_blocks(gradient_mode="baked_ao")` 烘培油渍暗角。
4. **Step 4 · 霓虹全息与双时段验收**：按模式布霓虹与 `spawn_display_entities` → `vanilla` + `cinematic (night/dusk)` → `resolve_world` → `save_world`。

| 查阅场景 | 路径 |
| :--- | :--- |
| **三层巨构、Greebling 配方、湿润街景单轨、穹顶与赛博室内** | [references/architecture-anatomy.md](./references/architecture-anatomy.md) |
| **Ouranix JSON 配方、Rhai 脚本与全息展示实体模板** | [references/ouranix-recipes.md](./references/ouranix-recipes.md) |
| **Python OVOX 高速流式脚本库** | [scripts/ouranix_canvas.py](./scripts/ouranix_canvas.py) |
