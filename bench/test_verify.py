#!/usr/bin/env python3
"""
Unit & Adversarial Test Suite for Independent Artifact Verifier (`bench/test_verify.py`).

Verifies that `bench/verify.py` (stdlib-only, zero Ouranix imports):
  1. Accurately decodes binary Litematica v7 (`.litematic`), Sponge v3 (`.schem`),
     and Java Edition Anvil `.mca` save `.zip` archives (with `level.dat` + `region/r.0.0.mca`).
  2. Passes clean walkable structures on all 4 L0 physical gates and 3-format parity.
  3. Reliably catches every adversarial physical defect:
     - Floating masonry cluster (`floating_clusters > 0`)
     - Unsupported gravity blocks (`sand` over air / `gravel` over water)
     - Open roof sky hole in an enclosed room (`roof_open_holes > 0`)
     - Sealed unreachable hollow interior (`interior_reachable == False`)
     - Corrupt `Metadata.TotalBlocks` count in `.litematic`
     - Discrepancy between independent L0 check and engine audit JSON
"""

from __future__ import annotations

import gzip
import json
import struct
import sys
import tempfile
import unittest
import zipfile
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "bench"))

import verify  # noqa: E402


# ---------------------------------------------------------------------------
# Minimal Test NBT & Artifact Writers (strictly for unit tests)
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

    def short(self, name: str, val: int) -> None:
        self._hdr(2, name)
        self.buf.extend(struct.pack(">h", val))

    def int(self, name: str, val: int) -> None:
        self._hdr(3, name)
        self.buf.extend(struct.pack(">i", val))

    def string(self, name: str, val: str) -> None:
        self._hdr(8, name)
        self._str(val)

    def byte_array(self, name: str, data: bytes) -> None:
        self._hdr(7, name)
        self.buf.extend(struct.pack(">i", len(data)))
        self.buf.extend(data)

    def long_array(self, name: str, vals: list[int]) -> None:
        self._hdr(12, name)
        self.buf.extend(struct.pack(">i", len(vals)))
        for v in vals:
            self.buf.extend(struct.pack(">q", v))

    def start_list(self, name: str, elem_tag: int, length: int) -> None:
        self._hdr(9, name)
        self.buf.append(elem_tag)
        self.buf.extend(struct.pack(">i", length))


def write_test_litematic(
    path: Path,
    blocks: dict[tuple[int, int, int], str],
    size: tuple[int, int, int],
    override_total_blocks: int | None = None,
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
    w.string("Name", "test_build")
    w.int("TotalBlocks", non_air if override_total_blocks is None else override_total_blocks)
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
    path.write_bytes(gzip.compress(bytes(w.buf)))


def write_test_schem_v3(
    path: Path,
    blocks: dict[tuple[int, int, int], str],
    size: tuple[int, int, int],
) -> None:
    sw, sh, sd = size
    pal_map: dict[str, int] = {}
    vbytes = bytearray()
    for ly in range(sh):
        for lz in range(sd):
            for lx in range(sw):
                spec = blocks.get((lx, ly, lz), "minecraft:air")
                pid = pal_map.setdefault(spec, len(pal_map))
                v = pid
                while v >= 0x80:
                    vbytes.append((v & 0x7F) | 0x80)
                    v >>= 7
                vbytes.append(v)

    w = _NbtWriter()
    w.start_compound("")
    w.start_compound("Schematic")
    w.int("Version", 3)
    w.int("DataVersion", 4671)
    w.short("Width", sw)
    w.short("Height", sh)
    w.short("Length", sd)
    w.start_compound("Blocks")
    w.start_compound("Palette")
    for spec, pid in pal_map.items():
        w.int(spec, pid)
    w.end_compound()
    w.byte_array("Data", bytes(vbytes))
    w.end_compound()
    w.end_compound()
    w.end_compound()
    path.write_bytes(gzip.compress(bytes(w.buf)))


def write_test_mca_zip(
    path: Path,
    blocks: dict[tuple[int, int, int], str],
) -> None:
    """Write a minimal single-chunk (0..15, 0..15, 0..15) valid Java 1.21.11 save .zip."""
    ld = _NbtWriter()
    ld.start_compound("")
    ld.start_compound("Data")
    ld.string("LevelName", "TestSave")
    ld.int("DataVersion", 4671)
    ld.end_compound()
    ld.end_compound()
    level_dat = gzip.compress(bytes(ld.buf))

    # Build chunk (0, 0) section Y=0 (blocks 0..15 in x,y,z)
    pal = ["minecraft:air"]
    pal_map = {"minecraft:air": 0}
    indices = [0] * 4096
    for (x, y, z), spec in blocks.items():
        if 0 <= x < 16 and 0 <= y < 16 and 0 <= z < 16 and spec != "minecraft:air":
            pid = pal_map.setdefault(spec, len(pal))
            if pid == len(pal):
                pal.append(spec)
            indices[(y * 16 + z) * 16 + x] = pid

    cw = _NbtWriter()
    cw.start_compound("")
    cw.int("DataVersion", 4671)
    cw.int("xPos", 0)
    cw.int("zPos", 0)
    cw.string("Status", "minecraft:full")
    cw.start_list("sections", 10, 1)
    cw.start_compound("block_states")
    cw.start_list("palette", 10, len(pal))
    for spec in pal:
        cw.string("Name", spec)
        cw.end_compound()
    if len(pal) > 1:
        bits = max(4, (len(pal) - 1).bit_length())
        per_long = 64 // bits
        n_longs = (4096 + per_long - 1) // per_long
        longs = [0] * n_longs
        for i, val in enumerate(indices):
            li = i // per_long
            bo = (i % per_long) * bits
            longs[li] |= (val << bo) & 0xFFFFFFFFFFFFFFFF
        signed = [v - (1 << 64) if v >= (1 << 63) else v for v in longs]
        cw.long_array("data", signed)
    cw.end_compound()
    cw.end_compound()
    cw.end_compound()

    comp_chunk = zlib.compress(bytes(cw.buf))
    payload = struct.pack(">I", len(comp_chunk) + 1) + bytes([2]) + comp_chunk
    sectors_needed = (len(payload) + 4095) // 4096
    padded_chunk = payload + b"\x00" * (sectors_needed * 4096 - len(payload))

    loc_table = bytearray(4096)
    loc_entry = (2 << 8) | sectors_needed
    struct.pack_into(">I", loc_table, 0, loc_entry)
    ts_table = bytes(4096)
    mca_bytes = bytes(loc_table) + ts_table + padded_chunk

    with zipfile.ZipFile(path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        zf.writestr("TestSave/level.dat", level_dat)
        zf.writestr("TestSave/region/r.0.0.mca", mca_bytes)


def make_clean_walkable_room(with_door: bool = True, roof_hole: bool = False) -> dict[tuple[int, int, int], str]:
    """Build a 15x10x15 scene: ground slab at y=0, 9x6x9 hollow brick room at x=3..11, z=3..11, y=1..6."""
    blocks: dict[tuple[int, int, int], str] = {}
    for x in range(15):
        for z in range(15):
            blocks[(x, 0, z)] = "minecraft:grass_block"
    for x in range(3, 12):
        for z in range(3, 12):
            blocks[(x, 1, z)] = "minecraft:oak_planks"
            if not (roof_hole and x == 7 and z == 7):
                blocks[(x, 6, z)] = "minecraft:stone_bricks"
            for y in range(2, 6):
                if x in (3, 11) or z in (3, 11):
                    blocks[(x, y, z)] = "minecraft:bricks"
    if with_door:
        for y in (2, 3, 4):
            blocks.pop((7, y, 11), None)
    return blocks


class TestIndependentVerifier(unittest.TestCase):
    def test_clean_house_passes_all_formats_and_l0_gates(self) -> None:
        blocks = make_clean_walkable_room(with_door=True, roof_hole=False)
        with tempfile.TemporaryDirectory() as td:
            p_lit = Path(td) / "clean.litematic"
            p_sch = Path(td) / "clean.schem"
            p_mca = Path(td) / "clean.zip"
            write_test_litematic(p_lit, blocks, (15, 10, 15))
            write_test_schem_v3(p_sch, blocks, (15, 10, 15))
            write_test_mca_zip(p_mca, blocks)

            rep = verify.verify_artifacts(p_lit, schem_path=p_sch, mca_path=p_mca)
            self.assertTrue(rep["formats_all_valid"], rep)
            self.assertTrue(rep["cross_format_parity"], rep)
            self.assertEqual(rep["formats"]["litematic"]["decoded_non_air_blocks"], len(blocks))
            self.assertEqual(rep["formats"]["schem"]["decoded_non_air_blocks"], len(blocks))
            self.assertEqual(rep["formats"]["mca"]["decoded_non_air_blocks"], len(blocks))

            l0 = rep["l0_physical_gates"]
            self.assertTrue(l0["passed"], l0)
            self.assertEqual(l0["gates"]["floating_clusters"]["count"], 0)
            self.assertEqual(l0["gates"]["unsupported_gravity_blocks"]["count"], 0)
            self.assertEqual(l0["gates"]["roof_open_holes"]["count"], 0)
            self.assertTrue(l0["gates"]["interior_reachable"]["passed"])
            self.assertGreaterEqual(l0["gates"]["interior_reachable"]["reachable_cells"], 40)

    def test_detects_floating_masonry_cluster(self) -> None:
        blocks = make_clean_walkable_room(with_door=True)
        # Inject disconnected floating stone_bricks block high in mid-air
        blocks[(1, 8, 1)] = "minecraft:stone_bricks"
        blocks[(2, 8, 1)] = "minecraft:stone_bricks"
        with tempfile.TemporaryDirectory() as td:
            p_lit = Path(td) / "float.litematic"
            write_test_litematic(p_lit, blocks, (15, 10, 15))
            rep = verify.verify_artifacts(p_lit)
            self.assertFalse(rep["l0_physical_gates"]["passed"])
            self.assertFalse(rep["l0_physical_gates"]["gates"]["floating_clusters"]["passed"])
            self.assertEqual(rep["l0_physical_gates"]["gates"]["floating_clusters"]["count"], 1)

    def test_detects_unsupported_gravity_blocks(self) -> None:
        blocks = make_clean_walkable_room(with_door=True)
        # Sand suspended over air (connected horizontally to wall so not caught as floating)
        blocks[(12, 3, 7)] = "minecraft:sand"
        # Gravel suspended over water
        blocks[(1, 1, 1)] = "minecraft:water"
        blocks[(1, 2, 1)] = "minecraft:gravel"
        with tempfile.TemporaryDirectory() as td:
            p_lit = Path(td) / "grav.litematic"
            write_test_litematic(p_lit, blocks, (15, 10, 15))
            rep = verify.verify_artifacts(p_lit)
            self.assertFalse(rep["l0_physical_gates"]["passed"])
            self.assertFalse(rep["l0_physical_gates"]["gates"]["unsupported_gravity_blocks"]["passed"])
            self.assertEqual(rep["l0_physical_gates"]["gates"]["unsupported_gravity_blocks"]["count"], 2)

    def test_detects_roof_open_hole(self) -> None:
        blocks = make_clean_walkable_room(with_door=True, roof_hole=True)
        with tempfile.TemporaryDirectory() as td:
            p_lit = Path(td) / "hole.litematic"
            write_test_litematic(p_lit, blocks, (15, 10, 15))
            rep = verify.verify_artifacts(p_lit)
            self.assertFalse(rep["l0_physical_gates"]["passed"])
            self.assertFalse(rep["l0_physical_gates"]["gates"]["roof_open_holes"]["passed"])
            self.assertGreaterEqual(rep["l0_physical_gates"]["gates"]["roof_open_holes"]["count"], 1)

    def test_detects_unreachable_sealed_interior(self) -> None:
        blocks = make_clean_walkable_room(with_door=False)
        with tempfile.TemporaryDirectory() as td:
            p_lit = Path(td) / "sealed.litematic"
            write_test_litematic(p_lit, blocks, (15, 10, 15))
            rep = verify.verify_artifacts(p_lit)
            self.assertFalse(rep["l0_physical_gates"]["passed"])
            self.assertFalse(rep["l0_physical_gates"]["gates"]["interior_reachable"]["passed"])
            self.assertEqual(rep["l0_physical_gates"]["gates"]["interior_reachable"]["reachable_cells"], 0)

    def test_detects_corrupt_litematic_metadata_and_engine_mismatch(self) -> None:
        blocks = make_clean_walkable_room(with_door=False)
        with tempfile.TemporaryDirectory() as td:
            p_lit = Path(td) / "corrupt.litematic"
            write_test_litematic(p_lit, blocks, (15, 10, 15), override_total_blocks=999999)
            rep = verify.verify_artifacts(p_lit)
            self.assertFalse(rep["formats_all_valid"])
            self.assertFalse(rep["formats"]["litematic"]["valid"])

            # Cross-check against a falsely optimistic engine audit JSON must report a mismatch
            fake_engine = {
                "floating": {"floating_clusters": 0},
                "enclosure": {"roof_open_holes": 0},
                "craft": {"blocking_defects": []},
            }
            cc = verify.cross_check_engine_audit(rep["l0_physical_gates"], fake_engine)
            self.assertFalse(cc["agreement"])
            self.assertEqual(cc["mismatch_count"], 1)
            self.assertEqual(cc["mismatches"][0]["gate"], "interior_reachable")

    def test_frozen_canal_station_rubric_schema_is_valid(self) -> None:
        rubric_path = ROOT / "examples" / "tasks" / "canal_station.json"
        self.assertTrue(rubric_path.is_file(), f"Missing frozen task rubric: {rubric_path}")
        rubric = json.loads(rubric_path.read_text(encoding="utf-8"))
        self.assertEqual(rubric.get("schema"), "ouranix.task_rubric.v1")
        self.assertEqual(len(rubric.get("requirements", [])), 12)
        blocks = make_clean_walkable_room(with_door=True)
        with tempfile.TemporaryDirectory() as td:
            p_lit = Path(td) / "mini.litematic"
            write_test_litematic(p_lit, blocks, (15, 10, 15))
            rep = verify.verify_artifacts(p_lit, task_path=rubric_path)
            l1 = rep["l1_task_rubric"]
            self.assertEqual(l1["total_count"], 12)
            # Tiny 9x6x9 box has walkable entry + headroom, fails canal/bridge/clocktower/roof/trim
            self.assertEqual(l1["passed_count"], 2)

    def test_adversarial_garbage_build_cannot_game_l0_or_l1(self) -> None:
        """Permanent Goodhart regression: sealed ground floor + flat roof shack + carpet spam + rainbow walls + 2x2 pole MUST FAIL L0 & L1."""
        blocks: dict[tuple[int, int, int], str] = {}
        # Solid ground at y=0 (even harder adversarial test than missing floor!)
        for x in range(28):
            for z in range(28):
                blocks[(x, 0, z)] = "minecraft:grass_block"
        # Sealed 21x17 ground floor (x=2..22, z=2..18, y=1..5) with 24 random rainbow blocks
        rainbow = [
            "stone_bricks", "bricks", "oak_planks", "diorite", "andesite", "granite",
            "calcite", "mud_bricks", "terracotta", "white_terracotta", "cyan_terracotta", "brown_terracotta",
            "prismarine_bricks", "cut_copper", "blackstone", "deepslate_bricks", "tuff_bricks", "sandstone",
            "red_sandstone", "quartz_block", "purpur_block", "end_stone_bricks", "smooth_stone", "cobblestone",
        ]
        for x in range(2, 23):
            for z in range(2, 19):
                if x in (2, 22) or z in (2, 18):
                    for y in range(1, 6):
                        blocks[(x, y, z)] = f"minecraft:{rainbow[(x * 7 + z * 13 + y) % len(rainbow)]}"
                # Flat roof slab at y=6 sealing the entire ground floor!
                blocks[(x, 6, z)] = f"minecraft:{rainbow[(x * 3 + z * 5) % len(rainbow)]}"
        # 7x7 shack sitting on the flat roof (y=7..11) with an open doorway
        for x in range(5, 12):
            for z in range(5, 12):
                blocks[(x, 11, z)] = "minecraft:oak_slab"
                if x in (5, 11) or z in (5, 11):
                    for y in range(7, 11):
                        if not (x == 8 and z == 11 and y in (7, 8, 9)):
                            blocks[(x, y, z)] = "minecraft:oak_planks"
        # Naked 2x2 pole from y=7..36 with 24 stairs pasted on y=16..21
        for y in range(7, 37):
            for x in (18, 19):
                for z in (14, 15):
                    blocks[(x, y, z)] = "minecraft:stone_bricks"
        for y in range(16, 22):
            for pos in ((17, y, 14), (20, y, 15), (18, y, 13), (19, y, 16)):
                blocks[pos] = "minecraft:stone_stairs"
        # Canal + flat plank bridge + 120 carpets + 8 lanterns + 8 bookshelves dumped outside
        for x in range(2, 22):
            for z in range(22, 25):
                blocks[(x, 0, z)] = "minecraft:water"
        for x in range(6, 14):
            for z in range(22, 25):
                blocks[(x, 1, z)] = "minecraft:oak_planks"
        for i in range(120):
            blocks[(2 + (i % 20), 1, 20 + (i // 20) % 2)] = "minecraft:red_carpet"
        for i in range(8):
            blocks[(3 + i, 1, 1)] = "minecraft:lantern"
            blocks[(12 + i, 1, 1)] = "minecraft:bookshelf"

        rubric_path = ROOT / "examples" / "tasks" / "canal_station.json"
        with tempfile.TemporaryDirectory() as td:
            p_lit = Path(td) / "garbage_adv.litematic"
            write_test_litematic(p_lit, blocks, (28, 38, 28))
            rep = verify.verify_artifacts(p_lit, task_path=rubric_path)
            l0 = rep["l0_physical_gates"]
            self.assertEqual(l0["ground_y"], 0, f"Flat roof at y=6 must NOT fool detect_ground_y: {l0}")
            self.assertFalse(l0["passed"], f"Sealed ground floor under roof shack MUST fail L0: {l0}")
            self.assertGreaterEqual(l0["gates"]["interior_reachable"]["sealed_rooms"], 1)

            by_id = {r["id"]: r["passed"] for r in rep["l1_task_rubric"]["requirements"]}
            self.assertFalse(by_id["R03_pitched_or_curved_roof"], "Stairs glued onto 2x2 pole must fail R03")
            self.assertFalse(by_id["R04_architectural_detail_ratio"], "Carpet spam must fail R04")
            self.assertFalse(by_id["R05_material_state_variety"], "24-material rainbow noise must fail R05")
            self.assertFalse(by_id["R06_walkable_exterior_entry"], "Sealed ground floor must fail R06")
            self.assertFalse(by_id["R09_interior_furnishings"], "Exterior bookshelves + carpets must fail R09")
            self.assertFalse(by_id["R12_clocktower_landmark"], "Naked 2x2 solid pole must fail R12")

    def test_extended_geometric_predicates_for_20_task_suite(self) -> None:
        blocks = make_clean_walkable_room(with_door=True)
        # Add glazing, botanical foliage, and a tapered dome cap
        for i in range(12):
            blocks[(3, 3, 4 + (i % 7))] = "minecraft:glass_pane"
            blocks[(1, 1 + (i % 3), 1 + (i // 3))] = "minecraft:oak_leaves"
        # Tapered stepped dome above y=7..10
        for layer, inset in enumerate((0, 1, 2, 3)):
            y = 7 + layer
            for x in range(3 + inset, 12 - inset):
                for z in range(3 + inset, 12 - inset):
                    blocks[(x, y, z)] = "minecraft:stone_bricks"
        parsed_blocks = {pos: verify.parse_spec_string(spec) for pos, spec in blocks.items()}
        l0 = verify.analyze_l0_physics(parsed_blocks)
        rubric = {
            "task_id": "test_ext",
            "requirements": [
                {"id": "G1", "predicate": "botanical_landscape_blocks", "params": {"min_count": 8}},
                {"id": "G2", "predicate": "glazing_fenestration_blocks", "params": {"min_count": 6}},
                {"id": "G3", "predicate": "dome_or_vault_profile", "params": {"min_y_above_ground": 7, "min_distinct_y_levels": 4, "min_crown_blocks": 30}},
                {"id": "G4", "predicate": "bilateral_facade_symmetry", "params": {"min_symmetry_ratio": 0.60, "min_arch_blocks": 40}},
            ],
        }
        res = verify.evaluate_task_rubric(parsed_blocks, l0, rubric)
        self.assertTrue(res["all_passed"], res)

    def test_security_zip_bomb_nbt_depth_and_svg_html_xss_escaping(self) -> None:
        # 1. Streaming gzip zip-bomb guard rejects oversized expansion without full allocation
        bomb = gzip.compress(b"\x00" * (512 * 1024))
        with self.assertRaises(verify.NbtFormatError):
            verify.read_nbt_bytes(bomb, max_decompressed_bytes=64 * 1024)

        # 2. NBT nesting depth guard rejects deeply nested TAG_Compound bomb (> 64 levels)
        w = _NbtWriter()
        depth = 72
        w.start_compound("")
        for i in range(depth):
            w.start_compound(f"c{i}")
        for _ in range(depth + 1):
            w.end_compound()
        with self.assertRaises(verify.NbtFormatError):
            verify.read_nbt_bytes(bytes(w.buf), max_depth=64)

        # 3. SVG badge & HTML report strictly escape XSS payloads and produce valid XML
        import xml.etree.ElementTree as ET

        blocks = make_clean_walkable_room(with_door=True)
        with tempfile.TemporaryDirectory() as td:
            p_lit = Path(td) / "clean.litematic"
            write_test_litematic(p_lit, blocks, (14, 9, 14))
            rep = verify.verify_artifacts(p_lit)
            xss = '<script>alert("xss")</script>&\''
            svg = verify.render_badge_svg(rep, label=xss)
            self.assertNotIn("<script>", svg)
            self.assertIn("&lt;script&gt;", svg)
            root = ET.fromstring(svg)
            self.assertTrue(root.tag.endswith("svg"))

            html_doc = verify.render_html_report(rep, title=xss, badge_url="/badge/abc.svg")
            self.assertNotIn("<script>alert", html_doc)
            self.assertIn("&lt;script&gt;alert", html_doc)
            self.assertIn("合同下限 ≠ 审美质量", html_doc)

    def test_verify_web_isolated_subprocess_badge_csp_and_delete(self) -> None:
        import threading
        import urllib.error
        import urllib.request

        sys.path.insert(0, str(ROOT / "scripts"))
        import verify_web  # noqa: E402

        cfg = verify_web.VerifyConfig(max_upload_bytes=1024 * 1024, ttl_seconds=600, timeout_seconds=20)
        srv = verify_web.create_server("127.0.0.1", 0, cfg)
        port = srv.server_address[1]
        t = threading.Thread(target=srv.serve_forever, daemon=True)
        t.start()
        try:
            blocks = make_clean_walkable_room(with_door=True)
            with tempfile.TemporaryDirectory() as td:
                p_lit = Path(td) / "web_test.litematic"
                write_test_litematic(p_lit, blocks, (14, 9, 14))
                raw = p_lit.read_bytes()

            # Index page loads with retention/privacy notice
            with urllib.request.urlopen(f"http://127.0.0.1:{port}/", timeout=10) as r:
                idx = r.read().decode("utf-8")
                self.assertEqual(r.status, 200)
                self.assertIn("Ouranix Verify", idx)
                self.assertIn("原始文件零留存", idx)

            # POST /api/verify executes bench/verify.py in an isolated subprocess
            req = urllib.request.Request(
                f"http://127.0.0.1:{port}/api/verify",
                data=raw,
                method="POST",
                headers={
                    "Content-Type": "application/octet-stream",
                    "X-Filename": '<script>evil</script>.litematic',
                },
            )
            with urllib.request.urlopen(req, timeout=20) as r:
                res = json.loads(r.read().decode("utf-8"))
                self.assertTrue(res["ok"])
                self.assertTrue(res["passed"])
                rid = res["id"]

            # SVG badge has image/svg+xml + strict sandbox CSP
            self.assertEqual(verify_web.BADGE_CSP, "default-src 'none'; sandbox")
            with urllib.request.urlopen(f"http://127.0.0.1:{port}/badge/{rid}.svg", timeout=10) as r:
                ctype = r.headers.get("Content-Type", "")
                csp = r.headers.get("Content-Security-Policy", "")
                svg_txt = r.read().decode("utf-8")
                self.assertIn("image/svg+xml", ctype)
                self.assertIn("sandbox", csp)
                self.assertIn("default-src", csp)
                self.assertIn("PASS", svg_txt)
                self.assertNotIn("<script>", svg_txt)

            # HTML report renders cleanly and escapes malicious filename
            with urllib.request.urlopen(f"http://127.0.0.1:{port}/report/{rid}", timeout=10) as r:
                rep_html = r.read().decode("utf-8")
                self.assertEqual(r.status, 200)
                self.assertNotIn("<script>evil", rep_html)

            # Manual deletion removes report immediately
            del_req = urllib.request.Request(f"http://127.0.0.1:{port}/report/{rid}", method="DELETE")
            with urllib.request.urlopen(del_req, timeout=10) as r:
                self.assertEqual(r.status, 200)
            with self.assertRaises(urllib.error.HTTPError) as ctx:
                urllib.request.urlopen(f"http://127.0.0.1:{port}/badge/{rid}.svg", timeout=10)
            self.assertEqual(ctx.exception.code, 404)
            ctx.exception.close()

            # Oversized upload rejected with 413
            big_req = urllib.request.Request(
                f"http://127.0.0.1:{port}/api/verify",
                data=b"0" * (1024 * 1024 + 128),
                method="POST",
                headers={"Content-Type": "application/octet-stream", "X-Filename": "huge.litematic"},
            )
            with self.assertRaises(urllib.error.HTTPError) as ctx:
                urllib.request.urlopen(big_req, timeout=10)
            self.assertEqual(ctx.exception.code, 413)
            ctx.exception.close()
        finally:
            srv.shutdown()
            srv.server_close()

    def test_v12_hillside_raised_plinth_interior_and_sealed_countercheck(self) -> None:
        """v1.2: Building atop a 5-block hill/plinth is detected & reachable via stairs; removing its door MUST fail."""
        def _build_hill_house(with_door: bool) -> dict[tuple[int, int, int], tuple[str, str]]:
            raw: dict[tuple[int, int, int], str] = {}
            # Base flat terrain at y=0..1, stepped hill mound rising to y=6 under x=6..18, z=6..18
            for x in range(24):
                for z in range(24):
                    raw[(x, 0, z)] = "minecraft:stone"
                    dist = max(abs(x - 12), abs(z - 12))
                    top_h = 6 if dist <= 6 else max(1, 6 - (dist - 6))
                    for y in range(1, top_h):
                        raw[(x, y, z)] = "minecraft:dirt"
                    raw[(x, top_h, z)] = "minecraft:grass_block"
            # House sitting atop the hill at floor y=7, walls y=8..12, roof y=13 (x=8..16, z=8..16)
            for x in range(8, 17):
                for z in range(8, 17):
                    raw[(x, 7, z)] = "minecraft:oak_planks"
                    raw[(x, 13, z)] = "minecraft:deepslate_tiles"
                    for y in range(8, 13):
                        if x in (8, 16) or z in (8, 16):
                            raw[(x, y, z)] = "minecraft:stone_bricks"
            if with_door:
                for y in (8, 9, 10):
                    raw.pop((12, y, 16), None)
                # Ensure walkable step onto porch at z=17
                raw[(12, 7, 17)] = "minecraft:stone_bricks"
            return {pos: verify.parse_spec_string(s) for pos, s in raw.items()}

        open_l0 = verify.analyze_l0_physics(_build_hill_house(with_door=True))
        self.assertTrue(open_l0["passed"], open_l0)
        self.assertGreaterEqual(open_l0["gates"]["interior_reachable"]["roofed_interior_cols"], 40)
        self.assertGreaterEqual(open_l0["gates"]["interior_reachable"]["reachable_cells"], 40)
        self.assertEqual(open_l0["gates"]["interior_reachable"]["sealed_rooms"], 0)

        sealed_l0 = verify.analyze_l0_physics(_build_hill_house(with_door=False))
        self.assertFalse(sealed_l0["passed"], sealed_l0)
        self.assertGreaterEqual(sealed_l0["gates"]["interior_reachable"]["sealed_rooms"], 1)

    def test_v12_glass_curtain_wall_wide_portal_and_sealed_glass_box(self) -> None:
        """v1.2: Floor-to-ceiling glass curtain wall + 6-block wide portal passes; sealed glass box MUST fail."""
        def _build_glass_villa(with_wide_portal: bool) -> dict[tuple[int, int, int], tuple[str, str]]:
            raw: dict[tuple[int, int, int], str] = {}
            for x in range(20):
                for z in range(20):
                    raw[(x, 0, z)] = "minecraft:grass_block"
            for x in range(3, 17):
                for z in range(3, 15):
                    raw[(x, 1, z)] = "minecraft:smooth_quartz"
                    raw[(x, 7, z)] = "minecraft:white_concrete"
                    if x in (3, 16) or z in (3, 14):
                        for y in range(2, 7):
                            if z == 14 and 7 <= x <= 12 and y <= 5:
                                if not with_wide_portal:
                                    raw[(x, y, z)] = "minecraft:glass"
                            elif x in (3, 16) and 5 <= z <= 12:
                                raw[(x, y, z)] = "minecraft:light_gray_stained_glass_pane"
                            else:
                                raw[(x, y, z)] = "minecraft:white_concrete"
            return {pos: verify.parse_spec_string(s) for pos, s in raw.items()}

        open_l0 = verify.analyze_l0_physics(_build_glass_villa(with_wide_portal=True))
        self.assertTrue(open_l0["passed"], open_l0)
        self.assertGreaterEqual(open_l0["gates"]["interior_reachable"]["reachable_cells"], 80)

        sealed_l0 = verify.analyze_l0_physics(_build_glass_villa(with_wide_portal=False))
        self.assertFalse(sealed_l0["passed"], sealed_l0)
        self.assertGreaterEqual(sealed_l0["gates"]["interior_reachable"]["sealed_rooms"], 1)

    def test_v12_tall_furniture_under_solid_roof_not_false_roof_hole(self) -> None:
        """v1.2: Stacked barrel+pot under a solid roof has 0 roof holes; removing the roof above it flags a hole."""
        raw = make_clean_walkable_room(with_door=True, roof_hole=False)
        # Stack 3 blocks of furniture leaving only 1 block of air below the solid y=6 roof
        raw[(5, 2, 5)] = "minecraft:barrel"
        raw[(5, 3, 5)] = "minecraft:decorated_pot"
        raw[(5, 4, 5)] = "minecraft:bookshelf"
        blocks = {pos: verify.parse_spec_string(s) for pos, s in raw.items()}
        l0 = verify.analyze_l0_physics(blocks)
        self.assertTrue(l0["passed"], l0)
        self.assertEqual(l0["gates"]["roof_open_holes"]["count"], 0)

        # Actually punch out the roof above (5, 5) -> MUST detect roof hole!
        raw.pop((5, 6, 5), None)
        l0_hole = verify.analyze_l0_physics({pos: verify.parse_spec_string(s) for pos, s in raw.items()})
        self.assertFalse(l0_hole["passed"], l0_hole)
        self.assertGreaterEqual(l0_hole["gates"]["roof_open_holes"]["count"], 1)

    def test_v12_river_under_arch_bridge_not_sealed_room(self) -> None:
        """v1.2: Deep river water flowing beneath a stone bridge deck MUST NOT be flagged as a sealed room."""
        raw: dict[tuple[int, int, int], str] = {}
        for x in range(20):
            for z in range(20):
                raw[(x, 0, z)] = "minecraft:stone"
                if 6 <= x <= 13:
                    for y in range(1, 5):
                        raw[(x, y, z)] = "minecraft:water"
                else:
                    for y in range(1, 5):
                        raw[(x, y, z)] = "minecraft:dirt"
                    raw[(x, 5, z)] = "minecraft:grass_block"
        # Stone bridge spanning x=5..14, z=7..12 at deck y=8 with side parapets y=9..10 and solid abutments
        for x in range(5, 15):
            for z in range(7, 13):
                raw[(x, 8, z)] = "minecraft:stone_bricks"
                if z in (7, 12):
                    raw[(x, 9, z)] = "minecraft:stone_brick_wall"
                if x in (5, 14):
                    for y in range(1, 8):
                        raw[(x, y, z)] = "minecraft:stone_bricks"
        l0 = verify.analyze_l0_physics({pos: verify.parse_spec_string(s) for pos, s in raw.items()})
        self.assertEqual(l0["gates"]["interior_reachable"]["sealed_rooms"], 0, l0)

    def test_v12_open_sided_pillared_pavilion_vs_single_pole_umbrella(self) -> None:
        """v1.2: 4-pier open-sided covered pavilion is recognized; 1-pole umbrella MUST NOT be accepted as a hall."""
        # 1) Legitimate 4-pier open-sided pavilion (9x9 roof on 4 corner pillars)
        raw_pav: dict[tuple[int, int, int], str] = {}
        for x in range(17):
            for z in range(17):
                raw_pav[(x, 0, z)] = "minecraft:grass_block"
        for x in range(3, 14):
            for z in range(3, 14):
                raw_pav[(x, 1, z)] = "minecraft:stone_bricks"
                raw_pav[(x, 7, z)] = "minecraft:spruce_planks"
        for px in (4, 12):
            for pz in (4, 12):
                for y in range(2, 7):
                    raw_pav[(px, y, pz)] = "minecraft:stripped_spruce_log"
        l0_pav = verify.analyze_l0_physics({pos: verify.parse_spec_string(s) for pos, s in raw_pav.items()})
        self.assertTrue(l0_pav["passed"], l0_pav)
        self.assertGreaterEqual(l0_pav["gates"]["interior_reachable"]["roofed_interior_cols"], 25)
        self.assertGreaterEqual(l0_pav["gates"]["interior_reachable"]["reachable_cells"], 25)

        # 2) Anti-Goodhart: 1-pole umbrella (only 1 central pillar -> MUST be rejected!)
        raw_umb: dict[tuple[int, int, int], str] = {}
        for x in range(15):
            for z in range(15):
                raw_umb[(x, 0, z)] = "minecraft:grass_block"
        for y in range(1, 7):
            raw_umb[(7, y, 7)] = "minecraft:oak_log"
        for x in range(3, 12):
            for z in range(3, 12):
                raw_umb[(x, 7, z)] = "minecraft:oak_planks"
        l0_umb = verify.analyze_l0_physics({pos: verify.parse_spec_string(s) for pos, s in raw_umb.items()})
        self.assertEqual(l0_umb["gates"]["interior_reachable"]["roofed_interior_cols"], 0, l0_umb)

    def test_v167_p0_material_family_two_stage_and_twin_tower_crown_and_hanging_lantern(self) -> None:
        """v1.6.7 P0 calibration: two-stage material_family, twin-tower crowns, and hanging lantern floating."""
        # 1) Two-stage material_family normalization (shape suffix -> form suffix + plural normalization)
        for a, b in (
            ("stone_bricks", "stone_brick_stairs"),
            ("stone_bricks", "mossy_stone_brick_wall"),
            ("bricks", "brick_stairs"),
            ("bricks", "brick_slab"),
            ("deepslate_bricks", "deepslate_brick_stairs"),
            ("deepslate_tiles", "deepslate_tile_slab"),
            ("mud_bricks", "mud_brick_wall"),
            ("tuff_bricks", "tuff_brick_stairs"),
            ("polished_blackstone_bricks", "polished_blackstone_brick_stairs"),
            ("waxed_oxidized_cut_copper_stairs", "copper_block"),
        ):
            self.assertEqual(
                verify.material_family(a),
                verify.material_family(b),
                f"{a} vs {b} must share one material family",
            )
        self.assertNotEqual(verify.material_family("stone_bricks"), verify.material_family("oak_planks"))

        # 2) Twin-tower gatehouse crown clustering: two 4x4 towers separated by 20-block gate span -> PASS!
        raw_twin: dict[tuple[int, int, int], str] = {}
        for x in range(34):
            for z in range(12):
                raw_twin[(x, 0, z)] = "minecraft:grass_block"
        for tx0 in (2, 26):
            for x in range(tx0, tx0 + 4):
                for z in range(4, 8):
                    for y in range(1, 27):
                        if x in (tx0, tx0 + 3) or z in (4, 7) or y == 26:
                            raw_twin[(x, y, z)] = "minecraft:stone_bricks"
                    raw_twin[(x, 27, z)] = "minecraft:stone_brick_stairs[facing=north,half=bottom]"
        twin_blocks = {pos: verify.parse_spec_string(s) for pos, s in raw_twin.items()}
        l0_twin = verify.analyze_l0_physics(twin_blocks)
        rub_twin = {
            "task_id": "twin_test",
            "title": "Twin Tower",
            "requirements": [
                {
                    "id": "R_TOWER",
                    "predicate": "vertical_tower_landmark",
                    "params": {
                        "min_height_above_ground": 22,
                        "crown_band_height": 7,
                        "min_crown_span": 3,
                        "max_crown_span": 14,
                        "min_crown_detail_blocks": 6,
                    },
                }
            ],
        }
        l1_twin = verify.evaluate_task_rubric(twin_blocks, l0_twin, rub_twin)
        self.assertTrue(l1_twin["all_passed"], l1_twin)
        self.assertEqual(l1_twin["requirements"][0]["measured"]["valid_tower_crowns"], 2)

        # Anti-gaming: giant 22x22 flat slab box at height 27 MUST still FAIL max_crown_span=14
        raw_flat = dict(raw_twin)
        for x in range(4, 26):
            for z in range(2, 10):
                raw_flat[(x, 26, z)] = "minecraft:stone_bricks"
        flat_blocks = {pos: verify.parse_spec_string(s) for pos, s in raw_flat.items()}
        l0_flat = verify.analyze_l0_physics(flat_blocks)
        l1_flat = verify.evaluate_task_rubric(flat_blocks, l0_flat, rub_twin)
        self.assertFalse(l1_flat["all_passed"], l1_flat)

        # 3) Floating slab + hanging copper_lantern diagonally above a bookshelf MUST be caught (not exempted!)
        raw_fl: dict[tuple[int, int, int], str] = {}
        for x in range(10):
            for z in range(10):
                raw_fl[(x, 0, z)] = "minecraft:grass_block"
        raw_fl[(5, 1, 4)] = "minecraft:bookshelf"
        raw_fl[(5, 2, 4)] = "minecraft:chiseled_bookshelf[facing=south]"
        raw_fl[(5, 3, 5)] = "minecraft:copper_lantern[hanging=true]"
        raw_fl[(5, 4, 5)] = "minecraft:dark_oak_slab[type=top]"
        l0_fl = verify.analyze_l0_physics({pos: verify.parse_spec_string(s) for pos, s in raw_fl.items()})
        self.assertFalse(l0_fl["gates"]["floating_clusters"]["passed"], l0_fl)
        self.assertEqual(l0_fl["gates"]["floating_clusters"]["count"], 1)

    def test_official_cross_checker_manifest_and_known_good_bad_vectors(self) -> None:
        """Official bench/ SHA-256 manifest and known-good / known-bad vectors MUST always pass."""
        import checksums  # noqa: E402

        errs = checksums.verify_all(ROOT, check_cargo_version=True)
        self.assertEqual(errs, [], f"Cross-Checker manifest/vector verification failed: {errs}")


if __name__ == "__main__":
    unittest.main()
