---
name: ouranix_architect_complex
description: >-
  Lightweight Ouranix v1.6.0 Minecraft Java (1.20.1/1.21.1/1.21.11/26.3) multi-building complex & urban district skill.
  Focuses on multi-building spatial coordination, named `part_id` isolation, mod-block safety, eye-level 1.62m vanilla inspection,
  and physical verification without imposing rigid urban templates.
  (建筑群、城镇街区、院落规划、多建筑协同、1.62m人视验图、轻量化无拘束指南).
---

# Ouranix Architect · Complex（轻量建筑群版 · v1.6.0）

面向 **Ouranix MCP**（默认 MC `1.21.11`，兼容 `1.20.1–26.3`）的**多建筑群、城邦、街区与院落**精简指南。只守住建筑群最容易翻车的**空间协同、部件隔离、人视核验与物理安全**，具体格局、密度、风格与建筑形态由你按题材自由设计。

## 1. 建筑群实用工具与避坑
- **按需查参数**：调 `ouranix_discover_tools(tool=..., kind|action=...)` 获取 ≤2KB 精确 schema（如 `macro_massing`、`urban_parcel_fabric`、`build_rotated`、`site_grounding`、`cga_facade`、`sculpt_curve`），也可随时用 `eval_sculpt` 或 Python [scripts/ouranix_canvas.py](./scripts/ouranix_canvas.py) 批量编排。
- **一栋一 `part_id`**：地形、路网/水系、主地标、桥梁与各组配楼分别绑定清晰 `part_id`，出问题可直接局部重做而不波及全城；支持 `op_id` / `dry_run` / `expected_revision`（多 Agent 协作时配合 `ouranix_claim_region`）。
- **模组防翻车**：使用模组方块砌墙/铺地时，先 `list_mod_blocks(shape="full_cube")` + `capture_camera(preset="render_block_states", states=[...])` 验真图，避免家具/缺失贴图混入主体；管道、桁架、栏杆等连接件落完后跑 `ouranix_resolve_world`。
- **细节避坑**：树叶一律 `[persistent=true]`；勿把背景配楼糊成无细节火柴盒或在路面乱撒孤立杂块；斜向载具/精细机械优先正交精建再视需要用 `build_rotated` 旋转。

## 2. 建筑群极简闭环
1. **先查真实案例与格局资料**：规划古镇、宫殿、城邦、工业区、校园或特定地域建筑群前，**只要环境具备联网搜索/浏览工具，应主动多上网查阅对应历史/地域的真实平面图、街巷尺度、水系/高差关系与建筑群实景参考**，让整体布局与立面细节有据可依（离线环境则按常识推进）。
2. **定地形与大格局**：先塑高差/水系/道路骨架，落主次体量灰模，拍 `capture_camera(preset="multiscale", quality="vanilla")` 审整体比例、广场尺度与天际线关系——空散或拥挤就在灰模阶段立刻调。
3. **主地标 → 配楼 → 街景**：先精建核心地标与关键桥廊，再展开次级建筑与贴靠路缘/广场的成组街景小品（可选用 `ouranix_design_choice` 让用户在 Studio 敲定关键地标方向）。
4. **1.62m 人视近拍验收**：鸟瞰图会掩盖近处瑕疵！终审除鸟瞰外，务必补拍 **2 张以上地面人视近景**（`y = 地面 + 2..3`，`quality="vanilla"`），检查配楼立面、桥栏连接与街景可读性。
5. **解算、物理审计与交付**：执行 `ouranix_resolve_world` + `ouranix_inspect_region(mode="audit_craft"|"audit_macro"|"audit_floating")` 确认 0 阻断缺陷，保存 `.ouranix` 并按需导出 `.litematic` / `.schem` / `.zip` 存档。

## 3. 安全与按需红线
- **默认单 Agent 施工**：未经用户明确要求不擅自拆多子代理。
- **展示实体 / 自定义头颅 / 自绘材质包**：生存向默认禁用展示实体；自定义 `player_head` 与 `paint_resource_pack` 一律需用户明确授权。
- **Stop Means Stop**：用户喊停或要求直接导出时立即收口。

## 可选延伸参考（按需查阅）
- 建筑群原型与街景参考：[references/complex-archetypes-atlas.md](./references/complex-archetypes-atlas.md) · [references/streetscape-and-modular-kits.md](./references/streetscape-and-modular-kits.md)
- MCP 工具与参考图手册：[references/ouranix-mcp-playbook.md](./references/ouranix-mcp-playbook.md) · [references/reference-vision-protocol.md](./references/reference-vision-protocol.md)
