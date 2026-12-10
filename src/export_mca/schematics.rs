use super::entities::*;
use super::*;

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

pub(super) fn sanitize_export_name(world: &World, name_override: Option<&str>) -> String {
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

pub(super) fn resolve_export_bounds(
    world: &World,
    bounds_opt: Option<[i32; 6]>,
) -> Result<[i32; 6], String> {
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

pub use ouranix_io::codecs::{encode_varints, pack_litematica_block_states};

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

pub(super) fn legacy_color_meta(prefix: &str) -> Option<u8> {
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

pub(super) fn modern_block_to_legacy(full_spec: &str) -> (u8, u8) {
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
