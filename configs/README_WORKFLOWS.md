# Ouranix 主流 MCP / Pure-TCP 客户端 / CLI 接入指南

启动引擎后，打开实时 3D 视口：**http://127.0.0.1:7860/**  
Ouranix 支持 **完整模式（51 工具：默认 `/mcp` 按需渐进 15 个工具 = 14 核心 + `ouranix_discover_tools`，或 `?profile=full` 展开全部 51 工具）** 与 **弱模型引导版（Pure-TCP NDJSON `127.0.0.1:7861` + 零依赖 `ouranix_tcp.py` SDK + HTTP `/mcp?profile=weak` 回退）**：

| 模式 / 传输方式                        | 端点 / 命令                                                                              | 适用模型与客户端                                                              |
| :------------------------------------- | :--------------------------------------------------------------------------------------- | :---------------------------------------------------------------------------- |
| **完整模式 · Streamable HTTP**         | `http://127.0.0.1:7860/mcp`                                                              | 默认 `progressive` 15 个工具（14 核心 + `ouranix_discover_tools`，`?profile=full` 展开全部 51 工具） |
| **弱模型模式 · Pure-TCP 直连（推荐）** | `tcp://127.0.0.1:7861`（`python ouranix_tcp.py` / `ouranix tcp`）                        | 支持 Python/Shell 的轻量模型；NDJSON 直连，无 MCP Schema 开销                 |
| **弱模型模式 · Streamable HTTP 回退**  | `http://127.0.0.1:7860/mcp?profile=weak`                                                 | 无终端环境的 MCP 客户端（14 精简工具，见 `configs/weak_model_http_mcp.json`） |
| **弱模型启动器（Win / Mac / Linux）**  | `start_ouranix_weak.bat` / `start_ouranix_weak.command` / `./start_ouranix_weak.sh`（`--profile weak --tcp-port 7861`） | 同时拉起 Studio + Pure-TCP `:7861` + 默认 Weak MCP                            |
| **Legacy SSE（2024-11-05）**           | `http://127.0.0.1:7860/sse`（弱模型：`?profile=weak`）                                   | 旧版 SSE 客户端                                                               |
| **Stdio Bridge**                       | `ouranix mcp-stdio --port 7860`（弱模型加 `--profile weak`）                             | Claude Desktop、Zed、Continue 等仅支持 Stdio 的客户端                         |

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
* 在 URL 后附加 `?world=<workflow_id>`（例如 `http://127.0.0.1:7860/mcp?world=castle_a` 或 `/sse?world=castle_a`），或在 Stdio 参数加 `--world castle_a`，即可让多个不同客户端 / CLI / 子 Agent 同时在不同世界里并行施工，互不干扰！
* 保存/续编：点击右上角 **💾 保存** 或调用 `ouranix_save_world`，数据将无损持久化到 `projects/<id>.ouranix`。
