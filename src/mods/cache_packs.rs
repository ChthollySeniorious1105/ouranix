use super::*;

impl ModRegistry {
    /// Load base atlas via clean-room procedural synthesis or local user Minecraft `.jar`/cache,
    /// then automatically reload every persisted `.jar` in `<mods_dir>/`!
    pub fn init(assets_dir: PathBuf, mods_dir: PathBuf) -> Self {
        let allow_auto = std::env::var("OURANIX_NO_AUTO_MC_JAR")
            .map(|v| v.trim() != "1" && !v.eq_ignore_ascii_case("true"))
            .unwrap_or(true);
        Self::init_with_auto_mc_jar(assets_dir, mods_dir, allow_auto)
    }

    /// Safe-mode initializer: uses clean-room/cached base atlas only and skips loading third-party
    /// mod JARs, custom resource packs, and persisted custom player heads so corrupted extensions
    /// can never prevent server boot.
    pub fn init_safe_mode(assets_dir: PathBuf, mods_dir: PathBuf) -> Self {
        Self::init_inner(assets_dir, mods_dir, false, true)
    }

    /// Explicit `allow_auto_mc_jar` initializer (allows deterministic unit tests without mutating env vars).
    pub fn init_with_auto_mc_jar(
        assets_dir: PathBuf,
        mods_dir: PathBuf,
        allow_auto_mc_jar: bool,
    ) -> Self {
        Self::init_inner(assets_dir, mods_dir, allow_auto_mc_jar, false)
    }

    pub(super) fn init_inner(
        assets_dir: PathBuf,
        mods_dir: PathBuf,
        allow_auto_mc_jar: bool,
        skip_extensions: bool,
    ) -> Self {
        let _ = fs::create_dir_all(&mods_dir);
        let loaded =
            crate::base_atlas::load_or_synthesize_base_atlas_ex(&assets_dir, allow_auto_mc_jar);

        let root_parent = mods_dir.parent().unwrap_or_else(|| Path::new("."));
        let resourcepacks_dir = root_parent.join("resourcepacks");
        let library_dir = root_parent.join("library");
        let client_jars_dir = loaded.client_jars_dir.clone();
        let _ = fs::create_dir_all(&resourcepacks_dir);
        let _ = fs::create_dir_all(&client_jars_dir);

        let mut reg = Self {
            assets_dir,
            mods_dir: mods_dir.clone(),
            resourcepacks_dir: resourcepacks_dir.clone(),
            library_dir: library_dir.clone(),
            client_jars_dir,
            tile_px: loaded.tile_px,
            tiles: loaded.base_tiles.clone(),
            base_tiles: loaded.base_tiles,
            vanilla_block_tiles: loaded.vanilla_block_tiles,
            base_meta_json: loaded.base_meta_json,
            tex_key_to_tile: HashMap::new(),
            animated_mod_tiles: HashMap::new(),
            active_resource_pack: None,
            grid_cols: loaded.grid_cols,
            atlas_px: loaded.atlas_px,
            atlas_rgba: Arc::new(loaded.atlas_rgba),
            atlas_png_bytes: loaded.atlas_png_bytes,
            atlas_meta_bytes: loaded.meta_str.into_bytes(),
            atlas_version: 1,
            atlas_source: loaded.source_label,
            atlas_is_fallback: loaded.is_procedural_fallback,
            atlas_loading: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            allow_auto_mc_jar,
            base_diagnostics: loaded.diagnostics,
            mod_cache_hit: false,
            mod_diagnostics: ModDiagSummary::default(),
            mods: Vec::new(),
            blocks: BTreeMap::new(),
            custom_heads: BTreeMap::new(),
        };

        if skip_extensions {
            reg.refresh_anim_pack();
            return reg;
        }

        // Auto-load persisted mod .jar files from <root>/mods/ with size+mtime+SHA-256 disk cache!
        let mut any_loaded = false;
        let jar_fps = Self::collect_mod_jar_fingerprints(&mods_dir);
        if !jar_fps.is_empty() {
            if reg.try_load_mod_disk_cache(&jar_fps) {
                reg.mod_cache_hit = true;
                any_loaded = !reg.mods.is_empty() || !reg.blocks.is_empty();
            } else {
                for fp in &jar_fps {
                    if let Ok(resolved) =
                        crate::io_guard::resolve_confined_existing_file(&mods_dir, &fp.filename)
                        && let Ok(bytes) = crate::io_guard::read_file_bounded(
                            &resolved,
                            crate::io_guard::MAX_MOD_JAR_BYTES,
                            "persisted mod jar",
                        )
                        && reg.ingest_jar_internal(&bytes, &fp.filename).is_ok()
                    {
                        any_loaded = true;
                    }
                }
                reg.save_mod_disk_cache(&jar_fps);
            }
        }
        // Auto-restore last active Resource Pack if persisted in <root>/resourcepacks/active.txt!
        let active_marker = resourcepacks_dir.join("active.txt");
        if let Ok(act_fn) = fs::read_to_string(&active_marker) {
            let act_fn = act_fn.trim();
            if !act_fn.is_empty()
                && let Ok(zp) =
                    crate::io_guard::resolve_confined_existing_file(&resourcepacks_dir, act_fn)
                && let Ok(bytes) = crate::io_guard::read_file_bounded(
                    &zp,
                    crate::io_guard::MAX_RESOURCE_PACK_BYTES,
                    "active resource pack",
                )
            {
                let max_tpx = reg.max_safe_tile_px();
                if let Ok(ov) = crate::resource_pack::parse_resource_pack_zip(
                    &bytes,
                    act_fn,
                    &reg.vanilla_block_tiles,
                    reg.base_tiles.len(),
                    max_tpx,
                ) {
                    reg.active_resource_pack = Some(ov);
                    any_loaded = true;
                }
            }
        }
        // Auto-load persisted AI-painted custom player heads from <root>/library/custom_heads/*.json!
        for def in crate::custom_heads::load_persisted_custom_heads(&library_dir) {
            if reg.ingest_custom_head_tiles_internal(def).is_ok() {
                any_loaded = true;
            }
        }
        if any_loaded {
            reg.rebuild_packed_atlas();
        } else {
            reg.refresh_anim_pack();
        }
        reg
    }

    /// Explicit backend atlas mode: `"vanilla_jar"` or `"procedural_fallback"`.
    pub fn atlas_mode(&self) -> &'static str {
        if self.atlas_is_fallback && self.active_resource_pack.is_none() {
            "procedural_fallback"
        } else {
            "vanilla_jar"
        }
    }

    /// Merged structured diagnostics covering vanilla client `.jar` extraction, disk cache hits,
    /// missing textures, unsupported mod model syntax, and fallback block lists.
    pub fn atlas_diagnostics(&self) -> crate::base_atlas::AtlasDiagnostics {
        let mut d = self.base_diagnostics.clone();
        d.atlas_mode = self.atlas_mode().to_string();
        d.mod_cache_hit = self.mod_cache_hit;

        let cap = crate::base_atlas::MAX_DIAGNOSTIC_SAMPLES;
        let merge_with_mod_priority = |base_list: &mut Vec<String>, mod_list: &[String]| {
            if mod_list.is_empty() {
                return;
            }
            let mut merged = Vec::with_capacity(cap);
            for item in mod_list.iter().take(cap / 2) {
                if !merged.contains(item) {
                    merged.push(item.clone());
                }
            }
            for item in base_list.iter() {
                if merged.len() >= cap {
                    break;
                }
                if !merged.contains(item) {
                    merged.push(item.clone());
                }
            }
            *base_list = merged;
        };

        d.missing_texture_count = d
            .missing_texture_count
            .saturating_add(self.mod_diagnostics.missing_texture_count);
        merge_with_mod_priority(
            &mut d.missing_textures,
            &self.mod_diagnostics.missing_textures,
        );

        d.unsupported_model_count = d
            .unsupported_model_count
            .saturating_add(self.mod_diagnostics.unsupported_model_count);
        merge_with_mod_priority(
            &mut d.unsupported_model_syntax,
            &self.mod_diagnostics.unsupported_model_syntax,
        );

        d.fallback_block_count = d
            .fallback_block_count
            .saturating_add(self.mod_diagnostics.fallback_block_count);
        merge_with_mod_priority(
            &mut d.fallback_blocks,
            &self.mod_diagnostics.fallback_blocks,
        );

        d
    }

    pub(super) fn collect_mod_jar_fingerprints(mods_dir: &Path) -> Vec<ModJarFingerprint> {
        let Ok(rd) = fs::read_dir(mods_dir) else {
            return Vec::new();
        };
        let mut names: Vec<String> = rd
            .flatten()
            .filter_map(|e| e.file_name().to_str().map(|s| s.to_string()))
            .filter(|name| {
                Path::new(name)
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|e| matches!(e.to_ascii_lowercase().as_str(), "jar" | "zip"))
                    .unwrap_or(false)
            })
            .collect();
        names.sort();
        let mut out = Vec::with_capacity(names.len());
        for fname in names {
            if let Ok(resolved) = crate::io_guard::resolve_confined_existing_file(mods_dir, &fname)
                && let Some((size, mtime, sha256)) =
                    crate::base_atlas::file_size_mtime_sha256(&resolved)
            {
                out.push(ModJarFingerprint {
                    filename: fname,
                    size,
                    mtime,
                    sha256,
                });
            }
        }
        out
    }

    pub(super) fn try_load_mod_disk_cache(&mut self, expected_fps: &[ModJarFingerprint]) -> bool {
        let idx_path = self.mods_dir.join(MOD_CACHE_INDEX_FILE);
        let tiles_path = self.mods_dir.join(MOD_CACHE_TILES_FILE);
        let Ok(idx_bytes) = fs::read(&idx_path) else {
            return false;
        };
        let Ok(cache) = serde_json::from_slice::<ModDiskCacheIndex>(&idx_bytes) else {
            return false;
        };
        if cache.version != MOD_CACHE_SCHEMA_VERSION
            || cache.base_tile_count != self.base_tiles.len()
            || cache.jar_fingerprints != expected_fps
        {
            return false;
        }
        let expected_tile_bytes = cache.mod_tile_count.saturating_mul(1024);
        let Ok(tile_bytes) = fs::read(&tiles_path) else {
            return false;
        };
        if tile_bytes.len() != expected_tile_bytes {
            return false;
        }
        let mut mod_tiles: Vec<[u8; 1024]> = Vec::with_capacity(cache.mod_tile_count);
        for chunk in tile_bytes.as_chunks::<1024>().0 {
            mod_tiles.push(*chunk);
        }

        self.tiles = self.base_tiles.clone();
        self.tiles.extend(mod_tiles);
        self.tex_key_to_tile = cache.tex_key_to_tile;
        self.animated_mod_tiles = cache.animated_mod_tiles.into_iter().collect();
        self.mods = cache.mods;
        let mut blocks = cache.blocks;
        for (id, mdef) in cache.compiled_models {
            if let Some(entry) = blocks.get_mut(&id) {
                entry.model_def = Some(Arc::new(mdef));
            }
        }
        self.blocks = blocks;
        self.mod_diagnostics = cache.mod_diagnostics;
        true
    }

    pub(super) fn invalidate_mod_disk_cache(&self) {
        let _ = fs::remove_file(self.mods_dir.join(MOD_CACHE_INDEX_FILE));
        let _ = fs::remove_file(self.mods_dir.join(MOD_CACHE_TILES_FILE));
    }

    pub(super) fn save_mod_disk_cache(&self, jar_fps: &[ModJarFingerprint]) {
        // Only write direct tile slice cache when custom heads are not interleaved into `self.tiles`.
        if !self.custom_heads.is_empty() {
            self.invalidate_mod_disk_cache();
            return;
        }
        if jar_fps.is_empty() {
            self.invalidate_mod_disk_cache();
            return;
        }
        let base_n = self.base_tiles.len();
        if self.tiles.len() < base_n {
            return;
        }
        let mod_tile_slice = &self.tiles[base_n..];
        let mut raw_tiles = Vec::with_capacity(mod_tile_slice.len() * 1024);
        for t in mod_tile_slice {
            raw_tiles.extend_from_slice(t);
        }
        let compiled_models: Vec<(String, crate::mod_models::ModBlockModelDef)> = self
            .blocks
            .iter()
            .filter_map(|(id, b)| b.model_def.as_ref().map(|m| (id.clone(), (**m).clone())))
            .collect();
        let cache = ModDiskCacheIndex {
            version: MOD_CACHE_SCHEMA_VERSION,
            base_tile_count: base_n,
            jar_fingerprints: jar_fps.to_vec(),
            mod_tile_count: mod_tile_slice.len(),
            tex_key_to_tile: self.tex_key_to_tile.clone(),
            animated_mod_tiles: self
                .animated_mod_tiles
                .iter()
                .map(|(&k, v)| (k, v.clone()))
                .collect(),
            mods: self.mods.clone(),
            blocks: self.blocks.clone(),
            compiled_models,
            mod_diagnostics: self.mod_diagnostics.clone(),
        };
        let Ok(idx_bytes) = serde_json::to_vec(&cache) else {
            return;
        };
        let _ = fs::create_dir_all(&self.mods_dir);
        let _ = crate::projects::write_file_atomic(
            &self.mods_dir.join(MOD_CACHE_TILES_FILE),
            &raw_tiles,
            false,
        );
        let _ = crate::projects::write_file_atomic(
            &self.mods_dir.join(MOD_CACHE_INDEX_FILE),
            &idx_bytes,
            false,
        );
    }

    /// Allocate or reuse 6 (+ optional 6 hat) 16×16 tiles inside `self.tiles` for a `CustomHeadDef`.
    pub(super) fn ingest_custom_head_tiles_internal(
        &mut self,
        def: crate::custom_heads::CustomHeadDef,
    ) -> Result<RegisteredCustomHead, String> {
        let faces = def.decode_faces()?;
        let hats = def.decode_hat_faces();
        let existing_base = self.custom_heads.get(&def.id).map(|e| e.face_tiles);
        let existing_hat = self.custom_heads.get(&def.id).and_then(|e| e.hat_tiles);

        let mut face_tiles = [0u16; 6];
        for i in 0..6 {
            let tile16 = crate::custom_heads::face_8x8_to_tile_16x16(&faces[i]);
            if let Some(prev) = existing_base {
                let idx = prev[i] as usize;
                if idx < self.tiles.len() {
                    self.tiles[idx] = tile16;
                    face_tiles[i] = prev[i];
                    continue;
                }
            }
            if self.tiles.len() >= 65_000 {
                return Err("Dynamic atlas tile capacity reached (65000 tiles)".into());
            }
            let tid = self.tiles.len() as u16;
            self.tiles.push(tile16);
            face_tiles[i] = tid;
        }

        let (hat_tiles, hat_masks) = if let Some(ref hf) = hats {
            let mut ht = [0u16; 6];
            for i in 0..6 {
                let tile16 = crate::custom_heads::face_8x8_to_tile_16x16(&hf[i]);
                if let Some(prev) = existing_hat {
                    let idx = prev[i] as usize;
                    if idx < self.tiles.len() {
                        self.tiles[idx] = tile16;
                        ht[i] = prev[i];
                        continue;
                    }
                }
                if self.tiles.len() >= 65_000 {
                    return Err("Dynamic atlas tile capacity reached (65000 tiles)".into());
                }
                let tid = self.tiles.len() as u16;
                self.tiles.push(tile16);
                ht[i] = tid;
            }
            (Some(ht), Some(crate::custom_heads::compute_hat_masks(hf)))
        } else {
            (None, None)
        };

        let entry = RegisteredCustomHead {
            def,
            face_tiles,
            hat_tiles,
            hat_masks,
        };
        self.custom_heads
            .insert(entry.def.id.clone(), entry.clone());
        Ok(entry)
    }

    /// Register (or update) an AI-painted / preset / skin-imported custom player head!
    /// Saves official 64×64 Minecraft Skin PNG + JSON into `<root>/library/custom_heads/`,
    /// packs dynamic 16×16 atlas tiles, and reloads GPU Vulkan/DX12/Metal atlas immediately!
    pub fn register_custom_head(
        &mut self,
        mut def: crate::custom_heads::CustomHeadDef,
        persist: bool,
    ) -> Result<RegisteredCustomHead, String> {
        if persist {
            let _ = crate::custom_heads::save_custom_head_to_disk(&mut def, &self.library_dir)?;
        }
        let entry = self.ingest_custom_head_tiles_internal(def)?;
        self.rebuild_packed_atlas();
        crate::gpu::reload_gpu_atlas(
            &self.atlas_rgba,
            self.grid_cols,
            self.tile_px,
            self.atlas_px,
        );
        Ok(entry)
    }

    /// Batch-ensure any missing custom heads (e.g. embedded in a `.ouranix` world or rehydrated from disk/Mojang skin)
    /// are registered in the live atlas with a single packed atlas rebuild + GPU atlas upload.
    /// Returns `true` iff at least one custom head was newly loaded into the atlas.
    pub fn ensure_custom_heads_loaded(
        &mut self,
        defs: Vec<crate::custom_heads::CustomHeadDef>,
        persist: bool,
    ) -> bool {
        let mut added = false;
        for mut def in defs {
            if def.id.is_empty() || self.custom_heads.contains_key(&def.id) {
                continue;
            }
            if persist {
                let _ = crate::custom_heads::save_custom_head_to_disk(&mut def, &self.library_dir);
            }
            if self.ingest_custom_head_tiles_internal(def).is_ok() {
                added = true;
            }
        }
        if added {
            self.rebuild_packed_atlas();
            crate::gpu::reload_gpu_atlas(
                &self.atlas_rgba,
                self.grid_cols,
                self.tile_px,
                self.atlas_px,
            );
        }
        added
    }

    pub(super) fn max_safe_tile_px(&self) -> u32 {
        let n = self.tiles.len().max(1);
        let mut g: u32 = 32;
        while (g as usize) * (g as usize) < n && g < 256 {
            g *= 2;
        }
        // Cap final atlas at <= 4096px so WebGL2 + Vulkan/DX12/Metal stay 100% universally safe!
        (4096 / g.max(1)).clamp(16, 64)
    }

    /// Hot-swap a Minecraft Java Resource Pack `.zip` into the live atlas (Ouranix Studio + GPU Render Studio + GLB + HTML)!
    pub fn apply_resource_pack_bytes(
        &mut self,
        bytes: &[u8],
        raw_filename: &str,
    ) -> Result<crate::resource_pack::ResourcePackInfo, String> {
        let safe_fn = crate::resource_pack::sanitize_rp_filename(raw_filename);
        let max_tpx = self.max_safe_tile_px();
        let overlay = crate::resource_pack::parse_resource_pack_zip(
            bytes,
            &safe_fn,
            &self.vanilla_block_tiles,
            self.base_tiles.len(),
            max_tpx,
        )?;
        let info = overlay.info.clone();

        let _ = fs::create_dir_all(&self.resourcepacks_dir);
        let _ = fs::write(self.resourcepacks_dir.join(&safe_fn), bytes);
        let _ = fs::write(self.resourcepacks_dir.join("active.txt"), &safe_fn);

        self.active_resource_pack = Some(overlay);
        self.rebuild_packed_atlas();
        crate::gpu::reload_gpu_atlas(
            &self.atlas_rgba,
            self.grid_cols,
            self.tile_px,
            self.atlas_px,
        );
        Ok(info)
    }

    /// [STRICTLY OPT-IN] Paint bespoke AI block textures into an exportable Minecraft Java Resource Pack `.zip`,
    /// incrementally merging with `<root>/resourcepacks/<pack_name>.zip` unless `replace_pack=true`,
    /// and hot-activate it immediately across Ouranix Studio WebGL2 + GPU Render Studio + GLB/HTML!
    pub fn paint_ai_resource_pack(
        &mut self,
        args: &Value,
        mc_version: &str,
    ) -> Result<
        (
            crate::resource_pack::ResourcePackInfo,
            crate::resource_pack::PaintResourcePackReport,
            String,
        ),
        String,
    > {
        let raw_name = args
            .get("pack_name")
            .or_else(|| args.get("filename"))
            .or_else(|| args.get("name"))
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or("ouranix_ai_custom_pack");
        let safe_fn = crate::resource_pack::sanitize_rp_filename(raw_name);
        let zip_path = self.resourcepacks_dir.join(&safe_fn);
        let replace_pack = args
            .get("replace_pack")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let existing = if !replace_pack && zip_path.is_file() {
            fs::read(&zip_path).ok()
        } else {
            None
        };

        let (zip_bytes, report) = crate::resource_pack::paint_ai_resource_pack_zip(
            args,
            existing.as_deref(),
            mc_version,
        )?;
        let info = self.apply_resource_pack_bytes(&zip_bytes, &report.pack_filename)?;
        let saved_path = self
            .resourcepacks_dir
            .join(&report.pack_filename)
            .to_string_lossy()
            .to_string();
        Ok((info, report, saved_path))
    }

    /// Switch to a previously uploaded Resource Pack `.zip` in `<root>/resourcepacks/`, or pass `""` to restore Vanilla!
    pub fn activate_saved_resource_pack(
        &mut self,
        filename: &str,
    ) -> Result<Option<crate::resource_pack::ResourcePackInfo>, String> {
        let clean = filename.trim();
        let marker = self.resourcepacks_dir.join("active.txt");
        if clean.is_empty() || clean.eq_ignore_ascii_case("vanilla") {
            self.active_resource_pack = None;
            let _ = fs::remove_file(&marker);
            self.rebuild_packed_atlas();
            crate::gpu::reload_gpu_atlas(
                &self.atlas_rgba,
                self.grid_cols,
                self.tile_px,
                self.atlas_px,
            );
            return Ok(None);
        }
        let safe_fn = crate::resource_pack::sanitize_rp_filename(clean);
        let zp = self.resourcepacks_dir.join(&safe_fn);
        let bytes =
            fs::read(&zp).map_err(|e| format!("未找到已保存的资源包 {}: {}", safe_fn, e))?;
        let max_tpx = self.max_safe_tile_px();
        let overlay = crate::resource_pack::parse_resource_pack_zip(
            &bytes,
            &safe_fn,
            &self.vanilla_block_tiles,
            self.base_tiles.len(),
            max_tpx,
        )?;
        let info = overlay.info.clone();
        let _ = fs::write(&marker, &safe_fn);
        self.active_resource_pack = Some(overlay);
        self.rebuild_packed_atlas();
        crate::gpu::reload_gpu_atlas(
            &self.atlas_rgba,
            self.grid_cols,
            self.tile_px,
            self.atlas_px,
        );
        Ok(Some(info))
    }

    pub fn delete_saved_resource_pack(&mut self, filename: &str) -> Result<bool, String> {
        let safe_fn = crate::resource_pack::sanitize_rp_filename(filename);
        let zp = self.resourcepacks_dir.join(&safe_fn);
        if !zp.is_file() {
            return Ok(false);
        }
        let _ = fs::remove_file(&zp);
        let was_active = self
            .active_resource_pack
            .as_ref()
            .map(|rp| rp.info.filename.eq_ignore_ascii_case(&safe_fn))
            .unwrap_or(false);
        if was_active {
            let _ = self.activate_saved_resource_pack("");
        }
        Ok(true)
    }

    pub fn list_resource_packs(&self) -> Value {
        let mut saved: Vec<Value> = Vec::new();
        let active_fn = self
            .active_resource_pack
            .as_ref()
            .map(|rp| rp.info.filename.clone())
            .unwrap_or_default();
        if let Ok(rd) = fs::read_dir(&self.resourcepacks_dir) {
            let mut entries: Vec<PathBuf> = rd
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.extension()
                            .and_then(|s| s.to_str())
                            .map(|e| e.eq_ignore_ascii_case("zip") || e.eq_ignore_ascii_case("jar"))
                            .unwrap_or(false)
                })
                .collect();
            entries.sort();
            for p in entries {
                let fname = p
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_string();
                let size_kb = fs::metadata(&p).map(|m| m.len() / 1024).unwrap_or(0);
                let is_active = !active_fn.is_empty() && active_fn.eq_ignore_ascii_case(&fname);
                saved.push(json!({
                    "filename": fname,
                    "size_kb": size_kb,
                    "active": is_active,
                }));
            }
        }
        json!({
            "active": self.active_resource_pack.as_ref().map(|rp| &rp.info),
            "atlas_source": self.atlas_source,
            "packs": saved,
            "tile_px": self.tile_px,
            "atlas_px": self.atlas_px,
            "atlas_grid_cols": self.grid_cols,
            "atlas_version": self.atlas_version,
        })
    }

    /// Import a mod `.jar` from raw bytes (persisting to `<root>/mods/<filename>` so it survives restarts!).
    pub fn import_jar_bytes(
        &mut self,
        bytes: &[u8],
        raw_filename: &str,
    ) -> Result<ModImportReport, String> {
        let t0 = std::time::Instant::now();
        let safe_fn = sanitize_jar_filename(raw_filename);
        let (mod_info, blocks_added, textures_added, custom_3d_models, sample_blocks) =
            self.ingest_jar_internal(bytes, &safe_fn)?;

        // Persist jar inside portable <root>/mods/
        let _ = fs::create_dir_all(&self.mods_dir);
        let dst = self.mods_dir.join(&safe_fn);
        let _ = fs::write(&dst, bytes);

        let jar_fps = Self::collect_mod_jar_fingerprints(&self.mods_dir);
        self.save_mod_disk_cache(&jar_fps);
        self.mod_cache_hit = false;

        self.rebuild_packed_atlas();
        crate::gpu::reload_gpu_atlas(
            &self.atlas_rgba,
            self.grid_cols,
            self.tile_px,
            self.atlas_px,
        );

        Ok(ModImportReport {
            mod_info,
            blocks_added,
            textures_added,
            custom_3d_models,
            total_mods: self.mods.len(),
            total_mod_blocks: self.blocks.len(),
            atlas_grid_cols: self.grid_cols,
            atlas_px: self.atlas_px,
            atlas_version: self.atlas_version,
            elapsed_ms: t0.elapsed().as_millis() as u64,
            sample_blocks,
        })
    }

    /// Import a single `.jar`/`.zip` file confined strictly inside `<root>/mods/`,
    /// or pass `"."` / `"*"` / `"mods"` to rescan all non-symlink `.jar`/`.zip` files inside `<root>/mods/`.
    ///
    /// Arbitrary filesystem paths, traversal (`..`), path separators, symlinks, and non-archive extensions
    /// are unconditionally rejected via `crate::io_guard::resolve_confined_existing_file`.
    pub fn import_from_local_path(
        &mut self,
        raw_path: &str,
    ) -> Result<Vec<ModImportReport>, String> {
        let clean = raw_path.trim().trim_matches('"').trim_matches('\'').trim();
        if clean.is_empty() {
            return Err("路径不能为空".into());
        }
        let _ = fs::create_dir_all(&self.mods_dir);

        if clean == "." || clean == "*" || clean.eq_ignore_ascii_case("mods") {
            let mut names: Vec<String> = fs::read_dir(&self.mods_dir)
                .map_err(|e| format!("无法读取模组目录 {}: {}", self.mods_dir.display(), e))?
                .flatten()
                .filter_map(|e| e.file_name().to_str().map(|s| s.to_string()))
                .filter(|name| {
                    Path::new(name)
                        .extension()
                        .and_then(|s| s.to_str())
                        .map(|e| matches!(e.to_ascii_lowercase().as_str(), "jar" | "zip"))
                        .unwrap_or(false)
                })
                .collect();
            names.sort();
            if names.is_empty() {
                return Err(format!(
                    "mods/ 目录下未找到任何 .jar/.zip 模组文件: {}",
                    self.mods_dir.display()
                ));
            }
            let mut reports = Vec::new();
            let mut any_ok = false;
            for fname in names {
                let Ok(resolved) =
                    crate::io_guard::resolve_confined_existing_file(&self.mods_dir, &fname)
                else {
                    continue;
                };
                if let Ok(bytes) = crate::io_guard::read_file_bounded(
                    &resolved,
                    crate::io_guard::MAX_MOD_JAR_BYTES,
                    "mod jar",
                ) {
                    let safe_fn = sanitize_jar_filename(&fname);
                    let t0 = std::time::Instant::now();
                    if let Ok((
                        mod_info,
                        blocks_added,
                        textures_added,
                        custom_3d_models,
                        sample_blocks,
                    )) = self.ingest_jar_internal(&bytes, &safe_fn)
                    {
                        any_ok = true;
                        reports.push(ModImportReport {
                            mod_info,
                            blocks_added,
                            textures_added,
                            custom_3d_models,
                            total_mods: self.mods.len(),
                            total_mod_blocks: self.blocks.len(),
                            atlas_grid_cols: self.grid_cols,
                            atlas_px: self.atlas_px,
                            atlas_version: self.atlas_version,
                            elapsed_ms: t0.elapsed().as_millis() as u64,
                            sample_blocks,
                        });
                    }
                }
            }
            if !any_ok {
                return Err(format!(
                    "目录 {} 中的 .jar 未解析出任何可用方块资产（可能全是纯代码前置库）",
                    self.mods_dir.display()
                ));
            }
            let jar_fps = Self::collect_mod_jar_fingerprints(&self.mods_dir);
            self.save_mod_disk_cache(&jar_fps);
            self.mod_cache_hit = false;
            self.rebuild_packed_atlas();
            crate::gpu::reload_gpu_atlas(
                &self.atlas_rgba,
                self.grid_cols,
                self.tile_px,
                self.atlas_px,
            );
            for r in &mut reports {
                r.atlas_grid_cols = self.grid_cols;
                r.atlas_px = self.atlas_px;
                r.atlas_version = self.atlas_version;
                r.total_mods = self.mods.len();
                r.total_mod_blocks = self.blocks.len();
            }
            return Ok(reports);
        }

        let resolved = crate::io_guard::resolve_confined_existing_file(&self.mods_dir, clean).map_err(|e| {
            format!(
                "模组 local_path 仅允许读取 mods/ 目录内的单个 .jar/.zip 文件（或传入 \".\" 扫描 mods/）；已拒绝 '{}': {}（请先放入 {} 或改用 HTTP 上传/拖拽导入）",
                clean,
                e,
                self.mods_dir.display()
            )
        })?;
        let is_archive = resolved
            .extension()
            .and_then(|s| s.to_str())
            .map(|e| matches!(e.to_ascii_lowercase().as_str(), "jar" | "zip"))
            .unwrap_or(false);
        if !is_archive {
            return Err(format!(
                "仅允许导入 .jar 或 .zip 模组文件，已拒绝: {}",
                clean
            ));
        }
        let bytes = crate::io_guard::read_file_bounded(
            &resolved,
            crate::io_guard::MAX_MOD_JAR_BYTES,
            "mod jar",
        )
        .map_err(|e| format!("无法读取模组文件 {}: {}", clean, e))?;
        let fname = resolved
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("mod.jar");
        Ok(vec![self.import_jar_bytes(&bytes, fname)?])
    }

    /// Import a single `.zip`/`.jar` resource pack confined strictly inside `<root>/resourcepacks/`.
    pub fn import_resource_pack_from_local_path(
        &mut self,
        raw_path: &str,
    ) -> Result<crate::resource_pack::ResourcePackInfo, String> {
        let clean = raw_path.trim().trim_matches('"').trim_matches('\'').trim();
        if clean.is_empty() {
            return Err("资源包文件名不能为空".into());
        }
        let _ = fs::create_dir_all(&self.resourcepacks_dir);
        let resolved = crate::io_guard::resolve_confined_existing_file(&self.resourcepacks_dir, clean).map_err(|e| {
            format!(
                "资源包 local_path 仅允许读取 resourcepacks/ 目录内的单个 .zip/.jar 文件；已拒绝 '{}': {}（请先放入 {} 或改用 HTTP 上传/拖拽导入）",
                clean,
                e,
                self.resourcepacks_dir.display()
            )
        })?;
        let is_archive = resolved
            .extension()
            .and_then(|s| s.to_str())
            .map(|e| matches!(e.to_ascii_lowercase().as_str(), "zip" | "jar"))
            .unwrap_or(false);
        if !is_archive {
            return Err(format!(
                "仅允许加载 .zip 或 .jar 资源包文件，已拒绝: {}",
                clean
            ));
        }
        let bytes = crate::io_guard::read_file_bounded(
            &resolved,
            crate::io_guard::MAX_RESOURCE_PACK_BYTES,
            "resource pack",
        )
        .map_err(|e| format!("无法读取资源包 {}: {}", clean, e))?;
        let fname = resolved
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("resourcepack.zip");
        self.apply_resource_pack_bytes(&bytes, fname)
    }

    /// Remove a loaded mod by `mod_id` or `filename` and cleanly rebuild the composite atlas!
    pub fn remove_mod(&mut self, target: &str) -> Result<bool, String> {
        let t_low = target.trim().to_lowercase();
        let removed: Vec<LoadedModInfo> = self
            .mods
            .iter()
            .filter(|m| m.mod_id.to_lowercase() == t_low || m.filename.to_lowercase() == t_low)
            .cloned()
            .collect();
        if removed.is_empty() {
            return Ok(false);
        }
        for m in &removed {
            let p = self.mods_dir.join(&m.filename);
            let _ = fs::remove_file(p);
        }
        // Rebuild cleanly from vanilla base + remaining persisted jars + persisted custom heads
        self.tiles = self.base_tiles.clone();
        self.tex_key_to_tile.clear();
        self.animated_mod_tiles.clear();
        self.mods.clear();
        self.blocks.clear();
        self.mod_diagnostics = ModDiagSummary::default();
        self.mod_cache_hit = false;
        let prev_heads: Vec<crate::custom_heads::CustomHeadDef> =
            self.custom_heads.values().map(|e| e.def.clone()).collect();
        self.custom_heads.clear();

        let jar_fps = Self::collect_mod_jar_fingerprints(&self.mods_dir);
        for fp in &jar_fps {
            if let Ok(resolved) =
                crate::io_guard::resolve_confined_existing_file(&self.mods_dir, &fp.filename)
                && let Ok(bytes) = crate::io_guard::read_file_bounded(
                    &resolved,
                    crate::io_guard::MAX_MOD_JAR_BYTES,
                    "persisted mod jar",
                )
            {
                let _ = self.ingest_jar_internal(&bytes, &fp.filename);
            }
        }
        self.save_mod_disk_cache(&jar_fps);
        for def in prev_heads {
            let _ = self.ingest_custom_head_tiles_internal(def);
        }
        self.rebuild_packed_atlas();
        crate::gpu::reload_gpu_atlas(
            &self.atlas_rgba,
            self.grid_cols,
            self.tile_px,
            self.atlas_px,
        );
        Ok(true)
    }
}
