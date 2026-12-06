use crate::color_gradient::rgb_to_lab;
use crate::palette::BlockShape;
use crate::world::World;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};

#[inline]
fn is_raw_terrain_or_nature(b: &str) -> bool {
    b.ends_with("_leaves")
        || matches!(
            b,
            "grass_block"
                | "dirt"
                | "coarse_dirt"
                | "podzol"
                | "mycelium"
                | "sand"
                | "red_sand"
                | "gravel"
                | "stone"
                | "deepslate"
                | "bedrock"
                | "water"
                | "lava"
                | "snow"
                | "snow_block"
                | "ice"
                | "packed_ice"
                | "blue_ice"
                | "mud"
                | "clay"
                | "short_grass"
                | "tall_grass"
                | "fern"
                | "large_fern"
                | "vine"
                | "moss_carpet"
        )
}

/// 3D Coplanar Exterior Flat-Wall Panel Detector (`FLAT_BLANK_WALL_PANEL`).
///
/// Unlike AABB-edge-only facade probes (which miss every interior building inside a city/cluster
/// and get fooled by flanking wing setbacks!), this scans ALL exposed exterior vertical walls
/// inside `bounds` directly from occupied chunks and flags any large contiguous coplanar
/// zero-relief full-cube blank wall slab (`width >= 6`, `height >= 6`, `area >= 40`, or
/// `width >= 6`, `height >= 5`, `area >= 54`) — returning exact 3D bounding boxes & facing!
pub fn detect_flat_blank_wall_panels(world: &World, bounds: [i32; 6]) -> Value {
    let [ox0, oy0, oz0, ox1, oy1, oz1] = bounds;
    let w = (ox1 - ox0 + 1).max(1);
    let d = (oz1 - oz0 + 1).max(1);
    let cx0 = ox0.div_euclid(16);
    let cx1 = ox1.div_euclid(16);
    let cz0 = oz0.div_euclid(16);
    let cz1 = oz1.div_euclid(16);
    let sy0 = oy0.div_euclid(16);
    let sy1 = oy1.div_euclid(16);

    // 1. Precompute per-column highest non-foliage solid block Y for O(1) exterior sky-visibility checks
    let mut top_solid: HashMap<(i32, i32), i32> = HashMap::new();
    let mut visited_voxels = 0usize;
    const MAX_SCAN_VOXELS: usize = 1_500_000;

    'top_scan: for (&(cx, cz), col) in &world.chunks {
        if cx < cx0 || cx > cx1 || cz < cz0 || cz > cz1 {
            continue;
        }
        let bx0 = cx * 16;
        let bz0 = cz * 16;
        for (&sy, sec) in col.sections.range(sy0..=sy1) {
            if sec.non_air == 0 {
                continue;
            }
            let by0 = sy * 16;
            for ly in 0..16 {
                let wy = by0 + ly as i32;
                if wy < oy0 || wy > oy1 {
                    continue;
                }
                for lz in 0..16 {
                    let wz = bz0 + lz as i32;
                    if wz < oz0 || wz > oz1 {
                        continue;
                    }
                    for lx in 0..16 {
                        let wx = bx0 + lx as i32;
                        if wx < ox0 || wx > ox1 {
                            continue;
                        }
                        let id = sec.get(lx, ly, lz);
                        if id == 0 {
                            continue;
                        }
                        visited_voxels += 1;
                        if visited_voxels > MAX_SCAN_VOXELS {
                            break 'top_scan;
                        }
                        let vis = world.palette.vis(id);
                        if vis.is_water || vis.base_name.ends_with("_leaves") || vis.base_name == "lava" {
                            continue;
                        }
                        let entry = top_solid.entry((wx, wz)).or_insert(i32::MIN);
                        if wy > *entry {
                            *entry = wy;
                        }
                    }
                }
            }
        }
    }

    // 2. Collect dead-flat zero-relief exterior vertical architectural FullCube cells grouped by
    //    exact coplanar plane `(dir_idx, plane_coord)` -> map of `(u, y) -> block_base_name`.
    //    dir_idx: 0=+Z(south), 1=-Z(north), 2=+X(east), 3=-X(west)
    let dirs: [(&str, i32, i32, i32, i32); 4] = [
        ("south_+z", 0, 1, 1, 0),
        ("north_-z", 0, -1, 1, 0),
        ("east_+x", 1, 0, 0, 1),
        ("west_-x", -1, 0, 0, 1),
    ];

    let mut planes: HashMap<(u8, i32), HashMap<(i32, i32), u16>> = HashMap::new();
    let mut scanned = 0usize;

    'wall_scan: for (&(cx, cz), col) in &world.chunks {
        if cx < cx0 || cx > cx1 || cz < cz0 || cz > cz1 {
            continue;
        }
        let bx0 = cx * 16;
        let bz0 = cz * 16;
        for (&sy, sec) in col.sections.range(sy0..=sy1) {
            if sec.non_air == 0 {
                continue;
            }
            let by0 = sy * 16;
            for ly in 0..16 {
                let wy = by0 + ly as i32;
                if wy <= oy0 + 1 || wy > oy1 {
                    continue;
                }
                for lz in 0..16 {
                    let wz = bz0 + lz as i32;
                    if wz < oz0 || wz > oz1 {
                        continue;
                    }
                    for lx in 0..16 {
                        let wx = bx0 + lx as i32;
                        if wx < ox0 || wx > ox1 {
                            continue;
                        }
                        let id = sec.get(lx, ly, lz);
                        if id == 0 {
                            continue;
                        }
                        scanned += 1;
                        if scanned > MAX_SCAN_VOXELS {
                            break 'wall_scan;
                        }
                        let vis = world.palette.vis(id);
                        if vis.shape != BlockShape::FullCube
                            || vis.transparent
                            || vis.is_water
                            || is_raw_terrain_or_nature(&vis.base_name)
                        {
                            continue;
                        }

                        for (di, &(_, nx, nz, tx, tz)) in dirs.iter().enumerate() {
                            // Require at least 2 blocks of unobstructed air directly in front
                            if world.get_id(wx + nx, wy, wz + nz) != 0
                                || world.get_id(wx + nx * 2, wy, wz + nz * 2) != 0
                            {
                                continue;
                            }
                            // Exterior sky-visibility check (step 2 or step 3 in front sees open sky above wy;
                            // cleanly ignores interior room walls while still detecting walls under 2-block roof eaves!)
                            let sky2 = top_solid
                                .get(&(wx + nx * 2, wz + nz * 2))
                                .copied()
                                .unwrap_or(i32::MIN)
                                <= wy;
                            let sky3 = top_solid
                                .get(&(wx + nx * 3, wz + nz * 3))
                                .copied()
                                .unwrap_or(i32::MIN)
                                <= wy;
                            if !sky2 && !sky3 {
                                continue;
                            }
                            // Check for ZERO immediate 3D protruding relief on front plane `d = +1`
                            let fx = wx + nx;
                            let fz = wz + nz;
                            let has_front_relief = world.get_id(fx + tx, wy, fz + tz) != 0
                                || world.get_id(fx - tx, wy, fz - tz) != 0
                                || world.get_id(fx, wy + 1, fz) != 0
                                || world.get_id(fx, wy - 1, fz) != 0;
                            if has_front_relief {
                                continue;
                            }

                            let (plane_c, u_c) = if nz != 0 { (wz, wx) } else { (wx, wz) };
                            planes
                                .entry((di as u8, plane_c))
                                .or_default()
                                .insert((u_c, wy), id);
                        }
                    }
                }
            }
        }
    }

    // 3. Connected-component analysis on each coplanar plane to extract large blank flat wall panels
    struct FlatPanel {
        facing: &'static str,
        bbox: [i32; 6],
        center: [i32; 3],
        width: i32,
        height: i32,
        area: usize,
        dominant_block: String,
    }
    let mut found_panels: Vec<FlatPanel> = Vec::new();
    let mut total_flat_cells = 0usize;

    for ((di, plane_c), cells) in planes {
        if cells.len() < 36 {
            continue;
        }
        let mut visited: HashSet<(i32, i32)> = HashSet::with_capacity(cells.len());
        for &start_pt in cells.keys() {
            if !visited.insert(start_pt) {
                continue;
            }
            let mut q = VecDeque::new();
            q.push_back(start_pt);
            let mut comp: Vec<(i32, i32, u16)> = Vec::new();
            while let Some((cu, cy)) = q.pop_front() {
                if let Some(&cid) = cells.get(&(cu, cy)) {
                    comp.push((cu, cy, cid));
                }
                for (du, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                    let np = (cu + du, cy + dy);
                    if cells.contains_key(&np) && visited.insert(np) {
                        q.push_back(np);
                    }
                }
            }
            if comp.len() < 40 {
                continue;
            }
            let (mut u0, mut u1) = (i32::MAX, i32::MIN);
            let (mut y0, mut y1) = (i32::MAX, i32::MIN);
            let mut mat_hist: HashMap<u16, usize> = HashMap::new();
            for &(u, y, id) in &comp {
                u0 = u0.min(u);
                u1 = u1.max(u);
                y0 = y0.min(y);
                y1 = y1.max(y);
                *mat_hist.entry(id).or_insert(0) += 1;
            }
            let pw = u1 - u0 + 1;
            let ph = y1 - y0 + 1;
            let area = comp.len();
            // Flag substantial coplanar blank wall slabs (>= 6 wide x >= 6 tall & >= 40 cells,
            // or wide blank bands >= 6 wide x >= 5 tall & >= 54 cells)
            let is_large_flat = (pw >= 6 && ph >= 6 && area >= 40) || (pw >= 6 && ph >= 5 && area >= 54);
            if !is_large_flat {
                continue;
            }
            let dom_id = mat_hist
                .into_iter()
                .max_by_key(|&(_, c)| c)
                .map(|(id, _)| id)
                .unwrap_or(0);
            let dom_name = if dom_id != 0 {
                world.palette.vis(dom_id).base_name.clone()
            } else {
                "unknown".to_string()
            };
            let (bbox, center) = if di < 2 {
                // ±Z plane (plane_c = z, u = x)
                ([u0, y0, plane_c, u1, y1, plane_c], [(u0 + u1) / 2, (y0 + y1) / 2, plane_c])
            } else {
                // ±X plane (plane_c = x, u = z)
                ([plane_c, y0, u0, plane_c, y1, u1], [plane_c, (y0 + y1) / 2, (u0 + u1) / 2])
            };
            total_flat_cells += area;
            found_panels.push(FlatPanel {
                facing: dirs[di as usize].0,
                bbox,
                center,
                width: pw,
                height: ph,
                area,
                dominant_block: dom_name,
            });
        }
    }

    found_panels.sort_by_key(|p| std::cmp::Reverse(p.area));
    let panel_count = found_panels.len();
    let sample_coords: Vec<[i32; 3]> = found_panels.iter().take(8).map(|p| p.center).collect();
    let panels_json: Vec<Value> = found_panels
        .into_iter()
        .take(10)
        .map(|p| {
            json!({
                "facing": p.facing,
                "bbox": p.bbox,
                "center": p.center,
                "width": p.width,
                "height": p.height,
                "area": p.area,
                "dominant_block": p.dominant_block
            })
        })
        .collect();

    json!({
        "panel_count": panel_count,
        "total_flat_cells": total_flat_cells,
        "bounds_span_xz": [w, d],
        "sample_coords": sample_coords,
        "panels": panels_json
    })
}

/// Large Architectural Cluster Regularity & Spatial Orientation-Entropy Auditor (`RIGID_CLUSTER_GRID`).
///
/// Segments architectural masses (`height >= 4` above local ground, `area >= 20`) inside `bounds`,
/// computes a 5x5 smooth Sobel gradient orientation histogram across 12 x 15° bins (`[0°, 180°)`),
/// measures normalized Shannon orientation entropy (`0..1`), oblique/rotated edge ratio (`%`),
/// per-building non-orthogonal rotation detection, centroid grid-alignment, and mass cloning —
/// catching deadpan 0°/90° chessboard building stacking on large compounds & cities!
pub fn analyze_cluster_regularity(world: &World, bounds: [i32; 6], allow_orthogonal_grid: bool) -> Value {
    let [ox0, oy0, oz0, ox1, oy1, oz1] = bounds;
    let sx = (ox1 - ox0 + 1).max(1);
    let sz = (oz1 - oz0 + 1).max(1);
    let step = if (sx as u64) * (sz as u64) > 100_000 { 2 } else { 1 };
    let gw = ((sx + step - 1) / step) as usize;
    let gd = ((sz + step - 1) / step) as usize;

    // 1. Estimate local terrain/ground datum & build 2D architectural mass footprint
    let mut ground_samples: Vec<i32> = Vec::new();
    let mut col_arch_top = vec![i32::MIN; gw * gd];
    let mut col_arch_bot = vec![i32::MAX; gw * gd];
    let mut col_ground_y = vec![oy0; gw * gd];

    for gz in 0..gd {
        let wz = oz0 + gz as i32 * step;
        for gx in 0..gw {
            let wx = ox0 + gx as i32 * step;
            let mut g_top = i32::MIN;
            let mut a_top = i32::MIN;
            let mut a_bot = i32::MAX;
            for wy in oy0..=oy1 {
                let id = world.get_id(wx, wy, wz);
                if id == 0 {
                    continue;
                }
                let vis = world.palette.vis(id);
                let bn = vis.base_name.as_str();
                if vis.is_water || bn.ends_with("_leaves") || bn == "lava" {
                    continue;
                }
                if is_raw_terrain_or_nature(bn) {
                    if wy > g_top {
                        g_top = wy;
                    }
                } else {
                    if wy > a_top {
                        a_top = wy;
                    }
                    if wy < a_bot {
                        a_bot = wy;
                    }
                }
            }
            let idx = gz * gw + gx;
            if g_top > i32::MIN {
                col_ground_y[idx] = g_top;
                if (gx + gz) % 2 == 0 {
                    ground_samples.push(g_top);
                }
            } else if a_bot < i32::MAX {
                col_ground_y[idx] = a_bot;
            }
            col_arch_top[idx] = a_top;
            col_arch_bot[idx] = a_bot;
        }
    }

    let global_ground_y = if !ground_samples.is_empty() {
        ground_samples.sort_unstable();
        ground_samples[ground_samples.len() / 2]
    } else {
        oy0
    };

    // Binary building mask: columns with real standing architecture (>= 4 blocks tall above local ground;
    // ignores ground paving, roads, plazas, and low fences so separate buildings segment cleanly!)
    let mut is_bld = vec![false; gw * gd];
    let mut bld_rel_h = vec![0i32; gw * gd];
    for i in 0..(gw * gd) {
        if col_arch_top[i] > i32::MIN {
            let base_y = col_ground_y[i].max(global_ground_y);
            let rh = col_arch_top[i] - base_y;
            if rh >= 4 {
                is_bld[i] = true;
                bld_rel_h[i] = rh;
            }
        }
    }

    // 2. Corner-Aliasing-Free Boundary Orientation Histogram (12 bins x 15° over [0°, 180°))
    //    Straight uninterrupted cardinal runs of length >= 4 on an exposed building edge are classified
    //    strictly into orthogonal bins (0° E-W or 90° N-S) so sharp 90° rectangle corners NEVER alias
    //    into false 45° diagonal gradients! Stair-stepped / oblique / curved edges use the 5x5 Sobel angle.
    const KX: [f64; 5] = [-2.0, -1.0, 0.0, 1.0, 2.0];
    const KS: [f64; 5] = [1.0, 2.0, 4.0, 2.0, 1.0];
    let mut orient_bins = [0.0f64; 12];
    let mut grad_total = 0.0f64;
    let mut grad_oblique = 0.0f64;
    let mut pixel_grad_mag = vec![0.0f64; gw * gd];
    let mut pixel_grad_oblique = vec![false; gw * gd];

    // Precompute which exposed boundary pixels sit on a straight cardinal edge run of length >= 4
    let mut straight_ew = vec![false; gw * gd]; // exposed to N or S with continuous horizontal run >= 4
    let mut straight_ns = vec![false; gw * gd]; // exposed to E or W with continuous vertical run >= 4
    for gz in 0..gd {
        for &dz_out in &[-1isize, 1isize] {
            let mut gx = 0usize;
            while gx < gw {
                let is_exp = |x: usize| -> bool {
                    if !is_bld[gz * gw + x] {
                        return false;
                    }
                    let nz = gz as isize + dz_out;
                    nz < 0 || (nz as usize) >= gd || !is_bld[(nz as usize) * gw + x]
                };
                if !is_exp(gx) {
                    gx += 1;
                    continue;
                }
                let start = gx;
                while gx < gw && is_exp(gx) {
                    gx += 1;
                }
                if gx - start >= 4 {
                    for x in start..gx {
                        straight_ew[gz * gw + x] = true;
                    }
                }
            }
        }
    }
    for gx in 0..gw {
        for &dx_out in &[-1isize, 1isize] {
            let mut gz = 0usize;
            while gz < gd {
                let is_exp = |z: usize| -> bool {
                    if !is_bld[z * gw + gx] {
                        return false;
                    }
                    let nx = gx as isize + dx_out;
                    nx < 0 || (nx as usize) >= gw || !is_bld[z * gw + (nx as usize)]
                };
                if !is_exp(gz) {
                    gz += 1;
                    continue;
                }
                let start = gz;
                while gz < gd && is_exp(gz) {
                    gz += 1;
                }
                if gz - start >= 4 {
                    for z in start..gz {
                        straight_ns[z * gw + gx] = true;
                    }
                }
            }
        }
    }

    if gw >= 5 && gd >= 5 {
        for gz in 2..(gd - 2) {
            for gx in 2..(gw - 2) {
                let idx = gz * gw + gx;
                if !is_bld[idx] {
                    continue;
                }
                let is_boundary = !is_bld[gz * gw + (gx - 1)]
                    || !is_bld[gz * gw + (gx + 1)]
                    || !is_bld[(gz - 1) * gw + gx]
                    || !is_bld[(gz + 1) * gw + gx];
                if !is_boundary {
                    continue;
                }
                if straight_ew[idx] || straight_ns[idx] {
                    // Pure cardinal wall pixel (even at a 90° corner of a rectangle -> zero corner aliasing!)
                    let mut w_tot = 0.0f64;
                    if straight_ew[idx] {
                        orient_bins[0] += 10.0;
                        w_tot += 10.0;
                    }
                    if straight_ns[idx] {
                        orient_bins[6] += 10.0;
                        w_tot += 10.0;
                    }
                    grad_total += w_tot;
                    pixel_grad_mag[idx] = w_tot;
                    pixel_grad_oblique[idx] = false;
                    continue;
                }
                let mut gx_val = 0.0f64;
                let mut gz_val = 0.0f64;
                for dz in 0..5usize {
                    let rz = gz + dz - 2;
                    for dx in 0..5usize {
                        let rx = gx + dx - 2;
                        let v = if is_bld[rz * gw + rx] { 1.0 } else { 0.0 };
                        gx_val += v * KX[dx] * KS[dz];
                        gz_val += v * KS[dx] * KX[dz];
                    }
                }
                let mag = gx_val.hypot(gz_val);
                if mag < 1.0 {
                    continue;
                }
                let deg = (gz_val.atan2(gx_val).to_degrees() + 90.0).rem_euclid(180.0);
                let bin = (((deg + 7.5) / 15.0).floor() as usize) % 12;
                orient_bins[bin] += mag;
                grad_total += mag;
                let is_oblique = bin != 0 && bin != 6;
                if is_oblique {
                    grad_oblique += mag;
                }
                pixel_grad_mag[idx] = mag;
                pixel_grad_oblique[idx] = is_oblique;
            }
        }
    }

    let oblique_edge_pct = if grad_total > 1e-6 {
        (grad_oblique / grad_total) * 100.0
    } else {
        0.0
    };
    let orientation_entropy = if grad_total > 1e-6 {
        let mut h_val = 0.0f64;
        for &b in &orient_bins {
            if b > 1e-9 {
                let p = b / grad_total;
                h_val -= p * p.ln();
            }
        }
        (h_val / (12.0f64).ln()).clamp(0.0, 1.0)
    } else {
        0.0
    };

    // 3. 4-Connected Building Component Segmentation & Per-Building Orientation/Cloning Analysis
    struct BldInfo {
        mx: f64,
        mz: f64,
        bw: f64,
        bd: f64,
        max_h: f64,
        area: f64,
        aabb_fill: f64,
        oblique_pct: f64,
        axis_dev_deg: f64,
        is_rotated: bool,
    }
    let mut comp_vis = vec![false; gw * gd];
    let mut buildings: Vec<BldInfo> = Vec::new();
    let min_cells = (20 / (step * step)).max(5) as usize;

    for gz in 0..gd {
        for gx in 0..gw {
            let start = gz * gw + gx;
            if !is_bld[start] || comp_vis[start] {
                continue;
            }
            let mut q = VecDeque::new();
            comp_vis[start] = true;
            q.push_back((gx, gz));
            let mut cells: Vec<(usize, usize)> = Vec::new();
            while let Some((cx, cz)) = q.pop_front() {
                cells.push((cx, cz));
                for (dx, dz) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                    let nx = cx as isize + dx;
                    let nz = cz as isize + dz;
                    if nx >= 0 && nz >= 0 && (nx as usize) < gw && (nz as usize) < gd {
                        let ni = (nz as usize) * gw + (nx as usize);
                        if is_bld[ni] && !comp_vis[ni] {
                            comp_vis[ni] = true;
                            q.push_back((nx as usize, nz as usize));
                        }
                    }
                }
            }
            if cells.len() < min_cells {
                continue;
            }
            let (mut x0, mut x1, mut z0, mut z1) = (usize::MAX, 0usize, usize::MAX, 0usize);
            let (mut sum_x, mut sum_z) = (0.0f64, 0.0f64);
            let mut max_h = 0i32;
            let mut c_grad_tot = 0.0f64;
            let mut c_grad_obl = 0.0f64;
            for &(cx, cz) in &cells {
                x0 = x0.min(cx);
                x1 = x1.max(cx);
                z0 = z0.min(cz);
                z1 = z1.max(cz);
                sum_x += cx as f64;
                sum_z += cz as f64;
                let idx = cz * gw + cx;
                max_h = max_h.max(bld_rel_h[idx]);
                c_grad_tot += pixel_grad_mag[idx];
                if pixel_grad_oblique[idx] {
                    c_grad_obl += pixel_grad_mag[idx];
                }
            }
            let n_f = cells.len() as f64;
            let mx_g = sum_x / n_f;
            let mz_g = sum_z / n_f;
            let mut cxx = 0.0f64;
            let mut czz = 0.0f64;
            let mut cxz = 0.0f64;
            for &(cx, cz) in &cells {
                let dx = cx as f64 - mx_g;
                let dz = cz as f64 - mz_g;
                cxx += dx * dx;
                czz += dz * dz;
                cxz += dx * dz;
            }
            cxx /= n_f;
            czz /= n_f;
            cxz /= n_f;
            let tr = cxx + czz;
            let det_term = ((cxx - czz) * (cxx - czz) + 4.0 * cxz * cxz).sqrt();
            let lam1 = (tr + det_term) * 0.5;
            let lam2 = ((tr - det_term) * 0.5).max(1e-6);
            let aspect = (lam1 / lam2).sqrt();
            let pca_deg = (0.5 * (2.0 * cxz).atan2(cxx - czz)).to_degrees().rem_euclid(90.0);
            let axis_dev_deg = pca_deg.min(90.0 - pca_deg);

            let bw = ((x1 - x0 + 1) as f64) * step as f64;
            let bd = ((z1 - z0 + 1) as f64) * step as f64;
            let area = n_f * (step * step) as f64;
            let aabb_fill = (area / (bw * bd).max(1.0)).clamp(0.0, 1.0);
            let bld_obl_pct = if c_grad_tot > 1e-6 {
                (c_grad_obl / c_grad_tot) * 100.0
            } else {
                0.0
            };
            let is_rotated = (aabb_fill <= 0.90 && bld_obl_pct >= 20.0)
                || (aabb_fill <= 0.74 && bld_obl_pct >= 14.0)
                || (aspect >= 1.35 && axis_dev_deg >= 12.0);

            buildings.push(BldInfo {
                mx: ox0 as f64 + mx_g * step as f64,
                mz: oz0 as f64 + mz_g * step as f64,
                bw,
                bd,
                max_h: max_h as f64,
                area,
                aabb_fill,
                oblique_pct: bld_obl_pct,
                axis_dev_deg,
                is_rotated,
            });
        }
    }

    let building_count = buildings.len();
    let rotated_buildings_count = buildings.iter().filter(|b| b.is_rotated).count();
    let rotated_buildings_pct = if building_count > 0 {
        (rotated_buildings_count as f64 / building_count as f64) * 100.0
    } else {
        0.0
    };

    // Pairwise centroid grid-alignment check (rows/columns aligned along same X or Z within ±3 blocks)
    let mut aligned_pairs = 0usize;
    let mut total_pairs = 0usize;
    for i in 0..building_count {
        for j in (i + 1)..building_count {
            total_pairs += 1;
            if (buildings[i].mx - buildings[j].mx).abs() <= 3.0
                || (buildings[i].mz - buildings[j].mz).abs() <= 3.0
            {
                aligned_pairs += 1;
            }
        }
    }
    let grid_aligned_pairs_pct = if total_pairs > 0 {
        (aligned_pairs as f64 / total_pairs as f64) * 100.0
    } else {
        0.0
    };

    // Clone mass detection & height coefficient of variation
    let mut cloned_buildings = 0usize;
    for i in 0..building_count {
        let mut has_twin = false;
        for j in 0..building_count {
            if i == j {
                continue;
            }
            let dw = (buildings[i].bw - buildings[j].bw).abs() / buildings[i].bw.max(buildings[j].bw).max(1.0);
            let dd = (buildings[i].bd - buildings[j].bd).abs() / buildings[i].bd.max(buildings[j].bd).max(1.0);
            let dh = (buildings[i].max_h - buildings[j].max_h).abs() / buildings[i].max_h.max(buildings[j].max_h).max(1.0);
            if dw <= 0.15 && dd <= 0.15 && dh <= 0.15 {
                has_twin = true;
                break;
            }
        }
        if has_twin {
            cloned_buildings += 1;
        }
    }
    let clone_mass_pct = if building_count > 0 {
        (cloned_buildings as f64 / building_count as f64) * 100.0
    } else {
        0.0
    };
    let height_cv = if building_count >= 2 {
        let mean_h = buildings.iter().map(|b| b.max_h).sum::<f64>() / building_count as f64;
        let var_h = buildings
            .iter()
            .map(|b| (b.max_h - mean_h).powi(2))
            .sum::<f64>()
            / building_count as f64;
        var_h.sqrt() / mean_h.max(1.0)
    } else {
        0.0
    };

    let orient_pts = (orientation_entropy / 0.70).min(1.0) * 40.0;
    let oblique_pts = (oblique_edge_pct / 26.0).min(1.0) * 28.0;
    let anti_grid_pts = (1.0 - (grid_aligned_pairs_pct / 100.0)).clamp(0.0, 1.0) * 16.0;
    let variety_pts = ((1.0 - clone_mass_pct / 100.0) * 0.5 + (height_cv / 0.28).min(1.0) * 0.5).clamp(0.0, 1.0) * 16.0;
    let spatial_entropy_score = (orient_pts + oblique_pts + anti_grid_pts + variety_pts)
        .round()
        .clamp(0.0, 100.0) as i32;

    let is_large_cluster = building_count >= 3 || (building_count >= 2 && sx.max(sz) >= 64);
    let rigid_cluster_grid = !allow_orthogonal_grid
        && is_large_cluster
        && oblique_edge_pct < 12.0
        && orientation_entropy < 0.42
        && rotated_buildings_count == 0;
    let cloned_cluster_masses = building_count >= 4 && clone_mass_pct >= 60.0 && height_cv < 0.14;

    let sample_buildings: Vec<Value> = buildings
        .iter()
        .take(12)
        .map(|b| {
            json!({
                "center_xz": [b.mx.round() as i32, b.mz.round() as i32],
                "size_wdh": [b.bw.round() as i32, b.bd.round() as i32, b.max_h.round() as i32],
                "area": b.area.round() as usize,
                "aabb_fill_pct": (b.aabb_fill * 100.0).round(),
                "oblique_edge_pct": (b.oblique_pct * 10.0).round() / 10.0,
                "axis_dev_deg": (b.axis_dev_deg * 10.0).round() / 10.0,
                "rotated": b.is_rotated
            })
        })
        .collect();

    json!({
        "is_large_cluster": is_large_cluster,
        "allow_orthogonal_grid": allow_orthogonal_grid,
        "building_count": building_count,
        "rotated_buildings_count": rotated_buildings_count,
        "rotated_buildings_pct": (rotated_buildings_pct * 10.0).round() / 10.0,
        "orientation_entropy": (orientation_entropy * 1000.0).round() / 1000.0,
        "oblique_edge_pct": (oblique_edge_pct * 10.0).round() / 10.0,
        "grid_aligned_pairs_pct": (grid_aligned_pairs_pct * 10.0).round() / 10.0,
        "clone_mass_pct": (clone_mass_pct * 10.0).round() / 10.0,
        "height_cv": (height_cv * 100.0).round() / 100.0,
        "spatial_entropy_score": spatial_entropy_score,
        "rigid_cluster_grid": rigid_cluster_grid,
        "cloned_cluster_masses": cloned_cluster_masses,
        "buildings_sample": sample_buildings
    })
}

// ============================================================================
// Pillar 4: Macro/Meso Large-Building Architectural Auditor (`audit_macro`)
// ============================================================================

/// Fast quantitative Macro/Meso architectural quality auditor for medium-to-massive buildings!
/// Checks:
/// 1. Relief-to-Width Ratio (`relief_depth / facade_width >= 3.5%` on >= 32-wide walls)
/// 2. Vertical Tripartite Hierarchy (Base 20% / Shaft 60% / Crown 20% contrast)
/// 3. Bay Repetition Monotony (catches robotic 2..4-block tile loops repeating >= 7x!)
/// 4. Fifth Facade Roof Richness (elevation tiers & material diversity from above)
/// 5. Void Ratio, Skyline Complexity & CIELAB Figure-Ground ΔE contrast against terrain!
pub fn run_macro_audit(world: &World, args: &Value) -> Result<Value, String> {
    let q = crate::text_vision::resolve_query_bounds(world, args)?;
    let [qx0, qy0, qz0, qx1, qy1, qz1] = q;

    // Auto-stride for huge bounds so audit runs in < 50ms even on 256x256 megastructures!
    let span_x = (qx1 - qx0 + 1).max(1);
    let span_z = (qz1 - qz0 + 1).max(1);
    let stride = if span_x.max(span_z) > 160 { 2 } else { 1 };

    // Scan tight occupied bounds & top heightmap
    let (mut ox0, mut oy0, mut oz0) = (i32::MAX, i32::MAX, i32::MAX);
    let (mut ox1, mut oy1, mut oz1) = (i32::MIN, i32::MIN, i32::MIN);
    let mut non_air = 0usize;
    let mut non_terrain_blocks = 0usize;
    let mut bld_rgb_sum = [0.0f64; 3];
    let mut ter_rgb_sum = [0.0f64; 3];
    let mut ter_cnt = 0usize;

    let mut top_y_map: HashMap<(i32, i32), (i32, u16)> = HashMap::new();
    let mut band_mats: [HashMap<u16, usize>; 3] = [HashMap::new(), HashMap::new(), HashMap::new()];
    let mut band_counts: [usize; 3] = [0, 0, 0];

    let mut z = qz0;
    while z <= qz1 {
        let mut x = qx0;
        while x <= qx1 {
            let mut top_here = i32::MIN;
            let mut top_id = 0u16;
            for y in qy0..=qy1 {
                let id = world.get_id(x, y, z);
                if id == 0 {
                    continue;
                }
                let vis = match world.palette.id_to_vis.get(id as usize) {
                    Some(v) => v,
                    None => continue,
                };
                if vis.is_water {
                    continue;
                }
                non_air += 1;
                ox0 = ox0.min(x);
                oy0 = oy0.min(y);
                oz0 = oz0.min(z);
                ox1 = ox1.max(x);
                oy1 = oy1.max(y);
                oz1 = oz1.max(z);
                if y > top_here {
                    top_here = y;
                    top_id = id;
                }
                let b = vis.base_name.as_str();
                if matches!(b, "grass_block" | "dirt" | "coarse_dirt" | "podzol" | "sand" | "red_sand" | "gravel" | "stone" | "deepslate" | "bedrock") {
                    ter_rgb_sum[0] += vis.rgb[0] as f64;
                    ter_rgb_sum[1] += vis.rgb[1] as f64;
                    ter_rgb_sum[2] += vis.rgb[2] as f64;
                    ter_cnt += 1;
                } else {
                    non_terrain_blocks += 1;
                    bld_rgb_sum[0] += vis.rgb[0] as f64;
                    bld_rgb_sum[1] += vis.rgb[1] as f64;
                    bld_rgb_sum[2] += vis.rgb[2] as f64;
                }
            }
            if top_here > i32::MIN {
                top_y_map.insert((x, z), (top_here, top_id));
            }
            x += stride;
        }
        z += stride;
    }

    if non_air == 0 {
        return Err("No non-air blocks found in query bounds for audit_macro".into());
    }

    let w = (ox1 - ox0 + 1).max(1);
    let h = (oy1 - oy0 + 1).max(1);
    let d = (oz1 - oz0 + 1).max(1);

    // 1. Vertical Tripartite Analysis (Base 20% / Shaft 60% / Crown 20%)
    let y_base_end = oy0 + ((h as f32 * 0.22).round() as i32).max(2);
    let y_shaft_end = oy0 + ((h as f32 * 0.80).round() as i32).max(y_base_end + 2);
    let mut z2 = oz0;
    while z2 <= oz1 {
        let mut x2 = ox0;
        while x2 <= ox1 {
            for y in oy0..=oy1 {
                let id = world.get_id(x2, y, z2);
                if id == 0 {
                    continue;
                }
                let band = if y < y_base_end { 0 } else if y < y_shaft_end { 1 } else { 2 };
                *band_mats[band].entry(id).or_insert(0) += 1;
                band_counts[band] += 1;
            }
            x2 += stride;
        }
        z2 += stride;
    }

    let top_set = |m: &HashMap<u16, usize>| -> HashSet<u16> {
        let mut v: Vec<(u16, usize)> = m.iter().map(|(&k, &c)| (k, c)).collect();
        v.sort_by_key(|b| std::cmp::Reverse(b.1));
        v.into_iter().take(4).map(|(k, _)| k).collect()
    };
    let s_base = top_set(&band_mats[0]);
    let s_shaft = top_set(&band_mats[1]);
    let s_crown = top_set(&band_mats[2]);
    let jaccard = |a: &HashSet<u16>, b: &HashSet<u16>| -> f32 {
        let uni = a.union(b).count();
        if uni == 0 { 1.0 } else { a.intersection(b).count() as f32 / uni as f32 }
    };
    let sim_bs = jaccard(&s_base, &s_shaft);
    let sim_sc = jaccard(&s_shaft, &s_crown);
    let has_tripartite = h < 18 || sim_bs < 0.85 || sim_sc < 0.85;

    // 2. 4-Facade Relief-to-Width Ratio (v1.0.10 Podium-Aware!) & Bay Repetition Monotony Check
    // Tall monumental podium buildings (e.g. Ming Drum Towers / City Gates / Classical Podium Temples)
    // feature an authentic clean battered masonry base under a richly articulated upper superstructure.
    // Probing BOTH the full wall band AND the upper superstructure band (`y >= oy0 + 34% * h`) prevents
    // false `SHALLOW_MACRO_RELIEF` penalties on 2M-block human masterpieces with monumental brick bases!
    let scan_y0 = oy0 + (h / 8).max(1);
    let scan_y1 = (oy0 + (h * 72) / 100).max(scan_y0 + 2).min(oy1);
    let upper_y0 = oy0 + (h * 34) / 100;
    let upper_y1 = (oy0 + (h * 84) / 100).max(upper_y0 + 2).min(oy1);
    let mut facade_reports: Vec<Value> = Vec::new();
    let mut shallow_facades: Vec<String> = Vec::new();
    let mut monotonous_facades: Vec<String> = Vec::new();

    for &(side_name, along_x, start_outer, dir_in) in &[
        ("north_-z", true, oz0, 1i32),
        ("south_+z", true, oz1, -1i32),
        ("west_-x", false, ox0, 1i32),
        ("east_+x", false, ox1, -1i32),
    ] {
        let f_width = if along_x { w } else { d };
        let max_probe = (if along_x { d } else { w }).min(24);
        let mut depths: Vec<i32> = Vec::new();
        let mut upper_depths: Vec<i32> = Vec::new();
        let mut col_sigs: Vec<u64> = Vec::new();

        let (u0, u1) = if along_x { (ox0, ox1) } else { (oz0, oz1) };
        for u in u0..=u1 {
            let mut col_h: u64 = 1469598103934665603;
            let mut y = scan_y0;
            while y <= scan_y1 {
                let mut found_d = -1i32;
                let mut found_id = 0u16;
                for step in 0..max_probe {
                    let p = start_outer + step * dir_in;
                    let (wx, wz) = if along_x { (u, p) } else { (p, u) };
                    let id = world.get_id(wx, y, wz);
                    if id != 0 {
                        found_d = step;
                        found_id = id;
                        break;
                    }
                }
                if found_d >= 0 {
                    depths.push(found_d);
                }
                col_h ^= ((found_d.max(0) as u64) << 16) ^ (found_id as u64);
                col_h = col_h.wrapping_mul(1099511628211);
                y += 2;
            }
            if h >= 36 {
                let mut yu = upper_y0;
                while yu <= upper_y1 {
                    for step in 0..max_probe {
                        let p = start_outer + step * dir_in;
                        let (wx, wz) = if along_x { (u, p) } else { (p, u) };
                        if world.get_id(wx, yu, wz) != 0 {
                            upper_depths.push(step);
                            break;
                        }
                    }
                    yu += 3;
                }
            }
            col_sigs.push(col_h);
        }

        // Compute 10th-to-90th percentile relief depth span (immune to single outlier spikes!)
        let pct_span = |mut v: Vec<i32>| -> (f32, f32) {
            if v.len() >= 10 {
                v.sort_unstable();
                let p10 = v[v.len() / 10];
                let p90 = v[(v.len() * 90) / 100];
                let sp = (p90 - p10) as f32;
                (sp, (sp / (f_width as f32).max(1.0)) * 100.0)
            } else {
                (0.0, 0.0)
            }
        };
        let (full_sp, full_pct) = pct_span(depths);
        let (up_sp, up_pct) = pct_span(upper_depths);
        let (relief_span, relief_ratio_pct) = if up_sp > full_sp {
            (up_sp, up_pct)
        } else {
            (full_sp, full_pct)
        };

        // Detect longest consecutive periodic repetition of 2..4-block tile slices
        let mut max_repeat_runs = 1usize;
        let mut best_period = 0usize;
        if col_sigs.len() >= 16 {
            for period in 2..=4usize {
                let mut run = 1usize;
                let mut i = period;
                while i < col_sigs.len() {
                    if col_sigs[i] == col_sigs[i - period] {
                        run += 1;
                    } else {
                        let cycles = run / period;
                        if cycles > max_repeat_runs {
                            max_repeat_runs = cycles;
                            best_period = period;
                        }
                        run = 1;
                    }
                    i += 1;
                }
                let cycles = run / period;
                if cycles > max_repeat_runs {
                    max_repeat_runs = cycles;
                    best_period = period;
                }
            }
        }

        let mut flags: Vec<&'static str> = Vec::new();
        if f_width >= 30 && (relief_span < 2.0 || relief_ratio_pct < 3.5) {
            flags.push("SHALLOW_MACRO_RELIEF");
            shallow_facades.push(side_name.to_string());
        }
        if f_width >= 28 && max_repeat_runs >= 7 {
            flags.push("MONOTONOUS_WALL_GRID");
            monotonous_facades.push(side_name.to_string());
        }

        facade_reports.push(json!({
            "side": side_name,
            "width": f_width,
            "relief_span_p90_p10": (relief_span * 10.0).round() / 10.0,
            "relief_to_width_pct": (relief_ratio_pct * 10.0).round() / 10.0,
            "max_identical_tile_repeats": max_repeat_runs,
            "dominant_tile_period": best_period,
            "flags": flags
        }));
    }

    // 3. Fifth Facade (Top-Down Roof) Richness & Skyline Complexity
    let mut top_y_hist: HashMap<i32, usize> = HashMap::new();
    let mut top_mat_set: HashSet<u16> = HashSet::new();
    let roof_y_thresh = oy0 + (h * 45) / 100;
    let mut roof_cells = 0usize;
    for &(ty, tid) in top_y_map.values() {
        if ty >= roof_y_thresh {
            *top_y_hist.entry(ty).or_insert(0) += 1;
            top_mat_set.insert(tid);
            roof_cells += 1;
        }
    }
    let dominant_plane_pct = if roof_cells > 0 {
        let mx = top_y_hist.values().copied().max().unwrap_or(0);
        ((mx as f64 / roof_cells as f64) * 1000.0).round() / 10.0
    } else {
        100.0
    };
    let distinct_roof_tiers = top_y_hist.len();
    let flat_fifth_facade = roof_cells >= 80 && dominant_plane_pct > 75.0 && distinct_roof_tiers <= 3;

    // 4. Negative-Space Void Ratio inside occupied bbox
    let sampled_vol = ((w / stride).max(1) as f64) * ((d / stride).max(1) as f64) * (h as f64);
    let void_ratio_pct = (((1.0 - (non_air as f64 / sampled_vol.max(1.0))).clamp(0.0, 1.0)) * 1000.0).round() / 10.0;

    // 5. CIELAB Figure-Ground ΔE Color Contrast vs Surrounding Terrain
    let delta_e = if non_terrain_blocks > 0 && ter_cnt > 0 {
        let br = [
            (bld_rgb_sum[0] / (non_terrain_blocks as f64 * 255.0)) as f32,
            (bld_rgb_sum[1] / (non_terrain_blocks as f64 * 255.0)) as f32,
            (bld_rgb_sum[2] / (non_terrain_blocks as f64 * 255.0)) as f32,
        ];
        let tr = [
            (ter_rgb_sum[0] / (ter_cnt as f64 * 255.0)) as f32,
            (ter_rgb_sum[1] / (ter_cnt as f64 * 255.0)) as f32,
            (ter_rgb_sum[2] / (ter_cnt as f64 * 255.0)) as f32,
        ];
        let lb = rgb_to_lab(br);
        let lt = rgb_to_lab(tr);
        let de = ((lb[0] - lt[0]).powi(2) + (lb[1] - lt[1]).powi(2) + (lb[2] - lt[2]).powi(2)).sqrt();
        Some(((de * 10.0).round() / 10.0) as f64)
    } else {
        None
    };

    // Score (0..100) + Actionable Macro Fixes
    let mut score: i32 = 100;
    let mut fixes: Vec<Value> = Vec::new();
    if !shallow_facades.is_empty() {
        score -= (shallow_facades.len() as i32 * 10).min(28);
        fixes.push(json!({
            "severity": "error",
            "code": "SHALLOW_MACRO_RELIEF",
            "detail": format!("Wide facade(s) {:?} have shallow relief (<3.5% of width or <2 blocks) — rebuild with 4..7-block Giant-Order pilasters, recessed arches & projecting cornices", shallow_facades),
            "suggested_tool": "ouranix_build_structure(kind='cga_facade', relief_depth=5)"
        }));
    }
    if !has_tripartite {
        score -= 14;
        fixes.push(json!({
            "severity": "warn",
            "code": "MISSING_TRIPARTITE_HIERARCHY",
            "detail": format!("Tall volume (h={}) lacks distinct Base/Shaft/Crown stratification (base-shaft sim={:.2}, shaft-crown sim={:.2})", h, sim_bs, sim_sc),
            "suggested_tool": "ouranix_build_structure(kind='cga_facade') + ouranix_replace_blocks(macro_painting=true)"
        }));
    }
    if !monotonous_facades.is_empty() {
        score -= (monotonous_facades.len() as i32 * 8).min(20);
        fixes.push(json!({
            "severity": "warn",
            "code": "MONOTONOUS_WALL_GRID",
            "detail": format!("Facade(s) {:?} repeat an identical 2..4-block tile >=7 times in a row — break rhythm with A-B-C-B-A bays, focal portal, or corner pavilions", monotonous_facades),
            "suggested_tool": "ouranix_build_structure(kind='cga_facade', bay_rhythm='abcba')"
        }));
    }
    if flat_fifth_facade {
        score -= 14;
        fixes.push(json!({
            "severity": "warn",
            "code": "FLAT_FIFTH_FACADE",
            "detail": format!("{:.1}% of roof area lies on a single flat plane ({} height tiers) — add multi-wing intersecting pitched/curved roofs, dormers, towers, or stepped roof gardens", dominant_plane_pct, distinct_roof_tiers),
            "suggested_tool": "ouranix_build_structure(kind='multi_wing_roof', dormer_every=10)"
        }));
    }
    if let Some(de) = delta_e
        && de < 12.0 {
            score -= 8;
            fixes.push(json!({
                "severity": "warn",
                "code": "LOW_FIGURE_GROUND_CONTRAST",
                "detail": format!("Building-vs-terrain CIELAB contrast ΔE={:.1} (<12.0) — silhouette blends into terrain; strengthen contrast or dark cornice trim", de),
                "suggested_tool": "ouranix_replace_blocks(gradient_mode='baked_ao', macro_painting=true)"
            }));
        }
    if void_ratio_pct < 18.0 && w.max(d) >= 24 {
        score -= 8;
        fixes.push(json!({
            "severity": "warn",
            "code": "OVER_SOLID_BLOCK_MASS",
            "detail": format!("Void ratio is only {:.1}% — add open courtyards, recessed loggias, arched porticos, or stepped setbacks for spatial breathing room", void_ratio_pct),
            "suggested_tool": "ouranix_build_structure(kind='macro_massing')"
        }));
    }

    // 6. v1.0.10 Auto-Embedded Airtightness / Leak Audit (`audit_enclosure`)!
    // Prevents ANY leaky macro build (open roof holes, dome/roof pinholes, eave gaps, wall-ceiling slits)
    // from falsely passing 1-shot or scoring S!
    let include_enclosure = args.get("include_enclosure").and_then(|v| v.as_bool()).unwrap_or(true);
    let enclosure_opt = if include_enclosure {
        crate::enclosure::run_enclosure_audit(world, &json!({ "bounds": [ox0, oy0, oz0, ox1, oy1, oz1] })).ok()
    } else {
        None
    };
    let mut has_critical_enclosure_leak = false;
    if let Some(ref enc) = enclosure_opt {
        let roof_open = enc.get("roof_open_holes").and_then(|v| v.as_u64()).unwrap_or(0);
        let roof_pin = enc.get("roof_pinhole_leaks").and_then(|v| v.as_u64()).unwrap_or(0);
        let eave_gap = enc.get("eave_overhang_gaps").and_then(|v| v.as_u64()).unwrap_or(0);
        let wall_seam = enc.get("wall_ceiling_seams").and_then(|v| v.as_u64()).unwrap_or(0);
        let crit_leaks = roof_open + roof_pin + eave_gap + wall_seam;
        if crit_leaks > 0 {
            has_critical_enclosure_leak = true;
            let pen = (10 + (crit_leaks as i32) / 10).min(28);
            score -= pen;
            if let Some(efixes) = enc.get("fixes").and_then(|v| v.as_array()) {
                for ef in efixes {
                    fixes.push(ef.clone());
                }
            }
        }
    }

    // 7. 3D Coplanar Interior/Exterior Flat-Wall Panel Scan (catches blank flat walls INSIDE large cities/clusters!)
    let flat_wall_panels = detect_flat_blank_wall_panels(world, [ox0, oy0, oz0, ox1, oy1, oz1]);
    let flat_panel_cnt = flat_wall_panels["panel_count"].as_u64().unwrap_or(0);
    if flat_panel_cnt > 0 {
        score -= (8 + (flat_panel_cnt as i32) * 3).min(22);
        let worst = &flat_wall_panels["panels"][0];
        fixes.push(json!({
            "severity": "error",
            "code": "FLAT_BLANK_WALL_PANEL",
            "count": flat_panel_cnt,
            "worst_panel": worst,
            "sample_coords": flat_wall_panels["sample_coords"],
            "detail": format!(
                "Detected {} dead-flat unadorned exterior wall slab(s) (worst: {}x{} '{}' facing {} at {}) with ZERO 3D protrusion/trim — add projecting pilasters/buttresses, horizontal belt courses, framed recessed openings, or focal portals on every visible facade!",
                flat_panel_cnt,
                worst["width"].as_i64().unwrap_or(0),
                worst["height"].as_i64().unwrap_or(0),
                worst["dominant_block"].as_str().unwrap_or("wall"),
                worst["facing"].as_str().unwrap_or("unknown"),
                worst["center"]
            ),
            "suggested_tool": "ouranix_build_structure(kind='cga_facade') or ouranix_set_blocks (add d=+1 pilasters, belt courses & framed windows)"
        }));
    }

    // 8. Large Architectural Cluster Regularity & Orientation-Entropy Audit!
    let allow_orthogonal = args
        .get("allow_orthogonal_grid")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let cluster_regularity = analyze_cluster_regularity(world, [ox0, oy0, oz0, ox1, oy1, oz1], allow_orthogonal);
    if cluster_regularity["rigid_cluster_grid"].as_bool().unwrap_or(false) {
        score -= 14;
        fixes.push(json!({
            "severity": "warn",
            "code": "RIGID_CLUSTER_GRID",
            "building_count": cluster_regularity["building_count"],
            "orientation_entropy": cluster_regularity["orientation_entropy"],
            "oblique_edge_pct": cluster_regularity["oblique_edge_pct"],
            "detail": format!(
                "Large architectural cluster ({} buildings across {}x{}) is rigidly locked to 0°/90° orthogonal grid (orientation_entropy={:.2}, oblique_edges={:.1}%, rotated_buildings=0) — rotate secondary/accent buildings by varied yaw angles (±15°/22.5°/30°/45° via `ouranix_build_rotated` or `macro_massing(yaw=...)`), stagger setbacks, or curve street axes via `urban_parcel_fabric` to increase spatial entropy!",
                cluster_regularity["building_count"].as_u64().unwrap_or(0),
                w,
                d,
                cluster_regularity["orientation_entropy"].as_f64().unwrap_or(0.0),
                cluster_regularity["oblique_edge_pct"].as_f64().unwrap_or(0.0)
            ),
            "suggested_tool": "ouranix_build_rotated(kind='rotate_bounds'|'pitched_hall', yaw=22.5|30|-25) or ouranix_build_structure(kind='macro_massing', wings=[{..., yaw: 25}])"
        }));
    }
    if cluster_regularity["cloned_cluster_masses"].as_bool().unwrap_or(false) {
        score -= 10;
        fixes.push(json!({
            "severity": "warn",
            "code": "CLONED_CLUSTER_MASSES",
            "clone_mass_pct": cluster_regularity["clone_mass_pct"],
            "height_cv": cluster_regularity["height_cv"],
            "detail": format!(
                "{:.0}% of buildings in the cluster have near-identical box dimensions & uniform height (height_cv={:.2}) — break repetition by varying footprint proportions, roof pitch/axis, story counts, and orientation angles!",
                cluster_regularity["clone_mass_pct"].as_f64().unwrap_or(0.0),
                cluster_regularity["height_cv"].as_f64().unwrap_or(0.0)
            ),
            "suggested_tool": "ouranix_build_structure(kind='urban_parcel_fabric') + ouranix_build_rotated"
        }));
    }

    if has_critical_enclosure_leak {
        // Hard cap: a build with real airtightness leaks MUST NEVER score Grade S (>=90) or pass as airtight!
        score = score.min(82);
    }
    score = score.clamp(0, 100);
    let grade = match score {
        90..=100 => "S",
        80..=89 => "A",
        65..=79 => "B",
        50..=64 => "C",
        _ => "D",
    };

    Ok(json!({
        "mode": "audit_macro",
        "bounds": [ox0, oy0, oz0, ox1, oy1, oz1],
        "dimensions": [w, h, d],
        "stride": stride,
        "macro_score": score,
        "macro_grade": grade,
        "enclosure_passed": !has_critical_enclosure_leak,
        "vertical_tripartite": {
            "passed": has_tripartite,
            "base_shaft_similarity": (sim_bs * 100.0).round() / 100.0,
            "shaft_crown_similarity": (sim_sc * 100.0).round() / 100.0,
            "band_y_splits": [oy0, y_base_end, y_shaft_end, oy1]
        },
        "fifth_facade": {
            "passed": !flat_fifth_facade,
            "dominant_plane_pct": dominant_plane_pct,
            "distinct_roof_tiers": distinct_roof_tiers,
            "roof_material_variety": top_mat_set.len()
        },
        "void_ratio_pct": void_ratio_pct,
        "figure_ground_delta_e": delta_e,
        "macro_facades": facade_reports,
        "flat_wall_panels": flat_wall_panels,
        "cluster_regularity": cluster_regularity,
        "enclosure_audit": enclosure_opt,
        "fixes": fixes
    }))
}

