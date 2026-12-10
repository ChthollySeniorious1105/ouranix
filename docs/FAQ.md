# Ouranix FAQ（常见问题与设计说明）

> 本页集中回应开源仓库、社区与群聊中反复出现的工程疑问与设计取舍。每条说明均基于当前代码库实测结果，并附带可在本机直接复现的校验命令。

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

一句话总结设计边界：**先守住正确性与下限，再追求审美与上限。**

审美没有客观解析解。同一栋建筑在不同光影、视角与受众眼中评价差异极大；用确定性规则给建筑打 0–100 的“审美分”很容易过拟合且误导优化方向。因此，从 `v1.5.12` 起我们移除了默认 MCP 返回中的 `craft_score` 与 S/A/B/C/D 评级，仅输出客观状态（`PASS / FIXABLE / FAIL`）与具体缺陷码。

但物理完整性与空间拓扑是客观事实，也是工程系统可以明确兜底的底线：

- 建筑是否有可通行入口，玩家（`0.6 × 1.8` 碰撞箱）能否从地面真正进入内部？
- 楼梯与夹层净高是否连通，是否存在无法到达的封死空间？
- 屋顶是否存在露天针孔与接缝漏洞？
- 周边是否残留未清理的浮空方块簇？
- 沙砾、混凝土粉末或悬挂饰件在原版游戏加载后是否会掉落崩塌？
- 导出的 `.litematic` / `.schem` / `.mca` 文件放进 Minecraft 客户端后，方块状态、跨版本兼容与方块实体是否无损？

Ouranix 的分工很明确：**引擎负责把结构下限焊牢，确保产物不塌、不漏、可进入、可按部件局部返工和回滚；审美上限交还给更高阶的模型规划、参考图理解以及人类创作者的多稿拍板（`ouranix_design_choice`）。**

---

## 3. 为什么不采用端到端体素大模型直接出图？51 个 MCP 工具是否过重？

端到端 3D 体素生成路线我们在早期独立项目 [`MCVoxelAI`](https://github.com/ChthollySeniorious1105/MCVoxelAI) 中实际做过 15,000 步 3D 扩散训练验证（失败复盘已挂在 README 顶部）。现阶段在结构可控性、局部改建、方块朝向语义、模组方块兼容以及与既有存档地形贴合等工程需求上，端到端体素生成仍明显弱于“LLM 规划 + 确定性几何编译 + 审计修复闭环”。

体素引擎 + 工具链的价值在于支持真实的迭代施工流程：先定柱网与体块，再做屋顶与立面细化，发现局部问题时按 `part_id` 单独重修，不满意时原子回滚，而无需整栋推倒重来。

关于工具数量与上下文开销，默认配置已经做了分层压缩：

- `/mcp` 默认启用 **`progressive` profile**，仅暴露 **15 个工具（14 个核心工具 + `ouranix_discover_tools`）**；
- 需要特定 `kind` 或高阶动作时，调用 `ouranix_discover_tools` 仅按需返回单个 `kind` **≤ 2 KB** 的扁平子 Schema 与最小可运行示例，不会把全部 51 个工具一次性塞入上下文；
- 轻量/快速模型还可选用仅含 **14 个工具** 的 `?profile=weak` 或 Pure-TCP 通道。

---

## 4. 既然实时 3D 视口是 Three.js WebGL2，核心为什么用 Rust 和 `wgpu`？

先明确各模块的真实运行边界（在 `README` 与 `docs/ARCHITECTURE.md` 中均有说明）：

- **实时交互 3D 视口**：内嵌 **Three.js WebGL2**（零构建原生 ES Module，离线可用）；
- **`wgpu` GPU 计算**：仅用于 4 条明确的离线/计算管线——光线投射渲染（`raycast`）、地形生成、水力侵蚀（`hydraulic erosion`）与俯视小地图（`minimap`）；
- **体素编辑、贪心网格化（greedy meshing）、NBT 编解码与物理审计**：全部运行在 CPU（Rayon 并行）；无独显或禁 GPU 环境下 `wgpu` 自动无缝回退至 CPU Rayon，功能完整可用。

核心选用 Rust 出于三项具体的工程考量，而非语言崇拜：

1. **单二进制便携分发**：解压即运行，无需额外配置 JDK、Python 虚拟环境或 C++ 运行库（Windows 发布包静态链接 CRT，零 `VCRUNTIME140.dll` 依赖）；
2. **大尺度体素内存与并行确定性**：Chunk/Section 紧密内存布局 + Rayon 并行，并由 CI 验证 `RAYON_NUM_THREADS=1` 与 `16` 产出 SHA-256 逐字节一致；
3. **不可信二进制解析边界**：NBT / ZIP / JAR / PNG 解析全部带有显式字节与递归深度上限，防范压缩炸弹与内存溢出。

此外，[`examples/large_world_benchmark.json`](../examples/large_world_benchmark.json) 中 10M 方块 915ms 的数据已完整标注测试环境（32 核 / 128 GB RAM / RTX 5090），供同量级硬件参考，普通笔记本实际耗时应以本机复跑为准。

---

## 5. 为什么 `bench/verify.py` 用纯 Python 重写 NBT 解码器，而不直接调用 Rust 引擎？

这是刻意保持的架构隔离，并在 [`TODO.md`](../TODO.md) 中明确约定**永不与 Rust 引擎合并**。

如果导出器与校验器共用同一套 Rust 编解码实现，一旦位打包或格式序列化存在对称性缺陷（例如 Litematica 跨 `u64` 边界的 `BlockStates` 移位错误），自写自读会全部通过内部测试，直到导入真实 Minecraft 客户端才会暴露损坏。

[`bench/verify.py`](../bench/verify.py) 仅依赖 Python 标准库，独立实现 NBT 解析、`.litematic` / `.schem` 还原与物理拓扑校验，充当与主引擎物理隔离的**独立裁判（Oracle）**。你无需安装或运行 Ouranix，即可直接校验任意工具导出的原理图：

```bash
python bench/verify.py your_build.litematic
```

---

## 6. 需要配置 MCP 与手动导入 `client.jar`，普通玩家上手门槛是否过高？

是的，Ouranix 的定位明确面向 **AI Agent 开发者、技术型建筑师、地图作者与服务器维护者**，而非面向休闲玩家的一键消费级应用。

如果你的主要诉求是轻量化快速生成，或直接在游戏内交互建造，可以参考 README 中的[生态与选型参考](../README.zh-CN.md#%E7%94%9F%E6%80%81%E4%B8%8E%E9%80%89%E5%9E%8B%E5%8F%82%E8%80%83)（如 [`BuilderMCP`](https://github.com/IAFEnvoy/BuilderMCP)、[`SmartBuilder`](https://github.com/xuebogod-lab/smartbuilder)、[`梦绘`](https://github.com/chaijiaxiugou/menghuigit)、[`Archivox`](https://github.com/ariamather/Archivox) 等），按实际工作流选择最顺手的工具。

不随安装包分发原版方块贴图（`atlas.png`）是因为原版纹理属于 Mojang 版权资产，仓库与 Release 严格执行零版权素材分发；程序默认内置无版权程序化回退贴图，如需原版或高清资源包材质，指向本地正版客户端 `.jar` 即可自动提取缓存。

---

## 7. 本地默认免密运行是否意味着缺少安全设计？

安全边界按部署模式区分，完整威胁模型见 [`docs/SECURITY.md`](SECURITY.md)：

- **本地桌面默认模式**：仅监听 `127.0.0.1`，中间件强制校验精确回环 `Host`（拒绝非本地 `Host` 与 `*.localhost` 放行）与同源 `Origin`，防范 DNS Rebinding 与跨站 CSRF；Web Studio 强制执行零 `unsafe-inline` 的 `Content-Security-Policy`。本机免密体验是有意设计，而非遗漏鉴权。
- **远程模式（`--allow-remote`）**：强制要求 `--auth-token`，仅接受 `Authorization: Bearer` / `X-Ouranix-Token` / `HttpOnly` Cookie，浏览器会话引导通过 `POST /api/auth/exchange` 换取 30 秒单次有效 `/?code=<nonce>` 并在落地后立刻 `303` 剥离（历史 `/?token=` 查询参数已彻底移除，返回 `401 QUERY_TOKEN_REMOVED`）；所有文件路径参数严格限定在工作区目录内。
- **输入与资源边界**：[`crates/ouranix-io/src/io_guard.rs`](../crates/ouranix-io/src/io_guard.rs) 对 gzip/zlib/ZIP 炸弹、畸形超大尺寸 PNG 头、路径穿越 / NTFS ADS / Windows 保留设备名、SNBT 与 HTML 注入均设硬限制，并配合独立 `fuzz/` 模糊测试与脱敏 `audit.jsonl`。

如发现任何可复现的越权、路径逃逸或崩溃案例，欢迎直接通过 GitHub Issues 或 [`repro/`](../repro/README.md) 提交，我们会优先排查修复。

---

## 8. 代码是否使用了 AI 辅助开发？单 Crate 体量过大的问题目前如何处理？

核心迭代过程确实大量使用了 AI 辅助编码。我们认为评估工程质量的关键不在于编码工具本身，而在于架构边界是否清晰、关键不变量是否有自动化验证兜底、以及暴露出的问题是否持续闭环修复。

早期高速迭代确实留下了单 Crate 与超大源文件维护困难的债务。我们在 `v1.6.6` 中已完成首轮系统性重构：

- **12 个超大模块拆解**：`tcp_weak`、`import_world`、`raycast`、`micro_details`、`mods`、`affordance`、`export_mca`、`weak_mode`、`arch_geom`、`botanical`、`library`、`mod_models` 全部机械拆分为职责清晰的子模块，逻辑与测试单文件均控制在 **≤ 1,500 行**；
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

如果你在使用中遇到任何具体的导出异常、逻辑缺陷或性能问题，欢迎直接提交到：

- **最小 Bug 复现**：[`repro/`](../repro/README.md) 或 [GitHub Issues](https://github.com/ChthollySeniorious1105/ouranix/issues)
- **第三方独立复跑报告**（欢迎掉分与边界数据）：[`bench/reports/`](../bench/reports/README.md)
