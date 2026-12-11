# Ouranix FAQ（常见问题与设计说明）

> 这里集中回答仓库、社区和群里反复被问到的工程问题。每条都基于当前代码实测，附本地可跑的核对命令。

---

## 1. 仓库里搜到一千多个 `.unwrap()`，生产代码稳定性如何保证？

在 Rust 仓库中直接运行全局 `grep` 统计 `.unwrap()` 时，很容易把单元测试与基准代码一并计入。以当前 `v1.6.6` 源码实测为例：

- 全仓库 `.rs` 文件中的 `.unwrap()` 总数：**1,631** 处
- 其中位于测试与基准代码（`#[cfg(test)]`、`tests/`、`benches/`、`tests*.rs`）的数量：**1,631** 处（占比 **100.00%**）
- **生产代码路径中的 `.unwrap()` 数量：0**

补充两点常见统计误差：

1. 全局搜 `unwrap`（不含括号）会匹配到两千余处 `.unwrap_or()` / `.unwrap_or_else()` / `.unwrap_or_default()`，这类调用提供安全默认值回退，不会触发 panic。
2. 生产代码中的 `.expect()` 仅保留 5 处，均为编译期内嵌 manifest JSON 解析、已绑定 listener 取本地地址等启动/不变量路径（测试代码中另有 283 处）。

**零生产 `.unwrap()` 由 CI 强制门禁守护**：[`scripts/check_docs_sync.py`](../scripts/check_docs_sync.py) 在每次 CI 中扫描 `src/` 与 `crates/*/src/` 的全部非测试代码，生产路径一旦出现 `.unwrap()` 会直接失败并阻断合并。

本机复核命令：

```bash
python scripts/check_docs_sync.py
```

---

## 2. 为什么强调浮空、屋顶漏风、可达性等物理门禁，而不是优先做“审美评分”？

先守住正确性和下限，再谈审美和上限。

审美没有客观解析解。同一栋建筑在不同光影、视角和受众眼里评价差很远，用死规则给建筑打 0–100 的“审美分”很容易过拟合，反而把优化带偏。因此从 `v1.5.12` 起，我们去掉了默认 MCP 返回里的 `craft_score` 和 S/A/B/C/D 评级，只返回客观状态（`PASS / FIXABLE / FAIL`）和具体缺陷码。

但物理完整性和空间拓扑是客观事实，工程系统必须兜底：

- 建筑是否有可通行入口，玩家（`0.6 × 1.8` 碰撞箱）能否从地面真正进入内部？
- 楼梯与夹层净高是否连通，是否存在无法到达的封死空间？
- 屋顶是否存在露天针孔与接缝漏洞？
- 周边是否残留未清理的浮空方块簇？
- 沙砾、混凝土粉末或悬挂饰件在原版游戏加载后是否会掉落崩塌？
- 导出的 `.litematic` / `.schem` / `.mca` 文件放进 Minecraft 客户端后，方块状态、跨版本兼容与方块实体是否无损？

分工很清楚：**引擎管结构下限，保证产出不塌、不漏、能走进去、能按部件局部返工和回滚；审美上限交给模型规划、参考图理解和人自己挑方案（`ouranix_design_choice`）。**

---

## 3. 为什么不采用端到端体素大模型直接出图？51 个 MCP 工具是否过重？

端到端 3D 体素路线我们在早期项目 [`MCVoxelAI`](https://github.com/ChthollySeniorious1105/MCVoxelAI) 里跑过 15,000 步 3D 扩散训练（复盘挂在 README 顶部）。实际做下来，在结构可控性、局部改建、方块朝向、模组方块兼容以及贴合已有存档地形这些需求上，端到端体素生成还是打不过“LLM 规划 + 确定性几何编译 + 审计修复”。

体素引擎 + 工具链的价值在于支持真实的迭代施工流程：先定柱网与体块，再做屋顶与立面细化，发现局部问题时按 `part_id` 单独重修，不满意时原子回滚，而无需整栋推倒重来。

关于工具数量与上下文开销，默认配置已经做了分层压缩：

- `/mcp` 默认启用 **`progressive` profile**，仅暴露 **15 个工具（14 个核心工具 + `ouranix_discover_tools`）**；
- 需要特定 `kind` 或高阶动作时，调用 `ouranix_discover_tools` 仅按需返回单个 `kind` **≤ 2 KB** 的扁平子 Schema 与最小可运行示例，不会把全部 51 个工具一次性塞入上下文；
- 轻量/快速模型直接使用默认 `/mcp` 配 `skills/ouranix_weak/SKILL.md`，或在脚本/评测场景直连 Pure-TCP `:7861` 通道（旧 `?profile=weak` 已下线返回 `410 Gone`，其历史 14 工具 schema 归档于 `bench/fixtures/weak_profile/`）。

---

## 4. 既然实时 3D 视口是 Three.js WebGL2，核心为什么用 Rust 和 `wgpu`？

先明确各模块的真实运行边界（在 `README` 与 `docs/ARCHITECTURE.md` 中均有说明）：

- **实时交互 3D 视口**：内嵌 **Three.js WebGL2**（零构建原生 ES Module，离线可用）；
- **`wgpu` GPU 计算**：只用于 4 条离线/计算管线（光线投射渲染 `raycast`、地形生成、水力侵蚀 `hydraulic erosion`、俯视小地图 `minimap`）；
- **体素编辑、贪心网格化（greedy meshing）、NBT 编解码与物理审计**：全部跑在 CPU（Rayon 并行）；没有独显或禁用 GPU 时，`wgpu` 路径自动回退到 CPU Rayon，功能照常可用。

核心选 Rust 主要是三点实际需求：

1. **单二进制便携分发**：解压即运行，无需额外配置 JDK、Python 虚拟环境或 C++ 运行库（Windows 发布包静态链接 CRT，零 `VCRUNTIME140.dll` 依赖）；
2. **大尺度体素内存与并行确定性**：Chunk/Section 紧密内存布局 + Rayon 并行，并由 CI 验证 `RAYON_NUM_THREADS=1` 与 `16` 产出 SHA-256 逐字节一致；
3. **不可信二进制解析边界**：NBT / ZIP / JAR / PNG 解析全部带有显式字节与递归深度上限，防范压缩炸弹与内存溢出。

此外，[`examples/large_world_benchmark.json`](../examples/large_world_benchmark.json) 中 10M 方块 915ms 的数据已完整标注测试环境（32 核 / 128 GB RAM / RTX 5090），供同量级硬件参考，普通笔记本实际耗时应以本机复跑为准。

---

## 5. 为什么 `bench/verify.py` 用纯 Python 重写 NBT 解码器，而不直接调用 Rust 引擎？

这是刻意保持的架构隔离，并在 [`TODO.md`](../TODO.md) 中明确约定**永不与 Rust 引擎合并**。

如果导出器与校验器共用同一套 Rust 编解码实现，一旦位打包或格式序列化存在对称性缺陷（例如 Litematica 跨 `u64` 边界的 `BlockStates` 移位错误），自写自读会全部通过内部测试，直到导入真实 Minecraft 客户端才会暴露损坏。

[`bench/verify.py`](../bench/verify.py) 仅依赖 Python 标准库，独立实现 NBT 解析、`.litematic` / `.schem` 还原与物理拓扑校验，作为与 Rust 主引擎物理隔离的**独立交叉校验器（Cross-Checker）**使用（不自封“全行业中立裁判”——同仓维护天然存在利益相关性，真正的中立评测需要外部独立题库与第三方复跑）。为了让任何开源、源码可见或商业工具都能无顾虑地复用或二次分叉校验器与题库，`bench/`、`examples/tasks/suite_v1/`、`scripts/verify_web.py` 与 `scripts/blind_eval_web.py` 均已通过 [`bench/LICENSE`](../bench/LICENSE) 与 [`LICENSE-EXCEPTIONS.md`](../LICENSE-EXCEPTIONS.md) 额外授予 **MIT 许可豁免**（不受 AGPL 传染）。你无需安装或运行 Ouranix，即可直接校验任意工具导出的原理图：

```bash
python bench/verify.py your_build.litematic
```

---

## 6. 既然现在已经支持双击即开，为什么定位仍写“面向开发者与技术型建筑师”？

“降低启动摩擦”与“明确核心受众”并不矛盾：

- **开箱体验已收口**：现在解压便携包后直接双击 `ouranix.exe`（macOS 双击 `ouranix`）即可启动服务并自动打开 3D Studio；不接 AI 也能直接点顶栏「任务向导」试跑样板建筑、本地 `.jar` 贴图通过弹窗引导导入，接入 AI 客户端也只需一条 `./ouranix connect`。
- **核心设计仍面向工程工作流**：Ouranix 把复杂度花在确定性编译、物理审计、原子回滚、配方回放与原存档 `.mca` 安全写回上，默认假设使用者会结合外部 MCP 客户端（Codex / Claude Code / Cursor 等）或脚本通道工作，并非面向休闲玩家的一键消费级聊天造房应用。

如果你的主要诉求是零配置网页生成、桌面端纯手工交互编辑，或直接在游戏内边玩边建，可以参考 README 中的[生态与选型参考](../README.zh-CN.md#%E7%94%9F%E6%80%81%E4%B8%8E%E9%80%89%E5%9E%8B%E5%8F%82%E8%80%83)（如 [`BuilderMCP`](https://github.com/IAFEnvoy/BuilderMCP)、[`SmartBuilder`](https://github.com/xuebogod-lab/smartbuilder)、[`梦绘`](https://github.com/chaijiaxiugou/menghuigit)、[`Archivox`](https://github.com/ariamather/Archivox)、[`像素景构`](https://pixelbuilder.cn/) 等），按实际工作流选择最顺手的工具。

不随安装包分发原版方块贴图（`atlas.png`）是因为原版纹理属于 Mojang 版权资产，仓库与 Release 严格执行零版权素材分发；程序默认内置无版权程序化回退贴图，如需原版或高清资源包材质，指向本地正版客户端 `.jar` 即可自动提取缓存。

---

## 7. 本地默认免密运行是否意味着缺少安全设计？

安全边界按部署模式区分，完整威胁模型见 [`docs/SECURITY.md`](SECURITY.md)：

- **本地桌面默认模式**：仅监听 `127.0.0.1`，中间件校验精确回环 `Host`（拒绝非本地 `Host` 和 `*.localhost`）与同源 `Origin`，防范 DNS Rebinding 和跨站 CSRF；Web Studio 启用零 `unsafe-inline` 的 `Content-Security-Policy`。本机免密是按桌面工具定位设计的。
- **远程模式（`--allow-remote`）**：要求 `--auth-token`，只接受 `Authorization: Bearer` / `X-Ouranix-Token` / `HttpOnly` Cookie，浏览器会话通过 `POST /api/auth/exchange` 换取短时单次有效的 `/?code=<nonce>` 并在落地后立刻 `303` 剥离（旧版 `/?token=` 查询参数已移除，返回 `401 QUERY_TOKEN_REMOVED`）；所有文件路径参数限定在工作区目录内。
- **输入与资源边界**：[`crates/ouranix-io/src/io_guard.rs`](../crates/ouranix-io/src/io_guard.rs) 对 gzip/zlib/ZIP 炸弹、畸形超大尺寸 PNG 头、路径穿越 / NTFS ADS / Windows 保留设备名、SNBT 与 HTML 注入均设硬限制，并配合独立 `fuzz/` 模糊测试与脱敏 `audit.jsonl`。

如发现任何可复现的越权、路径逃逸或崩溃案例，欢迎直接通过 GitHub Issues 或 [`repro/`](../repro/README.md) 提交，我们会优先排查修复。

---

## 8. 代码是否使用了 AI 辅助开发？单 Crate 体量过大的问题目前如何处理？

核心迭代确实大量用了 AI 辅助写代码。工具本身不决定代码质量，关键看架构边界清不清楚、核心不变量有没有自动化测试兜底、暴露出的问题修不修。

早期快跑确实留下了单 Crate 和超大文件的债。`v1.6.6` 已经完成了第一轮拆解：

- **12 个超大模块拆解**：`tcp_weak`、`import_world`、`raycast`、`micro_details`、`mods`、`affordance`、`export_mca`、`weak_mode`、`arch_geom`、`botanical`、`library`、`mod_models` 全部拆成子模块，逻辑和测试单文件控制在 **≤ 1,500 行**；
- **4-Crate Cargo Workspace**：抽离无环叶 Crate（`crates/ouranix-core`、`crates/ouranix-io`、`crates/ouranix-mcp`）与主引擎解耦；
- **自动化验证矩阵**：CI 覆盖 **335 项 Rust 自动化测试**（含 `proptest` 属性测试、`.ouranix` `v1`–`v5` 冻结夹具迁移矩阵、`--cfg loom` 并发穷举模型检测、`RAYON_NUM_THREADS=1 vs 16` 并行确定性测试、9 项 fuzz 烟雾测试）、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo deny` / `cargo audit` 供应链审计及三平台打包与实机 E2E。

欢迎在本机直接运行验证：

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
RUSTFLAGS="--cfg loom" cargo test -p ouranix-core --test loom_concurrency
```

---

## 反馈与实测共建

使用中遇到具体的导出异常、逻辑 bug 或性能问题，可以直接提：

- **最小 Bug 复现**：[`repro/`](../repro/README.md) 或 [GitHub Issues](https://github.com/ChthollySeniorious1105/ouranix/issues)
- **第三方独立复跑报告**（欢迎掉分与边界数据）：[`bench/reports/`](../bench/reports/README.md)
