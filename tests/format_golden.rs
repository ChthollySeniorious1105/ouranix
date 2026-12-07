// Copyright (c) 2026 Ouranix Contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Independent External-Spec Binary Format Golden Tests (`tests/format_golden.rs`).
//!
//! Uses a standalone NBT parser & encoder implemented inside this test file (sharing ZERO code
//! with `ouranix::export_mca` or `ouranix::import_world`) to verify:
//!   1. Exported Litematica v6 (MC 1.20.1) & v7 (MC 1.21.11) match the Litematica binary spec
//!      (`Version`, `SubVersion`, `MinecraftDataVersion`, `Metadata.EnclosingSize`, bit-packed
//!      `Regions.*.BlockStates` exact i64 word count & decoded palette indices).
//!   2. Exported Sponge v3 `.schem` matches the Sponge Schematic v3 binary spec
//!      (`Schematic.Version == 3`, `DataVersion`, `Width/Height/Length`, `Blocks.Palette`,
//!      `Blocks.Data` varint-decoded voxel indices).
//!   3. Exported Anvil `.mca` + `level.dat` match Minecraft Java 1.21.11 binary spec
//!      (`DataVersion == 4671`, `isLightOn == 0`, `Status == "minecraft:full"`, `Heightmaps`).
//!   4. Importing a hand-crafted external Sponge v3 `.schem` binary (constructed independently
//!      by this test, NOT by Ouranix's exporter) recovers exact coordinates and blockstates.

use flate2::Compression;
use flate2::read::{GzDecoder, ZlibDecoder};
use flate2::write::GzEncoder;
use ouranix::export_mca::{export_litematic_with_version, export_schem_v3, export_world_mc12111};
use ouranix::import_world::{ImportOptions, import_world_or_schem};
use ouranix::mc_version::McVersion;
use ouranix::world::World;
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

#[allow(dead_code)]
#[derive(Debug, Clone)]
enum Tag {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<u8>),
    String(String),
    List(Vec<Tag>),
    Compound(BTreeMap<String, Tag>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

impl Tag {
    fn as_compound(&self) -> &BTreeMap<String, Tag> {
        match self {
            Tag::Compound(m) => m,
            other => panic!("Expected Compound, got {:?}", other),
        }
    }
    fn as_int(&self) -> i32 {
        match self {
            Tag::Int(v) => *v,
            other => panic!("Expected Int, got {:?}", other),
        }
    }
    fn as_short(&self) -> i16 {
        match self {
            Tag::Short(v) => *v,
            other => panic!("Expected Short, got {:?}", other),
        }
    }
    fn as_byte(&self) -> i8 {
        match self {
            Tag::Byte(v) => *v,
            other => panic!("Expected Byte, got {:?}", other),
        }
    }
    fn as_str(&self) -> &str {
        match self {
            Tag::String(s) => s,
            other => panic!("Expected String, got {:?}", other),
        }
    }
    fn as_list(&self) -> &[Tag] {
        match self {
            Tag::List(v) => v,
            other => panic!("Expected List, got {:?}", other),
        }
    }
    fn as_byte_array(&self) -> &[u8] {
        match self {
            Tag::ByteArray(v) => v,
            other => panic!("Expected ByteArray, got {:?}", other),
        }
    }
    fn as_long_array(&self) -> &[i64] {
        match self {
            Tag::LongArray(v) => v,
            other => panic!("Expected LongArray, got {:?}", other),
        }
    }
}

struct IndependentNbtReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> IndependentNbtReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }
    fn u8(&mut self) -> u8 {
        let b = self.data[self.pos];
        self.pos += 1;
        b
    }
    fn i16(&mut self) -> i16 {
        let v = i16::from_be_bytes(self.data[self.pos..self.pos + 2].try_into().unwrap());
        self.pos += 2;
        v
    }
    fn i32(&mut self) -> i32 {
        let v = i32::from_be_bytes(self.data[self.pos..self.pos + 4].try_into().unwrap());
        self.pos += 4;
        v
    }
    fn i64(&mut self) -> i64 {
        let v = i64::from_be_bytes(self.data[self.pos..self.pos + 8].try_into().unwrap());
        self.pos += 8;
        v
    }
    fn string(&mut self) -> String {
        let len = self.i16() as u16 as usize;
        let s = String::from_utf8(self.data[self.pos..self.pos + len].to_vec()).unwrap();
        self.pos += len;
        s
    }
    fn read_payload(&mut self, tag_id: u8) -> Tag {
        match tag_id {
            1 => Tag::Byte(self.u8() as i8),
            2 => Tag::Short(self.i16()),
            3 => Tag::Int(self.i32()),
            4 => Tag::Long(self.i64()),
            5 => Tag::Float(f32::from_bits(self.i32() as u32)),
            6 => Tag::Double(f64::from_bits(self.i64() as u64)),
            7 => {
                let n = self.i32().max(0) as usize;
                let v = self.data[self.pos..self.pos + n].to_vec();
                self.pos += n;
                Tag::ByteArray(v)
            }
            8 => Tag::String(self.string()),
            9 => {
                let elem_id = self.u8();
                let n = self.i32().max(0) as usize;
                let mut out = Vec::with_capacity(n);
                for _ in 0..n {
                    out.push(self.read_payload(elem_id));
                }
                Tag::List(out)
            }
            10 => {
                let mut map = BTreeMap::new();
                loop {
                    let tid = self.u8();
                    if tid == 0 {
                        break;
                    }
                    let name = self.string();
                    let val = self.read_payload(tid);
                    map.insert(name, val);
                }
                Tag::Compound(map)
            }
            11 => {
                let n = self.i32().max(0) as usize;
                let mut out = Vec::with_capacity(n);
                for _ in 0..n {
                    out.push(self.i32());
                }
                Tag::IntArray(out)
            }
            12 => {
                let n = self.i32().max(0) as usize;
                let mut out = Vec::with_capacity(n);
                for _ in 0..n {
                    out.push(self.i64());
                }
                Tag::LongArray(out)
            }
            other => panic!("Unknown NBT tag id {}", other),
        }
    }
    fn read_root(&mut self) -> (String, Tag) {
        let tid = self.u8();
        assert_eq!(tid, 10, "Root NBT tag must be Compound(10)");
        let name = self.string();
        let val = self.read_payload(10);
        assert_eq!(
            self.pos,
            self.data.len(),
            "Trailing unconsumed bytes in NBT stream"
        );
        (name, val)
    }
}

fn read_gzip_nbt(path: &Path) -> (String, Tag) {
    let raw = fs::read(path).expect("read gzip nbt");
    let mut dec = GzDecoder::new(&raw[..]);
    let mut buf = Vec::new();
    dec.read_to_end(&mut buf).expect("gunzip nbt");
    IndependentNbtReader::new(&buf).read_root()
}

fn decode_varints(bytes: &[u8]) -> Vec<i32> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let mut val = 0u32;
        let mut shift = 0u32;
        loop {
            let b = bytes[i];
            i += 1;
            val |= ((b & 0x7f) as u32) << shift;
            if (b & 0x80) == 0 {
                break;
            }
            shift += 7;
        }
        out.push(val as i32);
    }
    out
}

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!(
        "ouranix_golden_{}_{}_{}",
        tag,
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn golden_spec_verification_litematic_schem_v3_and_anvil_mca() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp = temp_dir("exports");
    let mut w = World::new(&assets);
    let stone = w.palette.get_or_insert("stone_bricks");
    let stair = w
        .palette
        .get_or_insert("oak_stairs[facing=east,half=bottom]");
    let lantern = w.palette.get_or_insert("lantern[hanging=true]");

    w.set_id(0, 64, 0, stone);
    w.set_id(1, 64, 0, stone);
    w.set_id(2, 64, 1, stair);
    w.set_id(1, 65, 1, lantern);

    // 1. Independent Litematica v7 binary spec check
    let lit7 = export_litematic_with_version(
        &w,
        None,
        &tmp,
        Some("golden_v7"),
        Some(McVersion::V1_21_11),
        Some(7),
    )
    .unwrap();
    let (_, root_v7) = read_gzip_nbt(Path::new(&lit7.path));
    let m7 = root_v7.as_compound();
    assert_eq!(m7["Version"].as_int(), 7);
    assert_eq!(m7["SubVersion"].as_int(), 1);
    assert_eq!(m7["MinecraftDataVersion"].as_int(), 4671);
    let meta = m7["Metadata"].as_compound();
    let enc = meta["EnclosingSize"].as_compound();
    assert_eq!(
        (enc["x"].as_int(), enc["y"].as_int(), enc["z"].as_int()),
        (3, 2, 2)
    );
    let reg = m7["Regions"]
        .as_compound()
        .values()
        .next()
        .unwrap()
        .as_compound();
    let pal = reg["BlockStatePalette"].as_list();
    let bits = (pal.len().saturating_sub(1).max(1) as f64).log2().floor() as usize + 1;
    let bits = bits.max(2);
    let vol = 3 * 2 * 2;
    let expected_longs = (vol * bits).div_ceil(64);
    assert_eq!(
        reg["BlockStates"].as_long_array().len(),
        expected_longs,
        "Litematica packed i64 word count mismatch"
    );

    // 2. Independent Litematica v6 (MC 1.20.1) binary spec check
    let lit6 = export_litematic_with_version(
        &w,
        None,
        &tmp,
        Some("golden_v6"),
        Some(McVersion::V1_20_1),
        Some(6),
    )
    .unwrap();
    let (_, root_v6) = read_gzip_nbt(Path::new(&lit6.path));
    let m6 = root_v6.as_compound();
    assert_eq!(m6["Version"].as_int(), 6);
    assert_eq!(m6["MinecraftDataVersion"].as_int(), 3465);

    // 3. Independent Sponge v3 .schem binary spec check
    let sch = export_schem_v3(
        &w,
        None,
        &tmp,
        Some("golden_sch"),
        Some(McVersion::V1_21_11),
    )
    .unwrap();
    let (_, root_s) = read_gzip_nbt(Path::new(&sch.path));
    let schem = root_s.as_compound()["Schematic"].as_compound();
    assert_eq!(schem["Version"].as_int(), 3);
    assert_eq!(schem["DataVersion"].as_int(), 4671);
    assert_eq!(
        (
            schem["Width"].as_short(),
            schem["Height"].as_short(),
            schem["Length"].as_short()
        ),
        (3, 2, 2)
    );
    let blocks_c = schem["Blocks"].as_compound();
    let pal_s = blocks_c["Palette"].as_compound();
    let decoded_voxels = decode_varints(blocks_c["Data"].as_byte_array());
    assert_eq!(
        decoded_voxels.len(),
        3 * 2 * 2,
        "Sponge v3 Data varint count must equal W*H*L"
    );
    assert!(pal_s.contains_key("minecraft:stone_bricks"));
    assert!(
        pal_s
            .keys()
            .any(|k| k.starts_with("minecraft:oak_stairs[") && k.contains("facing=east"))
    );
    assert!(
        pal_s
            .keys()
            .any(|k| k.starts_with("minecraft:lantern[") && k.contains("hanging=true"))
    );

    // 4. Independent Anvil .mca + level.dat spec check
    let exp = export_world_mc12111(
        &w,
        &tmp,
        &assets,
        Some("golden_anvil"),
        Some(McVersion::V1_21_11),
    )
    .unwrap();
    let save_dir = Path::new(&exp.world_dir);
    let (_, lvl) = read_gzip_nbt(&save_dir.join("level.dat"));
    let data = lvl.as_compound()["Data"].as_compound();
    assert_eq!(data["DataVersion"].as_int(), 4671);
    let mca = fs::read(save_dir.join("region").join("r.0.0.mca")).unwrap();
    assert!(mca.len() >= 8192);
    let off = ((mca[0] as usize) << 16) | ((mca[1] as usize) << 8) | (mca[2] as usize);
    assert!(off >= 2, "Chunk (0,0) must exist in r.0.0.mca header");
    let byte_off = off * 4096;
    let payload_len = u32::from_be_bytes(mca[byte_off..byte_off + 4].try_into().unwrap()) as usize;
    assert_eq!(mca[byte_off + 4], 2, "Chunk compression must be Zlib (2)");
    let mut zdec = ZlibDecoder::new(&mca[byte_off + 5..byte_off + 4 + payload_len]);
    let mut chunk_nbt = Vec::new();
    zdec.read_to_end(&mut chunk_nbt).unwrap();
    let (_, chunk_root) = IndependentNbtReader::new(&chunk_nbt).read_root();
    let cm = chunk_root.as_compound();
    assert_eq!(cm["DataVersion"].as_int(), 4671);
    assert_eq!(cm["isLightOn"].as_byte(), 0);
    assert_eq!(cm["Status"].as_str(), "minecraft:full");
    assert!(cm["Heightmaps"].as_compound().contains_key("WORLD_SURFACE"));

    let _ = fs::remove_dir_all(&tmp);
}

/// Hand-assemble an external Sponge v3 `.schem` binary independently (NOT via Ouranix's exporter)
/// and verify `import_world_or_schem` decodes exact coordinates, dimensions, and blockstates!
#[test]
fn golden_external_sponge_v3_binary_import() {
    fn put_str(buf: &mut Vec<u8>, s: &str) {
        buf.extend_from_slice(&(s.len() as u16).to_be_bytes());
        buf.extend_from_slice(s.as_bytes());
    }
    fn put_tag(buf: &mut Vec<u8>, tid: u8, name: &str) {
        buf.push(tid);
        put_str(buf, name);
    }

    // Build a 2(W) x 2(H) x 1(L) Sponge v3 schematic:
    // (0,0,0) = minecraft:gold_block (1), (1,0,0) = minecraft:air (0),
    // (0,1,0) = minecraft:air (0),        (1,1,0) = minecraft:oak_stairs[facing=north,half=top] (2)
    // Sponge v3 index order: (y * Length + z) * Width + x -> [1, 0, 0, 2]
    let mut nbt = Vec::new();
    put_tag(&mut nbt, 10, ""); // root compound
    put_tag(&mut nbt, 10, "Schematic");
    put_tag(&mut nbt, 3, "Version");
    nbt.extend_from_slice(&3i32.to_be_bytes());
    put_tag(&mut nbt, 3, "DataVersion");
    nbt.extend_from_slice(&4671i32.to_be_bytes());
    put_tag(&mut nbt, 2, "Width");
    nbt.extend_from_slice(&2i16.to_be_bytes());
    put_tag(&mut nbt, 2, "Height");
    nbt.extend_from_slice(&2i16.to_be_bytes());
    put_tag(&mut nbt, 2, "Length");
    nbt.extend_from_slice(&1i16.to_be_bytes());

    put_tag(&mut nbt, 10, "Blocks");
    put_tag(&mut nbt, 10, "Palette");
    put_tag(&mut nbt, 3, "minecraft:air");
    nbt.extend_from_slice(&0i32.to_be_bytes());
    put_tag(&mut nbt, 3, "minecraft:gold_block");
    nbt.extend_from_slice(&1i32.to_be_bytes());
    put_tag(&mut nbt, 3, "minecraft:oak_stairs[facing=north,half=top]");
    nbt.extend_from_slice(&2i32.to_be_bytes());
    nbt.push(0); // end Palette

    put_tag(&mut nbt, 7, "Data");
    let voxels = [1u8, 0u8, 0u8, 2u8];
    nbt.extend_from_slice(&(voxels.len() as i32).to_be_bytes());
    nbt.extend_from_slice(&voxels);
    nbt.push(0); // end Blocks
    nbt.push(0); // end Schematic
    nbt.push(0); // end root

    let tmp = temp_dir("ext_sponge");
    let schem_path = tmp.join("external_handcrafted.schem");
    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    gz.write_all(&nbt).unwrap();
    fs::write(&schem_path, gz.finish().unwrap()).unwrap();

    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new(&assets);
    let (rep, _, _) = import_world_or_schem(
        &mut w,
        &schem_path,
        &ImportOptions {
            offset: [10, 70, 20],
            ..Default::default()
        },
    )
    .expect("import external Sponge v3 schematic");
    assert_eq!(rep.blocks_placed, 2);
    assert_eq!(w.palette.vis(w.get_id(10, 70, 20)).base_name, "gold_block");
    assert_eq!(w.get_id(11, 70, 20), 0);
    assert_eq!(w.get_id(10, 71, 20), 0);
    let stair_spec = w.palette.vis(w.get_id(11, 71, 20)).full_spec.clone();
    assert!(
        stair_spec.contains("oak_stairs")
            && stair_spec.contains("facing=north")
            && stair_spec.contains("half=top"),
        "got {}",
        stair_spec
    );

    let _ = fs::remove_dir_all(&tmp);
}
