---
name: ouranos_architect_survival
description: >-
  Ouranos v1.0.10 Pro Survival-Faithful Minecraft Java (1.20.1 / 1.21.1 / 1.21.11 / 26.3 + Litematica v7, default 1.21.11)
  architectural & world-building skill (Windows & macOS) focused on grounded structural integrity, survival buildability,
  deep 3D spatial layering, sculptural relief, organic non-uniform composition, Airtightness & Enclosure Leak Auditor
  (audit_enclosure / audit_leaks + auto_seal_roof / auto_seal_seams + Watertight East-Asian Curved Roof east_asian_roof / cruciform_xieshan with 0.18-block trapdoor_wadang & coffered_ceiling + Podium-Aware audit_macro + 5M-voxel audit_floating),
  L0.5 Terrain Constraint & 18-Technique Hillside Grounding Solver
  (site_constraints + site_grounding plinth/terrace/drop_floor/stilts/cantilever), Macro/Meso Large-Building Compilers
  (Greybox-to-Detailed macro_massing, Base-Shaft-Crown 4..8-block deep-relief cga_facade, analytical multi_wing_roof valley-gutter solver,
  curved-road party-wall urban_parcel_fabric, macro_painting broad CIELAB brushstrokes, audit_macro & 4-scale multiscale camera sheet),
  Perceptual CIELAB Hex Gradient Solver & Baked-AO Weathering
  (with exclude_gravity=true survival safety), 2x/4x subvoxel compiler (auto-compiling 40 stair states, slabs, trapdoors, walls, fences, chains),
  3-tier visual affordance tree (1,100+ buildable blocks, 118 curated affordances) + 306-recipe multi-civilization micro-detail tree (15 branches / 71 leaves, mount-aware contact sheet, copper oxidation remap) + 368-dim (96-concept) bilingual vector search + Level-3 persistent asset tree_path,
  Axiom-grade brush masking & 3D smooth/melt sculpting (with 90-degree sharp edge preservation),
  Region Design Variants (A/B/C branches + Viewport Split-Screen Wipe Compare), Authentic Vanilla MC Shader verification (quality="vanilla"),
  unified building text_audit compiler, 1.62-block First-Person walk-through & 0.6x1.8 interior walkability auditing, general-purpose parametric curved roofs/vaults/trusses/staircases
  and watertight oblique-angle builds, 3D Debug Stick + Path Loft + Laser Measure Ruler, Custom MC Resource Pack (.zip 16x/32x/64x HD) hot-swap,
  Real-Time WebGL2 3D Clipping Plane (X/Y/Z cutaway), Lego-style single-file offline Layer-by-Layer Build Blueprint Manual (.html),
  Cinematic & Vanilla GPU Render Studio Pro Ultimate (async 60fps MP4 + transparent PNG cutouts), single-file offline 3D Showcase .html + .glb 3D mesh + Survival BOM (Shulker Box calculator),
  2D Plan Sketch & DEM Heightmap PNG terrain import, in-game auto-build animation datapacks (.mcfunction .zip),
  disciplined moderate reuse of the persistent 3D Asset Library, NeoForge/Fabric/Forge modded .jar + vanilla mixed building (with render_block_states visual pre-check),
  strictly opt-in Display Entities, strictly opt-in zero-preset 3D-Layered AI-Paintable Custom Decorative Player Heads (self-contained inside .ouranos & zero-cache WebGL2), & strictly opt-in AI-Paintable Resource Pack Block Textures (ouranos_import_mod action="paint_resource_pack", ONLY when explicitly authorized by the user), non-destructive in-place Anvil world patching,
  full-state atomic Undo/Redo, pragmatic hybrid crafting (49 built-in GPU/Rust MCP tools + Python OVOX scripting),
  and progressive build-and-inspect camera verification. Use whenever the user asks for survival-ready, grounded, structurally authentic
  Minecraft Java architecture, cities, interiors, survival BOMs, Lego layer-by-layer build manuals, or schematics via Ouranos MCP
  (生存向建筑、可手撸建造、生存材料表、逐层建造说明书、写实结构建筑、零漏风气密审计、水密东亚飞檐歇山、按需自绘材质包方块、大建筑白模到中观CGA、坡地18手法接地、曲线街区共享山墙、CIELAB自然风化渐变、方案分支对比、原版着色器验色、1.62第一人称验收、树状视觉词典、306全文明微结构库、我的世界城池、Litematica v7投影、原存档写回).
---

# Ouranos Architect · Survival Edition — 生存可造 · 真实结构 · 边建边看体素建筑指南 (v1.0.10 Pro)

面向 **Ouranos v1.0.10 Pro MCP**（支持 **Minecraft Java `1.20.1` / `1.21.1` / `1.21.11` / `26.3` + Litematica v6/v7，未指定时默认 `1.21.11`**，Windows & macOS 双端，49 个原生 MCP 工具）的**生存写实向建筑与造景工作流**。

> 如用户追求**纯色彩油画混色渐变、反重力浮空植被、神秘微雕按钮与主动使用展示实体/隐形展示框/盔甲架的创意艺术建筑**，请切换到姐妹技能 **`ouranos_architect_color`**。本技能（`ouranos_architect_survival`）专注**真实重力落地、生存模式可按图手撸（配生存 BOM 潜影盒总账 + 乐高式逐层建造说明书 `.html` + Litematica v7 投影）、真实 `0.6×1.8` 史蒂夫室内动线与严格按需启用展示实体**。

---

## 铁律红线（绝对优先）

1. **双引擎各展所长（Pragmatic Hybrid Craft）**：
   - **优先调用 Ouranos v1.0.10 原生几何、气密水密东亚曲檐、中宏观大建筑编译、材质渐变与地形工具**（详见 [references/ouranos-mcp-playbook.md](./references/ouranos-mcp-playbook.md)）：
     - **零漏风气密审计 + 中式古建跨朝代专精引擎（v1.0.10）** → 凡建造中式/东亚古建与大屋顶，**严禁在平瓦面深浅混贴伪造光影、严禁跳过望板与双层重椽、严禁在无水平`冲出`的直角上硬掰翘角、严禁遗留杂乱重柱或未删旧柱！** 优先调用 **`ouranos_build_structure(kind="chinese_column_grid", clear_stale_columns=true, era_profile=...)`** 落规范奇数开间柱网、柱础与内外大梁（自动清场防撞柱）；屋顶优先用 **`ouranos_build_structure(kind="east_asian_roof" | "cruciform_xieshan", era_profile="tang_liao"|"song_jin"|"yuan"|"ming_qing_official"|"jiangnan_southern"|"vernacular_shanxi"|"huizhou_minju", tile_mode="geometric_rib", rib_relief=0.45, rafter_structure=true, double_rafter=true, watertight=true, trapdoor_wadang=true, coffered_ceiling=true)`**（支持自定义 `purlin_ratios` 泛化跨朝代曲线，用同材质 3D 凹凸真瓦垄 + 清晰结构剪边 + 完整「檩→檐椽→飞椽/角梁→望板→瓦作」五层叠压）；验收必跑 **`ouranos_inspect_region(mode="audit_chinese")`** 与 **`mode="audit_enclosure"`**（目标 0 斑马瓦噪、望板≥95%、双层重椽合格、柱网 0 残柱、0 漏风），局部针孔可用 **`ouranos_resolve_world(auto_seal_roof=true, auto_seal_seams=true, seal_block="spruce_planks")`** 兜底补封！`audit_macro` 已升级墩台建筑上部立面探测，`audit_floating` 扩容至 **500 万方块**。
     - **L0.5 地形约束集 + 山地 18 手法自动接地（v1.0.9）** → 落建筑前先用 **`ouranos_survey_map(include_constraints=true)`** 读取五级坡度分区（`<3%/3-10%/10-25%/25-50%/50-100%`）、凹凸坡形、等高线方向、汇水排水与可用台地；再用 **`ouranos_build_structure(kind="site_grounding", technique="auto"|"plinth"|"terrace"|"drop_floor"|"stilts"|"cantilever")`** 依山就势生成收分台基、扶壁筑台、通透拱券底商掉层或斜撑吊脚架空，**彻底杜绝坡地光板石墩！**
     - **大建筑白模→中观 CGA 多翼编译 + 曲线街区共享山墙（v1.0.9，攻克大建筑扁平/排排站痛点！）** → 凡建造 **`>= 32` 格大建筑或城邦**，强制采用 **「先白模、再中观、后微观」三阶流**：① 先调 **`ouranos_build_structure(kind="macro_massing", phase="greybox", wings=[...])`** 出素色多翼体量草模，用 **`ouranos_capture_camera(preset="multiscale")`** 一键审**远景剪影 + 俯视第五立面 + 中观立面 + 1.62m 贴脸人视**四尺度联图；② 确认体量神韵后切 **`phase="meso"|"detailed"`**（或单独调 `kind="cga_facade"` 建 4~8 格等比进深三段式巨柱立面、`kind="multi_wing_roof"` 精确求解 L/T/U/十字屋顶 3D 天沟交线、`kind="urban_parcel_fabric"` 沿曲线街道生成共享山墙连排街屋与自然穿插窄巷）；③ 大面表皮用 **`ouranos_replace_blocks(macro_painting=true, exclude_gravity=true)`** 施以 18 格级大笔触 `macro_tripartite` 宏观绘画，并在关键入口/桥头/广场叠加二级 306 微结构与 2×/4× 子体素精雕；④ 终审必跑 **`ouranos_inspect_region(mode="audit_macro")` / `mode="text_audit"`** 排查浅进深、缺三段式、蜂窝重复窗与平板第五立面！
     - 宏观地形/水力侵蚀/浮空岛 → **`ouranos_sculpt_terrain` + `ouranos_erode_terrain` + `ouranos_terrain_brush` + `ouranos_sky_island`**
     - 通用参数化曲面屋顶/多边形屋顶/拱顶/穹顶/玫瑰窗花格 → **`ouranos_build_structure(kind="parametric_roof" | "parametric_vault")`**（自动按局部坡度求解楼梯/半砖并无缝衔接转角！）
     - 自动室内楼板、承重柱网、防碰头旋转/双跑楼梯与贴合坡顶的暴露桁架 → **`ouranos_build_structure(kind="interior_structure" | "interior_staircase" | "roof_truss")`**
     - 3D 样条曲线 & **自定义手雕截面沿 3D 曲线放样** → **`ouranos_sculpt_curve`**（传入 `loft_bounds: [x0,y0,z0,x1,y1,z1]`）
     - 任意角度无破洞斜向构筑（`22.5° / 30° / 45°` 超采样 + 对角针孔封闭）与已有选区斜转 → **`ouranos_build_rotated`**（`pitched_hall` / `rotate_bounds`）
     - **CIELAB 色号自然风化渐变、大尺幅宏观绘画与精确遮罩替换（v1.0.9）** → **`ouranos_replace_blocks`**（支持 `solve_palette_only=true` + `exclude_gravity=true` 杜绝落沙/混凝土粉塌方、`gradient_mode="vertical"|"baked_ao"|"directional_light"|"macro_tripartite"`、`macro_painting=true` 大笔触与 `mask` 精准限定表皮/朝向/坡度）
     - **一级多维树状视觉可供性词典 + 368 维（96 语义概念轴）双语向量检索（v1.0.8）** → **`ouranos_list_mod_blocks`**（同时覆盖全部 1,100+ 可建造原版方块（已自动剔除 56 种技术/虫蚀/传送门方块）与已导入 Mod，内置 **118 条**精选 `block_affordances.json` 建筑隐喻！传 `tree_path=""` 一键浏览 `by_role/`（新增 `wall_cladding` / `roof_tile` / `floor_paving` / `window_glazing` 四大主材分支 + `shutter_louver`）、`by_shape/`、`by_face/`、`by_color/`（`accent_vivid` 细分为蓝/紫/红粉/黄橙 4 子色系）、`by_scale/` 5 棵正交树，或用 `exposed_face="top|bottom|side|back|front"` 查“单面露出”神砖如 `loom` 空书架/`barrel` 底面木板/`blast_furnace` 铆钉铁板/`*_shelf` 原生三格置物架，支持 `exclude_gravity=true`、`emissive_only=true`、`transparent_only=true` 与自然语言 `semantic_query` 368 维向量检索；内置模糊纠偏 `resolved_path`、约束渐进松弛 `relaxed_filters`、防误爆中英同义词桥、铜/釉陶/彩玻/12木系家族继承与 MC 1.20.1~26.3 版本兼容过滤 `version_fallbacks`！）
     - **二级全文明 1~4 级微结构树（306 套）+ 逆向槽位装配 + 挂载感知标本拼图（v1.0.8）** → **`ouranos_template`**（`action="search_details"` 按 `tree_path=""` 浏览 **15 大主干 / 71 个叶节点 / 306 套零浮空、零重力塌方、树叶全锁 `persistent=true` 的可换材组件**，覆盖 5 基础分支 + **`east_asian_arch/{chinese,japanese}`（中式斗拱/牌坊/月洞门/太湖石、日式鸟居/枯山水/町屋暖帘）**、**`roof_spires`（老虎窗/脊兽/L型飞檐转角）**、**`desert_byzantine`（马蹄拱/花砖窗/洋葱穹顶/巴扎）**、**`modern_civic`（幕墙/公交站/红绿灯/空调外机/光伏/冷却塔/扶梯）**、**`cyber_scifi`（霓虹灯牌/涡轮排风/机柜/气闸/反应堆/机械臂）**、**`fantasy_magic`（精灵拱/占星仪/符文法阵/晶簇）**、**`agriculture_craft`（风车/水车/养蜂/酒窖/床弩/投石机/高炉/龙门吊）**、**`terrain_transitions`（悬崖支护/挡土排水/踏步石/吊桥）**、**`transport_vehicles`（马车/汽车/蒸汽机车/帆船/飞艇/穿梭机）**、**`monuments_ruins`（断柱/残拱/维京龙首/方尖碑）** 及 `interior/{royal_sacred,shop_display,lab_workshop,bedroom_living,stairs_circulation}`！支持 `scale` / `style`（中英双语）/ `mount="floor"|"wall"|"ceiling"` / `offset` 分页 / `preview=true` 挂载感知（贴墙自动配背墙正拍、吊装自动配天花板）标号拼图、`palette_remap`（含 `copper:copper->oxidized` 氧化铜家族映射）、`place_detail` 自动贴地/贴墙/吸顶与三级持久化资产库 `tree_path` 多级目录树！）
     - 实时雕刻/局部精修/群系/方块实体 → **`ouranos_eval_sculpt`（Rhai，400万块/次）+ `ouranos_fill_box` + `ouranos_set_blocks` + `ouranos_scatter_forest` + `ouranos_set_biome` + `ouranos_set_block_entity`**；需要精细拱券、阶梯山花、线脚倒角、弧形池沿或雕花小品时，直接给 `ouranos_eval_sculpt` 或 `ouranos_set_blocks` 传 **`subvoxel_scale: 2`（`2×2×2` 八分体素，全自动精确编译 40 种楼梯内外转角 + 上下半砖）或 `subvoxel_scale: 4`（`4×4×4` 微体素，额外编译活板门/石墙/栅栏/玻璃板/铁链）**，配合 `merge_existing: true` 可直接在现有实心墙上用 `"air"` 凿出倒角拱窗，无需手算楼梯/半砖 `facing/half/shape`！
   - **复杂参数化群落或高吞吐体块**可放心搭配 [scripts/ovox_studio.py](./scripts/ovox_studio.py)（`OvoxCanvas(world_id=...)`），按阶段分步 `flush` 并边建边看。

2. **「建一点、看一眼」渐进施工 + 原版着色器验真色（Build-a-Bit, Inspect-Immediately）**：
   - **禁止**一口气盲写整城或整栋巨构后再第一次截图！每完成一个里程碑立即调用 `ouranos_capture_camera`（传明确 `cam` 与 `look_at`）并用 `read_file` 审图。
   - **原版着色器验色（v0.13.1）**：可随时调用 `ouranos_capture_camera(quality="vanilla", time_of_day="day")`（无光影偏色、真实 MC 六向明暗 + 平滑 AO + 经典蓝天云）客观核验方块配色对比度与造型轮廓，再配合 `quality="cinematic"` 验收光影海报。
   - 审室内与檐底时善用 `clip_y` 水平剖切、`preset="interior_rooms"`、`preset="underside"` 与 `ouranos_inspect_region(mode="text_audit" | "audit_interior" | "audit_micro" | "audit_floating")`（其中 `text_audit` 一键综合排查浮空碎块、地基悬空缝、断门/断床、反装活板门、楼梯碰头、不可达房间与立面凹凸度并给精确 `[x,y,z]` 坐标），并鼓励用户在 Artismix 中按 `F` 切 **1.62 格第一人称漫步**实测台阶攀爬与防碰头层高。
   - **【纯文本/无视觉模型分流】**：具备多模态视觉能力时**必须坚持真实渲染图审图**（仅将 `text_audit` 作微观缺陷辅检，绝不用 ASCII 替代看图）；**仅当运行在无视觉纯文本模型时**，改用 `ouranos_capture_camera(preset="ascii_views")`（4 向正交 ASCII 立面 + 凹凸深度图 + 平面切片）+ `ouranos_inspect_region(mode="text_audit")` + CIELAB Hex 求解 + 模组视觉摘要（`hex`/`luma`/`bbox`/`hollow_pct`）形成闭环。

3. **反平庸与反规整（No Pancakes, No Bullseyes, No Box Stamps）**：
   - 拒绝同心圆套娃、平地棋盘格与千篇一律方盒子，采用真实地貌高差、错层穿插体块、4~6 格立面进深与镂空负空间（详见 [references/depth-and-anti-flatness.md](./references/depth-and-anti-flatness.md)）。

4. **严禁“强行拉平的水泥墩丑地基”**：
   - 坡地/崖壁建筑严禁向下糊一面实心光板石墩！缓坡嵌土、中坡错层退台、绝壁必须做开放拱券底层 / 粗木斜撑吊脚楼 / 凿崖嵌壁廊道。

5. **默认单 Agent 渐进施工**：
   - 未经用户明确要求，不擅自拆分多子代理并行施工；仅当用户主动要求多 Agent 分区协作时才用 `ouranos_claim_region`。

6. **多版本原版适配、三系列模组混搭与严格按需（展示实体 & 自定义头颅）红线 + Stop Means Stop**：
   - 未指定版本默认 `1.21.11`；用户指定 `1.20.1` / `1.21.1` / `1.21.11` / `26.3` 时显式设置 `mc_version`，严禁臆造不存在的原版方块 ID。
   - 使用 NeoForge / Fabric / Forge 模组 `.jar` 时，放块前必先 `ouranos_list_mod_blocks` 查真实 ID 与属性，并用 **`ouranos_capture_camera(preset="render_block_states", states=[...], tile_size=256)`** 一次把 1~32 个候选模组/原版方块状态渲染为透明底 256×256 预览图 / 标号拼图板（自动标记 `MOD 3D` 与未加载的紫黑 `MISSING` 方块），**先看清真实外观与朝向再放置**！
   - **展示实体严格按需（Survival 模式红线）**：本生存版技能默认 **禁止** 调用 `ouranos_spawn_display_entities`，100% 使用真实可生存放置的方块与方块实体；**仅当用户明确授权启用展示实体**时方可按需调用并按 `tag` 管理。
   - **自定义 3D 立体分层头颅装饰严格按需（v1.0.8 硬性红线 · 零预设）**：**只要用户没有明确强调可以使用头颅作为装饰（例如用户未明说“可以用头颅建筑/头颅装饰/画几个自定义头颅摆件”），就严禁调用 `ouranos_set_block_entity` 绘制或放置任何 `player_head` / `player_wall_head` 自定义头颅！** 常规建筑一律优先使用 100% 原版可手撸方块微细节。仅在用户明确允许或要求使用自定义头颅时，方可通过 `ouranos_set_block_entity` **从零手绘高层次感双层像素艺术（严禁依赖任何预设，服务端已移除 `preset`）** 或导入外部 64×64 皮肤 PNG / HeadDB Mojang `texture_hash`/`texture_url`：
     - **层次感绘制工艺铁律**（对标 minecraft-heads.com 顶级工艺）：① 必须同时绘制底壳 `faces` + **真实凸起 3D 实体浮雕外层 `hat_faces`**（贪心合并生成带厚实侧壁倒角的 3D 微棱柱，勾勒耳朵、灯框、铜箍、表圈、瓦檐、花瓣、木板护角，严禁画成平面纸片色块）；② 选配对应 **`material`**（`fur`/`wood`/`metal`/`ceramic`/`stone`/`glass`/`fabric`/`emissive`/`auto`）与默认 **`shading="craft"`**（导入现成 64×64 皮肤 PNG 时自动切 `shading="raw"` 保留原图），自动叠加外层对底壳的接触投影（Contact Drop-Shadow）、像素级色相偏移顶光立体明暗与材质微颗粒；③ 传 `preview=true` 出 **320×320** 实时 3D GPU 预览图验质感（查已保存头颅库用 `action="list_heads"`），支持 `rotation=0..15` 落地 16 向 / `wall=true`+`facing` 贴墙挂件，自动内嵌进 `.ouranos` 存档与落盘官方 64×64 皮肤 PNG，并导出 100% 纯原版方块与 `1.20.1 SkullOwner` / `1.21+ profile` NBT。
   - **AI 自绘材质包方块严格按需（v1.0.10 硬性红线 · 零默认篡改）**：**只要用户没有明确指出/许可“可以自绘材质包 / 自绘材质包方块 / 重绘方块贴图”，就严禁调用 `ouranos_import_mod(action="paint_resource_pack")` 修改任何原版方块贴图！** 仅当用户明确授权自绘材质包时，方可通过 `ouranos_import_mod(action="paint_resource_pack", pack_name=..., resolution=16|32|64, blocks=[...], preview=true)` 批量或同名包增量绘制 16×/32×/64× 无缝平铺方块贴图（支持 ASCII `palette`+`pixels`/`faces` 多面、`png_base64`/`png_path` 及多帧动画 `frames`+`.png.mcmeta`），自动打包为标准可下载 MC Java `.zip` 资源包并全链路热生效（传 `action="activate_resource_pack", filename=""` 随时恢复纯原版 16×）。
   - 尊重用户配色意图（不做教条式禁色，按题材与明度层次自然配色）；树叶务必 `persistent=true`；**Stop Means Stop**——用户要求停止检查或直接导出时立即收口交付。

7. **持久化 3D 资产库「适度复用」与原存档写回安全红线**：
   - 优先适度复用自然树木变体与街景小品（`search` → `preview` → `scatter` + `palette_remap` + 在地化微调），核心地标必须现地原创；
   - `patch_world_dir` 原地写回仅在用户明确要求时调用，默认 `backup=true`。

---

## 参考手册路由（按阶段按需读取）

| 阶段 | 何时阅读 | 手册路径 |
| :--- | :--- | :--- |
| **设计规划与造型（中大型）** | 构思城池布局、地形高差、厚墙浮雕、屋顶破形与坡地地基前 | [references/depth-and-anti-flatness.md](./references/depth-and-anti-flatness.md) |
| **原版微型建筑精雕（`<= 28×28`）** | 建造小屋、茶室、商铺、铁匠铺、凉亭、庭院微宅前（必读） | [references/micro-architecture-craft.md](./references/micro-architecture-craft.md) |
| **室内精装、可游览动线与自动验收** | 规划室内分区、动线净空、叙事家具与跑 `audit_interior` / `interior_rooms` / `underside` 前 | [references/interior-craft-and-audit.md](./references/interior-craft-and-audit.md) |
| **参考图无盲区识图与并排校核** | 用户提供参考图片/照片/截图复刻时 | [references/reference-vision-protocol.md](./references/reference-vision-protocol.md) |
| **双引擎工具选型** | 决定 Ouranos 原生工具与 Python OVOX 协同分工前 | [references/ouranos-mcp-playbook.md](./references/ouranos-mcp-playbook.md) |
| **配色审美与看图门控** | 定材料表 `PAL`、布光、随时快检镜头与终审规范前 | [references/palettes-and-taste-gate.md](./references/palettes-and-taste-gate.md) |
| **主奇观与高阶构图** | 大型城池/地标要从“结构正确”拔高到“过目难忘”时 | [references/spectacle-and-signature-craft.md](./references/spectacle-and-signature-craft.md) |
| **Python OVOX 辅助库** | 决定用 Python 生成体块时直接 `import` | [scripts/ovox_studio.py](./scripts/ovox_studio.py) |

---

## 标准 6 步生存建造工作流

1. **Step 0 · 需求确认与现场勘测**：新建独立 `world_id` 与目标 MC 版本；改造既有地图先跑 `ouranos_survey_map` + `ouranos_get_annotations`；参考图复刻先跑 `analyze_ref` / `analyze_multiview`。
2. **Step 1 · 体块骨架、色彩层次与动线规划**：定非规整地形高差、主次体块、可生存获取的材料配色表与核心镜头。
3. **Step 2 · 地形雕琢 + 即时看第一眼**：`sculpt_terrain` + `erode_terrain` + `query_surface` → `capture_camera` 验收地形落差。
4. **Step 3 · 渐进分段建造（边建边看）**：骨干基建 → 主体与参数化屋顶/拱顶/斜向翼楼 → 室内楼板/柱网/防碰头楼梯/暴露桁架 → 地面接地植被与表层风化（`replace_blocks`）→ 告示牌/旗帜/容器实体与群系。
5. **Step 4 · 原版 + 光影双视觉与生存动线终审**：用 `quality="vanilla"` 验真色 + `audit_interior`（`0.6×1.8` 全房间可达）+ `audit_floating`（消灭非意图浮空块）+ `audit_micro`（微错排查）+ `interior_rooms` / `underside` 实拍纠偏。
6. **Step 5 · 生态解算、异步自动拍片与生存友好交付**：
   - `ouranos_resolve_world` → `ouranos_save_world` → 按需导出完整存档 `.zip` / Litematica v7 `.litematic` / Sponge `.schem` / **生存材料总账 BOM（潜影盒计算）** / **乐高式单文件逐层建造说明书 `.html`** / 单文件 3D 展厅 `.html` / 透明底立绘 PNG（`transparent=true`）/ 游戏内自动生长数据包 `.zip`；
   - **建完自动拍展示视频（异步防超时）**：当用户要求拍展示视频时，调用 `ouranos_capture_camera(preset="studio_timelapse" | "studio_orbit" | "studio_keyframe", async_job=true, phase_subtitles=true, time_of_day="sweep", width=1920, height=1080, fps=30, duration_sec=8.0)`，随后轮询 `ouranos_capture_camera(preset="studio_status", job_id="...")` 至 `status=="done"` 交付 `.mp4` 成品路径。
