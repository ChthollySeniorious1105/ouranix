// Copyright (c) 2026 Ouranix Contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Closed-loop deterministic architectural defect fixer (`audit_craft` -> `ouranix_fix`).
//!
//! Converts structured defect codes produced by `run_craft_audit` / `audit_floating` / `audit_enclosure`
//! into concrete, reversible voxel repair operations (inside undoable transactions) and re-audits the
//! result so users & AI agents see transparent before/after deltas instead of opaque scores.

use crate::enclosure::run_enclosure_audit;
use crate::ops_geom::{op_inspect_region, op_replace_blocks};
use crate::resolve::{ResolveOpts, resolve_world_v1010};
use crate::weak_mode::run_craft_audit;
use crate::world::World;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Deserialize)]
pub struct CraftFixReq {
    /// Optional specific defect code to repair (e.g. `"FLOATING_BLOCKS"`, `"UNSUPPORTED_GRAVITY_BLOCKS"`,
    /// `"ROOF_PINHOLE"`, `"MONOTONE_WALL_NO_WEATHERING"`, `"UNREACHABLE_SEALED_INTERIOR"`, `"ALL"`).
    /// Omit or pass `"ALL"` to repair all auto-fixable defects.
    #[serde(default)]
    pub defect_code: Option<String>,
    /// Alias for `defect_code`
    #[serde(default)]
    pub defect_id: Option<String>,
    /// Optional `[x0, y0, z0, x1, y1, z1]` repair scope
    #[serde(default)]
    pub bounds: Option<[i32; 6]>,
    /// Preview planned fixes without mutating the world
    #[serde(default)]
    pub dry_run: bool,
    /// Max isolated floating debris cluster size eligible for removal (default 12 voxels)
    #[serde(default = "default_max_debris")]
    pub max_debris_size: usize,
    /// When `true` (default), drop masonry support pillars under large floating overhangs
    #[serde(default = "default_true")]
    pub support_overhangs: bool,
}

impl Default for CraftFixReq {
    fn default() -> Self {
        Self {
            defect_code: None,
            defect_id: None,
            bounds: None,
            dry_run: false,
            max_debris_size: default_max_debris(),
            support_overhangs: true,
        }
    }
}

fn default_max_debris() -> usize {
    12
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize)]
pub struct FixActionApplied {
    pub defect_code: String,
    pub voxels_changed: usize,
    pub summary: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sample_pos: Option<[i32; 3]>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuditSnapshotSummary {
    pub verdict: String,
    pub craft_score: i64,
    pub craft_grade: String,
    pub blocking_defects: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct FixDefectReport {
    pub ok: bool,
    pub dry_run: bool,
    pub before: AuditSnapshotSummary,
    pub after: AuditSnapshotSummary,
    pub fixed_count: usize,
    pub total_voxels_changed: usize,
    pub actions_applied: Vec<FixActionApplied>,
    pub remaining_defects: Vec<Value>,
}

fn extract_summary(audit: &Value) -> AuditSnapshotSummary {
    AuditSnapshotSummary {
        verdict: audit["verdict"].as_str().unwrap_or("UNKNOWN").to_string(),
        craft_score: audit["craft_score"].as_i64().unwrap_or(0),
        craft_grade: audit["craft_grade"].as_str().unwrap_or("D").to_string(),
        blocking_defects: audit["blocking_defects"]
            .as_array()
            .map(|a| a.len())
            .unwrap_or(0),
    }
}

fn non_falling_replacement(base_name: &str) -> &'static str {
    if base_name == "sand" {
        "smooth_sandstone"
    } else if base_name == "red_sand" {
        "smooth_red_sandstone"
    } else if base_name == "gravel" {
        "cobblestone"
    } else if base_name.ends_with("_concrete_powder") {
        // Fallback solid concrete
        match base_name {
            "white_concrete_powder" => "white_concrete",
            "light_gray_concrete_powder" => "light_gray_concrete",
            "gray_concrete_powder" => "gray_concrete",
            "black_concrete_powder" => "black_concrete",
            "brown_concrete_powder" => "brown_concrete",
            "red_concrete_powder" => "red_concrete",
            "orange_concrete_powder" => "orange_concrete",
            "yellow_concrete_powder" => "yellow_concrete",
            "lime_concrete_powder" => "lime_concrete",
            "green_concrete_powder" => "green_concrete",
            "cyan_concrete_powder" => "cyan_concrete",
            "light_blue_concrete_powder" => "light_blue_concrete",
            "blue_concrete_powder" => "blue_concrete",
            "purple_concrete_powder" => "purple_concrete",
            "magenta_concrete_powder" => "magenta_concrete",
            "pink_concrete_powder" => "pink_concrete",
            _ => "stone_bricks",
        }
    } else {
        "stone_bricks"
    }
}

fn weathering_palette_for(dominant: &str) -> Option<Vec<&'static str>> {
    match dominant {
        "stone_bricks" => Some(vec![
            "stone_bricks",
            "cracked_stone_bricks",
            "mossy_stone_bricks",
            "andesite",
        ]),
        "stone" => Some(vec!["stone", "andesite", "cobblestone", "stone_bricks"]),
        "cobblestone" => Some(vec![
            "cobblestone",
            "mossy_cobblestone",
            "andesite",
            "stone",
        ]),
        "bricks" => Some(vec!["bricks", "granite", "terracotta", "mud_bricks"]),
        "deepslate_bricks" => Some(vec![
            "deepslate_bricks",
            "cracked_deepslate_bricks",
            "deepslate_tiles",
            "polished_deepslate",
        ]),
        "deepslate_tiles" => Some(vec![
            "deepslate_tiles",
            "cracked_deepslate_tiles",
            "deepslate_bricks",
            "cobbled_deepslate",
        ]),
        "sandstone" | "smooth_sandstone" => Some(vec![
            "sandstone",
            "smooth_sandstone",
            "cut_sandstone",
            "birch_planks",
        ]),
        "white_concrete" | "quartz_block" | "calcite" => Some(vec![
            "calcite",
            "diorite",
            "smooth_quartz",
            "white_terracotta",
        ]),
        "oak_planks" => Some(vec!["oak_planks", "stripped_oak_log", "spruce_planks"]),
        "spruce_planks" => Some(vec![
            "spruce_planks",
            "stripped_spruce_log",
            "dark_oak_planks",
        ]),
        "dark_oak_planks" => Some(vec![
            "dark_oak_planks",
            "stripped_dark_oak_log",
            "spruce_planks",
        ]),
        _ => None,
    }
}

/// Returns true when a craft audit defect code has an automated deterministic fixer.
pub fn is_auto_fixable_code(code: &str) -> bool {
    matches!(
        code,
        "UNSUPPORTED_GRAVITY_BLOCKS"
            | "FLOATING_BLOCKS"
            | "ROOF_PINHOLE"
            | "ENCLOSURE_LEAK"
            | "WALL_CEILING_SEAM"
            | "UNJOINED_STAIR_CORNERS"
            | "MONOTONE_WALL_NO_WEATHERING"
            | "FLAT_MONOLITHIC_WALL"
            | "UNREACHABLE_SEALED_INTERIOR"
            | "LOW_LIGHTING"
            | "DARK_INTERIOR"
    )
}

/// Execute closed-loop defect repair on `world`, returning `(dirty_chunks, report)`.
pub fn run_craft_fix(
    world: &mut World,
    req: &CraftFixReq,
) -> Result<(HashSet<(i32, i32)>, FixDefectReport), String> {
    let bounds_arg = match req.bounds {
        Some(b) => json!({ "bounds": b }),
        None => json!({}),
    };
    let before_audit = run_craft_audit(world, &bounds_arg)?;
    let before_summary = extract_summary(&before_audit);

    let target_filter = req
        .defect_code
        .as_deref()
        .or(req.defect_id.as_deref())
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| !s.is_empty() && s != "ALL");

    let wants = |code: &str| -> bool {
        match target_filter.as_deref() {
            None => true,
            Some(f) => f == code,
        }
    };

    let present_codes: HashSet<String> = before_audit["blocking_defects"]
        .as_array()
        .into_iter()
        .flatten()
        .chain(before_audit["advisories"].as_array().into_iter().flatten())
        .filter_map(|d| d["code"].as_str().map(|s| s.to_ascii_uppercase()))
        .collect();

    let eff_bounds: [i32; 6] = before_audit["bounds"]
        .as_array()
        .and_then(|a| {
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
        })
        .unwrap_or_else(|| {
            world
                .occupied_bounds()
                .unwrap_or([-16, 60, -16, 16, 96, 16])
        });

    let mut dirty: HashSet<(i32, i32)> = HashSet::new();
    let mut actions: Vec<FixActionApplied> = Vec::new();

    // 1. UNSUPPORTED_GRAVITY_BLOCKS: replace unsupported falling sand/gravel/powder with solid equivalents
    if wants("UNSUPPORTED_GRAVITY_BLOCKS")
        && (present_codes.contains("UNSUPPORTED_GRAVITY_BLOCKS") || target_filter.is_some())
    {
        let fl_args = json!({
            "mode": "audit_floating",
            "bounds": eff_bounds,
            "auto_remove_max_size": 0,
        });
        let (fl, _) =
            op_inspect_region(world, &fl_args).unwrap_or_else(|_| (json!({}), HashSet::new()));
        let viols = fl["attachment_violations"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let mut targets: Vec<([i32; 3], String)> = Vec::new();
        for v in &viols {
            if v["rule"].as_str() == Some("gravity_support_below")
                && let Some(pos) = v["pos"].as_array()
                && pos.len() == 3
            {
                let p = [
                    pos[0].as_i64().unwrap_or(0) as i32,
                    pos[1].as_i64().unwrap_or(0) as i32,
                    pos[2].as_i64().unwrap_or(0) as i32,
                ];
                let bn = v["block"]
                    .as_str()
                    .unwrap_or("sand")
                    .strip_prefix("minecraft:")
                    .unwrap_or("sand")
                    .to_string();
                targets.push((p, bn));
            }
        }
        if !targets.is_empty() {
            let sample = targets.first().map(|(p, _)| *p);
            if !req.dry_run {
                world.begin_tx("ouranix_fix:UNSUPPORTED_GRAVITY_BLOCKS", false);
                for (p, bn) in &targets {
                    let repl = non_falling_replacement(bn);
                    let id = world.palette.get_or_insert(repl);
                    world.set_id(p[0], p[1], p[2], id);
                }
                dirty.extend(world.commit_tx());
            }
            actions.push(FixActionApplied {
                defect_code: "UNSUPPORTED_GRAVITY_BLOCKS".to_string(),
                voxels_changed: targets.len(),
                summary: format!(
                    "已将 {} 格无支撑重力方块（沙子/砂砾/粉末）替换为稳固同类非重力方块",
                    targets.len()
                ),
                sample_pos: sample,
            });
        }
    }

    // 2. FLOATING_BLOCKS: clean small detached debris & optionally shore up larger overhangs
    if wants("FLOATING_BLOCKS")
        && (present_codes.contains("FLOATING_BLOCKS") || target_filter.is_some())
    {
        let fl_args = json!({
            "mode": "audit_floating",
            "bounds": eff_bounds,
            "auto_remove_max_size": if req.dry_run { 0 } else { req.max_debris_size },
        });
        let (fl, fl_dirty) =
            op_inspect_region(world, &fl_args).unwrap_or_else(|_| (json!({}), HashSet::new()));
        let removed = fl["removed_voxels"].as_u64().unwrap_or(0) as usize;
        let mut supported = 0usize;
        let mut sample_pos: Option<[i32; 3]> = None;

        if !req.dry_run {
            dirty.extend(fl_dirty);
        }

        if req.support_overhangs
            && let Some(clusters) = fl["clusters"].as_array()
            && !clusters.is_empty()
        {
            let mut pillar_spots: Vec<([i32; 3], i32)> = Vec::new();
            let ground_y = before_audit["metrics"]["ground_y"].as_i64().unwrap_or(63) as i32;
            for c in clusters.iter().take(8) {
                if c["removed"].as_bool() == Some(true) {
                    continue;
                }
                if let Some(bb) = c["bbox"].as_array()
                    && bb.len() == 6
                {
                    let cx =
                        ((bb[0].as_i64().unwrap_or(0) + bb[3].as_i64().unwrap_or(0)) / 2) as i32;
                    let cy = bb[1].as_i64().unwrap_or(ground_y as i64) as i32;
                    let cz =
                        ((bb[2].as_i64().unwrap_or(0) + bb[5].as_i64().unwrap_or(0)) / 2) as i32;
                    if sample_pos.is_none() {
                        sample_pos = Some([cx, cy, cz]);
                    }
                    if cy > ground_y {
                        pillar_spots.push(([cx, cy - 1, cz], ground_y));
                    }
                }
            }
            if !pillar_spots.is_empty() {
                if !req.dry_run {
                    world.begin_tx("ouranix_fix:FLOATING_BLOCKS_SUPPORT", false);
                    let pil = world.palette.get_or_insert("stone_bricks");
                    for ([px, top_y, pz], gy) in &pillar_spots {
                        for wy in (*gy..=*top_y).rev() {
                            if world.get_id(*px, wy, *pz) != 0 {
                                break;
                            }
                            world.set_id(*px, wy, *pz, pil);
                            supported += 1;
                        }
                    }
                    dirty.extend(world.commit_tx());
                } else {
                    supported = pillar_spots.len();
                }
            }
        }
        if removed > 0 || supported > 0 {
            actions.push(FixActionApplied {
                defect_code: "FLOATING_BLOCKS".to_string(),
                voxels_changed: removed + supported,
                summary: format!(
                    "已清理 {} 格孤立浮空碎块，并为悬挑簇补充 {} 格落地支撑柱",
                    removed, supported
                ),
                sample_pos,
            });
        }
    }

    // 3. ROOF_PINHOLE / ENCLOSURE_LEAK / WALL_CEILING_SEAM: run watertight auto-seal + resolve_world
    let wants_enclosure = wants("ROOF_PINHOLE")
        || wants("ENCLOSURE_LEAK")
        || wants("WALL_CEILING_SEAM")
        || wants("UNJOINED_STAIR_CORNERS");
    let has_enclosure_issue = present_codes.contains("ROOF_PINHOLE")
        || present_codes.contains("ENCLOSURE_LEAK")
        || present_codes.contains("WALL_CEILING_SEAM")
        || present_codes.contains("UNJOINED_STAIR_CORNERS")
        || target_filter.is_none();
    if wants_enclosure && has_enclosure_issue {
        if !req.dry_run {
            let (res_rep, res_dirty) = resolve_world_v1010(
                world,
                &ResolveOpts {
                    bounds: Some(eff_bounds),
                    auto_stairs: true,
                    auto_waterlog: true,
                    auto_leaves: true,
                    auto_seal_roof: true,
                    auto_seal_seams: true,
                    seal_block: "",
                },
            );
            dirty.extend(res_dirty);
            let sealed = res_rep.roof_leaks_sealed + res_rep.seam_leaks_sealed;
            let conn = res_rep.stairs_joined
                + res_rep.walls_connected
                + res_rep.mod_blocks_connected
                + res_rep.leaves_persisted
                + res_rep.blocks_waterlogged;
            if sealed > 0 || conn > 0 {
                actions.push(FixActionApplied {
                    defect_code: if sealed > 0 {
                        "ENCLOSURE_LEAK".to_string()
                    } else {
                        "UNJOINED_STAIR_CORNERS".to_string()
                    },
                    voxels_changed: sealed + conn,
                    summary: format!(
                        "已自动补封 {} 格屋顶/墙缝漏风孔，并连接对齐 {} 格楼梯/栏杆/墙体/模组连接件",
                        sealed, conn
                    ),
                    sample_pos: Some([
                        (eff_bounds[0] + eff_bounds[3]) / 2,
                        eff_bounds[4],
                        (eff_bounds[2] + eff_bounds[5]) / 2,
                    ]),
                });
            }
        } else if let Ok(enc_rep) = run_enclosure_audit(world, &json!({ "bounds": eff_bounds })) {
            let pinholes = enc_rep["roof_pinholes"].as_u64().unwrap_or(0) as usize;
            let seams = enc_rep["wall_ceiling_seams"].as_u64().unwrap_or(0) as usize;
            if pinholes > 0 || seams > 0 {
                actions.push(FixActionApplied {
                    defect_code: "ENCLOSURE_LEAK".to_string(),
                    voxels_changed: pinholes + seams,
                    summary: format!(
                        "[预览] 将自动补封 {} 处屋顶针孔与 {} 处墙顶接缝",
                        pinholes, seams
                    ),
                    sample_pos: None,
                });
            }
        }
    }

    // 4. MONOTONE_WALL_NO_WEATHERING / FLAT_MONOLITHIC_WALL: apply subtle exposed baked_ao weathering
    if (wants("MONOTONE_WALL_NO_WEATHERING") || wants("FLAT_MONOLITHIC_WALL"))
        && (present_codes.contains("MONOTONE_WALL_NO_WEATHERING")
            || present_codes.contains("FLAT_MONOLITHIC_WALL")
            || target_filter.as_deref() == Some("MONOTONE_WALL_NO_WEATHERING"))
    {
        let ground_y = before_audit["metrics"]["ground_y"].as_i64().unwrap_or(63) as i32;
        let mut counts: HashMap<String, usize> = HashMap::new();
        for x in eff_bounds[0]..=eff_bounds[3] {
            for z in eff_bounds[2]..=eff_bounds[5] {
                for y in (ground_y + 1)..=eff_bounds[4] {
                    let id = world.get_id(x, y, z);
                    if id == 0 {
                        continue;
                    }
                    let vis = world.palette.vis(id);
                    if vis.shape == crate::palette::BlockShape::FullCube
                        && weathering_palette_for(&vis.base_name).is_some()
                    {
                        *counts.entry(vis.base_name.clone()).or_insert(0) += 1;
                    }
                }
            }
        }
        if let Some((dom_mat, dom_cnt)) = counts.into_iter().max_by_key(|(_, c)| *c)
            && dom_cnt >= 24
            && let Some(pal) = weathering_palette_for(&dom_mat)
        {
            if !req.dry_run {
                if let Ok((rep_val, d_rep)) = op_replace_blocks(
                    world,
                    &json!({
                        "from": dom_mat,
                        "to_palette": pal,
                        "gradient_mode": "baked_ao",
                        "only_exposed": true,
                        "exclude_gravity": true,
                        "full_cubes_only": true,
                        "bounds": [eff_bounds[0], ground_y + 1, eff_bounds[2], eff_bounds[3], eff_bounds[4], eff_bounds[5]],
                    }),
                ) {
                    let changed = rep_val["blocks_painted"]
                        .as_u64()
                        .or_else(|| rep_val["painted"].as_u64())
                        .or_else(|| rep_val["replaced"].as_u64())
                        .or_else(|| rep_val["changed"].as_u64())
                        .unwrap_or(0) as usize;
                    if changed > 0 {
                        dirty.extend(d_rep);
                        actions.push(FixActionApplied {
                            defect_code: "MONOTONE_WALL_NO_WEATHERING".to_string(),
                            voxels_changed: changed,
                            summary: format!(
                                "已对主外墙材质 `{}`（{} 格）施加表层 AO 质感做旧渐变（仅替换外露实心方块）",
                                dom_mat, changed
                            ),
                            sample_pos: Some([
                                (eff_bounds[0] + eff_bounds[3]) / 2,
                                ground_y + 3,
                                eff_bounds[5],
                            ]),
                        });
                    }
                }
            } else {
                actions.push(FixActionApplied {
                    defect_code: "MONOTONE_WALL_NO_WEATHERING".to_string(),
                    voxels_changed: dom_cnt / 2,
                    summary: format!("[预览] 将对主墙材质 `{}` 施加外露表层 AO 做旧渐变", dom_mat),
                    sample_pos: None,
                });
            }
        }
    }

    // 5. UNREACHABLE_SEALED_INTERIOR: open a clean 1x3 walkable arched doorway on the south front wall
    if wants("UNREACHABLE_SEALED_INTERIOR")
        && (present_codes.contains("UNREACHABLE_SEALED_INTERIOR")
            || target_filter.as_deref() == Some("UNREACHABLE_SEALED_INTERIOR"))
    {
        let ground_y = before_audit["metrics"]["ground_y"].as_i64().unwrap_or(63) as i32;
        let mid_x = (eff_bounds[0] + eff_bounds[3]) / 2;
        let mut wall_z: Option<i32> = None;
        for z in (eff_bounds[2]..=eff_bounds[5]).rev() {
            if world.get_id(mid_x, ground_y + 2, z) != 0 {
                wall_z = Some(z);
                break;
            }
        }
        if let Some(wz) = wall_z {
            if !req.dry_run {
                world.begin_tx("ouranix_fix:UNREACHABLE_SEALED_INTERIOR", false);
                let mut carved = 0usize;
                for dz in -1..=1 {
                    for dy in 1..=3 {
                        if world.get_id(mid_x, ground_y + dy, wz + dz) != 0 {
                            world.set_id(mid_x, ground_y + dy, wz + dz, 0);
                            carved += 1;
                        }
                    }
                }
                let step = world.palette.get_or_insert("stone_brick_slab[type=bottom]");
                world.set_id(mid_x, ground_y + 1, wz + 2, step);
                dirty.extend(world.commit_tx());
                actions.push(FixActionApplied {
                    defect_code: "UNREACHABLE_SEALED_INTERIOR".to_string(),
                    voxels_changed: carved + 1,
                    summary: format!(
                        "已在南立面 ({}, {}, {}) 开设可步行 1×3 入口门洞与踏步，打通室内外动线",
                        mid_x,
                        ground_y + 1,
                        wz
                    ),
                    sample_pos: Some([mid_x, ground_y + 1, wz]),
                });
            } else {
                actions.push(FixActionApplied {
                    defect_code: "UNREACHABLE_SEALED_INTERIOR".to_string(),
                    voxels_changed: 4,
                    summary: format!(
                        "[预览] 将在 ({}, {}, {}) 开设入口门洞以连通封闭室内",
                        mid_x,
                        ground_y + 1,
                        wz
                    ),
                    sample_pos: Some([mid_x, ground_y + 1, wz]),
                });
            }
        }
    }

    let after_audit = if req.dry_run {
        before_audit.clone()
    } else {
        run_craft_audit(world, &bounds_arg)?
    };
    let after_summary = extract_summary(&after_audit);
    let remaining_defects = after_audit["blocking_defects"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let total_voxels_changed: usize = actions.iter().map(|a| a.voxels_changed).sum();
    let fixed_count = actions.len();

    Ok((
        dirty,
        FixDefectReport {
            ok: true,
            dry_run: req.dry_run,
            before: before_summary,
            after: after_summary,
            fixed_count,
            total_voxels_changed,
            actions_applied: actions,
            remaining_defects,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn test_ouranix_fix_closes_gravity_floating_and_monotone_defects() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new_with_auto_mc_jar(&assets, false);
        let stone = w.palette.get_or_insert("stone");
        let sb = w.palette.get_or_insert("stone_bricks");
        let sand = w.palette.get_or_insert("sand");
        // Ground pad
        for x in -12..=12 {
            for z in -12..=12 {
                w.set_id(x, 63, z, stone);
            }
        }
        // Monotone box + doorway
        for x in -5..=5 {
            for z in -5..=5 {
                for y in 64..=71 {
                    let edge = x == -5 || x == 5 || z == -5 || z == 5 || y == 64 || y == 71;
                    if edge {
                        w.set_id(x, y, z, sb);
                    }
                }
            }
        }
        // Doorway + window opening with unsupported sand lintel above it + floating debris!
        w.set_id(0, 65, 5, 0);
        w.set_id(0, 66, 5, 0);
        w.set_id(5, 66, 0, 0);
        w.set_id(5, 67, 0, sand);
        w.set_id(0, 76, 0, sb);

        let (dirty, rep) = run_craft_fix(&mut w, &CraftFixReq::default()).unwrap();
        assert!(!dirty.is_empty());
        assert!(
            rep.fixed_count >= 2,
            "Expected >=2 repair actions, got {:?}",
            rep
        );
        assert!(
            rep.after.blocking_defects < rep.before.blocking_defects
                || rep.after.craft_score > rep.before.craft_score,
            "Fixer should strictly reduce blocking defects or improve craft_score: before={:?}, after={:?}",
            rep.before,
            rep.after
        );
        // Floating debris at (0,76,0) cleared & sand lintel at (5,67,0) converted to smooth_sandstone
        assert_eq!(w.get_id(0, 76, 0), 0);
        assert_eq!(
            w.palette.vis(w.get_id(5, 67, 0)).base_name,
            "smooth_sandstone"
        );
    }
}
