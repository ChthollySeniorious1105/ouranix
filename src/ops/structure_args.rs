use super::blocks::validate_box_bounds;
use super::structures_core::{build_cyl_tower, build_plinth};
use super::structures_roofs::{
    build_roof_dome, build_roof_gable, build_roof_hip, build_roof_mound, build_roof_pagoda,
    build_roof_spire,
};
use super::structures_site::{
    build_arch_bridge, build_chimney, build_colonnade, build_courtyard_wall, build_gear_wheel,
    build_mega_spire, build_staircase,
};
use super::{j_f32, j_i32, j_str};
use crate::world::World;
use serde_json::{Value, json};
use std::collections::HashSet;

pub use ouranix_mcp::structure_kinds::{
    VALID_BUILD_STRUCTURE_KINDS, known_args_for_structure_kind,
};

fn edit_distance_str(a: &str, b: &str) -> usize {
    let ab: Vec<char> = a.chars().collect();
    let bb: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=bb.len()).collect();
    let mut curr = vec![0usize; bb.len() + 1];
    for (i, &ac) in ab.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &bc) in bb.iter().enumerate() {
            let cost = if ac == bc { 0 } else { 1 };
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[bb.len()]
}

fn suggest_structure_kind(raw: &str) -> Option<&'static str> {
    let mut best: Option<(&'static str, usize)> = None;
    for &cand in VALID_BUILD_STRUCTURE_KINDS {
        let d = edit_distance_str(raw, cand);
        if d <= 5 && best.map(|(_, bd)| d < bd).unwrap_or(true) {
            best = Some((cand, d));
        }
    }
    best.map(|(k, _)| k)
}

fn unknown_kind_error(kind: &str) -> String {
    let hint = suggest_structure_kind(kind)
        .map(|s| format!(" Did you mean '{}'?", s))
        .unwrap_or_default();
    format!(
        "Unknown build_structure kind '{}'.{} Supported primary kinds: hall_box, cyl_tower, plinth, courtyard_wall, colonnade, arch_bridge, staircase, roof_gable, roof_hip, roof_pagoda, roof_dome, roof_spire, parametric_roof, parametric_vault, east_asian_roof, chinese_column_grid, multi_wing_roof, cga_facade, macro_massing, site_grounding, site_connector, terrain_grade, seam_blend, urban_parcel_fabric, morphogen_spec, interior_structure, interior_staircase, roof_truss, tree, garden_rock, waterfall, garden_path, garden_bridge.",
        kind, hint
    )
}

const STRUCTURE_DISPATCHER_META_KEYS: &[&str] = &[
    "kind",
    "op",
    "world_id",
    "world",
    "part_id",
    "label",
    "see",
    "see_mode",
    "see_preset",
    "compact",
    "op_id",
    "dry_run",
    "expected_revision",
    "agent_id",
    "replace_part",
];

pub struct NormalizedStructureArgs {
    pub args: Value,
    pub aliased_args: serde_json::Map<String, Value>,
    pub ignored_args: Vec<String>,
    pub warnings: Vec<String>,
}

/// Normalize safe, unambiguous parameter aliases for `build_structure` (e.g. `w`/`d` -> `rx=w/2`/`rz=d/2`
/// on `east_asian_roof` & `roof_mound`, `h` -> `height`/`max_h`, `radius` <-> `r`, `x`/`z` -> `cx`/`cz`)
/// and report ANY remaining unrecognized keys in `ignored_args` + `warnings` so LLM parameter mistakes
/// are NEVER silently swallowed!
pub fn normalize_build_structure_args(kind: &str, args: &Value) -> NormalizedStructureArgs {
    let known = known_args_for_structure_kind(kind);
    let known_set: HashSet<&'static str> = known.iter().copied().collect();
    let mut normalized = args.clone();
    let mut aliased_args = serde_json::Map::new();
    let mut consumed_aliases: HashSet<String> = HashSet::new();

    if let Some(map) = normalized.as_object_mut() {
        let orig_keys: Vec<String> = map.keys().cloned().collect();
        let has_key = |m: &serde_json::Map<String, Value>, k: &str| m.contains_key(k);

        // 1. Half-extent radial roofs & rocks: `w`/`width` -> `rx = max(min_r, w/2)`, `d`/`depth` -> `rz = max(min_r, d/2)`
        let is_half_extent_kind = matches!(
            kind,
            "east_asian_roof"
                | "feiyan_roof"
                | "cruciform_xieshan"
                | "roof_mound"
                | "garden_rock"
                | "taihu_rock"
                | "rockery"
                | "boulder"
        );
        if is_half_extent_kind {
            let min_r: i64 = if matches!(
                kind,
                "east_asian_roof" | "feiyan_roof" | "cruciform_xieshan"
            ) {
                4
            } else {
                2
            };
            if !has_key(map, "rx") {
                for src in ["w", "width"] {
                    if let Some(n) = map.get(src).and_then(|v| v.as_f64())
                        && n > 0.0
                    {
                        let half = ((n / 2.0).round() as i64).clamp(min_r, 96);
                        map.insert("rx".to_string(), json!(half));
                        aliased_args.insert(
                            src.to_string(),
                            json!(format!("rx={} (half of {}={})", half, src, n)),
                        );
                        consumed_aliases.insert(src.to_string());
                        break;
                    }
                }
            }
            if !has_key(map, "rz") {
                for src in ["d", "depth"] {
                    if let Some(n) = map.get(src).and_then(|v| v.as_f64())
                        && n > 0.0
                    {
                        let half = ((n / 2.0).round() as i64).clamp(min_r, 96);
                        map.insert("rz".to_string(), json!(half));
                        aliased_args.insert(
                            src.to_string(),
                            json!(format!("rz={} (half of {}={})", half, src, n)),
                        );
                        consumed_aliases.insert(src.to_string());
                        break;
                    }
                }
            }
        }

        // 2. Intuitive direct dimension, coordinate, radius, and roof-block aliases
        let mut try_direct_alias = |from: &str, to: &str| {
            if !known_set.contains(from)
                && known_set.contains(to)
                && !has_key(map, to)
                && let Some(val) = map.get(from).cloned()
            {
                map.insert(to.to_string(), val.clone());
                aliased_args.insert(from.to_string(), json!(format!("{}={}", to, val)));
                consumed_aliases.insert(from.to_string());
            }
        };
        try_direct_alias("width", "w");
        try_direct_alias("depth", "d");
        try_direct_alias("w", "width");
        try_direct_alias("h", "height");
        try_direct_alias("height", "h");
        if kind == "roof_hip" {
            try_direct_alias("h", "max_h");
            try_direct_alias("height", "max_h");
        }
        try_direct_alias("radius", "r");
        try_direct_alias("r", "radius");
        try_direct_alias("x", "cx");
        try_direct_alias("z", "cz");
        try_direct_alias("y", "cy");
        try_direct_alias("cy", "y");
        if matches!(
            kind,
            "roof_gable" | "roof_hip" | "roof_pagoda" | "roof_dome" | "roof_spire"
        ) {
            try_direct_alias("block", "roof");
            try_direct_alias("roof_block", "roof");
        } else if matches!(kind, "parametric_roof" | "curved_roof") {
            try_direct_alias("roof_block", "roof");
        }

        // 3. Collect any original keys that are NOT metadata, NOT consumed aliases, and NOT known by this kind!
        let mut ignored_args: Vec<String> = orig_keys
            .into_iter()
            .filter(|k| {
                !STRUCTURE_DISPATCHER_META_KEYS.contains(&k.as_str())
                    && !consumed_aliases.contains(k)
                    && !known_set.contains(k.as_str())
            })
            .collect();
        ignored_args.sort();
        ignored_args.dedup();

        let mut warnings = Vec::new();
        if !ignored_args.is_empty() {
            let formatted: Vec<String> = ignored_args
                .iter()
                .map(|bad| {
                    let mut best: Option<(&'static str, usize)> = None;
                    for &cand in &known {
                        let dist = edit_distance_str(bad, cand);
                        if dist <= 3 && best.map(|(_, bd)| dist < bd).unwrap_or(true) {
                            best = Some((cand, dist));
                        }
                    }
                    if let Some((hint, _)) = best {
                        format!("'{}' (did you mean '{}'?)", bad, hint)
                    } else {
                        format!("'{}'", bad)
                    }
                })
                .collect();
            warnings.push(format!(
                "Ignored unrecognized argument(s) for build_structure kind '{}': {}.",
                kind,
                formatted.join(", ")
            ));
        }

        return NormalizedStructureArgs {
            args: normalized,
            aliased_args,
            ignored_args,
            warnings,
        };
    }

    NormalizedStructureArgs {
        args: normalized,
        aliased_args,
        ignored_args: Vec::new(),
        warnings: Vec::new(),
    }
}

/// Supports: plinth, hall_box, cyl_tower, roof_gable, roof_hip, roof_pagoda, roof_dome,
///           roof_spire, roof_mound, arch_bridge, colonnade, staircase, chimney, gear_wheel,
///           tree, waterfall, courtyard_wall, mega_spire, parametric/macro/botanical compilers!
pub fn op_build_structure(world: &mut World, args: &Value) -> Result<HashSet<(i32, i32)>, String> {
    op_build_structure_with_report(world, args).map(|(dirty, _)| dirty)
}

pub type StructureBuildResult = (HashSet<(i32, i32)>, Option<Value>);

pub fn op_build_structure_with_report(
    world: &mut World,
    args: &Value,
) -> Result<StructureBuildResult, String> {
    crate::mcp::contracts::validate_dims_and_coords("ouranix_build_structure", args)?;
    let kind = j_str(args, "kind", j_str(args, "op", "hall_box"))
        .trim()
        .to_lowercase();
    if !VALID_BUILD_STRUCTURE_KINDS.contains(&kind.as_str()) {
        return Err(unknown_kind_error(&kind));
    }
    let norm = normalize_build_structure_args(&kind, args);
    crate::mcp::contracts::validate_world_block_args(world, "ouranix_build_structure", &norm.args)?;
    let massive = matches!(
        kind.as_str(),
        "mega_spire"
            | "crown_rotunda"
            | "gothic_nave"
            | "gothic_portal_facade"
            | "resonance_plaza"
            | "palace_wing"
            | "rhythm_viaduct"
            | "lace_spire"
            | "macro_massing"
            | "urban_parcel_fabric"
            | "multi_wing_roof"
            | "site_connector"
            | "adaptive_path"
            | "terrain_grade"
            | "slope_grade"
            | "seam_blend"
            | "blend_seams"
            | "east_asian_roof"
            | "feiyan_roof"
            | "cruciform_xieshan"
            | "chinese_column_grid"
            | "timber_column_grid"
            | "zhuwang"
            | "morphogen_spec"
            | "morphogen"
    );
    let tx_lbl = norm
        .args
        .get("label")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("build_{}", kind));
    world.begin_tx(&tx_lbl, massive);
    let mut report = match execute_structure_inner(world, &kind, &norm.args) {
        Ok(rep) => rep,
        Err(e) => {
            let _ = world.commit_tx();
            return Err(e);
        }
    };
    if !norm.ignored_args.is_empty() || !norm.aliased_args.is_empty() || !norm.warnings.is_empty() {
        let mut rep_obj = match report.take() {
            Some(Value::Object(m)) => m,
            Some(other) => {
                let mut m = serde_json::Map::new();
                m.insert("result".to_string(), other);
                m
            }
            None => serde_json::Map::new(),
        };
        if !norm.ignored_args.is_empty() {
            rep_obj.insert("ignored_args".to_string(), json!(norm.ignored_args));
        }
        if !norm.aliased_args.is_empty() {
            rep_obj.insert("aliased_args".to_string(), Value::Object(norm.aliased_args));
        }
        if !norm.warnings.is_empty() {
            let mut existing = rep_obj
                .get("warnings")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            for w in norm.warnings {
                existing.push(Value::String(w));
            }
            rep_obj.insert("warnings".to_string(), Value::Array(existing));
        }
        report = Some(Value::Object(rep_obj));
    }
    Ok((world.commit_tx(), report))
}

/// Batch-execute a complete multi-op architectural blueprint in ONE atomic Undo/Redo transaction!
pub fn op_build_blueprint(world: &mut World, args: &Value) -> Result<HashSet<(i32, i32)>, String> {
    let ops = match args.get("ops").and_then(|v| v.as_array()) {
        Some(a) => a,
        None => return Err("Missing required 'ops' array for ouranix_build_blueprint".to_string()),
    };
    // Pre-validate every op's kind, dimensions, coordinates, and block specs BEFORE opening a transaction!
    let mut normalized_ops: Vec<(String, Value)> = Vec::with_capacity(ops.len());
    for (idx, op) in ops.iter().enumerate() {
        let kind = j_str(op, "op", j_str(op, "kind", "")).trim().to_lowercase();
        if kind.is_empty() {
            return Err(format!("Blueprint ops[{}] is missing 'op'/'kind'", idx));
        }
        if !VALID_BUILD_STRUCTURE_KINDS.contains(&kind.as_str()) {
            return Err(format!(
                "Blueprint ops[{}]: {}",
                idx,
                unknown_kind_error(&kind)
            ));
        }
        crate::mcp::contracts::validate_dims_and_coords("ouranix_build_structure", op)
            .map_err(|e| format!("Blueprint ops[{}]: {}", idx, e))?;
        let norm = normalize_build_structure_args(&kind, op);
        crate::mcp::contracts::validate_world_block_args(
            world,
            "ouranix_build_structure",
            &norm.args,
        )
        .map_err(|e| format!("Blueprint ops[{}]: {}", idx, e))?;
        normalized_ops.push((kind, norm.args));
    }
    let title = j_str(args, "title", "blueprint");
    world.begin_tx(title, normalized_ops.len() > 15);
    for (idx, (kind, op_args)) in normalized_ops.iter().enumerate() {
        if let Err(e) = execute_structure_inner(world, kind, op_args) {
            let _ = world.commit_tx();
            return Err(format!("Blueprint ops[{}] ('{}') failed: {}", idx, kind, e));
        }
    }
    Ok(world.commit_tx())
}

fn execute_structure_inner(
    world: &mut World,
    kind: &str,
    args: &Value,
) -> Result<Option<Value>, String> {
    match kind {
        "site_grounding" | "grounding" => {
            return Ok(Some(crate::macro_arch::build_site_grounding(world, args)));
        }
        "site_connector" | "adaptive_path" => {
            return Ok(Some(crate::macro_arch::build_site_connector(world, args)));
        }
        "terrain_grade" | "slope_grade" => {
            return Ok(Some(crate::macro_arch::build_terrain_grade(world, args)));
        }
        "seam_blend" | "blend_seams" => {
            return Ok(Some(crate::macro_arch::build_seam_blend(world, args)));
        }
        "cga_facade" | "meso_facade" => {
            return Ok(Some(crate::macro_arch::build_cga_facade(world, args)));
        }
        "multi_wing_roof" | "valley_roof" => {
            return Ok(Some(crate::macro_arch::build_multi_wing_roof(world, args)));
        }
        "east_asian_roof" | "feiyan_roof" | "cruciform_xieshan" => {
            return Ok(Some(crate::enclosure::build_east_asian_roof(world, args)));
        }
        "chinese_column_grid" | "timber_column_grid" | "zhuwang" => {
            return Ok(Some(crate::enclosure::build_chinese_column_grid(
                world, args,
            )));
        }
        "macro_massing" | "greybox_massing" => {
            return Ok(Some(crate::macro_arch::build_macro_massing(world, args)));
        }
        "urban_parcel_fabric" | "parcel_fabric" => {
            return Ok(Some(crate::macro_arch::build_urban_parcel_fabric(
                world, args,
            )));
        }
        "morphogen_spec" | "morphogen" => {
            return Ok(Some(crate::morphogen::run_morphogen_spec(world, args)));
        }
        "interior_structure" | "auto_interior" => {
            return Ok(Some(
                crate::arch_geom::build_interior_structure_with_report(world, args),
            ));
        }
        "tree" | "custom_tree" | "botanical_tree" => {
            return Ok(Some(crate::botanical::build_custom_tree_with_report(
                world, args,
            )));
        }
        "garden_rock" | "taihu_rock" | "rockery" | "boulder" => {
            return Ok(Some(crate::botanical::build_garden_rock_with_report(
                world, args,
            )));
        }
        "waterfall" | "cascade_waterfall" | "garden_waterfall" => {
            return Ok(Some(crate::botanical::build_waterfall_with_report(
                world, args,
            )));
        }
        "garden_path" | "stepping_stones" | "winding_path" => {
            return Ok(Some(crate::botanical::build_garden_path_with_report(
                world, args,
            )));
        }
        "garden_bridge" | "zigzag_bridge" | "timber_bridge" => {
            return Ok(Some(crate::botanical::build_garden_bridge_with_report(
                world, args,
            )));
        }
        _ => {}
    }
    match kind {
        "plinth" => build_plinth(world, args),
        "hall_box" => {
            if let Some(rep) = super::structures_core::build_hall_box_with_preset(world, args) {
                return Ok(Some(rep));
            }
        }
        "cyl_tower" => build_cyl_tower(world, args),
        "roof_gable" => build_roof_gable(world, args),
        "roof_hip" => build_roof_hip(world, args),
        "roof_pagoda" => build_roof_pagoda(world, args),
        "roof_dome" => build_roof_dome(world, args),
        "roof_spire" => build_roof_spire(world, args),
        "roof_mound" => build_roof_mound(world, args),
        "arch_bridge" => build_arch_bridge(world, args),
        "colonnade" => build_colonnade(world, args),
        "staircase" => build_staircase(world, args),
        "chimney" => build_chimney(world, args),
        "gear_wheel" => build_gear_wheel(world, args),
        "courtyard_wall" => build_courtyard_wall(world, args),
        "mega_spire" => build_mega_spire(world, args),
        // General-Purpose Style-Agnostic Parametric Architectural Geometry & Interior Structural Solvers!
        "parametric_roof" | "curved_roof" => crate::arch_geom::build_parametric_roof(world, args),
        "parametric_vault" | "vault" | "rose_tracery" => {
            crate::arch_geom::build_parametric_vault(world, args)
        }
        "interior_staircase" | "spiral_staircase" | "switchback_staircase" => {
            return Ok(Some(
                crate::arch_geom::build_interior_staircase_with_report(world, args),
            ));
        }
        "roof_truss" | "roof_trusses" => crate::arch_geom::build_roof_truss(world, args),
        "fill_box" | "voxel_box" => {
            let x0 = j_i32(args, "x0", 0);
            let y0 = j_i32(args, "y0", 64);
            let z0 = j_i32(args, "z0", 0);
            let x1 = j_i32(args, "x1", x0);
            let y1 = j_i32(args, "y1", y0);
            let z1 = j_i32(args, "z1", z0);
            let (ax0, ax1, ay0, ay1, az0, az1, _) = validate_box_bounds(
                [x0, y0, z0],
                [x1, y1, z1],
                world.min_y_limit,
                world.max_y_limit,
            )?;
            let bid = world
                .palette
                .get_or_insert(j_str(args, "block", "stone_bricks"));
            for x in ax0..=ax1 {
                for y in ay0..=ay1 {
                    for z in az0..=az1 {
                        world.set_id(x, y, z, bid);
                    }
                }
            }
        }
        "voxel_ring" => {
            let cx = j_i32(args, "cx", 0);
            let cy = j_i32(args, "cy", 80).clamp(world.min_y_limit, world.max_y_limit);
            let cz = j_i32(args, "cz", 0);
            let r = j_f32(args, "r", 10.0).clamp(2.0, 256.0);
            let th = j_f32(args, "thickness", 1.2).clamp(0.5, 32.0);
            let bid = world
                .palette
                .get_or_insert(j_str(args, "block", "sea_lantern"));
            let ri = (r + th).ceil() as i32 + 1;
            for dx in -ri..=ri {
                for dz in -ri..=ri {
                    if (((dx * dx + dz * dz) as f32).sqrt() - r).abs() <= th * 0.65 {
                        world.set_id(cx + dx, cy, cz + dz, bid);
                    }
                }
            }
        }
        _ => return Err(unknown_kind_error(kind)),
    }
    Ok(None)
}
