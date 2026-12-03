# Ouranos v1.1.1

一款纯原生 Rust + 硬件 GPU 加速（DX12 / Vulkan / Metal）的无限尺寸 Minecraft Java（`1.20.1` / `1.21.1` / `1.21.11` / `26.3`）实时建筑引擎、49 工具多 Agent MCP 服务端与 Artismix 实时 3D 协同视口。

> **v1.1.1 新特性（三级树「一对多共性归纳」反僵化引擎 + 中式飞檐引擎级尺度自适应）**：
> - **破除“一对一树映射”僵化（`study_cluster` / `study_library_cluster` / `family_cluster_summary`）**：二级微结构库新增 `ouranos_template(action="study_cluster", preview=true)` 用 MMR 最大多样性抽选 `2..8` 个同族差异范例且**刻意省略原始体素 `voxels`**，自动提炼 **`shared_invariants`（家族共性基因）+ `variation_axes`（自由变化轴）**，让 AI 学多的共性再原创第 `N+1` 个设计而非照搬模板；三级资产库同步新增只读对比 `study_library_cluster`；一级 `ouranos_list_mod_blocks` 多方块命中自动返回 `family_cluster_summary` 材质家族分布。
> - **中式飞檐厚度引擎级按比例自适应**：`east_asian_roof` 与 `audit_chinese` 按短跨自动分层 `small_thin_eave`（小亭/茶阁/民居默认轻盈薄檐，`double_rafter=false, rafter_structure=false` 且体检不误罚）/ `medium_single_rafter` / `large_five_layer`（大殿五层重椽）。
> - **非教条化感知审计**：移除 B2 `"non-random"` 硬锁并在 `audit_perception` 嵌入五句「十秒视觉自检」（`ten_second_human_check`，尊重礼制对称）。

> **v1.1.0 新特性（Morphogen 跨学科认知建筑引擎 + 三级树状分类体系全面完备）**：
> - **三级树状分类完备**：一级方块词典扩至 **246 精标 + 7 维正交树**（新增 `by_terrain/` 地形接地与 `by_culture/` 色彩文化所指 + `morph_family` 形态族）；二级微结构原子库扩至 **357 配方 / 18 分支 / 零空节点**（垂直深耕江南木构、地中海拱廊、北欧高山、古典巴洛克与第三库 `pragmatic_cues/` 语用学暗示技法，全量补齐 `rc` / `joints` / `support_need` / `gestalt_strategy`）；三级持久化资产库内置 **`seed_starter_library` 6 大风格 3 级目录种子资产包**。
> - **Morphogen 契约编译与感知审计**：新增 `ouranos_build_structure(kind="morphogen_spec")`（16 原型纯几何能指字典 + JSON Schema draft 2020-12 校验 + 完整 18 种山地接地手法 & 挖填 ≤ 30% 硬门禁 & BFS 排水 + 第 8 章 `on_fail` 自动回退 + 同 `seed` 哈希复现 + 可选实验项 `optical_refinement`），以及 `ouranos_inspect_region(mode="audit_perception")`（分离留白度 `closure_ratio` 与有视野遮蔽 `occlusion_ratio` + 尺度锚点 + 原型剪影 IoU + G0–G3 仲裁）与 `ouranos_survey_map` **Kevin Lynch 五要素**城市可读性分析。

## 获取方式

本项目完整公开源代码（不含任何混淆器与授权密钥），你可以通过以下任意一种方式使用：

### 方式一：购买官方预编译成品

不想折腾编译环境？直接获取开箱即用的官方安装包：

- **购买链接**：https://ifdian.net/a/Chtholli
- **包含内容**：
  - Windows x64（静态 CRT 零运行库依赖）/ macOS Universal（Apple Silicon + Intel）官方预编译便携包
  - 完整配套的官方建筑 Skill 套装、中文使用手册与免配置启动脚本
  - 开箱即用的离线体验与便捷升级支持
  - 优先 Bug/功能建议 响应与后续版本维护支持
  - 付费成员允许在自己朋友圈内的小范围内私下分享官方成品（仅限非商业个人使用，禁止公开传播或二次倒卖）

你的每一次购买，都直接用于覆盖签名证书、构建服务器成本，并支持项目的长期迭代。

### 方式二：从源码自行构建（免费）

如果你具备基础开发环境，欢迎直接拉取源码在本地自行编译供个人使用（本仓库不提供提前构建好的成品二进制文件）。

**环境要求：**
- Git
- Rust 1.85+（需支持 `edition = "2024"`，推荐最新 stable：`rustup update stable`）
- Windows：Visual Studio C++ Build Tools（MSVC）；macOS：Xcode Command Line Tools
- 选配：`ffmpeg`（仅用于 Render Studio 直出 60fps `.mp4` 视频；未安装时自动导出 PNG 帧序列 `.zip`）

**构建步骤：**

```bash
git clone https://github.com/ChthollySeniorious1105/ouranos.git
cd ouranos
# 拉取依赖并运行单元测试（可选）
cargo test
# 执行正式版构建（启用 Fat LTO）
cargo build --release
```

**启动与接入 MCP：**

```bash
# Windows
.\target\release\ouranos.exe serve --port 7860

# macOS / Linux
./target/release/ouranos serve --port 7860

# 查看各主流 AI 客户端（Claude Code / Codex / Cursor / Gemini CLI / Antigravity 等）MCP 配置
./target/release/ouranos setup all
```

启动后浏览器访问 `http://127.0.0.1:7860/` 打开 Artismix 实时 3D 视口，MCP 端点位于 `http://127.0.0.1:7860/mcp`（同时支持 `/sse` 与 `mcp-stdio`）。无独显或需要纯 CPU 多核回退时，可附加 `--no-gpu` 启动。

## 配套 Skill（位于 `skills/` 目录）

仓库内置全部 **10 套官方建筑 Skill**（2 套通用核心模式 + 8 套独立风格专精），按需复制到你的 AI 客户端技能目录（如 `~/.claude/skills/`、`~/.codex/skills/`、`~/.gemini/config/skills/` 或工作区根目录）即可使用：

- **通用核心模式（v1.0.10）**：`skills/ouranos_architect_survival`（生存写实流）、`skills/ouranos_architect_color`（色彩艺术流）
- **八大风格专精**：`skills/ouranos_style_chinese`（v1.0.10 中式古建跨朝代专精）、`skills/ouranos_style_japanese`、`skills/ouranos_style_gothic_medieval`、`skills/ouranos_style_fantasy_organic`、`skills/ouranos_style_cyberpunk_scifi`、`skills/ouranos_style_modern_brutalist`、`skills/ouranos_style_steampunk_victorian`、`skills/ouranos_style_desert_byzantine`

## 许可协议

本项目采用 [Ouranos Source-Available License](./LICENSE)：源码可免费用于个人学习、修改与自行编译；付费成员允许在自己朋友圈内的小范围内非商业分发官方成品，禁止公开传播、二次倒卖预编译二进制成品或用于竞争性商业服务。
