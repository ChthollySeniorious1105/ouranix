---
name: ouranix_minimal
description: >-
  ~6 KB single-file pure-tool & reference-vision contract for frontier models on Ouranix MCP (MC Java 1.20.1–26.3, default 1.21.11):
  4 hard safety redlines, 3-line coordinate/stair/slab cheat sheet, progressive 15/51 + Rhai loop,
  native reference-image & palette-sheet vision closed loop (`palette_sheet`, `analyze_ref`/`analyze_multiview`/`visual_hull`, `ref_compare` anti-mirror, `bay_corner_sample`, `walkthrough_3pt`),
  and version block pitfalls (极简纯工具与识图契约、零审美束缚对照版).
---

# Ouranix Minimal — ~6 KB 纯工具与识图契约

> 以下 **4 条系统安全红线**与物理底线是铁板（`禁止 / MUST NOT`）；其余**零审美规则、零参考书路由**，构图、风格、比例与配色 **100% 自由发挥**。

## 1. 系统安全红线（禁止 / MUST NOT）

1. **未授权原地改存档**：未获明确要求，**MUST NOT** 调 `ouranix_export_world(patch_world_dir=...)`；获准保 `backup=true`。
2. **未授权扩展**：未获明确许可，**MUST NOT** 放自定义 `player_head`/`player_wall_head`、调 `ouranix_import_mod(action="paint_resource_pack"|"paint_block_texture")`，或在生存需求下调 `ouranix_spawn_display_entities`。
3. **自批 `appeal_audit`**：怀疑误报先核查 `>= 2` 张多视图渲染，仅能发 `ouranix_inspect_region(mode="appeal_audit", action="request", evidence_views=[...], rationale=...)`；**MUST NOT** 自批或伪造同意（须用户在 Studio 签发一次性 `approval_token`）。
4. **臆造非法方块 ID**：**MUST NOT** 杜撰目标版本不存在的 ID/状态（不确定调 `ouranix_list_mod_blocks`）。

## 2. 坐标系 + 楼梯 / 半砖 3 行速查

- **坐标**：`+X`东 / `-X`西 / `+Y`上 / `+Z`南 / `-Z`北（1 格 = 1 米）。
- **楼梯**：`facing` 指向**高半侧（背侧）**，朝南坡屋面写 `facing=north`；`half=top` 为倒梯（顶平底悬挑，用于飞檐/拱券/托座）。
- **半砖/贴面**：半砖 `[type=top]` 贴顶（放蜡烛/花盆/灯笼防悬空），`[type=bottom]` 贴底，`[type=double]` 整块；`trapdoor[open=true]`/门/梯子/墙火把/墙告示牌 `facing` 朝空气侧；树叶带 `[persistent=true]`。

## 3. 核心闭环与原生工具优先（Progressive 15 → 全量 51）

- **原生工具优先**：建模、选块、参考图叠图、做旧、审计与导出**一律优先直接调用原生 Ouranix MCP 工具**（自定义算法/几何写 `ouranix_eval_sculpt` Rhai，单次 400 万块 + 实时视口同步 + 原子 Undo）；**不要**在本地手写 Python 脚本重造轮子（手搓体素/NBT/`.litematic`/PIL 叠图或绕开引擎）。
- **展开**：14 核心 + `ouranix_discover_tools(tool, kind|action|preset)`（`<= 2 KB` 子 Schema），51 工具均可直调。
- **建模与做旧**：`ouranix_eval_sculpt`（`mirror_*`/`radial_set`/`bezier*`/`polygon_fill`/`revolve`/`loft_y`/`sd_*`/`smin`/`surface_y`/`ground_down`）与 `set_blocks`（支持 `plane="xz"|"xy"|"zy"` 竖向直绘立面）/`build_structure`/`sculpt_terrain` 自由混用，主体传 `part_id`；`ouranix_replace_blocks` 支持物理做旧（`weathering_causes`: `damp_base`/`window_drip`/`eave_shadow`/`corner_wear`/`all`）与水平错缝砌筑（`masonry_coursing`、`max_cluster_run`、`base_field_ratio`）。
- **终审与导出**：`ouranix_resolve_world` → `ouranix_inspect_region(mode="audit_craft", physical_only=true)`（必要时 `ouranix_fix`）→ `ouranix_save_world` → `ouranix_export_world` / `_litematic` / `_schem`。

## 4. 看图复刻与视觉选块（识图闭环）

用户给出 **1 张参考图** 或 **多视角参考图/视频帧** 时，按需串行以下原生 `ouranix_capture_camera` 工具（勿手写本地取色/叠图脚本）：

1. **实拍色卡选材（`preset="palette_sheet"`）**：调 `capture_camera(preset="palette_sheet", family="all"|"neutral_stone"|"white_pale"|"dark"|"warm_wood_sand"|"red_terracotta"|"green_copper"|"blue_slate"|"purple_plum", face="side", max_roughness=0.38, exclude_gravity=true, include_mods=true)`（可加 `query` 或 `blocks`），从当前本地原版 JAR / 资源包 / 模组图集直出带方块名标签的视觉色卡（默认 `images="inline"`）。
2. **参考图结构拆解（`analyze_ref` / `analyze_multiview` / `visual_hull`）**：
   - **单图**：`capture_camera(preset="analyze_ref", reference_image="<路径>", ref_view="all")` 返回九宫格+`2×2` 前景切片、对称轴、开间数、屋顶斜率、建议层高表与去偏色建议；
   - **多图/视频帧**：`preset="analyze_multiview"`（传 `views: [{ref, view}]` 或 `image_dir` + `auto_curate=true`）；覆盖 ≥ 2 条正交轴的正/侧/背/顶视图可再调 `preset="visual_hull"`（透视图会自动降级 `structure_only`）。
   - **注意返回模式与 `refspec.json`**：上述分析预设默认 `images="paths"`（写盘返路径防撑爆上下文，需直看传 `images="inline"`），并自动写入 `refspec.json` 供 `audit_craft` 核对（只做物理底线验收传 `physical_only=true`）。
3. **灰模同机位叠图 + 锚点防镜像（`preset="ref_compare"`，细化前首选门禁）**：
   - 搭完主体灰模先调 `capture_camera(preset="ref_compare", reference_path="<路径>", cam=[...], look_at=[...], fov=44, overlay_alpha=0.45, quality="vanilla", landmarks=[{"name":"left_eave","ref_xy":[x,y],"render_xy":[x,y]}, ...])`（未传 `cam`/`look_at` 时可用 `ref_view` + `front_axis` + `projection="ortho"|"perspective"`）；
   - 引擎自动匹配 EXIF 与宽高比，默认 `images="inline"` 同时输出**并排对照图**与**半透明叠图**，并返回 `pixel_mae`、`landmark_deltas`、`horizontal_order_warnings` 与 `mirror_detected`（建议 ≥ 3 个非对称锚点；若 **`mirror_detected: true`**，先修左右手性/朝向再细化）。
   - 需自动拟合机位与 3D 修复框时补 `capture_camera(compare_image="<路径>", auto_match_camera=true, time_of_day="auto", diff_mode="semantic_edges")`（多视角用 `preset="multiview_diff"`）。
4. **单开间打样 + 1.62m 游线终审**：大面细化前先拍 `preset="bay_corner_sample"`（1 代表开间 + 1 转角近景）验细部；终审拍 `preset="walkthrough_3pt"`（1.62m 入口→转折→内部回望三点人视）+ `quality="vanilla"` 核真色。

## 5. 四版本方块速避（默认 `1.21.11`）

- **全版本无**：`polished_{andesite,diorite,granite}_wall`、`stone_wall`、`smooth_stone_{wall,stairs}`、`quartz_wall`、`cut_copper_wall`、`concrete_stairs`、木 `*_wall`。
- **`1.21.11 / 26.3`**：`iron_chain`、`pale_oak_*`、`resin_*`、`*_shelf`、`copper_{bars,lantern}`、`tuff_bricks`、`short_grass`。
- **`1.21.1 / 1.20.1`**：用 `chain`；`1.21.1` 无苍白木/树脂/架子/铜栏杆铜灯；`1.20.1` 矮草 `grass`，无 1.21+ 凝灰岩砖/铜格栅/铜灯。
