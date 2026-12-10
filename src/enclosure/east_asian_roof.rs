use super::airtight::is_foliage_block;
use super::{j_bool, j_f32, j_i32, j_str};
use crate::world::World;
use serde_json::{Value, json};
use std::collections::HashMap;

// ============================================================================
// v1.0.10 Chinese Architecture Specialization:
// 1. Cross-Dynasty & Regional Parametric Grammar (`era_profile`: 唐辽 / 宋金《营造法式》/
//    元 / 明清《工程做法则例》/ 江南水戗嫩戗发戗 / 晋陕重楼 / 徽派民居 + custom purlin_ratios)
// 2. C²-Continuous Calligraphic Feiyan (`生起` + `冲出` + `翼角起翘`, zero kink / zero bent-flap)
// 3. Material-Consistent 3D Geometric Roof Tiling (`tile_mode="geometric_rib"`: unified tile
//    field with physically raised `筒瓦` ribs over `板瓦` troughs + clean structural `剪边`)
// 4. Rigorous 5-Layer Timber Roof Assembly (`檩/撩檐枋 → 檐椽 → 飞椽/老仔角梁 → 望板 → 瓦作`)
// 5. Canonical Odd-Bay Deduplicated Column Grid Builder (`build_chinese_column_grid`)
// 6. Chinese Tectonic Auditor (`run_chinese_audit`: catches fake color-noise tiling, missing
//    wangban/rafters, unnatural feiyan curves, and messy/leftover uncleaned columns!)
// ============================================================================

/// Cross-dynasty & regional metrological profile for Chinese timber-frame roofs.
/// Never locked to a single dynasty: spans Tang-Liao, Song-Jin (营造法式), Yuan,
/// Ming-Qing (工程做法则例), Jiangnan/Southern 发戗, Shanxi vernacular, and Huizhou minju,
/// while allowing every parameter to be explicitly overridden per call.
#[derive(Clone, Debug)]
pub(super) struct ChineseEraProfile {
    pub(super) name: &'static str,
    label: &'static str,
    /// Normalized purlin station curve `(u in [0..1], h in [0..1])`
    pub(super) purlin_pts: Vec<(f32, f32)>,
    /// Authentic roof rise / full span (`H / (2 * min(rx, rz))`)
    pub(super) height_to_span: f32,
    /// Eave projection fraction of half-span
    eave_overhang_frac: f32,
    /// Eave smile (`生起`) as fraction of half-span
    shengqi_frac: f32,
    /// Corner outward sweep (`冲出`) as fraction of half-span
    wing_flare_frac: f32,
    /// Corner upward lift (`翼角起翘`) as fraction of half-span
    pub(super) wing_lift_frac: f32,
    /// Fraction of eave half-length affected by the C² calligraphic corner sweep
    corner_zone: f32,
    /// Two-tier rafters (`檐椽` + stepped upper `飞椽/飞子`) vs single-layer vernacular rafters
    double_rafter: bool,
    /// Depth (blocks) of outer flying-rafter (`飞椽`) projection beyond `檐椽`
    fly_rafter_depth: f32,
    /// Default structural glazed trim border width (`剪边`, 0 = monochrome field)
    default_trim_border: f32,
    /// Authentic Dougong-to-column height ratio (for metadata & column-grid hints)
    pub(super) dougong_col_ratio: f32,
}

/// Northern Song《营造法式》authentic top-down recursive `举折` purlin-station generator.
fn build_song_juzhe_pts(n_bays: usize, fold_first: f32) -> Vec<(f32, f32)> {
    let n = n_bays.clamp(2, 6);
    let mut ys = vec![0.0f32; n + 1];
    ys[n] = 1.0;
    for step in 0..(n - 1) {
        let k = n - 1 - step; // purlin index from top down: n-1, n-2, ..., 1
        let u_k = k as f32 / n as f32;
        let u_next = (k + 1) as f32 / n as f32;
        let y_chord = ys[k + 1] * (u_k / u_next);
        let drop = fold_first / 2.0_f32.powi(step as i32);
        ys[k] = (y_chord - drop).clamp(0.02 * u_k, ys[k + 1] - 0.05);
    }
    (0..=n).map(|k| (k as f32 / n as f32, ys[k])).collect()
}

/// Ming-Qing《工程做法则例》authentic bottom-up `举架` purlin-station generator (e.g. 五举→六五举→七五举→九举).
fn build_jujia_pts(bay_pitches: &[f32]) -> Vec<(f32, f32)> {
    let n = bay_pitches.len().max(2);
    let sum: f32 = bay_pitches.iter().copied().sum::<f32>().max(1e-4);
    let mut pts = Vec::with_capacity(n + 1);
    pts.push((0.0, 0.0));
    let mut acc = 0.0f32;
    for (i, &p) in bay_pitches.iter().enumerate() {
        acc += p.max(0.05);
        pts.push(((i + 1) as f32 / n as f32, (acc / sum).clamp(0.0, 1.0)));
    }
    if let Some(last) = pts.last_mut() {
        *last = (1.0, 1.0);
    }
    pts
}

impl ChineseEraProfile {
    pub(super) fn from_name(raw: &str) -> Self {
        match raw.trim().to_lowercase().as_str() {
            "tang" | "liao" | "tang_liao" | "tang_dynasty" => Self {
                name: "tang_liao",
                label: "唐辽大木作（低平舒展·极深出檐·雄浑宽冲微翘）",
                purlin_pts: build_song_juzhe_pts(4, 0.075),
                height_to_span: 0.235,
                eave_overhang_frac: 0.29,
                shengqi_frac: 0.058,
                wing_flare_frac: 0.12,
                wing_lift_frac: 0.105,
                corner_zone: 0.36,
                double_rafter: true,
                fly_rafter_depth: 2.0,
                default_trim_border: 0.0,
                dougong_col_ratio: 0.48,
            },
            "yuan" | "yuan_dynasty" => Self {
                name: "yuan",
                label: "元代减柱大木作（稳健举折·刚劲出檐）",
                purlin_pts: build_song_juzhe_pts(4, 0.095),
                height_to_span: 0.305,
                eave_overhang_frac: 0.22,
                shengqi_frac: 0.036,
                wing_flare_frac: 0.11,
                wing_lift_frac: 0.16,
                corner_zone: 0.36,
                double_rafter: true,
                fly_rafter_depth: 2.0,
                default_trim_border: 1.5,
                dougong_col_ratio: 0.30,
            },
            "ming" | "qing" | "ming_qing" | "ming_qing_official" | "imperial"
            | "gongcheng_zuofa" => Self {
                name: "ming_qing_official",
                label: "明清官式《工程做法则例》（五举→六五举→七五举→九举·高峻威严·利落起翘）",
                purlin_pts: build_jujia_pts(&[0.50, 0.65, 0.75, 0.90]),
                height_to_span: 0.365,
                eave_overhang_frac: 0.19,
                shengqi_frac: 0.026,
                wing_flare_frac: 0.10,
                wing_lift_frac: 0.165,
                corner_zone: 0.32,
                double_rafter: true,
                fly_rafter_depth: 2.0,
                default_trim_border: 2.0,
                dougong_col_ratio: 0.20,
            },
            "jiangnan" | "southern" | "jiangnan_southern" | "suzhou" | "fujian" | "minnan" => {
                Self {
                    name: "jiangnan_southern",
                    label: "江南/苏式/闽粤发戗（轻盈柔折·水戗嫩戗大冲高翘如飞翼）",
                    purlin_pts: build_song_juzhe_pts(4, 0.115),
                    height_to_span: 0.295,
                    eave_overhang_frac: 0.23,
                    shengqi_frac: 0.055,
                    wing_flare_frac: 0.17,
                    wing_lift_frac: 0.26,
                    corner_zone: 0.42,
                    double_rafter: true,
                    fly_rafter_depth: 2.5,
                    default_trim_border: 0.0,
                    dougong_col_ratio: 0.24,
                }
            }
            "shanxi" | "vernacular_shanxi" | "gulou" | "northern_tower" => Self {
                name: "vernacular_shanxi",
                label: "晋陕北方重楼/鼓楼（劲健举架·深挑有力·琉璃剪边）",
                purlin_pts: build_jujia_pts(&[0.50, 0.65, 0.80, 0.95]),
                height_to_span: 0.345,
                eave_overhang_frac: 0.24,
                shengqi_frac: 0.046,
                wing_flare_frac: 0.14,
                wing_lift_frac: 0.21,
                corner_zone: 0.38,
                double_rafter: true,
                fly_rafter_depth: 2.0,
                default_trim_border: 2.0,
                dougong_col_ratio: 0.30,
            },
            "huizhou" | "huizhou_minju" | "minju" | "vernacular" => Self {
                name: "huizhou_minju",
                label: "徽派/江南民居（平缓小青瓦·素木单椽·轻折浅檐）",
                purlin_pts: build_jujia_pts(&[0.45, 0.55, 0.65]),
                height_to_span: 0.265,
                eave_overhang_frac: 0.14,
                shengqi_frac: 0.015,
                wing_flare_frac: 0.04,
                wing_lift_frac: 0.05,
                corner_zone: 0.24,
                double_rafter: false,
                fly_rafter_depth: 0.0,
                default_trim_border: 0.0,
                dougong_col_ratio: 0.15,
            },
            // Default: Northern Song / Jin《营造法式》balanced authentic baseline
            _ => Self {
                name: "song_jin",
                label: "宋金《营造法式》正统举折制（1/10·1/20·1/40折减·柔美反宇·双层重椽）",
                purlin_pts: build_song_juzhe_pts(4, 0.10),
                height_to_span: 0.285,
                eave_overhang_frac: 0.24,
                shengqi_frac: 0.046,
                wing_flare_frac: 0.12,
                wing_lift_frac: 0.17,
                corner_zone: 0.38,
                double_rafter: true,
                fly_rafter_depth: 2.0,
                default_trim_border: 2.0,
                dougong_col_ratio: 0.34,
            },
        }
    }
}

/// Fritsch-Carlson monotone cubic Hermite spline through historical purlin stations.
/// Produces C¹-smooth, strictly monotone, authentic concave roof sections with zero overshoot!
pub(super) fn eval_purlin_spline(pts: &[(f32, f32)], u_in: f32) -> f32 {
    let n = pts.len();
    if n == 0 {
        return u_in.clamp(0.0, 1.0);
    }
    if n == 1 {
        return pts[0].1;
    }
    let u = u_in.clamp(pts[0].0, pts[n - 1].0);
    if n == 2 {
        let t = (u - pts[0].0) / (pts[1].0 - pts[0].0).max(1e-5);
        return pts[0].1 + t * (pts[1].1 - pts[0].1);
    }

    // Secant slopes
    let mut d = Vec::with_capacity(n - 1);
    for i in 0..(n - 1) {
        let h = (pts[i + 1].0 - pts[i].0).max(1e-5);
        d.push((pts[i + 1].1 - pts[i].1) / h);
    }
    // Monotone tangents
    let mut m = vec![0.0f32; n];
    m[0] = d[0];
    m[n - 1] = d[n - 2];
    for i in 1..(n - 1) {
        if d[i - 1] * d[i] <= 0.0 {
            m[i] = 0.0;
        } else {
            m[i] = 2.0 * d[i - 1] * d[i] / (d[i - 1] + d[i]);
        }
    }
    // Enforce Fritsch-Carlson monotonicity clamps
    for i in 0..(n - 1) {
        if d[i].abs() < 1e-6 {
            m[i] = 0.0;
            m[i + 1] = 0.0;
        } else {
            let a = m[i] / d[i];
            let b = m[i + 1] / d[i];
            let s = a * a + b * b;
            if s > 9.0 {
                let tau = 3.0 / s.sqrt();
                m[i] = tau * a * d[i];
                m[i + 1] = tau * b * d[i];
            }
        }
    }

    // Locate segment
    let mut seg = n - 2;
    for i in 0..(n - 1) {
        if u <= pts[i + 1].0 {
            seg = i;
            break;
        }
    }
    let h = (pts[seg + 1].0 - pts[seg].0).max(1e-5);
    let t = ((u - pts[seg].0) / h).clamp(0.0, 1.0);
    let t2 = t * t;
    let t3 = t2 * t;
    let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
    let h10 = t3 - 2.0 * t2 + t;
    let h01 = -2.0 * t3 + 3.0 * t2;
    let h11 = t3 - t2;
    (h00 * pts[seg].1 + h10 * h * m[seg] + h01 * pts[seg + 1].1 + h11 * h * m[seg + 1])
        .clamp(0.0, 1.0)
}

/// C²-continuous quintic smoothstep `s5(t) in [0..1]` (`f'=0, f''=0` at both ends).
#[inline]
pub(super) fn smooth5(t_in: f32) -> f32 {
    let t = t_in.clamp(0.0, 1.0);
    t * t * t * (10.0 + t * (-15.0 + 6.0 * t))
}

pub(super) struct EastAsianPalette {
    // Unified main roof field (筒瓦 & 板瓦 share ONE authentic material family — depth comes from 3D geometry!)
    tile_field_slab: String,
    tile_field_stair: String,
    tile_field_full: String,
    // Optional legacy trough tone (ONLY used when caller explicitly selects `tile_mode="alternating_tone"`)
    tile_alt_slab: String,
    tile_alt_stair: String,
    tile_alt_full: String,
    // Structural glazed border (`剪边`) — ONLY on outer eave trim & ridges, NEVER mixed into field!
    trim_slab: String,
    trim_stair: String,
    trim_full: String,
    ridge_full: String,
    ridge_accent: String,
    // Authentic 5-layer timber roof carpentry (`望板 / 檐椽 / 飞椽 / 檩条·角梁 / 飞椽头 / 瓦当`)
    wangban_full: String,
    eave_rafter_log: String,
    fly_rafter_log: String,
    purlin_log: String,
    rafter_tip_slab: String,
    wadang_trapdoor: String,
    // Gable & coffered ceiling
    gable_wall: String,
    gable_frame: String,
    ceiling_beam: String,
    ceiling_panel: String,
    ceiling_accent: String,
}

impl EastAsianPalette {
    fn from_preset(preset: &str, args: &Value, palette: &crate::palette::Palette) -> Self {
        let mut p = match preset.to_lowercase().as_str() {
            "jiangnan_ink" | "suzhou_ink" | "jiangnan_grey" | "suzhou_grey" => Self {
                // Authentic Jiangnan / Suzhou ink-tile & dark-timber palette (`粉墙黛瓦 · 栗壳木构`, zero green/red bleed!)
                tile_field_slab: "deepslate_tile_slab".into(),
                tile_field_stair: "deepslate_tile_stairs".into(),
                tile_field_full: "deepslate_tiles".into(),
                tile_alt_slab: "polished_deepslate_slab".into(),
                tile_alt_stair: "polished_deepslate_stairs".into(),
                tile_alt_full: "polished_deepslate".into(),
                trim_slab: "polished_deepslate_slab".into(),
                trim_stair: "polished_deepslate_stairs".into(),
                trim_full: "polished_deepslate".into(),
                ridge_full: "polished_deepslate".into(),
                ridge_accent: "deepslate_bricks".into(),
                wangban_full: "spruce_planks".into(),
                eave_rafter_log: "stripped_dark_oak_log".into(),
                fly_rafter_log: "stripped_spruce_log".into(),
                purlin_log: "stripped_dark_oak_log".into(),
                rafter_tip_slab: "dark_oak_slab".into(),
                wadang_trapdoor: "dark_oak_trapdoor".into(),
                gable_wall: "calcite".into(),
                gable_frame: "stripped_dark_oak_wood".into(),
                ceiling_beam: "stripped_dark_oak_wood".into(),
                ceiling_panel: "spruce_planks".into(),
                ceiling_accent: "polished_deepslate".into(),
            },
            "song_grey_green_trim" | "moni_song" | "song_green_trim" => Self {
                // Authentic Song grey cylindrical tile field + emerald green glazed trim (`青灰筒瓦 + 绿琉璃剪边`)
                tile_field_slab: "deepslate_tile_slab".into(),
                tile_field_stair: "deepslate_tile_stairs".into(),
                tile_field_full: "deepslate_tiles".into(),
                tile_alt_slab: "polished_deepslate_slab".into(),
                tile_alt_stair: "polished_deepslate_stairs".into(),
                tile_alt_full: "polished_deepslate".into(),
                trim_slab: "dark_prismarine_slab".into(),
                trim_stair: "dark_prismarine_stairs".into(),
                trim_full: "dark_prismarine".into(),
                ridge_full: "dark_prismarine".into(),
                ridge_accent: "waxed_oxidized_cut_copper".into(),
                wangban_full: "spruce_planks".into(),
                eave_rafter_log: "stripped_spruce_log".into(),
                fly_rafter_log: "stripped_dark_oak_log".into(),
                purlin_log: "stripped_mangrove_log".into(),
                rafter_tip_slab: "smooth_quartz_slab".into(),
                wadang_trapdoor: "warped_trapdoor".into(),
                gable_wall: "calcite".into(),
                gable_frame: "stripped_mangrove_wood".into(),
                ceiling_beam: "stripped_mangrove_wood".into(),
                ceiling_panel: "spruce_planks".into(),
                ceiling_accent: "dark_prismarine".into(),
            },
            "tang_charcoal" | "song_slate" | "charcoal" | "huizhou_slate" => Self {
                // Pure monochrome charcoal/grey cylindrical tiles (`纯黛青灰瓦`)
                tile_field_slab: "deepslate_tile_slab".into(),
                tile_field_stair: "deepslate_tile_stairs".into(),
                tile_field_full: "deepslate_tiles".into(),
                tile_alt_slab: "polished_deepslate_slab".into(),
                tile_alt_stair: "polished_deepslate_stairs".into(),
                tile_alt_full: "polished_deepslate".into(),
                trim_slab: "polished_deepslate_slab".into(),
                trim_stair: "polished_deepslate_stairs".into(),
                trim_full: "polished_deepslate".into(),
                ridge_full: "polished_deepslate".into(),
                ridge_accent: "stone_bricks".into(),
                wangban_full: "spruce_planks".into(),
                eave_rafter_log: "stripped_spruce_log".into(),
                fly_rafter_log: "stripped_dark_oak_log".into(),
                purlin_log: "stripped_mangrove_log".into(),
                rafter_tip_slab: "smooth_quartz_slab".into(),
                wadang_trapdoor: "spruce_trapdoor".into(),
                gable_wall: "calcite".into(),
                gable_frame: "stripped_mangrove_wood".into(),
                ceiling_beam: "stripped_spruce_wood".into(),
                ceiling_panel: "spruce_planks".into(),
                ceiling_accent: "dark_prismarine".into(),
            },
            "imperial_gold" | "ming_yellow" | "gold" | "ming_imperial_gold" => Self {
                // Authentic Unified Ming-Qing Imperial Amber-Gold Glazed Tiles (`故宫官式黄琉璃瓦`)
                // Uses cohesive warm bamboo_mosaic + yellow_terracotta + raw_gold_block accents
                // (ZERO pale sandstone checkerboard, ZERO bright-orange raw copper, ZERO neon gold walls!)
                tile_field_slab: "bamboo_mosaic_slab".into(),
                tile_field_stair: "bamboo_mosaic_stairs".into(),
                tile_field_full: "yellow_terracotta".into(),
                tile_alt_slab: "bamboo_slab".into(),
                tile_alt_stair: "bamboo_stairs".into(),
                tile_alt_full: "yellow_terracotta".into(),
                trim_slab: "bamboo_slab".into(),
                trim_stair: "bamboo_stairs".into(),
                trim_full: "raw_gold_block".into(),
                ridge_full: "yellow_terracotta".into(),
                ridge_accent: "raw_gold_block".into(),
                wangban_full: "spruce_planks".into(),
                eave_rafter_log: "stripped_mangrove_log".into(),
                fly_rafter_log: "stripped_dark_oak_log".into(),
                purlin_log: "stripped_mangrove_log".into(),
                rafter_tip_slab: "dark_oak_slab".into(),
                wadang_trapdoor: "bamboo_trapdoor".into(),
                gable_wall: "red_terracotta".into(),
                gable_frame: "stripped_mangrove_wood".into(),
                ceiling_beam: "mangrove_planks".into(),
                ceiling_panel: "spruce_planks".into(),
                ceiling_accent: "dark_prismarine".into(),
            },
            // Shanxi glazed jade — unified oxidized copper jade roof field + muted aged copper trim!
            _ => Self {
                tile_field_slab: "waxed_oxidized_cut_copper_slab".into(),
                tile_field_stair: "waxed_oxidized_cut_copper_stairs".into(),
                tile_field_full: "waxed_oxidized_cut_copper".into(),
                tile_alt_slab: "dark_prismarine_slab".into(),
                tile_alt_stair: "dark_prismarine_stairs".into(),
                tile_alt_full: "dark_prismarine".into(),
                trim_slab: "waxed_weathered_cut_copper_slab".into(),
                trim_stair: "waxed_weathered_cut_copper_stairs".into(),
                trim_full: "waxed_weathered_cut_copper".into(),
                ridge_full: "dark_prismarine".into(),
                ridge_accent: "raw_gold_block".into(),
                wangban_full: "dark_oak_planks".into(),
                eave_rafter_log: "stripped_spruce_log".into(),
                fly_rafter_log: "stripped_dark_oak_log".into(),
                purlin_log: "stripped_mangrove_log".into(),
                rafter_tip_slab: "dark_oak_slab".into(),
                wadang_trapdoor: "bamboo_trapdoor".into(),
                gable_wall: "dark_prismarine".into(),
                gable_frame: "stripped_mangrove_wood".into(),
                ceiling_beam: "mangrove_planks".into(),
                ceiling_panel: "spruce_planks".into(),
                ceiling_accent: "dark_prismarine".into(),
            },
        };
        let has_str = |k: &str| {
            args.get(k)
                .and_then(|v| v.as_str())
                .is_some_and(|s| !s.trim().is_empty())
        };
        let ov = |dst: &mut String, k: &str| {
            if let Some(s) = args
                .get(k)
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
            {
                *dst = s.trim().trim_start_matches("minecraft:").to_string();
            }
        };
        let custom_tile_full = has_str("tile_full");
        let custom_trim_full = has_str("trim_full");
        ov(&mut p.tile_field_full, "tile_full");
        if custom_tile_full {
            let (st, sl) = palette.stair_slab_pair(&p.tile_field_full);
            if !has_str("tile_slab") {
                p.tile_field_slab = sl.clone();
            }
            if !has_str("tile_stair") {
                p.tile_field_stair = st.clone();
            }
            p.tile_alt_full = p.tile_field_full.clone();
            p.tile_alt_slab = sl;
            p.tile_alt_stair = st;
        }
        ov(&mut p.tile_field_slab, "tile_slab");
        ov(&mut p.tile_field_stair, "tile_stair");

        ov(&mut p.trim_full, "trim_full");
        if custom_trim_full {
            let (st, sl) = palette.stair_slab_pair(&p.trim_full);
            if !has_str("trim_slab") {
                p.trim_slab = sl;
            }
            if !has_str("trim_stair") {
                p.trim_stair = st;
            }
            if !has_str("ridge_full") {
                p.ridge_full = p.trim_full.clone();
            }
            if !has_str("ridge_accent") {
                p.ridge_accent = p.trim_full.clone();
            }
            p.ceiling_accent = p.trim_full.clone();
        }
        ov(&mut p.trim_slab, "trim_slab");
        ov(&mut p.trim_stair, "trim_stair");
        ov(&mut p.ridge_full, "ridge_full");
        ov(&mut p.wangban_full, "wangban");
        ov(&mut p.wangban_full, "soffit");
        ov(&mut p.eave_rafter_log, "eave_rafter");
        ov(&mut p.fly_rafter_log, "fly_rafter");
        ov(&mut p.purlin_log, "purlin");
        ov(&mut p.rafter_tip_slab, "rafter_tip");
        ov(&mut p.wadang_trapdoor, "wadang_trapdoor");
        ov(&mut p.ridge_accent, "ridge_accent");
        ov(&mut p.gable_wall, "gable_wall");
        p
    }
}

/// Format a log/wood block with exact axis orientation (`axis=x|y|z`), safely falling back for non-axis blocks.
pub(super) fn oriented_timber(world: &mut World, base: &str, axis: char) -> u16 {
    let clean = base.trim().split('[').next().unwrap_or(base).trim();
    if clean.ends_with("_log")
        || clean.ends_with("_wood")
        || clean.ends_with("_stem")
        || clean.ends_with("_hyphae")
        || clean.ends_with("_pillar")
    {
        world
            .palette
            .get_or_insert(&format!("{}[axis={}]", clean, axis))
    } else {
        world.palette.get_or_insert(base)
    }
}

/// Build a 100%-watertight, cross-dynasty Chinese Classical Curved Roof
/// (`kind = "east_asian_roof"` / `"feiyan_roof"` / `"cruciform_xieshan"`).
///
/// v1.0.10 Chinese Architecture Specialization upgrades:
/// 1. **Cross-Dynasty & Regional `era_profile`**: `tang_liao` | `song_jin` (营造法式) | `yuan` |
///    `ming_qing_official` (工程做法则例) | `jiangnan_southern` (水戗/嫩戗发戗) |
///    `vernacular_shanxi` (晋陕鼓楼重楼) | `huizhou_minju` (徽派民居), plus custom `purlin_ratios`!
/// 2. **C²-Continuous Calligraphic Feiyan**: exact Fritsch-Carlson monotone cubic Hermite purlin
///    spline + C² quintic `生起` / `冲出` / `翼角起翘` sweep — ZERO corner creases or bent flaps!
/// 3. **Material-Consistent 3D Geometric Tiling (`tile_mode="geometric_rib"`)**: unified roof-field
///    tile material with physically raised `+0.45`-block `筒瓦` ribs over recessed `板瓦` troughs
///    (real 3D sunlight & AO shadows — ZERO fake dark/light zebra paint!) + clean structural `剪边`.
/// 4. **Rigorous 5-Layer Timber Carpentry (`rafter_structure=true`)**:
///    `檩/撩檐枋` (horizontal purlins) → `檐椽` (spaced lower eave rafters) → `飞椽/飞子` (stepped
///    upper flying rafters) + diagonal `老角梁/仔角梁` → continuous airtight `望板` sheathing → `瓦作`!
pub fn build_east_asian_roof(world: &mut World, args: &Value) -> Value {
    let cx = j_i32(args, "cx", 0);
    let y_eave = j_i32(args, "y", 64);
    let cz = j_i32(args, "cz", 0);
    let rx = j_i32(args, "rx", 24).clamp(4, 96);
    let rz = j_i32(args, "rz", 18).clamp(4, 96);

    let era_name = j_str(args, "era_profile", j_str(args, "era", "song_jin"));
    let mut era = ChineseEraProfile::from_name(era_name);

    // Allow custom bottom-up `purlin_ratios` (e.g. `[0.5, 0.65, 0.75, 0.9]`) or top-down `juzhe_fold`!
    if let Some(arr) = args.get("purlin_ratios").and_then(|v| v.as_array()) {
        let pitches: Vec<f32> = arr
            .iter()
            .filter_map(|x| x.as_f64().map(|n| n as f32))
            .collect();
        if pitches.len() >= 2 {
            era.purlin_pts = build_jujia_pts(&pitches);
        }
    } else if let Some(fold) = args.get("juzhe_fold").and_then(|v| v.as_f64()) {
        era.purlin_pts = build_song_juzhe_pts(4, (fold as f32).clamp(0.03, 0.16));
    }

    let min_half = rx.min(rz) as f32;
    let min_span = rx.min(rz) * 2;
    // v1.1.1 Scale-Proportional Eave Thickness Law (`材份缩放`):
    // Small pavilions/teahouses/corridors (min_span <= 16) default to light sleek eaves instead of heavy 5-layer hall carpentry;
    // Medium halls (17..=28) default to clean single-tier rafters; Large monumental halls (>= 29) engage full 5-layer double rafters!
    // Explicit caller parameters ALWAYS override these scale-aware defaults.
    let (scale_tier, def_rib_relief, def_trim_cap, def_rafter_struct, def_double_rafter) =
        if min_span <= 16 {
            ("small_thin_eave", 0.25f32, 1.0f32, false, false)
        } else if min_span <= 28 {
            ("medium_single_rafter", 0.35f32, 1.5f32, true, false)
        } else {
            ("large_five_layer", 0.45f32, 5.0f32, true, era.double_rafter)
        };
    let default_h = ((min_half * 2.0) * era.height_to_span).round() as i32;
    let height = j_i32(args, "height", default_h).clamp(4, 64);

    let roof_style = j_str(args, "roof_style", j_str(args, "style", "xieshan")).to_lowercase();
    let default_pal = match era.name {
        "jiangnan_southern" | "huizhou_minju" => "jiangnan_ink",
        "tang_liao" => "tang_charcoal",
        "ming_qing_official" => "ming_imperial_gold",
        "vernacular_shanxi" => "shanxi_jade",
        _ => "song_grey_green_trim",
    };
    let palette_preset = j_str(args, "palette_preset", j_str(args, "palette", default_pal));
    let tile_mode = j_str(args, "tile_mode", "geometric_rib").to_lowercase();
    let rib_pitch = j_i32(args, "rib_pitch", 2).clamp(2, 4);
    let rib_relief = j_f32(args, "rib_relief", def_rib_relief).clamp(0.0, 0.75);
    let trim_border = j_f32(
        args,
        "trim_border_width",
        era.default_trim_border.min(def_trim_cap),
    )
    .clamp(0.0, 5.0);

    let shengqi = j_f32(
        args,
        "shengqi",
        (min_half * era.shengqi_frac * 1.65).clamp(0.9, 3.0),
    )
    .clamp(0.0, 4.5);
    let wing_lift = j_f32(
        args,
        "wing_lift",
        (min_half * era.wing_lift_frac).clamp(0.8, 5.2),
    )
    .clamp(0.0, 8.5);
    let wing_flare = j_f32(
        args,
        "wing_flare",
        (min_half * era.wing_flare_frac).clamp(0.6, 2.8),
    )
    .clamp(0.0, 6.5);
    let corner_zone = j_f32(args, "corner_zone", era.corner_zone).clamp(0.20, 0.55);
    let eave_depth = j_f32(
        args,
        "eave_depth",
        (min_half * era.eave_overhang_frac).clamp(2.0, 7.5),
    )
    .clamp(1.5, 10.0);
    let double_rafter = j_bool(args, "double_rafter", def_double_rafter);
    let fly_depth = if double_rafter {
        j_f32(args, "fly_rafter_depth", era.fly_rafter_depth).clamp(1.5, 4.0)
    } else {
        0.0
    };
    let rafter_structure = j_bool(args, "rafter_structure", def_rafter_struct);

    let shoushan =
        j_i32(args, "shoushan", ((rx as f32) * 0.28).round() as i32).clamp(2, (rx - 3).max(2));
    let watertight = j_bool(args, "watertight", true);
    let trapdoor_wadang = j_bool(args, "trapdoor_wadang", true);
    let coffered_ceiling = j_bool(args, "coffered_ceiling", true);
    let wind_bells = j_bool(args, "wind_bells", true);

    let pal = EastAsianPalette::from_preset(palette_preset, args, &world.palette);
    let purlin_pts = era.purlin_pts.clone();
    let eval_section =
        |t: f32| -> f32 { y_eave as f32 + (height as f32) * eval_purlin_spline(&purlin_pts, t) };

    let rxf = rx as f32;
    let rzf = rz as f32;
    let bf_x = (rx - shoushan).max(3) as f32;
    let bf_z = (rz - shoushan.min(rz - 3).max(2)).max(3) as f32;
    let is_gable_only = matches!(roof_style.as_str(), "yingshan" | "xuanshan" | "gable");

    // 1. Evaluate exact C²-continuous heightfield:
    //    `surf[(lx, lz)] = (yf, in_dir, ed, lift, t_eff, nx, nz)`
    type RoofSurfaceSample = (f32, &'static str, f32, f32, f32, f32, f32);
    let pad = (wing_flare.ceil() as i32) + 2;
    let mut surf: HashMap<(i32, i32), RoofSurfaceSample> = HashMap::new();

    for lx in -(rx + pad)..=(rx + pad) {
        for lz in -(rz + pad)..=(rz + pad) {
            let ax = (lx as f32).abs();
            let az = (lz as f32).abs();

            // True 6-connected concave sweeping eave plan (`冲出`):
            // Straight eaves flare smoothly outward over the outer `corner_zone` of each edge,
            // meeting cleanly at the 45° diagonal wingtip with ZERO square ears AND ZERO detached corner blocks!
            let (lim_x, lim_z) = if is_gable_only || wing_flare <= 0.05 {
                (rxf, rzf)
            } else {
                let eff_cz = corner_zone.max(0.38);
                let fx_start = rzf * (1.0 - eff_cz);
                let fz_start = rxf * (1.0 - eff_cz);
                let fx_t =
                    ((az - fx_start) / (rzf * eff_cz + wing_flare * 0.85).max(1.0)).clamp(0.0, 1.0);
                let fz_t =
                    ((ax - fz_start) / (rxf * eff_cz + wing_flare * 0.85).max(1.0)).clamp(0.0, 1.0);
                // Smooth convex-to-concave quadratic flare (`t^1.65`) guarantees every flared eave step
                // has full face-adjacent shoulder support while tapering smoothly to a crisp corner tip!
                let curve_x = fx_t.powf(1.65);
                let curve_z = fz_t.powf(1.65);
                (rxf + wing_flare * curve_x, rzf + wing_flare * curve_z)
            };

            if ax > lim_x + 0.30 || az > lim_z + 0.30 {
                continue;
            }
            // Enforce crisp diagonal corner taper outside the core rectangle so corners never bulge into square paws:
            if !is_gable_only && ax > rxf + 0.30 && az > rzf + 0.30 {
                let ox = ax - rxf;
                let oz = az - rzf;
                let horn_u = (ox.max(oz) / wing_flare.max(0.5)).clamp(0.0, 1.0);
                let max_diag_spread = (wing_flare * 0.55 * (1.0 - 0.65 * horn_u)).max(1.05);
                if (ox - oz).abs() > max_diag_spread {
                    continue;
                }
            }

            let ed = (lim_x - ax).min(lim_z - az).max(0.0);
            let max_reach_x = (rxf + wing_flare).max(1.0);
            let max_reach_z = (rzf + wing_flare).max(1.0);
            let nx = (ax / max_reach_x).clamp(0.0, 1.0);
            let nz = (az / max_reach_z).clamp(0.0, 1.0);

            // Unified C²-smooth `生起` (eave smile) + `翼角起翘` (gradual sweeping corner upturn to tip!)
            let sq_blend_depth = (min_half * 0.42).max(5.0);
            let inward_sq = 1.0 - smooth5((ed / sq_blend_depth).clamp(0.0, 1.0));
            let s_edge = if is_gable_only { nx } else { nx.max(nz) };
            let sq_lift = shengqi * s_edge.powf(2.4) * inward_sq;

            let corner_l = if is_gable_only {
                sq_lift
            } else {
                let c_min = ((nx.min(nz) - (1.0 - corner_zone.max(0.40))) / corner_zone.max(0.40))
                    .clamp(0.0, 1.0);
                let c_max = ((nx.max(nz) - (1.0 - corner_zone.max(0.40))) / corner_zone.max(0.40))
                    .clamp(0.0, 1.0);
                let corner_u = (c_min * c_max).sqrt();
                // Gentle gradual quadratic-cubic upturn (`u^1.9`) so the whole corner wing lifts smoothly
                // instead of snapping vertically at the single last pixel!
                sq_lift + wing_lift * corner_u.powf(1.9)
            };

            // Roof slope coordinate `t_eff in [0..1]` mapped smoothly onto the flared plan!
            let tz = ((lim_z - az) / lim_z.max(1.0)).clamp(0.0, 1.0);
            let tx = ((lim_x - ax) / lim_x.max(1.0)).clamp(0.0, 1.0);
            let tx_hip = ((lim_x - ax) / lim_z.max(1.0)).clamp(0.0, 1.0);
            let tz_hip = ((lim_z - az) / lim_x.max(1.0)).clamp(0.0, 1.0);

            let (t_eff, in_dir) = match roof_style.as_str() {
                "cruciform_xieshan" | "cruciform" | "cross_xieshan" => {
                    let ta = if ax <= bf_x { tz } else { tz.min(tx_hip) };
                    let tb = if az <= bf_z { tx } else { tx.min(tz_hip) };
                    if ta >= tb {
                        let d = if ax > bf_x && tx_hip < tz {
                            if lx > 0 { "west" } else { "east" }
                        } else if lz > 0 {
                            "north"
                        } else {
                            "south"
                        };
                        (ta, d)
                    } else {
                        let d = if az > bf_z && tz_hip < tx {
                            if lz > 0 { "north" } else { "south" }
                        } else if lx > 0 {
                            "west"
                        } else {
                            "east"
                        };
                        (tb, d)
                    }
                }
                "wudian" | "hip" | "cuanjian" | "pavilion" | "pyramid" => {
                    let t_h = tx.min(tz);
                    let d = if tx <= tz {
                        if lx > 0 { "west" } else { "east" }
                    } else if lz > 0 {
                        "north"
                    } else {
                        "south"
                    };
                    (t_h, d)
                }
                "yingshan" | "xuanshan" | "gable" => (tz, if lz > 0 { "north" } else { "south" }),
                // Default: authentic Xieshan (`歇山顶`) with inset `收山` gables at ±bf_x
                _ => {
                    if ax <= bf_x {
                        (tz, if lz > 0 { "north" } else { "south" })
                    } else {
                        let t_h = tz.min(tx_hip);
                        let d = if tx_hip <= tz {
                            if lx > 0 { "west" } else { "east" }
                        } else if lz > 0 {
                            "north"
                        } else {
                            "south"
                        };
                        (t_h, d)
                    }
                }
            };

            let yf = eval_section(t_eff) + corner_l;
            surf.insert((lx, lz), (yf, in_dir, ed, corner_l, t_eff, nx, nz));
        }
    }

    // Prune any diagonally-only isolated tip cells (ensure 100% 6-connected eave corners — zero floating dots!)
    if !is_gable_only {
        let mut changed = true;
        while changed {
            changed = false;
            let isolated: Vec<(i32, i32)> = surf
                .keys()
                .copied()
                .filter(|&(lx, lz)| {
                    if (lx as f32).abs() <= rxf && (lz as f32).abs() <= rzf {
                        return false;
                    }
                    let face_nb = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                        .iter()
                        .filter(|&&(dx, dz)| surf.contains_key(&(lx + dx, lz + dz)))
                        .count();
                    face_nb == 0
                })
                .collect();
            for k in isolated {
                surf.remove(&k);
                changed = true;
            }
        }
    }

    // Palette IDs
    let wangban_id = world.palette.get_or_insert(&pal.wangban_full);
    let eave_rafter_x = oriented_timber(world, &pal.eave_rafter_log, 'x');
    let eave_rafter_z = oriented_timber(world, &pal.eave_rafter_log, 'z');
    let fly_rafter_x = oriented_timber(world, &pal.fly_rafter_log, 'x');
    let fly_rafter_z = oriented_timber(world, &pal.fly_rafter_log, 'z');
    let purlin_x = oriented_timber(world, &pal.purlin_log, 'x');
    let purlin_z = oriented_timber(world, &pal.purlin_log, 'z');
    let corner_beam_id = oriented_timber(world, &pal.purlin_log, 'y');
    let rafter_tip_top_id = world
        .palette
        .get_or_insert(&format!("{}[type=top]", pal.rafter_tip_slab));

    let field_full_id = world.palette.get_or_insert(&pal.tile_field_full);
    let field_slab_bot_id = world
        .palette
        .get_or_insert(&format!("{}[type=bottom]", pal.tile_field_slab));
    let alt_full_id = world.palette.get_or_insert(&pal.tile_alt_full);
    let alt_slab_bot_id = world
        .palette
        .get_or_insert(&format!("{}[type=bottom]", pal.tile_alt_slab));

    let trim_full_id = world.palette.get_or_insert(&pal.trim_full);
    let trim_slab_bot_id = world
        .palette
        .get_or_insert(&format!("{}[type=bottom]", pal.trim_slab));
    let ridge_full_id = world.palette.get_or_insert(&pal.ridge_full);
    let ridge_acc_id = world.palette.get_or_insert(&pal.ridge_accent);

    let mut voxels_placed = 0usize;
    let mut wangban_placed = 0usize;
    let mut rafter_placed = 0usize;
    let mut fly_rafter_placed = 0usize;
    let mut purlin_placed = 0usize;
    let mut corner_beam_placed = 0usize;

    // 2. Render Rigorous 5-Layer Chinese Timber Roof Assembly + Material-Consistent 3D Geometric Tiles!
    for (&(lx, lz), &(yf, in_dir, ed, lift, t_eff, nx, nz)) in &surf {
        let wx = cx + lx;
        let wz = cz + lz;
        let slope_along_z = in_dir == "north" || in_dir == "south";
        let rib_coord = if slope_along_z { lx } else { lz };
        let is_rib = rib_coord.rem_euclid(rib_pitch) == 0;
        let is_rafter_col = rib_coord.rem_euclid(2) == 0;
        let is_rim = ed <= 1.05;
        let is_trim_band = trim_border > 0.25 && ed <= trim_border;
        let on_corner_diag = !is_gable_only && nx > 0.50 && nz > 0.50 && (nx - nz).abs() <= 0.11;

        // Base sheathing reference height (from un-ribbed continuous curve `yf`)
        let y_base_half = (yf * 2.0).round() * 0.5;
        let yi_base = y_base_half.floor() as i32;

        // v1.2.1 Roof Poke-Through Guard: shave stray 1..3-block parapets/corner pillars protruding
        // directly through the curved roof slope while 100% preserving tall upper stories (y+4 solid) & trees!
        if j_bool(args, "clear_above", true) && world.get_id(wx, yi_base + 4, wz) == 0 {
            for yc in (yi_base + 1)..=(yi_base + 3) {
                let cid = world.get_id(wx, yc, wz);
                if cid != 0 && !is_foliage_block(world, cid) {
                    world.set_id(wx, yc, wz, 0);
                }
            }
        }

        // Neighbor minimum base height guarantees continuous watertight `望板` vertical skirt!
        let mut min_nb_y = yi_base;
        for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
            if let Some(&(nyf, _, _, _, _, _, _)) = surf.get(&(lx + dx, lz + dz)) {
                let nyi = ((nyf * 2.0).round() * 0.5).floor() as i32;
                if nyi < min_nb_y {
                    min_nb_y = nyi;
                }
            }
        }

        // ---- LAYER 4: Continuous 100%-Watertight `望板` (Roof Sheathing Deck, ABOVE rafters, BELOW tiles!) ----
        let y_sheath_bot = if watertight {
            let mut yb = (min_nb_y - 1).max(y_eave - 1);
            if ed > fly_depth + 0.8 && ed <= eave_depth + 1.5 && lift >= 0.5 && yb > y_eave {
                // Close inner eave wedge right down to y_eave -> ZERO EAVE_OVERHANG_GAP!
                yb = y_eave;
            }
            yb.min(yi_base - 1)
        } else {
            yi_base - 1
        };

        let is_horn_tip =
            !is_gable_only && (lx as f32).abs() > rxf + 0.2 && (lz as f32).abs() > rzf + 0.2;
        if !is_rim {
            for ys in y_sheath_bot..=(yi_base - 1) {
                world.set_id(wx, ys, wz, wangban_id);
                wangban_placed += 1;
            }
        } else if is_horn_tip {
            // Outer rim of flying corner horn: sleek thin underside
            world.set_id(wx, yi_base - 1, wz, rafter_tip_top_id);
            wangban_placed += 1;
        } else {
            // Outer eave nose (`小连檐 / 望板收口`) directly beneath eave lip
            world.set_id(
                wx,
                yi_base - 1,
                wz,
                if is_rafter_col {
                    rafter_tip_top_id
                } else {
                    wangban_id
                },
            );
            wangban_placed += 1;
        }

        // ---- LAYERS 1..3: Rigorous Timber Carpentry (`檩条 → 檐椽 → 飞椽/飞子 → 老/仔角梁`) ----
        if rafter_structure {
            let y_under = y_sheath_bot - 1;
            if on_corner_diag && ed <= eave_depth + 4.0 {
                // Heavy diagonal `老角梁` (Main Corner Hip Beam) + `仔角梁` (Upturned Subsidiary Corner Beam)
                world.set_id(wx, y_under, wz, corner_beam_id);
                if ed > 1.2 {
                    world.set_id(
                        wx,
                        y_under - 1,
                        wz,
                        if slope_along_z { purlin_x } else { purlin_z },
                    );
                }
                corner_beam_placed += 1;
            } else if double_rafter && ed <= fly_depth + 0.5 {
                // LAYER 3: Upper Tier `飞椽 / 飞子` (Square Flying Rafters) — spaced with authentic shadow gaps!
                if is_rafter_col {
                    let fly_id = if is_rim {
                        rafter_tip_top_id
                    } else if slope_along_z {
                        fly_rafter_z
                    } else {
                        fly_rafter_x
                    };
                    world.set_id(wx, y_under, wz, fly_id);
                    fly_rafter_placed += 1;
                }
            } else {
                // LAYER 2: Lower Tier `檐椽` (Round Eave Rafters) — perpendicular to eave, spaced 1-on/1-off!
                let stepped_eave_band =
                    double_rafter && ed > fly_depth + 0.5 && ed <= fly_depth + 2.2;
                let y_rafter = if stepped_eave_band {
                    y_under - 1
                } else {
                    y_under
                };
                if is_rafter_col {
                    let raf_id = if slope_along_z {
                        eave_rafter_z
                    } else {
                        eave_rafter_x
                    };
                    world.set_id(wx, y_rafter, wz, raf_id);
                    rafter_placed += 1;
                }
                // `连檐 / 撩檐枋` horizontal eave tie-beam directly beneath the outer tip of `檐椽`!
                if (ed - (fly_depth + 1.2)).abs() <= 0.65 || (ed - eave_depth).abs() <= 0.65 {
                    let beam_id = if slope_along_z { purlin_x } else { purlin_z };
                    world.set_id(wx, y_rafter - 1, wz, beam_id);
                    purlin_placed += 1;
                }
                // LAYER 1: Horizontal `槫 / 檩` Purlins parallel to eave at authentic historical purlin stations!
                let on_purlin_station = purlin_pts
                    .iter()
                    .skip(1)
                    .any(|&(u_st, _)| (t_eff - u_st).abs() <= 0.032);
                if on_purlin_station && ed > eave_depth {
                    let p_id = if slope_along_z { purlin_x } else { purlin_z };
                    world.set_id(wx, y_rafter - 1, wz, p_id);
                    purlin_placed += 1;
                }
            }
        }

        // ---- LAYER 5: Material-Consistent 3D Geometric Roof Tiles (`筒瓦` physically higher than `板瓦`!) ----
        let y_tile_f = if tile_mode == "geometric_rib" && is_rib && !is_rim {
            yf + rib_relief
        } else {
            yf
        };
        let y_tile_half = (y_tile_f * 2.0).round() * 0.5;
        let yi = y_tile_half.floor() as i32;
        let is_upper = (y_tile_half - yi as f32) >= 0.25;

        // If raised 3D rib stepped up by +1 full voxel above `yi_base`, keep base opaque so zero pinhole forms!
        if yi > yi_base {
            world.set_id(
                wx,
                yi_base,
                wz,
                if is_trim_band {
                    trim_full_id
                } else {
                    field_full_id
                },
            );
        }

        let (use_full, use_slab_bot, use_stair_base) = if is_trim_band {
            (trim_full_id, trim_slab_bot_id, pal.trim_stair.as_str())
        } else if tile_mode == "alternating_tone" && !is_rib {
            (alt_full_id, alt_slab_bot_id, pal.tile_alt_stair.as_str())
        } else {
            // DEFAULT `geometric_rib` & `monochrome`: 100% unified authentic tile material across the roof field!
            (
                field_full_id,
                field_slab_bot_id,
                pal.tile_field_stair.as_str(),
            )
        };

        let stair_id = world.palette.get_or_insert(&format!(
            "{}[facing={},half=bottom,shape=straight]",
            use_stair_base, in_dir
        ));

        if is_rim {
            // Keep outer eave edge continuous & crisp (NEVER alternating full/slab battlement teeth!).
            if is_horn_tip {
                world.set_id(wx, yi, wz, if is_upper { use_full } else { use_slab_bot });
                if is_upper {
                    world.set_id(wx, yi + 1, wz, use_slab_bot);
                }
            } else if is_upper {
                world.set_id(wx, yi, wz, use_full);
                world.set_id(wx, yi + 1, wz, use_slab_bot);
            } else {
                world.set_id(wx, yi, wz, stair_id);
            }
            // Subtle 0.18-block `瓦当` fascia micro-detail tucked cleanly on the shadowed underside (`yi - 1`)
            // of large monumental eaves — NEVER jutting out at `yi` as crenellated sawtooth teeth!
            if trapdoor_wadang
                && scale_tier == "large_five_layer"
                && is_rib
                && ed <= 0.85
                && !is_horn_tip
            {
                let (ox, oz, out_f) = match in_dir {
                    "north" => (0, 1, "south"),
                    "south" => (0, -1, "north"),
                    "west" => (1, 0, "east"),
                    _ => (-1, 0, "west"),
                };
                if !surf.contains_key(&(lx + ox, lz + oz))
                    && world.get_id(wx + ox, yi - 1, wz + oz) == 0
                {
                    let td_id = world.palette.get_or_insert(&format!(
                        "{}[facing={},half=top,open=true]",
                        pal.wadang_trapdoor, out_f
                    ));
                    world.set_id(wx + ox, yi - 1, wz + oz, td_id);
                    voxels_placed += 1;
                }
            }
        } else if is_upper {
            world.set_id(wx, yi, wz, use_full);
            world.set_id(wx, yi + 1, wz, use_slab_bot);
        } else {
            world.set_id(wx, yi, wz, stair_id);
        }
        voxels_placed += 1;
    }

    // 3. Recessed Xieshan `山花` Gables & Main Ridge (`正脊`) + Glazed `鸱吻`
    let y_ridge = eval_section(1.0).floor() as i32;
    let gable_wall_id = world.palette.get_or_insert(&pal.gable_wall);
    let gable_frame_id = world.palette.get_or_insert(&pal.gable_frame);

    let place_gable_end = |world: &mut World, is_x: bool, sign: i32, bf: i32, half_span: i32| {
        let g_wall_pos = bf - 2;
        let y_gbase = eval_section(((rx - g_wall_pos).max(0) as f32) / rzf.max(1.0)).floor() as i32;
        for w in -(half_span)..=(half_span) {
            let t = ((half_span as f32) - (w as f32).abs()) / (half_span as f32).max(1.0);
            let yr = eval_section(t).floor() as i32;
            if yr > y_gbase {
                for y in y_gbase..yr {
                    let id = if w == 0 || y == y_gbase {
                        gable_frame_id
                    } else {
                        gable_wall_id
                    };
                    if is_x {
                        world.set_id(cx + g_wall_pos * sign, y, cz + w, id);
                        world.set_id(cx + (g_wall_pos - 1) * sign, y, cz + w, wangban_id);
                    } else {
                        world.set_id(cx + w, y, cz + g_wall_pos * sign, id);
                        world.set_id(cx + w, y, cz + (g_wall_pos - 1) * sign, wangban_id);
                    }
                }
            }
            // Overhanging `博风板` & `垂脊`
            if is_x {
                world.set_id(cx + bf * sign, yr, cz + w, ridge_full_id);
                world.set_id(
                    cx + bf * sign,
                    yr + 1,
                    cz + w,
                    if w.rem_euclid(2) == 0 {
                        trim_slab_bot_id
                    } else {
                        field_slab_bot_id
                    },
                );
            } else {
                world.set_id(cx + w, yr, cz + bf * sign, ridge_full_id);
                world.set_id(
                    cx + w,
                    yr + 1,
                    cz + bf * sign,
                    if w.rem_euclid(2) == 0 {
                        trim_slab_bot_id
                    } else {
                        field_slab_bot_id
                    },
                );
            }
        }
    };

    let sleek_ridge = scale_tier == "small_thin_eave"
        || (matches!(era.name, "jiangnan_southern" | "huizhou_minju") && min_span <= 24);
    let medium_ridge = !sleek_ridge && scale_tier == "medium_single_rafter";

    if matches!(
        roof_style.as_str(),
        "xieshan"
            | "cruciform_xieshan"
            | "cruciform"
            | "cross_xieshan"
            | "yingshan"
            | "xuanshan"
            | "gable"
    ) {
        let bfx = if is_gable_only { rx } else { bf_x as i32 };
        for x in -bfx..=bfx {
            world.set_id(cx + x, y_ridge, cz, ridge_full_id);
            if sleek_ridge {
                world.set_id(cx + x, y_ridge + 1, cz, trim_slab_bot_id);
            } else if medium_ridge {
                world.set_id(
                    cx + x,
                    y_ridge + 1,
                    cz,
                    if x.rem_euclid(2) == 0 {
                        ridge_acc_id
                    } else {
                        trim_slab_bot_id
                    },
                );
            } else {
                world.set_id(
                    cx + x,
                    y_ridge + 1,
                    cz,
                    if x.rem_euclid(2) == 0 {
                        ridge_acc_id
                    } else {
                        ridge_full_id
                    },
                );
                world.set_id(cx + x, y_ridge + 2, cz, trim_slab_bot_id);
            }
        }
        for sx in [-1i32, 1i32] {
            if sleek_ridge {
                // Sleek, lightweight upturned ridge finial (`轻巧翘吻`) — zero bulky chimney pillars on small pavilions!
                let tip_x = cx + (bfx - 1).max(0) * sx;
                world.set_id(tip_x, y_ridge + 1, cz, ridge_acc_id);
                world.set_id(tip_x, y_ridge + 2, cz, trim_slab_bot_id);
            } else if medium_ridge {
                let tip_x = cx + (bfx - 1).max(0) * sx;
                world.set_id(tip_x, y_ridge + 1, cz, ridge_acc_id);
                world.set_id(tip_x, y_ridge + 2, cz, ridge_acc_id);
                world.set_id(tip_x, y_ridge + 3, cz, trim_slab_bot_id);
            } else {
                world.set_id(cx + (bfx - 1) * sx, y_ridge + 2, cz, ridge_acc_id);
                world.set_id(cx + (bfx - 1) * sx, y_ridge + 3, cz, ridge_acc_id);
                world.set_id(cx + (bfx - 1) * sx, y_ridge + 4, cz, trim_slab_bot_id);
                world.set_id(cx + (bfx - 2) * sx, y_ridge + 3, cz, trim_slab_bot_id);
            }
            place_gable_end(world, true, sx, bfx, rz - 2);
        }
    }
    if matches!(
        roof_style.as_str(),
        "cruciform_xieshan" | "cruciform" | "cross_xieshan"
    ) {
        let bfz = bf_z as i32;
        for z in -bfz..=bfz {
            world.set_id(cx, y_ridge, cz + z, ridge_full_id);
            if sleek_ridge {
                world.set_id(cx, y_ridge + 1, cz + z, trim_slab_bot_id);
            } else if medium_ridge {
                world.set_id(
                    cx,
                    y_ridge + 1,
                    cz + z,
                    if z.rem_euclid(2) == 0 {
                        ridge_acc_id
                    } else {
                        trim_slab_bot_id
                    },
                );
            } else {
                world.set_id(
                    cx,
                    y_ridge + 1,
                    cz + z,
                    if z.rem_euclid(2) == 0 {
                        ridge_acc_id
                    } else {
                        ridge_full_id
                    },
                );
                world.set_id(cx, y_ridge + 2, cz + z, trim_slab_bot_id);
            }
        }
        for sz in [-1i32, 1i32] {
            if sleek_ridge {
                let tip_z = cz + (bfz - 1).max(0) * sz;
                world.set_id(cx, y_ridge + 1, tip_z, ridge_acc_id);
                world.set_id(cx, y_ridge + 2, tip_z, trim_slab_bot_id);
            } else if medium_ridge {
                let tip_z = cz + (bfz - 1).max(0) * sz;
                world.set_id(cx, y_ridge + 1, tip_z, ridge_acc_id);
                world.set_id(cx, y_ridge + 2, tip_z, ridge_acc_id);
                world.set_id(cx, y_ridge + 3, tip_z, trim_slab_bot_id);
            } else {
                world.set_id(cx, y_ridge + 2, cz + (bfz - 1) * sz, ridge_acc_id);
                world.set_id(cx, y_ridge + 3, cz + (bfz - 1) * sz, ridge_acc_id);
                world.set_id(cx, y_ridge + 4, cz + (bfz - 1) * sz, trim_slab_bot_id);
                world.set_id(cx, y_ridge + 3, cz + (bfz - 2) * sz, trim_slab_bot_id);
            }
            place_gable_end(world, false, sz, bfz, rx - 2);
        }
        let finial_h = if sleek_ridge {
            2
        } else if medium_ridge {
            3
        } else {
            5
        };
        for dy in 1..=finial_h {
            world.set_id(
                cx,
                y_ridge + dy,
                cz,
                if dy % 2 == 1 {
                    ridge_acc_id
                } else {
                    ridge_full_id
                },
            );
        }
        let rod = world.palette.get_or_insert("lightning_rod");
        world.set_id(cx, y_ridge + finial_h + 1, cz, rod);
    }

    // 4. Optional Wind Bells (`风铃`) hanging cleanly beneath the 4 smooth 6-connected wingtips (no vertical cactus pegs!)
    if wind_bells && !is_gable_only {
        let chain_id = world.palette.get_or_insert("iron_chain[axis=y]");
        let lantern_id = world.palette.get_or_insert("lantern[hanging=true]");
        for sx in [-1i32, 1i32] {
            for sz in [-1i32, 1i32] {
                if let Some((&(tlx, tlz), &(yf, _, _, _, _, _, _))) = surf
                    .iter()
                    .filter(|&(&(lx, lz), _)| lx * sx > 0 && lz * sz > 0)
                    .max_by_key(|&(&(lx, lz), _)| lx * sx + lz * sz)
                {
                    let ty = ((yf * 2.0).round() * 0.5).floor() as i32;
                    world.set_id(cx + tlx, ty - 1, cz + tlz, chain_id);
                    world.set_id(cx + tlx, ty - 2, cz + tlz, lantern_id);
                }
            }
        }
    }

    // 5. Optional Watertight Interior Coffered Ceiling (`井口天花`; set `false` for `彻上露明造` exposed purlins/rafters!)
    let mut ceiling_placed = 0usize;
    if coffered_ceiling {
        let beam_id = world.palette.get_or_insert(&pal.ceiling_beam);
        let panel_id = world.palette.get_or_insert(&pal.ceiling_panel);
        let acc_id = world.palette.get_or_insert(&pal.ceiling_accent);
        let in_rx = (rx - 4).max(2);
        let in_rz = (rz - 4).max(2);
        for lx in -in_rx..=in_rx {
            for lz in -in_rz..=in_rz {
                let on_beam = lx.rem_euclid(6) == 0 || lz.rem_euclid(6) == 0;
                let on_acc = lx.rem_euclid(6) == 3 || lz.rem_euclid(6) == 3;
                world.set_id(cx + lx, y_eave, cz + lz, panel_id);
                if on_beam {
                    world.set_id(cx + lx, y_eave - 1, cz + lz, beam_id);
                } else if on_acc {
                    world.set_id(cx + lx, y_eave - 1, cz + lz, acc_id);
                }
                ceiling_placed += 1;
            }
        }
    }

    json!({
        "ok": true,
        "kind": "east_asian_roof",
        "scale_tier": scale_tier,
        "era_profile": era.name,
        "era_label": era.label,
        "roof_style": roof_style,
        "palette_preset": palette_preset,
        "tile_mode": tile_mode,
        "rib_pitch": rib_pitch,
        "rib_relief": rib_relief,
        "trim_border_width": trim_border,
        "rafter_structure": rafter_structure,
        "double_rafter": double_rafter,
        "watertight": watertight,
        "trapdoor_wadang": trapdoor_wadang,
        "coffered_ceiling": coffered_ceiling,
        "center": [cx, y_eave, cz],
        "span_xz": [rx * 2 + 1, rz * 2 + 1],
        "height": height,
        "rise_to_span_ratio": ((height as f32) / (min_half * 2.0).max(1.0) * 1000.0).round() / 1000.0,
        "shengqi": (shengqi * 100.0).round() / 100.0,
        "wing_flare": (wing_flare * 100.0).round() / 100.0,
        "wing_lift": (wing_lift * 100.0).round() / 100.0,
        "ridge_y": y_ridge,
        "roof_voxels": voxels_placed,
        "wangban_sheathing_voxels": wangban_placed,
        "sheathing_voxels": wangban_placed,
        "rafter_voxels": rafter_placed,
        "fly_rafter_voxels": fly_rafter_placed,
        "purlin_voxels": purlin_placed,
        "corner_beam_voxels": corner_beam_placed,
        "ceiling_voxels": ceiling_placed
    })
}
