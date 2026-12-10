# Ouranix Engineering & Community Roadmap (`TODO.md`)

> 这里记录 Ouranix 后续的工程计划、社区贡献入口以及明确不改的边界。之前列出的 P0–P5 项（安全加固、12 个大文件拆分 + 4-Crate Workspace + `--cfg loom` 并发检测、属性测试/供应链审计/v1–v5 迁移矩阵、文档数字检查、锁序守卫与夜间工作流、5 个零 Rust 社区目录）都已合入主线并接入 CI。
>
> 当前基线（`v1.6.7` · `main`）：4-Crate Cargo Workspace（`ouranix` + `crates/ouranix-core` + `crates/ouranix-io` + `crates/ouranix-mcp`），`201` 个 `.rs` 源码文件（共 `7.10 MB`，除 `src/craft_eval/fixer.rs` 随门禁补强涨至 `2,104` 行外其余已拆分模块均 ≤ `1,500` 行），`356` 项 Rust 自动化测试（含 `proptest`、`.ouranix` `v1`–`v5` 迁移矩阵、`--cfg loom` 并发检测与 `ouranix update` 测试；另有 `22` 项 Python 单测和 `scripts/test_web_studio.mjs` 前端检查），`51` 个原生 MCP 工具（`progressive` 默认暴露 `15` 个工具 = `14` 核心 + `ouranix_discover_tools`），`14` 个弱模型 Pure-TCP 工具。

---

## v1.6.7 审计后待办清单（校准 · 评测 · 拆分 · 定位边界）

> 目标：在发布公开对比/自检审计报告及下一阶段大版本前，优先消除独立校验器误杀与双重标准问题、补齐第三方复跑与 L3 盲评实证，并继续消化剩余大文件技术债。

### P0 · 发布公开审计前必须先修的评测校准 Bug

- [ ] **修复 `bench/verify.py` 中 `material_family()` 单次 `break` 导致的材质族误杀**：
  - 改为两段式剥离（先剥 `_stairs` / `_slab` / `_wall` / `_fence` / `_fence_gate` / `_door` / `_trapdoor` 等形态后缀，再剥 `_bricks` / `_brick` / `_tiles` / `_tile` / `_planks` 等材质后缀并统一复数），解决 `stone_bricks`（→ `stone`）与 `stone_brick_stairs`（→ `stone_brick`）、`bricks` 与 `brick_stairs`、`deepslate_bricks` 与 `deepslate_brick_stairs` 互相判裂的问题；
  - 修复后重跑 `bench/eval_agents.py`，复核 `Gemini 4 Neon Xhigh` 在 `T04` / `T06` / `T10` / `T15` / `T16` 上 `R04_coherent_palette` 的真实通过率。
- [ ] **修复 `bench/verify.py` 中 `vertical_tower_landmark` 双塔全局包围盒误杀**：
  - 在 `crown_band_height` 层先按连通分量聚出单座塔冠，再逐塔检测 `cdx` / `cdz <= max_crown_span`，避免 `T20_fortified_gatehouse` 这类对称双塔城门因门洞跨度拉宽超出 `18` 格而被误判失败。
- [ ] **对齐 Rust 引擎审计（`craft_eval`）与 Python `bench/verify.py` 的 L0 门禁口径**：
  - 排查 `T01_canal_station`（Rust 审计报 `0 BLOCK`，但 `verify.py` 抓出 `1` 簇 `2` 格浮空 `copper_lantern` 导致 `engine_audit_agreement: false`），补齐小型灯饰悬空检测或同步判定边界；
  - 排查 `T15_hillside_terraced_winery` 与 `T17_byzantine_bathhouse`（Rust 审计报阻断级 `UNREACHABLE_SEALED_INTERIOR`，但 `verify.py` 放过 L0），统一室外可达性与密闭腔室定义，消除预览图红标与评测矩阵打架现象。

### P1 · 评测可信度、成本埋点与旗舰栈约束

- [ ] **补齐 Token 成本真实遥测（消除 `tokens: uninstrumented`）**：在 `bench/eval_agents.py` 与 `manifest.json` 流程中接入请求/响应 Token 统计，使 `Pure-TCP (weak)` 与 `MCP HTTP progressive (15/51)` 的调用回合及真实费用可横向对比。
- [ ] **完成 `suite_v1` 全量 20 题 L3 人类偏好盲评（消除 `PENDING (0 votes)`）**：产出全套 20 题盲评图对（不限于精选 6 组展示图），运行 `decision_choices.jsonl` 与 `--pairwise` 计算 Wilson 95% 置信区间胜率。
- [ ] **征集至少 2 份外部第三方独立复跑报告合入 `bench/reports/`**：改变目前仅靠作者自跑（`rubric_blind_author_run`）的局面，明确附带复跑命令与失败用例留档。
- [ ] **重评估 `LOCAL_MATERIAL_NOISE`（单 `16×16` 区块 `> 18` 种方块）告警阈值与提示权重**：当前 `DeepSeek Flash` 与 `Gemini 4 Neon Xhigh` 均高频触发该提示；考虑将其从裸 `base_name` 去重数量改为基于“材质族数量 + 空间连续率（`material_continuity_pct`）”综合告警，减少对精细内饰/多变体建筑的误报噪音。

### P2 · 代码单体拆分与仓库/发布通道治理

- [ ] **继续拆分超长源码（PR #5 合入后共 `201` 个 `.rs`、约 `7.10 MB`，基线已同步至 `v1.6.7`）**：
  - 重拆唯一仍超过 `1,500` 行的单文件：`src/craft_eval/fixer.rs`（`2,104` 行）；
  - 分批拆分或数据外置剩余 `> 100 KB` 的 8 个源码文件：`src/studio_render.rs`（`118.4 KB`）、`src/world.rs`（`116.9 KB`）、`src/micro_details/catalog_data.rs`（`114.8 KB`）、`src/projects.rs`（`107.8 KB`）、`src/mesher.rs`（`104.3 KB`）、`src/morphogen.rs`（`103.8 KB`）、`src/affordance/hero_data.rs`（`103.2 KB`）、`src/mcp/tool_camera.rs`（`103.0 KB`）。
- [ ] **清理版本 Tag 与迭代归档信号**：清理无对应 Release 的孤立 `v1.6.5` Tag；由于不稳定测试版 Release 会定期清理防误下，建议保留简要 `CHANGELOG.md` 版本演进摘要，避免外部审阅误判仓库迭代历史过短。

### P3 · 产品边界显性声明与对外文档补充

- [ ] **在 README / 对外文档补充「不做游戏内实时 Mod MCP / 原生基岩版 `.mcstructure` 直出」边界说明**：明确游戏内实时施工归属 `SmartBuilder` 等客户端 Mod 赛道、基岩版结构可走 Chunker 转换，避免与版本强绑定；同时明确不做 YSM 建模、Mod 编写、光影与皮肤工具。
- [ ] **校准公开技术对照中的材质合规描述**：只客观说明 Ouranix 自身零版权贴图分发及 EULA 授权后从 Mojang 官方清单校验 SHA-1 下载 `client.jar` 的实现机制，不对同赛道其他开源/独立工具做无实证的贴图违规推定。

---

## 后续 Workspace 拆分计划

目前已经先拆出 3 个无环叶 Crate（`crates/ouranix-core`、`crates/ouranix-io`、`crates/ouranix-mcp`），后续有空窗期再按需拆上层模块：

- [ ] 把渲染相关模块（`src/raycast/`、`src/mesher.rs`、`src/gpu/`、`src/studio_render.rs`）拆为 `crates/ouranix-render`。
- [ ] 把 HTTP / WS / Pure-TCP 服务层（`src/server/`、`src/tcp_weak/`）和 CLI 入口（`src/main.rs`）拆为 `crates/ouranix-server` 与 `crates/ouranix-cli`。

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

以下四项为**有意为之的架构与产品边界**，请勿作为 Bug 提交修改 PR：

1. **本地默认无鉴权（不改）**：`ouranix serve` 默认仅绑定 `127.0.0.1` 并强制校验精确回环 `Host` 与同源 `Origin`（防 DNS Rebinding / CSRF），本地桌面免密体验是设计目标，已在 [`docs/SECURITY.md`](docs/SECURITY.md) 明确声明。
2. **`op_id` 幂等账本保持纯内存态（不改）**：[`src/mcp/mutation.rs`](src/mcp/mutation.rs) 明确声明 `MutationLedger` 非跨重启持久化 WAL；进程重启后由调用方读取最新 `revision` 并带 `expected_revision` 重试，无需引入复杂本地事务日志。
3. **Rust 侧 3 处 NBT 编解码（结构性暂不动）& Python 校验器永不合并**：
   - Rust 内部几处轻量 NBT 读写实现属于维护成本而非功能缺陷，推迟到下次存储格式重大升级时再统一，避免无收益的大重构引入回归；
   - [`bench/verify.py`](bench/verify.py) 的纯 Python 独立 NBT 解码器是**刻意与 Rust 引擎物理隔离的独立裁判（Oracle）**，**永远不要**将其替换为调用 Ouranix 内部解码或与引擎合并。
4. **不做游戏内实时 Mod MCP / 原生基岩版 `.mcstructure` 直出及外延周边工具（不改）**：
   - 游戏内实时联机施工归属 `SmartBuilder` 等客户端 Mod 赛道，Ouranix 专注离线可审计、可回滚、可批量写回的建筑体素引擎，避免与 Minecraft 客户端版本及 Mod 加载器强绑定；
   - 基岩版结构可通过 Chunker 等通用工具由 `.litematic` / `.schem` / `.mca` 转换，不另行维护原生 `.mcstructure` 直出；同时明确不做 YSM 建模、Mod 编写、光影与皮肤制作工具。
