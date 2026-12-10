use super::*;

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
