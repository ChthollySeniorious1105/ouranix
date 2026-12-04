# Ouranos v1.2.1 全主流 MCP 客户端 / CLI / Harness 接入指南

启动引擎后，打开实时 3D 视口：**http://127.0.0.1:7860/**  
Ouranos v1.2.1 同时支持 **旗舰模型完整版（49 工具，默认 `/mcp`）** 与 **弱模型引导版（13 工具 + 零硬编码样本 6 工序强制工艺门，`/mcp?profile=weak`）**，互不干扰：

| 模式 / 传输方式 | 端点 / 命令 | 适用模型与客户端 |
| :--- | :--- | :--- |
| **旗舰模式 · Streamable HTTP** | `http://127.0.0.1:7860/mcp` | Claude Opus/Sonnet、Gemini Pro、GPT-5 等旗舰模型（完整 49 工具，零干预） |
| **弱模型模式 · Streamable HTTP（v1.2.1）** | `http://127.0.0.1:7860/mcp?profile=weak` | DeepSeek-Flash、Qwen-Flash、Gemini Flash-Lite、GLM、Llama 等轻量/弱模型（13 精简工具 + 材质中性高精立面 + 零硬编码样本 6 工序强制门禁，见 `configs/weak_model_http_mcp.json`） |
| **弱模型模式 · 一键双击启动（Win）** | `start_artismix_weak.bat`（`--profile weak`） | 适合不支持在 MCP URL 里带 `?profile=weak` 参数的客户端 |
| **Legacy SSE（2024-11-05）** | `http://127.0.0.1:7860/sse`（弱模型：`?profile=weak`） | 旧版 Cursor/Windsurf、Cline/Roo SSE、Cherry Studio SSE、Dify、n8n、Continue |
| **Stdio Bridge** | `ouranos mcp-stdio --port 7860`（弱模型加 `--profile weak`） | Claude Desktop、Zed、Continue 等仅支持 Stdio 的客户端 |

> 命令行随时运行 `ouranos.exe setup all`（macOS：`./ouranos setup all`）或 `ouranos.exe setup <客户端名>` 打印带本机路径的配置片段；也可在 Artismix 左上角抽屉底部直接下拉一键复制。

---

## 1. Claude Code
```bash
claude mcp add --transport http ouranos http://127.0.0.1:7860/mcp
```
或在项目根目录放置 `.mcp.json`（见 `configs/claude_code_.mcp.json`），或 Stdio：
```bash
claude mcp add ouranos -- /path/to/ouranos mcp-stdio --port 7860
```

## 2. OpenAI Codex CLI (`~/.codex/config.toml`)
见 `configs/codex_config.toml`：
```toml
[mcp_servers.ouranos]
url = "http://127.0.0.1:7860/mcp"
```

## 3. Cursor / Windsurf / Trae / Antigravity（通用 `mcpServers`）
见 `configs/universal_http_mcp.json`（若旧版本仅支持 SSE，见 `configs/universal_sse_mcp.json`）：
```json
{
  "mcpServers": {
    "ouranos": {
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
    "ouranos": {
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
    "ouranos": {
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
    "ouranos": {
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
见 `configs/stdio_mcp_bridge.json`（请将 `command` 替换为本机 `ouranos.exe` / `ouranos` 绝对路径）：
```json
{
  "mcpServers": {
    "ouranos": {
      "command": "C:\\Path\\To\\Ouranos-v1.2.1-win64-drmfree\\ouranos.exe",
      "args": ["mcp-stdio", "--port", "7860"]
    }
  }
}
```

---

## 多工作流并行施工（Multi-Workflow）
* 在 URL 后附加 `?world=<workflow_id>`（例如 `http://127.0.0.1:7860/mcp?world=castle_a` 或 `/sse?world=castle_a`），或在 Stdio 参数加 `--world castle_a`，即可让多个不同客户端 / CLI / 子 Agent 同时在不同世界里并行施工，互不干扰！
* 保存/续编：点击右上角 **💾 保存** 或调用 `ouranos_save_world`，数据将无损持久化到 `projects/<id>.ouranos`。
