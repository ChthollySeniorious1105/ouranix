use image::codecs::png::PngEncoder;
use image::{ColorType, ImageEncoder};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use zip::ZipArchive;

/// Compact per-mod-block visual & blockstate metadata exposed to Palette, Ouranix Studio UI, and AI MCP search.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModBlockEntry {
    pub id: String, // Full canonical ID, e.g. "decocraft:armchair_black" or "create:brass_casing"
    pub namespace: String, // e.g. "decocraft"
    pub local_name: String, // e.g. "armchair_black"
    pub display_name_en: String, // From en_us.json or prettified local_name
    pub display_name_zh: String, // From zh_cn.json (empty if mod lacks Chinese lang)
    pub mod_id: String, // Source mod ID
    pub top_tile: u16,
    pub side_tile: u16,
    pub bottom_tile: u16,
    pub rgb: [u8; 3],
    pub transparent: bool,
    pub emissive: bool,
    pub shape_hint: String, // "full_cube" | "stairs" | "slab" | "wall" | "fence" | "door" | "trapdoor" | "lantern" | "cross_plant" | ...
    pub categories: Vec<String>, // Parsed from data/*/tags/block/*.json or mod tab metadata (e.g. "medieval", "lighting")
    pub properties: BTreeMap<String, Vec<String>>, // Exact valid blockstate property keys & allowed values from blockstates/*.json!
    #[serde(default)]
    pub has_cutout: bool,
    #[serde(default)]
    pub has_custom_model: bool,
    #[serde(default)]
    pub model_boxes: usize,
    #[serde(skip)]
    pub model_def: Option<Arc<crate::mod_models::ModBlockModelDef>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadedModInfo {
    pub mod_id: String,
    pub name: String,
    pub version: String,
    pub loader: String, // "fabric" | "quilt" | "neoforge" | "forge" | "resource"
    #[serde(default)]
    pub loaders: Vec<String>, // All loaders declared by this jar (e.g. ["neoforge","forge"] or ["fabric"])
    #[serde(default)]
    pub mc_version_range: String, // Raw declared MC version constraint (e.g. "[1.21.1,1.22)" or "1.21.11")
    #[serde(default)]
    pub compatible_mc_versions: Vec<String>, // Subset of ["1.20.1", "1.21.1", "1.21.11"]
    pub filename: String, // Stored .jar filename under <root>/mods/
    pub namespaces: Vec<String>,
    pub block_count: usize,
    pub texture_count: usize,
    pub loaded_at: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ModImportReport {
    pub mod_info: LoadedModInfo,
    pub blocks_added: usize,
    pub textures_added: usize,
    pub custom_3d_models: usize,
    pub total_mods: usize,
    pub total_mod_blocks: usize,
    pub atlas_grid_cols: u32,
    pub atlas_px: u32,
    pub atlas_version: u64,
    pub elapsed_ms: u64,
    pub sample_blocks: Vec<Value>,
}

/// Registered custom AI-painted or imported decorative player head bound to dynamic atlas tiles!
#[derive(Debug, Clone)]
pub struct RegisteredCustomHead {
    pub def: crate::custom_heads::CustomHeadDef,
    pub face_tiles: [u16; 6],
    pub hat_tiles: Option<[u16; 6]>,
    pub hat_masks: Option<[u64; 6]>,
}

const MOD_CACHE_SCHEMA_VERSION: u32 = 3;
const MOD_CACHE_INDEX_FILE: &str = ".ouranix_mod_cache_v3.json";
const MOD_CACHE_TILES_FILE: &str = ".ouranix_mod_tiles_v3.bin";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ModJarFingerprint {
    filename: String,
    size: u64,
    mtime: u64,
    sha256: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct ModDiagSummary {
    missing_textures: Vec<String>,
    missing_texture_count: usize,
    unsupported_model_syntax: Vec<String>,
    unsupported_model_count: usize,
    fallback_blocks: Vec<String>,
    fallback_block_count: usize,
}

impl ModDiagSummary {
    fn push_missing_tex(&mut self, item: String) {
        self.missing_texture_count += 1;
        if self.missing_textures.len() < crate::base_atlas::MAX_DIAGNOSTIC_SAMPLES
            && !self.missing_textures.contains(&item)
        {
            self.missing_textures.push(item);
        }
    }

    fn push_unsupported_model(&mut self, item: String) {
        self.unsupported_model_count += 1;
        if self.unsupported_model_syntax.len() < crate::base_atlas::MAX_DIAGNOSTIC_SAMPLES
            && !self.unsupported_model_syntax.contains(&item)
        {
            self.unsupported_model_syntax.push(item);
        }
    }

    fn push_fallback_block(&mut self, item: String) {
        self.fallback_block_count += 1;
        if self.fallback_blocks.len() < crate::base_atlas::MAX_DIAGNOSTIC_SAMPLES
            && !self.fallback_blocks.contains(&item)
        {
            self.fallback_blocks.push(item);
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ModDiskCacheIndex {
    version: u32,
    base_tile_count: usize,
    jar_fingerprints: Vec<ModJarFingerprint>,
    mod_tile_count: usize,
    tex_key_to_tile: HashMap<String, u16>,
    animated_mod_tiles: Vec<(u16, crate::anim_tex::RawAnimStrip)>,
    mods: Vec<LoadedModInfo>,
    blocks: BTreeMap<String, ModBlockEntry>,
    compiled_models: Vec<(String, crate::mod_models::ModBlockModelDef)>,
    mod_diagnostics: ModDiagSummary,
}

/// Shared runtime registry holding the vanilla base atlas + all dynamically imported Minecraft mod JARs
/// and persistent AI-painted custom player heads (`<root>/library/custom_heads/`)!
///
/// Invariant: Vanilla tiles ALWAYS keep their exact original indices `0..base_tiles.len()`.
/// When `grid_cols` grows (32 -> 64 -> 128 -> 256), every tile index stays valid in OCH2/OLOD & GPU shaders!
pub struct ModRegistry {
    pub assets_dir: PathBuf,
    pub mods_dir: PathBuf,
    pub resourcepacks_dir: PathBuf,
    pub library_dir: PathBuf,
    pub client_jars_dir: PathBuf,
    pub tile_px: u32,
    base_tiles: Vec<[u8; 1024]>,
    vanilla_block_tiles: HashMap<String, (u16, u16, u16, [u8; 3])>,
    pub(crate) base_meta_json: Value,
    // Dynamic live state (vanilla base + optional HD Resource Pack overlay + imported mod tiles + custom heads)
    pub(crate) tiles: Vec<[u8; 1024]>,
    tex_key_to_tile: HashMap<String, u16>,
    animated_mod_tiles: HashMap<u16, crate::anim_tex::RawAnimStrip>,
    pub active_resource_pack: Option<crate::resource_pack::ResourcePackOverlay>,
    pub grid_cols: u32,
    pub atlas_px: u32,
    pub atlas_rgba: Arc<Vec<u8>>,
    pub atlas_png_bytes: Vec<u8>,
    pub atlas_meta_bytes: Vec<u8>,
    pub atlas_version: u64,
    pub atlas_source: String,
    pub atlas_is_fallback: bool,
    pub atlas_loading: Arc<std::sync::atomic::AtomicBool>,
    pub allow_auto_mc_jar: bool,
    pub base_diagnostics: crate::base_atlas::AtlasDiagnostics,
    pub mod_cache_hit: bool,
    mod_diagnostics: ModDiagSummary,
    pub mods: Vec<LoadedModInfo>,
    pub blocks: BTreeMap<String, ModBlockEntry>,
    pub custom_heads: BTreeMap<String, RegisteredCustomHead>,
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn prettify_id(local: &str) -> String {
    local
        .split('_')
        .filter(|s| !s.is_empty())
        .map(|w| {
            let mut ch = w.chars();
            match ch.next() {
                Some(first) => first.to_uppercase().collect::<String>() + ch.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn sanitize_jar_filename(raw: &str) -> String {
    let base = Path::new(raw)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("mod.jar");
    let clean: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if clean.to_lowercase().ends_with(".jar") || clean.to_lowercase().ends_with(".zip") {
        clean
    } else {
        format!("{}.jar", clean)
    }
}

/// Decode arbitrary mod PNG texture bytes into a crisp 16×16 RGBA tile (crops animated strip top frame when `.mcmeta`
/// is present or 16px-wide strip; preserves non-animated `>=32px` UV sprite sheets for crisp sub-tile cropping!).
/// Returns `(tile_1024, avg_rgb, has_cutout, has_semi_trans, hi_res_img_opt)`.
type DecodedModTile = ([u8; 1024], [u8; 3], bool, bool, Option<image::RgbaImage>);

fn decode_mod_png_tile(bytes: &[u8], is_icon: bool, has_mcmeta: bool) -> Option<DecodedModTile> {
    let img = crate::io_guard::decode_image_texture(bytes)
        .ok()?
        .to_rgba8();
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    // Crop animated vertical strips ONLY when .mcmeta exists OR classic 16px-wide flipbook strip!
    let cropped = if !is_icon && h >= w * 2 && (h % w == 0) && (has_mcmeta || w == 16) {
        image::imageops::crop_imm(&img, 0, 0, w, w).to_image()
    } else {
        img
    };
    let (cw, ch) = cropped.dimensions();
    let hi_res = if !is_icon && (cw >= 32 || ch >= 32) && cw <= 1024 && ch <= 1024 {
        Some(cropped.clone())
    } else {
        None
    };
    let resized = if (cw, ch) == (16, 16) {
        cropped
    } else {
        let filt = if is_icon && cw >= 32 {
            image::imageops::FilterType::Triangle
        } else {
            image::imageops::FilterType::Nearest
        };
        image::imageops::resize(&cropped, 16, 16, filt)
    };
    let raw = resized.as_raw();
    let mut tile = [0u8; 1024];
    tile.copy_from_slice(&raw[..1024]);

    let (rgb, has_cutout, has_semi_trans) = analyze_tile_rgba(&tile);
    Some((tile, rgb, has_cutout, has_semi_trans, hi_res))
}

fn analyze_tile_rgba(tile: &[u8; 1024]) -> ([u8; 3], bool, bool) {
    let mut sr = 0u64;
    let mut sg = 0u64;
    let mut sb = 0u64;
    let mut opaque_cnt = 0u64;
    let mut low_alpha_cnt = 0u64;
    let mut semi_alpha_cnt = 0u64;
    for px in tile.as_chunks::<4>().0 {
        if px[3] >= 32 {
            sr += px[0] as u64;
            sg += px[1] as u64;
            sb += px[2] as u64;
            opaque_cnt += 1;
            if px[3] <= 235 {
                semi_alpha_cnt += 1;
            }
        } else {
            low_alpha_cnt += 1;
        }
    }
    let rgb = match (
        sr.checked_div(opaque_cnt),
        sg.checked_div(opaque_cnt),
        sb.checked_div(opaque_cnt),
    ) {
        (Some(r), Some(g), Some(b)) => [r as u8, g as u8, b as u8],
        _ => [160, 160, 160],
    };
    let has_cutout = low_alpha_cnt >= 8;
    let has_semi_trans = semi_alpha_cnt >= 16;
    (rgb, has_cutout, has_semi_trans)
}

/// Compute exact clamped source pixel rect `(x0, y0, x1, y1)` for a normalized UV rect `[u_min, v_min, u_max, v_max]`
/// inside a high-resolution (`>=32px`, possibly non-square like `128x64`) mod texture sheet.
fn hi_res_subtile_pixel_rect(
    img: &image::RgbaImage,
    u_min: f32,
    v_min: f32,
    u_max: f32,
    v_max: f32,
) -> Option<(u32, u32, u32, u32)> {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let x0 = ((u_min.clamp(0.0, 1.0) * w as f32 + 1e-3).floor() as u32).min(w.saturating_sub(1));
    let y0 = ((v_min.clamp(0.0, 1.0) * h as f32 + 1e-3).floor() as u32).min(h.saturating_sub(1));
    let x1 = ((u_max.clamp(0.0, 1.0) * w as f32 - 1e-3).ceil() as u32).clamp(x0 + 1, w);
    let y1 = ((v_max.clamp(0.0, 1.0) * h as f32 - 1e-3).ceil() as u32).clamp(y0 + 1, h);
    Some((x0, y0, x1, y1))
}

/// Crop an exact pixel rectangle `(x0, y0, x1, y1)` out of a high-resolution (`>=32px`) mod PNG
/// into a crisp 16×16 RGBA tile so furniture/architectural UV sprite sheets stay razor sharp!
fn crop_hi_res_subtile_rect(
    img: &image::RgbaImage,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
) -> Option<([u8; 1024], bool, bool)> {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 || x1 <= x0 || y1 <= y0 || x1 > w || y1 > h {
        return None;
    }
    let sub = image::imageops::crop_imm(img, x0, y0, x1 - x0, y1 - y0).to_image();
    let resized = if sub.dimensions() == (16, 16) {
        sub
    } else {
        image::imageops::resize(&sub, 16, 16, image::imageops::FilterType::Nearest)
    };
    let mut tile = [0u8; 1024];
    tile.copy_from_slice(&resized.as_raw()[..1024]);
    let (_, has_cutout, has_semi_trans) = analyze_tile_rgba(&tile);
    Some((tile, has_cutout, has_semi_trans))
}

/// Extract mod metadata, exact loader (`neoforge` vs `forge`, including 1.20.1 NeoForge inside `mods.toml`!),
/// and Minecraft `versionRange` from Forge/NeoForge `mods.toml` / `neoforge.mods.toml`.
fn parse_mods_toml_meta(
    toml_str: &str,
    is_neoforge_file: bool,
) -> (
    Option<String>,
    Option<String>,
    Option<String>,
    String,
    Option<String>,
) {
    let mut mod_id = None;
    let mut name = None;
    let mut ver = None;
    let mut mc_range = None;
    let mut detected_neoforge = is_neoforge_file;

    #[derive(PartialEq)]
    enum Sec {
        None,
        Mods,
        Dep,
    }
    let mut sec = Sec::None;
    let mut cur_dep_id = String::new();
    let mut cur_dep_range = String::new();

    let flush_dep = |dep_id: &str, dep_range: &str, nf: &mut bool, mcr: &mut Option<String>| {
        let low = dep_id.to_lowercase();
        if low == "neoforge" {
            *nf = true;
        }
        if low == "minecraft" && !dep_range.is_empty() && mcr.is_none() {
            *mcr = Some(dep_range.to_string());
        }
    };

    for raw_line in toml_str.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            if sec == Sec::Dep {
                flush_dep(
                    &cur_dep_id,
                    &cur_dep_range,
                    &mut detected_neoforge,
                    &mut mc_range,
                );
                cur_dep_id.clear();
                cur_dep_range.clear();
            }
            if line.starts_with("[[mods]]") {
                sec = Sec::Mods;
            } else if line.starts_with("[[dependencies") {
                sec = Sec::Dep;
            } else {
                sec = Sec::None;
            }
            continue;
        }
        if let Some(eq) = line.find('=') {
            let k = line[..eq].trim();
            let v = line[eq + 1..]
                .trim()
                .trim_matches('"')
                .trim_matches('\'')
                .to_string();
            if v.is_empty() || v.starts_with("${") {
                continue;
            }
            match sec {
                Sec::Mods => match k {
                    "modId" if mod_id.is_none() => mod_id = Some(v),
                    "displayName" if name.is_none() => name = Some(v),
                    "version" if ver.is_none() => ver = Some(v),
                    _ => {}
                },
                Sec::Dep => match k {
                    "modId" => cur_dep_id = v,
                    "versionRange" => cur_dep_range = v,
                    _ => {}
                },
                Sec::None => {
                    if k == "modLoader" && v.to_lowercase().contains("neoforge") {
                        detected_neoforge = true;
                    }
                }
            }
        }
    }
    if sec == Sec::Dep {
        flush_dep(
            &cur_dep_id,
            &cur_dep_range,
            &mut detected_neoforge,
            &mut mc_range,
        );
    }
    let loader = if detected_neoforge {
        "neoforge".to_string()
    } else {
        "forge".to_string()
    };
    (mod_id, name, ver, loader, mc_range)
}

fn normalize_res_loc(raw: &str, default_ns: &str) -> (String, String) {
    let s = raw.trim();
    if let Some(colon) = s.find(':') {
        (s[..colon].to_lowercase(), s[colon + 1..].to_string())
    } else {
        (default_ns.to_lowercase(), s.to_string())
    }
}

/// Parse valid blockstate properties & default model reference from MC blockstate JSON.
type ParsedBlockstate = (BTreeMap<String, Vec<String>>, Option<(String, String)>);

fn parse_blockstate_json(val: &Value, default_ns: &str) -> ParsedBlockstate {
    let mut prop_sets: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut first_model: Option<(String, String)> = None;

    let extract_model = |v: &Value| -> Option<(String, String)> {
        if let Some(m) = v.get("model").and_then(|x| x.as_str()) {
            return Some(normalize_res_loc(m, default_ns));
        }
        if let Some(arr) = v.as_array() {
            for item in arr {
                if let Some(m) = item.get("model").and_then(|x| x.as_str()) {
                    return Some(normalize_res_loc(m, default_ns));
                }
            }
        }
        None
    };

    if let Some(vars) = val.get("variants").and_then(|v| v.as_object()) {
        // Prefer empty "" or "facing=north" default variant for visual model lookup
        if let Some(v0) = vars.get("") {
            first_model = extract_model(v0);
        }
        for (k, v) in vars {
            if (first_model.is_none()
                || k == "facing=north"
                || k.contains("half=bottom,shape=straight"))
                && let Some(m) = extract_model(v)
            {
                first_model = Some(m);
            }
            if !k.is_empty() {
                for kv in k.split(',') {
                    if let Some(eq) = kv.find('=') {
                        let pk = kv[..eq].trim();
                        let pv = kv[eq + 1..].trim();
                        if !pk.is_empty() && !pv.is_empty() {
                            prop_sets
                                .entry(pk.to_string())
                                .or_default()
                                .insert(pv.to_string());
                        }
                    }
                }
            }
        }
    }

    if let Some(mp) = val.get("multipart").and_then(|v| v.as_array()) {
        for part in mp {
            if first_model.is_none()
                && let Some(app) = part.get("apply")
            {
                first_model = extract_model(app);
            }
            if let Some(when) = part.get("when").and_then(|w| w.as_object()) {
                for (k, v) in when {
                    if k == "OR" || k == "AND" {
                        if let Some(arr) = v.as_array() {
                            for sub in arr {
                                if let Some(so) = sub.as_object() {
                                    for (sk, sv) in so {
                                        let s = match sv {
                                            Value::String(st) => st.clone(),
                                            Value::Bool(b) => b.to_string(),
                                            Value::Number(n) => n.to_string(),
                                            _ => continue,
                                        };
                                        for opt in s.split('|') {
                                            prop_sets
                                                .entry(sk.clone())
                                                .or_default()
                                                .insert(opt.trim().to_string());
                                        }
                                    }
                                }
                            }
                        }
                    } else {
                        let s = match v {
                            Value::String(st) => st.clone(),
                            Value::Bool(b) => b.to_string(),
                            Value::Number(n) => n.to_string(),
                            _ => continue,
                        };
                        for opt in s.split('|') {
                            prop_sets
                                .entry(k.clone())
                                .or_default()
                                .insert(opt.trim().to_string());
                        }
                    }
                }
            }
        }
    }

    // Multipart `when` clauses frequently only mention active states ("true", "low", "tall", "chain", "other_post").
    // Complete the implicit inactive state ("false" / "none") so downstream resolvers & AI know all legal values!
    for vals in prop_sets.values_mut() {
        let has_true = vals.contains("true");
        let has_false = vals.contains("false");
        if has_true && !has_false && vals.len() == 1 {
            vals.insert("false".to_string());
        } else if (vals.contains("low")
            || vals.contains("tall")
            || vals.contains("chain")
            || vals.contains("other_post"))
            && !vals.contains("none")
        {
            vals.insert("none".to_string());
        }
    }

    let props: BTreeMap<String, Vec<String>> = prop_sets
        .into_iter()
        .map(|(k, s)| (k, s.into_iter().collect()))
        .collect();
    (props, first_model)
}

fn infer_shape_hint(
    local: &str,
    parents: &[String],
    props: &BTreeMap<String, Vec<String>>,
    custom_3d_prop: bool,
) -> String {
    let all_p = parents.join(" ").to_lowercase();
    let has_4dir = props.contains_key("north")
        && props.contains_key("south")
        && props.contains_key("east")
        && props.contains_key("west");
    let has_wall_vals = props
        .get("north")
        .is_some_and(|v| v.iter().any(|s| s == "low" || s == "tall"));
    let has_stair_shape = props.contains_key("facing")
        && props.get("shape").is_some_and(|v| {
            v.iter().any(|s| s == "inner_left") && v.iter().any(|s| s == "outer_left")
        });

    if local.ends_with("_stairs")
        || all_p.contains("stairs")
        || (has_stair_shape && (local.contains("roof") || all_p.contains("roof")))
    {
        "stairs".into()
    } else if local.ends_with("_slab") || all_p.contains("slab") {
        "slab".into()
    } else if has_wall_vals || local.ends_with("_wall") || all_p.contains("template_wall") {
        "wall".into()
    } else if local.ends_with("_fence_gate")
        || all_p.contains("fence_gate")
        || local.ends_with("_gate")
    {
        "fence_gate".into()
    } else if local.ends_with("_fence")
        || local.ends_with("_hedge")
        || local.ends_with("_balcony")
        || local.ends_with("_railing")
        || local.ends_with("_balustrade")
        || local.ends_with("_palisade")
        || all_p.contains("fence")
    {
        "fence".into()
    } else if local.ends_with("_pane")
        || local.ends_with("_bars")
        || local.ends_with("_grate")
        || local.ends_with("_lattice")
        || all_p.contains("pane")
        || (has_4dir && (local.contains("window") || local.contains("glass")))
    {
        "pane".into()
    } else if local.ends_with("_door") || all_p.contains("block/door") {
        "door".into()
    } else if local.ends_with("_trapdoor") || all_p.contains("trapdoor") {
        "trapdoor".into()
    } else if local.ends_with("_lantern") || local.contains("chandelier") || local.contains("_lamp")
    {
        if custom_3d_prop {
            "cross_plant".into()
        } else {
            "lantern".into()
        }
    } else if local.ends_with("_chain") {
        "chain".into()
    } else if local.ends_with("_carpet") || local.ends_with("_rug") {
        "carpet".into()
    } else if local.ends_with("_torch") || local.ends_with("_candle") {
        "torch".into()
    } else if local.ends_with("_sign") {
        "sign".into()
    } else if local.ends_with("_banner") {
        "banner".into()
    } else if local.ends_with("_bed") && !custom_3d_prop {
        "bed".into()
    } else if all_p.contains("block/cross")
        || all_p.contains("tinted_cross")
        || local.ends_with("_sapling")
        || local.ends_with("_flower")
        || custom_3d_prop
    {
        "cross_plant".into()
    } else {
        "full_cube".into()
    }
}

fn color_bucket_matches(rgb: [u8; 3], bucket: &str) -> bool {
    let (r, g, b) = (rgb[0] as f32, rgb[1] as f32, rgb[2] as f32);
    let max_c = r.max(g).max(b);
    let min_c = r.min(g).min(b);
    let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let sat = if max_c > 1.0 {
        (max_c - min_c) / max_c
    } else {
        0.0
    };
    match bucket.trim().to_lowercase().as_str() {
        "white" | "light" | "pale" => lum >= 185.0 && sat < 0.25,
        "gray" | "grey" | "stone" => (75.0..185.0).contains(&lum) && sat < 0.22,
        "dark" | "black" => lum < 75.0,
        "red" | "crimson" => r > g * 1.25 && r > b * 1.25 && r >= 80.0,
        "orange" | "copper" => r > 130.0 && g >= 65.0 && g < r * 0.85 && b < g * 0.75,
        "yellow" | "gold" | "brass" => {
            r > 140.0 && g > 120.0 && b < g * 0.72 && (r - g).abs() < 65.0
        }
        "brown" | "wood" => r > g && g >= b && (45.0..155.0).contains(&lum) && sat >= 0.18,
        "green" => g > r * 1.1 && g > b * 1.1 && g >= 60.0,
        "cyan" | "teal" | "turquoise" => g > r * 1.15 && b > r * 1.15 && (g - b).abs() < 60.0,
        "blue" => b > r * 1.2 && b > g * 1.05 && b >= 70.0,
        "purple" | "magenta" | "pink" => r > g * 1.15 && b > g * 1.10,
        _ => true,
    }
}

mod atlas_search;
mod cache_packs;
mod jar_loader;
#[cfg(test)]
mod tests;
