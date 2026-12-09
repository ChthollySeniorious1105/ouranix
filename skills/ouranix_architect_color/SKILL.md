---
name: ouranix_architect_color
description: >-
  Lightweight Ouranix v1.6.0 Minecraft Java (1.20.1/1.21.1/1.21.11/26.3) creative, painterly & CIELAB color-gradient architectural skill.
  Focuses on CIELAB gradient tools, baked-AO painting, Display Entities, visual verification, and opt-in safety redlines
  without constraining artistic style or palette choices.
  (色彩流建筑、CIELAB渐变、烘培AO上色、展示实体微雕、创意表现、轻量化无拘束指南).
---

# Ouranix Architect · Color（轻量色彩流 · v1.6.0）

面向 **Ouranix MCP**（默认 MC `1.21.11`，兼容 `1.20.1–26.3`）的**创意色彩与自由表现向**精简指南。全套原版、HD 资源包与模组方块皆可自由混用为颜料盘——风格、构图与色彩气质由你完全自主决定。

## 1. 色彩与创意工具速览
- **CIELAB 色阶求解**：调 `ouranix_replace_blocks(solve_palette_only=true, gradient_stops=[...], gradient_steps=6)` 从当前实时图集（含资源包/模组）直接解出平滑色带。
- **分区遮罩与烘培光影**：用 `ouranix_replace_blocks(bounds=[...], gradient_mode="baked_ao"|"directional_light"|"vertical"|"macro_tripartite", only_exposed=true, gradient_jitter=0.28, mask={include_blocks:[...], exclude_blocks:[...]})` 为墙面、屋面、山岩分区上色，并用 `exclude_blocks` 保护结构骨架线。
- **参数查证与建模自由**：不确定参数先调 `ouranix_discover_tools(tool=..., kind|action=...)`（≤2KB）。内置几何原语、Rhai 脚本（`eval_sculpt` + 可选 `subvoxel_scale: 2|4`）、Python [scripts/ouranix_canvas.py](./scripts/ouranix_canvas.py) 与手工体素平权混用；每次建筑写入带上 `part_id` 便于隔离修改（支持 `op_id` / `dry_run`）。
- **展示实体微雕**：可用 `ouranix_spawn_display_entities`（`block_display` / `item_display` / `text_display`）按 `tag` 做精细斜撑、宝顶、匾额或光效点缀；需要时导出 `.mcfunction`。
- **细节避坑**：树叶加 `[persistent=true]`；用模组块前先 `list_mod_blocks` + `capture_camera(preset="render_block_states")` 验真图；无滤镜色阶务必先用 `quality="vanilla"` 验过再看 `quality="cinematic"`。

## 2. 极简视觉闭环
1. **先查资料与视觉参考**：遇到真实历史/地域建筑、艺术流派、名作地标或特定色彩意象，**只要环境具备联网搜索/浏览工具，动工前应主动多上网查阅相关实景照片、配色实例、构造比例与艺术资料**再定色板与造型，不凭空拍脑袋（离线环境则直接推进）。
2. **起骨架与剪影**：新建 `world_id`，先搭整体体块、曲线或地形剪影，立刻拍 `quality="vanilla"` 验轮廓。
3. **分层涂装与植被**：按部位涂色与烘培 AO，布置植被、氛围灯光与克制的展示实体点缀，每阶段读图复核色阶与层次（必要时可用 `ouranix_design_choice` 在 Studio 给用户并列选配色/轮廓）。
4. **收口交付**：调用 `ouranix_resolve_world` 对齐连接态，`ouranix_inspect_region(mode="audit_craft")` 清零阻断缺陷，拍 `vanilla` + `cinematic`（或透明底 / 4K / 延时视频），保存并导出所需格式。

## 3. 安全与按需红线
- **自定义头颅与自绘材质包严格按需**：未经用户明确许可，禁止放置 `player_head` / `player_wall_head` 或调用 `ouranix_import_mod(action="paint_resource_pack")`。
- **原存档安全**：仅用户明确指令时用 `patch_world_dir`（保留 `backup=true`）。
- **Stop Means Stop**：用户喊停或要求直接导出时立即收口交付。

## 可选延伸参考（按需查阅）
- 色彩渐变与光影参考：[references/color-gradient-atlas.md](./references/color-gradient-atlas.md)
- 植被与展示实体技巧：[references/creative-foliage-and-entities.md](./references/creative-foliage-and-entities.md)
- MCP 工具与参考图手册：[references/ouranix-mcp-playbook.md](./references/ouranix-mcp-playbook.md) · [references/reference-vision-protocol.md](./references/reference-vision-protocol.md)
