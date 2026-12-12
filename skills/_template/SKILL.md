---
name: ouranix_style_<your_style>
description: Standalone Ouranix architectural specialization for <Style Name> Minecraft Java builds (1.20.1–26.3): <key tectonic features, roof/wall grammar, landscape elements> (<中文检索关键词>).
---

# Ouranix Style Skill: <风格名称 / Style Name>

> **系统安全红线（MUST NOT）vs 自由风格参考**：未获用户明确授权，**禁止**调用 `export_world(patch_world_dir=...)` 原地改存档、**禁止**塞自定义 `player_head` 或 `paint_resource_pack`、**禁止**模型自批 `appeal_audit`、**禁止**臆造非法方块 ID。除此之外，本 Skill 中的比例、材质、形制与工具配方均为**可选参考**，100% 归模型按用户意图自由发挥；需要定制曲线或异形几何时可直接用 `ouranix_eval_sculpt`（Rhai）。

## 1. 风格核心特征与真实参考

- 动工前如环境支持联网搜索，优先检索目标地域、朝代或流派的真实建筑照片与立面比例，按实际体量弹性缩放，不死套固定尺寸。
- 核心体量特征（3–5 条）：
  - <例如：基座/台明与主体的高度比例关系>
  - <例如：屋顶轮廓、出檐深度、坡度变化规律>
  - <例如：立面开间、窗洞虚实比、凹凸层次>

## 2. 构造语法与比例弹性

- **地基与接地**：平地/坡地/水岸的常见衔接方式，避免浮空或生硬大石墩。
- **主体承重与立面层次**：柱网/墙体/退进层次/窗棂或拱券的常用做法。
- **屋顶与天际线**：小亭/中型民居/大型主殿等不同尺度下如何调节屋面厚度与细部。
- **室内与可达性**：动线、净高、采光与功能陈设（保障可步入、无封死房）。

## 3. 材质色板方向（参考而非硬编码）

- **主材（约 60%）**：<主导材质方向与 CIELAB 明度层次参考>
- **次材（约 30%）**：<结构框架/屋面/基座对比材质参考>
- **点缀（约 10%）**：<灯具/金属/彩饰/植被收口参考>

## 4. 场地、植被与周边小品

- 与该风格匹配的周边场地元素（铺装、水景、围墙、原生植被、小品）。

## 5. 工具与验收建议

- **原生工具优先**：建模、选块、叠图、做旧与导出优先直接调用原生 Ouranix MCP 工具与 `ouranix_eval_sculpt`（Rhai），不绕开引擎手写本地 Python 脚本；主体构件写入建议带 `part_id`。
- 完工后运行 `ouranix_resolve_world` 与 `ouranix_inspect_region(mode="audit_craft", physical_only=true)` 清理物理缺陷，并从 3/4 鸟瞰、立面与 `1.62m` 人视视角核查效果。
