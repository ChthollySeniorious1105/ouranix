use base64::Engine;
use flate2::Compression;
use flate2::write::GzEncoder;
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
    let mut local_palette: Vec<serde_json::Value> =
        vec![json!({"id":"air","base":"air","props":"","dir":"","half":"","rgb":[0,0,0],"spr":""})];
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
                rle.as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| c[1] as usize)
                    .sum::<usize>(),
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
    let payload_bytes =
        serde_json::to_vec(&payload).map_err(|e| format!("序列化蓝图数据失败: {}", e))?;
    let mut gz = GzEncoder::new(
        Vec::with_capacity(payload_bytes.len() / 4),
        Compression::best(),
    );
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
  .layer-done-lbl {
    display: inline-flex; align-items: center; gap: 5px; font-size: 11.5px; color: var(--ok);
    background: rgba(52, 211, 153, 0.10); border: 1px solid rgba(52, 211, 153, 0.32);
    padding: 4px 9px; border-radius: 8px; cursor: pointer; white-space: nowrap; user-select: none;
  }
  .layer-done-lbl input { accent-color: var(--ok); cursor: pointer; }
  .progress-wrap {
    padding: 7px 12px; border-bottom: 1px solid var(--stroke); background: rgba(255,255,255,0.02);
    display: flex; flex-direction: column; gap: 5px;
  }
  .progress-top { display: flex; justify-content: space-between; align-items: center; font-size: 11px; color: var(--ink2); font-family: var(--mono); }
  .progress-bar { width: 100%; height: 6px; border-radius: 999px; background: rgba(255,255,255,0.08); overflow: hidden; }
  .progress-fill { height: 100%; background: linear-gradient(90deg, #34d399, #38bdf8); width: 0%; transition: width 0.2s ease; }
  .filter-bar { display: flex; gap: 6px; padding: 6px 10px; border-bottom: 1px solid var(--stroke); align-items: center; }
  .filter-bar select {
    flex: 1; min-width: 0; background: rgba(255,255,255,0.06); color: var(--ink);
    border: 1px solid var(--stroke); border-radius: 7px; padding: 4px 7px; font-size: 11.5px; font-family: var(--mono);
  }
  .filter-bar select option { background: #0f172a; color: #f1f5f9; }
  .btn-mini { padding: 3px 7px; font-size: 11px; border-radius: 6px; }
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
      <label class="layer-done-lbl" title="勾选标记本层已搭完（自动持久化到 localStorage）"><input type="checkbox" id="chkLayerDone"/> 本层完工</label>
    </div>
    <div class="tools">
      <button class="btn active" id="btnGhost" title="叠显下一层半透明底图">👻 下层底图</button>
      <button class="btn active" id="btnNewHi" title="高亮对比本层相对下层新增/变化方块">✨ 新增高亮</button>
      <button class="btn active" id="btnGrid" title="显示边缘世界坐标标尺与网格">📐 标尺网格</button>
      <button class="btn active" id="btnChunkGrid" title="显示 16×16 Minecraft 区块网格线">🧊 16×16区块</button>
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
      <div class="progress-wrap">
        <div class="progress-top">
          <span id="layerProgText">施工进度：0 / 0 层 (0%)</span>
          <button class="btn btn-mini" id="btnResetProg" title="清除本蓝图所有已勾选进度">重置</button>
        </div>
        <div class="progress-bar"><div class="progress-fill" id="layerProgFill"></div></div>
      </div>
      <div class="side-tabs">
        <button class="side-tab active" id="tabLayer">本层材料清单</button>
        <button class="side-tab" id="tabBom">全建筑总 BOM</button>
      </div>
      <div class="filter-bar">
        <select id="blockFilterSelect" title="按单方块类型高亮筛选">
          <option value="">🔍 高亮筛选：全部方块</option>
        </select>
        <button class="btn btn-mini" id="btnClearFilter" title="清除单方块筛选">清除</button>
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
let showNewHighlight = true;
let showGrid = true;
let showChunkGrid = true;
let showArrows = true;
let sideTab = 'layer';
let highlightPalIdx = 0;
let filterBaseBlock = '';
let sprites = [];
let decodedCache = new Map();
const RULER_PAD = 30;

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
  const prevGrid = curLayerIdx > 0 ? getLayerGrid(curLayerIdx - 1) : null;

  // Blueprint plate backdrop
  ctx.fillStyle = 'rgba(12, 18, 30, 0.86)';
  ctx.fillRect(panX, panY, w * cellPx, d * cellPx);

  // Compute visible cell range for silky 120fps even on large plans
  const xStart = Math.max(0, Math.floor((RULER_PAD - panX) / cellPx));
  const xEnd = Math.min(w - 1, Math.ceil((rect.width - panX) / cellPx));
  const zStart = Math.max(0, Math.floor((RULER_PAD - panY) / cellPx));
  const zEnd = Math.min(d - 1, Math.ceil((rect.height - panY) / cellPx));

  // 1. Optional Translucent Previous-Layer Ghost Underlay (Lego-style alignment guide!)
  if (showGhost && prevGrid) {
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

  // 2. Active Layer Blocks (+ Newly-Added Diff Highlight & Single-Block-Type Highlight Filter!)
  const hasFilter = highlightPalIdx > 0 || filterBaseBlock.length > 0;
  for (let z = zStart; z <= zEnd; z++) {
    const py = panY + z * cellPx;
    for (let x = xStart; x <= xEnd; x++) {
      const pid = grid[z * w + x];
      if (!pid) continue;
      const px = panX + x * cellPx;
      const entry = BP.palette[pid];
      const img = sprites[pid];
      const matchesFilter = !hasFilter
        || (highlightPalIdx > 0 && pid === highlightPalIdx)
        || (filterBaseBlock.length > 0 && entry.base === filterBaseBlock);
      ctx.globalAlpha = matchesFilter ? 1.0 : 0.16;
      if (img && img.complete && img.naturalWidth > 0) {
        ctx.drawImage(img, px, py, cellPx, cellPx);
      } else {
        ctx.fillStyle = `rgb(${entry.rgb[0]},${entry.rgb[1]},${entry.rgb[2]})`;
        ctx.fillRect(px, py, cellPx, cellPx);
      }
      // Newly added / changed compared to previous layer (y - 1)
      if (showNewHighlight && prevGrid && matchesFilter) {
        const prevPid = prevGrid[z * w + x];
        if (prevPid === 0 || prevPid !== pid) {
          ctx.strokeStyle = prevPid === 0 ? 'rgba(52, 211, 153, 0.92)' : 'rgba(56, 189, 248, 0.85)';
          ctx.lineWidth = Math.max(1.2, Math.min(2.2, cellPx * 0.1));
          ctx.strokeRect(px + 1, py + 1, cellPx - 2, cellPx - 2);
          if (cellPx >= 14) {
            ctx.fillStyle = prevPid === 0 ? '#34d399' : '#38bdf8';
            ctx.fillRect(px + cellPx - 5, py + 2, 3, 3);
          }
        }
      }
      if (hasFilter && matchesFilter) {
        ctx.strokeStyle = '#fbbf24';
        ctx.lineWidth = 2.2;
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

  // 3. CAD Grid, 16x16 Minecraft Chunk Grid & Sticky Edge Coordinate Rulers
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

    // 5-block minor guide lines
    ctx.beginPath();
    for (let x = 0; x <= w; x += 5) {
      const lx = panX + x * cellPx + 0.5;
      ctx.moveTo(lx, panY); ctx.lineTo(lx, panY + d * cellPx);
    }
    for (let z = 0; z <= d; z += 5) {
      const ly = panY + z * cellPx + 0.5;
      ctx.moveTo(panX, ly); ctx.lineTo(panX + w * cellPx, ly);
    }
    ctx.strokeStyle = 'rgba(56, 189, 248, 0.22)';
    ctx.lineWidth = 1.1;
    ctx.stroke();
  }

  // 16x16 Minecraft World Chunk Boundaries (`worldCoord % 16 === 0`)
  if (showChunkGrid) {
    ctx.save();
    ctx.setLineDash([6, 4]);
    ctx.strokeStyle = 'rgba(251, 191, 36, 0.62)';
    ctx.lineWidth = 1.6;
    ctx.beginPath();
    for (let x = 0; x <= w; x++) {
      if ((((ox + x) % 16) + 16) % 16 === 0) {
        const lx = panX + x * cellPx + 0.5;
        ctx.moveTo(lx, panY); ctx.lineTo(lx, panY + d * cellPx);
      }
    }
    for (let z = 0; z <= d; z++) {
      if ((((oz + z) % 16) + 16) % 16 === 0) {
        const ly = panY + z * cellPx + 0.5;
        ctx.moveTo(panX, ly); ctx.lineTo(panX + w * cellPx, ly);
      }
    }
    ctx.stroke();
    ctx.setLineDash([]);
    if (cellPx >= 6) {
      ctx.fillStyle = 'rgba(251, 191, 36, 0.85)';
      ctx.font = 'bold 10px ui-monospace, monospace';
      ctx.textAlign = 'left';
      for (let x = 0; x < w; x++) {
        if ((((ox + x) % 16) + 16) % 16 === 0) {
          for (let z = 0; z < d; z++) {
            if ((((oz + z) % 16) + 16) % 16 === 0) {
              const cx = Math.floor((ox + x) / 16);
              const cz = Math.floor((oz + z) / 16);
              ctx.fillText(`C(${cx},${cz})`, panX + x * cellPx + 4, panY + z * cellPx + 12);
            }
          }
        }
      }
    }
    ctx.restore();
  }

  ctx.strokeStyle = 'rgba(56, 189, 248, 0.55)';
  ctx.lineWidth = 1.5;
  ctx.strokeRect(panX, panY, w * cellPx, d * cellPx);

  // Sticky Top & Left Edge Coordinate Rulers (always visible during zoom/pan!)
  if (showGrid) {
    ctx.fillStyle = 'rgba(11, 15, 24, 0.92)';
    ctx.fillRect(0, 0, rect.width, RULER_PAD);
    ctx.fillRect(0, 0, RULER_PAD, rect.height);
    ctx.strokeStyle = 'rgba(255,255,255,0.14)';
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(RULER_PAD, RULER_PAD); ctx.lineTo(rect.width, RULER_PAD);
    ctx.moveTo(RULER_PAD, RULER_PAD); ctx.lineTo(RULER_PAD, rect.height);
    ctx.stroke();

    const step = cellPx >= 24 ? 1 : (cellPx >= 12 ? 4 : (cellPx >= 7 ? 8 : 16));
    ctx.font = '10px ui-monospace, monospace';
    ctx.textAlign = 'center';
    for (let x = xStart; x <= xEnd; x++) {
      const wx = ox + x;
      const isChunk = (((wx % 16) + 16) % 16) === 0;
      if (isChunk || (x % step === 0)) {
        const px = panX + (x + 0.5) * cellPx;
        if (px >= RULER_PAD + 8 && px <= rect.width - 8) {
          ctx.fillStyle = isChunk ? '#fbbf24' : '#94a3b8';
          ctx.fillText(String(wx), px, 19);
        }
      }
    }
    ctx.textAlign = 'right';
    for (let z = zStart; z <= zEnd; z++) {
      const wz = oz + z;
      const isChunk = (((wz % 16) + 16) % 16) === 0;
      if (isChunk || (z % step === 0)) {
        const py = panY + (z + 0.5) * cellPx;
        if (py >= RULER_PAD + 8 && py <= rect.height - 8) {
          ctx.fillStyle = isChunk ? '#fbbf24' : '#94a3b8';
          ctx.fillText(String(wz), RULER_PAD - 4, py + 3);
        }
      }
    }
    ctx.fillStyle = '#38bdf8';
    ctx.textAlign = 'center';
    ctx.fillText('X\\Z', RULER_PAD * 0.5, 19);
  }
}

function fmtStacks(n) {
  const s = Math.floor(n / 64), r = n % 64;
  return s > 0 ? (r > 0 ? `${n} (${s}组+${r})` : `${n} (${s}组)`) : `${n}`;
}

function bpStoragePrefix() {
  return `ouranix_bp_v2_${BP.title}_${BP.origin.join(',')}_${BP.size.join('x')}`;
}
function doneKey(layerY, palIdx) {
  return `${bpStoragePrefix()}_mat_${layerY}_${palIdx}`;
}
function layerDoneKey(layerY) {
  return `${bpStoragePrefix()}_layer_${layerY}`;
}
function bomDoneKey(item) {
  return `${bpStoragePrefix()}_bom_${item}`;
}
function lastLayerKey() {
  return `${bpStoragePrefix()}_last_layer`;
}

function updateLayerProgressUi() {
  if (!BP) return;
  let doneCount = 0;
  for (const L of BP.layers) {
    if (localStorage.getItem(layerDoneKey(L.y)) === '1') doneCount++;
  }
  const pct = BP.layers.length > 0 ? Math.round((doneCount / BP.layers.length) * 100) : 0;
  document.getElementById('layerProgText').innerText = `施工进度：${doneCount} / ${BP.layers.length} 层 (${pct}%)`;
  document.getElementById('layerProgFill').style.width = `${pct}%`;
  const curY = BP.layers[curLayerIdx].y;
  document.getElementById('chkLayerDone').checked = localStorage.getItem(layerDoneKey(curY)) === '1';
}

function rebuildFilterOptions() {
  const sel = document.getElementById('blockFilterSelect');
  const L = BP.layers[curLayerIdx];
  const baseCounts = new Map();
  for (const [pid, cnt] of L.mats) {
    const b = BP.palette[pid].base;
    baseCounts.set(b, (baseCounts.get(b) || 0) + cnt);
  }
  const prev = filterBaseBlock;
  sel.innerHTML = `<option value="">🔍 高亮筛选：全部方块 (${L.count})</option>`;
  for (const [b, cnt] of Array.from(baseCounts.entries()).sort((a, b) => b[1] - a[1])) {
    const opt = document.createElement('option');
    opt.value = b;
    opt.textContent = `${b} (${cnt})`;
    sel.appendChild(opt);
  }
  if (prev && baseCounts.has(prev)) {
    sel.value = prev;
  } else {
    filterBaseBlock = '';
    sel.value = '';
  }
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
      const isHl = highlightPalIdx === pid || (filterBaseBlock && e.base === filterBaseBlock);
      const row = document.createElement('div');
      row.className = 'mat-row' + (isHl ? ' hl' : '') + (isDone ? ' done' : '');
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
        filterBaseBlock = '';
        document.getElementById('blockFilterSelect').value = '';
        renderSidebar();
        draw();
      });
      list.appendChild(row);
    }
  } else {
    let bomDone = 0;
    for (const it of BP.bom) {
      if (localStorage.getItem(bomDoneKey(it.item)) === '1') bomDone++;
    }
    sum.innerText = `全建筑共 ${BP.bom_total_items.toLocaleString()} 物品 · 约 ${BP.bom_total_shulkers} 潜影盒 · 已备齐 ${bomDone}/${BP.bom.length}`;
    for (const it of BP.bom) {
      const bKey = bomDoneKey(it.item);
      const isDone = localStorage.getItem(bKey) === '1';
      const row = document.createElement('div');
      row.className = 'mat-row' + (isDone ? ' done' : '') + (filterBaseBlock === it.item ? ' hl' : '');
      row.innerHTML = `
        <input type="checkbox" ${isDone ? 'checked' : ''} title="标记材料已备齐（自动保存）" />
        <div class="mat-info">
          <div class="mat-lbl">${escHtml(it.item)}</div>
          <div class="mat-prop">${escHtml(it.stacks)} · ${escHtml(it.shulkers)} 潜影盒</div>
        </div>
        <span class="mat-cnt">${escHtml(it.count.toLocaleString())}</span>
      `;
      row.querySelector('input').addEventListener('click', (ev) => {
        ev.stopPropagation();
        if (ev.target.checked) localStorage.setItem(bKey, '1');
        else localStorage.removeItem(bKey);
        renderSidebar();
      });
      row.addEventListener('click', () => {
        filterBaseBlock = filterBaseBlock === it.item ? '' : it.item;
        highlightPalIdx = 0;
        document.getElementById('blockFilterSelect').value = filterBaseBlock;
        renderSidebar();
        draw();
      });
      list.appendChild(row);
    }
  }
}

function setLayer(idx) {
  curLayerIdx = Math.max(0, Math.min(BP.layers.length - 1, idx));
  highlightPalIdx = 0;
  try { localStorage.setItem(lastLayerKey(), String(curLayerIdx)); } catch {}
  const L = BP.layers[curLayerIdx];
  document.getElementById('layerSlider').value = String(curLayerIdx);
  document.getElementById('layerPill').innerText = `Layer ${curLayerIdx + 1} / ${BP.layers.length} · Y=${L.y}`;
  rebuildFilterOptions();
  updateLayerProgressUi();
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
  document.getElementById('chkLayerDone').addEventListener('change', (e) => {
    const curY = BP.layers[curLayerIdx].y;
    if (e.target.checked) localStorage.setItem(layerDoneKey(curY), '1');
    else localStorage.removeItem(layerDoneKey(curY));
    updateLayerProgressUi();
  });
  document.getElementById('btnResetProg').onclick = () => {
    const pref = bpStoragePrefix();
    for (let i = localStorage.length - 1; i >= 0; i--) {
      const k = localStorage.key(i);
      if (k && k.startsWith(pref)) localStorage.removeItem(k);
    }
    updateLayerProgressUi();
    renderSidebar();
  };
  document.getElementById('btnGhost').onclick = (e) => { showGhost = !showGhost; e.target.classList.toggle('active', showGhost); draw(); };
  document.getElementById('btnNewHi').onclick = (e) => { showNewHighlight = !showNewHighlight; e.target.classList.toggle('active', showNewHighlight); draw(); };
  document.getElementById('btnGrid').onclick = (e) => { showGrid = !showGrid; e.target.classList.toggle('active', showGrid); draw(); };
  document.getElementById('btnChunkGrid').onclick = (e) => { showChunkGrid = !showChunkGrid; e.target.classList.toggle('active', showChunkGrid); draw(); };
  document.getElementById('btnArrows').onclick = (e) => { showArrows = !showArrows; e.target.classList.toggle('active', showArrows); draw(); };
  document.getElementById('btnFit').onclick = fitView;
  document.getElementById('blockFilterSelect').addEventListener('change', (e) => {
    filterBaseBlock = e.target.value || '';
    highlightPalIdx = 0;
    renderSidebar();
    draw();
  });
  document.getElementById('btnClearFilter').onclick = () => {
    filterBaseBlock = '';
    highlightPalIdx = 0;
    document.getElementById('blockFilterSelect').value = '';
    renderSidebar();
    draw();
  };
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

  const savedIdx = Number(localStorage.getItem(lastLayerKey()) || '0');
  setLayer(Number.isFinite(savedIdx) ? savedIdx : 0);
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
        let st = w
            .palette
            .get_or_insert("oak_stairs[facing=north,half=bottom]");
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
        assert!(html.contains("btnNewHi") && html.contains("btnChunkGrid"));
        assert!(html.contains("blockFilterSelect") && html.contains("chkLayerDone"));
        assert!(html.contains("bomDoneKey") && html.contains("layerDoneKey"));
        assert!(!html.contains("cdn.jsdelivr.net"));
        assert!(!html.contains("https://"));

        // Adversarial XSS payload + placeholder-collision token in title MUST be strictly escaped & never double-replaced!
        let xss = export_blueprint_html(
            &w,
            &tmp,
            Some("<img src=x onerror='alert(1)'>__DATA_GZ_B64__"),
            None,
        )
        .unwrap();
        let xhtml = fs::read_to_string(&xss.path).unwrap();
        assert!(!xhtml.contains("<img src=x onerror='alert(1)'>"));
        assert!(xhtml.contains("&lt;img src=x onerror=&#39;alert(1)&#39;&gt;__DATA_GZ_B64__"));
        assert!(xhtml.contains("escHtml(e.base)") && xhtml.contains("escHtml(it.item)"));

        let _ = fs::remove_dir_all(&tmp);
    }
}
