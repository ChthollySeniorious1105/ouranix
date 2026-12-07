use super::*;

/// Select a maximally diverse One-to-Many reference cluster (`K = 2..=8`) from matched recipes
/// and automatically induce their `shared_invariants` (family grammar) and `variation_axes`
/// (freedom space), intentionally omitting raw voxel coordinates to prevent verbatim copy-paste!
pub fn study_detail_cluster(
    candidates: &[MicroDetailRecipe],
    target_count: usize,
    context_label: &str,
) -> (Vec<MicroDetailRecipe>, Value) {
    study_detail_cluster_with_seed(candidates, target_count, context_label, None)
}

/// Seeded variant of `study_detail_cluster` (v1.1.2):
/// When `seed_opt` is `Some(seed)`, rotates the MMR starting anchor across the top `min(12, len)`
/// relevant candidates instead of always locking onto `candidates[0]`, preventing deterministic
/// Layer-1 recall collapse across repeated same-prompt runs while staying 100% reproducible per seed!
pub fn study_detail_cluster_with_seed(
    candidates: &[MicroDetailRecipe],
    target_count: usize,
    context_label: &str,
    seed_opt: Option<u64>,
) -> (Vec<MicroDetailRecipe>, Value) {
    let k = target_count.clamp(2, 8).min(candidates.len());
    if candidates.is_empty() {
        return (
            Vec::new(),
            json!({
                "mode": "study_cluster",
                "paradigm": "one_to_many_invariant_induction",
                "context": context_label,
                "cluster_size": 0,
                "specimens": [],
                "tip": "No matching L2 recipes found; broaden `tree_path`, `style`, or `semantic_query` to retrieve a 3..6 specimen family cluster."
            }),
        );
    }

    // Greedy Max-Min Diversity (MMR) selection: pick starting seed anchor (rotated by `seed_opt`
    // within top-12 relevant candidates when provided), then iteratively maximize minimum dissimilarity!
    let mut selected: Vec<MicroDetailRecipe> = Vec::with_capacity(k);
    let mut used: Vec<bool> = vec![false; candidates.len()];
    let top_anchor_pool = candidates.len().min(12);
    let first_idx = match seed_opt {
        Some(s) if top_anchor_pool > 1 => (s as usize) % top_anchor_pool,
        _ => 0,
    };
    selected.push(candidates[first_idx].clone());
    used[first_idx] = true;

    // Limit candidate scan pool to top 64 relevant matches so relevance stays high while diversity is maximized
    let scan_pool = candidates.len().min(64);
    while selected.len() < k {
        let mut best_idx: Option<usize> = None;
        let mut best_score = -1.0f32;
        for i in 0..scan_pool {
            if used[i] {
                continue;
            }
            let min_dist = selected
                .iter()
                .map(|s| recipe_structural_dissimilarity(s, &candidates[i]))
                .fold(1.0f32, f32::min);
            // Slight relevance tie-breaker favoring earlier ranked items when dissimilarity ties
            let rel_bonus = 0.08 * (1.0 - (i as f32 / scan_pool.max(1) as f32));
            let combined = min_dist + rel_bonus;
            if combined > best_score {
                best_score = combined;
                best_idx = Some(i);
            }
        }
        if let Some(bi) = best_idx {
            used[bi] = true;
            selected.push(candidates[bi].clone());
        } else {
            break;
        }
    }

    // Compute mean pairwise structural diversity across chosen cluster
    let mut pair_sum = 0.0f32;
    let mut pair_cnt = 0usize;
    for i in 0..selected.len() {
        for j in (i + 1)..selected.len() {
            pair_sum += recipe_structural_dissimilarity(&selected[i], &selected[j]);
            pair_cnt += 1;
        }
    }
    let cluster_diversity = if pair_cnt > 0 {
        (pair_sum / pair_cnt as f32 * 1000.0).round() / 1000.0
    } else {
        0.0
    };

    // Induce Shared Invariants vs Variation Axes across the K specimens
    let n = selected.len() as f32;
    let mut role_freq: HashMap<String, usize> = HashMap::new();
    let mut joint_freq: HashMap<String, usize> = HashMap::new();
    let mut tag_freq: HashMap<String, usize> = HashMap::new();
    let mut style_freq: HashMap<String, usize> = HashMap::new();
    let mut mount_freq: HashMap<String, usize> = HashMap::new();
    let mut support_freq: HashMap<String, usize> = HashMap::new();
    let mut gestalt_set: BTreeSet<String> = BTreeSet::new();
    let mut sub_branches: BTreeSet<String> = BTreeSet::new();
    let mut high_rc_anchors: Vec<String> = Vec::new();

    let (mut w_min, mut w_max) = (i32::MAX, i32::MIN);
    let (mut h_min, mut h_max) = (i32::MAX, i32::MIN);
    let (mut d_min, mut d_max) = (i32::MAX, i32::MIN);
    let (mut hw_min, mut hw_max) = (f32::MAX, f32::MIN);

    // Common branch prefix
    let mut prefix_parts: Vec<String> = selected[0]
        .tree_path
        .split('/')
        .map(|s| s.to_string())
        .collect();
    for rec in &selected[1..] {
        let parts: Vec<&str> = rec.tree_path.split('/').collect();
        let mut keep = 0usize;
        while keep < prefix_parts.len() && keep < parts.len() && prefix_parts[keep] == parts[keep] {
            keep += 1;
        }
        prefix_parts.truncate(keep);
    }
    let common_branch_prefix = prefix_parts.join("/");

    let mut specimens_json: Vec<Value> = Vec::with_capacity(selected.len());
    for rec in &selected {
        let roles = recipe_material_roles(rec);
        for r in &roles {
            *role_freq.entry(r.clone()).or_insert(0) += 1;
        }
        for (k_j, v_j) in &rec.joints {
            *joint_freq.entry(format!("{}:{}", k_j, v_j)).or_insert(0) += 1;
        }
        for t in &rec.semantic_tags {
            *tag_freq.entry(t.clone()).or_insert(0) += 1;
        }
        for st in &rec.styles {
            *style_freq.entry(st.clone()).or_insert(0) += 1;
        }
        *mount_freq.entry(rec.mount.clone()).or_insert(0) += 1;
        if !rec.support_need.is_empty() {
            *support_freq.entry(rec.support_need.clone()).or_insert(0) += 1;
        }
        if !rec.gestalt_strategy.is_empty() {
            gestalt_set.insert(rec.gestalt_strategy.clone());
        }
        sub_branches.insert(rec.tree_path.clone());
        if rec.rc >= 0.70 {
            let anchor_desc = format!("{} (rc={:.2}, {})", rec.name_en, rec.rc, rec.tree_path);
            if high_rc_anchors.len() < 6 {
                high_rc_anchors.push(anchor_desc);
            }
        }
        w_min = w_min.min(rec.size[0]);
        w_max = w_max.max(rec.size[0]);
        h_min = h_min.min(rec.size[1]);
        h_max = h_max.max(rec.size[1]);
        d_min = d_min.min(rec.size[2]);
        d_max = d_max.max(rec.size[2]);
        let hw = (rec.size[1].max(1) as f32) / (rec.size[0].max(rec.size[2]).max(1) as f32);
        hw_min = hw_min.min(hw);
        hw_max = hw_max.max(hw);

        // Intentionally abstract summary — NO raw voxel array so agent learns principles instead of pasting!
        specimens_json.push(json!({
            "id": rec.id,
            "name_en": rec.name_en,
            "name_zh": rec.name_zh,
            "tree_path": rec.tree_path,
            "scale": rec.scale,
            "size": rec.size,
            "mount": rec.mount,
            "rc": (rec.rc * 100.0).round() / 100.0,
            "support_need": rec.support_need,
            "joints": rec.joints,
            "semantic_tags": rec.semantic_tags,
            "gestalt_strategy": rec.gestalt_strategy,
            "material_roles": roles.into_iter().collect::<Vec<_>>(),
            "description_zh": rec.description_zh
        }));
    }

    let split_common_vs_variant =
        |freq: &HashMap<String, usize>, thresh: f32| -> (Vec<String>, Vec<String>) {
            let mut common = Vec::new();
            let mut variant = Vec::new();
            let mut pairs: Vec<(&String, &usize)> = freq.iter().collect();
            pairs.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
            for (k_str, &cnt) in pairs {
                if (cnt as f32) / n >= thresh {
                    common.push(k_str.clone());
                } else {
                    variant.push(k_str.clone());
                }
            }
            (common, variant)
        };

    let (shared_roles, variant_roles) = split_common_vs_variant(&role_freq, 0.50);
    let (shared_joints, variant_joints) = split_common_vs_variant(&joint_freq, 0.50);
    let (shared_tags, variant_tags) = split_common_vs_variant(&tag_freq, 0.50);
    let (shared_styles, _) = split_common_vs_variant(&style_freq, 0.50);
    let (shared_mounts, variant_mounts) = split_common_vs_variant(&mount_freq, 0.50);
    let (shared_supports, _) = split_common_vs_variant(&support_freq, 0.50);

    let report = json!({
        "mode": "study_cluster",
        "paradigm": "one_to_many_invariant_induction",
        "context": context_label,
        "used_seed": seed_opt,
        "pool_matched": candidates.len(),
        "cluster_size": selected.len(),
        "cluster_diversity_score": cluster_diversity,
        "raw_voxels_omitted": true,
        "do_not_copy_protocol": "DO NOT paste or copy any single specimen verbatim! Learn the `shared_invariants` (family grammar: proportions, material roles, structural logic, identity anchors) and explore `variation_axes` (silhouettes, sub-forms, topology, accent materials) to synthesize a BRAND-NEW N+1th build tailored to the current site, scale, and neighboring buildings.",
        "shared_invariants": {
            "common_branch_prefix": common_branch_prefix,
            "shared_material_roles": shared_roles,
            "shared_structural_joints": shared_joints,
            "shared_semantic_tags": shared_tags,
            "consensus_styles": shared_styles,
            "consensus_mount": shared_mounts,
            "consensus_support_need": shared_supports,
            "high_rc_identity_anchors": high_rc_anchors,
            "proportion_envelope": {
                "width_range": [w_min, w_max],
                "height_range": [h_min, h_max],
                "depth_range": [d_min, d_max],
                "height_to_width_ratio_range": [
                    (hw_min * 100.0).round() / 100.0,
                    (hw_max * 100.0).round() / 100.0
                ]
            }
        },
        "variation_axes": {
            "distinct_sub_branches": sub_branches.into_iter().collect::<Vec<_>>(),
            "interchangeable_material_accents": variant_roles,
            "optional_joint_variants": variant_joints,
            "optional_semantic_roles": variant_tags,
            "mount_variants": variant_mounts,
            "composition_strategies_observed": gestalt_set.into_iter().collect::<Vec<_>>(),
            "composition_freedom_note": "Gestalt strategies (similarity/proximity/continuity/closure) are heuristics, NOT rigid bans — controlled random variation, asymmetric massing, and organic cross-combination are explicitly encouraged when serving site narrative."
        },
        "specimens": specimens_json
    });

    (selected, report)
}

// ============================================================================
// v1.1.2 Stochastic Prompt Chunk Perturbation ("词块拆解 + 冲突屏蔽 + 概率硬修饰 / 留白")
// Breaks LLM semantic mode collapse on identical/repeated prompts while strictly
// preserving 100% of original prompt intent & user-locked constraints.
// Default ON (`enabled: true, intensity: 0.45`); controllable via Ouranix Studio slider
// or per-call `perturb_prompt=false` / `intensity=0.0..1.0`.
// ============================================================================

static PERTURB_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn next_entropy_seed() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    let seq = PERTURB_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut x = nanos ^ seq.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptPerturbConfig {
    /// Global default switch (v1.1.2: default `true`; user/agent can disable when strict literal adherence is desired).
    pub enabled: bool,
    /// Continuous intensity slider in `0.0..=1.0` (default `0.45` = balanced).
    /// 0.0 = off, ~0.25 = subtle (1 mod, ~69% blank), ~0.45 = balanced (2 mods, ~56% blank), ~0.75 = bold (3 mods, ~36% blank).
    pub intensity: f32,
}

impl Default for PromptPerturbConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            intensity: 0.45,
        }
    }
}

impl PromptPerturbConfig {
    pub fn effective_leave_blank_prob(&self) -> f32 {
        if !self.enabled || self.intensity <= 0.001 {
            1.0
        } else {
            (0.85 - 0.65 * self.intensity.clamp(0.0, 1.0)).clamp(0.15, 0.90)
        }
    }

    pub fn effective_max_slots(&self) -> usize {
        let t = self.intensity.clamp(0.0, 1.0);
        if !self.enabled || t <= 0.001 {
            0
        } else if t < 0.35 {
            1
        } else if t < 0.68 {
            2
        } else if t < 0.90 {
            3
        } else {
            4
        }
    }

    /// Number of pure physical/geometric orthogonal coordinate axes sampled alongside chunk slots.
    /// Zero hardcoded style/era/motif words — only physical relief, compass orientation, 3D massing & season/light!
    pub fn effective_coord_count(&self) -> usize {
        let t = self.intensity.clamp(0.0, 1.0);
        if !self.enabled || t <= 0.001 {
            0
        } else if t < 0.35 {
            1
        } else if t < 0.68 {
            3
        } else {
            4
        }
    }

    pub fn intensity_label(&self) -> &'static str {
        let t = self.intensity.clamp(0.0, 1.0);
        if !self.enabled || t <= 0.001 {
            "off (关闭)"
        } else if t < 0.35 {
            "subtle (克制)"
        } else if t < 0.68 {
            "balanced (均衡)"
        } else if t < 0.90 {
            "bold (大胆)"
        } else {
            "wild (高探索)"
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "enabled": self.enabled,
            "intensity": (self.intensity.clamp(0.0, 1.0) * 100.0).round() / 100.0,
            "intensity_pct": (self.intensity.clamp(0.0, 1.0) * 100.0).round() as i32,
            "intensity_label": self.intensity_label(),
            "leave_blank_prob": (self.effective_leave_blank_prob() * 100.0).round() / 100.0,
            "max_slots": self.effective_max_slots(),
            "max_coords": self.effective_coord_count(),
            "mode": "open_llm_self_expansion_with_orthogonal_physical_coords"
        })
    }
}

#[derive(Clone, Copy)]
struct PhysicalCoordOpt {
    code: &'static str,
    zh: &'static str,
    en: &'static str,
}

const PHYS_RELIEF_OPTS: &[PhysicalCoordOpt] = &[
    PhysicalCoordOpt {
        code: "flat_ground",
        zh: "平坦开阔地面（0~2格微差，无陡崖无瀑布）",
        en: "flat open ground (0-2b relief, no cliffs or waterfalls)",
    },
    PhysicalCoordOpt {
        code: "gentle_terraces",
        zh: "缓坡微起伏阶地（3~8格温和坡度，无高崖跌瀑）",
        en: "gentle rolling terraces (3-8b slope, no cliff waterfall)",
    },
    PhysicalCoordOpt {
        code: "water_islet",
        zh: "环水孤洲/湖心半岛（建筑坐落水中岛礁或三面临水端头）",
        en: "water-surrounded islet or peninsula (anchored amid open water)",
    },
    PhysicalCoordOpt {
        code: "flat_water_channel",
        zh: "平缓水岸/平直微弯水巷（两岸平齐无山崖瀑布）",
        en: "level waterfront channel / twin flat banks (no mountain cliff)",
    },
    PhysicalCoordOpt {
        code: "steep_ridge_cliff",
        zh: "陡坡山脊/高崖峭壁（15~30+格显著高差）",
        en: "steep ridge or cliff face (15-30+b vertical drop)",
    },
    PhysicalCoordOpt {
        code: "sunken_basin",
        zh: "外高内低下沉盆地/台地凹谷（围合聚气地势）",
        en: "sunken stepped basin / terraced hollow (enclosed outer rim)",
    },
];

const PHYS_ORIENT_OPTS: &[PhysicalCoordOpt] = &[
    PhysicalCoordOpt {
        code: "south",
        zh: "主立面朝南（+Z，建筑主体偏北）",
        en: "primary facade facing South (+Z, massing North)",
    },
    PhysicalCoordOpt {
        code: "east",
        zh: "主立面朝东（+X，建筑主体偏西）",
        en: "primary facade facing East (+X, massing West)",
    },
    PhysicalCoordOpt {
        code: "west",
        zh: "主立面朝西（-X，建筑主体偏东）",
        en: "primary facade facing West (-X, massing East)",
    },
    PhysicalCoordOpt {
        code: "north",
        zh: "主立面朝北（-Z，建筑主体偏南）",
        en: "primary facade facing North (-Z, massing South)",
    },
    PhysicalCoordOpt {
        code: "diagonal_se",
        zh: "主轴东南 45° 斜向展开（破除正交网格）",
        en: "diagonal SE 45-deg primary axis (off-grid layout)",
    },
    PhysicalCoordOpt {
        code: "diagonal_sw",
        zh: "主轴西南 45° 斜向展开（破除正交网格）",
        en: "diagonal SW 45-deg primary axis (off-grid layout)",
    },
];

const PHYS_MASSING_OPTS: &[PhysicalCoordOpt] = &[
    PhysicalCoordOpt {
        code: "horizontal_courtyard",
        zh: "低矮宽广围合院落（内向中庭，高宽比 < 0.5）",
        en: "low wide enclosed courtyard massing (inward court, H/W < 0.5)",
    },
    PhysicalCoordOpt {
        code: "vertical_tower",
        zh: "纵深拔起的多层高耸主焦（垂直天际线，高宽比 > 1.1）",
        en: "tall vertical multi-tier focal massing (vertical skyline, H/W > 1.1)",
    },
    PhysicalCoordOpt {
        code: "linear_street",
        zh: "沿街/沿巷线性带状连排（紧凑界面与转角巷道）",
        en: "compact linear street / alley frontage with corner turn",
    },
    PhysicalCoordOpt {
        code: "asymmetric_cluster",
        zh: "高低错落非对称多体量折角组团（L/U 形主副翼）",
        en: "asymmetric stepped multi-wing L/U cluster",
    },
    PhysicalCoordOpt {
        code: "spanning_bridge_mass",
        zh: "跨通道/跨水架空串联式构筑（以跨体/连廊为主轴）",
        en: "spanning over-channel / elevated gallery-linked composition",
    },
    PhysicalCoordOpt {
        code: "radial_central_pavilion",
        zh: "中心辐射式多边形/十字开敞独栋焦点（四周通透）",
        en: "central radial polygonal / cruciform open focal massing",
    },
];

const PHYS_SEASON_OPTS: &[PhysicalCoordOpt] = &[
    PhysicalCoordOpt {
        code: "spring_morning",
        zh: "春日清晨（柔和晨光、新绿与浅色早花）",
        en: "spring morning (soft dawn light, fresh greenery & blossoms)",
    },
    PhysicalCoordOpt {
        code: "summer_noon",
        zh: "盛夏晴昼（高仰角明影、浓荫深绿高对比）",
        en: "summer bright noon (crisp high-sun shadows, deep lush foliage)",
    },
    PhysicalCoordOpt {
        code: "autumn_dusk",
        zh: "深秋黄昏（低角度暖金斜阳、红黄霜叶）",
        en: "autumn golden dusk (low warm sun, amber & crimson foliage)",
    },
    PhysicalCoordOpt {
        code: "winter_snow",
        zh: "初冬霁雪（冷白轻雪覆顶、室内暖灯冷暖对比）",
        en: "crisp winter snow (snow-dusted roofs & warm interior glow)",
    },
    PhysicalCoordOpt {
        code: "rainy_overcast",
        zh: "烟雨微阴（湿润深色石面青苔、水雾柔光）",
        en: "misty overcast rain (damp dark stone, moss & soft mist light)",
    },
    PhysicalCoordOpt {
        code: "twilight_lantern",
        zh: "暮色蓝调（蓝灰微暮天空、暖黄灯火主控焦点）",
        en: "blue-hour twilight (cool indigo sky, warm architectural glow)",
    },
];

/// Detect physical axes explicitly constrained by the user's original prompt so orthogonal
/// physical dice NEVER contradict locked constraints (e.g., never roll `steep_ridge_cliff` on a waterfront creek brief!).
fn detect_locked_physical_axes(prompt_lower: &str) -> (HashSet<&'static str>, bool) {
    let mut locked: HashSet<&'static str> = HashSet::new();

    // 1. Concrete landform / hydrology cues lock `relief_profile` (note: generic meta-word "地形" does NOT lock!)
    for kw in [
        "水乡",
        "弯溪",
        "临水",
        "河畔",
        "溪畔",
        "运河",
        "水巷",
        "孤岛",
        "湖心",
        "海滨",
        "海岸",
        "悬崖",
        "峭壁",
        "陡崖",
        "峡谷",
        "平地",
        "平原",
        "沙漠",
        "雪山",
        "梯田",
        "山坡",
        "盆地",
        "waterfront",
        "canal",
        "creek",
        "river",
        "island",
        "islet",
        "cliff",
        "canyon",
        "flat ground",
        "plain",
        "desert",
        "coastal",
        "hillside",
        "basin",
    ] {
        if prompt_lower.contains(kw) {
            locked.insert("relief_profile");
            break;
        }
    }

    // 2. Explicit compass facing locks `orientation_axis`
    for kw in [
        "坐北朝南",
        "坐南朝北",
        "坐西朝东",
        "坐东朝西",
        "朝东",
        "朝西",
        "朝北",
        "朝南",
        "面东",
        "面西",
        "面北",
        "面南",
        "斜向45",
        "facing south",
        "facing north",
        "facing east",
        "facing west",
        "diagonal axis",
    ] {
        if prompt_lower.contains(kw) {
            locked.insert("orientation_axis");
            break;
        }
    }

    // 3. Explicit massing topology locks `massing_silhouette`
    for kw in [
        "四合院",
        "围屋",
        "土楼",
        "l形",
        "l型",
        "u形",
        "回字",
        "八角",
        "十字形",
        "连排街",
        "高塔",
        "宝塔",
        "钟塔",
        "灯塔",
        "摩天",
        "courtyard house",
        "octagonal",
        "cruciform",
        "pagoda",
        "tower",
        "skyscraper",
        "rowhouse",
    ] {
        if prompt_lower.contains(kw) {
            locked.insert("massing_silhouette");
            break;
        }
    }
    // Low explicit story count excludes `vertical_tower` without locking other compatible silhouettes!
    let low_story_only = [
        "一层",
        "单层",
        "二层",
        "两层",
        "平房",
        "single-story",
        "one-story",
        "two-story",
        "2-story",
    ]
    .iter()
    .any(|kw| prompt_lower.contains(kw));

    // 4. Explicit season / weather / time-of-day locks `season_light`
    for kw in [
        "春日", "暮春", "初春", "盛夏", "夏日", "深秋", "初秋", "秋意", "冬日", "初冬", "雪景",
        "残雪", "飘雪", "雨夜", "烟雨", "清晨", "黄昏", "傍晚", "夜景", "夜晚", "月夜", "spring",
        "summer", "autumn", "fall ", "winter", "snow", "rainy", "overcast", "morning", "dusk",
        "sunset", "night", "twilight",
    ] {
        if prompt_lower.contains(kw) {
            locked.insert("season_light");
            break;
        }
    }

    (locked, low_story_only)
}

fn sample_orthogonal_physical_coords(
    prompt: &str,
    max_coords: usize,
    is_cjk: bool,
    rng: &mut XorShift64,
) -> (Vec<Value>, Vec<&'static str>, String) {
    if max_coords == 0 {
        return (Vec::new(), Vec::new(), String::new());
    }
    let plower = prompt.to_lowercase();
    let (locked, low_story_only) = detect_locked_physical_axes(&plower);

    let all_axes: &[(&str, &str, &str, &[PhysicalCoordOpt])] = &[
        (
            "relief_profile",
            "地势地貌",
            "Terrain Relief",
            PHYS_RELIEF_OPTS,
        ),
        (
            "orientation_axis",
            "主轴朝向",
            "Orientation",
            PHYS_ORIENT_OPTS,
        ),
        (
            "massing_silhouette",
            "体量轮廓",
            "Massing Silhouette",
            PHYS_MASSING_OPTS,
        ),
        (
            "season_light",
            "时节光影",
            "Season & Light",
            PHYS_SEASON_OPTS,
        ),
    ];

    let mut unlocked: Vec<(&str, &str, &str, &[PhysicalCoordOpt])> = all_axes
        .iter()
        .copied()
        .filter(|(k, _, _, _)| !locked.contains(k))
        .collect();

    // Fisher-Yates shuffle unlocked physical axes so lower intensities sample different subsets per seed
    for i in (1..unlocked.len()).rev() {
        let j = (rng.next_u64() as usize) % (i + 1);
        unlocked.swap(i, j);
    }

    let mut picked_json: Vec<Value> = Vec::new();
    let mut summary_parts: Vec<String> = Vec::new();

    for (axis_key, lbl_zh, lbl_en, opts) in unlocked.into_iter().take(max_coords) {
        let filtered: Vec<PhysicalCoordOpt> = opts
            .iter()
            .copied()
            .filter(|o| {
                !(axis_key == "massing_silhouette" && low_story_only && o.code == "vertical_tower")
            })
            .collect();
        if filtered.is_empty() {
            continue;
        }
        let chosen = filtered[(rng.next_u64() as usize) % filtered.len()];
        if is_cjk {
            summary_parts.push(format!("{}={}", lbl_zh, chosen.zh));
        } else {
            summary_parts.push(format!("{}={}", lbl_en, chosen.en));
        }
        picked_json.push(json!({
            "axis": axis_key,
            "axis_label_zh": lbl_zh,
            "axis_label_en": lbl_en,
            "code": chosen.code,
            "value_zh": chosen.zh,
            "value_en": chosen.en
        }));
    }

    let mut locked_sorted: Vec<&'static str> = locked.into_iter().collect();
    locked_sorted.sort_unstable();
    let summary = summary_parts.join(if is_cjk { "；" } else { "; " });
    (picked_json, locked_sorted, summary)
}

struct XorShift64(u64);
impl XorShift64 {
    fn new(seed: u64) -> Self {
        Self(if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        })
    }
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u64 << 24) as f32)
    }
}

/// Split a ZH/EN prompt into semantic chunks while keeping exact separators for lossless reconstruction.
fn split_prompt_chunks(prompt: &str) -> Vec<(String, String)> {
    // Returns Vec<(chunk_text, trailing_separator)>
    let mut out: Vec<(String, String)> = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = prompt.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if matches!(
            ch,
            '，' | ',' | '、' | '；' | ';' | '+' | '＋' | '。' | '\n'
        ) {
            let mut sep = ch.to_string();
            i += 1;
            while i < chars.len() && chars[i] == ' ' {
                sep.push(' ');
                i += 1;
            }
            if !cur.trim().is_empty() {
                out.push((cur.trim().to_string(), sep));
                cur.clear();
            } else if let Some(last) = out.last_mut() {
                last.1.push_str(&sep);
            }
            continue;
        }
        // Split on light Chinese conjunctions ("与"/"和"/"配"/"带") once current chunk has >= 3 chars
        if matches!(ch, '与' | '和' | '配' | '带') && cur.chars().count() >= 3 {
            out.push((cur.trim().to_string(), ch.to_string()));
            cur.clear();
            i += 1;
            continue;
        }
        // Split on English conjunctions (" and " / " with ") once current chunk has >= 6 chars
        if ch == ' ' && cur.chars().count() >= 6 {
            let rem: String = chars[i..chars.len().min(i + 7)].iter().collect();
            let rem_low = rem.to_lowercase();
            if rem_low.starts_with(" and ") {
                out.push((cur.trim().to_string(), " and ".to_string()));
                cur.clear();
                i += 5;
                continue;
            }
            if rem_low.starts_with(" with ") {
                out.push((cur.trim().to_string(), " with ".to_string()));
                cur.clear();
                i += 6;
                continue;
            }
        }
        cur.push(ch);
        i += 1;
    }
    if !cur.trim().is_empty() {
        out.push((cur.trim().to_string(), String::new()));
    }
    if out.is_empty() && !prompt.trim().is_empty() {
        out.push((prompt.trim().to_string(), String::new()));
    }
    out
}

/// Core v1.1.2 Zero-Word-Pool Stochastic Prompt Chunk Slot Masking Engine.
/// Splits the original prompt into lossless semantic chunks and probabilistically opens
/// 0..=max_slots `before` / `after` open expansion slots (leaving remaining chunks untouched / blank!).
/// ZERO hardcoded modifier word pools are used — the LLM itself freely invents context-fitting,
/// non-contradictory architectural modifiers at active slots while preserving 100% of original prompt intent.
pub fn perturb_prompt_chunks(
    prompt: &str,
    cfg: &PromptPerturbConfig,
    seed_opt: Option<u64>,
    leave_blank_override: Option<f32>,
    max_slots_override: Option<usize>,
) -> Value {
    let trimmed = prompt.trim();
    let used_seed = seed_opt.unwrap_or_else(next_entropy_seed);
    let eff_blank = leave_blank_override
        .map(|v| v.clamp(0.0, 1.0))
        .unwrap_or_else(|| cfg.effective_leave_blank_prob());
    let eff_max = max_slots_override
        .map(|v| v.min(6))
        .unwrap_or_else(|| cfg.effective_max_slots());
    let eff_coords = if !cfg.enabled || eff_max == 0 || eff_blank >= 0.999 {
        0
    } else {
        cfg.effective_coord_count()
    };

    if trimmed.is_empty() || !cfg.enabled || eff_max == 0 || eff_blank >= 0.999 {
        return json!({
            "enabled": cfg.enabled,
            "mode": "open_llm_self_expansion_with_orthogonal_physical_coords",
            "perturbation_applied": false,
            "intensity": (cfg.intensity.clamp(0.0, 1.0) * 100.0).round() / 100.0,
            "intensity_pct": (cfg.intensity.clamp(0.0, 1.0) * 100.0).round() as i32,
            "intensity_label": cfg.intensity_label(),
            "leave_blank_prob": (eff_blank * 100.0).round() / 100.0,
            "max_slots": eff_max,
            "max_coords": 0,
            "active_slot_count": 0,
            "used_seed": used_seed,
            "original_prompt": trimmed,
            "slot_template": trimmed,
            "chunks": [],
            "orthogonal_coords": [],
            "locked_physical_axes": [],
            "physical_coord_summary": "",
            "note": if !cfg.enabled || eff_max == 0 {
                "Prompt chunk perturbation is disabled (literal prompt preserved verbatim)."
            } else {
                "Empty prompt or leave_blank_prob=1.0; original prompt preserved verbatim."
            }
        });
    }

    let is_cjk = trimmed
        .chars()
        .any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c));
    let raw_chunks = split_prompt_chunks(trimmed);
    let n_chunks = raw_chunks.len();
    let mut rng = XorShift64::new(used_seed);

    // Build all candidate (chunk_idx, is_after) sites and Fisher-Yates shuffle with `used_seed`
    let mut sites: Vec<(usize, bool)> = Vec::with_capacity(n_chunks * 2);
    for idx in 0..n_chunks {
        sites.push((idx, false)); // before chunk
        sites.push((idx, true)); // after chunk
    }
    for i in (1..sites.len()).rev() {
        let j = (rng.next_u64() as usize) % (i + 1);
        sites.swap(i, j);
    }

    // Roll probabilistic leave-blank vs open expansion slot per site
    // When >= 2 chunks exist, cap at 1 active slot per chunk first so expansions spread cleanly across chunks
    let mut before_open = vec![false; n_chunks];
    let mut after_open = vec![false; n_chunks];
    let mut active_count = 0usize;

    for &(cidx, is_after) in &sites {
        if active_count >= eff_max {
            break;
        }
        if n_chunks >= 2 && (before_open[cidx] || after_open[cidx]) {
            continue;
        }
        if rng.next_f32() < eff_blank {
            continue; // Deliberately left blank!
        }
        if is_after {
            after_open[cidx] = true;
        } else {
            before_open[cidx] = true;
        }
        active_count += 1;
    }

    // If intensity >= 0.40 (balanced or higher) and caller did not override leave_blank_prob,
    // guarantee at least 1 open slot when all dice rolled blank so moderate+ runs reliably diversify.
    if active_count == 0
        && leave_blank_override.is_none()
        && cfg.intensity >= 0.40
        && !sites.is_empty()
    {
        let (cidx, is_after) = sites[0];
        if is_after {
            after_open[cidx] = true;
        } else {
            before_open[cidx] = true;
        }
        active_count = 1;
    }

    let before_tok = if is_cjk {
        "【+自拟前修饰】"
    } else {
        "[+expand before] "
    };
    let after_tok = if is_cjk {
        "【+自拟后修饰】"
    } else {
        " [+expand after]"
    };

    let mut slot_template = String::new();
    let mut chunk_reports: Vec<Value> = Vec::with_capacity(n_chunks);
    let mut blank_chunks = 0usize;

    for (idx, (ctext, sep)) in raw_chunks.iter().enumerate() {
        let b = before_open[idx];
        let a = after_open[idx];
        if !b && !a {
            blank_chunks += 1;
        }
        let action = match (b, a) {
            (false, false) => "leave_blank",
            (true, false) => "expand_before",
            (false, true) => "expand_after",
            (true, true) => "expand_both",
        };

        let mut piece = String::new();
        if b {
            piece.push_str(before_tok);
        }
        piece.push_str(ctext);
        if a {
            piece.push_str(after_tok);
        }

        chunk_reports.push(json!({
            "index": idx,
            "original_chunk": ctext,
            "before_slot": if b { "expand" } else { "leave_blank" },
            "after_slot": if a { "expand" } else { "leave_blank" },
            "action": action,
            "template_chunk": piece
        }));

        slot_template.push_str(&piece);
        slot_template.push_str(sep);
    }

    let (orthogonal_coords, locked_phys, phys_summary) =
        sample_orthogonal_physical_coords(trimmed, eff_coords, is_cjk, &mut rng);

    json!({
        "enabled": true,
        "mode": "open_llm_self_expansion_with_orthogonal_physical_coords",
        "perturbation_applied": active_count > 0 || !orthogonal_coords.is_empty(),
        "intensity": (cfg.intensity.clamp(0.0, 1.0) * 100.0).round() / 100.0,
        "intensity_pct": (cfg.intensity.clamp(0.0, 1.0) * 100.0).round() as i32,
        "intensity_label": cfg.intensity_label(),
        "leave_blank_prob": (eff_blank * 100.0).round() / 100.0,
        "max_slots": eff_max,
        "max_coords": eff_coords,
        "total_chunks": n_chunks,
        "active_slot_count": active_count,
        "leave_blank_chunk_count": blank_chunks,
        "used_seed": used_seed,
        "original_prompt": trimmed,
        "slot_template": slot_template,
        "chunks": chunk_reports,
        "orthogonal_coords": orthogonal_coords,
        "locked_physical_axes": locked_phys,
        "physical_coord_summary": phys_summary,
        "model_expansion_protocol": "ZERO hardcoded architectural style/era/motif vocabulary is used! (1) YOU (the model) freely invent 1 concise, physically buildable, non-contradictory modifier for each active `expand_before` / `expand_after` slot (`【+自拟前修饰】`/`【+自拟后修饰】`) and leave every `leave_blank` chunk untouched; (2) HONOR the rolled pure physical/geometric `orthogonal_coords` (relief, compass orientation, 3D massing silhouette, season/light — automatically excluding any axis already locked by the user) to genuinely break default cliff+waterfall+south-facing comfort-zone layouts while preserving 100% of the user's original intent!"
    })
}
