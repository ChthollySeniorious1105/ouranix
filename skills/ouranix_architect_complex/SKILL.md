---
name: ouranix_architect_complex
description: >-
  Ouranix Building-Complex & Urban-District Skill for Minecraft Java (1.20.1/1.21.1/1.21.11/26.3 + Litematica v7, default 1.21.11).
  Covers multi-building masterplanning (palaces & courtyards, medieval castle-towns, Victorian/Steampunk canal & industrial quarters,
  Jiangnan water-towns & mountain temples, terraced hillside citadels, campuses/abbeys, and Cyberpunk vertical megablocks).
  Provides figure-ground ratios, 3-tier massing, street cross-sections, district palette cohesion, programmable Rhai (`ouranix_eval_sculpt`)
  and Python (`OuranixCanvas`) batch workflows, mod-block preview/resolve checks, grouped streetscape vignettes, and 1.62m street-level visual review.
  Use for towns, cities, quarters, compounds, palaces, campuses, fortresses, ports, industrial districts, or multi-building clusters via Ouranix MCP
  (建筑群、城镇、城邦、街区、宫殿群、城堡城镇、教堂院落、维多利亚街区、蒸汽工业区、江南水乡、山寺群、悬崖堡垒、校园院落、科幻巨构群、街道断面、模块化配楼、多建筑协同、城市规划).
---

# Ouranix Architect · Complex & District Edition — 建筑群总体规划与街景质感指南

面向 **Ouranix MCP**（支持 **MC Java `1.20.1 / 1.21.1 / 1.21.11 / 26.3` + Litematica v6/v7，默认 `1.21.11`**，51 原生工具 + Rhai `ouranix_eval_sculpt` + Python `OuranixCanvas`）的**多建筑群、城邦、街区、院落、工业区与复合地标群工作流**。

> 建筑群的观感往往不只取决于单体地标，更取决于**图底疏密、街道断面、体量层次与次级配楼完成度**。本技能整理建筑群规划参考、街景组合与常见工程排坑要点。

---

## 系统安全硬红线（MUST NOT）vs 自由规划表达

> **铁板红线（必须严格遵守，绝不可违背）**：
> 1. **严禁未授权原地改存档**：未获用户明确要求，**禁止（MUST NOT）**调用 `ouranix_export_world(patch_world_dir=...)` 原地修改本地存档；获准后保持 `backup=true`。
> 2. **严禁未授权塞自定义头颅 / 自绘资源包 / 生存展示实体**：未获用户明确许可，**禁止（MUST NOT）**放置自定义 `player_head` / `player_wall_head`、调用 `ouranix_import_mod(action="paint_resource_pack"|"paint_block_texture")` 或在生存建筑群中调用 `ouranix_spawn_display_entities`。
> 3. **严禁模型自批 `appeal_audit`**：怀疑阻断项误报时必须先自核 `>= 2` 张多角度截图，仅能提交 `inspect_region(mode="appeal_audit", action="request", ...)` 请求，**禁止（MUST NOT）**自批放行或伪造人类同意（必须由用户在 Studio 签发一次性 `approval_token`）。
> 4. **严禁臆造非法方块 ID**：**禁止（MUST NOT）**杜撰目标 MC 版本不存在的方块 ID 或不兼容状态（模组块使用前先 `list_mod_blocks` + `render_block_states` 核验）。
>
> **自由创作区（100% 归你发挥）**：除上述 4 条系统安全铁板与物理可造底线外，用户意图最高优先；预制 `build_structure` / `macro_massing` / `urban_parcel_fabric` 可用于快速铺底，但核心地标、异形结构与自定义街区同样适合直接用 `ouranix_eval_sculpt`（Rhai 镜像/曲线/旋转体/SDF）或 Python `OuranixCanvas` 自由编写；验收时可传 `inspect_region(mode="audit_craft", physical_only=true)` 只校验物理底线，无需为凑比例数字扭曲设计。

### 坐标系与楼梯 / 半砖朝向 3 行速查

- **坐标系**：`+X` = 东（East）、`-X` = 西（West）、`+Y` = 上（Up）、`+Z` = 南（South）、`-Z` = 北（North）；1 格 = 1 米。
- **楼梯**：`facing=<dir>` 指向**高半侧（背侧 / 爬升方向）**——朝南坡屋面背靠北脊写 `facing=north`；`half=top` 为**倒梯**（顶面齐平、底悬挑，用于飞檐/拱券/托座），`half=bottom`（默认）为正放。
- **半砖与贴面件**：半砖 `[type=top]` 贴格顶（放蜡烛/花盆/灯笼防悬空 `0.5` 格）、`[type=bottom]`（默认）贴格底、`[type=double]` 为整块；活板门 `[open=true]` / 门 / 梯子 / 墙火把 / 墙告示牌的 `facing` 指向**面向空气的一侧**（支撑墙在反方向）；树叶带 `[persistent=true]`。

---

## 规划与工程要点

0. **原生工具优先、真实案例调研与工具参数查询**：
   - **原生工具优先**：规划、选块色卡（`palette_sheet`）、参考图叠图（`ref_compare`）、1.62m 游线审图（`walkthrough_3pt`）、物理做旧（`masonry_coursing`/`weathering_causes`）、建模与导出**一律优先调用原生 Ouranix MCP 工具与 `ouranix_eval_sculpt`（Rhai）**，不要用本地 Python 重造体素/NBT/`.litematic`/叠图轮子；仅当超大规模城邦多阶段批处理超出单次 Rhai 表达范围时，再选用 `OuranixCanvas → ouranix_apply_voxel_bin`。
   - 规划古镇、宫殿群、中世纪城镇、维多利亚街区、校园或特定地域建筑群时，如环境支持联网搜索，开工前查阅对应实景平面与街巷照片往往最准确。
   - 不确定参数时先调 `ouranix_discover_tools(tool=..., kind|action=...)`；核心建筑、桥梁与配楼组建议携带清晰 `part_id` 方便隔离与局部替换（写操作支持 `op_id` / `dry_run: true` / `expected_revision`）。

1. **图底密度参考（按题材弹性取舍）**：
   - 密集城镇与街区常见让建筑、围合庭院、水系与绿地占全区约 **`55% ~ 75%`**，开阔硬地广场可按需用喷泉、钟塔、花坛、集市棚等锚点切分尺度（若题材本身是礼制广场、检阅场、停机坪或开阔水面，直接按真实比例留白）。
   - 路面区分车行道、人行道、台阶与河岸材质，通常比整片单色铺装更有质感。

2. **体量层次与配楼完成度**：
   - 复合街区常按 **Hero 核心地标 / Secondary 次级锚点 / Infill 肌理配楼** 拉开高度与细度层次（若是等高联排町家或对称院落则按实际比例走）。
   - 背景配楼可写成带勒脚、窗框、挑檐、屋顶小品与脊高/退线变化的模块化套件（Python `OuranixCanvas`、Rhai 或 `cga_facade` 均可），避免背景沦为纯平单色方盒。

3. **街道断面、地形高差与统一色板**：
   - 主街常见由下沉车道、路缘、人行道、路灯节奏组成；山地街区可利用多级台地配合挡土墙、石阶与拱桥衔接（平原水乡按地貌保持平缓即可）。
   - 开工前为全区定一套母色板 `PAL`（如 60/30/10 主墙/骨架/点缀），配楼在邻近色温带内做微调（彩色港镇、赛博霓虹等按题材自由展开）。

4. **朝向变化与轨道载具建议**：
   - 非对称/有机街区可借水系折转、`macro_massing(yaw=...)`、`urban_parcel_fabric` 或 `build_rotated` 制造错落朝向；礼制中轴或现代正交规划区按题材保持正交秩序即可。
   - 有轨电车、火车、马车、船只等带窗与机械细节的载具，沿正交轨道/航道轴线精建通常比手砌 45° 锯齿更精致（如需斜置，可先正交建好再经 `build_rotated` 旋转并近拍确认）。

5. **街景小品成组布置**：
   - 街景装饰推荐按 `3~7` 格成组贴靠路缘、墙脚或码头落位（如布棚货摊、砌体花池、灯柱、码头吊机与货垛、车站长椅），比在路中央散放孤立单块更有生活感。

6. **模组方块工程检查（Mod-Block Safety）**：
   - 使用 Create / Yuushya / Macaw 等模组时，三步实用检查能避免大部分贴图与连接问题：
     1. 墙体/地面优先从 `list_mod_blocks(shape="full_cube")` 挑选实心块，`solve_gradient` / `replace_blocks` 刷大墙传 `full_cubes_only=true` 防误选家具小件；
     2. 大面积使用前调 `capture_camera(preset="render_block_states", states=[...], tile_size=256)` 确认贴图外观，避开 `MISSING` 项；
     3. 铺设管道（`create:fluid_pipe`）、桁架（`create:metal_girder`）、栏杆、幕墙等连接件后，调用 `ouranix_resolve_world` 并近景确认衔接。

7. **多尺度与 1.62m 街景近拍复核**：
   - 高空鸟瞰容易忽略街面细节，建议在关键阶段结合 `capture_camera(preset="multiscale", quality="vanilla", time_of_day="day")` 与 1~2 张 `y = 地面 + 2..4` 的人视近景图检查立面、桥栏杆与街面衔接，发现问题及时用 `undo` 或局部返修。

---

## 模式兼容与按需开关

- **生存建筑群（默认）**：重力落地、可步行或水密外立面，支持 BOM / 逐层说明书 / Litematica v7；未获用户明确授权**禁止（MUST NOT）**调用 `spawn_display_entities`、放置自定义 `player_head`、调用 `paint_resource_pack` 或使用 `patch_world_dir` 原地改写存档。
- **创意/色彩建筑群**：用户明确需要渐变涂装或展示实体时，可叠加 CIELAB 宏观涂装（`macro_tripartite` / `baked_ao` / `directional_light`）与克制展示实体点缀。
- **单 Agent 与停止规则**：默认单 Agent 顺序施工（多 Agent 分区按需用 `claim_region`）；用户要求停止或直接导出时立即保存并导出。

---

## 参考手册路由（按需查阅）

| 主题 | 适用情境 | 手册路径 |
| :--- | :--- | :--- |
| **七大建筑群原型图谱** | 查宫殿群、中世纪城、维多利亚蒸汽街区、江南水乡、山城堡垒、校园院落或科幻巨构规划参考时 | [references/complex-archetypes-atlas.md](./references/complex-archetypes-atlas.md) |
| **街道断面与 L3 配楼参考** | 查道路/运河/广场断面、模块化配楼思路、成组街景道具与常见缺陷排查时 | [references/streetscape-and-modular-kits.md](./references/streetscape-and-modular-kits.md) |
| **空间布局与立面进深** | 查立体进深分层、地形接坡与屋顶变化参考时 | [references/depth-and-anti-flatness.md](./references/depth-and-anti-flatness.md) |
| **大型场景构图与视廊** | 查主焦点、视廊净宽、发光源占比与按需展示实体用法时 | [references/spectacle-and-signature-craft.md](./references/spectacle-and-signature-craft.md) |
| **51 工具与版本对照** | 查 Rhai / Python / `macro_massing` / `urban_parcel_fabric` / `resolve_world` 用法时 | [references/ouranix-mcp-playbook.md](./references/ouranix-mcp-playbook.md) |
| **参考图校核指南** | 用户提供城市/街区参考图复刻时 | [references/reference-vision-protocol.md](./references/reference-vision-protocol.md) |
| **Python 批量编排库** | 用 Python 批量生成模块化建筑群时直接 `import` | [scripts/ouranix_canvas.py](./scripts/ouranix_canvas.py) |

---

## 推荐 6 步建筑群工作流

1. **Step 0 · 选型与总图规划**：创建 `world_id` 与目标 `mc_version`（默认 `1.21.11`）；按题材查阅原型图谱；启用模组时先做实心过滤与 `render_block_states` 预览；规划水系、道路、主次体量与母色板 `PAL`。
2. **Step 1 · 地形台地、水系与街道骨架**：塑出高差台地、河道驳岸与主街/桥址骨架，拍图确认整体尺度。
3. **Step 2 · 全区体量草模（可选）**：对大尺度街区可先用 `macro_massing(phase="greybox")` 或轻量块体占位，配 `preset="multiscale"` 调整街道宽窄与天际线。
4. **Step 3 · 核心地标（Hero）与次级锚点精建**：精雕主地标、桥梁与关键节点（`eval_sculpt` / `build_structure` / `set_blocks` 自由选用）；除非用户要求全自动直出，在关键方向取舍点可用 `ouranix_design_choice` 让用户拍板后再大面积展开配楼。
5. **Step 4 · 模块化配楼（Infill）与街景道具**：用 Python `OuranixCanvas`、Rhai 或 `cga_facade` / `urban_parcel_fabric` 展开多变体配楼，布置成组街景道具、乔木与轨道载具。
6. **Step 5 · 风化、解算、人视复核与交付**：按需刷大笔触风化（`replace_blocks`），调 `ouranix_resolve_world` 对齐全部连接件；用 `quality="vanilla"` 鸟瞰 + 1.62m 街景近拍 + `audit_craft(physical_only=true)` / `audit_floating` 清零物理缺陷，最后 `save_world` 并导出所需格式。
