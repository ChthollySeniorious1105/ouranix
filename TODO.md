# Ouranix Engineering & Community Roadmap (`TODO.md`)

> 本清单追踪 Ouranix 当前最核心的工程债务、安全加固、测试与 CI 体系补齐，以及低门槛社区贡献通道。所有条目均附精确代码定位与可验收标准；每项完成后请同步勾选并补充测试/文档证据。
>
> 当前基线（`v1.6.6-test.1` / 稳定基线 `v1.6.5` · `main`）：单 Crate `185,828` 行 Rust（`126` 个文件），`276` 项 Rust 自动化测试（`265` 单元 + `11` 集成，约 `1.49` tests/kLOC；另有 `22` 项 Python 评测/校验单测），`51` 个原生 MCP 工具（`progressive` 默认暴露 `15` 个 = `14` 核心 + `ouranix_discover_tools`），`14` 个弱模型 Pure-TCP 工具。

---

## P0 · 远程鉴权与数据可靠性加固

### 0.1 远程鉴权安全收紧（消除 `?token=` 查询参数泄漏）
- [x] **API / MCP / SSE / WebSocket 强制 Header/Cookie-Only（已落地）**
  - 已从 [`src/server/security.rs`](src/server/security.rs) `request_has_valid_token()` 移除 `?token=` 鉴权分支；向 `/api/*`、`/mcp`、`/sse`、`/ws` 传 `?token=` 直接返回 `401 Unauthorized` + `Deprecation: true` + `Warning: 299` + `QUERY_TOKEN_DEPRECATED`。
  - 旧浏览器入口 `GET /?token=` / `GET /manual?token=` 已标记 `Deprecation: true` + `Warning: 299` 与 `stderr` 告警（保持 303 剥离防历史残留），并在 [`docs/SECURITY.md`](docs/SECURITY.md) 与 [`src/server/tests.rs`](src/server/tests.rs) 固化回归测试。
- [x] **明文 Token 落盘文件权限检查与启动告警（已落地）**
  - [`src/env_config.rs`](src/env_config.rs) `save_auth_token_to_configs()` 在 Unix 强制 `0600`（失败时显式告警），新增 `audit_plaintext_token_file()` 并在 [`src/main.rs`](src/main.rs) 启动加载磁盘 `.env` / `configs/ouranix.env` Token 时输出 `[Ouranix SECURITY WARN]`（Unix 若权限宽于 `0600` 额外点名要求 `chmod 600`）。
- [ ] **浏览器首登进一步演进为一次性短 TTL Exchange Code**
  - 后续以 `POST /api/auth/exchange` 或短 TTL 单次消费 `/?code=<one_time_nonce>` 彻底移除已废弃的 `/?token=` 兼容路径。

### 0.2 大编辑撤销保底、未知方块实体与并发预览回归（已落地）
- [x] **单次超大编辑绝不把自己挤出撤销历史 + 2M 方块 fill 撤销测试**
  - [`src/world.rs`](src/world.rs)：支持可测 `max_undo_bytes`、解压失败显式错误日志，并在 `test_giant_2m_block_fill_never_evicts_itself_and_undoes_cleanly` 中实测 `2,000,000` 方块 `op_fill_box`（即使在 64 字节极限预算下也不挤出自身，撤销 100% 逐位恢复体素 SHA-256 与方块实体，重做无损）。
  - [`src/mcp/mutation.rs`](src/mcp/mutation.rs)：修复 `dry_run` 预览在 `undo_stack` 已满或大编辑触发淘汰时漏回滚并挤掉原有历史的隐患（隔离预览栈并全量回滚）。
- [x] **未知 / 模组方块实体原始 NBT 无损透传 + 异常 BE 显式上报**
  - [`src/world.rs`](src/world.rs) / [`src/import_world.rs`](src/import_world.rs) / [`src/export_mca.rs`](src/export_mca.rs)：新增 `RawNbtValue` 与 `BlockEntityData::{raw_id, raw_nbt}`，对未知模组 BE（如 `create:mechanical_mixer`）与非结构化原版 BE（如 `minecraft:beacon`）跨 `.ouranix` / `.mca` / `.litematic` / `.schem` / 原版 `.nbt` 全链路无损透传；`ImportWorldReport` 显式上报 `block_entities_loaded`、`unknown_block_entities_preserved` 与 `dropped_block_entities`（不再静默消失）。
- [x] **并发预览后外部写入拒收回归测试**
  - [`src/mcp/mutation.rs`](src/mcp/mutation.rs)：新增 `test_concurrent_preview_then_external_write_rejects_commit_and_preserves_full_undo`，验证 Agent A `dry_run` 预览后 Agent B 并发写入，Agent A 持旧 `expected_revision` 提交必定触发 `REVISION_CONFLICT` 且零污染。
- [x] **子体素 / Copycat 镜像翻面与 `1.20.1` → `1.21.11`/`26.3` 多版本 Fixture 验证与修复**
  - [`src/import_world.rs`](src/import_world.rs)：新增 3 组 Fixture（`create:copycat_step` 内部 `Material`、`copycats:copycat_byte` 八分体 `material_data` 键、原版楼梯/门/活板门/斜坡与弯道铁轨），定位并修复了镜像/旋转时内部 `Material`、`material_data` 方向键与铁轨 `shape` 未同步翻转的真实 Bug。

---

## P1 · 拆分巨石文件与 Cargo Workspace 演进

**现状核查**：当前全引擎挤在单个 Crate 内（`185,828` 行），前 12 个超大源文件全部超过 `3,200` 行，维护与新贡献者上手成本极高：

| 文件 | 行数 | 体积 | 当前单测数 | 建议拆分方向 |
| --- | ---: | ---: | ---: | --- |
| [`src/tcp_weak.rs`](src/tcp_weak.rs) | 5,249 | 203 KB | 6 | `tcp_weak/{mod,protocol,pipe_tx,dispatch,handlers/*}.rs` |
| [`src/import_world.rs`](src/import_world.rs) | 5,106 | 187 KB | 7 | `import_world/{mod,nbt,litematic,sponge,legacy,anvil,transform}.rs` |
| [`src/raycast.rs`](src/raycast.rs) | 4,654 | 175 KB | 8 | `raycast/{mod,dda,shading,sheets,block_preview,overlay}.rs` |
| [`src/micro_details/mod.rs`](src/micro_details/mod.rs) | 4,432 | 156 KB | 5 | 按细部家族拆分子模块（门窗、檐口、家具、装饰） |
| [`src/mods.rs`](src/mods.rs) | 4,040 | 165 KB | 6 | `mods/{mod,jar_loader,blockstate,cache,search,resource_pack}.rs` |
| [`src/affordance/mod.rs`](src/affordance/mod.rs) | 3,985 | 137 KB | 4 | 拆分索引构建、词桥检索、面属性推理 |
| [`src/export_mca.rs`](src/export_mca.rs) | 3,731 | 133 KB | 4 | `export/{mca,litematic,schem,nbt_writer,version_compat}.rs` |
| [`src/weak_mode.rs`](src/weak_mode.rs) | 3,703 | 155 KB | 8 | `weak_mode/{mod,manifest,coach,gate}.rs` |
| [`src/arch_geom.rs`](src/arch_geom.rs) | 3,651 | 143 KB | 5 | 按建筑几何族拆 Roof / Vault / Stair / Interior |
| [`src/botanical.rs`](src/botanical.rs) | 3,511 | 133 KB | 5 | `botanical/{mod,trees,rocks,water,paths_bridges}.rs` |
| [`src/library.rs`](src/library.rs) | 3,475 | 133 KB | 5 | `library/{mod,index,paste_snap,scatter,packs,starter_seeds}.rs` |
| [`src/mod_models.rs`](src/mod_models.rs) | 3,249 | 119 KB | 3 | 拆分 JSON 解析、UV/旋转烘焙、multipart 合成 |

- [ ] **阶段一：Crate 内无行为变更模块化拆分（单文件目标 ≤ 1,500 行）**
  - 优先拆 Top 5：`src/tcp_weak.rs` → `src/import_world.rs` → `src/raycast.rs` → `src/micro_details/mod.rs` → `src/mods.rs`。
  - **执行纪律**：挑选短窗口冻结冲突功能后纯机械拆分，严格遵守“重构 PR 不夹带行为变更”原则；每次拆完必须过 `cargo test --locked` + `cargo clippy --all-targets -- -D warnings`。
- [ ] **阶段二：Cargo Workspace 拆分（降低增量编译耗时与 Bus Factor）**
  - 目标分层：`ouranix-core`（World / Palette / Ops / Audit）、`ouranix-io`（NBT / `.ouranix` / `.litematic` / `.schem` / `.mca`）、`ouranix-render`（Raycast / Mesher / GPU）、`ouranix-mcp`（Schema 注册表 / 协议分发）、`ouranix-server`（HTTP / WS / TCP / 安全中间件）、`ouranix-cli`（主二进制入口）。
  - 优先拆出 `ouranix-io` 与 `ouranix-mcp`（对外边界最清晰、测试复用收益最高）。

---

## P2 · 测试密度提升、测试种类扩展与 CI 加固

### 2.1 稀疏大模块与前端回归补齐（核心 Rust 模块目标 ≥ 3 tests/kLOC）
- [ ] [`src/tcp_weak.rs`](src/tcp_weak.rs)（5,249 行 / 6 单测，目标 ≥ 16）：补齐协议解析、每类指令分发、并发连接限流、超时断连、权限/区域锁与每条导出指令门禁单测。
- [ ] [`src/mod_models.rs`](src/mod_models.rs)（3,249 行 / 3 单测，目标 ≥ 10）：补齐父模型循环引用防护、UV 旋转/镜像、multipart 条件组合与缺纹理降级测试。
- [ ] [`src/export_mca.rs`](src/export_mca.rs)（3,731 行 / 4 单测，目标 ≥ 12）：补齐大调色板跨 `u64` 位宽打包、`1.20.1`/`1.21.11`/`26.3` 方块降级矩阵、边界负坐标区块与空世界导出测试。
- [ ] [`src/affordance/mod.rs`](src/affordance/mod.rs)（3,985 行 / 4 单测）与 [`src/micro_details/mod.rs`](src/micro_details/mod.rs)（4,432 行 / 5 单测）：补齐中英双语检索回退、高细部边界不越界与零浮空测试。
- [ ] **补齐 `web/` 前端 Studio 自动化冒烟与全局依赖守卫测试**：覆盖 [`web/js/studio.js`](web/js/studio.js)、[`web/js/i18n.js`](web/js/i18n.js) 及跨文件全局钩子校验，防止新增或拆分的脚本模块漏判 `typeof` 导致运行时报错。

### 2.2 扩充测试种类（不止于常规 Debug 单元测试）
- [ ] **夜间/核心子集启用 `cargo test --release --locked`**
  - **原因**：Debug 模式默认开启整数溢出检查（`overflow-checks = true`），Release 模式关闭溢出检查并启用激进优化；体素坐标换算、区块索引移位、位压缩打包、DDA 光线步进与高度图算术的潜在环绕/溢出差异**只有在 Release 下才会暴露**。
  - **节奏边界**：为避免阻塞日常 PR 反馈，日常 CI 对核心纯数值/并发确定性测试（如 [`tests/determinism_parallel.rs`](tests/determinism_parallel.rs) 的 `RAYON_NUM_THREADS=1` vs `16`）跑 Release，完整 `OURANIX_NO_AUTO_MC_JAR=1 cargo test --release --locked` 放进夜间定时 Workflow。
- [ ] **CI 接入供应链与许可证审计：`cargo deny` + `cargo audit`**
  - 在仓库根目录新增 `deny.toml`（检查开源许可证兼容性与 AGPL-3.0 边界、重复依赖、已知 CVE、禁止未知 crates 来源）。
  - 在 [`.github/workflows/ci.yml`](.github/workflows/ci.yml) 中加入 `cargo deny check` 与 `cargo audit`（并配置每周定时巡检，及时感知上游 RustSec 公告）。
- [ ] **引入基于属性的随机测试（Property-Based Testing / `proptest`）**
  - 针对纯函数核心补齐代数不变式：`transform_local_xz` / `transform_block_spec` 连续旋转 4 次等于恒等、连续两次镜像等于恒等；NBT VarInt 与 Litematica 位压缩编解码互逆；`apply_palette_remap` 保留全部 blockstate 属性；`sanitize_*` 路径/ID 清洗永不产生穿越序列。
- [ ] **覆盖率可观测性（`cargo llvm-cov`）**
  - 在 CI 中定期生成按模块分组的覆盖率报告，直观追踪大模块盲区。

### 2.3 `.ouranix` `formatVersion` 迁移回归矩阵（v1 → v5，防“老工程打不开”）
**现状核查**：[`src/projects.rs`](src/projects.rs) 目前通过魔数 `OUR2`（旧无群系）与 `OUR3` + 9 段顺序追加的可选长度前缀 JSON 尾部（方块实体、空间标注 `v0.5.0`、展示实体 `v0.8.0`、目标版本/模组加载器 `v0.9.0`、内嵌自定义头颅 `v1.0.10`、原版装饰实体 `v1.4.2`、命名部件 `v1.5.0+`、设计分支 `v1.5.7+`、RefSpec `v1.5.11+`）维持向后兼容，但缺少显式 `formatVersion` 头与冻结的逐版本二进制 Fixture 回归测试。

- [ ] **在 `tests/fixtures/ouranix_compat/` 固化 `v1`–`v5` 每版一个最小可验证 Fixture**
  - `v1_our2_legacy.ouranix`：纯 `OUR2` 无群系、无尾部老快照。
  - `v2_our3_minimal.ouranix`：`OUR3` 含群系但 0 个可选 JSON 尾部。
  - `v3_our3_entities_heads.ouranix`：`OUR3` 含 BlockEntities + Annotations + DisplayEntities + `mc_version` + Embedded Custom Heads（截断在 `v1.0.10` 时代）。
  - `v4_our3_parts_variants_refspec.ouranix`：当前 `v1.6.x` 完整 9 尾部（含 VanillaEntities + Named Parts + Variants + RefSpec）。
  - `v5_tlv_versioned.ouranix`：规划中的显式 `formatVersion` + Tagged TLV 扩展容器（支持前向跳过未知 Tag，彻底摆脱顺序尾部耦合）。
- [ ] **新增 `tests/ouranix_format_migration.rs` 矩阵集成测试**
  - 断言全部 `v1`→`v5` Fixture 均能零报错打开、方块/群系/实体/元数据无损还原，且重新保存后再读出字段不丢失；同时测试截断/未知高版本魔数返回清晰可读错误而非 panic。

---

## P3 · 文档数字与口径全篇 Lint（扩展 `scripts/check_docs_sync.py` 至 Prose）

**现状核查**：[`scripts/check_docs_sync.py`](scripts/check_docs_sync.py) 目前主要校验 `src/mcp/manifest.json` 长度、`49/50` 旧数字黑名单，以及 E2E 脚本中的 `assert len(prog_tools) == 15`，**尚未对正文 prose 做系统化数字一致性检查**。例如当前仓库正文仍存在口径差异：
- [`docs/DESIGN.md`](docs/DESIGN.md) 写 `progressive（默认 /mcp，15 工具）`；
- [`README.md`](README.md) 与 [`README.zh-CN.md`](README.zh-CN.md) 写 `14 core tools + ouranix_discover_tools` / `14 核心工具 + ouranix_discover_tools`（虽然 `14 + 1 = 15`，但读者易困惑，且修改核心工具数时 prose 极易漂移）。

- [ ] **统一全仓 Progressive / Full / Weak / Skills / TODO 正文数字口径**
  - 统一表述为：`15 tools (14 core + ouranix_discover_tools)` / `15 个工具（14 核心 + ouranix_discover_tools）`，覆盖 `README.md`、`README.zh-CN.md`、`docs/DESIGN.md`、`docs/MANUAL.md`、`docs/CONTRIBUTING.md`、`web/manual.html`、`llms.txt`、`configs/README_WORKFLOWS.md`，并同步校准 `TODO.md` 基线计数。
- [ ] **扩展 [`scripts/check_docs_sync.py`](scripts/check_docs_sync.py) 新增 Prose Number Linter**
  - 从代码唯一真相源动态读取全部关键数字：`FULL_TOOLS`（`src/mcp/manifest.json` = `51`）、`PROGRESSIVE_TOTAL`（`src/mcp/protocol.rs` `PROGRESSIVE_CORE_TOOLS + 1` = `15`）、`PROGRESSIVE_CORE`（`14`）、`WEAK_TOOLS`（`src/weak_mode.rs` = `14`）、`BUILTIN_SKILLS`（`scripts/build_skills.py` = `12`）、`CONTRACT_VERSION`（`src/mcp/registry.rs`）。
  - 扫描上述全部文档与 HTML 正文，只要出现与真相源矛盾的 `progressive` 工具数、弱模式工具数、Skill 数量或旧合同版本号，CI 立即 fail 并指出精确文件名与行号。

---

## P4 · 夜间验证与长期可靠性（Loom、Nightly Fuzz、E2E 视频归档）

- [ ] **锁序守卫与后置 `loom` 模型检测（前置依赖 P1 锁抽象完成）**
  - **近期落地（无需等拆分）**：先在 Debug / 测试构建启用锁层级运行时断言与 `parking_lot` 死锁探测，守卫 [`docs/CONTRIBUTING.md`](docs/CONTRIBUTING.md) 第 3 条不变式（严禁持 `world` 锁再抢 `library` 锁，严禁持 `world` 锁做磁盘 I/O）。
  - **远期演进（P1 Workspace 拆分后）**：对 `world` / `library` / `decisions` / `session` / `workflows` / `region_locks` 抽象轻量锁守卫层，并在独立 `--cfg loom` 下跑穷举并发交错测试。
- [ ] **Fuzz Corpus 夜间定时跑（Nightly Scheduled Workflow）**
  - 仓库 [`fuzz/fuzz_targets/`](fuzz/fuzz_targets/) 已有 `fuzz_nbt.rs`、`fuzz_schem.rs`、`fuzz_zip.rs` 三个目标，目前 CI 仅跑单元测试烟雾检查。
  - 新增 `.github/workflows/nightly-fuzz.yml`（每日凌晨 `cron` 触发），在 nightly Rust 下用 `cargo-fuzz` 对 3 个目标各跑固定时间预算，持久化缓存最小化语料库（`corpus/`），并在命中新 crash/OOM/timeout 时自动上传复现输入 artifact 并报警。
- [ ] **E2E 演示与“审计 → 修复”视频链接归档**
  - 建立结构化视频索引（记录版本号、Commit SHA、对应 `.recipe.json` / `.litematic`、B 站 / YouTube 链接、实拍/排障要点，例如“24 个屋顶针孔 3 步修复”“封死房间可达性排查”“Create 模组方块防悬空”），方便用户和贡献者按主题回溯对照。

---

## P5 · 社区开放贡献目录（无需会 Rust 也能直接参与）

以下 5 个贡献入口已建立对应说明与提交模板，欢迎社区直接提 PR：

| 贡献方向 | 目录 | 需要提交什么 | 门槛 |
| --- | --- | --- | --- |
| **建筑案例展示** | [`showcase/`](showcase/README.md) | 1 张实拍图（推荐外链或压缩版）+ 委托原文 + 明确署名与授权 | 零代码 |
| **最小 Bug 复现** | [`repro/`](repro/README.md) | 最小局部结构切片（`< 200 KB`）/ `.recipe.json` + 模组链接与 SHA-256（禁传 `.jar` 与大图）+ 期望 vs 实际行为 | 零代码（极高价值） |
| **外部盲测题库** | [`tasks/`](tasks/README.md) | 1 份真实委托 + 8–12 条 `verify.py` 二值谓词 JSON（防过拟合死门槛） | 地图作者/建筑师友好 |
| **建筑风格 Skill** | [`skills/`](skills/README.md) | 一种建筑风格的方法论纯文本 `SKILL.md` + 至少 1 组自证跑通的示例/截图或 `verify.py` 记录 | 最低门槛纯文本 |
| **外部第三方复跑** | [`bench/reports/`](bench/reports/README.md) | 在自己机器/模型上独立跑 20 题或 1M 性能基准的原始报告（欢迎掉分数据） | 运行一条 Python 命令 |

---

## 明确不做与暂缓边界（Intentional Non-Goals & Deferred Structural Work）

以下三项为**有意为之的架构边界**，请勿作为 Bug 提交修改 PR：

1. **本地默认无鉴权（不改）**：`ouranix serve` 默认仅绑定 `127.0.0.1` 并强制校验精确回环 `Host` 与同源 `Origin`（防 DNS Rebinding / CSRF），本地桌面免密体验是设计目标，已在 [`docs/SECURITY.md`](docs/SECURITY.md) 明确声明。
2. **`op_id` 幂等账本保持纯内存态（不改）**：[`src/mcp/mutation.rs`](src/mcp/mutation.rs) 明确声明 `MutationLedger` 非跨重启持久化 WAL；进程重启后由调用方读取最新 `revision` 并带 `expected_revision` 重试，无需引入复杂本地事务日志。
3. **Rust 侧 3 处 NBT 编解码（结构性暂不动）& Python 校验器永不合并**：
   - Rust 内部几处轻量 NBT 读写实现属于维护成本而非功能缺陷，推迟到下次存储格式重大升级（如 `.ouranix` `v5` TLV）时再统一，避免无收益的大重构引入回归；
   - [`bench/verify.py`](bench/verify.py) 的纯 Python 独立 NBT 解码器是**刻意与 Rust 引擎物理隔离的独立裁判（Oracle）**，**永远不要**将其替换为调用 Ouranix 内部解码或与引擎合并。
