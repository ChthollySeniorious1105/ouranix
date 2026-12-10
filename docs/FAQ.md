# Ouranix FAQ（一些直白的实话与常见误解）

> 写这份文档的原因很简单：评论区、群里和某些只扫了一眼仓库就急着下结论的“代码审计大师”，反复在问同一批问题，有的甚至连代码都没拉下来跑一遍就开始虚空输出。在评论区一条一条对线可读性太低，索性单独写一页，把最常见的几个问题和争议一次性摊开讲清楚。
>
> 下面每一条结论都附了你可以直接在本机跑通的验证命令。信不信随你，自己跑一遍最省嘴。

---

## 1. “我 `grep` 了一下你们仓库，满屏一千多个 `.unwrap()`，Rust 就这水平？”

每次看到有人拿一条全局 `grep -rn "\.unwrap()"` 就宣布自己完成了“深度安全审计”，我都忍不住想问一句：**你连 `#[cfg(test)]` 和 `tests/` 都他妈不滤一下的吗？**

拿你当前手头这份代码自己跑一遍统计（`v1.6.6` 实测）：

- 全仓库所有 `.rs` 文件里的 `.unwrap()` 总数：**1,631** 处
- 其中位于测试代码（`#[cfg(test)]`、`tests/`、`benches/`、`tests*.rs`）里的数量：**1,631** 处（占比 **100.00%**，连 99.5% 都不用凑）
- **生产代码路径里的 `.unwrap()` 数量：0**

如果你是在全局搜 `unwrap` 没加括号，那你看到的另外两千多处是 `.unwrap_or()` / `.unwrap_or_else()` / `.unwrap_or_default()`——这玩意叫**安全默认值兜底**，永远不会 panic，跟裸 `.unwrap()` 半毛钱关系没有。如果你顺带把 `.expect()` 也数进去了，整个近 19 万行生产代码里一共也就 5 处，全是编译期内嵌 JSON 校验、已绑定 socket 取地址这类不可达不变量（测试代码里另有 283 处）。

更直接一点：**零生产 `.unwrap()` 不是嘴上承诺，是 CI 硬门禁。** [`scripts/check_docs_sync.py`](../scripts/check_docs_sync.py) 每次 CI 都会把 `src/` 和 `crates/*/src/` 里的非测试代码全量扫一遍，谁往生产路径里塞哪怕一个 `.unwrap()`，PR 直接红掉合不进去。

拿着测试代码里的 `.unwrap()` 嘲讽引擎稳定性，就跟跑去汽车碰撞实验室指着撞变形的假人测试车大喊“这破车一碰就碎”是一个路子。测试里不让 `unwrap()` 难道要在单元测试里写二十层 `match` 优雅吞掉断言失败？

自己跑一遍验证：

```bash
python scripts/check_docs_sync.py
```

---

## 2. “整天折腾什么浮空检测、屋顶漏洞、可达性、封死房间，怎么不先谈审美？建房子好不好看才最重要！”

**他妈的先谈正确性再谈审美，先谈下限再追上限。**

审美这玩意根本没有客观解析解。同一栋房子，建筑系教授觉得比例克制，短视频观众觉得不够花哨；换个光影包、换个视角，差评能直接变好评。如果你非要写一套代码去给全世界的建筑打 0–100 的“审美分”，那你造出来的不是评委，是过拟合的垃圾制造机——这也是为什么我们在 `v1.5.12` 之后把默认 MCP 输出里的 `craft_score` 和 S/A/B/C/D 字母评级直接砍掉了，只留客观的 `PASS / FIXABLE / FAIL` 和具体缺陷码。

但**物理正确性和空间拓扑不是审美，是底线**：

- 这栋房子有没有门、玩家（`0.6 × 1.8` 碰撞箱）能不能从地面真正走进去？
- 二楼楼梯是不是被屋顶梁顶死了，还是根本悬在半空？
- 屋顶是不是漏着 24 个露天针孔，下雨直接往客厅灌水？
- 建筑旁边是不是飘着 40 簇、500 多格没删干净的浮空碎方块？
- 沙砾/混凝土粉末/悬挂装饰导进原版游戏会不会一加载全塌下来？
- 导出的 `.litematic` / `.schem` / `.mca` 存档放进 Minecraft 客户端会不会字段错位、版本不兼容、直接丢方块实体？

这圈子里太多所谓“AI 一句话建房”，拉个高空远景打上光影图看着挺唬人，真导进存档走近一看：没门、实心实木疙瘩、里面黑咕隆咚走不进去、墙面纯橡木板从头拉到底、想改一扇窗还得整栋推倒重 Roll。地基都没打稳、门都没开、屋顶还在漏雨，你跟我坐这儿争论壁纸该贴奶油风还是宋代极简，这不纯属本末倒置吗？

**工程系统负责把下限焊死，确保交出来的东西至少是“能走进去、不塌、不漏、可局部返工”的真建筑；上限留给更强的模型规划、参考图理解和人类建筑师的审美判断。** 先把 0 到 60 分的烂尾楼拦干净，才有资格谈 80 分和 95 分。

---

## 3. “为什么不用端到端体素大模型一句话直出？你们搞 51 个工具看着太重了。”

因为端到端体素生成这条坑我们**自己真金白银踩过**。

去 README 开头看一眼 [`MCVoxelAI`](https://github.com/ChthollySeniorious1105/MCVoxelAI) 的失败复盘：硬跑了 15,000 步 3D 扩散模型训练，结论非常朴素——在可控结构、局部修改、方块朝向语义、模组方块支持和存档地形贴合这几件事上，现阶段端到端体素生成根本打不过“LLM 规划 + 确定性几何编译 + 审计修复闭环”。

端到端出图就像闭着眼一次往地上甩一坨泥，甩歪了只能整坨铲掉重甩；而真实的建筑工作流是“立柱网 → 起体块 → 盖屋顶 → 挖门窗 → 查漏水 → 局部修 `part_id` → 不满意原子回滚”。确定性工具链就是为了干这个的。

至于“51 个工具太重、模型看不过来”——那说明你压根没看默认配置：

- `/mcp` 默认是 **`progressive` profile**，只暴露 **15 个工具（14 个核心工具 + `ouranix_discover_tools`）**；
- 需要某个冷门 `kind` 或参数时，调一次 `ouranix_discover_tools` 只返回单个 `kind` **≤ 2 KB** 的扁平子 Schema 和最小可运行示例，没人逼你一次性往上下文里灌 51 个工具的定义；
- 弱模型/轻量脚本甚至还有只有 **14 个工具** 的 `?profile=weak` 和 Pure-TCP 通道。

---

## 4. “你们标榜 Rust + wgpu，其实 3D 视口还是 Three.js WebGL2 吧？是不是拿 Rust 和 GPU 噱头炒作？”

先说事实，文档里一直明写着，从来没藏过：

- **实时交互 3D 视口**确实是内嵌的 **Three.js WebGL2**（零构建原生 ES Module，离线可用）；
- **`wgpu` GPU 计算**只跑 4 条明确的管线：离线光线投射渲染（`raycast`）、地形生成、水力侵蚀（`hydraulic erosion`）和俯视小地图（`minimap`）；
- **体素编辑、贪心网格化（greedy meshing）、NBT 编解码、物理与拓扑审计全部在 CPU（Rayon 并行）上跑**，并且就算你机器压根没有独显，`wgpu` 也会自动无缝回退到 CPU Rayon，完整功能一条不缺。

为什么核心用 Rust 写？**不是因为什么“换 Rust 就能把性能干飞升”的编程语言封建迷信**，而是因为三件非常具体的工程账：

1. **单二进制便携分发**：解压即跑，不用让用户装 JDK、配 Python 虚拟环境或者跟 C++ 运行库搏斗（Windows 甚至直接静态链接 CRT，0 `VCRUNTIME140.dll` 依赖）；
2. **百万/千万级体素的内存布局与并行可控性**：Chunk/Section 紧密打包 + Rayon 确定性并行（CI 专门测 `RAYON_NUM_THREADS=1` vs `16` 产出 SHA-256 逐字节一致）；
3. **解析不可信二进制文件的边界安全**：NBT / ZIP / JAR / PNG 全部过显式大小和深度预算，不怕一个畸形压缩包直接把内存打爆。

顺带一提，[`examples/large_world_benchmark.json`](../examples/large_world_benchmark.json) 里 10M 方块 915ms 的基准也老老实实标了测试机硬件（32 核 / 128 GB RAM / RTX 5090），普通轻薄本跑不到这个数很正常，我们不拿工作站跑分去骗人。

---

## 5. “`bench/verify.py` 用纯 Python 重写了一遍 NBT 解码和校验，不是重复造轮子吗？直接调 Rust 引擎接口不就行了？”

**绝对不行，而且在 `TODO.md` 里写死了永远不会合并。**

拿同一套 Rust 代码既负责导出 `.litematic`，又负责读取并宣布“验收通过”，那叫**考生自己出题、自己答题、自己改卷、最后给自己发一张满分奖状**。

举个最现实的例子：Litematica 的 `BlockStates` 是跨 `u64` 边界紧密位打包的。如果你在 Rust 导出器里把跨边界的移位写反了，而你的校验器又直接复用你自己的 Rust 解码器，两边负负得正完美对称，测试一路全绿——直到真实玩家把投影扔进 Minecraft 客户端，当场炸成一团乱码。

[`bench/verify.py`](../bench/verify.py) 用零第三方依赖的纯 Python 标准库独立实现 NBT 解码、Litematica/Sponge 还原和物理拓扑检查，就是为了当一个跟 Rust 引擎物理隔离的**独立裁判（Oracle）**。你甚至完全不需要装 Ouranix，拿任意工具导出的 `.litematic` / `.schem` 都能直接丢给它验：

```bash
python bench/verify.py your_build.litematic
```

---

## 6. “又是配 MCP 又是自己导 client JAR，普通玩家想点开 30 秒建个房子都不行，门槛也太高了吧？”

说得对，**这东西本来就不是给想点两下鼠标 30 秒出图的普通休闲玩家做的。**

Ouranix 的目标用户很明确：AI Agent 开发者、技术型建筑师、地图作者、服务器运维团队。你需要可控的 3D 几何编译、多 Agent 区域锁、幂等重放、离线验收门禁、`.mca` 非破坏性原地写回存档，留在这里正合适。

如果你只是想轻量化快速盖栋房子，或者直接在 Minecraft 游戏里聊天建建筑，README 里的[生态目录](../README.zh-CN.md)已经把 [`BuilderMCP`](https://github.com/IAFEnvoy/BuilderMCP)、[`SmartBuilder`](https://github.com/xuebogod-lab/smartbuilder)、[`梦绘`](https://github.com/chaijiaxiugou/menghuigit)、[`Archivox`](https://github.com/ariamather/Archivox) 的链接全列出来了，按你的实际需求选工具就行，没必要拿重型引擎强行当一键玩具用。

至于为什么不直接把原版方块贴图打进安装包？因为那是 Mojang 的版权资产。为了图省事把 `atlas.png` 塞进 GitHub Release，等着吃 DMCA 连累整个开源仓库才叫蠢。程序默认自带干净的零版权程序化贴图，想看原版或高分辨材质，点一下把你本地的正版 Minecraft `client.jar` 指给它就行，干干净净。

---

## 7. “本地默认不设密码是不是安全漏洞？你们考虑过安全吗？”

讨论安全之前先看一眼威胁模型和 [`docs/SECURITY.md`](SECURITY.md)：

- **本地桌面默认模式**：服务只绑定 `127.0.0.1`，中间件强制校验精确回环 `Host`（拒绝非本地 `Host` 和 `*.localhost` 幻觉放行）与同源 `Origin`，阻断浏览器 DNS Rebinding 与跨站 CSRF；Web Studio 强制执行零 `unsafe-inline` 的 `Content-Security-Policy`。本机免密体验是明确设计，不是漏写鉴权。
- **远程暴露模式（`--allow-remote`）**：强制要求 `--auth-token`，凭据只走 `Authorization: Bearer` / `X-Ouranix-Token` / `HttpOnly` Cookie，浏览器跳转走 `POST /api/auth/exchange` 换取 30 秒单次有效 `/?code=<nonce>` 并在落地后立刻 `303` 剥离（历史遗留的 `/?token=` 查询参数已彻底移除，直接返回 `401 QUERY_TOKEN_REMOVED`，避免凭据落入访问日志和 `Referer`）；所有文件路径入参强制限制在工作区根目录内。
- **解析与稳定性防线**：`crates/ouranix-io/src/io_guard.rs` 对 gzip/zlib/ZIP 炸弹、100k×100k 畸形 PNG 头、Windows 路径穿越 / NTFS ADS / 保留设备名、SNBT 与 HTML 注入全部设了硬上限，且配了独立 `fuzz/` 模糊测试和脱敏 `audit.jsonl`。

如果你真的发现了可复现的越权、穿越或崩溃 PoC，直接往 GitHub Issues 或 [`repro/`](../repro/README.md) 丢，我们按最高优先级修；但如果连默认监听地址和 `SECURITY.md` 都没看，光看一眼“没强制登录弹窗”就喊“门户大开”，那我们没什么好辩的。

---

## 8. “这项目是不是 AI 写的？之前 18 万行全塞一个 Crate 里，看着像 AI 糊出来的。”

不回避，核心开发过程确实深度用了 AI 辅助编码——都 2026 年了，用不用 AI 根本不是衡量代码质量的标准，**“写出来的东西有没有测试兜底、有没有真实跑通、出问题能不能修”才是。**

说单 Crate 巨石文件维护难？**这话是对的，我们自己早就认了**，直接在 `TODO.md` 里把前 12 个超过 3,400 行的源文件一个个点名挂了出来。然后我们没嘴硬，而是真把它拆了：

- 12 个超大模块（`tcp_weak`、`import_world`、`raycast`、`micro_details`、`mods`、`affordance`、`export_mca`、`weak_mode`、`arch_geom`、`botanical`、`library`、`mod_models`）已全部机械拆分为职责清晰的子模块，**逻辑与测试单文件全部 ≤ 1,500 行**；
- 抽离出无环叶 Crate 组成 4-Crate Cargo Workspace（`ouranix` + `crates/ouranix-core` + `crates/ouranix-io` + `crates/ouranix-mcp`）；
- CI 覆盖 **335 项 Rust 自动化测试**（含 `proptest` 代数属性测试、`.ouranix` `v1`–`v5` 冻结夹具迁移矩阵、`--cfg loom` 并发穷举模型检测、`RAYON_NUM_THREADS=1 vs 16` 并行确定性校验、9 项 fuzz 烟雾测试）、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo deny` / `cargo audit` 供应链审计、Windows/macOS/Linux 三平台打包与实机 E2E。

自己拉代码跑一遍验证，比猜是谁敲的键盘靠谱得多：

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
RUSTFLAGS="--cfg loom" cargo test -p ouranix-core --test loom_concurrency
```

---

## 最后一句

欢迎所有带着**具体复现文件、报错日志、失败案例或真实 PR** 来挑刺的人——你可以直接把坏掉的投影或模组复现丢到 [`repro/`](../repro/README.md)，或者把你机器上跑出来的掉分报告提进 [`bench/reports/`](../bench/reports/README.md)，能复现的真问题我们认账、公开修、写进回归测试。

至于不拉代码、不跑命令、光扫一眼目录或搜一个关键字就开始宣判死刑的，这页 FAQ 就是全部回应，恕不单独对线。
