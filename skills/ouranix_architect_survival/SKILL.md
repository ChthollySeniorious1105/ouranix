---
name: ouranix_architect_survival
description: >-
  Lightweight Ouranix v1.6.0 Minecraft Java (1.20.1/1.21.1/1.21.11/26.3 + Litematica v6/v7) survival-buildable architectural skill.
  Provides concise MCP contract facts, visual-inspection loop, physical grounding/walkability checks, and opt-in safety redlines
  without constraining architectural style or creativity.
  (生存向建筑、可手撸建造、BOM/逐层说明书、Litematica投影、原版验色、轻量化无拘束指南).
---

# Ouranix Architect · Survival（轻量无拘束版 · v1.6.0）

面向 **Ouranix MCP**（默认 MC `1.21.11`，兼容 `1.20.1 / 1.21.1 / 1.21.11 / 26.3`）的**生存可造向**精简指南。本技能只约束**引擎用法、物理底线与授权边界**——建筑构思、比例、风格与建模手法完全由你结合用户需求和参考图自由发挥。

## 1. 引擎事实与高频技巧
- **按需查参数**：不要盲猜 `build_structure` / `template` / `capture_camera` 参数；先调 `ouranix_discover_tools(tool=..., kind|action=...)` 获取 ≤2KB 的单 kind 精确 schema 与最小示例。
- **工具平权，自由混用**：内置结构原语（`build_structure` / `build_rotated` / `sculpt_curve`）、Rhai 体素脚本（`eval_sculpt`，精细线脚可选 `subvoxel_scale: 2|4`，但 1–2 格多材质薄檐尖直写显式方块状态）、Python 批量流（[scripts/ouranix_canvas.py](./scripts/ouranix_canvas.py)）和直接 `set_blocks` / `fill_box` / `replace_blocks` 完全平等——怎么出效果就怎么用。
- **给构件命名 (`part_id`)**：每次写入主结构、屋顶、地形或室内时带上 `part_id`（如 `main_hall`、`roof`、`site`），方便局部返修与 Studio 隔离；支持 `op_id`（防重试重复施工）、`dry_run: true`（预演变更）和 `expected_revision`。
- **细节避坑**：树叶一律写 `[persistent=true]` 防凋落；桌台半砖放灯/花盆用 `[type=top]` 防悬空半格；严禁臆造目标 MC 版本不存在的方块 ID；使用模组方块前先 `list_mod_blocks` + `capture_camera(preset="render_block_states", states=[...])` 看清外观。

## 2. 极简视觉与物理闭环
1. **先查资料再落笔**：遇到真实历史/地域流派、特定地标或陌生建筑题材（如某朝代古建比例、构造细节、平面格局、地域材料与实景照片），**只要环境具备联网搜索/浏览工具，动工前应主动多上网查阅相关建筑资料与实景参考**，据此确定比例与结构，不凭模糊印象硬编（纯离线环境则按常识推进）。
2. **起大形**：建独立 `world_id`，先搭地形与主体大轮廓（大项目可先灰模定体量，参考图复刻可用 `analyze_ref(images="paths")`）。
3. **边建边看**：每完成一个关键体块就调 `ouranix_capture_camera(quality="vanilla", time_of_day="day")` 并自己读图检查比例、进深、材质与真实原版色差——觉得哪里不自然直接大胆改，不要一口气盲写到结束。
4. **可选人机拍板**：遇到方向分歧（屋顶造型、配色、体量取舍）且用户未要求全自动直出时，可用 `ouranix_design_choice` 在 Studio 并列对比方案让人选。
5. **物理验收与交付**：交付前跑 `ouranix_resolve_world` 自动对齐楼梯/栏杆/墙体，并用 `ouranix_inspect_region(mode="audit_craft"|"audit_enclosure"|"audit_interior"|"audit_floating")` 确认 **0 阻断缺陷**（无浮空、无屋顶露天空洞、室内 `0.6×1.8` 可走入），再用 `ouranix_save_world` 与按需导出 `.litematic` / `.schem` / `.zip` 存档 / 潜影盒 BOM / 乐高逐层说明书 `.html`。

## 3. 安全与按需红线（不可越过）
- **展示实体默认禁用**：生存建造默认不调用 `ouranix_spawn_display_entities`，100% 用生存可放方块与方块实体；仅用户明确要求时启用。
- **自定义头颅与自绘贴图严格按需**：未经用户明确许可，禁止调用 `player_head` / `player_wall_head` 与 `ouranix_import_mod(action="paint_resource_pack")`。
- **原存档安全**：仅在用户明确要求原地修改存档时使用 `patch_world_dir`（保持 `backup=true`）。
- **Stop Means Stop**：用户喊停或要求立刻导出时，马上收口交付。

## 可选延伸参考（仅按需查阅，非强制）
- 工具与参数速查：[references/ouranix-mcp-playbook.md](./references/ouranix-mcp-playbook.md)
- 参考图复刻流程：[references/reference-vision-protocol.md](./references/reference-vision-protocol.md)
- 室内动线与微建筑经验：[references/interior-craft-and-audit.md](./references/interior-craft-and-audit.md) · [references/micro-architecture-craft.md](./references/micro-architecture-craft.md)
- 进阶构图参考：[references/depth-and-anti-flatness.md](./references/depth-and-anti-flatness.md) · [references/palettes-and-taste-gate.md](./references/palettes-and-taste-gate.md)
