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

mod anvil;
mod entities;
mod legacy;
mod nbt;
mod schematics;
#[cfg(test)]
mod tests;
mod transform;

pub use anvil::import_world_or_schem;
use entities::*;
use legacy::*;
use nbt::*;
pub use nbt::{decode_varints, unpack_litematica_block_states};
use schematics::*;
pub use schematics::{
    ParsedSchematicNbt, apply_parsed_schematic, import_schematic_bytes,
    parse_schematic_bytes_offlock,
};
use transform::*;
pub use transform::{transform_block_spec, transform_local_xz};
