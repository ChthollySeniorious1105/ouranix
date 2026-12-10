use super::heuristics::*;
use super::ledger::*;
use super::*;

/// Structural Integrity Linter & Contract Gate (`ouranix_inspect_region(mode="audit_craft")`).
/// Returns objective `PASS | FIXABLE | FAIL`, defect budget, and repairable defect codes by default
/// (heuristic benchmark `structural_score` is omitted unless `OURANIX_BENCHMARK_SCORING=1`).
pub fn run_craft_audit(world: &World, args: &Value) -> Result<Value, String> {
    run_craft_audit_with_options(world, args, benchmark_scoring_enabled())
}

/// Offline benchmark / regression harness entry point that explicitly includes `structural_score`.
/// Never exposed as an MCP tool parameter.
pub fn run_craft_audit_for_bench(world: &World, args: &Value) -> Result<Value, String> {
    run_craft_audit_with_options(world, args, true)
}

pub fn run_craft_audit_with_options(
    world: &World,
    args: &Value,
    include_benchmark_score: bool,
) -> Result<Value, String> {
    let explicit_bounds: Option<[i32; 6]> =
        args.get("bounds").and_then(|v| v.as_array()).and_then(|a| {
            if a.len() == 6 {
                Some([
                    a[0].as_i64()? as i32,
                    a[1].as_i64()? as i32,
                    a[2].as_i64()? as i32,
                    a[3].as_i64()? as i32,
                    a[4].as_i64()? as i32,
                    a[5].as_i64()? as i32,
                ])
            } else {
                None
            }
        });

    // When `bounds` is omitted AND architectural transactions were recorded (`world.arch_edit_bounds`),
    // auto-scope the audit to the built architecture (+10 XZ site collar for nearby trees/paths/lights)
    // so surrounding 2M+ mountain/wilderness terrain is NEVER misclassified as a giant building!
    let arch_scope = world.arch_edit_bounds;
    let q = if let Some(b) = explicit_bounds {
        [
            b[0].min(b[3]),
            b[1].min(b[4]),
            b[2].min(b[5]),
            b[0].max(b[3]),
            b[1].max(b[4]),
            b[2].max(b[5]),
        ]
    } else if let Some(ab) = arch_scope {
        let occ = world.occupied_bounds().unwrap_or(ab);
        [
            (ab[0] - 10).max(occ[0]),
            (ab[1] - 4).max(occ[1]),
            (ab[2] - 10).max(occ[2]),
            (ab[3] + 10).min(occ[3]),
            (ab[4] + 6).min(occ[4]),
            (ab[5] + 10).min(occ[5]),
        ]
    } else {
        crate::text_vision::resolve_query_bounds(world, args)?
    };
    let [qx0, qy0, qz0, qx1, qy1, qz1] = q;

    let info = world.info();
    if info.non_air_blocks == 0 {
        let empty_def = json!({
            "code": "EMPTY_WORLD",
            "severity": "fail",
            "blocking": true,
            "message": "World is empty (0 non-air blocks). Start by sculpting terrain or grounding a site, then build your planned architecture."
        });
        let blocking = vec![empty_def.clone()];
        let mut out = json!({
            "mode": "audit_craft",
            "scoring_model": if include_benchmark_score { "structural_gate_plus_bench_regression" } else { "structural_gate_only" },
            "verdict": "FAIL",
            "export_allowed": false,
            "defect_budget": build_defect_budget(&blocking, &[]),
            "blocking_defects": blocking,
            "advisories": [],
            "defects": [empty_def],
        });
        if include_benchmark_score {
            out["structural_score"] = json!(0.0);
        }
        return Ok(out);
    }

    let span_x = (qx1 - qx0 + 1).max(1);
    let span_z = (qz1 - qz0 + 1).max(1);
    let stride = if span_x.max(span_z) > 160 { 2 } else { 1 };

    let mut arch_counts: HashMap<String, usize> = HashMap::new();
    let mut ground_counts: HashMap<String, usize> = HashMap::new();
    let mut arch_total = 0usize;
    let mut arch_subblock_total = 0usize;
    let mut ground_total = 0usize;
    let mut light_sources = 0usize;
    let mut foliage_blocks = 0usize;
    let mut arch_min = [i32::MAX; 3];
    let mut arch_max = [i32::MIN; 3];
    let mut facade_cells = 0usize;
    let mut sculpted_facade_cells = 0usize;
    let mut arch_col_tops: Vec<(i32, i32, i32)> = Vec::new();
    let mut overhang_cols = 0usize;
    let mut terrain_col_tops: Vec<i32> = Vec::new();

    let ground_y = estimate_local_ground_y(world, q, arch_scope);

    // Precompute per-column highest non-foliage block Y inside `[qx0..=qx1, qy0..=qy1, qz0..=qz1]`
    // via chunk/section iteration so `is_exterior_air` runs in O(1) instead of scanning up to `qy1`
    // for every exposed voxel x 4 directions x 3 steps!
    let mut top_non_foliage: HashMap<(i32, i32), i32> = HashMap::new();
    {
        let min_cx = qx0.div_euclid(16);
        let max_cx = qx1.div_euclid(16);
        let min_cz = qz0.div_euclid(16);
        let max_cz = qz1.div_euclid(16);
        let min_sy = qy0.div_euclid(16);
        let max_sy = qy1.div_euclid(16);
        for (&(cx, cz), col) in &world.chunks {
            if cx < min_cx || cx > max_cx || cz < min_cz || cz > max_cz || col.non_air == 0 {
                continue;
            }
            let bx = cx * 16;
            let bz = cz * 16;
            let lx0 = (qx0 - bx).clamp(0, 15) as usize;
            let lx1 = (qx1 - bx).clamp(0, 15) as usize;
            let lz0 = (qz0 - bz).clamp(0, 15) as usize;
            let lz1 = (qz1 - bz).clamp(0, 15) as usize;
            for (&sy, sec) in col.sections.range(min_sy..=max_sy) {
                if sec.non_air == 0 {
                    continue;
                }
                let by = sy * 16;
                let ly0 = (qy0 - by).clamp(0, 15) as usize;
                let ly1 = (qy1 - by).clamp(0, 15) as usize;
                for ly in ly0..=ly1 {
                    let y = by + ly as i32;
                    for lz in lz0..=lz1 {
                        let wz = bz + lz as i32;
                        for lx in lx0..=lx1 {
                            let bid = sec.get(lx, ly, lz);
                            if bid == 0
                                || is_foliage_or_nature(world.palette.vis(bid).base_name.as_str())
                            {
                                continue;
                            }
                            let wx = bx + lx as i32;
                            let e = top_non_foliage.entry((wx, wz)).or_insert(i32::MIN);
                            if y > *e {
                                *e = y;
                            }
                        }
                    }
                }
            }
        }
    }

    let is_exterior_air = |ax: i32, ay: i32, az: i32, dx: i32, dz: i32| -> bool {
        for step in 0..=2 {
            let sx = ax + dx * step;
            let sz = az + dz * step;
            if sx < qx0 || sx > qx1 || sz < qz0 || sz > qz1 {
                return true;
            }
            if step > 0 && world.get_id(sx, ay, sz) != 0 {
                break;
            }
            let blocked_above = top_non_foliage
                .get(&(sx, sz))
                .copied()
                .is_some_and(|ty| ty > ay);
            if !blocked_above {
                return true;
            }
        }
        false
    };

    let mut z = qz0;
    while z <= qz1 {
        let mut x = qx0;
        while x <= qx1 {
            let mut top_y = i32::MIN;
            let mut top_id = 0u16;
            let mut col_arch_top = i32::MIN;
            let mut col_has_overhang = false;
            for y in qy0..=qy1 {
                let id = world.get_id(x, y, z);
                if id == 0 {
                    continue;
                }
                top_y = y;
                top_id = id;
                if y <= ground_y {
                    continue;
                }
                let vis = world.palette.vis(id);
                let bn = vis.base_name.as_str();
                if is_light_block(bn) {
                    light_sources += 1;
                }
                // `bedrock` at/below `ground_y` is natural world floor, but `bedrock` placed on
                // elevated architecture (`y > ground_y`) must NOT be silently skipped as terrain.
                // Check terrain base BEFORE `is_botanical_tree_voxel` so hillside grass/dirt above `ground_y`
                // is never miscounted as planted foliage!
                if is_terrain_base(bn) && bn != "bedrock" {
                    continue;
                }
                if is_foliage_or_nature(bn)
                    || crate::craft_eval::is_botanical_tree_voxel(world, x, y, z, ground_y)
                {
                    foliage_blocks += 1;
                    continue;
                }
                // Never misclassify surrounding mountain rock strata (`stone`/`andesite`/`snow_block`/etc.)
                // outside `arch_edit_bounds`, OR buried soil/snow-capped hillside rock inside a sloped site, as architecture!
                if is_natural_rock_stratum(bn) {
                    let outside_arch = arch_scope.is_some_and(|ab| !in_bbox(x, y, z, ab));
                    if outside_arch || is_buried_hillside_rock(world, x, y, z, qy1) {
                        continue;
                    }
                }
                if y > col_arch_top {
                    col_arch_top = y;
                }
                if !col_has_overhang && y >= ground_y + 3 && world.get_id(x, y - 1, z) == 0 {
                    for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        if world.get_id(x + dx, y - 1, z + dz) == 0
                            && is_exterior_air(x + dx, y - 1, z + dz, dx, dz)
                        {
                            col_has_overhang = true;
                            break;
                        }
                    }
                }
                let exposed = world.get_id(x + 1, y, z) == 0
                    || world.get_id(x - 1, y, z) == 0
                    || world.get_id(x, y + 1, z) == 0
                    || world.get_id(x, y - 1, z) == 0
                    || world.get_id(x, y, z + 1) == 0
                    || world.get_id(x, y, z - 1) == 0;
                if !exposed {
                    continue;
                }
                arch_total += 1;
                if vis.shape != BlockShape::FullCube {
                    arch_subblock_total += 1;
                }
                *arch_counts.entry(bn.to_string()).or_insert(0) += 1;
                arch_min[0] = arch_min[0].min(x);
                arch_min[1] = arch_min[1].min(y);
                arch_min[2] = arch_min[2].min(z);
                arch_max[0] = arch_max[0].max(x);
                arch_max[1] = arch_max[1].max(y);
                arch_max[2] = arch_max[2].max(z);

                if y >= ground_y + 2 {
                    let mut ext_face = false;
                    let mut depth_variation = vis.shape != BlockShape::FullCube || vis.transparent;
                    for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        if world.get_id(x + dx, y, z + dz) == 0
                            && is_exterior_air(x + dx, y, z + dz, dx, dz)
                        {
                            ext_face = true;
                            let (tx, tz) = (-dz, dx);
                            let out_pos = world.get_id(x + dx + tx, y, z + dz + tz);
                            let out_neg = world.get_id(x + dx - tx, y, z + dz - tz);
                            let out_up = world.get_id(x + dx, y + 1, z + dz);
                            let out_dn = if y - 1 > ground_y + 1 {
                                world.get_id(x + dx, y - 1, z + dz)
                            } else {
                                0
                            };
                            let flush_pos = world.get_id(x + tx, y, z + tz);
                            let flush_neg = world.get_id(x - tx, y, z - tz);
                            if out_pos != 0
                                || out_neg != 0
                                || out_up != 0
                                || out_dn != 0
                                || (flush_pos == 0 && flush_neg == 0)
                            {
                                depth_variation = true;
                            }
                            if flush_pos != 0
                                && flush_pos != id
                                && world.palette.vis(flush_pos).shape != BlockShape::FullCube
                            {
                                depth_variation = true;
                            }
                            if flush_neg != 0
                                && flush_neg != id
                                && world.palette.vis(flush_neg).shape != BlockShape::FullCube
                            {
                                depth_variation = true;
                            }
                        }
                    }
                    if ext_face {
                        facade_cells += 1;
                        if depth_variation {
                            sculpted_facade_cells += 1;
                        }
                    }
                }
            }
            if col_arch_top > i32::MIN {
                arch_col_tops.push((x, z, col_arch_top));
                if col_has_overhang {
                    overhang_cols += 1;
                }
            } else if top_id != 0 {
                let tbn = world.palette.vis(top_id).base_name.as_str();
                if is_terrain_base(tbn) || is_natural_rock_stratum(tbn) {
                    terrain_col_tops.push(top_y);
                }
            }
            if top_id != 0 && top_y >= ground_y - 1 && top_y <= ground_y + 1 {
                let gbn = world.palette.vis(top_id).base_name.as_str();
                ground_total += 1;
                *ground_counts.entry(gbn.to_string()).or_insert(0) += 1;
            }
            x += stride;
        }
        z += stride;
    }

    let eff_bounds = if arch_min[0] <= arch_max[0] {
        [
            arch_min[0],
            arch_min[1],
            arch_min[2],
            arch_max[0],
            arch_max[1],
            arch_max[2],
        ]
    } else {
        q
    };

    // 1. Floating audit
    let mut snap_fl = world.clone_for_studio(false);
    let fl = op_inspect_region(
        &mut snap_fl,
        &json!({ "mode": "audit_floating", "bounds": q, "auto_remove_max_size": 0 }),
    )
    .map(|(v, _)| v)
    .unwrap_or_else(|_| json!({}));
    let floating_clusters = fl
        .get("floating_clusters")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let floating_voxels = fl
        .get("floating_voxels")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let attachment_violation_count = fl
        .get("attachment_violation_count")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let gravity_violations = fl
        .get("gravity_violations")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let max_floating_cluster = fl
        .get("clusters")
        .and_then(|v| v.as_array())
        .and_then(|arr| {
            arr.iter()
                .filter_map(|c| c.get("size").and_then(|s| s.as_u64()))
                .max()
        })
        .unwrap_or(0);
    let sample_float_pos = fl
        .get("clusters")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .and_then(|c| c.get("bbox"))
        .cloned();

    // 2. Enclosure leak audit (botanical-tree safe, zero silent-pass loopholes!)
    let enc_bounds = [
        eff_bounds[0],
        ground_y.max(eff_bounds[1] - 1),
        eff_bounds[2],
        eff_bounds[3],
        eff_bounds[4],
        eff_bounds[5],
    ];
    let enc_res = run_enclosure_audit(world, &json!({ "bounds": enc_bounds }));
    let enc = enc_res.as_ref().ok().cloned().unwrap_or_else(|| json!({}));
    let roof_open_holes = enc
        .get("roof_open_holes")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let roof_pinholes = enc
        .get("roof_pinhole_leaks")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let eave_gaps = enc
        .get("eave_overhang_gaps")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let wall_seams = enc
        .get("wall_ceiling_seams")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let enclosure_score = enc
        .get("enclosure_score")
        .and_then(|v| v.as_i64())
        .unwrap_or(100);
    let total_critical_leaks = roof_open_holes + roof_pinholes + eave_gaps + wall_seams;

    // 2b. Coplanar Flat-Wall Panel Scan & Multi-Building Cluster Regularity / Entropy Audit
    let flat_wall_panels = crate::macro_arch::detect_flat_blank_wall_panels(world, enc_bounds);
    let flat_panel_cnt = flat_wall_panels["panel_count"].as_u64().unwrap_or(0);
    let allow_orthogonal = args
        .get("allow_orthogonal_grid")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let cluster_regularity =
        crate::macro_arch::analyze_cluster_regularity(world, enc_bounds, allow_orthogonal);

    // 3. Relief & Material Diversity
    let relief_ratio = if facade_cells > 0 {
        sculpted_facade_cells as f64 / facade_cells as f64
    } else {
        0.0
    };
    let facade_relief_score = (relief_ratio * 100.0).round().clamp(0.0, 100.0) as i64;

    let (dom_arch_block, dom_arch_count) = arch_counts
        .iter()
        .max_by_key(|(_, c)| *c)
        .map(|(k, c)| (k.clone(), *c))
        .unwrap_or_else(|| ("none".to_string(), 0));
    let dominant_arch_ratio = if arch_total > 0 {
        dom_arch_count as f64 / arch_total as f64
    } else {
        1.0
    };
    let unique_arch_blocks = arch_counts.len();

    let (dom_ground_block, dom_ground_count) = ground_counts
        .iter()
        .max_by_key(|(_, c)| *c)
        .map(|(k, c)| (k.clone(), *c))
        .unwrap_or_else(|| ("none".to_string(), 0));
    let dominant_ground_ratio = if ground_total > 0 {
        dom_ground_count as f64 / ground_total as f64
    } else {
        0.0
    };
    let ground_is_monotone_stone = ground_total >= 120
        && dominant_ground_ratio > 0.78
        && matches!(
            dom_ground_block.as_str(),
            "cobblestone" | "stone" | "stone_bricks" | "gravel" | "andesite"
        );

    let surface_diversity_score = ((1.0 - dominant_arch_ratio).clamp(0.0, 0.75) / 0.55 * 70.0
        + (unique_arch_blocks.min(12) as f64 / 12.0) * 30.0)
        .round()
        .clamp(0.0, 100.0) as i64;

    // 3b. Liveliness / Silhouette Expressiveness & CIELAB Palette Harmony (ZERO hardcoded styles!)
    let arch_span_x = if arch_max[0] >= arch_min[0] {
        (arch_max[0] - arch_min[0] + 1).max(1)
    } else {
        1
    };
    let arch_span_y = if arch_max[1] >= arch_min[1] {
        (arch_max[1] - arch_min[1] + 1).max(1)
    } else {
        1
    };
    let arch_span_z = if arch_max[2] >= arch_min[2] {
        (arch_max[2] - arch_min[2] + 1).max(1)
    } else {
        1
    };
    let arch_span_xz = arch_span_x.max(arch_span_z);
    let arch_xz_cols = arch_col_tops.len();
    let footprint_boxiness = if arch_xz_cols > 0 {
        ((arch_xz_cols as f64 * (stride * stride) as f64)
            / (arch_span_x as f64 * arch_span_z as f64))
            .clamp(0.0, 1.0)
    } else {
        1.0
    };
    let overhang_and_void_pct = if arch_xz_cols > 0 {
        (overhang_cols as f64 / arch_xz_cols as f64) * 100.0
    } else {
        0.0
    };
    let subblock_sculpt_pct = if arch_total > 0 {
        (arch_subblock_total as f64 / arch_total as f64) * 100.0
    } else {
        0.0
    };

    // Cluster distinct roof/upper-mass skyline height tiers separated by >= 3 blocks
    let mut height_bins: HashMap<i32, usize> = HashMap::new();
    for &(_, _, ty) in &arch_col_tops {
        let rel = (ty - ground_y).max(0);
        *height_bins.entry(rel / 2).or_insert(0) += 1;
    }
    let min_bin_cols = (arch_xz_cols / 36).max(3);
    let mut sig_bins: Vec<i32> = height_bins
        .iter()
        .filter(|&(_, &cnt)| cnt >= min_bin_cols)
        .map(|(&b, _)| b * 2)
        .collect();
    sig_bins.sort_unstable();
    let mut tier_centers: Vec<i32> = Vec::new();
    for h_val in sig_bins {
        if tier_centers.last().is_none_or(|&prev| h_val - prev >= 3) {
            tier_centers.push(h_val);
        }
    }
    let silhouette_tiers = tier_centers.len().max(if arch_xz_cols > 0 { 1 } else { 0 });

    let palette_harmony =
        crate::color_gradient::audit_palette_harmony_lab(world, &arch_counts, arch_total);
    let harmony_clash = palette_harmony["harmony_clash"].as_bool().unwrap_or(false);

    // Detect if surrounding natural terrain surrounds and buries the build inside a pit/crater
    // (requires median + p75 elevation above the building base, so a scenic mountain on one side never false-fails!)
    terrain_col_tops.sort_unstable();
    let terrain_rim_p50 = if !terrain_col_tops.is_empty() {
        terrain_col_tops[terrain_col_tops.len() / 2]
    } else {
        ground_y
    };
    let terrain_rim_p75 = if !terrain_col_tops.is_empty() {
        terrain_col_tops[(terrain_col_tops.len() * 75 / 100).min(terrain_col_tops.len() - 1)]
    } else {
        ground_y
    };
    let terrain_rim_p90 = if !terrain_col_tops.is_empty() {
        terrain_col_tops[(terrain_col_tops.len() * 90 / 100).min(terrain_col_tops.len() - 1)]
    } else {
        ground_y
    };
    let terrain_occluding_build = terrain_col_tops.len() >= 40
        && arch_xz_cols >= 32
        && arch_min[1] < i32::MAX
        && terrain_rim_p50 > arch_min[1] + 6
        && terrain_rim_p75 > arch_min[1] + 8
        && terrain_rim_p90 > arch_min[1] + (arch_span_y * 40 / 100);

    // Compact 3-panel ASCII visual sight (Top-Down Footprint + Front X-Y Skyline + Side Z-Y Skyline)
    let silhouette_ascii = build_compact_silhouette_ascii(world, eff_bounds, ground_y);

    // Anti-gaming coherence analysis: penalize chaotic 3x3 isolated stair/slab spam & broken material continuity
    let (chaotic_subblock_pct, material_continuity_pct, liveliness_spam_penalty) =
        analyze_liveliness_coherence(world, eff_bounds, ground_y, stride);
    let subblock_coherence_factor =
        (1.0 - ((chaotic_subblock_pct - 25.0).max(0.0) / 60.0)).clamp(0.15, 1.0);

    let liveliness_score: i64 = (((silhouette_tiers.min(4) as f64 / 4.0) * 28.0)
        + (((1.0 - footprint_boxiness).clamp(0.0, 0.60) / 0.45).min(1.0) * 22.0)
        + ((overhang_and_void_pct / 16.0).min(1.0) * 22.0)
        + (((subblock_sculpt_pct / 24.0).min(1.0) * 18.0) * subblock_coherence_factor)
        + if harmony_clash { 0.0 } else { 10.0 }
        - (liveliness_spam_penalty as f64))
        .round()
        .clamp(0.0, 100.0) as i64;

    // 4. Deterministic Heuristic Defects: Blocking Structural Integrity Gates vs Non-Blocking Stylistic Advisories
    let mut score: i64 = 100;
    let mut defects: Vec<Value> = Vec::new();
    let mut action_hints: Vec<String> = Vec::new();
    let mut hard_fail = false;

    // 4a. Mandatory Named Parts Gate (prevents monolithic raw fill/set_blocks dumps that cannot be
    //     edited, isolated in `see(mode="parts_color")`, or locally repaired). External schematic/Anvil
    //     imports (`.litematic`/`.schem`/`.mca`) carry no Ouranix parts table and are exempted.
    let parts_count = world.parts.len();
    let arch_parts_count = world
        .parts
        .values()
        .filter(|p| {
            p.voxel_count > 0
                && !matches!(
                    p.op.as_str(),
                    "sculpt_terrain"
                        | "erode_terrain"
                        | "terrain_brush"
                        | "scatter_forest"
                        | "set_biome"
                )
        })
        .count();
    let require_named_parts = !world.imported_from_external_schematic
        && arch_total >= 160
        && arch_xz_cols >= 24
        && arch_parts_count == 0;
    if require_named_parts {
        score -= 25;
        hard_fail = true;
        defects.push(json!({
            "code": "NO_NAMED_PARTS",
            "severity": "fail",
            "blocking": true,
            "parts_count": parts_count,
            "arch_parts_count": arch_parts_count,
            "arch_blocks": arch_total,
            "message": format!(
                "Built {} exposed architectural blocks with 0 named architectural parts (`parts_count={}`). Monolithic unnamed builds cannot be locally repaired, isolated in Studio, or inspected via `see(mode='parts_color')`. Pass `part_id` (e.g. 'main_hall', 'north_roof', 'clock_tower') on every architectural write call.",
                arch_total, parts_count
            )
        }));
        action_hints.push(
            "Rebuild or replace architectural volumes with explicit `part_id` on `ouranix_build_structure`, `ouranix_fill_box`, `ouranix_set_blocks`, or `ouranix_eval_sculpt` so every major component is addressable and locally repairable.".to_string(),
        );
    }

    if terrain_occluding_build {
        score -= 30;
        hard_fail = true;
        defects.push(json!({
            "code": "TERRAIN_OCCLUDING_BUILD",
            "severity": "fail",
            "blocking": true,
            "terrain_rim_p90": terrain_rim_p90,
            "arch_base_y": arch_min[1],
            "arch_top_y": arch_max[1],
            "message": format!("Surrounding natural terrain rises to y={} on most sides — burying/occluding your architecture (base y={}, top y={}). Place your architecture on the hilltop plateau or lower surrounding terrain `peak_height` so the silhouette stands cleanly in the open.", terrain_rim_p90, arch_min[1], arch_max[1])
        }));
        action_hints.push("Rebuild terrain with a modest `peak_height` (e.g. `8`) so the plaza sits ON TOP of the hill rather than inside a crater, or elevate your architecture onto the hilltop.".to_string());
    }

    if floating_clusters > 0 {
        score -= (22 + (floating_clusters as i64) * 5).min(40);
        if max_floating_cluster > 16 {
            hard_fail = true;
        }
        let sample_bbox_str = sample_float_pos
            .as_ref()
            .and_then(|v| v.as_array())
            .map(|a| {
                let nums: Vec<String> = a
                    .iter()
                    .filter_map(|x| x.as_i64().map(|n| n.to_string()))
                    .collect();
                format!("[{}]", nums.join(", "))
            })
            .unwrap_or_else(|| "unknown".to_string());
        defects.push(json!({
            "code": "FLOATING_BLOCKS",
            "severity": if max_floating_cluster > 16 { "fail" } else { "fixable" },
            "blocking": true,
            "count": floating_clusters,
            "voxels": floating_voxels,
            "sample_bbox": sample_float_pos,
            "message": format!("Found {} detached floating cluster(s) ({} voxels) near {}. Support them structurally or remove stray debris.", floating_clusters, floating_voxels, sample_bbox_str)
        }));
        if max_floating_cluster <= 16 {
            action_hints.push(format!(
                "Clean small floating debris via `ouranix_inspect_region(mode='audit_floating', bounds={:?}, auto_remove_max_size=16)`.",
                q
            ));
        } else {
            action_hints.push(format!(
                "Connect or remove the detached {}-voxel floating mass at {}.",
                max_floating_cluster, sample_bbox_str
            ));
        }
    }

    if total_critical_leaks > 0 {
        score -= (14 + (total_critical_leaks as i64) / 8).min(28);
        defects.push(json!({
            "code": "ENCLOSURE_LEAKS",
            "severity": "fixable",
            "blocking": true,
            "roof_open_holes": roof_open_holes,
            "roof_pinholes": roof_pinholes,
            "eave_overhang_gaps": eave_gaps,
            "wall_ceiling_seams": wall_seams,
            "message": format!("Found {} roof open hole(s), {} roof/dome pinhole(s), {} eave overhang gap(s), and {} wall-ceiling seam(s).", roof_open_holes, roof_pinholes, eave_gaps, wall_seams)
        }));
        action_hints.push(format!(
            "Seal leaks via `ouranix_resolve_world(bounds={:?}, auto_seal_roof=true, auto_seal_seams=true)` and close any open roof/dome/gable holes.",
            eff_bounds
        ));
    }

    if flat_panel_cnt > 0 {
        let worst = &flat_wall_panels["panels"][0];
        let worst_w = worst["width"].as_i64().unwrap_or(0);
        let worst_h = worst["height"].as_i64().unwrap_or(0);
        let worst_area = worst_w * worst_h;
        let severe_blank_wall = flat_panel_cnt >= 2 || worst_area >= 64;
        if severe_blank_wall {
            score -= 16;
        }
        defects.push(json!({
            "code": "FLAT_BLANK_WALL_PANEL",
            "severity": if severe_blank_wall { "fixable" } else { "advisory" },
            "blocking": severe_blank_wall,
            "count": flat_panel_cnt,
            "worst_panel_area": worst_area,
            "worst_panel": worst,
            "message": format!(
                "Detected {} dead-flat unadorned exterior wall slab(s) (worst: {}x{} '{}' facing {} at {:?}) with zero 3D protrusion — add projecting pilasters, belt courses, recessed framed openings, or focal portals.",
                flat_panel_cnt,
                worst_w,
                worst_h,
                worst["dominant_block"].as_str().unwrap_or("wall"),
                worst["facing"].as_str().unwrap_or("unknown"),
                worst["center"]
            )
        }));
        action_hints.push(if severe_blank_wall {
            "Articulate blank flat wall slabs with protruding pilasters/buttresses, horizontal belt courses, recessed framed windows, or a projecting portal (`ouranix_build_structure` with `part_id` or `cga_facade`).".to_string()
        } else {
            "Consider breaking large blank flat wall panels with protruding pilasters, belt courses, recessed framed windows, or a projecting portal.".to_string()
        });
    }

    if cluster_regularity["rigid_cluster_grid"]
        .as_bool()
        .unwrap_or(false)
    {
        defects.push(json!({
            "code": "RIGID_CLUSTER_GRID",
            "severity": "advisory",
            "blocking": false,
            "building_count": cluster_regularity["building_count"],
            "orientation_entropy": cluster_regularity["orientation_entropy"],
            "oblique_edge_pct": cluster_regularity["oblique_edge_pct"],
            "message": format!(
                "Large building cluster ({} buildings) is aligned on a 0°/90° grid (orientation_entropy={:.2}, oblique_edges={:.1}%, rotated_buildings=0) — consider rotating accent buildings via `ouranix_build_rotated(kind='rotate_bounds'|'pitched_hall', yaw=22.5|30|-25)`.",
                cluster_regularity["building_count"].as_u64().unwrap_or(0),
                cluster_regularity["orientation_entropy"].as_f64().unwrap_or(0.0),
                cluster_regularity["oblique_edge_pct"].as_f64().unwrap_or(0.0)
            )
        }));
        action_hints.push("Consider rotating one or more secondary pavilions via `ouranix_build_rotated(kind='rotate_bounds'|'pitched_hall', yaw=22.5|30|-25)`.".to_string());
    }

    if facade_cells >= 40 && facade_relief_score < 26 {
        score -= 26;
        hard_fail = true;
        defects.push(json!({
            "code": "FLAT_MONOLITHIC_WALL",
            "severity": "fail",
            "blocking": true,
            "facade_relief_score": facade_relief_score,
            "message": format!("Exterior walls are too flat (3D relief = {}% < 26%). Add protruding pilasters/buttresses, horizontal belt courses, recessed framed windows/openings, or sculptural micro-details matching your chosen architectural style.", facade_relief_score)
        }));
        action_hints.push(format!(
            "Increase 3D exterior depth across bounds {:?} using `ouranix_build_structure` (`cga_facade` / `hall_box` with `detail_level='high'`), `ouranix_template(action='place_detail')`, or `ouranix_set_blocks`.",
            eff_bounds
        ));
    }

    if arch_total >= 80 && dominant_arch_ratio > 0.68 {
        score -= 18;
        defects.push(json!({
            "code": "MONOTONE_WALL_NO_WEATHERING",
            "severity": "fixable",
            "blocking": true,
            "dominant_block": dom_arch_block,
            "dominant_ratio_pct": (dominant_arch_ratio * 100.0).round(),
            "message": format!("Single block '{}' covers {:.0}% of exposed architecture (>68%). Compose 3-5 cohesive weathered/tonal blocks fitting your theme and paint natural variation.", dom_arch_block, dominant_arch_ratio * 100.0)
        }));
        action_hints.push(format!(
            "Call `ouranix_replace_blocks(bounds={:?}, from='{}', to_palette=[<choose 3-5 matching blocks>], gradient_mode='baked_ao'|'macro_tripartite', only_exposed=true, exclude_gravity=true)` (or use `gradient_stops` CIELAB solver).",
            eff_bounds, dom_arch_block
        ));
    }

    if ground_is_monotone_stone {
        defects.push(json!({
            "code": "MONOTONE_BARE_GROUND",
            "severity": "advisory",
            "blocking": false,
            "dominant_ground_block": dom_ground_block,
            "dominant_ground_pct": (dominant_ground_ratio * 100.0).round(),
            "message": format!("Ground plane is {:.0}% flat '{}'. Consider breaking up monotony with paths, material variation, elevation steps, or garden beds fitting your setting.", dominant_ground_ratio * 100.0, dom_ground_block)
        }));
        action_hints.push(format!(
            "Optional polish: break up ground monotony at y={} using `ouranix_replace_blocks` (`mask={{surface_filter:'top_only'}}`) and/or `ouranix_build_structure(kind='garden_path', ...)`.",
            ground_y
        ));
    }

    if light_sources < 4 {
        defects.push(json!({
            "code": "INSUFFICIENT_LIGHTING",
            "severity": "advisory",
            "blocking": false,
            "light_sources": light_sources,
            "message": format!("Only {} light source(s) found (<4). Consider adding atmospheric architectural lighting (lanterns, sconces, lamps, or warm interior glow) appropriate to your style.", light_sources)
        }));
        action_hints.push("Optional polish: place >=4 atmospheric light sources along entrances, paths, facades, or interiors via `ouranix_set_blocks`.".to_string());
    }

    let inline_intent: Option<crate::craft_eval::IntentLedger> = args
        .get("intent")
        .filter(|v| v.is_object())
        .and_then(|v| serde_json::from_value(v.clone()).ok());
    let active_intent = inline_intent.as_ref().or(world.intent_ledger.as_ref());

    let pre_dom_reg = if crate::craft_eval::is_thematic_nether_sculk_block(&dom_arch_block) {
        "thematic_nether_sculk"
    } else if crate::craft_eval::is_thematic_end_exotic_block(&dom_arch_block) {
        "thematic_end_exotic"
    } else {
        "natural_mineral"
    };
    let non_botanical_ctx =
        crate::craft_eval::is_non_botanical_context(active_intent, &dom_ground_block, pre_dom_reg);
    let flush_eave_intent = active_intent
        .and_then(|i| i.eave_style.as_deref())
        .map(|s| {
            matches!(
                s.trim().to_ascii_lowercase().as_str(),
                "flush" | "parapet" | "crenellated" | "none"
            )
        })
        .unwrap_or(false)
        || active_intent
            .and_then(|i| i.roof_profile.as_deref())
            .map(|s| {
                matches!(
                    s.trim().to_ascii_lowercase().as_str(),
                    "crenellated" | "dome"
                )
            })
            .unwrap_or(false);

    if foliage_blocks < 16 && !non_botanical_ctx {
        defects.push(json!({
            "code": "NO_BOTANICAL_LANDSCAPE",
            "severity": "advisory",
            "blocking": false,
            "foliage_blocks": foliage_blocks,
            "message": format!("Only {} foliage/nature block(s) found (<16). Advisory: integrate trees/shrubs/planters if fitting your setting (does not block export), or declare `intent.biome_context='arid'|'arctic'|'industrial'|'interior'|'minimal'`.", foliage_blocks)
        }));
        action_hints.push(format!(
            "Optional polish: add landscape around bounds {:?} using `ouranix_build_structure(kind='tree'|'garden_rock'|'waterfall'|'garden_path', ...)`.",
            eff_bounds
        ));
    }

    // 4b. Sculptural Liveliness & Expressive Form Advisories (ZERO dangling tools!)
    if arch_span_xz >= 20 && silhouette_tiers < 2 && arch_span_y < 10 {
        defects.push(json!({
            "code": "FLAT_MONOLITHIC_SKYLINE",
            "severity": "advisory",
            "blocking": false,
            "silhouette_tiers": silhouette_tiers,
            "arch_height_span": arch_span_y,
            "message": format!("Skyline has only {} height tier(s) across {}x{} footprint. Consider pairing your main volume with lower wings/porches or a taller tower/curved roof.", silhouette_tiers, arch_span_x, arch_span_z)
        }));
        action_hints.push("Optional polish: add vertical massing contrast via `ouranix_build_structure` (`porch_side`, `cyl_tower`, `parametric_roof`, or `east_asian_roof`).".to_string());
    }

    if arch_span_xz >= 22 && footprint_boxiness > 0.84 && silhouette_tiers < 3 {
        defects.push(json!({
            "code": "RIGID_RECTANGULAR_FOOTPRINT",
            "severity": "advisory",
            "blocking": false,
            "footprint_boxiness_pct": (footprint_boxiness * 100.0).round(),
            "message": format!("Architectural footprint fills {:.0}% of its axis-aligned bounding box with <3 height tiers. Consider L/T/U wings, an open porch, or an obliquely rotated pavilion via `ouranix_build_rotated`.", footprint_boxiness * 100.0)
        }));
        action_hints.push("Optional polish: articulate the plan with interlocking wings, an open `porch_side` veranda, a rotated pavilion (`ouranix_build_rotated`), or a curved `garden_path` + `garden_bridge`.".to_string());
    }

    if arch_xz_cols >= 64 && overhang_and_void_pct < 6.0 && !flush_eave_intent {
        defects.push(json!({
            "code": "LACKS_BREATHABLE_GREY_SPACE",
            "severity": "advisory",
            "blocking": false,
            "overhang_and_void_pct": (overhang_and_void_pct * 10.0).round() / 10.0,
            "message": format!("Only {:.1}% of architectural footprint has overhanging eaves or shaded grey-space (<6%). Consider generous roof overhangs (`overhang>=2`), open porches (`porch_side`), cantilevered upper stories (`jetty=true`), or balconies (`balcony_side`).", overhang_and_void_pct)
        }));
        action_hints.push("Optional polish: add breathable shadow depth via deep roof overhangs (`overhang>=2`), `porch_side`/`jetty`/`balcony_side`, or `ouranix_build_structure(kind='colonnade')`.".to_string());
    }

    if arch_total >= 120 && subblock_sculpt_pct < 10.0 {
        defects.push(json!({
            "code": "STIFF_FULLCUBE_GEOMETRY",
            "severity": "advisory",
            "blocking": false,
            "subblock_sculpt_pct": (subblock_sculpt_pct * 10.0).round() / 10.0,
            "message": format!("Only {:.1}% of exposed architecture uses sub-block transitions (stairs/slabs/walls/fences/trapdoors <10%). Consider curved parametric roofs, corbels, balustrades, and stair/slab trim.", subblock_sculpt_pct)
        }));
        action_hints.push("Optional polish: use `ouranix_build_structure(kind='parametric_roof'|'east_asian_roof')` and add stair/slab/fence/trapdoor trim via `ouranix_set_blocks` or `ouranix_template(action='place_detail')`.".to_string());
    }

    if gravity_violations > 0 {
        score -= (14 + (gravity_violations as i64) * 3).min(28);
        defects.push(json!({
            "code": "UNSUPPORTED_GRAVITY_BLOCKS",
            "severity": "fixable",
            "blocking": true,
            "gravity_violations": gravity_violations,
            "attachment_violations": fl.get("attachment_violations").cloned().unwrap_or(json!([])),
            "message": format!("Found {} gravity-affected block(s) (sand/gravel/concrete_powder/anvil) without solid support underneath.", gravity_violations)
        }));
        action_hints.push("Replace suspended gravity blocks with non-falling equivalents via `ouranix_replace_blocks` or place solid support underneath them.".to_string());
    }

    if liveliness_spam_penalty >= 12 {
        score -= liveliness_spam_penalty.min(26);
        defects.push(json!({
            "code": "CHAOTIC_FRAGMENT_SPAM",
            "severity": "fixable",
            "blocking": true,
            "chaotic_subblock_pct": chaotic_subblock_pct,
            "material_continuity_pct": material_continuity_pct,
            "liveliness_spam_penalty": liveliness_spam_penalty,
            "message": format!(
                "Detected high-frequency un-rhythmic stair/slab fragment spam or disconnected multi-material noise (chaotic_subblock_pct={:.1}%, material_continuity_pct={:.1}%, penalty=-{}). Arrange stairs/slabs in continuous roof courses/cornices/frames and group primary/secondary materials into coherent architectural zones.",
                chaotic_subblock_pct, material_continuity_pct, liveliness_spam_penalty
            )
        }));
        action_hints.push("Replace scattered isolated stairs/slabs and salt-and-pepper multi-material blocks with continuous roof slopes, aligned cornices, and coherent primary/secondary material bands.".to_string());
    }

    if harmony_clash {
        score -= 12;
        defects.push(json!({
            "code": "PALETTE_CHROMA_CLASH",
            "severity": "fixable",
            "blocking": true,
            "palette_harmony": palette_harmony,
            "message": format!("Perceptual CIELAB audit detected garish competing high-chroma blocks ({:.1}% extreme chroma across {:.0}° hue clash). Solve a cohesive palette via `ouranix_replace_blocks(solve_palette_only=true, anchor=..., harmony='analogous')` so dominant walls/roofs stay cohesive and high chroma stays <=10% accents.", palette_harmony["high_chroma_pct"].as_f64().unwrap_or(0.0), palette_harmony["clashing_hues_deg"].as_f64().unwrap_or(0.0))
        }));
        action_hints.push("Call `ouranix_replace_blocks(solve_palette_only=true, anchor='<your main color or block>', harmony='analogous'|'split_complementary')` and repaint clashing blocks with `ouranix_replace_blocks`.".to_string());
    }

    let gate_score = score.clamp(0, 100);
    // Exclude the binary `-12` harmony_clash flag from `structural_defect_loss` so continuous
    // material loss inside `craft_eval` carries chroma/register/anomalous penalties cleanly without double-counting.
    let structural_defect_loss =
        (100 - gate_score - if harmony_clash { 12 } else { 0 }).max(0) as f64;

    let signed = crate::craft_eval::evaluate_signed_quality(
        world,
        &crate::craft_eval::PositiveQualityInput {
            eff_bounds,
            ground_y,
            arch_counts: &arch_counts,
            arch_total,
            facade_relief_score,
            silhouette_tiers,
            footprint_boxiness,
            subblock_sculpt_pct,
            chaotic_subblock_pct,
            material_continuity_pct,
            liveliness_spam_penalty,
            light_sources,
            foliage_blocks,
            dom_ground_block: &dom_ground_block,
            ground_is_monotone_stone,
            structural_defect_loss,
            intent: active_intent,
        },
    );

    // Append non-duplicate material register / anomalous block / spatial interior / intent commitment defects
    for ed in &signed.extra_defects {
        let code = ed.get("code").and_then(|v| v.as_str()).unwrap_or("");
        if code == "SINGLE_OUTLIER_CHROMA_CLASH" && harmony_clash {
            continue;
        }
        let mut tagged = ed.clone();
        if let Some(obj) = tagged.as_object_mut() {
            obj.entry("blocking".to_string())
                .or_insert_with(|| json!(true));
        }
        defects.push(tagged);
        match code {
            "ANOMALOUS_STRUCTURAL_BLOCK" => {
                action_hints.push("Replace non-architectural blocks (e.g. bedrock, ores, tnt) on elevated structure with structural stone, brick, timber, or metal via `ouranix_replace_blocks`.".to_string());
            }
            "MATERIAL_REGISTER_INTRUSION" | "SINGLE_OUTLIER_CHROMA_CLASH" => {
                action_hints.push("Replace clashing high-chroma synthetic/glazed blocks via `ouranix_replace_blocks` (or declare `intent.material_register='synthetic_modern'`).".to_string());
            }
            "SOLID_HOLLOWLESS_SHELL" => {
                action_hints.push("Carve a hollow, walkable interior room (>=2.5-block headroom) with a floor and open doorway/portal (or declare `intent.require_interior=false` for solid monuments/statues).".to_string());
            }
            "UNREACHABLE_SEALED_INTERIOR" => {
                action_hints.push("Open a walkable entrance doorway (`*_door`, open portal, or veranda steps) connecting exterior ground to the interior room.".to_string());
            }
            "UNREACHABLE_UPPER_FLOOR" => {
                action_hints.push("Add an interior staircase (`interior_staircase`) or ladder connecting the lower floor to the unreachable upper story, or call `ouranix_fix(defect_code='UNREACHABLE_UPPER_FLOOR')`.".to_string());
            }
            "INTENT_COMMITMENT_FAILED" => {
                if let Some(m) = ed.get("message").and_then(|v| v.as_str()) {
                    action_hints.push(m.to_string());
                }
            }
            "COMPRESSED_VALUE_RANGE" => {
                action_hints.push("Optional polish: separate primary wall, structural trim/roof, and focal accents by >= 18 L* via `palette_harmony`.".to_string());
            }
            "ACCENT_AREA_OVER_BUDGET" => {
                action_hints.push("Optional polish: trim vivid accent coverage back toward <= 8-10% so focal details punctuate calmly.".to_string());
            }
            "LOCAL_MATERIAL_NOISE" => {
                action_hints.push("Optional polish: consolidate busy 16x16 patches to 4-9 cohesive architectural materials.".to_string());
            }
            _ => {}
        }
    }

    // Executable RefSpec contract: when a world declares a reference spec (`world.refspec` or inline `args.refspec`),
    // require recorded `bays` / `datum` / `pitch`, compare built geometry against spec, and verify visual diff ran.
    let inline_refspec: Option<crate::refspec::RefSpec> = args
        .get("refspec")
        .filter(|v| v.is_object())
        .and_then(|v| serde_json::from_value(v.clone()).ok());
    let active_refspec = inline_refspec.as_ref().or(world.refspec.as_ref());
    let refspec_report_opt = active_refspec.map(|spec| {
        let rs_out = crate::refspec::evaluate_refspec_contract(
            world,
            eff_bounds,
            ground_y,
            arch_total,
            &signed.roof,
            &signed.rhythm,
            spec,
        );
        for d in rs_out.defects {
            if d.get("blocking").and_then(|v| v.as_bool()).unwrap_or(true) {
                hard_fail = true;
            }
            defects.push(d);
        }
        action_hints.extend(rs_out.action_hints);
        rs_out.report_json
    });

    let structural_score = (signed.quality_score * 100.0).round() / 100.0;
    let signed_json = signed.to_json();

    // Tag every defect with closed-loop auto-fix metadata so Studio & AI agents can repair directly via `ouranix_fix`
    for d in &mut defects {
        if let Some(obj) = d.as_object_mut() {
            let code = obj
                .get("code")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let fixable = crate::craft_eval::is_auto_fixable_code(&code);
            obj.insert("auto_fixable".to_string(), json!(fixable));
            if fixable {
                obj.insert("fix_tool".to_string(), json!("ouranix_fix"));
                obj.insert("fix_args".to_string(), json!({ "defect_code": code }));
            }
        }
    }

    let physical_only = args
        .get("physical_only")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let raw_blocking_defects: Vec<Value> = defects
        .iter()
        .filter(|d| d.get("blocking").and_then(|v| v.as_bool()).unwrap_or(true))
        .cloned()
        .collect();

    // Check revision-pinned human-approved false-positive audit waiver (`world.revision == waiver.world_revision`).
    // Any voxel edit increments `world.revision` and immediately invalidates prior waivers.
    let active_waiver = world
        .audit_waiver
        .as_ref()
        .filter(|w| w.world_revision == world.revision);
    let waiver_expired = world
        .audit_waiver
        .as_ref()
        .is_some_and(|w| w.world_revision != world.revision);

    let mut blocking_defects: Vec<Value> = Vec::with_capacity(raw_blocking_defects.len());
    let mut waived_defects: Vec<Value> = Vec::new();
    for d in raw_blocking_defects {
        let code = d.get("code").and_then(|v| v.as_str()).unwrap_or("");
        let is_waived = active_waiver.is_some_and(|w| {
            w.waived_codes
                .iter()
                .any(|wc| wc == "*" || wc.eq_ignore_ascii_case(code))
        });
        if is_waived {
            waived_defects.push(d);
        } else {
            blocking_defects.push(d);
        }
    }
    let waiver_active = active_waiver.is_some() && !waived_defects.is_empty();

    let all_advisories: Vec<Value> = defects
        .iter()
        .filter(|d| !d.get("blocking").and_then(|v| v.as_bool()).unwrap_or(true))
        .cloned()
        .collect();
    let advisories_suppressed = if physical_only {
        all_advisories.len()
    } else {
        0
    };
    let advisories: Vec<Value> = if physical_only {
        Vec::new()
    } else {
        all_advisories
    };
    let visible_defects: Vec<Value> = if physical_only {
        blocking_defects.clone()
    } else {
        let mut v = blocking_defects.clone();
        v.extend(advisories.iter().cloned());
        v
    };
    let visible_hints: Vec<String> = if physical_only {
        action_hints
            .into_iter()
            .filter(|h| !h.starts_with("Optional polish:"))
            .collect()
    } else {
        action_hints
    };
    let defect_budget = build_defect_budget(&blocking_defects, &advisories);

    let effective_hard_fail = hard_fail && !blocking_defects.is_empty();
    let verdict = if effective_hard_fail {
        "FAIL"
    } else if blocking_defects.is_empty() {
        "PASS"
    } else {
        "FIXABLE"
    };

    let mut out = json!({
        "mode": "audit_craft",
        "physical_only": physical_only,
        "physical_gates_passed": !effective_hard_fail && blocking_defects.is_empty(),
        "advisories_suppressed": advisories_suppressed,
        "waiver_active": waiver_active,
        "waiver_expired": waiver_expired,
        "waived_defects": waived_defects,
        "scoring_model": if physical_only {
            "physical_gates_only"
        } else if include_benchmark_score {
            "structural_gate_plus_bench_regression"
        } else {
            "structural_gate_only"
        },
        "scoring_note": "Structural integrity and contract linter (PASS/FIXABLE/FAIL + defect budget). Aesthetic judgement belongs to live visual inspection and human choice.",
        "audit_scope": if explicit_bounds.is_some() { "explicit_bounds" } else if arch_scope.is_some() { "arch_edit_bounds" } else { "world_bounds" },
        "verdict": verdict,
        "export_allowed": verdict == "PASS",
        "defect_budget": defect_budget,
        "world_rev": world.revision,
        "world_uid": world.uid,
        "parts_count": parts_count,
        "arch_parts_count": arch_parts_count,
        "bounds": eff_bounds,
        "material_audit": signed_json["material_audit"],
        "geometry_audit": signed_json["geometry_audit"],
        "spatial_audit": signed_json["spatial_audit"],
        "metrics": {
            "non_air_blocks": info.non_air_blocks,
            "parts_count": parts_count,
            "arch_parts_count": arch_parts_count,
            "ground_y": ground_y,
            "floating_clusters": floating_clusters,
            "floating_voxels": floating_voxels,
            "gravity_violations": gravity_violations,
            "attachment_violation_count": attachment_violation_count,
            "enclosure_score": enclosure_score,
            "roof_open_holes": roof_open_holes,
            "roof_pinholes": roof_pinholes,
            "eave_overhang_gaps": eave_gaps,
            "wall_ceiling_seams": wall_seams,
            "flat_wall_panels": flat_wall_panels,
            "cluster_regularity": cluster_regularity,
            "facade_relief_score": facade_relief_score,
            "surface_diversity_score": surface_diversity_score,
            "dominant_arch_block": dom_arch_block,
            "dominant_arch_pct": (dominant_arch_ratio * 100.0).round(),
            "unique_arch_blocks": unique_arch_blocks,
            "dominant_ground_block": dom_ground_block,
            "dominant_ground_pct": (dominant_ground_ratio * 100.0).round(),
            "light_sources": light_sources,
            "foliage_blocks": foliage_blocks,
            "liveliness_score": liveliness_score,
            "chaotic_subblock_pct": chaotic_subblock_pct,
            "material_continuity_pct": material_continuity_pct,
            "liveliness_spam_penalty": liveliness_spam_penalty,
            "silhouette_tiers": silhouette_tiers,
            "footprint_boxiness_pct": (footprint_boxiness * 100.0).round(),
            "overhang_and_void_pct": (overhang_and_void_pct * 10.0).round() / 10.0,
            "subblock_sculpt_pct": (subblock_sculpt_pct * 10.0).round() / 10.0,
            "terrain_rim_p90": terrain_rim_p90,
            "palette_harmony": palette_harmony
        },
        "silhouette_ascii": silhouette_ascii,
        "blocking_defects": blocking_defects,
        "advisories": advisories,
        "defects": visible_defects,
        "action_hints": visible_hints
    });
    if include_benchmark_score {
        out["structural_score"] = json!(structural_score);
        out["positive_total"] = signed_json["positive_total"].clone();
        out["negative_loss"] = signed_json["negative_loss"].clone();
        out["positive_axes"] = signed_json["positive_axes"].clone();
    }
    if let Some(w) = active_waiver {
        out["audit_waiver"] = json!(w);
    }
    if let Some(ir) = signed_json.get("intent_report") {
        out["intent_report"] = ir.clone();
    }
    if let Some(rs_rep) = refspec_report_opt {
        out["refspec_report"] = rs_rep;
    }
    Ok(out)
}
