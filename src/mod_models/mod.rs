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

pub(super) fn normalize_res_loc(raw: &str, default_ns: &str) -> (String, String) {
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
    let x0 = from[0].min(to[0]);
    let y0 = from[1].min(to[1]);
    let z0 = from[2].min(to[2]);
    let x1 = from[0].max(to[0]);
    let y1 = from[1].max(to[1]);
    let z1 = from[2].max(to[2]);
    match face_idx {
        FACE_UP => [x0, z0, x1, z1],
        FACE_DOWN => [x0, 1.0 - z1, x1, 1.0 - z0],
        FACE_EAST => [1.0 - z1, 1.0 - y1, 1.0 - z0, 1.0 - y0],
        FACE_WEST => [z0, 1.0 - y1, z1, 1.0 - y0],
        FACE_SOUTH => [x0, 1.0 - y1, x1, 1.0 - y0],
        _ => [1.0 - x1, 1.0 - y1, 1.0 - x0, 1.0 - y0], // FACE_NORTH
    }
}

/// True when an element has an odd number of inverted axes (`bmin[a] > bmax[a]`),
/// which Minecraft / Blockbench models use for inward-facing hollow interiors (e.g. lampshades, recessed CRT bezels).
#[inline]
pub fn is_box_inverted(bmin: [f32; 3], bmax: [f32; 3]) -> bool {
    let fx = bmin[0] > bmax[0];
    let fy = bmin[1] > bmax[1];
    let fz = bmin[2] > bmax[2];
    fx ^ fy ^ fz
}

/// Exact geometric unit normal of `box_face_corners(face_idx, bmin, bmax)`, accounting for inverted `bmin[a] > bmax[a]` axes.
#[inline]
pub fn box_face_normal(face_idx: usize, bmin: [f32; 3], bmax: [f32; 3]) -> [f32; 3] {
    let sx = if bmax[0] < bmin[0] { -1.0 } else { 1.0 };
    let sy = if bmax[1] < bmin[1] { -1.0 } else { 1.0 };
    let sz = if bmax[2] < bmin[2] { -1.0 } else { 1.0 };
    let flip = match face_idx {
        FACE_UP | FACE_DOWN => sx * sz,
        FACE_EAST | FACE_WEST => sy * sz,
        _ => sx * sy,
    };
    let n = face_normal(face_idx);
    [n[0] * flip, n[1] * flip, n[2] * flip]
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

pub(super) fn parse_model_ref(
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

pub(super) fn parse_when_expr(val: &Value) -> WhenExpr {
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

mod bake;
mod resolve;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_copycat;

pub use bake::{mat3_transpose_vec, mat3_vec, parse_spec_props};
pub use resolve::{check_uniform_full_cube, resolve_raw_model};
