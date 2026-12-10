#!/usr/bin/env python3
"""Cross-platform release layout, archive permissions, checksums, and launcher regressions."""

from __future__ import annotations

import json
import os
import shutil
import stat
import subprocess
import tarfile
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest.mock import patch

import package_release as release


class PackagingTests(unittest.TestCase):
    def setUp(self) -> None:
        self.temporary = tempfile.TemporaryDirectory(prefix="ouranix_package_test_")
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.binary = self.root / "input binary"
        self.binary.write_bytes(b"test executable")

    def bundle(self, platform: str) -> tuple[Path, Path]:
        bundle = self.root / f"Ouranix-test-{platform}"
        executable = release.copy_bundle_files(bundle, "1.4.2", platform, self.binary)
        return bundle, executable

    def test_all_platforms_only_include_distributable_files(self) -> None:
        for platform in release.PLATFORMS:
            with self.subTest(platform=platform):
                bundle, executable = self.bundle(platform)
                self.assertEqual(executable.read_bytes(), self.binary.read_bytes())
                self.assertEqual(executable.name, "ouranix.exe" if platform == "win64" else "ouranix")
                for directory in release.DATA_DIRS:
                    self.assertTrue((bundle / directory).is_dir())
                self.assertEqual(list((bundle / "assets").iterdir()), [])
                self.assertEqual(list((bundle / "projects").iterdir()), [])
                self.assertEqual(list((bundle / "library").iterdir()), [])
                self.assertFalse((bundle / "web").exists())
                self.assertFalse(any(path.suffix in (".jar", ".png") for path in bundle.rglob("*")))
                self.assertFalse(any("blind_eval" in path.name for path in bundle.rglob("*")))
                self.assertFalse(any(path.name.startswith("audit.jsonl") for path in bundle.rglob("*")))
                self.assertTrue((bundle / "skills" / "ouranix_weak" / "ouranix_tcp.py").is_file())
                self.assertTrue((bundle / "licenses" / "third-party-licenses.json").is_file())
                self.assertTrue((bundle / "licenses" / "THREEJS-LICENSE.txt").is_file())
                self.assertTrue((bundle / "MANUAL.md").is_file())
                suffix = ".bat" if platform == "win64" else ".sh"
                self.assertTrue((bundle / f"start_ouranix{suffix}").is_file())
                self.assertFalse((bundle / f"start_ouranix_weak{suffix}").exists())
                if platform == "macos-universal":
                    self.assertTrue((bundle / "start_ouranix.command").is_file())
                    self.assertNotIn(b"\r", (bundle / "start_ouranix.command").read_bytes())
                    self.assertFalse((bundle / "start_ouranix_weak.command").exists())
                else:
                    self.assertFalse((bundle / "start_ouranix.command").exists())
                if platform != "win64":
                    self.assertNotIn(b"\r", (bundle / "start_ouranix.sh").read_bytes())

    def test_zip_preserves_empty_directories_and_executable_permissions(self) -> None:
        bundle, _ = self.bundle("macos-universal")
        archive_path = self.root / "bundle.zip"
        release.write_bundle_zip(bundle, self.root, archive_path)
        with zipfile.ZipFile(archive_path) as archive:
            self.assertIsNone(archive.testzip())
            for name in (
                "ouranix",
                "start_ouranix.sh",
                "start_ouranix.command",
                "ouranix_tcp.py",
            ):
                info = archive.getinfo(f"{bundle.name}/{name}")
                self.assertEqual(info.create_system, 3)
                self.assertEqual(stat.S_IMODE(info.external_attr >> 16), 0o755)
            for directory in release.DATA_DIRS:
                self.assertTrue(archive.getinfo(f"{bundle.name}/{directory}/").is_dir())
            info = archive.getinfo(f"{bundle.name}/MANUAL.md")
            self.assertEqual(stat.S_IMODE(info.external_attr >> 16), 0o644)

    def test_tar_preserves_permissions_without_local_owner_details(self) -> None:
        bundle, _ = self.bundle("linux-x64")
        archive_path = self.root / "bundle.tar.gz"
        release.write_bundle_tar(bundle, archive_path)
        with tarfile.open(archive_path) as archive:
            for name in ("ouranix", "start_ouranix.sh"):
                self.assertEqual(archive.getmember(f"{bundle.name}/{name}").mode, 0o755)
            for info in archive.getmembers():
                self.assertEqual((info.uid, info.gid, info.uname, info.gname), (0, 0, "", ""))
                self.assertFalse(info.issym() or info.islnk())
            for directory in release.DATA_DIRS:
                self.assertTrue(archive.getmember(f"{bundle.name}/{directory}").isdir())

    def test_package_checksums_and_failed_smoke_preserve_previous_archive(self) -> None:
        source_root = release.ROOT
        copy_bundle = release.copy_bundle_files

        def copy_from_source(*args: object) -> Path:
            with patch.object(release, "ROOT", source_root):
                return copy_bundle(*args)

        version = "1.4.2"
        with patch.object(release, "ROOT", self.root), patch.object(release, "validate_version"), \
                patch.object(release, "run_check", return_value=0), \
                patch.object(release.subprocess, "check_output", return_value=f"ouranix {version}\n"), \
                patch.object(release, "copy_bundle_files", side_effect=copy_from_source), \
                patch.object(release, "smoke_test_bundle") as smoke:
            for platform in release.PLATFORMS:
                with self.subTest(platform=platform):
                    archive = release.package_bundle(self.binary, version, platform, skip_skills=True)
                    smoke.assert_called_with(unittest.mock.ANY, version, platform)
                    sums = (archive.parent / f"SHA256SUMS-{platform}.txt").read_text().splitlines()
                    self.assertEqual(sums[0], f"{release.sha256_file(archive)}  {archive.name}")
                    self.assertTrue(sums[1].startswith(release.sha256_file(self.binary) + "  "))
                    manifest = json.loads((archive.parent / f"release-manifest-{platform}.json").read_text(encoding="utf-8"))
                    self.assertEqual(manifest["schemaVersion"], "1.0.0")
                    self.assertEqual(manifest["version"], version)
                    self.assertEqual(manifest["platform"], platform)
                    bundle_art = next(a for a in manifest["artifacts"] if a["kind"] == "bundle")
                    self.assertEqual(bundle_art["filename"], archive.name)
                    self.assertEqual(bundle_art["sha256"], release.sha256_file(archive))
                    self.assertEqual(bundle_art["bytes"], archive.stat().st_size)
                    # Release skill packaging must emit ONLY Skills-All.zip (never split zips or blind eval)
                    skill_dist = self.root / f"skills_check_{platform}"
                    hashes = release.build_dist(skill_dist, version)
                    self.assertEqual(list(hashes.keys()), [f"Ouranix-v{version}-Skills-All.zip"])
                    before = archive.read_bytes()
                    smoke.side_effect = RuntimeError("smoke failed")
                    with self.assertRaisesRegex(RuntimeError, "smoke failed"):
                        release.package_bundle(self.binary, version, platform, skip_skills=True)
                    self.assertEqual(archive.read_bytes(), before)
                    smoke.side_effect = None
            self.assertFalse(list((self.root / "release").glob(".package-*")))

    def test_release_version_must_match_cargo(self) -> None:
        with self.assertRaises(ValueError):
            release.validate_version("0.0.0")

    def test_posix_launcher_preserves_cwd_and_spaced_arguments(self) -> None:
        shell = shutil.which("sh")
        if shell is None and os.name == "nt":
            git = shutil.which("git")
            candidate = Path(git).parent.parent / "bin" / "bash.exe" if git else None
            if candidate and candidate.is_file():
                shell = str(candidate)
        if shell is None:
            self.skipTest("No POSIX shell installed")
        bundle, executable = self.bundle("macos-universal")
        executable.write_bytes(b"#!/bin/sh\nprintf 'CWD=%s\\n' \"$PWD\"\nprintf 'ARG=%s\\n' \"$@\"\n")
        executable.chmod(0o755)
        cwd = self.root / "unrelated directory"
        cwd.mkdir()
        env = {**os.environ, "OURANIX_NO_BROWSER": "1", "OURANIX_PORT": "18760", "OURANIX_TCP_PORT": "0"}
        for script, profile in (
            ("start_ouranix.sh", "full"),
            ("start_ouranix.command", "full"),
        ):
            for overrides in ([], ["--port", "18762", "--profile", "full"], ["--port=18763", "--tcp-port=0"]):
                result = subprocess.run([
                    shell, str(bundle / script), "--data-dir", "relative data", "--no-gpu", *overrides,
                ], cwd=cwd, env={**env, "OURANIX_PROFILE": "full"}, capture_output=True, text=True, check=True)
                output = result.stdout
                self.assertIn("/unrelated directory\n", output.replace("\\", "/"))
                self.assertIn("ARG=serve\nARG=--open-browser\n", output)
                self.assertIn(f"ARG=--profile\nARG={profile}\n", output)
                self.assertIn("ARG=--port\nARG=18760\nARG=--tcp-port\nARG=0\n", output)
                self.assertIn("ARG=--data-dir\nARG=relative data\nARG=--no-gpu\n", output)
                for argument in overrides:
                    self.assertIn(f"ARG={argument}\n", output)
                self.assertNotIn("http://", output, "Only the parsed Rust listener may announce a URL")
        self.assertEqual(list(cwd.iterdir()), [])


if __name__ == "__main__":
    unittest.main()
