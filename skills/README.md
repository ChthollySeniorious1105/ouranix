# Ouranix Architecture & Style Skills (`skills/`)

这是 Ouranix 的**纯文本 Agent Skill 贡献区**，也是全仓库门槛最低的贡献入口。不需要写 Rust 代码，只需要整理某一种真实建筑风格的构造词汇、尺度比例与配色参考（例如**唐风大木作、藏式碉房/寺院、重工业厂区、末世灾后废墟、南洋骑楼、地中海白墙村落**等），维护者负责审校和合入。

> **设计原则（前沿模型时代）**：`skills/` 明确划分**两条边界**——**4 条系统安全与协议红线**（未授权禁止调 `patch_world_dir` 原地改存档、未授权禁止塞自定义头颅或自绘资源包、禁止模型自批 `appeal_audit`、禁止臆造非法方块 ID）与物理可造底线（`audit_craft(physical_only=true)`）是**不可逾越的铁板**；其余构图、风格、比例、配色与工具路线（含 `ouranix_eval_sculpt` Rhai 可编程几何与参数化预设）全部作为**可选参考，100% 归模型自由发挥**。
>
> **三档对照选配**：前沿模型可做三组对比——**无 Skill（纯 Progressive 15 MCP Schema）** vs **`ouranix_minimal/`（~6 KB 纯工具与识图契约，零审美参考）** vs **完整柔化主控/风格 Skill**；需要防火柴盒护栏的弱/快模型可单选 `ouranix_weak/`。

## 目录结构说明

- `ouranix_minimal/`：**~6 KB 极简纯工具与识图契约**（单文件、零审美束缚与参考书路由，含 4 条系统安全硬红线、3 行坐标系/楼梯半砖朝向速查、Progressive 15 + Rhai 核心闭环、原生看图复刻与色卡选块闭环及四版本方块避坑；适合前沿模型直出或作三档对照实验的中间组）。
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
