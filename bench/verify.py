#!/usr/bin/env python3
"""
Independent Zero-Dependency Minecraft Artifact Verifier (`bench/verify.py`).

Evaluates exported Minecraft artifacts (`.litematic` v6/v7, Sponge `.schem` v2/v3,
and Java Edition Anvil `.mca` save `.zip` or world directories) using ONLY the Python
standard library (`gzip`, `zlib`, `struct`, `zipfile`, `json`). Never imports or invokes
Ouranix engine internals or subjective aesthetic scores.

Layers verified:
  - Format integrity: Independent binary NBT / Anvil / varint / bit-packed validation
    and cross-format non-air block parity check (`.litematic` == `.schem` == `.mca`).
  - L0 Hard Physical Gates (binary PASS/FAIL on decoded voxels):
      1. `floating_clusters == 0`          (disconnected floating masonry/blocks)
      2. `unsupported_gravity_blocks == 0` (sand/gravel/concrete_powder/anvil over air/liquid)
      3. `roof_open_holes == 0`            (sky-open punctures in roofed enclosed rooms)
      4. `interior_reachable == True`      (2-high 0.6x1.8 exterior-to-interior BFS walkability)
  - L1 Frozen Task Rubric (`--task examples/tasks/<name>.json`):
      Evaluates pre-frozen binary architectural & prompt requirements (`passed / total`).
  - Engine Cross-Check (`--compare-engine <ouranix_audit.json>`):
      Compares independent L0 physical gates against `ouranix audit --json` output and
      flags any discrepancy (`mismatches > 0`).

Usage:
    python bench/verify.py build.litematic
    python bench/verify.py build.litematic --schem build.schem --mca world.zip \\
        --task examples/tasks/canal_station.json --json --strict
"""

from __future__ import annotations

import argparse
import gzip
import io
import json
import math
import struct
import sys
import zipfile
import zlib
from collections import Counter, deque
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

# ---------------------------------------------------------------------------
# 1. Pure-Stdlib Binary Minecraft NBT Reader (Big-Endian, Tags 0..12)
# ---------------------------------------------------------------------------

TAG_END = 0
TAG_BYTE = 1
TAG_SHORT = 2
TAG_INT = 3
TAG_LONG = 4
TAG_FLOAT = 5
TAG_DOUBLE = 6
TAG_BYTE_ARRAY = 7
TAG_STRING = 8
TAG_LIST = 9
TAG_COMPOUND = 10
TAG_INT_ARRAY = 11
TAG_LONG_ARRAY = 12


class NbtFormatError(ValueError):
    """Raised when binary NBT payload is malformed or truncated."""


class _NbtReader:
    __slots__ = ("buf", "pos", "end")

    def __init__(self, data: bytes) -> None:
        self.buf = memoryview(data)
        self.pos = 0
        self.end = len(data)

    def _take(self, n: int) -> memoryview:
        if n < 0 or self.pos + n > self.end:
            raise NbtFormatError(f"Unexpected EOF reading {n} bytes at offset {self.pos}/{self.end}")
        out = self.buf[self.pos : self.pos + n]
        self.pos += n
        return out

    def read_u8(self) -> int:
        return self._take(1)[0]

    def read_i8(self) -> int:
        return struct.unpack(">b", self._take(1))[0]

    def read_i16(self) -> int:
        return struct.unpack(">h", self._take(2))[0]

    def read_u16(self) -> int:
        return struct.unpack(">H", self._take(2))[0]

    def read_i32(self) -> int:
        return struct.unpack(">i", self._take(4))[0]

    def read_i64(self) -> int:
        return struct.unpack(">q", self._take(8))[0]

    def read_f32(self) -> float:
        return struct.unpack(">f", self._take(4))[0]

    def read_f64(self) -> float:
        return struct.unpack(">d", self._take(8))[0]

    def read_string(self) -> str:
        ln = self.read_u16()
        raw = bytes(self._take(ln))
        return raw.decode("utf-8", errors="replace")

    def read_payload(self, tag_type: int) -> Any:
        if tag_type == TAG_BYTE:
            return self.read_i8()
        if tag_type == TAG_SHORT:
            return self.read_i16()
        if tag_type == TAG_INT:
            return self.read_i32()
        if tag_type == TAG_LONG:
            return self.read_i64()
        if tag_type == TAG_FLOAT:
            return self.read_f32()
        if tag_type == TAG_DOUBLE:
            return self.read_f64()
        if tag_type == TAG_BYTE_ARRAY:
            ln = self.read_i32()
            if ln < 0:
                raise NbtFormatError(f"Negative TAG_Byte_Array length {ln}")
            return bytes(self._take(ln))
        if tag_type == TAG_STRING:
            return self.read_string()
        if tag_type == TAG_LIST:
            elem_type = self.read_u8()
            ln = self.read_i32()
            if ln < 0:
                raise NbtFormatError(f"Negative TAG_List length {ln}")
            if ln == 0:
                return []
            return [self.read_payload(elem_type) for _ in range(ln)]
        if tag_type == TAG_COMPOUND:
            out: dict[str, Any] = {}
            while True:
                t = self.read_u8()
                if t == TAG_END:
                    return out
                name = self.read_string()
                out[name] = self.read_payload(t)
        if tag_type == TAG_INT_ARRAY:
            ln = self.read_i32()
            if ln < 0:
                raise NbtFormatError(f"Negative TAG_Int_Array length {ln}")
            raw = self._take(ln * 4)
            return list(struct.unpack(f">{ln}i", raw))
        if tag_type == TAG_LONG_ARRAY:
            ln = self.read_i32()
            if ln < 0:
                raise NbtFormatError(f"Negative TAG_Long_Array length {ln}")
            raw = self._take(ln * 8)
            return list(struct.unpack(f">{ln}q", raw))
        raise NbtFormatError(f"Unknown NBT tag type {tag_type} at offset {self.pos}")


def read_nbt_bytes(raw: bytes) -> tuple[str, dict[str, Any]]:
    """Decompress (gzip/zlib/raw) and parse a root TAG_Compound."""
    if len(raw) >= 2 and raw[0] == 0x1F and raw[1] == 0x8B:
        raw = gzip.decompress(raw)
    elif len(raw) >= 2 and raw[0] == 0x78 and raw[1] in (0x01, 0x5E, 0x9C, 0xDA):
        raw = zlib.decompress(raw)
    rdr = _NbtReader(raw)
    root_tag = rdr.read_u8()
    if root_tag != TAG_COMPOUND:
        raise NbtFormatError(f"Expected root TAG_Compound (10), got {root_tag}")
    root_name = rdr.read_string()
    root_val = rdr.read_payload(TAG_COMPOUND)
    return root_name, root_val


# ---------------------------------------------------------------------------
# 2. Block Normalization & Classification (Pure Minecraft Vanilla Rules)
# ---------------------------------------------------------------------------

AIR_BLOCKS = frozenset({"air", "cave_air", "void_air", "structure_void"})
LIQUID_BLOCKS = frozenset({"water", "lava", "bubble_column"})

GRAVITY_BLOCKS = frozenset({
    "sand",
    "red_sand",
    "gravel",
    "anvil",
    "chipped_anvil",
    "damaged_anvil",
    "dragon_egg",
    "suspicious_sand",
    "suspicious_gravel",
})

TERRAIN_BLOCKS = frozenset({
    "grass_block",
    "dirt",
    "coarse_dirt",
    "rooted_dirt",
    "podzol",
    "mycelium",
    "mud",
    "clay",
    "sand",
    "red_sand",
    "gravel",
    "bedrock",
    "stone",
    "deepslate",
    "tuff",
    "snow_block",
    "ice",
    "packed_ice",
    "blue_ice",
    "water",
    "lava",
    "short_grass",
    "tall_grass",
    "fern",
    "large_fern",
    "seagrass",
    "tall_seagrass",
    "kelp",
    "kelp_plant",
    "dandelion",
    "poppy",
    "blue_orchid",
    "allium",
    "azure_bluet",
    "oxeye_daisy",
    "cornflower",
    "lily_of_the_valley",
    "moss_block",
    "moss_carpet",
})

EMISSIVE_LIGHT_BLOCKS = frozenset({
    "lantern",
    "soul_lantern",
    "torch",
    "wall_torch",
    "soul_torch",
    "soul_wall_torch",
    "redstone_torch",
    "redstone_wall_torch",
    "glowstone",
    "sea_lantern",
    "shroomlight",
    "redstone_lamp",
    "ochre_froglight",
    "verdant_froglight",
    "pearlescent_froglight",
    "end_rod",
    "campfire",
    "soul_campfire",
    "jack_o_lantern",
    "beacon",
    "magma_block",
    "crying_obsidian",
    "glow_lichen",
    "copper_bulb",
    "exposed_copper_bulb",
    "weathered_copper_bulb",
    "oxidized_copper_bulb",
    "waxed_copper_bulb",
    "waxed_exposed_copper_bulb",
    "waxed_weathered_copper_bulb",
    "waxed_oxidized_copper_bulb",
})

FURNISHING_EXACT = frozenset({
    "bookshelf",
    "chiseled_bookshelf",
    "crafting_table",
    "lectern",
    "barrel",
    "chest",
    "trapped_chest",
    "ender_chest",
    "furnace",
    "blast_furnace",
    "smoker",
    "flower_pot",
    "jukebox",
    "loom",
    "cartography_table",
    "smithing_table",
    "fletching_table",
    "stonecutter",
    "grindstone",
    "anvil",
    "chipped_anvil",
    "damaged_anvil",
    "cauldron",
    "water_cauldron",
    "enchanting_table",
    "brewing_stand",
    "composter",
    "bell",
    "decorated_pot",
    "scaffolding",
    "armor_stand",
    "note_block",
    "cake",
    "beacon",
})

PASSABLE_EXACT = frozenset({
    "air",
    "cave_air",
    "void_air",
    "structure_void",
    "torch",
    "wall_torch",
    "soul_torch",
    "soul_wall_torch",
    "redstone_torch",
    "redstone_wall_torch",
    "lever",
    "tripwire",
    "tripwire_hook",
    "rail",
    "powered_rail",
    "detector_rail",
    "activator_rail",
    "short_grass",
    "tall_grass",
    "fern",
    "large_fern",
    "dead_bush",
    "dandelion",
    "poppy",
    "blue_orchid",
    "allium",
    "azure_bluet",
    "oxeye_daisy",
    "cornflower",
    "lily_of_the_valley",
    "vine",
    "glow_lichen",
    "ladder",
    "snow",
    "moss_carpet",
    "sugar_cane",
    "cobweb",
    "flower_pot",
    "lantern",
    "soul_lantern",
    "chain",
})


def strip_ns(name: str) -> str:
    return name[10:] if name.startswith("minecraft:") else name


def canonical_spec(name: str, props: dict[str, Any] | None = None) -> tuple[str, str]:
    base = strip_ns(name.strip())
    full_name = name.strip() if ":" in name else f"minecraft:{base}"
    if props:
        items = ",".join(f"{k}={props[k]}" for k in sorted(props.keys()))
        return base, f"{full_name}[{items}]"
    return base, full_name


def parse_spec_string(spec: str) -> tuple[str, str]:
    s = spec.strip()
    if "[" in s and s.endswith("]"):
        head, inner = s.split("[", 1)
        inner = inner[:-1]
        props: dict[str, str] = {}
        for part in inner.split(","):
            if "=" in part:
                k, v = part.split("=", 1)
                props[k.strip()] = v.strip()
        return canonical_spec(head, props)
    return canonical_spec(s, None)


def is_gravity_block(base: str) -> bool:
    return base in GRAVITY_BLOCKS or base.endswith("_concrete_powder")


def is_botanical_block(base: str) -> bool:
    return (
        base.endswith("_leaves")
        or base == "azalea"
        or base == "flowering_azalea"
        or base in ("vine", "moss_carpet", "short_grass", "tall_grass", "fern", "large_fern", "pink_petals")
        or base.endswith("_sapling")
    )


def is_non_cube_arch_block(base: str) -> bool:
    if is_botanical_block(base) or base in AIR_BLOCKS or base in LIQUID_BLOCKS:
        return False
    suffixes = (
        "_stairs",
        "_slab",
        "_wall",
        "_fence",
        "_fence_gate",
        "_door",
        "_trapdoor",
        "_pane",
        "_button",
        "_pressure_plate",
        "_sign",
        "_hanging_sign",
        "_banner",
        "_carpet",
        "_candle",
        "_bed",
        "_bars",
        "_grate",
    )
    exact = {
        "iron_bars",
        "glass_pane",
        "chain",
        "lantern",
        "soul_lantern",
        "torch",
        "wall_torch",
        "soul_torch",
        "soul_wall_torch",
        "end_rod",
        "flower_pot",
        "bell",
        "lectern",
        "campfire",
        "soul_campfire",
        "anvil",
        "chipped_anvil",
        "damaged_anvil",
        "grindstone",
        "stonecutter",
        "lightning_rod",
        "brewing_stand",
        "enchanting_table",
        "ladder",
        "scaffolding",
        "decorated_pot",
        "chest",
        "trapped_chest",
        "ender_chest",
        "cauldron",
        "water_cauldron",
        "hopper",
        "lever",
        "candle",
    }
    return base in exact or base.endswith(suffixes) or base.startswith("potted_")


def is_emissive_light(base: str) -> bool:
    return base in EMISSIVE_LIGHT_BLOCKS or base.endswith("_candle") or base == "candle"


def is_furnishing_block(base: str) -> bool:
    return (
        base in FURNISHING_EXACT
        or base.endswith("_carpet")
        or base.endswith("_bed")
        or base.endswith("_banner")
        or base.endswith("_sign")
        or base.endswith("_hanging_sign")
        or base.startswith("potted_")
        or base.endswith("_shelf")
    )


def is_passable_for_player(base: str, full_spec: str) -> bool:
    if base in PASSABLE_EXACT:
        return True
    if base.endswith((
        "_door",
        "_fence_gate",
        "_carpet",
        "_button",
        "_pressure_plate",
        "_sign",
        "_hanging_sign",
        "_banner",
        "_candle",
        "_sapling",
    )):
        return True
    if base.endswith("_trapdoor") and "open=true" in full_spec:
        return True
    if base.startswith("potted_"):
        return True
    return False


def is_solid_support_for_standing(base: str, full_spec: str) -> bool:
    if base in AIR_BLOCKS or base in LIQUID_BLOCKS:
        return False
    if is_passable_for_player(base, full_spec):
        # Closed doors / carpet / signs aren't solid walking floors by themselves
        return False
    return True


def is_gravity_support_below(base: str, full_spec: str) -> bool:
    if base in AIR_BLOCKS or base in LIQUID_BLOCKS:
        return False
    if base in ("short_grass", "tall_grass", "fern", "large_fern", "vine", "snow"):
        return False
    return True


def is_diagonal_ornament_exempt(base: str) -> bool:
    """Thin roof eave tips / foliage / hanging ornaments that legitimately connect diagonally."""
    return (
        is_botanical_block(base)
        or base.endswith(("_slab", "_stairs", "_trapdoor", "_fence", "_wall", "_pane", "_banner", "_sign", "_hanging_sign"))
        or base in ("lantern", "soul_lantern", "chain", "iron_bars", "end_rod", "lightning_rod", "bell", "torch", "wall_torch")
    )


# ---------------------------------------------------------------------------
# 3. Independent Format Decoders (.litematic, .schem, .mca save zip/dir)
# ---------------------------------------------------------------------------

@dataclass
class VoxelArtifact:
    path: str
    fmt: str
    format_version: int
    data_version: int
    size: tuple[int, int, int]
    blocks: dict[tuple[int, int, int], tuple[str, str]]
    metadata: dict[str, Any] = field(default_factory=dict)
    format_valid: bool = True
    format_errors: list[str] = field(default_factory=list)


def load_litematic(path: Path) -> VoxelArtifact:
    raw = path.read_bytes()
    _, root = read_nbt_bytes(raw)

    errors: list[str] = []
    version = int(root.get("Version", 0))
    data_version = int(root.get("MinecraftDataVersion", 0))
    if version not in (5, 6, 7):
        errors.append(f"Unexpected Litematica Version={version} (expected 5/6/7)")

    meta = root.get("Metadata", {})
    if not isinstance(meta, dict):
        errors.append("Missing Metadata compound")
        meta = {}

    regions = root.get("Regions", {})
    if not isinstance(regions, dict) or not regions:
        errors.append("Missing or empty Regions compound")
        return VoxelArtifact(
            path=str(path), fmt="litematic", format_version=version,
            data_version=data_version, size=(0, 0, 0), blocks={},
            metadata={}, format_valid=False, format_errors=errors,
        )

    blocks: dict[tuple[int, int, int], tuple[str, str]] = {}
    max_sx = max_sy = max_sz = 0

    for rname, reg in regions.items():
        if not isinstance(reg, dict):
            errors.append(f"Region {rname!r} is not a compound")
            continue
        pos = reg.get("Position", {})
        sz = reg.get("Size", {})
        px, py, pz = int(pos.get("x", 0)), int(pos.get("y", 0)), int(pos.get("z", 0))
        rx, ry, rz = int(sz.get("x", 0)), int(sz.get("y", 0)), int(sz.get("z", 0))
        sx, sy, sz_abs = abs(rx), abs(ry), abs(rz)
        ox = px if rx >= 0 else px + rx + 1
        oy = py if ry >= 0 else py + ry + 1
        oz = pz if rz >= 0 else pz + rz + 1
        max_sx = max(max_sx, sx)
        max_sy = max(max_sy, sy)
        max_sz = max(max_sz, sz_abs)

        vol = sx * sy * sz_abs
        palette_nbt = reg.get("BlockStatePalette", [])
        if not isinstance(palette_nbt, list) or not palette_nbt:
            errors.append(f"Region {rname!r} has empty BlockStatePalette")
            continue
        palette: list[tuple[str, str]] = []
        for entry in palette_nbt:
            if not isinstance(entry, dict) or "Name" not in entry:
                errors.append(f"Malformed palette entry in region {rname!r}")
                palette.append(("air", "minecraft:air"))
                continue
            palette.append(canonical_spec(str(entry["Name"]), entry.get("Properties")))

        longs_signed = reg.get("BlockStates", [])
        bits = max(2, (len(palette) - 1).bit_length()) if len(palette) > 1 else 2
        expected_longs = max(1, (vol * bits + 63) // 64)
        if len(longs_signed) < expected_longs:
            errors.append(
                f"Region {rname!r} BlockStates too short: {len(longs_signed)} < {expected_longs} (vol={vol}, bits={bits})"
            )
            continue

        # Convert signed i64 to unsigned u64 mask once for fast LSB-first spanning extraction
        longs = [v & 0xFFFFFFFFFFFFFFFF for v in longs_signed]
        mask = (1 << bits) - 1
        pal_len = len(palette)
        oob_count = 0

        idx = 0
        for ly in range(sy):
            wy = oy + ly
            for lz in range(sz_abs):
                wz = oz + lz
                for lx in range(sx):
                    start_bit = idx * bits
                    li = start_bit >> 6
                    bo = start_bit & 63
                    val = (longs[li] >> bo) & mask
                    if bo + bits > 64:
                        val |= (longs[li + 1] << (64 - bo)) & mask
                    idx += 1
                    if val >= pal_len:
                        oob_count += 1
                        continue
                    base, full_spec = palette[val]
                    if base not in AIR_BLOCKS:
                        blocks[(ox + lx, wy, wz)] = (base, full_spec)

        if oob_count > 0:
            errors.append(f"Region {rname!r} had {oob_count} out-of-range palette indices")

    meta_total_blocks = meta.get("TotalBlocks")
    if isinstance(meta_total_blocks, int) and meta_total_blocks != len(blocks):
        errors.append(
            f"Metadata.TotalBlocks ({meta_total_blocks}) != decoded non-air blocks ({len(blocks)})"
        )

    enc = meta.get("EnclosingSize", {})
    size = (
        int(enc.get("x", max_sx)) if isinstance(enc, dict) else max_sx,
        int(enc.get("y", max_sy)) if isinstance(enc, dict) else max_sy,
        int(enc.get("z", max_sz)) if isinstance(enc, dict) else max_sz,
    )
    return VoxelArtifact(
        path=str(path),
        fmt="litematic",
        format_version=version,
        data_version=data_version,
        size=size,
        blocks=blocks,
        metadata={
            "name": meta.get("Name", ""),
            "region_count": len(regions),
            "declared_total_blocks": meta_total_blocks,
            "decoded_non_air_blocks": len(blocks),
            "bytes": len(raw),
        },
        format_valid=(len(errors) == 0),
        format_errors=errors,
    )


def _decode_varints(data: bytes, expected: int) -> tuple[list[int], list[str]]:
    out: list[int] = []
    errs: list[str] = []
    i = 0
    n = len(data)
    while i < n and len(out) < expected:
        val = 0
        shift = 0
        while True:
            if i >= n:
                errs.append("Truncated varint stream in schematic BlockData")
                return out, errs
            b = data[i]
            i += 1
            val |= (b & 0x7F) << shift
            if (b & 0x80) == 0:
                break
            shift += 7
            if shift > 35:
                errs.append("Malformed varint (>5 bytes) in schematic BlockData")
                return out, errs
        out.append(val)
    if len(out) != expected:
        errs.append(f"Decoded {len(out)} varints, expected {expected}")
    return out, errs


def load_schem(path: Path) -> VoxelArtifact:
    raw = path.read_bytes()
    _, root = read_nbt_bytes(raw)
    errors: list[str] = []

    if "Schematic" in root and isinstance(root["Schematic"], dict):
        sch = root["Schematic"]
        version = int(sch.get("Version", 3))
        data_version = int(sch.get("DataVersion", 0))
        sw = int(sch.get("Width", 0))
        sh = int(sch.get("Height", 0))
        sd = int(sch.get("Length", 0))
        blocks_tag = sch.get("Blocks", {})
        pal_dict = blocks_tag.get("Palette", {}) if isinstance(blocks_tag, dict) else {}
        data_bytes = blocks_tag.get("Data", b"") if isinstance(blocks_tag, dict) else b""
        meta = sch.get("Metadata", {}) if isinstance(sch.get("Metadata"), dict) else {}
    else:
        sch = root
        version = int(sch.get("Version", 2))
        data_version = int(sch.get("DataVersion", 0))
        sw = int(sch.get("Width", 0))
        sh = int(sch.get("Height", 0))
        sd = int(sch.get("Length", 0))
        pal_dict = sch.get("Palette", {})
        data_bytes = sch.get("BlockData", b"")
        meta = sch.get("Metadata", {}) if isinstance(sch.get("Metadata"), dict) else {}

    if sw <= 0 or sh <= 0 or sd <= 0:
        errors.append(f"Invalid schematic dimensions ({sw}, {sh}, {sd})")
        return VoxelArtifact(
            path=str(path), fmt="schem", format_version=version,
            data_version=data_version, size=(sw, sh, sd), blocks={},
            metadata={"bytes": len(raw)}, format_valid=False, format_errors=errors,
        )

    id_to_block: dict[int, tuple[str, str]] = {}
    if isinstance(pal_dict, dict):
        for spec_str, pid in pal_dict.items():
            id_to_block[int(pid)] = parse_spec_string(str(spec_str))
    else:
        errors.append("Missing Palette compound in .schem")

    vol = sw * sh * sd
    varints, verrs = _decode_varints(data_bytes if isinstance(data_bytes, (bytes, bytearray)) else b"", vol)
    errors.extend(verrs)

    blocks: dict[tuple[int, int, int], tuple[str, str]] = {}
    oob = 0
    if len(varints) == vol:
        idx = 0
        for ly in range(sh):
            for lz in range(sd):
                for lx in range(sw):
                    pid = varints[idx]
                    idx += 1
                    entry = id_to_block.get(pid)
                    if entry is None:
                        oob += 1
                        continue
                    base, full_spec = entry
                    if base not in AIR_BLOCKS:
                        blocks[(lx, ly, lz)] = (base, full_spec)
    if oob > 0:
        errors.append(f".schem had {oob} palette IDs missing from Palette table")

    return VoxelArtifact(
        path=str(path),
        fmt="schem",
        format_version=version,
        data_version=data_version,
        size=(sw, sh, sd),
        blocks=blocks,
        metadata={
            "name": meta.get("Name", ""),
            "palette_size": len(id_to_block),
            "decoded_non_air_blocks": len(blocks),
            "bytes": len(raw),
        },
        format_valid=(len(errors) == 0),
        format_errors=errors,
    )


def _count_chunk_section_non_air(sec: dict[str, Any]) -> tuple[int, str | None]:
    bs = sec.get("block_states")
    if not isinstance(bs, dict):
        return 0, None
    pal = bs.get("palette", [])
    if not isinstance(pal, list) or not pal:
        return 0, "Empty section block_states.palette"
    air_ids = {
        i for i, e in enumerate(pal)
        if isinstance(e, dict) and strip_ns(str(e.get("Name", "air"))) in AIR_BLOCKS
    }
    if len(pal) == 1:
        return (0 if 0 in air_ids else 4096), None
    data = bs.get("data", [])
    bits = max(4, (len(pal) - 1).bit_length())
    per_long = 64 // bits
    expected_longs = (4096 + per_long - 1) // per_long
    if len(data) < expected_longs:
        return 0, f"Section block_states.data truncated ({len(data)} < {expected_longs})"
    mask = (1 << bits) - 1
    non_air = 0
    for i in range(4096):
        li = i // per_long
        bo = (i % per_long) * bits
        pid = ((data[li] & 0xFFFFFFFFFFFFFFFF) >> bo) & mask
        if pid >= len(pal):
            return non_air, f"Section palette index out of bounds ({pid} >= {len(pal)})"
        if pid not in air_ids:
            non_air += 1
    return non_air, None


def verify_mca_archive(path: Path) -> dict[str, Any]:
    """Independently verify a Java Edition world save `.zip` or world directory (level.dat + Anvil .mca)."""
    errors: list[str] = []
    level_dat_bytes: bytes | None = None
    mca_blobs: list[tuple[str, bytes]] = []
    archive_bytes = 0

    if path.is_file() and path.suffix.lower() == ".zip":
        archive_bytes = path.stat().st_size
        try:
            with zipfile.ZipFile(path, "r") as zf:
                bad_entry = zf.testzip()
                if bad_entry is not None:
                    errors.append(f"Corrupt ZIP CRC at entry {bad_entry}")
                for name in zf.namelist():
                    norm = name.replace("\\", "/")
                    if norm.endswith("/level.dat") or norm == "level.dat":
                        level_dat_bytes = zf.read(name)
                    elif "/region/r." in f"/{norm}" and norm.endswith(".mca"):
                        mca_blobs.append((norm, zf.read(name)))
        except zipfile.BadZipFile as exc:
            errors.append(f"Invalid ZIP archive: {exc}")
    elif path.is_dir():
        ld = path / "level.dat"
        if ld.is_file():
            level_dat_bytes = ld.read_bytes()
        for mca_p in sorted(path.rglob("region/r.*.mca")):
            rel = mca_p.relative_to(path).as_posix()
            data = mca_p.read_bytes()
            archive_bytes += len(data)
            mca_blobs.append((rel, data))
    else:
        errors.append(f"Unsupported .mca target path: {path}")

    level_name = ""
    level_data_version = 0
    if level_dat_bytes is None:
        errors.append("Missing level.dat in Java save archive")
    else:
        try:
            _, ld_root = read_nbt_bytes(level_dat_bytes)
            ld_data = ld_root.get("Data", {})
            if not isinstance(ld_data, dict):
                errors.append("level.dat missing Data compound")
            else:
                level_name = str(ld_data.get("LevelName", ""))
                level_data_version = int(ld_data.get("DataVersion", 0))
                if level_data_version == 0 and isinstance(ld_data.get("Version"), dict):
                    level_data_version = int(ld_data["Version"].get("Id", 0))
                if level_data_version <= 0:
                    errors.append("level.dat missing valid DataVersion")
        except Exception as exc:
            errors.append(f"Failed to parse level.dat NBT: {exc}")

    if not mca_blobs:
        errors.append("No region/r.*.mca files found in Java save archive")

    chunks_verified = 0
    total_non_air = 0
    chunk_data_versions: set[int] = set()

    for rel_name, blob in mca_blobs:
        if len(blob) < 8192:
            errors.append(f"{rel_name}: smaller than 8192-byte Anvil header ({len(blob)} bytes)")
            continue
        if len(blob) % 4096 != 0:
            errors.append(f"{rel_name}: file size {len(blob)} is not a multiple of 4096-byte Anvil sectors")
        for idx in range(1024):
            entry = struct.unpack(">I", blob[idx * 4 : idx * 4 + 4])[0]
            if entry == 0:
                continue
            sector_off = entry >> 8
            sector_cnt = entry & 0xFF
            if sector_off < 2 or sector_cnt == 0:
                errors.append(f"{rel_name}: invalid location entry {idx} (off={sector_off}, cnt={sector_cnt})")
                continue
            byte_off = sector_off * 4096
            byte_end = byte_off + sector_cnt * 4096
            if byte_end > len(blob):
                errors.append(f"{rel_name}: chunk slot {idx} extends past EOF ({byte_end} > {len(blob)})")
                continue
            chunk_len = struct.unpack(">I", blob[byte_off : byte_off + 4])[0]
            comp_type = blob[byte_off + 4]
            if chunk_len < 1 or byte_off + 4 + chunk_len > byte_end:
                errors.append(f"{rel_name}: chunk slot {idx} invalid payload length {chunk_len}")
                continue
            payload = blob[byte_off + 5 : byte_off + 4 + chunk_len]
            try:
                if comp_type == 1:
                    nbt_raw = gzip.decompress(payload)
                elif comp_type == 2:
                    nbt_raw = zlib.decompress(payload)
                elif comp_type == 3:
                    nbt_raw = payload
                else:
                    errors.append(f"{rel_name}: chunk slot {idx} unsupported compression type {comp_type}")
                    continue
                _, croot = read_nbt_bytes(nbt_raw)
            except Exception as exc:
                errors.append(f"{rel_name}: chunk slot {idx} decompress/NBT error: {exc}")
                continue

            cdv = int(croot.get("DataVersion", 0))
            if cdv > 0:
                chunk_data_versions.add(cdv)
            sections = croot.get("sections", [])
            if not isinstance(sections, list):
                errors.append(f"{rel_name}: chunk slot {idx} missing sections list")
                continue
            for sec in sections:
                if isinstance(sec, dict):
                    cnt, serr = _count_chunk_section_non_air(sec)
                    if serr:
                        errors.append(f"{rel_name}: chunk slot {idx}: {serr}")
                    total_non_air += cnt
            chunks_verified += 1

    if chunks_verified == 0:
        errors.append("Zero valid chunks decoded from .mca region files")

    return {
        "path": str(path),
        "bytes": archive_bytes,
        "valid": len(errors) == 0,
        "level_name": level_name,
        "data_version": level_data_version,
        "chunk_data_versions": sorted(chunk_data_versions),
        "region_files": len(mca_blobs),
        "chunks_verified": chunks_verified,
        "decoded_non_air_blocks": total_non_air,
        "errors": errors,
    }


def load_artifact(path: Path) -> VoxelArtifact:
    suf = path.suffix.lower()
    if suf == ".litematic":
        return load_litematic(path)
    if suf == ".schem":
        return load_schem(path)
    raise ValueError(f"Unsupported voxel artifact extension '{suf}'; expected .litematic or .schem")


# ---------------------------------------------------------------------------
# 4. Independent L0 Hard Physical Gates & Spatial Geometry Analysis
# ---------------------------------------------------------------------------

def detect_ground_y(blocks: dict[tuple[int, int, int], tuple[str, str]]) -> int:
    """Deterministically detect top surface Y of ground/terrain slab purely from voxel density."""
    if not blocks:
        return 0
    ys = [y for (_, y, _) in blocks]
    min_y, max_y = min(ys), max(ys)
    mid_y = min_y + max(1, (max_y - min_y) // 2)
    counts: Counter[int] = Counter()
    for (_, y, _), (base, _) in blocks.items():
        if y <= mid_y and base not in LIQUID_BLOCKS:
            counts[y] += 1
    if not counts:
        return min_y
    peak = max(counts.values())
    # Highest Y in the lower half whose solid footprint is >= 70% of the widest lower layer
    ground_candidates = [y for y, c in counts.items() if c >= peak * 0.70]
    return max(ground_candidates) if ground_candidates else min_y


def analyze_l0_physics(blocks: dict[tuple[int, int, int], tuple[str, str]]) -> dict[str, Any]:
    """Run independent L0 binary physical gates directly on decoded voxel coordinates."""
    if not blocks:
        return {
            "passed": False,
            "ground_y": 0,
            "non_air_blocks": 0,
            "unique_states": 0,
            "gates": {
                "floating_clusters": {"passed": False, "count": 0, "reason": "empty_artifact"},
                "unsupported_gravity_blocks": {"passed": True, "count": 0},
                "roof_open_holes": {"passed": True, "count": 0},
                "interior_reachable": {"passed": False, "applicable": False, "reachable_cells": 0},
            },
            "spatial": {
                "interior_cols": 0,
                "walkable_cells": 0,
                "reachable_cells": 0,
                "mean_headroom": 0.0,
            },
        }

    xs = [x for (x, _, _) in blocks]
    ys = [y for (_, y, _) in blocks]
    zs = [z for (_, _, z) in blocks]
    min_x, max_x = min(xs), max(xs)
    min_y, max_y = min(ys), max(ys)
    min_z, max_z = min(zs), max(zs)
    ground_y = detect_ground_y(blocks)
    unique_states = len({spec for (_, spec) in blocks.values()})

    # --- L0-1: Floating Cluster Detection (6-connected structural + 26-connected eave ornament check) ---
    solid_coords = {
        pos for pos, (base, _) in blocks.items()
        if base not in AIR_BLOCKS and base not in LIQUID_BLOCKS
    }
    grounded_6: set[tuple[int, int, int]] = set()
    q6: deque[tuple[int, int, int]] = deque()
    for pos in solid_coords:
        if pos[1] <= ground_y or pos[1] == min_y:
            grounded_6.add(pos)
            q6.append(pos)

    DIRS_6 = ((1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1))
    while q6:
        cx, cy, cz = q6.popleft()
        for dx, dy, dz in DIRS_6:
            nb = (cx + dx, cy + dy, cz + dz)
            if nb in solid_coords and nb not in grounded_6:
                grounded_6.add(nb)
                q6.append(nb)

    ungrounded = solid_coords - grounded_6
    # Group ungrounded into 6-connected components; allow diagonal 26-connected thin eave/leaf tips
    DIRS_26 = [
        (dx, dy, dz)
        for dx in (-1, 0, 1)
        for dy in (-1, 0, 1)
        for dz in (-1, 0, 1)
        if not (dx == 0 and dy == 0 and dz == 0)
    ]
    seen_u: set[tuple[int, int, int]] = set()
    floating_clusters: list[dict[str, Any]] = []
    exempted_diagonal_tips = 0

    for seed in ungrounded:
        if seed in seen_u:
            continue
        comp: list[tuple[int, int, int]] = []
        cq: deque[tuple[int, int, int]] = deque([seed])
        seen_u.add(seed)
        while cq:
            p = cq.popleft()
            comp.append(p)
            px, py, pz = p
            for dx, dy, dz in DIRS_6:
                nb = (px + dx, py + dy, pz + dz)
                if nb in ungrounded and nb not in seen_u:
                    seen_u.add(nb)
                    cq.append(nb)

        # Diagonal roof corner / foliage ornament exemption: small cluster of non-cube ornaments/leaves
        # touching a grounded voxel via 26-neighborhood (e.g. diagonal pitched-roof hip/eave corner)
        all_ornament = all(is_diagonal_ornament_exempt(blocks[p][0]) for p in comp)
        touches_grounded_26 = False
        if all_ornament and len(comp) <= 4:
            for px, py, pz in comp:
                for dx, dy, dz in DIRS_26:
                    if (px + dx, py + dy, pz + dz) in grounded_6:
                        touches_grounded_26 = True
                        break
                if touches_grounded_26:
                    break
        if touches_grounded_26:
            exempted_diagonal_tips += len(comp)
            continue

        floating_clusters.append({
            "size": len(comp),
            "sample": list(comp[0]),
            "block": blocks[comp[0]][0],
        })

    floating_clusters.sort(key=lambda c: -c["size"])

    # --- L0-2: Unsupported Gravity Blocks ---
    unsupported_gravity: list[dict[str, Any]] = []
    for (x, y, z), (base, _) in blocks.items():
        if not is_gravity_block(base) or y <= min_y:
            continue
        below = blocks.get((x, y - 1, z))
        if below is None or not is_gravity_support_below(below[0], below[1]):
            unsupported_gravity.append({"pos": [x, y, z], "block": base})

    # --- Architectural bounds & column profiles (for L0-3 roof holes & L0-4 interior reachability) ---
    # Architectural voxels = non-air, non-liquid, non-botanical above ground_y
    arch_above = {
        pos: val for pos, val in blocks.items()
        if pos[1] > ground_y and val[0] not in LIQUID_BLOCKS and not is_botanical_block(val[0])
    }

    col_solid_ys: dict[tuple[int, int], set[int]] = {}
    for (x, y, z), (base, spec) in arch_above.items():
        if not is_passable_for_player(base, spec):
            col_solid_ys.setdefault((x, z), set()).add(y)

    # A wall column has >= 3 vertically contiguous solid blocks inside the ground-story wall band
    # [ground_y + 1 .. ground_y + 8] (excludes 1-block floors and 2-block plinth+floor stacks!).
    wall_cols: set[tuple[int, int]] = set()
    # A roofed column has a solid overhead block at ry >= ground_y + 3 with >= 2 vertical non-solid
    # clearance blocks beneath it inside [ground_y + 1 .. ry - 1] (excludes solid pillars/lamps!).
    col_roof_top: dict[tuple[int, int], int] = {}

    for col, ys_set in col_solid_ys.items():
        # Check contiguous vertical solid run in [ground_y + 1 .. ground_y + 8]
        run = 0
        max_run = 0
        for yy in range(ground_y + 1, ground_y + 9):
            if yy in ys_set:
                run += 1
                if run > max_run:
                    max_run = run
            else:
                run = 0
        if max_run >= 3:
            wall_cols.add(col)

        # Find highest overhead roof block with at least 2 passable voxels beneath it
        top_ry = max(ys_set)
        if top_ry >= ground_y + 3:
            air_under = sum(1 for yy in range(ground_y + 1, top_ry) if yy not in ys_set)
            if air_under >= 2:
                col_roof_top[col] = top_ry

    if arch_above:
        ax0 = min(p[0] for p in arch_above)
        ax1 = max(p[0] for p in arch_above)
        az0 = min(p[2] for p in arch_above)
        az1 = max(p[2] for p in arch_above)
    else:
        ax0, ax1, az0, az1 = min_x, max_x, min_z, max_z

    # Close doorway/archway lintels (up to 4 blocks wide) in the 2D wall perimeter:
    # columns with overhead header masonry (y >= ground_y + 3) spanning between two wall_cols.
    enclosing_cols = set(wall_cols)
    for col, ys_set in col_solid_ys.items():
        if col in enclosing_cols:
            continue
        if not any(yy >= ground_y + 3 for yy in ys_set):
            continue
        cx, cz = col
        # Check X-axis doorway span <= 4 blocks between two wall columns
        lx = next((d for d in range(1, 5) if (cx - d, cz) in wall_cols), None)
        rx = next((d for d in range(1, 5) if (cx + d, cz) in wall_cols), None)
        flanked_x = lx is not None and rx is not None and (lx + rx - 1) <= 4
        # Check Z-axis doorway span <= 4 blocks between two wall columns
        lz = next((d for d in range(1, 5) if (cx, cz - d) in wall_cols), None)
        rz = next((d for d in range(1, 5) if (cx, cz + d) in wall_cols), None)
        flanked_z = lz is not None and rz is not None and (lz + rz - 1) <= 4
        if flanked_x or flanked_z:
            enclosing_cols.add(col)

    # Topological 2D exterior flood-fill from outside the architectural bounding envelope across
    # all non-enclosing columns. Any column unreachable from the outside is strictly enclosed
    # inside a building wall perimeter (immune to distant trees, porches, or neighboring wings!).
    DIRS_4 = ((1, 0), (-1, 0), (0, 1), (0, -1))
    pad_x0, pad_x1 = ax0 - 1, ax1 + 1
    pad_z0, pad_z1 = az0 - 1, az1 + 1
    ext_2d: set[tuple[int, int]] = set()
    q2d: deque[tuple[int, int]] = deque()
    for x in range(pad_x0, pad_x1 + 1):
        for z in (pad_z0, pad_z1):
            if (x, z) not in enclosing_cols and (x, z) not in ext_2d:
                ext_2d.add((x, z))
                q2d.append((x, z))
    for z in range(pad_z0, pad_z1 + 1):
        for x in (pad_x0, pad_x1):
            if (x, z) not in enclosing_cols and (x, z) not in ext_2d:
                ext_2d.add((x, z))
                q2d.append((x, z))
    while q2d:
        cx, cz = q2d.popleft()
        for dx, dz in DIRS_4:
            nx, nz = cx + dx, cz + dz
            if pad_x0 <= nx <= pad_x1 and pad_z0 <= nz <= pad_z1:
                nb = (nx, nz)
                if nb not in ext_2d and nb not in enclosing_cols:
                    ext_2d.add(nb)
                    q2d.append(nb)

    enclosed_non_wall: set[tuple[int, int]] = {
        (x, z)
        for z in range(az0, az1 + 1)
        for x in range(ax0, ax1 + 1)
        if (x, z) not in enclosing_cols and (x, z) not in ext_2d
    }

    # --- L0-3: Roof Open Holes inside roofed enclosed rooms ---
    # Partition enclosed_non_wall into 4-connected room footprints; any room with >= 9 cells and
    # >= 70% overhead roof cover is a roofed interior chamber (excludes intentional open courtyards).
    roof_open_holes: list[list[int]] = []
    roofed_interior_cols: set[tuple[int, int]] = set()
    seen_cols: set[tuple[int, int]] = set()

    for seed in enclosed_non_wall:
        if seed in seen_cols:
            continue
        room: list[tuple[int, int]] = []
        rq: deque[tuple[int, int]] = deque([seed])
        seen_cols.add(seed)
        while rq:
            cx, cz = rq.popleft()
            room.append((cx, cz))
            for dx, dz in DIRS_4:
                nb = (cx + dx, cz + dz)
                if nb in enclosed_non_wall and nb not in seen_cols:
                    seen_cols.add(nb)
                    rq.append(nb)
        if len(room) < 9:
            continue
        roofed = [c for c in room if c in col_roof_top]
        unroofed = [c for c in room if c not in col_roof_top]
        cover_ratio = len(roofed) / len(room)
        if cover_ratio >= 0.70:
            roofed_interior_cols.update(roofed)
            for ux, uz in unroofed:
                # Ignore columns containing exterior-only water or tree canopies
                if blocks.get((ux, ground_y, uz), ("", ""))[0] in LIQUID_BLOCKS:
                    continue
                roof_open_holes.append([ux, ground_y + 1, uz])

    # --- L0-4: Independent 2-high (0.6x1.8) Exterior-to-Interior BFS Reachability ---
    def is_standable_cell(x: int, y: int, z: int) -> bool:
        below = blocks.get((x, y - 1, z))
        if below is None or not is_solid_support_for_standing(below[0], below[1]):
            return False
        b0 = blocks.get((x, y, z))
        b1 = blocks.get((x, y + 1, z))
        ok0 = b0 is None or is_passable_for_player(b0[0], b0[1])
        ok1 = b1 is None or is_passable_for_player(b1[0], b1[1])
        return ok0 and ok1

    interior_applicable = len(roofed_interior_cols) >= 12
    walkable_interior: set[tuple[int, int, int]] = set()
    headroom_by_cell: dict[tuple[int, int, int], float] = {}

    if interior_applicable:
        scan_y0 = ground_y + 1
        scan_y1 = min(max_y, ground_y + 6)
        for ix, iz in roofed_interior_cols:
            ceil_y = col_roof_top.get((ix, iz), scan_y1 + 1)
            top_y = min(ceil_y - 1, scan_y1)
            for y in range(scan_y0, top_y + 1):
                if is_standable_cell(ix, y, iz):
                    walkable_interior.add((ix, y, iz))
                    hr = 2.0
                    hy = y + 2
                    while hy < ceil_y and hy <= y + 9:
                        b = blocks.get((ix, hy, iz))
                        if b is None or is_passable_for_player(b[0], b[1]):
                            hr += 1.0
                            hy += 1
                        else:
                            break
                    headroom_by_cell[(ix, y, iz)] = hr

    reachable_interior: set[tuple[int, int, int]] = set()
    if interior_applicable and walkable_interior:
        bx0, bx1 = ax0 - 2, ax1 + 2
        bz0, bz1 = az0 - 2, az1 + 2
        by0 = max(min_y + 1, ground_y)
        by1 = min(max_y + 1, ground_y + 9)

        visited: set[tuple[int, int, int]] = set()
        bfs_q: deque[tuple[int, int, int]] = deque()

        # Seed open-sky exterior standable cells outside roofed_interior_cols
        for sx in range(bx0, bx1 + 1):
            for sz in range(bz0, bz1 + 1):
                if (sx, sz) in roofed_interior_cols:
                    continue
                if (sx, sz) in col_roof_top:
                    continue
                for sy in range(by0, min(by1, ground_y + 5) + 1):
                    if is_standable_cell(sx, sy, sz):
                        cell = (sx, sy, sz)
                        visited.add(cell)
                        bfs_q.append(cell)

        while bfs_q:
            cx, cy, cz = bfs_q.popleft()
            if (cx, cy, cz) in walkable_interior:
                reachable_interior.add((cx, cy, cz))
            for dx, dz in DIRS_4:
                nx, nz = cx + dx, cz + dz
                if nx < bx0 or nx > bx1 or nz < bz0 or nz > bz1:
                    continue
                for dy in (0, 1, -1):
                    ny = cy + dy
                    if ny < by0 or ny > by1:
                        continue
                    nxt = (nx, ny, nz)
                    if nxt in visited:
                        continue
                    if not is_standable_cell(nx, ny, nz):
                        continue
                    # Step-up requires headroom at source top (cy + 2); step-down requires headroom at target top (ny + 2)
                    if dy == 1:
                        b_up = blocks.get((cx, cy + 2, cz))
                        if b_up is not None and not is_passable_for_player(b_up[0], b_up[1]):
                            continue
                    elif dy == -1:
                        b_dn = blocks.get((nx, ny + 2, nz))
                        if b_dn is not None and not is_passable_for_player(b_dn[0], b_dn[1]):
                            continue
                    visited.add(nxt)
                    bfs_q.append(nxt)

    reachable_count = len(reachable_interior)
    mean_headroom = (
        round(sum(headroom_by_cell[c] for c in reachable_interior) / reachable_count, 2)
        if reachable_count > 0
        else 0.0
    )
    interior_gate_pass = (not interior_applicable) or (reachable_count > 0)

    floating_pass = len(floating_clusters) == 0
    gravity_pass = len(unsupported_gravity) == 0
    roof_pass = len(roof_open_holes) == 0
    all_l0_pass = floating_pass and gravity_pass and roof_pass and interior_gate_pass

    return {
        "passed": all_l0_pass,
        "ground_y": ground_y,
        "bounds": [min_x, min_y, min_z, max_x, max_y, max_z],
        "non_air_blocks": len(blocks),
        "unique_states": unique_states,
        "gates": {
            "floating_clusters": {
                "passed": floating_pass,
                "count": len(floating_clusters),
                "exempted_diagonal_ornaments": exempted_diagonal_tips,
                "samples": floating_clusters[:5],
            },
            "unsupported_gravity_blocks": {
                "passed": gravity_pass,
                "count": len(unsupported_gravity),
                "samples": unsupported_gravity[:5],
            },
            "roof_open_holes": {
                "passed": roof_pass,
                "count": len(roof_open_holes),
                "samples": roof_open_holes[:5],
            },
            "interior_reachable": {
                "passed": interior_gate_pass,
                "applicable": interior_applicable,
                "roofed_interior_cols": len(roofed_interior_cols),
                "walkable_cells": len(walkable_interior),
                "reachable_cells": reachable_count,
                "mean_headroom": mean_headroom,
            },
        },
        "spatial": {
            "roofed_interior_cols": len(roofed_interior_cols),
            "walkable_cells": len(walkable_interior),
            "reachable_cells": reachable_count,
            "mean_headroom": mean_headroom,
        },
    }


# ---------------------------------------------------------------------------
# 5. Independent L1 Frozen Task Rubric Evaluator
# ---------------------------------------------------------------------------

def _largest_contiguous_water(blocks: dict[tuple[int, int, int], tuple[str, str]]) -> tuple[int, set[tuple[int, int]]]:
    water_voxels = {pos for pos, (base, _) in blocks.items() if base == "water"}
    if not water_voxels:
        return 0, set()
    # Group by 4-connected XZ water columns (so deep canals count as one contiguous body)
    water_cols: dict[tuple[int, int], list[int]] = {}
    for x, y, z in water_voxels:
        water_cols.setdefault((x, z), []).append(y)

    seen: set[tuple[int, int]] = set()
    best_voxels = 0
    best_cols: set[tuple[int, int]] = set()
    for seed in water_cols:
        if seed in seen:
            continue
        q: deque[tuple[int, int]] = deque([seed])
        seen.add(seed)
        comp_cols: set[tuple[int, int]] = set()
        comp_voxels = 0
        while q:
            cx, cz = q.popleft()
            comp_cols.add((cx, cz))
            comp_voxels += len(water_cols[(cx, cz)])
            for dx, dz in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                nb = (cx + dx, cz + dz)
                if nb in water_cols and nb not in seen:
                    seen.add(nb)
                    q.append(nb)
        if comp_voxels > best_voxels:
            best_voxels = comp_voxels
            best_cols = comp_cols
    return best_voxels, best_cols


def evaluate_task_rubric(
    blocks: dict[tuple[int, int, int], tuple[str, str]],
    l0: dict[str, Any],
    rubric: dict[str, Any],
) -> dict[str, Any]:
    ground_y = int(l0.get("ground_y", 0))
    arch_blocks = {
        pos: val for pos, val in blocks.items()
        if pos[1] > ground_y and val[0] not in TERRAIN_BLOCKS and not is_botanical_block(val[0])
    }
    arch_count = len(arch_blocks)
    if arch_blocks:
        ax0 = min(p[0] for p in arch_blocks)
        ax1 = max(p[0] for p in arch_blocks)
        ay1 = max(p[1] for p in arch_blocks)
        az0 = min(p[2] for p in arch_blocks)
        az1 = max(p[2] for p in arch_blocks)
        arch_dx = ax1 - ax0 + 1
        arch_dz = az1 - az0 + 1
        arch_h = ay1 - ground_y
    else:
        ax0 = ax1 = ay1 = az0 = az1 = 0
        arch_dx = arch_dz = arch_h = 0

    non_cube_count = sum(1 for (base, _) in arch_blocks.values() if is_non_cube_arch_block(base))
    non_cube_ratio = round(non_cube_count / arch_count, 4) if arch_count > 0 else 0.0
    unique_states = int(l0.get("unique_states", 0))

    # Water top Y per XZ column for bridge check
    water_top_y: dict[tuple[int, int], int] = {}
    for (x, y, z), (base, _) in blocks.items():
        if base == "water":
            prev = water_top_y.get((x, z))
            if prev is None or y > prev:
                water_top_y[(x, z)] = y
    largest_water_voxels, _ = _largest_contiguous_water(blocks)

    results: list[dict[str, Any]] = []
    for req in rubric.get("requirements", []):
        rid = str(req["id"])
        pred = str(req["predicate"])
        params = req.get("params", {})
        passed = False
        measured: Any = None
        threshold: Any = params

        if pred == "arch_footprint_span":
            major = max(arch_dx, arch_dz)
            minor = min(arch_dx, arch_dz)
            passed = major >= int(params["min_major_span"]) and minor >= int(params["min_minor_span"])
            measured = {"dx": arch_dx, "dz": arch_dz}

        elif pred == "arch_height_above_ground":
            passed = arch_h >= int(params["min_height"])
            measured = {"height_above_ground": arch_h, "ground_y": ground_y, "max_arch_y": ay1}

        elif pred == "pitched_roof_profile":
            min_y_cut = ground_y + int(params["min_y_above_ground"])
            sloped_ys: list[int] = [
                y for (_, y, _), (base, _) in arch_blocks.items()
                if y >= min_y_cut and base.endswith(("_stairs", "_slab"))
            ]
            distinct_ys = len(set(sloped_ys))
            passed = (
                len(sloped_ys) >= int(params["min_sloped_blocks"])
                and distinct_ys >= int(params["min_distinct_y_levels"])
            )
            measured = {"sloped_blocks": len(sloped_ys), "distinct_y_levels": distinct_ys}

        elif pred == "non_cube_arch_ratio":
            passed = non_cube_ratio >= float(params["min_ratio"])
            measured = {
                "non_cube_blocks": non_cube_count,
                "arch_blocks": arch_count,
                "ratio": non_cube_ratio,
            }

        elif pred == "unique_block_states":
            passed = unique_states >= int(params["min_states"])
            measured = {"unique_states": unique_states}

        elif pred == "reachable_interior_cells":
            rc = int(l0["spatial"]["reachable_cells"])
            passed = rc >= int(params["min_reachable_cells"])
            measured = {"reachable_cells": rc}

        elif pred == "mean_interior_headroom":
            hr = float(l0["spatial"]["mean_headroom"])
            passed = hr >= float(params["min_headroom"])
            measured = {"mean_headroom": hr}

        elif pred == "emissive_light_blocks":
            cnt = sum(1 for (base, _) in blocks.values() if is_emissive_light(base))
            passed = cnt >= int(params["min_count"])
            measured = {"light_blocks": cnt}

        elif pred == "furnishing_blocks":
            cnt = sum(1 for (base, _) in blocks.values() if is_furnishing_block(base))
            passed = cnt >= int(params["min_count"])
            measured = {"furnishing_blocks": cnt}

        elif pred == "contiguous_water_body":
            passed = largest_water_voxels >= int(params["min_water_blocks"])
            measured = {"largest_water_blocks": largest_water_voxels}

        elif pred == "bridge_over_water":
            min_hr = int(params.get("min_headroom", 2))
            deck_cols = 0
            for (wx, wz), wy_top in water_top_y.items():
                # Check if a solid non-botanical structural block sits 1..6 blocks above water surface
                # with >= min_hr clear air blocks above it
                found_deck = False
                for y in range(wy_top + 1, wy_top + 7):
                    b = blocks.get((wx, y, wz))
                    if b is None or b[0] in LIQUID_BLOCKS or is_botanical_block(b[0]):
                        continue
                    if not is_solid_support_for_standing(b[0], b[1]):
                        continue
                    head_ok = True
                    for hy in range(1, min_hr + 1):
                        above = blocks.get((wx, y + hy, wz))
                        if above is not None and not is_passable_for_player(above[0], above[1]):
                            head_ok = False
                            break
                    if head_ok:
                        found_deck = True
                        break
                if found_deck:
                    deck_cols += 1
            passed = deck_cols >= int(params["min_deck_columns"])
            measured = {"bridge_deck_columns_over_water": deck_cols}

        elif pred == "vertical_tower_landmark":
            min_h = int(params["min_height_above_ground"])
            band_h = int(params.get("crown_band_height", 8))
            max_span = int(params.get("max_crown_span", 14))
            crown_min_y = ay1 - band_h + 1
            crown_pts = [(x, z) for (x, y, z) in arch_blocks if y >= crown_min_y]
            if crown_pts:
                cdx = max(p[0] for p in crown_pts) - min(p[0] for p in crown_pts) + 1
                cdz = max(p[1] for p in crown_pts) - min(p[1] for p in crown_pts) + 1
            else:
                cdx = cdz = 0
            passed = (
                arch_h >= min_h
                and len(crown_pts) >= 4
                and cdx <= max_span
                and cdz <= max_span
            )
            measured = {
                "height_above_ground": arch_h,
                "crown_dx": cdx,
                "crown_dz": cdz,
                "crown_voxels": len(crown_pts),
            }

        else:
            raise ValueError(f"Unknown task rubric predicate: {pred}")

        results.append({
            "id": rid,
            "category": req.get("category", "general"),
            "description": req.get("description", ""),
            "passed": passed,
            "measured": measured,
            "threshold": threshold,
        })

    passed_count = sum(1 for r in results if r["passed"])
    total_count = len(results)
    return {
        "task_id": rubric.get("task_id", "unknown"),
        "title": rubric.get("title", ""),
        "passed_count": passed_count,
        "total_count": total_count,
        "score_label": f"{passed_count}/{total_count}",
        "all_passed": passed_count == total_count,
        "non_cube_arch_pct": round(non_cube_ratio * 100.0, 2),
        "requirements": results,
    }


# ---------------------------------------------------------------------------
# 6. Cross-Check Against `ouranix audit --json`
# ---------------------------------------------------------------------------

def cross_check_engine_audit(l0: dict[str, Any], engine_audit: dict[str, Any]) -> dict[str, Any]:
    """Compare independent L0 physical gates against `ouranix audit --json` physical gates."""
    mismatches: list[dict[str, Any]] = []

    # 1. Floating clusters
    ind_float_ok = bool(l0["gates"]["floating_clusters"]["passed"])
    fl = engine_audit.get("floating", {})
    if isinstance(fl, dict) and "floating_clusters" in fl:
        eng_float_ok = int(fl.get("floating_clusters", 0)) == 0
        if ind_float_ok != eng_float_ok:
            mismatches.append({
                "gate": "floating_clusters",
                "independent_passed": ind_float_ok,
                "engine_passed": eng_float_ok,
                "independent_count": l0["gates"]["floating_clusters"]["count"],
                "engine_count": fl.get("floating_clusters"),
            })

    # 2. Unsupported gravity blocks
    ind_grav_ok = bool(l0["gates"]["unsupported_gravity_blocks"]["passed"])
    craft = engine_audit.get("craft", engine_audit)
    bdefs = [d.get("code", "") for d in craft.get("blocking_defects", [])] if isinstance(craft, dict) else []
    eng_grav_ok = "UNSUPPORTED_GRAVITY_BLOCKS" not in bdefs
    if ind_grav_ok != eng_grav_ok:
        mismatches.append({
            "gate": "unsupported_gravity_blocks",
            "independent_passed": ind_grav_ok,
            "engine_passed": eng_grav_ok,
        })

    # 3. Roof open holes
    ind_roof_ok = bool(l0["gates"]["roof_open_holes"]["passed"])
    enc = engine_audit.get("enclosure", {})
    if isinstance(enc, dict) and "roof_open_holes" in enc:
        eng_roof_ok = int(enc.get("roof_open_holes", 0)) == 0
        if ind_roof_ok != eng_roof_ok:
            mismatches.append({
                "gate": "roof_open_holes",
                "independent_passed": ind_roof_ok,
                "engine_passed": eng_roof_ok,
                "independent_count": l0["gates"]["roof_open_holes"]["count"],
                "engine_count": enc.get("roof_open_holes"),
            })

    # 4. Exterior-to-interior reachability
    ind_reach_ok = bool(l0["gates"]["interior_reachable"]["passed"])
    eng_reach_ok = "UNREACHABLE_SEALED_INTERIOR" not in bdefs
    if ind_reach_ok != eng_reach_ok:
        mismatches.append({
            "gate": "interior_reachable",
            "independent_passed": ind_reach_ok,
            "engine_passed": eng_reach_ok,
        })

    return {
        "agreement": len(mismatches) == 0,
        "mismatch_count": len(mismatches),
        "mismatches": mismatches,
    }


# ---------------------------------------------------------------------------
# 7. High-Level Verification Entrypoint & CLI
# ---------------------------------------------------------------------------

def verify_artifacts(
    primary_path: Path,
    schem_path: Path | None = None,
    mca_path: Path | None = None,
    task_path: Path | None = None,
    engine_audit_path: Path | None = None,
) -> dict[str, Any]:
    primary = load_artifact(primary_path)
    l0 = analyze_l0_physics(primary.blocks)

    formats: dict[str, Any] = {
        primary.fmt: {
            "path": primary.path,
            "valid": primary.format_valid,
            "format_version": primary.format_version,
            "data_version": primary.data_version,
            "size": list(primary.size),
            "decoded_non_air_blocks": len(primary.blocks),
            "bytes": primary.metadata.get("bytes", 0),
            "errors": primary.format_errors,
        }
    }

    cross_format_parity = True
    parity_errors: list[str] = []

    if schem_path is not None:
        sch = load_schem(schem_path)
        formats["schem"] = {
            "path": sch.path,
            "valid": sch.format_valid,
            "format_version": sch.format_version,
            "data_version": sch.data_version,
            "size": list(sch.size),
            "decoded_non_air_blocks": len(sch.blocks),
            "bytes": sch.metadata.get("bytes", 0),
            "errors": sch.format_errors,
        }
        if not sch.format_valid:
            cross_format_parity = False
        if len(sch.blocks) != len(primary.blocks):
            cross_format_parity = False
            parity_errors.append(
                f"Block count mismatch: {primary.fmt}={len(primary.blocks)} vs schem={len(sch.blocks)}"
            )

    if mca_path is not None:
        mca = verify_mca_archive(mca_path)
        formats["mca"] = mca
        if not mca["valid"]:
            cross_format_parity = False
        if mca["decoded_non_air_blocks"] != len(primary.blocks):
            cross_format_parity = False
            parity_errors.append(
                f"Block count mismatch: {primary.fmt}={len(primary.blocks)} vs mca={mca['decoded_non_air_blocks']}"
            )

    report: dict[str, Any] = {
        "verifier": "ouranix-independent-verifier/1.0 (python-stdlib-only)",
        "primary_artifact": primary.path,
        "formats_all_valid": all(f["valid"] for f in formats.values()) and cross_format_parity,
        "cross_format_parity": cross_format_parity,
        "parity_errors": parity_errors,
        "formats": formats,
        "l0_physical_gates": l0,
    }

    if task_path is not None:
        rubric = json.loads(task_path.read_text(encoding="utf-8"))
        report["l1_task_rubric"] = evaluate_task_rubric(primary.blocks, l0, rubric)

    if engine_audit_path is not None:
        eng_json = json.loads(engine_audit_path.read_text(encoding="utf-8"))
        report["engine_audit_crosscheck"] = cross_check_engine_audit(l0, eng_json)

    return report


def _print_human_summary(rep: dict[str, Any]) -> None:
    print(f"Artifact: {rep['primary_artifact']}")
    fmt_ok = "PASS" if rep["formats_all_valid"] else "FAIL"
    print(f"  Format & Cross-Format Parity: {fmt_ok}")
    for fname, fdata in rep["formats"].items():
        st = "OK" if fdata["valid"] else f"FAIL ({fdata['errors']})"
        print(f"    - {fname:9s}: {st} | blocks={fdata['decoded_non_air_blocks']} | bytes={fdata['bytes']}")
    l0 = rep["l0_physical_gates"]
    print(f"  L0 Physical Gates: {'PASS' if l0['passed'] else 'FAIL'} (ground_y={l0['ground_y']}, blocks={l0['non_air_blocks']}, states={l0['unique_states']})")
    g = l0["gates"]
    print(f"    - floating_clusters          : {'PASS' if g['floating_clusters']['passed'] else 'FAIL'} (count={g['floating_clusters']['count']})")
    print(f"    - unsupported_gravity_blocks : {'PASS' if g['unsupported_gravity_blocks']['passed'] else 'FAIL'} (count={g['unsupported_gravity_blocks']['count']})")
    print(f"    - roof_open_holes            : {'PASS' if g['roof_open_holes']['passed'] else 'FAIL'} (count={g['roof_open_holes']['count']})")
    print(f"    - interior_reachable         : {'PASS' if g['interior_reachable']['passed'] else 'FAIL'} (reachable={g['interior_reachable']['reachable_cells']}, headroom={g['interior_reachable']['mean_headroom']})")
    if "l1_task_rubric" in rep:
        l1 = rep["l1_task_rubric"]
        print(f"  L1 Task Rubric ({l1['task_id']}): {l1['score_label']}")
        for item in l1["requirements"]:
            mark = "[PASS]" if item["passed"] else "[FAIL]"
            print(f"    {mark} {item['id']}: {item['measured']}")
    if "engine_audit_crosscheck" in rep:
        cc = rep["engine_audit_crosscheck"]
        mc = cc["mismatch_count"]
        msg = "AGREE (0 mismatches)" if cc["agreement"] else f"MISMATCH ({mc})"
        print(f"  Engine Audit Cross-Check: {msg}")


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(
        description="Independent zero-dependency verifier for exported Minecraft artifacts (.litematic / .schem / .mca)"
    )
    ap.add_argument("artifact", help="Path to primary .litematic or .schem artifact")
    ap.add_argument("--schem", default=None, help="Optional companion .schem file for format & parity verification")
    ap.add_argument("--mca", default=None, help="Optional companion Java save .zip or world dir for Anvil verification")
    ap.add_argument("--task", default=None, help="Optional frozen task rubric JSON (e.g. examples/tasks/canal_station.json)")
    ap.add_argument("--compare-engine", default=None, help="Optional JSON file from `ouranix audit --json` for L0 cross-check")
    ap.add_argument("--json", action="store_true", help="Output machine-readable JSON report")
    ap.add_argument(
        "--strict",
        action="store_true",
        help="Exit non-zero if format checks, L0 physical gates, L1 rubric, or engine cross-check fail",
    )
    args = ap.parse_args(argv)

    rep = verify_artifacts(
        primary_path=Path(args.artifact),
        schem_path=Path(args.schem) if args.schem else None,
        mca_path=Path(args.mca) if args.mca else None,
        task_path=Path(args.task) if args.task else None,
        engine_audit_path=Path(args.compare_engine) if args.compare_engine else None,
    )

    if args.json:
        print(json.dumps(rep, indent=2, ensure_ascii=False))
    else:
        _print_human_summary(rep)

    if args.strict:
        ok = rep["formats_all_valid"] and rep["l0_physical_gates"]["passed"]
        if "l1_task_rubric" in rep:
            ok = ok and rep["l1_task_rubric"]["all_passed"]
        if "engine_audit_crosscheck" in rep:
            ok = ok and rep["engine_audit_crosscheck"]["agreement"]
        return 0 if ok else 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
