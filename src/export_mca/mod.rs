use crate::mc_version::McVersion;
use crate::world::{World, sec_idx};
use flate2::Compression;
use flate2::write::{GzEncoder, ZlibEncoder};
use rayon::prelude::*;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

pub const DATA_VERSION_1_21_11: i32 = 4671;

// ---------------------------------------------------------------------------
// Compact Native Big-Endian NBT Writer (Zero external NBT crate bloat!)
// ---------------------------------------------------------------------------
pub(super) struct NbtBuf(Vec<u8>);

impl NbtBuf {
    pub(super) fn new() -> Self {
        Self(Vec::with_capacity(4096))
    }
    pub(super) fn write_str_raw(&mut self, s: &str) {
        let b = s.as_bytes();
        self.0.extend_from_slice(&(b.len() as u16).to_be_bytes());
        self.0.extend_from_slice(b);
    }
    pub(super) fn tag_hdr(&mut self, tag: u8, name: &str) {
        self.0.push(tag);
        self.write_str_raw(name);
    }
    pub(super) fn byte(&mut self, name: &str, v: i8) {
        self.tag_hdr(1, name);
        self.0.push(v as u8);
    }
    pub(super) fn short(&mut self, name: &str, v: i16) {
        self.tag_hdr(2, name);
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    pub(super) fn int(&mut self, name: &str, v: i32) {
        self.tag_hdr(3, name);
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    pub(super) fn long(&mut self, name: &str, v: i64) {
        self.tag_hdr(4, name);
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    pub(super) fn float(&mut self, name: &str, v: f32) {
        self.tag_hdr(5, name);
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    pub(super) fn double(&mut self, name: &str, v: f64) {
        self.tag_hdr(6, name);
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    pub(super) fn write_raw_nbt_payload(&mut self, v: &crate::world::RawNbtValue) {
        use crate::world::RawNbtValue;
        match v {
            RawNbtValue::Byte(x) => self.0.push(*x as u8),
            RawNbtValue::Short(x) => self.0.extend_from_slice(&x.to_be_bytes()),
            RawNbtValue::Int(x) => self.0.extend_from_slice(&x.to_be_bytes()),
            RawNbtValue::Long(x) => self.0.extend_from_slice(&x.to_be_bytes()),
            RawNbtValue::Float(x) => self.0.extend_from_slice(&x.to_be_bytes()),
            RawNbtValue::Double(x) => self.0.extend_from_slice(&x.to_be_bytes()),
            RawNbtValue::ByteArray(vals) => {
                self.0.extend_from_slice(&(vals.len() as i32).to_be_bytes());
                self.0.extend_from_slice(vals);
            }
            RawNbtValue::String(s) => self.write_str_raw(s),
            RawNbtValue::List(elem_tag, items) => {
                let eff_tag = if items.is_empty() {
                    *elem_tag
                } else {
                    raw_nbt_tag_id(&items[0])
                };
                self.0.push(eff_tag);
                self.0
                    .extend_from_slice(&(items.len() as i32).to_be_bytes());
                for it in items {
                    self.write_raw_nbt_payload(it);
                }
            }
            RawNbtValue::Compound(map) => {
                for (k, val) in map {
                    self.write_raw_nbt_entry(k, val);
                }
                self.end_compound();
            }
            RawNbtValue::IntArray(vals) => {
                self.0.extend_from_slice(&(vals.len() as i32).to_be_bytes());
                for &x in vals {
                    self.0.extend_from_slice(&x.to_be_bytes());
                }
            }
            RawNbtValue::LongArray(vals) => {
                self.0.extend_from_slice(&(vals.len() as i32).to_be_bytes());
                for &x in vals {
                    self.0.extend_from_slice(&x.to_be_bytes());
                }
            }
        }
    }
    pub(super) fn write_raw_nbt_entry(&mut self, name: &str, v: &crate::world::RawNbtValue) {
        use crate::world::RawNbtValue;
        match v {
            RawNbtValue::Byte(x) => self.byte(name, *x),
            RawNbtValue::Short(x) => self.short(name, *x),
            RawNbtValue::Int(x) => self.int(name, *x),
            RawNbtValue::Long(x) => self.long(name, *x),
            RawNbtValue::Float(x) => self.float(name, *x),
            RawNbtValue::Double(x) => self.double(name, *x),
            RawNbtValue::ByteArray(vals) => self.byte_array(name, vals),
            RawNbtValue::String(s) => self.string(name, s),
            RawNbtValue::List(elem_tag, items) => {
                let eff_tag = if items.is_empty() {
                    *elem_tag
                } else {
                    raw_nbt_tag_id(&items[0])
                };
                self.start_list(name, eff_tag, items.len() as i32);
                for it in items {
                    self.write_raw_nbt_payload(it);
                }
            }
            RawNbtValue::Compound(map) => {
                self.start_compound(name);
                for (k, val) in map {
                    self.write_raw_nbt_entry(k, val);
                }
                self.end_compound();
            }
            RawNbtValue::IntArray(vals) => self.int_array(name, vals),
            RawNbtValue::LongArray(vals) => self.long_array(name, vals),
        }
    }
    pub(super) fn write_f32_raw(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    pub(super) fn write_f64_raw(&mut self, v: f64) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    pub(super) fn byte_array(&mut self, name: &str, vals: &[u8]) {
        self.tag_hdr(7, name);
        self.0.extend_from_slice(&(vals.len() as i32).to_be_bytes());
        self.0.extend_from_slice(vals);
    }
    pub(super) fn string(&mut self, name: &str, v: &str) {
        self.tag_hdr(8, name);
        self.write_str_raw(v);
    }
    pub(super) fn int_array(&mut self, name: &str, vals: &[i32]) {
        self.tag_hdr(11, name);
        self.0.extend_from_slice(&(vals.len() as i32).to_be_bytes());
        for &v in vals {
            self.0.extend_from_slice(&v.to_be_bytes());
        }
    }
    pub(super) fn long_array(&mut self, name: &str, vals: &[i64]) {
        self.tag_hdr(12, name);
        self.0.extend_from_slice(&(vals.len() as i32).to_be_bytes());
        for &v in vals {
            self.0.extend_from_slice(&v.to_be_bytes());
        }
    }
    pub(super) fn start_compound(&mut self, name: &str) {
        self.tag_hdr(10, name);
    }
    pub(super) fn end_compound(&mut self) {
        self.0.push(0);
    }
    pub(super) fn start_list(&mut self, name: &str, elem_tag: u8, len: i32) {
        self.tag_hdr(9, name);
        self.0.push(elem_tag);
        self.0.extend_from_slice(&len.to_be_bytes());
    }
}

/// Pack arbitrary palette / heightmap indices into MC 1.16+ non-spanning 64-bit long array
pub(super) fn pack_indices_be(indices: &[u32], bits: usize) -> Vec<i64> {
    let per_long = 64 / bits;
    let num_longs = indices.len().div_ceil(per_long);
    let mut out = vec![0i64; num_longs];
    for (i, &val) in indices.iter().enumerate() {
        let li = i / per_long;
        let bit_off = (i % per_long) * bits;
        out[li] |= ((val as u64) << bit_off) as i64;
    }
    out
}

/// Parse "minecraft:oak_stairs[facing=north,half=bottom]" -> ("minecraft:oak_stairs", [("facing","north"), ...])
/// Automatically strips Ouranix-internal virtual visual properties (such as `ouranix_head=...`) so ALL exports are 100% pure vanilla!
pub(super) fn parse_spec_props(full_spec: &str) -> (&str, Vec<(&str, &str)>) {
    match full_spec.find('[') {
        Some(i) => {
            let name = &full_spec[..i];
            let inner = full_spec[i + 1..].trim_end_matches(']');
            let mut props = Vec::new();
            for kv in inner.split(',') {
                if let Some(eq) = kv.find('=') {
                    let k = kv[..eq].trim();
                    let v = kv[eq + 1..].trim();
                    if !k.is_empty() && !v.is_empty() && k != "ouranix_head" {
                        props.push((k, v));
                    }
                }
            }
            (name, props)
        }
        None => (full_spec, Vec::new()),
    }
}

/// Strip internal Ouranix visual-only properties (e.g. `ouranix_head=...`) from a blockstate string.
pub(super) fn strip_internal_props(full_spec: &str) -> String {
    if !full_spec.contains("ouranix_head=") {
        return full_spec.to_string();
    }
    let (name, props) = parse_spec_props(full_spec);
    if props.is_empty() {
        name.to_string()
    } else {
        let joined = props
            .into_iter()
            .map(|(k, v)| format!("{}={}", k, v))
            .collect::<Vec<_>>()
            .join(",");
        format!("{}[{}]", name, joined)
    }
}

pub(super) fn write_palette_entry_compound(buf: &mut NbtBuf, full_spec: &str) {
    let (name, props) = parse_spec_props(full_spec);
    buf.string("Name", name);
    if !props.is_empty() {
        buf.start_compound("Properties");
        for (k, v) in props {
            buf.string(k, v);
        }
        buf.end_compound();
    }
    buf.end_compound();
}

/// Map MC 1.21.11 block base name -> official Block Entity ID if this block requires a BlockEntity NBT!
pub(super) fn block_entity_id_for(base: &str) -> Option<&'static str> {
    match base {
        "beacon" => Some("minecraft:beacon"),
        "chiseled_bookshelf" => Some("minecraft:chiseled_bookshelf"),
        "chest" => Some("minecraft:chest"),
        "trapped_chest" => Some("minecraft:trapped_chest"),
        "ender_chest" => Some("minecraft:ender_chest"),
        "barrel" => Some("minecraft:barrel"),
        "lectern" => Some("minecraft:lectern"),
        "bell" => Some("minecraft:bell"),
        "campfire" | "soul_campfire" => Some("minecraft:campfire"),
        "enchanting_table" => Some("minecraft:enchanting_table"),
        "brewing_stand" => Some("minecraft:brewing_stand"),
        "furnace" => Some("minecraft:furnace"),
        "blast_furnace" => Some("minecraft:blast_furnace"),
        "smoker" => Some("minecraft:smoker"),
        "jukebox" => Some("minecraft:jukebox"),
        "decorated_pot" => Some("minecraft:decorated_pot"),
        "conduit" => Some("minecraft:conduit"),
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
        | "dragon_wall_head" => Some("minecraft:skull"),
        _ if base.ends_with("_hanging_sign") => Some("minecraft:hanging_sign"),
        _ if base.ends_with("_sign") => Some("minecraft:sign"),
        _ if base.ends_with("_banner") => Some("minecraft:banner"),
        _ if base.ends_with("_shelf") => Some("minecraft:shelf"),
        _ => None,
    }
}

pub(super) fn raw_nbt_tag_id(v: &crate::world::RawNbtValue) -> u8 {
    use crate::world::RawNbtValue;
    match v {
        RawNbtValue::Byte(_) => 1,
        RawNbtValue::Short(_) => 2,
        RawNbtValue::Int(_) => 3,
        RawNbtValue::Long(_) => 4,
        RawNbtValue::Float(_) => 5,
        RawNbtValue::Double(_) => 6,
        RawNbtValue::ByteArray(_) => 7,
        RawNbtValue::String(_) => 8,
        RawNbtValue::List(_, _) => 9,
        RawNbtValue::Compound(_) => 10,
        RawNbtValue::IntArray(_) => 11,
        RawNbtValue::LongArray(_) => 12,
    }
}

/// Resolve BlockEntity ID for vanilla, Create / Copycats+, AND unknown/modded raw-NBT passthrough BEs.
pub(super) fn block_entity_id_for_block(
    full_spec: &str,
    base: &str,
    custom: Option<&crate::world::BlockEntityData>,
) -> Option<String> {
    if let Some(cd) = custom
        && let Some(ref cc) = cd.copycat
    {
        if !cc.be_id.trim().is_empty() {
            return Some(cc.be_id.trim().to_string());
        }
        if !cc.material_data.is_empty() {
            return Some("copycats:multistate_copycat".to_string());
        }
        return Some(if full_spec.starts_with("copycats:") {
            "copycats:copycat".to_string()
        } else {
            "create:copycat".to_string()
        });
    }
    if let Some(cd) = custom
        && let Some(ref rid) = cd.raw_id
        && !rid.trim().is_empty()
    {
        return Some(rid.trim().to_string());
    }
    if let Some(id) = block_entity_id_for(base) {
        return Some(id.to_string());
    }
    if base.contains("copycat_byte")
        || base.contains("copycat_half_panel")
        || base.contains("copycat_board")
    {
        return Some("copycats:multistate_copycat".to_string());
    }
    if base.contains("copycat") {
        return Some(if full_spec.starts_with("copycats:") {
            "copycats:copycat".to_string()
        } else {
            "create:copycat".to_string()
        });
    }
    None
}

pub(super) fn write_nbt_blockstate_compound(b: &mut NbtBuf, key: &str, raw_spec: &str) {
    let trimmed = raw_spec.trim();
    let (name_part, props_part) = if let Some(br) = trimmed.find('[') {
        (
            &trimmed[..br],
            Some(trimmed[br + 1..].trim_end_matches(']')),
        )
    } else {
        (trimmed, None)
    };
    let full_name = if name_part.contains(':') {
        name_part.to_string()
    } else {
        format!("minecraft:{name_part}")
    };
    b.start_compound(key);
    b.string("Name", &full_name);
    if let Some(ps) = props_part {
        let kvs: Vec<(&str, &str)> = ps
            .split(',')
            .filter_map(|p| p.trim().split_once('='))
            .map(|(k, v)| (k.trim(), v.trim()))
            .filter(|(k, v)| !k.is_empty() && !v.is_empty())
            .collect();
        if !kvs.is_empty() {
            b.start_compound("Properties");
            for (k, v) in kvs {
                b.string(k, v);
            }
            b.end_compound();
        }
    }
    b.end_compound();
}

pub(super) fn write_copycat_consumed_item(b: &mut NbtBuf, key: &str, item_id: &str) {
    let full = if item_id.contains(':') {
        item_id.to_string()
    } else {
        format!("minecraft:{item_id}")
    };
    b.start_compound(key);
    b.string("id", &full);
    b.byte("Count", 1);
    b.int("count", 1);
    b.end_compound();
}

/// Write true MC 1.18–1.21.11 4x4x4 biome palette + packed longs from chunk's 4x4 biome grid!
pub(super) fn write_biomes_compound(
    b: &mut NbtBuf,
    world: &World,
    biomes_4x4: &[u8; 16],
    ver: McVersion,
) {
    let mut uniq: Vec<u8> = Vec::new();
    for &bid in biomes_4x4 {
        if !uniq.contains(&bid) {
            uniq.push(bid);
        }
    }
    b.start_compound("biomes");
    b.start_list("palette", 8, uniq.len() as i32);
    for &bid in &uniq {
        b.write_str_raw(ver.adapt_biome(world.biome_name(bid)));
    }
    if uniq.len() > 1 {
        let mut vol = [0u32; 64];
        for by in 0..4 {
            for bz in 0..4 {
                for bx in 0..4 {
                    let bid = biomes_4x4[bz * 4 + bx];
                    let li = uniq.iter().position(|&u| u == bid).unwrap_or(0) as u32;
                    vol[by * 16 + bz * 4 + bx] = li;
                }
            }
        }
        let bits = (usize::BITS - (uniq.len() - 1).leading_zeros()).max(1) as usize;
        let longs = pack_indices_be(&vol, bits);
        b.long_array("data", &longs);
    }
    b.end_compound();
}

pub(super) fn legacy_banner_color_int(color: &str) -> i32 {
    match color.trim().to_lowercase().as_str() {
        "white" => 0,
        "orange" => 1,
        "magenta" => 2,
        "light_blue" => 3,
        "yellow" => 4,
        "lime" => 5,
        "pink" => 6,
        "gray" => 7,
        "light_gray" => 8,
        "cyan" => 9,
        "purple" => 10,
        "blue" => 11,
        "brown" => 12,
        "green" => 13,
        "red" => 14,
        "black" => 15,
        _ => 0,
    }
}

pub(super) fn legacy_banner_pattern_code(pat: &str) -> &'static str {
    let p = pat.strip_prefix("minecraft:").unwrap_or(pat).trim();
    match p {
        "stripe_bottom" => "bs",
        "stripe_top" => "ts",
        "stripe_left" => "ls",
        "stripe_right" => "rs",
        "stripe_center" => "cs",
        "stripe_middle" => "ms",
        "stripe_downright" => "drs",
        "stripe_downleft" => "dls",
        "small_stripes" => "ss",
        "cross" => "cr",
        "straight_cross" => "sc",
        "diagonal_left" => "ld",
        "diagonal_right" => "rd",
        "diagonal_up_left" => "lud",
        "diagonal_up_right" => "rud",
        "half_vertical" => "vh",
        "half_vertical_right" => "vhr",
        "half_horizontal" => "hh",
        "half_horizontal_bottom" => "hhb",
        "square_bottom_left" => "bl",
        "square_bottom_right" => "br",
        "square_top_left" => "tl",
        "square_top_right" => "tr",
        "triangle_bottom" => "bt",
        "triangle_top" => "tt",
        "triangles_bottom" => "bts",
        "triangles_top" => "tts",
        "circle" => "mc",
        "rhombus" => "mr",
        "border" => "bo",
        "curly_border" => "cbo",
        "bricks" => "bri",
        "gradient" => "gra",
        "gradient_up" => "gru",
        "creeper" => "cre",
        "skull" => "sku",
        "flower" => "flo",
        "mojang" => "moj",
        "globe" => "glb",
        "piglin" => "pig",
        _ => "cr",
    }
}

mod anvil;
mod entities;
mod schematics;
#[cfg(test)]
mod tests;

pub use anvil::{ExportResult, PatchWorldResult, export_world_mc12111, patch_world_mc_inplace};
pub use schematics::{
    SchemExportResult, encode_varints, export_legacy_schematic, export_litematic,
    export_litematic_with_version, export_schem_v3, pack_litematica_block_states,
};
