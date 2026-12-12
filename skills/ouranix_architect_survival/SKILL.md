---
name: ouranix_architect_survival
description: >-
  Ouranix Survival-Faithful Minecraft Java (1.20.1/1.21.1/1.21.11/26.3 + Litematica v7, default 1.21.11) architectural & world-building skill.
  Focuses on grounded structural support, survival buildability (BOM shulker ledgers, layer-by-layer HTML manuals, Litematica v7),
  0.6x1.8 interior walkability, airtightness audits, programmable Rhai geometry (`ouranix_eval_sculpt`), optional craft references for wall relief,
  East-Asian eave scaling, hillside grounding, CIELAB weathering (`exclude_gravity=true`), vanilla shader checks,
  and opt-in Display Entities / Custom Player Heads / AI-Paintable Resource Packs.
  Use for survival-ready, grounded, structurally verifiable MC architecture, cities, interiors, BOMs, blueprints, or schematics via Ouranix MCP
  (生存向建筑、可手撸建造、生存材料表、逐层建造说明书、写实结构、零漏风气密审计、按比例东亚飞檐、坡地接地、原版着色器验色、第一人称动线、Litematica投影、原存档写回).
---

# Ouranix Architect · Survival Edition — 生存可造 · 物理结构 · 边建边看指南

面向 **Ouranix MCP**（支持 **MC Java `1.20.1 / 1.21.1 / 1.21.11 / 26.3` + Litematica v6/v7，默认 `1.21.11`**，51 原生工具）的**生存写实向建筑与造景工作流**。

> 如需色彩渐变、浮空植被或主动使用展示实体，可切换姐妹技能 **`ouranix_architect_color`**。本技能侧重**生存可落地（配潜影盒 BOM + 逐层建造说明书 `.html` + Litematica v7）、`0.6×1.8` 室内可游览动线与严格按需特效边界**。

---

## 系统安全硬红线（MUST NOT）vs 自由艺术表达

> **铁板红线（必须严格遵守，绝不可违背）**：
> 1. **严禁未授权原地改存档**：未获用户明确要求，**禁止（MUST NOT）**调用 `ouranix_export_world(patch_world_dir=...)` 原地修改本地存档；获准后保持 `backup=true`。
> 2. **严禁未授权塞自定义头颅 / 自绘资源包 / 生存展示实体**：未获用户明确许可，**禁止（MUST NOT）**放置自定义 `player_head` / `player_wall_head`、调用 `ouranix_import_mod(action="paint_resource_pack"|"paint_block_texture")` 或在生存模式下调用 `ouranix_spawn_display_entities`。
> 3. **严禁模型自批 `appeal_audit`**：怀疑阻断误报时必须先自审 `>= 2` 张多角度渲染图，仅能提交 `inspect_region(mode="appeal_audit", action="request", ...)` 请求，**禁止（MUST NOT）**自批放行或伪造人类同意（必须由用户在 Studio 签发绑定 `world.revision` 的一次性 `approval_token`）。
> 4. **严禁臆造非法方块 ID**：**禁止（MUST NOT）**杜撰目标版本不存在的方块 ID 或非法方块状态（拿不准时调 `ouranix_list_mod_blocks` 核验）；物理底线为无孤立浮空砌体、无悬空重力块、无封闭屋顶针孔漏风与室内可达。
>
> **自由创作区（100% 归你发挥）**：除上述 4 条安全/协议铁板与物理可造底线外，用户意图最高优先；下文及参考手册中的所有立面进深、体量组合、偏转角、配色比例、评分卡与预设流程均属**可选工艺词典**——前沿模型可按题材自由发挥（如极简素面混凝土、正交礼制中轴或单层小屋），直接用 `ouranix_eval_sculpt` 手写几何，并可通过 `inspect_region(mode="audit_craft", physical_only=true)` 仅校验物理底线。

### 坐标系与楼梯 / 半砖朝向 3 行速查

- **坐标系**：`+X` = 东（East）、`-X` = 西（West）、`+Y` = 上（Up）、`+Z` = 南（South）、`-Z` = 北（North）；1 格 = 1 米。
- **楼梯**：`facing=<dir>` 指向**高半侧（背侧 / 爬升方向）**——朝南坡屋面背靠北脊写 `facing=north`；`half=top` 为**倒梯**（顶面齐平、底悬挑，用于飞檐/拱券/托座），`half=bottom`（默认）为正放。
- **半砖与贴面件**：半砖 `[type=top]` 贴格顶（放蜡烛/花盆/灯笼防悬空 `0.5` 格）、`[type=bottom]`（默认）贴格底、`[type=double]` 为整块；活板门 `[open=true]` / 门 / 梯子 / 墙火把 / 墙告示牌的 `facing` 指向**面向空气的一侧**（支撑墙在反方向）；树叶带 `[persistent=true]`。

---

## 核心工程要点与工具选型

0. **查阅真实参考与精确工具参数**：
   - 遇到历史流派、真实地标或陌生题材，如环境支持联网搜索，开工前查阅真实比例与实景资料往往比套经验数值更准。
   - 不确定参数时调 `ouranix_discover_tools(tool=..., kind|action=...)` 查看精简 schema 与示例；主体建筑写入建议携带 `part_id` 便于局部返修与部件视图隔离（写操作同时支持 `op_id` 幂等、`dry_run: true` 预演与 `expected_revision`）。

1. **原生 Ouranix 工具优先，自由组合构建路径**（完整参数路由见 [references/ouranix-mcp-playbook.md](./references/ouranix-mcp-playbook.md)）：
   - **原生工具优先原则**：建模、选块色卡（`palette_sheet`）、参考图叠图（`ref_compare`）、物理做旧（`masonry_coursing`/`weathering_causes`）、审图与导出**一律优先直接调用原生 Ouranix MCP 工具**（复杂自定义几何写 `ouranix_eval_sculpt` Rhai）；不要在本地手写 Python 重造轮子去搓体素/NBT/`.litematic`/叠图脚本。仅在超大规模程序化群落超出单次 Rhai 范围时，才将 [scripts/ouranix_canvas.py](./scripts/ouranix_canvas.py) 作为可选批处理备选。
   - **可编程几何（`ouranix_eval_sculpt`，Rhai）**：内置 `mirror_x/z/xz`、`radial_set`、`repeat_linear`、`bezier3`/`bezier_tube`、`polygon_fill`、`revolve`/`hollow_revolve`、`loft_y`、SDF（`sd_box/sphere/cylinder/torus/capsule`、`smin`/`smax`）、`surface_y`/`ground_down`，支持 `part_id`、`replace_part`、`auto_resolve=true` 与 `subvoxel_scale: 2|4`。不满意预制形态时直接用 Rhai 雕刻即可。
   - **可选参数化提速构件（`ouranix_build_structure` / 地形 / 曲线 / 旋转）**：
     - 地形与坡地接地：`survey_map(include_constraints=true)`、`sculpt_terrain` / `erode_terrain` / `terrain_brush` / `sky_island`，坡地可按需用 `site_grounding` 或手工做嵌土/退台/拱券底层/吊脚斜撑；
     - 大建筑与常见结构：`macro_massing` / `cga_facade` / `multi_wing_roof` / `urban_parcel_fabric`、`parametric_roof` / `parametric_vault`、`interior_structure(furnish=true, room_type|story_rooms=...)`、`build_rotated`、`sculpt_curve(loft_bounds=...)`、`tree` / `garden_rock` / `waterfall` / `garden_path` / `garden_bridge`、`scatter_forest`；
     - 中式飞檐参考比例：小体量（柱高 `4~6`、短跨 `<=14`）宜用 `0.5~1.5` 格薄檐（`double_rafter=false`）；中型（`15~26`）用 `1.5~2.5` 格单椽；宏伟大殿（`>=28`）可用五层重椽（`2.5~4` 格）。`east_asian_roof` / `chinese_column_grid` 与 `audit_chinese` 均作辅助工具，视觉比例优先；封闭漏缝可用 `resolve_world(auto_seal_roof=true, auto_seal_seams=true)` 局部补封。
   - **表层风化与共性参考**：生存向做旧优先用 `replace_blocks(exclude_gravity=true, masonry_coursing=true, weathering_causes=["all"])` 或 `gradient_mode="vertical"|"baked_ao"|"directional_light"|"macro_tripartite"`；需要跨范例参考结构共性时可选用 `ouranix_template(action="study_cluster"|"perturb_prompt")`，要求严格字面执行传 `perturb_prompt=false`。

2. **边建边看与原版着色器核色**：
   - 建议在地形定型、主骨架落地、立面屋顶细化等节点调 `ouranix_capture_camera`（显式传入 `cam` 与 `look_at`）看图纠偏，交替用 `quality="vanilla", time_of_day="day"`（核真色）与 `quality="cinematic"`（看光影氛围）。
   - 查室内与檐底可用 `clip_y`、`preset="interior_rooms"|"underside"` 及 `inspect_region(mode="audit_interior"|"audit_micro"|"audit_floating")`，并提示用户在 Studio 按 `F` 切 1.62m 第一人称漫步。无视觉纯文本模型可改用 `preset="ascii_views"` + `text_audit`。
   - **物理细节提示**：半砖上放蜡烛/花盆/灯笼时，半砖用 `[type=top]` 防悬空 `0.5` 格；树叶带 `persistent=true` 防自然凋落。

3. **审计门禁与人工申诉通道**：
   - 只需校验物理与生存底线时传 `inspect_region(mode="audit_craft", physical_only=true)`。
   - 若某条阻断项确属引擎误报，必须先自行渲染并核查 `>= 2` 张多角度视图（或 `turnaround` / `multiscale`），再调 `ouranix_inspect_region(mode="appeal_audit", action="request", evidence_views=[...], rationale=...)` 交由用户在 Studio 签发一次性 `approval_token` 明确放行；**禁止（MUST NOT）**模型自批或编造人口头同意，放行绑定当前 `world.revision`，后续改动即失效。

4. **版本兼容、模组预检与严格禁越权边界**：
   - 默认 `1.21.11`（支持 `1.20.1 / 1.21.1 / 1.21.11 / 26.3`），**禁止（MUST NOT）**臆造不存在的方块 ID；使用模组 `.jar` 前先 `list_mod_blocks` + `capture_camera(preset="render_block_states", tile_size=256)` 确认外观。
   - **三类扩展能力未获用户明确授权禁止（MUST NOT）启用**：
     - **展示实体（`ouranix_spawn_display_entities`）**：生存模式未获授权禁止调用，保持 100% 生存可放方块；获准后再按 `tag` 调用。
     - **自定义 3D 头颅（`set_block_entity` `player_head`）**：未获用户明确要求禁止放置；获准后自行绘制 `faces` + `hat_faces`（或外部 64×64 PNG / HeadDB 哈希），配合 `preview=true` 核验。
     - **AI 自绘资源包（`paint_resource_pack` / `paint_block_texture`）**：未获用户明确许可禁止调用（传 `filename=""` 可恢复纯原版 16×）。
   - **单 Agent 与停止规则**：默认单 Agent 顺序推进（多 Agent 协作按需再用 `claim_region`）；用户要求停止迭代或直接导出时立即结束修改并执行保存/导出。
   - **原存档写回安全**：未获用户明确要求**禁止（MUST NOT）**调用 `patch_world_dir` 原地写回真实存档；获准后保持 `backup=true`。

---

## 参考手册路由（按需查阅）

| 主题 | 适用情境 | 手册路径 |
| :--- | :--- | :--- |
| **空间布局与立面进深** | 需要地形落差参考、布局原型或立体进深做法时 | [references/depth-and-anti-flatness.md](./references/depth-and-anti-flatness.md) |
| **微型建筑精雕（`<= 28×28`）** | 查亚体素微件配方、高频方块朝向速查表与小尺度技巧时 | [references/micro-architecture-craft.md](./references/micro-architecture-craft.md) |
| **室内动线与自动审计** | 查 `0.6×1.8` 净空建议、`audit_interior` / `interior_rooms` / `underside` 用法时 | [references/interior-craft-and-audit.md](./references/interior-craft-and-audit.md) |
| **参考图还原工具链** | 用户提供单图或多视角参考图/视频帧时 | [references/reference-vision-protocol.md](./references/reference-vision-protocol.md) |
| **51 工具与版本对照** | 查 Rhai / Python / 原生工具选型与 4 个 MC 版本方块差异时 | [references/ouranix-mcp-playbook.md](./references/ouranix-mcp-playbook.md) |
| **风格色板与看图清单** | 查多版本原版色板搭配与常见验收视角时 | [references/palettes-and-taste-gate.md](./references/palettes-and-taste-gate.md) |
| **大型场景构图参考** | 规划主地标视廊、发光源控制与按需展示实体时 | [references/spectacle-and-signature-craft.md](./references/spectacle-and-signature-craft.md) |
| **Python OVOX 辅助库** | 用 Python 批量生成体块时直接 `import` | [scripts/ouranix_canvas.py](./scripts/ouranix_canvas.py) |

---

## 推荐 6 步生存建造流程

1. **Step 0 · 建世界与勘测**：创建独立 `world_id` 与目标 `mc_version`；改图先读 `survey_map` + `get_annotations`；参考图还原按需用 `analyze_ref` / `analyze_multiview`。
2. **Step 1 · 方案与色板规划**：确定地形高差、体量关系、生存可获取色板与核心镜头。
3. **Step 2 · 地形塑形与首图复核**：`sculpt_terrain` / `erode_terrain` / `eval_sculpt` 塑形后用 `query_surface` 读高程并拍图确认。
4. **Step 3 · 分段施工与按需人机拍板**：按「接地 → 主体骨架与屋顶 → 室内动线与软装 → 植被风化与告示牌/群系」分段推进，关键方案分叉点（除非用户要求全自动直出）可调用 `ouranix_design_choice` 推多稿供用户拍板。
5. **Step 4 · 物理底线与视觉终审**：`quality="vanilla"` 核真色 + `audit_craft(physical_only=true)` / `audit_interior` / `audit_micro` / `interior_rooms` / `underside` 清理物理硬伤。
6. **Step 5 · 解算、导出与按需拍片**：
   - `ouranix_resolve_world` → `ouranix_save_world` → 按需导出 `.zip` 存档 / Litematica v7 `.litematic` / `.schem` / 生存材料总账 BOM（潜影盒）/ 逐层建造说明书 `.html` / 3D 展厅 `.html` / 透明底立绘（`transparent=true`）/ 自动生长数据包 `.zip`；
   - 如需展示视频，调 `capture_camera(preset="studio_timelapse"|"studio_orbit"|"studio_keyframe", async_job=true, phase_subtitles=true, time_of_day="sweep", width=1920, height=1080, fps=30, duration_sec=8.0)` 并轮询 `preset="studio_status"` 至 `done`。
