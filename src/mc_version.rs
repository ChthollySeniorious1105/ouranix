use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Supported Minecraft Java Edition target versions in Ouranix (4 discrete targets, not a continuous range;
/// intermediate releases such as 1.21.2–1.21.10 are not separately modeled).
/// Default is `1.21.11` unless the user explicitly chooses `1.20.1`, `1.21.1`, or `26.3`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum McVersion {
    #[serde(rename = "1.20.1")]
    V1_20_1,
    #[serde(rename = "1.21.1")]
    V1_21_1,
    #[serde(rename = "1.21.11")]
    #[default]
    V1_21_11,
    /// Preview / 26.x target (`26.1` / `26.2` / `26.3` / `latest` fold to `V26_3`).
    /// Block IDs added in 26.x (e.g. `poplar_*`, `sulfur_*`, `cinnabar_*`) are preserved in NBT/exports;
    /// blocks absent from built-in `assets/atlas_meta.json` render with clean-room fallback textures
    /// until a matching local client `.jar` is provided.
    #[serde(rename = "26.3")]
    V26_3,
}

impl McVersion {
    pub fn parse(raw: &str) -> Result<Self, String> {
        let s = raw.trim().to_lowercase();
        let clean = s
            .strip_prefix("mc")
            .unwrap_or(&s)
            .trim()
            .trim_start_matches('v');
        match clean {
            "" | "default" | "1.21.11" => Ok(McVersion::V1_21_11),
            "26.3" | "26.2" | "26.1" | "26" | "26.x" | "latest" => Ok(McVersion::V26_3),
            "1.21.1" | "1.21" => Ok(McVersion::V1_21_1),
            "1.20.1" | "1.20" => Ok(McVersion::V1_20_1),
            other => Err(format!(
                "不支持的 Minecraft 版本 '{}'（支持: 1.20.1 / 1.21.1 / 1.21.11 / 26.3，默认 1.21.11）",
                other
            )),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            McVersion::V1_20_1 => "1.20.1",
            McVersion::V1_21_1 => "1.21.1",
            McVersion::V1_21_11 => "1.21.11",
            McVersion::V26_3 => "26.3",
        }
    }

    /// Minecraft Java Anvil `DataVersion`:
    /// - `1.20.1`: 3465 (official release)
    /// - `1.21.1`: 3955 (official release)
    /// - `1.21.11`: 4671 (official release)
    /// - `26.3`: 5023 (26.x preview/drop target; verify against your target client `.jar` `version.json` if needed)
    pub fn data_version(&self) -> i32 {
        match self {
            McVersion::V1_20_1 => 3465,
            McVersion::V1_21_1 => 3955,
            McVersion::V1_21_11 => 4671,
            McVersion::V26_3 => 5023,
        }
    }

    /// Minecraft Datapack `pack_format`:
    /// - `1.20.1`: 15 | `1.21.1`: 48 | `1.21.11`: 94 | `26.3`: 121 (26.x preview target)
    pub fn pack_format(&self) -> i32 {
        match self {
            McVersion::V1_20_1 => 15,
            McVersion::V1_21_1 => 48,
            McVersion::V1_21_11 => 94,
            McVersion::V26_3 => 121,
        }
    }

    /// Official Litematica schematic format version for this Minecraft release:
    /// - MC 1.20.1 (<=1.20.4): Litematica v6
    /// - MC 1.21.1 / 1.21.11 / 26.3 (>=1.20.5 data-component era): Litematica v7 (SubVersion 1)
    pub fn default_litematic_version(&self) -> i32 {
        match self {
            McVersion::V1_20_1 => 6,
            McVersion::V1_21_1 | McVersion::V1_21_11 | McVersion::V26_3 => 7,
        }
    }

    /// MC 1.20.1 & 1.21.1 use JSON-encoded text strings in Sign & TextDisplay NBT;
    /// MC 1.21.5+ (1.21.11 & 26.3) uses native NBT strings / NBT text compounds!
    pub fn uses_json_text_components(&self) -> bool {
        matches!(self, McVersion::V1_20_1 | McVersion::V1_21_1)
    }

    /// MC 1.20.1 uses Byte `Count` in item stacks; MC 1.20.5+ (1.21.1, 1.21.11, 26.3) uses Int `count`!
    pub fn uses_legacy_item_count(&self) -> bool {
        matches!(self, McVersion::V1_20_1)
    }

    /// MC 1.20.1 uses legacy `Patterns: [{Pattern: "cr", Color: 4}]` on banners;
    /// MC 1.20.5+ (1.21.1, 1.21.11, 26.3) uses `patterns: [{pattern: "minecraft:cross", color: "yellow"}]`!
    pub fn uses_legacy_banner_patterns(&self) -> bool {
        matches!(self, McVersion::V1_20_1)
    }

    /// MC 1.21.9+ (`1.21.11` & `26.3`) uses `spawn` compound & namespaced `game_rules`
    pub fn uses_12111_level_schema(&self) -> bool {
        matches!(self, McVersion::V1_21_11 | McVersion::V26_3)
    }

    /// MC 26.1+ (`26.3`) decentralized save layout (`dimensions/minecraft/overworld/region`,
    /// `data/minecraft/game_rules.dat`, `data/minecraft/world_gen_settings.dat`, `difficulty_settings`)
    pub fn uses_26_world_layout(&self) -> bool {
        matches!(self, McVersion::V26_3)
    }

    /// Recognize vanilla blocks introduced in MC 26.1–26.3 (Tiny Takeover / Chaos Cubed / Wilderness Bound)
    /// so `26.3` worlds and Litematica v7 imports preserve them natively without falling back to stone_bricks!
    pub fn is_26_3_vanilla_block(b: &str) -> bool {
        const DYE_PREFIXES: &[&str] = &[
            "white_",
            "orange_",
            "magenta_",
            "light_blue_",
            "yellow_",
            "lime_",
            "pink_",
            "gray_",
            "light_gray_",
            "cyan_",
            "purple_",
            "blue_",
            "brown_",
            "green_",
            "red_",
            "black_",
        ];
        if (b.ends_with("_wool_stairs")
            || b.ends_with("_wool_slab")
            || b.ends_with("_concrete_stairs")
            || b.ends_with("_concrete_slab")
            || b.ends_with("_cushion"))
            && DYE_PREFIXES.iter().any(|p| b.starts_with(p))
        {
            return true;
        }
        matches!(
            b,
            // 26.1 Tiny Takeover
            "golden_dandelion" | "potted_golden_dandelion"
            // 26.2 Chaos Cubed
            | "sulfur_block" | "sulfur_ore" | "deepslate_sulfur_ore" | "sulfur_crystal"
            | "cinnabar_block" | "cinnabar_bricks" | "cinnabar_brick_stairs"
            | "cinnabar_brick_slab" | "cinnabar_brick_wall" | "polished_cinnabar"
            | "chiseled_cinnabar"
            // 26.3 Wilderness Bound (Poplar wood set, Dappled Forest flora, Camping)
            | "poplar_log" | "poplar_wood" | "stripped_poplar_log" | "stripped_poplar_wood"
            | "poplar_planks" | "poplar_stairs" | "poplar_slab" | "poplar_fence"
            | "poplar_fence_gate" | "poplar_door" | "poplar_trapdoor"
            | "poplar_pressure_plate" | "poplar_button" | "poplar_sign" | "poplar_wall_sign"
            | "poplar_hanging_sign" | "poplar_wall_hanging_sign" | "poplar_shelf"
            | "poplar_leaves" | "red_poplar_leaves" | "orange_poplar_leaves" | "yellow_poplar_leaves"
            | "poplar_sapling" | "potted_poplar_sapling"
            | "shelf_mushroom" | "red_shrub" | "straw_bed" | "cushion"
        )
    }

    /// Blocks introduced in MC 26.1–26.3 -> closest MC 1.21.11 native equivalent (used for downgrades
    /// AND as visual texture fallback in Ouranix's 1.21.11 vanilla atlas).
    pub fn sub_post_12111(b: &str) -> Option<&'static str> {
        if b.ends_with("_wool_stairs") || b.ends_with("_concrete_stairs") {
            return Some(if b.starts_with("white_") || b.starts_with("light_gray_") {
                "smooth_quartz_stairs"
            } else if b.starts_with("black_") || b.starts_with("gray_") {
                "polished_deepslate_stairs"
            } else if b.starts_with("red_") || b.starts_with("pink_") {
                "brick_stairs"
            } else if b.starts_with("orange_") || b.starts_with("yellow_") {
                "smooth_red_sandstone_stairs"
            } else if b.starts_with("cyan_")
                || b.starts_with("blue_")
                || b.starts_with("light_blue_")
            {
                "prismarine_brick_stairs"
            } else if b.starts_with("green_") || b.starts_with("lime_") {
                "dark_prismarine_stairs"
            } else if b.starts_with("purple_") || b.starts_with("magenta_") {
                "purpur_stairs"
            } else if b.starts_with("brown_") {
                "mud_brick_stairs"
            } else {
                "stone_brick_stairs"
            });
        }
        if b.ends_with("_wool_slab") || b.ends_with("_concrete_slab") {
            return Some(if b.starts_with("white_") || b.starts_with("light_gray_") {
                "smooth_quartz_slab"
            } else if b.starts_with("black_") || b.starts_with("gray_") {
                "polished_deepslate_slab"
            } else if b.starts_with("red_") || b.starts_with("pink_") {
                "brick_slab"
            } else if b.starts_with("orange_") || b.starts_with("yellow_") {
                "smooth_red_sandstone_slab"
            } else if b.starts_with("cyan_")
                || b.starts_with("blue_")
                || b.starts_with("light_blue_")
            {
                "prismarine_brick_slab"
            } else if b.starts_with("green_") || b.starts_with("lime_") {
                "dark_prismarine_slab"
            } else if b.starts_with("purple_") || b.starts_with("magenta_") {
                "purpur_slab"
            } else if b.starts_with("brown_") {
                "mud_brick_slab"
            } else {
                "stone_brick_slab"
            });
        }
        if b == "cushion" || b.ends_with("_cushion") {
            return Some("white_carpet");
        }
        match b {
            "golden_dandelion" => Some("dandelion"),
            "potted_golden_dandelion" => Some("potted_dandelion"),
            "sulfur_block" => Some("yellow_terracotta"),
            "sulfur_ore" => Some("gold_ore"),
            "deepslate_sulfur_ore" => Some("deepslate_gold_ore"),
            "sulfur_crystal" => Some("amethyst_cluster"),
            "cinnabar_block" | "polished_cinnabar" => Some("red_terracotta"),
            "cinnabar_bricks" | "chiseled_cinnabar" => Some("red_nether_bricks"),
            "cinnabar_brick_stairs" => Some("red_nether_brick_stairs"),
            "cinnabar_brick_slab" => Some("red_nether_brick_slab"),
            "cinnabar_brick_wall" => Some("red_nether_brick_wall"),
            "poplar_log" => Some("birch_log"),
            "poplar_wood" => Some("birch_wood"),
            "stripped_poplar_log" => Some("stripped_birch_log"),
            "stripped_poplar_wood" => Some("stripped_birch_wood"),
            "poplar_planks" => Some("birch_planks"),
            "poplar_stairs" => Some("birch_stairs"),
            "poplar_slab" => Some("birch_slab"),
            "poplar_fence" => Some("birch_fence"),
            "poplar_fence_gate" => Some("birch_fence_gate"),
            "poplar_door" => Some("birch_door"),
            "poplar_trapdoor" => Some("birch_trapdoor"),
            "poplar_pressure_plate" => Some("birch_pressure_plate"),
            "poplar_button" => Some("birch_button"),
            "poplar_sign" => Some("birch_sign"),
            "poplar_wall_sign" => Some("birch_wall_sign"),
            "poplar_hanging_sign" => Some("birch_hanging_sign"),
            "poplar_wall_hanging_sign" => Some("birch_wall_hanging_sign"),
            "poplar_shelf" => Some("birch_shelf"),
            "poplar_leaves" | "yellow_poplar_leaves" => Some("birch_leaves"),
            "red_poplar_leaves" | "orange_poplar_leaves" => Some("azalea_leaves"),
            "poplar_sapling" => Some("birch_sapling"),
            "potted_poplar_sapling" => Some("potted_birch_sapling"),
            "shelf_mushroom" => Some("brown_mushroom_block"),
            "red_shrub" => Some("sweet_berry_bush"),
            "straw_bed" => Some("yellow_bed"),
            _ => None,
        }
    }

    /// Adapt a canonical vanilla block base name to `self`, returning `Some(substitute)`
    /// whenever that block does NOT exist in `self` (across MC 1.20.1 / 1.21.1 / 1.21.11 / 26.3).
    /// Returns `None` if the block already natively exists in `self`!
    pub fn substitute_vanilla_block(&self, base_canonical: &str) -> Option<&'static str> {
        if matches!(self, McVersion::V26_3) {
            return None;
        }

        // ---- Phase 0: Blocks added in MC 26.1–26.3 (absent in <=1.21.11) ----
        let mut cur_opt: Option<&'static str> = None;
        let cur_name = if let Some(sub0) = Self::sub_post_12111(base_canonical) {
            cur_opt = Some(sub0);
            sub0
        } else {
            base_canonical
        };

        if matches!(self, McVersion::V1_21_11) {
            return cur_opt;
        }

        // ---- Phase 1: Blocks added/renamed AFTER 1.21.1 (absent in BOTH 1.21.1 and 1.20.1) ----
        if let Some(sub1) = Self::sub_post_1211(cur_name) {
            if matches!(self, McVersion::V1_20_1)
                && let Some(sub2) = Self::sub_post_1201(sub1)
            {
                return Some(sub2);
            }
            return Some(sub1);
        }

        // ---- Phase 2: Blocks added/renamed AFTER 1.20.1 (absent ONLY in 1.20.1) ----
        if matches!(self, McVersion::V1_20_1)
            && let Some(sub2) = Self::sub_post_1201(cur_name)
        {
            return Some(sub2);
        }

        cur_opt
    }

    /// Blocks introduced or renamed between 1.21.2 and 1.21.11 -> closest 1.21.1 native equivalent.
    fn sub_post_1211(b: &str) -> Option<&'static str> {
        // 1.21.9 Copper Age rename: `iron_chain` -> `chain` in <=1.21.8!
        if b == "iron_chain" {
            return Some("chain");
        }
        // 1.21.9 Wood Shelves -> `chiseled_bookshelf` (preserves horizontal `facing`!)
        if b.ends_with("_shelf") {
            return Some("chiseled_bookshelf");
        }
        // 1.21.9 Copper architectural utility blocks
        if b.ends_with("copper_bars") {
            return Some("iron_bars");
        }
        if b.ends_with("copper_chain") {
            return Some("chain");
        }
        if b.ends_with("copper_lantern") {
            return Some(if b.contains("oxidized") || b.contains("weathered") {
                "soul_lantern"
            } else {
                "lantern"
            });
        }
        if b == "copper_torch" {
            return Some("torch");
        }
        if b == "copper_wall_torch" {
            return Some("wall_torch");
        }
        if b.ends_with("copper_chest") {
            return Some("chest");
        }
        if b.ends_with("copper_golem_statue") {
            return Some(if b.contains("oxidized") {
                "oxidized_cut_copper"
            } else if b.contains("weathered") {
                "weathered_cut_copper"
            } else if b.contains("exposed") {
                "exposed_cut_copper"
            } else {
                "cut_copper"
            });
        }
        if b.ends_with("_lightning_rod") && b != "lightning_rod" {
            return Some("lightning_rod");
        }

        // 1.21.4 The Garden Awakens (Pale Garden & Resin)
        match b {
            "pale_oak_log" => Some("birch_log"),
            "pale_oak_wood" => Some("birch_wood"),
            "stripped_pale_oak_log" => Some("stripped_birch_log"),
            "stripped_pale_oak_wood" => Some("stripped_birch_wood"),
            "pale_oak_planks" => Some("birch_planks"),
            "pale_oak_stairs" => Some("birch_stairs"),
            "pale_oak_slab" => Some("birch_slab"),
            "pale_oak_fence" => Some("birch_fence"),
            "pale_oak_fence_gate" => Some("birch_fence_gate"),
            "pale_oak_door" => Some("birch_door"),
            "pale_oak_trapdoor" => Some("birch_trapdoor"),
            "pale_oak_pressure_plate" => Some("birch_pressure_plate"),
            "pale_oak_button" => Some("birch_button"),
            "pale_oak_sign" => Some("birch_sign"),
            "pale_oak_wall_sign" => Some("birch_wall_sign"),
            "pale_oak_hanging_sign" => Some("birch_hanging_sign"),
            "pale_oak_wall_hanging_sign" => Some("birch_wall_hanging_sign"),
            "pale_oak_leaves" => Some("birch_leaves"),
            "pale_oak_sapling" => Some("birch_sapling"),
            "potted_pale_oak_sapling" => Some("potted_birch_sapling"),
            "pale_moss_block" => Some("moss_block"),
            "pale_moss_carpet" => Some("moss_carpet"),
            "pale_hanging_moss" => Some("hanging_roots"),
            "creaking_heart" => Some("stripped_dark_oak_log"),
            "open_eyeblossom" => Some("orange_tulip"),
            "potted_open_eyeblossom" => Some("potted_orange_tulip"),
            "closed_eyeblossom" => Some("white_tulip"),
            "potted_closed_eyeblossom" => Some("potted_white_tulip"),
            "resin_block" => Some("orange_terracotta"),
            "resin_bricks" => Some("bricks"),
            "resin_brick_stairs" => Some("brick_stairs"),
            "resin_brick_slab" => Some("brick_slab"),
            "resin_brick_wall" => Some("brick_wall"),
            "chiseled_resin_bricks" => Some("chiseled_red_sandstone"),
            "resin_clump" => Some("glow_lichen"),
            // 1.21.5 Spring to Life
            "bush" => Some("fern"),
            "firefly_bush" => Some("sweet_berry_bush"),
            "short_dry_grass" | "tall_dry_grass" => Some("dead_bush"),
            "leaf_litter" => Some("brown_carpet"),
            "wildflowers" => Some("pink_petals"),
            "cactus_flower" => Some("pink_tulip"),
            "test_block" | "test_instance_block" => Some("polished_andesite"),
            // 1.21.6 Chase the Skies
            "dried_ghast" => Some("bone_block"),
            _ => None,
        }
    }

    /// Blocks introduced or renamed between 1.20.2 and 1.21.1 -> closest 1.20.1 native equivalent.
    fn sub_post_1201(b: &str) -> Option<&'static str> {
        // 1.20.3 rename: `short_grass` -> `grass` in 1.20.1!
        if b == "short_grass" {
            return Some("grass");
        }
        // 1.21 Tricky Trials: Copper Grates, Copper Bulbs, Chiseled Copper, Copper Doors & Trapdoors
        if b.ends_with("chiseled_copper") {
            let waxed = b.starts_with("waxed_");
            return Some(
                match (
                    waxed,
                    b.contains("oxidized"),
                    b.contains("weathered"),
                    b.contains("exposed"),
                ) {
                    (true, true, _, _) => "waxed_oxidized_cut_copper",
                    (true, _, true, _) => "waxed_weathered_cut_copper",
                    (true, _, _, true) => "waxed_exposed_cut_copper",
                    (true, _, _, _) => "waxed_cut_copper",
                    (false, true, _, _) => "oxidized_cut_copper",
                    (false, _, true, _) => "weathered_cut_copper",
                    (false, _, _, true) => "exposed_cut_copper",
                    (false, _, _, _) => "cut_copper",
                },
            );
        }
        if b.ends_with("copper_grate") {
            return Some(if b.contains("oxidized") {
                "oxidized_cut_copper"
            } else if b.contains("weathered") {
                "weathered_cut_copper"
            } else if b.contains("exposed") {
                "exposed_cut_copper"
            } else {
                "cut_copper"
            });
        }
        if b.ends_with("copper_bulb") {
            return Some(if b.contains("oxidized") || b.contains("weathered") {
                "sea_lantern"
            } else {
                "ochre_froglight"
            });
        }
        if b.ends_with("copper_door") {
            return Some(if b.contains("oxidized") || b.contains("weathered") {
                "warped_door"
            } else {
                "acacia_door"
            });
        }
        if b.ends_with("copper_trapdoor") {
            return Some(if b.contains("oxidized") || b.contains("weathered") {
                "warped_trapdoor"
            } else {
                "acacia_trapdoor"
            });
        }

        // 1.21 Tricky Trials: Tuff Architectural Family & Trial Blocks
        match b {
            "tuff_stairs" => Some("andesite_stairs"),
            "tuff_slab" => Some("andesite_slab"),
            "tuff_wall" => Some("andesite_wall"),
            "polished_tuff" => Some("polished_andesite"),
            "polished_tuff_stairs" => Some("polished_andesite_stairs"),
            "polished_tuff_slab" => Some("polished_andesite_slab"),
            "polished_tuff_wall" => Some("andesite_wall"),
            "tuff_bricks" => Some("stone_bricks"),
            "tuff_brick_stairs" => Some("stone_brick_stairs"),
            "tuff_brick_slab" => Some("stone_brick_slab"),
            "tuff_brick_wall" => Some("stone_brick_wall"),
            "chiseled_tuff" | "chiseled_tuff_bricks" => Some("chiseled_stone_bricks"),
            "crafter" => Some("dropper"),
            "trial_spawner" => Some("spawner"),
            "vault" => Some("polished_deepslate"),
            "heavy_core" => Some("blackstone"),
            _ => None,
        }
    }

    /// Check whether a vanilla block base name is natively valid in `self`.
    pub fn is_valid_vanilla_block(&self, base: &str, v12111_valid: &HashSet<String>) -> bool {
        match self {
            McVersion::V26_3 => v12111_valid.contains(base) || Self::is_26_3_vanilla_block(base),
            McVersion::V1_21_11 => v12111_valid.contains(base),
            McVersion::V1_21_1 => {
                if base == "chain" {
                    return true;
                }
                v12111_valid.contains(base) && Self::sub_post_1211(base).is_none()
            }
            McVersion::V1_20_1 => {
                if base == "chain" || base == "grass" {
                    return true;
                }
                v12111_valid.contains(base)
                    && Self::sub_post_1211(base).is_none()
                    && Self::sub_post_1201(base).is_none()
            }
        }
    }

    /// Adapt biome ID to `self` (`pale_garden` requires >=1.21.4; `dappled_forest` / `sulfur_caves` require 26.x).
    pub fn adapt_biome<'a>(&self, biome: &'a str) -> &'a str {
        let clean = biome.strip_prefix("minecraft:").unwrap_or(biome);
        if !matches!(self, McVersion::V26_3) {
            if clean == "dappled_forest" {
                return "minecraft:forest";
            }
            if clean == "sulfur_caves" {
                return "minecraft:dripstone_caves";
            }
        }
        if !matches!(self, McVersion::V1_21_11 | McVersion::V26_3) && clean == "pale_garden" {
            "minecraft:dark_forest"
        } else {
            biome
        }
    }

    /// Detect which of the 4 supported MC versions (`1.20.1`, `1.21.1`, `1.21.11`, `26.3`) match a mod's
    /// declared version range or JAR filename!
    pub fn match_mod_versions(range_hint: &str, filename: &str) -> Vec<String> {
        let mut out = Vec::new();
        let combined = format!("{} {}", range_hint.to_lowercase(), filename.to_lowercase());

        // 1. Check explicit version tokens in range or filename first
        let has_1201 = combined.contains("1.20.1")
            || combined.contains("1.20.x")
            || combined.contains("1.20,");
        let has_12111 = combined.contains("1.21.11");
        let has_1211 = (combined.contains("1.21.1")
            && !combined.contains("1.21.10")
            && !combined.contains("1.21.11"))
            || combined.contains("1.21.x")
            || combined.contains("[1.21,")
            || combined.contains(">=1.21");
        let has_263 = combined.contains("26.3")
            || combined.contains("26.x")
            || combined.contains("[26.")
            || combined.contains(">=26");

        if has_1201 {
            out.push("1.20.1".to_string());
        }
        if has_1211 {
            out.push("1.21.1".to_string());
        }
        if has_12111 {
            out.push("1.21.11".to_string());
        }
        if has_263 {
            out.push("26.3".to_string());
        }

        // 2. Check Maven/SemVer range syntax (e.g. `[1.21,1.22)`, `~1.21.1`, `>=1.20.1 <1.21`)
        if out.is_empty() && !range_hint.trim().is_empty() {
            let rh = range_hint.trim();
            if rh == "*" {
                return vec![
                    "1.20.1".into(),
                    "1.21.1".into(),
                    "1.21.11".into(),
                    "26.3".into(),
                ];
            }
            if rh.contains("1.20") && rh.contains("1.22") {
                return vec!["1.20.1".into(), "1.21.1".into(), "1.21.11".into()];
            }
            if rh.contains("1.21") && (rh.contains("1.22") || rh.starts_with(">=")) {
                out.push("1.21.1".into());
                out.push("1.21.11".into());
                if rh.starts_with(">=") && !rh.contains('<') && !rh.contains("1.22") {
                    out.push("26.3".into());
                }
            } else if rh.contains("1.20") {
                out.push("1.20.1".into());
            } else if rh.contains("26.") {
                out.push("26.3".into());
            }
        }
        out
    }
}

/// Normalize mod loader string ("vanilla" | "fabric" | "neoforge" | "forge")
pub fn normalize_mod_loader(raw: &str) -> String {
    match raw.trim().to_lowercase().as_str() {
        "neoforge" | "neo" => "neoforge".to_string(),
        "fabric" | "quilt" => "fabric".to_string(),
        "forge" => "forge".to_string(),
        _ => "vanilla".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mc_version_block_substitutions() {
        assert_eq!(McVersion::default(), McVersion::V1_21_11);
        assert_eq!(McVersion::V1_20_1.data_version(), 3465);
        assert_eq!(McVersion::V1_21_1.data_version(), 3955);
        assert_eq!(McVersion::V1_21_11.data_version(), 4671);
        assert_eq!(McVersion::V26_3.data_version(), 5023);
        assert_eq!(McVersion::V26_3.pack_format(), 121);
        assert_eq!(McVersion::V1_20_1.default_litematic_version(), 6);
        assert_eq!(McVersion::V1_21_1.default_litematic_version(), 7);
        assert_eq!(McVersion::V1_21_11.default_litematic_version(), 7);
        assert_eq!(McVersion::V26_3.default_litematic_version(), 7);
        assert_eq!(McVersion::parse("26.3").unwrap(), McVersion::V26_3);
        assert!(McVersion::V26_3.uses_26_world_layout());
        assert!(!McVersion::V1_21_11.uses_26_world_layout());

        // 26.3 keeps all 26.x and 1.21.11 blocks untouched!
        assert_eq!(
            McVersion::V26_3.substitute_vanilla_block("poplar_planks"),
            None
        );
        assert_eq!(
            McVersion::V26_3.substitute_vanilla_block("white_concrete_stairs"),
            None
        );
        assert_eq!(
            McVersion::V26_3.substitute_vanilla_block("golden_dandelion"),
            None
        );
        assert_eq!(
            McVersion::V26_3.substitute_vanilla_block("iron_chain"),
            None
        );

        // 1.21.11 keeps all 1.21.x blocks untouched, downgrades 26.3 blocks!
        assert_eq!(
            McVersion::V1_21_11.substitute_vanilla_block("iron_chain"),
            None
        );
        assert_eq!(
            McVersion::V1_21_11.substitute_vanilla_block("pale_oak_planks"),
            None
        );
        assert_eq!(
            McVersion::V1_21_11.substitute_vanilla_block("tuff_bricks"),
            None
        );
        assert_eq!(
            McVersion::V1_21_11.substitute_vanilla_block("poplar_planks"),
            Some("birch_planks")
        );
        assert_eq!(
            McVersion::V1_21_11.substitute_vanilla_block("poplar_shelf"),
            Some("birch_shelf")
        );
        assert_eq!(
            McVersion::V1_21_11.substitute_vanilla_block("white_concrete_stairs"),
            Some("smooth_quartz_stairs")
        );

        // 1.21.1 recursively downgrades 26.3 -> 1.21.11 -> 1.21.1 (e.g. poplar_shelf -> birch_shelf -> chiseled_bookshelf)!
        assert_eq!(
            McVersion::V1_21_1.substitute_vanilla_block("poplar_shelf"),
            Some("chiseled_bookshelf")
        );
        assert_eq!(
            McVersion::V1_21_1.substitute_vanilla_block("iron_chain"),
            Some("chain")
        );
        assert_eq!(
            McVersion::V1_21_1.substitute_vanilla_block("pale_oak_planks"),
            Some("birch_planks")
        );
        assert_eq!(
            McVersion::V1_21_1.substitute_vanilla_block("resin_bricks"),
            Some("bricks")
        );
        assert_eq!(
            McVersion::V1_21_1.substitute_vanilla_block("oak_shelf"),
            Some("chiseled_bookshelf")
        );
        assert_eq!(
            McVersion::V1_21_1.substitute_vanilla_block("oxidized_copper_lantern"),
            Some("soul_lantern")
        );
        assert_eq!(
            McVersion::V1_21_1.substitute_vanilla_block("tuff_bricks"),
            None
        );
        assert_eq!(
            McVersion::V1_21_1.substitute_vanilla_block("copper_bulb"),
            None
        );
        assert_eq!(
            McVersion::V1_21_1.substitute_vanilla_block("short_grass"),
            None
        );

        // 1.20.1 downgrades 26.3 + 1.21.4+/1.21.9+ + 1.20.3/1.21 blocks!
        assert_eq!(
            McVersion::V1_20_1.substitute_vanilla_block("poplar_shelf"),
            Some("chiseled_bookshelf")
        );
        assert_eq!(
            McVersion::V1_20_1.substitute_vanilla_block("iron_chain"),
            Some("chain")
        );
        assert_eq!(
            McVersion::V1_20_1.substitute_vanilla_block("short_grass"),
            Some("grass")
        );
        assert_eq!(
            McVersion::V1_20_1.substitute_vanilla_block("tuff_bricks"),
            Some("stone_bricks")
        );
        assert_eq!(
            McVersion::V1_20_1.substitute_vanilla_block("polished_tuff_wall"),
            Some("andesite_wall")
        );
        assert_eq!(
            McVersion::V1_20_1.substitute_vanilla_block("copper_bulb"),
            Some("ochre_froglight")
        );
        assert_eq!(
            McVersion::V1_20_1.substitute_vanilla_block("oxidized_copper_bulb"),
            Some("sea_lantern")
        );
        assert_eq!(
            McVersion::V1_20_1.substitute_vanilla_block("oxidized_copper_door"),
            Some("warped_door")
        );
        assert_eq!(
            McVersion::V1_20_1.substitute_vanilla_block("pale_oak_stairs"),
            Some("birch_stairs")
        );
        assert_eq!(
            McVersion::V1_20_1.substitute_vanilla_block("oak_shelf"),
            Some("chiseled_bookshelf")
        );
        assert_eq!(
            McVersion::V1_20_1.substitute_vanilla_block("cherry_planks"),
            None
        ); // 1.20.0 native!
    }
}
