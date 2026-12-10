# Ouranix 工程设计与架构取舍（Design Notes）

> 本文记录 Ouranix 核心子系统的工程权衡、边界设计和明确不做的事情。模块目录与并发锁序细则见 [`docs/ARCHITECTURE.md`](ARCHITECTURE.md)。

---

## 1. 单二进制原生 Rust + 内嵌零构建前端

### 为什么不拆成 Electron / Node.js + Python 后端？
Minecraft 玩家与服主普遍希望「下载 zip → 双击即开」，任何要求先装 Node.js、Python 虚拟环境或配置 CUDA 的分发方案都会在第一步流失大量用户。

- **单一可执行文件**：`cargo build --release --locked --bin ouranix` 默认启用 `embed-web`（`build.rs`），把 `web/` 下的原生 ES 模块、Three.js 离线供应商脚本与 `/manual` 手册直接打包进二进制，Windows 正式版使用静态 CRT（`+crt-static`），macOS 产出 Apple Silicon + Intel Universal 二进制。
- **GPU 与多核 CPU 双栈**：`wgpu` 计算着色器负责离线光线追踪、水力侵蚀、地形生成与小地图；无独显环境或 `--no-gpu` 模式下自动回退 Rayon 多核 CPU 路径，保证云主机与集显笔记本完整可用。
- **无毒锁与离锁解析**：`AppState` 统一采用 `parking_lot::{RwLock, Mutex}`（避免单次 `catch_unwind` 触发 `std::sync` 锁中毒级联 500），大体积 OVOX / NBT / Mod JAR 上传（上限 256 MiB）在 `tokio::task::spawn_blocking` 中**离锁解压与解析**，仅在最终写入世界时短持 `world.write()`。

---

## 2. 净室合规与运行期本机 `.jar` 提取

### 为什么不在仓库或发布包里附带原版贴图？
Mojang EULA 禁止再分发 Minecraft 客户端美术资产。Ouranix 在法律合规与真实观感之间做了清晰分层：

1. **零版权资产入库**：`scripts/check_docs_sync.py` 在每次 CI 强校验 `assets/atlas.png` 与 `client_jars/` 零追踪、打包脚本零夹带原版贴图。
2. **后台异步原版贴图提取**：首次启动时秒开 Studio，不阻塞监听；若检测到本机正版客户端 `.jar`（或用户同意 EULA 引导拉取），后台线程将其提取并烘焙为完整原版图集与 3D 方块模型缓存。
3. **可读的净室兜底图集 + 无 Panic 降级**：在完全无游戏客户端的离线/CI 环境中，[`src/base_atlas.rs`](../src/base_atlas.rs) 使用程序化低频扰动贴图与无网格接缝水面作为兜底（而非随机高频棋盘噪点）；同时自 `v1.5.4` 起，磁盘 `atlas_meta.json` 损坏或缺失时自动回退到编译期内嵌元数据，避免启动时 panic。

---

## 3. 两档 MCP 披露 + Pure-TCP 脚本传输与空间锚点台账

### 为什么默认 `/mcp` 不再一次性吐出 51 个全量 Schema？
全量 51 个 MCP 工具的 JSON Schema 约 `100 KB`，每次对话都会挤占上下文窗口，且显著提高中小模型选错工具、编造参数名的概率。Ouranix 收敛为两档公共 MCP Profile + 一条脚本/评测专用的 Pure-TCP 传输（旧 `?profile=weak` 公共入口已下线返回 `410 Gone`，原 14 工具 schema 归档至 `bench/fixtures/weak_profile/` 仅供评测）：

1. **`progressive`（默认 `/mcp`，15 个工具：14 核心 + `ouranix_discover_tools`）**：首屏仅暴露 14 个核心高频工具与 `ouranix_discover_tools` 按需发现器（支持按 `(tool, kind|action|preset)` 返回 `<= 2 KB` 扁平子 Schema 和可运行示例）；全部 51 个工具依然可直接调用，强弱模型通用（弱模型配 `skills/ouranix_weak/SKILL.md`）。
2. **`full`（`?profile=full`，legacy/debug only，51 工具全展开）**：仅供旧版 MCP 客户端兼容与 Schema 调试使用（支持 `?domains=...` / `?exclude=...` 按域裁剪）。全部 51 工具均附带 MCP `annotations`、JSON 工具 `outputSchema` / `structuredContent`，顶层保持扁平 `type: "object"`（无顶层 `oneOf` / `$ref` / `allOf`）。契约定义集中在 [`crates/ouranix-mcp/src/registry/mod.rs`](../crates/ouranix-mcp/src/registry/mod.rs)，并在 CI 中与 `src/mcp/manifest.json` 逐字节校验。
3. **Pure-TCP `:7861`（脚本与评测传输层，非 MCP Profile）**：面向脚本化建造、Python 批量循环与基准评测。NDJSON 长连接省去 MCP JSON-RPC 协议和 Schema 开销，同时在引擎侧提供三项几何护栏：
   - **命名部件锚点台账（`part_id`）**：每次落成部件自动记录精确包围盒，后续部件只需传 `"y": "@hall.roof_y"` 或 `"@plinth.top_y"`，减少坐标算错导致的悬空和穿模；
   - **批量管道与事务回滚**：`pipe` 单次往返完成一组关联操作，`txn_mark` / `txn_revert` 支持失败时立即撤回；
   - **截断安全最小契约**：单次回执超过 `8192` 字符触发紧凑截断时，保底保留 `verdict`、`export_allowed`、`audit_scope`、`defect_budget`（`结构：N 项阻断 / M 项建议`）与前 8 条 `blocking_defects`，防止下游脚本解析崩溃。默认不向 MCP / Agent 暴露任何工艺分数或字母评级（离线回归分数 `structural_score` 仅在显式 CLI `--benchmark-score` / `OURANIX_BENCHMARK_SCORING=1` 时启用）。

---

## 4. Fail-Loud 参数契约与幂等自动修复

对 LLM 驱动的 3D 工具来说，**最危险的故障模式是静默忽略编造参数后返回 `ok: true`**（例如模型给 `east_asian_roof` 传了 `w`/`d`，旧版忽略后按默认 `rx=24, rz=18` 造出一顶巨型屋顶盖住整栋建筑）。

- **未知参数显式告警 + 常用别名**：`ouranix_build_structure` 解析后会将未识别字段原样回显在 `ignored_args` 并附 `hint`，同时为高频别名（如 `east_asian_roof` 的 `w`/`d` → `rx`/`rz`、`roof_spire` 的 `h`）提供显式映射。
- **统一写操作信封 `MutationEnvelope`（`op_id` / `dry_run` / `expected_revision` / `agent_id`）**：
  - 同 `(world_id, op_id)` 且参数哈希一致时直接回放缓存回执并标记 `replayed: true`（零重复施工）；参数不一致返回 `OP_ID_CONFLICT`；并发执行中返回 `OP_IN_PROGRESS`；缓存自动剥离 base64 图片避免内存膨胀。
  - 幂等缓存属于**单进程会话内存态**（`GET /api/info` 暴露 `session_epoch_id` 与 `op_id_cache_ephemeral: true`）：守护进程重启后缓存清空，客户端如遇重启需先调用 `ouranix_world_info` 读取最新 `revision` 并携带 `expected_revision` 重试（冲突时返回 `REVISION_CONFLICT` 与当前版本号），切勿假定旧 `op_id` 必然已提交。
  - `dry_run: true` 在 `WorldTx` 工具上于事务内执行后完整回滚并返回 `would_write_blocks`、`bounds`、`materials_delta` 及区域锁冲突检查（不消耗 `op_id`、不写已应用审计/配方）；对外部副作用工具（`export_*` / `import_mod` / 生命周期等）显式返回 `DRY_RUN_UNSUPPORTED`。
- **诚实、幂等的 `ouranix_fix`**：
  - 入口先检查当前审计是否存在目标缺陷码；若建筑已处于 `PASS` 状态，直接返回 `ok: true, actions_applied: []`，不改动已验收几何。
  - 修复 `UNREACHABLE_SEALED_INTERIOR` 时不再盲凿第一面实心墙，而是复用外表面/室内空腔分类寻找真正连通室外与室内的墙面，按 2×3 门洞 + 外侧踏步逐面（南 → 东 → 北 → 西）尝试并每次内部复跑 `audit_craft`；四面皆失败时如实返回 `ok: false, reason: "manual_door_required"` 与候选坐标，直接报错而不伪报成功。

---

## 5. 硬结构门禁与软审美建议的严格分层

建筑「能不能用」与「好不好看」不能混为一谈：

- **阻塞型结构门禁（`blocking: true`）**：`FLOATING_BLOCKS`、`UNSUPPORTED_GRAVITY_BLOCKS`、`ENCLOSURE_LEAKS`、`UNREACHABLE_SEALED_INTERIOR`、`TERRAIN_OCCLUDING_BUILD` 等客观几何/物理错误。未通过时在 Pure-TCP 模式下阻断 `export(check=True)`。
- **可编程几何松绑 + 确定性 Rhai 预算 + `physical_only=true`**：强模型不再受限于 33 种参数化原语，可在 `ouranix_eval_sculpt` 中直接使用对称、贝塞尔管道、旋转体、放样与 SDF 布尔原语自由书写建筑几何（`src/ops_geom/rhai_arch_fns.rs`）；基准/回放支持 `deterministic: true`（`timeout_ms: 0`，纯按确定性 `max_operations` + `max_blocks` 预算执行，并在产物/回执中记录 `timeout_ms` 且将 `TIMEOUT` 与 `FAIL` 分开统计）；同时可在 `audit_craft(physical_only=true)` 下只做物理底线检查、关闭风格代理建议。
- **误杀申诉（Studio 一次性令牌人工多视图复核门禁）**：若阻塞项疑似误杀，模型必须先完成 `>= 2` 张多视角 PNG 渲染（或 `>= 1` 张 `turnaround`/`multiscale`/`ortho` 联图）自审，再调用 `ouranix_inspect_region(mode="appeal_audit", action="request")` 推送至 Studio 决策托盘。**严禁 Agent 自批**：人工在 Studio 点击批准时服务端才会签发绑定 `(decision_id, world.revision)` 的一次性 `approval_token`，`resolve` 必须携带该令牌兑现（仅传 `human_confirmed=true` 对所有阻塞项一律拒绝）。批准的豁免严格绑定 `world.revision`，任何体素改动都会立刻令豁免失效。
- **非阻塞型审美建议（`blocking: false`）**：
  - 全部风格代理指标（`silhouette_tiers`、`footprint_boxiness`、`overhang_and_void_pct`、3 段明度与点缀占比）均为面向弱模型的可选参考默认，不再写死为普适律法；
  - **相对三段明度层级（CIELAB `L*`）**：`solve_palette_harmony` 根据输入锚点明度自动选择 `light_body_dark_structure` 或 `dark_body_light_structure`，给出参考占比（主体 60% / 结构 30% / 点缀上限 8%）；
  - **视觉体检遥测**：`audit_craft` 输出 `value_histogram`、`accent_area_pct`、`local_16x16_materials`，在明度挤在一起、点缀过量或局部 16×16 过碎时发出非阻塞建议（`COMPRESSED_VALUE_RANGE` / `ACCENT_AREA_OVER_BUDGET` / `LOCAL_MATERIAL_NOISE`）；
  - **非对称建筑群公平性**：多建筑群与斜转体量可通过 `intent: { cluster: true }` / `{ rotation: true }` 切换到主立面对称度与柱网荷载评估（详见 [`docs/RFC_RHYTHM_SYMMETRY.md`](RFC_RHYTHM_SYMMETRY.md)）。

---

## 6. 本机优先安全边界与明确的非目标

### 安全边界（详见 [`docs/SECURITY.md`](SECURITY.md)）
- 默认仅绑定 `127.0.0.1`，校验本机 `Host` / `Origin`，拒绝通配 CORS `*`；远程访问必须显式传 `--allow-remote` 并建议启用 `--auth-token`（自动将全部文件导入与原地写回参数收口到工作区根目录）。
- WebUI 强制严格 `script-src 'self' 'sha256-...'` CSP（零 `'unsafe-inline'`、零内联 `on*=` 事件属性），所有前端交互通过 `web/js/ui_bindings.js` 的显式 `actionRegistry` 白名单派发。

### 明确不做的事（Non-Goals）
- **不把 51 个工具拆成几百个单用途碎工具**：保持参数化建造器内聚，靠 `kind` / `action` 强类型子 Schema 注册表和 `ouranix_discover_tools` 按需发现维持工具面稳定。
- **不替每个工具维护重复的手工文档页**：权威定义在 [`src/mcp/manifest.json`](../src/mcp/manifest.json) 和 `ouranix_discover_tools`，配合 [`llms.txt`](../llms.txt) 给 Agent 导航，减少代码与文档失步。
- **不默认启用展示实体、自定义头颅和自绘贴图**：三项能力均默认关闭、按需开启，保证产出可直接用于生存模式和 Litematica 投影。
