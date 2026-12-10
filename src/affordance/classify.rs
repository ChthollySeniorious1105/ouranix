use super::*;

/// Analyze a 16x16 RGBA tile into `(hex, luma, roughness_label, pattern_label, opaque_frac)`.
pub(super) fn analyze_tile_rgba(
    tile: Option<&[u8; 1024]>,
    fallback_rgb: [u8; 3],
) -> (String, u8, String, String, f32) {
    let Some(pxs) = tile else {
        let rf = [
            fallback_rgb[0] as f32 / 255.0,
            fallback_rgb[1] as f32 / 255.0,
            fallback_rgb[2] as f32 / 255.0,
        ];
        let lab = rgb_to_lab(rf);
        return (
            rgb_to_hex(rf),
            lab[0].round().clamp(0.0, 100.0) as u8,
            "textured".to_string(),
            "solid".to_string(),
            1.0,
        );
    };

    let mut r_sum = 0.0f32;
    let mut g_sum = 0.0f32;
    let mut b_sum = 0.0f32;
    let mut y_grid = [0.0f32; 256];
    let mut a_grid = [false; 256];
    let mut opaque_n = 0u32;
    let mut y_sum = 0.0f32;
    let mut y2_sum = 0.0f32;
    let mut border_sum = 0.0f32;
    let mut border_n = 0u32;
    let mut inner_sum = 0.0f32;
    let mut inner_n = 0u32;

    for py in 0..16usize {
        for px in 0..16usize {
            let idx = py * 16 + px;
            let o = idx * 4;
            let a = pxs[o + 3];
            if a >= 128 {
                let r = pxs[o] as f32;
                let g = pxs[o + 1] as f32;
                let b = pxs[o + 2] as f32;
                let y = 0.299 * r + 0.587 * g + 0.114 * b;
                y_grid[idx] = y;
                a_grid[idx] = true;
                r_sum += r;
                g_sum += g;
                b_sum += b;
                y_sum += y;
                y2_sum += y * y;
                opaque_n += 1;
                if px == 0 || px == 15 || py == 0 || py == 15 {
                    border_sum += y;
                    border_n += 1;
                } else if (3..=12).contains(&px) && (3..=12).contains(&py) {
                    inner_sum += y;
                    inner_n += 1;
                }
            }
        }
    }

    let opaque_frac = opaque_n as f32 / 256.0;
    let mean_rgb = if opaque_n >= 4 {
        [
            (r_sum / opaque_n as f32) / 255.0,
            (g_sum / opaque_n as f32) / 255.0,
            (b_sum / opaque_n as f32) / 255.0,
        ]
    } else {
        [
            fallback_rgb[0] as f32 / 255.0,
            fallback_rgb[1] as f32 / 255.0,
            fallback_rgb[2] as f32 / 255.0,
        ]
    };
    let hex = rgb_to_hex(mean_rgb);
    let lab = rgb_to_lab(mean_rgb);
    let luma = lab[0].round().clamp(0.0, 100.0) as u8;

    let std_y = if opaque_n >= 4 {
        let m = y_sum / opaque_n as f32;
        ((y2_sum / opaque_n as f32) - m * m).max(0.0).sqrt()
    } else {
        0.0
    };
    let roughness = if std_y < 10.0 {
        "smooth"
    } else if std_y < 26.0 {
        "textured"
    } else {
        "noisy"
    };

    // Directional gradient analysis for texture grammar (slatted/striped/framed/cutout/speckled/solid)
    let mut dx_sum = 0.0f32;
    let mut dy_sum = 0.0f32;
    let mut pair_n = 0u32;
    for py in 0..15usize {
        for px in 0..15usize {
            let i = py * 16 + px;
            if a_grid[i] && a_grid[i + 1] && a_grid[i + 16] {
                dx_sum += (y_grid[i + 1] - y_grid[i]).abs();
                dy_sum += (y_grid[i + 16] - y_grid[i]).abs();
                pair_n += 1;
            }
        }
    }

    let pattern = if opaque_frac < 0.85 && opaque_frac > 0.05 {
        "cutout_grille"
    } else if std_y < 6.5 {
        "smooth_solid"
    } else if border_n >= 16
        && inner_n >= 16
        && ((border_sum / border_n as f32) - (inner_sum / inner_n as f32)).abs() > 16.0
    {
        "bordered_frame"
    } else if pair_n >= 32 {
        let ratio = (dx_sum + 1.0) / (dy_sum + 1.0);
        if ratio > 1.65 {
            "vert_slatted"
        } else if ratio < 0.60 {
            "horiz_striped"
        } else if std_y >= 24.0 {
            "speckled_grain"
        } else {
            "textured_grid"
        }
    } else {
        "textured_grid"
    };

    (
        hex,
        luma,
        roughness.to_string(),
        pattern.to_string(),
        opaque_frac,
    )
}

/// Morphogen L0 cross-material collapsed blockstate morphology family (形态族).
pub(super) fn classify_morph_family(name: &str, arch: &str) -> String {
    let n = name.to_lowercase();
    let mat_class = if n.contains("wood")
        || n.contains("plank")
        || n.contains("log")
        || n.contains("oak")
        || n.contains("spruce")
        || n.contains("birch")
        || n.contains("jungle")
        || n.contains("acacia")
        || n.contains("cherry")
        || n.contains("mangrove")
        || n.contains("bamboo")
        || n.contains("crimson")
        || n.contains("warped")
        || n.contains("poplar")
    {
        "timber"
    } else if n.contains("copper")
        || n.contains("iron")
        || n.contains("gold")
        || n.contains("chain")
        || n.contains("anvil")
        || n.contains("cauldron")
        || n.contains("bell")
    {
        "metal"
    } else if n.contains("glass") || n.contains("ice") {
        "glazing"
    } else if n.contains("terracotta")
        || n.contains("brick")
        || n.contains("mud")
        || n.contains("clay")
        || n.contains("resin")
    {
        "ceramic_masonry"
    } else if n.contains("leaves")
        || n.contains("moss")
        || n.contains("vine")
        || n.contains("azalea")
        || n.contains("flower")
        || n.contains("fern")
        || n.contains("grass")
    {
        "botanical"
    } else if n.contains("wool")
        || n.contains("carpet")
        || n.contains("banner")
        || n.contains("bed")
    {
        "textile"
    } else if n.contains("stone")
        || n.contains("deepslate")
        || n.contains("tuff")
        || n.contains("andesite")
        || n.contains("diorite")
        || n.contains("granite")
        || n.contains("quartz")
        || n.contains("calcite")
        || n.contains("blackstone")
        || n.contains("prismarine")
        || n.contains("basalt")
    {
        "stone_masonry"
    } else {
        "composite"
    };
    format!("{}_{}", mat_class, arch)
}

/// Morphogen L0.5 terrain grounding affinity classification (`by_terrain/*`).
pub(super) fn classify_terrain_paths(
    name: &str,
    arch: &str,
    transparent: bool,
    has_gravity: bool,
) -> (Vec<&'static str>, Vec<String>) {
    let n = name.to_lowercase();
    let mut paths: Vec<&'static str> = Vec::new();
    let mut tags: Vec<String> = Vec::new();

    if has_gravity {
        paths.push("by_terrain/flat_plinth");
        tags.push("flat_plinth".into());
        return (paths, tags);
    }

    let is_heavy_stone = n.contains("stone")
        || n.contains("deepslate")
        || n.contains("tuff")
        || n.contains("andesite")
        || n.contains("diorite")
        || n.contains("granite")
        || n.contains("blackstone")
        || n.contains("basalt")
        || n.contains("brick")
        || n.contains("cobble")
        || n.contains("quartz")
        || n.contains("calcite")
        || n.contains("prismarine");
    let is_timber_frame = n.contains("log")
        || n.contains("wood")
        || n.contains("plank")
        || n.contains("fence")
        || n.contains("spruce")
        || n.contains("dark_oak")
        || n.contains("oak")
        || n.contains("bamboo")
        || n.contains("mangrove");
    let is_damp_safe = n.contains("mossy")
        || n.contains("prismarine")
        || n.contains("deepslate")
        || n.contains("cobblestone")
        || n.contains("tuff")
        || n.contains("stone_brick")
        || n.contains("mud_brick")
        || n.contains("mangrove")
        || n.contains("copper")
        || n.contains("grate")
        || n.contains("iron_bars")
        || n.contains("lantern")
        || n.contains("oxidized")
        || n.contains("weathered");

    if is_heavy_stone && !transparent {
        paths.push("by_terrain/flat_plinth");
        tags.push("flat_plinth".into());
        paths.push("by_terrain/slope_retaining");
        tags.push("slope_retaining".into());
    }
    if is_timber_frame
        || matches!(
            arch,
            "pillar_axis" | "wall_post" | "thin_rod" | "stair_step" | "half_slab"
        )
    {
        paths.push("by_terrain/elevated_stilt");
        tags.push("elevated_stilt".into());
    }
    if is_damp_safe {
        paths.push("by_terrain/waterfront_damp");
        tags.push("waterfront_damp".into());
    }
    if paths.is_empty() {
        paths.push("by_terrain/flat_plinth");
        tags.push("flat_plinth".into());
    }
    (paths, tags)
}

/// Morphogen §7.4 cultural & regional color-material signifier classification (`by_culture/*`).
pub(super) fn classify_culture_paths(
    name: &str,
    rgb: [u8; 3],
    luma: u8,
) -> (Vec<&'static str>, Vec<String>) {
    let n = name.to_lowercase();
    let mut paths: Vec<&'static str> = Vec::new();
    let mut sigs: Vec<String> = Vec::new();

    if n.contains("red_terracotta")
        || n.contains("red_nether")
        || n.contains("crimson")
        || n.contains("gold")
        || n.contains("yellow_glazed")
        || n.contains("cinnabar")
        || n.contains("mangrove")
        || n.contains("quartz")
        || n.contains("lantern")
        || n.contains("dark_prismarine")
    {
        paths.push("by_culture/east_asian_imperial");
        sigs.push("east_asian_imperial:礼制朱红/琉璃金/白玉台基".into());
    }
    if n.contains("calcite")
        || n.contains("white_concrete")
        || n.contains("diorite")
        || n.contains("deepslate_tile")
        || n.contains("gray_terracotta")
        || n.contains("dark_oak")
        || n.contains("bamboo")
        || n.contains("moss")
        || n.contains("andesite")
        || n.contains("spruce_trapdoor")
        || n.contains("cherry")
    {
        paths.push("by_culture/jiangnan_scholar");
        sigs.push("jiangnan_scholar:粉墙黛瓦/青石水乡/文人素木".into());
    }
    if n.contains("terracotta")
        || n.contains("brick")
        || n.contains("sandstone")
        || n.contains("calcite")
        || n.contains("white_terracotta")
        || n.contains("orange")
        || n.contains("acacia")
        || n.contains("jungle")
        || n.contains("flower_pot")
        || n.contains("azalea")
        || n.contains("copper")
    {
        paths.push("by_culture/mediterranean_lime");
        sigs.push("mediterranean_lime:暖阳白灰泥/赤陶坡瓦/庭院暖石".into());
    }
    if n.contains("spruce")
        || n.contains("dark_oak")
        || n.contains("pale_oak")
        || n.contains("deepslate")
        || n.contains("cobble")
        || n.contains("stone_brick")
        || n.contains("snow")
        || n.contains("campfire")
        || n.contains("tuff")
        || n.contains("basalt")
        || n.contains("birch")
    {
        paths.push("by_culture/nordic_alpine");
        sigs.push("nordic_alpine:寒带深木/冷灰石砌/陡坡抗雪".into());
    }
    if n.contains("sandstone")
        || n.contains("mud_brick")
        || n.contains("terracotta")
        || n.contains("lapis")
        || n.contains("blue_glazed")
        || n.contains("cyan_glazed")
        || n.contains("gold")
        || n.contains("oxidized_cut_copper")
        || n.contains("prismarine")
    {
        paths.push("by_culture/desert_byzantine");
        sigs.push("desert_byzantine:大漠夯土砂岩/拜占庭金蓝釉顶".into());
    }
    if n.contains("stone_brick")
        || n.contains("tuff")
        || n.contains("andesite")
        || n.contains("quartz")
        || n.contains("smooth_sandstone")
        || n.contains("weathered_cut_copper")
        || n.contains("oxidized_cut_copper")
        || n.contains("stained_glass")
        || n.contains("deepslate_brick")
        || n.contains("calcite")
    {
        paths.push("by_culture/gothic_classical");
        sigs.push("gothic_classical:雕砌石灰石/铜绿穹顶/古典柱廊".into());
    }
    if n.contains("iron")
        || n.contains("copper")
        || n.contains("blackstone")
        || n.contains("deepslate")
        || n.contains("blast_furnace")
        || n.contains("piston")
        || n.contains("observer")
        || n.contains("sea_lantern")
        || n.contains("froglight")
        || n.contains("cyan_concrete")
        || n.contains("magenta")
        || n.contains("chain")
        || n.contains("rod")
    {
        paths.push("by_culture/industrial_cyber");
        sigs.push("industrial_cyber:铆铁黑石/工业铜管/赛博霓虹".into());
    }
    if paths.is_empty() {
        // Fallback by perceptual lightness/warmth so every block has a cultural color signifier!
        let warm = rgb[0] as i32 - rgb[2] as i32;
        if luma >= 72 {
            paths.push("by_culture/mediterranean_lime");
            sigs.push("mediterranean_lime:高明度浅色墙面/反射暖光".into());
        } else if warm > 24 {
            paths.push("by_culture/desert_byzantine");
            sigs.push("desert_byzantine:暖色土石基调".into());
        } else if luma <= 35 {
            paths.push("by_culture/nordic_alpine");
            sigs.push("nordic_alpine:深沉冷色调稳重压顶".into());
        } else {
            paths.push("by_culture/gothic_classical");
            sigs.push("gothic_classical:中性建筑石木过渡色".into());
        }
    }
    (paths, sigs)
}

pub(super) fn classify_color_tree_path(rgb: [u8; 3], luma: u8, name: &str) -> String {
    let rf = [
        rgb[0] as f32 / 255.0,
        rgb[1] as f32 / 255.0,
        rgb[2] as f32 / 255.0,
    ];
    let max_c = rf[0].max(rf[1]).max(rf[2]);
    let min_c = rf[0].min(rf[1]).min(rf[2]);
    let delta = max_c - min_c;
    let sat = if max_c > 1e-4 { delta / max_c } else { 0.0 };

    // 1. Check foliage/leaves/moss BEFORE wood names so oak_leaves/spruce_sapling never land in warm_wood!
    if name.contains("cherry_leaves") || name.contains("cherry_sapling") || name == "pink_petals" {
        return "by_color/accent_vivid/red_pink".to_string();
    }
    if name.contains("pale_oak_leaves")
        || name.contains("pale_oak_sapling")
        || name.contains("pale_moss")
        || name.contains("pale_hanging_moss")
    {
        return "by_color/stone_neutral/light_gray".to_string();
    }
    if name.contains("mossy_stone") || name.contains("mossy_cobblestone") {
        return "by_color/stone_neutral/light_gray".to_string();
    }
    if name == "bamboo"
        || name == "bamboo_block"
        || name.contains("leaves")
        || name.contains("sapling")
        || name.contains("moss")
        || name.contains("vine")
        || name.contains("azalea")
        || name.contains("grass")
        || name.contains("kelp")
        || name.contains("fern")
        || name.contains("lily_pad")
        || name.contains("bush")
    {
        return "by_color/foliage_green".to_string();
    }

    // 2. Explicit semantic boosts for copper/wood/gold/brick
    if name.contains("oxidized")
        || name.contains("weathered")
        || name.contains("prismarine")
        || name.contains("warped")
    {
        return "by_color/copper_metal/oxidized_teal".to_string();
    }
    if name.contains("gold")
        || name.contains("bell")
        || name.contains("brass")
        || name.contains("raw_gold")
        || name.contains("glowstone")
        || name.contains("ochre")
    {
        return "by_color/copper_metal/gold_brass".to_string();
    }
    if name.contains("copper") {
        return "by_color/copper_metal/copper_orange".to_string();
    }
    if name.contains("birch")
        || name.contains("pale_oak")
        || name.contains("bamboo")
        || name.contains("poplar")
        || (name.contains("sandstone") && !name.contains("red_"))
    {
        return "by_color/warm_wood/light".to_string();
    }
    if name.contains("dark_oak")
        || name.contains("spruce")
        || name.contains("barrel")
        || name.contains("composter")
        || name.contains("bookshelf")
        || name.contains("loom")
        || name.contains("jukebox")
        || name.contains("note_block")
        || name.contains("lectern")
        || name.contains("cartography")
    {
        return if name.contains("dark_oak") || luma < 36 {
            "by_color/warm_wood/dark".to_string()
        } else {
            "by_color/warm_wood/mid".to_string()
        };
    }
    if name.contains("oak")
        || name.contains("jungle")
        || name.contains("acacia")
        || name.contains("beehive")
        || name.contains("fletching")
        || name.contains("chest")
        || name.contains("ladder")
        || name.contains("scaffolding")
    {
        return "by_color/warm_wood/mid".to_string();
    }
    if name.contains("brick")
        && !name.contains("stone_brick")
        && !name.contains("deepslate")
        && !name.contains("tuff")
        && !name.contains("blackstone")
        && !name.contains("quartz")
        && !name.contains("prismarine")
        && !name.contains("end_stone")
    {
        return "by_color/terracotta_brick".to_string();
    }

    if sat < 0.16 {
        if luma >= 78 {
            "by_color/stone_neutral/white".to_string()
        } else if luma >= 46 {
            "by_color/stone_neutral/light_gray".to_string()
        } else if luma >= 22 {
            "by_color/stone_neutral/dark_slate".to_string()
        } else {
            "by_color/stone_neutral/black".to_string()
        }
    } else {
        // Hue in degrees 0..360
        let h = if delta < 1e-5 {
            0.0
        } else if (max_c - rf[0]).abs() < 1e-5 {
            60.0 * (((rf[1] - rf[2]) / delta).rem_euclid(6.0))
        } else if (max_c - rf[1]).abs() < 1e-5 {
            60.0 * (((rf[2] - rf[0]) / delta) + 2.0)
        } else {
            60.0 * (((rf[0] - rf[1]) / delta) + 4.0)
        };
        if (18.0..45.0).contains(&h) {
            if sat >= 0.72 && luma >= 55 {
                "by_color/accent_vivid/yellow_amber".to_string()
            } else if luma >= 66 {
                "by_color/warm_wood/light".to_string()
            } else if luma >= 38 {
                "by_color/warm_wood/mid".to_string()
            } else {
                "by_color/warm_wood/dark".to_string()
            }
        } else if (45.0..72.0).contains(&h) {
            if name.contains("yellow")
                || name.contains("amber")
                || name.contains("honey")
                || name.contains("sulfur")
                || name.contains("dandelion")
            {
                "by_color/accent_vivid/yellow_amber".to_string()
            } else {
                "by_color/copper_metal/gold_brass".to_string()
            }
        } else if (72.0..155.0).contains(&h) {
            "by_color/foliage_green".to_string()
        } else if (155.0..205.0).contains(&h) {
            "by_color/copper_metal/oxidized_teal".to_string()
        } else if (205.0..258.0).contains(&h) {
            "by_color/accent_vivid/blue_indigo".to_string()
        } else if (258.0..318.0).contains(&h) {
            "by_color/accent_vivid/purple_magenta".to_string()
        } else if (h < 18.0 || h >= 340.0) && sat < 0.62 {
            "by_color/terracotta_brick".to_string()
        } else {
            "by_color/accent_vivid/red_pink".to_string()
        }
    }
}

pub(super) fn color_bucket_matches_rgb(rgb: [u8; 3], bucket: &str) -> bool {
    let rf = [
        rgb[0] as f32 / 255.0,
        rgb[1] as f32 / 255.0,
        rgb[2] as f32 / 255.0,
    ];
    let max_c = rf[0].max(rf[1]).max(rf[2]);
    let min_c = rf[0].min(rf[1]).min(rf[2]);
    let delta = max_c - min_c;
    let sat = if max_c > 1e-4 { delta / max_c } else { 0.0 };
    let luma = 0.299 * rf[0] + 0.587 * rf[1] + 0.114 * rf[2];
    let h = if delta < 1e-5 {
        0.0
    } else if (max_c - rf[0]).abs() < 1e-5 {
        60.0 * (((rf[1] - rf[2]) / delta).rem_euclid(6.0))
    } else if (max_c - rf[1]).abs() < 1e-5 {
        60.0 * (((rf[2] - rf[0]) / delta) + 2.0)
    } else {
        60.0 * (((rf[0] - rf[1]) / delta) + 4.0)
    };
    match bucket {
        "white" | "ivory" => sat < 0.18 && luma >= 0.76,
        "gray" | "grey" | "silver" | "stone" => sat < 0.20 && (0.22..0.78).contains(&luma),
        "black" | "dark" | "obsidian" => luma < 0.24,
        "brown" | "wood" => sat >= 0.15 && (12.0..=48.0).contains(&h) && luma < 0.68,
        "red" | "crimson" => sat >= 0.22 && (h < 18.0 || h >= 335.0),
        "orange" | "copper" => sat >= 0.24 && (16.0..42.0).contains(&h) && luma >= 0.35,
        "yellow" | "gold" | "brass" => sat >= 0.24 && (40.0..72.0).contains(&h) && luma >= 0.45,
        "green" | "moss" => sat >= 0.18 && (72.0..158.0).contains(&h),
        "cyan" | "teal" | "oxidized" => sat >= 0.16 && (152.0..210.0).contains(&h),
        "blue" => sat >= 0.20 && (205.0..260.0).contains(&h),
        "purple" | "violet" => sat >= 0.18 && (258.0..305.0).contains(&h),
        "pink" | "magenta" => sat >= 0.18 && (302.0..345.0).contains(&h),
        _ => true,
    }
}

/// Infer geometric archetype, bbox, hollow_pct, shape_hint, and `is_non_full_detail` for a vanilla block name.
pub(super) fn infer_vanilla_geometry(
    name: &str,
    transparent: bool,
    distinct_faces: bool,
) -> (&'static str, &'static str, [f32; 3], u8, bool) {
    if name.ends_with("_stairs") {
        return ("stair_step", "stairs", [1.0, 1.0, 1.0], 25, true);
    }
    if name.ends_with("_slab") {
        return ("half_slab", "slab", [1.0, 0.5, 1.0], 50, true);
    }
    if name.ends_with("_wall") {
        return ("wall_post", "wall", [0.5, 1.0, 0.5], 70, true);
    }
    if name.ends_with("_fence") {
        return ("wall_post", "fence", [0.25, 1.0, 0.25], 84, true);
    }
    if name.ends_with("_fence_gate") {
        return ("thin_panel", "fence_gate", [1.0, 1.0, 0.25], 76, true);
    }
    if name.ends_with("_trapdoor") {
        return ("thin_panel", "trapdoor", [1.0, 0.2, 1.0], 81, true);
    }
    if name.ends_with("_door") {
        return ("thin_panel", "door", [1.0, 1.0, 0.2], 81, true);
    }
    if name.ends_with("_shelf") {
        return ("thin_panel", "shelf", [1.0, 1.0, 0.5], 50, true);
    }
    if name.ends_with("_bars") || name.ends_with("_glass_pane") || name == "glass_pane" {
        return ("grate_pane", "pane", [1.0, 1.0, 0.15], 88, true);
    }
    if name.ends_with("_grate") {
        return ("grate_pane", "grate", [1.0, 1.0, 1.0], 55, true);
    }
    if name.ends_with("_carpet")
        || name.ends_with("_pressure_plate")
        || name == "moss_carpet"
        || name == "pale_moss_carpet"
        || name == "leaf_litter"
        || name == "wildflowers"
        || name == "pink_petals"
    {
        return ("thin_mat", "carpet", [1.0, 0.05, 1.0], 94, true);
    }
    if name.ends_with("_button") {
        return ("thin_mat", "button", [0.4, 0.15, 0.25], 96, true);
    }
    if name.ends_with("chain") || name.ends_with("lightning_rod") || name == "end_rod" {
        return ("thin_rod", "rod", [0.2, 1.0, 0.2], 95, true);
    }
    if name == "lantern"
        || name == "soul_lantern"
        || (name.ends_with("_lantern") && name != "sea_lantern" && name != "jack_o_lantern")
        || name == "conduit"
        || name == "heavy_core"
        || name.ends_with("hanging_sign")
    {
        return ("hanging_body", "lantern", [0.4, 0.55, 0.4], 85, true);
    }
    if name == "grindstone" || name == "bell" {
        return ("wheel_bracket", "decor", [0.75, 0.8, 0.5], 68, true);
    }
    if name.ends_with("anvil")
        || name == "hopper"
        || name == "lectern"
        || name == "enchanting_table"
        || name == "stonecutter"
    {
        return ("waisted_pedestal", "decor", [0.85, 0.85, 0.85], 45, true);
    }
    if name == "cauldron"
        || name == "composter"
        || name == "flower_pot"
        || name == "decorated_pot"
        || name == "campfire"
        || name == "soul_campfire"
    {
        return ("hollow_basin", "decor", [0.85, 0.85, 0.85], 42, true);
    }
    if name == "brewing_stand"
        || name.ends_with("candle")
        || name == "lever"
        || name == "tripwire_hook"
        || name.ends_with("torch")
        || name.ends_with("skull")
        || name.ends_with("_head")
        || name == "sea_pickle"
        || name == "turtle_egg"
        || name.contains("copper_golem_statue")
    {
        return ("stand_cluster", "decor", [0.45, 0.65, 0.45], 88, true);
    }
    if name.ends_with("_rail") || name == "rail" || name == "daylight_detector" {
        return ("thin_mat", "rail", [1.0, 0.15, 1.0], 88, true);
    }
    if name == "amethyst_cluster" || name.ends_with("amethyst_bud") || name == "pointed_dripstone" {
        return ("stand_cluster", "cross_plant", [0.6, 0.8, 0.6], 75, true);
    }
    if name == "scaffolding" {
        return ("grate_pane", "decor", [1.0, 1.0, 1.0], 62, true);
    }
    if name.ends_with("_pillar")
        || name.ends_with("_log")
        || name.ends_with("_stem")
        || name == "basalt"
        || name == "polished_basalt"
        || name == "bone_block"
    {
        return ("pillar_axis", "full_cube", [1.0, 1.0, 1.0], 0, false);
    }
    if name == "loom"
        || name == "blast_furnace"
        || name == "smoker"
        || name == "furnace"
        || name == "observer"
        || name == "dispenser"
        || name == "dropper"
        || name == "crafter"
        || name == "piston"
        || name == "sticky_piston"
        || name == "beehive"
        || name == "bee_nest"
        || name == "barrel"
        || name == "chiseled_bookshelf"
    {
        return (
            "full_cube_directional",
            "full_cube",
            [1.0, 1.0, 1.0],
            0,
            false,
        );
    }
    if transparent
        && (name.contains("leaves")
            || name.contains("vine")
            || name.contains("lichen")
            || name.contains("roots")
            || name.contains("flower")
            || name.contains("fern")
            || name.contains("sapling")
            || name.contains("coral")
            || name.contains("bush")
            || name.contains("tulip")
            || name.contains("poppy")
            || name.contains("dandelion"))
    {
        return ("stand_cluster", "cross_plant", [0.7, 0.8, 0.7], 70, false);
    }
    if distinct_faces {
        ("full_cube_layered", "full_cube", [1.0, 1.0, 1.0], 0, false)
    } else {
        ("full_cube_uniform", "full_cube", [1.0, 1.0, 1.0], 0, false)
    }
}

pub(super) fn shape_archetype_tree_path(arch: &str) -> &'static str {
    match arch {
        "full_cube_uniform" => "by_shape/full_cube/uniform",
        "full_cube_layered" => "by_shape/full_cube/layered",
        "full_cube_directional" => "by_shape/full_cube/directional",
        "pillar_axis" => "by_shape/full_cube/pillar_axis",
        "half_slab" => "by_shape/partial_solid/half_slab",
        "stair_step" => "by_shape/partial_solid/stair_step",
        "thin_panel" => "by_shape/partial_solid/thin_panel",
        "thin_mat" => "by_shape/partial_solid/thin_mat",
        "wall_post" => "by_shape/slender_linear/wall_post",
        "thin_rod" => "by_shape/slender_linear/thin_rod",
        "grate_pane" => "by_shape/slender_linear/grate_pane",
        "waisted_pedestal" => "by_shape/sculpted_object/waisted_pedestal",
        "wheel_bracket" => "by_shape/sculpted_object/wheel_bracket",
        "hollow_basin" => "by_shape/sculpted_object/hollow_basin",
        "hanging_body" => "by_shape/sculpted_object/hanging_body",
        _ => "by_shape/sculpted_object/stand_cluster",
    }
}
