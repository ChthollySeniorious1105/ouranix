# E2E Demos & "Audit → Fix" Video Archive (`docs/VIDEOS.md`)

> 本索引归档 Ouranix 的端到端实操录屏、离线渲染展示，以及聚焦 **「体检发现缺陷 → 定向修复 → 复验通过」** 闭环的短片，便于用户、测试者与贡献者按版本、Commit SHA 与对应 `.recipe.json` / `.litematic` 产物回溯复核。

---

## 1. 已发布实操与展示视频（Published Index）

| 日期 / 版本 | Commit | 主题 | 视频链接 | 关联可复现产物 / 验证命令 | 实拍与排障要点 |
| --- | --- | --- | --- | --- | --- |
| `v1.5.x` | `main` | **源码架构与实操全流程录屏**（Source Code & Live Walkthrough） | [Bilibili · BV19ckyzBEWT](https://www.bilibili.com/video/BV19ckyzBEWT/) | `ouranix serve` + MCP `progressive` / Pure-TCP `:7861` | 引擎启动、Studio 实时视口、MCP 工具调用与导出闭环演示 |
| `v1.5.x` | `main` | **离线渲染与建筑合集**（Render Showcase） | [Bilibili · BV1pnkhzEEj2](https://www.bilibili.com/video/BV1pnkhzEEj2/) | [`examples/canal_station_complex.litematic`](../examples/canal_station_complex.litematic) (`python bench/verify.py examples/canal_station_complex.litematic --task examples/tasks/canal_station.json --strict`) | Vanilla / Cinematic 双着色器对照、多风格建筑体积与细部表现 |

---

## 2. 「审计 → 修复 → 复验」专题任务视频规划与归档槽位（Audit-to-Fix Series）

以下专题每期控制在 **2–3 分钟**，完整演示真实失败案例、独立校验器输出、定向修复命令与修复后复验结果（欢迎社区创作者认领并提 PR 填入链接与对应产物）：

| 编号 | 专题主题 | 核心缺陷码 / 场景 | 复现与验证链路 | 状态 / 链接 |
| --- | --- | --- | --- | --- |
| `AF-01` | **屋顶漏了 24 个针孔，3 步修好** | `ENCLOSURE_LEAKS` / `roof_pinholes` | `ouranix_inspect_region(mode="audit_craft")` → `ouranix_resolve_world(auto_seal_roof=true)` → `ouranix_fix(defect_code="ENCLOSURE_LEAKS")` → `bench/verify.py` | 规划中（欢迎 PR 认领） |
| `AF-02` | **这栋房子为什么走不进去？** | `UNREACHABLE_SEALED_INTERIOR` | `audit_craft` 定位 `sealed_room_bounds` → `ouranix_fix(defect_code="UNREACHABLE_SEALED_INTERIOR")` 寻面开 2×3 门洞与外踏步 → BFS 连通性复验 | 规划中（欢迎 PR 认领） |
| `AF-03` | **用 Create 模组方块做墙，如何避免悬空与渲染错位** | `FLOATING_BLOCKS` + `render_block_states` | `ouranix_import_mod` → `render_block_states` 预检方块态 → Copycat 子体素材质烘焙 → `ouranix_fix` 清理浮空簇 → `.litematic` / `.mca` 无损复验 | 规划中（欢迎 PR 认领） |
| `AF-04` | **同一个 Prompt，弱模型 vs 强模型差在哪** | `suite_v1` 同题双盲对照 | `examples/tasks/suite_v1/` + `bench/eval_agents.py`（DeepSeek Pure-TCP Weak vs 强推理模型，拆解 L0 物理门禁与 L1 合同通过项差异） | 规划中（欢迎 PR 认领） |
| `AF-05` | **原地写回已有 Minecraft 存档（`.mca`）的安全护栏** | `session.lock` + 跨版本防误写 + `.bak` 回滚 | `ouranix_export_world(patch_world_dir=...)` 实测 `session.lock` 拦截、跨版本拒绝与 `.mca.bak` 原子备份 | 规划中（欢迎 PR 认领） |

---

## 3. 如何向本索引提交视频（Submission Guide）

1. 在上方表格新增一行（或认领 `AF-01`–`AF-05` 填入链接），注明：
   - **Ouranix 版本与 Commit SHA**（运行 `ouranix --version` 或 `git rev-parse --short HEAD` 获取）；
   - **可公开播放的视频链接**（Bilibili / YouTube）；
   - **可复现输入/产物**：关联 [`showcase/`](../showcase/README.md) 目录路径，或附 `.recipe.json` / `.litematic` 及 `python bench/verify.py ...` 复验命令。
2. **禁止**将 `.mp4` / `.mov` 等大视频二进制文件直接提交进 Git 仓库。
