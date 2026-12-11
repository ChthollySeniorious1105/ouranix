# External Rerun Report: <Model / Hardware>

## 基本信息（Environment & Stack）

| 字段 | 填写值 |
| --- | --- |
| **复跑者** | `@your-handle` |
| **日期** | `YYYY-MM-DD` |
| **Ouranix 版本 / Commit** | 例如 `v1.7.0` (`git rev-parse --short HEAD`) |
| **题库** | `examples/tasks/suite_v1`（20 题）或 `tasks/` |
| **模型名称** | 例如 `Claude Sonnet / GPT / DeepSeek / Qwen / Local` |
| **接口与 Profile** | `MCP progressive (15/51)` / `MCP full (51, legacy/debug only)` / `Pure-TCP :7861 (script/eval)` |
| **加载的 Skill** | 例如 `ouranix_weak` 或 `无 Skill（裸跑）` |
| **操作系统 / CPU / RAM / GPU** | 例如 `macOS 15 · Apple M3 · 16 GB · Metal` 或 `Ubuntu 24.04 · 8C · 16 GB · --no-gpu` |
| **覆盖题数** | 例如 `20/20`（如部分覆盖请如实写 `X/20`） |

## 复现命令

```bash
python bench/eval_agents.py \
    --suite examples/tasks/suite_v1 \
    --runs ./manifest.json \
    --out-md ./report.md \
    --out-json ./report.json
```

## 核心结果摘要（来自 `report.json`）

| 指标 | 结果 |
| --- | --- |
| **L0 物理通过** | `X / 20` |
| **L1 谓词通过率** | `XX.X%` (`XXX / 224`) |
| **L0 + L1 双满题数** | `X / 20` |
| **中位耗时 / 工具调用 / Token** | `Xs` / `X calls` / `X tokens`（注明实测/估算/未埋点） |

## 掉分与失败观察（最有价值的部分）

- 哪些题挂在了 L0（例如浮空、封死房、漏顶）？你认为这是引擎 bug、校验器盲区、还是模型规划失误？
- 若触发了可稳定复现的引擎或校验器 bug，欢迎顺手把最小样本放进 [`repro/`](../../repro/README.md)。
