#!/usr/bin/env python3
"""
Ouranix Cross-Checker Per-Release SHA-256 Manifest & Known-Good / Known-Bad Vector Verifier.

License: MIT (see bench/LICENSE and LICENSE-EXCEPTIONS.md).
Only builds whose SHA-256 matches the official manifest may be called the Ouranix Cross-Checker.
"""

from __future__ import annotations

import argparse
import gzip
import hashlib
import json
import re
import struct
import sys
import tomllib
from pathlib import Path
from typing import Any

BENCH_DIR = Path(__file__).resolve().parent
ROOT = BENCH_DIR.parent
VECTORS_DIR = BENCH_DIR / "vectors"
MANIFEST_JSON = BENCH_DIR / "CROSS_CHECKER_SHA256.json"
SUMS_TXT = BENCH_DIR / "SHA256SUMS.txt"

# Canonical files sealed for every Ouranix Cross-Checker release (relative to repo root).
CANONICAL_FILES: tuple[str, ...] = (
    "bench/verify.py",
    "bench/eval_agents.py",
    "bench/checksums.py",
    "bench/LICENSE",
    "bench/vectors/known_good.litematic",
    "bench/vectors/known_bad.litematic",
    "bench/vectors/expected_verdicts.json",
)
BINARY_EXTS = {".litematic", ".schem", ".schematic", ".nbt", ".zip", ".png", ".webp"}


def canonical_file_hash(rel_path: str, root: Path = ROOT) -> tuple[str, int, str]:
    """Return (sha256_hex, byte_length, mode) using exact raw bytes for binaries and LF bytes for text."""
    fp = root / rel_path
    if not fp.is_file():
        raise FileNotFoundError(f"Missing canonical Cross-Checker file: {rel_path}")
    raw = fp.read_bytes()
    if fp.suffix.lower() in BINARY_EXTS:
        return hashlib.sha256(raw).hexdigest(), len(raw), "raw"
    lf = raw.replace(b"\r\n", b"\n")
    return hashlib.sha256(lf).hexdigest(), len(lf), "lf"


def _cargo_version(root: Path = ROOT) -> str:
    cargo = root / "Cargo.toml"
    if not cargo.is_file():
        return "unknown"
    return str(tomllib.loads(cargo.read_text(encoding="utf-8"))["package"]["version"])


def _verifier_version(root: Path = ROOT) -> str:
    vpy = (root / "bench" / "verify.py").read_text(encoding="utf-8")
    m = re.search(r'"verifier"\s*:\s*"([^"]+)"', vpy)
    return m.group(1) if m else "unknown"


# ---------------------------------------------------------------------------
# Deterministic Minimal Litematica v7 Generator for Canonical Test Vectors
# ---------------------------------------------------------------------------

class _NbtWriter:
    def __init__(self) -> None:
        self.buf = bytearray()

    def _str(self, s: str) -> None:
        b = s.encode("utf-8")
        self.buf.extend(struct.pack(">H", len(b)))
        self.buf.extend(b)

    def _hdr(self, tag: int, name: str) -> None:
        self.buf.append(tag)
        self._str(name)

    def start_compound(self, name: str) -> None:
        self._hdr(10, name)

    def end_compound(self) -> None:
        self.buf.append(0)

    def int(self, name: str, val: int) -> None:
        self._hdr(3, name)
        self.buf.extend(struct.pack(">i", val))

    def string(self, name: str, val: str) -> None:
        self._hdr(8, name)
        self._str(val)

    def long_array(self, name: str, vals: list[int]) -> None:
        self._hdr(12, name)
        self.buf.extend(struct.pack(">i", len(vals)))
        for v in vals:
            self.buf.extend(struct.pack(">q", v))

    def start_list(self, name: str, elem_tag: int, length: int) -> None:
        self._hdr(9, name)
        self.buf.append(elem_tag)
        self.buf.extend(struct.pack(">i", length))


def _write_deterministic_litematic(
    path: Path,
    name: str,
    blocks: dict[tuple[int, int, int], str],
    size: tuple[int, int, int],
) -> None:
    sw, sh, sd = size
    pal = ["minecraft:air"]
    pal_map = {"minecraft:air": 0}
    indices: list[int] = []
    non_air = 0
    for ly in range(sh):
        for lz in range(sd):
            for lx in range(sw):
                spec = blocks.get((lx, ly, lz), "minecraft:air")
                if spec != "minecraft:air":
                    non_air += 1
                if spec not in pal_map:
                    pal_map[spec] = len(pal)
                    pal.append(spec)
                indices.append(pal_map[spec])

    bits = max(2, (len(pal) - 1).bit_length()) if len(pal) > 1 else 2
    n_longs = max(1, (len(indices) * bits + 63) // 64)
    packed = [0] * n_longs
    for i, val in enumerate(indices):
        sb = i * bits
        li = sb >> 6
        bo = sb & 63
        packed[li] |= (val << bo) & 0xFFFFFFFFFFFFFFFF
        if bo + bits > 64:
            packed[li + 1] |= (val >> (64 - bo)) & 0xFFFFFFFFFFFFFFFF
    signed = [v - (1 << 64) if v >= (1 << 63) else v for v in packed]

    w = _NbtWriter()
    w.start_compound("")
    w.int("Version", 7)
    w.int("SubVersion", 1)
    w.int("MinecraftDataVersion", 4671)
    w.start_compound("Metadata")
    w.string("Name", name)
    w.int("TotalBlocks", non_air)
    w.start_compound("EnclosingSize")
    w.int("x", sw)
    w.int("y", sh)
    w.int("z", sd)
    w.end_compound()
    w.end_compound()
    w.start_compound("Regions")
    w.start_compound("main")
    w.start_compound("Position")
    w.int("x", 0)
    w.int("y", 0)
    w.int("z", 0)
    w.end_compound()
    w.start_compound("Size")
    w.int("x", sw)
    w.int("y", sh)
    w.int("z", sd)
    w.end_compound()
    w.start_list("BlockStatePalette", 10, len(pal))
    for spec in pal:
        w.string("Name", spec)
        w.end_compound()
    w.long_array("BlockStates", signed)
    w.end_compound()
    w.end_compound()
    w.end_compound()
    path.parent.mkdir(parents=True, exist_ok=True)
    # mtime=0 guarantees byte-exact deterministic gzip across OS/time.
    path.write_bytes(gzip.compress(bytes(w.buf), compresslevel=9, mtime=0))


def _make_base_room(
    with_door: bool,
    roof_hole: bool,
    x0: int = 3,
    z0: int = 3,
    w: int = 9,
    d: int = 9,
    canvas: tuple[int, int] = (15, 15),
    add_ground: bool = True,
) -> dict[tuple[int, int, int], str]:
    blocks: dict[tuple[int, int, int], str] = {}
    if add_ground:
        for x in range(canvas[0]):
            for z in range(canvas[1]):
                blocks[(x, 0, z)] = "minecraft:grass_block"
    x1 = x0 + w - 1
    z1 = z0 + d - 1
    mx = (x0 + x1) // 2
    mz = (z0 + z1) // 2
    for x in range(x0, x1 + 1):
        for z in range(z0, z1 + 1):
            blocks[(x, 1, z)] = "minecraft:oak_planks"
            if not (roof_hole and x == mx and z == mz):
                blocks[(x, 6, z)] = "minecraft:stone_bricks"
            for y in range(2, 6):
                if x in (x0, x1) or z in (z0, z1):
                    blocks[(x, y, z)] = "minecraft:bricks"
    if with_door:
        for y in (2, 3, 4):
            blocks.pop((mx, y, z1), None)
    return blocks


def generate_vectors(root: Path = ROOT) -> None:
    """Regenerate deterministic known-good and known-bad .litematic vectors + expected_verdicts.json."""
    vdir = root / "bench" / "vectors"
    vdir.mkdir(parents=True, exist_ok=True)

    # 1. Known-good vector: grounded, watertight, walkable room with open doorway (0 L0 defects).
    good_blocks = _make_base_room(with_door=True, roof_hole=False)
    good_path = vdir / "known_good.litematic"
    _write_deterministic_litematic(good_path, "ouranix_vector_known_good", good_blocks, (15, 10, 15))

    # 2. Known-bad vector: 25x10x15 two-room scene triggering ALL 4 L0 physical gates simultaneously:
    #    - West room (open door) has an open roof sky hole -> roof_open_holes >= 1
    #    - East room (solid roof, no door) is completely sealed -> interior_reachable FAIL (sealed_rooms >= 1)
    #    - Disconnected mid-air stone_bricks pair -> floating_clusters == 1
    #    - Sand & gravel attached laterally to solid walls over air -> unsupported_gravity_blocks == 2
    bad_blocks = _make_base_room(with_door=True, roof_hole=True, x0=2, z0=3, w=9, d=9, canvas=(25, 15), add_ground=True)
    bad_blocks.update(
        _make_base_room(with_door=False, roof_hole=False, x0=14, z0=3, w=9, d=9, canvas=(25, 15), add_ground=False)
    )
    bad_blocks[(1, 8, 1)] = "minecraft:stone_bricks"
    bad_blocks[(2, 8, 1)] = "minecraft:stone_bricks"
    bad_blocks[(11, 3, 7)] = "minecraft:sand"
    bad_blocks[(23, 3, 7)] = "minecraft:gravel"
    bad_path = vdir / "known_bad.litematic"
    _write_deterministic_litematic(bad_path, "ouranix_vector_known_bad", bad_blocks, (25, 10, 15))

    expected = {
        "schema": "ouranix.cross_checker_vectors.v1",
        "license": "MIT",
        "vectors": {
            "known_good": {
                "file": "bench/vectors/known_good.litematic",
                "description": "Clean grounded 15x10x15 walkable brick structure with open doorway and watertight roof; MUST PASS all 4 L0 gates.",
                "expected": {
                    "formats_all_valid": True,
                    "l0_passed": True,
                    "gates": {
                        "floating_clusters": {"passed": True, "count": 0},
                        "unsupported_gravity_blocks": {"passed": True, "count": 0},
                        "roof_open_holes": {"passed": True, "count": 0},
                        "interior_reachable": {"passed": True, "min_reachable_cells": 40, "sealed_rooms": 0},
                    },
                },
            },
            "known_bad": {
                "file": "bench/vectors/known_bad.litematic",
                "description": "Valid 25x10x15 Litematica v7 artifact deliberately containing all 4 L0 physical failures (1 floating cluster, 2 unsupported gravity blocks, open roof sky hole in west room, sealed unreachable east room); MUST FAIL all 4 L0 gates.",
                "expected": {
                    "formats_all_valid": True,
                    "l0_passed": False,
                    "gates": {
                        "floating_clusters": {"passed": False, "count": 1},
                        "unsupported_gravity_blocks": {"passed": False, "count": 2},
                        "roof_open_holes": {"passed": False, "min_count": 1},
                        "interior_reachable": {"passed": False, "min_sealed_rooms": 1},
                    },
                },
            },
        },
    }
    (vdir / "expected_verdicts.json").write_bytes(
        (json.dumps(expected, indent=2, ensure_ascii=False) + "\n").encode("utf-8")
    )


def verify_vectors(root: Path = ROOT) -> list[str]:
    """Run bench/verify.py against known-good and known-bad vectors and compare with expected_verdicts.json."""
    errors: list[str] = []
    if str(root / "bench") not in sys.path:
        sys.path.insert(0, str(root / "bench"))
    import verify  # noqa: E402

    exp_path = root / "bench" / "vectors" / "expected_verdicts.json"
    if not exp_path.is_file():
        return [f"Missing test vectors spec: {exp_path}"]
    spec = json.loads(exp_path.read_text(encoding="utf-8"))
    for key, cfg in spec.get("vectors", {}).items():
        vpath = root / cfg["file"]
        if not vpath.is_file():
            errors.append(f"Missing vector artifact: {cfg['file']}")
            continue
        rep = verify.verify_artifacts(vpath)
        exp = cfg["expected"]
        if rep.get("formats_all_valid") is not exp["formats_all_valid"]:
            errors.append(f"Vector '{key}' formats_all_valid={rep.get('formats_all_valid')} != {exp['formats_all_valid']}")
        l0 = rep.get("l0_physical_gates", {})
        if l0.get("passed") is not exp["l0_passed"]:
            errors.append(f"Vector '{key}' l0_passed={l0.get('passed')} != {exp['l0_passed']}")
        gates = l0.get("gates", {})
        for gname, gexp in exp["gates"].items():
            gact = gates.get(gname, {})
            if gact.get("passed") is not gexp["passed"]:
                errors.append(f"Vector '{key}' gate '{gname}' passed={gact.get('passed')} != {gexp['passed']}")
            if "count" in gexp and gact.get("count") != gexp["count"]:
                errors.append(f"Vector '{key}' gate '{gname}' count={gact.get('count')} != {gexp['count']}")
            if "min_count" in gexp and int(gact.get("count", 0)) < gexp["min_count"]:
                errors.append(f"Vector '{key}' gate '{gname}' count={gact.get('count')} < {gexp['min_count']}")
            if "reachable_cells" in gexp and gact.get("reachable_cells") != gexp["reachable_cells"]:
                errors.append(
                    f"Vector '{key}' gate '{gname}' reachable_cells={gact.get('reachable_cells')} != {gexp['reachable_cells']}"
                )
            if "min_reachable_cells" in gexp and int(gact.get("reachable_cells", 0)) < gexp["min_reachable_cells"]:
                errors.append(
                    f"Vector '{key}' gate '{gname}' reachable_cells={gact.get('reachable_cells')} < {gexp['min_reachable_cells']}"
                )
            if "sealed_rooms" in gexp and gact.get("sealed_rooms") != gexp["sealed_rooms"]:
                errors.append(
                    f"Vector '{key}' gate '{gname}' sealed_rooms={gact.get('sealed_rooms')} != {gexp['sealed_rooms']}"
                )
            if "min_sealed_rooms" in gexp and int(gact.get("sealed_rooms", 0)) < gexp["min_sealed_rooms"]:
                errors.append(
                    f"Vector '{key}' gate '{gname}' sealed_rooms={gact.get('sealed_rooms')} < {gexp['min_sealed_rooms']}"
                )
    return errors


def build_manifest(release_version: str, root: Path = ROOT) -> dict[str, Any]:
    files_meta: dict[str, dict[str, Any]] = {}
    for rel in CANONICAL_FILES:
        digest, size, mode = canonical_file_hash(rel, root)
        files_meta[rel] = {"sha256": digest, "bytes": size, "hash_mode": mode}

    existing_releases: dict[str, Any] = {}
    old_path = root / "bench" / "CROSS_CHECKER_SHA256.json"
    if old_path.is_file():
        try:
            old = json.loads(old_path.read_text(encoding="utf-8"))
            if isinstance(old.get("releases"), dict):
                existing_releases.update(old["releases"])
        except Exception:
            pass

    ver_tag = f"v{release_version}" if not release_version.startswith("v") else release_version
    ver_num = release_version.lstrip("v")
    existing_releases[ver_tag] = {
        "verifier_version": _verifier_version(root),
        "verify_py_sha256": files_meta["bench/verify.py"]["sha256"],
        "eval_agents_py_sha256": files_meta["bench/eval_agents.py"]["sha256"],
        "known_good_sha256": files_meta["bench/vectors/known_good.litematic"]["sha256"],
        "known_bad_sha256": files_meta["bench/vectors/known_bad.litematic"]["sha256"],
    }

    return {
        "schema": "ouranix.cross_checker_manifest.v1",
        "name": "Ouranix Cross-Checker",
        "identity_rule": "Only builds whose SHA-256 matches this manifest may be called the Ouranix Cross-Checker.",
        "license": "MIT",
        "release_version": ver_num,
        "release_tag": ver_tag,
        "verifier_version": _verifier_version(root),
        "files": files_meta,
        "releases": dict(sorted(existing_releases.items())),
    }


def write_manifests(release_version: str, root: Path = ROOT) -> dict[str, Any]:
    manifest = build_manifest(release_version, root)
    json_bytes = (json.dumps(manifest, indent=2, ensure_ascii=False) + "\n").encode("utf-8")
    (root / "bench" / "CROSS_CHECKER_SHA256.json").write_bytes(json_bytes)

    lines = [
        f"# Ouranix Cross-Checker {manifest['release_tag']} (verifier {manifest['verifier_version']}) — Official SHA-256 Manifest",
        "# License: MIT (see bench/LICENSE and LICENSE-EXCEPTIONS.md)",
        "# Identity Rule: Only builds whose SHA-256 matches this manifest may be called the Ouranix Cross-Checker.",
        "# Text files are hashed with LF line endings; binary .litematic test vectors use exact raw bytes.",
    ]
    for rel in CANONICAL_FILES:
        meta = manifest["files"][rel]
        lines.append(f"{meta['sha256']}  {rel}")
    (root / "bench" / "SHA256SUMS.txt").write_bytes(("\n".join(lines) + "\n").encode("utf-8"))
    return manifest


def verify_all(root: Path = ROOT, check_cargo_version: bool = True) -> list[str]:
    errors: list[str] = []
    mpath = root / "bench" / "CROSS_CHECKER_SHA256.json"
    spath = root / "bench" / "SHA256SUMS.txt"
    if not mpath.is_file():
        return ["Missing bench/CROSS_CHECKER_SHA256.json"]
    if not spath.is_file():
        return ["Missing bench/SHA256SUMS.txt"]

    manifest = json.loads(mpath.read_text(encoding="utf-8"))
    if check_cargo_version and (root / "Cargo.toml").is_file():
        cargo_ver = _cargo_version(root)
        if manifest.get("release_version") != cargo_ver:
            errors.append(
                f"bench/CROSS_CHECKER_SHA256.json release_version={manifest.get('release_version')!r} "
                f"!= Cargo.toml ({cargo_ver!r}); run `python bench/checksums.py --generate`"
            )
    if manifest.get("verifier_version") != _verifier_version(root):
        errors.append(
            f"bench/CROSS_CHECKER_SHA256.json verifier_version={manifest.get('verifier_version')!r} "
            f"!= bench/verify.py ({_verifier_version(root)!r})"
        )

    recorded = manifest.get("files", {})
    sums_map: dict[str, str] = {}
    for line in spath.read_text(encoding="utf-8").splitlines():
        s = line.strip()
        if not s or s.startswith("#"):
            continue
        parts = s.split(None, 1)
        if len(parts) == 2:
            sums_map[parts[1].strip()] = parts[0].strip().lower()

    for rel in CANONICAL_FILES:
        try:
            actual_sha, actual_len, actual_mode = canonical_file_hash(rel, root)
        except FileNotFoundError as exc:
            errors.append(str(exc))
            continue
        meta = recorded.get(rel)
        if not isinstance(meta, dict):
            errors.append(f"bench/CROSS_CHECKER_SHA256.json missing entry for `{rel}`")
        else:
            if meta.get("sha256") != actual_sha or meta.get("bytes") != actual_len or meta.get("hash_mode") != actual_mode:
                errors.append(
                    f"Cross-Checker SHA-256 mismatch for `{rel}`: manifest=({meta.get('bytes')}B, {meta.get('sha256')}) "
                    f"!= actual=({actual_len}B, {actual_sha}). Run `python bench/checksums.py --generate`."
                )
        if sums_map.get(rel) != actual_sha:
            errors.append(
                f"bench/SHA256SUMS.txt mismatch for `{rel}`: recorded={sums_map.get(rel)} != actual={actual_sha}"
            )

    errors.extend(verify_vectors(root))
    return errors


def main() -> int:
    ap = argparse.ArgumentParser(description="Generate or verify Ouranix Cross-Checker SHA-256 manifest & test vectors")
    ap.add_argument("--generate", action="store_true", help="Regenerate test vectors and SHA-256 manifests for current release")
    ap.add_argument("--version", default=None, help="Release version override (defaults to Cargo.toml version)")
    ap.add_argument("--verify", action="store_true", help="Verify SHA-256 manifests and known-good/known-bad vectors (default)")
    ap.add_argument("--skip-cargo-version", action="store_true", help="Allow verifying standalone bench/ without Cargo.toml")
    args = ap.parse_args()

    if args.generate:
        ver = args.version or _cargo_version()
        generate_vectors()
        manifest = write_manifests(ver)
        errs = verify_all(check_cargo_version=not args.skip_cargo_version)
        if errs:
            for e in errs:
                print(f"[FAIL] {e}", file=sys.stderr)
            return 1
        print(
            f"[OK] Generated Ouranix Cross-Checker {manifest['release_tag']} manifest + known-good/known-bad vectors "
            f"(verify.py={manifest['files']['bench/verify.py']['sha256'][:16]}...)"
        )
        return 0

    errs = verify_all(check_cargo_version=not args.skip_cargo_version)
    if errs:
        for e in errs:
            print(f"[CROSS-CHECKER FAIL] {e}", file=sys.stderr)
        return 1
    manifest = json.loads(MANIFEST_JSON.read_text(encoding="utf-8"))
    print(
        f"[OK] Ouranix Cross-Checker {manifest['release_tag']} verified "
        f"({len(CANONICAL_FILES)} SHA-256 matches, known-good PASS, known-bad 4/4 L0 FAIL)."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
