# Ouranix Engineering & Community Roadmap (`TODO.md`)

> 本清单追踪 Ouranix 当前尚未完成的中长期工程重构、社区开放贡献通道，以及明确不做/暂缓的架构边界。已完成的安全加固、测试/CI 体系、`.ouranix` v1–v5 迁移矩阵、文档 Prose Linter、运行期锁序守卫与夜间工作流均已落盘并由 CI 持续守护。
>
> 当前基线（`v1.6.6-test.1` / 稳定基线 `v1.6.5` · `main`）：单 Crate `188,024` 行 Rust（`127` 个文件），`329` 项 Rust 自动化测试（`309` 单元 + `20` 集成，含 `proptest` 属性测试与 `.ouranix` `v1`–`v5` 迁移矩阵；另有 `22` 项 Python 评测/校验单测与 `scripts/test_web_studio.mjs` 前端冒烟/全局守卫），`51` 个原生 MCP 工具（`progressive` 默认暴露 `15` 个工具 = `14` 核心 + `ouranix_discover_tools`），`14` 个弱模型 Pure-TCP 工具。

---

## P1 · 拆分巨石文件与 Cargo Workspace 演进

**现状核查**：当前全引擎仍在单个 Crate 内（`188,024` 行），前 12 个超大源文件全部超过 `3,400` 行，维护与新贡献者上手成本较高：

| 文件 | 行数 | 体积 | 当前单测数 | 建议拆分方向 |
| --- | ---: | ---: | ---: | --- |
| [`src/tcp_weak.rs`](src/tcp_weak.rs) | 5,727 | 221 KB | 17 | `tcp_weak/{mod,protocol,pipe_tx,dispatch,handlers/*}.rs` |
| [`src/import_world.rs`](src/import_world.rs) | 5,134 | 188 KB | 7 | `import_world/{mod,nbt,litematic,sponge,legacy,anvil,transform}.rs` |
| [`src/micro_details/mod.rs`](src/micro_details/mod.rs) | 4,675 | 164 KB | 11 | 按细部家族拆分子模块（门窗、檐口、家具、装饰） |
| [`src/raycast.rs`](src/raycast.rs) | 4,654 | 175 KB | 8 | `raycast/{mod,dda,shading,sheets,block_preview,overlay}.rs` |
| [`src/affordance/mod.rs`](src/affordance/mod.rs) | 4,124 | 141 KB | 10 | 拆分索引构建、词桥检索、面属性推理 |
| [`src/export_mca.rs`](src/export_mca.rs) | 4,092 | 146 KB | 12 | `export/{mca,litematic,schem,nbt_writer,version_compat}.rs` |
| [`src/mods.rs`](src/mods.rs) | 4,040 | 165 KB | 6 | `mods/{mod,jar_loader,blockstate,cache,search,resource_pack}.rs` |
| [`src/weak_mode.rs`](src/weak_mode.rs) | 3,703 | 155 KB | 8 | `weak_mode/{mod,manifest,coach,gate}.rs` |
| [`src/arch_geom.rs`](src/arch_geom.rs) | 3,651 | 143 KB | 5 | 按建筑几何族拆 Roof / Vault / Stair / Interior |
| [`src/botanical.rs`](src/botanical.rs) | 3,511 | 133 KB | 5 | `botanical/{mod,trees,rocks,water,paths_bridges}.rs` |
| [`src/library.rs`](src/library.rs) | 3,475 | 133 KB | 5 | `library/{mod,index,paste_snap,scatter,packs,starter_seeds}.rs` |
| [`src/mod_models.rs`](src/mod_models.rs) | 3,475 | 127 KB | 11 | 拆分 JSON 解析、UV/旋转烘焙、multipart 合成 |

- [ ] **阶段一：Crate 内无行为变更模块化拆分（单文件目标 ≤ 1,500 行）**
  - 优先拆 Top 5：`src/tcp_weak.rs` → `src/import_world.rs` → `src/raycast.rs` → `src/micro_details/mod.rs` → `src/mods.rs`。
  - **执行纪律**：挑选短窗口冻结冲突功能后纯机械拆分，严格遵守“重构 PR 不夹带行为变更”原则；每次拆完必须过 `cargo test --locked` + `cargo clippy --all-targets -- -D warnings`。
- [ ] **阶段二：Cargo Workspace 拆分（降低增量编译耗时与 Bus Factor）**
  - 目标分层：`ouranix-core`（World / Palette / Ops / Audit）、`ouranix-io`（NBT / `.ouranix` / `.litematic` / `.schem` / `.mca`）、`ouranix-render`（Raycast / Mesher / GPU）、`ouranix-mcp`（Schema 注册表 / 协议分发）、`ouranix-server`（HTTP / WS / TCP / 安全中间件）、`ouranix-cli`（主二进制入口）。
  - 优先拆出 `ouranix-io` 与 `ouranix-mcp`（对外边界最清晰、测试复用收益最高）。
- [ ] **阶段三（前置依赖 Workspace 锁抽象完成）：`--cfg loom` 穷举并发交错检测**
  - 当前已在 Debug/测试构建落盘运行期锁序断言与 `parking_lot` 死锁探测（[`src/lock_order.rs`](src/lock_order.rs)）；Workspace 拆分并抽离 `world` / `library` / `mods` / `decisions` / `workflows` / `region_locks` 轻量锁抽象后，补充独立 `--cfg loom` 穷举模型检测。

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
