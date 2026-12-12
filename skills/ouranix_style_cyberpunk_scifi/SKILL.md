---
name: ouranix_style_cyberpunk_scifi
description: >-
  Standalone Ouranix Minecraft Java skill specializing in Cyberpunk & Sci-Fi Megastructure architecture (1.20.1–26.3):
  3-tier vertical Megablocks, rain-slicked dark alleys, elevated monorails, cantilevered neon skybridges, brutalist corporate spires,
  industrial HVAC/pipe greebling, holographic Display Entity billboards, ribbed sci-fi domes, landing pads,
  and programmable Rhai (`ouranix_eval_sculpt`) + `build_rotated`/`sculpt_curve` recipes
  (赛博朋克、科幻巨构、垂直都市、霓虹城寨、高架单轨、巨企摩天塔、星际基地、穹顶停机坪).
---

# Ouranix Style · Cyberpunk & Sci-Fi Megastructures — 赛博朋克与科幻巨构建筑专精参考

面向 **Ouranix MCP** 的独立风格专精参考，覆盖赛博朋克垂直叠层都市、Megablock 城寨、巨企斜塔、高架单轨与星际穹顶停机坪。

---

## 一、边界与双模式说明

> **用户意图优先**：本 Skill 提供的是赛博朋克与科幻巨构的层次、Greebling 微件词典与可选工具起点，不是硬性审美规则。任何默认比例、发光占比或工具路线与用户明确要求冲突时，以用户要求为准（仅合法方块 ID、物理落地与按需扩展开关除外）。斜切摩天塔、停机坪、肋拱穹顶与管道矩阵可直接用 `ouranix_eval_sculpt`（Rhai）或 `OuranixCanvas` 自由编写。

0. **真实参考与参数查询**：动工前如环境支持联网搜索，查阅高密度立体都市、工业巨构、高架单轨与科幻概念设定往往能快速把握节奏；不确定参数先调 `ouranix_discover_tools(tool, kind)`，主体建筑写入建议携带 `part_id`。
1. **双模式与按需扩展开关**：
   - **生存接地模式**（提生存/手撸/BOM/逐层说明书/Litematica 或未授权特效）：天桥/单轨/悬臂停机坪配工业钢柱斜撑落地、`replace_blocks` 传 `exclude_gravity=true`、默认不调用 `ouranix_spawn_display_entities`（改用原版发光体 + 彩玻板 + 发光告示牌做霓虹）。
   - **色彩流艺术模式**（提夜景大片/霓虹渐变/全息广告/科幻概念）：启用 CIELAB + `baked_ao`/`directional_light`，按 `tag` 点缀 `ouranix_spawn_display_entities` 做双语悬浮全息灯牌、斜置光环、灯刃与徽标。
   - **四条系统安全红线（禁止 / MUST NOT）**：未获用户明确授权，**禁止**调用 `export_world(patch_world_dir=...)` 原地改存档、**禁止**放置自定义 `player_head` 或调用 `paint_resource_pack` / `paint_block_texture`、**禁止**在生存模式下调用 `ouranix_spawn_display_entities`；**禁止**模型自行审批 `appeal_audit`（须由用户在 Studio 签发 `approval_token`）。其余艺术表达 100% 自由发挥。
2. **版本方块差异与收口**：默认 `1.21.11`（兼容 `1.20.1 / 1.21.1 / 26.3`），树叶带 `persistent=true`，**禁止（MUST NOT）**臆造非法 ID（无 `steel_block` / `neon_block` / `concrete_stairs` / `smooth_stone_stairs` / `polished_andesite_wall`）：
   - `1.21.11 / 26.3`：`iron_chain`/`copper_chain`/`copper_bars`/`copper_lantern`、`tuff_bricks`/`copper_grate`/`copper_bulb[lit=true]`/`heavy_core`；
   - `1.21.1`：`chain`、`iron_bars`/`lantern`；
   - `1.20.1`：`chain` + `polished_andesite`/`stone_bricks`/`ochre_froglight` 替代凝灰岩砖/铜格栅/铜灯。
   - 建议先拍 `vanilla (day)` 验暗工业体块与剪影（防止夜景泛光遮掩结构），再拍 `cinematic (night|dusk)` 验霓虹与雨夜反光；用户要求停止或直接导出时立即 `resolve_world` → `save_world` 导出。

---

## 二、垂直三层巨构与视觉比例参考

| 层级 | 相对标高参考 | 空间骨架与构造重点 | 照明与色彩角色 |
| :--- | :--- | :--- | :--- |
| **L1 底层潮湿暗巷** | `Y+0~+14` | 窄巷（宽高比 `1:3~1:5`，宽 `5–9` 格）、排水渠、双层玻璃反光路面、粗排风管、档口雨棚与蒸汽井盖 | 湿冷黑曜反光底 + 近景暖橙/冷青店招点光 |
| **L2 中层天桥单轨** | `Y+15~+42` | 错层设备露台、双层跨街天桥、曲线单轨箱梁（断面 `5×4`）、密集外挑霓虹牌、胶囊公寓立面 | 霓虹高密度带：纵横错落双语招牌 + 轨道光条 |
| **L3 上层巨企斜塔** | `Y+43~+120+` | 粗野阶梯退台塔身、`15°~22.5°` 斜切外骨骼翼楼、悬臂八角停机坪（径 `19–31` 格）、双层肋拱穹顶与通讯针塔 | 克制冷白/青蓝洗墙光带 + 红白航空信标 |

**常用比例参考**：
- **暗部 vs 霓虹分配**：约 `70–75%` 哑光暗工业肌理 + `15–25%` 阴影负空间 + `10–15%` 高饱和霓虹爆发通常最耐看；
- **Greebling 节奏**：每隔 `4–7` 格植入空调外机、散热鳍片、`copper_grate`、`iron_bars` 梯、`observer`/`blast_furnace`/`hopper`/`cauldron`、`iron_chain` 电缆束；
- **4 层纵深**：`d=-1` 暗幕玻璃/散热槽 → `d=0` 墙芯 → `d=+1` 柱肋/风管/外机 → `d=+2` 外挑霓虹支架/猫道/电缆；
- **穹顶与停机坪**：肋穹高跨比 `0.45–0.65`（外骨骼肋凸 `1` 格）；停机坪距邻塔留 `>= 6` 格净空，边缘黑黄警示纹 + 导向灯。

---

## 三、四大子风格与 CIELAB 色板参考

1. **雨夜九龙霓虹城寨**：`["#0D1017","#1F2633","#364152","#526072","#00E5FF","#FF2A85"]` — `black_concrete`/`deepslate_tiles`/`deepslate_bricks`/`polished_basalt`/`cyan_terracotta`/`tuff_bricks` + `tinted_glass`/`black_stained_glass`/`copper_grate`/`iron_bars`/`sea_lantern`/`pearlescent_froglight`/`cyan_stained_glass_pane`/`magenta_stained_glass_pane`。
2. **重工业废土巨构**：`["#1A1615","#3E2F2A","#6F4632","#A8633B","#D98A42","#F4C25B"]` — `polished_blackstone`/`deepslate_bricks`/`brown_terracotta`/`mud_bricks`/`exposed_cut_copper`/`cut_copper`/`resin_bricks` + `copper_grate`/`copper_chain`/`copper_bulb[lit=true]`/`ochre_froglight`/`shroomlight`/`orange_stained_glass`/`yellow_concrete`。
3. **极地星际科研基地**：`["#1B2028","#454E5B","#8D96A3","#CFD5DC","#F0F2F5","#5EEBFF"]` — `gray_concrete`/`polished_deepslate`/`polished_andesite`/`light_gray_concrete`/`smooth_quartz`/`white_concrete`/`iron_block` + `tinted_glass`/`light_blue_stained_glass`/`sea_lantern`/`end_rod`/`lightning_rod`/`heavy_core`/`iron_trapdoor`。
4. **幽匿暗网生态城**：`["#070D14","#0E2530","#134B54","#1D7E7F","#38B8A7","#9BFCE8"]` — `sculk`/`obsidian`/`dark_prismarine`/`warped_planks`/`oxidized_cut_copper`/`prismarine_bricks` + `oxidized_copper_grate`/`oxidized_copper_bulb[lit=true]`/`verdant_froglight`/`soul_lantern`/`cyan_stained_glass`/`sculk_vein`。

---

## 四、可选工具路径与常见走形提醒

**可选工具路径**（`eval_sculpt` Rhai 自由脚本与 `build_structure` / `build_rotated` 可自由组合）：
- **可编程雕刻（Rhai）**：斜切退台巨塔、八角停机坪、散热鳍片与工业管网非常适合直接用 `ouranix_eval_sculpt` 或 `OuranixCanvas` 生成；
- **可选预设起点**：油污/暗角涂装 `replace_blocks(gradient_mode="baked_ao"|"vertical", only_exposed=true)`；斜切塔翼/跨街天桥 `build_rotated(kind="hollow_box"|"bridge_span")`；高架单轨/电缆束 `sculpt_curve(loft_bounds=...)`；星际肋拱穹顶/楼板 `parametric_vault` / `interior_structure`；艺术向全息灯牌/光环按需用 `spawn_display_entities`。

**常见走形自查点**：大面积发光块把暗巷冲白（发光块控制在 `<= 15–20%` 更易出反差）｜ 单轨/天桥/停机坪在非反重力设定下缺 Y 型墩与斜撑 ｜ 光面纯黑混凝土一糊到底缺 `deepslate_tiles`/`polished_basalt` 与 Greebling 细节 ｜ 霓虹招牌齐平贴墙缺 `iron_bars`/`iron_chain` 外挑支架。

---

## 五、推荐 4 步建造流与参考手册路由

1. **Step 1 · 色带与垂直标高**：选子风格，规划 L1/L2/L3 标高与动线；建独立 `world_id`（塔高超 180 格设 `max_y=511`）。
2. **Step 2 · 巨构体块与高架动脉**：`eval_sculpt`/`build_rotated`/`sculpt_curve`/`parametric_vault` 成型骨架 → 拍 `vanilla (day)` 验退台比例与负空间。
3. **Step 3 · Greebling、烘培涂装与室内**：装外机/风管/猫道/反光路面与赛博室内 → `replace_blocks(gradient_mode="baked_ao")` 烘培油渍暗角。
4. **Step 4 · 霓虹全息与双时段验收**：按模式布霓虹与 `spawn_display_entities` → `vanilla` + `cinematic (night/dusk)` + `audit_craft(physical_only=true)` → `resolve_world` → `save_world`。

| 查阅场景 | 路径 |
| :--- | :--- |
| **三层巨构、Greebling 配方、湿润街景单轨、穹顶与赛博室内** | [references/architecture-anatomy.md](./references/architecture-anatomy.md) |
| **Ouranix 可选配方、Rhai 脚本与全息展示实体模板** | [references/ouranix-recipes.md](./references/ouranix-recipes.md) |
| **Python OVOX 高速流式脚本库** | [scripts/ouranix_canvas.py](./scripts/ouranix_canvas.py) |
