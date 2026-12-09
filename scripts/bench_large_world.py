#!/usr/bin/env python3
"""
Reproducible Large-World & GPU-vs-CPU Benchmark Suite (`scripts/bench_large_world.py`).

Measures real end-to-end performance of a compiled Ouranix release binary across:
  1. 1M-block & 10M-block worlds:
       - Build/populate time, peak RSS RAM, incremental 65K-block edit + Undo RAM delta,
       - Audit time (`audit_craft` on arch bounds + `stats`),
       - `.ouranix` save & cold reload time + file size,
       - `.litematic`, `.schem`, and `.mca` export times & sizes.
  2. GPU vs `--no-gpu` CPU Rayon fallback comparison:
       - `sculpt_terrain` (256x256), `erode_terrain` (80k droplets),
       - `1280x720` `capture_camera` (`vanilla` & `cinematic`), and `/api/minimap.png`.
  3. Multi-version export compatibility (`1.20.1` / `1.21.11` / `26.3`) with independent
     `bench/verify.py` binary validation.

NOTE: The 10M-block benchmark is intentionally NOT part of CI (run manually / monthly).

Usage:
    python scripts/bench_large_world.py --bin target/release/ouranix.exe --scales 1m,10m --out examples/large_world_benchmark.json
"""

from __future__ import annotations

import argparse
import ctypes
import datetime
import json
import os
import platform
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent.parent


def pick_free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return int(s.getsockname()[1])


def get_process_memory_mb(pid: int) -> tuple[float, float]:
    """Return `(current_rss_mb, peak_rss_mb)` using pure stdlib OS APIs."""
    if sys.platform == "win32":
        class PROCESS_MEMORY_COUNTERS(ctypes.Structure):
            _fields_ = [
                ("cb", ctypes.c_ulong),
                ("PageFaultCount", ctypes.c_ulong),
                ("PeakWorkingSetSize", ctypes.c_size_t),
                ("WorkingSetSize", ctypes.c_size_t),
                ("QuotaPeakPagedPoolUsage", ctypes.c_size_t),
                ("QuotaPagedPoolUsage", ctypes.c_size_t),
                ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t),
                ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
                ("PagefileUsage", ctypes.c_size_t),
                ("PeakPagefileUsage", ctypes.c_size_t),
            ]

        PROCESS_QUERY_LIMITED_INFORMATION = 0x1000
        PROCESS_VM_READ = 0x0010
        k32 = ctypes.windll.kernel32
        psapi = ctypes.windll.psapi
        h = k32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, False, pid)
        if not h:
            return (0.0, 0.0)
        try:
            pmc = PROCESS_MEMORY_COUNTERS()
            pmc.cb = ctypes.sizeof(pmc)
            if psapi.GetProcessMemoryInfo(h, ctypes.byref(pmc), pmc.cb):
                return (
                    round(pmc.WorkingSetSize / (1024 * 1024), 2),
                    round(pmc.PeakWorkingSetSize / (1024 * 1024), 2),
                )
            return (0.0, 0.0)
        finally:
            k32.CloseHandle(h)
    else:
        status_p = Path(f"/proc/{pid}/status")
        if status_p.is_file():
            rss = peak = 0.0
            for line in status_p.read_text(encoding="utf-8", errors="ignore").splitlines():
                if line.startswith("VmRSS:"):
                    rss = int(line.split()[1]) / 1024.0
                elif line.startswith("VmHWM:"):
                    peak = int(line.split()[1]) / 1024.0
            return (round(rss, 2), round(peak, 2))
        return (0.0, 0.0)


def get_system_ram_gb() -> float:
    if sys.platform == "win32":
        class MEMORYSTATUSEX(ctypes.Structure):
            _fields_ = [
                ("dwLength", ctypes.c_ulong),
                ("dwMemoryLoad", ctypes.c_ulong),
                ("ullTotalPhys", ctypes.c_ulonglong),
                ("ullAvailPhys", ctypes.c_ulonglong),
                ("ullTotalPageFile", ctypes.c_ulonglong),
                ("ullAvailPageFile", ctypes.c_ulonglong),
                ("ullTotalVirtual", ctypes.c_ulonglong),
                ("ullAvailVirtual", ctypes.c_ulonglong),
                ("ullAvailExtendedVirtual", ctypes.c_ulonglong),
            ]

        st = MEMORYSTATUSEX()
        st.dwLength = ctypes.sizeof(st)
        if ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(st)):
            return round(st.ullTotalPhys / (1024**3), 1)
    else:
        try:
            for line in Path("/proc/meminfo").read_text(encoding="utf-8").splitlines():
                if line.startswith("MemTotal:"):
                    return round(int(line.split()[1]) / (1024 * 1024), 1)
        except OSError:
            pass
    return 0.0


def http_get_json(url: str, timeout: float = 120.0) -> dict[str, Any]:
    with urllib.request.urlopen(url, timeout=timeout) as r:
        return json.loads(r.read().decode("utf-8"))


def http_get_bytes(url: str, timeout: float = 120.0) -> bytes:
    with urllib.request.urlopen(url, timeout=timeout) as r:
        return r.read()


class BenchServer:
    def __init__(self, bin_path: Path, data_dir: Path, no_gpu: bool = False) -> None:
        self.bin_path = bin_path
        self.data_dir = data_dir
        self.no_gpu = no_gpu
        self.http_port = pick_free_port()
        self.tcp_port = pick_free_port()
        while self.tcp_port == self.http_port:
            self.tcp_port = pick_free_port()
        self.proc: subprocess.Popen[bytes] | None = None
        self._req_id = 1

    def __enter__(self) -> "BenchServer":
        env = os.environ.copy()
        for k in ("OURANIX_AUTH_TOKEN", "OURANOS_AUTH_TOKEN", "OURANIX_MC_JAR"):
            env.pop(k, None)
        env["OURANIX_NO_AUTO_MC_JAR"] = "1"
        env["OURANIX_NO_BROWSER"] = "1"
        cmd = [
            str(self.bin_path),
            "serve",
            "--port",
            str(self.http_port),
            "--tcp-port",
            str(self.tcp_port),
            "--data-dir",
            str(self.data_dir),
        ]
        if self.no_gpu:
            cmd.append("--no-gpu")
        self.proc = subprocess.Popen(cmd, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        deadline = time.time() + 30.0
        while time.time() < deadline:
            try:
                info = http_get_json(f"http://127.0.0.1:{self.http_port}/api/info", timeout=2.0)
                if info.get("world_id"):
                    return self
            except Exception:
                time.sleep(0.15)
        self.stop()
        raise RuntimeError(f"Ouranix server failed to boot on port {self.http_port}")

    def stop(self) -> None:
        if self.proc is not None:
            self.proc.terminate()
            try:
                self.proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                self.proc.wait()
            self.proc = None

    def __exit__(self, *_: Any) -> None:
        self.stop()

    @property
    def pid(self) -> int:
        assert self.proc is not None
        return self.proc.pid

    def mcp_call(self, world: str, tool: str, arguments: dict[str, Any], timeout: float = 300.0) -> tuple[float, dict[str, Any]]:
        self._req_id += 1
        payload = json.dumps(
            {
                "jsonrpc": "2.0",
                "id": self._req_id,
                "method": "tools/call",
                "params": {"name": tool, "arguments": arguments},
            }
        ).encode("utf-8")
        req = urllib.request.Request(
            f"http://127.0.0.1:{self.http_port}/mcp?world={world}",
            data=payload,
            method="POST",
            headers={"Content-Type": "application/json"},
        )
        t0 = time.perf_counter()
        with urllib.request.urlopen(req, timeout=timeout) as r:
            resp = json.loads(r.read().decode("utf-8"))
        elapsed_ms = (time.perf_counter() - t0) * 1000.0
        res = resp.get("result") or {}
        if res.get("isError"):
            raise RuntimeError(f"MCP tool {tool} failed: {res}")
        sc = res.get("structuredContent")
        if isinstance(sc, dict):
            return round(elapsed_ms, 2), sc
        txt = (res.get("content") or [{}])[0].get("text", "{}")
        try:
            return round(elapsed_ms, 2), json.loads(txt)
        except json.JSONDecodeError:
            return round(elapsed_ms, 2), {"text": txt}


def run_scale_benchmark(bin_path: Path, label: str, span_xz: int, strata_layers: list[tuple[int, int, str]]) -> dict[str, Any]:
    """Run isolated 1M or 10M benchmark (fresh server process for clean peak RSS & cold load!)."""
    work_dir = Path(tempfile.mkdtemp(prefix=f"ouranix_bench_{label}_"))
    try:
        wid = f"bench_{label}"
        half = span_xz // 2
        x0, x1 = -half, half - 1
        z0, z1 = -half, half - 1
        top_y = max(y1 for _, y1, _ in strata_layers)

        with BenchServer(bin_path, work_dir, no_gpu=False) as srv:
            rss_idle, _ = get_process_memory_mb(srv.pid)

            # 1. Build stratified large world + architectural hero structure on top
            t_build = 0.0
            for idx, (ya, yb, blk) in enumerate(strata_layers):
                ms, _ = srv.mcp_call(
                    wid,
                    "ouranix_fill_box",
                    {
                        "x0": x0, "y0": ya, "z0": z0,
                        "x1": x1, "y1": yb, "z1": z1,
                        "block": blk,
                        "part_id": f"stratum_{idx}",
                    },
                )
                t_build += ms
            # Add a grounded livable house at center so audit_craft has real architecture
            ms_h, _ = srv.mcp_call(
                wid,
                "ouranix_build_structure",
                {"kind": "hall_box", "preset": "livable", "cx": 0, "y": top_y + 1, "cz": 0, "part_id": "hero_hall"},
            )
            t_build += ms_h
            ms_res, _ = srv.mcp_call(wid, "ouranix_resolve_world", {})
            t_build += ms_res

            _, winfo = srv.mcp_call(wid, "ouranix_world_info", {})
            non_air = int(winfo.get("non_air_blocks", 0))
            chunks = int(winfo.get("chunks_count") or winfo.get("chunk_count") or winfo.get("chunks") or 0)
            rss_after_build, peak_after_build = get_process_memory_mb(srv.pid)

            # 2. Incremental 65,536-block edit + undo RAM measurement
            rss_pre_edit, _ = get_process_memory_mb(srv.pid)
            edit_ms, _ = srv.mcp_call(
                wid,
                "ouranix_fill_box",
                {
                    "x0": 24, "y0": top_y - 15, "z0": 24,
                    "x1": 87, "y1": top_y, "z1": 87,
                    "block": "polished_andesite",
                    "part_id": "undo_probe",
                },
            )
            rss_post_edit, _ = get_process_memory_mb(srv.pid)
            undo_ms, _ = srv.mcp_call(wid, "ouranix_undo", {})
            rss_post_undo, _ = get_process_memory_mb(srv.pid)

            # 3. Audit time (craft audit on arch bounds + region stats on 128x64x128 slice)
            audit_craft_ms, craft_res = srv.mcp_call(
                wid, "ouranix_inspect_region", {"mode": "audit_craft"}
            )
            stats_ms, _ = srv.mcp_call(
                wid,
                "ouranix_inspect_region",
                {"mode": "stats", "bounds": [-64, top_y - 16, -64, 63, top_y + 24, 63]},
            )

            # 4. Save .ouranix
            save_ms, save_res = srv.mcp_call(wid, "ouranix_save_world", {"filename": f"{wid}.ouranix"})
            ovz_path = work_dir / "projects" / f"{wid}.ouranix"
            ovz_mb = round(ovz_path.stat().st_size / (1024 * 1024), 2) if ovz_path.is_file() else 0.0

            # 5. Export .litematic, .schem, .mca
            lit_ms, lit_res = srv.mcp_call(
                wid, "ouranix_export_litematic", {"name": f"{wid}_lit"}
            )
            schem_ms, schem_res = srv.mcp_call(
                wid, "ouranix_export_schem", {"name": f"{wid}_sch"}
            )
            mca_ms, mca_res = srv.mcp_call(
                wid, "ouranix_export_world", {"name": f"{wid}_mca"}
            )
            _, peak_rss_build_proc = get_process_memory_mb(srv.pid)

        # 6. Cold load in a brand-new server process (true cold reload latency & RAM!)
        with BenchServer(bin_path, work_dir, no_gpu=False) as srv_cold:
            cold_load_ms, _ = srv_cold.mcp_call(
                wid, "ouranix_load_world", {"filename": f"{wid}.ouranix"}
            )
            rss_after_cold_load, peak_after_cold_load = get_process_memory_mb(srv_cold.pid)

        lit_info = lit_res.get("litematic") if isinstance(lit_res.get("litematic"), dict) else lit_res
        sch_info = schem_res.get("schem") if isinstance(schem_res.get("schem"), dict) else schem_res
        mca_info = mca_res.get("export") if isinstance(mca_res.get("export"), dict) else mca_res
        mca_zip_kb = mca_info.get("zip_size_kb") or mca_info.get("size_kb")
        if mca_zip_kb is None and isinstance(mca_info.get("zip_path"), str) and Path(mca_info["zip_path"]).is_file():
            mca_zip_kb = round(Path(mca_info["zip_path"]).stat().st_size / 1024.0, 2)

        return {
            "scale": label,
            "target_footprint": f"{span_xz}x{span_xz}",
            "non_air_blocks": non_air,
            "chunks": chunks,
            "build_ms": round(t_build, 2),
            "save_ouranix_ms": save_ms,
            "ouranix_size_mb": ovz_mb,
            "cold_load_ouranix_ms": cold_load_ms,
            "edit_65k_blocks_ms": edit_ms,
            "undo_65k_blocks_ms": undo_ms,
            "audit_craft_ms": audit_craft_ms,
            "audit_craft_verdict": craft_res.get("verdict"),
            "inspect_stats_128_ms": stats_ms,
            "export_litematic_ms": lit_ms,
            "export_litematic_kb": lit_info.get("size_kb"),
            "export_schem_ms": schem_ms,
            "export_schem_kb": sch_info.get("size_kb"),
            "export_mca_ms": mca_ms,
            "export_mca_zip_kb": mca_zip_kb,
            "memory_mb": {
                "idle_rss_mb": rss_idle,
                "after_build_rss_mb": rss_after_build,
                "peak_build_export_rss_mb": peak_rss_build_proc,
                "undo_65k_rss_delta_mb": round(max(0.0, rss_post_edit - rss_pre_edit), 2),
                "post_undo_rss_mb": rss_post_undo,
                "after_cold_load_rss_mb": rss_after_cold_load,
                "peak_cold_load_rss_mb": peak_after_cold_load,
            },
        }
    finally:
        shutil.rmtree(work_dir, ignore_errors=True)


def run_gpu_vs_cpu_benchmark(bin_path: Path) -> dict[str, Any]:
    """Compare GPU mode vs `--no-gpu` CPU Rayon fallback on identical terrain/erosion/render workloads."""
    results: dict[str, Any] = {}
    for mode_key, no_gpu in (("gpu", False), ("cpu_fallback", True)):
        work_dir = Path(tempfile.mkdtemp(prefix=f"ouranix_bench_{mode_key}_"))
        try:
            with BenchServer(bin_path, work_dir, no_gpu=no_gpu) as srv:
                gpu_info = http_get_json(f"http://127.0.0.1:{srv.http_port}/api/gpu")
                wid = f"render_{mode_key}"
                terrain_ms, _ = srv.mcp_call(
                    wid,
                    "ouranix_sculpt_terrain",
                    {"cx": 0, "cz": 0, "rx": 128, "rz": 128, "profile": "ridge", "base_y": 64, "amp": 36, "seed": 2026},
                )
                erode_ms, _ = srv.mcp_call(
                    wid,
                    "ouranix_erode_terrain",
                    {"cx": 0, "cz": 0, "rx": 128, "rz": 128, "droplets": 80000, "seed": 2026},
                )
                srv.mcp_call(
                    wid,
                    "ouranix_build_structure",
                    {"kind": "hall_box", "preset": "livable", "cx": 0, "y": "surface", "cz": 0, "part_id": "hall"},
                )
                # Warmup VRAM voxel upload once, then time steady-state 1280x720 vanilla & cinematic
                srv.mcp_call(wid, "ouranix_capture_camera", {"width": 320, "height": 180, "quality": "vanilla", "save_name": "warm"})
                vanilla_ms, _ = srv.mcp_call(
                    wid,
                    "ouranix_capture_camera",
                    {"width": 1280, "height": 720, "quality": "vanilla", "save_name": f"v_{mode_key}"},
                )
                cinematic_cold_ms, _ = srv.mcp_call(
                    wid,
                    "ouranix_capture_camera",
                    {"width": 1280, "height": 720, "quality": "cinematic", "save_name": f"c1_{mode_key}"},
                )
                cinematic_warm_ms, _ = srv.mcp_call(
                    wid,
                    "ouranix_capture_camera",
                    {"width": 1280, "height": 720, "quality": "cinematic", "save_name": f"c2_{mode_key}"},
                )
                t0 = time.perf_counter()
                mm_bytes = http_get_bytes(f"http://127.0.0.1:{srv.http_port}/api/minimap.png?world={wid}")
                minimap_ms = round((time.perf_counter() - t0) * 1000.0, 2)
                gpu_after = http_get_json(f"http://127.0.0.1:{srv.http_port}/api/gpu")

                results[mode_key] = {
                    "gpu_info": gpu_after,
                    "sculpt_terrain_256x256_ms": terrain_ms,
                    "erode_terrain_80k_ms": erode_ms,
                    "raycast_1280x720_vanilla_ms": vanilla_ms,
                    "raycast_1280x720_cinematic_cold_ms": cinematic_cold_ms,
                    "raycast_1280x720_cinematic_warm_ms": cinematic_warm_ms,
                    "minimap_png_ms": minimap_ms,
                    "minimap_bytes": len(mm_bytes),
                }
        finally:
            shutil.rmtree(work_dir, ignore_errors=True)
    return results


def run_version_compat_benchmark(bin_path: Path) -> list[dict[str, Any]]:
    """Verify `.litematic` export compatibility across MC 1.20.1, 1.21.11, and 26.3 via bench/verify.py."""
    work_dir = Path(tempfile.mkdtemp(prefix="ouranix_bench_vers_"))
    rows: list[dict[str, Any]] = []
    try:
        with BenchServer(bin_path, work_dir, no_gpu=True) as srv:
            wid = "compat_check"
            srv.mcp_call(wid, "ouranix_sculpt_terrain", {"cx": 0, "cz": 0, "rx": 14, "rz": 14, "profile": "flat", "base_y": 63, "depth": 3})
            srv.mcp_call(wid, "ouranix_build_structure", {"kind": "hall_box", "preset": "livable", "cx": 0, "y": 64, "cz": 0, "part_id": "hall"})
            # Add modern 1.21+ / 1.21.11 blocks to verify automatic downward compatibility to 1.20.1
            srv.mcp_call(
                wid,
                "ouranix_set_blocks",
                {
                    "part_id": "modern_trim",
                    "blocks": [
                        {"x": -3, "y": 65, "z": 8, "block": "pale_oak_planks"},
                        {"x": -2, "y": 65, "z": 8, "block": "tuff_bricks"},
                        {"x": -1, "y": 65, "z": 8, "block": "copper_bulb"},
                        {"x": 0, "y": 65, "z": 8, "block": "iron_chain"},
                    ],
                },
            )
            for ver in ("1.20.1", "1.21.11", "26.3"):
                ms, res = srv.mcp_call(
                    wid,
                    "ouranix_export_litematic",
                    {"name": f"compat_{ver.replace('.', '_')}", "mc_version": ver},
                )
                lit = res.get("litematic") if isinstance(res.get("litematic"), dict) else res
                out_path = Path(lit.get("path", ""))
                v_proc = subprocess.run(
                    [sys.executable, str(ROOT / "bench" / "verify.py"), str(out_path), "--json"],
                    cwd=str(ROOT),
                    capture_output=True,
                    text=True,
                    check=False,
                )
                v_json = json.loads(v_proc.stdout) if v_proc.returncode == 0 else {}
                rows.append(
                    {
                        "mc_version": ver,
                        "export_ms": ms,
                        "litematic_version": lit.get("litematic_version"),
                        "data_version": lit.get("data_version"),
                        "auto_substituted": lit.get("auto_substituted_blocks", lit.get("substituted_blocks", 0)),
                        "non_air_blocks": lit.get("non_air_blocks"),
                        "size_kb": lit.get("size_kb"),
                        "independent_verify_format_valid": bool(v_json.get("formats_all_valid")),
                        "independent_verify_l0_passed": bool((v_json.get("l0_physical_gates") or {}).get("passed")),
                    }
                )
    finally:
        shutil.rmtree(work_dir, ignore_errors=True)
    return rows


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="Run reproducible 1M/10M large-world + GPU/CPU benchmark")
    default_bin = ROOT / "target" / "release" / ("ouranix.exe" if sys.platform == "win32" else "ouranix")
    ap.add_argument("--bin", dest="binary", default=str(default_bin), help="Path to compiled release ouranix binary")
    ap.add_argument("--scales", default="1m,10m", help="Comma-separated scales to run: 1m, 10m")
    ap.add_argument(
        "--out",
        default=str(ROOT / "examples" / "large_world_benchmark.json"),
        help="Output path for reproducible raw JSON benchmark report",
    )
    args = ap.parse_args(argv)
    bin_path = Path(args.binary).resolve()
    if not bin_path.is_file():
        raise FileNotFoundError(f"Binary not found: {bin_path}")

    scales = [s.strip().lower() for s in args.scales.split(",") if s.strip()]
    # Query exact binary version & GPU adapter
    ver_out = subprocess.check_output([str(bin_path), "--version"], text=True).strip()
    engine_ver = ver_out.split()[-1] if ver_out else "unknown"
    tmp_probe = Path(tempfile.mkdtemp(prefix="ouranix_bench_probe_"))
    try:
        with BenchServer(bin_path, tmp_probe, no_gpu=False) as srv:
            srv_info = http_get_json(f"http://127.0.0.1:{srv.http_port}/api/info")
            gpu_probe = http_get_json(f"http://127.0.0.1:{srv.http_port}/api/gpu")
    finally:
        shutil.rmtree(tmp_probe, ignore_errors=True)

    scale_results: list[dict[str, Any]] = []
    if "1m" in scales:
        print("[BENCH] Running 1M-block world benchmark...")
        res_1m = run_scale_benchmark(
            bin_path,
            "1m",
            span_xz=256,
            strata_layers=[
                (48, 48, "bedrock"),
                (49, 55, "deepslate"),
                (56, 61, "stone"),
                (62, 62, "dirt"),
                (63, 63, "grass_block"),
            ],
        )
        print(f"  1M done: blocks={res_1m['non_air_blocks']:,}, build={res_1m['build_ms']}ms, load={res_1m['cold_load_ouranix_ms']}ms, peak_rss={res_1m['memory_mb']['peak_build_export_rss_mb']}MB")
        scale_results.append(res_1m)

    if "10m" in scales:
        print("[BENCH] Running 10M-block world benchmark...")
        res_10m = run_scale_benchmark(
            bin_path,
            "10m",
            span_xz=512,
            strata_layers=[
                (25, 25, "bedrock"),
                (26, 44, "deepslate"),
                (45, 60, "stone"),
                (61, 62, "dirt"),
                (63, 63, "grass_block"),
            ],
        )
        print(f"  10M done: blocks={res_10m['non_air_blocks']:,}, build={res_10m['build_ms']}ms, load={res_10m['cold_load_ouranix_ms']}ms, peak_rss={res_10m['memory_mb']['peak_build_export_rss_mb']}MB")
        scale_results.append(res_10m)

    print("[BENCH] Running GPU vs CPU fallback comparison...")
    gpu_vs_cpu = run_gpu_vs_cpu_benchmark(bin_path)

    print("[BENCH] Running MC 1.20.1 / 1.21.11 / 26.3 export compatibility matrix...")
    version_compat = run_version_compat_benchmark(bin_path)

    report = {
        "schema": "ouranix.large_world_benchmark.v1",
        "generated_at_utc": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "engine_version": engine_ver,
        "contract_version": srv_info.get("contract_version"),
        "reproduce_command": f"python scripts/bench_large_world.py --bin target/release/{bin_path.name} --scales {','.join(scales)} --out examples/large_world_benchmark.json",
        "hardware": {
            "os": f"{platform.system()} {platform.release()} ({platform.machine()})",
            "cpu_processor": platform.processor() or "unknown",
            "cpu_logical_cores": os.cpu_count(),
            "system_ram_gb": get_system_ram_gb(),
            "gpu_adapter": gpu_probe.get("adapter_name") or gpu_probe.get("adapter"),
            "gpu_backend": gpu_probe.get("backend"),
            "gpu_device_type": gpu_probe.get("device_type"),
            "gpu_enabled": gpu_probe.get("enabled"),
        },
        "architecture_note": {
            "gpu_workloads": ["offline raycast camera (vanilla/cinematic)", "hydraulic erosion", "terrain generation", "minimap"],
            "cpu_workloads": ["voxel editing & parametric primitives", "chunk meshing (OCH2/OLOD)", "audit & structural checks", "NBT / .litematic / .schem / .mca / .ouranix I/O"],
            "ci_policy": "10M-block benchmark is excluded from CI and run manually on release/monthly cadence.",
        },
        "scales": scale_results,
        "gpu_vs_cpu": gpu_vs_cpu,
        "version_compatibility": version_compat,
    }
    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"[BENCH OK] Wrote reproducible benchmark report to {out_path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
