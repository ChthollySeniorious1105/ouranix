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
    #[serde(default, alias = "code")]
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
    pub blocking_defects: usize,
    pub advisory_defects: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct FixDefectReport {
    pub ok: bool,
    pub dry_run: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub candidate_positions: Vec<[i32; 3]>,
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
        blocking_defects: audit["blocking_defects"]
            .as_array()
            .map(|a| a.len())
            .unwrap_or(0),
        advisory_defects: audit["advisories"].as_array().map(|a| a.len()).unwrap_or(0),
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
            | "ENCLOSURE_LEAKS"
            | "WALL_CEILING_SEAM"
            | "UNJOINED_STAIR_CORNERS"
            | "MONOTONE_WALL_NO_WEATHERING"
            | "FLAT_MONOLITHIC_WALL"
            | "UNREACHABLE_SEALED_INTERIOR"
            | "UNREACHABLE_UPPER_FLOOR"
            | "LOW_LIGHTING"
            | "DARK_INTERIOR"
    )
}

#[derive(Debug, Clone)]
struct DoorCandidate {
    face: &'static str,
    face_zh: &'static str,
    is_z: bool,
    out_sign: i32,
    u_start: i32,
    inner_edge: i32,
    wall_out: i32,
    landing_end: i32,
    door_floor_y: i32,
}

impl DoorCandidate {
    fn pos_at(&self, du: i32, y: i32, axis_coord: i32) -> [i32; 3] {
        if self.is_z {
            [self.u_start + du, y, axis_coord]
        } else {
            [axis_coord, y, self.u_start + du]
        }
    }

    fn wall_sample_pos(&self) -> [i32; 3] {
        self.pos_at(0, self.door_floor_y, self.wall_out)
    }
}

fn is_solid_non_air(world: &World, x: i32, y: i32, z: i32) -> bool {
    let id = world.get_id(x, y, z);
    if id == 0 {
        return false;
    }
    let vis = world.palette.vis(id);
    !vis.is_water && !vis.base_name.ends_with("_leaves")
}

/// Inspect the actual sheltered hollow interior inside `eff_bounds` to find the true ground-floor
/// standing elevation `door_floor_y` (immune to misestimated `metrics.ground_y` in no-terrain scenes
/// and immune to high overhanging roof/attic cavities above `story_cap`) and produce up to 4
/// exterior-facing wall door candidates in order: south -> east -> north -> west.
///
/// Includes a `>= 30%` horizontal footprint-overlap guardrail: if the detected interior column set
/// spills outside the lower-story wall footprint or covers `< 30%` of the building's horizontal
/// bounding box (e.g. a malformed oversized roof canopy over a tiny room), aborts cleanly by
/// returning an empty candidate list so `ouranix_fix` reports `manual_door_required` without
/// targeting roof cavities.
fn find_sealed_interior_door_candidates(
    world: &World,
    eff_bounds: [i32; 6],
    fallback_ground_y: i32,
) -> Vec<DoorCandidate> {
    let [x0, y0, z0, x1, y1, z1] = eff_bounds;
    let span_y = (y1 - y0 + 1).max(1);
    let lower_wall_y0 = (y0 + 1).min(y1);
    // Align with `spatial.rs` ground-story wall & cavity bands so high roof/attic cavities
    // (such as a coffered-ceiling East-Asian roof attic) NEVER hijack ground-floor door placement!
    let lower_wall_y1 = (y0 + 3).min(y0 + (span_y * 38 / 100).max(2)).min(y1);
    let scan_y0 = lower_wall_y0;
    let scan_y1 = (y0 + (span_y * 45 / 100).clamp(3, 6)).min(y1.saturating_sub(2));

    // 0. Measure lower-story wall footprint AND overall above-base structure horizontal bbox
    let mut lower_wall_cols: HashSet<(i32, i32)> = HashSet::new();
    let (mut lx0, mut lx1, mut lz0, mut lz1) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
    let (mut sx0, mut sx1, mut sz0, mut sz1) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
    for z in z0..=z1 {
        for x in x0..=x1 {
            let mut has_struct = false;
            for yy in lower_wall_y0..=y1 {
                if is_solid_non_air(world, x, yy, z) {
                    has_struct = true;
                    if yy <= lower_wall_y1 {
                        lower_wall_cols.insert((x, z));
                        lx0 = lx0.min(x);
                        lx1 = lx1.max(x);
                        lz0 = lz0.min(z);
                        lz1 = lz1.max(z);
                    }
                    break;
                }
            }
            if has_struct {
                sx0 = sx0.min(x);
                sx1 = sx1.max(x);
                sz0 = sz0.min(z);
                sz1 = sz1.max(z);
            }
        }
    }
    let struct_area = if sx0 <= sx1 && sz0 <= sz1 {
        ((sx1 - sx0 + 1) as f64) * ((sz1 - sz0 + 1) as f64)
    } else {
        ((x1 - x0 + 1).max(1) as f64) * ((z1 - z0 + 1).max(1) as f64)
    };

    // 1. Collect sheltered standable interior cells `(x, y, z)` (solid floor at y-1, air at y..=y+1,
    //    overhead roof/ceiling block at >= y+2, and bounded horizontally inside the ground-story shell).
    let mut by_y: HashMap<i32, Vec<(i32, i32)>> = HashMap::new();
    for z in (z0 + 1)..z1 {
        for x in (x0 + 1)..x1 {
            let mut roof_y: Option<i32> = None;
            for yy in (scan_y0 + 2..=y1).rev() {
                if is_solid_non_air(world, x, yy, z) {
                    roof_y = Some(yy);
                    break;
                }
            }
            let Some(ry) = roof_y else {
                continue;
            };
            for y in scan_y0..=scan_y1.min(ry - 2) {
                if is_solid_non_air(world, x, y - 1, z)
                    && world.get_id(x, y, z) == 0
                    && world.get_id(x, y + 1, z) == 0
                {
                    let mut enclosed = 0u8;
                    for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let mut cx = x + dx;
                        let mut cz = z + dz;
                        while cx >= x0 && cx <= x1 && cz >= z0 && cz <= z1 {
                            if is_solid_non_air(world, cx, y, cz)
                                || is_solid_non_air(world, cx, y + 1, cz)
                            {
                                enclosed += 1;
                                break;
                            }
                            cx += dx;
                            cz += dz;
                        }
                    }
                    if enclosed >= 3 {
                        by_y.entry(y).or_default().push((x, z));
                        break;
                    }
                }
            }
        }
    }

    // 2. Filter candidate floor levels with the >= 30% footprint-overlap guardrail:
    //    - Must overlap >= 30% with the lower-story wall footprint (rejects overhanging roof cavities)
    //    - Enclosed room+wall footprint must cover >= 30% of the structure's horizontal bounding box
    //      (aborts cleanly on severely malformed oversized-canopy scenes instead of guessing)
    let mut valid_levels: Vec<(i32, Vec<(i32, i32)>)> = Vec::new();
    for (y, cells) in by_y {
        if cells.len() < 4 {
            continue;
        }
        if !lower_wall_cols.is_empty() {
            let in_lower = cells
                .iter()
                .filter(|&&(x, z)| x >= lx0 && x <= lx1 && z >= lz0 && z <= lz1)
                .count();
            if (in_lower as f64 / cells.len() as f64) < 0.30 {
                continue;
            }
        }
        let cix0 = cells.iter().map(|p| p.0).min().unwrap_or(x0 + 1);
        let cix1 = cells.iter().map(|p| p.0).max().unwrap_or(x1 - 1);
        let ciz0 = cells.iter().map(|p| p.1).min().unwrap_or(z0 + 1);
        let ciz1 = cells.iter().map(|p| p.1).max().unwrap_or(z1 - 1);
        let enclosed_area = ((cix1 - cix0 + 3).max(1) as f64) * ((ciz1 - ciz0 + 3).max(1) as f64);
        if (enclosed_area / struct_area.max(1.0)) < 0.30 {
            continue;
        }
        valid_levels.push((y, cells));
    }

    // Prefer the lowest genuine ground-story floor (tie-breaking within 1 block by larger cell count)
    valid_levels.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.len().cmp(&a.1.len())));

    let (door_floor_y, interior_cells) =
        if let Some((best_y, cells)) = valid_levels.into_iter().next() {
            (best_y, cells)
        } else {
            // Guardrail: if lower walls cover < 30% of structure horizontal bbox (e.g. giant overhanging
            // roof canopy or floating attic with no matching ground shell), abort cleanly instead of guessing!
            let lower_area = if lx0 <= lx1 && lz0 <= lz1 {
                ((lx1 - lx0 + 1) as f64) * ((lz1 - lz0 + 1) as f64)
            } else {
                0.0
            };
            if lower_wall_cols.is_empty() || (lower_area / struct_area.max(1.0)) < 0.30 {
                return Vec::new();
            }
            let clamped_base = fallback_ground_y.clamp(y0 - 1, y0 + 1);
            let fy = (clamped_base + 1).max(y0 + 1).min(y1.saturating_sub(2));
            let mut pts = Vec::new();
            for z in (lz0 + 1).min(lz1)..=(lz1 - 1).max(lz0) {
                for x in (lx0 + 1).min(lx1)..=(lx1 - 1).max(lx0) {
                    pts.push((x, z));
                }
            }
            (fy, pts)
        };

    if interior_cells.is_empty() {
        return Vec::new();
    }

    let ix0 = interior_cells.iter().map(|p| p.0).min().unwrap_or(x0 + 1);
    let ix1 = interior_cells.iter().map(|p| p.0).max().unwrap_or(x1 - 1);
    let iz0 = interior_cells.iter().map(|p| p.1).min().unwrap_or(z0 + 1);
    let iz1 = interior_cells.iter().map(|p| p.1).max().unwrap_or(z1 - 1);

    let faces: [(&'static str, &'static str, bool, i32); 4] = [
        ("south", "南立面", true, 1),
        ("east", "东立面", false, 1),
        ("north", "北立面", true, -1),
        ("west", "西立面", false, -1),
    ];

    let mut out = Vec::with_capacity(4);
    for (face, face_zh, is_z, out_sign) in faces {
        // Pick lateral door center from actual interior hollow cells near this face edge
        let mut edge_us: Vec<i32> = interior_cells
            .iter()
            .filter(|&&(x, z)| match (is_z, out_sign) {
                (true, 1) => z >= iz1 - 1,
                (true, -1) => z <= iz0 + 1,
                (false, 1) => x >= ix1 - 1,
                _ => x <= ix0 + 1,
            })
            .map(|&(x, z)| if is_z { x } else { z })
            .collect();
        edge_us.sort_unstable();
        edge_us.dedup();
        let u_mid = if !edge_us.is_empty() {
            edge_us[edge_us.len() / 2]
        } else if is_z {
            (ix0 + ix1) / 2
        } else {
            (iz0 + iz1) / 2
        };
        let (u_min_bound, u_max_bound) = if is_z {
            (x0 + 1, x1 - 2)
        } else {
            (z0 + 1, z1 - 2)
        };
        let u_start = u_mid.clamp(u_min_bound.min(u_max_bound), u_max_bound.max(u_min_bound));

        let inner_edge = match (is_z, out_sign) {
            (true, 1) => iz1,
            (true, -1) => iz0,
            (false, 1) => ix1,
            _ => ix0,
        };
        let bound_limit = match (is_z, out_sign) {
            (true, 1) => z1 + 3,
            (true, -1) => z0 - 3,
            (false, 1) => x1 + 3,
            _ => x0 - 3,
        };

        // Scan outward from inner_edge to find outermost wall block and outermost eave drip line
        let mut wall_out = inner_edge + out_sign;
        let mut eave_out = wall_out;
        let max_steps = (bound_limit - inner_edge).abs().clamp(2, 20);
        for s in 1..=max_steps {
            let c = inner_edge + out_sign * s;
            let mut hit_wall = false;
            let mut hit_eave = false;
            for du in 0..=1 {
                for dy in 0..=2 {
                    let p = if is_z {
                        [u_start + du, door_floor_y + dy, c]
                    } else {
                        [c, door_floor_y + dy, u_start + du]
                    };
                    if is_solid_non_air(world, p[0], p[1], p[2]) {
                        hit_wall = true;
                    }
                }
                for yy in (door_floor_y + 2)..=y1 {
                    let p = if is_z {
                        [u_start + du, yy, c]
                    } else {
                        [c, yy, u_start + du]
                    };
                    if is_solid_non_air(world, p[0], p[1], p[2]) {
                        hit_eave = true;
                        break;
                    }
                }
            }
            if hit_wall {
                wall_out = c;
            }
            if hit_eave {
                eave_out = c;
            }
        }

        let eave_ext = if (eave_out - wall_out).abs() <= 6 {
            eave_out
        } else {
            wall_out + out_sign
        };
        let outer_extent = if out_sign > 0 {
            wall_out.max(eave_ext)
        } else {
            wall_out.min(eave_ext)
        };
        let landing_end = outer_extent + out_sign * 2;
        out.push(DoorCandidate {
            face,
            face_zh,
            is_z,
            out_sign,
            u_start,
            inner_edge,
            wall_out,
            landing_end,
            door_floor_y,
        });
    }
    out
}

fn has_blocking_code(audit: &Value, code: &str) -> bool {
    audit["blocking_defects"]
        .as_array()
        .map(|arr| {
            arr.iter().any(|d| {
                d["code"]
                    .as_str()
                    .map(|s| s.eq_ignore_ascii_case(code))
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false)
}

/// Carve a 2-wide x 3-high walkable doorway on `cand`, add an open-sky exterior landing pad
/// beyond the roof drip line, and step down smoothly to surrounding terrain if present.
fn carve_verified_door_candidate(
    world: &mut World,
    cand: &DoorCandidate,
) -> (usize, HashSet<(i32, i32)>) {
    world.begin_tx(
        &format!("ouranix_fix:UNREACHABLE_SEALED_INTERIOR:{}", cand.face),
        false,
    );
    let mut changed = 0usize;
    let floor_id = world.palette.get_or_insert("stone_bricks");
    let step_facing = match cand.face {
        "south" => "north",
        "north" => "south",
        "east" => "west",
        _ => "east",
    };
    let stair_id = world.palette.get_or_insert(&format!(
        "stone_brick_stairs[facing={},half=bottom]",
        step_facing
    ));

    let total_steps = (cand.landing_end - cand.inner_edge).abs().max(2);
    // 1. Carve 2-wide x 3-high clear corridor + solid 2-wide floor threshold through landing_end
    for s in 0..=total_steps {
        let c = cand.inner_edge + cand.out_sign * s;
        for du in 0..=1 {
            // Solid floor at door_floor_y - 1
            let fp = cand.pos_at(du, cand.door_floor_y - 1, c);
            if world.get_id(fp[0], fp[1], fp[2]) == 0 {
                world.set_id(fp[0], fp[1], fp[2], floor_id);
                changed += 1;
            }
            // Clear 3-block headroom at door_floor_y..=door_floor_y + 2
            for dy in 0..=2 {
                let ap = cand.pos_at(du, cand.door_floor_y + dy, c);
                if world.get_id(ap[0], ap[1], ap[2]) != 0 {
                    world.set_id(ap[0], ap[1], ap[2], 0);
                    changed += 1;
                }
            }
        }
    }

    // 2. Probe surrounding terrain just past landing_end; if terrain lies 1..=6 blocks below the
    //    landing floor, build a smooth 1-block-per-step descending stair flight to ground!
    let mut terrain_y_opt: Option<i32> = None;
    for probe_s in 1..=3 {
        let pc = cand.landing_end + cand.out_sign * probe_s;
        for du in 0..=1 {
            for yy in ((cand.door_floor_y - 8)..=(cand.door_floor_y - 1)).rev() {
                let p = cand.pos_at(du, yy, pc);
                if is_solid_non_air(world, p[0], p[1], p[2]) {
                    terrain_y_opt = Some(terrain_y_opt.map_or(yy, |cur| cur.max(yy)));
                    break;
                }
            }
        }
    }

    if let Some(ty) = terrain_y_opt {
        // Ground the outer landing edge down to terrain so there are zero overhang gaps
        for s in 1..=total_steps {
            let c = cand.inner_edge + cand.out_sign * s;
            for du in 0..=1 {
                for yy in (ty + 1)..(cand.door_floor_y - 1) {
                    let p = cand.pos_at(du, yy, c);
                    if world.get_id(p[0], p[1], p[2]) == 0 {
                        world.set_id(p[0], p[1], p[2], floor_id);
                        changed += 1;
                    }
                }
            }
        }
        // Step down 1 block per outward step from (door_floor_y - 2) down to (ty + 1)
        let drop = (cand.door_floor_y - 1) - ty;
        if drop >= 2 {
            let n_steps = (drop - 1).min(6);
            for i in 1..=n_steps {
                let sc = cand.landing_end + cand.out_sign * i;
                let sy = (cand.door_floor_y - 1) - i;
                for du in 0..=1 {
                    let sp = cand.pos_at(du, sy, sc);
                    world.set_id(sp[0], sp[1], sp[2], stair_id);
                    changed += 1;
                    // Support underneath down to terrain
                    for yy in (ty + 1)..sy {
                        let bp = cand.pos_at(du, yy, sc);
                        if world.get_id(bp[0], bp[1], bp[2]) == 0 {
                            world.set_id(bp[0], bp[1], bp[2], floor_id);
                            changed += 1;
                        }
                    }
                    // Clear 3 blocks headroom above each stair
                    for dy in 1..=3 {
                        let hp = cand.pos_at(du, sy + dy, sc);
                        if world.get_id(hp[0], hp[1], hp[2]) != 0 {
                            world.set_id(hp[0], hp[1], hp[2], 0);
                            changed += 1;
                        }
                    }
                }
            }
        } else {
            // Clear headroom right outside the landing so player steps straight onto terrain
            let sc = cand.landing_end + cand.out_sign;
            for du in 0..=1 {
                for dy in 0..=2 {
                    let hp = cand.pos_at(du, cand.door_floor_y + dy, sc);
                    if world.get_id(hp[0], hp[1], hp[2]) != 0 {
                        world.set_id(hp[0], hp[1], hp[2], 0);
                        changed += 1;
                    }
                }
            }
        }
    }

    let tx_dirty = world.commit_tx();
    (changed, tx_dirty)
}

#[derive(Debug, Clone)]
struct UpperAccessCandidate {
    x: i32,
    z: i32,
    lower_y: i32,
    upper_y: i32,
    backing_x: i32,
    backing_z: i32,
    ladder_facing: &'static str,
    needs_backing_post: bool,
    priority: i32,
}

fn is_fragile_or_glazing(world: &World, x: i32, y: i32, z: i32) -> bool {
    let id = world.get_id(x, y, z);
    if id == 0 {
        return false;
    }
    let bn = world.palette.vis(id).base_name.as_str();
    bn.contains("glass")
        || bn.ends_with("_door")
        || bn.ends_with("_pane")
        || bn.ends_with("_lantern")
        || bn == "lantern"
        || bn.contains("torch")
        || bn.ends_with("_lamp")
}

fn is_passable_air_for_ladder(world: &World, x: i32, y: i32, z: i32) -> bool {
    let id = world.get_id(x, y, z);
    if id == 0 {
        return true;
    }
    let vis = world.palette.vis(id);
    if vis.is_water || matches!(vis.shape, crate::palette::BlockShape::Fluid { .. }) {
        return false;
    }
    let bn = vis.base_name.as_str();
    bn.ends_with("_door")
        || bn.ends_with("_fence_gate")
        || bn == "ladder"
        || matches!(
            vis.shape,
            crate::palette::BlockShape::Carpet
                | crate::palette::BlockShape::Torch
                | crate::palette::BlockShape::WallTorch { .. }
                | crate::palette::BlockShape::Sign { .. }
                | crate::palette::BlockShape::Banner { .. }
        )
}

fn is_standable_cell(world: &World, x: i32, y: i32, z: i32) -> bool {
    let floor_id = world.get_id(x, y - 1, z);
    if floor_id == 0 || is_passable_air_for_ladder(world, x, y - 1, z) {
        return false;
    }
    let fvis = world.palette.vis(floor_id);
    if fvis.is_water || fvis.base_name.ends_with("_leaves") {
        return false;
    }
    is_passable_air_for_ladder(world, x, y, z) && is_passable_air_for_ladder(world, x, y + 1, z)
}

/// Find interior vertical ladder hatch candidates connecting an unreachable upper story chamber
/// (`upper_bounds = [rx0, ry0, rz0, rx1, ry1, rz1]`) down to a standable lower floor directly
/// beneath it, preferring existing solid full-cube interior walls as backing and never carving
/// glazing, doors, or light fixtures.
fn find_upper_floor_access_candidates(
    world: &World,
    upper_bounds: [i32; 6],
    global_bounds: [i32; 6],
) -> Vec<UpperAccessCandidate> {
    let [rx0, ry0, rz0, rx1, _ry1, rz1] = upper_bounds;
    let upper_y = ry0;
    let min_lower = (upper_y - 10).max(global_bounds[1] + 1);
    let max_lower = upper_y - 2;
    if min_lower > max_lower {
        return Vec::new();
    }

    // Cardinal backing offset -> ladder facing toward `(x, z)`
    let dirs: [(i32, i32, &'static str); 4] = [
        (0, -1, "south"), // wall to north (z-1) => ladder faces south
        (0, 1, "north"),  // wall to south (z+1) => ladder faces north
        (-1, 0, "east"),  // wall to west  (x-1) => ladder faces east
        (1, 0, "west"),   // wall to east  (x+1) => ladder faces west
    ];

    let mut out: Vec<UpperAccessCandidate> = Vec::new();
    for z in rz0..=rz1 {
        for x in rx0..=rx1 {
            if !is_standable_cell(world, x, upper_y, z) {
                continue;
            }
            // Locate nearest standable lower floor directly under `(x, upper_y, z)`
            let mut found_lower: Option<i32> = None;
            for ly in (min_lower..=max_lower).rev() {
                if is_standable_cell(world, x, ly, z) {
                    found_lower = Some(ly);
                    break;
                }
            }
            let Some(lower_y) = found_lower else {
                continue;
            };
            // Never carve glazing/doors/lights in the vertical hatch column
            let mut fragile_in_shaft = false;
            for wy in lower_y..=(upper_y + 1) {
                if is_fragile_or_glazing(world, x, wy, z) {
                    fragile_in_shaft = true;
                    break;
                }
            }
            if fragile_in_shaft {
                continue;
            }

            // Require at least one adjacent standable upper-floor step-off AND lower-floor approach
            for &(bdx, bdz, facing) in &dirs {
                let bx = x + bdx;
                let bz = z + bdz;
                let has_upper_exit = dirs.iter().any(|&(dx, dz, _)| {
                    (dx != bdx || dz != bdz) && is_standable_cell(world, x + dx, upper_y, z + dz)
                });
                let has_lower_entry = dirs.iter().any(|&(dx, dz, _)| {
                    (dx != bdx || dz != bdz) && is_standable_cell(world, x + dx, lower_y, z + dz)
                });
                if !has_upper_exit || !has_lower_entry {
                    continue;
                }

                // Check whether `(bx, lower_y..=upper_y-1, bz)` is ALREADY a solid full-cube wall
                let mut existing_solid_wall = true;
                let mut backing_has_fragile = false;
                for wy in lower_y..=(upper_y - 1) {
                    let bid = world.get_id(bx, wy, bz);
                    if bid == 0 {
                        existing_solid_wall = false;
                    } else {
                        if is_fragile_or_glazing(world, bx, wy, bz) {
                            backing_has_fragile = true;
                            existing_solid_wall = false;
                        } else if world.palette.vis(bid).shape
                            != crate::palette::BlockShape::FullCube
                        {
                            existing_solid_wall = false;
                        }
                    }
                }
                if backing_has_fragile {
                    continue;
                }

                // If we'd need to place a backing post, only allow it when the backing column
                // sits inside the room footprint and has solid support below `lower_y`
                let needs_post = !existing_solid_wall;
                if needs_post {
                    let inside_footprint = bx >= rx0 && bx <= rx1 && bz >= rz0 && bz <= rz1;
                    let supported_below = is_solid_non_air(world, bx, lower_y - 1, bz);
                    if !inside_footprint || !supported_below {
                        continue;
                    }
                }

                // Prefer corners/edges along existing solid walls (higher priority = tried first)
                let dist_edge = (x - rx0).min(rx1 - x).min(z - rz0).min(rz1 - z);
                let priority = (if existing_solid_wall { 100 } else { 20 }) - dist_edge * 4;
                out.push(UpperAccessCandidate {
                    x,
                    z,
                    lower_y,
                    upper_y,
                    backing_x: bx,
                    backing_z: bz,
                    ladder_facing: facing,
                    needs_backing_post: needs_post,
                    priority,
                });
            }
        }
    }

    out.sort_by(|a, b| {
        b.priority
            .cmp(&a.priority)
            .then_with(|| a.z.cmp(&b.z))
            .then_with(|| a.x.cmp(&b.x))
    });
    // Keep up to 6 spatially distinct column candidates
    let mut picked: Vec<UpperAccessCandidate> = Vec::new();
    for c in out {
        if picked.len() >= 6 {
            break;
        }
        if picked
            .iter()
            .all(|p| (p.x - c.x).abs() + (p.z - c.z).abs() >= 2)
        {
            picked.push(c);
        }
    }
    picked
}

fn install_upper_floor_ladder(
    world: &mut World,
    cand: &UpperAccessCandidate,
) -> (usize, HashSet<(i32, i32)>) {
    world.begin_tx("ouranix_fix:UNREACHABLE_UPPER_FLOOR", false);
    let ladder_id = world
        .palette
        .get_or_insert(&format!("ladder[facing={}]", cand.ladder_facing));
    let post_id = world.palette.get_or_insert("stripped_spruce_log");
    let mut changed = 0usize;

    if cand.needs_backing_post {
        for wy in cand.lower_y..=(cand.upper_y - 1) {
            if world.get_id(cand.backing_x, wy, cand.backing_z) != post_id {
                world.set_id(cand.backing_x, wy, cand.backing_z, post_id);
                changed += 1;
            }
        }
    }
    for wy in cand.lower_y..=(cand.upper_y - 1) {
        if world.get_id(cand.x, wy, cand.z) != ladder_id {
            world.set_id(cand.x, wy, cand.z, ladder_id);
            changed += 1;
        }
    }
    // Ensure 2-block headroom above the upper floor hatch
    for wy in cand.upper_y..=(cand.upper_y + 1) {
        if world.get_id(cand.x, wy, cand.z) != 0 {
            world.set_id(cand.x, wy, cand.z, 0);
            changed += 1;
        }
    }

    let tx_dirty = world.commit_tx();
    (changed, tx_dirty)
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
        .chain(before_audit["defects"].as_array().into_iter().flatten())
        .filter_map(|d| d["code"].as_str().map(|s| s.to_ascii_uppercase()))
        .collect();

    let is_enclosure_code = |c: &str| {
        matches!(
            c,
            "ROOF_PINHOLE"
                | "ENCLOSURE_LEAK"
                | "ENCLOSURE_LEAKS"
                | "WALL_CEILING_SEAM"
                | "UNJOINED_STAIR_CORNERS"
        )
    };
    let has_enclosure_present = present_codes.iter().any(|c| is_enclosure_code(c));

    // Strict idempotency entry guard: if a specific target defect code was requested and is NOT
    // present in `before_audit`, return an immediate no-op (`ok: true, actions_applied: []`)
    // without touching the world!
    if let Some(ref target) = target_filter {
        let target_present = if is_enclosure_code(target) {
            has_enclosure_present
        } else {
            present_codes.contains(target)
        };
        if !target_present {
            let remaining_defects = before_audit["blocking_defects"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            return Ok((
                HashSet::new(),
                FixDefectReport {
                    ok: true,
                    dry_run: req.dry_run,
                    reason: None,
                    candidate_positions: Vec::new(),
                    before: before_summary.clone(),
                    after: before_summary,
                    fixed_count: 0,
                    total_voxels_changed: 0,
                    actions_applied: Vec::new(),
                    remaining_defects,
                },
            ));
        }
    }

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
    if wants("UNSUPPORTED_GRAVITY_BLOCKS") && present_codes.contains("UNSUPPORTED_GRAVITY_BLOCKS") {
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
    if wants("FLOATING_BLOCKS") && present_codes.contains("FLOATING_BLOCKS") {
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

    // 3. ROOF_PINHOLE / ENCLOSURE_LEAK(S) / WALL_CEILING_SEAM: run watertight auto-seal + resolve_world
    let wants_enclosure = wants("ROOF_PINHOLE")
        || wants("ENCLOSURE_LEAK")
        || wants("ENCLOSURE_LEAKS")
        || wants("WALL_CEILING_SEAM")
        || wants("UNJOINED_STAIR_CORNERS");
    if wants_enclosure && has_enclosure_present {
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
                    seal_block: "stone_bricks",
                },
            );
            dirty.extend(res_dirty);
            let sealed = res_rep.roof_leaks_sealed
                + res_rep.seam_leaks_sealed
                + res_rep.junction_cavities_filled;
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
            || present_codes.contains("FLAT_MONOLITHIC_WALL"))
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

    // 5. UNREACHABLE_SEALED_INTERIOR: closed-loop exterior-wall 2x3 door carver + open-sky landing
    //    Supports BOTH single-building and 512x512 multi-building complexes via `sealed_room_bounds`.
    //    Tries south -> east -> north -> west per sealed building, verifies locally + globally, undoes
    //    ineffective trials, and reports `ok: false, reason: "manual_door_required"` if unresolved!
    let mut sealed_fix_failed_reason: Option<String> = None;
    let mut sealed_candidates_out: Vec<[i32; 3]> = Vec::new();
    if wants("UNREACHABLE_SEALED_INTERIOR") && present_codes.contains("UNREACHABLE_SEALED_INTERIOR")
    {
        let fallback_gy = before_audit["metrics"]["ground_y"]
            .as_i64()
            .unwrap_or(eff_bounds[1] as i64) as i32;

        // Gather per-sealed-building bounding boxes from `spatial_audit.sealed_room_bounds`
        // (falls back to `eff_bounds` for single-building worlds).
        let mut target_boxes: Vec<[i32; 6]> = before_audit["spatial_audit"]["sealed_room_bounds"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| {
                        let a = v.as_array()?;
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
                    .collect()
            })
            .unwrap_or_default();
        if target_boxes.is_empty() {
            target_boxes.push(eff_bounds);
        }
        target_boxes.truncate(8);

        if req.dry_run {
            for tb in &target_boxes {
                let candidates = find_sealed_interior_door_candidates(world, *tb, fallback_gy);
                for c in &candidates {
                    sealed_candidates_out.push(c.wall_sample_pos());
                }
                if let Some(first) = candidates.first() {
                    let sp = first.wall_sample_pos();
                    actions.push(FixActionApplied {
                        defect_code: "UNREACHABLE_SEALED_INTERIOR".to_string(),
                        voxels_changed: 12,
                        summary: format!(
                            "[预览] 将在{} ({}, {}, {}) 开设 2×3 可步行入口门洞与门前落地踏步以连通封闭室内",
                            first.face_zh, sp[0], sp[1], sp[2]
                        ),
                        sample_pos: Some(sp),
                    });
                }
            }
        } else {
            let mut all_resolved = true;
            for tb in &target_boxes {
                let candidates = find_sealed_interior_door_candidates(world, *tb, fallback_gy);
                for c in &candidates {
                    sealed_candidates_out.push(c.wall_sample_pos());
                }
                let mut box_resolved = false;
                for cand in &candidates {
                    let (changed, tx_dirty) = carve_verified_door_candidate(world, cand);
                    // Fast local verification per sealed building (O(building) instead of O(512x512)!),
                    // followed by global verification when `target_boxes.len() == 1`.
                    let local_ok =
                        crate::craft_eval::evaluate_spatial_interior(world, *tb, fallback_gy, None)
                            .entry_connected;
                    let pass_this = if target_boxes.len() == 1 {
                        let check_audit = run_craft_audit(world, &bounds_arg)?;
                        !has_blocking_code(&check_audit, "UNREACHABLE_SEALED_INTERIOR")
                    } else {
                        local_ok
                    };
                    if pass_this {
                        dirty.extend(tx_dirty);
                        let sp = cand.wall_sample_pos();
                        actions.push(FixActionApplied {
                            defect_code: "UNREACHABLE_SEALED_INTERIOR".to_string(),
                            voxels_changed: changed,
                            summary: format!(
                                "已在{} ({}, {}, {}) 开设 2×3 可步行入口门洞与外置踏步，复检已消除 UNREACHABLE_SEALED_INTERIOR",
                                cand.face_zh, sp[0], sp[1], sp[2]
                            ),
                            sample_pos: Some(sp),
                        });
                        box_resolved = true;
                        break;
                    } else {
                        // Roll back ineffective trial so we never blindly scar a facade
                        if let Some((_lbl, undo_dirty)) = world.undo() {
                            dirty.extend(undo_dirty);
                        } else {
                            eprintln!(
                                "[Ouranix] fixer rollback warning: world.undo() returned None after failed doorway trial"
                            );
                        }
                    }
                }
                if !box_resolved {
                    all_resolved = false;
                }
            }
            if !all_resolved {
                sealed_fix_failed_reason = Some("manual_door_required".to_string());
            } else if target_boxes.len() > 1 {
                let verify_all = run_craft_audit(world, &bounds_arg)?;
                if has_blocking_code(&verify_all, "UNREACHABLE_SEALED_INTERIOR") {
                    sealed_fix_failed_reason = Some("manual_door_required".to_string());
                }
            }
        }
    }

    // 5b. UNREACHABLE_UPPER_FLOOR: closed-loop interior vertical ladder/hatch fixer connecting
    //     unreachable upper stories down to a reachable lower floor, with re-audit & rollback!
    if wants("UNREACHABLE_UPPER_FLOOR") && present_codes.contains("UNREACHABLE_UPPER_FLOOR") {
        let mut upper_boxes: Vec<[i32; 6]> =
            before_audit["spatial_audit"]["unreachable_floor_bounds"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| {
                            let a = v.as_array()?;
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
                        .collect()
                })
                .unwrap_or_default();
        // Sort bottom-to-top so multi-story buildings (Floor 2, then Floor 3...) connect upward in sequence!
        upper_boxes.sort_by_key(|b| b[1]);
        upper_boxes.truncate(8);

        if req.dry_run {
            for ub in &upper_boxes {
                let cands = find_upper_floor_access_candidates(world, *ub, eff_bounds);
                for c in &cands {
                    sealed_candidates_out.push([c.x, c.upper_y, c.z]);
                }
                if let Some(first) = cands.first() {
                    actions.push(FixActionApplied {
                        defect_code: "UNREACHABLE_UPPER_FLOOR".to_string(),
                        voxels_changed: ((first.upper_y - first.lower_y).max(1) as usize) * 2,
                        summary: format!(
                            "[预览] 将在室内 ({}, {}..{}, {}) 开设 1×1 楼板梯井并沿实体墙/立柱安装爬梯连通上层房间",
                            first.x, first.lower_y, first.upper_y, first.z
                        ),
                        sample_pos: Some([first.x, first.upper_y, first.z]),
                    });
                }
            }
        } else if !upper_boxes.is_empty() {
            let mut prev_unreach = upper_boxes.len();
            let mut any_unresolved = false;
            for ub in &upper_boxes {
                let cands = find_upper_floor_access_candidates(world, *ub, eff_bounds);
                for c in &cands {
                    sealed_candidates_out.push([c.x, c.upper_y, c.z]);
                }
                let mut floor_resolved = false;
                for cand in &cands {
                    let (changed, tx_dirty) = install_upper_floor_ladder(world, cand);
                    let check_audit = run_craft_audit(world, &bounds_arg)?;
                    let now_unreach = check_audit["spatial_audit"]["unreachable_upper_floors_count"]
                        .as_u64()
                        .unwrap_or(0) as usize;
                    if now_unreach < prev_unreach
                        || !has_blocking_code(&check_audit, "UNREACHABLE_UPPER_FLOOR")
                    {
                        dirty.extend(tx_dirty);
                        prev_unreach = now_unreach;
                        actions.push(FixActionApplied {
                            defect_code: "UNREACHABLE_UPPER_FLOOR".to_string(),
                            voxels_changed: changed,
                            summary: format!(
                                "已在室内 ({}, {}..{}, {}) 开设楼板梯井并安装附墙爬梯，复检已连通上层楼面",
                                cand.x, cand.lower_y, cand.upper_y, cand.z
                            ),
                            sample_pos: Some([cand.x, cand.upper_y, cand.z]),
                        });
                        floor_resolved = true;
                        break;
                    } else if let Some((_lbl, undo_dirty)) = world.undo() {
                        dirty.extend(undo_dirty);
                    } else {
                        eprintln!(
                            "[Ouranix] fixer rollback warning: world.undo() returned None after failed upper-floor ladder trial"
                        );
                    }
                }
                if !floor_resolved {
                    any_unresolved = true;
                }
            }
            if any_unresolved || prev_unreach > 0 {
                let final_check = run_craft_audit(world, &bounds_arg)?;
                if has_blocking_code(&final_check, "UNREACHABLE_UPPER_FLOOR")
                    && sealed_fix_failed_reason.is_none()
                {
                    sealed_fix_failed_reason = Some("manual_stairs_required".to_string());
                }
            }
        }
    }

    let after_audit = if req.dry_run || (actions.is_empty() && sealed_fix_failed_reason.is_none()) {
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
    let overall_ok = sealed_fix_failed_reason.is_none();

    Ok((
        dirty,
        FixDefectReport {
            ok: overall_ok,
            dry_run: req.dry_run,
            reason: sealed_fix_failed_reason,
            candidate_positions: if overall_ok && !req.dry_run {
                Vec::new()
            } else {
                sealed_candidates_out
            },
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
                || rep.total_voxels_changed > 0,
            "Fixer should strictly reduce blocking defects or repair structural issues: before={:?}, after={:?}",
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

    #[test]
    fn test_ouranix_fix_sealed_interior_with_terrain_and_no_terrain_at_y65() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");

        // Case A: flat terrain at y=63 + sealed hall_box at y=65 (arch_door="none")
        {
            let mut w = World::new_with_auto_mc_jar(&assets, false);
            crate::ops::op_sculpt_terrain(
                &mut w,
                &json!({ "cx": 0, "cz": 0, "rx": 24, "rz": 24, "profile": "flat", "base_y": 63 }),
            );
            crate::ops::op_build_structure(
                &mut w,
                &json!({
                    "kind": "hall_box",
                    "cx": 0, "y": 65, "cz": 0,
                    "w": 13, "h": 9, "d": 11,
                    "wall": "stone_bricks",
                    "trim": "deepslate_bricks",
                    "arch_door": "none"
                }),
            )
            .unwrap();
            let pre = run_craft_audit(&w, &json!({})).unwrap();
            assert!(
                has_blocking_code(&pre, "UNREACHABLE_SEALED_INTERIOR"),
                "Precondition: sealed hall_box on terrain@y=65 must report UNREACHABLE_SEALED_INTERIOR: {}",
                pre["blocking_defects"]
            );

            let (dirty, rep) = run_craft_fix(
                &mut w,
                &CraftFixReq {
                    defect_code: Some("UNREACHABLE_SEALED_INTERIOR".to_string()),
                    ..Default::default()
                },
            )
            .unwrap();
            assert!(rep.ok, "Expected closed-loop sealed fix ok=true: {:?}", rep);
            assert!(!dirty.is_empty());
            assert!(rep.total_voxels_changed > 0);
            let post = run_craft_audit(&w, &json!({})).unwrap();
            assert!(
                !has_blocking_code(&post, "UNREACHABLE_SEALED_INTERIOR"),
                "Post-fix audit MUST NOT contain UNREACHABLE_SEALED_INTERIOR (Case A terrain@y=65): {}",
                post["blocking_defects"]
            );
        }

        // Case B: NO terrain at all + sealed hall_box at y=65 (arch_door="none")
        {
            let mut w = World::new_with_auto_mc_jar(&assets, false);
            crate::ops::op_build_structure(
                &mut w,
                &json!({
                    "kind": "hall_box",
                    "cx": 0, "y": 65, "cz": 0,
                    "w": 13, "h": 9, "d": 11,
                    "wall": "stone_bricks",
                    "trim": "deepslate_bricks",
                    "arch_door": "none",
                    "ground_skirt": false
                }),
            )
            .unwrap();
            let pre = run_craft_audit(&w, &json!({})).unwrap();
            assert!(
                has_blocking_code(&pre, "UNREACHABLE_SEALED_INTERIOR"),
                "Precondition: no-terrain sealed hall_box@y=65 must report UNREACHABLE_SEALED_INTERIOR: {}",
                pre["blocking_defects"]
            );

            // Verify dry_run returns real wall coordinates near y=66 (not y=49!)
            let (_, dry_rep) = run_craft_fix(
                &mut w,
                &CraftFixReq {
                    defect_code: Some("UNREACHABLE_SEALED_INTERIOR".to_string()),
                    dry_run: true,
                    ..Default::default()
                },
            )
            .unwrap();
            let sp = dry_rep.actions_applied[0]
                .sample_pos
                .expect("dry_run sample_pos");
            assert!(
                (65..=67).contains(&sp[1]),
                "dry_run door Y must match interior floor (~66), got {:?}",
                sp
            );

            let (dirty, rep) = run_craft_fix(
                &mut w,
                &CraftFixReq {
                    defect_code: Some("UNREACHABLE_SEALED_INTERIOR".to_string()),
                    ..Default::default()
                },
            )
            .unwrap();
            assert!(
                rep.ok,
                "Expected closed-loop sealed fix ok=true (Case B): {:?}",
                rep
            );
            assert!(!dirty.is_empty());
            assert!(rep.total_voxels_changed > 0);
            let post = run_craft_audit(&w, &json!({})).unwrap();
            assert!(
                !has_blocking_code(&post, "UNREACHABLE_SEALED_INTERIOR"),
                "Post-fix audit MUST NOT contain UNREACHABLE_SEALED_INTERIOR (Case B no-terrain@y=65): {}",
                post["blocking_defects"]
            );
        }
    }

    #[test]
    fn test_ouranix_fix_is_idempotent_on_passing_build() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new_with_auto_mc_jar(&assets, false);
        crate::ops::op_sculpt_terrain(
            &mut w,
            &json!({ "cx": 0, "cz": 0, "rx": 24, "rz": 24, "profile": "flat", "base_y": 63 }),
        );
        crate::ops::op_build_structure(
            &mut w,
            &json!({
                "kind": "hall_box",
                "cx": 0, "y": 64, "cz": 0,
                "w": 13, "h": 9, "d": 11,
                "wall": "stone_bricks",
                "trim": "deepslate_bricks",
                "door_side": "south",
                "arch_door": "semicircle",
                "detail_level": "high"
            }),
        )
        .unwrap();
        w.record_part_from_last_tx("main_hall", "build_structure", "hall_box");
        crate::ops::op_build_structure(
            &mut w,
            &json!({
                "kind": "roof_gable",
                "cx": 0, "y": 73, "cz": 0,
                "w": 13, "d": 11,
                "roof": "deepslate_tiles",
                "wall": "stone_bricks"
            }),
        )
        .unwrap();
        w.record_part_from_last_tx("main_roof", "build_structure", "roof_gable");
        let pre = run_craft_audit(&w, &json!({})).unwrap();
        assert_eq!(
            pre["verdict"].as_str(),
            Some("PASS"),
            "Precondition: complete open-door hall+roof must PASS: {}",
            pre["blocking_defects"]
        );

        let rev_before = w.revision;
        let blocks_before = w.info().non_air_blocks;

        // Explicitly targeting an absent defect code MUST be a strict no-op (ok=true, actions=[], 0 voxels changed)
        let (dirty, rep) = run_craft_fix(
            &mut w,
            &CraftFixReq {
                defect_code: Some("UNREACHABLE_SEALED_INTERIOR".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(rep.ok);
        assert!(dirty.is_empty(), "No-op fix must not dirty any chunks");
        assert!(
            rep.actions_applied.is_empty(),
            "Must NOT carve a door on a PASS build: {:?}",
            rep
        );
        assert_eq!(rep.fixed_count, 0);
        assert_eq!(rep.total_voxels_changed, 0);
        assert_eq!(w.revision, rev_before);
        assert_eq!(w.info().non_air_blocks, blocks_before);

        // Even `ALL` run twice must reach a strict fixed point with zero further mutations
        let _ = run_craft_fix(&mut w, &CraftFixReq::default()).unwrap();
        let rev_after_first_all = w.revision;
        let blocks_after_first_all = w.info().non_air_blocks;
        let (dirty2, rep2) = run_craft_fix(&mut w, &CraftFixReq::default()).unwrap();
        assert!(rep2.ok);
        assert!(
            dirty2.is_empty(),
            "Second ALL fix must be idempotent (0 dirty), got dirty={} rep2={:?}",
            dirty2.len(),
            rep2
        );
        assert_eq!(rep2.total_voxels_changed, 0);
        assert!(rep2.actions_applied.is_empty());
        assert_eq!(w.revision, rev_after_first_all);
        assert_eq!(w.info().non_air_blocks, blocks_after_first_all);
    }

    #[test]
    fn test_ouranix_fix_rejects_giant_roof_attic_cavity_below_30pct_overlap() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new_with_auto_mc_jar(&assets, false);
        crate::ops::op_sculpt_terrain(
            &mut w,
            &json!({ "cx": 0, "cz": 0, "rx": 32, "rz": 32, "profile": "flat", "base_y": 63 }),
        );
        // Small sealed 13x11 hall_box at y=65..74 topped by a monstrous 52x40 east_asian_roof at y=74
        // (with coffered ceiling attic at y=75 spanning x/z = ±24/±18)
        crate::ops::op_build_structure(
            &mut w,
            &json!({
                "kind": "hall_box",
                "cx": 0, "y": 65, "cz": 0,
                "w": 13, "h": 9, "d": 11,
                "wall": "stone_bricks",
                "trim": "deepslate_bricks",
                "arch_door": "none"
            }),
        )
        .unwrap();
        crate::ops::op_build_structure(
            &mut w,
            &json!({
                "kind": "east_asian_roof",
                "cx": 0, "y": 74, "cz": 0,
                "rx": 24, "rz": 18
            }),
        )
        .unwrap();

        let pre = run_craft_audit(&w, &json!({})).unwrap();
        assert!(
            has_blocking_code(&pre, "UNREACHABLE_SEALED_INTERIOR"),
            "Precondition: sealed hall under giant roof should emit UNREACHABLE_SEALED_INTERIOR: {}",
            pre["blocking_defects"]
        );

        let rev_before = w.revision;
        let (dirty, rep) = run_craft_fix(
            &mut w,
            &CraftFixReq {
                defect_code: Some("UNREACHABLE_SEALED_INTERIOR".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(
            !rep.ok,
            "Oversized roof canopy (<30% footprint overlap) should abort cleanly with manual_door_required: {:?}",
            rep
        );
        assert_eq!(rep.reason.as_deref(), Some("manual_door_required"));
        assert!(dirty.is_empty());
        assert_eq!(rep.total_voxels_changed, 0);
        assert_eq!(w.revision, rev_before);
        // Must NEVER output roof-attic candidates at y=75 / ±24!
        assert!(
            rep.candidate_positions
                .iter()
                .all(|p| p[1] < 74 && p[0].abs() < 20 && p[2].abs() < 16),
            "Fixer must never target roof attic cavity coordinates: {:?}",
            rep.candidate_positions
        );
    }

    #[test]
    fn test_512x512_scale_reachability_and_enclosure_auto_fix_zero_defects() {
        // Real 512x512 scale world (x, z in -256..=255, >262k XZ footprint!) containing:
        // - Building A at (-180, 64, -180): walkable open-door hall + watertight roof (must NOT false-fail!)
        // - Building B at (180, 64, 180): sealed hall (no door) + 2x2 punched open roof hole (must be caught & auto-fixed to 0!)
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new_with_auto_mc_jar(&assets, false);
        let grass = w.palette.get_or_insert("grass_block");
        // Build continuous ground strips spanning ±255 so total world span is 512x512 with zero floating grass!
        for t in -255..=255 {
            w.set_id(t, 63, -180, grass);
            w.set_id(t, 63, 180, grass);
            w.set_id(-180, 63, t, grass);
            w.set_id(180, 63, t, grass);
        }
        w.set_id(-255, 63, -255, grass);
        w.set_id(255, 63, 255, grass);
        for t in -255..=-180 {
            w.set_id(-255, 63, t, grass);
        }
        for t in 180..=255 {
            w.set_id(255, 63, t, grass);
        }
        for &(bx, bz) in &[(-180, -180), (180, 180)] {
            for dx in -16..=16 {
                for dz in -16..=16 {
                    w.set_id(bx + dx, 63, bz + dz, grass);
                }
            }
        }

        // Building A: walkable open-door hall + gable roof at (-180, 64, -180)
        crate::ops::op_build_structure(
            &mut w,
            &json!({
                "kind": "hall_box",
                "cx": -180, "y": 64, "cz": -180,
                "w": 13, "h": 9, "d": 11,
                "wall": "stone_bricks", "trim": "deepslate_bricks",
                "door_side": "south", "arch_door": "semicircle", "detail_level": "high"
            }),
        )
        .unwrap();
        w.record_part_from_last_tx("west_hall", "build_structure", "hall_box");
        crate::ops::op_build_structure(
            &mut w,
            &json!({
                "kind": "roof_gable",
                "cx": -180, "y": 73, "cz": -180,
                "w": 13, "d": 11, "roof": "deepslate_tiles", "wall": "stone_bricks"
            }),
        )
        .unwrap();
        w.record_part_from_last_tx("west_roof", "build_structure", "roof_gable");

        // Building B: genuinely sealed hall (`door_side="none", arch_door="none"`) + roof with 2x2 sky-open hole at (180, 64, 180)
        crate::ops::op_build_structure(
            &mut w,
            &json!({
                "kind": "hall_box",
                "cx": 180, "y": 64, "cz": 180,
                "w": 13, "h": 9, "d": 11,
                "wall": "stone_bricks", "trim": "deepslate_bricks",
                "door_side": "none", "arch_door": "none", "detail_level": "high"
            }),
        )
        .unwrap();
        // Brick up all ground-level perimeter openings on Building B so its interior is 100% sealed
        let sb_seal = w.palette.get_or_insert("stone_bricks");
        for z in 175..=185 {
            for x in 174..=186 {
                if x == 174 || x == 186 || z == 175 || z == 185 {
                    for y in 65..=68 {
                        w.set_id(x, y, z, sb_seal);
                    }
                }
            }
        }
        w.record_part_from_last_tx("east_sealed_hall", "build_structure", "hall_box");
        crate::ops::op_build_structure(
            &mut w,
            &json!({
                "kind": "roof_gable",
                "cx": 180, "y": 73, "cz": 180,
                "w": 13, "d": 11, "roof": "deepslate_tiles", "wall": "stone_bricks"
            }),
        )
        .unwrap();
        w.record_part_from_last_tx("east_leaky_roof", "build_structure", "roof_gable");
        // Punch a genuine 2x2 vertical open roof hole right through Building B's roof ridge!
        w.begin_tx("punch_512_roof_hole", false);
        for hx in 179..=180 {
            for hz in 179..=180 {
                for hy in 70..=84 {
                    w.set_id(hx, hy, hz, 0);
                }
            }
        }
        w.commit_tx();

        // 1. Pre-fix audit on full 512x512 bounds MUST catch BOTH the sealed Building B (and NOT false-flag A!)
        //    AND the 2x2 open roof hole without bailing out at w*d > 120,000!
        let full_512_bounds = json!({ "bounds": [-255, 60, -255, 255, 90, 255] });
        let pre = run_craft_audit(&w, &full_512_bounds).unwrap();
        assert!(
            has_blocking_code(&pre, "UNREACHABLE_SEALED_INTERIOR"),
            "512x512 audit must detect sealed Building B: spatial={} geom={} defects={}",
            pre["spatial_audit"],
            pre["geometry_audit"],
            pre["blocking_defects"]
        );
        assert_eq!(
            pre["spatial_audit"]["sealed_rooms_count"].as_u64(),
            Some(1),
            "512x512 audit must detect ONLY Building B as sealed (NOT walkable Building A): {}",
            pre["spatial_audit"]
        );
        assert!(
            pre["spatial_audit"]["reachable_cells"]
                .as_u64()
                .unwrap_or(0)
                > 0,
            "Walkable Building A must have reachable_cells > 0 at 512x512 scale: {}",
            pre["spatial_audit"]
        );
        assert!(
            has_blocking_code(&pre, "ENCLOSURE_LEAKS"),
            "512x512 audit must detect Building B's roof open hole without 120k bailout: {}",
            pre["blocking_defects"]
        );
        assert!(
            pre["metrics"]["roof_open_holes"].as_u64().unwrap_or(0) >= 4,
            "Expected >=4 roof_open_holes on 512x512 world: {}",
            pre["metrics"]
        );

        // 2. Closed-loop `run_craft_fix` at full 512x512 scale MUST drive BOTH `ENCLOSURE_LEAKS`
        //    and `UNREACHABLE_SEALED_INTERIOR` down to ZERO!
        let (dirty, fix_rep) = run_craft_fix(
            &mut w,
            &CraftFixReq {
                bounds: Some([-255, 60, -255, 255, 90, 255]),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(fix_rep.ok, "512x512 auto-fix must succeed: {:?}", fix_rep);
        assert!(!dirty.is_empty());

        let post = run_craft_audit(&w, &full_512_bounds).unwrap();
        assert!(
            !has_blocking_code(&post, "ENCLOSURE_LEAKS"),
            "512x512 post-fix must have 0 ENCLOSURE_LEAKS: {}",
            post["blocking_defects"]
        );
        assert!(
            !has_blocking_code(&post, "UNREACHABLE_SEALED_INTERIOR"),
            "512x512 post-fix must have 0 UNREACHABLE_SEALED_INTERIOR: {}",
            post["blocking_defects"]
        );
        assert_eq!(post["spatial_audit"]["entry_connected"], json!(true));
        assert_eq!(post["spatial_audit"]["sealed_rooms_count"], json!(0));
        assert_eq!(post["metrics"]["roof_open_holes"], json!(0));
        assert_eq!(post["metrics"]["roof_pinholes"], json!(0));
        assert_eq!(post["metrics"]["eave_overhang_gaps"], json!(0));
        assert_eq!(post["metrics"]["wall_ceiling_seams"], json!(0));
    }

    #[test]
    fn test_unreachable_upper_floor_blocks_pass_and_ouranix_fix_installs_access() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new_with_auto_mc_jar(&assets, false);
        crate::ops::op_sculpt_terrain(
            &mut w,
            &json!({ "cx": 0, "cz": 0, "rx": 18, "rz": 18, "profile": "flat", "base_y": 63 }),
        );
        w.record_part_from_last_tx("site_ground", "sculpt_terrain", "flat");
        // Explicitly disable stairs (`stairs: false`) on a 2-story hall_box to simulate a broken upper floor
        crate::ops::op_build_structure(
            &mut w,
            &json!({
                "kind": "hall_box",
                "preset": "livable",
                "floors": 2,
                "stairs": false,
                "cx": 0, "y": 64, "cz": 0
            }),
        )
        .unwrap();
        w.record_part_from_last_tx("two_story_no_stairs", "build_structure", "hall_box");
        let _ = crate::resolve::resolve_world(&mut w, None, true, true, true);

        let pre = run_craft_audit(&w, &json!({})).unwrap();
        assert_ne!(
            pre["verdict"], "PASS",
            "2-story building without stairs MUST NOT PASS audit_craft: {}",
            pre
        );
        assert!(
            has_blocking_code(&pre, "UNREACHABLE_UPPER_FLOOR"),
            "Expected blocking UNREACHABLE_UPPER_FLOOR defect: {}",
            pre["blocking_defects"]
        );

        let (dirty, rep) = run_craft_fix(
            &mut w,
            &CraftFixReq {
                defect_code: Some("UNREACHABLE_UPPER_FLOOR".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(
            rep.ok && rep.fixed_count >= 1 && rep.total_voxels_changed > 0 && !dirty.is_empty(),
            "ouranix_fix(UNREACHABLE_UPPER_FLOOR) must succeed and install vertical access: {:?}",
            rep
        );

        let post = run_craft_audit(&w, &json!({})).unwrap();
        assert!(
            !has_blocking_code(&post, "UNREACHABLE_UPPER_FLOOR"),
            "Post-fix audit MUST clear UNREACHABLE_UPPER_FLOOR: {}",
            post["blocking_defects"]
        );
        let pre_att = pre["metrics"]["attachment_violation_count"]
            .as_u64()
            .unwrap_or(0);
        let post_att = post["metrics"]["attachment_violation_count"]
            .as_u64()
            .unwrap_or(99);
        assert!(
            post_att <= pre_att,
            "Installed ladder must have valid solid wall backing (added 0 attachment violations): pre={} post={}",
            pre_att,
            post_att
        );
    }
}
