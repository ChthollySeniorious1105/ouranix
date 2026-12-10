use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Canonical face index convention shared identically across `mod_models`, `mesher`, `raycast`, and `gpu` WGSL:
/// 0 = Up (+Y), 1 = Down (-Y), 2 = East (+X), 3 = West (-X), 4 = South (+Z), 5 = North (-Z)
pub const FACE_UP: usize = 0;
pub const FACE_DOWN: usize = 1;
pub const FACE_EAST: usize = 2;
pub const FACE_WEST: usize = 3;
pub const FACE_SOUTH: usize = 4;
pub const FACE_NORTH: usize = 5;

pub const MAX_BAKED_BOXES_PER_BLOCK: usize = 96;

#[derive(Debug, Clone)]
pub struct RawFace {
    pub tex_key: String, // Resolved canonical "ns:path" (e.g. "mymod:block/chair_wood")
    pub uv: [f32; 4],    // Normalized [u0, v0, u1, v1] in 0..1 (MC pixel UV / 16.0)
    pub uv_rot: u8,      // 0 = 0°, 1 = 90° CW, 2 = 180°, 3 = 270° CW
    pub tint: bool,      // True when JSON specifies tintindex >= 0
    pub cullface: Option<u8>, // 0..5 if specified
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct RawElemRot {
    pub origin: [f32; 3], // Block units (MC / 16.0)
    pub axis: u8,         // 0=x, 1=y, 2=z
    pub angle_deg: f32,
    pub rescale: bool,
}

#[derive(Debug, Clone)]
pub struct RawElement {
    pub from: [f32; 3], // Block units (MC / 16.0; may overhang [-1.0..2.0])
    pub to: [f32; 3],
    pub rot: Option<RawElemRot>,
    pub faces: [Option<RawFace>; 6],
}

#[derive(Debug, Clone)]
pub struct RawModel {
    pub elements: Vec<RawElement>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct CompiledFace {
    pub tile: u16,
    pub uv: [f32; 4], // [u0, v0, u1, v1] in 0..1
    pub uv_rot: u8,
    pub tint: bool,
    pub cullface: u8, // 0..5 or 255 = none
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompiledElement {
    pub from: [f32; 3],
    pub to: [f32; 3],
    pub rot: Option<RawElemRot>,
    pub faces: [Option<CompiledFace>; 6],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompiledModel {
    pub elements: Vec<CompiledElement>,
    /// True ONLY when this model is a single unrotated full [0,1]^3 cube with uniform side tiles and full 0..1 UVs.
    pub is_uniform_full_cube: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ModelRefTransform {
    pub model_idx: usize,
    pub rot_x: u16, // 0 | 90 | 180 | 270 (MC blockstate clockwise degrees around +X)
    pub rot_y: u16, // 0 | 90 | 180 | 270 (MC blockstate clockwise degrees around +Y)
    pub uvlock: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum WhenExpr {
    Always,
    And(Vec<WhenExpr>),
    Or(Vec<WhenExpr>),
    /// Every `(key, allowed_values)` pair must match (`allowed_values` comes from pipe-split `"low|tall"`).
    Match(Vec<(String, Vec<String>)>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum BlockstateRule {
    /// Each entry is `(parsed_key_pairs, transform)`.
    Variants(Vec<(Vec<(String, String)>, ModelRefTransform)>),
    /// Each entry is `(when_condition, transform)`.
    Multipart(Vec<(WhenExpr, ModelRefTransform)>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModBlockModelDef {
    pub models: Vec<CompiledModel>,
    pub rule: BlockstateRule,
    /// Representative box count of the default state (surfaced in `ouranix_list_mod_blocks`).
    pub default_box_count: usize,
}

#[derive(Debug, Clone, Copy)]
pub struct BakedFace {
    pub present: bool,
    pub tile: u16,
    pub uv: [f32; 4], // [u0, v0, u1, v1] in 0..1
    pub uv_rot: u8,   // 0..3
    pub tint: bool,
    pub cullface: u8, // 0..5 or 255 = none
}

impl Default for BakedFace {
    fn default() -> Self {
        Self {
            present: false,
            tile: 0,
            uv: [0.0, 0.0, 1.0, 1.0],
            uv_rot: 0,
            tint: false,
            cullface: 255,
        }
    }
}

#[derive(Debug, Clone)]
pub struct BakedBox {
    /// Local axis-aligned box min/max in block units.
    /// When `has_rot == false`, this is directly in block space.
    /// When `has_rot == true`, `p_block = rot * p_local + trans` (with orthogonal `rot`, `rot^-1 = rot^T`).
    pub bmin: [f32; 3],
    pub bmax: [f32; 3],
    pub has_rot: bool,
    pub rot: [[f32; 3]; 3],
    pub trans: [f32; 3],
    pub faces: [BakedFace; 6],
}

#[derive(Debug, Clone)]
pub struct BakedBlockModel {
    pub boxes: Vec<BakedBox>,
    pub casts_shadow: bool,
    /// True ONLY when this baked state covers the entire solid [0,1]^3 cube (occludes neighbors cleanly).
    pub is_opaque_full_cube: bool,
}

/// Raw parsed blockstate before models are compiled with final tile indices.
#[derive(Debug, Clone)]
pub struct RawBlockstatePlan {
    /// Unique model resource locations `(ns, path)` referenced by this blockstate.
    pub model_locs: Vec<(String, String)>,
    pub rule: BlockstateRule,
}

fn normalize_res_loc(raw: &str, default_ns: &str) -> (String, String) {
    let s = raw.trim();
    if let Some(colon) = s.find(':') {
        (s[..colon].to_lowercase(), s[colon + 1..].to_lowercase())
    } else {
        (default_ns.to_lowercase(), s.to_lowercase())
    }
}

pub fn face_name_to_idx(name: &str) -> Option<usize> {
    match name.trim().to_lowercase().as_str() {
        "up" => Some(FACE_UP),
        "down" => Some(FACE_DOWN),
        "east" => Some(FACE_EAST),
        "west" => Some(FACE_WEST),
        "south" => Some(FACE_SOUTH),
        "north" => Some(FACE_NORTH),
        _ => None,
    }
}

pub fn face_normal(face_idx: usize) -> [f32; 3] {
    match face_idx {
        FACE_UP => [0.0, 1.0, 0.0],
        FACE_DOWN => [0.0, -1.0, 0.0],
        FACE_EAST => [1.0, 0.0, 0.0],
        FACE_WEST => [-1.0, 0.0, 0.0],
        FACE_SOUTH => [0.0, 0.0, 1.0],
        _ => [0.0, 0.0, -1.0],
    }
}

/// Exact default MC UV `[u0, v0, u1, v1]` in `[0..1]` when JSON omits `"uv"` on a face.
pub fn default_face_uv(face_idx: usize, from: [f32; 3], to: [f32; 3]) -> [f32; 4] {
    let [x0, y0, z0] = from;
    let [x1, y1, z1] = to;
    match face_idx {
        FACE_UP => [x0, z0, x1, z1],
        FACE_DOWN => [x0, 1.0 - z1, x1, 1.0 - z0],
        FACE_EAST => [1.0 - z1, 1.0 - y1, 1.0 - z0, 1.0 - y0],
        FACE_WEST => [z0, 1.0 - y1, z1, 1.0 - y0],
        FACE_SOUTH => [x0, 1.0 - y1, x1, 1.0 - y0],
        _ => [1.0 - x1, 1.0 - y1, 1.0 - x0, 1.0 - y0], // FACE_NORTH
    }
}

/// Apply face texture rotation (`0..3` -> 0°/90°/180°/270° CW) to normalized face coordinates `(s, t) in [0,1]^2`
/// and interpolate into `[u0, v0, u1, v1]`.
#[inline]
pub fn map_face_uv(uv: [f32; 4], uv_rot: u8, s: f32, t: f32) -> [f32; 2] {
    let (sr, tr) = match uv_rot & 3 {
        1 => (t, 1.0 - s),
        2 => (1.0 - s, 1.0 - t),
        3 => (1.0 - t, s),
        _ => (s, t),
    };
    [uv[0] + (uv[2] - uv[0]) * sr, uv[1] + (uv[3] - uv[1]) * tr]
}

/// Canonical 4 CCW corners `(pos[4])` and face `(s, t)` coords for a box `[x0,y0,z0]..[x1,y1,z1]` on `face_idx`.
/// Matches `mesher.rs` CCW winding and MC texture orientation (s: left->right, t: top->bottom).
pub fn box_face_corners(
    face_idx: usize,
    bmin: [f32; 3],
    bmax: [f32; 3],
) -> ([[f32; 3]; 4], [[f32; 2]; 4]) {
    let [x0, y0, z0] = bmin;
    let [x1, y1, z1] = bmax;
    let pts = match face_idx {
        FACE_UP => [[x0, y1, z1], [x1, y1, z1], [x1, y1, z0], [x0, y1, z0]],
        FACE_DOWN => [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
        FACE_EAST => [[x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1]],
        FACE_WEST => [[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]],
        FACE_SOUTH => [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
        _ => [
            // FACE_NORTH
            [x1, y0, z0],
            [x0, y0, z0],
            [x0, y1, z0],
            [x1, y1, z0],
        ],
    };
    // Universal (s, t) for c0=BL, c1=BR, c2=TR, c3=TL!
    let sts = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
    (pts, sts)
}

fn parse_model_ref(
    val: &Value,
    default_ns: &str,
    model_locs: &mut Vec<(String, String)>,
    loc_to_idx: &mut HashMap<(String, String), usize>,
) -> Option<ModelRefTransform> {
    let obj = if let Some(arr) = val.as_array() {
        arr.first()?.as_object()?
    } else {
        val.as_object()?
    };
    let m_raw = obj.get("model")?.as_str()?;
    let loc = normalize_res_loc(m_raw, default_ns);
    let idx = if let Some(&i) = loc_to_idx.get(&loc) {
        i
    } else {
        let i = model_locs.len();
        model_locs.push(loc.clone());
        loc_to_idx.insert(loc, i);
        i
    };
    let norm_deg = |k: &str| -> u16 {
        let raw = obj.get(k).and_then(|v| v.as_i64()).unwrap_or(0);
        (((raw % 360) + 360) % 360) as u16
    };
    let rot_x = norm_deg("x");
    let rot_y = norm_deg("y");
    let uvlock = obj.get("uvlock").and_then(|v| v.as_bool()).unwrap_or(false);
    Some(ModelRefTransform {
        model_idx: idx,
        rot_x,
        rot_y,
        uvlock,
    })
}

fn parse_when_expr(val: &Value) -> WhenExpr {
    let Some(obj) = val.as_object() else {
        return WhenExpr::Always;
    };
    if obj.is_empty() {
        return WhenExpr::Always;
    }
    let mut clauses: Vec<WhenExpr> = Vec::new();
    let mut direct: Vec<(String, Vec<String>)> = Vec::new();
    for (k, v) in obj {
        if k == "OR" {
            if let Some(arr) = v.as_array() {
                let subs: Vec<WhenExpr> = arr.iter().map(parse_when_expr).collect();
                if !subs.is_empty() {
                    clauses.push(WhenExpr::Or(subs));
                }
            }
        } else if k == "AND" {
            if let Some(arr) = v.as_array() {
                let subs: Vec<WhenExpr> = arr.iter().map(parse_when_expr).collect();
                if !subs.is_empty() {
                    clauses.push(WhenExpr::And(subs));
                }
            }
        } else {
            let s = match v {
                Value::String(st) => st.clone(),
                Value::Bool(b) => b.to_string(),
                Value::Number(n) => n.to_string(),
                _ => continue,
            };
            let opts: Vec<String> = s
                .split('|')
                .map(|x| x.trim().to_lowercase())
                .filter(|x| !x.is_empty())
                .collect();
            if !opts.is_empty() {
                direct.push((k.trim().to_lowercase(), opts));
            }
        }
    }
    if !direct.is_empty() {
        clauses.push(WhenExpr::Match(direct));
    }
    if clauses.is_empty() {
        WhenExpr::Always
    } else if clauses.len() == 1 {
        clauses.into_iter().next().unwrap_or(WhenExpr::Always)
    } else {
        WhenExpr::And(clauses)
    }
}

/// Parse complete `blockstates/*.json` (`variants` OR `multipart`, preserving `x`/`y`/`uvlock` and all `when` clauses).
pub fn parse_blockstate_plan(val: &Value, default_ns: &str) -> Option<RawBlockstatePlan> {
    let mut model_locs: Vec<(String, String)> = Vec::new();
    let mut loc_to_idx: HashMap<(String, String), usize> = HashMap::new();

    if let Some(vars) = val.get("variants").and_then(|v| v.as_object()) {
        let mut rules: Vec<(Vec<(String, String)>, ModelRefTransform)> = Vec::new();
        for (k, v) in vars {
            let Some(mref) = parse_model_ref(v, default_ns, &mut model_locs, &mut loc_to_idx)
            else {
                continue;
            };
            let mut pairs = Vec::new();
            if !k.trim().is_empty() {
                for kv in k.split(',') {
                    if let Some(eq) = kv.find('=') {
                        let pk = kv[..eq].trim().to_lowercase();
                        let pv = kv[eq + 1..].trim().to_lowercase();
                        if !pk.is_empty() && !pv.is_empty() {
                            pairs.push((pk, pv));
                        }
                    }
                }
            }
            rules.push((pairs, mref));
        }
        if !rules.is_empty() {
            return Some(RawBlockstatePlan {
                model_locs,
                rule: BlockstateRule::Variants(rules),
            });
        }
    }

    if let Some(mp) = val.get("multipart").and_then(|v| v.as_array()) {
        let mut rules: Vec<(WhenExpr, ModelRefTransform)> = Vec::new();
        for part in mp.iter().take(512) {
            let Some(app) = part.get("apply") else {
                continue;
            };
            let Some(mref) = parse_model_ref(app, default_ns, &mut model_locs, &mut loc_to_idx)
            else {
                continue;
            };
            let when = part
                .get("when")
                .map(parse_when_expr)
                .unwrap_or(WhenExpr::Always);
            rules.push((when, mref));
        }
        if !rules.is_empty() {
            return Some(RawBlockstatePlan {
                model_locs,
                rule: BlockstateRule::Multipart(rules),
            });
        }
    }

    None
}

/// Augment 6-way multipart pipe blockstates whose connecting arms (`block/<local>/connection/<dir>`)
/// and isolated hub cores (`block/<local>/core_{x,y,z}`) are normally injected at runtime by mod
/// Java `BakedModel` wrappers (e.g., Create's `create:fluid_pipe` `PipeModel`).
pub fn augment_dynamic_pipe_plan(
    ns: &str,
    local: &str,
    props: &mut BTreeMap<String, Vec<String>>,
    plan: &mut RawBlockstatePlan,
    model_files: &HashMap<String, Value>,
) {
    let has_6way = ["north", "south", "east", "west", "up", "down"]
        .iter()
        .all(|d| props.contains_key(*d));
    if !has_6way {
        return;
    }
    let BlockstateRule::Multipart(ref mut rules) = plan.rule else {
        return;
    };
    let already_has_arms = plan
        .model_locs
        .iter()
        .any(|(_, p)| p.contains("/connection/") || p.contains("/rim_connector/"));
    if already_has_arms {
        return;
    }

    // Check if sibling `block/<local>/connection/{north,south,east,west,up,down}` (or `rim_connector/`) exist
    let mut dir_models: Vec<(&str, String)> = Vec::new();
    for dir in ["north", "south", "east", "west", "up", "down"] {
        let conn_path = format!("block/{}/connection/{}", local, dir);
        let conn_key = format!("{}:{}", ns, conn_path);
        if model_files.contains_key(&conn_key) {
            dir_models.push((dir, conn_path));
        } else {
            let rim_path = format!("block/{}/rim_connector/{}", local, dir);
            let rim_key = format!("{}:{}", ns, rim_path);
            if model_files.contains_key(&rim_key) {
                dir_models.push((dir, rim_path));
            }
        }
    }
    if dir_models.len() < 6 {
        return;
    }

    for dir in ["north", "south", "east", "west", "up", "down"] {
        let entry = props.entry(dir.to_string()).or_default();
        for v in ["false", "true"] {
            if !entry.iter().any(|x| x == v) {
                entry.push(v.to_string());
            }
        }
        entry.sort();
    }

    let mut add_model_loc = |path: String| -> usize {
        let loc = (ns.to_string(), path);
        if let Some(pos) = plan.model_locs.iter().position(|x| x == &loc) {
            pos
        } else {
            let idx = plan.model_locs.len();
            plan.model_locs.push(loc);
            idx
        }
    };

    for (dir, path) in dir_models {
        let model_idx = add_model_loc(path);
        rules.push((
            WhenExpr::Match(vec![(dir.to_string(), vec!["true".to_string()])]),
            ModelRefTransform {
                model_idx,
                rot_x: 0,
                rot_y: 0,
                uvlock: false,
            },
        ));
    }

    // Also provide sealed 8x8x8 core when all 6 connections are false (isolated standalone pipe)
    let all_false_when = WhenExpr::Match(
        ["down", "east", "north", "south", "up", "west"]
            .iter()
            .map(|d| ((*d).to_string(), vec!["false".to_string()]))
            .collect(),
    );
    for axis in ["core_x", "core_y", "core_z"] {
        let core_path = format!("block/{}/{}", local, axis);
        let core_key = format!("{}:{}", ns, core_path);
        if model_files.contains_key(&core_key) {
            let model_idx = add_model_loc(core_path);
            rules.push((
                all_false_when.clone(),
                ModelRefTransform {
                    model_idx,
                    rot_x: 0,
                    rot_y: 0,
                    uvlock: false,
                },
            ));
        }
    }
}

/// Augment Create / Copycats+ blocks whose JSON blockstate points only to `minecraft:block/air`
/// because their base silhouette is swapped in by Java `CopycatModel` wrappers (`create:copycat_panel`,
/// `create:copycat_step`, etc.).
pub fn augment_copycat_plan(
    ns: &str,
    local: &str,
    props: &mut BTreeMap<String, Vec<String>>,
    plan: &mut RawBlockstatePlan,
    model_files: &HashMap<String, Value>,
) -> Option<(String, String)> {
    let points_only_to_air = !plan.model_locs.is_empty()
        && plan
            .model_locs
            .iter()
            .all(|(_, p)| p == "block/air" || p.ends_with("/air"));
    if !points_only_to_air || !local.contains("copycat") {
        return None;
    }

    let base_model_path = if local == "copycat_panel" || local.ends_with("_panel") {
        "block/copycat_base/panel"
    } else if local == "copycat_step" || local.ends_with("_step") {
        "block/copycat_base/step"
    } else {
        "block/copycat_base/block"
    };
    let candidate_key = format!("{}:{}", ns, base_model_path);
    let fallback_key = format!("{}:block/copycat_base/block", ns);
    let chosen_path = if model_files.contains_key(&candidate_key) {
        base_model_path.to_string()
    } else if model_files.contains_key(&fallback_key) {
        "block/copycat_base/block".to_string()
    } else {
        return None;
    };

    plan.model_locs.clear();
    plan.model_locs.push((ns.to_string(), chosen_path.clone()));

    if local == "copycat_panel" || local.ends_with("_panel") {
        props.insert(
            "facing".to_string(),
            vec![
                "down".to_string(),
                "east".to_string(),
                "north".to_string(),
                "south".to_string(),
                "up".to_string(),
                "west".to_string(),
            ],
        );
        let variants: Vec<(Vec<(String, String)>, ModelRefTransform)> = [
            ("up", 0, 0),
            ("down", 180, 0),
            ("north", 90, 0),
            ("south", 90, 180),
            ("east", 90, 90),
            ("west", 90, 270),
        ]
        .into_iter()
        .map(|(f, rx, ry)| {
            (
                vec![("facing".to_string(), f.to_string())],
                ModelRefTransform {
                    model_idx: 0,
                    rot_x: rx,
                    rot_y: ry,
                    uvlock: false,
                },
            )
        })
        .collect();
        plan.rule = BlockstateRule::Variants(variants);
    } else if local == "copycat_step" || local.ends_with("_step") {
        props.insert(
            "facing".to_string(),
            vec![
                "east".to_string(),
                "north".to_string(),
                "south".to_string(),
                "west".to_string(),
            ],
        );
        props.insert(
            "half".to_string(),
            vec!["bottom".to_string(), "top".to_string()],
        );
        let mut variants = Vec::new();
        for (f, ry) in [("south", 0), ("west", 90), ("north", 180), ("east", 270)] {
            for (half, rx) in [("bottom", 0), ("top", 180)] {
                variants.push((
                    vec![
                        ("facing".to_string(), f.to_string()),
                        ("half".to_string(), half.to_string()),
                    ],
                    ModelRefTransform {
                        model_idx: 0,
                        rot_x: rx,
                        rot_y: ry,
                        uvlock: false,
                    },
                ));
            }
        }
        plan.rule = BlockstateRule::Variants(variants);
    } else {
        plan.rule = BlockstateRule::Variants(vec![(
            Vec::new(),
            ModelRefTransform {
                model_idx: 0,
                rot_x: 0,
                rot_y: 0,
                uvlock: false,
            },
        )]);
    }

    Some((ns.to_string(), chosen_path))
}

fn parse_vec3_16(arr: Option<&Value>, default: [f32; 3]) -> [f32; 3] {
    let Some(a) = arr.and_then(|v| v.as_array()) else {
        return default;
    };
    if a.len() < 3 {
        return default;
    }
    let f = |i: usize| a[i].as_f64().unwrap_or(default[i] as f64 * 16.0) as f32 / 16.0;
    [f(0), f(1), f(2)]
}

fn deref_tex(merged: &HashMap<String, String>, raw: &str, default_ns: &str) -> Option<String> {
    let mut cur = raw.trim().to_string();
    for _ in 0..8 {
        if let Some(alias) = cur.strip_prefix('#') {
            cur = merged.get(alias)?.clone();
        } else {
            break;
        }
    }
    if cur.is_empty() || cur.starts_with('#') {
        return None;
    }
    let (tns, tp) = normalize_res_loc(&cur, default_ns);
    Some(format!("{}:{}", tns, tp))
}

fn parse_elements_array(
    arr: &[Value],
    merged_tex: &HashMap<String, String>,
    default_ns: &str,
) -> Vec<RawElement> {
    let mut out = Vec::with_capacity(arr.len());
    for el in arr {
        let Some(obj) = el.as_object() else { continue };
        let mut from = parse_vec3_16(obj.get("from"), [0.0, 0.0, 0.0]);
        let mut to = parse_vec3_16(obj.get("to"), [1.0, 1.0, 1.0]);
        for a in 0..3 {
            from[a] = from[a].clamp(-1.5, 2.5);
            to[a] = to[a].clamp(-1.5, 2.5);
            if from[a] > to[a] {
                std::mem::swap(&mut from[a], &mut to[a]);
            }
        }

        let rot = obj
            .get("rotation")
            .and_then(|rv| rv.as_object())
            .and_then(|ro| {
                let angle_deg = ro.get("angle").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                if angle_deg.abs() < 1e-3 {
                    return None;
                }
                let axis = match ro.get("axis").and_then(|v| v.as_str()).unwrap_or("y") {
                    "x" | "X" => 0u8,
                    "z" | "Z" => 2u8,
                    _ => 1u8,
                };
                let origin = parse_vec3_16(ro.get("origin"), [0.5, 0.5, 0.5]);
                let rescale = ro.get("rescale").and_then(|v| v.as_bool()).unwrap_or(false);
                Some(RawElemRot {
                    origin,
                    axis,
                    angle_deg,
                    rescale,
                })
            });

        let mut faces: [Option<RawFace>; 6] = [None, None, None, None, None, None];
        let mut any_face = false;
        if let Some(fobj) = obj.get("faces").and_then(|v| v.as_object()) {
            for (fname, fval) in fobj {
                let Some(fidx) = face_name_to_idx(fname) else {
                    continue;
                };
                let Some(fo) = fval.as_object() else { continue };
                let raw_tex = fo.get("texture").and_then(|v| v.as_str()).unwrap_or("");
                let Some(tex_key) = deref_tex(merged_tex, raw_tex, default_ns) else {
                    continue;
                };
                let uv = if let Some(uarr) = fo.get("uv").and_then(|v| v.as_array()) {
                    if uarr.len() >= 4 {
                        [
                            (uarr[0].as_f64().unwrap_or(0.0) as f32 / 16.0).clamp(0.0, 1.0),
                            (uarr[1].as_f64().unwrap_or(0.0) as f32 / 16.0).clamp(0.0, 1.0),
                            (uarr[2].as_f64().unwrap_or(16.0) as f32 / 16.0).clamp(0.0, 1.0),
                            (uarr[3].as_f64().unwrap_or(16.0) as f32 / 16.0).clamp(0.0, 1.0),
                        ]
                    } else {
                        default_face_uv(fidx, from, to)
                    }
                } else {
                    default_face_uv(fidx, from, to)
                };
                let rot_deg = fo.get("rotation").and_then(|v| v.as_i64()).unwrap_or(0);
                let uv_rot = (((rot_deg / 90) % 4 + 4) % 4) as u8;
                let tint = fo
                    .get("tintindex")
                    .and_then(|v| v.as_i64())
                    .is_some_and(|t| t >= 0);
                let cullface = fo
                    .get("cullface")
                    .and_then(|v| v.as_str())
                    .and_then(face_name_to_idx)
                    .map(|i| i as u8);
                faces[fidx] = Some(RawFace {
                    tex_key,
                    uv,
                    uv_rot,
                    tint,
                    cullface,
                });
                any_face = true;
            }
        }
        if any_face {
            out.push(RawElement {
                from,
                to,
                rot,
                faces,
            });
        }
    }
    out
}

fn make_box_el(
    from16: [f32; 3],
    to16: [f32; 3],
    rot: Option<RawElemRot>,
    tex_keys: [Option<(&str, bool)>; 6],
    merged_tex: &HashMap<String, String>,
    default_ns: &str,
) -> Option<RawElement> {
    let from = [from16[0] / 16.0, from16[1] / 16.0, from16[2] / 16.0];
    let to = [to16[0] / 16.0, to16[1] / 16.0, to16[2] / 16.0];
    let mut faces: [Option<RawFace>; 6] = [None, None, None, None, None, None];
    let mut any = false;
    for (fidx, spec) in tex_keys.iter().enumerate() {
        let Some((alias, tint)) = spec else { continue };
        let resolved = deref_tex(merged_tex, alias, default_ns).or_else(|| {
            // Fallback to common alias keys if template uses #all or #texture
            for fb in [
                "#all", "#texture", "#side", "#top", "#wall", "#planks", "#wool", "#pane",
                "#lantern",
            ] {
                if let Some(r) = deref_tex(merged_tex, fb, default_ns) {
                    return Some(r);
                }
            }
            None
        });
        let Some(tex_key) = resolved else { continue };
        faces[fidx] = Some(RawFace {
            tex_key,
            uv: default_face_uv(fidx, from, to),
            uv_rot: 0,
            tint: *tint,
            cullface: None,
        });
        any = true;
    }
    if any {
        Some(RawElement {
            from,
            to,
            rot,
            faces,
        })
    } else {
        None
    }
}

/// Synthesize authentic vanilla parent template `elements` when a mod model inherits `minecraft:block/*`
/// without declaring its own `"elements"` array!
fn synthesize_vanilla_parent_elements(
    vanilla_parent: &str,
    merged_tex: &HashMap<String, String>,
    default_ns: &str,
) -> Option<Vec<RawElement>> {
    let p = vanilla_parent
        .strip_prefix("minecraft:")
        .unwrap_or(vanilla_parent)
        .strip_prefix("block/")
        .unwrap_or(vanilla_parent);

    let all6 = |k: &'static str, tint: bool| [Some((k, tint)); 6];
    let mut els: Vec<RawElement> = Vec::new();
    let mut push =
        |from: [f32; 3], to: [f32; 3], rot: Option<RawElemRot>, tk: [Option<(&str, bool)>; 6]| {
            if let Some(e) = make_box_el(from, to, rot, tk, merged_tex, default_ns) {
                els.push(e);
            }
        };

    match p {
        "cube_all" | "cube_mirrored_all" | "leaves" => {
            let tint = p == "leaves";
            push(
                [0.0, 0.0, 0.0],
                [16.0, 16.0, 16.0],
                None,
                all6("#all", tint),
            );
        }
        "cube_column" | "cube_column_horizontal" => {
            push(
                [0.0, 0.0, 0.0],
                [16.0, 16.0, 16.0],
                None,
                [
                    Some(("#end", false)),
                    Some(("#end", false)),
                    Some(("#side", false)),
                    Some(("#side", false)),
                    Some(("#side", false)),
                    Some(("#side", false)),
                ],
            );
        }
        "cube_bottom_top" => {
            push(
                [0.0, 0.0, 0.0],
                [16.0, 16.0, 16.0],
                None,
                [
                    Some(("#top", false)),
                    Some(("#bottom", false)),
                    Some(("#side", false)),
                    Some(("#side", false)),
                    Some(("#side", false)),
                    Some(("#side", false)),
                ],
            );
        }
        "orientable" | "orientable_with_bottom" | "orientable_vertical" => {
            let bot = if merged_tex.contains_key("bottom") {
                "#bottom"
            } else {
                "#top"
            };
            let up = if p == "orientable_vertical" {
                "#front"
            } else {
                "#top"
            };
            let north = if p == "orientable_vertical" {
                "#side"
            } else {
                "#front"
            };
            push(
                [0.0, 0.0, 0.0],
                [16.0, 16.0, 16.0],
                None,
                [
                    Some((up, false)),
                    Some((bot, false)),
                    Some(("#side", false)),
                    Some(("#side", false)),
                    Some(("#side", false)),
                    Some((north, false)),
                ],
            );
        }
        "cube" | "cube_directional" | "cube_mirrored" => {
            push(
                [0.0, 0.0, 0.0],
                [16.0, 16.0, 16.0],
                None,
                [
                    Some(("#up", false)),
                    Some(("#down", false)),
                    Some(("#east", false)),
                    Some(("#west", false)),
                    Some(("#south", false)),
                    Some(("#north", false)),
                ],
            );
        }
        "slab" => {
            push(
                [0.0, 0.0, 0.0],
                [16.0, 8.0, 16.0],
                None,
                [
                    Some(("#top", false)),
                    Some(("#bottom", false)),
                    Some(("#side", false)),
                    Some(("#side", false)),
                    Some(("#side", false)),
                    Some(("#side", false)),
                ],
            );
        }
        "slab_top" => {
            push(
                [0.0, 8.0, 0.0],
                [16.0, 16.0, 16.0],
                None,
                [
                    Some(("#top", false)),
                    Some(("#bottom", false)),
                    Some(("#side", false)),
                    Some(("#side", false)),
                    Some(("#side", false)),
                    Some(("#side", false)),
                ],
            );
        }
        "stairs" => {
            let tk = [
                Some(("#top", false)),
                Some(("#bottom", false)),
                Some(("#side", false)),
                Some(("#side", false)),
                Some(("#side", false)),
                Some(("#side", false)),
            ];
            push([0.0, 0.0, 0.0], [16.0, 8.0, 16.0], None, tk);
            push([8.0, 8.0, 0.0], [16.0, 16.0, 16.0], None, tk);
        }
        "outer_stairs" => {
            let tk = [
                Some(("#top", false)),
                Some(("#bottom", false)),
                Some(("#side", false)),
                Some(("#side", false)),
                Some(("#side", false)),
                Some(("#side", false)),
            ];
            push([0.0, 0.0, 0.0], [16.0, 8.0, 16.0], None, tk);
            push([8.0, 8.0, 8.0], [16.0, 16.0, 16.0], None, tk);
        }
        "inner_stairs" => {
            let tk = [
                Some(("#top", false)),
                Some(("#bottom", false)),
                Some(("#side", false)),
                Some(("#side", false)),
                Some(("#side", false)),
                Some(("#side", false)),
            ];
            push([0.0, 0.0, 0.0], [16.0, 8.0, 16.0], None, tk);
            push([8.0, 8.0, 0.0], [16.0, 16.0, 16.0], None, tk);
            push([0.0, 8.0, 8.0], [8.0, 16.0, 16.0], None, tk);
        }
        "cross" | "tinted_cross" => {
            let tint = p == "tinted_cross";
            let r1 = Some(RawElemRot {
                origin: [0.5, 0.5, 0.5],
                axis: 1,
                angle_deg: 45.0,
                rescale: true,
            });
            let r2 = Some(RawElemRot {
                origin: [0.5, 0.5, 0.5],
                axis: 1,
                angle_deg: -45.0,
                rescale: true,
            });
            push(
                [0.8, 0.0, 8.0],
                [15.2, 16.0, 8.0],
                r1,
                [
                    None,
                    None,
                    None,
                    None,
                    Some(("#cross", tint)),
                    Some(("#cross", tint)),
                ],
            );
            push(
                [0.8, 0.0, 8.0],
                [15.2, 16.0, 8.0],
                r2,
                [
                    None,
                    None,
                    None,
                    None,
                    Some(("#cross", tint)),
                    Some(("#cross", tint)),
                ],
            );
        }
        "carpet" => {
            push(
                [0.0, 0.0, 0.0],
                [16.0, 1.0, 16.0],
                None,
                all6("#wool", false),
            );
        }
        "pressure_plate_up" => {
            push(
                [1.0, 0.0, 1.0],
                [15.0, 1.0, 15.0],
                None,
                all6("#texture", false),
            );
        }
        "pressure_plate_down" => {
            push(
                [1.0, 0.0, 1.0],
                [15.0, 0.5, 15.0],
                None,
                all6("#texture", false),
            );
        }
        "fence_post" => {
            push(
                [6.0, 0.0, 6.0],
                [10.0, 16.0, 10.0],
                None,
                all6("#texture", false),
            );
        }
        "fence_side" => {
            push(
                [7.0, 12.0, 0.0],
                [9.0, 15.0, 9.0],
                None,
                all6("#texture", false),
            );
            push(
                [7.0, 6.0, 0.0],
                [9.0, 9.0, 9.0],
                None,
                all6("#texture", false),
            );
        }
        "template_wall_post" => {
            push(
                [4.0, 0.0, 4.0],
                [12.0, 16.0, 12.0],
                None,
                all6("#wall", false),
            );
        }
        "template_wall_side" => {
            push(
                [5.0, 0.0, 0.0],
                [11.0, 14.0, 8.0],
                None,
                all6("#wall", false),
            );
        }
        "template_wall_side_tall" => {
            push(
                [5.0, 0.0, 0.0],
                [11.0, 16.0, 8.0],
                None,
                all6("#wall", false),
            );
        }
        "template_glass_pane_post" => {
            push(
                [7.0, 0.0, 7.0],
                [9.0, 16.0, 9.0],
                None,
                all6("#edge", false),
            );
        }
        "template_glass_pane_side" => {
            push(
                [7.0, 0.0, 0.0],
                [9.0, 16.0, 7.0],
                None,
                [
                    Some(("#edge", false)),
                    Some(("#edge", false)),
                    Some(("#pane", false)),
                    Some(("#pane", false)),
                    Some(("#edge", false)),
                    Some(("#edge", false)),
                ],
            );
        }
        "template_glass_pane_side_alt" => {
            push(
                [7.0, 0.0, 9.0],
                [9.0, 16.0, 16.0],
                None,
                [
                    Some(("#edge", false)),
                    Some(("#edge", false)),
                    Some(("#pane", false)),
                    Some(("#pane", false)),
                    Some(("#edge", false)),
                    Some(("#edge", false)),
                ],
            );
        }
        "template_glass_pane_noside" | "template_glass_pane_noside_alt" => {
            return Some(Vec::new()); // Intentionally empty edge cap
        }
        "template_trapdoor_bottom" | "template_orientable_trapdoor_bottom" => {
            push(
                [0.0, 0.0, 0.0],
                [16.0, 3.0, 16.0],
                None,
                all6("#texture", false),
            );
        }
        "template_trapdoor_top" | "template_orientable_trapdoor_top" => {
            push(
                [0.0, 13.0, 0.0],
                [16.0, 16.0, 16.0],
                None,
                all6("#texture", false),
            );
        }
        "template_trapdoor_open" | "template_orientable_trapdoor_open" => {
            push(
                [0.0, 0.0, 13.0],
                [16.0, 16.0, 16.0],
                None,
                all6("#texture", false),
            );
        }
        "door_bottom_left"
        | "door_bottom_right"
        | "door_bottom_left_open"
        | "door_bottom_right_open" => {
            push(
                [0.0, 0.0, 0.0],
                [3.0, 16.0, 16.0],
                None,
                all6("#bottom", false),
            );
        }
        "door_top_left" | "door_top_right" | "door_top_left_open" | "door_top_right_open" => {
            push(
                [0.0, 0.0, 0.0],
                [3.0, 16.0, 16.0],
                None,
                all6("#top", false),
            );
        }
        "template_lantern" => {
            push(
                [5.0, 0.0, 5.0],
                [11.0, 7.0, 11.0],
                None,
                all6("#lantern", false),
            );
            push(
                [6.0, 7.0, 6.0],
                [10.0, 9.0, 10.0],
                None,
                all6("#lantern", false),
            );
        }
        "template_hanging_lantern" => {
            push(
                [5.0, 1.0, 5.0],
                [11.0, 8.0, 11.0],
                None,
                all6("#lantern", false),
            );
            push(
                [6.0, 8.0, 6.0],
                [10.0, 10.0, 10.0],
                None,
                all6("#lantern", false),
            );
            push(
                [7.0, 10.0, 7.0],
                [9.0, 16.0, 9.0],
                None,
                all6("#lantern", false),
            );
        }
        "template_torch" => {
            push(
                [7.0, 0.0, 7.0],
                [9.0, 10.0, 9.0],
                None,
                all6("#torch", false),
            );
        }
        "template_torch_wall" => {
            let r = Some(RawElemRot {
                origin: [0.0, 3.5 / 16.0, 0.5],
                axis: 2,
                angle_deg: -22.5,
                rescale: false,
            });
            push([-1.0, 3.5, 7.0], [1.0, 13.5, 9.0], r, all6("#torch", false));
        }
        "button" => {
            push(
                [5.0, 0.0, 6.0],
                [11.0, 2.0, 10.0],
                None,
                all6("#texture", false),
            );
        }
        "button_pressed" => {
            push(
                [5.0, 0.0, 6.0],
                [11.0, 1.0, 10.0],
                None,
                all6("#texture", false),
            );
        }
        "template_fence_gate" | "template_fence_gate_wall" => {
            let dy = if p.ends_with("wall") { -3.0 } else { 0.0 };
            push(
                [0.0, 5.0 + dy, 7.0],
                [2.0, 16.0 + dy, 9.0],
                None,
                all6("#texture", false),
            );
            push(
                [14.0, 5.0 + dy, 7.0],
                [16.0, 16.0 + dy, 9.0],
                None,
                all6("#texture", false),
            );
            push(
                [2.0, 6.0 + dy, 7.0],
                [14.0, 15.0 + dy, 9.0],
                None,
                all6("#texture", false),
            );
        }
        "template_fence_gate_open" | "template_fence_gate_wall_open" => {
            let dy = if p.contains("wall") { -3.0 } else { 0.0 };
            push(
                [0.0, 5.0 + dy, 7.0],
                [2.0, 16.0 + dy, 9.0],
                None,
                all6("#texture", false),
            );
            push(
                [14.0, 5.0 + dy, 7.0],
                [16.0, 16.0 + dy, 9.0],
                None,
                all6("#texture", false),
            );
            push(
                [0.0, 6.0 + dy, 9.0],
                [2.0, 15.0 + dy, 15.0],
                None,
                all6("#texture", false),
            );
            push(
                [14.0, 6.0 + dy, 9.0],
                [16.0, 15.0 + dy, 15.0],
                None,
                all6("#texture", false),
            );
        }
        _ => return None,
    }

    if els.is_empty() { None } else { Some(els) }
}

/// Resolve a model's full `parent` chain (and Forge/NeoForge `composite` children) into `RawModel`.
/// Returns `None` if the model uses an unsupported custom binary/code loader without JSON `elements`.
pub fn resolve_raw_model(
    start_ns: &str,
    start_path: &str,
    model_files: &HashMap<String, Value>,
) -> Option<RawModel> {
    let mut merged_tex: HashMap<String, String> = HashMap::new();
    let mut visited: HashSet<String> = HashSet::new();
    let mut cur_key = format!("{}:{}", start_ns, start_path);
    let mut elements_json: Option<Vec<Value>> = None;
    let mut vanilla_parent: Option<String> = None;
    let mut composite_children: Vec<Value> = Vec::new();

    for _ in 0..12 {
        if !visited.insert(cur_key.clone()) {
            break;
        }
        let Some(mval) = model_files.get(&cur_key) else {
            break;
        };

        // Check custom loaders: expand Forge/NeoForge composite children, reject opaque binary loaders (e.g. bbmodel)
        if let Some(ldr) = mval.get("loader").and_then(|v| v.as_str()) {
            if ldr.contains("composite") {
                if let Some(children) = mval.get("children").and_then(|v| v.as_object()) {
                    for child in children.values() {
                        composite_children.push(child.clone());
                    }
                }
            } else if mval.get("elements").is_none() {
                return None;
            }
        }

        if let Some(txs) = mval.get("textures").and_then(|v| v.as_object()) {
            for (k, v) in txs {
                if let Some(vs) = v.as_str() {
                    merged_tex
                        .entry(k.clone())
                        .or_insert_with(|| vs.to_string());
                }
            }
        }
        if elements_json.is_none()
            && let Some(arr) = mval.get("elements").and_then(|v| v.as_array())
        {
            elements_json = Some(arr.clone());
        }
        match mval.get("parent").and_then(|v| v.as_str()) {
            Some(par) => {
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
                    vanilla_parent = Some(format!("minecraft:{}", pp));
                    break;
                }
                cur_key = format!("{}:{}", pns, pp);
            }
            None => break,
        }
    }

    let mut all_elements: Vec<RawElement> = Vec::new();
    if let Some(arr) = elements_json {
        all_elements.extend(parse_elements_array(&arr, &merged_tex, start_ns));
    } else if !composite_children.is_empty() {
        for child in &composite_children {
            let mut child_tex = merged_tex.clone();
            if let Some(txs) = child.get("textures").and_then(|v| v.as_object()) {
                for (k, v) in txs {
                    if let Some(vs) = v.as_str() {
                        child_tex.insert(k.clone(), vs.to_string());
                    }
                }
            }
            if let Some(arr) = child.get("elements").and_then(|v| v.as_array()) {
                all_elements.extend(parse_elements_array(arr, &child_tex, start_ns));
            } else if let Some(par) = child.get("parent").and_then(|v| v.as_str()) {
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
                    if let Some(syn) = synthesize_vanilla_parent_elements(&pp, &child_tex, start_ns)
                    {
                        all_elements.extend(syn);
                    }
                } else if let Some(mut sub) =
                    resolve_raw_model_with_overrides(&pns, &pp, model_files, &child_tex)
                {
                    all_elements.append(&mut sub.elements);
                }
            }
        }
    } else if let Some(ref vp) = vanilla_parent
        && let Some(syn) = synthesize_vanilla_parent_elements(vp, &merged_tex, start_ns)
    {
        all_elements.extend(syn);
    }

    if all_elements.is_empty()
        && !matches!(vanilla_parent.as_deref(), Some(s) if s.contains("noside"))
    {
        return None;
    }

    // Safety cap: if an ultra-dense model has > MAX_BAKED_BOXES_PER_BLOCK elements, keep the largest surface-area ones
    if all_elements.len() > MAX_BAKED_BOXES_PER_BLOCK {
        all_elements.sort_by(|a, b| {
            let area = |e: &RawElement| {
                let dx = (e.to[0] - e.from[0]).abs();
                let dy = (e.to[1] - e.from[1]).abs();
                let dz = (e.to[2] - e.from[2]).abs();
                dx * dy + dy * dz + dx * dz
            };
            area(b)
                .partial_cmp(&area(a))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        all_elements.truncate(MAX_BAKED_BOXES_PER_BLOCK);
    }

    Some(RawModel {
        elements: all_elements,
    })
}

fn resolve_raw_model_with_overrides(
    start_ns: &str,
    start_path: &str,
    model_files: &HashMap<String, Value>,
    override_tex: &HashMap<String, String>,
) -> Option<RawModel> {
    let mut merged_tex = override_tex.clone();
    let mut visited: HashSet<String> = HashSet::new();
    let mut cur_key = format!("{}:{}", start_ns, start_path);
    let mut elements_json: Option<Vec<Value>> = None;
    let mut vanilla_parent: Option<String> = None;

    for _ in 0..10 {
        if !visited.insert(cur_key.clone()) {
            break;
        }
        let Some(mval) = model_files.get(&cur_key) else {
            break;
        };
        if let Some(txs) = mval.get("textures").and_then(|v| v.as_object()) {
            for (k, v) in txs {
                if let Some(vs) = v.as_str() {
                    merged_tex
                        .entry(k.clone())
                        .or_insert_with(|| vs.to_string());
                }
            }
        }
        if elements_json.is_none()
            && let Some(arr) = mval.get("elements").and_then(|v| v.as_array())
        {
            elements_json = Some(arr.clone());
        }
        match mval.get("parent").and_then(|v| v.as_str()) {
            Some(par) => {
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
                    vanilla_parent = Some(format!("minecraft:{}", pp));
                    break;
                }
                cur_key = format!("{}:{}", pns, pp);
            }
            None => break,
        }
    }

    let els = if let Some(arr) = elements_json {
        parse_elements_array(&arr, &merged_tex, start_ns)
    } else if let Some(ref vp) = vanilla_parent {
        synthesize_vanilla_parent_elements(vp, &merged_tex, start_ns).unwrap_or_default()
    } else {
        Vec::new()
    };
    if els.is_empty() {
        None
    } else {
        Some(RawModel { elements: els })
    }
}

/// Detect whether a compiled model is a simple uniform unrotated [0,1]^3 full cube
/// (eligible for Pass 1 Greedy Meshing fast path!).
pub fn check_uniform_full_cube(elements: &[CompiledElement]) -> bool {
    if elements.len() != 1 {
        return false;
    }
    let e = &elements[0];
    if e.rot.is_some() {
        return false;
    }
    let eq = |a: f32, b: f32| (a - b).abs() < 1e-3;
    if !(eq(e.from[0], 0.0)
        && eq(e.from[1], 0.0)
        && eq(e.from[2], 0.0)
        && eq(e.to[0], 1.0)
        && eq(e.to[1], 1.0)
        && eq(e.to[2], 1.0))
    {
        return false;
    }
    // All 6 faces must exist, untinted, unrotated UV, full [0,0,1,1], and all 4 side faces share one tile
    let mut side_tile: Option<u16> = None;
    for (fidx, fopt) in e.faces.iter().enumerate() {
        let Some(f) = fopt else { return false };
        if f.uv_rot != 0 || f.tint {
            return false;
        }
        if !(eq(f.uv[0], 0.0) && eq(f.uv[1], 0.0) && eq(f.uv[2], 1.0) && eq(f.uv[3], 1.0)) {
            return false;
        }
        if fidx >= 2 {
            if let Some(st) = side_tile {
                if st != f.tile {
                    return false;
                }
            } else {
                side_tile = Some(f.tile);
            }
        }
    }
    true
}

// ============================================================================
// 3D Rotation Math & Exact BlockState Baking (Variants + Multipart + Rotations)
// ============================================================================

#[inline]
fn mat3_mul(a: [[f32; 3]; 3], b: [[f32; 3]; 3]) -> [[f32; 3]; 3] {
    let mut o = [[0.0f32; 3]; 3];
    for r in 0..3 {
        for c in 0..3 {
            o[r][c] = a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c];
        }
    }
    o
}

#[inline]
pub fn mat3_vec(m: [[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

#[inline]
pub fn mat3_transpose_vec(m: [[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[1][0] * v[1] + m[2][0] * v[2],
        m[0][1] * v[0] + m[1][1] * v[1] + m[2][1] * v[2],
        m[0][2] * v[0] + m[1][2] * v[1] + m[2][2] * v[2],
    ]
}

const MAT3_IDENTITY: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// Right-handed CCW rotation matrix around +X (0), +Y (1), or +Z (2) by `deg` degrees.
fn rot_axis_ccw(axis: u8, deg: f32) -> [[f32; 3]; 3] {
    let rad = deg.to_radians();
    let (s, c) = rad.sin_cos();
    // Snap near-exact 90° multiples to exact integers for crisp precision
    let s = if s.abs() < 1e-6 {
        0.0
    } else if (s - 1.0).abs() < 1e-6 {
        1.0
    } else if (s + 1.0).abs() < 1e-6 {
        -1.0
    } else {
        s
    };
    let c = if c.abs() < 1e-6 {
        0.0
    } else if (c - 1.0).abs() < 1e-6 {
        1.0
    } else if (c + 1.0).abs() < 1e-6 {
        -1.0
    } else {
        c
    };
    match axis {
        0 => [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]],
        1 => [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]],
        _ => [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]],
    }
}

/// Rotate an axis-aligned face index `0..5` by matrix `m` (returns `255` if not axis-aligned).
fn rotate_cullface(cullface: u8, m: [[f32; 3]; 3]) -> u8 {
    if cullface >= 6 {
        return 255;
    }
    let n = mat3_vec(m, face_normal(cullface as usize));
    if n[1] > 0.99 {
        FACE_UP as u8
    } else if n[1] < -0.99 {
        FACE_DOWN as u8
    } else if n[0] > 0.99 {
        FACE_EAST as u8
    } else if n[0] < -0.99 {
        FACE_WEST as u8
    } else if n[2] > 0.99 {
        FACE_SOUTH as u8
    } else if n[2] < -0.99 {
        FACE_NORTH as u8
    } else {
        255
    }
}

fn bake_element(el: &CompiledElement, mref: ModelRefTransform) -> BakedBox {
    let mut bmin = el.from;
    let mut bmax = el.to;

    // 1. Apply element.rotation (with optional MC rescale around origin!)
    let (r_elem, t_elem, elem_has_rot) = if let Some(er) = el.rot {
        if er.rescale && er.angle_deg.abs() <= 45.5 {
            let cos_a = er.angle_deg.to_radians().cos().abs().max(0.5);
            let scale = 1.0 / cos_a;
            for a in 0..3 {
                if a as u8 != er.axis {
                    bmin[a] = er.origin[a] + (bmin[a] - er.origin[a]) * scale;
                    bmax[a] = er.origin[a] + (bmax[a] - er.origin[a]) * scale;
                }
            }
        }
        let r = rot_axis_ccw(er.axis, er.angle_deg);
        let ro = mat3_vec(r, er.origin);
        let t = [
            er.origin[0] - ro[0],
            er.origin[1] - ro[1],
            er.origin[2] - ro[2],
        ];
        (r, t, true)
    } else {
        (MAT3_IDENTITY, [0.0, 0.0, 0.0], false)
    };

    // 2. Apply blockstate rotation: MC applies X clockwise first, THEN Y clockwise, around (0.5, 0.5, 0.5)!
    let bs_has_rot = mref.rot_x != 0 || mref.rot_y != 0;
    let (r_total, t_total, has_rot) = if bs_has_rot {
        let rx = if mref.rot_x != 0 {
            rot_axis_ccw(0, -(mref.rot_x as f32))
        } else {
            MAT3_IDENTITY
        };
        let ry = if mref.rot_y != 0 {
            rot_axis_ccw(1, -(mref.rot_y as f32))
        } else {
            MAT3_IDENTITY
        };
        let r_bs = mat3_mul(ry, rx);
        let c = [0.5f32, 0.5, 0.5];
        let rc = mat3_vec(r_bs, c);
        let t_bs = [c[0] - rc[0], c[1] - rc[1], c[2] - rc[2]];

        // Compose: p_world = r_bs * (r_elem * p + t_elem) + t_bs
        let r_all = mat3_mul(r_bs, r_elem);
        let r_bs_te = mat3_vec(r_bs, t_elem);
        let t_all = [
            r_bs_te[0] + t_bs[0],
            r_bs_te[1] + t_bs[1],
            r_bs_te[2] + t_bs[2],
        ];
        (r_all, t_all, true)
    } else {
        (r_elem, t_elem, elem_has_rot)
    };

    // 3. Build per-face descriptors (adjusting cullface and optional uvlock!)
    let mut faces = [BakedFace::default(); 6];
    for (fidx, fopt) in el.faces.iter().enumerate() {
        let Some(cf) = fopt else { continue };
        let mut uv_rot = cf.uv_rot;
        if mref.uvlock && bs_has_rot && !elem_has_rot {
            // Counter-rotate texture on faces whose plane stayed perpendicular to the blockstate rotation axis
            if mref.rot_y != 0 && (fidx == FACE_UP || fidx == FACE_DOWN) {
                let steps = ((mref.rot_y / 90) % 4) as u8;
                uv_rot = if fidx == FACE_UP {
                    (uv_rot + 4 - steps) & 3
                } else {
                    (uv_rot + steps) & 3
                };
            }
            if mref.rot_x != 0 && (fidx == FACE_EAST || fidx == FACE_WEST) {
                let steps = ((mref.rot_x / 90) % 4) as u8;
                uv_rot = if fidx == FACE_EAST {
                    (uv_rot + steps) & 3
                } else {
                    (uv_rot + 4 - steps) & 3
                };
            }
        }
        let cull = if elem_has_rot {
            255
        } else if bs_has_rot {
            rotate_cullface(cf.cullface, r_total)
        } else {
            cf.cullface
        };
        faces[fidx] = BakedFace {
            present: true,
            tile: cf.tile,
            uv: cf.uv,
            uv_rot,
            tint: cf.tint,
            cullface: cull,
        };
    }

    BakedBox {
        bmin,
        bmax,
        has_rot,
        rot: r_total,
        trans: t_total,
        faces,
    }
}

/// Extract blockstate properties `[k1=v1,k2=v2]` from a full block spec string.
pub fn parse_spec_props(full_spec: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let Some(start) = full_spec.find('[') else {
        return map;
    };
    let inner = full_spec[start + 1..].trim_end_matches(']');
    for kv in inner.split(',') {
        if let Some(eq) = kv.find('=') {
            let k = kv[..eq].trim().to_lowercase();
            let v = kv[eq + 1..].trim().to_lowercase();
            if !k.is_empty() && !v.is_empty() {
                map.insert(k, v);
            }
        }
    }
    map
}

fn default_prop_value<'a>(key: &str, declared: &'a BTreeMap<String, Vec<String>>) -> &'a str {
    if let Some(vals) = declared.get(key) {
        // Wall & railing center posts default `up=true` in Minecraft (standalone wall/post has a center pillar!)
        if key == "up" && vals.iter().any(|s| s == "true") && !declared.contains_key("down") {
            let has_wall_arm = ["north", "south", "east", "west"].iter().any(|d| {
                declared
                    .get(*d)
                    .is_some_and(|nv| nv.iter().any(|s| s == "low" || s == "tall"))
            });
            let has_4dir_rail = ["north", "south", "east", "west"].iter().all(|d| {
                declared
                    .get(*d)
                    .is_some_and(|nv| nv.iter().any(|s| s == "true"))
            });
            if has_wall_arm || has_4dir_rail {
                return "true";
            }
        }
        // Stackable tanks (e.g. create:fluid_tank) have `top=true, bottom=true` when standalone
        if (key == "top" || key == "bottom")
            && vals.iter().any(|s| s == "true")
            && declared
                .get("shape")
                .is_some_and(|sv| sv.iter().any(|s| s == "plain" || s == "window"))
        {
            return "true";
        }
        for pref in [
            "false", "none", "bottom", "straight", "single", "lower", "normal", "north", "y", "0",
            "1",
        ] {
            if let Some(found) = vals.iter().find(|s| s.as_str() == pref) {
                return found.as_str();
            }
        }
        if let Some(first) = vals.first() {
            return first.as_str();
        }
    }
    "false"
}

fn eval_when(
    expr: &WhenExpr,
    spec_props: &BTreeMap<String, String>,
    declared: &BTreeMap<String, Vec<String>>,
) -> bool {
    match expr {
        WhenExpr::Always => true,
        WhenExpr::And(subs) => subs.iter().all(|s| eval_when(s, spec_props, declared)),
        WhenExpr::Or(subs) => subs.iter().any(|s| eval_when(s, spec_props, declared)),
        WhenExpr::Match(pairs) => pairs.iter().all(|(k, allowed)| {
            let actual = spec_props
                .get(k)
                .map(|s| s.as_str())
                .unwrap_or_else(|| default_prop_value(k, declared));
            allowed.iter().any(|a| a == actual)
        }),
    }
}

fn is_preferred_default_val(v: &str) -> bool {
    matches!(
        v,
        "bottom"
            | "straight"
            | "false"
            | "none"
            | "0"
            | "1"
            | "normal"
            | "single"
            | "lower"
            | "north"
            | "y"
            | "floor"
            | "default"
    )
}

impl ModBlockModelDef {
    /// Bake the exact `BakedBlockModel` for a specific blockstate `full_spec` (e.g. `"mod:chair[facing=east]"`).
    /// Returns `None` if this state resolves to a plain uniform FullCube (fast-path Greedy Meshing) or has no boxes.
    pub fn bake_for_spec(
        &self,
        full_spec: &str,
        declared_props: &BTreeMap<String, Vec<String>>,
        transparent: bool,
        emissive: bool,
        has_cutout: bool,
    ) -> Option<BakedBlockModel> {
        let spec_props = parse_spec_props(full_spec);
        let mut chosen: Vec<ModelRefTransform> = Vec::new();

        match &self.rule {
            BlockstateRule::Variants(rules) => {
                if rules.is_empty() {
                    return None;
                }
                let mut best_idx: Option<usize> = None;
                let mut best_score: i32 = i32::MIN;
                for (i, (pairs, _)) in rules.iter().enumerate() {
                    let mut exact_matches = 0i32;
                    let mut mismatches = 0i32;
                    let mut default_bonus = 0i32;
                    for (pk, pv) in pairs {
                        if let Some(sv) = spec_props.get(pk) {
                            if sv == pv {
                                exact_matches += 1;
                            } else {
                                mismatches += 1;
                            }
                        } else if is_preferred_default_val(pv) {
                            default_bonus += 1;
                        }
                    }
                    // Heavily penalize any explicit property mismatch so matching variants always win!
                    let score = exact_matches * 100 - mismatches * 10_000 + default_bonus * 2
                        - (pairs.len() as i32);
                    if score > best_score {
                        best_score = score;
                        best_idx = Some(i);
                    }
                }
                if let Some(i) = best_idx {
                    chosen.push(rules[i].1);
                }
            }
            BlockstateRule::Multipart(clauses) => {
                for (when, mref) in clauses {
                    if eval_when(when, &spec_props, declared_props) {
                        chosen.push(*mref);
                    }
                }
            }
        }

        if chosen.is_empty() {
            return None;
        }

        // Fast-path check: single unrotated uniform FullCube -> let Pass 1 Greedy Meshing handle it!
        if chosen.len() == 1 {
            let mref = chosen[0];
            if mref.rot_x == 0
                && mref.rot_y == 0
                && let Some(cm) = self.models.get(mref.model_idx)
                && cm.is_uniform_full_cube
            {
                return None;
            }
        }

        let mut boxes: Vec<BakedBox> = Vec::new();
        for mref in chosen {
            let Some(cm) = self.models.get(mref.model_idx) else {
                continue;
            };
            for el in &cm.elements {
                if boxes.len() >= MAX_BAKED_BOXES_PER_BLOCK {
                    break;
                }
                boxes.push(bake_element(el, mref));
            }
        }

        if boxes.is_empty() {
            return None;
        }

        // Estimate solid volume for shadow casting & full-cube occlusion check
        let mut vol_sum = 0.0f32;
        for b in &boxes {
            let dx = (b.bmax[0] - b.bmin[0]).abs();
            let dy = (b.bmax[1] - b.bmin[1]).abs();
            let dz = (b.bmax[2] - b.bmin[2]).abs();
            vol_sum += dx * dy * dz;
        }
        let casts_shadow = !transparent && !emissive && vol_sum >= 0.12;
        let is_axis_perm_rot = |m: [[f32; 3]; 3]| {
            m.iter().all(|row| {
                row.iter()
                    .all(|&v| v.abs() < 1e-4 || (v.abs() - 1.0).abs() < 1e-4)
            })
        };
        let is_opaque_full_cube = !transparent
            && !has_cutout
            && boxes.len() == 1
            && (!boxes[0].has_rot || is_axis_perm_rot(boxes[0].rot))
            && (boxes[0].bmin[0] <= 0.002
                && boxes[0].bmin[1] <= 0.002
                && boxes[0].bmin[2] <= 0.002)
            && (boxes[0].bmax[0] >= 0.998
                && boxes[0].bmax[1] >= 0.998
                && boxes[0].bmax[2] >= 0.998)
            && boxes[0].faces.iter().all(|f| f.present);

        Some(BakedBlockModel {
            boxes,
            casts_shadow,
            is_opaque_full_cube,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesher::mesh_chunk_binary;
    use crate::mods::ModRegistry;
    use crate::raycast::render_camera_png;
    use crate::world::World;
    use image::codecs::png::PngEncoder;
    use image::{ColorType, ImageEncoder};
    use std::io::{Cursor, Write};
    use std::path::PathBuf;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    fn make_solid_png(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
        let mut buf = vec![0u8; (w * h * 4) as usize];
        for px in buf.as_chunks_mut::<4>().0 {
            px.copy_from_slice(&rgba);
        }
        let mut out = Vec::new();
        PngEncoder::new(&mut out)
            .write_image(&buf, w, h, ColorType::Rgba8.into())
            .unwrap();
        out
    }

    /// 64x64 4-quadrant high-res UV sprite sheet:
    /// TL (u 0..8, v 0..8) = RED, TR (8..16, 0..8) = GREEN, BL (0..8, 8..16) = BLUE, BR (8..16, 8..16) = YELLOW
    fn make_64x64_quadrant_sheet() -> Vec<u8> {
        let mut buf = vec![0u8; 64 * 64 * 4];
        for y in 0..64usize {
            for x in 0..64usize {
                let c = match (x >= 32, y >= 32) {
                    (false, false) => [230, 40, 40, 255], // TL: red
                    (true, false) => [40, 220, 40, 255],  // TR: green
                    (false, true) => [40, 80, 240, 255],  // BL: blue
                    (true, true) => [240, 220, 40, 255],  // BR: yellow
                };
                let off = (y * 64 + x) * 4;
                buf[off..off + 4].copy_from_slice(&c);
            }
        }
        let mut out = Vec::new();
        PngEncoder::new(&mut out)
            .write_image(&buf, 64, 64, ColorType::Rgba8.into())
            .unwrap();
        out
    }

    /// 16x16 cutout frame: 2px gold border (a=255), hollow transparent center (a=0)!
    fn make_cutout_frame_png() -> Vec<u8> {
        let mut buf = vec![0u8; 16 * 16 * 4];
        for y in 0..16usize {
            for x in 0..16usize {
                let border = !(2..14).contains(&x) || !(2..14).contains(&y);
                let c = if border {
                    [235, 195, 50, 255]
                } else {
                    [0, 0, 0, 0]
                };
                let off = (y * 16 + x) * 4;
                buf[off..off + 4].copy_from_slice(&c);
            }
        }
        let mut out = Vec::new();
        PngEncoder::new(&mut out)
            .write_image(&buf, 16, 16, ColorType::Rgba8.into())
            .unwrap();
        out
    }

    #[test]
    fn test_tier2_mod_3d_models_mesher_gpu_and_cpu_raycast() {
        let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp_mods = std::env::temp_dir().join("ouranix_test_tier2_mod_models");
        let _ = std::fs::remove_dir_all(&tmp_mods);

        let mut reg = ModRegistry::init(assets.clone(), tmp_mods.clone());

        // Build a comprehensive Tier-2 synthetic mod JAR exercising EVERY feature:
        // 1. Multi-box chair using 64x64 UV sprite sheet + sub-UV cropping + facing rotation
        // 2. Sloped 22.5° + 45° pitched roof with overhanging eave (from.x = -6, to.x = 22) + rescale
        // 3. Multipart ornate railing with unconditional post + pipe values + OR/AND clauses
        // 4. Cutout lantern cage (outer cutout box + solid bright-red inner core!)
        // 5. Vanilla parent `minecraft:block/orientable` directional brass furnace!
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zw = ZipWriter::new(&mut cursor);
            let opt = SimpleFileOptions::default();

            zw.start_file("META-INF/neoforge.mods.toml", opt).unwrap();
            zw.write_all(
                b"[[mods]]\nmodId=\"archcraft\"\ndisplayName=\"ArchCraft 3D\"\nversion=\"2.0.0\"\n",
            )
            .unwrap();

            // Textures (including custom subfolder `textures/furniture/sheet.png`!)
            zw.start_file("assets/archcraft/textures/furniture/sheet.png", opt)
                .unwrap();
            zw.write_all(&make_64x64_quadrant_sheet()).unwrap();
            zw.start_file("assets/archcraft/textures/block/cutout_cage.png", opt)
                .unwrap();
            zw.write_all(&make_cutout_frame_png()).unwrap();
            zw.start_file("assets/archcraft/textures/block/ruby_core.png", opt)
                .unwrap();
            zw.write_all(&make_solid_png(16, 16, [235, 30, 30, 255]))
                .unwrap();
            zw.start_file("assets/archcraft/textures/block/furnace_front.png", opt)
                .unwrap();
            zw.write_all(&make_solid_png(16, 16, [30, 110, 245, 255]))
                .unwrap();
            zw.start_file("assets/archcraft/textures/block/furnace_side.png", opt)
                .unwrap();
            zw.write_all(&make_solid_png(16, 16, [150, 150, 150, 255]))
                .unwrap();
            zw.start_file("assets/archcraft/textures/block/roof_tile.png", opt)
                .unwrap();
            zw.write_all(&make_solid_png(16, 16, [175, 72, 48, 255]))
                .unwrap();

            // 1. Multi-box chair with 64x64 UV sheet sub-rects
            zw.start_file("assets/archcraft/blockstates/royal_chair.json", opt)
                .unwrap();
            zw.write_all(
                br#"{
                "variants": {
                    "facing=north": {"model": "archcraft:block/royal_chair"},
                    "facing=east":  {"model": "archcraft:block/royal_chair", "y": 90},
                    "facing=south": {"model": "archcraft:block/royal_chair", "y": 180},
                    "facing=west":  {"model": "archcraft:block/royal_chair", "y": 270}
                }
            }"#,
            )
            .unwrap();
            zw.start_file("assets/archcraft/models/block/royal_chair.json", opt)
                .unwrap();
            zw.write_all(br##"{
                "textures": {"atlas": "archcraft:furniture/sheet"},
                "elements": [
                    {
                        "from": [2, 6, 2], "to": [14, 9, 14],
                        "faces": {
                            "up":    {"texture": "#atlas", "uv": [0, 0, 8, 8]},
                            "down":  {"texture": "#atlas", "uv": [8, 8, 16, 16]},
                            "north": {"texture": "#atlas", "uv": [8, 0, 16, 8]},
                            "south": {"texture": "#atlas", "uv": [0, 8, 8, 16]},
                            "east":  {"texture": "#atlas", "uv": [8, 0, 16, 8], "rotation": 90},
                            "west":  {"texture": "#atlas", "uv": [8, 0, 16, 8], "rotation": 270}
                        }
                    },
                    {
                        "from": [2, 9, 12], "to": [14, 16, 14],
                        "rotation": {"origin": [8, 9, 13], "axis": "x", "angle": -22.5, "rescale": false},
                        "faces": {
                            "north": {"texture": "#atlas", "uv": [0, 0, 8, 8]},
                            "south": {"texture": "#atlas", "uv": [8, 8, 16, 16]},
                            "up":    {"texture": "#atlas", "uv": [0, 0, 8, 8]},
                            "east":  {"texture": "#atlas", "uv": [8, 0, 16, 8]},
                            "west":  {"texture": "#atlas", "uv": [8, 0, 16, 8]}
                        }
                    }
                ]
            }"##).unwrap();

            // 2. Sloped pitched roof with overhang (-6..22) and 45° rescaled ridge
            zw.start_file("assets/archcraft/blockstates/pitched_roof.json", opt)
                .unwrap();
            zw.write_all(
                br##"{
                "variants": {
                    "facing=north": {"model": "archcraft:block/pitched_roof"},
                    "facing=east":  {"model": "archcraft:block/pitched_roof", "y": 90}
                }
            }"##,
            )
            .unwrap();
            zw.start_file("assets/archcraft/models/block/pitched_roof.json", opt)
                .unwrap();
            zw.write_all(br##"{
                "textures": {"tile": "archcraft:block/roof_tile"},
                "elements": [
                    {
                        "from": [-6, 8, 0], "to": [22, 12, 16],
                        "rotation": {"origin": [8, 8, 8], "axis": "x", "angle": 45, "rescale": true},
                        "faces": {
                            "up": {"texture": "#tile"}, "down": {"texture": "#tile"},
                            "north": {"texture": "#tile"}, "south": {"texture": "#tile"},
                            "east": {"texture": "#tile"}, "west": {"texture": "#tile"}
                        }
                    }
                ]
            }"##).unwrap();

            // 3. Multipart ornate railing
            zw.start_file("assets/archcraft/blockstates/ornate_rail.json", opt)
                .unwrap();
            zw.write_all(br##"{
                "multipart": [
                    {"apply": {"model": "archcraft:block/rail_post"}},
                    {"when": {"north": "true"}, "apply": {"model": "archcraft:block/rail_arm"}},
                    {"when": {"OR": [{"east": "low|tall"}, {"south": "true"}]}, "apply": {"model": "archcraft:block/rail_arm", "y": 90}}
                ]
            }"##).unwrap();
            zw.start_file("assets/archcraft/models/block/rail_post.json", opt)
                .unwrap();
            zw.write_all(br##"{
                "textures": {"t": "archcraft:block/furnace_side"},
                "elements": [{"from": [6, 0, 6], "to": [10, 16, 10], "faces": {"up":{"texture":"#t"},"down":{"texture":"#t"},"north":{"texture":"#t"},"south":{"texture":"#t"},"east":{"texture":"#t"},"west":{"texture":"#t"}}}]
            }"##).unwrap();
            zw.start_file("assets/archcraft/models/block/rail_arm.json", opt)
                .unwrap();
            zw.write_all(br##"{
                "textures": {"t": "archcraft:block/roof_tile"},
                "elements": [{"from": [7, 10, 0], "to": [9, 13, 8], "faces": {"up":{"texture":"#t"},"down":{"texture":"#t"},"north":{"texture":"#t"},"south":{"texture":"#t"},"east":{"texture":"#t"},"west":{"texture":"#t"}}}]
            }"##).unwrap();

            // 4. Cutout lantern cage wrapping a solid bright-red core!
            zw.start_file("assets/archcraft/blockstates/ruby_cage.json", opt)
                .unwrap();
            zw.write_all(br##"{"variants": {"": {"model": "archcraft:block/ruby_cage"}}}"##)
                .unwrap();
            zw.start_file("assets/archcraft/models/block/ruby_cage.json", opt)
                .unwrap();
            zw.write_all(
                br##"{
                "textures": {
                    "cage": "archcraft:block/cutout_cage",
                    "core": "archcraft:block/ruby_core"
                },
                "elements": [
                    {
                        "from": [0, 0, 0], "to": [16, 16, 16],
                        "faces": {
                            "up":{"texture":"#cage"},"down":{"texture":"#cage"},
                            "north":{"texture":"#cage"},"south":{"texture":"#cage"},
                            "east":{"texture":"#cage"},"west":{"texture":"#cage"}
                        }
                    },
                    {
                        "from": [4, 4, 4], "to": [12, 12, 12],
                        "faces": {
                            "up":{"texture":"#core"},"down":{"texture":"#core"},
                            "north":{"texture":"#core"},"south":{"texture":"#core"},
                            "east":{"texture":"#core"},"west":{"texture":"#core"}
                        }
                    }
                ]
            }"##,
            )
            .unwrap();

            // 5. Vanilla `minecraft:block/orientable` directional brass furnace!
            zw.start_file("assets/archcraft/blockstates/brass_furnace.json", opt)
                .unwrap();
            zw.write_all(
                br#"{
                "variants": {
                    "facing=north": {"model": "archcraft:block/brass_furnace"},
                    "facing=east":  {"model": "archcraft:block/brass_furnace", "y": 90},
                    "facing=south": {"model": "archcraft:block/brass_furnace", "y": 180},
                    "facing=west":  {"model": "archcraft:block/brass_furnace", "y": 270}
                }
            }"#,
            )
            .unwrap();
            zw.start_file("assets/archcraft/models/block/brass_furnace.json", opt)
                .unwrap();
            zw.write_all(
                br#"{
                "parent": "minecraft:block/orientable",
                "textures": {
                    "front": "archcraft:block/furnace_front",
                    "side":  "archcraft:block/furnace_side",
                    "top":   "archcraft:block/furnace_side"
                }
            }"#,
            )
            .unwrap();

            zw.finish().unwrap();
        }

        let rep = reg
            .import_jar_bytes(&cursor.into_inner(), "archcraft-2.0.0.jar")
            .unwrap();
        assert_eq!(rep.blocks_added, 5);
        assert_eq!(
            rep.custom_3d_models, 5,
            "All 5 custom/orientable blocks should compile 3D models!"
        );
        // 6 base PNGs + 4 cropped quadrants from 64x64 UV sheet = >= 10 tiles added!
        assert!(
            rep.textures_added >= 10,
            "Expected >=10 tiles (6 base + 4 hi-res cropped quadrants), got {}",
            rep.textures_added
        );

        let mut world = World::new(&assets);
        world.palette.sync_from_mods(&reg);

        // Verify multipart box counts for default vs connected states
        let rail_solo_id = world
            .palette
            .get_or_insert("archcraft:ornate_rail[north=false,east=none,south=false]");
        let rail_conn_id = world
            .palette
            .get_or_insert("archcraft:ornate_rail[north=true,east=tall,south=false]");
        assert_eq!(
            world
                .palette
                .vis(rail_solo_id)
                .baked_model
                .as_ref()
                .unwrap()
                .boxes
                .len(),
            1
        );
        assert_eq!(
            world
                .palette
                .vis(rail_conn_id)
                .baked_model
                .as_ref()
                .unwrap()
                .boxes
                .len(),
            3
        );

        // Verify cutout cage is NOT marked semi-transparent (renders crisp cutout opaque!) and has 2 boxes
        let cage_id = world.palette.get_or_insert("archcraft:ruby_cage");
        assert!(!world.palette.vis(cage_id).transparent);
        assert_eq!(
            world
                .palette
                .vis(cage_id)
                .baked_model
                .as_ref()
                .unwrap()
                .boxes
                .len(),
            2
        );

        // Verify overhanging pitched roof at lx=0 meshes cleanly into OCH2 with valid coordinates (< 64 for x < 0!)
        let roof_id = world
            .palette
            .get_or_insert("archcraft:pitched_roof[facing=north]");
        let chair_id = world
            .palette
            .get_or_insert("archcraft:royal_chair[facing=east]");
        let furn_id = world
            .palette
            .get_or_insert("archcraft:brass_furnace[facing=east]");
        world.set_id(0, 64, 0, roof_id);
        world.set_id(4, 64, 0, chair_id);
        world.set_id(8, 64, 0, cage_id);
        world.set_id(12, 64, 0, furn_id);
        let mesh = mesh_chunk_binary(&world, 0, 0);
        assert_eq!(&mesh[0..4], b"OCH2");
        let op_verts = u32::from_le_bytes([mesh[16], mesh[17], mesh[18], mesh[19]]);
        assert!(
            op_verts >= 100,
            "Expected rich custom 3D mesh vertices, got {}",
            op_verts
        );
        // Verify overhanging vertex has x_q < 64 (i.e. x < 0.0 relative to chunk origin!)
        let mut found_overhang = false;
        let mut found_hi_uv = false;
        for vi in 0..op_verts as usize {
            let off = 24 + vi * 16;
            let xq = u16::from_le_bytes([mesh[off], mesh[off + 1]]);
            let flags = u16::from_le_bytes([mesh[off + 14], mesh[off + 15]]);
            if xq < 64 {
                found_overhang = true;
            }
            if (flags & 16) != 0 {
                found_hi_uv = true;
            }
        }
        assert!(
            found_overhang,
            "Expected overhanging roof vertex with x_q < 64 in OCH2!"
        );
        assert!(
            found_hi_uv,
            "Expected hi-res UV flag (bit 4) on custom mod model vertices!"
        );

        // Verify cutout pass-through on ruby_cage: camera looking straight at center of (8.5, 64.5, 0.5)
        // MUST see the bright-red inner core through the cutout center hole!
        let _ = crate::gpu::init_gpu(&assets, true);
        crate::gpu::reload_gpu_atlas(&reg.atlas_rgba, reg.grid_cols, reg.tile_px, reg.atlas_px);

        let png_cage = render_camera_png(
            &world,
            &crate::raycast::CameraView::new(
                [8.5, 64.5, -2.5],
                [8.5, 64.5, 0.5],
                50.0,
                [160, 120],
                64.0,
                "day",
                None,
            ),
        );
        let img_cage = image::load_from_memory(&png_cage).unwrap().to_rgba8();
        let cp = img_cage.get_pixel(80, 60);
        assert!(
            cp[0] > cp[1] + 50 && cp[0] > cp[2] + 50,
            "Center of ruby_cage should see RED inner core through cutout hole, got {:?}",
            cp
        );

        // Verify brass_furnace[facing=east]: viewing from +X (East) sees BLUE front, viewing from -Z (North) sees GRAY side!
        let png_east = render_camera_png(
            &world,
            &crate::raycast::CameraView::new(
                [15.0, 64.5, 0.5],
                [12.5, 64.5, 0.5],
                45.0,
                [160, 120],
                64.0,
                "day",
                None,
            ),
        );
        let img_east = image::load_from_memory(&png_east).unwrap().to_rgba8();
        let pe = img_east.get_pixel(80, 60);
        assert!(
            pe[2] > pe[0] + 50,
            "brass_furnace[facing=east] viewed from East MUST show BLUE front, got {:?}",
            pe
        );

        let png_north = render_camera_png(
            &world,
            &crate::raycast::CameraView::new(
                [12.5, 64.5, -2.5],
                [12.5, 64.5, 0.5],
                45.0,
                [160, 120],
                64.0,
                "day",
                None,
            ),
        );
        let img_north = image::load_from_memory(&png_north).unwrap().to_rgba8();
        let pn = img_north.get_pixel(80, 60);
        assert!(
            (pn[0] as i32 - pn[2] as i32).abs() < 30,
            "brass_furnace[facing=east] viewed from North MUST show neutral GRAY side, got {:?}",
            pn
        );

        // Optional visual inspection showcase (ONLY writes when OURANIX_WRITE_MOD3D_PREVIEW is explicitly set!)
        if let Ok(out_path) = std::env::var("OURANIX_WRITE_MOD3D_PREVIEW") {
            let floor_id = world.palette.get_or_insert("minecraft:polished_deepslate");
            for x in -2..=15 {
                for z in -3..=3 {
                    world.set_id(x, 63, z, floor_id);
                }
            }
            world.set_id(2, 64, 0, rail_conn_id);
            world.set_id(6, 64, 0, chair_id);
            let png_show = render_camera_png(
                &world,
                &crate::raycast::CameraView::new(
                    [14.5, 68.5, -9.5],
                    [6.0, 64.4, 0.2],
                    42.0,
                    [640, 360],
                    64.0,
                    "day",
                    None,
                ),
            );
            let _ = std::fs::write(&out_path, &png_show);
        }

        // Verify clean mod removal clears baked_model!
        assert!(reg.remove_mod("archcraft").unwrap());
        world.palette.sync_from_mods(&reg);
        assert!(world.palette.vis(cage_id).baked_model.is_none());

        let _ = std::fs::remove_dir_all(&tmp_mods);
    }

    #[test]
    fn test_dynamic_pipe_girder_live_connect_shape_refinement_and_gradient_guard() {
        let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp_mods = std::env::temp_dir().join("ouranix_test_mod_fixes_v2");
        let _ = std::fs::remove_dir_all(&tmp_mods);

        let mut reg = ModRegistry::init_with_auto_mc_jar(assets.clone(), tmp_mods.clone(), false);

        // Synthetic clean-room mod exercising EVERY real-world Create + Yuushya regression:
        // 1. 6-way fluid_pipe whose blockstate only lists core face masks (like Create's PipeModel) + sibling connection/<dir> + core_{x,y,z}
        // 2. metal_girder with (x, z, top, bottom) multipart
        // 3. brass_bars with 4-way multipart
        // 4. Non-cube chair & column + true full-cube red_bricks + unprefixed vanilla texture `"block/red_concrete"`
        // 5. Wall with `up=[false,true], north=[low,none,tall]` (must default up=true -> default_box_count >= 1)
        // 6. Yuushya-style `pos=left/middle/right/none` fence + 72-clause (>64!) multipart block
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zw = ZipWriter::new(&mut cursor);
            let opt = SimpleFileOptions::default();

            zw.start_file("META-INF/mods.toml", opt).unwrap();
            zw.write_all(
                b"[[mods]]\nmodId=\"steamyuu\"\ndisplayName=\"SteamYuu\"\nversion=\"1.0.0\"\n",
            )
            .unwrap();

            zw.start_file("assets/steamyuu/textures/block/copper_pipe.png", opt)
                .unwrap();
            zw.write_all(&make_solid_png(16, 16, [195, 110, 75, 255]))
                .unwrap();
            zw.start_file("assets/steamyuu/textures/block/girder_iron.png", opt)
                .unwrap();
            zw.write_all(&make_solid_png(16, 16, [75, 76, 80, 255]))
                .unwrap();
            zw.start_file("assets/steamyuu/textures/block/brass_rail.png", opt)
                .unwrap();
            zw.write_all(&make_solid_png(16, 16, [225, 185, 95, 255]))
                .unwrap();
            zw.start_file("assets/steamyuu/textures/block/red_bricks.png", opt)
                .unwrap();
            zw.write_all(&make_solid_png(16, 16, [155, 65, 58, 255]))
                .unwrap();

            // 1. Create-style fluid_pipe (blockstate ONLY has core masks, arms live in sibling `connection/<dir>`)
            zw.start_file("assets/steamyuu/blockstates/fluid_pipe.json", opt)
                .unwrap();
            zw.write_all(br#"{
                "multipart": [
                    {"when": {"down": "false", "north": "true", "south": "true", "up": "false"}, "apply": {"model": "steamyuu:block/fluid_pipe/core_x"}},
                    {"when": {"down": "false", "east": "true", "up": "false", "west": "true"}, "apply": {"model": "steamyuu:block/fluid_pipe/core_z"}}
                ]
            }"#).unwrap();
            for axis in ["core_x", "core_y", "core_z"] {
                zw.start_file(
                    format!("assets/steamyuu/models/block/fluid_pipe/{}.json", axis),
                    opt,
                )
                .unwrap();
                zw.write_all(br##"{"textures":{"0":"steamyuu:block/copper_pipe"},"elements":[{"from":[4,4,4],"to":[12,12,12],"faces":{"up":{"texture":"#0"},"down":{"texture":"#0"},"north":{"texture":"#0"},"south":{"texture":"#0"},"east":{"texture":"#0"},"west":{"texture":"#0"}}}]}"##).unwrap();
            }
            for (dir, f, t) in [
                ("north", "[4,4,0]", "[12,12,4]"),
                ("south", "[4,4,12]", "[12,12,16]"),
                ("east", "[12,4,4]", "[16,12,12]"),
                ("west", "[0,4,4]", "[4,12,12]"),
                ("up", "[4,12,4]", "[12,16,12]"),
                ("down", "[4,0,4]", "[12,4,12]"),
            ] {
                zw.start_file(
                    format!(
                        "assets/steamyuu/models/block/fluid_pipe/connection/{}.json",
                        dir
                    ),
                    opt,
                )
                .unwrap();
                zw.write_all(format!(r##"{{"textures":{{"0":"steamyuu:block/copper_pipe"}},"elements":[{{"from":{},"to":{},"faces":{{"up":{{"texture":"#0"}},"down":{{"texture":"#0"}},"north":{{"texture":"#0"}},"south":{{"texture":"#0"}},"east":{{"texture":"#0"}},"west":{{"texture":"#0"}}}}}}]}}"##, f, t).as_bytes()).unwrap();
            }

            // 2. Create-style metal_girder
            zw.start_file("assets/steamyuu/blockstates/metal_girder.json", opt)
                .unwrap();
            zw.write_all(br#"{
                "multipart": [
                    {"when": {"x": "false", "z": "false"}, "apply": {"model": "steamyuu:block/girder_pole"}},
                    {"when": {"x": "true"}, "apply": {"model": "steamyuu:block/girder_x"}},
                    {"when": {"z": "true"}, "apply": {"model": "steamyuu:block/girder_z"}},
                    {"when": {"top": "true", "x": "true", "z": "false"}, "apply": {"model": "steamyuu:block/girder_top"}},
                    {"when": {"bottom": "true", "x": "true", "z": "false"}, "apply": {"model": "steamyuu:block/girder_bot"}}
                ]
            }"#).unwrap();
            zw.start_file("assets/steamyuu/models/block/girder_pole.json", opt)
                .unwrap();
            zw.write_all(br##"{"textures":{"0":"steamyuu:block/girder_iron"},"elements":[{"from":[4,0,4],"to":[12,16,12],"faces":{"up":{"texture":"#0"},"down":{"texture":"#0"},"north":{"texture":"#0"},"south":{"texture":"#0"},"east":{"texture":"#0"},"west":{"texture":"#0"}}}]}"##).unwrap();
            zw.start_file("assets/steamyuu/models/block/girder_x.json", opt)
                .unwrap();
            zw.write_all(br##"{"textures":{"0":"steamyuu:block/girder_iron"},"elements":[{"from":[0,4,6],"to":[16,12,10],"faces":{"up":{"texture":"#0"},"down":{"texture":"#0"},"north":{"texture":"#0"},"south":{"texture":"#0"},"east":{"texture":"#0"},"west":{"texture":"#0"}}}]}"##).unwrap();
            zw.start_file("assets/steamyuu/models/block/girder_z.json", opt)
                .unwrap();
            zw.write_all(br##"{"textures":{"0":"steamyuu:block/girder_iron"},"elements":[{"from":[6,4,0],"to":[10,12,16],"faces":{"up":{"texture":"#0"},"down":{"texture":"#0"},"north":{"texture":"#0"},"south":{"texture":"#0"},"east":{"texture":"#0"},"west":{"texture":"#0"}}}]}"##).unwrap();
            zw.start_file("assets/steamyuu/models/block/girder_top.json", opt)
                .unwrap();
            zw.write_all(br##"{"textures":{"0":"steamyuu:block/girder_iron"},"elements":[{"from":[3,11,3],"to":[13,16,13],"faces":{"up":{"texture":"#0"},"down":{"texture":"#0"},"north":{"texture":"#0"},"south":{"texture":"#0"},"east":{"texture":"#0"},"west":{"texture":"#0"}}}]}"##).unwrap();
            zw.start_file("assets/steamyuu/models/block/girder_bot.json", opt)
                .unwrap();
            zw.write_all(br##"{"textures":{"0":"steamyuu:block/girder_iron"},"elements":[{"from":[3,0,3],"to":[13,5,13],"faces":{"up":{"texture":"#0"},"down":{"texture":"#0"},"north":{"texture":"#0"},"south":{"texture":"#0"},"east":{"texture":"#0"},"west":{"texture":"#0"}}}]}"##).unwrap();

            // 3. Create-style brass_bars
            zw.start_file("assets/steamyuu/blockstates/brass_bars.json", opt)
                .unwrap();
            zw.write_all(br#"{
                "multipart": [
                    {"when": {"east": "false", "north": "false", "south": "false", "west": "false"}, "apply": {"model": "steamyuu:block/brass_post"}},
                    {"when": {"north": "true"}, "apply": {"model": "steamyuu:block/brass_side"}},
                    {"when": {"east": "true"}, "apply": {"model": "steamyuu:block/brass_side", "y": 90}},
                    {"when": {"south": "true"}, "apply": {"model": "steamyuu:block/brass_side", "y": 180}},
                    {"when": {"west": "true"}, "apply": {"model": "steamyuu:block/brass_side", "y": 270}}
                ]
            }"#).unwrap();
            zw.start_file("assets/steamyuu/models/block/brass_post.json", opt)
                .unwrap();
            zw.write_all(br##"{"textures":{"0":"steamyuu:block/brass_rail"},"elements":[{"from":[7,0,7],"to":[9,16,9],"faces":{"north":{"texture":"#0"},"south":{"texture":"#0"},"east":{"texture":"#0"},"west":{"texture":"#0"}}}]}"##).unwrap();
            zw.start_file("assets/steamyuu/models/block/brass_side.json", opt)
                .unwrap();
            zw.write_all(br##"{"textures":{"0":"steamyuu:block/brass_rail"},"elements":[{"from":[7,0,0],"to":[9,16,8],"faces":{"north":{"texture":"#0"},"south":{"texture":"#0"},"east":{"texture":"#0"},"west":{"texture":"#0"},"up":{"texture":"#0"}}}]}"##).unwrap();

            // 4. Non-cube chair, thin column, audio speaker, and true full-cube red_bricks (+ unprefixed vanilla texture!)
            zw.start_file(
                "assets/steamyuu/blockstates/audio_large_red_bricks.json",
                opt,
            )
            .unwrap();
            zw.write_all(
                br#"{"variants":{"facing=north":{"model":"steamyuu:block/small_chair"}}}"#,
            )
            .unwrap();
            zw.start_file("assets/steamyuu/blockstates/chair_red_bricks.json", opt)
                .unwrap();
            zw.write_all(
                br#"{"variants":{"facing=north":{"model":"steamyuu:block/small_chair"}}}"#,
            )
            .unwrap();
            zw.start_file("assets/steamyuu/blockstates/column_red_bricks.json", opt)
                .unwrap();
            zw.write_all(br#"{"variants":{"facing=north":{"model":"steamyuu:block/thin_col"}}}"#)
                .unwrap();
            zw.start_file("assets/steamyuu/blockstates/red_bricks.json", opt)
                .unwrap();
            zw.write_all(br#"{"variants":{"":{"model":"steamyuu:block/red_bricks"}}}"#)
                .unwrap();
            zw.start_file("assets/steamyuu/blockstates/vanilla_ref_brick.json", opt)
                .unwrap();
            zw.write_all(br#"{"variants":{"":{"model":"steamyuu:block/vanilla_ref_brick"}}}"#)
                .unwrap();
            zw.start_file("assets/steamyuu/models/block/small_chair.json", opt)
                .unwrap();
            zw.write_all(br##"{"textures":{"0":"steamyuu:block/red_bricks"},"elements":[{"from":[2,8,2],"to":[14,10,14],"faces":{"up":{"texture":"#0"},"down":{"texture":"#0"},"north":{"texture":"#0"},"south":{"texture":"#0"},"east":{"texture":"#0"},"west":{"texture":"#0"}}}]}"##).unwrap();
            zw.start_file("assets/steamyuu/models/block/thin_col.json", opt)
                .unwrap();
            zw.write_all(br##"{"textures":{"0":"steamyuu:block/red_bricks"},"elements":[{"from":[4,0,4],"to":[12,16,12],"faces":{"up":{"texture":"#0"},"down":{"texture":"#0"},"north":{"texture":"#0"},"south":{"texture":"#0"},"east":{"texture":"#0"},"west":{"texture":"#0"}}}]}"##).unwrap();
            zw.start_file("assets/steamyuu/models/block/red_bricks.json", opt)
                .unwrap();
            zw.write_all(
                br#"{"parent":"block/cube_all","textures":{"all":"steamyuu:block/red_bricks"}}"#,
            )
            .unwrap();
            // Unprefixed vanilla texture `"block/red_concrete"` + unprefixed parent `"block/cube_all"`
            zw.start_file("assets/steamyuu/models/block/vanilla_ref_brick.json", opt)
                .unwrap();
            zw.write_all(br#"{"parent":"block/cube_all","textures":{"all":"block/red_concrete"}}"#)
                .unwrap();

            // 5. Wall with `up` default true
            zw.start_file("assets/steamyuu/blockstates/cut_brick_wall.json", opt)
                .unwrap();
            zw.write_all(
                br#"{
                "multipart": [
                    {"when": {"up": "true"}, "apply": {"model": "steamyuu:block/wall_post"}},
                    {"when": {"north": "low"}, "apply": {"model": "steamyuu:block/wall_side"}},
                    {"when": {"north": "tall"}, "apply": {"model": "steamyuu:block/wall_side"}}
                ]
            }"#,
            )
            .unwrap();
            zw.start_file("assets/steamyuu/models/block/wall_post.json", opt)
                .unwrap();
            zw.write_all(br#"{"parent":"minecraft:block/template_wall_post","textures":{"wall":"steamyuu:block/red_bricks"}}"#).unwrap();
            zw.start_file("assets/steamyuu/models/block/wall_side.json", opt)
                .unwrap();
            zw.write_all(br#"{"parent":"minecraft:block/template_wall_side","textures":{"wall":"steamyuu:block/red_bricks"}}"#).unwrap();

            // 6. Yuushya-style `facing` + `pos=left/middle/right/none` iron fence
            zw.start_file("assets/steamyuu/blockstates/iron_fence.json", opt)
                .unwrap();
            zw.write_all(
                br#"{
                "variants": {
                    "facing=north,pos=left": {"model": "steamyuu:block/brass_side"},
                    "facing=north,pos=middle": {"model": "steamyuu:block/brass_side"},
                    "facing=north,pos=right": {"model": "steamyuu:block/brass_side"},
                    "facing=north,pos=none": {"model": "steamyuu:block/brass_post"}
                }
            }"#,
            )
            .unwrap();

            // 7. 72-clause multipart block (must NOT truncate at 64!)
            let mut mp_parts = Vec::new();
            for i in 0..72 {
                mp_parts.push(format!(
                    r#"{{"when":{{"idx":"{}"}},"apply":{{"model":"steamyuu:block/brass_post"}}}}"#,
                    i
                ));
            }
            zw.start_file("assets/steamyuu/blockstates/huge_multipart.json", opt)
                .unwrap();
            zw.write_all(format!(r#"{{"multipart":[{}]}}"#, mp_parts.join(",")).as_bytes())
                .unwrap();

            zw.finish().unwrap();
        }

        let base_missing = reg.atlas_diagnostics().missing_texture_count;
        let rep = reg
            .import_jar_bytes(&cursor.into_inner(), "steamyuu-1.0.0.jar")
            .unwrap();
        assert_eq!(rep.blocks_added, 11);

        // Unprefixed vanilla texture `"block/red_concrete"` MUST resolve cleanly (0 NEW missing textures added over clean-room base!)
        let diag = reg.atlas_diagnostics();
        assert_eq!(
            diag.missing_texture_count, base_missing,
            "Mod import should add 0 missing textures over base_missing={}: {:?}",
            base_missing, diag
        );
        assert!(
            !diag
                .missing_textures
                .iter()
                .any(|t| t.contains("steamyuu") || t.contains("red_concrete")),
            "Unexpected mod or unprefixed vanilla missing texture: {:?}",
            diag.missing_textures
        );

        // Shape refinement MUST classify chairs/columns/pipes/girders away from full_cube!
        assert_eq!(reg.blocks["steamyuu:fluid_pipe"].shape_hint, "pipe");
        assert_eq!(
            reg.blocks["steamyuu:fluid_pipe"].model_boxes, 3,
            "Isolated fluid_pipe should bake 3 core boxes"
        );
        assert_eq!(reg.blocks["steamyuu:metal_girder"].shape_hint, "beam");
        assert_eq!(
            reg.blocks["steamyuu:chair_red_bricks"].shape_hint,
            "furniture"
        );
        assert_eq!(reg.blocks["steamyuu:column_red_bricks"].shape_hint, "beam");
        assert_eq!(
            reg.blocks["steamyuu:audio_large_red_bricks"].shape_hint,
            "decor"
        );
        assert_eq!(reg.blocks["steamyuu:red_bricks"].shape_hint, "full_cube");
        assert_eq!(
            reg.blocks["steamyuu:vanilla_ref_brick"].shape_hint,
            "full_cube"
        );

        // Wall MUST default `up=true` (model_boxes >= 1 instead of 0!)
        assert!(reg.blocks["steamyuu:cut_brick_wall"].model_boxes >= 1);

        // 72-clause multipart MUST NOT truncate at 64!
        let hm_def = reg.blocks["steamyuu:huge_multipart"]
            .model_def
            .as_ref()
            .unwrap();
        assert!(
            hm_def
                .bake_for_spec(
                    "steamyuu:huge_multipart[idx=71]",
                    &reg.blocks["steamyuu:huge_multipart"].properties,
                    false,
                    false,
                    false
                )
                .is_some()
        );

        // Relevance-ranked search_blocks("red brick", shape="full_cube") MUST return ONLY true full cubes, with `red_bricks` #1!
        let sr = reg.search_blocks(
            Some("steamyuu"),
            Some("red brick"),
            Some("full_cube"),
            None,
            10,
            0,
        );
        let blks = sr["blocks"].as_array().unwrap();
        assert_eq!(
            blks.len(),
            1,
            "Only true full-cube red_bricks should match full_cube: {}",
            sr
        );
        assert_eq!(blks[0]["id"], "steamyuu:red_bricks");

        // Build world and verify LIVE connection + `resolve_world` + CIELAB gradient guard!
        let mut world = World::new(&assets);
        world.palette.sync_from_mods(&reg);

        // Gradient solver MUST NEVER select chair/column/audio/pipe/girder when full_cubes_only=true!
        let grad = crate::color_gradient::solve_color_gradient(
            &world,
            &crate::color_gradient::SolveGradientReq {
                world_id: None,
                stops: vec!["#9B413A".into(), "#7B2F2A".into()],
                steps: 4,
                full_cubes_only: true,
                exclude_gravity: true,
                exclude_emissive: true,
                exclude_transparent: true,
                include_mods: true,
                allow_duplicates: false,
                max_roughness: 0.40,
                face: "side".into(),
            },
        )
        .unwrap();
        for b in &grad.palette {
            assert!(
                !b.contains("chair")
                    && !b.contains("column")
                    && !b.contains("audio")
                    && !b.contains("pipe")
                    && !b.contains("girder"),
                "Gradient solver must never pick non-cube mod prop: {}",
                b
            );
        }

        // Place BARE pipe row, BARE girder row + BARE brass_bars row, and Yuushya iron_fence row
        let pipe_id = world.palette.get_or_insert("steamyuu:fluid_pipe");
        let girder_id = world.palette.get_or_insert("steamyuu:metal_girder");
        let bars_id = world.palette.get_or_insert("steamyuu:brass_bars");
        let fence_id = world
            .palette
            .get_or_insert("steamyuu:iron_fence[facing=north]");
        for x in 0..3 {
            world.set_id(x, 66, 0, pipe_id);
            world.set_id(x, 64, 4, girder_id);
            world.set_id(x, 65, 4, bars_id);
            world.set_id(x, 64, 8, fence_id);
        }

        // Verify LIVE bare neighbor baking BEFORE `resolve_world`!
        let pipe_kind = world
            .palette
            .vis(pipe_id)
            .live_mod_conn
            .expect("pipe live_mod_conn");
        let pipe_mask =
            world
                .palette
                .live_mod_conn_mask(pipe_id, pipe_kind, [0, 0, pipe_id, pipe_id, 0, 0]);
        let pipe_live = world
            .palette
            .bake_live_mod_conn(pipe_id, pipe_kind, pipe_mask)
            .unwrap();
        // Straight X pipe MUST span full x=0.0..1.0 (core + east arm + west arm, 0 gaps!)
        let min_x = pipe_live
            .boxes
            .iter()
            .map(|b| b.bmin[0])
            .fold(f32::INFINITY, f32::min);
        let max_x = pipe_live
            .boxes
            .iter()
            .map(|b| b.bmax[0])
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(
            min_x <= 0.01 && max_x >= 0.99,
            "Connected pipe must span 0..1 with zero gaps, got {}..{}",
            min_x,
            max_x
        );

        let girder_kind = world
            .palette
            .vis(girder_id)
            .live_mod_conn
            .expect("girder live_mod_conn");
        let girder_mask = world.palette.live_mod_conn_mask(
            girder_id,
            girder_kind,
            [bars_id, 0, girder_id, girder_id, 0, 0],
        );
        let girder_live = world
            .palette
            .bake_live_mod_conn(girder_id, girder_kind, girder_mask)
            .unwrap();
        let g_min_x = girder_live
            .boxes
            .iter()
            .map(|b| b.bmin[0])
            .fold(f32::INFINITY, f32::min);
        let g_max_x = girder_live
            .boxes
            .iter()
            .map(|b| b.bmax[0])
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(
            g_min_x <= 0.01 && g_max_x >= 0.99,
            "Connected girder must span 0..1 horizontally, got {}..{}",
            g_min_x,
            g_max_x
        );

        // Verify `resolve_world` resolves pipe, girder, bars, AND Yuushya `pos=left/middle/right` (with invert_lr!)
        let (rrep, _) = crate::resolve::resolve_world(&mut world, None, true, true, true);
        assert!(
            rrep.mod_blocks_connected >= 12,
            "Expected >=12 connected mod blocks, got {:?}",
            rrep
        );
        assert!(
            world
                .palette
                .vis(world.get_id(1, 66, 0))
                .full_spec
                .contains("east=true")
        );
        assert!(
            world
                .palette
                .vis(world.get_id(1, 66, 0))
                .full_spec
                .contains("west=true")
        );
        assert!(
            world
                .palette
                .vis(world.get_id(1, 64, 4))
                .full_spec
                .contains("x=true")
        );
        assert!(
            world
                .palette
                .vis(world.get_id(1, 64, 4))
                .full_spec
                .contains("top=true")
        );
        assert!(
            world
                .palette
                .vis(world.get_id(1, 65, 4))
                .full_spec
                .contains("east=true")
        );
        assert!(
            world
                .palette
                .vis(world.get_id(1, 65, 4))
                .full_spec
                .contains("west=true")
        );
        // For facing=north, x=0 is West (dir_ccw), so open on East (+X = dir_cw) -> Yuushya `pos=left`!
        assert!(
            world
                .palette
                .vis(world.get_id(0, 64, 8))
                .full_spec
                .contains("pos=left"),
            "got {}",
            world.palette.vis(world.get_id(0, 64, 8)).full_spec
        );
        assert!(
            world
                .palette
                .vis(world.get_id(1, 64, 8))
                .full_spec
                .contains("pos=middle"),
            "got {}",
            world.palette.vis(world.get_id(1, 64, 8)).full_spec
        );
        assert!(
            world
                .palette
                .vis(world.get_id(2, 64, 8))
                .full_spec
                .contains("pos=right"),
            "got {}",
            world.palette.vis(world.get_id(2, 64, 8)).full_spec
        );

        // Optional real-JAR repro verification (ONLY runs when user explicitly sets OURANIX_VERIFY_REPRO_MODS_DIR)
        if let Ok(repro_dir) = std::env::var("OURANIX_VERIFY_REPRO_MODS_DIR") {
            let rpath = PathBuf::from(&repro_dir);
            let repro_tmp = std::env::temp_dir().join("ouranix_verify_real_repro");
            let _ = std::fs::remove_dir_all(&repro_tmp);
            let mut rreg =
                ModRegistry::init_with_auto_mc_jar(assets.clone(), repro_tmp.clone(), false);
            for jar in [
                "create-1.20.1-6.0.8.jar",
                "yuushya-1.20.1-forge-2.3.0.jar",
                "yuushya_modelling-1.20.1-2.4.1.jar",
            ] {
                let jp = rpath.join(jar);
                if jp.is_file() {
                    let bytes = std::fs::read(&jp).unwrap();
                    rreg.import_jar_bytes(&bytes, jar).unwrap();
                }
            }
            let rdiag = rreg.atlas_diagnostics();
            eprintln!("[REAL REPRO] diagnostics = {:?}", rdiag);
            let full_cnt = rreg
                .blocks
                .values()
                .filter(|b| b.shape_hint == "full_cube")
                .count();
            eprintln!(
                "[REAL REPRO] total_blocks={}, full_cube_count={}",
                rreg.blocks.len(),
                full_cnt
            );
            assert!(
                full_cnt < 1500,
                "Misclassified full_cube count should drop drastically from 5132, got {}",
                full_cnt
            );
            assert_eq!(rreg.blocks["create:fluid_pipe"].shape_hint, "pipe");
            assert_eq!(rreg.blocks["create:fluid_pipe"].model_boxes, 3);
            assert_eq!(rreg.blocks["create:metal_girder"].shape_hint, "beam");
            assert_eq!(
                rreg.blocks["yuushya:chair_red_concrete"].shape_hint,
                "furniture"
            );
            assert_eq!(rreg.blocks["yuushya:column_red_bricks"].shape_hint, "beam");
            assert!(rreg.blocks["create:cut_limestone_brick_wall"].model_boxes >= 1);

            let top_red =
                rreg.search_blocks(None, Some("red brick"), Some("full_cube"), None, 5, 0);
            eprintln!(
                "[REAL REPRO] top 'red brick' full_cube = {}",
                top_red["blocks"][0]["id"]
            );
            assert_eq!(top_red["blocks"][0]["id"], "yuushya:red_bricks");

            // Render a real verification showcase of:
            // - Left: Create fluid_pipe horizontal + 90° elbow + vertical drop (BARE, no resolve!)
            // - Center: Bridge parapet with Create metal_girder + Create brass_bars + deepslate lantern pillars (BARE!)
            // - Right: Yuushya red_bricks wall + Yuushya black_iron_fence (resolved)
            let mut rw = World::new(&assets);
            rw.palette.sync_from_mods(&rreg);
            let _ = crate::gpu::init_gpu(&assets, true);
            crate::gpu::reload_gpu_atlas(
                &rreg.atlas_rgba,
                rreg.grid_cols,
                rreg.tile_px,
                rreg.atlas_px,
            );

            let floor = rw.palette.get_or_insert("minecraft:polished_deepslate");
            let pillar = rw.palette.get_or_insert("minecraft:deepslate_bricks");
            let lant = rw.palette.get_or_insert("minecraft:lantern");
            let fpipe = rw.palette.get_or_insert("create:fluid_pipe");
            let mgirder = rw.palette.get_or_insert("create:metal_girder");
            let bbars = rw.palette.get_or_insert("create:brass_bars");
            let rbrick = rw.palette.get_or_insert("yuushya:red_bricks");
            let bfence = rw
                .palette
                .get_or_insert("yuushya:black_iron_fence[facing=north]");

            for x in -2..=18 {
                for z in -4..=6 {
                    rw.set_id(x, 63, z, floor);
                }
            }
            // Seamless Create fluid_pipe run (horizontal x=0..6 at y=68 + vertical drop x=6, y=64..68)
            for x in 0..=6 {
                rw.set_id(x, 68, 2, fpipe);
            }
            for y in 64..68 {
                rw.set_id(6, y, 2, fpipe);
            }
            // Bridge parapet with Create metal_girder + Create brass_bars + lantern pillars (BARE placement!)
            rw.set_id(0, 64, -1, pillar);
            rw.set_id(0, 65, -1, pillar);
            rw.set_id(0, 66, -1, lant);
            for x in 1..=6 {
                rw.set_id(x, 64, -1, mgirder);
                rw.set_id(x, 65, -1, bbars);
            }
            rw.set_id(7, 64, -1, pillar);
            rw.set_id(7, 65, -1, pillar);
            rw.set_id(7, 66, -1, lant);

            // Solid Yuushya red_bricks wall + resolved black_iron_fence
            for x in 10..=15 {
                for y in 64..=67 {
                    rw.set_id(x, y, 3, rbrick);
                }
                rw.set_id(x, 64, 0, bfence);
            }
            // Resolve ONLY the Yuushya fence half so pipe & bridge test LIVE bare rendering!
            let _ = crate::resolve::resolve_world(
                &mut rw,
                Some([9, 63, -2, 16, 70, 5]),
                true,
                true,
                true,
            );

            if let Ok(out_png) = std::env::var("OURANIX_VERIFY_REPRO_PNG") {
                let png = render_camera_png(
                    &rw,
                    &crate::raycast::CameraView::new(
                        [7.5, 69.5, -10.5],
                        [7.5, 65.8, 1.0],
                        44.0,
                        [960, 540],
                        64.0,
                        "day",
                        None,
                    ),
                );
                let _ = std::fs::write(&out_png, &png);
            }
            let _ = std::fs::remove_dir_all(&repro_tmp);
        }

        let _ = std::fs::remove_dir_all(&tmp_mods);
    }

    #[test]
    fn test_create_and_copycats_subvoxel_be_render_and_multiformat_roundtrip() {
        let assets = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp = std::env::temp_dir().join(format!("ouranix_copycat_rt_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let mut w = crate::world::World::new(&assets);

        // Configure Create copycat_panel, copycat_step, and Copycats+ multistate copycat_byte via op_set_block_entity
        let (res, _) = crate::ops_geom::op_set_block_entity(
            &mut w,
            &serde_json::json!({
                "entries": [
                    {
                        "x": 0, "y": 64, "z": 0,
                        "block": "create:copycat_panel[facing=up]",
                        "kind": "copycat",
                        "material": "minecraft:gold_block",
                        "consumed_item": "minecraft:gold_block"
                    },
                    {
                        "x": 2, "y": 64, "z": 0,
                        "block": "create:copycat_step[facing=north,half=bottom]",
                        "kind": "copycat",
                        "material": "minecraft:deepslate_bricks"
                    },
                    {
                        "x": 4, "y": 64, "z": 0,
                        "block": "copycats:copycat_byte",
                        "kind": "multistate_copycat",
                        "material_data": {
                            "bottom_north_west": { "material": "minecraft:oak_planks", "consumed_item": "minecraft:oak_planks" },
                            "top_south_east": { "material": "minecraft:emerald_block", "consumed_item": "minecraft:emerald_block" }
                        }
                    }
                ]
            }),
        )
        .expect("set copycat block entities");
        assert_eq!(res["configured"], serde_json::json!(3));

        // 1. Dynamic material baking must remap tile indices to target materials and build 2 sub-voxel octants for copycat_byte
        let gold_tiles = w
            .palette
            .resolve_copycat_material_tiles("minecraft:gold_block")
            .expect("gold tiles");
        let oak_tiles = w
            .palette
            .resolve_copycat_material_tiles("minecraft:oak_planks")
            .expect("oak tiles");
        let em_tiles = w
            .palette
            .resolve_copycat_material_tiles("minecraft:emerald_block")
            .expect("emerald tiles");

        let panel_be = w
            .block_entities
            .get(&(0, 64, 0))
            .unwrap()
            .copycat
            .as_ref()
            .unwrap();
        let panel_baked = w
            .palette
            .bake_copycat_model(w.get_id(0, 64, 0), panel_be)
            .expect("panel baked");
        assert_eq!(panel_baked.boxes.len(), 1);
        assert_eq!(panel_baked.boxes[0].faces[0].tile, gold_tiles.0);

        let byte_be = w
            .block_entities
            .get(&(4, 64, 0))
            .unwrap()
            .copycat
            .as_ref()
            .unwrap();
        let byte_baked = w
            .palette
            .bake_copycat_model(w.get_id(4, 64, 0), byte_be)
            .expect("byte baked");
        assert_eq!(byte_baked.boxes.len(), 2);
        let byte_top_tiles: Vec<u16> = byte_baked.boxes.iter().map(|b| b.faces[0].tile).collect();
        assert!(byte_top_tiles.contains(&oak_tiles.0));
        assert!(byte_top_tiles.contains(&em_tiles.0));

        // 2. Mesher must emit non-empty geometry for Copycat blocks
        let meshes = crate::mesher::mesh_chunks_parallel(&w, &[(0, 0)]);
        assert!(!meshes.is_empty() && !meshes[0].is_empty());

        // 3. Multi-format lossless NBT roundtrip: Sponge .schem v3 + Litematica v7 + Anvil .mca
        let exp_dir = tmp.join("exports");
        let schem = crate::export_mca::export_schem_v3(&w, None, &exp_dir, Some("cc_schem"), None)
            .expect("export schem");
        assert!(schem.block_entities >= 3);

        let lit = crate::export_mca::export_litematic_with_version(
            &w,
            None,
            &exp_dir,
            Some("cc_lit"),
            Some(crate::mc_version::McVersion::V1_21_11),
            Some(7),
        )
        .expect("export litematic");
        assert!(lit.block_entities >= 3);

        let anvil = crate::export_mca::export_world_mc12111(
            &w,
            &exp_dir,
            &assets,
            Some("cc_anvil"),
            Some(crate::mc_version::McVersion::V1_20_1),
        )
        .expect("export anvil");

        let opts = crate::import_world::ImportOptions {
            offset: [0, 0, 0],
            crop: None,
            clear_first: true,
            rotate_y: 0,
            mirror_x: false,
            mirror_z: false,
            skip_air: true,
            region: None,
        };
        for (label, path) in [
            ("schem", std::path::PathBuf::from(&schem.path)),
            ("litematic", std::path::PathBuf::from(&lit.path)),
            ("anvil", std::path::PathBuf::from(&anvil.world_dir)),
        ] {
            let mut dst = crate::world::World::new(&assets);
            crate::import_world::import_world_or_schem(&mut dst, &path, &opts)
                .unwrap_or_else(|e| panic!("import {label} failed: {e}"));
            let copycats_found: Vec<&crate::world::CopycatData> = dst
                .block_entities
                .values()
                .filter_map(|be| be.copycat.as_ref())
                .collect();
            assert_eq!(
                copycats_found.len(),
                3,
                "{label}: expected 3 Copycat BlockEntities after roundtrip, got {:?}",
                copycats_found
            );
            assert!(
                copycats_found
                    .iter()
                    .any(|c| c.material.as_deref() == Some("minecraft:gold_block")),
                "{label}: missing gold_block copycat_panel material"
            );
            assert!(
                copycats_found.iter().any(|c| c
                    .material_data
                    .get("bottom_north_west")
                    .map(|m| m.material.as_str())
                    == Some("minecraft:oak_planks")
                    && c.material_data
                        .get("top_south_east")
                        .map(|m| m.material.as_str())
                        == Some("minecraft:emerald_block")),
                "{label}: missing multistate copycat_byte octants"
            );
        }

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_resolve_raw_model_parent_cycle_guard_terminates_cleanly() {
        let mut files = HashMap::new();
        files.insert(
            "testmod:block/cycle_a".to_string(),
            serde_json::json!({
                "parent": "testmod:block/cycle_b",
                "textures": { "all": "testmod:block/stone_a" }
            }),
        );
        files.insert(
            "testmod:block/cycle_b".to_string(),
            serde_json::json!({
                "parent": "testmod:block/cycle_a",
                "textures": { "side": "#all" },
                "elements": [
                    {
                        "from": [0, 0, 0],
                        "to": [16, 16, 16],
                        "faces": {
                            "up": { "texture": "#side" }
                        }
                    }
                ]
            }),
        );
        // Must terminate cleanly without infinite recursion or stack overflow
        let resolved = resolve_raw_model("testmod", "block/cycle_a", &files);
        assert!(resolved.is_some());
        let rm = resolved.unwrap();
        assert_eq!(rm.elements.len(), 1);
    }

    #[test]
    fn test_resolve_raw_model_rejects_opaque_custom_loader_without_elements() {
        let mut files = HashMap::new();
        files.insert(
            "testmod:block/custom_bin".to_string(),
            serde_json::json!({
                "loader": "some_mod:bbmodel_loader"
            }),
        );
        assert!(resolve_raw_model("testmod", "block/custom_bin", &files).is_none());
    }

    #[test]
    fn test_map_face_uv_all_four_rotations_and_face_normals() {
        let uv = [0.0f32, 0.0, 1.0, 1.0];
        let p0 = map_face_uv(uv, 0, 0.0, 0.0);
        let p1 = map_face_uv(uv, 1, 0.0, 0.0);
        let p2 = map_face_uv(uv, 2, 0.0, 0.0);
        let p3 = map_face_uv(uv, 3, 0.0, 0.0);
        // Distinct corners across 0/90/180/270 rotations
        assert_ne!(p0, p1);
        assert_ne!(p1, p2);
        assert_ne!(p2, p3);
        assert_eq!(face_name_to_idx("up"), Some(FACE_UP));
        assert_eq!(face_name_to_idx("down"), Some(FACE_DOWN));
        assert_eq!(face_name_to_idx("invalid"), None);
        assert_eq!(face_normal(FACE_UP), [0.0, 1.0, 0.0]);
        assert_eq!(face_normal(FACE_DOWN), [0.0, -1.0, 0.0]);
    }

    #[test]
    fn test_parse_and_eval_multipart_when_and_or_pipe_conditions() {
        let bs = serde_json::json!({
            "multipart": [
                { "apply": { "model": "testmod:block/post" } },
                { "when": { "north": "low|tall" }, "apply": { "model": "testmod:block/arm", "y": 0, "uvlock": true } },
                { "when": { "OR": [ { "east": "true" }, { "west": "true" } ] }, "apply": { "model": "testmod:block/bar", "y": 90 } },
                { "when": { "AND": [ { "waterlogged": "true" }, { "up": "true" } ] }, "apply": { "model": "testmod:block/cap" } }
            ]
        });
        let plan = parse_blockstate_plan(&bs, "testmod").expect("multipart plan");
        let BlockstateRule::Multipart(clauses) = &plan.rule else {
            panic!("expected multipart rule");
        };
        assert_eq!(clauses.len(), 4);

        let mut declared = BTreeMap::new();
        declared.insert(
            "north".to_string(),
            vec!["none".into(), "low".into(), "tall".into()],
        );
        declared.insert("east".to_string(), vec!["false".into(), "true".into()]);
        declared.insert("west".to_string(), vec!["false".into(), "true".into()]);
        declared.insert("up".to_string(), vec!["false".into(), "true".into()]);
        declared.insert(
            "waterlogged".to_string(),
            vec!["false".into(), "true".into()],
        );

        let props1 =
            parse_spec_props("testmod:fence[north=tall,west=true,waterlogged=true,up=true]");
        assert!(eval_when(&clauses[0].0, &props1, &declared));
        assert!(eval_when(&clauses[1].0, &props1, &declared));
        assert!(eval_when(&clauses[2].0, &props1, &declared));
        assert!(eval_when(&clauses[3].0, &props1, &declared));

        let props2 =
            parse_spec_props("testmod:fence[north=none,east=false,west=false,waterlogged=false]");
        assert!(eval_when(&clauses[0].0, &props2, &declared));
        assert!(!eval_when(&clauses[1].0, &props2, &declared));
        assert!(!eval_when(&clauses[2].0, &props2, &declared));
        assert!(!eval_when(&clauses[3].0, &props2, &declared));
    }

    #[test]
    fn test_parse_blockstate_plan_weighted_variants_and_negative_rotation_norm() {
        let bs = serde_json::json!({
            "variants": {
                "facing=north": [
                    { "model": "testmod:block/lantern", "y": -90, "x": 180, "uvlock": true },
                    { "model": "testmod:block/lantern_alt", "y": 90 }
                ],
                "facing=south": { "model": "testmod:block/lantern", "y": 180 }
            }
        });
        let plan = parse_blockstate_plan(&bs, "testmod").expect("variants plan");
        let BlockstateRule::Variants(rules) = &plan.rule else {
            panic!("expected variants rule");
        };
        assert_eq!(rules.len(), 2);
        let north = rules
            .iter()
            .find(|(pairs, _)| pairs.iter().any(|(k, v)| k == "facing" && v == "north"))
            .unwrap();
        assert_eq!(north.1.rot_y, 270, "-90 deg must normalize to 270");
        assert_eq!(north.1.rot_x, 180);
        assert!(north.1.uvlock);
    }

    #[test]
    fn test_parse_spec_props_handles_malformed_and_mixed_case() {
        let empty = parse_spec_props("minecraft:stone");
        assert!(empty.is_empty());
        let p =
            parse_spec_props("MyMod:Carved_Pillar[Facing=EAST, Half = TOP , broken, =val, key=]");
        assert_eq!(p.get("facing").map(String::as_str), Some("east"));
        assert_eq!(p.get("half").map(String::as_str), Some("top"));
        assert_eq!(p.len(), 2);
    }

    #[test]
    fn test_bake_for_spec_uvlock_and_element_rotation_bounds() {
        let mut faces: [Option<CompiledFace>; 6] = [None; 6];
        faces.fill(Some(CompiledFace {
            tile: 42,
            uv: [0.0, 0.0, 1.0, 1.0],
            uv_rot: 0,
            tint: false,
            cullface: 255,
        }));
        let el = CompiledElement {
            from: [0.25, 0.0, 0.25],
            to: [0.75, 0.5, 0.75],
            rot: None,
            faces,
        };
        let cm = CompiledModel {
            elements: vec![el],
            is_uniform_full_cube: false,
        };
        let def = ModBlockModelDef {
            models: vec![cm],
            rule: BlockstateRule::Variants(vec![(
                vec![("facing".to_string(), "east".to_string())],
                ModelRefTransform {
                    model_idx: 0,
                    rot_x: 0,
                    rot_y: 90,
                    uvlock: true,
                },
            )]),
            default_box_count: 1,
        };
        let declared = BTreeMap::new();
        let baked = def
            .bake_for_spec("testmod:cap[facing=east]", &declared, false, false, false)
            .expect("must bake non-cube model");
        assert_eq!(baked.boxes.len(), 1);
        assert!(baked.boxes[0].has_rot);
        // uvlock on rot_y=90 counter-rotates UP and DOWN faces differently
        assert_eq!(baked.boxes[0].faces[FACE_UP].uv_rot, 3);
        assert_eq!(baked.boxes[0].faces[FACE_DOWN].uv_rot, 1);
    }

    #[test]
    fn test_check_uniform_full_cube_and_default_uv_ranges() {
        let mut faces: [Option<CompiledFace>; 6] = [None; 6];
        for (f, slot) in faces.iter_mut().enumerate() {
            let uv = default_face_uv(f, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
            for c in uv {
                assert!(
                    (0.0..=1.0).contains(&c),
                    "default_face_uv out of [0,1]: {:?}",
                    uv
                );
            }
            *slot = Some(CompiledFace {
                tile: 7,
                uv,
                uv_rot: 0,
                tint: false,
                cullface: f as u8,
            });
        }
        let full = CompiledElement {
            from: [0.0, 0.0, 0.0],
            to: [1.0, 1.0, 1.0],
            rot: None,
            faces,
        };
        assert!(check_uniform_full_cube(&[full]));
        let half = CompiledElement {
            from: [0.0, 0.0, 0.0],
            to: [1.0, 0.5, 1.0],
            rot: None,
            faces,
        };
        assert!(!check_uniform_full_cube(&[half]));
    }
}
