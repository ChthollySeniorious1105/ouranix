# Ouranix 评测体系与独立校验报告（Agent Preference & Artifact Benchmark）

> **合同下限 ≠ 审美质量。** 独立校验器 [`bench/verify.py`](bench/verify.py) 的 **L0 硬物理门禁**、**L1 冻结验收谓词** 以及引擎自带的 `audit_craft` 结构缺陷预算只证明“物理合法、无阻断缺陷、委托要素齐全”（必要条件），**不回答“这个建筑好不好看”**。生产环境默认**关闭**一切启发式打分与 `S/A/B/C/D` 字母评级，审美判断始终交给实时渲染图与人类选择。
>
> **其余四条边界声明**：
> 1. **编译器回归 ≠ 智能体评测**：本报告拆分为 **Track 1（智能体与人机决策评测 · 20 题 × N Agent + `decision_choices.jsonl`）** 与 **Track 2（确定性引擎编译器回归 · 非 Agent 评测）**，不拿脚本跑出的图元覆盖度冒充 LLM 设计判断力。
> 2. **L0/L1 为作者自跑，L3 仍处内测种子样本规模**：本文记录的 20 题 `suite_v1`、`bench/verify.py` 校验及 1M/10M 性能基线均由作者本人执行（`rubric_blind_author_run` / 作者工作站实测），尚无独立第三方复跑；L3 双盲投票站目前采集的 **102 票**来自 **`6` 个独立浏览器 / `7` 个独立 IP Hash**（覆盖 `20/20` 题，见第 1.6 节），属于**初期种子/内测批次**，距离统计意义上充分多样的大规模公测（如 `30–50+` 独立外部评分人）仍差一到两个数量级。`bench/`、`examples/tasks/suite_v1/`、`scripts/verify_web.py` 与 `scripts/blind_eval_web.py` 已通过 [`bench/LICENSE`](bench/LICENSE) 额外授予 **MIT 许可豁免**，欢迎任意第三方评测者或同类工具直接复用、分叉，或传入自有盲测题库目录（`--suite /path/to/external_holdout`）独立复验。
> 3. **净室独立校验 ≠ 自动化真实游戏客户端 E2E**：[`bench/verify.py`](bench/verify.py) 证明的是“独立于 Ouranix 引擎的第三方 NBT/位压缩解码器能够解析产物并通过物理/空间门禁”，**并非**自动化启动 Mojang 官方 Minecraft Java 客户端 + Litematica 模组的端到端加载测试（官方客户端/服务端 JAR 受 Mojang EULA 约束，不纳入开源净室 CI；详见第 3 节本机手动加载步骤）。
> 4. **零伪造数据**：所有尚未完成外部独立复跑与真实人工选择采集的指标均如实标为 `PENDING`，不编造 LLM 跑分或虚拟投票。
> 5. **产品配置对照声明**：**This is a product-configuration comparison (recommended stack per model tier), not a bare-model benchmark. For model capability, refer to external leaderboards.**

---

## Track 1 · 智能体与人机决策评测（核心产品线 · `v1.5.8`）

随着 Ouranix 引入引擎侧多分支采样与双端决策协议（`ouranix_design_choice` + Studio 决策托盘），核心评测问题从“编译器能不能拼出方块”转向：
- 不同 Agent 在 **20 道跨风格建筑题** 上能否稳定交付合法、可达、满足约束的 `.litematic` 产物（**L0 / L1**）？
- 真实 Token 消耗、工具调用次数、耗时、决策轮次与人工返修成本是多少（**L2**）？
- 引入人机分支决策（`design_choice`）对比单次直出（`one_shot`）时，**真实人类究竟选了谁**？人类在各个建筑设计轴上更偏好哪种视觉形态（**L3**）？

### 1.1 冻结 20 题建筑题库与外部盲测协议

- **仓库内置冻结题库**：[`examples/tasks/suite_v1/`](examples/tasks/suite_v1/)（索引见 [`index.json`](examples/tasks/suite_v1/index.json)）
  - 共 **20 题**（`T01_canal_station` 至 `T20_fortified_gatehouse`），覆盖 **9 类建筑题材**（滨水市政、东亚古建、欧陆中世纪、军事要塞、现代极简、蒸汽工业、丝路拜占庭、奇幻有机、赛博科幻）与 **3 档难度**（3 Easy / 9 Medium / 8 Hard），共计 **224 条二值几何/空间谓词**。
  - 每题 `prompt` 保持中性委托口吻（零内部工具名泄漏），并附 `recommended_decision_axes`（建议通过 `ouranix_design_choice` 触发分支对比的关键设计轴）。
- **外部第三方盲测题库（解决“作者自写谓词”局限）**：
  - 第三方评测者可按相同 `ouranix.task_rubric.v1` Schema（支持 [`bench/verify.py`](bench/verify.py) 内置全部 18 种通用几何/拓扑谓词）编写私有/外部题库，直接通过 `--suite <external_dir>` 运行。

### 1.2 把 `decision_choices.jsonl` 接入评测记录（Schema v2）

每次用户在 Ouranix Studio 3D 决策托盘或对话端选定 `ouranix_design_choice` 分支时，引擎会把无图脱敏的偏好记录追加写入 `<data_dir>/decision_choices.jsonl`（同时提供只读接口 `GET /api/decisions/choices` 与 `?format=jsonl` 导出）：

- 记录 `schema_version: 2`、`latency_ms`、可选归因标签（`task_id` / `agent_id` / `model` / `round`）、`chosen_variant_id`、`chosen_blocking_count`、`chosen_advisory_count`、`reason`（人工理由），以及**所有候选项的紧凑快照 `options[]`**（含 `axis`、`axis_value`、`note` 和结构缺陷计数，不含 base64 缩略图，也不附加隐藏推荐标记，由人和渲染图直接比较）。
- 每 1 次含 `N` 个候选的人类点击，自动生成 `N - 1` 条精确成对偏好样本 `(chosen > rejected_i)`，由零外部依赖脚本 [`bench/eval_agents.py`](bench/eval_agents.py) 直接输出：
  1. **防挑樱桃矩阵覆盖检查**：明确汇报 `completed_cells / (20 × K Agent)`，未跑满矩阵时明确标注部分覆盖。
  2. **按设计轴与 Agent 的人类选择分布与理由汇总**（兼容旧版日志中的审计分歧统计）。
  3. **盲评成对胜率与 Bradley-Terry 估分**：支持 `--pairwise <votes.jsonl>` 对比多 Agent 及 `design_choice` vs `one_shot` 胜率（Wilson 95% CI + Bradley-Terry 中心 1000 标尺）。
  4. **脱敏成对数据集导出**：`--export-pairs <out.jsonl>` 输出 `ouranix.preference_pair.v1` JSONL，供外部偏好建模或回归分析复用。

### 1.3 一键验证与运行命令

```bash
# 1. 验证独立校验器（含红队对抗测试）与 20 题多 Agent 偏好评测引擎
python bench/test_verify.py -v
python bench/test_eval_agents.py -v
python bench/eval_agents.py --suite examples/tasks/suite_v1 --validate-only

# 2. 接入真实 20 题 x N Agent 导出产物与 decision_choices.jsonl 生成报告并导出偏好对
python bench/eval_agents.py \
    --suite examples/tasks/suite_v1 \
    --runs examples/eval_runs/manifest.example.json \
    --choices /path/to/decision_choices.jsonl \
    --export-pairs /tmp/preference_pairs.jsonl \
    --out-md /tmp/agent_eval_report.md \
    --out-json /tmp/agent_eval_report.json
```

### 1.4 当前多 Agent 实测采集状态

| 评测维度 | 当前状态 | 说明 |
| --- | --- | --- |
| 20 题冻结题库（`suite_v1`） | ✔ 已冻结（20 题 / 224 谓词） | 含外部盲测目录协议 `--suite <dir>` |
| 偏好采集遥测（`decision_choices.jsonl` v2 + `/api/decisions/choices`） | ✔ 已上线并通过 CI E2E | 自动提取 `(chosen > rejected)` 成对样本 |
| 作者自跑·零谓词泄露（`rubric_blind_author_run`，2 Arm × 20 题） | ✔ 已采集（`40/40` 完整覆盖） | 已收录 `DeepSeek Flash` 与 `Gemini 4 Neon Xhigh` 两套产物与合并对账报告 [`combined_report.md`](examples/eval_runs/combined_report.md)（**跨栈对照，非第三方盲测**） |
| 第三方外部盲测题库（`--suite <external_holdout>`）与 L3 人类盲选 | **L3 种子内测批 102 票（`6` 浏览器 / `20/20` 题）· 外部复跑 `PENDING`** | 已部署 20 题双盲投票站 [`scripts/blind_eval_web.py`](scripts/blind_eval_web.py)（端口 `7862`）与 40 张统一无水印白天盲评图（`renders_blind/`）；种子内测批（6 独立浏览器 / 7 独立 IP Hash）结果：`DeepSeek Flash 2 : 100 Gemini 4 Neon Xhigh`（`2.0%`，CI `[0.5%, 6.9%]`，Elo `670.2` vs `1329.8`）；**样本独立评分人数仍为内测级**，大规模外部公测与外部第三方 L0/L1 复跑仍待收集 |

### 1.5 双 Arm × 20 题零谓词泄露自跑对账记录（Ouranix `v1.6.1` · 跨栈对照）

> **四项透明边界声明**：
> 1. **“零谓词泄露自跑” ≠ “第三方盲测”**：以下两套结果均属于 **`rubric_blind_author_run`**（建造 Agent 仅接收中性委托 `prompt`、不看 L1 谓词与 `verify.py`，但题库、技能包与运行环境均由作者提供），**只证明「合同可复现」，不证明「审美优劣」或「独立第三方盲测」**。
> 2. **产品配置对照，非裸模型评测（This is a product-configuration comparison (recommended stack per model tier), not a bare-model benchmark. For model capability, refer to external leaderboards.）**：`DeepSeek Flash` 跑在 **Pure-TCP (`:7961`) + `weak` Profile + `ouranix_weak`（14 工具）**，`Gemini 4 Neon Xhigh` 跑在 **MCP HTTP progressive（`15/51` 工具）+ `ouranix_architect_survival` / `ouranix_architect_complex` / 按题材 `ouranix_style_*` 技能**。下表比较的是各档位模型搭配推荐栈的 **`Model + Interface + Skill Stack`** 组合交付表现（`combined_report.json` 中已显式标记 `apples_to_apples_stack: false`）。
> 3. **成本与遥测口径（如实标注）**：单题级 `tokens_in/out` 未埋点（manifest 中 `0` 表示 `uninstrumented`）；表内「成本」栏为 20 题整批实际账单/订阅额度口径汇总——`DeepSeek Flash` 20 题合计 `~5 元（峰）`，`Gemini 4 Neon Xhigh` 20 题合计消耗 `Ultra 20x 周额度 ~1%`。工具调用与耗时口径：`DeepSeek Flash` 的 `tool_calls` 由构建脚本内 `c.<method>(` 计数**估算**、`wall_sec` 由目录文件 `mtime` **推算**；`Gemini 4 Neon Xhigh` 的 `tool_calls` 由服务端 `audit.jsonl` **实测**、`wall_sec` 由工作流秒表**实测**。
> 4. **自动对账**：`bench/eval_agents.py` 已拆分 **`l0_and_l1_full_pass_count`**（严格 L0+L1 双满）与 **`l1_all_passed_count` / `l1_full_pass_count`**（纯 L1 满格），并在汇总时校验与 `cells[]` 逐格一致，避免文档与 JSON 统计不一致。

```bash
# 一键复验仓库内双 Arm（DeepSeek Flash + Gemini 4 Neon Xhigh）全部 40 份 .litematic 产物并生成对账报告
python bench/eval_agents.py \
    --suite examples/tasks/suite_v1 \
    --runs examples/eval_runs/combined_suite_v1_manifest.json
```

| Agent（`one_shot`） | 接口 / Profile / 技能栈 | 校验器 | 覆盖 | L0 物理通过 (95% CI) | L1 谓词完成度 | L0+L1 全满 / 纯 L1 全满 | 中位方块数 (`<25k` 题数) | 成本 | 中位工具调用 | 中位耗时(s) | L3 人类盲选（`n=102`） |
| --- | --- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| **`DeepSeek Flash`** | `pure_tcp_weak_14` / `weak` / `ouranix_weak` | **`v1.2`** | 20/20 | **20/20** (`100.0%`, `84–100%`) | **99.5%** (`223/224`) | **19 / 19** | `56,331` (`7`) | 合计 ~5 元（峰） | `32.0` *(脚本估算)* | `1177.0` *(mtime 推算)* | `2/102` (`2.0%`, CI `0.5–6.9%`, `670.2 Elo`) |
| **`Gemini 4 Neon Xhigh`** | `mcp_http_progressive_15_51` / `flagship_progressive` / `survival + complex + style_*` | **`v1.2`** | 20/20 | 19/20 (`95.0%`, `76–99%`) | 98.6% (`221/224`) | 16 / 17 | **`61,671.5`** (**`1`**) | 合计 Ultra 20x 周额度 ~1% | `56.0` *(audit.jsonl 实测)* | `1043.76` *(秒表实测)* | **`100/102`** (**`98.0%`**, CI `93.1–99.5%`, **`1329.8 Elo`**) |
| *DeepSeek Flash（历史对照）* | *同上* | *`v1.1`* | *20/20* | *19/20 (`95.0%`)* | *84.0% (`189/224`)* | *5 / 5* | *`56,331` (`7`)* | *合计 ~5 元（峰）* | *`32.0` (估)* | *`1177.0` (估)* | *同上（同一批产物，`2/102`）* |
| *Gemini 4 Neon Xhigh（历史对照）* | *同上* | *`v1.1`* | *20/20* | *16/20 (`80.0%`)* | *84.8% (`190/224`)* | *5 / 7* | *`61,671.5` (`1`)* | *合计 Ultra 20x 周额度 ~1%* | *`56.0` (实测)* | *`1043.76` (实测)* | *同上（同一批产物，`100/102`）* |

- **原始产物与自动生成报告**：
  - 合并对账：[`combined_suite_v1_manifest.json`](examples/eval_runs/combined_suite_v1_manifest.json) ｜ [`combined_report.md`](examples/eval_runs/combined_report.md) ｜ [`combined_report.json`](examples/eval_runs/combined_report.json)
  - DeepSeek Flash 包：[`README.md`](examples/eval_runs/deepseek_flash/README.md) ｜ [`COMPARISON.md`](examples/eval_runs/deepseek_flash/COMPARISON.md) ｜ [`report.md`](examples/eval_runs/deepseek_flash/report.md) ｜ [`contact-sheet.png`](examples/eval_runs/deepseek_flash/contact-sheet.png)
  - Gemini 4 Neon Xhigh 包：[`README.md`](examples/eval_runs/gemini_4_neon_xhigh/README.md) ｜ [`report.md`](examples/eval_runs/gemini_4_neon_xhigh/report.md) ｜ [`manifest.json`](examples/eval_runs/gemini_4_neon_xhigh/manifest.json)
  - 历史 Weak Profile 归档夹具（仅评测用）：[`bench/fixtures/weak_profile/`](bench/fixtures/weak_profile/README.md)（公共 `?profile=weak` 已下线返回 `410 Gone`，Pure-TCP `:7861` 传输保留）

### 1.6 L3 人类双盲实测结果（种子内测批 102 票）与 20 题投票站

#### 实时盲评统计快照（`2026-12-11` · 种子内测批 · Wilson 95% CI + Bradley-Terry）

- **样本规模与去重**：累计有效盲评 **`102` 票** ｜ 独立浏览器：**`6`** ｜ 独立 IP Hash：**`7`** ｜ 已覆盖题目：**`20 / 20`**
- **Bradley-Terry 评分**（中心 `1000` 标尺）：`Gemini 4 Neon Xhigh`: **`1329.8 Elo`** ｜ `DeepSeek Flash`: **`670.2 Elo`**

| 对阵双方 | 胜负票数 | 左侧模型胜率 | Wilson 95% CI |
| --- | :---: | :---: | :---: |
| `DeepSeek Flash` vs `Gemini 4 Neon Xhigh` | **`2 : 100`** (`102`) | `2.0%` | `[0.5%, 6.9%]` |

> **初步观察**：在结构门禁几乎持平甚至弱模型略占优的前提下（`DeepSeek Flash` L0 `20/20`、L1 `99.5%`；`Gemini 4 Neon Xhigh` L0 `19/20`、L1 `98.6%`），该批次人类盲选以 **`2 : 100`** 偏向强模型——即结构差异可以被工程抹平，审美差异不能。
>
> **样本局限性与利益相关声明（请勿当成大规模公测终论）**：
> 1. **内测种子样本规模**：`102` 票仅来自 **`6` 个独立浏览器 / `7` 个独立 IP Hash**（人均完成约 17 题），反映的是首批小范围种子评审的一致倾向，**不能等同于大规模外部公测**；独立评分人规模仍需扩充 1–2 个数量级（并随后续批次归档脱敏 `votes.jsonl` 供任何人复算）。
> 2. **作者自跑与非裸模型口径**：被评 40 份产物仍为作者自跑（`rubric_blind_author_run`），且比较的是各档位推荐产品配置栈而非裸模型榜单。
> 3. **校验器独立性边界与官方哈希识别**：`bench/verify.py`、题库 `suite_v1` 与 `scripts/blind_eval_web.py` 均位于本仓内（由同一作者维护），只能作为“与 Rust 主引擎代码隔离的交叉校验器”；为方便社区外部独立使用或分叉建独立评测基准，上述评测组件均已附带 **MIT 许可豁免**（[`bench/LICENSE`](bench/LICENSE) / [`LICENSE-EXCEPTIONS.md`](LICENSE-EXCEPTIONS.md)）。**只有 hash 匹配的版本才叫 Ouranix Cross-Checker**——每个发布版本的官方 SHA-256 与正/反测试向量（`known-good` / `known-bad`）均固定记录于 [`bench/SHA256SUMS.txt`](bench/SHA256SUMS.txt)、[`bench/CROSS_CHECKER_SHA256.json`](bench/CROSS_CHECKER_SHA256.json) 与 [`bench/vectors/`](bench/vectors/README.md)（运行 `python bench/checksums.py --verify` 一键验真）；盲评脚本哈希锚点固定于 [`bench/reports/BLIND_EVAL_CHECKLIST.md`](bench/reports/BLIND_EVAL_CHECKLIST.md)。

#### 一键部署 20 题 L3 人类双盲投票站

仓库内置零外部依赖、可单文件独立部署的 20 题双盲投票服务 [`scripts/blind_eval_web.py`](scripts/blind_eval_web.py)（附一键启动器 [`scripts/start_blind_eval_7862.bat`](scripts/start_blind_eval_7862.bat) / [`scripts/start_blind_eval_7862.sh`](scripts/start_blind_eval_7862.sh)）：

```bash
# 一键部署到 7862 端口（避免与默认 Pure-TCP 7861 冲突，亦可传 --port 指定任意端口）
python scripts/blind_eval_web.py --host 0.0.0.0 --port 7862
```

- **真双盲与统一无水印渲染（WebP + 可复现清单）**：两套 Arm 全部 40 份 `.litematic` 已使用完全一致的 `ouranix render --view front_right --quality vanilla --time-of-day day --width 960 --height 600 --no-gpu` 渲染并压缩为统一无水印白天 WebP 盲评图（`examples/eval_runs/*/renders_blind/T01..T20.webp`，共 ~2.2 MB），同目录附带 [`renders_blind/manifest.json`](examples/eval_runs/deepseek_flash/renders_blind/manifest.json) 记录每题产物 SHA-256、Arm 哈希、渲染命令、引擎版本与 WebP 编码参数以便第三方复现；网页 DOM、API 与图片 URL 均使用随机一次性令牌（`/api/img/<token>`），零模型名/文件名泄露。
- **防刷票与隐私保护**：
  - **一浏览器一票**：服务端签发 `HttpOnly` 随机 `voter_id` Cookie，同一浏览器对同一题重复提交返回 `409 ALREADY_VOTED`；
  - **IP Hash 限额**：对来源 IP 加服务启动盐做 SHA-256 截断哈希（不落盘明文 IP），单 IP 投票轮数上限可由 `--max-ballots-per-ip` 配置（默认 `3`，超限返回 `429 IP_BALLOT_LIMIT`；反代部署可显式加 `--trust-proxy`）；
  - **滑动窗口限流**：每 IP 每分钟请求与投票速率双重滑动窗口限流（超限返回 `429 RATE_LIMITED` + `Retry-After`）。
- **直接对接 `bench/eval_agents.py --pairwise`**：网页内置实时 Wilson 95% 置信区间 + Bradley-Terry 排行榜（支持中英切换），点击导出 `/api/export/votes.jsonl` 即可获得已剔除 IP Hash 的标准盲评 JSONL，直接喂给 `python bench/eval_agents.py --suite examples/tasks/suite_v1 --runs examples/eval_runs/combined_suite_v1_manifest.json --pairwise votes.jsonl`。

<details>
<summary>展开查看 <code>Gemini 4 Neon Xhigh</code> 20 题逐题实测明细、产物下载与实拍图链接（<code>T01</code>–<code>T20</code> · <code>verify.py v1.2</code>）</summary>

| 题号 | L0 物理 | L1 谓词 | 室内列数 | 非空气方块 | 工具调用 / 修复轮 | 耗时(s) | 未过谓词 | 产物与实拍 |
| --- | :---: | :---: | :---: | :---: | :---: | :---: | --- | --- |
| `T01_canal_station` | FAIL | **12/12** | 338 | 83,076 | 49 / 3 | 1005.3 | 无（L0 真实缺陷：1 簇 2 格浮空 `copper_lantern`） | [`.litematic`](examples/eval_runs/gemini_4_neon_xhigh/T01_canal_station.litematic) · [实拍](examples/eval_runs/gemini_4_neon_xhigh/renders/T01_canal_station.png) |
| `T02_jiangnan_teahouse` | **PASS** | **12/12** | 153 | 26,965 | 62 / 1 | 1221.2 | 无 | [`.litematic`](examples/eval_runs/gemini_4_neon_xhigh/T02_jiangnan_teahouse.litematic) · [实拍](examples/eval_runs/gemini_4_neon_xhigh/renders/T02_jiangnan_teahouse.png) |
| `T03_gothic_chapel` | **PASS** | 11/12 | 405 | 80,265 | 62 / 5 | 1131.2 | `R12_symmetry` | [`.litematic`](examples/eval_runs/gemini_4_neon_xhigh/T03_gothic_chapel.litematic) · [实拍](examples/eval_runs/gemini_4_neon_xhigh/renders/T03_gothic_chapel.png) |
| `T04_mountain_watchtower` | **PASS** | **10/10** | 71 | 27,539 | 60 / 2 | 849.4 | 无 | [`.litematic`](examples/eval_runs/gemini_4_neon_xhigh/T04_mountain_watchtower.litematic) · [实拍](examples/eval_runs/gemini_4_neon_xhigh/renders/T04_mountain_watchtower.png) |
| `T05_kyoto_machiya` | **PASS** | **11/11** | 169 | 25,212 | 53 / 1 | 772.5 | 无 | [`.litematic`](examples/eval_runs/gemini_4_neon_xhigh/T05_kyoto_machiya.litematic) · [实拍](examples/eval_runs/gemini_4_neon_xhigh/renders/T05_kyoto_machiya.png) |
| `T06_medieval_smithy_inn` | **PASS** | 10/11 | 147 | 23,935 | 52 / 1 | 1018.4 | `R04_coherent_palette` (`0.5109 < 0.55`) | [`.litematic`](examples/eval_runs/gemini_4_neon_xhigh/T06_medieval_smithy_inn.litematic) · [实拍](examples/eval_runs/gemini_4_neon_xhigh/renders/T06_medieval_smithy_inn.png) |
| `T07_modern_courtyard_villa` | **PASS** | **12/12** | 369 | 152,084 | 58 / 4 | 737.7 | 无 | [`.litematic`](examples/eval_runs/gemini_4_neon_xhigh/T07_modern_courtyard_villa.litematic) · [实拍](examples/eval_runs/gemini_4_neon_xhigh/renders/T07_modern_courtyard_villa.png) |
| `T08_steampunk_boiler_hall` | **PASS** | **11/11** | 333 | 33,347 | 119 / 2 | 2314.9 | 无 | [`.litematic`](examples/eval_runs/gemini_4_neon_xhigh/T08_steampunk_boiler_hall.litematic) · [实拍](examples/eval_runs/gemini_4_neon_xhigh/renders/T08_steampunk_boiler_hall.png) |
| `T09_desert_caravanserai` | **PASS** | **12/12** | 575 | 91,744 | 69 / 1 | 1718.6 | 无 | [`.litematic`](examples/eval_runs/gemini_4_neon_xhigh/T09_desert_caravanserai.litematic) · [实拍](examples/eval_runs/gemini_4_neon_xhigh/renders/T09_desert_caravanserai.png) |
| `T10_coastal_lighthouse_pier` | **PASS** | **12/12** | 157 | 93,641 | 52 / 1 | 974.1 | 无 | [`.litematic`](examples/eval_runs/gemini_4_neon_xhigh/T10_coastal_lighthouse_pier.litematic) · [实拍](examples/eval_runs/gemini_4_neon_xhigh/renders/T10_coastal_lighthouse_pier.png) |
| `T11_bamboo_hermitage` | **PASS** | **10/10** | 152 | 49,494 | 75 / 3 | 1113.5 | 无 | [`.litematic`](examples/eval_runs/gemini_4_neon_xhigh/T11_bamboo_hermitage.litematic) · [实拍](examples/eval_runs/gemini_4_neon_xhigh/renders/T11_bamboo_hermitage.png) |
| `T12_stone_arch_tollbridge` | **PASS** | **11/11** | 79 | 91,440 | 77 / 6 | 1127.7 | 无 | [`.litematic`](examples/eval_runs/gemini_4_neon_xhigh/T12_stone_arch_tollbridge.litematic) · [实拍](examples/eval_runs/gemini_4_neon_xhigh/renders/T12_stone_arch_tollbridge.png) |
| `T13_abbey_cloister_library` | **PASS** | **12/12** | 608 | 94,354 | 47 / 2 | 1169.0 | 无 | [`.litematic`](examples/eval_runs/gemini_4_neon_xhigh/T13_abbey_cloister_library.litematic) · [实拍](examples/eval_runs/gemini_4_neon_xhigh/renders/T13_abbey_cloister_library.png) |
| `T14_nordic_mead_hall` | **PASS** | **10/10** | 439 | 62,468 | 66 / 7 | 1076.8 | 无 | [`.litematic`](examples/eval_runs/gemini_4_neon_xhigh/T14_nordic_mead_hall.litematic) · [实拍](examples/eval_runs/gemini_4_neon_xhigh/renders/T14_nordic_mead_hall.png) |
| `T15_hillside_terraced_winery` | **PASS** | **11/11** | 331 | 143,526 | 48 / 2 | 850.1 | 无 | [`.litematic`](examples/eval_runs/gemini_4_neon_xhigh/T15_hillside_terraced_winery.litematic) · [实拍](examples/eval_runs/gemini_4_neon_xhigh/renders/T15_hillside_terraced_winery.png) |
| `T16_cyberpunk_monorail_stop` | **PASS** | **10/10** | 296 | 41,267 | 52 / 2 | 651.1 | 无 | [`.litematic`](examples/eval_runs/gemini_4_neon_xhigh/T16_cyberpunk_monorail_stop.litematic) · [实拍](examples/eval_runs/gemini_4_neon_xhigh/renders/T16_cyberpunk_monorail_stop.png) |
| `T17_byzantine_bathhouse` | **PASS** | **12/12** | 782 | 60,875 | 54 / 5 | 925.7 | 无 | [`.litematic`](examples/eval_runs/gemini_4_neon_xhigh/T17_byzantine_bathhouse.litematic) · [实拍](examples/eval_runs/gemini_4_neon_xhigh/renders/T17_byzantine_bathhouse.png) |
| `T18_alchemist_observatory` | **PASS** | **11/11** | 223 | 68,051 | 47 / 2 | 1069.1 | 无 | [`.litematic`](examples/eval_runs/gemini_4_neon_xhigh/T18_alchemist_observatory.litematic) · [实拍](examples/eval_runs/gemini_4_neon_xhigh/renders/T18_alchemist_observatory.png) |
| `T19_covered_market_arcade` | **PASS** | 9/10 | 865 | 54,916 | 52 / 5 | 813.5 | `R10_symmetry` | [`.litematic`](examples/eval_runs/gemini_4_neon_xhigh/T19_covered_market_arcade.litematic) · [实拍](examples/eval_runs/gemini_4_neon_xhigh/renders/T19_covered_market_arcade.png) |
| `T20_fortified_gatehouse` | **PASS** | **12/12** | 155 | 47,336 | 58 / 2 | 1155.3 | 无 | [`.litematic`](examples/eval_runs/gemini_4_neon_xhigh/T20_fortified_gatehouse.litematic) · [实拍](examples/eval_runs/gemini_4_neon_xhigh/renders/T20_fortified_gatehouse.png) |

</details>

> **校验器 `v1.1 → v1.2`（含 `v1.6.7` P0 校准，保持防刷分下限 + 17/17 回归测试）**：两轮 20 题审计先后定位并修复了校验器几何盲区与 Rust/Python L0 口径分歧，已全部写入 [`bench/verify.py`](bench/verify.py) 和 [`bench/test_verify.py`](bench/test_verify.py)（17/17 通过）：
> 1. **按列局部地面 + 室内空腔分离**：坡地、山巅、台地与高台基建筑不再把地面下方山体/台基误判为 `wall_cols`，L0-4 与 `multi_floor_vertical_reach` 的 3D BFS 改从全地形真实露天地面起跳（同时严检坡上无门封死房仍判 `L0 FAIL`）。
> 2. **双层门洞桥接 + 四柱开放廊亭兜底**：标准门窗（`≤ 4` 格）与外立面宽拱门（`5–8` 格）准确闭合，开放式多柱集市大厅/凉亭通过 1 格内缩檐口 + `≥ 4` 承重柱识别（单杆伞/薄挑檐仍拒收；封死玻璃盒仍判 `L0 FAIL`）。
> 3. **室内高家具屋顶判洞校准 & 桥下河道豁免**：室内叠放箱/缸/书架若上方存在实心屋面不再误报 `roof_open_holes`（真掏空屋顶仍报警）；石拱桥面正下方的深水河道不再被误判为陆地 `sealed_rooms`；补齐 MC `1.21.11` 铜灯笼（`*_lantern`）与 `iron_chain`。
> 4. **两段式 `material_family()` 与塔冠连通分量校准（`v1.6.7` P0）**：先剥离形态后缀（`_stairs`/`_slab`/`_wall`/`_fence`/`_door`/`_trapdoor` 等）再剥离材质后缀（`_bricks`/`_brick`/`_tiles`/`_tile`/`_planks` 并统一复数），修复 `stone_bricks` 与 `stone_brick_stairs`、`bricks` 与 `brick_stairs` 互相判裂；`vertical_tower_landmark` 改为冠层 26-连通分量逐塔校验，修复双塔城门（`T20`）与烟囱+远端避雷针（`T08`）被全局包围盒误杀，同时保持大平顶拒收。
> 5. **Rust `craft_eval` 与 Python `verify.py` L0 全量对齐（`40/40` 一致）**：收紧悬空挂灯不可借下方书架/家具斜向豁免（双方共同检出 `T01` 真实悬空 `copper_lantern`+半砖），修正 Rust 坡地 `ground_y` 分位与大厅内高台道具/露天门廊出口判定，双 Arm 共 `40/40` 单元达成 `engine_audit_agreement: true`。
> 6. **回归校验**：红队 `garbage.litematic` 仍判定 `L0 FAIL`，Track 2 三组基线（`3/12` / `8/12` / `12/12`）保持一致，`T01` 的 2 格真实浮空 `copper_lantern` 仍如实判定 `L0 FAIL`。

---

## Track 2 · 确定性引擎编译器回归基线（非 Agent 评测）

> **明确限定**：本节由确定性 Python 脚本 [`scripts/generate_comparison_examples.py`](scripts/generate_comparison_examples.py) 驱动（**不含 LLM 推理波动**），用于验证 Ouranix 编译器的**图元覆盖度、L0 物理门禁、`ouranix audit --json` 一致性、3 格式无损导出与 `.recipe.json` 确定性回放**，不代表 AI Agent 的设计判断力。

### 2.1 红队对抗复盘与 `bench/verify.py` 加固（反 Goodhart 回归）

外部红队实验曾用 30 行脚本构造一份 `1,189` 格对抗样本（`garbage.litematic`：底层 `21×17` 封死平顶、屋顶加盖 `7×7` 开门木屋、地面铺 120 张地毯、外墙随机 24 种材质彩虹噪点、角落立 2×2 光杆柱贴 24 块楼梯），成功在初版校验器拿到 `L0 PASS` 与 `12/12`，直接暴露出两个真实实现漏洞与四项过浅计数谓词：

1. **`detect_ground_y` 被平屋顶欺骗**：旧版取下半区最大密度的最高层，把 `y=6` 平屋顶误判为地面，漏掉整个被封死的底层。**已修复**：要求地面层同时覆盖总 XZ 面积 `≥ 35%`（排除空心墙）且下方直接支撑率 `≥ 55%`（排除架空平屋顶）。
2. **L0 `interior_reachable` 仅查总可达格数 > 0**：屋顶小木屋的可达格数掩盖了底层 `21×17` 整层封死。**已修复**：改为对每个 `≥ 12` 列的封闭有顶房间逐个检查可达性，任一封闭房不可达即判 `sealed_rooms ≥ 1` 并 **L0 FAIL**。
3. **地毯混入结构细节率（`R04`）与外置家具计分（`R09`）**：**已修复**：`is_non_cube_arch_block` 剔除地毯/床/旗帜/按钮等软装并要求位于 `y ≥ ground_y + 2` 建筑立面/屋顶高度；`R09` 默认剔除地毯且要求家具位于屋顶遮蔽室内且 `sealed_rooms == 0`。
4. **彩虹噪点（`R05`）、光杆贴楼梯（`R03`）与 2×2 光杆柱（`R12`）**：**已修复**：`R05` 新增水平材质族相邻相干性 `≥ 0.55`；`R03` 要求至少 3 个宽跨度（`≥ 6` 格宽且 `≥ 6` 块）屋顶标高层；`R12` 要求塔冠最小跨度 `≥ 3` 且含 `≥ 4` 块结构/窗/照明构件。

上述对抗用例已永久写入 [`bench/test_verify.py`](bench/test_verify.py)（`test_adversarial_garbage_build_cannot_game_l0_or_l1`），实测复验结果：同一份 `garbage.litematic` 现在判定为 **`L0 FAIL`（`ground_y=0`，浮空 19 / 漏顶 5 / `sealed_rooms=2`）与 `L1 5/12`**。

### 2.2 同题三向编译对照（`canal_station.json` · Ouranix `v1.5.8`）

| 项目 | 记录值 |
| --- | --- |
| **引擎版本** | Ouranix `v1.5.8`（`--release` 原生 Rust 二进制） |
| **目标 MC 版本** | Minecraft Java Edition `1.21.11`（`DataVersion 4671`） |
| **贴图模式** | 净室程序化兜底图集（`OURANIX_NO_AUTO_MC_JAR=1`，零 Mojang 版权贴图） |
| **独立校验器** | [`bench/verify.py`](bench/verify.py) `1.1`（纯 Python stdlib，零 Ouranix 调用） |
| **原始指标文件** | [`examples/comparison_metrics.json`](examples/comparison_metrics.json)（`ouranix.benchmark_metrics.v2`） |

```bash
# 零编译直接复验仓库内 3 份 Litematica v7 导出产物
python bench/verify.py examples/canal_station_baseline.litematic --task examples/tasks/canal_station.json
python bench/verify.py examples/canal_station_weak.litematic     --task examples/tasks/canal_station.json
python bench/verify.py examples/canal_station_complex.litematic  --task examples/tasks/canal_station.json --strict
```

| 维度 | 1. 裸拼对照组（Baseline） | 2. 弱模型引导（Weak · 14 工具 / Pure-TCP） | 3. 完整多部件工作流（Complex） |
| --- | --- | --- | --- |
| **外立面实拍** | ![Baseline Exterior](docs/images/compare_baseline_ext.png) | ![Weak Exterior](docs/images/compare_weak_ext.png) | ![Complex Exterior](docs/images/compare_complex_ext.png) |
| **同标高 `Y = 68` 剖切** | ![Baseline Cutaway](docs/images/compare_baseline_cut.png) | ![Weak Cutaway](docs/images/compare_weak_cut.png) | ![Complex Cutaway](docs/images/compare_complex_cut.png) |
| **3 格式二进制校验（`.litematic` / `.schem` / `.mca`）** | ✔ 全部有效 · 16 区块 · 方块数 1:1 一致 | ✔ 全部有效 · 16 区块 · 方块数 1:1 一致 | ✔ 全部有效 · 16 区块 · 方块数 1:1 一致 |
| **L0 硬物理门禁（独立解码）** | ✔ PASS（浮空 `0` / 重力 `0` / 漏顶 `0` / 封死房 `0` / 可达 `221` 格） | ✔ PASS（浮空 `0` / 重力 `0` / 漏顶 `0` / 封死房 `0` / 可达 `165` 格） | ✔ PASS（浮空 `0` / 重力 `0` / 漏顶 `0` / 封死房 `0` / 可达 `93` 格） |
| **独立校验 vs `ouranix audit --json` 对拍** | ✔ 一致（`0` 项分歧） | ✔ 一致（`0` 项分歧） | ✔ 一致（`0` 项分歧） |
| **L1 冻结任务合同（`canal_station.json`）** | **`3 / 12`** | **`8 / 12`** | **`12 / 12`** |
| **L1 未满足项** | 缺少多层高度、坡屋顶、结构细节、多材质、照明、室内非地毯家具、运河、拱桥、钟楼（9 项） | 缺少室内非地毯家具、运河水体、跨河拱桥、钟楼地标（4 项） | 无（全部 12 项通过） |
| **L2 构建耗时（Release）** | `57.4 ms` | `322.4 ms` | `414.3 ms` |
| **L2 导出耗时（`.litematic` / `.schem` / `.mca`）** | `21.7` / `27.3` / `40.9 ms` | `21.3` / `57.1` / `8.4 ms` | `60.1` / `56.8` / `27.3 ms` |
| **L2 规模（非空气方块 / 状态数 / 立面结构细节占比）** | `5,939` / `4` / `0.00%` | `14,793` / `36` / `15.50%` | `32,969` / `133` / `17.34%` |
| **产物直接下载** | [`.litematic`](examples/canal_station_baseline.litematic) · [`.ouranix`](examples/canal_station_baseline.ouranix) | [`.litematic`](examples/canal_station_weak.litematic) · [`.ouranix`](examples/canal_station_weak.ouranix) | [`.litematic`](examples/canal_station_complex.litematic) · [`.ouranix`](examples/canal_station_complex.ouranix) |

### 2.3 确定性配方回放与多线程并行确定性验证（`.recipe.json` · `RAYON_NUM_THREADS=1` vs `16`）

对 [`examples/jiangnan_pavilion.recipe.json`](examples/jiangnan_pavilion.recipe.json) 离线回放并导出 `.litematic` / `.schem`，同时纳入自动化集成测试 [`tests/determinism_parallel.rs`](tests/determinism_parallel.rs)（强制以 `RAYON_NUM_THREADS=1` 与 `RAYON_NUM_THREADS=16` 各启动独立进程回放同一配方，校验 `voxel_sha256` 与导出再导入后的体素 SHA-256 完全逐位一致）：

| 检查项 | 实测结果 |
| --- | --- |
| 单机复现命令 | `ouranix replay examples/jiangnan_pavilion.recipe.json --audit --export litematic --json` |
| 多线程确定性集成测试 | `OURANIX_NO_AUTO_MC_JAR=1 cargo test --locked --test determinism_parallel`（`RAYON_NUM_THREADS=1` vs `16` 同配方 `voxel_sha256` 与 `.litematic`/`.schem` 导出重读 SHA-256 100% 相同） |
| 两次回放体素完全一致（`deterministic`） | ✔ `true`（`18,131` 非空气方块 / `93` 独立方块状态） |
| 独立 L0 物理门禁（`bench/verify.py`） | ✔ `PASS` |
| 回放耗时（第 1 次 / 第 2 次） | `703.4 ms` / `723.8 ms` |

---

## Track 3 · 大世界性能基准（1M / 10M 方块）、GPU vs CPU 兜底与三版本兼容（`v1.6.0`）

> **渲染与 GPU 职责边界透明声明**：Ouranix 的实时 3D 视口是内嵌 **Three.js WebGL2**（并非全 `wgpu` 渲染引擎）；`wgpu`（Vulkan / DX12 / Metal）**仅负责 4 条离线/计算管线：离线光线追踪相机（`vanilla` / `cinematic`）、俯视卫星小地图（`/api/minimap.png`）、宏观高度图地形生成（`sculpt_terrain`）与水力侵蚀（`erode_terrain`）**。而**体素块写入与参数化图元、区块网格化（OCH2/OLOD）、结构审计与 NBT / `.litematic` / `.schem` / `.mca` / `.ouranix` 编解码全部在多核原生 Rust CPU（Rayon）上完成**，无独显环境加 `--no-gpu` 即可获得 100% 完整功能与相近体素吞吐。
>
> **硬件与 CI 边界提示**：下表 1M / 10M 数据来自 **32 核 / 128 GB RAM / RTX 5090** 高配工作站的手动实测（原始数据见 [`examples/large_world_benchmark.json`](examples/large_world_benchmark.json)），且 **10M 基准不进入常规 CI**（按发版/月度周期手动复跑）。**普通笔记本或低核心数机器不要直接套用下表毫秒级耗时**，可按 3.1 复现命令在本机实测。

### 3.1 硬件、版本与复现命令

| 项目 | 实测环境 |
| --- | --- |
| **引擎 / 契约版本** | Ouranix `v1.6.0`（`--release` 原生 Rust 二进制，`contract_version = 1.6.0`） |
| **操作系统与 CPU** | Windows 11 (AMD64) · Intel 32 逻辑核心 · `127.6 GB` RAM |
| **显卡后端** | NVIDIA GeForce RTX 5090（Vulkan `DiscreteGpu`）vs `--no-gpu`（`CPU Rayon Fallback`） |
| **原始 JSON 数据** | [`examples/large_world_benchmark.json`](examples/large_world_benchmark.json) |
| **一键复现命令** | `python scripts/bench_large_world.py --bin target/release/ouranix.exe --scales 1m,10m --out examples/large_world_benchmark.json` |

### 3.2 1M 与 10M 方块世界性能与内存表

| 指标 | 1M 世界（`256×256` · `1,050,255` 非空气方块 · `256` 区块） | 10M 世界（`512×512` · `10,225,295` 非空气方块 · `1,024` 区块） |
| --- | :---: | :---: |
| **世界构建耗时**（分层地层 + 住宅主体 + `resolve_world`） | `208.80 ms` | `915.40 ms` |
| **`.ouranix` 保存耗时 / 文件体积** | `27.27 ms` / `0.03 MB` | `63.39 ms` / `0.28 MB` |
| **冷启动 `.ouranix` 加载耗时**（全新进程） | `18.16 ms` | `96.58 ms` |
| **单次 65,536 格增量编辑 / Undo 耗时** | `11.02 ms` / `9.51 ms` | `22.63 ms` / `39.11 ms` |
| **65K 编辑 Undo RAM 增量** | `+1.16 MB` | `+1.57 MB` |
| **结构审计耗时**（建筑区 `audit_craft` / `128×64×128` 统计） | `677.35 ms`（`PASS`） / `29.33 ms` | `626.90 ms`（`PASS`） / `22.44 ms` |
| **多格式导出耗时**（`.litematic` / `.schem` / `.mca`） | `372.33` / `363.19` / `40.54 ms` | `5,967.36` / `6,893.45` / `370.52 ms` |
| **进程峰值 RSS**（构建+导出全流程 / 纯冷加载） | `352.52 MB` / `248.76 MB` | `490.98 MB` / `302.25 MB` |

### 3.3 GPU 加速 vs `--no-gpu` CPU Rayon 兜底实测对照

| 工作负载（相同 `256×256` 岭脊地形 + 住宅场景） | GPU 模式（RTX 5090 Vulkan） | `--no-gpu` CPU Rayon 兜底（32 线程） | 说明 |
| --- | :---: | :---: | --- |
| `erode_terrain`（80,000 水滴水力侵蚀） | **`60.72 ms`** | `170.63 ms` | GPU 加速 **`2.81×`**（实测 `erosion_dispatches_gpu=1`） |
| `capture_camera`（`1280×720` `vanilla` 原版验色） | **`43.32 ms`** | `46.58 ms` | 两者均 < 50 ms；GPU `vram_world_mb=7.77 MB` |
| `capture_camera`（`1280×720` `cinematic` 首帧 / 热帧） | `142.87 ms` / `125.87 ms` | `74.79 ms` / `78.81 ms` | 单帧低分辨率场景含读回与 PNG 编码，CPU 多核兜底已极快；GPU 在 4K/SSAA/多帧轨道渲染中优势显著 |
| `sculpt_terrain`（`256×256` 高度图地形生成） | `164.45 ms` | `157.64 ms` | 耗时主要由 CPU 体素区块写回主导 |
| `/api/minimap.png`（卫星俯视小地图） | `31.43 ms` | `22.44 ms` | 完整可用，PNG 输出一致 |

### 3.4 三版本导出兼容性实测（`1.20.1` / `1.21.11` / `26.3`）

对含现代方块（`pale_oak_planks` / `tuff_bricks` / `copper_bulb` / `iron_chain`）的同一建筑分别导出目标版本 `.litematic` 并由 `bench/verify.py` 独立二进制解码验签：

| 目标 MC 版本 | Litematica 格式版本 | DataVersion | 导出耗时 | 非空气方块数 | 独立格式校验 | 独立 L0 物理门禁 |
| :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `1.20.1` | `v6` | `3465` | `24.33 ms` | `5,047` | ✔ VALID | ✔ PASS |
| `1.21.11` | `v7` | `4671` | `9.63 ms` | `5,047` | ✔ VALID | ✔ PASS |
| `26.3` | `v7` | `5023` | `16.07 ms` | `5,047` | ✔ VALID | ✔ PASS |

### 3.5 独立 Verify 网页服务与可分享 SVG 徽章

除命令行 `bench/verify.py --badge-svg <out.svg> --html-report <out.html>` 外，仓库提供零引擎耦合的独立校验网页服务 [`scripts/verify_web.py`](scripts/verify_web.py)：

```bash
# 独立进程运行（不导入 Ouranix 主引擎，严格隔离上传体积/zip-bomb/NBT 深度/超时，SVG 徽章强制 sandbox CSP）
python scripts/verify_web.py --host 127.0.0.1 --port 7870 --ttl-seconds 3600
```

- 上传的 `.litematic` / `.schem` 在独立子进程校验结束后**立即删除原始字节**，仅保留带 TTL 自动过期（支持 `DELETE /report/<id>` 手动立即清除）的脱敏报告与 XSS 转义 SVG 徽章（`Content-Type: image/svg+xml` + `Content-Security-Policy: default-src 'none'; sandbox`）。

---

## 3. 本机完整复跑与可选原版服务端加载验证

```bash
# 1. 编译发布版二进制
cargo build --release --locked --bin ouranix

# 2. 完整重生成 3 组 .ouranix + .litematic、6 张对照图、三格式独立校验与 comparison_metrics.json
OURANIX_NO_AUTO_MC_JAR=1 python scripts/generate_comparison_examples.py --bin target/release/ouranix

# 3. 单独对任意导出工程执行引擎无头审计，并用 bench/verify.py 交叉对拍
./target/release/ouranix audit examples/canal_station_complex.litematic --json > /tmp/eng_audit.json
python bench/verify.py examples/canal_station_complex.litematic \
    --task examples/tasks/canal_station.json \
    --compare-engine /tmp/eng_audit.json --strict
```

**手动客户端 / 服务端端到端加载说明（CI 不含真实游戏客户端 E2E）：**

受 Mojang EULA 与净室开源 CI 限制，本仓库**没有**在 GitHub Actions 中拉起真实 Minecraft Java 客户端 + Litematica 模组做自动加载测试；`bench/verify.py` 只独立验证导出文件符合格式规范并通过物理/空间检查。如需亲自验证游戏本体读取：
- **原版 / Paper 服务端加载 `.mca`**：将 `ouranix export examples/canal_station_complex.ouranix --format world` 导出的世界目录解压为 `world/`，在包含 `eula.txt`（`eula=true`）与自备 `server.jar` 的临时目录运行 `java -Xmx2G -jar server.jar --nogui`，确认 60 秒内输出 `Done (...)! For help, type "help"` 且日志无 `Chunk loading error` / `Malformed NBT` 后输入 `stop` 退出。
- **Minecraft 客户端 + Litematica 加载 `.litematic`**：将导出的 `.litematic` 放入 `.minecraft/schematics/`，在对应目标 MC 版本（如 `1.21.11` / `1.20.1`）客户端中打开 Litematica `Load Schematics` 确认渲染与材料表无报错。

---

## 附录：离线结构回归基线与生产默认关闭策略

- **生产默认无分无评级**：MCP / Pure-TCP / Studio 的 `audit_craft` 与作品卡默认**只返回 `PASS / FIXABLE / FAIL` 与客观缺陷预算**（例如 `结构：0 项阻断 / 2 项建议`），移除了 `S/A/B/C/D` 字母评级、`craft_score` 以及 `<55` 分数门控，也不在 MCP 工具 Schema 中暴露 `include_score` 开关，防止 Agent 自行打开刷分。
- **离线回归基线 `structural_score`（仅 CLI / `bench/` 可开）**：仅当显式传入 CLI 参数 `ouranix audit <file> --json --benchmark-score` 或设置环境变量 `OURANIX_BENCHMARK_SCORING=1` 时，引擎才额外输出内部回归数值 `structural_score`。它只用来检查**本次改动有没有让结构指标退化**，不评判作品美丑（例如偏置钟楼组合体会因 `rhythm_symmetry` 轴读数偏低，详见 [`docs/RFC_RHYTHM_SYMMETRY.md`](docs/RFC_RHYTHM_SYMMETRY.md)）。

| 组别 | 生产 `audit_craft` 判定 | 阻断缺陷（`blocking_defects`） |
| --- | :---: | --- |
| Baseline | `FAIL` | `FLAT_MONOLITHIC_WALL`, `MONOTONE_WALL_NO_WEATHERING` |
| Weak | `PASS` | 无（0 项阻断） |
| Complex | `PASS` | 无（0 项阻断） |

完整原始机器数据见 [`examples/comparison_metrics.json`](examples/comparison_metrics.json)。
