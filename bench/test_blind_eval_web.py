#!/usr/bin/env python3
"""Unit & live HTTP tests for scripts/blind_eval_web.py (L3 20-task blind voting server)."""

from __future__ import annotations

import http.cookiejar
import json
import sys
import tempfile
import threading
import unittest
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))
sys.path.insert(0, str(ROOT / "bench"))

import blind_eval_web as bew  # noqa: E402
import eval_agents  # noqa: E402


class TestBlindEvalWeb(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory(prefix="ouranix_blind_eval_test_")
        self.data_dir = Path(self.tmp.name)
        self.store = bew.BlindEvalStore(
            suite_dir=ROOT / "examples" / "tasks" / "suite_v1",
            runs_dir=ROOT / "examples" / "eval_runs",
            data_dir=self.data_dir,
            max_ballots_per_ip=2,
            rate_limit_votes_per_min=25,
            rate_limit_req_per_min=200,
            trust_proxy=False,
        )
        self.server = bew.create_server("127.0.0.1", 0, self.store)
        self.port = self.server.server_address[1]
        self.base = f"http://127.0.0.1:{self.port}"
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)
        self.thread.start()

    def tearDown(self) -> None:
        self.server.shutdown()
        self.server.server_close()
        self.thread.join(timeout=3)
        self.tmp.cleanup()

    def _new_browser(self) -> urllib.request.OpenerDirector:
        jar = http.cookiejar.CookieJar()
        return urllib.request.build_opener(urllib.request.HTTPCookieProcessor(jar))

    def _post_vote(
        self, opener: urllib.request.OpenerDirector, task_id: str, choice: str, reason: str = ""
    ) -> tuple[int, dict]:
        req = urllib.request.Request(
            f"{self.base}/api/vote",
            data=json.dumps({"task_id": task_id, "choice": choice, "reason": reason}).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        try:
            with opener.open(req, timeout=10) as resp:
                return resp.status, json.loads(resp.read().decode("utf-8"))
        except urllib.error.HTTPError as e:
            return e.code, json.loads(e.read().decode("utf-8"))

    def test_zero_label_leakage_20_tasks_and_image_tokens(self) -> None:
        browser = self._new_browser()
        html = browser.open(f"{self.base}/", timeout=10).read().decode("utf-8")
        js = browser.open(f"{self.base}/app.js", timeout=10).read().decode("utf-8")
        ballot_raw = browser.open(f"{self.base}/api/ballot", timeout=10).read().decode("utf-8")
        ballot = json.loads(ballot_raw)

        self.assertEqual(ballot["total_tasks"], 20)
        self.assertEqual(len(ballot["items"]), 20)
        self.assertEqual(ballot["arms_count"], 2)

        # Model names and folder slugs MUST NEVER leak into HTML, JS, or /api/ballot
        combined_surface = (html + "\n" + js + "\n" + ballot_raw).lower()
        for forbidden in ("gemini", "deepseek", "neon xhigh", "pure_tcp", "flagship"):
            self.assertNotIn(forbidden, combined_surface, f"Blind surface leaked {forbidden!r}!")

        # Scope disclosure must appear on the blind page without leaking arm names
        self.assertIn("product-configuration comparison", html.lower())

        # Opaque image tokens must serve real WebP (preferred) or PNG with no filename leakage
        first = ballot["items"][0]
        for url in (first["left_url"], first["right_url"]):
            with browser.open(f"{self.base}{url}", timeout=10) as resp:
                self.assertEqual(resp.status, 200)
                ctype = resp.headers.get("Content-Type")
                self.assertIn(ctype, ("image/webp", "image/png"))
                self.assertIsNone(resp.headers.get("Content-Disposition"))
                data = resp.read()
                if ctype == "image/webp":
                    self.assertTrue(data.startswith(b"RIFF") and data[8:12] == b"WEBP")
                else:
                    self.assertTrue(data.startswith(b"\x89PNG\r\n\x1a\n"))

        # Each arm's renders_blind/manifest.json must exist and list 20 verifiable renders
        for slug in ("deepseek_flash", "gemini_4_neon_xhigh"):
            mp = ROOT / "examples" / "eval_runs" / slug / "renders_blind" / "manifest.json"
            self.assertTrue(mp.is_file(), f"Missing {mp}")
            m = json.loads(mp.read_text(encoding="utf-8"))
            self.assertEqual(m["count"], 20)
            self.assertEqual(len(m["renders"]), 20)
            self.assertTrue(m.get("arm_artifacts_sha256"))
            self.assertTrue(m.get("render_command_template"))
            self.assertTrue(m.get("engine_version"))

    def test_one_vote_per_browser_ip_ballot_cap_privacy_and_eval_agents_roundtrip(self) -> None:
        # Browser 1 votes on T01 and T02; duplicate vote on T01 MUST fail with 409 ALREADY_VOTED
        b1 = self._new_browser()
        ballot1 = json.loads(b1.open(f"{self.base}/api/ballot", timeout=10).read().decode("utf-8"))
        t1 = ballot1["items"][0]["task_id"]
        t2 = ballot1["items"][1]["task_id"]

        st, body = self._post_vote(b1, t1, "left", "Cleaner skyline")
        self.assertEqual(st, 200)
        self.assertEqual(body["voted_count"], 1)

        st_dup, body_dup = self._post_vote(b1, t1, "right")
        self.assertEqual(st_dup, 409)
        self.assertEqual(body_dup["code"], "ALREADY_VOTED")

        st2, body2 = self._post_vote(b1, t2, "right")
        self.assertEqual(st2, 200)
        self.assertEqual(body2["voted_count"], 2)

        # Browser 2 (same IP, 2nd browser within max_ballots_per_ip=2) succeeds
        b2 = self._new_browser()
        b2.open(f"{self.base}/api/ballot", timeout=10).read()
        st_b2, _ = self._post_vote(b2, t1, "left")
        self.assertEqual(st_b2, 200)

        # Browser 3 (same IP, 3rd distinct cookie -> exceeds max_ballots_per_ip=2) MUST be blocked with 429 IP_BALLOT_LIMIT
        b3 = self._new_browser()
        b3.open(f"{self.base}/api/ballot", timeout=10).read()
        st_b3, body_b3 = self._post_vote(b3, t1, "left")
        self.assertEqual(st_b3, 429)
        self.assertEqual(body_b3["code"], "IP_BALLOT_LIMIT")

        # Raw IP MUST NEVER appear in votes.jsonl or public export
        disk_raw = (self.data_dir / "votes.jsonl").read_text(encoding="utf-8")
        self.assertNotIn("127.0.0.1", disk_raw)
        self.assertIn("ip_hash", disk_raw)

        exported = b1.open(f"{self.base}/api/export/votes.jsonl", timeout=10).read().decode("utf-8")
        self.assertNotIn("127.0.0.1", exported)
        self.assertNotIn("ip_hash", exported)

        # Exported JSONL must feed cleanly into bench/eval_agents.py --pairwise
        exp_path = self.data_dir / "exported_public.jsonl"
        exp_path.write_text(exported, encoding="utf-8")
        pw = eval_agents.analyze_blind_pairwise([exp_path])
        self.assertEqual(pw["total_comparisons"], 3)
        self.assertEqual(pw["unique_raters"], 2)
        self.assertEqual(len(pw["matchups"]), 1)

        # Live /api/results must agree with eval_agents
        res = json.loads(b1.open(f"{self.base}/api/results", timeout=10).read().decode("utf-8"))
        self.assertEqual(res["total_votes"], 3)
        self.assertEqual(res["unique_browsers"], 2)
        self.assertEqual(res["unique_ip_hashes"], 1)
        self.assertEqual(len(res["per_task"]), 20)

    def test_sliding_window_rate_limit_blocks_burst_with_429(self) -> None:
        # Spin up a tight-limit store (3 votes/min) to verify 429 RATE_LIMITED + Retry-After
        tight_dir = Path(self.tmp.name) / "tight"
        tight_store = bew.BlindEvalStore(
            suite_dir=ROOT / "examples" / "tasks" / "suite_v1",
            runs_dir=ROOT / "examples" / "eval_runs",
            data_dir=tight_dir,
            max_ballots_per_ip=5,
            rate_limit_votes_per_min=3,
            rate_limit_req_per_min=100,
        )
        srv = bew.create_server("127.0.0.1", 0, tight_store)
        p = srv.server_address[1]
        th = threading.Thread(target=srv.serve_forever, daemon=True)
        th.start()
        try:
            b = self._new_browser()
            ballot = json.loads(b.open(f"http://127.0.0.1:{p}/api/ballot", timeout=10).read().decode("utf-8"))
            statuses = []
            codes = []
            for i in range(4):
                tid = ballot["items"][i]["task_id"]
                req = urllib.request.Request(
                    f"http://127.0.0.1:{p}/api/vote",
                    data=json.dumps({"task_id": tid, "choice": "left"}).encode("utf-8"),
                    headers={"Content-Type": "application/json"},
                    method="POST",
                )
                try:
                    with b.open(req, timeout=10) as resp:
                        statuses.append(resp.status)
                        codes.append("OK")
                except urllib.error.HTTPError as e:
                    statuses.append(e.code)
                    codes.append(json.loads(e.read().decode("utf-8")).get("code"))
                    self.assertIsNotNone(e.headers.get("Retry-After"))
            self.assertEqual(statuses, [200, 200, 200, 429])
            self.assertEqual(codes[-1], "RATE_LIMITED")
        finally:
            srv.shutdown()
            srv.server_close()
            th.join(timeout=3)

    def test_standalone_mode_without_eval_agents_matches_bench_math(self) -> None:
        import shutil
        import subprocess
        import sys

        with tempfile.TemporaryDirectory(prefix="ouranix_blind_standalone_") as td:
            td_path = Path(td)
            votes_file = td_path / "votes.jsonl"
            sample_votes = [
                {"task_id": "T01_canal_station", "winner": "ArmA", "loser": "ArmB", "rater_id": "r1"},
                {"task_id": "T02_jiangnan_teahouse", "winner": "ArmB", "loser": "ArmA", "rater_id": "r1"},
                {"task_id": "T03_gothic_chapel", "winner": "ArmA", "loser": "ArmB", "rater_id": "r2"},
                {"task_id": "T04_mountain_watchtower", "winner": "ArmA", "loser": "ArmB", "rater_id": "r3"},
            ]
            votes_file.write_text("\n".join(json.dumps(v) for v in sample_votes) + "\n", encoding="utf-8")

            # Builtin standalone math MUST be bit-for-bit identical to bench/eval_agents.py
            self.assertEqual(
                bew._analyze_blind_pairwise_builtin([votes_file]),
                eval_agents.analyze_blind_pairwise([votes_file]),
            )

            # Copy ONLY blind_eval_web.py into an isolated folder with NO bench/eval_agents.py and import/run it
            isolated_script = td_path / "blind_eval_web.py"
            shutil.copy2(ROOT / "scripts" / "blind_eval_web.py", isolated_script)
            proc = subprocess.run(
                [
                    sys.executable,
                    "-I",
                    "-c",
                    (
                        "import importlib.util, json, pathlib; "
                        f"spec = importlib.util.spec_from_file_location('bew_iso', r'{isolated_script}'); "
                        "mod = importlib.util.module_from_spec(spec); spec.loader.exec_module(mod); "
                        "assert mod._eval_agents is None, 'expected standalone fallback'; "
                        f"res = mod.analyze_blind_pairwise([pathlib.Path(r'{votes_file}')]); "
                        "print(json.dumps(res, sort_keys=True))"
                    ),
                ],
                cwd=td,
                capture_output=True,
                text=True,
                check=True,
            )
            isolated_res = json.loads(proc.stdout.strip())
            self.assertEqual(isolated_res, eval_agents.analyze_blind_pairwise([votes_file]))


if __name__ == "__main__":
    unittest.main()
