# Ouranix — Rust + GPU Minecraft Voxel Editor & AI Tool Server

> **English Summary**: **Ouranix** is a native Rust + `wgpu` (Vulkan / DX12 / Metal) Minecraft Java Edition (`1.20.1`, `1.21.1`, `1.21.11`, `26.3`; Litematica `v6`/`v7`) 3D editor, 49-tool MCP server (`/mcp`), lightweight Pure-TCP server (`:7861`), and offline renderer under **`GNU AGPL-3.0-or-later`**. Zero Mojang textures are bundled (uses a clean-room procedural atlas unless a local Minecraft client `.jar` is provided). Download prebuilt Windows/Linux/macOS archives from [Releases](https://github.com/ChthollySeniorious1105/ouranix/releases/latest) or build from source with `cargo build --release --bin ouranix`.

**Ouranix**（原名 _Ouranos_ / _Artismix_）是一个基于 Rust 和 `wgpu`（DX12 / Vulkan / Metal，支持 Windows x64、Linux x64 与 macOS Universal，无独显时自动回退至多核 CPU Rayon）的 **Minecraft Java Edition**（`1.20.1` / `1.21.1` / `1.21.11` / `26.3` + Litematica `v6`/`v7`，默认 `1.21.11`）本地体素编辑引擎，包含浏览器 3D 视口（**Ouranix Studio**）、**49 工具 MCP 服务端**、**Pure-TCP NDJSON 接口（`:7861`）**和离线渲染器。

> **文档导航**：[中文使用手册 (`docs/MANUAL.md`)](docs/MANUAL.md) ｜ [交互式网页手册 (`web/manual.html`，启动后访问 `/manual`)](web/manual.html) ｜ [架构说明 (`docs/ARCHITECTURE.md`)](docs/ARCHITECTURE.md) ｜ [安全策略 (`docs/SECURITY.md`)](docs/SECURITY.md) ｜ [资产溯源 (`docs/PROVENANCE.md`)](docs/PROVENANCE.md) ｜ [贡献指南 (`docs/CONTRIBUTING.md`)](docs/CONTRIBUTING.md) ｜ [已知限制](#已知限制) ｜ [常见问题](#常见问题-faq)
>
> **开源协议**：[`GNU AGPL-3.0-or-later`](LICENSE) —— 可用于个人、服务器与商业项目；用户生成的建筑与导出文件版权归创作者所有；若修改源码并对外提供网络服务，须按 AGPL-3.0 §13 开源修改后的对应源码。本软件非 Minecraft 官方产品，与 Mojang AB / Microsoft 无关。

---

## 渲染输出与实操录屏

| 江南水榭园林（净室程序化贴图 · GPU 离线渲染）                                                       | 哥特尖顶大教堂（净室程序化贴图 · GPU 离线渲染）                                        |
| --------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------- |
| ![Jiangnan Courtyard Pavilion — Clean-Room GPU Render](docs/images/showcase_jiangnan_cleanroom.png) | ![Gothic Cathedral — Clean-Room GPU Render](docs/images/showcase_gothic_cleanroom.png) |

> 上图在零 Mojang 贴图模式（`OURANIX_NO_AUTO_MC_JAR=1`）下由内置渲染器直接生成；放入本机正版客户端 `.jar` 后可切换为原版贴图。可运行 [`scripts/generate_showcase.py`](scripts/generate_showcase.py)（`python scripts/generate_showcase.py --scene jiangnan --seed 2026` 或 `--scene gothic`）复现完整场景与离线渲染。

- **[▶ 实际操作录屏（B 站）](https://www.bilibili.com/video/BV19ckyzBEWT/)** —— 建筑生成、体检与导出 Litematica 的实录流程。
- **[▶ 渲染成品合集（B 站）](https://www.bilibili.com/video/BV1pnkhzEEj2/)** —— 同一份存档在内置渲染器下导出的成片。

---

## 功能概览

| 模块                       | 说明                                                                                                                                                                                                                                                                                                                                                                                                              |
| -------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Ouranix Studio 3D 视口** | 零构建 **Three.js WebGL2** 流式网格视口（离线内嵌 `three.module.min.js`，`OCH2`/`OLOD` + 16×16×16 Dirty Chunk 增量合并，不依赖 Node.js/npm）、Mojang 3D 烘焙方块模型（含 1.21.5–26.2 置物架/铜傀儡雕像/含水层渲染）、实时 `X/Y/Z` 剖切、体检缺陷线框高亮、3D 标点、体素笔刷与方案 A/B 分屏对比                                                                                                                    |
| **MCP 服务端（49 工具）**  | 覆盖世界管理、地形、构筑、材质替换、体检、相机渲染、模组/资源包与导出（含 `.schem`/`.litematic`/`.schematic`/`.mca`+`glb`+`html` 4 个格式入口），支持 Streamable HTTP（`/mcp`，可按 `?domains=` / `?exclude=` 动态裁剪）、SSE（`/sse`）与 Stdio 桥接；入参经 Rust 类型化与方块/尺寸/锚点强校验（非法方块、非正尺寸、未解析 `@part.anchor` 直接报错）                                                              |
| **Pure-TCP 与弱模型引导**  | 原生 NDJSON TCP 接口（`:7861`）配零依赖 Python SDK（[`scripts/ouranix_tcp.py`](scripts/ouranix_tcp.py)）与 `ouranix tcp` CLI；HTTP 侧提供 14 工具精简档（`/mcp?profile=weak`）配精简回执、确定性启发式体检（区分阻塞型结构缺陷与非阻塞风格建议）与 `ouranix_replace_blocks(solve_palette_only=true, anchor=...)` CIELAB 配色求解                                                                                  |
| **GPU 与 CPU 职责分工**    | **`wgpu` GPU 计算**：离线光线追踪渲染、水力滴落侵蚀、大范围地形生成与小地图；**CPU 多核（Rayon）**：贪婪区块网格化、体素几何操作、NBT/Anvil/Litematica 编解码、启发式结构审计与无独显离线渲染回退                                                                                                                                                                                                                 |
| **渲染与多格式 I/O**       | 支持 GPU 分块（防 TDR）与无独显 CPU 回退离线渲染（`vanilla` / `standard` / `cinematic`）、Anvil `.mca` 存档导出与原存档原地写回、装饰实体（`item_frame`/`glow_item_frame`/`painting`/`armor_stand`）无损读写、`Litematica v6/v7`、`Sponge v3 .schem`、`.schematic`、`.glb`、离线 3D 展厅 `.html`、逐层建造蓝图 `.html`、生存材料总账 BOM 与自动生长数据包；亦支持无头 CLI 批处理（`ouranix audit/render/export`） |
| **安全与运行边界**         | 默认仅绑定 `127.0.0.1` 并校验 `Host`/`Origin`（无 CORS `*`）；支持 `--allow-remote` + `--auth-token`；全局采用 `parking_lot` 无中毒锁、`panic = "unwind"` 恢复、空闲世界 LRU 磁盘卸载、Pure-TCP 4 MiB 单行上限 / 超时 / `Semaphore(64)` 并发限流                                                                                                                                                                  |

---

## 快速上手

### 方式一：下载预编译包

前往 [GitHub Releases (Latest)](https://github.com/ChthollySeniorious1105/ouranix/releases/latest) 下载对应平台压缩包：

- **Windows x64**：解压 `Ouranix-v1.4.3-win64.zip`，双击 **`start_ouranix.bat`**（弱模型默认模式双击 **`start_ouranix_weak.bat`**）。
- **Linux x64**：解压 `Ouranix-v1.4.3-linux-x64.tar.gz`，终端运行 **`./start_ouranix.sh`**（弱模型默认模式运行 **`./start_ouranix_weak.sh`**）。
- **macOS 通用版（Apple Silicon + Intel）**：解压 `Ouranix-v1.4.3-macos-universal.zip`，双击 **`start_ouranix.command`**（弱模型双击 **`start_ouranix_weak.command`**），或在终端运行 **`./start_ouranix.sh`**；如可信下载被 Gatekeeper 拦截，再执行：
  ```bash
  xattr -dr com.apple.quarantine .
  chmod +x ouranix start_ouranix*.sh start_ouranix*.command
  ./start_ouranix.sh
  ```

启动后访问 **Ouranix Studio**：`http://127.0.0.1:7860/`，离线手册：`http://127.0.0.1:7860/manual`。HTML、CSS、JS、本地 Three.js 与手册均已嵌入二进制，运行时不需要外置 `web/`、Node.js 或 Python。

**Portable 数据与升级**：默认在可执行文件旁保存 `assets/`、`projects/`、`exports/`、`library/` 等数据，不受启动工作目录影响；首次运行仅初始化缺失的净室元数据，不覆盖已有文件。可用 `ouranix serve --data-dir "可写数据目录"` 或 `OURANIX_DATA_DIR` 单独存放数据（CLI 优先，相对路径以调用目录为准）。升级前先停止程序，解压新包到新目录并迁移旧数据，或继续使用独立数据目录；不要删除旧工程、材质、客户端 JAR 与 `ouranix_config.json`。用 `--web-dir` / `OURANIX_WEB_DIR` 可显式覆盖内嵌前端。启动器支持 `OURANIX_PORT`、`OURANIX_TCP_PORT`、`OURANIX_PROFILE` 和 `OURANIX_NO_BROWSER=1`。

### 方式二：从源码编译与验证

```bash
# 需要 Rust stable（Edition 2024）；直接嵌入 web/，无需前端构建
cargo build --release --locked --bin ouranix

# 启动服务（默认本机 127.0.0.1:7860 + Pure-TCP :7861）
./target/release/ouranix serve --port 7860 --tcp-port 7861

# 无头 CLI 批处理（审计 / 出图 / 导出）
./target/release/ouranix audit build.litematic --json
./target/release/ouranix render build.litematic --out preview.png
./target/release/ouranix export build.litematic --format blueprint-html

# 运行格式校验、完整单元/集成测试、基准测试、文档一致性检查与严格 Clippy（需 Rust 1.89+ / Edition 2024）
cargo fmt --all -- --check
OURANIX_NO_AUTO_MC_JAR=1 cargo test
cargo clippy --all-targets -- -D warnings
cargo bench --bench core_bench
python scripts/check_docs_sync.py
```

### 开发模式：前后端自动更新

```bash
pnpm install --frozen-lockfile
pnpm dev
# 无 GPU 时：pnpm dev -- --no-gpu
```

访问 `http://127.0.0.1:5173/`：CSS 就地更新，HTML / JS 保存后刷新；Rust、Cargo 配置与内置 JSON 保存后自动重编译、重启并刷新浏览器。开发数据隔离在 `.ouranix-dev/`，可用 `OURANIX_DEV_PORT` / `OURANIX_PORT` / `OURANIX_TCP_PORT` 修改端口。Node.js 仅是可选开发依赖，详见 [贡献指南](docs/CONTRIBUTING.md#live-development)。

---

## AI 客户端接入

### 1. 完整 MCP（49 工具 · Streamable HTTP）

```json
{
  "mcpServers": {
    "ouranix": {
      "url": "http://127.0.0.1:7860/mcp"
    }
  }
}
```

可按需附加 `?domains=world,build,audit` 或 `?exclude=mods,display` 裁剪工具列表以减少上下文占用；运行 `./ouranix setup <claude|codex|cursor|gemini|opencode|vscode|cline|desktop>` 可直接打印对应客户端配置，模板位于 [`configs/`](configs/)。

### 2. Pure-TCP 直连（轻量模型 / Python 脚本）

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

> 上述示例已纳入 Rust 契约测试（`src/mcp/contracts.rs`），每次 CI 均会实际执行并验证 `audit_craft` 返回 `PASS` 且 `export` 成功。若客户端无法运行本地 Python，可改连 `http://127.0.0.1:7860/mcp?profile=weak`（14 工具精简档）。

### 3. 局域网 / 远程访问（`--allow-remote` + `--auth-token`）

```bash
ouranix serve --allow-remote --auth-token "your-strong-random-secret"
```

- **HTTP / MCP**：携带 `Authorization: Bearer <TOKEN>` 或 `X-Ouranix-Token: <TOKEN>`
- **Studio 浏览器**：`POST /api/auth/session`（JSON `{"token":"<TOKEN>"}`），或首次访问 `http://<HOST>:7860/?token=<TOKEN>`（立即 `303` 重定向清除 URL 令牌并设置 `HttpOnly; SameSite=Lax` Cookie）
- **Pure-TCP**：`OuranixTCP(..., token="<TOKEN>")`、环境变量 `OURANIX_AUTH_TOKEN` 或 `ouranix tcp --token "<TOKEN>"`

完整安全模型与端口说明见 [`docs/SECURITY.md`](docs/SECURITY.md)。

---

## Agent Skills 与打包工具

仓库内 11 套 Agent Skill 采用单一事实源管理（公共脚本位于 [`scripts/ouranix_canvas.py`](scripts/ouranix_canvas.py) / [`scripts/ouranix_tcp.py`](scripts/ouranix_tcp.py)，公共参考位于 [`skills/_shared/`](skills/_shared/)）：

```bash
# 校验技能、文档、安全策略与版本号一致性
python scripts/check_docs_sync.py

# 安装指定自包含技能到本机目录
python scripts/build_skills.py --install ~/.gemini/config/skills --skills ouranix_architect_survival ouranix_style_chinese

# 打包全部 Skill ZIP 到 release/
python scripts/build_skills.py --dist release --version 1.4.3

# Python 3.11+，打包当前平台；先构建对应 release 二进制
python scripts/package_release.py --version 1.4.3
python scripts/test_packaging.py -v
```

[`.github/workflows/build.yml`](.github/workflows/build.yml) 支持手动触发，分别在 Windows x64、Linux x64（Ubuntu 22.04 / glibc 2.35+）与 macOS runner 构建和测试，输出 Windows ZIP、Linux tar.gz、macOS Universal ZIP、平台独立的 `SHA256SUMS-<平台>.txt` 与 Skill ZIP。macOS 会合并 `aarch64-apple-darwin` / `x86_64-apple-darwin` 并验证 ad-hoc 签名；本地打包也需先构建这两个 target。`--bin` 可指定二进制，`--skip-skills` 仅生成主程序包；正式发布不建议跳过 smoke。

---

## 仓库目录导航

- [`src/`](src/) — Rust 引擎源码（详见 [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md)）
- [`tests/`](tests/) — 二进制黑盒与跨版本端到端测试
- [`web/`](web/) — 零构建模块化 Three.js WebGL2 Ouranix Studio（`index.html`、`studio.css`、`vendor/`、`js/`）与离线手册（`manual.html`）
- [`docs/`](docs/) — 用户手册（`MANUAL.md`）与工程开发文档（`ARCHITECTURE.md`、`SECURITY.md`、`PROVENANCE.md`、`CONTRIBUTING.md`）
- [`scripts/`](scripts/) — `ouranix_tcp.py`、`ouranix_canvas.py`、`build_skills.py`、`check_docs_sync.py`、`package_release.py`、`package_macos.py`、`e2e_release_suite.py`
- [`skills/`](skills/) — 11 套 Agent Skill 源码与 `_shared/` 公共参考
- [`configs/`](configs/) — 主流 AI 客户端 MCP 配置模板

---

## 常见问题（FAQ）

### Q1：完整模式（49 工具）和弱模型模式（`:7861` / `?profile=weak`）怎么选？

- **强推理模型**（Claude、GPT、Gemini Pro 等）：连 `http://127.0.0.1:7860/mcp`，需要控制上下文体量时可配合 `?domains=...` 裁剪。
- **轻量 / 快模型**（Flash、Lite、Mini、本地小参数等）：优先用 Pure-TCP 直连 `127.0.0.1:7861`（[`scripts/ouranix_tcp.py`](scripts/ouranix_tcp.py) + `skills/ouranix_weak/SKILL.md`）；无本地 Python 执行环境时回退 `http://127.0.0.1:7860/mcp?profile=weak`（14 工具）。

### Q2：没有独立显卡或没装 Node.js 能运行吗？

可以。硬件渲染不可用时自动回退至 **CPU Rayon 多线程渲染**（并在渲染回执标记 `renderer: "cpu_fallback"`）；Ouranix Studio 前端为直接嵌入程序的原生零构建资源，不依赖 Node.js / npm 或外置 `web/`。

### Q3：支持哪些 Minecraft 版本、模组与导出格式？

- **原版版本**：仅支持 4 个离散目标版本——`1.20.1`（DataVersion `3465`）、`1.21.1`（`3955`）、`1.21.11`（`4671`，默认）、`26.3`（`5023` 预览目标，`26.1`/`26.2`/`26`/`latest` 均映射至此）；**不单独支持 `1.21.2–1.21.10`**。跨版本映射经独立 NBT 二进制校验，未命中映射会输出 `WARN`；`26.x` 新增方块若未收录于内置 `atlas_meta.json`，在未提供本机客户端 `.jar` 时使用程序化兜底贴图渲染。
- **模组与材质**：支持导入 NeoForge / Fabric / Forge `.jar` 模型与贴图，支持自定义资源包 `.zip` 热切换。
- **导出格式**：MC 存档 `.zip`、原存档原地写回（自动校验 `session.lock` 防游戏运行冲突）、`Litematica v6/v7`、`Sponge v3 .schem`、`.schematic`、`.glb`、离线 3D 展厅 `.html`、乐高式逐层建造说明书 `.html`、生存材料总账 BOM 与自动生长数据包；导出原理图/BOM 支持 `exclude_pedestal: true` 自动剔除厚重地台，或传 `bounds` 精准裁切。

### Q4：为什么不内置原版贴图？怎么加载本机原版材质？

为遵守 Mojang EULA，仓库与预编译包不包含任何 Mojang 版权贴图（详见 [`docs/PROVENANCE.md`](docs/PROVENANCE.md)）：

- 将本机正版客户端 `.jar`（如 `1.21.11.jar`）放入根目录 `client_jars/`，或在 Studio 底部提示条/弹窗直接上传；
- 若 `client_jars/` 为空，程序也会尝试自动探测本机常见启动器目录，仅在本地解包缓存（不联网下载、不上传）；
- 未检测到任何客户端 `.jar` 时自动使用内置程序化 16×16 图集兜底，并在 Studio 视口底部显示可收起提醒条（导入 `.jar` 后自动隐藏）。

### Q5：旧版 `Ouranos` 的存档、脚本或配置兼容吗？

兼容。现有 `.ouranos` 工程文件、`ouranos_*` MCP 工具别名、`ouranos_config.json`、`X-Ouranos-Token` 以及 `ovox_studio.py` 均保持向后兼容。

---

## 已知限制

1. **确定性启发式体检与意图账本不是主观审美结论**：`audit_craft` 是一套带可标定权重的确定性启发式结构/工艺审计器（[`src/craft_eval/`](src/craft_eval/)），将阻塞型结构完整性缺陷（悬空方块、漏风孔洞、无支撑重力块、单色平坦盒子、离群异质/高彩度冲突、未兑现的意图承诺）与非阻塞型风格建议（如 `NO_BOTANICAL_LANDSCAPE` 缺树、照明数量、地表变化）分离；仅阻塞型缺陷会拦截弱模型导出，高分干净建筑不会因未种树被锁死导出。它用于提供可复现的工程梯度与成对比较依据，不代表主观审美定论，视觉渲染检查仍为主导依据；默认完整 `/mcp`（49 工具）不受弱模型导出门禁限制。
2. **弱模型模式默认开启导出门禁**：使用 `?profile=weak` 或 Pure-TCP `export(..., check=True)` 时，若 `audit_craft` 未通过会拒绝导出；需要直接导出半成品时请切至完整 `/mcp` 或传 `export(..., check=False)`。
3. **`audit_floating` 附着规则覆盖常见原版方块，但并非完整游戏物理引擎**：`audit_floating` 已在 6-邻接 BFS 基础上内置 `BlockAttachmentRule`，校验重力方块下方支撑、火把/灯笼/锁链/旗帜的 `facing`/`hanging` 附着、水面 `lily_pad`/`frogspawn`、水下 `kelp`/`seagrass`、藤蔓与站立/挂墙告示牌，并对斜角挑檐饰件做豁免；但未列入规则表的模组特殊方块或复杂红石/水力学更新仍退回 6-邻接连通性检查。
4. **原版贴图需自备正版客户端 `.jar`**：遵循 Mojang EULA，未提供本机客户端 `.jar` 时以内置程序化 16×16 占位图集渲染。
5. **定位为单机或受控局域网工具**：不提供多租户账户体系与内置 TLS 终止；开启 `--allow-remote` 时若未提供 `--auth-token`，引擎会自动生成一次性 128 位随机密钥并在 `stderr` 打印（拒绝无鉴权裸奔），远程部署仍建议置于反向代理（`--host 127.0.0.1 --trusted-proxy`）或 VPN/SSH 隧道之后。

---

## 许可证

- Copyright (c) 2026 Ouranix Contributors.
- 本程序为自由软件：你可以遵照自由软件基金会发布的 **[GNU Affero General Public License (AGPL)](LICENSE)** 第 3 版或（按你的选择）任何更高版本（`AGPL-3.0-or-later`）的条款重新发布和/或修改它。
- 用户的创作输出（导出的 Minecraft 存档、原理图、渲染图、视频等）不适用 AGPL，版权 100% 归创作者所有。
