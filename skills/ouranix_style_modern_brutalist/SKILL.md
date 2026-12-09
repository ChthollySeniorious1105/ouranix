---
name: ouranix_style_modern_brutalist
description: >-
  Standalone Ouranix Pro Minecraft Java skill specializing in Modern Minimalist & Brutalist architecture (1.20.1–26.3):
  long-span cantilevered floor slabs, knife-edge infinity pools, ultra-slim recessed curtain walls, warm wood slat soffits,
  sunken courtyards, reflective water mirrors, sculptural board-formed concrete volumes, sun louvers, and open-plan cove lighting
  (现代极简、野兽派建筑、清水混凝土、大跨度悬挑、无边泳池、落地玻璃幕墙、下沉庭院、极简豪宅).
---

# Ouranix Style · Modern Minimalist & Brutalist — 现代极简与野兽派建筑专精

100% 独立的 **Ouranix Pro MCP** 风格专精技能，专精现代极简悬挑豪宅、清水混凝土野兽派美术馆、悬崖无边泳池、下沉水景庭院与高技派开放空间。

---

## 一、独立运行规范与双模式自适应

> **最高优先级硬性规定（用户要求绝对优先）**：当本 Skill 中的任何默认规范、风格比例、配色习惯或流程步骤与**用户的明确要求**发生冲突时，**一律以用户要求为准**——严禁用 Skill 中的建议否决或擅自改写用户的明确指令（仅系统安全与合法合规边界除外）。

0. **主动上网查真实资料、以实图定比例（不死套数值）**：动工前只要环境具备联网搜索/浏览能力，先多上网查阅现代极简豪宅、清水混凝土美术馆、悬崖别墅与野兽派名作的实景照片、平立面比例与材质光影；下方尺寸与配方作为 MC 体素翻译参考而非死教条，应随真实参考与基地条件弹性调整；不确定参数先调 `ouranix_discover_tools(tool, kind)`，建筑写入必传 `part_id`。
1. **双模式自动切换**：
   - **生存接地模式**（提生存/手撸/BOM/逐层说明书/Litematica 或未授权特效）：大跨悬挑与无边泳池必锚入剪力墙/核心筒/斜柱、`replace_blocks` 传 `exclude_gravity=true`、**禁用 `ouranix_spawn_display_entities`**（改用原版 `tinted_glass`/`light_gray_stained_glass_pane` 与隐蔽灯槽），按需交付 BOM + 逐层说明书 `.html` + `.litematic`。
   - **色彩流艺术模式**（提摄影大片/水景倒影/混凝土微渐变/展示实体）：启用 CIELAB + `directional_light`/`baked_ao`，按 `tag` 主动用 `ouranix_spawn_display_entities` 打造超薄无框玻璃护栏、悬浮线性灯带、极细竖梃与极简铭牌。
   - **按需红线**：未获明确许可严禁放自定义头颅（`player_head`）或自绘材质包（`paint_resource_pack`）。
2. **多时段审图与版本纪律**：每完成挡墙、悬挑体块、百叶水景或室内即拍 `capture_camera(quality="vanilla", time_of_day="day")` 验板墙比例，再拍 `quality="cinematic", time_of_day="dusk"|"day"` 验百叶光影与水面反射（查板底/动线用 `interior_rooms`/`underside`/`clip_y`）。默认 **`1.21.11`**（兼容 `1.20.1/1.21.1/26.3`），树叶必 `persistent=true`；**严禁臆造非法 ID**（无 `concrete_stairs`/`concrete_slab`/`smooth_stone_stairs`/`polished_andesite_wall`/`quartz_wall`/`glass_slab`）：
   - `1.21.11/26.3`：`pale_oak_planks`/`stripped_pale_oak_log`/`pale_oak_trapdoor`、`tuff_bricks`/`polished_tuff`、`iron_chain`/`copper_grate`；
   - `1.21.1`：`birch_planks`/`stripped_birch_log`/`chain` 替代苍白木与铁链；
   - `1.20.1`：再以 `polished_andesite`/`stone_bricks`/`smooth_stone` 替代凝灰岩系。
3. **收口与停机**：导出前必 `ouranix_resolve_world` → `ouranix_save_world`；**Stop Means Stop**。

---

## 二、现代极简与野兽派解剖与体素比例

| 建筑维度 | 推荐体素比例 / 尺度 | 美学原理 |
| :--- | :--- | :--- |
| **水平楼板 : 落地幕墙** | **`1 : 3.5`**（板厚 `1–2` : 玻璃高 `4–7` 格） | 压薄飘板、拉高玻璃通透度，出轻盈漂浮感 |
| **深凹幕墙退进** | **`d = -1` 至 `-2`**（内缩于挑檐与侧墙后） | 利用挑檐咬出强烈水平阴影，绝不把玻璃齐平贴外皮 |
| **悬挑 : 锚固核心** | **悬挑 `4–12` 格 : 核心筒/剪力墙 `>= 1:1.5`** | 一端戏剧悬空，另一端厚重剪力墙稳固咬地 |
| **无边泳池刀锋堰** | **外溢壁厚 `1–2` 格（顶用半砖收 `0.5` 格刀锋）** | 水面齐平池缘、下设 `1` 格退进集水槽 |
| **光影遮阳百叶** | **格栅宽 `1` : 缝宽 `1–2`** | `dusk/day` 斜阳在室内清水墙投出锐利斑马光条 |
| **下沉庭院与镜面池** | **下沉 `3–5` 格；镜面水深 `1–2` 格（深板岩/黑池底）** | 浅水配暗底最大化建筑倒影 |

**非对称穿插语法**：2~3 个正交或斜交长方体穿插——底层深色石/玻璃基座 + 二层浅色横向大悬挑（暖木格栅底棚）+ 竖向清水楼梯/天井核心筒，形成“重竖锚 × 轻横飘 × 暗中空”。

---

## 三、四大原生子风格与 CIELAB 色板（零禁色）

1. **极简暖木清水豪宅**：`["#1F2124","#5C6168","#A9AEB5","#D8D6D0","#F0EFEA"]` — `white_concrete`/`smooth_quartz`/`calcite`/`light_gray_concrete`/`polished_andesite`/`gray_concrete` + 暖木水景 `stripped_oak_log`/`stripped_spruce_log`/`oak_slab`/`spruce_trapdoor`/`tinted_glass`/`black_stained_glass_pane`/`ochre_froglight`/`sea_lantern`。
2. **粗野派巨量清水混凝土**：`["#26282B","#4B4F55","#767B82","#9DA2A8","#C2C5C9"]` — `gray_concrete`/`tuff`/`polished_tuff`/`tuff_bricks`/`andesite`/`polished_andesite`/`stone`/`light_gray_concrete`/`smooth_stone_slab` + `deepslate_tiles`/`polished_basalt`/`iron_bars`/`tinted_glass`/`pearlescent_froglight`/`end_rod`。
3. **侘寂沙漠极简主义**：`["#4B3E35","#7C6858","#B39D86","#D9CBB8","#EFE7DA"]` — `smooth_sandstone`/`cut_sandstone`/`stripped_birch_log`/`stripped_pale_oak_log`/`white_terracotta`/`light_gray_terracotta`/`mud_bricks`/`packed_mud`/`bone_block` + `stripped_oak_log`/`bamboo_mosaic`/`pale_oak_trapdoor`/`brown_stained_glass`/`ochre_froglight`/`potted_cactus`。
4. **高技派暗黑悬崖美术馆**：`["#101216","#23272F","#3F4652","#687280","#9AA3AE"]` — `black_concrete`/`polished_blackstone`/`deepslate_tiles`/`polished_deepslate`/`polished_basalt`/`gray_concrete` + `tinted_glass`/`gray_stained_glass`/`stripped_dark_oak_log`/`stripped_spruce_log`/`ochre_froglight`/`shroomlight`/`end_rod`。

---

## 四、Ouranix 工具速查与 6 大反模式

**核心工具配方**：
- 清水微渐变/受光：`replace_blocks(gradient_stops=..., gradient_mode="directional_light"|"baked_ao", only_exposed=true, mask={...})`；
- 斜交悬挑翼：`build_rotated(kind="hollow_box"|"rotate_bounds", yaw=15..35, watertight=true, anti_alias=true)`；
- 曲面雨棚/弧缘泳池：`sculpt_curve(curve_type="bezier"|"catmull_rom", loft_bounds=[...], auto_resolve=true)`；
- 清水筒拱/无柱展厅：`build_structure(kind="parametric_roof"|"parametric_vault"|"interior_structure")`；百叶/模板缝/刀锋池用 `eval_sculpt`（Rhai）或 `OuranixCanvas`；艺术向无框护栏/线灯用 `spawn_display_entities`。

**6 大致命反模式**：
1. ❌ 现代建筑戴中世纪尖顶或传统瓦屋顶（应采用薄挑檐、女儿墙、折板或清水筒拱）；
2. ❌ 粗笨窗框或 1×1 小格子窗（幕墙须通高、极窄黑竖梃并内缩 `1–2` 格）；
3. ❌ 满墙高反差圆石/苔石麻子噪点（清水表面只允许微明度渐变与规律模板缝）；
4. ❌ 无核心筒纯悬浮方盒（大悬挑必配显性剪力墙、核心筒或斜柱锚固）；
5. ❌ 裸海晶灯/萤石糊满天花（藏入反光灯槽、台阶暗带、洗墙槽或线性 `end_rod`）；
6. ❌ 水景地形轴线脱节（无边泳池顺等高线嵌崖封水，庭院水池对齐建筑柱网）。

---

## 五、4 步建造流与参考手册路由

1. **Step 1 · 场地切削与轴线定稿**：选子风格与高差 → 新建 `world_id` → `terrain_brush` 精准切出嵌崖台地。
2. **Step 2 · 悬挑体量、核心筒与无边泳池**：`eval_sculpt`/`build_rotated`/`sculpt_curve`/`parametric_vault` 落主壳 → 拍 `vanilla (day)` 验 `1:3.5` 板窗比与力学锚固。
3. **Step 3 · 深凹幕墙、暖木吊顶、百叶与室内**：退进装玻璃/百叶/悬浮梯与极简家具 → `replace_blocks(gradient_mode="directional_light"|"baked_ao")` 赋受光层次。
4. **Step 4 · 隐形光/展示实体与多时段验收**：按模式布暗灯与极细展示实体 → `vanilla (day)` + `cinematic (dusk/night)` + `interior_rooms` → `resolve_world` → `save_world`。

| 查阅场景 | 路径 |
| :--- | :--- |
| **悬挑力学、模板韵律、深凹百叶、无边泳池与极简室内** | [references/architecture-anatomy.md](./references/architecture-anatomy.md) |
| **Ouranix JSON 配方、Rhai 脚本与极简展示实体模板** | [references/ouranix-recipes.md](./references/ouranix-recipes.md) |
| **Python OVOX 高速流式脚本库** | [scripts/ouranix_canvas.py](./scripts/ouranix_canvas.py) |
