#!/usr/bin/env python3
"""Eval-only fixture tests for the archived 14-tool weak-profile schema.

Moved out of the main runtime test suite when `?profile=weak` was retired (HTTP 410 Gone).
Validates that the archived fixture stays aligned with the canonical 51-tool manifest and
remains free of hardcoded style/material sample leakage.
"""

from __future__ import annotations

import json
import unittest
from pathlib import Path

FIXTURE_DIR = Path(__file__).resolve().parent
REPO_ROOT = FIXTURE_DIR.parent.parent.parent
WEAK_MANIFEST_PATH = FIXTURE_DIR / "weak_tools_manifest.json"
CANONICAL_MANIFEST_PATH = REPO_ROOT / "src" / "mcp" / "manifest.json"


class WeakProfileFixtureTests(unittest.TestCase):
    def test_archived_weak_manifest_has_14_canonical_tools(self) -> None:
        weak_tools = json.loads(WEAK_MANIFEST_PATH.read_text(encoding="utf-8"))
        canonical_tools = json.loads(CANONICAL_MANIFEST_PATH.read_text(encoding="utf-8"))
        canonical_names = {t["name"] for t in canonical_tools}

        self.assertIsInstance(weak_tools, list)
        self.assertEqual(len(weak_tools), 14, "Archived weak manifest must contain exactly 14 tools")

        names = [t["name"] for t in weak_tools]
        self.assertEqual(len(names), len(set(names)), "Duplicate tool names in weak fixture")
        for name in names:
            self.assertIn(name, canonical_names, f"Archived weak tool '{name}' missing from canonical manifest")

        raw = json.dumps(weak_tools, ensure_ascii=False)
        self.assertLess(len(raw), 20_000, f"Archived weak schema must stay < 20 KB, got {len(raw)}")

        bs = next(t for t in weak_tools if t["name"] == "ouranix_build_structure")
        kind_enum = bs["inputSchema"]["properties"]["kind"]["enum"]
        self.assertGreaterEqual(len(kind_enum), 30, "Archived ouranix_build_structure.kind enum must stay complete")

    def test_archived_weak_manifest_has_no_hardcoded_style_or_palette_samples(self) -> None:
        raw_lower = WEAK_MANIFEST_PATH.read_text(encoding="utf-8").lower()
        for forbidden in (
            "oak_planks",
            "spruce_planks",
            "deepslate_bricks",
            "quartz_block",
            "prismarine",
            "gothic",
            "baroque",
            "renaissance",
            "objective aesthetic",
            "objective craft gate",
            "bypass_craft_gate",
        ):
            self.assertNotIn(
                forbidden,
                raw_lower,
                f"Archived weak manifest must not leak hardcoded sample token '{forbidden}'",
            )

    def test_archived_legacy_configs_moved_out_of_configs_dir(self) -> None:
        for filename in ("weak_model_http_mcp.json", "weak_model_sse_mcp.json"):
            self.assertTrue((FIXTURE_DIR / filename).is_file(), f"Missing archived fixture {filename}")
            self.assertFalse(
                (REPO_ROOT / "configs" / filename).exists(),
                f"Retired config configs/{filename} should not remain in active configs/",
            )


if __name__ == "__main__":
    unittest.main()
