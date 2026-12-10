use super::entities::*;
use super::*;

pub(super) fn write_anvil_region_file(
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
pub(super) fn read_anvil_region_raw_slots(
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
pub(super) fn write_anvil_region_raw_slots(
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
pub(super) fn sniff_level_dat_version(world_dir: &Path) -> Option<McVersion> {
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

pub(super) fn encode_chunk_nbt(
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
pub(super) fn write_height_datapack(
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
pub(super) fn write_level_dat(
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

pub(super) fn zip_directory(
    src_dir: &Path,
    zip_path: &Path,
    root_folder_name: &str,
) -> std::io::Result<f64> {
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

pub(super) fn zlib_compress_nbt(raw_nbt: &[u8], cap_div: usize) -> std::io::Result<Vec<u8>> {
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
