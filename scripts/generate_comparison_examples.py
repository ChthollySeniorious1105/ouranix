#!/usr/bin/env python3
"""
Deterministic 3-Way Same-Prompt Comparison Generator (`scripts/generate_comparison_examples.py`).

Builds the exact same architectural prompt — "Canal-Side Clocktower Station" — across 3 tiers
using the clean-room procedural atlas (`OURANIX_NO_AUTO_MC_JAR=1`, zero Mojang textures):
  1. `examples/canal_station_baseline.ouranix` — Naive raw box baseline (`fill_box` hollow cube + flat cobble pad)
  2. `examples/canal_station_weak.ouranix`     — Weak-mode 14-tool guided build (`palette_harmony` + `hall_box` + `parametric_roof` + `assert_craft_pass`)
  3. `examples/canal_station_complex.ouranix`  — Full / Complex workflow (canal + curb street + Hero station + clocktower + arch bridge + L3 infill + furnished interior + named `part_id`s)

Exports downloadable `.ouranix` files into `examples/`, renders aligned Exterior + Same-Y (`Y=68`)
Floor-Plan Cutaway PNGs into `docs/images/compare_*.png`, and writes exact verified metrics to
`examples/comparison_metrics.json`.

Usage:
    python scripts/generate_comparison_examples.py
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
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))
sys.path.insert(0, str(ROOT / "bench"))
from ouranix_tcp import OuranixTCP  # noqa: E402
import verify as artifact_verifier  # noqa: E402


def pick_free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return int(s.getsockname()[1])


def find_binary(explicit: str | None) -> Path:
    if explicit:
        p = Path(explicit).resolve()
        if not p.is_file():
            raise FileNotFoundError(f"Binary not found: {p}")
        return p
    ext = ".exe" if os.name == "nt" else ""
    cands = [
        ROOT / "target" / profile / f"ouranix{ext}"
        for profile in ("release", "debug")
        if (ROOT / "target" / profile / f"ouranix{ext}").is_file()
    ]
    if cands:
        # Prefer the most recently built binary to avoid stale release artifacts after local edits
        return max(cands, key=lambda p: p.stat().st_mtime)
    raise FileNotFoundError("Build ouranix first (`cargo build --release --bin ouranix`).")


def mcp_call(http_port: int, tool: str, arguments: dict, world: str) -> dict:
    payload = {
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {"name": tool, "arguments": arguments},
    }
    req = urllib.request.Request(
        f"http://127.0.0.1:{http_port}/mcp?world={world}",
        data=json.dumps(payload).encode("utf-8"),
        headers={
            "Content-Type": "application/json",
            "Accept": "application/json",
        },
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=120) as resp:
        data = json.loads(resp.read().decode("utf-8"))
        if data.get("error") or data.get("result", {}).get("isError"):
            raise RuntimeError(f"MCP tool {tool} failed: {data}")
        return data


def save_camera_png(http_port: int, world: str, out_path: Path, args: dict) -> None:
    res = mcp_call(http_port, "ouranix_capture_camera", args, world)
    content = res.get("result", {}).get("content", [])
    for item in content:
        if item.get("type") == "image" and item.get("data"):
            out_path.parent.mkdir(parents=True, exist_ok=True)
            out_path.write_bytes(base64.b64decode(item["data"]))
            return
    raise RuntimeError(f"No image returned for {world} -> {out_path.name}: {res}")


def build_tier1_baseline(http_port: int, tcp_port: int) -> str:
    wid = "compare_baseline"
    with OuranixTCP("127.0.0.1", tcp_port, world=wid) as c:
        c.new_world("Canal_Station_Baseline", mc_version="1.21.11")
    # Raw naive flat cobblestone pad + hollow single-wall stone_bricks box + flat roof + unframed holes
    mcp_call(http_port, "ouranix_fill_box", {
        "x0": -24, "y0": 62, "z0": -24, "x1": 24, "y1": 63, "z1": 24,
        "block": "cobblestone", "part_id": "flat_pad",
    }, wid)
    mcp_call(http_port, "ouranix_fill_box", {
        "x0": -9, "y0": 64, "z0": -8, "x1": 9, "y1": 74, "z1": 6,
        "block": "stone_bricks", "hollow": True, "part_id": "box_shell",
    }, wid)
    mcp_call(http_port, "ouranix_fill_box", {
        "x0": -8, "y0": 64, "z0": -7, "x1": 8, "y1": 64, "z1": 5,
        "block": "stone",
    }, wid)
    # Cut bare unframed rectangular window holes
    for wx in (-6, -2, 2, 6):
        mcp_call(http_port, "ouranix_fill_box", {
            "x0": wx, "y0": 66, "z0": 6, "x1": wx + 1, "y1": 68, "z1": 6,
            "block": "glass",
        }, wid)
        mcp_call(http_port, "ouranix_fill_box", {
            "x0": wx, "y0": 70, "z0": 6, "x1": wx + 1, "y1": 72, "z1": 6,
            "block": "glass",
        }, wid)
    # Bare door cutout
    mcp_call(http_port, "ouranix_fill_box", {
        "x0": -1, "y0": 65, "z0": 6, "x1": 1, "y1": 67, "z1": 6,
        "block": "air",
    }, wid)
    mcp_call(http_port, "ouranix_save_world", {}, wid)
    return wid


def build_tier2_weak(http_port: int, tcp_port: int) -> str:
    wid = "compare_weak"
    with OuranixTCP("127.0.0.1", tcp_port, world=wid) as c:
        c.new_world("Canal_Station_Weak", mc_version="1.21.11")
        pal = c.palette_harmony("#6D5B4B", harmony="analogous")["data"]
        c.pipe([
            {
                "op": "sculpt_terrain",
                "part_id": "site",
                "args": {
                    "cx": 0, "cz": 0, "rx": 26, "rz": 26,
                    "profile": "flat", "base_y": 63, "depth": 3, "seed": 2026,
                },
            },
            {
                "op": "build_structure",
                "part_id": "station_hall",
                "args": {
                    "kind": "hall_box", "cx": 0, "y": 64, "cz": -2,
                    "w": 19, "h": 11, "d": 15,
                    "wall": pal["wall_ramp"][0],
                    "trim": pal["trim"],
                    "pillar": pal["accent"],
                    "foundation": "deepslate_bricks",
                    "porch_side": "south",
                    "jetty": True,
                    "detail_level": "high",
                },
            },
            {
                "op": "build_structure",
                "part_id": "station_roof",
                "args": {
                    "kind": "parametric_roof", "cx": 0, "y": "@station_hall.roof_y", "cz": -2,
                    "w": 21, "d": 17, "h": 8,
                    "block": pal["roof"],
                    "trim": pal["trim"],
                    "profile": "concave",
                    "overhang": 2.0,
                },
            },
            {
                "op": "build_structure",
                "part_id": "tree_west",
                "args": {"kind": "tree", "x": -16, "y": 64, "z": 10, "species": "oak", "h": 10, "seed": 11},
            },
            {
                "op": "build_structure",
                "part_id": "tree_east",
                "args": {"kind": "tree", "x": 16, "y": 64, "z": 9, "species": "birch", "h": 9, "seed": 22},
            },
        ])
        c.call("soften_edges", {
            "part_id": "foliage_soften",
            "foliage": ["azalea_leaves[persistent=true]", "moss_carpet"],
            "density": 0.45,
            "seed": 33,
        })
        c.call("resolve_world", {})
        c.assert_craft_pass()
    mcp_call(http_port, "ouranix_save_world", {}, wid)
    return wid


def build_tier3_complex(http_port: int, tcp_port: int) -> str:
    wid = "compare_complex"
    with OuranixTCP("127.0.0.1", tcp_port, world=wid) as c:
        c.new_world("Canal_Station_Complex", mc_version="1.21.11")
        c.pipe([
            {
                "op": "sculpt_terrain",
                "part_id": "site_base",
                "args": {
                    "cx": 0, "cz": 0, "rx": 30, "rz": 30,
                    "profile": "flat", "base_y": 63, "depth": 6, "seed": 2026,
                },
            },
            # Recessed masonry canal + stone quay curb (strictly within site bounds so zero gravity blocks overhang)
            {
                "op": "sculpt_stream",
                "part_id": "canal_waterway",
                "args": {
                    "points": [[-25, 13], [-10, 14], [10, 12], [25, 13]],
                    "width": 6.5, "depth": 3,
                },
            },
            # Raised 1-block stone plinth under Hero Station Hall (keeps ground floor cleanly visible in Y=68 cutaway)
            {
                "op": "build_structure",
                "part_id": "station_plinth",
                "args": {
                    "kind": "plinth", "cx": -2, "y": 64, "cz": -3,
                    "rx": 12, "rz": 9, "h": 1,
                    "block": "deepslate_bricks", "trim": "polished_andesite_slab",
                },
            },
            # Hero Station Hall
            {
                "op": "build_structure",
                "part_id": "hero_station",
                "args": {
                    "kind": "hall_box", "cx": -2, "y": "@station_plinth.top_y", "cz": -3,
                    "w": 19, "h": 11, "d": 15,
                    "wall": "bricks", "trim": "polished_deepslate",
                    "pillar": "stone_bricks", "foundation": "deepslate_bricks",
                    "porch_side": "south", "jetty": True, "detail_level": "high",
                },
            },
            # Sweeping concave station roof
            {
                "op": "build_structure",
                "part_id": "hero_roof",
                "args": {
                    "kind": "parametric_roof", "cx": -2, "y": "@hero_station.roof_y", "cz": -3,
                    "w": 21, "d": 17, "h": 8,
                    "roof": "deepslate_tiles", "trim": "oxidized_cut_copper",
                    "profile": "concave", "overhang": 2.0,
                },
            },
            # Secondary Anchor: Cylindrical Clocktower + Seated Curved Spire on East Wing
            {
                "op": "build_structure",
                "part_id": "clocktower",
                "args": {
                    "kind": "cyl_tower", "cx": 11, "y": 64, "cz": -4,
                    "r": 4.5, "h": 19,
                    "wall": "stone_bricks", "trim": "polished_deepslate",
                    "pillar": "deepslate_bricks", "foundation": "deepslate_tiles",
                    "detail_level": "high",
                },
            },
            {
                "op": "build_structure",
                "part_id": "clocktower_spire",
                "args": {
                    "kind": "roof_spire", "cx": 11, "y": 82, "cz": -4,
                    "r": 5.5, "h": 10,
                    "shape": "curved",
                    "detail_level": "high",
                    "roof": "oxidized_copper", "trim": "polished_deepslate",
                },
            },
            # Secondary Anchor: Arched Canal Bridge connecting station quay to south bank
            {
                "op": "build_structure",
                "part_id": "canal_bridge",
                "args": {
                    "kind": "garden_bridge", "cx": -2, "y": 64, "cz": 13,
                    "span": 10, "w": 5,
                    "block": "polished_andesite", "trim": "deepslate_brick_wall",
                },
            },
            # Tier-3 Modular Infill Canal House (West Wing — zero shoebox: plinth + framed windows + jetty + hip roof)
            {
                "op": "build_structure",
                "part_id": "west_infill_house",
                "args": {
                    "kind": "hall_box", "cx": -19, "y": 64, "cz": -2,
                    "w": 11, "h": 9, "d": 11,
                    "wall": "terracotta", "trim": "spruce_planks",
                    "pillar": "stripped_spruce_log", "foundation": "cobblestone",
                    "porch_side": "south", "jetty": True, "detail_level": "high",
                },
            },
            {
                "op": "build_structure",
                "part_id": "west_infill_roof",
                "args": {
                    "kind": "parametric_roof", "cx": -19, "y": "@west_infill_house.roof_y", "cz": -2,
                    "w": 13, "d": 13, "h": 6,
                    "roof": "dark_oak_planks", "trim": "deepslate_tile_slab",
                    "profile": "concave", "overhang": 1.5,
                },
            },
            # Furnished Walkable Interior Rooms (bounds wrap full outer walls so interior detector locks footprint)
            {
                "op": "build_structure",
                "part_id": "station_interior",
                "args": {
                    "kind": "interior_structure",
                    "bounds": [-13, 65, -12, 9, 77, 6],
                    "floor": "spruce_planks",
                    "beam": "stripped_spruce_log",
                    "furnish": True,
                    "room_type": "tavern",
                },
            },
            {
                "op": "build_structure",
                "part_id": "west_house_interior",
                "args": {
                    "kind": "interior_structure",
                    "bounds": [-26, 64, -9, -12, 74, 5],
                    "floor": "oak_planks",
                    "beam": "stripped_oak_log",
                    "furnish": True,
                    "room_type": "study",
                },
            },
            {
                "op": "build_structure",
                "part_id": "clocktower_stair",
                "args": {
                    "kind": "interior_structure",
                    "bounds": [5, 64, -10, 17, 82, 2],
                    "floor": "deepslate_bricks",
                    "stair_type": "spiral",
                    "furnish": False,
                },
            },
            # Botanical Framing positioned cleanly off the foreground sightline
            {
                "op": "build_structure",
                "part_id": "quay_willow",
                "args": {"kind": "tree", "x": -21, "y": 64, "z": 19, "species": "weeping_willow", "h": 11, "seed": 41},
            },
            {
                "op": "build_structure",
                "part_id": "east_oak",
                "args": {"kind": "tree", "x": 22, "y": 64, "z": -12, "species": "oak", "h": 11, "seed": 52},
            },
            {
                "op": "build_structure",
                "part_id": "north_birch",
                "args": {"kind": "tree", "x": -18, "y": 64, "z": -17, "species": "birch", "h": 10, "seed": 67},
            },
        ])
        # Paved quay sidewalk + curb strips alongside canal & aligned waterfront streetlamps
        mcp_call(http_port, "ouranix_fill_box", {
            "x0": -24, "y0": 63, "z0": 5, "x1": 22, "y1": 63, "z1": 8,
            "block": "polished_andesite", "part_id": "north_quay_walk",
        }, wid)
        mcp_call(http_port, "ouranix_fill_box", {
            "x0": -24, "y0": 63, "z0": 18, "x1": 22, "y1": 63, "z1": 22,
            "block": "stone_bricks", "part_id": "south_quay_walk",
        }, wid)
        lamp_blocks = []

        def put(x: int, y: int, z: int, block: str) -> None:
            lamp_blocks.append({"x": x, "y": y, "z": z, "block": block})

        for lx in (-12, 8, 18):
            put(lx, 64, 19, "deepslate_brick_wall")
            put(lx, 65, 19, "deepslate_brick_wall")
            put(lx, 66, 19, "deepslate_brick_wall")
            put(lx, 67, 19, "lantern")
        for lx in (-14, 15):
            put(lx, 64, 7, "deepslate_brick_wall")
            put(lx, 65, 7, "deepslate_brick_wall")
            put(lx, 66, 7, "deepslate_brick_wall")
            put(lx, 67, 7, "lantern")
        # Warm spruce floor + red carpet aisle + ticket counter + bookshelves + waiting benches inside hero station (y=65 floor, y=66..67 furnishings)
        mcp_call(http_port, "ouranix_fill_box", {
            "x0": -10, "y0": 65, "z0": -9, "x1": 6, "y1": 65, "z1": 3,
            "block": "spruce_planks", "part_id": "station_ground_floor",
        }, wid)
        for rz in range(-5, 3):
            put(-2, 66, rz, "red_carpet")
            put(-1, 66, rz, "red_carpet")
            put(-3, 66, rz, "red_carpet")
        # North ticket counter + warm lantern desk
        for cx in range(-7, 4):
            put(cx, 66, -7, "stripped_dark_oak_log")
            put(cx, 67, -7, "spruce_slab[type=bottom]")
        put(-6, 67, -7, "lantern")
        put(2, 67, -7, "lantern")
        # Back-wall bookshelves & ticket cabinets
        for cx in (-8, -7, -6, 2, 3, 4):
            put(cx, 66, -9, "bookshelf")
            put(cx, 67, -9, "bookshelf")
        # Waiting benches & side tables flanking the central carpet aisle
        for bz in (-4, -3, -2, 0, 1):
            put(-7, 66, bz, "dark_oak_stairs[facing=west]")
            put(3, 66, bz, "dark_oak_stairs[facing=east]")
        put(-9, 66, -1, "crafting_table")
        put(5, 66, -1, "lectern[facing=west]")
        mcp_call(http_port, "ouranix_set_blocks", {
            "blocks": lamp_blocks, "part_id": "quay_lamps_and_furnishings",
        }, wid)
        # Replace any stray sand/gravel near the terrain perimeter with solid sandstone/cobblestone so zero gravity blocks overhang
        c.call("replace_blocks", {
            "from": "sand",
            "to_palette": ["smooth_sandstone", "sandstone"],
            "bounds": [-34, 58, 4, 34, 65, 22],
        })
        c.call("replace_blocks", {
            "from": "gravel",
            "to_palette": ["cobblestone", "andesite"],
            "bounds": [-34, 58, 4, 34, 65, 22],
        })
        # Baked AO weathering on brick & stone facades (strictly full_cubes_only)
        c.call("replace_blocks", {
            "from": "bricks",
            "to_palette": ["bricks", "granite", "terracotta", "mud_bricks"],
            "gradient_mode": "baked_ao",
            "only_exposed": True,
            "exclude_gravity": True,
            "full_cubes_only": True,
            "bounds": [-24, 64, -14, 18, 96, 12],
        })
        c.call("replace_blocks", {
            "from": "stone_bricks",
            "to_palette": ["stone_bricks", "cracked_stone_bricks", "mossy_stone_bricks", "andesite"],
            "gradient_mode": "baked_ao",
            "only_exposed": True,
            "exclude_gravity": True,
            "full_cubes_only": True,
            "bounds": [-24, 64, -14, 22, 98, 22],
        })
        c.call("soften_edges", {
            "part_id": "quay_foliage",
            "foliage": ["azalea_leaves[persistent=true]", "moss_carpet"],
            "density": 0.4,
            "seed": 63,
        })
        c.call("resolve_world", {})
    mcp_call(http_port, "ouranix_save_world", {}, wid)
    return wid


def extract_json_text(mcp_resp: dict) -> dict:
    for item in mcp_resp.get("result", {}).get("content", []):
        if item.get("type") == "text":
            return json.loads(item["text"])
    return {}


def main() -> int:
    ap = argparse.ArgumentParser(description="Generate 3-way same-prompt comparison .ouranix files and clean-room PNG renders")
    ap.add_argument("--bin", dest="binary", default=None, help="Path to ouranix binary")
    args = ap.parse_args()

    bin_path = find_binary(args.binary)
    http_port = pick_free_port()
    tcp_port = pick_free_port()
    while tcp_port == http_port:
        tcp_port = pick_free_port()

    work_dir = Path(tempfile.mkdtemp(prefix="ouranix_compare_gen_"))
    try:
        env = os.environ.copy()
        for k in ("OURANIX_AUTH_TOKEN", "OURANOS_AUTH_TOKEN", "OURANIX_MC_JAR"):
            env.pop(k, None)
        env["OURANIX_NO_AUTO_MC_JAR"] = "1"
        env["OURANIX_NO_BROWSER"] = "1"
        proc = subprocess.Popen(
            [
                str(bin_path),
                "--data-dir", str(work_dir),
                "serve",
                "--port", str(http_port),
                "--tcp-port", str(tcp_port),
            ],
            cwd=str(ROOT),
            env=env,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        try:
            ready = False
            for _ in range(100):
                try:
                    with urllib.request.urlopen(f"http://127.0.0.1:{http_port}/api/info", timeout=3) as r:
                        if r.status == 200:
                            ready = True
                            break
                except Exception:
                    time.sleep(0.15)
            if not ready:
                proc.terminate()
                _, err = proc.communicate(timeout=5)
                raise RuntimeError(f"ouranix failed to start: {err.decode(errors='ignore')}")

            examples_dir = ROOT / "examples"
            images_dir = ROOT / "docs" / "images"
            rubric_path = examples_dir / "tasks" / "canal_station.json"
            examples_dir.mkdir(parents=True, exist_ok=True)
            images_dir.mkdir(parents=True, exist_ok=True)

            tiers = [
                ("baseline", "canal_station_baseline", build_tier1_baseline),
                ("weak", "canal_station_weak", build_tier2_weak),
                ("complex", "canal_station_complex", build_tier3_complex),
            ]
            tier_results: dict[str, dict] = {}

            for key, stem, builder in tiers:
                t_build0 = time.perf_counter()
                wid = builder(http_port, tcp_port)
                build_ms = round((time.perf_counter() - t_build0) * 1000.0, 1)

                info = extract_json_text(mcp_call(http_port, "ouranix_world_info", {}, wid))
                audit_craft = extract_json_text(mcp_call(http_port, "ouranix_inspect_region", {"mode": "audit_craft"}, wid))

                # Copy saved .ouranix snapshot into examples/
                src_ovz = work_dir / "projects" / f"{wid}.ouranix"
                dst_ovz = examples_dir / f"{stem}.ouranix"
                shutil.copy2(src_ovz, dst_ovz)

                # Export all 3 independent Minecraft formats without mutating raw geometry (auto_resolve=False)
                t_lit0 = time.perf_counter()
                lit_resp = extract_json_text(mcp_call(http_port, "ouranix_export_litematic", {
                    "name": stem, "auto_resolve": False, "litematic_version": 7,
                }, wid))
                lit_ms = round((time.perf_counter() - t_lit0) * 1000.0, 1)
                lit_src = Path(lit_resp["path"])
                dst_lit = examples_dir / f"{stem}.litematic"
                shutil.copy2(lit_src, dst_lit)

                t_sch0 = time.perf_counter()
                sch_resp = extract_json_text(mcp_call(http_port, "ouranix_export_schem", {
                    "name": stem, "auto_resolve": False,
                }, wid))
                sch_ms = round((time.perf_counter() - t_sch0) * 1000.0, 1)
                sch_src = Path(sch_resp["path"])

                t_mca0 = time.perf_counter()
                mca_resp = extract_json_text(mcp_call(http_port, "ouranix_export_world", {
                    "name": stem, "format": "world", "auto_resolve": False,
                }, wid))
                mca_ms = round((time.perf_counter() - t_mca0) * 1000.0, 1)
                mca_zip = work_dir / "exports" / mca_resp["zip_filename"]

                # Run headless CLI `ouranix audit <litematic> --json` for independent-vs-engine cross-check
                eng_audit_proc = subprocess.run(
                    [str(bin_path), "--data-dir", str(work_dir), "audit", str(dst_lit), "--json"],
                    cwd=str(ROOT),
                    env=env,
                    capture_output=True,
                    text=True,
                    check=False,
                )
                eng_audit_json = json.loads(eng_audit_proc.stdout) if eng_audit_proc.stdout.strip() else {}
                eng_audit_file = work_dir / f"{stem}_engine_audit.json"
                eng_audit_file.write_text(json.dumps(eng_audit_json), encoding="utf-8")

                # Independent stdlib-only verification directly on exported artifacts (.litematic / .schem / .mca)
                vrep = artifact_verifier.verify_artifacts(
                    primary_path=dst_lit,
                    schem_path=sch_src,
                    mca_path=mca_zip,
                    task_path=rubric_path if rubric_path.is_file() else None,
                    engine_audit_path=eng_audit_file if eng_audit_json else None,
                )

                # Identical Exterior 3/4 view across all 3 tiers (clean-room procedural atlas)
                save_camera_png(http_port, wid, images_dir / f"compare_{key}_ext.png", {
                    "cam": [38, 92, 44],
                    "look_at": [-2, 72, 2],
                    "width": 840,
                    "height": 520,
                    "quality": "standard",
                    "time_of_day": "day",
                    "force_render": True,
                })
                # Identical Same-Height Y=68 Horizontal Floor-Plan Cutaway across all 3 tiers
                save_camera_png(http_port, wid, images_dir / f"compare_{key}_cut.png", {
                    "cam": [-2, 108, 20],
                    "look_at": [-2, 65, 2],
                    "clip_y": 68,
                    "width": 840,
                    "height": 520,
                    "quality": "vanilla",
                    "time_of_day": "day",
                    "force_render": True,
                })

                l0 = vrep["l0_physical_gates"]
                l1 = vrep.get("l1_task_rubric", {})
                cc = vrep.get("engine_audit_crosscheck", {})
                fmts = vrep["formats"]
                bdefs = [d.get("code", "?") for d in audit_craft.get("blocking_defects", [])]

                tier_results[key] = {
                    "artifacts": {
                        "ouranix_file": f"examples/{stem}.ouranix",
                        "ouranix_bytes": dst_ovz.stat().st_size,
                        "litematic_file": f"examples/{stem}.litematic",
                        "litematic_bytes": dst_lit.stat().st_size,
                        "schem_bytes": sch_src.stat().st_size,
                        "mca_zip_bytes": mca_zip.stat().st_size,
                    },
                    "format_validation": {
                        "all_valid": vrep["formats_all_valid"],
                        "cross_format_block_parity": vrep["cross_format_parity"],
                        "litematic_v7_valid": fmts["litematic"]["valid"],
                        "schem_v3_valid": fmts["schem"]["valid"],
                        "mca_anvil_valid": fmts["mca"]["valid"],
                        "mca_chunks_verified": fmts["mca"]["chunks_verified"],
                        "decoded_non_air_blocks": fmts["litematic"]["decoded_non_air_blocks"],
                    },
                    "l0_physical_gates": {
                        "all_passed": l0["passed"],
                        "floating_clusters": l0["gates"]["floating_clusters"]["count"],
                        "unsupported_gravity_blocks": l0["gates"]["unsupported_gravity_blocks"]["count"],
                        "roof_open_holes": l0["gates"]["roof_open_holes"]["count"],
                        "interior_reachable": l0["gates"]["interior_reachable"]["passed"],
                        "sealed_rooms": l0["gates"]["interior_reachable"].get("sealed_rooms", 0),
                        "reachable_interior_cells": l0["gates"]["interior_reachable"]["reachable_cells"],
                        "mean_interior_headroom": l0["gates"]["interior_reachable"]["mean_headroom"],
                        "engine_audit_agreement": cc.get("agreement", False),
                        "engine_audit_mismatches": cc.get("mismatch_count", -1),
                    },
                    "l1_task_rubric": {
                        "task_id": l1.get("task_id", "canal_station"),
                        "passed": l1.get("passed_count", 0),
                        "total": l1.get("total_count", 0),
                        "score_label": l1.get("score_label", "0/0"),
                        "passed_ids": [r["id"] for r in l1.get("requirements", []) if r["passed"]],
                        "failed_ids": [r["id"] for r in l1.get("requirements", []) if not r["passed"]],
                    },
                    "l2_objective_stats": {
                        "build_ms": build_ms,
                        "export_litematic_ms": lit_ms,
                        "export_schem_ms": sch_ms,
                        "export_mca_ms": mca_ms,
                        "non_air_blocks": info.get("non_air_blocks", 0),
                        "unique_states": info.get("unique_states", 0),
                        "non_cube_arch_pct": l1.get("non_cube_arch_pct", 0.0),
                        "parts_count": info.get("parts_count", 0),
                    },
                    "internal_reward_appendix": {
                        "note": "Non-benchmark internal engine reward signal (for fixer/agent feedback only, NOT an external benchmark grade). Disclosed transparently alongside per-axis readouts.",
                        "engine_craft_verdict": audit_craft.get("verdict", "N/A"),
                        "engine_craft_score": audit_craft.get("craft_score", 0),
                        "engine_craft_grade": audit_craft.get("craft_grade", "N/A"),
                        "engine_craft_axes": audit_craft.get("axes", audit_craft.get("scores", {})),
                        "engine_blocking_codes": bdefs,
                    },
                }
                print(
                    f"[TIER {key:8s}] formats={'OK' if vrep['formats_all_valid'] else 'FAIL'} | "
                    f"L0={'PASS' if l0['passed'] else 'FAIL'} (agree={cc.get('agreement')}) | "
                    f"L1={l1.get('score_label')} | blocks={info.get('non_air_blocks')} | "
                    f"states={info.get('unique_states')} | build={build_ms}ms"
                )

            # Deterministic `.recipe.json` replay check (2 consecutive offline runs)
            recipe_path = examples_dir / "jiangnan_pavilion.recipe.json"
            replay_summary: dict = {"recipe": "examples/jiangnan_pavilion.recipe.json", "deterministic": False}
            if recipe_path.is_file():
                runs = []
                for idx in (1, 2):
                    r_dir = work_dir / f"replay_run_{idx}"
                    r_dir.mkdir(parents=True, exist_ok=True)
                    t_r0 = time.perf_counter()
                    rp = subprocess.run(
                        [
                            str(bin_path), "--data-dir", str(r_dir),
                            "replay", str(recipe_path), "--audit", "--export", "litematic", "--json",
                        ],
                        cwd=str(ROOT),
                        env=env,
                        capture_output=True,
                        text=True,
                        check=False,
                    )
                    r_ms = round((time.perf_counter() - t_r0) * 1000.0, 1)
                    if rp.returncode != 0 or not rp.stdout.strip():
                        raise RuntimeError(f"Recipe replay run {idx} failed (rc={rp.returncode}): {rp.stderr}")
                    rdata = json.loads(rp.stdout)
                    lit_candidates = sorted((r_dir / "exports").glob("*.litematic"))
                    lit_v = artifact_verifier.verify_artifacts(lit_candidates[0]) if lit_candidates else None
                    runs.append({
                        "replay_ms": r_ms,
                        "non_air_blocks": lit_v["l0_physical_gates"]["non_air_blocks"] if lit_v else rdata.get("non_air_blocks", 0),
                        "unique_states": lit_v["l0_physical_gates"]["unique_states"] if lit_v else rdata.get("unique_states", 0),
                        "l0_passed": lit_v["l0_physical_gates"]["passed"] if lit_v else False,
                    })
                same = (
                    runs[0]["non_air_blocks"] == runs[1]["non_air_blocks"]
                    and runs[0]["unique_states"] == runs[1]["unique_states"]
                    and runs[0]["non_air_blocks"] > 0
                )
                replay_summary = {
                    "recipe": "examples/jiangnan_pavilion.recipe.json",
                    "deterministic": same,
                    "l0_passed": runs[0]["l0_passed"] and runs[1]["l0_passed"],
                    "non_air_blocks": runs[0]["non_air_blocks"],
                    "unique_states": runs[0]["unique_states"],
                    "run1_ms": runs[0]["replay_ms"],
                    "run2_ms": runs[1]["replay_ms"],
                }
                print(f"[REPLAY       ] {replay_summary}")

            payload = {
                "schema": "ouranix.benchmark_metrics.v2",
                "verifier": "bench/verify.py (python-stdlib-only, zero Ouranix imports)",
                "task_rubric": "examples/tasks/canal_station.json",
                "mc_version": "1.21.11",
                "atlas_mode": "clean-room procedural fallback (OURANIX_NO_AUTO_MC_JAR=1)",
                "deterministic_replay": replay_summary,
                "tiers": tier_results,
            }
            (examples_dir / "comparison_metrics.json").write_text(
                json.dumps(payload, indent=2, ensure_ascii=False) + "\n",
                encoding="utf-8",
                newline="\n",
            )
            print("[OK] Generated 3 comparison .ouranix + .litematic artifacts, 6 clean-room PNG renders, and verifiable comparison_metrics.json.")
            return 0
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=4)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()
    finally:
        shutil.rmtree(work_dir, ignore_errors=True)


if __name__ == "__main__":
    raise SystemExit(main())
