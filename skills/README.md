# Ouranix Architecture & Style Skills (`skills/`)

这是 Ouranix 的**纯文本 Agent Skill 贡献区**，也是全仓库门槛最低的贡献入口。不需要写 Rust 代码，只需要整理某一种真实建筑风格的构造词汇、尺度比例与配色参考（例如**唐风大木作、藏式碉房/寺院、重工业厂区、末世灾后废墟、南洋骑楼、地中海白墙村落**等），维护者负责审校和合入。

> **设计原则（前沿模型时代）**：`skills/` 提供的是**建筑语汇、真实比例、方块词典与可选工具起点**（含 `ouranix_eval_sculpt` Rhai 可编程几何与参数化预设），不是强加给强模型的审美禁令。引擎唯一硬门禁是物理可造性与合法方块 ID（`audit_craft(physical_only=true)`）；需要额外防火柴盒护栏的弱/快模型可单独选用 `ouranix_weak/`。

## 目录结构说明

- `ouranix_architect_{survival,color,complex}/`：三套核心通用建造工作流参考。
- `ouranix_style_*/`：各建筑风格专精参考（目前已内置 8 套，欢迎社区持续扩充）。
- `ouranix_weak/`：面向弱/快模型或 Pure-TCP `:7861` 的轻量防呆护栏 Skill。
- `_shared/`：跨 Skill 复用的共享参考文档（打包时由 `scripts/build_skills.py` 自动装配，请勿手动复制副本进单个 Skill 目录）。
- `_template/SKILL.md`：新建社区风格 Skill 的起步模板（下划线前缀自动被打包器忽略）。

## 如何贡献一个新风格 Skill

1. 复制 `_template/SKILL.md` 到新目录：`skills/ouranix_style_<your_style>/SKILL.md`（全小写字母 + 下划线，例如 `skills/ouranix_style_tang_dynasty/SKILL.md`）。
2. 编写风格文档时参考以下 **4 条原则**：
   - **用户意图最高优先级**：明确写清“本 Skill 为默认风格参考，若与用户明确要求冲突，以用户要求为准”。
   - **给比例和构造词典，不写死僵硬禁令**：用真实比例关系、构件语法、合法方块与可选工具起点引导 AI，把 `ouranix_eval_sculpt`（Rhai）与预设工具放在平等位置，少用“严禁/必须/铁律”压制模型判断。
   - **鼓励先查真实参考资料**：提醒 AI 在不确定历史形制或细部比例时先联网查证真实建筑照片/测绘图。
   - **共享文件不要重复拷贝**：不要把 `scripts/ouranix_canvas.py` 或 `skills/_shared/*.md` 复制进你的 Skill 文件夹，`build_skills.py` 会在打包/安装时自动注入。
3. 提交 PR 前运行自检：
   ```bash
   python scripts/build_skills.py --check
   python scripts/check_docs_sync.py
   ```
4. 如果用新 Skill 跑出了满意的实拍案例，也欢迎把效果图提交到 [`showcase/`](../showcase/README.md)。
