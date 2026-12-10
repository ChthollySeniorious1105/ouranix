# Ouranix 智能体与人类偏好评测报告（Agent & Preference Eval）

- **冻结题库**：`examples\tasks\suite_v1`（共 `20` 题，覆盖 `9` 类建筑风格）
- **口径说明**：L0/L1 为独立导出品二值合同门禁（仅证明结构合法与功能达标，不等于审美优劣）；审美与设计判断力仅通过 L3 真实人类选择（`decision_choices.jsonl`）与盲评胜率衡量。

## 1. 多 Agent 任务交付矩阵（L0 物理门禁 / L1 冻结验收 / L2 成本）

- **矩阵覆盖状态**：完整覆盖 ｜ **校验器版本**：`ouranix-independent-verifier/1.2 (python-stdlib-only)`
- **⚠ 跨栈对比提示**：This is a product-configuration comparison (recommended stack per model tier), not a bare-model benchmark. For model capability, refer to external leaderboards. 各 Arm 使用了不同的接口/Profile/Skill 包，本表对比的是 **`Model + Interface + Skill Stack`** 组合交付结果，**并非控制变量的纯模型对比**。

| Agent | 接口 / Profile / 技能栈 | 模式 | 覆盖 | L0 通过 (95% CI) | L1 谓词完成度 | L0+L1 全满 / 纯 L1 全满 | 中位 Token | 中位工具调用 | 中位耗时(s) | 遥测口径 |
| --- | --- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | --- |
| `DeepSeek Flash` | `pure_tcp_weak_14` / `weak` / ouranix_weak | `one_shot` | 20/20 | 20/20 (100.0%, 84-100%) | 99.5% (223/224) | 19 / 19 | 未埋点 | 32.0 (估) | 1177.0 (估) | `tokens=uninstrumented, tool_calls=script_regex_estimated, wall_sec=file_mtime_estimated` |
| `Gemini 4 Neon Xhigh` | `mcp_http_progressive_15_51` / `flagship_progressive` / ouranix_architect_complex, ouranix_architect_survival, ouranix_style_* (per-category) | `one_shot` | 20/20 | 19/20 (95.0%, 76-99%) | 98.6% (221/224) | 16 / 17 | 未埋点 | 56.0 | 1043.76 | `tokens=uninstrumented, tool_calls=audit_jsonl_measured, wall_sec=workflow_stopwatch_measured` |

## 2. 真实人类偏好与审计分歧分析（`decision_choices.jsonl`）

> **当前状态：PENDING（0 条真实人类选择记录）** — 启用 Studio 决策托盘或聊天选择后，传入 `--choices decision_choices.jsonl` 自动统计人机分歧、各变异轴偏好与审计分数校准度。

## 3. 盲评成对偏好胜率（Pairwise Blind Eval）

> **当前状态：PENDING（0 组盲评记录）** — 传入 `--pairwise <votes.jsonl>` 后自动计算各 Agent / 模式间的 Wilson 95% 置信区间胜率与 Bradley-Terry 强度分。

