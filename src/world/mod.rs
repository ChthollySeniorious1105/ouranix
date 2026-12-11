use crate::palette::Palette;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

mod history;
mod types;
pub use types::*;

const MAX_BLOCK_DELTAS: usize = 160_000;
const MAX_UNDO_HISTORY: usize = 48;
/// Hard 512 MB memory cap for Undo+Redo history (prevents OOM even across 2048x2048+ mega-edits!)
const MAX_UNDO_BYTES: usize = 512 * 1024 * 1024;

static NEXT_WORLD_UID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

pub struct World {
    pub uid: u64,
    pub name: String,
    pub mc_version: crate::mc_version::McVersion,
    pub mod_loader: String,
    pub revision: u64,
    pub min_y_limit: i32,
    pub max_y_limit: i32,
    pub spawn: [i32; 3],
    pub chunks: HashMap<(i32, i32), ChunkCol>,
    pub palette: Palette,
    pub biome_palette: Vec<String>,
    pub biome_to_id: HashMap<String, u8>,
    pub templates: HashMap<String, VoxelTemplate>,
    pub region_locks: HashMap<String, RegionLock>,
    pub block_entities: HashMap<(i32, i32, i32), BlockEntityData>,
    pub embedded_custom_heads:
        std::collections::BTreeMap<String, crate::custom_heads::CustomHeadDef>,
    pub display_entities: Vec<DisplayEntity>,
    pub vanilla_entities: Vec<VanillaEntity>,
    pub annotations: Vec<SpatialAnnotation>,
    pub parts: BTreeMap<String, WorldPartRecord>,
    /// True ONLY when this world was populated by importing an external schematic/save
    /// (`.litematic`/`.schem`/`.schematic`/`.nbt`/Anvil `.mca`) which carries no Ouranix `parts` table.
    pub imported_from_external_schematic: bool,
    pub variants: Vec<crate::variants::DesignVariant>,
    pub active_variant_id: Option<String>,
    pub intent_ledger: Option<crate::craft_eval::IntentLedger>,
    pub refspec: Option<crate::refspec::RefSpec>,
    pub audit_waiver: Option<AuditWaiver>,
    pub pending_audit_appeal: Option<PendingAuditAppeal>,
    pub undo_stack: Vec<TxRecord>,
    pub redo_stack: Vec<TxRecord>,
    pub max_undo_depth: usize,
    pub max_undo_bytes: usize,
    pub last_tx_bounds: Option<[i32; 6]>,
    pub last_tx_blocks: usize,
    pub last_tx_restore_deltas: Vec<([i32; 3], u16)>,
    /// Bounding box of constructed architectural transactions (excludes initial terrain,
    /// `sculpt_terrain`, `erode_terrain`, `terrain_brush`, `scatter_forest`, `sky_island`, etc.)
    /// so `audit_craft` scopes onto built architecture rather than swallowing surrounding mountains.
    pub arch_edit_bounds: Option<[i32; 6]>,
    pub last_diff_summary: Option<TxDiffSummary>,
    pub last_diff_rev: u64,
    // Active transaction staging
    tx_active: bool,
    tx_label: String,
    tx_deltas: Vec<(i32, i32, i32, u16, u16)>,
    tx_be_deltas: Vec<BlockEntityDelta>,
    tx_biome_deltas: Vec<((i32, i32), usize, u8, u8)>,
    tx_de_before: Option<Vec<DisplayEntity>>,
    tx_ve_before: Option<Vec<VanillaEntity>>,
    tx_use_snapshots: bool,
    tx_before_chunks: HashMap<(i32, i32), Option<ChunkCol>>,
    tx_dirty: HashSet<(i32, i32)>,
    tx_bounds: Option<[i32; 6]>,
    tx_all_bounds: Option<[i32; 6]>,
    tx_written: usize,
    tx_changed: usize,
    tx_removed: usize,
    tx_mat_deltas: HashMap<u16, i64>,
}

impl World {
    pub fn new(assets_dir: &Path) -> Self {
        Self::new_with_palette(Palette::load(assets_dir))
    }

    pub fn new_with_auto_mc_jar(assets_dir: &Path, allow_auto_mc_jar: bool) -> Self {
        Self::new_with_palette(Palette::load_with_auto_mc_jar(
            assets_dir,
            allow_auto_mc_jar,
        ))
    }

    fn new_with_palette(palette: Palette) -> Self {
        let mut w = Self {
            uid: NEXT_WORLD_UID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            name: "Ouranix_Realm".to_string(),
            mc_version: crate::mc_version::McVersion::V1_21_11,
            mod_loader: "vanilla".to_string(),
            revision: 1,
            min_y_limit: -64,
            max_y_limit: 1023,
            spawn: [0, 72, 64],
            chunks: HashMap::new(),
            palette,
            biome_palette: Vec::new(),
            biome_to_id: HashMap::new(),
            templates: HashMap::new(),
            region_locks: HashMap::new(),
            block_entities: HashMap::new(),
            embedded_custom_heads: std::collections::BTreeMap::new(),
            display_entities: Vec::new(),
            vanilla_entities: Vec::new(),
            annotations: Vec::new(),
            parts: BTreeMap::new(),
            imported_from_external_schematic: false,
            variants: Vec::new(),
            active_variant_id: None,
            intent_ledger: None,
            refspec: None,
            audit_waiver: None,
            pending_audit_appeal: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            max_undo_depth: MAX_UNDO_HISTORY,
            max_undo_bytes: MAX_UNDO_BYTES,
            last_tx_bounds: None,
            last_tx_blocks: 0,
            last_tx_restore_deltas: Vec::new(),
            arch_edit_bounds: None,
            last_diff_summary: None,
            last_diff_rev: 0,
            tx_active: false,
            tx_label: String::new(),
            tx_deltas: Vec::new(),
            tx_be_deltas: Vec::new(),
            tx_biome_deltas: Vec::new(),
            tx_de_before: None,
            tx_ve_before: None,
            tx_use_snapshots: false,
            tx_before_chunks: HashMap::new(),
            tx_dirty: HashSet::new(),
            tx_bounds: None,
            tx_all_bounds: None,
            tx_written: 0,
            tx_changed: 0,
            tx_removed: 0,
            tx_mat_deltas: HashMap::new(),
        };
        // Pre-register canonical MC 1.21.11 biomes (ID 0 is ALWAYS minecraft:plains!)
        for b in [
            "minecraft:plains",
            "minecraft:meadow",
            "minecraft:cherry_grove",
            "minecraft:snowy_peaks",
            "minecraft:jagged_peaks",
            "minecraft:river",
            "minecraft:ocean",
            "minecraft:warm_ocean",
            "minecraft:taiga",
            "minecraft:forest",
            "minecraft:birch_forest",
            "minecraft:basalt_deltas",
            "minecraft:desert",
            "minecraft:badlands",
            "minecraft:swamp",
            "minecraft:grove",
            "minecraft:windswept_hills",
            "minecraft:stony_peaks",
        ] {
            w.get_or_insert_biome(b);
        }
        w
    }

    /// Lightweight empty scratch World reusing this World's palette & version (zero disk I/O),
    /// used for watertight rotated wing compilation in `macro_massing`.
    pub fn new_scratch_from(&self) -> Self {
        Self {
            uid: NEXT_WORLD_UID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            name: format!("{}_scratch", self.name),
            mc_version: self.mc_version,
            mod_loader: self.mod_loader.clone(),
            revision: 1,
            min_y_limit: self.min_y_limit,
            max_y_limit: self.max_y_limit,
            spawn: self.spawn,
            chunks: HashMap::new(),
            palette: self.palette.clone(),
            biome_palette: self.biome_palette.clone(),
            biome_to_id: self.biome_to_id.clone(),
            templates: HashMap::new(),
            region_locks: HashMap::new(),
            block_entities: HashMap::new(),
            embedded_custom_heads: std::collections::BTreeMap::new(),
            display_entities: Vec::new(),
            vanilla_entities: Vec::new(),
            annotations: Vec::new(),
            parts: BTreeMap::new(),
            imported_from_external_schematic: false,
            variants: Vec::new(),
            active_variant_id: None,
            intent_ledger: None,
            refspec: None,
            audit_waiver: None,
            pending_audit_appeal: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            max_undo_depth: self.max_undo_depth,
            max_undo_bytes: self.max_undo_bytes,
            last_tx_bounds: None,
            last_tx_blocks: 0,
            last_tx_restore_deltas: Vec::new(),
            arch_edit_bounds: None,
            last_diff_summary: None,
            last_diff_rev: 0,
            tx_active: false,
            tx_label: String::new(),
            tx_deltas: Vec::new(),
            tx_be_deltas: Vec::new(),
            tx_biome_deltas: Vec::new(),
            tx_de_before: None,
            tx_ve_before: None,
            tx_use_snapshots: false,
            tx_before_chunks: HashMap::new(),
            tx_dirty: HashSet::new(),
            tx_bounds: None,
            tx_all_bounds: None,
            tx_written: 0,
            tx_changed: 0,
            tx_removed: 0,
            tx_mat_deltas: HashMap::new(),
        }
    }

    /// Non-destructive snapshot clone of this World for offline Render Studio (4K posters, 60fps orbit & build-growth timelapse).
    /// Shares the texture atlas via O(1) `Arc::clone` so live editing is never blocked!
    pub fn clone_for_studio(&self, include_history: bool) -> Self {
        Self {
            uid: NEXT_WORLD_UID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            name: self.name.clone(),
            mc_version: self.mc_version,
            mod_loader: self.mod_loader.clone(),
            revision: self.revision,
            min_y_limit: self.min_y_limit,
            max_y_limit: self.max_y_limit,
            spawn: self.spawn,
            chunks: self.chunks.clone(),
            palette: self.palette.clone(),
            biome_palette: self.biome_palette.clone(),
            biome_to_id: self.biome_to_id.clone(),
            templates: HashMap::new(),
            region_locks: HashMap::new(),
            block_entities: self.block_entities.clone(),
            embedded_custom_heads: self.embedded_custom_heads.clone(),
            display_entities: self.display_entities.clone(),
            vanilla_entities: self.vanilla_entities.clone(),
            annotations: Vec::new(),
            parts: self.parts.clone(),
            imported_from_external_schematic: self.imported_from_external_schematic,
            variants: Vec::new(),
            active_variant_id: None,
            intent_ledger: self.intent_ledger.clone(),
            refspec: self.refspec.clone(),
            audit_waiver: self.audit_waiver.clone(),
            pending_audit_appeal: self.pending_audit_appeal.clone(),
            undo_stack: if include_history {
                self.undo_stack.clone()
            } else {
                Vec::new()
            },
            redo_stack: Vec::new(),
            max_undo_depth: self.max_undo_depth,
            max_undo_bytes: self.max_undo_bytes,
            last_tx_bounds: self.last_tx_bounds,
            last_tx_blocks: self.last_tx_blocks,
            last_tx_restore_deltas: Vec::new(),
            arch_edit_bounds: self.arch_edit_bounds,
            last_diff_summary: self.last_diff_summary.clone(),
            last_diff_rev: self.last_diff_rev,
            tx_active: false,
            tx_label: String::new(),
            tx_deltas: Vec::new(),
            tx_be_deltas: Vec::new(),
            tx_biome_deltas: Vec::new(),
            tx_de_before: None,
            tx_ve_before: None,
            tx_use_snapshots: false,
            tx_before_chunks: HashMap::new(),
            tx_dirty: HashSet::new(),
            tx_bounds: None,
            tx_all_bounds: None,
            tx_written: 0,
            tx_changed: 0,
            tx_removed: 0,
            tx_mat_deltas: HashMap::new(),
        }
    }

    /// Lightweight empty World sharing this world's active Palette (including all imported Mod JARs,
    /// custom 3D `BakedBlockModel` definitions, and HD Resource Pack atlas via O(1) `Arc::clone`).
    pub fn empty_with_palette(&self) -> Self {
        Self {
            uid: NEXT_WORLD_UID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            name: format!("{}_preview", self.name),
            mc_version: self.mc_version,
            mod_loader: self.mod_loader.clone(),
            revision: 1,
            min_y_limit: self.min_y_limit,
            max_y_limit: self.max_y_limit,
            spawn: [0, 0, 0],
            chunks: HashMap::new(),
            palette: self.palette.clone(),
            biome_palette: self.biome_palette.clone(),
            biome_to_id: self.biome_to_id.clone(),
            templates: HashMap::new(),
            region_locks: HashMap::new(),
            block_entities: HashMap::new(),
            embedded_custom_heads: std::collections::BTreeMap::new(),
            display_entities: Vec::new(),
            vanilla_entities: Vec::new(),
            annotations: Vec::new(),
            parts: BTreeMap::new(),
            imported_from_external_schematic: false,
            variants: Vec::new(),
            active_variant_id: None,
            intent_ledger: None,
            refspec: None,
            audit_waiver: None,
            pending_audit_appeal: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            max_undo_depth: self.max_undo_depth,
            max_undo_bytes: self.max_undo_bytes,
            last_tx_bounds: None,
            last_tx_blocks: 0,
            last_tx_restore_deltas: Vec::new(),
            arch_edit_bounds: None,
            last_diff_summary: None,
            last_diff_rev: 0,
            tx_active: false,
            tx_label: String::new(),
            tx_deltas: Vec::new(),
            tx_be_deltas: Vec::new(),
            tx_biome_deltas: Vec::new(),
            tx_de_before: None,
            tx_ve_before: None,
            tx_use_snapshots: false,
            tx_before_chunks: HashMap::new(),
            tx_dirty: HashSet::new(),
            tx_bounds: None,
            tx_all_bounds: None,
            tx_written: 0,
            tx_changed: 0,
            tx_removed: 0,
            tx_mat_deltas: HashMap::new(),
        }
    }

    pub fn get_or_insert_biome(&mut self, raw: &str) -> u8 {
        let trimmed = raw.trim().to_lowercase();
        let norm = if trimmed.is_empty() {
            "minecraft:plains".to_string()
        } else if trimmed.contains(':') {
            trimmed
        } else {
            format!("minecraft:{}", trimmed)
        };
        if let Some(&id) = self.biome_to_id.get(&norm) {
            return id;
        }
        if self.biome_palette.len() >= 255 {
            return 0;
        }
        let id = self.biome_palette.len() as u8;
        self.biome_palette.push(norm.clone());
        self.biome_to_id.insert(norm, id);
        id
    }

    #[inline]
    pub fn biome_name(&self, id: u8) -> &str {
        self.biome_palette
            .get(id as usize)
            .map(|s| s.as_str())
            .unwrap_or("minecraft:plains")
    }

    #[inline]
    pub fn set_biome(&mut self, x: i32, z: i32, biome_id: u8) {
        let cx = x.div_euclid(16);
        let cz = z.div_euclid(16);
        let lx = x.rem_euclid(16) as usize;
        let lz = z.rem_euclid(16) as usize;
        if let Some(col) = self.chunks.get_mut(&(cx, cz)) {
            let idx = ((lz >> 2) << 2) | (lx >> 2);
            let old = col.biomes[idx];
            if old != biome_id {
                col.biomes[idx] = biome_id;
                if self.tx_active {
                    self.tx_biome_deltas.push(((cx, cz), idx, old, biome_id));
                    self.tx_dirty.insert((cx, cz));
                } else {
                    self.revision = self.revision.wrapping_add(1);
                }
            }
        }
    }

    pub fn check_region_conflict(
        &self,
        caller_agent: Option<&str>,
        min_x: i32,
        max_x: i32,
        min_z: i32,
        max_z: i32,
    ) -> Option<String> {
        let (xa, xb) = (min_x.min(max_x), min_x.max(max_x));
        let (za, zb) = (min_z.min(max_z), min_z.max(max_z));
        for lock in self.region_locks.values() {
            if let Some(a) = caller_agent {
                if !a.is_empty() && a == lock.agent_id {
                    continue;
                }
            } else {
                // Unspecified agent is treated as coordinator/user override unless explicitly multi-agent
                continue;
            }
            let overlap =
                xa <= lock.max_x && xb >= lock.min_x && za <= lock.max_z && zb >= lock.min_z;
            if overlap {
                return Some(format!(
                    "Region conflict with lock '{}' owned by agent '{}' ([{}..{}, {}..{}])",
                    lock.label, lock.agent_id, lock.min_x, lock.max_x, lock.min_z, lock.max_z
                ));
            }
        }
        None
    }

    pub fn reset(&mut self, name: String, min_y: i32, max_y: i32) -> Vec<(i32, i32)> {
        let old_keys: Vec<(i32, i32)> = self.chunks.keys().copied().collect();
        self.name = name;
        self.min_y_limit = (min_y.div_euclid(16)) * 16;
        let span = ((max_y - self.min_y_limit + 1).max(384) + 15) / 16 * 16;
        self.max_y_limit = self.min_y_limit + span - 1;
        self.spawn = [0, 72, 64];
        self.chunks.clear();
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.region_locks.clear();
        self.block_entities.clear();
        self.embedded_custom_heads.clear();
        self.display_entities.clear();
        self.vanilla_entities.clear();
        self.annotations.clear();
        self.parts.clear();
        self.imported_from_external_schematic = false;
        self.variants.clear();
        self.active_variant_id = None;
        self.intent_ledger = None;
        self.refspec = None;
        self.last_tx_bounds = None;
        self.last_tx_blocks = 0;
        self.arch_edit_bounds = None;
        self.last_diff_summary = None;
        self.last_diff_rev = 0;
        self.revision = self.revision.wrapping_add(1);
        old_keys
    }

    /// Configure the per-world Undo history depth cap (1..=256) and immediately trim excess entries.
    pub fn set_max_undo_depth(&mut self, depth: usize) {
        self.max_undo_depth = depth.clamp(1, 256);
        self.enforce_undo_budget();
    }

    /// Reclaim heavy in-memory voxel/history buffers after an atomic LRU disk offload snapshot.
    pub fn release_chunks_for_eviction(&mut self) {
        self.chunks.clear();
        self.chunks.shrink_to_fit();
        self.undo_stack.clear();
        self.undo_stack.shrink_to_fit();
        self.redo_stack.clear();
        self.redo_stack.shrink_to_fit();
        self.block_entities.clear();
        self.block_entities.shrink_to_fit();
        self.display_entities.clear();
        self.display_entities.shrink_to_fit();
        self.vanilla_entities.clear();
        self.vanilla_entities.shrink_to_fit();
        self.tx_deltas.clear();
        self.tx_before_chunks.clear();
        self.tx_mat_deltas.clear();
    }

    pub fn last_diff_summary(&self) -> Option<&TxDiffSummary> {
        self.last_diff_summary.as_ref()
    }

    pub fn restore_last_diff_summary(&mut self, summary: Option<TxDiffSummary>, rev: u64) {
        self.last_diff_summary = summary;
        self.last_diff_rev = rev;
    }

    /// Return `last_diff_summary` ONLY if this world advanced past `prev_rev` and the diff belongs
    /// to the current `self.revision` (prevents read-only/export/no-op ops from echoing stale diffs!).
    pub fn diff_summary_for_rev(&self, prev_rev: u64) -> Option<TxDiffSummary> {
        if self.revision != prev_rev && self.last_diff_rev == self.revision {
            self.last_diff_summary.clone()
        } else {
            None
        }
    }

    pub fn has_active_tx(&self) -> bool {
        self.tx_active
    }

    /// Roll back an uncommitted active transaction (e.g. after a recovered panic), restoring
    /// blocks, biomes, block entities, and display entities without touching `undo_stack`.
    pub fn rollback_active_tx(&mut self) -> HashSet<(i32, i32)> {
        if !self.tx_active {
            return HashSet::new();
        }
        self.tx_active = false;
        let mut dirty = std::mem::take(&mut self.tx_dirty);
        if self.tx_use_snapshots {
            let before = std::mem::take(&mut self.tx_before_chunks);
            for (ck, col_opt) in before {
                match col_opt {
                    Some(col) => {
                        self.chunks.insert(ck, col);
                    }
                    None => {
                        self.chunks.remove(&ck);
                    }
                }
                dirty.insert(ck);
            }
        } else {
            let deltas = std::mem::take(&mut self.tx_deltas);
            for &(x, y, z, old, _) in deltas.iter().rev() {
                self.set_id_raw_no_tx(x, y, z, old);
                dirty.insert((x.div_euclid(16), z.div_euclid(16)));
            }
        }
        let biome_deltas = std::mem::take(&mut self.tx_biome_deltas);
        for &(ck, idx, old_b, _) in biome_deltas.iter().rev() {
            if let Some(col) = self.chunks.get_mut(&ck)
                && idx < 16
            {
                col.biomes[idx] = old_b;
                dirty.insert(ck);
            }
        }
        let be_deltas = std::mem::take(&mut self.tx_be_deltas);
        for (pos, old_be, _) in be_deltas.iter().rev() {
            match old_be {
                Some(d) => {
                    self.block_entities.insert(*pos, d.clone());
                }
                None => {
                    self.block_entities.remove(pos);
                }
            }
        }
        if let Some(before_de) = self.tx_de_before.take() {
            self.display_entities = before_de;
        }
        if let Some(before_ve) = self.tx_ve_before.take() {
            self.vanilla_entities = before_ve;
        }
        self.tx_label.clear();
        self.tx_use_snapshots = false;
        self.tx_bounds = None;
        self.tx_all_bounds = None;
        self.tx_written = 0;
        self.tx_changed = 0;
        self.tx_removed = 0;
        self.tx_mat_deltas.clear();
        self.revision = self.revision.wrapping_add(1);
        self.expand_dirty(dirty)
    }

    pub fn begin_tx(&mut self, label: &str, expect_massive: bool) {
        if self.tx_active {
            let _ = self.rollback_active_tx();
        }
        self.tx_active = true;
        self.tx_label = label.to_string();
        self.tx_deltas.clear();
        self.tx_be_deltas.clear();
        self.tx_biome_deltas.clear();
        self.tx_de_before = None;
        self.tx_ve_before = None;
        self.tx_use_snapshots = expect_massive;
        self.tx_before_chunks.clear();
        self.tx_dirty.clear();
        self.tx_bounds = None;
        self.tx_all_bounds = None;
        self.tx_written = 0;
        self.tx_changed = 0;
        self.tx_removed = 0;
        self.tx_mat_deltas.clear();
    }

    /// Losslessly promote an active delta transaction to chunk snapshots by reconstructing
    /// the exact pre-transaction chunk states from `tx_deltas` in reverse before clearing deltas.
    fn escalate_tx_to_snapshots(&mut self) {
        for &ck in &self.tx_dirty {
            self.tx_before_chunks
                .entry(ck)
                .or_insert_with(|| self.chunks.get(&ck).cloned());
        }
        for &(x, y, z, old, _) in self.tx_deltas.iter().rev() {
            let cx = x.div_euclid(16);
            let cz = z.div_euclid(16);
            let lx = x.rem_euclid(16) as usize;
            let lz = z.rem_euclid(16) as usize;
            let entry = self.tx_before_chunks.entry((cx, cz)).or_insert(None);
            if old == 0 {
                if let Some(col) = entry.as_mut() {
                    col.set(lx, y, lz, 0);
                    if col.non_air == 0 {
                        *entry = None;
                    }
                }
            } else {
                let col = entry.get_or_insert_with(ChunkCol::new);
                col.set(lx, y, lz, old);
            }
        }
        self.tx_deltas.clear();
        self.tx_use_snapshots = true;
    }

    /// Transaction-aware helper for inserting/updating a block entity so Undo/Redo restores it losslessly.
    pub fn set_block_entity(&mut self, x: i32, y: i32, z: i32, data: BlockEntityData) {
        let old = self.block_entities.insert((x, y, z), data.clone());
        if self.tx_active {
            self.tx_be_deltas.push(((x, y, z), old, Some(data)));
        } else {
            self.revision = self.revision.wrapping_add(1);
        }
    }

    /// Transaction-aware helper for removing a block entity so Undo/Redo restores it losslessly.
    pub fn remove_block_entity(&mut self, x: i32, y: i32, z: i32) {
        if let Some(old) = self.block_entities.remove(&(x, y, z)) {
            if self.tx_active {
                self.tx_be_deltas.push(((x, y, z), Some(old), None));
            } else {
                self.revision = self.revision.wrapping_add(1);
            }
        }
    }

    /// Transaction-aware Display Entity in-place update so scale/rotation/block edits undo cleanly!
    pub fn replace_display_entity_at(&mut self, idx: usize, de: DisplayEntity) {
        if idx < self.display_entities.len() {
            self.tx_touch_display_entities();
            self.display_entities[idx] = de;
            if !self.tx_active {
                self.revision = self.revision.wrapping_add(1);
            }
        }
    }

    /// Lazily snapshot `display_entities` before the first Display Entity mutation inside an active transaction.
    #[inline]
    fn tx_touch_display_entities(&mut self) {
        if self.tx_active && self.tx_de_before.is_none() {
            self.tx_de_before = Some(self.display_entities.clone());
        }
    }

    /// Transaction-aware Display Entity push so Undo/Redo removes/restores it atomically.
    pub fn push_display_entity(&mut self, de: DisplayEntity) {
        self.tx_touch_display_entities();
        self.display_entities.push(de);
        if !self.tx_active {
            self.revision = self.revision.wrapping_add(1);
        }
    }

    /// Transaction-aware Display Entity filter-retain; returns how many entities were removed.
    pub fn retain_display_entities<F: FnMut(&DisplayEntity) -> bool>(&mut self, f: F) -> usize {
        self.tx_touch_display_entities();
        let before = self.display_entities.len();
        self.display_entities.retain(f);
        let removed = before.saturating_sub(self.display_entities.len());
        if removed > 0 && !self.tx_active {
            self.revision = self.revision.wrapping_add(1);
        }
        removed
    }

    /// Transaction-aware clear of all Display Entities; returns how many entities were removed.
    pub fn clear_display_entities(&mut self) -> usize {
        self.tx_touch_display_entities();
        let removed = self.display_entities.len();
        self.display_entities.clear();
        if removed > 0 && !self.tx_active {
            self.revision = self.revision.wrapping_add(1);
        }
        removed
    }

    /// Lazily snapshot `vanilla_entities` before the first Vanilla Entity mutation inside an active transaction.
    #[inline]
    fn tx_touch_vanilla_entities(&mut self) {
        if self.tx_active && self.tx_ve_before.is_none() {
            self.tx_ve_before = Some(self.vanilla_entities.clone());
        }
    }

    /// Transaction-aware Vanilla decorative entity push so Undo/Redo removes/restores it atomically.
    pub fn push_vanilla_entity(&mut self, ve: VanillaEntity) {
        self.tx_touch_vanilla_entities();
        self.vanilla_entities.push(ve);
        if !self.tx_active {
            self.revision = self.revision.wrapping_add(1);
        }
    }

    /// Transaction-aware Vanilla decorative entity filter-retain; returns how many entities were removed.
    pub fn retain_vanilla_entities<F: FnMut(&VanillaEntity) -> bool>(&mut self, f: F) -> usize {
        self.tx_touch_vanilla_entities();
        let before = self.vanilla_entities.len();
        self.vanilla_entities.retain(f);
        let removed = before.saturating_sub(self.vanilla_entities.len());
        if removed > 0 && !self.tx_active {
            self.revision = self.revision.wrapping_add(1);
        }
        removed
    }

    /// Transaction-aware clear of all Vanilla decorative entities; returns how many entities were removed.
    pub fn clear_vanilla_entities(&mut self) -> usize {
        self.tx_touch_vanilla_entities();
        let removed = self.vanilla_entities.len();
        self.vanilla_entities.clear();
        if removed > 0 && !self.tx_active {
            self.revision = self.revision.wrapping_add(1);
        }
        removed
    }

    fn enforce_undo_budget(&mut self) {
        let cap = self.max_undo_depth.max(1);
        while self.undo_stack.len() > cap {
            self.undo_stack.remove(0);
        }
        let byte_cap = self.max_undo_bytes.max(1);
        loop {
            let total: usize = self.undo_stack.iter().map(|r| r.byte_size()).sum::<usize>()
                + self.redo_stack.iter().map(|r| r.byte_size()).sum::<usize>();
            if total <= byte_cap {
                break;
            }
            if !self.redo_stack.is_empty() {
                self.redo_stack.remove(0);
            } else if self.undo_stack.len() > 1 {
                // Evict older entries first, NEVER evicting the single most-recent committed edit
                // so a giant single edit can never push itself out of undo history!
                self.undo_stack.remove(0);
            } else {
                break;
            }
        }
    }

    /// Returns true for terrain/forest/cleanup transactions whose bounding box should NOT
    /// expand `arch_edit_bounds` onto surrounding mountains or wilderness.
    fn is_non_arch_tx_label(label: &str) -> bool {
        let l = label.trim().to_ascii_lowercase();
        l.is_empty()
            || l.starts_with("sculpt_terrain")
            || l.starts_with("erode_terrain")
            || l.starts_with("terrain_brush")
            || l.starts_with("scatter_forest")
            || l.starts_with("sky_island")
            || l.starts_with("set_biome")
            || l.starts_with("init_ground")
            || l.starts_with("default_terrain")
            || l.starts_with("new_world")
            || l.starts_with("sculpt_stream")
            || l.starts_with("tcp:sculpt_stream")
            || l.starts_with("soften_edges")
            || l.starts_with("tcp:soften_edges")
            || l.starts_with("resolve_world")
            || l.starts_with("auto_seal")
            || l.starts_with("audit_floating")
            || l.starts_with("replace_blocks")
            || l.starts_with("trees")
            || l.starts_with("build_tree")
            || l.starts_with("build_custom_tree")
            || l.starts_with("build_botanical_tree")
            || l.starts_with("build_terrain_grade")
            || l.starts_with("build_slope_grade")
            || l.starts_with("build_seam_blend")
            || l.starts_with("build_blend_seams")
            || l.starts_with("build_garden_rock")
            || l.starts_with("build_waterfall")
            || l.starts_with("build_garden_path")
            || l.starts_with("partial_undo")
    }

    pub fn commit_tx(&mut self) -> HashSet<(i32, i32)> {
        if !self.tx_active {
            return HashSet::new();
        }
        self.tx_active = false;
        let dirty = std::mem::take(&mut self.tx_dirty);
        let be_deltas = std::mem::take(&mut self.tx_be_deltas);
        let biome_deltas = std::mem::take(&mut self.tx_biome_deltas);
        let de_snapshot = self.tx_de_before.take().and_then(|before| {
            // Only store snapshot if display_entities actually changed (or len/ids differ)
            let changed = before.len() != self.display_entities.len()
                || before
                    .iter()
                    .zip(self.display_entities.iter())
                    .any(|(a, b)| {
                        a.id != b.id
                            || a.pos != b.pos
                            || a.scale != b.scale
                            || a.yaw != b.yaw
                            || a.pitch != b.pitch
                            || a.roll != b.roll
                            || a.translation != b.translation
                            || a.block_spec != b.block_spec
                            || a.item_id != b.item_id
                            || a.text != b.text
                            || a.text_color != b.text_color
                            || a.bold != b.bold
                            || a.background != b.background
                            || a.billboard != b.billboard
                            || a.bright != b.bright
                            || a.tag != b.tag
                    });
            if changed {
                Some((before, self.display_entities.clone()))
            } else {
                None
            }
        });
        let ve_snapshot = self.tx_ve_before.take().and_then(|before| {
            if before != self.vanilla_entities {
                Some((before, self.vanilla_entities.clone()))
            } else {
                None
            }
        });
        let tx_label_copy = self.tx_label.clone();
        // Capture bounded first-seen pre-edit voxel deltas for exact single-part rollback
        self.last_tx_restore_deltas.clear();
        if !self.tx_use_snapshots && !self.tx_deltas.is_empty() && self.tx_deltas.len() <= 64_000 {
            let mut seen = HashSet::with_capacity(self.tx_deltas.len().min(4096));
            for &(x, y, z, old_id, _) in &self.tx_deltas {
                if seen.insert((x, y, z)) {
                    self.last_tx_restore_deltas.push(([x, y, z], old_id));
                }
            }
        }
        if !dirty.is_empty()
            || !be_deltas.is_empty()
            || !biome_deltas.is_empty()
            || de_snapshot.is_some()
            || ve_snapshot.is_some()
        {
            if self.tx_use_snapshots {
                let mut after = HashMap::with_capacity(dirty.len());
                for &ck in &dirty {
                    after.insert(ck, self.chunks.get(&ck).cloned());
                }
                let before = std::mem::take(&mut self.tx_before_chunks);
                let before_z = compress_chunk_map(&before);
                let after_z = compress_chunk_map(&after);
                self.undo_stack.push(TxRecord::CompressedSnapshots {
                    label: std::mem::take(&mut self.tx_label),
                    before_z,
                    after_z,
                    be_deltas,
                    biome_deltas,
                    de_snapshot,
                    ve_snapshot,
                });
            } else if !self.tx_deltas.is_empty()
                || !be_deltas.is_empty()
                || !biome_deltas.is_empty()
                || de_snapshot.is_some()
                || ve_snapshot.is_some()
            {
                self.undo_stack.push(TxRecord::BlockDeltas {
                    label: std::mem::take(&mut self.tx_label),
                    deltas: std::mem::take(&mut self.tx_deltas),
                    be_deltas,
                    biome_deltas,
                    de_snapshot,
                    ve_snapshot,
                });
            }
            self.redo_stack.clear();
            self.enforce_undo_budget();
            self.revision = self.revision.wrapping_add(1);
        }
        // Build compact AI diff_summary (merging base material names, top 12 by |delta|)
        let raw_mat = std::mem::take(&mut self.tx_mat_deltas);
        let mut merged_mat: HashMap<String, i64> = HashMap::new();
        for (bid, delta) in raw_mat {
            if delta == 0 || bid == 0 {
                continue;
            }
            let bn = self.palette.vis(bid).base_name.clone();
            *merged_mat.entry(bn).or_insert(0) += delta;
        }
        let mut mat_vec: Vec<(String, i64)> =
            merged_mat.into_iter().filter(|&(_, d)| d != 0).collect();
        mat_vec.sort_by(|a, b| b.1.abs().cmp(&a.1.abs()).then_with(|| a.0.cmp(&b.0)));
        mat_vec.truncate(12);

        let all_bounds = self.tx_all_bounds.take();
        let placed_bounds = self.tx_bounds.take();
        if let Some(pb) = placed_bounds
            && !Self::is_non_arch_tx_label(&tx_label_copy)
        {
            self.arch_edit_bounds = Some(match self.arch_edit_bounds {
                Some(cur) => [
                    cur[0].min(pb[0]),
                    cur[1].min(pb[1]),
                    cur[2].min(pb[2]),
                    cur[3].max(pb[3]),
                    cur[4].max(pb[4]),
                    cur[5].max(pb[5]),
                ],
                None => pb,
            });
        }
        self.last_diff_summary = if self.tx_changed > 0 || !dirty.is_empty() {
            self.last_diff_rev = self.revision;
            Some(TxDiffSummary {
                label: tx_label_copy,
                changed_voxels: self.tx_changed,
                placed_voxels: self.tx_written,
                removed_voxels: self.tx_removed,
                bbox: all_bounds.or(placed_bounds),
                material_deltas: mat_vec,
            })
        } else {
            None
        };
        self.last_tx_bounds = placed_bounds;
        self.last_tx_blocks = self.tx_written;
        self.tx_written = 0;
        self.tx_changed = 0;
        self.tx_removed = 0;
        self.expand_dirty(dirty)
    }

    #[inline]
    pub fn get_id(&self, x: i32, y: i32, z: i32) -> u16 {
        if y < self.min_y_limit || y > self.max_y_limit {
            return 0;
        }
        let cx = x.div_euclid(16);
        let cz = z.div_euclid(16);
        match self.chunks.get(&(cx, cz)) {
            Some(col) => col.get(x.rem_euclid(16) as usize, y, z.rem_euclid(16) as usize),
            None => 0,
        }
    }

    #[inline]
    pub fn set_id(&mut self, x: i32, y: i32, z: i32, val: u16) {
        if y < self.min_y_limit || y > self.max_y_limit {
            return;
        }
        let cx = x.div_euclid(16);
        let cz = z.div_euclid(16);
        let lx = x.rem_euclid(16) as usize;
        let lz = z.rem_euclid(16) as usize;

        if self.tx_active && !self.tx_use_snapshots && self.tx_deltas.len() >= MAX_BLOCK_DELTAS {
            self.escalate_tx_to_snapshots();
        }
        if self.tx_active && self.tx_use_snapshots {
            self.tx_before_chunks
                .entry((cx, cz))
                .or_insert_with(|| self.chunks.get(&(cx, cz)).cloned());
        }

        let old = if val == 0 {
            if !self.block_entities.is_empty()
                && let Some(old_be) = self.block_entities.remove(&(x, y, z))
                && self.tx_active
            {
                self.tx_be_deltas.push(((x, y, z), Some(old_be), None));
            }
            if let Some(col) = self.chunks.get_mut(&(cx, cz)) {
                let o = col.set(lx, y, lz, 0);
                if col.non_air == 0 {
                    self.chunks.remove(&(cx, cz));
                }
                o
            } else {
                0
            }
        } else {
            let col = self.chunks.entry((cx, cz)).or_default();
            col.set(lx, y, lz, val)
        };

        if old != val {
            if self.tx_active {
                self.tx_dirty.insert((cx, cz));
                self.tx_changed += 1;
                if old != 0 {
                    *self.tx_mat_deltas.entry(old).or_insert(0) -= 1;
                }
                if val != 0 {
                    *self.tx_mat_deltas.entry(val).or_insert(0) += 1;
                } else {
                    self.tx_removed += 1;
                }
                self.tx_all_bounds = Some(match self.tx_all_bounds {
                    Some([x0, y0, z0, x1, y1, z1]) => [
                        x0.min(x),
                        y0.min(y),
                        z0.min(z),
                        x1.max(x),
                        y1.max(y),
                        z1.max(z),
                    ],
                    None => [x, y, z, x, y, z],
                });
                if val != 0 {
                    self.tx_written += 1;
                    self.tx_bounds = Some(match self.tx_bounds {
                        Some([x0, y0, z0, x1, y1, z1]) => [
                            x0.min(x),
                            y0.min(y),
                            z0.min(z),
                            x1.max(x),
                            y1.max(y),
                            z1.max(z),
                        ],
                        None => [x, y, z, x, y, z],
                    });
                }
                if !self.tx_use_snapshots {
                    self.tx_deltas.push((x, y, z, old, val));
                }
            } else {
                self.revision = self.revision.wrapping_add(1);
            }
        }
    }

    pub fn set_id_if_air(&mut self, x: i32, y: i32, z: i32, val: u16) {
        if self.get_id(x, y, z) == 0 {
            self.set_id(x, y, z, val);
        }
    }

    pub fn surface_y(&self, x: i32, z: i32, max_y: Option<i32>) -> i32 {
        let cx = x.div_euclid(16);
        let cz = z.div_euclid(16);
        let hi = max_y.unwrap_or(self.max_y_limit);
        if let Some(col) = self.chunks.get(&(cx, cz))
            && let Some(ty) =
                col.top_solid_y(x.rem_euclid(16) as usize, z.rem_euclid(16) as usize, hi)
        {
            return ty;
        }
        0
    }

    pub fn ground_down(&mut self, x: i32, y_start: i32, z: i32, bid: u16, max_drop: i32) {
        let water_id = self.palette.get_or_insert("water");
        let y_min = (y_start - max_drop).max(self.min_y_limit);
        for py in (y_min..y_start).rev() {
            let cur = self.get_id(x, py, z);
            if cur != 0 && cur != water_id {
                break;
            }
            self.set_id(x, py, z, bid);
        }
    }
}

#[cfg(test)]
mod tests;
