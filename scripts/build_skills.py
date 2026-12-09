#!/usr/bin/env python3
"""
Ouranix Single-Source-of-Truth Skill Assembler & Drift Auditor (`scripts/build_skills.py`).

Keeps Git completely free of copy-pasted duplicates while assembling 100% self-contained
skill bundles (for GitHub Releases or local `~/.gemini/config/skills/` installation):
  - Shared script `scripts/ouranix_canvas.py` (plus thin `scripts/ovox_studio.py` compat shim) is injected into every architectural/style skill
  - Shared script `scripts/ouranix_tcp.py` is injected into `ouranix_weak`
  - Shared references in `skills/_shared/*.md` are injected into flagship architect skills

Usage:
  python scripts/build_skills.py --check
  python scripts/build_skills.py --dist release --version 1.6.2
  python scripts/build_skills.py --install ~/.gemini/config/skills --skills ouranix_architect_survival ouranix_style_chinese
"""

from __future__ import annotations

import argparse
import hashlib
import shutil
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SKILLS_DIR = ROOT / "skills"
SHARED_REFS_DIR = SKILLS_DIR / "_shared"
CANVAS_SCRIPT = ROOT / "scripts" / "ouranix_canvas.py"
OVOX_SHIM_SCRIPT = ROOT / "scripts" / "ovox_studio.py"
TCP_SCRIPT = ROOT / "scripts" / "ouranix_tcp.py"

SHARED_REF_FILES = [
    "depth-and-anti-flatness.md",
    "ouranix-mcp-playbook.md",
    "reference-vision-protocol.md",
    "spectacle-and-signature-craft.md",
]

FLAGSHIP_ARCHITECT_SKILLS = {
    "ouranix_architect_survival",
    "ouranix_architect_color",
    "ouranix_architect_complex",
}


def discover_skills() -> list[Path]:
    return sorted(
        d for d in SKILLS_DIR.iterdir()
        if d.is_dir() and not d.name.startswith("_") and (d / "SKILL.md").is_file()
    )


def collect_skill_files(skill_dir: Path) -> list[tuple[str, Path]]:
    """Return `(archive_rel_path, source_path)` pairs for one self-contained skill."""
    name = skill_dir.name
    entries: dict[str, Path] = {}

    for p in sorted(skill_dir.rglob("*")):
        if not p.is_file():
            continue
        if "__pycache__" in p.parts or p.suffix.lower() in {".pyc", ".pyo"}:
            continue
        rel = f"{name}/{p.relative_to(skill_dir).as_posix()}"
        entries[rel] = p

    if name == "ouranix_weak":
        if TCP_SCRIPT.is_file():
            entries[f"{name}/ouranix_tcp.py"] = TCP_SCRIPT
    else:
        if CANVAS_SCRIPT.is_file():
            entries[f"{name}/scripts/ouranix_canvas.py"] = CANVAS_SCRIPT
        if OVOX_SHIM_SCRIPT.is_file():
            entries[f"{name}/scripts/ovox_studio.py"] = OVOX_SHIM_SCRIPT

    if name in FLAGSHIP_ARCHITECT_SKILLS:
        for ref_name in SHARED_REF_FILES:
            ref_path = SHARED_REFS_DIR / ref_name
            if ref_path.is_file():
                entries.setdefault(f"{name}/references/{ref_name}", ref_path)

    return sorted(entries.items())


def write_skill_zip(zip_path: Path, skill_dirs: list[Path]) -> str:
    zip_path.parent.mkdir(parents=True, exist_ok=True)
    if zip_path.exists():
        zip_path.unlink()
    with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
        for sd in skill_dirs:
            for arc, src in collect_skill_files(sd):
                zf.write(src, arc)
    return hashlib.sha256(zip_path.read_bytes()).hexdigest()


def build_dist(dist_dir: Path, version: str) -> dict[str, str]:
    all_skills = discover_skills()
    by_name = {d.name: d for d in all_skills}
    style_skills = [d for d in all_skills if d.name.startswith("ouranix_style_")]

    packs: list[tuple[str, list[Path]]] = [
        (f"Ouranix-v{version}-Skills-All.zip", all_skills),
        (f"Ouranix-v{version}-Skill-Survival.zip", [by_name["ouranix_architect_survival"]]),
        (f"Ouranix-v{version}-Skill-Color.zip", [by_name["ouranix_architect_color"]]),
        (f"Ouranix-v{version}-Skill-Complex.zip", [by_name["ouranix_architect_complex"]]),
        (f"Ouranix-v{version}-Skills-All-Styles-8pack.zip", style_skills),
        (f"Ouranix-v{version}-Skill-Weak.zip", [by_name["ouranix_weak"]]),
    ]

    hashes: dict[str, str] = {}
    for zip_name, dirs in packs:
        zp = dist_dir / zip_name
        sha = write_skill_zip(zp, dirs)
        hashes[zip_name] = sha
        print(f"  [SKILL PACK] {zip_name:44s} {zp.stat().st_size / 1024:6.1f} KB  sha256={sha[:12]}")
    return hashes


def install_skills(target_dir: Path, names: list[str] | None) -> None:
    all_skills = discover_skills()
    selected = [d for d in all_skills if not names or d.name in names]
    if not selected:
        raise SystemExit("No matching skills found to install.")
    target_dir.mkdir(parents=True, exist_ok=True)
    for sd in selected:
        dest_root = target_dir / sd.name
        if dest_root.exists():
            shutil.rmtree(dest_root)
        for rel, src in collect_skill_files(sd):
            out = target_dir / rel
            out.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(src, out)
        print(f"  [INSTALLED] {sd.name} -> {dest_root}")


def run_check() -> int:
    errors: list[str] = []
    if not CANVAS_SCRIPT.is_file():
        errors.append(f"Missing canonical script: {CANVAS_SCRIPT}")
    if not OVOX_SHIM_SCRIPT.is_file():
        errors.append(f"Missing compatibility shim: {OVOX_SHIM_SCRIPT}")
    if not TCP_SCRIPT.is_file():
        errors.append(f"Missing canonical script: {TCP_SCRIPT}")
    for ref_name in SHARED_REF_FILES:
        if not (SHARED_REFS_DIR / ref_name).is_file():
            errors.append(f"Missing canonical shared reference: skills/_shared/{ref_name}")

    # Enforce zero copy-pasted duplicates inside skills/
    for dup_pat in ("*/scripts/ouranix_canvas.py", "*/scripts/ovox_studio.py"):
        for dup in SKILLS_DIR.glob(dup_pat):
            errors.append(
                f"Duplicate script tracked in Git: {dup.relative_to(ROOT)} (managed centrally under scripts/)"
            )
    for skill_name in FLAGSHIP_ARCHITECT_SKILLS:
        for ref_name in SHARED_REF_FILES:
            dup = SKILLS_DIR / skill_name / "references" / ref_name
            if dup.is_file():
                errors.append(
                    f"Duplicate shared reference tracked in Git: {dup.relative_to(ROOT)} (use skills/_shared/{ref_name})"
                )

    skills = discover_skills()
    if len(skills) < 11:
        errors.append(f"Expected at least 11 skills in skills/, found {len(skills)}")

    if errors:
        for e in errors:
            print(f"[FAIL] {e}", file=sys.stderr)
        return 1
    print(f"[OK] Skill single-source-of-truth check passed ({len(skills)} skills, 0 duplicated scripts/refs).")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description="Build, install, or audit self-contained Ouranix skill bundles")
    ap.add_argument("--check", action="store_true", help="Verify single-source-of-truth integrity (no duplicate copies)")
    ap.add_argument("--dist", type=Path, help="Output directory for release skill ZIPs")
    ap.add_argument("--version", default="1.6.6-test.1", help="Version tag for ZIP filenames")
    ap.add_argument("--install", type=Path, help="Install self-contained skill folders into target directory")
    ap.add_argument("--skills", nargs="*", help="Optional subset of skill names for --install")
    args = ap.parse_args()

    if args.check:
        rc = run_check()
        if rc != 0:
            return rc
    if args.dist:
        build_dist(args.dist.resolve(), args.version)
    if args.install:
        install_skills(args.install.expanduser().resolve(), args.skills)
    if not (args.check or args.dist or args.install):
        return run_check()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
