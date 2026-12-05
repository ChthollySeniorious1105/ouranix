#!/usr/bin/env python3
"""
Deterministic single-source-of-truth mirror sync for Ouranix -> ouranix-oss (public Source-Available repo).

Copies tracked source code, assets, configs, web UI, skills, docs, CI workflows, and governance docs
from the primary Ouranix workspace into the public mirror directory while strictly excluding local
runtime state, build outputs, and private secrets (`keys/`, `target/`, `release/`, `projects/`,
`exports/`, `mods/`, `library/`, `resourcepacks/`, `ouranix_config.json`, `*.key`).
"""

import argparse
import hashlib
import shutil
import sys
from pathlib import Path

SYNC_FILES = [
    "Cargo.toml",
    "Cargo.lock",
    "LICENSE",
    "PROVENANCE.md",
    "README.md",
    "SECURITY.md",
    "THIRD_PARTY_NOTICES.md",
    "CONTRIBUTING.md",
    "ARCHITECTURE.md",
    "mcp_config.example.json",
    "start_ouranix.bat",
    "start_ouranix.command",
    "start_ouranix_weak.bat",
    "start_ouranix_weak.command",
]

SYNC_DIRS = [
    ".github",
    "assets",
    "configs",
    "docs",
    "fuzz",
    "scripts",
    "skills",
    "src",
    "tests",
    "web",
]

EXCLUDE_DIR_NAMES = {"__pycache__", ".git", "target", "release", "keys", "projects", "exports", "mods", "library", "resourcepacks", "client_jars"}
EXCLUDE_SUFFIXES = {".pyc", ".pyo", ".exe", ".dll", ".dylib", ".so", ".key", ".ouranix", ".ouranos", ".mp4"}
EXCLUDE_FILE_PREFIXES = ("me_stage",)
EXCLUDE_FILE_NAMES = {
    ".DS_Store",
    "Thumbs.db",
    "atlas.png",
    ".atlas_jar_stamp",
    "ouranix_config.json",
    "ouranos_config.json",
    "license.key",
    "render_promo.py",
    "test_ouranix_mcp_e2e.py",
    "test_ouranos_mcp_e2e.py",
}
LEGACY_ROOT_CLEANUP = [
    "assets/atlas.png",
    "assets/.atlas_jar_stamp",
    "CHANGELOG.md",
    "start_artismix.bat",
    "start_artismix.command",
    "start_artismix_weak.bat",
    "start_artismix_weak.command",
]


def file_sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def should_skip(rel_parts: tuple[str, ...], path: Path) -> bool:
    if any(p in EXCLUDE_DIR_NAMES for p in rel_parts):
        return True
    if path.suffix.lower() in EXCLUDE_SUFFIXES:
        return True
    if path.name in EXCLUDE_FILE_NAMES or any(path.name.startswith(pfx) for pfx in EXCLUDE_FILE_PREFIXES):
        return True
    return False


def collect_expected(src_root: Path) -> dict[Path, Path]:
    out: dict[Path, Path] = {}
    for fname in SYNC_FILES:
        p = src_root / fname
        if p.is_file():
            out[Path(fname)] = p
    for dname in SYNC_DIRS:
        d = src_root / dname
        if not d.is_dir():
            continue
        for item in d.rglob("*"):
            if not item.is_file():
                continue
            rel = item.relative_to(src_root)
            if should_skip(rel.parts, item):
                continue
            out[rel] = item
    return out


def sync(src_root: Path, dst_root: Path, dry_run: bool = False) -> tuple[int, int, int]:
    expected = collect_expected(src_root)
    copied = 0
    unchanged = 0
    removed = 0

    for rel, src_path in sorted(expected.items()):
        dst_path = dst_root / rel
        if dst_path.is_file() and file_sha256(src_path) == file_sha256(dst_path):
            unchanged += 1
            continue
        copied += 1
        if dry_run:
            print(f"[DRY-RUN COPY] {rel}")
        else:
            dst_path.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(src_path, dst_path)

    # Prune stale files inside synced directories that no longer exist in src_root
    for dname in SYNC_DIRS:
        dst_dir = dst_root / dname
        if not dst_dir.is_dir():
            continue
        for item in list(dst_dir.rglob("*")):
            if not item.is_file():
                continue
            rel = item.relative_to(dst_root)
            if should_skip(rel.parts, item):
                continue
            if rel not in expected:
                removed += 1
                if dry_run:
                    print(f"[DRY-RUN REMOVE] {rel}")
                else:
                    item.unlink()

    # Remove legacy pre-rename root launch scripts from mirror
    for old_root in LEGACY_ROOT_CLEANUP:
        old_p = dst_root / old_root
        if old_p.is_file():
            removed += 1
            if dry_run:
                print(f"[DRY-RUN REMOVE] {old_root}")
            else:
                old_p.unlink()

    return copied, unchanged, removed


def main() -> int:
    ap = argparse.ArgumentParser(description="Sync primary Ouranix repo -> public Source-Available mirror")
    ap.add_argument("--src", default=str(Path(__file__).resolve().parent.parent), help="Source primary repo root")
    ap.add_argument("--dst", required=True, help="Destination public mirror repo root (e.g. ../ouranix-oss)")
    ap.add_argument("--dry-run", action="store_true", help="Preview changes without modifying files")
    args = ap.parse_args()

    src_root = Path(args.src).resolve()
    dst_root = Path(args.dst).resolve()
    if not (src_root / "Cargo.toml").is_file():
        print(f"ERROR: {src_root} is not a valid Ouranix repository", file=sys.stderr)
        return 2
    if not dst_root.is_dir():
        print(f"ERROR: destination mirror {dst_root} does not exist", file=sys.stderr)
        return 2
    if src_root == dst_root:
        print("ERROR: --src and --dst must be different directories", file=sys.stderr)
        return 2

    copied, unchanged, removed = sync(src_root, dst_root, dry_run=args.dry_run)
    mode = "DRY-RUN" if args.dry_run else "SYNCED"
    print(f"[{mode}] {src_root} -> {dst_root}: {copied} updated, {unchanged} unchanged, {removed} pruned")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
