# Frozen 20-Task Architectural Benchmark Suite (`suite_v1`)

This directory contains **20 frozen architectural task rubrics** (`T01`–`T20`, 224 binary geometric/structural predicates across 9 architectural categories and 3 difficulty levels) evaluated by the zero-dependency independent verifier [`bench/verify.py`](../../../bench/verify.py) and aggregated with real human preference telemetry (`decision_choices.jsonl`) by [`bench/eval_agents.py`](../../../bench/eval_agents.py).

## Important Scope & Anti-Bias Notice

1. **Contract floor, not aesthetic ranking**: L0 physical gates and L1 task predicates verify structural legality (no floating clusters, no unsupported gravity blocks, no roof holes, zero sealed unreachable rooms) and functional/architectural contract completion. They intentionally **do not** score beauty or architectural taste — real human preference is measured separately via `decision_choices.jsonl` and blind pairwise comparisons in `bench/eval_agents.py`.
2. **Author-written suite vs External Third-Party Holdout**: Because `suite_v1` is authored inside this repository, independent evaluators should never have to trust our tasks alone. Any third party can author their own private/holdout task JSON files using the same `ouranix.task_rubric.v1` schema (18 documented geometric predicates in `bench/verify.py`) and run:

```bash
python bench/eval_agents.py --suite /path/to/external_holdout --runs /path/to/runs.json --choices /path/to/decision_choices.jsonl
```

without modifying a single line of Ouranix or `bench/verify.py`.

## Quick Validation

```bash
python bench/eval_agents.py --suite examples/tasks/suite_v1 --validate-only
python bench/test_eval_agents.py -v
```
