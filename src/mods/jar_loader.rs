use super::*;

impl ModRegistry {
    pub(super) fn ingest_jar_internal(
        &mut self,
        bytes: &[u8],
        filename: &str,
    ) -> Result<(LoadedModInfo, usize, usize, usize, Vec<Value>), String> {
        let mut zf = ZipArchive::new(Cursor::new(bytes))
            .map_err(|e| format!("无效的 .jar/.zip 模组文件 ({}): {}", filename, e))?;

        let mut mod_id: Option<String> = None;
        let mut mod_name: Option<String> = None;
        let mut mod_ver: Option<String> = None;
        let mut loader = "resource".to_string();
        let mut loaders_seen: BTreeSet<String> = BTreeSet::new();
        let mut mc_ver_range = String::new();
        let mut nested_jars: Vec<(String, Vec<u8>)> = Vec::new();

        // Indexed mod assets (non-minecraft namespaces)
        let mut blockstate_files: Vec<(String, String, Vec<u8>)> = Vec::new(); // (ns, local_block, json_bytes)
        let mut model_files: HashMap<String, Value> = HashMap::new(); // "ns:block/foo" -> json
        let mut tex_files: HashMap<String, Vec<u8>> = HashMap::new(); // "ns:block/foo" or "ns:models/foo" -> png bytes
        let mut tex_mcmeta: HashMap<String, Vec<u8>> = HashMap::new(); // "ns:block/foo" -> raw .png.mcmeta bytes
        let mut lang_en: HashMap<String, String> = HashMap::new();
        let mut lang_zh: HashMap<String, String> = HashMap::new();
        let mut block_tags: HashMap<String, BTreeSet<String>> = HashMap::new(); // "ns:block" -> tags
        let mut block_emissive_hint: HashSet<String> = HashSet::new(); // "ns:block" -> light > 0
        let mut namespaces_seen: BTreeSet<String> = BTreeSet::new();
        let mut zip_total_bytes: u64 = 0;

        for i in 0..zf.len() {
            let mut file = match zf.by_index(i) {
                Ok(f) => f,
                Err(_) => continue,
            };
            if file.is_dir() {
                continue;
            }
            let Ok(name) = crate::io_guard::zip_entry_name(&file) else {
                continue;
            };
            let name = name.replace('\\', "/");

            // 1. Mod metadata discovery (Fabric / Quilt / NeoForge / Forge across MC 1.20.1, 1.21.1, 1.21.11!)
            if name == "fabric.mod.json" {
                if let Ok(s) = crate::io_guard::read_zip_entry_string_bounded(
                    &mut file,
                    4 * 1024 * 1024,
                    &mut zip_total_bytes,
                    crate::io_guard::MAX_ZIP_TOTAL_BYTES,
                ) && let Ok(v) = serde_json::from_str::<Value>(&s)
                {
                    loaders_seen.insert("fabric".into());
                    if loader == "resource" {
                        loader = "fabric".into();
                    }
                    if mod_id.is_none()
                        && let Some(id) = v.get("id").and_then(|x| x.as_str())
                    {
                        mod_id = Some(id.to_lowercase());
                    }
                    if mod_name.is_none()
                        && let Some(nm) = v.get("name").and_then(|x| x.as_str())
                    {
                        mod_name = Some(nm.to_string());
                    }
                    if mod_ver.is_none()
                        && let Some(vr) = v.get("version").and_then(|x| x.as_str())
                    {
                        mod_ver = Some(vr.to_string());
                    }
                    if mc_ver_range.is_empty()
                        && let Some(dep_mc) = v.get("depends").and_then(|d| d.get("minecraft"))
                    {
                        if let Some(ms) = dep_mc.as_str() {
                            mc_ver_range = ms.to_string();
                        } else if let Some(arr) = dep_mc.as_array() {
                            let joined: Vec<&str> = arr.iter().filter_map(|x| x.as_str()).collect();
                            mc_ver_range = joined.join(" ");
                        }
                    }
                }
                continue;
            }
            if name == "quilt.mod.json" {
                if let Ok(s) = crate::io_guard::read_zip_entry_string_bounded(
                    &mut file,
                    4 * 1024 * 1024,
                    &mut zip_total_bytes,
                    crate::io_guard::MAX_ZIP_TOTAL_BYTES,
                ) && let Ok(v) = serde_json::from_str::<Value>(&s)
                {
                    loaders_seen.insert("quilt".into());
                    if loader == "resource" {
                        loader = "quilt".into();
                    }
                    if let Some(ql) = v.get("quilt_loader") {
                        if mod_id.is_none() {
                            mod_id = ql
                                .get("id")
                                .and_then(|x| x.as_str())
                                .map(|x| x.to_lowercase());
                        }
                        if mod_ver.is_none() {
                            mod_ver = ql
                                .get("version")
                                .and_then(|x| x.as_str())
                                .map(|x| x.to_string());
                        }
                        if mod_name.is_none() {
                            mod_name = ql
                                .get("metadata")
                                .and_then(|m| m.get("name"))
                                .and_then(|x| x.as_str())
                                .map(|x| x.to_string());
                        }
                    }
                }
                continue;
            }
            if name == "META-INF/neoforge.mods.toml" || name == "META-INF/mods.toml" {
                if let Ok(s) = crate::io_guard::read_zip_entry_string_bounded(
                    &mut file,
                    4 * 1024 * 1024,
                    &mut zip_total_bytes,
                    crate::io_guard::MAX_ZIP_TOTAL_BYTES,
                ) {
                    let (id, nm, vr, ld, mcr) = parse_mods_toml_meta(&s, name.contains("neoforge"));
                    loaders_seen.insert(ld.clone());
                    if loader == "resource" || ld == "neoforge" {
                        loader = ld;
                    }
                    if mod_id.is_none() && id.is_some() {
                        mod_id = id.map(|x| x.to_lowercase());
                    }
                    if mod_name.is_none() && nm.is_some() {
                        mod_name = nm;
                    }
                    if mod_ver.is_none() && vr.is_some() {
                        mod_ver = vr;
                    }
                    if mc_ver_range.is_empty()
                        && let Some(r) = mcr
                    {
                        mc_ver_range = r;
                    }
                }
                continue;
            }
            // Capture small Jar-in-Jar candidates (Forge/NeoForge/Fabric multiloader wrappers) just in case top-level has 0 blockstates
            if (name.starts_with("META-INF/jars/") || name.starts_with("META-INF/jarjar/"))
                && name.ends_with(".jar")
            {
                if let Ok(buf) = crate::io_guard::read_zip_entry_bounded(
                    &mut file,
                    crate::io_guard::MAX_ZIP_ENTRY_BYTES,
                    &mut zip_total_bytes,
                    crate::io_guard::MAX_ZIP_TOTAL_BYTES,
                ) {
                    nested_jars.push((name, buf));
                }
                continue;
            }

            // 2. Standard Minecraft data tags (`data/<ns>/tags/block(s)/<tag>.json`)
            if name.starts_with("data/")
                && name.ends_with(".json")
                && (name.contains("/tags/block/") || name.contains("/tags/blocks/"))
            {
                let tag_name = Path::new(&name)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                if !tag_name.is_empty()
                    && let Ok(s) = crate::io_guard::read_zip_entry_string_bounded(
                        &mut file,
                        4 * 1024 * 1024,
                        &mut zip_total_bytes,
                        crate::io_guard::MAX_ZIP_TOTAL_BYTES,
                    )
                    && let Ok(v) = serde_json::from_str::<Value>(&s)
                    && let Some(arr) = v.get("values").and_then(|x| x.as_array())
                {
                    for item in arr {
                        let id_s = item
                            .as_str()
                            .or_else(|| item.get("id").and_then(|x| x.as_str()))
                            .unwrap_or("");
                        if id_s.contains(':')
                            && !id_s.starts_with('#')
                            && !id_s.starts_with("minecraft:")
                        {
                            block_tags
                                .entry(id_s.to_lowercase())
                                .or_default()
                                .insert(tag_name.clone());
                        }
                    }
                }
                continue;
            }

            if !name.starts_with("assets/") {
                continue;
            }
            let rest = &name["assets/".len()..];
            let slash = match rest.find('/') {
                Some(idx) => idx,
                None => continue,
            };
            let ns = &rest[..slash];
            if ns.is_empty() || ns == "minecraft" || ns == "realms" {
                continue;
            }
            let sub = &rest[slash + 1..];

            // 3. Language files (`lang/en_us.json`, `lang/zh_cn.json`)
            if sub == "lang/en_us.json" || sub == "lang/zh_cn.json" {
                if let Ok(s) = crate::io_guard::read_zip_entry_string_bounded(
                    &mut file,
                    16 * 1024 * 1024,
                    &mut zip_total_bytes,
                    crate::io_guard::MAX_ZIP_TOTAL_BYTES,
                ) && let Ok(map) = serde_json::from_str::<HashMap<String, Value>>(&s)
                {
                    let dst = if sub.ends_with("zh_cn.json") {
                        &mut lang_zh
                    } else {
                        &mut lang_en
                    };
                    for (k, v) in map {
                        if let Some(st) = v.as_str() {
                            dst.insert(k, st.to_string());
                        }
                    }
                }
                continue;
            }

            // 4. Blockstates (`assets/<ns>/blockstates/<block>.json`)
            if let Some(bs_rel) = sub
                .strip_prefix("blockstates/")
                .and_then(|s| s.strip_suffix(".json"))
            {
                if let Ok(buf) = crate::io_guard::read_zip_entry_bounded(
                    &mut file,
                    4 * 1024 * 1024,
                    &mut zip_total_bytes,
                    crate::io_guard::MAX_ZIP_TOTAL_BYTES,
                ) {
                    namespaces_seen.insert(ns.to_lowercase());
                    blockstate_files.push((ns.to_lowercase(), bs_rel.to_lowercase(), buf));
                }
                continue;
            }

            // 5. Block models (`assets/<ns>/models/<path>.json`)
            if let Some(m_rel) = sub
                .strip_prefix("models/")
                .and_then(|s| s.strip_suffix(".json"))
            {
                if let Ok(s) = crate::io_guard::read_zip_entry_string_bounded(
                    &mut file,
                    4 * 1024 * 1024,
                    &mut zip_total_bytes,
                    crate::io_guard::MAX_ZIP_TOTAL_BYTES,
                ) && let Ok(v) = serde_json::from_str::<Value>(&s)
                {
                    model_files
                        .insert(format!("{}:{}", ns.to_lowercase(), m_rel.to_lowercase()), v);
                }
                continue;
            }

            // 6. Block, item & custom-model PNG textures (`assets/<ns>/textures/<path>.png` + `.png.mcmeta`)
            if let Some(m_rel) = sub
                .strip_prefix("textures/")
                .and_then(|s| s.strip_suffix(".png.mcmeta"))
            {
                if let Ok(mbuf) = crate::io_guard::read_zip_entry_bounded(
                    &mut file,
                    1024 * 1024,
                    &mut zip_total_bytes,
                    crate::io_guard::MAX_ZIP_TOTAL_BYTES,
                ) {
                    tex_mcmeta.insert(
                        format!("{}:{}", ns.to_lowercase(), m_rel.to_lowercase()),
                        mbuf,
                    );
                }
                continue;
            }
            if let Some(t_rel) = sub
                .strip_prefix("textures/")
                .and_then(|s| s.strip_suffix(".png"))
            {
                let low = t_rel.to_lowercase();
                let skip = low.starts_with("gui/")
                    || low.starts_with("font/")
                    || low.starts_with("mob_effect/")
                    || low.starts_with("particle/")
                    || low.starts_with("colormap/")
                    || low.starts_with("environment/")
                    || low.starts_with("map/")
                    || low.starts_with("painting/")
                    || low.starts_with("trims/");
                if !skip
                    && let Ok(buf) = crate::io_guard::read_zip_entry_bounded(
                        &mut file,
                        8 * 1024 * 1024,
                        &mut zip_total_bytes,
                        crate::io_guard::MAX_ZIP_TOTAL_BYTES,
                    )
                {
                    tex_files.insert(format!("{}:{}", ns.to_lowercase(), low), buf);
                }
                continue;
            }

            // 7. Custom descriptor JSONs (e.g. Decocraft `lighting.json`, `medieval.json`, `shops.json`, `beds.json`)
            if !sub.contains('/')
                && sub.ends_with(".json")
                && sub != "groups.json"
                && sub != "bbs.json"
                && sub != "sounds.json"
                && let Ok(s) = crate::io_guard::read_zip_entry_string_bounded(
                    &mut file,
                    8 * 1024 * 1024,
                    &mut zip_total_bytes,
                    crate::io_guard::MAX_ZIP_TOTAL_BYTES,
                )
                && let Ok(v) = serde_json::from_str::<Value>(&s)
                && let Some(arr) = v.get("models").and_then(|x| x.as_array())
            {
                let file_cat = sub.trim_end_matches(".json").to_lowercase();
                for item in arr {
                    let ref_name = item
                        .get("decoref")
                        .or_else(|| item.get("model"))
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_lowercase();
                    if ref_name.is_empty() {
                        continue;
                    }
                    let full_id = format!("{}:{}", ns.to_lowercase(), ref_name);
                    let tabs = item
                        .get("tabs")
                        .and_then(|x| x.as_str())
                        .unwrap_or(&file_cat);
                    for tab in tabs.split([',', ' ']).filter(|x| !x.is_empty()) {
                        block_tags
                            .entry(full_id.clone())
                            .or_default()
                            .insert(tab.to_lowercase());
                    }
                    if item
                        .get("script")
                        .and_then(|sc| sc.get("light"))
                        .and_then(|l| l.as_i64())
                        .unwrap_or(0)
                        > 0
                    {
                        block_emissive_hint.insert(full_id);
                    }
                }
            }
        }

        if blockstate_files.is_empty() {
            // Fallback for Forge/NeoForge/Fabric Jar-in-Jar wrapper jars: inspect nested jars if present!
            for (nj_name, nj_bytes) in nested_jars {
                if let Ok(res) = self.ingest_jar_internal(&nj_bytes, &nj_name) {
                    return Ok(res);
                }
            }
            return Err(format!(
                "模组 {} 中未发现任何 `assets/<namespace>/blockstates/*.json` 方块定义（可能是纯客户端优化/前置库模组）",
                filename
            ));
        }

        // Deterministic sort so tile allocation & IDs stay 100% reproducible!
        blockstate_files.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

        let final_mod_id = mod_id
            .or_else(|| namespaces_seen.iter().next().cloned())
            .unwrap_or_else(|| "custom_mod".to_string());
        let final_mod_name = mod_name.unwrap_or_else(|| prettify_id(&final_mod_id));
        let final_mod_ver = mod_ver.unwrap_or_else(|| "1.0".to_string());

        // Phase A: Resolve each block's properties, shape, 3D model geometry, and ALL referenced texture keys in parallel!
        struct ResolvedBlockPlan {
            full_id: String,
            ns: String,
            local: String,
            en_name: String,
            zh_name: String,
            shape_hint: String,
            categories: Vec<String>,
            properties: BTreeMap<String, Vec<String>>,
            top_tex: Option<String>,
            side_tex: Option<String>,
            bot_tex: Option<String>,
            is_icon_tex: bool,
            emissive_hint: bool,
            bs_plan: Option<crate::mod_models::RawBlockstatePlan>,
            raw_models: Vec<Option<crate::mod_models::RawModel>>,
            unsupported_syntax_notes: Vec<String>,
        }

        type ResolvedModelTex = (
            Option<String>,
            Option<String>,
            Option<String>,
            Vec<String>,
            bool,
            Option<String>,
        );
        let resolve_model_tex = |start_ns: &str, start_path: &str| -> ResolvedModelTex {
            let mut merged: HashMap<String, String> = HashMap::new();
            let mut parents: Vec<String> = Vec::new();
            let mut cur = format!("{}:{}", start_ns, start_path);
            let mut custom_loader = false;
            let mut unsupported_loader: Option<String> = None;
            let mut material_ref: Option<String> = None;

            for _ in 0..8 {
                let mval = match model_files.get(&cur) {
                    Some(v) => v,
                    None => break,
                };
                if let Some(ldr) = mval.get("loader").and_then(|x| x.as_str()) {
                    // Forge/NeoForge composite models carry sub-model textures inside `children`!
                    if ldr.contains("composite") {
                        if let Some(children) = mval.get("children").and_then(|x| x.as_object()) {
                            for child in children.values() {
                                if let Some(txs) = child.get("textures").and_then(|x| x.as_object())
                                {
                                    for (k, v) in txs {
                                        if let Some(vs) = v.as_str() {
                                            merged
                                                .entry(k.clone())
                                                .or_insert_with(|| vs.to_string());
                                        }
                                    }
                                }
                            }
                        }
                    } else if ldr.eq_ignore_ascii_case("minecraft:elements")
                        || ldr.eq_ignore_ascii_case("framework:open_model")
                        || mval.get("elements").and_then(|v| v.as_array()).is_some()
                        || mval.get("components").and_then(|v| v.as_array()).is_some()
                    {
                        // Supported JSON element/component loaders (`minecraft:elements`, MrCrayfish `framework:open_model`, etc.)
                    } else {
                        custom_loader = true;
                        if unsupported_loader.is_none() {
                            unsupported_loader = Some(ldr.to_string());
                        }
                    }
                }
                if material_ref.is_none()
                    && let Some(mat) = mval.get("material").and_then(|x| x.as_str())
                {
                    let (mns, mp) = normalize_res_loc(mat, start_ns);
                    material_ref = Some(format!("{}:{}", mns, mp));
                }
                if let Some(txs) = mval.get("textures").and_then(|x| x.as_object()) {
                    for (k, v) in txs {
                        if let Some(vs) = v.as_str() {
                            merged.entry(k.clone()).or_insert_with(|| vs.to_string());
                        }
                    }
                }
                match mval.get("parent").and_then(|x| x.as_str()) {
                    Some(par) => {
                        parents.push(par.to_string());
                        let par_tr = par.trim();
                        let (pns, pp) = if par_tr.contains(':') {
                            normalize_res_loc(par_tr, start_ns)
                        } else {
                            let mod_cand = format!("{}:{}", start_ns, par_tr.to_lowercase());
                            if model_files.contains_key(&mod_cand) {
                                (start_ns.to_lowercase(), par_tr.to_lowercase())
                            } else {
                                ("minecraft".to_string(), par_tr.to_lowercase())
                            }
                        };
                        if pns == "minecraft" {
                            break;
                        }
                        cur = format!("{}:{}", pns, pp);
                    }
                    None => break,
                }
            }

            // Dereference "#alias" chains cleanly
            let deref = |key: &str| -> Option<String> {
                let mut cur_v = merged.get(key)?.clone();
                for _ in 0..6 {
                    if let Some(alias) = cur_v.strip_prefix('#') {
                        cur_v = merged.get(alias)?.clone();
                    } else {
                        break;
                    }
                }
                if cur_v.starts_with('#') {
                    return None;
                }
                let (tns, tp) = normalize_res_loc(&cur_v, start_ns);
                Some(format!("{}:{}", tns, tp))
            };

            if custom_loader {
                // For Decocraft / custom 3D prop loaders, `"material"` holds the real texture (NOT dummy texture0=dirt!)
                if let Some(mref) = material_ref {
                    return (
                        Some(mref.clone()),
                        Some(mref.clone()),
                        Some(mref),
                        parents,
                        true,
                        unsupported_loader,
                    );
                }
            }

            let pick = |keys: &[&str]| -> Option<String> {
                for &k in keys {
                    if let Some(r) = deref(k) {
                        return Some(r);
                    }
                }
                for k in merged.keys() {
                    if k != "particle"
                        && let Some(r) = deref(k)
                    {
                        return Some(r);
                    }
                }
                deref("particle")
            };

            let top = pick(&[
                "top", "end", "up", "all", "wall", "texture", "planks", "wool", "log", "cross",
                "plant",
            ]);
            let side = pick(&[
                "side", "front", "north", "all", "wall", "texture", "planks", "wool", "log",
                "cross", "plant",
            ]);
            let bot = pick(&[
                "bottom", "end", "down", "top", "all", "wall", "texture", "planks", "wool", "log",
                "cross", "plant",
            ]);
            (top, side, bot, parents, custom_loader, unsupported_loader)
        };

        let plans: Vec<ResolvedBlockPlan> = blockstate_files
            .par_iter()
            .map(|(ns, local, bs_bytes)| {
                let full_id = format!("{}:{}", ns, local);
                let mut unsupported_syntax_notes: Vec<String> = Vec::new();
                let bs_val = serde_json::from_slice::<Value>(bs_bytes).ok();
                if let Some(ref bv) = bs_val {
                    if bv.get("variants").is_none() && bv.get("multipart").is_none() {
                        unsupported_syntax_notes
                            .push(format!("{} (unsupported blockstate schema)", full_id));
                    }
                } else {
                    unsupported_syntax_notes.push(format!("{} (invalid blockstate JSON)", full_id));
                }
                let (mut props, mut model_ref) = bs_val
                    .as_ref()
                    .map(|v| parse_blockstate_json(v, ns))
                    .unwrap_or_default();
                let mut bs_plan = bs_val
                    .as_ref()
                    .and_then(|v| crate::mod_models::parse_blockstate_plan(v, ns));
                if let Some(ref mut plan) = bs_plan {
                    crate::mod_models::augment_dynamic_pipe_plan(
                        ns,
                        local,
                        &mut props,
                        plan,
                        &model_files,
                    );
                    if let Some(copycat_ref) = crate::mod_models::augment_copycat_plan(
                        ns,
                        local,
                        &mut props,
                        plan,
                        &model_files,
                    ) {
                        model_ref = Some(copycat_ref);
                    }
                }
                let raw_models: Vec<Option<crate::mod_models::RawModel>> = match &bs_plan {
                    Some(plan) => plan
                        .model_locs
                        .iter()
                        .map(|(mns, mp)| {
                            crate::mod_models::resolve_raw_model(mns, mp, &model_files)
                        })
                        .collect(),
                    None => Vec::new(),
                };

                let (mut top_t, mut side_t, mut bot_t, parents, custom_3d, unsupported_loader) =
                    match model_ref {
                        Some((mns, mp)) => resolve_model_tex(&mns, &mp),
                        None => (None, None, None, Vec::new(), false, None),
                    };
                if let Some(ldr) = unsupported_loader {
                    unsupported_syntax_notes.push(format!("{} (loader: {})", full_id, ldr));
                }

                // For custom 3D prop loaders (like Decocraft bbmodel), prefer crisp `textures/item/<local>.png` preview icon!
                let mut is_icon = false;
                let item_key = format!("{}:item/{}", ns, local);
                let blk_key = format!("{}:block/{}", ns, local);
                if custom_3d && tex_files.contains_key(&item_key) {
                    top_t = Some(item_key.clone());
                    side_t = Some(item_key.clone());
                    bot_t = Some(item_key);
                    is_icon = true;
                } else if side_t.is_none() {
                    if tex_files.contains_key(&blk_key) {
                        top_t = Some(blk_key.clone());
                        side_t = Some(blk_key.clone());
                        bot_t = Some(blk_key);
                    } else if tex_files.contains_key(&item_key) {
                        top_t = Some(item_key.clone());
                        side_t = Some(item_key.clone());
                        bot_t = Some(item_key);
                        is_icon = true;
                    }
                }

                let lang_key_b = format!("block.{}.{}", ns, local);
                let lang_key_i = format!("item.{}.{}", ns, local);
                let en_name = lang_en
                    .get(&lang_key_b)
                    .or_else(|| lang_en.get(&lang_key_i))
                    .cloned()
                    .unwrap_or_else(|| prettify_id(local));
                let zh_name = lang_zh
                    .get(&lang_key_b)
                    .or_else(|| lang_zh.get(&lang_key_i))
                    .cloned()
                    .unwrap_or_default();

                let shape_hint = infer_shape_hint(local, &parents, &props, custom_3d && is_icon);
                let mut cats: Vec<String> = block_tags
                    .get(&full_id)
                    .map(|s| s.iter().cloned().collect())
                    .unwrap_or_default();
                if custom_3d && !cats.iter().any(|c| c == "decor") {
                    cats.push("decor".into());
                }

                let emissive_hint = block_emissive_hint.contains(&full_id)
                    || local.contains("lamp")
                    || local.contains("lantern")
                    || local.contains("chandelier")
                    || local.contains("glow")
                    || local.contains("neon")
                    || local.contains("candle")
                    || local.contains("torch")
                    || local.contains("light")
                    || local.contains("fire")
                    || local.contains("magma");

                ResolvedBlockPlan {
                    full_id,
                    ns: ns.clone(),
                    local: local.clone(),
                    en_name,
                    zh_name,
                    shape_hint,
                    categories: cats,
                    properties: props,
                    top_tex: top_t,
                    side_tex: side_t,
                    bot_tex: bot_t,
                    is_icon_tex: is_icon,
                    emissive_hint,
                    bs_plan,
                    raw_models,
                    unsupported_syntax_notes,
                }
            })
            .collect();

        // Phase B: Collect ALL unique needed mod texture keys (top/side/bottom + EVERY 3D element face!) and decode in PARALLEL!
        let mut needed_tex: BTreeMap<String, bool> = BTreeMap::new(); // tex_key -> is_icon
        for p in &plans {
            for tk in [&p.top_tex, &p.side_tex, &p.bot_tex].into_iter().flatten() {
                if !tk.starts_with("minecraft:")
                    && !self.tex_key_to_tile.contains_key(tk)
                    && tex_files.contains_key(tk)
                {
                    needed_tex.entry(tk.clone()).or_insert(p.is_icon_tex);
                }
            }
            for rm in p.raw_models.iter().flatten() {
                for el in &rm.elements {
                    for f in el.faces.iter().flatten() {
                        if !f.tex_key.starts_with("minecraft:")
                            && !self.tex_key_to_tile.contains_key(&f.tex_key)
                            && tex_files.contains_key(&f.tex_key)
                        {
                            needed_tex.entry(f.tex_key.clone()).or_insert(false);
                        }
                    }
                }
            }
        }
        let needed_vec: Vec<(String, bool)> = needed_tex.into_iter().collect();
        let decoded: Vec<_> = needed_vec
            .par_iter()
            .filter_map(|(tk, is_icon)| {
                let raw = tex_files.get(tk)?;
                let mc_bytes = tex_mcmeta.get(tk).map(|v| v.as_slice());
                let has_mcmeta = mc_bytes.is_some();
                let (tile, rgb, cutout, semi_trans, hi_res) =
                    decode_mod_png_tile(raw, *is_icon, has_mcmeta)?;
                let anim_strip = if !*is_icon {
                    crate::anim_tex::parse_mcmeta_strip(raw, mc_bytes, 16, tk)
                } else {
                    None
                };
                Some((
                    tk.clone(),
                    tile,
                    rgb,
                    cutout,
                    semi_trans,
                    hi_res,
                    anim_strip,
                ))
            })
            .collect();

        // Phase C: Append decoded tiles deterministically to `self.tiles` (preserving all vanilla indices 0..base!)
        let mut textures_added = 0usize;
        let mut decoded_meta: HashMap<String, (u16, [u8; 3], bool, bool)> =
            HashMap::with_capacity(decoded.len());
        let mut hi_res_imgs: HashMap<String, image::RgbaImage> = HashMap::new();
        for (tk, tile, rgb, cutout, semi_trans, hi_res, anim_strip) in decoded {
            if self.tiles.len() >= 65_530 {
                break; // Hard u16 tile index cap
            }
            let tidx = self.tiles.len() as u16;
            self.tiles.push(tile);
            self.tex_key_to_tile.insert(tk.clone(), tidx);
            if let Some(strip) = anim_strip {
                self.animated_mod_tiles.insert(tidx, strip);
            }
            decoded_meta.insert(tk.clone(), (tidx, rgb, cutout, semi_trans));
            if let Some(img) = hi_res {
                hi_res_imgs.insert(tk, img);
            }
            textures_added += 1;
        }

        // Lookup helper for vanilla or mod texture ref -> (tile_idx, rgb, has_cutout, has_semi_trans)
        let fallback_tile = self
            .vanilla_block_tiles
            .get("stone_bricks")
            .copied()
            .unwrap_or((1, 1, 1, [145, 145, 145]));

        let mut tile_rgb_cache: HashMap<u16, [u8; 3]> = HashMap::new();
        for &(tidx, rgb, _, _) in decoded_meta.values() {
            tile_rgb_cache.insert(tidx, rgb);
        }

        let resolve_vanilla_tex = |vanilla_tiles: &HashMap<String, (u16, u16, u16, [u8; 3])>,
                                   mc_rest: &str|
         -> Option<(u16, [u8; 3], bool, bool)> {
            let short = mc_rest
                .strip_prefix("block/")
                .or_else(|| mc_rest.strip_prefix("blocks/"))
                .unwrap_or(mc_rest);
            let is_semi =
                short.contains("glass") || short.contains("ice") || short.contains("water");
            let is_cut = short.contains("leaves")
                || short.contains("bars")
                || short.contains("grate")
                || short.contains("vine")
                || short.contains("flower")
                || short.contains("sapling")
                || short.contains("rail")
                || short.contains("torch")
                || short == "grass"
                || short == "short_grass";
            if let Some(&(t, s, _, rgb)) = vanilla_tiles.get(short) {
                return Some((s.max(t), rgb, is_cut, is_semi));
            }
            if let Some(stem) = short
                .strip_suffix("_top")
                .or_else(|| short.strip_suffix("_end"))
                && let Some(&(t, _, _, rgb)) = vanilla_tiles.get(stem)
            {
                return Some((t, rgb, is_cut, is_semi));
            }
            if let Some(stem) = short.strip_suffix("_bottom")
                && let Some(&(_, _, b, rgb)) = vanilla_tiles.get(stem)
            {
                return Some((b, rgb, is_cut, is_semi));
            }
            if let Some(stem) = short
                .strip_suffix("_side")
                .or_else(|| short.strip_suffix("_front"))
                .or_else(|| short.strip_suffix("_on"))
                .or_else(|| short.strip_suffix("_off"))
                && let Some(&(_, s, _, rgb)) = vanilla_tiles.get(stem)
            {
                return Some((s, rgb, is_cut, is_semi));
            }
            // Common MC 1.20.1 / sub-part vanilla texture aliases referenced by Create, Yuushya, etc.
            let alias: Option<&str> = match short {
                "grass" => Some("short_grass"),
                "glass_pane_top" => Some("glass"),
                "redstone_torch_off" => Some("redstone_torch"),
                "campfire_fire" | "campfire_log_lit" => Some("campfire"),
                "piston_side" | "piston_bottom" | "piston_inner" => Some("cobblestone"),
                "piston_top" | "piston_top_sticky" => Some("oak_planks"),
                "stonecutter_bottom" | "stonecutter_side" | "stonecutter_top"
                | "stonecutter_saw" => Some("smooth_stone"),
                "rail" | "powered_rail" | "powered_rail_on" | "activator_rail"
                | "activator_rail_on" | "detector_rail" | "detector_rail_on" => Some("iron_bars"),
                "anvil_top" => Some("anvil"),
                s if s.starts_with("wheat_stage") => Some("hay_block"),
                s if s.ends_with("_stained_glass_pane_top") => s.strip_suffix("_pane_top"),
                s if s.starts_with("campfire_") => Some("oak_log"),
                _ => None,
            };
            if let Some(al) = alias
                && let Some(&(t, s, _, rgb)) = vanilla_tiles.get(al)
            {
                return Some((s.max(t), rgb, is_cut, is_semi));
            }
            None
        };

        // Deduplicated high-res (>=32px) UV sprite-sheet sub-tile crop cache (pixel-exact + content-addressed dedup!)
        type SubtileCropKey = (String, u32, u32, u32, u32);
        let mut subtile_cache: HashMap<SubtileCropKey, (u16, bool, bool)> = HashMap::new();
        let mut subtile_content_cache: HashMap<[u8; 1024], (u16, bool, bool)> = HashMap::new();
        let mut subtile_crops_added = 0usize;

        // Phase D: Compile 3D models (with hi-res UV sub-tile cropping) & register all ModBlockEntry records!
        let mut blocks_added = 0usize;
        let mut custom_3d_models = 0usize;
        let mut sample_blocks = Vec::new();
        for p in plans {
            for note in &p.unsupported_syntax_notes {
                self.mod_diagnostics.push_unsupported_model(note.clone());
            }

            let resolve_single = |tref: &Option<String>,
                                  tex_map: &HashMap<String, u16>,
                                  vanilla_tiles: &HashMap<String, (u16, u16, u16, [u8; 3])>|
             -> (u16, [u8; 3], bool, bool, bool) {
                if let Some(tk) = tref {
                    if let Some(&(tidx, rgb, cutout, semi)) = decoded_meta.get(tk) {
                        return (tidx, rgb, cutout, semi, false);
                    }
                    if let Some(&tidx) = tex_map.get(tk) {
                        let rgb = tile_rgb_cache
                            .get(&tidx)
                            .copied()
                            .unwrap_or([150, 150, 150]);
                        return (tidx, rgb, false, false, false);
                    }
                    if let Some(mc_rest) = tk.strip_prefix("minecraft:")
                        && let Some((t, rgb, cut, semi)) =
                            resolve_vanilla_tex(vanilla_tiles, mc_rest)
                    {
                        return (t, rgb, cut, semi, false);
                    }
                    // Unprefixed vanilla texture refs inside mod JSONs (e.g. `"block/iron_bars"`, `"block/red_concrete"`)
                    // get normalized with the mod's namespace when the mod JAR doesn't override them: fall back to vanilla!
                    if let Some((_, mod_rest)) = tk.split_once(':')
                        && (mod_rest.starts_with("block/") || mod_rest.starts_with("blocks/"))
                        && let Some((t, rgb, cut, semi)) =
                            resolve_vanilla_tex(vanilla_tiles, mod_rest)
                    {
                        return (t, rgb, cut, semi, false);
                    }
                }
                (fallback_tile.1, fallback_tile.3, false, false, true)
            };

            let (top_tile, _, top_cut, top_semi, top_fb) =
                resolve_single(&p.top_tex, &self.tex_key_to_tile, &self.vanilla_block_tiles);
            let (side_tile, rgb, side_cut, side_semi, side_fb) = resolve_single(
                &p.side_tex,
                &self.tex_key_to_tile,
                &self.vanilla_block_tiles,
            );
            let (bottom_tile, _, bot_cut, bot_semi, bot_fb) =
                resolve_single(&p.bot_tex, &self.tex_key_to_tile, &self.vanilla_block_tiles);
            for (tref, is_fb) in [
                (&p.top_tex, top_fb),
                (&p.side_tex, side_fb),
                (&p.bot_tex, bot_fb),
            ] {
                if is_fb && let Some(tk) = tref {
                    self.mod_diagnostics.push_missing_tex(tk.clone());
                }
            }
            if side_fb && top_fb && bot_fb {
                self.mod_diagnostics.push_fallback_block(p.full_id.clone());
            }

            let mut any_cutout = top_cut || side_cut || bot_cut;
            let mut any_semi_trans = top_semi || side_semi || bot_semi;

            // Compile full 3D model definitions (`elements[]`, `variants` + `multipart`, `x/y` rotations, hi-res UV cropping!)
            let model_def: Option<Arc<crate::mod_models::ModBlockModelDef>> = if let Some(bs_plan) =
                p.bs_plan
            {
                let mut compiled_models: Vec<crate::mod_models::CompiledModel> =
                    Vec::with_capacity(p.raw_models.len());
                let mut any_valid_model = false;
                for rm_opt in &p.raw_models {
                    if let Some(rm) = rm_opt {
                        any_valid_model = true;
                        let mut c_els = Vec::with_capacity(rm.elements.len());
                        for el in &rm.elements {
                            let mut c_faces: [Option<crate::mod_models::CompiledFace>; 6] =
                                [None; 6];
                            for (fi, rf_opt) in el.faces.iter().enumerate() {
                                let Some(rf) = rf_opt else { continue };
                                let tk_opt = Some(rf.tex_key.clone());
                                let (mut tile, _, mut f_cut, mut f_semi, f_fb) = resolve_single(
                                    &tk_opt,
                                    &self.tex_key_to_tile,
                                    &self.vanilla_block_tiles,
                                );
                                if f_fb {
                                    self.mod_diagnostics.push_missing_tex(rf.tex_key.clone());
                                }
                                let mut uv = rf.uv;

                                // High-res (>=32px) UV sprite-sheet sub-tile cropping for ultra-crisp furniture/decor UVs!
                                if let Some(hi_img) = hi_res_imgs.get(&rf.tex_key) {
                                    let u_min = uv[0].min(uv[2]);
                                    let u_max = uv[0].max(uv[2]);
                                    let v_min = uv[1].min(uv[3]);
                                    let v_max = uv[1].max(uv[3]);
                                    let du = u_max - u_min;
                                    let dv = v_max - v_min;
                                    if du * dv <= 0.90
                                        && du > 1e-4
                                        && dv > 1e-4
                                        && let Some((px0, py0, px1, py1)) =
                                            hi_res_subtile_pixel_rect(
                                                hi_img, u_min, v_min, u_max, v_max,
                                            )
                                    {
                                        let qk = (rf.tex_key.clone(), px0, py0, px1, py1);
                                        let cropped_hit = if let Some(&cached) =
                                            subtile_cache.get(&qk)
                                        {
                                            Some(cached)
                                        } else if let Some((ctile, c_cut, c_semi)) =
                                            crop_hi_res_subtile_rect(hi_img, px0, py0, px1, py1)
                                        {
                                            if let Some(&dedup) = subtile_content_cache.get(&ctile)
                                            {
                                                subtile_cache.insert(qk, dedup);
                                                Some(dedup)
                                            } else if subtile_crops_added < 24_000
                                                && self.tiles.len() < 60_000
                                            {
                                                let nt = self.tiles.len() as u16;
                                                self.tiles.push(ctile);
                                                subtile_crops_added += 1;
                                                textures_added += 1;
                                                let entry = (nt, c_cut, c_semi);
                                                subtile_content_cache.insert(ctile, entry);
                                                subtile_cache.insert(qk, entry);
                                                Some(entry)
                                            } else {
                                                None
                                            }
                                        } else {
                                            None
                                        };
                                        if let Some((ct, cc, cs)) = cropped_hit {
                                            tile = ct;
                                            f_cut = cc;
                                            f_semi = cs;
                                            uv = [
                                                if uv[0] <= uv[2] { 0.0 } else { 1.0 },
                                                if uv[1] <= uv[3] { 0.0 } else { 1.0 },
                                                if uv[0] <= uv[2] { 1.0 } else { 0.0 },
                                                if uv[1] <= uv[3] { 1.0 } else { 0.0 },
                                            ];
                                        }
                                    }
                                }

                                any_cutout |= f_cut;
                                any_semi_trans |= f_semi;
                                c_faces[fi] = Some(crate::mod_models::CompiledFace {
                                    tile,
                                    uv,
                                    uv_rot: rf.uv_rot,
                                    tint: rf.tint,
                                    cullface: rf.cullface.unwrap_or(255),
                                });
                            }
                            c_els.push(crate::mod_models::CompiledElement {
                                from: el.from,
                                to: el.to,
                                rot: el.rot,
                                faces: c_faces,
                            });
                        }
                        let is_uniform = crate::mod_models::check_uniform_full_cube(&c_els);
                        compiled_models.push(crate::mod_models::CompiledModel {
                            elements: c_els,
                            is_uniform_full_cube: is_uniform,
                        });
                    } else {
                        compiled_models.push(crate::mod_models::CompiledModel {
                            elements: Vec::new(),
                            is_uniform_full_cube: false,
                        });
                    }
                }
                if any_valid_model {
                    let is_mp = matches!(
                        bs_plan.rule,
                        crate::mod_models::BlockstateRule::Multipart(_)
                    );
                    let has_rot_var = match &bs_plan.rule {
                        crate::mod_models::BlockstateRule::Variants(v) => {
                            v.iter().any(|(_, mr)| mr.rot_x != 0 || mr.rot_y != 0)
                        }
                        crate::mod_models::BlockstateRule::Multipart(_) => true,
                    };
                    let has_custom_geometry = is_mp
                        || has_rot_var
                        || compiled_models
                            .iter()
                            .any(|m| !m.elements.is_empty() && !m.is_uniform_full_cube);
                    if has_custom_geometry {
                        let tmp = crate::mod_models::ModBlockModelDef {
                            models: compiled_models,
                            rule: bs_plan.rule,
                            default_box_count: 0,
                        };
                        let def_boxes = tmp
                            .bake_for_spec(
                                &p.full_id,
                                &p.properties,
                                false,
                                p.emissive_hint,
                                any_cutout,
                            )
                            .map(|b| b.boxes.len())
                            .unwrap_or(0);
                        Some(Arc::new(crate::mod_models::ModBlockModelDef {
                            default_box_count: def_boxes,
                            ..tmp
                        }))
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            };

            let has_custom_model = model_def.is_some();
            let model_boxes = model_def.as_ref().map(|d| d.default_box_count).unwrap_or(0);
            if has_custom_model {
                custom_3d_models += 1;
            }

            // Refine `shape_hint` from compiled 3D model geometry so non-cube chairs/stools/columns/pipes/girders
            // NEVER masquerade as `"full_cube"` in `ouranix_list_mod_blocks` or CIELAB color gradient solvers!
            let mut refined_shape = p.shape_hint;
            if refined_shape == "full_cube"
                && let Some(ref mdef) = model_def
            {
                let default_baked = mdef.bake_for_spec(
                    &p.full_id,
                    &p.properties,
                    false,
                    p.emissive_hint,
                    any_cutout,
                );
                let is_true_cube = match &default_baked {
                    None => mdef.models.iter().any(|m| m.is_uniform_full_cube),
                    Some(bm) => {
                        if bm.is_opaque_full_cube {
                            true
                        } else {
                            let mut vol = 0.0f32;
                            let mut full_span = false;
                            for b in &bm.boxes {
                                let x0 = b.bmin[0].min(b.bmax[0]).clamp(0.0, 1.0);
                                let y0 = b.bmin[1].min(b.bmax[1]).clamp(0.0, 1.0);
                                let z0 = b.bmin[2].min(b.bmax[2]).clamp(0.0, 1.0);
                                let x1 = b.bmin[0].max(b.bmax[0]).clamp(0.0, 1.0);
                                let y1 = b.bmin[1].max(b.bmax[1]).clamp(0.0, 1.0);
                                let z1 = b.bmin[2].max(b.bmax[2]).clamp(0.0, 1.0);
                                let v =
                                    (x1 - x0).max(0.0) * (y1 - y0).max(0.0) * (z1 - z0).max(0.0);
                                vol += v;
                                if x0 <= 0.01
                                    && y0 <= 0.01
                                    && z0 <= 0.01
                                    && x1 >= 0.99
                                    && y1 >= 0.99
                                    && z1 >= 0.99
                                {
                                    full_span = true;
                                }
                            }
                            full_span && vol >= 0.90
                        }
                    }
                };
                if !is_true_cube {
                    let loc = p.local.as_str();
                    refined_shape = if loc.contains("pipe")
                        || loc.contains("tube")
                        || loc.contains("duct")
                        || loc.contains("conduit")
                        || loc.contains("cable")
                    {
                        "pipe".into()
                    } else if loc.contains("girder")
                        || loc.contains("beam")
                        || loc.starts_with("column_")
                        || loc.starts_with("horizontal_column_")
                        || loc.starts_with("pole_")
                        || loc.starts_with("horizontal_pole_")
                        || loc.starts_with("post_")
                        || loc.starts_with("horizontal_post_")
                        || loc.starts_with("stick_")
                        || loc.starts_with("horizontal_stick_")
                        || loc.ends_with("_pillar")
                        || loc.ends_with("_post")
                        || loc.ends_with("_pole")
                        || loc.ends_with("_rod")
                        || loc.contains("vertical_compact")
                    {
                        "beam".into()
                    } else if loc.contains("chair")
                        || loc.contains("seat")
                        || loc.contains("stool")
                        || loc.contains("sofa")
                        || loc.contains("couch")
                        || loc.contains("bench")
                        || loc.contains("table")
                        || loc.contains("desk")
                        || loc.contains("cabinet")
                        || loc.contains("bookshelf")
                        || loc.contains("shelf")
                        || loc.contains("drawer")
                        || loc.contains("counter")
                        || loc.contains("refrigerator")
                        || loc.contains("wardrobe")
                    {
                        "furniture".into()
                    } else if loc.contains("ladder")
                        || loc.contains("scaffolding")
                        || loc.contains("handrail")
                        || loc.contains("railing")
                        || loc.contains("board_")
                        || loc.contains("frame_")
                        || loc.contains("window")
                        || loc.contains("curtain")
                        || loc.contains("awning")
                        || loc.contains("track")
                        || loc.contains("rail")
                        || loc.contains("shutter")
                        || loc.contains("sail")
                    {
                        "panel".into()
                    } else {
                        "decor".into()
                    };
                }
            }

            // Distinguish true translucent materials (glass/ice/water/semi-alpha) from crisp cutout opaque geometry!
            let transparent = any_semi_trans
                || p.local.contains("glass")
                || p.local.contains("ice")
                || p.local.contains("water")
                || p.local.contains("translucent")
                || p.local.contains("stained")
                || (!has_custom_model
                    && (p.local.contains("pane")
                        || p.local.contains("bars")
                        || p.local.contains("grate")
                        || p.local.contains("window")));

            let entry = ModBlockEntry {
                id: p.full_id.clone(),
                namespace: p.ns,
                local_name: p.local,
                display_name_en: p.en_name,
                display_name_zh: p.zh_name,
                mod_id: final_mod_id.clone(),
                top_tile,
                side_tile,
                bottom_tile,
                rgb,
                transparent,
                emissive: p.emissive_hint,
                shape_hint: refined_shape,
                categories: p.categories,
                properties: p.properties,
                has_cutout: any_cutout,
                has_custom_model,
                model_boxes,
                model_def,
            };

            if sample_blocks.len() < 16 {
                sample_blocks.push(json!({
                    "id": entry.id,
                    "name": if entry.display_name_zh.is_empty() { entry.display_name_en.clone() } else { format!("{} ({})", entry.display_name_zh, entry.display_name_en) },
                    "shape": entry.shape_hint,
                    "rgb": entry.rgb,
                    "emissive": entry.emissive,
                    "custom_3d_model": entry.has_custom_model,
                    "model_boxes": entry.model_boxes,
                }));
            }

            self.blocks.insert(p.full_id, entry);
            blocks_added += 1;
        }

        // Replace existing LoadedModInfo entry if re-importing same mod_id/filename
        self.mods
            .retain(|m| m.mod_id != final_mod_id && m.filename != filename);
        if loaders_seen.is_empty() {
            loaders_seen.insert(loader.clone());
        }
        let compatible_mc_versions =
            crate::mc_version::McVersion::match_mod_versions(&mc_ver_range, filename);
        let mod_info = LoadedModInfo {
            mod_id: final_mod_id,
            name: final_mod_name,
            version: final_mod_ver,
            loader,
            loaders: loaders_seen.into_iter().collect(),
            mc_version_range: mc_ver_range,
            compatible_mc_versions,
            filename: filename.to_string(),
            namespaces: namespaces_seen.into_iter().collect(),
            block_count: blocks_added,
            texture_count: textures_added,
            loaded_at: now_unix(),
        };
        self.mods.push(mod_info.clone());

        Ok((
            mod_info,
            blocks_added,
            textures_added,
            custom_3d_models,
            sample_blocks,
        ))
    }
}
