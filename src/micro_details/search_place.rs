use super::*;

pub(super) fn recipe_version_compat(r: &MicroDetailRecipe, ver: McVersion) -> (bool, Vec<String>) {
    let mut subs = Vec::new();
    let mut seen = HashSet::new();
    for v in &r.voxels {
        let base = v.block.split('[').next().unwrap_or(&v.block);
        let (compat, sub) = check_version_compat(base, ver);
        if !compat && let Some(s) = sub {
            let msg = format!("{}->{}", base.strip_prefix("minecraft:").unwrap_or(base), s);
            if seen.insert(msg.clone()) && subs.len() < 6 {
                subs.push(msg);
            }
        }
    }
    (subs.is_empty(), subs)
}

pub(super) fn recipe_summary_json(r: &MicroDetailRecipe, mc_ver: Option<McVersion>) -> Value {
    let mut obj = json!({
        "id": r.id,
        "name_zh": r.name_zh,
        "name_en": r.name_en,
        "tree_path": r.tree_path,
        "scale": r.scale,
        "mount": r.mount,
        "styles": r.styles,
        "size": r.size,
        "anchor": r.anchor,
        "block_count": r.voxels.len(),
        "rc": r.rc,
        "support_need": r.support_need,
        "joints": r.joints,
        "semantic_tags": r.semantic_tags,
        "gestalt_strategy": r.gestalt_strategy,
        "description_zh": r.description_zh,
        "remap_hints": r.remap_hints,
    });
    if let Some(ver) = mc_ver {
        let (compat, subs) = recipe_version_compat(r, ver);
        obj["mc_version_compatible"] = json!(compat);
        if !subs.is_empty() {
            obj["version_substitutions"] = json!(subs);
        }
    }
    obj
}

/// Fuzzy-snap an abbreviated, shorthand, or misspelled Level-2 `tree_path` to the closest valid
/// prefix node in `all` (supporting 1..4 level multi-tier paths!). Returns `(resolved_path, was_corrected)`.
pub fn resolve_detail_tree_path(all: &[MicroDetailRecipe], raw: &str) -> (String, bool) {
    let norm = raw.trim().trim_matches('/').to_lowercase();
    if norm.is_empty() {
        return (norm, false);
    }
    // Backward-compatible legacy alias redirection ONLY for consolidated leaves (keep `facade_arch/eave_dougong` unified with `east_asian_arch/chinese/dougong`)
    let aliased = match norm.as_str() {
        "facade_arch/eave_dougong" => Some("east_asian_arch/chinese/dougong"),
        _ => None,
    };
    if let Some(target) = aliased {
        return (target.to_string(), true);
    }
    let mut prefixes: BTreeSet<String> = BTreeSet::new();
    for r in all {
        let mut cur = String::new();
        for seg in r.tree_path.split('/').filter(|s| !s.is_empty()) {
            if !cur.is_empty() {
                cur.push('/');
            }
            cur.push_str(seg);
            prefixes.insert(cur.clone());
        }
    }
    if prefixes.contains(&norm) {
        return (norm, false);
    }
    let raw_tail = norm.rsplit('/').next().unwrap_or(&norm);
    let mut best_key: Option<String> = None;
    let mut best_score = i32::MAX;
    for key in &prefixes {
        let k_tail = key.rsplit('/').next().unwrap_or(key);
        if k_tail == norm || k_tail == raw_tail {
            let bonus = if key.contains(&norm) { 0 } else { 1 };
            let sc = bonus * 10 + (key.len() as i32) / 20;
            if sc < best_score {
                best_score = sc;
                best_key = Some(key.clone());
            }
            continue;
        }
        if key.ends_with(&norm) || k_tail.contains(raw_tail) || raw_tail.contains(k_tail) {
            let diff = (k_tail.chars().count() as i32 - raw_tail.chars().count() as i32).abs();
            let sc = 100 + diff;
            if sc < best_score {
                best_score = sc;
                best_key = Some(key.clone());
            }
            continue;
        }
        let d_tail = levenshtein_dist(raw_tail, k_tail);
        let d_full = levenshtein_dist(&norm, key);
        let max_tail = raw_tail.chars().count().max(k_tail.chars().count()).max(1);
        let max_full = norm.chars().count().max(key.chars().count()).max(1);
        if d_tail <= (max_tail / 2).max(2) {
            let sc = 200 + (d_tail as i32) * 10 + (d_full as i32).min(40);
            if sc < best_score {
                best_score = sc;
                best_key = Some(key.clone());
            }
        } else if d_full <= (max_full / 3).max(3) {
            let sc = 400 + (d_full as i32) * 10;
            if sc < best_score {
                best_score = sc;
                best_key = Some(key.clone());
            }
        }
    }
    match best_key {
        Some(k) => (k, true),
        None => (norm, false),
    }
}

/// Universal 1..4 level multi-tier prefix tree TOC over matched Level-2 micro-detail recipes!
pub(super) fn build_detail_tree_toc(
    matched: &[&MicroDetailRecipe],
    prefix: &str,
    max_depth: usize,
) -> Vec<Value> {
    let mut node_counts: BTreeMap<String, (usize, BTreeMap<String, usize>)> = BTreeMap::new();
    for r in matched {
        let mut cur = String::new();
        for seg in r.tree_path.split('/').filter(|s| !s.is_empty()) {
            if !cur.is_empty() {
                cur.push('/');
            }
            cur.push_str(seg);
            let ent = node_counts
                .entry(cur.clone())
                .or_insert_with(|| (0, BTreeMap::new()));
            ent.0 += 1;
            *ent.1.entry(r.scale.clone()).or_insert(0) += 1;
        }
    }

    fn recurse(
        counts: &BTreeMap<String, (usize, BTreeMap<String, usize>)>,
        pref: &str,
        rem_depth: usize,
    ) -> Vec<Value> {
        let base_d = if pref.is_empty() {
            0
        } else {
            pref.split('/').filter(|s| !s.is_empty()).count()
        };
        let mut out = Vec::new();
        for (path, (cnt, scales)) in counts {
            if !pref.is_empty()
                && (!path.starts_with(pref)
                    || path.len() <= pref.len()
                    || path.as_bytes()[pref.len()] != b'/')
            {
                continue;
            }
            let d = path.split('/').filter(|s| !s.is_empty()).count();
            if d == base_d + 1 {
                let (lzh, len) = detail_taxonomy_label(path);
                let mut node = json!({
                    "path": path,
                    "label_zh": lzh,
                    "label_en": len,
                    "count": cnt,
                    "scales": scales,
                });
                if rem_depth > 1 {
                    let ch = recurse(counts, path, rem_depth - 1);
                    if !ch.is_empty() {
                        node["children"] = json!(ch);
                    }
                }
                out.push(node);
            }
        }
        out
    }

    recurse(&node_counts, prefix, max_depth.clamp(1, 4))
}

pub(super) fn build_recipe_haystack(r: &MicroDetailRecipe) -> String {
    format!(
        "{} {} {} {} {} {} {} {}",
        r.id.to_lowercase(),
        r.name_en.to_lowercase(),
        r.name_zh.to_lowercase(),
        r.tree_path,
        r.scale,
        r.mount,
        r.styles.join(" ").to_lowercase(),
        r.description_zh.to_lowercase()
    )
}

pub(super) fn run_detail_pass<'a>(
    all: &'a [MicroDetailRecipe],
    tp_opt: Option<&str>,
    scale_f: Option<&str>,
    style_f: Option<&str>,
    mount_f: Option<&str>,
    max_size: Option<[i32; 3]>,
    q_tokens: &[String],
) -> (Vec<(&'a MicroDetailRecipe, usize, usize)>, bool) {
    let mut and_hits: Vec<(&'a MicroDetailRecipe, usize, usize)> = Vec::new();
    let mut or_hits: Vec<(&'a MicroDetailRecipe, usize, usize)> = Vec::new();

    for r in all {
        if let Some(tp) = tp_opt
            && !tp.is_empty()
            && !(r.tree_path == tp || r.tree_path.starts_with(&format!("{}/", tp)))
        {
            continue;
        }
        if let Some(sc) = scale_f
            && r.scale != sc
        {
            continue;
        }
        if let Some(st) = style_f {
            let st_syns = crate::affordance::expand_token_synonyms(st);
            let ok = r.styles.iter().any(|x| {
                let xl = x.to_lowercase();
                xl.contains(st) || st_syns.iter().any(|&s| xl.contains(s))
            }) || r.tree_path.contains(st);
            if !ok {
                continue;
            }
        }
        if let Some(mt) = mount_f
            && r.mount != mt
        {
            continue;
        }
        if let Some(ms) = max_size
            && ((ms[0] > 0 && r.size[0] > ms[0])
                || (ms[1] > 0 && r.size[1] > ms[1])
                || (ms[2] > 0 && r.size[2] > ms[2]))
        {
            continue;
        }
        if q_tokens.is_empty() {
            and_hits.push((r, 0, 0));
        } else {
            let hay = build_recipe_haystack(r);
            let (th, dh) = count_query_token_hits(&hay, q_tokens);
            if th == q_tokens.len() {
                and_hits.push((r, th, dh));
            } else if th > 0 {
                or_hits.push((r, th, dh));
            }
        }
    }

    if !and_hits.is_empty() || q_tokens.is_empty() {
        (and_hits, false)
    } else if !or_hits.is_empty() {
        (or_hits, true)
    } else {
        (Vec::new(), false)
    }
}

/// Level-2 Multi-Level Hierarchical Tree + Fuzzy Fallbacks + Scale/Style/Mount/Size Search
/// over built-in + `assets/builtin_details_pack.json` + hot-loaded `custom_details.json`!
pub fn search_detail_tree(params: &DetailSearchParams) -> Value {
    let all = all_detail_recipes(Path::new("library"));
    search_detail_tree_over(&all, params)
}

pub fn search_detail_tree_over(all: &[MicroDetailRecipe], params: &DetailSearchParams) -> Value {
    let orig_tp = params
        .tree_path
        .as_deref()
        .map(|s| s.trim().trim_matches('/').to_lowercase());
    let (resolved_tp, tp_was_corrected) = match orig_tp.as_deref() {
        Some(raw) if !raw.is_empty() => {
            let (res, corr) = resolve_detail_tree_path(all, raw);
            (Some(res), corr)
        }
        Some("") => (Some(String::new()), false),
        _ => (None, false),
    };

    let mut eff_tp = resolved_tp.clone();
    let mut eff_scale = params
        .scale
        .as_deref()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty());
    let mut eff_style = params
        .style
        .as_deref()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty());
    let mut eff_mount = params
        .mount
        .as_deref()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty());
    let mut eff_max_size = params.max_size;
    let q_tokens: Vec<String> = params
        .query
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_lowercase()
        .split_whitespace()
        .map(|s| s.to_string())
        .collect();

    let mut relaxed_filters: Vec<String> = Vec::new();
    let (mut scored, mut used_or) = run_detail_pass(
        all,
        eff_tp.as_deref(),
        eff_scale.as_deref(),
        eff_style.as_deref(),
        eff_mount.as_deref(),
        eff_max_size,
        &q_tokens,
    );

    // Progressive Constraint Relaxation on 0 hits (`max_size` -> `style` -> `scale` -> `mount` -> parent `tree_path` -> drop `tree_path`)
    let has_relaxable = eff_max_size.is_some()
        || eff_style.is_some()
        || eff_scale.is_some()
        || eff_mount.is_some()
        || eff_tp.as_deref().is_some_and(|s| !s.is_empty());

    if scored.is_empty() && has_relaxable {
        if eff_max_size.is_some() {
            eff_max_size = None;
            relaxed_filters.push("max_size".to_string());
            let (s2, u2) = run_detail_pass(
                all,
                eff_tp.as_deref(),
                eff_scale.as_deref(),
                eff_style.as_deref(),
                eff_mount.as_deref(),
                eff_max_size,
                &q_tokens,
            );
            scored = s2;
            used_or = u2;
        }
        if scored.is_empty() && eff_style.is_some() {
            eff_style = None;
            relaxed_filters.push("style".to_string());
            let (s2, u2) = run_detail_pass(
                all,
                eff_tp.as_deref(),
                eff_scale.as_deref(),
                eff_style.as_deref(),
                eff_mount.as_deref(),
                eff_max_size,
                &q_tokens,
            );
            scored = s2;
            used_or = u2;
        }
        if scored.is_empty() && eff_scale.is_some() {
            eff_scale = None;
            relaxed_filters.push("scale".to_string());
            let (s2, u2) = run_detail_pass(
                all,
                eff_tp.as_deref(),
                eff_scale.as_deref(),
                eff_style.as_deref(),
                eff_mount.as_deref(),
                eff_max_size,
                &q_tokens,
            );
            scored = s2;
            used_or = u2;
        }
        if scored.is_empty() && eff_mount.is_some() {
            eff_mount = None;
            relaxed_filters.push("mount".to_string());
            let (s2, u2) = run_detail_pass(
                all,
                eff_tp.as_deref(),
                eff_scale.as_deref(),
                eff_style.as_deref(),
                eff_mount.as_deref(),
                eff_max_size,
                &q_tokens,
            );
            scored = s2;
            used_or = u2;
        }
        while scored.is_empty() {
            let parent_opt = eff_tp
                .as_deref()
                .and_then(|tp| tp.rsplit_once('/').map(|(p, _)| p.to_string()));
            let Some(parent) = parent_opt else {
                break;
            };
            relaxed_filters.push(format!("tree_path->{}", parent));
            eff_tp = Some(parent);
            let (s2, u2) = run_detail_pass(
                all,
                eff_tp.as_deref(),
                eff_scale.as_deref(),
                eff_style.as_deref(),
                eff_mount.as_deref(),
                eff_max_size,
                &q_tokens,
            );
            scored = s2;
            used_or = u2;
        }
        if scored.is_empty()
            && eff_tp.as_deref().is_some_and(|s| !s.is_empty())
            && !q_tokens.is_empty()
        {
            relaxed_filters.push("tree_path->all".to_string());
            eff_tp = Some(String::new());
            let (s2, u2) = run_detail_pass(
                all,
                eff_tp.as_deref(),
                eff_scale.as_deref(),
                eff_style.as_deref(),
                eff_mount.as_deref(),
                eff_max_size,
                &q_tokens,
            );
            scored = s2;
            used_or = u2;
        }
    }

    scored.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| b.2.cmp(&a.2))
            .then_with(|| a.0.id.cmp(&b.0.id))
    });
    let matched: Vec<&MicroDetailRecipe> = scored.into_iter().map(|(r, _, _)| r).collect();

    let tp_prefix = eff_tp.as_deref().unwrap_or("");
    let depth = if params.depth == 0 {
        2
    } else {
        params.depth.clamp(1, 4)
    };
    let tree_nodes = build_detail_tree_toc(&matched, tp_prefix, depth);

    let lim = if params.limit == 0 {
        24
    } else {
        params.limit.clamp(1, 100)
    };
    let return_details: Vec<Value> = match eff_tp.as_deref() {
        Some("")
            if q_tokens.is_empty()
                && params.scale.is_none()
                && params.style.is_none()
                && params.mount.is_none()
                && params.max_size.is_none() =>
        {
            Vec::new()
        }
        _ => matched
            .iter()
            .skip(params.offset)
            .take(lim)
            .map(|r| recipe_summary_json(r, params.mc_version))
            .collect(),
    };

    let mut resp = json!({
        "mode": "level2_micro_detail_tree",
        "total_catalog": all.len(),
        "total_matched": matched.len(),
        "offset": params.offset,
        "returned": return_details.len(),
    });
    if let Some(ref tp) = eff_tp {
        resp["tree_path"] = json!(tp);
        if !tp.is_empty() {
            let (lzh, len) = detail_taxonomy_label(tp);
            resp["node_label_zh"] = json!(lzh);
            resp["node_label_en"] = json!(len);
        }
    }
    if tp_was_corrected {
        if let Some(ref res_tp) = resolved_tp {
            resp["resolved_path"] = json!(res_tp);
        }
        if let Some(ref orig) = orig_tp {
            resp["original_tree_path"] = json!(orig);
        }
    }
    if !relaxed_filters.is_empty() {
        resp["relaxed_filters"] = json!(relaxed_filters);
    }
    if used_or {
        resp["query_match_mode"] = json!("or_fallback");
    }
    if let Some(ver) = params.mc_version {
        resp["mc_version"] = json!(ver.as_str());
    }
    if !tree_nodes.is_empty() {
        resp["tree"] = json!(tree_nodes);
    }
    if !return_details.is_empty() {
        resp["details"] = json!(return_details);
    }
    if params.scale.as_deref() == Some("grand") {
        resp["subvoxel_tip"] = json!(
            "For monumental >4-block grand-scale capitals, arches, moldings & ornate reliefs, pair these recipes with `ouranix_eval_sculpt(subvoxel_scale=2|4)` for continuous curved geometry!"
        );
    }
    resp["tip"] = json!(
        "Preview any matching ids via `ouranix_template(action='preview_details', ids=[...])` (numbered 3x3 Contact Sheet PNG), or place directly with `ouranix_template(action='place_detail', id='...', x=..., y=..., z=..., palette_remap={...})`. For bespoke inventions, use `action='assemble_detail'` or `action='discover_combos'`!"
    );
    resp
}

pub struct DetailBlueprint<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub voxels: &'a [DetailVoxel],
    pub size: [i32; 3],
    pub anchor: [i32; 3],
}

/// Place a MicroDetailRecipe (or custom voxel list from `assemble_detail` / `discover_combos`) into `world`
/// with full `palette_remap`, `rotate_y`, `mirror_x/z`, mount-aware `auto_ground` (`floor | ceiling | wall`),
/// MC version canonicalization, transparent `remapped_fallbacks` reporting, and atomic Undo!
pub fn place_detail_voxels(
    world: &mut World,
    bp: &DetailBlueprint<'_>,
    targets: &[(i32, i32, i32, i32)], // (wx, wy, wz, extra_rotate_y)
    opts: &PlaceDetailOptions,
) -> Result<(PlaceDetailReport, HashSet<(i32, i32)>), String> {
    let DetailBlueprint {
        id: detail_id,
        name: detail_name,
        voxels,
        size,
        anchor,
    } = *bp;
    if voxels.is_empty() {
        return Err("Detail voxel list is empty".into());
    }
    if targets.is_empty() {
        return Err("No target placement coordinates specified".into());
    }

    let mount_eff = match opts.mount.trim().to_lowercase().as_str() {
        "ceiling" => "ceiling",
        "wall" => "wall",
        _ => "floor",
    };

    let tx_label = format!("Place detail '{}'", detail_id);
    world.begin_tx(&tx_label, false);
    let mut dirty = HashSet::new();
    let mut blocks_placed = 0usize;
    let mut auto_mount_snapped = false;
    let mut seen_fallbacks: HashSet<(String, String)> = HashSet::new();
    let mut remapped_fallbacks: Vec<RemapFallbackEntry> = Vec::new();
    let mut mnx = i32::MAX;
    let mut mny = i32::MAX;
    let mut mnz = i32::MAX;
    let mut mxx = i32::MIN;
    let mut mxy = i32::MIN;
    let mut mxz = i32::MIN;

    for &(tx, ty, tz, extra_rot) in targets {
        let mut total_rot = (opts.rotate_y + extra_rot).rem_euclid(360);
        let mut turns_cw = (total_rot / 90).rem_euclid(4);
        let (ax, az) = transform_local_xz(
            anchor[0],
            anchor[2],
            size[0],
            size[2],
            turns_cw,
            opts.mirror_x,
            opts.mirror_z,
        );
        let mut ox = tx - ax;
        let mut oy = ty - anchor[1];
        let mut oz = tz - az;

        if opts.auto_ground {
            let is_solid_wall = |w: &World, x: i32, y: i32, z: i32| -> bool {
                let bid = w.get_id(x, y, z);
                if bid == 0 {
                    return false;
                }
                let vis = w.palette.vis(bid);
                vis.is_full_cube && !vis.transparent && !vis.is_water
            };
            let is_solid_ceil = |w: &World, x: i32, y: i32, z: i32| -> bool {
                let bid = w.get_id(x, y, z);
                if bid == 0 {
                    return false;
                }
                let vis = w.palette.vis(bid);
                !vis.is_water && (vis.is_full_cube || !vis.transparent)
            };
            match mount_eff {
                "ceiling" => {
                    // Scan upward up to 24 blocks for solid ceiling block above (tx, ty, tz)
                    let mut found_ceil: Option<i32> = None;
                    for scan_y in ty..=(ty + 24) {
                        if is_solid_ceil(world, tx, scan_y, tz) {
                            found_ceil = Some(scan_y);
                            break;
                        }
                    }
                    if let Some(ceil_y) = found_ceil {
                        oy = ceil_y - size[1];
                        auto_mount_snapped = true;
                    }
                }
                "wall" => {
                    // Scan 4 cardinal directions (dist 1..=3) for adjacent SOLID FULL backing wall!
                    // Default recipe back is +Z (facing north/-Z -> rot=0).
                    // Backing wall dir (dx, dz) -> outward-facing rotation:
                    //   S (+Z): rot=0 | W (-X): rot=90 | N (-Z): rot=180 | E (+X): rot=270
                    const WALL_DIRS: &[(i32, i32, i32)] =
                        &[(0, 1, 0), (-1, 0, 90), (0, -1, 180), (1, 0, 270)];
                    let mut found_wall: Option<(i32, i32, i32, i32, i32)> = None;
                    'wall_scan: for dist in 1..=3 {
                        for &(dx, dz, wrot) in WALL_DIRS {
                            let wx = tx + dx * dist;
                            let wz = tz + dz * dist;
                            if is_solid_wall(world, wx, ty, wz)
                                || is_solid_wall(world, wx, ty + 1, wz)
                            {
                                found_wall = Some((wx, wz, dx, dz, wrot));
                                break 'wall_scan;
                            }
                        }
                    }
                    if let Some((wx, wz, dx, dz, wrot)) = found_wall {
                        if opts.rotate_y == 0 && extra_rot == 0 {
                            total_rot = wrot;
                            turns_cw = (total_rot / 90).rem_euclid(4);
                        }
                        let wall_ax = anchor[0].clamp(0, (size[0] - 1).max(0));
                        let wall_az = anchor[2].clamp(0, (size[2] - 1).max(0));
                        let (bx, bz) = transform_local_xz(
                            wall_ax,
                            wall_az,
                            size[0],
                            size[2],
                            turns_cw,
                            opts.mirror_x,
                            opts.mirror_z,
                        );
                        ox = (wx - dx) - bx;
                        oz = (wz - dz) - bz;
                        oy = ty - anchor[1];
                        auto_mount_snapped = true;
                    }
                }
                _ => {
                    let eff_y = world.surface_y(tx, tz, None) + 1;
                    oy = eff_y - anchor[1];
                    auto_mount_snapped = true;
                }
            }
        }

        for v in voxels {
            let (rx, rz) = transform_local_xz(
                v.x,
                v.z,
                size[0],
                size[2],
                turns_cw,
                opts.mirror_x,
                opts.mirror_z,
            );
            let wx = ox + rx;
            let wy = oy + v.y;
            let wz = oz + rz;

            let remapped = apply_palette_remap(&v.block, &opts.palette_remap);
            let transformed =
                transform_block_spec(&remapped, turns_cw, opts.mirror_x, opts.mirror_z);
            let (canon, _) = world.palette.normalize_spec(&transformed);

            // Track any base-block fallback substitution done by `normalize_spec` (e.g. missing family variant or version downgrade)
            let req_base = transformed
                .split('[')
                .next()
                .unwrap_or(&transformed)
                .trim()
                .strip_prefix("minecraft:")
                .unwrap_or(transformed.split('[').next().unwrap_or(&transformed).trim())
                .to_lowercase();
            let canon_base = canon
                .split('[')
                .next()
                .unwrap_or(&canon)
                .trim()
                .strip_prefix("minecraft:")
                .unwrap_or(canon.split('[').next().unwrap_or(&canon).trim())
                .to_lowercase();
            if !req_base.is_empty()
                && !canon_base.is_empty()
                && req_base != canon_base
                && !(req_base == "chain" && canon_base == "iron_chain")
                && seen_fallbacks.insert((req_base.clone(), canon_base.clone()))
            {
                let reason = if !opts.palette_remap.is_empty() {
                    "palette_remap_missing_family_variant"
                } else {
                    "canonical_or_version_fallback"
                };
                remapped_fallbacks.push(RemapFallbackEntry {
                    requested: req_base,
                    normalized_to: canon_base,
                    reason: reason.to_string(),
                });
            }

            let bid = world.palette.get_or_insert(&canon);
            world.set_id(wx, wy, wz, bid);
            dirty.insert((wx >> 4, wz >> 4));
            blocks_placed += 1;
            mnx = mnx.min(wx);
            mny = mny.min(wy);
            mnz = mnz.min(wz);
            mxx = mxx.max(wx);
            mxy = mxy.max(wy);
            mxz = mxz.max(wz);
        }
    }

    if opts.auto_resolve && blocks_placed > 0 {
        let _ = crate::resolve::resolve_world(
            world,
            Some([mnx - 1, mny - 1, mnz - 1, mxx + 1, mxy + 1, mxz + 1]),
            false,
            true,
            true,
        );
    }
    world.commit_tx();

    let bounds = if blocks_placed > 0 {
        Some([mnx, mny, mnz, mxx, mxy, mxz])
    } else {
        None
    };
    Ok((
        PlaceDetailReport {
            detail_id: detail_id.to_string(),
            detail_name: detail_name.to_string(),
            instances: targets.len(),
            blocks_placed,
            bounds,
            mount_used: mount_eff.to_string(),
            auto_mount_snapped,
            remapped_fallbacks,
        },
        dirty,
    ))
}
