//! Deterministic physical-cause architectural weathering & staggered horizontal masonry coursing.
//!
//! Replaces noisy per-voxel checkerboard jitter with two architectural surfacing systems:
//! 1. `masonry_coursing`: horizontal band-segmented material runs with vertical half-bond stagger,
//!    strict `max_cluster_run` connected-component breakup, and primary field continuity preservation.
//! 2. `weathering_causes`: spatially grounded moisture/shadow/wear masks (`damp_base`, `window_drip`,
//!    `eave_shadow`, `corner_wear`) driven directly by surrounding 3D voxel geometry.

use crate::color_gradient::{
    SolveGradientReq, estimate_baked_ao_openness, estimate_surface_normal, is_voxel_exposed,
    rgb_to_lab, solve_color_gradient,
};
use crate::ops_geom::fbm3;
use crate::palette::BlockShape;
use crate::sculpt_tools::{BrushMask, mark_dirty_with_neighbors, place_preserving_state};
use crate::world::World;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

#[derive(Debug, Clone)]
pub struct PhysicalWeatheringReq {
    pub bounds: Option<[i32; 6]>,
    pub palette: Vec<String>,
    pub stops: Vec<String>,
    pub steps: usize,
    pub masonry_coursing: bool,
    pub weathering_causes: Vec<String>,
    pub max_cluster_run: usize,
    pub base_field_ratio: f32,
    pub course_min_len: i32,
    pub course_max_len: i32,
    pub weathering_strength: f32,
    pub only_exposed: bool,
    pub preserve_properties: bool,
    pub exclude_gravity: bool,
    pub mask: Option<BrushMask>,
    pub seed: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct CauseHitStats {
    pub damp_base: usize,
    pub window_drip: usize,
    pub eave_shadow: usize,
    pub corner_wear: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct PhysicalWeatheringResult {
    pub mode: String,
    pub masonry_coursing: bool,
    pub weathering_causes: Vec<String>,
    pub blocks_painted: usize,
    pub candidate_voxels: usize,
    pub base_field_voxels: usize,
    pub before_max_cluster_run: usize,
    pub after_max_cluster_run: usize,
    pub max_cluster_run_cap: usize,
    pub cause_hits: CauseHitStats,
    pub tier_mean_luma: [f32; 3],
    pub palette_used: Vec<String>,
    pub bounds: [i32; 6],
    pub undo_depth: usize,
}

#[inline]
fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

#[inline]
fn hash_f32(a: i32, b: i32, c: i32, seed: u32) -> f32 {
    let h = hash_u32(
        (a as u32).wrapping_mul(374_761_393)
            ^ (b as u32).wrapping_mul(668_265_263)
            ^ (c as u32).wrapping_mul(2_246_822_519)
            ^ seed.wrapping_mul(1_597_334_677),
    );
    (h & 0x00FF_FFFF) as f32 / 16_777_216.0
}

#[inline]
fn is_air_or_open(w: &World, x: i32, y: i32, z: i32) -> bool {
    let id = w.get_id(x, y, z);
    id == 0 || w.palette.vis(id).transparent
}

#[inline]
fn is_window_or_opening_voxel(w: &World, x: i32, y: i32, z: i32) -> bool {
    let id = w.get_id(x, y, z);
    if id == 0 {
        return true;
    }
    let vis = w.palette.vis(id);
    vis.transparent
        || matches!(
            vis.shape,
            BlockShape::PaneThin
                | BlockShape::FencePost
                | BlockShape::Trapdoor { .. }
                | BlockShape::Door { .. }
        )
        || vis.base_name.contains("glass")
        || vis.base_name.ends_with("_bars")
}

/// Detect rising damp & splashback from adjacent ground ledges (returns 0..=1 intensity).
fn score_damp_base(w: &World, x: i32, y: i32, z: i32, y0: i32, seed: u32) -> f32 {
    let mut min_dist_above_ground: Option<i32> = None;
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        if !is_air_or_open(w, x + dx, y, z + dz) {
            continue;
        }
        // Scan downward 1..=5 blocks outside this exposed wall face to find ground/plinth ledge
        for drop in 1..=5 {
            let below = w.get_id(x + dx, y - drop, z + dz);
            if below != 0 && !w.palette.vis(below).transparent {
                let d = drop - 1; // 0 right on ground, 1 one block above, etc.
                min_dist_above_ground = Some(match min_dist_above_ground {
                    Some(prev) => prev.min(d),
                    None => d,
                });
                break;
            }
        }
    }
    let dy = min_dist_above_ground.unwrap_or_else(|| (y - y0).max(0));
    if dy > 4 {
        return 0.0;
    }
    // Natural horizontal capillary wicking plumes (organic rise height per column)
    let plume = fbm3(x as f32 * 0.19, 0.5, z as f32 * 0.19, seed.wrapping_add(17));
    let max_rise = 2.2 + plume * 2.6;
    if dy as f32 >= max_rise {
        return 0.0;
    }
    (1.0 - (dy as f32 / max_rise)).powf(1.25).clamp(0.0, 1.0)
}

/// Detect runoff drip streaks directly beneath recessed windows or wall apertures (returns 0..=1).
fn score_window_drip(w: &World, x: i32, y: i32, z: i32) -> f32 {
    for up in 1..=6 {
        let wy = y + up;
        if !is_window_or_opening_voxel(w, x, wy, z) {
            continue;
        }
        // Distinguish real window/opening from open sky above wall crest: at least one horizontal
        // side or upper lintel must still belong to masonry/wall!
        let left_solid = !is_window_or_opening_voxel(w, x - 1, wy, z);
        let right_solid = !is_window_or_opening_voxel(w, x + 1, wy, z);
        let north_solid = !is_window_or_opening_voxel(w, x, wy, z - 1);
        let south_solid = !is_window_or_opening_voxel(w, x, wy, z + 1);
        let has_lintel = (1..=4).any(|h| !is_window_or_opening_voxel(w, x, wy + h, z));
        let framed = has_lintel || (left_solid && right_solid) || (north_solid && south_solid);
        if framed {
            let decay = (1.0 - (up as f32 - 1.0) / 5.5).clamp(0.0, 1.0);
            return (0.30 + 0.70 * decay).clamp(0.0, 1.0);
        }
        break;
    }
    0.0
}

/// Detect under-eave / projecting soffit / concave re-entrant darkening (returns 0..=1).
fn score_eave_shadow(w: &World, x: i32, y: i32, z: i32) -> f32 {
    let mut overhang_hits = 0u32;
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        if !is_air_or_open(w, x + dx, y, z + dz) {
            continue;
        }
        for up in 1..=4 {
            let oh = w.get_id(x + dx, y + up, z + dz);
            if oh != 0 && !w.palette.vis(oh).transparent {
                overhang_hits += if up <= 2 { 2 } else { 1 };
                break;
            }
        }
    }
    let ao_dark = (1.0 - estimate_baked_ao_openness(w, x, y, z)).clamp(0.0, 1.0);
    if overhang_hits > 0 {
        (0.45 + 0.14 * (overhang_hits.min(4) as f32) + ao_dark * 0.25).clamp(0.0, 1.0)
    } else if ao_dark > 0.58 {
        ((ao_dark - 0.58) / 0.42 * 0.65).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Detect exposed convex architectural corners & parapets (returns 0..=1).
fn score_corner_wear(w: &World, x: i32, y: i32, z: i32) -> f32 {
    let xp = is_air_or_open(w, x + 1, y, z);
    let xn = is_air_or_open(w, x - 1, y, z);
    let zp = is_air_or_open(w, x, y, z + 1);
    let zn = is_air_or_open(w, x, y, z - 1);
    let up = is_air_or_open(w, x, y + 1, z);
    let is_convex_corner = (xp || xn) && (zp || zn);
    let is_parapet_edge = up && (xp || xn || zp || zn);
    if is_convex_corner && is_parapet_edge {
        1.0
    } else if is_convex_corner {
        0.78
    } else if is_parapet_edge {
        0.52
    } else {
        0.0
    }
}

/// Partition horizontal axis `u` on course row `wy` into deterministic variable-length staggered runs.
fn horizontal_course_segment_id(
    u: i32,
    wy: i32,
    plane_key: i32,
    min_len: i32,
    max_len: i32,
    seed: u32,
) -> i32 {
    let min_l = min_len.clamp(2, 6);
    let max_l = max_len.clamp(min_l, 8);
    let avg_l = (min_l + max_l).max(2) / 2;
    // Half-bond vertical stagger on alternating rows prevents stacked vertical joints
    let stagger = if wy.rem_euclid(2) == 0 {
        0
    } else {
        (avg_l / 2).max(1)
    };
    let shifted = u + stagger;
    // Deterministic irregular block lengths inside each 16-block macro span
    let span = 16;
    let bucket = shifted.div_euclid(span);
    let local = shifted.rem_euclid(span);
    let mut cursor = 0i32;
    let mut seg_idx = 0i32;
    let range = (max_l - min_l + 1).max(1);
    while cursor < span {
        let h = hash_u32(
            (bucket as u32).wrapping_mul(2_654_435_761)
                ^ (wy as u32).wrapping_mul(2_246_822_519)
                ^ (plane_key as u32).wrapping_mul(374_761_393)
                ^ (seg_idx as u32).wrapping_mul(668_265_263)
                ^ seed,
        );
        let len = min_l + (h as i32).rem_euclid(range);
        if local < cursor + len {
            return bucket * 16 + seg_idx;
        }
        cursor += len;
        seg_idx += 1;
    }
    bucket * 16 + seg_idx
}

/// Compute maximum 6-connected same-block cluster size across `state` map.
fn max_connected_cluster_size(state: &BTreeMap<(i32, i32, i32), usize>) -> usize {
    let mut visited: HashSet<(i32, i32, i32)> = HashSet::with_capacity(state.len());
    let mut max_run = 0usize;
    let mut q: VecDeque<(i32, i32, i32)> = VecDeque::new();
    for (&pos, &val) in state {
        if !visited.insert(pos) {
            continue;
        }
        q.clear();
        q.push_back(pos);
        let mut size = 0usize;
        while let Some((x, y, z)) = q.pop_front() {
            size += 1;
            for (dx, dy, dz) in [
                (1, 0, 0),
                (-1, 0, 0),
                (0, 1, 0),
                (0, -1, 0),
                (0, 0, 1),
                (0, 0, -1),
            ] {
                let np = (x + dx, y + dy, z + dz);
                if state.get(&np) == Some(&val) && visited.insert(np) {
                    q.push_back(np);
                }
            }
        }
        if size > max_run {
            max_run = size;
        }
    }
    max_run
}

/// Break up any connected cluster exceeding `cap` using adjacent tonal neighbor indices (`idx ± 1`),
/// keeping transitions smooth and preserving masonry coherence.
fn enforce_max_cluster_cap(
    state: &mut BTreeMap<(i32, i32, i32), usize>,
    ramp_len: usize,
    cap: usize,
    seed: u32,
) {
    if ramp_len < 2 || cap < 2 {
        return;
    }
    for _pass in 0..4 {
        let mut visited: HashSet<(i32, i32, i32)> = HashSet::with_capacity(state.len());
        let mut to_flip: Vec<((i32, i32, i32), usize)> = Vec::new();
        let mut q: VecDeque<(i32, i32, i32)> = VecDeque::new();
        for (&pos, &val) in state.iter() {
            if !visited.insert(pos) {
                continue;
            }
            q.clear();
            q.push_back(pos);
            let mut members: Vec<(i32, i32, i32)> = Vec::new();
            while let Some((x, y, z)) = q.pop_front() {
                members.push((x, y, z));
                for (dx, dy, dz) in [
                    (1, 0, 0),
                    (-1, 0, 0),
                    (0, 1, 0),
                    (0, -1, 0),
                    (0, 0, 1),
                    (0, 0, -1),
                ] {
                    let np = (x + dx, y + dy, z + dz);
                    if state.get(&np) == Some(&val) && visited.insert(np) {
                        q.push_back(np);
                    }
                }
            }
            if members.len() > cap {
                // Sort in horizontal course order so cuts split the blob cleanly along staggered rows
                members.sort_by_key(|&(x, y, z)| (y, z, x));
                let stride = (cap / 2).max(2);
                for (mi, &mpos) in members.iter().enumerate() {
                    if mi > 0 && mi % stride == 0 {
                        let next_idx = if val + 1 < ramp_len
                            && (val == 0
                                || hash_f32(mpos.0, mpos.1, mpos.2, seed.wrapping_add(91)) > 0.45)
                        {
                            val + 1
                        } else {
                            val.saturating_sub(1)
                        };
                        to_flip.push((mpos, next_idx));
                    }
                }
            }
        }
        if to_flip.is_empty() {
            break;
        }
        for (pos, next_idx) in to_flip {
            state.insert(pos, next_idx);
        }
    }
}

fn default_stone_weathering_palette(w: &World, first_from: Option<&str>) -> Vec<String> {
    let hint = first_from.unwrap_or("").to_ascii_lowercase();
    if hint.contains("deepslate") || hint.contains("blackstone") {
        vec![
            "cobbled_deepslate".into(),
            "deepslate_bricks".into(),
            "cracked_deepslate_bricks".into(),
            "polished_deepslate".into(),
        ]
    } else if hint.contains("calcite") || hint.contains("white") || hint.contains("quartz") {
        vec![
            "diorite".into(),
            "polished_diorite".into(),
            "white_terracotta".into(),
            "calcite".into(),
        ]
    } else if hint.contains("sandstone") {
        vec![
            "cut_sandstone".into(),
            "sandstone".into(),
            "smooth_sandstone".into(),
            "birch_planks".into(),
        ]
    } else if hint.contains("brick") && !hint.contains("stone_brick") && !hint.contains("mud") {
        vec![
            "terracotta".into(),
            "bricks".into(),
            "granite".into(),
            "polished_granite".into(),
        ]
    } else if w
        .palette
        .target_version
        .substitute_vanilla_block("tuff_bricks")
        .is_none()
    {
        vec![
            "mossy_stone_bricks".into(),
            "tuff_bricks".into(),
            "cracked_stone_bricks".into(),
            "stone_bricks".into(),
            "andesite".into(),
        ]
    } else {
        vec![
            "mossy_stone_bricks".into(),
            "cobblestone".into(),
            "cracked_stone_bricks".into(),
            "stone_bricks".into(),
            "andesite".into(),
        ]
    }
}

fn normalize_weathering_causes(raw: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut push_unique = |s: &str| {
        if !out.iter().any(|x| x == s) {
            out.push(s.to_string());
        }
    };
    for item in raw {
        match item.trim().to_ascii_lowercase().as_str() {
            "all" | "default" | "*" => {
                push_unique("damp_base");
                push_unique("window_drip");
                push_unique("eave_shadow");
                push_unique("corner_wear");
            }
            "damp_base" | "damp" | "moss_base" | "rising_damp" | "wall_foot" => {
                push_unique("damp_base");
            }
            "window_drip" | "drip" | "sill_drip" | "runoff" => {
                push_unique("window_drip");
            }
            "eave_shadow" | "eave" | "soffit" | "under_eave" | "ao" => {
                push_unique("eave_shadow");
            }
            "corner_wear" | "corner" | "edge_wear" | "quoin" | "chipping" => {
                push_unique("corner_wear");
            }
            _ => {}
        }
    }
    out
}

/// Apply staggered horizontal masonry coursing and/or physical-cause architectural weathering atomically.
pub fn paint_physical_masonry_and_weathering(
    w: &mut World,
    req: &PhysicalWeatheringReq,
) -> Result<(PhysicalWeatheringResult, HashSet<(i32, i32)>), String> {
    let causes = normalize_weathering_causes(&req.weathering_causes);
    let has_damp = causes.iter().any(|c| c == "damp_base");
    let has_drip = causes.iter().any(|c| c == "window_drip");
    let has_eave = causes.iter().any(|c| c == "eave_shadow");
    let has_corner = causes.iter().any(|c| c == "corner_wear");

    let ramp_names: Vec<String> = if !req.palette.is_empty() {
        req.palette.clone()
    } else if req.stops.len() >= 2 {
        let solved = solve_color_gradient(
            w,
            &SolveGradientReq {
                world_id: None,
                stops: req.stops.clone(),
                steps: req.steps.clamp(2, 16),
                full_cubes_only: true,
                exclude_gravity: req.exclude_gravity,
                exclude_emissive: true,
                exclude_transparent: true,
                include_mods: true,
                allow_duplicates: false,
                max_roughness: 0.28,
                face: "side".into(),
            },
        )?;
        solved.palette
    } else {
        let hint = req
            .mask
            .as_ref()
            .and_then(|m| m.include_blocks.first())
            .map(String::as_str);
        default_stone_weathering_palette(w, hint)
    };
    if ramp_names.len() < 2 {
        return Err(
            "Physical weathering / masonry_coursing requires at least 2 blocks in `to_palette` or `gradient_stops`."
                .to_string(),
        );
    }

    let bounds = if let Some(b) = req.bounds {
        [
            b[0].min(b[3]),
            b[1].min(b[4]),
            b[2].min(b[5]),
            b[0].max(b[3]),
            b[1].max(b[4]),
            b[2].max(b[5]),
        ]
    } else if let Some(wb) = w.occupied_bounds() {
        wb
    } else {
        return Err("World is empty; nothing to weather or course.".to_string());
    };
    let [x0, y0, z0, x1, y1, z1] = bounds;
    let vol = (x1 - x0 + 1) as i64 * (y1 - y0 + 1) as i64 * (z1 - z0 + 1) as i64;
    if vol <= 0 || vol > 4_000_000 {
        return Err(format!(
            "Target volume {} exceeds 4,000,000 block safety limit.",
            vol
        ));
    }

    let ramp_ids: Vec<u16> = ramp_names
        .iter()
        .map(|s| w.palette.get_or_insert(s))
        .collect();
    let ramp_luma: Vec<f32> = ramp_ids
        .iter()
        .map(|&id| {
            let rgb = w.palette.vis(id).rgb;
            rgb_to_lab([
                rgb[0] as f32 / 255.0,
                rgb[1] as f32 / 255.0,
                rgb[2] as f32 / 255.0,
            ])[0]
        })
        .collect();

    let span_y = (y1 - y0).max(1) as f32;
    let base_field_ratio = req.base_field_ratio.clamp(0.0, 0.80);
    let w_strength = req.weathering_strength.clamp(0.15, 1.0);
    let primary_field_idx = ((ramp_ids.len() * 2) / 3).min(ramp_ids.len() - 1);

    // Pass 1: Collect candidate exposed voxels and measure initial monotonic run length
    let mut initial_state: BTreeMap<(i32, i32, i32), usize> = BTreeMap::new();
    let mut cur_ids: HashMap<(i32, i32, i32), u16> = HashMap::new();
    let mut id_to_bucket: HashMap<u16, usize> = HashMap::new();
    let mut next_b = 0usize;

    for wy in y0..=y1 {
        for wz in z0..=z1 {
            for wx in x0..=x1 {
                let cur = w.get_id(wx, wy, wz);
                if cur == 0 || w.palette.vis(cur).is_water {
                    continue;
                }
                if req.only_exposed && !is_voxel_exposed(w, wx, wy, wz) {
                    continue;
                }
                if let Some(ref mask) = req.mask
                    && !mask.matches(w, wx, wy, wz, cur)
                {
                    continue;
                }
                let b = *id_to_bucket.entry(cur).or_insert_with(|| {
                    let v = next_b;
                    next_b += 1;
                    v
                });
                initial_state.insert((wx, wy, wz), b);
                cur_ids.insert((wx, wy, wz), cur);
            }
        }
    }
    let candidate_voxels = initial_state.len();
    let before_max_run = max_connected_cluster_size(&initial_state);

    // Pass 2: Assign physical-cause + staggered-course indices
    let mut assigned: BTreeMap<(i32, i32, i32), usize> = BTreeMap::new();
    let mut base_field_voxels = 0usize;
    let mut hits = CauseHitStats {
        damp_base: 0,
        window_drip: 0,
        eave_shadow: 0,
        corner_wear: 0,
    };

    for &(wx, wy, wz) in initial_state.keys() {
        let elev_t = ((wy - y0) as f32 / span_y).clamp(0.0, 1.0);
        // Subtle natural base-to-crown tonal gradient: lower wall darker, upper wall calmer/brighter
        let mut t = 0.28 + elev_t * 0.56;

        // Evaluate active physical weathering causes
        let damp = if has_damp {
            score_damp_base(w, wx, wy, wz, y0, req.seed)
        } else {
            0.0
        };
        let drip = if has_drip {
            score_window_drip(w, wx, wy, wz)
        } else {
            0.0
        };
        let eave = if has_eave {
            score_eave_shadow(w, wx, wy, wz)
        } else {
            0.0
        };
        let corner = if has_corner {
            score_corner_wear(w, wx, wy, wz)
        } else {
            0.0
        };

        if damp > 0.25 {
            hits.damp_base += 1;
        }
        if drip > 0.25 {
            hits.window_drip += 1;
        }
        if eave > 0.25 {
            hits.eave_shadow += 1;
        }
        if corner > 0.25 {
            hits.corner_wear += 1;
        }

        let max_cause = damp.max(drip).max(eave).max(corner * 0.85);
        if max_cause > 0.01 {
            // Pull weathered regions strongly down toward ramp[0] (darkest/mossy/weathered)
            t -= max_cause * 0.68 * w_strength;
        }

        // Primary facade field continuity preservation on un-weathered wall expanses
        let field_mask = fbm3(
            wx as f32 * 0.09,
            wy as f32 * 0.09,
            wz as f32 * 0.09,
            req.seed.wrapping_add(409),
        );
        let is_base_field = max_cause < 0.20 && field_mask > (1.0 - base_field_ratio);

        let idx = if is_base_field {
            base_field_voxels += 1;
            primary_field_idx
        } else if req.masonry_coursing {
            // Determine horizontal tangent axis from outward wall normal
            let n = estimate_surface_normal(w, wx, wy, wz);
            let (u, plane_key) = if n[0].abs() > n[2].abs() {
                (wz, wx)
            } else {
                (wx, wz)
            };
            let seg = horizontal_course_segment_id(
                u,
                wy,
                plane_key,
                req.course_min_len,
                req.course_max_len,
                req.seed,
            );
            let seg_shift = (hash_f32(seg, wy, plane_key, req.seed) - 0.5) * 0.42;
            let tt = (t + seg_shift).clamp(0.0, 0.9999);
            ((tt * ramp_ids.len() as f32).floor() as usize).min(ramp_ids.len() - 1)
        } else {
            let micro = (fbm3(
                wx as f32 * 0.24,
                wy as f32 * 0.14,
                wz as f32 * 0.24,
                req.seed,
            ) - 0.5)
                * 0.18;
            let tt = (t + micro).clamp(0.0, 0.9999);
            ((tt * ramp_ids.len() as f32).floor() as usize).min(ramp_ids.len() - 1)
        };
        assigned.insert((wx, wy, wz), idx);
    }

    // Pass 3: Enforce strict max_cluster_run cap when masonry_coursing is enabled
    let cap = req.max_cluster_run.clamp(2, 64);
    if req.masonry_coursing && req.max_cluster_run > 0 {
        enforce_max_cluster_cap(&mut assigned, ramp_ids.len(), cap, req.seed);
    }
    let after_max_run = max_connected_cluster_size(&assigned);

    // Compute bottom / middle / top third mean L* telemetry
    let mut tier_sum = [0.0f64; 3];
    let mut tier_cnt = [0usize; 3];
    for (&(_, wy, _), &idx) in &assigned {
        let frac = ((wy - y0) as f32 / span_y).clamp(0.0, 0.999);
        let tier = ((frac * 3.0).floor() as usize).min(2);
        tier_sum[tier] += ramp_luma[idx] as f64;
        tier_cnt[tier] += 1;
    }
    let tier_mean_luma = [
        if tier_cnt[0] > 0 {
            ((tier_sum[0] / tier_cnt[0] as f64) * 10.0).round() as f32 / 10.0
        } else {
            0.0
        },
        if tier_cnt[1] > 0 {
            ((tier_sum[1] / tier_cnt[1] as f64) * 10.0).round() as f32 / 10.0
        } else {
            0.0
        },
        if tier_cnt[2] > 0 {
            ((tier_sum[2] / tier_cnt[2] as f64) * 10.0).round() as f32 / 10.0
        } else {
            0.0
        },
    ];

    // Atomic world write
    let mut writes: Vec<((i32, i32, i32), u16)> = Vec::new();
    for (pos, idx) in assigned {
        let Some(&cur) = cur_ids.get(&pos) else {
            continue;
        };
        let target_id = ramp_ids[idx];
        let final_id = if req.preserve_properties {
            place_preserving_state(w, cur, target_id)
        } else {
            target_id
        };
        if final_id != cur {
            writes.push((pos, final_id));
        }
    }

    let mode_tag = match (req.masonry_coursing, !causes.is_empty()) {
        (true, true) => "coursed_weathering".to_string(),
        (true, false) => "masonry_coursing".to_string(),
        (false, true) => "weathering_causes".to_string(),
        (false, false) => "physical_weathering".to_string(),
    };

    let mut dirty = HashSet::new();
    let changed = writes.len();
    if changed > 0 {
        w.begin_tx(&format!("物理砌筑做旧:{}", mode_tag), changed > 10_000);
        for ((wx, wy, wz), id) in writes {
            w.set_id(wx, wy, wz, id);
            mark_dirty_with_neighbors(&mut dirty, wx, wz);
        }
        w.commit_tx();
    }

    Ok((
        PhysicalWeatheringResult {
            mode: mode_tag,
            masonry_coursing: req.masonry_coursing,
            weathering_causes: causes,
            blocks_painted: changed,
            candidate_voxels,
            base_field_voxels,
            before_max_cluster_run: before_max_run,
            after_max_cluster_run: after_max_run,
            max_cluster_run_cap: cap,
            cause_hits: hits,
            tier_mean_luma,
            palette_used: ramp_names,
            bounds,
            undo_depth: w.undo_stack.len(),
        },
        dirty,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn test_masonry_coursing_caps_cluster_run_and_supports_atomic_undo() {
        let assets = Path::new("assets");
        if !assets.join("atlas_meta.json").is_file() {
            return;
        }
        let mut w = World::new_with_auto_mc_jar(assets, false);
        let sb = w.palette.get_or_insert("stone_bricks");
        // Flat 16x10 stone_bricks wall facing +Z
        for x in 0..16 {
            for y in 64..74 {
                w.set_id(x, y, 0, sb);
            }
        }
        let req = PhysicalWeatheringReq {
            bounds: Some([0, 64, 0, 15, 73, 0]),
            palette: vec![
                "mossy_stone_bricks".into(),
                "cracked_stone_bricks".into(),
                "stone_bricks".into(),
                "andesite".into(),
            ],
            stops: Vec::new(),
            steps: 4,
            masonry_coursing: true,
            weathering_causes: Vec::new(),
            max_cluster_run: 10,
            base_field_ratio: 0.25,
            course_min_len: 2,
            course_max_len: 5,
            weathering_strength: 0.80,
            only_exposed: true,
            preserve_properties: true,
            exclude_gravity: false,
            mask: None,
            seed: 2026,
        };
        let (res, dirty) = paint_physical_masonry_and_weathering(&mut w, &req)
            .expect("masonry_coursing must succeed");
        assert_eq!(res.before_max_cluster_run, 160);
        assert!(
            res.after_max_cluster_run <= 16,
            "Expected dramatic breakup of 160-block wall run, got {}",
            res.after_max_cluster_run
        );
        assert!(res.blocks_painted > 20);
        assert!(!dirty.is_empty());

        // Atomic undo restores original wall 100%
        let undone = w.undo();
        assert!(undone.is_some());
        for x in 0..16 {
            for y in 64..74 {
                assert_eq!(w.get_id(x, y, 0), sb);
            }
        }
    }

    #[test]
    fn test_weathering_causes_hits_all_four_physical_masks() {
        let assets = Path::new("assets");
        if !assets.join("atlas_meta.json").is_file() {
            return;
        }
        let mut w = World::new_with_auto_mc_jar(assets, false);
        let grass = w.palette.get_or_insert("grass_block");
        let sb = w.palette.get_or_insert("stone_bricks");
        let glass = w.palette.get_or_insert("glass_pane");
        let roof = w.palette.get_or_insert("deepslate_tiles");

        // Ground ledge outside wall
        for x in -2..=14 {
            for z in -2..=4 {
                w.set_id(x, 63, z, grass);
            }
        }
        // Corner wall L-shape (z=0 facade + x=0 return wall) from y=64..=73
        for y in 64..=73 {
            for x in 0..=12 {
                w.set_id(x, y, 0, sb);
            }
            for z in 0..=4 {
                w.set_id(0, y, z, sb);
            }
        }
        // Framed glass window at x=5..=7, y=69..=70
        for x in 5..=7 {
            for y in 69..=70 {
                w.set_id(x, y, 0, glass);
            }
        }
        // Projecting eave overhang at y=73, z=1
        for x in 0..=12 {
            w.set_id(x, 73, 1, roof);
        }

        let mask = BrushMask {
            include_blocks: vec!["stone_bricks".into()],
            ..Default::default()
        };
        let req = PhysicalWeatheringReq {
            bounds: Some([0, 64, 0, 12, 73, 4]),
            palette: vec![
                "cobbled_deepslate".into(),
                "mossy_stone_bricks".into(),
                "cracked_stone_bricks".into(),
                "stone_bricks".into(),
                "calcite".into(),
            ],
            stops: Vec::new(),
            steps: 5,
            masonry_coursing: true,
            weathering_causes: vec!["all".into()],
            max_cluster_run: 12,
            base_field_ratio: 0.20,
            course_min_len: 2,
            course_max_len: 5,
            weathering_strength: 0.90,
            only_exposed: true,
            preserve_properties: true,
            exclude_gravity: false,
            mask: Some(mask),
            seed: 42,
        };
        let (res, _) = paint_physical_masonry_and_weathering(&mut w, &req)
            .expect("weathering_causes must succeed");
        assert!(
            res.cause_hits.damp_base > 0,
            "damp_base should hit wall foot"
        );
        assert!(
            res.cause_hits.window_drip > 0,
            "window_drip should hit below framed glass_pane"
        );
        assert!(
            res.cause_hits.eave_shadow > 0,
            "eave_shadow should hit beneath projecting roof eave"
        );
        assert!(
            res.cause_hits.corner_wear > 0,
            "corner_wear should hit exposed convex corner/parapet"
        );
        assert!(
            res.tier_mean_luma[0] < res.tier_mean_luma[1],
            "Damp base tier L* ({}) should be darker than mid-wall tier L* ({})",
            res.tier_mean_luma[0],
            res.tier_mean_luma[1]
        );
    }
}
