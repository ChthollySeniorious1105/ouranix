#!/usr/bin/env python3
"""
Reproducible Showcase Generator (`scripts/generate_showcase.py`).

Generates deterministic architectural scenes (Jiangnan Courtyard Pavilion or Gothic Spire Chapel)
via the zero-dependency Pure-TCP engine (`scripts/ouranix_tcp.py`), runs `audit_craft`, and renders
an offline PNG preview so anyone can reproduce clean-room showcase results out of the box.

Usage:
    # Start Ouranix first: `ouranix serve --port 7860 --tcp-port 7861`
    python scripts/generate_showcase.py --scene jiangnan --seed 2026
    python scripts/generate_showcase.py --scene gothic --seed 2026 --exclude-pedestal
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))
from ouranix_tcp import OuranixTCP  # noqa: E402


def build_jiangnan(t: OuranixTCP, seed: int) -> None:
    t.new_world("Showcase_Jiangnan", mc_version="1.21.11")
    t.pipe([
        {
            "op": "sculpt_terrain",
            "part_id": "site",
            "args": {
                "cx": 0, "cz": 0, "rx": 28, "rz": 28,
                "profile": "flat", "base_y": 63, "depth": 3, "seed": seed,
            },
        },
        {
            "op": "build_structure",
            "part_id": "plinth",
            "args": {
                "kind": "plinth", "cx": 0, "y": 64, "cz": 0, "rx": 11, "rz": 10, "h": 2,
                "block": "polished_andesite", "trim": "deepslate_tile_slab",
            },
        },
        {
            "op": "build_structure",
            "part_id": "hall",
            "args": {
                "kind": "hall_box", "cx": 0, "y": "@plinth.top_y", "cz": 0,
                "w": 17, "h": 9, "d": 15,
                "wall": "white_concrete", "trim": "dark_oak_log", "pillar": "dark_oak_log",
                "foundation": "stone_bricks", "porch_side": "south", "jetty": True,
                "detail_level": "high",
            },
        },
        {
            "op": "build_structure",
            "part_id": "roof",
            "args": {
                "kind": "east_asian_roof", "cx": 0, "y": "@hall.roof_y", "cz": 0,
                "w": 19, "d": 17, "h": 7,
                "roof": "deepslate_tiles", "trim": "dark_oak_planks",
                "ridge": "polished_deepslate", "style": "xieshan",
            },
        },
    ])
    t.call("replace_blocks", {
        "from": "white_concrete",
        "to_palette": ["white_concrete", "calcite", "smooth_quartz", "diorite"],
        "gradient_mode": "baked_ao",
        "only_exposed": True,
        "exclude_gravity": True,
        "bounds": [-16, 64, -16, 16, 90, 16],
    })
    t.call("sculpt_stream", {
        "part_id": "brook",
        "points": [[-22, 13], [-8, 16], [8, 14], [22, 17]],
        "width": 4.0, "depth": 2,
    })
    t.call("build_structure", {"kind": "garden_bridge", "cx": 0, "y": 64, "cz": 15, "span": 8, "w": 4, "block": "dark_oak_planks", "trim": "stone_brick_wall"})
    t.call("build_structure", {"kind": "tree", "species": "weeping_willow", "x": -15, "y": 64, "z": 11, "h": 11, "seed": seed + 1})
    t.call("build_structure", {"kind": "tree", "species": "cherry", "x": 15, "y": 64, "z": -10, "h": 10, "seed": seed + 2})
    t.call("build_structure", {"kind": "garden_rock", "cx": 12, "y": 64, "cz": 9, "rx": 3, "h": 4, "seed": seed + 3})
    t.call("soften_edges", {"foliage": ["azalea_leaves[persistent=true]", "moss_carpet", "fern"], "density": 0.55, "seed": seed + 4})
    t.call("resolve_world", {})


def build_gothic(t: OuranixTCP, seed: int) -> None:
    t.new_world("Showcase_Gothic", mc_version="1.21.11")
    t.pipe([
        {
            "op": "sculpt_terrain",
            "part_id": "site",
            "args": {
                "cx": 0, "cz": 0, "rx": 30, "rz": 30,
                "profile": "flat", "base_y": 63, "depth": 3, "seed": seed,
            },
        },
        {
            "op": "build_structure",
            "part_id": "nave",
            "args": {
                "kind": "hall_box", "cx": 0, "y": 64, "cz": 0,
                "w": 17, "h": 14, "d": 25,
                "wall": "stone_bricks", "trim": "chiseled_stone_bricks", "pillar": "polished_andesite",
                "foundation": "deepslate_bricks", "porch_side": "south", "detail_level": "high",
            },
        },
        {
            "op": "build_structure",
            "part_id": "roof",
            "args": {
                "kind": "parametric_roof", "cx": 0, "y": "@nave.roof_y", "cz": 0,
                "w": 19, "d": 27, "h": 10,
                "roof": "deepslate_tiles", "trim": "polished_deepslate",
                "profile": "concave", "overhang": 2.0,
            },
        },
        {
            "op": "build_structure",
            "part_id": "spire",
            "args": {
                "kind": "roof_spire", "cx": 0, "y": "@nave.roof_y", "cz": -11,
                "r": 4, "h": 18, "block": "deepslate_tiles", "trim": "oxidized_copper",
            },
        },
    ])
    t.call("replace_blocks", {
        "from": "stone_bricks",
        "to_palette": ["deepslate_bricks", "mossy_stone_bricks", "cracked_stone_bricks", "stone_bricks", "andesite"],
        "gradient_mode": "macro_tripartite",
        "only_exposed": True,
        "exclude_gravity": True,
        "bounds": [-16, 64, -20, 16, 108, 20],
    })
    t.call("build_structure", {"kind": "tree", "species": "cypress", "x": -15, "y": 64, "z": 12, "h": 12, "seed": seed + 1})
    t.call("build_structure", {"kind": "tree", "species": "oak", "x": 16, "y": 64, "z": 10, "h": 11, "seed": seed + 2})
    t.call("soften_edges", {"foliage": ["oak_leaves[persistent=true]", "moss_carpet", "fern"], "density": 0.45, "seed": seed + 3})
    t.call("resolve_world", {})


def main() -> int:
    ap = argparse.ArgumentParser(description="Reproduce deterministic Ouranix showcase scenes via Pure-TCP")
    ap.add_argument("--scene", choices=("jiangnan", "gothic"), default="jiangnan")
    ap.add_argument("--seed", type=int, default=2026)
    ap.add_argument("--host", default="127.0.0.1")
    ap.add_argument("--port", type=int, default=7861)
    ap.add_argument("--token", default=None)
    ap.add_argument("--exclude-pedestal", action="store_true", help="Export Litematica with pedestal stripped")
    args = ap.parse_args()

    with OuranixTCP(host=args.host, port=args.port, token=args.token) as t:
        if args.scene == "jiangnan":
            build_jiangnan(t, args.seed)
        else:
            build_gothic(t, args.seed)
        audit = t.call("inspect_region", {"mode": "audit_craft"})
        verdict = audit.get("data", {}).get("verdict")
        budget = audit.get("data", {}).get("defect_budget", {}).get("summary_ascii", "")
        print(f"[showcase] scene={args.scene} seed={args.seed} audit={verdict} {budget}")
        preview = t.see(mode="cinematic", width=960, height=540, force=True)
        print(f"[showcase] preview={preview.get('preview', {}).get('saved_path')}")
        if args.exclude_pedestal:
            exp = t.call("export_litematic", {"name": f"showcase_{args.scene}", "exclude_pedestal": True})
            print(f"[showcase] exported={exp.get('data')}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
