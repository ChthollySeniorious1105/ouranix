---
name: ouranos_style_modern_brutalist
description: >-
  Standalone Ouranos v1.0.0 Pro Minecraft Java skill specializing in Modern Minimalist & Brutalist architecture:
  long-span cantilevered floor slabs, knife-edge infinity pools, ultra-slim recessed curtain walls, warm wood slat soffits,
  sunken courtyards, reflective water mirrors, sculptural board-formed concrete volumes, architectural sun louvers,
  and open-plan interiors with indirect cove lighting (现代极简、野兽派建筑、清水混凝土、大跨度悬挑、无边泳池、落地玻璃幕墙、下沉庭院、极简豪宅).
---

# Ouranos Style · Modern Minimalist & Brutalist — 现代极简与野兽派建筑专精 (v1.0.0 Pro)

本技能是 **100% 独立可安装**的 **Ouranos v1.0.0 Pro MCP** 风格专精技能，无需依赖任何其他技能即可直接驾驭 **Minecraft Java `1.20.1 / 1.21.1 / 1.21.11 / 26.3` + Litematica v7（默认 `1.21.11`）** 下的现代极简悬挑豪宅、清水混凝土野兽派美术馆、悬崖无边泳池、下沉水景庭院与高技派开放空间建造。

---

## 一、独立运行规范与双模式自适应（Standalone Ouranos v1.0.0 Rules）

### 1. 双模式自动适配（按用户意图无缝切换）
- **写实生存接地模式（Survival-Faithful）**：
  - 触发信号：用户要求生存、可手撸、BOM 潜影盒总账、乐高逐层建造说明书或 Litematica 投影；
  - 力学与材料约束：所有大跨度悬挑楼板与无边泳池必须锚入清晰的承重剪力墙、核心筒或雕塑斜柱；`ouranos_replace_blocks` 传 `exclude_gravity=true`（禁用会塌方的混凝土粉/沙砾）；
  - 展示实体红线：**默认禁用 `ouranos_spawn_display_entities`**，使用原版 `tinted_glass` / `light_gray_stained_glass_pane` 与隐蔽灯槽实现极简通透感；
  - 交付增强：按需导出 **生存 BOM 潜影盒总账 + 乐高单文件逐层建造说明书 `.html` + Litematica v7 `.litematic`**。
- **色彩流艺术表现模式（Color-Artistry / Showcase）**：
  - 触发信号：用户追求建筑摄影大片、日落水景倒影、细腻混凝土微渐变或极简超薄构件表现；
  - 涂装与微雕：启用 **CIELAB 色号渐变求解 + `directional_light` / `baked_ao` 烘培光影**，并**主动调用 `ouranos_spawn_display_entities`** 打造超薄无框玻璃护栏、悬浮线性天花灯带、极细金属竖梃与极简导视铭牌（同组统一打语义 `tag`，随时可 `clear` 迭代）。

### 2. 「建一点、看一眼」多时段光影验收 + 版本与停机纪律
- **分阶段双渲染器审图**：现代与野兽派建筑的灵魂是**几何体量切片与太阳斜射光影**！每完成一阶段体块（地形与挡墙 / 悬挑盒体与核心筒 / 百叶与水景 / 室内与间接光）立刻调用 `ouranos_capture_camera` + `read_file`：
  - 先拍 `quality="vanilla", time_of_day="day"` 客观校验混凝土明度层级、板墙比例与立面深凹阴影；
  - 再拍 `quality="cinematic", time_of_day="dusk"` 或 `"day"` 验收百叶光影条纹、无边泳池镜面倒影与暖木吊顶漫反射；用 `preset="interior_rooms"` / `"underside"` / `clip_y` 核验悬挑板底与开放动线。
- **MC 多版本精确适配与合法方块铁律**（未指定默认 `1.21.11`，树叶必设 `persistent=true`）：
  - `1.21.11`（默认）：`pale_oak_planks`、`stripped_pale_oak_log`、`pale_oak_trapdoor`、`tuff_bricks`、`polished_tuff`、`iron_chain`、`copper_grate`；
  - `1.21.1`：以 `birch_planks`/`stripped_birch_log`/`chain` 替代苍白橡木与 `iron_chain`；
  - `1.20.1`：进一步以 `polished_andesite`/`stone_bricks`/`smooth_stone` 替代 `polished_tuff`/`tuff_bricks`；
  - **严禁臆造原版不存在的方块 ID**（绝不用 `concrete_stairs`、`concrete_slab`、`smooth_stone_stairs`、`polished_andesite_wall`、`quartz_wall`、`glass_slab`）。
- **收口、导出与停机红线**：
  - 导出前必须执行 `ouranos_resolve_world` → `ouranos_save_world`，按需交付 `.zip` / `.litematic` / `.schem` / 3D 展厅 `.html` / `.glb` / 生存 BOM 与逐层说明书；
  - **Stop Means Stop**——用户喊停或要求立即导出时立刻收口交付。

---

## 二、现代极简与野兽派建筑解剖与体素比例铁律

### 1. 黄金几何比例数值锚点（Block-Scale Proportions）
| 建筑维度 | 推荐体素比例 / 尺度 | 核心美学原理 |
| :--- | :--- | :--- |
| **水平楼板 vs 落地幕墙比** | **`1 : 3.5`（楼板厚 `1–2` 格 : 玻璃高 `4–7` 格）** | 压薄水平飘板、拉高玻璃通透度，立刻产生现代豪宅轻盈漂浮感 |
| **深凹幕墙退进平面** | **`d = -1` 至 `-2`（内缩于挑檐与侧墙后）** | 利用深出挑混凝土眉檐制造强烈水平阴影，绝不把玻璃齐平贴在外皮 |
| **大跨度悬挑与锚固比** | **悬挑 `4–12` 格 : 实心核心筒/剪力墙锚固 `>= 1:1.5`** | 力学可视化平衡：一端戏剧化腾空悬挑，另一端由厚重雕塑感剪力墙稳固咬地 |
| **无边泳池刀锋堰厚度** | **外溢池壁厚 `1–2` 格（顶部用半砖/台阶收出 `0.5` 格刀锋）** | 水面几乎齐平池缘，下方设 `1` 格退进集水槽，形成水天一线错觉 |
| **光影遮阳百叶节奏** | **垂直/水平百叶间隔 `1:1` 或 `1:2`（格栅宽 `1` : 缝宽 `1–2`）** | 在 `dusk/day` 斜射光下将锐利条状斑马光影投射到室内清水混凝土墙面 |
| **下沉庭院与镜面水深** | **下沉 `3–5` 格；镜面水池深 `1–2` 格（暗色池底）** | 浅水配深板岩/黑混凝土池底可最大化建筑倒影，下沉庭院围合私密静谧感 |

### 2. 非对称穿插体量语法（Asymmetric Stacked Volumes）
- **两到三个正交或斜交错位长方体穿插**：底层退进做深色玻璃+石材基座，二层横向拉长做白色/浅灰大悬挑水平体块（配暖木格栅底棚），局部竖插一座高耸清水混凝土楼梯核心筒或光影天井筒，形成 **“重竖锚 × 轻横飘 × 暗中空”** 构图张力。

---

## 三、四大原生子风格与 CIELAB 渐变色板（零禁色原则）

极简不等于单调刷白！用 4–6 阶细腻微明度色带配合暖木/石材撞色（零色彩禁令），随时调 `ouranos_replace_blocks(solve_palette_only=true, gradient_stops=...)` 实时取色：

1. **极简暖木清水豪宅（Warm Minimalist Villa）**
   - `gradient_stops`: `["#1F2124", "#5C6168", "#A9AEB5", "#D8D6D0", "#F0EFEA"]`
   - 混凝土与石材：`white_concrete`、`smooth_quartz`、`calcite`、`light_gray_concrete`、`polished_andesite`、`gray_concrete`
   - 暖木与幕墙水景：`stripped_oak_log`、`stripped_spruce_log`、`oak_slab`、`spruce_trapdoor`、`tinted_glass`、`black_stained_glass_pane`、`ochre_froglight`、`sea_lantern`
2. **粗野派巨量清水混凝土（Monumental Brutalism）**
   - `gradient_stops`: `["#26282B", "#4B4F55", "#767B82", "#9DA2A8", "#C2C5C9"]`
   - 清水混凝土肌理：`gray_concrete`、`tuff`、`polished_tuff`、`tuff_bricks`、`andesite`、`polished_andesite`、`stone`、`light_gray_concrete`、`smooth_stone_slab`
   - 钢框与缝隙光：`deepslate_tiles`、`polished_basalt`、`iron_bars`、`tinted_glass`、`pearlescent_froglight`、`end_rod`
3. **侘寂沙漠极简主义（Desert Wabi-Sabi Modern）**
   - `gradient_stops`: `["#4B3E35", "#7C6858", "#B39D86", "#D9CBB8", "#EFE7DA"]`
   - 夯土与石灰华：`smooth_sandstone`、`cut_sandstone`、`stripped_birch_log`、`stripped_pale_oak_log`、`white_terracotta`、`light_gray_terracotta`、`mud_bricks`、`packed_mud`、`bone_block`
   - 暖木与点睛：`stripped_oak_log`、`bamboo_mosaic`、`pale_oak_trapdoor`、`brown_stained_glass`、`ochre_froglight`、`potted_cactus`
4. **高技派暗黑悬崖美术馆（Dark Obsidian Glass Pavilion）**
   - `gradient_stops`: `["#101216", "#23272F", "#3F4652", "#687280", "#9AA3AE"]`
   - 暗黑金属与玄武：`black_concrete`、`polished_blackstone`、`deepslate_tiles`、`polished_deepslate`、`polished_basalt`、`gray_concrete`
   - 超白玻璃与暖洗墙：`tinted_glass`、`gray_stained_glass`、`stripped_dark_oak_log`、`stripped_spruce_log`、`ochre_froglight`、`shroomlight`、`end_rod`

---

## 四、Ouranos v1.0.0 核心工具速查配方

| 现代/野兽派构件 | 推荐 MCP 工具与关键参数 | 实战要点 |
| :--- | :--- | :--- |
| **清水混凝土微渐变/受光** | `ouranos_replace_blocks(gradient_stops=..., gradient_mode="directional_light"\|"baked_ao", only_exposed=true, mask={...})` | 向阳面暖白提亮、悬挑板底与百叶阴影压暗，零杂色麻子 |
| **斜交悬挑盒体 / 旋转展馆** | `ouranos_build_rotated(kind="hollow_box"\|"rotate_bounds", yaw=..., pitch=0, watertight=true, anti_alias=true)` | 做出 `15°~35°` 戏剧化错位悬挑玻璃观景翼水密无破洞 |
| **曲面清水雨棚 / 弧形坡道** | `ouranos_sculpt_curve(curve_type="bezier"\|"catmull_rom", points=[...], loft_bounds=[...], slice_axis="auto", auto_resolve=true)` | 沿自由曲线放样丝滑薄壳混凝土入口雨棚或无边泳池弧缘 |
| **筒拱美术馆 / 开放柱网** | `ouranos_build_structure(kind="parametric_roof"\|"parametric_vault"\|"interior_structure", ...)` | 打造安藤忠雄式清水混凝土筒拱展厅与通透无柱大空间 |
| **悬崖悬挑别墅 / 光影美术馆** | `ouranos_eval_sculpt`（Rhai 实时雕刻）或 `OvoxCanvas` | 精准生成阶梯遮阳百叶、模板接缝韵律与下沉刀锋无边泳池 |
| **无框玻栏 / 线性悬浮灯带** | `ouranos_spawn_display_entities`（`block_display` + `text_display`，艺术模式启用） | `0.05` 格超薄无框泳池玻璃护栏、悬浮线性 LED 天花灯槽 |

---

## 五、6 大现代/野兽派 AI 建造反模式（严禁踩坑）

1. **绝不给现代建筑戴中世纪尖顶或传统瓦屋顶**：现代极简采用水平薄挑檐、平顶隐蔽女儿墙、折板屋面或极简清水筒拱，拒绝欧式人字斜瓦顶。
2. **绝不用粗笨厚窗框或 1×1 小格子窗**：禁止用满墙粗木柱分割小窗口；幕墙必须大尺度通高、极窄黑色竖梃（或无框），并内缩 `1–2` 格进深。
3. **绝不铺满嘈杂高反差圆石/苔石麻子墙**：清水混凝土表面克制高级，只允许低反差微明度渐变与规律水平模板缝，严禁中世纪废墟式随机噪点。
4. **绝不造违背力学的“无核心筒纯悬浮方盒”**：再夸张的大悬挑也必须配显性实心剪力墙、退进深色承重核心筒或粗壮清水斜柱锚固地面。
5. **绝不把裸海晶灯/萤石块糊满平顶天花**：照明必须藏于吊顶反光灯槽、台阶底暗灯带、窗帘盒洗墙槽或克制的线性 `end_rod` 吊灯中。
6. **绝不忽视水景、地形与建筑轴线咬合**：悬崖无边泳池必须顺等高线切入崖体并严密封水，下沉庭院与镜面水池须与主建筑柱网模数精确对齐。

---

## 六、4 步专精建造工作流 & 参考手册路由

1. **Step 1 · 场地切削与黄金几何轴线定稿**：
   - 选定 4 套子风格之一，结合悬崖/坡地/平地设计挡土墙、下沉庭院标高与主次体块穿插模数；
   - 新建独立 `world_id`，用 `ouranos_terrain_brush` 精准切出嵌崖建筑台地。
2. **Step 2 · 成型悬挑体量、剪力墙核心与无边泳池**：
   - 用 `ouranos_eval_sculpt` / `ouranos_build_rotated` / `ouranos_sculpt_curve(loft_bounds=...)` / `parametric_vault` 落定主体几何与水景壳体；
   - **立刻拍 `quality="vanilla", time_of_day="day"` 检查 `1:3.5` 板窗比与力学平衡**。
3. **Step 3 · 深凹幕墙、暖木格栅吊顶、百叶与开放室内**：
   - 退进安装落地玻璃、暖木吊顶、遮阳百叶、悬浮楼梯与极简家具；
   - 运行 `ouranos_replace_blocks(gradient_mode="directional_light" | "baked_ao")` 赋予清水混凝土细腻受光层次。
4. **Step 4 · 隐形灯带/极细展示实体点睛与多时段验收**：
   - 按生存或艺术模式布置间接光与 `ouranos_spawn_display_entities` 无框护栏/线灯；
   - 拍摄 `vanilla (day)` + `cinematic (dusk/night)` + `interior_rooms` 验收后 `ouranos_resolve_world` → `ouranos_save_world` 交付。

| 查阅场景 | 参考手册路径 |
| :--- | :--- |
| **悬挑力学、清水混凝土模板韵律、深凹幕墙百叶、无边泳池下沉庭院与极简室内配方** | [references/architecture-anatomy.md](./references/architecture-anatomy.md) |
| **Ouranos v1.0.0 验证 JSON 配方、2 套 Rhai 程序化脚本与极简展示实体模板** | [references/ouranos-recipes.md](./references/ouranos-recipes.md) |
| **高速批量体素流式生成脚本库（大型现代庄园/滨海美术馆集群推荐）** | [scripts/ovox_studio.py](./scripts/ovox_studio.py) |
