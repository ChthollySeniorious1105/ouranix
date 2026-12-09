#!/usr/bin/env python3
"""Merge, ad-hoc sign, audit, and package an arm64 + x86_64 macOS release."""

from __future__ import annotations

import argparse
import os
import subprocess
import tempfile
from pathlib import Path

from package_release import ROOT, package_bundle, validate_version


def audit_macos_binary_clean(binary: Path) -> None:
    if b"/Users/runner/work" in binary.read_bytes():
        raise AssertionError("BUILD AUDIT FAILURE: runner path leaked into macOS binary")


def package_universal(version: str, skip_smoke: bool = False, skip_skills: bool = False) -> Path:
    validate_version(version)
    target = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))
    arm = target / "aarch64-apple-darwin" / "release" / "ouranix"
    intel = target / "x86_64-apple-darwin" / "release" / "ouranix"
    for binary in (arm, intel):
        if not binary.is_file():
            raise FileNotFoundError(f"Build both macOS targets first: {binary}")
    with tempfile.TemporaryDirectory(prefix="ouranix_universal_") as temporary:
        universal = Path(temporary) / "ouranix"
        subprocess.run(["lipo", "-create", str(arm), str(intel), "-output", str(universal)], check=True)
        subprocess.run(["strip", "-S", "-x", str(universal)], check=True)
        universal.chmod(0o755)
        subprocess.run(["codesign", "--force", "--sign", "-", str(universal)], check=True)
        architectures = subprocess.check_output(["lipo", "-archs", str(universal)], text=True).split()
        if set(architectures) != {"arm64", "x86_64"}:
            raise AssertionError(f"Invalid Universal architectures: {architectures}")
        subprocess.run(["codesign", "--verify", "--strict", str(universal)], check=True)
        audit_macos_binary_clean(universal)
        return package_bundle(universal, version, "macos-universal", skip_smoke, skip_skills)


def main() -> None:
    parser = argparse.ArgumentParser(description="Package portable Ouranix macOS Universal release")
    parser.add_argument("--version", default="1.6.6-test.1")
    parser.add_argument("--skip-smoke", action="store_true")
    parser.add_argument("--skip-skills", action="store_true")
    args = parser.parse_args()
    package_universal(args.version, args.skip_smoke, args.skip_skills)


if __name__ == "__main__":
    main()
