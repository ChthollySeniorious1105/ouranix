use crate::palette::Palette;
use flate2::Compression;
use flate2::write::ZlibEncoder;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::path::Path;

pub const SECTION_LEN: usize = 4096; // 16 * 16 * 16

/// Result tuple `(matched_label, reverted_voxel_count, expanded_dirty_chunks)` for scoped partial undo.
pub type ScopedUndoResult = (String, usize, HashSet<(i32, i32)>);

#[inline]
pub fn sec_idx(lx: usize, ly: usize, lz: usize) -> usize {
    (ly << 8) | (lz << 4) | lx
}

#[derive(Clone)]
pub struct Section16 {
    pub blocks: Box<[u16; SECTION_LEN]>,
    pub non_air: u16,
}

impl Section16 {
    pub fn new_empty() -> Self {
        Self {
            blocks: vec![0u16; SECTION_LEN]
                .into_boxed_slice()
                .try_into()
                .unwrap_or_else(|_| Box::new([0u16; SECTION_LEN])),
            non_air: 0,
        }
    }

    #[inline]
    pub fn get(&self, lx: usize, ly: usize, lz: usize) -> u16 {
        self.blocks[sec_idx(lx, ly, lz)]
    }

    #[inline]
    pub fn set(&mut self, lx: usize, ly: usize, lz: usize, val: u16) -> u16 {
        let i = sec_idx(lx, ly, lz);
        let old = self.blocks[i];
        if old == val {
            return old;
        }
        if old == 0 && val != 0 {
            self.non_air += 1;
        } else if old != 0 && val == 0 {
            self.non_air -= 1;
        }
        self.blocks[i] = val;
        old
    }
}

#[derive(Clone)]
pub struct ChunkCol {
    pub sections: BTreeMap<i32, Section16>,
    pub non_air: usize,
    /// Exact MC 1.18+ 4x4 biome grid per 16x16 chunk (index = (lz/4)*4 + (lx/4))
    pub biomes: [u8; 16],
}

impl ChunkCol {
    pub fn new() -> Self {
        Self {
            sections: BTreeMap::new(),
            non_air: 0,
            biomes: [0u8; 16],
        }
    }

    #[inline]
    pub fn get(&self, lx: usize, y: i32, lz: usize) -> u16 {
        let sy = y.div_euclid(16);
        let ly = y.rem_euclid(16) as usize;
        match self.sections.get(&sy) {
            Some(sec) => sec.get(lx, ly, lz),
            None => 0,
        }
    }

    pub fn set(&mut self, lx: usize, y: i32, lz: usize, val: u16) -> u16 {
        let sy = y.div_euclid(16);
        let ly = y.rem_euclid(16) as usize;
        if val == 0 {
            if let Some(sec) = self.sections.get_mut(&sy) {
                let old = sec.set(lx, ly, lz, 0);
                if old != 0 {
                    self.non_air -= 1;
                    if sec.non_air == 0 {
                        self.sections.remove(&sy);
                    }
                }
                return old;
            }
            return 0;
        }
        let sec = self.sections.entry(sy).or_insert_with(Section16::new_empty);
        let old = sec.set(lx, ly, lz, val);
        if old == 0 && val != 0 {
            self.non_air += 1;
        }
        old
    }

    #[inline]
    pub fn set_biome_local(&mut self, lx: usize, lz: usize, biome_id: u8) {
        let idx = ((lz >> 2) << 2) | (lx >> 2);
        self.biomes[idx] = biome_id;
    }

    #[inline]
    pub fn get_biome_local(&self, lx: usize, lz: usize) -> u8 {
        self.biomes[((lz >> 2) << 2) | (lx >> 2)]
    }

    pub fn top_solid_y(&self, lx: usize, lz: usize, max_y: i32) -> Option<i32> {
        let max_sy = max_y.div_euclid(16);
        for (&sy, sec) in self.sections.range(..=max_sy).rev() {
            let y_hi = if sy == max_sy {
                max_y.rem_euclid(16) as usize
            } else {
                15
            };
            for ly in (0..=y_hi).rev() {
                if sec.get(lx, ly, lz) != 0 {
                    return Some(sy * 16 + ly as i32);
                }
            }
        }
        None
    }
}

impl Default for ChunkCol {
    fn default() -> Self {
        Self::new()
    }
}

/// Compact Zlib compression for chunk snapshots so Undo RAM stays 15x-40x leaner on 2048x2048 worlds!
fn compress_chunk_map(map: &HashMap<(i32, i32), Option<ChunkCol>>) -> Vec<u8> {
    let mut raw = Vec::with_capacity(map.len() * 256);
    raw.extend_from_slice(&(map.len() as u32).to_le_bytes());
    for (&(cx, cz), col_opt) in map {
        raw.extend_from_slice(&cx.to_le_bytes());
        raw.extend_from_slice(&cz.to_le_bytes());
        match col_opt {
            None => raw.push(0),
            Some(col) => {
                raw.push(1);
                raw.extend_from_slice(&col.biomes);
                raw.extend_from_slice(&(col.sections.len() as u32).to_le_bytes());
                for (&sy, sec) in &col.sections {
                    raw.extend_from_slice(&sy.to_le_bytes());
                    raw.extend_from_slice(&sec.non_air.to_le_bytes());
                    for &id in sec.blocks.iter() {
                        raw.extend_from_slice(&id.to_le_bytes());
                    }
                }
            }
        }
    }
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::fast());
    let _ = enc.write_all(&raw);
    enc.finish().unwrap_or(raw)
}

fn decompress_chunk_map(data: &[u8]) -> HashMap<(i32, i32), Option<ChunkCol>> {
    let raw = match crate::io_guard::read_zlib_bounded(
        data,
        crate::io_guard::MAX_DECOMPRESSED_WORLD_SNAP_BYTES,
        "undo_chunk_map",
    ) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[Ouranix UNDO ERROR] Failed to decompress undo chunk snapshot: {e}");
            return HashMap::new();
        }
    };
    if raw.len() < 4 {
        return HashMap::new();
    }
    let mut off = 0usize;
    let ru32 = |b: &[u8], o: &mut usize| -> u32 {
        let v = u32::from_le_bytes([b[*o], b[*o + 1], b[*o + 2], b[*o + 3]]);
        *o += 4;
        v
    };
    let count = ru32(&raw, &mut off) as usize;
    let mut out = HashMap::with_capacity(count);
    for _ in 0..count {
        if off + 9 > raw.len() {
            break;
        }
        let cx = ru32(&raw, &mut off) as i32;
        let cz = ru32(&raw, &mut off) as i32;
        let present = raw[off];
        off += 1;
        if present == 0 {
            out.insert((cx, cz), None);
        } else {
            if off + 20 > raw.len() {
                break;
            }
            let mut col = ChunkCol::new();
            col.biomes.copy_from_slice(&raw[off..off + 16]);
            off += 16;
            let nsec = ru32(&raw, &mut off) as usize;
            for _ in 0..nsec {
                if off + 6 + SECTION_LEN * 2 > raw.len() {
                    break;
                }
                let sy = ru32(&raw, &mut off) as i32;
                let na = u16::from_le_bytes([raw[off], raw[off + 1]]);
                off += 2;
                let mut sec = Section16::new_empty();
                sec.non_air = na;
                col.non_air += na as usize;
                for i in 0..SECTION_LEN {
                    sec.blocks[i] = u16::from_le_bytes([raw[off], raw[off + 1]]);
                    off += 2;
                }
                col.sections.insert(sy, sec);
            }
            out.insert((cx, cz), Some(col));
        }
    }
    out
}

pub type BlockEntityDelta = (
    (i32, i32, i32),
    Option<BlockEntityData>,
    Option<BlockEntityData>,
);

/// Atomic Undo/Redo Transaction with Zlib-compressed massive snapshots, block-entity, biome & Display Entity tracking!
#[derive(Clone)]
pub enum TxRecord {
    BlockDeltas {
        label: String,
        deltas: Vec<(i32, i32, i32, u16, u16)>,
        be_deltas: Vec<BlockEntityDelta>,
        biome_deltas: Vec<((i32, i32), usize, u8, u8)>,
        de_snapshot: Option<(Vec<DisplayEntity>, Vec<DisplayEntity>)>,
        ve_snapshot: Option<(Vec<VanillaEntity>, Vec<VanillaEntity>)>,
    },
    CompressedSnapshots {
        label: String,
        before_z: Vec<u8>,
        after_z: Vec<u8>,
        be_deltas: Vec<BlockEntityDelta>,
        biome_deltas: Vec<((i32, i32), usize, u8, u8)>,
        de_snapshot: Option<(Vec<DisplayEntity>, Vec<DisplayEntity>)>,
        ve_snapshot: Option<(Vec<VanillaEntity>, Vec<VanillaEntity>)>,
    },
}

impl TxRecord {
    pub fn label(&self) -> &str {
        match self {
            TxRecord::BlockDeltas { label, .. } => label.as_str(),
            TxRecord::CompressedSnapshots { label, .. } => label.as_str(),
        }
    }

    pub fn byte_size(&self) -> usize {
        match self {
            TxRecord::BlockDeltas {
                label,
                deltas,
                be_deltas,
                biome_deltas,
                de_snapshot,
                ve_snapshot,
            } => {
                let de_b = de_snapshot
                    .as_ref()
                    .map(|(a, b)| (a.len() + b.len()) * 256)
                    .unwrap_or(0);
                let ve_b = ve_snapshot
                    .as_ref()
                    .map(|(a, b)| (a.len() + b.len()) * 192)
                    .unwrap_or(0);
                label.len()
                    + deltas.len() * 20
                    + be_deltas.len() * 256
                    + biome_deltas.len() * 16
                    + de_b
                    + ve_b
            }
            TxRecord::CompressedSnapshots {
                label,
                before_z,
                after_z,
                be_deltas,
                biome_deltas,
                de_snapshot,
                ve_snapshot,
            } => {
                let de_b = de_snapshot
                    .as_ref()
                    .map(|(a, b)| (a.len() + b.len()) * 256)
                    .unwrap_or(0);
                let ve_b = ve_snapshot
                    .as_ref()
                    .map(|(a, b)| (a.len() + b.len()) * 192)
                    .unwrap_or(0);
                label.len()
                    + before_z.len()
                    + after_z.len()
                    + be_deltas.len() * 256
                    + biome_deltas.len() * 16
                    + de_b
                    + ve_b
            }
        }
    }
}

/// Reusable in-session voxel template (Copy / Paste / Rotate / Mirror / Ground-Snap!)
#[derive(Clone)]
pub struct VoxelTemplate {
    pub name: String,
    pub w: i32,
    pub h: i32,
    pub d: i32,
    pub voxels: Vec<(i32, i32, i32, u16)>,
}

/// Same-world multi-Agent collaborative Region Lock (visualized live as 3D prism in Ouranix Studio!)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionLock {
    pub id: String,
    pub agent_id: String,
    pub label: String,
    pub color: String,
    pub min_x: i32,
    pub max_x: i32,
    pub min_z: i32,
    pub max_z: i32,
    pub created_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BannerPattern {
    pub pattern: String,
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlotItem {
    pub slot: i8,
    pub id: String,
    pub count: i32,
}

/// Sub-part material assignment for Copycats+ multi-state blocks (`copycats:copycat_byte`,
/// `copycats:copycat_half_panel`, `copycats:copycat_board`, etc.).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CopycatSubMaterial {
    pub material: String,
    #[serde(default)]
    pub consumed_item: Option<String>,
}

/// Create / Copycats+ sub-voxel material BlockEntity payload (`create:copycat`,
/// `copycats:copycat`, `copycats:multistate_copycat`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CopycatData {
    #[serde(default)]
    pub be_id: String,
    #[serde(default)]
    pub material: Option<String>,
    #[serde(default)]
    pub consumed_item: Option<String>,
    #[serde(default)]
    pub material_data: std::collections::BTreeMap<String, CopycatSubMaterial>,
}

/// Lossless NBT value representation for preserving unknown/modded BlockEntity payloads
/// across `.mca`, `.litematic`, `.schem`, `.ouranix` snapshots, and Undo/Redo transactions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum RawNbtValue {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<u8>),
    String(String),
    /// `(element_tag_id, elements)` so even empty typed NBT lists round-trip losslessly.
    List(u8, Vec<RawNbtValue>),
    Compound(BTreeMap<String, RawNbtValue>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

/// Custom MC 1.21.11 Block Entity payload (signs, heraldry banners, chests, barrels, chiseled bookshelves, shelves, beacons, Create/Copycats+, plus lossless raw NBT passthrough for unknown/modded BEs!)
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BlockEntityData {
    pub kind: String,
    #[serde(default)]
    pub front_lines: Vec<String>,
    #[serde(default)]
    pub back_lines: Vec<String>,
    #[serde(default)]
    pub text_color: String,
    #[serde(default)]
    pub glowing: bool,
    #[serde(default)]
    pub patterns: Vec<BannerPattern>,
    #[serde(default)]
    pub items: Vec<SlotItem>,
    #[serde(default)]
    pub custom_name: Option<String>,
    #[serde(default)]
    pub skull: Option<crate::custom_heads::SkullProfileData>,
    #[serde(default)]
    pub align_items_to_bottom: bool,
    #[serde(default)]
    pub copycat: Option<CopycatData>,
    /// Canonical namespaced BlockEntity ID preserved for unknown/modded BEs (e.g. `"create:mechanical_mixer"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_id: Option<String>,
    /// Lossless raw NBT compound fields (excluding coordinate/envelope keys `x`/`y`/`z`/`id`/`Id`/`Pos`/`keepPacked`)
    /// preserved for unknown or modded BlockEntities so imports never silently drop mod/vanilla BE data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_nbt: Option<BTreeMap<String, RawNbtValue>>,
}

/// User-placed 3D spatial pin or box annotation from Ouranix Studio viewport -> directly readable by AI via MCP!
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpatialAnnotation {
    pub id: String,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    #[serde(default)]
    pub x1: Option<i32>,
    #[serde(default)]
    pub y1: Option<i32>,
    #[serde(default)]
    pub z1: Option<i32>,
    pub note: String,
    #[serde(default)]
    pub camera_pos: Option<[f32; 3]>,
    pub created_at: u64,
    #[serde(default)]
    pub resolved: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorldBounds {
    pub min_x: i32,
    pub max_x: i32,
    pub min_y: i32,
    pub max_y: i32,
    pub min_z: i32,
    pub max_z: i32,
}

/// Authentic MC 1.21.11 Display Entity (`block_display` | `text_display` | `item_display`),
/// strictly opt-in when explicitly authorized by the user for micro-scale, arbitrary-angle, or holographic accents!
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplayEntity {
    pub id: String,
    pub kind: String, // "block_display" | "text_display" | "item_display"
    pub pos: [f64; 3],
    #[serde(default = "default_display_scale")]
    pub scale: [f32; 3],
    #[serde(default)]
    pub yaw: f32, // degrees around Y
    #[serde(default)]
    pub pitch: f32, // degrees around X
    #[serde(default)]
    pub roll: f32, // degrees around Z
    #[serde(default)]
    pub translation: [f32; 3],
    #[serde(default)]
    pub block_spec: String, // for block_display (supports BOTH vanilla & modded blocks!)
    #[serde(default)]
    pub item_id: String, // for item_display (e.g. "minecraft:nether_star" or modded item)
    #[serde(default)]
    pub text: String, // for text_display
    #[serde(default = "default_text_color")]
    pub text_color: String, // e.g. "gold", "white", "#38bdf8"
    #[serde(default)]
    pub bold: bool,
    #[serde(default = "default_display_bg")]
    pub background: i32, // ARGB int (0x40000000 default; 0 = transparent)
    #[serde(default = "default_billboard")]
    pub billboard: String, // "fixed" | "vertical" | "horizontal" | "center"
    #[serde(default = "default_true")]
    pub bright: bool, // brightness { block: 15, sky: 15 }
    #[serde(default = "default_view_range")]
    pub view_range: f32,
    #[serde(default)]
    pub glow_color: Option<i32>,
    #[serde(default)]
    pub tag: String, // optional grouping tag for easy batch removal
}

fn default_display_scale() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}
fn default_text_color() -> String {
    "white".to_string()
}
fn default_display_bg() -> i32 {
    0x40000000
}
fn default_billboard() -> String {
    "fixed".to_string()
}
fn default_true() -> bool {
    true
}
fn default_view_range() -> f32 {
    2.5
}

/// Convert intuitive Euler angles `(yaw_deg, pitch_deg, roll_deg)` -> unit quaternion `[qx, qy, qz, qw]` for MC Display `left_rotation`!
pub fn euler_to_quat_mc(yaw_deg: f32, pitch_deg: f32, roll_deg: f32) -> [f32; 4] {
    let (sy, cy) = (yaw_deg.to_radians() * 0.5).sin_cos();
    let (sp, cp) = (pitch_deg.to_radians() * 0.5).sin_cos();
    let (sr, cr) = (roll_deg.to_radians() * 0.5).sin_cos();
    // Intrinsic Y -> X -> Z rotation quaternion (qx, qy, qz, qw)
    let qx = cy * sp * cr + sy * cp * sr;
    let qy = sy * cp * cr - cy * sp * sr;
    let qz = cy * cp * sr - sy * sp * cr;
    let qw = cy * cp * cr + sy * sp * sr;
    let len = (qx * qx + qy * qy + qz * qz + qw * qw).sqrt().max(1e-6);
    [qx / len, qy / len, qz / len, qw / len]
}

/// Lossless Minecraft Java decorative vanilla entity (`item_frame` | `glow_item_frame` | `painting` | `armor_stand`),
/// preserved across Anvil `.mca`, `.litematic`, `.schem`, `OUR3` snapshots, and Undo/Redo transactions!
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VanillaEntity {
    pub id: String,
    /// `"item_frame"` | `"glow_item_frame"` | `"painting"` | `"armor_stand"`
    pub kind: String,
    pub pos: [f64; 3],
    /// Block attachment coordinate (`block_pos` in 1.21.5+ / `TileX/Y/Z` in 1.20.1-1.21.4) for hanging entities.
    #[serde(default)]
    pub block_pos: Option<[i32; 3]>,
    /// Facing byte: 0=down, 1=up, 2=north, 3=south, 4=west, 5=east (item frames & paintings).
    #[serde(default)]
    pub facing: u8,
    /// `[yaw, pitch]` rotation in degrees (primarily for `armor_stand`).
    #[serde(default)]
    pub rotation: [f32; 2],
    /// Held item ID inside an `item_frame` / `glow_item_frame` (e.g. `"minecraft:compass"`, `"minecraft:filled_map"`).
    #[serde(default)]
    pub item_id: Option<String>,
    /// Item rotation step `0..=7` inside an item frame (45° increments).
    #[serde(default)]
    pub item_rotation: u8,
    /// Optional `minecraft:map_id` for `filled_map` inside an item frame.
    #[serde(default)]
    pub map_id: Option<i32>,
    /// Painting motif variant (e.g. `"minecraft:kebab"`, `"minecraft:baroque"`, `"minecraft:sunflowers"`).
    #[serde(default)]
    pub variant: Option<String>,
    #[serde(default)]
    pub invisible: bool,
    #[serde(default)]
    pub fixed: bool,
    #[serde(default)]
    pub small: bool,
    #[serde(default)]
    pub show_arms: bool,
    #[serde(default)]
    pub no_base_plate: bool,
    /// Armor stand equipment slots (`"head"`, `"chest"`, `"legs"`, `"feet"`, `"mainhand"`, `"offhand"`) -> item ID.
    #[serde(default)]
    pub equipment: BTreeMap<String, String>,
    #[serde(default)]
    pub tag: String,
}

/// First-class named structural part tracked across MCP, Pure-TCP, `.ouranix` snapshots, and Studio 3D!
/// Enables targeted local repair/reset of a single `part_id` without damaging overlapping builds,
/// plus Studio 3D highlight & visual isolation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldPartRecord {
    pub part_id: String,
    #[serde(default)]
    pub op: String,
    #[serde(default)]
    pub kind: String,
    pub bounds: [i32; 6],
    #[serde(default)]
    pub voxel_count: usize,
    #[serde(default)]
    pub revision: u64,
    #[serde(default)]
    pub updated_at: u64,
    /// Exact pre-edit voxel specs `(pos, old_spec)` for zero-collateral local reset of this part.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub restore_deltas: Vec<([i32; 3], String)>,
    /// Optional SHA-256 of the active `refspec.json` under which this part was built.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refspec_sha256: Option<String>,
}

/// Result of resetting a single named part: `(removed_part, restored_voxel_count, dirty_chunks)`.
pub type PartResetOutcome = (WorldPartRecord, usize, HashSet<(i32, i32)>);

/// Summary of a single incremental transaction node in the undo/redo history timeline.
#[derive(Debug, Clone, Serialize)]
pub struct HistoryNodeInfo {
    /// 1-based depth in the timeline (`0` = empty/initial state before first transaction).
    pub depth: usize,
    /// `"undo"` (already applied) or `"redo"` (undone, available to step forward).
    pub stack: &'static str,
    pub is_current: bool,
    pub label: String,
    pub part_id: Option<String>,
    pub changed_voxels: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorldInfo {
    pub name: String,
    pub mc_version: String,
    pub mod_loader: String,
    pub min_y_limit: i32,
    pub max_y_limit: i32,
    pub chunk_count: usize,
    pub non_air_blocks: usize,
    pub unique_states: usize,
    pub unique_biomes: usize,
    pub bounds: Option<WorldBounds>,
    pub spawn: [i32; 3],
    pub undo_depth: usize,
    pub redo_depth: usize,
    pub undo_ram_mb: f64,
    pub custom_block_entities: usize,
    pub display_entities_count: usize,
    pub vanilla_entities_count: usize,
    pub annotations_count: usize,
    pub parts_count: usize,
    pub region_locks: Vec<RegionLock>,
}

/// Compact AI-friendly diff receipt for the most recently committed transaction.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TxDiffSummary {
    pub label: String,
    pub changed_voxels: usize,
    pub placed_voxels: usize,
    pub removed_voxels: usize,
    pub bbox: Option<[i32; 6]>,
    /// Top non-zero net material deltas `(block_base_name, signed_delta)` sorted by `|delta|` desc.
    pub material_deltas: Vec<(String, i64)>,
}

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

    fn diff_chunk_voxels(cur: Option<&ChunkCol>, restored: Option<&ChunkCol>) -> usize {
        match (cur, restored) {
            (None, None) => 0,
            (Some(c), None) => c.non_air,
            (None, Some(r)) => r.non_air,
            (Some(c), Some(r)) => {
                let mut diff = 0usize;
                for (&sy, sc) in &c.sections {
                    match r.sections.get(&sy) {
                        Some(sr) => {
                            for i in 0..SECTION_LEN {
                                if sc.blocks[i] != sr.blocks[i] {
                                    diff += 1;
                                }
                            }
                        }
                        None => diff += sc.non_air as usize,
                    }
                }
                for (&sy, sr) in &r.sections {
                    if !c.sections.contains_key(&sy) {
                        diff += sr.non_air as usize;
                    }
                }
                diff
            }
        }
    }

    pub fn undo(&mut self) -> Option<(String, HashSet<(i32, i32)>)> {
        self.undo_with_count()
            .map(|(label, _reverted_voxels, dirty)| (label, dirty))
    }

    /// Pop the top transaction from `undo_stack`, restoring voxel/biome/entity state and
    /// returning `(label, reverted_voxels, expanded_dirty_chunks)`.
    pub fn undo_with_count(&mut self) -> Option<ScopedUndoResult> {
        let rec = self.undo_stack.pop()?;
        let mut dirty = HashSet::new();
        let mut reverted_voxels = 0usize;
        let label = match &rec {
            TxRecord::BlockDeltas {
                label,
                deltas,
                be_deltas,
                biome_deltas,
                de_snapshot,
                ve_snapshot,
            } => {
                for &(x, y, z, old, _) in deltas.iter().rev() {
                    if self.get_id(x, y, z) != old {
                        reverted_voxels += 1;
                    }
                    self.set_id_raw_no_tx(x, y, z, old);
                    dirty.insert((x.div_euclid(16), z.div_euclid(16)));
                }
                for &(ck, idx, old_b, _) in biome_deltas.iter().rev() {
                    if let Some(col) = self.chunks.get_mut(&ck)
                        && idx < 16
                    {
                        col.biomes[idx] = old_b;
                        dirty.insert(ck);
                    }
                }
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
                if let Some((before_de, _)) = de_snapshot {
                    self.display_entities = before_de.clone();
                }
                if let Some((before_ve, _)) = ve_snapshot {
                    self.vanilla_entities = before_ve.clone();
                }
                label.clone()
            }
            TxRecord::CompressedSnapshots {
                label,
                before_z,
                be_deltas,
                biome_deltas,
                de_snapshot,
                ve_snapshot,
                ..
            } => {
                let before = decompress_chunk_map(before_z);
                for (ck, col_opt) in before {
                    reverted_voxels +=
                        Self::diff_chunk_voxels(self.chunks.get(&ck), col_opt.as_ref());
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
                for &(ck, idx, old_b, _) in biome_deltas.iter().rev() {
                    if let Some(col) = self.chunks.get_mut(&ck)
                        && idx < 16
                    {
                        col.biomes[idx] = old_b;
                        dirty.insert(ck);
                    }
                }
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
                if let Some((before_de, _)) = de_snapshot {
                    self.display_entities = before_de.clone();
                }
                if let Some((before_ve, _)) = ve_snapshot {
                    self.vanilla_entities = before_ve.clone();
                }
                label.clone()
            }
        };
        self.redo_stack.push(rec);
        self.revision = self.revision.wrapping_add(1);
        self.last_diff_summary = None;
        self.last_diff_rev = 0;
        Some((label, reverted_voxels, self.expand_dirty(dirty)))
    }

    /// Scoped partial undo by operation label (`exact` match first, then case-insensitive substring).
    /// If the matching transaction is on top of `undo_stack`, pops it cleanly; if buried under newer
    /// edits, reverts only its voxels/block-entities inside a new atomic `"partial_undo:<label>"` tx
    /// so unrelated newer edits remain untouched and the partial undo itself is redoable/undoable!
    pub fn undo_by_label(&mut self, target_label: &str) -> Option<ScopedUndoResult> {
        let needle = target_label.trim();
        if needle.is_empty() || self.undo_stack.is_empty() {
            return None;
        }
        let needle_lc = needle.to_lowercase();
        let idx = self
            .undo_stack
            .iter()
            .rposition(|r| r.label().eq_ignore_ascii_case(needle))
            .or_else(|| {
                self.undo_stack
                    .iter()
                    .rposition(|r| r.label().to_lowercase().contains(&needle_lc))
            })?;

        if idx + 1 == self.undo_stack.len() {
            return self.undo_with_count();
        }

        let rec = self.undo_stack[idx].clone();
        let matched_label = rec.label().to_string();
        let mut reverted = 0usize;
        self.begin_tx(&format!("partial_undo:{}", matched_label), false);
        match &rec {
            TxRecord::BlockDeltas {
                deltas, be_deltas, ..
            } => {
                for &(x, y, z, old, new_v) in deltas.iter().rev() {
                    if self.get_id(x, y, z) == new_v {
                        self.set_id(x, y, z, old);
                        reverted += 1;
                    }
                }
                for (pos, old_be, _) in be_deltas.iter().rev() {
                    match old_be {
                        Some(d) => self.set_block_entity(pos.0, pos.1, pos.2, d.clone()),
                        None => self.remove_block_entity(pos.0, pos.1, pos.2),
                    }
                }
            }
            TxRecord::CompressedSnapshots {
                before_z,
                after_z,
                be_deltas,
                ..
            } => {
                let before = decompress_chunk_map(before_z);
                let after = decompress_chunk_map(after_z);
                for (&(cx, cz), after_opt) in &after {
                    let before_opt = before.get(&(cx, cz)).and_then(|o| o.as_ref());
                    let mut sy_set: HashSet<i32> = HashSet::new();
                    if let Some(col) = after_opt {
                        sy_set.extend(col.sections.keys().copied());
                    }
                    if let Some(col) = before_opt {
                        sy_set.extend(col.sections.keys().copied());
                    }
                    for sy in sy_set {
                        for ly in 0..16 {
                            let wy = sy * 16 + ly;
                            for lz in 0..16 {
                                let wz = cz * 16 + lz as i32;
                                for lx in 0..16 {
                                    let wx = cx * 16 + lx as i32;
                                    let b_id = before_opt.map(|c| c.get(lx, wy, lz)).unwrap_or(0);
                                    let a_id =
                                        after_opt.as_ref().map(|c| c.get(lx, wy, lz)).unwrap_or(0);
                                    if b_id != a_id && self.get_id(wx, wy, wz) == a_id {
                                        self.set_id(wx, wy, wz, b_id);
                                        reverted += 1;
                                    }
                                }
                            }
                        }
                    }
                }
                for (pos, old_be, _) in be_deltas.iter().rev() {
                    match old_be {
                        Some(d) => self.set_block_entity(pos.0, pos.1, pos.2, d.clone()),
                        None => self.remove_block_entity(pos.0, pos.1, pos.2),
                    }
                }
            }
        }
        let dirty = self.commit_tx();
        Some((matched_label, reverted, dirty))
    }

    /// Scoped partial undo strictly inside an axis-aligned `bbox = [x0, y0, z0, x1, y1, z1]`
    /// (with optional `label_filter` and up to `max_steps` matching transactions reverted).
    /// Leaves all voxels outside `bbox` completely untouched!
    pub fn undo_in_bbox(
        &mut self,
        raw_bbox: [i32; 6],
        label_filter: Option<&str>,
        max_steps: usize,
    ) -> Option<ScopedUndoResult> {
        let bx0 = raw_bbox[0].min(raw_bbox[3]);
        let by0 = raw_bbox[1].min(raw_bbox[4]);
        let bz0 = raw_bbox[2].min(raw_bbox[5]);
        let bx1 = raw_bbox[0].max(raw_bbox[3]);
        let by1 = raw_bbox[1].max(raw_bbox[4]);
        let bz1 = raw_bbox[2].max(raw_bbox[5]);
        let steps_cap = max_steps.clamp(1, 16);
        let filter_lc = label_filter
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty());

        let cx0 = bx0.div_euclid(16);
        let cx1 = bx1.div_euclid(16);
        let cz0 = bz0.div_euclid(16);
        let cz1 = bz1.div_euclid(16);

        // Collect matching voxel restores across up to `steps_cap` recent transactions touching `bbox`
        let mut restores: Vec<(i32, i32, i32, u16)> = Vec::new();
        let mut be_restores: Vec<((i32, i32, i32), Option<BlockEntityData>)> = Vec::new();
        let mut matched_labels: Vec<String> = Vec::new();
        let mut seen_pos: HashSet<(i32, i32, i32)> = HashSet::new();

        for rec in self.undo_stack.iter().rev() {
            if matched_labels.len() >= steps_cap {
                break;
            }
            if let Some(ref flt) = filter_lc
                && !rec.label().to_lowercase().contains(flt)
            {
                continue;
            }
            let mut hit_in_rec = false;
            match rec {
                TxRecord::BlockDeltas {
                    label,
                    deltas,
                    be_deltas,
                    ..
                } => {
                    for &(x, y, z, old, _new_v) in deltas.iter().rev() {
                        if x >= bx0 && x <= bx1 && y >= by0 && y <= by1 && z >= bz0 && z <= bz1 {
                            if seen_pos.insert((x, y, z)) {
                                restores.push((x, y, z, old));
                            } else if let Some(prev) = restores
                                .iter_mut()
                                .find(|r| r.0 == x && r.1 == y && r.2 == z)
                            {
                                // Earlier transaction overrides target state for multi-step bbox revert
                                prev.3 = old;
                            }
                            hit_in_rec = true;
                        }
                    }
                    for (pos, old_be, _) in be_deltas.iter().rev() {
                        if pos.0 >= bx0
                            && pos.0 <= bx1
                            && pos.1 >= by0
                            && pos.1 <= by1
                            && pos.2 >= bz0
                            && pos.2 <= bz1
                        {
                            be_restores.push((*pos, old_be.clone()));
                            hit_in_rec = true;
                        }
                    }
                    if hit_in_rec {
                        matched_labels.push(label.clone());
                    }
                }
                TxRecord::CompressedSnapshots {
                    label,
                    before_z,
                    after_z,
                    be_deltas,
                    ..
                } => {
                    let before = decompress_chunk_map(before_z);
                    let after = decompress_chunk_map(after_z);
                    for cx in cx0..=cx1 {
                        for cz in cz0..=cz1 {
                            if !before.contains_key(&(cx, cz)) && !after.contains_key(&(cx, cz)) {
                                continue;
                            }
                            let b_col = before.get(&(cx, cz)).and_then(|o| o.as_ref());
                            let a_col = after.get(&(cx, cz)).and_then(|o| o.as_ref());
                            let lx_lo = (bx0 - cx * 16).clamp(0, 15) as usize;
                            let lx_hi = (bx1 - cx * 16).clamp(0, 15) as usize;
                            let lz_lo = (bz0 - cz * 16).clamp(0, 15) as usize;
                            let lz_hi = (bz1 - cz * 16).clamp(0, 15) as usize;
                            let sy0 = by0.div_euclid(16);
                            let sy1 = by1.div_euclid(16);
                            for sy in sy0..=sy1 {
                                let b_sec = b_col.and_then(|c| c.sections.get(&sy));
                                let a_sec = a_col.and_then(|c| c.sections.get(&sy));
                                if b_sec.is_none() && a_sec.is_none() {
                                    continue;
                                }
                                let ly_lo = (by0 - sy * 16).clamp(0, 15) as usize;
                                let ly_hi = (by1 - sy * 16).clamp(0, 15) as usize;
                                for ly in ly_lo..=ly_hi {
                                    let wy = sy * 16 + ly as i32;
                                    for lz in lz_lo..=lz_hi {
                                        let wz = cz * 16 + lz as i32;
                                        for lx in lx_lo..=lx_hi {
                                            let wx = cx * 16 + lx as i32;
                                            let b_id =
                                                b_sec.map(|s| s.get(lx, ly, lz)).unwrap_or(0);
                                            let a_id =
                                                a_sec.map(|s| s.get(lx, ly, lz)).unwrap_or(0);
                                            if b_id != a_id {
                                                if seen_pos.insert((wx, wy, wz)) {
                                                    restores.push((wx, wy, wz, b_id));
                                                } else if let Some(prev) = restores
                                                    .iter_mut()
                                                    .find(|r| r.0 == wx && r.1 == wy && r.2 == wz)
                                                {
                                                    prev.3 = b_id;
                                                }
                                                hit_in_rec = true;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    for (pos, old_be, _) in be_deltas.iter().rev() {
                        if pos.0 >= bx0
                            && pos.0 <= bx1
                            && pos.1 >= by0
                            && pos.1 <= by1
                            && pos.2 >= bz0
                            && pos.2 <= bz1
                        {
                            be_restores.push((*pos, old_be.clone()));
                            hit_in_rec = true;
                        }
                    }
                    if hit_in_rec {
                        matched_labels.push(label.clone());
                    }
                }
            }
        }

        if matched_labels.is_empty() {
            return None;
        }
        let summary_label = matched_labels.join(",");
        self.begin_tx(
            &format!("partial_undo_bbox:{}", summary_label),
            restores.len() > 80_000,
        );
        let mut reverted = 0usize;
        for (x, y, z, old) in restores {
            if self.get_id(x, y, z) != old {
                self.set_id(x, y, z, old);
                reverted += 1;
            }
        }
        for (pos, old_be) in be_restores {
            match old_be {
                Some(d) => self.set_block_entity(pos.0, pos.1, pos.2, d),
                None => self.remove_block_entity(pos.0, pos.1, pos.2),
            }
        }
        let dirty = self.commit_tx();
        Some((summary_label, reverted, dirty))
    }

    pub fn redo(&mut self) -> Option<(String, HashSet<(i32, i32)>)> {
        let rec = self.redo_stack.pop()?;
        let mut dirty = HashSet::new();
        let label = match &rec {
            TxRecord::BlockDeltas {
                label,
                deltas,
                be_deltas,
                biome_deltas,
                de_snapshot,
                ve_snapshot,
            } => {
                for &(x, y, z, _, new_v) in deltas.iter() {
                    self.set_id_raw_no_tx(x, y, z, new_v);
                    dirty.insert((x.div_euclid(16), z.div_euclid(16)));
                }
                for &(ck, idx, _, new_b) in biome_deltas.iter() {
                    if let Some(col) = self.chunks.get_mut(&ck)
                        && idx < 16
                    {
                        col.biomes[idx] = new_b;
                        dirty.insert(ck);
                    }
                }
                for (pos, _, new_be) in be_deltas.iter() {
                    match new_be {
                        Some(d) => {
                            self.block_entities.insert(*pos, d.clone());
                        }
                        None => {
                            self.block_entities.remove(pos);
                        }
                    }
                }
                if let Some((_, after_de)) = de_snapshot {
                    self.display_entities = after_de.clone();
                }
                if let Some((_, after_ve)) = ve_snapshot {
                    self.vanilla_entities = after_ve.clone();
                }
                label.clone()
            }
            TxRecord::CompressedSnapshots {
                label,
                after_z,
                be_deltas,
                biome_deltas,
                de_snapshot,
                ve_snapshot,
                ..
            } => {
                let after = decompress_chunk_map(after_z);
                for (ck, col_opt) in after {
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
                for &(ck, idx, _, new_b) in biome_deltas.iter() {
                    if let Some(col) = self.chunks.get_mut(&ck)
                        && idx < 16
                    {
                        col.biomes[idx] = new_b;
                        dirty.insert(ck);
                    }
                }
                for (pos, _, new_be) in be_deltas.iter() {
                    match new_be {
                        Some(d) => {
                            self.block_entities.insert(*pos, d.clone());
                        }
                        None => {
                            self.block_entities.remove(pos);
                        }
                    }
                }
                if let Some((_, after_de)) = de_snapshot {
                    self.display_entities = after_de.clone();
                }
                if let Some((_, after_ve)) = ve_snapshot {
                    self.vanilla_entities = after_ve.clone();
                }
                label.clone()
            }
        };
        self.undo_stack.push(rec);
        self.revision = self.revision.wrapping_add(1);
        self.last_diff_summary = None;
        self.last_diff_rev = 0;
        Some((label, self.expand_dirty(dirty)))
    }

    fn extract_part_tag_from_label(label: &str) -> Option<String> {
        let start = label.find("[part:")?;
        let rest = &label[start + 6..];
        let end = rest.find(']')?;
        let pid = rest[..end].trim();
        if pid.is_empty() {
            None
        } else {
            Some(pid.to_string())
        }
    }

    fn tag_last_tx_with_part(&mut self, part_id: &str) {
        let suffix = format!(" [part:{part_id}]");
        if let Some(last) = self.undo_stack.last_mut() {
            match last {
                TxRecord::BlockDeltas { label, .. }
                | TxRecord::CompressedSnapshots { label, .. } => {
                    if !label.contains(&suffix) {
                        label.push_str(&suffix);
                    }
                }
            }
        }
    }

    /// Record or update a first-class named structural part from the most recently committed transaction.
    /// Captures exact pre-edit restore deltas so `reset_named_part(part_id)` can cleanly undo ONLY
    /// this part later without disturbing unrelated edits!
    pub fn record_part_from_last_tx(
        &mut self,
        part_id: &str,
        op: &str,
        kind: &str,
    ) -> Option<WorldPartRecord> {
        let pid = part_id.trim();
        if pid.is_empty() {
            return None;
        }
        let bounds = self.last_tx_bounds?;
        let mut restore_deltas: Vec<([i32; 3], String)> =
            Vec::with_capacity(self.last_tx_restore_deltas.len());
        for &([x, y, z], old_id) in &self.last_tx_restore_deltas {
            let spec = if old_id == 0 {
                "minecraft:air".to_string()
            } else {
                self.palette.vis(old_id).full_spec.clone()
            };
            restore_deltas.push(([x, y, z], spec));
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let active_refspec_hash = self
            .refspec
            .as_ref()
            .map(|r| r.refspec_sha256.clone())
            .filter(|s| !s.is_empty());
        let rec = WorldPartRecord {
            part_id: pid.to_string(),
            op: op.to_string(),
            kind: kind.to_string(),
            bounds,
            voxel_count: self.last_tx_blocks.max(restore_deltas.len()),
            revision: self.revision,
            updated_at: now,
            restore_deltas,
            refspec_sha256: active_refspec_hash,
        };
        self.parts.insert(pid.to_string(), rec.clone());
        self.tag_last_tx_with_part(pid);
        Some(rec)
    }

    /// Targeted local repair/reset of a single named `part_id`: restores exact pre-part blocks
    /// (or clears strictly within the part's bounding box if loaded from a compact snapshot)
    /// inside a new undoable transaction, leaving all other regions untouched.
    pub fn reset_named_part(&mut self, part_id: &str) -> Result<PartResetOutcome, String> {
        let pid = part_id.trim();
        let Some(rec) = self.parts.remove(pid) else {
            return Err(format!(
                "Named part `{pid}` not found. Available parts: {:?}",
                self.parts.keys().collect::<Vec<_>>()
            ));
        };
        self.begin_tx(&format!("reset_part [part:{pid}]"), false);
        let mut reverted = 0usize;
        if !rec.restore_deltas.is_empty() {
            for ([x, y, z], old_spec) in &rec.restore_deltas {
                let target_id = if old_spec == "minecraft:air" || old_spec == "air" {
                    0u16
                } else {
                    self.palette.get_or_insert(old_spec)
                };
                if self.get_id(*x, *y, *z) != target_id {
                    self.set_id(*x, *y, *z, target_id);
                    reverted += 1;
                }
            }
        } else {
            let [x0, y0, z0, x1, y1, z1] = rec.bounds;
            for y in y0.min(y1)..=y0.max(y1) {
                for z in z0.min(z1)..=z0.max(z1) {
                    for x in x0.min(x1)..=x0.max(x1) {
                        if self.get_id(x, y, z) != 0 {
                            self.set_id(x, y, z, 0);
                            reverted += 1;
                        }
                    }
                }
            }
        }
        let dirty = self.commit_tx();
        Ok((rec, reverted, dirty))
    }

    /// Return the full incremental history timeline (applied `undo` entries followed by `redo` entries).
    pub fn history_timeline(&self) -> Vec<HistoryNodeInfo> {
        let cur_depth = self.undo_stack.len();
        let mut nodes = Vec::with_capacity(self.undo_stack.len() + self.redo_stack.len());
        let summarize = |rec: &TxRecord, depth: usize, stack: &'static str| -> HistoryNodeInfo {
            let (label, changed) = match rec {
                TxRecord::BlockDeltas { label, deltas, .. } => (label.clone(), deltas.len()),
                TxRecord::CompressedSnapshots { label, after_z, .. } => {
                    (label.clone(), after_z.len().max(1))
                }
            };
            let part_id = Self::extract_part_tag_from_label(&label);
            HistoryNodeInfo {
                depth,
                stack,
                is_current: stack == "undo" && depth == cur_depth,
                label,
                part_id,
                changed_voxels: changed,
            }
        };
        for (i, rec) in self.undo_stack.iter().enumerate() {
            nodes.push(summarize(rec, i + 1, "undo"));
        }
        for (i, rec) in self.redo_stack.iter().rev().enumerate() {
            nodes.push(summarize(rec, cur_depth + i + 1, "redo"));
        }
        nodes
    }

    /// Jump cleanly forward or backward in incremental history to `target_depth`
    /// (`0` = undo everything currently in `undo_stack`; `undo_stack.len() + redo_stack.len()` = newest).
    pub fn rollback_to_undo_depth(
        &mut self,
        target_depth: usize,
    ) -> Result<(usize, HashSet<(i32, i32)>), String> {
        let max_depth = self.undo_stack.len() + self.redo_stack.len();
        if target_depth > max_depth {
            return Err(format!(
                "Requested history depth {} exceeds available history ({} total steps)",
                target_depth, max_depth
            ));
        }
        let mut all_dirty = HashSet::new();
        let mut steps_applied = 0usize;
        while self.undo_stack.len() > target_depth {
            let Some((_, dirty)) = self.undo() else {
                break;
            };
            all_dirty.extend(dirty);
            steps_applied += 1;
        }
        while self.undo_stack.len() < target_depth {
            let Some((_, dirty)) = self.redo() else {
                break;
            };
            all_dirty.extend(dirty);
            steps_applied += 1;
        }
        Ok((steps_applied, all_dirty))
    }

    fn set_id_raw_no_tx(&mut self, x: i32, y: i32, z: i32, val: u16) {
        let cx = x.div_euclid(16);
        let cz = z.div_euclid(16);
        let lx = x.rem_euclid(16) as usize;
        let lz = z.rem_euclid(16) as usize;
        if val == 0 {
            if let Some(col) = self.chunks.get_mut(&(cx, cz)) {
                col.set(lx, y, lz, 0);
                if col.non_air == 0 {
                    self.chunks.remove(&(cx, cz));
                }
            }
        } else {
            self.chunks.entry((cx, cz)).or_default().set(lx, y, lz, val);
        }
    }

    fn expand_dirty(&self, dirty: HashSet<(i32, i32)>) -> HashSet<(i32, i32)> {
        let mut out = HashSet::with_capacity(dirty.len() * 2);
        for (cx, cz) in dirty {
            out.insert((cx, cz));
            for (nx, nz) in [(cx - 1, cz), (cx + 1, cz), (cx, cz - 1), (cx, cz + 1)] {
                if self.chunks.contains_key(&(nx, nz)) {
                    out.insert((nx, nz));
                }
            }
        }
        out
    }

    /// Switch this world's target Minecraft version (`1.20.1` | `1.21.1` | `1.21.11`, default `1.21.11`),
    /// optionally converting all existing incompatible vanilla blocks & biomes to the closest authentic substitutes!
    pub fn set_mc_version(
        &mut self,
        ver: crate::mc_version::McVersion,
        convert_existing: bool,
    ) -> (usize, BTreeMap<String, String>, HashSet<(i32, i32)>) {
        self.mc_version = ver;
        self.palette.target_version = ver;
        let mut substitutions: BTreeMap<String, String> = BTreeMap::new();
        let mut converted_blocks = 0usize;
        let mut dirty: HashSet<(i32, i32)> = HashSet::new();

        if !convert_existing {
            self.revision = self.revision.wrapping_add(1);
            return (0, substitutions, dirty);
        }

        // Adapt biome palette entries (e.g. pale_garden -> dark_forest for 1.20.1 / 1.21.1)
        for b in &mut self.biome_palette {
            let adapted = ver.adapt_biome(b).to_string();
            if adapted != *b {
                *b = adapted;
            }
        }
        self.biome_to_id.clear();
        for (i, b) in self.biome_palette.iter().enumerate() {
            self.biome_to_id.entry(b.clone()).or_insert(i as u8);
        }

        // Build palette ID remap for any vanilla blocks that do not exist in `ver`!
        let old_len = self.palette.id_to_vis.len();
        let mut id_remap: HashMap<u16, u16> = HashMap::new();
        let old_specs: Vec<(u16, String)> = (1..old_len)
            .map(|i| (i as u16, self.palette.id_to_vis[i].full_spec.clone()))
            .collect();
        for (old_id, old_spec) in old_specs {
            let (new_spec, _) = self.palette.normalize_spec_for(&old_spec, ver);
            if new_spec != old_spec {
                let new_id = self.palette.get_or_insert(&new_spec);
                id_remap.insert(old_id, new_id);
                let old_base = old_spec.split('[').next().unwrap_or(&old_spec).to_string();
                let new_base = new_spec.split('[').next().unwrap_or(&new_spec).to_string();
                substitutions.entry(old_base).or_insert(new_base);
            }
        }

        if !id_remap.is_empty() {
            for (&(cx, cz), col) in &mut self.chunks {
                let mut col_changed = false;
                for sec in col.sections.values_mut() {
                    if sec.non_air == 0 {
                        continue;
                    }
                    for slot in sec.blocks.iter_mut() {
                        if let Some(&nid) = id_remap.get(slot) {
                            *slot = nid;
                            converted_blocks += 1;
                            col_changed = true;
                        }
                    }
                }
                if col_changed {
                    dirty.insert((cx, cz));
                }
            }
        }

        // Also adapt any `block_display` display entities to the new target MC version!
        for de in &mut self.display_entities {
            if de.kind == "block_display" && !de.block_spec.is_empty() {
                let (ns, _) = self.palette.normalize_spec_for(&de.block_spec, ver);
                if ns != de.block_spec {
                    let old_b = de
                        .block_spec
                        .split('[')
                        .next()
                        .unwrap_or(&de.block_spec)
                        .to_string();
                    let new_b = ns.split('[').next().unwrap_or(&ns).to_string();
                    substitutions.entry(old_b).or_insert(new_b);
                    let _ = self.palette.get_or_insert(&ns);
                    de.block_spec = ns;
                }
            }
        }

        self.revision = self.revision.wrapping_add(1);
        (converted_blocks, substitutions, dirty)
    }

    pub fn info(&self) -> WorldInfo {
        let mut non_air = 0usize;
        let mut used_states = vec![false; self.palette.id_to_vis.len()];
        let mut used_biomes = [false; 256];

        for col in self.chunks.values() {
            if col.non_air == 0 {
                continue;
            }
            non_air += col.non_air;
            for &b in &col.biomes {
                used_biomes[b as usize] = true;
            }
            for sec in col.sections.values() {
                if sec.non_air == 0 {
                    continue;
                }
                for &id in sec.blocks.iter() {
                    if id != 0 {
                        let idx = id as usize;
                        if idx < used_states.len() {
                            used_states[idx] = true;
                        }
                    }
                }
            }
        }

        let unique_states = used_states.into_iter().filter(|&used| used).count();
        let unique_biomes = used_biomes.into_iter().filter(|&used| used).count();
        let bounds = self
            .occupied_bounds()
            .map(|[min_x, min_y, min_z, max_x, max_y, max_z]| WorldBounds {
                min_x,
                max_x,
                min_y,
                max_y,
                min_z,
                max_z,
            });

        let undo_bytes: usize = self.undo_stack.iter().map(|r| r.byte_size()).sum::<usize>()
            + self.redo_stack.iter().map(|r| r.byte_size()).sum::<usize>();

        WorldInfo {
            name: self.name.clone(),
            mc_version: self.mc_version.as_str().to_string(),
            mod_loader: self.mod_loader.clone(),
            min_y_limit: self.min_y_limit,
            max_y_limit: self.max_y_limit,
            chunk_count: self.chunks.len(),
            non_air_blocks: non_air,
            unique_states,
            unique_biomes,
            bounds,
            spawn: self.spawn,
            undo_depth: self.undo_stack.len(),
            redo_depth: self.redo_stack.len(),
            undo_ram_mb: ((undo_bytes as f64 / (1024.0 * 1024.0)) * 100.0).round() / 100.0,
            custom_block_entities: self.block_entities.len(),
            display_entities_count: self.display_entities.len(),
            vanilla_entities_count: self.vanilla_entities.len(),
            annotations_count: self.annotations.iter().filter(|a| !a.resolved).count(),
            parts_count: self.parts.len(),
            region_locks: self.region_locks.values().cloned().collect(),
        }
    }

    /// Exact pixel-tight occupied bounding box `[min_x, min_y, min_z, max_x, max_y, max_z]`
    /// computed in sub-millisecond time by scanning only outer boundary chunks & sections!
    pub fn occupied_bounds(&self) -> Option<[i32; 6]> {
        let mut min_cx = i32::MAX;
        let mut max_cx = i32::MIN;
        let mut min_cz = i32::MAX;
        let mut max_cz = i32::MIN;
        let mut min_sy = i32::MAX;
        let mut max_sy = i32::MIN;

        for (&(cx, cz), col) in &self.chunks {
            if col.non_air == 0 {
                continue;
            }
            let mut has_any = false;
            for (&sy, sec) in &col.sections {
                if sec.non_air > 0 {
                    has_any = true;
                    min_sy = min_sy.min(sy);
                    max_sy = max_sy.max(sy);
                }
            }
            if has_any {
                min_cx = min_cx.min(cx);
                max_cx = max_cx.max(cx);
                min_cz = min_cz.min(cz);
                max_cz = max_cz.max(cz);
            }
        }
        if min_cx > max_cx || min_sy > max_sy {
            return None;
        }

        let mut min_x = i32::MAX;
        let mut max_x = i32::MIN;
        let mut min_y = i32::MAX;
        let mut max_y = i32::MIN;
        let mut min_z = i32::MAX;
        let mut max_z = i32::MIN;

        for (&(cx, cz), col) in &self.chunks {
            if col.non_air == 0 {
                continue;
            }
            let on_xz_edge = cx == min_cx || cx == max_cx || cz == min_cz || cz == max_cz;
            let bx0 = cx * 16;
            let bz0 = cz * 16;
            for (&sy, sec) in &col.sections {
                if sec.non_air == 0 {
                    continue;
                }
                let on_y_edge = sy == min_sy || sy == max_sy;
                if !on_xz_edge && !on_y_edge {
                    continue;
                }
                let by0 = sy * 16;
                for ly in 0..16usize {
                    let wy = by0 + ly as i32;
                    for lz in 0..16usize {
                        let wz = bz0 + lz as i32;
                        for lx in 0..16usize {
                            if sec.get(lx, ly, lz) != 0 {
                                let wx = bx0 + lx as i32;
                                if wx < min_x {
                                    min_x = wx;
                                }
                                if wx > max_x {
                                    max_x = wx;
                                }
                                if wy < min_y {
                                    min_y = wy;
                                }
                                if wy > max_y {
                                    max_y = wy;
                                }
                                if wz < min_z {
                                    min_z = wz;
                                }
                                if wz > max_z {
                                    max_z = wz;
                                }
                            }
                        }
                    }
                }
            }
        }
        if min_x <= max_x {
            Some([min_x, min_y, min_z, max_x, max_y, max_z])
        } else {
            None
        }
    }

    /// Resolve effective export bounds when `exclude_pedestal == true`:
    /// raises `min_y` to strip solid subsurface terrain foundation slabs (e.g. the 16-layer stone
    /// pad created by `sculpt_terrain(profile="flat")`) while keeping the surface layer and all
    /// architectural voxels intact.
    pub fn export_bounds_without_pedestal(&self, explicit: Option<[i32; 6]>) -> Option<[i32; 6]> {
        let mut b = explicit.or_else(|| self.occupied_bounds())?;
        if let Some([_, ay0, _, _, _, _]) = self.arch_edit_bounds {
            let cut_y = (ay0 - 1).clamp(b[1], b[4]);
            b[1] = b[1].max(cut_y);
            return Some(b);
        }
        let mut cut_y = b[1];
        for y in b[1]..b[4] {
            let mut total = 0usize;
            let mut sub_soil = 0usize;
            for (&(cx, cz), col) in &self.chunks {
                if col.non_air == 0 {
                    continue;
                }
                let bx0 = cx * 16;
                let bz0 = cz * 16;
                if bx0 + 15 < b[0] || bx0 > b[3] || bz0 + 15 < b[2] || bz0 > b[5] {
                    continue;
                }
                for lz in 0..16usize {
                    let wz = bz0 + lz as i32;
                    if wz < b[2] || wz > b[5] {
                        continue;
                    }
                    for lx in 0..16usize {
                        let wx = bx0 + lx as i32;
                        if wx < b[0] || wx > b[3] {
                            continue;
                        }
                        let id = col.get(lx, y, lz);
                        if id != 0 {
                            total += 1;
                            let base = self.palette.vis(id).base_name.as_str();
                            if matches!(
                                base,
                                "stone" | "deepslate" | "bedrock" | "dirt" | "andesite" | "tuff"
                            ) {
                                sub_soil += 1;
                            }
                        }
                    }
                }
            }
            if total > 0 && sub_soil * 100 >= total * 90 {
                cut_y = y + 1;
            } else {
                break;
            }
        }
        b[1] = b[1].max(cut_y.min(b[4]));
        Some(b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn test_tx_escalation_and_block_entity_undo_redo() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        let stone = w.palette.get_or_insert("stone");
        let gold = w.palette.get_or_insert("gold_block");
        let sign = w.palette.get_or_insert("oak_sign");

        // Pre-existing blocks and block entity BEFORE the escalating transaction
        w.set_id(0, 64, 0, stone);
        w.set_id(1, 64, 0, sign);
        let orig_be = BlockEntityData {
            kind: "sign".into(),
            front_lines: vec![
                "Before".into(),
                "Line2".into(),
                String::new(),
                String::new(),
            ],
            back_lines: vec![String::new(); 4],
            text_color: "black".into(),
            glowing: false,
            patterns: Vec::new(),
            items: Vec::new(),
            custom_name: Some("OldSign".into()),
            skull: None,
            align_items_to_bottom: false,
            copycat: None,
            ..Default::default()
        };
        w.set_block_entity(1, 64, 0, orig_be.clone());

        // Start a non-massive transaction (expect_massive = false) that crosses MAX_BLOCK_DELTAS (160_000)
        w.begin_tx("massive_escalate", false);
        // Modify pre-existing block + erase pre-existing block entity + place a new block entity
        w.set_id(0, 64, 0, gold);
        w.set_id(1, 64, 0, 0); // removes orig_be
        w.set_id(2, 64, 0, sign);
        let new_be = BlockEntityData {
            kind: "sign".into(),
            front_lines: vec!["After".into(), String::new(), String::new(), String::new()],
            back_lines: vec![String::new(); 4],
            text_color: "gold".into(),
            glowing: true,
            patterns: Vec::new(),
            items: Vec::new(),
            custom_name: Some("NewSign".into()),
            skull: None,
            align_items_to_bottom: false,
            copycat: None,
            ..Default::default()
        };
        w.set_block_entity(2, 64, 0, new_be.clone());

        // Write 160_200 blocks across multiple chunks (45 * 45 * 80 = 162_000 > MAX_BLOCK_DELTAS)
        for dy in 0..80 {
            for dz in 0..45 {
                for dx in 0..45 {
                    w.set_id(dx + 10, 10 + dy, dz + 10, gold);
                }
            }
        }
        assert!(
            w.tx_use_snapshots,
            "Expected transaction to escalate to snapshots"
        );
        w.commit_tx();

        assert_eq!(w.get_id(0, 64, 0), gold);
        assert_eq!(w.get_id(1, 64, 0), 0);
        assert!(!w.block_entities.contains_key(&(1, 64, 0)));
        assert_eq!(
            w.block_entities
                .get(&(2, 64, 0))
                .unwrap()
                .custom_name
                .as_deref(),
            Some("NewSign")
        );
        assert_eq!(w.get_id(10, 10, 10), gold);
        assert_eq!(w.get_id(54, 89, 54), gold);

        // Undo MUST restore exact pre-tx state (including blocks touched BEFORE escalation + block entities!)
        let undone = w.undo();
        assert!(undone.is_some());
        assert_eq!(
            w.get_id(0, 64, 0),
            stone,
            "Pre-escalation overwrite must undo cleanly"
        );
        assert_eq!(
            w.get_id(1, 64, 0),
            sign,
            "Pre-escalation erase must undo cleanly"
        );
        assert_eq!(w.get_id(2, 64, 0), 0);
        assert_eq!(w.get_id(10, 10, 10), 0);
        assert_eq!(w.get_id(54, 89, 54), 0);
        assert_eq!(
            w.block_entities.get(&(1, 64, 0)).unwrap().front_lines[0],
            "Before"
        );
        assert!(!w.block_entities.contains_key(&(2, 64, 0)));

        // Redo MUST restore exact post-tx state
        let redone = w.redo();
        assert!(redone.is_some());
        assert_eq!(w.get_id(0, 64, 0), gold);
        assert_eq!(w.get_id(1, 64, 0), 0);
        assert_eq!(w.get_id(54, 89, 54), gold);
        assert!(!w.block_entities.contains_key(&(1, 64, 0)));
        assert_eq!(
            w.block_entities.get(&(2, 64, 0)).unwrap().front_lines[0],
            "After"
        );

        // Block-entity-only delta transaction (no block ID change) must also Undo/Redo cleanly
        w.begin_tx("be_only", false);
        let edited_be = BlockEntityData {
            front_lines: vec!["Edited".into(), String::new(), String::new(), String::new()],
            ..new_be
        };
        w.set_block_entity(2, 64, 0, edited_be);
        w.commit_tx();
        assert_eq!(
            w.block_entities.get(&(2, 64, 0)).unwrap().front_lines[0],
            "Edited"
        );
        assert!(w.undo().is_some());
        assert_eq!(
            w.block_entities.get(&(2, 64, 0)).unwrap().front_lines[0],
            "After"
        );
        assert!(w.redo().is_some());
        assert_eq!(
            w.block_entities.get(&(2, 64, 0)).unwrap().front_lines[0],
            "Edited"
        );

        // Full-state Undo/Redo for Display Entities & Biomes!
        let cherry = w.get_or_insert_biome("minecraft:cherry_grove");
        let plains = w.get_or_insert_biome("minecraft:plains");
        w.begin_tx("de_and_biome", false);
        w.set_biome(0, 0, cherry);
        w.push_display_entity(DisplayEntity {
            id: "de-undo-1".into(),
            kind: "text_display".into(),
            pos: [0.5, 66.0, 0.5],
            scale: [1.0, 1.0, 1.0],
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
            translation: [0.0, 0.0, 0.0],
            block_spec: String::new(),
            item_id: String::new(),
            text: "UndoMe".into(),
            text_color: "gold".into(),
            bold: true,
            background: 0x40000000,
            billboard: "center".into(),
            bright: true,
            view_range: 2.0,
            glow_color: None,
            tag: "undo".into(),
        });
        w.commit_tx();
        assert_eq!(w.display_entities.len(), 1);
        assert_eq!(w.chunks.get(&(0, 0)).unwrap().get_biome_local(0, 0), cherry);

        assert!(w.undo().is_some());
        assert!(
            w.display_entities.is_empty(),
            "Display Entity must undo cleanly"
        );
        assert_eq!(
            w.chunks.get(&(0, 0)).unwrap().get_biome_local(0, 0),
            plains,
            "Biome must undo cleanly"
        );

        assert!(w.redo().is_some());
        assert_eq!(
            w.display_entities.len(),
            1,
            "Display Entity must redo cleanly"
        );
        assert_eq!(
            w.chunks.get(&(0, 0)).unwrap().get_biome_local(0, 0),
            cherry,
            "Biome must redo cleanly"
        );
    }

    #[test]
    fn test_world_tx_rollback_after_simulated_panic() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        let stone = w.palette.get_or_insert("stone");
        let gold = w.palette.get_or_insert("gold_block");

        // Committed baseline transaction
        w.begin_tx("baseline", false);
        w.set_id(0, 64, 0, stone);
        w.commit_tx();
        let undo_before = w.undo_stack.len();
        assert_eq!(undo_before, 1);

        // Simulated mid-op panic inside delta transaction (never calls commit_tx)
        w.begin_tx("panicked_delta_op", false);
        w.set_id(0, 64, 0, gold);
        w.set_id(5, 70, 5, gold);
        w.push_display_entity(DisplayEntity {
            id: "panic-de".into(),
            kind: "block_display".into(),
            pos: [1.0, 65.0, 1.0],
            scale: [1.0, 1.0, 1.0],
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
            translation: [0.0, 0.0, 0.0],
            block_spec: "minecraft:gold_block".into(),
            item_id: String::new(),
            text: String::new(),
            text_color: "white".into(),
            bold: false,
            background: 0,
            billboard: "fixed".into(),
            bright: true,
            view_range: 1.0,
            glow_color: None,
            tag: String::new(),
        });
        assert!(w.has_active_tx());

        let dirty = w.rollback_active_tx();
        assert!(!dirty.is_empty());
        assert!(!w.has_active_tx());
        assert_eq!(w.get_id(0, 64, 0), stone, "Original block must be restored");
        assert_eq!(w.get_id(5, 70, 5), 0, "Partial block must be removed");
        assert!(
            w.display_entities.is_empty(),
            "Partial display entity must be removed"
        );
        assert_eq!(
            w.undo_stack.len(),
            undo_before,
            "Undo stack must remain uncorrupted"
        );

        // Simulated mid-op panic inside massive snapshot transaction
        w.begin_tx("panicked_snapshot_op", true);
        w.set_id(0, 64, 0, gold);
        w.set_id(32, 64, 32, gold);
        assert!(w.has_active_tx());
        let _ = w.rollback_active_tx();
        assert_eq!(w.get_id(0, 64, 0), stone);
        assert_eq!(w.get_id(32, 64, 32), 0);
        assert_eq!(w.undo_stack.len(), undo_before);
    }

    #[test]
    fn test_world_info_reports_exact_bounds_real_counts_and_pedestal_strip() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        let empty = w.info();
        assert_eq!(empty.non_air_blocks, 0);
        assert_eq!(
            empty.unique_states, 0,
            "Empty world must report 0 unique_states"
        );
        assert_eq!(
            empty.unique_biomes, 0,
            "Empty world must report 0 unique_biomes"
        );
        assert!(empty.bounds.is_none());

        // Small build straddling x=-5..=5 must report exact 11-wide bounds (NOT 32x16x16 chunk bounds!)
        let stone = w.palette.get_or_insert("stone");
        let grass = w.palette.get_or_insert("grass_block");
        let oak = w.palette.get_or_insert("oak_planks");
        for y in 48..63 {
            for z in -5..=5 {
                for x in -5..=5 {
                    w.set_id(x, y, z, stone);
                }
            }
        }
        for z in -5..=5 {
            for x in -5..=5 {
                w.set_id(x, 63, z, grass);
            }
        }
        w.set_id(0, 64, 0, oak);
        w.set_id(2, 66, -1, oak);

        let info = w.info();
        let b = info.bounds.expect("populated bounds");
        assert_eq!(
            (b.min_x, b.max_x, b.min_y, b.max_y, b.min_z, b.max_z),
            (-5, 5, 48, 66, -5, 5)
        );
        assert_eq!(info.unique_states, 3, "Only 3 block states actually used");
        assert_eq!(
            info.unique_biomes, 1,
            "Only 1 default biome present across populated chunks"
        );

        let stripped = w
            .export_bounds_without_pedestal(None)
            .expect("pedestal stripped bounds");
        assert_eq!(
            stripped[1], 63,
            "15-layer subsurface stone slab (y=48..62) must be stripped while keeping y=63 surface"
        );
        assert_eq!(stripped[4], 66);
    }

    #[test]
    fn test_giant_2m_block_fill_never_evicts_itself_and_undoes_cleanly() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new_with_auto_mc_jar(&assets, false);
        let grass = w.palette.get_or_insert("grass_block");
        let gold = w.palette.get_or_insert("gold_block");
        let sign = w.palette.get_or_insert("oak_sign[rotation=0]");

        // 1. Seed pre-existing blocks (both inside & outside the 2M fill region) + a BlockEntity inside it
        w.begin_tx("seed_1", false);
        for x in -4..=4 {
            for z in -4..=4 {
                w.set_id(x, 64, z, grass);
            }
        }
        w.set_id(5, 70, 5, sign);
        w.set_block_entity(
            5,
            70,
            5,
            BlockEntityData {
                kind: "sign".into(),
                front_lines: vec!["Pre-2M".into(), String::new(), String::new(), String::new()],
                ..Default::default()
            },
        );
        w.commit_tx();

        w.begin_tx("seed_2", false);
        w.set_id(-10, 64, -10, gold);
        w.commit_tx();
        assert_eq!(w.undo_stack.len(), 2);

        let pre_fill_sha = crate::recipe::compute_world_voxel_sha256(&w);
        let pre_fill_non_air = w.info().non_air_blocks;

        // 2. Deliberately set a tiny undo byte cap (64 bytes, far smaller than the 2M fill snapshot!)
        //    to verify older history may be trimmed WITHOUT ever evicting the 2M fill itself!
        w.max_undo_bytes = 64;

        // 3. Execute a real 2,000,000-block fill_box (200 x 50 x 200 = 2,000,000 blocks!)
        let dirty = crate::ops::op_fill_box(
            &mut w,
            &serde_json::json!({
                "x0": 0, "y0": 64, "z0": 0,
                "x1": 199, "y1": 113, "z1": 199,
                "block": "stone_bricks",
                "label": "giant_2m_fill"
            }),
        )
        .expect("2M fill_box must succeed");
        assert!(!dirty.is_empty());
        assert!(
            w.info().non_air_blocks >= 2_000_000,
            "Expected >= 2,000,000 non-air blocks, got {}",
            w.info().non_air_blocks
        );
        assert_eq!(
            w.undo_stack.len(),
            1,
            "Single giant edit must evict older history under tight budget while NEVER evicting itself"
        );
        assert_eq!(w.undo_stack[0].label(), "giant_2m_fill");

        // 4. Undo MUST restore exact pre-fill world voxel SHA-256 + BlockEntity + outside landmarks
        let (undone_lbl, undo_dirty) = w.undo().expect("2M fill must undo cleanly");
        assert_eq!(undone_lbl, "giant_2m_fill");
        assert!(!undo_dirty.is_empty());
        assert_eq!(w.info().non_air_blocks, pre_fill_non_air);
        assert_eq!(
            crate::recipe::compute_world_voxel_sha256(&w),
            pre_fill_sha,
            "Undo after 2M-block fill must restore bit-identical world SHA-256"
        );
        assert_eq!(
            w.block_entities.get(&(5, 70, 5)).unwrap().front_lines[0],
            "Pre-2M"
        );
        assert_eq!(w.get_id(-10, 64, -10), gold);

        // 5. Redo MUST cleanly re-apply all 2,000,000 blocks
        let (redone_lbl, _) = w.redo().expect("2M fill must redo cleanly");
        assert_eq!(redone_lbl, "giant_2m_fill");
        assert!(w.info().non_air_blocks >= 2_000_000);
    }
}
