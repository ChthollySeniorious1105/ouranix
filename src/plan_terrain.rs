use crate::world::{SpatialAnnotation, World};
use serde::{Deserialize, Serialize};
use std::collections::{HashSet, VecDeque};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

// ============================================================================
// PART 1: 2D COLOR-CODED PLAN SKETCH -> 3D ARCHITECTURAL MASSING & AI ZONE PINS
// Cell codes:
//   0 = empty / air
//   1 = keep (红: 主殿 / 核心地标白模 + 抬高台基 + 拱门框架)
//   2 = wall (灰: 城墙 / 城垛防线)
//   3 = water (蓝: 河道 / 护城河 / 湖泊 + 驳岸)
//   4 = forest (绿: 林地 / 庭院 + 自然树丛花草)
//   5 = plaza (黄: 广场 / 主干道 + 路灯)
//   6 = district (橙: 民居 / 商业街区地基白模)
// ============================================================================

#[derive(Debug, Clone, Deserialize)]
pub struct PlanSketchRequest {
    #[serde(default)]
    pub world_id: Option<String>,
    pub grid_w: usize,
    pub grid_h: usize,
    /// Flat row-major `grid_w * grid_h` semantic zone IDs (`0..=6`)
    pub cells: Vec<u8>,
    #[serde(default = "default_plan_origin")]
    pub origin: [i32; 3],
    /// Blocks per canvas grid pixel (1..=4, default 2 -> 64x64 canvas = 128x128 blocks!)
    #[serde(default = "default_plan_scale")]
    pub scale: i32,
    #[serde(default = "default_true")]
    pub create_pins: bool,
    #[serde(default)]
    pub clear_first: bool,
}

fn default_plan_origin() -> [i32; 3] {
    [-64, 64, -64]
}
fn default_plan_scale() -> i32 {
    2
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize)]
pub struct PlanZoneSummary {
    pub zone_code: u8,
    pub zone_name: String,
    pub bounds: [i32; 6],
    pub area_blocks: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlanSketchResult {
    pub blocks_written: usize,
    pub pins_created: usize,
    pub footprint: [usize; 2],
    pub zones: Vec<PlanZoneSummary>,
    pub elapsed_ms: u64,
}

#[inline]
fn det_hash_2d(x: i32, z: i32, seed: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(374761393)
        ^ (z as u32).wrapping_mul(668265263)
        ^ seed.wrapping_mul(2246822519);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h ^ (h >> 16)
}

fn zone_label(code: u8) -> (&'static str, &'static str) {
    match code {
        1 => (
            "主殿/核心地标",
            "请在此台基白模上精雕主殿/城堡/塔楼主体与屋顶",
        ),
        2 => ("城墙防线", "请沿此防御城墙深化箭楼、城门与马道"),
        3 => ("河道/护城河", "水域与驳岸区域，可增加拱桥与码头细节"),
        4 => ("林地/庭院", "自然植被与花园造景区域"),
        5 => ("广场/主干道", "公共集散广场与主轴道路，可补喷泉/雕塑/商摊"),
        6 => ("民居/街区", "请在此错层布置高低错落的街区房屋与巷道"),
        _ => ("空地", ""),
    }
}

fn mark_dirty_xz(dirty: &mut HashSet<(i32, i32)>, x: i32, z: i32) {
    let cx = x.div_euclid(16);
    let cz = z.div_euclid(16);
    dirty.insert((cx, cz));
    let lx = x.rem_euclid(16);
    let lz = z.rem_euclid(16);
    if lx == 0 {
        dirty.insert((cx - 1, cz));
    }
    if lx == 15 {
        dirty.insert((cx + 1, cz));
    }
    if lz == 0 {
        dirty.insert((cx, cz - 1));
    }
    if lz == 15 {
        dirty.insert((cx, cz + 1));
    }
}

fn place_botanical_plan_tree(
    w: &mut World,
    dirty: &mut HashSet<(i32, i32)>,
    origin: [i32; 3],
    species: &str,
    h: i32,
    seed: u32,
    count: &mut usize,
) {
    let [tx, ty, tz] = origin;
    let rep = crate::botanical::build_custom_tree_with_report(
        w,
        &serde_json::json!({
            "x": tx,
            "y": ty,
            "z": tz,
            "species": species,
            "h": h,
            "seed": seed,
            "leaf_litter": true
        }),
    );
    let wb = rep["wood_blocks"].as_u64().unwrap_or(0) as usize;
    let lb = rep["leaf_blocks"].as_u64().unwrap_or(0) as usize;
    let lt = rep["litter_blocks"].as_u64().unwrap_or(0) as usize;
    *count += wb + lb + lt;
    for dx in (-8..=8).step_by(4) {
        for dz in (-8..=8).step_by(4) {
            mark_dirty_xz(dirty, tx + dx, tz + dz);
        }
    }
}

/// Convert a 2D semantic color-coded plan sketch into immediate 3D architectural massing + AI zone pins!
pub fn apply_plan_sketch_to_world(
    w: &mut World,
    req: &PlanSketchRequest,
) -> Result<(PlanSketchResult, HashSet<(i32, i32)>), String> {
    let t0 = Instant::now();
    if req.grid_w < 4 || req.grid_h < 4 || req.grid_w > 256 || req.grid_h > 256 {
        return Err("平面画板网格尺寸需在 4..=256 之间".to_string());
    }
    if req.cells.len() != req.grid_w * req.grid_h {
        return Err(format!(
            "网格数据长度不匹配：收到 {}，期望 {}",
            req.cells.len(),
            req.grid_w * req.grid_h
        ));
    }
    let sc = req.scale.clamp(1, 4);
    let bw = req.grid_w * sc as usize;
    let bh = req.grid_h * sc as usize;
    if bw > 512 || bh > 512 {
        return Err("草图展开后超过 512×512 格上限，请降低缩放比例！".to_string());
    }

    let [ox, oy, oz] = req.origin;
    let any_painted = req.cells.iter().any(|&c| c != 0);
    if !any_painted {
        return Err("画板为空！请先选择分区画笔涂抹城墙、主殿、河道或林地。".to_string());
    }

    // Expand grid cleanly to block-resolution semantic map
    let mut blk_zone = vec![0u8; bw * bh];
    for gz in 0..req.grid_h {
        for gx in 0..req.grid_w {
            let c = req.cells[gz * req.grid_w + gx];
            if c == 0 {
                continue;
            }
            for dz in 0..sc as usize {
                for dx in 0..sc as usize {
                    blk_zone[(gz * sc as usize + dz) * bw + (gx * sc as usize + dx)] = c;
                }
            }
        }
    }

    let mut dirty: HashSet<(i32, i32)> = HashSet::new();
    let mut blocks_written = 0usize;

    let dirt = w.palette.get_or_insert("dirt");
    let stone = w.palette.get_or_insert("stone");
    let grass = w.palette.get_or_insert("grass_block");
    let moss = w.palette.get_or_insert("moss_block");
    let sb = w.palette.get_or_insert("stone_bricks");
    let csb = w.palette.get_or_insert("cracked_stone_bricks");
    let msb = w.palette.get_or_insert("mossy_stone_bricks");
    let pd = w.palette.get_or_insert("polished_deepslate");
    let pa = w.palette.get_or_insert("polished_andesite");
    let cobble = w.palette.get_or_insert("cobblestone");
    let calcite = w.palette.get_or_insert("calcite");
    let oak_log = w.palette.get_or_insert("oak_log[axis=y]");
    let oak_planks = w.palette.get_or_insert("oak_planks");
    let oak_fence = w.palette.get_or_insert("oak_fence");
    let lantern = w.palette.get_or_insert("lantern");
    let water = w.palette.get_or_insert("water");
    let sand = w.palette.get_or_insert("sand");
    let gravel = w.palette.get_or_insert("gravel");
    let short_grass = w.palette.get_or_insert("short_grass");
    let poppy = w.palette.get_or_insert("poppy");
    let dandelion = w.palette.get_or_insert("dandelion");

    w.begin_tx("2D平面草图白模生成", false);

    if req.clear_first {
        let old_keys: Vec<(i32, i32)> = w.chunks.keys().copied().collect();
        for ck in old_keys {
            dirty.insert(ck);
        }
        w.chunks.clear();
        w.block_entities.clear();
        w.display_entities.clear();
    }

    let z_at = |x: isize, z: isize| -> u8 {
        if x < 0 || z < 0 || x >= bw as isize || z >= bh as isize {
            0
        } else {
            blk_zone[z as usize * bw + x as usize]
        }
    };

    // Pass 1: Build base terrain, carved waterways, roads, walls, and massing envelopes
    let mut tree_candidates: Vec<(i32, i32, i32)> = Vec::new();
    for bz in 0..bh {
        for bx in 0..bw {
            let zc = blk_zone[bz * bw + bx];
            if zc == 0 {
                continue;
            }
            let wx = ox + bx as i32;
            let wz = oz + bz as i32;
            let h = det_hash_2d(wx, wz, 71);
            let is_edge = z_at(bx as isize - 1, bz as isize) != zc
                || z_at(bx as isize + 1, bz as isize) != zc
                || z_at(bx as isize, bz as isize - 1) != zc
                || z_at(bx as isize, bz as isize + 1) != zc;

            // Ground earth foundation below y0 so nothing ever floats
            for dy in -4..=-1 {
                w.set_id(wx, oy + dy, wz, if dy <= -3 { stone } else { dirt });
                blocks_written += 1;
            }

            match zc {
                // 1: Keep / Main Landmark — tiered stone plinth (+2) + whitebox architectural shell (h=10) with arched openings!
                1 => {
                    for dy in 0..=2 {
                        let mat = if dy == 2 {
                            sb
                        } else if is_edge {
                            pd
                        } else {
                            stone
                        };
                        w.set_id(wx, oy + dy, wz, mat);
                        blocks_written += 1;
                    }
                    if is_edge {
                        let corner_post = (bx % 4 == 0) && (bz % 4 == 0);
                        for dy in 3..=11 {
                            let is_open =
                                !corner_post && (4..=7).contains(&dy) && ((bx + bz) % 4 == 2);
                            if !is_open {
                                let mat = if corner_post || dy == 11 {
                                    pd
                                } else if dy == 3 {
                                    sb
                                } else {
                                    calcite
                                };
                                w.set_id(wx, oy + dy, wz, mat);
                                blocks_written += 1;
                            }
                        }
                    }
                }
                // 2: Curtain Wall — stone-brick weathered rampart (h=6) + alternating merlons!
                2 => {
                    for dy in 0..=5 {
                        let mat = if dy == 0 || dy == 5 {
                            pd
                        } else if h.is_multiple_of(7) {
                            csb
                        } else if h.is_multiple_of(11) {
                            msb
                        } else {
                            sb
                        };
                        w.set_id(wx, oy + dy, wz, mat);
                        blocks_written += 1;
                    }
                    if is_edge && ((bx + bz) % 2 == 0) {
                        w.set_id(wx, oy + 6, wz, sb);
                        blocks_written += 1;
                    }
                }
                // 3: River / Moat — carved 3-deep water channel + sand/gravel bed!
                3 => {
                    w.set_id(
                        wx,
                        oy - 3,
                        wz,
                        if h.is_multiple_of(3) { gravel } else { sand },
                    );
                    for dy in -2..=0 {
                        w.set_id(wx, oy + dy, wz, water);
                        blocks_written += 1;
                    }
                    let b_riv = w.get_or_insert_biome("minecraft:river");
                    w.set_biome(wx, wz, b_riv);
                }
                // 4: Forest / Courtyard — lush grass + moss patches + spaced trees + wildflowers!
                4 => {
                    w.set_id(wx, oy, wz, if h.is_multiple_of(5) { moss } else { grass });
                    blocks_written += 1;
                    let b_mdw = w.get_or_insert_biome("minecraft:meadow");
                    w.set_biome(wx, wz, b_mdw);
                    if !is_edge && (bx % 9 == 4) && (bz % 9 == 4) && (h % 10 < 8) {
                        tree_candidates.push((wx, oy + 1, wz));
                    } else if h.is_multiple_of(9) {
                        let fl = match h % 27 {
                            0 => poppy,
                            9 => dandelion,
                            _ => short_grass,
                        };
                        w.set_id(wx, oy + 1, wz, fl);
                        blocks_written += 1;
                    }
                }
                // 5: Plaza / Road — patterned stone paving + streetlamps on perimeter!
                5 => {
                    let mat = if (bx + bz) % 4 == 0 {
                        pa
                    } else if h.is_multiple_of(5) {
                        cobble
                    } else {
                        sb
                    };
                    w.set_id(wx, oy, wz, mat);
                    blocks_written += 1;
                    if is_edge && (bx % 8 == 0 || bz % 8 == 0) && h.is_multiple_of(3) {
                        w.set_id(wx, oy + 1, wz, oak_fence);
                        w.set_id(wx, oy + 2, wz, oak_fence);
                        w.set_id(wx, oy + 3, wz, lantern);
                        blocks_written += 3;
                    }
                }
                // 6: Residential / Market District — stepped stone pad + timber frame corners!
                6 => {
                    w.set_id(wx, oy, wz, if is_edge { cobble } else { oak_planks });
                    blocks_written += 1;
                    if is_edge && (bx % 5 == 0) && (bz % 5 == 0) {
                        for dy in 1..=4 {
                            w.set_id(wx, oy + dy, wz, oak_log);
                            blocks_written += 1;
                        }
                    }
                }
                _ => {}
            }
            mark_dirty_xz(&mut dirty, wx, wz);
        }
    }

    // Pass 2: Plant sculpted organic botanical trees in forest zones (replaces crude lollipop cubes!)
    for (tx, ty, tz) in tree_candidates {
        let h = det_hash_2d(tx, tz, 913);
        let th = 8 + (h % 4) as i32;
        let sp = match h % 4 {
            0 => "alpine_spruce",
            1 => "birch",
            2 => "cherry",
            _ => "oak",
        };
        place_botanical_plan_tree(w, &mut dirty, [tx, ty, tz], sp, th, h, &mut blocks_written);
    }

    let tx_dirty = w.commit_tx();
    dirty.extend(tx_dirty);

    // Pass 3: Extract connected zone components & drop crisp AI SpatialAnnotation pins!
    let mut visited = vec![false; bw * bh];
    let mut zones: Vec<PlanZoneSummary> = Vec::new();
    for bz in 0..bh {
        for bx in 0..bw {
            let idx = bz * bw + bx;
            let zc = blk_zone[idx];
            if zc == 0 || visited[idx] {
                continue;
            }
            let mut q = VecDeque::new();
            visited[idx] = true;
            q.push_back((bx, bz));
            let (mut x0, mut z0, mut x1, mut z1) = (bx, bz, bx, bz);
            let mut area = 0usize;
            while let Some((cx, cz)) = q.pop_front() {
                area += 1;
                x0 = x0.min(cx);
                x1 = x1.max(cx);
                z0 = z0.min(cz);
                z1 = z1.max(cz);
                for (dx, dz) in [(1isize, 0), (-1, 0), (0, 1), (0, -1)] {
                    let nx = cx as isize + dx;
                    let nz = cz as isize + dz;
                    if nx >= 0 && nz >= 0 && nx < bw as isize && nz < bh as isize {
                        let ni = nz as usize * bw + nx as usize;
                        if !visited[ni] && blk_zone[ni] == zc {
                            visited[ni] = true;
                            q.push_back((nx as usize, nz as usize));
                        }
                    }
                }
            }
            if area < 9 {
                continue;
            }
            let (zname, _) = zone_label(zc);
            let top_y = match zc {
                1 => oy + 12,
                2 => oy + 6,
                6 => oy + 5,
                _ => oy + 2,
            };
            zones.push(PlanZoneSummary {
                zone_code: zc,
                zone_name: zname.to_string(),
                bounds: [
                    ox + x0 as i32,
                    oy,
                    oz + z0 as i32,
                    ox + x1 as i32,
                    top_y,
                    oz + z1 as i32,
                ],
                area_blocks: area,
            });
        }
    }
    zones.sort_by_key(|b| std::cmp::Reverse(b.area_blocks));

    let mut pins_created = 0usize;
    if req.create_pins {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        for (i, z) in zones.iter().take(12).enumerate() {
            let (zn, hint) = zone_label(z.zone_code);
            let pid = format!("plan-{}-{}", now, i + 1);
            w.annotations.push(SpatialAnnotation {
                id: pid,
                x: z.bounds[0],
                y: z.bounds[1],
                z: z.bounds[2],
                x1: Some(z.bounds[3]),
                y1: Some(z.bounds[4]),
                z1: Some(z.bounds[5]),
                note: format!(
                    "[2D平面规划] {} ({}×{}格) — {}",
                    zn,
                    z.bounds[3] - z.bounds[0] + 1,
                    z.bounds[5] - z.bounds[2] + 1,
                    hint
                ),
                camera_pos: None,
                created_at: now,
                resolved: false,
            });
            pins_created += 1;
        }
    }

    Ok((
        PlanSketchResult {
            blocks_written,
            pins_created,
            footprint: [bw, bh],
            zones,
            elapsed_ms: t0.elapsed().as_millis() as u64,
        },
        dirty,
    ))
}

// ============================================================================
// PART 2: REAL-WORLD / WORLDPAINTER GRAYSCALE HEIGHTMAP PNG -> 3D TERRAIN
// Supports GPU Hydraulic Erosion + Slope Strata + Auto Biomes + Tree Scatter!
// ============================================================================

#[derive(Debug, Clone, Deserialize)]
pub struct HeightmapImportConfig {
    #[serde(default = "default_hm_dim")]
    pub width_blocks: usize,
    #[serde(default = "default_hm_dim")]
    pub depth_blocks: usize,
    #[serde(default)]
    pub origin_x: Option<i32>,
    #[serde(default)]
    pub origin_z: Option<i32>,
    #[serde(default = "default_hm_base")]
    pub base_y: i32,
    #[serde(default = "default_hm_peak")]
    pub peak_height: i32,
    #[serde(default = "default_hm_water")]
    pub water_y: i32,
    #[serde(default = "default_one_f32")]
    pub gamma: f32,
    #[serde(default = "default_hm_drops")]
    pub erosion_drops: u32,
    #[serde(default = "default_hm_theme")]
    pub theme: String,
    #[serde(default = "default_true")]
    pub scatter_trees: bool,
    #[serde(default = "default_true")]
    pub clear_first: bool,
}

fn default_hm_dim() -> usize {
    192
}
fn default_hm_base() -> i32 {
    56
}
fn default_hm_peak() -> i32 {
    76
}
fn default_hm_water() -> i32 {
    64
}
fn default_one_f32() -> f32 {
    1.0
}
fn default_hm_drops() -> u32 {
    24_000
}
fn default_hm_theme() -> String {
    "temperate".to_string()
}

impl Default for HeightmapImportConfig {
    fn default() -> Self {
        Self {
            width_blocks: default_hm_dim(),
            depth_blocks: default_hm_dim(),
            origin_x: None,
            origin_z: None,
            base_y: default_hm_base(),
            peak_height: default_hm_peak(),
            water_y: default_hm_water(),
            gamma: 1.0,
            erosion_drops: default_hm_drops(),
            theme: default_hm_theme(),
            scatter_trees: true,
            clear_first: true,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct HeightmapImportResult {
    pub width_blocks: usize,
    pub depth_blocks: usize,
    pub min_y: i32,
    pub max_y: i32,
    pub water_y: i32,
    pub erosion_used: String,
    pub trees_planted: usize,
    pub blocks_written: usize,
    pub elapsed_ms: u64,
}

/// Fast CPU fallback hydraulic erosion when `--no-gpu` is enabled.
fn cpu_erode_heightmap(
    heights: &mut [f32],
    w: usize,
    d: usize,
    droplets: u32,
    strength: f32,
) -> Vec<f32> {
    let mut deposit_map = vec![0.0f32; w * d];
    let n_drops = droplets.min(40_000);
    for di in 0..n_drops {
        let mut x =
            ((det_hash_2d(di as i32, 13, 91) as f32 / u32::MAX as f32) * (w - 3) as f32) + 1.0;
        let mut z =
            ((det_hash_2d(di as i32, 57, 37) as f32 / u32::MAX as f32) * (d - 3) as f32) + 1.0;
        let mut vx = 0.0f32;
        let mut vz = 0.0f32;
        let mut water = 1.0f32;
        let mut sed = 0.0f32;
        for _ in 0..40 {
            let ix = (x as usize).clamp(1, w - 2);
            let iz = (z as usize).clamp(1, d - 2);
            let gx = (heights[iz * w + ix + 1] - heights[iz * w + ix - 1]) * 0.5;
            let gz = (heights[(iz + 1) * w + ix] - heights[(iz - 1) * w + ix]) * 0.5;
            vx = vx * 0.45 - gx * 0.55;
            vz = vz * 0.45 - gz * 0.55;
            let len = (vx * vx + vz * vz).sqrt();
            if len < 1e-4 {
                break;
            }
            vx /= len;
            vz /= len;
            let nx = x + vx;
            let nz = z + vz;
            if nx < 1.0 || nz < 1.0 || nx >= (w - 2) as f32 || nz >= (d - 2) as f32 {
                break;
            }
            let nix = nx as usize;
            let niz = nz as usize;
            let dh = heights[niz * w + nix] - heights[iz * w + ix];
            let cap = (-dh).max(0.02) * water * 3.2 * strength;
            if sed > cap || dh > 0.0 {
                let dep = if dh > 0.0 {
                    dh.min(sed)
                } else {
                    (sed - cap) * 0.35
                };
                sed -= dep;
                heights[iz * w + ix] += dep;
                deposit_map[iz * w + ix] += dep;
            } else {
                let er = ((cap - sed) * 0.28).min(-dh + 0.05).min(0.65);
                sed += er;
                heights[iz * w + ix] -= er;
                deposit_map[iz * w + ix] -= er;
            }
            x = nx;
            z = nz;
            water *= 0.96;
        }
    }
    deposit_map
}

/// Import any grayscale / WorldPainter / real-world DEM heightmap image into Ouranix as stratified 3D terrain!
pub fn import_heightmap_png_to_world(
    w: &mut World,
    img_bytes: &[u8],
    cfg: &HeightmapImportConfig,
) -> Result<(HeightmapImportResult, HashSet<(i32, i32)>), String> {
    let t0 = Instant::now();
    let img = crate::io_guard::decode_image_standard(img_bytes)
        .map_err(|e| format!("无法解码高度图图片 (支持 PNG/JPG/WebP): {}", e))?
        .to_luma16();
    let (iw, ih) = img.dimensions();
    if iw < 4 || ih < 4 {
        return Err("高度图分辨率过小 (需 >= 4×4)".to_string());
    }

    let wb = cfg.width_blocks.clamp(32, 768);
    let db = cfg.depth_blocks.clamp(32, 768);
    let ox = cfg.origin_x.unwrap_or(-(wb as i32) / 2);
    let oz = cfg.origin_z.unwrap_or(-(db as i32) / 2);
    let peak = cfg.peak_height.clamp(8, 220) as f32;
    let base_y = cfg.base_y.clamp(-48, 180) as f32;
    let gamma = cfg.gamma.clamp(0.35, 3.0);

    // Bilinearly resample 16-bit luminance into smooth floating-point heightfield
    let mut hmap = vec![0.0f32; wb * db];
    for gz in 0..db {
        let v = (gz as f32 + 0.5) / db as f32 * (ih - 1) as f32;
        let y0 = v.floor() as u32;
        let y1 = (y0 + 1).min(ih - 1);
        let fy = v - y0 as f32;
        for gx in 0..wb {
            let u = (gx as f32 + 0.5) / wb as f32 * (iw - 1) as f32;
            let x0 = u.floor() as u32;
            let x1 = (x0 + 1).min(iw - 1);
            let fx = u - x0 as f32;
            let p00 = img.get_pixel(x0, y0).0[0] as f32 / 65535.0;
            let p10 = img.get_pixel(x1, y0).0[0] as f32 / 65535.0;
            let p01 = img.get_pixel(x0, y1).0[0] as f32 / 65535.0;
            let p11 = img.get_pixel(x1, y1).0[0] as f32 / 65535.0;
            let lum =
                (p00 * (1.0 - fx) + p10 * fx) * (1.0 - fy) + (p01 * (1.0 - fx) + p11 * fx) * fy;
            hmap[gz * wb + gx] = base_y + lum.clamp(0.0, 1.0).powf(gamma) * peak;
        }
    }

    // Apply GPU (or CPU fallback) Hydraulic Erosion directly onto the heightmap!
    let (erosion_used, deposit_map) = if cfg.erosion_drops >= 200 {
        let drops = cfg.erosion_drops.clamp(200, 120_000);
        if let Some((eh, dep)) = crate::gpu::gpu_erode_heightmap(&hmap, wb, db, drops, 1.0, 4219) {
            hmap = eh;
            ("gpu_hydraulic".to_string(), dep)
        } else {
            let dep = cpu_erode_heightmap(&mut hmap, wb, db, drops, 1.0);
            ("cpu_hydraulic".to_string(), dep)
        }
    } else {
        ("none".to_string(), vec![0.0f32; wb * db])
    };

    let theme_l = cfg.theme.trim().to_lowercase();
    let water_y = cfg.water_y.clamp(-48, 240);
    let stone = w.palette.get_or_insert("stone");
    let deepslate = w.palette.get_or_insert("deepslate");
    let andesite = w.palette.get_or_insert("andesite");
    let dirt = w.palette.get_or_insert("dirt");
    let coarse_dirt = w.palette.get_or_insert("coarse_dirt");
    let grass = w.palette.get_or_insert("grass_block");
    let moss = w.palette.get_or_insert("moss_block");
    let sand = w.palette.get_or_insert("sand");
    let sandstone = w.palette.get_or_insert("sandstone");
    let gravel = w.palette.get_or_insert("gravel");
    let snow = w.palette.get_or_insert("snow_block");
    let basalt = w.palette.get_or_insert("basalt");
    let blackstone = w.palette.get_or_insert("blackstone");
    let water = w.palette.get_or_insert("water");

    let mut dirty: HashSet<(i32, i32)> = HashSet::new();
    let mut blocks_written = 0usize;
    let mut trees_planted = 0usize;
    let mut min_y_seen = i32::MAX;
    let mut max_y_seen = i32::MIN;
    let floor_y = (cfg.base_y - 6).max(w.min_y_limit);
    let snow_line =
        cfg.base_y + ((peak * if theme_l == "alpine" { 0.52 } else { 0.78 }).round() as i32);

    w.begin_tx("高度图地形导入", false);
    if cfg.clear_first {
        for ck in w.chunks.keys().copied().collect::<Vec<_>>() {
            dirty.insert(ck);
        }
        w.chunks.clear();
        w.block_entities.clear();
        w.display_entities.clear();
    }

    let mut tree_spots: Vec<(i32, i32, i32, u8)> = Vec::new();
    for gz in 0..db {
        for gx in 0..wb {
            let wx = ox + gx as i32;
            let wz = oz + gz as i32;
            let hf = hmap[gz * wb + gx];
            let hy = (hf.round() as i32).clamp(w.min_y_limit + 2, w.max_y_limit - 8);
            min_y_seen = min_y_seen.min(hy);
            max_y_seen = max_y_seen.max(hy);

            // Local terrain slope for realistic rocky cliffs vs vegetated flats!
            let hx0 = hmap[gz * wb + gx.saturating_sub(1)];
            let hx1 = hmap[gz * wb + (gx + 1).min(wb - 1)];
            let hz0 = hmap[gz.saturating_sub(1) * wb + gx];
            let hz1 = hmap[(gz + 1).min(db - 1) * wb + gx];
            let slope = ((hx1 - hx0) * 0.5).hypot((hz1 - hz0) * 0.5);
            let dep = deposit_map[gz * wb + gx];
            let h = det_hash_2d(wx, wz, 551);

            let (top_blk, sub_blk, biome_id) = if hy < water_y - 1 {
                (
                    if h.is_multiple_of(3) { gravel } else { sand },
                    stone,
                    "minecraft:river",
                )
            } else if hy <= water_y + 1 && slope < 1.1 && theme_l != "volcanic" {
                (
                    if h.is_multiple_of(4) { gravel } else { sand },
                    sandstone,
                    "minecraft:beach",
                )
            } else if theme_l == "desert" {
                if slope > 1.35 {
                    (sandstone, sandstone, "minecraft:badlands")
                } else {
                    (sand, sandstone, "minecraft:desert")
                }
            } else if theme_l == "volcanic" {
                if slope > 1.1 {
                    (blackstone, deepslate, "minecraft:basalt_deltas")
                } else {
                    (basalt, blackstone, "minecraft:basalt_deltas")
                }
            } else if hy >= snow_line && slope < 1.6 {
                (snow, stone, "minecraft:snowy_peaks")
            } else if slope > 1.30 {
                (
                    if dep < -0.2 || h.is_multiple_of(3) {
                        andesite
                    } else {
                        stone
                    },
                    deepslate,
                    "minecraft:stony_peaks",
                )
            } else if dep > 0.25 {
                (
                    if h.is_multiple_of(2) {
                        coarse_dirt
                    } else {
                        gravel
                    },
                    dirt,
                    "minecraft:meadow",
                )
            } else if theme_l == "cherry" {
                (
                    if h.is_multiple_of(6) { moss } else { grass },
                    dirt,
                    "minecraft:cherry_grove",
                )
            } else {
                (
                    if h.is_multiple_of(7) { moss } else { grass },
                    dirt,
                    if theme_l == "alpine" {
                        "minecraft:taiga"
                    } else {
                        "minecraft:plains"
                    },
                )
            };

            let col_bottom = floor_y.min(hy - 4);
            for y in col_bottom..=hy {
                let id = if y == hy {
                    top_blk
                } else if y >= hy - 3 {
                    sub_blk
                } else if y < cfg.base_y - 2 {
                    deepslate
                } else {
                    stone
                };
                w.set_id(wx, y, wz, id);
                blocks_written += 1;
            }
            if hy < water_y {
                for y in (hy + 1)..=water_y {
                    w.set_id(wx, y, wz, water);
                    blocks_written += 1;
                }
            }
            let b_id = w.get_or_insert_biome(biome_id);
            w.set_biome(wx, wz, b_id);
            mark_dirty_xz(&mut dirty, wx, wz);

            // Candidate gentle green slope for natural forest scatter
            if cfg.scatter_trees
                && theme_l != "desert"
                && theme_l != "volcanic"
                && hy > water_y + 2
                && hy < snow_line - 3
                && slope < 0.85
                && (gx % 10 == 4)
                && (gz % 10 == 4)
                && (h % 10 < 6)
            {
                let sp_kind = if theme_l == "cherry" {
                    2
                } else if theme_l == "alpine" || hy > snow_line - 14 {
                    1
                } else {
                    0
                };
                tree_spots.push((wx, hy + 1, wz, sp_kind));
            }
        }
    }

    for (tx, ty, tz, sp_kind) in tree_spots {
        let h = det_hash_2d(tx, tz, 991);
        let th = 8 + (h % 5) as i32;
        let sp = match sp_kind {
            2 => "cherry",
            1 => "alpine_spruce",
            _ => {
                if h.is_multiple_of(3) {
                    "birch"
                } else {
                    "oak"
                }
            }
        };
        place_botanical_plan_tree(w, &mut dirty, [tx, ty, tz], sp, th, h, &mut blocks_written);
        trees_planted += 1;
    }

    w.spawn = [ox + wb as i32 / 2, max_y_seen + 6, oz + db as i32 / 2];
    let tx_dirty = w.commit_tx();
    dirty.extend(tx_dirty);

    Ok((
        HeightmapImportResult {
            width_blocks: wb,
            depth_blocks: db,
            min_y: min_y_seen,
            max_y: max_y_seen,
            water_y,
            erosion_used,
            trees_planted,
            blocks_written,
            elapsed_ms: t0.elapsed().as_millis() as u64,
        },
        dirty,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::path::Path;

    #[test]
    fn test_plan_sketch_and_heightmap_png_import() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);

        // 1) Test 2D Plan Sketch -> 3D Massing + Auto AI Zone Pins + Atomic Undo!
        let gw = 16usize;
        let gh = 16usize;
        let mut cells = vec![0u8; gw * gh];
        for z in 2..14 {
            for x in 2..14 {
                cells[z * gw + x] = if x == 2 || x == 13 || z == 2 || z == 13 {
                    2 // curtain wall
                } else if (5..=10).contains(&x) && (5..=10).contains(&z) {
                    1 // central keep
                } else if z == 12 {
                    3 // moat river
                } else {
                    4 // forest courtyard
                };
            }
        }
        let req = PlanSketchRequest {
            world_id: None,
            grid_w: gw,
            grid_h: gh,
            cells,
            origin: [0, 64, 0],
            scale: 2,
            create_pins: true,
            clear_first: false,
        };
        let (res, dirty) = apply_plan_sketch_to_world(&mut w, &req).unwrap();
        assert!(res.blocks_written > 1000);
        assert!(
            res.pins_created >= 2,
            "Expected auto-generated AI zone pins!"
        );
        assert!(!dirty.is_empty());
        assert!(
            w.undo().is_some(),
            "Plan sketch must be atomically undoable!"
        );

        // 2) Test Synthetic Grayscale Mountain PNG -> 3D Terrain + Hydraulic Erosion + Trees!
        let mut img = image::GrayImage::new(32, 32);
        for y in 0..32 {
            for x in 0..32 {
                let dx = (x as f32 - 16.0) / 14.0;
                let dy = (y as f32 - 16.0) / 14.0;
                let h = (1.0 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
                img.put_pixel(x, y, image::Luma([(h * 255.0) as u8]));
            }
        }
        let mut png_bytes = Cursor::new(Vec::new());
        img.write_to(&mut png_bytes, image::ImageFormat::Png)
            .unwrap();
        let hm_cfg = HeightmapImportConfig {
            width_blocks: 48,
            depth_blocks: 48,
            base_y: 58,
            peak_height: 44,
            water_y: 64,
            erosion_drops: 1000,
            theme: "cherry".to_string(),
            scatter_trees: true,
            clear_first: true,
            ..Default::default()
        };
        let (hres, hdirty) =
            import_heightmap_png_to_world(&mut w, &png_bytes.into_inner(), &hm_cfg).unwrap();
        assert!(hres.blocks_written > 5000);
        assert!(hres.max_y > hres.water_y + 15);
        assert!(!hdirty.is_empty());
    }
}
