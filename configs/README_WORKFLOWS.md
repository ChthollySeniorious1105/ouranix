# Ouranix v1.2.4 全主流 MCP / Pure-TCP 客户端 / CLI / Harness 接入指南

启动引擎后，打开实时 3D 视口：**http://127.0.0.1:7860/**  
Ouranix v1.2.4 同时支持 **旗舰模型完整版（49 工具，默认 `/mcp`）** 与 **弱模型引导版（Pure-TCP NDJSON `127.0.0.1:7861` + 零依赖 `ouranix_tcp.py` SDK + HTTP `/mcp?profile=weak` 回退，零硬编码样本）**，互不干扰：

| 模式 / 传输方式 | 端点 / 命令 | 适用模型与客户端 |
| :--- | :--- | :--- |
| **旗舰模式 · Streamable HTTP** | `http://127.0.0.1:7860/mcp` | Claude Opus/Sonnet、Gemini Pro、GPT-5 等旗舰模型（完整 49 工具，零干预） |
| **弱模型模式 · Pure-TCP 直连（v1.2.4 推荐）** | `tcp://127.0.0.1:7861`（`python ouranix_tcp.py` / `ouranix tcp`） | DeepSeek-Flash、Qwen-Flash、Gemini Flash-Lite、GLM 等支持 Python/Shell 的弱模型（零 MCP Schema 开销、实时同步 Ouranix Studio 3D 视口、`part_id` 精确锚点、`parts_color` 诊断视图、`auto_repair` 确定性自愈、`receipt.v2` 三态回报） |
| **弱模型模式 · Streamable HTTP 回退** | `http://127.0.0.1:7860/mcp?profile=weak` | 无终端环境的纯 MCP 客户端（13 精简工具 + 零硬编码样本 6 工序强制门禁，见 `configs/weak_model_http_mcp.json`） |
| **弱模型模式 · 一键双击启动（Win/Mac）** | `start_ouranix_weak.bat` / `.command`（`--profile weak --tcp-port 7861`） | 同时拉起 Ouranix Studio + Pure-TCP `:7861` + 默认 Weak MCP |
| **Legacy SSE（2024-11-05）** | `http://127.0.0.1:7860/sse`（弱模型：`?profile=weak`） | 旧版 Cursor/Windsurf、Cline/Roo SSE、Cherry Studio SSE、Dify、n8n、Continue |
| **Stdio Bridge** | `ouranix mcp-stdio --port 7860`（弱模型加 `--profile weak`） | Claude Desktop、Zed、Continue 等仅支持 Stdio 的客户端 |

> 命令行随时运行 `ouranix.exe setup all`（macOS：`./ouranix setup all`）或 `ouranix.exe setup <客户端名>` 打印带本机路径的配置片段；也可在 Ouranix Studio 左上角抽屉底部直接下拉一键复制。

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
      "command": "C:\\Path\\To\\Ouranix-v1.2.4-win64-drmfree\\ouranix.exe",
      "args": ["mcp-stdio", "--port", "7860"]
    }
  }
}
```

---

## 多工作流并行施工（Multi-Workflow）
* 在 URL 后附加 `?world=<workflow_id>`（例如 `http://127.0.0.1:7860/mcp?world=castle_a` 或 `/sse?world=castle_a`），或在 Stdio 参数加 `--world castle_a`，即可让多个不同客户端 / CLI / 子 Agent 同时在不同世界里并行施工，互不干扰！
* 保存/续编：点击右上角 **💾 保存** 或调用 `ouranix_save_world`，数据将无损持久化到 `projects/<id>.ouranix`。
