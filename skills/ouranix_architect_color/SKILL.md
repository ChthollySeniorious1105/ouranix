---
name: ouranix_architect_color
description: >-
  Ouranix Creative & Color-Gradient Minecraft Java (1.20.1/1.21.1/1.21.11/26.3 + Litematica v7) architectural & voxel-painting skill.
  Solves CIELAB Hex color ramps from live vanilla/HD-RP/Mod textures across any block category (stone, terracotta, wool, concrete_powder, logs, copper),
  covers mask-protected `baked_ao` / `directional_light` / `macro_tripartite` painting, programmable Rhai geometry (`ouranix_eval_sculpt`),
  shaded foliage with vines/floating leaves, angled `block_display`/`text_display`/`item_display` accents, vanilla shader checks,
  and opt-in Custom Player Heads / AI-Paintable Resource Packs.
  Use for artistic, gradient-rich, fantasy, colorful, showcase, or display-entity-enhanced MC builds via Ouranix MCP
  (色彩流建筑、CIELAB色号渐变、大尺幅宏观绘画、烘培AO上色、混色渐变、艺术向造景、浮空植被、展示实体微雕、创意建筑).
---

# Ouranix Architect · Color Edition — 色彩流 · CIELAB 渐变 · 自由表现指南

面向 **Ouranix MCP**（支持 **MC Java `1.20.1 / 1.21.1 / 1.21.11 / 26.3` + Litematica v6/v7，默认 `1.21.11`**，51 原生工具）的**创意色彩流与自由表现向建筑技能**。

> 与偏重生存可造性的 **`ouranix_architect_survival`** 不同，本技能按实时图集的 CIELAB / Hex 明度与粗糙度跨材质混配原版、资源包与模组方块，支持多段渐变涂装、烘培 AO/光照上色、分层浮空植被与展示实体微雕。

---

## 系统安全硬红线（MUST NOT）vs 自由艺术表达

> **铁板红线（必须严格遵守，绝不可违背）**：
> 1. **严禁未授权原地改存档**：未获用户明确要求，**禁止（MUST NOT）**调用 `ouranix_export_world(patch_world_dir=...)` 原地修改本地存档；获准后保持 `backup=true`。
> 2. **严禁未授权塞自定义头颅或自绘资源包**：未获用户明确许可，**禁止（MUST NOT）**放置自定义 `player_head` / `player_wall_head` 或调用 `ouranix_import_mod(action="paint_resource_pack"|"paint_block_texture")`。
> 3. **严禁模型自批 `appeal_audit`**：故意设计的悬空艺术造型若被阻断误报，必须先自审 `>= 2` 张多视图渲染，仅能提交 `inspect_region(mode="appeal_audit", action="request", ...)` 请求，**禁止（MUST NOT）**自批放行或编造人口头同意（必须由用户在 Studio 签发一次性 `approval_token`）。
> 4. **严禁臆造非法方块 ID**：**禁止（MUST NOT）**杜撰目标 MC 版本中不存在的方块 ID 或不兼容方块状态（拿不准时调 `ouranix_list_mod_blocks` 核验）。
>
> **自由创作区（100% 归你发挥）**：除上述 4 条系统安全铁板外，用户意图最高优先；下文中的 60/30/10 预算、色相跨度与渐变模式均属**可选色彩工艺参考**——前沿模型可自由决定色彩节奏，并结合 `ouranix_eval_sculpt`（Rhai 曲线/旋转体/SDF）直接塑造异形艺术体量。

### 坐标系与楼梯 / 半砖朝向 3 行速查

- **坐标系**：`+X` = 东（East）、`-X` = 西（West）、`+Y` = 上（Up）、`+Z` = 南（South）、`-Z` = 北（North）；1 格 = 1 米。
- **楼梯**：`facing=<dir>` 指向**高半侧（背侧 / 爬升方向）**——朝南坡屋面背靠北脊写 `facing=north`；`half=top` 为**倒梯**（顶面齐平、底悬挑，用于飞檐/拱券/托座），`half=bottom`（默认）为正放。
- **半砖与贴面件**：半砖 `[type=top]` 贴格顶（放蜡烛/花盆/灯笼防悬空 `0.5` 格）、`[type=bottom]`（默认）贴格底、`[type=double]` 为整块；活板门 `[open=true]` / 门 / 梯子 / 墙火把 / 墙告示牌的 `facing` 指向**面向空气的一侧**（支撑墙在反方向）；树叶带 `[persistent=true]`。

---

## 核心创作技法与工具选型

0. **真实色彩参考与工具参数查询**：
   - 遇到特定艺术流派、建筑题材或配色意象，如环境支持联网搜索，动工前查阅实景与色彩参考往往能快速锁定氛围。
   - 不确定参数先调 `ouranix_discover_tools(tool=..., kind|action=...)`；主体部位写入建议传 `part_id` 方便后续局部重绘与隔离（写工具支持 `op_id` / `dry_run: true` / `expected_revision`）。

1. **跨材质 CIELAB 选块与明度层级**：
   - 按视觉 Hex、明度阶梯（暗→中→亮）和冷暖方向自由跨类别混用 `terracotta` / `mud_bricks` / `tuff` / `calcite` / `wool` / `concrete_powder` / `oxidized_copper` / `prismarine` / `stripped_*_log` / `amethyst` / `pale_oak` 等方块。
   - **常用 60/30/10 配色思路（按题材可调）**：`60%` 低饱和渐变主面（邻近色相偏移、拉开明度纵深）+ `30%` 干净结构骨架（用 `mask.exclude_blocks` 避免被渐变覆盖）+ `<= 10%` 窗光/灯笼/焦点的亮色点缀。
   - **原生 CIELAB 求解器**：调 `ouranix_replace_blocks(solve_palette_only=true, gradient_stops=[...], gradient_steps=6, exclude_gravity=false, max_roughness=0.26, face="side")` 读取当前实时图集（含 HD 资源包与模组）解算连续色带，详见 [references/color-gradient-atlas.md](./references/color-gradient-atlas.md)。

2. **分部位遮罩羽化与烘培光影**：
   - 用 `ouranix_replace_blocks(bounds=[...], gradient_stops=[...], gradient_steps=6, gradient_mode="baked_ao"|"directional_light"|"vertical"|"macro_tripartite", only_exposed=true, gradient_jitter=0.28, mask={include_blocks:[...], exclude_blocks:[...]})` 为屋面、墙面、崖壁分别涂装并保护结构线。
   - `vertical` / `radial` 传 `gradient_jitter ≈ 0.26~0.38` 可有效柔化水平接缝；大面用 `baked_ao` / `directional_light` 压暗檐底与阴角、提亮阳坡。
   - 上色后用 `capture_camera(quality="vanilla", time_of_day="day")` 核查无滤镜原版色阶，再拍 `quality="cinematic"` 审光影。

3. **画意分层植被与微雕**（详见 [references/creative-foliage-and-entities.md](./references/creative-foliage-and-entities.md)）：
   - 树冠按同色系底暗→中调→亮顶分层（树叶带 `persistent=true`），外缘适当镂空并可点缀 1~2 格飘落叶簇与垂吊 `vine`、`cave_vines[berries=true]`、`weeping_vines`、`spore_blossom`、锁链吊灯和按钮纹理。

4. **展示实体与按需扩展开关**：
   - **展示实体（`ouranix_spawn_display_entities`）**：创意/色彩向可按需用于原版方块难以表达的斜撑、宝顶、拱饰、悬挂器物与匾额；保持扎实比例（如 `block_display` 截面 `>= 0.25` 格观感通常比极细针棍自然），按语义 `tag` 分组便于清理重做，必要时附隐形展示框/盔甲架 `.mcfunction`。
   - **自定义 3D 头颅（未授权禁止）**：未获用户明确要求头颅装饰时，**禁止（MUST NOT）**放置 `player_head` / `player_wall_head`；获准后自行绘制底壳 `faces` + 立体浮雕外层 `hat_faces`（或导入外部 64×64 PNG / HeadDB 哈希），配 `preview=true` 验质。
   - **AI 自绘材质包（未授权禁止）**：未获用户明确许可“自绘材质包/方块贴图”时，**禁止（MUST NOT）**调用 `ouranix_import_mod(action="paint_resource_pack"|"paint_block_texture")`（传 `filename=""` 可恢复原版 16×）。

5. **原生工具优先、可编程几何与工程注意事项**：
   - **原生工具优先**：选块（`capture_camera(preset="palette_sheet")`）、参考图叠图（`preset="ref_compare"`）、渐变/物理做旧（`replace_blocks`）、自定义曲面/螺旋尖塔/旋转穹顶与 SDF 融合**一律优先调用原生 Ouranix MCP 工具与 `ouranix_eval_sculpt`（Rhai，内置 `mirror_x/z/xz`、`radial_set`、`bezier3`/`bezier_tube`、`polygon_fill`、`revolve`/`hollow_revolve`、`loft_y`、`sd_*`、`smin`/`smax`，支持 `part_id`、`auto_resolve=true` 与 `subvoxel_scale: 2|4`）**，不要手写本地 Python 脚本重造体素/导出器/叠图工具；也可搭配 `macro_massing` / `parametric_roof` / `parametric_vault` / `build_rotated` / `sculpt_curve`，仅超大规模批处理时再选用 `OuranixCanvas`。
   - **物理与验收**：半砖上放蜡烛/花盆/灯笼时用 `[type=top]` 防悬空 `0.5` 格；模组块先 `list_mod_blocks` + `render_block_states` 预览；只看物理安全门禁传 `inspect_region(mode="audit_craft", physical_only=true)`。若故意设计的悬空艺术造型被阻断误报，必须先自审 `>= 2` 张多视图渲染，仅能调 `inspect_region(mode="appeal_audit", action="request", evidence_views=[...], rationale=...)` 交由用户在 Studio 签发 `approval_token` 放行，**禁止（MUST NOT）**模型自批。
   - **中式飞檐参考比例**：小体量（短跨 `<=14`）`0.5~1.5` 格薄檐（`double_rafter=false`），中型（`15~26`）`1.5~2.5` 格单椽，大殿（`>=28`）`2.5~4` 格五层重椽；屋面大瓦保持同窑口层次，CIELAB 渐变多用于墙体/台基/山石。
   - **版本、存档与停止规则**：支持 `1.20.1 / 1.21.1 / 1.21.11 / 26.3`（默认 `1.21.11`），**禁止（MUST NOT）**臆造不存在的方块 ID，未获明确要求**禁止**调用 `patch_world_dir` 原地改写存档；用户要求停止或直接导出时立即保存并导出。

---

## 参考手册路由（按需查阅）

| 主题 | 适用情境 | 手册路径 |
| :--- | :--- | :--- |
| **色号渐变与烘培光影图谱** | 查多段跨材质渐变色带、Rhai 噪声羽化范式与烘培 AO 做法时 | [references/color-gradient-atlas.md](./references/color-gradient-atlas.md) |
| **分层植被与展示实体参考** | 查分层树冠、垂藤浮叶、展示实体与隐形展示框/盔甲架语法时 | [references/creative-foliage-and-entities.md](./references/creative-foliage-and-entities.md) |
| **空间布局与立面进深** | 查地貌高差、立体进深分层与屋顶形态参考时 | [references/depth-and-anti-flatness.md](./references/depth-and-anti-flatness.md) |
| **51 工具与版本对照** | 查 Rhai / Python / 原生工具参数与版本方块差异时 | [references/ouranix-mcp-playbook.md](./references/ouranix-mcp-playbook.md) |
| **参考图校核指南** | 用户提供参考图/概念画复刻时 | [references/reference-vision-protocol.md](./references/reference-vision-protocol.md) |
| **大型场景构图参考** | 查主焦点、视廊净宽、发光源占比与展示实体提示时 | [references/spectacle-and-signature-craft.md](./references/spectacle-and-signature-craft.md) |
| **Python OVOX 辅助库** | 编写高精度色阶渐变与程序化脚本时 | [scripts/ouranix_canvas.py](./scripts/ouranix_canvas.py) |

---

## 推荐 5 步色彩创作流程

1. **Step 0 · 色板与构图规划**：新建 `world_id`，确定主色相、明度跨度与体块构图。
2. **Step 1 · 骨架体量与按需拍板**：用 `eval_sculpt` / `parametric_roof` / `parametric_vault` / `build_rotated` / `sculpt_curve` / `OuranixCanvas` 搭出骨架，拍 `quality="vanilla"` 验剪影；除非用户要求全自动直出，在关键轮廓与配色分叉点可用 `ouranix_design_choice` 让用户选稿后再精修。
3. **Step 2 · 渐变涂装与烘培光影**：用 `replace_blocks(gradient_mode="baked_ao"|"directional_light"|"vertical", gradient_jitter=0.28, mask=...)` 或 Rhai/Python 涂装连续色带，先拍 `quality="vanilla"` 查色阶过渡。
4. **Step 3 · 画意植被、微雕与展示实体**：布置分层树冠、垂藤草花、锁链灯笼与按 `tag` 分组的展示实体。
5. **Step 4 · 验收、按需拍片与交付**：`quality="vanilla"` + `quality="cinematic"`（或 `transparent=true`）复核 → `ouranix_resolve_world` → `ouranix_save_world` → 按需导出 `.zip` / `.litematic` / `.schem` / 3D 展厅 `.html` / `.glb` / 展示视频。
