// ============================================================================
// Legacy MC 1.7–1.12.2 Numeric ID + Meta -> MC 1.21.11 Blockstate Flattening
// (For MCEdit / WorldEdit .schematic files)
// ============================================================================
pub(super) const DYE_COLORS: [&str; 16] = [
    "white",
    "orange",
    "magenta",
    "light_blue",
    "yellow",
    "lime",
    "pink",
    "gray",
    "light_gray",
    "cyan",
    "purple",
    "blue",
    "brown",
    "green",
    "red",
    "black",
];

pub(super) fn legacy_stair(base: &str, meta: u8) -> String {
    let facing = match meta & 3 {
        0 => "east",
        1 => "west",
        2 => "south",
        _ => "north",
    };
    let half = if (meta & 4) != 0 { "top" } else { "bottom" };
    format!("minecraft:{}[facing={},half={}]", base, facing, half)
}

pub(super) fn legacy_door(base: &str, meta: u8) -> String {
    if (meta & 8) != 0 {
        let hinge = if (meta & 1) != 0 { "right" } else { "left" };
        format!("minecraft:{}[half=upper,hinge={}]", base, hinge)
    } else {
        let facing = match meta & 3 {
            0 => "east",
            1 => "south",
            2 => "west",
            _ => "north",
        };
        let open = if (meta & 4) != 0 { "true" } else { "false" };
        format!(
            "minecraft:{}[facing={},half=lower,open={}]",
            base, facing, open
        )
    }
}

pub(super) fn legacy_fence_gate(base: &str, meta: u8) -> String {
    let facing = match meta & 3 {
        0 => "south",
        1 => "west",
        2 => "north",
        _ => "east",
    };
    let open = if (meta & 4) != 0 { "true" } else { "false" };
    format!("minecraft:{}[facing={},open={}]", base, facing, open)
}

pub(super) fn legacy_block_to_modern(id: u16, meta: u8) -> String {
    let m = meta & 0x0F;
    let color = DYE_COLORS[m as usize];
    match id {
        0 => "minecraft:air".to_string(),
        1 => match m {
            1 => "minecraft:granite",
            2 => "minecraft:polished_granite",
            3 => "minecraft:diorite",
            4 => "minecraft:polished_diorite",
            5 => "minecraft:andesite",
            6 => "minecraft:polished_andesite",
            _ => "minecraft:stone",
        }
        .to_string(),
        2 => "minecraft:grass_block".to_string(),
        3 => match m {
            1 => "minecraft:coarse_dirt",
            2 => "minecraft:podzol",
            _ => "minecraft:dirt",
        }
        .to_string(),
        4 => "minecraft:cobblestone".to_string(),
        5 => match m {
            1 => "minecraft:spruce_planks",
            2 => "minecraft:birch_planks",
            3 => "minecraft:jungle_planks",
            4 => "minecraft:acacia_planks",
            5 => "minecraft:dark_oak_planks",
            _ => "minecraft:oak_planks",
        }
        .to_string(),
        6 => match m & 7 {
            1 => "minecraft:spruce_sapling",
            2 => "minecraft:birch_sapling",
            3 => "minecraft:jungle_sapling",
            4 => "minecraft:acacia_sapling",
            5 => "minecraft:dark_oak_sapling",
            _ => "minecraft:oak_sapling",
        }
        .to_string(),
        7 => "minecraft:bedrock".to_string(),
        8 | 9 => "minecraft:water".to_string(),
        10 | 11 => "minecraft:lava".to_string(),
        12 => if m == 1 {
            "minecraft:red_sand"
        } else {
            "minecraft:sand"
        }
        .to_string(),
        13 => "minecraft:gravel".to_string(),
        14 => "minecraft:gold_ore".to_string(),
        15 => "minecraft:iron_ore".to_string(),
        16 => "minecraft:coal_ore".to_string(),
        17 => {
            let wood = match m & 3 {
                1 => "spruce",
                2 => "birch",
                3 => "jungle",
                _ => "oak",
            };
            match (m >> 2) & 3 {
                1 => format!("minecraft:{}_log[axis=x]", wood),
                2 => format!("minecraft:{}_log[axis=z]", wood),
                3 => format!("minecraft:{}_wood", wood),
                _ => format!("minecraft:{}_log[axis=y]", wood),
            }
        }
        18 => match m & 3 {
            1 => "minecraft:spruce_leaves[persistent=true]",
            2 => "minecraft:birch_leaves[persistent=true]",
            3 => "minecraft:jungle_leaves[persistent=true]",
            _ => "minecraft:oak_leaves[persistent=true]",
        }
        .to_string(),
        19 => if m == 1 {
            "minecraft:wet_sponge"
        } else {
            "minecraft:sponge"
        }
        .to_string(),
        20 => "minecraft:glass".to_string(),
        21 => "minecraft:lapis_ore".to_string(),
        22 => "minecraft:lapis_block".to_string(),
        24 => match m {
            1 => "minecraft:chiseled_sandstone",
            2 => "minecraft:cut_sandstone",
            _ => "minecraft:sandstone",
        }
        .to_string(),
        25 => "minecraft:note_block".to_string(),
        26 => "minecraft:red_bed".to_string(),
        30 => "minecraft:cobweb".to_string(),
        31 => match m {
            2 => "minecraft:fern",
            _ => "minecraft:short_grass",
        }
        .to_string(),
        32 => "minecraft:dead_bush".to_string(),
        35 => format!("minecraft:{}_wool", color),
        37 => "minecraft:dandelion".to_string(),
        38 => match m {
            1 => "minecraft:blue_orchid",
            2 => "minecraft:allium",
            3 => "minecraft:azure_bluet",
            4 => "minecraft:red_tulip",
            5 => "minecraft:orange_tulip",
            6 => "minecraft:white_tulip",
            7 => "minecraft:pink_tulip",
            8 => "minecraft:oxeye_daisy",
            _ => "minecraft:poppy",
        }
        .to_string(),
        39 => "minecraft:brown_mushroom".to_string(),
        40 => "minecraft:red_mushroom".to_string(),
        41 => "minecraft:gold_block".to_string(),
        42 => "minecraft:iron_block".to_string(),
        43 | 44 => {
            let base = match m & 7 {
                1 => "sandstone_slab",
                2 => "petrified_oak_slab",
                3 => "cobblestone_slab",
                4 => "brick_slab",
                5 => "stone_brick_slab",
                6 => "nether_brick_slab",
                7 => "quartz_slab",
                _ => "smooth_stone_slab",
            };
            let ty = if id == 43 {
                "double"
            } else if (m & 8) != 0 {
                "top"
            } else {
                "bottom"
            };
            format!("minecraft:{}[type={}]", base, ty)
        }
        45 => "minecraft:bricks".to_string(),
        46 => "minecraft:tnt".to_string(),
        47 => "minecraft:bookshelf".to_string(),
        48 => "minecraft:mossy_cobblestone".to_string(),
        49 => "minecraft:obsidian".to_string(),
        50 => "minecraft:torch".to_string(),
        51 => "minecraft:fire".to_string(),
        52 => "minecraft:spawner".to_string(),
        53 => legacy_stair("oak_stairs", m),
        54 => "minecraft:chest".to_string(),
        56 => "minecraft:diamond_ore".to_string(),
        57 => "minecraft:diamond_block".to_string(),
        58 => "minecraft:crafting_table".to_string(),
        59 => "minecraft:wheat".to_string(),
        60 => "minecraft:farmland".to_string(),
        61 | 62 => "minecraft:furnace".to_string(),
        63 => format!("minecraft:oak_sign[rotation={}]", m),
        64 => legacy_door("oak_door", m),
        65 => {
            let facing = match m {
                2 => "north",
                3 => "south",
                4 => "west",
                _ => "east",
            };
            format!("minecraft:ladder[facing={}]", facing)
        }
        66 => "minecraft:rail".to_string(),
        67 => legacy_stair("cobblestone_stairs", m),
        68 => {
            let facing = match m {
                2 => "north",
                3 => "south",
                4 => "west",
                _ => "east",
            };
            format!("minecraft:oak_wall_sign[facing={}]", facing)
        }
        69 => "minecraft:lever".to_string(),
        70 => "minecraft:stone_pressure_plate".to_string(),
        71 => legacy_door("iron_door", m),
        72 => "minecraft:oak_pressure_plate".to_string(),
        73 | 74 => "minecraft:redstone_ore".to_string(),
        75 | 76 => "minecraft:redstone_torch".to_string(),
        77 => "minecraft:stone_button".to_string(),
        78 => "minecraft:snow".to_string(),
        79 => "minecraft:ice".to_string(),
        80 => "minecraft:snow_block".to_string(),
        81 => "minecraft:cactus".to_string(),
        82 => "minecraft:clay".to_string(),
        83 => "minecraft:sugar_cane".to_string(),
        84 => "minecraft:jukebox".to_string(),
        85 => "minecraft:oak_fence".to_string(),
        86 => "minecraft:carved_pumpkin".to_string(),
        87 => "minecraft:netherrack".to_string(),
        88 => "minecraft:soul_sand".to_string(),
        89 => "minecraft:glowstone".to_string(),
        90 => "minecraft:nether_portal".to_string(),
        91 => "minecraft:jack_o_lantern".to_string(),
        95 => format!("minecraft:{}_stained_glass", color),
        96 | 167 => {
            let base = if id == 167 {
                "iron_trapdoor"
            } else {
                "oak_trapdoor"
            };
            let facing = match m & 3 {
                0 => "north",
                1 => "south",
                2 => "west",
                _ => "east",
            };
            let open = if (m & 4) != 0 { "true" } else { "false" };
            let half = if (m & 8) != 0 { "top" } else { "bottom" };
            format!(
                "minecraft:{}[facing={},half={},open={}]",
                base, facing, half, open
            )
        }
        97 | 98 => match m {
            1 => "minecraft:mossy_stone_bricks",
            2 => "minecraft:cracked_stone_bricks",
            3 => "minecraft:chiseled_stone_bricks",
            _ => "minecraft:stone_bricks",
        }
        .to_string(),
        99 => "minecraft:brown_mushroom_block".to_string(),
        100 => "minecraft:red_mushroom_block".to_string(),
        101 => "minecraft:iron_bars".to_string(),
        102 => "minecraft:glass_pane".to_string(),
        103 => "minecraft:melon".to_string(),
        106 => {
            let mut dirs = Vec::new();
            if (m & 1) != 0 {
                dirs.push("south=true");
            }
            if (m & 2) != 0 {
                dirs.push("west=true");
            }
            if (m & 4) != 0 {
                dirs.push("north=true");
            }
            if (m & 8) != 0 {
                dirs.push("east=true");
            }
            if dirs.is_empty() {
                "minecraft:vine[north=true]".to_string()
            } else {
                format!("minecraft:vine[{}]", dirs.join(","))
            }
        }
        107 => legacy_fence_gate("oak_fence_gate", m),
        108 => legacy_stair("brick_stairs", m),
        109 => legacy_stair("stone_brick_stairs", m),
        110 => "minecraft:mycelium".to_string(),
        111 => "minecraft:lily_pad".to_string(),
        112 => "minecraft:nether_bricks".to_string(),
        113 => "minecraft:nether_brick_fence".to_string(),
        114 => legacy_stair("nether_brick_stairs", m),
        116 => "minecraft:enchanting_table".to_string(),
        118 => "minecraft:cauldron".to_string(),
        120 => "minecraft:end_portal_frame".to_string(),
        121 => "minecraft:end_stone".to_string(),
        123 | 124 => "minecraft:redstone_lamp".to_string(),
        125 | 126 => {
            let base = match m & 7 {
                1 => "spruce_slab",
                2 => "birch_slab",
                3 => "jungle_slab",
                4 => "acacia_slab",
                5 => "dark_oak_slab",
                _ => "oak_slab",
            };
            let ty = if id == 125 {
                "double"
            } else if (m & 8) != 0 {
                "top"
            } else {
                "bottom"
            };
            format!("minecraft:{}[type={}]", base, ty)
        }
        128 => legacy_stair("sandstone_stairs", m),
        129 => "minecraft:emerald_ore".to_string(),
        130 => "minecraft:ender_chest".to_string(),
        133 => "minecraft:emerald_block".to_string(),
        134 => legacy_stair("spruce_stairs", m),
        135 => legacy_stair("birch_stairs", m),
        136 => legacy_stair("jungle_stairs", m),
        138 => "minecraft:beacon".to_string(),
        139 => if m == 1 {
            "minecraft:mossy_cobblestone_wall"
        } else {
            "minecraft:cobblestone_wall"
        }
        .to_string(),
        140 => "minecraft:flower_pot".to_string(),
        143 => "minecraft:oak_button".to_string(),
        145 => "minecraft:anvil".to_string(),
        146 => "minecraft:trapped_chest".to_string(),
        152 => "minecraft:redstone_block".to_string(),
        153 => "minecraft:nether_quartz_ore".to_string(),
        154 => "minecraft:hopper".to_string(),
        155 => match m {
            1 => "minecraft:chiseled_quartz_block",
            2 => "minecraft:quartz_pillar[axis=y]",
            3 => "minecraft:quartz_pillar[axis=x]",
            4 => "minecraft:quartz_pillar[axis=z]",
            _ => "minecraft:quartz_block",
        }
        .to_string(),
        156 => legacy_stair("quartz_stairs", m),
        159 => format!("minecraft:{}_terracotta", color),
        160 => format!("minecraft:{}_stained_glass_pane", color),
        161 => match m & 3 {
            1 => "minecraft:dark_oak_leaves[persistent=true]",
            _ => "minecraft:acacia_leaves[persistent=true]",
        }
        .to_string(),
        162 => {
            let wood = if (m & 1) == 1 { "dark_oak" } else { "acacia" };
            match (m >> 2) & 3 {
                1 => format!("minecraft:{}_log[axis=x]", wood),
                2 => format!("minecraft:{}_log[axis=z]", wood),
                3 => format!("minecraft:{}_wood", wood),
                _ => format!("minecraft:{}_log[axis=y]", wood),
            }
        }
        163 => legacy_stair("acacia_stairs", m),
        164 => legacy_stair("dark_oak_stairs", m),
        165 => "minecraft:slime_block".to_string(),
        166 => "minecraft:air".to_string(), // barrier -> skip visually
        168 => match m {
            1 => "minecraft:prismarine_bricks",
            2 => "minecraft:dark_prismarine",
            _ => "minecraft:prismarine",
        }
        .to_string(),
        169 => "minecraft:sea_lantern".to_string(),
        170 => "minecraft:hay_block".to_string(),
        171 => format!("minecraft:{}_carpet", color),
        172 => "minecraft:terracotta".to_string(),
        173 => "minecraft:coal_block".to_string(),
        174 => "minecraft:packed_ice".to_string(),
        175 => match m & 7 {
            0 => "minecraft:sunflower",
            1 => "minecraft:lilac",
            2 => "minecraft:tall_grass",
            3 => "minecraft:large_fern",
            4 => "minecraft:rose_bush",
            _ => "minecraft:peony",
        }
        .to_string(),
        176 => format!("minecraft:white_banner[rotation={}]", m),
        177 => {
            let facing = match m {
                2 => "north",
                3 => "south",
                4 => "west",
                _ => "east",
            };
            format!("minecraft:white_wall_banner[facing={}]", facing)
        }
        179 => match m {
            1 => "minecraft:chiseled_red_sandstone",
            2 => "minecraft:cut_red_sandstone",
            _ => "minecraft:red_sandstone",
        }
        .to_string(),
        180 => legacy_stair("red_sandstone_stairs", m),
        181 | 182 => {
            let ty = if id == 181 {
                "double"
            } else if (m & 8) != 0 {
                "top"
            } else {
                "bottom"
            };
            format!("minecraft:red_sandstone_slab[type={}]", ty)
        }
        183 => legacy_fence_gate("spruce_fence_gate", m),
        184 => legacy_fence_gate("birch_fence_gate", m),
        185 => legacy_fence_gate("jungle_fence_gate", m),
        186 => legacy_fence_gate("dark_oak_fence_gate", m),
        187 => legacy_fence_gate("acacia_fence_gate", m),
        188 => "minecraft:spruce_fence".to_string(),
        189 => "minecraft:birch_fence".to_string(),
        190 => "minecraft:jungle_fence".to_string(),
        191 => "minecraft:dark_oak_fence".to_string(),
        192 => "minecraft:acacia_fence".to_string(),
        193 => legacy_door("spruce_door", m),
        194 => legacy_door("birch_door", m),
        195 => legacy_door("jungle_door", m),
        196 => legacy_door("acacia_door", m),
        197 => legacy_door("dark_oak_door", m),
        198 => "minecraft:end_rod".to_string(),
        201 => "minecraft:purpur_block".to_string(),
        202 => "minecraft:purpur_pillar".to_string(),
        203 => legacy_stair("purpur_stairs", m),
        204 | 205 => {
            let ty = if id == 204 {
                "double"
            } else if (m & 8) != 0 {
                "top"
            } else {
                "bottom"
            };
            format!("minecraft:purpur_slab[type={}]", ty)
        }
        206 => "minecraft:end_stone_bricks".to_string(),
        208 => "minecraft:dirt_path".to_string(),
        212 => "minecraft:frosted_ice".to_string(),
        213 => "minecraft:magma_block".to_string(),
        214 => "minecraft:nether_wart_block".to_string(),
        215 => "minecraft:red_nether_bricks".to_string(),
        216 => "minecraft:bone_block".to_string(),
        217 => "minecraft:air".to_string(), // structure_void
        219..=234 => format!("minecraft:{}_shulker_box", DYE_COLORS[(id - 219) as usize]),
        235..=250 => format!(
            "minecraft:{}_glazed_terracotta",
            DYE_COLORS[(id - 235) as usize]
        ),
        251 => format!("minecraft:{}_concrete", color),
        252 => format!("minecraft:{}_concrete_powder", color),
        _ => "minecraft:stone".to_string(),
    }
}
