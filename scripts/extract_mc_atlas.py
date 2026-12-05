"""
Extract official Minecraft Java 1.21.11 16x16 block textures from local minecraft-client.jar
into a crisp power-of-2 texture atlas (`assets/atlas.png`) + `assets/atlas_meta.json`
for BOTH the Rust real-time raycast camera AND Ouranix Studio WebGL2 real-texture viewport!
"""

from __future__ import annotations

import argparse
import io
import json
import math
import os
import shutil
import zipfile
from typing import Dict, List, Optional, Tuple
import numpy as np
from PIL import Image

OURANIX_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ASSETS_DIR = os.path.join(OURANIX_ROOT, "assets")
DEFAULT_MC_JAR = os.environ.get(
    "OURANIX_MC_JAR",
    os.path.join(os.path.expanduser("~"), ".gradle", "caches", "fabric-loom", "1.21.11", "minecraft-client.jar"),
)
DEFAULT_OVERWORLD_TMPL = os.environ.get("OURANIX_OVERWORLD_TMPL", "")


# Explicit top/side/bottom texture mapping + biome tint + transparency for rich MC 1.21.11 craft
# Format: block_name -> (top_tex, side_tex, bottom_tex, tint_rgb_or_None, transparent, emissive)
SPECIAL_BLOCKS: Dict[str, Tuple[str, str, str, Optional[Tuple[int, int, int]], bool, bool]] = {
    "grass_block": ("grass_block_top", "grass_block_side", "dirt", (124, 189, 107), False, False),
    "podzol": ("podzol_top", "podzol_side", "dirt", None, False, False),
    "mycelium": ("mycelium_top", "mycelium_side", "dirt", None, False, False),
    "sandstone": ("sandstone_top", "sandstone", "sandstone_bottom", None, False, False),
    "smooth_sandstone": ("sandstone_top", "sandstone_top", "sandstone_top", None, False, False),
    "cut_sandstone": ("sandstone_top", "cut_sandstone", "sandstone_top", None, False, False),
    "chiseled_sandstone": ("sandstone_top", "chiseled_sandstone", "sandstone_top", None, False, False),
    "red_sandstone": ("red_sandstone_top", "red_sandstone", "red_sandstone_bottom", None, False, False),
    "smooth_red_sandstone": ("red_sandstone_top", "red_sandstone_top", "red_sandstone_top", None, False, False),
    "quartz_block": ("quartz_block_top", "quartz_block_side", "quartz_block_bottom", None, False, False),
    "smooth_quartz": ("quartz_block_bottom", "quartz_block_bottom", "quartz_block_bottom", None, False, False),
    "quartz_pillar": ("quartz_pillar_top", "quartz_pillar", "quartz_pillar_top", None, False, False),
    "chiseled_quartz_block": ("chiseled_quartz_block_top", "chiseled_quartz_block", "chiseled_quartz_block_top", None, False, False),
    "quartz_bricks": ("quartz_bricks", "quartz_bricks", "quartz_bricks", None, False, False),
    "oak_log": ("oak_log_top", "oak_log", "oak_log_top", None, False, False),
    "spruce_log": ("spruce_log_top", "spruce_log", "spruce_log_top", None, False, False),
    "birch_log": ("birch_log_top", "birch_log", "birch_log_top", None, False, False),
    "dark_oak_log": ("dark_oak_log_top", "dark_oak_log", "dark_oak_log_top", None, False, False),
    "cherry_log": ("cherry_log_top", "cherry_log", "cherry_log_top", None, False, False),
    "jungle_log": ("jungle_log_top", "jungle_log", "jungle_log_top", None, False, False),
    "acacia_log": ("acacia_log_top", "acacia_log", "acacia_log_top", None, False, False),
    "mangrove_log": ("mangrove_log_top", "mangrove_log", "mangrove_log_top", None, False, False),
    "pale_oak_log": ("pale_oak_log_top", "pale_oak_log", "pale_oak_log_top", None, False, False),
    "stripped_oak_log": ("stripped_oak_log_top", "stripped_oak_log", "stripped_oak_log_top", None, False, False),
    "stripped_spruce_log": ("stripped_spruce_log_top", "stripped_spruce_log", "stripped_spruce_log_top", None, False, False),
    "stripped_dark_oak_log": ("stripped_dark_oak_log_top", "stripped_dark_oak_log", "stripped_dark_oak_log_top", None, False, False),
    "stripped_birch_log": ("stripped_birch_log_top", "stripped_birch_log", "stripped_birch_log_top", None, False, False),
    "stripped_cherry_log": ("stripped_cherry_log_top", "stripped_cherry_log", "stripped_cherry_log_top", None, False, False),
    "stripped_jungle_log": ("stripped_jungle_log_top", "stripped_jungle_log", "stripped_jungle_log_top", None, False, False),
    "stripped_acacia_log": ("stripped_acacia_log_top", "stripped_acacia_log", "stripped_acacia_log_top", None, False, False),
    "stripped_mangrove_log": ("stripped_mangrove_log_top", "stripped_mangrove_log", "stripped_mangrove_log_top", None, False, False),
    "stripped_pale_oak_log": ("stripped_pale_oak_log_top", "stripped_pale_oak_log", "stripped_pale_oak_log_top", None, False, False),
    # Real MC 1.21.11 6-sided bark wood & stripped wood blocks (all faces use log bark texture!)
    "oak_wood": ("oak_log", "oak_log", "oak_log", None, False, False),
    "spruce_wood": ("spruce_log", "spruce_log", "spruce_log", None, False, False),
    "birch_wood": ("birch_log", "birch_log", "birch_log", None, False, False),
    "dark_oak_wood": ("dark_oak_log", "dark_oak_log", "dark_oak_log", None, False, False),
    "cherry_wood": ("cherry_log", "cherry_log", "cherry_log", None, False, False),
    "jungle_wood": ("jungle_log", "jungle_log", "jungle_log", None, False, False),
    "acacia_wood": ("acacia_log", "acacia_log", "acacia_log", None, False, False),
    "mangrove_wood": ("mangrove_log", "mangrove_log", "mangrove_log", None, False, False),
    "pale_oak_wood": ("pale_oak_log", "pale_oak_log", "pale_oak_log", None, False, False),
    "stripped_oak_wood": ("stripped_oak_log", "stripped_oak_log", "stripped_oak_log", None, False, False),
    "stripped_spruce_wood": ("stripped_spruce_log", "stripped_spruce_log", "stripped_spruce_log", None, False, False),
    "stripped_birch_wood": ("stripped_birch_log", "stripped_birch_log", "stripped_birch_log", None, False, False),
    "stripped_dark_oak_wood": ("stripped_dark_oak_log", "stripped_dark_oak_log", "stripped_dark_oak_log", None, False, False),
    "stripped_cherry_wood": ("stripped_cherry_log", "stripped_cherry_log", "stripped_cherry_log", None, False, False),
    "stripped_jungle_wood": ("stripped_jungle_log", "stripped_jungle_log", "stripped_jungle_log", None, False, False),
    "stripped_acacia_wood": ("stripped_acacia_log", "stripped_acacia_log", "stripped_acacia_log", None, False, False),
    "stripped_mangrove_wood": ("stripped_mangrove_log", "stripped_mangrove_log", "stripped_mangrove_log", None, False, False),
    "stripped_pale_oak_wood": ("stripped_pale_oak_log", "stripped_pale_oak_log", "stripped_pale_oak_log", None, False, False),
    "crimson_hyphae": ("crimson_stem", "crimson_stem", "crimson_stem", None, False, False),
    "warped_hyphae": ("warped_stem", "warped_stem", "warped_stem", None, False, False),
    "stripped_crimson_hyphae": ("stripped_crimson_stem", "stripped_crimson_stem", "stripped_crimson_stem", None, False, False),
    "stripped_warped_hyphae": ("stripped_warped_stem", "stripped_warped_stem", "stripped_warped_stem", None, False, False),
    "warped_stem": ("warped_stem_top", "warped_stem", "warped_stem_top", None, False, False),
    "crimson_stem": ("crimson_stem_top", "crimson_stem", "crimson_stem_top", None, False, False),
    "deepslate": ("deepslate_top", "deepslate", "deepslate_top", None, False, False),
    "basalt": ("basalt_top", "basalt_side", "basalt_top", None, False, False),
    "polished_basalt": ("polished_basalt_top", "polished_basalt_side", "polished_basalt_top", None, False, False),
    "bone_block": ("bone_block_top", "bone_block_side", "bone_block_top", None, False, False),
    "hay_block": ("hay_block_top", "hay_block_side", "hay_block_top", None, False, False),
    "bookshelf": ("oak_planks", "bookshelf", "oak_planks", None, False, False),
    "oak_leaves": ("oak_leaves", "oak_leaves", "oak_leaves", (98, 168, 72), False, False),
    "spruce_leaves": ("spruce_leaves", "spruce_leaves", "spruce_leaves", (86, 136, 86), False, False),
    "birch_leaves": ("birch_leaves", "birch_leaves", "birch_leaves", (128, 167, 85), False, False),
    "dark_oak_leaves": ("dark_oak_leaves", "dark_oak_leaves", "dark_oak_leaves", (82, 140, 62), False, False),
    "jungle_leaves": ("jungle_leaves", "jungle_leaves", "jungle_leaves", (84, 178, 56), False, False),
    "acacia_leaves": ("acacia_leaves", "acacia_leaves", "acacia_leaves", (124, 166, 68), False, False),
    "cherry_leaves": ("cherry_leaves", "cherry_leaves", "cherry_leaves", None, False, False),
    "azalea_leaves": ("azalea_leaves", "azalea_leaves", "azalea_leaves", None, False, False),
    "flowering_azalea_leaves": ("flowering_azalea_leaves", "flowering_azalea_leaves", "flowering_azalea_leaves", None, False, False),
    "pale_oak_leaves": ("pale_oak_leaves", "pale_oak_leaves", "pale_oak_leaves", None, False, False),
    "water": ("water_still", "water_still", "water_still", (56, 134, 218), True, False),
    "lava": ("lava_still", "lava_still", "lava_still", None, False, True),
    "snow_block": ("snow", "snow", "snow", None, False, False),
    "smooth_stone": ("smooth_stone", "smooth_stone", "smooth_stone", None, False, False),
    "smooth_stone_slab": ("smooth_stone", "smooth_stone_slab_side", "smooth_stone", None, False, False),
    "ochre_froglight": ("ochre_froglight_top", "ochre_froglight_side", "ochre_froglight_top", None, False, True),
    "verdant_froglight": ("verdant_froglight_top", "verdant_froglight_side", "verdant_froglight_top", None, False, True),
    "pearlescent_froglight": ("pearlescent_froglight_top", "pearlescent_froglight_side", "pearlescent_froglight_top", None, False, True),
    "sea_lantern": ("sea_lantern", "sea_lantern", "sea_lantern", None, False, True),
    "glowstone": ("glowstone", "glowstone", "glowstone", None, False, True),
    "shroomlight": ("shroomlight", "shroomlight", "shroomlight", None, False, True),
    "lantern": ("lantern", "lantern", "lantern", None, True, True),
    "soul_lantern": ("soul_lantern", "soul_lantern", "soul_lantern", None, True, True),
    "magma_block": ("magma", "magma", "magma", None, False, True),
    "copper_bulb": ("copper_bulb_lit", "copper_bulb_lit", "copper_bulb_lit", None, False, True),
    "glass": ("glass", "glass", "glass", None, True, False),
    "ice": ("ice", "ice", "ice", None, True, False),
    "iron_bars": ("iron_bars", "iron_bars", "iron_bars", None, True, False),
}

# Suffixes that inherit base block texture cleanly (stairs/slabs/walls/fences)
INHERIT_SUFFIXES = [
    ("_stairs", ["", "s", "_planks", "_block"]),
    ("_slab", ["", "s", "_planks", "_block"]),
    ("_wall", ["", "s", "_block"]),
    ("_fence", ["_planks", "", "_bricks"]),
    ("_fence_gate", ["_planks", ""]),
]


def _load_tex_16(zf: zipfile.ZipFile, tex_name: str, avail: Dict[str, str]) -> Optional[Image.Image]:
    path = avail.get(tex_name)
    if not path:
        return None
    raw = zf.read(path)
    im = Image.open(io.BytesIO(raw)).convert("RGBA")
    # Animated strips (water_still, sea_lantern, magma) are 16xN -> crop top 16x16 frame
    if im.height > im.width:
        im = im.crop((0, 0, im.width, im.width))
    if im.size != (16, 16):
        im = im.resize((16, 16), Image.Resampling.NEAREST)
    return im


def _tint_tile(im: Image.Image, tint: Optional[Tuple[int, int, int]], is_grass_side: bool = False) -> Image.Image:
    if tint is None:
        return im
    arr = np.array(im, dtype=np.float32)
    r, g, b = tint
    if is_grass_side:
        # Leave grass_block_side brown dirt bottom untinted, only tint top 4 rows gently
        arr[:4, :, 0] = np.clip(arr[:4, :, 0] * (r / 255.0) * 1.15, 0, 255)
        arr[:4, :, 1] = np.clip(arr[:4, :, 1] * (g / 255.0) * 1.15, 0, 255)
        arr[:4, :, 2] = np.clip(arr[:4, :, 2] * (b / 255.0) * 1.15, 0, 255)
    else:
        arr[:, :, 0] = np.clip(arr[:, :, 0] * (r / 255.0), 0, 255)
        arr[:, :, 1] = np.clip(arr[:, :, 1] * (g / 255.0), 0, 255)
        arr[:, :, 2] = np.clip(arr[:, :, 2] * (b / 255.0), 0, 255)
    return Image.fromarray(arr.astype(np.uint8), "RGBA")


def main() -> None:
    parser = argparse.ArgumentParser(description="Extract official Minecraft Java 1.21.11 16x16 texture atlas for Ouranix")
    parser.add_argument("--mc-jar", default=DEFAULT_MC_JAR, help="Path to official MC 1.21.11 client .jar (or set OURANIX_MC_JAR)")
    parser.add_argument("--overworld-tmpl", default=DEFAULT_OVERWORLD_TMPL, help="Optional overworld_1.21.11_template.json source")
    args = parser.parse_args()

    os.makedirs(ASSETS_DIR, exist_ok=True)
    if args.overworld_tmpl and os.path.isfile(args.overworld_tmpl):
        shutil.copy2(args.overworld_tmpl, os.path.join(ASSETS_DIR, "overworld_1.21.11_template.json"))

    assert os.path.isfile(args.mc_jar), f"Missing MC 1.21.11 client JAR: {args.mc_jar} (pass --mc-jar or set OURANIX_MC_JAR)"
    with zipfile.ZipFile(args.mc_jar, "r") as zf:
        # Authoritative official MC 1.21.11 vanilla block registry directly from blockstates/*.json!
        valid_mc_blocks: List[str] = sorted(
            nm[len("assets/minecraft/blockstates/"):-5]
            for nm in zf.namelist()
            if nm.startswith("assets/minecraft/blockstates/") and nm.endswith(".json")
        )
        valid_mc_set = set(valid_mc_blocks)
        assert len(valid_mc_set) >= 1000, f"Unexpectedly few MC blockstates: {len(valid_mc_set)}"

        avail: Dict[str, str] = {}
        for nm in zf.namelist():
            if nm.startswith("assets/minecraft/textures/block/") and nm.endswith(".png"):
                short = nm[len("assets/minecraft/textures/block/"):-4]
                avail[short] = nm

        # Collect all canonical textures we want in the atlas
        tiles: List[Image.Image] = []
        tile_key_to_idx: Dict[str, int] = {}

        def _add_tile(key: str, tex_name: str, tint: Optional[Tuple[int, int, int]] = None, is_grass_side: bool = False, force_alpha: Optional[int] = None) -> int:
            if key in tile_key_to_idx:
                return tile_key_to_idx[key]
            im = _load_tex_16(zf, tex_name, avail)
            if im is None:
                im = Image.new("RGBA", (16, 16), (180, 180, 180, 255))
            im = _tint_tile(im, tint, is_grass_side=is_grass_side)
            # Make leaves opaque-looking crisp voxel foliage & water nicely translucent
            arr = np.array(im, dtype=np.uint8)
            if force_alpha is not None:
                arr[:, :, 3] = force_alpha
            elif "leaves" in tex_name:
                # Fill transparent leaf gaps with darker canopy tone for solid lush volumetric leaves!
                dark = (arr[:, :, :3].astype(np.float32) * 0.45).astype(np.uint8)
                a_low = arr[:, :, 3] < 128
                if a_low.any():
                    avg_rgb = arr[~a_low, :3].mean(axis=0) * 0.48 if (~a_low).any() else np.array([40, 80, 40])
                    arr[a_low, :3] = np.clip(avg_rgb, 0, 255).astype(np.uint8)
                arr[:, :, 3] = 255
            im = Image.fromarray(arr, "RGBA")
            idx = len(tiles)
            tiles.append(im)
            tile_key_to_idx[key] = idx
            return idx

        blocks_meta: Dict[str, Dict] = {}

        def _reg_block(name: str, t_top: int, t_side: int, t_bot: int, transparent: bool = False, emissive: bool = False) -> None:
            # Compute crisp average RGB for fast distant LOD/fallback
            arr = np.array(tiles[t_side], dtype=np.float32)
            mask = arr[:, :, 3] > 20
            rgb = arr[mask, :3].mean(axis=0).tolist() if mask.any() else [150.0, 150.0, 150.0]
            blocks_meta[name] = {
                "top": t_top,
                "side": t_side,
                "bottom": t_bot,
                "transparent": bool(transparent),
                "emissive": bool(emissive),
                "rgb": [int(round(c)) for c in rgb],
            }

        # 1. Register all special multi-face & tinted blocks
        for bname, (top_n, side_n, bot_n, tint, trans, emis) in SPECIAL_BLOCKS.items():
            if bname == "grass_block":
                # Composite grass_block_side_overlay tinted onto grass_block_side!
                im_s = _load_tex_16(zf, "grass_block_side", avail)
                im_o = _load_tex_16(zf, "grass_block_side_overlay", avail)
                if im_s is not None and im_o is not None and tint is not None:
                    im_o_t = _tint_tile(im_o, tint)
                    comp = Image.alpha_composite(im_s, im_o_t)
                    k_s = "grass_block__side_comp"
                    idx_s = len(tiles)
                    tiles.append(comp)
                    tile_key_to_idx[k_s] = idx_s
                else:
                    idx_s = _add_tile(f"{bname}__s", side_n, tint, is_grass_side=True)
                idx_t = _add_tile(f"{bname}__t", top_n, tint)
                idx_b = _add_tile(f"{bname}__b", bot_n, None)
                _reg_block(bname, idx_t, idx_s, idx_b, transparent=False, emissive=False)
            elif bname == "water":
                idx_w = _add_tile("water__all", top_n, tint, force_alpha=185)
                _reg_block(bname, idx_w, idx_w, idx_w, transparent=True, emissive=False)
            else:
                idx_t = _add_tile(f"{bname}__t", top_n, tint)
                idx_s = _add_tile(f"{bname}__s", side_n, tint)
                idx_b = _add_tile(f"{bname}__b", bot_n, tint)
                _reg_block(bname, idx_t, idx_s, idx_b, transparent=trans, emissive=emis)

        # 2. Register ALL clean 1-face solid/stained-glass architectural blocks directly from JAR!
        skip_sub = (
            "_stage", "_overlay", "_front", "_back", "_side", "_top", "_bottom", "_end",
            "_on", "_off", "_lit", "_open", "_locked", "_conditional", "destroy_stage",
            "command_", "structure_", "jigsaw_", "debug", "fire_", "portal", "sculk_shrieker",
            "piston_", "comparator", "repeater", "rail", "stem", "attached_", "crop", "wheat",
            "carrot", "potato", "beetroot", "torchflower", "pitcher_", "sniffer_", "turtle_",
            "frosted_ice", "kelp", "seagrass", "bamboo_stalk", "pointed_dripstone",
        )
        for tex_name in sorted(avail.keys()):
            if tex_name in blocks_meta:
                continue
            # Strictly enforce official MC 1.21.11 block registry — NEVER emit non-existent texture-only names (e.g. magma, water_still, farmland_moist)!
            if tex_name not in valid_mc_set:
                continue
            if any(sk in tex_name for sk in skip_sub):
                continue
            if tex_name.endswith("_pane_top"):
                continue
            is_trans = ("glass" in tex_name) or ("bars" in tex_name) or ("chain" in tex_name) or ("flower" in tex_name) or tex_name in ("poppy", "dandelion", "cornflower", "oxeye_daisy", "azure_bluet", "blue_orchid", "allium", "cobweb")
            is_emis = any(e in tex_name for e in ("lantern", "glow", "lava", "shroomlight", "froglight", "beacon"))
            idx = _add_tile(tex_name, tex_name, None)
            _reg_block(tex_name, idx, idx, idx, transparent=is_trans, emissive=is_emis)

        # 3. Register ONLY real MC 1.21.11 stairs / slabs / walls / fences / doors / trapdoors / signs / banners inheriting their parent texture!
        extra_derived = [
            "stone_brick", "mossy_stone_brick", "cobblestone", "mossy_cobblestone", "stone", "smooth_stone",
            "granite", "polished_granite", "diorite", "polished_diorite", "andesite", "polished_andesite",
            "deepslate_brick", "deepslate_tile", "cobbled_deepslate", "polished_deepslate",
            "blackstone", "polished_blackstone", "polished_blackstone_brick",
            "brick", "mud_brick", "resin_brick", "nether_brick", "red_nether_brick", "end_stone_brick",
            "sandstone", "smooth_sandstone", "cut_sandstone", "red_sandstone", "smooth_red_sandstone", "cut_red_sandstone",
            "quartz", "smooth_quartz", "purpur", "prismarine", "prismarine_brick", "dark_prismarine",
            "tuff", "polished_tuff", "tuff_brick",
            "cut_copper", "exposed_cut_copper", "weathered_cut_copper", "oxidized_cut_copper",
            "oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry", "bamboo", "bamboo_mosaic", "crimson", "warped", "pale_oak",
        ]
        for base in extra_derived:
            parent = None
            for cand in (base, f"{base}s", f"{base}_planks", f"{base}_block", f"smooth_{base}"):
                if cand in blocks_meta:
                    parent = blocks_meta[cand]
                    break
            if parent is None:
                continue
            for suf in ("_stairs", "_slab", "_wall", "_fence", "_fence_gate", "_trapdoor", "_door", "_button", "_pressure_plate", "_sign", "_wall_sign", "_hanging_sign", "_wall_hanging_sign", "_shelf"):
                nm = f"{base}{suf}"
                # CRITICAL: Only register block IDs that ACTUALLY EXIST in vanilla MC 1.21.11!
                # (Never generate non-existent IDs like polished_andesite_wall, stone_wall, oak_wall, smooth_stone_stairs!)
                if nm in valid_mc_set and nm not in blocks_meta:
                    blocks_meta[nm] = dict(parent)

        # Also inherit glass_pane & banner & carpet & bed textures for valid MC 1.21.11 blocks missing direct tiles
        for color in ("white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black"):
            glass_p = blocks_meta.get(f"{color}_stained_glass")
            pane_nm = f"{color}_stained_glass_pane"
            if glass_p and pane_nm in valid_mc_set and pane_nm not in blocks_meta:
                blocks_meta[pane_nm] = dict(glass_p)
            wool_p = blocks_meta.get(f"{color}_wool")
            if wool_p:
                for suf in ("_carpet", "_banner", "_wall_banner", "_bed"):
                    nm = f"{color}{suf}"
                    if nm in valid_mc_set and nm not in blocks_meta:
                        blocks_meta[nm] = dict(wool_p)

        # Final strict assertion: ZERO invalid MC 1.21.11 block IDs in atlas_meta.json!
        invalid_left = [k for k in blocks_meta if k not in valid_mc_set]
        assert not invalid_left, f"Invalid MC 1.21.11 blocks leaked into atlas_meta: {invalid_left[:20]}"

        # Pack all 16x16 tiles into a crisp square power-of-2 atlas (e.g. 32x32 tiles = 512x512 px!)
        n_tiles = len(tiles)
        grid_n = 1
        while grid_n * grid_n < n_tiles:
            grid_n *= 2
        atlas_px = grid_n * 16
        atlas = Image.new("RGBA", (atlas_px, atlas_px), (0, 0, 0, 0))
        for i, im in enumerate(tiles):
            gx, gy = i % grid_n, i // grid_n
            atlas.paste(im, (gx * 16, gy * 16))

        atlas_path = os.path.join(ASSETS_DIR, "atlas.png")
        meta_path = os.path.join(ASSETS_DIR, "atlas_meta.json")
        atlas.save(atlas_path)
        meta = {
            "mc_version": "1.21.11",
            "tile_px": 16,
            "grid_cols": grid_n,
            "atlas_px": atlas_px,
            "tile_count": n_tiles,
            "block_count": len(blocks_meta),
            "valid_blocks": valid_mc_blocks,
            "blocks": blocks_meta,
        }
        with open(meta_path, "w", encoding="utf-8") as f:
            json.dump(meta, f, ensure_ascii=False, separators=(",", ":"))
        print(f"Extracted REAL MC 1.21.11 Atlas: {n_tiles} tiles ({atlas_px}x{atlas_px}px) covering {len(blocks_meta)} valid blocks (registry={len(valid_mc_blocks)}) -> {atlas_path}")


if __name__ == "__main__":
    main()
