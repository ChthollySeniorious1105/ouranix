use super::*;

pub(super) fn lab_dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dl = a[0] - b[0];
    let da = a[1] - b[1];
    let db = a[2] - b[2];
    (dl * dl + da * da + db * db).sqrt()
}

pub(super) fn entry_matches_color_str(e: &AffordanceEntry, color: &str) -> bool {
    let cl = color.trim().to_lowercase();
    if cl.is_empty() {
        return true;
    }
    e.tree_paths.iter().any(|p| p.contains(&cl))
        || e.id.to_lowercase().contains(&cl)
        || e.tags.iter().any(|t| t.contains(&cl))
}

/// Choose a clean legal blockstate for a Level-1 AffordanceEntry when placed in a slot role!
pub(super) fn state_for_slot(entry: &AffordanceEntry, role: &str) -> String {
    let base = entry.id.strip_prefix("minecraft:").unwrap_or(&entry.id);
    if base == "lantern"
        || base == "soul_lantern"
        || (base.ends_with("_lantern") && base != "sea_lantern" && base != "jack_o_lantern")
    {
        if role.contains("hang") {
            return format!("{}[hanging=true]", base);
        }
        return format!("{}[hanging=false]", base);
    }
    if base.ends_with("_leaves") {
        return format!("{}[persistent=true]", base);
    }
    if base == "grindstone" {
        if role.contains("hang") {
            return "grindstone[face=ceiling,facing=north]".to_string();
        }
        if role.contains("wall") || role.contains("arm") || role.contains("bracket") {
            return "grindstone[face=wall,facing=north]".to_string();
        }
        return "grindstone[face=floor,facing=north]".to_string();
    }
    if base == "bell" {
        if role.contains("hang") {
            return "bell[attachment=ceiling]".to_string();
        }
        return "bell[attachment=floor]".to_string();
    }
    if base.ends_with("lightning_rod") {
        if role.contains("arm") || role.contains("horiz") {
            return format!("{}[facing=north]", base);
        }
        return format!("{}[facing=up]", base);
    }
    if base.ends_with("chain") {
        if role.contains("arm") || role.contains("horiz") {
            return format!("{}[axis=z]", base);
        }
        return format!("{}[axis=y]", base);
    }
    if base.ends_with("_slab") {
        if role.contains("top") || role.contains("cap") || role.contains("arm") {
            return format!("{}[type=top]", base);
        }
        return format!("{}[type=bottom]", base);
    }
    if base.ends_with("_stairs") {
        if role.contains("capital")
            || role.contains("corbel")
            || role.contains("bracket")
            || role.contains("top")
        {
            return format!("{}[facing=south,half=top]", base);
        }
        return format!("{}[facing=south,half=bottom]", base);
    }
    if base.ends_with("_trapdoor") {
        if role.contains("wall") || role.contains("shutter") || role.contains("back") {
            return format!("{}[facing=north,open=true]", base);
        }
        return format!("{}[facing=north,half=top,open=false]", base);
    }
    if base == "candle" || base.ends_with("_candle") {
        return format!("{}[candles=3,lit=true]", base);
    }
    if base == "campfire" || base == "soul_campfire" {
        return format!("{}[lit=true]", base);
    }
    if base == "lever" {
        if role.contains("wall") {
            return "lever[face=wall,facing=north]".to_string();
        }
        return "lever[face=floor,facing=north]".to_string();
    }
    base.to_string()
}

/// Build an executable Grand-Scale / >4-block Sub-Voxel & Parametric Structure Handoff template (Item 6).
pub fn build_grand_subvoxel_handoff(
    query: &str,
    scale: &str,
    max_size: Option<[i32; 3]>,
) -> Option<Value> {
    let ql = query.trim().to_lowercase();
    let is_grand_size = max_size.is_some_and(|s| s[0] > 4 || s[1] > 4 || s[2] > 4);
    let is_grand_kw = ql.contains("grand")
        || ql.contains("cathedral")
        || ql.contains("palace")
        || ql.contains("monumental")
        || ql.contains("宏大")
        || ql.contains("大教堂")
        || ql.contains("殿堂")
        || ql.contains("大型");
    if scale != "grand" && !is_grand_size && !is_grand_kw {
        return None;
    }
    let span = max_size.map(|s| s[0].max(5)).unwrap_or(7);
    let height = max_size.map(|s| s[1].max(6)).unwrap_or(9);
    Some(json!({
        "reason": "Target scale is 'grand' or exceeds 4 blocks: combine Level-1/2 details with continuous 2x Sub-Voxel curved geometry or parametric vault/roof solvers for museum-grade sculptural relief.",
        "recommended_eval_sculpt": {
            "tool": "ouranix_eval_sculpt",
            "arguments": {
                "subvoxel_scale": 2,
                "label": format!("Grand sculpted detail: {}", if query.trim().is_empty() { "arch_molding" } else { query.trim() }),
                "code": format!(
                    "let r = {}.0; for x in -{}..={} {{ for y in 0..={} {{ let d = ((x*x) as f64 + ((y - {})*(y - {})) as f64).sqrt(); if d >= r - 1.4 && d <= r + 0.5 {{ set(x, y, 0, \"deepslate_bricks\"); }} }} }}",
                    span, span, span, height * 2, height, height
                )
            }
        },
        "recommended_parametric_structure": {
            "tool": "ouranix_build_structure",
            "arguments": {
                "type": "parametric_vault",
                "width": span,
                "height": height,
                "depth": span,
                "rib_material": "deepslate_bricks",
                "web_material": "stone_bricks"
            }
        }
    }))
}

/// Level-2 Reverse Slot-Assembly Synthesizer (`assemble_detail`) with v1.0.7 Hardenings:
/// - Expanded horizontal & wall-mounted topologies (chair/sofa, table/desk, bookshelf alcove, window frame,
///   fireplace hearth, shop sign, balustrade railing, wheeled cart + classic vertical/hanging/wall fixtures)
/// - Survival gravity anti-collapse guard (hard-forbids gravity blocks in non-floor/upper/hanging/wall slots)
/// - MC multi-version compatibility filtering (`mc_version`)
/// - Executable grand-scale / >4-block `subvoxel_handoff` guidance
pub struct AssembleDetailOpts<'a> {
    pub query: &'a str,
    pub scale: &'a str,
    pub color_hint: Option<&'a str>,
    pub explicit_slots: &'a [String],
    pub count: usize,
    pub seed: u64,
    pub mc_version: Option<McVersion>,
    pub max_size: Option<[i32; 3]>,
}

pub fn assemble_detail_candidates(
    idx: &AffordanceIndex,
    opts: &AssembleDetailOpts<'_>,
) -> (Vec<MicroDetailRecipe>, Value) {
    let AssembleDetailOpts {
        query,
        scale,
        color_hint,
        explicit_slots,
        count,
        seed,
        mc_version,
        max_size,
    } = *opts;
    let ql = query.trim().to_lowercase();
    let sc = if scale.trim().is_empty() {
        "micro"
    } else {
        scale.trim()
    };
    let target_n = count.clamp(1, 9);

    // Determine assembly topology + per-slot Level-1 tree branches!
    // Each slot = (dx, dy, dz, role_hint, tree_branch_path)
    type AssemblySlotSpec<'a> = (i32, i32, i32, &'a str, String);
    let (archetype_name, slot_specs): (&str, Vec<AssemblySlotSpec<'_>>) = if !explicit_slots
        .is_empty()
    {
        let mut parsed = Vec::new();
        for (i, raw) in explicit_slots.iter().enumerate() {
            let (role_lbl, branch) = match raw.split_once(':') {
                Some((r, b)) => (r.trim(), b.trim().trim_matches('/').to_string()),
                None => ("part", raw.trim().trim_matches('/').to_string()),
            };
            let resolved_branch = if branch.contains('/') {
                branch
            } else {
                match branch.as_str() {
                    "pedestal" | "base" | "column_base" => "by_role/structural/column_base".into(),
                    "post" | "shaft" | "column_shaft" => "by_role/structural/column_shaft".into(),
                    "rod" | "thin_rod" | "chain" | "pipe" => {
                        "by_shape/slender_linear/thin_rod".into()
                    }
                    "bracket" | "corbel" | "arm" => "by_role/structural/corbel_bracket".into(),
                    "lamp" | "hanging_lamp" => "by_role/lighting_heat/hanging_lamp".into(),
                    "standing_lamp" | "globe" => "by_role/lighting_heat/standing_lamp".into(),
                    "finial" | "tip" | "spire" => "by_role/structural/roof_finial".into(),
                    "basin" | "pot" => "by_role/furniture_prop/container_basin".into(),
                    "valve" | "switch" => "by_role/mechanical_industrial/valve_switch".into(),
                    "wheel" | "pulley" => "by_role/mechanical_industrial/wheel_pulley".into(),
                    "seat" | "chair" => "by_role/furniture_prop/seat_surface".into(),
                    "table" | "top" => "by_role/furniture_prop/table_top".into(),
                    "shelf" | "bookshelf" => "by_role/surface_face/empty_shelf".into(),
                    "railing" | "grille" => "by_role/structural/railing_grille".into(),
                    "panel" | "shutter" => "by_role/surface_face/wood_panel".into(),
                    _ => format!("by_role/structural/{}", branch),
                }
            };
            let role_s: &'static str = if role_lbl.contains("hang") {
                "hang"
            } else if role_lbl.contains("arm") || role_lbl.contains("bracket") {
                "arm"
            } else if role_lbl.contains("wall") {
                "wall_bracket"
            } else if role_lbl.contains("cap") || role_lbl.contains("top") {
                "top"
            } else {
                "stack"
            };
            parsed.push((0, i as i32, 0, role_s, resolved_branch));
        }
        ("custom_slots", parsed)
    } else if ql.contains("chair")
        || ql.contains("sofa")
        || ql.contains("bench")
        || ql.contains("seat")
        || ql.contains("stool")
        || ql.contains("椅")
        || ql.contains("沙发")
        || ql.contains("长椅")
        || ql.contains("凳")
    {
        (
            "chair_sofa_bench",
            vec![
                (
                    0,
                    0,
                    0,
                    "seat",
                    "by_role/furniture_prop/seat_surface".into(),
                ),
                (
                    -1,
                    0,
                    0,
                    "wall_arm",
                    "by_shape/partial_solid/thin_panel".into(),
                ),
                (
                    1,
                    0,
                    0,
                    "wall_arm",
                    "by_shape/partial_solid/thin_panel".into(),
                ),
                (
                    0,
                    1,
                    1,
                    "wall_back",
                    "by_role/surface_face/wood_panel".into(),
                ),
            ],
        )
    } else if ql.contains("table")
        || ql.contains("desk")
        || ql.contains("counter")
        || ql.contains("bar")
        || ql.contains("桌")
        || ql.contains("吧台")
        || ql.contains("柜台")
        || ql.contains("书案")
    {
        (
            "table_desk_counter",
            vec![
                (-1, 0, 0, "base", "by_shape/slender_linear/wall_post".into()),
                (1, 0, 0, "base", "by_shape/slender_linear/wall_post".into()),
                (
                    -1,
                    1,
                    0,
                    "top_slab",
                    "by_role/furniture_prop/table_top".into(),
                ),
                (
                    0,
                    1,
                    0,
                    "top_slab",
                    "by_role/furniture_prop/table_top".into(),
                ),
                (
                    1,
                    1,
                    0,
                    "top_slab",
                    "by_role/furniture_prop/table_top".into(),
                ),
            ],
        )
    } else if ql.contains("bookshelf")
        || ql.contains("shelf")
        || ql.contains("cabinet")
        || ql.contains("alcove")
        || ql.contains("library")
        || ql.contains("书架")
        || ql.contains("书柜")
        || ql.contains("壁龛")
        || ql.contains("收纳")
    {
        (
            "bookshelf_wall_alcove",
            vec![
                (-1, 0, 1, "base", "by_role/surface_face/wood_panel".into()),
                (0, 0, 1, "base", "by_role/surface_face/empty_shelf".into()),
                (1, 0, 1, "base", "by_role/surface_face/wood_panel".into()),
                (
                    0,
                    1,
                    1,
                    "wall_shelf",
                    "by_role/surface_face/empty_shelf".into(),
                ),
                (
                    -1,
                    2,
                    0,
                    "top_cornice",
                    "by_shape/partial_solid/half_slab".into(),
                ),
                (
                    0,
                    2,
                    0,
                    "top_cornice",
                    "by_shape/partial_solid/half_slab".into(),
                ),
                (
                    1,
                    2,
                    0,
                    "top_cornice",
                    "by_shape/partial_solid/half_slab".into(),
                ),
            ],
        )
    } else if ql.contains("window")
        || ql.contains("mullion")
        || ql.contains("shutter")
        || ql.contains("lancet")
        || ql.contains("dormer")
        || ql.contains("窗")
        || ql.contains("百叶")
    {
        (
            "window_frame_shutter",
            vec![
                (
                    -1,
                    0,
                    0,
                    "wall_sill",
                    "by_shape/partial_solid/stair_step".into(),
                ),
                (
                    0,
                    0,
                    0,
                    "wall_sill",
                    "by_shape/partial_solid/half_slab".into(),
                ),
                (
                    1,
                    0,
                    0,
                    "wall_sill",
                    "by_shape/partial_solid/stair_step".into(),
                ),
                (
                    -1,
                    1,
                    0,
                    "wall_shutter",
                    "by_shape/partial_solid/thin_panel".into(),
                ),
                (0, 1, 1, "wall_glass", "by_role/window_glazing".into()),
                (
                    1,
                    1,
                    0,
                    "wall_shutter",
                    "by_shape/partial_solid/thin_panel".into(),
                ),
                (
                    -1,
                    2,
                    0,
                    "top_lintel",
                    "by_shape/partial_solid/stair_step".into(),
                ),
                (
                    0,
                    2,
                    0,
                    "top_lintel",
                    "by_shape/partial_solid/half_slab".into(),
                ),
                (
                    1,
                    2,
                    0,
                    "top_lintel",
                    "by_shape/partial_solid/stair_step".into(),
                ),
            ],
        )
    } else if ql.contains("fireplace")
        || ql.contains("hearth")
        || ql.contains("stove")
        || ql.contains("forge")
        || ql.contains("壁炉")
        || ql.contains("炉膛")
        || ql.contains("炉灶")
        || ql.contains("锻炉")
    {
        (
            "fireplace_hearth_mantel",
            vec![
                (-1, 0, 1, "base", "by_shape/slender_linear/wall_post".into()),
                (
                    0,
                    0,
                    1,
                    "base_fire",
                    "by_role/lighting_heat/hearth_glow".into(),
                ),
                (1, 0, 1, "base", "by_shape/slender_linear/wall_post".into()),
                (
                    -1,
                    1,
                    1,
                    "wall_jamb",
                    "by_shape/slender_linear/wall_post".into(),
                ),
                (
                    0,
                    1,
                    0,
                    "wall_grille",
                    "by_role/structural/railing_grille".into(),
                ),
                (
                    1,
                    1,
                    1,
                    "wall_jamb",
                    "by_shape/slender_linear/wall_post".into(),
                ),
                (
                    -1,
                    2,
                    0,
                    "top_mantel",
                    "by_shape/partial_solid/stair_step".into(),
                ),
                (
                    0,
                    2,
                    0,
                    "top_mantel",
                    "by_shape/partial_solid/half_slab".into(),
                ),
                (
                    1,
                    2,
                    0,
                    "top_mantel",
                    "by_shape/partial_solid/stair_step".into(),
                ),
            ],
        )
    } else if ql.contains("sign")
        || ql.contains("plaque")
        || ql.contains("shop")
        || ql.contains("signboard")
        || ql.contains("招牌")
        || ql.contains("指示牌")
        || ql.contains("牌匾")
        || ql.contains("挂牌")
    {
        (
            "wall_shop_sign",
            vec![
                (
                    0,
                    1,
                    2,
                    "wall_bracket",
                    "by_role/structural/corbel_bracket".into(),
                ),
                (
                    0,
                    1,
                    1,
                    "arm_horiz",
                    "by_shape/slender_linear/wall_post".into(),
                ),
                (
                    0,
                    1,
                    0,
                    "arm_horiz",
                    "by_shape/slender_linear/thin_rod".into(),
                ),
                (
                    0,
                    0,
                    1,
                    "hang_sign",
                    "by_shape/sculpted_object/hanging_body".into(),
                ),
                (0, 0, 0, "hang", "by_role/lighting_heat/hanging_lamp".into()),
            ],
        )
    } else if ql.contains("railing")
        || ql.contains("balustrade")
        || ql.contains("parapet")
        || ql.contains("fence")
        || ql.contains("护栏")
        || ql.contains("栏杆")
        || ql.contains("扶手")
        || ql.contains("矮墙")
    {
        (
            "balustrade_railing",
            vec![
                (-1, 0, 0, "base", "by_shape/slender_linear/wall_post".into()),
                (
                    0,
                    0,
                    0,
                    "rail_grille",
                    "by_role/structural/railing_grille".into(),
                ),
                (1, 0, 0, "base", "by_shape/slender_linear/wall_post".into()),
                (
                    -1,
                    1,
                    0,
                    "top_cap",
                    "by_shape/partial_solid/half_slab".into(),
                ),
                (
                    0,
                    1,
                    0,
                    "top_cap",
                    "by_shape/partial_solid/half_slab".into(),
                ),
                (
                    1,
                    1,
                    0,
                    "top_cap",
                    "by_shape/partial_solid/half_slab".into(),
                ),
            ],
        )
    } else if ql.contains("wheel")
        || ql.contains("cart")
        || ql.contains("carriage")
        || ql.contains("cannon")
        || ql.contains("车")
        || ql.contains("手推车")
        || ql.contains("轮")
        || ql.contains("炮架")
    {
        (
            "wheeled_cart_chassis",
            vec![
                (
                    -1,
                    0,
                    0,
                    "base_wheel",
                    "by_role/mechanical_industrial/wheel_pulley".into(),
                ),
                (0, 0, 0, "base", "by_shape/partial_solid/half_slab".into()),
                (
                    1,
                    0,
                    0,
                    "base_wheel",
                    "by_role/mechanical_industrial/wheel_pulley".into(),
                ),
                (
                    0,
                    1,
                    0,
                    "top_cargo",
                    "by_role/furniture_prop/container_basin".into(),
                ),
            ],
        )
    } else if ql.contains("dougong")
        || ql.contains("eave")
        || ql.contains("斗拱")
        || ql.contains("飞檐")
        || ql.contains("雀替")
    {
        (
            "east_asian_dougong_bracket",
            vec![
                (
                    0,
                    0,
                    1,
                    "wall_post",
                    "by_role/structural/column_shaft".into(),
                ),
                (
                    0,
                    1,
                    1,
                    "wall_bracket",
                    "by_role/structural/corbel_bracket".into(),
                ),
                (
                    0,
                    1,
                    0,
                    "corbel_step",
                    "by_shape/partial_solid/stair_step".into(),
                ),
                (
                    -1,
                    2,
                    0,
                    "top_eave",
                    "by_shape/partial_solid/half_slab".into(),
                ),
                (
                    0,
                    2,
                    0,
                    "top_eave",
                    "by_shape/partial_solid/half_slab".into(),
                ),
                (
                    1,
                    2,
                    0,
                    "top_eave",
                    "by_shape/partial_solid/half_slab".into(),
                ),
            ],
        )
    } else if ql.contains("neon")
        || ql.contains("cyber")
        || ql.contains("holo")
        || ql.contains("霓虹")
        || ql.contains("赛博")
        || ql.contains("全息")
    {
        (
            "cyber_wall_neon_sign",
            vec![
                (
                    0,
                    0,
                    1,
                    "wall_mount",
                    "by_role/mechanical_industrial/pipe_rod".into(),
                ),
                (
                    0,
                    2,
                    1,
                    "wall_mount",
                    "by_role/mechanical_industrial/pipe_rod".into(),
                ),
                (0, 0, 0, "wall_glass", "by_role/window_glazing".into()),
                (
                    0,
                    1,
                    0,
                    "stand",
                    "by_role/lighting_heat/standing_lamp".into(),
                ),
                (0, 2, 0, "wall_glass", "by_role/window_glazing".into()),
            ],
        )
    } else if ql.contains("canopy")
        || ql.contains("awning")
        || ql.contains("hvac")
        || ql.contains("雨棚")
        || ql.contains("空调")
    {
        (
            "modern_wall_canopy_unit",
            vec![
                (
                    -1,
                    0,
                    1,
                    "wall_back",
                    "by_role/surface_face/metal_plate_vent".into(),
                ),
                (
                    0,
                    0,
                    1,
                    "wall_back",
                    "by_role/surface_face/metal_plate_vent".into(),
                ),
                (
                    1,
                    0,
                    1,
                    "wall_back",
                    "by_role/surface_face/metal_plate_vent".into(),
                ),
                (
                    -1,
                    0,
                    0,
                    "top_cap",
                    "by_shape/partial_solid/half_slab".into(),
                ),
                (
                    0,
                    0,
                    0,
                    "top_cap",
                    "by_shape/partial_solid/half_slab".into(),
                ),
                (
                    1,
                    0,
                    0,
                    "top_cap",
                    "by_shape/partial_solid/half_slab".into(),
                ),
            ],
        )
    } else if ql.contains("altar")
        || ql.contains("rune")
        || ql.contains("magic")
        || ql.contains("arcane")
        || ql.contains("祭坛")
        || ql.contains("法阵")
        || ql.contains("魔法")
    {
        (
            "arcane_rune_pedestal",
            vec![
                (-1, 0, 0, "base", "by_role/structural/column_base".into()),
                (
                    0,
                    0,
                    0,
                    "base",
                    "by_role/furniture_prop/reading_desk".into(),
                ),
                (1, 0, 0, "base", "by_role/structural/column_base".into()),
                (
                    -1,
                    1,
                    0,
                    "stand",
                    "by_role/lighting_heat/standing_lamp".into(),
                ),
                (
                    1,
                    1,
                    0,
                    "stand",
                    "by_role/lighting_heat/standing_lamp".into(),
                ),
            ],
        )
    } else if ql.contains("chandelier") || ql.contains("pendant") || ql.contains("吊灯") {
        (
            "hanging_pendant_lamp",
            vec![
                (
                    0,
                    2,
                    0,
                    "hang_rod",
                    "by_shape/slender_linear/thin_rod".into(),
                ),
                (
                    0,
                    1,
                    0,
                    "hang_mid",
                    "by_role/structural/corbel_bracket".into(),
                ),
                (0, 0, 0, "hang", "by_role/lighting_heat/hanging_lamp".into()),
            ],
        )
    } else if ql.contains("corbel")
        || ql.contains("bracket")
        || ql.contains("sconce")
        || ql.contains("牛腿")
        || ql.contains("托架")
        || ql.contains("壁灯")
    {
        (
            "wall_corbel_accent",
            vec![
                (
                    0,
                    1,
                    0,
                    "wall_bracket",
                    "by_role/structural/corbel_bracket".into(),
                ),
                (0, 0, 0, "hang", "by_role/lighting_heat/hanging_lamp".into()),
            ],
        )
    } else if ql.contains("lamp")
        || ql.contains("lantern")
        || ql.contains("路灯")
        || ql.contains("街灯")
        || ql.contains("灯柱")
    {
        if sc == "grand" || sc == "standard" {
            (
                "cantilever_streetlamp",
                vec![
                    (0, 0, 0, "base", "by_role/structural/column_base".into()),
                    (0, 1, 0, "shaft", "by_shape/slender_linear/wall_post".into()),
                    (0, 2, 0, "shaft", "by_shape/slender_linear/wall_post".into()),
                    (
                        0,
                        3,
                        0,
                        "cap_top",
                        "by_shape/slender_linear/wall_post".into(),
                    ),
                    (
                        0,
                        3,
                        -1,
                        "arm_horiz",
                        "by_role/structural/corbel_bracket".into(),
                    ),
                    (
                        0,
                        2,
                        -1,
                        "hang",
                        "by_role/lighting_heat/hanging_lamp".into(),
                    ),
                ],
            )
        } else {
            (
                "micro_lamp_post",
                vec![
                    (0, 0, 0, "base", "by_shape/slender_linear/wall_post".into()),
                    (0, 1, 0, "shaft", "by_shape/slender_linear/thin_rod".into()),
                    (
                        0,
                        2,
                        0,
                        "stand",
                        "by_role/lighting_heat/standing_lamp".into(),
                    ),
                ],
            )
        }
    } else if ql.contains("column") || ql.contains("pillar") || ql.contains("柱") {
        (
            "tiered_column",
            vec![
                (0, 0, 0, "base", "by_role/structural/column_base".into()),
                (0, 1, 0, "shaft", "by_role/structural/column_shaft".into()),
                (0, 2, 0, "shaft", "by_role/structural/column_shaft".into()),
                (0, 3, 0, "capital", "by_role/structural/column_base".into()),
            ],
        )
    } else if ql.contains("chimney") || ql.contains("烟囱") {
        (
            "chimney_stack",
            vec![
                (0, 0, 0, "base", "by_shape/slender_linear/wall_post".into()),
                (0, 1, 0, "shaft", "by_shape/slender_linear/wall_post".into()),
                (0, 2, 0, "cap", "by_role/structural/chimney_cap".into()),
            ],
        )
    } else if ql.contains("valve")
        || ql.contains("pipe")
        || ql.contains("steampunk")
        || ql.contains("蒸汽")
        || ql.contains("管道")
        || ql.contains("机械")
    {
        (
            "industrial_pipe_valve",
            vec![
                (
                    0,
                    0,
                    0,
                    "base",
                    "by_role/surface_face/metal_plate_vent".into(),
                ),
                (
                    0,
                    1,
                    0,
                    "shaft",
                    "by_role/mechanical_industrial/pipe_rod".into(),
                ),
                (
                    0,
                    2,
                    0,
                    "top",
                    "by_role/mechanical_industrial/valve_switch".into(),
                ),
            ],
        )
    } else if ql.contains("planter")
        || ql.contains("bonsai")
        || ql.contains("fountain")
        || ql.contains("花盆")
        || ql.contains("盆景")
        || ql.contains("水钵")
    {
        (
            "garden_planter_accent",
            vec![
                (
                    0,
                    0,
                    0,
                    "base",
                    "by_role/furniture_prop/container_basin".into(),
                ),
                (0, 1, 0, "shaft", "by_shape/slender_linear/wall_post".into()),
                (0, 2, 0, "top", "by_role/nature_organic/foliage_moss".into()),
            ],
        )
    } else {
        (
            "architectural_finial_pedestal",
            vec![
                (0, 0, 0, "base", "by_role/structural/column_base".into()),
                (0, 1, 0, "shaft", "by_shape/slender_linear/wall_post".into()),
                (0, 2, 0, "top", "by_role/structural/roof_finial".into()),
            ],
        )
    };

    // Resolve candidate entry pools per slot from Level-1 tree with MC version + Survival Gravity guards!
    let mut pools: Vec<Vec<&AffordanceEntry>> = Vec::with_capacity(slot_specs.len());
    for &(_dx, dy, _dz, role, ref branch) in &slot_specs {
        // Item 5: Hard-forbid gravity blocks (anvil, pointed_dripstone, sand, gravel, concrete_powder)
        // in ANY non-floor / upper / hanging / wall / cantilevered / cap slot!
        let forbid_gravity = dy > 0
            || role.contains("hang")
            || role.contains("wall")
            || role.contains("arm")
            || role.contains("bracket")
            || role.contains("shutter")
            || role.contains("cap")
            || role.contains("top")
            || role.contains("rail")
            || role.contains("sign")
            || role.contains("capital")
            || role.contains("mantel");

        let is_slot_legal = |e: &&AffordanceEntry| -> bool {
            if forbid_gravity && e.has_gravity {
                return false;
            }
            if let Some(ver) = mc_version
                && !check_version_compat(&e.id, ver).0
            {
                return false;
            }
            true
        };

        let mut pool: Vec<&AffordanceEntry> = idx
            .tree_index
            .get(branch.as_str())
            .map(|ids| {
                ids.iter()
                    .map(|&i| &idx.entries[i])
                    .filter(|e| is_slot_legal(e))
                    .collect()
            })
            .unwrap_or_default();
        if let Some(ch) = color_hint {
            let colored: Vec<&AffordanceEntry> = pool
                .iter()
                .copied()
                .filter(|e| entry_matches_color_str(e, ch))
                .collect();
            if !colored.is_empty() {
                pool = colored;
            }
        }
        pool.sort_by(|a, b| {
            let sa = b.metaphors.len() * 4
                + usize::from(b.is_non_full_detail) * 3
                + usize::from(b.emissive);
            let sb = a.metaphors.len() * 4
                + usize::from(a.is_non_full_detail) * 3
                + usize::from(a.emissive);
            sa.cmp(&sb).then_with(|| a.id.cmp(&b.id))
        });
        if pool.is_empty() {
            pool = idx
                .entries
                .iter()
                .filter(|e| e.is_non_full_detail && is_slot_legal(e))
                .take(24)
                .collect();
        }
        pools.push(pool);
    }

    // Build diverse, CIELAB-harmonious multi-block assemblies!
    let mut candidates: Vec<MicroDetailRecipe> = Vec::new();
    let mut used_sigs: HashSet<String> = HashSet::new();
    let mut rng_state = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let next_rand = |st: &mut u64| -> usize {
        *st = st
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (*st >> 33) as usize
    };

    for attempt in 0..(target_n * 18).max(36) {
        if candidates.len() >= target_n {
            break;
        }
        let mut chosen: Vec<&AffordanceEntry> = Vec::with_capacity(slot_specs.len());
        let mut anchor_lab = [50.0f32, 0.0, 0.0];

        for (si, pool) in pools.iter().enumerate() {
            let top_k = pool.len().clamp(1, 18);
            let pick = if si == 0 {
                let idx_p = (attempt + next_rand(&mut rng_state) % top_k.clamp(1, 6)) % top_k;
                let e = pool[idx_p];
                anchor_lab = e.lab;
                e
            } else {
                let prev_e = chosen[si - 1];
                let mut best_e = pool[0];
                let mut best_sc = f32::INFINITY;
                for (ci, &cand) in pool.iter().take(top_k).enumerate() {
                    let de = lab_dist(cand.lab, anchor_lab);
                    let col_pen = if cand.emissive { de * 0.15 } else { de };
                    let role = slot_specs[si].3;
                    let width_pen = if prev_e.bbox[0] < 0.35
                        && cand.bbox[0] > 0.85
                        && !role.contains("top")
                        && !role.contains("cap")
                    {
                        35.0
                    } else {
                        0.0
                    };
                    let jitter =
                        ((next_rand(&mut rng_state) % 100) as f32) * 0.18 + (ci as f32) * 0.4;
                    let score = col_pen + width_pen + jitter;
                    if score < best_sc {
                        best_sc = score;
                        best_e = cand;
                    }
                }
                best_e
            };
            chosen.push(pick);
        }

        let sig: String = chosen
            .iter()
            .map(|e| e.id.as_str())
            .collect::<Vec<_>>()
            .join("+");
        if !used_sigs.insert(sig) {
            continue;
        }

        let mut vox: Vec<(i32, i32, i32, String)> = Vec::new();
        let mut part_names = Vec::new();
        for (si, &(dx, dy, dz, role, _)) in slot_specs.iter().enumerate() {
            let e = chosen[si];
            let st = state_for_slot(e, role);
            vox.push((dx, dy, dz, st));
            if !part_names.contains(&e.name_zh) {
                part_names.push(e.name_zh.clone());
            }
        }
        let cid = format!("assembled_{}_{}", archetype_name, candidates.len() + 1);
        let raw_refs: Vec<(i32, i32, i32, &str)> = vox
            .iter()
            .map(|(x, y, z, s)| (*x, *y, *z, s.as_str()))
            .collect();
        let rec = make_recipe!(
            &cid,
            &format!(
                "装配方案 #{}: {}",
                candidates.len() + 1,
                part_names.join(" + ")
            ),
            &format!("Assembled #{} ({})", candidates.len() + 1, archetype_name),
            &format!("assembled/{}", archetype_name),
            sc,
            &[archetype_name],
            &format!(
                "由一级视觉树自动逆向装配（已启用重力防塌方与版本兼容守卫）：{}",
                part_names.join(" → ")
            ),
            &[],
            &raw_refs,
        );
        candidates.push(rec);
    }

    let slot_meta: Vec<Value> = slot_specs
        .iter()
        .map(|(dx, dy, dz, role, br)| json!({"offset": [dx, dy, dz], "role": role, "level1_branch": br}))
        .collect();
    let mut meta = json!({
        "archetype": archetype_name,
        "scale": sc,
        "gravity_safe": true,
        "slots": slot_meta,
        "candidates": candidates,
    });
    if let Some(ver) = mc_version {
        meta["mc_version"] = json!(ver.as_str());
    }
    if let Some(handoff) = build_grand_subvoxel_handoff(query, sc, max_size) {
        meta["subvoxel_handoff"] = handoff;
    }
    (candidates, meta)
}
