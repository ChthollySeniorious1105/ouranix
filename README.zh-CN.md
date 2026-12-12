# Ouranix

[English](README.md) | **简体中文**

> **发布通道说明**：GitHub 带后缀的 Pre-release 为测试通道；**每日稳定版**在 **QQ 交流群 `1134551346`** 同步推送，GitHub `Latest` 仅指向转正的稳定版。

**面向 AI Agent 与技术型创作者的本地可验证 Minecraft 建筑引擎。**

原生 Rust 确定性体素编译与可编程 Rhai 几何 · 物理门禁审计、自动修复与 Studio 一次性令牌人工复核 · 零依赖 `.litematic` / `.schem` 独立验收 · **51 个 MCP 工具**（默认 `progressive`）+ Pure-TCP `:7861` · 内嵌 Three.js WebGL2 3D 视口（可选 `wgpu` 加速离线光追/小地图/地形/侵蚀 4 条计算管线）· `GNU AGPL-3.0-or-later`

| 江南水榭园林 | 哥特尖顶大教堂 |
| --- | --- |
| ![Jiangnan Courtyard Pavilion](docs/images/showcase_jiangnan_cleanroom.png) | ![Gothic Cathedral](docs/images/showcase_gothic_cleanroom.png) |

[下载预编译包](https://github.com/ChthollySeniorious1105/ouranix/releases/latest) ｜ [快速启动与 MCP 接入](#快速启动与-mcp-接入) ｜ [人类保姆手册 (HTML)](docs/manual.html) ｜ [基准评测与独立校验](BENCHMARK.md) ｜ [生态与选型参考](#生态与选型参考) ｜ [`llms.txt`](llms.txt) ｜ [FAQ](docs/FAQ.md) ｜ [QQ 交流群：1134551346](#社区与文档)

> **为什么不做端到端 3D 体素扩散，而改走确定性编译？（前期失败复盘：[`MCVoxelAI`](https://github.com/ChthollySeniorious1105/MCVoxelAI)）**：做 Ouranix 之前，我们在 32 GB 单卡上训了四代原生 3D 体素扩散模型（`GeoVAE3D` 30.7M / `97.71%` IoU、`GeoDiT3D-B` 211.8M / 15,000 步、`VoxelPainter3D` 37.8M），结果还是过不了 Minecraft 的可建造底线：只要有 2–3% 的单格误差，楼梯朝向/正反、屋脊和室内通道就会坏掉，而且版权干净的 3D 数据集也很缺。失败过程按 MIT 协议开源在 [`ChthollySeniorious1105/MCVoxelAI`](https://github.com/ChthollySeniorious1105/MCVoxelAI)，这也是 Ouranix 把 AI 规划、确定性 Rust 编译和独立物理验收拆开做的原因。  
> **独立交叉校验与评测口径**：零依赖 `.litematic` / `.schem` 交叉校验器 [`bench/verify.py`](bench/verify.py) + 20 题评测脚本 [`bench/eval_agents.py`](bench/eval_agents.py)（通过 [`bench/LICENSE`](bench/LICENSE) 额外授予 **MIT 许可豁免**，任意外部工具均可无 AGPL 顾虑复用或分叉；详见 [`BENCHMARK.md`](BENCHMARK.md)）。**只有 hash 匹配的版本才叫 Ouranix Cross-Checker**（每版官方 SHA-256 清单见 [`bench/SHA256SUMS.txt`](bench/SHA256SUMS.txt) / [`bench/CROSS_CHECKER_SHA256.json`](bench/CROSS_CHECKER_SHA256.json)，附 `known-good` / `known-bad` 测试向量 [`bench/vectors/`](bench/vectors/README.md)，运行 `python bench/checksums.py --verify` 一键核验）。*本评测为推荐产品配置栈对照，非裸模型榜；L0/L1 为作者自跑，当前 L3 盲评（`203` 票 / `12` 独立浏览器）属早期种子样本。*

---

## 快速启动与 MCP 接入

```text
解压便携包 → 双击 ouranix.exe / 运行 ./ouranix → 运行 ./ouranix connect 接入你的 MCP 客户端（可选加 --smoke 跑一栋样板房验收）
```

前往 [GitHub Releases (Latest)](https://github.com/ChthollySeniorious1105/ouranix/releases/latest) 下载便携包（无需 Node.js / Python）：

- **Windows x64**：解压 `Ouranix-v1.8.3-win64.zip`，直接双击 **`ouranix.exe`**（或在 PowerShell 运行 `.\ouranix.exe`）。
- **Linux x64**：解压 `Ouranix-v1.8.3-linux-x64.tar.gz`，运行 **`./ouranix`**。
- **macOS Universal**：解压 `Ouranix-v1.8.3-macos-universal.zip`，直接双击 **`ouranix`** 或运行 **`./ouranix`**（若触发 Gatekeeper 先执行 `xattr -dr com.apple.quarantine . && chmod +x ouranix`）。

直接运行 `ouranix`（不带子命令）即默认启动 HTTP `:7860`（`progressive` MCP）+ Pure-TCP `:7861` 并自动打开 Studio 视口；无头环境传 `--no-browser` 或设 `OURANIX_NO_BROWSER=1`，`OURANIX_PORT` / `OURANIX_TCP_PORT` / `--port` / `--no-gpu` 也可直接传入（无需额外写 `serve`）。

**更新已有安装**：若 `ouranix --help` 尚未列出 `update`，请先手动安装一次带此命令的版本。之后先停止运行中的 Ouranix，再在安装目录运行 `./ouranix update`（Windows PowerShell：`.\ouranix.exe update`）。有新版时输入 `Y`，程序会下载上游发布包、校验 SHA-256 并替换可执行文件；直接回车或输入 `N` 则取消。工程和配置不会被覆盖。

内嵌 3D 视口运行在 **`http://127.0.0.1:7860/`**（顶栏可切 **EN / 中文**；内置技术手册 `/manual`、错误码说明 `/manual#errors`；不启动引擎也可下载后双击浏览器直接阅读独立单文件人类保姆手册 [`docs/manual.html`](docs/manual.html)），支持实时看 Agent 施工、多分支方案对比和 3D 标点返修；暂时不接 AI 也可以点顶栏「任务向导」直接跑一份样板建筑测试渲染和导出。本地没找到 Minecraft 客户端 `.jar` 时会弹可选的 EULA 提取引导，跳过则直接使用净室程序化贴图。

> **渲染架构与大世界基准说明**：体素编辑、区块网格化、结构审计与 NBT 导出均运行于多核原生 Rust CPU；实时 3D 视口是内嵌 **Three.js WebGL2**；`wgpu` 仅跑 4 条离线/计算管线（离线光线追踪拍照、俯视小地图、宏观地形生成与水力侵蚀，加 `--no-gpu` 仍 100% 完整可用）。[`BENCHMARK.md`](BENCHMARK.md) 中的 1M / 10M 方块基准（[`examples/large_world_benchmark.json`](examples/large_world_benchmark.json)）是在 **32 核 / 128 GB 内存 / RTX 5090** 工作站手动实测（10M 不进 CI），普通笔记本上不要按该工作站耗时预期。

<details>
<summary>从源码编译与无头 CLI（doctor / diag / replay / audit / render / export）</summary>

```bash
# 需 Rust 1.89+ (Edition 2024)；Cargo 会直接内嵌已提交的前端资源，无需 Node.js
cargo build --release --locked --bin ouranix
./target/release/ouranix serve --port 7860 --tcp-port 7861

# 无头 CLI：环境体检 / 诊断包 / 确定性配方回放 / 审计 / 渲染 / 导出 / 安全模式
./target/release/ouranix doctor
./target/release/ouranix diag --out diag.zip
./target/release/ouranix replay examples/jiangnan_pavilion.recipe.json --audit --export ouranix
./target/release/ouranix audit build.litematic --json
./target/release/ouranix render build.litematic --out preview.png
./target/release/ouranix export build.litematic --format blueprint-html
./target/release/ouranix serve --safe-mode

# 独立零依赖产物合同校验器（支持 --badge-svg / --html-report 生成可分享徽章与报告）
python bench/verify.py examples/canal_station_complex.litematic --task examples/tasks/canal_station.json --badge-svg /tmp/badge.svg --html-report /tmp/report.html --strict

# 独立隔离进程 Verify 网页验收服务（上传 .litematic / .schem，不依赖主引擎）
python scripts/verify_web.py --host 127.0.0.1 --port 7870

# 20 题多 Agent 与真实人类偏好（decision_choices.jsonl）评测引擎（支持外部第三方盲测题库 --suite <dir>）
python bench/eval_agents.py --suite examples/tasks/suite_v1 --validate-only

# 20 题 L3 人类双盲投票网页一键部署（默认 7861 端口，一浏览器一票 + IP Hash + 限流）
python scripts/blind_eval_web.py --host 0.0.0.0 --port 7861
```

如需修改前端，请编辑 `web/ts/` 并同步提交编译生成的 `web/js/`：

```bash
pnpm install --frozen-lockfile
pnpm dev                          # 启动 Rust + Vite 热重载开发环境
pnpm typecheck                    # 仅做 TypeScript 类型检查，不输出 JS
pnpm build:web && pnpm check:web  # 编译 JS 并逐字节校验生成产物一致
pnpm build                        # 编译前端并构建内嵌资源的 Rust Release 二进制
```

开发验证与打包（详见 [`docs/CONTRIBUTING.md`](docs/CONTRIBUTING.md)）：

```bash
cargo fmt --all -- --check
OURANIX_NO_AUTO_MC_JAR=1 cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
python bench/test_verify.py -v
python bench/test_eval_agents.py -v
python scripts/check_docs_sync.py
python scripts/build_skills.py --dist release --version 1.8.3
python scripts/package_release.py --version 1.8.3
python scripts/test_packaging.py -v
```

</details>

---

## AI 客户端接入

运行 `./ouranix connect`（Windows：`.\ouranix.exe connect`）交互式写入 **Codex / Claude Code / OpenCode / Antigravity (Gemini) / Pi / Oh My Pi** 全局 MCP 配置，并可选安装 13 套官方 Skills（含面向前沿模型的 ~6 KB 纯工具与识图契约 `ouranix_minimal`）：

```bash
./ouranix connect          # 写入 MCP 客户端配置（并可选安装 13 套官方 Skills）
./ouranix connect --smoke  # 可选：接入后顺手跑一栋 <=60s、零 GPU / 零 client JAR 的样板房冒烟自检，验证整条管线畅通
```

> **`connect` 与 `connect --smoke` 的区别**：`./ouranix connect` 是标准的客户端接入命令，只负责配置 MCP 与可选安装 Skills；加 `--smoke` 会额外执行一次本地样板房构建+物理审计（0 阻断缺陷、无需 GPU 或原版 `.jar`），用于验证环境是否端到端跑通。

或手动添加 Streamable HTTP MCP（其他客户端可用 `./ouranix setup <client>` 查看配置，模板见 [`configs/`](configs/)）：

```json
{
  "mcpServers": {
    "ouranix": {
      "url": "http://127.0.0.1:7860/mcp"
    }
  }
}
```

- 默认 `/mcp` 为 **`?profile=progressive`**（15 个工具：14 核心 + `ouranix_discover_tools`，~16 KB；全部 51 个原生工具均可直接调用或按需发现）。
- 轻量/快模型请直接用默认 `/mcp`（`progressive` 15 工具）配 `skills/ouranix_weak/SKILL.md`，脚本与评测直连继续使用 **Pure-TCP `:7861`**（`scripts/ouranix_tcp.py` / `ouranix tcp`）。*（旧公共入口 `?profile=weak` 已下线并返回 `410 Gone`，原 14 工具 schema 归档于 [`bench/fixtures/weak_profile/`](bench/fixtures/weak_profile/README.md)；完整接入与旧版调试选项见 [`llms.txt`](llms.txt)。）*

<details>
<summary>Pure-TCP Python SDK 示例与远程鉴权</summary>

```python
from scripts.ouranix_tcp import OuranixTCP

with OuranixTCP("127.0.0.1", 7861, world="my_build") as c:
    pal = c.palette_harmony("#8C5A3C", harmony="analogous")["data"]
    c.pipe([
        {"op": "sculpt_terrain", "part_id": "site", "args": {"cx": 0, "cz": 0, "rx": 24, "rz": 24, "profile": "flat", "base_y": 64}},
        {"op": "build_structure", "part_id": "hall", "args": {"kind": "hall_box", "cx": 0, "y": 64, "cz": 0, "w": 15, "h": 11, "d": 13, "wall": pal["wall_ramp"][0], "trim": pal["trim"], "porch_side": "south", "jetty": True}},
        {"op": "build_structure", "part_id": "roof", "args": {"kind": "parametric_roof", "cx": 0, "y": "@hall.roof_y", "cz": 0, "w": 17, "d": 15, "h": 7, "block": pal["roof"], "profile": "concave"}},
    ])
    c.assert_craft_pass()
    c.export("my_build", "litematic", check=True)
```

远程访问需显式开启 `--allow-remote` 并配置令牌（见 [`docs/SECURITY.md`](docs/SECURITY.md) 与 [`configs/ouranix.env.example`](configs/ouranix.env.example)）：

```bash
ouranix serve --allow-remote --auth-token "your-strong-random-secret"
```

</details>

---

## 核心能力

- **双语 3D Studio 与多分支选稿**：单二进制内嵌 Three.js WebGL2 视口，启动后异步提取本机 `.jar` 贴图；Studio 和离线手册都支持 **中文 / EN** 切换、4 套本地参数化向导、崩溃恢复以及 `ouranix_design_choice`（服务端按建筑轴采 2–4 稿出图，在 Studio 右下角用 `1–4` 键对比并原子提交）。
- **可编程几何内核与参数化图元**：33 种参数化建筑原语（`ouranix_build_structure`）与可编程 Rhai 几何内核（`ouranix_eval_sculpt`）并存；强模型可直接调用 `mirror_x/z/xz`、`radial_set`、`repeat_linear`、`bezier3`、`bezier_tube`、`polygon_fill`、`revolve`、`hollow_revolve`、`loft_y`、SDF 原语 `sd_*` 与平滑融合 `smin`/`smax`（支持 `part_id` / `replace_part` / `auto_resolve`）自由建模，不受预设图元边界约束。
- **物理审计、自动修复与 Studio 一次性令牌人工复核**：内置 `audit_craft`（支持 `physical_only=true` 只检物理底线、屏蔽风格代理建议）与 `ouranix_fix` 自动修浮空簇、重力无支撑、屋顶漏洞和封死房间；遇到疑似误杀时，模型须先完成多视图 PNG 自查再调用 `ouranix_inspect_region(mode="appeal_audit")` 上报，由人工在 Ouranix Studio 点击批准签发绑定 `(decision_id, world.revision)` 的一次性 `approval_token` 后方可兑现豁免（严禁 Agent 自批，且任何体素修改即刻失效）。导出文件还可交给独立校验脚本 [`bench/verify.py`](bench/verify.py) 与 20 题 L3 双盲投票站（`scripts/blind_eval_web.py`）复核。
- **多格式导出与配方回放**：支持 Java 存档 `.zip`（含原存档 `.mca` 备份写回与 `session.lock` 检查）、`Litematica v6/v7`、`.schem`、`.schematic`、`.glb`、离线 3D 展厅 `.html`、逐层说明书 `.html`、生存 BOM 以及 `.recipe.json` 确定性回放。

---

## 生态与选型参考

Ouranix 主要给需要确定性编译、独立物理验收、原子回滚和原存档写回的 AI Agent 开发者、服务器主、地图作者与技术向玩家用。如果你需要别的工作流形态，社区里还有这些同类项目可以按需选择：

| 你的核心工作流 / 需求 | 项目 | 开源协议 / 形态 | 定位与特点 |
| --- | --- | --- | --- |
| **需要确定性编译、交叉校验、原子回滚与原存档 `.mca` 安全写回** | **Ouranix（本仓库）** | `AGPL-3.0-or-later`（`bench/` 附 `MIT` 豁免） | 确定性体素编译 · 物理审计与自动修复 · `bench/verify.py`（`MIT`）交叉校验器 · 多分支选稿 · `.litematic` / `.schem` / `.mca` 无损导出 |
| 需要桌面 3D 交互编辑器 + 本机 MCP 共享撤销、全局资源包与基岩版 `.mcstructure` | [BuilderMCP（方块工坊）](https://github.com/IAFEnvoy/BuilderMCP) | `AGPL-3.0`（开源 Tauri 2 + Three.js 桌面端） | 完整交互式 3D 建筑编辑器 + 本机 MCP，支持模组方块检索/收藏、Java `.nbt` / `.litematic` 与基岩版 `.mcstructure`、操作录制回放与透明 PNG 导出 |
| 导入地形投影后用自然语言生成单体或建筑群 `.litematic` 投影 | [梦绘（menghuigit）](https://github.com/chaijiaxiugou/menghuigit) | `GPL-3.0`（开源 Python 本地生成器） | 聚焦导入地形后的自然语言建筑生成（中式/中世纪/现代）与可选施工打样，输出 `.litematic` |
| 直接在游戏内边玩边建，不想切出到外部 MCP / CLI | [SmartBuilder](https://github.com/xuebogod-lab/smartbuilder) | `MIT`（开源 NeoForge `1.21.1` 模组） | 游戏内独立模组，在运行中的 Minecraft 世界里直接进行 AI 辅助建筑规划与施工 |
| 偏好专用 3D 建筑工作台与 Agent 协作体验 | [Archivox](https://github.com/ariamather/Archivox) | 闭源工作台 | 面向 Minecraft 建筑的 3D 工作台交互与 Agent 工作流 |
| 想要零安装网页端直接在线生成，不想折腾本地环境 | [像素景构（PixelBuilder）](https://pixelbuilder.cn/) | 源码可见网页端在线服务（可持续性未知） | 网页端在线生成、无需本地部署；目前无充值入口，长期运营与维护可持续性未知 |

**产品边界（明确不做）**：
- **不做游戏内实时 Mod MCP**：游戏内边玩边建的实时施工归属 `SmartBuilder` 等客户端 Mod 赛道；Ouranix 专注离线可审计、可回滚、可批量写回的体素引擎，避免与 MC 客户端版本和 Mod 加载器强绑定。
- **不做原生基岩版 `.mcstructure` 直出**：基岩版结构可由 `.litematic` / `.schem` / `.mca` 经 Chunker 等通用工具转换，不在本引擎内另行维护基岩版结构直出。
- **不做外延周边工具**：明确不做 YSM 建模、Minecraft Mod 编写、光影包与皮肤制作工具。

*注：以上仅为社区同类项目客观索引，无任何商业赞助、关联合作、排名或评级含义；各项目介绍均据其公开仓库与文档整理，请按自身工作流自行评估选用。*

---

## 社区与文档

- **QQ 交流群：`1134551346`**（问题排查、作品分享、版本更新通知） · **视频归档**：[`docs/VIDEOS.md`](docs/VIDEOS.md)
- **低门槛社区贡献（无需会 Rust）**：[`showcase/`](showcase/README.md)（建筑案例） ｜ [`repro/`](repro/README.md)（最小 `< 200 KB` Bug 复现） ｜ [`tasks/`](tasks/README.md)（外部盲测题库） ｜ [`skills/`](skills/README.md)（风格 Skill） ｜ [`bench/reports/`](bench/reports/README.md)（第三方独立复跑）
- **文档直达**：[`docs/manual.html`](docs/manual.html)（新·独立人类保姆手册，下载双击浏览器直读） ｜ [`docs/MANUAL.md`](docs/MANUAL.md)（完整技术手册） ｜ [`CHANGELOG.md`](CHANGELOG.md)（版本演进） ｜ [`docs/BRAND.md`](docs/BRAND.md)（更名与协议脉络） ｜ [`docs/FAQ.md`](docs/FAQ.md)（常见问题与设计说明） ｜ [`BENCHMARK.md`](BENCHMARK.md)（客观基准与独立校验） ｜ [`llms.txt`](llms.txt)（AI 入口） ｜ [`docs/DESIGN.md`](docs/DESIGN.md)（设计取舍） ｜ [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md)（架构） ｜ [`docs/SECURITY.md`](docs/SECURITY.md)（安全） ｜ [`docs/PROVENANCE.md`](docs/PROVENANCE.md)（溯源合规） ｜ [`docs/CONTRIBUTING.md`](docs/CONTRIBUTING.md)（贡献指南） ｜ [`TODO.md`](TODO.md)（路线图）

<details>
<summary>迁移兼容与已知限制</summary>

- **品牌与协议脉络（Ouranos → Artismix → Ouranix）**：名字随架构阶段变化，作者归属与向后兼容性从未改变；完整更名对照、自 `v1.3.0` 起的 AGPL 过渡与 `<= v1.2.4` 旧包清理原因统一汇总在 [`docs/BRAND.md`](docs/BRAND.md)。历史 `.ouranos` 存档、`ouranos_*` MCP 工具别名、`ouranos_config.json`、`X-Ouranos-Token` 与 `ovox_studio.py` 均保持向后兼容。
- **MC 版本与模组**：离散支持 `1.20.1`、`1.21.1`、`1.21.11`（默认）、`26.3`；支持导入 NeoForge / Fabric / Forge `.jar` 模组与自定义资源包 `.zip` 热切换。
- **零 Mojang 版权贴图与可选 `ffmpeg`**：仓库与发布包均不夹带原版贴图；导出 60fps MP4 运镜/生长视频需本机安装 `ffmpeg`（可用 `ouranix doctor` 一键检查）。

</details>

---

## 鸣谢与赞助贡献者

以下 12 位为 Ouranix 早期付费用户。项目转为 AGPL-3.0 开源后，已向全部付费用户无条件提供退款，1 人申请并已退款；其余用户选择保留，转为赞助，在此致谢。

特别感谢以下在 [爱发电（Chtholli）](https://ifdian.net/a/Chtholli?tab=sponsor) 赞助支持过 **Ouranix** 的全部 12 位朋友（完整名单见 [`CONTRIBUTORS.md`](CONTRIBUTORS.md)）：

| 赞助者 | 赞助者 | 赞助者 | 赞助者 |
| --- | --- | --- | --- |
| [liuzc](https://ifdian.net/u/f677ee380aba11ef842552540025c377) | [爱发电用户\_26cbc](https://ifdian.net/u/26cbcb02eaee11f1b63b5254001e7c00) | [爱发电用户\_FfX9](https://ifdian.net/u/e3c855ba8c6911f1ae4e5254001e7c00) | [爱发电用户\_5HGc](https://ifdian.net/u/cc1ff24e8c3a11f1923b52540025c377) |
| [zhenshiz](https://ifdian.net/a/zhenshiz) | [爱发电用户\_57ebc](https://ifdian.net/u/57ebc508ebb011f19ec952540083324c) | [喀耳刻](https://ifdian.net/u/46180a84fb8611eeb05352540025c377) | [T1ME](https://ifdian.net/a/Millian) |
| [游一王](https://ifdian.net/u/62044ae0a4fe11f18be952540025c377) | [水晶](https://ifdian.net/u/5c6f893ebffe11ed981a52540025c377) | [爱发电用户\_NHVR](https://ifdian.net/u/5a9d3d545a9011ee9eff52540025c377) | [爱发电用户\_bd02e](https://github.com/Iris-Nebula) |

---

## 许可证

- Copyright (c) 2026 Ouranix Contributors.
- 引擎核心（`src/`、`crates/`）与内嵌 Studio（`web/`）基于 **[GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`)](LICENSE)** 开源。
- **两项明确豁免（详见 [`LICENSE-EXCEPTIONS.md`](LICENSE-EXCEPTIONS.md) 与 [`LICENSE`](LICENSE) 第 7 条附加许可）**：
  - **用户创作产物完全豁免**：所有使用 Ouranix 生成的建筑、存档、原理图、渲染成图/视频、BOM、配方及导出展厅/蓝图 HTML/数据包均不受 AGPL 传染约束，创作者保留 100% 版权并可自由用于商业或非商业用途。
  - **校验器与评测套件 `MIT` 豁免**：`bench/`、`examples/tasks/suite_v1/`、`tasks/`、`scripts/verify_web.py` 与 `scripts/blind_eval_web.py` 额外授予 **[MIT 协议](bench/LICENSE)**，任意开源或商业项目、外部评测者均可零 AGPL 义务自由复用、集成进 CI 或独立分叉。
- 本软件非 Minecraft 官方产品，与 Mojang AB / Microsoft 无关。
