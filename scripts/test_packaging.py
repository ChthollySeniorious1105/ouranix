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
                self.assertTrue((bundle / "LICENSE-EXCEPTIONS.md").is_file())
                for removed in (
                    "start_ouranix.bat",
                    "start_ouranix.sh",
                    "start_ouranix.command",
                    "start_ouranix_weak.bat",
                    "start_ouranix_weak.sh",
                    "start_ouranix_weak.command",
                ):
                    self.assertFalse((bundle / removed).exists(), f"Unexpected wrapper script: {removed}")
                portable_txt = (bundle / "PORTABLE.txt").read_text(encoding="utf-8")
                self.assertNotIn("start_ouranix", portable_txt)

    def test_zip_preserves_empty_directories_and_executable_permissions(self) -> None:
        bundle, _ = self.bundle("macos-universal")
        archive_path = self.root / "bundle.zip"
        release.write_bundle_zip(bundle, self.root, archive_path)
        with zipfile.ZipFile(archive_path) as archive:
            self.assertIsNone(archive.testzip())
            for name in (
                "ouranix",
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
            for name in ("ouranix", "ouranix_tcp.py"):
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
                    self.assertIn("crossChecker", manifest)
                    self.assertIn("bench/verify.py", manifest["crossChecker"]["files"])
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


if __name__ == "__main__":
    unittest.main()
