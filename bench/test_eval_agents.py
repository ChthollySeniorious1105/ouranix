#!/usr/bin/env python3
"""Unit & end-to-end tests for bench/eval_agents.py and examples/tasks/suite_v1/."""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

BENCH_DIR = Path(__file__).resolve().parent
REPO_ROOT = BENCH_DIR.parent
if str(BENCH_DIR) not in sys.path:
    sys.path.insert(0, str(BENCH_DIR))

import eval_agents as ea  # noqa: E402


class TestAgentPreferenceEvaluator(unittest.TestCase):
    def test_frozen_20_task_suite_validates_cleanly(self) -> None:
        suite_dir = REPO_ROOT / "examples" / "tasks" / "suite_v1"
        suite = ea.load_task_suite(suite_dir)
        self.assertEqual(len(suite), 20)
        cats = {t["category"] for t in suite.values()}
        self.assertGreaterEqual(len(cats), 6)
        for tid, doc in suite.items():
            self.assertGreaterEqual(len(doc["requirements"]), 10, f"{tid} should have >=10 predicates")
            self.assertTrue(doc.get("recommended_decision_axes"), f"{tid} missing recommended_decision_axes")
            # Prompt must stay neutral (zero internal MCP tool leaks)
            self.assertNotIn("ouranix_", doc["prompt"].lower())

    def test_external_third_party_holdout_suite_loads_without_code_changes(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            holdout = Path(td)
            custom = {
                "schema": "ouranix.task_rubric.v1",
                "task_id": "EXT01_third_party_pavilion",
                "title": "External Holdout Pavilion",
                "category": "external_holdout",
                "difficulty": "medium",
                "prompt": "Build an open-side garden pavilion beside a koi pond.",
                "requirements": [
                    {
                        "id": "E01_water",
                        "category": "site",
                        "description": "Koi pond >= 20 water blocks",
                        "predicate": "contiguous_water_body",
                        "params": {"min_water_blocks": 20},
                    },
                    {
                        "id": "E02_foliage",
                        "category": "landscape",
                        "description": "Garden trees >= 10 blocks",
                        "predicate": "botanical_landscape_blocks",
                        "params": {"min_count": 10},
                    },
                ],
            }
            (holdout / "EXT01.json").write_text(json.dumps(custom), encoding="utf-8")
            loaded = ea.load_task_suite(holdout)
            self.assertIn("EXT01_third_party_pavilion", loaded)

    def test_decision_choices_v2_and_v1_divergence_calibration_and_pair_export(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            p = Path(td) / "decision_choices.jsonl"
            lines = [
                # Schema v2: Human overrides audit recommendation (72 beats 84 -> inverted!)
                {
                    "schema_version": 2,
                    "ts": 1796736000,
                    "latency_ms": 8400,
                    "decision_id": "dec-1",
                    "world_id": "w1",
                    "task_id": "T01_canal_station",
                    "agent_id": "agent_a",
                    "model": "model-a",
                    "round": 1,
                    "prompt": "Choose roof silhouette",
                    "option_count": 3,
                    "chosen_index": 2,
                    "chosen_variant_id": "var-2",
                    "chosen_label": "Concave Eave",
                    "chosen_axis": "roof_profile",
                    "chosen_axis_value": "concave",
                    "chosen_audit_score": 72,
                    "recommended_variant_id": "var-1",
                    "recommended_audit_score": 84,
                    "diverged_from_audit": True,
                    "chosen_by": "human_studio",
                    "reason": "屋脊弧度更舒展，不想太笨重",
                    "options": [
                        {"index": 1, "variant_id": "var-1", "label": "Gable", "axis": "roof_profile", "axis_value": "gable", "audit": {"craft_score": 84}},
                        {"index": 2, "variant_id": "var-2", "label": "Concave", "axis": "roof_profile", "axis_value": "concave", "audit": {"craft_score": 72}},
                        {"index": 3, "variant_id": "var-3", "label": "Hip", "axis": "roof_profile", "axis_value": "hip", "audit": {"craft_score": 68}},
                    ],
                },
                # Schema v2: Human agrees with audit (88 beats 79 -> concordant!)
                {
                    "schema_version": 2,
                    "ts": 1796736100,
                    "latency_ms": 5200,
                    "decision_id": "dec-2",
                    "world_id": "w2",
                    "task_id": "T02_jiangnan_teahouse",
                    "agent_id": "agent_b",
                    "model": "model-b",
                    "round": 1,
                    "prompt": "Choose wall palette",
                    "option_count": 2,
                    "chosen_index": 1,
                    "chosen_variant_id": "var-a",
                    "chosen_label": "White Plaster",
                    "chosen_axis": "palette_shift",
                    "chosen_axis_value": "warm_plaster",
                    "chosen_audit_score": 88,
                    "recommended_variant_id": "var-a",
                    "recommended_audit_score": 88,
                    "diverged_from_audit": False,
                    "chosen_by": "human_chat",
                    "reason": "白墙黛瓦更贴题",
                    "options": [
                        {"index": 1, "variant_id": "var-a", "label": "Plaster", "axis": "palette_shift", "axis_value": "warm_plaster", "audit": {"craft_score": 88}},
                        {"index": 2, "variant_id": "var-b", "label": "Dark Brick", "axis": "palette_shift", "axis_value": "dark_brick", "audit": {"craft_score": 79}},
                    ],
                },
                # Legacy Schema v1 line (no options array) — must still aggregate cleanly!
                {
                    "ts": 1796735000,
                    "decision_id": "dec-legacy",
                    "world_id": "w0",
                    "option_count": 2,
                    "chosen_index": 1,
                    "chosen_variant_id": "v1",
                    "recommended_variant_id": "v1",
                    "diverged_from_audit": False,
                    "chosen_by": "human_studio",
                },
            ]
            p.write_text("\n".join(json.dumps(x) for x in lines) + "\n", encoding="utf-8")

            summary, pairs = ea.analyze_decision_choices(
                [p], suite_task_ids={"T01_canal_station", "T02_jiangnan_teahouse"}
            )
            self.assertEqual(summary["human_decisions"], 3)
            self.assertEqual(summary["suite_tasks_covered"], 2)
            # dec-1 produces 2 pairs (var-2 > var-1, var-2 > var-3); dec-2 produces 1 pair (var-a > var-b) -> 3 pairs!
            self.assertEqual(len(pairs), 3)
            self.assertEqual(summary["audit_alignment"]["diverged_from_audit"], 1)
            self.assertEqual(summary["audit_alignment"]["compared_human_decisions"], 3)
            # Calibration: var-2(72) > var-1(84) [inverted], var-2(72) > var-3(68) [concordant], var-a(88) > var-b(79) [concordant]
            cal = summary["audit_score_calibration"]
            self.assertEqual(cal["concordant_higher_score_won"], 2)
            self.assertEqual(cal["inverted_lower_score_won"], 1)
            self.assertAlmostEqual(cal["concordance_rate_excl_ties"], 0.6667, places=3)
            self.assertEqual(len(summary["recent_divergence_rationales"]), 1)

    def test_blind_pairwise_wilson_and_bradley_terry(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            pw = Path(td) / "votes.jsonl"
            votes = (
                [{"task_id": f"T{i:02d}", "winner": "agent_branch", "loser": "agent_oneshot", "rater_id": "r1"} for i in range(1, 17)]
                + [{"task_id": f"T{i:02d}", "winner": "agent_oneshot", "loser": "agent_branch", "rater_id": "r1"} for i in range(17, 21)]
            )
            pw.write_text("\n".join(json.dumps(v) for v in votes) + "\n", encoding="utf-8")
            res = ea.analyze_blind_pairwise([pw])
            self.assertEqual(res["total_comparisons"], 20)
            self.assertEqual(res["unique_tasks"], 20)
            self.assertGreater(res["bradley_terry_elo"]["agent_branch"], res["bradley_terry_elo"]["agent_oneshot"])
            m = res["matchups"][0]
            self.assertEqual(m["total"], 20)
            self.assertEqual(len(m["arm_a_ci95"]), 2)

    def test_agent_runs_anti_cherry_pick_coverage_and_l0_l1_evaluation(self) -> None:
        suite = ea.load_task_suite(REPO_ROOT / "examples" / "tasks" / "suite_v1")
        with tempfile.TemporaryDirectory() as td:
            manifest = Path(td) / "runs.json"
            manifest.write_text(
                json.dumps({
                    "agents": ["agent_alpha"],
                    "runs": [
                        {
                            "agent_id": "agent_alpha",
                            "model": "demo-model",
                            "mode": "design_choice",
                            "task_id": "T01_canal_station",
                            "artifact": str(REPO_ROOT / "examples" / "canal_station_complex.litematic"),
                            "tokens_in": 12000,
                            "tokens_out": 3500,
                            "tool_calls": 18,
                            "wall_sec": 42.5,
                            "decision_rounds": 2,
                            "manual_repair_min": 0.0,
                            "self_recovered": True,
                        }
                    ],
                }),
                encoding="utf-8",
            )
            res = ea.evaluate_agent_runs(suite, manifest)
            self.assertEqual(res["completed_cells"], 1)
            self.assertEqual(res["expected_cells"], 20)
            self.assertFalse(res["complete_matrix"], "1/20 must be flagged as incomplete matrix")
            arm = res["arms"][0]
            self.assertEqual(arm["l0_pass_count"], 1)
            self.assertEqual(arm["l1_all_passed_count"], 1)
            self.assertEqual(arm["l0_and_l1_full_pass_count"], 1)
            self.assertEqual(arm["l1_full_pass_count"], 1)
            self.assertEqual(arm["l1_predicates_passed"], 12)
            self.assertEqual(arm["l1_predicates_total"], 12)

    def test_reconciliation_and_cross_stack_metadata_audit(self) -> None:
        """Verify strict cells==arms reconciliation, l1_all_passed vs l0_and_l1_full_pass split, and cross-stack flag."""
        suite = ea.load_task_suite(REPO_ROOT / "examples" / "tasks" / "suite_v1")
        with tempfile.TemporaryDirectory() as td:
            manifest = Path(td) / "cross_stack.json"
            manifest.write_text(
                json.dumps({
                    "eval_protocol": "rubric_blind_author_run",
                    "agents": ["arm_mcp", "arm_tcp"],
                    "arm_configs": {
                        "arm_mcp": {
                            "interface": "mcp_http_progressive_15_51",
                            "profile": "flagship_progressive",
                            "skills": ["ouranix_architect_survival", "ouranix_style_*"],
                            "telemetry_provenance": {"tokens": "uninstrumented", "tool_calls": "audit_jsonl_measured", "wall_sec": "stopwatch_measured"},
                        },
                        "arm_tcp": {
                            "interface": "pure_tcp_weak_14",
                            "profile": "weak",
                            "skills": ["ouranix_weak"],
                            "telemetry_provenance": {"tokens": "uninstrumented", "tool_calls": "script_regex_estimated", "wall_sec": "file_mtime_estimated"},
                        },
                    },
                    "runs": [
                        {
                            "agent_id": "arm_mcp",
                            "model": "m1",
                            "mode": "one_shot",
                            "task_id": "T01_canal_station",
                            "artifact": str(REPO_ROOT / "examples" / "eval_runs" / "gemini_4_neon_xhigh" / "T01_canal_station.litematic"),
                            "tool_calls": 49,
                            "wall_sec": 1005.32,
                        },
                        {
                            "agent_id": "arm_tcp",
                            "model": "m2",
                            "mode": "one_shot",
                            "task_id": "T01_canal_station",
                            "artifact": str(REPO_ROOT / "examples" / "canal_station_complex.litematic"),
                            "tool_calls": 30,
                            "wall_sec": 1428.0,
                        },
                    ],
                }),
                encoding="utf-8",
            )
            res = ea.evaluate_agent_runs(suite, manifest)
            self.assertFalse(res["apples_to_apples_stack"], "Different interface/profile/skills must set apples_to_apples_stack=False")
            by_id = {a["agent_id"]: a for a in res["arms"]}
            # T01_canal_station (Neon) has L0=False, L1=12/12 -> pure L1 full=1, combined L0+L1 full=0!
            self.assertEqual(by_id["arm_mcp"]["l0_pass_count"], 0)
            self.assertEqual(by_id["arm_mcp"]["l1_all_passed_count"], 1)
            self.assertEqual(by_id["arm_mcp"]["l1_full_pass_count"], 1)
            self.assertEqual(by_id["arm_mcp"]["l0_and_l1_full_pass_count"], 0)
            self.assertEqual(by_id["arm_mcp"]["interface"], "mcp_http_progressive_15_51")
            self.assertEqual(by_id["arm_tcp"]["interface"], "pure_tcp_weak_14")
            self.assertEqual(by_id["arm_tcp"]["l0_and_l1_full_pass_count"], 1)


if __name__ == "__main__":
    unittest.main()
