use super::*;
use crate::world::{SECTION_LEN, Section16, World};
use flate2::Compression;
use flate2::write::ZlibEncoder;
use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::Path;

/// Explicit `.ouranix` format version constants (v1=`OUR2`, v2–v4=`OUR3`, v5=`OUR4` + Tagged TLV).
pub const OVZ_FORMAT_VERSION_V5: u16 = 5;
pub const OVZ_MAX_SUPPORTED_FORMAT_VERSION: u16 = OVZ_FORMAT_VERSION_V5;

/// Tagged TLV section identifiers for `OUR4` (`formatVersion = 5`) forward-compatible containers.
pub const OVZ_TLV_BLOCK_ENTITIES: u16 = 0x0001;
pub const OVZ_TLV_ANNOTATIONS: u16 = 0x0002;
pub const OVZ_TLV_DISPLAY_ENTITIES: u16 = 0x0003;
pub const OVZ_TLV_VERSION_META: u16 = 0x0004;
pub const OVZ_TLV_EMBEDDED_HEADS: u16 = 0x0005;
pub const OVZ_TLV_VANILLA_ENTITIES: u16 = 0x0006;
pub const OVZ_TLV_PARTS: u16 = 0x0007;
pub const OVZ_TLV_VARIANTS: u16 = 0x0008;
pub const OVZ_TLV_REFSPEC: u16 = 0x0009;

/// Inspect `.ouranix` binary header magic and return logical format family:
/// - `OUR2` -> `1`
/// - `OUR3` -> `3` (covers v2–v4 sequential JSON tails)
/// - `OUR4` -> explicit `u16` `formatVersion` stored at bytes `4..6` (`5`+)
pub fn inspect_ovz_format_version(data: &[u8]) -> Result<u16, String> {
    if data.len() < 8 {
        return Err(format!(
            "File too small ({} bytes; expected >= 8-byte OUR2/OUR3/OUR4 header)",
            data.len()
        ));
    }
    match &data[0..4] {
        b"OUR2" => Ok(1),
        b"OUR3" => Ok(3),
        b"OUR4" => {
            if data.len() < 12 {
                return Err(format!(
                    "Truncated OUR4 header ({} bytes; expected >= 12 bytes)",
                    data.len()
                ));
            }
            let fmt_ver = u16::from_le_bytes([data[4], data[5]]);
            if fmt_ver < OVZ_FORMAT_VERSION_V5 || fmt_ver > OVZ_MAX_SUPPORTED_FORMAT_VERSION {
                return Err(format!(
                    "Unsupported .ouranix OUR4 formatVersion {} (this build supports v5..=v{}; upgrade Ouranix to open newer snapshots)",
                    fmt_ver, OVZ_MAX_SUPPORTED_FORMAT_VERSION
                ));
            }
            Ok(fmt_ver)
        }
        magic => Err(format!(
            "Unsupported .ouranix snapshot magic {:?} (expected OUR2, OUR3, or OUR4)",
            String::from_utf8_lossy(magic)
        )),
    }
}

/// Fast non-destructive integrity check for an `.ouranix` / `.ouranos` binary payload (`OUR2` / `OUR3` / `OUR4` + zlib stream).
pub fn validate_ovz_bytes_integrity(data: &[u8]) -> Result<(), String> {
    let fmt_ver = inspect_ovz_format_version(data)?;
    let zlib_offset = if fmt_ver >= OVZ_FORMAT_VERSION_V5 {
        8usize
    } else {
        4usize
    };
    let raw = crate::io_guard::read_zlib_bounded(
        &data[zlib_offset..],
        crate::io_guard::MAX_DECOMPRESSED_WORLD_SNAP_BYTES,
        "ouranix_snapshot",
    )?;
    if raw.len() < 26 {
        return Err(format!(
            "Truncated decompressed snapshot payload ({} bytes)",
            raw.len()
        ));
    }
    let nlen = u16::from_le_bytes([raw[0], raw[1]]) as usize;
    if 2 + nlen + 24 > raw.len() {
        return Err("Truncated world header inside snapshot".to_string());
    }
    Ok(())
}

/// Non-destructive scan of `projects/` returning `(healthy_world_count, corrupted_entries)`.
/// Used by startup Safe Mode, `ouranix doctor`, and `ouranix diag`.
pub fn scan_corrupted_projects(projects_dir: &Path) -> (usize, Vec<CorruptedWorldEntry>) {
    let mut corrupted = Vec::new();
    let mut healthy_ids: HashSet<String> = HashSet::new();
    let Ok(rd) = fs::read_dir(projects_dir) else {
        return (0, corrupted);
    };
    let mut paths: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    paths.sort();

    for p in &paths {
        if !p.is_file() {
            continue;
        }
        let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if fname.ends_with(".tmp") || fname.ends_with(".bak") {
            continue;
        }
        if fname == ".session_state.json" {
            match fs::read_to_string(p)
                .map_err(|e| e.to_string())
                .and_then(|s| serde_json::from_str::<SessionMarker>(&s).map_err(|e| e.to_string()))
            {
                Ok(_) => {}
                Err(e) => corrupted.push(CorruptedWorldEntry {
                    world_id: ".session_state".to_string(),
                    file: fname.to_string(),
                    kind: "session_state".to_string(),
                    error: e,
                    has_backup: false,
                    recovery_hint:
                        "Ignored automatically; clean session marker is rewritten on startup."
                            .to_string(),
                }),
            }
            continue;
        }
        if fname.ends_with(".json") {
            let wid = fname
                .strip_suffix(".autosave.json")
                .or_else(|| fname.strip_suffix(".json"))
                .unwrap_or(fname)
                .to_string();
            match fs::read_to_string(p)
                .map_err(|e| e.to_string())
                .and_then(|s| {
                    serde_json::from_str::<SavedProjectMeta>(&s).map_err(|e| e.to_string())
                }) {
                Ok(meta) => {
                    healthy_ids.insert(meta.id);
                }
                Err(e) => {
                    let has_bak = projects_dir.join(format!("{}.bak", fname)).is_file()
                        || projects_dir.join(format!("{}.ouranix.bak", wid)).is_file();
                    corrupted.push(CorruptedWorldEntry {
                        world_id: wid.clone(),
                        file: fname.to_string(),
                        kind: "meta_json".to_string(),
                        error: e,
                        has_backup: has_bak,
                        recovery_hint: if has_bak {
                            format!(
                                "Skipped corrupted metadata; restore from '{}.bak' or start with `ouranix serve --safe-mode`.",
                                fname
                            )
                        } else {
                            format!(
                                "Skipped corrupted metadata '{}'; move it aside or start with `ouranix serve --safe-mode`.",
                                fname
                            )
                        },
                    });
                }
            }
            continue;
        }
        if fname.ends_with(".ouranix") || fname.ends_with(".ouranos") {
            let wid = fname
                .strip_suffix(".autosave.ouranix")
                .or_else(|| fname.strip_suffix(".autosave.ouranos"))
                .or_else(|| fname.strip_suffix(".ouranix"))
                .or_else(|| fname.strip_suffix(".ouranos"))
                .unwrap_or(fname)
                .to_string();
            match fs::read(p)
                .map_err(|e| e.to_string())
                .and_then(|b| validate_ovz_bytes_integrity(&b))
            {
                Ok(()) => {
                    healthy_ids.insert(wid);
                }
                Err(e) => {
                    let bak_p = projects_dir.join(format!("{}.bak", fname));
                    let bak_ok = bak_p.is_file()
                        && fs::read(&bak_p)
                            .ok()
                            .is_some_and(|b| validate_ovz_bytes_integrity(&b).is_ok());
                    corrupted.push(CorruptedWorldEntry {
                        world_id: wid.clone(),
                        file: fname.to_string(),
                        kind: "world_ovz".to_string(),
                        error: e,
                        has_backup: bak_ok,
                        recovery_hint: if bak_ok {
                            format!(
                                "Primary '{}' is corrupted, but valid backup '{}.bak' is available and will be used automatically on load.",
                                fname, fname
                            )
                        } else {
                            format!(
                                "Corrupted snapshot '{}' skipped safely so other worlds stay accessible; inspect backups under projects/.snapshots/{}/.",
                                fname, wid
                            )
                        },
                    });
                }
            }
        }
    }
    (healthy_ids.len(), corrupted)
}

/// Fast lossless compressed native world snapshot format ("OUR3" with multi-biomes + Zlib payload;
/// backward-compatible reader supports BOTH "OUR2" & "OUR3" snapshots!)
pub fn encode_world_ovz(world: &World) -> Result<Vec<u8>, String> {
    encode_world_ovz_with_mods(world, None)
}

fn encode_core_and_biomes(world: &World, include_biomes: bool) -> Vec<u8> {
    let mut raw = Vec::with_capacity(64 * 1024);
    let name_b = world.name.as_bytes();
    raw.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
    raw.extend_from_slice(name_b);
    raw.extend_from_slice(&world.min_y_limit.to_le_bytes());
    raw.extend_from_slice(&world.max_y_limit.to_le_bytes());
    for s in world.spawn {
        raw.extend_from_slice(&s.to_le_bytes());
    }

    // Block Palette
    raw.extend_from_slice(&(world.palette.id_to_vis.len() as u32).to_le_bytes());
    for vis in &world.palette.id_to_vis {
        let sb = vis.full_spec.as_bytes();
        raw.extend_from_slice(&(sb.len() as u16).to_le_bytes());
        raw.extend_from_slice(sb);
    }

    // Count non-empty sections
    let mut sec_count = 0u32;
    for col in world.chunks.values() {
        for sec in col.sections.values() {
            if sec.non_air > 0 {
                sec_count += 1;
            }
        }
    }
    raw.extend_from_slice(&sec_count.to_le_bytes());
    for (&(cx, cz), col) in &world.chunks {
        for (&sy, sec) in &col.sections {
            if sec.non_air == 0 {
                continue;
            }
            raw.extend_from_slice(&cx.to_le_bytes());
            raw.extend_from_slice(&cz.to_le_bytes());
            raw.extend_from_slice(&sy.to_le_bytes());
            for &id in sec.blocks.iter() {
                raw.extend_from_slice(&id.to_le_bytes());
            }
        }
    }

    if include_biomes {
        // Biome palette + per-chunk 4x4 biome grids
        raw.extend_from_slice(&(world.biome_palette.len() as u16).to_le_bytes());
        for bname in &world.biome_palette {
            let bb = bname.as_bytes();
            raw.extend_from_slice(&(bb.len() as u16).to_le_bytes());
            raw.extend_from_slice(bb);
        }
        raw.extend_from_slice(&(world.chunks.len() as u32).to_le_bytes());
        for (&(cx, cz), col) in &world.chunks {
            raw.extend_from_slice(&cx.to_le_bytes());
            raw.extend_from_slice(&cz.to_le_bytes());
            raw.extend_from_slice(&col.biomes);
        }
    }
    raw
}

fn collect_extension_payloads(
    world: &World,
    mods: Option<&crate::mods::ModRegistry>,
) -> [(u16, Vec<u8>); 9] {
    let be_list: Vec<([i32; 3], &crate::world::BlockEntityData)> = world
        .block_entities
        .iter()
        .map(|(&(x, y, z), d)| ([x, y, z], d))
        .collect();
    let be_json = serde_json::to_vec(&be_list).unwrap_or_default();

    let ann_json = serde_json::to_vec(&world.annotations).unwrap_or_default();
    let disp_json = serde_json::to_vec(&world.display_entities).unwrap_or_default();

    let ver_meta = serde_json::json!({
        "mc_version": world.mc_version.as_str(),
        "mod_loader": world.mod_loader,
    });
    let vm_json = serde_json::to_vec(&ver_meta).unwrap_or_default();

    let mut head_ids: std::collections::BTreeSet<String> =
        world.embedded_custom_heads.keys().cloned().collect();
    for vis in &world.palette.id_to_vis {
        if let Some(after) = vis.full_spec.split("ouranix_head=").nth(1) {
            let hid = after.split([',', ']']).next().unwrap_or("").trim();
            if !hid.is_empty() {
                head_ids.insert(hid.to_string());
            }
        }
    }
    for be in world.block_entities.values() {
        if let Some(ref sk) = be.skull
            && !sk.head_id.trim().is_empty()
        {
            head_ids.insert(crate::custom_heads::sanitize_head_id(&sk.head_id));
        }
    }
    let mut embedded_defs: Vec<&crate::custom_heads::CustomHeadDef> = Vec::new();
    for hid in &head_ids {
        if let Some(def) = mods
            .and_then(|m| m.custom_heads.get(hid))
            .map(|rh| &rh.def)
            .or_else(|| world.embedded_custom_heads.get(hid))
        {
            embedded_defs.push(def);
        }
    }
    let heads_json = if embedded_defs.is_empty() {
        Vec::new()
    } else {
        serde_json::to_vec(&embedded_defs).unwrap_or_default()
    };

    let ve_json = if world.vanilla_entities.is_empty() {
        Vec::new()
    } else {
        serde_json::to_vec(&world.vanilla_entities).unwrap_or_default()
    };

    let compact_parts: Vec<crate::world::WorldPartRecord> = world
        .parts
        .values()
        .map(|p| crate::world::WorldPartRecord {
            restore_deltas: Vec::new(),
            ..p.clone()
        })
        .collect();
    let parts_json = if compact_parts.is_empty() {
        Vec::new()
    } else {
        serde_json::to_vec(&compact_parts).unwrap_or_default()
    };

    let variants_json = if world.variants.is_empty() && world.active_variant_id.is_none() {
        Vec::new()
    } else {
        serde_json::to_vec(&serde_json::json!({
            "active_variant_id": world.active_variant_id,
            "variants": world.variants,
        }))
        .unwrap_or_default()
    };

    let refspec_json = match world.refspec {
        Some(ref spec) => serde_json::to_vec(spec).unwrap_or_default(),
        None => Vec::new(),
    };

    [
        (OVZ_TLV_BLOCK_ENTITIES, be_json),
        (OVZ_TLV_ANNOTATIONS, ann_json),
        (OVZ_TLV_DISPLAY_ENTITIES, disp_json),
        (OVZ_TLV_VERSION_META, vm_json),
        (OVZ_TLV_EMBEDDED_HEADS, heads_json),
        (OVZ_TLV_VANILLA_ENTITIES, ve_json),
        (OVZ_TLV_PARTS, parts_json),
        (OVZ_TLV_VARIANTS, variants_json),
        (OVZ_TLV_REFSPEC, refspec_json),
    ]
}

pub fn encode_world_ovz_with_mods(
    world: &World,
    mods: Option<&crate::mods::ModRegistry>,
) -> Result<Vec<u8>, String> {
    let mut raw = encode_core_and_biomes(world, true);
    for (_, payload) in collect_extension_payloads(world, mods) {
        raw.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        raw.extend_from_slice(&payload);
    }

    let mut enc = ZlibEncoder::new(Vec::new(), Compression::fast());
    enc.write_all(&raw).map_err(|e| e.to_string())?;
    let comp = enc.finish().map_err(|e| e.to_string())?;
    let mut out = Vec::with_capacity(4 + comp.len());
    out.extend_from_slice(b"OUR3");
    out.extend_from_slice(&comp);
    Ok(out)
}

/// Explicit `formatVersion = 5` Tagged TLV `.ouranix` container (`OUR4` + `u16 format_version` +
/// `u16 flags` + zlib payload with `[u32 tlv_count] ([u16 tag][u32 len][bytes])*`).
/// Decoders skip unknown TLV tags cleanly for forward compatibility without sequential tail coupling.
pub fn encode_world_ovz_v5(
    world: &World,
    mods: Option<&crate::mods::ModRegistry>,
) -> Result<Vec<u8>, String> {
    encode_world_ovz_v5_with_extra_tlvs(world, mods, &[])
}

/// Same as `encode_world_ovz_v5`, allowing callers/tests to append extra custom TLV records
/// (e.g. verifying forward-compatible unknown-tag skipping).
pub fn encode_world_ovz_v5_with_extra_tlvs(
    world: &World,
    mods: Option<&crate::mods::ModRegistry>,
    extra_tlvs: &[(u16, &[u8])],
) -> Result<Vec<u8>, String> {
    let mut raw = encode_core_and_biomes(world, true);
    let core_tlvs = collect_extension_payloads(world, mods);
    let non_empty: Vec<(u16, &[u8])> = core_tlvs
        .iter()
        .filter(|(_, p)| !p.is_empty())
        .map(|(t, p)| (*t, p.as_slice()))
        .chain(extra_tlvs.iter().copied())
        .collect();
    raw.extend_from_slice(&(non_empty.len() as u32).to_le_bytes());
    for (tag, payload) in non_empty {
        raw.extend_from_slice(&tag.to_le_bytes());
        raw.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        raw.extend_from_slice(payload);
    }

    let mut enc = ZlibEncoder::new(Vec::new(), Compression::fast());
    enc.write_all(&raw).map_err(|e| e.to_string())?;
    let comp = enc.finish().map_err(|e| e.to_string())?;
    let mut out = Vec::with_capacity(8 + comp.len());
    out.extend_from_slice(b"OUR4");
    out.extend_from_slice(&OVZ_FORMAT_VERSION_V5.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved flags
    out.extend_from_slice(&comp);
    Ok(out)
}

fn apply_ovz_extension_payload(world: &mut World, tag: u16, slice: &[u8]) {
    if slice.is_empty() {
        return;
    }
    match tag {
        OVZ_TLV_BLOCK_ENTITIES => {
            if let Ok(list) =
                serde_json::from_slice::<Vec<([i32; 3], crate::world::BlockEntityData)>>(slice)
            {
                for (p, data) in list {
                    world.block_entities.insert((p[0], p[1], p[2]), data);
                }
            }
        }
        OVZ_TLV_ANNOTATIONS => {
            if let Ok(anns) = serde_json::from_slice::<Vec<crate::world::SpatialAnnotation>>(slice)
            {
                world.annotations = anns;
            }
        }
        OVZ_TLV_DISPLAY_ENTITIES => {
            if let Ok(disps) = serde_json::from_slice::<Vec<crate::world::DisplayEntity>>(slice) {
                world.display_entities = disps;
            }
        }
        OVZ_TLV_VERSION_META => {
            if let Ok(vm) = serde_json::from_slice::<serde_json::Value>(slice) {
                if let Some(vs) = vm.get("mc_version").and_then(|v| v.as_str())
                    && let Ok(parsed) = crate::mc_version::McVersion::parse(vs)
                {
                    world.mc_version = parsed;
                    world.palette.target_version = parsed;
                }
                if let Some(ld) = vm.get("mod_loader").and_then(|v| v.as_str()) {
                    world.mod_loader = crate::mc_version::normalize_mod_loader(ld);
                }
            }
        }
        OVZ_TLV_EMBEDDED_HEADS => {
            if let Ok(defs) =
                serde_json::from_slice::<Vec<crate::custom_heads::CustomHeadDef>>(slice)
            {
                for def in defs {
                    if !def.id.is_empty() && def.decode_faces().is_ok() {
                        world.embedded_custom_heads.insert(def.id.clone(), def);
                    }
                }
            }
        }
        OVZ_TLV_VANILLA_ENTITIES => {
            if let Ok(ves) = serde_json::from_slice::<Vec<crate::world::VanillaEntity>>(slice) {
                world.vanilla_entities = ves;
            }
        }
        OVZ_TLV_PARTS => {
            if let Ok(plist) = serde_json::from_slice::<Vec<crate::world::WorldPartRecord>>(slice) {
                world.parts.clear();
                for p in plist {
                    if !p.part_id.trim().is_empty() {
                        world.parts.insert(p.part_id.clone(), p);
                    }
                }
            }
        }
        OVZ_TLV_VARIANTS => {
            if let Ok(val) = serde_json::from_slice::<serde_json::Value>(slice) {
                world.active_variant_id = val
                    .get("active_variant_id")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                if let Some(arr) = val.get("variants")
                    && let Ok(list) =
                        serde_json::from_value::<Vec<crate::variants::DesignVariant>>(arr.clone())
                {
                    world.variants = list;
                }
            }
        }
        OVZ_TLV_REFSPEC => {
            if let Ok(mut spec) = serde_json::from_slice::<crate::refspec::RefSpec>(slice) {
                if spec.refspec_sha256.trim().is_empty() {
                    spec.refspec_sha256 = spec.compute_hash();
                }
                world.refspec = Some(spec);
            }
        }
        _ => {
            // Forward compatibility: silently skip unknown future TLV tags in v5+ containers.
        }
    }
}

pub fn decode_world_ovz(world: &mut World, data: &[u8]) -> Result<usize, String> {
    let fmt_ver = inspect_ovz_format_version(data)?;
    let has_biomes = fmt_ver >= 3;
    let is_v5_tlv = fmt_ver >= OVZ_FORMAT_VERSION_V5;
    let zlib_offset = if is_v5_tlv { 8usize } else { 4usize };
    let raw = crate::io_guard::read_zlib_bounded(
        &data[zlib_offset..],
        crate::io_guard::MAX_DECOMPRESSED_WORLD_SNAP_BYTES,
        "ouranix_snapshot",
    )?;

    let mut off = 0usize;
    let ru16 = |b: &[u8], o: &mut usize| -> Result<u16, String> {
        if *o + 2 > b.len() {
            return Err("EOF u16".into());
        }
        let v = u16::from_le_bytes([b[*o], b[*o + 1]]);
        *o += 2;
        Ok(v)
    };
    let ru32 = |b: &[u8], o: &mut usize| -> Result<u32, String> {
        if *o + 4 > b.len() {
            return Err("EOF u32".into());
        }
        let v = u32::from_le_bytes([b[*o], b[*o + 1], b[*o + 2], b[*o + 3]]);
        *o += 4;
        Ok(v)
    };
    let ri32 = |b: &[u8], o: &mut usize| -> Result<i32, String> { Ok(ru32(b, o)? as i32) };

    let nlen = ru16(&raw, &mut off)? as usize;
    if off + nlen > raw.len() {
        return Err("EOF name".into());
    }
    let name = String::from_utf8_lossy(&raw[off..off + nlen]).into_owned();
    off += nlen;
    let min_y = ri32(&raw, &mut off)?;
    let max_y = ri32(&raw, &mut off)?;
    let sp0 = ri32(&raw, &mut off)?;
    let sp1 = ri32(&raw, &mut off)?;
    let sp2 = ri32(&raw, &mut off)?;

    world.reset(name, min_y, max_y);
    world.spawn = [sp0, sp1, sp2];

    let pcount = ru32(&raw, &mut off)? as usize;
    let mut raw_specs: Vec<String> = Vec::with_capacity(pcount);
    for _ in 0..pcount {
        let slen = ru16(&raw, &mut off)? as usize;
        if off + slen > raw.len() {
            return Err("EOF palette".into());
        }
        let spec = std::str::from_utf8(&raw[off..off + slen]).unwrap_or("minecraft:air");
        off += slen;
        raw_specs.push(spec.to_string());
    }

    let sec_count = ru32(&raw, &mut off)? as usize;
    let sec_stride = 12usize + SECTION_LEN * 2;
    let sec_bytes = sec_count
        .checked_mul(sec_stride)
        .ok_or_else(|| "Section byte size overflow".to_string())?;
    if off.checked_add(sec_bytes).is_none_or(|end| end > raw.len()) {
        return Err("EOF section data".into());
    }

    // Pre-scan the optional version metadata (OUR3 sequential tail or OUR4 v5 TLV tag `0x0004`)
    // BEFORE normalizing the block palette so saved MC 1.20.1 / 1.21.1 worlds never suffer premature 1.21.11 normalization!
    let mut target_ver = crate::mc_version::McVersion::V1_21_11;
    let mut target_loader = "vanilla".to_string();
    if has_biomes {
        let mut p = off + sec_bytes;
        if p + 2 <= raw.len()
            && let Ok(bcount) = ru16(&raw, &mut p)
        {
            let mut ok = true;
            for _ in 0..bcount {
                match ru16(&raw, &mut p) {
                    Ok(blen) if p + (blen as usize) <= raw.len() => p += blen as usize,
                    _ => {
                        ok = false;
                        break;
                    }
                }
            }
            if ok
                && p + 4 <= raw.len()
                && let Ok(ccount) = ru32(&raw, &mut p)
            {
                let cbytes = (ccount as usize).saturating_mul(24);
                if p.checked_add(cbytes).is_some_and(|end| end <= raw.len()) {
                    p += cbytes;
                    let mut vm_slice: Option<&[u8]> = None;
                    if is_v5_tlv {
                        if p + 4 <= raw.len()
                            && let Ok(tlv_count) = ru32(&raw, &mut p)
                        {
                            for _ in 0..tlv_count {
                                let (Ok(tag), Ok(tlen)) = (ru16(&raw, &mut p), ru32(&raw, &mut p))
                                else {
                                    break;
                                };
                                let tlen = tlen as usize;
                                if p.checked_add(tlen).is_none_or(|end| end > raw.len()) {
                                    break;
                                }
                                if tag == OVZ_TLV_VERSION_META {
                                    vm_slice = Some(&raw[p..p + tlen]);
                                    break;
                                }
                                p += tlen;
                            }
                        }
                    } else {
                        // OUR3: skip 3 optional sequential JSON tails: block_entities, annotations, display_entities
                        for _ in 0..3 {
                            if p + 4 <= raw.len() {
                                if let Ok(tlen) = ru32(&raw, &mut p) {
                                    p = p.saturating_add(tlen as usize).min(raw.len());
                                } else {
                                    ok = false;
                                    break;
                                }
                            } else {
                                ok = false;
                                break;
                            }
                        }
                        if ok
                            && p + 4 <= raw.len()
                            && let Ok(vm_len) = ru32(&raw, &mut p)
                        {
                            let vlen = vm_len as usize;
                            if vlen > 0 && p + vlen <= raw.len() {
                                vm_slice = Some(&raw[p..p + vlen]);
                            }
                        }
                    }
                    if let Some(slice) = vm_slice
                        && let Ok(vm) = serde_json::from_slice::<serde_json::Value>(slice)
                    {
                        if let Some(vs) = vm.get("mc_version").and_then(|v| v.as_str())
                            && let Ok(parsed) = crate::mc_version::McVersion::parse(vs)
                        {
                            target_ver = parsed;
                        }
                        if let Some(ld) = vm.get("mod_loader").and_then(|v| v.as_str()) {
                            target_loader = crate::mc_version::normalize_mod_loader(ld);
                        }
                    }
                }
            }
        }
    }
    world.mc_version = target_ver;
    world.palette.target_version = target_ver;
    world.mod_loader = target_loader;

    let mut remap: Vec<u16> = Vec::with_capacity(raw_specs.len());
    for spec in &raw_specs {
        remap.push(world.palette.get_or_insert(spec));
    }

    let mut total_blocks = 0usize;
    for _ in 0..sec_count {
        let cx = ri32(&raw, &mut off)?;
        let cz = ri32(&raw, &mut off)?;
        let sy = ri32(&raw, &mut off)?;
        if off + SECTION_LEN * 2 > raw.len() {
            return Err("EOF section data".into());
        }
        let mut sec = Section16::new_empty();
        for i in 0..SECTION_LEN {
            let old_id = u16::from_le_bytes([raw[off], raw[off + 1]]) as usize;
            off += 2;
            let new_id = *remap.get(old_id).unwrap_or(&0);
            if new_id != 0 {
                sec.blocks[i] = new_id;
                sec.non_air += 1;
                total_blocks += 1;
            }
        }
        if sec.non_air > 0 {
            let col = world.chunks.entry((cx, cz)).or_default();
            col.non_air += sec.non_air as usize;
            col.sections.insert(sy, sec);
        }
    }

    if has_biomes && off + 2 <= raw.len() {
        let bcount = ru16(&raw, &mut off)? as usize;
        let mut b_remap: Vec<u8> = Vec::with_capacity(bcount);
        for _ in 0..bcount {
            let blen = ru16(&raw, &mut off)? as usize;
            if off + blen > raw.len() {
                break;
            }
            let bname = std::str::from_utf8(&raw[off..off + blen]).unwrap_or("minecraft:plains");
            off += blen;
            b_remap.push(world.get_or_insert_biome(bname));
        }
        if off + 4 <= raw.len() {
            let ccount = ru32(&raw, &mut off)? as usize;
            for _ in 0..ccount {
                if off + 24 > raw.len() {
                    break;
                }
                let cx = ri32(&raw, &mut off)?;
                let cz = ri32(&raw, &mut off)?;
                let mut grid = [0u8; 16];
                for i in 0..16 {
                    let old_b = raw[off + i] as usize;
                    grid[i] = *b_remap.get(old_b).unwrap_or(&0);
                }
                off += 16;
                if let Some(col) = world.chunks.get_mut(&(cx, cz)) {
                    col.biomes = grid;
                }
            }
        }
        if is_v5_tlv {
            if off + 4 <= raw.len() {
                let tlv_count = ru32(&raw, &mut off)? as usize;
                for _ in 0..tlv_count {
                    let tag = ru16(&raw, &mut off)?;
                    let tlen = ru32(&raw, &mut off)? as usize;
                    if off.checked_add(tlen).is_none_or(|end| end > raw.len()) {
                        return Err(format!(
                            "Truncated OUR4 v5 TLV payload for tag 0x{:04x}",
                            tag
                        ));
                    }
                    apply_ovz_extension_payload(world, tag, &raw[off..off + tlen]);
                    off += tlen;
                }
            }
        } else {
            let sequential_tags = [
                OVZ_TLV_BLOCK_ENTITIES,
                OVZ_TLV_ANNOTATIONS,
                OVZ_TLV_DISPLAY_ENTITIES,
                OVZ_TLV_VERSION_META,
                OVZ_TLV_EMBEDDED_HEADS,
                OVZ_TLV_VANILLA_ENTITIES,
                OVZ_TLV_PARTS,
                OVZ_TLV_VARIANTS,
                OVZ_TLV_REFSPEC,
            ];
            for tag in sequential_tags {
                if off + 4 > raw.len() {
                    break;
                }
                let tlen = ru32(&raw, &mut off)? as usize;
                if tlen > 0 && off.checked_add(tlen).is_some_and(|end| end <= raw.len()) {
                    apply_ovz_extension_payload(world, tag, &raw[off..off + tlen]);
                }
                off = off.saturating_add(tlen).min(raw.len());
            }
        }
    }
    world.revision = world.revision.wrapping_add(1);
    Ok(total_blocks)
}
