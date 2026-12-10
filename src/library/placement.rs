use super::*;

impl AssetLibrary {
    /// Paste a persistent library asset into `world` at one or more `targets: [(x, y, z, rotate_y_deg)]`,
    /// with full blockstate rotate+mirror, Block Entities, Display Entities, Palette Remap, Anchor ground-snap,
    /// automatic hillside foundation columns, cross-MC-version adaptation, and ONE atomic Undo/Redo transaction!
    pub fn paste_asset_into_world(
        &self,
        world: &mut World,
        id_or_name: &str,
        targets: &[(i32, i32, i32, i32)],
        opts: &PasteAssetOptions,
        loaded_mod_namespaces: Option<&HashSet<String>>,
        connected_socket_name: Option<&str>,
    ) -> Result<(PasteAssetReport, HashSet<(i32, i32)>), String> {
        let meta = self
            .get(id_or_name)
            .cloned()
            .ok_or_else(|| format!("Library asset '{}' not found", id_or_name))?;
        if targets.is_empty() {
            return Err("No target placement coordinates specified".to_string());
        }
        let staging = self.load_asset_staging(&meta)?;
        let [sw, sh, sd] = meta.size;

        // Collect all non-air voxels, block entities, and display entities from staging
        let mut voxels: Vec<(i32, i32, i32, String)> = Vec::with_capacity(meta.block_count.max(16));
        for (&(cx, cz), col) in &staging.chunks {
            let bx0 = cx * 16;
            let bz0 = cz * 16;
            for (&sy, sec) in &col.sections {
                if sec.non_air == 0 {
                    continue;
                }
                let by0 = sy * 16;
                for ly in 0..16 {
                    for lz in 0..16 {
                        for lx in 0..16 {
                            let id = sec.get(lx, ly, lz);
                            if id == 0 && opts.skip_air {
                                continue;
                            }
                            let spec = staging.palette.vis(id).full_spec.clone();
                            voxels.push((bx0 + lx as i32, by0 + ly as i32, bz0 + lz as i32, spec));
                        }
                    }
                }
            }
        }

        let mut missing_mods: Vec<String> = Vec::new();
        if let Some(avail_ns) = loaded_mod_namespaces {
            for req in &meta.required_mods {
                if !avail_ns.contains(req) {
                    missing_mods.push(req.clone());
                }
            }
        }

        let total_est = voxels.len().saturating_mul(targets.len());
        world.begin_tx(&format!("asset_paste({})", meta.id), total_est > 60_000);

        let foundation_id = opts
            .foundation_block
            .as_deref()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(|s| world.palette.get_or_insert(s));

        let mut blocks_placed = 0usize;
        let mut be_placed = 0usize;
        let mut de_placed = 0usize;
        let mut foundations_placed = 0usize;
        let mut bmin = [i32::MAX; 3];
        let mut bmax = [i32::MIN; 3];
        let mut last_sockets_world: Vec<WorldSocketInfo> = Vec::new();

        // Cache transformed+remapped+version-adapted block IDs per (turns, raw_spec)
        let mut spec_caches: [HashMap<String, u16>; 4] = [
            HashMap::new(),
            HashMap::new(),
            HashMap::new(),
            HashMap::new(),
        ];

        let ts = now_unix();
        for (inst_i, &(tx, ty_in, tz, rot_deg)) in targets.iter().enumerate() {
            let turns = (rot_deg / 90).rem_euclid(4);
            let (anc_tx, anc_tz) = if opts.use_anchor {
                transform_local_xz(
                    meta.anchor[0],
                    meta.anchor[2],
                    sw,
                    sd,
                    turns,
                    opts.mirror_x,
                    opts.mirror_z,
                )
            } else {
                (0, 0)
            };
            let anc_y = if opts.use_anchor { meta.anchor[1] } else { 0 };
            let ground_y = if opts.auto_ground {
                let sy = world.surface_y(tx, tz, None);
                if sy > world.min_y_limit {
                    sy + 1
                } else {
                    ty_in
                }
            } else {
                ty_in
            };
            let ox = tx - anc_tx;
            let oy = ground_y - anc_y;
            let oz = tz - anc_tz;

            // Ensure Y bounds
            let top_y = oy + sh - 1;
            if top_y > world.max_y_limit {
                let span = (((top_y + 16) - world.min_y_limit + 15) / 16) * 16;
                world.max_y_limit = world.min_y_limit + span - 1;
            }
            if oy < world.min_y_limit {
                world.min_y_limit = oy.div_euclid(16) * 16;
            }

            // Track lowest local Y per world (wx, wz) for optional hillside foundation columns
            let mut lowest_cols: HashMap<(i32, i32), i32> = HashMap::new();
            let cache = &mut spec_caches[turns as usize];

            for (lx, ly, lz, raw_spec) in &voxels {
                let bid = if let Some(&cached) = cache.get(raw_spec) {
                    cached
                } else {
                    let remapped = apply_palette_remap(raw_spec, &opts.palette_remap);
                    let transformed =
                        transform_block_spec(&remapped, turns, opts.mirror_x, opts.mirror_z);
                    let nid = world.palette.get_or_insert(&transformed);
                    cache.insert(raw_spec.clone(), nid);
                    nid
                };
                if opts.skip_air && bid == 0 {
                    continue;
                }
                let (fx, fz) =
                    transform_local_xz(*lx, *lz, sw, sd, turns, opts.mirror_x, opts.mirror_z);
                let wx = ox + fx;
                let wy = oy + *ly;
                let wz = oz + fz;
                world.set_id(wx, wy, wz, bid);
                blocks_placed += 1;
                bmin[0] = bmin[0].min(wx);
                bmin[1] = bmin[1].min(wy);
                bmin[2] = bmin[2].min(wz);
                bmax[0] = bmax[0].max(wx);
                bmax[1] = bmax[1].max(wy);
                bmax[2] = bmax[2].max(wz);

                if foundation_id.is_some() {
                    lowest_cols
                        .entry((wx, wz))
                        .and_modify(|cur| *cur = (*cur).min(wy))
                        .or_insert(wy);
                }
            }

            // Build automatic slope foundations beneath lowest footprint blocks if requested
            if let Some(fid) = foundation_id {
                let max_drop = opts.foundation_max_drop.clamp(1, 64);
                let water_id = world.palette.get_or_insert("water");
                for ((wx, wz), min_wy) in lowest_cols {
                    let y_stop = (min_wy - max_drop).max(world.min_y_limit);
                    for py in (y_stop..min_wy).rev() {
                        let cur = world.get_id(wx, py, wz);
                        if cur != 0 && cur != water_id {
                            break;
                        }
                        world.set_id(wx, py, wz, fid);
                        foundations_placed += 1;
                    }
                }
            }

            // Paste Block Entities (signs, banners, chests, barrels, bookshelves) at exact transformed coords
            for (&(bx, by, bz), be) in &staging.block_entities {
                let (fx, fz) =
                    transform_local_xz(bx, bz, sw, sd, turns, opts.mirror_x, opts.mirror_z);
                world.set_block_entity(ox + fx, oy + by, oz + fz, be.clone());
                be_placed += 1;
            }

            // Paste Display Entities with rotated/mirrored world coordinates, yaw & remapped block_spec!
            for (di, de) in staging.display_entities.iter().enumerate() {
                let mut mx = if opts.mirror_x {
                    sw as f64 - de.pos[0]
                } else {
                    de.pos[0]
                };
                let mut mz = if opts.mirror_z {
                    sd as f64 - de.pos[2]
                } else {
                    de.pos[2]
                };
                let (fx, fz) = match turns {
                    1 => (sd as f64 - mz, mx),
                    2 => (sw as f64 - mx, sd as f64 - mz),
                    3 => (mz, sw as f64 - mx),
                    _ => (mx, mz),
                };
                let _ = (&mut mx, &mut mz);
                let mut new_de = de.clone();
                new_de.id = format!("lib-{}-{}-{}-{}", meta.id, ts, inst_i, di);
                new_de.pos = [ox as f64 + fx, oy as f64 + de.pos[1], oz as f64 + fz];
                let mut yaw = new_de.yaw;
                if opts.mirror_x {
                    yaw = -yaw;
                }
                if opts.mirror_z {
                    yaw = 180.0 - yaw;
                }
                new_de.yaw = (yaw - (turns as f32) * 90.0).rem_euclid(360.0);
                if new_de.kind == "block_display" && !new_de.block_spec.is_empty() {
                    let remapped = apply_palette_remap(&new_de.block_spec, &opts.palette_remap);
                    let transformed =
                        transform_block_spec(&remapped, turns, opts.mirror_x, opts.mirror_z);
                    let (norm, _) = world.palette.normalize_spec(&transformed);
                    let _ = world.palette.get_or_insert(&norm);
                    new_de.block_spec = norm;
                }
                world.push_display_entity(new_de);
                de_placed += 1;
            }

            // Compute transformed world socket coordinates for the last placed instance
            last_sockets_world = meta
                .sockets
                .iter()
                .map(|s| {
                    let (fx, fz) = transform_local_xz(
                        s.pos[0],
                        s.pos[2],
                        sw,
                        sd,
                        turns,
                        opts.mirror_x,
                        opts.mirror_z,
                    );
                    let wpos = [ox + fx, oy + s.pos[1], oz + fz];
                    let wdir = transform_dir(&s.dir, turns, opts.mirror_x, opts.mirror_z);
                    let step = dir_to_step(&wdir);
                    WorldSocketInfo {
                        name: s.name.clone(),
                        kind: s.kind.clone(),
                        pos: wpos,
                        dir: wdir,
                        next_attach_pos: [wpos[0] + step[0], wpos[1] + step[1], wpos[2] + step[2]],
                        connected: connected_socket_name.is_some_and(|cn| cn == s.name),
                    }
                })
                .collect();
        }

        let dirty = world.commit_tx();
        let bounds = if bmin[0] <= bmax[0] {
            Some([bmin[0], bmin[1], bmin[2], bmax[0], bmax[1], bmax[2]])
        } else {
            None
        };
        Ok((
            PasteAssetReport {
                asset_id: meta.id,
                asset_name: meta.name,
                instances: targets.len(),
                blocks_placed,
                block_entities_placed: be_placed,
                display_entities_placed: de_placed,
                foundations_placed,
                missing_mods,
                bounds,
                sockets_world: last_sockets_world,
            },
            dirty,
        ))
    }
}

pub struct SnapSocketTarget<'a> {
    pub pos: [i32; 3],
    pub dir_raw: &'a str,
    pub socket_name: Option<&'a str>,
    pub socket_kind: Option<&'a str>,
}

pub struct ScatterAssetsOpts<'a> {
    pub region: [i32; 4], // [x0, z0, x1, z1]
    pub min_spacing: i32,
    pub max_count: usize,
    pub random_rotate: bool,
    pub random_mirror: bool,
    pub max_slope: i32,
    pub exclude_water: bool,
    pub allowed_biomes: &'a [String],
    pub base_opts: &'a PasteAssetOptions,
    pub seed: u64,
}

impl AssetLibrary {
    /// Modular Socket Snapping: automatically rotates & positions `asset_id` so its chosen socket
    /// mates flush face-to-face against `(target_pos, target_dir)`!
    pub fn snap_asset_to_socket(
        &self,
        world: &mut World,
        id_or_name: &str,
        target: SnapSocketTarget<'_>,
        mut opts: PasteAssetOptions,
        loaded_mod_namespaces: Option<&HashSet<String>>,
    ) -> Result<(PasteAssetReport, HashSet<(i32, i32)>), String> {
        let SnapSocketTarget {
            pos: target_pos,
            dir_raw: target_dir_raw,
            socket_name,
            socket_kind,
        } = target;
        let meta = self
            .get(id_or_name)
            .cloned()
            .ok_or_else(|| format!("Library asset '{}' not found", id_or_name))?;
        if meta.sockets.is_empty() {
            return Err(format!("Asset '{}' defines no modular sockets", meta.id));
        }
        let target_dir = normalize_dir(target_dir_raw);
        let want_dir = opposite_dir(&target_dir);

        // Pick socket: explicit name > matching kind > first compatible horizontal/vertical socket
        let chosen = if let Some(sn) = socket_name.filter(|s| !s.trim().is_empty()) {
            meta.sockets
                .iter()
                .find(|s| s.name.eq_ignore_ascii_case(sn.trim()))
                .ok_or_else(|| format!("Socket '{}' not found on asset '{}'", sn, meta.id))?
        } else if let Some(sk) = socket_kind.filter(|s| !s.trim().is_empty()) {
            meta.sockets
                .iter()
                .find(|s| s.kind.eq_ignore_ascii_case(sk.trim()))
                .or_else(|| meta.sockets.first())
                .ok_or_else(|| format!("Asset '{}' has no sockets", meta.id))?
        } else {
            meta.sockets
                .iter()
                .find(|s| dir_cw_index(&s.dir).is_some() == dir_cw_index(want_dir).is_some())
                .or_else(|| meta.sockets.first())
                .ok_or_else(|| format!("Asset '{}' has no sockets", meta.id))?
        };

        let turns_cw = if let (Some(src_i), Some(dst_i)) =
            (dir_cw_index(&chosen.dir), dir_cw_index(want_dir))
        {
            (dst_i - src_i).rem_euclid(4)
        } else {
            (opts.rotate_y / 90).rem_euclid(4)
        };
        let rot_deg = turns_cw * 90;
        let [sw, _sh, sd] = meta.size;
        let (sx, sz) =
            transform_local_xz(chosen.pos[0], chosen.pos[2], sw, sd, turns_cw, false, false);
        let step = dir_to_step(&target_dir);
        let attach_x = target_pos[0] + step[0];
        let attach_y = target_pos[1] + step[1];
        let attach_z = target_pos[2] + step[2];

        let ox = attach_x - sx;
        let oy = attach_y - chosen.pos[1];
        let oz = attach_z - sz;

        opts.rotate_y = rot_deg;
        opts.mirror_x = false;
        opts.mirror_z = false;
        opts.use_anchor = false;
        opts.auto_ground = false;

        self.paste_asset_into_world(
            world,
            &meta.id,
            &[(ox, oy, oz, rot_deg)],
            &opts,
            loaded_mod_namespaces,
            Some(&chosen.name),
        )
    }

    /// Multi-variant Poisson-disk natural scattering across a terrain region in ONE atomic Undo/Redo transaction!
    pub fn scatter_assets_in_world(
        &self,
        world: &mut World,
        asset_ids: &[String],
        opts: &ScatterAssetsOpts<'_>,
        loaded_mod_namespaces: Option<&HashSet<String>>,
    ) -> Result<(Value, HashSet<(i32, i32)>), String> {
        let ScatterAssetsOpts {
            region,
            min_spacing,
            max_count,
            random_rotate,
            random_mirror,
            max_slope,
            exclude_water,
            allowed_biomes,
            base_opts,
            seed,
        } = *opts;
        let mut metas: Vec<AssetMeta> = Vec::new();
        for id in asset_ids {
            if let Some(m) = self.get(id) {
                metas.push(m.clone());
            }
        }
        if metas.is_empty() {
            return Err("No valid library assets provided for scatter".to_string());
        }
        let xa = region[0].min(region[2]);
        let xb = region[0].max(region[2]);
        let za = region[1].min(region[3]);
        let zb = region[1].max(region[3]);
        let span_x = (xb - xa + 1).max(1) as u64;
        let span_z = (zb - za + 1).max(1) as u64;
        let spacing = min_spacing.max(2) as i64;
        let spacing2 = spacing * spacing;
        let target_n = max_count.clamp(1, 500);
        let water_id = world.palette.get_or_insert("water");

        // Deterministic splitmix64 PRNG
        let mut rng_state = seed ^ 0x9E37_79B9_7F4A_7C15;
        let mut next_u64 = || -> u64 {
            rng_state = rng_state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = rng_state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        };

        let biome_filter: Vec<String> = allowed_biomes
            .iter()
            .map(|b| {
                let s = b.trim().to_lowercase();
                if s.contains(':') {
                    s
                } else {
                    format!("minecraft:{}", s)
                }
            })
            .collect();

        // Poisson-disk candidate selection
        let mut accepted: Vec<(i32, i32, i32, usize, i32, bool)> = Vec::new();
        let max_attempts = (target_n * 24).clamp(200, 12_000);
        for _ in 0..max_attempts {
            if accepted.len() >= target_n {
                break;
            }
            let px = xa + (next_u64() % span_x) as i32;
            let pz = za + (next_u64() % span_z) as i32;
            if accepted.iter().any(|&(ax, _, az, _, _, _)| {
                let dx = (px - ax) as i64;
                let dz = (pz - az) as i64;
                dx * dx + dz * dz < spacing2
            }) {
                continue;
            }
            let sy = world.surface_y(px, pz, None);
            let top_id = world.get_id(px, sy, pz);
            if top_id == 0 {
                continue;
            }
            if exclude_water && top_id == water_id {
                continue;
            }
            if !biome_filter.is_empty() {
                let cx = px.div_euclid(16);
                let cz = pz.div_euclid(16);
                let bname = world
                    .chunks
                    .get(&(cx, cz))
                    .map(|c| {
                        world.biome_name(c.get_biome_local(
                            px.rem_euclid(16) as usize,
                            pz.rem_euclid(16) as usize,
                        ))
                    })
                    .unwrap_or("minecraft:plains");
                if !biome_filter.iter().any(|b| b == bname) {
                    continue;
                }
            }
            // Check local slope across +/-2 blocks
            let mut smin = sy;
            let mut smax = sy;
            for &(dx, dz) in &[(-2, 0), (2, 0), (0, -2), (0, 2)] {
                let ny = world.surface_y(px + dx, pz + dz, None);
                if world.get_id(px + dx, ny, pz + dz) != 0 {
                    smin = smin.min(ny);
                    smax = smax.max(ny);
                }
            }
            if smax - smin > max_slope.max(0) {
                continue;
            }
            let var_idx = (next_u64() as usize) % metas.len();
            let rot = if random_rotate {
                ((next_u64() % 4) as i32) * 90
            } else {
                0
            };
            let mir = random_mirror && (next_u64() & 1 == 1);
            accepted.push((px, sy + 1, pz, var_idx, rot, mir));
        }

        if accepted.is_empty() {
            return Ok((
                json!({
                    "ok": true,
                    "placed_instances": 0,
                    "blocks_placed": 0,
                    "message": "No terrain positions satisfied spacing/slope/biome constraints"
                }),
                HashSet::new(),
            ));
        }

        // Pre-load each variant once
        let mut staged_list: Vec<World> = Vec::with_capacity(metas.len());
        for m in &metas {
            staged_list.push(self.load_asset_staging(m)?);
        }

        // Single atomic transaction for all scattered instances!
        world.begin_tx(&format!("asset_scatter({}x)", accepted.len()), true);
        let foundation_id = base_opts
            .foundation_block
            .as_deref()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(|s| world.palette.get_or_insert(s));
        let mut total_blocks = 0usize;
        let mut total_be = 0usize;
        let mut total_de = 0usize;
        let mut per_asset_counts: BTreeMap<String, usize> = BTreeMap::new();
        let ts = now_unix();

        for (idx, &(px, py, pz, vi, rot_deg, mir_x)) in accepted.iter().enumerate() {
            let meta = &metas[vi];
            let staging = &staged_list[vi];
            let [sw, sh, sd] = meta.size;
            let turns = (rot_deg / 90).rem_euclid(4);
            let (anc_tx, anc_tz) =
                transform_local_xz(meta.anchor[0], meta.anchor[2], sw, sd, turns, mir_x, false);
            let ox = px - anc_tx;
            let oy = py - meta.anchor[1];
            let oz = pz - anc_tz;
            let top_y = oy + sh - 1;
            if top_y > world.max_y_limit {
                let span = (((top_y + 16) - world.min_y_limit + 15) / 16) * 16;
                world.max_y_limit = world.min_y_limit + span - 1;
            }
            let mut local_cache: HashMap<u16, u16> = HashMap::new();
            let mut lowest_cols: HashMap<(i32, i32), i32> = HashMap::new();

            for (&(cx, cz), col) in &staging.chunks {
                let bx0 = cx * 16;
                let bz0 = cz * 16;
                for (&sy, sec) in &col.sections {
                    if sec.non_air == 0 {
                        continue;
                    }
                    let by0 = sy * 16;
                    for ly in 0..16 {
                        for lz in 0..16 {
                            for lx in 0..16 {
                                let sid = sec.get(lx, ly, lz);
                                if sid == 0 {
                                    continue;
                                }
                                let bid = *local_cache.entry(sid).or_insert_with(|| {
                                    let raw_spec = &staging.palette.vis(sid).full_spec;
                                    let remapped =
                                        apply_palette_remap(raw_spec, &base_opts.palette_remap);
                                    let transformed =
                                        transform_block_spec(&remapped, turns, mir_x, false);
                                    world.palette.get_or_insert(&transformed)
                                });
                                let (fx, fz) = transform_local_xz(
                                    bx0 + lx as i32,
                                    bz0 + lz as i32,
                                    sw,
                                    sd,
                                    turns,
                                    mir_x,
                                    false,
                                );
                                let wx = ox + fx;
                                let wy = oy + by0 + ly as i32;
                                let wz = oz + fz;
                                world.set_id(wx, wy, wz, bid);
                                total_blocks += 1;
                                if foundation_id.is_some() {
                                    lowest_cols
                                        .entry((wx, wz))
                                        .and_modify(|cur| *cur = (*cur).min(wy))
                                        .or_insert(wy);
                                }
                            }
                        }
                    }
                }
            }
            if let Some(fid) = foundation_id {
                let max_drop = base_opts.foundation_max_drop.clamp(1, 64);
                for ((wx, wz), min_wy) in lowest_cols {
                    let y_stop = (min_wy - max_drop).max(world.min_y_limit);
                    for py_f in (y_stop..min_wy).rev() {
                        let cur = world.get_id(wx, py_f, wz);
                        if cur != 0 && cur != water_id {
                            break;
                        }
                        world.set_id(wx, py_f, wz, fid);
                    }
                }
            }
            for (&(bx, by, bz), be) in &staging.block_entities {
                let (fx, fz) = transform_local_xz(bx, bz, sw, sd, turns, mir_x, false);
                world.set_block_entity(ox + fx, oy + by, oz + fz, be.clone());
                total_be += 1;
            }
            for (di, de) in staging.display_entities.iter().enumerate() {
                let mx = if mir_x {
                    sw as f64 - de.pos[0]
                } else {
                    de.pos[0]
                };
                let mz = de.pos[2];
                let (fx, fz) = match turns {
                    1 => (sd as f64 - mz, mx),
                    2 => (sw as f64 - mx, sd as f64 - mz),
                    3 => (mz, sw as f64 - mx),
                    _ => (mx, mz),
                };
                let mut new_de = de.clone();
                new_de.id = format!("scat-{}-{}-{}-{}", meta.id, ts, idx, di);
                new_de.pos = [ox as f64 + fx, oy as f64 + de.pos[1], oz as f64 + fz];
                let yaw = if mir_x { -new_de.yaw } else { new_de.yaw };
                new_de.yaw = (yaw - (turns as f32) * 90.0).rem_euclid(360.0);
                if new_de.kind == "block_display" && !new_de.block_spec.is_empty() {
                    let remapped =
                        apply_palette_remap(&new_de.block_spec, &base_opts.palette_remap);
                    let transformed = transform_block_spec(&remapped, turns, mir_x, false);
                    let (norm, _) = world.palette.normalize_spec(&transformed);
                    let _ = world.palette.get_or_insert(&norm);
                    new_de.block_spec = norm;
                }
                world.push_display_entity(new_de);
                total_de += 1;
            }
            *per_asset_counts.entry(meta.id.clone()).or_insert(0) += 1;
        }

        let dirty = world.commit_tx();
        let mut missing_mods: BTreeSet<String> = BTreeSet::new();
        if let Some(avail) = loaded_mod_namespaces {
            for m in &metas {
                for req in &m.required_mods {
                    if !avail.contains(req) {
                        missing_mods.insert(req.clone());
                    }
                }
            }
        }
        Ok((
            json!({
                "ok": true,
                "placed_instances": accepted.len(),
                "blocks_placed": total_blocks,
                "block_entities_placed": total_be,
                "display_entities_placed": total_de,
                "per_asset": per_asset_counts,
                "missing_mods": missing_mods.into_iter().collect::<Vec<_>>(),
                "dirty_chunks": dirty.len(),
            }),
            dirty,
        ))
    }
}
