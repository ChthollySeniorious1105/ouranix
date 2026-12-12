use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

mod catalog;
mod geometry;
mod mod_compat;
mod shapes;
#[cfg(test)]
mod tests;
mod vanilla_models;

pub use geometry::{
    biome_tint_code, block_tint_kind, build_sub_boxes, build_sub_boxes_ex, camera_tint_code,
};
use shapes::extract_prop;
pub use shapes::{
    BlockShape, BlockVisual, LiveModConnKind, classify_shape, fluid_corner_heights,
    fluid_single_height, is_vanilla_non_cube_baked_model, parse_fluid_level, shape_connects,
};
use vanilla_models::{VanillaModelTiles, build_vanilla_baked_model};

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
    #[serde(default)]
    extra_tiles: HashMap<String, u16>,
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
    extra_tiles: HashMap<String, u16>,
    mod_blocks: HashMap<String, ModBlockVisual>,
    custom_heads: HashMap<String, crate::custom_heads::CustomHeadPaletteEntry>,
    valid_blocks: HashSet<String>,
    aliases: HashMap<String, String>,
    pub spec_to_id: HashMap<String, u16>,
    pub id_to_vis: Vec<BlockVisual>,
    /// O(1) audit fast-path flags updated on every `get_or_insert` insertion.
    pub has_canopy_blocks: bool,
    pub has_tree_bark_blocks: bool,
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
                    extra_tiles: HashMap::new(),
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
            extra_tiles: meta.extra_tiles,
            mod_blocks: HashMap::new(),
            custom_heads: HashMap::new(),
            valid_blocks,
            aliases,
            spec_to_id: HashMap::new(),
            id_to_vis: Vec::new(),
            has_canopy_blocks: false,
            has_tree_bark_blocks: false,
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

    /// Vanilla `FullCube` blocks that render in the alpha-cutout opaque pass (`transparent == false`)
    /// yet have cutout holes or non-occluding silhouettes and therefore must NEVER cull adjacent faces.
    #[inline]
    pub(super) fn is_non_occluding_vanilla_cube(base: &str) -> bool {
        base.ends_with("_leaves")
            || base.ends_with("copper_grate")
            || matches!(
                base,
                "spawner"
                    | "trial_spawner"
                    | "vault"
                    | "mangrove_roots"
                    | "scaffolding"
                    | "slime_block"
                    | "honey_block"
                    | "barrier"
                    | "structure_void"
                    | "light"
                    | "pale_hanging_moss"
                    | "sculk_vein"
                    | "resin_clump"
                    | "frogspawn"
                    | "tripwire"
                    | "tripwire_hook"
                    | "red_mushroom"
                    | "brown_mushroom"
                    | "azalea"
                    | "flowering_azalea"
            )
    }

    /// Inspect the live atlas RGBA buffer to detect whether `tile` contains any transparent/cutout
    /// pixel (`alpha < 245`), so Mojang `client.jar` or custom resource-pack cutout cubes never cull neighbors.
    pub(super) fn tile_has_cutout_alpha(&self, tile: u16) -> bool {
        let cols = self.grid_cols as usize;
        let tpx = self.tile_px as usize;
        let atlas_px = self.atlas_px as usize;
        if cols == 0 || tpx == 0 || atlas_px == 0 {
            return false;
        }
        let needed = match atlas_px
            .checked_mul(atlas_px)
            .and_then(|n| n.checked_mul(4))
        {
            Some(n) => n,
            None => return false,
        };
        if self.atlas_rgba.len() < needed {
            return false;
        }
        let ti = tile as usize;
        let tx = (ti % cols) * tpx;
        let ty = (ti / cols) * tpx;
        if tx + tpx > atlas_px || ty + tpx > atlas_px {
            return false;
        }
        let rgba = self.atlas_rgba.as_slice();
        for py in ty..(ty + tpx) {
            let row = py * atlas_px;
            for px in tx..(tx + tpx) {
                if rgba[(row + px) * 4 + 3] < 245 {
                    return true;
                }
            }
        }
        false
    }

    #[inline]
    pub(super) fn block_has_cutout_tiles(&self, top: u16, side: u16, bottom: u16) -> bool {
        if self.tile_has_cutout_alpha(top) {
            return true;
        }
        if side != top && self.tile_has_cutout_alpha(side) {
            return true;
        }
        if bottom != top && bottom != side && self.tile_has_cutout_alpha(bottom) {
            return true;
        }
        false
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
                "sweet_berry_bush" => self
                    .meta_blocks
                    .get("azalea_leaves")
                    .or_else(|| self.meta_blocks.get("bush")),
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
                "pointed_dripstone" => self.meta_blocks.get("dripstone_block"),
                "chest" | "trapped_chest" | "crafting_table" => self.meta_blocks.get("oak_planks"),
                "ender_chest" => self.meta_blocks.get("obsidian"),
                "copper_chest" => self.meta_blocks.get("copper_block"),
                "exposed_copper_chest" => self.meta_blocks.get("exposed_copper"),
                "weathered_copper_chest" => self.meta_blocks.get("weathered_copper"),
                "oxidized_copper_chest" => self.meta_blocks.get("oxidized_copper"),
                "waxed_copper_door" => self.meta_blocks.get("copper_door"),
                "waxed_exposed_copper_door" => self.meta_blocks.get("exposed_copper_door"),
                "waxed_weathered_copper_door" => self.meta_blocks.get("weathered_copper_door"),
                "waxed_oxidized_copper_door" => self.meta_blocks.get("oxidized_copper_door"),
                "heavy_weighted_pressure_plate" => self.meta_blocks.get("iron_block"),
                "light_weighted_pressure_plate" => self.meta_blocks.get("gold_block"),
                "scaffolding" => self
                    .meta_blocks
                    .get("bamboo_planks")
                    .or_else(|| self.meta_blocks.get("oak_planks")),
                "cake" => self.meta_blocks.get("white_wool"),
                // Authentic material-matched fallback tiles for utility/detail vanilla blocks not directly keyed in atlas_meta["blocks"]!
                "loom" | "beehive" | "bee_nest" => self.meta_blocks.get("oak_planks"),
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
            let dirt_tile = self
                .meta_blocks
                .get("dirt")
                .map(|c| c.side)
                .unwrap_or(e.side);
            let oak_planks_tile = self
                .meta_blocks
                .get("oak_planks")
                .map(|c| c.side)
                .unwrap_or(e.side);
            let lectern_sides_tile = self
                .extra_tiles
                .get("lectern_sides")
                .copied()
                .unwrap_or(oak_planks_tile);
            let potted_plant_tile = base.strip_prefix("potted_").and_then(|plant_raw| {
                let pkey = match plant_raw {
                    "azalea_bush" => "azalea",
                    "flowering_azalea_bush" => "flowering_azalea",
                    other => other,
                };
                self.meta_blocks
                    .get(pkey)
                    .or_else(|| self.meta_blocks.get("poppy"))
                    .map(|pe| {
                        (
                            pe.side,
                            block_tint_kind(&base, 1) != 0 || block_tint_kind(pkey, 1) != 0,
                        )
                    })
            });
            let baked_model = build_vanilla_baked_model(
                &base,
                &full,
                shape,
                VanillaModelTiles {
                    top_tile: e.top,
                    tile: e.side,
                    bottom_tile: e.bottom,
                    cobble_tile,
                    dark_oak_tile,
                    stone_tile,
                    bamboo_stalk_tile,
                    dirt_tile,
                    oak_planks_tile,
                    lectern_sides_tile,
                    potted_plant_tile,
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
            let is_translucent_baked = matches!(base.as_str(), "honey_block" | "slime_block");
            let transparent = (e.transparent && !is_cutout_shape)
                || base.contains("glass_pane")
                || is_translucent_baked;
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
            let has_cutout = Self::is_non_occluding_vanilla_cube(&base)
                || self.block_has_cutout_tiles(e.top, e.side, e.bottom);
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
                    && !has_cutout,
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
            let has_cutout = Self::is_non_occluding_vanilla_cube(&base);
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
                is_full_cube: shape == BlockShape::FullCube && !transparent && !has_cutout,
                baked_model: None,
                live_mod_conn: None,
            }
        };
        let bn = vis.base_name.as_str();
        if bn.ends_with("_leaves")
            || bn.ends_with("_stained_glass")
            || matches!(
                bn,
                "nether_wart_block"
                    | "warped_wart_block"
                    | "azalea"
                    | "flowering_azalea"
                    | "moss_block"
                    | "moss_carpet"
                    | "pink_petals"
                    | "spore_blossom"
                    | "vine"
                    | "fern"
                    | "large_fern"
                    | "bamboo"
                    | "hanging_roots"
                    | "lily_pad"
                    | "sugar_cane"
                    | "dead_bush"
                    | "sweet_berry_bush"
                    | "yellow_terracotta"
                    | "orange_terracotta"
            )
        {
            self.has_canopy_blocks = true;
        }
        if (bn.ends_with("_wood") && !bn.starts_with("stripped_"))
            || matches!(bn, "crimson_hyphae" | "warped_hyphae")
        {
            self.has_tree_bark_blocks = true;
        }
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
}
