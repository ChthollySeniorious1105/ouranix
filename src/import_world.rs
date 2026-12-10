use crate::world::{BannerPattern, BlockEntityData, DisplayEntity, RawNbtValue, SlotItem, World};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Debug, Clone, Serialize)]
pub struct VoxelBinReport {
    pub palette_entries: usize,
    pub boxes_applied: usize,
    pub voxels_applied: usize,
    pub dirty_chunks: usize,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportWorldReport {
    pub source: String,
    pub format: String,
    pub chunks_loaded: usize,
    pub blocks_placed: usize,
    pub dirty_chunks: usize,
    pub elapsed_ms: u64,
    pub size: [i32; 3],
    pub bounds: Option<[i32; 6]>,
    pub regions: Vec<String>,
    pub palette_size: usize,
    pub vanilla_entities_loaded: usize,
    pub block_entities_loaded: usize,
    pub unknown_block_entities_preserved: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dropped_block_entities: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SchematicHeaderInfo {
    pub source: String,
    pub format: String,
    pub size: [i32; 3],
    pub regions: Vec<String>,
}

/// Fast metadata-only schematic header inspector (powers live 3D Ghost Preview box in Ouranix Studio!).
pub fn inspect_schematic_header(
    raw_bytes: &[u8],
    source_name: &str,
) -> Result<SchematicHeaderInfo, String> {
    let nbt_bytes = decompress_nbt_auto(raw_bytes)?;
    let root = NbtCur::new(&nbt_bytes).parse_root()?;

    if let Some(regions_map) = root.get("Regions").and_then(|v| v.as_compound()) {
        let mut g_min = [i32::MAX; 3];
        let mut g_max = [i32::MIN; 3];
        let mut rnames: Vec<String> = Vec::new();
        let mut keys: Vec<&String> = regions_map.keys().collect();
        keys.sort();
        for rname in keys {
            let Some(rc) = regions_map.get(rname).and_then(|v| v.as_compound()) else {
                continue;
            };
            let pos = rc
                .get("Position")
                .and_then(|v| v.as_compound())
                .map(vec3_from_compound)
                .unwrap_or([0, 0, 0]);
            let sz = rc
                .get("Size")
                .and_then(|v| v.as_compound())
                .map(vec3_from_compound)
                .unwrap_or([0, 0, 0]);
            let (ax, ay, az) = (sz[0].abs(), sz[1].abs(), sz[2].abs());
            if ax == 0 || ay == 0 || az == 0 {
                continue;
            }
            let sx = pos[0] + if sz[0] < 0 { sz[0] + 1 } else { 0 };
            let sy = pos[1] + if sz[1] < 0 { sz[1] + 1 } else { 0 };
            let sz0 = pos[2] + if sz[2] < 0 { sz[2] + 1 } else { 0 };
            g_min[0] = g_min[0].min(sx);
            g_min[1] = g_min[1].min(sy);
            g_min[2] = g_min[2].min(sz0);
            g_max[0] = g_max[0].max(sx + ax - 1);
            g_max[1] = g_max[1].max(sy + ay - 1);
            g_max[2] = g_max[2].max(sz0 + az - 1);
            rnames.push(rname.clone());
        }
        if rnames.is_empty() {
            return Err("Litematic has no valid regions".into());
        }
        let lit_ver = root.get("Version").and_then(|v| v.as_i32()).unwrap_or(6);
        return Ok(SchematicHeaderInfo {
            source: source_name.to_string(),
            format: if lit_ver >= 7 {
                "litematic_v7".to_string()
            } else {
                "litematic".to_string()
            },
            size: [
                g_max[0] - g_min[0] + 1,
                g_max[1] - g_min[1] + 1,
                g_max[2] - g_min[2] + 1,
            ],
            regions: rnames,
        });
    }

    if let Some(sz_list) = root.get("size").and_then(|v| v.as_list())
        && root.contains_key("blocks")
        && (root.contains_key("palette") || root.contains_key("palettes"))
    {
        let sw = sz_list.first().and_then(|v| v.as_i32()).unwrap_or(1).max(1);
        let sh = sz_list.get(1).and_then(|v| v.as_i32()).unwrap_or(1).max(1);
        let sd = sz_list.get(2).and_then(|v| v.as_i32()).unwrap_or(1).max(1);
        return Ok(SchematicHeaderInfo {
            source: source_name.to_string(),
            format: "vanilla_structure_nbt".to_string(),
            size: [sw, sh, sd],
            regions: vec!["Structure".to_string()],
        });
    }

    let body = root
        .get("Schematic")
        .and_then(|v| v.as_compound())
        .unwrap_or(&root);
    let sw = body
        .get("Width")
        .and_then(|v| v.as_i32())
        .ok_or("Missing schematic Width")?;
    let sh = body
        .get("Height")
        .and_then(|v| v.as_i32())
        .ok_or("Missing schematic Height")?;
    let sd = body
        .get("Length")
        .and_then(|v| v.as_i32())
        .ok_or("Missing schematic Length")?;
    let fmt = if body.get("Blocks").and_then(|v| v.as_compound()).is_some() {
        "sponge_schem_v3"
    } else if body.contains_key("Palette") {
        "sponge_schem_v2"
    } else {
        "legacy_schematic"
    };
    Ok(SchematicHeaderInfo {
        source: source_name.to_string(),
        format: fmt.to_string(),
        size: [sw.max(1), sh.max(1), sd.max(1)],
        regions: vec![fmt.to_string()],
    })
}

#[derive(Debug, Clone)]
pub struct ImportOptions {
    pub offset: [i32; 3],
    pub crop: Option<[i32; 4]>, // [min_x, max_x, min_z, max_z]
    pub clear_first: bool,
    pub rotate_y: i32, // 0, 90, 180, 270 (clockwise around +Y)
    pub mirror_x: bool,
    pub mirror_z: bool,
    pub skip_air: bool,
    pub region: Option<String>, // optional named region filter for .litematic
}

impl Default for ImportOptions {
    fn default() -> Self {
        Self {
            offset: [0, 0, 0],
            crop: None,
            clear_first: false,
            rotate_y: 0,
            mirror_x: false,
            mirror_z: false,
            skip_air: true,
            region: None,
        }
    }
}

/// Apply compact OVOX binary voxel stream directly into live Ouranix World in milliseconds!
pub const MAX_OVOX_BOX_VOXELS: u64 = 32_000_000;

/// Pre-parsed, volume-validated OVOX stream that can be decoded completely off-lock
/// inside `spawn_blocking` before acquiring `world.write()`.
pub struct ParsedOvox {
    pub palette: Vec<String>,
    pub boxes: Vec<([i32; 6], u16)>,
    pub voxels: Vec<([i32; 3], u16)>,
}

pub fn parse_ovox_bytes(data: &[u8]) -> Result<ParsedOvox, String> {
    if data.len() < 12 || &data[0..4] != b"OVOX" {
        return Err("Invalid OVOX header (expected magic 'OVOX')".to_string());
    }
    let mut off = 4usize;

    let read_u16 = |buf: &[u8], o: &mut usize| -> Result<u16, String> {
        if *o + 2 > buf.len() {
            return Err("Unexpected EOF reading u16".to_string());
        }
        let v = u16::from_le_bytes([buf[*o], buf[*o + 1]]);
        *o += 2;
        Ok(v)
    };
    let read_u32 = |buf: &[u8], o: &mut usize| -> Result<u32, String> {
        if *o + 4 > buf.len() {
            return Err("Unexpected EOF reading u32".to_string());
        }
        let v = u32::from_le_bytes([buf[*o], buf[*o + 1], buf[*o + 2], buf[*o + 3]]);
        *o += 4;
        Ok(v)
    };
    let read_i32 = |buf: &[u8], o: &mut usize| -> Result<i32, String> {
        if *o + 4 > buf.len() {
            return Err("Unexpected EOF reading i32".to_string());
        }
        let v = i32::from_le_bytes([buf[*o], buf[*o + 1], buf[*o + 2], buf[*o + 3]]);
        *o += 4;
        Ok(v)
    };

    let pal_count = read_u32(data, &mut off)? as usize;
    if pal_count > 65_536 {
        return Err(format!(
            "OVOX palette too large: {} entries (max 65536)",
            pal_count
        ));
    }
    let mut palette: Vec<String> = Vec::with_capacity(pal_count);
    for _ in 0..pal_count {
        let slen = read_u16(data, &mut off)? as usize;
        if off + slen > data.len() {
            return Err("Unexpected EOF reading palette string".to_string());
        }
        let s = std::str::from_utf8(&data[off..off + slen])
            .map_err(|e| format!("Invalid UTF-8 palette string: {}", e))?;
        off += slen;
        palette.push(s.to_string());
    }

    let box_count = read_u32(data, &mut off)? as usize;
    let boxes_start = off;
    let boxes_bytes = box_count.checked_mul(26).ok_or("box_count overflow")?;
    if boxes_start + boxes_bytes + 4 > data.len() {
        return Err("Truncated OVOX box section".to_string());
    }
    off = boxes_start + boxes_bytes;
    let voxel_count = read_u32(data, &mut off)? as usize;
    let voxels_start = off;
    let voxels_bytes = voxel_count.checked_mul(14).ok_or("voxel_count overflow")?;
    if voxels_start + voxels_bytes > data.len() {
        return Err("Truncated OVOX voxel section".to_string());
    }

    let mut boxes = Vec::with_capacity(box_count);
    let mut cum_box_voxels: u64 = 0;
    let mut bo = boxes_start;
    for i in 0..box_count {
        let x0 = read_i32(data, &mut bo)?;
        let y0 = read_i32(data, &mut bo)?;
        let z0 = read_i32(data, &mut bo)?;
        let x1 = read_i32(data, &mut bo)?;
        let y1 = read_i32(data, &mut bo)?;
        let z1 = read_i32(data, &mut bo)?;
        let pi = read_u16(data, &mut bo)?;
        let (xa, xb) = (x0.min(x1), x0.max(x1));
        let (ya, yb) = (y0.min(y1), y0.max(y1));
        let (za, zb) = (z0.min(z1), z0.max(z1));
        let dx = (xb as i64 - xa as i64 + 1) as u64;
        let dy = (yb as i64 - ya as i64 + 1) as u64;
        let dz = (zb as i64 - za as i64 + 1) as u64;
        let vol = dx.saturating_mul(dy).saturating_mul(dz);
        cum_box_voxels = cum_box_voxels.saturating_add(vol);
        if cum_box_voxels > MAX_OVOX_BOX_VOXELS {
            return Err(format!(
                "OVOX box #{} cumulative volume {} exceeds safety cap of {} voxels",
                i, cum_box_voxels, MAX_OVOX_BOX_VOXELS
            ));
        }
        boxes.push(([xa, ya, za, xb, yb, zb], pi));
    }

    let mut voxels = Vec::with_capacity(voxel_count);
    let mut vo = voxels_start;
    for _ in 0..voxel_count {
        let x = read_i32(data, &mut vo)?;
        let y = read_i32(data, &mut vo)?;
        let z = read_i32(data, &mut vo)?;
        let pi = read_u16(data, &mut vo)?;
        voxels.push(([x, y, z], pi));
    }

    Ok(ParsedOvox {
        palette,
        boxes,
        voxels,
    })
}

pub fn apply_parsed_ovox(
    world: &mut World,
    parsed: &ParsedOvox,
    label: &str,
) -> (VoxelBinReport, HashSet<(i32, i32)>) {
    let t0 = Instant::now();
    let local_to_world: Vec<u16> = parsed
        .palette
        .iter()
        .map(|s| world.palette.get_or_insert(s))
        .collect();

    let expect_massive = parsed.boxes.len() > 24 || parsed.voxels.len() > 80_000;
    world.begin_tx(label, expect_massive);

    for &([xa, ya, za, xb, yb, zb], pi) in &parsed.boxes {
        let bid = *local_to_world.get(pi as usize).unwrap_or(&0);
        for y in ya..=yb {
            for z in za..=zb {
                for x in xa..=xb {
                    world.set_id(x, y, z, bid);
                }
            }
        }
    }

    for &([x, y, z], pi) in &parsed.voxels {
        let bid = *local_to_world.get(pi as usize).unwrap_or(&0);
        world.set_id(x, y, z, bid);
    }

    let dirty = world.commit_tx();
    let rep = VoxelBinReport {
        palette_entries: parsed.palette.len(),
        boxes_applied: parsed.boxes.len(),
        voxels_applied: parsed.voxels.len(),
        dirty_chunks: dirty.len(),
        elapsed_ms: t0.elapsed().as_millis() as u64,
    };
    (rep, dirty)
}

pub fn apply_ovox_bytes(
    world: &mut World,
    data: &[u8],
    label: &str,
) -> Result<(VoxelBinReport, HashSet<(i32, i32)>), String> {
    let parsed = parse_ovox_bytes(data)?;
    Ok(apply_parsed_ovox(world, &parsed, label))
}

// ============================================================================
// Pure-Rust Lightweight Big-Endian NBT Reader
// (Supports Anvil .mca, Litematica .litematic, Sponge .schem v2/v3,
//  Legacy MCEdit .schematic, and Vanilla Structure .nbt)
// ============================================================================
#[derive(Debug)]
enum NbtVal {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<u8>),
    String(String),
    List(u8, Vec<NbtVal>),
    Compound(HashMap<String, NbtVal>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

impl NbtVal {
    fn as_compound(&self) -> Option<&HashMap<String, NbtVal>> {
        match self {
            NbtVal::Compound(m) => Some(m),
            _ => None,
        }
    }
    fn as_list(&self) -> Option<&Vec<NbtVal>> {
        match self {
            NbtVal::List(_, v) => Some(v),
            _ => None,
        }
    }
    fn as_str(&self) -> Option<&str> {
        match self {
            NbtVal::String(s) => Some(s.as_str()),
            _ => None,
        }
    }
    fn as_i32(&self) -> Option<i32> {
        match self {
            NbtVal::Byte(v) => Some(*v as i32),
            NbtVal::Short(v) => Some(*v as i32),
            NbtVal::Int(v) => Some(*v),
            NbtVal::Long(v) => Some(*v as i32),
            _ => None,
        }
    }
    fn as_f32(&self) -> Option<f32> {
        match self {
            NbtVal::Float(v) => Some(*v),
            NbtVal::Double(v) => Some(*v as f32),
            NbtVal::Int(v) => Some(*v as f32),
            NbtVal::Short(v) => Some(*v as f32),
            NbtVal::Byte(v) => Some(*v as f32),
            _ => None,
        }
    }
    fn as_f64(&self) -> Option<f64> {
        match self {
            NbtVal::Double(v) => Some(*v),
            NbtVal::Float(v) => Some(*v as f64),
            NbtVal::Int(v) => Some(*v as f64),
            NbtVal::Long(v) => Some(*v as f64),
            _ => None,
        }
    }
    fn as_byte_array(&self) -> Option<&[u8]> {
        match self {
            NbtVal::ByteArray(b) => Some(b.as_slice()),
            _ => None,
        }
    }
    fn as_int_array(&self) -> Option<&[i32]> {
        match self {
            NbtVal::IntArray(v) => Some(v.as_slice()),
            _ => None,
        }
    }
    fn as_long_array(&self) -> Option<&[i64]> {
        match self {
            NbtVal::LongArray(v) => Some(v.as_slice()),
            _ => None,
        }
    }
}

use crate::io_guard::{
    MAX_NBT_ARRAY_LEN, MAX_NBT_COMPOUND_KEYS, MAX_NBT_DEPTH, MAX_NBT_LIST_LEN,
    MAX_NBT_TOTAL_ALLOC_BYTES, MAX_NBT_TOTAL_NODES,
};

struct NbtCur<'a> {
    data: &'a [u8],
    pos: usize,
    nodes: usize,
    alloc_bytes: usize,
}

impl<'a> NbtCur<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            nodes: 0,
            alloc_bytes: 0,
        }
    }
    fn charge(&mut self, nodes: usize, bytes: usize) -> Result<(), String> {
        self.nodes = self
            .nodes
            .checked_add(nodes)
            .ok_or_else(|| "NBT node count overflow".to_string())?;
        if self.nodes > MAX_NBT_TOTAL_NODES {
            return Err(format!(
                "NBT exceeded maximum total node budget ({})",
                MAX_NBT_TOTAL_NODES
            ));
        }
        self.alloc_bytes = self
            .alloc_bytes
            .checked_add(bytes)
            .ok_or_else(|| "NBT allocation budget overflow".to_string())?;
        if self.alloc_bytes > MAX_NBT_TOTAL_ALLOC_BYTES {
            return Err(format!(
                "NBT exceeded maximum memory allocation budget ({} MiB)",
                MAX_NBT_TOTAL_ALLOC_BYTES / (1024 * 1024)
            ));
        }
        Ok(())
    }
    fn non_neg_len(&mut self, max_len: usize, kind: &str) -> Result<usize, String> {
        let raw = self.i32()?;
        if raw < 0 {
            return Err(format!("Negative NBT {} length: {}", kind, raw));
        }
        let n = raw as usize;
        if n > max_len {
            return Err(format!(
                "NBT {} length {} exceeds limit ({})",
                kind, n, max_len
            ));
        }
        Ok(n)
    }
    fn advance(&mut self, n: usize) -> Result<(), String> {
        let next = self
            .pos
            .checked_add(n)
            .ok_or_else(|| "NBT offset overflow".to_string())?;
        if next > self.data.len() {
            return Err("NBT EOF".to_string());
        }
        self.pos = next;
        Ok(())
    }
    fn u8(&mut self) -> Result<u8, String> {
        if self.pos >= self.data.len() {
            return Err("NBT EOF".to_string());
        }
        let v = self.data[self.pos];
        self.pos += 1;
        Ok(v)
    }
    fn i16(&mut self) -> Result<i16, String> {
        if self.pos + 2 > self.data.len() {
            return Err("NBT EOF i16".to_string());
        }
        let v = i16::from_be_bytes([self.data[self.pos], self.data[self.pos + 1]]);
        self.pos += 2;
        Ok(v)
    }
    fn u16(&mut self) -> Result<u16, String> {
        Ok(self.i16()? as u16)
    }
    fn i32(&mut self) -> Result<i32, String> {
        if self.pos + 4 > self.data.len() {
            return Err("NBT EOF i32".to_string());
        }
        let v = i32::from_be_bytes([
            self.data[self.pos],
            self.data[self.pos + 1],
            self.data[self.pos + 2],
            self.data[self.pos + 3],
        ]);
        self.pos += 4;
        Ok(v)
    }
    fn i64(&mut self) -> Result<i64, String> {
        if self.pos + 8 > self.data.len() {
            return Err("NBT EOF i64".to_string());
        }
        let mut b = [0u8; 8];
        b.copy_from_slice(&self.data[self.pos..self.pos + 8]);
        self.pos += 8;
        Ok(i64::from_be_bytes(b))
    }
    fn str_raw(&mut self) -> Result<String, String> {
        let len = self.u16()? as usize;
        if self
            .pos
            .checked_add(len)
            .is_none_or(|end| end > self.data.len())
        {
            return Err("NBT EOF string".to_string());
        }
        self.charge(1, len.saturating_add(24))?;
        let s = String::from_utf8_lossy(&self.data[self.pos..self.pos + len]).into_owned();
        self.pos += len;
        Ok(s)
    }
    fn skip_payload(&mut self, tag: u8, depth: u32) -> Result<(), String> {
        if depth > MAX_NBT_DEPTH {
            return Err("NBT nesting depth exceeded".to_string());
        }
        self.charge(1, 0)?;
        match tag {
            0 => Ok(()),
            1 => self.advance(1),
            2 => self.advance(2),
            3 | 5 => self.advance(4),
            4 | 6 => self.advance(8),
            7 => {
                let n = self.non_neg_len(MAX_NBT_ARRAY_LEN, "ByteArray")?;
                self.advance(n)
            }
            8 => {
                let n = self.u16()? as usize;
                self.advance(n)
            }
            9 => {
                let et = self.u8()?;
                let n = self.non_neg_len(MAX_NBT_LIST_LEN, "List")?;
                if et == 0 && n > 0 {
                    return Err("Invalid NBT TAG_End list with non-zero length".to_string());
                }
                for _ in 0..n {
                    self.skip_payload(et, depth + 1)?;
                }
                Ok(())
            }
            10 => {
                let mut keys = 0usize;
                loop {
                    let ct = self.u8()?;
                    if ct == 0 {
                        break;
                    }
                    keys += 1;
                    if keys > MAX_NBT_COMPOUND_KEYS {
                        return Err(format!(
                            "NBT Compound exceeded key limit ({})",
                            MAX_NBT_COMPOUND_KEYS
                        ));
                    }
                    let nlen = self.u16()? as usize;
                    self.advance(nlen)?;
                    self.skip_payload(ct, depth + 1)?;
                }
                Ok(())
            }
            11 => {
                let n = self.non_neg_len(MAX_NBT_ARRAY_LEN / 4, "IntArray")?;
                let bytes = n
                    .checked_mul(4)
                    .ok_or_else(|| "NBT IntArray overflow".to_string())?;
                self.advance(bytes)
            }
            12 => {
                let n = self.non_neg_len(MAX_NBT_ARRAY_LEN / 8, "LongArray")?;
                let bytes = n
                    .checked_mul(8)
                    .ok_or_else(|| "NBT LongArray overflow".to_string())?;
                self.advance(bytes)
            }
            _ => Err(format!("Unknown NBT tag {}", tag)),
        }
    }
    fn read_payload(&mut self, tag: u8, depth: u32) -> Result<NbtVal, String> {
        if depth > MAX_NBT_DEPTH {
            return Err("NBT nesting depth exceeded".to_string());
        }
        self.charge(1, std::mem::size_of::<NbtVal>())?;
        match tag {
            1 => Ok(NbtVal::Byte(self.u8()? as i8)),
            2 => Ok(NbtVal::Short(self.i16()?)),
            3 => Ok(NbtVal::Int(self.i32()?)),
            4 => Ok(NbtVal::Long(self.i64()?)),
            5 => Ok(NbtVal::Float(f32::from_bits(self.i32()? as u32))),
            6 => Ok(NbtVal::Double(f64::from_bits(self.i64()? as u64))),
            7 => {
                let n = self.non_neg_len(MAX_NBT_ARRAY_LEN, "ByteArray")?;
                if self
                    .pos
                    .checked_add(n)
                    .is_none_or(|end| end > self.data.len())
                {
                    return Err("NBT EOF bytearray".to_string());
                }
                self.charge(0, n)?;
                let v = self.data[self.pos..self.pos + n].to_vec();
                self.pos += n;
                Ok(NbtVal::ByteArray(v))
            }
            8 => Ok(NbtVal::String(self.str_raw()?)),
            9 => {
                let et = self.u8()?;
                let n = self.non_neg_len(MAX_NBT_LIST_LEN, "List")?;
                if et == 0 && n > 0 {
                    return Err("Invalid NBT TAG_End list with non-zero length".to_string());
                }
                let mut out = Vec::with_capacity(n.min(4096));
                for _ in 0..n {
                    out.push(self.read_payload(et, depth + 1)?);
                }
                Ok(NbtVal::List(et, out))
            }
            10 => {
                let mut map = HashMap::new();
                loop {
                    let ct = self.u8()?;
                    if ct == 0 {
                        break;
                    }
                    if map.len() >= MAX_NBT_COMPOUND_KEYS {
                        return Err(format!(
                            "NBT Compound exceeded key limit ({})",
                            MAX_NBT_COMPOUND_KEYS
                        ));
                    }
                    let name = self.str_raw()?;
                    if matches!(
                        name.as_str(),
                        "BlockLight"
                            | "SkyLight"
                            | "Heightmaps"
                            | "fluid_ticks"
                            | "block_ticks"
                            | "structures"
                            | "PostProcessing"
                            | "PendingBlockTicks"
                            | "PendingFluidTicks"
                            | "PreviewImageData"
                    ) {
                        self.skip_payload(ct, depth + 1)?;
                    } else {
                        let val = self.read_payload(ct, depth + 1)?;
                        map.insert(name, val);
                    }
                }
                Ok(NbtVal::Compound(map))
            }
            11 => {
                let n = self.non_neg_len(MAX_NBT_ARRAY_LEN / 4, "IntArray")?;
                let bytes = n
                    .checked_mul(4)
                    .ok_or_else(|| "NBT IntArray overflow".to_string())?;
                if self
                    .pos
                    .checked_add(bytes)
                    .is_none_or(|end| end > self.data.len())
                {
                    return Err("NBT EOF IntArray".to_string());
                }
                self.charge(0, bytes)?;
                let mut v = Vec::with_capacity(n.min(4096));
                for _ in 0..n {
                    v.push(self.i32()?);
                }
                Ok(NbtVal::IntArray(v))
            }
            12 => {
                let n = self.non_neg_len(MAX_NBT_ARRAY_LEN / 8, "LongArray")?;
                let bytes = n
                    .checked_mul(8)
                    .ok_or_else(|| "NBT LongArray overflow".to_string())?;
                if self
                    .pos
                    .checked_add(bytes)
                    .is_none_or(|end| end > self.data.len())
                {
                    return Err("NBT EOF LongArray".to_string());
                }
                self.charge(0, bytes)?;
                let mut v = Vec::with_capacity(n.min(4096));
                for _ in 0..n {
                    v.push(self.i64()?);
                }
                Ok(NbtVal::LongArray(v))
            }
            _ => Err(format!("Unknown NBT tag {}", tag)),
        }
    }
    fn parse_root(&mut self) -> Result<HashMap<String, NbtVal>, String> {
        let root_tag = self.u8()?;
        if root_tag != 10 {
            return Err(format!("Expected root NBT compound (10), got {}", root_tag));
        }
        let _root_name = self.str_raw()?;
        match self.read_payload(10, 0)? {
            NbtVal::Compound(m) => Ok(m),
            _ => Err("Root is not compound".to_string()),
        }
    }
}

fn decompress_nbt_auto(raw: &[u8]) -> Result<Vec<u8>, String> {
    if raw.len() >= 2 && raw[0] == 0x1F && raw[1] == 0x8B {
        crate::io_guard::read_gzip_bounded(
            raw,
            crate::io_guard::MAX_DECOMPRESSED_NBT_BYTES,
            "NBT gzip stream",
        )
    } else if raw.len() >= 2 && raw[0] == 0x78 && matches!(raw[1], 0x01 | 0x5E | 0x9C | 0xDA) {
        crate::io_guard::read_zlib_bounded(
            raw,
            crate::io_guard::MAX_DECOMPRESSED_NBT_BYTES,
            "NBT zlib stream",
        )
    } else if (raw.len() as u64) > crate::io_guard::MAX_DECOMPRESSED_NBT_BYTES {
        Err(format!(
            "Uncompressed NBT payload exceeded maximum allowed size ({} MiB limit)",
            crate::io_guard::MAX_DECOMPRESSED_NBT_BYTES / (1024 * 1024)
        ))
    } else {
        Ok(raw.to_vec())
    }
}

fn palette_entry_to_spec(entry: &HashMap<String, NbtVal>) -> String {
    let name = entry
        .get("Name")
        .and_then(|v| v.as_str())
        .unwrap_or("minecraft:air");
    if let Some(props) = entry.get("Properties").and_then(|v| v.as_compound())
        && !props.is_empty()
    {
        let mut kvs: Vec<(&str, &str)> = props
            .iter()
            .filter_map(|(k, v)| v.as_str().map(|s| (k.as_str(), s)))
            .collect();
        kvs.sort_by_key(|&(k, _)| k);
        let joined: Vec<String> = kvs
            .into_iter()
            .map(|(k, v)| format!("{}={}", k, v))
            .collect();
        return format!("{}[{}]", name, joined.join(","));
    }
    name.to_string()
}

pub fn decode_varints(data: &[u8], expected: usize) -> Vec<u32> {
    let mut out = Vec::with_capacity(expected.min(4_000_000));
    let mut i = 0usize;
    while i < data.len() && out.len() < expected {
        let mut val: u32 = 0;
        let mut shift = 0u32;
        loop {
            if i >= data.len() {
                break;
            }
            let b = data[i];
            i += 1;
            val |= ((b & 0x7F) as u32) << shift;
            if (b & 0x80) == 0 {
                break;
            }
            shift += 7;
            if shift >= 32 {
                break;
            }
        }
        out.push(val);
    }
    out
}

/// Unpack a Litematica cross-`u64` bit-packed `BlockStates` long array into `count` palette indices.
pub fn unpack_litematica_block_states(longs: &[i64], bits: usize, count: usize) -> Vec<u32> {
    if bits == 0 || bits > 31 || count == 0 || longs.is_empty() {
        return Vec::new();
    }
    let mask = (1u64 << bits) - 1;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let start_bit = i * bits;
        let li = start_bit >> 6;
        let bo = start_bit & 63;
        if li >= longs.len() {
            break;
        }
        let mut val = (longs[li] as u64) >> bo;
        if bo + bits > 64 && li + 1 < longs.len() {
            val |= (longs[li + 1] as u64) << (64 - bo);
        }
        out.push((val & mask) as u32);
    }
    out
}

// ============================================================================
// Blockstate Orientation Transform (Mirror X/Z + Clockwise Y Rotation 0/90/180/270)
// ============================================================================
pub fn transform_block_spec(spec: &str, turns_cw: i32, mirror_x: bool, mirror_z: bool) -> String {
    let t = turns_cw.rem_euclid(4);
    if t == 0 && !mirror_x && !mirror_z {
        return spec.to_string();
    }
    let Some(idx) = spec.find('[') else {
        return spec.to_string();
    };
    let head = &spec[..idx];
    let inner = spec[idx + 1..].trim_end_matches(']');

    let mut props: Vec<(String, String)> = Vec::new();
    for kv in inner.split(',') {
        if let Some(eq) = kv.find('=') {
            props.push((kv[..eq].trim().to_string(), kv[eq + 1..].trim().to_string()));
        }
    }

    let flip_handedness = mirror_x ^ mirror_z;

    let map_dir_mirror = |d: &str| -> String {
        let mut cur = d;
        if mirror_x {
            cur = match cur {
                "east" => "west",
                "west" => "east",
                other => other,
            };
        }
        if mirror_z {
            cur = match cur {
                "north" => "south",
                "south" => "north",
                other => other,
            };
        }
        cur.to_string()
    };

    let rot_dir_cw = |d: &str, k: i32| -> String {
        let mut cur = d;
        for _ in 0..k {
            cur = match cur {
                "north" => "east",
                "east" => "south",
                "south" => "west",
                "west" => "north",
                other => return other.to_string(),
            };
        }
        cur.to_string()
    };

    let map_key_dir = |k: &str| -> String {
        let m = map_dir_mirror(k);
        rot_dir_cw(&m, t)
    };

    let mut out_props: Vec<(String, String)> = Vec::with_capacity(props.len());
    for (k, v) in props {
        match k.as_str() {
            "facing" => {
                let m = map_dir_mirror(&v);
                out_props.push((k, rot_dir_cw(&m, t)));
            }
            "axis" => {
                let nv = if t % 2 == 1 {
                    match v.as_str() {
                        "x" => "z".to_string(),
                        "z" => "x".to_string(),
                        _ => v,
                    }
                } else {
                    v
                };
                out_props.push((k, nv));
            }
            "north" | "east" | "south" | "west" => {
                out_props.push((map_key_dir(&k), v));
            }
            "rotation" => {
                if let Ok(mut r) = v.parse::<i32>() {
                    if mirror_x {
                        r = (16 - r).rem_euclid(16);
                    }
                    if mirror_z {
                        r = (8 - r).rem_euclid(16);
                    }
                    r = (r + t * 4).rem_euclid(16);
                    out_props.push((k, r.to_string()));
                } else {
                    out_props.push((k, v));
                }
            }
            "hinge" if flip_handedness => {
                let nv = match v.as_str() {
                    "left" => "right".to_string(),
                    "right" => "left".to_string(),
                    _ => v,
                };
                out_props.push((k, nv));
            }
            "shape" => {
                let nv = if let Some(rest) = v.strip_prefix("ascending_") {
                    format!("ascending_{}", map_key_dir(rest))
                } else if matches!(
                    v.as_str(),
                    "north_east" | "north_west" | "south_east" | "south_west"
                ) {
                    let (a, b) = v.split_once('_').unwrap_or(("north", "east"));
                    let ta = map_key_dir(a);
                    let tb = map_key_dir(b);
                    let ns = if ta == "north" || ta == "south" {
                        ta.as_str()
                    } else {
                        tb.as_str()
                    };
                    let ew = if ta == "east" || ta == "west" {
                        ta.as_str()
                    } else {
                        tb.as_str()
                    };
                    format!("{ns}_{ew}")
                } else if matches!(v.as_str(), "north_south" | "east_west") && t % 2 == 1 {
                    if v == "north_south" {
                        "east_west".to_string()
                    } else {
                        "north_south".to_string()
                    }
                } else if flip_handedness {
                    match v.as_str() {
                        "inner_left" => "inner_right".to_string(),
                        "inner_right" => "inner_left".to_string(),
                        "outer_left" => "outer_right".to_string(),
                        "outer_right" => "outer_left".to_string(),
                        _ => v,
                    }
                } else {
                    v
                };
                out_props.push((k, nv));
            }
            _ => out_props.push((k, v)),
        }
    }

    out_props.sort_by(|a, b| a.0.cmp(&b.0));
    let joined: Vec<String> = out_props
        .into_iter()
        .map(|(k, v)| format!("{}={}", k, v))
        .collect();
    format!("{}[{}]", head, joined.join(","))
}

#[inline]
pub fn transform_local_xz(
    x: i32,
    z: i32,
    w: i32,
    d: i32,
    turns_cw: i32,
    mirror_x: bool,
    mirror_z: bool,
) -> (i32, i32) {
    let mx = if mirror_x { w - 1 - x } else { x };
    let mz = if mirror_z { d - 1 - z } else { z };
    match turns_cw.rem_euclid(4) {
        1 => (d - 1 - mz, mx),
        2 => (w - 1 - mx, d - 1 - mz),
        3 => (mz, w - 1 - mx),
        _ => (mx, mz),
    }
}

fn ensure_world_y_bounds(world: &mut World, min_y: i32, max_y: i32) {
    if max_y > world.max_y_limit {
        let span = (((max_y + 16) - world.min_y_limit + 15) / 16) * 16;
        world.max_y_limit = world.min_y_limit + span - 1;
    }
    if min_y < world.min_y_limit {
        world.min_y_limit = min_y.div_euclid(16) * 16;
    }
}

// ============================================================================
// Lossless Block Entity, Display Entity & Biome Import Helpers (MC 1.20.1–1.21.11)
// ============================================================================
fn decode_nbt_text(val: &NbtVal) -> (String, Option<String>, bool) {
    match val {
        NbtVal::String(s) => {
            let trimmed = s.trim();
            if trimmed.starts_with('{') && trimmed.ends_with('}') {
                if let Ok(jv) = serde_json::from_str::<serde_json::Value>(trimmed) {
                    let txt = jv
                        .get("text")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string();
                    let col = jv
                        .get("color")
                        .and_then(|x| x.as_str())
                        .map(|x| x.to_string());
                    let bold = jv.get("bold").and_then(|x| x.as_bool()).unwrap_or(false);
                    return (txt, col, bold);
                }
            } else if trimmed.starts_with('"')
                && trimmed.ends_with('"')
                && trimmed.len() >= 2
                && let Ok(unq) = serde_json::from_str::<String>(trimmed)
            {
                return (unq, None, false);
            }
            (s.clone(), None, false)
        }
        NbtVal::Compound(c) => {
            let txt = c
                .get("text")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let col = c
                .get("color")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let bold = c.get("bold").and_then(|v| v.as_i32()).unwrap_or(0) != 0;
            (txt, col, bold)
        }
        _ => (String::new(), None, false),
    }
}

fn legacy_banner_code_to_pattern(code: &str) -> String {
    match code {
        "bs" => "stripe_bottom",
        "ts" => "stripe_top",
        "ls" => "stripe_left",
        "rs" => "stripe_right",
        "cs" => "stripe_center",
        "ms" => "stripe_middle",
        "drs" => "stripe_downright",
        "dls" => "stripe_downleft",
        "ss" => "small_stripes",
        "cr" => "cross",
        "sc" => "straight_cross",
        "ld" => "diagonal_left",
        "rd" => "diagonal_right",
        "lud" => "diagonal_up_left",
        "rud" => "diagonal_up_right",
        "vh" => "half_vertical",
        "vhr" => "half_vertical_right",
        "hh" => "half_horizontal",
        "hhb" => "half_horizontal_bottom",
        "bl" => "square_bottom_left",
        "br" => "square_bottom_right",
        "tl" => "square_top_left",
        "tr" => "square_top_right",
        "bt" => "triangle_bottom",
        "tt" => "triangle_top",
        "bts" => "triangles_bottom",
        "tts" => "triangles_top",
        "mc" => "circle",
        "mr" => "rhombus",
        "bo" => "border",
        "cbo" => "curly_border",
        "bri" => "bricks",
        "gra" => "gradient",
        "gru" => "gradient_up",
        "cre" => "creeper",
        "sku" => "skull",
        "flo" => "flower",
        "moj" => "mojang",
        "glb" => "globe",
        "pig" => "piglin",
        other => other,
    }
    .to_string()
}

fn nbt_val_to_raw(v: &NbtVal) -> RawNbtValue {
    match v {
        NbtVal::Byte(x) => RawNbtValue::Byte(*x),
        NbtVal::Short(x) => RawNbtValue::Short(*x),
        NbtVal::Int(x) => RawNbtValue::Int(*x),
        NbtVal::Long(x) => RawNbtValue::Long(*x),
        NbtVal::Float(x) => RawNbtValue::Float(*x),
        NbtVal::Double(x) => RawNbtValue::Double(*x),
        NbtVal::ByteArray(b) => RawNbtValue::ByteArray(b.clone()),
        NbtVal::String(s) => RawNbtValue::String(s.clone()),
        NbtVal::List(et, items) => {
            RawNbtValue::List(*et, items.iter().map(nbt_val_to_raw).collect())
        }
        NbtVal::Compound(map) => {
            let mut out = BTreeMap::new();
            for (k, val) in map {
                out.insert(k.clone(), nbt_val_to_raw(val));
            }
            RawNbtValue::Compound(out)
        }
        NbtVal::IntArray(a) => RawNbtValue::IntArray(a.clone()),
        NbtVal::LongArray(a) => RawNbtValue::LongArray(a.clone()),
    }
}

fn extract_raw_be_fields(data: &HashMap<String, NbtVal>) -> BTreeMap<String, RawNbtValue> {
    let mut out = BTreeMap::new();
    for (k, v) in data {
        if matches!(
            k.as_str(),
            "x" | "y" | "z" | "id" | "Id" | "Pos" | "keepPacked"
        ) {
            continue;
        }
        out.insert(k.clone(), nbt_val_to_raw(v));
    }
    out
}

/// Transform Create / Copycats+ inner `Material` blockstates and directional `material_data`
/// sub-part keys (compass faces, octant corners like `top_north_east`, and `left`/`right` halves)
/// whenever a schematic is mirrored or rotated on import!
fn transform_copycat_data(be: &mut BlockEntityData, turns_cw: i32, mirror_x: bool, mirror_z: bool) {
    let t = turns_cw.rem_euclid(4);
    if t == 0 && !mirror_x && !mirror_z {
        return;
    }
    let Some(ref mut cc) = be.copycat else {
        return;
    };
    if let Some(ref mut mat) = cc.material {
        *mat = transform_block_spec(mat, t, mirror_x, mirror_z);
    }
    if cc.material_data.is_empty() {
        return;
    }
    let flip_handedness = mirror_x ^ mirror_z;
    let map_cardinal = |d: &str| -> &'static str {
        let mut cur = match d {
            "east" if mirror_x => "west",
            "west" if mirror_x => "east",
            other => other,
        };
        cur = match cur {
            "north" if mirror_z => "south",
            "south" if mirror_z => "north",
            other => other,
        };
        for _ in 0..t {
            cur = match cur {
                "north" => "east",
                "east" => "south",
                "south" => "west",
                "west" => "north",
                other => other,
            };
        }
        match cur {
            "north" => "north",
            "east" => "east",
            "south" => "south",
            "west" => "west",
            _ => "",
        }
    };
    let transform_part_key = |key: &str| -> String {
        if matches!(key, "north" | "south" | "east" | "west") {
            return map_cardinal(key).to_string();
        }
        if flip_handedness && matches!(key, "left" | "right") {
            return if key == "left" {
                "right".to_string()
            } else {
                "left".to_string()
            };
        }
        // Copycats+ `copycat_byte` octant keys: `{top|bottom}_{north|south}_{east|west}`
        let parts: Vec<&str> = key.split('_').collect();
        if parts.len() == 3
            && matches!(parts[0], "top" | "bottom")
            && matches!(parts[1], "north" | "south")
            && matches!(parts[2], "east" | "west")
        {
            let a = map_cardinal(parts[1]);
            let b = map_cardinal(parts[2]);
            let ns = if a == "north" || a == "south" { a } else { b };
            let ew = if a == "east" || a == "west" { a } else { b };
            return format!("{}_{}_{}", parts[0], ns, ew);
        }
        key.to_string()
    };

    let old_map = std::mem::take(&mut cc.material_data);
    for (k, mut sub) in old_map {
        sub.material = transform_block_spec(&sub.material, t, mirror_x, mirror_z);
        cc.material_data.insert(transform_part_key(&k), sub);
    }
}

/// Parse a BlockEntity compound into `BlockEntityData`.
/// Returns `(Some(data), is_unknown_raw_passthrough)` so known vanilla/copycat BEs keep structured
/// fields AND unknown/modded/unstructured BEs preserve their full raw NBT losslessly instead of
/// being silently dropped!
fn parse_block_entity_fields(
    be_id: &str,
    data: &HashMap<String, NbtVal>,
) -> (Option<BlockEntityData>, bool) {
    let short_id = be_id.strip_prefix("minecraft:").unwrap_or(be_id);
    let custom_name = data
        .get("CustomName")
        .map(|v| decode_nbt_text(v).0)
        .filter(|s| !s.is_empty());

    let mut front_lines = Vec::new();
    let mut back_lines = Vec::new();
    let mut text_color = String::new();
    let mut glowing = false;
    let mut patterns = Vec::new();
    let mut items = Vec::new();
    let mut skull: Option<crate::custom_heads::SkullProfileData> = None;
    let mut align_items_to_bottom = false;
    let mut copycat: Option<crate::world::CopycatData> = None;

    let parse_nbt_state = |comp: &HashMap<String, NbtVal>| -> Option<String> {
        let name = comp.get("Name").and_then(|v| v.as_str())?.trim();
        if name.is_empty() {
            return None;
        }
        if let Some(props) = comp.get("Properties").and_then(|v| v.as_compound()) {
            let mut pairs: Vec<(&String, String)> = props
                .iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k, s.to_string())))
                .collect();
            pairs.sort_by(|a, b| a.0.cmp(b.0));
            if !pairs.is_empty() {
                let pstr = pairs
                    .into_iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join(",");
                return Some(format!("{name}[{pstr}]"));
            }
        }
        Some(name.to_string())
    };
    let parse_nbt_item = |comp: &HashMap<String, NbtVal>| -> Option<String> {
        comp.get("id")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
    };

    match short_id {
        "sign" | "hanging_sign" => {
            if let Some(ft) = data.get("front_text").and_then(|v| v.as_compound()) {
                if let Some(col) = ft.get("color").and_then(|v| v.as_str()) {
                    text_color = col.to_string();
                }
                glowing = ft
                    .get("has_glowing_text")
                    .and_then(|v| v.as_i32())
                    .unwrap_or(0)
                    != 0;
                if let Some(msgs) = ft.get("messages").and_then(|v| v.as_list()) {
                    for m in msgs.iter().take(4) {
                        front_lines.push(decode_nbt_text(m).0);
                    }
                }
            }
            if let Some(bt) = data.get("back_text").and_then(|v| v.as_compound())
                && let Some(msgs) = bt.get("messages").and_then(|v| v.as_list())
            {
                for m in msgs.iter().take(4) {
                    back_lines.push(decode_nbt_text(m).0);
                }
            }
        }
        "banner" => {
            if let Some(plist) = data.get("patterns").and_then(|v| v.as_list()) {
                for p in plist {
                    if let Some(pc) = p.as_compound() {
                        let pat = pc.get("pattern").and_then(|v| v.as_str()).unwrap_or("");
                        let col = pc.get("color").and_then(|v| v.as_str()).unwrap_or("white");
                        if !pat.is_empty() {
                            patterns.push(BannerPattern {
                                pattern: pat.strip_prefix("minecraft:").unwrap_or(pat).to_string(),
                                color: col.to_string(),
                            });
                        }
                    }
                }
            } else if let Some(plist) = data.get("Patterns").and_then(|v| v.as_list()) {
                for p in plist {
                    if let Some(pc) = p.as_compound() {
                        let pat = pc.get("Pattern").and_then(|v| v.as_str()).unwrap_or("");
                        let col_idx = pc
                            .get("Color")
                            .and_then(|v| v.as_i32())
                            .unwrap_or(0)
                            .clamp(0, 15) as usize;
                        if !pat.is_empty() {
                            patterns.push(BannerPattern {
                                pattern: legacy_banner_code_to_pattern(pat),
                                color: DYE_COLORS[col_idx].to_string(),
                            });
                        }
                    }
                }
            }
        }
        "chest" | "trapped_chest" | "barrel" | "chiseled_bookshelf" | "shelf" => {
            if short_id == "shelf" {
                align_items_to_bottom = data
                    .get("align_items_to_bottom")
                    .and_then(|v| v.as_i32())
                    .unwrap_or(0)
                    != 0;
            }
            if let Some(ilist) = data.get("Items").and_then(|v| v.as_list()) {
                for it in ilist {
                    if let Some(ic) = it.as_compound() {
                        let id = ic.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        let slot = ic.get("Slot").and_then(|v| v.as_i32()).unwrap_or(0) as i8;
                        let count = ic
                            .get("count")
                            .or_else(|| ic.get("Count"))
                            .and_then(|v| v.as_i32())
                            .unwrap_or(1)
                            .max(1);
                        if !id.is_empty() {
                            items.push(SlotItem {
                                slot,
                                id: id.to_string(),
                                count,
                            });
                        }
                    }
                }
            }
        }
        "skull" => {
            let note_block_sound = data
                .get("note_block_sound")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .filter(|s| !s.is_empty());
            let mut sp = crate::custom_heads::SkullProfileData {
                note_block_sound,
                ..Default::default()
            };
            if let Some(prof) = data.get("profile").and_then(|v| v.as_compound()) {
                sp.player_name = prof
                    .get("name")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                if let Some(id_arr) = prof.get("id").and_then(|v| v.as_int_array())
                    && id_arr.len() == 4
                {
                    sp.uuid = [id_arr[0], id_arr[1], id_arr[2], id_arr[3]];
                }
                if let Some(props) = prof.get("properties").and_then(|v| v.as_list()) {
                    for pr in props {
                        if let Some(pc) = pr.as_compound()
                            && pc.get("name").and_then(|v| v.as_str()) == Some("textures")
                            && let Some(val) = pc.get("value").and_then(|v| v.as_str())
                        {
                            sp.texture_value = Some(val.to_string());
                        }
                    }
                }
            } else if let Some(owner) = data.get("SkullOwner").and_then(|v| v.as_compound()) {
                sp.player_name = owner
                    .get("Name")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                if let Some(id_arr) = owner.get("Id").and_then(|v| v.as_int_array())
                    && id_arr.len() == 4
                {
                    sp.uuid = [id_arr[0], id_arr[1], id_arr[2], id_arr[3]];
                }
                if let Some(props) = owner.get("Properties").and_then(|v| v.as_compound())
                    && let Some(texs) = props.get("textures").and_then(|v| v.as_list())
                {
                    for t in texs {
                        if let Some(tc) = t.as_compound()
                            && let Some(val) = tc.get("Value").and_then(|v| v.as_str())
                        {
                            sp.texture_value = Some(val.to_string());
                        }
                    }
                }
            }
            if sp.player_name.is_some()
                || sp.texture_value.is_some()
                || sp.uuid != [0, 0, 0, 0]
                || sp.note_block_sound.is_some()
            {
                skull = Some(sp);
            }
        }
        _ => {}
    }

    // Parse Create / Copycats+ sub-voxel material BlockEntities (`create:copycat`,
    // `copycats:copycat`, `copycats:multistate_copycat`, or any BE with `Material` / `material_data`).
    if be_id.contains("copycat")
        || data.contains_key("Material")
        || data.contains_key("material_data")
    {
        let mat = data
            .get("Material")
            .and_then(|v| v.as_compound())
            .and_then(parse_nbt_state);
        let consumed = data
            .get("consumedItem")
            .or_else(|| data.get("Item"))
            .and_then(|v| v.as_compound())
            .and_then(parse_nbt_item);
        let mut mat_data = std::collections::BTreeMap::new();
        if let Some(md) = data.get("material_data").and_then(|v| v.as_compound()) {
            for (part_k, part_v) in md {
                if let Some(pc) = part_v.as_compound()
                    && let Some(pm) = pc
                        .get("material")
                        .or_else(|| pc.get("Material"))
                        .and_then(|v| v.as_compound())
                        .and_then(parse_nbt_state)
                {
                    let ci = pc
                        .get("consumedItem")
                        .or_else(|| pc.get("Item"))
                        .and_then(|v| v.as_compound())
                        .and_then(parse_nbt_item);
                    mat_data.insert(
                        part_k.clone(),
                        crate::world::CopycatSubMaterial {
                            material: pm,
                            consumed_item: ci,
                        },
                    );
                }
            }
        }
        if mat.is_some() || !mat_data.is_empty() || be_id.contains("copycat") {
            copycat = Some(crate::world::CopycatData {
                be_id: be_id.to_string(),
                material: mat,
                consumed_item: consumed,
                material_data: mat_data,
            });
        }
    }

    let is_structured_known = matches!(
        short_id,
        "sign"
            | "hanging_sign"
            | "banner"
            | "chest"
            | "trapped_chest"
            | "barrel"
            | "chiseled_bookshelf"
            | "shelf"
            | "skull"
    ) || copycat.is_some();

    let has_sign_text =
        front_lines.iter().any(|s| !s.is_empty()) || back_lines.iter().any(|s| !s.is_empty());

    // Preserve unknown / modded / unstructured vanilla BlockEntities (e.g. Create machines, AE2 drives,
    // beacons, furnaces, spawners, command blocks) via lossless raw NBT passthrough instead of dropping them!
    if !is_structured_known {
        let raw_fields = extract_raw_be_fields(data);
        let is_modded_id = be_id.contains(':') && !be_id.starts_with("minecraft:");
        if !raw_fields.is_empty() || is_modded_id || custom_name.is_some() {
            let canonical_id = if be_id.contains(':') {
                be_id.to_string()
            } else {
                format!("minecraft:{be_id}")
            };
            return (
                Some(BlockEntityData {
                    kind: short_id.to_string(),
                    front_lines,
                    back_lines,
                    text_color,
                    glowing,
                    patterns,
                    items,
                    custom_name,
                    skull,
                    align_items_to_bottom,
                    copycat,
                    raw_id: Some(canonical_id),
                    raw_nbt: Some(raw_fields),
                }),
                true,
            );
        }
        return (None, false);
    }

    if !has_sign_text
        && patterns.is_empty()
        && items.is_empty()
        && custom_name.is_none()
        && skull.is_none()
        && copycat.is_none()
        && !align_items_to_bottom
    {
        return (None, false);
    }

    (
        Some(BlockEntityData {
            kind: short_id.to_string(),
            front_lines,
            back_lines,
            text_color,
            glowing,
            patterns,
            items,
            custom_name,
            skull,
            align_items_to_bottom,
            copycat,
            raw_id: None,
            raw_nbt: None,
        }),
        false,
    )
}

/// Inverse of `world::euler_to_quat_mc`: convert intrinsic Y->X->Z unit quaternion `[qx, qy, qz, qw]` -> `(yaw_deg, pitch_deg, roll_deg)`.
fn quat_to_euler_mc(q: [f32; 4]) -> (f32, f32, f32) {
    let [x, y, z, w] = q;
    let sinp = (2.0 * (w * x - y * z)).clamp(-1.0, 1.0);
    let pitch = sinp.asin();
    let yaw = (2.0 * (w * y + x * z)).atan2(1.0 - 2.0 * (x * x + y * y));
    let roll = (2.0 * (w * z + x * y)).atan2(1.0 - 2.0 * (x * x + z * z));
    (yaw.to_degrees(), pitch.to_degrees(), roll.to_degrees())
}

fn parse_display_entity_nbt(
    eid: &str,
    data: &HashMap<String, NbtVal>,
    pos: [f64; 3],
    seq_id: usize,
) -> Option<DisplayEntity> {
    let kind = match eid.strip_prefix("minecraft:").unwrap_or(eid) {
        "block_display" => "block_display",
        "text_display" => "text_display",
        "item_display" => "item_display",
        _ => return None,
    };

    let mut scale = [1.0f32, 1.0, 1.0];
    let mut translation = [0.0f32, 0.0, 0.0];
    let mut yaw = 0.0f32;
    let mut pitch = 0.0f32;
    let mut roll = 0.0f32;

    if let Some(tr) = data.get("transformation").and_then(|v| v.as_compound()) {
        if let Some(sc) = tr.get("scale").and_then(|v| v.as_list())
            && sc.len() >= 3
        {
            scale = [
                sc[0].as_f32().unwrap_or(1.0),
                sc[1].as_f32().unwrap_or(1.0),
                sc[2].as_f32().unwrap_or(1.0),
            ];
        }
        if let Some(tl) = tr.get("translation").and_then(|v| v.as_list())
            && tl.len() >= 3
        {
            translation = [
                tl[0].as_f32().unwrap_or(0.0),
                tl[1].as_f32().unwrap_or(0.0),
                tl[2].as_f32().unwrap_or(0.0),
            ];
        }
        if let Some(lr) = tr.get("left_rotation").and_then(|v| v.as_list())
            && lr.len() >= 4
        {
            let q = [
                lr[0].as_f32().unwrap_or(0.0),
                lr[1].as_f32().unwrap_or(0.0),
                lr[2].as_f32().unwrap_or(0.0),
                lr[3].as_f32().unwrap_or(1.0),
            ];
            let (y_d, p_d, r_d) = quat_to_euler_mc(q);
            yaw = y_d;
            pitch = p_d;
            roll = r_d;
        }
    }

    let billboard = data
        .get("billboard")
        .and_then(|v| v.as_str())
        .unwrap_or("fixed")
        .to_string();
    let bright = data
        .get("brightness")
        .and_then(|v| v.as_compound())
        .is_some();
    let view_range = data
        .get("view_range")
        .and_then(|v| v.as_f32())
        .unwrap_or(2.5);
    let glow_color = data.get("glow_color_override").and_then(|v| v.as_i32());
    let tag = data
        .get("Tags")
        .and_then(|v| v.as_list())
        .and_then(|l| l.first())
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let mut block_spec = String::new();
    let mut item_id = String::new();
    let mut text = String::new();
    let mut text_color = "white".to_string();
    let mut bold = false;
    let background = data
        .get("background")
        .and_then(|v| v.as_i32())
        .unwrap_or(0x40000000);

    match kind {
        "block_display" => {
            if let Some(bs) = data.get("block_state").and_then(|v| v.as_compound()) {
                block_spec = palette_entry_to_spec(bs);
            }
        }
        "item_display" => {
            if let Some(it) = data.get("item").and_then(|v| v.as_compound()) {
                item_id = it
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
            }
        }
        "text_display" => {
            if let Some(tv) = data.get("text") {
                let (t, c, b) = decode_nbt_text(tv);
                text = t;
                if let Some(col) = c {
                    text_color = col;
                }
                bold = b;
            }
        }
        _ => {}
    }

    Some(DisplayEntity {
        id: format!("imp-de-{}", seq_id),
        kind: kind.to_string(),
        pos,
        scale,
        yaw,
        pitch,
        roll,
        translation,
        block_spec,
        item_id,
        text,
        text_color,
        bold,
        background,
        billboard,
        bright,
        view_range,
        glow_color,
        tag,
    })
}

fn rotate_item_frame_facing_cw(facing: u8, turns_cw: i32) -> u8 {
    let mut f = facing;
    for _ in 0..turns_cw.rem_euclid(4) {
        f = match f {
            2 => 5,
            5 => 3,
            3 => 4,
            4 => 2,
            other => other,
        };
    }
    f
}

fn rotate_painting_facing_cw(facing: u8, turns_cw: i32) -> u8 {
    ((facing as i32 + turns_cw).rem_euclid(4)) as u8
}

fn parse_vanilla_entity_nbt(
    eid: &str,
    data: &HashMap<String, NbtVal>,
    pos: [f64; 3],
    bp_add: Option<[i32; 3]>,
    seq_id: usize,
) -> Option<crate::world::VanillaEntity> {
    let kind = match eid.strip_prefix("minecraft:").unwrap_or(eid) {
        "item_frame" => "item_frame",
        "glow_item_frame" => "glow_item_frame",
        "painting" => "painting",
        "armor_stand" => "armor_stand",
        _ => return None,
    };

    let raw_bp: Option<[i32; 3]> = if let Some(arr) =
        data.get("block_pos").and_then(|v| v.as_int_array())
        && arr.len() >= 3
    {
        Some([arr[0], arr[1], arr[2]])
    } else if let (Some(tx), Some(ty), Some(tz)) = (
        data.get("TileX").and_then(|v| v.as_i32()),
        data.get("TileY").and_then(|v| v.as_i32()),
        data.get("TileZ").and_then(|v| v.as_i32()),
    ) {
        Some([tx, ty, tz])
    } else {
        None
    };
    let block_pos = if kind == "armor_stand" {
        None
    } else if let (Some(bp), Some(add)) = (raw_bp, bp_add) {
        Some([bp[0] + add[0], bp[1] + add[1], bp[2] + add[2]])
    } else {
        Some([
            pos[0].floor() as i32,
            pos[1].floor() as i32,
            pos[2].floor() as i32,
        ])
    };

    let facing = data
        .get("Facing")
        .or_else(|| data.get("facing"))
        .and_then(|v| v.as_i32())
        .unwrap_or(0)
        .clamp(0, 5) as u8;

    let rotation = if let Some(rl) = data.get("Rotation").and_then(|v| v.as_list())
        && rl.len() >= 2
    {
        [rl[0].as_f32().unwrap_or(0.0), rl[1].as_f32().unwrap_or(0.0)]
    } else {
        [0.0, 0.0]
    };

    let mut item_id: Option<String> = None;
    let mut map_id: Option<i32> = None;
    if let Some(ic) = data.get("Item").and_then(|v| v.as_compound()) {
        if let Some(id_s) = ic.get("id").and_then(|v| v.as_str())
            && !id_s.trim().is_empty()
        {
            item_id = Some(id_s.to_string());
        }
        if let Some(comps) = ic.get("components").and_then(|v| v.as_compound()) {
            map_id = comps.get("minecraft:map_id").and_then(|v| v.as_i32());
        }
        if map_id.is_none()
            && let Some(tag) = ic.get("tag").and_then(|v| v.as_compound())
        {
            map_id = tag.get("map").and_then(|v| v.as_i32());
        }
    }
    let item_rotation = data
        .get("ItemRotation")
        .and_then(|v| v.as_i32())
        .unwrap_or(0)
        .rem_euclid(8) as u8;

    let variant = data
        .get("variant")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty());

    let invisible = data.get("Invisible").and_then(|v| v.as_i32()).unwrap_or(0) != 0;
    let fixed = data.get("Fixed").and_then(|v| v.as_i32()).unwrap_or(0) != 0;
    let small = data.get("Small").and_then(|v| v.as_i32()).unwrap_or(0) != 0;
    let show_arms = data.get("ShowArms").and_then(|v| v.as_i32()).unwrap_or(0) != 0;
    let no_base_plate = data
        .get("NoBasePlate")
        .and_then(|v| v.as_i32())
        .unwrap_or(0)
        != 0;

    let mut equipment: std::collections::BTreeMap<String, String> =
        std::collections::BTreeMap::new();
    if kind == "armor_stand" {
        if let Some(eq) = data.get("equipment").and_then(|v| v.as_compound()) {
            for (slot_k, sv) in eq {
                if let Some(sc) = sv.as_compound()
                    && let Some(id_s) = sc.get("id").and_then(|v| v.as_str())
                    && !id_s.trim().is_empty()
                {
                    equipment.insert(slot_k.clone(), id_s.to_string());
                }
            }
        }
        if equipment.is_empty() {
            if let Some(al) = data.get("ArmorItems").and_then(|v| v.as_list()) {
                for (idx, slot_name) in ["feet", "legs", "chest", "head"].iter().enumerate() {
                    if let Some(sc) = al.get(idx).and_then(|v| v.as_compound())
                        && let Some(id_s) = sc.get("id").and_then(|v| v.as_str())
                        && !id_s.trim().is_empty()
                    {
                        equipment.insert((*slot_name).to_string(), id_s.to_string());
                    }
                }
            }
            if let Some(hl) = data.get("HandItems").and_then(|v| v.as_list()) {
                for (idx, slot_name) in ["mainhand", "offhand"].iter().enumerate() {
                    if let Some(sc) = hl.get(idx).and_then(|v| v.as_compound())
                        && let Some(id_s) = sc.get("id").and_then(|v| v.as_str())
                        && !id_s.trim().is_empty()
                    {
                        equipment.insert((*slot_name).to_string(), id_s.to_string());
                    }
                }
            }
        }
    }

    let tag = data
        .get("Tags")
        .and_then(|v| v.as_list())
        .and_then(|l| l.first())
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    Some(crate::world::VanillaEntity {
        id: format!("imp-ve-{}", seq_id),
        kind: kind.to_string(),
        pos,
        block_pos,
        facing,
        rotation,
        item_id,
        item_rotation,
        map_id,
        variant,
        invisible,
        fixed,
        small,
        show_arms,
        no_base_plate,
        equipment,
        tag,
    })
}

fn transform_local_xz_f64(
    x: f64,
    z: f64,
    w: i32,
    d: i32,
    turns_cw: i32,
    mirror_x: bool,
    mirror_z: bool,
) -> (f64, f64) {
    let mx = if mirror_x { w as f64 - x } else { x };
    let mz = if mirror_z { d as f64 - z } else { z };
    match turns_cw.rem_euclid(4) {
        1 => (d as f64 - mz, mx),
        2 => (w as f64 - mx, d as f64 - mz),
        3 => (mz, w as f64 - mx),
        _ => (mx, mz),
    }
}

fn apply_section_biomes(
    world: &mut World,
    biomes_c: &HashMap<String, NbtVal>,
    base_x: i32,
    base_z: i32,
    crop: Option<[i32; 4]>,
) {
    let Some(pal_list) = biomes_c.get("palette").and_then(|v| v.as_list()) else {
        return;
    };
    if pal_list.is_empty() {
        return;
    }
    let pal_ids: Vec<u8> = pal_list
        .iter()
        .map(|v| world.get_or_insert_biome(v.as_str().unwrap_or("minecraft:plains")))
        .collect();
    if pal_ids.len() == 1 {
        let bid = pal_ids[0];
        for bz in 0..4 {
            for bx in 0..4 {
                let wx = base_x + bx * 4;
                let wz = base_z + bz * 4;
                if let Some([cmin_x, cmax_x, cmin_z, cmax_z]) = crop
                    && (wx < cmin_x || wx > cmax_x || wz < cmin_z || wz > cmax_z)
                {
                    continue;
                }
                world.set_biome(wx, wz, bid);
            }
        }
        return;
    }
    let Some(data_longs) = biomes_c.get("data").and_then(|v| v.as_long_array()) else {
        return;
    };
    let bits = (usize::BITS - (pal_ids.len() - 1).leading_zeros()).max(1) as usize;
    let mask = (1u64 << bits) - 1;
    let per_long = 64 / bits;
    // Sample horizontal 4x4 layer (by = 0 -> indices 0..16)
    for bz in 0..4usize {
        for bx in 0..4usize {
            let idx = bz * 4 + bx;
            let li = idx / per_long;
            if li >= data_longs.len() {
                continue;
            }
            let bo = (idx % per_long) * bits;
            let pi = (((data_longs[li] as u64) >> bo) & mask) as usize;
            let bid = *pal_ids.get(pi).unwrap_or(&0);
            let wx = base_x + (bx as i32) * 4;
            let wz = base_z + (bz as i32) * 4;
            if let Some([cmin_x, cmax_x, cmin_z, cmax_z]) = crop
                && (wx < cmin_x || wx > cmax_x || wz < cmin_z || wz > cmax_z)
            {
                continue;
            }
            world.set_biome(wx, wz, bid);
        }
    }
}

// ============================================================================
// Legacy MC 1.7–1.12.2 Numeric ID + Meta -> MC 1.21.11 Blockstate Flattening
// (For MCEdit / WorldEdit .schematic files)
// ============================================================================
const DYE_COLORS: [&str; 16] = [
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

fn legacy_stair(base: &str, meta: u8) -> String {
    let facing = match meta & 3 {
        0 => "east",
        1 => "west",
        2 => "south",
        _ => "north",
    };
    let half = if (meta & 4) != 0 { "top" } else { "bottom" };
    format!("minecraft:{}[facing={},half={}]", base, facing, half)
}

fn legacy_door(base: &str, meta: u8) -> String {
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

fn legacy_fence_gate(base: &str, meta: u8) -> String {
    let facing = match meta & 3 {
        0 => "south",
        1 => "west",
        2 => "north",
        _ => "east",
    };
    let open = if (meta & 4) != 0 { "true" } else { "false" };
    format!("minecraft:{}[facing={},open={}]", base, facing, open)
}

fn legacy_block_to_modern(id: u16, meta: u8) -> String {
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

// ============================================================================
// Unified Schematic Bytes Importer (.litematic / Sponge .schem / Legacy .schematic / Vanilla .nbt)
// ============================================================================
fn vec3_from_compound(c: &HashMap<String, NbtVal>) -> [i32; 3] {
    [
        c.get("x").and_then(|v| v.as_i32()).unwrap_or(0),
        c.get("y").and_then(|v| v.as_i32()).unwrap_or(0),
        c.get("z").and_then(|v| v.as_i32()).unwrap_or(0),
    ]
}

fn is_air_spec(spec: &str) -> bool {
    let base = spec.split('[').next().unwrap_or(spec);
    let clean = base.strip_prefix("minecraft:").unwrap_or(base);
    matches!(clean, "air" | "cave_air" | "void_air" | "structure_void")
}

struct PlacedTracker {
    min_x: i32,
    min_y: i32,
    min_z: i32,
    max_x: i32,
    max_y: i32,
    max_z: i32,
    placed: usize,
}

impl PlacedTracker {
    fn new() -> Self {
        Self {
            min_x: i32::MAX,
            min_y: i32::MAX,
            min_z: i32::MAX,
            max_x: i32::MIN,
            max_y: i32::MIN,
            max_z: i32::MIN,
            placed: 0,
        }
    }
    #[inline]
    fn record(&mut self, x: i32, y: i32, z: i32) {
        self.min_x = self.min_x.min(x);
        self.min_y = self.min_y.min(y);
        self.min_z = self.min_z.min(z);
        self.max_x = self.max_x.max(x);
        self.max_y = self.max_y.max(y);
        self.max_z = self.max_z.max(z);
        self.placed += 1;
    }
    fn bounds(&self) -> Option<[i32; 6]> {
        if self.placed == 0 {
            None
        } else {
            Some([
                self.min_x, self.min_y, self.min_z, self.max_x, self.max_y, self.max_z,
            ])
        }
    }
}

/// Import a schematic directly from raw bytes (works for both file paths AND Ouranix Studio browser upload!).
/// Auto-detects format by NBT structure:
///   1. Litematica `.litematic` (`Regions` compound, multi-region, negative Size, tightly packed LongArray)
///   2. Sponge `.schem` v3 (`Schematic.Blocks.Palette` + `Blocks.Data`) & v2 (`Palette` + `BlockData`)
///   3. Legacy MCEdit / WorldEdit `.schematic` (`Blocks` ByteArray + `Data` ByteArray + optional `AddBlocks`)
///   4. Vanilla Minecraft Structure `.nbt` (`size` + `palette`/`palettes` + `blocks`)
///
/// Decompressed & parsed schematic NBT ready to apply to a `World`.
/// Decoding runs completely off-lock in `spawn_blocking` before acquiring `world.write()`.
pub struct ParsedSchematicNbt {
    root: HashMap<String, NbtVal>,
    source_name: String,
    started_at: Instant,
}

pub fn parse_schematic_bytes_offlock(
    raw_bytes: &[u8],
    source_name: &str,
) -> Result<ParsedSchematicNbt, String> {
    let started_at = Instant::now();
    let nbt_bytes = decompress_nbt_auto(raw_bytes)?;
    let root = NbtCur::new(&nbt_bytes).parse_root()?;
    Ok(ParsedSchematicNbt {
        root,
        source_name: source_name.to_string(),
        started_at,
    })
}

pub type ImportWorldOutput = (ImportWorldReport, HashSet<(i32, i32)>, Vec<(i32, i32)>);

pub fn import_schematic_bytes(
    world: &mut World,
    raw_bytes: &[u8],
    source_name: &str,
    opts: &ImportOptions,
) -> Result<ImportWorldOutput, String> {
    let parsed = parse_schematic_bytes_offlock(raw_bytes, source_name)?;
    apply_parsed_schematic(world, parsed, opts)
}

pub fn apply_parsed_schematic(
    world: &mut World,
    parsed: ParsedSchematicNbt,
    opts: &ImportOptions,
) -> Result<ImportWorldOutput, String> {
    let t0 = parsed.started_at;
    let root = parsed.root;
    let source_name = parsed.source_name.as_str();

    let mut removed_chunks = Vec::new();
    let label = format!("导入 {}", source_name);
    if opts.clear_first {
        let stem = Path::new(source_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Imported_Build")
            .to_string();
        removed_chunks = world.reset(stem, -64, 1023);
        world.imported_from_external_schematic = true;
    }

    let turns = (opts.rotate_y / 90).rem_euclid(4);
    let [ox, oy, oz] = opts.offset;

    // ------------------------------------------------------------------------
    // Format 1: Litematica `.litematic` v5 / v6 / v7 (root contains `Regions` compound)
    // ------------------------------------------------------------------------
    if let Some(regions_map) = root.get("Regions").and_then(|v| v.as_compound()) {
        let lit_version = root.get("Version").and_then(|v| v.as_i32()).unwrap_or(6);
        let mc_data_version = root
            .get("MinecraftDataVersion")
            .and_then(|v| v.as_i32())
            .unwrap_or(0);
        // When clearing & importing a MC 26.1+ (DataVersion >= 4780) Litematica v7 file,
        // auto-align world version to 26.3 so native 26.3 blocks (poplar, wool/concrete stairs) stay lossless!
        if opts.clear_first && mc_data_version >= 4780 {
            world.mc_version = crate::mc_version::McVersion::V26_3;
            world.palette.target_version = crate::mc_version::McVersion::V26_3;
        }
        struct LiteRegion<'a> {
            name: String,
            start: [i32; 3],
            abs_size: [i32; 3],
            pal_list: &'a Vec<NbtVal>,
            states: &'a [i64],
            tile_entities: Option<&'a Vec<NbtVal>>,
            entities: Option<&'a Vec<NbtVal>>,
        }
        let mut parsed_regs: Vec<LiteRegion> = Vec::new();
        let mut g_min = [i32::MAX; 3];
        let mut g_max = [i32::MIN; 3];

        let mut reg_names: Vec<&String> = regions_map.keys().collect();
        reg_names.sort();
        for rname in reg_names {
            if let Some(ref want) = opts.region
                && !want.is_empty()
                && rname != want
            {
                continue;
            }
            let Some(rc) = regions_map.get(rname).and_then(|v| v.as_compound()) else {
                continue;
            };
            let pos = rc
                .get("Position")
                .and_then(|v| v.as_compound())
                .map(vec3_from_compound)
                .unwrap_or([0, 0, 0]);
            let sz = rc
                .get("Size")
                .and_then(|v| v.as_compound())
                .map(vec3_from_compound)
                .unwrap_or([0, 0, 0]);
            let ax = sz[0].abs();
            let ay = sz[1].abs();
            let az = sz[2].abs();
            if ax == 0 || ay == 0 || az == 0 {
                continue;
            }
            // Litematica spec: negative size extends backwards from Position inclusive!
            let sx = pos[0] + if sz[0] < 0 { sz[0] + 1 } else { 0 };
            let sy = pos[1] + if sz[1] < 0 { sz[1] + 1 } else { 0 };
            let sz_start = pos[2] + if sz[2] < 0 { sz[2] + 1 } else { 0 };

            let pal_list = match rc.get("BlockStatePalette").and_then(|v| v.as_list()) {
                Some(p) if !p.is_empty() => p,
                _ => continue,
            };
            let states = rc
                .get("BlockStates")
                .and_then(|v| v.as_long_array())
                .unwrap_or(&[]);

            g_min[0] = g_min[0].min(sx);
            g_min[1] = g_min[1].min(sy);
            g_min[2] = g_min[2].min(sz_start);
            g_max[0] = g_max[0].max(sx + ax - 1);
            g_max[1] = g_max[1].max(sy + ay - 1);
            g_max[2] = g_max[2].max(sz_start + az - 1);

            parsed_regs.push(LiteRegion {
                name: rname.clone(),
                start: [sx, sy, sz_start],
                abs_size: [ax, ay, az],
                pal_list,
                states,
                tile_entities: rc
                    .get("TileEntities")
                    .or_else(|| rc.get("BlockEntities"))
                    .and_then(|v| v.as_list()),
                entities: rc.get("Entities").and_then(|v| v.as_list()),
            });
        }

        if parsed_regs.is_empty() {
            return Err("Litematic file contains no valid block regions".to_string());
        }

        let total_w = g_max[0] - g_min[0] + 1;
        let total_h = g_max[1] - g_min[1] + 1;
        let total_d = g_max[2] - g_min[2] + 1;
        ensure_world_y_bounds(world, oy, oy + total_h - 1);

        let mut total_pal = 0usize;
        let mut tracker = PlacedTracker::new();
        let mut block_entities_loaded = 0usize;
        let mut unknown_block_entities_preserved = 0usize;
        let mut dropped_block_entities: Vec<String> = Vec::new();
        let region_names_out: Vec<String> = parsed_regs.iter().map(|r| r.name.clone()).collect();

        world.begin_tx(&label, true);
        let ve_start_len = world.vanilla_entities.len();
        for reg in &parsed_regs {
            let mut local_ids: Vec<(u16, bool)> = Vec::with_capacity(reg.pal_list.len());
            for entry in reg.pal_list {
                if let Some(em) = entry.as_compound() {
                    let raw_spec = palette_entry_to_spec(em);
                    let air = is_air_spec(&raw_spec);
                    let spec = transform_block_spec(&raw_spec, turns, opts.mirror_x, opts.mirror_z);
                    let bid = if air {
                        0
                    } else {
                        world.palette.get_or_insert(&spec)
                    };
                    local_ids.push((bid, air));
                } else {
                    local_ids.push((0, true));
                }
            }
            total_pal += local_ids.len();

            // Litematica LitematicaBitArray: bits = max(2, ceil(log2(palette.len()))), tightly packed across 64-bit longs!
            let mut bits = 2usize;
            while (1usize << bits) < local_ids.len() {
                bits += 1;
            }
            let mask = (1u64 << bits) - 1;
            let [ax, ay, az] = reg.abs_size;
            let base_lx = reg.start[0] - g_min[0];
            let base_ly = reg.start[1] - g_min[1];
            let base_lz = reg.start[2] - g_min[2];

            for ry in 0..ay {
                let ly = base_ly + ry;
                let wy = oy + ly;
                for rz in 0..az {
                    let lz = base_lz + rz;
                    let row_idx = ((ry as usize) * (az as usize) + (rz as usize)) * (ax as usize);
                    for rx in 0..ax {
                        let idx = row_idx + (rx as usize);
                        let pal_idx = if local_ids.len() == 1 && reg.states.is_empty() {
                            0usize
                        } else {
                            let start_bit = idx * bits;
                            let start_long = start_bit >> 6;
                            let bit_off = start_bit & 63;
                            if start_long >= reg.states.len() {
                                continue;
                            }
                            let val = if bit_off + bits <= 64 {
                                ((reg.states[start_long] as u64) >> bit_off) & mask
                            } else {
                                let lo = (reg.states[start_long] as u64) >> bit_off;
                                let hi = if start_long + 1 < reg.states.len() {
                                    (reg.states[start_long + 1] as u64) << (64 - bit_off)
                                } else {
                                    0
                                };
                                (lo | hi) & mask
                            };
                            val as usize
                        };

                        let (bid, is_air) = *local_ids.get(pal_idx).unwrap_or(&(0, true));
                        if is_air && opts.skip_air {
                            continue;
                        }
                        let lx = base_lx + rx;
                        let (tx, tz) = transform_local_xz(
                            lx,
                            lz,
                            total_w,
                            total_d,
                            turns,
                            opts.mirror_x,
                            opts.mirror_z,
                        );
                        let wx = ox + tx;
                        let wz = oz + tz;
                        if let Some([cmin_x, cmax_x, cmin_z, cmax_z]) = opts.crop
                            && (wx < cmin_x || wx > cmax_x || wz < cmin_z || wz > cmax_z)
                        {
                            continue;
                        }
                        world.set_id(wx, wy, wz, bid);
                        tracker.record(wx, wy, wz);
                    }
                }
            }

            // Import Litematica TileEntities (v6 & v7: signs, banners, chests, bookshelves, shelves!)
            if let Some(tes) = reg.tile_entities {
                for te_val in tes {
                    let Some(tc) = te_val.as_compound() else {
                        continue;
                    };
                    let rx = tc.get("x").and_then(|v| v.as_i32()).unwrap_or(0);
                    let ry = tc.get("y").and_then(|v| v.as_i32()).unwrap_or(0);
                    let rz = tc.get("z").and_then(|v| v.as_i32()).unwrap_or(0);
                    let (tx, tz) = transform_local_xz(
                        base_lx + rx,
                        base_lz + rz,
                        total_w,
                        total_d,
                        turns,
                        opts.mirror_x,
                        opts.mirror_z,
                    );
                    let wx = ox + tx;
                    let wy = oy + base_ly + ry;
                    let wz = oz + tz;
                    if let Some([cmin_x, cmax_x, cmin_z, cmax_z]) = opts.crop
                        && (wx < cmin_x || wx > cmax_x || wz < cmin_z || wz > cmax_z)
                    {
                        continue;
                    }
                    // Litematica v7 may omit explicit `id` inside TileEntities; infer from placed block!
                    let inferred_id: Option<String> = tc
                        .get("id")
                        .or_else(|| tc.get("Id"))
                        .and_then(|v| v.as_str())
                        .map(str::to_string)
                        .or_else(|| {
                            let placed_id = world.get_id(wx, wy, wz);
                            if placed_id == 0 {
                                return None;
                            }
                            let vis = world.palette.vis(placed_id);
                            let placed_base = vis.base_name.as_str();
                            if placed_base.ends_with("_hanging_sign") {
                                Some("minecraft:hanging_sign".to_string())
                            } else if placed_base.ends_with("_sign") {
                                Some("minecraft:sign".to_string())
                            } else if placed_base.ends_with("_banner") {
                                Some("minecraft:banner".to_string())
                            } else if placed_base.ends_with("_shelf") {
                                Some("minecraft:shelf".to_string())
                            } else if placed_base == "chiseled_bookshelf" {
                                Some("minecraft:chiseled_bookshelf".to_string())
                            } else if placed_base.ends_with("chest") {
                                Some("minecraft:chest".to_string())
                            } else if placed_base == "barrel" {
                                Some("minecraft:barrel".to_string())
                            } else {
                                let ns_name = vis.full_spec.split('[').next().unwrap_or("").trim();
                                if ns_name.is_empty() || ns_name == "minecraft:air" {
                                    None
                                } else {
                                    Some(ns_name.to_string())
                                }
                            }
                        });
                    let Some(be_id) = inferred_id else {
                        if dropped_block_entities.len() < 64 {
                            dropped_block_entities.push(format!(
                                "missing_id @ [{wx},{wy},{wz}] (region {})",
                                reg.name
                            ));
                        }
                        continue;
                    };
                    let (be_opt, is_raw) = parse_block_entity_fields(&be_id, tc);
                    if let Some(mut be_data) = be_opt {
                        transform_copycat_data(&mut be_data, turns, opts.mirror_x, opts.mirror_z);
                        world.set_block_entity(wx, wy, wz, be_data);
                        block_entities_loaded += 1;
                        if is_raw {
                            unknown_block_entities_preserved += 1;
                        }
                    }
                }
            }

            // Import Litematica Display Entities (`block_display` | `text_display` | `item_display`)!
            if let Some(ents) = reg.entities {
                for ev in ents {
                    let Some(ec) = ev.as_compound() else { continue };
                    let Some(eid) = ec.get("id").and_then(|v| v.as_str()) else {
                        continue;
                    };
                    let Some(pl) = ec.get("Pos").and_then(|v| v.as_list()) else {
                        continue;
                    };
                    if pl.len() < 3 {
                        continue;
                    }
                    let px = base_lx as f64 + pl[0].as_f64().unwrap_or(0.0);
                    let py = base_ly as f64 + pl[1].as_f64().unwrap_or(0.0);
                    let pz = base_lz as f64 + pl[2].as_f64().unwrap_or(0.0);
                    let (tx, tz) = transform_local_xz_f64(
                        px,
                        pz,
                        total_w,
                        total_d,
                        turns,
                        opts.mirror_x,
                        opts.mirror_z,
                    );
                    let wpos = [ox as f64 + tx, oy as f64 + py, oz as f64 + tz];
                    if let Some([cmin_x, cmax_x, cmin_z, cmax_z]) = opts.crop
                        && ((wpos[0].floor() as i32) < cmin_x
                            || (wpos[0].floor() as i32) > cmax_x
                            || (wpos[2].floor() as i32) < cmin_z
                            || (wpos[2].floor() as i32) > cmax_z)
                    {
                        continue;
                    }
                    let seq = world.display_entities.len() + 1;
                    if let Some(mut de) = parse_display_entity_nbt(eid, ec, wpos, seq) {
                        de.yaw = (de.yaw - (turns as f32) * 90.0).rem_euclid(360.0);
                        if de.kind == "block_display" && !de.block_spec.is_empty() {
                            let (norm, _) = world.palette.normalize_spec(&de.block_spec);
                            let _ = world.palette.get_or_insert(&norm);
                            de.block_spec = norm;
                        }
                        world.push_display_entity(de);
                    } else {
                        let bp_add = if turns == 0 && !opts.mirror_x && !opts.mirror_z {
                            Some([ox + base_lx, oy + base_ly, oz + base_lz])
                        } else {
                            None
                        };
                        let vseq = world.vanilla_entities.len() + 1;
                        if let Some(mut ve) = parse_vanilla_entity_nbt(eid, ec, wpos, bp_add, vseq)
                        {
                            if turns != 0 {
                                if ve.kind == "painting" {
                                    ve.facing = rotate_painting_facing_cw(ve.facing, turns);
                                } else if ve.kind == "item_frame" || ve.kind == "glow_item_frame" {
                                    ve.facing = rotate_item_frame_facing_cw(ve.facing, turns);
                                }
                                ve.rotation[0] =
                                    (ve.rotation[0] + (turns as f32) * 90.0).rem_euclid(360.0);
                            }
                            world.push_vanilla_entity(ve);
                        }
                    }
                }
            }
        }
        let vanilla_entities_loaded = world.vanilla_entities.len().saturating_sub(ve_start_len);
        let dirty = world.commit_tx();
        let (out_w, out_d) = if turns % 2 == 1 {
            (total_d, total_w)
        } else {
            (total_w, total_d)
        };
        if !dropped_block_entities.is_empty() {
            eprintln!(
                "[Ouranix IMPORT WARN] Dropped {} unidentifiable BlockEntity(s) from {}: {:?}",
                dropped_block_entities.len(),
                source_name,
                dropped_block_entities
            );
        }
        let rep = ImportWorldReport {
            source: source_name.to_string(),
            format: if lit_version >= 7 {
                format!("litematic_v{}", lit_version)
            } else {
                "litematic".to_string()
            },
            chunks_loaded: dirty.len(),
            blocks_placed: tracker.placed,
            dirty_chunks: dirty.len(),
            elapsed_ms: t0.elapsed().as_millis() as u64,
            size: [out_w, total_h, out_d],
            bounds: tracker.bounds(),
            regions: region_names_out,
            palette_size: total_pal,
            vanilla_entities_loaded,
            block_entities_loaded,
            unknown_block_entities_preserved,
            dropped_block_entities,
        };
        return Ok((rep, dirty, removed_chunks));
    }

    // ------------------------------------------------------------------------
    // Format 2: Vanilla Minecraft Structure `.nbt` (`blocks` list + `palette`/`palettes` list)
    // ------------------------------------------------------------------------
    if let (Some(blocks_list), Some(pal_list)) = (
        root.get("blocks").and_then(|v| v.as_list()),
        root.get("palette").and_then(|v| v.as_list()).or_else(|| {
            root.get("palettes")
                .and_then(|v| v.as_list())
                .and_then(|p| p.first())
                .and_then(|v| v.as_list())
        }),
    ) {
        let sz_list = root.get("size").and_then(|v| v.as_list());
        let (mut sw, mut sh, mut sd) = if let Some(sl) = sz_list {
            (
                sl.first().and_then(|v| v.as_i32()).unwrap_or(1).max(1),
                sl.get(1).and_then(|v| v.as_i32()).unwrap_or(1).max(1),
                sl.get(2).and_then(|v| v.as_i32()).unwrap_or(1).max(1),
            )
        } else {
            (1, 1, 1)
        };
        // Ensure size covers all block positions
        for bv in blocks_list {
            if let Some(pos) = bv
                .as_compound()
                .and_then(|c| c.get("pos"))
                .and_then(|v| v.as_list())
                && pos.len() == 3
            {
                sw = sw.max(pos[0].as_i32().unwrap_or(0) + 1);
                sh = sh.max(pos[1].as_i32().unwrap_or(0) + 1);
                sd = sd.max(pos[2].as_i32().unwrap_or(0) + 1);
            }
        }
        ensure_world_y_bounds(world, oy, oy + sh - 1);

        let mut local_ids: Vec<(u16, bool)> = Vec::with_capacity(pal_list.len());
        for pe in pal_list {
            if let Some(em) = pe.as_compound() {
                let raw_spec = palette_entry_to_spec(em);
                let air = is_air_spec(&raw_spec);
                let spec = transform_block_spec(&raw_spec, turns, opts.mirror_x, opts.mirror_z);
                let bid = if air {
                    0
                } else {
                    world.palette.get_or_insert(&spec)
                };
                local_ids.push((bid, air));
            } else {
                local_ids.push((0, true));
            }
        }

        let mut tracker = PlacedTracker::new();
        let mut block_entities_loaded = 0usize;
        let mut unknown_block_entities_preserved = 0usize;
        let mut dropped_block_entities: Vec<String> = Vec::new();
        world.begin_tx(&label, true);
        for bv in blocks_list {
            let Some(bc) = bv.as_compound() else { continue };
            let Some(pos) = bc.get("pos").and_then(|v| v.as_list()) else {
                continue;
            };
            if pos.len() < 3 {
                continue;
            }
            let st_idx = bc.get("state").and_then(|v| v.as_i32()).unwrap_or(0) as usize;
            let (bid, is_air) = *local_ids.get(st_idx).unwrap_or(&(0, true));
            if is_air && opts.skip_air {
                continue;
            }
            let lx = pos[0].as_i32().unwrap_or(0);
            let ly = pos[1].as_i32().unwrap_or(0);
            let lz = pos[2].as_i32().unwrap_or(0);
            let (tx, tz) = transform_local_xz(lx, lz, sw, sd, turns, opts.mirror_x, opts.mirror_z);
            let wx = ox + tx;
            let wy = oy + ly;
            let wz = oz + tz;
            if let Some([cmin_x, cmax_x, cmin_z, cmax_z]) = opts.crop
                && (wx < cmin_x || wx > cmax_x || wz < cmin_z || wz > cmax_z)
            {
                continue;
            }
            world.set_id(wx, wy, wz, bid);
            tracker.record(wx, wy, wz);
            if let Some(nbt_comp) = bc.get("nbt").and_then(|v| v.as_compound()) {
                let be_id_opt = nbt_comp
                    .get("id")
                    .or_else(|| nbt_comp.get("Id"))
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
                    .or_else(|| {
                        if bid == 0 {
                            None
                        } else {
                            let ns = world
                                .palette
                                .vis(bid)
                                .full_spec
                                .split('[')
                                .next()
                                .unwrap_or("")
                                .trim();
                            if ns.is_empty() {
                                None
                            } else {
                                Some(ns.to_string())
                            }
                        }
                    });
                if let Some(be_id) = be_id_opt {
                    let (be_opt, is_raw) = parse_block_entity_fields(&be_id, nbt_comp);
                    if let Some(mut be_data) = be_opt {
                        transform_copycat_data(&mut be_data, turns, opts.mirror_x, opts.mirror_z);
                        world.set_block_entity(wx, wy, wz, be_data);
                        block_entities_loaded += 1;
                        if is_raw {
                            unknown_block_entities_preserved += 1;
                        }
                    }
                } else if dropped_block_entities.len() < 64 {
                    dropped_block_entities.push(format!("missing_id @ [{wx},{wy},{wz}]"));
                }
            }
        }
        let dirty = world.commit_tx();
        let (out_w, out_d) = if turns % 2 == 1 { (sd, sw) } else { (sw, sd) };
        let rep = ImportWorldReport {
            source: source_name.to_string(),
            format: "vanilla_structure_nbt".to_string(),
            chunks_loaded: dirty.len(),
            blocks_placed: tracker.placed,
            dirty_chunks: dirty.len(),
            elapsed_ms: t0.elapsed().as_millis() as u64,
            size: [out_w, sh, out_d],
            bounds: tracker.bounds(),
            regions: vec!["Structure".to_string()],
            palette_size: local_ids.len(),
            vanilla_entities_loaded: 0,
            block_entities_loaded,
            unknown_block_entities_preserved,
            dropped_block_entities,
        };
        return Ok((rep, dirty, removed_chunks));
    }

    // ------------------------------------------------------------------------
    // Format 3 & 4: Sponge `.schem` v3/v2 OR Legacy MCEdit `.schematic`
    // ------------------------------------------------------------------------
    let body = root
        .get("Schematic")
        .and_then(|v| v.as_compound())
        .unwrap_or(&root);

    let width = body
        .get("Width")
        .and_then(|v| v.as_i32())
        .ok_or("Unrecognized schematic NBT (missing Width / Regions / blocks)")?
        .max(0) as usize;
    let height = body
        .get("Height")
        .and_then(|v| v.as_i32())
        .ok_or("Missing Height")?
        .max(0) as usize;
    let length = body
        .get("Length")
        .and_then(|v| v.as_i32())
        .ok_or("Missing Length")?
        .max(0) as usize;
    if width == 0 || height == 0 || length == 0 {
        return Err("Schematic has zero dimensions".to_string());
    }
    ensure_world_y_bounds(world, oy, oy + height as i32 - 1);

    // Format 3: Sponge v3 (Blocks.Palette + Blocks.Data) or Sponge v2 (Palette + BlockData)
    let sponge_data = if let Some(blocks_c) = body.get("Blocks").and_then(|v| v.as_compound()) {
        let pm = blocks_c
            .get("Palette")
            .and_then(|v| v.as_compound())
            .ok_or("Missing Blocks.Palette")?;
        let bd = blocks_c
            .get("Data")
            .and_then(|v| v.as_byte_array())
            .ok_or("Missing Blocks.Data")?;
        let bes = blocks_c.get("BlockEntities").and_then(|v| v.as_list());
        let ents = body.get("Entities").and_then(|v| v.as_list());
        Some((pm, bd, bes, ents, true, "sponge_schem_v3"))
    } else if let (Some(pm), Some(bd)) = (
        body.get("Palette").and_then(|v| v.as_compound()),
        body.get("BlockData").and_then(|v| v.as_byte_array()),
    ) {
        let bes = body.get("BlockEntities").and_then(|v| v.as_list());
        let ents = body.get("Entities").and_then(|v| v.as_list());
        Some((pm, bd, bes, ents, false, "sponge_schem_v2"))
    } else {
        None
    };

    if let Some((pal_map, block_data_raw, sponge_bes, sponge_ents, is_v3, fmt_label)) = sponge_data
    {
        let mut id_map: HashMap<u32, (u16, bool)> = HashMap::new();
        for (raw_spec, val) in pal_map {
            if let Some(idx) = val.as_i32() {
                let air = is_air_spec(raw_spec);
                let spec = transform_block_spec(raw_spec, turns, opts.mirror_x, opts.mirror_z);
                let wid = if air {
                    0
                } else {
                    world.palette.get_or_insert(&spec)
                };
                id_map.insert(idx as u32, (wid, air));
            }
        }

        let total = width * height * length;
        let indices = decode_varints(block_data_raw, total);
        let mut tracker = PlacedTracker::new();

        world.begin_tx(&label, true);
        for y in 0..height {
            let wy = oy + y as i32;
            for z in 0..length {
                let row_base = (y * length + z) * width;
                for x in 0..width {
                    let idx = row_base + x;
                    if idx >= indices.len() {
                        break;
                    }
                    let (bid, is_air) = *id_map.get(&indices[idx]).unwrap_or(&(0, true));
                    if is_air && opts.skip_air {
                        continue;
                    }
                    let (tx, tz) = transform_local_xz(
                        x as i32,
                        z as i32,
                        width as i32,
                        length as i32,
                        turns,
                        opts.mirror_x,
                        opts.mirror_z,
                    );
                    let wx = ox + tx;
                    let wz = oz + tz;
                    if let Some([cmin_x, cmax_x, cmin_z, cmax_z]) = opts.crop
                        && (wx < cmin_x || wx > cmax_x || wz < cmin_z || wz > cmax_z)
                    {
                        continue;
                    }
                    world.set_id(wx, wy, wz, bid);
                    tracker.record(wx, wy, wz);
                }
            }
        }

        // Import Sponge BlockEntities (v3: {Id, Pos, Data} | v2: {Id, Pos, ...})
        let mut block_entities_loaded = 0usize;
        let mut unknown_block_entities_preserved = 0usize;
        let mut dropped_block_entities: Vec<String> = Vec::new();
        if let Some(bes) = sponge_bes {
            for be_val in bes {
                let Some(bc) = be_val.as_compound() else {
                    if dropped_block_entities.len() < 64 {
                        dropped_block_entities.push("non_compound_be".to_string());
                    }
                    continue;
                };
                let Some(pos_arr) = bc.get("Pos").and_then(|v| v.as_int_array()) else {
                    if dropped_block_entities.len() < 64 {
                        let id_s = bc
                            .get("Id")
                            .or_else(|| bc.get("id"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("<unknown>");
                        dropped_block_entities.push(format!("{id_s} (missing Pos)"));
                    }
                    continue;
                };
                if pos_arr.len() < 3 {
                    if dropped_block_entities.len() < 64 {
                        dropped_block_entities.push("invalid_pos_len".to_string());
                    }
                    continue;
                }
                let Some(be_id) = bc
                    .get("Id")
                    .or_else(|| bc.get("id"))
                    .and_then(|v| v.as_str())
                else {
                    if dropped_block_entities.len() < 64 {
                        dropped_block_entities.push(format!(
                            "missing_id @ [{},{},{}]",
                            pos_arr[0], pos_arr[1], pos_arr[2]
                        ));
                    }
                    continue;
                };
                let (tx, tz) = transform_local_xz(
                    pos_arr[0],
                    pos_arr[2],
                    width as i32,
                    length as i32,
                    turns,
                    opts.mirror_x,
                    opts.mirror_z,
                );
                let wx = ox + tx;
                let wy = oy + pos_arr[1];
                let wz = oz + tz;
                if let Some([cmin_x, cmax_x, cmin_z, cmax_z]) = opts.crop
                    && (wx < cmin_x || wx > cmax_x || wz < cmin_z || wz > cmax_z)
                {
                    continue;
                }
                let data_map = if is_v3 {
                    bc.get("Data").and_then(|v| v.as_compound()).unwrap_or(bc)
                } else {
                    bc
                };
                let (be_opt, is_raw) = parse_block_entity_fields(be_id, data_map);
                if let Some(mut be_data) = be_opt {
                    transform_copycat_data(&mut be_data, turns, opts.mirror_x, opts.mirror_z);
                    world.set_block_entity(wx, wy, wz, be_data);
                    block_entities_loaded += 1;
                    if is_raw {
                        unknown_block_entities_preserved += 1;
                    }
                }
            }
        }

        // Import Sponge Display & Vanilla Decorative Entities (v3: {Id, Pos, Data} | v2: {Id, Pos, ...})
        let ve_start_len = world.vanilla_entities.len();
        if let Some(ents) = sponge_ents {
            for ev in ents {
                let Some(ec) = ev.as_compound() else { continue };
                let Some(eid) = ec
                    .get("Id")
                    .or_else(|| ec.get("id"))
                    .and_then(|v| v.as_str())
                else {
                    continue;
                };
                let Some(pl) = ec.get("Pos").and_then(|v| v.as_list()) else {
                    continue;
                };
                if pl.len() < 3 {
                    continue;
                }
                let px = pl[0].as_f64().unwrap_or(0.0);
                let py = pl[1].as_f64().unwrap_or(0.0);
                let pz = pl[2].as_f64().unwrap_or(0.0);
                let (tx, tz) = transform_local_xz_f64(
                    px,
                    pz,
                    width as i32,
                    length as i32,
                    turns,
                    opts.mirror_x,
                    opts.mirror_z,
                );
                let wpos = [ox as f64 + tx, oy as f64 + py, oz as f64 + tz];
                if let Some([cmin_x, cmax_x, cmin_z, cmax_z]) = opts.crop
                    && ((wpos[0].floor() as i32) < cmin_x
                        || (wpos[0].floor() as i32) > cmax_x
                        || (wpos[2].floor() as i32) < cmin_z
                        || (wpos[2].floor() as i32) > cmax_z)
                {
                    continue;
                }
                let data_map = if is_v3 {
                    ec.get("Data").and_then(|v| v.as_compound()).unwrap_or(ec)
                } else {
                    ec
                };
                let seq = world.display_entities.len() + 1;
                if let Some(mut de) = parse_display_entity_nbt(eid, data_map, wpos, seq) {
                    de.yaw = (de.yaw - (turns as f32) * 90.0).rem_euclid(360.0);
                    if de.kind == "block_display" && !de.block_spec.is_empty() {
                        let (norm, _) = world.palette.normalize_spec(&de.block_spec);
                        let _ = world.palette.get_or_insert(&norm);
                        de.block_spec = norm;
                    }
                    world.push_display_entity(de);
                } else {
                    let bp_add = if turns == 0 && !opts.mirror_x && !opts.mirror_z {
                        Some([ox, oy, oz])
                    } else {
                        None
                    };
                    let vseq = world.vanilla_entities.len() + 1;
                    if let Some(mut ve) =
                        parse_vanilla_entity_nbt(eid, data_map, wpos, bp_add, vseq)
                    {
                        if turns != 0 {
                            if ve.kind == "painting" {
                                ve.facing = rotate_painting_facing_cw(ve.facing, turns);
                            } else if ve.kind == "item_frame" || ve.kind == "glow_item_frame" {
                                ve.facing = rotate_item_frame_facing_cw(ve.facing, turns);
                            }
                            ve.rotation[0] =
                                (ve.rotation[0] + (turns as f32) * 90.0).rem_euclid(360.0);
                        }
                        world.push_vanilla_entity(ve);
                    }
                }
            }
        }
        let vanilla_entities_loaded = world.vanilla_entities.len().saturating_sub(ve_start_len);
        let dirty = world.commit_tx();
        let (out_w, out_d) = if turns % 2 == 1 {
            (length as i32, width as i32)
        } else {
            (width as i32, length as i32)
        };
        if !dropped_block_entities.is_empty() {
            eprintln!(
                "[Ouranix IMPORT WARN] Dropped {} unidentifiable BlockEntity(s) from {}: {:?}",
                dropped_block_entities.len(),
                source_name,
                dropped_block_entities
            );
        }
        let rep = ImportWorldReport {
            source: source_name.to_string(),
            format: fmt_label.to_string(),
            chunks_loaded: dirty.len(),
            blocks_placed: tracker.placed,
            dirty_chunks: dirty.len(),
            elapsed_ms: t0.elapsed().as_millis() as u64,
            size: [out_w, height as i32, out_d],
            bounds: tracker.bounds(),
            regions: vec!["Schematic".to_string()],
            palette_size: pal_map.len(),
            vanilla_entities_loaded,
            block_entities_loaded,
            unknown_block_entities_preserved,
            dropped_block_entities,
        };
        return Ok((rep, dirty, removed_chunks));
    }

    // Format 4: Legacy MCEdit / WorldEdit `.schematic` (Blocks ByteArray + Data ByteArray + optional AddBlocks)
    if let (Some(blocks_bytes), Some(data_bytes)) = (
        body.get("Blocks").and_then(|v| v.as_byte_array()),
        body.get("Data").and_then(|v| v.as_byte_array()),
    ) {
        let add_blocks = body.get("AddBlocks").and_then(|v| v.as_byte_array());
        let mut cache: HashMap<(u16, u8), (u16, bool)> = HashMap::new();
        let mut tracker = PlacedTracker::new();

        world.begin_tx(&label, true);
        for y in 0..height {
            let wy = oy + y as i32;
            for z in 0..length {
                let row_base = (y * length + z) * width;
                for x in 0..width {
                    let idx = row_base + x;
                    if idx >= blocks_bytes.len() {
                        break;
                    }
                    let lo = blocks_bytes[idx] as u16;
                    let hi = if let Some(ab) = add_blocks {
                        let byte_i = idx >> 1;
                        if byte_i < ab.len() {
                            if (idx & 1) == 0 {
                                ((ab[byte_i] >> 4) & 0x0F) as u16
                            } else {
                                (ab[byte_i] & 0x0F) as u16
                            }
                        } else {
                            0
                        }
                    } else {
                        0
                    };
                    let leg_id = (hi << 8) | lo;
                    let meta = if idx < data_bytes.len() {
                        data_bytes[idx] & 0x0F
                    } else {
                        0
                    };

                    let (bid, is_air) = *cache.entry((leg_id, meta)).or_insert_with(|| {
                        let raw_spec = legacy_block_to_modern(leg_id, meta);
                        let air = is_air_spec(&raw_spec);
                        let spec =
                            transform_block_spec(&raw_spec, turns, opts.mirror_x, opts.mirror_z);
                        let wid = if air {
                            0
                        } else {
                            world.palette.get_or_insert(&spec)
                        };
                        (wid, air)
                    });
                    if is_air && opts.skip_air {
                        continue;
                    }
                    let (tx, tz) = transform_local_xz(
                        x as i32,
                        z as i32,
                        width as i32,
                        length as i32,
                        turns,
                        opts.mirror_x,
                        opts.mirror_z,
                    );
                    let wx = ox + tx;
                    let wz = oz + tz;
                    if let Some([cmin_x, cmax_x, cmin_z, cmax_z]) = opts.crop
                        && (wx < cmin_x || wx > cmax_x || wz < cmin_z || wz > cmax_z)
                    {
                        continue;
                    }
                    world.set_id(wx, wy, wz, bid);
                    tracker.record(wx, wy, wz);
                }
            }
        }
        let dirty = world.commit_tx();
        let (out_w, out_d) = if turns % 2 == 1 {
            (length as i32, width as i32)
        } else {
            (width as i32, length as i32)
        };
        let rep = ImportWorldReport {
            source: source_name.to_string(),
            format: "legacy_schematic".to_string(),
            chunks_loaded: dirty.len(),
            blocks_placed: tracker.placed,
            dirty_chunks: dirty.len(),
            elapsed_ms: t0.elapsed().as_millis() as u64,
            size: [out_w, height as i32, out_d],
            bounds: tracker.bounds(),
            regions: vec!["LegacySchematic".to_string()],
            palette_size: cache.len(),
            vanilla_entities_loaded: 0,
            block_entities_loaded: 0,
            unknown_block_entities_preserved: 0,
            dropped_block_entities: Vec::new(),
        };
        return Ok((rep, dirty, removed_chunks));
    }

    Err("Unsupported schematic NBT layout (expected .litematic Regions, Sponge .schem Palette, Legacy .schematic Blocks/Data, or Vanilla .nbt)".to_string())
}

/// Import a Minecraft Java Anvil Save directory / .mca file OR any schematic (.litematic, .schem, .schematic, .nbt)!
pub fn import_world_or_schem(
    world: &mut World,
    src_path: &Path,
    opts: &ImportOptions,
) -> Result<ImportWorldOutput, String> {
    let t0 = Instant::now();
    if !src_path.exists() {
        return Err(format!("Path does not exist: {}", src_path.display()));
    }

    let ext = src_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    if src_path.is_file() && matches!(ext.as_str(), "litematic" | "schem" | "schematic" | "nbt") {
        let raw_file = fs::read(src_path).map_err(|e| format!("Read schematic failed: {}", e))?;
        let fname = src_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("schematic");
        let (mut rep, dirty, removed) = import_schematic_bytes(world, &raw_file, fname, opts)?;
        rep.source = src_path.to_string_lossy().into_owned();
        return Ok((rep, dirty, removed));
    }

    // Mode B: Anvil Save Folder / Region Folder / Single .mca File
    let mut removed_chunks = Vec::new();
    let label = format!(
        "导入 {}",
        src_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("world")
    );
    if opts.clear_first {
        let name = src_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Imported_Realm")
            .to_string();
        removed_chunks = world.reset(name, -64, 1023);
        world.imported_from_external_schematic = true;
    }

    let mut mca_files: Vec<PathBuf> = Vec::new();
    let mut detected_overworld_root: Option<PathBuf> = None;
    if src_path.is_file() && ext == "mca" {
        mca_files.push(src_path.to_path_buf());
    } else if src_path.is_dir() {
        let dim_26 = src_path
            .join("dimensions")
            .join("minecraft")
            .join("overworld");
        let reg_dir = if dim_26.join("region").is_dir() {
            detected_overworld_root = Some(dim_26.clone());
            dim_26.join("region")
        } else if src_path.join("region").is_dir() {
            detected_overworld_root = Some(src_path.to_path_buf());
            src_path.join("region")
        } else {
            src_path.to_path_buf()
        };
        if let Ok(rd) = fs::read_dir(&reg_dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.extension().and_then(|s| s.to_str()) == Some("mca") {
                    mca_files.push(p);
                }
            }
        }
    }
    if mca_files.is_empty() {
        return Err(format!(
            "No supported schematic (.litematic/.schem/.schematic/.nbt) or .mca region files found at {}",
            src_path.display()
        ));
    }

    world.begin_tx(&label, true);
    let mut chunks_loaded = 0usize;
    let mut tracker = PlacedTracker::new();
    let mut block_entities_loaded = 0usize;
    let mut unknown_block_entities_preserved = 0usize;
    let mut dropped_block_entities: Vec<String> = Vec::new();
    let [ox, oy, oz] = opts.offset;

    for mca in &mca_files {
        if let (Some([cmin_x, cmax_x, cmin_z, cmax_z]), Some(stem)) =
            (opts.crop, mca.file_stem().and_then(|s| s.to_str()))
        {
            let parts: Vec<&str> = stem.split('.').collect();
            if parts.len() == 3
                && parts[0] == "r"
                && let (Ok(rx), Ok(rz)) = (parts[1].parse::<i32>(), parts[2].parse::<i32>())
            {
                let r_min_x = rx * 512 + ox;
                let r_max_x = r_min_x + 511;
                let r_min_z = rz * 512 + oz;
                let r_max_z = r_min_z + 511;
                if r_max_x < cmin_x || r_min_x > cmax_x || r_max_z < cmin_z || r_min_z > cmax_z {
                    continue;
                }
            }
        }

        let bytes = match fs::read(mca) {
            Ok(b) if b.len() >= 8192 => b,
            _ => continue,
        };

        for slot in 0..1024usize {
            let hdr = slot * 4;
            let sector_off = ((bytes[hdr] as usize) << 16)
                | ((bytes[hdr + 1] as usize) << 8)
                | (bytes[hdr + 2] as usize);
            let sector_cnt = bytes[hdr + 3] as usize;
            if sector_off == 0 || sector_cnt == 0 {
                continue;
            }
            let pos = sector_off * 4096;
            if pos + 5 > bytes.len() {
                continue;
            }
            let clen =
                u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
                    as usize;
            let comp_type = bytes[pos + 4];
            if clen < 2 || pos + 4 + clen > bytes.len() {
                continue;
            }
            let payload = &bytes[pos + 5..pos + 4 + clen];
            let nbt_raw = match comp_type {
                1 => match crate::io_guard::read_gzip_bounded(
                    payload,
                    crate::io_guard::MAX_DECOMPRESSED_CHUNK_BYTES,
                    "MCA chunk gzip",
                ) {
                    Ok(v) => v,
                    Err(_) => continue,
                },
                2 => match crate::io_guard::read_zlib_bounded(
                    payload,
                    crate::io_guard::MAX_DECOMPRESSED_CHUNK_BYTES,
                    "MCA chunk zlib",
                ) {
                    Ok(v) => v,
                    Err(_) => continue,
                },
                3 if (payload.len() as u64) <= crate::io_guard::MAX_DECOMPRESSED_CHUNK_BYTES => {
                    payload.to_vec()
                }
                _ => continue,
            };
            let root = match NbtCur::new(&nbt_raw).parse_root() {
                Ok(r) => r,
                Err(_) => continue,
            };

            let cx = match root.get("xPos").and_then(|v| v.as_i32()) {
                Some(v) => v,
                None => continue,
            };
            let cz = match root.get("zPos").and_then(|v| v.as_i32()) {
                Some(v) => v,
                None => continue,
            };
            let base_x = cx * 16 + ox;
            let base_z = cz * 16 + oz;
            if let Some([cmin_x, cmax_x, cmin_z, cmax_z]) = opts.crop
                && (base_x + 15 < cmin_x
                    || base_x > cmax_x
                    || base_z + 15 < cmin_z
                    || base_z > cmax_z)
            {
                continue;
            }

            let sections = match root.get("sections").and_then(|v| v.as_list()) {
                Some(s) => s,
                None => continue,
            };
            chunks_loaded += 1;

            let mut chunk_biomes_compound: Option<&HashMap<String, NbtVal>> = None;

            for sec_val in sections {
                let sec = match sec_val.as_compound() {
                    Some(c) => c,
                    None => continue,
                };
                if chunk_biomes_compound.is_none()
                    && let Some(bc) = sec.get("biomes").and_then(|v| v.as_compound())
                {
                    chunk_biomes_compound = Some(bc);
                }
                let sy = match sec.get("Y").and_then(|v| v.as_i32()) {
                    Some(y) => y,
                    None => continue,
                };
                let bs = match sec.get("block_states").and_then(|v| v.as_compound()) {
                    Some(c) => c,
                    None => continue,
                };
                let pal_list = match bs.get("palette").and_then(|v| v.as_list()) {
                    Some(p) if !p.is_empty() => p,
                    _ => continue,
                };
                let mut local_ids: Vec<u16> = Vec::with_capacity(pal_list.len());
                for pe in pal_list {
                    if let Some(pm) = pe.as_compound() {
                        let spec = palette_entry_to_spec(pm);
                        local_ids.push(world.palette.get_or_insert(&spec));
                    } else {
                        local_ids.push(0);
                    }
                }
                if local_ids.iter().all(|&id| id == 0) {
                    continue;
                }

                let base_y = sy * 16 + oy;
                ensure_world_y_bounds(world, base_y, base_y + 15);

                if local_ids.len() == 1 {
                    let bid = local_ids[0];
                    if bid != 0 {
                        for ly in 0..16i32 {
                            for lz in 0..16i32 {
                                for lx in 0..16i32 {
                                    let wx = base_x + lx;
                                    let wz = base_z + lz;
                                    if let Some([cmin_x, cmax_x, cmin_z, cmax_z]) = opts.crop
                                        && (wx < cmin_x
                                            || wx > cmax_x
                                            || wz < cmin_z
                                            || wz > cmax_z)
                                    {
                                        continue;
                                    }
                                    world.set_id(wx, base_y + ly, wz, bid);
                                    tracker.record(wx, base_y + ly, wz);
                                }
                            }
                        }
                    }
                    continue;
                }

                let data_longs = match bs.get("data").and_then(|v| v.as_long_array()) {
                    Some(d) => d,
                    None => continue,
                };
                let mut bits = 4usize;
                while (1usize << bits) < local_ids.len() {
                    bits += 1;
                }
                let mask = (1u64 << bits) - 1;
                let per_long = 64 / bits;

                for idx in 0..4096usize {
                    let li = idx / per_long;
                    if li >= data_longs.len() {
                        break;
                    }
                    let bit_off = (idx % per_long) * bits;
                    let pal_i = (((data_longs[li] as u64) >> bit_off) & mask) as usize;
                    let bid = *local_ids.get(pal_i).unwrap_or(&0);
                    if bid == 0 {
                        continue;
                    }
                    let ly = (idx >> 8) as i32;
                    let lz = ((idx >> 4) & 0xF) as i32;
                    let lx = (idx & 0xF) as i32;
                    let wx = base_x + lx;
                    let wz = base_z + lz;
                    if let Some([cmin_x, cmax_x, cmin_z, cmax_z]) = opts.crop
                        && (wx < cmin_x || wx > cmax_x || wz < cmin_z || wz > cmax_z)
                    {
                        continue;
                    }
                    world.set_id(wx, base_y + ly, wz, bid);
                    tracker.record(wx, base_y + ly, wz);
                }
            }

            // Apply Anvil 4x4 chunk biomes AFTER blocks created the ChunkCol!
            if let Some(bc) = chunk_biomes_compound {
                apply_section_biomes(world, bc, base_x, base_z, opts.crop);
            }

            // Import Anvil chunk block_entities (signs, banners, containers, bookshelves, plus raw NBT passthrough for unknown/modded BEs!)
            if let Some(bes) = root.get("block_entities").and_then(|v| v.as_list()) {
                for be_val in bes {
                    let Some(bc) = be_val.as_compound() else {
                        if dropped_block_entities.len() < 64 {
                            dropped_block_entities.push("non_compound_be".to_string());
                        }
                        continue;
                    };
                    let Some(be_id) = bc.get("id").and_then(|v| v.as_str()) else {
                        if dropped_block_entities.len() < 64 {
                            dropped_block_entities.push("missing_id (anvil)".to_string());
                        }
                        continue;
                    };
                    let (Some(bx), Some(by), Some(bz)) = (
                        bc.get("x").and_then(|v| v.as_i32()),
                        bc.get("y").and_then(|v| v.as_i32()),
                        bc.get("z").and_then(|v| v.as_i32()),
                    ) else {
                        if dropped_block_entities.len() < 64 {
                            dropped_block_entities.push(format!("{be_id} (missing x/y/z)"));
                        }
                        continue;
                    };
                    let wx = bx + ox;
                    let wy = by + oy;
                    let wz = bz + oz;
                    if let Some([cmin_x, cmax_x, cmin_z, cmax_z]) = opts.crop
                        && (wx < cmin_x || wx > cmax_x || wz < cmin_z || wz > cmax_z)
                    {
                        continue;
                    }
                    let (be_opt, is_raw) = parse_block_entity_fields(be_id, bc);
                    if let Some(be_data) = be_opt {
                        world.set_block_entity(wx, wy, wz, be_data);
                        block_entities_loaded += 1;
                        if is_raw {
                            unknown_block_entities_preserved += 1;
                        }
                    }
                }
            }
        }
    }

    // Also import Display Entities from sibling `<save>/entities/r.*.mca` OR MC 26.1+ `<save>/dimensions/minecraft/overworld/entities/r.*.mca`!
    let ent_dir_opt = if let Some(ref ow) = detected_overworld_root {
        let ed = ow.join("entities");
        if ed.is_dir() { Some(ed) } else { None }
    } else if src_path.is_dir() && src_path.join("entities").is_dir() {
        Some(src_path.join("entities"))
    } else if src_path.is_dir()
        && src_path.file_name().and_then(|s| s.to_str()) == Some("region")
        && src_path
            .parent()
            .is_some_and(|p| p.join("entities").is_dir())
    {
        src_path.parent().map(|p| p.join("entities"))
    } else {
        None
    };
    let mut vanilla_entities_loaded = 0usize;
    if let Some(ent_dir) = ent_dir_opt
        && let Ok(rd) = fs::read_dir(&ent_dir)
    {
        for ent in rd.flatten() {
            let ep = ent.path();
            if ep.extension().and_then(|s| s.to_str()) != Some("mca") {
                continue;
            }
            let Ok(bytes) = fs::read(&ep) else { continue };
            if bytes.len() < 8192 {
                continue;
            }
            for slot in 0..1024usize {
                let hdr = slot * 4;
                let sector_off = ((bytes[hdr] as usize) << 16)
                    | ((bytes[hdr + 1] as usize) << 8)
                    | (bytes[hdr + 2] as usize);
                let sector_cnt = bytes[hdr + 3] as usize;
                if sector_off == 0 || sector_cnt == 0 {
                    continue;
                }
                let pos = sector_off * 4096;
                if pos + 5 > bytes.len() {
                    continue;
                }
                let clen = u32::from_be_bytes([
                    bytes[pos],
                    bytes[pos + 1],
                    bytes[pos + 2],
                    bytes[pos + 3],
                ]) as usize;
                let comp_type = bytes[pos + 4];
                if clen < 2 || pos + 4 + clen > bytes.len() {
                    continue;
                }
                let payload = &bytes[pos + 5..pos + 4 + clen];
                let nbt_raw = match comp_type {
                    1 => match crate::io_guard::read_gzip_bounded(
                        payload,
                        crate::io_guard::MAX_DECOMPRESSED_CHUNK_BYTES,
                        "MCA entity chunk gzip",
                    ) {
                        Ok(v) => v,
                        Err(_) => continue,
                    },
                    2 => match crate::io_guard::read_zlib_bounded(
                        payload,
                        crate::io_guard::MAX_DECOMPRESSED_CHUNK_BYTES,
                        "MCA entity chunk zlib",
                    ) {
                        Ok(v) => v,
                        Err(_) => continue,
                    },
                    3 if (payload.len() as u64)
                        <= crate::io_guard::MAX_DECOMPRESSED_CHUNK_BYTES =>
                    {
                        payload.to_vec()
                    }
                    _ => continue,
                };
                let Ok(root) = NbtCur::new(&nbt_raw).parse_root() else {
                    continue;
                };
                let Some(ents) = root.get("Entities").and_then(|v| v.as_list()) else {
                    continue;
                };
                for ev in ents {
                    let Some(ec) = ev.as_compound() else { continue };
                    let Some(eid) = ec.get("id").and_then(|v| v.as_str()) else {
                        continue;
                    };
                    let Some(pl) = ec.get("Pos").and_then(|v| v.as_list()) else {
                        continue;
                    };
                    if pl.len() < 3 {
                        continue;
                    }
                    let wpos = [
                        pl[0].as_f64().unwrap_or(0.0) + ox as f64,
                        pl[1].as_f64().unwrap_or(0.0) + oy as f64,
                        pl[2].as_f64().unwrap_or(0.0) + oz as f64,
                    ];
                    if let Some([cmin_x, cmax_x, cmin_z, cmax_z]) = opts.crop
                        && ((wpos[0].floor() as i32) < cmin_x
                            || (wpos[0].floor() as i32) > cmax_x
                            || (wpos[2].floor() as i32) < cmin_z
                            || (wpos[2].floor() as i32) > cmax_z)
                    {
                        continue;
                    }
                    let seq = world.display_entities.len() + 1;
                    if let Some(mut de) = parse_display_entity_nbt(eid, ec, wpos, seq) {
                        if de.kind == "block_display" && !de.block_spec.is_empty() {
                            let (norm, _) = world.palette.normalize_spec(&de.block_spec);
                            let _ = world.palette.get_or_insert(&norm);
                            de.block_spec = norm;
                        }
                        world.push_display_entity(de);
                    } else {
                        let vseq = world.vanilla_entities.len() + 1;
                        if let Some(ve) =
                            parse_vanilla_entity_nbt(eid, ec, wpos, Some([ox, oy, oz]), vseq)
                        {
                            world.push_vanilla_entity(ve);
                            vanilla_entities_loaded += 1;
                        }
                    }
                }
            }
        }
    }

    let dirty = world.commit_tx();
    let bounds = tracker.bounds();
    let size = if let Some([x0, y0, z0, x1, y1, z1]) = bounds {
        [x1 - x0 + 1, y1 - y0 + 1, z1 - z0 + 1]
    } else {
        [0, 0, 0]
    };
    if !dropped_block_entities.is_empty() {
        eprintln!(
            "[Ouranix IMPORT WARN] Dropped {} unidentifiable BlockEntity(s) from {}: {:?}",
            dropped_block_entities.len(),
            src_path.display(),
            dropped_block_entities
        );
    }
    let rep = ImportWorldReport {
        source: src_path.to_string_lossy().into_owned(),
        format: "anvil_mca".to_string(),
        chunks_loaded,
        blocks_placed: tracker.placed,
        dirty_chunks: dirty.len(),
        elapsed_ms: t0.elapsed().as_millis() as u64,
        size,
        bounds,
        regions: vec!["Anvil".to_string()],
        palette_size: world.palette.id_to_vis.len(),
        vanilla_entities_loaded,
        block_entities_loaded,
        unknown_block_entities_preserved,
        dropped_block_entities,
    };
    Ok((rep, dirty, removed_chunks))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export_mca::{export_litematic, export_schem_v3, export_world_mc12111};
    use crate::world::{BannerPattern, BlockEntityData, DisplayEntity, SlotItem};

    #[test]
    fn test_lossless_roundtrip_biomes_be_and_display_entities_and_malformed_nbt() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp = std::env::temp_dir().join("ouranix_test_v092_roundtrip");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let mut src = World::new(&assets);
        src.name = "RoundtripTest".to_string();
        let sign_id = src.palette.get_or_insert("oak_sign[rotation=4]");
        let banner_id = src.palette.get_or_insert("red_banner[rotation=0]");
        let shelf_id = src
            .palette
            .get_or_insert("chiseled_bookshelf[facing=north]");
        src.set_id(2, 64, 2, sign_id);
        src.set_id(3, 64, 2, banner_id);
        src.set_id(4, 64, 2, shelf_id);

        // Paint custom biome across chunk (0, 0)
        let cherry = src.get_or_insert_biome("minecraft:cherry_grove");
        for bz in 0..16 {
            for bx in 0..16 {
                src.set_biome(bx, bz, cherry);
            }
        }

        // Attach BlockEntityData to sign, banner, and chiseled bookshelf
        src.set_block_entity(
            2,
            64,
            2,
            BlockEntityData {
                kind: "sign".into(),
                front_lines: vec![
                    "Ouranix".into(),
                    "v0.9.2".into(),
                    String::new(),
                    String::new(),
                ],
                back_lines: vec!["Back".into(), String::new(), String::new(), String::new()],
                text_color: "gold".into(),
                glowing: true,
                patterns: Vec::new(),
                items: Vec::new(),
                custom_name: None,
                skull: None,
                align_items_to_bottom: false,
                copycat: None,
                ..Default::default()
            },
        );
        src.set_block_entity(
            3,
            64,
            2,
            BlockEntityData {
                kind: "banner".into(),
                front_lines: Vec::new(),
                back_lines: Vec::new(),
                text_color: "black".into(),
                glowing: false,
                patterns: vec![BannerPattern {
                    pattern: "minecraft:flower".into(),
                    color: "yellow".into(),
                }],
                items: Vec::new(),
                custom_name: None,
                skull: None,
                align_items_to_bottom: false,
                copycat: None,
                ..Default::default()
            },
        );
        src.set_block_entity(
            4,
            64,
            2,
            BlockEntityData {
                kind: "chiseled_bookshelf".into(),
                front_lines: Vec::new(),
                back_lines: Vec::new(),
                text_color: "black".into(),
                glowing: false,
                patterns: Vec::new(),
                items: vec![SlotItem {
                    slot: 0,
                    id: "minecraft:book".into(),
                    count: 1,
                }],
                custom_name: Some("Archive".into()),
                skull: None,
                align_items_to_bottom: false,
                copycat: None,
                ..Default::default()
            },
        );

        // Attach all 3 Display Entity kinds
        src.display_entities.push(DisplayEntity {
            id: "de-b".into(),
            kind: "block_display".into(),
            pos: [2.5, 65.5, 2.5],
            scale: [0.5, 1.25, 0.5],
            yaw: 45.0,
            pitch: 10.0,
            roll: 0.0,
            translation: [-0.25, 0.0, -0.25],
            block_spec: "minecraft:gold_block".into(),
            item_id: String::new(),
            text: String::new(),
            text_color: "white".into(),
            bold: false,
            background: 0x40000000,
            billboard: "fixed".into(),
            bright: true,
            view_range: 2.0,
            glow_color: None,
            tag: "rt".into(),
        });
        src.display_entities.push(DisplayEntity {
            id: "de-t".into(),
            kind: "text_display".into(),
            pos: [3.5, 66.0, 2.5],
            scale: [1.0, 1.0, 1.0],
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
            translation: [0.0, 0.0, 0.0],
            block_spec: String::new(),
            item_id: String::new(),
            text: "Hello v0.9.2".into(),
            text_color: "aqua".into(),
            bold: true,
            background: 0x40000000,
            billboard: "center".into(),
            bright: true,
            view_range: 3.0,
            glow_color: None,
            tag: "rt".into(),
        });
        src.display_entities.push(DisplayEntity {
            id: "de-i".into(),
            kind: "item_display".into(),
            pos: [4.5, 65.5, 2.5],
            scale: [0.75, 0.75, 0.75],
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
            translation: [0.0, 0.0, 0.0],
            block_spec: String::new(),
            item_id: "minecraft:nether_star".into(),
            text: String::new(),
            text_color: "white".into(),
            bold: false,
            background: 0x40000000,
            billboard: "vertical".into(),
            bright: false,
            view_range: 2.0,
            glow_color: Some(0xFFE066),
            tag: "rt".into(),
        });

        // 1. Anvil .mca roundtrip (biomes + block_entities + entities/r.*.mca DisplayEntities)
        let exp_mca = export_world_mc12111(&src, &tmp, &assets, Some("rt_mca"), None).unwrap();
        let mut dst_mca = World::new(&assets);
        let opts_clear = ImportOptions {
            clear_first: true,
            ..ImportOptions::default()
        };
        import_world_or_schem(&mut dst_mca, Path::new(&exp_mca.world_dir), &opts_clear).unwrap();
        let col0 = dst_mca.chunks.get(&(0, 0)).expect("chunk (0,0)");
        assert_eq!(
            dst_mca.biome_name(col0.get_biome_local(2, 2)),
            "minecraft:cherry_grove"
        );
        assert_eq!(
            dst_mca.block_entities.get(&(2, 64, 2)).unwrap().front_lines[0],
            "Ouranix"
        );
        assert!(dst_mca.block_entities.get(&(2, 64, 2)).unwrap().glowing);
        assert_eq!(
            dst_mca.block_entities.get(&(3, 64, 2)).unwrap().patterns[0].color,
            "yellow"
        );
        assert_eq!(
            dst_mca.block_entities.get(&(4, 64, 2)).unwrap().items[0].id,
            "minecraft:book"
        );
        assert_eq!(dst_mca.display_entities.len(), 3);
        assert!(
            dst_mca
                .display_entities
                .iter()
                .any(|d| d.kind == "text_display" && d.text == "Hello v0.9.2" && d.bold)
        );
        assert!(
            dst_mca
                .display_entities
                .iter()
                .any(|d| d.kind == "item_display" && d.item_id == "minecraft:nether_star")
        );

        // 2. Litematica .litematic roundtrip (TileEntities + Display Entities)
        let exp_lit = export_litematic(&src, None, &tmp, Some("rt_lit"), None).unwrap();
        let mut dst_lit = World::new(&assets);
        let opts_off = ImportOptions {
            offset: [2, 64, 2],
            clear_first: true,
            ..ImportOptions::default()
        };
        import_world_or_schem(&mut dst_lit, Path::new(&exp_lit.path), &opts_off).unwrap();
        assert_eq!(
            dst_lit.block_entities.get(&(2, 64, 2)).unwrap().front_lines[0],
            "Ouranix"
        );
        assert_eq!(
            dst_lit
                .block_entities
                .get(&(3, 64, 2))
                .unwrap()
                .patterns
                .len(),
            1
        );
        assert_eq!(
            dst_lit.block_entities.get(&(4, 64, 2)).unwrap().items.len(),
            1
        );
        assert_eq!(dst_lit.display_entities.len(), 3);

        // 3. Sponge .schem v3 roundtrip (BlockEntities + Display Entities)
        let exp_sch = export_schem_v3(&src, None, &tmp, Some("rt_sch"), None).unwrap();
        let mut dst_sch = World::new(&assets);
        import_world_or_schem(&mut dst_sch, Path::new(&exp_sch.path), &opts_off).unwrap();
        assert_eq!(
            dst_sch.block_entities.get(&(2, 64, 2)).unwrap().front_lines[0],
            "Ouranix"
        );
        assert_eq!(
            dst_sch
                .block_entities
                .get(&(3, 64, 2))
                .unwrap()
                .patterns
                .len(),
            1
        );
        assert_eq!(
            dst_sch.block_entities.get(&(4, 64, 2)).unwrap().items.len(),
            1
        );
        assert_eq!(dst_sch.display_entities.len(), 3);

        // 4. Corrupt / deeply nested (including 10,000-level adversarial nesting) / bogus-length NBT MUST return Err without panicking!
        let mut deep_nbt = vec![10u8, 0, 0];
        for _ in 0..10_000 {
            deep_nbt.extend_from_slice(&[10, 0, 1, b'a']);
        }
        assert!(NbtCur::new(&deep_nbt).parse_root().is_err());

        let huge_int_arr = vec![10, 0, 0, 11, 0, 1, b'x', 0x7F, 0xFF, 0xFF, 0xFF];
        assert!(NbtCur::new(&huge_int_arr).parse_root().is_err());

        // 4b. Adversarial NBT width bombs (huge list len, negative len, TAG_End list, empty-compound heap bomb)
        let mut wide_list = vec![10, 0, 0, 9, 0, 1, b'l', 10]; // TAG_List of TAG_Compound
        wide_list.extend_from_slice(&10_000_000i32.to_be_bytes());
        assert!(
            NbtCur::new(&wide_list).parse_root().is_err(),
            "10M-element NBT List width bomb must be rejected!"
        );

        let mut neg_list = vec![10, 0, 0, 9, 0, 1, b'l', 3];
        neg_list.extend_from_slice(&(-5i32).to_be_bytes());
        assert!(
            NbtCur::new(&neg_list).parse_root().is_err(),
            "Negative NBT List length must be rejected!"
        );

        let mut end_list = vec![10, 0, 0, 9, 0, 1, b'l', 0];
        end_list.extend_from_slice(&100i32.to_be_bytes());
        assert!(
            NbtCur::new(&end_list).parse_root().is_err(),
            "Non-empty TAG_End List must be rejected!"
        );

        // Heap-expansion bomb: 600,000 empty compounds (600 KB raw -> would exceed MAX_NBT_LIST_LEN)
        let mut empty_comp_bomb = vec![10, 0, 0, 9, 0, 1, b'c', 10];
        empty_comp_bomb.extend_from_slice(&600_000i32.to_be_bytes());
        empty_comp_bomb.extend(std::iter::repeat_n(0u8, 600_000));
        empty_comp_bomb.push(0);
        assert!(
            NbtCur::new(&empty_comp_bomb).parse_root().is_err(),
            "600k empty-compound heap bomb must be rejected!"
        );

        // 5. Adversarial gzip bomb (> MAX_DECOMPRESSED_NBT_BYTES) must be rejected cleanly by decompress_nbt_auto
        {
            use flate2::Compression;
            use flate2::write::GzEncoder;
            use std::io::Write;
            let mut enc = GzEncoder::new(Vec::new(), Compression::fast());
            let zeros = vec![0u8; 1024 * 1024];
            for _ in 0..130 {
                // 130 MiB of zeros > 128 MiB MAX_DECOMPRESSED_NBT_BYTES, compresses to ~130 KiB!
                enc.write_all(&zeros).unwrap();
            }
            let bomb = enc.finish().unwrap();
            assert!(
                decompress_nbt_auto(&bomb).is_err(),
                "130 MiB zero-byte gzip bomb MUST be rejected!"
            );
        }

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_schematic_rotation_mirror_and_header_inspection() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp =
            std::env::temp_dir().join(format!("ouranix_test_import_rot_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        // Asymmetric 3x1x2 footprint: stair at (0,0,0) facing north, log along X at (2,0,0), gold marker at (0,0,1)
        let mut src = World::new_with_auto_mc_jar(&assets, false);
        let stair_n = src
            .palette
            .get_or_insert("minecraft:oak_stairs[facing=north,half=bottom]");
        let log_x = src.palette.get_or_insert("minecraft:oak_log[axis=x]");
        let gold = src.palette.get_or_insert("minecraft:gold_block");
        src.set_id(0, 64, 0, stair_n);
        src.set_id(2, 64, 0, log_x);
        src.set_id(0, 64, 1, gold);

        let exp_lit = export_litematic(&src, None, &tmp, Some("rot_lit"), None).unwrap();
        let lit_bytes = fs::read(&exp_lit.path).unwrap();
        let hdr = inspect_schematic_header(&lit_bytes, "rot_lit.litematic").unwrap();
        assert_eq!(hdr.size, [3, 1, 2]);
        assert!(hdr.format.starts_with("litematic"));

        // Rotate 90° CW: width/depth swap to [2, 1, 3]; north stair -> east; axis=x log -> axis=z
        let mut dst90 = World::new_with_auto_mc_jar(&assets, false);
        let (rep90, _, _) = import_schematic_bytes(
            &mut dst90,
            &lit_bytes,
            "rot_lit.litematic",
            &ImportOptions {
                offset: [0, 64, 0],
                rotate_y: 90,
                skip_air: true,
                ..ImportOptions::default()
            },
        )
        .unwrap();
        assert_eq!(rep90.size, [2, 1, 3]);
        assert_eq!(rep90.blocks_placed, 3);
        // Find rotated stair & log in dst90
        let mut found_east_stair = false;
        let mut found_z_log = false;
        for x in 0..2 {
            for z in 0..3 {
                let id = dst90.get_id(x, 64, z);
                if id != 0 {
                    let spec = &dst90.palette.vis(id).full_spec;
                    if spec.contains("oak_stairs") && spec.contains("facing=east") {
                        found_east_stair = true;
                    }
                    if spec.contains("oak_log") && spec.contains("axis=z") {
                        found_z_log = true;
                    }
                }
            }
        }
        assert!(
            found_east_stair,
            "90° CW rotation must turn north stair to east"
        );
        assert!(
            found_z_log,
            "90° CW rotation must turn axis=x log to axis=z"
        );

        // Sponge .schem v3 with mirror_x + 180° rotation: north stair -> south
        let exp_sch = export_schem_v3(&src, None, &tmp, Some("rot_sch"), None).unwrap();
        let sch_bytes = fs::read(&exp_sch.path).unwrap();
        let mut dst180 = World::new_with_auto_mc_jar(&assets, false);
        let (rep180, _, _) = import_schematic_bytes(
            &mut dst180,
            &sch_bytes,
            "rot_sch.schem",
            &ImportOptions {
                offset: [10, 64, 10],
                rotate_y: 180,
                mirror_x: true,
                skip_air: true,
                ..ImportOptions::default()
            },
        )
        .unwrap();
        assert_eq!(rep180.blocks_placed, 3);
        let mut found_south_stair = false;
        for x in 10..13 {
            for z in 10..12 {
                let id = dst180.get_id(x, 64, z);
                if id != 0 && dst180.palette.vis(id).full_spec.contains("facing=south") {
                    found_south_stair = true;
                }
            }
        }
        assert!(
            found_south_stair,
            "180° rotation must turn north stair to south"
        );

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_legacy_schematic_flattening_and_skip_air_overlay() {
        use flate2::Compression;
        use flate2::write::GzEncoder;
        use std::io::Write;

        // Build a minimal 2x1x2 MCEdit legacy `.schematic` NBT:
        // (0,0,0)=stone (1:0), (1,0,0)=red_wool (35:14), (0,0,1)=oak_stairs (53:2), (1,0,1)=air (0:0)
        let mut nbt = Vec::new();
        let push_str = |buf: &mut Vec<u8>, s: &str| {
            buf.extend_from_slice(&(s.len() as u16).to_be_bytes());
            buf.extend_from_slice(s.as_bytes());
        };
        nbt.push(10); // TAG_Compound root
        push_str(&mut nbt, "Schematic");
        for (name, val) in [("Width", 2i16), ("Height", 1i16), ("Length", 2i16)] {
            nbt.push(2); // TAG_Short
            push_str(&mut nbt, name);
            nbt.extend_from_slice(&val.to_be_bytes());
        }
        nbt.push(7); // TAG_Byte_Array Blocks
        push_str(&mut nbt, "Blocks");
        nbt.extend_from_slice(&4i32.to_be_bytes());
        nbt.extend_from_slice(&[1u8, 35u8, 53u8, 0u8]);
        nbt.push(7); // TAG_Byte_Array Data
        push_str(&mut nbt, "Data");
        nbt.extend_from_slice(&4i32.to_be_bytes());
        nbt.extend_from_slice(&[0u8, 14u8, 2u8, 0u8]);
        nbt.push(0); // TAG_End

        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        gz.write_all(&nbt).unwrap();
        let schem_bytes = gz.finish().unwrap();

        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new_with_auto_mc_jar(&assets, false);
        let gold = w.palette.get_or_insert("minecraft:gold_block");
        w.set_id(1, 64, 1, gold);

        // 1. skip_air = true MUST preserve the existing gold_block at (1, 64, 1)
        let (rep_keep, _, _) = import_schematic_bytes(
            &mut w,
            &schem_bytes,
            "legacy.schematic",
            &ImportOptions {
                offset: [0, 64, 0],
                skip_air: true,
                ..ImportOptions::default()
            },
        )
        .unwrap();
        assert_eq!(rep_keep.format, "legacy_schematic");
        assert_eq!(rep_keep.blocks_placed, 3);
        assert_eq!(w.palette.vis(w.get_id(0, 64, 0)).base_name, "stone");
        assert_eq!(w.palette.vis(w.get_id(1, 64, 0)).base_name, "red_wool");
        assert_eq!(w.palette.vis(w.get_id(0, 64, 1)).base_name, "oak_stairs");
        assert_eq!(
            w.palette.vis(w.get_id(1, 64, 1)).base_name,
            "gold_block",
            "skip_air=true must preserve existing non-air block under schematic air cell"
        );

        // 2. skip_air = false MUST overwrite (1, 64, 1) with air
        let (rep_clear, _, _) = import_schematic_bytes(
            &mut w,
            &schem_bytes,
            "legacy.schematic",
            &ImportOptions {
                offset: [0, 64, 0],
                skip_air: false,
                ..ImportOptions::default()
            },
        )
        .unwrap();
        assert_eq!(rep_clear.blocks_placed, 4);
        assert_eq!(w.get_id(1, 64, 1), 0, "skip_air=false must clear air cell");
    }

    #[test]
    fn test_crop_window_and_negative_offset_bounds() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp =
            std::env::temp_dir().join(format!("ouranix_test_import_crop_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let mut src = World::new_with_auto_mc_jar(&assets, false);
        let stone = src.palette.get_or_insert("minecraft:stone_bricks");
        for x in 0..5 {
            for y in 0..2 {
                for z in 0..5 {
                    src.set_id(x, 64 + y, z, stone);
                }
            }
        }
        let exp = export_litematic(&src, None, &tmp, Some("crop_lit"), None).unwrap();
        let bytes = fs::read(&exp.path).unwrap();

        let mut dst = World::new_with_auto_mc_jar(&assets, false);
        let (rep, _, _) = import_schematic_bytes(
            &mut dst,
            &bytes,
            "crop_lit.litematic",
            &ImportOptions {
                offset: [-20, 40, -18],
                crop: Some([-19, -17, -17, -16]), // 3x2 XZ window * 2 height = 12 blocks
                skip_air: true,
                ..ImportOptions::default()
            },
        )
        .unwrap();
        assert_eq!(rep.blocks_placed, 12);
        assert_eq!(rep.bounds, Some([-19, 40, -17, -17, 41, -16]));
        assert_eq!(
            dst.get_id(-20, 40, -18),
            0,
            "Outside crop min must remain air"
        );
        assert_eq!(
            dst.get_id(-16, 40, -14),
            0,
            "Outside crop max must remain air"
        );
        assert_ne!(
            dst.get_id(-18, 41, -16),
            0,
            "Inside crop window must be populated"
        );

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_import_rejects_corrupt_truncated_and_unknown_schematics_cleanly() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new_with_auto_mc_jar(&assets, false);
        let opts = ImportOptions::default();

        // Empty bytes & random non-NBT garbage
        assert!(import_schematic_bytes(&mut w, &[], "empty.litematic", &opts).is_err());
        assert!(inspect_schematic_header(&[], "empty.litematic").is_err());
        assert!(
            import_schematic_bytes(&mut w, b"NOT_A_SCHEMATIC_AT_ALL", "bad.schem", &opts).is_err()
        );

        // Truncated gzip header
        assert!(
            import_schematic_bytes(
                &mut w,
                &[0x1f, 0x8b, 0x08, 0x00, 0x00],
                "trunc.litematic",
                &opts
            )
            .is_err()
        );

        // Valid empty NBT compound (neither litematic, schem, legacy schematic, nor vanilla .nbt)
        let empty_compound = [10u8, 0, 0, 0];
        let err =
            import_schematic_bytes(&mut w, &empty_compound, "unknown.nbt", &opts).unwrap_err();
        assert!(
            err.contains("Unrecognized schematic NBT") || err.contains("Unsupported schematic NBT"),
            "Unexpected error message: {err}"
        );

        // Nonexistent disk path
        let missing = std::env::temp_dir().join("ouranix_definitely_missing_999999.litematic");
        assert!(import_world_or_schem(&mut w, &missing, &opts).is_err());
    }

    #[test]
    fn test_unknown_modded_block_entities_preserved_losslessly_and_malformed_reported() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp =
            std::env::temp_dir().join(format!("ouranix_test_unknown_be_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        // Build a world with (a) an unknown modded BE (`create:mechanical_mixer`) carrying nested
        // compound + list + float + int_array + byte + string, and (b) an unstructured vanilla BE
        // (`minecraft:beacon` with `Levels` + `primary_effect`).
        let mut src = World::new_with_auto_mc_jar(&assets, false);
        let mixer_bid = src.palette.get_or_insert("create:mechanical_mixer");
        let beacon_bid = src.palette.get_or_insert("minecraft:beacon");
        src.set_id(0, 64, 0, mixer_bid);
        src.set_id(1, 64, 0, beacon_bid);

        let mut nested = BTreeMap::new();
        nested.insert("Running".to_string(), RawNbtValue::Byte(1));
        nested.insert("Speed".to_string(), RawNbtValue::Float(64.5));
        let mut mixer_raw = BTreeMap::new();
        mixer_raw.insert("Kinetic".to_string(), RawNbtValue::Compound(nested));
        mixer_raw.insert(
            "Tags".to_string(),
            RawNbtValue::List(
                8,
                vec![
                    RawNbtValue::String("brass".into()),
                    RawNbtValue::String("auto".into()),
                ],
            ),
        );
        mixer_raw.insert("Slots".to_string(), RawNbtValue::IntArray(vec![1, 2, 3]));
        src.set_block_entity(
            0,
            64,
            0,
            BlockEntityData {
                kind: "create:mechanical_mixer".into(),
                raw_id: Some("create:mechanical_mixer".into()),
                raw_nbt: Some(mixer_raw.clone()),
                ..Default::default()
            },
        );

        let mut beacon_raw = BTreeMap::new();
        beacon_raw.insert("Levels".to_string(), RawNbtValue::Int(4));
        beacon_raw.insert(
            "primary_effect".to_string(),
            RawNbtValue::String("minecraft:speed".into()),
        );
        src.set_block_entity(
            1,
            64,
            0,
            BlockEntityData {
                kind: "beacon".into(),
                raw_id: Some("minecraft:beacon".into()),
                raw_nbt: Some(beacon_raw.clone()),
                ..Default::default()
            },
        );

        // 1. Roundtrip via `.ouranix` OUR3 binary snapshot
        let ovz = crate::projects::encode_world_ovz(&src).unwrap();
        let mut dst_ovz = World::new_with_auto_mc_jar(&assets, false);
        crate::projects::decode_world_ovz(&mut dst_ovz, &ovz).unwrap();
        assert_eq!(
            dst_ovz
                .block_entities
                .get(&(0, 64, 0))
                .unwrap()
                .raw_id
                .as_deref(),
            Some("create:mechanical_mixer")
        );
        assert_eq!(
            dst_ovz
                .block_entities
                .get(&(0, 64, 0))
                .unwrap()
                .raw_nbt
                .as_ref(),
            Some(&mixer_raw)
        );
        assert_eq!(
            dst_ovz
                .block_entities
                .get(&(1, 64, 0))
                .unwrap()
                .raw_nbt
                .as_ref(),
            Some(&beacon_raw)
        );

        // 2. Roundtrip via Litematica `.litematic`, Sponge `.schem` v3, AND Anvil `.mca`!
        let exp_lit = export_litematic(&src, None, &tmp, Some("unk_lit"), None).unwrap();
        let exp_sch = export_schem_v3(&src, None, &tmp, Some("unk_sch"), None).unwrap();
        let exp_mca = export_world_mc12111(&src, &tmp, &assets, Some("unk_mca"), None).unwrap();

        for (label, path, offset) in [
            ("litematic", PathBuf::from(&exp_lit.path), [0, 64, 0]),
            ("schem_v3", PathBuf::from(&exp_sch.path), [0, 64, 0]),
            ("anvil_mca", PathBuf::from(&exp_mca.world_dir), [0, 0, 0]),
        ] {
            let mut dst = World::new_with_auto_mc_jar(&assets, false);
            let (rep, _, _) = import_world_or_schem(
                &mut dst,
                &path,
                &ImportOptions {
                    offset,
                    clear_first: true,
                    ..ImportOptions::default()
                },
            )
            .unwrap();
            assert_eq!(
                rep.block_entities_loaded, 2,
                "{label}: expected 2 BEs loaded, got {rep:?}"
            );
            assert_eq!(
                rep.unknown_block_entities_preserved, 2,
                "{label}: expected 2 unknown/unstructured BEs preserved via raw NBT"
            );
            assert!(
                rep.dropped_block_entities.is_empty(),
                "{label}: expected 0 dropped BEs"
            );
            let got_mixer = dst
                .block_entities
                .get(&(0, 64, 0))
                .unwrap_or_else(|| panic!("{label}: create:mechanical_mixer BE was dropped!"));
            assert_eq!(got_mixer.raw_id.as_deref(), Some("create:mechanical_mixer"));
            assert_eq!(
                got_mixer.raw_nbt.as_ref(),
                Some(&mixer_raw),
                "{label}: mechanical_mixer raw NBT mutated"
            );
            let got_beacon = dst
                .block_entities
                .get(&(1, 64, 0))
                .unwrap_or_else(|| panic!("{label}: minecraft:beacon BE was dropped!"));
            assert_eq!(got_beacon.raw_nbt.as_ref(), Some(&beacon_raw));
        }

        // 3. Sponge `.schem` with a malformed BE missing `Id` MUST be reported in `dropped_block_entities`!
        let mut bad_schem_nbt = Vec::new();
        let push_s = |buf: &mut Vec<u8>, s: &str| {
            buf.extend_from_slice(&(s.len() as u16).to_be_bytes());
            buf.extend_from_slice(s.as_bytes());
        };
        bad_schem_nbt.push(10);
        push_s(&mut bad_schem_nbt, "Schematic");
        bad_schem_nbt.push(3);
        push_s(&mut bad_schem_nbt, "Version");
        bad_schem_nbt.extend_from_slice(&2i32.to_be_bytes());
        for (k, v) in [("Width", 1i16), ("Height", 1i16), ("Length", 1i16)] {
            bad_schem_nbt.push(2);
            push_s(&mut bad_schem_nbt, k);
            bad_schem_nbt.extend_from_slice(&v.to_be_bytes());
        }
        bad_schem_nbt.push(10);
        push_s(&mut bad_schem_nbt, "Palette");
        bad_schem_nbt.push(3);
        push_s(&mut bad_schem_nbt, "minecraft:stone");
        bad_schem_nbt.extend_from_slice(&0i32.to_be_bytes());
        bad_schem_nbt.push(0); // end Palette
        bad_schem_nbt.push(7);
        push_s(&mut bad_schem_nbt, "BlockData");
        bad_schem_nbt.extend_from_slice(&1i32.to_be_bytes());
        bad_schem_nbt.push(0);
        // BlockEntities: 1 compound with Pos=[0,0,0] but NO Id/id!
        bad_schem_nbt.push(9);
        push_s(&mut bad_schem_nbt, "BlockEntities");
        bad_schem_nbt.push(10); // list of Compound
        bad_schem_nbt.extend_from_slice(&1i32.to_be_bytes());
        bad_schem_nbt.push(11);
        push_s(&mut bad_schem_nbt, "Pos");
        bad_schem_nbt.extend_from_slice(&3i32.to_be_bytes());
        for c in [0i32, 0, 0] {
            bad_schem_nbt.extend_from_slice(&c.to_be_bytes());
        }
        bad_schem_nbt.push(0); // end compound #0
        bad_schem_nbt.push(0); // end Schematic

        let mut dst_bad = World::new_with_auto_mc_jar(&assets, false);
        let (bad_rep, _, _) = import_schematic_bytes(
            &mut dst_bad,
            &bad_schem_nbt,
            "missing_be_id.schem",
            &ImportOptions::default(),
        )
        .unwrap();
        assert_eq!(
            bad_rep.dropped_block_entities.len(),
            1,
            "Malformed BE missing Id must be surfaced in dropped_block_entities: {bad_rep:?}"
        );
        assert!(bad_rep.dropped_block_entities[0].contains("missing_id"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_subvoxel_copycat_mirror_flip_multiversion_1201_to_12111_matrix() {
        use crate::export_mca::export_litematic_with_version;
        use crate::mc_version::McVersion;

        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp = std::env::temp_dir().join(format!(
            "ouranix_test_copycat_mirror_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        // Fixture 1: MC 1.20.1 `create:copycat_step[facing=east]` wrapping directional
        // `minecraft:oak_stairs[facing=east,half=bottom,shape=outer_left]` -> mirror_x -> export MC 1.21.11!
        let mut src1 = World::new_with_auto_mc_jar(&assets, false);
        src1.mc_version = McVersion::V1_20_1;
        let cc_step = src1
            .palette
            .get_or_insert("create:copycat_step[facing=east,half=bottom]");
        src1.set_id(0, 64, 0, cc_step);
        src1.set_block_entity(
            0,
            64,
            0,
            BlockEntityData {
                kind: "create:copycat".into(),
                copycat: Some(crate::world::CopycatData {
                    be_id: "create:copycat".into(),
                    material: Some(
                        "minecraft:oak_stairs[facing=east,half=bottom,shape=outer_left]".into(),
                    ),
                    consumed_item: Some("minecraft:oak_stairs".into()),
                    material_data: BTreeMap::new(),
                }),
                ..Default::default()
            },
        );
        let f1_120 = export_litematic_with_version(
            &src1,
            None,
            &tmp,
            Some("f1_1201"),
            Some(McVersion::V1_20_1),
            None,
        )
        .unwrap();
        let mut mid1 = World::new_with_auto_mc_jar(&assets, false);
        import_world_or_schem(
            &mut mid1,
            Path::new(&f1_120.path),
            &ImportOptions {
                offset: [0, 64, 0],
                mirror_x: true,
                clear_first: true,
                ..ImportOptions::default()
            },
        )
        .unwrap();
        let f1_121 = export_litematic_with_version(
            &mid1,
            None,
            &tmp,
            Some("f1_12111"),
            Some(McVersion::V1_21_11),
            None,
        )
        .unwrap();
        let mut out1 = World::new_with_auto_mc_jar(&assets, false);
        import_world_or_schem(
            &mut out1,
            Path::new(&f1_121.path),
            &ImportOptions {
                offset: [0, 64, 0],
                clear_first: true,
                ..ImportOptions::default()
            },
        )
        .unwrap();
        let out1_spec = &out1.palette.vis(out1.get_id(0, 64, 0)).full_spec;
        assert!(
            out1_spec.contains("facing=west"),
            "Fixture 1 outer copycat_step facing must mirror east->west: {out1_spec}"
        );
        let out1_mat = out1
            .block_entities
            .get(&(0, 64, 0))
            .and_then(|b| b.copycat.as_ref())
            .and_then(|c| c.material.as_deref())
            .expect("Fixture 1 copycat Material must survive 1.20.1 -> mirror_x -> 1.21.11");
        assert!(
            out1_mat.contains("facing=west") && out1_mat.contains("shape=outer_right"),
            "Fixture 1 inner copycat Material must also mirror facing east->west & shape outer_left->outer_right, got: {out1_mat}"
        );

        // Fixture 2: MC 1.20.1 `copycats:copycat_byte` (`copycats:multistate_copycat`) with directional
        // octant sub-part keys (`top_north_east`, `bottom_south_west`) -> mirror_x -> export MC 1.21.11!
        let mut src2 = World::new_with_auto_mc_jar(&assets, false);
        src2.mc_version = McVersion::V1_20_1;
        let cc_byte = src2.palette.get_or_insert("copycats:copycat_byte");
        src2.set_id(0, 64, 0, cc_byte);
        let mut md = BTreeMap::new();
        md.insert(
            "top_north_east".to_string(),
            crate::world::CopycatSubMaterial {
                material: "minecraft:spruce_planks".into(),
                consumed_item: Some("minecraft:spruce_planks".into()),
            },
        );
        md.insert(
            "bottom_south_west".to_string(),
            crate::world::CopycatSubMaterial {
                material: "minecraft:oak_stairs[facing=east,half=bottom]".into(),
                consumed_item: Some("minecraft:oak_stairs".into()),
            },
        );
        src2.set_block_entity(
            0,
            64,
            0,
            BlockEntityData {
                kind: "copycats:multistate_copycat".into(),
                copycat: Some(crate::world::CopycatData {
                    be_id: "copycats:multistate_copycat".into(),
                    material: None,
                    consumed_item: None,
                    material_data: md,
                }),
                ..Default::default()
            },
        );
        let f2_120 = export_litematic_with_version(
            &src2,
            None,
            &tmp,
            Some("f2_1201"),
            Some(McVersion::V1_20_1),
            None,
        )
        .unwrap();
        let mut mid2 = World::new_with_auto_mc_jar(&assets, false);
        import_world_or_schem(
            &mut mid2,
            Path::new(&f2_120.path),
            &ImportOptions {
                offset: [0, 64, 0],
                mirror_x: true,
                clear_first: true,
                ..ImportOptions::default()
            },
        )
        .unwrap();
        let f2_121 = export_litematic_with_version(
            &mid2,
            None,
            &tmp,
            Some("f2_12111"),
            Some(McVersion::V1_21_11),
            None,
        )
        .unwrap();
        let mut out2 = World::new_with_auto_mc_jar(&assets, false);
        import_world_or_schem(
            &mut out2,
            Path::new(&f2_121.path),
            &ImportOptions {
                offset: [0, 64, 0],
                clear_first: true,
                ..ImportOptions::default()
            },
        )
        .unwrap();
        let out2_md = &out2
            .block_entities
            .get(&(0, 64, 0))
            .unwrap()
            .copycat
            .as_ref()
            .unwrap()
            .material_data;
        assert!(
            out2_md.contains_key("top_north_west"),
            "Fixture 2 copycat_byte octant key top_north_east must mirror to top_north_west: {out2_md:?}"
        );
        assert!(
            out2_md
                .get("bottom_south_east")
                .is_some_and(|s| s.material.contains("facing=west")),
            "Fixture 2 bottom_south_west must mirror to bottom_south_east with facing=west: {out2_md:?}"
        );

        // Fixture 3: Vanilla directional sub-voxels (`stairs`, `door`, `trapdoor`, `rail`, `sign`)
        // exported from MC 1.20.1 -> mirror_x -> exported to MC 1.21.11 AND MC 26.3!
        let mut src3 = World::new_with_auto_mc_jar(&assets, false);
        let b_stair = src3
            .palette
            .get_or_insert("minecraft:oak_stairs[facing=east,half=bottom,shape=inner_left]");
        let b_door = src3
            .palette
            .get_or_insert("minecraft:oak_door[facing=east,half=lower,hinge=left,open=false]");
        let b_trap = src3
            .palette
            .get_or_insert("minecraft:oak_trapdoor[facing=east,half=top,open=true]");
        let b_rail = src3
            .palette
            .get_or_insert("minecraft:rail[shape=ascending_east]");
        let b_curve_rail = src3
            .palette
            .get_or_insert("minecraft:rail[shape=north_east]");
        src3.set_id(0, 64, 0, b_stair);
        src3.set_id(1, 64, 0, b_door);
        src3.set_id(2, 64, 0, b_trap);
        src3.set_id(3, 64, 0, b_rail);
        src3.set_id(4, 64, 0, b_curve_rail);
        let f3_120 = export_litematic_with_version(
            &src3,
            None,
            &tmp,
            Some("f3_1201"),
            Some(McVersion::V1_20_1),
            None,
        )
        .unwrap();
        let mut mid3 = World::new_with_auto_mc_jar(&assets, false);
        import_world_or_schem(
            &mut mid3,
            Path::new(&f3_120.path),
            &ImportOptions {
                offset: [0, 64, 0],
                mirror_x: true,
                clear_first: true,
                ..ImportOptions::default()
            },
        )
        .unwrap();
        for target_ver in [McVersion::V1_21_11, McVersion::V26_3] {
            let f3_exp = export_litematic_with_version(
                &mid3,
                None,
                &tmp,
                Some(&format!("f3_{}", target_ver.as_str().replace('.', "_"))),
                Some(target_ver),
                None,
            )
            .unwrap();
            let mut out3 = World::new_with_auto_mc_jar(&assets, false);
            import_world_or_schem(
                &mut out3,
                Path::new(&f3_exp.path),
                &ImportOptions {
                    offset: [0, 64, 0],
                    clear_first: true,
                    ..ImportOptions::default()
                },
            )
            .unwrap();
            // After mirror_x on width 5: x=0->4 (stair), x=1->3 (door), x=2->2 (trap), x=3->1 (rail), x=4->0 (curve_rail)
            let s_stair = &out3.palette.vis(out3.get_id(4, 64, 0)).full_spec;
            let s_door = &out3.palette.vis(out3.get_id(3, 64, 0)).full_spec;
            let s_trap = &out3.palette.vis(out3.get_id(2, 64, 0)).full_spec;
            let s_rail = &out3.palette.vis(out3.get_id(1, 64, 0)).full_spec;
            let s_curve = &out3.palette.vis(out3.get_id(0, 64, 0)).full_spec;
            assert!(
                s_stair.contains("facing=west") && s_stair.contains("shape=inner_right"),
                "{target_ver:?} stair mirror failed: {s_stair}"
            );
            assert!(
                s_door.contains("facing=west") && s_door.contains("hinge=right"),
                "{target_ver:?} door mirror failed: {s_door}"
            );
            assert!(
                s_trap.contains("facing=west"),
                "{target_ver:?} trapdoor mirror failed: {s_trap}"
            );
            assert!(
                s_rail.contains("shape=ascending_west"),
                "{target_ver:?} ascending rail mirror failed: {s_rail}"
            );
            assert!(
                s_curve.contains("shape=north_west"),
                "{target_ver:?} curved rail mirror failed: {s_curve}"
            );
        }

        let _ = fs::remove_dir_all(&tmp);
    }
}
