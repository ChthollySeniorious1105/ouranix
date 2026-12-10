# Ouranix Engineering & Community Roadmap (`TODO.md`)

> 本清单追踪 Ouranix 当前的长期演进方向、社区开放贡献通道，以及明确不做/暂缓的架构边界。此前规划的安全加固（P0）、12 个巨石文件模块化拆分 + 4-Crate Cargo Workspace + `--cfg loom` 并发模型检测（P1）、测试密度/属性测试/供应链审计/v1–v5 迁移矩阵（P2）、文档 Prose Linter（P3）、运行期锁序守卫与夜间工作流（P4）、5 个零 Rust 社区贡献目录（P5）均已落盘并由 CI 持续守护。
>
> 当前基线（`v1.6.6` · `main`）：4-Crate Cargo Workspace（`ouranix` + `crates/ouranix-core` + `crates/ouranix-io` + `crates/ouranix-mcp`），全部 12 个超大逻辑模块已拆至单文件 ≤ 1,500 行，`335` 项 Rust 自动化测试（含 `proptest` 属性测试、`.ouranix` `v1`–`v5` 迁移矩阵与 `--cfg loom` 穷举并发检测；另有 `22` 项 Python 评测/校验单测与 `scripts/test_web_studio.mjs` 前端冒烟/全局守卫），`51` 个原生 MCP 工具（`progressive` 默认暴露 `15` 个工具 = `14` 核心 + `ouranix_discover_tools`），`14` 个弱模型 Pure-TCP 工具。

---

## 中长期 Workspace 进一步演进（按需推进，非阻断）

当前已完成首批无环叶 Crate 抽离（`crates/ouranix-core`、`crates/ouranix-io`、`crates/ouranix-mcp`），后续可在功能稳定窗口期按需继续拆出更上层 Crate：

- [ ] 将渲染管线（`src/raycast/`、`src/mesher.rs`、`src/gpu/`、`src/studio_render.rs`）按需抽离为 `crates/ouranix-render`。
- [ ] 将 HTTP / WS / Pure-TCP 服务层（`src/server/`、`src/tcp_weak/`）与 CLI 入口（`src/main.rs`）按需拆分为 `crates/ouranix-server` + `crates/ouranix-cli`。

---

## 社区开放贡献目录（长期开放，无需会 Rust 也能参与）

以下 5 个贡献入口与视频归档已建立对应说明、模板与 CI 存在性守卫，欢迎社区直接提 PR：

| 贡献方向 | 目录 / 索引 | 需要提交什么 | 门槛 |
| --- | --- | --- | --- |
| **建筑案例展示** | [`showcase/`](showcase/README.md) | 1 张实拍图（推荐外链或压缩版）+ 委托原文 + 明确署名与授权 | 零代码 |
| **最小 Bug 复现** | [`repro/`](repro/README.md) | 最小局部结构切片（`< 200 KB`）/ `.recipe.json` + 模组链接与 SHA-256（禁传 `.jar` 与大图）+ 期望 vs 实际行为 | 零代码（极高价值） |
| **外部盲测题库** | [`tasks/`](tasks/README.md) | 1 份真实委托 + 8–12 条 `verify.py` 二值谓词 JSON（防过拟合死门槛） | 地图作者/建筑师友好 |
| **建筑风格 Skill** | [`skills/`](skills/README.md) | 一种建筑风格的方法论纯文本 `SKILL.md` + 至少 1 组自证跑通的示例/截图或 `verify.py` 记录 | 最低门槛纯文本 |
| **外部第三方复跑** | [`bench/reports/`](bench/reports/README.md) | 在自己机器/模型上独立跑 20 题或 1M 性能基准的原始报告（欢迎掉分数据） | 运行一条 Python 命令 |
| **审计 → 修复视频归档** | [`docs/VIDEOS.md`](docs/VIDEOS.md) | 2–3 分钟真实排障/修复视频链接 + 版本/Commit + 可复现产物路径 | 创作者/玩家友好 |

---

## 明确不做与暂缓边界（Intentional Non-Goals & Deferred Structural Work）

以下三项为**有意为之的架构边界**，请勿作为 Bug 提交修改 PR：

1. **本地默认无鉴权（不改）**：`ouranix serve` 默认仅绑定 `127.0.0.1` 并强制校验精确回环 `Host` 与同源 `Origin`（防 DNS Rebinding / CSRF），本地桌面免密体验是设计目标，已在 [`docs/SECURITY.md`](docs/SECURITY.md) 明确声明。
2. **`op_id` 幂等账本保持纯内存态（不改）**：[`src/mcp/mutation.rs`](src/mcp/mutation.rs) 明确声明 `MutationLedger` 非跨重启持久化 WAL；进程重启后由调用方读取最新 `revision` 并带 `expected_revision` 重试，无需引入复杂本地事务日志。
3. **Rust 侧 3 处 NBT 编解码（结构性暂不动）& Python 校验器永不合并**：
   - Rust 内部几处轻量 NBT 读写实现属于维护成本而非功能缺陷，推迟到下次存储格式重大升级时再统一，避免无收益的大重构引入回归；
   - [`bench/verify.py`](bench/verify.py) 的纯 Python 独立 NBT 解码器是**刻意与 Rust 引擎物理隔离的独立裁判（Oracle）**，**永远不要**将其替换为调用 Ouranix 内部解码或与引擎合并。
