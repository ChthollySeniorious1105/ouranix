use super::{j_bool, j_f32, j_i32, j_str, value_noise2};
use crate::world::{BannerPattern, BlockEntityData, SlotItem, World};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

// --------------------------------------------------------------------------
// v0.4.1 Surgical Tools:
//   1) `ouranix_replace_blocks` — Region/sphere/world material swap & weathering
//      with automatic blockstate property preservation (stairs/slabs/logs/walls).
//   2) `ouranix_inspect_region` — 3D reader & auditor (`palette_stats`, `blocks`,
//      `slice_2d` ASCII cross-section, and `audit_floating` 3D BFS debris detector).
//   3) `ouranix_set_block_entity` — MC 1.21.11 signs, heraldry banners, chests,
//      barrels, chiseled bookshelves (auto-syncing slot_N_occupied), shelves & beacons.
// --------------------------------------------------------------------------

#[inline]
pub(super) fn hash3(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x.wrapping_mul(374761393))
        .wrapping_add(y.wrapping_mul(1442695041))
        .wrapping_add(z.wrapping_mul(668265263))
        .wrapping_add((seed as i32).wrapping_mul(1274126177)) as u32;
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    ((h ^ (h >> 16)) & 0xFFFF) as f32 / 65535.0
}

pub(super) fn glob_match(pat: &str, text: &str) -> bool {
    let p: Vec<char> = pat.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_p: Option<usize> = None;
    let mut star_t: usize = 0;
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_p = Some(pi);
            pi += 1;
            star_t = ti;
        } else if let Some(sp) = star_p {
            pi = sp + 1;
            star_t += 1;
            ti = star_t;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

fn state_family(base: &str) -> Option<&'static str> {
    if base.ends_with("_stairs") {
        Some("stairs")
    } else if base.ends_with("_slab") {
        Some("slab")
    } else if base.ends_with("_wall") {
        Some("wall")
    } else if base.ends_with("_fence_gate") {
        Some("fence_gate")
    } else if base.ends_with("_fence") {
        Some("fence")
    } else if base.ends_with("_trapdoor") {
        Some("trapdoor")
    } else if base.ends_with("_door") {
        Some("door")
    } else if base.ends_with("_leaves") {
        Some("leaves")
    } else if base.ends_with("_log")
        || base.ends_with("_wood")
        || base.ends_with("_stem")
        || base.ends_with("_hyphae")
        || base.ends_with("_pillar")
        || matches!(
            base,
            "basalt" | "polished_basalt" | "chain" | "bone_block" | "hay_block"
        )
    {
        Some("axis")
    } else if base.ends_with("_pane") || base.ends_with("_bars") {
        Some("pane")
    } else if base.ends_with("_wall_hanging_sign") {
        Some("wall_hanging_sign")
    } else if base.ends_with("_hanging_sign") {
        Some("hanging_sign")
    } else if base.ends_with("_wall_sign") {
        Some("wall_sign")
    } else if base.ends_with("_sign") {
        Some("sign")
    } else if base.ends_with("_wall_banner") {
        Some("wall_banner")
    } else if base.ends_with("_banner") {
        Some("banner")
    } else if base == "lantern" || base == "soul_lantern" || base.ends_with("_lantern") {
        Some("lantern")
    } else if base.ends_with("_button") {
        Some("button")
    } else if base.ends_with("_glazed_terracotta") {
        Some("glazed")
    } else if base.ends_with("_shelf") {
        Some("shelf")
    } else if base == "candle" || base.ends_with("_candle") {
        Some("candle")
    } else if base.ends_with("_bed") {
        Some("bed")
    } else if base.ends_with("_carpet") {
        Some("carpet")
    } else {
        None
    }
}

pub(super) fn matches_any_pattern(patterns: &[String], full_spec: &str, base_name: &str) -> bool {
    let spec_short = full_spec.strip_prefix("minecraft:").unwrap_or(full_spec);
    for pat in patterns {
        if pat.contains('[') {
            if glob_match(pat, spec_short) {
                return true;
            }
        } else if glob_match(pat, base_name) {
            return true;
        }
    }
    false
}

const MAX_BOUNDS_SCAN_VOLUME: i64 = 64_000_000;

pub(super) fn parse_bounds_args(
    world: &World,
    args: &Value,
) -> Result<(i32, i32, i32, i32, i32, i32), String> {
    let raw = if let Some(arr) = args.get("bounds").and_then(|v| v.as_array()) {
        if arr.len() == 6 {
            let x0 = arr[0].as_i64().unwrap_or(0) as i32;
            let y0 = arr[1].as_i64().unwrap_or(0) as i32;
            let z0 = arr[2].as_i64().unwrap_or(0) as i32;
            let x1 = arr[3].as_i64().unwrap_or(0) as i32;
            let y1 = arr[4].as_i64().unwrap_or(0) as i32;
            let z1 = arr[5].as_i64().unwrap_or(0) as i32;
            Some((
                x0.min(x1),
                x0.max(x1),
                y0.min(y1),
                y0.max(y1),
                z0.min(z1),
                z0.max(z1),
            ))
        } else {
            None
        }
    } else if args.get("x0").is_some() || args.get("x1").is_some() {
        let x0 = j_i32(args, "x0", -32);
        let x1 = j_i32(args, "x1", 32);
        let y0 = j_i32(args, "y0", world.min_y_limit);
        let y1 = j_i32(args, "y1", world.max_y_limit);
        let z0 = j_i32(args, "z0", -32);
        let z1 = j_i32(args, "z1", 32);
        Some((
            x0.min(x1),
            x0.max(x1),
            y0.min(y1),
            y0.max(y1),
            z0.min(z1),
            z0.max(z1),
        ))
    } else {
        world
            .info()
            .bounds
            .map(|b| (b.min_x, b.max_x, b.min_y, b.max_y, b.min_z, b.max_z))
    };
    let (ax0, ax1, ay0, ay1, az0, az1) =
        raw.ok_or_else(|| "World is empty and no bounds (x0..z1) were provided".to_string())?;
    let vol = ((ax1 as i64) - (ax0 as i64) + 1)
        .saturating_mul((ay1 as i64) - (ay0 as i64) + 1)
        .saturating_mul((az1 as i64) - (az0 as i64) + 1);
    if vol <= 0 || vol > MAX_BOUNDS_SCAN_VOLUME {
        return Err(format!(
            "Operation bounds volume {} exceeds safety cap of {} voxels; pass smaller explicit bounds.",
            vol, MAX_BOUNDS_SCAN_VOLUME
        ));
    }
    Ok((ax0, ax1, ay0, ay1, az0, az1))
}

pub fn op_replace_blocks(
    world: &mut World,
    args: &Value,
) -> Result<(serde_json::Value, HashSet<(i32, i32)>), String> {
    // 0. Ouranix v1.0.0 CIELAB Perceptual Hex Gradient Solver & Painterly AO / Directional Light Painting!
    let solve_only = j_bool(args, "solve_palette_only", false);
    let grad_stops: Vec<String> = args
        .get("gradient_stops")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let macro_painting = j_bool(args, "macro_painting", false);
    let grad_mode = {
        let raw = args
            .get("gradient_mode")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_lowercase();
        if raw.is_empty() && macro_painting {
            "macro_tripartite".to_string()
        } else {
            raw
        }
    };

    if solve_only {
        // Expose CIELAB `palette_harmony` directly on MCP (both 51-tool & 14-tool weak profiles!)
        // so weak-mode & audit_craft recommendations are 100% directly callable with zero dangling tools.
        if args.get("anchor").is_some()
            || args.get("harmony").is_some()
            || args.get("seed_block").is_some()
            || args.get("color").is_some()
        {
            let mut solved = crate::color_gradient::solve_palette_harmony(world, args)?;
            if let Some(obj) = solved.as_object_mut() {
                obj.insert("ok".to_string(), serde_json::json!(true));
                obj.insert("mode".to_string(), serde_json::json!("palette_harmony"));
            }
            return Ok((solved, HashSet::new()));
        }
        let req = crate::color_gradient::SolveGradientReq {
            world_id: None,
            stops: grad_stops,
            steps: j_i32(args, "gradient_steps", 6).clamp(2, 16) as usize,
            full_cubes_only: j_bool(args, "full_cubes_only", true),
            exclude_gravity: j_bool(args, "exclude_gravity", false),
            exclude_emissive: j_bool(args, "exclude_emissive", true),
            exclude_transparent: j_bool(args, "exclude_transparent", true),
            include_mods: j_bool(args, "include_mods", true),
            allow_duplicates: j_bool(args, "allow_duplicates", false),
            max_roughness: j_f32(args, "max_roughness", 0.26),
            face: j_str(args, "face", "side").to_string(),
        };
        let solved = crate::color_gradient::solve_color_gradient(world, &req)?;
        return Ok((
            serde_json::to_value(solved)
                .map_err(|e| format!("Serialize solved color gradient failed: {}", e))?,
            HashSet::new(),
        ));
    }

    let masonry_coursing_flag = j_bool(args, "masonry_coursing", false);
    let weathering_causes_arg: Vec<String> = match args.get("weathering_causes") {
        Some(Value::String(s)) if !s.trim().is_empty() => s
            .split(',')
            .map(|x| x.trim().to_string())
            .filter(|x| !x.is_empty())
            .collect(),
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
            .filter(|s| !s.is_empty())
            .collect(),
        _ => Vec::new(),
    };
    let is_physical_masonry_mode = masonry_coursing_flag
        || !weathering_causes_arg.is_empty()
        || matches!(
            grad_mode.as_str(),
            "masonry_coursing" | "weathering_causes" | "physical_weathering" | "coursed_weathering"
        );

    crate::mcp::contracts::validate_world_block_args(world, "ouranix_replace_blocks", args)?;
    let to_arg = args.get("to").or_else(|| args.get("to_block"));
    if is_physical_masonry_mode
        || !grad_mode.is_empty()
        || (!grad_stops.is_empty() && to_arg.is_none() && args.get("to_palette").is_none())
    {
        // Parse optional bounds
        let bounds_opt = if args.get("bounds").is_some() || args.get("x0").is_some() {
            let (x0, x1, y0, y1, z0, z1) = parse_bounds_args(world, args)?;
            Some([x0, y0, z0, x1, y1, z1])
        } else {
            None
        };
        // Parse optional `to_palette` strings
        let pal_vec: Vec<String> = args
            .get("to_palette")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|it| {
                        it.as_str().map(|s| s.trim().to_string()).or_else(|| {
                            it.get("block")
                                .and_then(|b| b.as_str())
                                .map(|s| s.trim().to_string())
                        })
                    })
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        // Parse optional `mask` or build one from `from`
        let mut mask_opt: Option<crate::sculpt_tools::BrushMask> = args
            .get("mask")
            .and_then(|v| serde_json::from_value(v.clone()).ok());
        let mut from_list: Vec<String> = Vec::new();
        match args.get("from").or_else(|| args.get("from_block")) {
            Some(Value::String(s)) if !s.trim().is_empty() && s.trim() != "*" => {
                from_list.push(s.trim().to_string())
            }
            Some(Value::Array(arr)) => {
                for it in arr {
                    if let Some(s) = it.as_str()
                        && !s.trim().is_empty()
                        && s.trim() != "*"
                    {
                        from_list.push(s.trim().to_string());
                    }
                }
            }
            _ => {}
        }
        if !from_list.is_empty() {
            let m = mask_opt.get_or_insert_with(Default::default);
            if m.include_blocks.is_empty() {
                m.include_blocks = from_list;
            }
        }
        let sun_dir = args
            .get("sun_dir")
            .and_then(|v| v.as_array())
            .and_then(|a| {
                if a.len() == 3 {
                    Some([
                        a[0].as_f64()? as f32,
                        a[1].as_f64()? as f32,
                        a[2].as_f64()? as f32,
                    ])
                } else {
                    None
                }
            });
        if is_physical_masonry_mode {
            let eff_coursing = masonry_coursing_flag
                || matches!(
                    grad_mode.as_str(),
                    "masonry_coursing" | "coursed_weathering"
                );
            let eff_causes = if !weathering_causes_arg.is_empty() {
                weathering_causes_arg
            } else if matches!(
                grad_mode.as_str(),
                "weathering_causes" | "physical_weathering" | "coursed_weathering"
            ) {
                vec!["all".to_string()]
            } else {
                Vec::new()
            };
            let phys_req = crate::color_gradient_weathering::PhysicalWeatheringReq {
                bounds: bounds_opt,
                palette: pal_vec,
                stops: grad_stops,
                steps: j_i32(args, "gradient_steps", 5).clamp(2, 16) as usize,
                masonry_coursing: eff_coursing,
                weathering_causes: eff_causes,
                max_cluster_run: j_i32(args, "max_cluster_run", 10).clamp(0, 64) as usize,
                base_field_ratio: j_f32(args, "base_field_ratio", 0.30),
                course_min_len: j_i32(args, "course_min_len", 2).clamp(2, 6),
                course_max_len: j_i32(args, "course_max_len", 5).clamp(2, 8),
                weathering_strength: j_f32(args, "weathering_strength", 0.80),
                only_exposed: j_bool(args, "only_exposed", true),
                preserve_properties: j_bool(args, "preserve_properties", true),
                exclude_gravity: j_bool(args, "exclude_gravity", false),
                mask: mask_opt,
                seed: j_i32(args, "seed", 2026) as u32,
            };
            let (res, dirty) =
                crate::color_gradient_weathering::paint_physical_masonry_and_weathering(
                    world, &phys_req,
                )?;
            return Ok((
                serde_json::to_value(res)
                    .map_err(|e| format!("Serialize physical weathering report failed: {}", e))?,
                dirty,
            ));
        }

        let paint_req = crate::color_gradient::PaintGradientReq {
            world_id: None,
            bounds: bounds_opt,
            palette: pal_vec,
            stops: grad_stops,
            steps: j_i32(args, "gradient_steps", 6).clamp(2, 16) as usize,
            mode: if grad_mode.is_empty() {
                "vertical".to_string()
            } else {
                grad_mode
            },
            invert: j_bool(args, "gradient_invert", false),
            sun_dir,
            noise_strength: j_f32(
                args,
                "gradient_jitter",
                if macro_painting { 0.26 } else { 0.16 },
            ),
            noise_scale: j_f32(
                args,
                "noise_scale",
                if macro_painting { 0.055 } else { 0.18 },
            )
            .max(0.03),
            only_exposed: j_bool(args, "only_exposed", true),
            preserve_properties: j_bool(args, "preserve_properties", true),
            exclude_gravity: j_bool(args, "exclude_gravity", false),
            mask: mask_opt,
            seed: j_i32(args, "seed", 2026) as u32,
        };
        let (res, dirty) = crate::color_gradient::paint_gradient_region(world, &paint_req)?;
        return Ok((
            serde_json::to_value(res)
                .map_err(|e| format!("Serialize painted gradient report failed: {}", e))?,
            dirty,
        ));
    }

    // 1. Parse source `from` / `from_block` pattern(s)
    let mut from_pats: Vec<String> = Vec::new();
    match args.get("from").or_else(|| args.get("from_block")) {
        Some(Value::String(s)) => {
            let p = s.trim().to_lowercase();
            let p = p.strip_prefix("minecraft:").unwrap_or(&p).to_string();
            if !p.is_empty() {
                from_pats.push(p);
            }
        }
        Some(Value::Array(arr)) => {
            for item in arr {
                if let Some(s) = item.as_str() {
                    let p = s.trim().to_lowercase();
                    let p = p.strip_prefix("minecraft:").unwrap_or(&p).to_string();
                    if !p.is_empty() {
                        from_pats.push(p);
                    }
                }
            }
        }
        _ => {}
    }
    if from_pats.is_empty() {
        return Err("ouranix_replace_blocks requires 'from' (or 'from_block': block name, wildcard like '*_stairs', or array)".into());
    }

    // 2. Parse target `to` / `to_block` or weighted `to_palette`
    let mut targets: Vec<(String, f32)> = Vec::new();
    let palette_arr = args
        .get("to_palette")
        .and_then(|v| v.as_array())
        .or_else(|| to_arg.and_then(|v| v.as_array()));
    if let Some(arr) = palette_arr {
        for item in arr {
            if let Some(s) = item.as_str() {
                if !s.trim().is_empty() {
                    targets.push((s.trim().to_string(), 1.0));
                }
            } else if let Some(obj) = item.as_object()
                && let Some(b) = obj.get("block").and_then(|v| v.as_str())
            {
                let w = obj.get("weight").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
                if !b.trim().is_empty() && w > 0.0 {
                    targets.push((b.trim().to_string(), w));
                }
            }
        }
    }
    if targets.is_empty()
        && let Some(to_s) = to_arg.and_then(|v| v.as_str())
        && !to_s.trim().is_empty()
    {
        targets.push((to_s.trim().to_string(), 1.0));
    }
    if targets.is_empty() {
        return Err(
            "ouranix_replace_blocks requires 'to' / 'to_block' (string) or 'to_palette' (array)"
                .into(),
        );
    }
    let total_w: f32 = targets.iter().map(|t| t.1).sum::<f32>().max(1e-6);
    let mut cum_targets: Vec<(String, f32)> = Vec::with_capacity(targets.len());
    let mut acc = 0.0f32;
    for (b, w) in targets {
        acc += w / total_w;
        cum_targets.push((b, acc));
    }
    if let Some(last) = cum_targets.last_mut() {
        last.1 = 1.01;
    }

    let probability = j_f32(args, "probability", 1.0).clamp(0.0, 1.0);
    let noise_scale = j_f32(args, "noise_scale", 0.0).max(0.0);
    let only_exposed = j_bool(args, "only_exposed", false);
    let preserve_props = j_bool(args, "preserve_properties", true);
    let y_gradient = j_bool(args, "y_gradient", false);
    let gradient_invert = j_bool(args, "gradient_invert", false);
    let gradient_jitter = j_f32(args, "gradient_jitter", 0.18).clamp(0.0, 0.5);
    let y_range_opt = args
        .get("y_range")
        .and_then(|v| v.as_array())
        .and_then(|a| {
            if a.len() >= 2 {
                let a0 = a[0].as_i64()? as i32;
                let a1 = a[1].as_i64()? as i32;
                Some((a0.min(a1), a0.max(a1)))
            } else {
                None
            }
        });
    let seed = j_i32(args, "seed", 2026) as u32;

    // 3. Determine shape & bounding box
    let shape = if let Some(sh) = args.get("shape").and_then(|v| v.as_str()) {
        sh.trim().to_lowercase()
    } else if args.get("radius").is_some() {
        "sphere".to_string()
    } else if args.get("x0").is_some() || args.get("x1").is_some() || args.get("bounds").is_some() {
        "box".to_string()
    } else {
        "world".to_string()
    };

    let (xa, xb, ya, yb, za, zb, sphere_opt) = if shape == "sphere" {
        let cx = j_i32(args, "cx", 0);
        let cy = j_i32(args, "cy", 72);
        let cz = j_i32(args, "cz", 0);
        let r = j_f32(args, "radius", 16.0).clamp(1.0, 256.0);
        let ri = r.ceil() as i32;
        (
            cx - ri,
            cx + ri,
            cy - ri,
            cy + ri,
            cz - ri,
            cz + ri,
            Some((cx as f32, cy as f32, cz as f32, r * r)),
        )
    } else if shape == "box" {
        let (x0, x1, y0, y1, z0, z1) = parse_bounds_args(world, args)?;
        (x0, x1, y0, y1, z0, z1, None)
    } else {
        // Whole world
        (
            i32::MIN / 2,
            i32::MAX / 2,
            world.min_y_limit,
            world.max_y_limit,
            i32::MIN / 2,
            i32::MAX / 2,
            None,
        )
    };

    // Pre-cache matching palette IDs
    let mut match_cache: HashMap<u16, bool> = HashMap::new();
    for id in 1..(world.palette.id_to_vis.len() as u16) {
        let vis = world.palette.vis(id);
        let m = matches_any_pattern(&from_pats, &vis.full_spec, &vis.base_name);
        match_cache.insert(id, m);
    }

    // Collect edits first (clean read pass so `only_exposed` & borrow checking are rock-solid)
    let mut pending: Vec<(i32, i32, i32, u16, usize)> = Vec::new();
    let mut scanned_non_air = 0usize;

    let is_water_or_air = |w: &World, x: i32, y: i32, z: i32| -> bool {
        let nid = w.get_id(x, y, z);
        if nid == 0 {
            return true;
        }
        w.palette.vis(nid).base_name == "water"
    };

    // Fast path: iterate only populated chunks/sections intersecting the bounds
    let chunk_keys: Vec<(i32, i32)> = if shape == "world" {
        world.chunks.keys().copied().collect()
    } else {
        let cx0 = xa.div_euclid(16);
        let cx1 = xb.div_euclid(16);
        let cz0 = za.div_euclid(16);
        let cz1 = zb.div_euclid(16);
        world
            .chunks
            .keys()
            .copied()
            .filter(|&(cx, cz)| cx >= cx0 && cx <= cx1 && cz >= cz0 && cz <= cz1)
            .collect()
    };

    let sy_lo = ya.div_euclid(16);
    let sy_hi = yb.div_euclid(16);
    let (grad_y0, grad_y1) = if let Some((g0, g1)) = y_range_opt {
        (g0, g1)
    } else if shape == "world" {
        if let Some(occ) = world.occupied_bounds() {
            (occ[1], occ[4])
        } else {
            (ya, yb)
        }
    } else {
        (ya, yb)
    };
    let grad_span = ((grad_y1 - grad_y0).max(1)) as f32;

    for (cx, cz) in chunk_keys {
        let Some(col) = world.chunks.get(&(cx, cz)) else {
            continue;
        };
        let bx0 = cx * 16;
        let bz0 = cz * 16;
        for (&sy, sec) in col.sections.range(sy_lo..=sy_hi) {
            if sec.non_air == 0 {
                continue;
            }
            let by0 = sy * 16;
            for ly in 0..16 {
                let wy = by0 + ly as i32;
                if wy < ya || wy > yb {
                    continue;
                }
                for lz in 0..16 {
                    let wz = bz0 + lz as i32;
                    if wz < za || wz > zb {
                        continue;
                    }
                    for lx in 0..16 {
                        let wx = bx0 + lx as i32;
                        if wx < xa || wx > xb {
                            continue;
                        }
                        let old_id = sec.get(lx, ly, lz);
                        if old_id == 0 {
                            continue;
                        }
                        if let Some((scx, scy, scz, r2)) = sphere_opt {
                            let dx = wx as f32 - scx;
                            let dy = wy as f32 - scy;
                            let dz = wz as f32 - scz;
                            if dx * dx + dy * dy + dz * dz > r2 {
                                continue;
                            }
                        }
                        scanned_non_air += 1;
                        if !match_cache.get(&old_id).copied().unwrap_or(false) {
                            continue;
                        }
                        if only_exposed {
                            let exposed = is_water_or_air(world, wx + 1, wy, wz)
                                || is_water_or_air(world, wx - 1, wy, wz)
                                || is_water_or_air(world, wx, wy + 1, wz)
                                || is_water_or_air(world, wx, wy - 1, wz)
                                || is_water_or_air(world, wx, wy, wz + 1)
                                || is_water_or_air(world, wx, wy, wz - 1);
                            if !exposed {
                                continue;
                            }
                        }
                        if probability < 0.9999 {
                            let roll = if noise_scale > 0.0 {
                                let n = value_noise2(
                                    wx as f32 + wy as f32 * 0.37,
                                    wz as f32 - wy as f32 * 0.29,
                                    noise_scale,
                                    seed,
                                );
                                0.65 * n + 0.35 * hash3(wx, wy, wz, seed.wrapping_add(17))
                            } else {
                                hash3(wx, wy, wz, seed)
                            };
                            if roll > probability {
                                continue;
                            }
                        }
                        // Pick target index from weighted palette (or directional Y-gradient!)
                        let tidx = if cum_targets.len() == 1 {
                            0
                        } else if y_gradient {
                            let mut t = ((wy - grad_y0) as f32 / grad_span).clamp(0.0, 1.0);
                            if gradient_invert {
                                t = 1.0 - t;
                            }
                            let n_jit = if gradient_jitter > 1e-4 {
                                let ns = if noise_scale > 0.0 { noise_scale } else { 3.2 };
                                let n = value_noise2(
                                    wx as f32 + wy as f32 * 0.25,
                                    wz as f32 - wy as f32 * 0.25,
                                    ns,
                                    seed.wrapping_add(97),
                                );
                                let h = hash3(wx, wy, wz, seed.wrapping_add(131));
                                ((0.65 * n + 0.35 * h) - 0.5) * 2.0 * gradient_jitter
                            } else {
                                0.0
                            };
                            let pick_t = (t + n_jit).clamp(0.0, 0.9999);
                            cum_targets
                                .iter()
                                .position(|ct| pick_t <= ct.1)
                                .unwrap_or(cum_targets.len() - 1)
                        } else {
                            let pick_r = if noise_scale > 0.0 {
                                let n = value_noise2(
                                    wx as f32 - wy as f32 * 0.31,
                                    wz as f32 + wy as f32 * 0.43,
                                    noise_scale.max(2.0),
                                    seed.wrapping_add(97),
                                );
                                (0.60 * n + 0.40 * hash3(wx, wy, wz, seed.wrapping_add(131)))
                                    .clamp(0.0, 0.9999)
                            } else {
                                hash3(wx, wy, wz, seed.wrapping_add(131))
                            };
                            cum_targets
                                .iter()
                                .position(|t| pick_r <= t.1)
                                .unwrap_or(cum_targets.len() - 1)
                        };
                        pending.push((wx, wy, wz, old_id, tidx));
                    }
                }
            }
        }
    }

    // Resolve target IDs with intelligent `preserve_properties` caching
    let mut id_map: HashMap<(u16, usize), u16> = HashMap::new();
    let mut resolved_edits: Vec<(i32, i32, i32, u16)> = Vec::with_capacity(pending.len());
    for (wx, wy, wz, old_id, tidx) in pending {
        let new_id = if let Some(&nid) = id_map.get(&(old_id, tidx)) {
            nid
        } else {
            let target_raw = &cum_targets[tidx].0;
            let t_norm = target_raw.trim().to_lowercase();
            let t_short = t_norm.strip_prefix("minecraft:").unwrap_or(&t_norm);
            let nid = if t_short == "air" || t_short == "cave_air" || t_short == "void_air" {
                0
            } else if preserve_props && !t_short.contains('[') {
                let src_vis = world.palette.vis(old_id);
                let src_base = src_vis.base_name.clone();
                let src_spec = src_vis.full_spec.clone();
                let dst_base = t_short;
                let compat = src_base == dst_base
                    || (state_family(&src_base).is_some()
                        && state_family(&src_base) == state_family(dst_base));
                if compat {
                    if let Some(br) = src_spec.find('[') {
                        let combined = format!("{}{}", target_raw, &src_spec[br..]);
                        world.palette.get_or_insert(&combined)
                    } else {
                        world.palette.get_or_insert(target_raw)
                    }
                } else {
                    world.palette.get_or_insert(target_raw)
                }
            } else {
                world.palette.get_or_insert(target_raw)
            };
            id_map.insert((old_id, tidx), nid);
            nid
        };
        if new_id != old_id {
            resolved_edits.push((wx, wy, wz, new_id));
        }
    }

    let replaced_count = resolved_edits.len();
    let dirty = if replaced_count > 0 {
        world.begin_tx("replace_blocks", replaced_count > 60_000);
        for (wx, wy, wz, nid) in resolved_edits {
            world.set_id(wx, wy, wz, nid);
        }
        world.commit_tx()
    } else {
        HashSet::new()
    };

    Ok((
        serde_json::json!({
            "ok": true,
            "shape": shape,
            "scanned_non_air": scanned_non_air,
            "replaced_blocks": replaced_count,
            "dirty_chunks": dirty.len(),
            "preserve_properties": preserve_props
        }),
        dirty,
    ))
}

fn infer_be_kind(explicit: &str, base: &str) -> String {
    let e = explicit.trim().to_lowercase();
    if !e.is_empty() {
        return e;
    }
    if base.ends_with("_hanging_sign") {
        "hanging_sign".into()
    } else if base.ends_with("_sign") {
        "sign".into()
    } else if base.ends_with("_banner") {
        "banner".into()
    } else if base == "chiseled_bookshelf" {
        "chiseled_bookshelf".into()
    } else if base.ends_with("_shelf") {
        "shelf".into()
    } else if base == "chest" || base == "trapped_chest" {
        "chest".into()
    } else if base == "barrel" {
        "barrel".into()
    } else if base == "beacon" {
        "beacon".into()
    } else if base.contains("copycat_byte")
        || base.contains("copycat_half_panel")
        || base.contains("copycat_board")
    {
        "multistate_copycat".into()
    } else if base.contains("copycat") {
        "copycat".into()
    } else {
        base.to_string()
    }
}

fn default_block_for_be_kind(kind: &str) -> Option<&'static str> {
    match kind {
        "sign" => Some("oak_sign"),
        "hanging_sign" => Some("oak_hanging_sign"),
        "banner" => Some("white_banner"),
        "chest" => Some("chest"),
        "barrel" => Some("barrel"),
        "chiseled_bookshelf" => Some("chiseled_bookshelf[facing=north]"),
        "shelf" => Some("oak_shelf[facing=north]"),
        "beacon" => Some("beacon"),
        "copycat" => Some("create:copycat_panel[facing=up]"),
        "multistate_copycat" | "copycat_byte" => Some("copycats:copycat_byte"),
        _ => None,
    }
}

fn extract_facing(full_spec: &str) -> String {
    if let Some(br) = full_spec.find('[') {
        let inner = full_spec[br + 1..].trim_end_matches(']');
        for kv in inner.split(',') {
            if let Some(rest) = kv.trim().strip_prefix("facing=")
                && matches!(rest, "north" | "south" | "east" | "west")
            {
                return rest.to_string();
            }
        }
    }
    "north".to_string()
}

pub fn op_set_block_entity(
    world: &mut World,
    args: &Value,
) -> Result<(serde_json::Value, HashSet<(i32, i32)>), String> {
    let entries: Vec<&Value> = if let Some(arr) = args.get("entries").and_then(|v| v.as_array()) {
        if arr.is_empty() {
            return Err("ouranix_set_block_entity 'entries' array cannot be empty".into());
        }
        arr.iter().collect()
    } else {
        vec![args]
    };

    world.begin_tx("set_block_entity", false);
    let mut configured = 0usize;
    let mut placed_blocks = 0usize;
    let mut summary: Vec<Value> = Vec::new();

    for entry in entries {
        let x = entry
            .get("x")
            .and_then(|v| v.as_i64())
            .ok_or("Missing integer 'x'")? as i32;
        let y = entry
            .get("y")
            .and_then(|v| v.as_i64())
            .ok_or("Missing integer 'y'")? as i32;
        let z = entry
            .get("z")
            .and_then(|v| v.as_i64())
            .ok_or("Missing integer 'z'")? as i32;

        let explicit_kind = j_str(entry, "kind", "");
        let kind_lc = explicit_kind.trim().to_lowercase();
        if matches!(
            kind_lc.as_str(),
            "item_frame" | "glow_item_frame" | "painting" | "armor_stand"
        ) {
            let facing_str = j_str(entry, "facing", "south").trim().to_lowercase();
            let (facing_byte, default_pos, default_rot) = match kind_lc.as_str() {
                "item_frame" | "glow_item_frame" => match facing_str.as_str() {
                    "down" => (
                        0u8,
                        [x as f64 + 0.5, y as f64 + 0.96875, z as f64 + 0.5],
                        [0.0f32, 90.0],
                    ),
                    "up" => (
                        1u8,
                        [x as f64 + 0.5, y as f64 + 0.03125, z as f64 + 0.5],
                        [0.0, -90.0],
                    ),
                    "north" => (
                        2u8,
                        [x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.96875],
                        [180.0, 0.0],
                    ),
                    "west" => (
                        4u8,
                        [x as f64 + 0.96875, y as f64 + 0.5, z as f64 + 0.5],
                        [90.0, 0.0],
                    ),
                    "east" => (
                        5u8,
                        [x as f64 + 0.03125, y as f64 + 0.5, z as f64 + 0.5],
                        [-90.0, 0.0],
                    ),
                    _ => (
                        3u8,
                        [x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.03125],
                        [0.0, 0.0],
                    ), // south
                },
                "painting" => match facing_str.as_str() {
                    "west" => (
                        1u8,
                        [x as f64 + 0.96875, y as f64 + 0.5, z as f64 + 0.5],
                        [90.0, 0.0],
                    ),
                    "north" => (
                        2u8,
                        [x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.96875],
                        [180.0, 0.0],
                    ),
                    "east" => (
                        3u8,
                        [x as f64 + 0.03125, y as f64 + 0.5, z as f64 + 0.5],
                        [-90.0, 0.0],
                    ),
                    _ => (
                        0u8,
                        [x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.03125],
                        [0.0, 0.0],
                    ), // south
                },
                _ => {
                    let yaw = entry
                        .get("yaw")
                        .or_else(|| entry.get("rotation"))
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0) as f32;
                    (0u8, [x as f64 + 0.5, y as f64, z as f64 + 0.5], [yaw, 0.0])
                }
            };
            let pos = if let Some(arr) = entry.get("pos").and_then(|v| v.as_array())
                && arr.len() >= 3
            {
                [
                    arr[0].as_f64().unwrap_or(default_pos[0]),
                    arr[1].as_f64().unwrap_or(default_pos[1]),
                    arr[2].as_f64().unwrap_or(default_pos[2]),
                ]
            } else {
                default_pos
            };
            let item_id = entry
                .get("item_id")
                .or_else(|| entry.get("item"))
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_lowercase())
                .filter(|s| !s.is_empty());
            let item_rotation = entry
                .get("item_rotation")
                .and_then(|v| v.as_i64())
                .unwrap_or(0)
                .rem_euclid(8) as u8;
            let map_id = entry
                .get("map_id")
                .and_then(|v| v.as_i64())
                .map(|v| v as i32);
            let variant = entry
                .get("variant")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_lowercase())
                .filter(|s| !s.is_empty());
            let mut equipment = std::collections::BTreeMap::new();
            if let Some(obj) = entry.get("equipment").and_then(|v| v.as_object()) {
                for (k, v) in obj {
                    if let Some(s) = v.as_str()
                        && !s.trim().is_empty()
                    {
                        equipment.insert(k.trim().to_lowercase(), s.trim().to_lowercase());
                    }
                }
            }
            let seq = world.vanilla_entities.len() + 1;
            let ve_id = entry
                .get("id")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("ve-{}-{}", kind_lc, seq));
            let ve = crate::world::VanillaEntity {
                id: ve_id.clone(),
                kind: kind_lc.clone(),
                pos,
                block_pos: if kind_lc == "armor_stand" {
                    None
                } else {
                    Some([x, y, z])
                },
                facing: facing_byte,
                rotation: default_rot,
                item_id,
                item_rotation,
                map_id,
                variant,
                invisible: j_bool(entry, "invisible", false),
                fixed: j_bool(entry, "fixed", false),
                small: j_bool(entry, "small", false),
                show_arms: j_bool(entry, "show_arms", false),
                no_base_plate: j_bool(entry, "no_base_plate", false),
                equipment,
                tag: j_str(entry, "tag", "").trim().to_string(),
            };
            world.push_vanilla_entity(ve);
            configured += 1;
            if summary.len() < 32 {
                summary.push(
                    serde_json::json!({ "x": x, "y": y, "z": z, "kind": kind_lc, "id": ve_id }),
                );
            }
            continue;
        }

        if let Some(blk) = entry.get("block").and_then(|v| v.as_str()) {
            if !blk.trim().is_empty() {
                let bid = world.palette.get_or_insert(blk.trim());
                world.set_id(x, y, z, bid);
                placed_blocks += 1;
            }
        } else if world.get_id(x, y, z) == 0 {
            if let Some(def_blk) = default_block_for_be_kind(&explicit_kind.trim().to_lowercase()) {
                let bid = world.palette.get_or_insert(def_blk);
                world.set_id(x, y, z, bid);
                placed_blocks += 1;
            } else {
                let _ = world.commit_tx();
                return Err(format!(
                    "No block exists at ({},{},{}); specify 'block' (e.g. 'oak_sign[rotation=8]', 'blue_wall_banner[facing=south]', 'chiseled_bookshelf[facing=north]')",
                    x, y, z
                ));
            }
        }

        let cur_id = world.get_id(x, y, z);
        let cur_base = world.palette.vis(cur_id).base_name.clone();
        let cur_spec = world.palette.vis(cur_id).full_spec.clone();
        let kind = infer_be_kind(explicit_kind, &cur_base);

        // Parse sign lines
        let parse_lines = |k: &str| -> Vec<String> {
            entry
                .get(k)
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .take(4)
                        .map(|s| s.as_str().unwrap_or("").to_string())
                        .collect()
                })
                .unwrap_or_default()
        };
        let mut front_lines = parse_lines("front_lines");
        if front_lines.is_empty() {
            front_lines = parse_lines("lines");
        }
        let back_lines = parse_lines("back_lines");
        let text_color = j_str(entry, "text_color", "black").trim().to_lowercase();
        let glowing = j_bool(entry, "glowing", false);

        // Parse heraldry banner patterns: [["cross","yellow"], ...] OR [{"pattern":"cross","color":"yellow"}]
        let mut patterns: Vec<BannerPattern> = Vec::new();
        if let Some(arr) = entry.get("patterns").and_then(|v| v.as_array()) {
            for p in arr {
                if let Some(pair) = p.as_array() {
                    if pair.len() >= 2 {
                        let pat = pair[0].as_str().unwrap_or("").trim().to_lowercase();
                        let col = pair[1].as_str().unwrap_or("white").trim().to_lowercase();
                        if !pat.is_empty() {
                            patterns.push(BannerPattern {
                                pattern: pat,
                                color: col,
                            });
                        }
                    }
                } else if let Some(obj) = p.as_object() {
                    let pat = obj
                        .get("pattern")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_lowercase();
                    let col = obj
                        .get("color")
                        .and_then(|v| v.as_str())
                        .unwrap_or("white")
                        .trim()
                        .to_lowercase();
                    if !pat.is_empty() {
                        patterns.push(BannerPattern {
                            pattern: pat,
                            color: col,
                        });
                    }
                }
            }
        }

        // Parse container/bookshelf/shelf items
        let mut items: Vec<SlotItem> = Vec::new();
        if let Some(arr) = entry.get("items").and_then(|v| v.as_array()) {
            for (idx, it) in arr.iter().enumerate() {
                if let Some(s) = it.as_str() {
                    if !s.trim().is_empty() {
                        items.push(SlotItem {
                            slot: idx as i8,
                            id: s.trim().to_lowercase(),
                            count: 1,
                        });
                    }
                } else if let Some(obj) = it.as_object() {
                    let slot = obj
                        .get("slot")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(idx as i64) as i8;
                    let id = obj
                        .get("id")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_lowercase();
                    let count = obj
                        .get("count")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(1)
                        .clamp(1, 64) as i32;
                    if !id.is_empty() {
                        items.push(SlotItem { slot, id, count });
                    }
                }
            }
        }

        let custom_name = entry
            .get("custom_name")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty());

        // Auto-sync visual `slot_N_occupied=true` blockstate on `chiseled_bookshelf` so books show in-game!
        if cur_base == "chiseled_bookshelf" && !items.is_empty() {
            let facing = extract_facing(&cur_spec);
            let mut occ = [false; 6];
            for it in &items {
                if it.slot >= 0 && (it.slot as usize) < 6 {
                    occ[it.slot as usize] = true;
                }
            }
            let updated_spec = format!(
                "chiseled_bookshelf[facing={},slot_0_occupied={},slot_1_occupied={},slot_2_occupied={},slot_3_occupied={},slot_4_occupied={},slot_5_occupied={}]",
                facing, occ[0], occ[1], occ[2], occ[3], occ[4], occ[5]
            );
            let nid = world.palette.get_or_insert(&updated_spec);
            world.set_id(x, y, z, nid);
            placed_blocks += 1;
        }

        // Parse Create / Copycats+ sub-voxel material payload (`material`, `consumed_item`, `material_data`, `be_id`)
        let copycat = {
            let mat_opt = entry
                .get("material")
                .or_else(|| entry.get("Material"))
                .and_then(|v| {
                    v.as_str().map(|s| s.to_string()).or_else(|| {
                        v.get("Name")
                            .or_else(|| v.get("name"))
                            .and_then(|n| n.as_str())
                            .map(|s| s.to_string())
                    })
                })
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let consumed_opt = entry
                .get("consumed_item")
                .or_else(|| entry.get("consumedItem"))
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let mut mat_map = std::collections::BTreeMap::new();
            if let Some(md_obj) = entry
                .get("material_data")
                .or_else(|| entry.get("materials"))
                .and_then(|v| v.as_object())
            {
                for (part_key, pv) in md_obj {
                    let (pm, pi) = if let Some(s) = pv.as_str() {
                        (s.trim().to_string(), None)
                    } else if let Some(po) = pv.as_object() {
                        let m = po
                            .get("material")
                            .or_else(|| po.get("Material"))
                            .and_then(|v| {
                                v.as_str().map(|s| s.to_string()).or_else(|| {
                                    v.get("Name")
                                        .or_else(|| v.get("name"))
                                        .and_then(|n| n.as_str())
                                        .map(|s| s.to_string())
                                })
                            })
                            .unwrap_or_default();
                        let ci = po
                            .get("consumed_item")
                            .or_else(|| po.get("consumedItem"))
                            .and_then(|v| v.as_str())
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty());
                        (m.trim().to_string(), ci)
                    } else {
                        (String::new(), None)
                    };
                    if !pm.is_empty() {
                        mat_map.insert(
                            part_key.clone(),
                            crate::world::CopycatSubMaterial {
                                material: pm,
                                consumed_item: pi,
                            },
                        );
                    }
                }
            }
            if mat_opt.is_some()
                || !mat_map.is_empty()
                || kind.contains("copycat")
                || cur_base.contains("copycat")
            {
                let default_be_id = if !mat_map.is_empty()
                    || cur_base.contains("copycat_byte")
                    || cur_base.contains("copycat_half_panel")
                    || cur_base.contains("copycat_board")
                {
                    "copycats:multistate_copycat"
                } else if cur_spec.starts_with("copycats:") {
                    "copycats:copycat"
                } else {
                    "create:copycat"
                };
                let be_id = entry
                    .get("be_id")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(default_be_id)
                    .to_string();
                Some(crate::world::CopycatData {
                    be_id,
                    material: mat_opt,
                    consumed_item: consumed_opt,
                    material_data: mat_map,
                })
            } else {
                None
            }
        };

        let align_items_to_bottom = j_bool(entry, "align_items_to_bottom", false);
        let data = BlockEntityData {
            kind: kind.clone(),
            front_lines,
            back_lines,
            text_color,
            glowing,
            patterns,
            items,
            custom_name,
            skull: None,
            align_items_to_bottom,
            copycat,
            ..Default::default()
        };
        world.set_block_entity(x, y, z, data);
        configured += 1;
        if summary.len() < 32 {
            summary.push(serde_json::json!({ "x": x, "y": y, "z": z, "kind": kind }));
        }
    }

    let dirty = world.commit_tx();
    if dirty.is_empty() && configured > 0 {
        world.revision = world.revision.wrapping_add(1);
    }

    Ok((
        serde_json::json!({
            "ok": true,
            "configured": configured,
            "placed_or_updated_blocks": placed_blocks,
            "total_custom_block_entities": world.block_entities.len(),
            "total_vanilla_entities": world.vanilla_entities.len(),
            "dirty_chunks": dirty.len(),
            "entries": summary
        }),
        dirty,
    ))
}
