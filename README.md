# Ouranix

**给 AI Agent 的 Minecraft 建筑引擎。**

原生 Rust + `wgpu` 体素引擎 · **51 个 MCP 工具** · 三档 Profile（`progressive` / `full` / `weak` + Pure-TCP 弱模型也能跑）· 确定性审计与独立校验 · `GNU AGPL-3.0`

> 玩家想直接体验？启动后点左侧「本地向导 / 5 分钟茶坊教程」即可直接出图导出，**不需要配置 MCP**。

| 江南水榭园林 | 哥特尖顶大教堂 |
| --- | --- |
| ![Jiangnan Courtyard Pavilion](docs/images/showcase_jiangnan_cleanroom.png) | ![Gothic Cathedral](docs/images/showcase_gothic_cleanroom.png) |

**[⬇ 下载预编译包](https://github.com/ChthollySeniorious1105/ouranix/releases/latest)** ｜ **[⚡ 快速启动与 MCP 接入](#快速启动与-mcp-接入)** ｜ **[📊 基准评测与独立校验](BENCHMARK.md)** ｜ **[🤖 `llms.txt`](llms.txt)** ｜ **[💬 QQ 交流群：1134551346](#社区与文档)**

> **独立验收与可复现基准**：零依赖 `.litematic` / `.schem` 物理与合同校验器 [`bench/verify.py`](bench/verify.py) + 20 题多 Agent / 真实人类偏好（`decision_choices.jsonl`）评测引擎 [`bench/eval_agents.py`](bench/eval_agents.py)：[查看 `BENCHMARK.md` →](BENCHMARK.md)  
> **演示视频**：[B 站源码与实操录屏](https://www.bilibili.com/video/BV19ckyzBEWT/) ｜ [渲染合集](https://www.bilibili.com/video/BV1pnkhzEEj2/)
>
> **English Summary**: Native Rust + `wgpu` Minecraft Java (`1.20.1`–`26.3`) architectural voxel engine built for AI agents — **51 MCP tools** across three profiles (`progressive` ~16 KB default, `full`, and 14-tool `weak` + Pure-TCP `:7861`), deterministic structural auditing, independent `.litematic` contract verification (`bench/verify.py`), and local offline rendering under **`GNU AGPL-3.0-or-later`**. Zero Mojang textures bundled (clean-room procedural fallback until you supply a local client `.jar`).

---

## 快速启动与 MCP 接入

```text
解压便携包 → 启动 ouranix serve → 运行 ./ouranix connect --smoke 接入你的 Agent 并验收首栋建筑
（纯玩家可跳过 connect，直接浏览器打开 127.0.0.1:7860 使用本地向导与 5 分钟教程）
```

前往 [GitHub Releases (Latest)](https://github.com/ChthollySeniorious1105/ouranix/releases/latest) 下载便携包（无需 Node.js / Python）：

- **Windows x64**：解压 `Ouranix-v1.6.2-win64.zip`，双击 **`start_ouranix.bat`**（弱模型双击 **`start_ouranix_weak.bat`**）。
- **Linux x64**：解压 `Ouranix-v1.6.2-linux-x64.tar.gz`，运行 **`./start_ouranix.sh`**。
- **macOS Universal**：解压 `Ouranix-v1.6.2-macos-universal.zip`，双击 **`start_ouranix.command`**（若触发 Gatekeeper 先执行 `xattr -dr com.apple.quarantine . && chmod +x ouranix start_ouranix*.sh start_ouranix*.command`）。

打开 **`http://127.0.0.1:7860/`**（离线手册 `/manual`、统一错误码 `/manual#errors`）即可直接点开左侧「任务向导」中的 **5 分钟茶坊教程工程**（一键载入 → 改屋顶 → 开窗 → 导出 `.litematic`），或用 4 套本地参数化向导直接生成可走入建筑；未检测到本机 Minecraft 客户端 `.jar` 时提供可选 EULA 引导（提取原版贴图），跳过则自动使用净室程序化贴图兜底。

> **GPU vs CPU 说明**：硬件 GPU 主要加速离线光线追踪、水力侵蚀、宏观地形与俯视小地图；体素编辑、网格化、结构审计与 NBT 导出均运行于多核原生 CPU（加 `--no-gpu` 仍可 100% 完整使用）。1M / 10M 大世界与 GPU/CPU 实测表见 [`BENCHMARK.md`](BENCHMARK.md)。

<details>
<summary>从源码编译与无头 CLI（doctor / diag / replay / audit / render / export）</summary>

```bash
# 需 Rust 1.89+ (Edition 2024)；前端已内嵌二进制，无需 Node.js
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
```

开发验证与打包（详见 [`docs/CONTRIBUTING.md`](docs/CONTRIBUTING.md)）：

```bash
cargo fmt --all -- --check
OURANIX_NO_AUTO_MC_JAR=1 cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
python bench/test_verify.py -v
python bench/test_eval_agents.py -v
python scripts/check_docs_sync.py
python scripts/build_skills.py --dist release --version 1.6.2
python scripts/package_release.py --version 1.6.2
python scripts/test_packaging.py -v
```

</details>

---

## AI 客户端接入

一条命令自动写入 **Codex / Claude Code / OpenCode / Antigravity (Gemini) / Pi / Oh My Pi** 全局 MCP 配置、可选安装 12 套官方 Skills，并支持 `--smoke` 零 GPU / 零 client JAR 一键出你的第一栋 0 阻断建筑：

```bash
./ouranix connect --smoke
```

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

- 默认 `/mcp` 为 **`?profile=progressive`**（14 核心工具 + `ouranix_discover_tools`，~16 KB；全部 51 个原生工具均可直接调用或按需发现）。
- 一次展开全部 51 工具：`?profile=full`；轻量 / 快模型推荐 Pure-TCP `:7861` 或 `?profile=weak`（14 工具 + 完整 `kind` 枚举）。详见 [`llms.txt`](llms.txt)。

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

- **实时 Studio 与引擎侧多分支决策**：单二进制内嵌 Three.js WebGL2 视口，服务秒起并异步提取本机 `.jar` 贴图；内置 4 套参数化向导、崩溃恢复与持久化设计分支（`ouranix_design_choice` 默认开启：引擎沿真实建筑轴采样 2–4 稿并服务端出缩略图，Studio 右下角弹窗键盘 `1-4` 预览/分屏对比后原子敲定并自动复审）。
- **物理门禁与闭环修复**：引擎内置 `audit_craft`（面向 Agent/Fixer 的内部反馈信号）+ `ouranix_fix` 自动修复浮空、重力无支撑、屋顶漏风与封闭不可达室内；同时提供零依赖独立校验器 [`bench/verify.py`](bench/verify.py) 直接对导出产物执行客观验收。
- **多格式导出与复现**：Java 存档 `.zip`（支持原存档 `.mca` 备份写回与 `session.lock` 校验）、`Litematica v6/v7`、`.schem`、`.schematic`、`.glb`、离线 3D 展厅 `.html`、逐层乐高说明书 `.html`、生存 BOM，以及确定性 `.recipe.json` 配方回放。

---

## 社区与文档

- **QQ 交流群：`1134551346`**（问题排查、作品分享、版本更新通知） · **B 站**：[实操录屏](https://www.bilibili.com/video/BV19ckyzBEWT/) ｜ [渲染合集](https://www.bilibili.com/video/BV1pnkhzEEj2/)
- **文档直达**：[`BENCHMARK.md`](BENCHMARK.md)（客观基准与独立校验） ｜ [`docs/MANUAL.md`](docs/MANUAL.md)（完整手册） ｜ [`llms.txt`](llms.txt)（AI 入口） ｜ [`docs/DESIGN.md`](docs/DESIGN.md)（设计取舍） ｜ [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md)（架构） ｜ [`docs/SECURITY.md`](docs/SECURITY.md)（安全） ｜ [`docs/PROVENANCE.md`](docs/PROVENANCE.md)（溯源合规） ｜ [`docs/CONTRIBUTING.md`](docs/CONTRIBUTING.md)（贡献指南）

<details>
<summary>迁移兼容与已知限制</summary>

- **品牌迁移（Ouranos → Artismix → Ouranix）**：历史 `.ouranos` 存档、`ouranos_*` MCP 工具别名、`ouranos_config.json`、`X-Ouranos-Token` 与 `ovox_studio.py` 均保持向后兼容。
- **MC 版本与模组**：离散支持 `1.20.1`、`1.21.1`、`1.21.11`（默认）、`26.3`；支持导入 NeoForge / Fabric / Forge `.jar` 模组与自定义资源包 `.zip` 热切换。
- **零 Mojang 版权贴图与可选 `ffmpeg`**：仓库与发布包均不夹带原版贴图；导出 60fps MP4 运镜/生长视频需本机安装 `ffmpeg`（可用 `ouranix doctor` 一键检查）。

</details>

---

## 鸣谢与赞助贡献者

特别感谢以下在 [爱发电（Chtholli）](https://ifdian.net/a/Chtholli?tab=sponsor) 赞助支持过 **Ouranix** 的全部 12 位朋友（完整名单见 [`CONTRIBUTORS.md`](CONTRIBUTORS.md)）：

| 赞助者 | 赞助者 | 赞助者 | 赞助者 |
| --- | --- | --- | --- |
| [liuzc](https://ifdian.net/u/f677ee380aba11ef842552540025c377) | [爱发电用户\_26cbc](https://ifdian.net/u/26cbcb02eaee11f1b63b5254001e7c00) | [爱发电用户\_FfX9](https://ifdian.net/u/e3c855ba8c6911f1ae4e5254001e7c00) | [爱发电用户\_5HGc](https://ifdian.net/u/cc1ff24e8c3a11f1923b52540025c377) |
| [zhenshiz](https://ifdian.net/a/zhenshiz) | [爱发电用户\_57ebc](https://ifdian.net/u/57ebc508ebb011f19ec952540083324c) | [喀耳刻](https://ifdian.net/u/46180a84fb8611eeb05352540025c377) | [T1ME](https://ifdian.net/a/Millian) |
| [游一王](https://ifdian.net/u/62044ae0a4fe11f18be952540025c377) | [水晶](https://ifdian.net/u/5c6f893ebffe11ed981a52540025c377) | [爱发电用户\_NHVR](https://ifdian.net/u/5a9d3d545a9011ee9eff52540025c377) | [爱发电用户\_bd02e](https://ifdian.net/u/bd02e79a66d911efbc3d52540025c377) |

---

## 许可证

- Copyright (c) 2026 Ouranix Contributors.
- 源码基于 **[GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`)](LICENSE)** 开源；用户创作的建筑、存档、原理图与渲染成图版权 100% 归创作者所有。本软件非 Minecraft 官方产品，与 Mojang AB / Microsoft 无关。
