use super::airtight::{
    is_bark_wood, is_opaque_cube, is_roof_top_decor_skip, is_terrain_or_foliage,
    is_tree_canopy_context, run_enclosure_audit,
};
use super::east_asian_roof::ChineseEraProfile;
use super::{j_bool, j_i32, j_str};
use crate::world::World;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

// ============================================================================
// Canonical Odd-Bay Deduplicated Chinese Column Grid Builder (`chinese_column_grid`)
// ============================================================================

/// Build a strictly axis-aligned, odd-bay, deduplicated Chinese Timber Column Network (`柱网`),
/// with optional stale-column pre-cleanup (`clear_stale_columns=true`), Song/Tang `生起` corner rise,
/// `减柱造` explicit column omission, `抱厦` shared-axis wings (zero double-column collisions!),
/// carved `覆盆柱础` stone bases, and continuous `阑额 / 额枋` lintel beams!
pub fn build_chinese_column_grid(world: &mut World, args: &Value) -> Value {
    let cx = j_i32(args, "cx", 0);
    let cz = j_i32(args, "cz", 0);
    let y_floor = j_i32(args, "y_floor", j_i32(args, "y", 64));
    let col_height = j_i32(args, "col_height", j_i32(args, "height", 10)).clamp(4, 32);
    let era_name = j_str(args, "era_profile", j_str(args, "era", "song_jin"));
    let era = ChineseEraProfile::from_name(era_name);

    let radius_mode = j_i32(args, "radius_mode", 1).clamp(0, 2); // 0=1x1, 1=3x3 cross/octagonal, 2=3x3 monumental
    let min_spacing = j_i32(args, "min_spacing", if radius_mode == 0 { 3 } else { 5 }).clamp(3, 12);
    let clear_stale = j_bool(args, "clear_stale_columns", true);
    let perimeter_only = j_bool(args, "perimeter_only", false);
    let add_lintels = j_bool(args, "add_lintels", true);
    let add_shengqi = j_bool(
        args,
        "shengqi_rise",
        matches!(
            era.name,
            "tang_liao" | "song_jin" | "yuan" | "vernacular_shanxi"
        ),
    );

    let col_block = j_str(args, "column", "stripped_mangrove_wood");
    let base_block = j_str(args, "column_base", "polished_andesite");
    let base_slab_block = j_str(args, "column_base_slab", "polished_andesite_slab");
    let beam_block = j_str(args, "beam", "mangrove_planks");
    let lintel_accent = j_str(args, "lintel_accent", "dark_prismarine");

    // 1. Parse or synthesize canonical symmetric ODD-BAY `x_axes` & `z_axes`!
    let parse_axes = |k: &str| -> Option<Vec<i32>> {
        args.get(k)
            .and_then(|v| v.as_array())
            .map(|a| {
                let mut xs: Vec<i32> = a
                    .iter()
                    .filter_map(|x| x.as_i64().map(|n| n as i32))
                    .collect();
                xs.sort_unstable();
                xs.dedup();
                xs
            })
            .filter(|v| v.len() >= 2)
    };

    let x_axes: Vec<i32> = parse_axes("x_axes").unwrap_or_else(|| {
        let mut bays_x = j_i32(args, "bays_x", 5).clamp(3, 11);
        if bays_x % 2 == 0 {
            bays_x += 1; // Enforce authentic Chinese odd-bay symmetry!
        }
        let ming_w = j_i32(args, "mingjian_w", 8).clamp(4, 24);
        let ci_w = j_i32(args, "cijian_w", (ming_w - 2).max(4)).clamp(4, 20);
        let shao_w = j_i32(args, "shaojian_w", (ci_w - 1).max(4)).clamp(3, 18);
        let half_bays = (bays_x - 1) / 2;
        let mut xs = vec![cx - ming_w / 2, cx + ming_w / 2];
        let mut pos_r = cx + ming_w / 2;
        let mut pos_l = cx - ming_w / 2;
        for b in 0..half_bays {
            let step = if b == 0 { ci_w } else { shao_w };
            pos_r += step;
            pos_l -= step;
            xs.push(pos_l);
            xs.push(pos_r);
        }
        xs.sort_unstable();
        xs.dedup();
        xs
    });

    let z_axes: Vec<i32> = parse_axes("z_axes").unwrap_or_else(|| {
        let bays_z = j_i32(args, "bays_z", 3).clamp(2, 9);
        let depth_step = j_i32(args, "bay_depth", 7).clamp(4, 20);
        let total = bays_z * depth_step;
        let z0 = cz - total / 2;
        (0..=bays_z).map(|i| z0 + i * depth_step).collect()
    });

    let x_min = *x_axes.first().unwrap_or(&cx);
    let x_max = *x_axes.last().unwrap_or(&cx);
    let z_min = *z_axes.first().unwrap_or(&cz);
    let z_max = *z_axes.last().unwrap_or(&cz);

    // Parse explicit `减柱造` omit list
    let mut omit_set: HashSet<(i32, i32)> = HashSet::new();
    if let Some(arr) = args.get("jianzhu_omit").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(pair) = item.as_array()
                && pair.len() >= 2
                && let (Some(ox), Some(oz)) = (pair[0].as_i64(), pair[1].as_i64())
            {
                omit_set.insert((ox as i32, oz as i32));
            }
        }
    }

    // 2. Collect candidate canonical column points (main hall + optional shared-axis `抱厦` wings)
    //    and deduplicate strictly by `min_spacing` so NO two columns EVER collide!
    let mut candidates: Vec<(i32, i32, bool)> = Vec::new(); // (x, z, is_outer)
    for &x in &x_axes {
        for &z in &z_axes {
            let is_outer = x == x_min || x == x_max || z == z_min || z == z_max;
            if perimeter_only && !is_outer {
                continue;
            }
            if omit_set.contains(&(x, z)) {
                continue;
            }
            candidates.push((x, z, is_outer));
        }
    }

    // Optional `baosha_wings` sharing canonical grid coordinates
    if let Some(wings) = args.get("baosha_wings").and_then(|v| v.as_array()) {
        for w in wings {
            let wxs: Vec<i32> = w
                .get("x_axes")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_i64().map(|n| n as i32))
                        .collect()
                })
                .unwrap_or_default();
            let wzs: Vec<i32> = w
                .get("z_axes")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_i64().map(|n| n as i32))
                        .collect()
                })
                .unwrap_or_default();
            for &wx in &wxs {
                for &wz in &wzs {
                    if !omit_set.contains(&(wx, wz)) {
                        candidates.push((wx, wz, true));
                    }
                }
            }
        }
    }

    let mut placed_cols: Vec<(i32, i32, bool)> = Vec::new();
    let mut deduplicated = 0usize;
    let mut gx0 = x_min;
    let mut gx1 = x_max;
    let mut gz0 = z_min;
    let mut gz1 = z_max;

    for (x, z, is_outer) in candidates {
        let too_close = placed_cols.iter().any(|&(px, pz, _)| {
            let dx = (px - x) as f32;
            let dz = (pz - z) as f32;
            (dx * dx + dz * dz).sqrt() < (min_spacing as f32 - 0.1)
        });
        if too_close {
            deduplicated += 1;
            continue;
        }
        gx0 = gx0.min(x);
        gx1 = gx1.max(x);
        gz0 = gz0.min(z);
        gz1 = gz1.max(z);
        placed_cols.push((x, z, is_outer));
    }

    // 3. Optional Stale-Column Pre-Cleanup (`clear_stale_columns=true`):
    //    Removes leftover column-block residues from earlier iterations inside the column band!
    let col_id = world.palette.get_or_insert(col_block);
    let col_base_name = world.palette.vis(col_id).base_name.clone();
    let mut stale_cleared = 0usize;
    if clear_stale {
        let pad = if radius_mode == 0 { 1 } else { 2 };
        for y in (y_floor + 1)..=(y_floor + col_height + 2) {
            for z in (gz0 - pad)..=(gz1 + pad) {
                for x in (gx0 - pad)..=(gx1 + pad) {
                    let cur = world.get_id(x, y, z);
                    if cur != 0 && world.palette.vis(cur).base_name == col_base_name {
                        world.set_id(x, y, z, 0);
                        stale_cleared += 1;
                    }
                }
            }
        }
    }

    // 4. Place Grounded Columns (`柱础` + `柱身` + `生起` corner rise)
    let base_id = world.palette.get_or_insert(base_block);
    let base_slab_id = world
        .palette
        .get_or_insert(&format!("{}[type=bottom]", base_slab_block));
    let beam_id = world.palette.get_or_insert(beam_block);
    let accent_id = world.palette.get_or_insert(lintel_accent);

    for &(px, pz, is_outer) in &placed_cols {
        let is_corner = is_outer && (px == x_min || px == x_max) && (pz == z_min || pz == z_max);
        let rise = if add_shengqi && is_corner { 1 } else { 0 };
        let y_base = y_floor + 1;
        let y_top = y_floor + col_height + rise;

        // Carved `覆盆柱础` stone column base
        if radius_mode == 0 {
            world.set_id(px, y_base, pz, base_id);
        } else {
            for dx in -1i32..=1i32 {
                for dz in -1i32..=1i32 {
                    let id = if dx.abs() == 1 && dz.abs() == 1 {
                        base_slab_id
                    } else {
                        base_id
                    };
                    world.set_id(px + dx, y_base, pz + dz, id);
                }
            }
        }

        // Column shaft
        for y in (y_base + 1)..=y_top {
            if radius_mode == 0 {
                world.set_id(px, y, pz, col_id);
            } else {
                for dx in -1i32..=1i32 {
                    for dz in -1i32..=1i32 {
                        let md = dx.abs() + dz.abs();
                        if (radius_mode == 1 && md <= 1) || (radius_mode == 2 && md <= 2) {
                            world.set_id(px + dx, y, pz + dz, col_id);
                        }
                    }
                }
            }
        }
    }

    // 5. Continuous `阑额 / 额枋` & interior `大梁 / 顺梁` timber frame tying EVERY column cleanly together!
    let mut lintel_voxels = 0usize;
    if add_lintels {
        // Place timber beams cleanly ATOP the column capitals (`y_floor + col_height + 1`) + painted fascia below!
        let y_beam_top = y_floor + col_height + 1;
        let y_beam_sub = y_floor + col_height;
        // Outer perimeter `阑额 / 额枋`
        for &z in &[z_min, z_max] {
            for x in x_min..=x_max {
                world.set_id(x, y_beam_top, z, beam_id);
                if world.get_id(x, y_beam_sub, z) == 0 {
                    world.set_id(x, y_beam_sub, z, accent_id);
                }
                lintel_voxels += 2;
            }
        }
        for &x in &[x_min, x_max] {
            for z in z_min..=z_max {
                world.set_id(x, y_beam_top, z, beam_id);
                if world.get_id(x, y_beam_sub, z) == 0 {
                    world.set_id(x, y_beam_sub, z, accent_id);
                }
                lintel_voxels += 2;
            }
        }
        // Interior cross-beams (`内槽大梁 / 顺梁`) connecting interior `金柱` across X and Z axes!
        if !perimeter_only {
            for &x in &x_axes {
                if x == x_min || x == x_max {
                    continue;
                }
                let has_col_on_x = placed_cols
                    .iter()
                    .any(|&(px, pz, _)| px == x && pz > z_min && pz < z_max);
                if has_col_on_x {
                    for z in z_min..=z_max {
                        world.set_id(x, y_beam_top, z, beam_id);
                        lintel_voxels += 1;
                    }
                }
            }
            for &z in &z_axes {
                if z == z_min || z == z_max {
                    continue;
                }
                let has_col_on_z = placed_cols
                    .iter()
                    .any(|&(px, pz, _)| pz == z && px > x_min && px < x_max);
                if has_col_on_z {
                    for x in x_min..=x_max {
                        world.set_id(x, y_beam_top, z, beam_id);
                        lintel_voxels += 1;
                    }
                }
            }
        }
    }

    let bays_x_count = x_axes.len().saturating_sub(1);
    let bays_z_count = z_axes.len().saturating_sub(1);
    let center_x = (x_min + x_max) / 2;
    let center_axis_clear = !placed_cols
        .iter()
        .any(|&(x, z, _)| (x - center_x).abs() <= 1 && (z == z_min || z == z_max));

    json!({
        "ok": true,
        "kind": "chinese_column_grid",
        "era_profile": era.name,
        "x_axes": x_axes,
        "z_axes": z_axes,
        "bays_x": bays_x_count,
        "bays_z": bays_z_count,
        "odd_bay_verified": bays_x_count % 2 == 1,
        "center_axis_clear": center_axis_clear,
        "columns_placed": placed_cols.len(),
        "deduplicated_collisions": deduplicated,
        "stale_blocks_cleared": stale_cleared,
        "lintel_voxels": lintel_voxels,
        "dougong_recommended_height": ((col_height as f32) * era.dougong_col_ratio).round() as i32
    })
}

// ============================================================================
// Specialized Chinese Architecture Tectonic Auditor (`mode = "audit_chinese"`)
// ============================================================================

#[inline]
fn lab_delta_e(world: &World, id_a: u16, id_b: u16) -> f32 {
    let ra = world.palette.vis(id_a).rgb;
    let rb = world.palette.vis(id_b).rgb;
    let la = crate::color_gradient::rgb_to_lab([
        ra[0] as f32 / 255.0,
        ra[1] as f32 / 255.0,
        ra[2] as f32 / 255.0,
    ]);
    let lb = crate::color_gradient::rgb_to_lab([
        rb[0] as f32 / 255.0,
        rb[1] as f32 / 255.0,
        rb[2] as f32 / 255.0,
    ]);
    let dl = la[0] - lb[0];
    let da = la[1] - lb[1];
    let db = la[2] - lb[2];
    (dl * dl + da * da + db * db).sqrt()
}

#[inline]
fn is_timber_or_column_mat(world: &World, id: u16) -> bool {
    if id == 0 {
        return false;
    }
    let bn = world.palette.vis(id).base_name.as_str();
    bn.ends_with("_log")
        || bn.ends_with("_wood")
        || bn.ends_with("_stem")
        || bn.ends_with("_pillar")
        || bn == "red_terracotta"
        || bn == "mangrove_planks"
        || bn == "dark_oak_planks"
        || bn == "spruce_planks"
        || bn == "crimson_planks"
}

#[inline]
fn is_timber_rafter_mat(world: &World, id: u16) -> bool {
    if id == 0 {
        return false;
    }
    let vis = world.palette.vis(id);
    let bn = vis.base_name.as_str();
    bn.ends_with("_log")
        || bn.ends_with("_wood")
        || bn.ends_with("_planks")
        || bn.ends_with("_slab")
        || bn.ends_with("_stairs")
        || bn.ends_with("_trapdoor")
        || bn.ends_with("_fence")
        || bn.ends_with("_fence_gate")
        || bn.contains("campfire")
        || bn.contains("quartz")
}

/// Comprehensive Chinese Classical Architecture Tectonic Auditor (`ouranix_inspect_region(mode="audit_chinese")`).
///
/// Audits all 4 critical Chinese-architecture craft pillars + airtightness in 1 call:
/// 1. `ROOF_COLOR_NOISE_ZEBRA`: Catches flat-level high-contrast dark/light color mixing inside the
///    main roof field (excluding valid `剪边` eave borders & ridges) pretending to be 3D light/shadow.
/// 2. `MISSING_WANGBAN_SHEATHING` & `MISSING_EAVE_RAFTERS`: Verifies continuous opaque `望板`
///    backing under roof tiles AND rhythmic `檐椽/飞椽` timber carpentry along eave undersides.
/// 3. `UNNATURAL_FEIYAN_CURVE`: Measures roof concavity (`举折反宇`), rise-to-span ratio (`举高比`
///    mapped across Tang/Song/Yuan/Ming-Qing/Jiangnan dynasties), eave smoothness (kinks), and
///    horizontal `冲出` flare consistency.
/// 4. `MESSY_COLUMN_GRID`: Clusters vertical column shafts to catch crowded duplicate columns
///    (`dist <= 4`), off-axis uncleaned stray pillars, and unsupported/floating stub columns!
pub fn run_chinese_audit(world: &World, args: &Value) -> Result<Value, String> {
    let q = crate::text_vision::resolve_query_bounds(world, args)?;
    let [qx0, qy0, qz0, qx1, qy1, qz1] = q;

    // 1. Tight architectural bounds + top heightmap
    let mut ox0 = i32::MAX;
    let mut oy0 = i32::MAX;
    let mut oz0 = i32::MAX;
    let mut ox1 = i32::MIN;
    let mut oy1 = i32::MIN;
    let mut oz1 = i32::MIN;
    let mut top_any: HashMap<(i32, i32), (i32, u16)> = HashMap::new();

    for z in qz0..=qz1 {
        for x in qx0..=qx1 {
            let mut best_y = i32::MIN;
            let mut best_id = 0u16;
            for y in qy0..=qy1 {
                let id = world.get_id(x, y, z);
                if id == 0
                    || is_terrain_or_foliage(world, id)
                    || (is_bark_wood(world, id) && is_tree_canopy_context(world, x, y, z))
                {
                    continue;
                }
                ox0 = ox0.min(x);
                oy0 = oy0.min(y);
                oz0 = oz0.min(z);
                ox1 = ox1.max(x);
                oy1 = oy1.max(y);
                oz1 = oz1.max(z);
                if y > best_y {
                    best_y = y;
                    best_id = id;
                }
            }
            if best_y > i32::MIN {
                top_any.insert((x, z), (best_y, best_id));
            }
        }
    }

    if top_any.is_empty() {
        return Err("No architectural blocks found in bounds for audit_chinese".into());
    }

    let w = (ox1 - ox0 + 1).max(1);
    let h = (oy1 - oy0 + 1).max(1);
    let d = (oz1 - oz0 + 1).max(1);
    let roof_y_min = oy0 + ((h as f32) * 0.42).floor() as i32;

    // Identify roof columns (above roof_y_min, excluding thin freestanding 1-block decorations)
    let mut roof_cols: HashMap<(i32, i32), (i32, u16)> = HashMap::new();
    for (&(x, z), &(ty, id)) in &top_any {
        let bn_ch = world.palette.vis(id).base_name.as_str();
        if ty >= roof_y_min
            && !is_roof_top_decor_skip(world, id)
            && !bn_ch.ends_with("_trapdoor")
            && !bn_ch.ends_with("_door")
            && !bn_ch.contains("glass")
        {
            roof_cols.insert((x, z), (ty, id));
        }
    }

    // Distance inward from outer roof perimeter (up to 6 blocks) via BFS so we cleanly separate
    // outer `剪边` eave trim (ed <= 3) from interior roof tile field (ed >= 4)!
    let mut eave_dist: HashMap<(i32, i32), i32> = HashMap::new();
    let mut bfs_q: std::collections::VecDeque<(i32, i32)> = std::collections::VecDeque::new();
    for &(x, z) in roof_cols.keys() {
        let is_edge = [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .iter()
            .any(|&(dx, dz)| !roof_cols.contains_key(&(x + dx, z + dz)));
        if is_edge {
            eave_dist.insert((x, z), 0);
            bfs_q.push_back((x, z));
        }
    }
    while let Some((x, z)) = bfs_q.pop_front() {
        let cur_d = eave_dist[&(x, z)];
        if cur_d >= 6 {
            continue;
        }
        for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let nk = (x + dx, z + dz);
            if roof_cols.contains_key(&nk) && !eave_dist.contains_key(&nk) {
                eave_dist.insert(nk, cur_d + 1);
                bfs_q.push_back(nk);
            }
        }
    }

    // ---- CHECK 1: ROOF_COLOR_NOISE_ZEBRA (铺瓦深浅混贴伪造空间光影) ----
    let mut flat_pairs = 0usize;
    let mut flat_zebra_pairs = 0usize;
    let mut geom_rib_pairs = 0usize;
    let mut zebra_samples: Vec<[i32; 3]> = Vec::new();

    for (&(x, z), &(ty, id)) in &roof_cols {
        let ed = eave_dist.get(&(x, z)).copied().unwrap_or(6);
        if ed < 3 {
            continue; // Exclude legitimate outer `剪边` trim border!
        }
        // Exclude true elevated main/hip ridge crest blocks (higher_nbs == 0 AND drops off on at least 1 side!)
        let mut higher_nbs = 0;
        let mut lower_nbs = 0;
        for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
            if let Some(&(ny, _)) = roof_cols.get(&(x + dx, z + dz)) {
                if ny > ty {
                    higher_nbs += 1;
                } else if ny < ty {
                    lower_nbs += 1;
                }
            }
        }
        if higher_nbs == 0 && lower_nbs >= 1 {
            continue; // Genuine ridge crest
        }

        let sh_a = world.palette.vis(id).shape;
        for &(dx, dz) in &[(1, 0), (0, 1)] {
            let nk = (x + dx, z + dz);
            let Some(&(ny, nid)) = roof_cols.get(&nk) else {
                continue;
            };
            let ned = eave_dist.get(&nk).copied().unwrap_or(6);
            if ned < 3 {
                continue;
            }
            let sh_b = world.palette.vis(nid).shape;
            let de = lab_delta_e(world, id, nid);
            let same_elevation = ty == ny && sh_a == sh_b;
            let geom_relief = (ty - ny).abs() == 1 || (ty == ny && sh_a != sh_b);
            if same_elevation {
                flat_pairs += 1;
                if de >= 15.0 {
                    flat_zebra_pairs += 1;
                    if zebra_samples.len() < 10 {
                        zebra_samples.push([x, ty, z]);
                    }
                }
            } else if geom_relief && de < 15.0 {
                geom_rib_pairs += 1;
            }
        }
    }
    let total_field_pairs = flat_pairs + geom_rib_pairs;
    let flat_zebra_ratio = if total_field_pairs > 0 {
        flat_zebra_pairs as f32 / total_field_pairs as f32
    } else {
        0.0
    };

    // ---- CHECK 2: MISSING_WANGBAN_SHEATHING & MISSING_EAVE_RAFTERS (望板与椽子严谨性) ----
    let mut field_cells = 0usize;
    let mut wangban_backed = 0usize;
    let mut missing_wangban_samples: Vec<[i32; 3]> = Vec::new();

    let mut eave_cells = 0usize;
    let mut eave_rafter_hits = 0usize;
    let mut eave_rafter_gaps = 0usize;
    let mut missing_rafter_samples: Vec<[i32; 3]> = Vec::new();

    for (&(x, z), &(ty, _id)) in &roof_cols {
        let ed = eave_dist.get(&(x, z)).copied().unwrap_or(6);
        if ed >= 2 {
            field_cells += 1;
            let below1 = world.get_id(x, ty - 1, z);
            if is_opaque_cube(world, below1) {
                wangban_backed += 1;
            } else if missing_wangban_samples.len() < 8 {
                missing_wangban_samples.push([x, ty - 1, z]);
            }
        }
        if (1..=4).contains(&ed) {
            eave_cells += 1;
            // Check beneath sheathing (ty-2 or ty-3) for timber rafter/beam articulation!
            let b1 = world.get_id(x, ty - 1, z);
            let b2 = world.get_id(x, ty - 2, z);
            let b3 = world.get_id(x, ty - 3, z);
            let has_timber_below = (is_opaque_cube(world, b1) && is_timber_rafter_mat(world, b2))
                || (is_opaque_cube(world, b2) && is_timber_rafter_mat(world, b3));
            if has_timber_below {
                eave_rafter_hits += 1;
            } else if b2 == 0 && is_opaque_cube(world, b1) {
                // Deliberate air gap between spaced rafters (`椽碗空当`) directly under solid `望板`!
                eave_rafter_gaps += 1;
            } else if missing_rafter_samples.len() < 8 {
                missing_rafter_samples.push([x, ty - 2, z]);
            }
        }
    }
    let wangban_pct = if field_cells > 0 {
        (wangban_backed as f32 / field_cells as f32) * 100.0
    } else {
        100.0
    };
    let rafter_coverage_pct = if eave_cells > 0 {
        (eave_rafter_hits as f32 / eave_cells as f32) * 100.0
    } else {
        100.0
    };
    let rafter_rhythm_ok =
        rafter_coverage_pct >= 22.0 && (eave_rafter_gaps > 0 || rafter_coverage_pct >= 38.0);

    // ---- CHECK 3: UNNATURAL_FEIYAN_CURVE (举折曲率、举高比与翼角顺滑度) ----
    let mut rx0 = i32::MAX;
    let mut rx1 = i32::MIN;
    let mut rz0 = i32::MAX;
    let mut rz1 = i32::MIN;
    let mut ry_min = i32::MAX;
    let mut ry_max = i32::MIN;
    for (&(x, z), &(ty, _)) in &roof_cols {
        rx0 = rx0.min(x);
        rx1 = rx1.max(x);
        rz0 = rz0.min(z);
        rz1 = rz1.max(z);
        ry_min = ry_min.min(ty);
        ry_max = ry_max.max(ty);
    }
    let roof_w = (rx1 - rx0 + 1).max(1);
    let roof_d = (rz1 - rz0 + 1).max(1);
    let roof_span = roof_w.min(roof_d).max(1) as f32;
    let roof_rise = (ry_max - ry_min).max(1) as f32;
    let rise_to_span = roof_rise / roof_span;

    // Sample midpoint concavity along central cross-section perpendicular to longer roof axis
    let rcx = (rx0 + rx1) / 2;
    let rcz = (rz0 + rz1) / 2;
    let mut sec_pts: Vec<(f32, f32)> = Vec::new();
    if roof_w >= roof_d {
        for z in rcz..=rz1 {
            if let Some(&(ty, _)) = roof_cols.get(&(rcx, z)) {
                sec_pts.push(((rz1 - z) as f32 / (rz1 - rcz).max(1) as f32, ty as f32));
            }
        }
    } else {
        for x in rcx..=rx1 {
            if let Some(&(ty, _)) = roof_cols.get(&(x, rcz)) {
                sec_pts.push(((rx1 - x) as f32 / (rx1 - rcx).max(1) as f32, ty as f32));
            }
        }
    }
    let mut concavity = 0.05f32;
    if sec_pts.len() >= 6 {
        let y_e = sec_pts
            .iter()
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|p| p.1)
            .unwrap_or(ry_min as f32);
        let y_r = sec_pts
            .iter()
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|p| p.1)
            .unwrap_or(ry_max as f32);
        let span_y = (y_r - y_e).max(1.0);
        if let Some(mid) = sec_pts
            .iter()
            .min_by(|a, b| (a.0 - 0.5).abs().total_cmp(&(b.0 - 0.5).abs()))
        {
            let h_mid_norm = (mid.1 - y_e) / span_y;
            concavity = 0.5 - h_mid_norm; // > 0 means authentic concave `举折反宇`!
        }
    }

    // Measure outer eave smoothness (max 2nd-difference kink along south/north perimeter edge!)
    let mut eave_ys: Vec<(i32, i32)> = roof_cols
        .iter()
        .filter(|(k, _)| {
            eave_dist.get(*k).copied().unwrap_or(9) == 0 && (k.1 == rz1 || k.1 == rz1 - 1)
        })
        .map(|(&(x, _), &(ty, _))| (x, ty))
        .collect();
    eave_ys.sort_unstable_by_key(|p| p.0);
    eave_ys.dedup_by_key(|p| p.0);
    let mut max_eave_kink = 0i32;
    let mut kink_coord: Option<[i32; 3]> = None;
    for win in eave_ys.windows(3) {
        if win[1].0 - win[0].0 == 1 && win[2].0 - win[1].0 == 1 {
            let d2 = (win[2].1 - 2 * win[1].1 + win[0].1).abs();
            if d2 > max_eave_kink {
                max_eave_kink = d2;
                kink_coord = Some([win[1].0, win[1].1, rz1]);
            }
        }
    }

    let closest_dynasty = if rise_to_span < 0.255 {
        "tang_liao (唐辽低平舒展 0.22~0.255)"
    } else if rise_to_span <= 0.325 {
        "song_jin / jiangnan (宋金《营造法式》/江南 0.255~0.325)"
    } else if rise_to_span <= 0.43 {
        "ming_qing_official / shanxi (明清《工程做法》/晋陕重楼 0.33~0.43)"
    } else {
        "steep_tower_or_exaggerated (>0.43 偏陡)"
    };

    // ---- CHECK 4: MESSY_COLUMN_GRID (柱网混乱、重叠挤柱与未删干净残柱检测) ----
    let (col_y_lo, col_y_hi) =
        if let Some(arr) = args.get("column_y_range").and_then(|v| v.as_array()) {
            if arr.len() >= 2 {
                (
                    arr[0].as_i64().unwrap_or((oy0 + 2) as i64) as i32,
                    arr[1].as_i64().unwrap_or((oy0 + 10) as i64) as i32,
                )
            } else {
                (
                    oy0 + ((h as f32) * 0.14).floor() as i32,
                    oy0 + ((h as f32) * 0.38).ceil() as i32,
                )
            }
        } else {
            (
                oy0 + ((h as f32) * 0.14).floor().max(2.0) as i32,
                (oy0 + ((h as f32) * 0.38).ceil().max(7.0) as i32).min(oy1 - 2),
            )
        };
    let band_h = (col_y_hi - col_y_lo + 1).max(3);

    // Find vertical timber/column cells occupying >= 70% of the story column band
    let mut col_cells: HashSet<(i32, i32)> = HashSet::new();
    for z in oz0..=oz1 {
        for x in ox0..=ox1 {
            let mut hits = 0i32;
            for y in col_y_lo..=col_y_hi {
                if is_timber_or_column_mat(world, world.get_id(x, y, z)) {
                    hits += 1;
                }
            }
            if hits * 10 >= band_h * 7 {
                col_cells.insert((x, z));
            }
        }
    }

    // Connected components of column cells -> keep compact pillar shafts (area <= 16, bounding box <= 4x4)
    // so long solid timber walls are NOT misclassified as columns!
    let mut visited_c: HashSet<(i32, i32)> = HashSet::new();
    struct DetectedCol {
        cx: i32,
        cz: i32,
        y_bot: i32,
        floating_base: bool,
        unsupported_top: bool,
    }
    let mut detected_cols: Vec<DetectedCol> = Vec::new();
    for &(sx, sz) in &col_cells {
        if !visited_c.insert((sx, sz)) {
            continue;
        }
        let mut comp = vec![(sx, sz)];
        let mut q_c = std::collections::VecDeque::new();
        q_c.push_back((sx, sz));
        let (mut cx0, mut cx1, mut cz0, mut cz1) = (sx, sx, sz, sz);
        while let Some((px, pz)) = q_c.pop_front() {
            for dx in -1..=1 {
                for dz in -1..=1 {
                    if dx == 0 && dz == 0 {
                        continue;
                    }
                    let nk = (px + dx, pz + dz);
                    if col_cells.contains(&nk) && visited_c.insert(nk) {
                        cx0 = cx0.min(nk.0);
                        cx1 = cx1.max(nk.0);
                        cz0 = cz0.min(nk.1);
                        cz1 = cz1.max(nk.1);
                        comp.push(nk);
                        q_c.push_back(nk);
                    }
                }
            }
        }
        let cw = cx1 - cx0 + 1;
        let cd = cz1 - cz0 + 1;
        if comp.len() <= 16 && cw <= 4 && cd <= 4 {
            let ccx = (cx0 + cx1) / 2;
            let ccz = (cz0 + cz1) / 2;
            // Trace full vertical extent of this pillar shaft
            let mut yb = col_y_lo;
            while yb > oy0
                && world.get_id(ccx, yb - 1, ccz) != 0
                && is_timber_or_column_mat(world, world.get_id(ccx, yb - 1, ccz))
            {
                yb -= 1;
            }
            let mut yt = col_y_hi;
            while yt < oy1
                && world.get_id(ccx, yt + 1, ccz) != 0
                && is_timber_or_column_mat(world, world.get_id(ccx, yt + 1, ccz))
            {
                yt += 1;
            }
            let floating_base = yb > oy0 && world.get_id(ccx, yb - 1, ccz) == 0;
            let mut top_supported = false;
            for dx in -1..=1 {
                for dz in -1..=1 {
                    if world.get_id(ccx + dx, yt + 1, ccz + dz) != 0 {
                        top_supported = true;
                    }
                }
            }
            // Also supported if `yt` itself joins into a horizontal tie-beam/lintel extending laterally past the shaft!
            if !top_supported {
                for &(dx, dz) in &[(2, 0), (-2, 0), (0, 2), (0, -2)] {
                    if world.get_id(ccx + dx, yt, ccz + dz) != 0
                        || world.get_id(ccx + dx, yt - 1, ccz + dz) != 0
                    {
                        top_supported = true;
                        break;
                    }
                }
            }
            detected_cols.push(DetectedCol {
                cx: ccx,
                cz: ccz,
                y_bot: yb,
                floating_base,
                unsupported_top: !top_supported,
            });
        }
    }

    // Cluster dominant X and Z grid axes (axes shared by >= 2 columns within ±1 block)
    let cluster_axes = |vals: &[i32]| -> Vec<i32> {
        let mut sorted = vals.to_vec();
        sorted.sort_unstable();
        let mut axes = Vec::new();
        let mut i = 0;
        while i < sorted.len() {
            let mut j = i + 1;
            let mut sum = sorted[i];
            while j < sorted.len() && (sorted[j] - sorted[i]).abs() <= 1 {
                sum += sorted[j];
                j += 1;
            }
            let cnt = j - i;
            if cnt >= 2 {
                axes.push((sum as f32 / cnt as f32).round() as i32);
            }
            i = j;
        }
        axes
    };
    let all_cx: Vec<i32> = detected_cols.iter().map(|c| c.cx).collect();
    let all_cz: Vec<i32> = detected_cols.iter().map(|c| c.cz).collect();
    let dom_x_axes = cluster_axes(&all_cx);
    let dom_z_axes = cluster_axes(&all_cz);

    let mut crowded_pairs: Vec<Value> = Vec::new();
    for i in 0..detected_cols.len() {
        for j in (i + 1)..detected_cols.len() {
            let a = &detected_cols[i];
            let b = &detected_cols[j];
            let dist = (((a.cx - b.cx).pow(2) + (a.cz - b.cz).pow(2)) as f32).sqrt();
            if dist <= 4.2 {
                crowded_pairs.push(json!({
                    "col_a": [a.cx, a.y_bot, a.cz],
                    "col_b": [b.cx, b.y_bot, b.cz],
                    "distance": (dist * 10.0).round() / 10.0
                }));
            }
        }
    }

    let mut off_axis_strays: Vec<[i32; 3]> = Vec::new();
    let mut orphan_stubs: Vec<[i32; 3]> = Vec::new();
    for c in &detected_cols {
        if c.floating_base || c.unsupported_top {
            orphan_stubs.push([c.cx, c.y_bot, c.cz]);
        }
        if dom_x_axes.len() >= 2 && dom_z_axes.len() >= 2 {
            let on_x = dom_x_axes.iter().any(|&ax| (c.cx - ax).abs() <= 1);
            let on_z = dom_z_axes.iter().any(|&az| (c.cz - az).abs() <= 1);
            if !on_x && !on_z {
                off_axis_strays.push([c.cx, c.y_bot, c.cz]);
            }
        }
    }

    // ---- CHECK 5: Embed Airtightness (`audit_enclosure`) Summary ----
    let enc_opt =
        run_enclosure_audit(world, &json!({ "bounds": [ox0, oy0, oz0, ox1, oy1, oz1] })).ok();
    let enc_leaks = enc_opt
        .as_ref()
        .and_then(|e| e["total_leaks"].as_u64())
        .unwrap_or(0);

    // ---- Score (0..100) & Actionable Chinese Tectonic Fixes ----
    let mut score = 100i32;
    let mut fixes: Vec<Value> = Vec::new();

    if total_field_pairs >= 20 && flat_zebra_pairs >= 16 && flat_zebra_ratio > 0.16 {
        let pen = (12 + (flat_zebra_ratio * 30.0) as i32).min(28);
        score -= pen;
        fixes.push(json!({
            "severity": "error",
            "code": "ROOF_COLOR_NOISE_ZEBRA",
            "flat_zebra_ratio_pct": (flat_zebra_ratio * 1000.0).round() / 10.0,
            "detail": format!("{:.1}% of same-height roof-field tiles mix high-contrast dark/light blocks (ΔE>=15) to fake lighting! Use ONE unified tile material + physical 3D geometric `筒瓦/板瓦` height relief (`tile_mode='geometric_rib'`), keeping color contrast strictly on structural `剪边`/ridges.", flat_zebra_ratio * 100.0),
            "sample_coords": zebra_samples,
            "suggested_tool": "ouranix_build_structure(kind='east_asian_roof', tile_mode='geometric_rib', rib_relief=0.45)"
        }));
    }

    // v1.1.1 Scale-Aware Carpentry Check: `roof_span` is measured eave-tip-to-eave-tip (including ~4-6 blocks of corner wing flare!),
    // so core small pavilions/minju (`rx <= 8`, tip-to-tip `<= 21`) are praised for thin sleek eaves rather than bullied into heavy rafters!
    let scale_tier = if roof_span <= 21.0 {
        "small_thin_eave"
    } else if roof_span <= 34.0 {
        "medium_single_rafter"
    } else {
        "large_five_layer"
    };
    let wangban_min_pct = if scale_tier == "small_thin_eave" {
        60.0
    } else {
        92.0
    };

    if field_cells >= 20 && wangban_pct < wangban_min_pct {
        score -= (14 + ((wangban_min_pct - wangban_pct) * 0.4) as i32).min(26);
        fixes.push(json!({
            "severity": "error",
            "code": "MISSING_WANGBAN_SHEATHING",
            "wangban_coverage_pct": (wangban_pct * 10.0).round() / 10.0,
            "detail": format!("Only {:.1}% of roof tiles have continuous opaque `望板` sheathing directly underneath (min {:.0}% for `{}`) — seal interior roof underside to prevent leaks/see-through without thickening outer eave tips.", wangban_pct, wangban_min_pct, scale_tier),
            "sample_coords": missing_wangban_samples,
            "suggested_tool": "ouranix_resolve_world(auto_seal_roof=true)"
        }));
    }

    if scale_tier != "small_thin_eave" && eave_cells >= 16 && !rafter_rhythm_ok {
        score -= 14;
        fixes.push(json!({
            "severity": "warn",
            "code": "MISSING_EAVE_RAFTERS",
            "rafter_coverage_pct": (rafter_coverage_pct * 10.0).round() / 10.0,
            "detail": format!("Eave underside lacks rhythmic timber `檐椽` rafter articulation beneath `望板` ({:.1}% timber articulation, {} rafter gaps) for `{}` scale — consider single rafters for medium halls or double rafters for monumental halls.", rafter_coverage_pct, eave_rafter_gaps, scale_tier),
            "sample_coords": missing_rafter_samples,
            "suggested_tool": if scale_tier == "large_five_layer" {
                "ouranix_build_structure(kind='east_asian_roof', rafter_structure=true, double_rafter=true)"
            } else {
                "ouranix_build_structure(kind='east_asian_roof', rafter_structure=true, double_rafter=false)"
            }
        }));
    }

    let curve_unnatural = (sec_pts.len() >= 6 && concavity < 0.015)
        || max_eave_kink >= 3
        || rise_to_span < 0.16
        || rise_to_span > 0.62;
    if curve_unnatural {
        score -= 14;
        fixes.push(json!({
            "severity": "warn",
            "code": "UNNATURAL_FEIYAN_CURVE",
            "rise_to_span_ratio": (rise_to_span * 1000.0).round() / 1000.0,
            "concavity_ratio": (concavity * 1000.0).round() / 1000.0,
            "max_eave_kink": max_eave_kink,
            "closest_dynasty": closest_dynasty,
            "detail": format!("Roof curve deviates from authentic Chinese concave `举折/举架` smoothness (concavity={:.3}, max_eave_kink={}, H/span={:.3}) — use `era_profile` (`tang_liao`|`song_jin`|`yuan`|`ming_qing_official`|`jiangnan_southern`|`vernacular_shanxi`) with C² purlin spline!", concavity, max_eave_kink, rise_to_span),
            "sample_coord": kink_coord,
            "suggested_tool": "ouranix_build_structure(kind='east_asian_roof', era_profile='song_jin'|'ming_qing_official'|'tang_liao'|'jiangnan_southern')"
        }));
    }

    let messy_col_issues = crowded_pairs.len() + off_axis_strays.len() + orphan_stubs.len();
    if messy_col_issues > 0 {
        score -= (8 + messy_col_issues as i32 * 4).min(26);
        fixes.push(json!({
            "severity": "error",
            "code": "MESSY_COLUMN_GRID",
            "crowded_duplicate_pairs": crowded_pairs.len(),
            "off_axis_strays": off_axis_strays.len(),
            "orphan_or_floating_stubs": orphan_stubs.len(),
            "detail": format!("Detected {} column-grid defect(s): {} crowded/double columns (dist<=4.2), {} off-axis stray columns, {} floating/unsupported stub columns — clean stale columns before re-placing canonical odd-bay axes!", messy_col_issues, crowded_pairs.len(), off_axis_strays.len(), orphan_stubs.len()),
            "samples": {
                "crowded_pairs": crowded_pairs.iter().take(6).collect::<Vec<_>>(),
                "off_axis_strays": off_axis_strays.iter().take(6).collect::<Vec<_>>(),
                "orphan_stubs": orphan_stubs.iter().take(6).collect::<Vec<_>>()
            },
            "suggested_tool": "ouranix_build_structure(kind='chinese_column_grid', clear_stale_columns=true)"
        }));
    }

    let enc_crit = enc_opt
        .as_ref()
        .and_then(|e| e["critical_leaks"].as_u64())
        .unwrap_or(enc_leaks);
    if enc_crit > 0 {
        score -= (6 + (enc_crit as i32) / 10).min(18);
        if let Some(efixes) = enc_opt.as_ref().and_then(|e| e["fixes"].as_array()) {
            for ef in efixes {
                fixes.push(ef.clone());
            }
        }
    }

    score = score.clamp(0, 100);
    let grade = match score {
        92..=100 => "S",
        80..=91 => "A",
        65..=79 => "B",
        50..=64 => "C",
        _ => "D",
    };

    Ok(json!({
        "mode": "audit_chinese",
        "bounds": [ox0, oy0, oz0, ox1, oy1, oz1],
        "dimensions": [w, h, d],
        "chinese_score": score,
        "chinese_grade": grade,
        "passed": score >= 85 && fixes.iter().all(|f| f["severity"] != "error"),
        "roof_tiling": {
            "flat_pairs_checked": flat_pairs,
            "flat_zebra_pairs": flat_zebra_pairs,
            "flat_zebra_ratio_pct": (flat_zebra_ratio * 1000.0).round() / 10.0,
            "geometric_rib_pairs": geom_rib_pairs
        },
        "roof_carpentry": {
            "scale_tier": scale_tier,
            "roof_span": roof_span,
            "wangban_coverage_pct": (wangban_pct * 10.0).round() / 10.0,
            "eave_rafter_coverage_pct": (rafter_coverage_pct * 10.0).round() / 10.0,
            "eave_rafter_shadow_gaps": eave_rafter_gaps,
            "rafter_rhythm_ok": if scale_tier == "small_thin_eave" { true } else { rafter_rhythm_ok }
        },
        "feiyan_curve": {
            "rise_to_span_ratio": (rise_to_span * 1000.0).round() / 1000.0,
            "closest_dynasty_proportion": closest_dynasty,
            "concavity_ratio": (concavity * 1000.0).round() / 1000.0,
            "max_eave_kink": max_eave_kink,
            "curve_natural": !curve_unnatural
        },
        "column_grid": {
            "column_band_y": [col_y_lo, col_y_hi],
            "columns_detected": detected_cols.len(),
            "dominant_x_axes": dom_x_axes,
            "dominant_z_axes": dom_z_axes,
            "crowded_duplicate_pairs": crowded_pairs.len(),
            "off_axis_strays": off_axis_strays.len(),
            "orphan_or_floating_stubs": orphan_stubs.len(),
            "clean": messy_col_issues == 0
        },
        "enclosure_summary": enc_opt.as_ref().map(|e| json!({
            "enclosure_score": e["enclosure_score"],
            "enclosure_grade": e["enclosure_grade"],
            "critical_leaks": e["critical_leaks"],
            "total_leaks": e["total_leaks"]
        })),
        "enclosure_audit": enc_opt,
        "fixes": fixes
    }))
}
