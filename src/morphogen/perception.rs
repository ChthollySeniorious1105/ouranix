use super::*;
use crate::color_gradient::rgb_to_lab;
use crate::macro_arch::check_drainage_bfs;
use crate::world::World;
use serde_json::{Value, json};
use std::collections::HashSet;

fn is_terrain_or_foliage_base(b: &str) -> (bool, bool) {
    let is_ter = matches!(
        b,
        "grass_block"
            | "dirt"
            | "coarse_dirt"
            | "podzol"
            | "rooted_dirt"
            | "sand"
            | "red_sand"
            | "gravel"
            | "stone"
            | "deepslate"
            | "bedrock"
            | "water"
            | "snow"
            | "snow_block"
    );
    let is_fol = b.ends_with("_leaves")
        || matches!(
            b,
            "vine"
                | "moss_block"
                | "moss_carpet"
                | "azalea"
                | "flowering_azalea"
                | "oak_log"
                | "spruce_log"
                | "birch_log"
                | "cherry_log"
                | "short_grass"
                | "tall_grass"
                | "fern"
        );
    (is_ter, is_fol)
}

/// Generate a normalized 16×16 binary front-elevation silhouette mask for a canonical prototype shape.
fn prototype_silhouette_mask(kind: &str) -> [bool; 256] {
    let mut m = [false; 256];
    for ry in 0..16usize {
        // ry = 0 bottom, ry = 15 top
        let ny = ry as f32 / 15.0;
        for rx in 0..16usize {
            let nx = (rx as f32 - 7.5).abs() / 7.5; // 0 center, 1 edge
            let filled = match kind {
                "stepped_gable" => {
                    if ny < 0.62 {
                        nx <= 0.88
                    } else if ny < 0.78 {
                        nx <= 0.65
                    } else if ny < 0.92 {
                        nx <= 0.40
                    } else {
                        nx <= 0.16
                    }
                }
                "swept_eave" => {
                    if ny < 0.48 {
                        nx <= 0.74
                    } else if ny < 0.62 {
                        nx <= 0.98
                    } else {
                        let t = (ny - 0.62) / 0.38;
                        nx <= 0.95 * (1.0 - t * 0.78)
                    }
                }
                "pointed_pavilion" => {
                    if ny < 0.46 {
                        nx <= 0.68
                    } else if ny < 0.58 {
                        nx <= 0.96
                    } else {
                        let t = (ny - 0.58) / 0.42;
                        nx <= 0.96 * (1.0 - t)
                    }
                }
                "steep_aframe" => {
                    if ny < 0.36 {
                        nx <= 0.86
                    } else {
                        let t = (ny - 0.36) / 0.64;
                        nx <= 0.92 * (1.0 - t * 0.92)
                    }
                }
                "tall_spire" => {
                    if ny < 0.56 {
                        nx <= 0.68
                    } else {
                        let t = (ny - 0.56) / 0.44;
                        nx <= 0.65 * (1.0 - t * 0.90)
                    }
                }
                "domed_palace" => {
                    if ny < 0.66 {
                        nx <= 0.95
                    } else {
                        let t = (ny - 0.66) / 0.34;
                        let dome_r = (1.0 - t * t).max(0.0).sqrt() * 0.58;
                        nx <= dome_r || (ny < 0.78 && nx <= 0.90)
                    }
                }
                "flat_stepped" => {
                    if ny < 0.65 {
                        nx <= 0.92
                    } else if ny < 0.88 {
                        nx <= 0.68
                    } else {
                        false
                    }
                }
                "arch_bridge" => {
                    if ny < 0.38 {
                        (0.48..=0.96).contains(&nx)
                    } else if ny < 0.72 {
                        nx <= 0.96
                    } else {
                        let t = (ny - 0.72) / 0.28;
                        nx <= 0.94 * (1.0 - t * 0.45)
                    }
                }
                _ => {
                    // pitched_gable
                    if ny < 0.58 {
                        nx <= 0.86
                    } else {
                        let t = (ny - 0.58) / 0.42;
                        nx <= 0.90 * (1.0 - t * 0.85)
                    }
                }
            };
            m[ry * 16 + rx] = filled;
        }
    }
    m
}

fn mask_iou(a: &[bool; 256], b: &[bool; 256]) -> f32 {
    let mut inter = 0u32;
    let mut uni = 0u32;
    for i in 0..256 {
        if a[i] && b[i] {
            inter += 1;
        }
        if a[i] || b[i] {
            uni += 1;
        }
    }
    if uni == 0 {
        0.0
    } else {
        inter as f32 / uni as f32
    }
}

/// Comprehensive Morphogen Chapter 6 & 8 Perception Auditor (`ouranix_inspect_region(mode="audit_perception")`).
pub fn run_perception_audit(world: &mut World, args: &Value) -> Result<Value, String> {
    let [qx0, qy0, qz0, qx1, qy1, qz1] = crate::text_vision::resolve_query_bounds(world, args)?;
    let auto_fix = args
        .get("auto_fix")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let target_proto_id = args.get("prototype").and_then(|v| v.as_str()).unwrap_or("");

    // 1. Tighten architectural bounding box (excluding pure terrain/ground) + gather scale anchors & CIELAB colors
    let mut ax0 = i32::MAX;
    let mut ay0 = i32::MAX;
    let mut az0 = i32::MAX;
    let mut ax1 = i32::MIN;
    let mut ay1 = i32::MIN;
    let mut az1 = i32::MIN;
    let mut arch_blocks = 0usize;

    let mut bld_rgb = [0.0f64; 3];
    let mut ter_rgb = [0.0f64; 3];
    let mut ter_cnt = 0usize;

    // Scale anchors (§7.3)
    let mut door_cells: Vec<(i32, i32, i32)> = Vec::new();
    let mut stair_cnt = 0usize;
    let mut railing_cnt = 0usize;
    let mut bed_cnt = 0usize;
    let mut seat_cnt = 0usize;

    let span_xz = (qx1 - qx0 + 1).max(qz1 - qz0 + 1);
    let stride = if span_xz > 180 {
        3
    } else if span_xz > 96 {
        2
    } else {
        1
    };

    let mut z = qz0;
    while z <= qz1 {
        let mut x = qx0;
        while x <= qx1 {
            for y in qy0..=qy1 {
                let id = world.get_id(x, y, z);
                if id == 0 {
                    continue;
                }
                let vis = world.palette.vis(id);
                let b = vis.base_name.as_str();
                let (is_ter, is_fol) = is_terrain_or_foliage_base(b);
                if is_ter {
                    ter_rgb[0] += vis.rgb[0] as f64;
                    ter_rgb[1] += vis.rgb[1] as f64;
                    ter_rgb[2] += vis.rgb[2] as f64;
                    ter_cnt += 1;
                    continue;
                }
                if is_fol {
                    continue;
                }
                arch_blocks += 1;
                ax0 = ax0.min(x);
                ay0 = ay0.min(y);
                az0 = az0.min(z);
                ax1 = ax1.max(x);
                ay1 = ay1.max(y);
                az1 = az1.max(z);
                bld_rgb[0] += vis.rgb[0] as f64;
                bld_rgb[1] += vis.rgb[1] as f64;
                bld_rgb[2] += vis.rgb[2] as f64;

                if b.ends_with("_door") {
                    door_cells.push((x, y, z));
                } else if b.ends_with("_stairs") {
                    stair_cnt += 1;
                    seat_cnt += 1;
                } else if b.ends_with("_fence")
                    || b.ends_with("_wall")
                    || b == "iron_bars"
                    || b.ends_with("copper_bars")
                {
                    railing_cnt += 1;
                } else if b.ends_with("_bed") {
                    bed_cnt += 1;
                }
            }
            x += stride;
        }
        z += stride;
    }

    if arch_blocks == 0 {
        return Err("No architectural blocks found in query bounds for audit_perception".into());
    }

    let w = (ax1 - ax0 + 1).max(1);
    let h = (ay1 - ay0 + 1).max(1);
    let d = (az1 - az0 + 1).max(1);

    // 2. Orthogonal Projection: Strictly Separate `closure_ratio` (留白度) vs `occlusion_ratio` (前景/顶棚半遮蔽)!
    //    Project front (+Z / south) & side (+X / east) silhouettes.
    let mut front_mask = [false; 256];
    let mut primary_center_total = 0usize;
    let mut primary_center_open = 0usize;
    let mut total_env_cells = 0usize;
    let mut closure_gap_cells = 0usize;

    let mut fg_screened_cells = 0usize;
    let mut fg_total_cells = 0usize;
    let mut eye_sightline_total = 0usize;
    let mut eye_sightline_clear = 0usize;

    let eye_y0 = ay0 + 1;
    let eye_y1 = (ay0 + 3).min(ay1);

    for ry in 0..h {
        let wy = ay0 + ry;
        let gy = ((ry as f32 / (h.max(1) as f32)) * 16.0)
            .floor()
            .clamp(0.0, 15.0) as usize;
        for rx in 0..w {
            let wx = ax0 + rx;
            let gx = ((rx as f32 / (w.max(1) as f32)) * 16.0)
                .floor()
                .clamp(0.0, 15.0) as usize;

            // Check if architectural block exists along depth at (wx, wy)
            let mut has_arch_here = false;
            let mut front_z = az1;
            let mut is_window_or_opening = false;
            for wz in (az0..=az1).rev() {
                let id = world.get_id(wx, wy, wz);
                if id == 0 {
                    continue;
                }
                let b = world.palette.vis(id).base_name.as_str();
                let (is_ter, is_fol) = is_terrain_or_foliage_base(b);
                if is_ter || is_fol {
                    continue;
                }
                has_arch_here = true;
                front_z = wz;
                if b.contains("glass")
                    || b.ends_with("_fence")
                    || b.ends_with("_bars")
                    || b.ends_with("_trapdoor")
                    || b.ends_with("_door")
                {
                    is_window_or_opening = true;
                }
                break;
            }

            if has_arch_here {
                front_mask[gy * 16 + gx] = true;
                fg_total_cells += 1;

                // Probe 1..=10 blocks in FRONT (+Z) of facade for foreground occlusion (trees, low walls, canopies)
                let mut occluded_by_fg = false;
                let mut solid_wall_blocked = false;
                for dist in 1..=10i32 {
                    let fz = front_z + dist;
                    let fid = world.get_id(wx, wy, fz);
                    if fid != 0 {
                        let fb = world.palette.vis(fid).base_name.as_str();
                        let (ft, ff) = is_terrain_or_foliage_base(fb);
                        if ff
                            || ft
                            || fb.ends_with("_wall")
                            || fb.ends_with("_fence")
                            || fb.ends_with("_slab")
                        {
                            occluded_by_fg = true;
                            if !ff
                                && !fb.ends_with("_fence")
                                && !fb.ends_with("_slab")
                                && wy >= eye_y0
                                && wy <= eye_y1
                                && dist <= 5
                            {
                                solid_wall_blocked = true;
                            }
                            break;
                        }
                    }
                }
                // Overhead canopy shelter check (Appleton Prospect-Refuge: overhead shelter counts as protective occlusion while keeping eye-level sightlines open!)
                if !occluded_by_fg && wy <= ay0 + 4 {
                    for dy in 1..=3i32 {
                        let cid = world.get_id(wx, wy + dy, front_z + 1);
                        if cid != 0 {
                            occluded_by_fg = true;
                            break;
                        }
                    }
                }
                if occluded_by_fg {
                    fg_screened_cells += 1;
                }
                if wy >= eye_y0 && wy <= eye_y1 {
                    eye_sightline_total += 1;
                    if !solid_wall_blocked {
                        eye_sightline_clear += 1;
                    }
                }
            }

            // Closure gap measurement: openings / semi-open voids / skyline cutouts inside bounding hull
            total_env_cells += 1;
            let in_primary_center =
                rx >= w / 4 && rx <= (w * 3) / 4 && ry >= 1 && ry <= (h * 2) / 3;
            if in_primary_center {
                primary_center_total += 1;
                if !has_arch_here {
                    primary_center_open += 1;
                }
            }
            if !has_arch_here || is_window_or_opening {
                // Count intentional recessed/partial/skyline openings
                if is_window_or_opening || (ry >= h / 2 && !has_arch_here) {
                    closure_gap_cells += 1;
                }
            }
        }
    }

    let closure_ratio = (closure_gap_cells as f32 / total_env_cells.max(1) as f32).clamp(0.0, 1.0);
    let occlusion_ratio = (fg_screened_cells as f32 / fg_total_cells.max(1) as f32).clamp(0.0, 1.0);
    let sightline_open_pct = if eye_sightline_total > 0 {
        eye_sightline_clear as f32 / eye_sightline_total as f32
    } else {
        1.0
    };
    let primary_center_gap_pct = primary_center_open as f32 / primary_center_total.max(1) as f32;

    // 3. Prototype Silhouette IoU (§8 B1)
    let (matched_proto, best_iou) = if !target_proto_id.is_empty() {
        let p = PROTOTYPE_GEOMETRY_DICT
            .iter()
            .find(|pr| pr.id == target_proto_id)
            .unwrap_or(&PROTOTYPE_GEOMETRY_DICT[0]);
        let tmpl = prototype_silhouette_mask(p.silhouette_kind);
        (p, mask_iou(&front_mask, &tmpl))
    } else {
        let mut bp = &PROTOTYPE_GEOMETRY_DICT[0];
        let mut bi = 0.0f32;
        for p in PROTOTYPE_GEOMETRY_DICT {
            let tmpl = prototype_silhouette_mask(p.silhouette_kind);
            let iou = mask_iou(&front_mask, &tmpl);
            if iou > bi {
                bi = iou;
                bp = p;
            }
        }
        (bp, bi)
    };

    // 4. Scale Anchor Integrity (§7.3)
    let mut abnormal_doors = 0usize;
    let mut door_xy_set: HashSet<(i32, i32)> = HashSet::new();
    for &(dx, dy, dz) in &door_cells {
        if door_xy_set.insert((dx, dz)) {
            let has_neighbor_v = door_cells
                .iter()
                .any(|&(ox, oy, oz)| ox == dx && oz == dz && (oy - dy).abs() == 1);
            if !has_neighbor_v {
                abnormal_doors += 1;
            }
        }
    }
    let anchor_kinds = usize::from(!door_cells.is_empty())
        + usize::from(stair_cnt > 0)
        + usize::from(railing_cnt > 0)
        + usize::from(bed_cnt > 0);
    let mut scale_anchors_ok = anchor_kinds >= 2 && abnormal_doors == 0;

    // 5. Figure-Ground CIELAB ΔE (C2)
    let delta_e = if arch_blocks > 0 && ter_cnt > 0 {
        let lb = rgb_to_lab([
            (bld_rgb[0] / (arch_blocks as f64 * 255.0)) as f32,
            (bld_rgb[1] / (arch_blocks as f64 * 255.0)) as f32,
            (bld_rgb[2] / (arch_blocks as f64 * 255.0)) as f32,
        ]);
        let lt = rgb_to_lab([
            (ter_rgb[0] / (ter_cnt as f64 * 255.0)) as f32,
            (ter_rgb[1] / (ter_cnt as f64 * 255.0)) as f32,
            (ter_rgb[2] / (ter_cnt as f64 * 255.0)) as f32,
        ]);
        ((lb[0] - lt[0]).powi(2) + (lb[1] - lt[1]).powi(2) + (lb[2] - lt[2]).powi(2)).sqrt()
    } else {
        24.0 // neutral sky backdrop
    };

    // 6. Optional deterministic `auto_fix` (`force_scale_anchor` / `open_drain` / foreground shelter cue)
    let mut fallbacks_applied: Vec<String> = Vec::new();
    if auto_fix {
        if !scale_anchors_ok {
            // Install a clean human-scale 1×2 door + stone threshold stair + flanking railings on front center!
            let mx = (ax0 + ax1) / 2;
            let mz = az1;
            let set_b = |w_mut: &mut World, x: i32, y: i32, z: i32, s: &str| {
                let (c, _) = w_mut.palette.normalize_spec(s);
                let id = w_mut.palette.get_or_insert(&c);
                w_mut.set_id(x, y, z, id);
            };
            set_b(
                world,
                mx,
                ay0 + 1,
                mz,
                "spruce_door[facing=south,half=lower]",
            );
            set_b(
                world,
                mx,
                ay0 + 2,
                mz,
                "spruce_door[facing=south,half=upper]",
            );
            set_b(
                world,
                mx,
                ay0,
                mz + 1,
                "stone_brick_stairs[facing=north,half=bottom]",
            );
            set_b(world, mx - 1, ay0 + 1, mz + 1, "spruce_fence");
            set_b(world, mx + 1, ay0 + 1, mz + 1, "spruce_fence");
            scale_anchors_ok = true;
            fallbacks_applied.push("force_scale_anchor".into());
        }
        if occlusion_ratio < 0.15 {
            // Place a compact sculpted botanical courtyard framing tree without blocking center eye sightline!
            let fx = ax0 + 1;
            let fz = az1 + 4;
            let _ = crate::botanical::build_custom_tree_with_report(
                world,
                &json!({
                    "x": fx,
                    "y": ay0 + 1,
                    "z": fz,
                    "species": "cherry",
                    "h": 6,
                    "lean": 0.14,
                    "leaf_litter": false,
                    "seed": ((fx.wrapping_mul(31)) ^ fz) as u32
                }),
            );
            fallbacks_applied.push("add_prospect_refuge_foreground".into());
        }
    }

    // 7. G0 / G1 / G2 / G3 Evaluation + §1.3 Arbitration!
    let drainage = check_drainage_bfs(world, ax0, az0, ax1, az1, ay0, 18);
    let g0_ok = drainage["passed"].as_bool().unwrap_or(true);
    let g1_ok = scale_anchors_ok;

    // G2 Recognition Equivalence (0..1): Silhouette IoU + Figure-Ground ΔE + Intact Primary Facade
    let iou_score = (best_iou / 0.65).clamp(0.0, 1.0);
    let fg_score = (delta_e / 18.0).clamp(0.0, 1.0);
    let primary_intact = (1.0 - (primary_center_gap_pct - 0.35).max(0.0) * 1.5).clamp(0.0, 1.0);
    let g2_recognition =
        ((iou_score * 0.48 + fg_score * 0.27 + primary_intact * 0.25) * 100.0).round() / 100.0;

    // G3 Aesthetic Transcendence (0..1): Controlled Closure (0.15..0.25) + Sheltered Prospect Occlusion (0.20..0.50 & open sightline)
    let closure_score = if (0.15..=0.25).contains(&closure_ratio) {
        1.0
    } else if closure_ratio < 0.15 {
        (0.65 + (closure_ratio / 0.15) * 0.35).clamp(0.4, 1.0)
    } else {
        (1.0 - (closure_ratio - 0.25) * 2.0).clamp(0.25, 1.0)
    };
    let occ_score = if (0.20..=0.50).contains(&occlusion_ratio) && sightline_open_pct >= 0.50 {
        1.0
    } else if sightline_open_pct < 0.50 {
        0.30 // Violates C3: blind blocking rather than sheltered prospect!
    } else if occlusion_ratio < 0.20 {
        (0.68 + (occlusion_ratio / 0.20) * 0.32).clamp(0.5, 1.0)
    } else {
        (1.0 - (occlusion_ratio - 0.50) * 1.6).clamp(0.35, 1.0)
    };
    let g3_aesthetic = ((closure_score * 0.50 + occ_score * 0.50) * 100.0).round() / 100.0;

    let mut fixes: Vec<Value> = Vec::new();
    if !g0_ok {
        fixes.push(json!({
            "check_id": "A3", "severity": "error", "code": "DRAINAGE_BLOCKED",
            "detail": "Surface water drainage from foundation perimeter cannot reach water or map boundary",
            "on_fail": "open_drain"
        }));
    }
    if !scale_anchors_ok {
        fixes.push(json!({
            "check_id": "D1", "severity": "error", "code": "ABNORMAL_OR_MISSING_SCALE_ANCHOR",
            "detail": format!("Scale anchors weak (doors={}, stairs={}, railings={}, beds={}, half_doors={})", door_cells.len(), stair_cnt, railing_cnt, bed_cnt, abnormal_doors),
            "on_fail": "force_scale_anchor"
        }));
    }
    if best_iou < 0.60 {
        fixes.push(json!({
            "check_id": "B1", "severity": "warn", "code": "LOW_SILHOUETTE_IOU",
            "detail": format!("Front silhouette IoU={:.2} (<0.60) against prototype `{}` — strengthen roof pitch, eave overhang & skyline turns", best_iou, matched_proto.id),
            "on_fail": "repl_base_form"
        }));
    }
    if delta_e < 12.0 {
        fixes.push(json!({
            "check_id": "C2", "severity": "warn", "code": "LOW_FIGURE_GROUND_CONTRAST",
            "detail": format!("Figure-ground CIELAB ΔE={:.1} (<12.0) — architecture blends into terrain", delta_e),
            "on_fail": "repl_base_form"
        }));
    }
    if closure_ratio < 0.15 {
        fixes.push(json!({
            "check_id": "C1", "severity": "info", "code": "UNDER_CLOSURE_BOX",
            "detail": format!("closure_ratio={:.2} (<0.15) — facade is overly closed; open secondary windows, loggias or recessed arches to trigger Gestalt completion", closure_ratio),
            "on_fail": "lower_ornament_density"
        }));
    } else if closure_ratio > 0.28 {
        fixes.push(json!({
            "check_id": "C1", "severity": "warn", "code": "OVER_FRAGMENTED_CLOSURE",
            "detail": format!("closure_ratio={:.2} (>0.25) — openings exceed Good-Figure threshold; reinforce structural framing", closure_ratio),
            "on_fail": "add_column"
        }));
    }
    if sightline_open_pct < 0.50 {
        fixes.push(json!({
            "check_id": "C3", "severity": "error", "code": "BLIND_OVER_OCCLUSION",
            "detail": format!("Eye-level sightline openness is only {:.0}% (<50%) — solid foreground blocks view instead of Appleton sheltered prospect (Risk 2!)", sightline_open_pct * 100.0),
            "on_fail": "lower_ornament_density"
        }));
    } else if occlusion_ratio < 0.20 {
        fixes.push(json!({
            "check_id": "C3", "severity": "info", "code": "LOW_PROSPECT_REFUGE_OCCLUSION",
            "detail": format!("occlusion_ratio={:.2} (<0.20) — add projecting eave canopies, foreground trees or low framing walls (`pragmatic_cues/*`) while preserving sightlines", occlusion_ratio),
            "on_fail": "add_prospect_refuge_foreground"
        }));
    }

    // §1.3 Arbitration: G0 & G1 are hard gates; G3 cannot win by sacrificing G2 (< 0.65)!
    let overall_score = if !g0_ok || !g1_ok {
        ((g2_recognition * 40.0 + g3_aesthetic * 20.0).round() as i32).min(58)
    } else {
        ((g2_recognition * 50.0 + g3_aesthetic * 50.0).round() as i32).clamp(0, 100)
    };
    let grade = match overall_score {
        90..=100 => "S",
        80..=89 => "A",
        65..=79 => "B",
        50..=64 => "C",
        _ => "D",
    };

    Ok(json!({
        "mode": "audit_perception",
        "bounds": [ax0, ay0, az0, ax1, ay1, az1],
        "dimensions": [w, h, d],
        "perception_score": overall_score,
        "perception_grade": grade,
        "arbitration": {
            "g0_environment_gate": g0_ok,
            "g1_geometry_gate": g1_ok,
            "g2_recognition_equivalence": g2_recognition,
            "g3_aesthetic_transcendence": g3_aesthetic,
            "hard_gates_passed": g0_ok && g1_ok,
            "rule": "G0 & G1 are hard gates; G2 vs G3 favors G3 only when G2 recognition holds (§1.3)"
        },
        "gestalt_metrics": {
            "closure_ratio": (closure_ratio * 1000.0).round() / 1000.0,
            "closure_target_range": [0.15, 0.25],
            "occlusion_ratio": (occlusion_ratio * 1000.0).round() / 1000.0,
            "occlusion_target_range": [0.20, 0.50],
            "sightline_open_pct": (sightline_open_pct * 1000.0).round() / 10.0,
            "primary_center_gap_pct": (primary_center_gap_pct * 1000.0).round() / 10.0,
            "figure_ground_delta_e": (delta_e * 10.0).round() / 10.0
        },
        "silhouette": {
            "matched_prototype": matched_proto.id,
            "matched_prototype_zh": matched_proto.name_zh,
            "silhouette_iou": (best_iou * 1000.0).round() / 1000.0,
            "iou_threshold": 0.60
        },
        "scale_anchors": {
            "passed": scale_anchors_ok,
            "doors": door_cells.len(),
            "stairs": stair_cnt,
            "railings": railing_cnt,
            "beds": bed_cnt,
            "seats": seat_cnt,
            "abnormal_half_doors": abnormal_doors
        },
        "drainage": drainage,
        "fallbacks_applied": fallbacks_applied,
        "ten_second_human_check": ten_second_human_check(),
        "fixes": fixes
    }))
}

// ============================================================================
// P2: Kevin Lynch 5-Elements Urban Legibility Analyzer (§5.5 + §8 D)
// ============================================================================

/// Detects Kevin Lynch's 5 Cognitive Map Elements (`paths`, `edges`, `districts`, `nodes`, `landmarks`)
/// across any region or entire city for `ouranix_survey_map` and Morphogen `settlement_layout` audits!
pub fn analyze_lynch_five_elements(world: &World, x0: i32, z0: i32, x1: i32, z1: i32) -> Value {
    let (xa, xb) = (x0.min(x1), x0.max(x1));
    let (za, zb) = (z0.min(z1), z0.max(z1));
    let sx = (xb - xa + 1).max(1);
    let sz = (zb - za + 1).max(1);
    let grid = sx.max(sz).clamp(12, 48) as usize;
    let step_x = (sx as f64 / grid as f64).max(1.0);
    let step_z = (sz as f64 / grid as f64).max(1.0);

    // Cell classes: 0=empty, 1=terrain/nature, 2=water, 3=paved_path_or_plaza, 4=building
    let mut cls = vec![0u8; grid * grid];
    let mut hy = vec![i32::MIN; grid * grid];
    let mut bld_heights: Vec<i32> = Vec::new();

    for gz in 0..grid {
        let wz = (za as f64 + (gz as f64 + 0.5) * step_z).floor() as i32;
        for gx in 0..grid {
            let wx = (xa as f64 + (gx as f64 + 0.5) * step_x).floor() as i32;
            let sy = world.surface_y(wx, wz, None);
            let id = world.get_id(wx, sy, wz);
            if id == 0 {
                continue;
            }
            let b = world.palette.vis(id).base_name.as_str();
            hy[gz * grid + gx] = sy;
            if b == "water" || b.contains("ice") {
                cls[gz * grid + gx] = 2;
            } else if matches!(
                b,
                "grass_block"
                    | "dirt"
                    | "coarse_dirt"
                    | "podzol"
                    | "sand"
                    | "red_sand"
                    | "stone"
                    | "deepslate"
                    | "snow_block"
            ) || b.ends_with("_leaves")
            {
                cls[gz * grid + gx] = 1;
            } else if matches!(
                b,
                "dirt_path"
                    | "gravel"
                    | "cobblestone"
                    | "andesite"
                    | "polished_andesite"
                    | "smooth_stone"
                    | "stone_bricks"
                    | "polished_diorite"
                    | "smooth_sandstone"
            ) {
                // Distinguish paved street/plaza (low near ground) vs building roof (elevated >= +5 above ground)
                let below5 = world.get_id(wx, sy - 5, wz);
                let is_tall_bld = below5 != 0
                    && !matches!(
                        world.palette.vis(below5).base_name.as_str(),
                        "stone" | "dirt" | "deepslate" | "bedrock" | "sandstone"
                    );
                if is_tall_bld {
                    cls[gz * grid + gx] = 4;
                    bld_heights.push(sy);
                } else {
                    cls[gz * grid + gx] = 3;
                }
            } else {
                cls[gz * grid + gx] = 4;
                bld_heights.push(sy);
            }
        }
    }

    // 1. Paths & Nodes (connected paved cells: elongated = Path, wide open >= 25m² = Node Plaza!)
    let mut vis = vec![false; grid * grid];
    let mut paths_count = 0usize;
    let mut nodes: Vec<Value> = Vec::new();
    for gz in 0..grid {
        for gx in 0..grid {
            let idx = gz * grid + gx;
            if cls[idx] != 3 || vis[idx] {
                continue;
            }
            let mut q = vec![(gx, gz)];
            vis[idx] = true;
            let mut mem = Vec::new();
            while let Some((cx, cz)) = q.pop() {
                mem.push((cx, cz));
                for (dx, dz) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                    let nx = cx as isize + dx;
                    let nz = cz as isize + dz;
                    if nx >= 0 && nz >= 0 && nx < grid as isize && nz < grid as isize {
                        let ni = (nz as usize) * grid + (nx as usize);
                        if cls[ni] == 3 && !vis[ni] {
                            vis[ni] = true;
                            q.push((nx as usize, nz as usize));
                        }
                    }
                }
            }
            if mem.len() < 2 {
                continue;
            }
            let (mut x_lo, mut x_hi, mut z_lo, mut z_hi) = (grid, 0, grid, 0);
            for &(mx, mz) in &mem {
                x_lo = x_lo.min(mx);
                x_hi = x_hi.max(mx);
                z_lo = z_lo.min(mz);
                z_hi = z_hi.max(mz);
            }
            let bw = ((x_hi - x_lo + 1) as f64 * step_x).round();
            let bd = ((z_hi - z_lo + 1) as f64 * step_z).round();
            let area = (mem.len() as f64 * step_x * step_z).round() as usize;
            let aspect = bw.max(bd) / bw.min(bd).max(1.0);
            if aspect >= 2.1 || bw.max(bd) >= 16.0 {
                paths_count += 1;
            }
            if area >= 25 && bw.min(bd) >= 5.0 {
                let cx = xa + (((x_lo + x_hi) as f64 * 0.5 + 0.5) * step_x).round() as i32;
                let cz = za + (((z_lo + z_hi) as f64 * 0.5 + 0.5) * step_z).round() as i32;
                nodes.push(json!({ "center_xz": [cx, cz], "area_m2": area }));
            }
        }
    }

    // 2. Edges (waterfront borders + steep cliff drops >= 5 blocks + building/nature transitions)
    let mut edge_cells = 0usize;
    for gz in 0..grid {
        for gx in 0..grid {
            let i = gz * grid + gx;
            if hy[i] == i32::MIN {
                continue;
            }
            let mut is_edge = false;
            for (dx, dz) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                let nx = gx as isize + dx;
                let nz = gz as isize + dz;
                if nx >= 0 && nz >= 0 && nx < grid as isize && nz < grid as isize {
                    let ni = (nz as usize) * grid + (nx as usize);
                    if (cls[i] == 4 && (cls[ni] == 1 || cls[ni] == 2))
                        || (hy[ni] > i32::MIN && (hy[i] - hy[ni]).abs() >= 5)
                    {
                        is_edge = true;
                        break;
                    }
                }
            }
            if is_edge {
                edge_cells += 1;
            }
        }
    }

    // 3. Districts (contiguous architectural clusters)
    let mut dvis = vec![false; grid * grid];
    let mut districts = 0usize;
    for gz in 0..grid {
        for gx in 0..grid {
            let idx = gz * grid + gx;
            if cls[idx] != 4 || dvis[idx] {
                continue;
            }
            let mut q = vec![(gx, gz)];
            dvis[idx] = true;
            let mut cnt = 0usize;
            while let Some((cx, cz)) = q.pop() {
                cnt += 1;
                for (dx, dz) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                    let nx = cx as isize + dx;
                    let nz = cz as isize + dz;
                    if nx >= 0 && nz >= 0 && nx < grid as isize && nz < grid as isize {
                        let ni = (nz as usize) * grid + (nx as usize);
                        if cls[ni] == 4 && !dvis[ni] {
                            dvis[ni] = true;
                            q.push((nx as usize, nz as usize));
                        }
                    }
                }
            }
            if cnt >= 2 {
                districts += 1;
            }
        }
    }

    // 4. Landmarks (vertical prominence peaks standing >= 6 blocks above median building skyline)
    bld_heights.sort_unstable();
    let median_bld_y = if !bld_heights.is_empty() {
        bld_heights[bld_heights.len() / 2]
    } else {
        64
    };
    let mut landmarks: Vec<Value> = Vec::new();
    for gz in 0..grid {
        for gx in 0..grid {
            let i = gz * grid + gx;
            if cls[i] == 4 && hy[i] >= median_bld_y + 6 {
                // Local maximum check within 3x3 grid
                let mut is_peak = true;
                for dz in -1isize..=1 {
                    for dx in -1isize..=1 {
                        let nx = gx as isize + dx;
                        let nz = gz as isize + dz;
                        if nx >= 0
                            && nz >= 0
                            && nx < grid as isize
                            && nz < grid as isize
                            && hy[(nz as usize) * grid + (nx as usize)] > hy[i]
                        {
                            is_peak = false;
                        }
                    }
                }
                if is_peak {
                    let wx = xa + ((gx as f64 + 0.5) * step_x).round() as i32;
                    let wz = za + ((gz as f64 + 0.5) * step_z).round() as i32;
                    landmarks.push(json!({
                        "pos": [wx, hy[i], wz],
                        "prominence_blocks": hy[i] - median_bld_y
                    }));
                }
            }
        }
    }
    landmarks.truncate(8);
    nodes.truncate(8);

    let mut legibility = 0i32;
    if paths_count >= 1 {
        legibility += 20;
    }
    if edge_cells >= 6 {
        legibility += 20;
    }
    if districts >= 1 {
        legibility += 20;
    }
    if !nodes.is_empty() {
        legibility += 20;
    }
    if !landmarks.is_empty() {
        legibility += 20;
    }

    let mut missing = Vec::new();
    if paths_count == 0 {
        missing.push("paths");
    }
    if edge_cells < 6 {
        missing.push("edges");
    }
    if districts == 0 {
        missing.push("districts");
    }
    if nodes.is_empty() {
        missing.push("nodes");
    }
    if landmarks.is_empty() {
        missing.push("landmarks");
    }

    json!({
        "legibility_score": legibility,
        "elements_present": 5 - missing.len(),
        "missing_elements": missing,
        "paths_detected": paths_count,
        "edge_cells": edge_cells,
        "districts_detected": districts,
        "nodes": nodes,
        "landmarks": landmarks,
        "median_building_skyline_y": median_bld_y
    })
}

// ============================================================================
// P0+P1+P2: Deterministic Morphogen Spec Compiler + Check -> on_fail Fallback Engine
// ============================================================================
