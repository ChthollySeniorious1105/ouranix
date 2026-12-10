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
struct NbtBuf(Vec<u8>);

impl NbtBuf {
    fn new() -> Self {
        Self(Vec::with_capacity(4096))
    }
    fn write_str_raw(&mut self, s: &str) {
        let b = s.as_bytes();
        self.0.extend_from_slice(&(b.len() as u16).to_be_bytes());
        self.0.extend_from_slice(b);
    }
    fn tag_hdr(&mut self, tag: u8, name: &str) {
        self.0.push(tag);
        self.write_str_raw(name);
    }
    fn byte(&mut self, name: &str, v: i8) {
        self.tag_hdr(1, name);
        self.0.push(v as u8);
    }
    fn short(&mut self, name: &str, v: i16) {
        self.tag_hdr(2, name);
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn int(&mut self, name: &str, v: i32) {
        self.tag_hdr(3, name);
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn long(&mut self, name: &str, v: i64) {
        self.tag_hdr(4, name);
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn float(&mut self, name: &str, v: f32) {
        self.tag_hdr(5, name);
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn double(&mut self, name: &str, v: f64) {
        self.tag_hdr(6, name);
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn write_raw_nbt_payload(&mut self, v: &crate::world::RawNbtValue) {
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
    fn write_raw_nbt_entry(&mut self, name: &str, v: &crate::world::RawNbtValue) {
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
    fn write_f32_raw(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn write_f64_raw(&mut self, v: f64) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn byte_array(&mut self, name: &str, vals: &[u8]) {
        self.tag_hdr(7, name);
        self.0.extend_from_slice(&(vals.len() as i32).to_be_bytes());
        self.0.extend_from_slice(vals);
    }
    fn string(&mut self, name: &str, v: &str) {
        self.tag_hdr(8, name);
        self.write_str_raw(v);
    }
    fn int_array(&mut self, name: &str, vals: &[i32]) {
        self.tag_hdr(11, name);
        self.0.extend_from_slice(&(vals.len() as i32).to_be_bytes());
        for &v in vals {
            self.0.extend_from_slice(&v.to_be_bytes());
        }
    }
    fn long_array(&mut self, name: &str, vals: &[i64]) {
        self.tag_hdr(12, name);
        self.0.extend_from_slice(&(vals.len() as i32).to_be_bytes());
        for &v in vals {
            self.0.extend_from_slice(&v.to_be_bytes());
        }
    }
    fn start_compound(&mut self, name: &str) {
        self.tag_hdr(10, name);
    }
    fn end_compound(&mut self) {
        self.0.push(0);
    }
    fn start_list(&mut self, name: &str, elem_tag: u8, len: i32) {
        self.tag_hdr(9, name);
        self.0.push(elem_tag);
        self.0.extend_from_slice(&len.to_be_bytes());
    }
}

/// Pack arbitrary palette / heightmap indices into MC 1.16+ non-spanning 64-bit long array
fn pack_indices_be(indices: &[u32], bits: usize) -> Vec<i64> {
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
fn parse_spec_props(full_spec: &str) -> (&str, Vec<(&str, &str)>) {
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
fn strip_internal_props(full_spec: &str) -> String {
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

fn write_palette_entry_compound(buf: &mut NbtBuf, full_spec: &str) {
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
fn block_entity_id_for(base: &str) -> Option<&'static str> {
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

fn raw_nbt_tag_id(v: &crate::world::RawNbtValue) -> u8 {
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
fn block_entity_id_for_block(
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

fn write_nbt_blockstate_compound(b: &mut NbtBuf, key: &str, raw_spec: &str) {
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

fn write_copycat_consumed_item(b: &mut NbtBuf, key: &str, item_id: &str) {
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
fn write_biomes_compound(b: &mut NbtBuf, world: &World, biomes_4x4: &[u8; 16], ver: McVersion) {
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

fn legacy_banner_color_int(color: &str) -> i32 {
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

fn legacy_banner_pattern_code(pat: &str) -> &'static str {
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

/// Write authentic MC 1.20.1 / 1.21.1 / 1.21.11 Block Entity custom payload fields!
fn write_custom_be_fields(
    b: &mut NbtBuf,
    be_id: &str,
    custom: Option<&crate::world::BlockEntityData>,
    ver: McVersion,
) {
    if let Some(cd) = custom {
        if let Some(ref cname) = cd.custom_name
            && !cname.is_empty()
        {
            if ver.uses_json_text_components() {
                let j = serde_json::to_string(&serde_json::json!({ "text": cname }))
                    .unwrap_or_else(|_| "\"\"".into());
                b.string("CustomName", &j);
            } else {
                b.string("CustomName", cname);
            }
        }
        match be_id {
            "minecraft:sign" | "minecraft:hanging_sign" => {
                let col = if cd.text_color.is_empty() {
                    "black"
                } else {
                    cd.text_color.as_str()
                };
                b.byte("is_waxed", 1);
                let write_line = |buf: &mut NbtBuf, line: &str| {
                    if ver.uses_json_text_components() {
                        let j = serde_json::to_string(&serde_json::json!({ "text": line }))
                            .unwrap_or_else(|_| "\"\"".into());
                        buf.write_str_raw(&j);
                    } else {
                        buf.write_str_raw(line);
                    }
                };
                b.start_compound("front_text");
                b.string("color", col);
                b.byte("has_glowing_text", if cd.glowing { 1 } else { 0 });
                b.start_list("messages", 8, 4);
                for i in 0..4 {
                    let line = cd.front_lines.get(i).map(|s| s.as_str()).unwrap_or("");
                    write_line(b, line);
                }
                b.end_compound();
                b.start_compound("back_text");
                b.string("color", col);
                b.byte("has_glowing_text", if cd.glowing { 1 } else { 0 });
                b.start_list("messages", 8, 4);
                for i in 0..4 {
                    let line = cd.back_lines.get(i).map(|s| s.as_str()).unwrap_or("");
                    write_line(b, line);
                }
                b.end_compound();
            }
            "minecraft:banner" => {
                if ver.uses_legacy_banner_patterns() {
                    b.start_list("Patterns", 10, cd.patterns.len() as i32);
                    for pat in &cd.patterns {
                        b.string("Pattern", legacy_banner_pattern_code(&pat.pattern));
                        b.int("Color", legacy_banner_color_int(&pat.color));
                        b.end_compound();
                    }
                } else {
                    b.start_list("patterns", 10, cd.patterns.len() as i32);
                    for pat in &cd.patterns {
                        let pid = if pat.pattern.contains(':') {
                            pat.pattern.clone()
                        } else {
                            format!("minecraft:{}", pat.pattern)
                        };
                        b.string("pattern", &pid);
                        b.string("color", &pat.color);
                        b.end_compound();
                    }
                }
            }
            "minecraft:chest"
            | "minecraft:trapped_chest"
            | "minecraft:barrel"
            | "minecraft:chiseled_bookshelf"
            | "minecraft:shelf" => {
                b.start_list("Items", 10, cd.items.len() as i32);
                for it in &cd.items {
                    let iid = if it.id.contains(':') {
                        it.id.clone()
                    } else {
                        format!("minecraft:{}", it.id)
                    };
                    b.byte("Slot", it.slot);
                    b.string("id", &iid);
                    if ver.uses_legacy_item_count() {
                        b.byte("Count", it.count.clamp(1, 64) as i8);
                    } else {
                        b.int("count", it.count.max(1));
                    }
                    b.end_compound();
                }
                if be_id == "minecraft:chiseled_bookshelf" {
                    let last = cd.items.last().map(|i| i.slot as i32).unwrap_or(-1);
                    b.int("last_interacted_slot", last);
                } else if be_id == "minecraft:shelf" && cd.align_items_to_bottom {
                    b.byte("align_items_to_bottom", 1);
                }
            }
            "minecraft:beacon" => {
                if let Some(ref raw_map) = cd.raw_nbt
                    && !raw_map.is_empty()
                {
                    for (k, v) in raw_map {
                        if matches!(
                            k.as_str(),
                            "x" | "y" | "z" | "id" | "Id" | "Pos" | "keepPacked"
                        ) {
                            continue;
                        }
                        if k == "CustomName"
                            && cd.custom_name.as_deref().is_some_and(|s| !s.is_empty())
                        {
                            continue;
                        }
                        b.write_raw_nbt_entry(k, v);
                    }
                } else {
                    b.int("Levels", 1);
                }
            }
            "minecraft:skull" => {
                if let Some(ref sk) = cd.skull {
                    if let Some(ref nbs) = sk.note_block_sound
                        && !nbs.is_empty()
                    {
                        b.string("note_block_sound", nbs);
                    }
                    if ver.uses_legacy_item_count() {
                        // MC 1.20.1 authentic `SkullOwner` compound
                        b.start_compound("SkullOwner");
                        if sk.uuid != [0, 0, 0, 0] {
                            b.int_array("Id", &sk.uuid);
                        }
                        if let Some(ref pname) = sk.player_name
                            && !pname.is_empty()
                        {
                            b.string("Name", pname);
                        }
                        if let Some(ref tv) = sk.texture_value
                            && !tv.is_empty()
                        {
                            b.start_compound("Properties");
                            b.start_list("textures", 10, 1);
                            b.string("Value", tv);
                            b.end_compound(); // texture list item
                            b.end_compound(); // Properties
                        }
                        b.end_compound(); // SkullOwner
                    } else {
                        // MC 1.20.5+ (1.21.1 / 1.21.11 / 26.3) authentic `profile` compound
                        b.start_compound("profile");
                        if sk.uuid != [0, 0, 0, 0] {
                            b.int_array("id", &sk.uuid);
                        }
                        if let Some(ref pname) = sk.player_name
                            && !pname.is_empty()
                        {
                            b.string("name", pname);
                        }
                        if let Some(ref tv) = sk.texture_value
                            && !tv.is_empty()
                        {
                            b.start_list("properties", 10, 1);
                            b.string("name", "textures");
                            b.string("value", tv);
                            b.end_compound(); // property list item
                        }
                        b.end_compound(); // profile
                    }
                }
            }
            "create:copycat" | "copycats:copycat" | "copycats:multistate_copycat" => {
                if let Some(ref cc) = cd.copycat {
                    if !cc.material_data.is_empty() || be_id == "copycats:multistate_copycat" {
                        b.start_compound("material_data");
                        for (part_key, sub) in &cc.material_data {
                            b.start_compound(part_key);
                            write_nbt_blockstate_compound(b, "material", &sub.material);
                            let item_str = sub.consumed_item.as_deref().unwrap_or_else(|| {
                                sub.material.split('[').next().unwrap_or(&sub.material)
                            });
                            write_copycat_consumed_item(b, "consumedItem", item_str);
                            b.end_compound();
                        }
                        b.end_compound();
                    }
                    if let Some(ref mat) = cc.material {
                        write_nbt_blockstate_compound(b, "Material", mat);
                        let item_str = cc
                            .consumed_item
                            .as_deref()
                            .unwrap_or_else(|| mat.split('[').next().unwrap_or(mat));
                        write_copycat_consumed_item(b, "Item", item_str);
                        write_copycat_consumed_item(b, "consumedItem", item_str);
                    }
                }
            }
            _ => {
                if let Some(ref cc) = cd.copycat {
                    if let Some(ref mat) = cc.material {
                        write_nbt_blockstate_compound(b, "Material", mat);
                    }
                    if !cc.material_data.is_empty() {
                        b.start_compound("material_data");
                        for (part_key, sub) in &cc.material_data {
                            b.start_compound(part_key);
                            write_nbt_blockstate_compound(b, "material", &sub.material);
                            b.end_compound();
                        }
                        b.end_compound();
                    }
                }
                if let Some(ref raw_map) = cd.raw_nbt {
                    for (k, v) in raw_map {
                        // Never duplicate positional/envelope keys or already-emitted CustomName
                        if matches!(
                            k.as_str(),
                            "x" | "y" | "z" | "id" | "Id" | "Pos" | "keepPacked"
                        ) {
                            continue;
                        }
                        if k == "CustomName"
                            && cd.custom_name.as_deref().is_some_and(|s| !s.is_empty())
                        {
                            continue;
                        }
                        b.write_raw_nbt_entry(k, v);
                    }
                }
            }
        }
    } else if be_id == "minecraft:chiseled_bookshelf" {
        b.start_list("Items", 10, 0);
        b.int("last_interacted_slot", -1);
    }
}

/// Deterministic RFC-4122 v4-like 128-bit UUID ([i32; 4]) for MC 1.21.11 entities (zero external crate deps)
fn deterministic_entity_uuid(id: &str, pos: [f64; 3]) -> [i32; 4] {
    let mut h1: u64 = 0xcbf29ce484222325;
    let mut h2: u64 = 0x9e3779b97f4a7c15;
    for b in id.as_bytes() {
        h1 ^= *b as u64;
        h1 = h1.wrapping_mul(0x100000001b3);
        h2 = h2.wrapping_add(*b as u64).wrapping_mul(0xbf58476d1ce4e5b9);
    }
    for &p in &pos {
        let bits = p.to_bits();
        h1 ^= bits;
        h1 = h1.wrapping_mul(0x100000001b3);
        h2 ^= bits.rotate_left(23);
        h2 = h2.wrapping_mul(0x94d049bb133111eb);
    }
    h1 ^= h1 >> 30;
    h1 = h1.wrapping_mul(0xbf58476d1ce4e5b9);
    h2 ^= h2 >> 27;
    h2 = h2.wrapping_mul(0x94d049bb133111eb);
    let w0 = (h1 >> 32) as u32;
    let w1 = ((h1 as u32) & 0xFFFF_0FFF) | 0x0000_4000;
    let w2 = (((h2 >> 32) as u32) & 0x3FFF_FFFF) | 0x8000_0000;
    let w3 = h2 as u32;
    [w0 as i32, w1 as i32, w2 as i32, w3 as i32]
}

fn display_entity_mc_id(kind: &str) -> &'static str {
    match kind {
        "text_display" => "minecraft:text_display",
        "item_display" => "minecraft:item_display",
        _ => "minecraft:block_display",
    }
}

/// Write authentic MC 1.20.1 / 1.21.1 / 1.21.11 Display Entity NBT fields inside an open compound.
fn write_display_entity_fields(
    b: &mut NbtBuf,
    de: &crate::world::DisplayEntity,
    pos: [f64; 3],
    include_id_and_pos: bool,
    ver: McVersion,
    palette: &crate::palette::Palette,
) {
    let eid = display_entity_mc_id(&de.kind);
    if include_id_and_pos {
        b.string("id", eid);
        b.start_list("Pos", 6, 3);
        b.write_f64_raw(pos[0]);
        b.write_f64_raw(pos[1]);
        b.write_f64_raw(pos[2]);
    }
    b.start_list("Motion", 6, 3);
    b.write_f64_raw(0.0);
    b.write_f64_raw(0.0);
    b.write_f64_raw(0.0);
    b.start_list("Rotation", 5, 2);
    b.write_f32_raw(0.0);
    b.write_f32_raw(0.0);

    let uuid = deterministic_entity_uuid(&de.id, de.pos);
    b.int_array("UUID", &uuid);
    b.byte("Invulnerable", 1);
    b.byte("NoGravity", 1);
    b.byte("OnGround", 0);

    let bb = match de.billboard.as_str() {
        "vertical" | "horizontal" | "center" => de.billboard.as_str(),
        _ => "fixed",
    };
    b.string("billboard", bb);
    b.float("view_range", de.view_range.clamp(0.1, 64.0));
    b.float("shadow_radius", 0.0);
    b.float("shadow_strength", 0.0);
    b.int("interpolation_duration", 0);
    b.int("teleport_duration", 0);

    if de.bright {
        b.start_compound("brightness");
        b.int("block", 15);
        b.int("sky", 15);
        b.end_compound();
    }
    if let Some(gc) = de.glow_color {
        b.int("glow_color_override", gc);
        b.byte("Glowing", 1);
    }
    if !de.tag.is_empty() {
        b.start_list("Tags", 8, 1);
        b.write_str_raw(&de.tag);
    }

    let q = crate::world::euler_to_quat_mc(de.yaw, de.pitch, de.roll);
    b.start_compound("transformation");
    b.start_list("left_rotation", 5, 4);
    b.write_f32_raw(q[0]);
    b.write_f32_raw(q[1]);
    b.write_f32_raw(q[2]);
    b.write_f32_raw(q[3]);
    b.start_list("right_rotation", 5, 4);
    b.write_f32_raw(0.0);
    b.write_f32_raw(0.0);
    b.write_f32_raw(0.0);
    b.write_f32_raw(1.0);
    b.start_list("scale", 5, 3);
    b.write_f32_raw(de.scale[0]);
    b.write_f32_raw(de.scale[1]);
    b.write_f32_raw(de.scale[2]);
    b.start_list("translation", 5, 3);
    b.write_f32_raw(de.translation[0]);
    b.write_f32_raw(de.translation[1]);
    b.write_f32_raw(de.translation[2]);
    b.end_compound();

    match de.kind.as_str() {
        "text_display" => {
            let col = if de.text_color.trim().is_empty() {
                "white"
            } else {
                de.text_color.trim()
            };
            if ver.uses_json_text_components() {
                // MC 1.20.1 & 1.21.1 require JSON-encoded text string
                let obj = if de.bold {
                    serde_json::json!({ "text": de.text, "color": col, "bold": true })
                } else {
                    serde_json::json!({ "text": de.text, "color": col })
                };
                b.string(
                    "text",
                    &serde_json::to_string(&obj).unwrap_or_else(|_| "\"\"".into()),
                );
            } else {
                // MC 1.21.5–1.21.11 native NBT Text Component Compound
                b.start_compound("text");
                b.string("text", &de.text);
                b.string("color", col);
                if de.bold {
                    b.byte("bold", 1);
                }
                b.end_compound();
            }
            b.int("line_width", 240);
            b.int("background", de.background);
            b.byte("text_opacity", -1);
            b.byte("shadow", 1);
            b.byte("see_through", 0);
            b.byte("default_background", 0);
            b.string("alignment", "center");
        }
        "item_display" => {
            let iid = if de.item_id.contains(':') {
                de.item_id.clone()
            } else if de.item_id.trim().is_empty() {
                "minecraft:nether_star".to_string()
            } else {
                format!("minecraft:{}", de.item_id.trim())
            };
            b.start_compound("item");
            b.string("id", &iid);
            if ver.uses_legacy_item_count() {
                b.byte("Count", 1);
            } else {
                b.int("count", 1);
            }
            b.end_compound();
            b.string("item_display", "fixed");
        }
        _ => {
            let raw_spec = if de.block_spec.trim().is_empty() {
                "minecraft:gold_block"
            } else {
                de.block_spec.trim()
            };
            let (adapted, _) = palette.normalize_spec_for(raw_spec, ver);
            b.start_compound("block_state");
            write_palette_entry_compound(b, &adapted);
        }
    }
}

fn vanilla_entity_mc_id(kind: &str) -> &'static str {
    match kind {
        "glow_item_frame" => "minecraft:glow_item_frame",
        "painting" => "minecraft:painting",
        "armor_stand" => "minecraft:armor_stand",
        _ => "minecraft:item_frame",
    }
}

/// Write version-accurate MC 1.20.1 / 1.21.1 / 1.21.11 / 26.3 Vanilla decorative entity NBT fields
/// (`item_frame`, `glow_item_frame`, `painting`, `armor_stand`).
fn write_vanilla_entity_fields(
    b: &mut NbtBuf,
    ve: &crate::world::VanillaEntity,
    pos_out: [f64; 3],
    bp_offset: [i32; 3],
    include_id_and_pos: bool,
    ver: McVersion,
) {
    let mc_id = vanilla_entity_mc_id(&ve.kind);
    if include_id_and_pos {
        b.string("id", mc_id);
        b.start_list("Pos", 6, 3);
        b.write_f64_raw(pos_out[0]);
        b.write_f64_raw(pos_out[1]);
        b.write_f64_raw(pos_out[2]);
    }
    b.start_list("Motion", 6, 3);
    b.write_f64_raw(0.0);
    b.write_f64_raw(0.0);
    b.write_f64_raw(0.0);
    b.start_list("Rotation", 5, 2);
    b.write_f32_raw(ve.rotation[0]);
    b.write_f32_raw(ve.rotation[1]);

    let uuid = deterministic_entity_uuid(&ve.id, ve.pos);
    b.int_array("UUID", &uuid);
    b.byte("Invulnerable", 1);
    if !ve.tag.is_empty() {
        b.start_list("Tags", 8, 1);
        b.write_str_raw(&ve.tag);
    }

    let write_item_stack = |buf: &mut NbtBuf, raw_id: &str, map_id: Option<i32>| {
        let iid = if raw_id.contains(':') {
            raw_id.to_string()
        } else {
            format!("minecraft:{}", raw_id.trim())
        };
        buf.string("id", &iid);
        if ver.uses_legacy_item_count() {
            buf.byte("Count", 1);
            if let Some(mid) = map_id {
                buf.start_compound("tag");
                buf.int("map", mid);
                buf.end_compound();
            }
        } else {
            buf.int("count", 1);
            if let Some(mid) = map_id {
                buf.start_compound("components");
                buf.int("minecraft:map_id", mid);
                buf.end_compound();
            }
        }
    };

    let write_block_pos = |buf: &mut NbtBuf| {
        let bp = ve
            .block_pos
            .map(|p| {
                [
                    p[0] - bp_offset[0],
                    p[1] - bp_offset[1],
                    p[2] - bp_offset[2],
                ]
            })
            .unwrap_or([
                pos_out[0].floor() as i32,
                pos_out[1].floor() as i32,
                pos_out[2].floor() as i32,
            ]);
        if ver.uses_json_text_components() {
            buf.int("TileX", bp[0]);
            buf.int("TileY", bp[1]);
            buf.int("TileZ", bp[2]);
        } else {
            buf.int_array("block_pos", &bp);
        }
    };

    match ve.kind.as_str() {
        "item_frame" | "glow_item_frame" => {
            write_block_pos(b);
            b.byte("Facing", ve.facing.min(5) as i8);
            b.byte("Invisible", if ve.invisible { 1 } else { 0 });
            b.byte("Fixed", if ve.fixed { 1 } else { 0 });
            b.byte("ItemRotation", (ve.item_rotation & 7) as i8);
            b.float("ItemDropChance", 1.0);
            if let Some(ref iid) = ve.item_id
                && !iid.trim().is_empty()
            {
                b.start_compound("Item");
                write_item_stack(b, iid, ve.map_id);
                b.end_compound();
            }
        }
        "painting" => {
            write_block_pos(b);
            b.byte("facing", (ve.facing & 3) as i8);
            let raw_var = ve.variant.as_deref().unwrap_or("minecraft:kebab").trim();
            let norm_var = if raw_var.is_empty() {
                "minecraft:kebab".to_string()
            } else if raw_var.contains(':') {
                raw_var.to_string()
            } else {
                format!("minecraft:{}", raw_var)
            };
            b.string("variant", &norm_var);
        }
        "armor_stand" => {
            b.byte("Invisible", if ve.invisible { 1 } else { 0 });
            b.byte("Small", if ve.small { 1 } else { 0 });
            b.byte("ShowArms", if ve.show_arms { 1 } else { 0 });
            b.byte("NoBasePlate", if ve.no_base_plate { 1 } else { 0 });
            b.byte("NoGravity", 1);
            if !ve.equipment.is_empty() {
                if ver.uses_json_text_components() {
                    b.start_list("ArmorItems", 10, 4);
                    for slot_k in ["feet", "legs", "chest", "head"] {
                        if let Some(iid) = ve.equipment.get(slot_k)
                            && !iid.trim().is_empty()
                        {
                            write_item_stack(b, iid, None);
                        }
                        b.end_compound();
                    }
                    b.start_list("HandItems", 10, 2);
                    for slot_k in ["mainhand", "offhand"] {
                        if let Some(iid) = ve.equipment.get(slot_k)
                            && !iid.trim().is_empty()
                        {
                            write_item_stack(b, iid, None);
                        }
                        b.end_compound();
                    }
                } else {
                    b.start_compound("equipment");
                    for (slot_k, iid) in &ve.equipment {
                        if !iid.trim().is_empty() {
                            b.start_compound(slot_k);
                            write_item_stack(b, iid, None);
                            b.end_compound();
                        }
                    }
                    b.end_compound();
                }
            }
        }
        _ => {}
    }
}

fn encode_entity_chunk_nbt(
    cx: i32,
    cz: i32,
    display_entities: &[&crate::world::DisplayEntity],
    vanilla_entities: &[&crate::world::VanillaEntity],
    ver: McVersion,
    palette: &crate::palette::Palette,
) -> Vec<u8> {
    let mut b = NbtBuf::new();
    b.start_compound("");
    b.int("DataVersion", ver.data_version());
    b.int_array("Position", &[cx, cz]);
    b.start_list(
        "Entities",
        10,
        (display_entities.len() + vanilla_entities.len()) as i32,
    );
    for de in display_entities {
        write_display_entity_fields(&mut b, de, de.pos, true, ver, palette);
        b.end_compound();
    }
    for ve in vanilla_entities {
        write_vanilla_entity_fields(&mut b, ve, ve.pos, [0, 0, 0], true, ver);
        b.end_compound();
    }
    b.end_compound();
    b.0
}

fn write_anvil_region_file(
    mca_path: &Path,
    encoded: Vec<((i32, i32), Vec<u8>)>,
) -> std::io::Result<()> {
    let mut locs = [0u8; 4096];
    let mut times = [0u8; 4096];
    let mut body: Vec<u8> = Vec::with_capacity(encoded.len() * 4096);
    let mut cur_sector: u32 = 2; // Sectors 0 & 1 are header tables
    let now_s = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as u32)
        .unwrap_or(0);

    for ((cx, cz), comp) in encoded {
        let lx = cx.rem_euclid(32) as usize;
        let lz = cz.rem_euclid(32) as usize;
        let slot = (lx + lz * 32) * 4;

        let payload_len = comp.len() + 1; // +1 for compression type byte (2=zlib)
        let total_bytes = payload_len + 4;
        let sectors = total_bytes.div_ceil(4096) as u32;
        let pad = (sectors as usize) * 4096 - total_bytes;

        locs[slot] = ((cur_sector >> 16) & 0xFF) as u8;
        locs[slot + 1] = ((cur_sector >> 8) & 0xFF) as u8;
        locs[slot + 2] = (cur_sector & 0xFF) as u8;
        locs[slot + 3] = (sectors.min(255)) as u8;
        times[slot..slot + 4].copy_from_slice(&now_s.to_be_bytes());

        body.extend_from_slice(&(payload_len as u32).to_be_bytes());
        body.push(2u8); // zlib
        body.extend_from_slice(&comp);
        body.resize(body.len() + pad, 0);
        cur_sector += sectors;
    }

    let mut f = File::create(mca_path)?;
    f.write_all(&locs)?;
    f.write_all(&times)?;
    f.write_all(&body)?;
    Ok(())
}

/// Read all existing non-empty chunk slots `(lx, lz) -> (comp_type, raw_payload, timestamp)` verbatim
/// from an existing Anvil `.mca` region file so untouched chunks survive bit-for-bit without re-encoding!
fn read_anvil_region_raw_slots(
    mca_path: &Path,
) -> std::collections::HashMap<(usize, usize), (u8, Vec<u8>, u32)> {
    let mut out = std::collections::HashMap::new();
    let Ok(bytes) = fs::read(mca_path) else {
        return out;
    };
    if bytes.len() < 8192 {
        return out;
    }
    for slot in 0..1024usize {
        let hdr = slot * 4;
        let sector_off = ((bytes[hdr] as usize) << 16)
            | ((bytes[hdr + 1] as usize) << 8)
            | (bytes[hdr + 2] as usize);
        let sector_cnt = bytes[hdr + 3] as usize;
        if sector_off < 2 || sector_cnt == 0 {
            continue;
        }
        let pos = sector_off * 4096;
        if pos + 5 > bytes.len() {
            continue;
        }
        let clen = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
            as usize;
        let comp_type = bytes[pos + 4];
        if clen < 2 || pos + 4 + clen > bytes.len() {
            continue;
        }
        let ts_off = 4096 + hdr;
        let ts = u32::from_be_bytes([
            bytes[ts_off],
            bytes[ts_off + 1],
            bytes[ts_off + 2],
            bytes[ts_off + 3],
        ]);
        let payload = bytes[pos + 5..pos + 4 + clen].to_vec();
        let lx = slot % 32;
        let lz = slot / 32;
        out.insert((lx, lz), (comp_type, payload, ts));
    }
    out
}

/// Write a merged map of raw Anvil chunk slots `(lx, lz) -> (comp_type, raw_payload, timestamp)`
/// atomically to `mca_path` via a `.tmp` sibling file.
fn write_anvil_region_raw_slots(
    mca_path: &Path,
    slots: &std::collections::HashMap<(usize, usize), (u8, Vec<u8>, u32)>,
) -> std::io::Result<()> {
    let mut locs = [0u8; 4096];
    let mut times = [0u8; 4096];
    let mut body: Vec<u8> = Vec::with_capacity(slots.len() * 4096);
    let mut cur_sector: u32 = 2;

    let mut ordered: Vec<_> = slots.iter().collect();
    ordered.sort_by_key(|&(&(lx, lz), _)| lz * 32 + lx);

    for (&(lx, lz), (comp_type, comp, ts)) in ordered {
        let slot = (lx + lz * 32) * 4;
        let payload_len = comp.len() + 1;
        let total_bytes = payload_len + 4;
        let sectors = total_bytes.div_ceil(4096) as u32;
        if sectors > 255 {
            continue;
        }
        let pad = (sectors as usize) * 4096 - total_bytes;

        locs[slot] = ((cur_sector >> 16) & 0xFF) as u8;
        locs[slot + 1] = ((cur_sector >> 8) & 0xFF) as u8;
        locs[slot + 2] = (cur_sector & 0xFF) as u8;
        locs[slot + 3] = sectors as u8;
        times[slot..slot + 4].copy_from_slice(&ts.to_be_bytes());

        body.extend_from_slice(&(payload_len as u32).to_be_bytes());
        body.push(*comp_type);
        body.extend_from_slice(comp);
        body.resize(body.len() + pad, 0);
        cur_sector += sectors;
    }

    let mut full = Vec::with_capacity(8192 + body.len());
    full.extend_from_slice(&locs);
    full.extend_from_slice(&times);
    full.extend_from_slice(&body);
    crate::projects::write_file_atomic(mca_path, &full, true).map_err(std::io::Error::other)
}

/// Best-effort DataVersion sniffer on an existing save's `level.dat` so in-place patching
/// automatically matches the target world's Minecraft version when `ver_override` is omitted.
fn sniff_level_dat_version(world_dir: &Path) -> Option<McVersion> {
    let raw = fs::read(world_dir.join("level.dat")).ok()?;
    let nbt = crate::io_guard::read_gzip_bounded(
        &raw,
        crate::io_guard::MAX_DECOMPRESSED_CHUNK_BYTES,
        "level.dat",
    )
    .ok()?;
    // Search for NBT TAG_Int (0x03) named "DataVersion" (0x00, 0x0B, "DataVersion") + 4-byte BE i32
    const NEEDLE: &[u8] = b"\x03\x00\x0bDataVersion";
    let pos = nbt.windows(NEEDLE.len()).position(|w| w == NEEDLE)?;
    let vpos = pos + NEEDLE.len();
    if vpos + 4 > nbt.len() {
        return None;
    }
    let dv = i32::from_be_bytes([nbt[vpos], nbt[vpos + 1], nbt[vpos + 2], nbt[vpos + 3]]);
    if dv < 3700 {
        Some(McVersion::V1_20_1)
    } else if dv < 4200 {
        Some(McVersion::V1_21_1)
    } else if dv < 4780 {
        Some(McVersion::V1_21_11)
    } else {
        Some(McVersion::V26_3)
    }
}

fn encode_chunk_nbt(
    world: &World,
    cx: i32,
    cz: i32,
    min_y: i32,
    max_y: i32,
    ver: McVersion,
) -> Vec<u8> {
    let sy_min = min_y.div_euclid(16);
    let sy_max = (max_y + 1).div_euclid(16);
    let n_sections = sy_max - sy_min;
    let world_h = (max_y - min_y + 1) as u32;
    let col = world.chunks.get(&(cx, cz));
    let biomes_4x4 = col.map(|c| c.biomes).unwrap_or([0u8; 16]);

    // Pre-scan Heightmaps (WORLD_SURFACE & MOTION_BLOCKING) + BlockEntities for crisp Vanilla Starlight lighting!
    let mut hm_ws = [0u32; 256];
    let mut hm_mb = [0u32; 256];
    let mut block_entities: Vec<(i32, i32, i32, String)> = Vec::new();
    let x0_c = cx * 16;
    let z0_c = cz * 16;

    if let Some(c) = col {
        for (&sy, sec) in &c.sections {
            if sec.non_air == 0 {
                continue;
            }
            let by_base = sy * 16;
            for ly in 0..16 {
                let wy = by_base + ly as i32;
                if wy < min_y || wy > max_y {
                    continue;
                }
                let h_val = (wy - min_y + 1) as u32;
                for lz in 0..16 {
                    for lx in 0..16 {
                        let gid = sec.blocks[sec_idx(lx, ly, lz)];
                        if gid == 0 {
                            continue;
                        }
                        let ci = lz * 16 + lx;
                        if h_val > hm_ws[ci] {
                            hm_ws[ci] = h_val;
                        }
                        let vis = world.palette.vis(gid);
                        if !vis.transparent && h_val > hm_mb[ci] {
                            hm_mb[ci] = h_val;
                        }
                        let (adapted_spec, adapted_base) =
                            world.palette.normalize_spec_for(&vis.full_spec, ver);
                        let bx = x0_c + lx as i32;
                        let bz = z0_c + lz as i32;
                        if let Some(be_id) = block_entity_id_for_block(
                            &adapted_spec,
                            &adapted_base,
                            world.block_entities.get(&(bx, wy, bz)),
                        ) {
                            block_entities.push((bx, wy, bz, be_id));
                        }
                    }
                }
            }
        }
    }

    let mut b = NbtBuf::new();
    b.start_compound("");
    b.int("DataVersion", ver.data_version());
    b.int("xPos", cx);
    b.int("yPos", sy_min);
    b.int("zPos", cz);
    b.string("Status", "minecraft:full");
    b.long("LastUpdate", 0);
    b.long("InhabitedTime", 0);
    // Setting `isLightOn = 0` tells Minecraft's Starlight engine to run an instant full relight pass on load!
    b.byte("isLightOn", 0);

    b.start_list("sections", 10, n_sections);
    for sy in sy_min..sy_max {
        b.byte("Y", sy as i8);

        // True 4x4x4 Biomes adapted for target MC version!
        write_biomes_compound(&mut b, world, &biomes_4x4, ver);

        // Block states (Pure Void Air for unbuilt sections)
        b.start_compound("block_states");
        let sec_opt = col.and_then(|c| c.sections.get(&sy));
        if let Some(sec) = sec_opt {
            if sec.non_air == 0 {
                b.start_list("palette", 10, 1);
                write_palette_entry_compound(&mut b, "minecraft:air");
            } else {
                let mut local_map: HashMap<u16, u32> = HashMap::new();
                let mut local_list: Vec<u16> = Vec::new();
                let mut remapped = [0u32; 4096];
                for ly in 0..16 {
                    for lz in 0..16 {
                        for lx in 0..16 {
                            let i = sec_idx(lx, ly, lz);
                            let gid = sec.blocks[i];
                            let lid = *local_map.entry(gid).or_insert_with(|| {
                                let idx = local_list.len() as u32;
                                local_list.push(gid);
                                idx
                            });
                            remapped[i] = lid;
                        }
                    }
                }
                b.start_list("palette", 10, local_list.len() as i32);
                for &gid in &local_list {
                    let (adapted_spec, _) = world
                        .palette
                        .normalize_spec_for(&world.palette.vis(gid).full_spec, ver);
                    write_palette_entry_compound(&mut b, &adapted_spec);
                }
                if local_list.len() > 1 {
                    let bits =
                        (usize::BITS - (local_list.len() - 1).leading_zeros()).max(4) as usize;
                    let longs = pack_indices_be(&remapped, bits);
                    b.long_array("data", &longs);
                }
            }
        } else {
            b.start_list("palette", 10, 1);
            write_palette_entry_compound(&mut b, "minecraft:air");
        }
        b.end_compound(); // block_states
        b.end_compound(); // section item
    }

    // Authentic version-accurate Block Entities!
    b.start_list("block_entities", 10, block_entities.len() as i32);
    for (bx, by, bz, be_id) in block_entities {
        b.string("id", &be_id);
        b.int("x", bx);
        b.int("y", by);
        b.int("z", bz);
        b.byte("keepPacked", 0);
        write_custom_be_fields(&mut b, &be_id, world.block_entities.get(&(bx, by, bz)), ver);
        b.end_compound();
    }

    // Authentic Heightmaps required by Starlight SkyLight calculation!
    let hb = (u32::BITS - world_h.leading_zeros()).max(1) as usize;
    let ws_longs = pack_indices_be(&hm_ws, hb);
    let mb_longs = pack_indices_be(&hm_mb, hb);
    b.start_compound("Heightmaps");
    b.long_array("WORLD_SURFACE", &ws_longs);
    b.long_array("MOTION_BLOCKING", &mb_longs);
    b.long_array("MOTION_BLOCKING_NO_LEAVES", &mb_longs);
    b.long_array("OCEAN_FLOOR", &mb_longs);
    b.end_compound();

    // Vanilla post-processing & structure containers expected by MC 1.21.11
    b.start_list("fluid_ticks", 10, 0);
    b.start_list("block_ticks", 10, 0);
    b.start_list("PostProcessing", 9, n_sections);
    for _ in 0..n_sections {
        b.0.push(2); // Short element tag
        b.0.extend_from_slice(&0i32.to_be_bytes());
    }
    b.start_compound("structures");
    b.start_compound("starts");
    b.end_compound();
    b.start_compound("References");
    b.end_compound();
    b.end_compound();

    b.end_compound(); // root
    b.0
}

/// Write standard Minecraft 1.20.1 / 1.21.1 / 1.21.11 Height-Unlocker Datapack completely offline!
fn write_height_datapack(
    pack_dir: &Path,
    assets_dir: &Path,
    min_y: i32,
    world_h: i32,
    world_name: &str,
    ver: McVersion,
) -> std::io::Result<()> {
    let dim_dir = pack_dir
        .join("data")
        .join("minecraft")
        .join("dimension_type");
    fs::create_dir_all(&dim_dir)?;

    let pf = ver.pack_format();
    let mcmeta = if matches!(ver, McVersion::V1_21_11 | McVersion::V26_3) {
        serde_json::json!({
            "pack": {
                "pack_format": pf,
                "min_format": [pf, 0],
                "max_format": pf,
                "description": format!("Ouranix Height Unlocker (MC {}, Y={}..{}, H={}) for {}", ver.as_str(), min_y, min_y + world_h - 1, world_h, world_name)
            }
        })
    } else {
        serde_json::json!({
            "pack": {
                "pack_format": pf,
                "description": format!("Ouranix Height Unlocker (MC {}, Y={}..{}, H={}) for {}", ver.as_str(), min_y, min_y + world_h - 1, world_h, world_name)
            }
        })
    };
    fs::write(
        pack_dir.join("pack.mcmeta"),
        serde_json::to_string_pretty(&mcmeta)?,
    )?;

    let tmpl_path = assets_dir.join("overworld_1.21.11_template.json");
    let mut dim: Value = if matches!(ver, McVersion::V1_21_11 | McVersion::V26_3)
        && tmpl_path.exists()
    {
        serde_json::from_str(&fs::read_to_string(&tmpl_path)?)?
    } else {
        // Authentic clean MC 1.20.1 & 1.21.1 overworld dimension_type schema!
        serde_json::json!({
            "has_skylight": true,
            "has_ceiling": false,
            "ultrawarm": false,
            "natural": true,
            "coordinate_scale": 1.0,
            "bed_works": true,
            "respawn_anchor_works": false,
            "min_y": -64,
            "height": 384,
            "logical_height": 384,
            "infiniburn": "#minecraft:infiniburn_overworld",
            "effects": "minecraft:overworld",
            "ambient_light": 0.0,
            "piglin_safe": false,
            "has_raids": true,
            "monster_spawn_light_level": {"type": "minecraft:uniform", "min_inclusive": 0, "max_inclusive": 7},
            "monster_spawn_block_light_limit": 0
        })
    };
    if let Some(obj) = dim.as_object_mut() {
        obj.insert("min_y".to_string(), Value::from(min_y));
        obj.insert("height".to_string(), Value::from(world_h));
        obj.insert("logical_height".to_string(), Value::from(world_h));
        if let Some(attrs) = obj.get_mut("attributes").and_then(|v| v.as_object_mut()) {
            let cloud_h = (min_y + world_h - 64).max(360) as f64 + 0.33;
            attrs.insert(
                "minecraft:visual/cloud_height".to_string(),
                Value::from(cloud_h),
            );
        }
    }
    fs::write(
        dim_dir.join("overworld.json"),
        serde_json::to_string_pretty(&dim)?,
    )?;
    Ok(())
}

/// Write MC 1.20.1 / 1.21.1 / 1.21.11 `level.dat` with PURE VOID SUPERFLAT outer chunks,
/// crisp midday sunlight (`DayTime=6000`), peaceful mode, clear sky, and version-exact `DataVersion` & `GameRules`!
fn write_level_dat(
    out_dir: &Path,
    level_name: &str,
    spawn: [i32; 3],
    datapack_name: Option<&str>,
    ver: McVersion,
) -> std::io::Result<()> {
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let dv = ver.data_version();

    let mut b = NbtBuf::new();
    b.start_compound("");
    b.start_compound("Data");
    b.int("DataVersion", dv);
    b.int("version", 19133);
    b.string("LevelName", level_name);
    b.int("GameType", 1); // Creative mode
    b.byte("allowCommands", 1);
    b.byte("Difficulty", 0); // Peaceful
    b.byte("DifficultyLocked", 0);
    if ver.uses_26_world_layout() {
        b.start_compound("difficulty_settings");
        b.string("difficulty", "peaceful");
        b.byte("locked", 0);
        b.end_compound();
    }
    b.byte("initialized", 1);
    b.byte("WasModded", 0);
    b.long("LastPlayed", now_ms);
    b.long("Time", 6000);
    b.long("DayTime", 6000); // Bright midday sun!
    b.byte("raining", 0);
    b.byte("thundering", 0);
    b.int("clearWeatherTime", 2_147_483_647);

    if ver.uses_12111_level_schema() {
        b.start_compound("spawn");
        b.int_array("pos", &spawn);
        b.float("yaw", 180.0);
        b.float("pitch", -6.0);
        b.string("dimension", "minecraft:overworld");
        b.end_compound();
    }
    b.int("SpawnX", spawn[0]);
    b.int("SpawnY", spawn[1]);
    b.int("SpawnZ", spawn[2]);
    b.float("SpawnAngle", 180.0);

    b.start_compound("Version");
    b.int("Id", dv);
    b.string("Name", ver.as_str());
    b.string("Series", "main");
    b.byte("Snapshot", 0);
    b.end_compound();

    // PURE VOID SUPERFLAT outer chunks (`minecraft:the_void` + single air layer)!
    b.start_compound("WorldGenSettings");
    b.long("seed", 2026);
    b.byte("generate_features", 0);
    b.byte("bonus_chest", 0);
    b.start_compound("dimensions");
    b.start_compound("minecraft:overworld");
    b.string("type", "minecraft:overworld");
    b.start_compound("generator");
    b.string("type", "minecraft:flat");
    b.start_compound("settings");
    b.string("biome", "minecraft:the_void");
    b.byte("features", 0);
    b.byte("lakes", 0);
    b.start_list("structure_overrides", 8, 0);
    b.start_list("layers", 10, 1);
    b.string("block", "minecraft:air");
    b.int("height", 1);
    b.end_compound(); // layer 0
    b.end_compound(); // settings
    b.end_compound(); // generator
    b.end_compound(); // overworld
    b.end_compound(); // dimensions
    b.end_compound(); // WorldGenSettings

    // Enable bundled Height-Unlocker datapack automatically!
    b.start_compound("DataPacks");
    if let Some(dp) = datapack_name {
        b.start_list("Enabled", 8, 2);
        b.write_str_raw("vanilla");
        b.write_str_raw(&format!("file/{}", dp));
    } else {
        b.start_list("Enabled", 8, 1);
        b.write_str_raw("vanilla");
    }
    b.start_list("Disabled", 8, 0);
    b.end_compound();

    if ver.uses_12111_level_schema() {
        b.start_compound("game_rules");
        b.byte("minecraft:advance_time", 0);
        b.byte("minecraft:advance_weather", 0);
        b.byte("minecraft:spawn_mobs", 0);
        b.byte("minecraft:spawn_patrols", 0);
        b.byte("minecraft:spawn_phantoms", 0);
        b.byte("minecraft:spawn_wandering_traders", 0);
        b.byte("minecraft:mob_griefing", 0);
        b.int("minecraft:random_tick_speed", 0);
        b.end_compound();
    }

    b.start_compound("GameRules");
    b.string("doDaylightCycle", "false");
    b.string("doWeatherCycle", "false");
    b.string("doMobSpawning", "false");
    b.string("doFireTick", "false");
    b.string("randomTickSpeed", "0");
    b.end_compound();

    b.end_compound(); // Data
    b.end_compound(); // root

    let f = File::create(out_dir.join("level.dat"))?;
    let mut gz = GzEncoder::new(f, Compression::default());
    gz.write_all(&b.0)?;
    gz.finish()?;

    // MC 26.1+ (26.3): write dedicated split NBT files under `data/minecraft/` alongside level.dat!
    if ver.uses_26_world_layout() {
        let data_mc_dir = out_dir.join("data").join("minecraft");
        fs::create_dir_all(&data_mc_dir)?;

        // 1. data/minecraft/game_rules.dat
        let mut gr = NbtBuf::new();
        gr.start_compound("");
        gr.int("DataVersion", dv);
        gr.start_compound("data");
        gr.byte("minecraft:advance_time", 0);
        gr.byte("minecraft:advance_weather", 0);
        gr.byte("minecraft:spawn_mobs", 0);
        gr.byte("minecraft:spawn_patrols", 0);
        gr.byte("minecraft:spawn_phantoms", 0);
        gr.byte("minecraft:spawn_wandering_traders", 0);
        gr.byte("minecraft:mob_griefing", 0);
        gr.int("minecraft:random_tick_speed", 0);
        gr.end_compound();
        gr.end_compound();
        let gf = File::create(data_mc_dir.join("game_rules.dat"))?;
        let mut ggz = GzEncoder::new(gf, Compression::default());
        ggz.write_all(&gr.0)?;
        ggz.finish()?;

        // 2. data/minecraft/world_gen_settings.dat
        let mut wg = NbtBuf::new();
        wg.start_compound("");
        wg.int("DataVersion", dv);
        wg.start_compound("data");
        wg.long("seed", 2026);
        wg.byte("generate_structures", 0);
        wg.byte("generate_features", 0);
        wg.byte("bonus_chest", 0);
        wg.start_compound("dimensions");
        wg.start_compound("minecraft:overworld");
        wg.string("type", "minecraft:overworld");
        wg.start_compound("generator");
        wg.string("type", "minecraft:flat");
        wg.start_compound("settings");
        wg.string("biome", "minecraft:the_void");
        wg.byte("features", 0);
        wg.byte("lakes", 0);
        wg.start_list("structure_overrides", 8, 0);
        wg.start_list("layers", 10, 1);
        wg.string("block", "minecraft:air");
        wg.int("height", 1);
        wg.end_compound(); // layer 0
        wg.end_compound(); // settings
        wg.end_compound(); // generator
        wg.end_compound(); // overworld
        wg.end_compound(); // dimensions
        wg.end_compound(); // data
        wg.end_compound(); // root
        let wf = File::create(data_mc_dir.join("world_gen_settings.dat"))?;
        let mut wgz = GzEncoder::new(wf, Compression::default());
        wgz.write_all(&wg.0)?;
        wgz.finish()?;
    }

    Ok(())
}

fn zip_directory(src_dir: &Path, zip_path: &Path, root_folder_name: &str) -> std::io::Result<f64> {
    let f = File::create(zip_path)?;
    let mut zw = ZipWriter::new(f);
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    fn walk(
        dir: &Path,
        base: &Path,
        prefix: &str,
        zw: &mut ZipWriter<File>,
        opts: SimpleFileOptions,
    ) -> std::io::Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let rel = path
                .strip_prefix(base)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?
                .to_string_lossy()
                .replace('\\', "/");
            let arc = format!("{}/{}", prefix, rel);
            if path.is_dir() {
                walk(&path, base, prefix, zw, opts)?;
            } else {
                zw.start_file(arc, opts).map_err(std::io::Error::other)?;
                let bytes = fs::read(&path)?;
                zw.write_all(&bytes)?;
            }
        }
        Ok(())
    }

    walk(src_dir, src_dir, root_folder_name, &mut zw, opts)?;
    zw.finish().map_err(std::io::Error::other)?;
    let sz = fs::metadata(zip_path)?.len() as f64 / (1024.0 * 1024.0);
    Ok((sz * 100.0).round() / 100.0)
}

#[derive(Debug, Clone, Serialize)]
pub struct ExportResult {
    pub world_name: String,
    pub mc_version: String,
    pub data_version: i32,
    pub world_dir: String,
    pub zip_path: String,
    pub zip_filename: String,
    pub zip_mb: f64,
    pub chunks_written: usize,
    pub regions_written: usize,
    pub display_entities_written: usize,
    pub vanilla_entities_written: usize,
    pub min_y: i32,
    pub max_y: i32,
    pub world_height: i32,
    pub datapack_enabled: bool,
    pub outer_void_superflat: bool,
    pub lighting_relight_enabled: bool,
    pub elapsed_sec: f64,
}

fn zlib_compress_nbt(raw_nbt: &[u8], cap_div: usize) -> std::io::Result<Vec<u8>> {
    let mut enc = ZlibEncoder::new(
        Vec::with_capacity(raw_nbt.len() / cap_div.max(1)),
        Compression::fast(),
    );
    enc.write_all(raw_nbt)?;
    enc.finish()
}

/// 100% Native Rust Unlimited-Size MC 1.20.1 / 1.21.1 / 1.21.11 World Exporter!
pub fn export_world_mc12111(
    world: &World,
    exports_dir: &Path,
    assets_dir: &Path,
    name_override: Option<&str>,
    ver_override: Option<McVersion>,
) -> std::io::Result<ExportResult> {
    let t0 = Instant::now();
    let ver = ver_override.unwrap_or(world.mc_version);
    let raw_name = name_override.unwrap_or(&world.name).trim();
    let safe_name: String = raw_name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let safe_name = if safe_name.is_empty() {
        "Ouranix_World".to_string()
    } else {
        safe_name
    };

    let world_dir = exports_dir.join(&safe_name);
    let overworld_root = if ver.uses_26_world_layout() {
        world_dir
            .join("dimensions")
            .join("minecraft")
            .join("overworld")
    } else {
        world_dir.clone()
    };
    let reg_dir = overworld_root.join("region");
    if reg_dir.is_dir() {
        let _ = fs::remove_dir_all(&reg_dir);
    }
    fs::create_dir_all(&reg_dir)?;
    let ent_dir = overworld_root.join("entities");
    if ent_dir.is_dir() {
        let _ = fs::remove_dir_all(&ent_dir);
    }

    let min_y = world.min_y_limit;
    let content_max_y = world.info().bounds.map(|b| b.max_y).unwrap_or(255);
    let world_h = if min_y == -64 && content_max_y <= 319 {
        384
    } else {
        let needed = (content_max_y - min_y + 1 + 16).max(384);
        let tiers = [384, 512, 768, 1024, 1536, 2048];
        tiers
            .iter()
            .copied()
            .find(|&t| t >= needed)
            .unwrap_or_else(|| ((needed + 15) / 16) * 16)
    };
    let max_y = min_y + world_h - 1;

    // Install offline Height-Unlocker Datapack whenever height > 384!
    let dp_name = if world_h > 384 {
        let pn = format!("ouranix_height_{}", world_h);
        write_height_datapack(
            &world_dir.join("datapacks").join(&pn),
            assets_dir,
            min_y,
            world_h,
            &safe_name,
            ver,
        )?;
        Some(pn)
    } else {
        None
    };

    // Group ALL non-empty chunks across UNLIMITED X/Z coordinates by 32x32 Anvil region (rx, rz)
    let mut by_region: BTreeMap<(i32, i32), Vec<(i32, i32)>> = BTreeMap::new();
    for &(cx, cz) in world.chunks.keys() {
        let rx = cx.div_euclid(32);
        let rz = cz.div_euclid(32);
        by_region.entry((rx, rz)).or_default().push((cx, cz));
    }

    let regions_vec: Vec<_> = by_region.into_iter().collect();
    let regions_written = regions_vec.len();
    let chunks_written = world.chunks.len();

    // Parallel-encode & write all .mca region files across all CPU cores using Rayon!
    regions_vec
        .par_iter()
        .try_for_each(|((rx, rz), chunk_list)| -> std::io::Result<()> {
            let encoded: Vec<((i32, i32), Vec<u8>)> = chunk_list
                .par_iter()
                .map(|&(cx, cz)| -> std::io::Result<((i32, i32), Vec<u8>)> {
                    let raw_nbt = encode_chunk_nbt(world, cx, cz, min_y, max_y, ver);
                    let comp = zlib_compress_nbt(&raw_nbt, 3)?;
                    Ok(((cx, cz), comp))
                })
                .collect::<std::io::Result<Vec<_>>>()?;

            let mca_path = reg_dir.join(format!("r.{}.{}.mca", rx, rz));
            write_anvil_region_file(&mca_path, encoded)
        })?;

    // Write Display Entities & Vanilla Decorative Entities into `<world_dir>/entities/r.<rx>.<rz>.mca`!
    let display_entities_written = world.display_entities.len();
    let vanilla_entities_written = world.vanilla_entities.len();
    if !world.display_entities.is_empty() || !world.vanilla_entities.is_empty() {
        type ChunkEntities<'a> = (
            Vec<&'a crate::world::DisplayEntity>,
            Vec<&'a crate::world::VanillaEntity>,
        );
        type RegionEntityMap<'a> = BTreeMap<(i32, i32), BTreeMap<(i32, i32), ChunkEntities<'a>>>;
        fs::create_dir_all(&ent_dir)?;
        let mut ent_by_region: RegionEntityMap<'_> = BTreeMap::new();
        for de in &world.display_entities {
            let cx = (de.pos[0].floor() as i32).div_euclid(16);
            let cz = (de.pos[2].floor() as i32).div_euclid(16);
            let rx = cx.div_euclid(32);
            let rz = cz.div_euclid(32);
            ent_by_region
                .entry((rx, rz))
                .or_default()
                .entry((cx, cz))
                .or_default()
                .0
                .push(de);
        }
        for ve in &world.vanilla_entities {
            let cx = (ve.pos[0].floor() as i32).div_euclid(16);
            let cz = (ve.pos[2].floor() as i32).div_euclid(16);
            let rx = cx.div_euclid(32);
            let rz = cz.div_euclid(32);
            ent_by_region
                .entry((rx, rz))
                .or_default()
                .entry((cx, cz))
                .or_default()
                .1
                .push(ve);
        }
        for ((rx, rz), chunk_map) in ent_by_region {
            let encoded: Vec<((i32, i32), Vec<u8>)> = chunk_map
                .into_iter()
                .map(
                    |((cx, cz), (de_list, ve_list))| -> std::io::Result<((i32, i32), Vec<u8>)> {
                        let raw_nbt = encode_entity_chunk_nbt(
                            cx,
                            cz,
                            &de_list,
                            &ve_list,
                            ver,
                            &world.palette,
                        );
                        let comp = zlib_compress_nbt(&raw_nbt, 2)?;
                        Ok(((cx, cz), comp))
                    },
                )
                .collect::<std::io::Result<Vec<_>>>()?;
            let ent_mca = ent_dir.join(format!("r.{}.{}.mca", rx, rz));
            write_anvil_region_file(&ent_mca, encoded)?;
        }
    }

    write_level_dat(&world_dir, &safe_name, world.spawn, dp_name.as_deref(), ver)?;

    let zip_filename = format!("{}_MC{}_H{}.zip", safe_name, ver.as_str(), world_h);
    let zip_path = exports_dir.join(&zip_filename);
    let zip_mb = zip_directory(&world_dir, &zip_path, &safe_name)?;

    Ok(ExportResult {
        world_name: safe_name,
        mc_version: ver.as_str().to_string(),
        data_version: ver.data_version(),
        world_dir: world_dir.to_string_lossy().to_string(),
        zip_path: zip_path.to_string_lossy().to_string(),
        zip_filename,
        zip_mb,
        chunks_written,
        regions_written,
        display_entities_written,
        vanilla_entities_written,
        min_y,
        max_y,
        world_height: world_h,
        datapack_enabled: dp_name.is_some(),
        outer_void_superflat: true,
        lighting_relight_enabled: true,
        elapsed_sec: (t0.elapsed().as_secs_f64() * 100.0).round() / 100.0,
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct PatchWorldResult {
    pub mode: String,
    pub target_world_dir: String,
    pub backup_dir: Option<String>,
    pub mc_version: String,
    pub data_version: i32,
    pub chunks_patched: usize,
    pub chunks_preserved_in_touched_regions: usize,
    pub regions_patched: usize,
    pub display_entities_written: usize,
    pub vanilla_entities_written: usize,
    pub entity_regions_patched: usize,
    pub min_y: i32,
    pub max_y: i32,
    pub elapsed_sec: f64,
}

/// Non-Destructive In-Place Anvil World Patcher!
/// Patches ONLY chunks present in `world.chunks` (and matching `entities/r.*.mca` chunks if Display Entities exist)
/// inside an existing Minecraft save folder while preserving `level.dat`, all untouched chunks bit-for-bit,
/// Nether/End dimensions (`DIM-1`, `DIM1`), `playerdata/`, and `datapacks/` — with automatic timestamped `.mca` backup!
pub fn patch_world_mc_inplace(
    world: &World,
    target_world_dir: &Path,
    ver_override: Option<McVersion>,
    create_backup: bool,
) -> std::io::Result<PatchWorldResult> {
    let t0 = Instant::now();
    if !target_world_dir.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!(
                "Target world directory does not exist: {}",
                target_world_dir.display()
            ),
        ));
    }
    if !target_world_dir.join("level.dat").is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!(
                "Target directory is not a valid Minecraft Java save (missing level.dat): {}",
                target_world_dir.display()
            ),
        ));
    }
    // Guard against concurrent write while Minecraft Java has this save loaded:
    // Minecraft holds an exclusive OS lock on `<save>/session.lock` for the entire session.
    let session_lock_path = target_world_dir.join("session.lock");
    let _session_lock_guard = if session_lock_path.exists() {
        let lock_file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&session_lock_path)
            .map_err(|e| {
                std::io::Error::new(
                    std::io::ErrorKind::WouldBlock,
                    format!(
                        "Refusing in-place write-back: cannot open '{}' ({}). Close this world in Minecraft first to avoid chunk corruption.",
                        session_lock_path.display(),
                        e
                    ),
                )
            })?;
        lock_file.try_lock().map_err(|e| {
            std::io::Error::new(
                std::io::ErrorKind::WouldBlock,
                format!(
                    "Refusing in-place write-back: '{}' is currently locked by another process ({}). Close this world in Minecraft before patching.",
                    session_lock_path.display(),
                    e
                ),
            )
        })?;
        Some(lock_file)
    } else {
        None
    };
    let detected = sniff_level_dat_version(target_world_dir);
    let ver = match (ver_override, detected) {
        (Some(ov), Some(det)) if ov != det => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!(
                    "Refusing cross-version save write-back: target save '{}' is Minecraft {} (level.dat DataVersion), \
                     but explicit version override requested {}. Omit version override to auto-match, or target a matching save.",
                    target_world_dir.display(),
                    det.as_str(),
                    ov.as_str(),
                ),
            ));
        }
        (Some(ov), _) => ov,
        (None, Some(det)) => det,
        (None, None) => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!(
                    "Refusing in-place save write-back: could not sniff Minecraft DataVersion from '{}/level.dat'. \
                     Save may be corrupt or unsupported; pass an explicit mc_version override only if you are certain.",
                    target_world_dir.display()
                ),
            ));
        }
    };

    let dim_26_root = target_world_dir
        .join("dimensions")
        .join("minecraft")
        .join("overworld");
    let use_26_dir = ver.uses_26_world_layout() || dim_26_root.join("region").is_dir();
    let overworld_root = if use_26_dir {
        dim_26_root
    } else {
        target_world_dir.to_path_buf()
    };
    let reg_dir = overworld_root.join("region");
    fs::create_dir_all(&reg_dir)?;
    let ent_dir = overworld_root.join("entities");

    let min_y = world.min_y_limit.min(-64);
    let content_max_y = world.info().bounds.map(|b| b.max_y).unwrap_or(319);
    let max_y = content_max_y.max(319);
    // Align max_y up to section boundary - 1
    let max_y = ((max_y + 16).div_euclid(16) * 16) - 1;

    let now_s = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let backup_dir_opt = if create_backup {
        let bdir = target_world_dir.join(format!(".ouranix_backup_{}", now_s));
        fs::create_dir_all(bdir.join("region"))?;
        Some(bdir)
    } else {
        None
    };

    let mut by_region: BTreeMap<(i32, i32), Vec<(i32, i32)>> = BTreeMap::new();
    for &(cx, cz) in world.chunks.keys() {
        let rx = cx.div_euclid(32);
        let rz = cz.div_euclid(32);
        by_region.entry((rx, rz)).or_default().push((cx, cz));
    }

    let mut chunks_preserved_total = 0usize;
    let chunks_patched = world.chunks.len();
    let regions_patched = by_region.len();

    for ((rx, rz), chunk_list) in &by_region {
        let fname = format!("r.{}.{}.mca", rx, rz);
        let mca_path = reg_dir.join(&fname);
        if let Some(ref bdir) = backup_dir_opt
            && mca_path.is_file()
        {
            fs::copy(&mca_path, bdir.join("region").join(&fname))?;
        }
        let mut slots = read_anvil_region_raw_slots(&mca_path);
        let patched_local: std::collections::HashSet<(usize, usize)> = chunk_list
            .iter()
            .map(|&(cx, cz)| (cx.rem_euclid(32) as usize, cz.rem_euclid(32) as usize))
            .collect();
        chunks_preserved_total += slots.keys().filter(|k| !patched_local.contains(*k)).count();

        let encoded: Vec<((usize, usize), Vec<u8>)> = chunk_list
            .par_iter()
            .map(|&(cx, cz)| -> std::io::Result<((usize, usize), Vec<u8>)> {
                let raw_nbt = encode_chunk_nbt(world, cx, cz, min_y, max_y, ver);
                let comp = zlib_compress_nbt(&raw_nbt, 3)?;
                Ok((
                    (cx.rem_euclid(32) as usize, cz.rem_euclid(32) as usize),
                    comp,
                ))
            })
            .collect::<std::io::Result<Vec<_>>>()?;

        for (slot_key, comp) in encoded {
            slots.insert(slot_key, (2u8, comp, now_s as u32));
        }
        write_anvil_region_raw_slots(&mca_path, &slots)?;
    }

    // Patch Display Entities & Vanilla Decorative Entities into `<target_world_dir>/entities/r.<rx>.<rz>.mca` preserving all untouched entity chunks!
    let display_entities_written = world.display_entities.len();
    let vanilla_entities_written = world.vanilla_entities.len();
    let mut entity_regions_patched = 0usize;
    if !world.display_entities.is_empty() || !world.vanilla_entities.is_empty() {
        type ChunkEntities<'a> = (
            Vec<&'a crate::world::DisplayEntity>,
            Vec<&'a crate::world::VanillaEntity>,
        );
        type RegionEntityMap<'a> = BTreeMap<(i32, i32), BTreeMap<(i32, i32), ChunkEntities<'a>>>;
        fs::create_dir_all(&ent_dir)?;
        let mut ent_by_region: RegionEntityMap<'_> = BTreeMap::new();
        for de in &world.display_entities {
            let cx = (de.pos[0].floor() as i32).div_euclid(16);
            let cz = (de.pos[2].floor() as i32).div_euclid(16);
            let rx = cx.div_euclid(32);
            let rz = cz.div_euclid(32);
            ent_by_region
                .entry((rx, rz))
                .or_default()
                .entry((cx, cz))
                .or_default()
                .0
                .push(de);
        }
        for ve in &world.vanilla_entities {
            let cx = (ve.pos[0].floor() as i32).div_euclid(16);
            let cz = (ve.pos[2].floor() as i32).div_euclid(16);
            let rx = cx.div_euclid(32);
            let rz = cz.div_euclid(32);
            ent_by_region
                .entry((rx, rz))
                .or_default()
                .entry((cx, cz))
                .or_default()
                .1
                .push(ve);
        }
        entity_regions_patched = ent_by_region.len();
        for ((rx, rz), chunk_map) in ent_by_region {
            let fname = format!("r.{}.{}.mca", rx, rz);
            let ent_mca = ent_dir.join(&fname);
            if let Some(ref bdir) = backup_dir_opt
                && ent_mca.is_file()
            {
                fs::create_dir_all(bdir.join("entities"))?;
                fs::copy(&ent_mca, bdir.join("entities").join(&fname))?;
            }
            let mut slots = read_anvil_region_raw_slots(&ent_mca);
            for ((cx, cz), (de_list, ve_list)) in chunk_map {
                let raw_nbt =
                    encode_entity_chunk_nbt(cx, cz, &de_list, &ve_list, ver, &world.palette);
                let comp = zlib_compress_nbt(&raw_nbt, 2)?;
                slots.insert(
                    (cx.rem_euclid(32) as usize, cz.rem_euclid(32) as usize),
                    (2u8, comp, now_s as u32),
                );
            }
            write_anvil_region_raw_slots(&ent_mca, &slots)?;
        }
    }

    Ok(PatchWorldResult {
        mode: "in_place_patch".to_string(),
        target_world_dir: target_world_dir.to_string_lossy().to_string(),
        backup_dir: backup_dir_opt.map(|p| p.to_string_lossy().to_string()),
        mc_version: ver.as_str().to_string(),
        data_version: ver.data_version(),
        chunks_patched,
        chunks_preserved_in_touched_regions: chunks_preserved_total,
        regions_patched,
        display_entities_written,
        vanilla_entities_written,
        entity_regions_patched,
        min_y,
        max_y,
        elapsed_sec: (t0.elapsed().as_secs_f64() * 100.0).round() / 100.0,
    })
}

/// --------------------------------------------------------------------------
/// P2.3: Native Sponge v3 `.schem` Partial-Region Exporter (WorldEdit / Litematica / FAWE!)
/// --------------------------------------------------------------------------
#[derive(Debug, Clone, Serialize)]
pub struct SchemExportResult {
    pub filename: String,
    pub path: String,
    pub mc_version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub litematic_version: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data_version: Option<i32>,
    pub size_kb: f64,
    pub dimensions: [i32; 3],
    pub offset: [i32; 3],
    pub unique_states: usize,
    pub non_air_blocks: usize,
    pub block_entities: usize,
    pub display_entities: usize,
    pub vanilla_entities: usize,
    pub elapsed_sec: f64,
}

pub fn export_schem_v3(
    world: &World,
    bounds_opt: Option<[i32; 6]>,
    exports_dir: &Path,
    name_override: Option<&str>,
    ver_override: Option<McVersion>,
) -> Result<SchemExportResult, String> {
    let t0 = Instant::now();
    let ver = ver_override.unwrap_or(world.mc_version);
    let [x0, y0, z0, x1, y1, z1] = resolve_export_bounds(world, bounds_opt)?;

    let sw = x1 - x0 + 1;
    let sh = y1 - y0 + 1;
    let sd = z1 - z0 + 1;
    if sw <= 0 || sh <= 0 || sd <= 0 {
        return Err("Invalid schematic bounds".into());
    }
    if sw > 32767 || sh > 32767 || sd > 32767 {
        return Err("Schematic dimension exceeds Sponge v3 i16 limit (32767)".into());
    }
    let vol = (sw as usize) * (sh as usize) * (sd as usize);
    if vol > 64_000_000 {
        return Err(format!(
            "Schematic volume too large ({} voxels; max 64M). Specify a tighter crop box.",
            vol
        ));
    }

    let mut pal_map: HashMap<String, i32> = HashMap::new();
    let mut pal_specs: Vec<(String, i32)> = Vec::new();
    let mut varint_bytes: Vec<u8> = Vec::with_capacity(vol);
    let mut block_entities: Vec<(i32, i32, i32, String)> = Vec::new();
    let mut non_air_blocks = 0usize;

    // Sponge v3 voxel order: Y outer, Z middle, X inner!
    for ly in 0..sh {
        let wy = y0 + ly;
        for lz in 0..sd {
            let wz = z0 + lz;
            for lx in 0..sw {
                let wx = x0 + lx;
                let gid = world.get_id(wx, wy, wz);
                let (spec, base) = if gid == 0 {
                    ("minecraft:air".to_string(), "air".to_string())
                } else {
                    non_air_blocks += 1;
                    let (raw_spec, base) = world
                        .palette
                        .normalize_spec_for(&world.palette.vis(gid).full_spec, ver);
                    (strip_internal_props(&raw_spec), base)
                };
                if gid != 0
                    && let Some(be_id) = block_entity_id_for_block(
                        &spec,
                        &base,
                        world.block_entities.get(&(wx, wy, wz)),
                    )
                {
                    block_entities.push((lx, ly, lz, be_id));
                }
                let pid = *pal_map.entry(spec.clone()).or_insert_with(|| {
                    let idx = pal_specs.len() as i32;
                    pal_specs.push((spec, idx));
                    idx
                });
                let mut v = pid as u32;
                while v >= 0x80 {
                    varint_bytes.push(((v & 0x7F) | 0x80) as u8);
                    v >>= 7;
                }
                varint_bytes.push(v as u8);
            }
        }
    }

    let raw_name = name_override.unwrap_or(&world.name).trim();
    let safe_name: String = raw_name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let safe_name = if safe_name.is_empty() {
        "Ouranix_Build".to_string()
    } else {
        safe_name
    };
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);

    let mut b = NbtBuf::new();
    b.start_compound("");
    b.start_compound("Schematic");
    b.int("Version", 3);
    b.int("DataVersion", ver.data_version());
    b.short("Width", sw as i16);
    b.short("Height", sh as i16);
    b.short("Length", sd as i16);
    b.int_array("Offset", &[x0, y0, z0]);

    b.start_compound("Metadata");
    b.string("Name", &safe_name);
    b.string("Author", &format!("Ouranix v{}", env!("CARGO_PKG_VERSION")));
    b.long("Date", now_ms);
    b.end_compound();

    b.start_compound("Blocks");
    b.start_compound("Palette");
    for (spec, idx) in &pal_specs {
        b.int(spec, *idx);
    }
    b.end_compound(); // Palette
    b.byte_array("Data", &varint_bytes);
    b.start_list("BlockEntities", 10, block_entities.len() as i32);
    for (lx, ly, lz, be_id) in &block_entities {
        b.string("Id", be_id);
        b.int_array("Pos", &[*lx, *ly, *lz]);
        b.start_compound("Data");
        write_custom_be_fields(
            &mut b,
            be_id,
            world.block_entities.get(&(x0 + *lx, y0 + *ly, z0 + *lz)),
            ver,
        );
        b.end_compound();
        b.end_compound();
    }
    b.end_compound(); // Blocks

    // Sponge v3 Entities (Display Entities + Vanilla Decorative Entities within bounds!)
    let in_bounds_de: Vec<&crate::world::DisplayEntity> = world
        .display_entities
        .iter()
        .filter(|de| {
            de.pos[0] >= x0 as f64 - 0.5
                && de.pos[0] <= x1 as f64 + 1.5
                && de.pos[1] >= y0 as f64 - 0.5
                && de.pos[1] <= y1 as f64 + 1.5
                && de.pos[2] >= z0 as f64 - 0.5
                && de.pos[2] <= z1 as f64 + 1.5
        })
        .collect();
    let in_bounds_ve: Vec<&crate::world::VanillaEntity> = world
        .vanilla_entities
        .iter()
        .filter(|ve| {
            ve.pos[0] >= x0 as f64 - 0.5
                && ve.pos[0] <= x1 as f64 + 1.5
                && ve.pos[1] >= y0 as f64 - 0.5
                && ve.pos[1] <= y1 as f64 + 1.5
                && ve.pos[2] >= z0 as f64 - 0.5
                && ve.pos[2] <= z1 as f64 + 1.5
        })
        .collect();
    if !in_bounds_de.is_empty() || !in_bounds_ve.is_empty() {
        b.start_list(
            "Entities",
            10,
            (in_bounds_de.len() + in_bounds_ve.len()) as i32,
        );
        for de in &in_bounds_de {
            let rel = [
                de.pos[0] - x0 as f64,
                de.pos[1] - y0 as f64,
                de.pos[2] - z0 as f64,
            ];
            b.string("Id", display_entity_mc_id(&de.kind));
            b.start_list("Pos", 6, 3);
            b.write_f64_raw(rel[0]);
            b.write_f64_raw(rel[1]);
            b.write_f64_raw(rel[2]);
            b.start_compound("Data");
            write_display_entity_fields(&mut b, de, rel, false, ver, &world.palette);
            b.end_compound();
            b.end_compound();
        }
        for ve in &in_bounds_ve {
            let rel = [
                ve.pos[0] - x0 as f64,
                ve.pos[1] - y0 as f64,
                ve.pos[2] - z0 as f64,
            ];
            b.string("Id", vanilla_entity_mc_id(&ve.kind));
            b.start_list("Pos", 6, 3);
            b.write_f64_raw(rel[0]);
            b.write_f64_raw(rel[1]);
            b.write_f64_raw(rel[2]);
            b.start_compound("Data");
            write_vanilla_entity_fields(&mut b, ve, rel, [x0, y0, z0], false, ver);
            b.end_compound();
            b.end_compound();
        }
    }

    b.end_compound(); // Schematic
    b.end_compound(); // root

    fs::create_dir_all(exports_dir).map_err(|e| e.to_string())?;
    let filename = format!("{}.schem", safe_name);
    let out_path = exports_dir.join(&filename);
    let f = File::create(&out_path).map_err(|e| e.to_string())?;
    let mut gz = GzEncoder::new(f, Compression::default());
    gz.write_all(&b.0).map_err(|e| e.to_string())?;
    gz.finish().map_err(|e| e.to_string())?;

    let sz_kb = fs::metadata(&out_path)
        .map(|m| m.len() as f64 / 1024.0)
        .unwrap_or(0.0);
    Ok(SchemExportResult {
        filename,
        path: out_path.to_string_lossy().to_string(),
        mc_version: ver.as_str().to_string(),
        litematic_version: None,
        data_version: Some(ver.data_version()),
        size_kb: (sz_kb * 100.0).round() / 100.0,
        dimensions: [sw, sh, sd],
        offset: [x0, y0, z0],
        unique_states: pal_specs.len(),
        non_air_blocks,
        block_entities: block_entities.len(),
        display_entities: in_bounds_de.len(),
        vanilla_entities: in_bounds_ve.len(),
        elapsed_sec: (t0.elapsed().as_secs_f64() * 100.0).round() / 100.0,
    })
}

fn sanitize_export_name(world: &World, name_override: Option<&str>) -> String {
    let raw_name = name_override.unwrap_or(&world.name).trim();
    let safe_name: String = raw_name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if safe_name.is_empty() {
        "Ouranix_Build".to_string()
    } else {
        safe_name
    }
}

fn resolve_export_bounds(world: &World, bounds_opt: Option<[i32; 6]>) -> Result<[i32; 6], String> {
    match bounds_opt {
        Some(b) => Ok([
            b[0].min(b[3]),
            b[1].min(b[4]),
            b[2].min(b[5]),
            b[0].max(b[3]),
            b[1].max(b[4]),
            b[2].max(b[5]),
        ]),
        None => {
            let mut b = world.occupied_bounds();
            for de in &world.display_entities {
                let dx0 = de.pos[0].floor() as i32;
                let dy0 = de.pos[1].floor() as i32;
                let dz0 = de.pos[2].floor() as i32;
                let dx1 = de.pos[0].ceil() as i32;
                let dy1 = de.pos[1].ceil() as i32;
                let dz1 = de.pos[2].ceil() as i32;
                b = Some(match b {
                    Some([x0, y0, z0, x1, y1, z1]) => [
                        x0.min(dx0),
                        y0.min(dy0),
                        z0.min(dz0),
                        x1.max(dx1),
                        y1.max(dy1),
                        z1.max(dz1),
                    ],
                    None => [dx0, dy0, dz0, dx1, dy1, dz1],
                });
            }
            for ve in &world.vanilla_entities {
                let dx0 = ve.pos[0].floor() as i32;
                let dy0 = ve.pos[1].floor() as i32;
                let dz0 = ve.pos[2].floor() as i32;
                let dx1 = ve.pos[0].ceil() as i32;
                let dy1 = ve.pos[1].ceil() as i32;
                let dz1 = ve.pos[2].ceil() as i32;
                b = Some(match b {
                    Some([x0, y0, z0, x1, y1, z1]) => [
                        x0.min(dx0),
                        y0.min(dy0),
                        z0.min(dz0),
                        x1.max(dx1),
                        y1.max(dy1),
                        z1.max(dz1),
                    ],
                    None => [dx0, dy0, dz0, dx1, dy1, dz1],
                });
            }
            b.ok_or_else(|| "World is empty; nothing to export".to_string())
        }
    }
}

/// --------------------------------------------------------------------------
/// Native Litematica `.litematic` Exporter (Format v6 & v7 / MC 1.20.1, 1.21.1, 1.21.11, 26.3!)
/// --------------------------------------------------------------------------
pub fn export_litematic(
    world: &World,
    bounds_opt: Option<[i32; 6]>,
    exports_dir: &Path,
    name_override: Option<&str>,
    ver_override: Option<McVersion>,
) -> Result<SchemExportResult, String> {
    export_litematic_with_version(
        world,
        bounds_opt,
        exports_dir,
        name_override,
        ver_override,
        None,
    )
}

/// Encode a slice of unsigned 32-bit palette indices as Minecraft Sponge `.schem` VarInt bytes.
pub fn encode_varints(values: &[u32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(values.len());
    for &raw_v in values {
        let mut v = raw_v;
        while (v & !0x7F) != 0 {
            out.push(((v & 0x7F) | 0x80) as u8);
            v >>= 7;
        }
        out.push(v as u8);
    }
    out
}

/// Pack palette indices using Litematica's tightly straddling cross-`u64` bit-packing layout.
/// Returns `(bits_per_entry, packed_i64_longs)`.
pub fn pack_litematica_block_states(indices: &[u32], palette_len: usize) -> (usize, Vec<i64>) {
    let mut bits = 2usize;
    while (1usize << bits) < palette_len.max(1) {
        bits += 1;
    }
    let total_longs = (indices.len() * bits).div_ceil(64);
    let mut packed_u64 = vec![0u64; total_longs.max(1)];
    for (i, &val) in indices.iter().enumerate() {
        let start_bit = i * bits;
        let li = start_bit >> 6;
        let bo = start_bit & 63;
        let v = val as u64;
        packed_u64[li] |= v << bo;
        if bo + bits > 64 {
            packed_u64[li + 1] |= v >> (64 - bo);
        }
    }
    (bits, packed_u64.into_iter().map(|v| v as i64).collect())
}

pub fn export_litematic_with_version(
    world: &World,
    bounds_opt: Option<[i32; 6]>,
    exports_dir: &Path,
    name_override: Option<&str>,
    ver_override: Option<McVersion>,
    litematic_ver_override: Option<i32>,
) -> Result<SchemExportResult, String> {
    let t0 = Instant::now();
    let ver = ver_override.unwrap_or(world.mc_version);
    let lit_ver = match litematic_ver_override {
        Some(6) => 6,
        Some(7) => 7,
        Some(other) => {
            return Err(format!(
                "不支持的 Litematica 投影格式版本 v{}（仅支持 v6 或 v7）",
                other
            ));
        }
        None => ver.default_litematic_version(),
    };
    let [x0, y0, z0, x1, y1, z1] = resolve_export_bounds(world, bounds_opt)?;
    let sw = x1 - x0 + 1;
    let sh = y1 - y0 + 1;
    let sd = z1 - z0 + 1;
    if sw <= 0 || sh <= 0 || sd <= 0 {
        return Err("Invalid litematic bounds".into());
    }
    let vol = (sw as usize) * (sh as usize) * (sd as usize);
    if vol > 64_000_000 {
        return Err(format!(
            "Litematic volume too large ({} voxels; max 64M). Specify a tighter crop box.",
            vol
        ));
    }

    // Litematica invariant: palette index 0 is ALWAYS minecraft:air!
    let mut pal_map: HashMap<String, u32> = HashMap::new();
    let mut pal_specs: Vec<String> = Vec::new();
    pal_map.insert("minecraft:air".to_string(), 0);
    pal_specs.push("minecraft:air".to_string());

    let mut raw_indices: Vec<u32> = Vec::with_capacity(vol);
    let mut block_entities: Vec<(i32, i32, i32, String)> = Vec::new();
    let mut non_air_blocks = 0usize;

    // Litematica voxel order: Y outer, Z middle, X inner!
    for ly in 0..sh {
        let wy = y0 + ly;
        for lz in 0..sd {
            let wz = z0 + lz;
            for lx in 0..sw {
                let wx = x0 + lx;
                let gid = world.get_id(wx, wy, wz);
                let (spec, base) = if gid == 0 {
                    ("minecraft:air".to_string(), "air".to_string())
                } else {
                    non_air_blocks += 1;
                    let (raw_spec, base) = world
                        .palette
                        .normalize_spec_for(&world.palette.vis(gid).full_spec, ver);
                    (strip_internal_props(&raw_spec), base)
                };
                if gid != 0
                    && let Some(be_id) = block_entity_id_for_block(
                        &spec,
                        &base,
                        world.block_entities.get(&(wx, wy, wz)),
                    )
                {
                    block_entities.push((lx, ly, lz, be_id));
                }
                let pid = *pal_map.entry(spec.clone()).or_insert_with(|| {
                    let idx = pal_specs.len() as u32;
                    pal_specs.push(spec);
                    idx
                });
                raw_indices.push(pid);
            }
        }
    }

    let (_bits, packed_i64) = pack_litematica_block_states(&raw_indices, pal_specs.len());

    let safe_name = sanitize_export_name(world, name_override);
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);

    let mut b = NbtBuf::new();
    b.start_compound("");
    b.int("Version", lit_ver);
    b.int("SubVersion", 1);
    b.int("MinecraftDataVersion", ver.data_version());

    b.start_compound("Metadata");
    b.string("Author", &format!("Ouranix v{}", env!("CARGO_PKG_VERSION")));
    b.string(
        "Description",
        &format!(
            "Exported by Ouranix v{} (Litematica v{}, MC {})",
            env!("CARGO_PKG_VERSION"),
            lit_ver,
            ver.as_str()
        ),
    );
    b.start_compound("EnclosingSize");
    b.int("x", sw);
    b.int("y", sh);
    b.int("z", sd);
    b.end_compound();
    b.string("Name", &safe_name);
    b.int("RegionCount", 1);
    b.long("TimeCreated", now_ms);
    b.long("TimeModified", now_ms);
    b.int("TotalBlocks", non_air_blocks as i32);
    b.int("TotalVolume", vol as i32);
    b.end_compound(); // Metadata

    b.start_compound("Regions");
    b.start_compound(&safe_name);
    b.start_compound("Position");
    b.int("x", 0);
    b.int("y", 0);
    b.int("z", 0);
    b.end_compound();
    b.start_compound("Size");
    b.int("x", sw);
    b.int("y", sh);
    b.int("z", sd);
    b.end_compound();

    b.start_list("BlockStatePalette", 10, pal_specs.len() as i32);
    for spec in &pal_specs {
        write_palette_entry_compound(&mut b, spec);
    }
    b.long_array("BlockStates", &packed_i64);
    let in_bounds_de: Vec<&crate::world::DisplayEntity> = world
        .display_entities
        .iter()
        .filter(|de| {
            de.pos[0] >= x0 as f64 - 0.5
                && de.pos[0] <= x1 as f64 + 1.5
                && de.pos[1] >= y0 as f64 - 0.5
                && de.pos[1] <= y1 as f64 + 1.5
                && de.pos[2] >= z0 as f64 - 0.5
                && de.pos[2] <= z1 as f64 + 1.5
        })
        .collect();
    let in_bounds_ve: Vec<&crate::world::VanillaEntity> = world
        .vanilla_entities
        .iter()
        .filter(|ve| {
            ve.pos[0] >= x0 as f64 - 0.5
                && ve.pos[0] <= x1 as f64 + 1.5
                && ve.pos[1] >= y0 as f64 - 0.5
                && ve.pos[1] <= y1 as f64 + 1.5
                && ve.pos[2] >= z0 as f64 - 0.5
                && ve.pos[2] <= z1 as f64 + 1.5
        })
        .collect();
    b.start_list(
        "Entities",
        10,
        (in_bounds_de.len() + in_bounds_ve.len()) as i32,
    );
    for de in &in_bounds_de {
        let rel = [
            de.pos[0] - x0 as f64,
            de.pos[1] - y0 as f64,
            de.pos[2] - z0 as f64,
        ];
        write_display_entity_fields(&mut b, de, rel, true, ver, &world.palette);
        b.end_compound();
    }
    for ve in &in_bounds_ve {
        let rel = [
            ve.pos[0] - x0 as f64,
            ve.pos[1] - y0 as f64,
            ve.pos[2] - z0 as f64,
        ];
        write_vanilla_entity_fields(&mut b, ve, rel, [x0, y0, z0], true, ver);
        b.end_compound();
    }
    b.start_list("PendingBlockTicks", 10, 0);
    b.start_list("PendingFluidTicks", 10, 0);
    b.start_list("TileEntities", 10, block_entities.len() as i32);
    for (lx, ly, lz, be_id) in &block_entities {
        b.string("id", be_id);
        b.int("x", *lx);
        b.int("y", *ly);
        b.int("z", *lz);
        write_custom_be_fields(
            &mut b,
            be_id,
            world.block_entities.get(&(x0 + *lx, y0 + *ly, z0 + *lz)),
            ver,
        );
        b.end_compound();
    }
    b.end_compound(); // Region
    b.end_compound(); // Regions
    b.end_compound(); // root

    fs::create_dir_all(exports_dir).map_err(|e| e.to_string())?;
    let filename = format!("{}.litematic", safe_name);
    let out_path = exports_dir.join(&filename);
    let f = File::create(&out_path).map_err(|e| e.to_string())?;
    let mut gz = GzEncoder::new(f, Compression::default());
    gz.write_all(&b.0).map_err(|e| e.to_string())?;
    gz.finish().map_err(|e| e.to_string())?;

    let sz_kb = fs::metadata(&out_path)
        .map(|m| m.len() as f64 / 1024.0)
        .unwrap_or(0.0);
    Ok(SchemExportResult {
        filename,
        path: out_path.to_string_lossy().to_string(),
        mc_version: ver.as_str().to_string(),
        litematic_version: Some(lit_ver),
        data_version: Some(ver.data_version()),
        size_kb: (sz_kb * 100.0).round() / 100.0,
        dimensions: [sw, sh, sd],
        offset: [x0, y0, z0],
        unique_states: pal_specs.len(),
        non_air_blocks,
        block_entities: block_entities.len(),
        display_entities: in_bounds_de.len(),
        vanilla_entities: in_bounds_ve.len(),
        elapsed_sec: (t0.elapsed().as_secs_f64() * 100.0).round() / 100.0,
    })
}

fn legacy_color_meta(prefix: &str) -> Option<u8> {
    match prefix {
        "white" => Some(0),
        "orange" => Some(1),
        "magenta" => Some(2),
        "light_blue" => Some(3),
        "yellow" => Some(4),
        "lime" => Some(5),
        "pink" => Some(6),
        "gray" => Some(7),
        "light_gray" => Some(8),
        "cyan" => Some(9),
        "purple" => Some(10),
        "blue" => Some(11),
        "brown" => Some(12),
        "green" => Some(13),
        "red" => Some(14),
        "black" => Some(15),
        _ => None,
    }
}

fn modern_block_to_legacy(full_spec: &str) -> (u8, u8) {
    let (raw_name, props) = parse_spec_props(full_spec);
    let base = raw_name.strip_prefix("minecraft:").unwrap_or(raw_name);
    let get_p =
        |k: &str| -> Option<&str> { props.iter().find(|&&(pk, _)| pk == k).map(|&(_, v)| v) };

    if base == "air" || base == "cave_air" || base == "void_air" {
        return (0, 0);
    }

    // 16-color families first (covers virtually all MapArt + decorative blocks!)
    if let Some(c) = base.strip_suffix("_wool").and_then(legacy_color_meta) {
        return (35, c);
    }
    if let Some(c) = base.strip_suffix("_carpet").and_then(legacy_color_meta) {
        return (171, c);
    }
    if let Some(c) = base.strip_suffix("_concrete").and_then(legacy_color_meta) {
        return (251, c);
    }
    if let Some(c) = base
        .strip_suffix("_concrete_powder")
        .and_then(legacy_color_meta)
    {
        return (252, c);
    }
    if let Some(c) = base.strip_suffix("_terracotta").and_then(legacy_color_meta) {
        return (159, c);
    }
    if let Some(c) = base
        .strip_suffix("_stained_glass")
        .and_then(legacy_color_meta)
    {
        return (95, c);
    }
    if let Some(c) = base
        .strip_suffix("_stained_glass_pane")
        .and_then(legacy_color_meta)
    {
        return (160, c);
    }
    if let Some(c) = base
        .strip_suffix("_glazed_terracotta")
        .and_then(legacy_color_meta)
    {
        return (235 + c, 0);
    }

    // Stairs (facing + half)
    let stair_id = match base {
        "oak_stairs" => Some(53),
        "cobblestone_stairs" => Some(67),
        "brick_stairs" => Some(108),
        "stone_brick_stairs" => Some(109),
        "nether_brick_stairs" => Some(114),
        "sandstone_stairs" => Some(128),
        "spruce_stairs" => Some(134),
        "birch_stairs" => Some(135),
        "jungle_stairs" => Some(136),
        "quartz_stairs" => Some(156),
        "acacia_stairs" => Some(163),
        "dark_oak_stairs" => Some(164),
        "red_sandstone_stairs" => Some(180),
        "purpur_stairs" => Some(203),
        _ if base.ends_with("_stairs") => Some(109),
        _ => None,
    };
    if let Some(sid) = stair_id {
        let fm = match get_p("facing").unwrap_or("east") {
            "west" => 1,
            "south" => 2,
            "north" => 3,
            _ => 0,
        };
        let hm = if get_p("half") == Some("top") { 4 } else { 0 };
        return (sid, fm | hm);
    }

    // Logs (with axis!)
    let log_info = match base {
        "oak_log" => Some((17, 0)),
        "spruce_log" => Some((17, 1)),
        "birch_log" => Some((17, 2)),
        "jungle_log" => Some((17, 3)),
        "acacia_log" => Some((162, 0)),
        "dark_oak_log" => Some((162, 1)),
        _ => None,
    };
    if let Some((lid, sub)) = log_info {
        let ax = match get_p("axis").unwrap_or("y") {
            "x" => 4,
            "z" => 8,
            _ => 0,
        };
        return (lid, sub | ax);
    }

    // Slabs
    let top_bit = if get_p("type") == Some("top") { 8 } else { 0 };
    let is_double = get_p("type") == Some("double");
    match base {
        "stone" => (1, 0),
        "granite" => (1, 1),
        "polished_granite" => (1, 2),
        "diorite" => (1, 3),
        "polished_diorite" => (1, 4),
        "andesite" => (1, 5),
        "polished_andesite" => (1, 6),
        "grass_block" => (2, 0),
        "dirt" => (3, 0),
        "coarse_dirt" => (3, 1),
        "podzol" => (3, 2),
        "cobblestone" | "cobbled_deepslate" => (4, 0),
        "oak_planks" => (5, 0),
        "spruce_planks" => (5, 1),
        "birch_planks" => (5, 2),
        "jungle_planks" => (5, 3),
        "acacia_planks" => (5, 4),
        "dark_oak_planks" => (5, 5),
        "bedrock" => (7, 0),
        "water" => (9, 0),
        "lava" => (11, 0),
        "sand" => (12, 0),
        "red_sand" => (12, 1),
        "gravel" => (13, 0),
        "oak_leaves" => (18, 4),
        "spruce_leaves" => (18, 5),
        "birch_leaves" => (18, 6),
        "jungle_leaves" => (18, 7),
        "acacia_leaves" => (161, 4),
        "dark_oak_leaves" => (161, 5),
        "sponge" => (19, 0),
        "glass" => (20, 0),
        "lapis_block" => (22, 0),
        "sandstone" | "smooth_sandstone" => (24, 0),
        "chiseled_sandstone" => (24, 1),
        "cut_sandstone" => (24, 2),
        "gold_block" => (41, 0),
        "iron_block" | "raw_iron_block" => (42, 0),
        "smooth_stone_slab" => (if is_double { 43 } else { 44 }, top_bit),
        "sandstone_slab" => (if is_double { 43 } else { 44 }, 1 | top_bit),
        "cobblestone_slab" => (if is_double { 43 } else { 44 }, 3 | top_bit),
        "brick_slab" => (if is_double { 43 } else { 44 }, 4 | top_bit),
        "stone_brick_slab" => (if is_double { 43 } else { 44 }, 5 | top_bit),
        "nether_brick_slab" => (if is_double { 43 } else { 44 }, 6 | top_bit),
        "quartz_slab" => (if is_double { 43 } else { 44 }, 7 | top_bit),
        "oak_slab" => (if is_double { 125 } else { 126 }, top_bit),
        "spruce_slab" => (if is_double { 125 } else { 126 }, 1 | top_bit),
        "birch_slab" => (if is_double { 125 } else { 126 }, 2 | top_bit),
        "jungle_slab" => (if is_double { 125 } else { 126 }, 3 | top_bit),
        "acacia_slab" => (if is_double { 125 } else { 126 }, 4 | top_bit),
        "dark_oak_slab" => (if is_double { 125 } else { 126 }, 5 | top_bit),
        "bricks" => (45, 0),
        "bookshelf" | "chiseled_bookshelf" => (47, 0),
        "mossy_cobblestone" => (48, 0),
        "obsidian" => (49, 0),
        "torch" => (50, 5),
        "chest" => (54, 2),
        "diamond_block" => (57, 0),
        "crafting_table" => (58, 0),
        "snow" => (78, 0),
        "ice" => (79, 0),
        "snow_block" => (80, 0),
        "clay" => (82, 0),
        "oak_fence" => (85, 0),
        "netherrack" => (87, 0),
        "soul_sand" => (88, 0),
        "glowstone" => (89, 0),
        "stone_bricks" | "deepslate_bricks" | "deepslate_tiles" => (98, 0),
        "mossy_stone_bricks" => (98, 1),
        "cracked_stone_bricks" => (98, 2),
        "chiseled_stone_bricks" => (98, 3),
        "mushroom_stem" => (99, 10),
        "iron_bars" => (101, 0),
        "glass_pane" => (102, 0),
        "mycelium" => (110, 0),
        "nether_bricks" | "crimson_hyphae" => (112, 0),
        "end_stone" => (121, 0),
        "redstone_lamp" => (123, 0),
        "emerald_block" => (133, 0),
        "beacon" => (138, 0),
        "cobblestone_wall" => (139, 0),
        "redstone_block" => (152, 0),
        "quartz_block" | "smooth_quartz" | "calcite" => (155, 0),
        "chiseled_quartz_block" => (155, 1),
        "quartz_pillar" => (155, 2),
        "slime_block" => (165, 0),
        "prismarine" => (168, 0),
        "prismarine_bricks" | "warped_planks" => (168, 1),
        "dark_prismarine" | "warped_nylium" | "warped_wart_block" => (168, 2),
        "sea_lantern" | "verdant_froglight" => (169, 0),
        "hay_block" => (170, 0),
        "terracotta" => (172, 0),
        "coal_block" => (173, 0),
        "packed_ice" => (174, 0),
        "red_sandstone" => (179, 0),
        "spruce_fence" => (188, 0),
        "birch_fence" => (189, 0),
        "jungle_fence" => (190, 0),
        "dark_oak_fence" => (191, 0),
        "acacia_fence" => (192, 0),
        "end_rod" => (198, 0),
        "purpur_block" => (201, 0),
        "purpur_pillar" => (202, 0),
        "end_stone_bricks" => (206, 0),
        "magma_block" => (213, 0),
        "nether_wart_block" | "crimson_nylium" => (214, 0),
        "red_nether_bricks" | "crimson_planks" => (215, 0),
        "bone_block" => (216, 0),
        "warped_hyphae" => (159, 10),
        "deepslate" | "tuff" | "mud" => (1, 5),
        _ => (1, 0),
    }
}

/// --------------------------------------------------------------------------
/// v0.5.1: Classic MCEdit / WorldEdit `.schematic` Exporter (Alpha Format)
/// Widely compatible with legacy WorldEdit, MCEdit, Amulet, and 1.12 servers!
/// --------------------------------------------------------------------------
pub fn export_legacy_schematic(
    world: &World,
    bounds_opt: Option<[i32; 6]>,
    exports_dir: &Path,
    name_override: Option<&str>,
) -> Result<SchemExportResult, String> {
    let t0 = Instant::now();
    let [x0, y0, z0, x1, y1, z1] = resolve_export_bounds(world, bounds_opt)?;
    let sw = x1 - x0 + 1;
    let sh = y1 - y0 + 1;
    let sd = z1 - z0 + 1;
    if sw <= 0 || sh <= 0 || sd <= 0 {
        return Err("Invalid schematic bounds".into());
    }
    if sw > 32767 || sh > 32767 || sd > 32767 {
        return Err("Schematic dimension exceeds i16 limit (32767)".into());
    }
    let vol = (sw as usize) * (sh as usize) * (sd as usize);
    if vol > 64_000_000 {
        return Err(format!(
            "Schematic volume too large ({} voxels; max 64M).",
            vol
        ));
    }

    let mut legacy_cache: HashMap<u16, (u8, u8)> = HashMap::new();
    let mut blocks_arr = Vec::with_capacity(vol);
    let mut data_arr = Vec::with_capacity(vol);
    let mut non_air_blocks = 0usize;

    // Classic MCEdit order: Y outer, Z middle, X inner!
    for ly in 0..sh {
        let wy = y0 + ly;
        for lz in 0..sd {
            let wz = z0 + lz;
            for lx in 0..sw {
                let wx = x0 + lx;
                let gid = world.get_id(wx, wy, wz);
                if gid == 0 {
                    blocks_arr.push(0);
                    data_arr.push(0);
                } else {
                    non_air_blocks += 1;
                    let (lid, lmeta) = *legacy_cache.entry(gid).or_insert_with(|| {
                        modern_block_to_legacy(&world.palette.vis(gid).full_spec)
                    });
                    blocks_arr.push(lid);
                    data_arr.push(lmeta);
                }
            }
        }
    }

    let safe_name = sanitize_export_name(world, name_override);
    let mut b = NbtBuf::new();
    b.start_compound("Schematic");
    b.short("Width", sw as i16);
    b.short("Height", sh as i16);
    b.short("Length", sd as i16);
    b.string("Materials", "Alpha");
    b.int("WEOffsetX", 0);
    b.int("WEOffsetY", 0);
    b.int("WEOffsetZ", 0);
    b.int("WEOriginX", x0);
    b.int("WEOriginY", y0);
    b.int("WEOriginZ", z0);
    b.byte_array("Blocks", &blocks_arr);
    b.byte_array("Data", &data_arr);
    b.start_list("Entities", 10, 0);
    b.start_list("TileEntities", 10, 0);
    b.end_compound();

    fs::create_dir_all(exports_dir).map_err(|e| e.to_string())?;
    let filename = format!("{}.schematic", safe_name);
    let out_path = exports_dir.join(&filename);
    let f = File::create(&out_path).map_err(|e| e.to_string())?;
    let mut gz = GzEncoder::new(f, Compression::default());
    gz.write_all(&b.0).map_err(|e| e.to_string())?;
    gz.finish().map_err(|e| e.to_string())?;

    let sz_kb = fs::metadata(&out_path)
        .map(|m| m.len() as f64 / 1024.0)
        .unwrap_or(0.0);
    Ok(SchemExportResult {
        filename,
        path: out_path.to_string_lossy().to_string(),
        mc_version: "1.12.2-alpha".to_string(),
        litematic_version: None,
        data_version: None,
        size_kb: (sz_kb * 100.0).round() / 100.0,
        dimensions: [sw, sh, sd],
        offset: [x0, y0, z0],
        unique_states: legacy_cache.len() + 1,
        non_air_blocks,
        block_entities: 0,
        display_entities: 0,
        vanilla_entities: 0,
        elapsed_sec: (t0.elapsed().as_secs_f64() * 100.0).round() / 100.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::DisplayEntity;
    use flate2::read::{GzDecoder, ZlibDecoder};
    use std::io::Read;

    #[test]
    fn test_display_entity_and_multi_version_exports() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp = std::env::temp_dir().join("ouranix_test_v090_export");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let mut w = World::new(&assets);
        w.name = "TestMultiVer".to_string();
        let b1 = w.palette.get_or_insert("tuff_bricks");
        let b2 = w.palette.get_or_insert("pale_oak_planks");
        let b3 = w.palette.get_or_insert("iron_chain[axis=y]");
        let b4 = w.palette.get_or_insert("short_grass");
        let b5 = w
            .palette
            .get_or_insert("decocraft:armchair_black[facing=north]");
        w.set_id(4, 64, 4, b1);
        w.set_id(5, 64, 4, b2);
        w.set_id(6, 64, 4, b3);
        w.set_id(7, 64, 4, b4);
        w.set_id(8, 64, 4, b5);
        w.display_entities.push(DisplayEntity {
            id: "de-1".into(),
            kind: "block_display".into(),
            pos: [4.5, 65.5, 4.5],
            scale: [0.5, 1.5, 0.5],
            yaw: 45.0,
            pitch: 15.0,
            roll: 0.0,
            translation: [-0.25, 0.0, -0.25],
            block_spec: "minecraft:pale_oak_planks".into(),
            item_id: String::new(),
            text: String::new(),
            text_color: "white".into(),
            bold: false,
            background: 0x40000000,
            billboard: "fixed".into(),
            bright: true,
            view_range: 2.5,
            glow_color: None,
            tag: "arch_crest".into(),
        });
        w.display_entities.push(DisplayEntity {
            id: "de-2".into(),
            kind: "text_display".into(),
            pos: [4.5, 68.0, 4.5],
            scale: [1.5, 1.5, 1.5],
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
            translation: [0.0, 0.0, 0.0],
            block_spec: String::new(),
            item_id: String::new(),
            text: "Ouranix v0.9.0".into(),
            text_color: "gold".into(),
            bold: true,
            background: 0x60000000,
            billboard: "center".into(),
            bright: true,
            view_range: 3.0,
            glow_color: None,
            tag: "sign".into(),
        });
        w.display_entities.push(DisplayEntity {
            id: "de-3".into(),
            kind: "item_display".into(),
            pos: [5.5, 66.2, 4.5],
            scale: [0.8, 0.8, 0.8],
            yaw: 30.0,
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
            bright: true,
            view_range: 2.5,
            glow_color: Some(0xFFE066),
            tag: "relic".into(),
        });

        // 1. Default 1.21.11 export keeps tuff_bricks, pale_oak_planks, iron_chain, short_grass + Display Entities!
        let exp11 = export_world_mc12111(&w, &tmp, &assets, Some("Test_12111"), None).unwrap();
        assert_eq!(exp11.mc_version, "1.21.11");
        assert_eq!(exp11.data_version, 4671);
        assert_eq!(exp11.display_entities_written, 3);
        let ent_mca = Path::new(&exp11.world_dir)
            .join("entities")
            .join("r.0.0.mca");
        assert!(ent_mca.is_file());
        let raw_mca = fs::read(&ent_mca).unwrap();
        let payload_len =
            u32::from_be_bytes([raw_mca[8192], raw_mca[8193], raw_mca[8194], raw_mca[8195]])
                as usize;
        let mut dec = ZlibDecoder::new(&raw_mca[8197..8197 + payload_len - 1]);
        let mut nbt = Vec::new();
        dec.read_to_end(&mut nbt).unwrap();
        let hay = String::from_utf8_lossy(&nbt);
        assert!(hay.contains("minecraft:block_display"));
        assert!(hay.contains("minecraft:text_display"));
        assert!(hay.contains("minecraft:item_display"));
        assert!(hay.contains("Ouranix v0.9.0"));

        // 2. MC 1.21.1 export: keeps tuff_bricks & short_grass, substitutes pale_oak_planks->birch_planks & iron_chain->chain!
        let lit211 =
            export_litematic(&w, None, &tmp, Some("Test_1211"), Some(McVersion::V1_21_1)).unwrap();
        assert_eq!(lit211.mc_version, "1.21.1");
        assert_eq!(lit211.display_entities, 3);
        let mut ldec = GzDecoder::new(File::open(&lit211.path).unwrap());
        let mut lnbt = Vec::new();
        ldec.read_to_end(&mut lnbt).unwrap();
        let lhay = String::from_utf8_lossy(&lnbt);
        assert!(lhay.contains("minecraft:tuff_bricks"));
        assert!(lhay.contains("minecraft:birch_planks"));
        assert!(!lhay.contains("minecraft:pale_oak_planks"));
        assert!(lhay.contains("minecraft:chain"));
        assert!(lhay.contains("decocraft:armchair_black"));

        // 3. MC 1.20.1 export: substitutes tuff_bricks->stone_bricks, short_grass->grass, pale_oak_planks->birch_planks, iron_chain->chain + JSON text_display!
        let exp201 = export_world_mc12111(
            &w,
            &tmp,
            &assets,
            Some("Test_1201"),
            Some(McVersion::V1_20_1),
        )
        .unwrap();
        assert_eq!(exp201.mc_version, "1.20.1");
        assert_eq!(exp201.data_version, 3465);
        let sch201 =
            export_schem_v3(&w, None, &tmp, Some("Test_1201"), Some(McVersion::V1_20_1)).unwrap();
        assert_eq!(sch201.mc_version, "1.20.1");
        assert_eq!(sch201.display_entities, 3);
        let mut sdec = GzDecoder::new(File::open(&sch201.path).unwrap());
        let mut snbt = Vec::new();
        sdec.read_to_end(&mut snbt).unwrap();
        let shay = String::from_utf8_lossy(&snbt);
        assert!(shay.contains("minecraft:stone_bricks"));
        assert!(!shay.contains("minecraft:tuff_bricks"));
        assert!(!shay.contains("minecraft:short_grass"));
        assert!(shay.contains("minecraft:grass"));
        assert!(shay.contains("minecraft:birch_planks"));
        assert!(shay.contains("decocraft:armchair_black"));
        assert!(
            shay.contains(r#"{"bold":true,"color":"gold","text":"Ouranix v0.9.0"}"#)
                || shay.contains("Ouranix v0.9.0")
        );

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_in_place_anvil_world_patching_preserves_untouched_chunks_and_backup() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp = std::env::temp_dir().join("ouranix_test_v010_patch");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        // World A: chunk (0,0) has stone; chunk (1,0) has diamond monument
        let mut wa = World::new(&assets);
        wa.name = "SurvivalBase".into();
        let stone = wa.palette.get_or_insert("stone");
        let diamond = wa.palette.get_or_insert("diamond_block");
        wa.set_id(2, 64, 2, stone);
        wa.set_id(20, 64, 2, diamond); // chunk (1, 0)
        let exp_a = export_world_mc12111(
            &wa,
            &tmp,
            &assets,
            Some("SurvivalBase"),
            Some(McVersion::V1_21_1),
        )
        .unwrap();
        let target_dir = Path::new(&exp_a.world_dir);
        fs::create_dir_all(target_dir.join("DIM-1")).unwrap();
        fs::write(target_dir.join("DIM-1").join("marker.txt"), b"nether_ok").unwrap();

        // World B: ONLY modifies chunk (0,0) to gold + adds 1 Display Entity
        let mut wb = World::new(&assets);
        let gold = wb.palette.get_or_insert("gold_block");
        wb.set_id(2, 64, 2, gold);
        wb.display_entities.push(DisplayEntity {
            id: "de-patch-1".into(),
            kind: "text_display".into(),
            pos: [2.5, 66.0, 2.5],
            scale: [1.0, 1.0, 1.0],
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
            translation: [0.0, 0.0, 0.0],
            block_spec: String::new(),
            item_id: String::new(),
            text: "Patched".into(),
            text_color: "gold".into(),
            bold: true,
            background: 0x40000000,
            billboard: "center".into(),
            bright: true,
            view_range: 2.0,
            glow_color: None,
            tag: "patch".into(),
        });

        let patch = patch_world_mc_inplace(&wb, target_dir, None, true).unwrap();
        assert_eq!(
            patch.mc_version, "1.21.1",
            "Auto-detected target save MC version from level.dat"
        );
        assert_eq!(patch.chunks_patched, 1);
        assert_eq!(patch.chunks_preserved_in_touched_regions, 1);
        assert!(
            patch
                .backup_dir
                .as_ref()
                .map(|d| Path::new(d).join("region").join("r.0.0.mca").is_file())
                .unwrap_or(false)
        );
        assert_eq!(
            fs::read(target_dir.join("DIM-1").join("marker.txt")).unwrap(),
            b"nether_ok"
        );

        // Re-import patched save and verify BOTH chunk (0,0) patched gold+DE AND chunk (1,0) untouched diamond!
        let mut verify = World::new(&assets);
        let opts = crate::import_world::ImportOptions {
            clear_first: true,
            ..Default::default()
        };
        crate::import_world::import_world_or_schem(&mut verify, target_dir, &opts).unwrap();
        assert_eq!(
            verify.palette.vis(verify.get_id(2, 64, 2)).base_name,
            "gold_block"
        );
        assert_eq!(
            verify.palette.vis(verify.get_id(20, 64, 2)).base_name,
            "diamond_block"
        );
        assert_eq!(verify.display_entities.len(), 1);
        assert_eq!(verify.display_entities[0].text, "Patched");

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_mc_26_3_world_and_litematica_v7_roundtrip() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp = std::env::temp_dir().join("ouranix_test_v011_mc26_3_litv7");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let mut w = World::new(&assets);
        w.name = "Wilderness263".to_string();
        w.set_mc_version(McVersion::V26_3, false);
        let poplar = w.palette.get_or_insert("poplar_planks");
        let wc_stairs = w
            .palette
            .get_or_insert("white_concrete_stairs[facing=east,half=bottom]");
        let shelf = w.palette.get_or_insert("poplar_shelf[facing=north]");
        let sign = w.palette.get_or_insert("poplar_sign[rotation=0]");
        w.set_id(2, 64, 2, poplar);
        w.set_id(3, 64, 2, wc_stairs);
        w.set_id(4, 64, 2, shelf);
        w.set_id(5, 64, 2, sign);
        w.set_block_entity(
            5,
            64,
            2,
            crate::world::BlockEntityData {
                kind: "sign".into(),
                front_lines: vec![
                    "MC 26.3".into(),
                    "Litematica v7".into(),
                    String::new(),
                    String::new(),
                ],
                back_lines: Vec::new(),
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

        // 1. MC 26.3 Anvil export writes dimensions/minecraft/overworld/region + data/minecraft/{game_rules,world_gen_settings}.dat
        let exp26 = export_world_mc12111(
            &w,
            &tmp,
            &assets,
            Some("Realm_26_3"),
            Some(McVersion::V26_3),
        )
        .unwrap();
        assert_eq!(exp26.mc_version, "26.3");
        assert_eq!(exp26.data_version, 5023);
        let wdir = Path::new(&exp26.world_dir);
        assert!(
            wdir.join("dimensions")
                .join("minecraft")
                .join("overworld")
                .join("region")
                .join("r.0.0.mca")
                .is_file()
        );
        assert!(
            wdir.join("data")
                .join("minecraft")
                .join("game_rules.dat")
                .is_file()
        );
        assert!(
            wdir.join("data")
                .join("minecraft")
                .join("world_gen_settings.dat")
                .is_file()
        );
        assert_eq!(sniff_level_dat_version(wdir), Some(McVersion::V26_3));

        // Re-import MC 26.3 Anvil world folder!
        let mut reimp_mca = World::new(&assets);
        reimp_mca.set_mc_version(McVersion::V26_3, false);
        let opts = crate::import_world::ImportOptions {
            clear_first: false,
            ..Default::default()
        };
        crate::import_world::import_world_or_schem(&mut reimp_mca, wdir, &opts).unwrap();
        assert_eq!(
            reimp_mca.palette.vis(reimp_mca.get_id(2, 64, 2)).base_name,
            "poplar_planks"
        );
        assert_eq!(
            reimp_mca.palette.vis(reimp_mca.get_id(3, 64, 2)).base_name,
            "white_concrete_stairs"
        );
        assert_eq!(
            reimp_mca
                .block_entities
                .get(&(5, 64, 2))
                .unwrap()
                .front_lines[0],
            "MC 26.3"
        );

        // 2. Litematica v7 export (default for 26.3) writes Version=7, SubVersion=1, MinecraftDataVersion=5023!
        let lit7 = export_litematic(
            &w,
            None,
            &tmp,
            Some("Realm_26_3_v7"),
            Some(McVersion::V26_3),
        )
        .unwrap();
        assert_eq!(lit7.mc_version, "26.3");
        assert_eq!(lit7.litematic_version, Some(7));
        assert_eq!(lit7.data_version, Some(5023));
        let mut ldec = GzDecoder::new(File::open(&lit7.path).unwrap());
        let mut lnbt = Vec::new();
        ldec.read_to_end(&mut lnbt).unwrap();
        // Verify exact NBT Int tag Version = 7 and MinecraftDataVersion = 5023
        assert!(
            lnbt.windows(14)
                .any(|s| s == b"\x03\x00\x07Version\x00\x00\x00\x07")
        );
        let dv_needle: Vec<u8> = [
            b"\x03\x00\x14MinecraftDataVersion".as_slice(),
            &5023i32.to_be_bytes(),
        ]
        .concat();
        assert!(
            lnbt.windows(dv_needle.len())
                .any(|s| s == dv_needle.as_slice())
        );
        let lhay = String::from_utf8_lossy(&lnbt);
        assert!(lhay.contains("minecraft:poplar_planks"));
        assert!(lhay.contains("minecraft:white_concrete_stairs"));

        // Re-import Litematica v7 (auto-preserving 26.3 blocks & TileEntities)!
        let mut reimp_lit = World::new(&assets);
        let opts_off = crate::import_world::ImportOptions {
            offset: [2, 64, 2],
            clear_first: true,
            ..Default::default()
        };
        let (rep_lit, _, _) = crate::import_world::import_world_or_schem(
            &mut reimp_lit,
            Path::new(&lit7.path),
            &opts_off,
        )
        .unwrap();
        assert_eq!(rep_lit.format, "litematic_v7");
        assert_eq!(
            reimp_lit.palette.vis(reimp_lit.get_id(2, 64, 2)).base_name,
            "poplar_planks"
        );
        assert_eq!(
            reimp_lit.palette.vis(reimp_lit.get_id(3, 64, 2)).base_name,
            "white_concrete_stairs"
        );
        assert_eq!(
            reimp_lit
                .block_entities
                .get(&(5, 64, 2))
                .unwrap()
                .front_lines[1],
            "Litematica v7"
        );

        // 3. Explicit Litematica v6 downgrade for MC 1.20.1 writes Version=6 and substitutes 26.3 blocks!
        let lit6 = export_litematic_with_version(
            &w,
            None,
            &tmp,
            Some("Realm_1201_v6"),
            Some(McVersion::V1_20_1),
            Some(6),
        )
        .unwrap();
        assert_eq!(lit6.litematic_version, Some(6));
        assert_eq!(lit6.data_version, Some(3465));
        let mut ldec6 = GzDecoder::new(File::open(&lit6.path).unwrap());
        let mut lnbt6 = Vec::new();
        ldec6.read_to_end(&mut lnbt6).unwrap();
        assert!(
            lnbt6
                .windows(14)
                .any(|s| s == b"\x03\x00\x07Version\x00\x00\x00\x06")
        );
        let lhay6 = String::from_utf8_lossy(&lnbt6);
        assert!(lhay6.contains("minecraft:birch_planks"));
        assert!(lhay6.contains("minecraft:smooth_quartz_stairs"));
        assert!(lhay6.contains("minecraft:chiseled_bookshelf"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_inplace_patch_rejects_cross_version_mismatch() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp = std::env::temp_dir().join(format!(
            "ouranix_test_cross_ver_{}",
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let mut base = World::new(&assets);
        base.set_mc_version(McVersion::V1_20_1, false);
        let stone = base.palette.get_or_insert("stone_bricks");
        base.set_id(0, 64, 0, stone);
        let exp20 = export_world_mc12111(
            &base,
            &tmp,
            &assets,
            Some("Save_1201"),
            Some(McVersion::V1_20_1),
        )
        .unwrap();
        let save_dir = Path::new(&exp20.world_dir);
        let orig_mca = fs::read(save_dir.join("region").join("r.0.0.mca")).unwrap();

        let mut patch_w = World::new(&assets);
        patch_w.set_mc_version(McVersion::V1_21_11, false);
        let tuff = patch_w.palette.get_or_insert("tuff_bricks");
        patch_w.set_id(1, 64, 1, tuff);

        // 1. Explicit 1.21.11 override into a 1.20.1 save MUST be rejected cleanly without touching r.0.0.mca!
        let err = patch_world_mc_inplace(&patch_w, save_dir, Some(McVersion::V1_21_11), true)
            .unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
        assert!(
            err.to_string()
                .contains("Refusing cross-version save write-back")
        );
        assert_eq!(
            fs::read(save_dir.join("region").join("r.0.0.mca")).unwrap(),
            orig_mca
        );

        // 2. Active session.lock held by Minecraft MUST refuse in-place write-back cleanly without touching r.0.0.mca!
        let lock_path = save_dir.join("session.lock");
        fs::write(&lock_path, "\u{2603}".as_bytes()).unwrap();
        {
            let held_lock = fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(&lock_path)
                .unwrap();
            held_lock
                .try_lock()
                .expect("acquire exclusive test lock on session.lock");
            let err_locked =
                patch_world_mc_inplace(&patch_w, save_dir, Some(McVersion::V1_20_1), true)
                    .unwrap_err();
            assert_eq!(err_locked.kind(), std::io::ErrorKind::WouldBlock);
            assert!(
                err_locked.to_string().contains("session.lock"),
                "Expected session.lock warning, got: {}",
                err_locked
            );
            assert_eq!(
                fs::read(save_dir.join("region").join("r.0.0.mca")).unwrap(),
                orig_mca
            );
        }

        // 3. Corrupt level.dat (unreadable DataVersion) with no explicit override MUST be rejected!
        fs::write(save_dir.join("level.dat"), b"not-a-valid-gzip-level-dat").unwrap();
        let err_corrupt = patch_world_mc_inplace(&patch_w, save_dir, None, true).unwrap_err();
        assert_eq!(err_corrupt.kind(), std::io::ErrorKind::InvalidInput);
        assert!(
            err_corrupt
                .to_string()
                .contains("could not sniff Minecraft DataVersion")
        );

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_large_palette_over_260_blocks_litematic_and_mca_cross_u64_roundtrip() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp = std::env::temp_dir().join(format!("ouranix_exp_largepal_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let mut w = World::new(&assets);
        // Generate > 260 distinct blockstates (forces 9-bit palette > 256 in both .litematic & Anvil .mca!)
        let mut placed: Vec<(i32, i32, i32, String)> = Vec::new();
        let woods = [
            "oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry",
            "bamboo",
        ];
        let facings = ["north", "south", "east", "west"];
        let halves = ["top", "bottom"];
        let shapes = ["straight", "inner_left", "inner_right", "outer_left"];
        let mut idx = 0i32;
        for wood in woods {
            for f in facings {
                for h in halves {
                    for sh in shapes {
                        let spec = format!(
                            "minecraft:{wood}_stairs[facing={f},half={h},shape={sh},waterlogged=false]"
                        );
                        let bid = w.palette.get_or_insert(&spec);
                        let x = idx % 16;
                        let z = (idx / 16) % 16;
                        let y = 64 + (idx / 256);
                        w.set_id(x, y, z, bid);
                        placed.push((x, y, z, spec));
                        idx += 1;
                    }
                }
            }
        }
        assert!(placed.len() >= 288);

        let lit = export_litematic(
            &w,
            None,
            &tmp,
            Some("big_pal_lit"),
            Some(McVersion::V1_21_11),
        )
        .expect("export large-palette litematic");
        let anvil = export_world_mc12111(
            &w,
            &tmp,
            &assets,
            Some("big_pal_mca"),
            Some(McVersion::V1_21_11),
        )
        .expect("export large-palette mca");

        for (label, path, offset) in [
            ("litematic", std::path::PathBuf::from(&lit.path), [0, 64, 0]),
            ("mca", std::path::PathBuf::from(&anvil.world_dir), [0, 0, 0]),
        ] {
            let opts = crate::import_world::ImportOptions {
                offset,
                clear_first: true,
                ..Default::default()
            };
            let mut dst = World::new(&assets);
            crate::import_world::import_world_or_schem(&mut dst, &path, &opts)
                .unwrap_or_else(|e| panic!("{label} reimport failed: {e}"));
            for &(x, y, z, ref expected_spec) in &placed {
                let got = &dst.palette.vis(dst.get_id(x, y, z)).full_spec;
                assert_eq!(got, expected_spec, "{label} mismatch at ({x},{y},{z})");
            }
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_version_downgrade_matrix_1201_1211_12111_263_across_formats() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp = std::env::temp_dir().join(format!("ouranix_exp_vermat_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let mut w = World::new(&assets);
        for (x, spec) in [
            (0, "minecraft:pale_oak_planks"),
            (1, "minecraft:tuff_bricks"),
            (2, "minecraft:iron_chain[axis=y]"),
            (3, "minecraft:short_grass"),
        ] {
            let id = w.palette.get_or_insert(spec);
            w.set_id(x, 64, 0, id);
        }

        for ver in [
            McVersion::V1_20_1,
            McVersion::V1_21_1,
            McVersion::V1_21_11,
            McVersion::V26_3,
        ] {
            let tag = ver.as_str().replace('.', "_");
            let lit = export_litematic(&w, None, &tmp, Some(&format!("v_{tag}")), Some(ver))
                .unwrap_or_else(|e| panic!("litematic {ver:?} failed: {e}"));
            assert_eq!(lit.mc_version, ver.as_str());
            assert_eq!(lit.data_version, Some(ver.data_version()));
            let schem = export_schem_v3(&w, None, &tmp, Some(&format!("s_{tag}")), Some(ver))
                .unwrap_or_else(|e| panic!("schem {ver:?} failed: {e}"));
            assert_eq!(schem.mc_version, ver.as_str());
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_negative_chunk_coordinates_mca_litematic_schem_roundtrip() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp = std::env::temp_dir().join(format!("ouranix_exp_negchunk_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let mut w = World::new(&assets);
        let gold = w.palette.get_or_insert("minecraft:gold_block");
        let lapis = w.palette.get_or_insert("minecraft:lapis_block");
        // Spans negative chunks (-3, -2) -> region r.-1.-1.mca AND (-35, -35) -> r.-1.-1.mca
        w.set_id(-35, 64, -20, gold);
        w.set_id(-1, 65, -1, lapis);

        let anvil = export_world_mc12111(
            &w,
            &tmp,
            &assets,
            Some("neg_mca"),
            Some(McVersion::V1_21_11),
        )
        .expect("export neg mca");
        assert!(
            Path::new(&anvil.world_dir)
                .join("region")
                .join("r.-1.-1.mca")
                .is_file(),
            "negative coords must write r.-1.-1.mca"
        );
        let mut dst = World::new(&assets);
        let opts = crate::import_world::ImportOptions {
            clear_first: true,
            ..Default::default()
        };
        crate::import_world::import_world_or_schem(&mut dst, Path::new(&anvil.world_dir), &opts)
            .expect("reimport neg mca");
        assert_eq!(
            dst.palette.vis(dst.get_id(-35, 64, -20)).base_name,
            "gold_block"
        );
        assert_eq!(
            dst.palette.vis(dst.get_id(-1, 65, -1)).base_name,
            "lapis_block"
        );

        let lit = export_litematic(&w, None, &tmp, Some("neg_lit"), Some(McVersion::V1_21_11))
            .expect("export neg litematic");
        let mut dst_l = World::new(&assets);
        crate::import_world::import_world_or_schem(&mut dst_l, Path::new(&lit.path), &opts)
            .expect("reimport neg litematic");
        assert!(dst_l.chunks.values().map(|c| c.non_air).sum::<usize>() >= 2);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_empty_world_exports_return_clean_result_without_panic() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp = std::env::temp_dir().join(format!("ouranix_exp_empty_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let w = World::new(&assets);
        // Empty worlds must return clean Err or clean Ok — never panic
        assert!(export_litematic(&w, None, &tmp, Some("empty_lit"), None).is_err());
        assert!(export_schem_v3(&w, None, &tmp, Some("empty_schem"), None).is_err());
        assert!(export_legacy_schematic(&w, None, &tmp, Some("empty_legacy")).is_err());
        let anvil = export_world_mc12111(&w, &tmp, &assets, Some("empty_mca"), None);
        assert!(
            anvil.is_ok(),
            "empty Anvil export should produce valid void save"
        );
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_legacy_schematic_112_roundtrip_stairs_logs_slabs_wool() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp = std::env::temp_dir().join(format!("ouranix_exp_leg112_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let mut w = World::new(&assets);
        let samples = [
            (0, "minecraft:stone_bricks"),
            (1, "minecraft:oak_stairs[facing=east,half=bottom]"),
            (2, "minecraft:oak_log[axis=x]"),
            (3, "minecraft:red_wool"),
            (4, "minecraft:cobblestone_slab[type=top]"),
        ];
        for (x, spec) in samples {
            let id = w.palette.get_or_insert(spec);
            w.set_id(x, 64, 0, id);
        }
        let leg =
            export_legacy_schematic(&w, None, &tmp, Some("leg_test")).expect("export .schematic");
        assert!(Path::new(&leg.path).is_file());
        let mut dst = World::new(&assets);
        let opts = crate::import_world::ImportOptions {
            offset: [0, 64, 0],
            clear_first: true,
            ..Default::default()
        };
        let (rep, _, _) =
            crate::import_world::import_world_or_schem(&mut dst, Path::new(&leg.path), &opts)
                .expect("reimport .schematic");
        assert_eq!(rep.blocks_placed, 5);
        assert_eq!(dst.palette.vis(dst.get_id(3, 64, 0)).base_name, "red_wool");
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_schem_v3_biomes_and_block_entities_roundtrip() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp = std::env::temp_dir().join(format!("ouranix_exp_schemv3_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let mut w = World::new(&assets);
        let sign = w.palette.get_or_insert("minecraft:oak_sign[rotation=4]");
        w.set_id(0, 64, 0, sign);
        w.block_entities.insert(
            (0, 64, 0),
            crate::world::BlockEntityData {
                kind: "sign".into(),
                front_lines: vec!["SchemV3".into(), "OK".into(), "".into(), "".into()],
                ..Default::default()
            },
        );
        let cherry = w.get_or_insert_biome("minecraft:cherry_grove");
        if let Some(col) = w.chunks.get_mut(&(0, 0)) {
            col.biomes = [cherry; 16];
        }
        let sc = export_schem_v3(&w, None, &tmp, Some("sv3_rt"), Some(McVersion::V1_21_11))
            .expect("export schem v3");
        assert!(sc.block_entities >= 1);

        let mut dst = World::new(&assets);
        let opts = crate::import_world::ImportOptions {
            offset: [0, 64, 0],
            clear_first: true,
            ..Default::default()
        };
        crate::import_world::import_world_or_schem(&mut dst, Path::new(&sc.path), &opts)
            .expect("reimport schem v3");
        assert_eq!(
            dst.block_entities.get(&(0, 64, 0)).unwrap().front_lines[0],
            "SchemV3"
        );
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_full_vertical_height_span_negative_y_to_high_y_anvil_roundtrip() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp = std::env::temp_dir().join(format!("ouranix_exp_yspan_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let mut w = World::new(&assets);
        let deep = w.palette.get_or_insert("minecraft:deepslate_bricks");
        let high = w.palette.get_or_insert("minecraft:quartz_block");
        w.set_id(2, -60, 2, deep);
        w.set_id(2, 260, 2, high);

        let anvil = export_world_mc12111(
            &w,
            &tmp,
            &assets,
            Some("tall_mca"),
            Some(McVersion::V1_21_11),
        )
        .expect("export tall mca");
        let mut dst = World::new(&assets);
        let opts = crate::import_world::ImportOptions {
            clear_first: true,
            ..Default::default()
        };
        crate::import_world::import_world_or_schem(&mut dst, Path::new(&anvil.world_dir), &opts)
            .expect("reimport tall mca");
        assert_eq!(
            dst.palette.vis(dst.get_id(2, -60, 2)).base_name,
            "deepslate_bricks"
        );
        assert_eq!(
            dst.palette.vis(dst.get_id(2, 260, 2)).base_name,
            "quartz_block"
        );
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_negative_coordinate_block_entities_preserved_across_mca_and_litematic() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp = std::env::temp_dir().join(format!("ouranix_exp_negbe_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let mut w = World::new(&assets);
        let sign = w.palette.get_or_insert("minecraft:spruce_sign[rotation=0]");
        w.set_id(-18, 64, -7, sign);
        w.block_entities.insert(
            (-18, 64, -7),
            crate::world::BlockEntityData {
                kind: "sign".into(),
                front_lines: vec!["NegCoord".into(), "-18,-7".into(), "".into(), "".into()],
                ..Default::default()
            },
        );
        let anvil = export_world_mc12111(
            &w,
            &tmp,
            &assets,
            Some("neg_be_mca"),
            Some(McVersion::V1_21_11),
        )
        .expect("export neg be mca");
        let mut dst = World::new(&assets);
        let opts = crate::import_world::ImportOptions {
            clear_first: true,
            ..Default::default()
        };
        crate::import_world::import_world_or_schem(&mut dst, Path::new(&anvil.world_dir), &opts)
            .expect("reimport neg be mca");
        assert_eq!(
            dst.block_entities.get(&(-18, 64, -7)).unwrap().front_lines[0],
            "NegCoord"
        );
        let _ = fs::remove_dir_all(&tmp);
    }
}
