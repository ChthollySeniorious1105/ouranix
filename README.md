# Ouranix — Rust + GPU Minecraft 体素引擎与 AI 建筑工坊

**Ouranix** 是一个基于 Rust 与 `wgpu`（DX12 / Vulkan / Metal，无独显自动回退多核 CPU）的 **Minecraft Java Edition**（`1.20.1` / `1.21.1` / `1.21.11` / `26.3` + Litematica `v6`/`v7`）本地 3D 体素编辑引擎与 MCP 服务端。双击即开浏览器 3D 视口（**Ouranix Studio**），无需 Node.js / Python，内置本地参数化模板（不连 AI 也能立刻生成可走入建筑）、跨重启版本快照、结构自动修复与多格式导出。

> **Quick Links**：**[⬇ 下载预编译包 (Releases)](https://github.com/ChthollySeniorious1105/ouranix/releases/latest)** ｜ **[⚡ 一键连 AI (`ouranix connect`)](#ai-客户端接入)** ｜ **[▶ 实操录屏 (B 站)](https://www.bilibili.com/video/BV19ckyzBEWT/)** ｜ **[渲染合集](https://www.bilibili.com/video/BV1pnkhzEEj2/)** ｜ **[完整手册 (`docs/MANUAL.md`)](docs/MANUAL.md)** ｜ **[鸣谢与赞助者 (`CONTRIBUTORS.md`)](CONTRIBUTORS.md)**
>
> **English Summary**: Native Rust + `wgpu` Minecraft Java (`1.20.1`–`26.3`) 3D voxel editor, 50-tool MCP server (default `/mcp` serves compact `?profile=progressive`, ~15 KB), Pure-TCP (`:7861`), and offline renderer under **`GNU AGPL-3.0-or-later`**. Zero Mojang textures bundled (clean-room procedural atlas until you supply a local client `.jar`).

---

## 效果对比与实操录屏

| 江南水榭园林（净室程序化贴图 · GPU 离线渲染） | 哥特尖顶大教堂（净室程序化贴图 · GPU 离线渲染） |
| --- | --- |
| ![Jiangnan Courtyard Pavilion — Clean-Room GPU Render](docs/images/showcase_jiangnan_cleanroom.png) | ![Gothic Cathedral — Clean-Room GPU Render](docs/images/showcase_gothic_cleanroom.png) |

### 同命题三向实证对照（临水钟楼驿站 · 可下载 `.ouranix` 工程）

同镜头外观 3/4 透视与 **同高度 `Y=68` 平面剖切** 对照（零 Mojang 贴图净室模式生成，点击工程链接可直接拖入 Studio 复查）：

| 对比维度 | ① 基础裸拼（原始方盒） | ② Weak 引导（14 工具 + 配色求解） | ③ 完整 / 建筑群工作流（多建筑 + 室内精装） |
| --- | --- | --- | --- |
| **外观（3/4 透视）** | ![Baseline Exterior](docs/images/compare_baseline_ext.png) | ![Weak Exterior](docs/images/compare_weak_ext.png) | ![Complex Exterior](docs/images/compare_complex_ext.png) |
| **同高度 `Y=68` 剖切** | ![Baseline Cutaway Y=68](docs/images/compare_baseline_cut.png) | ![Weak Cutaway Y=68](docs/images/compare_weak_cut.png) | ![Complex Cutaway Y=68](docs/images/compare_complex_cut.png) |
| **工程下载** | [`canal_station_baseline.ouranix`](examples/canal_station_baseline.ouranix)（2.4 KB） | [`canal_station_weak.ouranix`](examples/canal_station_weak.ouranix)（6.2 KB） | [`canal_station_complex.ouranix`](examples/canal_station_complex.ouranix)（14.9 KB） |
| **方块 / 状态 / 命名部件** | `5,939` / `4` / `2` | `14,793` / `42` / `5` | `32,961` / `132` / `22` |
| **`audit_craft` 判定** | **`FAIL`** · `28/D` · 2 阻塞缺陷 | **`PASS`** · `86/S` · 0 阻塞缺陷 | **`PASS`** · `73/B` · 0 阻塞缺陷 |

> 复现脚本：[`scripts/generate_showcase.py`](scripts/generate_showcase.py) 与 [`scripts/generate_comparison_examples.py`](scripts/generate_comparison_examples.py)（指标见 [`examples/comparison_metrics.json`](examples/comparison_metrics.json)）。

---

## 核心特性

- **开箱即用 Studio（收敛界面 + 零冷启动白屏）**：服务秒起并异步后台提取本机原版 `.jar` 贴图；左侧栏收敛为核心 5 项 + 可折叠「更多」抽屉；内置 **4 类本地参数化建筑向导**，无需配置任何 AI Agent 即可一键生成可走入建筑。
- **高效 MCP 与弱模型友好**：默认 `/mcp` 启用 **`progressive` 渐进式披露**（13 核心工具 + `ouranix_discover_tools`，~15 KB，较 50 工具全量 ~100 KB 节省首轮 ~2 万 token）；需要全量时显式连接 `/mcp?profile=full`；轻量模型可用 `/mcp?profile=weak`（14 工具 + 完整 `kind` JSON Schema `enum`）或 Pure-TCP `:7861`。
- **可见的安全与自动闭环修复**：轻量 `.ouranix` 版本快照支持跨重启历史回滚与异常退出崩溃恢复；`audit_craft` 检出缺陷可直接通过 **`ouranix_fix`**（或 Studio「一键智能修复」）闭环修复；所有导出前展示体积/部件/覆盖风险预览。
- **全格式导出与一键出图**：支持 MC 存档 `.zip`（含原存档原地 `.mca` 备份写回与 `session.lock` 校验）、`Litematica v6/v7`、`.schem`、`.schematic`、`.glb`、离线 3D 展厅 `.html`、乐高式逐层说明书 `.html`、生存材料总账 BOM、自动生长数据包，以及 **作品卡 `.png`** 与 **带尺寸比例尺水平剖面图 `.png`** 一键导出。

---

## 快速上手

### 方式一：下载预编译包

前往 [GitHub Releases (Latest)](https://github.com/ChthollySeniorious1105/ouranix/releases/latest) 下载：

- **Windows x64**：解压 `Ouranix-v1.5.3-win64.zip`，双击 **`start_ouranix.bat`**（弱模型双击 **`start_ouranix_weak.bat`**）。
- **Linux x64**：解压 `Ouranix-v1.5.3-linux-x64.tar.gz`，运行 **`./start_ouranix.sh`**。
- **macOS Universal**：解压 `Ouranix-v1.5.3-macos-universal.zip`，双击 **`start_ouranix.command`**（如遇 Gatekeeper 拦截先执行 `xattr -dr com.apple.quarantine . && chmod +x ouranix start_ouranix*.sh start_ouranix*.command`）。

启动后浏览器访问 **`http://127.0.0.1:7860/`**（离线手册 `/manual`）。未检测到本机 Minecraft 客户端 `.jar` 时提供可选 EULA 引导弹窗（同意官方 [Minecraft EULA](https://www.minecraft.net/zh-hans/eula) 后自动拉取提取贴图，关闭则保留底部 Fallback 提示）。便携数据默认存放于程序旁（可用 `--data-dir` / `OURANIX_DATA_DIR` 指定独立目录以便平滑升级）。

### 方式二：从源码编译

```bash
# 需 Rust 1.89+ (Edition 2024)；前端已内嵌二进制，无需 Node.js
cargo build --release --locked --bin ouranix
./target/release/ouranix serve --port 7860 --tcp-port 7861

# 无头 CLI 批处理（审计 / 渲染 / 导出）
./target/release/ouranix audit build.litematic --json
./target/release/ouranix render build.litematic --out preview.png
./target/release/ouranix export build.litematic --format blueprint-html
```

<details>
<summary>开发模式（前后端热重载）与完整测试命令</summary>

```bash
# 前后端热重载开发模式（需 pnpm，数据隔离在 .ouranix-dev/，详情见 docs/CONTRIBUTING.md）
pnpm install --frozen-lockfile && pnpm dev

# 完整质量验证
cargo fmt --all -- --check
OURANIX_NO_AUTO_MC_JAR=1 cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo bench --bench core_bench
python scripts/check_docs_sync.py
```

</details>

---

## AI 客户端接入

### 1. 一键交互式配置（推荐）

```bash
./ouranix connect
```

交互式选择 **Codex / Claude Code / OpenCode / Antigravity (Gemini) / Pi / Oh My Pi (`omp.sh`)** 自动写入全局 MCP 配置并可选安装全部 12 套 Agent Skills；其他客户端可用 `./ouranix setup <claude|codex|cursor|gemini|opencode|pi|omp|vscode|cline|desktop>` 查看配置模板（模板见 [`configs/`](configs/)）。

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

- 默认 `/mcp` 使用 **`?profile=progressive`**（13 核心工具 + `ouranix_discover_tools`，体积 ~15 KB；全部 50 个工具均可直接调用或按需发现，且支持 `compact: true` 精简回执）。
- 需要一次展开全部 50 工具 schema 时使用 `http://127.0.0.1:7860/mcp?profile=full`，或按域裁剪 `?domains=world,build,audit` / `?exclude=mods,display`。
- 轻量 / 快模型推荐 Pure-TCP `:7861` 或 `http://127.0.0.1:7860/mcp?profile=weak`（14 工具 + 完整枚举）。

### 3. Pure-TCP 直连示例（Python SDK）

```python
from scripts.ouranix_tcp import OuranixTCP

with OuranixTCP("127.0.0.1", 7861, world="my_build") as c:
    pal = c.palette_harmony("#8C5A3C", harmony="analogous")["data"]
    c.pipe([
        {"op": "sculpt_terrain", "part_id": "site", "args": {"cx": 0, "cz": 0, "rx": 24, "rz": 24, "profile": "flat", "base_y": 64}},
        {"op": "build_structure", "part_id": "hall", "args": {"kind": "hall_box", "cx": 0, "y": 64, "cz": 0, "w": 15, "h": 11, "d": 13, "wall": pal["wall_ramp"][0], "trim": pal["trim"], "porch_side": "south", "jetty": True}},
        {"op": "build_structure", "part_id": "roof", "args": {"kind": "parametric_roof", "cx": 0, "y": "@hall.roof_y", "cz": 0, "w": 17, "d": 15, "h": 7, "block": pal["roof"], "profile": "concave"}},
        {"op": "build_structure", "part_id": "tree_e", "args": {"kind": "tree", "x": 14, "y": 65, "z": 10, "species": "oak", "height": 9}},
        {"op": "build_structure", "part_id": "tree_w", "args": {"kind": "tree", "x": -14, "y": 65, "z": -8, "species": "birch", "height": 8}},
    ])
    c.assert_craft_pass()
    c.export("my_build", "litematic", check=True)
```

<details>
<summary>局域网 / 远程访问（<code>--allow-remote</code> + 持久化 <code>.env</code> 令牌）与安全边界</summary>

```bash
ouranix serve --allow-remote --auth-token "your-strong-random-secret"
```

- 支持在项目根目录 `.env` 或 `configs/ouranix.env` 中配置 `OURANIX_AUTH_TOKEN=...`（参考 [`configs/ouranix.env.example`](configs/ouranix.env.example)，或通过 `ouranix connect --auth-token <SECRET> --save-token` 持久化；优先级：CLI > 环境变量 > `./.env` > `<data_dir>/.env` > `configs/ouranix.env`）。
- HTTP / MCP 使用 `Authorization: Bearer <TOKEN>` 或 `X-Ouranix-Token: <TOKEN>`；浏览器通过 `POST /api/auth/session` 或首次 `?token=<TOKEN>`（303 重定向写入 `HttpOnly` Cookie）。完整安全模型见 [`docs/SECURITY.md`](docs/SECURITY.md)。

</details>

---

## 文档、Skills 与打包

- **使用与工程文档**：[中文使用手册 (`docs/MANUAL.md`)](docs/MANUAL.md) ｜ [架构说明 (`docs/ARCHITECTURE.md`)](docs/ARCHITECTURE.md) ｜ [安全策略 (`docs/SECURITY.md`)](docs/SECURITY.md) ｜ [资产溯源 (`docs/PROVENANCE.md`)](docs/PROVENANCE.md) ｜ [贡献指南 (`docs/CONTRIBUTING.md`)](docs/CONTRIBUTING.md) ｜ [贡献者与赞助者 (`CONTRIBUTORS.md`)](CONTRIBUTORS.md)
- **Agent Skills（12 套）**：位于 [`skills/`](skills/)（生存向、色彩向、建筑群、8 套风格专精与 `ouranix_weak`），公共脚本位于 [`scripts/ouranix_tcp.py`](scripts/ouranix_tcp.py) / [`scripts/ouranix_canvas.py`](scripts/ouranix_canvas.py)。

<details>
<summary>Skills 安装、发布打包脚本与仓库目录导航</summary>

```bash
python scripts/check_docs_sync.py
python scripts/build_skills.py --install ~/.gemini/config/skills --skills ouranix_architect_survival ouranix_style_chinese
python scripts/build_skills.py --dist release --version 1.5.3
python scripts/package_release.py --version 1.5.3
python scripts/test_packaging.py -v
```

- [`src/`](src/) — Rust 引擎、50 工具 MCP、Pure-TCP、离线渲染、自动修复与作品卡/剖面图生成器
- [`web/`](web/) — 零构建模块化 Three.js WebGL2 Ouranix Studio 与离线手册（内嵌至二进制）
- [`docs/`](docs/) — 手册、架构、安全、资产溯源与贡献文档
- [`examples/`](examples/) — 三档同命题 `.ouranix` 示例工程与 `comparison_metrics.json`
- [`skills/`](skills/) / [`configs/`](configs/) / [`scripts/`](scripts/) / [`licenses/`](licenses/) — 技能、客户端配置模板、工具脚本与第三方许可证清单

</details>

---

## 常见问题、迁移说明与已知限制

- **品牌迁移（Ouranos → Artismix → Ouranix）**：本项目曾用名 _Ouranos_ 与 _Artismix_，现已统一命名为 **Ouranix**。现有 `.ouranos` 存档、`ouranos_*` MCP 工具别名、`ouranos_config.json`、`X-Ouranos-Token` 与 `ovox_studio.py` 均保持向后兼容。
- **MC 版本与模组支持**：支持 `1.20.1`、`1.21.1`、`1.21.11`（默认）、`26.3` 四个离散版本（不单独支持 `1.21.2–1.21.10`）；支持导入 NeoForge / Fabric / Forge `.jar` 模组、Create / Copycats+ 子体素材质与自定义资源包 `.zip` 热切换。
- **零 Mojang 版权贴图**：遵循 Mojang EULA，不分发任何原版贴图；未提供本机 `.jar` 时自动使用内置 16×16 净室程序化图集兜底。
- **启发式审计与弱模型门禁**：`audit_craft` 是确定性启发式结构体检器（非主观审美结论），仅在 `?profile=weak` 或 Pure-TCP `export(..., check=True)` 时阻断未通过导出；检出的常见阻塞项可直接通过 `ouranix_fix` 自动修复。
- **运行定位**：定位于单机或受控局域网工具；开启 `--allow-remote` 时强制令牌鉴权，远程部署建议配合反向代理或 VPN/SSH 隧道（见 [`docs/SECURITY.md`](docs/SECURITY.md)）。

---

## 鸣谢与赞助贡献者

特别感谢以下在 [爱发电（Chtholli）](https://ifdian.net/a/Chtholli?tab=sponsor) 赞助支持过 **Ouranix** 的全部 12 位朋友（完整名单见 [`CONTRIBUTORS.md`](CONTRIBUTORS.md)，点击昵称直达个人空间）：

| 赞助者 | 赞助者 | 赞助者 | 赞助者 |
| --- | --- | --- | --- |
| [liuzc](https://ifdian.net/u/f677ee380aba11ef842552540025c377) | [爱发电用户\_26cbc](https://ifdian.net/u/26cbcb02eaee11f1b63b5254001e7c00) | [爱发电用户\_FfX9](https://ifdian.net/u/e3c855ba8c6911f1ae4e5254001e7c00) | [爱发电用户\_5HGc](https://ifdian.net/u/cc1ff24e8c3a11f1923b5254001e7c00) |
| [zhenshiz](https://ifdian.net/a/zhenshiz) | [爱发电用户\_57ebc](https://ifdian.net/u/57ebc508ebb011f19ec952540083324c) | [喀耳刻](https://ifdian.net/u/46180a84fb8611eeb05352540025c377) | [T1ME](https://ifdian.net/a/Millian) |
| [游一王](https://ifdian.net/u/62044ae0a4fe11f18be952540025c377) | [水晶](https://ifdian.net/u/5c6f893ebffe11ed981a52540025c377) | [爱发电用户\_NHVR](https://ifdian.net/u/5a9d3d545a9011ee9eff52540025c377) | [爱发电用户\_bd02e](https://ifdian.net/u/bd02e79a66d911efbc3d52540025c377) |

---

## 许可证

- Copyright (c) 2026 Ouranix Contributors.
- 源码基于 **[GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`)](LICENSE)** 开源；用户创作的建筑、存档、原理图与渲染成图版权 100% 归创作者所有。本软件非 Minecraft 官方产品，与 Mojang AB / Microsoft 无关。
