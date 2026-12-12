---
name: ouranix_minimal
description: >-
  ~3 KB pure-tool contract for frontier models on Ouranix MCP (MC Java 1.20.1–26.3, default 1.21.11):
  4 hard safety redlines, 3-line coordinate/stair/slab cheat sheet, progressive 15/51 + Rhai loop, and version block pitfalls (极简纯工具技能、3KB对照版).
---

# Ouranix Minimal — 3 KB 纯工具契约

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
- **建模与做旧**：`ouranix_eval_sculpt`（`mirror_*`/`radial_set`/`bezier*`/`polygon_fill`/`revolve`/`loft_y`/`sd_*`/`smin`/`surface_y`/`ground_down`）与 `set_blocks`/`build_structure`/`sculpt_terrain` 自由混用，主体传 `part_id`；`ouranix_replace_blocks` 支持物理做旧（`weathering_causes`: `damp_base`/`window_drip`/`eave_shadow`/`corner_wear`/`all`）与水平错缝砌筑（`masonry_coursing`、`max_cluster_run`、`base_field_ratio`）。
- **验图与导出**：`ouranix_capture_camera` 原生支持 `preset="palette_sheet"`（实时图集色卡）、`ref_compare`（同机位并排/叠加 + `landmarks` 防镜像）、`walkthrough_3pt`（1.62m 三点游线）、`bay_corner_sample`（单开间+转角打样）与 `quality="vanilla"|"cinematic"`；终审 `ouranix_resolve_world` → `ouranix_inspect_region(mode="audit_craft", physical_only=true)`（必要时 `ouranix_fix`）→ `ouranix_export_world`。

## 4. 四版本方块速避（默认 `1.21.11`）

- **全版本无**：`polished_{andesite,diorite,granite}_wall`、`stone_wall`、`smooth_stone_{wall,stairs}`、`quartz_wall`、`cut_copper_wall`、`concrete_stairs`、木 `*_wall`。
- **`1.21.11 / 26.3`**：`iron_chain`、`pale_oak_*`、`resin_*`、`*_shelf`、`copper_{bars,lantern}`、`tuff_bricks`、`short_grass`。
- **`1.21.1 / 1.20.1`**：用 `chain`；`1.21.1` 无苍白木/树脂/架子/铜栏杆铜灯；`1.20.1` 矮草 `grass`，无 1.21+ 凝灰岩砖/铜格栅/铜灯。
