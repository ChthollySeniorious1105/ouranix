use super::classify::*;
use super::*;

/// Compact Levenshtein edit distance (character-based, handles typos cleanly).
pub(crate) fn levenshtein_dist(a: &str, b: &str) -> usize {
    let av: Vec<char> = a.chars().collect();
    let bv: Vec<char> = b.chars().collect();
    if av.is_empty() {
        return bv.len();
    }
    if bv.is_empty() {
        return av.len();
    }
    let mut prev: Vec<usize> = (0..=bv.len()).collect();
    let mut curr = vec![0usize; bv.len() + 1];
    for (i, &ca) in av.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in bv.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[bv.len()]
}

/// Fuzzy-snap an abbreviated, shorthand, or misspelled `tree_path` to the closest valid node
/// in `idx.tree_index`. Returns `(resolved_path, was_corrected)`.
pub fn resolve_tree_path(idx: &AffordanceIndex, raw: &str) -> (String, bool) {
    let norm = raw.trim().trim_matches('/').to_lowercase();
    if norm.is_empty() || idx.tree_index.contains_key(&norm) {
        return (norm, false);
    }

    let raw_tail = norm.rsplit('/').next().unwrap_or(&norm);
    let mut best_key: Option<String> = None;
    let mut best_score: i32 = i32::MAX;

    for key in idx.tree_index.keys() {
        let k_tail = key.rsplit('/').next().unwrap_or(key);
        // Priority 1: Exact tail-segment match (e.g. "corbel_bracket" -> "by_role/structural/corbel_bracket")
        if k_tail == norm || k_tail == raw_tail {
            let bonus = if key.contains(&norm) { 0 } else { 1 };
            let sc = bonus * 10 + (key.len() as i32) / 20;
            if sc < best_score {
                best_score = sc;
                best_key = Some(key.clone());
            }
            continue;
        }
        // Priority 2: Substring/suffix overlap on full key or tail
        if key.ends_with(&norm) || k_tail.contains(raw_tail) || raw_tail.contains(k_tail) {
            let diff = (k_tail.chars().count() as i32 - raw_tail.chars().count() as i32).abs();
            let sc = 100 + diff;
            if sc < best_score {
                best_score = sc;
                best_key = Some(key.clone());
            }
            continue;
        }
        // Priority 3: Levenshtein edit distance on tail segment or full key
        let d_tail = levenshtein_dist(raw_tail, k_tail);
        let d_full = levenshtein_dist(&norm, key);
        let max_tail_len = raw_tail.chars().count().max(k_tail.chars().count()).max(1);
        let max_full_len = norm.chars().count().max(key.chars().count()).max(1);
        if d_tail <= (max_tail_len / 2).max(2) {
            let sc = 200 + (d_tail as i32) * 10 + (d_full as i32).min(40);
            if sc < best_score {
                best_score = sc;
                best_key = Some(key.clone());
            }
        } else if d_full <= (max_full_len / 3).max(3) {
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

/// Built-in lightweight ZH ↔ EN Architectural Synonym Bridge (Item 2).
pub(super) const ARCH_SYNONYM_GROUPS: &[&[&str]] = &[
    &[
        "牛腿",
        "托架",
        "斗拱",
        "悬臂",
        "斜撑",
        "corbel",
        "bracket",
        "console",
        "cantilever",
        "dougong",
        "strut",
    ],
    &[
        "护栏",
        "栏杆",
        "格栅",
        "窗格",
        "栅栏",
        "铁艺",
        "矮墙",
        "railing",
        "baluster",
        "balustrade",
        "grille",
        "bars",
        "fence",
        "grate",
        "parapet",
    ],
    &[
        "水龙头",
        "阀门",
        "拉闸",
        "开关",
        "龙头",
        "旋钮",
        "faucet",
        "tap",
        "valve",
        "spigot",
        "lever",
        "switch",
        "handle",
    ],
    &[
        "百叶",
        "百叶窗",
        "窗扇",
        "窗棂",
        "窗框",
        "障子",
        "shutter",
        "louver",
        "mullion",
        "lattice",
        "trellis",
        "trapdoor",
        "shoji",
    ],
    &[
        "柱础",
        "底座",
        "基座",
        "柱头",
        "柱身",
        "立柱",
        "罗马柱",
        "pedestal",
        "plinth",
        "column_base",
        "column",
        "pillar",
        "capital",
        "shaft",
    ],
    &[
        "书架",
        "空书架",
        "书柜",
        "壁龛",
        "收纳格",
        "bookshelf",
        "empty_shelf",
        "shelf",
        "cabinet",
        "loom",
        "library",
    ],
    &[
        "吊灯",
        "路灯",
        "街灯",
        "壁灯",
        "灯笼",
        "灯罩",
        "台灯",
        "lamp",
        "lantern",
        "chandelier",
        "sconce",
        "streetlamp",
        "pendant",
        "light",
        "globe",
    ],
    &[
        "烟囱",
        "壁炉",
        "炉灶",
        "火盆",
        "排烟",
        "chimney",
        "fireplace",
        "hearth",
        "stove",
        "brazier",
        "flue",
        "campfire",
    ],
    &[
        "车轮",
        "滑轮",
        "齿轮",
        "绞盘",
        "手推车",
        "wheel",
        "pulley",
        "gear",
        "cog",
        "winch",
        "cart",
        "grindstone",
    ],
    &[
        "护墙板",
        "木饰板",
        "木板",
        "柜门",
        "护墙",
        "wainscot",
        "wood_panel",
        "panel",
        "barrel",
        "plank",
    ],
    &[
        "拼花",
        "地砖",
        "花砖",
        "釉面砖",
        "镶边",
        "parquet",
        "tile",
        "glazed",
        "mosaic",
        "framed",
    ],
    &[
        "榻榻米",
        "草席",
        "藤编",
        "茅草",
        "绳捆",
        "tatami",
        "woven",
        "rattan",
        "thatch",
        "straw",
        "bamboo",
        "kelp",
    ],
    &[
        "浮雕",
        "雕花",
        "回纹",
        "腰线",
        "拱心石",
        "雕纹",
        "relief",
        "carved",
        "chiseled",
        "frieze",
        "keystone",
        "medallion",
    ],
    &[
        "塔尖",
        "宝顶",
        "尖顶",
        "脊饰",
        "避雷针",
        "塔刹",
        "finial",
        "spire",
        "lightning_rod",
        "tip",
        "orb",
    ],
    &[
        "铁板",
        "铆钉",
        "通风口",
        "配电箱",
        "仪表盘",
        "metal_plate",
        "rivet",
        "vent",
        "breaker",
        "console",
        "gauge",
        "blast_furnace",
    ],
    &[
        "花盆",
        "水池",
        "洗手台",
        "盆槽",
        "陶罐",
        "花瓶",
        "planter",
        "pot",
        "basin",
        "sink",
        "cauldron",
        "urn",
        "vase",
        "composter",
    ],
    &[
        "管道",
        "铜管",
        "铁链",
        "拉索",
        "天线",
        "排水管",
        "pipe",
        "chain",
        "rod",
        "cable",
        "antenna",
        "downspout",
    ],
    &[
        "椅子", "座椅", "沙发", "长椅", "桌子", "书桌", "吧台", "chair", "seat", "sofa", "bench",
        "table", "desk", "counter",
    ],
    &[
        "彩玻",
        "彩绘玻璃",
        "花窗",
        "玫瑰窗",
        "尖拱窗",
        "玻璃",
        "采光",
        "stained_glass",
        "glass",
        "window",
        "window_glazing",
        "lancet",
        "rose",
    ],
    &[
        "招牌",
        "指示牌",
        "牌匾",
        "挂牌",
        "暖帘",
        "hanging_sign",
        "sign",
        "shop",
        "plaque",
        "noren",
    ],
    &[
        "墙面",
        "外墙",
        "砌筑",
        "墙体主材",
        "wall_cladding",
        "cladding",
        "masonry",
        "brick",
        "plaster",
    ],
    &[
        "屋顶",
        "屋面",
        "瓦材",
        "瓦片",
        "琉璃瓦",
        "roof_tile",
        "roof",
        "shingle",
        "tile",
        "eave",
    ],
    &[
        "地面",
        "地板",
        "铺装",
        "广场砖",
        "floor_paving",
        "floor",
        "paving",
        "decking",
        "planks",
    ],
    &[
        "牌坊",
        "鸟居",
        "影壁",
        "照壁",
        "石狮",
        "垂花门",
        "paifang",
        "torii",
        "screen_wall",
        "guardian_lion",
        "festoon_gate",
    ],
    &[
        "马车",
        "货车",
        "汽车",
        "列车",
        "火车",
        "帆船",
        "划艇",
        "飞艇",
        "穿梭机",
        "载具",
        "carriage",
        "wagon",
        "car",
        "truck",
        "train",
        "locomotive",
        "ship",
        "boat",
        "airship",
        "shuttle",
        "vehicle",
    ],
    &[
        "红绿灯",
        "公交站",
        "电话亭",
        "消防栓",
        "空调",
        "太阳能",
        "冷却塔",
        "扶梯",
        "traffic_light",
        "bus_stop",
        "phone_booth",
        "hydrant",
        "hvac",
        "solar",
        "cooling_tower",
        "escalator",
    ],
    &[
        "赛博",
        "全息",
        "霓虹",
        "服务器",
        "反应堆",
        "气闸",
        "机械臂",
        "cyberpunk",
        "hologram",
        "neon",
        "server",
        "reactor",
        "airlock",
        "mech_arm",
        "scifi",
    ],
    &[
        "风车",
        "水车",
        "磨坊",
        "蜂场",
        "酒窖",
        "谷仓",
        "马厩",
        "攻城",
        "windmill",
        "waterwheel",
        "mill",
        "apiary",
        "winery",
        "barn",
        "stable",
        "trebuchet",
        "ballista",
    ],
    &[
        "假山",
        "枯山水",
        "瀑布",
        "喷泉",
        "吊桥",
        "踏步石",
        "挡土墙",
        "rockery",
        "karesansui",
        "waterfall",
        "fountain",
        "suspension_bridge",
        "stepping_stone",
        "retaining_wall",
    ],
    &[
        "祭坛",
        "王座",
        "钟楼",
        "法阵",
        "占星",
        "水晶",
        "altar",
        "throne",
        "belfry",
        "bell_tower",
        "rune_circle",
        "orrery",
        "crystal",
    ],
    &[
        "老虎窗",
        "脊兽",
        "悬鱼",
        "飞檐",
        "翘角",
        "dormer",
        "ridge_beast",
        "gable_pendant",
        "flying_eave",
    ],
];

pub(crate) fn expand_token_synonyms(tok: &str) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    let is_ascii = tok.is_ascii();
    if is_ascii
        && (tok.len() <= 2
            || matches!(
                tok,
                "the" | "and" | "for" | "with" | "from" | "into" | "onto" | "this" | "that" | "not"
            ))
    {
        return out;
    }
    let tok_stem = if is_ascii && tok.len() >= 4 && tok.ends_with('s') && !tok.ends_with("ss") {
        &tok[..tok.len() - 1]
    } else {
        tok
    };
    for group in ARCH_SYNONYM_GROUPS {
        let hit = group.iter().any(|&w| {
            if w == tok || w == tok_stem {
                return true;
            }
            if is_ascii {
                let w_stem =
                    if w.is_ascii() && w.len() >= 4 && w.ends_with('s') && !w.ends_with("ss") {
                        &w[..w.len() - 1]
                    } else {
                        w
                    };
                if w_stem == tok_stem {
                    return true;
                }
                tok.len() >= 5
                    && w.is_ascii()
                    && (w.contains(tok) || (w.len() >= 5 && tok.contains(w)))
            } else {
                tok.chars().count() >= 2 && (w.contains(tok) || tok.contains(w))
            }
        });
        if hit {
            for &w in *group {
                if !out.contains(&w) {
                    out.push(w);
                }
            }
        }
    }
    out
}

pub(super) fn build_entry_haystack(e: &AffordanceEntry) -> String {
    let mut hay = format!(
        "{} {} {} {} {}",
        e.id.to_lowercase(),
        e.name_en.to_lowercase(),
        e.name_zh.to_lowercase(),
        e.shape_archetype,
        e.tags.join(" ")
    );
    for m in &e.metaphors {
        hay.push(' ');
        hay.push_str(&m.role.to_lowercase());
        hay.push(' ');
        hay.push_str(&m.label_zh.to_lowercase());
        hay.push(' ');
        hay.push_str(&m.label_en.to_lowercase());
    }
    for t in &e.exposed_face_tips {
        hay.push(' ');
        hay.push_str(&t.metaphor_zh.to_lowercase());
        hay.push(' ');
        hay.push_str(&t.metaphor_en.to_lowercase());
    }
    for tp in &e.tree_paths {
        hay.push(' ');
        hay.push_str(tp);
    }
    hay
}

/// Count how many query tokens match `hay` directly OR via the ZH↔EN architectural synonym bridge.
pub(crate) fn count_query_token_hits(hay: &str, q_tokens: &[String]) -> (usize, usize) {
    let mut matched_tokens = 0usize;
    let mut direct_hits = 0usize;
    for tok in q_tokens {
        if hay.contains(tok.as_str()) {
            matched_tokens += 1;
            direct_hits += 1;
        } else {
            let syns = expand_token_synonyms(tok);
            if syns.iter().any(|&s| hay.contains(s)) {
                matched_tokens += 1;
            }
        }
    }
    (matched_tokens, direct_hits)
}

pub(super) fn entry_matches_non_query_filters(e: &AffordanceEntry, q: &AffordanceQuery) -> bool {
    match q.scope.as_str() {
        "vanilla" => {
            if !e.is_vanilla {
                return false;
            }
        }
        "mod" if e.is_vanilla => {
            return false;
        }
        _ => {}
    }
    if let Some(ref ns) = q.namespace {
        let nsl = ns.trim().to_lowercase();
        if !nsl.is_empty() && nsl != "all" && e.namespace != nsl {
            return false;
        }
    }
    if q.non_full_only && !e.is_non_full_detail {
        return false;
    }
    if q.exclude_gravity && e.has_gravity {
        return false;
    }
    if q.emissive_only && !e.emissive {
        return false;
    }
    if q.transparent_only && !e.transparent {
        return false;
    }
    if let Some(ref sh) = q.shape {
        let s = sh.trim().to_lowercase();
        if !s.is_empty() {
            let ok = match s.as_str() {
                "emissive" | "light" => e.emissive,
                "transparent" | "glass" => e.transparent,
                "decor" | "prop" => e.is_non_full_detail,
                other => {
                    e.shape_hint == other
                        || e.shape_archetype == other
                        || e.shape_archetype.contains(other)
                }
            };
            if !ok {
                return false;
            }
        }
    }
    if let Some(ref col) = q.color {
        let c = col.trim().to_lowercase();
        if !c.is_empty() && !color_bucket_matches_rgb(e.rgb, &c) {
            return false;
        }
    }
    if let Some(ref sc) = q.scale {
        let sl = sc.trim().to_lowercase();
        if !sl.is_empty() {
            let need = format!("by_scale/{}", sl);
            if !e.tree_paths.iter().any(|p| p == &need) {
                return false;
            }
        }
    }
    if let Some(ref r) = q.role {
        let rl = r.trim().to_lowercase();
        if !rl.is_empty() {
            let syns = expand_token_synonyms(&rl);
            let ok = e.metaphors.iter().any(|m| {
                let m_role = m.role.to_lowercase();
                let m_en = m.label_en.to_lowercase();
                let m_zh = m.label_zh.to_lowercase();
                m_role.contains(&rl)
                    || m_en.contains(&rl)
                    || m_zh.contains(&rl)
                    || syns
                        .iter()
                        .any(|&s| m_role.contains(s) || m_en.contains(s) || m_zh.contains(s))
            }) || e
                .tree_paths
                .iter()
                .any(|p| p.contains(&rl) || syns.iter().any(|&s| p.contains(s)));
            if !ok {
                return false;
            }
        }
    }
    if let Some(ref ef) = q.exposed_face {
        let fl = ef.trim().to_lowercase();
        if !fl.is_empty() {
            let ok = match fl.as_str() {
                "any" | "any_distinct" => e.faces.distinct_faces || !e.exposed_face_tips.is_empty(),
                other => e.exposed_face_tips.iter().any(|t| t.face == other),
            };
            if !ok {
                return false;
            }
        }
    }
    true
}

pub(super) fn entry_to_compact_json(e: &AffordanceEntry, mc_ver: Option<McVersion>) -> Value {
    let visual = format!(
        "{} ({}, L={}, {}, {}x{}x{}, hollow {}%)",
        e.hex,
        e.shape_archetype,
        e.luma,
        e.roughness,
        e.bbox[0],
        e.bbox[1],
        e.bbox[2],
        e.hollow_pct
    );
    let mut obj = json!({
        "id": e.id,
        "name_en": e.name_en,
        "name_zh": e.name_zh,
        "vanilla": e.is_vanilla,
        "shape": e.shape_hint,
        "shape_archetype": e.shape_archetype,
        "morph_family": e.morph_family,
        "terrain_tags": e.terrain_tags,
        "cultural_signifiers": e.cultural_signifiers,
        "hex": e.hex,
        "luma": e.luma,
        "roughness": e.roughness,
        "bbox": e.bbox,
        "hollow_pct": e.hollow_pct,
        "emissive": e.emissive,
        "transparent": e.transparent,
        "has_gravity": e.has_gravity,
        "visual": visual,
        "faces": {
            "distinct": e.faces.distinct_faces,
            "top": format!("{} ({})", e.faces.top_hex, e.faces.top_pattern),
            "side": format!("{} ({})", e.faces.side_hex, e.faces.side_pattern),
            "bottom": format!("{} ({})", e.faces.bottom_hex, e.faces.bottom_pattern),
        },
        "tree_paths": e.tree_paths,
    });
    if !e.metaphors.is_empty() {
        obj["metaphors"] = json!(e.metaphors);
    }
    if !e.exposed_face_tips.is_empty() {
        obj["exposed_face_tips"] = json!(e.exposed_face_tips);
    }
    if let Some(ver) = mc_ver {
        let (compat, sub) = check_version_compat(&e.id, ver);
        if let Some(s) = sub {
            obj["version_fallback"] = json!({
                "mc_version": ver.as_str(),
                "native": compat,
                "use_block": format!("minecraft:{}", s),
            });
        }
    }
    obj
}

pub(super) fn build_tree_toc(
    idx: &AffordanceIndex,
    prefix: &str,
    max_depth: usize,
    matched_set: &BTreeSet<usize>,
) -> Vec<Value> {
    let base_depth = if prefix.is_empty() {
        0
    } else {
        prefix.split('/').filter(|s| !s.is_empty()).count()
    };
    let mut children: BTreeMap<String, usize> = BTreeMap::new();
    for (k, vec_ids) in &idx.tree_index {
        if !prefix.is_empty()
            && (!k.starts_with(prefix)
                || k.len() <= prefix.len()
                || k.as_bytes()[prefix.len()] != b'/')
        {
            continue;
        }
        let d = k.split('/').filter(|s| !s.is_empty()).count();
        if d == base_depth + 1 {
            let cnt = vec_ids.iter().filter(|i| matched_set.contains(i)).count();
            if cnt > 0 {
                children.insert(k.clone(), cnt);
            }
        }
    }

    children
        .into_iter()
        .map(|(path, count)| {
            let (lzh, len) = taxonomy_label(&path);
            let mut node = json!({
                "path": path,
                "label_zh": lzh,
                "label_en": len,
                "count": count,
            });
            if max_depth > 1 {
                let sub = build_tree_toc(idx, &path, max_depth - 1, matched_set);
                if !sub.is_empty() {
                    node["children"] = json!(sub);
                }
            }
            node
        })
        .collect()
}

/// Helper to run one filtered pass over `idx` with optional MC-version guard & AND/OR query scoring.
/// Returns `(matched_scored: Vec<(entry_idx, token_hits, direct_hits)>, used_or_fallback, version_fallbacks)`.
pub(super) fn run_affordance_pass(
    idx: &AffordanceIndex,
    eff_tp: Option<&str>,
    q: &AffordanceQuery,
    q_tokens: &[String],
) -> (Vec<(usize, usize, usize)>, bool, Vec<Value>) {
    let candidate_indices: Vec<usize> = match eff_tp {
        Some(tp) if !tp.is_empty() => idx.tree_index.get(tp).cloned().unwrap_or_default(),
        _ => (0..idx.entries.len()).collect(),
    };

    let mut version_fallbacks: Vec<Value> = Vec::new();
    let mut and_hits: Vec<(usize, usize, usize)> = Vec::new();
    let mut or_hits: Vec<(usize, usize, usize)> = Vec::new();

    for i in candidate_indices {
        let e = &idx.entries[i];
        if !entry_matches_non_query_filters(e, q) {
            continue;
        }
        let (tok_hits, dir_hits) = if q_tokens.is_empty() {
            (0, 0)
        } else {
            let hay = build_entry_haystack(e);
            count_query_token_hits(&hay, q_tokens)
        };
        if !q_tokens.is_empty() && tok_hits == 0 {
            continue;
        }
        // Item 4: MC multi-version compatibility guard!
        if let Some(ver) = q.mc_version {
            let (is_compat, sub_opt) = check_version_compat(&e.id, ver);
            if !is_compat {
                if version_fallbacks.len() < 12
                    && let Some(sub) = sub_opt
                {
                    version_fallbacks.push(json!({
                        "filtered_block": e.id,
                        "mc_version": ver.as_str(),
                        "version_fallback": format!("minecraft:{}", sub),
                    }));
                }
                continue;
            }
        }

        if q_tokens.is_empty() || tok_hits == q_tokens.len() {
            and_hits.push((i, tok_hits, dir_hits));
        } else {
            or_hits.push((i, tok_hits, dir_hits));
        }
    }

    if !and_hits.is_empty() || q_tokens.is_empty() {
        (and_hits, false, version_fallbacks)
    } else if !or_hits.is_empty() {
        (or_hits, true, version_fallbacks)
    } else {
        (Vec::new(), false, version_fallbacks)
    }
}

/// Execute a Level-1 Multi-Dimensional Tree + Filter Search with v1.0.7 Fallbacks:
/// - Fuzzy `tree_path` snapping (`resolved_path`)
/// - Bilingual ZH↔EN architectural synonym bridge + `AND` -> `OR` scored degradation
/// - Progressive constraint relaxation (`scale` -> `color` -> parent `tree_path` -> `exposed_face`)
/// - MC multi-version compatibility filtering + `version_fallbacks`
pub fn query_affordance_tree(idx: &AffordanceIndex, q: &AffordanceQuery) -> Value {
    let q_tokens: Vec<String> = q
        .query
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_lowercase()
        .split_whitespace()
        .map(|s| s.to_string())
        .collect();

    // Item 1a: Fuzzy tree_path resolution
    let orig_tp = q
        .tree_path
        .as_deref()
        .map(|s| s.trim().trim_matches('/').to_lowercase());
    let (resolved_tp, tp_was_corrected) = match orig_tp.as_deref() {
        Some(raw) if !raw.is_empty() => {
            let (res, corr) = resolve_tree_path(idx, raw);
            (Some(res), corr)
        }
        Some("") => (Some(String::new()), false),
        _ => (None, false),
    };

    // Initial strict pass
    let mut eff_q = q.clone();
    let mut eff_tp = resolved_tp.clone();
    let mut relaxed_filters: Vec<String> = Vec::new();
    let (mut scored, mut used_or, mut version_fallbacks) =
        run_affordance_pass(idx, eff_tp.as_deref(), &eff_q, &q_tokens);

    // Item 1b: Progressive Constraint Relaxation (`scale` -> `color` -> parent `tree_path` -> `exposed_face`)
    // Only triggers when intersection yields 0 AND at least one relaxable constraint is present!
    let has_relaxable = eff_q.scale.as_deref().is_some_and(|s| !s.trim().is_empty())
        || eff_q.color.as_deref().is_some_and(|s| !s.trim().is_empty())
        || eff_tp.as_deref().is_some_and(|s| s.contains('/'))
        || eff_q
            .exposed_face
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty());

    if scored.is_empty() && has_relaxable {
        if eff_q.scale.as_deref().is_some_and(|s| !s.trim().is_empty()) {
            eff_q.scale = None;
            relaxed_filters.push("scale".to_string());
            let (s2, u2, vf2) = run_affordance_pass(idx, eff_tp.as_deref(), &eff_q, &q_tokens);
            scored = s2;
            used_or = u2;
            if version_fallbacks.is_empty() {
                version_fallbacks = vf2;
            }
        }
        if scored.is_empty() && eff_q.color.as_deref().is_some_and(|s| !s.trim().is_empty()) {
            eff_q.color = None;
            relaxed_filters.push("color".to_string());
            let (s2, u2, vf2) = run_affordance_pass(idx, eff_tp.as_deref(), &eff_q, &q_tokens);
            scored = s2;
            used_or = u2;
            if version_fallbacks.is_empty() {
                version_fallbacks = vf2;
            }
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
            let (s2, u2, vf2) = run_affordance_pass(idx, eff_tp.as_deref(), &eff_q, &q_tokens);
            scored = s2;
            used_or = u2;
            if version_fallbacks.is_empty() {
                version_fallbacks = vf2;
            }
        }
        if scored.is_empty()
            && eff_q
                .exposed_face
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
        {
            eff_q.exposed_face = None;
            relaxed_filters.push("exposed_face".to_string());
            let (s2, u2, vf2) = run_affordance_pass(idx, eff_tp.as_deref(), &eff_q, &q_tokens);
            scored = s2;
            used_or = u2;
            if version_fallbacks.is_empty() {
                version_fallbacks = vf2;
            }
        }
    }

    // Sort: token hit count (for OR fallback) -> direct hit boost -> curated hero richness -> alphabetical!
    scored.sort_by(|&(a, ah, ad), &(b, bh, bd)| {
        bh.cmp(&ah)
            .then_with(|| bd.cmp(&ad))
            .then_with(|| {
                let ea = &idx.entries[a];
                let eb = &idx.entries[b];
                (eb.exposed_face_tips.len() * 3
                    + eb.metaphors.len() * 2
                    + usize::from(eb.is_non_full_detail))
                .cmp(
                    &(ea.exposed_face_tips.len() * 3
                        + ea.metaphors.len() * 2
                        + usize::from(ea.is_non_full_detail)),
                )
            })
            .then_with(|| idx.entries[a].id.cmp(&idx.entries[b].id))
    });

    let matched: Vec<usize> = scored.iter().map(|&(i, _, _)| i).collect();
    let matched_set: BTreeSet<usize> = matched.iter().copied().collect();
    let total_matched = matched.len();

    let tp_prefix = eff_tp.as_deref().unwrap_or("");
    let depth = if q.depth == 0 { 2 } else { q.depth.clamp(1, 3) };
    let child_nodes = if eff_tp.is_some() {
        build_tree_toc(idx, tp_prefix, depth, &matched_set)
    } else {
        Vec::new()
    };

    let lim = if q.limit == 0 {
        30
    } else {
        q.limit.clamp(1, 200)
    };
    let return_blocks = match eff_tp.as_deref() {
        Some("")
            if q_tokens.is_empty()
                && q.role.is_none()
                && q.exposed_face.is_none()
                && q.shape.is_none()
                && q.color.is_none()
                && q.scale.is_none()
                && !q.non_full_only
                && !q.emissive_only
                && !q.transparent_only
                && !q.exclude_gravity =>
        {
            Vec::new()
        }
        Some(_) if !child_nodes.is_empty() && q_tokens.is_empty() && q.limit == 0 => matched
            .iter()
            .skip(q.offset)
            .take(12)
            .map(|&i| entry_to_compact_json(&idx.entries[i], q.mc_version))
            .collect(),
        _ => matched
            .iter()
            .skip(q.offset)
            .take(lim)
            .map(|&i| entry_to_compact_json(&idx.entries[i], q.mc_version))
            .collect(),
    };

    let mut resp = json!({
        "mode": "level1_visual_affordance_tree",
        "scope": if q.scope.is_empty() { "all" } else { q.scope.as_str() },
        "total_indexed": idx.entries.len(),
        "total_matched": total_matched,
        "offset": q.offset,
        "returned": return_blocks.len(),
    });
    if let Some(ver) = q.mc_version {
        resp["mc_version"] = json!(ver.as_str());
    }
    if let Some(ref tp) = eff_tp {
        resp["tree_path"] = json!(tp);
        if !tp.is_empty() {
            let (lzh, len) = taxonomy_label(tp);
            resp["node_label_zh"] = json!(lzh);
            resp["node_label_en"] = json!(len);
        }
        if !child_nodes.is_empty() {
            resp["tree"] = json!(child_nodes);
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
    if !version_fallbacks.is_empty() {
        resp["version_fallbacks"] = json!(version_fallbacks);
    }
    if !return_blocks.is_empty() {
        resp["blocks"] = json!(return_blocks);
        let sample_entries: Vec<&AffordanceEntry> = matched
            .iter()
            .skip(q.offset)
            .take(lim.max(12))
            .map(|&i| &idx.entries[i])
            .collect();
        if sample_entries.len() >= 2 {
            resp["family_cluster_summary"] = build_family_cluster_summary(&sample_entries);
        }
    }
    resp["tip"] = json!(
        "v1.1.1 One-to-Many Material Family Guidance: treat matched blocks as a visual family distribution (`family_cluster_summary`) rather than 1 rigid hardcoded block — keep shared visual invariants while freely varying tone/grain/weathering! Visually inspect picks with `ouranix_capture_camera(preset='render_block_states', states=[...])`."
    );
    resp
}

/// v1.1.1 Level-1 One-to-Many Material Family Invariant & Variation Summary.
/// Extracts shared visual invariants (shape/luma/roughness/morph_family/terrain/culture consensus)
/// and variation axes across multiple matched candidate blocks so agents learn material-family syntax
/// instead of locking onto a single rigid lookup result.
pub fn build_family_cluster_summary(entries: &[&AffordanceEntry]) -> Value {
    let n = entries.len().max(1);
    let mut shape_cnt: HashMap<&str, usize> = HashMap::new();
    let mut rough_cnt: HashMap<&str, usize> = HashMap::new();
    let mut morph_cnt: HashMap<&str, usize> = HashMap::new();
    let mut terrain_cnt: HashMap<&str, usize> = HashMap::new();
    let mut culture_cnt: HashMap<&str, usize> = HashMap::new();
    let mut luma_min = u8::MAX;
    let mut luma_max = u8::MIN;
    let mut hex_set: Vec<String> = Vec::new();
    let mut gravity_count = 0usize;

    for e in entries {
        *shape_cnt.entry(e.shape_archetype.as_str()).or_insert(0) += 1;
        *rough_cnt.entry(e.roughness.as_str()).or_insert(0) += 1;
        if !e.morph_family.is_empty() {
            *morph_cnt.entry(e.morph_family.as_str()).or_insert(0) += 1;
        }
        for t in &e.terrain_tags {
            *terrain_cnt.entry(t.as_str()).or_insert(0) += 1;
        }
        for c in &e.cultural_signifiers {
            *culture_cnt.entry(c.as_str()).or_insert(0) += 1;
        }
        luma_min = luma_min.min(e.luma);
        luma_max = luma_max.max(e.luma);
        if !hex_set.contains(&e.hex) && hex_set.len() < 8 {
            hex_set.push(e.hex.clone());
        }
        if e.has_gravity {
            gravity_count += 1;
        }
    }

    let top_keys = |map: &HashMap<&str, usize>, min_ratio: f32, max_take: usize| -> Vec<String> {
        let mut pairs: Vec<(&str, usize)> = map.iter().map(|(&k, &v)| (k, v)).collect();
        pairs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        pairs
            .into_iter()
            .filter(|(_, c)| (*c as f32) / (n as f32) >= min_ratio)
            .take(max_take)
            .map(|(k, _)| k.to_string())
            .collect()
    };

    let all_keys = |map: &HashMap<&str, usize>, max_take: usize| -> Vec<String> {
        let mut pairs: Vec<(&str, usize)> = map.iter().map(|(&k, &v)| (k, v)).collect();
        pairs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        pairs
            .into_iter()
            .take(max_take)
            .map(|(k, _)| k.to_string())
            .collect()
    };

    json!({
        "paradigm": "one_to_many_material_family",
        "sample_count": entries.len(),
        "shared_visual_invariants": {
            "dominant_shape_archetypes": top_keys(&shape_cnt, 0.4, 3),
            "luma_range": [luma_min, luma_max],
            "dominant_roughness": top_keys(&rough_cnt, 0.4, 2),
            "shared_morph_families": top_keys(&morph_cnt, 0.35, 3),
            "shared_terrain_tags": top_keys(&terrain_cnt, 0.35, 3),
            "shared_cultural_signifiers": top_keys(&culture_cnt, 0.35, 3),
            "gravity_safe_ratio": (((n - gravity_count) as f32 / n as f32) * 100.0).round() / 100.0
        },
        "variation_axes": {
            "distinct_hex_tones": hex_set,
            "roughness_variants": all_keys(&rough_cnt, 4),
            "morph_family_variants": all_keys(&morph_cnt, 6),
            "shape_variants": all_keys(&shape_cnt, 5)
        },
        "guidance": "Treat these matched blocks as a cohesive material family rather than 1 rigid hardcoded block — preserve the shared value/shape/cultural invariants while freely blending tones, weathering, or grain."
    })
}
