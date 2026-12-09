# DeepSeek Flash vs Gemini 4 Neon Xhigh — suite_v1 (same 20 tasks)

| Metric | DeepSeek Flash | Gemini 4 Neon Xhigh |
|---|---:|---:|
| Coverage | 20/20 | 20/20 |
| L0 physical pass | **19/20 (95.0%)** | 16/20 (80.0%) |
| L1 predicates | 189/224 (84.0%) | **190/224 (84.6%)** |
| L1 full-pass tasks | **5/20** | 2/20 |
| Engine audit PASS | **19/20** | 17/20 |
| Total blocks | 1,269,983 | **1,351,535** |
| Median blocks | 56,331 | **61,672** |
| Builds < 25k blocks | 7 | **1** |
| Median tool calls (estimated for DS) | 32 | 56 |
| Median wall sec | 1,177 | **1,043.76** |
| Self-recovery rate | 0.25 | **0.75** |

## Reading

- **On the contract, DeepSeek is slightly ahead**: L1 189 vs 190 predicates (a 1-predicate gap), but 5 full-pass tasks vs 2; L0 19/20 vs 16/20.
- **On visual/scale consistency, Neon wins**: Neon has only one build under 25k blocks; DeepSeek has seven (9.6k–24.5k). DeepSeek's best runs (T02 141k, T03 160k, T07 140k, T08 128k) are competitive, but its median scene is smaller and more variable.
- **DeepSeek is more "contract-first"**: fewer tool calls, smaller builds, higher L0; it often stops as soon as L1 passes. Neon spends more calls and produces fuller scenes, but also has more FIXABLE engine audits.
- **Neither result is an aesthetic verdict**: L3 human preference remains PENDING for both.

Visual evidence in this package:
- `comparison-selected.png` — 6 paired tasks, DeepSeek left / Neon right
- `contact-sheet.png` — all 20 DeepSeek cards

Neon reference package: `examples/eval_runs/gemini_4_neon_xhigh`.
