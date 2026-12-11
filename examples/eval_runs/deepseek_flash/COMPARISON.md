# DeepSeek Flash vs Gemini 4 Neon Xhigh: `suite_v1` Cross-Stack Comparison (20 Tasks)

> **Method & Scope Disclosure (Non-Controlled, Author Rubric-Blind Runs)**
> - **Not a third-party blind evaluation**: Both arms were run by the author on the author's frozen `examples/tasks/suite_v1` (20 tasks, 224 binary predicates). Each builder agent saw only the neutral task `prompt` (**rubric-blind**, zero predicate leakage), not third-party holdout tasks.
> - **Product-configuration comparison, NOT a bare-model benchmark**: **This is a product-configuration comparison (recommended stack per model tier), not a bare-model benchmark. For model capability, refer to external leaderboards.** `DeepSeek Flash` ran via **Pure-TCP (`:7961`) + `ouranix_weak` (14 tools)**, whereas `Gemini 4 Neon Xhigh` ran via **MCP HTTP progressive (`15/51` tools) + `ouranix_architect_survival` / `ouranix_architect_complex` / per-category `ouranix_style_*` skills**. This table compares **`Model + Interface + Skill Stack`** together.
> - **Reproducible contract floor ≠ aesthetic verdict (seed-batch sample caveat)**: Structural gates (L0/L1) are nearly tied, whereas an initial **seed / internal-beta batch** of L3 blind human pairwise votes (`102` votes across `20/20` tasks from **`6` unique browsers / `7` unique IP hashes**) chose `Gemini 4 Neon Xhigh` over `DeepSeek Flash` **`100 : 2`** (`2.0%` for DeepSeek, Wilson 95% CI `[0.5%, 6.9%]`, Bradley-Terry `1329.8` vs `670.2 Elo`). Treat this as an initial small-rater signal rather than a large-scale external benchmark (`n_raters = 6` is still 1–2 orders of magnitude below a broad public study). Studio `decision_choices.jsonl` telemetry and third-party L0/L1 reruns remain `PENDING`.
> - **Single source of truth**: All `v1.2` figures below are strictly reconciled with [`examples/eval_runs/combined_report.json`](../combined_report.json) (`python bench/eval_agents.py --suite examples/tasks/suite_v1 --runs examples/eval_runs/combined_suite_v1_manifest.json`).

## Reconciled Metrics (`bench/verify.py v1.2` · with `v1.1` Historical Reference)

| Metric | DeepSeek Flash (`Pure-TCP + ouranix_weak`) | Gemini 4 Neon Xhigh (`MCP 15/51 + survival/style skills`) | Provenance / Notes |
| --- | ---: | ---: | --- |
| Eval protocol | `rubric_blind_author_run` | `rubric_blind_author_run` | Agent never saw L1 rubric; author-run on frozen `suite_v1` |
| Interface / Profile | `pure_tcp_weak_14` / `weak` | `mcp_http_progressive_15_51` / `flagship_progressive` | **Different stacks** (`apples_to_apples_stack = false`) |
| Coverage | `20/20` | `20/20` | Full matrix |
| **L0 physical pass (`v1.2`)** | **20/20 (100.0%, CI 84–100%)** | 19/20 (95.0%, CI 76–99%) | Neon T01 has 1 real 2-block floating `copper_lantern` |
| **L1 predicates (`v1.2`)** | **223/224 (99.5% macro)** | 221/224 (98.6% macro) | Independent binary contract predicates (post-P0 calibration) |
| **L0+L1 full-pass / Pure L1 full-pass (`v1.2`)** | **19 / 19** | 16 / 17 | Reconciled directly from `cells[]` (Neon T01: L1 12/12, L0 FAIL; 40/40 L0 engine agreement) |
| *Historical L0 (`v1.1` pre-fix)* | *19/20 (95.0%)* | *16/20 (80.0%)* | *Before hillside/plinth/arcade/river-under-bridge `v1.2` fix* |
| *Historical L1 predicates (`v1.1` pre-fix)* | *189/224 (84.0%)* | *190/224 (84.8%)* | *Preserved for auditability* |
| *Historical L0+L1 / Pure L1 full-pass (`v1.1`)* | *5 / 5* | *5 / 7* | *Corrects earlier summary mismatch (`5` was L0+L1, `7` was pure L1)* |
| Total non-air blocks | 1,269,966 | **1,351,535** | Decoded independently from `.litematic` |
| Median non-air blocks | 56,331 | **61,671.5** | Per-task median |
| Builds `< 25k` blocks | 7 | **1** | Scale consistency across 20 tasks |
| Tokens (`in` / `out`) | `uninstrumented` | `uninstrumented` | Per-task tokens not recorded (`0` in manifest means uninstrumented) |
| Total 20-task cost | `~5 CNY (peak)` | `~1% Ultra 20x weekly quota` | Aggregate 20-task billing / subscription quota observed by author |
| Median `tool_calls` | `32.0` *(estimated)* | `56.0` *(measured)* | DS: regex count of `c.<method>(` in scripts; Neon: `audit.jsonl` |
| Median `wall_sec` | `1,177.0 s` *(estimated)* | `1,043.76 s` *(measured)* | DS: directory file `mtime` span; Neon: workflow stopwatch |
| L3 Blind Pairwise Human Votes (seed batch, `n=102`, `20/20` tasks) | `2/102` (`2.0%`, CI `0.5–6.9%`, `670.2 Elo`) | **`100/102`** (**`98.0%`**, CI `93.1–99.5%`, **`1329.8 Elo`**) | **Small-rater seed batch**: only `6` unique browsers / `7` IP hashes (`2026-12-11`); not yet a large-scale public study |
| L3 Studio `decision_choices.jsonl` | `PENDING` | `PENDING` | Zero fabricated choices |

## Reading

- **On binary contract compliance (`verify.py v1.2`)**: The `DeepSeek Flash + Pure-TCP + ouranix_weak` stack leads with `20/20` L0, `223/224` L1 predicates, and `19/19` L0+L1 full-pass tasks; `Gemini 4 Neon Xhigh + MCP 15/51 + survival/style skills` achieves `19/20` L0, `221/224` L1 predicates, and `16/17` (L0+L1 / pure L1) full-pass tasks, with `40/40` L0 agreement between Rust `ouranix audit` and Python `bench/verify.py`.
- **On scale consistency**: Neon produces fewer small scenes (`1` build `< 25k` blocks vs DeepSeek's `7`) and higher median block count (`61.7k` vs `56.3k`).
- **On cost telemetry**: Treat cost numbers as **incomplete/non-comparable** until tokens are instrumented and both arms use identical stopwatch + server `audit.jsonl` instrumentation.
- **On aesthetics**: Despite virtually identical structural contract pass rates (`20/20` L0 / `99.5%` L1 vs `19/20` L0 / `98.6%` L1), humans preferred the stronger-model stack **`100 : 2`** in blind pairwise comparison (`670.2` vs `1329.8` Bradley-Terry Elo, Wilson 95% CI `[0.5%, 6.9%]` for DeepSeek). In short: **structural gaps can be leveled by engineering, aesthetic gaps cannot.** Wider public blind voting and Studio `decision_choices.jsonl` telemetry remain ongoing.

Visual evidence:
- `comparison-selected.png`: 6 paired tasks, DeepSeek left / Neon right
- `contact-sheet.png`: all 20 DeepSeek renders
- Unified report: [`examples/eval_runs/combined_report.md`](../combined_report.md)
- Neon package: [`examples/eval_runs/gemini_4_neon_xhigh/`](../gemini_4_neon_xhigh/README.md)
