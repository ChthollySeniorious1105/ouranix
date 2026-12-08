use super::{CatalogColorEntry, Palette};
use std::collections::HashSet;

impl Palette {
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
