use super::*;

// ============================================================================
// Pure-Rust Lightweight Big-Endian NBT Reader
// (Supports Anvil .mca, Litematica .litematic, Sponge .schem v2/v3,
//  Legacy MCEdit .schematic, and Vanilla Structure .nbt)
// ============================================================================
#[derive(Debug)]
pub(super) enum NbtVal {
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
    pub(super) fn as_compound(&self) -> Option<&HashMap<String, NbtVal>> {
        match self {
            NbtVal::Compound(m) => Some(m),
            _ => None,
        }
    }
    pub(super) fn as_list(&self) -> Option<&Vec<NbtVal>> {
        match self {
            NbtVal::List(_, v) => Some(v),
            _ => None,
        }
    }
    pub(super) fn as_str(&self) -> Option<&str> {
        match self {
            NbtVal::String(s) => Some(s.as_str()),
            _ => None,
        }
    }
    pub(super) fn as_i32(&self) -> Option<i32> {
        match self {
            NbtVal::Byte(v) => Some(*v as i32),
            NbtVal::Short(v) => Some(*v as i32),
            NbtVal::Int(v) => Some(*v),
            NbtVal::Long(v) => Some(*v as i32),
            _ => None,
        }
    }
    pub(super) fn as_f32(&self) -> Option<f32> {
        match self {
            NbtVal::Float(v) => Some(*v),
            NbtVal::Double(v) => Some(*v as f32),
            NbtVal::Int(v) => Some(*v as f32),
            NbtVal::Short(v) => Some(*v as f32),
            NbtVal::Byte(v) => Some(*v as f32),
            _ => None,
        }
    }
    pub(super) fn as_f64(&self) -> Option<f64> {
        match self {
            NbtVal::Double(v) => Some(*v),
            NbtVal::Float(v) => Some(*v as f64),
            NbtVal::Int(v) => Some(*v as f64),
            NbtVal::Long(v) => Some(*v as f64),
            _ => None,
        }
    }
    pub(super) fn as_byte_array(&self) -> Option<&[u8]> {
        match self {
            NbtVal::ByteArray(b) => Some(b.as_slice()),
            _ => None,
        }
    }
    pub(super) fn as_int_array(&self) -> Option<&[i32]> {
        match self {
            NbtVal::IntArray(v) => Some(v.as_slice()),
            _ => None,
        }
    }
    pub(super) fn as_long_array(&self) -> Option<&[i64]> {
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

pub(super) struct NbtCur<'a> {
    data: &'a [u8],
    pos: usize,
    nodes: usize,
    alloc_bytes: usize,
}

impl<'a> NbtCur<'a> {
    pub(super) fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            nodes: 0,
            alloc_bytes: 0,
        }
    }
    pub(super) fn charge(&mut self, nodes: usize, bytes: usize) -> Result<(), String> {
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
    pub(super) fn non_neg_len(&mut self, max_len: usize, kind: &str) -> Result<usize, String> {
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
    pub(super) fn advance(&mut self, n: usize) -> Result<(), String> {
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
    pub(super) fn u8(&mut self) -> Result<u8, String> {
        if self.pos >= self.data.len() {
            return Err("NBT EOF".to_string());
        }
        let v = self.data[self.pos];
        self.pos += 1;
        Ok(v)
    }
    pub(super) fn i16(&mut self) -> Result<i16, String> {
        if self.pos + 2 > self.data.len() {
            return Err("NBT EOF i16".to_string());
        }
        let v = i16::from_be_bytes([self.data[self.pos], self.data[self.pos + 1]]);
        self.pos += 2;
        Ok(v)
    }
    pub(super) fn u16(&mut self) -> Result<u16, String> {
        Ok(self.i16()? as u16)
    }
    pub(super) fn i32(&mut self) -> Result<i32, String> {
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
    pub(super) fn i64(&mut self) -> Result<i64, String> {
        if self.pos + 8 > self.data.len() {
            return Err("NBT EOF i64".to_string());
        }
        let mut b = [0u8; 8];
        b.copy_from_slice(&self.data[self.pos..self.pos + 8]);
        self.pos += 8;
        Ok(i64::from_be_bytes(b))
    }
    pub(super) fn str_raw(&mut self) -> Result<String, String> {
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
    pub(super) fn skip_payload(&mut self, tag: u8, depth: u32) -> Result<(), String> {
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
    pub(super) fn read_payload(&mut self, tag: u8, depth: u32) -> Result<NbtVal, String> {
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
    pub(super) fn parse_root(&mut self) -> Result<HashMap<String, NbtVal>, String> {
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

pub(super) fn decompress_nbt_auto(raw: &[u8]) -> Result<Vec<u8>, String> {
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

pub(super) fn palette_entry_to_spec(entry: &HashMap<String, NbtVal>) -> String {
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

pub use ouranix_io::codecs::{decode_varints, unpack_litematica_block_states};
