use crate::affordance::*;

pub(in crate::affordance) fn infer_generic_roles(
    name: &str,
    arch: &str,
    emissive: bool,
) -> Vec<ScaledMetaphor> {
    let mut out = Vec::new();
    if emissive {
        out.push(ScaledMetaphor {
            role: "standing_lamp".to_string(),
            label_zh: "自发光建筑光源 / 灯体".to_string(),
            label_en: "emissive_light_source".to_string(),
            scale: "micro|standard|grand".to_string(),
            fits_span: "1x1..3x3".to_string(),
        });
    }
    match arch {
        "stair_step" => {
            out.push(ScaledMetaphor {
                role: "arch_trim".to_string(),
                label_zh: "拱券线脚 / 檐口牛腿 / 坡屋顶瓦面".to_string(),
                label_en: "arch_molding_corbel_roof".to_string(),
                scale: "micro|standard|grand".to_string(),
                fits_span: "1x1..5x5".to_string(),
            });
            out.push(ScaledMetaphor {
                role: "seat_surface".to_string(),
                label_zh: "室内长椅 / 沙发座体".to_string(),
                label_en: "bench_sofa_seat".to_string(),
                scale: "micro".to_string(),
                fits_span: "1x1..3x1".to_string(),
            });
        }
        "half_slab" => {
            out.push(ScaledMetaphor {
                role: "arch_trim".to_string(),
                label_zh: "薄挑檐 / 窗台板 / 缓坡顶".to_string(),
                label_en: "sill_eave_trim".to_string(),
                scale: "micro|standard|grand".to_string(),
                fits_span: "1x1..5x5".to_string(),
            });
            out.push(ScaledMetaphor {
                role: "table_top".to_string(),
                label_zh: "吧台台面 / 桌面 / 书架隔板".to_string(),
                label_en: "counter_shelf_slab".to_string(),
                scale: "micro|standard".to_string(),
                fits_span: "1x1..4x2".to_string(),
            });
        }
        "wall_post" => {
            out.push(ScaledMetaphor {
                role: "column_shaft".to_string(),
                label_zh: "细石柱 / 栏杆柱 / 窗框竖梃 / 烟囱管".to_string(),
                label_en: "slender_pillar_mullion_baluster".to_string(),
                scale: "micro|standard".to_string(),
                fits_span: "1x1..1x6".to_string(),
            });
            out.push(ScaledMetaphor {
                role: "railing_grille".to_string(),
                label_zh: "阳台矮墙 / 庭院护栏".to_string(),
                label_en: "balcony_parapet_railing".to_string(),
                scale: "micro|standard".to_string(),
                fits_span: "1x1..8x1".to_string(),
            });
        }
        "thin_panel" => {
            if name.ends_with("_trapdoor") {
                out.push(ScaledMetaphor {
                    role: "wood_panel".to_string(),
                    label_zh: "百叶窗扇 / 柜门 / 椅背 / 花箱围板".to_string(),
                    label_en: "shutter_cabinet_planter_panel".to_string(),
                    scale: "micro|standard".to_string(),
                    fits_span: "1x1..3x2".to_string(),
                });
            } else if name.ends_with("_fence_gate") {
                out.push(ScaledMetaphor {
                    role: "corbel_bracket".to_string(),
                    label_zh: "梁下木撑 / 屋檐横梁接头 / 椅扶手".to_string(),
                    label_en: "beam_brace_corbel_armrest".to_string(),
                    scale: "micro|standard".to_string(),
                    fits_span: "1x1..2x1".to_string(),
                });
            }
        }
        "grate_pane" => {
            out.push(ScaledMetaphor {
                role: "railing_grille".to_string(),
                label_zh: "薄玻璃窗 / 铁艺格栅 / 护栏".to_string(),
                label_en: "thin_window_grille".to_string(),
                scale: "micro|standard|grand".to_string(),
                fits_span: "1x1..4x4".to_string(),
            });
        }
        "thin_rod" => {
            out.push(ScaledMetaphor {
                role: "pipe_rod".to_string(),
                label_zh: "极细金属杆 / 吊链 / 天线 / 避雷针".to_string(),
                label_en: "slender_rod_chain_pipe".to_string(),
                scale: "micro|standard".to_string(),
                fits_span: "1x1..1x6".to_string(),
            });
        }
        "thin_mat" => {
            if name.ends_with("_carpet") {
                out.push(ScaledMetaphor {
                    role: "seat_surface".to_string(),
                    label_zh: "桌布 / 坐垫 / 地毯 / 藏灯盖板".to_string(),
                    label_en: "tablecloth_cushion_rug".to_string(),
                    scale: "micro|standard".to_string(),
                    fits_span: "1x1..4x4".to_string(),
                });
            } else if name.ends_with("_pressure_plate") {
                out.push(ScaledMetaphor {
                    role: "table_top".to_string(),
                    label_zh: "餐盘 / 桌面垫板 / 踏板 / 笔记本".to_string(),
                    label_en: "plate_mat_notebook".to_string(),
                    scale: "micro".to_string(),
                    fits_span: "1x1".to_string(),
                });
            } else if name.ends_with("_button") {
                out.push(ScaledMetaphor {
                    role: "valve_switch".to_string(),
                    label_zh: "铆钉 / 门把手 / 鹅卵石 / 梁头木钉".to_string(),
                    label_en: "rivet_knob_pebble_peg".to_string(),
                    scale: "micro|standard".to_string(),
                    fits_span: "1x1".to_string(),
                });
            }
        }
        "pillar_axis" => {
            out.push(ScaledMetaphor {
                role: "column_shaft".to_string(),
                label_zh: "标准/宏大尺度承重柱身与木构横梁".to_string(),
                label_en: "structural_column_beam".to_string(),
                scale: "standard|grand".to_string(),
                fits_span: "1x3..3x12".to_string(),
            });
        }
        _ => {
            if name.contains("chiseled") {
                out.push(ScaledMetaphor {
                    role: "carved_relief".to_string(),
                    label_zh: "雕纹石饰 / 柱头 / 腰线徽章".to_string(),
                    label_en: "carved_frieze_relief".to_string(),
                    scale: "standard|grand".to_string(),
                    fits_span: "1x1..4x1".to_string(),
                });
            } else if name.contains("leaves")
                || name.contains("moss")
                || name.contains("vine")
                || name.contains("azalea")
            {
                out.push(ScaledMetaphor {
                    role: "foliage_moss".to_string(),
                    label_zh: "灌木球 / 窗台绿植 / 爬藤植被".to_string(),
                    label_en: "shrub_foliage_overgrowth".to_string(),
                    scale: "micro|standard|grand".to_string(),
                    fits_span: "1x1..6x6".to_string(),
                });
            }
        }
    }

    out
}

/// Unconditional architectural envelope role classifier (`wall_cladding`, `roof_tile`, `floor_paving`, `window_glazing`)
/// plus 1.21.11 shelves/statues. Runs for ALL non-technical blocks regardless of HeroSpec/material-family hit!
pub(in crate::affordance) fn apply_envelope_roles(
    name: &str,
    arch: &str,
    path_set: &mut BTreeSet<String>,
    metaphors: &mut Vec<ScaledMetaphor>,
) {
    let mut push_role =
        |role: &str, label_zh: &str, label_en: &str, scale: &str, fits_span: &str| {
            path_set.insert(role_to_tree_path(role).to_string());
            if !metaphors.iter().any(|m| m.role == role) {
                metaphors.push(ScaledMetaphor {
                    role: role.to_string(),
                    label_zh: label_zh.to_string(),
                    label_en: label_en.to_string(),
                    scale: scale.to_string(),
                    fits_span: fits_span.to_string(),
                });
            }
        };

    if name.ends_with("_shelf") {
        push_role(
            "empty_shelf",
            "原生三格置物壁架 / 商铺展示货架",
            "native_3slot_display_shelf",
            "micro|standard",
            "1x1..4x2",
        );
    }
    if name.contains("copper_golem_statue") {
        push_role(
            "carved_relief",
            "蒸汽黄铜机偶雕像 / 壁龛装饰摆件",
            "copper_golem_figurine_statue",
            "micro|standard",
            "1x1",
        );
    }

    let is_full_cube_arch = matches!(
        arch,
        "full_cube_uniform" | "full_cube_layered" | "pillar_axis" | "full_cube_directional"
    );
    let is_glass = name == "glass"
        || name == "tinted_glass"
        || name == "glass_pane"
        || name.ends_with("_stained_glass")
        || name.ends_with("_stained_glass_pane")
        || name == "ice"
        || name == "packed_ice"
        || name == "blue_ice"
        || name.contains("copper_grate");
    if is_glass {
        push_role(
            "window_glazing",
            "采光玻璃 / 彩绘花窗 / 现代玻璃幕墙",
            "window_glazing_curtain_wall",
            "micro|standard|grand",
            "1x1..8x8",
        );
    }

    if is_full_cube_arch
        && !is_glass
        && !name.contains("leaves")
        && !name.contains("ore")
        && !name.contains("bed")
        && !name.contains("shulker")
        && !name.ends_with("_powder")
        && !name.contains("gravel")
        && !name.ends_with("sand")
    {
        let wall_mat = name.contains("stone")
            || name.contains("brick")
            || name.contains("deepslate")
            || name.contains("tuff")
            || name.contains("andesite")
            || name.contains("diorite")
            || name.contains("granite")
            || name.contains("quartz")
            || name.contains("calcite")
            || name.contains("terracotta")
            || name.contains("concrete")
            || name.contains("planks")
            || name.contains("wood")
            || name.contains("log")
            || name.contains("stem")
            || name.contains("prismarine")
            || name.contains("copper")
            || name.contains("purpur")
            || name.contains("basalt")
            || name.contains("nether")
            || name.contains("mud")
            || name.contains("wool")
            || name.contains("resin")
            || name.contains("cinnabar")
            || name.contains("sulfur")
            || name.contains("bone_block")
            || name.contains("obsidian");
        if wall_mat
            && !name.contains("torch")
            && !name.contains("lantern")
            && !name.contains("chest")
            && !name.contains("glowstone")
            && !name.contains("redstone_")
            && !name.contains("magma")
        {
            push_role(
                "wall_cladding",
                "建筑外墙主材 / 砌筑墙面与立面色带",
                "wall_cladding_masonry_envelope",
                "standard|grand",
                "2x2..24x16",
            );
        }
        let floor_mat = name.contains("planks")
            || name.contains("polished_")
            || name.contains("smooth_")
            || name.contains("bricks")
            || name.contains("tiles")
            || name.contains("terracotta")
            || name.contains("quartz")
            || name.contains("sandstone")
            || name.contains("cobblestone")
            || name.contains("andesite")
            || name.contains("diorite")
            || name.contains("granite")
            || name.contains("tuff")
            || name.contains("blackstone")
            || name.contains("mosaic")
            || name.contains("wool")
            || name.contains("concrete");
        if floor_mat && !name.contains("torch") && !name.contains("lantern") {
            push_role(
                "floor_paving",
                "室内地板 / 广场石板与庭院铺装",
                "floor_paving_plaza_decking",
                "micro|standard|grand",
                "2x2..32x32",
            );
        }
    }

    let roof_mat = name.contains("tile")
        || name.contains("brick")
        || name.contains("copper")
        || name.contains("prismarine")
        || name.contains("terracotta")
        || name.contains("planks")
        || name.contains("blackstone")
        || name.contains("deepslate")
        || name.contains("hay_block")
        || name.contains("bamboo_mosaic")
        || name.contains("nether")
        || name.contains("purpur")
        || name.contains("sandstone")
        || name.contains("quartz")
        || name.contains("wool")
        || name.contains("concrete")
        || name.contains("poplar");
    if roof_mat
        && (is_full_cube_arch || matches!(arch, "stair_step" | "half_slab"))
        && !name.ends_with("_powder")
        && !name.contains("ore")
        && !name.contains("torch")
        && !name.contains("lantern")
        && !name.contains("chest")
    {
        push_role(
            "roof_tile",
            "坡屋顶瓦材 / 檐口斜坡与穹顶表皮",
            "roof_tile_shingle_slope",
            "micro|standard|grand",
            "2x2..24x12",
        );
    }
}

/// Filter out non-buildable technical, infested, portal, or transient runtime blocks from Level-1 tree.
pub(in crate::affordance) fn is_non_buildable_technical_block(name: &str) -> bool {
    matches!(
        name,
        "air"
            | "cave_air"
            | "void_air"
            | "barrier"
            | "structure_void"
            | "structure_block"
            | "jigsaw"
            | "light"
            | "command_block"
            | "chain_command_block"
            | "repeating_command_block"
            | "moving_piston"
            | "piston_head"
            | "bubble_column"
            | "frosted_ice"
            | "nether_portal"
            | "end_portal"
            | "end_gateway"
            | "test_block"
            | "test_instance_block"
            | "water_cauldron"
            | "lava_cauldron"
            | "powder_snow_cauldron"
            | "fire"
            | "soul_fire"
            | "redstone_wire"
            | "tripwire"
            | "bamboo_sapling"
            | "potted_cactus"
            | "bedrock"
            | "spawner"
            | "trial_spawner"
            | "vault"
            | "end_portal_frame"
            | "reinforced_deepslate"
    ) || name.starts_with("infested_")
        || name.ends_with("_candle_cake")
        || (name.starts_with("attached_") && name.ends_with("_stem"))
}

pub(in crate::affordance) fn role_to_tree_path(role: &str) -> &'static str {
    match role {
        "wall_cladding" => "by_role/wall_cladding",
        "roof_tile" => "by_role/roof_tile",
        "floor_paving" => "by_role/floor_paving",
        "window_glazing" => "by_role/window_glazing",
        "column_base" | "column_capital" | "carved_pedestal" => "by_role/structural/column_base",
        "column_shaft"
        | "slender_brass_post"
        | "ivory_spindle"
        | "thin_iron_rod"
        | "fluted_classical_column"
        | "fluted_dark_column" => "by_role/structural/column_shaft",
        "corbel_bracket" | "gilded_bracket" => "by_role/structural/corbel_bracket",
        "arch_trim" | "wooden_bridge_slats" | "pergola_beam_roof" => "by_role/structural/arch_trim",
        "railing_grille"
        | "wrought_iron_grille"
        | "industrial_catwalk_grate"
        | "verdigris_grille"
        | "timber_truss_frame"
        | "window_mullion_trellis"
        | "verdigris_shutter_vent" => "by_role/structural/railing_grille",
        "shutter_louver" => "by_role/structural/shutter_louver",
        "roof_finial"
        | "delicate_finial"
        | "orb_finial"
        | "stone_finial_orb"
        | "copper_spire_finial"
        | "patina_spire_finial"
        | "ivory_spire"
        | "gothic_stone_spike" => "by_role/structural/roof_finial",
        "chimney_cap" | "terracotta_chimney_pot" => "by_role/structural/chimney_cap",
        "empty_shelf" | "empty_bookshelf" | "modular_bookshelf" => {
            "by_role/surface_face/empty_shelf"
        }
        "wood_panel"
        | "oak_cabinet_side"
        | "rustic_wood_panel"
        | "dark_framed_wainscot"
        | "birch_craft_panel"
        | "wood_louver_shutter"
        | "acoustic_wood_tile"
        | "solid_shutter_planter"
        | "coffered_luxury_shutter"
        | "shoji_paper_screen" => "by_role/surface_face/wood_panel",
        "metal_plate_vent"
        | "industrial_breaker_plate"
        | "dark_iron_counter"
        | "metal_vent_hatch" => "by_role/surface_face/metal_plate_vent",
        "parquet_tile" | "framed_stone_tile" | "banded_cobble_tile" | "wood_parquet_or_band" => {
            "by_role/surface_face/parquet_tile"
        }
        "woven_mat" | "rope_crate_tatami" | "thatch_tatami" | "rattan_tatami_parquet" => {
            "by_role/surface_face/woven_mat"
        }
        "carved_relief"
        | "carved_stone_capital"
        | "gothic_frieze_stone"
        | "ornate_keystone"
        | "concentric_stone_relief"
        | "dark_gothic_relief"
        | "neoclassical_marble_frieze" => "by_role/surface_face/carved_relief",
        "hanging_lamp" | "brass_lamp_bell" | "floating_orb_lamp" | "medieval_lantern"
        | "cyan_magic_lantern" => "by_role/lighting_heat/hanging_lamp",
        "standing_lamp"
        | "modern_tube_lamp"
        | "table_lantern"
        | "taper_candle"
        | "warm_frosted_lamp_globe"
        | "pearl_modern_lamp"
        | "cool_modern_panel_light" => "by_role/lighting_heat/standing_lamp",
        "hearth_glow" | "brazier_bowl" | "fireplace_logs" | "amber_organic_glow" => {
            "by_role/lighting_heat/hearth_glow"
        }
        "seat_surface" | "ornate_chair_arm" | "low_bench_cushion" | "chair_back_arm" => {
            "by_role/furniture_prop/seat_surface"
        }
        "table_top"
        | "solar_glass_counter"
        | "bamboo_frame_table"
        | "hearth_oven"
        | "rustic_stove"
        | "pedestal_table_top" => "by_role/furniture_prop/table_top",
        "container_basin"
        | "sink_basin"
        | "basin_sink"
        | "planter_pot"
        | "mug_planter"
        | "ceramic_vase"
        | "wooden_planter_barrel"
        | "tavern_cask"
        | "small_stone_urn" => "by_role/furniture_prop/container_basin",
        "reading_desk"
        | "reading_stand"
        | "alchemy_coffee_set"
        | "drafting_map_table"
        | "vintage_cabinet_speaker" => "by_role/furniture_prop/reading_desk",
        "wheel_pulley" | "sawblade_machinery" => "by_role/mechanical_industrial/wheel_pulley",
        "pipe_rod"
        | "pipe_flange"
        | "pipe_reducer"
        | "copper_pipe"
        | "verdigris_pipe"
        | "hanging_chain_cable"
        | "thin_iron_pole" => "by_role/mechanical_industrial/pipe_rod",
        "valve_switch" | "faucet_handle_valve" | "wall_faucet_hook" => {
            "by_role/mechanical_industrial/valve_switch"
        }
        "gauge_panel" | "sensor_console_face" | "cannon_pipe_port" | "steampunk_machine_box" => {
            "by_role/mechanical_industrial/gauge_panel"
        }
        "foliage_moss" | "roof_moss_cushion" => "by_role/nature_organic/foliage_moss",
        "crystal_spike" | "magic_crystal_accent" | "icicle_stalactite_spike" => {
            "by_role/nature_organic/crystal_spike"
        }
        _ => "by_role/structural/arch_trim",
    }
}

/// Strip `waxed_` and copper oxidation prefixes (`exposed_` / `weathered_` / `oxidized_`)
/// to map any copper variant onto its canonical base hero/family name.
pub(in crate::affordance) fn canonical_copper_base(
    raw_name: &str,
) -> (String, bool, Option<&'static str>) {
    let (no_wax, waxed) = match raw_name.strip_prefix("waxed_") {
        Some(rest) => (rest, true),
        None => (raw_name, false),
    };
    let (base, ox) = if let Some(r) = no_wax.strip_prefix("oxidized_") {
        (r, Some("oxidized"))
    } else if let Some(r) = no_wax.strip_prefix("weathered_") {
        (r, Some("weathered"))
    } else if let Some(r) = no_wax.strip_prefix("exposed_") {
        (r, Some("exposed"))
    } else {
        (no_wax, None)
    };
    (base.to_string(), waxed, ox)
}

/// Apply Material-Family Auto-Inheritance fallbacks (Item 3):
/// 1. Waxed/oxidized copper variants inherit their base copper hero affordances.
/// 2. All 16 `*_glazed_terracotta` inherit 4-tile rotational parquet & carved relief tips.
/// 3. All 16 `*_stained_glass` & `*_stained_glass_pane` inherit recessed glazing / rose-window tips.
/// 4. All 12 vanilla wood families inherit trapdoor, stripped log/stem, and hanging sign tips.
pub(in crate::affordance) fn apply_material_family_fallbacks(
    raw_name: &str,
    heroes: &HashMap<&'static str, HeroSpec>,
    path_set: &mut BTreeSet<String>,
    metaphors: &mut Vec<ScaledMetaphor>,
    face_tips: &mut Vec<ExposedFaceTip>,
    tags: &mut Vec<String>,
    name_zh: &mut String,
) -> bool {
    let mut matched_family = false;

    // 1. Copper Family Inheritance (strip `waxed_` + oxidation prefix)
    let (c_base, is_waxed, ox_stage) = canonical_copper_base(raw_name);
    if is_waxed || ox_stage.is_some() {
        let hero_opt = heroes.get(c_base.as_str()).or_else(|| {
            if c_base == "copper_trapdoor" {
                heroes.get("oxidized_copper_trapdoor")
            } else if c_base == "copper_grate" {
                heroes.get("copper_grate")
            } else if c_base == "lightning_rod" {
                heroes.get("lightning_rod")
            } else {
                None
            }
        });
        if let Some(hero) = hero_opt {
            matched_family = true;
            let prefix_zh = match ox_stage {
                Some("oxidized") => "氧化",
                Some("weathered") => "风化",
                Some("exposed") => "斑驳",
                _ => "",
            };
            let wax_zh = if is_waxed { "涂蜡" } else { "" };
            let clean_hero_zh = hero.name_zh.strip_prefix("氧化").unwrap_or(hero.name_zh);
            *name_zh = format!("{}{}{}", wax_zh, prefix_zh, clean_hero_zh);
            for &(tpath, role, lzh, len, sc, span) in hero.metaphors {
                path_set.insert(tpath.to_string());
                metaphors.push(ScaledMetaphor {
                    role: role.to_string(),
                    label_zh: lzh.to_string(),
                    label_en: len.to_string(),
                    scale: sc.to_string(),
                    fits_span: span.to_string(),
                });
            }
            for &(fc, st, mzh, men, fsc, bf_path) in hero.face_tips {
                path_set.insert(bf_path.to_string());
                let adapted_state = st.replacen(hero.id, raw_name, 1);
                face_tips.push(ExposedFaceTip {
                    face: fc.to_string(),
                    state: adapted_state,
                    metaphor_zh: mzh.to_string(),
                    metaphor_en: men.to_string(),
                    fits_scale: fsc.to_string(),
                });
            }
            for &tg in hero.extra_tags {
                tags.push(tg.to_string());
            }
            if is_waxed {
                tags.push("waxed".to_string());
            }
            if let Some(ox) = ox_stage {
                tags.push(ox.to_string());
                if ox == "oxidized" || ox == "weathered" {
                    tags.push("verdigris".to_string());
                    tags.push("青铜".to_string());
                }
            }
        } else if c_base.contains("copper_door")
            || c_base.contains("copper_bars")
            || c_base.contains("copper_chain")
            || c_base.contains("copper_lantern")
        {
            matched_family = true;
            tags.push("copper".to_string());
            tags.push("steampunk".to_string());
            if c_base.contains("copper_bars") {
                path_set.insert("by_role/structural/railing_grille".to_string());
                metaphors.push(ScaledMetaphor {
                    role: "railing_grille".to_string(),
                    label_zh: "铜制铁艺窗格 / 蒸汽管道护栏".to_string(),
                    label_en: "copper_wrought_grille_railing".to_string(),
                    scale: "micro|standard".to_string(),
                    fits_span: "1x1..3x3".to_string(),
                });
            } else if c_base.contains("copper_chain") {
                path_set.insert("by_role/mechanical_industrial/pipe_rod".to_string());
                metaphors.push(ScaledMetaphor {
                    role: "pipe_rod".to_string(),
                    label_zh: "铜链吊索 / 蒸汽吊灯拉杆".to_string(),
                    label_en: "copper_hanging_chain_cable".to_string(),
                    scale: "micro|standard".to_string(),
                    fits_span: "1x1..1x6".to_string(),
                });
            } else if c_base.contains("copper_lantern") {
                path_set.insert("by_role/lighting_heat/hanging_lamp".to_string());
                metaphors.push(ScaledMetaphor {
                    role: "hanging_lamp".to_string(),
                    label_zh: "铜制复古提灯 / 蒸汽朋克路灯灯头".to_string(),
                    label_en: "copper_vintage_lantern".to_string(),
                    scale: "micro|standard".to_string(),
                    fits_span: "1x1".to_string(),
                });
            } else if c_base.contains("copper_door") {
                path_set.insert("by_role/surface_face/metal_plate_vent".to_string());
                metaphors.push(ScaledMetaphor {
                    role: "metal_plate_vent".to_string(),
                    label_zh: "铜制工业舱门 / 蒸汽朋克玻璃格门".to_string(),
                    label_en: "copper_industrial_hatch_door".to_string(),
                    scale: "micro|standard".to_string(),
                    fits_span: "1x2".to_string(),
                });
            }
        }
    }

    // 2. 16-Color `*_glazed_terracotta` Family (4-tile rotational mandala floor & carved relief!)
    if raw_name.ends_with("_glazed_terracotta") {
        matched_family = true;
        let col = raw_name
            .strip_suffix("_glazed_terracotta")
            .unwrap_or("colored");
        path_set.insert("by_role/surface_face/parquet_tile".to_string());
        path_set.insert("by_role/surface_face/carved_relief".to_string());
        path_set.insert("by_face/parquet_tile".to_string());
        path_set.insert("by_face/carved_relief".to_string());
        metaphors.push(ScaledMetaphor {
            role: "parquet_tile".to_string(),
            label_zh: "4格旋转对称拼花地砖 / 拜占庭彩色釉面壁饰".to_string(),
            label_en: "4tile_rotational_parquet_mandala".to_string(),
            scale: "standard|grand".to_string(),
            fits_span: "2x2..6x6".to_string(),
        });
        metaphors.push(ScaledMetaphor {
            role: "carved_relief".to_string(),
            label_zh: "彩色琉璃浮雕腰线 / 异域风情门楣雕饰".to_string(),
            label_en: "glazed_ceramic_relief_frieze".to_string(),
            scale: "micro|standard".to_string(),
            fits_span: "1x1..3x1".to_string(),
        });
        face_tips.push(ExposedFaceTip {
            face: "top".to_string(),
            state: format!("{}[facing=north]", raw_name),
            metaphor_zh: "4块按 N/E/S/W 围绕中心旋转拼接形成华丽对称花砖地毯！".to_string(),
            metaphor_en: "rotational_4tile_symmetrical_floor_medallion".to_string(),
            fits_scale: "standard|grand".to_string(),
        });
        tags.extend([
            col.to_string(),
            "glazed_terracotta".to_string(),
            "parquet".to_string(),
            "tile".to_string(),
            "mosaic".to_string(),
            "byzantine".to_string(),
            "拼花地砖".to_string(),
            "釉面陶瓦".to_string(),
            "浮雕".to_string(),
        ]);
    }

    // 3. 16-Color `*_stained_glass` & `*_stained_glass_pane` Family
    if raw_name.ends_with("_stained_glass") || raw_name.ends_with("_stained_glass_pane") {
        matched_family = true;
        let is_pane = raw_name.ends_with("_pane");
        let col = raw_name
            .strip_suffix("_stained_glass_pane")
            .or_else(|| raw_name.strip_suffix("_stained_glass"))
            .unwrap_or("colored");
        path_set.insert("by_role/structural/railing_grille".to_string());
        if is_pane {
            metaphors.push(ScaledMetaphor {
                role: "railing_grille".to_string(),
                label_zh: "内退彩绘玻璃窗 / 哥特玫瑰窗薄片 / 现代玻璃护栏".to_string(),
                label_en: "recessed_stained_glass_lancet_balustrade".to_string(),
                scale: "micro|standard|grand".to_string(),
                fits_span: "1x1..5x7".to_string(),
            });
            face_tips.push(ExposedFaceTip {
                face: "front".to_string(),
                state: raw_name.to_string(),
                metaphor_zh: "比外墙内退 0.5 格形成天然窗洞进深阴影，混搭双色可拼哥特彩绘花窗！"
                    .to_string(),
                metaphor_en: "half_block_recessed_stained_window_depth".to_string(),
                fits_scale: "micro|standard|grand".to_string(),
            });
        } else {
            metaphors.push(ScaledMetaphor {
                role: "standing_lamp".to_string(),
                label_zh: "背光彩绘幕墙 / 彩色雾化采光天窗 / 奇幻光幕".to_string(),
                label_en: "backlit_stained_curtain_wall_skylight".to_string(),
                scale: "standard|grand".to_string(),
                fits_span: "1x1..8x8".to_string(),
            });
            face_tips.push(ExposedFaceTip {
                face: "front".to_string(),
                state: raw_name.to_string(),
                metaphor_zh: "多层叠放可制造彩色景深渐变雾效，背后藏灯可作彩色发光灯箱！"
                    .to_string(),
                metaphor_en: "layered_fog_or_backlit_stained_lightbox".to_string(),
                fits_scale: "standard|grand".to_string(),
            });
        }
        tags.extend([
            col.to_string(),
            "stained_glass".to_string(),
            "window".to_string(),
            "rose_window".to_string(),
            "lancet".to_string(),
            "彩绘玻璃".to_string(),
            "花窗".to_string(),
        ]);
    }

    // 4. All 12 Vanilla Wood Families: trapdoors, stripped logs/woods/stems, and hanging signs!
    const WOOD_FAMILIES: &[(&str, &str)] = &[
        ("oak", "橡木"),
        ("spruce", "云杉"),
        ("birch", "白桦"),
        ("jungle", "丛林木"),
        ("acacia", "金合欢"),
        ("dark_oak", "深色橡木"),
        ("mangrove", "红树木"),
        ("cherry", "樱花木"),
        ("bamboo", "竹木"),
        ("crimson", "绯红菌木"),
        ("warped", "诡异菌木"),
        ("pale_oak", "苍白橡木"),
    ];
    for &(wkey, wzh) in WOOD_FAMILIES {
        if raw_name == format!("{}_trapdoor", wkey) && !heroes.contains_key(raw_name) {
            matched_family = true;
            *name_zh = format!("{}活板门", wzh);
            path_set.insert("by_role/surface_face/wood_panel".to_string());
            path_set.insert("by_role/furniture_prop/seat_surface".to_string());
            path_set.insert("by_face/wood_panel".to_string());
            metaphors.push(ScaledMetaphor {
                role: "wood_panel".to_string(),
                label_zh: format!("{}百叶窗扇 / 花箱围板 / 护墙柜门 / 椅背扶手", wzh),
                label_en: format!("{}_shutter_planter_cabinet_chairback", wkey),
                scale: "micro|standard".to_string(),
                fits_span: "1x1..3x2".to_string(),
            });
            face_tips.push(ExposedFaceTip {
                face: "front".to_string(),
                state: format!("{}[facing=north,open=true]", raw_name),
                metaphor_zh: format!("竖起作 0.19 格超薄{}窗扇/护墙木板/书架侧板！", wzh),
                metaphor_en: format!("vertical_thin_{}_shutter_or_panel", wkey),
                fits_scale: "micro|standard".to_string(),
            });
            tags.extend([
                wkey.to_string(),
                wzh.to_string(),
                "shutter".to_string(),
                "cabinet".to_string(),
                "wood_panel".to_string(),
                "百叶窗".to_string(),
                "花箱".to_string(),
                "椅背".to_string(),
            ]);
            break;
        }
        if raw_name == format!("stripped_{}_log", wkey)
            || raw_name == format!("stripped_{}_wood", wkey)
            || raw_name == format!("stripped_{}_stem", wkey)
            || raw_name == format!("stripped_{}_hyphae", wkey)
            || (wkey == "bamboo" && raw_name == "stripped_bamboo_block")
        {
            matched_family = true;
            *name_zh = format!("去皮{}原木", wzh);
            path_set.insert("by_role/structural/column_shaft".to_string());
            path_set.insert("by_role/surface_face/wood_panel".to_string());
            path_set.insert("by_face/wood_panel".to_string());
            metaphors.push(ScaledMetaphor {
                role: "column_shaft".to_string(),
                label_zh: format!("{}去皮木构承重梁柱 / 半木结构框架", wzh),
                label_en: format!("stripped_{}_timber_framing_beam", wkey),
                scale: "micro|standard|grand".to_string(),
                fits_span: "1x1..1x8".to_string(),
            });
            face_tips.push(ExposedFaceTip {
                face: "side".to_string(),
                state: format!("{}[axis=y]", raw_name),
                metaphor_zh: format!(
                    "无缝细腻去皮{}直纹墙面/横梁/现代护墙板（比木板更顺滑无接缝）！",
                    wzh
                ),
                metaphor_en: format!("smooth_barkless_{}_timber_beam_paneling", wkey),
                fits_scale: "micro|standard|grand".to_string(),
            });
            tags.extend([
                wkey.to_string(),
                wzh.to_string(),
                "stripped_log".to_string(),
                "timber".to_string(),
                "beam".to_string(),
                "木构".to_string(),
                "梁柱".to_string(),
                "去皮原木".to_string(),
            ]);
            break;
        }
        if raw_name == format!("{}_hanging_sign", wkey)
            || raw_name == format!("{}_wall_hanging_sign", wkey)
        {
            matched_family = true;
            *name_zh = format!("{}悬挂告示牌", wzh);
            path_set.insert("by_role/surface_face/wood_panel".to_string());
            path_set.insert("by_role/structural/corbel_bracket".to_string());
            path_set.insert("by_face/wood_panel".to_string());
            metaphors.push(ScaledMetaphor {
                role: "wood_panel".to_string(),
                label_zh: format!("{}商铺悬挑招牌 / 檐下垂挂木牌 / 超薄隔断帘片", wzh),
                label_en: format!("{}_shop_hanging_signboard_valance", wkey),
                scale: "micro|standard".to_string(),
                fits_span: "1x1..2x1".to_string(),
            });
            face_tips.push(ExposedFaceTip {
                face: "front".to_string(),
                state: raw_name.to_string(),
                metaphor_zh: format!(
                    "双铁链垂吊{}极薄木牌：作酒馆招牌、屋檐垂帘、中式牌匾或灯笼翼片！",
                    wzh
                ),
                metaphor_en: format!("chain_hung_thin_{}_signboard_valance", wkey),
                fits_scale: "micro|standard".to_string(),
            });
            tags.extend([
                wkey.to_string(),
                wzh.to_string(),
                "hanging_sign".to_string(),
                "sign".to_string(),
                "shop".to_string(),
                "plaque".to_string(),
                "招牌".to_string(),
                "牌匾".to_string(),
                "悬挂告示牌".to_string(),
            ]);
            break;
        }
    }

    matched_family
}

pub(in crate::affordance) fn parse_patches_into(
    raw: &str,
    source_label: &str,
    map: &mut HashMap<String, ExternalAffordancePatch>,
) {
    let root: Value = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(err) => {
            eprintln!(
                "[ouranix][affordance] warning: failed to parse top-level JSON in {}: {}",
                source_label, err
            );
            return;
        }
    };
    let arr_opt = root
        .get("entries")
        .and_then(|v| v.as_array())
        .or_else(|| root.as_array());
    let Some(items) = arr_opt else {
        eprintln!(
            "[ouranix][affordance] warning: expected 'entries' array in {}",
            source_label
        );
        return;
    };
    for (idx_item, item) in items.iter().enumerate() {
        match serde_json::from_value::<ExternalAffordancePatch>(item.clone()) {
            Ok(mut patch) => {
                let id_clean = patch.id.trim().to_lowercase();
                if id_clean.is_empty() {
                    continue;
                }
                let norm_id = if id_clean.contains(':') {
                    id_clean
                } else {
                    format!("minecraft:{}", id_clean)
                };
                patch.id = norm_id.clone();
                map.insert(norm_id, patch);
            }
            Err(err) => {
                eprintln!(
                    "[ouranix][affordance] warning: skipping malformed entry #{} in {}: {}",
                    idx_item, source_label, err
                );
            }
        }
    }
}

pub(in crate::affordance) fn external_patches_stamp(assets_dir: &Path, library_dir: &Path) -> u64 {
    let p0 = assets_dir.join("block_affordances.json");
    let p1 = library_dir.join("custom_affordances.json");
    file_mtime_stamp(&p0) ^ file_mtime_stamp(&p1).rotate_left(7)
}

/// Per-entry tolerant external affordance patch loader:
/// 1) Baked-in `include_str!("../assets/block_affordances.json")` (guaranteed even without external assets/)
/// 2) Hot-override from `<assets_dir>/block_affordances.json`
/// 3) User/corpus override from `<library_dir>/custom_affordances.json`
pub(in crate::affordance) fn load_external_patches(
    assets_dir: &Path,
    library_dir: &Path,
) -> (HashMap<String, ExternalAffordancePatch>, u64) {
    let mut map = HashMap::new();
    parse_patches_into(
        EMBEDDED_BLOCK_AFFORDANCES_JSON,
        "embedded:block_affordances.json",
        &mut map,
    );
    let paths = [
        assets_dir.join("block_affordances.json"),
        library_dir.join("custom_affordances.json"),
    ];
    for p in &paths {
        if let Ok(raw) = fs::read_to_string(p) {
            parse_patches_into(&raw, &p.display().to_string(), &mut map);
        }
    }
    (map, external_patches_stamp(assets_dir, library_dir))
}
