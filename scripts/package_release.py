#!/usr/bin/env python3
"""
Package a clean, 100% offline, portable Windows x64 Release bundle of Ouranix + Ouranix Studio.

Delegates E2E binary/NBT/MCP/TCP verification to `scripts/e2e_release_suite.py` and single-source-of-truth
Agent Skill bundling to `scripts/build_skills.py`.

Produces:
  - release/Ouranix-v<ver>-win64/
  - release/Ouranix-v<ver>-win64.zip
  - release/Ouranix-v<ver>-Skill-*.zip / Ouranix-v<ver>-Skills-*.zip
  - release/SHA256SUMS-v<ver>.txt & release/SHA256SUMS.txt
"""

from __future__ import annotations

import argparse
import os
import shutil
import sys
import zipfile
from pathlib import Path

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from build_skills import build_dist, run_check
from e2e_release_suite import ROOT, sha256_file, smoke_test_release


def copy_bundle_files(bundle_dir: str, version: str) -> None:
    if os.path.exists(bundle_dir):
        shutil.rmtree(bundle_dir)
    for rel in (
        "assets",
        os.path.join("web", "vendor"),
        os.path.join("web", "js"),
        "configs",
        os.path.join("skills", "ouranix_weak"),
        "projects",
        "exports",
        "mods",
        "library",
        "resourcepacks",
        "client_jars",
    ):
        os.makedirs(os.path.join(bundle_dir, rel), exist_ok=True)

    with open(os.path.join(bundle_dir, "client_jars", "README.txt"), "w", encoding="utf-8") as f:
        f.write(
            "Ouranix Priority Client JAR Folder (client_jars/)\n"
            "=================================================\n\n"
            "Drop your legitimately owned Minecraft Java Edition client .jar (e.g. 1.21.11.jar)\n"
            "into this folder to load official vanilla block textures with highest priority.\n\n"
            "Where to find your Minecraft client .jar:\n"
            "  - Windows : %APPDATA%\\.minecraft\\versions\\<version>\\<version>.jar\n"
            "  - macOS   : ~/Library/Application Support/minecraft/versions/<version>/<version>.jar\n"
            "  - Linux   : ~/.minecraft/versions/<version>/<version>.jar\n"
            "  - Prism / Modrinth launchers are also supported.\n\n"
            "Or pass --mc-jar <path> when launching Ouranix, or upload directly from the Studio popup.\n"
            "Note: Ouranix never distributes Mojang textures; all extracted pixels stay strictly local.\n"
        )

    exe_src = os.path.join(ROOT, "target", "release", "ouranix.exe")
    assert os.path.isfile(exe_src), f"Missing release binary: {exe_src} (run cargo build --release --bin ouranix first)"

    shutil.copy2(exe_src, os.path.join(bundle_dir, "ouranix.exe"))
    for fn in (
        "start_ouranix.bat",
        "start_ouranix_weak.bat",
        "README.md",
        "LICENSE",
        "THIRD_PARTY_NOTICES.md",
    ):
        src = os.path.join(ROOT, fn)
        if os.path.isfile(src):
            shutil.copy2(src, os.path.join(bundle_dir, fn))
    for doc_fn in ("SECURITY.md", "PROVENANCE.md"):
        src = os.path.join(ROOT, "docs", doc_fn)
        if os.path.isfile(src):
            shutil.copy2(src, os.path.join(bundle_dir, doc_fn))

    weak_skill_md = os.path.join(ROOT, "skills", "ouranix_weak", "SKILL.md")
    if os.path.isfile(weak_skill_md):
        shutil.copy2(weak_skill_md, os.path.join(bundle_dir, "skills", "ouranix_weak", "SKILL.md"))

    tcp_sdk_src = os.path.join(ROOT, "scripts", "ouranix_tcp.py")
    if os.path.isfile(tcp_sdk_src):
        shutil.copy2(tcp_sdk_src, os.path.join(bundle_dir, "ouranix_tcp.py"))
        shutil.copy2(tcp_sdk_src, os.path.join(bundle_dir, "skills", "ouranix_weak", "ouranix_tcp.py"))

    for fn in os.listdir(os.path.join(ROOT, "configs")):
        shutil.copy2(os.path.join(ROOT, "configs", fn), os.path.join(bundle_dir, "configs", fn))

    # NOTE: Never bundle Mojang's `atlas.png` in distributed releases!
    # Ouranix ships clean-room procedural textures by default and auto-extracts vanilla textures locally
    # from the user's own Minecraft installation (`--mc-jar` / launcher cache / Studio Resource Pack drop).
    for fn in (
        "atlas_meta.json",
        "overworld_1.21.11_template.json",
        "block_affordances.json",
        "builtin_details_pack.json",
    ):
        shutil.copy2(os.path.join(ROOT, "assets", fn), os.path.join(bundle_dir, "assets", fn))

    for web_fn in ("index.html", "manual.html", "studio.css"):
        src = os.path.join(ROOT, "web", web_fn)
        if os.path.isfile(src):
            shutil.copy2(src, os.path.join(bundle_dir, "web", web_fn))
    js_src_dir = os.path.join(ROOT, "web", "js")
    if os.path.isdir(js_src_dir):
        for fn in os.listdir(js_src_dir):
            if fn.endswith(".js"):
                shutil.copy2(os.path.join(js_src_dir, fn), os.path.join(bundle_dir, "web", "js", fn))
    for fn in ("three.module.min.js", "OrbitControls.js"):
        shutil.copy2(os.path.join(ROOT, "web", "vendor", fn), os.path.join(bundle_dir, "web", "vendor", fn))


def write_bundle_zip(bundle_dir: str, rel_root: str, zip_path: str) -> None:
    if os.path.exists(zip_path):
        os.remove(zip_path)
    empty_dirs = ("exports", "projects", "mods", "library", "resourcepacks", "client_jars")
    with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
        for dirpath, _, filenames in os.walk(bundle_dir):
            rel_dir = os.path.relpath(dirpath, rel_root).replace("\\", "/")
            if not filenames and rel_dir.endswith(empty_dirs):
                zf.writestr(rel_dir + "/", "")
            for fn in sorted(filenames):
                if fn.startswith("audit.jsonl") or fn.lower().endswith(".jar") or fn.startswith(".atlas_") or (rel_dir.endswith("/assets") and fn.endswith(".png")):
                    continue
                fp = os.path.join(dirpath, fn)
                arc = os.path.relpath(fp, rel_root).replace("\\", "/")
                zf.write(fp, arc)


def main() -> None:
    parser = argparse.ArgumentParser(description="Package portable Ouranix Windows x64 Release")
    parser.add_argument("--version", default="1.4.3")
    parser.add_argument("--skip-smoke", action="store_true", help="Skip E2E smoke test (not recommended for releases)")
    args = parser.parse_args()

    assert run_check() == 0, "Skill single-source-of-truth check failed!"

    rel_root = os.path.join(ROOT, "release")
    bundle_name = f"Ouranix-v{args.version}-win64"
    bundle_dir = os.path.join(rel_root, bundle_name)
    copy_bundle_files(bundle_dir, args.version)

    # Smoke-test BEFORE zipping so we guarantee the exact zipped contents work 100% standalone!
    if not args.skip_smoke:
        smoke_test_release(bundle_dir, expected_ver=args.version, port=7879)

    zip_path = os.path.join(rel_root, f"{bundle_name}.zip")
    write_bundle_zip(bundle_dir, rel_root, zip_path)

    # Assemble all self-contained Agent Skill ZIPs from single source of truth
    skill_hashes = build_dist(Path(rel_root), args.version)

    exe_sha = sha256_file(os.path.join(bundle_dir, "ouranix.exe"))
    zip_sha = sha256_file(zip_path)
    lines = [
        f"{zip_sha}  {bundle_name}.zip",
        f"{exe_sha}  {bundle_name}/ouranix.exe",
    ]
    for name, sha in skill_hashes.items():
        lines.append(f"{sha}  {name}")

    for sums_name in (f"SHA256SUMS-v{args.version}.txt", "SHA256SUMS.txt"):
        with open(os.path.join(rel_root, sums_name), "w", encoding="utf-8") as f:
            f.write("\n".join(lines) + "\n")

    exe_mb = os.path.getsize(os.path.join(bundle_dir, "ouranix.exe")) / (1024 * 1024)
    zip_mb = os.path.getsize(zip_path) / (1024 * 1024)
    print("\nWINDOWS RELEASE PACKAGED SUCCESSFULLY!")
    print(f"  Public Binary : {exe_mb:.2f} MB (ouranix.exe, Thin LTO + stripped + static CRT)")
    print(f"  Public ZIP    : {zip_mb:.2f} MB -> {zip_path}")
    print(f"  SHA256 (zip)  : {zip_sha}")
    print("  Public ZIP Contents:")
    with zipfile.ZipFile(zip_path) as zf:
        for info in zf.infolist():
            print(f"    {info.filename:52s} {info.file_size / 1024:8.1f} KB")


if __name__ == "__main__":
    main()
