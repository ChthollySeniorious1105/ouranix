---
name: ouranix_style_fantasy_organic
description: >-
  Standalone Ouranix v1.0.0 Pro architectural specialization for Fantasy Elven & Fairy-Tale Organic Minecraft Java builds (1.20.1–26.3):
  Elven flowing Ogee spires, hanging vine-leaf & crystal galleries, living giant tree root-fused treehouses,
  fairy-tale crooked upturned-eave cottages, curved chimneys, asymmetric oval portals, giant mushroom houses, and floating arcane tower islands.
  Triggers: 奇幻建筑、精灵城邦、流动曲线尖顶、巨树树屋、童话小镇、歪斜翘檐、弧形烟囱、蘑菇屋、浮空魔法塔岛、有机奇幻.
---

# Ouranix Style · 奇幻精灵与童话有机建筑专精 (`ouranix_style_fantasy_organic` · v1.0.0 Pro)

本技能为 **100% 独立可安装** 的 Ouranix v1.0.0 Pro 建筑专精包（无需预先安装任何其他技能），深度覆盖两大有机幻想建筑体系：
- **精灵族流线建筑（Elven Organic）**：流动 S 形反曲 **Ogee 尖顶**、悬垂藤叶与紫晶晶簇长廊、与**活巨树根干无缝融合的树冠树屋**与凌空纤细拱桥；
- **童话小镇与奥术秘境（Fairy-Tale & Arcane）**：**歪斜翘檐屋顶**、**弧形歪扭烟囱**、**不对称椭圆/尖弧门窗**、**巨型蘑菇屋**与**浮空魔法塔岛**（含垂岩根须、星晶锚链与跌水瀑布）。

---

## 一、独立运行铁律（Ouranix v1.0.0 Pro 双模式自适应）

1. **按用户意图自动切换施工模态（零强迫教条）**：
   - **写实生存接地模式**（用户提“生存/可手撸/BOM/逐层说明书/Litematica”或未显式开启创意微雕）：
     - 100% 使用真实重力可放置方块，**严禁调用 `ouranix_spawn_display_entities`**；
     - `ouranix_replace_blocks` 强制 `exclude_gravity=true` 防止混凝土粉末/沙砾塌方；
     - 悬垂植物以实体藤蔓/铁链/树枝物理挂接（零无支撑浮空草花），室内保障 `0.6×1.8` 史蒂夫可达动线，按需导出 `.litematic`、潜影盒 BOM 与乐高逐层建造说明书 `.html`。
   - **色彩流艺术表现模式**（用户提“色彩流/梦幻渐变/反重力植被/魔法微雕/展示向”）：
     - 全面释放 CIELAB 多段色号渐变 + `gradient_mode="baked_ao"|"directional_light"` 绘画式受光涂装；
     - 鼓励**混色浮空树冠、反重力悬空花草/紫水晶簇、荧光垂藤（`cave_vines[berries=true]` + `spore_blossom`）与按钮微雕**，并按语义 `tag` 添置 `ouranix_spawn_display_entities`（浮空奥术符文、旋转水晶光环、斜插发光法器）。
2. **「建一点、看一眼」双着色器实拍验收**：
   - 每完成有机地形/浮岛、巨树干/曲线骨架、Ogee 翘檐屋顶或渐变植被阶段，立刻调 `ouranix_capture_camera(quality="vanilla")` 客观验原版真实色阶过渡，再拍 `quality="cinematic"` 验收晨雾/夜光氛围。
3. **MC 多版本与 100% 合法原版方块纪律**：
   - 支持 **`1.20.1 / 1.21.1 / 1.21.11 / 26.3`**（默认 `1.21.11`）；全部树叶务必加 `[persistent=true]`。
   - **严禁臆造原版不存在的方块**：无 `polished_andesite_wall`、`smooth_stone_stairs`、`oak_wall`、`marble_block`、`stained_glass_stairs`、`amethyst_stairs`、`calcite_stairs`。

| 目标 MC 版本 | 锁链 ID | 苍白橡木/树脂替代 | 矮草与微光植物 | 紫水晶与树叶 |
| :--- | :--- | :--- | :--- | :--- |
| **`1.21.11 / 26.3`（默认）** | `iron_chain` / `copper_chain` | `pale_oak_*`、`pale_hanging_moss`、`resin_bricks` | `short_grass`、`spore_blossom`、`cave_vines[berries=true]` | `amethyst_cluster`、`cherry_leaves[persistent=true]` |
| **`1.21.1`** | `chain` | `birch_*`、`white_terracotta`、`bricks` | `short_grass`、`spore_blossom`、`cave_vines[berries=true]` | `amethyst_cluster`、`cherry_leaves[persistent=true]` |
| **`1.20.1`** | `chain` | `birch_*`、`diorite`、`terracotta` | `grass`、`spore_blossom`、`cave_vines[berries=true]` | `amethyst_cluster`、`cherry_leaves[persistent=true]` |

4. **双模式切换对照 & 安全落盘与 Stop Means Stop**：

| 维度 | 写实生存接地模式 | 色彩流艺术表现模式 |
| :--- | :--- | :--- |
| **展示实体** | 严格禁用 `ouranix_spawn_display_entities` | 按 `tag` 适量添置符文/光环/悬浮法器 |
| **植被重力** | 全部藤叶/吊灯物理挂接枝干或锁链，必跑 `audit_floating` | 允许混色浮空树冠、反重力花草与悬空紫晶簇 |
| **渐变与落盘** | `exclude_gravity=true` + 潜影盒 BOM / 乐高逐层 `.html` | 放开混凝土粉末/羊毛混色 + `baked_ao` / `directional_light` |

   - 终审完成后依次执行 `ouranix_resolve_world` → `ouranix_save_world`；用户喊停（Stop Means Stop）立即收口导出。

---

## 二、正统有机奇幻解剖与方块尺度比例（1 格 = 1 米）

| 奇幻建筑原型 | 核心体量比例 | 不可缺失的有机骨架特征 |
| :--- | :--- | :--- |
| **精灵流线尖塔** | `H : W = 1.6–2.4 : 1`，六/八角或椭圆底座 | `profile="ogee"`（`inflection=0.45–0.62`）+ 檐角反翘 `2–4` 格 + 纤细叶脉柱（高径比 `6–8:1`） |
| **活巨树根干树屋** | 板根半径 `R_base ≈ 2.2 × R_trunk`，树高 `32–65` 格 | `4–6` 条盘曲抓地板根 + S 形扭曲主干 + 穿房斜枝与悬索树冠桥 |
| **童话歪斜小屋** | `W×D = 9×13`，门窗高宽比 `≈ 1.4:1` | 下凹马鞍脊 + `corner_lift=3–5` 翘檐 + S 形弧形烟囱 + 不对称椭圆门窗 |
| **巨型蘑菇屋** | 伞盖 : 菌柄直径 `= 2.5–3.2 : 1` | 下膨上细花瓶菌柄 + 伞底放射浅色菌褶（Gills）+ 嵌窗凸肚与白斑伞皮 |
| **浮空魔法塔岛** | 岩底高宽比 `1.2–1.6 : 1` | 多瓣钟乳垂岩 + 悬垂枯根 + 铁/铜链牵引卫星碎浮石 + 瀑布水帘 |

### 1. 精灵族流动曲线与活树树屋（Elven Architecture）
- **Ogee 反曲流线尖顶**：平面取六角/八角或椭圆（`footprint="polygon"|"ellipse"`），轮廓用 `profile="ogee"`（`inflection=0.45–0.62`）配合高耸转角起翘（`corner_lift=2–4`），檐口纤薄如叶尖，高宽比 `H : W = 1.6–2.4 : 1`。
- **纤细叶脉拱廊与晶簇长廊**：柱径仅 `1–2` 格（高径比 `6–8 : 1`），用白石/苍白木弧肋拉出尖椭圆双曲拱，拱腹悬垂 `cave_vines[berries=true]`、`pale_hanging_moss`、`spore_blossom` 与紫晶簇。
- **活巨树根干融合树屋**：树基须向四周伸展 `4–6` 条盘曲**板根（Buttress Roots）**抓地（根盘半径 `R_base ≈ 2.2 × R_trunk`），主干呈 S 形微扭（严禁直圆柱！），建筑楼板自树杈中“生长”而出，室内树皮与木廊无缝交融。

### 2. 童话小镇、蘑菇屋与浮空魔法塔岛（Fairy-Tale & Arcane）
- **歪斜翘檐童话屋**：屋脊中段下凹、两端翘起（`corner_lift=3–5`）且山墙略向一侧偏歪 `1–2` 格；外挂**弧形扭曲烟囱**随曲线盘升（`ouranix_sculpt_curve`）；门窗采用**不对称椭圆或偏心尖弧**（宽 `3–5` × 高 `5–7`，高宽比 `≈ 1.4:1`）。
- **巨型蘑菇屋**：伞盖与菌柄直径比 **`2.5–3.2 : 1`**，菌柄呈微弯花瓶形（上细下膨），伞底必须刻画放射状浅色菌褶（`birch_slab` / `end_stone_brick_stairs`），伞面缀白斑与小窗凸起。
- **浮空魔法塔岛**：岩底高宽比 **`1.2–1.6 : 1`**，雕出非对称多瓣钟乳垂岩与盘绕树根，周围散落 `2–4` 块带铁链/晶束牵引的卫星碎浮石与直泻云海的瀑布水帘。

---

## 三、四大奇幻氛围色板（CIELAB Hex × MC 1.21.11 实材）

> 零色彩禁令！以下 Hex 色标均可直接输入 `ouranix_replace_blocks(solve_palette_only=true, gradient_stops=[...])` 自动求解实时无断层油画色带。

| 奇幻主题与情绪 | CIELAB 渐变 Hex 色标（暗影 → 中调 → 高光） | MC 1.21.11 合法实材搭配 |
| :--- | :--- | :--- |
| **1. 晨曦金林高等精灵城（瑞文戴尔/白石金叶）** | `["#2B4A3E", "#4A8271", "#C6B692", "#EDE4CE", "#F2C96B"]` | 屋顶 `dark_prismarine` → `oxidized_cut_copper` → `weathered_cut_copper`；墙体 `pale_oak_planks` + `calcite` + `smooth_sandstone` + `diorite`；金饰 `gold_block` + `raw_gold_block`；花叶 `flowering_azalea_leaves[persistent=true]` + `cave_vines[berries=true]` |
| **2. 月光水晶精灵圣所（紫晶星辉/樱粉冷调）** | `["#1C1736", "#3E2F6B", "#7B5BA6", "#C49EE0", "#ECE8F6"]` | 基岩 `crying_obsidian` + `deepslate_bricks` → 墙与穹顶 `purple_terracotta` + `amethyst_block` + `purpur_block` + `calcite`；晶饰 `amethyst_cluster` + `pearlescent_froglight` + `soul_lantern`；花冠 `cherry_leaves[persistent=true]` + `pink_wool` |
| **3. 童话森林歪屋与蘑菇镇（暖陶苔藓/红菌伞）** | `["#3F2B1D", "#6F4E35", "#A63B32", "#DFCBB2", "#759E49"]` | 根干 `stripped_spruce_log` + `mangrove_roots` + `mud_bricks`；粉墙 `white_terracotta` + `packed_mud` + `mushroom_stem`；红/褐伞瓦 `red_mushroom_block` + `bricks` + `resin_bricks` + `moss_block`；微光 `shroomlight` + `sweet_berry_bush[age=3]` |
| **4. 浮空星穹奥术魔法塔岛（青铜蓝焰/翡翠浮石）** | `["#1E2E3B", "#2C5E6B", "#4AA399", "#9DD4C4", "#F4C97A"]` | 悬岩 `deepslate_tiles` + `tuff` + `mossy_cobblestone`；塔身与反曲顶 `dark_prismarine` + `warped_planks` + `prismarine_bricks` + `oxidized_cut_copper`；锚链与光核 `copper_chain` + `copper_lantern` + `sea_lantern` + `ochre_froglight` + `spore_blossom` |

---

## 四、Ouranix v1.0.0 MCP 工具速查配方

- **精灵 Ogee 流线尖顶 / 童话歪斜翘檐顶**：`ouranix_build_structure(kind="parametric_roof", footprint="polygon"|"ellipse"|"rect", roof_type="pyramid"|"hip_and_gable", profile="ogee"|"concave", curvature=0.42, inflection=0.52, corner_lift=4, auto_subblocks=true)`
- **精灵星穹花窗穹顶 / Ogee 尖弧长廊拱**：`ouranix_build_structure(kind="parametric_vault", vault_type="dome"|"ribbed"|"rose_tracery", arch_profile="ogee"|"elliptical", oculus_radius=3, ...)`
- **树干塔楼盘旋木楼板与旋转梯**：`ouranix_build_structure(kind="interior_structure", bounds=[...], floor_height=5, bay_size=4, stair_type="spiral", ...)`
- **偏轴童话小屋 / 凌空树冠拱桥**：`ouranix_build_rotated(kind="pitched_hall"|"bridge_span"|"rotate_bounds", yaw=22.5, watertight=true, anti_alias=true)`
- **3D 螺旋树枝、弧形歪扭烟囱与截面放样藤桥**：`ouranix_sculpt_curve(curve_type="catmull_rom"|"bezier"|"helix", points=[...], loft_bounds=[...])`
- **CIELAB 油画受光与烘培 AO 渐变上色**：`ouranix_replace_blocks(solve_palette_only=true, gradient_stops=[...], gradient_steps=6)` → `ouranix_replace_blocks(bounds=[...], gradient_stops=[...], gradient_mode="directional_light"|"baked_ao", only_exposed=true, mask={...})`
- **有机巨树根干与浮空晶簇**：`ouranix_eval_sculpt`（Rhai 曲线噪声雕活树根塔与反重力晶花）或 `./scripts/ovox_studio.py` 分阶段 `flush`。

---

## 五、奇幻精灵与童话有机建筑 6 大 AI 致命反模式（严禁触发）

1. **用僵硬正交方块盒子与直坡顶充当精灵/童话屋**：精灵与童话灵魂在 **S 曲线、反曲翘檐、偏轴穿插与柔和弧线**；严禁建 90° 棋盘方盒与笔直三角板屋顶。
2. **光溜溜直柱子树干 + 扁圆饼“棒棒糖”树冠**：巨树必须拥有**扭曲板根抓地、微弯混材树干与 4–7 团高低错落的多色透光叶云**，绝不竖一根直木桩顶个圆球。
3. **对称正方网格窗阵列（破坏童话手绘感）**：童话小屋窗户必须错位、大小不一，并采用**不对称椭圆或偏心尖弧窗框**配弯曲花架与斜挂灯笼。
4. **倒圆锥“甜筒冰淇淋”浮空岛**：浮岛底部严禁做成规则对称锥体！必雕**多瓣裂隙岩体、参差钟乳垂石、垂挂树根、卫星碎石与瀑布水帘**。
5. **把发光块（海晶灯/萤石/蛙明灯）裸露齐平塞满彩墙**：柔和魔法光感来自**半透彩玻后置微光、悬垂发光浆果、紫晶簇、铜/灵魂灯笼与树冠内藏光源**，杜绝“电灯泡贴满墙”。
6. **在树屋或浮岛下强塞实心水泥方墩**：坡地树屋靠**盘根包裹岩体**落地，浮岛靠**晶束/锁链与空气负空间**悬浮，严禁任何蠢笨实心石墩。

---

## 六、4 步建造工作流与参考手册路由

1. **Step 1 · 有机地貌/浮岛与活木骨架**：
   - 新建独立 `world_id` 与目标 MC 版本（浮岛/巨树设 `max_y >= 511`）；
   - 用 `ouranix_sky_island` / `sculpt_terrain` + Rhai 雕出多瓣浮岛或板根巨树主干，**立刻拍 `ouranix_capture_camera(quality="vanilla")` 验剪影动势**。
2. **Step 2 · Ogee 尖顶、歪斜翘檐与曲线长廊成骨**：
   - 组合 `parametric_roof(profile="ogee", corner_lift=4)`、`parametric_vault(arch_profile="ogee"|"elliptical")`、`ouranix_build_rotated` 与 `ouranix_sculpt_curve`（弧形烟囱/凌空藤桥）；
   - **拍全景与 `preset="underside"` 查浮岛垂岩与翘檐底面**。
3. **Step 3 · CIELAB 受光涂装、晶簇花藤与奇幻室内**：
   - 用 `ouranix_replace_blocks(gradient_mode="directional_light"|"baked_ao")` 画出冷影暖光油画屋面与菌伞渐变；
   - 布置树冠混色叶云、垂藤浆果、紫晶簇与精灵书阁/炼金工坊/蘑菇客厅室内。
4. **Step 4 · 模式适配终审与交付**：
   - 生存向运行 `audit_interior` + `audit_floating`（确保实体连接与可达动线），色彩向按需点缀反重力花簇与展示实体符文光环；
   - 交替拍 `vanilla` + `cinematic` 后执行 `ouranix_resolve_world` → `ouranix_save_world` 导出交付。

| 阶段 | 何时阅读 | 手册 / 脚本路径 |
| :--- | :--- | :--- |
| **奇幻有机解剖与室内精雕** | 拆解 Ogee 尖顶、活巨树根干、歪斜翘檐、弧形烟囱、蘑菇屋、浮空岛与奇幻家具前（**必读**） | [references/architecture-anatomy.md](./references/architecture-anatomy.md) |
| **Ouranix 工具与 Rhai 配方** | 调用 `parametric_roof/vault`、曲线放样、CIELAB 受光涂装与活树根塔/晶簇脚本前（**必读**） | [references/ouranix-recipes.md](./references/ouranix-recipes.md) |
| **Python 高速体素流** | 程序化生成整座精灵树冠城邦、多岛星群或超大型有机曲面时 | [scripts/ovox_studio.py](./scripts/ovox_studio.py) |
