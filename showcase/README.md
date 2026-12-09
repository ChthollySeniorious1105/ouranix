# Ouranix Community Showcase (`showcase/`)

欢迎提交使用 Ouranix 制作的建筑实拍案例！不需要懂 Rust，只要有 **一张图 + 一段委托原文 + 明确署名与授权** 即可提交 PR。

## 提交内容（缺一不可）

在 `showcase/` 下新建一个目录（命名：`YYYY-MM-DD_<short-slug>/`，例如 `2026-12-10_tang-belltower/`），包含：

1. **至少 1 张实拍图**：`preview.png` / `preview.jpg`（推荐分辨率 ≥ `1280×720`，游戏内截图或 Ouranix 离线渲染图均可；禁止上传含第三方付费光影未授权水印或侵权素材的截图）。
2. **元数据与授权说明**：复制 [`TEMPLATE.md`](TEMPLATE.md) 重命名为 `README.md`，填齐：
   - **原始委托文本（Prompt / Commission）**：尽量保留当时发给 AI 的完整原文。
   - **三项明确署名**：**建造**（谁负责迭代/决策/精修）、**提示词**（谁撰写了委托与约束）、**截图**（谁在游戏内或渲染器中拍的图）。
   - **明确授权许可**：如 `CC-BY-4.0` 或 `CC0-1.0`，允许收录进仓库与项目文档展示。
3. **可选加分附件**：
   - `.litematic` / `.schem` / `.recipe.json`（方便他人复现或用 `python bench/verify.py` 复验）。
   - B 站 / YouTube 实拍或“审计 → 修复”复盘视频链接（可同时登记进 [E2E 视频归档](../TODO.md#p4-夜间验证与长期可靠性)）。

## 版权提醒

- 根据 `LICENSE` 末尾的 *Additional Permissions*，**你用 Ouranix 创作的所有建筑、存档、投影与渲染图 100% 归创作者本人所有**。
- 向 `showcase/` 提 PR 时，请在 `README.md` 明确写明展示授权（如 `CC-BY-4.0`），避免后续引用产生版权模糊。
