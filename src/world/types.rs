use flate2::Compression;
use flate2::write::ZlibEncoder;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;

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
pub(super) fn compress_chunk_map(map: &HashMap<(i32, i32), Option<ChunkCol>>) -> Vec<u8> {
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

pub(super) fn decompress_chunk_map(data: &[u8]) -> HashMap<(i32, i32), Option<ChunkCol>> {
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

/// Revision-pinned human-approved waiver allowing export past verified false-positive audit gates.
/// Automatically expires the moment ANY voxel is modified (`world.revision != world_revision`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditWaiver {
    pub decision_id: String,
    pub world_revision: u64,
    pub waived_codes: Vec<String>,
    pub evidence_views: Vec<String>,
    pub model_rationale: String,
    pub reviewer_note: String,
    pub approved_by: String,
    pub approved_at: u64,
}

/// Pending false-positive appeal awaiting explicit human multiview confirmation in Studio.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingAuditAppeal {
    pub decision_id: String,
    pub world_revision: u64,
    pub appealed_codes: Vec<String>,
    pub evidence_views: Vec<String>,
    pub model_rationale: String,
    pub created_at: u64,
    /// One-time CSPRNG approval token minted ONLY when a human clicks Approve in Ouranix Studio.
    /// Bound strictly to `(decision_id, world_revision)` and invalidated immediately upon redemption or edit.
    /// Skipped from serialization so it can never leak into `status` JSON or `.ouranix` snapshots.
    #[serde(skip)]
    pub approval_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved_by_studio_actor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub studio_reviewer_note: Option<String>,
    #[serde(default)]
    pub token_consumed: bool,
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
