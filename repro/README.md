# Minimal Bug Reproductions (`repro/`)

一份**能稳定复现问题的最小素材 + 期望行为**，比写两千字文字描述更有价值——而且**完全不需要会 Rust**！

如果你遇到了地形切坏、`.litematic` / `.schem` / `.mca` 导入错位、模组方块贴图或模型解析异常、审计误报/漏报、导出进游戏方块朝向错误等问题，欢迎按下面的轻量方式提交最小复现包（或在 GitHub Issue 中引用这里的目录）。

## 提交结构

在 `repro/` 下新建目录：`YYYY-MM-DD_<issue-or-slug>/`（例如 `2026-12-10_create-brass-casing-rotation/`），放入：

1. **复现说明**：复制 [`TEMPLATE.md`](TEMPLATE.md) 为 `README.md`，写清环境、操作步骤、**期望行为**与**实际行为**。
2. **最小文本/结构复现切片（严格控制 Git 体积）**：
   - 首选纯文本复现：`.recipe.json`、最小 MCP/Pure-TCP JSON 请求序列，或解包后的单方块 `blockstate` / `model` JSON 片段；
   - 必须附带二进制投影时，请裁剪至刚好复现问题的最小局部选区（建议单个 `.litematic` / `.schem` / `.schematic` / `.ouranix` **`< 200 KB`**）。

## 二进制与大文件外置规则（防仓库膨胀与许可证污染）

- **禁止提交任何 `.jar` 文件到 Git 历史**（无论开源还是闭源模组）：请在复现说明中填写 **Modrinth / CurseForge 页面链接 + 精确版本号 + SHA-256 校验和**（若涉及极简自制复现资源，只提交几 KB 的文本 JSON）。
- **禁止提交截图/录屏到大仓**：报错截图与效果对比图请直接粘贴到 **GitHub Issue / PR 评论区**（自动托管至 GitHub 附件 CDN），并在 `README.md` 中引用链接，不要将 PNG/JPG/MP4 塞进 `repro/`。
- **超大投影文件（`>= 200 KB`）**：请拖入对应的 GitHub Issue 正文作为附件上传，在 `README.md` 附上下载链接与 SHA-256，而非直接 `git push`。

## 严禁提交的内容（Legal & Privacy）

- **禁止**上传 Mojang 官方 `client.jar` / `server.jar`、任何第三方模组 `.jar`、原版贴图包或受版权限制的商业光影/付费模组。
- **禁止**上传包含 `OURANIX_AUTH_TOKEN`、API Key 或个人隐私路径的 `.env` / 完整日志。
