---
name: ouranix_style_fantasy_organic
description: >-
  Standalone Ouranix architectural specialization for Fantasy Elven & Fairy-Tale Organic Minecraft Java builds (1.20.1–26.3):
  Elven flowing Ogee spires, vine-leaf & crystal galleries, living giant tree root-fused treehouses, fairy-tale crooked upturned-eave cottages,
  curved chimneys, asymmetric oval portals, giant mushroom houses, floating arcane tower islands,
  and programmable Rhai (`ouranix_eval_sculpt`) + `parametric_roof`/`parametric_vault` recipes
  (奇幻建筑、精灵城邦、流动曲线尖顶、巨树树屋、童话小镇、歪斜翘檐、弧形烟囱、蘑菇屋、浮空魔法塔岛、有机奇幻).
---

# Ouranix Style · 奇幻精灵与童话有机建筑专精参考

面向 **Ouranix MCP** 的独立风格专精参考，覆盖 **精灵族流线建筑**（Ogee 尖顶、悬垂藤晶长廊、活巨树板根树屋、凌空拱桥）与 **童话奥术秘境**（歪斜翘檐小屋、弧形歪扭烟囱、不对称椭圆门窗、巨型蘑菇屋、多瓣浮空魔法塔岛）。

---

## 一、边界与双模式说明

> **用户意图优先**：本 Skill 提供的是奇幻有机建筑的比例、曲线构件词典与可选工具起点，不是硬性审美禁令。任何默认比例、配色或工具路径与用户明确要求冲突时，以用户要求为准（仅合法方块 ID、物理落地与按需扩展开关除外）。有机板根、扭曲巨树、多瓣浮空岛、螺旋塔身与流体曲面非常适合直接用 `ouranix_eval_sculpt`（Rhai 曲线/放样/SDF/`smin`）自由编写。

0. **参考调研与参数查询**：动工前如环境支持联网搜索，查阅精灵流线建筑、古树板根生态、童话村落与有机曲线构筑的参考图往往能快速锁定体态；不确定参数先调 `ouranix_discover_tools(tool, kind)`，主体建筑写入建议携带 `part_id`。
1. **双模式与按需扩展开关**：
   - **生存接地模式**（提生存/手撸/BOM/逐层说明书/Litematica 或未授权特效）：实体重力方块、`replace_blocks` 设 `exclude_gravity=true`、默认不调用 `ouranix_spawn_display_entities`、藤叶吊灯物理挂接、室内 `0.6×1.8` 可达 + `audit_floating`。
   - **色彩流艺术模式**（提色彩流/渐变/浮空植被/展示微雕）：启用 CIELAB + `baked_ao`/`directional_light`、分层树冠/浮空花草紫晶簇与发光垂藤，按 `tag` 点缀 `ouranix_spawn_display_entities`（符文/光环/悬浮法器）。
   - **四条系统安全红线（禁止 / MUST NOT）**：未获用户明确授权，**禁止**调用 `export_world(patch_world_dir=...)` 原地改存档、**禁止**放置自定义 `player_head` 或调用 `paint_resource_pack` / `paint_block_texture`、**禁止**在生存模式下调用 `ouranix_spawn_display_entities`；**禁止**模型自行审批 `appeal_audit`（须由用户在 Studio 签发 `approval_token`）。其余艺术表达 100% 自由发挥。
2. **版本方块差异与收口**：默认 `1.21.11`（兼容 `1.20.1 / 1.21.1 / 26.3`），树叶带 `[persistent=true]`，**禁止（MUST NOT）**臆造非法 ID（无 `polished_andesite_wall` / `smooth_stone_stairs` / `oak_wall` / `marble_block` / `stained_glass_stairs` / `amethyst_stairs` / `calcite_stairs`）：
   - `1.21.11 / 26.3`：`iron_chain`/`copper_chain`、`pale_oak_*`/`pale_hanging_moss`/`resin_bricks`、`short_grass`；
   - `1.21.1`：`chain`、`birch_*`/`white_terracotta`/`bricks`、`short_grass`；
   - `1.20.1`：`chain`、`birch_*`/`diorite`/`terracotta`、`grass`（三版均有 `spore_blossom`/`cave_vines[berries=true]`/`amethyst_cluster`/`cherry_leaves[persistent=true]`）。
   - 分阶段拍 `capture_camera(quality="vanilla"|"cinematic")` 验剪影与曲线；用户要求停止或直接导出时立即 `resolve_world` → `save_world` 导出。

---

## 二、有机奇幻原型与尺度比例参考（1 格 = 1 米）

| 原型 | 常见体量比例 | 核心有机骨架特征 |
| :--- | :--- | :--- |
| **精灵流线尖塔** | `H:W = 1.6–2.4:1`，六/八角或椭圆底座 | `profile="ogee"`（`inflection=0.45–0.62`）+ 檐角反翘 `2–4` 格 + 纤细叶脉柱（径 `1–2` 格、高径比 `6–8:1`）配垂藤/紫晶 |
| **活巨树根干树屋** | 板根半径 `R_base ≈ 2.2 × R_trunk`，树高 `32–65` 格 | `4–6` 条盘曲抓地板根 + S 形扭曲主干 + 穿房斜枝与悬索树冠桥 |
| **童话歪斜小屋** | `W×D = 9×13`，门窗高宽比 `≈ 1.4:1`（宽 `3–5`×高 `5–7`） | 马鞍凹脊 + 山墙微偏 + `corner_lift=3–5` 翘檐 + S 形弧烟囱 + 不对称椭圆/尖弧门窗 |
| **巨型蘑菇屋** | 伞盖:菌柄直径 `= 2.5–3.2:1` | 下膨上细花瓶菌柄 + 伞底放射浅色菌褶（`birch_slab`/`end_stone_brick_stairs`）+ 白斑与嵌窗凸肚 |
| **浮空魔法塔岛** | 岩底高宽比 `1.2–1.6:1` | 多瓣裂隙钟乳垂岩 + 悬垂枯根 + 铁/铜链牵引 `2–4` 块卫星碎浮石 + 直泻云海瀑布 |

---

## 三、四大奇幻色板参考（CIELAB Hex × MC 1.21.11）

| 主题 | CIELAB Hex（暗 → 中 → 亮） | MC 1.21.11 合法实材 |
| :--- | :--- | :--- |
| **1. 晨曦金林高等精灵城** | `["#2B4A3E","#4A8271","#C6B692","#EDE4CE","#F2C96B"]` | 屋顶 `dark_prismarine`→`oxidized_cut_copper`→`weathered_cut_copper`；墙 `pale_oak_planks`/`calcite`/`smooth_sandstone`/`diorite`；金饰 `gold_block`/`honeycomb_block`/`ochre_froglight`；花叶 `flowering_azalea_leaves[persistent=true]`/`cave_vines[berries=true]` |
| **2. 月光水晶精灵圣所** | `["#1C1736","#3E2F6B","#7B5BA6","#C49EE0","#ECE8F6"]` | 基岩 `crying_obsidian`/`deepslate_bricks`；墙穹 `purple_terracotta`/`amethyst_block`/`purpur_block`/`calcite`；晶饰 `amethyst_cluster`/`pearlescent_froglight`/`soul_lantern`；花冠 `cherry_leaves[persistent=true]`/`pink_wool` |
| **3. 童话歪屋与蘑菇镇** | `["#3F2B1D","#6F4E35","#A63B32","#DFCBB2","#759E49"]` | 根干 `stripped_spruce_log`/`mangrove_roots`/`mud_bricks`；粉墙 `white_terracotta`/`packed_mud`/`mushroom_stem`；红伞 `red_mushroom_block`/`bricks`/`resin_bricks`/`moss_block`；微光 `shroomlight`/`sweet_berry_bush[age=3]` |
| **4. 浮空星穹奥术塔岛** | `["#1E2E3B","#2C5E6B","#4AA399","#9DD4C4","#F4C97A"]` | 悬岩 `deepslate_tiles`/`tuff`/`mossy_cobblestone`；塔顶 `dark_prismarine`/`warped_planks`/`prismarine_bricks`/`oxidized_cut_copper`；锚链光核 `copper_chain`/`copper_lantern`/`sea_lantern`/`ochre_froglight`/`spore_blossom` |

---

## 四、可选工具路径与常见走形提醒

**可选工具路径**（`eval_sculpt` Rhai 自由脚本与 `build_structure` 预设可自由组合）：
- **可编程雕刻（Rhai）**：活树板根螺旋塔、多瓣浮空岛岩底、巨型菌伞与紫晶花云非常适合用 `ouranix_eval_sculpt`（`smin`/`bezier_tube`/`revolve`/`loft_y`）生成；精灵树冠城邦可配合 `scripts/ouranix_canvas.py`。
- **可选预设起点**：Ogee 尖顶/歪翘顶 `parametric_roof(footprint="polygon"|"ellipse"|"rect", profile="ogee"|"concave", corner_lift=4, auto_subblocks=true)`；星穹花窗穹顶 `parametric_vault(vault_type="dome"|"ribbed"|"rose_tracery", arch_profile="ogee"|"elliptical", oculus_radius=3)`；旋梯 `interior_structure(stair_type="spiral")`；偏轴小屋 `build_rotated`；弧烟囱/螺旋步道 `sculpt_curve(curve_type="catmull_rom"|"bezier"|"helix")`；受光涂装 `replace_blocks(gradient_mode="directional_light"|"baked_ao", only_exposed=true)`。

**常见走形自查点**：用正交方盒+直三角顶做奇幻精灵屋 ｜ 直棍树干顶扁圆盘树冠 ｜ 倒圆锥甜筒浮空岛缺裂瓣钟乳与垂根 ｜ 发光块裸露齐平贴外墙 ｜ 树屋下塞实心方石墩而非盘根抱岩。

---

## 五、推荐 4 步建造流与参考手册路由

1. **Step 1 · 有机地貌/浮岛与活木骨架**：建独立 `world_id`（浮岛/巨树设 `max_y >= 511`）→ `sky_island`/`sculpt_terrain` + `eval_sculpt` 雕浮岛或板根巨干 → 拍 `vanilla` 验动势。
2. **Step 2 · Ogee 尖顶、翘檐与曲线长廊**：组合 `eval_sculpt` / `parametric_roof` / `parametric_vault` / `build_rotated` / `sculpt_curve` → 拍全景与 `preset="underside"` 查垂岩与檐底。
3. **Step 3 · 受光涂装、晶簇花藤与奇幻室内**：`replace_blocks(gradient_mode="directional_light"|"baked_ao")` 涂屋面与菌伞 → 铺分层叶云、垂藤紫晶与室内精装。
4. **Step 4 · 终审交付**：生存跑 `audit_craft(physical_only=true)` / `audit_interior` / `audit_floating`，色彩按需加浮空花簇与展示实体 → `vanilla` + `cinematic` → `resolve_world` → `save_world`。

| 主题 | 查阅时机 | 路径 |
| :--- | :--- | :--- |
| **奇幻有机解剖与室内精雕** | 查 Ogee 尖顶、活巨树、歪斜翘檐、弧烟囱、蘑菇屋、浮岛与家具配方时 | [references/architecture-anatomy.md](./references/architecture-anatomy.md) |
| **Ouranix 可选配方与 Rhai 脚本** | 查参数起点、受光涂装与活树根塔/晶簇脚本时 | [references/ouranix-recipes.md](./references/ouranix-recipes.md) |
| **Python 高速体素流** | 程序化生成精灵树冠城邦或多岛星群时 | [scripts/ouranix_canvas.py](./scripts/ouranix_canvas.py) |
