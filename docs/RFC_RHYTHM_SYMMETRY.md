# RFC: `rhythm_symmetry` Fairness for Multi-Building Clusters & Rotated Massing

- **Status**: Opt-In Implemented (`intent.cluster` / `intent.rotation` + `dominant_facade_symmetry` diagnostic); Default Weights Unchanged
- **Scope**: `src/craft_eval/geometry.rs`, `src/craft_eval/intent.rs`, `examples/comparison_metrics.json`

## 1. Problem Statement

`evaluate_rhythm_symmetry()` evaluates bilateral voxel and column reflection symmetry across the **entire architectural bounding box**. For symmetrical single-volume buildings, this accurately rewards disciplined column bays and load paths. However, for intentional **asymmetric multi-building compounds** (e.g. a main hall paired with an offset east clocktower, canal, and west annex) or **multi-angle rotated complexes**, global bounding-box mirroring treats intentional secondary massing as asymmetry defects:

| Example | Default `column_symmetry` | `dominant_facade_symmetry` | Default `rhythm_symmetry` | Default Total |
| :--- | ---: | ---: | ---: | :--- |
| `canal_station_baseline.ouranix` (2 parts, bare box) | `0.995` | `1.000` | `0.847` | `28 / D` (`27.88`) |
| `canal_station_weak.ouranix` (5 parts, single hall) | `0.504` | `1.000` | `0.729` | `86 / S` (`85.57`) |
| `canal_station_complex.ouranix` (22 parts, compound) | `0.077` | `0.653` | `0.435` | `73 / B` (`72.96`) |

Because `canal_station_complex` places a clocktower on the east side and a lower annex on the west, global `column_symmetry` drops to `0.077` even though its primary wall facade (`dominant_facade_symmetry = 0.653`), grid discipline, and load paths are structurally sound.

## 2. Design Principles

1. **Zero silent historical score drift**: Default weights without `intent` remain bit-for-bit identical so existing benchmarks, regression gates, and historical comparisons stay reproducible.
2. **Transparent diagnostic telemetry**: Every `audit_craft` report now exposes `geometry_audit.dominant_facade_symmetry` alongside global `column_symmetry`.
3. **Explicit opt-in intent declarations**: `IntentLedger` supports `intent.cluster: true` and `intent.rotation: true` (in addition to `intent.axial_symmetry: false`). When opted in, `rhythm_symmetry` evaluates structural grid discipline (`grid_alignment`), bay spacing (`bay_regularity`), load-path continuity (`load_path_alignment`), and single-plane `dominant_facade_symmetry` instead of global bbox mirror symmetry.
4. **Zero inflation on low-craft boxes**: Opting into `intent.cluster: true` must not reward monotone hollow boxes.

## 3. Measured Comparison Across All Three Reference Examples

Measured directly against `examples/canal_station_{baseline,weak,complex}.ouranix` (also recorded in [`examples/comparison_metrics.json`](../examples/comparison_metrics.json)):

| Example | Default (`rhythm` / Total) | `intent.cluster=true` (`rhythm` / Total) | Delta |
| :--- | :--- | :--- | :--- |
| `baseline` | `0.847` / **`28 / D`** (`27.88`) | `0.820` / **`28 / D`** (`27.63`) | `-0.25` (no free boost) |
| `weak` | `0.729` / **`86 / S`** (`85.57`) | `0.874` / **`88 / S`** (`87.60`) | `+2.03` |
| `complex` | `0.435` / **`73 / B`** (`72.96`) | `0.649` / **`76 / A`** (`75.96`) | **`+3.00` (B → A)** |

## 4. Next Steps (Open for Review)

- **Option A (Current Opt-In)**: Keep global symmetry as default for single-building audits; complex/multi-building prompts & `ouranix_architect_complex` pass `intent: { cluster: true }` (or `rotation: true` for oblique builds).
- **Option B (Auto-Cluster Detection in v2.0)**: Automatically switch to per-component `dominant_facade_symmetry` when `evaluated_buildings_count >= 2` or `oblique_edge_pct >= 0.25`, after validating across a broader multi-style benchmark corpus so zero Goodhart regressions are introduced.
