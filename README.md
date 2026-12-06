# Ouranix — Native Rust + GPU Minecraft Architectural Studio & AI Engine

> **English Summary**: **Ouranix** is a native Rust + `wgpu` (Vulkan / DX12 / Metal) Minecraft Java Edition (`1.20.1`–`26.3`, Litematica v7) real-time 3D architectural studio, 49-tool MCP server (`/mcp`), lightweight Pure-TCP engine (`:7861`), and offline GPU renderer under **`GNU AGPL-3.0-or-later`**. Zero Mojang textures bundled (uses a clean-room procedural atlas or your local Minecraft client `.jar`). Download prebuilt Windows/macOS binaries from [Releases](https://github.com/ChthollySeniorious1105/ouranix/releases/latest) or run `cargo build --release --bin ouranix`.

**Ouranix**（原 *Ouranos + Artismix*）是纯原生 Rust + 硬件显卡加速（`wgpu` Vulkan / DX12 / Metal · Windows & macOS 双端适配）+ 静态 CRT 零运行库依赖的 **Minecraft Java Edition**（`1.20.1` / `1.21.1` / `1.21.11` / `26.3` + Litematica v7，默认 `1.21.11`）实时 3D 建筑工坊（**Ouranix Studio**）、**49 工具 MCP 服务端**、**弱模型零 MCP 纯 TCP 引擎（`:7861`）**与本地 GPU 离线渲染引擎。

> 📖 **使用手册与工程文档**：[完整中文使用手册 (`docs/MANUAL.md`)](docs/MANUAL.md) ｜ [交互式 Ore UI 手册 (`web/manual.html`，启动后访问 `/manual`)](web/manual.html) ｜ [已知限制](#已知限制) ｜ [常见问题 (FAQ)](#常见问题-faq) ｜ [架构说明 (`ARCHITECTURE.md`)](ARCHITECTURE.md) ｜ [安全策略 (`SECURITY.md`)](SECURITY.md) ｜ [贡献指南 (`CONTRIBUTING.md`)](CONTRIBUTING.md)
>
> 📜 **开源协议**：[`GNU AGPL-3.0-or-later`](LICENSE) —— **自由使用、修改与分发（含个人、MC 服务器、工作室与商业接单流程，用户生成的建筑与导出存档版权 100% 归创作者所有）；若修改本软件并对外提供网络/托管服务，须按 AGPL-3.0 §13 开源修改后的对应源码**。本软件非 Minecraft 官方产品，与 Mojang AB / Microsoft 无关。

---

## 🎬 效果展示与视频演示 / Showcase

| 江南水榭园林（净室程序化贴图 · GPU 光影直出） | 哥特尖顶大教堂（净室程序化贴图 · GPU 光影直出） |
|---|---|
| ![Jiangnan Courtyard Pavilion — Clean-Room GPU Render](docs/images/showcase_jiangnan_cleanroom.png) | ![Gothic Cathedral — Clean-Room GPU Render](docs/images/showcase_gothic_cleanroom.png) |

> 上图均由 Ouranix 内置 GPU 渲染器在**零 Mojang 贴图净室模式**（`OURANIX_NO_AUTO_MC_JAR=1`）下直接渲染导出，导入本机正版客户端 `.jar` 后可自动切换原版高清贴图。

- **[▶ 实际操作录屏（B 站）](https://www.bilibili.com/video/BV19ckyzBEWT/)** —— 从一句需求到建筑生成、结构体检、导出 Litematica 的完整流程。
- **[▶ 成品展示（B 站）](https://www.bilibili.com/video/BV1pnkhzEEj2/)** —— GPU 光影渲染的成品建筑合集（同一份存档，非手绘概念图）。

---

## 核心特性一览

| 能力域 | 核心特性 |
|---|---|
| **Ouranix Studio 3D 视口** | 零构建原生 WebGL2 实时流式网格（`OCH2`/`OLOD`）、Mojang 3D 烘焙方块模型、动态纹理帧、实时 `X/Y/Z` 剖切面、3D 体检缺陷红框高亮、3D 标点抠图、笔刷手修与设计方案 A/B 分屏对比 |
| **完整 MCP（49 工具）** | 全生态适配 Claude Code / Codex / Cursor / Windsurf / Gemini CLI / OpenCode / VS Code / Antigravity；支持 Streamable HTTP（`/mcp`）、SSE（`/sse`）与 Stdio 桥接；静默兼容旧版 `ouranos_*` 工具别名 |
| **弱模型 Pure-TCP（`:7861`）** | 零硬编码建筑样本、零 MCP Schema 负担，提供零依赖 Python SDK（[`scripts/ouranix_tcp.py`](scripts/ouranix_tcp.py)）与 `ouranix tcp` CLI；内置 CIELAB 配色求解、`hall_box` 灰空间、`sculpt_stream`、`soften_edges`、客观结构门禁（零悬空/零漏风）+ 防火柴盒几何启发式体检与 3 面板 ASCII 天际线 |
| **建筑与地形内核** | 18 手法坡地接地、宏观白模 → CGA 中观建筑编译、弹性比例中式曲檐与气密零漏风审计、16 树种真骨架定制树与园林水石桥径、6 语义室内软装组团、246 词条 7 维视觉树 + 357 全文明微结构树 + 持久化资产库 |
| **渲染与全格式导出** | GPU 光影与原版着色器离线渲染（60fps MP4 / 透明抠图 / 延时光影）、MC 存档 `.zip` & 原存档非破坏写回、`Litematica v7` / `Sponge v3 .schem` / `.schematic` / `.glb` / 离线 3D 展厅 `.html` / 乐高逐层建造说明书 `.html` / 生存 BOM / 游戏内自动生长数据包 |
| **安全与可靠性加固** | 默认仅限本机访问（严格 `Host` 防 DNS Rebinding + `Origin` 防跨站 CSRF，零通配 CORS `*`）；支持 `--allow-remote` + `--auth-token`；全局 `parking_lot` 无锁中毒架构 + `panic = "unwind"` 隔离恢复 + Pure-TCP `take(4 MiB)` / 超时 / `Semaphore(64)` 防护 |

---

## 快速上手（3 分钟运行）

### 方式一：下载预编译便携包（推荐）

前往 [GitHub Releases (Latest)](https://github.com/ChthollySeniorious1105/ouranix/releases/latest) 下载对应平台最新压缩包：
- **Windows x64**：解压 `Ouranix-v1.3.0-win64.zip`，双击 **`start_ouranix.bat`**（弱模型引导模式双击 **`start_ouranix_weak.bat`**）。
- **macOS 通用版（Apple Silicon + Intel）**：解压 `Ouranix-v1.3.0-macos-universal.zip`，首次在终端执行一次：
  ```bash
  xattr -dr com.apple.quarantine .
  chmod +x ouranix start_ouranix.command start_ouranix_weak.command ouranix_tcp.py
  ```
  随后双击 **`start_ouranix.command`**。

启动后浏览器自动打开 **Ouranix Studio**：`http://127.0.0.1:7860/`，内嵌手册直达 `http://127.0.0.1:7860/manual`。

### 方式二：从源码编译

```bash
# 需要 Rust stable（Edition 2024）
cargo build --release --bin ouranix

# 启动服务（默认本机 127.0.0.1:7860 + Pure-TCP :7861）
./target/release/ouranix serve --port 7860 --tcp-port 7861

# 运行全部单元测试、集成测试与严格 Clippy 检查
cargo test
cargo clippy --all-targets -- -D warnings
```

---

## AI 客户端接入

### 1. 完整 MCP（49 工具 · 推荐 Streamable HTTP）

```json
{
  "mcpServers": {
    "ouranix": {
      "url": "http://127.0.0.1:7860/mcp"
    }
  }
}
```

也可直接运行 `./ouranix setup <claude|codex|cursor|gemini|opencode|vscode|cline|desktop>` 一键打印对应客户端配置，或参考 [`configs/`](configs/) 目录下的现成模板。

### 2. 弱模型 / 轻量模型 Pure-TCP 直连（零 MCP 负担）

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

需要 HTTP MCP 引导模式时，连接 `http://127.0.0.1:7860/mcp?profile=weak`（仅暴露 13 个精简工具 + 硬门禁体检）。

### 3. 局域网 / 非本地访问开关（`--allow-remote` + `--auth-token`）

Ouranix 默认严格仅限本机访问。需要局域网或远程连接时，显式开启开关并搭配强密钥：

```bash
ouranix serve --allow-remote --auth-token "your-strong-random-secret"
# 或通过启动脚本透传：
.\start_ouranix.bat --allow-remote --auth-token "your-strong-random-secret"
```

- **HTTP / MCP 客户端**：请求头携带 `Authorization: Bearer <TOKEN>` 或 `X-Ouranix-Token: <TOKEN>`
- **Ouranix Studio 浏览器**：推荐 `POST /api/auth/session`（JSON `{"token":"<TOKEN>"}`），或首次访问 `http://<HOST>:7860/?token=<TOKEN>`（立即 `303` 重定向抹去 URL 令牌并写入 `HttpOnly; SameSite=Lax` Cookie）
- **Pure-TCP 客户端**：`OuranixTCP(..., token="<TOKEN>")`、环境变量 `OURANIX_AUTH_TOKEN` 或 `ouranix tcp --token "<TOKEN>"`

> 完整安全模型、端口说明与旧版 `Ouranos` 无缝兼容细节请参阅 [`SECURITY.md`](SECURITY.md)。

---

## Agent Skills 与打包工具

仓库内全部 11 套 Agent 技能采用**单一事实源**管理（公共脚本位于 [`scripts/ouranix_canvas.py`](scripts/ouranix_canvas.py)（兼容旧名 `ovox_studio.py`，`.ovox` 为二进制体素流格式）/ [`scripts/ouranix_tcp.py`](scripts/ouranix_tcp.py)，公共参考位于 [`skills/_shared/`](skills/_shared/)，Git 零重复）：

```bash
# 校验技能单一事实源及文档/安全策略一致性
python scripts/check_docs_sync.py

# 安装自包含技能到本机目录（示例）
python scripts/build_skills.py --install ~/.gemini/config/skills --skills ouranix_architect_survival ouranix_style_chinese

# 打包全部自包含 Skill ZIP 到 release/
python scripts/build_skills.py --dist release --version 1.3.0
```

---

## 仓库目录导航

- [`src/`](src/) — 原生 Rust 引擎核心（`mcp/`、`vision/`、`server/`、`gpu/`、`affordance/`、`micro_details/`、`tcp_weak.rs`、`weak_mode.rs`、`ops*.rs`、`export_*.rs` 等，详见 [`ARCHITECTURE.md`](ARCHITECTURE.md)）
- [`tests/`](tests/) — 端到端二进制黑盒集成测试
- [`web/`](web/) — 零构建原生模块化 Ouranix Studio（`index.html` + `studio.css` + `js/studio.js`）与离线 Ore UI 手册（`manual.html`）
- [`docs/MANUAL.md`](docs/MANUAL.md) — 完整中文操作、49 工具参数与工作流手册
- [`scripts/`](scripts/) — `ouranix_canvas.py`、`ouranix_tcp.py`、`build_skills.py`、`check_docs_sync.py`、`package_release.py`、`e2e_release_suite.py`、`package_macos.py`
- [`skills/`](skills/) — 11 套官方建筑/风格/弱模型 Agent Skill 源码与 `_shared/` 公共规范
- [`configs/`](configs/) — 主流 CLI / IDE / Agent Harness 的 MCP 配置模板

---

## 常见问题（FAQ）

### Q1：这是模型能力强，而不是 MCP / Skill 能力强吧？
**您可以自己做对照试验看看不用 MCP 和 Skill 是什么效果。**
同一个强推理模型，裸写原生命令或手拼坐标时，没有实时 3D 视口与原版/光影离线相机回环、没有 CIELAB 图集配色求解、没有参数化曲檐/拱顶/坡地接地与气密/可通行审计，也缺乏多版本方块 ID 护栏和系统化建筑法式约束，很容易盖出大平墙、浮空块或不存在的方块 ID；接入 Ouranix MCP 与 Skill 之后，即便是轻量/快模型通过 Pure-TCP（`:7861`）也能稳定产出带轮廓层次、接地自然、通过结构与视觉门禁的建筑。直接跑一次同提示词对照实验，差异肉眼可见。

### Q2：完整模式（49 工具）和弱模型模式（`:7861` / `?profile=weak`）怎么选？
- **强推理模型**（Claude、GPT、Gemini Pro 等）：直接连 `http://127.0.0.1:7860/mcp`，搭配 `ouranix_architect_survival` / `ouranix_architect_color` 或 8 大建筑流派 Skill 发挥全部 49 工具能力。
- **快模型 / 轻量模型 / 低成本模型**（Flash、Lite、Mini、本地小参数等）：优先用 Pure-TCP 代码直连 `127.0.0.1:7861`（[`scripts/ouranix_tcp.py`](scripts/ouranix_tcp.py) + `skills/ouranix_weak/SKILL.md`），零 MCP Schema 负担且内置硬质量门禁；无法执行本地 Python 时再回退 `http://127.0.0.1:7860/mcp?profile=weak`（13 工具）。

### Q3：没有独立显卡、或者电脑上没装 Node.js 能用吗？
都可以。硬件渲染（DX12 / Vulkan / Metal）不可用时自动无缝回退至 **CPU Rayon 多线程渲染**；Ouranix Studio 前端采用原生零构建静态资源，**完全离线运行、零 Node.js / npm / Vite 依赖**。

### Q4：支持哪些 Minecraft 版本、模组与导出格式？
- **原版版本**：`1.20.1`、`1.21.1`、`1.21.11`（默认）、`26.3`，跨版本切换自动处理方块与 NBT 映射。
- **模组**：支持导入 **NeoForge / Fabric / Forge `.jar`** 读取真实 3D 模型与贴图，并支持自定义高清资源包热切换。
- **导出格式**：完整 MC 存档 `.zip`、原存档非破坏原地写回、`Litematica v7 (.litematic)`、`Sponge v3 (.schem)`、旧版 `.schematic`、`.glb` 3D 模型、离线 3D 展厅 `.html`、乐高式逐层建造说明书 `.html`、生存材料总账 BOM（含潜影盒统计）及游戏内自动生长数据包。

### Q5：为什么默认不能从局域网访问？怎么安全开启远程访问？
本地端口直接暴露给局域网容易遭浏览器跨站 CSRF 或 DNS Rebinding 攻击，因此 Ouranix 默认仅绑定 `127.0.0.1` 且只放行 `127.0.0.1` / `localhost` / `::1`。需要局域网或远程访问时，启动参数加上 `--allow-remote --auth-token "<强密钥>"`（详见 [`SECURITY.md`](SECURITY.md)）。

### Q6：可以商用或用来接单吗？作品版权归谁？
可以。本软件采用 OSI 认证开源协议 [`GNU AGPL-3.0-or-later`](LICENSE)：**个人、MC 服务器、商业接单与工作室均可自由使用，你生成的建筑与导出存档/蓝图/视频版权 100% 归你所有（AGPL 仅约束软件源码本身，不传染用户产出的建筑作品）**；若你修改 Ouranix 源码并对外提供网络/托管服务或分发修改版，须按 AGPL-3.0 条款公开对应源码。

### Q7：为什么仓库和发布包里不内置 Minecraft 原版贴图 `atlas.png`？怎么加载原版材质？
为严格遵守 Mojang 的 Minecraft EULA、避免再分发任何官方版权素材，**Ouranix 仓库与所有 Release 压缩包均零内置官方贴图（完整原版质感需自备本机正版客户端 `.jar`）**：
- **优先扫描专属 `client_jars/` 目录**：程序根目录自动创建 `client_jars/` 文件夹（已加入 `.gitignore`），只需将你本机正版 Minecraft Java 客户端 `.jar`（如 `1.21.11.jar`）放入该目录，启动时即以最高优先级提取并热更新原版贴图；
- **自动读取本机正版贴图**：若 `client_jars/` 为空且本机已安装 Minecraft（官方启动器 / PrismLauncher / Modrinth App 等），启动时自动从你本机的客户端 `.jar` 本地提取原版贴图并缓存至本地（不联网下载、不回传）；
- **开箱即用 + Fallback 弹窗引导**：若未检测到任何本地客户端 `.jar`，内置纯 Rust 净室程序化 16×16 材质图集会自动兜底，并在终端与 Ouranix Studio 弹出引导提示，支持直接一键选择 `.jar` 导入到 `client_jars/`、重新扫描目录、或启动时传 `--mc-jar <客户端.jar路径>` / `OURANIX_MC_JAR`（也可随时在材质包面板热切换自定义资源包 `.zip`）。

### Q8：以前旧版 `Ouranos` 的存档、脚本或配置还能直接用吗？
可以。现有 `.ouranos` 世界快照、`ouranos_*` MCP 工具别名、`ouranos_config.json`、`X-Ouranos-Token` 以及 `ovox_studio.py`（`.ovox` 为 Ouranix 二进制体素流格式）均保持静默向后兼容。

---

## 已知限制

1. **启发式评分权重非客观审美标准**：弱模型引导模式与 Pure-TCP 体检返回的 `liveliness_score`（层级轮廓 `28` + 非方盒率 `22` + 悬挑/灰空间 `22` + 亚方块细部 `18` + CIELAB 配色协调 `10`，总分上限 `100`）及 `A/B/C/D` 分级本质上是确定性的“防火柴盒”几何启发式规则表，仅用于拦截明显空盒、大平墙或配色冲突，不代表客观美学结论。强推理模型连接完整 `/mcp`（49 工具）时不受此门禁限制。
2. **弱模型模式默认启用导出硬拦截**：使用 `?profile=weak`（或 Pure-TCP 中调用 `assert_craft_pass()` / `export(..., check=True)`）时，若结构或工艺体检未达到 `PASS`，导出工具会主动拒绝导出。如需无门禁自由导出或手工调试半成品，请切换至完整 `/mcp` 端点，或在 Pure-TCP 显式传入 `export(..., check=False)`。
3. **`FLOATING_BLOCKS` 仅做 6-邻接连通性检查，不解析 Minecraft 附着语义**：`audit_floating` 按 6-邻接（上下左右前后，忽略 `water`/`lava`）对实心体素做 BFS 连通分量分析，并将触及底面、选区外实心方块以及最大连通体视为接地；它不理解 Minecraft 真实的方块附着状态（如斜角接触的挑檐饰件、灯笼/锁链/火把的 `hanging`/`facing` 依赖关系或重力方块支撑）。因此，仅靠对角相连的装饰构件或独立小体素可能被误报为悬空，而满足 6-邻接但游戏内无法物理附着的方块也不会被此项拦截。
4. **原版贴图需自备正版客户端 `.jar`**：遵循 Mojang EULA，仓库与预编译 Release 不包含 Minecraft 原版贴图；未放置或未探测到本机正版客户端 `.jar` 时，自动回退至内置程序化 16×16 占位材质图集。
5. **定位为单机/受控局域网工具**：程序不提供多租户账号体系或内置 TLS 终止；开启 `--allow-remote` 时须搭配 `--auth-token`，若部署在反向代理后方，需显式使用 `--host 127.0.0.1 --allow-remote --trusted-proxy` 并在代理层配置 HTTPS。

---

## 许可证

- 本项目源码采用 **[GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`)](LICENSE)** 开源发布。
