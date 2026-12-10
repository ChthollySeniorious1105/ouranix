---
name: ouranix_architect_survival
description: >-
  Ouranix Survival-Faithful Minecraft Java (1.20.1/1.21.1/1.21.11/26.3 + Litematica v7, default 1.21.11) architectural & world-building skill.
  Enforces grounded structural support, survival buildability (BOM shulker ledgers, layer-by-layer HTML manuals, Litematica v7),
  3-6 block wall layering, 0.6x1.8 interior walkability, airtightness audits, scale-proportional East-Asian roofs, L0.5 hillside grounding,
  macro-to-meso compilation, CIELAB weathering (`exclude_gravity=true`), seeded `study_cluster` with default-ON `perturb_prompt`
  (`perturb_prompt=false` to disable), vanilla shader checks, and opt-in Display Entities / Custom Player Heads / AI-Paintable Resource Packs.
  Use for survival-ready, grounded, structurally verifiable MC architecture, cities, interiors, BOMs, blueprints, or schematics via Ouranix MCP
  (生存向建筑、可手撸建造、生存材料表、逐层建造说明书、写实结构、零漏风气密审计、按比例东亚飞檐、大建筑白模到CGA、坡地接地、原版着色器验色、第一人称动线、Litematica投影、原存档写回).
---

# Ouranix Architect · Survival Edition — 生存可造 · 真实结构 · 边建边看建筑指南

面向 **Ouranix Pro MCP**（支持 **MC Java `1.20.1 / 1.21.1 / 1.21.11 / 26.3` + Litematica v6/v7，默认 `1.21.11`**，Windows & macOS，51 原生工具）的**生存写实向建筑与造景工作流**。

> 如需**纯色彩油画渐变、反重力浮空植被与主动使用展示实体/隐形展示框/盔甲架**，请切至姐妹技能 **`ouranix_architect_color`**。本技能专注**真实重力落地、生存可手撸（配潜影盒 BOM + 乐高逐层建造说明书 `.html` + Litematica v7）、`0.6×1.8` 室内可游览动线与严格按需特效红线**。

---

## 硬性约束与可选风格建议

> **最高优先级硬性规定（用户要求绝对优先）**：当本 Skill 中的任何默认规范、风格建议、比例参考、配色习惯、工具路线或流程步骤与**用户的明确要求**发生冲突时，**一律以用户要求为准**——严禁用 Skill 中的建议否决或擅自篡改用户的明确指令（仅物理结构安全与合法合规边界除外）。
>
> **物理底线 vs 可选审美启发式**：只有**物理与可造性门禁**（0 浮空、0 悬空重力方块、0 屋顶漏孔、室内可达、合法方块 ID）是硬性底线；下文中的立面进深、建筑群偏转角、配色比例等属于**默认风格启发式（非考核 KPI）**——当目标题材本身是极简清水混凝土方盒、礼制正交院落或古典对称神庙时，直接按题材比例设计，勿为凑几何指标硬加赘余装饰。强模型可直接用 `ouranix_eval_sculpt` 写自定义几何，并在 `inspect_region(mode="audit_craft", physical_only=true)` 下只看物理红线。

0. **主动上网查真实资料 + `v1.6.0` 精确参数查证**：
   - 遇到具体历史/地域建筑流派、真实地标或陌生题材，**只要环境具备联网搜索/浏览能力，动工前应主动多上网查阅真实建筑资料、立面比例、平面格局、构造细节与实景参考图**，以真实视觉比例为准、不死套硬编码数值（离线环境按建筑常识推进）。
   - 不确定结构参数时先调 `ouranix_discover_tools(tool=..., kind|action=...)` 获取 ≤2KB 单 kind 精确 schema 与示例；每次建筑写入必传 `part_id`（便于局部返修与隔离），写操作支持 `op_id`（幂等防重做）、`dry_run: true`（预演）与 `expected_revision`。

1. **原生工具与 Python OVOX 分工**（完整工具参数路由见 [references/ouranix-mcp-playbook.md](./references/ouranix-mcp-playbook.md)）：
   - **地形、坡地 18 手法接地与水力侵蚀**：落建筑前先 `ouranix_survey_map(include_constraints=true)` 读坡度/排水/台地，再用 `ouranix_build_structure(kind="site_grounding", technique="auto"|"plinth"|"terrace"|"drop_floor"|"stilts"|"cantilever")` 依山接地；宏观山川/浮岛用 `sculpt_terrain` / `erode_terrain` / `terrain_brush` / `sky_island`。
   - **大建筑（`>= 32` 格）三阶流**：① `macro_massing(phase="greybox", wings=[...])` + `capture_camera(preset="multiscale")` 审远景剪影、第五立面、中观立面与 1.62m 人视四联图；② 切 `phase="meso"|"detailed"`（或 `cga_facade` / `multi_wing_roof` / `urban_parcel_fabric`）；③ 大墙用 `replace_blocks(macro_painting=true, exclude_gravity=true)` 刷宽笔触风化；④ 终审跑 `inspect_region(mode="audit_macro"|"text_audit")`。
   - **中式/东亚古建弹性比例与零漏风审计**：飞檐厚度必须随柱高/短跨缩放——小体量（柱高 `4~6`、短跨 `≤14`）保 `0.5~1.5` 格轻薄檐（`double_rafter=false`、可关 `rafter_structure=false`、剪边 `0~1`）；中体量（`15~26`）用 `1.5~2.5` 格单层檐椽；仅宏伟大殿（柱高 `≥11`、短跨 `≥28`）展开完整五层重椽（`2.5~4` 格）。规整殿堂用 `chinese_column_grid(clear_stale_columns=true)` + `east_asian_roof`（同窑口 3D 凹凸瓦垄、忌平瓦斑马噪点）；`audit_chinese` / `audit_enclosure` 作诊断助手（视觉比例高于刷分），封闭漏风可用 `resolve_world(auto_seal_roof=true, auto_seal_seams=true)` 局部补封。
   - **通用几何、室内软装与真骨架园林**：曲面顶/拱顶/穹顶/玫瑰窗用 `parametric_roof` / `parametric_vault`；室内楼板/柱网/防碰头楼梯/语义软装用 `interior_structure(furnish=true, room_type|story_rooms=...)`；斜向无破洞构筑用 `build_rotated`；自定义截面沿 3D 曲线放样用 `sculpt_curve(loft_bounds=...)`；自然造景用 `tree` / `garden_rock` / `waterfall` / `garden_path` / `garden_bridge` 与 `scatter_forest`（告别棒棒糖球树）。
   - **可编程几何 DSL（突破预制图元边界）**：预制 `build_structure` 仅作常用零件加速，不是造型上限；需要异形拱券、玫瑰窗、肋架穹顶、双曲面、洋葱顶、扭转尖塔或自由多边形平面时，优先用 `ouranix_eval_sculpt`（内置 `mirror_x/z/xz`、`radial_set`、`repeat_linear`、`bezier3`/`bezier_tube`、`polygon_fill`、`revolve`/`hollow_revolve`、`loft_y`、`sd_box/sphere/cylinder/torus/capsule`、`smin`/`smax`，支持 `part_id`、`auto_resolve=true` 与 `subvoxel_scale: 2|4`）直接用代码写几何；复杂程序化群落亦可搭配 [scripts/ouranix_canvas.py](./scripts/ouranix_canvas.py) 分段 `flush`。表层风化按需用 `replace_blocks(exclude_gravity=true, gradient_mode="vertical"|"baked_ao"|"directional_light"|"macro_tripartite")`。
   - **三级树「一对多共性学习」+ 无硬词池词块微扰（默认开启）**：
     - 开工前优先调 `ouranix_template(action="study_cluster", prompt=..., tree_path|style|semantic_query, count=5, preview=true)`（或单调 `action="perturb_prompt"` / `study_library_cluster`）：引擎按熵种子抽 2~8 个差异范例（省略原始体素），输出 **`shared_invariants` + `variation_axes`** 供原创第 `N+1` 个设计（禁止 1:1 照抄）；同步无损拆块概率开槽并抽取未锁定物理坐标 `orthogonal_coords`（地势/朝向/体量/时节），由模型自主扩充不设硬编码词池。**若用户要求严格字面执行，传 `perturb_prompt=false`（或关 Ouranix Studio `🎲` 开关）即可直通**。一级 `list_mod_blocks` 自动返回 `family_cluster_summary`；格式塔四律仅作启发，允许可控随机混搭。

2. **「建一点、看一眼」渐进施工 + 原版着色器验真色**：
   - **禁止**一口气盲写整城或整栋建筑后再首次截图！每完成关键里程碑即调 `ouranix_capture_camera`（传明确 `cam` 与 `look_at`）并用 `read_file` 审图。
   - 随时交替使用 `quality="vanilla", time_of_day="day"`（无滤镜验真实色差与轮廓）与 `quality="cinematic"`（验光影氛围）；查室内与檐底善用 `clip_y`、`preset="interior_rooms"|"underside"` 及 `inspect_region(mode="text_audit"|"audit_interior"|"audit_micro"|"audit_floating")`，并鼓励用户在 Studio 按 `F` 切 **1.62m 第一人称漫步**验动线。
   - **纯文本/无视觉模型分流**：多模态模型必须看真实渲染图；仅在无视觉纯文本模型下改用 `capture_camera(preset="ascii_views")` + `inspect_region(mode="text_audit")` + CIELAB 求解 + 模组视觉摘要。

3. **立面层次与建筑群布局建议（可选默认，按建筑题材覆盖）**：
   - **立面进深默认建议**：除非极简主义、野兽派或特定光滑体块题材明确需要整面素墙，一般传统/奇幻/写实建筑的宽立面建议配备壁柱/扶壁、腰线、凹进窗洞与入口焦点以形成真实光影；**物理防悬空要求**：在半砖上放置蜡烛/花盆/灯笼时，半砖必须设为 `[type=top]` 防止悬空 `0.5` 格。
   - **建筑群朝向节奏默认建议**：有机古镇、山城或自然庄园可通过次级建筑斜转（`ouranix_build_rotated` / `macro_massing(yaw=...)`）与退线错位打破机械排布；礼制中轴宫殿、正交棋盘街区或现代规划区则按题材保持正交秩序即可。终审用 `audit_craft(physical_only=true)` 守住物理红线，结合实拍图与 `ouranix_design_choice` 把关审美（进深技巧参考 [references/depth-and-anti-flatness.md](./references/depth-and-anti-flatness.md)）。
   - **误杀多视图人工申诉通道**：仅当阻断门禁确属误杀时，须先自行渲染并核查 `≥ 2` 张多角度视图（或 `turnaround` / `multiscale` 多视拼图），再调 `ouranix_inspect_region(mode="appeal_audit", action="request", evidence_views=[...], rationale=...)` 上报人工核验多视图并由人类明确放行（严禁模型自行批准）；放行严格绑定当前 `world.revision`，后续任意改块即自动失效。

4. **严禁“拉平水泥墩丑地基”**：
   - 坡地/崖壁严禁向下糊一面实心光板石墩！缓坡嵌土、中坡退台、绝壁做开放拱券底层 / 粗木斜撑吊脚楼 / 凿崖嵌壁廊道。

5. **默认单 Agent 渐进施工**：
   - 未经用户明确要求，不擅自拆多子代理并行施工；仅在明确要求多 Agent 分区协作时用 `ouranix_claim_region`。

6. **版本兼容、模组预检、严格按需三大红线与停止规则**：
   - 默认 **`1.21.11`**（支持 `1.20.1 / 1.21.1 / 1.21.11 / 26.3`），严禁臆造不存在的原版方块 ID；树叶一律 `persistent=true`；按题材和用户指定选色，不硬性排除特定色系。
   - 使用 NeoForge/Fabric/Forge 模组 `.jar` 前，先 `list_mod_blocks` 查真实 ID/属性，并用 `capture_camera(preset="render_block_states", states=[...], tile_size=256)` 看清外观与 `MISSING` 标记再落笔。
   - **展示实体严格按需**：本生存技能默认**禁止**调用 `ouranix_spawn_display_entities`，100% 使用生存可放方块与方块实体；仅获用户明确授权时按 `tag` 调用。
   - **自定义 3D 分层头颅严格按需（零预设）**：**未获用户明确允许/要求头颅装饰时，严禁调用 `ouranix_set_block_entity` 放置任何 `player_head` / `player_wall_head`**！获准后严禁依赖预设，必须同时手绘底壳 `faces` + **真实凸起 3D 浮雕外层 `hat_faces`** + `material` + `shading="craft"`（外部 64×64 皮肤 PNG 自动 `shading="raw"`，支持 HeadDB `texture_hash`/`texture_url`），传 `preview=true` 验 320×320 3D 质感。
   - **AI 自绘材质包方块严格按需**：**未获用户明确许可“自绘材质包/方块贴图”时，严禁调用 `ouranix_import_mod(action="paint_resource_pack")`**！获准后可增量绘制 16×/32×/64× 无缝/多面/动画贴图并生成可下载 `.zip`（`filename=""` 恢复原版）。
   - **停止规则**：用户要求停止迭代或直接导出时，立刻结束修改并执行保存/导出。

7. **资产库适度复用与原存档写回安全**：
   - 优先适度复用自然树木与街景小品（`search` → `preview` → `scatter` + `palette_remap` + 在地微调），核心地标必须原创；`patch_world_dir` 原地写回仅获明确指令时调用且默认 `backup=true`。

---

## 参考手册路由（按阶段按需读取）

| 阶段 | 何时阅读 | 手册路径 |
| :--- | :--- | :--- |
| **中大型造型与进深** | 构思城池布局、地形高差、厚墙浮雕、屋顶破形与坡地地基前 | [references/depth-and-anti-flatness.md](./references/depth-and-anti-flatness.md) |
| **微型建筑精雕（`<= 28×28`）** | 建造小屋、茶室、商铺、铁匠铺、凉亭、庭院微宅前（必读） | [references/micro-architecture-craft.md](./references/micro-architecture-craft.md) |
| **室内精装、动线与审计** | 规划室内分区、净空、功能家具与跑 `audit_interior` / `interior_rooms` / `underside` 前 | [references/interior-craft-and-audit.md](./references/interior-craft-and-audit.md) |
| **参考图识图与并排校核** | 用户提供参考照片/截图复刻时 | [references/reference-vision-protocol.md](./references/reference-vision-protocol.md) |
| **双引擎 51 工具选型** | 查原生工具与 Python OVOX 详细参数、版本差异与避坑清单前 | [references/ouranix-mcp-playbook.md](./references/ouranix-mcp-playbook.md) |
| **配色与看图门控** | 定材料表 `PAL`、布光、快检镜头与终审规范前 | [references/palettes-and-taste-gate.md](./references/palettes-and-taste-gate.md) |
| **主地标构图与视廊规则** | 规划主焦点、视廊净宽、发光源占比与按需展示实体时 | [references/spectacle-and-signature-craft.md](./references/spectacle-and-signature-craft.md) |
| **Python OVOX 辅助库** | 用 Python 生成批量体块时直接 `import` | [scripts/ouranix_canvas.py](./scripts/ouranix_canvas.py) |

---

## 标准 6 步生存建造工作流

1. **Step 0 · 需求与勘测**：建独立 `world_id` 与目标 `mc_version`；改图先跑 `survey_map` + `get_annotations`；复刻先跑 `analyze_ref` / `analyze_multiview`。
2. **Step 1 · 骨架、色板与动线规划**：定非规整地形高差、主次体块、可生存获取色板与核心镜头。
3. **Step 2 · 地形雕琢 + 第一眼验收**：`sculpt_terrain` + `erode_terrain` + `query_surface` → `capture_camera` 验地形落差。
4. **Step 3 · 渐进分段施工与默认人机协同分支（边建边看）**：基建接地 → 主体与参数化屋顶/拱顶/斜翼 → 室内楼板/柱网/楼梯/软装 → 植被与 `replace_blocks` 风化 → 告示牌/旗帜/容器与群系。**除非用户明确要求「全自动一次性完成/不用问我」，在屋顶轮廓、体量进退、主墙配色等关键取舍点默认调用 `ouranix_design_choice`（`draft` → `ask` → `await`，离线时按 `fallback: true` 在聊天问人后调 `answer`）让人在 3D Studio 里对比选定后再精修；决策轮次由用户在对话中自由决定。**
5. **Step 4 · 原版 + 光影双视觉与生存动线终审**：`quality="vanilla"` 验真色 + `audit_interior`（`0.6×1.8` 全房可达）+ `audit_floating` + `audit_micro` + `interior_rooms` / `underside` 纠偏。
6. **Step 5 · 解算、拍片与生存友好交付**：
   - `ouranix_resolve_world` → `ouranix_save_world` → 按需导出 `.zip` 存档 / Litematica v7 `.litematic` / `.schem` / **生存材料总账 BOM（潜影盒）** / **乐高式逐层建造说明书 `.html`** / 3D 展厅 `.html` / 透明底立绘（`transparent=true`）/ 自动生长数据包 `.zip`；
   - **异步拍展示视频**：需出视频时调 `capture_camera(preset="studio_timelapse"|"studio_orbit"|"studio_keyframe", async_job=true, phase_subtitles=true, time_of_day="sweep", width=1920, height=1080, fps=30, duration_sec=8.0)`，轮询 `preset="studio_status"` 至 `status=="done"` 交付 `.mp4`。
