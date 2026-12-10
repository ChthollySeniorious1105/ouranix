# Ouranix 主流 MCP / Pure-TCP 客户端 / CLI 接入指南

启动引擎后，打开实时 3D 视口：**http://127.0.0.1:7860/**  
Ouranix 支持 **标准 MCP（51 工具：默认 `/mcp` 按需渐进 15 个工具 = 14 核心 + `ouranix_discover_tools`；`?profile=full` 仅为 `legacy/debug only` 全量展开）** 与 **Pure-TCP 传输通道（NDJSON `127.0.0.1:7861` + 零依赖 `ouranix_tcp.py` SDK，面向脚本与评测直连）**：

> 注：旧公共入口 `?profile=weak` / `--profile weak` 及旧版专用弱模型启动脚本已下线（HTTP 返回 `410 Gone` 并附迁移提示）。弱模型 HTTP 客户端请直接连接默认 `/mcp`（`progressive` 15 工具）并配合 `skills/ouranix_weak/SKILL.md`；脚本/评测场景继续使用 Pure-TCP `:7861`。旧 14 工具 schema 已归档至 `bench/fixtures/weak_profile/` 仅供评测复现。

| 模式 / 传输方式                        | 端点 / 命令                                                                              | 适用模型与客户端                                                              |
| :------------------------------------- | :--------------------------------------------------------------------------------------- | :---------------------------------------------------------------------------- |
| **默认 · Streamable HTTP (`progressive`)** | `http://127.0.0.1:7860/mcp`                                                           | 默认 15 个工具（14 核心 + `ouranix_discover_tools`），强/弱模型通用；弱模型配 `ouranix_weak` Skill |
| **旧版/调试 · Streamable HTTP (`full`, legacy/debug only)** | `http://127.0.0.1:7860/mcp?profile=full`                                 | 仅供旧版兼容/调试使用：一次展开全部 51 工具 schema                            |
| **Pure-TCP 脚本/评测直连**             | `tcp://127.0.0.1:7861`（`python ouranix_tcp.py` / `ouranix tcp`）                        | 脚本化建造与基准评测；NDJSON 直连，零 MCP Schema 开销                         |
| **Legacy SSE（2024-11-05）**           | `http://127.0.0.1:7860/sse`                                                              | 旧版 SSE 客户端                                                               |
| **Stdio Bridge**                       | `ouranix mcp-stdio --port 7860`                                                          | Claude Desktop、Zed、Continue 等仅支持 Stdio 的客户端                         |

> 运行 `ouranix.exe setup all`（macOS / Linux：`./ouranix setup all`）或 `ouranix setup <客户端名>` 打印配置；也可在 Studio 抽屉底部复制。正式版前端已嵌入程序，无需外置 `web/`；数据默认位于可执行文件旁，使用 `--data-dir` / `OURANIX_DATA_DIR` 可指定独立目录。

---

## 1. Claude Code
```bash
claude mcp add --transport http ouranix http://127.0.0.1:7860/mcp
```
或在项目根目录放置 `.mcp.json`（见 `configs/claude_code_.mcp.json`），或 Stdio：
```bash
claude mcp add ouranix -- /path/to/ouranix mcp-stdio --port 7860
```

## 2. OpenAI Codex CLI (`~/.codex/config.toml`)
见 `configs/codex_config.toml`：
```toml
[mcp_servers.ouranix]
url = "http://127.0.0.1:7860/mcp"
```

## 3. Cursor / Windsurf / Trae / Antigravity（通用 `mcpServers`）
见 `configs/universal_http_mcp.json`（若旧版本仅支持 SSE，见 `configs/universal_sse_mcp.json`）：
```json
{
  "mcpServers": {
    "ouranix": {
      "url": "http://127.0.0.1:7860/mcp"
    }
  }
}
```

## 4. Gemini CLI (`~/.gemini/settings.json`)
见 `configs/gemini_cli_settings.json`：
```json
{
  "mcpServers": {
    "ouranix": {
      "httpUrl": "http://127.0.0.1:7860/mcp"
    }
  }
}
```

## 5. OpenCode (`opencode.json`)
见 `configs/opencode.json`：
```json
{
  "mcp": {
    "ouranix": {
      "type": "remote",
      "url": "http://127.0.0.1:7860/mcp"
    }
  }
}
```

## 6. VS Code / GitHub Copilot (`.vscode/mcp.json`)
见 `configs/vscode_mcp.json`：
```json
{
  "servers": {
    "ouranix": {
      "type": "http",
      "url": "http://127.0.0.1:7860/mcp"
    }
  }
}
```

## 7. Cline / Roo Code / Kilo Code / Cherry Studio
- Streamable HTTP 类型填写：`http://127.0.0.1:7860/mcp`
- Legacy SSE 类型填写：`http://127.0.0.1:7860/sse`

## 8. Claude Desktop / Zed / Continue（Stdio 桥接）
见 `configs/stdio_mcp_bridge.json`（请将 `command` 替换为本机 `ouranix.exe` / `ouranix` 绝对路径）：
```json
{
  "mcpServers": {
    "ouranix": {
      "command": "C:\\Path\\To\\Ouranix\\ouranix.exe",
      "args": ["mcp-stdio", "--port", "7860"]
    }
  }
}
```

---

## 多工作流并行施工（Multi-Workflow）
* 在 URL 后附加 `?world=<workflow_id>`（例如 `http://127.0.0.1:7860/mcp?world=castle_a` 或 `/sse?world=castle_a`），或在 Stdio 参数加 `--world castle_a`，即可让多个客户端 / CLI / 子 Agent 同时在不同世界里并行施工，互不干扰。
* 保存/续编：点击右上角 **💾 保存** 或调用 `ouranix_save_world`，数据将无损持久化到 `projects/<id>.ouranix`。
