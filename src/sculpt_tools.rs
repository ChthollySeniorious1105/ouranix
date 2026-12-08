use crate::import_world::transform_block_spec;
use crate::world::World;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WeightedBrushBlock {
    pub block: String,
    #[serde(default = "default_w")]
    pub weight: f32,
}
fn default_w() -> f32 {
    1.0
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct BrushMask {
    /// Only affect blocks adjacent to at least one air or water block
    #[serde(default)]
    pub only_exposed: bool,
    /// Surface face filter: "" / "any" | "top_only" | "bottom_only" | "sides_only"
    #[serde(default)]
    pub surface_filter: String,
    /// Optional whitelist of block names or wildcards (e.g. ["stone*", "*_bricks"])
    #[serde(default)]
    pub include_blocks: Vec<String>,
    /// Optional blacklist of block names or wildcards (e.g. ["*_stairs", "glass"])
    #[serde(default)]
    pub exclude_blocks: Vec<String>,
    /// Optional elevation band `[min_y, max_y]`
    #[serde(default)]
    pub min_y: Option<i32>,
    #[serde(default)]
    pub max_y: Option<i32>,
    /// Optional local 3x3x3 surface slope angle in degrees (0°=flat top, 90°=vertical wall/cliff, 180°=ceiling)
    #[serde(default)]
    pub min_slope_deg: Option<f32>,
    #[serde(default)]
    pub max_slope_deg: Option<f32>,
}

fn mask_pat_match(pat: &str, base: &str, full: &str) -> bool {
    let p = pat.trim().to_lowercase();
    let p = p.strip_prefix("minecraft:").unwrap_or(&p);
    if p.is_empty() || p == "*" {
        return true;
    }
    let b = base.to_lowercase();
    let f = full.to_lowercase();
    let f_no_ns = f.strip_prefix("minecraft:").unwrap_or(&f);
    if let Some(rest) = p.strip_prefix('*') {
        if let Some(mid) = rest.strip_suffix('*') {
            return b.contains(mid) || f_no_ns.contains(mid);
        }
        return b.ends_with(rest) || f_no_ns.ends_with(rest);
    }
    if let Some(pref) = p.strip_suffix('*') {
        return b.starts_with(pref) || f_no_ns.starts_with(pref);
    }
    b == p || f == p || f_no_ns == p
}

#[inline]
fn is_air_or_water_id(w: &World, x: i32, y: i32, z: i32) -> bool {
    let id = w.get_id(x, y, z);
    id == 0 || w.palette.vis(id).is_water
}

/// Estimate local outward surface normal via 3x3x3 occupancy gradient (`0°`=flat top, `90°`=vertical, `180°`=ceiling).
pub(crate) fn estimate_surface_normal(w: &World, x: i32, y: i32, z: i32) -> [f32; 3] {
    let mut gx = 0.0f32;
    let mut gy = 0.0f32;
    let mut gz = 0.0f32;
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                if dx == 0 && dy == 0 && dz == 0 {
                    continue;
                }
                let nid = w.get_id(x + dx, y + dy, z + dz);
                if nid != 0 && !w.palette.vis(nid).is_water {
                    let wt = 1.0 / ((dx * dx + dy * dy + dz * dz) as f32).sqrt();
                    gx -= dx as f32 * wt;
                    gy -= dy as f32 * wt;
                    gz -= dz as f32 * wt;
                }
            }
        }
    }
    let len = (gx * gx + gy * gy + gz * gz).sqrt();
    if len < 1e-4 {
        [0.0, 1.0, 0.0]
    } else {
        [gx / len, gy / len, gz / len]
    }
}

impl BrushMask {
    pub fn is_active(&self) -> bool {
        self.only_exposed
            || (!self.surface_filter.trim().is_empty()
                && !self.surface_filter.trim().eq_ignore_ascii_case("any"))
            || !self.include_blocks.is_empty()
            || !self.exclude_blocks.is_empty()
            || self.min_y.is_some()
            || self.max_y.is_some()
            || self.min_slope_deg.is_some()
            || self.max_slope_deg.is_some()
    }

    /// Evaluate all active mask conditions at voxel `(x, y, z)` with current palette ID `cur_id`.
    pub fn matches(&self, w: &World, x: i32, y: i32, z: i32, cur_id: u16) -> bool {
        if let Some(lo) = self.min_y
            && y < lo
        {
            return false;
        }
        if let Some(hi) = self.max_y
            && y > hi
        {
            return false;
        }
        if !self.include_blocks.is_empty() {
            if cur_id == 0 {
                if !self
                    .include_blocks
                    .iter()
                    .any(|p| p.trim().eq_ignore_ascii_case("air") || p.trim() == "*")
                {
                    return false;
                }
            } else {
                let vis = w.palette.vis(cur_id);
                if !self
                    .include_blocks
                    .iter()
                    .any(|p| mask_pat_match(p, &vis.base_name, &vis.full_spec))
                {
                    return false;
                }
            }
        }
        if !self.exclude_blocks.is_empty() && cur_id != 0 {
            let vis = w.palette.vis(cur_id);
            if self
                .exclude_blocks
                .iter()
                .any(|p| mask_pat_match(p, &vis.base_name, &vis.full_spec))
            {
                return false;
            }
        }
        if self.only_exposed && cur_id != 0 {
            let exp = is_air_or_water_id(w, x + 1, y, z)
                || is_air_or_water_id(w, x - 1, y, z)
                || is_air_or_water_id(w, x, y + 1, z)
                || is_air_or_water_id(w, x, y - 1, z)
                || is_air_or_water_id(w, x, y, z + 1)
                || is_air_or_water_id(w, x, y, z - 1);
            if !exp {
                return false;
            }
        }
        let sf = self.surface_filter.trim().to_lowercase();
        if !sf.is_empty() && sf != "any" && cur_id != 0 {
            match sf.as_str() {
                "top_only" => {
                    if !is_air_or_water_id(w, x, y + 1, z) {
                        return false;
                    }
                }
                "bottom_only" => {
                    if !is_air_or_water_id(w, x, y - 1, z) {
                        return false;
                    }
                }
                "sides_only" => {
                    let side_exp = is_air_or_water_id(w, x + 1, y, z)
                        || is_air_or_water_id(w, x - 1, y, z)
                        || is_air_or_water_id(w, x, y, z + 1)
                        || is_air_or_water_id(w, x, y, z - 1);
                    if !side_exp || is_air_or_water_id(w, x, y + 1, z) {
                        return false;
                    }
                }
                _ => {}
            }
        }
        if (self.min_slope_deg.is_some() || self.max_slope_deg.is_some()) && cur_id != 0 {
            let n = estimate_surface_normal(w, x, y, z);
            let slope_deg = n[1].clamp(-1.0, 1.0).acos().to_degrees();
            if let Some(lo) = self.min_slope_deg
                && slope_deg < lo
            {
                return false;
            }
            if let Some(hi) = self.max_slope_deg
                && slope_deg > hi
            {
                return false;
            }
        }
        true
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct BrushApplyReq {
    #[serde(default)]
    pub world_id: Option<String>,
    /// "place" | "break" | "sphere" | "cube" | "replace_connected" | "paint" | "overgrowth" | "smooth" | "melt"
    pub tool: String,
    pub pos: [i32; 3],
    #[serde(default = "default_brush_block")]
    pub block: String,
    #[serde(default = "default_brush_radius")]
    pub radius: i32,
    /// "all" | "air_only" | "solid_only"
    #[serde(default = "default_brush_mode")]
    pub mode: String,
    #[serde(default = "default_brush_max")]
    pub max_blocks: usize,
    /// Symmetry axis mode: "none" | "x" | "z" | "xz" | "radial4" | "radial8"
    #[serde(default = "default_sym")]
    pub symmetry: String,
    /// Optional symmetry pivot `[cx, cz]` (defaults to `[0, 0]`)
    #[serde(default)]
    pub sym_origin: Option<[i32; 2]>,
    /// Multi-material weathering or CIELAB gradient palette for `tool == "paint"`
    #[serde(default)]
    pub palette: Vec<WeightedBrushBlock>,
    /// 3D noise patch scale for `tool == "paint"` (0.15..1.5, default 0.35)
    #[serde(default = "default_noise_scale")]
    pub noise_scale: f32,
    /// Organic style for `tool == "overgrowth"`: "moss_flora" | "snow" | "vines"
    #[serde(default = "default_overgrowth")]
    pub overgrowth_style: String,
    /// Optional Axiom-grade multi-condition brush mask (exposed, surface orientation, include/exclude blocks, Y range, slope)
    #[serde(default)]
    pub mask: Option<BrushMask>,
    /// Iteration count for `tool == "smooth"` / `"melt"` (`1..=4`, default `1`)
    #[serde(default = "default_smooth_iter")]
    pub smooth_iterations: usize,
    /// Protect crisp 90° architectural walls/corners during 3D `smooth` brush (default `true`)
    #[serde(default = "default_true_flag")]
    pub preserve_sharp_edges: bool,
    /// Painting mode for `tool == "paint"`: "" / "noise" | "vertical" | "directional_light" | "baked_ao"
    #[serde(default)]
    pub gradient_mode: String,
}

fn default_brush_block() -> String {
    "stone_bricks".to_string()
}
fn default_brush_radius() -> i32 {
    2
}
fn default_brush_mode() -> String {
    "all".to_string()
}
fn default_brush_max() -> usize {
    4096
}
fn default_sym() -> String {
    "none".to_string()
}
fn default_noise_scale() -> f32 {
    0.35
}
fn default_overgrowth() -> String {
    "moss_flora".to_string()
}
fn default_smooth_iter() -> usize {
    1
}
fn default_true_flag() -> bool {
    true
}

pub(crate) fn mark_dirty_with_neighbors(dirty: &mut HashSet<(i32, i32)>, x: i32, z: i32) {
    let cx = x.div_euclid(16);
    let cz = z.div_euclid(16);
    dirty.insert((cx, cz));
    let lx = x.rem_euclid(16);
    let lz = z.rem_euclid(16);
    if lx == 0 {
        dirty.insert((cx - 1, cz));
    }
    if lx == 15 {
        dirty.insert((cx + 1, cz));
    }
    if lz == 0 {
        dirty.insert((cx, cz - 1));
    }
    if lz == 15 {
        dirty.insert((cx, cz + 1));
    }
}

/// Expand `(x, y, z)` into symmetric copies `(sx, sy, sz, turns_cw, mirror_x, mirror_z)` around `(ox, oz)`.
fn expand_symmetry(
    x: i32,
    y: i32,
    z: i32,
    sym: &str,
    origin: [i32; 2],
) -> Vec<(i32, i32, i32, i32, bool, bool)> {
    let [ox, oz] = origin;
    let dx = x - ox;
    let dz = z - oz;
    let raw: Vec<(i32, i32, i32, i32, bool, bool)> = match sym {
        "x" => vec![(x, y, z, 0, false, false), (ox - dx, y, z, 0, true, false)],
        "z" => vec![(x, y, z, 0, false, false), (x, y, oz - dz, 0, false, true)],
        "xz" => vec![
            (x, y, z, 0, false, false),
            (ox - dx, y, z, 0, true, false),
            (x, y, oz - dz, 0, false, true),
            (ox - dx, y, oz - dz, 0, true, true),
        ],
        "radial4" => vec![
            (ox + dx, y, oz + dz, 0, false, false),
            (ox - dz, y, oz + dx, 1, false, false),
            (ox - dx, y, oz - dz, 2, false, false),
            (ox + dz, y, oz - dx, 3, false, false),
        ],
        "radial8" => vec![
            (ox + dx, y, oz + dz, 0, false, false),
            (ox - dz, y, oz + dx, 1, false, false),
            (ox - dx, y, oz - dz, 2, false, false),
            (ox + dz, y, oz - dx, 3, false, false),
            (ox - dx, y, oz + dz, 0, true, false),
            (ox - dz, y, oz - dx, 1, true, false),
            (ox + dx, y, oz - dz, 2, true, false),
            (ox + dz, y, oz + dx, 3, true, false),
        ],
        _ => vec![(x, y, z, 0, false, false)],
    };
    let mut seen: HashSet<(i32, i32, i32)> = HashSet::with_capacity(raw.len());
    let mut out = Vec::with_capacity(raw.len());
    for item in raw {
        if seen.insert((item.0, item.1, item.2)) {
            out.push(item);
        }
    }
    out
}

/// Smooth 3D deterministic value noise in `0.0..1.0` for organic weathering patches!
#[inline]
fn hash3(x: i32, y: i32, z: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374761393)
        ^ (y as u32).wrapping_mul(668265263)
        ^ (z as u32).wrapping_mul(2147483647);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    ((h ^ (h >> 16)) & 0xFFFF) as f32 / 65536.0
}

fn value_noise_3d(x: f32, y: f32, z: f32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let iz = z.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let fz = z - iz as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let uz = fz * fz * (3.0 - 2.0 * fz);
    let mut acc = 0.0f32;
    for dz in 0..2 {
        let wz = if dz == 0 { 1.0 - uz } else { uz };
        for dy in 0..2 {
            let wy = if dy == 0 { 1.0 - uy } else { uy };
            for dx in 0..2 {
                let wx = if dx == 0 { 1.0 - ux } else { ux };
                acc += hash3(ix + dx, iy + dy, iz + dz) * wx * wy * wz;
            }
        }
    }
    acc.clamp(0.0, 0.9999)
}

/// Preserve compatible directional/stair/slab/wall/log/door/trapdoor states when replacing one block with another!
pub(crate) fn place_preserving_state(w: &mut World, cur_id: u16, target_id: u16) -> u16 {
    if target_id == 0 || cur_id == 0 {
        return target_id;
    }
    let cur_spec = w.palette.vis(cur_id).full_spec.clone();
    let t_spec = w.palette.vis(target_id).full_spec.clone();
    if let (Some(lb), None) = (cur_spec.find('['), t_spec.find('[')) {
        let cur_base = w.palette.vis(cur_id).base_name.clone();
        let t_base = w.palette.vis(target_id).base_name.clone();
        let same_fam = (cur_base.ends_with("_stairs") && t_base.ends_with("_stairs"))
            || (cur_base.ends_with("_slab") && t_base.ends_with("_slab"))
            || (cur_base.ends_with("_wall") && t_base.ends_with("_wall"))
            || (cur_base.ends_with("_fence") && t_base.ends_with("_fence"))
            || (cur_base.ends_with("_log") && t_base.ends_with("_log"))
            || (cur_base.ends_with("_door") && t_base.ends_with("_door"))
            || (cur_base.ends_with("_trapdoor") && t_base.ends_with("_trapdoor"));
        if same_fam {
            let merged = format!("{}{}", t_spec, &cur_spec[lb..]);
            return w.palette.get_or_insert(&merged);
        }
    }
    target_id
}

pub type BrushApplyOutput = (usize, HashSet<(i32, i32)>, String);

/// Apply an Axiom-Lite 3D Voxel Brush stroke atomically inside a `TxRecord` transaction.
pub fn apply_voxel_brush_ex(
    w: &mut World,
    req: &BrushApplyReq,
) -> Result<BrushApplyOutput, String> {
    let tool_l = req.tool.trim().to_lowercase();
    let mode_l = req.mode.trim().to_lowercase();
    let sym_l = req.symmetry.trim().to_lowercase();
    let sym_origin = req.sym_origin.unwrap_or([0, 0]);
    let r = req.radius.clamp(1, 10);
    let lim = req.max_blocks.clamp(1, 16000);
    let [px, py, pz] = req.pos;

    let is_erase = tool_l == "break"
        || req.block.trim().eq_ignore_ascii_case("air")
        || req.block.trim().eq_ignore_ascii_case("minecraft:air");
    let base_target_id: u16 = if is_erase {
        0
    } else {
        w.palette.get_or_insert(&req.block)
    };
    let base_spec = if base_target_id == 0 {
        "minecraft:air".to_string()
    } else {
        w.palette.vis(base_target_id).full_spec.clone()
    };

    let tx_label = format!(
        "笔刷:{}{}",
        match tool_l.as_str() {
            "place" => "单块放置",
            "break" => "拆除",
            "sphere" => "球形雕刻",
            "cube" => "立方雕刻",
            "replace_connected" => "连通换材",
            "paint" => "混色做旧",
            "overgrowth" => "自然植被",
            "smooth" => "3D平滑",
            "melt" => "3D融化雕刻",
            _ => "雕刻",
        },
        if sym_l != "none" && !sym_l.is_empty() {
            format!("({})", sym_l)
        } else {
            String::new()
        }
    );

    let mask_ref = req.mask.as_ref().filter(|m| m.is_active());
    let mut dirty: HashSet<(i32, i32)> = HashSet::new();
    let mut changed = 0usize;

    match tool_l.as_str() {
        "place" | "break" => {
            if py < w.min_y_limit || py > w.max_y_limit {
                return Err(format!(
                    "坐标 Y={} 超出世界高度范围 ({}..={})",
                    py, w.min_y_limit, w.max_y_limit
                ));
            }
            let syms = expand_symmetry(px, py, pz, &sym_l, sym_origin);
            let mut ops_list: Vec<(i32, i32, i32, u16)> = Vec::new();
            for (sx, sy, sz, turns, mx, mz) in syms {
                let cur = w.get_id(sx, sy, sz);
                let allow = match mode_l.as_str() {
                    "air_only" => cur == 0,
                    "solid_only" => cur != 0,
                    _ => true,
                };
                if !allow {
                    continue;
                }
                if let Some(m) = mask_ref
                    && !m.matches(w, sx, sy, sz, cur)
                {
                    continue;
                }
                let tid = if base_target_id == 0 {
                    0
                } else if turns != 0 || mx || mz {
                    let tr = transform_block_spec(&base_spec, turns, mx, mz);
                    w.palette.get_or_insert(&tr)
                } else {
                    base_target_id
                };
                if cur != tid {
                    ops_list.push((sx, sy, sz, tid));
                }
            }
            if !ops_list.is_empty() {
                w.begin_tx(&tx_label, false);
                for (sx, sy, sz, tid) in ops_list {
                    w.set_id(sx, sy, sz, tid);
                    mark_dirty_with_neighbors(&mut dirty, sx, sz);
                    changed += 1;
                }
                w.commit_tx();
            }
        }
        "sphere" | "cube" => {
            let is_sphere = tool_l == "sphere";
            let r2 = (r as f32 + 0.35) * (r as f32 + 0.35);
            let mut writes: HashMap<(i32, i32, i32), u16> = HashMap::new();
            for dy in -r..=r {
                let wy = py + dy;
                if wy < w.min_y_limit || wy > w.max_y_limit {
                    continue;
                }
                for dz in -r..=r {
                    for dx in -r..=r {
                        if is_sphere && ((dx * dx + dy * dy + dz * dz) as f32) > r2 {
                            continue;
                        }
                        for (sx, sy, sz, turns, mx, mz) in
                            expand_symmetry(px + dx, wy, pz + dz, &sym_l, sym_origin)
                        {
                            let cur = w.get_id(sx, sy, sz);
                            let allow = match mode_l.as_str() {
                                "air_only" => cur == 0,
                                "solid_only" => cur != 0,
                                _ => true,
                            };
                            if !allow {
                                continue;
                            }
                            if let Some(m) = mask_ref
                                && !m.matches(w, sx, sy, sz, cur)
                            {
                                continue;
                            }
                            let tid = if base_target_id == 0 {
                                0
                            } else if turns != 0 || mx || mz {
                                let tr = transform_block_spec(&base_spec, turns, mx, mz);
                                w.palette.get_or_insert(&tr)
                            } else {
                                base_target_id
                            };
                            if cur != tid {
                                writes.insert((sx, sy, sz), tid);
                            }
                        }
                    }
                }
            }
            if !writes.is_empty() {
                w.begin_tx(&tx_label, false);
                for ((wx, wy, wz), tid) in writes {
                    w.set_id(wx, wy, wz, tid);
                    mark_dirty_with_neighbors(&mut dirty, wx, wz);
                    changed += 1;
                }
                w.commit_tx();
            }
        }
        "paint" => {
            // Multi-Material Noise Weathering OR Painterly CIELAB Gradient Brush (vertical / directional_light / baked_ao)!
            let mut pal_ids: Vec<(u16, f32)> = Vec::new();
            if req.palette.is_empty() {
                for (b, wt) in [
                    ("stone_bricks", 0.45),
                    ("mossy_stone_bricks", 0.25),
                    ("cracked_stone_bricks", 0.20),
                    ("cobblestone", 0.10),
                ] {
                    pal_ids.push((w.palette.get_or_insert(b), wt));
                }
            } else {
                for entry in &req.palette {
                    let wt = entry.weight.max(0.01);
                    let id = w.palette.get_or_insert(&entry.block);
                    if id != 0 {
                        pal_ids.push((id, wt));
                    }
                }
            }
            if pal_ids.is_empty() {
                return Err("混色做旧笔刷材质表为空！".to_string());
            }
            let total_w: f32 = pal_ids.iter().map(|x| x.1).sum::<f32>().max(1e-4);
            let ns = req.noise_scale.clamp(0.12, 1.8);
            let gmode = req.gradient_mode.trim().to_lowercase();
            let r2 = (r as f32 + 0.4) * (r as f32 + 0.4);
            let y_span = (r * 2).max(1) as f32;
            let mut targets: Vec<(i32, i32, i32, u16)> = Vec::new();

            for dy in -r..=r {
                let wy = py + dy;
                if wy < w.min_y_limit || wy > w.max_y_limit {
                    continue;
                }
                for dz in -r..=r {
                    for dx in -r..=r {
                        if ((dx * dx + dy * dy + dz * dz) as f32) > r2 {
                            continue;
                        }
                        for (sx, sy, sz, _, _, _) in
                            expand_symmetry(px + dx, wy, pz + dz, &sym_l, sym_origin)
                        {
                            let cur = w.get_id(sx, sy, sz);
                            if cur == 0 || w.palette.vis(cur).is_water {
                                continue;
                            }
                            if let Some(m) = mask_ref
                                && !m.matches(w, sx, sy, sz, cur)
                            {
                                continue;
                            }
                            let n1 = value_noise_3d(sx as f32 * ns, sy as f32 * ns, sz as f32 * ns);
                            let n2 = hash3(sx, sy, sz);
                            let chosen = if matches!(
                                gmode.as_str(),
                                "vertical" | "directional_light" | "baked_ao"
                            ) {
                                let base_t = match gmode.as_str() {
                                    "vertical" => ((sy - (py - r)) as f32 / y_span).clamp(0.0, 1.0),
                                    "directional_light" => {
                                        let nrm = estimate_surface_normal(w, sx, sy, sz);
                                        // Warm upper-southeast sun key light `[0.55, 0.72, 0.42]`
                                        let dot = nrm[0] * 0.55 + nrm[1] * 0.72 + nrm[2] * 0.42;
                                        (dot * 0.5 + 0.5).clamp(0.0, 1.0)
                                    }
                                    _ => {
                                        // baked_ao: local 3x3x3 neighborhood exposure + upward bias
                                        let mut occ = 0.0f32;
                                        for oz in -1..=1 {
                                            for oy in -1..=1 {
                                                for ox in -1..=1 {
                                                    if ox == 0 && oy == 0 && oz == 0 {
                                                        continue;
                                                    }
                                                    let nid = w.get_id(sx + ox, sy + oy, sz + oz);
                                                    if nid != 0 && !w.palette.vis(nid).is_water {
                                                        occ += if oy > 0 {
                                                            1.35
                                                        } else if oy == 0 {
                                                            1.0
                                                        } else {
                                                            0.45
                                                        };
                                                    }
                                                }
                                            }
                                        }
                                        let ao = (1.0 - (occ / 22.0)).clamp(0.0, 1.0);
                                        let nrm = estimate_surface_normal(w, sx, sy, sz);
                                        (ao * 0.72 + (nrm[1] * 0.5 + 0.5) * 0.28).clamp(0.0, 1.0)
                                    }
                                };
                                let t = (base_t + (n1 - 0.5) * 0.24 + (n2 - 0.5) * 0.08)
                                    .clamp(0.0, 0.9999);
                                let idx = ((t * pal_ids.len() as f32).floor() as usize)
                                    .min(pal_ids.len() - 1);
                                pal_ids[idx].0
                            } else {
                                let pick_t = (n1 * 0.72 + n2 * 0.28).clamp(0.0, 0.9999) * total_w;
                                let mut acc = 0.0f32;
                                let mut pick = pal_ids[0].0;
                                for &(pid, wt) in &pal_ids {
                                    acc += wt;
                                    if pick_t <= acc {
                                        pick = pid;
                                        break;
                                    }
                                }
                                pick
                            };
                            let final_id = place_preserving_state(w, cur, chosen);
                            if final_id != cur {
                                targets.push((sx, sy, sz, final_id));
                            }
                        }
                    }
                }
            }
            if !targets.is_empty() {
                w.begin_tx(&tx_label, false);
                for (wx, wy, wz, tid) in targets {
                    w.set_id(wx, wy, wz, tid);
                    mark_dirty_with_neighbors(&mut dirty, wx, wz);
                    changed += 1;
                }
                w.commit_tx();
            }
        }
        "overgrowth" => {
            // Organic Overgrowth / Snow Dusting / Hanging Vines Brush!
            let style = req.overgrowth_style.trim().to_lowercase();
            let r2 = (r as f32 + 0.5) * (r as f32 + 0.5);
            let moss_carpet = w.palette.get_or_insert("moss_carpet");
            let short_grass = w.palette.get_or_insert("short_grass");
            let fern = w.palette.get_or_insert("fern");
            let poppy = w.palette.get_or_insert("poppy");
            let oxeye = w.palette.get_or_insert("oxeye_daisy");
            let azalea = w
                .palette
                .get_or_insert("flowering_azalea_leaves[persistent=true]");
            let snow1 = w.palette.get_or_insert("snow[layers=1]");
            let snow2 = w.palette.get_or_insert("snow[layers=2]");
            let snow3 = w.palette.get_or_insert("snow[layers=3]");
            let vine_n = w.palette.get_or_insert("vine[north=true]");
            let vine_s = w.palette.get_or_insert("vine[south=true]");
            let vine_e = w.palette.get_or_insert("vine[east=true]");
            let vine_w = w.palette.get_or_insert("vine[west=true]");
            let glow_vine = w.palette.get_or_insert("cave_vines[berries=true]");

            let mut writes: HashMap<(i32, i32, i32), u16> = HashMap::new();
            for dy in -r..=r {
                let wy = py + dy;
                if wy < w.min_y_limit + 1 || wy >= w.max_y_limit - 1 {
                    continue;
                }
                for dz in -r..=r {
                    for dx in -r..=r {
                        if ((dx * dx + dy * dy + dz * dz) as f32) > r2 {
                            continue;
                        }
                        for (sx, sy, sz, _, _, _) in
                            expand_symmetry(px + dx, wy, pz + dz, &sym_l, sym_origin)
                        {
                            let cur = w.get_id(sx, sy, sz);
                            if cur == 0 || !w.palette.vis(cur).is_full_cube {
                                continue;
                            }
                            if let Some(m) = mask_ref
                                && !m.matches(w, sx, sy, sz, cur)
                            {
                                continue;
                            }
                            let rnd = hash3(sx, sy, sz);
                            match style.as_str() {
                                "snow" => {
                                    if w.get_id(sx, sy + 1, sz) == 0 && rnd < 0.88 {
                                        let sn = if rnd < 0.45 {
                                            snow1
                                        } else if rnd < 0.78 {
                                            snow2
                                        } else {
                                            snow3
                                        };
                                        writes.insert((sx, sy + 1, sz), sn);
                                    }
                                }
                                "vines" => {
                                    for (ddx, ddz, vid) in [
                                        (0, 1, vine_n),
                                        (0, -1, vine_s),
                                        (-1, 0, vine_e),
                                        (1, 0, vine_w),
                                    ] {
                                        let (nx, nz) = (sx + ddx, sz + ddz);
                                        let hr = hash3(nx, sy, nz);
                                        if w.get_id(nx, sy, nz) == 0 && hr < 0.42 {
                                            let drop_len = 1 + ((hr * 10.0) as i32 % 4);
                                            for drop in 0..drop_len {
                                                let ty = sy - drop;
                                                if ty < w.min_y_limit || w.get_id(nx, ty, nz) != 0 {
                                                    break;
                                                }
                                                writes.insert((nx, ty, nz), vid);
                                            }
                                        }
                                    }
                                    if w.get_id(sx, sy - 1, sz) == 0 && rnd < 0.14 {
                                        writes.insert((sx, sy - 1, sz), glow_vine);
                                    }
                                }
                                _ => {
                                    if w.get_id(sx, sy + 1, sz) == 0 && rnd < 0.62 {
                                        let plant = if rnd < 0.28 {
                                            moss_carpet
                                        } else if rnd < 0.45 {
                                            short_grass
                                        } else if rnd < 0.52 {
                                            fern
                                        } else if rnd < 0.56 {
                                            poppy
                                        } else if rnd < 0.59 {
                                            oxeye
                                        } else {
                                            azalea
                                        };
                                        writes.insert((sx, sy + 1, sz), plant);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if !writes.is_empty() {
                w.begin_tx(&tx_label, false);
                for ((wx, wy, wz), tid) in writes {
                    w.set_id(wx, wy, wz, tid);
                    mark_dirty_with_neighbors(&mut dirty, wx, wz);
                    changed += 1;
                }
                w.commit_tx();
            }
        }
        "smooth" => {
            // Axiom-grade 3D Voxel Smooth / Relax Brush with Sharp Architectural 90° Edge Preservation!
            let iters = req.smooth_iterations.clamp(1, 4);
            let keep_edges = req.preserve_sharp_edges;
            let r2 = (r as f32 + 0.45) * (r as f32 + 0.45);

            // Gather unique candidate centers expanded by symmetry
            let mut centers: Vec<(i32, i32, i32)> = Vec::new();
            let mut seen_c: HashSet<(i32, i32, i32)> = HashSet::new();
            for (sx, sy, sz, _, _, _) in expand_symmetry(px, py, pz, &sym_l, sym_origin) {
                if seen_c.insert((sx, sy, sz)) {
                    centers.push((sx, sy, sz));
                }
            }

            let mut total_writes: HashMap<(i32, i32, i32), u16> = HashMap::new();
            // Working scratch map layered over world so multi-iteration relaxation stays atomic!
            let mut scratch: HashMap<(i32, i32, i32), u16> = HashMap::new();
            let get_v =
                |w: &World, sc: &HashMap<(i32, i32, i32), u16>, x: i32, y: i32, z: i32| -> u16 {
                    sc.get(&(x, y, z))
                        .copied()
                        .unwrap_or_else(|| w.get_id(x, y, z))
                };
            let is_sol =
                |w: &World, sc: &HashMap<(i32, i32, i32), u16>, x: i32, y: i32, z: i32| -> bool {
                    let id = get_v(w, sc, x, y, z);
                    id != 0 && !w.palette.vis(id).is_water
                };

            for _ in 0..iters {
                let mut iter_updates: Vec<(i32, i32, i32, u16)> = Vec::new();
                for &(cx, cy, cz) in &centers {
                    for dy in -r..=r {
                        let wy = cy + dy;
                        if wy < w.min_y_limit + 1 || wy >= w.max_y_limit - 1 {
                            continue;
                        }
                        for dz in -r..=r {
                            for dx in -r..=r {
                                if ((dx * dx + dy * dy + dz * dz) as f32) > r2 {
                                    continue;
                                }
                                let (wx, wz) = (cx + dx, cz + dz);
                                let cur = get_v(w, &scratch, wx, wy, wz);
                                let cur_solid = cur != 0 && !w.palette.vis(cur).is_water;
                                // Apply mode + mask filters
                                match mode_l.as_str() {
                                    "air_only" if cur_solid => continue,
                                    "solid_only" if !cur_solid => continue,
                                    _ => {}
                                }
                                if let Some(m) = mask_ref {
                                    if cur_solid {
                                        if !m.matches(w, wx, wy, wz, cur) {
                                            continue;
                                        }
                                    } else {
                                        if let Some(lo) = m.min_y
                                            && wy < lo
                                        {
                                            continue;
                                        }
                                        if let Some(hi) = m.max_y
                                            && wy > hi
                                        {
                                            continue;
                                        }
                                    }
                                }

                                // Weighted 3x3x3 Gaussian occupancy + majority material tracker
                                let mut occ_w = 0.0f32;
                                let mut mat_counts: HashMap<u16, f32> = HashMap::new();
                                for oz in -1..=1 {
                                    for oy in -1..=1 {
                                        for ox in -1..=1 {
                                            let d2 = ox * ox + oy * oy + oz * oz;
                                            let wt = match d2 {
                                                0 => 2.0,
                                                1 => 1.5,
                                                2 => 0.75,
                                                _ => 0.35,
                                            };
                                            let nid = get_v(w, &scratch, wx + ox, wy + oy, wz + oz);
                                            if nid != 0 && !w.palette.vis(nid).is_water {
                                                occ_w += wt;
                                                if d2 > 0 {
                                                    *mat_counts.entry(nid).or_insert(0.0) += wt;
                                                }
                                            }
                                        }
                                    }
                                }
                                let frac = occ_w / 22.8;

                                if cur_solid {
                                    // Protect clean 90° architectural planes, straight edges, and crisp 2x2x2 box corners!
                                    if keep_edges {
                                        let xp = is_sol(w, &scratch, wx + 1, wy, wz);
                                        let xm = is_sol(w, &scratch, wx - 1, wy, wz);
                                        let yp = is_sol(w, &scratch, wx, wy + 1, wz);
                                        let ym = is_sol(w, &scratch, wx, wy - 1, wz);
                                        let zp = is_sol(w, &scratch, wx, wy, wz + 1);
                                        let zm = is_sol(w, &scratch, wx, wy, wz - 1);
                                        let face_sol = xp as u8
                                            + xm as u8
                                            + yp as u8
                                            + ym as u8
                                            + zp as u8
                                            + zm as u8;
                                        let has_axis_pair = (xp && xm) || (yp && ym) || (zp && zm);
                                        // Clean straight wall edge (face_sol >= 4 with an intact axis pair)
                                        let clean_edge = face_sol >= 4 && has_axis_pair;
                                        // Clean 90° solid 2x2x2 architectural cube corner: exactly 1 solid face on each axis + all 3 interior diagonals solid!
                                        let clean_corner = face_sol == 3
                                            && (xp ^ xm)
                                            && (yp ^ ym)
                                            && (zp ^ zm)
                                            && {
                                                let sx = if xp { 1 } else { -1 };
                                                let sy = if yp { 1 } else { -1 };
                                                let sz = if zp { 1 } else { -1 };
                                                is_sol(w, &scratch, wx + sx, wy + sy, wz)
                                                    && is_sol(w, &scratch, wx + sx, wy, wz + sz)
                                                    && is_sol(w, &scratch, wx, wy + sy, wz + sz)
                                                    && is_sol(
                                                        w,
                                                        &scratch,
                                                        wx + sx,
                                                        wy + sy,
                                                        wz + sz,
                                                    )
                                            };
                                        if clean_edge || clean_corner {
                                            continue;
                                        }
                                    }
                                    if frac < 0.43 {
                                        iter_updates.push((wx, wy, wz, 0));
                                    }
                                } else if frac > 0.56 {
                                    // Fill jagged concave pit/notch with dominant neighboring material!
                                    if let Some((&best_id, _)) = mat_counts.iter().max_by(|a, b| {
                                        a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal)
                                    }) {
                                        if let Some(m) = mask_ref {
                                            // Respect include/exclude material masks even when filling crevices
                                            let vis = w.palette.vis(best_id);
                                            if !m.include_blocks.is_empty()
                                                && !m.include_blocks.iter().any(|p| {
                                                    mask_pat_match(
                                                        p,
                                                        &vis.base_name,
                                                        &vis.full_spec,
                                                    )
                                                })
                                            {
                                                continue;
                                            }
                                            if m.exclude_blocks.iter().any(|p| {
                                                mask_pat_match(p, &vis.base_name, &vis.full_spec)
                                            }) {
                                                continue;
                                            }
                                        }
                                        iter_updates.push((wx, wy, wz, best_id));
                                    }
                                }
                            }
                        }
                    }
                }
                if iter_updates.is_empty() {
                    break;
                }
                for (wx, wy, wz, tid) in iter_updates {
                    scratch.insert((wx, wy, wz), tid);
                    total_writes.insert((wx, wy, wz), tid);
                }
            }

            // Commit only genuine net changes atomically!
            let final_ops: Vec<(i32, i32, i32, u16)> = total_writes
                .into_iter()
                .filter(|&((wx, wy, wz), tid)| w.get_id(wx, wy, wz) != tid)
                .map(|((wx, wy, wz), tid)| (wx, wy, wz, tid))
                .collect();
            if !final_ops.is_empty() {
                w.begin_tx(&tx_label, final_ops.len() > 8000);
                for (wx, wy, wz, tid) in final_ops {
                    w.set_id(wx, wy, wz, tid);
                    mark_dirty_with_neighbors(&mut dirty, wx, wz);
                    changed += 1;
                }
                w.commit_tx();
            }
        }
        "melt" => {
            // 3D Organic Melt / Slump Brush: softens protruding peaks/ridges downward & drapes them into lower pockets!
            let iters = req.smooth_iterations.clamp(1, 3);
            let r2 = (r as f32 + 0.45) * (r as f32 + 0.45);
            let mut centers: Vec<(i32, i32, i32)> = Vec::new();
            let mut seen_c: HashSet<(i32, i32, i32)> = HashSet::new();
            for (sx, sy, sz, _, _, _) in expand_symmetry(px, py, pz, &sym_l, sym_origin) {
                if seen_c.insert((sx, sy, sz)) {
                    centers.push((sx, sy, sz));
                }
            }
            let mut scratch: HashMap<(i32, i32, i32), u16> = HashMap::new();
            let mut total_writes: HashMap<(i32, i32, i32), u16> = HashMap::new();
            let get_v =
                |w: &World, sc: &HashMap<(i32, i32, i32), u16>, x: i32, y: i32, z: i32| -> u16 {
                    sc.get(&(x, y, z))
                        .copied()
                        .unwrap_or_else(|| w.get_id(x, y, z))
                };
            let is_sol =
                |w: &World, sc: &HashMap<(i32, i32, i32), u16>, x: i32, y: i32, z: i32| -> bool {
                    let id = get_v(w, sc, x, y, z);
                    id != 0 && !w.palette.vis(id).is_water
                };

            for _ in 0..iters {
                let mut iter_updates: Vec<(i32, i32, i32, u16)> = Vec::new();
                for &(cx, cy, cz) in &centers {
                    // Process top-down so melted material flows downward organically
                    for dy in (-r..=r).rev() {
                        let wy = cy + dy;
                        if wy < w.min_y_limit + 2 || wy >= w.max_y_limit - 1 {
                            continue;
                        }
                        for dz in -r..=r {
                            for dx in -r..=r {
                                if ((dx * dx + dy * dy + dz * dz) as f32) > r2 {
                                    continue;
                                }
                                let (wx, wz) = (cx + dx, cz + dz);
                                let cur = get_v(w, &scratch, wx, wy, wz);
                                let cur_solid = cur != 0 && !w.palette.vis(cur).is_water;
                                if let Some(m) = mask_ref
                                    && cur_solid
                                    && !m.matches(w, wx, wy, wz, cur)
                                {
                                    continue;
                                }
                                if cur_solid {
                                    // Exposed thin spire/crest with air on top and <=2 horizontal neighbors melts downward!
                                    let top_air = !is_sol(w, &scratch, wx, wy + 1, wz);
                                    let h_sol = is_sol(w, &scratch, wx + 1, wy, wz) as u8
                                        + is_sol(w, &scratch, wx - 1, wy, wz) as u8
                                        + is_sol(w, &scratch, wx, wy, wz + 1) as u8
                                        + is_sol(w, &scratch, wx, wy, wz - 1) as u8;
                                    if top_air && h_sol <= 2 {
                                        // Find a lower adjacent side pocket supported from below to slump into
                                        for (ox, oz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                                            let (nx, nz) = (wx + ox, wz + oz);
                                            if !is_sol(w, &scratch, nx, wy - 1, nz)
                                                && is_sol(w, &scratch, nx, wy - 2, nz)
                                            {
                                                iter_updates.push((nx, wy - 1, nz, cur));
                                                break;
                                            }
                                        }
                                        iter_updates.push((wx, wy, wz, 0));
                                    }
                                } else {
                                    // Lower side pockets beneath overhangs slump-fill when solid exists above-side and below
                                    let below_sol = is_sol(w, &scratch, wx, wy - 1, wz);
                                    if below_sol {
                                        let mut side_up_id = 0u16;
                                        let mut side_sol = 0u8;
                                        for (ox, oz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                                            let sid = get_v(w, &scratch, wx + ox, wy, wz + oz);
                                            if sid != 0 && !w.palette.vis(sid).is_water {
                                                side_sol += 1;
                                                let up_id =
                                                    get_v(w, &scratch, wx + ox, wy + 1, wz + oz);
                                                if up_id != 0 && !w.palette.vis(up_id).is_water {
                                                    side_up_id = sid;
                                                }
                                            }
                                        }
                                        if side_sol >= 2 && side_up_id != 0 {
                                            iter_updates.push((wx, wy, wz, side_up_id));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if iter_updates.is_empty() {
                    break;
                }
                for (wx, wy, wz, tid) in iter_updates {
                    scratch.insert((wx, wy, wz), tid);
                    total_writes.insert((wx, wy, wz), tid);
                }
            }
            let final_ops: Vec<(i32, i32, i32, u16)> = total_writes
                .into_iter()
                .filter(|&((wx, wy, wz), tid)| w.get_id(wx, wy, wz) != tid)
                .map(|((wx, wy, wz), tid)| (wx, wy, wz, tid))
                .collect();
            if !final_ops.is_empty() {
                w.begin_tx(&tx_label, final_ops.len() > 8000);
                for (wx, wy, wz, tid) in final_ops {
                    w.set_id(wx, wy, wz, tid);
                    mark_dirty_with_neighbors(&mut dirty, wx, wz);
                    changed += 1;
                }
                w.commit_tx();
            }
        }
        "replace_connected" => {
            let seed_id = w.get_id(px, py, pz);
            if seed_id == 0 {
                return Err("请点击一个非空气方块来执行「连通面一键换材」！".to_string());
            }
            let seed_base = w.palette.vis(seed_id).base_name.clone();
            if base_target_id != 0
                && w.palette.vis(base_target_id).base_name == seed_base
                && base_target_id == seed_id
            {
                return Ok((0, dirty, base_spec));
            }
            let mut visited: HashSet<(i32, i32, i32)> = HashSet::with_capacity(512);
            let mut queue: VecDeque<(i32, i32, i32)> = VecDeque::with_capacity(512);
            let mut matched: Vec<(i32, i32, i32)> = Vec::with_capacity(512);
            visited.insert((px, py, pz));
            queue.push_back((px, py, pz));

            while let Some((cx, cy, cz)) = queue.pop_front() {
                if matched.len() >= lim {
                    break;
                }
                let id = w.get_id(cx, cy, cz);
                if id == 0 || w.palette.vis(id).base_name != seed_base {
                    continue;
                }
                if let Some(m) = mask_ref
                    && !m.matches(w, cx, cy, cz, id)
                {
                    continue;
                }
                matched.push((cx, cy, cz));
                for (dx, dy, dz) in [
                    (1, 0, 0),
                    (-1, 0, 0),
                    (0, 1, 0),
                    (0, -1, 0),
                    (0, 0, 1),
                    (0, 0, -1),
                ] {
                    let np = (cx + dx, cy + dy, cz + dz);
                    if np.1 < w.min_y_limit || np.1 > w.max_y_limit {
                        continue;
                    }
                    if visited.insert(np) {
                        queue.push_back(np);
                    }
                }
            }
            if !matched.is_empty() {
                w.begin_tx(&tx_label, false);
                for (wx, wy, wz) in matched {
                    let cur_id = w.get_id(wx, wy, wz);
                    let place_id = place_preserving_state(w, cur_id, base_target_id);
                    if cur_id != place_id {
                        w.set_id(wx, wy, wz, place_id);
                        mark_dirty_with_neighbors(&mut dirty, wx, wz);
                        changed += 1;
                    }
                }
                w.commit_tx();
            }
        }
        other => {
            return Err(format!(
                "不支持的笔刷模式: {} (支持 place / break / sphere / cube / replace_connected / paint / overgrowth / smooth / melt)",
                other
            ));
        }
    }

    Ok((changed, dirty, base_spec))
}

// ============================================================================
// 3D SELECTION TRANSFORM: MOVE / COPY / STACK ARRAY / ROTATE 90° / MIRROR X·Z
// ============================================================================

#[derive(Debug, Clone, Deserialize)]
pub struct SelectionTransformReq {
    #[serde(default)]
    pub world_id: Option<String>,
    /// Selection bounding box `[x0, y0, z0, x1, y1, z1]`
    pub bounds: [i32; 6],
    /// "move" | "copy" | "stack" | "rotate" | "mirror_x" | "mirror_z" | "delete"
    pub action: String,
    /// Translation offset `[dx, dy, dz]` for move/copy, OR per-copy step for stack (if `[0,0,0]`, uses `axis` tight span!)
    #[serde(default)]
    pub offset: [i32; 3],
    /// Number of arrayed copies for `action == "stack"` (`1..=24`, default `3`)
    #[serde(default = "default_stack_cnt")]
    pub count: usize,
    /// Clockwise 90-degree turns (`90 | 180 | 270`) for `action == "rotate"`
    #[serde(default = "default_rot_deg")]
    pub rotate_deg: i32,
    #[serde(default = "default_true")]
    pub skip_air: bool,
}
fn default_stack_cnt() -> usize {
    3
}
fn default_rot_deg() -> i32 {
    90
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize)]
pub struct SelectionTransformResult {
    pub action: String,
    pub blocks_changed: usize,
    pub new_bounds: [i32; 6],
    pub undo_depth: usize,
}

pub fn apply_selection_transform(
    w: &mut World,
    req: &SelectionTransformReq,
) -> Result<(SelectionTransformResult, HashSet<(i32, i32)>), String> {
    let x0 = req.bounds[0].min(req.bounds[3]);
    let y0 = req.bounds[1].min(req.bounds[4]);
    let z0 = req.bounds[2].min(req.bounds[5]);
    let x1 = req.bounds[0].max(req.bounds[3]);
    let y1 = req.bounds[1].max(req.bounds[4]);
    let z1 = req.bounds[2].max(req.bounds[5]);
    let sw = (x1 - x0 + 1) as usize;
    let sh = (y1 - y0 + 1) as usize;
    let sd = (z1 - z0 + 1) as usize;
    let vol = sw.saturating_mul(sh).saturating_mul(sd);
    if vol == 0 || vol > 500_000 {
        return Err(format!(
            "选区体积 {} 格超出单次交互变换安全上限 (500,000 格)",
            vol
        ));
    }

    // Snapshot non-air voxels inside selection
    let mut captured: Vec<(i32, i32, i32, u16, String)> = Vec::new();
    for y in y0..=y1 {
        for z in z0..=z1 {
            for x in x0..=x1 {
                let id = w.get_id(x, y, z);
                if id != 0 || !req.skip_air {
                    let spec = w.palette.vis(id).full_spec.clone();
                    captured.push((x - x0, y - y0, z - z0, id, spec));
                }
            }
        }
    }

    let act = req.action.trim().to_lowercase();
    let mut dirty: HashSet<(i32, i32)> = HashSet::new();
    let mut changed = 0usize;
    let mut new_bounds = [x0, y0, z0, x1, y1, z1];

    w.begin_tx(&format!("选区变换:{}", act), false);

    match act.as_str() {
        "delete" => {
            for y in y0..=y1 {
                for z in z0..=z1 {
                    for x in x0..=x1 {
                        if w.get_id(x, y, z) != 0 {
                            w.set_id(x, y, z, 0);
                            mark_dirty_with_neighbors(&mut dirty, x, z);
                            changed += 1;
                        }
                    }
                }
            }
        }
        "move" => {
            let [dx, dy, dz] = req.offset;
            // Clear original box first
            for y in y0..=y1 {
                for z in z0..=z1 {
                    for x in x0..=x1 {
                        if w.get_id(x, y, z) != 0 {
                            w.set_id(x, y, z, 0);
                            mark_dirty_with_neighbors(&mut dirty, x, z);
                            changed += 1;
                        }
                    }
                }
            }
            for &(lx, ly, lz, id, _) in &captured {
                if id == 0 && req.skip_air {
                    continue;
                }
                let (nx, ny, nz) = (x0 + lx + dx, y0 + ly + dy, z0 + lz + dz);
                if ny < w.min_y_limit || ny > w.max_y_limit {
                    continue;
                }
                w.set_id(nx, ny, nz, id);
                mark_dirty_with_neighbors(&mut dirty, nx, nz);
                changed += 1;
            }
            new_bounds = [x0 + dx, y0 + dy, z0 + dz, x1 + dx, y1 + dy, z1 + dz];
        }
        "copy" => {
            let [dx, dy, dz] = req.offset;
            for &(lx, ly, lz, id, _) in &captured {
                if id == 0 && req.skip_air {
                    continue;
                }
                let (nx, ny, nz) = (x0 + lx + dx, y0 + ly + dy, z0 + lz + dz);
                if ny < w.min_y_limit || ny > w.max_y_limit {
                    continue;
                }
                w.set_id(nx, ny, nz, id);
                mark_dirty_with_neighbors(&mut dirty, nx, nz);
                changed += 1;
            }
            new_bounds = [x0 + dx, y0 + dy, z0 + dz, x1 + dx, y1 + dy, z1 + dz];
        }
        "stack" => {
            let cnt = req.count.clamp(1, 24);
            let [mut dx, mut dy, mut dz] = req.offset;
            if dx == 0 && dy == 0 && dz == 0 {
                dx = sw as i32;
            }
            // If user passed unit direction like [1,0,0] / [0,1,0] / [0,0,1], multiply by box dimension so copies snap flush!
            if dx.abs() <= 1 && dy.abs() <= 1 && dz.abs() <= 1 {
                dx *= sw as i32;
                dy *= sh as i32;
                dz *= sd as i32;
            }
            for step in 1..=cnt as i32 {
                let ox = dx * step;
                let oy = dy * step;
                let oz = dz * step;
                for &(lx, ly, lz, id, _) in &captured {
                    if id == 0 && req.skip_air {
                        continue;
                    }
                    let (nx, ny, nz) = (x0 + lx + ox, y0 + ly + oy, z0 + lz + oz);
                    if ny < w.min_y_limit || ny > w.max_y_limit {
                        continue;
                    }
                    w.set_id(nx, ny, nz, id);
                    mark_dirty_with_neighbors(&mut dirty, nx, nz);
                    changed += 1;
                }
            }
            new_bounds = [
                x0.min(x0 + dx * cnt as i32),
                y0.min(y0 + dy * cnt as i32),
                z0.min(z0 + dz * cnt as i32),
                x1.max(x1 + dx * cnt as i32),
                y1.max(y1 + dy * cnt as i32),
                z1.max(z1 + dz * cnt as i32),
            ];
        }
        "rotate" | "mirror_x" | "mirror_z" => {
            let turns = if act == "rotate" {
                (req.rotate_deg / 90).rem_euclid(4)
            } else {
                0
            };
            let mx = act == "mirror_x";
            let mz = act == "mirror_z";
            let (rw, rd) = if turns % 2 == 1 {
                (sd as i32, sw as i32)
            } else {
                (sw as i32, sd as i32)
            };
            // Anchor rotation around center of original selection!
            let dst_x0 = x0 + (sw as i32 - rw) / 2;
            let dst_z0 = z0 + (sd as i32 - rd) / 2;
            // Clear original box first
            for y in y0..=y1 {
                for z in z0..=z1 {
                    for x in x0..=x1 {
                        if w.get_id(x, y, z) != 0 {
                            w.set_id(x, y, z, 0);
                            mark_dirty_with_neighbors(&mut dirty, x, z);
                            changed += 1;
                        }
                    }
                }
            }
            for &(lx, ly, lz, id, ref spec) in &captured {
                if id == 0 && req.skip_air {
                    continue;
                }
                let (rx, rz) = if mx {
                    (sw as i32 - 1 - lx, lz)
                } else if mz {
                    (lx, sd as i32 - 1 - lz)
                } else {
                    match turns {
                        1 => (sd as i32 - 1 - lz, lx),
                        2 => (sw as i32 - 1 - lx, sd as i32 - 1 - lz),
                        3 => (lz, sw as i32 - 1 - lx),
                        _ => (lx, lz),
                    }
                };
                let (nx, ny, nz) = (dst_x0 + rx, y0 + ly, dst_z0 + rz);
                if ny < w.min_y_limit || ny > w.max_y_limit {
                    continue;
                }
                let new_id = if id == 0 {
                    0
                } else {
                    let tspec = transform_block_spec(spec, turns, mx, mz);
                    w.palette.get_or_insert(&tspec)
                };
                w.set_id(nx, ny, nz, new_id);
                mark_dirty_with_neighbors(&mut dirty, nx, nz);
                changed += 1;
            }
            new_bounds = [dst_x0, y0, dst_z0, dst_x0 + rw - 1, y1, dst_z0 + rd - 1];
        }
        other => {
            w.commit_tx();
            return Err(format!("不支持的选区变换: {}", other));
        }
    }

    w.commit_tx();
    Ok((
        SelectionTransformResult {
            action: act,
            blocks_changed: changed,
            new_bounds,
            undo_depth: w.undo_stack.len(),
        },
        dirty,
    ))
}

// ============================================================================
// 3D DEBUG STICK: INSPECT, CYCLE & SET EXACT BLOCKSTATES (ATOMIC UNDO)
// ============================================================================

#[derive(Debug, Clone, Serialize)]
pub struct DebugStickProp {
    pub name: String,
    pub value: String,
    pub options: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DebugStickInfo {
    pub pos: [i32; 3],
    pub base_name: String,
    pub full_spec: String,
    pub properties: Vec<DebugStickProp>,
    pub undo_depth: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DebugStickReq {
    #[serde(default)]
    pub world_id: Option<String>,
    pub pos: [i32; 3],
    /// Optional specific property to cycle or set (e.g. "facing", "half", "shape", "open", "lit")
    #[serde(default)]
    pub property: Option<String>,
    /// Optional explicit target value (if omitted, cycles to next option!)
    #[serde(default)]
    pub value: Option<String>,
    /// If true, cycles backwards (Shift+Click behavior like MC Debug Stick!)
    #[serde(default)]
    pub reverse: bool,
}

fn parse_spec_parts(full_spec: &str) -> (String, Vec<(String, String)>) {
    let trimmed = full_spec.trim();
    if let Some(lb) = trimmed.find('[') {
        let base = trimmed[..lb].trim().to_string();
        let inner = trimmed[lb + 1..].trim_end_matches(']');
        let mut props = Vec::new();
        for kv in inner.split(',') {
            if let Some(eq) = kv.find('=') {
                let k = kv[..eq].trim().to_string();
                let v = kv[eq + 1..].trim().to_string();
                if !k.is_empty() && !v.is_empty() {
                    props.push((k, v));
                }
            }
        }
        (base, props)
    } else {
        (trimmed.to_string(), Vec::new())
    }
}

fn format_spec_parts(base: &str, props: &[(String, String)]) -> String {
    if props.is_empty() {
        base.to_string()
    } else {
        let joined: Vec<String> = props.iter().map(|(k, v)| format!("{}={}", k, v)).collect();
        format!("{}[{}]", base, joined.join(","))
    }
}

/// Infer authentic editable MC blockstate properties & option domains for ANY vanilla or modded block!
fn infer_debug_properties(base_name: &str, existing: &[(String, String)]) -> Vec<DebugStickProp> {
    let short = base_name.split(':').next_back().unwrap_or(base_name);
    let mut specs: Vec<(&str, Vec<&str>, &str)> = Vec::new();
    let cardinals = vec!["north", "east", "south", "west"];
    let bools = vec!["false", "true"];
    let axes = vec!["y", "x", "z"];

    if short.ends_with("_stairs") {
        specs.push(("facing", cardinals.clone(), "north"));
        specs.push(("half", vec!["bottom", "top"], "bottom"));
        specs.push((
            "shape",
            vec![
                "straight",
                "inner_left",
                "inner_right",
                "outer_left",
                "outer_right",
            ],
            "straight",
        ));
        specs.push(("waterlogged", bools.clone(), "false"));
    } else if short.ends_with("_slab") {
        specs.push(("type", vec!["bottom", "top", "double"], "bottom"));
        specs.push(("waterlogged", bools.clone(), "false"));
    } else if short.ends_with("_trapdoor") {
        specs.push(("facing", cardinals.clone(), "north"));
        specs.push(("half", vec!["bottom", "top"], "bottom"));
        specs.push(("open", bools.clone(), "false"));
        specs.push(("waterlogged", bools.clone(), "false"));
    } else if short.ends_with("_door") {
        specs.push(("facing", cardinals.clone(), "north"));
        specs.push(("open", bools.clone(), "false"));
        specs.push(("hinge", vec!["left", "right"], "left"));
        specs.push(("half", vec!["lower", "upper"], "lower"));
    } else if short.ends_with("_fence_gate") {
        specs.push(("facing", cardinals.clone(), "north"));
        specs.push(("open", bools.clone(), "false"));
        specs.push(("in_wall", bools.clone(), "false"));
    } else if short.ends_with("_wall") {
        let wall_vals = vec!["none", "low", "tall"];
        specs.push(("up", bools.clone(), "true"));
        specs.push(("north", wall_vals.clone(), "none"));
        specs.push(("east", wall_vals.clone(), "none"));
        specs.push(("south", wall_vals.clone(), "none"));
        specs.push(("west", wall_vals, "none"));
        specs.push(("waterlogged", bools.clone(), "false"));
    } else if short.ends_with("_fence") || short.ends_with("_pane") || short == "iron_bars" {
        specs.push(("north", bools.clone(), "false"));
        specs.push(("east", bools.clone(), "false"));
        specs.push(("south", bools.clone(), "false"));
        specs.push(("west", bools.clone(), "false"));
        specs.push(("waterlogged", bools.clone(), "false"));
    } else if short.ends_with("_log")
        || short.ends_with("_wood")
        || short.ends_with("_stem")
        || short.ends_with("_hyphae")
        || short.ends_with("_pillar")
        || short.ends_with("_chain")
        || matches!(
            short,
            "chain"
                | "basalt"
                | "polished_basalt"
                | "hay_block"
                | "bone_block"
                | "deepslate"
                | "muddy_mangrove_roots"
                | "bamboo_block"
                | "stripped_bamboo_block"
        )
    {
        specs.push(("axis", axes.clone(), "y"));
        if short == "chain" || short.ends_with("_chain") {
            specs.push(("waterlogged", bools.clone(), "false"));
        }
    } else if short.contains("campfire") {
        specs.push(("lit", bools.clone(), "true"));
        specs.push(("facing", cardinals.clone(), "north"));
        specs.push(("signal_fire", bools.clone(), "false"));
    } else if short.ends_with("lantern") {
        specs.push(("hanging", bools.clone(), "false"));
        specs.push(("waterlogged", bools.clone(), "false"));
    } else if short.ends_with("_candle") || short == "candle" {
        specs.push(("candles", vec!["1", "2", "3", "4"], "1"));
        specs.push(("lit", bools.clone(), "true"));
    } else if short.ends_with("_leaves") {
        specs.push(("persistent", bools.clone(), "true"));
        specs.push(("waterlogged", bools.clone(), "false"));
    } else if matches!(
        short,
        "barrel"
            | "observer"
            | "piston"
            | "sticky_piston"
            | "dispenser"
            | "dropper"
            | "end_rod"
            | "lightning_rod"
            | "amethyst_cluster"
    ) {
        specs.push((
            "facing",
            vec!["north", "east", "south", "west", "up", "down"],
            "north",
        ));
    } else if matches!(
        short,
        "chest"
            | "trapped_chest"
            | "ender_chest"
            | "furnace"
            | "blast_furnace"
            | "smoker"
            | "lectern"
            | "anvil"
            | "chipped_anvil"
            | "damaged_anvil"
            | "grindstone"
            | "bell"
            | "loom"
            | "stonecutter"
            | "ladder"
            | "wall_torch"
            | "soul_wall_torch"
    ) || short.ends_with("_bed")
        || short.ends_with("_banner")
        || short.ends_with("_sign")
    {
        specs.push(("facing", cardinals.clone(), "north"));
        if matches!(short, "furnace" | "blast_furnace" | "smoker") {
            specs.push(("lit", bools.clone(), "false"));
        }
        if short.ends_with("_chest") || short == "chest" {
            specs.push(("type", vec!["single", "left", "right"], "single"));
        }
    } else if short == "redstone_lamp" {
        specs.push(("lit", bools.clone(), "false"));
    } else if short == "snow" {
        specs.push(("layers", vec!["1", "2", "3", "4", "5", "6", "7", "8"], "1"));
    } else if short.ends_with("_button") || short == "lever" {
        specs.push(("face", vec!["floor", "wall", "ceiling"], "wall"));
        specs.push(("facing", cardinals.clone(), "north"));
        specs.push(("powered", bools.clone(), "false"));
    }

    let mut out: Vec<DebugStickProp> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for (k, opts, def) in specs {
        let cur = existing
            .iter()
            .find(|(ek, _)| ek == k)
            .map(|(_, ev)| ev.clone())
            .unwrap_or_else(|| def.to_string());
        seen.insert(k.to_string());
        out.push(DebugStickProp {
            name: k.to_string(),
            value: cur,
            options: opts.into_iter().map(|s| s.to_string()).collect(),
        });
    }
    // Preserve any extra modded/custom blockstate keys already present on the block!
    for (ek, ev) in existing {
        if seen.insert(ek.clone()) {
            let opts = match ev.as_str() {
                "true" | "false" => vec!["false".into(), "true".into()],
                "north" | "east" | "south" | "west" => {
                    vec!["north".into(), "east".into(), "south".into(), "west".into()]
                }
                "x" | "y" | "z" => vec!["y".into(), "x".into(), "z".into()],
                "bottom" | "top" => vec!["bottom".into(), "top".into()],
                "none" | "low" | "tall" => vec!["none".into(), "low".into(), "tall".into()],
                _ => vec![ev.clone()],
            };
            out.push(DebugStickProp {
                name: ek.clone(),
                value: ev.clone(),
                options: opts,
            });
        }
    }
    out
}

pub fn inspect_debug_stick(w: &World, pos: [i32; 3]) -> Result<DebugStickInfo, String> {
    let [x, y, z] = pos;
    let id = w.get_id(x, y, z);
    if id == 0 {
        return Err(
            "目标坐标为空气，请点击实心方块（楼梯/半砖/活板门/栅栏/石墙/原木/灯笼/篝火等）".into(),
        );
    }
    let vis = w.palette.vis(id);
    let (base, existing) = parse_spec_parts(&vis.full_spec);
    let props = infer_debug_properties(&base, &existing);
    Ok(DebugStickInfo {
        pos,
        base_name: vis.base_name.clone(),
        full_spec: vis.full_spec.clone(),
        properties: props,
        undo_depth: w.undo_stack.len(),
    })
}

pub fn apply_debug_stick(
    w: &mut World,
    req: &DebugStickReq,
) -> Result<(DebugStickInfo, HashSet<(i32, i32)>), String> {
    let [x, y, z] = req.pos;
    if y < w.min_y_limit || y > w.max_y_limit {
        return Err(format!("坐标 Y={} 超出世界高度范围", y));
    }
    let id = w.get_id(x, y, z);
    if id == 0 {
        return Err("目标坐标为空气，无法使用调试棒".into());
    }
    let cur_spec = w.palette.vis(id).full_spec.clone();
    let (base, mut props_kv) = parse_spec_parts(&cur_spec);
    let known = infer_debug_properties(&base, &props_kv);
    if known.is_empty() {
        return Err(format!("方块 {} 没有可切换的方块状态属性", base));
    }

    let prop_target = match &req.property {
        Some(p) if !p.trim().is_empty() => p.trim().to_string(),
        _ => known[0].name.clone(),
    };
    let Some(prop_def) = known.iter().find(|p| p.name == prop_target) else {
        return Err(format!("方块 {} 不支持属性 {}", base, prop_target));
    };

    let next_val = if let Some(ref explicit) = req.value {
        explicit.trim().to_string()
    } else {
        let n = prop_def.options.len().max(1);
        let idx = prop_def
            .options
            .iter()
            .position(|o| o == &prop_def.value)
            .unwrap_or(0);
        let next_idx = if req.reverse {
            (idx + n - 1) % n
        } else {
            (idx + 1) % n
        };
        prop_def.options[next_idx].clone()
    };

    if let Some(entry) = props_kv.iter_mut().find(|(k, _)| k == &prop_target) {
        entry.1 = next_val.clone();
    } else {
        props_kv.push((prop_target.clone(), next_val.clone()));
    }
    // Keep canonical property order cleanly
    let new_spec = format_spec_parts(&base, &props_kv);
    let new_id = w.palette.get_or_insert(&new_spec);

    let mut dirty = HashSet::new();
    if new_id != id {
        w.begin_tx(&format!("调试棒:{}={}", prop_target, next_val), false);
        w.set_id(x, y, z, new_id);
        mark_dirty_with_neighbors(&mut dirty, x, z);
        w.commit_tx();
    }
    let info = inspect_debug_stick(w, req.pos)?;
    Ok((info, dirty))
}

// ============================================================================
// CUSTOM CROSS-SECTION PATH LOFT / EXTRUDE ALONG 3D CURVE (WATERTIGHT!)
// ============================================================================

#[derive(Debug, Clone, Deserialize)]
pub struct PathLoftReq {
    #[serde(default)]
    pub world_id: Option<String>,
    /// User-selected cross-section bounding box `[x0, y0, z0, x1, y1, z1]`
    pub bounds: [i32; 6],
    /// 3D curve control points `[[x, y, z], ...]` (>= 2 points)
    pub points: Vec<[f32; 3]>,
    /// Curve mode: "catmull_rom" (default, passes smoothly through points!) | "bezier" | "polyline"
    #[serde(default = "default_loft_curve")]
    pub curve_type: String,
    /// Which horizontal axis of `bounds` is the extrusion thickness ("auto" | "x" | "z")
    #[serde(default = "default_loft_axis")]
    pub slice_axis: String,
    /// Optional repeating tiling stride along curve (default = thickness of cross-section slice)
    #[serde(default)]
    pub repeat_length: Option<f32>,
    #[serde(default = "default_true")]
    pub skip_air: bool,
    #[serde(default = "default_true")]
    pub auto_resolve: bool,
}
fn default_loft_curve() -> String {
    "catmull_rom".to_string()
}
fn default_loft_axis() -> String {
    "auto".to_string()
}

#[derive(Debug, Clone, Serialize)]
pub struct PathLoftResult {
    pub blocks_placed: usize,
    pub curve_length: f32,
    pub slice_size: [i32; 3],
    pub slice_axis: String,
    pub undo_depth: usize,
}

fn eval_loft_point(pts: &[[f32; 3]], curve_type: &str, t_global: f32) -> [f32; 3] {
    let n = pts.len();
    if n == 0 {
        return [0.0, 64.0, 0.0];
    }
    if n == 1 {
        return pts[0];
    }
    let tg = t_global.clamp(0.0, 1.0);
    if curve_type == "bezier" {
        let mut work = pts.to_vec();
        while work.len() > 1 {
            let mut next = Vec::with_capacity(work.len() - 1);
            for i in 0..work.len() - 1 {
                next.push([
                    work[i][0] + (work[i + 1][0] - work[i][0]) * tg,
                    work[i][1] + (work[i + 1][1] - work[i][1]) * tg,
                    work[i][2] + (work[i + 1][2] - work[i][2]) * tg,
                ]);
            }
            work = next;
        }
        return work[0];
    }
    let segs = (n - 1) as f32;
    let scaled = (tg * segs).min(segs - 1e-6);
    let idx = scaled.floor() as usize;
    let t = scaled - idx as f32;
    let p1 = pts[idx];
    let p2 = pts[(idx + 1).min(n - 1)];
    if curve_type == "polyline" || n == 2 {
        return [
            p1[0] + (p2[0] - p1[0]) * t,
            p1[1] + (p2[1] - p1[1]) * t,
            p1[2] + (p2[2] - p1[2]) * t,
        ];
    }
    // Smooth Catmull-Rom passing directly through every user control point!
    let p0 = pts[idx.saturating_sub(1)];
    let p3 = pts[(idx + 2).min(n - 1)];
    let t2 = t * t;
    let t3 = t2 * t;
    let mut out = [0.0f32; 3];
    for c in 0..3 {
        out[c] = 0.5
            * ((2.0 * p1[c])
                + (-p0[c] + p2[c]) * t
                + (2.0 * p0[c] - 5.0 * p1[c] + 4.0 * p2[c] - p3[c]) * t2
                + (-p0[c] + 3.0 * p1[c] - 3.0 * p2[c] + p3[c]) * t3);
    }
    out
}

/// Sweep & tangentially rotate ANY user-selected 3D voxel cross-section cleanly along a 3D curve
/// using dense arc-length parameterization, plumb vertical architectural frames, gap-free oversampling,
/// and nearest-cardinal directional blockstate alignment!
pub fn apply_path_loft(
    w: &mut World,
    req: &PathLoftReq,
) -> Result<(PathLoftResult, HashSet<(i32, i32)>), String> {
    if req.points.len() < 2 {
        return Err("截面放样至少需要 2 个 3D 曲线控制点".into());
    }
    let x0 = req.bounds[0].min(req.bounds[3]);
    let y0 = req.bounds[1].min(req.bounds[4]);
    let z0 = req.bounds[2].min(req.bounds[5]);
    let x1 = req.bounds[0].max(req.bounds[3]);
    let y1 = req.bounds[1].max(req.bounds[4]);
    let z1 = req.bounds[2].max(req.bounds[5]);
    let sw = x1 - x0 + 1;
    let sh = y1 - y0 + 1;
    let sd = z1 - z0 + 1;
    let vol = (sw as usize)
        .saturating_mul(sh as usize)
        .saturating_mul(sd as usize);
    if vol == 0 || vol > 65_536 {
        return Err(format!(
            "截面选区体积 {} 格无效（须在 1..=65,536 格内）",
            vol
        ));
    }

    // Decide which horizontal axis is the cross-section's extrusion depth (`along`) vs width (`across`).
    // Default "auto" chooses the thinner horizontal dimension so a wall slice (e.g. 1x7x9 or 3x8x9) extrudes naturally!
    let along_x = match req.slice_axis.trim().to_lowercase().as_str() {
        "x" => true,
        "z" => false,
        _ => sw <= sd,
    };
    let slice_len = (if along_x { sw } else { sd }).max(1);
    let slice_w = (if along_x { sd } else { sw }).max(1);
    let half_w = (slice_w as f32 - 1.0) * 0.5;

    // Capture source cross-section voxels grouped by `along_idx in 0..slice_len`!
    // Each voxel stores `(along_idx, dy_from_bottom, lat_offset_from_center, id, full_spec)`
    let mut slices: Vec<Vec<(i32, f32, u16, String)>> = vec![Vec::new(); slice_len as usize];
    let mut total_src = 0usize;
    for y in y0..=y1 {
        for z in z0..=z1 {
            for x in x0..=x1 {
                let id = w.get_id(x, y, z);
                if id == 0 && req.skip_air {
                    continue;
                }
                let (u_along, w_across) = if along_x {
                    (x - x0, z - z0)
                } else {
                    (z - z0, x - x0)
                };
                let lat = w_across as f32 - half_w;
                let spec = w.palette.vis(id).full_spec.clone();
                slices[u_along as usize].push((y - y0, lat, id, spec));
                total_src += 1;
            }
        }
    }
    if total_src == 0 {
        return Err("所选截面选区内没有任何实心方块，请先框选一段墙体/拱廊/桥面截面".into());
    }

    // Dense arc-length table for smooth uniform-speed sampling along the 3D curve!
    let curve_l = req.curve_type.trim().to_lowercase();
    let coarse_n = (req.points.len() * 64).clamp(64, 2048);
    let mut dense_pts: Vec<[f32; 3]> = Vec::with_capacity(coarse_n + 1);
    let mut cum_len: Vec<f32> = Vec::with_capacity(coarse_n + 1);
    let mut acc = 0.0f32;
    for i in 0..=coarse_n {
        let p = eval_loft_point(&req.points, &curve_l, i as f32 / coarse_n as f32);
        if i > 0 {
            let prev = dense_pts[i - 1];
            acc += ((p[0] - prev[0]).powi(2) + (p[1] - prev[1]).powi(2) + (p[2] - prev[2]).powi(2))
                .sqrt();
        }
        dense_pts.push(p);
        cum_len.push(acc);
    }
    if acc < 1.0 {
        return Err("放样曲线总长度不足 1 格，请在 3D 视口拉长控制点路径".into());
    }
    if acc > 600.0 {
        return Err(format!("放样曲线过长 ({:.1} 格，安全上限 600 格)", acc));
    }

    let sample_at_s = |s: f32| -> [f32; 3] {
        let sc = s.clamp(0.0, acc);
        let idx = cum_len.partition_point(|&v| v < sc);
        if idx == 0 {
            return dense_pts[0];
        }
        if idx >= dense_pts.len() {
            return dense_pts.last().copied().unwrap_or([0.0, 0.0, 0.0]);
        }
        let s0 = cum_len[idx - 1];
        let s1 = cum_len[idx];
        let frac = if (s1 - s0).abs() < 1e-5 {
            0.0
        } else {
            (sc - s0) / (s1 - s0)
        };
        let a = dense_pts[idx - 1];
        let b = dense_pts[idx];
        [
            a[0] + (b[0] - a[0]) * frac,
            a[1] + (b[1] - a[1]) * frac,
            a[2] + (b[2] - a[2]) * frac,
        ]
    };

    // Oversample at `ds = 0.30` blocks along arc length AND `±0.28` laterally so outer curves NEVER tear open!
    let ds = 0.30f32;
    let n_steps = (acc / ds).ceil() as usize;
    let tile_len = req.repeat_length.unwrap_or(slice_len as f32).max(1.0);

    // Pre-cache transformed block IDs for 4 cardinal rotations `(spec, turns_cw) -> id`
    let mut rot_cache: HashMap<(u16, i32), u16> = HashMap::new();
    let mut writes: HashMap<(i32, i32, i32), u16> = HashMap::new();
    let mut min_bx = i32::MAX;
    let mut max_bx = i32::MIN;
    let mut min_by = i32::MAX;
    let mut max_by = i32::MIN;
    let mut min_bz = i32::MAX;
    let mut max_bz = i32::MIN;

    let mut last_dir = [1.0f32, 0.0f32];
    for step in 0..=n_steps {
        let s = (step as f32 * ds).min(acc);
        let p = sample_at_s(s);
        let p_prev = sample_at_s((s - 0.5).max(0.0));
        let p_next = sample_at_s((s + 0.5).min(acc));
        let tx = p_next[0] - p_prev[0];
        let tz = p_next[2] - p_prev[2];
        let h_len = (tx * tx + tz * tz).sqrt();
        let [dx_t, dz_t] = if h_len > 1e-4 {
            let d = [tx / h_len, tz / h_len];
            last_dir = d;
            d
        } else {
            last_dir
        };
        // Plumb architectural frame: Right vector horizontal perpendicular to curve tangent!
        let (rx, rz) = (-dz_t, dx_t);

        // Compute nearest 90° clockwise turn mapping source `along` axis (`+X` or `+Z`) onto `(dx_t, dz_t)`!
        let ang_t = dz_t.atan2(dx_t); // 0=+X, PI/2=+Z, PI=-X, -PI/2=-Z
        let ang_src = if along_x {
            0.0
        } else {
            std::f32::consts::FRAC_PI_2
        };
        let turns_cw =
            (((ang_t - ang_src) / std::f32::consts::FRAC_PI_2).round() as i32).rem_euclid(4);

        let u_idx = (((s % tile_len) / tile_len) * slice_len as f32).floor() as usize
            % (slice_len as usize);
        let slice_voxels = &slices[u_idx];
        let base_y = p[1].round() as i32;

        for &(dy, lat, orig_id, ref orig_spec) in slice_voxels {
            let wy = base_y + dy;
            if wy < w.min_y_limit || wy > w.max_y_limit {
                continue;
            }
            let bid = if orig_id == 0 {
                0
            } else if turns_cw == 0 {
                orig_id
            } else {
                *rot_cache.entry((orig_id, turns_cw)).or_insert_with(|| {
                    let tspec = transform_block_spec(orig_spec, turns_cw, false, false);
                    w.palette.get_or_insert(&tspec)
                })
            };
            // Sub-voxel lateral & tangential micro-dither closes outer-bend diagonal cracks cleanly!
            for &du_sub in &[-0.22f32, 0.22f32] {
                for &dl_sub in &[-0.22f32, 0.22f32] {
                    let wx = (p[0] + dx_t * du_sub + rx * (lat + dl_sub)).round() as i32;
                    let wz = (p[2] + dz_t * du_sub + rz * (lat + dl_sub)).round() as i32;
                    writes.insert((wx, wy, wz), bid);
                    min_bx = min_bx.min(wx);
                    max_bx = max_bx.max(wx);
                    min_by = min_by.min(wy);
                    max_by = max_by.max(wy);
                    min_bz = min_bz.min(wz);
                    max_bz = max_bz.max(wz);
                }
            }
        }
    }

    let mut dirty = HashSet::new();
    let mut placed = 0usize;
    if !writes.is_empty() {
        w.begin_tx("曲线截面放样", writes.len() > 8000);
        for ((wx, wy, wz), bid) in writes {
            if w.get_id(wx, wy, wz) != bid {
                w.set_id(wx, wy, wz, bid);
                mark_dirty_with_neighbors(&mut dirty, wx, wz);
                placed += 1;
            }
        }
        w.commit_tx();
        if req.auto_resolve && min_bx <= max_bx && min_by <= max_by && min_bz <= max_bz {
            let (_, rd) = crate::resolve::resolve_world(
                w,
                Some([
                    min_bx - 1,
                    min_by,
                    min_bz - 1,
                    max_bx + 1,
                    max_by,
                    max_bz + 1,
                ]),
                true,
                false,
                false,
            );
            dirty.extend(rd);
        }
    }

    Ok((
        PathLoftResult {
            blocks_placed: placed,
            curve_length: (acc * 10.0).round() / 10.0,
            slice_size: [sw, sh, sd],
            slice_axis: if along_x { "x".into() } else { "z".into() },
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
    fn test_debug_stick_cycle_and_path_loft_watertight() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);

        // 1) Debug stick cycle facing & half on stairs + atomic undo!
        let st = w
            .palette
            .get_or_insert("oak_stairs[facing=north,half=bottom]");
        w.set_id(0, 64, 0, st);
        let (info1, _) = apply_debug_stick(
            &mut w,
            &DebugStickReq {
                world_id: None,
                pos: [0, 64, 0],
                property: Some("facing".into()),
                value: None,
                reverse: false,
            },
        )
        .unwrap();
        assert!(
            info1.full_spec.contains("facing=east"),
            "Expected facing cycled to east, got {}",
            info1.full_spec
        );
        let (info2, _) = apply_debug_stick(
            &mut w,
            &DebugStickReq {
                world_id: None,
                pos: [0, 64, 0],
                property: Some("half".into()),
                value: Some("top".into()),
                reverse: false,
            },
        )
        .unwrap();
        assert!(
            info2.full_spec.contains("half=top"),
            "Expected half set to top, got {}",
            info2.full_spec
        );
        assert!(w.undo().is_some(), "Debug stick mutation must be undoable!");
        assert!(
            w.palette
                .vis(w.get_id(0, 64, 0))
                .full_spec
                .contains("half=bottom")
        );

        // 2) Build a 1x5x5 custom cross-section (crenellated wall slice) at x=0, y=64..68, z=-2..2
        let sb = w.palette.get_or_insert("stone_bricks");
        let slab = w.palette.get_or_insert("stone_brick_slab[type=bottom]");
        for z in -2..=2 {
            for y in 64..=67 {
                w.set_id(0, y, z, sb);
            }
            if z.abs() == 2 {
                w.set_id(0, 68, z, slab);
            }
        }
        // Sweep that custom cross-section along an S-shaped 3D curve!
        let loft_req = PathLoftReq {
            world_id: None,
            bounds: [0, 64, -2, 0, 68, 2],
            points: vec![[10.0, 64.0, 0.0], [20.0, 66.0, 8.0], [32.0, 68.0, 2.0]],
            curve_type: "catmull_rom".into(),
            slice_axis: "auto".into(),
            repeat_length: None,
            skip_air: true,
            auto_resolve: true,
        };
        let (lres, _) = apply_path_loft(&mut w, &loft_req).unwrap();
        assert!(
            lres.blocks_placed > 250,
            "Expected watertight lofted wall voxels, got {}",
            lres.blocks_placed
        );
        assert!(lres.curve_length > 22.0);
        // Check midpoint of curve received elevated voxels cleanly!
        let mid_has_solid = (-2..=2).any(|dz| w.get_id(20, 67, 8 + dz) != 0);
        assert!(
            mid_has_solid,
            "Midpoint of curved path loft should be solid with zero tears!"
        );
        assert!(w.undo().is_some(), "Path loft must be atomically undoable!");
    }

    #[test]
    fn test_axiom_lite_symmetry_paint_overgrowth_and_selection_stack() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);

        // 1) Radial-4 symmetry placement with directional stairs -> 4 rotated quadrants!
        let r_sym = BrushApplyReq {
            world_id: None,
            tool: "place".into(),
            pos: [4, 10, 0],
            block: "oak_stairs[facing=north,half=bottom]".into(),
            radius: 1,
            mode: "all".into(),
            max_blocks: 100,
            symmetry: "radial4".into(),
            sym_origin: Some([0, 0]),
            palette: Vec::new(),
            noise_scale: 0.35,
            overgrowth_style: "moss_flora".into(),
            mask: None,
            smooth_iterations: 1,
            preserve_sharp_edges: true,
            gradient_mode: String::new(),
        };
        let (c_sym, _, _) = apply_voxel_brush_ex(&mut w, &r_sym).unwrap();
        assert_eq!(
            c_sym, 4,
            "Radial-4 symmetry should place 4 quadrants atomically!"
        );
        assert_eq!(
            w.palette.vis(w.get_id(0, 10, 4)).full_spec,
            "minecraft:oak_stairs[facing=east,half=bottom]"
        );
        assert_eq!(
            w.palette.vis(w.get_id(-4, 10, 0)).full_spec,
            "minecraft:oak_stairs[facing=south,half=bottom]"
        );

        // 2) Multi-material weathering paint brush on stone floor + snow overgrowth
        let sb = w.palette.get_or_insert("stone_bricks");
        for x in 10..15 {
            for z in 10..15 {
                w.set_id(x, 10, z, sb);
            }
        }
        let r_paint = BrushApplyReq {
            world_id: None,
            tool: "paint".into(),
            pos: [12, 10, 12],
            block: "stone_bricks".into(),
            radius: 3,
            mode: "solid_only".into(),
            max_blocks: 500,
            symmetry: "none".into(),
            sym_origin: None,
            palette: vec![
                WeightedBrushBlock {
                    block: "mossy_stone_bricks".into(),
                    weight: 0.5,
                },
                WeightedBrushBlock {
                    block: "cracked_stone_bricks".into(),
                    weight: 0.5,
                },
            ],
            noise_scale: 0.4,
            overgrowth_style: "moss_flora".into(),
            mask: None,
            smooth_iterations: 1,
            preserve_sharp_edges: true,
            gradient_mode: String::new(),
        };
        let (c_p, _, _) = apply_voxel_brush_ex(&mut w, &r_paint).unwrap();
        assert!(c_p >= 20, "Paint brush should weather solid floor blocks");

        let r_snow = BrushApplyReq {
            tool: "overgrowth".into(),
            overgrowth_style: "snow".into(),
            ..r_paint
        };
        let (c_sn, _, _) = apply_voxel_brush_ex(&mut w, &r_snow).unwrap();
        assert!(c_sn >= 10, "Snow overgrowth should dust exposed top blocks");

        // 3) 3D Selection Stack Array (array a 2x2x2 pillar 3 times along +X!)
        let st_req = SelectionTransformReq {
            world_id: None,
            bounds: [10, 10, 10, 11, 11, 11],
            action: "stack".into(),
            offset: [1, 0, 0], // unit +X -> flush tight spacing (step = +2)!
            count: 3,
            rotate_deg: 90,
            skip_air: true,
        };
        let (st_res, _) = apply_selection_transform(&mut w, &st_req).unwrap();
        assert!(st_res.blocks_changed >= 12);
        assert_eq!(st_res.new_bounds[3], 17);
        assert!(
            w.undo().is_some(),
            "Selection stack must be atomically undoable!"
        );
    }

    #[test]
    fn test_v100_brush_mask_and_3d_smooth_melt() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        let stone = w.palette.get_or_insert("stone");
        let oak = w.palette.get_or_insert("oak_planks");
        let gold = w.palette.get_or_insert("gold_block");

        // Build a crisp 5x5x5 architectural stone box at [0..=4, 64..=68, 0..=4]
        for y in 64..=68 {
            for z in 0..=4 {
                for x in 0..=4 {
                    w.set_id(x, y, z, stone);
                }
            }
        }
        // Place one oak plank on top so exclude_blocks / include_blocks can be tested!
        w.set_id(2, 68, 2, oak);

        // 1) BrushMask: paint ONLY exposed top blocks, EXCLUDING oak_planks!
        let r_mask = BrushApplyReq {
            world_id: None,
            tool: "sphere".into(),
            pos: [2, 66, 2],
            block: "gold_block".into(),
            radius: 4,
            mode: "solid_only".into(),
            max_blocks: 500,
            symmetry: "none".into(),
            sym_origin: None,
            palette: Vec::new(),
            noise_scale: 0.35,
            overgrowth_style: "moss_flora".into(),
            mask: Some(BrushMask {
                only_exposed: true,
                surface_filter: "top_only".into(),
                include_blocks: Vec::new(),
                exclude_blocks: vec!["oak_planks".into()],
                min_y: Some(66),
                max_y: Some(70),
                min_slope_deg: None,
                max_slope_deg: None,
            }),
            smooth_iterations: 1,
            preserve_sharp_edges: true,
            gradient_mode: String::new(),
        };
        let (c_m, _, _) = apply_voxel_brush_ex(&mut w, &r_mask).unwrap();
        assert!(c_m >= 15, "Expected top surface painted, got {}", c_m);
        assert_eq!(
            w.get_id(2, 68, 2),
            oak,
            "exclude_blocks must protect oak_planks!"
        );
        assert_eq!(
            w.get_id(2, 66, 2),
            stone,
            "only_exposed + top_only must leave core untouched!"
        );
        assert_eq!(
            w.get_id(0, 66, 2),
            stone,
            "top_only must leave vertical wall sides untouched!"
        );
        assert_eq!(
            w.get_id(1, 68, 1),
            gold,
            "Exposed top stone should turn gold!"
        );

        // 2) Add a jagged 1-block spike on top + a 1-block pit on the side -> test 3D Smooth with preserve_sharp_edges!
        w.set_id(2, 69, 2, stone); // single jagged bump on top
        w.set_id(2, 70, 2, stone); // 2-high spire bump
        w.set_id(2, 66, 4, 0); // 1-block cavity in center of south wall
        let r_smooth = BrushApplyReq {
            tool: "smooth".into(),
            pos: [2, 67, 2],
            radius: 4,
            mode: "all".into(),
            mask: None,
            smooth_iterations: 2,
            preserve_sharp_edges: true,
            ..r_mask
        };
        let (c_sm, _, _) = apply_voxel_brush_ex(&mut w, &r_smooth).unwrap();
        assert!(
            c_sm >= 2,
            "Smooth brush should remove spire & fill cavity, changed {}",
            c_sm
        );
        assert_eq!(
            w.get_id(2, 70, 2),
            0,
            "Jagged spire tip should be smoothed off!"
        );
        assert_ne!(
            w.get_id(2, 66, 4),
            0,
            "1-block wall cavity should be smoothly filled!"
        );
        assert_ne!(
            w.get_id(0, 68, 0),
            0,
            "preserve_sharp_edges MUST protect crisp 90° architectural corner!"
        );

        // 3) Melt brush on a fresh thin spire
        w.set_id(10, 64, 10, stone);
        w.set_id(11, 64, 10, stone);
        w.set_id(10, 65, 10, stone);
        w.set_id(10, 66, 10, stone);
        let r_melt = BrushApplyReq {
            tool: "melt".into(),
            pos: [10, 66, 10],
            radius: 3,
            mode: "all".into(),
            mask: None,
            smooth_iterations: 1,
            preserve_sharp_edges: false,
            ..r_smooth
        };
        let (c_ml, _, _) = apply_voxel_brush_ex(&mut w, &r_melt).unwrap();
        assert!(c_ml >= 1, "Melt brush should soften protruding spire");
        assert_eq!(w.get_id(10, 66, 10), 0, "Spire tip should melt down!");
        assert!(w.undo().is_some(), "Melt must be atomically undoable!");
    }
}
