# Ouranix Architecture & Style Skills (`skills/`)

这是 Ouranix 的 **纯文本 Agent Skill 贡献区**——全仓库**门槛最低、收益最高**的贡献入口。不需要写任何 Rust 代码，只需要沉淀某一种真实建筑风格的方法论（例如 **唐风大木作、藏式碉房/寺院、重工业厂区、末世灾后废墟、南洋骑楼、地中海白墙村落** 等），维护者负责审校与合入。

## 目录结构说明

- `ouranix_architect_{survival,color,complex}/`：三套核心通用建造方法论。
- `ouranix_style_*/`：各建筑风格专精 Skill（目前已内置 8 套，欢迎社区持续扩充）。
- `ouranix_weak/`：面向弱模型 / Pure-TCP `:7861` 的轻量引导 Skill。
- `_shared/`：跨 Skill 复用的唯一真相源参考文档（打包时由 `scripts/build_skills.py` 自动装配，**禁止**手写复制副本进单个 Skill 目录）。
- `_template/SKILL.md`：新建社区风格 Skill 的起步模板（下划线前缀自动被打包器忽略）。

## 如何贡献一个新风格 Skill

1. 复制 `_template/SKILL.md` 到新目录：`skills/ouranix_style_<your_style>/SKILL.md`（全小写字母 + 下划线，例如 `skills/ouranix_style_tang_dynasty/SKILL.md`）。
2. 编写高信息密度的风格方法论，务必遵守 **4 条红线**：
   - **用户要求最高优先级**：明确写清“本 Skill 内容若与用户明确要求冲突，一律以用户要求为准”。
   - **教比例与语法，不写死僵硬常量**：用比例关系、构件逻辑、真实参考图/检索建议引导 AI，而不是硬编码一套死板尺寸或单一调色板。
   - **鼓励先查真实参考资料**：提醒 AI 在不确定历史形制或细部比例时先联网查证真实建筑照片/测绘图。
   - **单一真相源（Single Source of Truth）**：不要把 `scripts/ouranix_canvas.py` 或 `skills/_shared/*.md` 复制进你的 Skill 文件夹，`build_skills.py` 会在打包/安装时自动注入。
3. 提交 PR 前运行一键自检：
   ```bash
   python scripts/build_skills.py --check
   python scripts/check_docs_sync.py
   ```
4. 若你顺手用这个新 Skill 跑出了满意的实拍案例，欢迎同时把效果图提交到 [`showcase/`](../showcase/README.md)！
