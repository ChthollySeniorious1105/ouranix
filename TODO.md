# Ouranix Engineering & Community Roadmap (`TODO.md`)

> 这里记录 Ouranix 尚未完成的高优先级计划、社区贡献入口以及明确不改的边界。历史已落地项详见 [`CHANGELOG.md`](CHANGELOG.md)。
>
> 当前基线（`v1.7.0` · `main`）：4-Crate Cargo Workspace（`ouranix` + `crates/ouranix-core` + `crates/ouranix-io` + `crates/ouranix-mcp`），`236` 个 `.rs` 源码文件（`>= 100 KB` 文件数为 `0`），`361` 项 Rust 自动化测试（含 `proptest`、`.ouranix` `v1`–`v5` 迁移矩阵、`--cfg loom` 并发检测、可编程 Rhai 几何与确定性预算、Studio 一次性令牌人工申诉与 `?profile=weak -> 410 Gone` 合同测试；另有 `35` 项 Python 评测/盲评/打包单测与 `scripts/test_web_studio.mjs` 前端检查），`51` 个原生 MCP 工具（`progressive` 默认暴露 `15` 个工具 = `14` 核心 + `ouranix_discover_tools`；`?profile=full` 仅供 legacy/debug；`?profile=weak` 已下线返回 `410 Gone`，原 14 工具 schema 归档于 `bench/fixtures/weak_profile/`），保留 Pure-TCP `:7861` 脚本/评测通道。

---

## 待办事项（评测可信度与外部复跑）

- [ ] **补齐 Token 成本真实遥测（消除 `tokens: uninstrumented`）**：在 `bench/eval_agents.py` 与 `manifest.json` 流程中接入请求/响应 Token 统计，使 `Pure-TCP` 与 `MCP HTTP progressive (15/51)` 的调用回合及真实费用可横向对比。
- [ ] **持续扩大 `suite_v1` 全量 20 题 L3 外部人类双盲投票样本并归档脱敏 `votes.jsonl`**：20 题一键双盲投票站（[`scripts/blind_eval_web.py`](scripts/blind_eval_web.py)，含一浏览器一票 + IP Hash + 限流 + 40 张统一无水印白天盲评图 `renders_blind/`）已上线并采集首批 **102 票**（`20/20` 题、`6` 独立浏览器 / `7` IP Hash，`DeepSeek Flash 2 : 100 Gemini 4 Neon Xhigh`，详见 [`BENCHMARK.md`](BENCHMARK.md)），后续继续扩充公网样本并将脱敏 `votes.jsonl` 归档合入仓库。
- [ ] **征集至少 2 份外部第三方独立复跑报告合入 `bench/reports/`**：改变目前仅靠作者自跑（`rubric_blind_author_run`）的局面，明确附带复跑命令与失败用例留档。

---

## 下一阶段原生引擎与工作流升级（Clean-Room 规划）

### P0 · 视觉选块与参考图同机位量化校核
- [ ] **`ouranix_capture_camera(preset="palette_sheet")` 实时可视化色卡图**：基于 `src/palette/catalog.rs` 与 `src/color_gradient.rs` 现有实时 `atlas_rgba` 及 CIELAB/LCH 指标，运行时直接从用户本地加载的原版 `client.jar` / 资源包 / 模组图集，按「色系 × 明度 × 纹理粗糙度」自动拼出带方块名标签的高清色卡 PNG 返回给视觉模型（仓库保持零 Mojang 版权贴图分发，且原生兼容高清资源包与 Mod）。
- [ ] **`ouranix_capture_camera(preset="ref_compare")` 同机位叠图 + 锚点防镜像门禁**：复用 `capture_camera` 现有 wgpu/CPU 渲染与 `image` 管线，传入 `reference_path` 与可选锚点 `points`，自动按参考图宽高比对齐渲染并原生输出左右并排图 + 50% 半透明叠图，同时返回各锚点像素偏移（`dx_dy_px`）与横向左右顺序反转告警（`x_order_reversed`），在灰模阶段锁死比例与左右手性。

### P1 · 物理成因做旧、砌筑错缝与玩家游线审图预设
- [ ] **`src/color_gradient.rs` / `ouranix_replace_blocks` 物理成因做旧与水平错缝短砌筑**：在现有 `paint_gradient_region` 与 `baked_ao` 基础上新增两项确定性能力：
  - `masonry_coursing`：沿水平砌筑行生成不等长短段、上下错缝，限制 `max_cluster_run` 压低同料大连片并保留连续安静面；
  - `weathering_causes`：按真实物理成因（墙脚返潮、窗下滴水、檐底阴角、转角磨损）定向成片做旧，取代纯随机 `gradient_jitter` 导致的棋盘麻点与水平条纹感。
- [ ] **`ouranix_capture_camera` 新增 `walkthrough_3pt` 与 `bay_corner_sample` 审图预设**：
  - `preset="walkthrough_3pt"`：沿「入口 → 转折 → 内部回望」自动连拍 3 张 `1.62m` 玩家眼高人视图，扭转 Agent 只盯 45° 高空孤岛鸟瞰的惯性；
  - `preset="bay_corner_sample"`：自动锁定 1 个代表开间（Bay）+ 1 个转角（Corner）的中近景打样视图，支持细化全楼前单变量对照验收。

### 外围低耦合工具与实证资料（不污染引擎与极简 Skill 基线）
- [ ] **Blender Cycles 建筑摄影桥接脚本（`scripts/render_cycles.py`）**：基于 `src/export_glb.rs` 已导出的 `magFilter/minFilter = 9728`（最近邻锐边）与独立 Opaque / Translucent / Emissive PBR 材质，提供约 200 行无头 Blender Python 脚本（锁定 `Closest` 采样、`filter_width=0.9`、双层玻璃透射/反射内透与日光/暮色双预设），支撑商业级 2560px+ 封面出图，同时不给 Rust 引擎增加额外外部依赖。
- [ ] **自家实证建筑画面观察与反例卡片**：独立存放于 `docs/` 或 `skills/_shared/`（不塞入 3.24 KB 的 `skills/ouranix_minimal/SKILL.md`，保持极简对照基线纯净），从 `suite_v1` 20 题与实测建造中沉淀 20–30 条带实测数据与反例的远中近视距、留白与游线观察卡片。

---

## 社区开放贡献目录（长期开放，无需会 Rust 也能参与）

以下 5 个贡献入口与视频归档已建立对应说明、模板与 CI 存在性守卫，欢迎社区直接提 PR：

| 贡献方向 | 目录 / 索引 | 需要提交什么 | 门槛 |
| --- | --- | --- | --- |
| **建筑案例展示** | [`showcase/`](showcase/README.md) | 1 张实拍图（推荐外链或压缩版）+ 委托原文 + 明确署名与授权 | 零代码 |
| **最小 Bug 复现** | [`repro/`](repro/README.md) | 最小局部结构切片（`< 200 KB`）/ `.recipe.json` + 模组链接与 SHA-256（禁传 `.jar` 与大图）+ 期望 vs 实际行为 | 零代码（极高价值） |
| **外部盲测题库** | [`tasks/`](tasks/README.md) | 1 份真实委托 + 8–12 条 `verify.py` 二值谓词 JSON（防过拟合死门槛） | 地图作者/建筑师友好 |
| **建筑风格 Skill** | [`skills/`](skills/README.md) | 一种建筑风格的方法论纯文本 `SKILL.md` + 至少 1 组自证跑通的示例/截图或 `verify.py` 记录 | 最低门槛纯文本 |
| **外部第三方复跑** | [`bench/reports/`](bench/reports/README.md) | 在自己机器/模型上独立跑 20 题或 1M 性能基准的原始报告（欢迎掉分数据） | 运行一条 Python 命令 |
| **审计 → 修复视频归档** | [`docs/VIDEOS.md`](docs/VIDEOS.md) | 2–3 分钟真实排障/修复视频链接 + 版本/Commit + 可复现产物路径 | 创作者/玩家友好 |

---

## 明确不做与暂缓边界（Intentional Non-Goals & Deferred Structural Work）

以下五项为**有意为之的架构与产品边界**，请勿作为 Bug 或重构任务提交 PR：

1. **本地默认无鉴权（不改）**：`ouranix serve` 默认仅绑定 `127.0.0.1` 并强制校验精确回环 `Host` 与同源 `Origin`（防 DNS Rebinding / CSRF），本地桌面免密体验是设计目标，已在 [`docs/SECURITY.md`](docs/SECURITY.md) 明确声明。
2. **`op_id` 幂等账本保持纯内存态（不改）**：[`src/mcp/mutation.rs`](src/mcp/mutation.rs) 明确声明 `MutationLedger` 非跨重启持久化 WAL；进程重启后由调用方读取最新 `revision` 并带 `expected_revision` 重试，无需引入复杂本地事务日志。
3. **Rust 侧 3 处 NBT 编解码（结构性暂不动）& Python 校验器永不合并**：
   - Rust 内部几处轻量 NBT 读写实现属于维护成本而非功能缺陷，推迟到下次存储格式重大升级时再统一，避免无收益的大重构引入回归；
   - [`bench/verify.py`](bench/verify.py) 的纯 Python 独立 NBT 解码器是**刻意与 Rust 引擎物理隔离的独立裁判（Oracle）**，**永远不要**将其替换为调用 Ouranix 内部解码或与引擎合并。
4. **不做游戏内实时 Mod MCP / 原生基岩版 `.mcstructure` 直出及外延周边工具（不改）**：
   - 游戏内实时联机施工归属 `SmartBuilder` 等客户端 Mod 赛道，Ouranix 专注离线可审计、可回滚、可批量写回的建筑体素引擎，避免与 Minecraft 客户端版本及 Mod 加载器强绑定；
   - 基岩版结构可通过 Chunker 等通用工具由 `.litematic` / `.schem` / `.mca` 转换，不另行维护原生 `.mcstructure` 直出；同时明确不做 YSM 建模、Mod 编写、光影与皮肤制作工具。
5. **不再继续拆上层 Workspace Crate（永远不拆）**：
   - 3 个无环叶 Crate（`crates/ouranix-core`、`crates/ouranix-io`、`crates/ouranix-mcp`）已完成抽离，且全仓单文件已全部压到 `< 100 KB`；
   - 渲染层（`src/raycast/`、`src/mesher/`、`src/gpu/`、`src/studio_render/`）、服务层（`src/server/`、`src/tcp_weak/`）与 CLI 入口（`src/main.rs`）紧密共享 `World`、`Palette`、`ModRegistry` 等核心内存结构，强行继续拆成 `ouranix-render` / `ouranix-server` / `ouranix-cli` 只会制造人为 trait 胶水与跨 crate 维护摩擦，收益为负，永久保留在根 Crate 内部以模块目录治理。
