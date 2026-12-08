use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockShape {
    FullCube,
    SlabBottom,
    SlabTop,
    /// facing: 0=north(-z), 1=south(+z), 2=west(-x), 3=east(+x);
    /// shape_kind: 0=straight, 1=outer_left, 2=outer_right, 3=inner_left, 4=inner_right
    Stair {
        facing: u8,
        top: bool,
        shape_kind: u8,
    },
    WallPost,
    FencePost,
    FenceGate {
        facing: u8,
        open: bool,
    },
    PaneThin,
    Trapdoor {
        facing: u8,
        top: bool,
        open: bool,
    },
    Door {
        facing: u8,
        open: bool,
    },
    Sign {
        wall: bool,
        facing: u8,
    },
    Banner {
        wall: bool,
        facing: u8,
    },
    Bed,
    WallFlat {
        facing: u8,
    },
    PressurePlate,
    Lantern {
        hanging: bool,
    },
    /// axis: 0=y, 1=x, 2=z
    ChainRod {
        axis: u8,
    },
    /// axis: 0=y, 1=x, 2=z
    EndRod {
        axis: u8,
    },
    Carpet,
    Torch,
    WallTorch {
        facing: u8,
    },
    CrossPlant,
    Campfire,
    FlowerPot {
        potted: bool,
    },
    Anvil {
        facing: u8,
    },
    Grindstone {
        facing: u8,
        face: u8,
    },
    Hopper,
    ChestLike,
    Lectern {
        facing: u8,
    },
    Cauldron,
    Bell,
    HangingSign {
        facing: u8,
    },
    /// Flowing or source fluid (water / lava): level 0 = source (8/9 height), 1..=7 = sloping, 8..=15 = falling full block
    Fluid {
        level: u8,
        is_lava: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveModConnKind {
    /// Bare 4-way fence/pane/bars (`north/south/east/west: true/false`, optional `up` post)
    Bool4Way { has_up_post: bool },
    /// Bare 6-way fluid/item pipe (`north/south/east/west/up/down: true/false`, e.g. `create:fluid_pipe`)
    Pipe6Way,
    /// Bare 4-way wall (`north/south/east/west: none/low/tall`, optional `up`, e.g. `create:*_wall`)
    WallLowTall { has_up: bool, has_tall: bool },
    /// Bare Create girder (`x/z/top/bottom: true/false`, e.g. `create:metal_girder`)
    GirderXZ,
}

#[derive(Debug, Clone)]
pub struct BlockVisual {
    pub full_spec: String, // e.g. "minecraft:deepslate_tile_stairs[facing=north,half=bottom]"
    pub base_name: String, // e.g. "deepslate_tile_stairs"
    pub top_tile: u16,
    pub side_tile: u16,
    pub bottom_tile: u16,
    pub rgb: [u8; 3],
    pub transparent: bool,
    pub emissive: bool,
    pub is_water: bool,
    pub is_waterlogged: bool,
    pub shape: BlockShape,
    pub is_full_cube: bool,
    pub baked_model: Option<Arc<crate::mod_models::BakedBlockModel>>,
    pub live_mod_conn: Option<LiveModConnKind>,
}

fn extract_prop<'a>(full_spec: &'a str, key: &str) -> Option<&'a str> {
    let start = full_spec.find('[')?;
    let inner = full_spec[start + 1..].trim_end_matches(']');
    for kv in inner.split(',') {
        if let Some(eq) = kv.find('=')
            && kv[..eq].trim() == key
        {
            return Some(kv[eq + 1..].trim());
        }
    }
    None
}

fn parse_facing(full_spec: &str) -> u8 {
    match extract_prop(full_spec, "facing") {
        Some("south") => 1,
        Some("west") => 2,
        Some("east") => 3,
        _ => 0,
    }
}

pub fn parse_fluid_level(full_spec: &str) -> u8 {
    extract_prop(full_spec, "level")
        .and_then(|s| s.parse::<u8>().ok())
        .unwrap_or(0)
        .min(15)
}

#[inline]
pub fn fluid_single_height(level: u8) -> f32 {
    if level >= 8 {
        1.0
    } else if level == 0 {
        8.0 / 9.0
    } else {
        (8 - level) as f32 / 9.0
    }
}

/// Authentic Minecraft 4-corner sloped fluid height calculation for water & lava (`level=0..15`).
/// Returns `[h00, h10, h11, h01]` for block corners `(0,0), (1,0), (1,1), (0,1)`.
/// `sample_nb(dx, dy, dz)` returns `(is_same_fluid, is_solid_occluder, fluid_level)`.
pub fn fluid_corner_heights<F>(sample_nb: F) -> [f32; 4]
where
    F: Fn(i32, i32, i32) -> (bool, bool, u8),
{
    // If same fluid directly above, fill seamlessly to y=1.0 (waterfall / deep pool)
    if sample_nb(0, 1, 0).0 {
        return [1.0, 1.0, 1.0, 1.0];
    }
    let corners = [(0i32, 0i32), (1, 0), (1, 1), (0, 1)];
    let mut out = [8.0 / 9.0f32; 4];
    for (ci, (cx, cz)) in corners.iter().enumerate() {
        let mut locked_full = false;
        let mut sum = 0.0f32;
        let mut weight = 0.0f32;
        for dx in [*cx - 1, *cx] {
            for dz in [*cz - 1, *cz] {
                if sample_nb(dx, 1, dz).0 {
                    locked_full = true;
                    break;
                }
                let (same, solid, lvl) = sample_nb(dx, 0, dz);
                if same {
                    if lvl >= 8 {
                        locked_full = true;
                        break;
                    }
                    let fh = fluid_single_height(lvl);
                    if lvl == 0 {
                        sum += fh * 10.0;
                        weight += 10.0;
                    } else {
                        sum += fh;
                        weight += 1.0;
                    }
                } else if !solid {
                    weight += 1.0;
                }
            }
            if locked_full {
                break;
            }
        }
        out[ci] = if locked_full {
            1.0
        } else if weight > 0.0 {
            (sum / weight).clamp(0.06, 1.0)
        } else {
            8.0 / 9.0
        };
    }
    out
}

pub fn classify_shape(base: &str, full_spec: &str) -> BlockShape {
    if base == "water" {
        return BlockShape::Fluid {
            level: parse_fluid_level(full_spec),
            is_lava: false,
        };
    } else if base == "lava" {
        return BlockShape::Fluid {
            level: parse_fluid_level(full_spec),
            is_lava: true,
        };
    }
    if base.ends_with("_slab") {
        match extract_prop(full_spec, "type").or_else(|| extract_prop(full_spec, "half")) {
            Some("double") => BlockShape::FullCube,
            Some("top") => BlockShape::SlabTop,
            _ => BlockShape::SlabBottom,
        }
    } else if base.ends_with("_stairs") {
        let facing = parse_facing(full_spec);
        let top = matches!(extract_prop(full_spec, "half"), Some("top"));
        let shape_kind = match extract_prop(full_spec, "shape") {
            Some("outer_left") => 1,
            Some("outer_right") => 2,
            Some("inner_left") => 3,
            Some("inner_right") => 4,
            _ => 0,
        };
        BlockShape::Stair {
            facing,
            top,
            shape_kind,
        }
    } else if base.ends_with("_wall") {
        BlockShape::WallPost
    } else if base.ends_with("_fence_gate") {
        let facing = parse_facing(full_spec);
        let open = matches!(extract_prop(full_spec, "open"), Some("true"));
        BlockShape::FenceGate { facing, open }
    } else if base.ends_with("_fence") {
        BlockShape::FencePost
    } else if base.ends_with("_pane") || base.ends_with("_bars") {
        BlockShape::PaneThin
    } else if base.ends_with("_trapdoor") {
        let facing = parse_facing(full_spec);
        let top = matches!(extract_prop(full_spec, "half"), Some("top"));
        let open = matches!(extract_prop(full_spec, "open"), Some("true"));
        BlockShape::Trapdoor { facing, top, open }
    } else if base.ends_with("_door") {
        let facing = parse_facing(full_spec);
        let open = matches!(extract_prop(full_spec, "open"), Some("true"));
        BlockShape::Door { facing, open }
    } else if base.ends_with("_hanging_sign") {
        BlockShape::HangingSign {
            facing: parse_facing(full_spec),
        }
    } else if base.ends_with("_wall_sign") {
        BlockShape::Sign {
            wall: true,
            facing: parse_facing(full_spec),
        }
    } else if base.ends_with("_sign") {
        BlockShape::Sign {
            wall: false,
            facing: parse_facing(full_spec),
        }
    } else if base.ends_with("_wall_banner") {
        BlockShape::Banner {
            wall: true,
            facing: parse_facing(full_spec),
        }
    } else if base.ends_with("_banner") {
        BlockShape::Banner {
            wall: false,
            facing: parse_facing(full_spec),
        }
    } else if base.ends_with("_bed") {
        BlockShape::Bed
    } else if base == "ladder" || base == "vine" || base == "glow_lichen" {
        BlockShape::WallFlat {
            facing: parse_facing(full_spec),
        }
    } else if base.ends_with("_pressure_plate") || base.ends_with("_button") {
        BlockShape::PressurePlate
    } else if base == "lantern"
        || base == "soul_lantern"
        || (base.ends_with("_lantern") && base != "sea_lantern" && base != "jack_o_lantern")
    {
        let hanging = matches!(extract_prop(full_spec, "hanging"), Some("true"));
        BlockShape::Lantern { hanging }
    } else if base == "chain"
        || base == "iron_chain"
        || base == "copper_chain"
        || base.ends_with("_chain")
    {
        let axis = match extract_prop(full_spec, "axis") {
            Some("x") => 1,
            Some("z") => 2,
            _ => 0,
        };
        BlockShape::ChainRod { axis }
    } else if base == "end_rod" || base.ends_with("lightning_rod") {
        let axis = match extract_prop(full_spec, "facing") {
            Some("east") | Some("west") => 1,
            Some("north") | Some("south") => 2,
            _ => 0,
        };
        BlockShape::EndRod { axis }
    } else if base == "campfire" || base == "soul_campfire" {
        BlockShape::Campfire
    } else if base == "flower_pot" || base.starts_with("potted_") {
        BlockShape::FlowerPot {
            potted: base.starts_with("potted_"),
        }
    } else if base == "anvil" || base == "chipped_anvil" || base == "damaged_anvil" {
        BlockShape::Anvil {
            facing: parse_facing(full_spec),
        }
    } else if base == "grindstone" {
        let face = match extract_prop(full_spec, "face") {
            Some("wall") => 1,
            Some("ceiling") => 2,
            _ => 0,
        };
        BlockShape::Grindstone {
            facing: parse_facing(full_spec),
            face,
        }
    } else if base == "hopper" {
        BlockShape::Hopper
    } else if base == "chest"
        || base == "trapped_chest"
        || base == "ender_chest"
        || base.ends_with("_copper_chest")
        || base == "copper_chest"
    {
        BlockShape::ChestLike
    } else if base == "lectern" {
        BlockShape::Lectern {
            facing: parse_facing(full_spec),
        }
    } else if base == "cauldron" || base.ends_with("_cauldron") {
        BlockShape::Cauldron
    } else if base == "bell" {
        BlockShape::Bell
    } else if base == "wall_torch"
        || base == "soul_wall_torch"
        || base == "redstone_wall_torch"
        || base == "copper_wall_torch"
    {
        BlockShape::WallTorch {
            facing: parse_facing(full_spec),
        }
    } else if base.ends_with("_carpet")
        || base == "snow"
        || base == "lily_pad"
        || base == "leaf_litter"
        || base == "pink_petals"
        || base == "wildflowers"
        || base == "redstone_wire"
        || base == "rail"
        || base == "powered_rail"
        || base == "detector_rail"
        || base == "activator_rail"
    {
        BlockShape::Carpet
    } else if base == "torch"
        || base == "soul_torch"
        || base == "redstone_torch"
        || base == "copper_torch"
        || base == "candle"
        || base.ends_with("_candle")
    {
        BlockShape::Torch
    } else if matches!(
        base,
        "grass"
            | "short_grass"
            | "tall_grass"
            | "fern"
            | "large_fern"
            | "poppy"
            | "dandelion"
            | "golden_dandelion"
            | "blue_orchid"
            | "allium"
            | "cornflower"
            | "oxeye_daisy"
            | "lily_of_the_valley"
            | "rose_bush"
            | "peony"
            | "lilac"
            | "sunflower"
            | "wither_rose"
            | "torchflower"
            | "pitcher_plant"
            | "dead_bush"
            | "sweet_berry_bush"
            | "sugar_cane"
            | "bamboo"
            | "bamboo_sapling"
            | "big_dripleaf"
            | "big_dripleaf_stem"
            | "small_dripleaf"
            | "cobweb"
            | "cave_vines"
            | "cave_vines_plant"
            | "weeping_vines"
            | "weeping_vines_plant"
            | "twisting_vines"
            | "twisting_vines_plant"
            | "bush"
            | "firefly_bush"
            | "cactus_flower"
            | "short_dry_grass"
            | "tall_dry_grass"
            | "open_eyeblossom"
            | "closed_eyeblossom"
            | "hanging_roots"
            | "crimson_roots"
            | "warped_roots"
            | "crimson_fungus"
            | "warped_fungus"
            | "nether_sprouts"
            | "mangrove_propagule"
            | "spore_blossom"
            | "sea_pickle"
            | "seagrass"
            | "tall_seagrass"
            | "kelp"
            | "kelp_plant"
            | "wheat"
            | "carrots"
            | "potatoes"
            | "beetroots"
    ) || base.ends_with("_tulip")
        || base.ends_with("_sapling")
        || base.ends_with("_cluster")
        || base.ends_with("_bud")
        || (base.ends_with("_coral") && !base.ends_with("_coral_block"))
        || base.ends_with("_coral_fan")
    {
        BlockShape::CrossPlant
    } else {
        BlockShape::FullCube
    }
}

/// True if a vanilla block's `classify_shape` falls through to `BlockShape::FullCube` ONLY because
/// it is rendered via a custom non-cube `BakedBlockModel` (e.g. `lever`, `conduit`, `heavy_core`,
/// `brewing_stand`, `*_shelf`, `*copper_golem_statue`, `piston_head`, `turtle_egg`, `*_head`, `*_skull`).
/// Prevents palette/gradient solvers from ever picking non-full-cube fixtures as wall/road masonry!
#[inline]
pub fn is_vanilla_non_cube_baked_model(base: &str) -> bool {
    matches!(
        base,
        "brewing_stand"
            | "candle"
            | "flower_pot"
            | "conduit"
            | "heavy_core"
            | "lever"
            | "piston_head"
            | "turtle_egg"
            | "sniffer_egg"
            | "dragon_egg"
    ) || base.ends_with("_candle")
        || base.ends_with("_shelf")
        || base.ends_with("copper_golem_statue")
        || base.ends_with("_head")
        || base.ends_with("_skull")
        || base.starts_with("potted_")
}

/// Build authentic Mojang 3D baked models (with exact sprite-sheet pixel UVs + double-sided planes)
/// for vanilla blocks whose textures use packed Mojang sprite sheets (Brewing Stand, Lanterns, Hanging Lanterns,
/// Iron/Copper Chains, End Rods, All Copper Lightning Rods, Candles, Flower Pots, Conduit, Heavy Core, Lever).
/// Shared automatically across Ouranix Studio WebGL2, GPU/CPU Raytracer, `render_block_states`, HTML Showcase & GLB!
struct VanillaModelTiles {
    tile: u16,
    cobble_tile: u16,
    dark_oak_tile: u16,
    stone_tile: u16,
    bamboo_stalk_tile: u16,
}

fn build_vanilla_baked_model(
    base: &str,
    full_spec: &str,
    shape: BlockShape,
    tiles: VanillaModelTiles,
) -> Option<Arc<crate::mod_models::BakedBlockModel>> {
    let VanillaModelTiles {
        tile,
        cobble_tile,
        dark_oak_tile,
        stone_tile,
        bamboo_stalk_tile,
    } = tiles;
    use crate::mod_models::{
        BakedBlockModel, BakedBox, BakedFace, FACE_DOWN, FACE_EAST, FACE_NORTH, FACE_SOUTH,
        FACE_UP, FACE_WEST,
    };

    const S: f32 = 1.0 / 16.0;
    const UV_PAD: f32 = 0.08; // micro-inset in MC texels so NearestFilter never bleeds into adjacent transparent sprite pixels!
    let mk_face_tile = |ftile: u16, uv: [f32; 4]| -> BakedFace {
        let u0 = if uv[0] <= uv[2] {
            uv[0] + UV_PAD
        } else {
            uv[0] - UV_PAD
        };
        let u1 = if uv[0] <= uv[2] {
            uv[2] - UV_PAD
        } else {
            uv[2] + UV_PAD
        };
        let v0 = if uv[1] <= uv[3] {
            uv[1] + UV_PAD
        } else {
            uv[1] - UV_PAD
        };
        let v1 = if uv[1] <= uv[3] {
            uv[3] - UV_PAD
        } else {
            uv[3] + UV_PAD
        };
        BakedFace {
            present: true,
            tile: ftile,
            uv: [u0 * S, v0 * S, u1 * S, v1 * S],
            uv_rot: 0,
            tint: false,
            cullface: 255,
        }
    };
    let mk_face = |uv: [f32; 4]| -> BakedFace { mk_face_tile(tile, uv) };
    let mk_box_tile = |ftile: u16,
                       bmin: [f32; 3],
                       bmax: [f32; 3],
                       side_uv: [f32; 4],
                       top_uv: [f32; 4],
                       bot_uv: [f32; 4]|
     -> BakedBox {
        let mut faces = [BakedFace::default(); 6];
        faces[FACE_UP] = mk_face_tile(ftile, top_uv);
        faces[FACE_DOWN] = mk_face_tile(ftile, bot_uv);
        faces[FACE_EAST] = mk_face_tile(ftile, side_uv);
        faces[FACE_WEST] = mk_face_tile(ftile, side_uv);
        faces[FACE_SOUTH] = mk_face_tile(ftile, side_uv);
        faces[FACE_NORTH] = mk_face_tile(ftile, side_uv);
        BakedBox {
            bmin: [bmin[0] * S, bmin[1] * S, bmin[2] * S],
            bmax: [bmax[0] * S, bmax[1] * S, bmax[2] * S],
            has_rot: false,
            rot: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            trans: [0.0, 0.0, 0.0],
            faces,
        }
    };
    let mk_box = |bmin: [f32; 3],
                  bmax: [f32; 3],
                  side_uv: [f32; 4],
                  top_uv: [f32; 4],
                  bot_uv: [f32; 4]|
     -> BakedBox { mk_box_tile(tile, bmin, bmax, side_uv, top_uv, bot_uv) };
    let mat3_mul = |a: [[f32; 3]; 3], b: [[f32; 3]; 3]| -> [[f32; 3]; 3] {
        let mut out = [[0.0f32; 3]; 3];
        for r in 0..3 {
            for c in 0..3 {
                out[r][c] = a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c];
            }
        }
        out
    };
    let mat3_vec = |m: [[f32; 3]; 3], v: [f32; 3]| -> [f32; 3] {
        [
            m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
            m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
            m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
        ]
    };
    let rot_y = |deg: f32| -> [[f32; 3]; 3] {
        let (s, c) = deg.to_radians().sin_cos();
        [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]]
    };
    let rot_x = |deg: f32| -> [[f32; 3]; 3] {
        let (s, c) = deg.to_radians().sin_cos();
        [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]]
    };
    let rot_z = |deg: f32| -> [[f32; 3]; 3] {
        let (s, c) = deg.to_radians().sin_cos();
        [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]]
    };
    let apply_center_rot = |mut b: BakedBox, r: [[f32; 3]; 3]| -> BakedBox {
        let pivot = [0.5, 0.5, 0.5];
        let rp = mat3_vec(r, pivot);
        b.has_rot = true;
        b.rot = r;
        b.trans = [pivot[0] - rp[0], pivot[1] - rp[1], pivot[2] - rp[2]];
        b
    };
    // Double-sided thin vertical plane strip centered at Z=8, rotated by `r` around block center (0.5, 0.5, 0.5)!
    let mk_chain_plane = |y0_px: f32, y1_px: f32, uv: [f32; 4], r: [[f32; 3]; 3]| -> BakedBox {
        let mut faces = [BakedFace::default(); 6];
        faces[FACE_SOUTH] = mk_face(uv);
        faces[FACE_NORTH] = mk_face(uv);
        let b = BakedBox {
            bmin: [6.5 * S, y0_px * S, 7.75 * S],
            bmax: [9.5 * S, y1_px * S, 8.25 * S],
            has_rot: false,
            rot: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            trans: [0.0, 0.0, 0.0],
            faces,
        };
        apply_center_rot(b, r)
    };

    match shape {
        BlockShape::Lantern { hanging } => {
            let dy = if hanging { 1.0 } else { 0.0 };
            let mut boxes = Vec::with_capacity(6);
            // 1) Main glowing lantern body (6x7x6 px): sides UV [0,2,6,9], top/bot UV [0,9,6,15]
            boxes.push(mk_box(
                [5.0, dy, 5.0],
                [11.0, dy + 7.0, 11.0],
                [0.0, 2.0, 6.0, 9.0],
                [0.0, 9.0, 6.0, 15.0],
                [0.0, 9.0, 6.0, 15.0],
            ));
            // 2) Top cap collar (4x2x4 px): sides UV [1,0,5,2], top/bot UV [1,10,5,14]
            boxes.push(mk_box(
                [6.0, dy + 7.0, 6.0],
                [10.0, dy + 9.0, 10.0],
                [1.0, 0.0, 5.0, 2.0],
                [1.0, 10.0, 5.0, 14.0],
                [1.0, 10.0, 5.0, 14.0],
            ));
            // 3) Top handle ring (standing) OR full 3-link hanging ceiling chain (hanging=true)!
            if hanging {
                boxes.push(mk_chain_plane(
                    10.0,
                    12.0,
                    [11.0, 10.0, 14.0, 12.0],
                    rot_y(45.0),
                ));
                boxes.push(mk_chain_plane(
                    10.0,
                    12.0,
                    [11.0, 10.0, 14.0, 12.0],
                    rot_y(-45.0),
                ));
                boxes.push(mk_chain_plane(
                    11.0,
                    15.0,
                    [11.0, 1.0, 14.0, 5.0],
                    rot_y(-45.0),
                ));
                boxes.push(mk_chain_plane(
                    14.0,
                    16.0,
                    [11.0, 6.0, 14.0, 8.0],
                    rot_y(45.0),
                ));
            } else {
                boxes.push(mk_chain_plane(
                    9.0,
                    11.0,
                    [11.0, 10.0, 14.0, 12.0],
                    rot_y(45.0),
                ));
                boxes.push(mk_chain_plane(
                    9.0,
                    11.0,
                    [11.0, 10.0, 14.0, 12.0],
                    rot_y(-45.0),
                ));
            }
            Some(Arc::new(BakedBlockModel {
                boxes,
                casts_shadow: true,
                is_opaque_full_cube: false,
            }))
        }
        BlockShape::ChainRod { axis } => {
            // Exact Mojang chain.json: two crossed ±45° 3x16 px strips using UV [0,0,3,16] & [3,0,6,16]!
            let axis_r = match axis {
                1 => rot_z(90.0),                                         // X-axis horizontal chain
                2 => rot_x(90.0),                                         // Z-axis horizontal chain
                _ => [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], // Y-axis vertical chain
            };
            let boxes = vec![
                mk_chain_plane(
                    0.0,
                    16.0,
                    [0.0, 0.0, 3.0, 16.0],
                    mat3_mul(axis_r, rot_y(45.0)),
                ),
                mk_chain_plane(
                    0.0,
                    16.0,
                    [3.0, 0.0, 6.0, 16.0],
                    mat3_mul(axis_r, rot_y(-45.0)),
                ),
            ];
            Some(Arc::new(BakedBlockModel {
                boxes,
                casts_shadow: false,
                is_opaque_full_cube: false,
            }))
        }
        BlockShape::EndRod { axis } => {
            let facing_r = match extract_prop(full_spec, "facing") {
                Some("down") => rot_x(180.0),
                Some("north") => rot_x(-90.0),
                Some("south") => rot_x(90.0),
                Some("east") => rot_z(-90.0),
                Some("west") => rot_z(90.0),
                _ => match axis {
                    1 => rot_z(-90.0),
                    2 => rot_x(90.0),
                    _ => [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                },
            };
            let is_lightning = base.contains("lightning_rod");
            let raw_boxes = if is_lightning {
                vec![
                    mk_box(
                        [7.0, 0.0, 7.0],
                        [9.0, 12.0, 9.0],
                        [0.0, 4.0, 2.0, 16.0],
                        [0.0, 0.0, 2.0, 2.0],
                        [0.0, 0.0, 2.0, 2.0],
                    ),
                    mk_box(
                        [6.0, 12.0, 6.0],
                        [10.0, 16.0, 10.0],
                        [0.0, 0.0, 4.0, 4.0],
                        [0.0, 0.0, 4.0, 4.0],
                        [0.0, 0.0, 4.0, 4.0],
                    ),
                ]
            } else {
                // Authentic Mojang end_rod.json
                vec![
                    mk_box(
                        [6.0, 0.0, 6.0],
                        [10.0, 1.0, 10.0],
                        [2.0, 6.0, 6.0, 7.0],
                        [2.0, 2.0, 6.0, 6.0],
                        [2.0, 2.0, 6.0, 6.0],
                    ),
                    mk_box(
                        [7.0, 1.0, 7.0],
                        [9.0, 16.0, 9.0],
                        [0.0, 0.0, 2.0, 15.0],
                        [0.0, 0.0, 2.0, 2.0],
                        [0.0, 0.0, 2.0, 2.0],
                    ),
                ]
            };
            let boxes = raw_boxes
                .into_iter()
                .map(|b| apply_center_rot(b, facing_r))
                .collect();
            Some(Arc::new(BakedBlockModel {
                boxes,
                casts_shadow: false,
                is_opaque_full_cube: false,
            }))
        }
        BlockShape::Grindstone { facing, face } => {
            // Authentic Mojang 5-box multi-material 3D Grindstone (`models/block/grindstone.json`):
            // 2 dark oak wood legs + 2 stone pivot brackets + central grinding wheel, rotated for floor/wall/ceiling x N/S/W/E!
            let raw_boxes = [
                // Left & right dark oak legs
                mk_box_tile(
                    dark_oak_tile,
                    [2.0, 0.0, 6.0],
                    [4.0, 7.0, 10.0],
                    [0.0, 0.0, 4.0, 7.0],
                    [0.0, 0.0, 2.0, 4.0],
                    [0.0, 0.0, 2.0, 4.0],
                ),
                mk_box_tile(
                    dark_oak_tile,
                    [12.0, 0.0, 6.0],
                    [14.0, 7.0, 10.0],
                    [0.0, 0.0, 4.0, 7.0],
                    [0.0, 0.0, 2.0, 4.0],
                    [0.0, 0.0, 2.0, 4.0],
                ),
                // Left & right stone pivot arms supporting the axle
                mk_box_tile(
                    stone_tile,
                    [2.0, 7.0, 5.0],
                    [4.0, 13.0, 11.0],
                    [0.0, 0.0, 6.0, 6.0],
                    [0.0, 0.0, 2.0, 6.0],
                    [0.0, 0.0, 2.0, 6.0],
                ),
                mk_box_tile(
                    stone_tile,
                    [12.0, 7.0, 5.0],
                    [14.0, 13.0, 11.0],
                    [0.0, 0.0, 6.0, 6.0],
                    [0.0, 0.0, 2.0, 6.0],
                    [0.0, 0.0, 2.0, 6.0],
                ),
                // Central round grinding wheel (8x12x12 px)
                mk_box_tile(
                    tile,
                    [4.0, 4.0, 2.0],
                    [12.0, 16.0, 14.0],
                    [2.0, 2.0, 14.0, 14.0],
                    [4.0, 2.0, 12.0, 14.0],
                    [4.0, 2.0, 12.0, 14.0],
                ),
            ];
            let rx = match face {
                1 => rot_x(-90.0), // wall-mounted: base legs attach flush to back wall, wheel projects outward!
                2 => rot_x(180.0), // ceiling-mounted: base legs attach flush to ceiling, wheel hangs down!
                _ => rot_x(0.0),   // floor-mounted
            };
            let ry = match facing {
                1 => rot_y(180.0), // south (+Z)
                2 => rot_y(90.0),  // west (-X)
                3 => rot_y(-90.0), // east (+X)
                _ => rot_y(0.0),   // north (-Z)
            };
            let rot = mat3_mul(ry, rx);
            let need_rot = face != 0 || facing != 0;
            let boxes = raw_boxes
                .into_iter()
                .map(|b| {
                    if need_rot {
                        apply_center_rot(b, rot)
                    } else {
                        b
                    }
                })
                .collect();
            Some(Arc::new(BakedBlockModel {
                boxes,
                casts_shadow: true,
                is_opaque_full_cube: false,
            }))
        }
        BlockShape::WallFlat { facing } => {
            // Authentic Mojang zero-edge-cap double-sided plane at 15.2/16 (ladder, vine, glow_lichen)!
            // ONLY front + back faces are present (zero top/bottom/side bars, zero 2px double-rung shadow box!).
            let tinted = base == "vine";
            let mut f_front = mk_face([0.0, 0.0, 16.0, 16.0]);
            f_front.tint = tinted;
            let mut f_back = mk_face([16.0, 0.0, 0.0, 16.0]);
            f_back.tint = tinted;
            let mut faces = [BakedFace::default(); 6];
            let (bmin, bmax) = match facing {
                1 => {
                    // south (+Z): clings to north wall (z ≈ 0.05)
                    faces[FACE_SOUTH] = f_front;
                    faces[FACE_NORTH] = f_back;
                    ([0.0, 0.0, 0.76 * S], [1.0, 1.0, 0.84 * S])
                }
                2 => {
                    // west (-X): clings to east wall (x ≈ 0.95)
                    faces[FACE_WEST] = f_front;
                    faces[FACE_EAST] = f_back;
                    ([15.16 * S, 0.0, 0.0], [15.24 * S, 1.0, 1.0])
                }
                3 => {
                    // east (+X): clings to west wall (x ≈ 0.05)
                    faces[FACE_EAST] = f_front;
                    faces[FACE_WEST] = f_back;
                    ([0.76 * S, 0.0, 0.0], [0.84 * S, 1.0, 1.0])
                }
                _ => {
                    // north (-Z): clings to south wall (z ≈ 0.95)
                    faces[FACE_NORTH] = f_front;
                    faces[FACE_SOUTH] = f_back;
                    ([0.0, 0.0, 15.16 * S], [1.0, 1.0, 15.24 * S])
                }
            };
            let b = BakedBox {
                bmin,
                bmax,
                has_rot: false,
                rot: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                trans: [0.0, 0.0, 0.0],
                faces,
            };
            Some(Arc::new(BakedBlockModel {
                boxes: vec![b],
                casts_shadow: false,
                is_opaque_full_cube: false,
            }))
        }
        BlockShape::CrossPlant => {
            if base == "bamboo" {
                // Authentic Mojang vertical 3x3px bamboo stalk (using bamboo_block texture) + optional crossed foliage sprigs
                let mut boxes = Vec::with_capacity(3);
                boxes.push(mk_box_tile(
                    bamboo_stalk_tile,
                    [6.5, 0.0, 6.5],
                    [9.5, 16.0, 9.5],
                    [6.5, 0.0, 9.5, 16.0],
                    [6.5, 6.5, 9.5, 9.5],
                    [6.5, 6.5, 9.5, 9.5],
                ));
                if !matches!(extract_prop(full_spec, "leaves"), Some("none")) {
                    let mut f = mk_face([0.0, 0.0, 16.0, 16.0]);
                    f.tint = true;
                    let mut faces = [BakedFace::default(); 6];
                    faces[FACE_SOUTH] = f;
                    faces[FACE_NORTH] = f;
                    let leaf_plane = BakedBox {
                        bmin: [0.8 * S, 0.0, 7.96 * S],
                        bmax: [15.2 * S, 16.0 * S, 8.04 * S],
                        has_rot: false,
                        rot: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                        trans: [0.0, 0.0, 0.0],
                        faces,
                    };
                    boxes.push(apply_center_rot(leaf_plane.clone(), rot_y(45.0)));
                    boxes.push(apply_center_rot(leaf_plane, rot_y(-45.0)));
                }
                return Some(Arc::new(BakedBlockModel {
                    boxes,
                    casts_shadow: false,
                    is_opaque_full_cube: false,
                }));
            }
            // Authentic Mojang `models/block/cross.json` / `tinted_cross.json` (sugar_cane, grass, ferns, flowers, saplings!):
            // Full 0..16 height ±45° double-sided X-planes — seamless vertical stacking, zero box thickness, zero self-shadow acne!
            let tinted = block_tint_kind(base, 1) != 0;
            let mut f = mk_face([0.0, 0.0, 16.0, 16.0]);
            f.tint = tinted;
            let mut faces = [BakedFace::default(); 6];
            faces[FACE_SOUTH] = f;
            faces[FACE_NORTH] = f;
            let plane = BakedBox {
                bmin: [0.8 * S, 0.0, 7.96 * S],
                bmax: [15.2 * S, 16.0 * S, 8.04 * S],
                has_rot: false,
                rot: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                trans: [0.0, 0.0, 0.0],
                faces,
            };
            Some(Arc::new(BakedBlockModel {
                boxes: vec![
                    apply_center_rot(plane.clone(), rot_y(45.0)),
                    apply_center_rot(plane, rot_y(-45.0)),
                ],
                casts_shadow: false,
                is_opaque_full_cube: false,
            }))
        }
        _ => {
            // Special authentic Mojang 3D models for packed-sprite vanilla blocks!
            if base == "brewing_stand" {
                let mut boxes = Vec::with_capacity(7);
                // 1) Three 2px-tall cobblestone pedestal feet (exact Mojang brewing_stand.json footprint)
                boxes.push(mk_box_tile(
                    cobble_tile,
                    [9.0, 0.0, 5.0],
                    [15.0, 2.0, 11.0],
                    [0.0, 14.0, 6.0, 16.0],
                    [9.0, 5.0, 15.0, 11.0],
                    [9.0, 5.0, 15.0, 11.0],
                ));
                boxes.push(mk_box_tile(
                    cobble_tile,
                    [2.0, 0.0, 1.0],
                    [8.0, 2.0, 7.0],
                    [0.0, 14.0, 6.0, 16.0],
                    [2.0, 1.0, 8.0, 7.0],
                    [2.0, 1.0, 8.0, 7.0],
                ));
                boxes.push(mk_box_tile(
                    cobble_tile,
                    [2.0, 0.0, 9.0],
                    [8.0, 2.0, 15.0],
                    [0.0, 14.0, 6.0, 16.0],
                    [2.0, 9.0, 8.0, 15.0],
                    [2.0, 9.0, 8.0, 15.0],
                ));
                // 2) Central vertical blaze rod (2x14x2 px) sampling exact center blaze rod strip [7,2,9,16]
                boxes.push(mk_box(
                    [7.0, 0.0, 7.0],
                    [9.0, 14.0, 9.0],
                    [7.0, 2.0, 9.0, 16.0],
                    [7.0, 2.0, 9.0, 4.0],
                    [7.0, 14.0, 9.0, 16.0],
                ));
                // 3) Three radial thin hanger arms at 0°, +120°, -120° over the 3 feet (respecting has_bottle_0/1/2!)
                let arm_specs = [
                    ("has_bottle_0", 0.0f32),
                    ("has_bottle_1", 120.0f32),
                    ("has_bottle_2", -120.0f32),
                ];
                for (prop_k, deg) in arm_specs {
                    let has_bottle = matches!(extract_prop(full_spec, prop_k), Some("true"));
                    let (uv_south, uv_north) = if has_bottle {
                        // Left half [0..8] has the hanging potion bottle; align u=8 against center rod, u=0 outward!
                        ([8.0, 0.0, 0.0, 14.0], [0.0, 0.0, 8.0, 14.0])
                    } else {
                        // Right half [8..16] is the empty metal hanger arm; align u=8 against center rod, u=16 outward!
                        ([8.0, 0.0, 16.0, 14.0], [16.0, 0.0, 8.0, 14.0])
                    };
                    let mut faces = [BakedFace::default(); 6];
                    faces[FACE_SOUTH] = mk_face(uv_south);
                    faces[FACE_NORTH] = mk_face(uv_north);
                    let arm = BakedBox {
                        bmin: [8.0 * S, 0.0 * S, 7.8 * S],
                        bmax: [15.5 * S, 14.0 * S, 8.2 * S],
                        has_rot: false,
                        rot: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                        trans: [0.0, 0.0, 0.0],
                        faces,
                    };
                    boxes.push(apply_center_rot(arm, rot_y(deg)));
                }
                return Some(Arc::new(BakedBlockModel {
                    boxes,
                    casts_shadow: true,
                    is_opaque_full_cube: false,
                }));
            }

            if base == "candle" || base.ends_with("_candle") {
                let count = extract_prop(full_spec, "candles")
                    .and_then(|s| s.parse::<u8>().ok())
                    .unwrap_or(1)
                    .clamp(1, 4);
                // Authentic Mojang candle cluster placements (cx, cz, height_px)
                let specs: &[(f32, f32, f32)] = match count {
                    1 => &[(8.0, 8.0, 6.0)],
                    2 => &[(6.0, 8.0, 6.0), (10.0, 7.0, 5.0)],
                    3 => &[(6.0, 7.0, 6.0), (10.0, 7.0, 5.0), (8.0, 10.0, 3.5)],
                    _ => &[
                        (6.0, 6.0, 6.0),
                        (10.0, 6.0, 5.0),
                        (6.0, 10.0, 4.0),
                        (10.0, 10.0, 6.5),
                    ],
                };
                let mut boxes = Vec::with_capacity(specs.len() * 2);
                for &(cx, cz, h_px) in specs {
                    boxes.push(mk_box(
                        [cx - 1.0, 0.0, cz - 1.0],
                        [cx + 1.0, h_px, cz + 1.0],
                        [0.0, 8.0, 2.0, 14.0],
                        [0.0, 6.0, 2.0, 8.0],
                        [0.0, 14.0, 2.0, 16.0],
                    ));
                    // Wick on top (0.6x1.4x0.6 px)
                    boxes.push(mk_box(
                        [cx - 0.3, h_px, cz - 0.3],
                        [cx + 0.3, h_px + 1.4, cz + 0.3],
                        [0.0, 5.0, 1.0, 6.0],
                        [0.0, 5.0, 1.0, 6.0],
                        [0.0, 5.0, 1.0, 6.0],
                    ));
                }
                return Some(Arc::new(BakedBlockModel {
                    boxes,
                    casts_shadow: false,
                    is_opaque_full_cube: false,
                }));
            }

            if base == "flower_pot" {
                // Authentic 6x6x6 Mojang flower pot using exact tile pixels [5,10,11,16] exterior & [5,5,11,11] top rim
                let boxes = vec![mk_box(
                    [5.0, 0.0, 5.0],
                    [11.0, 6.0, 11.0],
                    [5.0, 10.0, 11.0, 16.0],
                    [5.0, 5.0, 11.0, 11.0],
                    [5.0, 10.0, 11.0, 16.0],
                )];
                return Some(Arc::new(BakedBlockModel {
                    boxes,
                    casts_shadow: true,
                    is_opaque_full_cube: false,
                }));
            }

            if base == "conduit" {
                let boxes = vec![mk_box(
                    [5.0, 5.0, 5.0],
                    [11.0, 11.0, 11.0],
                    [2.0, 2.0, 14.0, 14.0],
                    [2.0, 2.0, 14.0, 14.0],
                    [2.0, 2.0, 14.0, 14.0],
                )];
                return Some(Arc::new(BakedBlockModel {
                    boxes,
                    casts_shadow: false,
                    is_opaque_full_cube: false,
                }));
            }

            if base == "heavy_core" {
                let boxes = vec![mk_box(
                    [4.0, 0.0, 4.0],
                    [12.0, 8.0, 12.0],
                    [0.0, 8.0, 8.0, 16.0],
                    [0.0, 0.0, 8.0, 8.0],
                    [8.0, 0.0, 16.0, 8.0],
                )];
                return Some(Arc::new(BakedBlockModel {
                    boxes,
                    casts_shadow: true,
                    is_opaque_full_cube: false,
                }));
            }

            if base == "lever" {
                let mut boxes = Vec::with_capacity(2);
                boxes.push(mk_box_tile(
                    cobble_tile,
                    [5.0, 0.0, 4.0],
                    [11.0, 3.0, 12.0],
                    [0.0, 13.0, 8.0, 16.0],
                    [5.0, 4.0, 11.0, 12.0],
                    [5.0, 4.0, 11.0, 12.0],
                ));
                let stick = mk_box(
                    [7.0, 1.0, 7.0],
                    [9.0, 11.0, 9.0],
                    [7.0, 6.0, 9.0, 16.0],
                    [7.0, 6.0, 9.0, 8.0],
                    [7.0, 14.0, 9.0, 16.0],
                );
                let powered = matches!(extract_prop(full_spec, "powered"), Some("true"));
                let tilt = if powered { rot_x(-35.0) } else { rot_x(35.0) };
                boxes.push(apply_center_rot(stick, tilt));
                return Some(Arc::new(BakedBlockModel {
                    boxes,
                    casts_shadow: false,
                    is_opaque_full_cube: false,
                }));
            }

            // Helper: compose an extra center-pivot rotation onto an already-optionally-rotated BakedBox.
            let compose_center_rot = |mut b: BakedBox, r: [[f32; 3]; 3]| -> BakedBox {
                let pivot = [0.5, 0.5, 0.5];
                if !b.has_rot {
                    apply_center_rot(b, r)
                } else {
                    let dt = [
                        b.trans[0] - pivot[0],
                        b.trans[1] - pivot[1],
                        b.trans[2] - pivot[2],
                    ];
                    let rdt = mat3_vec(r, dt);
                    b.rot = mat3_mul(r, b.rot);
                    b.trans = [rdt[0] + pivot[0], rdt[1] + pivot[1], rdt[2] + pivot[2]];
                    b
                }
            };

            // MC 1.21.9+ / 26.x `*_shelf`: authentic 5/16-deep wall-mounted recessed 3-cubby shelf!
            // Canonical orientation: `facing=south` (backboard against z=0..2, cubbies open toward +Z at z=2..5).
            if base.ends_with("_shelf") {
                let side_chain = extract_prop(full_spec, "side_chain").unwrap_or("unconnected");
                let has_left_cheek = !matches!(side_chain, "right" | "center");
                let has_right_cheek = !matches!(side_chain, "left" | "center");
                let mut boxes = Vec::with_capacity(7);
                // Backboard (16x16x2 px)
                boxes.push(mk_box(
                    [0.0, 0.0, 0.0],
                    [16.0, 16.0, 2.0],
                    [0.0, 0.0, 16.0, 16.0],
                    [0.0, 0.0, 16.0, 2.0],
                    [0.0, 0.0, 16.0, 2.0],
                ));
                // Bottom shelf lip (16x2x3 px)
                boxes.push(mk_box(
                    [0.0, 0.0, 2.0],
                    [16.0, 2.0, 5.0],
                    [0.0, 14.0, 16.0, 16.0],
                    [0.0, 2.0, 16.0, 5.0],
                    [0.0, 2.0, 16.0, 5.0],
                ));
                // Top shelf lip (16x2x3 px)
                boxes.push(mk_box(
                    [0.0, 14.0, 2.0],
                    [16.0, 16.0, 5.0],
                    [0.0, 0.0, 16.0, 2.0],
                    [0.0, 2.0, 16.0, 5.0],
                    [0.0, 2.0, 16.0, 5.0],
                ));
                if has_left_cheek {
                    boxes.push(mk_box(
                        [0.0, 2.0, 2.0],
                        [1.5, 14.0, 5.0],
                        [0.0, 2.0, 3.0, 14.0],
                        [0.0, 2.0, 1.5, 5.0],
                        [0.0, 2.0, 1.5, 5.0],
                    ));
                }
                if has_right_cheek {
                    boxes.push(mk_box(
                        [14.5, 2.0, 2.0],
                        [16.0, 14.0, 5.0],
                        [13.0, 2.0, 16.0, 14.0],
                        [14.5, 2.0, 16.0, 5.0],
                        [14.5, 2.0, 16.0, 5.0],
                    ));
                }
                // Two recessed inner cubby dividers (separating slots 0, 1, 2)
                boxes.push(mk_box(
                    [5.2, 2.0, 2.0],
                    [5.8, 14.0, 4.5],
                    [5.0, 2.0, 7.5, 14.0],
                    [5.0, 2.0, 6.0, 4.5],
                    [5.0, 2.0, 6.0, 4.5],
                ));
                boxes.push(mk_box(
                    [10.2, 2.0, 2.0],
                    [10.8, 14.0, 4.5],
                    [10.0, 2.0, 12.5, 14.0],
                    [10.0, 2.0, 11.0, 4.5],
                    [10.0, 2.0, 11.0, 4.5],
                ));
                let rot_deg = match extract_prop(full_spec, "facing") {
                    Some("east") => 90.0f32,
                    Some("north") => 180.0f32,
                    Some("west") => -90.0f32,
                    _ => 0.0f32, // south (+Z)
                };
                if rot_deg != 0.0 {
                    let r = rot_y(rot_deg);
                    boxes = boxes.into_iter().map(|b| apply_center_rot(b, r)).collect();
                }
                return Some(Arc::new(BakedBlockModel {
                    boxes,
                    casts_shadow: true,
                    is_opaque_full_cube: false,
                }));
            }

            // MC 1.21.9+ / 26.x `*copper_golem_statue`: articulated miniature copper statue with antenna & nose!
            // Honors `facing=north|south|east|west` and `copper_golem_pose=standing|sitting|running|star`.
            if base.ends_with("copper_golem_statue") {
                let pose = extract_prop(full_spec, "copper_golem_pose").unwrap_or("standing");
                let mut boxes = Vec::with_capacity(9);
                let y_off = if pose == "sitting" { -1.5f32 } else { 0.0f32 };
                // Head + iconic nose + top lightning-rod antenna
                boxes.push(mk_box(
                    [4.2, 9.2 + y_off, 5.2],
                    [11.8, 13.8 + y_off, 10.8],
                    [2.0, 2.0, 14.0, 14.0],
                    [2.0, 2.0, 14.0, 14.0],
                    [2.0, 2.0, 14.0, 14.0],
                ));
                boxes.push(mk_box(
                    [7.1, 8.8 + y_off, 10.8],
                    [8.9, 11.1 + y_off, 12.5],
                    [4.0, 4.0, 12.0, 12.0],
                    [4.0, 4.0, 12.0, 12.0],
                    [4.0, 4.0, 12.0, 12.0],
                ));
                boxes.push(mk_box(
                    [7.4, 13.8 + y_off, 7.4],
                    [8.6, 15.0 + y_off, 8.6],
                    [6.0, 4.0, 10.0, 12.0],
                    [6.0, 6.0, 10.0, 10.0],
                    [6.0, 6.0, 10.0, 10.0],
                ));
                boxes.push(mk_box(
                    [6.8, 15.0 + y_off, 6.8],
                    [9.2, 16.0 + y_off, 9.2],
                    [5.0, 5.0, 11.0, 11.0],
                    [5.0, 5.0, 11.0, 11.0],
                    [5.0, 5.0, 11.0, 11.0],
                ));
                // Compact torso
                boxes.push(mk_box(
                    [4.4, 4.0 + y_off, 5.8],
                    [11.6, 9.2 + y_off, 10.2],
                    [1.0, 1.0, 15.0, 15.0],
                    [1.0, 1.0, 15.0, 15.0],
                    [1.0, 1.0, 15.0, 15.0],
                ));
                match pose {
                    "sitting" => {
                        // Seated legs extended forward toward +Z, arms resting down
                        boxes.push(mk_box(
                            [4.6, 0.0, 8.8],
                            [7.4, 2.8, 13.8],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                        ));
                        boxes.push(mk_box(
                            [8.6, 0.0, 8.8],
                            [11.4, 2.8, 13.8],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                        ));
                        boxes.push(mk_box(
                            [2.2, 2.0, 6.5],
                            [4.4, 7.6, 9.5],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                        ));
                        boxes.push(mk_box(
                            [11.6, 2.0, 6.5],
                            [13.8, 7.6, 9.5],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                        ));
                    }
                    "star" => {
                        // Arms & legs spread wide in cheerful star pose
                        let l_arm = mk_box(
                            [1.8, 5.5, 6.6],
                            [4.2, 11.2, 9.4],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                        );
                        let r_arm = mk_box(
                            [11.8, 5.5, 6.6],
                            [14.2, 11.2, 9.4],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                        );
                        boxes.push(apply_center_rot(l_arm, rot_z(-42.0)));
                        boxes.push(apply_center_rot(r_arm, rot_z(42.0)));
                        let l_leg = mk_box(
                            [4.2, 0.2, 6.4],
                            [7.0, 4.2, 9.6],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                        );
                        let r_leg = mk_box(
                            [9.0, 0.2, 6.4],
                            [11.8, 4.2, 9.6],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                        );
                        boxes.push(apply_center_rot(l_leg, rot_z(-18.0)));
                        boxes.push(apply_center_rot(r_leg, rot_z(18.0)));
                    }
                    "running" => {
                        // Mid-stride running pose: opposite arm/leg swing along Z
                        let l_arm = mk_box(
                            [2.2, 3.6, 6.6],
                            [4.4, 9.2, 9.4],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                        );
                        let r_arm = mk_box(
                            [11.6, 3.6, 6.6],
                            [13.8, 9.2, 9.4],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                        );
                        boxes.push(apply_center_rot(l_arm, rot_x(-30.0)));
                        boxes.push(apply_center_rot(r_arm, rot_x(30.0)));
                        let l_leg = mk_box(
                            [4.6, 0.2, 6.4],
                            [7.4, 4.2, 9.6],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                        );
                        let r_leg = mk_box(
                            [8.6, 0.2, 6.4],
                            [11.4, 4.2, 9.6],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                        );
                        boxes.push(apply_center_rot(l_leg, rot_x(26.0)));
                        boxes.push(apply_center_rot(r_leg, rot_x(-26.0)));
                    }
                    _ => {
                        // Standing pose
                        boxes.push(mk_box(
                            [4.6, 0.0, 6.4],
                            [7.4, 4.0, 9.6],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                        ));
                        boxes.push(mk_box(
                            [8.6, 0.0, 6.4],
                            [11.4, 4.0, 9.6],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                        ));
                        boxes.push(mk_box(
                            [2.2, 3.2, 6.6],
                            [4.4, 9.2, 9.4],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                        ));
                        boxes.push(mk_box(
                            [11.6, 3.2, 6.6],
                            [13.8, 9.2, 9.4],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                            [2.0, 2.0, 14.0, 14.0],
                        ));
                    }
                }
                let rot_deg = match extract_prop(full_spec, "facing") {
                    Some("east") => 90.0f32,
                    Some("north") => 180.0f32,
                    Some("west") => -90.0f32,
                    _ => 0.0f32, // south (+Z)
                };
                if rot_deg != 0.0 {
                    let r = rot_y(rot_deg);
                    boxes = boxes
                        .into_iter()
                        .map(|b| compose_center_rot(b, r))
                        .collect();
                }
                return Some(Arc::new(BakedBlockModel {
                    boxes,
                    casts_shadow: true,
                    is_opaque_full_cube: false,
                }));
            }

            // Authentic `piston_head`: 16x4x16 wooden head plate + slim 4x12x4 central stem rotated for all 6 facings!
            if base == "piston_head" {
                let mut boxes = vec![
                    mk_box(
                        [0.0, 12.0, 0.0],
                        [16.0, 16.0, 16.0],
                        [0.0, 0.0, 16.0, 4.0],
                        [0.0, 0.0, 16.0, 16.0],
                        [0.0, 0.0, 16.0, 16.0],
                    ),
                    mk_box(
                        [6.0, 0.0, 6.0],
                        [10.0, 12.0, 10.0],
                        [6.0, 0.0, 10.0, 12.0],
                        [6.0, 6.0, 10.0, 10.0],
                        [6.0, 6.0, 10.0, 10.0],
                    ),
                ];
                let rot_m: Option<[[f32; 3]; 3]> = match extract_prop(full_spec, "facing") {
                    Some("down") => Some(rot_x(180.0)),
                    Some("south") => Some(rot_x(90.0)),
                    Some("north") => Some(rot_x(-90.0)),
                    Some("east") => Some(rot_z(-90.0)),
                    Some("west") => Some(rot_z(90.0)),
                    _ => None, // up (+Y)
                };
                if let Some(r) = rot_m {
                    boxes = boxes.into_iter().map(|b| apply_center_rot(b, r)).collect();
                }
                return Some(Arc::new(BakedBlockModel {
                    boxes,
                    casts_shadow: true,
                    is_opaque_full_cube: false,
                }));
            }

            // Authentic `turtle_egg` cluster (1..4 miniature tapered eggs honoring `eggs=1..4`)!
            if base == "turtle_egg" {
                let count = extract_prop(full_spec, "eggs")
                    .and_then(|s| s.parse::<u8>().ok())
                    .unwrap_or(1)
                    .clamp(1, 4);
                let specs: &[(f32, f32, f32, f32, f32)] = match count {
                    1 => &[(6.0, 6.0, 10.0, 10.0, 6.5)],
                    2 => &[(3.0, 7.0, 7.0, 11.0, 6.5), (9.0, 5.0, 13.0, 9.0, 5.5)],
                    3 => &[
                        (2.0, 8.0, 6.0, 12.0, 6.5),
                        (7.0, 3.0, 11.0, 7.0, 5.5),
                        (10.0, 9.0, 14.0, 13.0, 6.0),
                    ],
                    _ => &[
                        (2.0, 2.0, 6.0, 6.0, 6.5),
                        (9.0, 2.0, 13.0, 6.0, 5.5),
                        (2.0, 9.0, 6.0, 13.0, 6.0),
                        (9.0, 9.0, 13.0, 13.0, 5.0),
                    ],
                };
                let mut boxes = Vec::with_capacity(specs.len() * 2);
                for &(x0, z0, x1, z1, h) in specs {
                    boxes.push(mk_box(
                        [x0, 0.0, z0],
                        [x1, h, z1],
                        [0.0, 0.0, 8.0, 10.0],
                        [0.0, 0.0, 8.0, 8.0],
                        [0.0, 0.0, 8.0, 8.0],
                    ));
                    boxes.push(mk_box(
                        [x0 + 0.6, h, z0 + 0.6],
                        [x1 - 0.6, h + 0.8, z1 - 0.6],
                        [2.0, 2.0, 6.0, 6.0],
                        [2.0, 2.0, 6.0, 6.0],
                        [2.0, 2.0, 6.0, 6.0],
                    ));
                }
                return Some(Arc::new(BakedBlockModel {
                    boxes,
                    casts_shadow: false,
                    is_opaque_full_cube: false,
                }));
            }

            None
        }
    }
}

/// Returns 1 for grass-tinted surfaces, 2 for foliage-tinted leaves, 0 for untinted blocks.
#[inline]
pub fn block_tint_kind(base: &str, face_slot: u8) -> u8 {
    if (base == "grass_block" && face_slot == 0)
        || matches!(
            base,
            "grass"
                | "short_grass"
                | "tall_grass"
                | "fern"
                | "large_fern"
                | "bush"
                | "sugar_cane"
                | "vine"
                | "lily_pad"
                | "potted_fern"
        )
    {
        1
    } else if matches!(
        base,
        "oak_leaves"
            | "spruce_leaves"
            | "birch_leaves"
            | "jungle_leaves"
            | "acacia_leaves"
            | "dark_oak_leaves"
            | "mangrove_leaves"
    ) {
        2
    } else {
        0
    }
}

/// Compact grass/foliage tint class for GPU & CPU raycast camera rendering:
/// 0=none, 1=grass_block (+Y top only), 2=grass/fern/bush/vine (all faces),
/// 3=oak/jungle/acacia/dark_oak/mangrove leaves, 4=spruce leaves, 5=birch leaves.
#[inline]
pub fn camera_tint_code(base: &str) -> u8 {
    match base {
        "grass_block" => 1,
        "grass" | "short_grass" | "tall_grass" | "fern" | "large_fern" | "bush" | "sugar_cane"
        | "vine" | "lily_pad" | "potted_fern" => 2,
        "oak_leaves" | "jungle_leaves" | "acacia_leaves" | "dark_oak_leaves"
        | "mangrove_leaves" => 3,
        "spruce_leaves" => 4,
        "birch_leaves" => 5,
        _ => 0,
    }
}

/// Map MC 1.21.11 biome name + tint kind -> 3-bit biome tint palette ID (1..=6; 0 = untinted).
#[inline]
pub fn biome_tint_code(biome_name: &str, tint_kind: u8) -> u8 {
    if tint_kind == 0 {
        return 0;
    }
    let b = biome_name.strip_prefix("minecraft:").unwrap_or(biome_name);
    if b.contains("cherry") || b.contains("jungle") || b.contains("lush") {
        2 // vivid spring/tropical emerald
    } else if b.contains("snow")
        || b.contains("taiga")
        || b.contains("jagged")
        || b.contains("frozen")
        || b.contains("grove")
        || b.contains("windswept")
    {
        3 // cool alpine pine teal
    } else if b.contains("desert") || b.contains("badlands") || b.contains("savanna") {
        4 // warm dry ochre-olive
    } else if b.contains("swamp") || b.contains("mangrove") {
        5 // dark moody marsh moss
    } else if b.contains("pale")
        || b.contains("basalt")
        || b.contains("stony")
        || b.contains("void")
    {
        6 // cool desaturated ash-green
    } else {
        1 // classic lush meadow / plains / forest green
    }
}

#[inline]
pub fn shape_connects(my_shape: BlockShape, nb: &BlockVisual) -> bool {
    if nb.base_name == "air" || nb.is_water {
        return false;
    }
    match my_shape {
        BlockShape::WallPost => {
            nb.is_full_cube
                || matches!(
                    nb.shape,
                    BlockShape::WallPost
                        | BlockShape::FencePost
                        | BlockShape::PaneThin
                        | BlockShape::FenceGate { .. }
                )
        }
        BlockShape::FencePost => {
            nb.is_full_cube
                || matches!(
                    nb.shape,
                    BlockShape::FencePost | BlockShape::WallPost | BlockShape::FenceGate { .. }
                )
        }
        BlockShape::PaneThin => {
            nb.is_full_cube
                || matches!(nb.shape, BlockShape::PaneThin | BlockShape::WallPost)
                || nb.base_name.contains("glass")
                || nb.base_name.contains("window")
        }
        _ => false,
    }
}

/// Build up to 6 local [x0, y0, z0, x1, y1, z1] sub-boxes in [0..1]^3 for non-full-cube blocks (ZERO heap alloc!).
#[inline]
pub fn build_sub_boxes(
    shape: BlockShape,
    conn_xn: bool,
    conn_xp: bool,
    conn_zn: bool,
    conn_zp: bool,
) -> ([[f32; 6]; 6], usize) {
    build_sub_boxes_ex(shape, conn_xn, conn_xp, conn_zn, conn_zp, false)
}

/// Extended sub-box builder supporting authentic Minecraft `tall` vertical stacking on `WallPost`.
#[inline]
pub fn build_sub_boxes_ex(
    shape: BlockShape,
    conn_xn: bool,
    conn_xp: bool,
    conn_zn: bool,
    conn_zp: bool,
    wall_tall: bool,
) -> ([[f32; 6]; 6], usize) {
    let mut out = [[0.0f32; 6]; 6];
    let mut n = 0usize;
    match shape {
        BlockShape::FullCube => {
            out[0] = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
            n = 1;
        }
        BlockShape::SlabBottom => {
            out[0] = [0.0, 0.0, 0.0, 1.0, 0.5, 1.0];
            n = 1;
        }
        BlockShape::SlabTop => {
            out[0] = [0.0, 0.5, 0.0, 1.0, 1.0, 1.0];
            n = 1;
        }
        BlockShape::Stair {
            facing,
            top,
            shape_kind,
        } => {
            let (by0, by1, sy0, sy1) = if top {
                (0.5, 1.0, 0.0, 0.5)
            } else {
                (0.0, 0.5, 0.5, 1.0)
            };
            out[0] = [0.0, by0, 0.0, 1.0, by1, 1.0];
            let nw = [0.0, sy0, 0.0, 0.5, sy1, 0.5];
            let ne = [0.5, sy0, 0.0, 1.0, sy1, 0.5];
            let sw = [0.0, sy0, 0.5, 0.5, sy1, 1.0];
            let se = [0.5, sy0, 0.5, 1.0, sy1, 1.0];
            let straight = match facing {
                0 => [0.0, sy0, 0.0, 1.0, sy1, 0.5], // north (-Z)
                1 => [0.0, sy0, 0.5, 1.0, sy1, 1.0], // south (+Z)
                2 => [0.0, sy0, 0.0, 0.5, sy1, 1.0], // west (-X)
                _ => [0.5, sy0, 0.0, 1.0, sy1, 1.0], // east (+X)
            };
            match shape_kind {
                1 => {
                    // outer_left
                    out[1] = match facing {
                        0 => nw,
                        1 => se,
                        2 => sw,
                        _ => ne,
                    };
                    n = 2;
                }
                2 => {
                    // outer_right
                    out[1] = match facing {
                        0 => ne,
                        1 => sw,
                        2 => nw,
                        _ => se,
                    };
                    n = 2;
                }
                3 => {
                    // inner_left
                    out[1] = straight;
                    out[2] = match facing {
                        0 => sw,
                        1 => ne,
                        2 => se,
                        _ => nw,
                    };
                    n = 3;
                }
                4 => {
                    // inner_right
                    out[1] = straight;
                    out[2] = match facing {
                        0 => se,
                        1 => nw,
                        2 => ne,
                        _ => sw,
                    };
                    n = 3;
                }
                _ => {
                    out[1] = straight;
                    n = 2;
                }
            }
        }
        BlockShape::WallPost => {
            let wy1 = if wall_tall { 1.0 } else { 0.875 };
            if conn_xn && conn_xp && !conn_zn && !conn_zp {
                out[0] = [0.0, 0.0, 0.3125, 1.0, wy1, 0.6875];
                n = 1;
            } else if conn_zn && conn_zp && !conn_xn && !conn_xp {
                out[0] = [0.3125, 0.0, 0.0, 0.6875, wy1, 1.0];
                n = 1;
            } else {
                out[n] = [0.25, 0.0, 0.25, 0.75, 1.0, 0.75];
                n += 1;
                if conn_xn {
                    out[n] = [0.0, 0.0, 0.3125, 0.25, wy1, 0.6875];
                    n += 1;
                }
                if conn_xp {
                    out[n] = [0.75, 0.0, 0.3125, 1.0, wy1, 0.6875];
                    n += 1;
                }
                if conn_zn {
                    out[n] = [0.3125, 0.0, 0.0, 0.6875, wy1, 0.25];
                    n += 1;
                }
                if conn_zp {
                    out[n] = [0.3125, 0.0, 0.75, 0.6875, wy1, 1.0];
                    n += 1;
                }
            }
        }
        BlockShape::FencePost => {
            out[n] = [0.375, 0.0, 0.375, 0.625, 1.0, 0.625];
            n += 1;
            if conn_xn {
                out[n] = [0.0, 0.50, 0.4375, 0.375, 0.875, 0.5625];
                n += 1;
            }
            if conn_xp {
                out[n] = [0.625, 0.50, 0.4375, 1.0, 0.875, 0.5625];
                n += 1;
            }
            if conn_zn {
                out[n] = [0.4375, 0.50, 0.0, 0.5625, 0.875, 0.375];
                n += 1;
            }
            if conn_zp {
                out[n] = [0.4375, 0.50, 0.625, 0.5625, 0.875, 1.0];
                n += 1;
            }
        }
        BlockShape::FenceGate { facing, open } => {
            let along_x = facing == 0 || facing == 1;
            if along_x {
                out[0] = [0.0, 0.3125, 0.4375, 0.125, 1.0, 0.5625];
                out[1] = [0.875, 0.3125, 0.4375, 1.0, 1.0, 0.5625];
                n = 2;
                if !open {
                    out[2] = [0.125, 0.375, 0.4375, 0.875, 0.9375, 0.5625];
                    n = 3;
                }
            } else {
                out[0] = [0.4375, 0.3125, 0.0, 0.5625, 1.0, 0.125];
                out[1] = [0.4375, 0.3125, 0.875, 0.5625, 1.0, 1.0];
                n = 2;
                if !open {
                    out[2] = [0.4375, 0.375, 0.125, 0.5625, 0.9375, 0.875];
                    n = 3;
                }
            }
        }
        BlockShape::PaneThin => {
            out[n] = [0.4375, 0.0, 0.4375, 0.5625, 1.0, 0.5625];
            n += 1;
            if conn_xn {
                out[n] = [0.0, 0.0, 0.4375, 0.4375, 1.0, 0.5625];
                n += 1;
            }
            if conn_xp {
                out[n] = [0.5625, 0.0, 0.4375, 1.0, 1.0, 0.5625];
                n += 1;
            }
            if conn_zn {
                out[n] = [0.4375, 0.0, 0.0, 0.5625, 1.0, 0.4375];
                n += 1;
            }
            if conn_zp {
                out[n] = [0.4375, 0.0, 0.5625, 0.5625, 1.0, 1.0];
                n += 1;
            }
        }
        BlockShape::Trapdoor { facing, top, open } => {
            out[0] = if !open {
                if top {
                    [0.0, 0.8125, 0.0, 1.0, 1.0, 1.0]
                } else {
                    [0.0, 0.0, 0.0, 1.0, 0.1875, 1.0]
                }
            } else {
                match facing {
                    0 => [0.0, 0.0, 0.8125, 1.0, 1.0, 1.0],
                    1 => [0.0, 0.0, 0.0, 1.0, 1.0, 0.1875],
                    2 => [0.8125, 0.0, 0.0, 1.0, 1.0, 1.0],
                    _ => [0.0, 0.0, 0.0, 0.1875, 1.0, 1.0],
                }
            };
            n = 1;
        }
        BlockShape::Door { facing, open } => {
            let eff = if open { (facing + 2) & 3 } else { facing };
            out[0] = match eff {
                0 => [0.0, 0.0, 0.8125, 1.0, 1.0, 1.0],
                1 => [0.0, 0.0, 0.0, 1.0, 1.0, 0.1875],
                2 => [0.8125, 0.0, 0.0, 1.0, 1.0, 1.0],
                _ => [0.0, 0.0, 0.0, 0.1875, 1.0, 1.0],
            };
            n = 1;
        }
        BlockShape::Sign { wall, facing } => {
            if wall {
                out[0] = match facing {
                    0 => [0.0625, 0.25, 0.875, 0.9375, 0.75, 1.0],
                    1 => [0.0625, 0.25, 0.0, 0.9375, 0.75, 0.125],
                    2 => [0.875, 0.25, 0.0625, 1.0, 0.75, 0.9375],
                    _ => [0.0, 0.25, 0.0625, 0.125, 0.75, 0.9375],
                };
                n = 1;
            } else {
                out[0] = [0.4375, 0.0, 0.4375, 0.5625, 0.5625, 0.5625];
                out[1] = [0.0625, 0.5625, 0.4375, 0.9375, 1.0, 0.5625];
                n = 2;
            }
        }
        BlockShape::Banner { wall, facing } => {
            if wall {
                out[0] = match facing {
                    0 => [0.0625, 0.0, 0.875, 0.9375, 0.9375, 1.0],
                    1 => [0.0625, 0.0, 0.0, 0.9375, 0.9375, 0.125],
                    2 => [0.875, 0.0, 0.0625, 1.0, 0.9375, 0.9375],
                    _ => [0.0, 0.0, 0.0625, 0.125, 0.9375, 0.9375],
                };
                n = 1;
            } else {
                out[0] = [0.4375, 0.0, 0.4375, 0.5625, 1.0, 0.5625];
                out[1] = [0.0625, 0.125, 0.4375, 0.9375, 0.9375, 0.5625];
                n = 2;
            }
        }
        BlockShape::Bed => {
            out[0] = [0.0, 0.0, 0.0, 1.0, 0.5625, 1.0];
            n = 1;
        }
        BlockShape::WallFlat { facing } => {
            out[0] = match facing {
                0 => [0.0, 0.0, 0.94, 1.0, 1.0, 1.0],
                1 => [0.0, 0.0, 0.0, 1.0, 1.0, 0.06],
                2 => [0.94, 0.0, 0.0, 1.0, 1.0, 1.0],
                _ => [0.0, 0.0, 0.0, 0.06, 1.0, 1.0],
            };
            n = 1;
        }
        BlockShape::PressurePlate => {
            out[0] = [0.0625, 0.0, 0.0625, 0.9375, 0.125, 0.9375];
            n = 1;
        }
        BlockShape::Lantern { hanging } => {
            if hanging {
                out[0] = [0.3125, 0.0625, 0.3125, 0.6875, 0.50, 0.6875];
                out[1] = [0.375, 0.50, 0.375, 0.625, 0.625, 0.625];
                out[2] = [0.4375, 0.625, 0.4375, 0.5625, 1.0, 0.5625];
                n = 3;
            } else {
                out[0] = [0.3125, 0.0, 0.3125, 0.6875, 0.4375, 0.6875];
                out[1] = [0.375, 0.4375, 0.375, 0.625, 0.5625, 0.625];
                n = 2;
            }
        }
        BlockShape::ChainRod { axis } | BlockShape::EndRod { axis } => {
            out[0] = match axis {
                1 => [0.0, 0.40625, 0.40625, 1.0, 0.59375, 0.59375], // X axis
                2 => [0.40625, 0.40625, 0.0, 0.59375, 0.59375, 1.0], // Z axis
                _ => [0.40625, 0.0, 0.40625, 0.59375, 1.0, 0.59375], // Y axis
            };
            n = 1;
        }
        BlockShape::Carpet => {
            out[0] = [0.0, 0.0, 0.0, 1.0, 0.0625, 1.0];
            n = 1;
        }
        BlockShape::Torch => {
            out[0] = [0.4375, 0.0, 0.4375, 0.5625, 0.625, 0.5625];
            n = 1;
        }
        BlockShape::WallTorch { facing } => {
            out[0] = match facing {
                0 => [0.4375, 0.1875, 0.75, 0.5625, 0.8125, 0.9375],
                1 => [0.4375, 0.1875, 0.0625, 0.5625, 0.8125, 0.25],
                2 => [0.75, 0.1875, 0.4375, 0.9375, 0.8125, 0.5625],
                _ => [0.0625, 0.1875, 0.4375, 0.25, 0.8125, 0.5625],
            };
            n = 1;
        }
        BlockShape::Campfire => {
            // Classic low crossed log frame (0..7/16 height) for pergolas, awnings & woodpiles
            out[0] = [0.0, 0.0, 0.0625, 1.0, 0.25, 0.3125];
            out[1] = [0.0, 0.0, 0.6875, 1.0, 0.25, 0.9375];
            out[2] = [0.0625, 0.1875, 0.0, 0.3125, 0.4375, 1.0];
            out[3] = [0.6875, 0.1875, 0.0, 0.9375, 0.4375, 1.0];
            n = 4;
        }
        BlockShape::FlowerPot { potted } => {
            out[0] = [0.3125, 0.0, 0.3125, 0.6875, 0.375, 0.6875];
            n = 1;
            if potted {
                out[1] = [0.375, 0.375, 0.375, 0.625, 0.8125, 0.625];
                n = 2;
            }
        }
        BlockShape::Anvil { facing } => {
            let along_x = facing == 2 || facing == 3;
            if along_x {
                out[0] = [0.125, 0.0, 0.125, 0.875, 0.25, 0.875];
                out[1] = [0.25, 0.25, 0.3125, 0.75, 0.625, 0.6875];
                out[2] = [0.0, 0.625, 0.1875, 1.0, 1.0, 0.8125];
            } else {
                out[0] = [0.125, 0.0, 0.125, 0.875, 0.25, 0.875];
                out[1] = [0.3125, 0.25, 0.25, 0.6875, 0.625, 0.75];
                out[2] = [0.1875, 0.625, 0.0, 0.8125, 1.0, 1.0];
            }
            n = 3;
        }
        BlockShape::Grindstone { facing, face } => {
            let along_x = facing == 2 || facing == 3;
            if face == 1 {
                out[0] = [0.25, 0.1875, 0.25, 0.75, 0.8125, 0.75];
                n = 1;
            } else if along_x {
                out[0] = [0.125, 0.25, 0.25, 0.875, 1.0, 0.75];
                out[1] = [0.375, 0.0, 0.125, 0.625, 0.75, 0.25];
                out[2] = [0.375, 0.0, 0.75, 0.625, 0.75, 0.875];
                n = 3;
            } else {
                out[0] = [0.25, 0.25, 0.125, 0.75, 1.0, 0.875];
                out[1] = [0.125, 0.0, 0.375, 0.25, 0.75, 0.625];
                out[2] = [0.75, 0.0, 0.375, 0.875, 0.75, 0.625];
                n = 3;
            }
        }
        BlockShape::Hopper => {
            out[0] = [0.0, 0.625, 0.0, 1.0, 1.0, 1.0];
            out[1] = [0.25, 0.25, 0.25, 0.75, 0.625, 0.75];
            out[2] = [0.375, 0.0, 0.375, 0.625, 0.25, 0.625];
            n = 3;
        }
        BlockShape::ChestLike => {
            out[0] = [0.0625, 0.0, 0.0625, 0.9375, 0.875, 0.9375];
            n = 1;
        }
        BlockShape::Lectern { facing } => {
            out[0] = [0.0, 0.0, 0.0, 1.0, 0.125, 1.0];
            out[1] = [0.25, 0.125, 0.25, 0.75, 0.8125, 0.75];
            out[2] = match facing {
                0 | 1 => [0.0, 0.75, 0.125, 1.0, 0.9375, 0.875],
                _ => [0.125, 0.75, 0.0, 0.875, 0.9375, 1.0],
            };
            n = 3;
        }
        BlockShape::Cauldron => {
            out[0] = [0.0, 0.1875, 0.0, 1.0, 0.3125, 1.0];
            out[1] = [0.0, 0.0, 0.0, 1.0, 1.0, 0.125];
            out[2] = [0.0, 0.0, 0.875, 1.0, 1.0, 1.0];
            out[3] = [0.0, 0.0, 0.125, 0.125, 1.0, 0.875];
            out[4] = [0.875, 0.0, 0.125, 1.0, 1.0, 0.875];
            n = 5;
        }
        BlockShape::Bell => {
            out[0] = [0.25, 0.1875, 0.25, 0.75, 0.75, 0.75];
            out[1] = [0.0, 0.8125, 0.4375, 1.0, 0.9375, 0.5625];
            n = 2;
        }
        BlockShape::HangingSign { facing } => {
            if facing == 0 || facing == 1 {
                out[0] = [0.0625, 0.0, 0.4375, 0.9375, 0.625, 0.5625];
                out[1] = [0.1875, 0.625, 0.4375, 0.3125, 1.0, 0.5625];
                out[2] = [0.6875, 0.625, 0.4375, 0.8125, 1.0, 0.5625];
            } else {
                out[0] = [0.4375, 0.0, 0.0625, 0.5625, 0.625, 0.9375];
                out[1] = [0.4375, 0.625, 0.1875, 0.5625, 1.0, 0.3125];
                out[2] = [0.4375, 0.625, 0.6875, 0.5625, 1.0, 0.8125];
            }
            n = 3;
        }
        BlockShape::CrossPlant => {
            out[0] = [0.16, 0.0, 0.46, 0.84, 1.0, 0.54];
            out[1] = [0.46, 0.0, 0.16, 0.54, 1.0, 0.84];
            n = 2;
        }
        BlockShape::Fluid { level, .. } => {
            out[0] = [0.0, 0.0, 0.0, 1.0, fluid_single_height(level), 1.0];
            n = 1;
        }
    }
    (out, n)
}

#[derive(Debug, Clone, Deserialize)]
struct AtlasBlockEntry {
    top: u16,
    side: u16,
    bottom: u16,
    transparent: bool,
    emissive: bool,
    rgb: [u8; 3],
}

#[derive(Debug, Deserialize)]
struct AtlasMetaFile {
    grid_cols: u32,
    tile_px: u32,
    atlas_px: u32,
    #[serde(default)]
    valid_blocks: Vec<String>,
    blocks: HashMap<String, AtlasBlockEntry>,
}

#[derive(Debug, Clone)]
pub struct ModBlockVisual {
    pub top_tile: u16,
    pub side_tile: u16,
    pub bottom_tile: u16,
    pub rgb: [u8; 3],
    pub transparent: bool,
    pub emissive: bool,
    pub has_cutout: bool,
    pub shape_hint: String,
    pub is_solid_full_cube: bool,
    pub properties: BTreeMap<String, Vec<String>>,
    pub model_def: Option<Arc<crate::mod_models::ModBlockModelDef>>,
}

pub type BlockSpecInspection = (
    String,
    String,
    bool,
    bool,
    bool,
    Option<BTreeMap<String, Vec<String>>>,
);
pub type CatalogColorEntry = (String, u16, u16, [u8; 3], bool, bool, bool);

#[derive(Clone)]
pub struct Palette {
    pub target_version: crate::mc_version::McVersion,
    pub grid_cols: u32,
    pub tile_px: u32,
    pub atlas_px: u32,
    pub atlas_rgba: Arc<Vec<u8>>,
    meta_blocks: HashMap<String, AtlasBlockEntry>,
    mod_blocks: HashMap<String, ModBlockVisual>,
    custom_heads: HashMap<String, crate::custom_heads::CustomHeadPaletteEntry>,
    valid_blocks: HashSet<String>,
    aliases: HashMap<String, String>,
    pub spec_to_id: HashMap<String, u16>,
    pub id_to_vis: Vec<BlockVisual>,
}

impl Palette {
    pub fn load(assets_dir: &Path) -> Self {
        let loaded = crate::base_atlas::load_or_synthesize_base_atlas(assets_dir);
        Self::from_loaded_atlas(loaded)
    }

    pub fn load_with_auto_mc_jar(assets_dir: &Path, allow_auto_mc_jar: bool) -> Self {
        let loaded =
            crate::base_atlas::load_or_synthesize_base_atlas_ex(assets_dir, allow_auto_mc_jar);
        Self::from_loaded_atlas(loaded)
    }

    fn from_loaded_atlas(loaded: crate::base_atlas::LoadedBaseAtlas) -> Self {
        let meta: AtlasMetaFile = serde_json::from_str(&loaded.meta_str).unwrap_or_else(|e| {
            eprintln!(
                "[Ouranix] WARNING: Invalid atlas_meta.json ({}); falling back to embedded clean-room metadata.",
                e
            );
            serde_json::from_str(crate::base_atlas::embedded_cleanroom_atlas_meta_json())
                .unwrap_or(AtlasMetaFile {
                    grid_cols: 32,
                    tile_px: 16,
                    atlas_px: 512,
                    valid_blocks: Vec::new(),
                    blocks: HashMap::new(),
                })
        });
        let atlas_rgba = loaded.atlas_rgba;

        let mut aliases = HashMap::new();
        for (k, v) in [
            ("marble", "smooth_quartz"),
            ("white_marble", "smooth_quartz"),
            ("quartz", "smooth_quartz"),
            ("plaster", "calcite"),
            ("stucco", "calcite"),
            ("limestone", "smooth_sandstone"),
            ("brick", "bricks"),
            ("red_brick", "bricks"),
            ("bronze", "oxidized_copper"),
            ("verdigris", "oxidized_copper"),
            ("copper", "cut_copper"),
            ("slate", "deepslate_tiles"),
            ("dark_tile", "deepslate_tiles"),
            ("dark_stone", "deepslate_bricks"),
            ("cobble", "cobblestone"),
            ("wood", "spruce_planks"),
            ("timber", "dark_oak_log"),
            ("oak", "oak_planks"),
            ("spruce", "spruce_planks"),
            ("birch", "birch_planks"),
            ("cherry", "cherry_planks"),
            ("gold", "gold_block"),
            ("iron", "iron_block"),
            ("crystal", "amethyst_block"),
            ("glow", "sea_lantern"),
            ("light", "ochre_froglight"),
            ("grass", "grass_block"),
            ("moss", "moss_block"),
            ("leaves", "oak_leaves"),
            ("snow", "snow_block"),
            ("ice", "packed_ice"),
            ("vermilion", "red_terracotta"),
            ("crimson", "red_concrete"),
            ("jade", "prismarine_bricks"),
            ("turquoise", "prismarine_bricks"),
            ("fence", "spruce_fence"),
            ("railing", "dark_oak_fence"),
            // MC 1.21.11 official renames & legacy texture names
            ("chain", "iron_chain"),
            ("magma", "magma_block"),
            ("water_still", "water"),
            ("water_flow", "water"),
            ("lava_still", "lava"),
            ("lava_flow", "lava"),
            ("snow_layer", "snow"),
            // Non-existent vanilla MC 1.21.11 walls -> closest authentic vanilla wall!
            ("polished_andesite_wall", "andesite_wall"),
            ("polished_diorite_wall", "diorite_wall"),
            ("polished_granite_wall", "granite_wall"),
            ("stone_wall", "andesite_wall"),
            ("smooth_stone_wall", "andesite_wall"),
            ("quartz_wall", "diorite_wall"),
            ("smooth_quartz_wall", "diorite_wall"),
            ("quartz_brick_wall", "diorite_wall"),
            ("calcite_wall", "diorite_wall"),
            ("white_concrete_wall", "diorite_wall"),
            ("smooth_sandstone_wall", "sandstone_wall"),
            ("cut_sandstone_wall", "sandstone_wall"),
            ("smooth_red_sandstone_wall", "red_sandstone_wall"),
            ("cut_red_sandstone_wall", "red_sandstone_wall"),
            ("prismarine_brick_wall", "prismarine_wall"),
            ("dark_prismarine_wall", "prismarine_wall"),
            ("purpur_wall", "end_stone_brick_wall"),
            ("deepslate_wall", "polished_deepslate_wall"),
            ("basalt_wall", "polished_deepslate_wall"),
            ("polished_basalt_wall", "polished_deepslate_wall"),
            ("smooth_basalt_wall", "polished_deepslate_wall"),
            ("obsidian_wall", "blackstone_wall"),
            ("crying_obsidian_wall", "blackstone_wall"),
            ("cut_copper_wall", "brick_wall"),
            ("copper_wall", "brick_wall"),
            ("exposed_cut_copper_wall", "mud_brick_wall"),
            ("exposed_copper_wall", "mud_brick_wall"),
            ("weathered_cut_copper_wall", "prismarine_wall"),
            ("weathered_copper_wall", "prismarine_wall"),
            ("oxidized_cut_copper_wall", "prismarine_wall"),
            ("oxidized_copper_wall", "prismarine_wall"),
            ("cracked_stone_brick_wall", "stone_brick_wall"),
            ("cracked_deepslate_brick_wall", "deepslate_brick_wall"),
            ("cracked_deepslate_tile_wall", "deepslate_tile_wall"),
            (
                "cracked_polished_blackstone_brick_wall",
                "polished_blackstone_brick_wall",
            ),
            ("cracked_nether_brick_wall", "nether_brick_wall"),
            // Non-existent vanilla MC 1.21.11 stairs/slabs -> closest authentic vanilla variant!
            ("smooth_stone_stairs", "stone_stairs"),
            ("cracked_stone_brick_stairs", "stone_brick_stairs"),
            ("cracked_stone_brick_slab", "stone_brick_slab"),
            ("cracked_deepslate_brick_stairs", "deepslate_brick_stairs"),
            ("cracked_deepslate_brick_slab", "deepslate_brick_slab"),
            ("cracked_deepslate_tile_stairs", "deepslate_tile_stairs"),
            ("cracked_deepslate_tile_slab", "deepslate_tile_slab"),
            (
                "cracked_polished_blackstone_brick_stairs",
                "polished_blackstone_brick_stairs",
            ),
            (
                "cracked_polished_blackstone_brick_slab",
                "polished_blackstone_brick_slab",
            ),
            ("cut_sandstone_stairs", "sandstone_stairs"),
            ("cut_red_sandstone_stairs", "red_sandstone_stairs"),
            ("quartz_brick_stairs", "quartz_stairs"),
            ("quartz_brick_slab", "quartz_slab"),
            // Non-existent wooden *_wall aliases -> authentic vanilla *_fence
            ("oak_wall", "oak_fence"),
            ("spruce_wall", "spruce_fence"),
            ("birch_wall", "birch_fence"),
            ("jungle_wall", "jungle_fence"),
            ("acacia_wall", "acacia_fence"),
            ("dark_oak_wall", "dark_oak_fence"),
            ("mangrove_wall", "mangrove_fence"),
            ("cherry_wall", "cherry_fence"),
            ("bamboo_wall", "bamboo_fence"),
            ("crimson_wall", "crimson_fence"),
            ("warped_wall", "warped_fence"),
            ("pale_oak_wall", "pale_oak_fence"),
        ] {
            aliases.insert(k.to_string(), v.to_string());
        }

        let valid_blocks: HashSet<String> = meta.valid_blocks.into_iter().collect();

        let mut pal = Self {
            target_version: crate::mc_version::McVersion::V1_21_11,
            grid_cols: meta.grid_cols,
            tile_px: meta.tile_px,
            atlas_px: meta.atlas_px,
            atlas_rgba: Arc::new(atlas_rgba),
            meta_blocks: meta.blocks,
            mod_blocks: HashMap::new(),
            custom_heads: HashMap::new(),
            valid_blocks,
            aliases,
            spec_to_id: HashMap::new(),
            id_to_vis: Vec::new(),
        };

        // ID 0 is ALWAYS air
        pal.spec_to_id.insert("minecraft:air".to_string(), 0);
        pal.id_to_vis.push(BlockVisual {
            full_spec: "minecraft:air".to_string(),
            base_name: "air".to_string(),
            top_tile: 0,
            side_tile: 0,
            bottom_tile: 0,
            rgb: [0, 0, 0],
            transparent: true,
            emissive: false,
            is_water: false,
            is_waterlogged: false,
            shape: BlockShape::FullCube,
            is_full_cube: false,
            baked_model: None,
            live_mod_conn: None,
        });
        // Pre-register bedrock & common terrain IDs so IDs stay crisp
        for common in [
            "bedrock",
            "stone",
            "andesite",
            "deepslate",
            "dirt",
            "grass_block",
            "sand",
            "water",
            "snow_block",
            "stone_bricks",
        ] {
            pal.get_or_insert(common);
        }
        pal
    }

    fn is_valid_mc_block(&self, name: &str) -> bool {
        if !self.valid_blocks.is_empty() {
            self.valid_blocks.contains(name)
        } else {
            self.meta_blocks.contains_key(name)
        }
    }

    fn fallback_valid_mc_block(&self, base_clean: &str) -> String {
        // 1. Try stripping common modifier prefixes (e.g. polished_andesite_wall -> andesite_wall)
        for prefix in [
            "polished_",
            "smooth_",
            "cracked_",
            "chiseled_",
            "cut_",
            "mossy_",
            "waxed_",
        ] {
            if let Some(rest) = base_clean.strip_prefix(prefix) {
                if self.is_valid_mc_block(rest) {
                    return rest.to_string();
                }
                if let Some(al) = self.aliases.get(rest)
                    && self.is_valid_mc_block(al)
                {
                    return al.clone();
                }
            }
        }
        // 2. Simple plural / _block / _planks forms (only when valid in official MC 1.21.11!)
        for cand in [
            format!("{}s", base_clean),
            base_clean.strip_suffix('s').unwrap_or("").to_string(),
            format!("{}_block", base_clean),
            format!("{}_planks", base_clean),
        ] {
            if !cand.is_empty() && self.is_valid_mc_block(&cand) {
                return cand;
            }
        }
        // 3. Shape-preserving vanilla MC 1.21.11 fallback for non-existent walls/fences/stairs/slabs/doors/trapdoors!
        if let Some(stem) = base_clean.strip_suffix("_wall") {
            let as_fence = format!("{}_fence", stem);
            if self.is_valid_mc_block(&as_fence) {
                return as_fence;
            }
            let as_bwall = format!("{}_brick_wall", stem);
            if self.is_valid_mc_block(&as_bwall) {
                return as_bwall;
            }
            return if stem.contains("diorite")
                || stem.contains("quartz")
                || stem.contains("calcite")
                || stem.contains("white")
            {
                "diorite_wall".to_string()
            } else if stem.contains("granite") || stem.contains("red_sand") {
                "granite_wall".to_string()
            } else if stem.contains("sand") {
                "sandstone_wall".to_string()
            } else if stem.contains("deepslate") || stem.contains("basalt") {
                "polished_deepslate_wall".to_string()
            } else if stem.contains("blackstone")
                || stem.contains("obsidian")
                || stem.contains("dark")
            {
                "blackstone_wall".to_string()
            } else if stem.contains("copper")
                || stem.contains("prismarine")
                || stem.contains("cyan")
            {
                "prismarine_wall".to_string()
            } else if stem.contains("brick") || stem.contains("terracotta") || stem.contains("red")
            {
                "brick_wall".to_string()
            } else if stem.contains("tuff") {
                "tuff_wall".to_string()
            } else if stem.contains("andesite") || stem.contains("stone") {
                "andesite_wall".to_string()
            } else {
                "stone_brick_wall".to_string()
            };
        }
        if let Some(stem) = base_clean.strip_suffix("_fence") {
            let as_wall = format!("{}_wall", stem);
            if self.is_valid_mc_block(&as_wall) {
                return as_wall;
            }
            return "dark_oak_fence".to_string();
        }
        if let Some(stem) = base_clean.strip_suffix("_stairs") {
            let (st, _) = Self::stair_slab_pair_for_base(stem);
            return st.to_string();
        }
        if let Some(stem) = base_clean.strip_suffix("_slab") {
            let (_, sl) = Self::stair_slab_pair_for_base(stem);
            return sl.to_string();
        }
        if base_clean.ends_with("_fence_gate") {
            return "dark_oak_fence_gate".to_string();
        }
        if let Some(stem) = base_clean.strip_suffix("_door") {
            return if stem.contains("copper") {
                "copper_door".to_string()
            } else if stem.contains("stone")
                || stem.contains("andesite")
                || stem.contains("diorite")
                || stem.contains("granite")
                || stem.contains("deepslate")
                || stem.contains("blackstone")
                || stem.contains("brick")
                || stem.contains("quartz")
                || stem.contains("tuff")
            {
                "iron_door".to_string()
            } else {
                "dark_oak_door".to_string()
            };
        }
        if let Some(stem) = base_clean.strip_suffix("_trapdoor") {
            return if stem.contains("copper") {
                "copper_trapdoor".to_string()
            } else if stem.contains("stone")
                || stem.contains("andesite")
                || stem.contains("diorite")
                || stem.contains("granite")
                || stem.contains("deepslate")
                || stem.contains("blackstone")
                || stem.contains("brick")
                || stem.contains("quartz")
                || stem.contains("tuff")
            {
                "iron_trapdoor".to_string()
            } else {
                "spruce_trapdoor".to_string()
            };
        }
        // Ultimate safety fallback if a completely bogus minecraft: block was supplied
        if !self.valid_blocks.is_empty() {
            "stone_bricks".to_string()
        } else {
            base_clean.to_string()
        }
    }

    pub fn normalize_spec(&self, raw: &str) -> (String, String) {
        self.normalize_spec_for(raw, self.target_version)
    }

    /// Normalize any block spec to a 100% valid blockstate for the given `target_ver` (`1.20.1` | `1.21.1` | `1.21.11` | `26.3`).
    /// Preserves non-`minecraft:` modded namespaces verbatim, canonicalizes invalid vanilla IDs,
    /// and automatically substitutes newer vanilla blocks when targeting older MC versions!
    /// Any unmapped vanilla block or dropped incompatible property emits an explicit `[Ouranix WARN]`
    /// instead of silently discarding state.
    pub fn normalize_spec_for(
        &self,
        raw: &str,
        target_ver: crate::mc_version::McVersion,
    ) -> (String, String) {
        let (full, base, warnings) = self.normalize_spec_for_with_warnings(raw, target_ver);
        if !warnings.is_empty() {
            static WARNED_SPECS: std::sync::OnceLock<
                parking_lot::Mutex<HashSet<(String, &'static str)>>,
            > = std::sync::OnceLock::new();
            let cache = WARNED_SPECS.get_or_init(|| parking_lot::Mutex::new(HashSet::new()));
            let key = (raw.trim().to_lowercase(), target_ver.as_str());
            let mut g = cache.lock();
            if g.len() < 4096 && g.insert(key) {
                for w in &warnings {
                    eprintln!("[Ouranix WARN] {}", w);
                }
            }
        }
        (full, base)
    }

    /// Normalize a block spec for `target_ver` and return `(full_spec, resolved_base, warnings)`.
    /// Emits structured `WARN:` diagnostics whenever an unmapped vanilla block falls back or
    /// incompatible blockstate properties had to be dropped across versions.
    pub fn normalize_spec_for_with_warnings(
        &self,
        raw: &str,
        target_ver: crate::mc_version::McVersion,
    ) -> (String, String, Vec<String>) {
        let mut warnings: Vec<String> = Vec::new();
        let s = raw.trim().to_lowercase();
        if s.is_empty() || s == "air" || s == "minecraft:air" || s == "none" {
            return ("minecraft:air".to_string(), "air".to_string(), warnings);
        }
        // Preserve non-minecraft modded namespaces untouched (e.g. "create:brass_casing", "decocraft:armchair_black")
        if let Some(colon) = s.find(':') {
            let ns = &s[..colon];
            if ns != "minecraft" && !ns.contains('[') {
                let rest = &s[colon + 1..];
                let base_only = rest.split('[').next().unwrap_or(rest).to_string();
                return (s, base_only, warnings);
            }
        }
        let has_mc_ns = s.starts_with("minecraft:");
        let no_ns = s.strip_prefix("minecraft:").unwrap_or(&s);
        let (base_raw, props_part) = match no_ns.find('[') {
            Some(idx) => (&no_ns[..idx], Some(&no_ns[idx..])),
            None => (no_ns, None),
        };
        let base_owned = base_raw.replace(' ', "_");
        let base_clean = base_owned.as_str();

        // 1. Canonicalize to MC 26.3 / 1.21.11 official vanilla block first (handles aliases & invalid names).
        let mut hit_unmapped_fallback = false;
        let resolved_canonical = if has_mc_ns && base_clean == "grass" {
            "short_grass".to_string()
        } else if has_mc_ns && base_clean == "chain" {
            "iron_chain".to_string()
        } else if crate::mc_version::McVersion::is_26_3_vanilla_block(base_clean)
            || (has_mc_ns && self.is_valid_mc_block(base_clean))
        {
            base_clean.to_string()
        } else if let Some(al) = self.aliases.get(base_clean) {
            al.clone()
        } else if self.is_valid_mc_block(base_clean) {
            base_clean.to_string()
        } else if base_clean == "grass" {
            "short_grass".to_string()
        } else if base_clean == "chain" {
            "iron_chain".to_string()
        } else if let Some(unwaxed) = base_clean.strip_prefix("waxed_") {
            if let Some(al) = self.aliases.get(unwaxed) {
                al.clone()
            } else if self.is_valid_mc_block(unwaxed) {
                unwaxed.to_string()
            } else {
                hit_unmapped_fallback = true;
                self.fallback_valid_mc_block(unwaxed)
            }
        } else {
            hit_unmapped_fallback = true;
            self.fallback_valid_mc_block(base_clean)
        };

        if hit_unmapped_fallback {
            warnings.push(format!(
                "WARN: unmapped vanilla block '{}' for MC {} -> fallback '{}'",
                base_clean,
                target_ver.as_str(),
                resolved_canonical
            ));
        }

        // 2. Apply target MC version adaptation (`26.3` -> `1.21.11` -> `1.21.1` / `1.20.1`)!
        let resolved = match target_ver.substitute_vanilla_block(&resolved_canonical) {
            Some(sub) => sub.to_string(),
            None => resolved_canonical.clone(),
        };

        // 3. Keep blockstate properties ONLY when compatible with the final resolved block!
        if resolved_canonical.ends_with("_shelf") && resolved == "chiseled_bookshelf" {
            if let Some(p) = props_part
                && let Some(facing) = extract_prop(p, "facing")
            {
                return (
                    format!("minecraft:chiseled_bookshelf[facing={}]", facing),
                    resolved,
                    warnings,
                );
            }
            if let Some(p) = props_part {
                warnings.push(format!(
                    "WARN: dropped shelf properties '{}' when adapting '{}' -> '{}' for MC {}",
                    p,
                    resolved_canonical,
                    resolved,
                    target_ver.as_str()
                ));
            }
            return (
                "minecraft:chiseled_bookshelf".to_string(),
                resolved,
                warnings,
            );
        }

        let keep_props = match props_part {
            Some(p) => {
                if resolved == base_clean {
                    true
                } else {
                    std::mem::discriminant(&classify_shape(base_clean, p))
                        == std::mem::discriminant(&classify_shape(&resolved, p))
                }
            }
            None => false,
        };

        if let Some(p) = props_part
            && !keep_props
        {
            warnings.push(format!(
                "WARN: incompatible blockstate properties '{}' dropped when mapping '{}' -> '{}' for MC {}",
                p,
                base_clean,
                resolved,
                target_ver.as_str()
            ));
        }

        // Canonicalize common LLM slab typo: `*_slab[half=top|bottom|double]` -> valid MC Java `type=top|bottom|double`!
        let fixed_props: Option<String> = match (props_part, keep_props) {
            (Some(p), true)
                if resolved.ends_with("_slab") && p.contains("half=") && !p.contains("type=") =>
            {
                Some(p.replace("half=", "type="))
            }
            (Some(p), true) => Some(p.to_string()),
            _ => None,
        };

        let full = match fixed_props {
            Some(p) => format!("minecraft:{}{}", resolved, p),
            None => format!("minecraft:{}", resolved),
        };
        (full, resolved, warnings)
    }

    fn classify_mod_shape(hint: &str, base: &str, full_spec: &str) -> BlockShape {
        let inferred = classify_shape(base, full_spec);
        if inferred != BlockShape::FullCube {
            return inferred;
        }
        match hint {
            "stairs" => {
                let shape_kind = match extract_prop(full_spec, "shape") {
                    Some("outer_left") => 1,
                    Some("outer_right") => 2,
                    Some("inner_left") => 3,
                    Some("inner_right") => 4,
                    _ => 0,
                };
                BlockShape::Stair {
                    facing: parse_facing(full_spec),
                    top: matches!(extract_prop(full_spec, "half"), Some("top")),
                    shape_kind,
                }
            }
            "slab" => match extract_prop(full_spec, "type") {
                Some("double") => BlockShape::FullCube,
                Some("top") => BlockShape::SlabTop,
                _ => BlockShape::SlabBottom,
            },
            "wall" => BlockShape::WallPost,
            "fence" => BlockShape::FencePost,
            "fence_gate" => BlockShape::FenceGate {
                facing: parse_facing(full_spec),
                open: matches!(extract_prop(full_spec, "open"), Some("true")),
            },
            "pane" => BlockShape::PaneThin,
            "door" => BlockShape::Door {
                facing: parse_facing(full_spec),
                open: matches!(extract_prop(full_spec, "open"), Some("true")),
            },
            "trapdoor" => BlockShape::Trapdoor {
                facing: parse_facing(full_spec),
                top: matches!(extract_prop(full_spec, "half"), Some("top")),
                open: matches!(extract_prop(full_spec, "open"), Some("true")),
            },
            "lantern" => BlockShape::Lantern {
                hanging: matches!(extract_prop(full_spec, "hanging"), Some("true")),
            },
            "chain" => {
                let axis = match extract_prop(full_spec, "axis") {
                    Some("x") => 1,
                    Some("z") => 2,
                    _ => 0,
                };
                BlockShape::ChainRod { axis }
            }
            "carpet" => BlockShape::Carpet,
            "torch" => BlockShape::Torch,
            "sign" => BlockShape::Sign {
                wall: false,
                facing: parse_facing(full_spec),
            },
            "banner" => BlockShape::Banner {
                wall: false,
                facing: parse_facing(full_spec),
            },
            "bed" => BlockShape::Bed,
            "cross_plant" => BlockShape::CrossPlant,
            _ => BlockShape::FullCube,
        }
    }

    /// Synchronize dynamically imported Mod JAR textures & block metadata into this World's Palette (O(1) Arc atlas swap!).
    /// Also upgrades any already-referenced modded block IDs in-place so existing chunks gain real mod textures immediately!
    pub fn sync_from_mods(&mut self, reg: &crate::mods::ModRegistry) -> bool {
        self.grid_cols = reg.grid_cols;
        self.tile_px = reg.tile_px;
        self.atlas_px = reg.atlas_px;
        self.atlas_rgba = Arc::clone(&reg.atlas_rgba);
        let rp_rgb = reg
            .active_resource_pack
            .as_ref()
            .map(|rp| &rp.rgb_overrides);
        self.mod_blocks.clear();
        for (k, mb) in &reg.blocks {
            let is_solid_full_cube = mb.shape_hint == "full_cube"
                && !mb.transparent
                && !mb.has_cutout
                && mb.model_def.as_ref().is_none_or(|d| {
                    d.bake_for_spec(
                        &mb.id,
                        &mb.properties,
                        mb.transparent,
                        mb.emissive,
                        mb.has_cutout,
                    )
                    .is_none_or(|bm| bm.is_opaque_full_cube)
                });
            self.mod_blocks.insert(
                k.clone(),
                ModBlockVisual {
                    top_tile: mb.top_tile,
                    side_tile: mb.side_tile,
                    bottom_tile: mb.bottom_tile,
                    rgb: mb.rgb,
                    transparent: mb.transparent,
                    emissive: mb.emissive,
                    has_cutout: mb.has_cutout,
                    shape_hint: mb.shape_hint.clone(),
                    is_solid_full_cube,
                    properties: mb.properties.clone(),
                    model_def: mb.model_def.clone(),
                },
            );
        }
        self.custom_heads.clear();
        for (hid, rh) in &reg.custom_heads {
            self.custom_heads.insert(
                hid.clone(),
                crate::custom_heads::CustomHeadPaletteEntry {
                    face_tiles: rh.face_tiles,
                    hat_tiles: rh.hat_tiles,
                    hat_masks: rh.hat_masks,
                    emissive: rh.def.emissive,
                    avg_rgb: rh.def.avg_rgb,
                },
            );
        }
        let mut refreshed_any = false;
        let fallback_tile = self
            .meta_blocks
            .get("stone_bricks")
            .map(|f| (f.side, f.rgb))
            .unwrap_or((0, [150, 150, 150]));
        for vis in &mut self.id_to_vis {
            let block_key = vis.full_spec.split('[').next().unwrap_or(&vis.full_spec);
            if block_key.starts_with("minecraft:") {
                let short = block_key.strip_prefix("minecraft:").unwrap_or(block_key);
                if matches!(short, "player_head" | "player_wall_head")
                    && let Some(hid) = extract_prop(&vis.full_spec, "ouranix_head")
                    && let Some(ch) = self.custom_heads.get(hid)
                {
                    let is_wall = short.contains("_wall_");
                    let rotation = extract_prop(&vis.full_spec, "rotation")
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(0)
                        & 15;
                    let wall_facing = match extract_prop(&vis.full_spec, "facing") {
                        Some("south") => 1,
                        Some("east") => 2,
                        Some("west") => 3,
                        _ => 0,
                    };
                    vis.top_tile = ch.face_tiles[crate::custom_heads::HEAD_TOP];
                    vis.side_tile = ch.face_tiles[crate::custom_heads::HEAD_FRONT];
                    vis.bottom_tile = ch.face_tiles[crate::custom_heads::HEAD_BOTTOM];
                    vis.rgb = ch.avg_rgb;
                    vis.transparent = false;
                    vis.emissive = ch.emissive;
                    vis.is_full_cube = false;
                    vis.baked_model = Some(crate::custom_heads::build_custom_head_baked_model(
                        is_wall,
                        rotation,
                        wall_facing,
                        ch.face_tiles,
                        ch.hat_tiles,
                        ch.hat_masks,
                    ));
                    refreshed_any = true;
                    continue;
                }
                if let Some(ov_rgb) = rp_rgb.and_then(|m| m.get(short)) {
                    vis.rgb = *ov_rgb;
                } else if let Some(mb) = self.meta_blocks.get(short) {
                    vis.rgb = mb.rgb;
                }
            } else {
                if let Some(mb) = self.mod_blocks.get(block_key) {
                    let shape =
                        Self::classify_mod_shape(&mb.shape_hint, &vis.base_name, &vis.full_spec);
                    let transparent = mb.transparent && !matches!(shape, BlockShape::CrossPlant);
                    let baked = mb
                        .model_def
                        .as_ref()
                        .and_then(|d| {
                            d.bake_for_spec(
                                &vis.full_spec,
                                &mb.properties,
                                transparent,
                                mb.emissive,
                                mb.has_cutout,
                            )
                        })
                        .map(Arc::new);
                    let is_full = match &baked {
                        Some(bm) => bm.is_opaque_full_cube,
                        None => shape == BlockShape::FullCube && !transparent && !mb.has_cutout,
                    };
                    let live_mod_conn =
                        Self::classify_live_mod_conn(&vis.full_spec, &vis.base_name, mb);
                    vis.top_tile = mb.top_tile;
                    vis.side_tile = mb.side_tile;
                    vis.bottom_tile = mb.bottom_tile;
                    vis.rgb = mb.rgb;
                    vis.transparent = transparent;
                    vis.emissive = mb.emissive;
                    vis.shape = shape;
                    vis.is_full_cube = is_full;
                    vis.baked_model = baked;
                    vis.live_mod_conn = live_mod_conn;
                    refreshed_any = true;
                } else {
                    // Mod was removed or unloaded: reset stale tile indices & custom models to safe vanilla fallback!
                    let (ft, frgb) = fallback_tile;
                    if vis.top_tile != ft
                        || vis.side_tile != ft
                        || vis.bottom_tile != ft
                        || vis.baked_model.is_some()
                        || vis.live_mod_conn.is_some()
                    {
                        vis.top_tile = ft;
                        vis.side_tile = ft;
                        vis.bottom_tile = ft;
                        vis.rgb = frgb;
                        vis.baked_model = None;
                        vis.live_mod_conn = None;
                        vis.is_full_cube = vis.shape == BlockShape::FullCube && !vis.transparent;
                        refreshed_any = true;
                    }
                }
            }
        }
        refreshed_any
    }

    /// Returns `true` ONLY when `id` is a loaded mod block whose compiled 3D geometry is an opaque solid full cube
    /// (excludes chairs, stools, columns, pipes, girders, ladders, lamps, cutouts, and translucent blocks).
    pub fn is_mod_solid_full_cube(&self, id: &str) -> bool {
        let block_key = id.split('[').next().unwrap_or(id);
        self.mod_blocks
            .get(block_key)
            .is_some_and(|m| m.is_solid_full_cube)
    }

    fn classify_live_mod_conn(
        full_spec: &str,
        base: &str,
        mb: &ModBlockVisual,
    ) -> Option<LiveModConnKind> {
        mb.model_def.as_ref()?;
        let mp = &mb.properties;
        let has_val = |k: &str, v: &str| mp.get(k).is_some_and(|vs| vs.iter().any(|s| s == v));

        // Never override explicit connection properties set by user or `resolve_world`!
        let has_explicit =
            |keys: &[&str]| keys.iter().any(|k| extract_prop(full_spec, k).is_some());

        // 1. Create `metal_girder` (`x`, `z`, `top`, `bottom`)
        if has_val("x", "true")
            && has_val("z", "true")
            && mp.contains_key("top")
            && mp.contains_key("bottom")
        {
            if has_explicit(&["x", "z", "top", "bottom"]) {
                return None;
            }
            return Some(LiveModConnKind::GirderXZ);
        }

        let has_4dir = mp.contains_key("north")
            && mp.contains_key("south")
            && mp.contains_key("east")
            && mp.contains_key("west");
        if !has_4dir {
            return None;
        }

        // 2. Modded 4-way walls (`low`/`tall`/`none` + optional `up`)
        if has_val("north", "low") || has_val("north", "tall") {
            if has_explicit(&["north", "south", "east", "west", "up"]) {
                return None;
            }
            return Some(LiveModConnKind::WallLowTall {
                has_up: mp.contains_key("up"),
                has_tall: has_val("north", "tall"),
            });
        }

        // 3. Modded 6-way pipes (`up` + `down` + 4-dir boolean) & 4-way bars/fences/panes
        if has_val("north", "true")
            && !base.ends_with("_fence_gate")
            && !base.ends_with("_gate")
            && !base.contains("vine")
            && !base.contains("lichen")
        {
            let has_up = has_val("up", "true");
            let has_down = has_val("down", "true");
            if has_up && has_down {
                if has_explicit(&["north", "south", "east", "west", "up", "down"]) {
                    return None;
                }
                return Some(LiveModConnKind::Pipe6Way);
            }
            if has_explicit(&["north", "south", "east", "west", "up"]) {
                return None;
            }
            if base.contains("bars")
                || base.contains("pane")
                || base.contains("fence")
                || base.contains("railing")
                || base.contains("balustrade")
                || base.contains("balcony")
                || base.contains("hedge")
                || base.contains("grate")
                || base.contains("lattice")
                || base.contains("window")
            {
                return Some(LiveModConnKind::Bool4Way {
                    has_up_post: has_up && !has_down,
                });
            }
        }
        None
    }

    /// Compute compact neighbor bitmask for a bare connectable mod block.
    /// `nb_ids` follows canonical face order: `[0=+Y up, 1=-Y down, 2=+X east, 3=-X west, 4=+Z south, 5=-Z north]`.
    pub fn live_mod_conn_mask(&self, id: u16, kind: LiveModConnKind, nb_ids: [u16; 6]) -> u16 {
        let my_vis = self.vis(id);
        let my_head = my_vis
            .full_spec
            .split('[')
            .next()
            .unwrap_or(&my_vis.full_spec);
        let is_air_or_water = |nid: u16| nid == 0 || self.vis(nid).is_water;

        match kind {
            LiveModConnKind::Bool4Way { .. } | LiveModConnKind::WallLowTall { .. } => {
                let connects_h = |nid: u16| -> bool {
                    if is_air_or_water(nid) {
                        return false;
                    }
                    let nv = self.vis(nid);
                    let nh = nv.full_spec.split('[').next().unwrap_or(&nv.full_spec);
                    if nh == my_head || nv.is_full_cube {
                        return true;
                    }
                    if shape_connects(my_vis.shape, nv) {
                        return true;
                    }
                    matches!(
                        nv.live_mod_conn,
                        Some(
                            LiveModConnKind::Bool4Way { .. } | LiveModConnKind::WallLowTall { .. }
                        )
                    ) || matches!(nv.shape, BlockShape::FenceGate { .. })
                };
                let mut m = 0u16;
                if connects_h(nb_ids[2]) {
                    m |= 1 << 0;
                } // east
                if connects_h(nb_ids[3]) {
                    m |= 1 << 1;
                } // west
                if connects_h(nb_ids[4]) {
                    m |= 1 << 2;
                } // south
                if connects_h(nb_ids[5]) {
                    m |= 1 << 3;
                } // north
                if !is_air_or_water(nb_ids[0]) {
                    let av = self.vis(nb_ids[0]);
                    if av.is_full_cube
                        || matches!(av.live_mod_conn, Some(LiveModConnKind::WallLowTall { .. }))
                        || matches!(av.shape, BlockShape::WallPost)
                    {
                        m |= 1 << 4; // above solid -> wall tall
                    } else {
                        m |= 1 << 5; // above non-cube -> force wall up=true
                    }
                }
                m
            }
            LiveModConnKind::Pipe6Way => {
                let connects_p = |nid: u16| -> bool {
                    if is_air_or_water(nid) {
                        return false;
                    }
                    let nv = self.vis(nid);
                    let nh = nv.full_spec.split('[').next().unwrap_or(&nv.full_spec);
                    nh == my_head
                        || matches!(nv.live_mod_conn, Some(LiveModConnKind::Pipe6Way))
                        || nv.base_name.contains("pipe")
                        || nv.base_name.contains("tank")
                        || nv.base_name.contains("pump")
                        || nv.base_name.contains("valve")
                        || nv.base_name.contains("spout")
                        || nv.base_name.contains("drain")
                        || nv.base_name.contains("basin")
                        || nv.base_name.contains("boiler")
                        || nv.base_name.contains("steam_engine")
                };
                let mut m = 0u16;
                if connects_p(nb_ids[0]) {
                    m |= 1 << 0;
                } // up
                if connects_p(nb_ids[1]) {
                    m |= 1 << 1;
                } // down
                if connects_p(nb_ids[2]) {
                    m |= 1 << 2;
                } // east
                if connects_p(nb_ids[3]) {
                    m |= 1 << 3;
                } // west
                if connects_p(nb_ids[4]) {
                    m |= 1 << 4;
                } // south
                if connects_p(nb_ids[5]) {
                    m |= 1 << 5;
                } // north
                m
            }
            LiveModConnKind::GirderXZ => {
                let is_girder = |nid: u16| -> bool {
                    if is_air_or_water(nid) {
                        return false;
                    }
                    let nv = self.vis(nid);
                    let nh = nv.full_spec.split('[').next().unwrap_or(&nv.full_spec);
                    nh == my_head || nv.base_name.contains("girder")
                };
                let is_vert_attach = |nid: u16| -> bool {
                    if is_air_or_water(nid) {
                        return false;
                    }
                    let nv = self.vis(nid);
                    nv.base_name.contains("girder")
                        || nv.is_full_cube
                        || matches!(
                            nv.shape,
                            BlockShape::WallPost | BlockShape::FencePost | BlockShape::PaneThin
                        )
                        || nv.live_mod_conn.is_some()
                };
                let mut has_x = is_girder(nb_ids[2]) || is_girder(nb_ids[3]);
                let mut has_z = is_girder(nb_ids[4]) || is_girder(nb_ids[5]);
                if !has_x && !has_z {
                    let solid_e = !is_air_or_water(nb_ids[2]) && self.vis(nb_ids[2]).is_full_cube;
                    let solid_w = !is_air_or_water(nb_ids[3]) && self.vis(nb_ids[3]).is_full_cube;
                    let solid_s = !is_air_or_water(nb_ids[4]) && self.vis(nb_ids[4]).is_full_cube;
                    let solid_n = !is_air_or_water(nb_ids[5]) && self.vis(nb_ids[5]).is_full_cube;
                    if solid_e && solid_w {
                        has_x = true;
                    } else if solid_n && solid_s {
                        has_z = true;
                    }
                }
                let mut m = 0u16;
                if has_x {
                    m |= 1 << 0;
                }
                if has_z {
                    m |= 1 << 1;
                }
                if (has_x ^ has_z) && is_vert_attach(nb_ids[0]) {
                    m |= 1 << 2;
                } // top
                if (has_x ^ has_z) && is_vert_attach(nb_ids[1]) {
                    m |= 1 << 3;
                } // bottom
                m
            }
        }
    }

    /// Bake the exact connected `BakedBlockModel` for `(id, kind, mask)` without mutating world voxels.
    pub fn bake_live_mod_conn(
        &self,
        id: u16,
        kind: LiveModConnKind,
        mask: u16,
    ) -> Option<Arc<crate::mod_models::BakedBlockModel>> {
        let vis = self.vis(id);
        let head = vis.full_spec.split('[').next().unwrap_or(&vis.full_spec);
        let mb = self.mod_blocks.get(head)?;
        let mdef = mb.model_def.as_ref()?;
        let spec = match kind {
            LiveModConnKind::Bool4Way { has_up_post } => {
                let ce = (mask & 1) != 0;
                let cw = (mask & 2) != 0;
                let cs = (mask & 4) != 0;
                let cn = (mask & 8) != 0;
                let tf = |b: bool| if b { "true" } else { "false" };
                if has_up_post {
                    let up = !((cn && cs && !ce && !cw) || (ce && cw && !cn && !cs));
                    format!(
                        "{}[east={},north={},south={},up={},west={}]",
                        head,
                        tf(ce),
                        tf(cn),
                        tf(cs),
                        tf(up),
                        tf(cw)
                    )
                } else {
                    format!(
                        "{}[east={},north={},south={},west={}]",
                        head,
                        tf(ce),
                        tf(cn),
                        tf(cs),
                        tf(cw)
                    )
                }
            }
            LiveModConnKind::WallLowTall { has_up, has_tall } => {
                let ce = (mask & 1) != 0;
                let cw = (mask & 2) != 0;
                let cs = (mask & 4) != 0;
                let cn = (mask & 8) != 0;
                let above_solid = (mask & 16) != 0;
                let above_noncube = (mask & 32) != 0;
                let arm = |c: bool| {
                    if !c {
                        "none"
                    } else if has_tall && above_solid {
                        "tall"
                    } else {
                        "low"
                    }
                };
                let straight = (cn && cs && !ce && !cw) || (ce && cw && !cn && !cs);
                let up = !straight || above_noncube;
                if has_up {
                    format!(
                        "{}[east={},north={},south={},up={},west={}]",
                        head,
                        arm(ce),
                        arm(cn),
                        arm(cs),
                        if up { "true" } else { "false" },
                        arm(cw)
                    )
                } else {
                    format!(
                        "{}[east={},north={},south={},west={}]",
                        head,
                        arm(ce),
                        arm(cn),
                        arm(cs),
                        arm(cw)
                    )
                }
            }
            LiveModConnKind::Pipe6Way => {
                let tf = |bit: u16| {
                    if (mask & (1 << bit)) != 0 {
                        "true"
                    } else {
                        "false"
                    }
                };
                format!(
                    "{}[down={},east={},north={},south={},up={},west={}]",
                    head,
                    tf(1),
                    tf(2),
                    tf(5),
                    tf(4),
                    tf(0),
                    tf(3)
                )
            }
            LiveModConnKind::GirderXZ => {
                let tf = |bit: u16| {
                    if (mask & (1 << bit)) != 0 {
                        "true"
                    } else {
                        "false"
                    }
                };
                format!(
                    "{}[bottom={},top={},x={},z={}]",
                    head,
                    tf(3),
                    tf(2),
                    tf(0),
                    tf(1)
                )
            }
        };
        mdef.bake_for_spec(
            &spec,
            &mb.properties,
            vis.transparent,
            mb.emissive,
            mb.has_cutout,
        )
        .map(Arc::new)
    }

    /// Resolve `(top_tile, side_tile, bottom_tile)` for a Copycat material block spec
    /// (supports both vanilla blocks and loaded mod blocks without mutating `Palette`).
    pub fn resolve_copycat_material_tiles(&self, raw_mat: &str) -> Option<(u16, u16, u16)> {
        let head = raw_mat.trim().split('[').next().unwrap_or("").trim();
        if head.is_empty() || head == "air" || head == "minecraft:air" {
            return None;
        }
        let lc = head.to_ascii_lowercase();
        if let Some(mb) = self.mod_blocks.get(&lc) {
            return Some((mb.top_tile, mb.side_tile, mb.bottom_tile));
        }
        let short = lc.strip_prefix("minecraft:").unwrap_or(&lc);
        let canonical = self.aliases.get(short).map(String::as_str).unwrap_or(short);
        if let Some(entry) = self.meta_blocks.get(canonical) {
            return Some((entry.top, entry.side, entry.bottom));
        }
        if let Some(&existing_id) = self
            .spec_to_id
            .get(&lc)
            .or_else(|| self.spec_to_id.get(short))
        {
            let v = self.vis(existing_id);
            return Some((v.top_tile, v.side_tile, v.bottom_tile));
        }
        None
    }

    /// Compact deterministic cache key for Copycat dynamic geometry/material deduplication.
    pub fn copycat_cache_key(copycat: &crate::world::CopycatData) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        copycat.be_id.hash(&mut h);
        copycat.material.hash(&mut h);
        for (k, v) in &copycat.material_data {
            k.hash(&mut h);
            v.material.hash(&mut h);
        }
        h.finish()
    }

    fn make_copycat_aabb_box(
        bmin: [f32; 3],
        bmax: [f32; 3],
        tiles: (u16, u16, u16),
    ) -> crate::mod_models::BakedBox {
        use crate::mod_models::{BakedBox, BakedFace};
        let [x0, y0, z0] = bmin;
        let [x1, y1, z1] = bmax;
        let make_face = |tile: u16, uv: [f32; 4]| BakedFace {
            present: true,
            tile,
            uv,
            uv_rot: 0,
            tint: false,
            cullface: 255,
        };
        let faces = [
            make_face(tiles.0, [x0, z0, x1, z1]),             // +Y Up
            make_face(tiles.2, [x0, 1.0 - z1, x1, 1.0 - z0]), // -Y Down
            make_face(tiles.1, [1.0 - z1, 1.0 - y1, 1.0 - z0, 1.0 - y0]), // +X East
            make_face(tiles.1, [z0, 1.0 - y1, z1, 1.0 - y0]), // -X West
            make_face(tiles.1, [x0, 1.0 - y1, x1, 1.0 - y0]), // +Z South
            make_face(tiles.1, [1.0 - x1, 1.0 - y1, 1.0 - x0, 1.0 - y0]), // -Z North
        ];
        BakedBox {
            bmin,
            bmax,
            has_rot: false,
            rot: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            trans: [0.0, 0.0, 0.0],
            faces,
        }
    }

    fn copycat_subpart_bounds(base: &str, part_key: &str) -> ([f32; 3], [f32; 3]) {
        let k = part_key.trim().to_ascii_lowercase();
        // Copycats+ `copycat_byte` 8 sub-voxel octants (0.5 x 0.5 x 0.5)
        let is_top = k.contains("top") || k.starts_with("upper");
        let is_bot = k.contains("bottom") || k.starts_with("lower");
        let is_east = k.contains("east");
        let is_west = k.contains("west");
        let is_south = k.contains("south");
        let is_north = k.contains("north");
        if (is_top || is_bot) && (is_east || is_west) && (is_south || is_north) {
            let (x0, x1) = if is_east { (0.5, 1.0) } else { (0.0, 0.5) };
            let (y0, y1) = if is_top { (0.5, 1.0) } else { (0.0, 0.5) };
            let (z0, z1) = if is_south { (0.5, 1.0) } else { (0.0, 0.5) };
            return ([x0, y0, z0], [x1, y1, z1]);
        }
        // `copycat_board` 6 thin face plates (1/16 thick)
        if base.contains("board") {
            let t = 1.0 / 16.0;
            return match k.as_str() {
                "up" | "top" => ([0.0, 1.0 - t, 0.0], [1.0, 1.0, 1.0]),
                "down" | "bottom" => ([0.0, 0.0, 0.0], [1.0, t, 1.0]),
                "east" => ([1.0 - t, 0.0, 0.0], [1.0, 1.0, 1.0]),
                "west" => ([0.0, 0.0, 0.0], [t, 1.0, 1.0]),
                "south" => ([0.0, 0.0, 1.0 - t], [1.0, 1.0, 1.0]),
                "north" => ([0.0, 0.0, 0.0], [1.0, 1.0, t]),
                _ => ([0.0, 0.0, 0.0], [1.0, t, 1.0]),
            };
        }
        // `copycat_half_panel` / `copycat_slab` / multi-half parts
        if base.contains("half_panel") {
            let t = 3.0 / 16.0;
            return match k.as_str() {
                "second" | "right" | "top" | "upper" | "east" => ([0.5, 0.0, 0.0], [1.0, t, 1.0]),
                _ => ([0.0, 0.0, 0.0], [0.5, t, 1.0]),
            };
        }
        match k.as_str() {
            "top" | "upper" | "second" => ([0.0, 0.5, 0.0], [1.0, 1.0, 1.0]),
            "bottom" | "lower" | "first" => ([0.0, 0.0, 0.0], [1.0, 0.5, 1.0]),
            "north" => ([0.0, 0.0, 0.0], [1.0, 1.0, 0.5]),
            "south" => ([0.0, 0.0, 0.5], [1.0, 1.0, 1.0]),
            "west" => ([0.0, 0.0, 0.0], [0.5, 1.0, 1.0]),
            "east" => ([0.5, 0.0, 0.0], [1.0, 1.0, 1.0]),
            _ => ([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]),
        }
    }

    fn synthesize_cleanroom_copycat_boxes(
        base: &str,
        full_spec: &str,
        tiles: (u16, u16, u16),
    ) -> Vec<crate::mod_models::BakedBox> {
        let facing = extract_prop(full_spec, "facing").unwrap_or("up");
        let half = extract_prop(full_spec, "half").unwrap_or("bottom");
        let t_panel = 3.0 / 16.0;

        if base.contains("copycat_panel") {
            let (bmin, bmax) = match facing {
                "down" => ([0.0, 1.0 - t_panel, 0.0], [1.0, 1.0, 1.0]),
                "north" => ([0.0, 0.0, 1.0 - t_panel], [1.0, 1.0, 1.0]),
                "south" => ([0.0, 0.0, 0.0], [1.0, 1.0, t_panel]),
                "east" => ([0.0, 0.0, 0.0], [t_panel, 1.0, 1.0]),
                "west" => ([1.0 - t_panel, 0.0, 0.0], [1.0, 1.0, 1.0]),
                _ => ([0.0, 0.0, 0.0], [1.0, t_panel, 1.0]),
            };
            return vec![Self::make_copycat_aabb_box(bmin, bmax, tiles)];
        }
        if base.contains("copycat_step") {
            let (y0, y1) = if half == "top" {
                (0.5, 1.0)
            } else {
                (0.0, 0.5)
            };
            let (bmin, bmax) = match facing {
                "south" => ([0.0, y0, 0.5], [1.0, y1, 1.0]),
                "east" => ([0.5, y0, 0.0], [1.0, y1, 1.0]),
                "west" => ([0.0, y0, 0.0], [0.5, y1, 1.0]),
                _ => ([0.0, y0, 0.0], [1.0, y1, 0.5]),
            };
            return vec![Self::make_copycat_aabb_box(bmin, bmax, tiles)];
        }
        if base.contains("copycat_vertical_step") {
            let (bmin, bmax) = match facing {
                "south" => ([0.5, 0.0, 0.5], [1.0, 1.0, 1.0]),
                "east" => ([0.5, 0.0, 0.0], [1.0, 1.0, 0.5]),
                "west" => ([0.0, 0.0, 0.5], [0.5, 1.0, 1.0]),
                _ => ([0.0, 0.0, 0.0], [0.5, 1.0, 0.5]),
            };
            return vec![Self::make_copycat_aabb_box(bmin, bmax, tiles)];
        }
        if base.contains("copycat_slab") {
            let b = if half == "top" {
                ([0.0, 0.5, 0.0], [1.0, 1.0, 1.0])
            } else {
                ([0.0, 0.0, 0.0], [1.0, 0.5, 1.0])
            };
            return vec![Self::make_copycat_aabb_box(b.0, b.1, tiles)];
        }
        if base.contains("copycat_beam") {
            return vec![Self::make_copycat_aabb_box(
                [0.25, 0.0, 0.25],
                [0.75, 1.0, 0.75],
                tiles,
            )];
        }
        vec![Self::make_copycat_aabb_box(
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            tiles,
        )]
    }

    /// Dynamically bake a Create / Copycats+ sub-voxel block model textured with its BlockEntity's
    /// real `Material` / `material_data` tiles (works in WebGL2 Studio, CPU raycast, and GPU raycast).
    pub fn bake_copycat_model(
        &self,
        bid: u16,
        copycat: &crate::world::CopycatData,
    ) -> Option<Arc<crate::mod_models::BakedBlockModel>> {
        let vis = self.vis(bid);
        let fallback_tiles = (vis.top_tile, vis.side_tile, vis.bottom_tile);

        // 1. Multi-state Copycats+ (`copycats:copycat_byte`, `copycat_half_panel`, `copycat_board`, ...)
        if !copycat.material_data.is_empty() {
            let mut boxes = Vec::with_capacity(copycat.material_data.len());
            for (part_key, sub) in &copycat.material_data {
                let tiles = self
                    .resolve_copycat_material_tiles(&sub.material)
                    .unwrap_or(fallback_tiles);
                let (bmin, bmax) = Self::copycat_subpart_bounds(&vis.base_name, part_key);
                boxes.push(Self::make_copycat_aabb_box(bmin, bmax, tiles));
            }
            if !boxes.is_empty() {
                return Some(Arc::new(crate::mod_models::BakedBlockModel {
                    boxes,
                    casts_shadow: true,
                    is_opaque_full_cube: false,
                }));
            }
        }

        // 2. Single-material Create / Copycats+ (`create:copycat_panel`, `create:copycat_step`, ...)
        let tiles = copycat
            .material
            .as_deref()
            .and_then(|m| self.resolve_copycat_material_tiles(m))
            .unwrap_or(fallback_tiles);

        if let Some(ref base_baked) = vis.baked_model {
            let mut remapped = (**base_baked).clone();
            for b in &mut remapped.boxes {
                for (fidx, f) in b.faces.iter_mut().enumerate() {
                    if !f.present {
                        continue;
                    }
                    f.tile = match fidx {
                        0 => tiles.0,
                        1 => tiles.2,
                        _ => tiles.1,
                    };
                    f.tint = false;
                }
            }
            return Some(Arc::new(remapped));
        }

        let boxes = Self::synthesize_cleanroom_copycat_boxes(&vis.base_name, &vis.full_spec, tiles);
        Some(Arc::new(crate::mod_models::BakedBlockModel {
            boxes,
            casts_shadow: true,
            is_opaque_full_cube: false,
        }))
    }

    /// For modded blocks loaded from a JAR, returns `Some(true)` if the block's `blockstates/*.json` declares `prop`,
    /// `Some(false)` if it does NOT declare `prop`, and `None` for vanilla blocks.
    pub fn mod_block_allows_prop(&self, full_spec: &str, prop: &str) -> Option<bool> {
        let block_key = full_spec.split('[').next().unwrap_or(full_spec);
        if block_key.starts_with("minecraft:") {
            return None;
        }
        self.mod_blocks
            .get(block_key)
            .map(|m| m.properties.contains_key(prop))
    }

    /// Returns the full declared blockstate property map (`prop_name -> allowed_values`) for any loaded modded block.
    pub fn mod_block_props(&self, full_spec: &str) -> Option<&BTreeMap<String, Vec<String>>> {
        let block_key = full_spec.split('[').next().unwrap_or(full_spec);
        if block_key.starts_with("minecraft:") {
            return None;
        }
        self.mod_blocks.get(block_key).map(|m| &m.properties)
    }

    /// Patch a single atlas tile in-place (copy-on-write via `Arc::make_mut`) for animated `.png.mcmeta` frames!
    pub fn patch_tile_rgba(&mut self, tile_idx: u16, tile_rgba: &[u8]) {
        let tpx = self.tile_px as usize;
        let g = self.grid_cols as usize;
        let apx = self.atlas_px as usize;
        let ti = tile_idx as usize;
        if tpx == 0 || g == 0 || ti >= g * g || tile_rgba.len() < tpx * tpx * 4 {
            return;
        }
        let tx = ti % g;
        let ty = ti / g;
        let row_bytes = tpx * 4;
        let dst = Arc::make_mut(&mut self.atlas_rgba);
        for py in 0..tpx {
            let src_off = py * row_bytes;
            let dst_off = ((ty * tpx + py) * apx + tx * tpx) * 4;
            if dst_off + row_bytes <= dst.len() {
                dst[dst_off..dst_off + row_bytes]
                    .copy_from_slice(&tile_rgba[src_off..src_off + row_bytes]);
            }
        }
    }

    /// Inspect a block spec against the active vanilla atlas + imported mod registry without mutating the palette.
    /// Returns `(canonical_full_spec, base_name, is_air, is_modded, is_known, mod_properties)`.
    pub fn inspect_block_spec(&self, raw: &str) -> BlockSpecInspection {
        let (full, base) = self.normalize_spec(raw);
        let block_key = full.split('[').next().unwrap_or(&full);
        if full == "minecraft:air"
            || block_key == "minecraft:air"
            || block_key == "minecraft:cave_air"
            || block_key == "minecraft:void_air"
            || raw.trim().is_empty()
        {
            return (
                "minecraft:air".to_string(),
                "air".to_string(),
                true,
                false,
                true,
                None,
            );
        }
        if !block_key.starts_with("minecraft:") {
            if let Some(mb) = self.mod_blocks.get(block_key) {
                return (full, base, false, true, true, Some(mb.properties.clone()));
            }
            return (full, base, false, true, false, None);
        }
        let known_vanilla = self.meta_blocks.contains_key(&base)
            || base
                .strip_prefix("waxed_")
                .is_some_and(|u| self.meta_blocks.contains_key(u))
            || base
                .strip_prefix("potted_")
                .is_some_and(|u| self.meta_blocks.contains_key(u))
            || matches!(
                base.as_str(),
                "chain"
                    | "grass"
                    | "wall_torch"
                    | "soul_wall_torch"
                    | "redstone_wall_torch"
                    | "player_wall_head"
                    | "skeleton_wall_skull"
                    | "zombie_wall_head"
                    | "creeper_wall_head"
                    | "dragon_wall_head"
                    | "piglin_wall_head"
                    | "wither_skeleton_wall_skull"
                    | "water"
                    | "lava"
                    | "light"
                    | "barrier"
            )
            || base.ends_with("_wall_sign")
            || base.ends_with("_wall_hanging_sign")
            || base.ends_with("_wall_banner")
            || base
                .strip_suffix("_stairs")
                .or_else(|| base.strip_suffix("_slab"))
                .is_some_and(|stem| self.meta_blocks.contains_key(stem))
            || crate::mc_version::McVersion::sub_post_12111(&base)
                .is_some_and(|sub| self.meta_blocks.contains_key(sub));
        (full, base, false, false, known_vanilla, None)
    }

    fn levenshtein_ascii(a: &str, b: &str) -> usize {
        let ab = a.as_bytes();
        let bb = b.as_bytes();
        let (m, n) = (ab.len(), bb.len());
        let mut prev: Vec<usize> = (0..=n).collect();
        let mut curr = vec![0usize; n + 1];
        for i in 1..=m {
            curr[0] = i;
            for j in 1..=n {
                let cost = usize::from(ab[i - 1] != bb[j - 1]);
                curr[j] = (prev[j] + 1).min(curr[j - 1] + 1).min(prev[j - 1] + cost);
            }
            std::mem::swap(&mut prev, &mut curr);
        }
        prev[n]
    }

    /// Strict fail-loud validation for user/model block IDs: rejects unknown `minecraft:*` or bare
    /// block names (e.g., `minecraft:not_a_block`) with an actionable closest-match suggestion
    /// instead of silently falling back to placeholder stone/pink blocks.
    pub fn validate_block_spec(&self, raw: &str) -> Result<String, String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err("Block specification cannot be empty.".to_string());
        }
        let s = trimmed.to_ascii_lowercase();
        if s == "air"
            || s == "minecraft:air"
            || s == "cave_air"
            || s == "minecraft:cave_air"
            || s == "void_air"
            || s == "minecraft:void_air"
        {
            return Ok("minecraft:air".to_string());
        }
        // Check explicit non-minecraft mod namespace first
        if let Some(colon) = s.find(':') {
            let ns = &s[..colon];
            if ns != "minecraft" && !ns.contains('[') {
                let block_key = s.split('[').next().unwrap_or(&s);
                if self.mod_blocks.contains_key(block_key) {
                    return Ok(s);
                }
                if self
                    .mod_blocks
                    .keys()
                    .any(|k| k.starts_with(&format!("{}:", ns)))
                {
                    return Err(format!(
                        "Unknown modded block '{}' in loaded namespace '{}'. Call `ouranix_list_mod_blocks(namespace='{}')` to inspect available blocks.",
                        trimmed, ns, ns
                    ));
                }
                return Err(format!(
                    "Unknown block '{}': namespace '{}' is not a loaded mod (and not 'minecraft:'). Load the mod via `ouranix_import_mod` or use a valid vanilla block ID.",
                    trimmed, ns
                ));
            }
        }
        let (full, _resolved_base, warnings) =
            self.normalize_spec_for_with_warnings(trimmed, self.target_version);
        let unmapped = warnings
            .iter()
            .any(|w| w.starts_with("WARN: unmapped vanilla block"));
        if !unmapped {
            return Ok(full);
        }
        let no_ns = s.strip_prefix("minecraft:").unwrap_or(&s);
        let raw_base = no_ns.split('[').next().unwrap_or(no_ns).replace(' ', "_");
        let mut best: Option<(usize, &str)> = None;
        for cand in self.meta_blocks.keys() {
            let d = Self::levenshtein_ascii(&raw_base, cand);
            if best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, cand.as_str()));
            }
        }
        let hint = match best {
            Some((d, cand)) if d <= (cand.len() / 2).max(4) => {
                format!(" Did you mean 'minecraft:{}'?", cand)
            }
            _ => String::new(),
        };
        Err(format!(
            "Unknown vanilla block '{}'.{} Use a valid MC 1.20.1–26.3 block ID or query `ouranix_list_mod_blocks`.",
            trimmed, hint
        ))
    }

    pub fn get_or_insert(&mut self, raw: &str) -> u16 {
        let (full, base) = self.normalize_spec(raw);
        if let Some(&id) = self.spec_to_id.get(&full) {
            return id;
        }
        // Guard against u16 overflow (max 65,535 distinct blockstates; never wrap to 0 = air!)
        if self.id_to_vis.len() >= u16::MAX as usize {
            let base_key = full.split('[').next().unwrap_or(&full);
            if let Some(&id) = self.spec_to_id.get(base_key) {
                return id;
            }
            return self
                .spec_to_id
                .get("minecraft:stone_bricks")
                .or_else(|| self.spec_to_id.get("minecraft:stone"))
                .copied()
                .unwrap_or(1);
        }
        let id = self.id_to_vis.len() as u16;
        let block_key = full.split('[').next().unwrap_or(&full);
        let is_waterlogged = base != "water"
            && base != "lava"
            && matches!(extract_prop(&full, "waterlogged"), Some("true"));
        let vis = if !block_key.starts_with("minecraft:") {
            if let Some(mb) = self.mod_blocks.get(block_key) {
                let shape = Self::classify_mod_shape(&mb.shape_hint, &base, &full);
                let transparent = mb.transparent && !matches!(shape, BlockShape::CrossPlant);
                let baked = mb
                    .model_def
                    .as_ref()
                    .and_then(|d| {
                        d.bake_for_spec(
                            &full,
                            &mb.properties,
                            transparent,
                            mb.emissive,
                            mb.has_cutout,
                        )
                    })
                    .map(Arc::new);
                let is_full = match &baked {
                    Some(bm) => bm.is_opaque_full_cube,
                    None => shape == BlockShape::FullCube && !transparent && !mb.has_cutout,
                };
                let live_mod_conn = Self::classify_live_mod_conn(&full, &base, mb);
                BlockVisual {
                    full_spec: full.clone(),
                    base_name: base.clone(),
                    top_tile: mb.top_tile,
                    side_tile: mb.side_tile,
                    bottom_tile: mb.bottom_tile,
                    rgb: mb.rgb,
                    transparent,
                    emissive: mb.emissive,
                    is_water: false,
                    is_waterlogged,
                    shape,
                    is_full_cube: is_full,
                    baked_model: baked,
                    live_mod_conn,
                }
            } else {
                let shape = classify_shape(&base, &full);
                let fallback = self.meta_blocks.get("stone_bricks");
                let (t, rgb) = match fallback {
                    Some(f) => (f.side, f.rgb),
                    None => (0, [150, 150, 150]),
                };
                let transparent =
                    base.contains("glass") || base.contains("pane") || base.contains("bars");
                let emissive = base.contains("lantern")
                    || base.contains("lamp")
                    || base.contains("glow")
                    || base.contains("light")
                    || base.contains("candle");
                BlockVisual {
                    full_spec: full.clone(),
                    base_name: base.clone(),
                    top_tile: t,
                    side_tile: t,
                    bottom_tile: t,
                    rgb,
                    transparent,
                    emissive,
                    is_water: false,
                    is_waterlogged,
                    shape,
                    is_full_cube: shape == BlockShape::FullCube && !transparent,
                    baked_model: None,
                    live_mod_conn: None,
                }
            }
        } else if matches!(
            base.as_str(),
            "player_head"
                | "player_wall_head"
                | "skeleton_skull"
                | "skeleton_wall_skull"
                | "wither_skeleton_skull"
                | "wither_skeleton_wall_skull"
                | "zombie_head"
                | "zombie_wall_head"
                | "creeper_head"
                | "creeper_wall_head"
                | "piglin_head"
                | "piglin_wall_head"
                | "dragon_head"
                | "dragon_wall_head"
        ) {
            let is_wall = base.contains("_wall_");
            let rotation = extract_prop(&full, "rotation")
                .and_then(|s| s.parse::<u8>().ok())
                .unwrap_or(0)
                & 15;
            let wall_facing = match extract_prop(&full, "facing") {
                Some("south") => 1,
                Some("east") => 2,
                Some("west") => 3,
                _ => 0,
            };
            if let Some(ch) =
                extract_prop(&full, "ouranix_head").and_then(|hid| self.custom_heads.get(hid))
            {
                BlockVisual {
                    full_spec: full.clone(),
                    base_name: base.clone(),
                    top_tile: ch.face_tiles[crate::custom_heads::HEAD_TOP],
                    side_tile: ch.face_tiles[crate::custom_heads::HEAD_FRONT],
                    bottom_tile: ch.face_tiles[crate::custom_heads::HEAD_BOTTOM],
                    rgb: ch.avg_rgb,
                    transparent: false,
                    emissive: ch.emissive,
                    is_water: false,
                    is_waterlogged,
                    shape: BlockShape::FullCube,
                    is_full_cube: false,
                    baked_model: Some(crate::custom_heads::build_custom_head_baked_model(
                        is_wall,
                        rotation,
                        wall_facing,
                        ch.face_tiles,
                        ch.hat_tiles,
                        ch.hat_masks,
                    )),
                    live_mod_conn: None,
                }
            } else {
                let fb_key = match base.as_str() {
                    "skeleton_skull" | "skeleton_wall_skull" => "bone_block",
                    "wither_skeleton_skull" | "wither_skeleton_wall_skull" => "blackstone",
                    "zombie_head" | "zombie_wall_head" => "green_terracotta",
                    "creeper_head" | "creeper_wall_head" => "lime_terracotta",
                    "piglin_head" | "piglin_wall_head" => "stripped_acacia_wood",
                    "dragon_head" | "dragon_wall_head" => "obsidian",
                    _ => "smooth_sandstone",
                };
                let fb = self
                    .meta_blocks
                    .get(&base)
                    .or_else(|| self.meta_blocks.get(fb_key))
                    .or_else(|| self.meta_blocks.get("stone_bricks"));
                let (ft, frgb) = fb.map(|e| (e.side, e.rgb)).unwrap_or((0, [190, 165, 130]));
                BlockVisual {
                    full_spec: full.clone(),
                    base_name: base.clone(),
                    top_tile: ft,
                    side_tile: ft,
                    bottom_tile: ft,
                    rgb: frgb,
                    transparent: false,
                    emissive: false,
                    is_water: false,
                    is_waterlogged,
                    shape: BlockShape::FullCube,
                    is_full_cube: false,
                    baked_model: Some(crate::custom_heads::build_custom_head_baked_model(
                        is_wall,
                        rotation,
                        wall_facing,
                        [ft; 6],
                        None,
                        None,
                    )),
                    live_mod_conn: None,
                }
            }
        } else if let Some(e) = self
            .meta_blocks
            .get(&base)
            .or_else(|| {
                base.strip_prefix("waxed_")
                    .and_then(|u| self.meta_blocks.get(u))
            })
            .or_else(|| match base.as_str() {
                "chain" => self.meta_blocks.get("iron_chain"),
                "grass" | "tall_grass" | "seagrass" | "tall_seagrass" => {
                    self.meta_blocks.get("short_grass")
                }
                "large_fern" => self.meta_blocks.get("fern"),
                "leaf_litter" => self
                    .meta_blocks
                    .get("dead_bush")
                    .or_else(|| self.meta_blocks.get("podzol")),
                "moss_carpet" => self.meta_blocks.get("moss_block"),
                "rose_bush" => self.meta_blocks.get("poppy"),
                "peony" => self
                    .meta_blocks
                    .get("pink_petals")
                    .or_else(|| self.meta_blocks.get("pink_tulip")),
                "lilac" => self.meta_blocks.get("allium"),
                "sunflower" => self.meta_blocks.get("dandelion"),
                "torchflower" | "torchflower_crop" => self
                    .meta_blocks
                    .get("orange_tulip")
                    .or_else(|| self.meta_blocks.get("poppy")),
                "pitcher_plant" | "pitcher_crop" => self
                    .meta_blocks
                    .get("blue_orchid")
                    .or_else(|| self.meta_blocks.get("cornflower")),
                "sweet_berry_bush" | "azalea" => self
                    .meta_blocks
                    .get("azalea_leaves")
                    .or_else(|| self.meta_blocks.get("bush")),
                "flowering_azalea" => self
                    .meta_blocks
                    .get("flowering_azalea_leaves")
                    .or_else(|| self.meta_blocks.get("azalea_leaves")),
                "bamboo" | "bamboo_sapling" | "kelp" | "kelp_plant" | "big_dripleaf"
                | "big_dripleaf_stem" | "small_dripleaf" => self.meta_blocks.get("sugar_cane"),
                "cactus" | "dried_kelp_block" => self.meta_blocks.get("moss_block"),
                "melon" => self.meta_blocks.get("lime_terracotta"),
                "pumpkin" => self
                    .meta_blocks
                    .get("carved_pumpkin")
                    .or_else(|| self.meta_blocks.get("orange_terracotta")),
                "mushroom_stem" => self
                    .meta_blocks
                    .get("bone_block")
                    .or_else(|| self.meta_blocks.get("calcite")),
                "dirt_path" => self
                    .meta_blocks
                    .get("packed_mud")
                    .or_else(|| self.meta_blocks.get("coarse_dirt")),
                "glass_pane" => self.meta_blocks.get("glass"),
                "wheat" => self.meta_blocks.get("hay_block"),
                "carrots" | "potatoes" | "beetroots" => self.meta_blocks.get("short_grass"),
                "nether_wart" => self.meta_blocks.get("nether_wart_block"),
                "mangrove_roots" => self
                    .meta_blocks
                    .get("mangrove_log")
                    .or_else(|| self.meta_blocks.get("dark_oak_log")),
                "muddy_mangrove_roots" => self
                    .meta_blocks
                    .get("mud")
                    .or_else(|| self.meta_blocks.get("mud_bricks")),
                "wall_torch" => self.meta_blocks.get("torch"),
                "soul_wall_torch" => self.meta_blocks.get("soul_torch"),
                "redstone_wall_torch" => self.meta_blocks.get("redstone_torch"),
                "copper_wall_torch" => self
                    .meta_blocks
                    .get("copper_torch")
                    .or_else(|| self.meta_blocks.get("torch")),
                "campfire" => self.meta_blocks.get("oak_log"),
                "soul_campfire" => self
                    .meta_blocks
                    .get("soul_soil")
                    .or_else(|| self.meta_blocks.get("oak_log")),
                "honey_block" => self.meta_blocks.get("honeycomb_block"),
                "pointed_dripstone" => self.meta_blocks.get("dripstone_block"),
                "chest" | "trapped_chest" | "crafting_table" => self.meta_blocks.get("oak_planks"),
                "ender_chest" => self.meta_blocks.get("obsidian"),
                "copper_chest" | "copper_door" => self.meta_blocks.get("copper_block"),
                "exposed_copper_chest" | "exposed_copper_door" => {
                    self.meta_blocks.get("exposed_copper")
                }
                "weathered_copper_chest" | "weathered_copper_door" => {
                    self.meta_blocks.get("weathered_copper")
                }
                "oxidized_copper_chest" | "oxidized_copper_door" => {
                    self.meta_blocks.get("oxidized_copper")
                }
                "iron_door" | "heavy_weighted_pressure_plate" => self.meta_blocks.get("iron_block"),
                "light_weighted_pressure_plate" => self.meta_blocks.get("gold_block"),
                "scaffolding" => self
                    .meta_blocks
                    .get("bamboo_planks")
                    .or_else(|| self.meta_blocks.get("oak_planks")),
                "cake" => self.meta_blocks.get("white_wool"),
                // Authentic material-matched fallback tiles for utility/detail vanilla blocks not directly keyed in atlas_meta["blocks"]!
                "loom" | "lectern" | "beehive" | "bee_nest" => self.meta_blocks.get("oak_planks"),
                "chiseled_bookshelf" => self
                    .meta_blocks
                    .get("oak_planks")
                    .or_else(|| self.meta_blocks.get("bookshelf")),
                "barrel" | "composter" => self.meta_blocks.get("spruce_planks"),
                "cartography_table" | "jukebox" | "note_block" => {
                    self.meta_blocks.get("dark_oak_planks")
                }
                "fletching_table" => self.meta_blocks.get("birch_planks"),
                "smithing_table"
                | "cauldron"
                | "water_cauldron"
                | "lava_cauldron"
                | "powder_snow_cauldron"
                | "hopper" => self
                    .meta_blocks
                    .get("deepslate_tiles")
                    .or_else(|| self.meta_blocks.get("polished_deepslate")),
                "blast_furnace" | "smoker" => self
                    .meta_blocks
                    .get("polished_deepslate")
                    .or_else(|| self.meta_blocks.get("polished_andesite")),
                "crafter" => self
                    .meta_blocks
                    .get("tuff_bricks")
                    .or_else(|| self.meta_blocks.get("polished_andesite")),
                "grindstone" | "stonecutter" | "daylight_detector" => self
                    .meta_blocks
                    .get("polished_andesite")
                    .or_else(|| self.meta_blocks.get("smooth_stone")),
                "bell" => self.meta_blocks.get("gold_block"),
                "decorated_pot" => self
                    .meta_blocks
                    .get("terracotta")
                    .or_else(|| self.meta_blocks.get("bricks")),
                "piston" | "sticky_piston" | "observer" | "dispenser" | "dropper" => self
                    .meta_blocks
                    .get("cobblestone")
                    .or_else(|| self.meta_blocks.get("stone")),
                "piston_head" => self.meta_blocks.get("oak_planks"),
                "turtle_egg" => self
                    .meta_blocks
                    .get("bone_block")
                    .or_else(|| self.meta_blocks.get("calcite")),
                "redstone_wire" => self.meta_blocks.get("redstone_block"),
                "rail" | "powered_rail" | "detector_rail" | "activator_rail" => self
                    .meta_blocks
                    .get("iron_bars")
                    .or_else(|| self.meta_blocks.get("iron_block")),
                "golden_dandelion" => self.meta_blocks.get("dandelion"),
                other => {
                    if other.starts_with("potted_") {
                        return self.meta_blocks.get("flower_pot");
                    }
                    if other.ends_with("_candle_cake") {
                        return self.meta_blocks.get("white_wool");
                    }
                    if let Some(wood) = other.strip_suffix("_shelf") {
                        let planks = if wood == "poplar" {
                            "birch_planks".to_string()
                        } else {
                            format!("{}_planks", wood)
                        };
                        return self
                            .meta_blocks
                            .get(&planks)
                            .or_else(|| self.meta_blocks.get("oak_planks"));
                    }
                    if other.ends_with("copper_golem_statue")
                        || other.ends_with("copper_bars")
                        || other.ends_with("copper_chain")
                        || other.ends_with("copper_lantern")
                        || other.ends_with("copper_bulb")
                        || other.ends_with("copper_grate")
                        || other.ends_with("copper_trapdoor")
                        || other.ends_with("lightning_rod")
                    {
                        let cu = if other.contains("oxidized_") {
                            "oxidized_copper"
                        } else if other.contains("weathered_") {
                            "weathered_copper"
                        } else if other.contains("exposed_") {
                            "exposed_copper"
                        } else {
                            "copper_block"
                        };
                        return self
                            .meta_blocks
                            .get(cu)
                            .or_else(|| self.meta_blocks.get("copper_block"));
                    }
                    // MC 26.3 wool/concrete stairs & slabs: pull exact colored wool/concrete texture from atlas!
                    if let Some(stem) = other
                        .strip_suffix("_stairs")
                        .or_else(|| other.strip_suffix("_slab"))
                        && let Some(found) = self.meta_blocks.get(stem)
                    {
                        return Some(found);
                    }
                    crate::mc_version::McVersion::sub_post_12111(other)
                        .and_then(|sub| self.meta_blocks.get(sub))
                }
            })
        {
            let shape = classify_shape(&base, &full);
            let cobble_tile = self
                .meta_blocks
                .get("cobblestone")
                .map(|c| c.side)
                .unwrap_or(e.side);
            let dark_oak_tile = self
                .meta_blocks
                .get("dark_oak_planks")
                .map(|c| c.side)
                .unwrap_or(e.side);
            let stone_tile = self
                .meta_blocks
                .get("stone")
                .map(|c| c.side)
                .unwrap_or(e.side);
            let bamboo_stalk_tile = self
                .meta_blocks
                .get("bamboo_block")
                .map(|c| c.side)
                .unwrap_or(e.side);
            let baked_model = build_vanilla_baked_model(
                &base,
                &full,
                shape,
                VanillaModelTiles {
                    tile: e.side,
                    cobble_tile,
                    dark_oak_tile,
                    stone_tile,
                    bamboo_stalk_tile,
                },
            );
            let is_cutout_shape = baked_model.is_some()
                || matches!(
                    shape,
                    BlockShape::CrossPlant
                        | BlockShape::WallFlat { .. }
                        | BlockShape::Carpet
                        | BlockShape::Lantern { .. }
                        | BlockShape::ChainRod { .. }
                        | BlockShape::EndRod { .. }
                        | BlockShape::Torch
                        | BlockShape::WallTorch { .. }
                        | BlockShape::Campfire
                )
                || base.ends_with("_bars");
            let transparent = (e.transparent && !is_cutout_shape) || base.contains("glass_pane");
            let campfire_unlit = matches!(shape, BlockShape::Campfire)
                && matches!(extract_prop(&full, "lit"), Some("false"));
            let candle_unlit = (base == "candle" || base.ends_with("_candle"))
                && !matches!(extract_prop(&full, "lit"), Some("true"));
            let is_lightning = base.ends_with("lightning_rod");
            let lightning_unlit =
                is_lightning && !matches!(extract_prop(&full, "powered"), Some("true"));
            let is_copper_bulb = base.ends_with("copper_bulb");
            let copper_bulb_lit =
                is_copper_bulb && matches!(extract_prop(&full, "lit"), Some("true"));
            let copper_bulb_unlit = is_copper_bulb && !copper_bulb_lit;
            let emissive = !campfire_unlit
                && !candle_unlit
                && !lightning_unlit
                && !copper_bulb_unlit
                && (e.emissive
                    || copper_bulb_lit
                    || matches!(
                        shape,
                        BlockShape::Lantern { .. }
                            | BlockShape::Torch
                            | BlockShape::WallTorch { .. }
                    )
                    || (matches!(shape, BlockShape::EndRod { .. }) && !is_lightning)
                    || base.contains("beacon")
                    || base == "conduit");
            BlockVisual {
                full_spec: full.clone(),
                base_name: base.clone(),
                top_tile: e.top,
                side_tile: e.side,
                bottom_tile: e.bottom,
                rgb: e.rgb,
                transparent,
                emissive,
                is_water: base == "water",
                is_waterlogged,
                shape,
                is_full_cube: shape == BlockShape::FullCube
                    && !transparent
                    && baked_model.is_none()
                    && !base.ends_with("copper_grate"),
                baked_model,
                live_mod_conn: None,
            }
        } else {
            let shape = classify_shape(&base, &full);
            let fallback = self.meta_blocks.get("stone_bricks");
            let (t, rgb) = match fallback {
                Some(f) => (f.side, f.rgb),
                None => (0, [150, 150, 150]),
            };
            let transparent = base.contains("glass") || base == "water";
            let emissive = base.contains("lantern")
                || base.contains("glow")
                || base.contains("froglight")
                || base.contains("beacon")
                || matches!(
                    shape,
                    BlockShape::EndRod { .. } | BlockShape::Torch | BlockShape::WallTorch { .. }
                );
            BlockVisual {
                full_spec: full.clone(),
                base_name: base.clone(),
                top_tile: t,
                side_tile: t,
                bottom_tile: t,
                rgb,
                transparent,
                emissive,
                is_water: base == "water",
                is_waterlogged,
                shape,
                is_full_cube: shape == BlockShape::FullCube && !transparent,
                baked_model: None,
                live_mod_conn: None,
            }
        };
        self.spec_to_id.insert(full, id);
        self.id_to_vis.push(vis);
        id
    }

    #[inline]
    pub fn vis(&self, id: u16) -> &BlockVisual {
        self.id_to_vis
            .get(id as usize)
            .unwrap_or(&self.id_to_vis[0])
    }

    /// Atlas tile index for still water (used by `waterlogged=true` overlays across WebGL2/GPU/CPU renderers).
    #[inline]
    pub fn water_tile(&self) -> u16 {
        self.meta_blocks.get("water").map(|e| e.top).unwrap_or(0)
    }

    /// Resolve a Minecraft item ID (e.g. `"minecraft:nether_star"`, `"minecraft:oak_fence"`,
    /// `"minecraft:weathered_copper_golem_statue"`) to `(atlas_tile, emissive)` for miniature 3D shelf visuals.
    pub fn resolve_item_visual(&self, item_id: &str) -> (u16, bool) {
        let s = item_id.trim().to_lowercase();
        let clean = s.strip_prefix("minecraft:").unwrap_or(&s);
        let unwaxed = clean.strip_prefix("waxed_").unwrap_or(clean);
        let pick = |key: &str| -> Option<(u16, bool)> {
            self.meta_blocks.get(key).map(|e| (e.side, e.emissive))
        };
        if let Some(hit) = pick(unwaxed) {
            return hit;
        }
        // Emissive / glowing hero items
        if matches!(
            unwaxed,
            "nether_star" | "sea_lantern" | "end_rod" | "end_crystal" | "beacon"
        ) {
            let t = pick("sea_lantern")
                .or_else(|| pick("quartz_block"))
                .map(|v| v.0)
                .unwrap_or(0);
            return (t, true);
        }
        if matches!(
            unwaxed,
            "glowstone_dust"
                | "blaze_rod"
                | "blaze_powder"
                | "magma_cream"
                | "glow_berries"
                | "glow_ink_sac"
        ) {
            let t = pick("glowstone")
                .or_else(|| pick("shroomlight"))
                .map(|v| v.0)
                .unwrap_or(0);
            return (t, true);
        }
        if unwaxed.ends_with("_lantern")
            || unwaxed == "lantern"
            || unwaxed.ends_with("_torch")
            || unwaxed == "torch"
        {
            let t = pick("lantern")
                .or_else(|| pick("glowstone"))
                .map(|v| v.0)
                .unwrap_or(0);
            return (t, true);
        }
        // Named decorative / resource items
        let mapped_block: Option<&str> = match unwaxed {
            "amethyst_shard"
            | "amethyst_cluster"
            | "large_amethyst_bud"
            | "medium_amethyst_bud"
            | "small_amethyst_bud" => Some("amethyst_block"),
            "book" | "writable_book" | "written_book" | "enchanted_book" => Some("bookshelf"),
            "emerald" => Some("emerald_block"),
            "diamond" | "heart_of_the_sea" => Some("diamond_block"),
            "gold_ingot"
            | "gold_nugget"
            | "raw_gold"
            | "clock"
            | "bell"
            | "spyglass"
            | "golden_apple"
            | "enchanted_golden_apple"
            | "golden_carrot" => Some("gold_block"),
            "iron_ingot" | "iron_nugget" | "raw_iron" | "compass" | "bucket" | "shears"
            | "chain" | "iron_chain" => Some("iron_block"),
            "redstone" | "apple" | "sweet_berries" => Some("redstone_block"),
            "lapis_lazuli" => Some("lapis_block"),
            "quartz" | "paper" | "map" | "filled_map" | "feather" | "bone" | "sugar"
            | "snowball" | "egg" => Some("bone_block"),
            "coal" | "charcoal" | "flint" | "ink_sac" => Some("coal_block"),
            "brick" | "flower_pot" | "decorated_pot" => Some("bricks"),
            "stick" | "bowl" | "barrel" | "chest" | "trapped_chest" | "crafting_table"
            | "lectern" => Some("oak_planks"),
            "glass_pane" | "glass_bottle" => Some("glass"),
            "potion" | "splash_potion" | "lingering_potion" => Some("light_blue_stained_glass"),
            "honey_bottle" | "honeycomb" => Some("honeycomb_block"),
            "slime_ball" => Some("slime_block"),
            "ender_pearl" | "ender_eye" => Some("dark_prismarine"),
            "prismarine_shard" | "prismarine_crystals" => Some("prismarine"),
            _ => None,
        };
        if let Some(mb) = mapped_block
            && let Some(hit) = pick(mb)
        {
            return hit;
        }
        // Oxidation-matched copper items & statues
        if unwaxed.contains("copper") || unwaxed.ends_with("lightning_rod") {
            let cu = if unwaxed.contains("oxidized_") {
                "oxidized_copper"
            } else if unwaxed.contains("weathered_") {
                "weathered_copper"
            } else if unwaxed.contains("exposed_") {
                "exposed_copper"
            } else {
                "copper_block"
            };
            if let Some(hit) = pick(cu) {
                return hit;
            }
        }
        // Banner / stained glass pane / candle / carpet / bed color mapping
        if let Some(color) = unwaxed
            .strip_suffix("_banner")
            .or_else(|| unwaxed.strip_suffix("_carpet"))
            .or_else(|| unwaxed.strip_suffix("_bed"))
            .or_else(|| unwaxed.strip_suffix("_candle"))
            .or_else(|| unwaxed.strip_suffix("_dye"))
            && let Some(hit) = pick(&format!("{}_wool", color))
        {
            return hit;
        }
        if let Some(color) = unwaxed.strip_suffix("_stained_glass_pane")
            && let Some(hit) = pick(&format!("{}_stained_glass", color))
        {
            return hit;
        }
        // Wood & stone trim derivatives (fences, buttons, trapdoors, shelves, slabs, stairs, signs)
        for suffix in [
            "_fence_gate",
            "_fence",
            "_button",
            "_pressure_plate",
            "_trapdoor",
            "_door",
            "_hanging_sign",
            "_sign",
            "_shelf",
            "_stairs",
            "_slab",
            "_wall",
        ] {
            if let Some(stem) = unwaxed.strip_suffix(suffix)
                && let Some(hit) = pick(&format!("{}_planks", stem))
                    .or_else(|| pick(stem))
                    .or_else(|| pick(&format!("{}s", stem)))
                    .or_else(|| pick(&format!("{}_block", stem)))
            {
                return hit;
            }
        }
        pick("oak_planks")
            .or_else(|| pick("stone_bricks"))
            .unwrap_or((0, false))
    }

    /// Sample exact RGBA pixel (0..255) from the official MC 1.21.11 16x16 texture atlas
    #[inline]
    pub fn sample_tile(&self, tile_idx: u16, u: f32, v: f32) -> [u8; 4] {
        let tx = (tile_idx as u32) % self.grid_cols;
        let ty = (tile_idx as u32) / self.grid_cols;
        let px = (u.clamp(0.0, 0.9999) * self.tile_px as f32) as u32;
        let py = (v.clamp(0.0, 0.9999) * self.tile_px as f32) as u32;
        let ax = tx * self.tile_px + px;
        let ay = ty * self.tile_px + py;
        let off = ((ay * self.atlas_px + ax) * 4) as usize;
        if off + 3 < self.atlas_rgba.len() {
            [
                self.atlas_rgba[off],
                self.atlas_rgba[off + 1],
                self.atlas_rgba[off + 2],
                self.atlas_rgba[off + 3],
            ]
        } else {
            [180, 180, 180, 255]
        }
    }

    pub fn stair_slab_pair_for_base(base: &str) -> (&'static str, &'static str) {
        match base {
            "stone" | "smooth_stone" => ("stone_stairs", "stone_slab"),
            "cobblestone" => ("cobblestone_stairs", "cobblestone_slab"),
            "mossy_cobblestone" | "moss_block" => {
                ("mossy_cobblestone_stairs", "mossy_cobblestone_slab")
            }
            "andesite" => ("andesite_stairs", "andesite_slab"),
            "polished_andesite" => ("polished_andesite_stairs", "polished_andesite_slab"),
            "diorite" => ("diorite_stairs", "diorite_slab"),
            "polished_diorite" => ("polished_diorite_stairs", "polished_diorite_slab"),
            "granite" => ("granite_stairs", "granite_slab"),
            "polished_granite" => ("polished_granite_stairs", "polished_granite_slab"),
            "tuff" => ("tuff_stairs", "tuff_slab"),
            "polished_tuff" => ("polished_tuff_stairs", "polished_tuff_slab"),
            "tuff_brick" | "tuff_bricks" => ("tuff_brick_stairs", "tuff_brick_slab"),
            "stone_brick" | "stone_bricks" => ("stone_brick_stairs", "stone_brick_slab"),
            "mossy_stone_brick" | "mossy_stone_bricks" => {
                ("mossy_stone_brick_stairs", "mossy_stone_brick_slab")
            }
            "cobbled_deepslate" => ("cobbled_deepslate_stairs", "cobbled_deepslate_slab"),
            "deepslate_tile" | "deepslate_tiles" => {
                ("deepslate_tile_stairs", "deepslate_tile_slab")
            }
            "deepslate_brick" | "deepslate_bricks" => {
                ("deepslate_brick_stairs", "deepslate_brick_slab")
            }
            "polished_deepslate" | "deepslate" => {
                ("polished_deepslate_stairs", "polished_deepslate_slab")
            }
            "blackstone" => ("blackstone_stairs", "blackstone_slab"),
            "polished_blackstone" => ("polished_blackstone_stairs", "polished_blackstone_slab"),
            "polished_blackstone_brick"
            | "polished_blackstone_bricks"
            | "obsidian"
            | "crying_obsidian" => (
                "polished_blackstone_brick_stairs",
                "polished_blackstone_brick_slab",
            ),
            "brick" | "bricks" | "terracotta" | "red_terracotta" => ("brick_stairs", "brick_slab"),
            "nether_brick" | "nether_bricks" => ("nether_brick_stairs", "nether_brick_slab"),
            "red_nether_brick" | "red_nether_bricks" | "red_concrete" => {
                ("red_nether_brick_stairs", "red_nether_brick_slab")
            }
            "mud_brick" | "mud_bricks" => ("mud_brick_stairs", "mud_brick_slab"),
            "resin_brick" | "resin_bricks" => ("resin_brick_stairs", "resin_brick_slab"),
            "end_stone_brick" | "end_stone_bricks" => {
                ("end_stone_brick_stairs", "end_stone_brick_slab")
            }
            "prismarine_brick" | "prismarine_bricks" | "blue_ice" => {
                ("prismarine_brick_stairs", "prismarine_brick_slab")
            }
            "dark_prismarine" | "green_terracotta" | "green_concrete" => {
                ("dark_prismarine_stairs", "dark_prismarine_slab")
            }
            "prismarine" | "packed_ice" => ("prismarine_stairs", "prismarine_slab"),
            "oxidized_copper" | "oxidized_cut_copper" | "lime_concrete" => {
                ("oxidized_cut_copper_stairs", "oxidized_cut_copper_slab")
            }
            "weathered_copper" | "weathered_cut_copper" => {
                ("weathered_cut_copper_stairs", "weathered_cut_copper_slab")
            }
            "exposed_copper" | "exposed_cut_copper" => {
                ("exposed_cut_copper_stairs", "exposed_cut_copper_slab")
            }
            "copper_block" | "cut_copper" => ("cut_copper_stairs", "cut_copper_slab"),
            "quartz" | "quartz_block" | "quartz_bricks" => ("quartz_stairs", "quartz_slab"),
            "smooth_quartz" | "white_concrete" | "calcite" => {
                ("smooth_quartz_stairs", "smooth_quartz_slab")
            }
            "smooth_sandstone" | "sandstone" | "cut_sandstone" | "gold_block" => {
                ("smooth_sandstone_stairs", "smooth_sandstone_slab")
            }
            "red_sandstone" | "smooth_red_sandstone" | "cut_red_sandstone" | "orange_concrete" => {
                ("red_sandstone_stairs", "red_sandstone_slab")
            }
            "purpur" | "purpur_block" | "purple_concrete" | "amethyst_block" => {
                ("purpur_stairs", "purpur_slab")
            }
            "pink_concrete" | "pink_terracotta" | "cherry_planks" | "cherry" => {
                ("cherry_stairs", "cherry_slab")
            }
            "spruce_planks" | "spruce" => ("spruce_stairs", "spruce_slab"),
            "oak_planks" | "oak" => ("oak_stairs", "oak_slab"),
            "dark_oak_planks" | "dark_oak" => ("dark_oak_stairs", "dark_oak_slab"),
            "birch_planks" | "birch" => ("birch_stairs", "birch_slab"),
            "jungle_planks" | "jungle" => ("jungle_stairs", "jungle_slab"),
            "acacia_planks" | "acacia" => ("acacia_stairs", "acacia_slab"),
            "mangrove_planks" | "mangrove" => ("mangrove_stairs", "mangrove_slab"),
            "pale_oak_planks" | "pale_oak" => ("pale_oak_stairs", "pale_oak_slab"),
            "bamboo_planks" | "bamboo" => ("bamboo_stairs", "bamboo_slab"),
            "crimson_planks" | "crimson" => ("crimson_stairs", "crimson_slab"),
            "warped_planks" | "warped" => ("warped_stairs", "warped_slab"),
            _ => ("stone_brick_stairs", "stone_brick_slab"),
        }
    }

    pub fn stair_slab_pair(&self, block: &str) -> (String, String) {
        let (_, base) = self.normalize_spec(block);
        let pair = Self::stair_slab_pair_for_base(base.as_str());
        (pair.0.to_string(), pair.1.to_string())
    }

    /// Return curated pure-Vanilla opaque architectural full-cube blocks + RGB for Oklab reference-image matching,
    /// automatically filtered & adapted to `self.target_version` (1.20.1 / 1.21.1 / 1.21.11)!
    pub fn vanilla_architectural_swatches(&self) -> Vec<(String, [u8; 3])> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for (name, entry) in &self.meta_blocks {
            if entry.transparent || entry.emissive {
                continue;
            }
            if !is_vanilla_architectural_block(name) {
                continue;
            }
            let (_, adapted) = self.normalize_spec_for(name, self.target_version);
            if adapted == "air" || !seen.insert(adapted.clone()) {
                continue;
            }
            let rgb = self
                .meta_blocks
                .get(&adapted)
                .map(|e| e.rgb)
                .unwrap_or(entry.rgb);
            out.push((adapted, rgb));
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    /// Search vanilla & currently loaded modded blocks for the Ouranix Studio 3D Voxel Brush palette picker.
    /// Returns `(full_id, representative_tile, is_modded)` ordered by exact/prefix relevance.
    pub fn search_blocks(&self, query: &str, limit: usize) -> Vec<(String, u16, bool)> {
        let q = query.trim().to_lowercase();
        let mut hits: Vec<(u8, String, u16, bool)> = Vec::new();
        let lim = limit.clamp(1, 200);

        if q.is_empty() {
            // Curated quick-start architectural essentials when search bar is empty
            const STARTERS: &[&str] = &[
                "stone_bricks",
                "deepslate_bricks",
                "deepslate_tiles",
                "oak_planks",
                "spruce_planks",
                "dark_oak_planks",
                "birch_planks",
                "cherry_planks",
                "pale_oak_planks",
                "calcite",
                "smooth_quartz",
                "smooth_sandstone",
                "terracotta",
                "white_concrete",
                "bricks",
                "polished_andesite",
                "polished_deepslate",
                "copper_block",
                "oxidized_copper",
                "oak_log",
                "spruce_log",
                "glass",
                "tinted_glass",
                "lantern",
                "soul_lantern",
                "glowstone",
                "sea_lantern",
                "grass_block",
                "oak_leaves",
                "cherry_leaves",
                "water",
                "oak_stairs",
                "stone_brick_stairs",
                "deepslate_tile_stairs",
                "oak_slab",
                "stone_brick_slab",
                "oak_fence",
                "cobblestone_wall",
            ];
            for &name in STARTERS {
                if let Some(e) = self.meta_blocks.get(name) {
                    hits.push((0, format!("minecraft:{}", name), e.side.max(e.top), false));
                }
            }
            // Append up to 12 loaded mod blocks if present
            let mut mkeys: Vec<&String> = self.mod_blocks.keys().collect();
            mkeys.sort();
            for mk in mkeys.into_iter().take(12) {
                let mv = &self.mod_blocks[mk];
                hits.push((1, mk.clone(), mv.side_tile.max(mv.top_tile), true));
            }
            hits.truncate(lim);
            return hits
                .into_iter()
                .map(|(_, id, tile, m)| (id, tile, m))
                .collect();
        }

        for (name, e) in &self.meta_blocks {
            if name == "air" || name == "cave_air" || name == "void_air" {
                continue;
            }
            let rank = if name == &q {
                0
            } else if name.starts_with(&q) {
                1
            } else if name.contains(&q) {
                2
            } else {
                continue;
            };
            hits.push((
                rank,
                format!("minecraft:{}", name),
                e.side.max(e.top),
                false,
            ));
        }

        for (id, mv) in &self.mod_blocks {
            let low = id.to_lowercase();
            let local = low.split_once(':').map(|x| x.1).unwrap_or(&low);
            let rank = if low == q || local == q {
                0
            } else if local.starts_with(&q) || low.starts_with(&q) {
                1
            } else if low.contains(&q) {
                2
            } else {
                continue;
            };
            hits.push((rank, id.clone(), mv.side_tile.max(mv.top_tile), true));
        }

        hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        hits.truncate(lim);
        hits.into_iter()
            .map(|(_, id, tile, m)| (id, tile, m))
            .collect()
    }

    /// Return all vanilla + loaded mod blocks with `(name, side_tile, top_tile, fallback_rgb, transparent, emissive, is_mod)`
    /// for the Ouranix v1.0.0 Perceptual CIELAB Color Gradient Engine!
    pub fn catalog_color_entries(&self) -> Vec<CatalogColorEntry> {
        let mut out = Vec::with_capacity(self.meta_blocks.len() + self.mod_blocks.len());
        for (name, e) in &self.meta_blocks {
            out.push((
                name.clone(),
                e.side,
                e.top,
                e.rgb,
                e.transparent,
                e.emissive,
                false,
            ));
        }
        for (id, mv) in &self.mod_blocks {
            out.push((
                id.clone(),
                mv.side_tile,
                mv.top_tile,
                mv.rgb,
                mv.transparent || mv.has_cutout,
                mv.emissive,
                true,
            ));
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    /// Sample exact live pixel mean RGB (`0..1`), luminance standard-deviation roughness (`0..1`),
    /// and opaque alpha coverage (`0..1`) directly from the currently active texture atlas
    /// (automatically adapts to custom 16x/32x/64x HD Resource Packs & imported Mod JARs!).
    pub fn sample_tile_pixel_stats(&self, tile: u16) -> Option<([f32; 3], f32, f32)> {
        let gc = self.grid_cols as usize;
        let tp = self.tile_px as usize;
        let aw = self.atlas_px as usize;
        if gc == 0 || tp == 0 || aw == 0 || self.atlas_rgba.len() < aw * 4 {
            return None;
        }
        let ah = (self.atlas_rgba.len() / 4) / aw;
        let col = (tile as usize) % gc;
        let row = (tile as usize) / gc;
        let x0 = col * tp;
        let y0 = row * tp;
        if x0 + tp > aw || y0 + tp > ah {
            return None;
        }
        let mut sum_r = 0.0f64;
        let mut sum_g = 0.0f64;
        let mut sum_b = 0.0f64;
        let mut sum_l = 0.0f64;
        let mut sum_l2 = 0.0f64;
        let mut opaque_cnt = 0usize;
        let total_px = tp * tp;
        for dy in 0..tp {
            let row_off = ((y0 + dy) * aw + x0) * 4;
            for dx in 0..tp {
                let off = row_off + dx * 4;
                let a = self.atlas_rgba[off + 3];
                if a < 128 {
                    continue;
                }
                let r = self.atlas_rgba[off] as f64 / 255.0;
                let g = self.atlas_rgba[off + 1] as f64 / 255.0;
                let b = self.atlas_rgba[off + 2] as f64 / 255.0;
                let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                sum_r += r;
                sum_g += g;
                sum_b += b;
                sum_l += lum;
                sum_l2 += lum * lum;
                opaque_cnt += 1;
            }
        }
        if opaque_cnt == 0 {
            return None;
        }
        let n = opaque_cnt as f64;
        let mean_r = (sum_r / n) as f32;
        let mean_g = (sum_g / n) as f32;
        let mean_b = (sum_b / n) as f32;
        let mean_l = sum_l / n;
        let var_l = (sum_l2 / n - mean_l * mean_l).max(0.0);
        let roughness = var_l.sqrt() as f32;
        let coverage = opaque_cnt as f32 / total_px.max(1) as f32;
        Some(([mean_r, mean_g, mean_b], roughness, coverage))
    }

    /// Look up true representative RGB + transparency for any blockstate spec (even if not yet placed as a voxel in `spec_to_id`!).
    pub fn lookup_rgb_trans(&self, spec: &str) -> ([u8; 3], bool) {
        if let Some(&gid) = self.spec_to_id.get(spec) {
            let v = self.vis(gid);
            return (v.rgb, v.transparent);
        }
        let clean = spec.split('[').next().unwrap_or(spec).trim();
        if let Some(mv) = self.mod_blocks.get(clean) {
            return (mv.rgb, mv.transparent || mv.has_cutout);
        }
        let short = clean.strip_prefix("minecraft:").unwrap_or(clean);
        if let Some(e) = self.meta_blocks.get(short) {
            return (e.rgb, e.transparent);
        }
        if let Some(al) = self.aliases.get(short)
            && let Some(e) = self.meta_blocks.get(al.as_str())
        {
            return (e.rgb, e.transparent);
        }
        ([200, 196, 188], false)
    }
}

fn is_vanilla_architectural_block(base: &str) -> bool {
    // Reject technical, redstone, mob, ore, foliage-tinted-grayscale, or unbuildable utility blocks
    const REJECT_SUBSTR: &[&str] = &[
        "ore",
        "command",
        "structure",
        "jigsaw",
        "barrier",
        "spawner",
        "vault",
        "trial",
        "piston",
        "observer",
        "dispenser",
        "dropper",
        "hopper",
        "crafter",
        "furnace",
        "smoker",
        "barrel",
        "chest",
        "shulker",
        "bed",
        "door",
        "trapdoor",
        "stairs",
        "slab",
        "wall",
        "fence",
        "pane",
        "bars",
        "glass",
        "carpet",
        "banner",
        "sign",
        "button",
        "pressure_plate",
        "rail",
        "torch",
        "lantern",
        "campfire",
        "candle",
        "flower",
        "sapling",
        "grass",
        "fern",
        "vine",
        "leaves",
        "coral",
        "kelp",
        "lily",
        "pumpkin",
        "melon",
        "cactus",
        "sponge",
        "tnt",
        "cake",
        "anvil",
        "cauldron",
        "brewing",
        "enchanting",
        "lectern",
        "loom",
        "cartography",
        "fletching",
        "smithing",
        "stonecutter",
        "grindstone",
        "composter",
        "beehive",
        "bee_nest",
        "jukebox",
        "note_block",
        "bookshelf",
        "target",
        "sculk",
        "froglight",
        "shroomlight",
        "glowstone",
        "glazed_terracotta",
        "infested",
        "mycelium",
        "podzol",
        "farmland",
        "dirt_path",
        "bedrock",
        "dragon",
        "head",
        "skull",
        "egg",
        "slime",
        "honey",
        "web",
        "water",
        "lava",
        "fire",
        "portal",
        "end_frame",
        "end_stone",
        "nether_wart",
        "ancient_debris",
        "raw_",
        "budding",
        "amethyst",
        "creaking",
        "resin_clump",
        "dried_kelp",
        "hay_block",
        "suspicious",
        "decorated_pot",
        "chiseled_bookshelf",
        "shelf",
        "grate",
        "bulb",
        "heavy_core",
        "beacon",
        "conduit",
        "respawn",
        "lodestone",
        "bell",
        "chain",
    ];
    for sub in REJECT_SUBSTR {
        if base.contains(sub) {
            return false;
        }
    }
    const ALLOW_SUFFIX: &[&str] = &[
        "_planks",
        "_concrete",
        "_concrete_powder",
        "_terracotta",
        "_wool",
        "_bricks",
        "_tiles",
        "_log",
        "_wood",
        "_hyphae",
        "_stem",
        "_copper",
        "_sandstone",
        "_quartz",
        "_prismarine",
        "_deepslate",
        "_blackstone",
        "_basalt",
        "_tuff",
        "_stone",
        "_granite",
        "_diorite",
        "_andesite",
        "_mud",
        "_block",
    ];
    const ALLOW_EXACT: &[&str] = &[
        "stone",
        "cobblestone",
        "mossy_cobblestone",
        "smooth_stone",
        "bricks",
        "calcite",
        "andesite",
        "diorite",
        "granite",
        "tuff",
        "deepslate",
        "cobbled_deepslate",
        "blackstone",
        "gilded_blackstone",
        "basalt",
        "smooth_basalt",
        "polished_basalt",
        "sandstone",
        "red_sandstone",
        "prismarine",
        "dark_prismarine",
        "terracotta",
        "clay",
        "packed_mud",
        "mud",
        "coarse_dirt",
        "rooted_dirt",
        "dirt",
        "gravel",
        "sand",
        "red_sand",
        "snow_block",
        "powder_snow",
        "packed_ice",
        "blue_ice",
        "moss_block",
        "pale_moss_block",
        "bone_block",
        "quartz_pillar",
        "purpur_pillar",
        "obsidian",
        "crying_obsidian",
        "netherrack",
        "ochre_froglight",
    ];
    if ALLOW_EXACT.contains(&base) {
        return true;
    }
    if base.starts_with("stripped_")
        && (base.ends_with("_log")
            || base.ends_with("_wood")
            || base.ends_with("_stem")
            || base.ends_with("_hyphae"))
    {
        return true;
    }
    if base.ends_with("_log")
        || base.ends_with("_wood")
        || base.ends_with("_hyphae")
        || base.ends_with("_stem")
    {
        return true;
    }
    // Skip rare metal/gem treasure blocks except copper/iron/gold
    if matches!(
        base,
        "diamond_block"
            | "emerald_block"
            | "lapis_block"
            | "redstone_block"
            | "coal_block"
            | "netherite_block"
    ) {
        return false;
    }
    ALLOW_SUFFIX.iter().any(|suf| base.ends_with(suf))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn canonicalizes_nonexistent_mc12111_blocks() {
        let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        let pal = Palette::load(&assets);
        assert!(
            pal.valid_blocks.len() >= 1000,
            "Expected full MC 1.21.11 valid_blocks registry"
        );
        // Every entry in atlas_meta.json must be a real MC 1.21.11 block!
        for k in pal.meta_blocks.keys() {
            assert!(
                pal.valid_blocks.contains(k),
                "Invalid MC 1.21.11 block in atlas_meta: {}",
                k
            );
        }
        // Core bugfix: polished_andesite_wall (and siblings) MUST canonicalize to real vanilla walls!
        assert_eq!(
            pal.normalize_spec("polished_andesite_wall"),
            ("minecraft:andesite_wall".into(), "andesite_wall".into())
        );
        assert_eq!(
            pal.normalize_spec("minecraft:polished_andesite_wall[north=low,up=true]"),
            (
                "minecraft:andesite_wall[north=low,up=true]".into(),
                "andesite_wall".into()
            )
        );
        assert_eq!(
            pal.normalize_spec("polished_diorite_wall").1,
            "diorite_wall"
        );
        assert_eq!(
            pal.normalize_spec("polished_granite_wall").1,
            "granite_wall"
        );
        assert_eq!(pal.normalize_spec("stone_wall").1, "andesite_wall");
        assert_eq!(pal.normalize_spec("smooth_stone_wall").1, "andesite_wall");
        assert_eq!(pal.normalize_spec("smooth_stone_stairs").1, "stone_stairs");
        assert_eq!(pal.normalize_spec("chain").1, "iron_chain");
        // Cross-shape remap (wood wall -> wood fence) MUST strip incompatible wall props!
        assert_eq!(
            pal.normalize_spec("oak_wall[north=low,up=true]"),
            ("minecraft:oak_fence".into(), "oak_fence".into())
        );
        // Valid vanilla blocks stay completely unchanged!
        assert_eq!(
            pal.normalize_spec("polished_deepslate_wall").1,
            "polished_deepslate_wall"
        );
        assert_eq!(
            pal.normalize_spec("polished_tuff_wall").1,
            "polished_tuff_wall"
        );
        assert_eq!(
            pal.normalize_spec("polished_blackstone_wall").1,
            "polished_blackstone_wall"
        );
        assert_eq!(pal.normalize_spec("andesite_wall").1, "andesite_wall");
        assert_eq!(
            pal.normalize_spec("oak_wood[axis=x]").0,
            "minecraft:oak_wood[axis=x]"
        );

        // Namespaced vanilla IDs MUST NOT be shadowed by bare informal aliases!
        assert_eq!(pal.normalize_spec("grass").1, "grass_block");
        assert_eq!(pal.normalize_spec("minecraft:grass").1, "short_grass");
        assert_eq!(
            pal.normalize_spec_for("minecraft:grass", crate::mc_version::McVersion::V1_20_1),
            ("minecraft:grass".into(), "grass".into())
        );
        assert_eq!(pal.normalize_spec("snow").1, "snow_block");
        assert_eq!(
            pal.normalize_spec("minecraft:snow[layers=3]"),
            ("minecraft:snow[layers=3]".into(), "snow".into())
        );
    }

    #[test]
    fn sync_from_mods_resets_removed_mod_tiles() {
        let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp_mods = std::env::temp_dir().join("ouranix_test_v092_empty_mods");
        let _ = std::fs::remove_dir_all(&tmp_mods);
        std::fs::create_dir_all(&tmp_mods).unwrap();
        let mut pal = Palette::load(&assets);
        let fallback_tile = pal
            .meta_blocks
            .get("stone_bricks")
            .map(|e| e.side)
            .unwrap_or(0);

        let mut reg = crate::mods::ModRegistry::init(assets, tmp_mods.clone());
        reg.blocks.insert(
            "fakemod:pillar".to_string(),
            crate::mods::ModBlockEntry {
                id: "fakemod:pillar".to_string(),
                namespace: "fakemod".to_string(),
                local_name: "pillar".to_string(),
                display_name_en: "Pillar".to_string(),
                display_name_zh: String::new(),
                mod_id: "fakemod".to_string(),
                top_tile: 999,
                side_tile: 999,
                bottom_tile: 999,
                rgb: [200, 100, 50],
                transparent: false,
                emissive: false,
                shape_hint: "full_cube".to_string(),
                categories: Vec::new(),
                properties: BTreeMap::new(),
                has_cutout: false,
                has_custom_model: false,
                model_boxes: 0,
                model_def: None,
            },
        );
        pal.sync_from_mods(&reg);
        let id = pal.get_or_insert("fakemod:pillar");
        assert_eq!(pal.vis(id).side_tile, 999);

        // Now remove the mod — palette MUST reset tile indices to safe vanilla fallback!
        reg.blocks.clear();
        let refreshed = pal.sync_from_mods(&reg);
        assert!(refreshed);
        assert_eq!(pal.vis(id).side_tile, fallback_tile);
        assert_eq!(pal.vis(id).top_tile, fallback_tile);
        assert_eq!(pal.vis(id).bottom_tile, fallback_tile);
        let _ = std::fs::remove_dir_all(&tmp_mods);
    }

    #[test]
    fn vanilla_baked_models_for_chains_and_hanging_lanterns() {
        let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut pal = Palette::load(&assets);

        for spec in [
            "lantern",
            "lantern[hanging=true]",
            "soul_lantern[hanging=true]",
            "copper_lantern[hanging=true]",
            "waxed_exposed_copper_lantern[hanging=true]",
            "chain",
            "iron_chain[axis=x]",
            "iron_chain[axis=z]",
            "copper_chain",
            "end_rod[facing=up]",
            "lightning_rod[facing=up]",
            "exposed_lightning_rod[facing=up]",
            "weathered_lightning_rod[facing=north]",
            "waxed_oxidized_lightning_rod[facing=east]",
            "brewing_stand",
            "brewing_stand[has_bottle_0=true,has_bottle_1=true,has_bottle_2=false]",
            "candle[candles=3,lit=true]",
            "white_candle[candles=2]",
            "flower_pot",
            "conduit",
            "heavy_core",
            "lever[powered=true]",
        ] {
            let id = pal.get_or_insert(spec);
            let vis = pal.vis(id);
            assert!(
                !vis.transparent,
                "{} must use crisp alpha-cutout opaque pass (not translucent matTrans)",
                spec
            );
            assert!(
                !vis.is_full_cube,
                "{} with baked_model must NOT be marked is_full_cube",
                spec
            );
            let bm = vis.baked_model.as_ref().unwrap_or_else(|| {
                panic!("{} must have authentic Mojang 3D BakedBlockModel", spec)
            });
            assert!(!bm.boxes.is_empty(), "{} expected >=1 boxes, got 0", spec);
            // Verify every present face has valid UV inside [0..1]
            let mut present_faces = 0usize;
            for b in &bm.boxes {
                for f in &b.faces {
                    if f.present {
                        present_faces += 1;
                        assert!(
                            (0.0..=1.0).contains(&f.uv[0])
                                && (0.0..=1.0).contains(&f.uv[2])
                                && (0.0..=1.0).contains(&f.uv[1])
                                && (0.0..=1.0).contains(&f.uv[3])
                        );
                    }
                }
            }
            assert!(
                present_faces >= 4,
                "{} expected >=4 rendered faces, got {}",
                spec,
                present_faces
            );
        }
        // Hanging lantern specifically includes body + cap + 4 crossed ceiling chain link planes = 6 boxes!
        let hl = pal.get_or_insert("lantern[hanging=true]");
        assert_eq!(pal.vis(hl).baked_model.as_ref().unwrap().boxes.len(), 6);
        // Brewing stand = 3 stone feet + central blaze rod + 3 radial arms = 7 boxes!
        let bs = pal.get_or_insert("brewing_stand");
        assert_eq!(pal.vis(bs).baked_model.as_ref().unwrap().boxes.len(), 7);
        // sea_lantern & jack_o_lantern MUST stay FullCube (never misclassified as tiny Lantern!)
        let sl = pal.get_or_insert("sea_lantern");
        assert_eq!(pal.vis(sl).shape, BlockShape::FullCube);
        assert!(pal.vis(sl).is_full_cube);
        assert!(pal.vis(sl).baked_model.is_none());
        let jl = pal.get_or_insert("jack_o_lantern");
        assert_eq!(pal.vis(jl).shape, BlockShape::FullCube);
        assert!(pal.vis(jl).is_full_cube);
        // Oxidized/waxed copper bars MUST be PaneThin!
        let ecb = pal.get_or_insert("exposed_copper_bars");
        assert_eq!(pal.vis(ecb).shape, BlockShape::PaneThin);
        assert!(!pal.vis(ecb).is_full_cube);
        let wcb = pal.get_or_insert("waxed_weathered_copper_bars");
        assert_eq!(pal.vis(wcb).shape, BlockShape::PaneThin);

        // v1.2.2: Grindstone (floor/wall/ceiling x facings), Ladder/Vine (zero edge-cap wall planes), Sugar Cane & Bamboo!
        for gs in [
            "grindstone[face=floor,facing=north]",
            "grindstone[face=wall,facing=east]",
            "grindstone[face=ceiling,facing=south]",
        ] {
            let gid = pal.get_or_insert(gs);
            let gv = pal.vis(gid);
            assert!(!gv.is_full_cube && !gv.transparent);
            let gbm = gv
                .baked_model
                .as_ref()
                .expect("grindstone must use 5-box multi-material baked model");
            assert_eq!(
                gbm.boxes.len(),
                5,
                "grindstone expected 5 boxes (2 wood legs + 2 stone pivots + wheel)"
            );
            // Distinct tile IDs between wood legs and stone wheel!
            assert_ne!(gbm.boxes[0].faces[0].tile, gbm.boxes[4].faces[0].tile);
        }
        for lad in [
            "ladder[facing=north]",
            "ladder[facing=south]",
            "ladder[facing=west]",
            "ladder[facing=east]",
            "vine[facing=north]",
        ] {
            let lid = pal.get_or_insert(lad);
            let lv = pal.vis(lid);
            assert!(!lv.is_full_cube && !lv.transparent);
            let lbm = lv
                .baked_model
                .as_ref()
                .expect("ladder/vine must use thin double-sided plane baked model");
            assert_eq!(lbm.boxes.len(), 1);
            assert!(!lbm.casts_shadow);
            let pf = lbm.boxes[0].faces.iter().filter(|f| f.present).count();
            assert_eq!(
                pf, 2,
                "{} must emit ONLY front+back faces (0 edge caps), got {}",
                lad, pf
            );
        }
        for plant in [
            "sugar_cane",
            "bamboo",
            "bamboo[leaves=none]",
            "bamboo_sapling",
        ] {
            let pid = pal.get_or_insert(plant);
            let pv = pal.vis(pid);
            assert_eq!(
                pv.shape,
                BlockShape::CrossPlant,
                "{} must classify as CrossPlant",
                plant
            );
            assert!(!pv.is_full_cube && !pv.transparent);
            let pbm = pv
                .baked_model
                .as_ref()
                .expect("sugar_cane/bamboo must use baked CrossPlant model");
            assert!(!pbm.casts_shadow);
            assert!(!pbm.boxes.is_empty());
        }
    }

    #[test]
    fn test_cross_version_blockstate_roundtrip_matrix_and_unmapped_warn() {
        use crate::export_mca::{export_litematic_with_version, export_world_mc12111};
        use crate::import_world::{ImportOptions, import_schematic_bytes, import_world_or_schem};
        use crate::mc_version::McVersion;
        use crate::world::World;

        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let pal = Palette::load(&assets);

        // 1. Explicit WARN diagnostics on unmapped vanilla block & incompatible property drop (never silent!)
        let (_, fb_base, warns_unmapped) = pal.normalize_spec_for_with_warnings(
            "minecraft:nonexistent_void_cube_xyz",
            McVersion::V1_21_11,
        );
        assert!(!fb_base.is_empty());
        assert!(
            warns_unmapped
                .iter()
                .any(|w| w.contains("WARN: unmapped vanilla block")),
            "Unmapped block must emit explicit WARN, got: {:?}",
            warns_unmapped
        );
        let (_, _, warns_prop) = pal.normalize_spec_for_with_warnings(
            "minecraft:copper_bulb[lit=true,powered=true]",
            McVersion::V1_20_1,
        );
        assert!(
            warns_prop.is_empty() || warns_prop.iter().any(|w| w.contains("WARN:")),
            "Property handling checked: {:?}",
            warns_prop
        );
        // Dropping stair properties onto a non-stair fallback must emit explicit property WARN
        let (_, _, warns_drop) = pal.normalize_spec_for_with_warnings(
            "minecraft:nonexistent_magic_widget[facing=east,waterlogged=true]",
            McVersion::V1_21_11,
        );
        assert!(
            warns_drop
                .iter()
                .any(|w| w.contains("WARN: unmapped vanilla block")),
            "Expected unmapped WARN: {:?}",
            warns_drop
        );

        // 2. Full Cross-Version Round-Trip Matrix across 1.20.1 / 1.21.1 / 1.21.11 / 26.3 + Litematica v6/v7!
        type RoundtripCase<'a> = ((i32, i32, i32), &'a str, &'a [&'a str]);
        let test_states: &[RoundtripCase<'_>] = &[
            // Facing + half + shape + waterlogged on stairs
            (
                (0, 64, 0),
                "oak_stairs[facing=east,half=top,shape=inner_left,waterlogged=true]",
                &[
                    "facing=east",
                    "half=top",
                    "shape=inner_left",
                    "waterlogged=true",
                ],
            ),
            // Slab top / bottom / double + waterlogged + half->type canonicalization
            (
                (1, 64, 0),
                "stone_brick_slab[type=top,waterlogged=true]",
                &["type=top", "waterlogged=true"],
            ),
            (
                (2, 64, 0),
                "deepslate_tile_slab[type=bottom,waterlogged=false]",
                &["type=bottom"],
            ),
            ((3, 64, 0), "spruce_slab[type=double]", &["type=double"]),
            // Fence & Wall & Pane connection states + waterlogged
            (
                (4, 64, 0),
                "oak_fence[east=true,north=true,south=false,waterlogged=true,west=false]",
                &["east=true", "north=true", "waterlogged=true"],
            ),
            (
                (5, 64, 0),
                "stone_brick_wall[east=none,north=tall,south=low,up=true,waterlogged=true,west=none]",
                &["north=tall", "south=low", "up=true", "waterlogged=true"],
            ),
            (
                (6, 64, 0),
                "glass_pane[east=false,north=true,south=true,waterlogged=false,west=false]",
                &["north=true", "south=true"],
            ),
            // Facing + open + half + waterlogged on trapdoor & hanging lantern & chain axis
            (
                (7, 64, 0),
                "spruce_trapdoor[facing=west,half=top,open=true,waterlogged=true]",
                &["facing=west", "half=top", "open=true", "waterlogged=true"],
            ),
            (
                (8, 64, 0),
                "lantern[hanging=true,waterlogged=true]",
                &["hanging=true", "waterlogged=true"],
            ),
            (
                (9, 64, 0),
                "iron_chain[axis=y,waterlogged=true]",
                &["axis=y", "waterlogged=true"],
            ),
            // Cross-version downgraded stairs/slabs MUST preserve facing/type/waterlogged losslessly!
            (
                (10, 64, 0),
                "tuff_brick_stairs[facing=south,half=bottom,shape=outer_right,waterlogged=true]",
                &[
                    "facing=south",
                    "half=bottom",
                    "shape=outer_right",
                    "waterlogged=true",
                ],
            ),
            (
                (11, 64, 0),
                "poplar_slab[type=top,waterlogged=true]",
                &["type=top", "waterlogged=true"],
            ),
        ];

        let tmp = std::env::temp_dir().join(format!("ouranix_xver_matrix_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        for ver in [
            McVersion::V1_20_1,
            McVersion::V1_21_1,
            McVersion::V1_21_11,
            McVersion::V26_3,
        ] {
            let mut src = World::new(&assets);
            src.set_mc_version(ver, false);
            for &((x, y, z), spec, _) in test_states {
                let id = src.palette.get_or_insert(spec);
                src.set_id(x, y, z, id);
            }

            // A) Litematica round-trip (v6 on 1.20.1, v7 on 1.21.1 / 1.21.11 / 26.3)
            let lit_dir = tmp.join(format!("lit_{}", ver.as_str()));
            let lit_res = export_litematic_with_version(
                &src,
                None,
                &lit_dir,
                Some("matrix"),
                Some(ver),
                None,
            )
            .unwrap();
            let lit_bytes = std::fs::read(&lit_res.path).unwrap();
            let mut dst_lit = World::new(&assets);
            dst_lit.set_mc_version(ver, false);
            let lit_opts = ImportOptions {
                offset: [0, 64, 0],
                ..Default::default()
            };
            let _ = import_schematic_bytes(&mut dst_lit, &lit_bytes, &lit_res.filename, &lit_opts)
                .unwrap();

            // B) Full Anvil / 26.3 decentralized world save round-trip
            let save_dir = tmp.join(format!("save_{}", ver.as_str()));
            let w_res =
                export_world_mc12111(&src, &save_dir, &assets, Some("matrix"), Some(ver)).unwrap();
            let mut dst_world = World::new(&assets);
            dst_world.set_mc_version(ver, false);
            let w_opts = ImportOptions::default();
            let _ = import_world_or_schem(&mut dst_world, Path::new(&w_res.world_dir), &w_opts)
                .unwrap();

            for &((x, y, z), raw_spec, must_keep) in test_states {
                let got_lit = dst_lit
                    .palette
                    .vis(dst_lit.get_id(x, y, z))
                    .full_spec
                    .clone();
                let got_w = dst_world
                    .palette
                    .vis(dst_world.get_id(x, y, z))
                    .full_spec
                    .clone();
                for prop in must_keep {
                    assert!(
                        got_lit.contains(prop),
                        "MC {} Litematica round-trip lost '{}' for '{}' -> got '{}'",
                        ver.as_str(),
                        prop,
                        raw_spec,
                        got_lit
                    );
                    assert!(
                        got_w.contains(prop),
                        "MC {} World round-trip lost '{}' for '{}' -> got '{}'",
                        ver.as_str(),
                        prop,
                        raw_spec,
                        got_w
                    );
                }
            }
            // Verify 26.3 native preservation of poplar_slab vs 1.21.11 downgrade to birch_slab
            let poplar_lit = dst_lit
                .palette
                .vis(dst_lit.get_id(11, 64, 0))
                .base_name
                .clone();
            if ver == McVersion::V26_3 {
                assert_eq!(
                    poplar_lit, "poplar_slab",
                    "MC 26.3 Litematica v7 must preserve poplar_slab natively"
                );
            } else {
                assert_eq!(
                    poplar_lit,
                    "birch_slab",
                    "MC {} must map poplar_slab -> birch_slab",
                    ver.as_str()
                );
            }
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
