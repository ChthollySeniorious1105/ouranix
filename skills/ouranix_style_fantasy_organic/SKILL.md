---
name: ouranix_style_fantasy_organic
description: >-
  Standalone Ouranix Pro architectural specialization for Fantasy Elven & Fairy-Tale Organic Minecraft Java builds (1.20.1–26.3):
  Elven flowing Ogee spires, vine-leaf & crystal galleries, living giant tree root-fused treehouses, fairy-tale crooked upturned-eave cottages,
  curved chimneys, asymmetric oval portals, giant mushroom houses, and floating arcane tower islands
  (奇幻建筑、精灵城邦、流动曲线尖顶、巨树树屋、童话小镇、歪斜翘檐、弧形烟囱、蘑菇屋、浮空魔法塔岛、有机奇幻).
---

# Ouranix Style · 奇幻精灵与童话有机建筑专精

100% 独立的 **Ouranix Pro MCP** 风格专精技能，覆盖 **精灵族流线建筑**（Ogee 尖顶、悬垂藤晶长廊、活巨树板根树屋、凌空拱桥）与 **童话奥术秘境**（歪斜翘檐小屋、弧形歪扭烟囱、不对称椭圆门窗、巨型蘑菇屋、多瓣浮空魔法塔岛）。

---

## 一、独立运行铁律与双模式自适应

> **最高优先级硬性规定（用户要求绝对优先）**：当本 Skill 中的任何默认规范、风格比例、配色习惯或流程步骤与**用户的明确要求**发生冲突时，**一律以用户要求为准**——严禁用 Skill 中的建议否决或擅自改写用户的明确指令（仅系统安全与合法合规边界除外）。

0. **主动上网查真实自然/奇幻参考（不死套数值）**：动工前只要环境具备联网搜索/浏览能力，先多上网查阅精灵流线建筑、古树板根生态、童话村落与有机曲线构筑的实景/概念参考、曲线比例与材质渐变；下方尺寸与配方作为 MC 体素翻译参考而非死教条，应随题材与体量弹性调整；不确定参数先调 `ouranix_discover_tools(tool, kind)`，建筑写入必传 `part_id`。
1. **双模式自动切换**：
   - **生存接地模式**（提生存/手撸/BOM/逐层说明书/Litematica 或未授权特效）：实体重力方块、`replace_blocks` 强制 `exclude_gravity=true`、**禁用 `ouranix_spawn_display_entities`**、藤叶吊灯物理挂接、室内 `0.6×1.8` 可达 + `audit_floating`，按需交付 BOM + 逐层说明书 `.html` + `.litematic`。
   - **色彩流艺术模式**（提色彩流/渐变/浮空植被/展示微雕）：启用 CIELAB + `baked_ao`/`directional_light`、允许混色分层树冠/浮空花草紫晶簇与发光垂藤，按 `tag` 添置 `ouranix_spawn_display_entities`（符文/光环/悬浮法器）。
   - **按需红线**：未获明确许可严禁放自定义头颅（`player_head`）或自绘材质包（`paint_resource_pack`）。
2. **渐进审图与版本纪律**：每完成浮岛/板根/Ogee 顶/植被即拍 `capture_camera(quality="vanilla"|"cinematic")` 用 `read_file` 验图。默认 **`1.21.11`**（兼容 `1.20.1/1.21.1/26.3`），树叶必加 `[persistent=true]`；**严禁臆造非法 ID**（无 `polished_andesite_wall`/`smooth_stone_stairs`/`oak_wall`/`marble_block`/`stained_glass_stairs`/`amethyst_stairs`/`calcite_stairs`）：
   - `1.21.11/26.3`：`iron_chain`/`copper_chain`、`pale_oak_*`/`pale_hanging_moss`/`resin_bricks`、`short_grass`；
   - `1.21.1`：`chain`、`birch_*`/`white_terracotta`/`bricks`、`short_grass`；
   - `1.20.1`：`chain`、`birch_*`/`diorite`/`terracotta`、`grass`（三版均有 `spore_blossom`/`cave_vines[berries=true]`/`amethyst_cluster`/`cherry_leaves[persistent=true]`）。
3. **收口与停止规则**：终审后 `ouranix_resolve_world` → `ouranix_save_world`；用户要求停止或直接导出时立刻保存/导出。

---

## 二、正统有机奇幻解剖与尺度比例（1 格 = 1 米）

| 原型 | 核心体量比例 | 不可缺失的有机骨架特征 |
| :--- | :--- | :--- |
| **精灵流线尖塔** | `H:W = 1.6–2.4:1`，六/八角或椭圆底座 | `profile="ogee"`（`inflection=0.45–0.62`）+ 檐角反翘 `2–4` 格 + 纤细叶脉柱（径 `1–2` 格、高径比 `6–8:1`）配垂藤/紫晶 |
| **活巨树根干树屋** | 板根半径 `R_base ≈ 2.2 × R_trunk`，树高 `32–65` 格 | `4–6` 条盘曲抓地板根 + S 形扭曲主干（禁直圆柱）+ 穿房斜枝与悬索树冠桥 |
| **童话歪斜小屋** | `W×D = 9×13`，门窗高宽比 `≈ 1.4:1`（宽 `3–5`×高 `5–7`） | 马鞍凹脊 + 山墙偏歪 `1–2` 格 + `corner_lift=3–5` 翘檐 + S 形弧烟囱 + 不对称椭圆/尖弧门窗 |
| **巨型蘑菇屋** | 伞盖:菌柄直径 `= 2.5–3.2:1` | 下膨上细花瓶菌柄 + 伞底放射浅色菌褶（`birch_slab`/`end_stone_brick_stairs`）+ 白斑与嵌窗凸肚 |
| **浮空魔法塔岛** | 岩底高宽比 `1.2–1.6:1` | 多瓣裂隙钟乳垂岩 + 悬垂枯根 + 铁/铜链牵引 `2–4` 块卫星碎浮石 + 直泻云海瀑布 |

---

## 三、四大奇幻色板（CIELAB Hex × MC 1.21.11）

| 主题 | CIELAB Hex（暗 → 中 → 亮） | MC 1.21.11 合法实材 |
| :--- | :--- | :--- |
| **1. 晨曦金林高等精灵城** | `["#2B4A3E","#4A8271","#C6B692","#EDE4CE","#F2C96B"]` | 屋顶 `dark_prismarine`→`oxidized_cut_copper`→`weathered_cut_copper`；墙 `pale_oak_planks`/`calcite`/`smooth_sandstone`/`diorite`；金饰 `gold_block`/`honeycomb_block`/`ochre_froglight`；花叶 `flowering_azalea_leaves[persistent=true]`/`cave_vines[berries=true]` |
| **2. 月光水晶精灵圣所** | `["#1C1736","#3E2F6B","#7B5BA6","#C49EE0","#ECE8F6"]` | 基岩 `crying_obsidian`/`deepslate_bricks`；墙穹 `purple_terracotta`/`amethyst_block`/`purpur_block`/`calcite`；晶饰 `amethyst_cluster`/`pearlescent_froglight`/`soul_lantern`；花冠 `cherry_leaves[persistent=true]`/`pink_wool` |
| **3. 童话歪屋与蘑菇镇** | `["#3F2B1D","#6F4E35","#A63B32","#DFCBB2","#759E49"]` | 根干 `stripped_spruce_log`/`mangrove_roots`/`mud_bricks`；粉墙 `white_terracotta`/`packed_mud`/`mushroom_stem`；红伞 `red_mushroom_block`/`bricks`/`resin_bricks`/`moss_block`；微光 `shroomlight`/`sweet_berry_bush[age=3]` |
| **4. 浮空星穹奥术塔岛** | `["#1E2E3B","#2C5E6B","#4AA399","#9DD4C4","#F4C97A"]` | 悬岩 `deepslate_tiles`/`tuff`/`mossy_cobblestone`；塔顶 `dark_prismarine`/`warped_planks`/`prismarine_bricks`/`oxidized_cut_copper`；锚链光核 `copper_chain`/`copper_lantern`/`sea_lantern`/`ochre_froglight`/`spore_blossom` |

---

## 四、Ouranix 工具速查与 6 大反模式

**核心工具配方**：
- Ogee 尖顶/歪翘顶：`build_structure(kind="parametric_roof", footprint="polygon"|"ellipse"|"rect", roof_type="pyramid"|"hip_and_gable", profile="ogee"|"concave", curvature=0.42, inflection=0.52, corner_lift=4, auto_subblocks=true)`；
- 花窗穹顶/尖弧拱：`parametric_vault(vault_type="dome"|"ribbed"|"rose_tracery", arch_profile="ogee"|"elliptical", oculus_radius=3)`；旋梯楼板：`interior_structure(floor_height=5, bay_size=4, stair_type="spiral")`；
- 偏轴小屋/树冠桥：`build_rotated(yaw=22.5, watertight=true, anti_alias=true)`；螺旋树枝/弧烟囱/藤桥：`sculpt_curve(curve_type="catmull_rom"|"bezier"|"helix", loft_bounds=[...])`；
- CIELAB 受光涂装：`replace_blocks(solve_palette_only=true)` → `gradient_mode="directional_light"|"baked_ao", only_exposed=true`；活树根塔与晶簇用 `eval_sculpt`（Rhai）或 `scripts/ouranix_canvas.py`。

**6 大致命反模式**：
1. ❌ 正交方盒与笔直三角板顶充当精灵/童话屋（须用 `ogee` S 曲线、反曲翘檐与偏轴穿插）；
2. ❌ 直柱树干 + 扁圆饼棒棒糖树冠（必雕扭曲板根、弯干与 4–7 团错落透光叶云）；
3. ❌ 对称网格方窗（童话窗须错位、大小不一、不对称椭圆/尖弧）；
4. ❌ 倒圆锥甜筒浮空岛（必雕多瓣裂隙岩体、参差钟乳、垂根与瀑布水帘）；
5. ❌ 发光块裸露齐平贴满墙（改彩玻后置微光、发光浆果、紫晶簇与内藏光源）；
6. ❌ 树屋或浮岛下塞实心水泥方墩（树屋盘根包岩落地，浮岛靠晶束锁链与负空间悬浮）。

---

## 五、4 步建造流与参考手册路由

1. **Step 1 · 有机地貌/浮岛与活木骨架**：建独立 `world_id`（浮岛/巨树设 `max_y >= 511`）→ `sky_island`/`sculpt_terrain` + Rhai 雕浮岛或板根巨干 → 拍 `vanilla` 验剪影动势。
2. **Step 2 · Ogee 尖顶、翘檐与曲线长廊**：组合 `parametric_roof/vault`、`build_rotated` 与 `sculpt_curve` → 拍全景与 `preset="underside"` 查垂岩与檐底。
3. **Step 3 · 受光涂装、晶簇花藤与奇幻室内**：`replace_blocks(gradient_mode="directional_light"|"baked_ao")` 涂油画屋面与菌伞 → 铺混色叶云、垂藤紫晶与室内精装。
4. **Step 4 · 终审交付**：生存跑 `audit_interior`+`audit_floating`，色彩按需加反重力花簇与展示实体 → `vanilla`+`cinematic` → `resolve_world` → `save_world`。

| 阶段 | 何时阅读 | 路径 |
| :--- | :--- | :--- |
| **奇幻有机解剖与室内精雕** | 拆解 Ogee 尖顶、活巨树、歪斜翘檐、弧烟囱、蘑菇屋、浮岛与家具前（**必读**） | [references/architecture-anatomy.md](./references/architecture-anatomy.md) |
| **Ouranix 工具与 Rhai 配方** | 调用参数化工具、受光涂装与活树根塔/晶簇脚本前（**必读**） | [references/ouranix-recipes.md](./references/ouranix-recipes.md) |
| **Python 高速体素流** | 程序化生成精灵树冠城邦或多岛星群时 | [scripts/ouranix_canvas.py](./scripts/ouranix_canvas.py) |
