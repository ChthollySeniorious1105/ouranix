---
name: ouranos_architect_color
description: >-
  Ouranos v1.0.10 Pro Creative & Color-Artistry Minecraft Java (1.20.1 / 1.21.1 / 1.21.11 / 26.3 + Litematica v7)
  architectural & voxel-painting skill focused on pure color-first block selection via Ouranos's Perceptual CIELAB Hex Color Gradient Engine
  (automatically solving smooth N-step block ramps from live vanilla + HD Resource Pack + Mod JAR textures by Hex/RGB/roughness rather than literal MC material labels),
  one-click painterly vertical/radial/directional-light/baked-AO/macro_tripartite broad-brushstroke gradient painting (ZERO hardcoded color bans or material snobbery),
  Airtightness & Enclosure Leak Auditor (audit_enclosure + auto_seal_roof/seams + Watertight East-Asian Curved Roof east_asian_roof / cruciform_xieshan with 0.18-block trapdoor_wadang & coffered_ceiling + Podium-Aware audit_macro + 5M-voxel audit_floating),
  L0.5 Terrain Constraint & 18-Technique Hillside Grounding Solver + Macro/Meso Large-Building Compilers
  (Greybox-to-Detailed macro_massing, Base-Shaft-Crown 4..8-block deep-relief cga_facade, analytical multi_wing_roof valley-gutter solver,
  curved-road party-wall urban_parcel_fabric, audit_macro & 4-scale multiscale camera inspection sheet),
  2x/4x subvoxel compiler (auto-compiling 40 stair states, slabs, trapdoors, walls, fences, chains),
  3-tier visual affordance tree (1,100+ buildable blocks, 118 curated affordances) + 306-recipe multi-civilization micro-detail tree (15 branches / 71 leaves, mount-aware contact sheet, copper oxidation remap) + 368-dim (96-concept) bilingual vector search + Level-3 persistent asset tree_path,
  Axiom-grade multi-condition brush masking & 3D smooth/melt sculpting, expressive decorative & anti-gravity foliage
  (floating mixed leaves + color-matched wool/terracotta canopies, mixed sculptural trunks, anti-gravity floating grass & flowers,
  draping vines, glow berries, sweet berry bushes, fences, chains, hanging lanterns, and playful wooden/stone button micro-details),
  active creative use of Display Entities (block_display / item_display / text_display) via MCP & Artismix Interactive 3D Display Entity Micro-Sculpt Studio,
  strictly opt-in zero-preset 3D-Layered AI-Paintable Custom Decorative Player Heads (self-contained inside .ouranos & zero-cache WebGL2, ONLY when explicitly authorized by the user — never used unprompted),
  strictly opt-in AI-Paintable Resource Pack Block Textures (ouranos_import_mod action="paint_resource_pack", ONLY when explicitly authorized by the user — never used unprompted),
  Invisible Item Frames & poseable Armor Stand .mcfunction generation, Region Design Variants (A/B/C branches + Viewport Split-Screen Wipe Compare),
  plus Authentic Vanilla MC Shader inspection (quality="vanilla"), unified building text_audit compiler, 1.62 First-Person Walk, 3D Debug Stick, Cross-Section Path Loft,
  3D Laser Measure Ruler, Parametric Curved Roofs/Vaults/Tracery, Watertight Oblique-Angle Builds, render_block_states mod preview, async 60fps MP4 & transparent cutouts, and Custom Resource Pack HD rendering.
  Use whenever the user wants artistic, painterly, gradient-rich, expressive, creative, fantasy, colorful, showcase, or display-entity-enhanced Minecraft architecture
  via Ouranos MCP (色彩流建筑、CIELAB色号渐变、大尺幅宏观绘画、烘培AO上色、混色渐变、零漏风气密审计、水密东亚飞檐、按需自绘材质包方块、大建筑白模到中观CGA、艺术向造景、反重力浮空植被、神秘微雕、展示实体微雕工坊、隐形展示框、盔甲架、方案分支对比、树状视觉词典、306全文明微结构库、创意建筑).
---

# Ouranos Architect · Color Edition — 色彩流 · CIELAB 渐变 · 自由表现体素建筑指南 (v1.0.10 Pro)

面向 **Ouranos v1.0.10 Pro MCP**（支持 **MC Java `1.20.1` / `1.21.1` / `1.21.11` / `26.3` + Litematica v6/v7，默认 `1.21.11`**，49 个原生 MCP 工具）的**创意色彩流与自由表现向建筑技能**。

> 与偏重生存可造性与物理落地的姐妹技能 **`ouranos_architect_survival`** 不同，本技能将 Minecraft 全套上千种原版、自定义高清资源包与模组方块视为**三维油画颜料盘**——**直接用感知色空间（CIELAB / Hex / 明度 / 色相 / 纹理粗糙度）自动求解与混色渐变**，解放一切“某材料只能做某部位 / 某颜色不好看禁用”的刻板教条，全面拥抱**多段丝滑色号渐变、烘培 AO / 法线受光油画上色、装饰向反重力植被、神秘微雕细节、展示实体微雕工坊与方案分支对比迭代**。

---

## 核心哲学与创作铁律

### 1. 按「高级色号与明度层级」选材——克制高级油画感，严禁廉价彩虹撞色！（Color-First, Fine-Art Harmony）
- **方块是带微肌理的矿物质油画颜料**：选墙面、屋顶、穹顶、山体或树冠时，先定**目标色号（Hex / RGB）、明度阶梯（暗→中→亮）与冷暖走向（暗部偏冷灰→亮部偏暖柔光）**，再从全目录中挑选最贴合该色值与颗粒感的方块——**绝不**因标签排斥 `terracotta` / `mud_bricks` / `tuff` / `calcite` / `wool` / `concrete_powder` / `oxidized_copper` / `prismarine` / `stripped_*_log` / `amethyst` / `pale_oak` 等任意方块。
- **零教条禁色 ≠ 高饱和马戏团乱撞！（核心审美红线）**：
  - 任何色系（冷紫蓝梦境、粉樱灰陶、琥珀赭红、青铜氧化绿、赛博暗霓虹等）都完全自由使用，但**真正顶级的色彩流建筑永远遵循「60 / 30 / 10 色彩秩序」与「明度主导、饱和克制（Value-First, Low-Chroma Harmony）」**：
    - **60% 柔和低饱和主调渐变面**：墙面、屋面、崖壁以**同一主色相 + 邻近冷暖偏移（色相跨度 ≤ 50°）**的低饱和矿物质/莫兰迪色阶拉出 **40~65 阶明度纵深**（例：`deepslate_bricks → cyan_terracotta → tuff → dripstone_block → smooth_sandstone → calcite`，如莫奈/吉卜力水彩画般高级通透！）；
    - **30% 干净统一的结构收边骨架**：柱列、檐口、窗框、扶壁与基座保持清晰克制的统一深色或浅色收边，**绝不让全局渐变一把糊烂建筑结构线**；
    - **≤ 10% 极克制的提亮/撞色点缀**：仅用于窗格微光、灯笼暖点、极小檐尖或焦点饰物；**严禁把高饱和 `gold_block` / `yellow_concrete` / `blue_concrete` / `magenta_wool` / `lime_concrete` 刷成大面积粗条纹或五彩杂烩！**
- **原生 CIELAB 感知色号渐变求解器与大尺幅宏观绘画（v1.0.9 直接调用）**：
  - 随时调用 `ouranos_replace_blocks(solve_palette_only=true, gradient_stops=["#2A3042", "#6A687A", "#C4B4A3", "#EAE3D7"], gradient_steps=6, exclude_gravity=false, max_roughness=0.26, face="side")`——引擎会直接读取**当前实时图集**（含自定义 32×/64× HD 资源包与模组 `.jar`），自动解出最丝滑的 N 阶色带；**起止色标务必遵循低饱和邻近过渡原则**（切忌在一组色带里塞入红/黄/蓝/绿 4 种高饱和对冲色！），详见 [references/color-gradient-atlas.md](./references/color-gradient-atlas.md)。

### 2. 精通「分部位羽化渐变」与「绘画式烘培光影」（Mask-Protected Gradients & Painted Lighting）
- **杜绝“千层糕横条纹”与“单色光板墙”**：
  - **分部位加遮罩上色（Mask-Protected Grading）**：用 `ouranos_replace_blocks(bounds=[...], gradient_stops=[...], gradient_steps=6, gradient_mode="baked_ao" | "directional_light" | "vertical", only_exposed=true, gradient_jitter=0.28, mask={include_blocks: [...], exclude_blocks: [...]})` **分别给屋顶面、墙体面、基座崖壁独立上色**，同时用 `exclude_blocks` 保护柱子、楼梯檐口与窗框不被渐变污染！
  - **高羽化拒绝硬横带**：使用 `vertical` / `radial` 时，`gradient_jitter` 务必给足 **`0.26~0.38`**（配合大尺度 3D `fbm3` 笔触），让相邻色阶如水彩晕染般有机交融，彻底消灭生硬水平横杠！
  - **首选 `baked_ao` 与 `directional_light`**：在屋檐底、拱券内侧、墙角自动压入低明度冷灰暗部，在屋脊与向阳坡自动提亮暖米/浅灰高光——在 **纯原版着色器（`quality="vanilla"`）** 下即呈现电影级体积与油画明暗！
- **善用原版着色器验色（`quality="vanilla"`）**：每完成一个渐变立面或屋顶，必须先拍一张 `ouranos_capture_camera(quality="vanilla", time_of_day="day")` 审**无滤镜原版色阶**，确认画面干净高级、无塑料撞色、无生硬条纹，再切 `quality="cinematic"` 验收氛围光影。

### 3. 「受光分层」的画意装饰植被与精致微雕（Painterly Shaded Foliage & Tactile Details）
在色彩艺术向建筑中，生态植被服务于**构图呼吸感与色彩层次**，摆脱生存重力束缚，但必须严格遵循**画意层次美学**（详见 [references/creative-foliage-and-entities.md](./references/creative-foliage-and-entities.md)）：
- **严禁“随机杂色羊毛麻子球”！树冠必须按「受光面分层晕染」**：
  - 每棵树只选 **1 套和谐同色系**（例：暮樱粉只用 `mangrove_leaves/purple_terracotta` 暗底 → `cherry_leaves/pink_terracotta` 中调 → `cherry_leaves/white_terracotta/pink_petals` 亮顶；苍翠林木只用 `spruce_leaves` 暗底 → `azalea_leaves/moss_block` 中调 → `oak_leaves/flowering_azalea_leaves` 亮顶），树冠外围保留**空气感镂空枝丫与 1~2 格轻盈飘落叶簇**，严禁把 4~5 种对比色实心羊毛方块随机撒成一个花斑圆球！
- **优雅的地面过渡与反重力点缀**：地面草坡/广场保持干净克制（主草皮/石板占 80%+，微调点缀占 ≤20%，严禁把地面涂成黑红紫脏乱花泥地！）；在屋檐、树冠下与水岸优雅垂挂 `vine`、`cave_vines[berries=true]`、`weeping_vines`、`spore_blossom`、少量浮空花瓣与 `iron_chain`/`copper_chain` 悬吊灯笼，配合同色系木/石按钮做精致铆钉与砖石微凸纹理。

### 4. 克制精雕的展示实体、隐形展示框与盔甲架（Sculptural Restraint on Entities）
**`ouranos_architect_color` 鼓励在关键视觉焦点用展示实体画龙点睛，但严禁廉价堆砌破坏建筑美感**（详见 [references/creative-foliage-and-entities.md](./references/creative-foliage-and-entities.md)）：
- **少而精、比例考究的 `block_display`**：只用于建筑真正需要非正交实体的高价值构件（如比例扎实 `0.25~0.5` 格厚的斜木撑/屋脊宝顶/精致拱饰/极窄玻璃栏杆），**严禁在建筑立面或窗洞前乱插一堆极细长（`scale < 0.12` 且长度 > 4 格）的刺眼黄/青色“激光针刺棍”！**
- **干净清晰的 `text_display` 与 `item_display`**：匾额/招牌优先使用简短清晰的英文/数字或高对比度洁净配色（`background: 0x660D1320`），尺寸贴合建筑尺度且挂载在真实门楣/立面位置，避免凌空乱飘大黑框；全部按语义 `tag` 分组管理。
- **隐形展示框 & 盔甲架 `.mcfunction`**：游戏内需进一步添置隐形固定展示框（`{Invisible:1b,Fixed:1b}`）或定姿微缩盔甲架时，可一键随档生成兼容目标 MC 版本的 `.mcfunction` 清单。
- **自定义 3D 立体分层头颅装饰严格按需（v1.0.8 硬性红线 · 零预设）**：**即使在色彩艺术模式下，只要用户没有明确强调可以使用头颅作为装饰（例如未明说“可以用头颅建筑/头颅装饰/画几个自定义头颅摆件”），就严禁调用 `ouranos_set_block_entity` 绘制或放置任何 `player_head` / `player_wall_head` 自定义头颅！** 常规艺术装饰优先使用方块微雕、混色渐变与展示实体。仅当用户明确允许或要求使用自定义头颅时，方可通过 `ouranos_set_block_entity` **从零手绘高层次感双层像素艺术（严禁依赖预设，服务端无 `preset`）** 或导入 64×64 皮肤 PNG / HeadDB Mojang `texture_hash`/`texture_url`：
  - **层次感绘制工艺铁律**（对标 minecraft-heads.com 顶级工艺）：① 必须同时绘制底壳 `faces` + **真实凸起 3D 实体浮雕外层 `hat_faces`**（贪心合并生成带厚实侧壁倒角的 3D 微棱柱，勾勒灯框、铜箍、花瓣、耳朵、表圈、瓦檐、雕花护角，严禁画成平面纸片色块）；② 选配对应 **`material`**（`fur`/`wood`/`metal`/`ceramic`/`stone`/`glass`/`fabric`/`emissive`/`auto`）与默认 **`shading="craft"`**（导入现成 64×64 皮肤自动切 `shading="raw"`），自动叠加外层对底壳的接触投影（Contact Drop-Shadow）、色相偏移顶光立体明暗与材质微颗粒；③ 传 `preview=true` 出 **320×320** 实时 3D GPU 预览图验质感（查已保存库用 `action="list_heads"`），支持 `rotation=0..15` 落地 16 向 / `wall=true`+`facing` 贴墙挂件，导出 100% 纯原版方块与 `1.20.1 SkullOwner` / `1.21+ profile` NBT。

### 5. 双引擎协同 + 边建边看 + v1.0.9 中宏观大建筑编译、L0.5 坡地约束与三级视觉词典内核
- **大建筑三阶流与坡地接地（v1.0.9 破局大建筑扁平/排排站）**：凡构建 **`>= 32` 格大型艺术地标或城邦**，先用 `ouranos_survey_map(include_constraints=true)` 获取 L0.5 五级坡度约束与可用台地，再用 `ouranos_build_structure(kind="macro_massing", phase="greybox", wings=[...])` + **`ouranos_capture_camera(preset="multiscale")`** 一键审**远景剪影 + 俯视第五立面 + 中观立面 + 1.62m 贴脸人视**四尺度联图；确认体块穿插与负空间神韵后，一键编译 `phase="meso"|"detailed"`（或单调 `site_grounding` / `cga_facade` / `multi_wing_roof` 天沟交线 / `urban_parcel_fabric` 曲线共享山墙街屋），再以 **`ouranos_replace_blocks(macro_painting=true)`**（低频 `0.055` 约 18 格级油画宽笔触 + `macro_tripartite` 垂直/AO/受光融合）给大墙面与第五立面泼洒水彩级色阶渐变，并跑 **`ouranos_inspect_region(mode="audit_macro")`** 终审进深比、三段式与图底 ΔE 对比！
- **双引擎合理搭配**：宏观地形侵蚀（`ouranos_sculpt_terrain` / `ouranos_erode_terrain`）、曲面屋顶（`ouranos_build_structure(kind="parametric_roof")`）、拱顶穹顶与玫瑰窗（`parametric_vault`）、斜向无破洞构筑（`ouranos_build_rotated` `watertight=true` / `rotate_bounds`）、自定义截面沿 3D 曲线放样（`ouranos_sculpt_curve(loft_bounds=...)`）、室内承重/楼梯/暴露屋架（`interior_structure`）、**CIELAB 色号求解与烘培 AO / 法线受光 / `macro_tripartite` 涂装（`ouranos_replace_blocks`）** 与 Rhai 实时脚本（`ouranos_eval_sculpt`）按需混用；
  - **一级多维树状视觉词典 + 368 维（96 概念轴）双语向量检索**：调用 `ouranos_list_mod_blocks(tree_path=""|"by_role/wall_cladding"|"by_role/roof_tile"|"by_role/floor_paving"|"by_role/window_glazing"|"by_color/accent_vivid/..."|"by_face/...", exposed_face="top|bottom|side|back|front", scale="micro"|"standard"|"grand", emissive_only=true, transparent_only=true, semantic_query="...")`，覆盖全部 1,100+ 可建造原版方块（已剔除 56 种技术/虫蚀/传送门方块）+ 118 条精选建筑隐喻与全部已导入 Mod，轻松挖掘单面隐藏神砖与按色系/发光/透明精准筛色！
  - **二级全文明 1~4 级微结构树（306 套 / 15 主干 / 71 叶节点）+ 挂载感知拼图 + 三级资产目录树**：调用 `ouranos_template(action="search_details"|"preview_details"|"place_detail"|"assemble_detail"|"discover_combos", tree_path="...", scale="micro"|"standard"|"grand", style="...", mount="floor"|"wall"|"ceiling", offset=0, preview=true, semantic_query="...", palette_remap={...})`，完整覆盖 5 基础分支 + `east_asian_arch`（中式斗拱/牌坊/日式鸟居枯山水）、`roof_spires`、`desert_byzantine`、`modern_civic`、`cyber_scifi`、`fantasy_magic`、`agriculture_craft`、`terrain_transitions`、`transport_vehicles`、`monuments_ruins` 与扩充室内；支持贴墙自动配背墙正拍、吊装自动配天花板 #1~#9 GPU 标本拼图，落地时 `palette_remap` 支持 `wood:`/`stone:`/`color:`/**`copper:`** 四大家族换色融入色彩剧本；持久化 3D 资产库亦支持多级 `tree_path` 分类归档与导出！
  - **2× / 4× 子体素精雕**：精细拱券、线脚檐口、雕花喷泉与阶梯山花直接给 `ouranos_eval_sculpt` 或 `ouranos_set_blocks` 传 **`subvoxel_scale: 2`（`2×2×2` 八分体素，全自动编译 40 种楼梯/半砖）或 `subvoxel_scale: 4`（`4×4×4` 微体素，额外编译活板门/石墙/栅栏/玻璃板/铁链）** + `merge_existing: true` 原地雕刻倒角；复杂程序化群落可配合 [scripts/ovox_studio.py](./scripts/ovox_studio.py) 模块化写入！
- **边建边看 + 模组选材视觉预检 + Artismix 交互微雕**：
  - 使用陌生模组方块（Create / Yuushya / Chipped 等）或复杂朝向方块前，先用 `ouranos_list_mod_blocks` 检索 ID 与紧凑视觉摘要（`hex` / `luma` / `roughness` / `bbox` / `hollow_pct`），再调用 **`ouranos_capture_camera(preset="render_block_states", states=[...], tile_size=256)`** 一次把 1~32 个候选方块状态渲染为透明底 256×256 预览图 / 标号拼图板（自动用紫黑格标出未加载的 `MISSING` 方块），**先看清花纹、朝向与 3D 造型再下笔！**
  - 每建完一块体量或一组配色渐变，立刻调 `ouranos_capture_camera`（交替使用 `quality="vanilla"` 验真色 + `quality="cinematic"` 验氛围光影，支持 `transparent=true` 导出透明底建筑立绘）审图；导出前可跑一次 `ouranos_inspect_region(mode="text_audit")` 捕获肉眼易漏的微观缺陷（悬空灯笼、断门、楼梯碰头、立面平整告警）。**【纯文本/无视觉模型分流】**：若当前模型不具备看图能力，则跳过 PNG 截图，改用 `ouranos_capture_camera(preset="ascii_views")`（4 向 ASCII 立体轮廓+凹凸深度图+楼层切片）+ `ouranos_inspect_region(mode="text_audit")` + CIELAB Hex 自动求解 + 模组 `visual` 摘要形成完整闭环（多模态模型严禁拿 `ascii_views` 替代真实审图！）；也可引导用户在 Artismix 2 列紧凑工具台中使用 **🌈 CIELAB 渐变画板**、**🫧 3D 平滑/融化与高级遮罩笔刷**、**🎭 3D 展示实体微雕工坊**、**🔀 选区设计方案分支 A/B/C 与视口分屏拉杆对比**、**🚶 1.62 格第一人称漫步（F 键）** 与 **🔧 3D 调试棒**。
- **严禁臆造原版不存在的方块 ID**，并遵守 MC `1.20.1 / 1.21.1 / 1.21.11 / 26.3` 版本适配规范（未指定默认 `1.21.11`）；用户喊停（Stop Means Stop）立即收口导出。

---

## 参考手册路由

| 阶段 | 何时阅读 | 手册路径 |
| :--- | :--- | :--- |
| **色号渐变与绘画式光影图谱** | 调配多段色彩渐变、按 Hex/RGB 跨材质混色、绘制烘培阴影与受光前（**必读！**） | [references/color-gradient-atlas.md](./references/color-gradient-atlas.md) |
| **反重力植被、微雕与展示实体/展示框/盔甲架** | 制作浮空彩色树冠、反重力草花藤蔓、按钮/锁链/吊灯微雕、Display Entities 与隐形展示框/盔甲架前（**必读！**） | [references/creative-foliage-and-entities.md](./references/creative-foliage-and-entities.md) |
| **立体层次与非规整造型** | 构思地貌高差、错层体块、深挑屋檐与镂空负空间前 | [references/depth-and-anti-flatness.md](./references/depth-and-anti-flatness.md) |
| **Ouranos 49 工具实战选型** | 选用参数化屋顶/拱顶、曲线截面放样、斜向无破洞、Rhai 与 Python OVOX 前 | [references/ouranos-mcp-playbook.md](./references/ouranos-mcp-playbook.md) |
| **参考图无盲区识图与校核** | 用户提供参考图/概念画/截图复刻时 | [references/reference-vision-protocol.md](./references/reference-vision-protocol.md) |
| **主奇观与高阶构图** | 提升地标视觉张力与单镜头戏剧性时 | [references/spectacle-and-signature-craft.md](./references/spectacle-and-signature-craft.md) |
| **Python OVOX 辅助库** | 编写高精度色阶渐变与程序化建筑脚本时 | [scripts/ovox_studio.py](./scripts/ovox_studio.py) |

---

## 色彩流创作 5 步工作流

1. **Step 0 · 确立色彩剧本与情绪氛围**：不要先写死“这是石头房子”，而是先定 **主色相流向（例：深靛紫影 → 灰紫陶瓦 → 粉白方解石 → 暖金高光，或任何贴合题材的色彩脚本）**、明度分布（暗/中/亮比例）与体块剪影；新建独立 `world_id`。
2. **Step 1 · 构筑体块与流动曲线骨架**：用 `parametric_roof` / `parametric_vault` / `ouranos_build_rotated` / `ouranos_sculpt_curve(loft_bounds=...)` / `ouranos_eval_sculpt` 或 `OvoxCanvas` 搭出富于张力、高低错落的建筑体量，**立刻拍一张 `quality="vanilla"` 快检剪影**。
3. **Step 2 · 实施多段混色与光影渐变上色**：用 Rhai `fbm3` / Python 3D 梯度映射 / `ouranos_replace_blocks(y_gradient=...)` 为墙面、屋顶、山石涂装 4~7 阶连续色带，在檐底/凹槽/根部刻意压暗画出 AO，在脊线/向阳面提亮画出受光；**用 `quality="vanilla"` 验真色阶过渡是否丝滑自然**。
4. **Step 3 · 泼洒反重力生态、神秘微雕与展示实体**：
   - 种下混杂浮空彩色树冠、扭曲混搭原木树干、反重力草花、垂藤/发光浆果/甜浆果；
   - 点缀铁链/铜链、悬吊灯笼、栅栏、活板门、按钮颗粒与神秘小物件；
   - 在建筑视觉焦点（挑檐、尖顶、中庭吊灯、悬浮法阵、匾额、墙挂饰物）添置 `ouranos_spawn_display_entities`（及按需输出隐形展示框/盔甲架 `.mcfunction`）。
5. **Step 4 · 原版 + 电影级双模式验收、自动出片与交付**：
   - 先用 `ouranos_capture_camera(quality="vanilla")` 确认纯原版色块关系无瑕，再拍 `quality="cinematic"`（或 `transparent=true` 透明底立绘）欣赏光影氛围；
   - **建完自动拍展示视频（异步防超时）**：当用户要求拍展示视频或全套成品交付时，给前期建造步骤写清晰 `label`，验收后调用 `ouranos_capture_camera(preset="studio_timelapse", async_job=true, phase_subtitles=true, width=1920, height=1080, fps=30, duration_sec=8.0)` 和/或 `preset="studio_orbit"`（`time_of_day="sweep"` 日夜流转，按题材配 `weather="rain"|"snow"|"fireflies"`）/ `preset="studio_keyframe"`，再用 `ouranos_capture_camera(preset="studio_status", job_id="...")` 轮询至 `status=="done"` 输出 `.mp4` 路径；
   - `ouranos_resolve_world` → `ouranos_save_world` → 按需导出 `.zip` 存档 / `.litematic` / `.schem` / 单文件 3D 展厅 `.html` / `.glb` / 4K 海报 / 60fps MP4 视频。


### v1.0.8 三级树状检索、装配可靠性与自定义头颅红线
- **一级视觉词典（1,100+ 可建造原版+Mod，118 条精选可供性）**：新增 `by_role/{wall_cladding,roof_tile,floor_paving,window_glazing}` 与 `by_color/accent_vivid/{blue_indigo,purple_magenta,red_pink,yellow_amber}`，支持树路径模糊纠偏（`resolved_path`）、约束渐进松弛（`relaxed_filters`）、防误爆中英同义词桥、铜/釉陶/彩玻/12木系家族继承、`exclude_gravity`/`emissive_only`/`transparent_only`、MC `1.20.1~26.3` 兼容过滤（`version_fallbacks`）与 **368 维（96 语义轴）向量精排**。
- **二级 306 套全文明微结构库 & 三级资产目录树**：支持 1~4 级深层目录树、旧路径别名自动重定向、`offset` 分页、`mount="floor"|"wall"|"ceiling"` 挂载面过滤与挂载感知拼图相机（贴墙自动配背墙正拍、吊装自动配天花板）、`copper:` 氧化铜家族映射、8 类扩展拓扑、已有库优先召回（`recommended_existing`）、大尺度 `subvoxel_handoff`、生存重力守卫，以及三级持久化资产库多级 `tree_path` 归档与子树导包。
- **自定义头颅铁律（v1.0.10 自包含修复）**：未获用户明确要求/允许时，严禁调用任何 `player_head` / `player_wall_head`；获准后严禁依赖预设（服务端已零预设），必须同时手绘底壳 `faces` + 真实凸起 3D 浮雕外层 `hat_faces` + `material` 微纹理（或导入 64×64 皮肤 / HeadDB 哈希），保存时自动内嵌进 `.ouranos` 并在网页端无缓存实时显示。
- **AI 自绘材质包方块铁律（v1.0.10 · 严格按需 · 零默认篡改）**：**即使在色彩艺术模式下，只要用户未明确指出/许可“可以自绘材质包 / 自绘材质包方块”，就严禁调用 `ouranos_import_mod(action="paint_resource_pack")` 覆盖原版方块贴图！** 仅当用户明确授权自绘材质包时，方可绘制 16×/32×/64× 无缝平铺多面/动画方块贴图，自动打包为可下载 `.zip` 资源包并实时热生效（且 CIELAB 渐变引擎会自动读取最新自绘材质包色值！）。
- **零漏风气密审计与中式古建跨朝代专精（v1.0.10）**：中式/东亚古建严禁平瓦面深浅混贴伪造光影（瓦面明暗靠同材质 `tile_mode="geometric_rib"` 3D 物理高差 + 结构剪边，把 CIELAB 渐变留给墙体/台基/山石！）；优先调用 `ouranos_build_structure(kind="chinese_column_grid", clear_stale_columns=true)` 落规范奇数开间柱网，再用 `kind="east_asian_roof" | "cruciform_xieshan"` 按朝代选 `era_profile="tang_liao"|"song_jin"|"yuan"|"ming_qing_official"|"jiangnan_southern"|"vernacular_shanxi"|"huizhou_minju"`（或自定义 `purlin_ratios`），开启 `rafter_structure=true, double_rafter=true, watertight=true` 自动生成五层「檩→檐椽→飞椽/角梁→望板→3D真瓦垄」；验收必跑 `ouranos_inspect_region(mode="audit_chinese")` + `mode="audit_enclosure"` 与 `ouranos_resolve_world(auto_seal_roof=true, auto_seal_seams=true)`；`audit_macro` 支持墩台建筑上部立面防误判，`audit_floating` 扩容至 500 万方块。
