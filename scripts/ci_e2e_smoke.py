#!/usr/bin/env python3
"""
Fast Cross-Platform CI Live-Binary E2E Smoke Suite (`scripts/ci_e2e_smoke.py`).

Runs against the freshly built `ouranix` binary on Windows, macOS, and Linux in GitHub Actions:
  1. Boots `ouranix serve` in an isolated temp workspace under `OURANIX_NO_AUTO_MC_JAR=1` (zero Mojang assets).
  2. Verifies Studio (`/`), Manual (`/manual`), every committed JS file against the embedded response bytes,
     and strict zero-`'unsafe-inline'` `script-src` CSP.
  3. Verifies `/api/info` reports `atlas.is_fallback == true` and `audit.write_failures == 0`.
  4. Verifies MCP Streamable HTTP (`15` default progressive tools, `51` `?profile=full` tools, and `410 Gone` on retired `?profile=weak`).
  5. Executes the exact README 3-minute Pure-TCP quickstart build (`hall_box` + `parametric_roof` + trees),
     asserts `assert_craft_pass()`, and exports a valid `.litematic` file.
  6. Verifies structured `audit.jsonl` recorded the live tool calls with non-zero bytes.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))
from ouranix_tcp import OuranixTCP  # noqa: E402


def pick_free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return int(s.getsockname()[1])


def http_get(url: str) -> tuple[int, dict[str, str], bytes]:
    req = urllib.request.Request(url, method="GET")
    with urllib.request.urlopen(req, timeout=15) as resp:
        headers = {k.lower(): v for k, v in resp.headers.items()}
        return resp.status, headers, resp.read()


def verify_embedded_scripts(base_url: str) -> int:
    js_dir = ROOT / "web" / "js"
    names = sorted(script.relative_to(js_dir).as_posix() for script in js_dir.rglob("*.js"))
    required = {"ui_bindings.js", "manual.js", "studio.js", "client_jar_modal.js", "parts_history_panel.js", "task_wizard.js", "i18n.js", "i18n_en.js"}
    missing = required.difference(names)
    assert not missing, f"Missing frontend entry points: {sorted(missing)}"
    for name in names:
        url = f"{base_url}/js/{name}"
        code, headers, body = http_get(url)
        assert code == 200 and "application/javascript" in headers.get("content-type", ""), url
        if name in required:
            assert len(body) > 100, f"Failed to fetch /js/{name}"
        assert body == (js_dir / name).read_bytes(), f"Embedded bytes do not match /js/{name}"
    return len(names)


def mcp_post(url: str, payload: dict) -> dict:
    body = json.dumps(payload).encode("utf-8")
    req = urllib.request.Request(
        url,
        data=body,
        headers={
            "Content-Type": "application/json",
            "Accept": "application/json, text/event-stream",
        },
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=20) as resp:
        return json.loads(resp.read().decode("utf-8"))


def find_binary(explicit: str | None) -> Path:
    if explicit:
        p = Path(explicit).resolve()
        assert p.is_file(), f"Specified binary not found: {p}"
        return p
    ext = ".exe" if os.name == "nt" else ""
    for profile in ("debug", "release"):
        cand = ROOT / "target" / profile / f"ouranix{ext}"
        if cand.is_file():
            return cand
    raise FileNotFoundError("Could not find target/debug/ouranix or target/release/ouranix; run cargo build first")


def main() -> int:
    ap = argparse.ArgumentParser(description="Run fast live-binary CI E2E smoke test")
    ap.add_argument("--bin", dest="binary", default=None, help="Path to compiled ouranix binary")
    ap.add_argument("--expected-version", default=None, help="Require this MCP server version")
    args = ap.parse_args()

    bin_path = find_binary(args.binary)
    http_port = pick_free_port()
    tcp_port = pick_free_port()
    while tcp_port == http_port:
        tcp_port = pick_free_port()

    work_dir = Path(tempfile.mkdtemp(prefix="ouranix_ci_e2e_"))
    try:
        # Only the executable is staged: web and clean-room metadata must be embedded.
        staged_bin = work_dir / bin_path.name
        shutil.copy2(bin_path, staged_bin)
        launch_dir = work_dir / "unrelated launch directory"
        launch_dir.mkdir()
        env = os.environ.copy()
        for key in ("OURANIX_DATA_DIR", "OURANIX_WEB_DIR", "OURANIX_AUTH_TOKEN", "OURANOS_AUTH_TOKEN", "OURANIX_MC_JAR"):
            env.pop(key, None)
        env["OURANIX_NO_AUTO_MC_JAR"] = "1"
        proc = subprocess.Popen(
            [str(staged_bin), "serve", "--port", str(http_port), "--tcp-port", str(tcp_port)],
            cwd=str(launch_dir),
            env=env,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        try:
            # 1. Wait for server boot
            ready = False
            for _ in range(80):
                try:
                    code, _, _ = http_get(f"http://127.0.0.1:{http_port}/api/info")
                    if code == 200:
                        ready = True
                        break
                except Exception:
                    time.sleep(0.15)
            if not ready:
                proc.terminate()
                _, stderr = proc.communicate(timeout=10)
                raise AssertionError(f"ouranix failed to boot on :{http_port}: {stderr.decode(errors='ignore')}")

            # 2. Verify Studio HTML, Manual HTML, JS modules, and strict zero-unsafe-inline script CSP
            code, hdrs, idx_bytes = http_get(f"http://127.0.0.1:{http_port}/")
            assert code == 200 and b"Ouranix Studio" in idx_bytes
            csp = hdrs.get("content-security-policy", "")
            assert "script-src 'self' 'sha256-" in csp and "script-src 'self' 'unsafe-inline'" not in csp, (
                f"Expected strict script-src CSP without 'unsafe-inline', got: {csp}"
            )
            assert hdrs.get("x-content-type-options") == "nosniff"
            assert hdrs.get("x-frame-options") == "DENY"

            code_m, _, man_bytes = http_get(f"http://127.0.0.1:{http_port}/manual")
            assert code_m == 200 and b"js/manual.js" in man_bytes

            js_count = verify_embedded_scripts(f"http://127.0.0.1:{http_port}")

            # 3. Verify /api/info clean-room fallback + audit health
            _, _, info_raw = http_get(f"http://127.0.0.1:{http_port}/api/info")
            info = json.loads(info_raw.decode("utf-8"))
            assert info["atlas"]["is_fallback"] is True, f"Expected clean-room fallback: {info['atlas']}"
            assert info["audit"]["write_failures"] == 0, f"Expected 0 audit failures: {info['audit']}"

            # 4. Verify MCP default progressive (15) vs explicit full (51) vs weak (14 + kind.enum)
            init_r = mcp_post(
                f"http://127.0.0.1:{http_port}/mcp",
                {
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "initialize",
                    "params": {"protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": {"name": "ci", "version": "1"}},
                },
            )
            assert init_r["result"]["serverInfo"]["name"] == "ouranix"
            assert init_r["result"]["serverInfo"]["profile"] == "progressive", f"Expected default progressive profile: {init_r}"
            assert init_r["result"]["serverInfo"].get("contract_version") == "1.6.0", init_r
            assert info.get("contract_version") == "1.6.0", info
            if args.expected_version:
                assert init_r["result"]["serverInfo"]["version"] == args.expected_version

            prog_tools = mcp_post(
                f"http://127.0.0.1:{http_port}/mcp",
                {"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}},
            )["result"]["tools"]
            full_tools = mcp_post(
                f"http://127.0.0.1:{http_port}/mcp?profile=full",
                {"jsonrpc": "2.0", "id": 3, "method": "tools/list", "params": {}},
            )["result"]["tools"]
            assert len(prog_tools) == 15, f"Expected 15 default progressive tools, got {len(prog_tools)}"
            assert len(full_tools) >= 51, f"Expected >=51 full tools, got {len(full_tools)}"
            # Retired `?profile=weak` must return HTTP 410 Gone with migration guidance
            weak_req = urllib.request.Request(
                f"http://127.0.0.1:{http_port}/mcp?profile=weak",
                data=json.dumps({"jsonrpc": "2.0", "id": 4, "method": "tools/list", "params": {}}).encode("utf-8"),
                headers={"Content-Type": "application/json", "Accept": "application/json"},
            )
            try:
                with urllib.request.urlopen(weak_req, timeout=15) as _:
                    raise AssertionError("POST /mcp?profile=weak must return HTTP 410 Gone, not 200")
            except urllib.error.HTTPError as exc:
                assert exc.code == 410, f"Expected HTTP 410 on ?profile=weak, got {exc.code}"
                gone_body = json.loads(exc.read().decode("utf-8"))
                assert gone_body["error"]["code"] == "PROFILE_WEAK_REMOVED", gone_body
                assert gone_body["error"]["migration"]["profile"] == "progressive", gone_body
            full_tools_str = json.dumps(full_tools, ensure_ascii=False)
            assert "include_score" not in full_tools_str, "MCP schema must NEVER expose include_score"
            assert "craft_score" not in full_tools_str and "craft_grade" not in full_tools_str, "MCP schema must NEVER mention craft_score/craft_grade"
            # Stage A1 contract assertions: annotations, outputSchema, no top-level oneOf/$ref, <=2KB single-kind discovery, structuredContent
            for t in full_tools:
                assert isinstance(t.get("annotations"), dict), f"Missing annotations on {t['name']}"
                for bad_kw in ("oneOf", "$ref", "allOf", "anyOf"):
                    assert bad_kw not in t["inputSchema"], f"Top-level {bad_kw} forbidden on {t['name']}"
                if t["name"] != "ouranix_capture_camera":
                    assert isinstance(t.get("outputSchema"), dict) and t["outputSchema"].get("type") == "object", f"Missing object outputSchema on {t['name']}"
            disc_sub = mcp_post(
                f"http://127.0.0.1:{http_port}/mcp",
                {"jsonrpc": "2.0", "id": 41, "method": "tools/call", "params": {"name": "ouranix_discover_tools", "arguments": {"tool": "ouranix_build_structure", "kind": "east_asian_roof"}}},
            )["result"]
            assert isinstance(disc_sub.get("structuredContent"), dict), f"Missing structuredContent: {disc_sub}"
            disc_txt = disc_sub["content"][0]["text"]
            assert len(disc_txt.encode("utf-8")) <= 2048, f"Single-kind discovery exceeded 2KB: {len(disc_txt)}B"
            disc_j = disc_sub["structuredContent"]
            assert disc_j.get("kind") == "east_asian_roof" and isinstance(disc_j.get("example"), dict), disc_j

            # Stage A2 live MutationEnvelope E2E: dry_run preview -> op_id commit -> op_id replay -> conflict -> revision_conflict -> dry_run_unsupported
            dry_r = mcp_post(
                f"http://127.0.0.1:{http_port}/mcp?world=ci_mut",
                {"jsonrpc": "2.0", "id": 42, "method": "tools/call", "params": {"name": "ouranix_fill_box", "arguments": {"op_id": "ci-op-1", "dry_run": True, "x0": 0, "y0": 64, "z0": 0, "x1": 1, "y1": 65, "z1": 1, "block": "stone_bricks"}}},
            )["result"]
            assert dry_r["structuredContent"]["dry_run"] is True and dry_r["structuredContent"]["would_write_blocks"] == 8, dry_r
            commit_r = mcp_post(
                f"http://127.0.0.1:{http_port}/mcp?world=ci_mut",
                {"jsonrpc": "2.0", "id": 43, "method": "tools/call", "params": {"name": "ouranix_fill_box", "arguments": {"op_id": "ci-op-1", "x0": 0, "y0": 64, "z0": 0, "x1": 1, "y1": 65, "z1": 1, "block": "stone_bricks"}}},
            )["result"]
            assert commit_r["structuredContent"]["replayed"] is False, commit_r
            replay_r = mcp_post(
                f"http://127.0.0.1:{http_port}/mcp?world=ci_mut",
                {"jsonrpc": "2.0", "id": 44, "method": "tools/call", "params": {"name": "ouranix_fill_box", "arguments": {"op_id": "ci-op-1", "x0": 0, "y0": 64, "z0": 0, "x1": 1, "y1": 65, "z1": 1, "block": "stone_bricks"}}},
            )["result"]
            assert replay_r["structuredContent"]["replayed"] is True, replay_r
            conf_r = mcp_post(
                f"http://127.0.0.1:{http_port}/mcp?world=ci_mut",
                {"jsonrpc": "2.0", "id": 45, "method": "tools/call", "params": {"name": "ouranix_fill_box", "arguments": {"op_id": "ci-op-1", "x0": 0, "y0": 64, "z0": 0, "x1": 1, "y1": 65, "z1": 1, "block": "oak_planks"}}},
            )["result"]
            assert conf_r.get("isError") is True and conf_r["error"]["code"] == "OP_ID_CONFLICT", conf_r
            assert "ouranix_fill_box" in conf_r["error"].get("where", "") and "#errors" in conf_r["error"].get("doc_url", ""), conf_r
            rev_r = mcp_post(
                f"http://127.0.0.1:{http_port}/mcp?world=ci_mut",
                {"jsonrpc": "2.0", "id": 46, "method": "tools/call", "params": {"name": "ouranix_fill_box", "arguments": {"op_id": "ci-op-2", "expected_revision": 999999, "x0": 2, "y0": 64, "z0": 0, "x1": 2, "y1": 64, "z1": 0, "block": "stone_bricks"}}},
            )["result"]
            assert rev_r.get("isError") is True and rev_r["error"]["code"] == "REVISION_CONFLICT", rev_r
            unsup_r = mcp_post(
                f"http://127.0.0.1:{http_port}/mcp?world=ci_mut",
                {"jsonrpc": "2.0", "id": 47, "method": "tools/call", "params": {"name": "ouranix_export_litematic", "arguments": {"name": "ci_mut", "dry_run": True}}},
            )["result"]
            assert unsup_r.get("isError") is True and unsup_r["error"]["code"] == "DRY_RUN_UNSUPPORTED", unsup_r

            # 5. Execute exact README 3-minute Pure-TCP quickstart & verify assert_craft_pass + export!
            with OuranixTCP("127.0.0.1", tcp_port, world="ci_quickstart") as c:
                pal = c.palette_harmony("#8C5A3C", harmony="analogous")["data"]
                c.pipe([
                    {"op": "sculpt_terrain", "part_id": "site", "args": {"cx": 0, "cz": 0, "rx": 24, "rz": 24, "profile": "flat", "base_y": 64}},
                    {"op": "build_structure", "part_id": "hall", "args": {"kind": "hall_box", "cx": 0, "y": 64, "cz": 0, "w": 15, "h": 11, "d": 13, "wall": pal["wall_ramp"][0], "trim": pal["trim"], "porch_side": "south", "jetty": True}},
                    {"op": "build_structure", "part_id": "roof", "args": {"kind": "parametric_roof", "cx": 0, "y": "@hall.roof_y", "cz": 0, "w": 17, "d": 15, "h": 7, "block": pal["roof"], "profile": "concave"}},
                    {"op": "build_structure", "part_id": "tree_e", "args": {"kind": "tree", "x": 14, "y": 65, "z": 10, "species": "oak", "height": 9}},
                    {"op": "build_structure", "part_id": "tree_w", "args": {"kind": "tree", "x": -14, "y": 65, "z": -8, "species": "birch", "height": 8}},
                ])
                craft_res = c.assert_craft_pass()
                assert "defect_budget" in craft_res and isinstance(craft_res["defect_budget"].get("summary"), str), craft_res
                for forbidden_k in ("craft_score", "craft_grade", "quality_score", "structural_score"):
                    assert forbidden_k not in craft_res, f"Default audit_craft must not emit {forbidden_k}: {craft_res}"
                exp = c.export("ci_quickstart", "litematic", check=True)
                assert exp.get("ok") is True, f"Quickstart litematic export failed: {exp}"

            # 5b. Independently verify the exported .litematic artifact via stdlib-only bench/verify.py
            lit_files = sorted((work_dir / "exports").glob("*.litematic"))
            assert lit_files, f"Expected exported .litematic under {work_dir / 'exports'}"
            v_proc = subprocess.run(
                [sys.executable, str(ROOT / "bench" / "verify.py"), str(lit_files[0]), "--json", "--strict"],
                cwd=str(ROOT),
                capture_output=True,
                text=True,
                check=False,
            )
            assert v_proc.returncode == 0, f"Independent bench/verify.py failed on live export: {v_proc.stdout}\n{v_proc.stderr}"
            v_data = json.loads(v_proc.stdout)
            assert v_data["formats_all_valid"] is True and v_data["l0_physical_gates"]["passed"] is True, v_data

            # 5c. Verify engine-side design_choice (draft -> ask -> answer -> duplicate conflict)
            dc_draft = mcp_post(
                f"http://127.0.0.1:{http_port}/mcp?world=ci_quickstart",
                {
                    "jsonrpc": "2.0", "id": 5, "method": "tools/call",
                    "params": {
                        "name": "ouranix_design_choice",
                        "arguments": {
                            "action": "draft",
                            "group": "ci_roof_test",
                            "count": 2,
                            "axes": ["roof_profile"],
                            "render_thumbs": True,
                            "spec": {
                                "kind": "parametric_roof",
                                "cx": 0, "y": 75, "cz": 0, "w": 17, "d": 15, "h": 7,
                                "roof": "deepslate_tiles", "trim": "spruce_planks",
                            },
                        },
                    },
                },
            )
            draft_body = json.loads(dc_draft["result"]["content"][0]["text"])
            assert draft_body["ok"] is True and draft_body["count"] == 2, draft_body
            assert draft_body.get("recommended_variant_id") is None, f"Decision draft must be neutral (no hidden recommendation): {draft_body}"
            dc_ask = mcp_post(
                f"http://127.0.0.1:{http_port}/mcp?world=ci_quickstart",
                {
                    "jsonrpc": "2.0", "id": 6, "method": "tools/call",
                    "params": {
                        "name": "ouranix_design_choice",
                        "arguments": {
                            "action": "ask",
                            "group": "ci_roof_test",
                            "prompt": "CI Roof Choice?",
                            "task_id": "T01_canal_station",
                            "agent_id": "ci_smoke",
                            "round": 1,
                        },
                    },
                },
            )
            ask_body = json.loads(dc_ask["result"]["content"][0]["text"])
            assert ask_body["ok"] is True and ask_body["fallback"] is True, ask_body
            assert ask_body.get("recommended_variant_id") is None, f"Decision ask must be neutral: {ask_body}"
            dec_id = ask_body["decision_id"]
            dc_ans = mcp_post(
                f"http://127.0.0.1:{http_port}/mcp?world=ci_quickstart",
                {
                    "jsonrpc": "2.0", "id": 7, "method": "tools/call",
                    "params": {
                        "name": "ouranix_design_choice",
                        "arguments": {"action": "answer", "decision_id": dec_id, "choice": 1, "by": "human_chat"},
                    },
                },
            )
            ans_body = json.loads(dc_ans["result"]["content"][0]["text"])
            assert ans_body["ok"] is True and ans_body["status"] == "answered", ans_body
            # Second answer on the same decision_id MUST fail idempotently with DECISION_ALREADY_ANSWERED
            dc_dup = mcp_post(
                f"http://127.0.0.1:{http_port}/mcp?world=ci_quickstart",
                {
                    "jsonrpc": "2.0", "id": 8, "method": "tools/call",
                    "params": {
                        "name": "ouranix_design_choice",
                        "arguments": {"action": "answer", "decision_id": dec_id, "choice": 2, "by": "human_studio"},
                    },
                },
            )
            assert dc_dup["result"].get("isError") is True and dc_dup["result"]["error"]["code"] == "DECISION_ALREADY_ANSWERED", dc_dup

            # 5d. Verify Schema v2 preference telemetry endpoint (`GET /api/decisions/choices`)
            ch_code, _, ch_body = http_get(f"http://127.0.0.1:{http_port}/api/decisions/choices?task_id=T01_canal_station")
            assert ch_code == 200, f"GET /api/decisions/choices returned {ch_code}"
            ch_json = json.loads(ch_body.decode("utf-8"))
            assert ch_json["ok"] is True and ch_json["summary"]["total_decisions"] >= 1, ch_json
            assert ch_json["summary"]["pairwise_pairs"] >= 1, ch_json
            assert ch_json["entries"][0].get("schema_version") == 2, ch_json
            assert ch_json["entries"][0].get("task_id") == "T01_canal_station", ch_json
            ch_nd_code, ch_nd_hdr, ch_nd_body = http_get(
                f"http://127.0.0.1:{http_port}/api/decisions/choices?format=jsonl"
            )
            assert ch_nd_code == 200 and "application/x-ndjson" in ch_nd_hdr.get("content-type", ""), ch_nd_hdr
            assert len(ch_nd_body.decode("utf-8").strip().splitlines()) >= 1

            # 5e. Stage B E2E: hall_box(preset="livable") + 5-min interactive tutorial (load -> change_roof -> open_window -> export)
            liv_r = mcp_post(
                f"http://127.0.0.1:{http_port}/mcp?world=ci_livable",
                {
                    "jsonrpc": "2.0", "id": 48, "method": "tools/call",
                    "params": {
                        "name": "ouranix_build_structure",
                        "arguments": {"kind": "hall_box", "preset": "livable", "cx": 0, "y": 64, "cz": 0, "part_id": "starter_house"},
                    },
                },
            )["result"]
            assert liv_r.get("isError") is not True, liv_r
            liv_sc = liv_r.get("structuredContent") or json.loads(liv_r["content"][0]["text"])
            assert "defaults_applied" in json.dumps(liv_sc, ensure_ascii=False), liv_sc

            tut_init = mcp_post(f"http://127.0.0.1:{http_port}/api/wizard/tutorial", {"create_new_world": True})
            assert tut_init.get("ok") is True and tut_init["report"]["blocking_defects"] == 0, tut_init
            tut_wid = tut_init["world_id"]
            tut_s1 = mcp_post(f"http://127.0.0.1:{http_port}/api/wizard/tutorial_step", {"world_id": tut_wid, "step": "change_roof"})
            assert tut_s1.get("ok") is True and tut_s1["report"]["blocking_defects"] == 0, tut_s1
            tut_s2 = mcp_post(f"http://127.0.0.1:{http_port}/api/wizard/tutorial_step", {"world_id": tut_wid, "step": "open_window"})
            assert tut_s2.get("ok") is True and tut_s2["report"]["blocking_defects"] == 0, tut_s2
            tut_exp = mcp_post(f"http://127.0.0.1:{http_port}/api/export_litematic", {"world_id": tut_wid, "name": "ci_tutorial_teahouse"})
            assert "litematic" in tut_exp and tut_exp["litematic"]["size_kb"] > 0, tut_exp

            # 5f. Stage B CLI E2E: `ouranix connect --agent later --smoke` (0-GPU, 0-client-JAR, <=60s, 0 blocking defects)
            smoke_data_dir = work_dir / "connect_smoke_data"
            smoke_env = dict(env)
            smoke_env["OURANIX_NO_AUTO_MC_JAR"] = "1"
            t_smoke_0 = time.time()
            sm_proc = subprocess.run(
                [str(staged_bin), "connect", "--agent", "later", "--smoke", "--skills", "false", "--data-dir", str(smoke_data_dir)],
                cwd=str(launch_dir),
                env=smoke_env,
                capture_output=True,
                text=True,
                timeout=60,
                check=False,
            )
            smoke_secs = time.time() - t_smoke_0
            assert sm_proc.returncode == 0, f"connect --smoke failed ({smoke_secs:.1f}s): {sm_proc.stdout}\n{sm_proc.stderr}"
            assert smoke_secs <= 60.0, f"connect --smoke took too long: {smoke_secs:.1f}s"
            assert list((smoke_data_dir / "exports").glob("starter_first_house*.litematic")), "Missing smoke .litematic"
            assert (smoke_data_dir / "exports" / "starter_first_house.png").is_file(), "Missing smoke .png"
            assert (smoke_data_dir / "projects" / "starter_first_house.ouranix").is_file(), "Missing smoke .ouranix"

            # 6. Verify structured audit.jsonl captured calls (including dry_run & replayed status)
            audit_p = work_dir / "audit.jsonl"
            assert audit_p.is_file() and audit_p.stat().st_size > 0, "Expected non-empty audit.jsonl"
            audit_txt = audit_p.read_text(encoding="utf-8", errors="ignore")
            assert '"dry_run":true' in audit_txt and '"status":"dry_run"' in audit_txt, "audit.jsonl missing dry_run record"
            assert '"replayed":true' in audit_txt and '"status":"replayed"' in audit_txt, "audit.jsonl missing replayed record"
            assert not (work_dir / "web").exists(), "Embedded frontend must not need extraction"
            assert (work_dir / "assets" / "atlas_meta.json").is_file(), "Missing seeded metadata"
            assert not any(launch_dir.iterdir()), "Portable runtime polluted the launch directory"
            for endpoint, content_type in (("/studio.css", "text/css"), ("/vendor/three.module.min.js", "application/javascript"), ("/vendor/OrbitControls.js", "application/javascript")):
                code, headers, body = http_get(f"http://127.0.0.1:{http_port}{endpoint}")
                assert code == 200 and content_type in headers["content-type"] and len(body) > 100

            print(
                f"[CI E2E PASS] Live binary verified (strict CSP, {js_count} embedded JS files, MCP 15/51/410-weak, "
                f"design_choice draft->ask->answer+idempotent, quickstart + bench/verify.py, audit.jsonl={audit_p.stat().st_size}B)"
            )
            return 0
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=3)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()
    finally:
        shutil.rmtree(work_dir, ignore_errors=True)


if __name__ == "__main__":
    raise SystemExit(main())
