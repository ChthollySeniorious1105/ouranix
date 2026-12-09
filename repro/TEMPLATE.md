# Repro: <一句话概括问题>

- **关联 Issue（可选）**：`#`
- **Ouranix 版本 / Commit**：例如 `v1.6.5`（`ouranix --version`）
- **操作系统与渲染后端**：Windows 11 / Linux / macOS · GPU（Vulkan/DX12/Metal）或 `--no-gpu`
- **目标 Minecraft 版本**：`1.21.11` / `1.20.1` / `26.3`

## 附件与来源清单

- `<broken_terrain_or_build.litematic>` — 描述来源与坐标范围（已裁剪至 `< 200 KB`；若更大请改为 GitHub Issue 附件链接 + SHA-256）
- **涉及模组（禁止上传 `.jar`）**：Modrinth / CurseForge 链接 + 精确版本号 + SHA-256（可选附带极简 `blockstate`/`model` JSON 文本片段）

## 复现步骤

1. 启动或运行命令：
   ```bash
   ouranix audit repro/<dir>/<file>.litematic --json
   # 或粘贴具体的 MCP / Pure-TCP / CLI 调用命令
   ```
2. 观察到的错误日志或导出产物异常。

## 期望行为（Expected）

具体写明“正确的方块/朝向/贴图/审计判定应该是什么样”。

## 实际行为（Actual）

贴出实际报错文本与错误方块坐标；如需对比截图，请直接粘贴在对应的 GitHub Issue / PR 评论区并在此附链接（勿向仓库提交图片文件）。
