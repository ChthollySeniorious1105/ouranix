---
name: ouranix_architect_color
description: >-
  Ouranix Creative & Color-Gradient Minecraft Java (1.20.1/1.21.1/1.21.11/26.3 + Litematica v7) architectural & voxel-painting skill.
  Solves CIELAB Hex color ramps from live vanilla/HD-RP/Mod textures across any block category (stone, terracotta, wool, concrete_powder, logs, copper),
  applies 60/30/10 wall/trim/accent area budgets, mask-protected `baked_ao` / `directional_light` / `macro_tripartite` painting,
  multi-tone shaded foliage with vines/detached leaf clusters, angled `block_display`/`text_display`/`item_display` accents, macro-to-meso compilation,
  scale-proportional East-Asian roofs, seeded `study_cluster` with default-ON `perturb_prompt` (`perturb_prompt=false` to disable),
  vanilla shader checks, and opt-in Custom Player Heads / AI-Paintable Resource Packs.
  Use for artistic, gradient-rich, fantasy, colorful, showcase, or display-entity-enhanced MC builds via Ouranix MCP
  (色彩流建筑、CIELAB色号渐变、大尺幅宏观绘画、烘培AO上色、混色渐变、艺术向造景、浮空植被、展示实体微雕、创意建筑).
---

# Ouranix Architect · Color Edition — 色彩流 · CIELAB 渐变 · 自由表现建筑指南

面向 **Ouranix Pro MCP**（支持 **MC Java `1.20.1 / 1.21.1 / 1.21.11 / 26.3` + Litematica v6/v7，默认 `1.21.11`**，51 原生工具）的**创意色彩流与自由表现向建筑技能**。

> 与偏重生存可造性的 **`ouranix_architect_survival`** 不同，本技能按实时图集的 CIELAB / Hex 明度与粗糙度跨材质混配原版、资源包与模组方块，用于多段渐变涂装、烘培 AO/光照上色、分层植被与克制的展示实体微雕。

---

## 核心规则

> **最高优先级硬性规定（用户要求绝对优先）**：当本 Skill 中的任何默认规范、风格建议、比例参考、配色习惯、工具路线或流程步骤与**用户的明确要求**发生冲突时，**一律以用户要求为准**——不得用 Skill 默认规则否决或改动用户明确指令（系统安全与合法合规边界除外）。

### 0. 主动上网查真实参考 + `v1.6.0` 精确契约
- 遇到特定历史/地域建筑、艺术流派或真实色彩意象，**只要环境具备联网搜索/浏览能力，动工前先上网查阅真实照片、配色实例与构造比例**再定色板与造型，下方比例与色带仅作参考（离线环境按常识推进）。
- 不确定工具参数先调 `ouranix_discover_tools(tool=..., kind|action=...)`（≤2KB 精确 schema + 示例）；每次建筑写入必传 `part_id`，写工具支持 `op_id` / `dry_run: true` / `expected_revision`。

### 1. 明度主导的 60/30/10 面积预算与跨材质选块
- **按 Hex/明度选块，不按方块类别排除候选**：先定目标 Hex 色带、明度阶梯（暗→中→亮）和冷暖方向（暗部偏冷灰、亮部偏暖），可自由混用 `terracotta` / `mud_bricks` / `tuff` / `calcite` / `wool` / `concrete_powder` / `oxidized_copper` / `prismarine` / `stripped_*_log` / `amethyst` / `pale_oak` 等任意同色带方块。
- **60/30/10 面积分配（防多色花屏）**：
  - **60% 低饱和主调渐变面**：单一主色相 + 邻近冷暖偏移（色相跨度 `ΔHue ≤ 50°`）拉出 `ΔL* = 40~65` 明度纵深（例：`deepslate_bricks → cyan_terracotta → tuff → dripstone_block → smooth_sandstone → calcite`）；
  - **30% 统一干净的结构骨架**：柱列、檐口、窗框、扶壁与基座保持单独色值，**用 `mask.exclude_blocks` 防止渐变覆盖结构线**；
  - **≤ 10% 提亮/撞色点缀**：仅用于窗光、灯笼、檐尖与局部焦点，不大面积铺高饱和纯色混凝土/羊毛杂烩。
- **原生 CIELAB 求解器**：调 `ouranix_replace_blocks(solve_palette_only=true, gradient_stops=["#2A3042","#6A687A","#C4B4A3","#EAE3D7"], gradient_steps=6, exclude_gravity=false, max_roughness=0.26, face="side")` 读取当前实时图集（含 HD 资源包与模组 `.jar`）解出连续色带，详见 [references/color-gradient-atlas.md](./references/color-gradient-atlas.md)。

### 2. 分部位遮罩羽化渐变与烘培光影
- **避免“横条纹”与“单色平墙”**：用 `ouranix_replace_blocks(bounds=[...], gradient_stops=[...], gradient_steps=6, gradient_mode="baked_ao"|"directional_light"|"vertical", only_exposed=true, gradient_jitter=0.28, mask={include_blocks:[...], exclude_blocks:[...]})` 给屋面、墙面、崖壁分别上色，并用 `exclude_blocks` 保护柱子、楼梯檐口和窗框。
- **`vertical` / `radial` 传高羽化**：`gradient_jitter` 取 **`0.26~0.38`** 消除水平硬条带；大面优先用 `baked_ao` 与 `directional_light`，在檐底/拱内压暗冷灰、屋脊/阳坡提亮暖色。
- **原版着色器验色（`quality="vanilla"`）**：每完成一个渐变立面/屋顶先拍 `capture_camera(quality="vanilla", time_of_day="day")` 检查无滤镜色阶是否连续、边界无杂点，确认后再拍 `quality="cinematic"`。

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
- **可编程几何突破原语上限**：自由曲面、螺旋尖塔、异形拱肋、旋转穹顶与 SDF 有机融合优先用 `ouranix_eval_sculpt`（内置 `mirror_x/z/xz`、`radial_set`、`bezier3`/`bezier_tube`、`polygon_fill`、`revolve`/`hollow_revolve`、`loft_y`、`sd_*`、`smin`/`smax`，支持 `part_id`、`auto_resolve=true` 与 `subvoxel_scale: 2|4`）；审检物理底线可传 `inspect_region(mode="audit_craft", physical_only=true)` 屏蔽风格启发式噪音。若奇幻/悬空艺术造型触发阻断误杀，须先自审多视图渲染后走 `inspect_region(mode="appeal_audit", action="request", evidence_views=[...], rationale=...)` 上报人工多视图审核确认放行（绑定当前 `revision`，严禁擅自自批）。
- **立面层次与建筑群朝向（默认风格建议，按题材覆盖）**：
  - 一般渐变立面建议配合结构骨线、腰线或凹进窗框形成体量光影，但也允许极简/雕塑/现代主义题材按构图保留干净素面；在半砖上放蜡烛/花盆/灯笼时，半砖必须设为 `[type=top]` 防止悬空 `0.5` 格。
  - 有机街区或奇幻群落可借助 `ouranix_build_rotated`、`macro_massing(yaw=...)` 与 `urban_parcel_fabric` 做错落退线；礼制对称轴线或现代网格街区按题材保持规整即可。导出前确保屋顶气密与结构无悬空，视觉美感通过 `capture_camera` 原版/光影双看图与 `ouranix_design_choice` 把关。
- **版本与停止规则**：支持 `1.20.1 / 1.21.1 / 1.21.11 / 26.3`（默认 `1.21.11`），不臆造不存在的原版方块 ID；用户要求停止或直接导出时，立刻结束迭代并保存/导出。

---

## 参考手册路由

| 阶段 | 何时阅读 | 手册路径 |
| :--- | :--- | :--- |
| **色号渐变与烘培光影图谱** | 调配多段色彩渐变、跨材质混色、绘制烘培阴影与受光前（**必读**） | [references/color-gradient-atlas.md](./references/color-gradient-atlas.md) |
| **分层植被、细部构件与展示实体** | 做分层树冠、垂藤浮叶、按钮/吊灯微件、Display Entities 与隐形展示框/盔甲架前（**必读**） | [references/creative-foliage-and-entities.md](./references/creative-foliage-and-entities.md) |
| **立体层次与非规整造型** | 构思地貌高差、错层体块、深挑屋檐与镂空负空间前 | [references/depth-and-anti-flatness.md](./references/depth-and-anti-flatness.md) |
| **Ouranix 51 工具实战选型** | 查工具参数、版本差异、资产库与 Python OVOX 避坑前 | [references/ouranix-mcp-playbook.md](./references/ouranix-mcp-playbook.md) |
| **参考图识图与校核** | 用户提供参考图/概念画/截图复刻时 | [references/reference-vision-protocol.md](./references/reference-vision-protocol.md) |
| **主地标构图与视廊规则** | 规划主焦点、视廊净宽、发光源占比与按需展示实体时 | [references/spectacle-and-signature-craft.md](./references/spectacle-and-signature-craft.md) |
| **Python OVOX 辅助库** | 编写高精度色阶渐变与程序化脚本时 | [scripts/ouranix_canvas.py](./scripts/ouranix_canvas.py) |

---

## 色彩流创作 5 步工作流

1. **Step 0 · 色板与体量规划**：先定主色相范围（`ΔHue ≤ 50°`）、60/30/10 面积分配与体块轮廓；新建独立 `world_id`。
2. **Step 1 · 体块、曲线骨架与默认分支拍板**：用 `parametric_roof` / `parametric_vault` / `build_rotated` / `sculpt_curve(loft_bounds=...)` / `eval_sculpt` 或 `OuranixCanvas` 搭出错落骨架，**立刻拍 `quality="vanilla"` 验剪影**；除非用户明确要求「全自动一次性完成」，在关键轮廓与配色轴默认调用 `ouranix_design_choice`（`draft` → `ask` → `await` / 离线 `fallback` 聊天问人 + `answer`）让人在 Studio 对比选稿后再精修，轮次由用户决定。
3. **Step 2 · 多段混色与烘培光影**：用 `replace_blocks(gradient_mode="baked_ao"|"directional_light"|"vertical", gradient_jitter=0.28, mask=...)` 或 Rhai/Python 为墙面/屋顶/山石涂装 4~7 阶连续色带，**用 `quality="vanilla"` 检查色阶过渡与结构线是否清晰**。
4. **Step 3 · 画意植被、微雕与克制展示实体**：种下受光分层树冠、反重力草花垂藤与锁链/灯笼/按钮微雕，在视觉焦点按 `tag` 添置 `ouranix_spawn_display_entities`（按需附隐形展示框/盔甲架 `.mcfunction`）。
5. **Step 4 · 双模式验收、异步出片与交付**：
   - `quality="vanilla"` + `quality="cinematic"`（或 `transparent=true` 透明底立绘）终审；
   - 需视频时调 `capture_camera(preset="studio_timelapse"|"studio_orbit"|"studio_keyframe", async_job=true, phase_subtitles=true, time_of_day="sweep", width=1920, height=1080, fps=30, duration_sec=8.0)` 并轮询 `studio_status`；
   - `ouranix_resolve_world` → `ouranix_save_world` → 按需导出 `.zip` / `.litematic` / `.schem` / 3D 展厅 `.html` / `.glb` / 4K 图 / 60fps MP4。
