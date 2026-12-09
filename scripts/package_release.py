#!/usr/bin/env python3
"""Package clean portable Windows, Linux, and macOS releases with embedded web assets."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import zipfile
from datetime import datetime, timezone
from pathlib import Path

from build_skills import build_dist, install_skills, run_check

ROOT = Path(__file__).resolve().parent.parent
PLATFORMS = ("win64", "linux-x64", "macos-universal")
DATA_DIRS = ("assets", "projects", "exports", "mods", "library", "resourcepacks", "client_jars")


def sha256_file(path: Path) -> str:
    with path.open("rb") as handle:
        return hashlib.file_digest(handle, "sha256").hexdigest()


def validate_version(version: str) -> None:
    cargo_version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    if version != cargo_version:
        raise ValueError(f"Release version {version!r} must match Cargo.toml ({cargo_version})")


def copy_bundle_files(bundle_dir: Path, version: str, platform: str, binary: Path) -> Path:
    """Copy only distributable inputs, never local runtime data or extracted textures."""
    for directory in DATA_DIRS:
        (bundle_dir / directory).mkdir(parents=True, exist_ok=True)
    executable = bundle_dir / ("ouranix.exe" if platform == "win64" else "ouranix")
    shutil.copy2(binary, executable)
    if platform != "win64":
        executable.chmod(0o755)

    if platform == "win64":
        launchers: tuple[str, ...] = ("start_ouranix.bat", "start_ouranix_weak.bat")
    elif platform == "macos-universal":
        launchers = (
            "start_ouranix.sh",
            "start_ouranix_weak.sh",
            "start_ouranix.command",
            "start_ouranix_weak.command",
        )
    else:
        launchers = ("start_ouranix.sh", "start_ouranix_weak.sh")
    for filename in (*launchers, "README.md", "LICENSE", "THIRD_PARTY_NOTICES.md"):
        destination = bundle_dir / filename
        shutil.copy2(ROOT / filename, destination)
        if filename.endswith((".sh", ".command")):
            destination.write_bytes(destination.read_bytes().replace(b"\r\n", b"\n"))
            destination.chmod(0o755)
    for filename in ("SECURITY.md", "PROVENANCE.md", "MANUAL.md"):
        shutil.copy2(ROOT / "docs" / filename, bundle_dir / filename)
    licenses_src = ROOT / "licenses"
    if licenses_src.is_dir():
        licenses_dst = bundle_dir / "licenses"
        licenses_dst.mkdir(parents=True, exist_ok=True)
        for lic_file in sorted(licenses_src.iterdir()):
            if lic_file.is_file():
                shutil.copy2(lic_file, licenses_dst / lic_file.name)
    (bundle_dir / "configs").mkdir()
    for source in sorted((ROOT / "configs").iterdir()):
        if source.is_file() and source.name not in (".env", "ouranix.env"):
            shutil.copy2(source, bundle_dir / "configs" / source.name)
    install_skills(bundle_dir / "skills", None)
    shutil.copy2(ROOT / "scripts" / "ouranix_tcp.py", bundle_dir / "ouranix_tcp.py")
    if platform != "win64":
        (bundle_dir / "ouranix_tcp.py").chmod(0o755)
        for py_file in (bundle_dir / "skills").rglob("*.py"):
            py_file.chmod(0o755)

    (bundle_dir / "client_jars" / "README.txt").write_text(
        "Drop your legitimately owned Minecraft Java client .jar here, or pass --mc-jar <path>.\n"
        "Ouranix never distributes Mojang textures. All extracted textures stay local.\n",
        encoding="utf-8",
    )
    (bundle_dir / "PORTABLE.txt").write_text(
        f"Ouranix v{version} ({platform})\n\n"
        "The executable contains the Studio, offline manual, and clean-room metadata.\n"
        "No external web folder, Node.js, Python, or network access is needed to run it.\n"
        "Runtime data defaults to the executable's directory, regardless of launch directory.\n"
        "Use --data-dir <writable-directory> or OURANIX_DATA_DIR to relocate runtime data.\n"
        "Use serve --web-dir <directory> or OURANIX_WEB_DIR for an explicit frontend override.\n"
        "Missing metadata is initialized on first run; existing user files are never overwritten.\n\n"
        "Stop the running instance before upgrading. Preserve projects/, library/, mods/,\n"
        "resourcepacks/, client_jars/, exports/, assets/, and ouranix_config.json.\n"
        "Extract upgrades to a new folder and move your data, or keep a separate --data-dir.\n\n"
        "Windows: start_ouranix.bat (or start_ouranix_weak.bat).\n"
        "macOS: double-click start_ouranix.command (or run ./start_ouranix.sh in Terminal).\n"
        "Linux: ./start_ouranix.sh (or ./start_ouranix_weak.sh).\n"
        "If executable bits were lost: chmod +x ouranix start_ouranix*.sh start_ouranix*.command\n"
        "macOS only, if Gatekeeper blocks a trusted download: xattr -dr com.apple.quarantine .\n"
        "Set OURANIX_NO_BROWSER=1 for headless launch. HTTP defaults to 7860, TCP to 7861.\n",
        encoding="utf-8",
    )
    return executable


def archive_mode(path: Path) -> int:
    if path.is_dir():
        return stat.S_IFDIR | 0o755
    executable = path.name == "ouranix" or path.suffix in (".sh", ".command", ".py")
    return stat.S_IFREG | (0o755 if executable else 0o644)


def write_bundle_zip(bundle_dir: Path, rel_root: Path, zip_path: Path) -> None:
    with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        for path in (bundle_dir, *sorted(bundle_dir.rglob("*"))):
            name = path.relative_to(rel_root).as_posix() + ("/" if path.is_dir() else "")
            entry = zipfile.ZipInfo(name)
            entry.create_system = 3
            entry.external_attr = archive_mode(path) << 16
            entry.compress_type = zipfile.ZIP_DEFLATED
            archive.writestr(entry, b"" if path.is_dir() else path.read_bytes())


def write_bundle_tar(bundle_dir: Path, tar_path: Path) -> None:
    def normalize(entry: tarfile.TarInfo) -> tarfile.TarInfo:
        entry.uid = entry.gid = 0
        entry.uname = entry.gname = ""
        entry.mode = stat.S_IMODE(archive_mode(bundle_dir.parent / entry.name))
        return entry

    with tarfile.open(tar_path, "w:gz") as archive:
        archive.add(bundle_dir, arcname=bundle_dir.name, filter=normalize)


def smoke_test_bundle(executable: Path, version: str, platform: str) -> None:
    env = os.environ.copy()
    for key in ("OURANIX_DATA_DIR", "OURANIX_WEB_DIR", "OURANIX_AUTH_TOKEN", "OURANOS_AUTH_TOKEN", "OURANIX_MC_JAR"):
        env.pop(key, None)
    env["OURANIX_NO_AUTO_MC_JAR"] = "1"
    subprocess.run([
        sys.executable, str(ROOT / "scripts" / "ci_e2e_smoke.py"),
        "--bin", str(executable), "--expected-version", version,
    ], check=True, cwd=ROOT, env=env)
    if platform == "win64":
        # The deep suite writes projects, exports, and seed assets: keep release staging clean.
        with tempfile.TemporaryDirectory(prefix="ouranix_release_e2e_") as temporary:
            workspace = Path(temporary) / "portable app"
            shutil.copytree(executable.parent, workspace)
            subprocess.run([
                sys.executable, str(ROOT / "scripts" / "e2e_release_suite.py"),
                "--bundle", str(workspace), "--version", version,
            ], check=True, cwd=ROOT, env=env)


def package_bundle(binary: Path, version: str, platform: str, skip_smoke: bool = False, skip_skills: bool = False) -> Path:
    if platform not in PLATFORMS:
        raise ValueError(f"Unsupported platform: {platform}")
    validate_version(version)
    binary = binary.resolve(strict=True)
    actual_version = subprocess.check_output([str(binary), "--version"], text=True).strip()
    if actual_version != f"ouranix {version}":
        raise ValueError(f"Binary version mismatch: {actual_version!r}")
    if run_check() != 0:
        raise RuntimeError("Skill single-source-of-truth check failed")

    release = ROOT / "release"
    release.mkdir(exist_ok=True)
    name = f"Ouranix-v{version}-{platform}"
    extension = ".tar.gz" if platform == "linux-x64" else ".zip"
    archive_path = release / f"{name}{extension}"
    with tempfile.TemporaryDirectory(prefix=f".package-{platform}-", dir=release) as temporary:
        staging = Path(temporary)
        bundle = staging / name
        executable = copy_bundle_files(bundle, version, platform, binary)
        if not skip_smoke:
            smoke_test_bundle(executable, version, platform)
        staged_archive = staging / archive_path.name
        if extension == ".zip":
            write_bundle_zip(bundle, staging, staged_archive)
        else:
            write_bundle_tar(bundle, staged_archive)
        skill_hashes = {} if skip_skills else build_dist(staging, version)
        archive_sha = sha256_file(staged_archive)
        exec_sha = sha256_file(executable)
        sums = [
            f"{archive_sha}  {archive_path.name}",
            f"{exec_sha}  {name}/{executable.name}",
            *(f"{digest}  {filename}" for filename, digest in skill_hashes.items()),
        ]
        sums_name = f"SHA256SUMS-{platform}.txt"
        (staging / sums_name).write_text("\n".join(sums) + "\n", encoding="utf-8")

        manifest_artifacts = [
            {
                "kind": "bundle",
                "filename": archive_path.name,
                "platform": platform,
                "sha256": archive_sha,
                "bytes": staged_archive.stat().st_size,
            },
            {
                "kind": "executable",
                "filename": f"{name}/{executable.name}",
                "platform": platform,
                "sha256": exec_sha,
                "bytes": executable.stat().st_size,
            },
        ]
        for filename, digest in sorted(skill_hashes.items()):
            manifest_artifacts.append({
                "kind": "skill_pack",
                "filename": filename,
                "platform": "any",
                "sha256": digest,
                "bytes": (staging / filename).stat().st_size,
            })
        manifest_payload = {
            "schemaVersion": "1.0.0",
            "project": "Ouranix",
            "version": version,
            "license": "AGPL-3.0-or-later",
            "platform": platform,
            "generatedAt": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
            "checksumsFile": sums_name,
            "artifacts": manifest_artifacts,
        }
        manifest_name = f"release-manifest-{platform}.json"
        manifest_text = json.dumps(manifest_payload, indent=2, ensure_ascii=False) + "\n"
        (staging / manifest_name).write_text(manifest_text, encoding="utf-8", newline="\n")
        (staging / "release-manifest.json").write_text(manifest_text, encoding="utf-8", newline="\n")

        for filename in (archive_path.name, *skill_hashes, sums_name, manifest_name, "release-manifest.json"):
            (staging / filename).replace(release / filename)
    print(f"[PACKAGED] {archive_path} ({archive_path.stat().st_size / 1024 / 1024:.2f} MiB)")
    return archive_path


def main() -> None:
    parser = argparse.ArgumentParser(description="Package portable Ouranix releases (Python 3.11+)")
    parser.add_argument("--version", default="1.6.6-test.1")
    default_platform = "win64" if os.name == "nt" else "macos-universal" if sys.platform == "darwin" else "linux-x64"
    parser.add_argument("--platform", choices=PLATFORMS, default=default_platform)
    parser.add_argument("--bin", type=Path, help="Explicit release executable (honors CARGO_TARGET_DIR otherwise)")
    parser.add_argument("--skip-smoke", action="store_true", help="Skip release E2E tests (not recommended)")
    parser.add_argument("--skip-skills", action="store_true", help="Build only the platform archive")
    args = parser.parse_args()
    if args.platform == "macos-universal" and args.bin is None:
        from package_macos import package_universal
        package_universal(args.version, args.skip_smoke, args.skip_skills)
        return
    target = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))
    binary = args.bin or target / "release" / ("ouranix.exe" if args.platform == "win64" else "ouranix")
    package_bundle(binary, args.version, args.platform, args.skip_smoke, args.skip_skills)


if __name__ == "__main__":
    main()
