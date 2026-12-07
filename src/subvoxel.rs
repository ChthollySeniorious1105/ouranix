//! Sub-Voxel Compiler (`2×2×2` octants & `4×4×4` 4px micro-grid -> legal Minecraft Java blockstates).
//!
//! Solves a core AI architectural bottleneck: instead of forcing LLMs to mentally calculate
//! dozens of `stairs[facing=...,half=...,shape=...]` and `trapdoor[facing=...,open=...]` enums,
//! the model sculpts pure high-resolution geometry (via `ouranix_eval_sculpt(subvoxel_scale=2|4)`
//! or `ouranix_set_blocks(subvoxel_scale=2|4)`), and Ouranix compiles every touched 1×1×1 block
//! cell in microseconds via exact 64-bit (`u64`) IoU bitmask optimization into the closest legal
//! Vanilla/Modded blockstate in that material's family:
//!   - Full cubes, bottom/top slabs
//!   - All 40 stair states (4 facings × 2 halves × 5 straight/outer/inner shapes)
//!   - All 6 trapdoor poses (closed bottom/top, open N/S/E/W)
//!   - Stone walls, wooden/nether fences, glass panes & iron/copper bars
//!   - Iron/copper chains & end rods (X/Y/Z axis), carpets & pressure plates
//!   - Chisel-carving (`merge_existing=true`) into existing world blocks!

use crate::mc_version::McVersion;
use crate::palette::{BlockShape, Palette, build_sub_boxes_ex};
use crate::world::World;
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

/// Bit index inside a 4×4×4 micro-grid (`gx, gy, gz ∈ 0..4`).
#[inline]
pub fn bit4(gx: u32, gy: u32, gz: u32) -> u64 {
    1u64 << ((gy << 4) | (gz << 2) | gx)
}

/// Rasterize any axis-aligned `[x0, y0, z0, x1, y1, z1]` box in `[0..1]^3` onto a 4×4×4 `u64` bitmask
/// by testing sub-voxel centers `(gx + 0.5)/4.0`.
fn rasterize_box_4(b: [f32; 6]) -> u64 {
    let mut m = 0u64;
    for gy in 0..4u32 {
        let cy = (gy as f32 + 0.5) * 0.25;
        if cy < b[1] - 1e-4 || cy > b[4] + 1e-4 {
            continue;
        }
        for gz in 0..4u32 {
            let cz = (gz as f32 + 0.5) * 0.25;
            if cz < b[2] - 1e-4 || cz > b[5] + 1e-4 {
                continue;
            }
            for gx in 0..4u32 {
                let cx = (gx as f32 + 0.5) * 0.25;
                if cx >= b[0] - 1e-4 && cx <= b[3] + 1e-4 {
                    m |= bit4(gx, gy, gz);
                }
            }
        }
    }
    m
}

fn rasterize_shape_4(
    shape: BlockShape,
    cxn: bool,
    cxp: bool,
    czn: bool,
    czp: bool,
    wall_tall: bool,
) -> u64 {
    let (boxes, n) = build_sub_boxes_ex(shape, cxn, cxp, czn, czp, wall_tall);
    let mut m = 0u64;
    for b in &boxes[..n] {
        m |= rasterize_box_4(*b);
    }
    m
}

/// Exact geometric IoU of two 4×4×4 `u64` occupancy bitmasks.
#[inline]
fn mask_iou(a: u64, b: u64) -> f32 {
    let union = (a | b).count_ones();
    if union == 0 {
        return 0.0;
    }
    (a & b).count_ones() as f32 / union as f32
}

#[derive(Debug, Clone, Copy)]
struct StairMaskEntry {
    facing: u8, // 0=north, 1=south, 2=west, 3=east
    top: bool,
    shape_kind: u8, // 0=straight, 1=outer_left, 2=outer_right, 3=inner_left, 4=inner_right
    mask: u64,
}

#[derive(Debug, Clone, Copy)]
struct TrapdoorMaskEntry {
    facing: u8,
    top: bool,
    open: bool,
    mask: u64,
}

struct PrecomputedMasks {
    slab_bottom: u64,
    slab_top: u64,
    stairs: Vec<StairMaskEntry>,
    trapdoors: Vec<TrapdoorMaskEntry>,
    wall_center: u64,
    wall_x: u64,
    wall_z: u64,
    fence_center: u64,
    fence_x: u64,
    fence_z: u64,
    pane_x_lo: u64,
    pane_x_hi: u64,
    pane_z_lo: u64,
    pane_z_hi: u64,
    chain_y: u64,
    chain_x: u64,
    chain_z: u64,
    carpet: u64,
}

fn masks() -> &'static PrecomputedMasks {
    static CELL: OnceLock<PrecomputedMasks> = OnceLock::new();
    CELL.get_or_init(|| {
        let slab_bottom =
            rasterize_shape_4(BlockShape::SlabBottom, false, false, false, false, false);
        let slab_top = rasterize_shape_4(BlockShape::SlabTop, false, false, false, false, false);

        let mut stairs = Vec::with_capacity(40);
        for top in [false, true] {
            for shape_kind in 0..5u8 {
                for facing in 0..4u8 {
                    let mask = rasterize_shape_4(
                        BlockShape::Stair {
                            facing,
                            top,
                            shape_kind,
                        },
                        false,
                        false,
                        false,
                        false,
                        false,
                    );
                    stairs.push(StairMaskEntry {
                        facing,
                        top,
                        shape_kind,
                        mask,
                    });
                }
            }
        }

        let mut trapdoors = Vec::with_capacity(6);
        // Closed bottom & closed top
        for top in [false, true] {
            let mask = rasterize_shape_4(
                BlockShape::Trapdoor {
                    facing: 0,
                    top,
                    open: false,
                },
                false,
                false,
                false,
                false,
                false,
            );
            trapdoors.push(TrapdoorMaskEntry {
                facing: 0,
                top,
                open: false,
                mask,
            });
        }
        // Open N/S/W/E
        for facing in 0..4u8 {
            let mask = rasterize_shape_4(
                BlockShape::Trapdoor {
                    facing,
                    top: false,
                    open: true,
                },
                false,
                false,
                false,
                false,
                false,
            );
            trapdoors.push(TrapdoorMaskEntry {
                facing,
                top: false,
                open: true,
                mask,
            });
        }

        // Wall masks: center 2×4×2 (16 bits), X-wall (32 bits), Z-wall (32 bits)
        let wall_center = rasterize_shape_4(BlockShape::WallPost, false, false, false, false, true);
        let wall_x = rasterize_shape_4(BlockShape::WallPost, true, true, false, false, true);
        let wall_z = rasterize_shape_4(BlockShape::WallPost, false, false, true, true, true);

        // Fence masks: slim center column (8 bits) + dual rails along X/Z
        let mut fence_center = 0u64;
        for gy in 0..4 {
            fence_center |= bit4(1, gy, 1) | bit4(2, gy, 2);
        }
        let mut fence_x = fence_center;
        let mut fence_z = fence_center;
        for gx in 0..4 {
            fence_x |= bit4(gx, 1, 1) | bit4(gx, 3, 1) | bit4(gx, 1, 2) | bit4(gx, 3, 2);
        }
        for gz in 0..4 {
            fence_z |= bit4(1, 1, gz) | bit4(1, 3, gz) | bit4(2, 1, gz) | bit4(2, 3, gz);
        }

        // Thin pane sheets (1-subvoxel-thick planes along X or Z)
        let mut pane_x_lo = 0u64;
        let mut pane_x_hi = 0u64;
        let mut pane_z_lo = 0u64;
        let mut pane_z_hi = 0u64;
        for gy in 0..4 {
            for u in 0..4 {
                pane_x_lo |= bit4(u, gy, 1);
                pane_x_hi |= bit4(u, gy, 2);
                pane_z_lo |= bit4(1, gy, u);
                pane_z_hi |= bit4(2, gy, u);
            }
        }

        // Slim rod / chain masks along Y, X, Z (4 bits each)
        let mut chain_y = 0u64;
        let mut chain_x = 0u64;
        let mut chain_z = 0u64;
        for i in 0..4 {
            chain_y |= bit4(1, i, 1);
            chain_x |= bit4(i, 1, 1);
            chain_z |= bit4(1, 1, i);
        }

        // Carpet / thin bottom sheet (gy == 0, 16 bits)
        let mut carpet = 0u64;
        for gx in 0..4 {
            for gz in 0..4 {
                carpet |= bit4(gx, 0, gz);
            }
        }

        PrecomputedMasks {
            slab_bottom,
            slab_top,
            stairs,
            trapdoors,
            wall_center,
            wall_x,
            wall_z,
            fence_center,
            fence_x,
            fence_z,
            pane_x_lo,
            pane_x_hi,
            pane_z_lo,
            pane_z_hi,
            chain_y,
            chain_x,
            chain_z,
            carpet,
        }
    })
}

fn facing_str(f: u8) -> &'static str {
    match f {
        1 => "south",
        2 => "west",
        3 => "east",
        _ => "north",
    }
}

fn stair_shape_str(sk: u8) -> &'static str {
    match sk {
        1 => "outer_left",
        2 => "outer_right",
        3 => "inner_left",
        4 => "inner_right",
        _ => "straight",
    }
}

/// Resolved legal Minecraft sub-block family for a given base material.
#[derive(Debug, Clone)]
pub struct MaterialFamily {
    pub full: String,
    pub slab: Option<String>,
    pub stairs: Option<String>,
    pub wall: Option<String>,
    pub fence: Option<String>,
    pub trapdoor: Option<String>,
    pub pane: Option<String>,
    pub chain: Option<String>,
    pub carpet: Option<String>,
    pub pressure_plate: Option<String>,
    pub passthrough_verbatim: bool,
}

impl MaterialFamily {
    /// Resolve legal Vanilla or Modded material family automatically using `Palette` + `McVersion`.
    pub fn resolve(raw_spec: &str, palette: &Palette, ver: McVersion) -> Self {
        let trimmed = raw_spec.trim();
        // Explicit blockstate properties (e.g. `lantern[hanging=true]`) or non-structural decor -> pass through verbatim!
        let (norm_full, base) = palette.normalize_spec(trimmed);
        if trimmed.contains('[')
            || matches!(
                base.as_str(),
                "lantern"
                    | "soul_lantern"
                    | "copper_lantern"
                    | "torch"
                    | "soul_torch"
                    | "redstone_torch"
                    | "copper_torch"
                    | "flower_pot"
                    | "brewing_stand"
                    | "conduit"
                    | "heavy_core"
                    | "beacon"
                    | "bell"
                    | "anvil"
                    | "grindstone"
                    | "lectern"
                    | "cauldron"
                    | "campfire"
                    | "soul_campfire"
                    | "chest"
                    | "barrel"
                    | "bookshelf"
                    | "chiseled_bookshelf"
                    | "water"
                    | "lava"
            )
            || base.ends_with("_door")
            || base.ends_with("_sign")
            || base.ends_with("_banner")
            || base.ends_with("_bed")
            || base.ends_with("_candle")
            || base == "candle"
            || base.ends_with("_leaves")
        {
            return Self {
                full: norm_full,
                slab: None,
                stairs: None,
                wall: None,
                fence: None,
                trapdoor: None,
                pane: None,
                chain: None,
                carpet: None,
                pressure_plate: None,
                passthrough_verbatim: true,
            };
        }

        // Modded namespace family detection (e.g. `create:limestone` -> `create:limestone_slab` / `_stairs` / `_wall`!)
        if let Some((ns, local)) = norm_full.split_once(':')
            && ns != "minecraft"
        {
            let stem = local
                .strip_suffix("_planks")
                .or_else(|| local.strip_suffix("_bricks"))
                .or_else(|| local.strip_suffix("_tiles"))
                .or_else(|| local.strip_suffix("_block"))
                .unwrap_or(local);
            let stem_sing = if local.ends_with("_bricks") {
                format!("{}_brick", stem)
            } else if local.ends_with("_tiles") {
                format!("{}_tile", stem)
            } else {
                stem.to_string()
            };
            let probe_mod = |suffix: &str| -> Option<String> {
                [
                    format!("{}:{}{}", ns, local, suffix),
                    format!("{}:{}{}", ns, stem_sing, suffix),
                    format!("{}:{}{}", ns, stem, suffix),
                ]
                .into_iter()
                .find(|cand| palette.inspect_block_spec(cand).4)
            };
            return Self {
                full: norm_full.clone(),
                slab: probe_mod("_slab"),
                stairs: probe_mod("_stairs"),
                wall: probe_mod("_wall"),
                fence: probe_mod("_fence"),
                trapdoor: probe_mod("_trapdoor"),
                pane: probe_mod("_pane").or_else(|| probe_mod("_bars")),
                chain: None,
                carpet: probe_mod("_carpet"),
                pressure_plate: probe_mod("_pressure_plate"),
                passthrough_verbatim: false,
            };
        }

        let has_vanilla = |name: &str| -> Option<String> {
            let (_, _, _, _, known, _) = palette.inspect_block_spec(name);
            if known {
                let (adapted, _) = palette.normalize_spec_for(&format!("minecraft:{}", name), ver);
                let bare = adapted.split('[').next().unwrap_or(&adapted);
                let b_only = bare.strip_prefix("minecraft:").unwrap_or(bare);
                // Ensure version adaptation didn't silently downgrade to an unrelated fallback
                if b_only == name
                    || b_only.ends_with("_slab")
                    || b_only.ends_with("_stairs")
                    || b_only.ends_with("_wall")
                    || b_only.ends_with("_fence")
                    || b_only.ends_with("_trapdoor")
                    || b_only.ends_with("_bars")
                    || b_only.ends_with("_pane")
                    || b_only.ends_with("_chain")
                    || b_only.ends_with("_carpet")
                    || b_only.ends_with("_pressure_plate")
                {
                    return Some(b_only.to_string());
                }
            }
            None
        };

        // 1. Wood families (planks, stripped logs, logs, wood, bamboo_mosaic)
        for wood in [
            "oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry",
            "bamboo", "pale_oak", "crimson", "warped",
        ] {
            let is_wood_member = base == format!("{}_planks", wood)
                || base == format!("{}_log", wood)
                || base == format!("stripped_{}_log", wood)
                || base == format!("{}_wood", wood)
                || base == format!("stripped_{}_wood", wood)
                || base == format!("{}_stem", wood)
                || base == format!("stripped_{}_stem", wood)
                || base == format!("{}_hyphae", wood)
                || base == format!("stripped_{}_hyphae", wood)
                || (wood == "bamboo"
                    && (base == "bamboo_mosaic"
                        || base == "bamboo_block"
                        || base == "stripped_bamboo_block"));
            if is_wood_member {
                let prefix = if base == "bamboo_mosaic" {
                    "bamboo_mosaic"
                } else {
                    wood
                };
                return Self {
                    full: base.clone(),
                    slab: has_vanilla(&format!("{}_slab", prefix)),
                    stairs: has_vanilla(&format!("{}_stairs", prefix)),
                    wall: None,
                    fence: has_vanilla(&format!("{}_fence", wood)),
                    trapdoor: has_vanilla(&format!("{}_trapdoor", wood)),
                    pane: None,
                    chain: None,
                    carpet: None,
                    pressure_plate: has_vanilla(&format!("{}_pressure_plate", wood)),
                    passthrough_verbatim: false,
                };
            }
        }

        // 2. Copper families (regular / exposed / weathered / oxidized + waxed)
        let (wax_p, un_wax) = if let Some(u) = base.strip_prefix("waxed_") {
            ("waxed_", u)
        } else {
            ("", base.as_str())
        };
        for ox in ["", "exposed_", "weathered_", "oxidized_"] {
            if un_wax == format!("{}copper_block", ox)
                || un_wax == format!("{}cut_copper", ox)
                || un_wax == format!("{}chiseled_copper", ox)
                || un_wax == format!("{}copper_grate", ox)
            {
                let cut_p = format!("{}{}cut_copper", wax_p, ox);
                let cop_p = format!("{}{}copper", wax_p, ox);
                return Self {
                    full: base.clone(),
                    slab: has_vanilla(&format!("{}_slab", cut_p)),
                    stairs: has_vanilla(&format!("{}_stairs", cut_p)),
                    wall: None,
                    fence: None,
                    trapdoor: has_vanilla(&format!("{}_trapdoor", cop_p)),
                    pane: has_vanilla(&format!("{}_bars", cop_p)),
                    chain: has_vanilla(&format!("{}_chain", cop_p)),
                    carpet: None,
                    pressure_plate: None,
                    passthrough_verbatim: false,
                };
            }
        }

        // 3. Glass families (clear & 16 stained glass -> matching pane!)
        if base == "glass" || base.ends_with("_stained_glass") {
            return Self {
                full: base.clone(),
                slab: None,
                stairs: None,
                wall: None,
                fence: None,
                trapdoor: None,
                pane: has_vanilla(&format!("{}_pane", base)),
                chain: None,
                carpet: None,
                pressure_plate: None,
                passthrough_verbatim: false,
            };
        }

        // 4. Iron / metal structural accent family
        if base == "iron_block" || base == "iron_bars" || base == "iron_chain" || base == "chain" {
            return Self {
                full: if base == "iron_block" {
                    "iron_block".into()
                } else {
                    base.clone()
                },
                slab: None,
                stairs: None,
                wall: None,
                fence: None,
                trapdoor: has_vanilla("iron_trapdoor"),
                pane: has_vanilla("iron_bars"),
                chain: has_vanilla("iron_chain"),
                carpet: None,
                pressure_plate: has_vanilla("heavy_weighted_pressure_plate"),
                passthrough_verbatim: false,
            };
        }

        // 5. Wool / moss / snow families (-> matching carpet, plus MC 26.3 wool stairs/slabs if active!)
        if let Some(col) = base.strip_suffix("_wool") {
            return Self {
                full: base.clone(),
                slab: if ver == McVersion::V26_3 {
                    has_vanilla(&format!("{}_wool_slab", col))
                } else {
                    None
                },
                stairs: if ver == McVersion::V26_3 {
                    has_vanilla(&format!("{}_wool_stairs", col))
                } else {
                    None
                },
                wall: None,
                fence: None,
                trapdoor: None,
                pane: None,
                chain: None,
                carpet: has_vanilla(&format!("{}_carpet", col)),
                pressure_plate: None,
                passthrough_verbatim: false,
            };
        }
        if base == "moss_block" || base == "pale_moss_block" {
            let carp = if base == "pale_moss_block" {
                "pale_moss_carpet"
            } else {
                "moss_carpet"
            };
            return Self {
                full: base.clone(),
                slab: None,
                stairs: None,
                wall: None,
                fence: None,
                trapdoor: None,
                pane: None,
                chain: None,
                carpet: has_vanilla(carp),
                pressure_plate: None,
                passthrough_verbatim: false,
            };
        }

        // 6. Masonry / Stone / Brick / Quartz / Sandstone / Prismarine / Blackstone / Deepslate / Tuff / Purpur
        let (stem, wall_stem, fence_opt, plate_opt) = match base.as_str() {
            "stone_bricks" | "cracked_stone_bricks" | "chiseled_stone_bricks" => (
                "stone_brick",
                Some("stone_brick"),
                None,
                Some("stone_pressure_plate"),
            ),
            "mossy_stone_bricks" => ("mossy_stone_brick", Some("mossy_stone_brick"), None, None),
            "deepslate_bricks" | "cracked_deepslate_bricks" => {
                ("deepslate_brick", Some("deepslate_brick"), None, None)
            }
            "deepslate_tiles" | "cracked_deepslate_tiles" => {
                ("deepslate_tile", Some("deepslate_tile"), None, None)
            }
            "cobbled_deepslate" | "deepslate" => {
                ("cobbled_deepslate", Some("cobbled_deepslate"), None, None)
            }
            "polished_deepslate" => ("polished_deepslate", Some("polished_deepslate"), None, None),
            "bricks" => ("brick", Some("brick"), None, None),
            "mud_bricks" => ("mud_brick", Some("mud_brick"), None, None),
            "resin_bricks" => ("resin_brick", Some("resin_brick"), None, None),
            "tuff_bricks" => ("tuff_brick", Some("tuff_brick"), None, None),
            "polished_tuff" => ("polished_tuff", Some("polished_tuff"), None, None),
            "tuff" => ("tuff", Some("tuff"), None, None),
            "nether_bricks" | "cracked_nether_bricks" | "chiseled_nether_bricks" => (
                "nether_brick",
                Some("nether_brick"),
                Some("nether_brick_fence"),
                None,
            ),
            "red_nether_bricks" => ("red_nether_brick", Some("red_nether_brick"), None, None),
            "end_stone_bricks" | "end_stone" => {
                ("end_stone_brick", Some("end_stone_brick"), None, None)
            }
            "polished_blackstone_bricks" | "cracked_polished_blackstone_bricks" => (
                "polished_blackstone_brick",
                Some("polished_blackstone_brick"),
                None,
                Some("polished_blackstone_pressure_plate"),
            ),
            "polished_blackstone" => (
                "polished_blackstone",
                Some("polished_blackstone"),
                None,
                Some("polished_blackstone_pressure_plate"),
            ),
            "blackstone" | "gilded_blackstone" => ("blackstone", Some("blackstone"), None, None),
            "quartz_block" | "chiseled_quartz_block" | "quartz_pillar" | "quartz_bricks" => {
                ("quartz", None, None, None)
            }
            "smooth_quartz" => ("smooth_quartz", None, None, None),
            "purpur_block" | "purpur_pillar" => ("purpur", None, None, None),
            "sandstone" | "chiseled_sandstone" | "cut_sandstone" => {
                ("sandstone", Some("sandstone"), None, None)
            }
            "smooth_sandstone" => ("smooth_sandstone", Some("sandstone"), None, None),
            "red_sandstone" | "chiseled_red_sandstone" | "cut_red_sandstone" => {
                ("red_sandstone", Some("red_sandstone"), None, None)
            }
            "smooth_red_sandstone" => ("smooth_red_sandstone", Some("red_sandstone"), None, None),
            "prismarine" => ("prismarine", Some("prismarine"), None, None),
            "prismarine_bricks" => ("prismarine_brick", Some("prismarine"), None, None),
            "dark_prismarine" => ("dark_prismarine", None, None, None),
            "stone" => (
                "stone",
                Some("cobblestone"),
                None,
                Some("stone_pressure_plate"),
            ),
            "smooth_stone" => ("smooth_stone", None, None, Some("stone_pressure_plate")),
            "cobblestone" => (
                "cobblestone",
                Some("cobblestone"),
                None,
                Some("stone_pressure_plate"),
            ),
            "mossy_cobblestone" => ("mossy_cobblestone", Some("mossy_cobblestone"), None, None),
            "andesite" | "polished_andesite" => (base.as_str(), Some("andesite"), None, None),
            "diorite" | "polished_diorite" => (base.as_str(), Some("diorite"), None, None),
            "granite" | "polished_granite" => (base.as_str(), Some("granite"), None, None),
            _ => (base.as_str(), None, None, None),
        };

        let slab = has_vanilla(&format!("{}_slab", stem));
        let stairs = has_vanilla(&format!("{}_stairs", stem));
        let wall = wall_stem.and_then(|ws| has_vanilla(&format!("{}_wall", ws)));
        let fence = fence_opt.and_then(has_vanilla);
        let pressure_plate = plate_opt.and_then(has_vanilla);

        Self {
            full: base,
            slab,
            stairs,
            wall,
            fence,
            trapdoor: None,
            pane: None,
            chain: None,
            carpet: None,
            pressure_plate,
            passthrough_verbatim: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CompileOptions {
    pub merge_existing: bool,
    pub allow_stairs: bool,
    pub allow_slabs: bool,
    pub allow_trapdoors: bool,
    pub allow_walls: bool,
    pub allow_fences: bool,
    pub allow_panes: bool,
    pub allow_chains: bool,
    pub allow_carpets: bool,
    pub auto_resolve: bool,
}

impl Default for CompileOptions {
    fn default() -> Self {
        Self {
            merge_existing: true,
            allow_stairs: true,
            allow_slabs: true,
            allow_trapdoors: true,
            allow_walls: true,
            allow_fences: true,
            allow_panes: true,
            allow_chains: true,
            allow_carpets: true,
            auto_resolve: true,
        }
    }
}

impl CompileOptions {
    pub fn from_args(args: &Value) -> Self {
        let mut o = Self::default();
        if let Some(b) = args.get("merge_existing").and_then(|v| v.as_bool()) {
            o.merge_existing = b;
        }
        if let Some(b) = args.get("allow_stairs").and_then(|v| v.as_bool()) {
            o.allow_stairs = b;
        }
        if let Some(b) = args.get("allow_slabs").and_then(|v| v.as_bool()) {
            o.allow_slabs = b;
        }
        if let Some(b) = args.get("allow_trapdoors").and_then(|v| v.as_bool()) {
            o.allow_trapdoors = b;
        }
        if let Some(b) = args.get("allow_walls").and_then(|v| v.as_bool()) {
            o.allow_walls = b;
        }
        if let Some(b) = args.get("allow_fences").and_then(|v| v.as_bool()) {
            o.allow_fences = b;
        }
        if let Some(b) = args.get("allow_panes").and_then(|v| v.as_bool()) {
            o.allow_panes = b;
        }
        if let Some(b) = args.get("allow_chains").and_then(|v| v.as_bool()) {
            o.allow_chains = b;
        }
        if let Some(b) = args.get("allow_carpets").and_then(|v| v.as_bool()) {
            o.allow_carpets = b;
        }
        if let Some(b) = args.get("auto_resolve").and_then(|v| v.as_bool()) {
            o.auto_resolve = b;
        }
        o
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct SubVoxelCompileStats {
    pub subvoxel_scale: i32,
    pub subvoxels_written: usize,
    pub compiled_blocks: usize,
    pub cleared_air: usize,
    pub full_cubes: usize,
    pub slabs: usize,
    pub stairs: usize,
    pub walls: usize,
    pub fences: usize,
    pub trapdoors: usize,
    pub panes: usize,
    pub chains: usize,
    pub carpets: usize,
    pub passthrough: usize,
    pub avg_iou: f32,
}

#[derive(Clone)]
struct Cell4 {
    /// Material index per 4×4×4 sub-voxel (`0` = air, `1..` = index into `mat_table`).
    vox: [u16; 64],
}

impl Cell4 {
    fn new_empty() -> Self {
        Self { vox: [0u16; 64] }
    }
}

/// Sparse sub-voxel sculpting buffer (supports `scale = 2` octants and `scale = 4` 4px micro-grid).
pub struct SubVoxelGrid {
    pub scale: i32,
    pub origin: [i32; 3],
    mat_to_idx: HashMap<String, u16>,
    idx_to_mat: Vec<String>,
    cells: HashMap<(i32, i32, i32), Cell4>,
    pub subvoxels_written: usize,
}

impl SubVoxelGrid {
    pub fn new(scale: i32, origin: [i32; 3]) -> Self {
        let s = if scale >= 4 { 4 } else { 2 };
        Self {
            scale: s,
            origin,
            mat_to_idx: HashMap::new(),
            idx_to_mat: vec!["air".to_string()], // 0 = air
            cells: HashMap::new(),
            subvoxels_written: 0,
        }
    }

    fn intern_mat(&mut self, raw: &str) -> u16 {
        let t = raw.trim();
        if t.is_empty() || t == "air" || t == "minecraft:air" {
            return 0;
        }
        if let Some(&idx) = self.mat_to_idx.get(t) {
            return idx;
        }
        let idx = self.idx_to_mat.len().min(u16::MAX as usize) as u16;
        if (idx as usize) == self.idx_to_mat.len() {
            self.idx_to_mat.push(t.to_string());
            self.mat_to_idx.insert(t.to_string(), idx);
        }
        idx
    }

    /// Lazily hydrate an existing world block `(wx, wy, wz)` into its exact 4×4×4 sub-voxel occupancy
    /// so carving `"air"` sub-voxels out of an existing solid wall/slab/stair bevels it cleanly!
    fn hydrate_cell_from_world(&mut self, world: &World, wx: i32, wy: i32, wz: i32) {
        if self.cells.contains_key(&(wx, wy, wz)) {
            return;
        }
        let gid = world.get_id(wx, wy, wz);
        let mut cell = Cell4::new_empty();
        if gid != 0 {
            let vis = world.palette.vis(gid);
            let spec = vis
                .full_spec
                .strip_prefix("minecraft:")
                .unwrap_or(&vis.full_spec)
                .to_string();
            let mid = self.intern_mat(&spec);
            let mask = if vis.shape == BlockShape::FullCube && vis.baked_model.is_none() {
                u64::MAX
            } else {
                rasterize_shape_4(vis.shape, false, false, false, false, false)
            };
            for (i, slot) in cell.vox.iter_mut().enumerate().take(64) {
                if (mask & (1u64 << i)) != 0 {
                    *slot = mid;
                }
            }
        }
        self.cells.insert((wx, wy, wz), cell);
    }

    /// Write one sub-voxel at `(sx, sy, sz)` in sub-voxel space (relative to `self.origin`).
    pub fn set_sub(
        &mut self,
        world_for_hydrate: Option<&World>,
        sx: i32,
        sy: i32,
        sz: i32,
        block: &str,
    ) {
        let s = self.scale;
        let wx = self.origin[0] + sx.div_euclid(s);
        let wy = self.origin[1] + sy.div_euclid(s);
        let wz = self.origin[2] + sz.div_euclid(s);
        let lx = sx.rem_euclid(s) as u32;
        let ly = sy.rem_euclid(s) as u32;
        let lz = sz.rem_euclid(s) as u32;

        if let Some(w) = world_for_hydrate {
            self.hydrate_cell_from_world(w, wx, wy, wz);
        }
        let mid = self.intern_mat(block);
        let cell = self
            .cells
            .entry((wx, wy, wz))
            .or_insert_with(Cell4::new_empty);

        if s == 4 {
            let idx = ((ly << 4) | (lz << 2) | lx) as usize;
            cell.vox[idx] = mid;
        } else {
            // scale == 2: fill 2×2×2 octant inside 4×4×4 cell
            let bx = lx * 2;
            let by = ly * 2;
            let bz = lz * 2;
            for dy in 0..2 {
                for dz in 0..2 {
                    for dx in 0..2 {
                        let idx = (((by + dy) << 4) | ((bz + dz) << 2) | (bx + dx)) as usize;
                        cell.vox[idx] = mid;
                    }
                }
            }
        }
        self.subvoxels_written += 1;
    }

    /// Compile all touched cells into legal Minecraft Java blockstates inside an atomic `World` transaction!
    pub fn compile_into_world(
        &self,
        world: &mut World,
        label: &str,
        opts: &CompileOptions,
    ) -> (SubVoxelCompileStats, HashSet<(i32, i32)>) {
        let mut stats = SubVoxelCompileStats {
            subvoxel_scale: self.scale,
            subvoxels_written: self.subvoxels_written,
            ..Default::default()
        };
        if self.cells.is_empty() {
            return (stats, HashSet::new());
        }

        // Pre-resolve every interned material into its MaterialFamily once
        let ver = world.mc_version;
        let families: Vec<MaterialFamily> = self
            .idx_to_mat
            .iter()
            .map(|m| MaterialFamily::resolve(m, &world.palette, ver))
            .collect();

        type CompiledSubvoxelSpec = ((i32, i32, i32), String, &'static str, f32);
        let pm = masks();
        let mut compiled_specs: Vec<CompiledSubvoxelSpec> = Vec::with_capacity(self.cells.len());

        // Helper: check if neighbor block cell has solid occupancy (either in grid or existing world)
        let is_nb_occupied = |nx: i32, ny: i32, nz: i32| -> bool {
            if let Some(nc) = self.cells.get(&(nx, ny, nz)) {
                nc.vox.iter().any(|&v| v != 0)
            } else {
                let id = world.get_id(nx, ny, nz);
                id != 0 && !world.palette.vis(id).is_water
            }
        };

        let mut min_b = [i32::MAX; 3];
        let mut max_b = [i32::MIN; 3];

        for (&(wx, wy, wz), cell) in &self.cells {
            min_b[0] = min_b[0].min(wx);
            min_b[1] = min_b[1].min(wy);
            min_b[2] = min_b[2].min(wz);
            max_b[0] = max_b[0].max(wx);
            max_b[1] = max_b[1].max(wy);
            max_b[2] = max_b[2].max(wz);

            // Compute occupancy bitmask & dominant material
            let mut occ_mask = 0u64;
            let mut mat_counts: HashMap<u16, u8> = HashMap::new();
            for (i, &mid) in cell.vox.iter().enumerate() {
                if mid != 0 {
                    occ_mask |= 1u64 << i;
                    *mat_counts.entry(mid).or_insert(0) += 1;
                }
            }

            if occ_mask == 0 {
                compiled_specs.push(((wx, wy, wz), "air".to_string(), "air", 1.0));
                continue;
            }

            let dom_mid = mat_counts
                .into_iter()
                .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
                .map(|(m, _)| m)
                .unwrap_or(0);
            let fam = &families[dom_mid as usize];

            if fam.passthrough_verbatim {
                compiled_specs.push(((wx, wy, wz), fam.full.clone(), "passthrough", 1.0));
                continue;
            }

            let filled = occ_mask.count_ones();
            // Reject tiny 1..2 stray micro-specks unless a valid thin rod/chain/pane matches cleanly
            if filled <= 2 && fam.chain.is_none() && fam.pane.is_none() {
                compiled_specs.push(((wx, wy, wz), "air".to_string(), "air", 0.0));
                continue;
            }

            // Evaluate every legal candidate in this material family by exact 64-bit IoU!
            let mut best_spec = fam.full.clone();
            let mut best_kind: &'static str = "full";
            let mut best_iou = mask_iou(occ_mask, u64::MAX);
            // Tiny tie-breaker bonus (+0.002) for sturdier geometry, while discouraging FullCube bloat on sparse cells
            let has_sub_opts = fam.slab.is_some()
                || fam.stairs.is_some()
                || fam.wall.is_some()
                || fam.trapdoor.is_some()
                || fam.fence.is_some()
                || fam.pane.is_some()
                || fam.carpet.is_some();
            let mut best_score = if filled == 64 {
                1.005
            } else if filled < 24 && has_sub_opts {
                best_iou * 0.72 // strongly prefer slim sub-blocks over bloated FullCube when < 37% full!
            } else {
                best_iou + 0.001
            };

            let mut consider = |spec: String, kind: &'static str, cand_mask: u64, bias: f32| {
                let iou = mask_iou(occ_mask, cand_mask);
                let sc = iou + bias;
                if sc > best_score {
                    best_score = sc;
                    best_iou = iou;
                    best_spec = spec;
                    best_kind = kind;
                }
            };

            // 1. Slabs (Bottom / Top)
            if opts.allow_slabs
                && let Some(ref sl) = fam.slab
            {
                consider(
                    format!("{}[type=bottom]", sl),
                    "slab",
                    pm.slab_bottom,
                    0.003,
                );
                consider(format!("{}[type=top]", sl), "slab", pm.slab_top, 0.003);
            }

            // 2. All 40 Stair states (exact 2×2×2 isomorphism!)
            if opts.allow_stairs
                && let Some(ref st) = fam.stairs
            {
                for e in &pm.stairs {
                    // Slightly prefer straight stairs over corner stairs on exact ties
                    let bias = if e.shape_kind == 0 { 0.0025 } else { 0.0020 };
                    consider(
                        format!(
                            "{}[facing={},half={},shape={}]",
                            st,
                            facing_str(e.facing),
                            if e.top { "top" } else { "bottom" },
                            stair_shape_str(e.shape_kind)
                        ),
                        "stair",
                        e.mask,
                        bias,
                    );
                }
            }

            // 3. Trapdoors (all 6 poses — solves vertical thin half-slabs / shutters / mullions!)
            if opts.allow_trapdoors
                && let Some(ref td) = fam.trapdoor
            {
                for e in &pm.trapdoors {
                    // Slight boost when target is strictly a one-sided thin vertical/horizontal sheet
                    let pure_subset = (occ_mask & !e.mask) == 0 || (e.mask & !occ_mask) == 0;
                    let bias = if e.open && filled <= 32 && pure_subset {
                        0.015
                    } else {
                        0.0015
                    };
                    consider(
                        format!(
                            "{}[facing={},half={},open={}]",
                            td,
                            facing_str(e.facing),
                            if e.top { "top" } else { "bottom" },
                            if e.open { "true" } else { "false" }
                        ),
                        "trapdoor",
                        e.mask,
                        bias,
                    );
                }
            }

            // 4. Stone Walls (context-aware horizontal connections!)
            if opts.allow_walls
                && let Some(ref wl) = fam.wall
            {
                let cxn = is_nb_occupied(wx - 1, wy, wz);
                let cxp = is_nb_occupied(wx + 1, wy, wz);
                let czn = is_nb_occupied(wx, wy, wz - 1);
                let czp = is_nb_occupied(wx, wy, wz + 1);
                let wall_tall = is_nb_occupied(wx, wy + 1, wz);
                let ctx_mask =
                    rasterize_shape_4(BlockShape::WallPost, cxn, cxp, czn, czp, wall_tall);
                let best_wall_m = [ctx_mask, pm.wall_center, pm.wall_x, pm.wall_z]
                    .into_iter()
                    .max_by(|a, b| mask_iou(occ_mask, *a).total_cmp(&mask_iou(occ_mask, *b)))
                    .unwrap_or(pm.wall_center);
                consider(wl.clone(), "wall", best_wall_m, 0.004);
            }

            // 5. Fences (center post + rails)
            if opts.allow_fences
                && let Some(ref fn_b) = fam.fence
            {
                let best_fn_m = [pm.fence_center, pm.fence_x, pm.fence_z]
                    .into_iter()
                    .max_by(|a, b| mask_iou(occ_mask, *a).total_cmp(&mask_iou(occ_mask, *b)))
                    .unwrap_or(pm.fence_center);
                consider(fn_b.clone(), "fence", best_fn_m, 0.002);
            }

            // 6. Glass Panes & Iron/Copper Bars
            if opts.allow_panes
                && let Some(ref pn) = fam.pane
            {
                let best_pn_m = [pm.pane_x_lo, pm.pane_x_hi, pm.pane_z_lo, pm.pane_z_hi]
                    .into_iter()
                    .max_by(|a, b| mask_iou(occ_mask, *a).total_cmp(&mask_iou(occ_mask, *b)))
                    .unwrap_or(pm.pane_x_lo);
                // On glass blocks, a 2× half-thickness sheet (32 bits) cleanly becomes a glass pane!
                let bias = if fam.full.contains("glass") && filled <= 32 {
                    0.02
                } else {
                    0.003
                };
                consider(pn.clone(), "pane", best_pn_m, bias);
            }

            // 7. Iron / Copper Chains (X / Y / Z ultra-slim 1×4 rods at ANY local (gx,gz) offset!)
            if opts.allow_chains
                && let Some(ref ch) = fam.chain
            {
                let (mut min_x, mut max_x, mut min_y, mut max_y, mut min_z, mut max_z) =
                    (4u32, 0u32, 4u32, 0u32, 4u32, 0u32);
                for bit in 0..64u32 {
                    if (occ_mask & (1u64 << bit)) != 0 {
                        let gx = bit & 3;
                        let gz = (bit >> 2) & 3;
                        let gy = (bit >> 4) & 3;
                        min_x = min_x.min(gx);
                        max_x = max_x.max(gx);
                        min_y = min_y.min(gy);
                        max_y = max_y.max(gy);
                        min_z = min_z.min(gz);
                        max_z = max_z.max(gz);
                    }
                }
                let sx = max_x - min_x + 1;
                let sy = max_y - min_y + 1;
                let sz = max_z - min_z + 1;
                if sx == 1 && sz == 1 && sy >= 3 {
                    let mut rod_m = 0u64;
                    for gy in 0..4 {
                        rod_m |= bit4(min_x, gy, min_z);
                    }
                    consider(format!("{}[axis=y]", ch), "chain", rod_m, 0.04);
                } else if sy == 1 && sz == 1 && sx >= 3 {
                    let mut rod_m = 0u64;
                    for gx in 0..4 {
                        rod_m |= bit4(gx, min_y, min_z);
                    }
                    consider(format!("{}[axis=x]", ch), "chain", rod_m, 0.04);
                } else if sx == 1 && sy == 1 && sz >= 3 {
                    let mut rod_m = 0u64;
                    for gz in 0..4 {
                        rod_m |= bit4(min_x, min_y, gz);
                    }
                    consider(format!("{}[axis=z]", ch), "chain", rod_m, 0.04);
                } else {
                    consider(format!("{}[axis=y]", ch), "chain", pm.chain_y, 0.003);
                    consider(format!("{}[axis=x]", ch), "chain", pm.chain_x, 0.003);
                    consider(format!("{}[axis=z]", ch), "chain", pm.chain_z, 0.003);
                }
            }

            // 8. Carpets & Pressure Plates (ultra-thin bottom sheet)
            if opts.allow_carpets {
                if let Some(ref cp) = fam.carpet {
                    consider(cp.clone(), "carpet", pm.carpet, 0.003);
                } else if let Some(ref pp) = fam.pressure_plate {
                    consider(pp.clone(), "carpet", pm.carpet, 0.001);
                }
            }

            // Don't emit a bloated FullCube for tiny grazing noise (< 12/64 bits)
            if best_kind == "full" && filled < 12 {
                compiled_specs.push(((wx, wy, wz), "air".to_string(), "air", 0.0));
            } else {
                compiled_specs.push(((wx, wy, wz), best_spec, best_kind, best_iou));
            }
        }

        // Write compiled blocks atomically in one Undo transaction
        let mut iou_sum = 0.0f32;
        let mut iou_n = 0usize;
        world.begin_tx(label, compiled_specs.len() > 80_000);
        for ((wx, wy, wz), spec, kind, iou) in compiled_specs {
            if kind == "air" {
                world.set_id(wx, wy, wz, 0);
                stats.cleared_air += 1;
            } else {
                let bid = world.palette.get_or_insert(&spec);
                world.set_id(wx, wy, wz, bid);
                stats.compiled_blocks += 1;
                iou_sum += iou;
                iou_n += 1;
                match kind {
                    "full" => stats.full_cubes += 1,
                    "slab" => stats.slabs += 1,
                    "stair" => stats.stairs += 1,
                    "wall" => stats.walls += 1,
                    "fence" => stats.fences += 1,
                    "trapdoor" => stats.trapdoors += 1,
                    "pane" => stats.panes += 1,
                    "chain" => stats.chains += 1,
                    "carpet" => stats.carpets += 1,
                    _ => stats.passthrough += 1,
                }
            }
        }
        let mut dirty = world.commit_tx();

        // Optional wall/fence/pane connection property resolve (preserve compiled stair corner shapes cleanly!)
        if opts.auto_resolve && min_b[0] <= max_b[0] {
            let resolve_bounds = Some([
                min_b[0] - 1,
                min_b[1] - 1,
                min_b[2] - 1,
                max_b[0] + 1,
                max_b[1] + 1,
                max_b[2] + 1,
            ]);
            // auto_stairs=false so our exact 40-state IoU stair shapes aren't overwritten,
            // while walls/fences/panes/waterlogging resolve seamlessly!
            let (_, d2) = crate::resolve::resolve_world(world, resolve_bounds, false, true, true);
            dirty.extend(d2);
        }

        stats.avg_iou = if iou_n > 0 {
            ((iou_sum / iou_n as f32) * 1000.0).round() / 1000.0
        } else {
            1.0
        };
        (stats, dirty)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_subvoxel_2x_all_40_stairs_slabs_and_arch_carving() {
        let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        let opts = CompileOptions {
            auto_resolve: false,
            ..Default::default()
        };

        // 1. Verify ALL 40 stair states round-trip at 2x (octant) resolution with IoU = 1.0!
        let pm = masks();
        assert_eq!(pm.stairs.len(), 40);
        for (idx, st) in pm.stairs.iter().enumerate() {
            let mut g = SubVoxelGrid::new(4, [idx as i32 * 2, 64, 0]);
            for bit in 0..64u32 {
                if (st.mask & (1u64 << bit)) != 0 {
                    let gx = (bit & 3) as i32;
                    let gz = ((bit >> 2) & 3) as i32;
                    let gy = ((bit >> 4) & 3) as i32;
                    g.set_sub(None, gx, gy, gz, "deepslate_bricks");
                }
            }
            let (stats, _) = g.compile_into_world(&mut w, "stair_rt", &opts);
            assert_eq!(
                stats.stairs, 1,
                "stair idx {} failed to compile as stair",
                idx
            );
            assert!(
                (stats.avg_iou - 1.0).abs() < 1e-4,
                "stair idx {} IoU={}",
                idx,
                stats.avg_iou
            );
            let placed_vis = w.palette.vis(w.get_id(idx as i32 * 2, 64, 0));
            let placed_mask =
                rasterize_shape_4(placed_vis.shape, false, false, false, false, false);
            assert_eq!(
                placed_mask, st.mask,
                "stair idx {} compiled to {} with mismatched 4x4x4 geometry",
                idx, placed_vis.full_spec
            );
        }

        // 2. Verify bottom/top slabs, vertical wood trapdoor, stone wall, glass pane, iron chain
        let mut g2 = SubVoxelGrid::new(4, [0, 70, 0]);
        // (0,70,0): bottom half -> sandstone_slab[type=bottom]
        for gy in 0..2 {
            for gz in 0..4 {
                for gx in 0..4 {
                    g2.set_sub(None, gx, gy, gz, "sandstone");
                }
            }
        }
        // (1,70,0): top half -> sandstone_slab[type=top]
        for gy in 2..4 {
            for gz in 0..4 {
                for gx in 0..4 {
                    g2.set_sub(None, 4 + gx, gy, gz, "sandstone");
                }
            }
        }
        // (2,70,0): thin south-edge wood panel (sz=3) -> spruce_trapdoor[facing=north,half=bottom,open=true]
        for gy in 0..4 {
            for gx in 0..4 {
                g2.set_sub(None, 8 + gx, gy, 3, "spruce_planks");
            }
        }
        // (3,70,0): center 2×4×2 stone column -> stone_brick_wall
        for gy in 0..4 {
            for gz in 1..3 {
                for gx in 1..3 {
                    g2.set_sub(None, 12 + gx, gy, gz, "stone_bricks");
                }
            }
        }
        // (4,70,0): thin glass sheet -> light_blue_stained_glass_pane
        for gy in 0..4 {
            for gx in 0..4 {
                g2.set_sub(None, 16 + gx, gy, 1, "light_blue_stained_glass");
            }
        }
        // (5,70,0): thin vertical iron rod -> iron_chain[axis=y]
        for gy in 0..4 {
            g2.set_sub(None, 21, gy, 1, "iron_block");
        }

        let (st2, _) = g2.compile_into_world(&mut w, "primitives", &opts);
        assert_eq!(st2.slabs, 2);
        assert_eq!(st2.trapdoors, 1);
        assert_eq!(st2.walls, 1);
        assert_eq!(st2.panes, 1);
        assert_eq!(st2.chains, 1);
        assert_eq!(
            w.palette.vis(w.get_id(0, 70, 0)).full_spec,
            "minecraft:sandstone_slab[type=bottom]"
        );
        assert_eq!(
            w.palette.vis(w.get_id(1, 70, 0)).full_spec,
            "minecraft:sandstone_slab[type=top]"
        );
        assert_eq!(
            w.palette.vis(w.get_id(2, 70, 0)).full_spec,
            "minecraft:spruce_trapdoor[facing=north,half=bottom,open=true]"
        );
        assert_eq!(
            w.palette.vis(w.get_id(3, 70, 0)).base_name,
            "stone_brick_wall"
        );
        assert_eq!(
            w.palette.vis(w.get_id(4, 70, 0)).base_name,
            "light_blue_stained_glass_pane"
        );
        assert_eq!(
            w.palette.vis(w.get_id(5, 70, 0)).full_spec,
            "minecraft:iron_chain[axis=y]"
        );

        // 3. Verify chisel-carving into an existing solid stone_bricks wall (merge_existing=true)!
        let sb = w.palette.get_or_insert("stone_bricks");
        w.set_id(0, 80, 0, sb);
        let mut g3 = SubVoxelGrid::new(2, [0, 80, 0]);
        // Carve bottom-east octants (sx=1, sy=0, sz=0..1) -> leaves top-west L => stone_brick_stairs[facing=west,half=top,shape=straight]!
        g3.set_sub(Some(&w), 1, 0, 0, "air");
        g3.set_sub(Some(&w), 1, 0, 1, "air");
        let (st3, _) = g3.compile_into_world(&mut w, "chisel_carve", &opts);
        assert_eq!(st3.stairs, 1);
        assert_eq!(
            w.palette.vis(w.get_id(0, 80, 0)).full_spec,
            "minecraft:stone_brick_stairs[facing=west,half=top,shape=straight]"
        );
    }
}
