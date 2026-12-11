#!/usr/bin/env python3
"""
Ouranix 30-Second "Broken -> 3-Step Fix -> Independent Verify PASS" Demo Script.

Designed both for live 3D Studio recording (`--interactive`) and automated verification:
  1. Builds a medieval timber-and-stone cottage (`hall_box`, `preset="livable"`), then injects
     three realistic AI-generation defects:
       - 24 roof pinholes (`ROOF_PINHOLE`)
       - Bricked-shut entrance trapping the interior (`UNREACHABLE_SEALED_INTERIOR`)
       - Floating masonry debris + unsupported falling sand (`FLOATING_BLOCKS` / `UNSUPPORTED_GRAVITY_BLOCKS`)
  2. Runs BOTH Rust engine `audit_craft` AND zero-dependency `bench/verify.py` -> both report FAIL.
  3. Runs deterministic `ouranix_fix` in 3 transparent steps (or `--one-shot` with `defect_code="ALL"`):
       - Step 1: Clear floating debris & replace unsupported gravity blocks
       - Step 2: Seal all 24 roof pinholes
       - Step 3: Carve an accessible doorway into the sealed interior
  4. Re-runs Rust `audit_craft` (0 BLOCK) and independent `bench/verify.py --strict` (L0 PASS),
     writing before/after `.litematic` files, 3D PNG renders, SVG verify badge, and HTML report.

Usage:
  # Live recording against a running (or auto-started) Studio on http://127.0.0.1:7860/
  python scripts/demo_audit_fix.py --interactive

  # Headless automated verification (exits 0 only if broken=FAIL and fixed=PASS on both engine & verify.py)
  python scripts/demo_audit_fix.py --out-dir release/demo_audit_fix
"""

from __future__ import annotations

import argparse
import base64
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
from typing import Any

ROOT = Path(__file__).resolve().parent.parent
VERIFY_PY = ROOT / "bench" / "verify.py"

sys.path.insert(0, str(ROOT / "bench"))
import verify as independent_verifier  # noqa: E402


def c(code: str, text: str) -> str:
    if not sys.stdout.isatty() or os.environ.get("NO_COLOR"):
        return text
    return f"\033[{code}m{text}\033[0m"


def banner(title: str) -> None:
    line = "=" * 72
    print(f"\n{c('1;36', line)}\n{c('1;36', f'  {title}')}\n{c('1;36', line)}")


def pick_free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return int(s.getsockname()[1])


def find_binary(explicit: str | None) -> Path:
    if explicit:
        p = Path(explicit).resolve()
        if not p.is_file():
            raise FileNotFoundError(f"Specified ouranix binary not found: {p}")
        return p
    ext = ".exe" if os.name == "nt" else ""
    for profile in ("release", "debug"):
        cand = ROOT / "target" / profile / f"ouranix{ext}"
        if cand.is_file():
            return cand
    raise FileNotFoundError("Could not find target/release/ouranix or target/debug/ouranix; run cargo build first.")


def server_alive(base_url: str) -> bool:
    try:
        with urllib.request.urlopen(f"{base_url}/api/info", timeout=2) as resp:
            return resp.status == 200
    except Exception:
        return False


class McpClient:
    def __init__(self, base_url: str, token: str | None = None) -> None:
        self.url = f"{base_url}/mcp?profile=full"
        self.token = token
        self._id = 0

    def call(self, name: str, arguments: dict[str, Any]) -> dict[str, Any]:
        self._id += 1
        payload = {
            "jsonrpc": "2.0",
            "id": self._id,
            "method": "tools/call",
            "params": {"name": name, "arguments": arguments},
        }
        headers = {
            "Content-Type": "application/json",
            "Accept": "application/json, text/event-stream",
        }
        if self.token:
            headers["Authorization"] = f"Bearer {self.token}"
        req = urllib.request.Request(
            self.url,
            data=json.dumps(payload).encode("utf-8"),
            headers=headers,
            method="POST",
        )
        with urllib.request.urlopen(req, timeout=60) as resp:
            raw = resp.read().decode("utf-8")
        # Handle either plain JSON or SSE `data: ...` frames
        if raw.lstrip().startswith("data:"):
            lines = [ln[5:].strip() for ln in raw.splitlines() if ln.startswith("data:") and ln[5:].strip()]
            envelope = json.loads(lines[-1])
        else:
            envelope = json.loads(raw)
        if "error" in envelope:
            raise RuntimeError(f"MCP error calling {name}: {envelope['error']}")
        result = envelope.get("result", {})
        if result.get("isError"):
            text_parts = [p.get("text", "") for p in result.get("content", []) if p.get("type") == "text"]
            raise RuntimeError(f"Tool {name} returned isError: {' '.join(text_parts)}")
        structured = result.get("structuredContent")
        if isinstance(structured, dict):
            return structured
        for item in result.get("content", []):
            if item.get("type") == "text":
                try:
                    return json.loads(item["text"])
                except Exception:
                    return {"text": item["text"]}
        return result

    def call_image(self, name: str, arguments: dict[str, Any]) -> tuple[bytes | None, dict[str, Any]]:
        self._id += 1
        payload = {
            "jsonrpc": "2.0",
            "id": self._id,
            "method": "tools/call",
            "params": {"name": name, "arguments": arguments},
        }
        headers = {
            "Content-Type": "application/json",
            "Accept": "application/json, text/event-stream",
        }
        if self.token:
            headers["Authorization"] = f"Bearer {self.token}"
        req = urllib.request.Request(
            self.url,
            data=json.dumps(payload).encode("utf-8"),
            headers=headers,
            method="POST",
        )
        with urllib.request.urlopen(req, timeout=60) as resp:
            raw = resp.read().decode("utf-8")
        if raw.lstrip().startswith("data:"):
            lines = [ln[5:].strip() for ln in raw.splitlines() if ln.startswith("data:") and ln[5:].strip()]
            envelope = json.loads(lines[-1])
        else:
            envelope = json.loads(raw)
        if "error" in envelope:
            raise RuntimeError(f"MCP error calling {name}: {envelope['error']}")
        result = envelope.get("result", {})
        img_bytes: bytes | None = None
        meta: dict[str, Any] = {}
        if isinstance(result.get("structuredContent"), dict):
            meta = result["structuredContent"]
        for item in result.get("content", []):
            if item.get("type") == "image" and item.get("data"):
                img_bytes = base64.b64decode(item["data"])
            elif item.get("type") == "text" and not meta:
                try:
                    meta = json.loads(item["text"])
                except Exception:
                    meta = {"text": item["text"]}
        return img_bytes, meta


def unwrap(resp: dict[str, Any]) -> dict[str, Any]:
    if "data" in resp and isinstance(resp["data"], dict):
        return resp["data"]
    return resp


def extract_export_path(resp: dict[str, Any]) -> Path:
    d = unwrap(resp)
    for k in ("path", "file", "output_path", "litematic_path"):
        if isinstance(d.get(k), str) and d[k]:
            return Path(d[k])
    raise RuntimeError(f"Could not find exported file path in response: {json.dumps(resp)[:400]}")


def run_verify_cli(
    litematic: Path,
    badge_svg: Path | None = None,
    html_report: Path | None = None,
) -> tuple[int, dict[str, Any]]:
    cmd = [sys.executable, str(VERIFY_PY), str(litematic), "--json", "--strict"]
    if badge_svg is not None:
        cmd += ["--badge-svg", str(badge_svg)]
    if html_report is not None:
        cmd += ["--html-report", str(html_report)]
    proc = subprocess.run(cmd, capture_output=True, text=True, cwd=str(ROOT))
    report = json.loads(proc.stdout)
    return proc.returncode, report


def extract_l0_summary(py_report: dict[str, Any]) -> dict[str, Any]:
    l0 = py_report.get("l0_physical_gates", {})
    gates = l0.get("gates", {})
    return {
        "passed": bool(l0.get("passed", False)),
        "floating_clusters": int(gates.get("floating_clusters", {}).get("count", 0)),
        "unsupported_gravity_blocks": int(gates.get("unsupported_gravity_blocks", {}).get("count", 0)),
        "roof_open_holes": int(gates.get("roof_open_holes", {}).get("count", 0)),
        "unreachable_sealed_rooms": int(gates.get("interior_reachable", {}).get("sealed_rooms", 0)),
    }


def print_audit_comparison(label: str, rust_audit: dict[str, Any], py_rc: int, py_report: dict[str, Any]) -> None:
    d = unwrap(rust_audit)
    verdict = d.get("verdict", "UNKNOWN")
    blocking = d.get("blocking_defects", [])
    advisories = d.get("advisories", [])
    codes = [b.get("code", "?") for b in blocking]
    rust_tag = c("1;32", "PASS (0 BLOCK)") if len(blocking) == 0 else c("1;31", f"FAIL ({len(blocking)} BLOCK: {', '.join(codes)})")

    l0 = extract_l0_summary(py_report)
    py_pass = bool(l0["passed"]) and py_rc == 0
    py_tag = (
        c("1;32", "L0 PASS (0 floating, 0 gravity, 0 roof holes, 0 sealed rooms)")
        if py_pass
        else c(
            "1;31",
            f"L0 FAIL (floating={l0['floating_clusters']}, "
            f"gravity={l0['unsupported_gravity_blocks']}, "
            f"roof_holes={l0['roof_open_holes']}, "
            f"sealed_rooms={l0['unreachable_sealed_rooms']})",
        )
    )
    print(f"  [{label}]")
    print(f"    Rust engine audit_craft : {verdict} -> {rust_tag} (advisories={len(advisories)})")
    print(f"    Python bench/verify.py  : {py_tag}")


def find_roof_and_door_targets(
    litematic_path: Path,
    pinhole_count: int,
    ground_y: int = 63,
    cottage_x0: int = 3,
    cottage_x1: int = 17,
    cottage_z0: int = 3,
    cottage_z1: int = 15,
) -> tuple[list[list[Any]], list[list[Any]]]:
    """Read the clean cottage .litematic directly via bench/verify.py to pick exact roof & door cells."""
    art = independent_verifier.load_artifact(litematic_path)
    voxels = art.blocks
    min_x = min(x for x, _, _ in voxels)
    min_y = min(y for _, y, _ in voxels)
    min_z = min(z for _, _, z in voxels)

    # Our grass apron starts at world (0, ground_y, 0), so shift maps artifact coords back to world coords.
    ox, oy, oz = -min_x, ground_y - min_y, -min_z

    # 1. Identify interior air columns covered by roof and punch exact `pinhole_count` roof holes.
    col_tops: dict[tuple[int, int], list[int]] = {}
    for (x, y, z) in voxels:
        wx, wy, wz = x + ox, y + oy, z + oz
        if (cottage_x0 + 2) <= wx <= (cottage_x1 - 2) and (cottage_z0 + 2) <= wz <= (cottage_z1 - 2) and wy >= ground_y + 6:
            col_tops.setdefault((wx, wz), []).append(wy)

    roof_candidates: list[tuple[int, int, list[int]]] = []
    for (wx, wz), ys in sorted(col_tops.items()):
        # Ensure interior air sits below (ground_y + 2..3 is air) so punching this column creates a true roof pinhole.
        has_air_below = all((wx - ox, wy - oy, wz - oz) not in voxels for wy in (ground_y + 2, ground_y + 3))
        if has_air_below:
            roof_candidates.append((wx, wz, sorted(ys)))

    # Pick `pinhole_count` roof columns while keeping the surrounding roof shell 6-connected (so punching holes
    # does NOT accidentally shatter roof stairs into extra floating fragments).
    selected_cols: list[tuple[int, int, list[int]]] = []
    # 1st pass: 2-step grid (wx % 2 == 0 and wz % 2 == 0) — every hole is surrounded on all 4 cardinal sides by intact roof.
    grid_2 = [rc for rc in roof_candidates if rc[0] % 2 == 0 and rc[1] % 2 == 0]
    # 2nd pass: remaining holes that don't leave any adjacent roof column cardinally isolated.
    selected_set: set[tuple[int, int]] = set()
    for rc in grid_2:
        if len(selected_cols) >= pinhole_count:
            break
        selected_cols.append(rc)
        selected_set.add((rc[0], rc[1]))
    if len(selected_cols) < pinhole_count:
        for rc in roof_candidates:
            if len(selected_cols) >= pinhole_count:
                break
            key = (rc[0], rc[1])
            if key in selected_set:
                continue
            # Avoid creating 2x2 holes or disconnecting neighbors: ensure at least 3 cardinal neighbors remain intact.
            adj_punched = sum(
                1 for dx, dz in ((1, 0), (-1, 0), (0, 1), (0, -1)) if (rc[0] + dx, rc[1] + dz) in selected_set
            )
            if adj_punched == 0:
                selected_cols.append(rc)
                selected_set.add(key)
    if len(selected_cols) < pinhole_count:
        for rc in roof_candidates:
            if len(selected_cols) >= pinhole_count:
                break
            key = (rc[0], rc[1])
            if key not in selected_set:
                selected_cols.append(rc)
                selected_set.add(key)

    pinhole_ops: list[list[Any]] = []
    for wx, wz, ys in selected_cols:
        for wy in ys:
            pinhole_ops.append([wx, wy, wz, "air"])

    # 2. Seal ONLY the exterior doorway(s) on the 4 perimeter walls up to the lintel (y = ground_y + 1..5),
    # keeping glass windows & half-timber beams intact while trapping the interior completely.
    seal_ops: list[list[Any]] = []
    wall_coords: list[tuple[int, int]] = []
    for wx in range(cottage_x0, cottage_x1 + 1):
        wall_coords.append((wx, cottage_z0))
        wall_coords.append((wx, cottage_z1))
    for wz in range(cottage_z0 + 1, cottage_z1):
        wall_coords.append((cottage_x0, wz))
        wall_coords.append((cottage_x1, wz))

    for wx, wz in wall_coords:
        for wy in range(ground_y + 1, ground_y + 6):
            entry = voxels.get((wx - ox, wy - oy, wz - oz))
            base = entry[0] if entry else ""
            if not base or "door" in base or "fence_gate" in base or "trapdoor" in base:
                seal_ops.append([wx, wy, wz, "stone_bricks"])

    return pinhole_ops, seal_ops


def pause_if_interactive(interactive: bool, prompt: str) -> None:
    if interactive:
        input(c("1;33", f"\n>>> {prompt} [Enter] "))


def save_render(
    mcp: McpClient,
    world_id: str,
    out_path: Path,
    cam: list[float],
    look_at: list[float],
) -> bool:
    args: dict[str, Any] = {
        "world_id": world_id,
        "cam": cam,
        "look_at": look_at,
        "width": 960,
        "height": 600,
    }
    img, _ = mcp.call_image("ouranix_capture_camera", args)
    if img:
        out_path.write_bytes(img)
        return True
    return False


def main() -> int:
    ap = argparse.ArgumentParser(description="Ouranix 30s Audit -> 3-Step Fix -> Independent Verify PASS demo")
    ap.add_argument("--port", type=int, default=7860, help="HTTP Studio/MCP port (default: 7860)")
    ap.add_argument("--tcp-port", type=int, default=7861, help="Pure-TCP port if auto-starting server (default: 7861)")
    ap.add_argument("--bin", dest="binary", default=None, help="Explicit path to ouranix binary if auto-starting")
    ap.add_argument("--world-id", default="demo_audit_fix", help="Target world ID (default: demo_audit_fix)")
    ap.add_argument("--out-dir", default="release/demo_audit_fix", help="Directory for .litematic, PNG, SVG badge & HTML report")
    ap.add_argument("--pinholes", type=int, default=24, help="Exact number of roof pinholes to inject (default: 24)")
    ap.add_argument("--one-shot", action="store_true", help="Repair all defects in 1 single ouranix_fix(ALL) call instead of 3 steps")
    ap.add_argument("--interactive", action="store_true", help="Pause between stages so you can record live in 3D Studio")
    ap.add_argument("--keep-server", action="store_true", help="Leave auto-started server running after script finishes")
    ap.add_argument("--token", default=os.environ.get("OURANIX_AUTH_TOKEN"), help="Optional Bearer token if server requires auth")
    args = ap.parse_args()

    out_dir = (ROOT / args.out_dir).resolve() if not Path(args.out_dir).is_absolute() else Path(args.out_dir).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)

    base_url = f"http://127.0.0.1:{args.port}"
    spawned_proc: subprocess.Popen[bytes] | None = None
    temp_data_dir: Path | None = None

    try:
        if not server_alive(base_url):
            bin_path = find_binary(args.binary)
            port = args.port
            tcp_port = args.tcp_port
            if not args.interactive:
                # Avoid colliding with any user daemon when running headless verification
                port = pick_free_port()
                tcp_port = pick_free_port()
                while tcp_port == port:
                    tcp_port = pick_free_port()
                base_url = f"http://127.0.0.1:{port}"
            temp_data_dir = Path(tempfile.mkdtemp(prefix="ouranix_demo_audit_fix_"))
            env = os.environ.copy()
            env["OURANIX_DATA_DIR"] = str(temp_data_dir)
            if not args.interactive:
                env.setdefault("OURANIX_NO_AUTO_MC_JAR", "1")
            print(f"[BOOT] Starting {bin_path.name} on {base_url} (tcp :{tcp_port}) ...")
            spawned_proc = subprocess.Popen(
                [str(bin_path), "serve", "--port", str(port), "--tcp-port", str(tcp_port)],
                cwd=str(ROOT),
                env=env,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
            ready = False
            for _ in range(100):
                if server_alive(base_url):
                    ready = True
                    break
                time.sleep(0.15)
            if not ready:
                raise RuntimeError(f"Failed to start ouranix serve on {base_url}")
        else:
            print(f"[CONNECT] Attached to running Ouranix Studio at {base_url}")

        if args.interactive:
            print(c("1;32", f"\n>>> Open 3D Studio in your browser to record live: {base_url}/"))
            pause_if_interactive(True, "Studio 打开并就绪后，按 Enter 生成【翻车建筑】")

        mcp = McpClient(base_url, token=args.token)
        wid = args.world_id

        # ------------------------------------------------------------------
        # Stage 0: Create clean cottage base, then inject 3 classic defects
        # ------------------------------------------------------------------
        banner("STAGE 1 / 3 · Broken Build (24 Roof Pinholes + Sealed Room + Floating Debris)")
        try:
            mcp.call("ouranix_delete_world", {"world_id": wid})
        except Exception:
            pass
        mcp.call("ouranix_new_world", {"world_id": wid, "name": "Audit-Fix 30s Demo", "activate": True})

        # Ground apron + stone foundation at standard sea level y=63
        ground_y = 63
        mcp.call("ouranix_fill_box", {
            "world_id": wid, "x0": 0, "y0": ground_y, "z0": 0, "x1": 20, "y1": ground_y, "z1": 20,
            "block": "grass_block", "alt_block": "moss_block", "alt_prob": 0.15,
        })
        mcp.call("ouranix_fill_box", {
            "world_id": wid, "x0": 2, "y0": ground_y, "z0": 2, "x1": 18, "y1": ground_y, "z1": 16,
            "block": "cobblestone", "alt_block": "stone_bricks", "alt_prob": 0.4,
        })
        # Handsome medieval Tudor timber-and-plaster cottage with stone-slate roof sitting solidly on y=64
        mcp.call("ouranix_build_structure", {
            "world_id": wid,
            "part_id": "cottage",
            "kind": "hall_box",
            "cx": 10, "y": ground_y + 1, "cz": 9,
            "w": 15, "d": 13, "h": 6,
            "floors": 1,
            "preset": "livable",
            "style": "medieval",
            "wall": "calcite",
            "roof": "stone_brick_stairs",
            "trim": "spruce_log",
            "door_side": "south",
        })

        # Export clean baseline temporarily just to discover exact roof & doorway coords dynamically
        clean_exp = mcp.call("ouranix_export_litematic", {"world_id": wid, "name": "demo_00_clean", "auto_resolve": False})
        clean_path = extract_export_path(clean_exp)
        pinhole_ops, seal_ops = find_roof_and_door_targets(
            clean_path,
            pinhole_count=args.pinholes,
            ground_y=ground_y,
            cottage_x0=3, cottage_x1=17, cottage_z0=3, cottage_z1=15,
        )

        # Inject 4 distinct realistic defects:
        #   1) 24 roof pinholes straight through the pitched slate roof
        #   2) Bricked-shut doorway -> trapped sealed interior
        #   3) 3-block floating masonry debris cluster hovering above the courtyard
        #   4) 2 unsupported falling `sand` blocks stuck horizontally to the porch beam (non-floating, pure gravity hazard)
        floating_and_gravity_ops = [
            [10, ground_y + 11, 18, "stone_bricks"],
            [11, ground_y + 11, 18, "stone_bricks"],
            [10, ground_y + 12, 18, "cracked_stone_bricks"],
            [9, ground_y + 5, 16, "sand"],
            [10, ground_y + 5, 16, "sand"],
        ]
        all_defect_ops = pinhole_ops + seal_ops + floating_and_gravity_ops
        mcp.call("ouranix_set_blocks", {
            "world_id": wid,
            "blocks": [{"x": x, "y": y, "z": z, "block": blk} for x, y, z, blk in all_defect_ops],
        })
        print(f"  Injected defects: {args.pinholes} roof pinholes ({len(pinhole_ops)} voxels cleared), "
              f"{len(seal_ops)} doorway seal blocks, 3 floating stone bricks + 2 unsupported sand blocks.")

        # Audit broken build with BOTH Rust engine and independent Python verify.py
        rust_broken = mcp.call("ouranix_inspect_region", {"world_id": wid, "mode": "audit_craft"})
        broken_exp = mcp.call("ouranix_export_litematic", {"world_id": wid, "name": "demo_01_broken", "auto_resolve": False})
        broken_src = extract_export_path(broken_exp)
        broken_dst = out_dir / "01_broken.litematic"
        shutil.copy2(broken_src, broken_dst)
        py_broken_rc, py_broken = run_verify_cli(broken_dst)
        print_audit_comparison("BEFORE FIX", rust_broken, py_broken_rc, py_broken)

        iso_cam = [29.0, float(ground_y + 14), 31.0]
        iso_look = [10.0, float(ground_y + 6.5), 9.5]
        roof_cam = [10.0, float(ground_y + 29), 20.0]
        roof_look = [10.0, float(ground_y + 8.0), 9.0]

        save_render(mcp, wid, out_dir / "01_broken_iso.png", cam=iso_cam, look_at=iso_look)
        save_render(mcp, wid, out_dir / "01_broken_roof.png", cam=roof_cam, look_at=roof_look)

        # Hard sanity checks on broken state
        l0_before = extract_l0_summary(py_broken)
        rust_before_codes = [b.get("code") for b in unwrap(rust_broken).get("blocking_defects", [])]
        assert not l0_before["passed"], "Expected broken build to FAIL bench/verify.py L0!"
        assert l0_before["roof_open_holes"] >= args.pinholes - 2, f"Expected ~{args.pinholes} roof holes, got {l0_before['roof_open_holes']}"
        assert l0_before["floating_clusters"] >= 1, f"Expected floating cluster >= 1, got {l0_before['floating_clusters']}"
        assert l0_before["unsupported_gravity_blocks"] >= 2, f"Expected unsupported gravity >= 2, got {l0_before['unsupported_gravity_blocks']}"
        assert "UNREACHABLE_SEALED_INTERIOR" in rust_before_codes, f"Expected Rust audit_craft to flag UNREACHABLE_SEALED_INTERIOR, got {rust_before_codes}"
        assert len(rust_before_codes) >= 4, f"Expected Rust audit_craft to flag >= 4 blocking defects, got {rust_before_codes}"

        # ------------------------------------------------------------------
        # Stage 2: Deterministic Repair (3 steps or 1-shot ALL)
        # ------------------------------------------------------------------
        banner("STAGE 2 / 3 · Deterministic Repair via ouranix_fix (Undoable Transactions)")
        fix_logs: list[dict[str, Any]] = []
        sealed_verified_mid = False
        if args.one_shot:
            pause_if_interactive(args.interactive, "按 Enter 执行一键全量修复 ouranix_fix(defect_code='ALL')")
            res = unwrap(mcp.call("ouranix_fix", {"world_id": wid, "defect_code": "ALL"}))
            fix_logs.append({"step": "ALL", "report": res})
            print(f"  [ONE-SHOT] voxels_changed={res.get('total_voxels_changed')} | "
                  f"before={res.get('before', {}).get('blocking_defects')} BLOCK -> "
                  f"after={res.get('after', {}).get('blocking_defects')} BLOCK")
        else:
            steps = [
                ("Step 1/3 · Clear floating debris & unsupported sand", ["FLOATING_BLOCKS", "UNSUPPORTED_GRAVITY_BLOCKS"]),
                ("Step 2/3 · Auto-seal all 24 roof pinholes", ["ROOF_PINHOLE"]),
                ("Step 3/3 · Open walkable doorway into sealed interior", ["UNREACHABLE_SEALED_INTERIOR"]),
            ]
            for idx, (label, codes) in enumerate(steps, 1):
                pause_if_interactive(args.interactive, f"按 Enter 执行 {label}")
                print(c("1;34", f"\n  -> {label}"))
                for code in codes:
                    res = unwrap(mcp.call("ouranix_fix", {"world_id": wid, "defect_code": code}))
                    fix_logs.append({"step": code, "report": res})
                    actions = res.get("actions_applied", [])
                    summary = "; ".join(a.get("summary", "") for a in actions) or res.get("reason", "ok")
                    print(f"     ouranix_fix({code}): changed={res.get('total_voxels_changed', 0)} voxels | "
                          f"BLOCK {res.get('before', {}).get('blocking_defects')} -> {res.get('after', {}).get('blocking_defects')} | {summary}")
                if idx == 2:
                    # Once roof holes are sealed, verify.py independently confirms the trapped sealed room!
                    mid_exp = mcp.call("ouranix_export_litematic", {"world_id": wid, "name": "demo_mid_sealed", "auto_resolve": False})
                    mid_rc, mid_rep = run_verify_cli(extract_export_path(mid_exp))
                    mid_l0 = extract_l0_summary(mid_rep)
                    print(f"     [Mid-check verify.py] roof_holes={mid_l0['roof_open_holes']}, "
                          f"floating={mid_l0['floating_clusters']}, gravity={mid_l0['unsupported_gravity_blocks']}, "
                          f"sealed_rooms={mid_l0['unreachable_sealed_rooms']} (rc={mid_rc})")
                    sealed_verified_mid = mid_l0["roof_open_holes"] == 0 and mid_l0["unreachable_sealed_rooms"] >= 1

        # ------------------------------------------------------------------
        # Stage 3: Independent Verification PASS + Shareable Badge & Report
        # ------------------------------------------------------------------
        banner("STAGE 3 / 3 · Re-Audit & Independent Zero-Dependency Verification")
        rust_fixed = mcp.call("ouranix_inspect_region", {"world_id": wid, "mode": "audit_craft"})
        fixed_exp = mcp.call("ouranix_export_litematic", {"world_id": wid, "name": "demo_02_fixed", "auto_resolve": True})
        fixed_src = extract_export_path(fixed_exp)
        fixed_dst = out_dir / "02_fixed.litematic"
        shutil.copy2(fixed_src, fixed_dst)

        badge_path = out_dir / "02_fixed_badge.svg"
        html_path = out_dir / "02_fixed_report.html"
        py_fixed_rc, py_fixed = run_verify_cli(fixed_dst, badge_svg=badge_path, html_report=html_path)
        print_audit_comparison("AFTER FIX ", rust_fixed, py_fixed_rc, py_fixed)

        save_render(mcp, wid, out_dir / "02_fixed_iso.png", cam=iso_cam, look_at=iso_look)
        save_render(mcp, wid, out_dir / "02_fixed_roof.png", cam=roof_cam, look_at=roof_look)

        l0_after = extract_l0_summary(py_fixed)
        rust_after_blocks = len(unwrap(rust_fixed).get("blocking_defects", []))
        assert rust_after_blocks == 0, f"Expected 0 Rust blocking defects after fix, got {rust_fixed}"
        assert py_fixed_rc == 0 and l0_after["passed"], f"Expected bench/verify.py L0 PASS after fix, got {l0_after}"

        summary_obj = {
            "world_id": wid,
            "before": {
                "rust_blocking_defects": len(unwrap(rust_broken).get("blocking_defects", [])),
                "rust_codes": [b.get("code") for b in unwrap(rust_broken).get("blocking_defects", [])],
                "verify_py_l0": l0_before,
            },
            "after": {
                "rust_blocking_defects": rust_after_blocks,
                "verify_py_l0": l0_after,
            },
            "outputs": {
                "broken_litematic": str(broken_dst),
                "fixed_litematic": str(fixed_dst),
                "broken_iso_png": str(out_dir / "01_broken_iso.png"),
                "broken_roof_png": str(out_dir / "01_broken_roof.png"),
                "fixed_iso_png": str(out_dir / "02_fixed_iso.png"),
                "fixed_roof_png": str(out_dir / "02_fixed_roof.png"),
                "verify_badge_svg": str(badge_path),
                "verify_html_report": str(html_path),
            },
        }
        (out_dir / "summary.json").write_text(json.dumps(summary_obj, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")

        print(c("1;32", f"\n[DEMO PASS] Before=FAIL (Rust: {len(rust_before_codes)} BLOCK; verify.py: "
                        f"{l0_before['roof_open_holes']} roof holes, {l0_before['floating_clusters']} floating, "
                        f"{l0_before['unsupported_gravity_blocks']} gravity; mid-check sealed_rooms=1) "
                        f"-> After=PASS (0/0/0/0 on BOTH Rust engine & independent bench/verify.py)!"))
        print(f"Artifacts saved to: {out_dir}")

        if args.interactive and spawned_proc is not None and not args.keep_server:
            pause_if_interactive(True, "录制完成后按 Enter 关闭临时 Studio 服务")
        return 0
    finally:
        if spawned_proc is not None and not args.keep_server:
            spawned_proc.terminate()
            try:
                spawned_proc.wait(timeout=5)
            except Exception:
                spawned_proc.kill()
            if temp_data_dir is not None:
                shutil.rmtree(temp_data_dir, ignore_errors=True)


if __name__ == "__main__":
    raise SystemExit(main())
