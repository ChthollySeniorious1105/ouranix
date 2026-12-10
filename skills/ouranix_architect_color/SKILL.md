---
name: ouranix_architect_color
description: >-
  Ouranix Pro Creative & Color-Artistry Minecraft Java (1.20.1/1.21.1/1.21.11/26.3 + Litematica v7) architectural & voxel-painting skill.
  Uses Perceptual CIELAB Hex color-gradient solving from live vanilla/HD-RP/Mod textures, 60/30/10 fine-art value hierarchy,
  mask-protected `baked_ao` / `directional_light` / `macro_tripartite` painting (zero material snobbery), painterly shaded anti-gravity foliage,
  restraint-guided Display Entities, macro-to-meso compilation, scale-proportional East-Asian roofs, seeded `study_cluster` with default-ON
  zero-word-pool `perturb_prompt` (`perturb_prompt=false` to disable), authentic vanilla shader inspection, and strictly opt-in Custom Player Heads /
  AI-Paintable Resource Packs.
  Use for artistic, painterly, gradient-rich, fantasy, colorful, showcase, or display-entity-enhanced MC builds via Ouranix MCP
  (色彩流建筑、CIELAB色号渐变、大尺幅宏观绘画、烘培AO上色、混色渐变、艺术向造景、反重力浮空植被、展示实体微雕、创意建筑).
---

# Ouranix Architect · Color Edition — 色彩流 · CIELAB 渐变 · 自由表现建筑指南

面向 **Ouranix Pro MCP**（支持 **MC Java `1.20.1 / 1.21.1 / 1.21.11 / 26.3` + Litematica v6/v7，默认 `1.21.11`**，51 原生工具）的**创意色彩流与自由表现向建筑技能**。

> 与偏重生存可造性的姐妹技能 **`ouranix_architect_survival`** 不同，本技能将全套原版、高清资源包与模组方块视为**三维矿物质油画颜料盘**——用感知色空间（CIELAB / Hex / 明度 / 粗糙度）求解丝滑渐变、烘培光影、画意反重力植被与克制精雕的展示实体。

---

## 核心哲学与创作铁律

> **最高优先级硬性规定（用户要求绝对优先）**：当本 Skill 中的任何默认规范、风格建议、比例参考、配色习惯、工具路线或流程步骤与**用户的明确要求**发生冲突时，**一律以用户要求为准**——严禁用 Skill 中的“铁律”否决或擅自篡改用户的明确指令（仅系统安全与合法合规边界除外）。

### 0. 主动上网查真实参考 + `v1.6.0` 精确契约
- 遇到特定历史/地域建筑、艺术流派或真实色彩意象，**只要环境具备联网搜索/浏览能力，动工前应主动多上网查阅真实实景照片、配色实例与构造比例**再定色板与造型，下方比例与色带为实战参考而非死教条（离线环境按常识推进）。
- 不确定工具参数先调 `ouranix_discover_tools(tool=..., kind|action=...)`（≤2KB 精确 schema + 示例）；每次建筑写入必传 `part_id`，写工具支持 `op_id` / `dry_run: true` / `expected_revision`。

### 1. 明度主导、饱和克制的 60/30/10 色彩秩序（Color-First, Fine-Art Harmony）
- **方块是带肌理的油画颜料**：先定目标 Hex 色号、明度阶梯（暗→中→亮）与冷暖走向（暗部偏冷灰→亮部偏暖柔光），绝不因材质标签排斥 `terracotta` / `mud_bricks` / `tuff` / `calcite` / `wool` / `concrete_powder` / `oxidized_copper` / `prismarine` / `stripped_*_log` / `amethyst` / `pale_oak` 等任意方块。
- **零禁色 ≠ 廉价彩虹撞色**：
  - **60% 低饱和主调渐变面**：同一主色相 + 邻近冷暖偏移（色相跨度 `≤ 50°`）拉出 40~65 阶明度纵深（例：`deepslate_bricks → cyan_terracotta → tuff → dripstone_block → smooth_sandstone → calcite`）；
  - **30% 统一干净的结构骨架**：柱列、檐口、窗框、扶壁与基座保持克制收边，**绝不让全局渐变糊烂结构线**；
  - **≤ 10% 克制提亮/撞色点缀**：仅用于窗光、灯笼、檐尖与焦点饰物，严禁大面积铺高饱和纯色混凝土/羊毛杂烩。
- **原生 CIELAB 求解器**：调 `ouranix_replace_blocks(solve_palette_only=true, gradient_stops=["#2A3042","#6A687A","#C4B4A3","#EAE3D7"], gradient_steps=6, exclude_gravity=false, max_roughness=0.26, face="side")` 直接读取当前实时图集（含 HD 资源包与模组 `.jar`）解出无断层色带，详见 [references/color-gradient-atlas.md](./references/color-gradient-atlas.md)。

### 2. 分部位遮罩羽化渐变与绘画式烘培光影
- **拒绝“千层糕横条纹”与“单色光板墙”**：用 `ouranix_replace_blocks(bounds=[...], gradient_stops=[...], gradient_steps=6, gradient_mode="baked_ao"|"directional_light"|"vertical", only_exposed=true, gradient_jitter=0.28, mask={include_blocks:[...], exclude_blocks:[...]})` 给屋面、墙面、崖壁独立上色，同时 `exclude_blocks` 保护柱子、楼梯檐口与窗框。
- **`vertical` / `radial` 务必高羽化**：`gradient_jitter` 取 **`0.26~0.38`** 消除水平硬条带；大面首选 `baked_ao` 与 `directional_light`，在檐底/拱内压入冷灰暗部、屋脊/阳坡提亮暖米高光。
- **原版着色器验色（`quality="vanilla"`）**：每完成一个渐变立面/屋顶先拍 `capture_camera(quality="vanilla", time_of_day="day")` 审无滤镜色阶，确认高级通透后再拍 `quality="cinematic"`。

### 3. 「受光分层」画意植被与精致微雕
（详见 [references/creative-foliage-and-entities.md](./references/creative-foliage-and-entities.md)）
- **严禁“杂色羊毛麻子球树”**：每棵树选 **1 套和谐同色系** 按底暗→中调→亮顶分层晕染，树冠外缘保留镂空枝丫与 1~2 格飘落叶簇（树叶务必 `persistent=true`）。
- **克制地面与垂挂点缀**：地面主草皮/石板占 80%+（忌花泥地）；檐下/树冠/水岸垂挂 `vine`、`cave_vines[berries=true]`、`weeping_vines`、`spore_blossom`、少量浮空花瓣与 `iron_chain`/`copper_chain` 吊灯，配同色系按钮微凸纹理。

### 4. 克制精雕的展示实体 + 头颅与自绘材质包严格按需红线
- **少而精的 `block_display` / `text_display` / `item_display`**：只用于高价值非正交构件（扎实 `0.25~0.5` 格斜撑/宝顶/拱饰/细玻璃栏杆与贴合尺度的洁净匾额），**严禁乱插极细长（`scale < 0.12` 且长 > 4 格）刺眼“激光针刺棍”**；全部按 `tag` 管理，按需附隐形展示框/盔甲架 `.mcfunction`。
- **自定义 3D 分层头颅严格按需（零预设）**：**即使在色彩艺术模式下，未获用户明确允许/要求头颅装饰时，严禁调用 `ouranix_set_block_entity` 放置任何 `player_head` / `player_wall_head`**！获准后严禁依赖预设，须手绘底壳 `faces` + **真实凸起 3D 浮雕外层 `hat_faces`** + `material` + `shading="craft"`（外部 64×64 皮肤 PNG 自动 `shading="raw"`，支持 HeadDB 哈希），传 `preview=true` 验 320×320 3D 质感。
- **AI 自绘材质包方块严格按需**：**未获用户明确许可“自绘材质包/方块贴图”时，严禁调用 `ouranix_import_mod(action="paint_resource_pack")`**！获准后可绘制 16×/32×/64× 无缝/多面/动画贴图并实时接入 CIELAB 渐变引擎。

### 5. 双引擎协同、中宏观大建筑编译、三级树共性学习与中式弹性比例
（全部 51 工具参数详见 [references/ouranix-mcp-playbook.md](./references/ouranix-mcp-playbook.md)）
- **大建筑三阶流（`>= 32` 格）**：`survey_map(include_constraints=true)` → `macro_massing(phase="greybox")` + `capture_camera(preset="multiscale")` 四尺度联审 → `phase="meso"|"detailed"`（或 `site_grounding` / `cga_facade` / `multi_wing_roof` / `urban_parcel_fabric`）→ `replace_blocks(macro_painting=true)` 18 格宽笔触涂装 → `inspect_region(mode="audit_macro")`。
- **三级树「一对多共性学习」+ 无硬词池词块微扰（默认开启）**：开工前调 `ouranix_template(action="study_cluster", prompt=..., tree_path|style|semantic_query, count=5, preview=true)`（或 `perturb_prompt` / `study_library_cluster`），抽取 `shared_invariants` + `variation_axes` 原创第 `N+1` 个作品（不照搬原样），并按无损开槽与纯物理坐标 `orthogonal_coords` 拓展创意；**要求严格字面执行时传 `perturb_prompt=false`**。一级 `list_mod_blocks` 支持 7 维树路径与 368 维语义检索并附 `family_cluster_summary`。
- **中式/东亚古建弹性比例**：小体量（短跨 `≤14`）保 `0.5~1.5` 格轻盈薄檐（`double_rafter=false`、可关 `rafter_structure=false`），中体量（`15~26`）`1.5~2.5` 格单层檐椽，仅宏伟大殿（`≥28`）展开 `2.5~4` 格五层重椽；屋面大瓦忌高反差平瓦斑马噪点（CIELAB 渐变留给墙体/台基/山石）。
- **微雕、模组预检与双路径审图**：精细拱券/线脚给 `eval_sculpt` / `set_blocks` 传 `subvoxel_scale: 2|4` + `merge_existing: true`（单格单材质编译，1~2 格多材质薄飞檐尖请直写显式方块状态）；用模组方块前先 `list_mod_blocks` + `capture_camera(preset="render_block_states", states=[...], tile_size=256)` 验真图与 `MISSING` 标记；日常交替 `vanilla` / `cinematic`（导出前跑 `text_audit` 查漏；仅纯文本无视觉模型走 `preset="ascii_views"` + `text_audit` 分支）。
- **零光板平墙、真气密与大型建筑群强制旋转增熵**：
  - **严禁光板平墙**：即使走色彩流涂装，**也绝不允许用纯平单色大光板墙面（`≥ 6×6` 零凹凸）靠颜色渐变糊弄立体感**——任何可见外墙（含建筑群内侧配楼与主楼中段墙面）都必须配备外凸骨架/壁柱（`d=+1`）、腰线、深凹窗框或中心焦点；在半砖上放置蜡烛/花盆/灯笼时，半砖必须设为 `[type=top]` 防止悬空 `0.5` 格。
  - **大型建筑群必须旋转破正交增熵**：建造多栋建筑群、街区或复合圣殿时，禁止全图建筑 100% 锁死在 0°/90° 棋盘网格中死板堆砌（除非用户明确要求对称中轴）；必须混合使用 `ouranix_build_rotated(kind="rotate_bounds"|"pitched_hall", yaw=15..45)`、`macro_massing(wings=[{..., yaw: ...}])` 与曲线 `urban_parcel_fabric` 对次级体量做必要方向旋转与退线错位，提升空间熵；导出前必跑 `inspect_region(mode="text_audit"|"audit_macro")` 清零 `FLAT_BLANK_WALL_PANEL`、`RIGID_CLUSTER_GRID` 与 `ROOF_OPEN_HOLE` / 穹顶气密漏风。
- **版本与停机红线**：支持 `1.20.1 / 1.21.1 / 1.21.11 / 26.3`（默认 `1.21.11`），严禁臆造不存在的原版方块 ID；**Stop Means Stop**。

---

## 参考手册路由

| 阶段 | 何时阅读 | 手册路径 |
| :--- | :--- | :--- |
| **色号渐变与绘画光影图谱** | 调配多段色彩渐变、跨材质混色、绘制烘培阴影与受光前（**必读**） | [references/color-gradient-atlas.md](./references/color-gradient-atlas.md) |
| **反重力植被、微雕与展示实体** | 做浮空树冠、反重力花藤、按钮/吊灯微雕、Display Entities 与隐形展示框/盔甲架前（**必读**） | [references/creative-foliage-and-entities.md](./references/creative-foliage-and-entities.md) |
| **立体层次与非规整造型** | 构思地貌高差、错层体块、深挑屋檐与镂空负空间前 | [references/depth-and-anti-flatness.md](./references/depth-and-anti-flatness.md) |
| **Ouranix 51 工具实战选型** | 查工具参数、版本差异、资产库与 Python OVOX 避坑前 | [references/ouranix-mcp-playbook.md](./references/ouranix-mcp-playbook.md) |
| **参考图识图与校核** | 用户提供参考图/概念画/截图复刻时 | [references/reference-vision-protocol.md](./references/reference-vision-protocol.md) |
| **主奇观与高阶构图** | 提升地标视觉张力与单镜头戏剧性时 | [references/spectacle-and-signature-craft.md](./references/spectacle-and-signature-craft.md) |
| **Python OVOX 辅助库** | 编写高精度色阶渐变与程序化脚本时 | [scripts/ouranix_canvas.py](./scripts/ouranix_canvas.py) |

---

## 色彩流创作 5 步工作流

1. **Step 0 · 色彩剧本与情绪氛围**：先定主色相流向、明度分布（60/30/10）与体块剪影；新建独立 `world_id`。
2. **Step 1 · 体块、曲线骨架与默认分支拍板**：用 `parametric_roof` / `parametric_vault` / `build_rotated` / `sculpt_curve(loft_bounds=...)` / `eval_sculpt` 或 `OuranixCanvas` 搭出错落张力骨架，**立刻拍 `quality="vanilla"` 验剪影**；除非用户明确要求「全自动一次性完成」，在关键轮廓与配色轴默认调用 `ouranix_design_choice`（`draft` → `ask` → `await` / 离线 `fallback` 聊天问人 + `answer`）让人在 Studio 对比选稿后再精修，轮次由用户决定。
3. **Step 2 · 多段混色与烘培光影**：用 `replace_blocks(gradient_mode="baked_ao"|"directional_light"|"vertical", gradient_jitter=0.28, mask=...)` 或 Rhai/Python 为墙面/屋顶/山石涂装 4~7 阶连续色带，**用 `quality="vanilla"` 验色阶是否干净高级**。
4. **Step 3 · 画意植被、微雕与克制展示实体**：种下受光分层树冠、反重力草花垂藤与锁链/灯笼/按钮微雕，在视觉焦点按 `tag` 添置 `ouranix_spawn_display_entities`（按需附隐形展示框/盔甲架 `.mcfunction`）。
5. **Step 4 · 双模式验收、异步出片与交付**：
   - `quality="vanilla"` + `quality="cinematic"`（或 `transparent=true` 透明底立绘）终审；
   - 需视频时调 `capture_camera(preset="studio_timelapse"|"studio_orbit"|"studio_keyframe", async_job=true, phase_subtitles=true, time_of_day="sweep", width=1920, height=1080, fps=30, duration_sec=8.0)` 并轮询 `studio_status`；
   - `ouranix_resolve_world` → `ouranix_save_world` → 按需导出 `.zip` / `.litematic` / `.schem` / 3D 展厅 `.html` / `.glb` / 4K 图 / 60fps MP4。
