#!/usr/bin/env python3
"""
Deterministically generate THIRD_PARTY_NOTICES.md from `cargo metadata --format-version 1 --locked`
plus the verbatim MIT license notice for vendored Three.js browser assets.

Run whenever Cargo.toml / Cargo.lock or web/vendor/* changes:
    python scripts/generate_notices.py
"""

from __future__ import annotations

import json
import subprocess
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT_PATH = ROOT / "THIRD_PARTY_NOTICES.md"

THREEJS_MIT_TEXT = """Copyright © 2010-2024 three.js authors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE."""


def load_cargo_metadata() -> dict:
    proc = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked"],
        cwd=str(ROOT),
        capture_output=True,
        text=True,
        check=True,
    )
    return json.loads(proc.stdout)


def main() -> int:
    meta = load_cargo_metadata()
    pkgs = meta["packages"]
    by_id = {p["id"]: p for p in pkgs}

    root_id = meta["resolve"]["root"]
    root_pkg = by_id[root_id]
    direct_names = {d["name"] for d in root_pkg.get("dependencies", []) if d.get("kind") in (None, "normal")}

    third_party = [p for p in pkgs if p["id"] != root_id]
    third_party.sort(key=lambda p: (p["name"].lower(), p["version"]))

    direct_pkgs = [p for p in third_party if p["name"] in direct_names]
    lic_counts = Counter((p.get("license") or "See crate repository") for p in third_party)

    lines: list[str] = [
        "# Third-Party Notices",
        "",
        "This file documents third-party open-source software bundled with or linked into **Ouranix**.",
        "Each third-party component remains licensed under its own original license terms independently of",
        "Ouranix's Source-Available No-Sale `LICENSE`.",
        "",
        "> Auto-generated from `Cargo.lock` via `python scripts/generate_notices.py` (`cargo metadata --locked`).",
        "",
        "---",
        "",
        "## 1. Vendored Frontend Libraries (`web/vendor/`)",
        "",
        "### Three.js (`web/vendor/three.module.min.js`, `web/vendor/OrbitControls.js`)",
        "- **Upstream**: https://github.com/mrdoob/three.js",
        "- **License**: MIT",
        "",
        "```text",
        THREEJS_MIT_TEXT,
        "```",
        "",
        "---",
        "",
        f"## 2. Direct Rust Dependencies ({len(direct_pkgs)} crates)",
        "",
        "| Crate | Version | License (SPDX) | Repository |",
        "| :--- | :--- | :--- | :--- |",
    ]
    for p in direct_pkgs:
        lic = p.get("license") or p.get("license_file") or "See repository"
        repo = p.get("repository") or p.get("homepage") or "-"
        lines.append(f"| `{p['name']}` | `{p['version']}` | `{lic}` | {repo} |")

    lines.extend([
        "",
        "---",
        "",
        f"## 3. Full Transitive Rust Crate Inventory ({len(third_party)} crates from `Cargo.lock`)",
        "",
        "### License Summary",
        "",
        "| SPDX License Expression | Crate Count |",
        "| :--- | ---: |",
    ])
    for lic, cnt in lic_counts.most_common():
        lines.append(f"| `{lic}` | {cnt} |")

    lines.extend([
        "",
        "<details>",
        f"<summary>Complete list of all {len(third_party)} resolved Rust crates</summary>",
        "",
        "| Crate | Version | License | Source |",
        "| :--- | :--- | :--- | :--- |",
    ])
    for p in third_party:
        lic = p.get("license") or p.get("license_file") or "See repository"
        repo = p.get("repository") or p.get("homepage") or "-"
        lines.append(f"| `{p['name']}` | `{p['version']}` | `{lic}` | {repo} |")

    lines.extend([
        "",
        "</details>",
        "",
    ])

    OUT_PATH.write_text("\n".join(lines), encoding="utf-8", newline="\n")
    print(f"[OK] Wrote {OUT_PATH} ({len(direct_pkgs)} direct, {len(third_party)} total Rust crates + Three.js MIT).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
