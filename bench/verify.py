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
import html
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

# Untrusted-input safety caps (guards against zip-bombs, NBT nesting bombs, and spoofed volumes)
MAX_COMPRESSED_BYTES = 32 * 1024 * 1024      # 32 MiB compressed upload cap
MAX_DECOMPRESSED_BYTES = 128 * 1024 * 1024   # 128 MiB streaming decompression cap
MAX_NBT_DEPTH = 64                           # Maximum nested TAG_Compound / TAG_List depth
MAX_VOXEL_VOLUME = 64_000_000                # Max bounding-box cells decoded from a single schematic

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
    __slots__ = ("buf", "pos", "end", "max_depth")

    def __init__(self, data: bytes, max_depth: int = MAX_NBT_DEPTH) -> None:
        self.buf = memoryview(data)
        self.pos = 0
        self.end = len(data)
        self.max_depth = max_depth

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

    def read_payload(self, tag_type: int, depth: int = 0) -> Any:
        if depth > self.max_depth:
            raise NbtFormatError(f"NBT nesting depth exceeded limit ({self.max_depth})")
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
            if elem_type in (TAG_COMPOUND, TAG_LIST) and depth + 1 > self.max_depth:
                raise NbtFormatError(f"NBT nesting depth exceeded limit ({self.max_depth})")
            return [self.read_payload(elem_type, depth + 1) for _ in range(ln)]
        if tag_type == TAG_COMPOUND:
            out: dict[str, Any] = {}
            while True:
                t = self.read_u8()
                if t == TAG_END:
                    return out
                name = self.read_string()
                out[name] = self.read_payload(t, depth + 1)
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


def _safe_decompress(raw: bytes, wbits: int, max_decompressed_bytes: int) -> bytes:
    """Streaming inflate with strict output byte cap to neutralize gzip/zlib zip-bombs."""
    dec = zlib.decompressobj(wbits)
    out = bytearray()
    mv = memoryview(raw)
    step = 64 * 1024
    pos = 0
    while pos < len(mv):
        chunk = mv[pos : pos + step]
        pos += step
        remaining = max_decompressed_bytes - len(out)
        if remaining < 0:
            raise NbtFormatError(f"Decompressed NBT payload exceeds safety limit ({max_decompressed_bytes} bytes)")
        piece = dec.decompress(chunk, remaining + 1)
        out.extend(piece)
        if len(out) > max_decompressed_bytes:
            raise NbtFormatError(f"Decompressed NBT payload exceeds safety limit ({max_decompressed_bytes} bytes)")
        while dec.unconsumed_tail:
            remaining = max_decompressed_bytes - len(out)
            if remaining <= 0:
                raise NbtFormatError(f"Decompressed NBT payload exceeds safety limit ({max_decompressed_bytes} bytes)")
            piece = dec.decompress(dec.unconsumed_tail, remaining + 1)
            out.extend(piece)
            if len(out) > max_decompressed_bytes:
                raise NbtFormatError(f"Decompressed NBT payload exceeds safety limit ({max_decompressed_bytes} bytes)")
    tail = dec.flush(max(1, max_decompressed_bytes - len(out) + 1))
    out.extend(tail)
    if len(out) > max_decompressed_bytes:
        raise NbtFormatError(f"Decompressed NBT payload exceeds safety limit ({max_decompressed_bytes} bytes)")
    return bytes(out)


def read_nbt_bytes(
    raw: bytes,
    *,
    max_decompressed_bytes: int = MAX_DECOMPRESSED_BYTES,
    max_depth: int = MAX_NBT_DEPTH,
) -> tuple[str, dict[str, Any]]:
    """Decompress (gzip/zlib/raw) with strict zip-bomb & depth guards and parse root TAG_Compound."""
    if len(raw) >= 2 and raw[0] == 0x1F and raw[1] == 0x8B:
        try:
            raw = _safe_decompress(raw, 16 + zlib.MAX_WBITS, max_decompressed_bytes)
        except zlib.error as exc:
            raise NbtFormatError(f"Invalid gzip stream: {exc}") from exc
    elif len(raw) >= 2 and raw[0] == 0x78 and raw[1] in (0x01, 0x5E, 0x9C, 0xDA):
        try:
            raw = _safe_decompress(raw, zlib.MAX_WBITS, max_decompressed_bytes)
        except zlib.error as exc:
            raise NbtFormatError(f"Invalid zlib stream: {exc}") from exc
    elif len(raw) > max_decompressed_bytes:
        raise NbtFormatError(f"Raw NBT payload exceeds safety limit ({max_decompressed_bytes} bytes)")
    rdr = _NbtReader(raw, max_depth=max_depth)
    root_tag = rdr.read_u8()
    if root_tag != TAG_COMPOUND:
        raise NbtFormatError(f"Expected root TAG_Compound (10), got {root_tag}")
    root_name = rdr.read_string()
    root_val = rdr.read_payload(TAG_COMPOUND, depth=1)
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
    "iron_chain",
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
        or base in (
            "vine",
            "moss_carpet",
            "moss_block",
            "short_grass",
            "tall_grass",
            "fern",
            "large_fern",
            "pink_petals",
            "bamboo",
            "bamboo_sapling",
            "lily_pad",
            "sugar_cane",
            "sweet_berry_bush",
            "dandelion",
            "poppy",
            "blue_orchid",
            "allium",
            "azure_bluet",
            "oxeye_daisy",
            "cornflower",
            "lily_of_the_valley",
            "sunflower",
            "lilac",
            "rose_bush",
            "peony",
        )
        or base.endswith("_sapling")
        or base.endswith("_tulip")
    )


def is_glazing_or_fenestration(base: str) -> bool:
    return (
        base == "glass"
        or base == "glass_pane"
        or base == "tinted_glass"
        or base.endswith("_stained_glass")
        or base.endswith("_stained_glass_pane")
        or base == "iron_bars"
        or base.endswith("_bars")
        or base.endswith("_grate")
        or base.endswith("_trapdoor")
    )


def material_family(base: str) -> str:
    """Normalize block variants (prefixes, shape suffixes, and masonry/timber forms) to a material family.

    Uses two-stage suffix stripping so compound variants like `stone_brick_stairs`, `mossy_stone_brick_wall`,
    `deepslate_tile_slab`, and `brick_stairs` normalize to the exact same family as `stone_bricks`,
    `deepslate_tiles`, and `bricks`.
    """
    b = strip_ns(base.strip())
    # Stage 0: iteratively strip weathering/surface/variant prefixes
    prefixes = (
        "waxed_",
        "exposed_",
        "weathered_",
        "oxidized_",
        "stripped_",
        "cracked_",
        "mossy_",
        "polished_",
        "chiseled_",
        "smooth_",
        "cut_",
        "infested_",
        "cobbled_",
    )
    changed = True
    while changed:
        changed = False
        if b == "cobblestone":
            b = "stone"
            changed = True
            continue
        if b.startswith("cobblestone_"):
            b = "stone_" + b[len("cobblestone_") :]
            changed = True
            continue
        for pre in prefixes:
            if b.startswith(pre) and len(b) > len(pre):
                b = b[len(pre) :]
                changed = True
                break

    # Stage 1: strip architectural shape / sub-block suffixes
    shape_suffixes = (
        "_stained_glass_pane",
        "_stained_glass",
        "_hanging_sign",
        "_pressure_plate",
        "_fence_gate",
        "_trapdoor",
        "_stairs",
        "_slab",
        "_wall",
        "_fence",
        "_door",
        "_button",
        "_sign",
        "_pane",
        "_bars",
        "_grate",
        "_bulb",
    )
    for suf in shape_suffixes:
        if b.endswith(suf) and len(b) > len(suf):
            b = b[: -len(suf)]
            break

    # Stage 2: strip material form suffixes & unify singular/plural forms
    form_suffixes = (
        "_bricks",
        "_brick",
        "_tiles",
        "_tile",
        "_planks",
        "_log",
        "_wood",
        "_stem",
        "_hyphae",
        "_pillar",
        "_block",
        "_glass",
    )
    for suf in form_suffixes:
        if b.endswith(suf) and len(b) > len(suf):
            b = b[: -len(suf)]
            break

    if b == "bricks":
        b = "brick"
    return b or base


def is_non_cube_arch_block(base: str) -> bool:
    """Tectonic non-full-cube architectural framing & shaping blocks (excludes floor carpets/beds/banners/decor)."""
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
        "_sign",
        "_hanging_sign",
        "_bars",
        "_grate",
    )
    exact = {
        "iron_bars",
        "glass_pane",
        "chain",
        "iron_chain",
        "lantern",
        "soul_lantern",
        "end_rod",
        "bell",
        "lightning_rod",
        "ladder",
        "scaffolding",
    }
    return base in exact or base.endswith(suffixes) or base.endswith("_lantern")


def is_emissive_light(base: str) -> bool:
    return base in EMISSIVE_LIGHT_BLOCKS or base.endswith("_candle") or base == "candle" or base.endswith("_lantern")


def is_furnishing_block(base: str, exclude_carpets: bool = False) -> bool:
    if exclude_carpets and base.endswith("_carpet"):
        return False
    return (
        base in FURNISHING_EXACT
        or (not exclude_carpets and base.endswith("_carpet"))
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
        "_lantern",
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
        or base.endswith(("_slab", "_stairs", "_trapdoor", "_fence", "_wall", "_pane", "_banner", "_sign", "_hanging_sign", "_lantern"))
        or base in ("lantern", "soul_lantern", "chain", "iron_chain", "iron_bars", "end_rod", "lightning_rod", "bell", "torch", "wall_torch")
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


def _read_bounded_file(path: Path, max_bytes: int = MAX_COMPRESSED_BYTES) -> bytes:
    st = path.stat()
    if st.st_size > max_bytes:
        raise NbtFormatError(
            f"Artifact '{path.name}' size ({st.st_size} bytes) exceeds safety limit ({max_bytes} bytes)"
        )
    return path.read_bytes()


def load_litematic(
    path: Path,
    *,
    max_compressed_bytes: int = MAX_COMPRESSED_BYTES,
    max_decompressed_bytes: int = MAX_DECOMPRESSED_BYTES,
) -> VoxelArtifact:
    raw = _read_bounded_file(path, max_compressed_bytes)
    _, root = read_nbt_bytes(raw, max_decompressed_bytes=max_decompressed_bytes)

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


def load_schem(
    path: Path,
    *,
    max_compressed_bytes: int = MAX_COMPRESSED_BYTES,
    max_decompressed_bytes: int = MAX_DECOMPRESSED_BYTES,
) -> VoxelArtifact:
    raw = _read_bounded_file(path, max_compressed_bytes)
    _, root = read_nbt_bytes(raw, max_decompressed_bytes=max_decompressed_bytes)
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
    if vol > MAX_VOXEL_VOLUME:
        raise NbtFormatError(f"Schematic bounding volume ({vol}) exceeds safety limit ({MAX_VOXEL_VOLUME})")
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
    """Deterministically detect top surface Y of ground/terrain slab purely from voxel topology.

    Two anti-gaming invariants prevent flat roof slabs or hollow walls from masquerading as ground:
    1. A real ground/terrain slab fills a broad share of the schematic's XZ footprint (>= 35% of
       the total XZ area), disqualifying hollow perimeter walls (typically 15-25% fill).
    2. An elevated layer (y > min_y + 1) must rest on solid support directly beneath >= 55% of its
       blocks, disqualifying flat roofs / upper floors bridging over hollow cavities.
    """
    if not blocks:
        return 0
    xs = [x for (x, _, _) in blocks]
    ys = [y for (_, y, _) in blocks]
    zs = [z for (_, _, z) in blocks]
    min_y, max_y = min(ys), max(ys)
    mid_y = min_y + max(1, (max_y - min_y) // 2)
    bbox_area = max(1, (max(xs) - min(xs) + 1) * (max(zs) - min(zs) + 1))

    solid_by_y: dict[int, list[tuple[int, int]]] = {}
    for (x, y, z), (base, spec) in blocks.items():
        if y <= mid_y and base not in LIQUID_BLOCKS and not is_passable_for_player(base, spec):
            solid_by_y.setdefault(y, []).append((x, z))
    if not solid_by_y:
        return min_y

    eligible_counts: dict[int, int] = {}
    for y, cols in solid_by_y.items():
        # Disqualify hollow perimeter walls that occupy < 35% of the schematic XZ footprint
        if len(cols) < bbox_area * 0.35:
            continue
        if y <= min_y + 1:
            eligible_counts[y] = len(cols)
            continue
        supported = 0
        for cx, cz in cols:
            below = blocks.get((cx, y - 1, cz))
            if below is not None and below[0] not in AIR_BLOCKS and not is_passable_for_player(below[0], below[1]):
                supported += 1
        if supported >= len(cols) * 0.55:
            eligible_counts[y] = len(cols)

    if not eligible_counts:
        return min_y

    peak = max(eligible_counts.values())
    dense_low = [y for y in sorted(eligible_counts) if eligible_counts[y] >= peak * 0.55]
    if not dense_low:
        return min_y
    gy = dense_low[0]
    while (gy + 1) in eligible_counts and eligible_counts[gy + 1] >= peak * 0.65:
        gy += 1
    return gy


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
        # touching a grounded structural/foliage voxel via 26-neighborhood (e.g. diagonal pitched-roof
        # hip/eave corner). Never allows a hanging lantern (`hanging=true`) to use an interior furnishing
        # or a strictly lower (`dy == -1`) block as a structural support strut for mid-air chandelier slabs!
        all_ornament = all(is_diagonal_ornament_exempt(blocks[p][0]) for p in comp)
        touches_grounded_26 = False
        if all_ornament and len(comp) <= 4:
            for px, py, pz in comp:
                p_base, p_spec = blocks[(px, py, pz)]
                is_hanging_lantern = (
                    (p_base == "lantern" or p_base == "soul_lantern" or p_base.endswith("_lantern"))
                    and "hanging=true" in p_spec
                )
                for dx, dy, dz in DIRS_26:
                    nb_pos = (px + dx, py + dy, pz + dz)
                    if nb_pos not in grounded_6:
                        continue
                    nb_base = blocks[nb_pos][0]
                    if is_hanging_lantern and (dy < 0 or is_furnishing_block(nb_base, exclude_carpets=False)):
                        continue
                    if not is_botanical_block(p_base) and is_furnishing_block(nb_base, exclude_carpets=False):
                        continue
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
    # v1.2 terrain/plinth-aware per-column analysis:
    # A building on a hillside, cliff headland, terrace, or raised plinth has solid terrain/foundation
    # below its floor AND a genuine >=2-high passable interior cavity beneath its architectural roof.
    # Separating cavity columns from solid perimeter wall columns prevents hillsides/plinths from
    # being misclassified as wall_cols while preserving strict sealed-room detection (anti-Goodhart).
    arch_above = {
        pos: val for pos, val in blocks.items()
        if pos[1] > ground_y and val[0] not in LIQUID_BLOCKS and not is_botanical_block(val[0])
    }

    col_all_solid_ys: dict[tuple[int, int], set[int]] = {}
    col_arch_solid_ys: dict[tuple[int, int], set[int]] = {}
    col_liquid_ys: dict[tuple[int, int], set[int]] = {}
    for (x, y, z), (base, spec) in blocks.items():
        if base in AIR_BLOCKS or is_botanical_block(base):
            continue
        if base in LIQUID_BLOCKS:
            col_liquid_ys.setdefault((x, z), set()).add(y)
            continue
        if not is_passable_for_player(base, spec):
            col_all_solid_ys.setdefault((x, z), set()).add(y)
            if base not in TERRAIN_BLOCKS and not is_furnishing_block(base, exclude_carpets=True):
                col_arch_solid_ys.setdefault((x, z), set()).add(y)

    SOFT_TERRAIN_ONLY = frozenset({
        "grass_block", "dirt", "coarse_dirt", "rooted_dirt", "podzol", "mycelium",
        "mud", "clay", "sand", "red_sand", "gravel", "bedrock", "snow_block",
        "ice", "packed_ice", "blue_ice", "moss_block",
    })

    # Per-column lowest interior cavity: (floor_y, first_ceil_y, top_roof_y, cavity_has_liquid)
    # A genuine interior cavity has a solid floor fy, >=2 vertically contiguous passable voxels above it
    # (first_ceil_y - fy >= 3), and an architectural (non-soft-terrain) roof/ceiling at or above first_ceil_y.
    col_cavity: dict[tuple[int, int], tuple[int, int, int, bool]] = {}
    col_roof_top: dict[tuple[int, int], int] = {}
    col_stack_top: dict[tuple[int, int], int] = {}

    for col, ys_set in col_all_solid_ys.items():
        ys_sorted = sorted(ys_set)
        top_y = ys_sorted[-1]
        arch_ys = col_arch_solid_ys.get(col)
        liq_ys = col_liquid_ys.get(col)
        # Find the lowest >=2-high passable cavity capped by an overhead architectural block
        found_cav: tuple[int, int, int, bool] | None = None
        for idx in range(len(ys_sorted) - 1):
            fy = ys_sorted[idx]
            cy = ys_sorted[idx + 1]
            if cy - fy < 3:
                continue
            # Require at least one architectural (or above-ground non-soft-terrain) block at/above cy
            has_arch_roof = bool(arch_ys and any(ry >= cy for ry in arch_ys))
            if not has_arch_roof:
                # Allow raw-stone/deepslate/tuff arches & vaults above ground_y as structural roofs
                has_arch_roof = any(
                    ry >= cy and ry > ground_y and blocks[(col[0], ry, col[1])][0] not in SOFT_TERRAIN_ONLY
                    for ry in ys_sorted[idx + 1 :]
                )
            if not has_arch_roof:
                continue
            has_liq = bool(liq_ys and any(fy < ly < cy for ly in liq_ys))
            found_cav = (fy, cy, top_y, has_liq)
            break

        if found_cav is not None:
            col_cavity[col] = found_cav
            col_roof_top[col] = found_cav[2]
            col_stack_top[col] = found_cav[0]
        else:
            col_stack_top[col] = top_y

    # Identify genuine structural perimeter wall columns (excluding bare natural hillsides/terrains
    # and excluding open interior room columns sitting atop hills or raised plinths).
    DIRS_4 = ((1, 0), (-1, 0), (0, 1), (0, -1))
    wall_cols: set[tuple[int, int]] = set()
    for col, ys_set in col_all_solid_ys.items():
        if col in col_cavity:
            # Rule W2: 1st-floor solid manufactured wall supporting an open 2nd-floor window,
            # balcony, recessed dormer, or overhanging roof eave.
            # Distinguished from a raised plinth/hillside room floor by requiring BOTH:
            #   (a) >= 3 vertically contiguous manufactured architectural blocks ending at fy, AND
            #   (b) fy rises >= 3 blocks vertically above at least one 4-neighbor's base floor
            #       (exterior ground OR adjacent interior room floor).
            fy = col_cavity[col][0]
            arch_ys = col_arch_solid_ys.get(col)
            if arch_ys and (fy in arch_ys) and ((fy - 1) in arch_ys) and ((fy - 2) in arch_ys):
                cx, cz = col
                for dx, dz in DIRS_4:
                    nb = (cx + dx, cz + dz)
                    nb_base = col_stack_top.get(nb, ground_y)
                    if (fy - nb_base) >= 3 and all(yy in ys_set for yy in range(nb_base + 1, fy + 1)):
                        wall_cols.add(col)
                        break
            continue

        top_y = col_stack_top[col]
        if top_y < ground_y + 3:
            continue
        # Count highest contiguous solid run ending at top_y (or within the above-ground column)
        arch_ys = col_arch_solid_ys.get(col) or set()
        # Run of contiguous solid blocks containing >= 2 manufactured architectural blocks
        ys_sorted = sorted(y for y in ys_set if y > min_y)
        run_len = 0
        run_arch = 0
        best_ok = False
        prev_y: int | None = None
        for yy in ys_sorted:
            if prev_y is not None and yy == prev_y + 1:
                run_len += 1
            else:
                run_len = 1
                run_arch = 0
            if yy in arch_ys:
                run_arch += 1
            if run_len >= 3 and run_arch >= 2 and yy >= ground_y + 3:
                best_ok = True
                break
            prev_y = yy
        if best_ok:
            wall_cols.add(col)
            continue
        # Also allow pure raw-stone/deepslate/tuff vertical masonry walls (>=3 vertical step above neighbor)
        top_base = blocks[(col[0], top_y, col[1])][0]
        if top_base in ("stone", "deepslate", "tuff"):
            cx, cz = col
            min_nb = min((col_stack_top.get((cx + dx, cz + dz), ground_y) for dx, dz in DIRS_4), default=ground_y)
            if top_y - min_nb >= 3 and all(yy in ys_set for yy in range(top_y - 2, top_y + 1)):
                wall_cols.add(col)

    if arch_above:
        ax0 = min(p[0] for p in arch_above)
        ax1 = max(p[0] for p in arch_above)
        az0 = min(p[2] for p in arch_above)
        az1 = max(p[2] for p in arch_above)
    else:
        ax0, ax1, az0, az1 = min_x, max_x, min_z, max_z

    # Helper: does column carry an overhead architectural lintel/beam/arch/roof block above its floor?
    def _has_overhead_lintel(c: tuple[int, int]) -> bool:
        if c in col_cavity:
            return not col_cavity[c][3]
        ays = col_arch_solid_ys.get(c)
        if ays and any(yy >= ground_y + 3 for yy in ays):
            return True
        return False

    # Two-tier doorway/archway/arcade lintel closing in the 2D wall perimeter:
    #   Tier 1 (span <= 4 blocks): Standard doorways, double doors, arched portals, and windows
    #     flanked by wall_cols (works even next to porches, buttresses, and return walls).
    #   Tier 2 (span 5..8 blocks): Wide arched portals / colonnade bays strictly along an outer
    #     facade face with continuous overhead arch/roof (never bridges open sky or interior rooms!).
    enclosing_cols = set(wall_cols)
    for col in col_all_solid_ys:
        if col in enclosing_cols or not _has_overhead_lintel(col):
            continue
        cx, cz = col
        # Check X-axis lintel-bearing opening between two wall columns
        lx = next((d for d in range(1, 9) if (cx - d, cz) in wall_cols), None)
        rx = next((d for d in range(1, 9) if (cx + d, cz) in wall_cols), None)
        flanked_x = False
        if lx is not None and rx is not None:
            span_x = lx + rx - 1
            if span_x <= 4:
                flanked_x = True
            elif span_x <= 8:
                xl, xr = cx - lx, cx + rx
                outer_face_x = (
                    ((xl, cz - 1) not in wall_cols and (xr, cz - 1) not in wall_cols)
                    or ((xl, cz + 1) not in wall_cols and (xr, cz + 1) not in wall_cols)
                )
                near_ext_x = (
                    not ((cx, cz - 1) in col_cavity and (cx, cz + 1) in col_cavity)
                    or ((cx, cz - 2) not in col_cavity and (cx, cz - 2) not in wall_cols)
                    or ((cx, cz + 2) not in col_cavity and (cx, cz + 2) not in wall_cols)
                )
                if outer_face_x and near_ext_x and all(_has_overhead_lintel((cx + k, cz)) for k in range(-lx + 1, rx)):
                    flanked_x = True
        # Check Z-axis lintel-bearing opening between two wall columns
        lz = next((d for d in range(1, 9) if (cx, cz - d) in wall_cols), None)
        rz = next((d for d in range(1, 9) if (cx, cz + d) in wall_cols), None)
        flanked_z = False
        if lz is not None and rz is not None:
            span_z = lz + rz - 1
            if span_z <= 4:
                flanked_z = True
            elif span_z <= 8:
                zl, zr = cz - lz, cz + rz
                outer_face_z = (
                    ((cx - 1, zl) not in wall_cols and (cx - 1, zr) not in wall_cols)
                    or ((cx + 1, zl) not in wall_cols and (cx + 1, zr) not in wall_cols)
                )
                near_ext_z = (
                    not ((cx - 1, cz) in col_cavity and (cx + 1, cz) in col_cavity)
                    or ((cx - 2, cz) not in col_cavity and (cx - 2, cz) not in wall_cols)
                    or ((cx + 2, cz) not in col_cavity and (cx + 2, cz) not in wall_cols)
                )
                if outer_face_z and near_ext_z and all(_has_overhead_lintel((cx, cz + k)) for k in range(-lz + 1, rz)):
                    flanked_z = True
        if flanked_x or flanked_z:
            enclosing_cols.add(col)

    # Topological 2D exterior flood-fill from outside the architectural bounding envelope across
    # all non-enclosing columns. Any column unreachable from the outside is strictly enclosed
    # inside a building wall perimeter (immune to distant trees, porches, or neighboring wings!).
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
    # >= 70% overhead roof cover is a roofed interior chamber (excludes intentional open courtyards
    # and excludes liquid-floored waterways/culverts flowing underneath bridges).
    roof_open_holes: list[list[int]] = []
    roofed_interior_cols: set[tuple[int, int]] = set()
    roofed_rooms: list[set[tuple[int, int]]] = []
    open_courtyards: list[set[tuple[int, int]]] = []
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
            # Exclude under-bridge river channels / flooded culverts where >= 50% of roofed columns
            # have liquid (water/lava) occupying the space beneath the overhead bridge/arch deck.
            liq_cols = sum(1 for c in roofed if col_cavity.get(c, (0, 0, 0, False))[3])
            if liq_cols * 2 >= len(roofed):
                continue
            roofed_set = set(roofed)
            roofed_interior_cols.update(roofed_set)
            roofed_rooms.append(roofed_set)
            # Determine room's lower roof band (10th percentile of first-ceiling heights) so tall
            # interior furniture (e.g. stacked barrels/pots/bookshelves leaving 1-block gap under a
            # solid roof) is NOT falsely flagged as a roof open hole!
            room_ceil_ys = sorted(col_cavity[c][1] for c in roofed if c in col_cavity)
            room_min_roof_y = room_ceil_ys[len(room_ceil_ys) // 10] if room_ceil_ys else (ground_y + 3)
            for ux, uz in unroofed:
                # Ignore columns containing exterior-only water or tree canopies
                if blocks.get((ux, ground_y, uz), ("", ""))[0] in LIQUID_BLOCKS or col_liquid_ys.get((ux, uz)):
                    continue
                # If column actually has a solid architectural roof block at or above room_min_roof_y - 1,
                # it is roofed (e.g. tall furniture beneath a solid ceiling) — NOT a roof pinhole!
                u_arch_ys = col_arch_solid_ys.get((ux, uz))
                if u_arch_ys and max(u_arch_ys) >= room_min_roof_y - 1:
                    continue
                u_floor = col_stack_top.get((ux, uz), ground_y)
                roof_open_holes.append([ux, u_floor + 1, uz])
        elif cover_ratio <= 0.35:
            open_courtyards.append(set(unroofed))

    # Open-sided colonnaded pavilion / covered market hall fallback:
    # ONLY activates when no enclosed walled room (>= 12 cols) was found — never interferes with
    # sealed-room or roof-hole enforcement on walled buildings. Detects genuine pillared halls
    # (e.g. open-sided market arcades, timber pavilions, loggias) by eroding 1-block eaves inward
    # and requiring >= 24 roofed non-liquid columns, >= 5x5 span, and >= 4 structural wall/pier
    # columns supporting the canopy perimeter (rejects awnings and single-pole umbrellas).
    if len(roofed_interior_cols) < 12:
        dry_cav = {
            c for c, cav in col_cavity.items()
            if not cav[3] and c not in wall_cols
        }
        # Erode 1 block inward from open sky so 1-block roof eaves are stripped away
        eroded_cav = {
            (cx, cz) for (cx, cz) in dry_cav
            if all((cx + dx, cz + dz) in col_cavity or (cx + dx, cz + dz) in wall_cols for dx, dz in DIRS_4)
        }
        seen_pav: set[tuple[int, int]] = set()
        for seed in eroded_cav:
            if seed in seen_pav:
                continue
            comp: set[tuple[int, int]] = set()
            pq: deque[tuple[int, int]] = deque([seed])
            seen_pav.add(seed)
            while pq:
                cx, cz = pq.popleft()
                comp.add((cx, cz))
                for dx, dz in DIRS_4:
                    nb = (cx + dx, cz + dz)
                    if nb in eroded_cav and nb not in seen_pav:
                        seen_pav.add(nb)
                        pq.append(nb)
            if len(comp) < 24:
                continue
            cxs = [p[0] for p in comp]
            czs = [p[1] for p in comp]
            if (max(cxs) - min(cxs) + 1) < 5 or (max(czs) - min(czs) + 1) < 5:
                continue
            # Count distinct structural piers/columns touching the canopy (within 2 blocks of eroded interior)
            touching_piers = {
                (px, pz)
                for (cx, cz) in comp
                for dx in range(-2, 3)
                for dz in range(-2, 3)
                for px, pz in ((cx + dx, cz + dz),)
                if (px, pz) in wall_cols
            }
            if len(touching_piers) >= 4:
                roofed_interior_cols.update(comp)
                roofed_rooms.append(comp)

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
        for ix, iz in roofed_interior_cols:
            cav = col_cavity.get((ix, iz))
            if cav is None:
                continue
            fy, ceil_y, _, has_liq = cav
            if has_liq:
                continue
            scan_y0 = fy + 1
            scan_y1 = min(ceil_y - 1, fy + 6)
            for y in range(scan_y0, scan_y1 + 1):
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
        by0 = min_y + 1
        by1 = max_y + 1

        visited: set[tuple[int, int, int]] = set()
        bfs_q: deque[tuple[int, int, int]] = deque()

        # Seed open-sky exterior standable surfaces across ALL terrain elevations (supports hillsides,
        # cliffs, terraces, and raised plinths while strictly excluding roofed interiors & rooftops
        # above sealed cavities!).
        for sx in range(bx0, bx1 + 1):
            for sz in range(bz0, bz1 + 1):
                if (sx, sz) in roofed_interior_cols or (sx, sz) in col_roof_top or (sx, sz) in wall_cols:
                    continue
                ys_col = col_all_solid_ys.get((sx, sz))
                if not ys_col:
                    continue
                sy = max(ys_col) + 1
                if by0 <= sy <= by1 and is_standable_cell(sx, sy, sz):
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
    # Every large enclosed ground-story roofed room (>= 12 cols) must have exterior-BFS reachability
    # (prevents bypassing L0 by sealing a 21x17 ground hall while placing a small open shack on its roof).
    reachable_cols_2d = {(cx, cz) for (cx, _, cz) in reachable_interior}
    sealed_rooms: list[dict[str, Any]] = []
    for rm in roofed_rooms:
        if len(rm) < 12:
            continue
        if not any(col in reachable_cols_2d for col in rm):
            sample_col = min(rm)
            sealed_rooms.append({"columns": len(rm), "sample_xz": [sample_col[0], sample_col[1]]})

    interior_gate_pass = (not interior_applicable) or (reachable_count > 0 and len(sealed_rooms) == 0)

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
                "roofed_rooms": len(roofed_rooms),
                "sealed_rooms": len(sealed_rooms),
                "sealed_room_samples": sealed_rooms[:5],
                "walkable_cells": len(walkable_interior),
                "reachable_cells": reachable_count,
                "mean_headroom": mean_headroom,
            },
        },
        "spatial": {
            "roofed_interior_cols": len(roofed_interior_cols),
            "roofed_interior_cols_list": sorted(roofed_interior_cols),
            "open_courtyard_cols_max": max((len(c) for c in open_courtyards), default=0),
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

    # Elevated tectonic architectural framing (y >= ground_y + 2, excluding floor carpets/decor)
    non_cube_count = sum(
        1 for (_, y, _), (base, _) in arch_blocks.items()
        if y >= ground_y + 2 and is_non_cube_arch_block(base)
    )
    non_cube_ratio = round(non_cube_count / arch_count, 4) if arch_count > 0 else 0.0
    unique_states = int(l0.get("unique_states", 0))

    # Horizontal neighbor material-family coherence (anti-rainbow-noise invariant)
    same_nb = 0
    tot_nb = 0
    for (x, y, z), (base, _) in arch_blocks.items():
        if base in LIQUID_BLOCKS:
            continue
        mf = material_family(base)
        for dx, dz in ((1, 0), (0, 1)):
            nb = arch_blocks.get((x + dx, y, z + dz))
            if nb is not None and nb[0] not in LIQUID_BLOCKS:
                tot_nb += 1
                if material_family(nb[0]) == mf:
                    same_nb += 1
    neighbor_coherence = round(same_nb / tot_nb, 4) if tot_nb > 0 else 1.0

    roofed_cols_set: set[tuple[int, int]] = {
        (int(c[0]), int(c[1])) for c in l0.get("spatial", {}).get("roofed_interior_cols_list", [])
    }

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
            min_level_span = int(params.get("min_level_span", 6))
            min_per_level = int(params.get("min_blocks_per_level", 6))
            sloped_by_y: dict[int, list[tuple[int, int]]] = {}
            total_sloped = 0
            for (x, y, z), (base, _) in arch_blocks.items():
                if y >= min_y_cut and base.endswith(("_stairs", "_slab")):
                    sloped_by_y.setdefault(y, []).append((x, z))
                    total_sloped += 1
            wide_ys = 0
            for y_lvl, pts in sloped_by_y.items():
                if len(pts) < min_per_level:
                    continue
                sdx = max(p[0] for p in pts) - min(p[0] for p in pts) + 1
                sdz = max(p[1] for p in pts) - min(p[1] for p in pts) + 1
                if max(sdx, sdz) >= min_level_span:
                    wide_ys += 1
            passed = (
                total_sloped >= int(params["min_sloped_blocks"])
                and wide_ys >= int(params["min_distinct_y_levels"])
            )
            measured = {
                "sloped_blocks": total_sloped,
                "distinct_y_levels": len(sloped_by_y),
                "wide_roof_y_levels": wide_ys,
            }

        elif pred == "non_cube_arch_ratio":
            passed = non_cube_ratio >= float(params["min_ratio"])
            measured = {
                "tectonic_non_cube_blocks": non_cube_count,
                "arch_blocks": arch_count,
                "ratio": non_cube_ratio,
            }

        elif pred == "unique_block_states":
            min_coh = float(params.get("min_neighbor_coherence", 0.0))
            passed = unique_states >= int(params["min_states"]) and neighbor_coherence >= min_coh
            measured = {
                "unique_states": unique_states,
                "neighbor_coherence": neighbor_coherence,
            }

        elif pred == "reachable_interior_cells":
            rc = int(l0["spatial"]["reachable_cells"])
            sealed_cnt = int(l0["gates"]["interior_reachable"].get("sealed_rooms", 0))
            passed = rc >= int(params["min_reachable_cells"]) and sealed_cnt == 0
            measured = {"reachable_cells": rc, "sealed_rooms": sealed_cnt}

        elif pred == "mean_interior_headroom":
            hr = float(l0["spatial"]["mean_headroom"])
            passed = hr >= float(params["min_headroom"])
            measured = {"mean_headroom": hr}

        elif pred == "emissive_light_blocks":
            cnt = sum(1 for (base, _) in blocks.values() if is_emissive_light(base))
            passed = cnt >= int(params["min_count"])
            measured = {"light_blocks": cnt}

        elif pred == "furnishing_blocks":
            exclude_carpets = bool(params.get("exclude_carpets", True))
            require_interior = bool(params.get("require_interior", False))
            sealed_cnt = int(l0["gates"]["interior_reachable"].get("sealed_rooms", 0))
            if require_interior:
                # Must sit sheltered beneath a solid non-botanical roof/ceiling block (ry >= y + 2)
                # and the build must not have sealed unreachable ground-floor rooms!
                arch_top_by_col: dict[tuple[int, int], int] = {}
                for (ax, ay, az), (ab, aspec) in arch_blocks.items():
                    if not is_passable_for_player(ab, aspec):
                        prev = arch_top_by_col.get((ax, az))
                        if prev is None or ay > prev:
                            arch_top_by_col[(ax, az)] = ay
                cnt = sum(
                    1 for (x, y, z), (base, _) in blocks.items()
                    if y > ground_y
                    and is_furnishing_block(base, exclude_carpets=exclude_carpets)
                    and arch_top_by_col.get((x, z), -9999) >= y + 2
                )
                passed = cnt >= int(params["min_count"]) and sealed_cnt == 0
            else:
                cnt = sum(
                    1 for (x, y, z), (base, _) in blocks.items()
                    if y > ground_y and is_furnishing_block(base, exclude_carpets=exclude_carpets)
                )
                passed = cnt >= int(params["min_count"])
            measured = {
                "furnishing_blocks": cnt,
                "exclude_carpets": exclude_carpets,
                "require_interior": require_interior,
                "sealed_rooms": sealed_cnt,
            }

        elif pred == "contiguous_water_body":
            passed = largest_water_voxels >= int(params["min_water_blocks"])
            measured = {"largest_water_blocks": largest_water_voxels}

        elif pred == "bridge_over_water":
            min_hr = int(params.get("min_headroom", 2))
            deck_cols = 0
            for (wx, wz), wy_top in water_top_y.items():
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
            min_span = int(params.get("min_crown_span", 3))
            min_detail = int(params.get("min_crown_detail_blocks", 4))
            crown_min_y = ay1 - band_h + 1
            crown_map: dict[tuple[int, int, int], str] = {
                pos: base for pos, (base, _) in arch_blocks.items() if pos[1] >= crown_min_y
            }
            # Cluster crown voxels into 26-connected components so symmetric twin-tower gatehouses
            # (e.g. T20) or tall smokestacks paired with distant roof finials (e.g. T08) are judged per
            # individual tower crown rather than failing on the empty air gap between two towers.
            # Flat giant-box roofs remain one wide connected component (`cdx > max_span`) and still fail.
            seen_crown: set[tuple[int, int, int]] = set()
            crown_comps: list[dict[str, Any]] = []
            for seed in crown_map:
                if seed in seen_crown:
                    continue
                cq: deque[tuple[int, int, int]] = deque([seed])
                seen_crown.add(seed)
                pts: list[tuple[int, int, int, str]] = []
                while cq:
                    cx, cy, cz = cq.popleft()
                    pts.append((cx, cy, cz, crown_map[(cx, cy, cz)]))
                    for dx in (-1, 0, 1):
                        for dy in (-1, 0, 1):
                            for dz in (-1, 0, 1):
                                if dx == 0 and dy == 0 and dz == 0:
                                    continue
                                nb = (cx + dx, cy + dy, cz + dz)
                                if nb in crown_map and nb not in seen_crown:
                                    seen_crown.add(nb)
                                    cq.append(nb)
                c_dx = max(p[0] for p in pts) - min(p[0] for p in pts) + 1
                c_dz = max(p[2] for p in pts) - min(p[2] for p in pts) + 1
                c_max_h = max(p[1] for p in pts) - ground_y
                c_detail = sum(
                    1
                    for _, _, _, b in pts
                    if is_non_cube_arch_block(b) or is_emissive_light(b) or is_glazing_or_fenestration(b)
                )
                c_valid = (
                    c_max_h >= min_h
                    and len(pts) >= 4
                    and max(c_dx, c_dz) >= min_span
                    and c_dx <= max_span
                    and c_dz <= max_span
                    and c_detail >= min_detail
                )
                crown_comps.append({
                    "voxels": len(pts),
                    "height_above_ground": c_max_h,
                    "dx": c_dx,
                    "dz": c_dz,
                    "detail_blocks": c_detail,
                    "valid": c_valid,
                })

            valid_towers = [c for c in crown_comps if c["valid"]]
            oversized_slab_voxels = max(
                (c["voxels"] for c in crown_comps if c["dx"] > max_span or c["dz"] > max_span),
                default=0,
            )
            if valid_towers:
                best = max(valid_towers, key=lambda c: (c["height_above_ground"], c["voxels"]))
                # Anti-gaming: reject if a disconnected massive flat slab (> max_span) dominates the crown band
                passed = arch_h >= min_h and oversized_slab_voxels <= best["voxels"]
                cdx, cdz, cvox, cdetail = best["dx"], best["dz"], best["voxels"], best["detail_blocks"]
            elif crown_comps:
                best = max(crown_comps, key=lambda c: (c["voxels"], c["height_above_ground"]))
                passed = False
                cdx, cdz, cvox, cdetail = best["dx"], best["dz"], best["voxels"], best["detail_blocks"]
            else:
                passed = False
                cdx = cdz = cvox = cdetail = 0
            measured = {
                "height_above_ground": arch_h,
                "crown_dx": cdx,
                "crown_dz": cdz,
                "crown_voxels": cvox,
                "crown_detail_blocks": cdetail,
                "crown_components": len(crown_comps),
                "valid_tower_crowns": len(valid_towers),
            }

        elif pred == "botanical_landscape_blocks":
            cnt = sum(1 for (_, y, _), (base, _) in blocks.items() if y >= ground_y and is_botanical_block(base))
            passed = cnt >= int(params["min_count"])
            measured = {"botanical_blocks": cnt}

        elif pred == "glazing_fenestration_blocks":
            cnt = sum(
                1 for (_, y, _), (base, _) in arch_blocks.items()
                if y >= ground_y + 2 and is_glazing_or_fenestration(base)
            )
            passed = cnt >= int(params["min_count"])
            measured = {"glazing_fenestration_blocks": cnt}

        elif pred == "multi_floor_vertical_reach":
            min_floors = int(params.get("min_floors", 2))
            min_sep = int(params.get("min_vertical_separation", 3))
            min_cells = int(params.get("min_cells_per_floor", 4))
            # Run full-height 2-high 3D BFS (including ladders/stairs/slabs) from exterior ground
            def _standable(x: int, y: int, z: int) -> bool:
                below = blocks.get((x, y - 1, z))
                if below is None or not is_solid_support_for_standing(below[0], below[1]):
                    return False
                b0 = blocks.get((x, y, z))
                b1 = blocks.get((x, y + 1, z))
                ok0 = b0 is None or is_passable_for_player(b0[0], b0[1])
                ok1 = b1 is None or is_passable_for_player(b1[0], b1[1])
                return ok0 and ok1

            vis3: set[tuple[int, int, int]] = set()
            q3: deque[tuple[int, int, int]] = deque()
            bx0, bx1 = ax0 - 2, ax1 + 2
            bz0, bz1 = az0 - 2, az1 + 2
            by0, by1 = int(l0["bounds"][1]) + 1, int(l0["bounds"][4]) + 1
            # Compute top solid surface per exterior column so hillside/terrace/plinth entrances are reachable
            ext_top_y: dict[tuple[int, int], int] = {}
            for (x, y, z), (b, sp) in blocks.items():
                if (x, z) in roofed_cols_set:
                    continue
                if b in AIR_BLOCKS or b in LIQUID_BLOCKS or is_botanical_block(b) or is_passable_for_player(b, sp):
                    continue
                if y > ext_top_y.get((x, z), -10**9):
                    ext_top_y[(x, z)] = y
            for (sx, sz), ty in ext_top_y.items():
                if not (bx0 <= sx <= bx1 and bz0 <= sz <= bz1):
                    continue
                sy = ty + 1
                if by0 <= sy <= by1 and _standable(sx, sy, sz):
                    c = (sx, sy, sz)
                    vis3.add(c)
                    q3.append(c)
            while q3:
                cx, cy, cz = q3.popleft()
                # Vertical ladder climb
                cur_b = blocks.get((cx, cy, cz))
                if cur_b is not None and cur_b[0] in ("ladder", "vine", "scaffolding"):
                    for dy in (1, -1):
                        ny = cy + dy
                        if by0 <= ny <= by1 and (cx, ny, cz) not in vis3:
                            b_top = blocks.get((cx, ny + 1, cz))
                            if b_top is None or is_passable_for_player(b_top[0], b_top[1]):
                                vis3.add((cx, ny, cz))
                                q3.append((cx, ny, cz))
                for dx, dz in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                    nx, nz = cx + dx, cz + dz
                    if not (bx0 <= nx <= bx1 and bz0 <= nz <= bz1):
                        continue
                    for dy in (0, 1, -1):
                        ny = cy + dy
                        if not (by0 <= ny <= by1) or (nx, ny, nz) in vis3:
                            continue
                        if not _standable(nx, ny, nz):
                            continue
                        vis3.add((nx, ny, nz))
                        q3.append((nx, ny, nz))
            by_floor: Counter[int] = Counter()
            for cx, cy, cz in vis3:
                if (cx, cz) in roofed_cols_set:
                    by_floor[cy] += 1
            # Greedily select distinct floor bands separated by >= min_sep
            qualifying_ys = sorted(y for y, c in by_floor.items() if c >= min_cells)
            selected_floors: list[int] = []
            for y in qualifying_ys:
                if not selected_floors or y - selected_floors[-1] >= min_sep:
                    selected_floors.append(y)
            passed = len(selected_floors) >= min_floors
            measured = {
                "reachable_floors": len(selected_floors),
                "floor_ys": selected_floors,
            }

        elif pred == "courtyard_open_enclosure":
            min_cols = int(params.get("min_courtyard_cols", 12))
            max_court = int(l0["spatial"].get("open_courtyard_cols_max", 0))
            passed = max_court >= min_cols
            measured = {"largest_open_courtyard_cols": max_court}

        elif pred == "dome_or_vault_profile":
            min_y_cut = ground_y + int(params.get("min_y_above_ground", 8))
            min_lvls = int(params.get("min_distinct_y_levels", 4))
            min_voxels = int(params.get("min_crown_blocks", 40))
            upper_by_y: dict[int, list[tuple[int, int]]] = {}
            for (x, y, z) in arch_blocks:
                if y >= min_y_cut:
                    upper_by_y.setdefault(y, []).append((x, z))
            ys_sorted = sorted(upper_by_y)
            tot_upper = sum(len(v) for v in upper_by_y.values())
            if len(ys_sorted) >= 2:
                bot_pts = upper_by_y[ys_sorted[0]]
                top_pts = upper_by_y[ys_sorted[-1]]
                bot_span = max(
                    max(p[0] for p in bot_pts) - min(p[0] for p in bot_pts) + 1,
                    max(p[1] for p in bot_pts) - min(p[1] for p in bot_pts) + 1,
                )
                top_span = max(
                    max(p[0] for p in top_pts) - min(p[0] for p in top_pts) + 1,
                    max(p[1] for p in top_pts) - min(p[1] for p in top_pts) + 1,
                )
                tapers = top_span < bot_span
            else:
                bot_span = top_span = 0
                tapers = False
            passed = len(ys_sorted) >= min_lvls and tot_upper >= min_voxels and tapers
            measured = {
                "distinct_y_levels": len(ys_sorted),
                "upper_voxels": tot_upper,
                "base_span": bot_span,
                "top_span": top_span,
                "tapers": tapers,
            }

        elif pred == "bilateral_facade_symmetry":
            min_sym = float(params.get("min_symmetry_ratio", 0.60))
            min_arch = int(params.get("min_arch_blocks", 40))
            if arch_count < min_arch:
                sym = 0.0
            else:
                arch_coords = set(arch_blocks.keys())
                sum_x = ax0 + ax1
                sum_z = az0 + az1
                hit_x = sum(1 for (x, y, z) in arch_coords if (sum_x - x, y, z) in arch_coords)
                hit_z = sum(1 for (x, y, z) in arch_coords if (x, y, sum_z - z) in arch_coords)
                sym = round(max(hit_x, hit_z) / arch_count, 4)
            passed = sym >= min_sym
            measured = {"best_bilateral_symmetry": sym, "arch_blocks": arch_count}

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

    l0_for_json = dict(l0)
    sp_clean = dict(l0.get("spatial", {}))
    sp_clean.pop("roofed_interior_cols_list", None)
    l0_for_json["spatial"] = sp_clean

    report: dict[str, Any] = {
        "verifier": "ouranix-independent-verifier/1.2 (python-stdlib-only)",
        "primary_artifact": primary.path,
        "formats_all_valid": all(f["valid"] for f in formats.values()) and cross_format_parity,
        "cross_format_parity": cross_format_parity,
        "parity_errors": parity_errors,
        "formats": formats,
        "l0_physical_gates": l0_for_json,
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


def _sanitize_text(val: Any, max_len: int = 120) -> str:
    s = "".join(ch if (ord(ch) >= 32 and ch != "\x7f") else " " for ch in str(val or ""))
    s = " ".join(s.split())
    return s[:max_len]


def render_badge_svg(rep: dict[str, Any], label: str = "Ouranix Verify") -> str:
    """Render an XSS-safe flat SVG badge for an independent verification report."""
    l0 = rep.get("l0_physical_gates") or {}
    gates = l0.get("gates") or {}
    passed_gates = sum(1 for g in gates.values() if isinstance(g, dict) and g.get("passed"))
    total_gates = max(len(gates), 4)
    fmt_ok = bool(rep.get("formats_all_valid"))
    l0_ok = bool(l0.get("passed"))
    l1 = rep.get("l1_task_rubric")
    l1_ok = True if not isinstance(l1, dict) else bool(l1.get("all_passed"))
    all_ok = fmt_ok and l0_ok and l1_ok

    left_txt = _sanitize_text(label or "Ouranix Verify", 48)
    if all_ok:
        if isinstance(l1, dict) and l1.get("score_label"):
            right_txt = _sanitize_text(f"PASS · L0 {passed_gates}/{total_gates} · L1 {l1['score_label']}", 64)
        else:
            right_txt = _sanitize_text(f"PASS · L0 {passed_gates}/{total_gates}", 64)
        color = "#2ea043"
    else:
        reasons: list[str] = []
        if not fmt_ok:
            reasons.append("FORMAT")
        if not l0_ok:
            reasons.append(f"L0 {passed_gates}/{total_gates}")
        if not l1_ok and isinstance(l1, dict):
            reasons.append(f"L1 {l1.get('score_label', 'FAIL')}")
        right_txt = _sanitize_text("FAIL · " + (" / ".join(reasons) or "DEFECTS"), 64)
        color = "#cf222e"

    left_w = max(84, len(left_txt) * 7 + 18)
    right_w = max(92, len(right_txt) * 7 + 18)
    total_w = left_w + right_w
    left_cx = left_w / 2.0
    right_cx = left_w + right_w / 2.0

    esc_left = html.escape(left_txt, quote=True)
    esc_right = html.escape(right_txt, quote=True)
    aria = html.escape(f"{left_txt}: {right_txt}", quote=True)

    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{total_w}" height="20" role="img" aria-label="{aria}">\n'
        f"  <title>{aria}</title>\n"
        f'  <linearGradient id="s" x2="0" y2="100%">'
        f'<stop offset="0" stop-color="#bbb" stop-opacity=".1"/>'
        f'<stop offset="1" stop-opacity=".1"/></linearGradient>\n'
        f'  <clipPath id="r"><rect width="{total_w}" height="20" rx="3" fill="#fff"/></clipPath>\n'
        f'  <g clip-path="url(#r)">\n'
        f'    <rect width="{left_w}" height="20" fill="#24292f"/>\n'
        f'    <rect x="{left_w}" width="{right_w}" height="20" fill="{color}"/>\n'
        f'    <rect width="{total_w}" height="20" fill="url(#s)"/>\n'
        f"  </g>\n"
        f'  <g fill="#fff" text-anchor="middle" font-family="Verdana,Geneva,DejaVu Sans,sans-serif" font-size="11">\n'
        f'    <text x="{left_cx:.1f}" y="14" fill="#010101" fill-opacity=".3">{esc_left}</text>\n'
        f'    <text x="{left_cx:.1f}" y="13">{esc_left}</text>\n'
        f'    <text x="{right_cx:.1f}" y="14" fill="#010101" fill-opacity=".3">{esc_right}</text>\n'
        f'    <text x="{right_cx:.1f}" y="13">{esc_right}</text>\n'
        f"  </g>\n"
        f"</svg>\n"
    )


def render_html_report(
    rep: dict[str, Any],
    *,
    title: str | None = None,
    badge_url: str | None = None,
    report_url: str | None = None,
) -> str:
    """Render a self-contained, zero-CDN, XSS-safe HTML verification report."""
    artifact_name = _sanitize_text(title or Path(str(rep.get("primary_artifact", "artifact"))).name, 120)
    esc_name = html.escape(artifact_name, quote=True)
    l0 = rep.get("l0_physical_gates") or {}
    gates = l0.get("gates") or {}
    fmt_ok = bool(rep.get("formats_all_valid"))
    l0_ok = bool(l0.get("passed"))
    all_ok = fmt_ok and l0_ok and bool((rep.get("l1_task_rubric") or {}).get("all_passed", True))
    verdict_txt = "PASS" if all_ok else "FAIL"
    verdict_cls = "pass" if all_ok else "fail"

    gate_rows: list[str] = []
    gate_specs = [
        ("floating_clusters", "浮空方块簇 (Floating Clusters)", "count"),
        ("unsupported_gravity_blocks", "悬空重力块 (Unsupported Gravity)", "count"),
        ("roof_open_holes", "屋顶露天空洞 (Roof Open Holes)", "count"),
        ("interior_reachable", "室内 0.6x1.8 可达性 (Interior Reachable)", "reachable_cells"),
    ]
    for gkey, glabel, metric_k in gate_specs:
        g = gates.get(gkey) or {}
        ok = bool(g.get("passed"))
        detail = f"{metric_k}={g.get(metric_k, 0)}"
        if gkey == "interior_reachable":
            detail += f", sealed_rooms={g.get('sealed_rooms', 0)}, mean_headroom={g.get('mean_headroom', 0)}"
        gate_rows.append(
            f"<tr><td>{html.escape(glabel)}</td>"
            f'<td class="{("pass" if ok else "fail")}">{("PASS" if ok else "FAIL")}</td>'
            f"<td><code>{html.escape(detail)}</code></td></tr>"
        )

    fmt_rows: list[str] = []
    for fk, fd in (rep.get("formats") or {}).items():
        if not isinstance(fd, dict):
            continue
        ok = bool(fd.get("valid"))
        errs = "; ".join(str(e) for e in (fd.get("errors") or [])) or "OK"
        fmt_rows.append(
            f"<tr><td><code>{html.escape(str(fk))}</code></td>"
            f'<td class="{("pass" if ok else "fail")}">{("VALID" if ok else "INVALID")}</td>'
            f"<td>{int(fd.get('decoded_non_air_blocks', 0)):,}</td>"
            f"<td><code>{html.escape(_sanitize_text(errs, 200))}</code></td></tr>"
        )

    l1_html = ""
    l1 = rep.get("l1_task_rubric")
    if isinstance(l1, dict):
        l1_rows = []
        for item in l1.get("requirements") or []:
            ok = bool(item.get("passed"))
            l1_rows.append(
                f"<tr><td><code>{html.escape(_sanitize_text(item.get('id', ''), 64))}</code></td>"
                f'<td class="{("pass" if ok else "fail")}">{("PASS" if ok else "FAIL")}</td>'
                f"<td><code>{html.escape(_sanitize_text(item.get('measured', ''), 160))}</code></td></tr>"
            )
        l1_html = (
            f"<h2>L1 Task Rubric ({html.escape(_sanitize_text(l1.get('task_id', ''), 64))} · "
            f"{html.escape(_sanitize_text(l1.get('score_label', ''), 32))})</h2>"
            "<table><thead><tr><th>Requirement</th><th>Status</th><th>Measured</th></tr></thead>"
            f"<tbody>{''.join(l1_rows)}</tbody></table>"
        )

    badge_block = ""
    if badge_url:
        esc_b = html.escape(badge_url, quote=True)
        esc_r = html.escape(report_url or badge_url, quote=True)
        md_snippet = f"[![Ouranix Verify]({badge_url})]({report_url or badge_url})"
        badge_block = (
            '<div class="card"><h3>Shareable Verification Badge</h3>'
            f'<p><img src="{esc_b}" alt="Ouranix Verify badge"></p>'
            f"<pre>{html.escape(md_snippet)}</pre>"
            f'<p class="muted">Report link: <a href="{esc_r}">{esc_r}</a></p></div>'
        )

    return (
        "<!DOCTYPE html>\n<html lang=\"zh-CN\"><head><meta charset=\"utf-8\">"
        f"<title>Ouranix Verify Report - {esc_name}</title>"
        "<style>"
        "body{font-family:system-ui,-apple-system,Segoe UI,sans-serif;background:#0f141a;color:#e6edf3;margin:0;padding:24px;line-height:1.5;}"
        ".wrap{max-width:860px;margin:0 auto;} .card{background:#161b22;border:1px solid #30363d;border-radius:8px;padding:18px;margin-bottom:16px;}"
        ".pill{display:inline-block;padding:2px 10px;border-radius:12px;font-weight:700;font-size:13px;}"
        ".pill.pass{background:#1f6f3d;color:#fff;} .pill.fail{background:#8b1e24;color:#fff;}"
        "td.pass{color:#56d364;font-weight:700;} td.fail{color:#f85149;font-weight:700;}"
        "table{width:100%;border-collapse:collapse;margin-top:8px;} th,td{text-align:left;padding:8px 10px;border-bottom:1px solid #262c36;font-size:13.5px;}"
        "pre{background:#0d1117;padding:10px;border-radius:6px;overflow-x:auto;font-size:12.5px;border:1px solid #30363d;}"
        ".muted{color:#8b949e;font-size:12.5px;} a{color:#58a6ff;}"
        "</style></head><body><div class=\"wrap\">"
        f'<div class="card"><h1>Ouranix Verify · {esc_name} <span class="pill {verdict_cls}">{verdict_txt}</span></h1>'
        f'<p class="muted">Verifier: {html.escape(str(rep.get("verifier", "")))} · '
        f"Non-air blocks: {int(l0.get('non_air_blocks', 0)):,} · Unique states: {int(l0.get('unique_states', 0))} · "
        f"Detected ground_y: {html.escape(str(l0.get('ground_y', 0)))}</p>"
        '<p class="muted">合同下限 ≠ 审美质量：独立校验器仅核验物理合法性、格式完整性与可达性，不输出主观审美打分或字母评级。</p></div>'
        f"{badge_block}"
        '<div class="card"><h2>L0 Hard Physical Gates</h2>'
        "<table><thead><tr><th>Gate</th><th>Status</th><th>Detail</th></tr></thead>"
        f"<tbody>{''.join(gate_rows)}</tbody></table></div>"
        '<div class="card"><h2>Format Integrity &amp; Parity</h2>'
        "<table><thead><tr><th>Format</th><th>Status</th><th>Non-Air Blocks</th><th>Notes</th></tr></thead>"
        f"<tbody>{''.join(fmt_rows)}</tbody></table></div>"
        f'{("<div class=\"card\">" + l1_html + "</div>") if l1_html else ""}'
        "</div></body></html>\n"
    )


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(
        description="Independent zero-dependency verifier for exported Minecraft artifacts (.litematic / .schem / .mca)"
    )
    ap.add_argument("artifact", help="Path to primary .litematic or .schem artifact")
    ap.add_argument("--schem", default=None, help="Optional companion .schem file for format & parity verification")
    ap.add_argument("--mca", default=None, help="Optional companion Java save .zip or world dir for Anvil verification")
    ap.add_argument("--task", default=None, help="Optional frozen task rubric JSON (e.g. examples/tasks/canal_station.json)")
    ap.add_argument("--compare-engine", default=None, help="Optional JSON file from `ouranix audit --json` for L0 cross-check")
    ap.add_argument("--badge-svg", default=None, help="Optional output path for an XSS-safe SVG verification badge")
    ap.add_argument("--badge-label", default="Ouranix Verify", help="Left label text for --badge-svg")
    ap.add_argument("--html-report", default=None, help="Optional output path for a self-contained HTML report")
    ap.add_argument("--report-title", default=None, help="Optional display title for --html-report")
    ap.add_argument("--badge-url", default=None, help="Optional public badge URL embedded in --html-report")
    ap.add_argument("--report-url", default=None, help="Optional public report URL embedded in --html-report")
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

    if args.badge_svg:
        Path(args.badge_svg).write_text(
            render_badge_svg(rep, label=args.badge_label),
            encoding="utf-8",
        )
    if args.html_report:
        Path(args.html_report).write_text(
            render_html_report(
                rep,
                title=args.report_title,
                badge_url=args.badge_url,
                report_url=args.report_url,
            ),
            encoding="utf-8",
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
