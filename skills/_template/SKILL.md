---
name: ouranix_style_<your_style>
description: Standalone Ouranix architectural specialization for <Style Name> Minecraft Java builds (1.20.1–26.3): <key tectonic features, roof/wall grammar, landscape elements> (<中文检索关键词>).
---

# Ouranix Style Skill: <风格名称 / Style Name>

> **定位与边界**：本 Skill 中的比例、材质、形制与工具配方均为**可选风格参考**，不是硬性审美禁令。任何条款与用户明确要求冲突时，以用户要求为准（仅合法方块 ID、物理落地与按需扩展开关除外）。需要定制曲线或异形几何时，可直接用 `ouranix_eval_sculpt`（Rhai）编写。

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

- 主体构件写入建议带 `part_id`；`ouranix_eval_sculpt`（Rhai）、`set_blocks` 与 `build_structure` 可按需混用。
- 完工后运行 `ouranix_resolve_world` 与 `ouranix_inspect_region(mode="audit_craft", physical_only=true)` 清理物理缺陷，并从 3/4 鸟瞰、立面与 `1.62m` 人视视角核查效果。
