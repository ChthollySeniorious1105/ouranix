# Ouranix

**一句话，造一座能走进去的 Minecraft 建筑。**

原生 Rust + GPU 体素引擎 · 50 个 MCP 工具 · Windows / macOS / Linux 双击即开  
不接 AI 也能用：内置 4 套本地参数化向导，30 秒出图

| 江南水榭园林 | 哥特尖顶大教堂 |
| --- | --- |
| ![Jiangnan Courtyard Pavilion](docs/images/showcase_jiangnan_cleanroom.png) | ![Gothic Cathedral](docs/images/showcase_gothic_cleanroom.png) |

**[⬇ 下载预编译包](https://github.com/ChthollySeniorious1105/ouranix/releases/latest)** ｜ **[⚡ 30 秒上手](#30-秒上手)** ｜ **[💬 QQ 交流群：1134551346](#交流群与社区)** ｜ **[🖼 作品墙](GALLERY.md)** ｜ **[📊 可复现测试报告](BENCHMARK.md)** ｜ **[📖 完整手册](docs/MANUAL.md)** ｜ **[🏗 代建服务](SERVICE.md)**

> 同题三向对照（裸拼 / 弱模型 / 完整工作流）：[查看可复现测试报告 (`BENCHMARK.md`) →](BENCHMARK.md)  
> 实操视频：[B 站实操录屏](https://www.bilibili.com/video/BV19ckyzBEWT/) ｜ [渲染合集](https://www.bilibili.com/video/BV1pnkhzEEj2/) ｜ [给 AI Agent 的入口 (`llms.txt`)](llms.txt)
>
> **English Summary**: Native Rust + `wgpu` Minecraft Java (`1.20.1`–`26.3`) 3D voxel engine, 50-tool MCP server (default `/mcp` serves compact `?profile=progressive`, ~15 KB), Pure-TCP (`:7861`), and offline renderer under **`GNU AGPL-3.0-or-later`**. Zero Mojang textures bundled (clean-room procedural fallback until you supply a local client `.jar`).

---

## 30 秒上手

```text
下载 zip → 双击 start_ouranix.bat → 浏览器打开 127.0.0.1:7860
```

前往 [GitHub Releases (Latest)](https://github.com/ChthollySeniorious1105/ouranix/releases/latest) 下载便携包（无需 Node.js / Python）：

- **Windows x64**：解压 `Ouranix-v1.5.5-win64.zip`，双击 **`start_ouranix.bat`**（弱模型双击 **`start_ouranix_weak.bat`**）。
- **Linux x64**：解压 `Ouranix-v1.5.5-linux-x64.tar.gz`，运行 **`./start_ouranix.sh`**。
- **macOS Universal**：解压 `Ouranix-v1.5.5-macos-universal.zip`，双击 **`start_ouranix.command`**（若触发 Gatekeeper 先执行 `xattr -dr com.apple.quarantine . && chmod +x ouranix start_ouranix*.sh start_ouranix*.command`）。

打开 **`http://127.0.0.1:7860/`**（离线手册 `/manual`）即可直接用左侧「建筑向导」生成可走入建筑；未检测到本机 Minecraft 客户端 `.jar` 时提供可选 EULA 引导（自动拉取提取原版贴图），跳过则自动使用净室程序化贴图兜底。

<details>
<summary>从源码编译与 CLI 无头批处理</summary>

```bash
# 需 Rust 1.89+ (Edition 2024)；前端已内嵌二进制，无需 Node.js
cargo build --release --locked --bin ouranix
./target/release/ouranix serve --port 7860 --tcp-port 7861

# 无头 CLI：环境体检 / 诊断包 / 确定性配方回放 / 审计 / 渲染 / 导出
./target/release/ouranix doctor
./target/release/ouranix diag --out diag.zip
./target/release/ouranix replay examples/jiangnan_pavilion.recipe.json --audit --export ouranix
./target/release/ouranix audit build.litematic --json
./target/release/ouranix render build.litematic --out preview.png
./target/release/ouranix export build.litematic --format blueprint-html
./target/release/ouranix serve --safe-mode   # 跳过损坏存档/第三方模组安全启动
```

开发模式热重载与验证（详情见 [`docs/CONTRIBUTING.md`](docs/CONTRIBUTING.md)）：

```bash
pnpm install --frozen-lockfile && pnpm dev
cargo fmt --all -- --check
OURANIX_NO_AUTO_MC_JAR=1 cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
python scripts/check_docs_sync.py
```

</details>

---

## AI 客户端接入

### 1. 一键交互式配置（推荐）

```bash
./ouranix connect
```

交互式选择 **Codex / Claude Code / OpenCode / Antigravity (Gemini) / Pi / Oh My Pi (`omp.sh`)** 自动写入全局 MCP 配置并可选安装全部 12 套官方 Skills（11 套主控与风格专精 + 1 套弱模型专用 `ouranix_weak`）；其他客户端可用 `./ouranix setup <claude|codex|cursor|gemini|opencode|pi|omp|vscode|cline|desktop>` 查看配置片段（模板见 [`configs/`](configs/)）。

### 2. 手动 MCP 配置（Streamable HTTP）

```json
{
  "mcpServers": {
    "ouranix": {
      "url": "http://127.0.0.1:7860/mcp"
    }
  }
}
```

- 默认 `/mcp` 使用 **`?profile=progressive`**（13 核心工具 + `ouranix_discover_tools`，~15 KB；全部 50 个原生工具均可直接调用或按需发现，支持 `compact: true` 精简回执）。
- 一次展开全部 50 工具 schema：`http://127.0.0.1:7860/mcp?profile=full`（或按域裁剪 `?domains=world,build,audit` / `?exclude=mods,display`）。
- 轻量 / 快模型推荐 Pure-TCP `:7861` 或 `http://127.0.0.1:7860/mcp?profile=weak`（14 工具 + 完整 `kind` 枚举）。更多给 Agent 的分级选型与避坑清单见 [`llms.txt`](llms.txt)。

<details>
<summary>Pure-TCP 直连示例（Python SDK）与局域网远程鉴权</summary>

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

远程访问需显式开启 `--allow-remote` 并配置持久化令牌（见 [`docs/SECURITY.md`](docs/SECURITY.md) 与 [`configs/ouranix.env.example`](configs/ouranix.env.example)）：

```bash
ouranix serve --allow-remote --auth-token "your-strong-random-secret"
```

</details>

---

## 核心能力与导出

- **开箱即用 Studio**：服务秒起并异步后台提取本机原版 `.jar` 贴图；收敛为核心 5 项左侧栏 + 折叠抽屉；内置 4 套本地参数化向导、跨重启版本快照与崩溃恢复。
- **确定性体检与自动闭环修复**：`audit_craft` 区分阻塞结构缺陷（浮空、重力无支撑、漏风、封闭不可达室内）与非阻塞审美建议（三段明度分布、点缀面积占比、16×16 局部材质密度）；常见阻塞缺陷可通过 `ouranix_fix`（幂等安全）一键闭环修复；`build_structure` 对未识别参数强制回显 `ignored_args` 与提示。
- **全格式导出与作品出图**：MC 存档 `.zip`（支持原存档 `.mca` 备份原地写回与 `session.lock` 校验）、`Litematica v6/v7`、`.schem`、`.schematic`、`.glb`、离线 3D 展厅 `.html`、逐层乐高说明书 `.html`、生存 BOM、自动生长数据包，以及作品卡 `.png` 与带比例尺剖面图 `.png`。

---

## 交流群与社区

- **QQ 交流群：`1134551346`**（问题排查、作品分享、版本更新通知、定制代建沟通）
- **作品墙与投稿**：[`GALLERY.md`](GALLERY.md)（欢迎把你的 `.ouranix` 工程与截图 PR 进来，或在 QQ 群 `1134551346` 投稿）
- **透明代建与技术服务**：[`SERVICE.md`](SERVICE.md)（明码标价、交付清单与边界白纸黑字）
- **B 站视频**：[实操录屏](https://www.bilibili.com/video/BV19ckyzBEWT/) ｜ [渲染合集](https://www.bilibili.com/video/BV1pnkhzEEj2/)

---

## 文档导航

| 文档 | 说明 |
| --- | --- |
| [`BENCHMARK.md`](BENCHMARK.md) | 同题三向对照可复现测试报告、完整复现脚本与 `comparison_metrics.json` 原文 |
| [`GALLERY.md`](GALLERY.md) | 静态作品墙与可下载 `.ouranix` 示例工程 |
| [`SERVICE.md`](SERVICE.md) | 服务器主城代建透明报价单、交付清单与边界说明 |
| [`llms.txt`](llms.txt) | 面向 AI Agent 的机器可读入口（3 档 profile 选型、50 工具分组、失败恢复清单） |
| [`docs/DESIGN.md`](docs/DESIGN.md) | 工程设计与架构取舍长文（单二进制、分级投喂、净室合规、审计边界） |
| [`docs/MANUAL.md`](docs/MANUAL.md) | 中文完整使用手册与 12 套官方 Skill（11 + 1 弱模型专用）说明 |
| [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) | 模块拓扑、并发锁序与前端架构说明 |
| [`docs/SECURITY.md`](docs/SECURITY.md) | 鉴权、路径隔离、严格 CSP 与威胁模型 |
| [`docs/PROVENANCE.md`](docs/PROVENANCE.md) / [`docs/CONTRIBUTING.md`](docs/CONTRIBUTING.md) | 资产溯源合规与开发者贡献指南 |

<details>
<summary>Skills 安装、发布打包脚本与仓库目录导航</summary>

```bash
python scripts/check_docs_sync.py
python scripts/build_skills.py --install ~/.gemini/config/skills --skills ouranix_architect_survival ouranix_style_chinese
python scripts/build_skills.py --dist release --version 1.5.5
python scripts/package_release.py --version 1.5.5
python scripts/test_packaging.py -v
```

- [`src/`](src/) — Rust 引擎、50 工具 MCP、Pure-TCP、离线渲染、自动修复与作品卡/剖面图生成器
- [`web/`](web/) — 零构建模块化 Three.js WebGL2 Ouranix Studio 与离线手册（内嵌至二进制）
- [`docs/`](docs/) — 手册、设计、架构、安全、资产溯源与贡献文档
- [`examples/`](examples/) — 三档同命题 `.ouranix` 示例工程与 `comparison_metrics.json`
- [`skills/`](skills/)（12 套：11 套主控与风格 + 1 套 `ouranix_weak`）/ [`configs/`](configs/) / [`scripts/`](scripts/) / [`licenses/`](licenses/)

</details>

---

## 迁移说明与已知限制

- **品牌迁移（Ouranos → Artismix → Ouranix）**：历史 `.ouranos` 存档、`ouranos_*` MCP 工具别名、`ouranos_config.json`、`X-Ouranos-Token` 与 `ovox_studio.py` 均保持向后兼容。
- **MC 版本与模组**：离散支持 `1.20.1`、`1.21.1`、`1.21.11`（默认）、`26.3`；支持导入 NeoForge / Fabric / Forge `.jar` 模组与自定义资源包 `.zip` 热切换。
- **零 Mojang 版权贴图与可选 `ffmpeg`**：遵循 Mojang EULA，仓库与发布包均不夹带原版贴图；导出 60fps MP4 运镜/生长视频需本机安装 `ffmpeg`（Windows `winget install Gyan.FFmpeg` / macOS `brew install ffmpeg` / Linux `sudo apt install ffmpeg`，可用 `ouranix doctor` 一键检查）。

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
