use crate::export_mca::export_litematic;
use crate::import_world::{
    ImportOptions, import_schematic_bytes, transform_block_spec, transform_local_xz,
};
use crate::mods::ModRegistry;
use crate::projects::{now_unix, write_file_atomic};
use crate::raycast::render_camera_png;
use crate::world::World;
use image::{ImageBuffer, Rgba};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

/// Modular connection port on a reusable 3D asset (for walls, roads, corridors, roofs, pipes!).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AssetSocket {
    pub name: String,
    pub pos: [i32; 3], // Local [x, y, z] inside [0..w, 0..h, 0..d]
    pub dir: String,   // "north" | "south" | "east" | "west" | "up" | "down"
    #[serde(default)]
    pub kind: String, // Optional compatibility class, e.g. "wall", "road", "corridor"
}

/// Persistent metadata stored in `<root>/library/<id>.meta.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetMeta {
    pub id: String,
    pub name: String,
    pub category: String,
    /// Optional multi-level tree path (e.g. `"buildings/east_asian/pagoda"`, `"props/cyberpunk/neon"`).
    /// Auto-defaults to `category` when empty for 100% backward compatibility!
    #[serde(default)]
    pub tree_path: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub description: String,
    pub size: [i32; 3], // [w, h, d]
    pub block_count: usize,
    pub block_entities_count: usize,
    pub display_entities_count: usize,
    pub anchor: [i32; 3], // Local ground/pivot point (default [w/2, 0, d/2])
    pub facing: String,   // "north" | "south" | "east" | "west"
    pub mc_version: String,
    #[serde(default)]
    pub required_mods: Vec<String>,
    #[serde(default)]
    pub palette_summary: Vec<String>,
    #[serde(default)]
    pub sockets: Vec<AssetSocket>,
    pub created_at: u64,
    pub updated_at: u64,
    #[serde(default)]
    pub has_thumbnail: bool,
}

#[derive(Debug, Clone, Default)]
pub struct SaveAssetParams {
    pub id: Option<String>,
    pub name: String,
    pub category: String,
    pub tree_path: Option<String>,
    pub tags: Vec<String>,
    pub description: String,
    pub anchor: Option<[i32; 3]>,
    pub facing: Option<String>,
    pub sockets: Vec<AssetSocket>,
    pub trim_air: bool,
}

#[derive(Debug, Clone, Default)]
pub struct AssetSearchQuery {
    pub query: Option<String>,
    pub category: Option<String>,
    pub tree_path: Option<String>,
    pub tags: Vec<String>,
    pub max_size: Option<[i32; 3]>,
    pub min_size: Option<[i32; 3]>,
    pub vanilla_only: bool,
    pub has_sockets: bool,
    pub socket_kind: Option<String>,
    pub limit: usize,
    pub offset: usize,
}

#[derive(Debug, Clone)]
pub struct PasteAssetOptions {
    pub rotate_y: i32,
    pub mirror_x: bool,
    pub mirror_z: bool,
    pub use_anchor: bool,
    pub auto_ground: bool,
    pub skip_air: bool,
    pub palette_remap: HashMap<String, String>,
    pub foundation_block: Option<String>,
    pub foundation_max_drop: i32,
}

impl Default for PasteAssetOptions {
    fn default() -> Self {
        Self {
            rotate_y: 0,
            mirror_x: false,
            mirror_z: false,
            use_anchor: true,
            auto_ground: false,
            skip_air: true,
            palette_remap: HashMap::new(),
            foundation_block: None,
            foundation_max_drop: 16,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct WorldSocketInfo {
    pub name: String,
    pub kind: String,
    pub pos: [i32; 3],
    pub dir: String,
    pub next_attach_pos: [i32; 3],
    pub connected: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PasteAssetReport {
    pub asset_id: String,
    pub asset_name: String,
    pub instances: usize,
    pub blocks_placed: usize,
    pub block_entities_placed: usize,
    pub display_entities_placed: usize,
    pub foundations_placed: usize,
    pub missing_mods: Vec<String>,
    pub bounds: Option<[i32; 6]>,
    pub sockets_world: Vec<WorldSocketInfo>,
}

/// Persistent 3D Structure Asset Library backed by `<root>/library/`.
/// Every asset is stored as lossless `<id>.litematic` + `<id>.meta.json` + `<id>.png` isometric thumbnail.
pub struct AssetLibrary {
    pub library_dir: PathBuf,
    pub assets_dir: PathBuf,
    pub index: BTreeMap<String, AssetMeta>,
}

pub fn sanitize_asset_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.trim().to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
        } else if (ch.is_whitespace() || ch == '.' || ch == '/' || ch == '\\' || ch == ':')
            && !out.ends_with('_')
        {
            out.push('_');
        }
    }
    let clean = out.trim_matches(|c| c == '_' || c == '-').to_string();
    if clean.is_empty() {
        format!("asset_{}", now_unix())
    } else {
        let mut trimmed: String = clean.chars().take(64).collect();
        if crate::io_guard::is_windows_reserved_name(&trimmed) {
            trimmed = format!("_{}", trimmed);
        }
        trimmed
    }
}

pub fn normalize_category(raw: &str) -> String {
    let c = raw.trim().to_lowercase();
    if c.is_empty() {
        "structure".to_string()
    } else {
        let s: String = c
            .chars()
            .map(|ch| {
                if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                    ch
                } else {
                    '_'
                }
            })
            .collect();
        let t = s.trim_matches('_').to_string();
        if t.is_empty() {
            "structure".to_string()
        } else {
            t
        }
    }
}

pub fn normalize_dir(raw: &str) -> String {
    match raw.trim().to_lowercase().as_str() {
        "n" | "north" | "-z" => "north".to_string(),
        "s" | "south" | "+z" => "south".to_string(),
        "e" | "east" | "+x" => "east".to_string(),
        "w" | "west" | "-x" => "west".to_string(),
        "u" | "up" | "+y" => "up".to_string(),
        "d" | "down" | "-y" => "down".to_string(),
        _ => "north".to_string(),
    }
}

pub fn dir_to_step(dir: &str) -> [i32; 3] {
    match dir {
        "north" => [0, 0, -1],
        "south" => [0, 0, 1],
        "east" => [1, 0, 0],
        "west" => [-1, 0, 0],
        "up" => [0, 1, 0],
        "down" => [0, -1, 0],
        _ => [0, 0, -1],
    }
}

pub fn opposite_dir(dir: &str) -> &'static str {
    match dir {
        "north" => "south",
        "south" => "north",
        "east" => "west",
        "west" => "east",
        "up" => "down",
        "down" => "up",
        _ => "south",
    }
}

pub fn transform_dir(dir: &str, turns_cw: i32, mirror_x: bool, mirror_z: bool) -> String {
    let mut cur = match dir {
        "east" if mirror_x => "west",
        "west" if mirror_x => "east",
        "north" if mirror_z => "south",
        "south" if mirror_z => "north",
        other => other,
    };
    let t = turns_cw.rem_euclid(4);
    for _ in 0..t {
        cur = match cur {
            "north" => "east",
            "east" => "south",
            "south" => "west",
            "west" => "north",
            other => other,
        };
    }
    cur.to_string()
}

pub(super) fn dir_cw_index(dir: &str) -> Option<i32> {
    match dir {
        "north" => Some(0),
        "east" => Some(1),
        "south" => Some(2),
        "west" => Some(3),
        _ => None,
    }
}

/// Normalize a multi-level asset tree path (e.g. `"buildings/east_asian/pagoda"`), keeping backward-compatible categories.
pub fn normalize_tree_path(raw: &str, fallback_cat: &str) -> String {
    let segs: Vec<String> = raw
        .trim()
        .replace('\\', "/")
        .split('/')
        .map(|s| {
            s.trim()
                .to_lowercase()
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect::<String>()
                .trim_matches('_')
                .to_string()
        })
        .filter(|s| !s.is_empty())
        .take(5)
        .collect();
    if segs.is_empty() {
        normalize_category(fallback_cat)
    } else {
        segs.join("/")
    }
}

/// Apply user/AI `palette_remap` rules to a block spec (preserving blockstate properties!).
/// Supports:
/// - Exact block mapping: `"oak_planks" -> "spruce_planks"` or `"minecraft:oak_planks" -> "minecraft:spruce_planks"`
/// - Wood family shortcut: `"wood:oak" -> "dark_oak"` or `"family:oak" -> "spruce"`
/// - Color family shortcut: `"color:white" -> "cyan"`
/// - Stone family shortcut: `"stone:stone_brick" -> "deepslate_brick"`
/// - Copper oxidation family shortcut: `"copper:copper" -> "oxidized"`, `"copper:exposed" -> "weathered"`, `"copper:cut_copper" -> "oxidized_cut_copper"`!
pub fn apply_palette_remap(spec: &str, remap: &HashMap<String, String>) -> String {
    if remap.is_empty() {
        return spec.to_string();
    }
    let (head, props) = match spec.find('[') {
        Some(idx) => (&spec[..idx], &spec[idx..]),
        None => (spec, ""),
    };
    let clean_base = head.strip_prefix("minecraft:").unwrap_or(head);

    // 1. Direct exact match (with or without minecraft: namespace)
    if let Some(dst) = remap.get(head).or_else(|| remap.get(clean_base)) {
        let d = dst.trim();
        if d.contains('[') {
            return if d.contains(':') {
                d.to_string()
            } else {
                format!("minecraft:{}", d)
            };
        }
        let d_full = if d.contains(':') {
            d.to_string()
        } else {
            format!("minecraft:{}", d)
        };
        return format!("{}{}", d_full, props);
    }

    // 2. Family / prefix shortcuts (`wood:oak -> spruce`, `copper:copper -> oxidized`, `color:red -> blue`, `stone:stone_brick -> deepslate_brick`)
    if head.starts_with("minecraft:") || !head.contains(':') {
        // 2a. Dedicated `copper:` oxidation-stage swap family!
        for (k, v) in remap {
            if let Some(src_c) = k.strip_prefix("copper:") {
                let dst_c = v.trim().strip_prefix("copper:").unwrap_or(v.trim());
                let norm_stage = |s: &str| -> &'static str {
                    let sl = s.trim().to_lowercase();
                    if sl.contains("oxidized") {
                        "oxidized"
                    } else if sl.contains("weathered") {
                        "weathered"
                    } else if sl.contains("exposed") {
                        "exposed"
                    } else {
                        "fresh"
                    }
                };
                let (no_wax, is_waxed) = match clean_base.strip_prefix("waxed_") {
                    Some(r) => (r, true),
                    None => (clean_base, false),
                };
                let (cur_stage, stem) = if let Some(r) = no_wax.strip_prefix("oxidized_") {
                    ("oxidized", r)
                } else if let Some(r) = no_wax.strip_prefix("weathered_") {
                    ("weathered", r)
                } else if let Some(r) = no_wax.strip_prefix("exposed_") {
                    ("exposed", r)
                } else {
                    ("fresh", no_wax)
                };
                let is_copper_family = (stem == "copper_block"
                    || stem == "copper"
                    || stem.contains("copper")
                    || stem == "lightning_rod")
                    && !stem.ends_with("_ore")
                    && !stem.starts_with("raw_")
                    && !stem.ends_with("_torch");
                if is_copper_family && cur_stage == norm_stage(src_c) {
                    let target_stage = norm_stage(dst_c);
                    if target_stage != cur_stage {
                        let wax_p = if is_waxed { "waxed_" } else { "" };
                        let out_base = match (stem, target_stage) {
                            ("copper_block", "fresh") => format!("{}copper_block", wax_p),
                            ("copper_block", st) => format!("{}{}_copper", wax_p, st),
                            ("copper", "fresh") => format!("{}copper_block", wax_p),
                            ("copper", st) => format!("{}{}_copper", wax_p, st),
                            (other, "fresh") => format!("{}{}", wax_p, other),
                            (other, st) => format!("{}{}_{}", wax_p, st, other),
                        };
                        return format!("minecraft:{}{}", out_base, props);
                    }
                }
            }
        }

        for (k, v) in remap {
            if let Some(src_fam) = k
                .strip_prefix("wood:")
                .or_else(|| k.strip_prefix("family:"))
                .or_else(|| k.strip_prefix("color:"))
                .or_else(|| k.strip_prefix("stone:"))
            {
                let dst_fam = v
                    .trim()
                    .strip_prefix("wood:")
                    .or_else(|| v.trim().strip_prefix("family:"))
                    .or_else(|| v.trim().strip_prefix("color:"))
                    .or_else(|| v.trim().strip_prefix("stone:"))
                    .unwrap_or(v.trim());
                if src_fam.is_empty() || dst_fam.is_empty() || src_fam == dst_fam {
                    continue;
                }
                if clean_base == src_fam {
                    return format!("minecraft:{}{}", dst_fam, props);
                }
                let stripped_prefix = format!("stripped_{}_", src_fam);
                if let Some(rest) = clean_base.strip_prefix(&stripped_prefix) {
                    return format!("minecraft:stripped_{}_{}{}", dst_fam, rest, props);
                }
                let direct_prefix = format!("{}_", src_fam);
                if let Some(rest) = clean_base.strip_prefix(&direct_prefix) {
                    return format!("minecraft:{}_{}{}", dst_fam, rest, props);
                }
                let plural_src = format!("{}s", src_fam);
                if clean_base == plural_src {
                    return format!("minecraft:{}s{}", dst_fam, props);
                }
            }
        }
    }

    spec.to_string()
}

/// Render a clean 256x256 3/4 isometric thumbnail PNG of a staged temp world.
pub(super) fn render_asset_thumbnail(staging: &World) -> Vec<u8> {
    let bounds = staging.occupied_bounds().unwrap_or([0, 0, 0, 1, 1, 1]);
    let cx = (bounds[0] + bounds[3]) as f32 * 0.5 + 0.5;
    let cy = (bounds[1] + bounds[4]) as f32 * 0.5 + 0.5;
    let cz = (bounds[2] + bounds[5]) as f32 * 0.5 + 0.5;
    let sx = (bounds[3] - bounds[0] + 1).max(1) as f32;
    let sy = (bounds[4] - bounds[1] + 1).max(1) as f32;
    let sz = (bounds[5] - bounds[2] + 1).max(1) as f32;
    let radius = (sx * sx + sy * sy + sz * sz).sqrt() * 0.5;
    let dist = (radius * 2.25).max(5.5);
    let yaw = 42.0f32.to_radians();
    let pitch = 28.0f32.to_radians();
    let cam = [
        cx + dist * pitch.cos() * yaw.sin(),
        cy + dist * pitch.sin(),
        cz + dist * pitch.cos() * yaw.cos(),
    ];
    render_camera_png(
        staging,
        &crate::raycast::CameraView::new(
            cam,
            [cx, cy, cz],
            42.0,
            [256, 256],
            (dist * 3.0).max(96.0),
            "day",
            None,
        ),
    )
}

/// Minimal 5x7 pixel bitmap font for contact-sheet index badges (#1..#9) with zero font dependencies!
pub(super) fn draw_digit_5x7(
    img: &mut ImageBuffer<Rgba<u8>, Vec<u8>>,
    x0: u32,
    y0: u32,
    ch: char,
    scale: u32,
    col: Rgba<u8>,
) {
    let rows: [u8; 7] = match ch {
        '#' => [
            0b01010, 0b11111, 0b01010, 0b01010, 0b11111, 0b01010, 0b00000,
        ],
        '0' => [
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        '1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        '2' => [
            0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111,
        ],
        '3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        '4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        '5' => [
            0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
        ],
        '6' => [
            0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        '7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        '8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        '9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110,
        ],
        _ => [0; 7],
    };
    let (iw, ih) = img.dimensions();
    for (ry, bits) in rows.iter().enumerate() {
        for rx in 0..5u32 {
            if (bits >> (4 - rx)) & 1 != 0 {
                for sy in 0..scale {
                    for sx in 0..scale {
                        let px = x0 + rx * scale + sx;
                        let py = y0 + (ry as u32) * scale + sy;
                        if px < iw && py < ih {
                            img.put_pixel(px, py, col);
                        }
                    }
                }
            }
        }
    }
}

mod catalog;
mod packs_seeds;
mod placement;
#[cfg(test)]
mod tests;

pub use placement::{ScatterAssetsOpts, SnapSocketTarget};
