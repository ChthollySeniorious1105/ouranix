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
    /// face: 0=floor, 1=wall, 2=ceiling; facing: 0=north, 1=south, 2=west, 3=east
    Button {
        face: u8,
        facing: u8,
        powered: bool,
    },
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

pub(super) fn extract_prop<'a>(full_spec: &'a str, key: &str) -> Option<&'a str> {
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

pub(super) fn parse_facing(full_spec: &str) -> u8 {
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
    } else if base.ends_with("_pressure_plate") {
        BlockShape::PressurePlate
    } else if base.ends_with("_button") {
        let face = match extract_prop(full_spec, "face") {
            Some("wall") => 1,
            Some("ceiling") => 2,
            _ => 0,
        };
        let powered = matches!(extract_prop(full_spec, "powered"), Some("true"));
        BlockShape::Button {
            face,
            facing: parse_facing(full_spec),
            powered,
        }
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
            | "azalea"
            | "flowering_azalea"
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
