use super::shapes::{BlockShape, fluid_single_height};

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
        BlockShape::Button {
            face,
            facing,
            powered,
        } => {
            let h = if powered { 0.0625 } else { 0.125 };
            let wide_x = facing == 0 || facing == 1;
            out[0] = match face {
                1 => match facing {
                    // Wall-mounted button attached to opposite wall facing outward
                    0 => [0.3125, 0.375, 1.0 - h, 0.6875, 0.625, 1.0], // north (-Z) on south wall
                    1 => [0.3125, 0.375, 0.0, 0.6875, 0.625, h],       // south (+Z) on north wall
                    2 => [1.0 - h, 0.375, 0.3125, 1.0, 0.625, 0.6875], // west (-X) on east wall
                    _ => [0.0, 0.375, 0.3125, h, 0.625, 0.6875],       // east (+X) on west wall
                },
                2 => {
                    // Ceiling-mounted button (6x2x4 px)
                    if wide_x {
                        [0.3125, 1.0 - h, 0.375, 0.6875, 1.0, 0.625]
                    } else {
                        [0.375, 1.0 - h, 0.3125, 0.625, 1.0, 0.6875]
                    }
                }
                _ => {
                    // Floor-mounted button (6x2x4 px)
                    if wide_x {
                        [0.3125, 0.0, 0.375, 0.6875, h, 0.625]
                    } else {
                        [0.375, 0.0, 0.3125, 0.625, h, 0.6875]
                    }
                }
            };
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
