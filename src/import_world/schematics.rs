use super::*;

// ============================================================================
// Unified Schematic Bytes Importer (.litematic / Sponge .schem / Legacy .schematic / Vanilla .nbt)
// ============================================================================
pub(super) fn vec3_from_compound(c: &HashMap<String, NbtVal>) -> [i32; 3] {
    [
        c.get("x").and_then(|v| v.as_i32()).unwrap_or(0),
        c.get("y").and_then(|v| v.as_i32()).unwrap_or(0),
        c.get("z").and_then(|v| v.as_i32()).unwrap_or(0),
    ]
}

pub(super) fn is_air_spec(spec: &str) -> bool {
    let base = spec.split('[').next().unwrap_or(spec);
    let clean = base.strip_prefix("minecraft:").unwrap_or(base);
    matches!(clean, "air" | "cave_air" | "void_air" | "structure_void")
}

pub(super) struct PlacedTracker {
    pub(super) min_x: i32,
    pub(super) min_y: i32,
    pub(super) min_z: i32,
    pub(super) max_x: i32,
    pub(super) max_y: i32,
    pub(super) max_z: i32,
    pub(super) placed: usize,
}

impl PlacedTracker {
    pub(super) fn new() -> Self {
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
    pub(super) fn record(&mut self, x: i32, y: i32, z: i32) {
        self.min_x = self.min_x.min(x);
        self.min_y = self.min_y.min(y);
        self.min_z = self.min_z.min(z);
        self.max_x = self.max_x.max(x);
        self.max_y = self.max_y.max(y);
        self.max_z = self.max_z.max(z);
        self.placed += 1;
    }
    pub(super) fn bounds(&self) -> Option<[i32; 6]> {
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
