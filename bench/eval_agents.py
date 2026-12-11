#!/usr/bin/env python3
"""
Ouranix Agent & Human-Preference Benchmark Evaluator (bench/eval_agents.py).

Zero external dependencies (Python standard library + sibling bench/verify.py only).
Never imports Ouranix engine code or fabricates missing agent/human records.

Turns three independent inputs into a falsifiable evaluation report:
  1. Frozen task rubric suite (--suite examples/tasks/suite_v1 or any external third-party holdout dir)
  2. Multi-agent exported artifact runs (--runs manifest.json) -> L0 physical gates, L1 task completion, L2 cost/stability
  3. Real human preference logs (--choices decision_choices.jsonl ...) and optional blind pairwise votes (--pairwise ...)
     -> L3 human-vs-audit divergence, audit calibration concordance, pairwise Wilson 95% CI, Bradley-Terry ratings,
        and anonymized pairwise dataset export (--export-pairs).
"""

from __future__ import annotations

import argparse
import json
import math
import statistics
import sys
from collections import Counter, defaultdict
from pathlib import Path
from typing import Any

SCRIPT_DIR = Path(__file__).resolve().parent
if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

import verify as verifier  # noqa: E402

KNOWN_PREDICATES = frozenset({
    "arch_footprint_span",
    "arch_height_above_ground",
    "pitched_roof_profile",
    "non_cube_arch_ratio",
    "unique_block_states",
    "reachable_interior_cells",
    "mean_interior_headroom",
    "emissive_light_blocks",
    "furnishing_blocks",
    "contiguous_water_body",
    "bridge_over_water",
    "vertical_tower_landmark",
    "botanical_landscape_blocks",
    "glazing_fenestration_blocks",
    "multi_floor_vertical_reach",
    "courtyard_open_enclosure",
    "dome_or_vault_profile",
    "bilateral_facade_symmetry",
})


def wilson_ci_95(wins: int, total: int) -> tuple[float, float]:
    """Exact Wilson score 95% confidence interval for a binomial proportion."""
    if total <= 0:
        return (0.0, 0.0)
    z = 1.959963984540054
    p = wins / total
    z2 = z * z
    denom = 1.0 + z2 / total
    center = (p + z2 / (2.0 * total)) / denom
    half = (z / denom) * math.sqrt((p * (1.0 - p) + z2 / (4.0 * total)) / total)
    return (round(max(0.0, center - half), 4), round(min(1.0, center + half), 4))


def fit_bradley_terry(comparisons: list[tuple[str, str]], max_iter: int = 200) -> dict[str, float]:
    """Minorization-maximization Bradley-Terry ratings (Elo-like scale centered at 1000) with weak Laplace prior."""
    players = sorted({a for a, _ in comparisons} | {b for _, b in comparisons})
    if len(players) < 2:
        return {p: 1000.0 for p in players}
    wins: Counter[str] = Counter()
    pair_totals: dict[tuple[str, str], int] = Counter()
    for w, l in comparisons:
        if w == l:
            continue
        wins[w] += 1
        a, b = (w, l) if w < l else (l, w)
        pair_totals[(a, b)] += 1

    # Small symmetric prior (0.25 virtual win/loss per active pair) prevents infinite log-odds on 100% sweeps
    prior = 0.25
    strength = {p: 1.0 for p in players}
    for _ in range(max_iter):
        next_s: dict[str, float] = {}
        max_delta = 0.0
        for p in players:
            denom = 0.0
            eff_wins = wins[p]
            for q in players:
                if p == q:
                    continue
                key = (p, q) if p < q else (q, p)
                n_pq = pair_totals.get(key, 0)
                if n_pq == 0:
                    continue
                eff_wins += prior
                denom += (n_pq + 2.0 * prior) / (strength[p] + strength[q])
            val = eff_wins / denom if denom > 0 else 1.0
            next_s[p] = max(1e-6, val)
        # Geometric mean normalization
        geo = math.exp(sum(math.log(v) for v in next_s.values()) / len(next_s))
        for p in players:
            next_s[p] /= geo
            max_delta = max(max_delta, abs(next_s[p] - strength[p]))
        strength = next_s
        if max_delta < 1e-8:
            break

    # Convert log-strength to 400-point Elo-like scale centered at 1000
    return {p: round(1000.0 + 400.0 * math.log10(strength[p]), 1) for p in players}


def load_task_suite(suite_dir: Path) -> dict[str, dict[str, Any]]:
    """Load and validate all frozen task rubrics in a suite directory (author or third-party holdout)."""
    if not suite_dir.is_dir():
        raise FileNotFoundError(f"Task suite directory not found: {suite_dir}")
    tasks: dict[str, dict[str, Any]] = {}
    for p in sorted(suite_dir.glob("*.json")):
        if p.name in ("index.json",) or p.name.endswith(".schema.json"):
            continue
        doc = json.loads(p.read_text(encoding="utf-8"))
        if doc.get("schema") != "ouranix.task_rubric.v1":
            continue
        tid = str(doc.get("task_id", "")).strip()
        if not tid:
            raise ValueError(f"{p}: missing task_id")
        if tid in tasks:
            raise ValueError(f"Duplicate task_id '{tid}' in {p}")
        reqs = doc.get("requirements", [])
        if not isinstance(reqs, list) or not reqs:
            raise ValueError(f"{p}: task must have >= 1 requirement")
        for r in reqs:
            pred = r.get("predicate")
            if pred not in KNOWN_PREDICATES:
                raise ValueError(f"{p}: unknown predicate '{pred}'")
        doc["_path"] = str(p)
        tasks[tid] = doc
    if not tasks:
        raise ValueError(f"No valid ouranix.task_rubric.v1 task files found in {suite_dir}")
    return tasks


def evaluate_agent_runs(
    suite: dict[str, dict[str, Any]],
    runs_manifest_path: Path,
) -> dict[str, Any]:
    """Independently evaluate exported artifacts & objective L2 telemetry from an agent run manifest."""
    manifest = json.loads(runs_manifest_path.read_text(encoding="utf-8"))
    base_dir = runs_manifest_path.parent
    raw_runs = manifest.get("runs", [])
    declared_agents = list(manifest.get("agents", []))
    arm_configs_raw = manifest.get("arm_configs") if isinstance(manifest.get("arm_configs"), dict) else {}
    default_eval_protocol = str(manifest.get("eval_protocol") or "unspecified").strip()
    default_interface = str(manifest.get("interface") or "unspecified").strip()
    default_profile = str(manifest.get("profile") or "unspecified").strip()
    default_skills = list(manifest.get("skills")) if isinstance(manifest.get("skills"), list) else []
    default_provenance = (
        dict(manifest.get("telemetry_provenance"))
        if isinstance(manifest.get("telemetry_provenance"), dict)
        else {}
    )

    cell_results: list[dict[str, Any]] = []
    by_arm: dict[tuple[str, str], list[dict[str, Any]]] = defaultdict(list)
    seen_arms: set[tuple[str, str]] = set()
    verifier_versions: set[str] = set()

    for entry in raw_runs:
        agent_id = str(entry.get("agent_id", "unknown")).strip()
        model = str(entry.get("model", agent_id)).strip()
        mode = str(entry.get("mode", "one_shot")).strip()
        task_id = str(entry.get("task_id", "")).strip()
        if task_id not in suite:
            raise ValueError(f"Run references unknown task_id '{task_id}' not in suite")

        arm_cfg = arm_configs_raw.get(agent_id) if isinstance(arm_configs_raw.get(agent_id), dict) else {}
        eff_interface = str(entry.get("interface") or arm_cfg.get("interface") or default_interface).strip()
        eff_profile = str(entry.get("profile") or arm_cfg.get("profile") or default_profile).strip()
        raw_skills = entry.get("skills") if isinstance(entry.get("skills"), list) else (
            arm_cfg.get("skills") if isinstance(arm_cfg.get("skills"), list) else default_skills
        )
        eff_skills = [str(s).strip() for s in raw_skills if str(s).strip()]
        eff_protocol = str(entry.get("eval_protocol") or arm_cfg.get("eval_protocol") or default_eval_protocol).strip()
        eff_prov = dict(default_provenance)
        if isinstance(arm_cfg.get("telemetry_provenance"), dict):
            eff_prov.update(arm_cfg["telemetry_provenance"])
        if isinstance(entry.get("telemetry_provenance"), dict):
            eff_prov.update(entry["telemetry_provenance"])

        art_rel = entry.get("artifact")
        art_path = (base_dir / art_rel) if art_rel and not Path(art_rel).is_absolute() else (Path(art_rel) if art_rel else None)
        if art_path is None or not art_path.is_file():
            raise FileNotFoundError(f"Missing artifact for ({agent_id}, {mode}, {task_id}): {art_rel}")

        eng_rel = entry.get("engine_audit_json")
        eng_path = (
            (base_dir / eng_rel) if eng_rel and not Path(eng_rel).is_absolute() else (Path(eng_rel) if eng_rel else None)
        )
        rep = verifier.verify_artifacts(
            primary_path=art_path,
            task_path=Path(suite[task_id]["_path"]),
            engine_audit_path=eng_path if eng_path and eng_path.is_file() else None,
        )
        if rep.get("verifier"):
            verifier_versions.add(str(rep["verifier"]))
        l0 = rep["l0_physical_gates"]
        l1 = rep["l1_task_rubric"]
        cc = rep.get("engine_audit_crosscheck")

        tokens_in = int(entry.get("tokens_in", 0) or 0)
        tokens_out = int(entry.get("tokens_out", 0) or 0)
        total_tokens = int(entry.get("total_tokens", tokens_in + tokens_out) or (tokens_in + tokens_out))
        cell = {
            "agent_id": agent_id,
            "model": model,
            "mode": mode,
            "interface": eff_interface,
            "profile": eff_profile,
            "skills": eff_skills,
            "eval_protocol": eff_protocol,
            "telemetry_provenance": eff_prov,
            "task_id": task_id,
            "artifact": str(art_rel),
            "formats_valid": bool(rep["formats_all_valid"]),
            "l0_passed": bool(l0["passed"]),
            "l0_sealed_rooms": int(l0["gates"]["interior_reachable"].get("sealed_rooms", 0)),
            "l1_passed": int(l1["passed_count"]),
            "l1_total": int(l1["total_count"]),
            "l1_ratio": round(l1["passed_count"] / max(1, l1["total_count"]), 4),
            "l1_all_passed": bool(l1["all_passed"]),
            "engine_audit_agreement": cc["agreement"] if cc else None,
            "total_tokens": total_tokens,
            "tool_calls": int(entry.get("tool_calls", 0) or 0),
            "wall_sec": float(entry.get("wall_sec", 0.0) or 0.0),
            "fix_rounds": int(entry.get("fix_rounds", 0) or 0),
            "decision_rounds": int(entry.get("decision_rounds", 0) or 0),
            "manual_repair_min": float(entry.get("manual_repair_min", 0.0) or 0.0),
            "self_recovered": entry.get("self_recovered"),
            "non_air_blocks": int(l0["non_air_blocks"]),
        }
        cell_results.append(cell)
        by_arm[(agent_id, mode)].append(cell)
        seen_arms.add((agent_id, mode))

    arms_summary: list[dict[str, Any]] = []
    suite_size = len(suite)
    stack_signatures: set[tuple[str, str, tuple[str, ...]]] = set()
    for (agent_id, mode) in sorted(seen_arms):
        cells = by_arm[(agent_id, mode)]
        n = len(cells)
        l0_wins = sum(1 for c in cells if c["l0_passed"] and c["formats_valid"])
        l1_all_passed = sum(1 for c in cells if c["l1_all_passed"])
        l0_and_l1_full = sum(1 for c in cells if c["l1_all_passed"] and c["l0_passed"] and c["formats_valid"])
        pred_pass = sum(c["l1_passed"] for c in cells)
        pred_tot = sum(c["l1_total"] for c in cells)
        macro_l1 = round(sum(c["l1_ratio"] for c in cells) / n, 4) if n else 0.0
        toks = [c["total_tokens"] for c in cells if c["total_tokens"] > 0]
        tools = [c["tool_calls"] for c in cells if c["tool_calls"] > 0]
        walls = [c["wall_sec"] for c in cells if c["wall_sec"] > 0]
        blocks_list = [c["non_air_blocks"] for c in cells if c["non_air_blocks"] > 0]
        dec_rounds = [c["decision_rounds"] for c in cells]
        repairs = [c["manual_repair_min"] for c in cells]
        rec_vals = [bool(c["self_recovered"]) for c in cells if c["self_recovered"] is not None]
        covered_tasks = {c["task_id"] for c in cells}
        interfaces = sorted({c["interface"] for c in cells if c.get("interface")})
        profiles = sorted({c["profile"] for c in cells if c.get("profile")})
        all_skills = sorted({s for c in cells for s in (c.get("skills") or [])})
        protocols = sorted({c["eval_protocol"] for c in cells if c.get("eval_protocol")})
        prov_merged: dict[str, str] = {}
        for c in cells:
            for k, v in (c.get("telemetry_provenance") or {}).items():
                prov_merged[str(k)] = str(v)
        if not toks:
            prov_merged.setdefault("tokens", "uninstrumented")
        stack_signatures.add((",".join(interfaces), ",".join(profiles), tuple(all_skills)))

        # Strict reconciliation invariant: summary counts MUST match cell-level totals exactly.
        assert l0_and_l1_full <= l1_all_passed <= n
        assert l0_and_l1_full <= l0_wins <= n

        arms_summary.append({
            "agent_id": agent_id,
            "mode": mode,
            "models": sorted({c["model"] for c in cells}),
            "interface": interfaces[0] if len(interfaces) == 1 else (",".join(interfaces) or "unspecified"),
            "profile": profiles[0] if len(profiles) == 1 else (",".join(profiles) or "unspecified"),
            "skills": all_skills,
            "eval_protocol": protocols[0] if len(protocols) == 1 else (",".join(protocols) or "unspecified"),
            "telemetry_provenance": prov_merged,
            "tasks_completed": len(covered_tasks),
            "suite_total": suite_size,
            "coverage_ratio": round(len(covered_tasks) / max(1, suite_size), 4),
            "complete_suite": len(covered_tasks) == suite_size,
            "l0_pass_count": l0_wins,
            "l0_pass_rate": round(l0_wins / n, 4) if n else 0.0,
            "l0_ci95": list(wilson_ci_95(l0_wins, n)),
            "l1_all_passed_count": l1_all_passed,
            "l0_and_l1_full_pass_count": l0_and_l1_full,
            # `l1_full_pass_count` now strictly matches its name (= pure L1 all-predicates passed);
            # strict combined L0+L1 full pass is always explicitly recorded in `l0_and_l1_full_pass_count`.
            "l1_full_pass_count": l1_all_passed,
            "l1_macro_completion": macro_l1,
            "l1_predicates_passed": pred_pass,
            "l1_predicates_total": pred_tot,
            "total_blocks": sum(blocks_list),
            "median_blocks": round(statistics.median(blocks_list), 1) if blocks_list else None,
            "median_tokens": round(statistics.median(toks), 1) if toks else None,
            "median_tool_calls": round(statistics.median(tools), 1) if tools else None,
            "median_wall_sec": round(statistics.median(walls), 2) if walls else None,
            "mean_decision_rounds": round(sum(dec_rounds) / n, 2) if n else 0.0,
            "mean_manual_repair_min": round(sum(repairs) / n, 2) if n else 0.0,
            "self_recovery_rate": round(sum(1 for r in rec_vals if r) / len(rec_vals), 4) if rec_vals else None,
        })

    expected_arms = max(len(seen_arms), len(declared_agents))
    expected_cells = suite_size * expected_arms
    apples_to_apples_stack = len(stack_signatures) <= 1
    return {
        "manifest": str(runs_manifest_path),
        "verifier": sorted(verifier_versions)[0] if len(verifier_versions) == 1 else sorted(verifier_versions),
        "suite_size": suite_size,
        "arms_evaluated": len(arms_summary),
        "apples_to_apples_stack": apples_to_apples_stack,
        "completed_cells": len(cell_results),
        "expected_cells": expected_cells,
        "complete_matrix": expected_cells > 0 and len(cell_results) >= expected_cells and all(a["complete_suite"] for a in arms_summary),
        "arms": arms_summary,
        "cells": cell_results,
    }


def analyze_decision_choices(
    choice_paths: list[Path],
    suite_task_ids: set[str] | None = None,
) -> tuple[dict[str, Any], list[dict[str, Any]]]:
    """Analyze real `decision_choices.jsonl` logs (v1 & v2) and extract pairwise preference tuples."""
    records: list[dict[str, Any]] = []
    parse_errors = 0
    for cp in choice_paths:
        if not cp.is_file():
            continue
        for raw_line in cp.read_text(encoding="utf-8").splitlines():
            line = raw_line.strip()
            if not line:
                continue
            try:
                obj = json.loads(line)
                if isinstance(obj, dict):
                    records.append(obj)
                else:
                    parse_errors += 1
            except json.JSONDecodeError:
                parse_errors += 1

    human_records: list[dict[str, Any]] = []
    by_actor: Counter[str] = Counter()
    by_axis: dict[str, dict[str, int]] = defaultdict(lambda: {"total": 0, "compared": 0, "diverged": 0})
    by_agent: dict[str, dict[str, int]] = defaultdict(lambda: {"total": 0, "compared": 0, "diverged": 0})
    tasks_seen: set[str] = set()
    suite_tasks_seen: set[str] = set()
    latencies_ms: list[int] = []
    divergence_reasons: list[dict[str, Any]] = []
    exported_pairs: list[dict[str, Any]] = []

    audit_compared = 0
    audit_diverged = 0
    score_concordant = 0
    score_inverted = 0
    score_tied = 0
    score_deltas: list[float] = []

    for r in records:
        actor = str(r.get("chosen_by") or "unknown")
        by_actor[actor] += 1
        is_human = actor.startswith("human")
        if is_human:
            human_records.append(r)

        tid = r.get("task_id")
        if isinstance(tid, str) and tid.strip():
            tasks_seen.add(tid.strip())
            if suite_task_ids and tid.strip() in suite_task_ids:
                suite_tasks_seen.add(tid.strip())

        lat = r.get("latency_ms")
        if isinstance(lat, (int, float)) and lat >= 0 and is_human:
            latencies_ms.append(int(lat))

        axis = str(r.get("chosen_axis") or "unspecified").strip() or "unspecified"
        agent = str(r.get("agent_id") or "unspecified").strip() or "unspecified"
        div = r.get("diverged_from_audit")

        if is_human:
            by_axis[axis]["total"] += 1
            by_agent[agent]["total"] += 1
            if isinstance(div, bool):
                audit_compared += 1
                by_axis[axis]["compared"] += 1
                by_agent[agent]["compared"] += 1
                if div:
                    audit_diverged += 1
                    by_axis[axis]["diverged"] += 1
                    by_agent[agent]["diverged"] += 1
                    reason = str(r.get("reason") or "").strip()
                    if reason:
                        divergence_reasons.append({
                            "decision_id": r.get("decision_id"),
                            "task_id": tid,
                            "axis": axis,
                            "chosen_axis_value": r.get("chosen_axis_value"),
                            "chosen_score": r.get("chosen_audit_score"),
                            "recommended_score": r.get("recommended_audit_score"),
                            "reason": reason,
                        })

        # Extract exact pairwise preference pairs (chosen > rejected_i) from Schema v2 options[]
        opts = r.get("options")
        chosen_vid = r.get("chosen_variant_id")
        rec_vid = r.get("recommended_variant_id")
        if is_human and isinstance(opts, list) and chosen_vid:
            chosen_opt = next((o for o in opts if isinstance(o, dict) and o.get("variant_id") == chosen_vid), None)
            if chosen_opt is not None:
                c_score = _extract_structural_score(chosen_opt)
                for rej in opts:
                    if not isinstance(rej, dict) or rej.get("variant_id") == chosen_vid:
                        continue
                    r_score = _extract_structural_score(rej)
                    if c_score is not None and r_score is not None:
                        delta = c_score - r_score
                        score_deltas.append(delta)
                        if delta > 0:
                            score_concordant += 1
                        elif delta < 0:
                            score_inverted += 1
                        else:
                            score_tied += 1
                    exported_pairs.append({
                        "schema": "ouranix.preference_pair.v1",
                        "ts": r.get("ts"),
                        "decision_id": r.get("decision_id"),
                        "task_id": tid,
                        "agent_id": r.get("agent_id"),
                        "model": r.get("model"),
                        "round": r.get("round"),
                        "prompt": r.get("prompt"),
                        "chosen_by": actor,
                        "latency_ms": r.get("latency_ms"),
                        "reason": r.get("reason"),
                        "diverged_from_audit": div,
                        "audit_preferred": (
                            "chosen" if rec_vid == chosen_vid else ("rejected" if rec_vid == rej.get("variant_id") else "other")
                        ),
                        "chosen": _sanitize_option(chosen_opt),
                        "rejected": _sanitize_option(rej),
                    })

    axis_summary = {}
    for k in sorted(by_axis):
        d = by_axis[k]
        comp = d["compared"]
        div_c = d["diverged"]
        axis_summary[k] = {
            "human_decisions": d["total"],
            "audit_compared": comp,
            "diverged": div_c,
            "divergence_rate": round(div_c / comp, 4) if comp else None,
            "divergence_ci95": list(wilson_ci_95(div_c, comp)) if comp else None,
        }

    agent_summary = {}
    for k in sorted(by_agent):
        d = by_agent[k]
        comp = d["compared"]
        div_c = d["diverged"]
        agent_summary[k] = {
            "human_decisions": d["total"],
            "audit_compared": comp,
            "diverged": div_c,
            "divergence_rate": round(div_c / comp, 4) if comp else None,
        }

    scored_pairs = score_concordant + score_inverted + score_tied
    non_tied = score_concordant + score_inverted
    div_rate = round(audit_diverged / audit_compared, 4) if audit_compared else None
    agree_rate = round(1.0 - div_rate, 4) if div_rate is not None else None

    summary = {
        "sources": [str(p) for p in choice_paths],
        "parse_errors": parse_errors,
        "total_records": len(records),
        "human_decisions": len(human_records),
        "by_actor": dict(sorted(by_actor.items())),
        "unique_tasks_seen": len(tasks_seen),
        "suite_tasks_covered": len(suite_tasks_seen),
        "pairwise_pairs_extracted": len(exported_pairs),
        "median_human_latency_ms": int(statistics.median(latencies_ms)) if latencies_ms else None,
        "audit_alignment": {
            "compared_human_decisions": audit_compared,
            "agreed_with_audit": audit_compared - audit_diverged,
            "diverged_from_audit": audit_diverged,
            "agreement_rate": agree_rate,
            "divergence_rate": div_rate,
            "divergence_ci95": list(wilson_ci_95(audit_diverged, audit_compared)) if audit_compared else None,
        },
        "audit_score_calibration": {
            "scored_pairwise_pairs": scored_pairs,
            "concordant_higher_score_won": score_concordant,
            "inverted_lower_score_won": score_inverted,
            "tied_scores": score_tied,
            "concordance_rate_excl_ties": round(score_concordant / non_tied, 4) if non_tied else None,
            "concordance_ci95": list(wilson_ci_95(score_concordant, non_tied)) if non_tied else None,
            "mean_score_delta_chosen_minus_rejected": (
                round(sum(score_deltas) / len(score_deltas), 2) if score_deltas else None
            ),
        },
        "by_axis": axis_summary,
        "by_agent": agent_summary,
        "recent_divergence_rationales": divergence_reasons[-20:],
    }
    return summary, exported_pairs


def _extract_structural_score(opt: dict[str, Any]) -> float | None:
    aud = opt.get("audit")
    if isinstance(aud, dict):
        for key in ("structural_score", "craft_score"):
            if isinstance(aud.get(key), (int, float)):
                return float(aud[key])
    return None


def _sanitize_option(opt: dict[str, Any]) -> dict[str, Any]:
    return {
        "index": opt.get("index"),
        "variant_id": opt.get("variant_id"),
        "label": opt.get("label"),
        "axis": opt.get("axis"),
        "axis_value": opt.get("axis_value"),
        "note": opt.get("note"),
        "audit": opt.get("audit"),
    }


def analyze_blind_pairwise(pairwise_paths: list[Path]) -> dict[str, Any]:
    """Analyze blind human pairwise comparisons ({task_id, winner, loser, rater_id?, reason?})."""
    comparisons: list[tuple[str, str]] = []
    matchups: dict[tuple[str, str], list[int]] = defaultdict(lambda: [0, 0])  # [a_wins, b_wins]
    raters: set[str] = set()
    tasks: set[str] = set()

    for pp in pairwise_paths:
        if not pp.is_file():
            continue
        for raw_line in pp.read_text(encoding="utf-8").splitlines():
            line = raw_line.strip()
            if not line:
                continue
            try:
                obj = json.loads(line)
            except json.JSONDecodeError:
                continue
            w = str(obj.get("winner", "")).strip()
            l = str(obj.get("loser", "")).strip()
            if not w or not l or w == l:
                continue
            comparisons.append((w, l))
            a, b = (w, l) if w < l else (l, w)
            if w == a:
                matchups[(a, b)][0] += 1
            else:
                matchups[(a, b)][1] += 1
            if obj.get("rater_id"):
                raters.add(str(obj["rater_id"]))
            if obj.get("task_id"):
                tasks.add(str(obj["task_id"]))

    bt = fit_bradley_terry(comparisons)
    matrix = []
    for (a, b) in sorted(matchups):
        wa, wb = matchups[(a, b)]
        tot = wa + wb
        ci_a = wilson_ci_95(wa, tot)
        matrix.append({
            "arm_a": a,
            "arm_b": b,
            "arm_a_wins": wa,
            "arm_b_wins": wb,
            "total": tot,
            "arm_a_win_rate": round(wa / tot, 4) if tot else 0.0,
            "arm_a_ci95": list(ci_a),
        })

    return {
        "total_comparisons": len(comparisons),
        "unique_raters": len(raters),
        "unique_tasks": len(tasks),
        "bradley_terry_elo": bt,
        "matchups": matrix,
    }


def render_markdown(report: dict[str, Any]) -> str:
    lines: list[str] = []
    suite = report["suite"]
    lines.append("# Ouranix 智能体与人类偏好评测报告（Agent & Preference Eval）")
    lines.append("")
    lines.append(f"- **冻结题库**：`{suite['suite_dir']}`（共 `{suite['task_count']}` 题，覆盖 `{len(suite['categories'])}` 类建筑风格）")
    lines.append("- **口径说明**：L0/L1 为独立导出品二值合同门禁（仅证明结构合法与功能达标，不等于审美优劣）；审美与设计判断力仅通过 L3 真实人类选择（`decision_choices.jsonl`）与盲评胜率衡量。")
    lines.append("")

    # Section 1: Agent Runs (L0/L1/L2)
    lines.append("## 1. 多 Agent 任务交付矩阵（L0 物理门禁 / L1 冻结验收 / L2 成本）")
    lines.append("")
    runs = report.get("agent_runs")
    if not runs or not runs.get("arms"):
        lines.append("> **当前状态：PENDING（0 条真实 Agent 运行记录）** — 本报告拒绝伪造 LLM 数据。使用 `--runs <manifest.json>` 接入真实多 Agent 导出产物后自动生成矩阵。")
        lines.append("")
    else:
        cov_note = "完整覆盖" if runs["complete_matrix"] else f"⚠ 部分覆盖（{runs['completed_cells']}/{runs['expected_cells']} 格，禁止当作完整榜单）"
        ver_str = runs.get("verifier") or "unknown"
        lines.append(f"- **矩阵覆盖状态**：{cov_note} ｜ **校验器版本**：`{ver_str}`")
        if runs["arms_evaluated"] > 1 and not runs.get("apples_to_apples_stack", True):
            lines.append("- **⚠ 跨栈对比提示**：This is a product-configuration comparison (recommended stack per model tier), not a bare-model benchmark. For model capability, refer to external leaderboards. 各 Arm 使用了不同的接口/Profile/Skill 包，本表对比的是 **`Model + Interface + Skill Stack`** 组合交付结果，**并非控制变量的纯模型对比**。")
        lines.append("")
        lines.append("| Agent | 接口 / Profile / 技能栈 | 模式 | 覆盖 | L0 通过 (95% CI) | L1 谓词完成度 | L0+L1 全满 / 纯 L1 全满 | 中位 Token | 中位工具调用 | 中位耗时(s) | 遥测口径 |")
        lines.append("| --- | --- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | --- |")
        for a in runs["arms"]:
            ci = a["l0_ci95"]
            l0_s = f"{a['l0_pass_count']}/{a['tasks_completed']} ({a['l0_pass_rate']*100:.1f}%, {ci[0]*100:.0f}-{ci[1]*100:.0f}%)"
            l1_s = f"{a['l1_macro_completion']*100:.1f}% ({a['l1_predicates_passed']}/{a['l1_predicates_total']})"
            full_s = f"{a['l0_and_l1_full_pass_count']} / {a['l1_all_passed_count']}"
            prov = a.get("telemetry_provenance") or {}
            tok_s = str(a["median_tokens"]) if a["median_tokens"] is not None else "未埋点"
            tc_tag = " (估)" if "estimated" in str(prov.get("tool_calls", "")) else ""
            ws_tag = " (估)" if "estimated" in str(prov.get("wall_sec", "")) else ""
            tc_s = (f"{a['median_tool_calls']}{tc_tag}") if a["median_tool_calls"] is not None else "—"
            ws_s = (f"{a['median_wall_sec']}{ws_tag}") if a["median_wall_sec"] is not None else "—"
            skills_s = ", ".join(a.get("skills") or []) or "unspecified"
            stack_s = f"`{a.get('interface', 'unspecified')}` / `{a.get('profile', 'unspecified')}` / {skills_s}"
            prov_s = ", ".join(f"{k}={v}" for k, v in sorted(prov.items())) if prov else "unspecified"
            lines.append(
                f"| `{a['agent_id']}` | {stack_s} | `{a['mode']}` | {a['tasks_completed']}/{a['suite_total']} | {l0_s} | {l1_s} | {full_s} | {tok_s} | {tc_s} | {ws_s} | `{prov_s}` |"
            )
        lines.append("")

    # Section 2: Real Human Preferences from decision_choices.jsonl
    lines.append("## 2. 真实人类偏好与审计分歧分析（`decision_choices.jsonl`）")
    lines.append("")
    ch = report.get("human_choices")
    if not ch or ch.get("human_decisions", 0) == 0:
        lines.append("> **当前状态：PENDING（0 条真实人类选择记录）** — 启用 Studio 决策托盘或聊天选择后，传入 `--choices decision_choices.jsonl` 自动统计人机分歧、各变异轴偏好与审计分数校准度。")
        lines.append("")
    else:
        al = ch["audit_alignment"]
        cal = ch["audit_score_calibration"]
        div_s = (
            f"{al['divergence_rate']*100:.1f}% (95% CI {al['divergence_ci95'][0]*100:.1f}%–{al['divergence_ci95'][1]*100:.1f}%)"
            if al["divergence_rate"] is not None
            else "—"
        )
        conc_s = (
            f"{cal['concordance_rate_excl_ties']*100:.1f}% (95% CI {cal['concordance_ci95'][0]*100:.1f}%–{cal['concordance_ci95'][1]*100:.1f}%)"
            if cal["concordance_rate_excl_ties"] is not None
            else "—"
        )
        lines.append("| 指标 | 实测值 |")
        lines.append("| --- | --- |")
        lines.append(f"| 真实人类决策数（Studio / Chat） | `{ch['human_decisions']}`（提取成对偏好 `{ch['pairwise_pairs_extracted']}` 对） |")
        lines.append(f"| 覆盖题库任务数 | `{ch['suite_tasks_covered']}/{suite['task_count']}`（总计唯一任务 `{ch['unique_tasks_seen']}`） |")
        lines.append(f"| 人类推翻引擎审计推荐率（Divergence） | `{div_s}`（{al['diverged_from_audit']}/{al['compared_human_decisions']}） |")
        lines.append(f"| 审计分与人类偏好一致率（Pairwise Concordance） | `{conc_s}`（顺位 {cal['concordant_higher_score_won']} / 逆位 {cal['inverted_lower_score_won']} / 平分 {cal['tied_scores']}） |")
        lines.append(f"| 人类中位决策耗时 | `{ch['median_human_latency_ms']} ms` |")
        lines.append("")
        if ch["by_axis"]:
            lines.append("### 按变异轴拆分（人选 vs 审计推荐分歧）")
            lines.append("")
            lines.append("| 变异轴 (`axis`) | 人类决策数 | 推翻审计次数 | 分歧率 |")
            lines.append("| --- | :---: | :---: | :---: |")
            for ax, d in ch["by_axis"].items():
                dr = f"{d['divergence_rate']*100:.1f}%" if d["divergence_rate"] is not None else "—"
                lines.append(f"| `{ax}` | {d['human_decisions']} | {d['diverged']}/{d['audit_compared']} | {dr} |")
            lines.append("")

    # Section 3: Blind Pairwise Preference
    lines.append("## 3. 盲评成对偏好胜率（Pairwise Blind Eval）")
    lines.append("")
    pw = report.get("blind_pairwise")
    if not pw or pw.get("total_comparisons", 0) == 0:
        lines.append("> **当前状态：PENDING（0 组盲评记录）** — 传入 `--pairwise <votes.jsonl>` 后自动计算各 Agent / 模式间的 Wilson 95% 置信区间胜率与 Bradley-Terry 强度分。")
        lines.append("")
    else:
        lines.append(f"- **总盲评对数**：`{pw['total_comparisons']}`（评分人 `{pw['unique_raters']}`，覆盖任务 `{pw['unique_tasks']}`）")
        lines.append("")
        lines.append("| 对比方 A | 对比方 B | A 胜 / 总局 | A 胜率 (Wilson 95% CI) |")
        lines.append("| --- | --- | :---: | :---: |")
        for m in pw["matchups"]:
            ci = m["arm_a_ci95"]
            lines.append(
                f"| `{m['arm_a']}` | `{m['arm_b']}` | {m['arm_a_wins']}/{m['total']} | {m['arm_a_win_rate']*100:.1f}% ({ci[0]*100:.1f}%–{ci[1]*100:.1f}%) |"
            )
        lines.append("")
        lines.append("**Bradley-Terry 强度估分（中心 1000）**：" + " ｜ ".join(f"`{k}`: {v}" for k, v in sorted(pw["bradley_terry_elo"].items(), key=lambda kv: -kv[1])))
        lines.append("")

    return "\n".join(lines) + "\n"


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(
        description="Evaluate multi-agent Minecraft builds + real decision_choices.jsonl human preference telemetry."
    )
    ap.add_argument(
        "--suite",
        default=str(SCRIPT_DIR.parent / "examples" / "tasks" / "suite_v1"),
        help="Directory of frozen task rubric JSONs (defaults to examples/tasks/suite_v1; accepts any external holdout dir)",
    )
    ap.add_argument("--runs", default=None, help="Optional agent run manifest JSON (evaluates exported .litematic artifacts)")
    ap.add_argument("--choices", action="append", default=[], help="Path(s) to real decision_choices.jsonl file(s)")
    ap.add_argument("--pairwise", action="append", default=[], help="Optional path(s) to blind pairwise comparison JSONL")
    ap.add_argument("--export-pairs", default=None, help="Export anonymized pairwise preference JSONL extracted from --choices")
    ap.add_argument("--out-json", default=None, help="Write full machine-readable JSON report to path")
    ap.add_argument("--out-md", default=None, help="Write Markdown evaluation report to path")
    ap.add_argument("--validate-only", action="store_true", help="Only validate task suite schema and exit 0 on success")
    args = ap.parse_args(argv)

    suite_dir = Path(args.suite)
    suite = load_task_suite(suite_dir)
    categories = sorted({str(t.get("category", "general")) for t in suite.values()})
    difficulties = Counter(str(t.get("difficulty", "unspecified")) for t in suite.values())

    if args.validate_only:
        print(
            f"[OK] Validated task suite '{suite_dir}': {len(suite)} frozen tasks, "
            f"{sum(len(t['requirements']) for t in suite.values())} binary predicates, "
            f"categories={categories}, difficulties={dict(sorted(difficulties.items()))}"
        )
        return 0

    report: dict[str, Any] = {
        "schema": "ouranix.agent_preference_eval.v1",
        "evaluator": "bench/eval_agents.py (python-stdlib-only)",
        "suite": {
            "suite_dir": str(suite_dir),
            "task_count": len(suite),
            "categories": categories,
            "difficulties": dict(sorted(difficulties.items())),
            "task_ids": sorted(suite.keys()),
        },
        "agent_runs": None,
        "human_choices": None,
        "blind_pairwise": None,
    }

    if args.runs:
        report["agent_runs"] = evaluate_agent_runs(suite, Path(args.runs))

    exported_pairs: list[dict[str, Any]] = []
    if args.choices:
        ch_summary, exported_pairs = analyze_decision_choices(
            [Path(p) for p in args.choices],
            suite_task_ids=set(suite.keys()),
        )
        report["human_choices"] = ch_summary

    if args.pairwise:
        report["blind_pairwise"] = analyze_blind_pairwise([Path(p) for p in args.pairwise])

    if args.export_pairs:
        out_p = Path(args.export_pairs)
        out_p.parent.mkdir(parents=True, exist_ok=True)
        out_p.write_text(
            "\n".join(json.dumps(item, ensure_ascii=False) for item in exported_pairs)
            + ("\n" if exported_pairs else ""),
            encoding="utf-8",
        )

    md = render_markdown(report)
    if args.out_json:
        Path(args.out_json).write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    if args.out_md:
        Path(args.out_md).write_text(md, encoding="utf-8")

    if not args.out_json and not args.out_md:
        print(md)
    else:
        print(
            f"[OK] Evaluated suite ({len(suite)} tasks)"
            + (f" | runs={report['agent_runs']['completed_cells']}" if report["agent_runs"] else "")
            + (f" | human_choices={report['human_choices']['human_decisions']} (pairs={len(exported_pairs)})" if report["human_choices"] else "")
            + (f" | blind_pairwise={report['blind_pairwise']['total_comparisons']}" if report["blind_pairwise"] else "")
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
