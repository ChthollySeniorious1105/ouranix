use super::*;

impl AssetLibrary {
    /// Export selected category / asset IDs (or entire library) as a portable `.zip` Asset Pack!
    pub fn export_pack_zip(
        &self,
        pack_name: &str,
        category_opt: Option<&str>,
        ids_opt: Option<&[String]>,
        out_dir: &Path,
    ) -> Result<(String, PathBuf, usize), String> {
        let mut selected: Vec<&AssetMeta> = if let Some(ids) = ids_opt {
            ids.iter().filter_map(|id| self.get(id)).collect()
        } else if let Some(cat) =
            category_opt.filter(|s| !s.trim().is_empty() && !s.eq_ignore_ascii_case("all"))
        {
            let c_low = cat.trim().trim_matches('/').to_lowercase();
            let pref = format!("{}/", c_low);
            self.index
                .values()
                .filter(|m| {
                    let eff_tp = if m.tree_path.trim().is_empty() {
                        normalize_tree_path(&m.category, "general")
                    } else {
                        m.tree_path.trim().trim_matches('/').to_lowercase()
                    };
                    m.category.to_lowercase() == c_low
                        || eff_tp == c_low
                        || eff_tp.starts_with(&pref)
                })
                .collect()
        } else {
            self.index.values().collect()
        };
        selected.sort_by(|a, b| a.id.cmp(&b.id));
        if selected.is_empty() {
            return Err("No matching assets in library to export".to_string());
        }
        fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
        let safe_pack = sanitize_asset_id(pack_name);
        let filename = format!("{}_asset_pack.zip", safe_pack);
        let zip_path = out_dir.join(&filename);
        let f =
            fs::File::create(&zip_path).map_err(|e| format!("Create pack zip failed: {}", e))?;
        let mut zw = ZipWriter::new(f);
        let opts =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

        let manifest = json!({
            "format": "ouranix_asset_pack_v1",
            "ouranix_version": env!("CARGO_PKG_VERSION"),
            "pack_name": pack_name,
            "exported_at": now_unix(),
            "asset_count": selected.len(),
            "assets": selected.iter().map(|m| &m.id).collect::<Vec<_>>(),
        });
        zw.start_file("manifest.json", opts)
            .map_err(|e| e.to_string())?;
        zw.write_all(
            serde_json::to_string_pretty(&manifest)
                .unwrap_or_default()
                .as_bytes(),
        )
        .map_err(|e| e.to_string())?;

        for m in &selected {
            let lp = self.litematic_path(&m.id);
            if let Ok(b) = fs::read(&lp) {
                zw.start_file(format!("{}.litematic", m.id), opts)
                    .map_err(|e| e.to_string())?;
                zw.write_all(&b).map_err(|e| e.to_string())?;
            }
            let mp = self.meta_path(&m.id);
            if let Ok(b) = fs::read(&mp) {
                zw.start_file(format!("{}.meta.json", m.id), opts)
                    .map_err(|e| e.to_string())?;
                zw.write_all(&b).map_err(|e| e.to_string())?;
            }
            let tp = self.thumb_path(&m.id);
            if let Ok(b) = fs::read(&tp) {
                zw.start_file(format!("{}.png", m.id), opts)
                    .map_err(|e| e.to_string())?;
                zw.write_all(&b).map_err(|e| e.to_string())?;
            }
        }
        zw.finish().map_err(|e| e.to_string())?;
        Ok((filename, zip_path, selected.len()))
    }

    /// Import an Ouranix `.zip` Asset Pack (or ANY `.zip` containing `.litematic`/`.schem`/`.schematic`/`.nbt` files!)
    pub fn import_pack_zip(
        &mut self,
        zip_bytes: &[u8],
        mods: Option<&ModRegistry>,
    ) -> Result<Vec<AssetMeta>, String> {
        let mut za = ZipArchive::new(Cursor::new(zip_bytes))
            .map_err(|e| format!("Invalid asset pack zip: {}", e))?;

        let mut meta_map: HashMap<String, AssetMeta> = HashMap::new();
        let mut thumb_map: HashMap<String, Vec<u8>> = HashMap::new();
        let mut schem_entries: Vec<(String, String, Vec<u8>)> = Vec::new(); // (id_hint, file_name, bytes)

        let mut zip_total_bytes: u64 = 0;
        for i in 0..za.len() {
            let Ok(mut f) = za.by_index(i) else { continue };
            if f.is_dir() {
                continue;
            }
            let Ok(name) = crate::io_guard::zip_entry_name(&f) else {
                continue;
            };
            let name = name.replace('\\', "/");
            if name.contains("..") {
                continue;
            }
            let fname = Path::new(&name)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            let Ok(buf) = crate::io_guard::read_zip_entry_bounded(
                &mut f,
                crate::io_guard::MAX_ZIP_ENTRY_BYTES,
                &mut zip_total_bytes,
                crate::io_guard::MAX_ZIP_TOTAL_BYTES,
            ) else {
                continue;
            };
            if let Some(id_raw) = fname.strip_suffix(".meta.json") {
                if let Ok(m) = serde_json::from_slice::<AssetMeta>(&buf) {
                    meta_map.insert(sanitize_asset_id(id_raw), m);
                }
            } else if let Some(id_raw) = fname.strip_suffix(".png") {
                thumb_map.insert(sanitize_asset_id(id_raw), buf);
            } else if let Some(ext) = Path::new(&fname).extension().and_then(|s| s.to_str()) {
                let ext_l = ext.to_lowercase();
                if matches!(ext_l.as_str(), "litematic" | "schem" | "schematic" | "nbt") {
                    let stem = Path::new(&fname)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("asset");
                    schem_entries.push((sanitize_asset_id(stem), name, buf));
                }
            }
        }

        let mut imported = Vec::new();
        for (id_hint, arc_name, raw) in schem_entries {
            if let Some(mut meta) = meta_map.remove(&id_hint) {
                let id = sanitize_asset_id(&meta.id);
                meta.id = id.clone();
                if arc_name.to_lowercase().ends_with(".litematic") {
                    write_file_atomic(&self.litematic_path(&id), &raw, false)?;
                    if let Some(png) = thumb_map.remove(&id_hint) {
                        meta.has_thumbnail =
                            write_file_atomic(&self.thumb_path(&id), &png, false).is_ok();
                    } else if let Ok(staging) = self.load_asset_staging(&meta) {
                        let png = render_asset_thumbnail(&staging);
                        meta.has_thumbnail =
                            write_file_atomic(&self.thumb_path(&id), &png, false).is_ok();
                    }
                    meta.updated_at = now_unix();
                    let m_str = serde_json::to_string_pretty(&meta).unwrap_or_default();
                    write_file_atomic(&self.meta_path(&id), m_str.as_bytes(), false)?;
                    self.index.insert(id, meta.clone());
                    imported.push(meta);
                    continue;
                }
            }
            // Fallback: raw schematic inside a plain zip -> auto-index & render thumbnail!
            let folder_cat = Path::new(&arc_name)
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
                .unwrap_or("pack")
                .to_string();
            let params = SaveAssetParams {
                id: Some(id_hint.clone()),
                name: id_hint,
                category: normalize_category(&folder_cat),
                tree_path: Some(normalize_tree_path(&folder_cat, "pack")),
                tags: vec!["pack".to_string()],
                description: format!("Imported from zip ({})", arc_name),
                anchor: None,
                facing: Some("north".to_string()),
                sockets: Vec::new(),
                trim_air: true,
            };
            if let Ok(m) = self.import_schematic_bytes_as_asset(&raw, &arc_name, params, mods) {
                imported.push(m);
            }
        }
        if imported.is_empty() {
            return Err("No valid assets found inside zip pack".to_string());
        }
        Ok(imported)
    }

    /// Install the built-in v1.1.0 6-style Morphogen starter seed assets into Level-3 `<root>/library/`
    /// with 3-level `tree_path`s, complementary `sockets`, and rendered thumbnails (eliminating empty-library cold starts!).
    pub fn install_starter_seeds(
        &mut self,
        mods: Option<&ModRegistry>,
        overwrite: bool,
    ) -> Result<Vec<AssetMeta>, String> {
        let mut installed = Vec::new();
        let assets_dir_owned = self.assets_dir.clone();
        let make_staging = |mods_opt: Option<&ModRegistry>| -> World {
            let mut w = World::new(&assets_dir_owned);
            if let Some(m) = mods_opt {
                w.palette.sync_from_mods(m);
            }
            w
        };
        let put_b = |w: &mut World, x: i32, y: i32, z: i32, spec: &str| {
            let (canon, _) = w.palette.normalize_spec(spec);
            let id = w.palette.get_or_insert(&canon);
            w.set_id(x, y, z, id);
        };

        // 1. Jiangnan Waterfront Pavilion (`buildings/jiangnan/waterfront_pavilion`)
        if overwrite || !self.index.contains_key("starter_jiangnan_pavilion") {
            let mut w = make_staging(mods);
            for z in 0..=6 {
                for x in 0..=6 {
                    let edge = x == 0 || x == 6 || z == 0 || z == 6;
                    put_b(
                        &mut w,
                        x,
                        0,
                        z,
                        if edge {
                            "mossy_stone_bricks"
                        } else {
                            "andesite"
                        },
                    );
                    if edge && !((x == 3 && (z == 0 || z == 6)) || (z == 3 && (x == 0 || x == 6))) {
                        put_b(&mut w, x, 1, z, "spruce_stairs[facing=north,half=bottom]");
                    }
                }
            }
            for &(cx, cz) in &[(0, 0), (6, 0), (0, 6), (6, 6)] {
                for y in 1..=4 {
                    put_b(&mut w, cx, y, cz, "dark_oak_log[axis=y]");
                }
            }
            for x in 1..=5 {
                put_b(&mut w, x, 4, 0, "oak_trapdoor[facing=north,open=true]");
                put_b(&mut w, x, 4, 6, "oak_trapdoor[facing=south,open=true]");
            }
            for z in 1..=5 {
                put_b(&mut w, 0, 4, z, "oak_trapdoor[facing=west,open=true]");
                put_b(&mut w, 6, 4, z, "oak_trapdoor[facing=east,open=true]");
            }
            // Layered slate-tile hipped pavilion roof with subtle upturned eaves
            for layer in 0..=3i32 {
                let lo = -1 + layer;
                let hi = 7 - layer;
                for z in lo..=hi {
                    for x in lo..=hi {
                        if x == lo || x == hi || z == lo || z == hi || layer == 3 {
                            let corner = (x == lo || x == hi) && (z == lo || z == hi);
                            put_b(
                                &mut w,
                                x,
                                5 + layer + i32::from(corner && layer == 0),
                                z,
                                if layer == 3 {
                                    "deepslate_tile_slab[type=bottom]"
                                } else {
                                    "deepslate_tiles"
                                },
                            );
                        }
                    }
                }
            }
            put_b(&mut w, 3, 9, 3, "deepslate_tile_wall");
            put_b(&mut w, 3, 4, 3, "lantern[hanging=true]");
            let params = SaveAssetParams {
                id: Some("starter_jiangnan_pavilion".into()),
                name: "江南临水四角亭".into(),
                category: "buildings".into(),
                tree_path: Some("buildings/jiangnan/waterfront_pavilion".into()),
                tags: vec![
                    "starter".into(),
                    "jiangnan".into(),
                    "chinese".into(),
                    "pavilion".into(),
                    "waterfront".into(),
                ],
                description: "Morphogen 江南粉墙黛瓦临水四角亭原型，带四向廊道接口与美人靠坐凳。"
                    .into(),
                anchor: Some([4, 0, 4]),
                facing: Some("south".into()),
                sockets: vec![
                    AssetSocket {
                        name: "north_corridor".into(),
                        pos: [4, 1, 0],
                        dir: "north".into(),
                        kind: "corridor".into(),
                    },
                    AssetSocket {
                        name: "south_corridor".into(),
                        pos: [4, 1, 8],
                        dir: "south".into(),
                        kind: "corridor".into(),
                    },
                ],
                trim_air: true,
            };
            if let Ok(m) = self.save_from_world(&w, [-1, 0, -1, 7, 9, 7], params, mods) {
                installed.push(m);
            }
        }

        // 2. Mediterranean Courtyard Loggia (`buildings/mediterranean/courtyard_loggia`)
        if overwrite || !self.index.contains_key("starter_med_loggia_bay") {
            let mut w = make_staging(mods);
            for z in 0..=4 {
                for x in 0..=6 {
                    put_b(
                        &mut w,
                        x,
                        0,
                        z,
                        if (x + z) % 2 == 0 {
                            "smooth_sandstone"
                        } else {
                            "terracotta"
                        },
                    );
                }
            }
            for &px in &[0, 6] {
                put_b(&mut w, px, 1, 0, "cut_sandstone");
                put_b(&mut w, px, 2, 0, "smooth_sandstone");
                put_b(&mut w, px, 3, 0, "smooth_sandstone");
                put_b(&mut w, px, 4, 0, "chiseled_sandstone");
            }
            put_b(
                &mut w,
                1,
                4,
                0,
                "smooth_sandstone_stairs[facing=west,half=top]",
            );
            put_b(
                &mut w,
                5,
                4,
                0,
                "smooth_sandstone_stairs[facing=east,half=top]",
            );
            for x in 0..=6 {
                put_b(&mut w, x, 5, 0, "calcite");
                for z in 0..=4 {
                    put_b(
                        &mut w,
                        x,
                        5,
                        z,
                        if z == 0 {
                            "calcite"
                        } else {
                            "spruce_slab[type=top]"
                        },
                    );
                    let ry = 6 + (z / 2);
                    put_b(&mut w, x, ry, z, "brick_stairs[facing=south,half=bottom]");
                }
                for y in 1..=5 {
                    put_b(&mut w, x, y, 4, "calcite");
                }
            }
            put_b(&mut w, 3, 2, 4, "light_blue_stained_glass_pane");
            put_b(&mut w, 3, 3, 4, "light_blue_stained_glass_pane");
            put_b(&mut w, 3, 4, 1, "lantern[hanging=true]");
            let params = SaveAssetParams {
                id: Some("starter_med_loggia_bay".into()),
                name: "地中海白灰拱廊单间".into(),
                category: "buildings".into(),
                tree_path: Some("buildings/mediterranean/courtyard_loggia".into()),
                tags: vec![
                    "starter".into(),
                    "mediterranean".into(),
                    "loggia".into(),
                    "arch".into(),
                ],
                description:
                    "地中海暖砂岩半圆拱廊模块化标准间，支持左右无缝拼接（loggia_bay 接口）。".into(),
                anchor: Some([3, 0, 2]),
                facing: Some("north".into()),
                sockets: vec![
                    AssetSocket {
                        name: "west_bay".into(),
                        pos: [0, 1, 2],
                        dir: "west".into(),
                        kind: "loggia_bay".into(),
                    },
                    AssetSocket {
                        name: "east_bay".into(),
                        pos: [6, 1, 2],
                        dir: "east".into(),
                        kind: "loggia_bay".into(),
                    },
                ],
                trim_air: true,
            };
            if let Ok(m) = self.save_from_world(&w, [0, 0, 0, 6, 8, 4], params, mods) {
                installed.push(m);
            }
        }

        // 3. Nordic Steep-Gable Snow Porch (`buildings/nordic/steep_gable_porch`)
        if overwrite || !self.index.contains_key("starter_nordic_porch") {
            let mut w = make_staging(mods);
            for z in 0..=4 {
                for x in 0..=4 {
                    put_b(&mut w, x, 0, z, "cobbled_deepslate");
                }
            }
            for &(cx, cz) in &[(0, 0), (4, 0), (0, 4), (4, 4)] {
                for y in 1..=3 {
                    put_b(&mut w, cx, y, cz, "spruce_log[axis=y]");
                }
            }
            for z in 0..=4 {
                put_b(
                    &mut w,
                    0,
                    4,
                    z,
                    "deepslate_tile_stairs[facing=east,half=bottom]",
                );
                put_b(
                    &mut w,
                    4,
                    4,
                    z,
                    "deepslate_tile_stairs[facing=west,half=bottom]",
                );
                put_b(
                    &mut w,
                    1,
                    5,
                    z,
                    "deepslate_tile_stairs[facing=east,half=bottom]",
                );
                put_b(
                    &mut w,
                    3,
                    5,
                    z,
                    "deepslate_tile_stairs[facing=west,half=bottom]",
                );
                put_b(&mut w, 2, 6, z, "deepslate_tile_slab[type=bottom]");
            }
            put_b(&mut w, 2, 7, 0, "spruce_fence");
            put_b(&mut w, 2, 3, 1, "lantern[hanging=true]");
            put_b(&mut w, 1, 1, 0, "spruce_fence");
            put_b(&mut w, 3, 1, 0, "spruce_fence");
            let params = SaveAssetParams {
                id: Some("starter_nordic_porch".into()),
                name: "北欧陡坡防雪木门廊".into(),
                category: "buildings".into(),
                tree_path: Some("buildings/nordic/steep_gable_porch".into()),
                tags: vec![
                    "starter".into(),
                    "nordic".into(),
                    "alpine".into(),
                    "porch".into(),
                ],
                description: "寒带 55° 陡坡抗雪板岩门廊，含尺度锚点入口与深木框架。".into(),
                anchor: Some([2, 0, 2]),
                facing: Some("north".into()),
                sockets: vec![AssetSocket {
                    name: "rear_facade".into(),
                    pos: [2, 1, 4],
                    dir: "south".into(),
                    kind: "facade_entry".into(),
                }],
                trim_air: true,
            };
            if let Ok(m) = self.save_from_world(&w, [0, 0, 0, 4, 7, 4], params, mods) {
                installed.push(m);
            }
        }

        // 4. Classical Baroque Arch Bay (`buildings/classical/baroque_arch_bay`)
        if overwrite || !self.index.contains_key("starter_baroque_bay") {
            let mut w = make_staging(mods);
            for x in 0..=6 {
                for z in 0..=2 {
                    put_b(&mut w, x, 0, z, "polished_tuff");
                }
            }
            for &px in &[0, 1, 5, 6] {
                for y in 1..=5 {
                    put_b(&mut w, px, y, 0, "quartz_pillar");
                }
                put_b(&mut w, px, 6, 0, "chiseled_resin_bricks");
            }
            for x in 0..=6 {
                put_b(&mut w, x, 7, 0, "smooth_sandstone");
                put_b(&mut w, x, 8, 0, "smooth_sandstone_slab[type=bottom]");
                for y in 1..=7 {
                    put_b(&mut w, x, y, 2, "smooth_sandstone");
                }
            }
            for y in 1..=4 {
                for x in 2..=4 {
                    put_b(&mut w, x, y, 2, "gray_stained_glass_pane");
                }
            }
            put_b(
                &mut w,
                2,
                5,
                1,
                "smooth_sandstone_stairs[facing=west,half=top]",
            );
            put_b(
                &mut w,
                4,
                5,
                1,
                "smooth_sandstone_stairs[facing=east,half=top]",
            );
            put_b(&mut w, 3, 5, 1, "chiseled_resin_bricks");
            let params = SaveAssetParams {
                id: Some("starter_baroque_bay".into()),
                name: "巴洛克双联柱拱券标准间".into(),
                category: "buildings".into(),
                tree_path: Some("buildings/classical/baroque_arch_bay".into()),
                tags: vec![
                    "starter".into(),
                    "baroque".into(),
                    "classical".into(),
                    "facade".into(),
                ],
                description: "3 格深景深巴洛克双联柱与鎏金拱心石标准立面单元，支持横向拼接。"
                    .into(),
                anchor: Some([3, 0, 1]),
                facing: Some("north".into()),
                sockets: vec![
                    AssetSocket {
                        name: "west_bay".into(),
                        pos: [0, 1, 1],
                        dir: "west".into(),
                        kind: "facade_bay".into(),
                    },
                    AssetSocket {
                        name: "east_bay".into(),
                        pos: [6, 1, 1],
                        dir: "east".into(),
                        kind: "facade_bay".into(),
                    },
                ],
                trim_air: true,
            };
            if let Ok(m) = self.save_from_world(&w, [0, 0, 0, 6, 8, 2], params, mods) {
                installed.push(m);
            }
        }

        // 5. Prospect-Refuge Framed Garden Gate (`landscape/pragmatic/framed_prospect_gate`)
        if overwrite || !self.index.contains_key("starter_prospect_gate") {
            let mut w = make_staging(mods);
            for x in 0..=6 {
                put_b(&mut w, x, 0, 1, "stone_bricks");
            }
            for y in 1..=3 {
                put_b(&mut w, 0, y, 1, "stone_bricks");
                put_b(&mut w, 1, y, 1, "stone_brick_wall");
                put_b(&mut w, 5, y, 1, "stone_brick_wall");
                put_b(&mut w, 6, y, 1, "stone_bricks");
            }
            for x in 0..=6 {
                put_b(&mut w, x, 4, 0, "spruce_slab[type=top]");
                put_b(&mut w, x, 4, 1, "spruce_planks");
                put_b(&mut w, x, 4, 2, "spruce_slab[type=top]");
            }
            put_b(&mut w, 3, 3, 1, "lantern[hanging=true]");
            put_b(&mut w, 0, 1, 0, "azalea_leaves[persistent=true]");
            put_b(&mut w, 0, 2, 0, "flowering_azalea_leaves[persistent=true]");
            put_b(&mut w, 6, 1, 0, "azalea_leaves[persistent=true]");
            let params = SaveAssetParams {
                id: Some("starter_prospect_gate".into()),
                name: "瞭望-庇护前景框景门".into(),
                category: "landscape".into(),
                tree_path: Some("landscape/pragmatic/framed_prospect_gate".into()),
                tags: vec![
                    "starter".into(),
                    "pragmatic".into(),
                    "prospect_refuge".into(),
                    "gate".into(),
                    "garden".into(),
                ],
                description:
                    "Morphogen 语用学前景半遮蔽框景门：顶棚庇护+两侧花篱+中央通透视线引导至地标。"
                        .into(),
                anchor: Some([3, 0, 1]),
                facing: Some("north".into()),
                sockets: vec![
                    AssetSocket {
                        name: "entry_path".into(),
                        pos: [3, 0, 0],
                        dir: "north".into(),
                        kind: "path".into(),
                    },
                    AssetSocket {
                        name: "exit_path".into(),
                        pos: [3, 0, 2],
                        dir: "south".into(),
                        kind: "path".into(),
                    },
                ],
                trim_air: true,
            };
            if let Ok(m) = self.save_from_world(&w, [0, 0, 0, 6, 4, 2], params, mods) {
                installed.push(m);
            }
        }

        // 6. Rossi Monumental Landmark Obelisk & Node Plaza (`landscape/lynch/landmark_node_plaza`)
        if overwrite || !self.index.contains_key("starter_lynch_node_landmark") {
            let mut w = make_staging(mods);
            for z in 0i32..=6 {
                for x in 0i32..=6 {
                    let ring = (x - 3).abs().max((z - 3).abs());
                    put_b(
                        &mut w,
                        x,
                        0,
                        z,
                        match ring {
                            0 | 1 => "polished_andesite",
                            2 => "smooth_sandstone",
                            _ => "stone_bricks",
                        },
                    );
                }
            }
            for z in 2..=4 {
                for x in 2..=4 {
                    put_b(&mut w, x, 1, z, "polished_tuff");
                }
            }
            for y in 2..=7 {
                put_b(
                    &mut w,
                    3,
                    y,
                    3,
                    if y <= 4 {
                        "smooth_sandstone"
                    } else {
                        "sandstone_wall"
                    },
                );
            }
            put_b(&mut w, 3, 8, 3, "gold_block");
            put_b(&mut w, 3, 9, 3, "lightning_rod");
            for &(lx, lz) in &[(0, 0), (6, 0), (0, 6), (6, 6)] {
                put_b(&mut w, lx, 1, lz, "stone_brick_wall");
                put_b(&mut w, lx, 2, lz, "lantern");
            }
            let params = SaveAssetParams {
                id: Some("starter_lynch_node_landmark".into()),
                name: "林奇节点广场与地标方尖碑".into(),
                category: "landscape".into(),
                tree_path: Some("landscape/lynch/landmark_node_plaza".into()),
                tags: vec![
                    "starter".into(),
                    "lynch".into(),
                    "landmark".into(),
                    "node".into(),
                    "plaza".into(),
                ],
                description: "Lynch 认知地图节点+标志物锚点：用于街道交汇处重建空间可读性。".into(),
                anchor: Some([3, 0, 3]),
                facing: Some("north".into()),
                sockets: vec![
                    AssetSocket {
                        name: "north_path".into(),
                        pos: [3, 0, 0],
                        dir: "north".into(),
                        kind: "path".into(),
                    },
                    AssetSocket {
                        name: "south_path".into(),
                        pos: [3, 0, 6],
                        dir: "south".into(),
                        kind: "path".into(),
                    },
                    AssetSocket {
                        name: "east_path".into(),
                        pos: [6, 0, 3],
                        dir: "east".into(),
                        kind: "path".into(),
                    },
                    AssetSocket {
                        name: "west_path".into(),
                        pos: [0, 0, 3],
                        dir: "west".into(),
                        kind: "path".into(),
                    },
                ],
                trim_air: true,
            };
            if let Ok(m) = self.save_from_world(&w, [0, 0, 0, 6, 9, 6], params, mods) {
                installed.push(m);
            }
        }

        Ok(installed)
    }

    /// v1.1.1 Level-3 One-to-Many Reference Cluster Study (`action="study_library_cluster"`).
    /// Returns a maximally diverse set of 2..=8 saved assets' ABSTRACT metadata with induced
    /// `shared_invariants` and `variation_axes`, omitting raw voxel data so the agent learns
    /// family grammar & variation freedom instead of copy-pasting whole library structures!
    pub fn study_library_cluster(
        &self,
        query: &AssetSearchQuery,
        target_count: usize,
    ) -> (Vec<String>, Value) {
        let mut q = query.clone();
        q.limit = 64;
        q.offset = 0;
        let matches = self.search(&q);
        let total = matches.len();
        if matches.is_empty() {
            return (
                Vec::new(),
                json!({
                    "mode": "study_library_cluster",
                    "paradigm": "one_to_many_invariant_induction",
                    "pool_matched": 0,
                    "cluster_size": 0,
                    "specimens": [],
                    "tip": "No saved library assets matched; run `action='seed_starter_library'` or broaden `tree_path`/`query`."
                }),
            );
        }

        let k = target_count.clamp(2, 8).min(matches.len());
        let asset_dist = |a: &AssetMeta, b: &AssetMeta| -> f32 {
            let mut s = 0.0f32;
            if a.tree_path != b.tree_path {
                s += 0.30;
            }
            let ar_a = (a.size[1].max(1) as f32) / (a.size[0].max(a.size[2]).max(1) as f32);
            let ar_b = (b.size[1].max(1) as f32) / (b.size[0].max(b.size[2]).max(1) as f32);
            s += 0.25 * ((ar_a - ar_b).abs() / (ar_a.max(ar_b) + 0.5)).min(1.0);

            let pa: HashSet<&str> = a.palette_summary.iter().map(|x| x.as_str()).collect();
            let pb: HashSet<&str> = b.palette_summary.iter().map(|x| x.as_str()).collect();
            let p_dist = if pa.is_empty() && pb.is_empty() {
                0.0
            } else {
                1.0 - (pa.intersection(&pb).count() as f32 / pa.union(&pb).count().max(1) as f32)
            };
            s += 0.25 * p_dist;

            let ta: HashSet<&str> = a.tags.iter().map(|x| x.as_str()).collect();
            let tb: HashSet<&str> = b.tags.iter().map(|x| x.as_str()).collect();
            let t_dist = if ta.is_empty() && tb.is_empty() {
                0.0
            } else {
                1.0 - (ta.intersection(&tb).count() as f32 / ta.union(&tb).count().max(1) as f32)
            };
            s += 0.20 * t_dist;
            s.clamp(0.0, 1.0)
        };

        let mut selected: Vec<AssetMeta> = Vec::with_capacity(k);
        let mut used = vec![false; matches.len()];
        selected.push(matches[0].clone());
        used[0] = true;
        while selected.len() < k {
            let mut best_i = None;
            let mut best_d = -1.0f32;
            for i in 0..matches.len() {
                if used[i] {
                    continue;
                }
                let md = selected
                    .iter()
                    .map(|s| asset_dist(s, &matches[i]))
                    .fold(1.0f32, f32::min);
                if md > best_d {
                    best_d = md;
                    best_i = Some(i);
                }
            }
            if let Some(bi) = best_i {
                used[bi] = true;
                selected.push(matches[bi].clone());
            } else {
                break;
            }
        }

        let n = selected.len() as f32;
        let mut pal_freq: HashMap<String, usize> = HashMap::new();
        let mut tag_freq: HashMap<String, usize> = HashMap::new();
        let mut sock_freq: HashMap<String, usize> = HashMap::new();
        let mut tp_set: BTreeSet<String> = BTreeSet::new();
        let (mut w_min, mut w_max) = (i32::MAX, i32::MIN);
        let (mut h_min, mut h_max) = (i32::MAX, i32::MIN);
        let (mut d_min, mut d_max) = (i32::MAX, i32::MIN);

        let mut ids = Vec::with_capacity(selected.len());
        let mut specs = Vec::with_capacity(selected.len());
        for m in &selected {
            ids.push(m.id.clone());
            tp_set.insert(m.tree_path.clone());
            for p in &m.palette_summary {
                *pal_freq.entry(p.clone()).or_insert(0) += 1;
            }
            for t in &m.tags {
                *tag_freq.entry(t.clone()).or_insert(0) += 1;
            }
            for sk in &m.sockets {
                *sock_freq
                    .entry(format!("{}:{}", sk.kind, sk.dir))
                    .or_insert(0) += 1;
            }
            w_min = w_min.min(m.size[0]);
            w_max = w_max.max(m.size[0]);
            h_min = h_min.min(m.size[1]);
            h_max = h_max.max(m.size[1]);
            d_min = d_min.min(m.size[2]);
            d_max = d_max.max(m.size[2]);

            specs.push(json!({
                "id": m.id,
                "name": m.name,
                "tree_path": m.tree_path,
                "category": m.category,
                "size": m.size,
                "block_count": m.block_count,
                "tags": m.tags,
                "palette_summary": m.palette_summary,
                "sockets": m.sockets.iter().map(|s| json!({"name": s.name, "dir": s.dir, "kind": s.kind})).collect::<Vec<_>>(),
                "description": m.description
            }));
        }

        let split_freq =
            |map: &HashMap<String, usize>, thresh: f32| -> (Vec<String>, Vec<String>) {
                let mut common = Vec::new();
                let mut var = Vec::new();
                let mut pairs: Vec<(&String, &usize)> = map.iter().collect();
                pairs.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
                for (k_s, &c) in pairs {
                    if (c as f32) / n >= thresh {
                        common.push(k_s.clone());
                    } else {
                        var.push(k_s.clone());
                    }
                }
                (common, var)
            };
        let (shared_pal, accent_pal) = split_freq(&pal_freq, 0.5);
        let (shared_tags, variant_tags) = split_freq(&tag_freq, 0.5);
        let (shared_socks, variant_socks) = split_freq(&sock_freq, 0.5);

        let rep = json!({
            "mode": "study_library_cluster",
            "paradigm": "one_to_many_invariant_induction",
            "pool_matched": total,
            "cluster_size": selected.len(),
            "do_not_copy_protocol": "Read-only comparative study! Do NOT clone any single library asset as a hero building — synthesize a fresh design sharing the induced invariants while exploring the variation axes.",
            "shared_invariants": {
                "shared_palette_blocks": shared_pal,
                "shared_tags": shared_tags,
                "shared_sockets": shared_socks,
                "size_envelope": {
                    "width_range": [w_min, w_max],
                    "height_range": [h_min, h_max],
                    "depth_range": [d_min, d_max]
                }
            },
            "variation_axes": {
                "distinct_tree_paths": tp_set.into_iter().collect::<Vec<_>>(),
                "accent_palette_variants": accent_pal,
                "optional_tags": variant_tags,
                "socket_topology_variants": variant_socks
            },
            "specimens": specs
        });
        (ids, rep)
    }
}
