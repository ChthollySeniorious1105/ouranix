use super::*;

impl AssetLibrary {
    pub fn init(library_dir: PathBuf, assets_dir: PathBuf, mods: Option<&ModRegistry>) -> Self {
        let _ = fs::create_dir_all(&library_dir);
        let mut lib = Self {
            library_dir,
            assets_dir,
            index: BTreeMap::new(),
        };
        lib.rescan(mods);
        lib
    }

    pub fn litematic_path(&self, id: &str) -> PathBuf {
        self.library_dir.join(format!("{}.litematic", id))
    }

    pub fn meta_path(&self, id: &str) -> PathBuf {
        self.library_dir.join(format!("{}.meta.json", id))
    }

    pub fn thumb_path(&self, id: &str) -> PathBuf {
        self.library_dir.join(format!("{}.png", id))
    }

    pub fn rescan(&mut self, mods: Option<&ModRegistry>) {
        self.index.clear();
        let Ok(rd) = fs::read_dir(&self.library_dir) else {
            return;
        };
        let mut bare_schematics: Vec<PathBuf> = Vec::new();
        for ent in rd.flatten() {
            let p = ent.path();
            if !p.is_file() {
                continue;
            }
            let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if fname.ends_with(".meta.json") {
                if let Ok(txt) = fs::read_to_string(&p)
                    && let Ok(mut meta) = serde_json::from_str::<AssetMeta>(&txt)
                    && self.litematic_path(&meta.id).is_file()
                {
                    meta.has_thumbnail = self.thumb_path(&meta.id).is_file();
                    if meta.tree_path.trim().is_empty() {
                        meta.tree_path = normalize_tree_path(&meta.category, "general");
                    }
                    self.index.insert(meta.id.clone(), meta);
                }
            } else if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
                let ext_l = ext.to_lowercase();
                if matches!(ext_l.as_str(), "litematic" | "schem" | "schematic" | "nbt") {
                    bare_schematics.push(p);
                }
            }
        }
        // Auto-index any manually dropped schematic files that don't have a .meta.json yet!
        for sp in bare_schematics {
            let stem = sp.file_stem().and_then(|s| s.to_str()).unwrap_or("asset");
            let id = sanitize_asset_id(stem);
            if self.index.contains_key(&id) {
                continue;
            }
            if let Ok(raw) = fs::read(&sp) {
                let params = SaveAssetParams {
                    id: Some(id),
                    name: stem.to_string(),
                    category: "imported".to_string(),
                    tree_path: Some("imported".to_string()),
                    tags: vec!["imported".to_string()],
                    description: format!(
                        "Auto-indexed from {}",
                        sp.file_name().and_then(|s| s.to_str()).unwrap_or("")
                    ),
                    anchor: None,
                    facing: Some("north".to_string()),
                    sockets: Vec::new(),
                    trim_air: true,
                };
                let _ = self.import_schematic_bytes_as_asset(&raw, stem, params, mods);
            }
        }
    }

    pub fn list_all(&self) -> Vec<AssetMeta> {
        let mut out: Vec<AssetMeta> = self.index.values().cloned().collect();
        out.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| a.id.cmp(&b.id))
        });
        out
    }

    pub fn categories(&self) -> BTreeMap<String, usize> {
        let mut map = BTreeMap::new();
        for a in self.index.values() {
            *map.entry(a.category.clone()).or_insert(0) += 1;
        }
        map
    }

    /// Build a universal multi-level hierarchical directory TOC (`tree_path`, e.g. `"buildings/east_asian/pagoda"`)
    /// with recursive counts over all assets in the persistent Level-3 library!
    pub fn build_asset_tree(&self, prefix: &str, max_depth: usize) -> Vec<serde_json::Value> {
        let norm_prefix = prefix.trim().trim_matches('/').to_lowercase();
        let mut tree_counts: BTreeMap<String, usize> = BTreeMap::new();
        for a in self.index.values() {
            let eff_tp = if a.tree_path.trim().is_empty() {
                normalize_tree_path(&a.category, "general")
            } else {
                a.tree_path.trim().trim_matches('/').to_lowercase()
            };
            let mut cur = String::new();
            for seg in eff_tp.split('/').filter(|s| !s.is_empty()) {
                if !cur.is_empty() {
                    cur.push('/');
                }
                cur.push_str(seg);
                *tree_counts.entry(cur.clone()).or_insert(0) += 1;
            }
        }
        fn asset_taxonomy_label(path: &str) -> (&'static str, &'static str) {
            match path {
                "buildings" => ("建筑单体与整栋楼阁", "Buildings & Structures"),
                "buildings/east_asian" => ("东亚古建（中式/日式）", "East Asian Buildings"),
                "buildings/medieval" => ("中世纪 / 哥特 / 欧式建筑", "Medieval & Gothic Buildings"),
                "buildings/modern" => ("现代 / 极简 / 商业建筑", "Modern & Contemporary Buildings"),
                "buildings/cyber_scifi" => ("赛博朋克 / 科幻设施", "Cyberpunk & Sci-Fi Buildings"),
                "buildings/desert_byzantine" => {
                    ("荒漠 / 拜占庭 / 绿洲建筑", "Desert & Byzantine Buildings")
                }
                "buildings/fantasy" => ("奇幻 / 精灵 / 魔法建筑", "Fantasy & Elven Buildings"),
                "trees_nature" | "trees" => (
                    "定制古树 / 园林植物与自然景石",
                    "Custom Trees, Gardens & Rocks",
                ),
                "props_street" | "props" => {
                    ("街景小品 / 道具与市场陈设", "Street Props & Furnishings")
                }
                "modular_kits" | "modular" => {
                    ("模块化标准墙段 / 拱廊组件包", "Modular Architectural Kits")
                }
                "vehicles" | "ships" => ("载具 / 车船 / 列车与飞艇", "Vehicles, Ships & Aircraft"),
                "interiors" | "interior" => ("室内成套房间与家具组", "Interior Rooms & Furniture"),
                "custom_heads" => ("自定义 3D 装饰头颅", "Custom Decorative Player Heads"),
                "imported" => ("外部导入投影资产", "Imported Schematic Assets"),
                "general" => ("通用综合资产", "General Assets"),
                _ => ("资产目录分支", "Asset Tree Branch"),
            }
        }
        fn recurse(
            counts: &BTreeMap<String, usize>,
            pref: &str,
            rem_depth: usize,
        ) -> Vec<serde_json::Value> {
            let base_d = if pref.is_empty() {
                0
            } else {
                pref.split('/').filter(|s| !s.is_empty()).count()
            };
            let mut out = Vec::new();
            for (path, &cnt) in counts {
                if !pref.is_empty()
                    && (!path.starts_with(pref)
                        || path.len() <= pref.len()
                        || path.as_bytes()[pref.len()] != b'/')
                {
                    continue;
                }
                let d = path.split('/').filter(|s| !s.is_empty()).count();
                if d == base_d + 1 {
                    let seg = path.rsplit('/').next().unwrap_or(path);
                    let (lzh, len) = asset_taxonomy_label(path);
                    let mut node = serde_json::json!({
                        "path": path,
                        "name": seg,
                        "label_zh": lzh,
                        "label_en": len,
                        "count": cnt,
                    });
                    if rem_depth > 1 {
                        let ch = recurse(counts, path, rem_depth - 1);
                        if !ch.is_empty() {
                            node["children"] = serde_json::json!(ch);
                        }
                    }
                    out.push(node);
                }
            }
            out
        }
        recurse(&tree_counts, &norm_prefix, max_depth.clamp(1, 5))
    }

    /// Resolve a fuzzy/abbreviated Level-3 `tree_path` against all known asset tree prefixes.
    pub fn resolve_asset_tree_path(&self, raw: &str) -> (String, bool) {
        let norm = raw.trim().trim_matches('/').to_lowercase();
        if norm.is_empty() {
            return (norm, false);
        }
        let mut keys: BTreeSet<String> = BTreeSet::new();
        for a in self.index.values() {
            let eff_tp = if a.tree_path.trim().is_empty() {
                normalize_tree_path(&a.category, "general")
            } else {
                a.tree_path.trim().trim_matches('/').to_lowercase()
            };
            let mut cur = String::new();
            for seg in eff_tp.split('/').filter(|s| !s.is_empty()) {
                if !cur.is_empty() {
                    cur.push('/');
                }
                cur.push_str(seg);
                keys.insert(cur.clone());
            }
        }
        if keys.contains(&norm) {
            return (norm, false);
        }
        let raw_tail = norm.rsplit('/').next().unwrap_or(&norm);
        let mut best: Option<(i32, String)> = None;
        for k in &keys {
            let k_tail = k.rsplit('/').next().unwrap_or(k);
            let sc = if k_tail == norm || k_tail == raw_tail {
                10
            } else if k.ends_with(&norm) || k_tail.contains(raw_tail) || raw_tail.contains(k_tail) {
                100 + (k_tail.chars().count() as i32 - raw_tail.chars().count() as i32).abs()
            } else {
                let d = crate::affordance::levenshtein_dist(raw_tail, k_tail);
                if d <= 2 {
                    200 + (d as i32) * 10
                } else {
                    continue;
                }
            };
            if best.as_ref().is_none_or(|(bs, _)| sc < *bs) {
                best = Some((sc, k.clone()));
            }
        }
        match best {
            Some((_, k)) => (k, true),
            None => (norm, false),
        }
    }

    pub fn search(&self, q: &AssetSearchQuery) -> Vec<AssetMeta> {
        let needle = q
            .query
            .as_ref()
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty());
        let cat = q
            .category
            .as_ref()
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty() && s != "all");
        let tp_f = q
            .tree_path
            .as_ref()
            .map(|s| s.trim().trim_matches('/').to_lowercase())
            .filter(|s| !s.is_empty() && s != "all");
        let sk_need = q
            .socket_kind
            .as_ref()
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty());
        let tag_needs: Vec<String> = q
            .tags
            .iter()
            .map(|t| t.trim().to_lowercase())
            .filter(|t| !t.is_empty())
            .collect();

        let mut matched: Vec<AssetMeta> = self
            .index
            .values()
            .filter(|a| {
                if let Some(ref c) = cat {
                    let eff_tp = if a.tree_path.is_empty() {
                        a.category.to_lowercase()
                    } else {
                        a.tree_path.to_lowercase()
                    };
                    if a.category.to_lowercase() != *c
                        && !(eff_tp == *c || eff_tp.starts_with(&format!("{}/", c)))
                    {
                        return false;
                    }
                }
                if let Some(ref tp) = tp_f {
                    let eff_tp = if a.tree_path.is_empty() {
                        a.category.to_lowercase()
                    } else {
                        a.tree_path.to_lowercase()
                    };
                    if !(eff_tp == *tp || eff_tp.starts_with(&format!("{}/", tp))) {
                        return false;
                    }
                }
                if q.vanilla_only && !a.required_mods.is_empty() {
                    return false;
                }
                if q.has_sockets && a.sockets.is_empty() {
                    return false;
                }
                if let Some(ref sk) = sk_need
                    && !a.sockets.iter().any(|s| s.kind.to_lowercase() == *sk)
                {
                    return false;
                }
                if let Some([mx, my, mz]) = q.max_size
                    && ((mx > 0 && a.size[0] > mx)
                        || (my > 0 && a.size[1] > my)
                        || (mz > 0 && a.size[2] > mz))
                {
                    return false;
                }
                if let Some([mnx, mny, mnz]) = q.min_size
                    && (a.size[0] < mnx || a.size[1] < mny || a.size[2] < mnz)
                {
                    return false;
                }
                for tn in &tag_needs {
                    if !a
                        .tags
                        .iter()
                        .any(|t| t.to_lowercase() == *tn || t.to_lowercase().contains(tn))
                    {
                        return false;
                    }
                }
                if let Some(ref n) = needle {
                    let in_id = a.id.to_lowercase().contains(n);
                    let in_name = a.name.to_lowercase().contains(n);
                    let in_desc = a.description.to_lowercase().contains(n);
                    let in_cat = a.category.to_lowercase().contains(n);
                    let in_tp = a.tree_path.to_lowercase().contains(n);
                    let in_tags = a.tags.iter().any(|t| t.to_lowercase().contains(n));
                    let in_pal = a
                        .palette_summary
                        .iter()
                        .any(|p| p.to_lowercase().contains(n));
                    if !(in_id || in_name || in_desc || in_cat || in_tp || in_tags || in_pal) {
                        return false;
                    }
                }
                true
            })
            .cloned()
            .collect();

        matched.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| a.id.cmp(&b.id))
        });
        let lim = if q.limit == 0 { 40 } else { q.limit.min(200) };
        matched.into_iter().skip(q.offset).take(lim).collect()
    }

    pub fn get(&self, id_or_name: &str) -> Option<&AssetMeta> {
        let trimmed = id_or_name.trim();
        if let Some(m) = self.index.get(trimmed) {
            return Some(m);
        }
        let sid = sanitize_asset_id(trimmed);
        if let Some(m) = self.index.get(&sid) {
            return Some(m);
        }
        let low = trimmed.to_lowercase();
        self.index.values().find(|m| m.name.to_lowercase() == low)
    }

    pub fn delete(&mut self, id: &str) -> Result<bool, String> {
        let Some(meta) = self.get(id).cloned() else {
            return Ok(false);
        };
        let _ = fs::remove_file(self.litematic_path(&meta.id));
        let _ = fs::remove_file(self.meta_path(&meta.id));
        let _ = fs::remove_file(self.thumb_path(&meta.id));
        self.index.remove(&meta.id);
        Ok(true)
    }

    /// Persist a staged World (normalized to origin `[0, 0, 0]`) as a complete library asset:
    /// `<id>.litematic` + `<id>.meta.json` + `<id>.png` isometric thumbnail.
    pub fn persist_staged_world(
        &mut self,
        staging: &World,
        params: SaveAssetParams,
    ) -> Result<AssetMeta, String> {
        let occ = staging
            .occupied_bounds()
            .ok_or_else(|| "Cannot save empty asset (zero non-air blocks)".to_string())?;
        let [x0, y0, z0, x1, y1, z1] = occ;
        let sw = (x1 - x0 + 1).max(1);
        let sh = (y1 - y0 + 1).max(1);
        let sd = (z1 - z0 + 1).max(1);

        // Collect palette frequency & required mod namespaces
        let mut counts: HashMap<String, usize> = HashMap::new();
        let mut mod_ns: BTreeSet<String> = BTreeSet::new();
        let mut block_count = 0usize;
        for col in staging.chunks.values() {
            for sec in col.sections.values() {
                if sec.non_air == 0 {
                    continue;
                }
                for &id in sec.blocks.iter() {
                    if id == 0 {
                        continue;
                    }
                    block_count += 1;
                    let vis = staging.palette.vis(id);
                    let head = vis.full_spec.split('[').next().unwrap_or(&vis.full_spec);
                    if let Some((ns, _)) = head.split_once(':')
                        && ns != "minecraft"
                    {
                        mod_ns.insert(ns.to_string());
                    }
                    let key = if head.starts_with("minecraft:") {
                        vis.base_name.clone()
                    } else {
                        head.to_string()
                    };
                    *counts.entry(key).or_insert(0) += 1;
                }
            }
        }
        for de in &staging.display_entities {
            if de.kind == "block_display" && !de.block_spec.is_empty() {
                let head = de.block_spec.split('[').next().unwrap_or(&de.block_spec);
                if let Some((ns, _)) = head.split_once(':')
                    && ns != "minecraft"
                {
                    mod_ns.insert(ns.to_string());
                }
            }
        }
        let mut pal_vec: Vec<(String, usize)> = counts.into_iter().collect();
        pal_vec.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let palette_summary: Vec<String> = pal_vec.into_iter().take(12).map(|(k, _)| k).collect();

        let id = match params.id {
            Some(ref s) if !s.trim().is_empty() => sanitize_asset_id(s),
            _ => sanitize_asset_id(&params.name),
        };
        let name = if params.name.trim().is_empty() {
            id.clone()
        } else {
            params.name.trim().to_string()
        };
        let category = normalize_category(&params.category);
        let tree_path = match params.tree_path.as_deref() {
            Some(tp) if !tp.trim().is_empty() => normalize_tree_path(tp, &category),
            _ => {
                if params.category.contains('/') {
                    normalize_tree_path(&params.category, &category)
                } else {
                    category.clone()
                }
            }
        };
        let mut tags: Vec<String> = params
            .tags
            .into_iter()
            .map(|t| t.trim().to_lowercase())
            .filter(|t| !t.is_empty())
            .collect();
        tags.sort();
        tags.dedup();

        let anchor = params.anchor.unwrap_or([sw / 2, 0, sd / 2]);
        let facing = normalize_dir(params.facing.as_deref().unwrap_or("north"));
        let sockets: Vec<AssetSocket> = params
            .sockets
            .into_iter()
            .map(|s| AssetSocket {
                name: if s.name.trim().is_empty() {
                    format!("port_{}", normalize_dir(&s.dir))
                } else {
                    s.name.trim().to_string()
                },
                pos: s.pos,
                dir: normalize_dir(&s.dir),
                kind: s.kind.trim().to_lowercase(),
            })
            .collect();

        // Export lossless .litematic to a temp dir then atomically move/write into library/<id>.litematic
        let tmp_dir = self.library_dir.join("_tmp_export");
        fs::create_dir_all(&tmp_dir)
            .map_err(|e| format!("Create temp library dir failed: {}", e))?;
        let lit_res = export_litematic(
            staging,
            Some([x0, y0, z0, x1, y1, z1]),
            &tmp_dir,
            Some(&id),
            None,
        )?;
        let lit_bytes =
            fs::read(&lit_res.path).map_err(|e| format!("Read staged litematic failed: {}", e))?;
        let _ = fs::remove_file(&lit_res.path);
        let _ = fs::remove_dir(&tmp_dir);
        write_file_atomic(&self.litematic_path(&id), &lit_bytes, false)?;

        // Render and atomically write crisp 256x256 isometric thumbnail PNG
        let thumb_png = render_asset_thumbnail(staging);
        let has_thumb = !thumb_png.is_empty()
            && write_file_atomic(&self.thumb_path(&id), &thumb_png, false).is_ok();

        let now = now_unix();
        let prev_created = self.index.get(&id).map(|m| m.created_at).unwrap_or(now);
        let meta = AssetMeta {
            id: id.clone(),
            name,
            category,
            tree_path,
            tags,
            description: params.description.trim().to_string(),
            size: [sw, sh, sd],
            block_count,
            block_entities_count: staging.block_entities.len(),
            display_entities_count: staging.display_entities.len(),
            anchor,
            facing,
            mc_version: staging.mc_version.as_str().to_string(),
            required_mods: mod_ns.into_iter().collect(),
            palette_summary,
            sockets,
            created_at: prev_created,
            updated_at: now,
            has_thumbnail: has_thumb,
        };
        let meta_json = serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())?;
        write_file_atomic(&self.meta_path(&id), meta_json.as_bytes(), false)?;
        self.index.insert(id, meta.clone());
        Ok(meta)
    }

    /// Extract a 3D bounding box `[x0, y0, z0, x1, y1, z1]` from a live `World` into a self-contained
    /// staged `World` WITHOUT acquiring any `AssetLibrary` lock! Callers can then drop `world.read()`
    /// before taking `library.write()` and calling `persist_staged_world(...)` — eliminating ABBA deadlocks
    /// and keeping disk/thumbnail I/O completely off the world lock.
    pub fn extract_staged_from_world(
        assets_dir: &Path,
        world: &World,
        bounds: [i32; 6],
        mut params: SaveAssetParams,
        mods: Option<&ModRegistry>,
    ) -> Result<(World, SaveAssetParams), String> {
        let xa = bounds[0].min(bounds[3]);
        let xb = bounds[0].max(bounds[3]);
        let ya = bounds[1].min(bounds[4]);
        let yb = bounds[1].max(bounds[4]);
        let za = bounds[2].min(bounds[5]);
        let zb = bounds[2].max(bounds[5]);
        let vol = ((xb as i64) - (xa as i64) + 1)
            .saturating_mul((yb as i64) - (ya as i64) + 1)
            .saturating_mul((zb as i64) - (za as i64) + 1);
        if vol <= 0 || vol > 4_000_000 {
            return Err(format!(
                "Asset selection volume invalid or too large ({} voxels; max 4M)",
                vol
            ));
        }

        // Compute tight occupied sub-box if trim_air is enabled
        let (tx0, ty0, tz0, tx1, ty1, tz1) = if params.trim_air {
            let mut mnx = i32::MAX;
            let mut mny = i32::MAX;
            let mut mnz = i32::MAX;
            let mut mxx = i32::MIN;
            let mut mxy = i32::MIN;
            let mut mxz = i32::MIN;
            for y in ya..=yb {
                for z in za..=zb {
                    for x in xa..=xb {
                        if world.get_id(x, y, z) != 0 {
                            mnx = mnx.min(x);
                            mny = mny.min(y);
                            mnz = mnz.min(z);
                            mxx = mxx.max(x);
                            mxy = mxy.max(y);
                            mxz = mxz.max(z);
                        }
                    }
                }
            }
            if mnx > mxx {
                return Err("No non-air blocks found in the specified bounds".to_string());
            }
            (mnx, mny, mnz, mxx, mxy, mxz)
        } else {
            (xa, ya, za, xb, yb, zb)
        };

        // Shift user-specified local anchor/sockets if trimming moved the origin
        let dx_trim = tx0 - xa;
        let dy_trim = ty0 - ya;
        let dz_trim = tz0 - za;
        if let Some(ref mut anc) = params.anchor {
            anc[0] = (anc[0] - dx_trim).clamp(0, tx1 - tx0);
            anc[1] = (anc[1] - dy_trim).clamp(0, ty1 - ty0);
            anc[2] = (anc[2] - dz_trim).clamp(0, tz1 - tz0);
        }
        for s in &mut params.sockets {
            s.pos[0] -= dx_trim;
            s.pos[1] -= dy_trim;
            s.pos[2] -= dz_trim;
        }

        let mut staging = World::new(assets_dir);
        staging.mc_version = world.mc_version;
        staging.palette.target_version = world.mc_version;
        staging.mod_loader = world.mod_loader.clone();
        if let Some(reg) = mods {
            staging.palette.sync_from_mods(reg);
        }
        let mut id_cache: HashMap<u16, u16> = HashMap::new();
        for y in ty0..=ty1 {
            for z in tz0..=tz1 {
                for x in tx0..=tx1 {
                    let old_id = world.get_id(x, y, z);
                    if old_id == 0 {
                        continue;
                    }
                    let sid = *id_cache.entry(old_id).or_insert_with(|| {
                        let spec = &world.palette.vis(old_id).full_spec;
                        staging.palette.get_or_insert(spec)
                    });
                    staging.set_id(x - tx0, y - ty0, z - tz0, sid);
                }
            }
        }
        for (&(bx, by, bz), be) in &world.block_entities {
            if bx >= tx0 && bx <= tx1 && by >= ty0 && by <= ty1 && bz >= tz0 && bz <= tz1 {
                staging.set_block_entity(bx - tx0, by - ty0, bz - tz0, be.clone());
            }
        }
        for de in &world.display_entities {
            if de.pos[0] >= tx0 as f64 - 0.5
                && de.pos[0] <= tx1 as f64 + 1.5
                && de.pos[1] >= ty0 as f64 - 0.5
                && de.pos[1] <= ty1 as f64 + 1.5
                && de.pos[2] >= tz0 as f64 - 0.5
                && de.pos[2] <= tz1 as f64 + 1.5
            {
                let mut rel = de.clone();
                rel.pos = [
                    de.pos[0] - tx0 as f64,
                    de.pos[1] - ty0 as f64,
                    de.pos[2] - tz0 as f64,
                ];
                if rel.kind == "block_display" && !rel.block_spec.is_empty() {
                    let _ = staging.palette.get_or_insert(&rel.block_spec);
                }
                staging.display_entities.push(rel);
            }
        }

        Ok((staging, params))
    }

    /// Save a 3D bounding box `[x0, y0, z0, x1, y1, z1]` directly from a live `World` into the persistent library!
    pub fn save_from_world(
        &mut self,
        world: &World,
        bounds: [i32; 6],
        params: SaveAssetParams,
        mods: Option<&ModRegistry>,
    ) -> Result<AssetMeta, String> {
        let (staging, staged_params) =
            Self::extract_staged_from_world(&self.assets_dir, world, bounds, params, mods)?;
        self.persist_staged_world(&staging, staged_params)
    }

    /// Import raw schematic bytes (`.litematic` / `.schem` / `.schematic` / `.nbt`) into the persistent asset library!
    pub fn import_schematic_bytes_as_asset(
        &mut self,
        raw_bytes: &[u8],
        source_name: &str,
        mut params: SaveAssetParams,
        mods: Option<&ModRegistry>,
    ) -> Result<AssetMeta, String> {
        let mut staging = World::new(&self.assets_dir);
        if let Some(reg) = mods {
            staging.palette.sync_from_mods(reg);
        }
        let opts = ImportOptions {
            offset: [0, 0, 0],
            rotate_y: 0,
            mirror_x: false,
            mirror_z: false,
            skip_air: true,
            clear_first: false,
            crop: None,
            region: None,
        };
        import_schematic_bytes(&mut staging, raw_bytes, source_name, &opts)?;
        if params.name.trim().is_empty() {
            params.name = Path::new(source_name)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("asset")
                .to_string();
        }
        self.persist_staged_world(&staging, params)
    }

    /// Import a single schematic file OR recursively import a directory of schematics into the library!
    pub fn import_from_path(
        &mut self,
        src_path: &Path,
        base_params: SaveAssetParams,
        mods: Option<&ModRegistry>,
    ) -> Result<Vec<AssetMeta>, String> {
        if !src_path.exists() {
            return Err(format!(
                "Asset source path does not exist: {}",
                src_path.display()
            ));
        }
        if src_path.is_file() {
            let ext = src_path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_lowercase();
            let raw = fs::read(src_path).map_err(|e| format!("Read file failed: {}", e))?;
            if ext == "zip" {
                return self.import_pack_zip(&raw, mods);
            }
            let fname = src_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("asset.litematic");
            let meta = self.import_schematic_bytes_as_asset(&raw, fname, base_params, mods)?;
            return Ok(vec![meta]);
        }

        // Directory recursive scan — folder hierarchy acts as multi-level `tree_path` when base_params.tree_path is omitted!
        let mut imported = Vec::new();
        let base_tp = base_params
            .tree_path
            .as_deref()
            .map(|s| normalize_tree_path(s, ""))
            .filter(|s| !s.is_empty());
        let mut stack = vec![(
            src_path.to_path_buf(),
            base_params.category.clone(),
            base_tp,
        )];
        while let Some((dir, cat_hint, tp_hint)) = stack.pop() {
            let Ok(rd) = fs::read_dir(&dir) else { continue };
            for ent in rd.flatten() {
                let p = ent.path();
                if p.is_dir() {
                    let folder = p
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("imported")
                        .to_string();
                    let sub_cat = if cat_hint.is_empty() {
                        folder.clone()
                    } else {
                        cat_hint.clone()
                    };
                    let sub_tp = match &tp_hint {
                        Some(base) => Some(normalize_tree_path(
                            &format!("{}/{}", base, folder),
                            "imported",
                        )),
                        None => Some(normalize_tree_path(&folder, "imported")),
                    };
                    stack.push((p, sub_cat, sub_tp));
                } else if p.is_file() {
                    let ext = p
                        .extension()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_lowercase();
                    if matches!(ext.as_str(), "litematic" | "schem" | "schematic" | "nbt")
                        && let Ok(raw) = fs::read(&p)
                    {
                        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("asset");
                        let fname = p
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("asset.litematic");
                        let mut pr = SaveAssetParams {
                            id: None,
                            name: stem.to_string(),
                            category: if cat_hint.is_empty() {
                                "imported".to_string()
                            } else {
                                cat_hint.clone()
                            },
                            tree_path: tp_hint.clone(),
                            tags: base_params.tags.clone(),
                            description: base_params.description.clone(),
                            anchor: None,
                            facing: base_params.facing.clone(),
                            sockets: Vec::new(),
                            trim_air: true,
                        };
                        if !pr.category.is_empty() {
                            pr.tags.push(pr.category.clone());
                        }
                        if let Ok(m) = self.import_schematic_bytes_as_asset(&raw, fname, pr, mods) {
                            imported.push(m);
                        }
                    }
                }
            }
        }
        if imported.is_empty() {
            return Err(format!(
                "No .litematic/.schem/.schematic/.nbt files found under {}",
                src_path.display()
            ));
        }
        Ok(imported)
    }

    /// Generate a numbered 2x2 or 3x3 visual Contact Sheet PNG of up to 9 assets so multimodal AI can pick visually!
    pub fn render_contact_sheet(&self, ids: &[String]) -> Result<(Vec<u8>, Vec<Value>), String> {
        let mut chosen: Vec<&AssetMeta> = Vec::new();
        for id in ids.iter().take(9) {
            if let Some(m) = self.get(id) {
                chosen.push(m);
            }
        }
        if chosen.is_empty() {
            return Err("No matching assets found for preview contact sheet".to_string());
        }
        let cols: u32 = if chosen.len() <= 1 {
            1
        } else if chosen.len() <= 4 {
            2
        } else {
            3
        };
        let rows: u32 = (chosen.len() as u32).div_ceil(cols);
        let cell: u32 = 256;
        let pad: u32 = 8;
        let out_w = cols * cell + (cols + 1) * pad;
        let out_h = rows * cell + (rows + 1) * pad;
        let mut canvas: ImageBuffer<Rgba<u8>, Vec<u8>> =
            ImageBuffer::from_pixel(out_w, out_h, Rgba([16, 19, 24, 255]));
        let mut legend = Vec::new();

        for (i, meta) in chosen.iter().enumerate() {
            let gx = (i as u32) % cols;
            let gy = (i as u32) / cols;
            let ox = pad + gx * (cell + pad);
            let oy = pad + gy * (cell + pad);

            if let Ok(png_bytes) = fs::read(self.thumb_path(&meta.id))
                && let Ok(dyn_im) = crate::io_guard::decode_image_texture(&png_bytes)
            {
                let rgba = dyn_im
                    .resize_exact(cell, cell, image::imageops::FilterType::Triangle)
                    .to_rgba8();
                for py in 0..cell {
                    for px in 0..cell {
                        canvas.put_pixel(ox + px, oy + py, *rgba.get_pixel(px, py));
                    }
                }
            }
            // Draw crisp high-contrast corner index badge (#1..#9)
            for by in 6..34u32 {
                for bx in 6..52u32 {
                    canvas.put_pixel(ox + bx, oy + by, Rgba([10, 12, 16, 225]));
                }
            }
            let num_ch = char::from_digit((i + 1) as u32, 10).unwrap_or('?');
            draw_digit_5x7(
                &mut canvas,
                ox + 12,
                oy + 11,
                '#',
                2,
                Rgba([56, 189, 248, 255]),
            );
            draw_digit_5x7(
                &mut canvas,
                ox + 28,
                oy + 11,
                num_ch,
                2,
                Rgba([255, 255, 255, 255]),
            );

            legend.push(json!({
                "index": i + 1,
                "id": meta.id,
                "name": meta.name,
                "category": meta.category,
                "size": meta.size,
                "tags": meta.tags,
                "sockets": meta.sockets.len(),
                "required_mods": meta.required_mods,
            }));
        }

        let mut out = Cursor::new(Vec::new());
        canvas
            .write_to(&mut out, image::ImageFormat::Png)
            .map_err(|e| format!("Encode contact sheet failed: {}", e))?;
        Ok((out.into_inner(), legend))
    }

    /// Load a library asset into a compact staged `World` for pasting/snapping/scattering.
    pub(super) fn load_asset_staging(&self, meta: &AssetMeta) -> Result<World, String> {
        let bytes = fs::read(self.litematic_path(&meta.id))
            .map_err(|e| format!("Failed to read asset '{}' payload: {}", meta.id, e))?;
        let mut staging = World::new(&self.assets_dir);
        let opts = ImportOptions {
            offset: [0, 0, 0],
            rotate_y: 0,
            mirror_x: false,
            mirror_z: false,
            skip_air: true,
            clear_first: false,
            crop: None,
            region: None,
        };
        import_schematic_bytes(&mut staging, &bytes, &meta.id, &opts)?;
        Ok(staging)
    }
}
