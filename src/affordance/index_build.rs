use super::classify::*;
use super::*;

pub(super) struct HeroSpec {
    pub(super) id: &'static str,
    pub(super) name_zh: &'static str,
    // (role_tree_leaf, role, label_zh, label_en, scale, fits_span)
    pub(super) metaphors: &'static [(
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
    )],
    // (face, state_example, metaphor_zh, metaphor_en, fits_scale, by_face_leaf)
    pub(super) face_tips: &'static [(
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
    )],
    pub(super) extra_tags: &'static [&'static str],
}

/// Build (or return cached) unified Level-1 Visual Affordance Index over ALL vanilla + loaded mod blocks.
pub fn get_or_build_index(
    mods: &ModRegistry,
    assets_dir: &Path,
    library_dir: &Path,
) -> AffordanceIndex {
    let stamp = external_patches_stamp(assets_dir, library_dir);
    let cell = CACHED_INDEX.get_or_init(|| RwLock::new(None));
    {
        let g = cell.read();
        if let Some(ref idx) = *g
            && idx.atlas_version == mods.atlas_version
            && idx.custom_stamp == stamp
        {
            return idx.clone();
        }
    }

    let (ext_patches, ext_stamp) = load_external_patches(assets_dir, library_dir);
    let heroes: HashMap<&'static str, HeroSpec> =
        hero_specs().into_iter().map(|h| (h.id, h)).collect();

    let mut entries: Vec<AffordanceEntry> = Vec::with_capacity(1200);
    let mut by_id: HashMap<String, usize> = HashMap::new();

    // 1. All Vanilla Blocks from UNION of `base_meta_json["blocks"]` AND `base_meta_json["valid_blocks"]` (~1,165+ blocks!)
    let mut all_vanilla_names: BTreeSet<String> = BTreeSet::new();
    let blocks_map = mods
        .base_meta_json
        .get("blocks")
        .and_then(|v| v.as_object());
    if let Some(bm) = blocks_map {
        for k in bm.keys() {
            all_vanilla_names.insert(k.clone());
        }
    }
    if let Some(vb) = mods
        .base_meta_json
        .get("valid_blocks")
        .and_then(|v| v.as_array())
    {
        for v in vb {
            if let Some(s) = v.as_str() {
                all_vanilla_names.insert(s.to_string());
            }
        }
    }
    // Also ensure every curated hero block + MC 26.3 native architectural blocks (matching `mc_version.rs`!) are guaranteed present!
    for h in heroes.keys() {
        all_vanilla_names.insert((*h).to_string());
    }
    for mc263 in &[
        "poplar_log",
        "stripped_poplar_log",
        "poplar_planks",
        "poplar_stairs",
        "poplar_slab",
        "poplar_fence",
        "poplar_fence_gate",
        "poplar_trapdoor",
        "poplar_door",
        "poplar_shelf",
        "poplar_hanging_sign",
        "poplar_leaves",
        "red_poplar_leaves",
        "orange_poplar_leaves",
        "yellow_poplar_leaves",
        "cinnabar_block",
        "polished_cinnabar",
        "chiseled_cinnabar",
        "cinnabar_bricks",
        "cinnabar_brick_stairs",
        "cinnabar_brick_slab",
        "cinnabar_brick_wall",
        "sulfur_block",
        "sulfur_crystal",
        "white_wool_stairs",
        "white_wool_slab",
        "red_wool_stairs",
        "red_wool_slab",
        "white_concrete_stairs",
        "white_concrete_slab",
        "gray_concrete_stairs",
        "gray_concrete_slab",
        "black_concrete_stairs",
        "black_concrete_slab",
        "golden_dandelion",
        "straw_bed",
        "cushion",
        "shelf_mushroom",
        "red_shrub",
    ] {
        all_vanilla_names.insert((*mc263).to_string());
    }

    for raw_name in &all_vanilla_names {
        if is_non_buildable_technical_block(raw_name) {
            continue;
        }
        let bval_opt = blocks_map.and_then(|bm| bm.get(raw_name));
        let (top_idx, side_idx, bot_idx, transparent, emissive, rgb, has_tile_meta) =
            if let Some(bval) = bval_opt {
                let ti = bval.get("top").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                let si = bval
                    .get("side")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(ti as u64) as usize;
                let bi = bval
                    .get("bottom")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(ti as u64) as usize;
                let tr = bval
                    .get("transparent")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let em = bval
                    .get("emissive")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let rgb = bval
                    .get("rgb")
                    .and_then(|v| v.as_array())
                    .filter(|a| a.len() >= 3)
                    .map(|a| {
                        [
                            a[0].as_u64().unwrap_or(128) as u8,
                            a[1].as_u64().unwrap_or(128) as u8,
                            a[2].as_u64().unwrap_or(128) as u8,
                        ]
                    })
                    .unwrap_or([128, 128, 128]);
                (ti, si, bi, tr, em, rgb, true)
            } else {
                // Valid MC block whose tile is resolved via palette aliases (e.g. loom, barrel, grindstone, bell, hopper, cauldron, lectern, smoker, crafter!)
                let rgb = if raw_name.contains("bell") || raw_name.contains("gold") {
                    [225, 190, 62]
                } else if raw_name.contains("copper") && raw_name.contains("oxidized") {
                    [82, 162, 132]
                } else if raw_name.contains("copper") {
                    [192, 108, 79]
                } else if raw_name.contains("loom")
                    || raw_name.contains("lectern")
                    || raw_name.contains("bookshelf")
                    || raw_name.contains("beehive")
                    || raw_name.contains("fletching")
                    || raw_name.contains("oak")
                    || raw_name.contains("composter")
                {
                    [158, 122, 78]
                } else if raw_name.contains("barrel")
                    || raw_name.contains("cartography")
                    || raw_name.contains("spruce")
                    || raw_name.contains("dark_oak")
                    || raw_name.contains("jukebox")
                    || raw_name.contains("note_block")
                {
                    [112, 82, 54]
                } else if raw_name.contains("decorated_pot")
                    || raw_name.contains("terracotta")
                    || raw_name.contains("brick")
                {
                    [154, 92, 74]
                } else if raw_name.contains("cauldron")
                    || raw_name.contains("hopper")
                    || raw_name.contains("blast_furnace")
                    || raw_name.contains("smithing")
                    || raw_name.contains("anvil")
                    || raw_name.contains("deepslate")
                    || raw_name.contains("blackstone")
                {
                    [76, 78, 84]
                } else if raw_name.contains("grindstone")
                    || raw_name.contains("smoker")
                    || raw_name.contains("stonecutter")
                    || raw_name.contains("crafter")
                    || raw_name.contains("observer")
                    || raw_name.contains("dispenser")
                    || raw_name.contains("dropper")
                    || raw_name.contains("piston")
                    || raw_name.contains("furnace")
                {
                    [136, 134, 130]
                } else if raw_name.contains("kelp")
                    || raw_name.contains("moss")
                    || raw_name.contains("leaves")
                    || raw_name.contains("azalea")
                {
                    [86, 126, 56]
                } else {
                    [142, 140, 138]
                };
                let em = raw_name.contains("lantern")
                    || raw_name.contains("campfire")
                    || raw_name.contains("torch")
                    || raw_name.contains("glow")
                    || raw_name.contains("candle")
                    || raw_name.contains("beacon");
                let tr = raw_name.contains("glass")
                    || raw_name.contains("bars")
                    || raw_name.contains("grate")
                    || raw_name.contains("leaves")
                    || raw_name.contains("vine")
                    || raw_name.contains("rail");
                (0usize, 0usize, 0usize, tr, em, rgb, false)
            };

        let distinct_faces = if has_tile_meta {
            top_idx != side_idx || top_idx != bot_idx || side_idx != bot_idx
        } else {
            matches!(
                raw_name.as_str(),
                "loom"
                    | "barrel"
                    | "blast_furnace"
                    | "smoker"
                    | "furnace"
                    | "smithing_table"
                    | "cartography_table"
                    | "fletching_table"
                    | "piston"
                    | "sticky_piston"
                    | "observer"
                    | "dispenser"
                    | "dropper"
                    | "crafter"
                    | "beehive"
                    | "bee_nest"
                    | "chiseled_bookshelf"
                    | "jukebox"
                    | "daylight_detector"
                    | "lectern"
            )
        };
        let (top_hex, _, _, top_pat, _) = if has_tile_meta {
            analyze_tile_rgba(mods.tiles.get(top_idx), rgb)
        } else {
            analyze_tile_rgba(None, rgb)
        };
        let (side_hex, side_luma, roughness, side_pat, opaque_frac) = if has_tile_meta {
            analyze_tile_rgba(mods.tiles.get(side_idx), rgb)
        } else {
            analyze_tile_rgba(None, rgb)
        };
        let (bot_hex, _, _, bot_pat, _) = if has_tile_meta {
            analyze_tile_rgba(mods.tiles.get(bot_idx), rgb)
        } else {
            analyze_tile_rgba(None, rgb)
        };

        let (arch, shape_hint, bbox, base_hollow, is_non_full_detail) =
            infer_vanilla_geometry(raw_name, transparent, distinct_faces);
        let eff_hollow = if base_hollow == 0 && opaque_frac < 0.85 {
            ((1.0 - opaque_frac) * 100.0).round().clamp(0.0, 95.0) as u8
        } else {
            base_hollow
        };

        let rf = [
            rgb[0] as f32 / 255.0,
            rgb[1] as f32 / 255.0,
            rgb[2] as f32 / 255.0,
        ];
        let lab = rgb_to_lab(rf);
        let hex = rgb_to_hex(rf);
        let luma = lab[0].round().clamp(0.0, 100.0) as u8;
        let full_id = format!("minecraft:{}", raw_name);

        let mut path_set: BTreeSet<String> = BTreeSet::new();
        path_set.insert(shape_archetype_tree_path(arch).to_string());
        path_set.insert(classify_color_tree_path(rgb, luma.max(side_luma), raw_name));
        if distinct_faces {
            path_set.insert("by_face/distinct_top_bottom".to_string());
        }

        let mut metaphors: Vec<ScaledMetaphor> = Vec::new();
        let mut face_tips: Vec<ExposedFaceTip> = Vec::new();
        let mut tags: Vec<String> = vec![
            raw_name.to_string(),
            shape_hint.to_string(),
            arch.to_string(),
        ];
        let mut name_zh = raw_name.replace('_', " ");

        if let Some(hero) = heroes.get(&raw_name[..]) {
            name_zh = hero.name_zh.to_string();
            for &(tpath, role, lzh, len, sc, span) in hero.metaphors {
                path_set.insert(tpath.to_string());
                metaphors.push(ScaledMetaphor {
                    role: role.to_string(),
                    label_zh: lzh.to_string(),
                    label_en: len.to_string(),
                    scale: sc.to_string(),
                    fits_span: span.to_string(),
                });
            }
            for &(fc, st, mzh, men, fsc, bf_path) in hero.face_tips {
                path_set.insert(bf_path.to_string());
                face_tips.push(ExposedFaceTip {
                    face: fc.to_string(),
                    state: st.to_string(),
                    metaphor_zh: mzh.to_string(),
                    metaphor_en: men.to_string(),
                    fits_scale: fsc.to_string(),
                });
            }
            for &tg in hero.extra_tags {
                tags.push(tg.to_string());
            }
        } else {
            let fam_hit = apply_material_family_fallbacks(
                raw_name,
                &heroes,
                &mut path_set,
                &mut metaphors,
                &mut face_tips,
                &mut tags,
                &mut name_zh,
            );
            if !fam_hit {
                let generic_roles = infer_generic_roles(raw_name, arch, emissive);
                for m in generic_roles {
                    path_set.insert(role_to_tree_path(&m.role).to_string());
                    metaphors.push(m);
                }
            }
        }

        // Unconditionally add architectural envelope roles (`wall_cladding`, `roof_tile`, `floor_paving`, `window_glazing`) + 1.21.11 shelves/statues
        apply_envelope_roles(raw_name, arch, &mut path_set, &mut metaphors);

        // Apply optional external VLM/curated patch (deduplicating tips & metaphors + syncing shape_archetype!)
        let mut final_arch = arch.to_string();
        let mut final_non_full = is_non_full_detail;
        if let Some(patch) = ext_patches.get(&full_id) {
            if let Some(ref nz) = patch.name_zh
                && !nz.trim().is_empty()
            {
                name_zh = nz.clone();
            }
            if let Some(ref sa) = patch.shape_archetype {
                let sa_trim = sa.trim();
                if !sa_trim.is_empty() && sa_trim != final_arch {
                    path_set.retain(|p| !p.starts_with("by_shape/"));
                    final_arch = sa_trim.to_string();
                    path_set.insert(shape_archetype_tree_path(&final_arch).to_string());
                    final_non_full = !matches!(
                        final_arch.as_str(),
                        "full_cube_uniform"
                            | "full_cube_layered"
                            | "full_cube_directional"
                            | "pillar_axis"
                    );
                }
            }
            for tip in &patch.exposed_face_tips {
                if let Some(existing) = face_tips.iter_mut().find(|t| t.face == tip.face) {
                    *existing = tip.clone();
                } else {
                    face_tips.push(tip.clone());
                }
            }
            for m in &patch.metaphors {
                path_set.insert(role_to_tree_path(&m.role).to_string());
                if let Some(existing) = metaphors
                    .iter_mut()
                    .find(|em| em.role == m.role && em.label_en == m.label_en)
                {
                    *existing = m.clone();
                } else if !metaphors
                    .iter()
                    .any(|em| em.role == m.role && em.label_zh == m.label_zh)
                {
                    metaphors.push(m.clone());
                }
            }
            for tp in &patch.tree_paths {
                path_set.insert(tp.trim_matches('/').to_string());
            }
            for tg in &patch.tags {
                if !tags.iter().any(|t| t == tg) {
                    tags.push(tg.clone());
                }
            }
        }
        let is_non_full_detail = final_non_full;

        // Populate `by_scale/` from metaphors + geometry
        let mut has_scale = false;
        for m in &metaphors {
            for sc in m.scale.split('|') {
                let s = sc.trim();
                if matches!(s, "micro" | "standard" | "grand") {
                    path_set.insert(format!("by_scale/{}", s));
                    has_scale = true;
                } else if s == "all" {
                    path_set.insert("by_scale/micro".to_string());
                    path_set.insert("by_scale/standard".to_string());
                    path_set.insert("by_scale/grand".to_string());
                    has_scale = true;
                }
            }
        }
        if !has_scale {
            if is_non_full_detail {
                path_set.insert("by_scale/micro".to_string());
                path_set.insert("by_scale/standard".to_string());
            } else {
                path_set.insert("by_scale/standard".to_string());
                path_set.insert("by_scale/grand".to_string());
            }
        }

        let has_gravity = block_has_gravity(raw_name);
        if has_gravity {
            tags.push("gravity".to_string());
        }

        // Morphogen L0 MorphFamily + L0.5 Terrain Affinity + §7.4 Cultural Signifiers
        let morph_family = classify_morph_family(raw_name, &final_arch);
        let (t_paths, terrain_tags) =
            classify_terrain_paths(raw_name, &final_arch, transparent, has_gravity);
        for tp in t_paths {
            path_set.insert(tp.to_string());
        }
        let (c_paths, cultural_signifiers) =
            classify_culture_paths(raw_name, rgb, luma.max(side_luma));
        for cp in c_paths {
            path_set.insert(cp.to_string());
        }
        tags.push(morph_family.clone());
        for tt in &terrain_tags {
            tags.push(tt.clone());
        }

        let mut uniq_tags: BTreeSet<String> = BTreeSet::new();
        for t in tags {
            uniq_tags.insert(t.to_lowercase());
        }

        let idx = entries.len();
        by_id.insert(full_id.clone(), idx);
        by_id.insert(raw_name.to_string(), idx);
        entries.push(AffordanceEntry {
            id: full_id,
            namespace: "minecraft".to_string(),
            name_en: raw_name.replace('_', " "),
            name_zh,
            is_vanilla: true,
            shape_archetype: final_arch,
            shape_hint: shape_hint.to_string(),
            bbox,
            hollow_pct: eff_hollow,
            rgb,
            hex,
            luma,
            lab,
            roughness,
            emissive,
            transparent,
            is_non_full_detail,
            has_gravity,
            faces: FaceProfile {
                distinct_faces,
                top_hex,
                side_hex,
                bottom_hex: bot_hex,
                top_pattern: top_pat,
                side_pattern: side_pat,
                bottom_pattern: bot_pat,
            },
            exposed_face_tips: face_tips,
            metaphors,
            tree_paths: path_set.into_iter().collect(),
            tags: uniq_tags.into_iter().collect(),
            morph_family,
            terrain_tags,
            cultural_signifiers,
        });
    }

    // 2. All Loaded Mod Blocks (auto-mounted into the SAME multi-dimensional taxonomy tree!)
    for mb in mods.blocks.values() {
        let distinct_faces = mb.top_tile != mb.side_tile
            || mb.top_tile != mb.bottom_tile
            || mb.side_tile != mb.bottom_tile;
        let (top_hex, _, _, top_pat, _) =
            analyze_tile_rgba(mods.tiles.get(mb.top_tile as usize), mb.rgb);
        let (side_hex, _, roughness, side_pat, opaque_frac) =
            analyze_tile_rgba(mods.tiles.get(mb.side_tile as usize), mb.rgb);
        let (bot_hex, _, _, bot_pat, _) =
            analyze_tile_rgba(mods.tiles.get(mb.bottom_tile as usize), mb.rgb);

        let (raw_bbox, geom_fill) = if let Some(ref mdef) = mb.model_def {
            if let Some(cm) = mdef.models.iter().find(|m| !m.elements.is_empty()) {
                let mut bmin = [f32::INFINITY; 3];
                let mut bmax = [f32::NEG_INFINITY; 3];
                let mut vol = 0.0f32;
                for el in &cm.elements {
                    for a in 0..3 {
                        bmin[a] = bmin[a].min(el.from[a].min(el.to[a]));
                        bmax[a] = bmax[a].max(el.from[a].max(el.to[a]));
                    }
                    vol += (el.to[0].clamp(0.0, 1.0) - el.from[0].clamp(0.0, 1.0)).abs()
                        * (el.to[1].clamp(0.0, 1.0) - el.from[1].clamp(0.0, 1.0)).abs()
                        * (el.to[2].clamp(0.0, 1.0) - el.from[2].clamp(0.0, 1.0)).abs();
                }
                (
                    [
                        (bmax[0] - bmin[0]).clamp(0.05, 4.0),
                        (bmax[1] - bmin[1]).clamp(0.05, 4.0),
                        (bmax[2] - bmin[2]).clamp(0.05, 4.0),
                    ],
                    vol.clamp(0.02, 1.0),
                )
            } else {
                ([1.0, 1.0, 1.0], 1.0)
            }
        } else {
            match mb.shape_hint.as_str() {
                "slab" => ([1.0, 0.5, 1.0], 0.5),
                "stairs" => ([1.0, 1.0, 1.0], 0.75),
                "wall" => ([0.5, 1.0, 0.5], 0.3),
                "fence" | "fence_gate" => ([0.25, 1.0, 0.25], 0.16),
                "pane" | "bars" => ([1.0, 1.0, 0.15], 0.12),
                "trapdoor" | "door" => ([1.0, 0.2, 1.0], 0.19),
                "lantern" => ([0.4, 0.55, 0.4], 0.15),
                "carpet" | "pressure_plate" => ([1.0, 0.05, 1.0], 0.06),
                "cross_plant" | "torch" | "chain" | "rod" => ([0.4, 0.8, 0.4], 0.08),
                _ => ([1.0, 1.0, 1.0], 0.9),
            }
        };
        let round05 = |v: f32| ((v * 20.0).round() / 20.0).max(0.05);
        let bbox = [
            round05(raw_bbox[0]),
            round05(raw_bbox[1]),
            round05(raw_bbox[2]),
        ];
        let hollow_pct = ((1.0 - (geom_fill * opaque_frac).clamp(0.0, 1.0)) * 100.0).round() as u8;

        let arch = match mb.shape_hint.as_str() {
            "stairs" => "stair_step",
            "slab" => "half_slab",
            "wall" | "fence" => "wall_post",
            "trapdoor" | "door" | "fence_gate" => "thin_panel",
            "pane" | "bars" => "grate_pane",
            "lantern" => "hanging_body",
            "carpet" | "pressure_plate" => "thin_mat",
            "chain" | "rod" => "thin_rod",
            "full_cube" if distinct_faces => "full_cube_layered",
            "full_cube" => "full_cube_uniform",
            _ => "stand_cluster",
        };
        let is_non_full_detail = arch != "full_cube_uniform" && arch != "full_cube_layered";

        let rf = [
            mb.rgb[0] as f32 / 255.0,
            mb.rgb[1] as f32 / 255.0,
            mb.rgb[2] as f32 / 255.0,
        ];
        let lab = rgb_to_lab(rf);
        let hex = rgb_to_hex(rf);
        let luma = lab[0].round().clamp(0.0, 100.0) as u8;

        let mut path_set: BTreeSet<String> = BTreeSet::new();
        path_set.insert(shape_archetype_tree_path(arch).to_string());
        path_set.insert(classify_color_tree_path(mb.rgb, luma, &mb.id));
        if distinct_faces {
            path_set.insert("by_face/distinct_top_bottom".to_string());
        }
        let mut metaphors = infer_generic_roles(&mb.id, arch, mb.emissive);
        for m in &metaphors {
            path_set.insert(role_to_tree_path(&m.role).to_string());
        }
        // Map mod categories & bilingual EN/ZH names into rich `by_role/` subtrees!
        let id_low = mb.id.to_lowercase();
        let mod_hay = format!(
            "{} {} {}",
            id_low,
            mb.display_name_en.to_lowercase(),
            mb.display_name_zh.to_lowercase()
        );
        if mod_hay.contains("chair")
            || mod_hay.contains("sofa")
            || mod_hay.contains("bench")
            || mod_hay.contains("stool")
            || mod_hay.contains("seat")
            || mod_hay.contains("椅")
            || mod_hay.contains("凳")
            || mod_hay.contains("沙发")
        {
            path_set.insert("by_role/furniture_prop/seat_surface".to_string());
        }
        if mod_hay.contains("table")
            || mod_hay.contains("desk")
            || mod_hay.contains("counter")
            || mod_hay.contains("桌")
            || mod_hay.contains("吧台")
            || mod_hay.contains("台面")
        {
            path_set.insert("by_role/furniture_prop/table_top".to_string());
        }
        if mod_hay.contains("lamp")
            || mod_hay.contains("lantern")
            || mod_hay.contains("chandelier")
            || mod_hay.contains("sconce")
            || mod_hay.contains("candle")
            || mod_hay.contains("hearth")
            || mod_hay.contains("brazier")
            || mod_hay.contains("灯")
            || mod_hay.contains("烛")
            || mod_hay.contains("火盆")
            || mb.emissive
        {
            if mod_hay.contains("hearth")
                || mod_hay.contains("brazier")
                || mod_hay.contains("fire")
                || mod_hay.contains("stove")
                || mod_hay.contains("火盆")
                || mod_hay.contains("炉")
            {
                path_set.insert("by_role/lighting_heat/hearth_glow".to_string());
            } else if mod_hay.contains("floor")
                || mod_hay.contains("post")
                || mod_hay.contains("street")
                || mod_hay.contains("standing")
                || mod_hay.contains("candle")
                || mod_hay.contains("台灯")
                || mod_hay.contains("路灯")
                || mod_hay.contains("石灯")
            {
                path_set.insert("by_role/lighting_heat/standing_lamp".to_string());
            } else {
                path_set.insert("by_role/lighting_heat/hanging_lamp".to_string());
            }
        }
        if mod_hay.contains("crate")
            || mod_hay.contains("barrel")
            || mod_hay.contains("chest")
            || mod_hay.contains("pot")
            || mod_hay.contains("tub")
            || mod_hay.contains("sink")
            || mod_hay.contains("basin")
            || mod_hay.contains("桶")
            || mod_hay.contains("箱")
            || mod_hay.contains("盆")
            || mod_hay.contains("罐")
        {
            path_set.insert("by_role/furniture_prop/container_basin".to_string());
        }
        if mod_hay.contains("lectern")
            || mod_hay.contains("altar")
            || mod_hay.contains("easel")
            || mod_hay.contains("讲台")
            || mod_hay.contains("祭坛")
            || mod_hay.contains("书案")
        {
            path_set.insert("by_role/furniture_prop/reading_desk".to_string());
        }
        if mod_hay.contains("chimney") || mod_hay.contains("flue") || mod_hay.contains("烟囱") {
            path_set.insert("by_role/structural/chimney_cap".to_string());
        }
        if mod_hay.contains("finial")
            || mod_hay.contains("spire")
            || mod_hay.contains("weathervane")
            || mod_hay.contains("宝顶")
            || mod_hay.contains("塔尖")
            || mod_hay.contains("脊兽")
        {
            path_set.insert("by_role/structural/roof_finial".to_string());
        }
        if mod_hay.contains("floor")
            || mod_hay.contains("paving")
            || mod_hay.contains("rug")
            || mod_hay.contains("carpet")
            || mod_hay.contains("tatami")
            || mod_hay.contains("地板")
            || mod_hay.contains("地毯")
            || mod_hay.contains("榻榻米")
            || mod_hay.contains("铺装")
        {
            path_set.insert("by_role/floor_paving".to_string());
        }
        if mod_hay.contains("gear")
            || mod_hay.contains("cog")
            || mod_hay.contains("wheel")
            || mod_hay.contains("pulley")
            || mod_hay.contains("齿")
            || mod_hay.contains("轮")
        {
            path_set.insert("by_role/mechanical_industrial/wheel_pulley".to_string());
        }
        if mod_hay.contains("pipe")
            || mod_hay.contains("rod")
            || mod_hay.contains("chain")
            || mod_hay.contains("cable")
            || mod_hay.contains("管")
            || mod_hay.contains("链")
        {
            path_set.insert("by_role/mechanical_industrial/pipe_rod".to_string());
        }
        if mod_hay.contains("valve")
            || mod_hay.contains("lever")
            || mod_hay.contains("switch")
            || mod_hay.contains("redstone")
            || mod_hay.contains("阀")
            || mod_hay.contains("开关")
        {
            path_set.insert("by_role/mechanical_industrial/valve_switch".to_string());
        }
        if mod_hay.contains("shelf")
            || mod_hay.contains("cabinet")
            || mod_hay.contains("book")
            || mod_hay.contains("书架")
            || mod_hay.contains("柜")
        {
            path_set.insert("by_role/surface_face/empty_shelf".to_string());
        }
        if mod_hay.contains("window")
            || mod_hay.contains("shutter")
            || mod_hay.contains("pane")
            || mod_hay.contains("glass")
            || mod_hay.contains("glazed")
            || mod_hay.contains("窗")
            || mod_hay.contains("百叶")
            || mod_hay.contains("玻璃")
        {
            path_set.insert("by_role/window_glazing".to_string());
            path_set.insert("by_role/structural/railing_grille".to_string());
        }
        if mod_hay.contains("door")
            || mod_hay.contains("gate")
            || mod_hay.contains("arch")
            || mod_hay.contains("门")
            || mod_hay.contains("拱")
        {
            path_set.insert("by_role/structural/arch_trim".to_string());
        }
        if mod_hay.contains("roof")
            || mod_hay.contains("shingle")
            || mod_hay.contains("tile")
            || mod_hay.contains("eave")
            || mod_hay.contains("ridge")
            || mod_hay.contains("瓦")
            || mod_hay.contains("屋顶")
            || mod_hay.contains("檐")
            || mod_hay.contains("脊")
        {
            path_set.insert("by_role/roof_tile".to_string());
        }
        if mod_hay.contains("pillar")
            || mod_hay.contains("column")
            || mod_hay.contains("post")
            || mod_hay.contains("baluster")
            || mod_hay.contains("柱")
            || mod_hay.contains("栏")
        {
            path_set.insert("by_role/structural/column_shaft".to_string());
        }
        if mod_hay.contains("dougong")
            || mod_hay.contains("bracket")
            || mod_hay.contains("corbel")
            || mod_hay.contains("斗拱")
            || mod_hay.contains("牛腿")
            || mod_hay.contains("雀替")
            || mod_hay.contains("托架")
        {
            path_set.insert("by_role/structural/corbel_bracket".to_string());
        }
        if mod_hay.contains("plaque")
            || mod_hay.contains("statue")
            || mod_hay.contains("carved")
            || mod_hay.contains("relief")
            || mod_hay.contains("frieze")
            || mod_hay.contains("牌匾")
            || mod_hay.contains("雕")
            || mod_hay.contains("浮雕")
            || mod_hay.contains("纹")
        {
            path_set.insert("by_role/surface_face/carved_relief".to_string());
        }
        if mod_hay.contains("plant")
            || mod_hay.contains("flower")
            || mod_hay.contains("pot")
            || mod_hay.contains("bonsai")
            || mod_hay.contains("vine")
            || mod_hay.contains("moss")
            || mod_hay.contains("花")
            || mod_hay.contains("盆")
            || mod_hay.contains("竹")
            || mod_hay.contains("苔")
        {
            path_set.insert("by_role/nature_organic/foliage_moss".to_string());
        }
        if !is_non_full_detail
            && (mod_hay.contains("wall")
                || mod_hay.contains("brick")
                || mod_hay.contains("stone")
                || mod_hay.contains("planks")
                || mod_hay.contains("plaster")
                || mod_hay.contains("砖")
                || mod_hay.contains("石")
                || mod_hay.contains("墙")
                || mod_hay.contains("木板"))
        {
            path_set.insert("by_role/wall_cladding".to_string());
            path_set.insert("by_role/floor_paving".to_string());
        }
        if is_non_full_detail {
            path_set.insert("by_scale/micro".to_string());
            path_set.insert("by_scale/standard".to_string());
        } else {
            path_set.insert("by_scale/standard".to_string());
            path_set.insert("by_scale/grand".to_string());
        }

        let mut face_tips = Vec::new();
        let mut tags: BTreeSet<String> = mb.categories.iter().map(|s| s.to_lowercase()).collect();
        tags.insert(mb.namespace.to_lowercase());
        tags.insert(mb.shape_hint.to_lowercase());
        let mut name_zh = mb.display_name_zh.clone();
        if let Some(patch) = ext_patches.get(&id_low) {
            if let Some(ref nz) = patch.name_zh {
                name_zh = nz.clone();
            }
            for tip in &patch.exposed_face_tips {
                face_tips.push(tip.clone());
            }
            for m in &patch.metaphors {
                path_set.insert(role_to_tree_path(&m.role).to_string());
                metaphors.push(m.clone());
            }
            for tp in &patch.tree_paths {
                path_set.insert(tp.trim_matches('/').to_string());
            }
            for tg in &patch.tags {
                tags.insert(tg.to_lowercase());
            }
        }

        let mod_gravity = block_has_gravity(&mb.id);
        let morph_family = classify_morph_family(&mb.id, arch);
        let (t_paths, terrain_tags) =
            classify_terrain_paths(&mb.id, arch, mb.transparent, mod_gravity);
        for tp in t_paths {
            path_set.insert(tp.to_string());
        }
        let (c_paths, cultural_signifiers) = classify_culture_paths(&mb.id, mb.rgb, luma);
        for cp in c_paths {
            path_set.insert(cp.to_string());
        }
        tags.insert(morph_family.clone());

        let idx = entries.len();
        by_id.insert(mb.id.clone(), idx);
        entries.push(AffordanceEntry {
            id: mb.id.clone(),
            namespace: mb.namespace.clone(),
            name_en: mb.display_name_en.clone(),
            name_zh,
            is_vanilla: false,
            shape_archetype: arch.to_string(),
            shape_hint: mb.shape_hint.clone(),
            bbox,
            hollow_pct,
            rgb: mb.rgb,
            hex,
            luma,
            lab,
            roughness,
            emissive: mb.emissive,
            transparent: mb.transparent,
            is_non_full_detail,
            has_gravity: mod_gravity,
            faces: FaceProfile {
                distinct_faces,
                top_hex,
                side_hex,
                bottom_hex: bot_hex,
                top_pattern: top_pat,
                side_pattern: side_pat,
                bottom_pattern: bot_pat,
            },
            exposed_face_tips: face_tips,
            metaphors,
            tree_paths: path_set.into_iter().collect(),
            tags: tags.into_iter().collect(),
            morph_family,
            terrain_tags,
            cultural_signifiers,
        });
    }

    // Build prefix tree index (every ancestor prefix maps to deduplicated entry indices!)
    let mut tree_sets: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
    for (idx, e) in entries.iter().enumerate() {
        for tp in &e.tree_paths {
            let parts: Vec<&str> = tp.split('/').filter(|s| !s.is_empty()).collect();
            let mut cur = String::new();
            for p in parts {
                if !cur.is_empty() {
                    cur.push('/');
                }
                cur.push_str(p);
                tree_sets.entry(cur.clone()).or_default().insert(idx);
            }
        }
    }
    let tree_index: BTreeMap<String, Vec<usize>> = tree_sets
        .into_iter()
        .map(|(k, s)| (k, s.into_iter().collect()))
        .collect();

    let built = AffordanceIndex {
        entries,
        by_id,
        tree_index,
        atlas_version: mods.atlas_version,
        custom_stamp: ext_stamp,
    };
    *cell.write() = Some(built.clone());
    built
}
