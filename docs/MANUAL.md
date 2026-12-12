# Ouranix 完整使用手册

> **适用平台**：Windows x64、Linux x64（glibc 2.35+）与 macOS Universal（Apple Silicon + Intel）
> **支持 MC Java 版本**：`1.20.1` / `1.21.1` / **`1.21.11`（默认）** / `26.3` + Litematica `v6` / `v7`  
> **离线网页版 Ore UI 手册**：启动引擎后访问 `http://127.0.0.1:7860/manual` ｜ 独立零依赖人类保姆手册（直接双击打开）：[`docs/manual.html`](./manual.html)  
> **交流群与文档**：QQ 交流群 **`1134551346`** ｜ [客观基准与独立校验 (`BENCHMARK.md`)](../BENCHMARK.md) ｜ [AI Agent 入口 (`llms.txt`)](../llms.txt)

---

## 目录

1. [产品概览与双通道架构](#1-产品概览与双通道架构)
2. [安装、目录结构与启动命令](#2-安装目录结构与启动命令)
3. [AI 客户端接入配置（MCP / Pure-TCP）](#3-ai-客户端接入配置mcp--pure-tcp)
4. [13 套官方 Skill 选配与四条系统安全红线](#4-13-套官方-skill-选配与四条系统安全红线)
5. [完整模式（51 工具）与可编程 Rhai 几何工作流](#5-完整模式51-工具与可编程-rhai-几何工作流)
6. [Pure-TCP 脚本/评测通道与 `ouranix_weak` 引导协议](#6-pure-tcp-脚本评测通道与-ouranix_weak-引导协议)
7. [Ouranix Studio 实时 3D 视口与渲染工坊指南](#7-ouranix-实时-3d-视口与渲染工坊指南)
8. [导入 / 导出格式与进游戏对照表](#8-导入--导出格式与进游戏对照表)
9. [高质量提示词写法与避坑指南](#9-高质量提示词写法与避坑指南)
10. [常见问题与排错（FAQ）](#10-常见问题与排错faq)

---

## 1. 产品概览与双通道架构

**Ouranix** 是原生 Rust 编写的 Minecraft Java 建筑与地形创作引擎，集成 **`wgpu` GPU 计算**（离线光线追踪、水力侵蚀、地形生成和小地图，无独显可用 `--no-gpu` 切换到多核 CPU Rayon 降级）、**CPU Rayon 区块网格化与几何/审计引擎**、**Ouranix Studio 实时 Three.js WebGL2 3D 视口**，以及两套面向不同接入场景的通信通道：

| 运行通道 / Profile | 接入端点 | 适用场景 | 核心特点 |
| :--- | :--- | :--- | :--- |
| **MCP 默认渐进模式（`progressive`）** | `http://127.0.0.1:7860/mcp`（默认 `progressive`，15 个工具 = 14 核心 + `ouranix_discover_tools`，约 16 KB） | 所有 MCP 客户端（强推理模型或配 `ouranix_weak` Skill 的轻量模型） | 全量 **51 个原生 MCP 工具**均直接可调（默认按需展开 `<= 2 KB` 子 Schema），涵盖 `ouranix_eval_sculpt` 可编程 Rhai 几何内核、`ouranix_design_choice` 多分支选稿、物理门禁 `audit_craft(physical_only=true)`、Studio 一次性令牌人工复核申诉 `appeal_audit` 与自动修复 `ouranix_fix`（注：`?profile=full` 仅供 legacy/debug 调试使用） |
| **Pure-TCP 传输（脚本与评测直连）** | `tcp://127.0.0.1:7861`<br>（`ouranix_tcp.py` / `ouranix tcp`） | 脚本化建造、Python 循环与基准评测（非 MCP Profile） | **零 MCP 协议开销**的原生 NDJSON 长连接；内置 `palette_harmony`、`sculpt_stream`、`soften_edges`、`pipe` 批量管道、`measure_parts`、`txn_mark/revert`、`auto_repair` 与强校验 `assert_craft_pass`；实时同步 Ouranix Studio 视口 |

> **旧版 `?profile=weak` 下线说明**：旧公共入口 `?profile=weak` / `--profile weak` 已下线，请求将直接返回 **HTTP `410 Gone`** 与迁移提示；请统一改用默认 `/mcp`（`progressive` 15 工具）配 `skills/ouranix_weak/SKILL.md`，或脚本/评测场景直连 Pure-TCP `:7861`。旧 14 工具 schema 已归档至 `bench/fixtures/weak_profile/` 仅供历史基准复验。
> **提示**：无论通过 MCP 还是 Pure-TCP，所有体素写入均**实时推送**至同一 Ouranix Studio 视口（`http://127.0.0.1:7860/`），且支持多工作流并行隔离（`?world=<world_id>` 或 TCP 帧 `"world": "<world_id>"`）。

---

## 2. 安装、目录结构与启动命令

### 2.1 免安装解压即用

Ouranix 绿色便携包无需 Node.js、Python 或外置 `web/`；Windows 正式构建使用静态 CRT：

- **Windows x64**：解压 `Ouranix-v<版本>-win64.zip` 至可写目录（避免放入 `Program Files`）。
- **Linux x64**：解压 `Ouranix-v<版本>-linux-x64.tar.gz`，需要 glibc 2.35+；有 GPU 时使用 Vulkan，无 GPU 可加 `--no-gpu`。
- **macOS**：解压 `Ouranix-v<版本>-macos-universal.zip`（同时原生支持 Apple Silicon 与 Intel），直接双击 `ouranix`（或终端运行 `./ouranix`）。如可信下载被 Gatekeeper 拦截，在解压目录执行一次：
  ```bash
  xattr -dr com.apple.quarantine .
  chmod +x ./ouranix
  ```

### 2.2 直接启动与默认行为

| 启动方式 | Windows | macOS | Linux | 说明 |
| :--- | :--- | :--- | :--- | :--- |
| **默认启动（自动开浏览器）** | 双击 `ouranix.exe` 或 `.\ouranix.exe` | 双击 `ouranix` 或 `./ouranix` | `./ouranix` | 默认启动 HTTP `:7860`（`progressive` MCP）+ Pure-TCP `:7861` 并自动打开 Studio；Windows 双击出错会等待按键再关闭 |
| **无头 / 服务模式（不开浏览器）** | `.\ouranix.exe --no-browser` 或 `.\ouranix.exe serve` | `./ouranix --no-browser` 或 `./ouranix serve` | `./ouranix --no-browser` 或 `./ouranix serve` | 适合脚本、CI 或远程服务器；显式加 `--open-browser` 可重新开启自动弹窗 |

直接运行 `ouranix`（不带子命令）会自动打开浏览器进入 **Ouranix Studio 3D 视口**：`http://127.0.0.1:7860/`。传入 `--no-browser` 或设置 `OURANIX_NO_BROWSER=1` 可用于无头环境；`OURANIX_PORT` / `OURANIX_TCP_PORT` / `OURANIX_PROFILE` 或直接附加 `--port` / `--tcp-port` / `--no-gpu` 均可覆盖默认参数，TCP 为 `0` 时禁用。

### 2.3 运行目录说明

正式版默认将数据保存在**可执行文件所在目录**，不随调用目录改变；首次运行只初始化缺失的净室 JSON，已有文件不会覆盖。程序内嵌完整 Studio、Three.js 与离线手册，单独复制二进制也能启动，不解压前端到磁盘。

用 `ouranix serve --data-dir "可写数据目录"` 或环境变量 `OURANIX_DATA_DIR` 可重定位数据；CLI 优先，相对路径以调用时工作目录为准。

**只更新程序**：停止旧实例，在可写的安装目录运行 `./ouranix update`（Windows PowerShell：`.\ouranix.exe update`）。命令检查[上游最新 Release](https://github.com/ChthollySeniorious1105/ouranix/releases/latest)；已是最新版或本机版本更高时不会降级。发现新版后输入 `Y` 才会下载对应平台的包并核对 SHA-256，回车或输入 `N` 则取消。需要代理时可设置 `HTTPS_PROXY`。

Linux 自动更新仅支持 x64 且需要 glibc 2.35 或更高版本，musl 请继续使用为本机编译的程序。在 Windows 上，若旧程序仍被占用，更新器会显示保留的备份路径；退出旧进程并确认新版可运行后，可手动删除该备份。如果更新时断电或进程被强制终止，原可执行文件名缺失，可在关闭旧进程后将本次留下的非空 `.ouranix-previous-*.exe` 改回原名；也可从上游发布包重新取出程序，无需移除工程或配置。

**更新整个便携包**：若还要更新 Skills 或配置模板，请将完整发布包解压到新目录，再迁移原有数据，或继续使用独立数据根。

| 目录 / 文件           | 用途说明                                                                                                                       |
| :-------------------- | :----------------------------------------------------------------------------------------------------------------------------- |
| `assets/`             | 首次启动初始化图集元数据、7 维视觉词典与结构原子库；本机客户端 JAR 的提取缓存仍保存在此，未提供时使用程序化图集                |
| `configs/`            | 发行包附带的主流 AI 客户端 MCP 配置模板                                                                                        |
| `library/`            | 持久化 3D 资产库（`.litematic` + 缩略图 + 元数据）；可按需调用 `seed_starter_library` 生成 6 套模块化种子                      |
| `mods/`               | 放入 NeoForge / Fabric / Quilt / Forge 模组 `.jar`，重启或调用 `ouranix_import_mod` 解析模型与贴图                             |
| `projects/`           | `.ouranix` 原生工程与自动备份，支持跨机自包含                                                                                  |
| `resourcepacks/`      | 放入或上传 HD 资源包 `.zip`，热切换即时生效                                                                                    |
| `exports/`            | 导出的存档、原理图、网页蓝图、`.glb`、BOM、截图与视频                                                                          |
| `client_jars/`        | 用户自行提供的正版 Minecraft 客户端 `.jar`，不会随发布包分发                                                                   |
| 内嵌前端（无 `web/`） | Studio、Three.js 与 `/manual` 均来自程序；`--web-dir` / `OURANIX_WEB_DIR` 可指定含 `index.html` 的外部目录，缺失资源回退内嵌版 |
| `ouranix_config.json` | 本地用户偏好的原子持久化                                                                                                       |

### 2.4 完整 CLI 子命令参考
```bash
# 1. 一键交互式配置 AI 客户端与安装 Skill（推荐：支持 Codex / Claude Code / OpenCode / Antigravity / Pi / Oh My Pi）
ouranix connect

# 2. 启动引擎主服务（默认仅限本机访问：HTTP :7860 + Pure-TCP :7861；默认 /mcp 为 progressive 按需披露，全部 51 工具均可调用；full 仅供 legacy/debug）
ouranix serve [--port 7860] [--host 127.0.0.1] [--tcp-port 7861] [--profile progressive|full] [--data-dir <目录>] [--web-dir <目录>] [--no-gpu] [--safe-mode] [--allow-remote] [--auth-token <SECRET>]
# 说明：
#   --tcp-port 0      禁用 Pure-TCP 端口
#   --no-gpu          强制多核纯 CPU Rayon 光追与计算
#   --safe-mode       安全启动：自动隔离损坏世界文件、跳过第三方模组/资源包与崩溃自动恢复、强制 CPU 渲染兜底
#   --allow-remote    显式开启非本地（局域网/公网）访问：放宽 Host/Origin 本机校验，并在 --host 为默认 127.0.0.1 时自动绑定 0.0.0.0
#   --auth-token <T>  可选访问口令（也支持环境变量 OURANIX_AUTH_TOKEN）；开启后 /mcp /sse /api/* /ws 与 TCP :7861 均需鉴权

# 3. 检查上游正式版，仅在确认后下载、核对 SHA-256 并替换程序
ouranix update

# 4. 环境体检 & 导出脱敏本地诊断包 & 确定性配方回放
ouranix doctor [--json] [--port 7860] [--tcp-port 7861] [--no-gpu]
ouranix diag [--out diag.zip] [--port 7860] [--token <SECRET>]
ouranix replay <file.recipe.json> [--out exports/] [--export ouranix,litematic] [--render out.png] [--audit] [--strict]

# 5. 直接通过命令行向 Pure-TCP 通道发送 NDJSON 指令
ouranix tcp [--host 127.0.0.1] [--port 7861] [--world <id>] [--token <SECRET>] [--file cmds.ndjson] ['{"op":"status"}']

# 6. 启动 Stdio MCP 桥接（供 Claude Desktop / Zed / Continue 等仅支持 Stdio 的客户端使用）
ouranix mcp-stdio [--host 127.0.0.1] [--port 7860] [--world <id>] [--profile progressive|full]

# 7. 打印指定 AI 客户端的即拷即用 MCP 配置
ouranix setup [all|claude|codex|cursor|windsurf|gemini|opencode|vscode|cline|claude-desktop|cherry|zed|trae|continue|antigravity|http|sse|stdio] [--port 7860] [--world <id>]
```

---

## 3. AI 客户端接入配置（MCP / Pure-TCP）

先确保已启动 Ouranix（直接双击 `ouranix.exe`/`ouranix` 或运行 `ouranix serve`，默认监听 HTTP `:7860` 与 Pure-TCP `:7861`）。

### 方案 A（推荐）：一键交互式配置 + 自动装 Skill
对 **Codex / Claude Code / OpenCode / Antigravity (Gemini) / Pi / Oh My Pi**，在解压目录执行一行命令即可自动写入 MCP 配置并按需安装 Skill（完成后重启客户端生效）：
```bash
./ouranix connect          # macOS / Linux
.\ouranix.exe connect      # Windows PowerShell
```
*(也可以直接把 `Ouranix-v<版本>-Skills-All.zip` 连同本手册丢给 AI，让 AI 阅读后为你挑装对应 Skill。)*

### 方案 B：手动配置 URL 与常见客户端片段
支持在 MCP URL 中按需附加参数：
- 默认按需披露（`progressive`，15 个工具 = 14 核心 + `ouranix_discover_tools`，~16 KB，全部 51 工具可直接调用；强/弱模型通用）：`http://127.0.0.1:7860/mcp`
- 指定独立并行世界：`http://127.0.0.1:7860/mcp?world=my_city`
- 旧版 SSE 客户端：`http://127.0.0.1:7860/sse`
- Legacy/Debug 全量展开（仅供旧版兼容或 Schema 调试）：`http://127.0.0.1:7860/mcp?profile=full`（支持按域裁剪 `?domains=world,build,audit`）
- 注：`?profile=weak` 已下线并返回 `410 Gone` + 迁移提示，轻量模型请直接连接默认 `/mcp` 配 `ouranix_weak` Skill 或使用 Pure-TCP `:7861`。

### 常见客户端配置速查

**Antigravity（`~/.gemini/config/mcp_config.json`） / Cursor / Windsurf / Trae**
```json
{
  "mcpServers": {
    "ouranix": {
      "url": "http://127.0.0.1:7860/mcp"
    }
  }
}
```

**Claude Code（CLI 一键挂载或 `.mcp.json`）**
```bash
claude mcp add --transport http ouranix http://127.0.0.1:7860/mcp
```

**OpenAI Codex CLI（`~/.codex/config.toml`）**
```toml
[mcp_servers.ouranix]
url = "http://127.0.0.1:7860/mcp"
```

**Gemini CLI（`~/.gemini/settings.json`）**
```json
{
  "mcpServers": {
    "ouranix": {
      "httpUrl": "http://127.0.0.1:7860/mcp"
    }
  }
}
```

**VS Code / GitHub Copilot（`.vscode/mcp.json`）**
```json
{
  "servers": {
    "ouranix": {
      "type": "http",
      "url": "http://127.0.0.1:7860/mcp"
    }
  }
}
```

**OpenCode（`opencode.json`）**
```json
{
  "mcp": {
    "ouranix": {
      "type": "remote",
      "url": "http://127.0.0.1:7860/mcp"
    }
  }
}
```

**Cline / Roo Code / Kilo Code**
```json
{
  "mcpServers": {
    "ouranix": {
      "type": "streamableHttp",
      "url": "http://127.0.0.1:7860/mcp"
    }
  }
}
```

**Claude Desktop / Zed / Continue（Stdio Bridge）**
```json
{
  "mcpServers": {
    "ouranix": {
      "command": "C:\\Path\\To\\Ouranix\\ouranix.exe",
      "args": ["mcp-stdio", "--port", "7860"]
    }
  }
}
```
> 仅在旧版兼容或调试需要一次加载全量 51 工具 Schema（legacy/debug only）时，才需在 `args` 中追加 `"--profile", "full"`。运行 `ouranix setup all` 可随时查看本机真实路径的配置片段。

---

## 4. 13 套官方 Skill 选配与四条系统安全红线

> 官方共 **13 套 Skill**（3 套完整主控 + 1 套 ~6 KB 极简纯工具与识图契约 `ouranix_minimal` + 8 套风格专精 + 1 套弱模型专用 `ouranix_weak`）。

### 4.1 主控 Skill（按流派/模型五选一）
| Skill 名称 | 定位 | 适用场景 |
| :--- | :--- | :--- |
| **`ouranix_minimal`** | 极简纯工具与识图 · ~6 KB | 面向前沿强模型：单文件零审美约束、零参考书路由，含 4 条系统安全硬红线、3 行坐标系/楼梯半砖朝向速查、Progressive 15 + Rhai 闭环、原生参考图/色卡识图闭环与四版本方块避坑 |
| **`ouranix_architect_survival`** | 完整主控 · 生存写实 | 真实重力接地、生存可手撸（BOM + 逐层说明书 + Litematica）、`0.6×1.8` 真实可步行室内、可选大建筑三阶与工艺参考 |
| **`ouranix_architect_color`** | 完整主控 · 色彩艺术 | 以 CIELAB 色号梯度、烘培 AO 绘画上色、画意分层植被与按需展示实体微雕为核心，无教条禁色 |
| **`ouranix_architect_complex`** | 完整主控 · 建筑群与城区 | 多建筑总体规划、图底疏密参考、三级天际线层次（主建筑 / 次级建筑 / L3 模块化配楼）与街道断面 |
| **`ouranix_weak`** | 弱模型专控 · 纯 TCP 优先 | 面向 DeepSeek / Qwen-Flash / GLM / Hydrogen-Low 等模型；零硬编码建筑样本，通过 5 条通用灵动法则 + Pure-TCP `ouranix_tcp.py` + 强门禁 `assert_craft_pass` 稳定出图 |

### 4.2 八大文明/题材专精 Skill（按需搭配满血主控）
- `ouranix_style_chinese`：唐辽 / 宋金 / 元 / 明清 / 江南 / 晋陕 / 徽派 7 大法式、飞檐尺度自适应、同材质 3D 凹凸瓦垄与规范奇数柱网
- `ouranix_style_japanese`：鸟居、入母屋/唐破风曲檐、枯山水庭院、障子格栅、町屋街道与石灯笼
- `ouranix_style_gothic_medieval`：尖拱肋架穹顶、飞扶壁、玫瑰花窗、半木筋墙城镇与陡坡要塞
- `ouranix_style_steampunk_victorian`：红砖铸铁拱廊、铜管齿轮工坊、法式孟莎顶与维多利亚车站
- `ouranix_style_modern_brutalist`：悬挑体块、清水混凝土/玻璃幕墙、格栅遮阳与下沉广场
- `ouranix_style_cyberpunk_scifi`：垂直多层立体街区、工业管廊、霓虹发光招牌与冷暖赛博光影
- `ouranix_style_desert_byzantine`：洋葱顶/帆拱大穹顶、马蹄拱、镂空窗格、绿洲水渠与夯土民居
- `ouranix_style_fantasy_organic`：参天古树树屋、浮空岛瀑布、水晶尖塔与有机曲线

### 4.3 四条系统安全硬红线（禁止 / MUST NOT — 其余艺术表达 100% 自由发挥）
1. **未授权禁止原地改写用户存档**：未获用户明确要求，禁止调用 `ouranix_export_world(patch_world_dir=...)` 原地修改本地 Minecraft 存档；获准后默认保留 `backup=true`。
2. **未授权禁止塞入自定义头颅 / 自绘材质包 / 生存展示实体**：未获用户明确许可，禁止放置自定义 `player_head` / `player_wall_head`、调用 `ouranix_import_mod(action="paint_resource_pack"|"paint_block_texture")`（传 `filename=""` 可一键恢复纯原版），或在生存模式下调用 `ouranix_spawn_display_entities`。
3. **禁止模型自行审批 `appeal_audit`**：怀疑误报时必须先完成 `>= 2` 张多视图渲染核查，仅能提交 `request`，禁止自批放行或伪造人类同意（必须由用户在 Studio 点击签发绑定 `world.revision` 的一次性 `approval_token`）。
4. **禁止臆造非法方块 ID**：禁止杜撰目标 MC 版本不存在的方块 ID 或不兼容状态，拿不准时调 `ouranix_list_mod_blocks` 核验。

---

## 5. 完整模式（51 工具）与可编程 Rhai 几何工作流

### 5.1 标准分阶段建造流程（参数化图元 + 可编程 Rhai 几何）
推荐让 AI 遵守 **“分阶段建 → 每阶段实拍验图 → 审图修错 → 最终全量审计导出”** 的渐进工作流：
1. **立意与微扰**：调用 `ouranix_template(action="perturb_prompt")` 与 `study_cluster` 学习家族共性（不照搬体素），可选调用 `ouranix_replace_blocks(solve_palette_only=true)` 求解和谐色板。
2. **地形与勘测**：`ouranix_sculpt_terrain` / `erode_terrain` / `terrain_brush` 造地，用 `ouranix_survey_map(include_constraints=true)` 与 `ouranix_query_surface` 锁定锚点标高，首拍验图。
3. **宏观体量、接地与自由几何**：可用 `site_grounding` / `macro_massing` / `hall_box` 等 33 种参数化原语快速搭架，**强模型也可以直接用 `ouranix_eval_sculpt` 写自定义建筑几何**——内置对称镜像（`mirror_x`/`mirror_z`/`mirror_xz`、`radial_set`、`repeat_linear`）、贝塞尔曲线与管道（`bezier3`、`bezier_tube`）、多边形填充（`polygon_fill`）、旋转体与放样（`revolve`、`hollow_revolve`、`loft_y`）以及 SDF 隐式体与平滑布尔（`sd_box`/`sd_sphere`/`sd_cylinder`/`sd_torus`/`sd_capsule`/`smin`/`smax`），支持 `part_id`、`replace_part` 与 `auto_resolve`。
4. **中观立面、屋顶与精雕**：用 `cga_facade`、`multi_wing_roof`、`east_asian_roof`、`parametric_roof`、`parametric_vault`、`build_rotated`、`sculpt_curve` 与 Rhai `eval_sculpt(subvoxel_scale=2)` 做出 4–6 格真实立面进深与曲线张力。
5. **可步行内装与物理/CIELAB 风化**：用 `interior_structure(furnish=true, story_rooms=[...])`、`interior_staircase` 布置 `0.6×1.8` 无阻室内；用 `ouranix_replace_blocks` 的 `masonry_coursing`（水平错缝分段砌筑 + `max_cluster_run` 连片上限 + `base_field_ratio` 主面连续保留）与 `weathering_causes`（`damp_base` / `window_drip` / `eave_shadow` / `corner_wear` 物理成因做旧），或 `macro_painting=true, gradient_mode="baked_ao"|"macro_tripartite"` 做自然风化。
6. **真骨架生态园林与灯光**：用 `tree`（16 种真骨架树，全部 `persistent=true`）、`garden_rock`、`waterfall`、`garden_path`、`garden_bridge`、`scatter_forest` 与 `set_biome` 完成配景。
7. **气密修复、物理审计、误杀申诉与导出**：调用 `ouranix_resolve_world(auto_seal_roof=true, auto_seal_seams=true)` → 运行 `audit_craft`（强模型可传 `physical_only=true` 只检物理底线、屏蔽风格代理建议）；如遇疑似误杀，先完成 `>= 2` 张多视角 PNG 自查再调用 `ouranix_inspect_region(mode="appeal_audit")` 提交人工复核（豁免严格绑定 `world.revision`，任何改动立刻失效）→ 拍 `vanilla` 验色图 → 保存与多格式导出。

### 5.2 原生参考图复刻与视觉选块闭环（`palette_sheet` / `ref_compare` / `bay_corner_sample` / `walkthrough_3pt`）
当用户提供单张或多视角参考图/视频帧，或需要多模态模型精准选材与验收时，优先使用原生 `ouranix_capture_camera` 视觉闭环（勿用本地 Python/PIL 脚本替代）：
1. **实拍色卡选块（`preset="palette_sheet"`）**：实时从当前加载的正版 `client.jar` / HD 资源包 / 模组 `.jar` 图集拼出按色系、明度与纹理粗糙度排序的带名色卡 PNG（支持 `family`、`face`、`query`、`blocks`、`max_roughness`、`exclude_gravity`、`include_mods`，默认 `images="inline"`）。
2. **结构拆解（`preset="analyze_ref"` / `analyze_multiview` / `visual_hull`）**：输出前景九宫格/切片、对称轴、开间数、屋顶坡度、推荐层高表与去偏色色板，并写入 `refspec.json`（这组分析预设默认 `images="paths"` 写盘返路径防撑爆上下文，需要内联直看传 `images="inline"`）。
3. **灰模同机位叠图 + 锚点防镜像（`preset="ref_compare"`）**：灰模落地后立即按参考图 EXIF 方向与宽高比渲染并排对照图与可调透明度叠加图（`overlay_alpha`，默认 `0.45`，`images="inline"`）；传入 `>= 3` 个非对称 `landmarks`（`{name, ref_xy, render_xy}`）可量化输出 `pixel_mae`、`landmark_deltas`、`horizontal_order_warnings` 与 `mirror_detected`，防止比例跑偏或左右镜像翻反（需自动拟合机位与 3D 修复框时补 `compare_image` 或 `preset="multiview_diff"`）。
4. **单开间打样 + 1.62m 三点游线**：全楼展开细化前先拍 `preset="bay_corner_sample"`（1 个代表开间 + 1 个转角近景）验收立面进深与收口；终审拍 `preset="walkthrough_3pt"`（1.62m 玩家眼高「入口 → 转折 → 内部回望」）+ `quality="vanilla"` 核查真实近景与色阶。

### 5.3 提示词词块微扰（甲基化随机 `perturb_prompt`）说明
- **原理**：将原始提示词按语义无损切块，概率开启 `【+自拟前修饰】` / `【+自拟后修饰】` 开放槽位由模型自拟，**零硬编码任何风格/朝代词库**；同时在未锁定的 4 个纯物理维度（`relief_profile` 地势、`orientation_axis` 朝向、`massing_silhouette` 轮廓、`season_light` 时节光影）随机抽取坐标，打破模型默认“坐北朝南+北崖瀑布”的舒适区塌缩。
- **默认状态**：开启，强度 **`45%` 均衡档**（最多开 2 槽、抽 3 维物理坐标），并在 Ouranix Studio 左侧 `🎲` 面板实时可调、持久化到 `ouranix_config.json`。
- **如何关闭**：需要 100% 严格按原提示词字面执行时，在 Ouranix Studio 点 `🎲` 切为 **关闭 0%**，或在对话中说明“关闭提示词微扰”（AI 会传 `perturb_prompt=false`）。

### 5.4 51 个原生 MCP 工具分类速查

| 分类 | 工具列表 | 核心用途 |
| :--- | :--- | :--- |
| **世界管理 (8)** | `ouranix_list_worlds`, `ouranix_world_info`, `ouranix_new_world`, `ouranix_save_world`, `ouranix_load_world`, `ouranix_delete_world`, `ouranix_set_mc_version`, `ouranix_import_world` | 多工作流管理、跨版本方块兼容转换、导入外部 `.mca/.litematic/.schem/.nbt` |
| **地形植被 (6)** | `ouranix_sculpt_terrain`, `ouranix_erode_terrain`, `ouranix_terrain_brush`, `ouranix_sky_island`, `ouranix_scatter_forest`, `ouranix_set_biome` | GPU 地形/水力侵蚀、局部笔刷、浮空岛、真骨架生态造林与 4×4 生物群系 |
| **建筑精雕 (10)** | `ouranix_build_structure`, `ouranix_build_blueprint`, `ouranix_sculpt_curve`, `ouranix_build_rotated`, `ouranix_eval_sculpt`, `ouranix_fill_box`, `ouranix_set_blocks`, `ouranix_replace_blocks`, `ouranix_set_block_entity`, `ouranix_build_mapart` | 33 类参数化建筑/园林/大建筑/内装编译器、3D 曲线放样、任意角度斜转、Rhai 48 函数（400 万块 + 确定性预算 + 2×/4× 子体素）可编程几何、物理做旧/错缝砌筑/CIELAB 渐变、告示牌/旗帜/书架 NBT、3D 地图画 |
| **微扰与资产库 (1)** | `ouranix_template` | `perturb_prompt` 词块微扰、`study_cluster` L2 共性学习、`study_library_cluster` L3 资产库学习、`seed_starter_library` 6 套种子、375 套微结构检索/预览/放置与复制粘贴 |
| **审计修复与勘测 (8)** | `ouranix_resolve_world`, `ouranix_inspect_region`, `ouranix_fix`, `ouranix_query_surface`, `ouranix_survey_map`, `ouranix_get_annotations`, `ouranix_resolve_annotation`, `ouranix_apply_voxel_bin` | 气密补封与连接态修复、21 模式只读审计（含 `physical_only=true` 与 Studio 令牌门禁 `appeal_audit`）、幂等自动修复（`ouranix_fix`）、表面探测、L0.5 坡度约束与 Lynch 五要素地图、读取/核销 Studio 3D 标点、OVOX 高速写入 |
| **渲染视口 (2)** | `ouranix_capture_camera`, `ouranix_focus_viewport` | GPU 离线拍照与拍片（25 种预设：含 `vanilla`/`cinematic`/`palette_sheet`/`ref_compare`/`walkthrough_3pt`/`bay_corner_sample`/`multiscale`/`turnaround`/`render_block_states`/异步 60fps MP4）及实时联动视口镜头 |
| **协作与决策 (6)** | `ouranix_design_choice`, `ouranix_claim_region`, `ouranix_release_region`, `ouranix_list_regions`, `ouranix_undo`, `ouranix_redo` | 双端多分支方案选稿托盘（`draft`/`ask`/`await`/`answer`）、多 Agent 并行施工区域锁、全状态原子撤销/重做 |
| **模组与实体 (6)** | `ouranix_import_mod`, `ouranix_list_mods`, `ouranix_list_mod_blocks`, `ouranix_spawn_display_entities`, `ouranix_list_display_entities`, `ouranix_clear_display_entities` | 模组 `.jar` 导入（支持 `framework:open_model` 与高分非方形 UV 裁切）、按需 `paint_resource_pack`、L1 7 维 246 词典 + 368 维双语检索与 `family_cluster_summary`、按需展示实体 |
| **多格式导出 (4)** | `ouranix_export_litematic`, `ouranix_export_schem`, `ouranix_export_schematic`, `ouranix_export_world` | 导出 Litematica v6/v7、Sponge `.schem`、1.12 `.schematic`、完整 `.mca` 存档 / `patch_world_dir` 原地补丁 / 生存 BOM / 乐高说明书 `.html` / `.glb` / 离线 `.html` / 自动建造数据包 |

> 注：默认 `/mcp` 渐进模式（`progressive`）还会额外暴露 1 个元工具 `ouranix_discover_tools`，用于按 `domain`/`query` 或 `(tool, kind|action|preset|mode)` 按需拉取 `<= 2 KB` 扁平子 Schema 与示例；全部 51 个工具随时可直接调用。

---

## 6. Pure-TCP 脚本/评测通道与 `ouranix_weak` 引导协议

面向快速/轻量模型、Python 批处理脚本与基准评测提供的 **Pure-TCP 传输通道（`127.0.0.1:7861`）** 与提示词层 **`skills/ouranix_weak/SKILL.md`**：

### 6.1 两种接入方式怎么选？
1. **Pure-TCP 代码优先通道（`127.0.0.1:7861`，脚本/评测推荐）**
   - 只要客户端/Agent 拥有 Python 或 Shell 执行能力，优先使用自带的零依赖标准库 SDK `scripts/ouranix_tcp.py`（`OuranixTCP`）或 `ouranix tcp` CLI。
   - **优势**：零 JSON-RPC / MCP Schema Token 消耗；支持单条 TCP 长连接发送 `pipe` 批量事务、内置 `part_id` 部件台账（自动返回 `top_y` / `roof_y` 锚点防悬空）、`txn_mark` / `txn_revert` 秒级回滚、CIELAB `palette_harmony`、原生 `sculpt_stream` 与 `soften_edges`。
2. **默认 HTTP MCP（`http://127.0.0.1:7860/mcp`，无 Shell 客户端通用）**
   - 直接使用默认 `progressive` 档位（15 个工具：14 核心 + `ouranix_discover_tools`，~16 KB），配合 `skills/ouranix_weak/SKILL.md` 提示词层即可。
   - 旧公共入口 `?profile=weak` 已下线并返回 `410 Gone`；历史 14 工具 schema 归档于 `bench/fixtures/weak_profile/` 仅供评测复验。

### 6.2 Pure-TCP `OuranixTCP` 标准用法与核心 API
```python
from ouranix_tcp import OuranixTCP

with OuranixTCP("127.0.0.1", 7861, world="my_weak_build") as c:
    c.new_world("my_weak_build", mc_version="1.21.11")

    # 1. 纯 CIELAB 色彩科学求解色板（零预设，由模型自选主色锚点）
    pal = c.palette_harmony(
        anchor="#7E776E",           # 任意 Hex 或合法 MC 方块名
        harmony="analogous",        # analogous | complementary_muted | split_complementary | earth_tonal
        contrast="balanced",
        roof_tone="darker",         # darker | lighter | accent_hue
        exclude_gravity=True,
    )["data"]

    # 2. 地形塑形（hill 山顶台地逻辑，避免火山坑埋屋）
    site = c.terrain(
        part_id="site", profile="hill",
        cx=0, cz=0, rx=48, rz=48,
        base_y=64, peak_height=8,
        center_plaza_r=24, center_plaza_y=64,
    )
    y0 = site["part"]["top_y"]  # 始终落在高台顶部

    # 3. 灵动体量、曲檐、灰空间与水系（零风格硬编码纯几何原语）
    main = c.hall(
        part_id="main", cx=0, y=y0, cz=0, w=18, h=11, d=14, floors=2,
        wall=pal["wall"], trim=pal["trim"], pillar=pal["foundation"],
        foundation=pal["foundation"],
        porch_side="south", jetty=True, balcony_side="east",
    )
    c.roof_curved(
        part_id="main_roof", cx=0, y=main["part"]["roof_y"], cz=0,
        w=18, d=14, h=8, profile="concave", overhang=2.0,
        roof=pal["roof"], trim=pal["trim"],
    )
    # 还可自由组合：c.tower / c.facade / c.colonnade / c.vault / c.roof_multi_wing
    # / c.roof_east_asian / c.rotated / c.curve / c.stream / c.tree / c.rock / c.path

    # 4. 边缘柔化、CIELAB 风化与自动修复
    c.soften_edges(density=0.45)
    c.replace(pal["wall"], to_palette=pal["wall_ramp"], gradient_mode="baked_ao",
              only_exposed=True, exclude_gravity=True)
    c.measure_parts()
    c.auto_repair(dry_run=False, max_float_size=8)

    # 5. 硬门禁验收（不达 PASS 直接抛出 OuranixTCPError，杜绝虚报成功！）
    rep = c.assert_craft_pass()
    print("PASS:", rep["defect_budget"]["summary"])
    print("\n".join(rep["silhouette_ascii"]["front_skyline"]))

    # 6. 多视角验图 & 带门禁导出
    c.see(mode="vanilla", preset="front_right", width=960, height=540, force=True)
    c.see(mode="cinematic", preset="front_right", width=960, height=540, force=True)
    c.see(mode="parts_color", preset="front_right", width=640, height=360, force=True)
    c.call("save_world", {})
    c.export("my_weak_build", fmt="world", check=True)
    c.export("my_weak_build", fmt="litematic", check=True)
```

### 6.3 `audit_craft` 物理硬门禁、自动修复、误杀申诉与 Pure-TCP 最小契约字段
Pure-TCP 通道（`assert_craft_pass()` 与 `export(check=True)`）强制执行**导出前 `PASS` 物理硬门禁**：任何阻塞型缺陷（`blocking_defects` 非空）都会返回 `verdict="fail"` 或 `verdict="fixable"` 并阻断导出（需要导出半成品时可显式传 `check=False` 或切至默认 `/mcp`）。

- **推荐修复顺序**：
  1. 运行 `ouranix_resolve_world` 自动对齐楼梯/墙体/栏杆/模组连接并补封基础漏缝；
  2. 运行 `ouranix_inspect_region(mode="audit_craft")`（强模型可传 `physical_only=true` 只检物理底线、屏蔽风格代理建议）；
  3. 对可自动修复项调用 **`ouranix_fix`**（可传 `defect_code` 定向修复或 `"ALL"`，支持 `dry_run: true` 预览坐标；自动修复会内部复检，若 `UNREACHABLE_SEALED_INTERIOR` 经四面尝试仍无法打通将如实返回 `ok: false, reason: "manual_door_required"` 并附候选坐标）；
  4. 若确认为误杀，先完成 `>= 2` 张多视图 PNG 渲染（或 `>= 1` 张 `turnaround`/`multiscale`/`ortho` 联图）自审，再调用 `ouranix_inspect_region(mode="appeal_audit", action="request", ...)` 推送至 Ouranix Studio；人工在 Studio 点击批准签发绑定 `(decision_id, world.revision)` 的一次性 `approval_token` 后，调用 `action="resolve"` 携带该令牌兑现豁免（严禁 Agent 自批，任何体素修改即刻失效）；
  5. 修复或核准完成后再执行 `export(..., check=True)`。
- **阻塞型物理安全门禁（硬底线）**：`TERRAIN_OCCLUDING_BUILD`（建筑被地形土石掩埋/陷入坑中）、`FLOATING_BLOCKS`（悬空碎块）、`UNSUPPORTED_GRAVITY_BLOCKS`（重力方块无支撑）、`ENCLOSURE_LEAKS`（屋顶针孔与墙顶漏缝）、`UNREACHABLE_SEALED_INTERIOR`（封闭不可达室内）
- **可选弱模型防盒子建议（非阻塞，可由 `physical_only=true` 屏蔽）**：`FLAT_MONOLITHIC_SKYLINE`、`RIGID_RECTANGULAR_FOOTPRINT`、`LACKS_BREATHABLE_GREY_SPACE`、`STIFF_FULLCUBE_GEOMETRY`、`PALETTE_CHROMA_CLASH`、`FLAT_MONOTONIC_WALL`、`MONOTONE_WALL_NO_WEATHERING`、`INSUFFICIENT_LIGHTING`、`NO_BOTANICAL_LANDSCAPE`（不再作为硬性审美律法，按建筑题材自由取舍）
- **无视觉模型辅助反馈**：自动输出 3 面板纯文本 ASCII 天际线（正视 / 侧视 / 俯视）与 `parts_color` 分色预览，让纯文本弱模型也能“看清”自身造型问题。
- **Pure-TCP `audit_craft` 截断安全与最小稳定契约字段**：当单次回执 `data` 超过 `8192` 字符触发紧凑截断（`essential` 分支）时，引擎会在 `data` 中标记 `truncated: true` 与 `original_chars: <整数>`，并**始终保留以下最小契约字段**供脚本/Agent 稳定消费（不会因截断丢失）：

| 字段路径 | 类型 | 说明 |
| :--- | :--- | :--- |
| `verdict` / `data.verdict` | `string` | 顶层小写 `"pass"`/`"fail"`；`data.verdict` 为 `"PASS"`/`"FIXABLE"`/`"FAIL"` |
| `data.export_allowed` | `bool` | 是否允许通过弱模式导出门禁（`verdict == "PASS"`） |
| `data.audit_scope` | `string` | 审计边界来源（`explicit_bounds` / `arch_edit_bounds` / `world_bounds`） |
| `data.defect_budget` | `object` | 缺陷预算摘要（`blocking_count`、`advisory_count`、`summary` 如 `结构：0 项阻断 / 2 项建议` 及条目列表；默认**不输出**工艺分数与字母评级，离线基准回归时可通过 `OURANIX_BENCHMARK_SCORING=1` 或 CLI `--benchmark-score` 启用 `structural_score`） |
| `data.blocking_defects` | `array` | 前 8 条阻塞缺陷，每条保底含 `code`、`severity`、`blocking`、`message`、`auto_fixable`、`fix_tool` |
| `data.truncated` / `data.original_chars` | `bool` / `int` | 仅当超出 `8192` 字符触发紧凑摘要时出现 |

---

## 7. Ouranix Studio 实时 3D 视口与渲染工坊指南

浏览器打开 `http://127.0.0.1:7860/` 即可进入 Ouranix Studio（原生渲染 Mojang 3D 烘焙模型与模组 3D 模型：还原讲台 22.5° 斜面、镂空花盆与灯罩反面剔除、杜鹃花丛、按钮、铁门/原版门、双层半透明蜂蜜块、砂轮/梯子/竹子以及 `framework:open_model` 与高分非方形 Mod UV 裁切；若 `client_jars/` 尚未放入正版客户端 `.jar`，会自动弹出引导框并支持一键上传或重新扫描）。

### 7.1 顶部栏与基础快捷键
- **基础漫游**：左键拖拽原地旋转视角 · 右键/中键拖拽平移 · 滚轮前后推进 · `WASD` + `Q/E` + `Shift` 自由飞行 · `Ctrl+Z` / `Ctrl+Y` 全状态撤销/重做。
- **顶栏控件**：左上角「并行施工工作流」抽屉（新建/切换/加载/删除世界与版本切换 `1.20.1 / 1.21.1 / 1.21.11 / 26.3`）；中部时间滑块与「原版 / 光影」实时着色切换；右侧「手册」「渲染工坊」「保存」「导出」。
- **底栏兜底贴图提醒**：未检测到原版客户端 `.jar` 时在视口底部提示，点击「收起」可折叠为右下角小徽章避免遮挡面板，导入 `.jar` 后自动隐藏。

### 7.2 左侧工具栏全导览
| 工具 | 核心功能 |
| :--- | :--- |
| 漫游浏览 | 关闭所有浮窗，纯净赏景 |
| 🖌️ 3D 手修工坊 | 球/盒/柱/涂装/植被笔刷、3D 平滑融化、条件遮罩、CIELAB 渐变刷、对称镜像、3D 调试棒与曲线放样；所有手修实时对 AI 可见且进入撤销栈 |
| 🏛️ 参数化建筑 | 曲率屋顶、拱顶、自动室内楼板/楼梯/屋架及任意角度（22.5°/30°/45°）无破洞斜转 |
| 🎭 展示实体微雕 | 【严格按需】管理 `block/item/text_display` 及导出 `.mcfunction` |
| 🔀 方案分支对比 | 对选区存 A/B/C 多方案，同视角分屏拉杆对比后一键采纳 |
| 🎲 词块微扰滑块 | 总开关 + `0%–100%` 强度滑块 + 4 档预设 + 「试抽一次」实时预览，自动持久化 |
| 🩺 3D 缺陷体检 | 一键运行 `text_audit / audit_enclosure / audit_floating / audit_interior / audit_chinese`，在 3D 视口以红/琥珀线框高亮缺陷，点击瞬移并支持「🔧 一键补封」 |
| 📏 3D 激光测距 | 点选两点测 ΔX/ΔY/ΔZ、奇偶中轴与坡度比 |
| 📍 3D 标点与抠图 | **`Alt + 点击`** 方块表面插图钉并写返修意见，对 AI 说「看一下我的标记点」即可定点精修并自动核销；也支持两点框选抠图存库 |
| ✂️ 实时 3D 剖切 | 沿 X/Y/Z 实时切开墙顶透视室内（纯视觉不破坏方块），一键导出乐高式逐层说明书 `.html` |
| 🗺️ 2D 草图/高度图 | 手绘平面分区或上传灰度 PNG 高度图一键编译 3D 地形 |
| 🧶 资源包热切换 | 上传 `16×/32×/64×` `.zip` 资源包热切换生效，支持下载自绘资源包与一键还原原版 |
| 🎨 3D 地图画工坊 | 上传任意图片生成真 3D 阶梯或省料压缩地图画 |
| 📦 3D 资产库 | 浏览 `library/` 三级目录树 `.litematic` 资产，支持旋转、镜像、换肤左键落地 |
| 🧩 模组 `.jar` 管理 | 上传/扫描 NeoForge/Fabric/Forge 模组 `.jar` 并与原版方块混搭 |
| 📥 导入投影存档 | 拖入 `.litematic` / `.schem` / `.schematic` / `.nbt` 平移旋转叠加到当前世界 |
| 🧭 卫星俯视地图 | 实时锚定当前**摄像机位置与朝向视锥**（而非焦点目标），鸟瞰整图，点击任意坐标直接移动摄像机瞬移到位 |

### 7.3 渲染工坊 Pro（`🎬` / `ouranix_capture_camera`）
- **原版验色（`quality="vanilla"`）**：正宗 MC 原版着色与方向光，无后处理滤镜干扰，最适合核对材质与方块色差。
- **电影光影（`quality="cinematic"`）**：硬件 GPU 路径追踪软阴影、水面反射、体积雾、景深（DoF）与自然泛光。
- **专业相机预设与 MP4 导出**：`multiscale`（宏观+第五立面+中观+1.62m 四宫格）、`walkthrough_3pt`（入口 → 转折 → 内部回望 1.62m 三点游线）、`bay_corner_sample`（单开间 + 45° 外转角近景打样）、`palette_sheet`（从当前 `client.jar`/资源包/模组图集实时拼接的色系×明度可视化色卡）、`ref_compare`（参考图同机位并排对照 + 可调透明度叠加 + 地标偏移与左右镜像检测）、`turnaround`（四向环视+剖切）、`interior_rooms`（室内自动取景）、`render_block_states`（模组方块状态预检）、支持透明底抠图与异步 60fps 环绕/生长延时 MP4 视频导出（**导出 MP4 需本机已安装 `ffmpeg`**，Windows 可执行 `winget install Gyan.FFmpeg`，macOS `brew install ffmpeg`，Linux `sudo apt install ffmpeg`，运行 `ouranix doctor` 可一键检测）。

---

## 8. 导入 / 导出格式与进游戏对照表

| 格式 | 推荐用途 | 触发方式 |
| :--- | :--- | :--- |
| **`.litematic`（v6 / v7）** | 配合 Litematica 投影模组在生存模式照着逐层搭建，兼容 MC `1.20.1`–`26.3` | Ouranix Studio 导出菜单 / `ouranix_export_litematic` / `c.export(..., fmt="litematic")` |
| **乐高式逐层建造说明书 `.html`** | 单文件完全离线网页，逐层高亮方块坐标、朝向与本层材料表，不装 Mod 也能对照手建 | 剖切面板 / 导出菜单 / `ouranix_export_world(format="blueprint_html")` |
| **生存材料总账 BOM（`.md` / `.csv` / `.json`）** | 统计全建筑精确材料数量并自动换算为组数（Stacks）与潜影盒数（Shulker Boxes） | 导出菜单 / `ouranix_export_world(format="bom_md")` |
| **`.mca` 可玩 Java 存档 `.zip` & 原地补丁** | 解压放进 `.minecraft/saves/` 直接开玩；或指定 `patch_world_dir` + `backup=true` 无损原地写回老存档 | 导出菜单 / `ouranix_export_world(format="world")` |
| **`.schem` / `.schematic`** | WorldEdit / FAWE / Axiom / Amulet 导入粘贴（`.schematic` 兼容 1.12.2） | 导出菜单 / `ouranix_export_schem` / `ouranix_export_schematic` |
| **自动建造数据包 `.zip`** | 免装 Mod，放入存档 `datapacks/` 执行原版命令自动搭建（完整支持展示实体） | 导出菜单 / `/api/export_datapack` |
| **`.ouranix` 原生工程存档** | 无损保存全部方块、群系、方块实体、展示实体、自定义头颅像素与撤销历史，支持自动 30s 静默备份 | 顶栏 `💾 保存` / `ouranix_save_world` |
| **离线 3D 展示 `.html` & `.glb`** | 双击离线 3D 旋转赏景，或导入 Blender / Unreal / Unity 二次渲染 | 导出菜单 / `/api/export_html` / `/api/export_glb` |
| **4K 海报 / 60fps MP4** | GPU 光影渲染图、原版验收图、透明底立绘与生长延时视频 | `🎬 渲染工坊` / `ouranix_capture_camera` |

---

## 9. 高质量提示词写法与避坑指南

### 9.1 9 条高产出实战准则
1. **开头定版本与流派**：未指定时默认 MC `1.21.11`；如果在旧服游玩，首句写明「使用 MC 1.20.1」或「1.21.1」，并明确要**写实生存可造**还是**色彩流艺术创作**。
2. **明确尺度范围**：给大致占地（如 `64×64` 独栋、`96×96` 庭院、`128×128+` 群落/城池），超大体量主动要求「先建白模看四尺度联图，确认后再精雕」。
3. **写清必留要素、留白自由维度**：需要严格还原时明确说「关闭提示词微扰（`perturb_prompt=false`）」；想探索惊喜构图时保持默认 45% 微扰即可。
4. **善用 Ouranix Studio 3D 标点返修**：发现局部瑕疵（如楼梯口不合理、避雷针悬空、窗户遮挡），直接在视口 **`Alt + 点击`** 插图钉写备注，再告诉 AI「看一下我的标记点」，比纯文字描述精准 10 倍。
5. **验收必看 `vanilla` 原版图**：光影图容易掩盖材质杂乱与过曝灯光，定稿前务必看一张 `quality="vanilla"` 原版实拍。
6. **三大按需能力显式表态**：需要展示实体微雕、自定义 3D 头颅摆件或自绘材质包贴图时，在提示词中明确授权，否则 AI 会按红线默认跳过。
7. **弱模型务必配 Pure-TCP + `ouranix_weak`**：用 DeepSeek / Flash / Qwen 等模型时，启动 `:7861` 并让其走 `ouranix_tcp.py` + `assert_craft_pass()`，稳定度远高于让弱模型盲调全部 51 个 MCP 工具。
8. **改造老存档先局部导入再补丁**：用 `ouranix_import_world` 指定有限坐标区导入改造，验收满意后再用 `patch_world_dir`（`backup=true`）无损写回。
9. **善用 `🔀` 分支对比**：纠结屋顶曲线或两种配色方案时，让 AI 或自己在 Ouranix Studio 里存 A/B 分支，用分屏拉杆直观二选一。

### 9.2 常用提示词范例
- **前沿强模型自由创作（配 `ouranix_minimal` + Rhai + 1.62m 游线终审）**：  
  > `MC 1.21.11，建一座 96×96 写实生存可造的江南山水园林与二层临水茶楼；选材先看 palette_sheet 色卡，屋面与曲桥优先用 ouranix_eval_sculpt 自由塑形，细化前先拍 bay_corner_sample 验一个开间和转角，外墙用 masonry_coursing + weathering_causes 做物理做旧，终审跑 audit_craft(physical_only=true) 与 walkthrough_3pt 1.62m 游线图后导出存档与 Litematica v7。`
- **参考图精准复刻（同机位叠图 + 锚点防镜像）**：  
  > `请关闭提示词微扰（perturb_prompt=false），按我给你的参考图复刻建筑：先用 palette_sheet 挑真实图集方块并用 analyze_ref 定尺，搭出主体灰模后立刻跑 capture_camera(preset="ref_compare", landmarks=[...]) 确认轮廓比例且 mirror_detected=false 再进细化，最后拍 vanilla + walkthrough_3pt 验收。`
- **严格字面复刻（关闭微扰）**：  
  > `请关闭提示词微扰（perturb_prompt=false），严格按原词建造：MC 1.21.11，纯平地、坐北朝南、五开间单檐歇山正殿，正面宽 25 格、进深 15 格，青灰瓦白墙，四周规整青石广场不加山水。`
- **3D 标点定点返修**：  
  > `看一下我在 Ouranix Studio 中打下的标记点，逐条修复并核销后，给我拍一张近景 vanilla 验收图。`
- **弱模型纯 TCP 指令**：  
  > `使用 ouranix_weak 技能通过 Pure-TCP 127.0.0.1:7861（ouranix_tcp.py）建造一座哥特教堂及庭院，先用 palette_harmony 求解配色，务必通过 assert_craft_pass() 并导出世界与投影。`

---

## 10. 常见问题与排错（FAQ）

**Q1. 启动提示 `7860` 或 `7861` 端口被占用怎么办？**  
检查后台是否已有 Ouranix 进程在运行。如需多开或避开冲突，同时指定两个不冲突的端口（注意 `7861` 默认是 Pure-TCP 端口，不要把 HTTP 端口改到 `7861` 导致自冲突）：
```bash
ouranix serve --port 7870 --tcp-port 7871
```
随后将客户端 MCP 地址改为 `http://127.0.0.1:7870/mcp`，TCP 客户端连接 `127.0.0.1:7871`。

**Q2. 无独显笔记本或云服务器上 GPU 初始化报错/花屏？**  
启动时添加 `--no-gpu`：
```bash
ouranix serve --port 7860 --no-gpu
```
引擎自动切换为多核纯 CPU Rayon 渲染与地形计算，全部功能完整可用。

**Q3. AI 擅自加了我没提到的季节、朝向或地形起伏，如何关掉？**  
这是默认开启的 45% 词块微扰（`perturb_prompt`）在发挥作用。在 Ouranix Studio 左侧点 `🎲` 切为 **关闭 0%**，或在提示词中写明「关闭提示词微扰 / `perturb_prompt=false`」即可 100% 字面直通。

**Q4. 导出的 `.litematic` 在 MC 1.20.1 中提示缺少 `iron_chain` / `pale_oak` 等方块？**  
未指定版本时默认目标为 MC `1.21.11`。开工前在 Ouranix Studio 顶栏切换版本或在提示词开头说明「使用 MC 1.20.1」，引擎会自动转换不兼容方块并输出对应的 Litematica v6 投影。

**Q5. 误关命令行窗口或意外断电，刚造好的建筑会丢吗？**  
不会。引擎每 30 秒会对空闲 ≥15 秒的已修改世界自动执行原子落盘保存（并保留 `.bak`），重启后在 Ouranix Studio 左上角工作流列表重新加载即可恢复。

**Q6. 导入模组 `.jar` 后出现紫黑缺失贴图块怎么处理？**  
确认 `.jar` 已放入 `mods/` 目录并重启（或调用 `ouranix_import_mod` 重新扫描）；让 AI 放置不熟悉的模组方块前，先用 `ouranix_capture_camera(preset="render_block_states", states=[...])` 预检方块外观，避开技术方块。

**Q7. 弱模型在 Pure-TCP / `ouranix_weak` 下 `assert_craft_pass()` 报错退出，或前沿模型遇到误报阻断怎么办？**  
`assert_craft_pass()` 拦截的是**物理阻塞型缺陷**（`TERRAIN_OCCLUDING_BUILD` 地形埋屋、`FLOATING_BLOCKS` 浮空碎块、`UNSUPPORTED_GRAVITY_BLOCKS` 悬空重力块、`ENCLOSURE_LEAKS` 屋顶/接缝漏孔、`UNREACHABLE_SEALED_INTERIOR` 封闭不可达室内）；而 `FLAT_MONOLITHIC_SKYLINE` / `LACKS_BREATHABLE_GREY_SPACE` 等造型建议已降级为非阻塞提示（前沿模型传 `physical_only=true` 可直接跳过）。遇到物理报错时让模型按缺陷码定向修复后重跑 `ouranix_fix` / `auto_repair` 即可；若确认为有意悬浮等误杀，先完成 `>= 2` 张多视图渲染自审再调用 `inspect_region(mode="appeal_audit", action="request", ...)`，由用户在 Studio 点击签发一次性 `approval_token` 放行。

**Q8. 如何允许局域网其他电脑或远程客户端安全访问 Ouranix？**  
Ouranix 默认开启**本机安全护栏**（仅绑定 `127.0.0.1`，拒绝非本机 `Host` / 跨站浏览器 `Origin`，强制严格零 `'unsafe-inline'` script CSP 与 `audit.jsonl` 结构化审计，且不返回通配 CORS `*`）。需要非本地访问时，启动加上 `--allow-remote` 并建议搭配 `--auth-token`（开启 `--allow-remote` 后，所有文件/路径导入与原地写回参数均自动收口在工作区根目录内）：
```bash
ouranix serve --allow-remote --auth-token my_secret_token
# 若部署在 Nginx/Caddy 反向代理或 SSH 隧道后方，显式保留回环绑定并启用可信代理 XFF 归因：
ouranix serve --host 127.0.0.1 --allow-remote --trusted-proxy --auth-token my_secret_token
```
- 浏览器访问 Ouranix Studio：通过 `POST /api/auth/session`（JSON 体 `{"token":"my_secret_token"}`）直接写入 `HttpOnly` Cookie，或先带 `Authorization: Bearer my_secret_token` 调用 `POST /api/auth/exchange` 换取 60 秒一次性 `code`，再访问 `http://<服务器IP>:7860/?code=<one_time_code>` 自动兑换 Cookie 并 `303` 剥离 URL 参数（已移除不安全的 `?token=` 查询参数登录）；
- 远程 MCP 客户端：仅在请求头带 `Authorization: Bearer my_secret_token` 或 `X-Ouranix-Token: my_secret_token`；
- 远程 Pure-TCP Python SDK：`OuranixTCP("<服务器IP>", 7861, token="my_secret_token")` 或 `ouranix tcp --host <IP> --token my_secret_token`。

**Q9. 导出 60fps MP4 环绕/生长视频提示找不到 `ffmpeg`，或遇到异常如何快速排查反馈？**  
1. 运行 **`ouranix doctor`** 一键检查 `ffmpeg`、`client_jars/`、GPU/CPU 回退、端口 `7860/7861` 占用、`data_dir` 权限与损坏工程文件；若缺失 `ffmpeg`，按输出指引安装即可（不影响静态 PNG / 3D 视口 / 投影导出）。  
2. 若单个 `.ouranix` 存档损坏导致旧工程异常，启动时引擎会自动跳过损坏文件；也可执行 **`ouranix serve --safe-mode`** 跳过第三方模组与旧会话安全启动。  
3. 提 Bug 或进 **QQ 交流群 `1134551346`** 求助前，运行 **`ouranix diag`** 导出脱敏诊断包 `.zip`（含 `doctor.json` + 最近 50 次工具调用环缓 + 脱敏日志，不含任何密钥或世界体素），直接附在 Issue 或发群即可大幅缩短定位时间。

**Q10. 为什么 Ouranix 不内置离线 Minecraft 室内刷怪光照（`BlockLight` 0–15 衰减）自动审计？**  
Minecraft 的实际亮度由服务端按版本与 Mod Java 逻辑动态决定（包含条件态发光方块如 `lit=true/false` 炉具、灯笼/蜡烛状态以及第三方模组 `.jar` 中仅存在于 Java 字节码 `BlockBehaviour.Properties.lightLevel` 的自定义光源），离线静态引擎既无法可靠反推所有 Mod 的精确亮度表，也无意复刻完整服务端光照引擎。室内防刷怪与光影效果请以导出进游戏实机客户端（如按 `F3` / `Light Overlay` 模组）为准。
