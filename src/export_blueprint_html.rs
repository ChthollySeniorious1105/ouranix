use base64::Engine;
use flate2::write::GzEncoder;
use flate2::Compression;
use image::codecs::png::PngEncoder;
use image::{ColorType, ImageEncoder};
use serde::Serialize;
use serde_json::json;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::export_glb::compute_material_list;
use crate::world::World;

#[derive(Debug, Clone, Serialize)]
pub struct BlueprintHtmlExportResult {
    pub path: String,
    pub filename: String,
    pub width: i32,
    pub height: i32,
    pub depth: i32,
    pub layer_count: usize,
    pub unique_blocks: usize,
    pub total_blocks: usize,
    pub file_size_bytes: u64,
    pub elapsed_ms: u64,
}

fn sanitize_stem(raw: &str) -> String {
    crate::io_guard::sanitize_safe_stem(raw, "Ouranix_Blueprint")
}

fn extract_dir_hint(spec: &str) -> (&'static str, &'static str) {
    let mut dir = "";
    let mut half = "";
    if let Some(i0) = spec.find('[') {
        let props = spec[i0 + 1..].trim_end_matches(']');
        for kv in props.split(',') {
            let mut it = kv.splitn(2, '=');
            let k = it.next().unwrap_or("").trim();
            let v = it.next().unwrap_or("").trim();
            match k {
                "facing" => {
                    dir = match v {
                        "north" => "N",
                        "south" => "S",
                        "east" => "E",
                        "west" => "W",
                        "up" => "U",
                        "down" => "D",
                        _ => "",
                    };
                }
                "axis" => {
                    if dir.is_empty() {
                        dir = match v {
                            "x" => "X",
                            "z" => "Z",
                            "y" => "Y",
                            _ => "",
                        };
                    }
                }
                "half" | "type" => {
                    half = match v {
                        "top" => "top",
                        "bottom" => "bot",
                        "double" => "dbl",
                        _ => half,
                    };
                }
                _ => {}
            }
        }
    }
    (dir, half)
}

/// Slice a crisp 16x16 top-face PNG sprite directly from the World's live active atlas (supports HD Resource Packs & Mods!).
fn encode_tile_sprite_b64(world: &World, tile_idx: u16) -> String {
    let tpx = world.palette.tile_px.max(16);
    let cols = world.palette.grid_cols.max(1);
    let apx = world.palette.atlas_px;
    let raw = world.palette.atlas_rgba.as_slice();
    let tx = (tile_idx as u32) % cols;
    let ty = (tile_idx as u32) / cols;

    let mut tile16 = [0u8; 16 * 16 * 4];
    for py in 0..16u32 {
        let sy = ((py * tpx) / 16).min(tpx - 1);
        for px in 0..16u32 {
            let sx = ((px * tpx) / 16).min(tpx - 1);
            let ax = tx * tpx + sx;
            let ay = ty * tpx + sy;
            let si = ((ay * apx + ax) * 4) as usize;
            let di = ((py * 16 + px) * 4) as usize;
            if si + 4 <= raw.len() {
                tile16[di..di + 4].copy_from_slice(&raw[si..si + 4]);
            }
        }
    }
    let mut png = Vec::with_capacity(256);
    let enc = PngEncoder::new(&mut png);
    let _ = enc.write_image(&tile16, 16, 16, ColorType::Rgba8.into());
    base64::engine::general_purpose::STANDARD.encode(&png)
}

/// Export a 100% offline, zero-CDN, Lego-style Interactive Layer-by-Layer Build Blueprint Manual (`.html`)!
pub fn export_blueprint_html(
    world: &World,
    exports_dir: &Path,
    name: Option<&str>,
    bounds: Option<[i32; 6]>,
) -> Result<BlueprintHtmlExportResult, String> {
    let t0 = Instant::now();
    fs::create_dir_all(exports_dir).map_err(|e| format!("创建导出目录失败: {}", e))?;

    let info = world.info();
    let wb = info
        .bounds
        .ok_or_else(|| "当前世界为空，无法导出逐层建造说明书！".to_string())?;

    let (x0, y0, z0, x1, y1, z1) = if let Some(b) = bounds {
        (
            b[0].min(b[3]),
            b[1].min(b[4]),
            b[2].min(b[5]),
            b[0].max(b[3]),
            b[1].max(b[4]),
            b[2].max(b[5]),
        )
    } else {
        (wb.min_x, wb.min_y, wb.min_z, wb.max_x, wb.max_y, wb.max_z)
    };

    let w = (x1 - x0 + 1).max(1);
    let h = (y1 - y0 + 1).max(1);
    let d = (z1 - z0 + 1).max(1);
    if (w as i64) * (d as i64) > 512 * 512 {
        return Err(format!(
            "单层水平范围过大 ({}×{}，超过 512×512 格)，请先使用 3D 选区框选目标建筑再导出逐层说明书！",
            w, d
        ));
    }

    // Build compact local palette (index 0 = air, 1..N = unique non-air blockstates)
    let mut id_to_local: HashMap<u16, u16> = HashMap::new();
    let mut local_palette: Vec<serde_json::Value> = vec![json!({"id":"air","base":"air","props":"","dir":"","half":"","rgb":[0,0,0],"spr":""})];
    let mut layers_json: Vec<serde_json::Value> = Vec::new();
    let mut total_blocks = 0usize;

    let layer_cells = (w as usize) * (d as usize);
    for y in y0..=y1 {
        let mut rle: Vec<u32> = Vec::new();
        let mut layer_counts: BTreeMap<u16, usize> = BTreeMap::new();
        let mut cur_val: u16 = 0;
        let mut cur_run: u32 = 0;
        let mut layer_non_air = 0usize;

        for z in z0..=z1 {
            for x in x0..=x1 {
                let bid = world.get_id(x, y, z);
                let lidx = if bid == 0 {
                    0u16
                } else {
                    layer_non_air += 1;
                    total_blocks += 1;
                    let idx = *id_to_local.entry(bid).or_insert_with(|| {
                        let new_i = local_palette.len() as u16;
                        let vis = &world.palette.id_to_vis[bid as usize];
                        let full = &vis.full_spec;
                        let base_short = full
                            .split('[')
                            .next()
                            .unwrap_or(full)
                            .strip_prefix("minecraft:")
                            .unwrap_or(full.split('[').next().unwrap_or(full));
                        let props = full
                            .find('[')
                            .map(|i| full[i + 1..].trim_end_matches(']'))
                            .unwrap_or("");
                        let (dir, half) = extract_dir_hint(full);
                        let spr = encode_tile_sprite_b64(world, vis.top_tile);
                        local_palette.push(json!({
                            "id": full,
                            "base": base_short,
                            "props": props,
                            "dir": dir,
                            "half": half,
                            "rgb": [vis.rgb[0], vis.rgb[1], vis.rgb[2]],
                            "spr": spr,
                        }));
                        new_i
                    });
                    *layer_counts.entry(idx).or_insert(0) += 1;
                    idx
                };

                if cur_run == 0 {
                    cur_val = lidx;
                    cur_run = 1;
                } else if lidx == cur_val {
                    cur_run += 1;
                } else {
                    rle.push(cur_val as u32);
                    rle.push(cur_run);
                    cur_val = lidx;
                    cur_run = 1;
                }
            }
        }
        if cur_run > 0 {
            rle.push(cur_val as u32);
            rle.push(cur_run);
        }
        if layer_non_air > 0 {
            debug_assert_eq!(
                rle.as_chunks::<2>().0.iter().map(|c| c[1] as usize).sum::<usize>(),
                layer_cells
            );
            let mut mats: Vec<(u16, usize)> = layer_counts.into_iter().collect();
            mats.sort_by_key(|b| std::cmp::Reverse(b.1));
            layers_json.push(json!({
                "y": y,
                "count": layer_non_air,
                "rle": rle,
                "mats": mats,
            }));
        }
    }

    if layers_json.is_empty() {
        return Err("选区内没有任何非空气方块，无法导出逐层建造说明书！".to_string());
    }

    let bom = compute_material_list(world, Some([x0, y0, z0, x1, y1, z1]));
    let bom_rows: Vec<serde_json::Value> = bom
        .items
        .iter()
        .take(200)
        .map(|it| {
            let st_str = if it.total_stacks > 0 {
                if it.remainder > 0 {
                    format!("{}组+{}", it.total_stacks, it.remainder)
                } else {
                    format!("{}组", it.total_stacks)
                }
            } else {
                format!("{}个", it.count)
            };
            json!({
                "item": it.item_id,
                "count": it.count,
                "stacks": st_str,
                "shulkers": format!("{:.2}", it.shulker_exact),
                "modded": it.is_modded,
            })
        })
        .collect();

    let title_raw = name
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or(&world.name);
    let title_safe = crate::io_guard::escape_html_strict(title_raw);

    let payload = json!({
        "title": title_raw,
        "mc_version": world.mc_version.as_str(),
        "origin": [x0, y0, z0],
        "size": [w, h, d],
        "total_blocks": total_blocks,
        "bom_total_items": bom.total_items,
        "bom_total_shulkers": bom.total_shulker_boxes.to_string(),
        "bom": bom_rows,
        "palette": local_palette,
        "layers": layers_json,
    });
    let payload_bytes = serde_json::to_vec(&payload).map_err(|e| format!("序列化蓝图数据失败: {}", e))?;
    let mut gz = GzEncoder::new(Vec::with_capacity(payload_bytes.len() / 4), Compression::best());
    gz.write_all(&payload_bytes)
        .map_err(|e| format!("压缩蓝图数据失败: {}", e))?;
    let gz_bytes = gz.finish().map_err(|e| format!("完成压缩失败: {}", e))?;
    let gz_b64 = base64::engine::general_purpose::STANDARD.encode(&gz_bytes);

    // Replace all fixed/Base64 tokens BEFORE user-controlled `__TITLE__` so a build titled
    // e.g. "__DATA_GZ_B64__" can never trigger secondary template substitution.
    // Note: `gz_b64` is pure Base64 ([A-Za-z0-9+/=]) so `<script>` breakout is structurally impossible.
    let html = BLUEPRINT_HTML_TEMPLATE
        .replace("__DATA_GZ_B64__", &gz_b64)
        .replace("__MC_VER__", world.mc_version.as_str())
        .replace("__DIMS__", &format!("{} × {} × {}", w, h, d))
        .replace("__BLOCKS__", &total_blocks.to_string())
        .replace("__LAYERS__", &layers_json.len().to_string())
        .replace("__TITLE__", &title_safe);

    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let stem = sanitize_stem(title_raw);
    let filename = format!("{}_BuildManual_{}.html", stem, ts);
    let out_path = exports_dir.join(&filename);
    crate::projects::write_file_atomic(&out_path, html.as_bytes(), false)
        .map_err(|e| format!("原子写入逐层建造说明书失败: {}", e))?;
    let file_size = fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);

    Ok(BlueprintHtmlExportResult {
        path: out_path.to_string_lossy().to_string(),
        filename,
        width: w,
        height: h,
        depth: d,
        layer_count: layers_json.len(),
        unique_blocks: local_palette.len().saturating_sub(1),
        total_blocks,
        file_size_bytes: file_size,
        elapsed_ms: t0.elapsed().as_millis() as u64,
    })
}

const BLUEPRINT_HTML_TEMPLATE: &str = r##"<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1,user-scalable=no"/>
<title>__TITLE__ — 乐高式逐层建造说明书 · Ouranix Pro</title>
<style>
  :root {
    color-scheme: dark;
    --bg: #0b0f18;
    --panel: rgba(15, 21, 34, 0.94);
    --stroke: rgba(255, 255, 255, 0.11);
    --stroke-hi: rgba(56, 189, 248, 0.45);
    --ink: #f1f5f9;
    --ink2: #94a3b8;
    --accent: #38bdf8;
    --gold: #fbbf24;
    --ok: #34d399;
    --mono: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    --sans: -apple-system, BlinkMacSystemFont, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif;
  }
  * { box-sizing: border-box; margin: 0; padding: 0; }
  html, body { width: 100%; height: 100%; overflow: hidden; background: var(--bg); color: var(--ink); font-family: var(--sans); }
  .app { display: flex; flex-direction: column; width: 100vw; height: 100vh; }
  .header {
    display: flex; align-items: center; justify-content: space-between; gap: 10px; flex-wrap: wrap;
    padding: 10px 16px; background: var(--panel); border-bottom: 1px solid var(--stroke); z-index: 20;
  }
  .title-box { display: flex; flex-direction: column; gap: 2px; }
  .title-box h1 { font-size: 15px; font-weight: 700; display: flex; align-items: center; gap: 8px; }
  .badge { font-size: 10px; padding: 2px 7px; border-radius: 999px; background: linear-gradient(135deg,#0ea5e9,#8b5cf6); color: #fff; font-family: var(--mono); }
  .sub { font-size: 11px; color: var(--ink2); font-family: var(--mono); }
  .stepper { display: flex; align-items: center; gap: 8px; flex: 1; max-width: 520px; min-width: 240px; }
  .stepper input[type=range] { flex: 1; accent-color: var(--accent); cursor: pointer; }
  .layer-pill {
    font-family: var(--mono); font-size: 12px; font-weight: 700; color: var(--gold);
    background: rgba(251, 191, 36, 0.12); border: 1px solid rgba(251, 191, 36, 0.35);
    padding: 4px 10px; border-radius: 9px; white-space: nowrap;
  }
  .btn {
    border: 1px solid var(--stroke); background: rgba(255,255,255,0.06); color: var(--ink);
    padding: 5px 10px; border-radius: 8px; font-size: 12px; cursor: pointer; transition: all 0.12s; white-space: nowrap;
  }
  .btn:hover { background: rgba(255,255,255,0.14); }
  .btn.active { background: rgba(56,189,248,0.22); border-color: var(--stroke-hi); color: #e0f2fe; }
  .tools { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
  .main { flex: 1; display: flex; min-height: 0; position: relative; }
  .stage { flex: 1; position: relative; overflow: hidden; background: radial-gradient(circle at 50% 40%, #131c2e 0%, #090d15 100%); }
  #bpCanvas { width: 100%; height: 100%; display: block; cursor: grab; touch-action: none; }
  #bpCanvas:active { cursor: grabbing; }
  .inspector {
    position: absolute; left: 14px; bottom: 14px; z-index: 15;
    padding: 8px 13px; border-radius: 12px; background: rgba(10, 14, 24, 0.92);
    border: 1px solid var(--stroke); backdrop-filter: blur(14px);
    display: flex; align-items: center; gap: 10px; font-size: 12px; pointer-events: none;
    max-width: calc(100% - 28px);
  }
  .insp-spr { width: 28px; height: 28px; border-radius: 6px; image-rendering: pixelated; border: 1px solid rgba(255,255,255,0.16); background: #0f172a; flex-shrink: 0; }
  .insp-meta { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .insp-name { font-weight: 700; color: #f8fafc; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .insp-coord { font-family: var(--mono); font-size: 11px; color: #7dd3fc; }
  .watermark {
    position: absolute; right: 14px; bottom: 14px; z-index: 15;
    padding: 6px 12px; border-radius: 999px; background: rgba(10,14,24,0.84);
    border: 1px solid rgba(251,191,36,0.32); font-size: 11px; color: #e2e8f0;
    display: flex; align-items: center; gap: 6px; pointer-events: none;
  }
  .watermark b { color: #fde68a; }
  .sidebar {
    width: 316px; background: var(--panel); border-left: 1px solid var(--stroke);
    display: flex; flex-direction: column; min-height: 0; z-index: 18;
  }
  .side-tabs { display: grid; grid-template-columns: 1fr 1fr; gap: 6px; padding: 10px 10px 6px; }
  .side-tab {
    border: 1px solid var(--stroke); background: rgba(255,255,255,0.04); color: var(--ink2);
    padding: 6px; border-radius: 8px; font-size: 12px; font-weight: 600; cursor: pointer;
  }
  .side-tab.active { background: rgba(56,189,248,0.20); border-color: var(--stroke-hi); color: #e0f2fe; }
  .side-summary { padding: 4px 12px 8px; font-size: 11px; color: var(--ink2); font-family: var(--mono); border-bottom: 1px solid var(--stroke); }
  .mat-list { flex: 1; overflow-y: auto; padding: 8px; display: flex; flex-direction: column; gap: 5px; }
  .mat-row {
    display: flex; align-items: center; gap: 8px; padding: 6px 8px; border-radius: 9px;
    background: rgba(255,255,255,0.035); border: 1px solid rgba(255,255,255,0.06);
    cursor: pointer; transition: all 0.12s; font-size: 11.5px;
  }
  .mat-row:hover { background: rgba(255,255,255,0.08); }
  .mat-row.hl { background: rgba(251,191,36,0.16); border-color: rgba(251,191,36,0.65); }
  .mat-row.done { opacity: 0.45; }
  .mat-row.done .mat-lbl { text-decoration: line-through; }
  .mat-spr { width: 22px; height: 22px; border-radius: 4px; image-rendering: pixelated; flex-shrink: 0; background: #0f172a; }
  .mat-info { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .mat-lbl { font-weight: 600; color: var(--ink); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .mat-prop { font-size: 10px; color: var(--ink2); font-family: var(--mono); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .mat-cnt { font-family: var(--mono); font-size: 11px; font-weight: 700; color: #7dd3fc; white-space: nowrap; }
  @media (max-width: 820px) {
    .main { flex-direction: column; }
    .sidebar { width: 100%; height: 38vh; border-left: none; border-top: 1px solid var(--stroke); }
    .watermark { display: none; }
  }
</style>
</head>
<body>
<div class="app">
  <header class="header">
    <div class="title-box">
      <h1>🧱 __TITLE__ <span class="badge">MC __MC_VER__</span></h1>
      <div class="sub">尺寸 __DIMS__ · 总计 __BLOCKS__ 方块 · __LAYERS__ 层施工蓝图（100% 离线）</div>
    </div>
    <div class="stepper">
      <button class="btn" id="btnPrev" title="上一层 (← / ↓)">◀</button>
      <input type="range" id="layerSlider" min="0" max="0" value="0"/>
      <button class="btn" id="btnNext" title="下一层 (→ / ↑)">▶</button>
      <span class="layer-pill" id="layerPill">Layer 1 / 1 · Y=0</span>
    </div>
    <div class="tools">
      <button class="btn active" id="btnGhost">👻 叠显下层</button>
      <button class="btn active" id="btnGrid">📐 网格标尺</button>
      <button class="btn active" id="btnArrows">🧭 朝向</button>
      <button class="btn" id="btnFit">🎯 适配</button>
    </div>
  </header>
  <div class="main">
    <div class="stage">
      <canvas id="bpCanvas"></canvas>
      <div class="inspector" id="inspBox">
        <img class="insp-spr" id="inspSpr" alt="" style="display:none;"/>
        <div class="insp-meta">
          <div class="insp-name" id="inspName">悬停或点击任意方块查看精确坐标与朝向</div>
          <div class="insp-coord" id="inspCoord">滚轮缩放 · 拖拽平移 · ←/→ 切换层高 · 点击右侧材料高亮定位</div>
        </div>
      </div>
      <div class="watermark">◆ Built with <b>Ouranix Pro</b></div>
    </div>
    <aside class="sidebar">
      <div class="side-tabs">
        <button class="side-tab active" id="tabLayer">本层材料清单</button>
        <button class="side-tab" id="tabBom">全建筑总 BOM</button>
      </div>
      <div class="side-summary" id="sideSummary">正在解压蓝图数据...</div>
      <div class="mat-list" id="matList"></div>
    </aside>
  </div>
</div>

<script>
const GZ_B64 = "__DATA_GZ_B64__";
let BP = null;
let curLayerIdx = 0;
let showGhost = true;
let showGrid = true;
let showArrows = true;
let sideTab = 'layer';
let highlightPalIdx = 0;
let sprites = [];
let decodedCache = new Map();

// Pan & zoom state
let cellPx = 22;
let panX = 48;
let panY = 48;
let dragging = false;
let dragStart = [0, 0];
let panStart = [0, 0];

const canvas = document.getElementById('bpCanvas');
const ctx = canvas.getContext('2d');

async function gunzipJson(b64) {
  const binStr = atob(b64);
  const bytes = new Uint8Array(binStr.length);
  for (let i = 0; i < binStr.length; i++) bytes[i] = binStr.charCodeAt(i);
  const ds = new DecompressionStream('gzip');
  const stream = new Response(new Blob([bytes]).stream().pipeThrough(ds));
  return await stream.json();
}

function getLayerGrid(idx) {
  if (idx < 0 || idx >= BP.layers.length) return null;
  if (decodedCache.has(idx)) return decodedCache.get(idx);
  const [w, , d] = BP.size;
  const grid = new Uint16Array(w * d);
  const rle = BP.layers[idx].rle;
  let ptr = 0;
  for (let i = 0; i < rle.length; i += 2) {
    const val = rle[i];
    const run = rle[i + 1];
    if (val !== 0) grid.fill(val, ptr, ptr + run);
    ptr += run;
  }
  if (decodedCache.size > 16) decodedCache.delete(decodedCache.keys().next().value);
  decodedCache.set(idx, grid);
  return grid;
}

function fitView() {
  if (!BP) return;
  const rect = canvas.getBoundingClientRect();
  const [w, , d] = BP.size;
  const pad = 64;
  cellPx = Math.max(6, Math.min(44, Math.floor(Math.min((rect.width - pad * 2) / w, (rect.height - pad * 2) / d))));
  panX = Math.floor((rect.width - w * cellPx) / 2);
  panY = Math.floor((rect.height - d * cellPx) / 2);
  draw();
}

function drawArrow(cx, cy, r, dir) {
  ctx.fillStyle = 'rgba(255,255,255,0.92)';
  ctx.strokeStyle = 'rgba(0,0,0,0.75)';
  ctx.lineWidth = 1.4;
  ctx.beginPath();
  if (dir === 'N') { ctx.moveTo(cx, cy - r); ctx.lineTo(cx - r * 0.72, cy + r * 0.6); ctx.lineTo(cx + r * 0.72, cy + r * 0.6); }
  else if (dir === 'S') { ctx.moveTo(cx, cy + r); ctx.lineTo(cx - r * 0.72, cy - r * 0.6); ctx.lineTo(cx + r * 0.72, cy - r * 0.6); }
  else if (dir === 'E') { ctx.moveTo(cx + r, cy); ctx.lineTo(cx - r * 0.6, cy - r * 0.72); ctx.lineTo(cx - r * 0.6, cy + r * 0.72); }
  else if (dir === 'W') { ctx.moveTo(cx - r, cy); ctx.lineTo(cx + r * 0.6, cy - r * 0.72); ctx.lineTo(cx + r * 0.6, cy + r * 0.72); }
  else return;
  ctx.closePath();
  ctx.fill();
  ctx.stroke();
}

function draw() {
  if (!BP) return;
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const rect = canvas.getBoundingClientRect();
  if (canvas.width !== Math.round(rect.width * dpr) || canvas.height !== Math.round(rect.height * dpr)) {
    canvas.width = Math.round(rect.width * dpr);
    canvas.height = Math.round(rect.height * dpr);
  }
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, rect.width, rect.height);
  ctx.imageSmoothingEnabled = false;

  const [w, , d] = BP.size;
  const [ox, , oz] = BP.origin;
  const grid = getLayerGrid(curLayerIdx);
  const prevGrid = showGhost && curLayerIdx > 0 ? getLayerGrid(curLayerIdx - 1) : null;

  // Blueprint plate backdrop
  ctx.fillStyle = 'rgba(12, 18, 30, 0.86)';
  ctx.fillRect(panX, panY, w * cellPx, d * cellPx);

  // Compute visible cell range for silky 120fps even on large plans
  const xStart = Math.max(0, Math.floor(-panX / cellPx));
  const xEnd = Math.min(w - 1, Math.ceil((rect.width - panX) / cellPx));
  const zStart = Math.max(0, Math.floor(-panY / cellPx));
  const zEnd = Math.min(d - 1, Math.ceil((rect.height - panY) / cellPx));

  // 1. Optional Ghost Previous Layer (Lego-style alignment guide!)
  if (prevGrid) {
    ctx.save();
    ctx.globalAlpha = 0.28;
    for (let z = zStart; z <= zEnd; z++) {
      const py = panY + z * cellPx;
      for (let x = xStart; x <= xEnd; x++) {
        const pid = prevGrid[z * w + x];
        if (!pid) continue;
        const px = panX + x * cellPx;
        const img = sprites[pid];
        if (img && img.complete && img.naturalWidth > 0) {
          ctx.drawImage(img, px, py, cellPx, cellPx);
        } else {
          const rgb = BP.palette[pid].rgb;
          ctx.fillStyle = `rgb(${rgb[0]},${rgb[1]},${rgb[2]})`;
          ctx.fillRect(px, py, cellPx, cellPx);
        }
      }
    }
    ctx.restore();
  }

  // 2. Active Layer Blocks
  for (let z = zStart; z <= zEnd; z++) {
    const py = panY + z * cellPx;
    for (let x = xStart; x <= xEnd; x++) {
      const pid = grid[z * w + x];
      if (!pid) continue;
      const px = panX + x * cellPx;
      const entry = BP.palette[pid];
      const img = sprites[pid];
      const dimmed = highlightPalIdx > 0 && pid !== highlightPalIdx;
      ctx.globalAlpha = dimmed ? 0.24 : 1.0;
      if (img && img.complete && img.naturalWidth > 0) {
        ctx.drawImage(img, px, py, cellPx, cellPx);
      } else {
        ctx.fillStyle = `rgb(${entry.rgb[0]},${entry.rgb[1]},${entry.rgb[2]})`;
        ctx.fillRect(px, py, cellPx, cellPx);
      }
      if (highlightPalIdx > 0 && pid === highlightPalIdx) {
        ctx.strokeStyle = '#fbbf24';
        ctx.lineWidth = 2;
        ctx.strokeRect(px + 1, py + 1, cellPx - 2, cellPx - 2);
      }
      if (showArrows && cellPx >= 15 && entry.dir) {
        drawArrow(px + cellPx * 0.5, py + cellPx * 0.5, cellPx * 0.24, entry.dir);
      }
      if (showArrows && cellPx >= 20 && entry.half === 'top') {
        ctx.fillStyle = 'rgba(56,189,248,0.85)';
        ctx.fillRect(px + 2, py + 2, cellPx - 4, 2.5);
      }
    }
  }
  ctx.globalAlpha = 1.0;

  // 3. CAD Grid & 5-block Rulers
  if (showGrid && cellPx >= 8) {
    ctx.beginPath();
    for (let x = xStart; x <= xEnd + 1; x++) {
      const lx = panX + x * cellPx + 0.5;
      ctx.moveTo(lx, panY + zStart * cellPx);
      ctx.lineTo(lx, panY + (zEnd + 1) * cellPx);
    }
    for (let z = zStart; z <= zEnd + 1; z++) {
      const ly = panY + z * cellPx + 0.5;
      ctx.moveTo(panX + xStart * cellPx, ly);
      ctx.lineTo(panX + (xEnd + 1) * cellPx, ly);
    }
    ctx.strokeStyle = 'rgba(255,255,255,0.08)';
    ctx.lineWidth = 1;
    ctx.stroke();

    // 5-block major lines + coordinate ticks
    ctx.beginPath();
    for (let x = 0; x <= w; x += 5) {
      const lx = panX + x * cellPx + 0.5;
      ctx.moveTo(lx, panY); ctx.lineTo(lx, panY + d * cellPx);
    }
    for (let z = 0; z <= d; z += 5) {
      const ly = panY + z * cellPx + 0.5;
      ctx.moveTo(panX, ly); ctx.lineTo(panX + w * cellPx, ly);
    }
    ctx.strokeStyle = 'rgba(56, 189, 248, 0.26)';
    ctx.lineWidth = 1.2;
    ctx.stroke();

    ctx.fillStyle = '#94a3b8';
    ctx.font = '10px ui-monospace, monospace';
    ctx.textAlign = 'center';
    for (let x = 0; x < w; x += 5) {
      ctx.fillText(String(ox + x), panX + (x + 0.5) * cellPx, panY - 6);
    }
    ctx.textAlign = 'right';
    for (let z = 0; z < d; z += 5) {
      ctx.fillText(String(oz + z), panX - 6, panY + (z + 0.5) * cellPx + 3);
    }
  }
  ctx.strokeStyle = 'rgba(56, 189, 248, 0.55)';
  ctx.lineWidth = 1.5;
  ctx.strokeRect(panX, panY, w * cellPx, d * cellPx);
}

function fmtStacks(n) {
  const s = Math.floor(n / 64), r = n % 64;
  return s > 0 ? (r > 0 ? `${n} (${s}组+${r})` : `${n} (${s}组)`) : `${n}`;
}

function doneKey(layerY, palIdx) {
  return `ouranix_bp_${BP.title}_${layerY}_${palIdx}`;
}

function escHtml(s) {
  return String(s ?? '').replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;').replace(/'/g, '&#39;');
}

function renderSidebar() {
  const list = document.getElementById('matList');
  const sum = document.getElementById('sideSummary');
  list.innerHTML = '';
  if (sideTab === 'layer') {
    const L = BP.layers[curLayerIdx];
    sum.innerText = `第 ${curLayerIdx + 1}/${BP.layers.length} 层 (Y=${L.y}) · 本层共 ${L.count} 方块 · ${L.mats.length} 种`;
    for (const [pid, cnt] of L.mats) {
      const e = BP.palette[pid];
      const key = doneKey(L.y, pid);
      const isDone = localStorage.getItem(key) === '1';
      const row = document.createElement('div');
      row.className = 'mat-row' + (highlightPalIdx === pid ? ' hl' : '') + (isDone ? ' done' : '');
      row.innerHTML = `
        <input type="checkbox" ${isDone ? 'checked' : ''} title="标记已搭完" />
        <img class="mat-spr" src="data:image/png;base64,${escHtml(e.spr)}" alt=""/>
        <div class="mat-info">
          <div class="mat-lbl">${escHtml(e.base)}</div>
          <div class="mat-prop">${escHtml(e.props || '标准方块')}</div>
        </div>
        <span class="mat-cnt">${escHtml(fmtStacks(cnt))}</span>
      `;
      row.querySelector('input').addEventListener('click', (ev) => {
        ev.stopPropagation();
        if (ev.target.checked) localStorage.setItem(key, '1');
        else localStorage.removeItem(key);
        row.classList.toggle('done', ev.target.checked);
      });
      row.addEventListener('click', () => {
        highlightPalIdx = highlightPalIdx === pid ? 0 : pid;
        renderSidebar();
        draw();
      });
      list.appendChild(row);
    }
  } else {
    sum.innerText = `全建筑共 ${BP.bom_total_items.toLocaleString()} 生存物品 · 约 ${BP.bom_total_shulkers} 潜影盒`;
    for (const it of BP.bom) {
      const row = document.createElement('div');
      row.className = 'mat-row';
      row.innerHTML = `
        <div class="mat-info">
          <div class="mat-lbl">${escHtml(it.item)}</div>
          <div class="mat-prop">${escHtml(it.stacks)} · ${escHtml(it.shulkers)} 潜影盒</div>
        </div>
        <span class="mat-cnt">${escHtml(it.count.toLocaleString())}</span>
      `;
      list.appendChild(row);
    }
  }
}

function setLayer(idx) {
  curLayerIdx = Math.max(0, Math.min(BP.layers.length - 1, idx));
  highlightPalIdx = 0;
  const L = BP.layers[curLayerIdx];
  document.getElementById('layerSlider').value = String(curLayerIdx);
  document.getElementById('layerPill').innerText = `Layer ${curLayerIdx + 1} / ${BP.layers.length} · Y=${L.y}`;
  renderSidebar();
  draw();
}

function inspectAt(clientX, clientY) {
  if (!BP) return;
  const rect = canvas.getBoundingClientRect();
  const gx = Math.floor((clientX - rect.left - panX) / cellPx);
  const gz = Math.floor((clientY - rect.top - panY) / cellPx);
  const [w, , d] = BP.size;
  const [ox, oy, oz] = BP.origin;
  const L = BP.layers[curLayerIdx];
  const spr = document.getElementById('inspSpr');
  const nm = document.getElementById('inspName');
  const co = document.getElementById('inspCoord');
  if (gx < 0 || gz < 0 || gx >= w || gz >= d) return;
  const pid = getLayerGrid(curLayerIdx)[gz * w + gx];
  if (!pid) {
    spr.style.display = 'none';
    nm.innerText = '空气 (Air)';
    co.innerText = `世界 (${ox + gx}, ${L.y}, ${oz + gz}) · 相对 (+${gx}, +${L.y - oy}, +${gz})`;
    return;
  }
  const e = BP.palette[pid];
  spr.src = `data:image/png;base64,${e.spr}`;
  spr.style.display = 'block';
  nm.innerText = e.props ? `${e.base} [${e.props}]` : e.base;
  co.innerText = `世界 (${ox + gx}, ${L.y}, ${oz + gz}) · 相对 (+${gx}, +${L.y - oy}, +${gz})`;
}

(async () => {
  BP = await gunzipJson(GZ_B64);
  sprites = BP.palette.map((p, i) => {
    if (i === 0 || !p.spr) return null;
    const im = new Image();
    im.onload = () => draw();
    im.src = 'data:image/png;base64,' + p.spr;
    return im;
  });
  const sl = document.getElementById('layerSlider');
  sl.max = String(Math.max(0, BP.layers.length - 1));
  sl.addEventListener('input', () => setLayer(Number(sl.value)));
  document.getElementById('btnPrev').onclick = () => setLayer(curLayerIdx - 1);
  document.getElementById('btnNext').onclick = () => setLayer(curLayerIdx + 1);
  document.getElementById('btnGhost').onclick = (e) => { showGhost = !showGhost; e.target.classList.toggle('active', showGhost); draw(); };
  document.getElementById('btnGrid').onclick = (e) => { showGrid = !showGrid; e.target.classList.toggle('active', showGrid); draw(); };
  document.getElementById('btnArrows').onclick = (e) => { showArrows = !showArrows; e.target.classList.toggle('active', showArrows); draw(); };
  document.getElementById('btnFit').onclick = fitView;
  document.getElementById('tabLayer').onclick = () => { sideTab = 'layer'; document.getElementById('tabLayer').classList.add('active'); document.getElementById('tabBom').classList.remove('active'); renderSidebar(); };
  document.getElementById('tabBom').onclick = () => { sideTab = 'bom'; document.getElementById('tabBom').classList.add('active'); document.getElementById('tabLayer').classList.remove('active'); renderSidebar(); };

  window.addEventListener('keydown', (e) => {
    if (e.key === 'ArrowRight' || e.key === 'ArrowUp') { e.preventDefault(); setLayer(curLayerIdx + 1); }
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowDown') { e.preventDefault(); setLayer(curLayerIdx - 1); }
  });
  canvas.addEventListener('pointerdown', (e) => {
    dragging = true;
    dragStart = [e.clientX, e.clientY];
    panStart = [panX, panY];
    canvas.setPointerCapture(e.pointerId);
    inspectAt(e.clientX, e.clientY);
  });
  canvas.addEventListener('pointermove', (e) => {
    if (dragging) {
      panX = panStart[0] + (e.clientX - dragStart[0]);
      panY = panStart[1] + (e.clientY - dragStart[1]);
      draw();
    } else {
      inspectAt(e.clientX, e.clientY);
    }
  });
  canvas.addEventListener('pointerup', () => { dragging = false; });
  canvas.addEventListener('wheel', (e) => {
    e.preventDefault();
    const rect = canvas.getBoundingClientRect();
    const mx = e.clientX - rect.left, my = e.clientY - rect.top;
    const oldCell = cellPx;
    cellPx = Math.max(5, Math.min(64, cellPx * (e.deltaY < 0 ? 1.15 : 0.87)));
    const scale = cellPx / oldCell;
    panX = mx - (mx - panX) * scale;
    panY = my - (my - panY) * scale;
    draw();
  }, { passive: false });
  window.addEventListener('resize', draw);

  setLayer(0);
  fitView();
})();
</script>
</body>
</html>
"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_single_file_blueprint_html_export() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        w.name = "LegoTower".to_string();
        let sb = w.palette.get_or_insert("stone_bricks");
        let st = w.palette.get_or_insert("oak_stairs[facing=north,half=bottom]");
        let lt = w.palette.get_or_insert("lantern");
        for x in 0..4 {
            for z in 0..4 {
                w.set_id(x, 64, z, sb);
            }
        }
        w.set_id(1, 65, 1, st);
        w.set_id(2, 66, 2, lt);

        let tmp = std::env::temp_dir().join("ouranix_test_blueprint_html");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let res = export_blueprint_html(&w, &tmp, Some("LegoTower"), None).unwrap();
        assert_eq!(res.layer_count, 3);
        assert_eq!(res.total_blocks, 18);
        assert_eq!(res.unique_blocks, 3);
        assert!(res.filename.ends_with(".html"));
        let html = fs::read_to_string(&res.path).unwrap();
        assert!(html.contains("DecompressionStream('gzip')"));
        assert!(html.contains("Built with <b>Ouranix Pro</b>"));
        assert!(!html.contains("cdn.jsdelivr.net"));
        assert!(!html.contains("https://"));

        // Adversarial XSS payload + placeholder-collision token in title MUST be strictly escaped & never double-replaced!
        let xss = export_blueprint_html(&w, &tmp, Some("<img src=x onerror='alert(1)'>__DATA_GZ_B64__"), None).unwrap();
        let xhtml = fs::read_to_string(&xss.path).unwrap();
        assert!(!xhtml.contains("<img src=x onerror='alert(1)'>"));
        assert!(xhtml.contains("&lt;img src=x onerror=&#39;alert(1)&#39;&gt;__DATA_GZ_B64__"));
        assert!(xhtml.contains("escHtml(e.base)") && xhtml.contains("escHtml(it.item)"));

        let _ = fs::remove_dir_all(&tmp);
    }
}
