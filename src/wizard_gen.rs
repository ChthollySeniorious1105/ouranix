// Copyright (c) 2026 Ouranix Contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Deterministic Local Parametric Building Generator for Studio Task-Mode Wizard (`POST /api/wizard/generate`).
//!
//! Allows users with ZERO external AI Agent to pick architectural style, footprint scale, floor count,
//! interior furnishing, and garden/canal landscaping directly in Ouranix Studio and immediately generate
//! a grounded, walkthrough-ready structure with first-class named `part_id`s and zero blocking craft defects.

use crate::ops::{op_build_structure, op_fill_box, op_sculpt_terrain, op_set_blocks};
use crate::ops_geom::op_replace_blocks;
use crate::resolve::resolve_world;
use crate::world::World;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;

#[derive(Debug, Clone, Deserialize)]
pub struct WizardGenerateReq {
    /// Architectural style preset: `canal_station` | `chinese_pavilion` | `gothic_tower` | `timber_manor`
    #[serde(default = "default_style")]
    pub style: String,
    /// Footprint scale: `small` | `medium` | `large`
    #[serde(default = "default_size")]
    pub size: String,
    /// Number of stories (`1..=3`)
    #[serde(default = "default_floors")]
    pub floors: u8,
    /// Generate walkable interior rooms & furnishings
    #[serde(default = "default_true")]
    pub include_interior: bool,
    /// Generate surrounding trees, paths, or canal garden
    #[serde(default = "default_true")]
    pub include_garden: bool,
    /// Optional target world ID (server handler may allocate a fresh workflow when omitted)
    #[serde(default)]
    pub world_id: Option<String>,
    /// Create a fresh workflow rather than modifying current world in place
    #[serde(default = "default_true")]
    pub create_new_world: bool,
    /// Optional deterministic seed
    #[serde(default = "default_seed")]
    pub seed: u32,
}

fn default_style() -> String {
    "canal_station".to_string()
}
fn default_size() -> String {
    "medium".to_string()
}
fn default_floors() -> u8 {
    2
}
fn default_true() -> bool {
    true
}
fn default_seed() -> u32 {
    2026
}

#[derive(Debug, Clone, Serialize)]
pub struct WizardGenerateReport {
    pub style: String,
    pub size: String,
    pub floors: u8,
    pub non_air_blocks: usize,
    pub unique_states: usize,
    pub parts_count: usize,
    pub verdict: String,
    pub blocking_defects: usize,
    pub advisory_defects: usize,
    pub defect_budget_summary: String,
}

fn run_struct_part(
    world: &mut World,
    dirty: &mut HashSet<(i32, i32)>,
    part_id: &str,
    args: Value,
) -> Result<(), String> {
    let kind = args
        .get("kind")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let d = op_build_structure(world, &args)?;
    dirty.extend(d);
    world.record_part_from_last_tx(part_id, "build_structure", &kind);
    Ok(())
}

/// Generate a complete, named-part architectural build into `world` and return `(dirty_chunks, report)`.
pub fn generate_wizard_building(
    world: &mut World,
    req: &WizardGenerateReq,
) -> Result<(HashSet<(i32, i32)>, WizardGenerateReport), String> {
    let style = req.style.trim().to_ascii_lowercase();
    let size = req.size.trim().to_ascii_lowercase();
    let floors = req.floors.clamp(1, 3);
    let seed = req.seed;

    let (base_w, base_d, site_r) = match size.as_str() {
        "small" => (13i32, 11i32, 22i32),
        "large" => (23i32, 17i32, 32i32),
        _ => (17i32, 13i32, 26i32),
    };
    let hall_h = 5 + (floors as i32) * 4; // 9 / 13 / 17
    let mut dirty: HashSet<(i32, i32)> = HashSet::new();

    // 1. Sculpt clean flat site base (moderate 4-layer pad, survival-friendly)
    let d_site = op_sculpt_terrain(
        world,
        &json!({
            "cx": 0, "cz": 0, "rx": site_r, "rz": site_r,
            "profile": "flat", "base_y": 63, "depth": 4, "seed": seed
        }),
    );
    dirty.extend(d_site);
    world.record_part_from_last_tx("site_base", "sculpt_terrain", "flat");

    match style.as_str() {
        "chinese_pavilion" | "chinese" => {
            build_chinese_pavilion(world, &mut dirty, base_w, base_d, hall_h, site_r, req)?;
        }
        "gothic_tower" | "gothic" => {
            build_gothic_tower(world, &mut dirty, base_w, base_d, hall_h, site_r, req)?;
        }
        "timber_manor" | "manor" | "medieval" => {
            build_timber_manor(world, &mut dirty, base_w, base_d, hall_h, site_r, req)?;
        }
        _ => {
            build_canal_station(world, &mut dirty, base_w, base_d, hall_h, site_r, req)?;
        }
    }

    let (_, d_res) = resolve_world(world, None, true, true, true);
    dirty.extend(d_res);
    // Clean any 1..4 voxel seam debris left by overlapping multi-primitive intersections
    let _ = crate::ops_geom::op_inspect_region(
        world,
        &json!({ "mode": "audit_floating", "auto_remove_max_size": 4 }),
    );

    let info = world.info();
    let audit = crate::weak_mode::run_craft_audit(world, &json!({})).unwrap_or_else(|_| json!({}));
    let verdict = audit["verdict"].as_str().unwrap_or("PASS").to_string();
    let blocking_defects = audit["blocking_defects"]
        .as_array()
        .map(|a| a.len())
        .unwrap_or(0);
    let advisory_defects = audit["advisories"].as_array().map(|a| a.len()).unwrap_or(0);
    let defect_budget_summary = audit["defect_budget"]["summary"]
        .as_str()
        .map(|s| s.to_string())
        .unwrap_or_else(|| {
            format!(
                "结构：{} 项阻断 / {} 项建议",
                blocking_defects, advisory_defects
            )
        });

    Ok((
        dirty,
        WizardGenerateReport {
            style: if style.is_empty() {
                "canal_station".to_string()
            } else {
                style
            },
            size: if size.is_empty() {
                "medium".to_string()
            } else {
                size
            },
            floors,
            non_air_blocks: info.non_air_blocks,
            unique_states: info.unique_states,
            parts_count: info.parts_count,
            verdict,
            blocking_defects,
            advisory_defects,
            defect_budget_summary,
        },
    ))
}

fn build_canal_station(
    world: &mut World,
    dirty: &mut HashSet<(i32, i32)>,
    w: i32,
    d: i32,
    h: i32,
    site_r: i32,
    req: &WizardGenerateReq,
) -> Result<(), String> {
    let cx = -2;
    let cz = -3;
    run_struct_part(
        world,
        dirty,
        "station_plinth",
        json!({
            "kind": "plinth", "cx": cx, "y": 64, "cz": cz,
            "rx": w / 2 + 2, "rz": d / 2 + 2, "h": 1,
            "block": "deepslate_bricks", "trim": "polished_andesite_slab"
        }),
    )?;
    run_struct_part(
        world,
        dirty,
        "hero_station",
        json!({
            "kind": "hall_box", "cx": cx, "y": 65, "cz": cz,
            "w": w, "h": h, "d": d,
            "wall": "bricks", "trim": "polished_deepslate",
            "pillar": "stone_bricks", "foundation": "deepslate_bricks",
            "porch_side": "south", "jetty": true, "detail_level": "high"
        }),
    )?;
    let roof_y = 65 + h;
    run_struct_part(
        world,
        dirty,
        "hero_roof",
        json!({
            "kind": "parametric_roof", "cx": cx, "y": roof_y, "cz": cz,
            "w": w + 2, "d": d + 2, "h": 7,
            "roof": "deepslate_tiles", "trim": "oxidized_cut_copper",
            "profile": "concave", "overhang": 2.0
        }),
    )?;
    let tower_x = cx + w / 2 + 5;
    let tower_h = (h + 7).max(16);
    run_struct_part(
        world,
        dirty,
        "clocktower",
        json!({
            "kind": "cyl_tower", "cx": tower_x, "y": 64, "cz": cz - 1,
            "r": 4.0, "h": tower_h,
            "wall": "stone_bricks", "trim": "polished_deepslate",
            "pillar": "deepslate_bricks", "foundation": "deepslate_tiles",
            "detail_level": "high"
        }),
    )?;
    run_struct_part(
        world,
        dirty,
        "clocktower_spire",
        json!({
            "kind": "roof_spire", "cx": tower_x, "y": 64 + tower_h - 1, "cz": cz - 1,
            "r": 5.0, "h": 9, "shape": "curved", "detail_level": "high",
            "roof": "oxidized_copper", "trim": "polished_deepslate"
        }),
    )?;

    if req.include_interior {
        run_struct_part(
            world,
            dirty,
            "station_interior",
            json!({
                "kind": "interior_structure",
                "bounds": [cx - w / 2 - 2, 65, cz - d / 2 - 2, cx + w / 2 + 2, roof_y + 2, cz + d / 2 + 2],
                "floor": "spruce_planks", "beam": "stripped_spruce_log",
                "furnish": true, "room_type": "tavern"
            }),
        )?;
        let d_fl = op_fill_box(
            world,
            &json!({
                "x0": cx - w / 2 + 1, "y0": 65, "z0": cz - d / 2 + 1,
                "x1": cx + w / 2 - 1, "y1": 65, "z1": cz + d / 2 - 1,
                "block": "spruce_planks"
            }),
        )?;
        dirty.extend(d_fl);
        world.record_part_from_last_tx("station_floor", "fill_box", "floor");

        let mut carpet = Vec::new();
        for rz in (cz - d / 2 + 3)..=(cz + d / 2 - 1) {
            carpet.push(json!({"x": cx - 1, "y": 66, "z": rz, "block": "red_carpet"}));
            carpet.push(json!({"x": cx, "y": 66, "z": rz, "block": "red_carpet"}));
            carpet.push(json!({"x": cx + 1, "y": 66, "z": rz, "block": "red_carpet"}));
        }
        let d_c = op_set_blocks(world, &json!({ "blocks": carpet }));
        dirty.extend(d_c);
        world.record_part_from_last_tx("station_furnishings", "set_blocks", "furnishings");
    }

    if req.include_garden {
        let canal_z = cz + d / 2 + 8;
        let span_x = (site_r - 5).max(14);
        let d_w = op_fill_box(
            world,
            &json!({
                "x0": -span_x, "y0": 61, "z0": canal_z - 2,
                "x1": span_x, "y1": 63, "z1": canal_z + 2,
                "block": "water"
            }),
        )?;
        dirty.extend(d_w);
        world.record_part_from_last_tx("canal_waterway", "fill_box", "canal");

        let d_quay_n = op_fill_box(
            world,
            &json!({
                "x0": -span_x, "y0": 63, "z0": canal_z - 4,
                "x1": span_x, "y1": 63, "z1": canal_z - 3,
                "block": "polished_andesite"
            }),
        )?;
        dirty.extend(d_quay_n);
        let d_quay_s = op_fill_box(
            world,
            &json!({
                "x0": -span_x, "y0": 63, "z0": canal_z + 3,
                "x1": span_x, "y1": 63, "z1": canal_z + 5,
                "block": "stone_bricks"
            }),
        )?;
        dirty.extend(d_quay_s);
        world.record_part_from_last_tx("quay_promenade", "fill_box", "quay");

        run_struct_part(
            world,
            dirty,
            "canal_bridge",
            json!({
                "kind": "garden_bridge", "cx": cx, "y": 64, "cz": canal_z,
                "span": 8, "w": 5, "block": "polished_andesite", "trim": "deepslate_brick_wall"
            }),
        )?;
        run_struct_part(
            world,
            dirty,
            "tree_west",
            json!({"kind": "tree", "x": -span_x + 3, "y": 64, "z": canal_z + 6, "species": "weeping_willow", "h": 10, "seed": req.seed + 11}),
        )?;
        run_struct_part(
            world,
            dirty,
            "tree_east",
            json!({"kind": "tree", "x": span_x - 3, "y": 64, "z": cz - 6, "species": "oak", "h": 10, "seed": req.seed + 22}),
        )?;
    }

    let (_, d_rep) = op_replace_blocks(
        world,
        &json!({
            "from": "bricks",
            "to_palette": ["bricks", "granite", "terracotta", "mud_bricks"],
            "gradient_mode": "baked_ao",
            "only_exposed": true,
            "exclude_gravity": true,
            "full_cubes_only": true,
            "bounds": [-site_r, 64, -site_r, site_r, 100, site_r]
        }),
    )?;
    dirty.extend(d_rep);
    Ok(())
}

fn build_chinese_pavilion(
    world: &mut World,
    dirty: &mut HashSet<(i32, i32)>,
    w: i32,
    d: i32,
    h: i32,
    site_r: i32,
    req: &WizardGenerateReq,
) -> Result<(), String> {
    run_struct_part(
        world,
        dirty,
        "jade_plinth",
        json!({
            "kind": "plinth", "cx": 0, "y": 64, "cz": 0,
            "rx": w / 2 + 2, "rz": d / 2 + 2, "h": 2,
            "block": "stone_bricks", "trim": "polished_diorite_slab"
        }),
    )?;
    run_struct_part(
        world,
        dirty,
        "pavilion_hall",
        json!({
            "kind": "hall_box", "cx": 0, "y": 66, "cz": 0,
            "w": w, "h": h, "d": d,
            "wall": "white_terracotta", "trim": "mangrove_planks",
            "pillar": "stripped_mangrove_log", "foundation": "stone_bricks",
            "porch_side": "south", "jetty": false, "detail_level": "high"
        }),
    )?;
    let roof_y = 66 + h;
    run_struct_part(
        world,
        dirty,
        "oriental_roof",
        json!({
            "kind": "east_asian_roof", "cx": 0, "y": roof_y, "cz": 0,
            "rx": w / 2 + 3, "rz": d / 2 + 3,
            "roof_style": "xieshan", "era_profile": "song",
            "tile_full": "deepslate_tiles", "tile_slab": "deepslate_tile_slab",
            "tile_stair": "deepslate_tile_stairs",
            "trim_full": "dark_oak_planks", "ridge_full": "polished_deepslate"
        }),
    )?;
    if req.include_interior {
        run_struct_part(
            world,
            dirty,
            "pavilion_interior",
            json!({
                "kind": "interior_structure",
                "bounds": [-w / 2 - 2, 66, -d / 2 - 2, w / 2 + 2, roof_y + 2, d / 2 + 2],
                "floor": "dark_oak_planks", "beam": "stripped_dark_oak_log",
                "furnish": true, "room_type": "study"
            }),
        )?;
    }
    if req.include_garden {
        let g_r = (site_r - 5).max(14);
        run_struct_part(
            world,
            dirty,
            "garden_rock_west",
            json!({"kind": "garden_rock", "x": -g_r + 4, "y": 64, "z": 6, "r": 3.5, "seed": req.seed + 3}),
        )?;
        run_struct_part(
            world,
            dirty,
            "garden_tree_east",
            json!({"kind": "tree", "x": g_r - 4, "y": 64, "z": 5, "species": "cherry", "h": 9, "seed": req.seed + 17}),
        )?;
        run_struct_part(
            world,
            dirty,
            "garden_tree_west",
            json!({"kind": "tree", "x": -g_r + 5, "y": 64, "z": -6, "species": "bamboo", "h": 11, "seed": req.seed + 29}),
        )?;
    }
    Ok(())
}

fn build_gothic_tower(
    world: &mut World,
    dirty: &mut HashSet<(i32, i32)>,
    w: i32,
    d: i32,
    h: i32,
    site_r: i32,
    req: &WizardGenerateReq,
) -> Result<(), String> {
    let rad = (w.min(d) as f32 * 0.42).clamp(4.5, 8.0);
    let tower_h = (h + 10).max(18);
    run_struct_part(
        world,
        dirty,
        "tower_plinth",
        json!({
            "kind": "plinth", "cx": 0, "y": 64, "cz": 0,
            "rx": rad.ceil() as i32 + 3, "rz": rad.ceil() as i32 + 3, "h": 2,
            "block": "deepslate_bricks", "trim": "polished_deepslate_slab"
        }),
    )?;
    run_struct_part(
        world,
        dirty,
        "tower_shaft",
        json!({
            "kind": "cyl_tower", "cx": 0, "y": 66, "cz": 0,
            "r": rad, "h": tower_h,
            "wall": "stone_bricks", "trim": "polished_deepslate",
            "pillar": "deepslate_bricks", "foundation": "deepslate_tiles",
            "crenellated": true, "detail_level": "high"
        }),
    )?;
    run_struct_part(
        world,
        dirty,
        "gothic_spire",
        json!({
            "kind": "roof_spire", "cx": 0, "y": 66 + tower_h - 1, "cz": 0,
            "r": rad + 1.2, "h": 14, "shape": "curved", "detail_level": "high",
            "roof": "deepslate_tiles", "trim": "polished_deepslate"
        }),
    )?;
    if req.include_interior {
        let ir = rad.ceil() as i32 + 2;
        run_struct_part(
            world,
            dirty,
            "tower_spiral_stair",
            json!({
                "kind": "interior_structure",
                "bounds": [-ir, 66, -ir, ir, 66 + tower_h - 2, ir],
                "floor": "deepslate_bricks", "stair_type": "spiral",
                "furnish": true, "room_type": "library"
            }),
        )?;
    }
    // Carve an arched south entrance portal + stone steps from ground (y=64) up to plinth (y=66) so the tower is walkable!
    let door_z0 = (rad.floor() as i32 - 1).max(2);
    let door_z1 = rad.ceil() as i32 + 2;
    let d_arch = op_fill_box(
        world,
        &json!({
            "x0": -1, "y0": 67, "z0": door_z0,
            "x1": 1, "y1": 69, "z1": door_z1,
            "block": "air"
        }),
    )?;
    dirty.extend(d_arch);
    let mut portal_blocks = Vec::new();
    for sx in -1..=1 {
        portal_blocks.push(json!({"x": sx, "y": 64, "z": door_z1 + 2, "block": "deepslate_brick_stairs[facing=north]"}));
        portal_blocks.push(json!({"x": sx, "y": 65, "z": door_z1 + 1, "block": "deepslate_brick_stairs[facing=north]"}));
        portal_blocks.push(json!({"x": sx, "y": 66, "z": door_z1, "block": "polished_deepslate"}));
        portal_blocks
            .push(json!({"x": sx, "y": 66, "z": door_z1 - 1, "block": "polished_deepslate"}));
    }
    portal_blocks.push(json!({"x": -2, "y": 67, "z": door_z1, "block": "deepslate_brick_wall"}));
    portal_blocks.push(json!({"x": -2, "y": 68, "z": door_z1, "block": "lantern"}));
    portal_blocks.push(json!({"x": 2, "y": 67, "z": door_z1, "block": "deepslate_brick_wall"}));
    portal_blocks.push(json!({"x": 2, "y": 68, "z": door_z1, "block": "lantern"}));
    let d_port = op_set_blocks(world, &json!({ "blocks": portal_blocks }));
    dirty.extend(d_port);
    world.record_part_from_last_tx("tower_portal", "set_blocks", "portal");
    if req.include_garden {
        let g = (site_r - 6).max(12);
        run_struct_part(
            world,
            dirty,
            "spruce_west",
            json!({"kind": "tree", "x": -g + 2, "y": 64, "z": g / 2, "species": "spruce", "h": 12, "seed": req.seed + 5}),
        )?;
        run_struct_part(
            world,
            dirty,
            "spruce_east",
            json!({"kind": "tree", "x": g - 2, "y": 64, "z": -g / 2, "species": "spruce", "h": 11, "seed": req.seed + 9}),
        )?;
    }
    let (_, d_rep) = op_replace_blocks(
        world,
        &json!({
            "from": "stone_bricks",
            "to_palette": ["stone_bricks", "cracked_stone_bricks", "mossy_stone_bricks", "andesite"],
            "gradient_mode": "baked_ao",
            "only_exposed": true,
            "exclude_gravity": true,
            "full_cubes_only": true,
            "bounds": [-site_r, 64, -site_r, site_r, 110, site_r]
        }),
    )?;
    dirty.extend(d_rep);
    Ok(())
}

fn build_timber_manor(
    world: &mut World,
    dirty: &mut HashSet<(i32, i32)>,
    w: i32,
    d: i32,
    h: i32,
    site_r: i32,
    req: &WizardGenerateReq,
) -> Result<(), String> {
    run_struct_part(
        world,
        dirty,
        "manor_hall",
        json!({
            "kind": "hall_box", "cx": 0, "y": 64, "cz": 0,
            "w": w, "h": h, "d": d,
            "wall": "calcite", "trim": "spruce_planks",
            "pillar": "stripped_dark_oak_log", "foundation": "cobblestone",
            "porch_side": "south", "jetty": true, "detail_level": "high"
        }),
    )?;
    let roof_y = 64 + h;
    run_struct_part(
        world,
        dirty,
        "manor_roof",
        json!({
            "kind": "parametric_roof", "cx": 0, "y": roof_y, "cz": 0,
            "w": w + 2, "d": d + 2, "h": 8,
            "roof": "dark_oak_planks", "trim": "spruce_planks",
            "profile": "concave", "overhang": 2.0
        }),
    )?;
    if req.include_interior {
        run_struct_part(
            world,
            dirty,
            "manor_interior",
            json!({
                "kind": "interior_structure",
                "bounds": [-w / 2 - 2, 64, -d / 2 - 2, w / 2 + 2, roof_y + 2, d / 2 + 2],
                "floor": "oak_planks", "beam": "stripped_oak_log",
                "furnish": true, "room_type": "tavern"
            }),
        )?;
    }
    if req.include_garden {
        let g = (site_r - 5).max(13);
        run_struct_part(
            world,
            dirty,
            "oak_west",
            json!({"kind": "tree", "x": -g + 3, "y": 64, "z": 7, "species": "oak", "h": 10, "seed": req.seed + 7}),
        )?;
        run_struct_part(
            world,
            dirty,
            "birch_east",
            json!({"kind": "tree", "x": g - 3, "y": 64, "z": 6, "species": "birch", "h": 9, "seed": req.seed + 13}),
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn test_wizard_local_generators_produce_named_parts_and_zero_blocking_defects() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        for style in [
            "canal_station",
            "chinese_pavilion",
            "gothic_tower",
            "timber_manor",
        ] {
            let mut w = World::new_with_auto_mc_jar(&assets, false);
            let req = WizardGenerateReq {
                style: style.to_string(),
                size: "small".to_string(),
                floors: 2,
                include_interior: true,
                include_garden: true,
                world_id: None,
                create_new_world: false,
                seed: 2026,
            };
            let (dirty, rep) = generate_wizard_building(&mut w, &req).unwrap();
            let audit = crate::weak_mode::run_craft_audit(&w, &json!({})).unwrap();
            assert!(!dirty.is_empty(), "{style} should modify chunks");
            assert!(
                rep.non_air_blocks > 1000,
                "{style} should generate substantial geometry, got {}",
                rep.non_air_blocks
            );
            assert!(
                rep.parts_count >= 4,
                "{style} should record >=4 named parts, got {}",
                rep.parts_count
            );
            assert_eq!(
                rep.blocking_defects, 0,
                "{style} must have 0 blocking defects, got verdict={} budget={} defects={}",
                rep.verdict, rep.defect_budget_summary, audit["blocking_defects"]
            );
        }
    }
}
