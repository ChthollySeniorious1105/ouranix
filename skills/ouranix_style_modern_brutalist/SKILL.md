---
name: ouranix_style_modern_brutalist
description: >-
  Standalone Ouranix Minecraft Java skill specializing in Modern Minimalist & Brutalist architecture (1.20.1–26.3):
  long-span cantilevered floor slabs, knife-edge infinity pools, ultra-slim recessed curtain walls, warm wood slat soffits,
  sunken courtyards, reflective water mirrors, sculptural board-formed concrete volumes, sun louvers, open-plan cove lighting,
  and programmable Rhai (`ouranix_eval_sculpt`) + `build_rotated`/`sculpt_curve` recipes
  (现代极简、野兽派建筑、清水混凝土、大跨度悬挑、无边泳池、落地玻璃幕墙、下沉庭院、极简豪宅).
---

# Ouranix Style · Modern Minimalist & Brutalist — 现代极简与野兽派建筑专精参考

面向 **Ouranix MCP** 的独立风格专精参考，覆盖现代极简悬挑豪宅、清水混凝土野兽派美术馆、悬崖无边泳池、下沉水景庭院与高技派开放空间。

---

## 一、边界与双模式说明

> **用户意图优先**：本 Skill 提供的是现代极简与野兽派的比例、清水构造词典与可选工具起点，不是硬性审美规则。现代主义与野兽派本身常依赖大面积留白、干净素墙与极简几何，直接按构图需要大胆留白即可；验收时可用 `inspect_region(mode="audit_craft", physical_only=true)` 仅校验物理底线。悬挑体量、斜切光井、刀锋泳池与模板接缝非常适合直接用 `ouranix_eval_sculpt`（Rhai）自由编写。

0. **真实参考与参数查询**：动工前如环境支持联网搜索，查阅现代极简豪宅、清水混凝土美术馆、悬崖别墅与野兽派名作的实景照片往往最直观；不确定参数先调 `ouranix_discover_tools(tool, kind)`，主体建筑写入建议携带 `part_id`。
1. **双模式与按需扩展开关**：
   - **生存接地模式**（提生存/手撸/BOM/逐层说明书/Litematica 或未授权特效）：大跨悬挑与无边泳池锚入剪力墙/核心筒/斜柱、`replace_blocks` 传 `exclude_gravity=true`、默认不调用 `ouranix_spawn_display_entities`（改用 `tinted_glass`/`light_gray_stained_glass_pane` 与隐蔽灯槽）。
   - **色彩流艺术模式**（提摄影大片/水景倒影/混凝土微渐变/展示实体）：启用 CIELAB + `directional_light`/`baked_ao`，按 `tag` 点缀 `ouranix_spawn_display_entities` 做超薄无框玻璃护栏、悬浮线性灯带、极细竖梃与极简铭牌。
   - **四条系统安全红线（禁止 / MUST NOT）**：未获用户明确授权，**禁止**调用 `export_world(patch_world_dir=...)` 原地改存档、**禁止**放置自定义 `player_head` 或调用 `paint_resource_pack` / `paint_block_texture`、**禁止**在生存模式下调用 `ouranix_spawn_display_entities`；**禁止**模型自行审批 `appeal_audit`（须由用户在 Studio 签发 `approval_token`）。其余艺术表达 100% 自由发挥。
2. **版本方块差异与收口**：默认 `1.21.11`（兼容 `1.20.1 / 1.21.1 / 26.3`），树叶带 `persistent=true`，**禁止（MUST NOT）**臆造非法 ID（无 `concrete_stairs` / `concrete_slab` / `smooth_stone_stairs` / `polished_andesite_wall` / `quartz_wall` / `glass_slab`）：
   - `1.21.11 / 26.3`：`pale_oak_planks`/`stripped_pale_oak_log`/`pale_oak_trapdoor`、`tuff_bricks`/`polished_tuff`、`iron_chain`/`copper_grate`；
   - `1.21.1`：`birch_planks`/`stripped_birch_log`/`chain` 替代苍白木与铁链；
   - `1.20.1`：以 `polished_andesite`/`stone_bricks`/`smooth_stone` 替代凝灰岩系。
   - 交替拍 `vanilla (day)` 验板墙比例与 `cinematic (dusk|day)` 验百叶光影与倒影；用户要求停止或直接导出时立即 `resolve_world` → `save_world` 导出。

---

## 二、现代极简与野兽派尺度比例参考

| 建筑维度 | 常见体素比例 / 尺度 | 视觉效果 |
| :--- | :--- | :--- |
| **水平楼板 : 落地幕墙** | 约 `1 : 3.5`（板厚 `1–2` : 玻璃高 `4–7` 格） | 压薄飘板、拉高通透度，呈现轻盈漂浮感 |
| **深凹幕墙退进** | `d = -1` 至 `-2`（内缩于挑檐与侧墙后） | 挑檐自然咬出利落水平阴影 |
| **悬挑 : 锚固核心** | 悬挑 `4–12` 格 : 核心筒/剪力墙 `>= 1:1.5` | 一端大跨悬空，另一端由剪力墙稳固锚地 |
| **无边泳池刀锋堰** | 外溢壁厚 `1–2` 格（顶用半砖收 `0.5` 格刀锋） | 水面齐平池缘、下设退进集水槽 |
| **光影遮阳百叶** | 格栅宽 `1` : 缝宽 `1–2` | 斜阳在室内清水墙投出锐利光影条纹 |
| **下沉庭院与镜面池** | 下沉 `3–5` 格；镜面水深 `1–2` 格（暗色池底） | 浅水配暗底增强建筑倒影 |

**非对称穿插思路**：2~3 个正交或斜交体块穿插——底层深色石/玻璃基座 + 二层浅色横向大悬挑（暖木格栅底棚）+ 竖向清水核心筒，形成「重竖锚 × 轻横飘 × 暗中空」。

---

## 三、四大子风格与 CIELAB 色板参考

1. **极简暖木清水豪宅**：`["#1F2124","#5C6168","#A9AEB5","#D8D6D0","#F0EFEA"]` — `white_concrete`/`smooth_quartz`/`calcite`/`light_gray_concrete`/`polished_andesite`/`gray_concrete` + 暖木水景 `stripped_oak_log`/`stripped_spruce_log`/`oak_slab`/`spruce_trapdoor`/`tinted_glass`/`black_stained_glass_pane`/`ochre_froglight`/`sea_lantern`。
2. **粗野派巨量清水混凝土**：`["#26282B","#4B4F55","#767B82","#9DA2A8","#C2C5C9"]` — `gray_concrete`/`tuff`/`polished_tuff`/`tuff_bricks`/`andesite`/`polished_andesite`/`stone`/`light_gray_concrete`/`smooth_stone_slab` + `deepslate_tiles`/`polished_basalt`/`iron_bars`/`tinted_glass`/`pearlescent_froglight`/`end_rod`。
3. **侘寂沙漠极简主义**：`["#4B3E35","#7C6858","#B39D86","#D9CBB8","#EFE7DA"]` — `smooth_sandstone`/`cut_sandstone`/`stripped_birch_log`/`stripped_pale_oak_log`/`white_terracotta`/`light_gray_terracotta`/`mud_bricks`/`packed_mud`/`bone_block` + `stripped_oak_log`/`bamboo_mosaic`/`pale_oak_trapdoor`/`brown_stained_glass`/`ochre_froglight`/`potted_cactus`。
4. **高技派暗黑悬崖美术馆**：`["#101216","#23272F","#3F4652","#687280","#9AA3AE"]` — `black_concrete`/`polished_blackstone`/`deepslate_tiles`/`polished_deepslate`/`polished_basalt`/`gray_concrete` + `tinted_glass`/`gray_stained_glass`/`stripped_dark_oak_log`/`stripped_spruce_log`/`ochre_froglight`/`shroomlight`/`end_rod`。

---

## 四、可选工具路径与常见走形提醒

**可选工具路径**（`eval_sculpt` Rhai 自由脚本与 `build_structure` / `build_rotated` 可自由组合）：
- **可编程雕刻（Rhai）**：悬挑别墅体块、清水模板接缝、锯齿采光天窗、遮阳百叶与刀锋无边泳池均非常适合用 `ouranix_eval_sculpt` 或 `OuranixCanvas` 精准编写；
- **可选预设起点**：受光微渐变 `replace_blocks(gradient_mode="directional_light"|"baked_ao", only_exposed=true)`；斜交悬挑翼 `build_rotated(kind="hollow_box"|"rotate_bounds")`；曲面雨棚 `sculpt_curve(loft_bounds=...)`；清水筒拱/无柱展厅 `parametric_vault` / `interior_structure`；艺术向无框护栏/线灯按需用 `spawn_display_entities`。

**常见走形自查点**：现代体块误加传统坡瓦顶 ｜ 粗笨小格子窗破坏通高幕墙 ｜ 清水表面撒高反差圆石苔石噪点 ｜ 大悬挑缺剪力墙/核心筒锚固 ｜ 裸发光块糊满天花板（藏入反光灯槽或 `end_rod` 更克制）。

---

## 五、推荐 4 步建造流与参考手册路由

1. **Step 1 · 场地切削与轴线定稿**：选子风格与高差 → 新建 `world_id` → `terrain_brush` 或 `eval_sculpt` 切出嵌崖台地。
2. **Step 2 · 悬挑体量、核心筒与无边泳池**：`eval_sculpt`/`build_rotated`/`sculpt_curve`/`parametric_vault` 落主壳 → 拍 `vanilla (day)` 验板窗比与锚固关系。
3. **Step 3 · 深凹幕墙、暖木吊顶、百叶与室内**：退进装玻璃/百叶/悬浮梯与极简家具 → 按需用 `replace_blocks(gradient_mode="directional_light"|"baked_ao")` 赋细腻受光层次。
4. **Step 4 · 隐形光/展示实体与多时段验收**：布暗灯与按需展示实体 → `vanilla (day)` + `cinematic (dusk/night)` + `audit_craft(physical_only=true)` + `interior_rooms` → `resolve_world` → `save_world`。

| 查阅场景 | 路径 |
| :--- | :--- |
| **悬挑力学、模板韵律、深凹百叶、无边泳池与极简室内** | [references/architecture-anatomy.md](./references/architecture-anatomy.md) |
| **Ouranix 可选配方、Rhai 脚本与极简展示实体模板** | [references/ouranix-recipes.md](./references/ouranix-recipes.md) |
| **Python OVOX 高速流式脚本库** | [scripts/ouranix_canvas.py](./scripts/ouranix_canvas.py) |
